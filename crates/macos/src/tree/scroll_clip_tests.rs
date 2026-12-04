use super::*;

fn frame() -> Rect {
    Rect {
        x: 100.0,
        y: 100.0,
        width: 50.0,
        height: 50.0,
    }
}

#[test]
fn only_a_scroll_area_axis_with_no_bar_stops_clipping() {
    let states = [None, Some(false), Some(true)];
    for role in ["AXScrollArea", "AXGroup"] {
        for horizontal in states {
            for vertical in states {
                let clip = clip_bounds(role, Some(frame()), horizontal, vertical).unwrap();
                let open = role == "AXScrollArea";
                let x_free = open && horizontal == Some(false);
                let y_free = open && vertical == Some(false);
                assert_eq!(clip.x == frame().x, !x_free, "{role} {horizontal:?}");
                assert_eq!(
                    clip.width == frame().width,
                    !x_free,
                    "{role} {horizontal:?}"
                );
                assert_eq!(clip.y == frame().y, !y_free, "{role} {vertical:?}");
                assert_eq!(
                    clip.height == frame().height,
                    !y_free,
                    "{role} {vertical:?}"
                );
            }
        }
    }
    assert_eq!(
        clip_bounds("AXScrollArea", None, Some(false), Some(false)),
        None
    );
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn offscreen_in(window: Rect, area: Rect, bars: (bool, bool), element: Rect) -> Option<bool> {
    let clip = clip_bounds("AXScrollArea", Some(area), Some(bars.0), Some(bars.1));
    let viewport =
        crate::tree::element_bounds::clipped_viewport(Some(window), "AXScrollArea", None, clip);
    crate::tree::state_reader::offscreen(Some(element), viewport)
}

/// A two-axis SwiftUI scroll view on macOS 26.7.2 at a window 1770 points
/// wide (horizontal geometry as reported there): the frame is offset by its
/// content and ends at the window's edge, and the primary button drawn before
/// it stays visible.
#[test]
fn a_swiftui_frame_offset_by_its_content_still_shows_what_is_before_it() {
    let window = rect(790.0, 40.0, 1770.0, 800.0);
    let area = rect(1676.0, 72.0, 884.0, 700.0);
    let button = rect(1253.0, 100.0, 113.0, 24.0);
    assert_eq!(
        offscreen_in(window, area, (false, true), button),
        Some(false)
    );
}

/// An AppKit scroll view without a horizontal scroller, recorded on macOS
/// 26.6: its only exposed child, a button past its right edge, is not drawn,
/// though the window contains it.
#[test]
fn a_button_past_an_appkit_scroll_view_without_a_scroller_is_offscreen() {
    let window = rect(0.0, 0.0, 1600.0, 900.0);
    let area = rect(780.0, 191.0, 200.0, 300.0);
    let button = rect(1379.0, 446.0, 102.0, 26.0);
    assert_eq!(
        offscreen_in(window, area, (false, true), button),
        Some(true)
    );
}

/// A SwiftUI carousel with hidden indicators, its frame recorded on macOS 26.6:
/// an item scrolled past its trailing edge is not drawn, and one inside it is.
#[test]
fn a_carousel_item_past_the_trailing_edge_is_offscreen() {
    let window = rect(0.0, 0.0, 1600.0, 900.0);
    let carousel = rect(290.0, 333.0, 150.0, 16.0);
    let inside = rect(300.0, 333.0, 66.0, 16.0);
    let past = rect(500.0, 333.0, 66.0, 16.0);
    assert_eq!(
        offscreen_in(window, carousel, (false, false), inside),
        Some(false)
    );
    assert_eq!(
        offscreen_in(window, carousel, (false, false), past),
        Some(true)
    );
}
