// SPDX-License-Identifier: MIT OR Apache-2.0

//! Crashes that are not panics (issue #67): access violations, stack
//! overflows, aborts.
//!
//! The workspace forbids `unsafe`, and a crash of this kind cannot be
//! handled safely inside the process that has it: its stack or heap may be
//! broken. So the window watches itself from outside. When `fluutcam`
//! starts, it starts itself again as a child process and waits for it
//! ([`watch_self`]); the child is the real window. When the child ends with
//! a crash status (a Windows exception code, or a signal such as `SIGSEGV`
//! or `SIGABRT`), the watcher writes the report: what kind of crash, the
//! status, and the last lines of the child's log. A panic still writes its
//! own report from inside, with a backtrace; the watcher then only adds how
//! the program ended. The watcher passes the child's exit status on.
//!
//! The watcher opens no window and reads no project. `FLUUT_CRASH_WATCH=0`
//! turns it off (to run the window under a debugger, say).

use super::{Crash, LOG_TAIL_LINES, format_report, log_tail, report_of, unix_time};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

/// `0` or `off` runs the program without the watcher. The watcher sets it
/// to [`CHILD`] for the process it watches.
pub const WATCH_ENV: &str = "FLUUT_CRASH_WATCH";

/// The value of [`WATCH_ENV`] in the watched process.
pub const CHILD: &str = "child";

/// `panic`, `abort` or `stack-overflow` makes the window crash on purpose
/// just after it starts, to try the crash report (tests and UAT).
pub const TEST_CRASH_ENV: &str = "FLUUT_TEST_CRASH";

/// A crash that is not a panic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCrash {
    /// In plain words: `stack overflow`, `access violation`, `abort`.
    pub kind: &'static str,
    /// The status as the operating system gave it.
    pub status: String,
}

/// Windows exception codes (NTSTATUS) that mean a crash.
const WINDOWS_CODES: &[(u32, &str)] = &[
    (0xC000_0005, "access violation"),
    (0xC000_0006, "in-page error"),
    (0xC000_001D, "illegal instruction"),
    (0xC000_0094, "integer division by zero"),
    (0xC000_0095, "integer overflow"),
    (0xC000_00FD, "stack overflow"),
    (0xC000_0374, "heap corruption"),
    // `abort()` in Rust and in the C runtime, and a detected stack buffer
    // overrun: both end with a fail-fast.
    (0xC000_0409, "abort"),
    (0x8000_0003, "breakpoint"),
];

/// Ctrl+C in a console: the user stopped the program.
const WINDOWS_CTRL_C: u32 = 0xC000_013A;

/// Signals that mean a crash, by number, for Linux (`linux`) and the BSDs
/// and macOS (others).
fn signal_kind(os: &str, signal: i32) -> Option<(&'static str, &'static str)> {
    let bus = if os == "linux" { 7 } else { 10 };
    Some(match signal {
        4 => ("illegal instruction", "SIGILL"),
        5 => ("breakpoint", "SIGTRAP"),
        6 => ("abort", "SIGABRT"),
        8 => ("arithmetic error", "SIGFPE"),
        11 => ("access violation", "SIGSEGV"),
        s if s == bus => ("bus error", "SIGBUS"),
        _ => return None,
    })
}

/// What an exit says, for the operating system `os`
/// (`std::env::consts::OS`): `code` is the exit code, `signal` the signal
/// that ended the process (Unix). `None` when it is no crash: a normal end,
/// an error status, a panic (status 101, which has a report of its own) or
/// a stop that the user or the system asked for (Ctrl+C, `kill`).
pub fn classify(os: &str, code: Option<i32>, signal: Option<i32>) -> Option<NativeCrash> {
    if let Some(s) = signal {
        let (kind, name) = signal_kind(os, s)?;
        return Some(NativeCrash {
            kind,
            status: format!("signal {s} ({name})"),
        });
    }
    if os != "windows" {
        return None;
    }
    // An exit code is a u32 on Windows; std hands it over as an i32.
    let c = code? as u32;
    let known = WINDOWS_CODES.iter().find(|(k, _)| *k == c).map(|(_, n)| *n);
    // Severity "error" (the top two bits): an exception nobody handled.
    let kind = known
        .or((c & 0xC000_0000 == 0xC000_0000 && c != WINDOWS_CTRL_C)
            .then_some("unhandled exception"))?;
    Some(NativeCrash {
        kind,
        status: format!("Windows exception code 0x{c:08X}"),
    })
}

/// [`classify`] for a real exit status of this platform.
pub fn native_crash(status: ExitStatus) -> Option<NativeCrash> {
    classify(std::env::consts::OS, status.code(), signal(status))
}

#[cfg(unix)]
fn signal(status: ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(&status)
}

#[cfg(not(unix))]
fn signal(_: ExitStatus) -> Option<i32> {
    None
}

/// The status for the watcher to exit with: the child's code, or on Unix
/// 128 plus the signal, as a shell reports it.
pub fn exit_code(status: ExitStatus) -> i32 {
    match (status.code(), signal(status)) {
        (Some(c), _) => c,
        (None, Some(s)) => 128 + s,
        (None, None) => 1,
    }
}

/// Records the native crash of process `pid` in `dir`. A report that the
/// process wrote itself (a panic that then aborted) gets a line on how the
/// program ended; otherwise a new report is written, ending with the last
/// lines of the log at `log`.
pub fn record(
    app: &str,
    dir: &Path,
    pid: u32,
    crash: &NativeCrash,
    log: Option<&Path>,
) -> io::Result<PathBuf> {
    if let Some(own) = report_of(dir, pid) {
        let mut f = std::fs::OpenOptions::new().append(true).open(&own)?;
        writeln!(
            f,
            "\nThe program then ended: {} ({}).",
            crash.kind, crash.status
        )?;
        return Ok(own);
    }
    let tail = log.and_then(|l| log_tail(l, LOG_TAIL_LINES));
    let t = unix_time();
    let text = format_report(app, t, &Crash::Native(crash.clone()), tail.as_ref());
    super::write_report_for(dir, t, pid, &text)
}

/// Starts `cmd` (the program again) as the watched child and waits for it.
/// A native crash is recorded in `dir` ([`record`]). Returns the child's
/// status. Fails only when the child cannot be started.
pub fn watch(
    app: &str,
    mut cmd: Command,
    dir: &Path,
    log: Option<&Path>,
) -> io::Result<ExitStatus> {
    let mut child = cmd.env(WATCH_ENV, CHILD).spawn()?;
    let pid = child.id();
    let status = loop {
        match child.wait() {
            Ok(s) => break s,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    };
    if let Some(n) = native_crash(status) {
        match record(app, dir, pid, &n, log) {
            Ok(path) => eprintln!(
                "{app}: the program crashed ({}). A crash report was saved to {}. It stays on this computer.",
                n.kind,
                path.display()
            ),
            Err(e) => eprintln!("{app}: the program crashed ({}); no report: {e}", n.kind),
        }
    }
    Ok(status)
}

/// What [`watch_self`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Watch {
    /// This process was the watcher; the child ended with this status.
    /// Exit with it.
    Ended(i32),
    /// Run the program in this process: it is the watched child, or the
    /// watcher is off or cannot start (the reason, to log).
    Run(Option<String>),
}

/// Starts the program again as a watched child and waits for it, unless
/// this process is the child or [`WATCH_ENV`] turns the watcher off. Call
/// it first in `main`, before the log starts (the child starts it). `log`
/// is the log file the child will write.
pub fn watch_self(app: &str, log: Option<PathBuf>) -> Watch {
    match std::env::var(WATCH_ENV).as_deref() {
        Ok(CHILD) => return Watch::Run(None),
        Ok("0" | "off") => {
            return Watch::Run(Some(format!("the crash watcher is off ({WATCH_ENV})")));
        }
        _ => {}
    }
    let Some(dir) = super::crash_dir() else {
        return Watch::Run(Some(
            "no crash watcher: the data folder is unknown".to_owned(),
        ));
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return Watch::Run(Some(format!("no crash watcher: {e}"))),
    };
    let mut cmd = Command::new(exe);
    cmd.args(std::env::args_os().skip(1));
    match watch(app, cmd, &dir, log.as_deref()) {
        Ok(status) => Watch::Ended(exit_code(status)),
        Err(e) => Watch::Run(Some(format!("no crash watcher: {e}"))),
    }
}

/// The crash [`TEST_CRASH_ENV`] asks for, if any.
pub fn test_crash_asked() -> Option<String> {
    std::env::var(TEST_CRASH_ENV)
        .ok()
        .filter(|v| matches!(v.as_str(), "panic" | "abort" | "stack-overflow"))
}

/// Crashes this process on purpose: `panic`, `abort` or `stack-overflow`.
/// Anything else does nothing.
pub fn crash_now(kind: &str) {
    match kind {
        "panic" => panic!("a test crash ({TEST_CRASH_ENV}=panic)"),
        "abort" => std::process::abort(),
        "stack-overflow" => {
            std::hint::black_box(deeper(0));
        }
        _ => {}
    }
}

/// Recursion with no end, for the stack-overflow test crash.
fn deeper(n: u64) -> u64 {
    let frame = std::hint::black_box([n; 512]);
    if frame[0] == u64::MAX {
        return 0;
    }
    deeper(frame[1] + 1).wrapping_add(frame[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(code: u32) -> Option<NativeCrash> {
        classify("windows", Some(code as i32), None)
    }

    #[test]
    fn windows_exception_codes_are_crashes() {
        let so = win(0xC000_00FD).unwrap();
        assert_eq!(so.kind, "stack overflow");
        assert_eq!(so.status, "Windows exception code 0xC00000FD");
        assert_eq!(win(0xC000_0005).unwrap().kind, "access violation");
        assert_eq!(win(0xC000_0409).unwrap().kind, "abort");
        assert_eq!(win(0xC000_0374).unwrap().kind, "heap corruption");
        assert_eq!(win(0xC000_0142).unwrap().kind, "unhandled exception");
    }

    #[test]
    fn ordinary_ends_are_not_crashes_on_windows() {
        for code in [0, 1, 2, 3, 101, 0xC000_013A] {
            assert_eq!(win(code), None, "{code:#x}");
        }
        assert_eq!(classify("windows", None, None), None);
    }

    #[test]
    fn crash_signals_are_crashes_on_unix() {
        let segv = classify("linux", None, Some(11)).unwrap();
        assert_eq!(segv.kind, "access violation");
        assert_eq!(segv.status, "signal 11 (SIGSEGV)");
        assert_eq!(classify("linux", None, Some(6)).unwrap().kind, "abort");
        assert_eq!(classify("linux", None, Some(7)).unwrap().kind, "bus error");
        assert_eq!(classify("macos", None, Some(10)).unwrap().kind, "bus error");
        assert_eq!(classify("macos", None, Some(7)), None, "SIGEMT on macOS");
    }

    #[test]
    fn stops_and_exit_codes_are_not_crashes_on_unix() {
        // SIGHUP, SIGINT, SIGKILL, SIGPIPE, SIGTERM: asked for, not crashes.
        for s in [1, 2, 9, 13, 15] {
            assert_eq!(classify("linux", None, Some(s)), None, "{s}");
        }
        for c in [0, 1, 101, 134, 139] {
            assert_eq!(classify("linux", Some(c), None), None, "{c}");
        }
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fluut-native-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_native_crash_writes_a_report_with_the_log_tail() {
        let d = temp("record");
        let log = d.join("fluutcam.log");
        std::fs::write(&log, "first\nlast line before the crash\n").unwrap();
        let crashes = d.join("crashes");
        let n = win(0xC000_0005).unwrap();
        let p = record("fluutcam", &crashes, 77, &n, Some(&log)).unwrap();
        assert!(p.to_string_lossy().ends_with("-77.txt"));
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("Application: fluutcam\n"), "{t}");
        assert!(t.contains("Crash: access violation\n"), "{t}");
        assert!(t.ends_with("first\nlast line before the crash\n"), "{t}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_panic_report_of_the_same_process_gets_how_it_ended() {
        let d = temp("append");
        let own = super::super::write_report_for(&d, 3, 88, "PANIC REPORT\n").unwrap();
        let n = win(0xC000_0409).unwrap();
        assert_eq!(record("fluutcam", &d, 88, &n, None).unwrap(), own);
        let t = std::fs::read_to_string(&own).unwrap();
        assert_eq!(
            t,
            "PANIC REPORT\n\nThe program then ended: abort (Windows exception code 0xC0000409).\n"
        );
        assert_eq!(super::super::pending(&d).len(), 1, "one report, not two");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_known_test_crashes_are_asked_for() {
        // Nothing set in the test environment.
        assert_eq!(test_crash_asked(), None);
        crash_now("nothing");
    }
}
