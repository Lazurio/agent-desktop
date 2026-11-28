//! The window at a screen point and the process that owns it, for the
//! coordinate target guard. X11 only: a Wayland compositor does not tell a
//! client which surface is under a point, and Xwayland sees only X clients,
//! so on Wayland the read is unsupported and the guard refuses.
//!
//! The root's children are listed bottom to top, so the topmost viewable
//! child whose input region holds the point is the window the server sends a
//! click to. The input region is the shape extension's, which is how the
//! click-through agent cursor overlay (an empty input region) and other
//! click-through overlays are passed over. A reparenting window manager puts
//! the client inside a frame it owns; the owner is the first window, at the hit
//! or below it along the children that hold the point (the X server's
//! `TranslateCoordinates`), that carries `WM_STATE` or `_NET_WM_PID`, read
//! through XRes and then `_NET_WM_PID`, and its process instance comes from
//! `/proc`.
//!
//! An active pointer grab sends every pointer event to the grabbing client,
//! whatever window is under the point. The read first tries a grab of its own:
//! when another client holds one, the receiver is not the window at the point,
//! so the read fails and the guard refuses. A grab it gets is released at once.
//!
//! This read is the guard's check before delivery. The input worker repeats
//! it on its own connection while it holds the X server (`owner_on`), right
//! before each event that picks a receiver, so no other client can grab the
//! pointer or restack windows between that read and the event.

use agent_desktop_core::{AdapterError, Deadline, ErrorCode, Point, ProcessId, WindowOwner};
use x11rb::connection::Connection as _;
use x11rb::protocol::shape::{ConnectionExt as _, SK};
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt, EventMask, GrabMode, GrabStatus, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

use super::stacking::bounded;
use crate::system::display::display_server::{DisplayServer, session_server};
use crate::tree::Extents;

const CLIENT_SEARCH_DEPTH: usize = 3;
const MAX_STACK: usize = 4_096;

/// One child of the root as the guard reads it. `input` is the shape input
/// region relative to the window's origin; `None` is the whole window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StackEntry {
    pub(crate) window: Window,
    pub(crate) viewable: bool,
    pub(crate) bounds: Extents,
    pub(crate) input: Option<Vec<Extents>>,
}

pub(crate) fn window_owner_at_point(
    point: &Point,
    deadline: Deadline,
) -> Result<Option<WindowOwner>, AdapterError> {
    let DisplayServer::X11(display) = session_server() else {
        return Err(AdapterError::not_supported("window_owner_at_point"));
    };
    let pixel = crate::tree::hit_test::hit_guard::pixel(point.x, point.y)
        .ok_or_else(|| AdapterError::new(ErrorCode::InvalidArgs, "The point is out of range"))?;
    let read_deadline = super::stacking::capped(deadline)
        .ok_or_else(|| AdapterError::timeout("No time was left to read the window at the point"))?;
    bounded(
        read_deadline,
        Err(AdapterError::timeout(
            "The X server did not say which window is at the point in time",
        )),
        move || read_owner(&display, pixel),
    )
}

fn read_owner(display: &str, pixel: (i32, i32)) -> Result<Option<WindowOwner>, AdapterError> {
    let (connection, root) = super::control_display::open(display).ok_or_else(unreadable)?;
    owner_on(&connection, root, pixel, GrabProbe::Probe)
}

/// Whether a read first checks that no other client holds the pointer grab.
/// While a button this engine pressed is held, the X server's own grab for
/// that press is active, so the probe would always fail and is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GrabProbe {
    Probe,
    Skip,
}

/// The owner of the window at `pixel`, read on `connection`.
pub(crate) fn owner_on(
    connection: &RustConnection,
    root: Window,
    pixel: (i32, i32),
    probe: GrabProbe,
) -> Result<Option<WindowOwner>, AdapterError> {
    if probe == GrabProbe::Probe && pointer_grabbed_elsewhere(connection, root)? {
        return Err(grabbed_elsewhere());
    }
    let children = connection
        .query_tree(root)
        .map_err(|_| unreadable())?
        .reply()
        .map_err(|_| unreadable())?
        .children;
    if children.len() > MAX_STACK {
        return Err(unreadable());
    }
    let stack = children
        .iter()
        .map(|window| stack_entry(connection, *window))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(unreadable)?;
    let Some(hit) = front_hit(&stack, pixel) else {
        return Ok(None);
    };
    let client = client_at(connection, root, hit, pixel, CLIENT_SEARCH_DEPTH).unwrap_or(hit);
    let pid = super::resource_owner::pid(connection, client)
        .or_else(|| wm_pid(connection, client))
        .ok_or_else(unreadable)?;
    let facts = crate::system::process::process_facts::read(pid).ok_or_else(|| {
        AdapterError::new(
            ErrorCode::AppUnresponsive,
            "The process that owns the window at the point could not be read",
        )
    })?;
    Ok(Some(WindowOwner {
        pid: ProcessId::new(pid),
        process_instance: Some(facts.instance),
        app_name: Some(facts.comm).filter(|name| !name.is_empty()),
        window_id: Some(format!("x11-{client}")),
    }))
}

/// Whether another client holds an active pointer grab. A grab of this
/// connection's own is taken and released at once; X answers AlreadyGrabbed
/// or Frozen while another client holds the pointer.
fn pointer_grabbed_elsewhere(
    connection: &RustConnection,
    root: Window,
) -> Result<bool, AdapterError> {
    let status = connection
        .grab_pointer(
            false,
            root,
            EventMask::NO_EVENT,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            x11rb::CURRENT_TIME,
        )
        .map_err(|_| unreadable())?
        .reply()
        .map_err(|_| unreadable())?
        .status;
    match status {
        GrabStatus::SUCCESS => {
            connection
                .ungrab_pointer(x11rb::CURRENT_TIME)
                .map_err(|_| unreadable())?;
            connection.flush().map_err(|_| unreadable())?;
            Ok(false)
        }
        GrabStatus::ALREADY_GRABBED | GrabStatus::FROZEN => Ok(true),
        _ => Err(unreadable()),
    }
}

/// The topmost viewable window whose input region holds `pixel`, from a
/// stack listed bottom to top.
pub(crate) fn front_hit(stack: &[StackEntry], pixel: (i32, i32)) -> Option<Window> {
    stack
        .iter()
        .rev()
        .find(|entry| entry.viewable && takes_input_at(entry, pixel))
        .map(|entry| entry.window)
}

fn takes_input_at(entry: &StackEntry, pixel: (i32, i32)) -> bool {
    use crate::tree::hit_test::hit_guard::admits;
    if !admits(entry.bounds, pixel) {
        return false;
    }
    let local = (pixel.0 - entry.bounds.x, pixel.1 - entry.bounds.y);
    entry
        .input
        .as_ref()
        .is_none_or(|region| region.iter().any(|rect| admits(*rect, local)))
}

fn stack_entry(connection: &RustConnection, window: Window) -> Option<StackEntry> {
    let attributes = connection
        .get_window_attributes(window)
        .ok()?
        .reply()
        .ok()?;
    let geometry = connection.get_geometry(window).ok()?.reply().ok()?;
    let border = i32::from(geometry.border_width);
    let input = connection
        .shape_get_rectangles(window, SK::INPUT)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| {
            reply
                .rectangles
                .iter()
                .map(|rect| Extents {
                    x: i32::from(rect.x) + border,
                    y: i32::from(rect.y) + border,
                    width: i32::from(rect.width),
                    height: i32::from(rect.height),
                })
                .collect()
        });
    Some(StackEntry {
        window,
        viewable: attributes.map_state == MapState::VIEWABLE,
        bounds: Extents {
            x: i32::from(geometry.x),
            y: i32::from(geometry.y),
            width: i32::from(geometry.width) + 2 * border,
            height: i32::from(geometry.height) + 2 * border,
        },
        input,
    })
}

/// The client window at `pixel`, from `window` down: only along the child the
/// X server says holds the point, so a sibling beside the point never stands
/// in for the window that receives the input.
fn client_at(
    connection: &RustConnection,
    root: Window,
    window: Window,
    pixel: (i32, i32),
    depth: usize,
) -> Option<Window> {
    let x = i16::try_from(pixel.0).ok()?;
    let y = i16::try_from(pixel.1).ok()?;
    let mut current = window;
    for _ in 0..=depth {
        if is_client(connection, current) {
            return Some(current);
        }
        let child = connection
            .translate_coordinates(root, current, x, y)
            .ok()?
            .reply()
            .ok()?
            .child;
        if child == x11rb::NONE {
            return None;
        }
        current = child;
    }
    None
}

fn is_client(connection: &RustConnection, window: Window) -> bool {
    has_property(connection, window, b"WM_STATE") || wm_pid(connection, window).is_some()
}

fn has_property(connection: &RustConnection, window: Window, name: &[u8]) -> bool {
    let Some(atom) = intern(connection, name) else {
        return false;
    };
    connection
        .get_property(false, window, atom, AtomEnum::ANY, 0, 0)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| reply.type_ != u32::from(AtomEnum::NONE))
}

fn wm_pid(connection: &RustConnection, window: Window) -> Option<u32> {
    let atom = intern(connection, b"_NET_WM_PID")?;
    let reply = connection
        .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    reply.value32()?.next().filter(|pid| *pid != 0)
}

fn intern(connection: &RustConnection, name: &[u8]) -> Option<u32> {
    Some(connection.intern_atom(true, name).ok()?.reply().ok()?.atom).filter(|atom| *atom != 0)
}

fn grabbed_elsewhere() -> AdapterError {
    AdapterError::new(
        ErrorCode::AppUnresponsive,
        "Another client holds the pointer grab, so input would go to it, not to the window at the point",
    )
}

fn unreadable() -> AdapterError {
    AdapterError::new(
        ErrorCode::AppUnresponsive,
        "The X server could not say which window is at the point",
    )
}

#[cfg(test)]
#[path = "window_at_point_tests.rs"]
mod tests;
