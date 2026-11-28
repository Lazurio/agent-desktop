//! The coordinate target guard. Physical pointer input aimed at screen
//! coordinates carries no element identity, so a window that covers the
//! intended app would receive it. When the caller names the app, every
//! delivery point is checked against the top-level window there, under the
//! interaction lease and before the first event, and nothing is sent when
//! another app's window, or no window, is at a point.

use crate::{
    AdapterError, AppError, AppInfo, Deadline, DeliverySemantics, ErrorCode, Point, WindowOwner,
    adapter::PlatformAdapter, context::CommandContext,
};
use serde_json::json;

/// The flag that makes a target app mandatory for coordinate input.
pub const REQUIRE_TARGET_FLAG: &str = "--require-target-for-coordinates";

/// The application a coordinate command's input must land in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CoordinateTarget<'a> {
    name: &'a str,
}

/// Returns the target the caller named, and refuses a command that aims at
/// bare coordinates without one when the context requires it.
/// `uses_coordinates` is whether any delivery point comes from coordinates
/// rather than an element ref.
pub(crate) fn coordinate_target<'a>(
    app: Option<&'a str>,
    uses_coordinates: bool,
    command: &str,
    context: &CommandContext,
) -> Result<Option<CoordinateTarget<'a>>, AppError> {
    if let Some(name) = app {
        if name.trim().is_empty() {
            return Err(AppError::invalid_input(
                "--app needs the name of the application that should receive the input",
            ));
        }
        return Ok(Some(CoordinateTarget { name }));
    }
    if uses_coordinates && context.requires_coordinate_target() {
        return Err(missing_target(command).into());
    }
    Ok(None)
}

/// Refuses, with nothing delivered, unless the top-level window at every
/// point belongs to `target`. A platform that cannot tell the owner refuses
/// too. No target means no check. Returns the owners it verified, which the
/// caller puts on the lease (`InteractionLease::with_verified_receivers`) so
/// an adapter that can re-read the window while it delivers holds the input
/// to them.
pub(crate) fn require_target_at_points(
    target: Option<CoordinateTarget<'_>>,
    points: &[&Point],
    adapter: &dyn PlatformAdapter,
    deadline: Deadline,
) -> Result<Vec<WindowOwner>, AppError> {
    let Some(target) = target else {
        return Ok(Vec::new());
    };
    let result = check_points(target, points, adapter, deadline);
    result.map_err(|error| match error {
        AppError::Adapter(error) => {
            AppError::Adapter(error.with_disposition(DeliverySemantics::not_delivered()))
        }
        other => other,
    })
}

fn check_points(
    target: CoordinateTarget<'_>,
    points: &[&Point],
    adapter: &dyn PlatformAdapter,
    deadline: Deadline,
) -> Result<Vec<WindowOwner>, AppError> {
    let candidates = crate::system::app_lookup::exact_apps(adapter, target.name, None, deadline)?;
    if candidates.is_empty() {
        return Err(AdapterError::new(
            ErrorCode::AppNotFound,
            format!("Application '{}' is not running", target.name),
        )
        .with_suggestion("Name the application as list-apps reports it")
        .into());
    }
    let mut verified = Vec::with_capacity(points.len());
    for point in points {
        let owner = adapter
            .window_owner_at_point((*point).clone(), deadline)
            .map_err(|error| owner_unknown(error, point, target))?;
        match owner {
            Some(owner) if owner_is_target(Some(&owner), &candidates) => verified.push(owner),
            owner => return Err(not_the_target(point, target, owner.as_ref()).into()),
        }
    }
    Ok(verified)
}

fn owner_is_target(owner: Option<&WindowOwner>, candidates: &[AppInfo]) -> bool {
    owner.is_some_and(|owner| candidates.iter().any(|app| owner.is_owned_by(app)))
}

fn missing_target(command: &str) -> AdapterError {
    AdapterError::new(
        ErrorCode::PolicyDenied,
        format!(
            "{command} at screen coordinates needs a target app, because this agent-desktop runs with {REQUIRE_TARGET_FLAG}"
        ),
    )
    .with_suggestion(
        "Pass --app <name> (the app argument over MCP) naming the application whose window is at the point, or use an element ref from a snapshot",
    )
    .with_details(json!({
        "check": "coordinate_target",
        "cause": "target_app_missing",
        "physical_delivery_started": false,
    }))
    .with_disposition(DeliverySemantics::not_delivered())
}

fn not_the_target(
    point: &Point,
    target: CoordinateTarget<'_>,
    owner: Option<&WindowOwner>,
) -> AdapterError {
    let (x, y) = (point.x, point.y);
    let message = match owner {
        Some(owner) => format!(
            "The window at ({x}, {y}) belongs to {}, not {}; bring the target window to the front and try again",
            owner_label(owner),
            target.name
        ),
        None => format!(
            "No application window is at ({x}, {y}), so it does not belong to {}; bring the target window to the front and try again",
            target.name
        ),
    };
    let mut details = json!({
        "check": "coordinate_target",
        "cause": "point_owned_by_another_app",
        "point": { "x": x, "y": y },
        "target_app": target.name,
        "physical_delivery_started": false,
    });
    if let Some(owner) = owner {
        details["owner"] = json!({ "pid": owner.pid, "app_name": owner.app_name });
    }
    AdapterError::new(ErrorCode::PolicyDenied, message)
        .with_suggestion(format!(
            "Bring {}'s window to the front so nothing covers the point (focus alone does not raise a window under every window manager), take a fresh screenshot or snapshot, and aim at a point inside its window",
            target.name
        ))
        .with_details(details)
}

fn owner_unknown(error: AdapterError, point: &Point, target: CoordinateTarget<'_>) -> AdapterError {
    if error.code == ErrorCode::Timeout {
        return error;
    }
    let (x, y) = (point.x, point.y);
    AdapterError::new(
        ErrorCode::PolicyDenied,
        format!(
            "agent-desktop could not tell which app owns the window at ({x}, {y}), so nothing was sent to {}",
            target.name
        ),
    )
    .with_suggestion(format!(
        "Use an element ref from a snapshot of {} instead of screen coordinates",
        target.name
    ))
    .with_platform_detail(error.message.clone())
    .with_details(json!({
        "check": "coordinate_target",
        "cause": "window_owner_unknown",
        "point": { "x": x, "y": y },
        "target_app": target.name,
        "source_code": error.code.as_str(),
        "physical_delivery_started": false,
    }))
}

fn owner_label(owner: &WindowOwner) -> String {
    owner
        .app_name
        .as_deref()
        .filter(|name| !name.is_empty())
        .map_or_else(|| format!("process {}", owner.pid), str::to_owned)
}

#[cfg(test)]
#[path = "coordinate_target_tests.rs"]
mod tests;
