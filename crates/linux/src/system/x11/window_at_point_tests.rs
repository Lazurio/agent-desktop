use super::*;

fn entry(window: Window, bounds: (i32, i32, i32, i32), input: Option<Vec<Extents>>) -> StackEntry {
    StackEntry {
        window,
        viewable: true,
        bounds: Extents {
            x: bounds.0,
            y: bounds.1,
            width: bounds.2,
            height: bounds.3,
        },
        input,
    }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Extents {
    Extents {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn the_topmost_window_at_the_point_is_hit() {
    let stack = [
        entry(1, (0, 0, 500, 500), None),
        entry(2, (0, 0, 100, 100), None),
    ];

    assert_eq!(front_hit(&stack, (50, 50)), Some(2));
    assert_eq!(front_hit(&stack, (200, 200)), Some(1));
}

#[test]
fn an_unmapped_window_is_not_hit() {
    let mut top = entry(2, (0, 0, 100, 100), None);
    top.viewable = false;
    let stack = [entry(1, (0, 0, 500, 500), None), top];

    assert_eq!(front_hit(&stack, (50, 50)), Some(1));
}

#[test]
fn an_empty_input_region_lets_the_click_through() {
    let stack = [
        entry(1, (0, 0, 500, 500), None),
        entry(2, (0, 0, 1_000, 1_000), Some(Vec::new())),
    ];

    assert_eq!(front_hit(&stack, (50, 50)), Some(1));
}

#[test]
fn the_input_region_is_relative_to_the_window_origin() {
    let stack = [
        entry(1, (0, 0, 500, 500), None),
        entry(2, (100, 100, 200, 200), Some(vec![rect(0, 0, 10, 10)])),
    ];

    assert_eq!(front_hit(&stack, (105, 105)), Some(2));
    assert_eq!(front_hit(&stack, (150, 150)), Some(1));
}

#[test]
fn a_point_on_no_window_hits_nothing() {
    let stack = [entry(1, (0, 0, 100, 100), None)];

    assert_eq!(front_hit(&stack, (100, 0)), None);
    assert_eq!(front_hit(&[], (0, 0)), None);
}

#[test]
#[ignore = "requires scripts/private-session.sh; maps windows on its private display"]
fn the_owner_of_a_mapped_window_is_its_process_and_an_overlay_is_passed_over() {
    use x11rb::connection::Connection;
    use x11rb::protocol::shape::{ConnectionExt as _, SO};
    use x11rb::protocol::xproto::{ClipOrdering, CreateWindowAux, PropMode, WindowClass};
    use x11rb::wrapper::ConnectionExt as _;

    let display = crate::system::x11::live_display::private_display();
    let (connection, screen) = RustConnection::connect(Some(&display)).unwrap();
    let root = connection.setup().roots[screen].root;
    let pid_atom = connection
        .intern_atom(false, b"_NET_WM_PID")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let create = |x: i16, size: u16| {
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                0,
                window,
                root,
                x,
                40,
                size,
                size,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().override_redirect(1),
            )
            .unwrap();
        window
    };
    let owned = create(40, 200);
    connection
        .change_property32(
            PropMode::REPLACE,
            owned,
            pid_atom,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )
        .unwrap();
    let overlay = create(0, 400);
    connection
        .shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            overlay,
            0,
            0,
            &[],
        )
        .unwrap();
    connection.map_window(owned).unwrap();
    connection.map_window(overlay).unwrap();
    connection.sync().unwrap();

    let deadline = Deadline::after(5_000).unwrap();
    let owner = window_owner_at_point(&Point { x: 100.0, y: 100.0 }, deadline)
        .unwrap()
        .expect("the mapped window is at the point");
    let nothing = window_owner_at_point(&Point { x: 600.0, y: 600.0 }, deadline).unwrap();

    assert_eq!(owner.pid, ProcessId::new(std::process::id()));
    assert_eq!(owner.window_id, Some(format!("x11-{owned}")));
    assert!(owner.process_instance.is_some());
    assert_eq!(nothing, None);
    connection.destroy_window(overlay).unwrap();
    connection.destroy_window(owned).unwrap();
    connection.sync().unwrap();
}

/// A frame with no owner of its own, as a reparenting window manager makes,
/// holds two clients side by side; the right one is created last, so it is the
/// topmost child. A point in the left client must read the left client, never
/// the topmost sibling.
#[test]
#[ignore = "requires scripts/private-session.sh; maps windows on its private display"]
fn the_owner_is_the_client_that_holds_the_point_not_a_sibling_above_it() {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{CreateWindowAux, PropMode, WindowClass};
    use x11rb::wrapper::ConnectionExt as _;

    let display = crate::system::x11::live_display::private_display();
    let (connection, screen) = RustConnection::connect(Some(&display)).unwrap();
    let root = connection.setup().roots[screen].root;
    let pid_atom = connection
        .intern_atom(false, b"_NET_WM_PID")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let create = |parent: Window, x: i16, y: i16, width: u16, height: u16| {
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                0,
                window,
                parent,
                x,
                y,
                width,
                height,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().override_redirect(1),
            )
            .unwrap();
        window
    };
    let frame = create(root, 40, 40, 400, 200);
    let left = create(frame, 0, 0, 200, 200);
    let right = create(frame, 200, 0, 200, 200);
    for client in [left, right] {
        connection
            .change_property32(
                PropMode::REPLACE,
                client,
                pid_atom,
                AtomEnum::CARDINAL,
                &[std::process::id()],
            )
            .unwrap();
        connection.map_window(client).unwrap();
    }
    connection.map_window(frame).unwrap();
    connection.sync().unwrap();

    let deadline = Deadline::after(5_000).unwrap();
    let at_left = window_owner_at_point(&Point { x: 100.0, y: 100.0 }, deadline)
        .unwrap()
        .expect("the left client is at the point");
    let at_right = window_owner_at_point(&Point { x: 340.0, y: 100.0 }, deadline)
        .unwrap()
        .expect("the right client is at the point");

    assert_eq!(at_left.window_id, Some(format!("x11-{left}")));
    assert_eq!(at_right.window_id, Some(format!("x11-{right}")));
    connection.destroy_window(frame).unwrap();
    connection.sync().unwrap();
}

/// While another client holds an active pointer grab with `owner_events`
/// false, every pointer event goes to that client, not to the window at the
/// point: the read fails, so the guard refuses. Once the grab ends, the window
/// at the point is read again.
#[test]
#[ignore = "requires scripts/private-session.sh; maps windows on its private display"]
fn an_active_pointer_grab_by_another_client_fails_the_read() {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{CreateWindowAux, GrabMode, PropMode, WindowClass};
    use x11rb::wrapper::ConnectionExt as _;

    let display = crate::system::x11::live_display::private_display();
    let (target_connection, screen) = RustConnection::connect(Some(&display)).unwrap();
    let root = target_connection.setup().roots[screen].root;
    let pid_atom = target_connection
        .intern_atom(false, b"_NET_WM_PID")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let target = target_connection.generate_id().unwrap();
    target_connection
        .create_window(
            0,
            target,
            root,
            40,
            40,
            200,
            200,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().override_redirect(1),
        )
        .unwrap();
    target_connection
        .change_property32(
            PropMode::REPLACE,
            target,
            pid_atom,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )
        .unwrap();
    target_connection.map_window(target).unwrap();
    target_connection.sync().unwrap();

    let (grabber, _) = RustConnection::connect(Some(&display)).unwrap();
    let status = grabber
        .grab_pointer(
            false,
            root,
            EventMask::BUTTON_PRESS,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            x11rb::CURRENT_TIME,
        )
        .unwrap()
        .reply()
        .unwrap()
        .status;
    assert_eq!(status, GrabStatus::SUCCESS);

    let point = Point { x: 100.0, y: 100.0 };
    let grabbed = window_owner_at_point(&point, Deadline::after(5_000).unwrap());
    assert!(
        grabbed.is_err(),
        "a grab elsewhere must fail the read: {grabbed:?}"
    );

    grabber.ungrab_pointer(x11rb::CURRENT_TIME).unwrap();
    grabber.sync().unwrap();
    let released = window_owner_at_point(&point, Deadline::after(5_000).unwrap())
        .unwrap()
        .expect("the target is at the point once the grab ends");
    assert_eq!(released.window_id, Some(format!("x11-{target}")));
    target_connection.destroy_window(target).unwrap();
    target_connection.sync().unwrap();
}
