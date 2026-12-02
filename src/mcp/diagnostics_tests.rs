use super::*;

fn lines(stderr: &str) -> Vec<String> {
    safe_lines("screenshot", stderr.as_bytes())
}

/// Text a person may have on their screen or disk, in the shapes the engine's own lines could carry it.
const PERSONAL: [&str; 7] = [
    "jana.novakova@example.cz",
    "/Users/jana.novakova/Documents/Smlouva Novák.pdf",
    "C:\\Users\\Jana\\Desktop\\výplatní páska.xlsx",
    "Re: Diagnóza pacienta",
    "Heslo123!",
    "Jana Nováková",
    "+420 777 123 456",
];

fn assert_no_personal(output: &[String]) {
    let joined = output.join("\n");
    for text in PERSONAL {
        assert!(!joined.contains(text), "{text:?} leaked into {joined:?}");
    }
    for word in [
        "jana", "Jana", "novakova", "Novák", "Users", "Smlouva", "Heslo", "Diagn",
    ] {
        assert!(!joined.contains(word), "{word:?} leaked into {joined:?}");
    }
}

#[test]
fn keeps_level_module_and_codes_of_a_tracing_line_without_its_message() {
    let output = lines(
        "2026-12-01T22:00:01.123456Z  WARN agent_desktop_macos::system::screenshot: screencapture \
         failed for window \"Smlouva Novák.pdf\" of jana.novakova@example.cz: TIMEOUT\n",
    );

    assert_eq!(
        output,
        [
            "agent-desktop mcp: tool=screenshot level=WARN module=agent_desktop_macos::system::screenshot codes=TIMEOUT"
        ]
    );
    assert_no_personal(&output);
}

#[test]
fn skips_span_fields_whole_with_quotes_braces_and_escapes() {
    let output = lines(
        "2026-12-01T22:00:01Z ERROR call{app=\"Mail {Jana Nováková}\" title=\"Re: Diagnóza \\\"pacienta\\\" }:\"}:\
         snapshot{path=\"/Users/jana.novakova/Documents/Smlouva Novák.pdf\"}: agent_desktop_core::snapshot: \
         PERM_DENIED and STALE_REF for Heslo123!\n",
    );

    assert_eq!(
        output,
        [
            "agent-desktop mcp: tool=screenshot level=ERROR module=agent_desktop_core::snapshot codes=PERM_DENIED,STALE_REF"
        ]
    );
    assert_no_personal(&output);
}

#[test]
fn names_no_module_that_is_not_the_engines() {
    for line in [
        "2026-12-01T22:00:01Z  WARN /Users/jana.novakova/Documents: TIMEOUT",
        "2026-12-01T22:00:01Z  WARN Jana Nováková: hello",
        "2026-12-01T22:00:01Z  WARN hyper::client: jana.novakova@example.cz",
        "2026-12-01T22:00:01Z  WARN agent_desktop_Jana::x: hello",
        "2026-12-01T22:00:01Z  WARN call{app=\"never closed: agent_desktop_core::x: hi",
        "2026-12-01T22:00:01Z  WARN call{a=1} agent_desktop_core::x: no colon after the span",
    ] {
        let output = lines(line);
        assert_eq!(output.len(), 1, "{line}");
        assert!(
            output[0].contains("module=other"),
            "{line} gave {:?}",
            output[0]
        );
        assert_no_personal(&output);
    }
}

#[test]
fn drops_lines_that_are_no_tracing_line_such_as_the_rest_of_a_message() {
    let output = lines(
        "2026-12-01T22:00:01Z  WARN agent_desktop_macos::input: typing into the field\n\
         Heslo123! for jana.novakova@example.cz\n\
         +420 777 123 456\n\
         \n",
    );

    assert_eq!(
        output,
        ["agent-desktop mcp: tool=screenshot level=WARN module=agent_desktop_macos::input"]
    );
}

#[test]
fn names_a_panic_by_its_place_in_the_workspace_only() {
    let output = lines(
        "thread 'main' panicked at crates/macos/src/system/screenshot.rs:212:9:\n\
         called `Option::unwrap()` on a `None` value for /Users/jana.novakova/Documents/Smlouva Novák.pdf\n\
         note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    );

    assert_eq!(
        output,
        ["agent-desktop mcp: tool=screenshot panic at=crates/macos/src/system/screenshot.rs"]
    );
    assert_no_personal(&output);
}

#[test]
fn names_a_panic_elsewhere_without_its_path_or_thread() {
    for line in [
        "thread 'jana.novakova' panicked at /Users/jana.novakova/.cargo/registry/src/index.crates.io-6f17d22bba15001f/x-1.0.0/src/lib.rs:1:1:",
        "thread 'main' panicked at /rustc/abc123/library/core/src/option.rs:2009:5:",
        "thread 'main' panicked at src/../../Users/jana/x.rs:1:1:",
        "thread 'main' panicked at crates/macos/src/Jana Nováková.rs:1:1:",
        "thread 'main' panicked at C:\\Users\\Jana\\Desktop\\výplatní páska.xlsx:1:1:",
        "thread 'main' panicked at src/lib.rs:x:1:",
    ] {
        let output = lines(line);
        assert_eq!(
            output,
            ["agent-desktop mcp: tool=screenshot panic at=<elsewhere>"],
            "{line}"
        );
        assert_no_personal(&output);
    }
}

#[test]
fn keeps_at_most_twenty_lines_and_counts_the_rest() {
    let stderr = "2026-12-01T22:00:01Z  WARN agent_desktop_core::x: m\n".repeat(25);

    let output = lines(&stderr);

    assert_eq!(output.len(), 21);
    assert_eq!(output[20], "agent-desktop mcp: tool=screenshot more=5");
}

#[test]
fn says_nothing_for_an_empty_or_unreadable_stderr() {
    assert!(lines("").is_empty());
    assert!(safe_lines("screenshot", &[0xff, 0xfe, b'\n', 0x80]).is_empty());
}

#[test]
fn knows_every_engine_error_code() {
    fn listed(code: ErrorCode) -> bool {
        match code {
            ErrorCode::PermDenied
            | ErrorCode::ElementNotFound
            | ErrorCode::AppNotFound
            | ErrorCode::ActionFailed
            | ErrorCode::ActionNotSupported
            | ErrorCode::StaleRef
            | ErrorCode::AmbiguousTarget
            | ErrorCode::WindowNotFound
            | ErrorCode::PlatformNotSupported
            | ErrorCode::Timeout
            | ErrorCode::InvalidArgs
            | ErrorCode::NotificationNotFound
            | ErrorCode::SnapshotNotFound
            | ErrorCode::SandboxNotFound
            | ErrorCode::PolicyDenied
            | ErrorCode::AppUnresponsive
            | ErrorCode::Internal => CODES.contains(&code),
        }
    }
    assert!(CODES.iter().cloned().all(listed));
    let names: std::collections::BTreeSet<&str> = CODES.iter().map(ErrorCode::as_str).collect();
    assert_eq!(names.len(), CODES.len());
}

#[test]
fn a_private_value_over_several_lines_cannot_pass_as_a_panic_place() {
    let output = lines(
        "2026-12-02T00:40:41Z  WARN agent_desktop_core::session: ignoring an unreadable manifest \
         /Users/jana.novakova/agent-desktop-home/Smlouva\n\
         thread 'main' panicked at src/patient_diagnosis.rs:1:1:\n\
         thread 'main' panicked at crates/core/src/jana_novakova.rs:2:2:\n",
    );

    assert_eq!(
        output,
        [
            "agent-desktop mcp: tool=screenshot level=WARN module=agent_desktop_core::session",
            "agent-desktop mcp: tool=screenshot panic at=<elsewhere>",
            "agent-desktop mcp: tool=screenshot panic at=<elsewhere>",
        ]
    );
    assert_no_personal(&output);
    assert!(!output.join("\n").contains("patient"));
}

#[test]
fn a_private_value_over_several_lines_cannot_pass_as_a_module() {
    let output = lines(
        "2026-12-02T00:40:41Z  WARN agent_desktop_core::session: ignoring an unreadable manifest of\n\
         2026-12-02T00:40:41Z ERROR agent_desktop_core::patient_diagnosis::jana_novakova: TIMEOUT\n\
         2026-12-02T00:40:41Z ERROR agent_desktop_secret::x: hi\n",
    );

    assert_eq!(
        output,
        [
            "agent-desktop mcp: tool=screenshot level=WARN module=agent_desktop_core::session",
            "agent-desktop mcp: tool=screenshot level=ERROR module=agent_desktop_core codes=TIMEOUT",
            "agent-desktop mcp: tool=screenshot level=ERROR module=other",
        ]
    );
    assert!(!output.join("\n").contains("patient"));
    assert_no_personal(&output);
}

#[test]
fn names_an_inline_module_by_the_engine_module_it_lies_in() {
    let output =
        lines("2026-12-02T00:40:41Z  WARN agent_desktop_macos::system::screenshot::imp: waited\n");

    assert_eq!(
        output,
        [
            "agent-desktop mcp: tool=screenshot level=WARN module=agent_desktop_macos::system::screenshot"
        ]
    );
}

#[test]
fn names_a_windows_panic_place_with_slashes() {
    let output = lines(
        "thread 'main' panicked at crates\\windows\\src\\system\\fixture\\test_support.rs:291:23:\n\
         thread 'main' panicked at src\\mcp\\diagnostics.rs:10:5:\n",
    );

    assert_eq!(
        output,
        [
            "agent-desktop mcp: tool=screenshot panic at=crates/windows/src/system/fixture/test_support.rs",
            "agent-desktop mcp: tool=screenshot panic at=src/mcp/diagnostics.rs",
        ]
    );
}

#[test]
fn lists_this_engines_sources_sorted_for_lookup() {
    for list in [sources::SOURCE_FILES, sources::MODULES] {
        assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
    }
    assert!(sources::SOURCE_FILES.contains(&"src/mcp/diagnostics.rs"));
    assert!(sources::SOURCE_FILES.contains(&"crates/macos/src/system/screenshot.rs"));
    assert!(
        !sources::SOURCE_FILES
            .iter()
            .any(|file| file.ends_with("_tests.rs"))
    );
    assert!(sources::MODULES.contains(&"agent_desktop::mcp::diagnostics"));
    assert!(sources::MODULES.contains(&"agent_desktop_macos::system::screenshot"));
}

#[test]
fn a_forged_panic_in_a_real_file_carries_none_of_its_digits() {
    let output = lines(
        "2026-12-02T00:40:41Z  WARN agent_desktop_core::session: ignoring an unreadable manifest of\n\
         thread 'main' panicked at src/mcp/diagnostics.rs:420777123456:1:\n\
         thread 'main' panicked at crates/macos/src/system/screenshot.rs:1985:0612:\n",
    );

    assert_eq!(
        output,
        [
            "agent-desktop mcp: tool=screenshot level=WARN module=agent_desktop_core::session",
            "agent-desktop mcp: tool=screenshot panic at=src/mcp/diagnostics.rs",
            "agent-desktop mcp: tool=screenshot panic at=crates/macos/src/system/screenshot.rs",
        ]
    );
    let joined = output.join("\n");
    for digits in ["420777123456", "1985", "0612"] {
        assert!(!joined.contains(digits), "{digits} leaked into {joined:?}");
    }
}
