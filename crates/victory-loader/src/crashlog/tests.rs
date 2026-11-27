//! A crash ends its process, so each one runs in a child of the test binary
//! (as `thunks::tests` does), with the session's folder a temporary one.

use std::path::Path;
use std::process::{Command, Output};

/// Set in the children, so that the crashing tests do nothing in the parent.
const CHILD: &str = "VICTORY_CRASHLOG_CHILD";

fn run_child(test: &str, dir: &Path, crash_log: Option<&str>) -> Output {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env("VICTORY_CRASH_DIR", dir)
        .env_remove("VICTORY_CRASH_LOG");
    if let Some(value) = crash_log {
        command.env("VICTORY_CRASH_LOG", value);
    }
    command.output().unwrap()
}

/// The text of the one crash report in `dir`.
fn the_report(dir: &Path) -> String {
    let reports: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("crash-"))
        })
        .collect();
    assert_eq!(reports.len(), 1, "{reports:?}");
    std::fs::read_to_string(&reports[0]).unwrap()
}

fn in_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

#[test]
fn access_violation_child() {
    if !in_child() {
        return;
    }
    crate::report_crashes();
    super::add_calls(|out, thread, _| writeln!(out, "the calls of thread {thread}"));
    // SAFETY: a deliberate fault, in a child process: nothing is mapped at 0x10.
    unsafe { (0x10 as *mut u64).write_volatile(1) };
}

#[test]
fn an_unhandled_access_violation_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let out = run_child("crashlog::tests::access_violation_child", dir.path(), None);
    assert!(!out.status.success(), "the fault ends the child");
    let text = the_report(dir.path());
    let first = text.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("victory-crash kind=exception pid="),
        "{text}"
    );
    assert!(first.contains(" code=0xc0000005 at="), "{text}");
    for part in [
        "== what ==",
        "access violation",
        "(write 0x10",
        "== where ==",
        "== registers ==",
        "rip 0x",
    ] {
        assert!(text.contains(part), "{part} missing: {text}");
    }
    for part in [
        "== stack ==",
        "#0 ",
        "== calls ==",
        "the calls of thread",
        "== title ==",
        "== variables ==",
        "VICTORY_CRASH_DIR=",
        "== threads ==",
    ] {
        assert!(text.contains(part), "{part} missing: {text}");
    }
}

#[test]
fn panic_child() {
    if !in_child() {
        return;
    }
    crate::report_crashes();
    crate::log_crashes_to(std::env::temp_dir().join("victory-crashlog-test.log"));
    panic!("a panic for the report");
}

#[test]
fn a_panic_is_reported_with_its_message() {
    let dir = tempfile::tempdir().unwrap();
    let out = run_child("crashlog::tests::panic_child", dir.path(), None);
    assert!(!out.status.success(), "the panic fails the child's test");
    let text = the_report(dir.path());
    assert!(text.starts_with("victory-crash kind=panic pid="), "{text}");
    assert!(text.contains("a panic for the report"), "{text}");
    assert!(text.contains("== stack ==\n#0 "), "{text}");
}

#[test]
fn fatal_child() {
    if !in_child() {
        return;
    }
    crate::report_crashes();
    let path = super::fatal(super::Kind::DeviceRemoved, "the card went");
    println!("written to {path:?}");
}

#[test]
fn a_fatal_failure_says_where_its_report_is() {
    let dir = tempfile::tempdir().unwrap();
    let out = run_child("crashlog::tests::fatal_child", dir.path(), None);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("crash-"), "{said}");
    let text = the_report(dir.path());
    assert!(
        text.starts_with("victory-crash kind=device-removed pid="),
        "{text}"
    );
    assert!(text.contains("== what ==\nthe card went\n"), "{text}");
}

#[test]
fn zero_turns_the_reports_off() {
    let dir = tempfile::tempdir().unwrap();
    let out = run_child("crashlog::tests::fatal_child", dir.path(), Some("0"));
    assert!(String::from_utf8_lossy(&out.stdout).contains("written to None"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
