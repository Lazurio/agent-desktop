use super::*;

fn window(pid: i32, number: i64, bounds: (f64, f64, f64, f64), alpha: f64) -> ScreenWindow {
    ScreenWindow {
        pid,
        window_number: number,
        owner_name: Some(format!("app-{pid}")),
        bounds: Rect {
            x: bounds.0,
            y: bounds.1,
            width: bounds.2,
            height: bounds.3,
        },
        alpha,
    }
}

fn point(x: f64, y: f64) -> Point {
    Point { x, y }
}

#[test]
fn the_frontmost_window_containing_the_point_wins() {
    let windows = [
        window(1, 10, (0.0, 0.0, 100.0, 100.0), 1.0),
        window(2, 20, (0.0, 0.0, 500.0, 500.0), 1.0),
    ];

    let front = front_window_at(&windows, &point(50.0, 50.0), |_| false);
    let behind = front_window_at(&windows, &point(200.0, 200.0), |_| false);

    assert_eq!(front.map(|window| window.pid), Some(1));
    assert_eq!(behind.map(|window| window.pid), Some(2));
}

#[test]
fn a_transparent_window_does_not_take_the_click() {
    let windows = [
        window(1, 10, (0.0, 0.0, 100.0, 100.0), 0.0),
        window(2, 20, (0.0, 0.0, 100.0, 100.0), 1.0),
    ];

    let hit = front_window_at(&windows, &point(50.0, 50.0), |_| false);

    assert_eq!(hit.map(|window| window.pid), Some(2));
}

#[test]
fn the_agent_cursor_overlay_does_not_take_the_click() {
    let windows = [
        window(9, 90, (0.0, 0.0, 1_000.0, 1_000.0), 1.0),
        window(2, 20, (0.0, 0.0, 100.0, 100.0), 1.0),
    ];

    let hit = front_window_at(&windows, &point(50.0, 50.0), |pid| pid == 9);

    assert_eq!(hit.map(|window| window.pid), Some(2));
}

#[test]
fn a_point_outside_every_window_has_no_owner() {
    let windows = [window(1, 10, (0.0, 0.0, 100.0, 100.0), 1.0)];

    assert!(front_window_at(&windows, &point(100.0, 50.0), |_| false).is_none());
    assert!(front_window_at(&windows, &point(-1.0, 50.0), |_| false).is_none());
}
