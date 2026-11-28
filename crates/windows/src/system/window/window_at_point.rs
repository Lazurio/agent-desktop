//! The top-level window at a screen point and the process that owns it, for
//! the coordinate target guard.
//!
//! `WindowFromPoint` walks the z-order the way the input system does: it
//! skips hidden and disabled windows and windows with `WS_EX_TRANSPARENT`,
//! so the agent cursor overlay is never the answer. `GA_ROOT` lifts the hit
//! child to its top-level window. A hosted application frame (A26-8) reports
//! the hosted application, the same identity `list-windows` and `list-apps`
//! report, so a guard naming that application matches its own frame.

use agent_desktop_core::{AdapterError, ErrorCode, Point, ProcessId, WindowOwner};

/// The window owner at `point`, in the physical pixels every other
/// coordinate in this crate speaks. `Ok(None)` is no window at all.
pub(crate) fn window_owner_at_point(point: &Point) -> Result<Option<WindowOwner>, AdapterError> {
    let Some(root) = top_level_at(point) else {
        return Ok(None);
    };
    let handle = root as super::window_enum::WindowHandle;
    let pid = owner_pid(handle).ok_or_else(|| {
        AdapterError::new(
            ErrorCode::AppUnresponsive,
            "The owner of the window at the point could not be read",
        )
    })?;
    let instance = crate::system::process_identity::token_for_pid(pid)?.ok_or_else(|| {
        AdapterError::new(
            ErrorCode::AppUnresponsive,
            "The process that owns the window at the point exited while it was read",
        )
    })?;
    Ok(Some(WindowOwner {
        pid,
        process_instance: Some(instance),
        app_name: crate::system::process_identity::process_image_name(pid),
        window_id: Some(super::window_ops::window_id(handle)),
    }))
}

fn owner_pid(handle: super::window_enum::WindowHandle) -> Option<ProcessId> {
    super::frame_identity::hosted_application_pid(handle)
        .or_else(|| super::window_identity::live_window_owner(handle))
}

#[cfg(target_os = "windows")]
fn top_level_at(point: &Point) -> Option<isize> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};

    let physical = POINT {
        x: screen_coordinate(point.x),
        y: screen_coordinate(point.y),
    };
    let hit = unsafe { WindowFromPoint(physical) };
    if hit.is_null() {
        return None;
    }
    let root = unsafe { GetAncestor(hit, GA_ROOT) };
    if root.is_null() {
        return Some(hit as isize);
    }
    Some(root as isize)
}

#[cfg(not(target_os = "windows"))]
fn top_level_at(point: &Point) -> Option<isize> {
    let _ = point;
    None
}

/// The pixel `SendInput` lands on for a coordinate: the mouse path rounds to
/// the nearest pixel, so the guard asks about the same one.
pub(crate) fn screen_coordinate(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

#[cfg(test)]
#[path = "window_at_point_tests.rs"]
mod tests;
