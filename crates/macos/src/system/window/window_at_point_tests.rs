use super::*;

fn window(pid: i32, number: i64, bounds: (f64, f64, f64, f64)) -> ScreenWindow {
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
    }
}

fn point(x: f64, y: f64) -> Point {
    Point { x, y }
}

#[test]
fn the_receivers_window_is_found_under_a_full_screen_click_through_window() {
    let windows = [
        window(471, 6, (0.0, 0.0, 1440.0, 900.0)),
        window(1096, 80, (0.0, 0.0, 1440.0, 900.0)),
        window(7, 10, (80.0, 30.0, 1280.0, 797.0)),
        window(9, 11, (22.0, 52.0, 1200.0, 751.0)),
    ];

    assert_eq!(
        window_of(&windows, 7, &point(600.0, 400.0)).map(|w| w.window_number),
        Some(10)
    );
    assert_eq!(
        window_of(&windows, 9, &point(50.0, 700.0)).map(|w| w.window_number),
        Some(11)
    );
}

#[test]
fn the_frontmost_window_of_the_receiver_is_named() {
    let windows = [
        window(7, 10, (0.0, 0.0, 100.0, 100.0)),
        window(7, 11, (0.0, 0.0, 500.0, 500.0)),
    ];

    assert_eq!(
        window_of(&windows, 7, &point(50.0, 50.0)).map(|w| w.window_number),
        Some(10)
    );
}

#[test]
fn a_receiver_without_a_window_at_the_point_still_has_its_name() {
    let windows = [
        window(167, 23, (0.0, 0.0, 1440.0, 30.0)),
        window(7, 10, (80.0, 30.0, 1280.0, 797.0)),
    ];

    assert!(window_of(&windows, 7, &point(700.0, 12.0)).is_none());
    assert_eq!(app_name(&windows, 7), Some("app-7".to_owned()));
}

#[test]
fn a_receiver_with_no_on_screen_window_has_no_name() {
    let windows = [window(1, 10, (0.0, 0.0, 100.0, 100.0))];

    assert!(window_of(&windows, 2, &point(50.0, 50.0)).is_none());
    assert_eq!(app_name(&windows, 2), None);
}
