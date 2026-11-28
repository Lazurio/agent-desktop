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
