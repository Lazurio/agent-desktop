use super::*;

const TARGET: isize = 0x100;
const CHILD: isize = 0x200;
const OTHER: isize = 0x300;

fn pid(value: u32) -> Option<ProcessId> {
    Some(ProcessId::new(value))
}

#[test]
fn the_target_itself_holds_the_foreground() {
    assert!(foreground_reaches(
        TARGET,
        TARGET,
        Some(TARGET),
        (pid(1), pid(1))
    ));
}

#[test]
fn a_child_of_the_target_in_the_same_process_counts_as_the_target() {
    assert!(foreground_reaches(
        TARGET,
        CHILD,
        Some(TARGET),
        (pid(1), pid(1))
    ));
}

#[test]
fn a_child_owned_by_another_process_does_not_count() {
    assert!(!foreground_reaches(
        TARGET,
        CHILD,
        Some(TARGET),
        (pid(2), pid(1))
    ));
}

#[test]
fn a_child_whose_owner_cannot_be_read_does_not_count() {
    assert!(!foreground_reaches(
        TARGET,
        CHILD,
        Some(TARGET),
        (None, pid(1))
    ));
    assert!(!foreground_reaches(
        TARGET,
        CHILD,
        Some(TARGET),
        (pid(1), None)
    ));
}

#[test]
fn another_top_level_window_does_not_count() {
    assert!(!foreground_reaches(
        TARGET,
        OTHER,
        Some(OTHER),
        (pid(1), pid(1))
    ));
    assert!(!foreground_reaches(TARGET, CHILD, None, (pid(1), pid(1))));
}

#[test]
fn a_null_handle_never_holds_the_foreground() {
    assert!(!foreground_reaches(0, 0, None, (pid(1), pid(1))));
    assert!(!foreground_reaches(
        TARGET,
        0,
        Some(TARGET),
        (pid(1), pid(1))
    ));
}
