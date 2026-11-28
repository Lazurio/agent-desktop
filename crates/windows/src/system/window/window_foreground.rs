//! Whether a top-level window holds the desktop foreground.
//!
//! `GetForegroundWindow` can name a child of the window that is in front: an
//! Electron `BaseWindow` hosts its content in `WebContentsView` child HWNDs,
//! and the child that took activation is what the foreground query returns.
//! A foreground handle counts for the target when it is the target itself, or
//! when its `GA_ROOT` ancestor is the target and the same process owns both.
//! The owner check keeps a cross-process child (a reparented foreign window)
//! from passing as the target; the stored process instance is still checked
//! by the caller, so a recycled handle stays refused.

use agent_desktop_core::ProcessId;

/// The pure predicate behind [`is_foreground_root`]: `foreground` is the
/// handle the desktop reports, `foreground_root` its `GA_ROOT` ancestor, and
/// the owners are the processes that own the foreground and the target.
pub(crate) fn foreground_reaches(
    target: isize,
    foreground: isize,
    foreground_root: Option<isize>,
    owners: (Option<ProcessId>, Option<ProcessId>),
) -> bool {
    if target == 0 || foreground == 0 {
        return false;
    }
    if foreground == target {
        return true;
    }
    let same_owner = matches!(owners, (Some(foreground_owner), Some(target_owner)) if foreground_owner == target_owner);
    foreground_root == Some(target) && same_owner
}

/// Whether `handle` is the foreground window, or the top-level window whose
/// child holds the foreground.
#[cfg(target_os = "windows")]
pub(crate) fn is_foreground_root(handle: super::window_enum::WindowHandle) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow};

    let foreground = unsafe { GetForegroundWindow() };
    if foreground.is_null() {
        return false;
    }
    if foreground == handle {
        return true;
    }
    let root = unsafe { GetAncestor(foreground, GA_ROOT) };
    let root = (!root.is_null()).then_some(root as isize);
    foreground_reaches(
        handle as isize,
        foreground as isize,
        root,
        (
            super::window_identity::live_window_owner(foreground),
            super::window_identity::live_window_owner(handle),
        ),
    )
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn is_foreground_root(handle: super::window_enum::WindowHandle) -> bool {
    let _ = handle;
    false
}

#[cfg(test)]
#[path = "window_foreground_tests.rs"]
mod tests;
