use agent_desktop_core::{DeliverySemantics, ErrorCode, ProcessId, WindowOwner};

use crate::input::plan::Plan;
use crate::input::step::Step;
use crate::input::x11::fake_sink::{FakeSink, Recorded, deadline, drag_plan, run_for};
use crate::input::x11::pointer_read::PointerRead;
use crate::system::x11::window_at_point::GrabProbe;

fn owner(pid: u32) -> WindowOwner {
    WindowOwner {
        pid: ProcessId::new(pid),
        process_instance: Some(format!("start-{pid}")),
        app_name: Some(format!("app-{pid}")),
        window_id: None,
    }
}

fn click_at(x: i32, y: i32) -> Plan {
    Plan {
        steps: vec![
            Step::MoveTo { x, y },
            Step::Button {
                code: 1,
                down: true,
            },
            Step::Button {
                code: 1,
                down: false,
            },
        ],
        release_origin: None,
    }
}

fn sent(fake: &FakeSink) -> Vec<Recorded> {
    fake.recorded()
        .into_iter()
        .filter(|event| *event != Recorded::RoundTrip)
        .collect()
}

fn delivered_input(fake: &FakeSink) -> Vec<Recorded> {
    sent(fake)
        .into_iter()
        .filter(|event| matches!(event, Recorded::Button(..) | Recorded::Move(..)))
        .collect()
}

#[test]
fn the_move_and_the_press_are_each_sent_inside_a_server_hold_after_a_fresh_read() {
    let fake = FakeSink::new();
    fake.world().owners = vec![((10, 10), owner(7))];

    run_for(
        &fake,
        vec![click_at(10, 10)],
        &mut || Ok(()),
        deadline(5_000),
        None,
        vec![owner(7)],
    )
    .expect("the verified owner is still at the point");

    assert_eq!(
        sent(&fake),
        vec![
            Recorded::HoldServer,
            Recorded::OwnerRead((10, 10), GrabProbe::Probe),
            Recorded::Move(10, 10),
            Recorded::ReleaseServer,
            Recorded::HoldServer,
            Recorded::OwnerRead((10, 10), GrabProbe::Probe),
            Recorded::Button(1, true),
            Recorded::ReleaseServer,
            Recorded::Button(1, false),
        ]
    );
}

#[test]
fn a_window_that_came_over_the_point_after_the_move_stops_the_press() {
    let fake = FakeSink::new();
    fake.world().owner_script = vec![Some(owner(7)), Some(owner(9))].into();

    let error = run_for(
        &fake,
        vec![click_at(10, 10)],
        &mut || Ok(()),
        deadline(5_000),
        None,
        vec![owner(7)],
    )
    .expect_err("another app's window is at the point at the press");

    assert_eq!(error.code, ErrorCode::PolicyDenied);
    let details = error.details.clone().unwrap_or_default();
    assert_eq!(details["cause"], "receiver_changed_before_delivery");
    assert_eq!(details["owner"]["pid"], 9);
    assert_eq!(delivered_input(&fake), vec![Recorded::Move(10, 10)]);
    let tail: Vec<_> = sent(&fake).into_iter().skip(4).take(3).collect();
    assert_eq!(
        tail,
        vec![
            Recorded::HoldServer,
            Recorded::OwnerRead((10, 10), GrabProbe::Probe),
            Recorded::ReleaseServer,
        ],
        "the server is let go even when the read refuses the event"
    );
}

#[test]
fn a_grab_held_by_another_client_at_the_first_event_sends_nothing() {
    let fake = FakeSink::new();
    fake.world().owners = vec![((10, 10), owner(7))];
    fake.world().foreign_grab = true;

    let error = run_for(
        &fake,
        vec![click_at(10, 10)],
        &mut || Ok(()),
        deadline(5_000),
        None,
        vec![owner(7)],
    )
    .expect_err("a foreign grab would take the input");

    assert_eq!(error.code, ErrorCode::PolicyDenied);
    assert_eq!(
        error.details.clone().unwrap_or_default()["cause"],
        "window_owner_unknown"
    );
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    assert!(delivered_input(&fake).is_empty());
    assert_eq!(sent(&fake).last(), Some(&Recorded::ReleaseServer));
}

#[test]
fn a_drag_checks_its_start_and_its_drop_but_not_the_moves_in_between() {
    let fake = FakeSink::new();
    fake.world().owners = vec![((10, 10), owner(7)), ((30, 30), owner(7))];

    run_for(
        &fake,
        vec![drag_plan()],
        &mut || Ok(()),
        deadline(5_000),
        None,
        vec![owner(7)],
    )
    .expect("start and drop belong to the verified owner");

    let reads: Vec<_> = sent(&fake)
        .into_iter()
        .filter(|event| matches!(event, Recorded::OwnerRead(..)))
        .collect();
    assert_eq!(
        reads,
        vec![
            Recorded::OwnerRead((10, 10), GrabProbe::Probe),
            Recorded::OwnerRead((10, 10), GrabProbe::Probe),
            Recorded::OwnerRead((30, 30), GrabProbe::Skip),
        ],
        "the drop is read without the grab probe, because the press's own grab is active"
    );
}

#[test]
fn a_drop_onto_another_app_is_not_released_there() {
    let fake = FakeSink::new();
    fake.world().owners = vec![((10, 10), owner(7)), ((30, 30), owner(9))];

    let error = run_for(
        &fake,
        vec![drag_plan()],
        &mut || Ok(()),
        deadline(5_000),
        None,
        vec![owner(7)],
    )
    .expect_err("the drop point now belongs to another app");

    assert_eq!(error.code, ErrorCode::PolicyDenied);
    let input = delivered_input(&fake);
    assert_eq!(
        &input[input.len() - 2..],
        &[Recorded::Move(10, 10), Recorded::Button(1, false)],
        "the held button is released back at the drag's origin"
    );
}

#[test]
fn input_without_verified_owners_is_not_held() {
    let fake = FakeSink::new();

    run_for(
        &fake,
        vec![click_at(10, 10)],
        &mut || Ok(()),
        deadline(5_000),
        None,
        Vec::new(),
    )
    .expect("unguarded input is sent as before");

    assert_eq!(
        sent(&fake),
        vec![
            Recorded::Move(10, 10),
            Recorded::Button(1, true),
            Recorded::Button(1, false),
        ]
    );
}

#[test]
fn a_pointer_another_client_moved_just_before_the_hold_stops_the_press() {
    let fake = FakeSink::new();
    fake.world().owners = vec![((10, 10), owner(7)), ((50, 50), owner(9))];
    fake.world().move_on_hold = vec![None, Some((50, 50))].into();

    let error = run_for(
        &fake,
        vec![click_at(10, 10)],
        &mut || Ok(()),
        deadline(5_000),
        None,
        vec![owner(7)],
    )
    .expect_err("the pointer is over another app when the press would be sent");

    assert_eq!(error.code, ErrorCode::PolicyDenied);
    assert_eq!(
        error.details.clone().unwrap_or_default()["cause"],
        "pointer_moved_before_delivery"
    );
    assert_eq!(delivered_input(&fake), vec![Recorded::Move(10, 10)]);
    assert!(
        sent(&fake).contains(&Recorded::OwnerRead((10, 10), GrabProbe::Probe)),
        "the press is checked at the planned point, not wherever the pointer was read"
    );
}

#[test]
fn a_pointer_that_moved_while_the_press_was_sent_is_reported() {
    let fake = FakeSink::new();
    fake.world().owners = vec![((10, 10), owner(7))];
    fake.scripted_pointer_reads(vec![
        PointerRead {
            x: 10,
            y: 10,
            mask: 0,
        },
        PointerRead {
            x: 60,
            y: 60,
            mask: 0x100,
        },
    ]);

    let error = run_for(
        &fake,
        vec![click_at(10, 10)],
        &mut || Ok(()),
        deadline(5_000),
        None,
        vec![owner(7)],
    )
    .expect_err("the press may have landed elsewhere");

    let details = error.details.clone().unwrap_or_default();
    assert_eq!(details["cause"], "pointer_moved_during_delivery");
    assert_eq!(details["physical_delivery_started"], true);
    assert_eq!(error.disposition, DeliverySemantics::delivered_unverified());
    assert!(delivered_input(&fake).contains(&Recorded::Button(1, true)));
}
