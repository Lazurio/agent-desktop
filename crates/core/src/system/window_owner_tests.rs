use super::*;

fn app(pid: u32, instance: Option<&str>) -> crate::AppInfo {
    crate::AppInfo {
        name: "Fixture".into(),
        pid: ProcessId::new(pid),
        bundle_id: None,
        process_instance: instance.map(str::to_owned),
        presentation: None,
    }
}

fn owner(pid: u32, instance: Option<&str>) -> WindowOwner {
    WindowOwner {
        pid: ProcessId::new(pid),
        process_instance: instance.map(str::to_owned),
        app_name: None,
        window_id: None,
    }
}

#[test]
fn the_same_pid_and_instance_own_the_window() {
    assert!(owner(7, Some("a")).is_owned_by(&app(7, Some("a"))));
}

#[test]
fn another_pid_does_not_own_the_window() {
    assert!(!owner(7, Some("a")).is_owned_by(&app(8, Some("a"))));
}

#[test]
fn a_recycled_pid_with_another_instance_does_not_own_the_window() {
    assert!(!owner(7, Some("a")).is_owned_by(&app(7, Some("b"))));
}

#[test]
fn a_pid_match_suffices_when_one_side_has_no_instance() {
    assert!(owner(7, None).is_owned_by(&app(7, Some("a"))));
    assert!(owner(7, Some("a")).is_owned_by(&app(7, None)));
}
