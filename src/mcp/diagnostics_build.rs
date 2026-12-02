//! The build script of this package (`build` in `Cargo.toml`). Lists this workspace's own Rust sources
//! and the modules they define, for `mcp/diagnostics.rs`: a tool's
//! stderr may name only a source file or module that exists in this engine, so text that merely looks
//! like one never reaches the server's log.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=.");
    println!("cargo:rerun-if-changed=../crates");
    let package = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace = package.parent().unwrap_or(&package).to_path_buf();
    let mut sources = Vec::new();
    collect(&package, "src", "agent_desktop", &mut sources);
    let crates = workspace.join("crates");
    let mut members: Vec<PathBuf> = std::fs::read_dir(&crates)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default();
    members.sort();
    for member in members {
        let Some(name) = package_name(&member.join("Cargo.toml")) else {
            continue;
        };
        let Some(dir) = member.file_name().and_then(|dir| dir.to_str()) else {
            continue;
        };
        collect(
            &member.join("src"),
            &format!("crates/{dir}/src"),
            &name.replace('-', "_"),
            &mut sources,
        );
    }
    let mut files: Vec<&str> = sources.iter().map(|(file, _)| file.as_str()).collect();
    files.sort_unstable();
    files.dedup();
    let mut modules: Vec<&str> = sources.iter().map(|(_, module)| module.as_str()).collect();
    modules.sort_unstable();
    modules.dedup();
    let mut out = String::new();
    write_list(&mut out, "SOURCE_FILES", &files);
    write_list(&mut out, "MODULES", &modules);
    let path = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("engine_sources.rs");
    std::fs::write(path, out).expect("write engine_sources.rs");
}

/// Every source file under `dir`, shown as `shown/<relative path>`, with the module it defines in
/// `crate_name`. Tests and build scripts are left out: they never run in a released engine.
fn collect(dir: &Path, shown: &str, crate_name: &str, out: &mut Vec<(String, String)>) {
    let mut stack = vec![(dir.to_path_buf(), Vec::<String>::new())];
    while let Some((current, segments)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Some(name) = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
            {
                continue;
            }
            if path.is_dir() {
                if name != "tests" && name != "target" {
                    let mut next = segments.clone();
                    next.push(name);
                    stack.push((path, next));
                }
                continue;
            }
            let Some(stem) = name.strip_suffix(".rs") else {
                continue;
            };
            if stem.ends_with("_tests")
                || stem.ends_with("_build")
                || stem == "tests"
                || stem == "build"
            {
                continue;
            }
            let file = segments
                .iter()
                .map(String::as_str)
                .chain([name.as_str()])
                .collect::<Vec<_>>()
                .join("/");
            let mut module = vec![crate_name.to_string()];
            module.extend(segments.iter().cloned());
            if !matches!(stem, "mod" | "lib" | "main") {
                module.push(stem.to_string());
            }
            out.push((format!("{shown}/{file}"), module.join("::")));
        }
    }
}

/// The `name` of a manifest's `[package]`.
fn package_name(manifest: &Path) -> Option<String> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let mut in_package = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        let Some(value) = line.strip_prefix("name") else {
            continue;
        };
        if in_package {
            let value = value.trim_start().strip_prefix('=')?.trim();
            return Some(value.trim_matches('"').to_string());
        }
    }
    None
}

fn write_list(out: &mut String, name: &str, items: &[&str]) {
    let _ = writeln!(out, "pub(crate) const {name}: &[&str] = &[");
    for item in items {
        let _ = writeln!(out, "    {item:?},");
    }
    let _ = writeln!(out, "];");
}
