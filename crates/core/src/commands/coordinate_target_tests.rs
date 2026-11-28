use crate::adapter::{ActionOps, InputOps, ObservationOps, SystemOps};
use crate::{
    AdapterError, AppInfo, DragParams, MouseButton, MouseEvent, ProcessId, WindowOwner,
    context::CommandContext,
};
use serde_json::Value;
use std::sync::Mutex;

#[path = "coordinate_target_gesture_tests.rs"]
mod gesture_tests;

const TARGET_PID: u32 = 10;
const OTHER_PID: u32 = 20;

struct OwnerAdapter {
    owners: Vec<((f64, f64), Option<WindowOwner>)>,
    owner_known: bool,
    mouse_events: Mutex<Vec<MouseEvent>>,
    drags: Mutex<Vec<DragParams>>,
}

impl OwnerAdapter {
    fn new(owners: Vec<((f64, f64), Option<WindowOwner>)>) -> Self {
        Self {
            owners,
            owner_known: true,
            mouse_events: Mutex::new(Vec::new()),
            drags: Mutex::new(Vec::new()),
        }
    }

    fn owner_unknown() -> Self {
        Self {
            owner_known: false,
            ..Self::new(Vec::new())
        }
    }

    fn delivered(&self) -> usize {
        self.mouse_events.lock().unwrap().len() + self.drags.lock().unwrap().len()
    }
}

fn app(name: &str, pid: u32) -> AppInfo {
    AppInfo {
        name: name.into(),
        pid: ProcessId::new(pid),
        bundle_id: None,
        process_instance: Some(format!("instance-{pid}")),
        presentation: None,
    }
}

fn window_of(name: &str, pid: u32) -> Option<WindowOwner> {
    Some(WindowOwner {
        pid: ProcessId::new(pid),
        process_instance: Some(format!("instance-{pid}")),
        app_name: Some(name.into()),
        window_id: Some(format!("w-{pid}")),
    })
}

impl ObservationOps for OwnerAdapter {
    fn list_apps(&self, _deadline: crate::Deadline) -> Result<Vec<AppInfo>, AdapterError> {
        Ok(vec![app("Paint", TARGET_PID), app("Explorer", OTHER_PID)])
    }

    fn window_owner_at_point(
        &self,
        point: crate::Point,
        _deadline: crate::Deadline,
    ) -> Result<Option<WindowOwner>, AdapterError> {
        if !self.owner_known {
            return Err(AdapterError::not_supported("window_owner_at_point"));
        }
        Ok(self
            .owners
            .iter()
            .find(|((x, y), _)| *x == point.x && *y == point.y)
            .and_then(|(_, owner)| owner.clone()))
    }
}

impl ActionOps for OwnerAdapter {}

impl SystemOps for OwnerAdapter {
    crate::adapter::guarded_interaction_lease!();
}

impl InputOps for OwnerAdapter {
    fn mouse_event(
        &self,
        event: MouseEvent,
        _lease: &crate::InteractionLease,
    ) -> Result<crate::OperationReport, AdapterError> {
        self.mouse_events.lock().unwrap().push(event);
        Ok(crate::adapter::test_report())
    }

    fn drag(
        &self,
        params: DragParams,
        _lease: &crate::InteractionLease,
    ) -> Result<crate::OperationReport, AdapterError> {
        self.drags.lock().unwrap().push(params);
        Ok(crate::adapter::test_report())
    }
}

fn headed() -> CommandContext {
    CommandContext::default().with_headed(true)
}

fn guarded() -> CommandContext {
    headed().with_require_coordinate_target(true)
}

fn click(app: Option<&str>, context: &CommandContext, adapter: &OwnerAdapter) -> crate::AppError {
    try_click(app, context, adapter).unwrap_err()
}

fn try_click(
    app: Option<&str>,
    context: &CommandContext,
    adapter: &OwnerAdapter,
) -> Result<Value, crate::AppError> {
    crate::commands::mouse_click::execute(
        crate::commands::mouse_click::MouseClickArgs {
            x: 5.0,
            y: 6.0,
            button: MouseButton::Left,
            count: 1,
            modifiers: Vec::new(),
            app: app.map(str::to_owned),
        },
        adapter,
        context,
    )
}

fn assert_refused_unsent(error: &crate::AppError) {
    let AppErrorParts { code, delivery } = parts(error);
    assert_eq!(code, "POLICY_DENIED");
    assert_eq!(delivery, "not_delivered");
}

struct AppErrorParts {
    code: String,
    delivery: String,
}

fn parts(error: &crate::AppError) -> AppErrorParts {
    let crate::AppError::Adapter(adapter_error) = error else {
        panic!("expected an adapter error, got {error:?}");
    };
    let disposition = serde_json::to_value(adapter_error.disposition).unwrap();
    AppErrorParts {
        code: error.code().to_owned(),
        delivery: disposition["delivery"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    }
}

fn message(error: &crate::AppError) -> String {
    let crate::AppError::Adapter(adapter_error) = error else {
        panic!("expected an adapter error, got {error:?}");
    };
    adapter_error.message.clone()
}

#[test]
fn a_click_over_another_apps_window_is_refused_and_nothing_is_sent() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Explorer", OTHER_PID))]);

    let error = click(Some("Paint"), &headed(), &adapter);

    assert_refused_unsent(&error);
    assert_eq!(
        message(&error),
        "The window at (5, 6) belongs to Explorer, not Paint; bring the target window to the front and try again"
    );
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn a_click_over_the_target_apps_window_is_delivered() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Paint", TARGET_PID))]);

    try_click(Some("Paint"), &headed(), &adapter).expect("click is delivered");

    assert_eq!(adapter.mouse_events.lock().unwrap().len(), 1);
}

#[test]
fn a_recycled_pid_with_another_process_instance_is_not_the_target() {
    let mut recycled = window_of("Paint", TARGET_PID);
    if let Some(owner) = recycled.as_mut() {
        owner.process_instance = Some("instance-replaced".into());
    }
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), recycled)]);

    let error = click(Some("Paint"), &headed(), &adapter);

    assert_refused_unsent(&error);
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn a_point_with_no_window_is_refused() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), None)]);

    let error = click(Some("Paint"), &headed(), &adapter);

    assert_refused_unsent(&error);
    assert!(message(&error).starts_with("No application window is at (5, 6)"));
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn an_unknown_owner_refuses_when_a_target_app_is_named() {
    let adapter = OwnerAdapter::owner_unknown();

    let error = click(Some("Paint"), &headed(), &adapter);

    assert_refused_unsent(&error);
    assert!(message(&error).contains("could not tell which app owns the window at (5, 6)"));
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn a_target_app_that_is_not_running_is_refused() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Paint", TARGET_PID))]);

    let error = click(Some("Calculator"), &headed(), &adapter);

    let AppErrorParts { code, delivery } = parts(&error);
    assert_eq!(code, "APP_NOT_FOUND");
    assert_eq!(delivery, "not_delivered");
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn the_required_target_refuses_coordinates_without_an_app() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Paint", TARGET_PID))]);

    let error = click(None, &guarded(), &adapter);

    assert_refused_unsent(&error);
    assert!(message(&error).contains(super::REQUIRE_TARGET_FLAG));
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn the_required_target_still_delivers_when_the_app_owns_the_point() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Paint", TARGET_PID))]);

    try_click(Some("Paint"), &guarded(), &adapter).expect("click is delivered");

    assert_eq!(adapter.mouse_events.lock().unwrap().len(), 1);
}

#[test]
fn without_the_flag_or_an_app_coordinates_are_delivered_unchecked() {
    let adapter = OwnerAdapter::owner_unknown();

    try_click(None, &headed(), &adapter).expect("click is delivered");
    gesture_tests::drag(None, &adapter).expect("drag is delivered");

    assert_eq!(adapter.mouse_events.lock().unwrap().len(), 1);
    assert_eq!(adapter.drags.lock().unwrap().len(), 1);
}

#[test]
fn an_empty_app_name_is_invalid() {
    let adapter = OwnerAdapter::new(Vec::new());

    let error = click(Some("  "), &headed(), &adapter);

    assert_eq!(error.code(), "INVALID_ARGS");
    assert_eq!(adapter.delivered(), 0);
}

#[test]
fn a_covered_point_asks_the_agent_to_look_again_before_retrying() {
    let adapter = OwnerAdapter::new(vec![((5.0, 6.0), window_of("Explorer", OTHER_PID))]);

    let error = click(Some("Paint"), &headed(), &adapter);
    let payload = crate::ErrorPayload::from_app_error(&error);

    let recovery = payload.recovery.expect("a safe refusal carries recovery");
    assert_eq!(recovery.strategy, "inspect_state_then_retry_original");
    assert!(recovery.requires_fresh_snapshot);
}
