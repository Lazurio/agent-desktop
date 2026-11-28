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
//! held go to the pressed window's client anyway and are not held. A press
//! or a release is checked at the point the plan last moved to, and inside
//! the hold the pointer must still be there, so a pointer another client
//! moved before the hold stops the event instead of sending it elsewhere.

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
    planned: Option<(i32, i32)>,
    pressed_at: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    Before,
    During,
}

impl ReceiverHold {
    pub(crate) fn new(receivers: Vec<WindowOwner>) -> Self {
        Self {
            receivers,
            planned: None,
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
        let checked = self.check_point(guard, step)?;
        if let Some((pixel, probe)) = checked {
            guard
                .sink()
                .hold_server()
                .map_err(SinkError::into_adapter)?;
            let outcome = self.held_send(guard, step, pixel, probe, send);
            let released = guard
                .sink()
                .release_server()
                .map_err(SinkError::into_adapter);
            outcome?;
            released?;
        } else {
            send(guard)?;
        }
        match step {
            Step::MoveTo { x, y } => self.planned = Some((*x, *y)),
            Step::Button { down: true, .. } if checked.is_some() => {
                self.pressed_at = checked.map(|(pixel, _)| pixel);
            }
            _ => {}
        }
        Ok(())
    }

    /// The owner read, then for a button the pointer read, then the event,
    /// all while the server is held. No other client can move the pointer
    /// in the hold, so a pointer away from the point means input this engine
    /// does not control; the press is not sent. A pointer that moved during
    /// the press, which only a physical device can do in the hold, is
    /// reported, because the press may have gone elsewhere.
    fn held_send(
        &self,
        guard: &mut ReleaseGuard<'_>,
        step: &Step,
        pixel: (i32, i32),
        probe: GrabProbe,
        send: impl FnOnce(&mut ReleaseGuard<'_>) -> Result<(), AdapterError>,
    ) -> Result<(), AdapterError> {
        let button = matches!(step, Step::Button { .. });
        self.check(guard.sink(), pixel, probe)?;
        if button {
            require_pointer_at(guard, pixel, Moment::Before)?;
        }
        send(guard)?;
        if button {
            require_pointer_at(guard, pixel, Moment::During)?;
        }
        Ok(())
    }

    /// The point a step is checked at: a move's destination, or for a press
    /// and the release that ends a drag the point the plan last moved to.
    /// The pointer itself is read only inside the hold.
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
                Some((self.planned_point()?, GrabProbe::Probe))
            }
            Step::Button { code, down: false } if held == [*code] => {
                let at = self.planned_point()?;
                (self.pressed_at != Some(at)).then_some((at, GrabProbe::Skip))
            }
            _ => None,
        };
        Ok(point)
    }

    fn planned_point(&self) -> Result<(i32, i32), AdapterError> {
        self.planned.ok_or_else(|| {
            AdapterError::new(
                ErrorCode::PolicyDenied,
                "A guarded button event came before any move to a checked point, so it was not sent",
            )
            .with_details(json!({
                "check": "coordinate_target",
                "cause": "no_checked_point",
            }))
        })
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

fn require_pointer_at(
    guard: &mut ReleaseGuard<'_>,
    pixel: (i32, i32),
    moment: Moment,
) -> Result<(), AdapterError> {
    let read = guard.sink().pointer().map_err(SinkError::into_adapter)?;
    if (read.x, read.y) == pixel {
        return Ok(());
    }
    let (x, y) = pixel;
    let (message, cause, started) = match moment {
        Moment::Before => (
            format!(
                "The pointer was moved away from ({x}, {y}) to ({}, {}) before the press, so the press was not sent",
                read.x, read.y
            ),
            "pointer_moved_before_delivery",
            false,
        ),
        Moment::During => (
            format!(
                "The pointer moved from ({x}, {y}) to ({}, {}) while the press was sent, so it may have reached another window",
                read.x, read.y
            ),
            "pointer_moved_during_delivery",
            true,
        ),
    };
    Err(AdapterError::new(ErrorCode::PolicyDenied, message)
        .with_suggestion(
            "Leave the mouse still while the agent works, take a fresh snapshot, and try again",
        )
        .with_details(json!({
            "check": "coordinate_target",
            "cause": cause,
            "point": { "x": x, "y": y },
            "pointer": { "x": read.x, "y": read.y },
            "physical_delivery_started": started,
        })))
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
