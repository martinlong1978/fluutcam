// SPDX-License-Identifier: MIT OR Apache-2.0

//! The crash watcher (issue #67) with a child that really crashes: this
//! test program runs itself again with `FLUUT_TEST_CRASH` set, and the one
//! test that child runs crashes it.

use fluut_core::crash::{self, native};
use std::path::PathBuf;
use std::process::Command;

/// Crashes when run as the child (the variable is set); does nothing in a
/// normal test run.
#[test]
fn crash_when_asked() {
    if let Some(kind) = native::test_crash_asked() {
        crash::native::crash_now(&kind);
    }
}

fn run_crashing_child(kind: &str) -> (PathBuf, std::process::ExitStatus) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("native-{kind}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let log = root.join("fluutcam.log");
    std::fs::write(&log, "the last line before the crash\n").unwrap();
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "crash_when_asked", "--test-threads=1"])
        .env(native::TEST_CRASH_ENV, kind);
    let dir = root.join("crashes");
    let status = native::watch("fluut-test", cmd, &dir, Some(&log)).unwrap();
    (dir, status)
}

#[test]
fn a_stack_overflow_in_the_child_leaves_a_report() {
    let (dir, status) = run_crashing_child("stack-overflow");
    let n = native::native_crash(status).expect("a crash status");
    // Windows reports the overflow itself; on Unix Rust's guard-page
    // handler prints the overflow and aborts.
    let want = if cfg!(windows) {
        "stack overflow"
    } else {
        "abort"
    };
    assert_eq!(n.kind, want, "{status:?}");
    let reports = crash::pending(&dir);
    assert_eq!(reports.len(), 1, "{reports:?}");
    let text = std::fs::read_to_string(&reports[0]).unwrap();
    assert!(text.contains("Application: fluut-test\n"), "{text}");
    assert!(text.contains(&format!("Crash: {want}\n")), "{text}");
    assert!(text.contains("no backtrace"), "{text}");
    assert!(
        text.ends_with("the last line before the crash\n"),
        "the log tail: {text}"
    );
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn an_abort_in_the_child_leaves_a_report() {
    let (dir, status) = run_crashing_child("abort");
    assert_eq!(native::native_crash(status).map(|n| n.kind), Some("abort"));
    assert_eq!(crash::pending(&dir).len(), 1);
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn a_child_that_ends_normally_leaves_no_report() {
    let (dir, status) = run_crashing_child("none");
    assert!(status.success(), "{status:?}");
    assert!(crash::pending(&dir).is_empty());
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}
