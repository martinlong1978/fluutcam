// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window's crash watcher end to end (issue #67): `fluutcam` with
//! `FLUUT_TEST_CRASH` set crashes just after it starts, before any window
//! opens, and the watcher process leaves a report with the log's last
//! lines in `FLUUT_DATA_DIR/crashes`.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

fn data_dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Runs the window with `FLUUT_TEST_CRASH=<kind>`; fails after a minute
/// rather than hang (a debugger prompt on a crash, say).
fn crash_window(data: &Path, kind: &str) -> (ExitStatus, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fluutcam"))
        .env("FLUUT_DATA_DIR", data)
        .env("FLUUT_TEST_CRASH", kind)
        .env_remove("FLUUT_CRASH_WATCH")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            let out = child.wait_with_output().unwrap();
            return (
                out.status,
                String::from_utf8_lossy(&out.stderr).into_owned(),
            );
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "fluutcam did not end"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn reports(data: &Path) -> Vec<String> {
    fluut_core::crash::pending(&data.join("crashes"))
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect()
}

#[test]
fn a_stack_overflow_leaves_a_report_with_the_log_tail() {
    let data = data_dir("window-stack-overflow");
    let (status, stderr) = crash_window(&data, "stack-overflow");
    assert!(!status.success(), "{status:?}");
    let r = reports(&data);
    assert_eq!(r.len(), 1, "{r:?}\n{stderr}");
    let text = &r[0];
    let kind = if cfg!(windows) {
        "stack overflow"
    } else {
        "abort"
    };
    assert!(text.contains("Application: fluutcam\n"), "{text}");
    assert!(text.contains(&format!("Crash: {kind}\n")), "{text}");
    assert!(text.contains("Last log lines (from fluutcam.log"), "{text}");
    assert!(text.contains("INFO  fluutcam: FluutCAM "), "{text}");
    assert!(
        text.contains("crashing on purpose (FLUUT_TEST_CRASH=stack-overflow)"),
        "{text}"
    );
    assert!(stderr.contains("A crash report was saved"), "{stderr}");
    if cfg!(windows) {
        // The watcher ends with the child's status.
        assert_eq!(status.code(), Some(0xC000_00FD_u32 as i32));
    }
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn an_abort_leaves_a_report() {
    let data = data_dir("window-abort");
    let (_, stderr) = crash_window(&data, "abort");
    let r = reports(&data);
    assert_eq!(r.len(), 1, "{r:?}\n{stderr}");
    assert!(r[0].contains("Crash: abort\n"), "{}", r[0]);
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn a_panic_leaves_one_report_with_its_backtrace_and_log_tail() {
    let data = data_dir("window-panic");
    let (status, stderr) = crash_window(&data, "panic");
    assert_eq!(status.code(), Some(101), "{stderr}");
    let r = reports(&data);
    assert_eq!(r.len(), 1, "the panic hook's report only: {r:?}");
    let text = &r[0];
    assert!(text.contains("Crash: panic\n"), "{text}");
    assert!(text.contains("Backtrace:\n"), "{text}");
    // The panic is logged before the hook reads the log.
    assert!(
        text.contains("ERROR fluut_app::logging: panic at "),
        "{text}"
    );
    std::fs::remove_dir_all(&data).unwrap();
}
