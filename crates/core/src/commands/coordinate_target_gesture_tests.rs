use super::*;
use crate::commands::drag::{DragArgs, DragEndpoint, WaitForScope};

pub(super) fn drag(app: Option<&str>, adapter: &OwnerAdapter) -> Result<Value, crate::AppError> {
    crate::commands::drag::execute(
        DragArgs {
            from: DragEndpoint {
                ref_id: None,
                xy: Some((1.0, 2.0)),
            },
            to: DragEndpoint {
                ref_id: None,
                xy: Some((3.0, 4.0)),
            },
            duration_ms: None,
            drop_delay_ms: None,
            timeout_ms: None,
            wait_for_scope: WaitForScope::default(),
            app: app.map(str::to_owned),
        },
        adapter,
        &headed(),
    )
}

#[test]
fn a_drag_whose_end_point_is_in_another_app_is_refused_before_pickup() {
    let adapter = OwnerAdapter::new(vec![
        ((1.0, 2.0), window_of("Paint", TARGET_PID)),
        ((3.0, 4.0), window_of("Explorer", OTHER_PID)),
    ]);

    let error = drag(Some("Paint"), &adapter).unwrap_err();

    assert_refused_unsent(&error);
    assert!(message(&error).starts_with("The window at (3, 4) belongs to Explorer, not Paint"));
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn a_drag_inside_the_target_app_is_delivered() {
    let adapter = OwnerAdapter::new(vec![
        ((1.0, 2.0), window_of("Paint", TARGET_PID)),
        ((3.0, 4.0), window_of("Paint", TARGET_PID)),
    ]);

    drag(Some("Paint"), &adapter).expect("drag is delivered");

    assert_eq!(adapter.drags.lock().unwrap().len(), 1);
}

#[test]
fn a_wheel_over_another_apps_window_is_refused() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Explorer", OTHER_PID))]);

    let error = crate::commands::mouse_wheel::execute(
        crate::commands::mouse_wheel::MouseWheelArgs {
            x: 5.0,
            y: 6.0,
            dy: -3.0,
            dx: 0.0,
            modifiers: Vec::new(),
            app: Some("Paint".into()),
        },
        &adapter,
        &headed(),
    )
    .unwrap_err();

    assert_refused_unsent(&error);
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn a_hover_at_coordinates_over_another_apps_window_is_refused() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Explorer", OTHER_PID))]);

    let error = crate::commands::hover::execute(
        crate::commands::hover::HoverArgs {
            ref_id: None,
            xy: Some((5.0, 6.0)),
            duration_ms: None,
            timeout_ms: None,
            app: Some("Paint".into()),
        },
        &adapter,
        &headed(),
    )
    .unwrap_err();

    assert_refused_unsent(&error);
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn mouse_move_and_held_buttons_honour_the_required_target() {
    let adapter = OwnerAdapter::new(Vec::new());

    let moved = crate::commands::mouse_move::execute(
        crate::commands::mouse_move::MouseMoveArgs {
            x: 5.0,
            y: 6.0,
            app: None,
        },
        &adapter,
        &guarded(),
    )
    .unwrap_err();
    let pressed = crate::commands::mouse_down::execute(
        crate::commands::mouse_down::MouseDownArgs {
            x: 5.0,
            y: 6.0,
            button: MouseButton::Left,
            modifiers: Vec::new(),
            app: None,
        },
        &adapter,
        &guarded(),
    )
    .unwrap_err();

    assert_refused_unsent(&moved);
    assert_refused_unsent(&pressed);
    assert_eq!(adapter.delivered(), 0);
}
