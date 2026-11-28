//! The window at a screen point and the process that owns it, for the
//! coordinate target guard.
//!
//! The window server lists on-screen windows front to back, so the first
//! window whose bounds contain the point is the one a physical click there
//! reaches. Every layer counts, not only layer 0: the Dock, an open menu, the
//! menu bar, a floating panel and a notification all sit above normal windows
//! and take the click, so skipping them would let input land in another
//! process while the guard reports the target. The cost is that a point on
//! the menu bar strip belongs to the window server rather than the target
//! app, and is refused. Two kinds of window cannot take a click and are
//! passed over: a fully transparent window (`kCGWindowAlpha` 0), and a
//! window of this executable, which is the click-through agent cursor
//! overlay.

use std::path::PathBuf;

use agent_desktop_core::{AdapterError, ErrorCode, Point, Rect, WindowOwner};

use super::cg_window::{
    WindowDictionary, int_field, int_or_float_field, on_screen_window_dictionaries, rect_field,
    string_field,
};

/// One on-screen window as the guard reads it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScreenWindow {
    pub(crate) pid: i32,
    pub(crate) window_number: i64,
    pub(crate) owner_name: Option<String>,
    pub(crate) bounds: Rect,
    pub(crate) alpha: f64,
}

pub(crate) fn window_owner_at_point(point: &Point) -> Result<Option<WindowOwner>, AdapterError> {
    let windows = on_screen_window_dictionaries()?
        .iter()
        .map(screen_window)
        .collect::<Result<Vec<_>, _>>()?;
    let own_executable = own_executable();
    let is_own = |pid: i32| {
        own_executable.is_some()
            && crate::system::renderer_kind::executable_path(pid)
                .and_then(|path| path.canonicalize().ok())
                == own_executable
    };
    let Some(window) = front_window_at(&windows, point, is_own) else {
        return Ok(None);
    };
    let instance = crate::system::process::process_identity::token_for_pid(window.pid)?
        .ok_or_else(|| {
            AdapterError::new(
                ErrorCode::AppUnresponsive,
                "The process that owns the window at the point exited while it was read",
            )
        })?;
    Ok(Some(WindowOwner {
        pid: crate::system::process::process_identity::from_pid_t(window.pid)?,
        process_instance: Some(instance),
        app_name: window.owner_name.clone(),
        window_id: Some(format!("w-{}", window.window_number)),
    }))
}

/// The frontmost window that can take a click at `point`, in the
/// front-to-back order the window server lists.
pub(crate) fn front_window_at<'a>(
    windows: &'a [ScreenWindow],
    point: &Point,
    is_own: impl Fn(i32) -> bool,
) -> Option<&'a ScreenWindow> {
    windows
        .iter()
        .filter(|window| window.alpha > 0.0 && contains(&window.bounds, point))
        .find(|window| !is_own(window.pid))
}

fn contains(bounds: &Rect, point: &Point) -> bool {
    bounds.width > 0.0
        && bounds.height > 0.0
        && point.x >= bounds.x
        && point.y >= bounds.y
        && point.x < bounds.x + bounds.width
        && point.y < bounds.y + bounds.height
}

fn screen_window(dictionary: &WindowDictionary) -> Result<ScreenWindow, AdapterError> {
    let missing = |field: &str| {
        AdapterError::new(
            ErrorCode::AppUnresponsive,
            format!("CoreGraphics window list omitted {field}"),
        )
    };
    let pid = int_field(dictionary, "kCGWindowOwnerPID")
        .and_then(|pid| i32::try_from(pid).ok())
        .ok_or_else(|| missing("kCGWindowOwnerPID"))?;
    Ok(ScreenWindow {
        pid,
        window_number: int_field(dictionary, "kCGWindowNumber")
            .ok_or_else(|| missing("kCGWindowNumber"))?,
        owner_name: string_field(dictionary, "kCGWindowOwnerName").filter(|name| !name.is_empty()),
        bounds: rect_field(dictionary, "kCGWindowBounds")
            .ok_or_else(|| missing("kCGWindowBounds"))?,
        alpha: int_or_float_field(dictionary, "kCGWindowAlpha").unwrap_or(1.0),
    })
}

fn own_executable() -> Option<PathBuf> {
    std::env::current_exe().ok()?.canonicalize().ok()
}

#[cfg(test)]
#[path = "window_at_point_tests.rs"]
mod tests;
