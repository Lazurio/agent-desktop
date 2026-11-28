//! The receiver hold, the input worker's half of the coordinate target guard.
//!
//! The guard reads the window at each delivery point before the first event,
//! on a connection of its own, and passes the owners it verified on the
//! interaction lease. Between that read and an event another client could
//! grab the pointer or raise a window, and the event would go to it. So for
//! every event that picks a receiver, the worker holds the X server on its
//! input connection, reads the window under the pointer again on that same
//! connection, sends the event only when one of the verified owners is still
//! there, and then lets the server go. While the server is held it runs no
//! other client's request: a grab or a restack another client asks for waits
//! until the event has been delivered. Once a press is delivered, the X
//! server's own grab for it keeps the rest of the gesture with that window's
//! client until the last button is released.
//!
//! The events that pick a receiver are a move onto a point and a press while
//! no button is held, and the release that ends a gesture somewhere other
//! than where it was pressed (the drop of a drag). Moves while a button is
//! held go to the pressed window's client anyway and are not held.

use agent_desktop_core::{AdapterError, ErrorCode, WindowOwner};
use serde_json::json;

use super::sink::X11Sink;
use super::sink_error::SinkError;
use crate::input::release_guard::ReleaseGuard;
use crate::input::step::Step;
use crate::system::x11::window_at_point::GrabProbe;

type CheckPoint = ((i32, i32), GrabProbe);

pub(crate) struct ReceiverHold {
    receivers: Vec<WindowOwner>,
    pressed_at: Option<(i32, i32)>,
}

impl ReceiverHold {
    pub(crate) fn new(receivers: Vec<WindowOwner>) -> Self {
        Self {
            receivers,
            pressed_at: None,
        }
    }

    /// Sends `step` through `send`, inside a hold of the X server and after a
    /// fresh read of the window under the pointer, when the step picks a
    /// receiver and the input has verified owners.
    pub(crate) fn send(
        &mut self,
        guard: &mut ReleaseGuard<'_>,
        step: &Step,
        send: impl FnOnce(&mut ReleaseGuard<'_>) -> Result<(), AdapterError>,
    ) -> Result<(), AdapterError> {
        let Some((pixel, probe)) = self.check_point(guard, step)? else {
            return send(guard);
        };
        guard
            .sink()
            .hold_server()
            .map_err(SinkError::into_adapter)?;
        let outcome = self
            .check(guard.sink(), pixel, probe)
            .and_then(|()| send(guard));
        let released = guard
            .sink()
            .release_server()
            .map_err(SinkError::into_adapter);
        outcome?;
        released?;
        if let Step::Button { down, .. } = step {
            self.pressed_at = down.then_some(pixel);
        }
        Ok(())
    }

    fn check_point(
        &self,
        guard: &mut ReleaseGuard<'_>,
        step: &Step,
    ) -> Result<Option<CheckPoint>, AdapterError> {
        if self.receivers.is_empty() {
            return Ok(None);
        }
        let held = guard.held_buttons();
        let point = match step {
            Step::MoveTo { x, y } if held.is_empty() => Some(((*x, *y), GrabProbe::Probe)),
            Step::Button { down: true, .. } if held.is_empty() => {
                Some((pointer_at(guard)?, GrabProbe::Probe))
            }
            Step::Button { code, down: false } if held == [*code] => {
                let at = pointer_at(guard)?;
                (self.pressed_at != Some(at)).then_some((at, GrabProbe::Skip))
            }
            _ => None,
        };
        Ok(point)
    }

    fn check(
        &self,
        sink: &mut dyn X11Sink,
        pixel: (i32, i32),
        probe: GrabProbe,
    ) -> Result<(), AdapterError> {
        let owner = sink
            .owner_at(pixel, probe)
            .map_err(|error| owner_unknown(error, pixel))?;
        match owner {
            Some(owner)
                if self
                    .receivers
                    .iter()
                    .any(|verified| same_process(verified, &owner)) =>
            {
                Ok(())
            }
            owner => Err(receiver_changed(pixel, owner.as_ref())),
        }
    }
}

fn pointer_at(guard: &mut ReleaseGuard<'_>) -> Result<(i32, i32), AdapterError> {
    let read = guard.sink().pointer().map_err(SinkError::into_adapter)?;
    Ok((read.x, read.y))
}

fn same_process(verified: &WindowOwner, owner: &WindowOwner) -> bool {
    verified.pid == owner.pid && verified.process_instance == owner.process_instance
}

fn receiver_changed(pixel: (i32, i32), owner: Option<&WindowOwner>) -> AdapterError {
    let (x, y) = pixel;
    let now = owner.map_or_else(
        || "no application window".to_owned(),
        |owner| {
            owner
                .app_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| format!("process {}", owner.pid))
        },
    );
    let mut details = json!({
        "check": "coordinate_target",
        "cause": "receiver_changed_before_delivery",
        "point": { "x": x, "y": y },
    });
    if let Some(owner) = owner {
        details["owner"] = json!({ "pid": owner.pid, "app_name": owner.app_name });
    }
    AdapterError::new(
        ErrorCode::PolicyDenied,
        format!(
            "The window at ({x}, {y}) belonged to the target app when it was checked, but {now} is there now, so the event was not sent"
        ),
    )
    .with_suggestion(
        "Bring the target window to the front, take a fresh screenshot or snapshot, and try again",
    )
    .with_details(details)
}

fn owner_unknown(error: AdapterError, pixel: (i32, i32)) -> AdapterError {
    let (x, y) = pixel;
    AdapterError::new(
        ErrorCode::PolicyDenied,
        format!(
            "agent-desktop could not tell which app owns the window at ({x}, {y}) right before the event, so it was not sent"
        ),
    )
    .with_suggestion("Close the menu or dialog that holds the pointer, or use an element ref from a snapshot")
    .with_platform_detail(error.message.clone())
    .with_details(json!({
        "check": "coordinate_target",
        "cause": "window_owner_unknown",
        "point": { "x": x, "y": y },
        "source_code": error.code.as_str(),
    }))
}

#[cfg(test)]
#[path = "receiver_hold_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "receiver_hold_live_tests.rs"]
mod live_tests;
