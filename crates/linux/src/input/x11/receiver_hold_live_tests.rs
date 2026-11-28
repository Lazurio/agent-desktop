use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use agent_desktop_core::{Deadline, ErrorCode, InteractionLease, Point};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, GrabMode, GrabStatus, PropMode,
    Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::input::plan::Plan;
use crate::input::step::Step;
use crate::input::x11::session::run;
use crate::system::x11::window_at_point::window_owner_at_point;

const POINT: (i32, i32) = (100, 100);

fn target_window(display: &str) -> (RustConnection, Window, Window) {
    let (connection, screen) = RustConnection::connect(Some(display)).unwrap();
    let root = connection.setup().roots[screen].root;
    let pid_atom = connection
        .intern_atom(false, b"_NET_WM_PID")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let window = connection.generate_id().unwrap();
    connection
        .create_window(
            0,
            window,
            root,
            40,
            40,
            200,
            200,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE),
        )
        .unwrap();
    connection
        .change_property32(
            PropMode::REPLACE,
            window,
            pid_atom,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )
        .unwrap();
    connection.map_window(window).unwrap();
    connection.sync().unwrap();
    (connection, root, window)
}

fn grab(connection: &RustConnection, root: Window) -> GrabStatus {
    connection
        .grab_pointer(
            false,
            root,
            EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            x11rb::CURRENT_TIME,
        )
        .unwrap()
        .reply()
        .unwrap()
        .status
}

fn button_events(connection: &RustConnection) -> usize {
    let mut count = 0;
    while let Some(event) = connection.poll_for_event().unwrap() {
        if matches!(event, Event::ButtonPress(_) | Event::ButtonRelease(_)) {
            count += 1;
        }
    }
    count
}

fn click() -> Plan {
    Plan {
        steps: vec![
            Step::MoveTo {
                x: POINT.0,
                y: POINT.1,
            },
            Step::Button {
                code: 1,
                down: true,
            },
            Step::Pause(Duration::from_millis(2)),
            Step::Button {
                code: 1,
                down: false,
            },
        ],
        release_origin: None,
    }
}

fn verified_lease() -> InteractionLease {
    let point = Point {
        x: f64::from(POINT.0),
        y: f64::from(POINT.1),
    };
    let owner = window_owner_at_point(&point, Deadline::after(5_000).unwrap())
        .unwrap()
        .expect("the target is at the point when the guard checks it");
    crate::system::interaction::interaction_lease::acquire(Deadline::detached_after(8_000).unwrap())
        .expect("lease")
        .with_verified_receivers(vec![owner])
}

#[test]
#[ignore = "requires scripts/private-session.sh; grabs the pointer on its private display"]
fn a_grab_that_starts_after_the_guard_checked_the_point_stops_the_click() {
    let display = crate::system::x11::live_display::private_display();
    let (target_connection, root, target) = target_window(&display);
    let lease = verified_lease();

    let (grabber, _) = RustConnection::connect(Some(&display)).unwrap();
    assert_eq!(grab(&grabber, root), GrabStatus::SUCCESS);
    let refused = run(&display, vec![click()], &mut || Ok(()), &lease)
        .expect_err("the click must not go to the client that grabbed the pointer");
    std::thread::sleep(Duration::from_millis(100));

    assert_eq!(refused.code, ErrorCode::PolicyDenied);
    assert_eq!(button_events(&grabber), 0, "the grabber received the click");
    assert_eq!(button_events(&target_connection), 0);
    grabber.ungrab_pointer(x11rb::CURRENT_TIME).unwrap();
    grabber.sync().unwrap();
    drop(lease);
    target_connection.destroy_window(target).unwrap();
    target_connection.sync().unwrap();
}

#[test]
#[ignore = "requires scripts/private-session.sh; grabs the pointer on its private display"]
fn a_client_grabbing_the_pointer_while_clicks_are_sent_never_receives_one() {
    let display = crate::system::x11::live_display::private_display();
    let (target_connection, root, target) = target_window(&display);
    let lease = verified_lease();

    let stop = Arc::new(AtomicBool::new(false));
    let grabs = Arc::new(AtomicUsize::new(0));
    let (grabber, _) = RustConnection::connect(Some(&display)).unwrap();
    let grabber = Arc::new(grabber);
    let racing = {
        let (stop, grabs, grabber) = (Arc::clone(&stop), Arc::clone(&grabs), Arc::clone(&grabber));
        std::thread::spawn(move || {
            let mut round = 0u64;
            while !stop.load(Ordering::Relaxed) {
                round += 1;
                if grab(&grabber, root) == GrabStatus::SUCCESS {
                    grabs.fetch_add(1, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_micros(300 + round % 7 * 200));
                    grabber.ungrab_pointer(x11rb::CURRENT_TIME).unwrap();
                    grabber.sync().unwrap();
                }
                std::thread::sleep(Duration::from_micros(500 + round % 11 * 300));
            }
        })
    };

    let (mut sent, mut refused) = (0, 0);
    for _ in 0..200 {
        match run(&display, vec![click()], &mut || Ok(()), &lease) {
            Ok(_) => sent += 1,
            Err(error) => {
                assert_eq!(error.code, ErrorCode::PolicyDenied, "{error:?}");
                refused += 1;
            }
        }
    }
    stop.store(true, Ordering::Relaxed);
    eprintln!(
        "{sent} sent, {refused} refused, {} grabs",
        grabs.load(Ordering::Relaxed)
    );
    racing.join().unwrap();
    std::thread::sleep(Duration::from_millis(200));

    assert!(
        grabs.load(Ordering::Relaxed) > 0,
        "the grabber never got the pointer"
    );
    assert_eq!(button_events(&grabber), 0, "the grabber received a click");
    assert_eq!(
        button_events(&target_connection),
        2 * sent,
        "every click that was sent reached the target, press and release ({sent} sent, {refused} refused)"
    );
    drop(lease);
    target_connection.destroy_window(target).unwrap();
    target_connection.sync().unwrap();
}
