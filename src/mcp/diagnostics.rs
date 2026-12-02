//! What a tool call's child wrote to stderr, cut down to what may go to the server's own log: the level
//! and module of each tracing line with the engine error codes it names, and where in this workspace's
//! source a panic happened. Messages, span fields, paths outside the workspace and anything read from
//! the screen never pass: they may hold a person's names, files or window titles. A line of a message
//! over several lines can look like a record, so every module and file named comes from the lists the
//! build made of this engine's own sources (`diagnostics_build.rs`), never from the line.

use agent_desktop_core::ErrorCode;

mod sources {
    include!(concat!(env!("OUT_DIR"), "/engine_sources.rs"));
}

/// At most this many lines per call, then one line with how many more there were.
const MAX_LINES: usize = 20;

const LEVELS: [&str; 5] = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"];

/// Every engine error code; a test keeps it whole.
const CODES: [ErrorCode; 17] = [
    ErrorCode::PermDenied,
    ErrorCode::ElementNotFound,
    ErrorCode::AppNotFound,
    ErrorCode::ActionFailed,
    ErrorCode::ActionNotSupported,
    ErrorCode::StaleRef,
    ErrorCode::AmbiguousTarget,
    ErrorCode::WindowNotFound,
    ErrorCode::PlatformNotSupported,
    ErrorCode::Timeout,
    ErrorCode::InvalidArgs,
    ErrorCode::NotificationNotFound,
    ErrorCode::SnapshotNotFound,
    ErrorCode::SandboxNotFound,
    ErrorCode::PolicyDenied,
    ErrorCode::AppUnresponsive,
    ErrorCode::Internal,
];

/// The safe lines for the server's stderr from what the child of `tool` wrote to its own, each led by
/// `agent-desktop mcp: tool=<tool>`. `tool` is the catalog's path of the tool, never an argument.
pub(crate) fn safe_lines(tool: &str, stderr: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(stderr);
    let mut lines: Vec<String> = text.lines().filter_map(safe_line).collect();
    if lines.len() > MAX_LINES {
        let more = lines.len() - MAX_LINES;
        lines.truncate(MAX_LINES);
        lines.push(format!("more={more}"));
    }
    lines
        .into_iter()
        .map(|line| format!("agent-desktop mcp: tool={tool} {line}"))
        .collect()
}

/// One line of the child's stderr in its safe form, or nothing for a line that is neither a tracing
/// line nor the start of a panic, such as the rest of a message over several lines.
fn safe_line(line: &str) -> Option<String> {
    if let Some(place) = panic_place(line) {
        return Some(format!("panic at={place}"));
    }
    let (level, rest) = level_of(line)?;
    let (module, message) = match module_of(rest) {
        Some((module, message)) => (module, message),
        None => ("other", ""),
    };
    let codes = codes_in(message);
    match codes.is_empty() {
        true => Some(format!("level={level} module={module}")),
        false => Some(format!(
            "level={level} module={module} codes={}",
            codes.join(",")
        )),
    }
}

/// The level of a tracing line (`<timestamp>  WARN ...`) and what follows it.
fn level_of(line: &str) -> Option<(&'static str, &str)> {
    let mut rest = line.trim_start();
    for _ in 0..2 {
        let word = rest.split_whitespace().next()?;
        let after = rest[word.len()..].trim_start();
        if let Some(level) = LEVELS.iter().find(|level| **level == word) {
            return Some((level, after));
        }
        rest = after;
    }
    None
}

/// The module of a tracing line's target and the message after it. Spans come first, each a name with
/// its fields in braces and a colon (`call{app="Mail"}:`); their fields are skipped whole, quotes and
/// escapes included. Only a module of this engine counts; anything else gives nothing.
fn module_of(rest: &str) -> Option<(&str, &str)> {
    let mut at = 0;
    loop {
        let name_end = rest[at..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
            .map_or(rest.len(), |end| at + end);
        let next = rest[name_end..].chars().next();
        if next == Some('{') {
            let after = rest[skip_fields(rest, name_end)?..].strip_prefix(':')?;
            at = rest.len() - after.strip_prefix(' ').unwrap_or(after).len();
            continue;
        }
        if next != Some(' ') {
            return None;
        }
        let module = engine_module(rest[at..name_end].strip_suffix(':')?)?;
        return Some((module, &rest[name_end..]));
    }
}

/// Just past the closing brace of the fields that open at `open`, or nothing when they never close.
fn skip_fields(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for (offset, c) in text[open..].char_indices() {
        match (quoted, escaped, c) {
            (true, true, _) => escaped = false,
            (true, false, '\\') => escaped = true,
            (true, false, '"') => quoted = false,
            (true, false, _) => {}
            (false, _, '"') => quoted = true,
            (false, _, '{') => depth += 1,
            (false, _, '}') => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open + offset + 1);
                }
            }
            (false, _, _) => {}
        }
    }
    None
}

/// The longest module of this engine that `target` is or lies in, as the build listed it.
fn engine_module(target: &str) -> Option<&'static str> {
    let mut longest = None;
    let mut end = 0;
    for segment in target.split("::") {
        end += segment.len();
        if let Ok(found) = sources::MODULES.binary_search(&&target[..end]) {
            longest = Some(sources::MODULES[found]);
        }
        end += 2;
    }
    longest
}

/// The engine error codes a message names, each once, in the order of `CODES`.
fn codes_in(message: &str) -> Vec<&'static str> {
    let words: Vec<&str> = message
        .split(|c: char| !(c.is_ascii_uppercase() || c == '_'))
        .collect();
    CODES
        .iter()
        .map(ErrorCode::as_str)
        .filter(|code| words.contains(code))
        .collect()
}

/// The file a panic happened in, from Rust's `thread '<name>' panicked at <file>:<line>:<column>:`.
/// Only a source file of this engine, as the build listed it, is named (Windows' backslashes read as
/// slashes), and the name written is the list's own; any other place, such as a dependency's absolute
/// path, is `<elsewhere>`. Line and column are left out: they are digits from the line, and a forged
/// line could carry a person's number in them.
fn panic_place(line: &str) -> Option<&'static str> {
    let rest = line.strip_prefix("thread '")?;
    let (_, place) = rest.split_once("' panicked at ")?;
    let place = place.strip_suffix(':').unwrap_or(place);
    let mut parts = place.rsplitn(3, ':');
    let column = parts.next()?;
    let row = parts.next()?;
    let file = parts.next()?.replace('\\', "/");
    let numbers = [row, column]
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    let listed = sources::SOURCE_FILES
        .binary_search(&file.as_str())
        .ok()
        .map(|found| sources::SOURCE_FILES[found]);
    Some(match (numbers, listed) {
        (true, Some(file)) => file,
        _ => "<elsewhere>",
    })
}

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
mod tests;
