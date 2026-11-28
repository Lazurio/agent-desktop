//! The process that receives a click at a screen point, for the coordinate
//! target guard.
//!
//! The system-wide accessibility hit test (`AXUIElementCopyElementAtPosition`)
//! names the element the window server finds at the point, and its process is
//! the one a physical click there reaches. It passes over click-through
//! windows the way a click does. The on-screen window list cannot: the Dock and
//! Notification Center each keep a full-screen window above every app window,
//! opaque in the list (`kCGWindowAlpha` 1) but click-through outside the Dock
//! itself and outside a banner, so reading the list front to back would name
//! one of them at every point. The hit test instead names the Dock only on the
//! Dock, Notification Center only on a banner, the frontmost app on its menu
//! bar, Finder on the desktop, and passes over the click-through agent cursor
//! overlay.
//!
//! The window list is read only to name the owner's window at the point and
//! the app, for the refusal message. A process that cannot answer the hit test
//! in time, or accessibility that is not allowed, fails the read, and the
//! guard refuses.

use std::path::PathBuf;

use accessibility_sys::{AXUIElementCreateSystemWide, kAXErrorAPIDisabled, kAXErrorSuccess};
use agent_desktop_core::{AdapterError, Deadline, ErrorCode, Point, Rect, WindowOwner};

use super::cg_window::{
    WindowDictionary, int_field, on_screen_window_dictionaries, rect_field, string_field,
};
use crate::tree::AXElement;

/// One on-screen window, for naming the receiver.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScreenWindow {
    pub(crate) pid: i32,
    pub(crate) window_number: i64,
    pub(crate) owner_name: Option<String>,
    pub(crate) bounds: Rect,
}

pub(crate) fn window_owner_at_point(
    point: &Point,
    deadline: Deadline,
) -> Result<Option<WindowOwner>, AdapterError> {
    let deadline = crate::tree::locator_deadline::from_operation(deadline)?;
    let pid = receiver_pid(point, deadline)?;
    if is_own_executable(pid) {
        return Err(AdapterError::new(
            ErrorCode::AppUnresponsive,
            "The accessibility hit test named agent-desktop itself at the point",
        ));
    }
    let windows = on_screen_window_dictionaries()?
        .iter()
        .filter_map(screen_window)
        .collect::<Vec<_>>();
    let window = window_of(&windows, pid, point);
    let instance =
        crate::system::process::process_identity::token_for_pid(pid)?.ok_or_else(|| {
            AdapterError::new(
                ErrorCode::AppUnresponsive,
                "The process that receives a click at the point exited while it was read",
            )
        })?;
    Ok(Some(WindowOwner {
        pid: crate::system::process::process_identity::from_pid_t(pid)?,
        process_instance: Some(instance),
        app_name: app_name(&windows, pid),
        window_id: window.map(|window| format!("w-{}", window.window_number)),
    }))
}

fn receiver_pid(point: &Point, deadline: std::time::Instant) -> Result<i32, AdapterError> {
    let system = AXElement(unsafe { AXUIElementCreateSystemWide() });
    if system.0.is_null() {
        return Err(unreadable(None));
    }
    let (error, hit) = crate::tree::properties::ax_ipc::element_at_position(
        &system,
        (point.x as f32, point.y as f32),
        deadline,
    );
    if error != kAXErrorSuccess || hit.is_null() {
        return Err(unreadable(Some(error)));
    }
    let hit = AXElement(hit);
    crate::tree::properties::ax_ipc::pid(&hit, deadline).map_err(|error| unreadable(Some(error)))
}

/// The owner's frontmost on-screen window that contains `point`, from a
/// list in the window server's front-to-back order.
pub(crate) fn window_of<'a>(
    windows: &'a [ScreenWindow],
    pid: i32,
    point: &Point,
) -> Option<&'a ScreenWindow> {
    windows
        .iter()
        .find(|window| window.pid == pid && contains(&window.bounds, point))
}

/// The owner's name from any of its on-screen windows: a click on the menu
/// bar reaches the frontmost app, whose own windows lie elsewhere.
pub(crate) fn app_name(windows: &[ScreenWindow], pid: i32) -> Option<String> {
    windows
        .iter()
        .filter(|window| window.pid == pid)
        .find_map(|window| window.owner_name.clone())
}

fn contains(bounds: &Rect, point: &Point) -> bool {
    bounds.width > 0.0
        && bounds.height > 0.0
        && point.x >= bounds.x
        && point.y >= bounds.y
        && point.x < bounds.x + bounds.width
        && point.y < bounds.y + bounds.height
}

fn screen_window(dictionary: &WindowDictionary) -> Option<ScreenWindow> {
    Some(ScreenWindow {
        pid: int_field(dictionary, "kCGWindowOwnerPID").and_then(|pid| i32::try_from(pid).ok())?,
        window_number: int_field(dictionary, "kCGWindowNumber")?,
        owner_name: string_field(dictionary, "kCGWindowOwnerName").filter(|name| !name.is_empty()),
        bounds: rect_field(dictionary, "kCGWindowBounds")?,
    })
}

fn is_own_executable(pid: i32) -> bool {
    let own = own_executable();
    own.is_some()
        && crate::system::renderer_kind::executable_path(pid)
            .and_then(|path| path.canonicalize().ok())
            == own
}

fn own_executable() -> Option<PathBuf> {
    std::env::current_exe().ok()?.canonicalize().ok()
}

fn unreadable(error: Option<i32>) -> AdapterError {
    let code = if error == Some(kAXErrorAPIDisabled) {
        ErrorCode::PermDenied
    } else {
        ErrorCode::AppUnresponsive
    };
    let mut failure = AdapterError::new(
        code,
        "The accessibility hit test could not say which app receives a click at the point",
    );
    if let Some(error) = error {
        failure = failure.with_platform_detail(format!("AXError {error}"));
    }
    failure
}

#[cfg(test)]
#[path = "window_at_point_tests.rs"]
mod tests;
