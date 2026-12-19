// SPDX-License-Identifier: MIT OR Apache-2.0

//! Local crash reports (design D14 §6, spec 06 §6.4).
//!
//! A panic hook writes a text report (message, location, backtrace,
//! version, operating system, the last log lines) to the crash directory.
//! A crash that is not a panic (an access violation, a stack overflow, an
//! abort) is caught from outside: the window runs in a child process that a
//! small watcher process waits for, and the watcher writes the report
//! ([`native`], issue #67). A report holds no project data. At the next
//! start the program tells the user about unread reports and offers to
//! show them. **FluutCAM sends nothing**: the window's dialog can open a
//! prefilled GitHub issue in the browser ([`issue`]), which the user reads
//! and submits from their own account.

pub mod issue;
pub mod native;

use crate::build_info;
use std::ffi::OsString;
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Overrides the data directory (tests, portable installs).
pub const DATA_DIR_ENV: &str = "FLUUT_DATA_DIR";

/// The user data directory for `os` (`std::env::consts::OS`); `env` reads
/// environment variables.
pub fn data_dir_from(os: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = var(DATA_DIR_ENV) {
        return Some(d);
    }
    match os {
        "windows" => var("LOCALAPPDATA").map(|d| d.join("FluutCAM")),
        "macos" => var("HOME").map(|h| h.join("Library/Application Support/FluutCAM")),
        _ => var("XDG_DATA_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".local/share")))
            .map(|d| d.join("fluutcam")),
    }
}

/// Where crash reports go: `<data dir>/crashes`.
pub fn crash_dir() -> Option<PathBuf> {
    data_dir_from(std::env::consts::OS, |k| std::env::var_os(k)).map(|d| d.join("crashes"))
}

/// What a crash report says about the panic.
#[derive(Clone, Debug, Default)]
pub struct PanicFacts {
    pub message: String,
    /// `file:line:column`.
    pub location: Option<String>,
    pub thread: Option<String>,
    pub backtrace: String,
}

/// What stopped the program.
#[derive(Clone, Debug)]
pub enum Crash {
    /// A Rust panic, seen by the panic hook.
    Panic(PanicFacts),
    /// A crash that is not a panic, seen by the watcher.
    Native(native::NativeCrash),
}

impl Crash {
    /// The `Crash:` line of the report: `panic`, or the native kind.
    pub fn kind(&self) -> &str {
        match self {
            Crash::Panic(_) => "panic",
            Crash::Native(n) => n.kind,
        }
    }
}

/// How many log lines a report ends with.
pub const LOG_TAIL_LINES: usize = 60;

/// How much of the end of the log [`log_tail`] reads at most.
const LOG_TAIL_BYTES: u64 = 64 * 1024;

/// The last lines of a log, for the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogTail {
    /// The log's file name (no folder, so no user name).
    pub file: String,
    /// The lines, each ending in a newline.
    pub lines: String,
}

/// The last `n` lines of the log at `path`, or `None` when it cannot be
/// read. Reads only the end of the file, so a long log costs nothing.
pub fn log_tail(path: &Path, n: usize) -> Option<LogTail> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(LOG_TAIL_BYTES);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<&str> = text.lines().collect();
    if start > 0 && !lines.is_empty() {
        // The first line read is cut off.
        lines.remove(0);
    }
    let keep = &lines[lines.len().saturating_sub(n)..];
    let mut out = String::new();
    for l in keep {
        out.push_str(l);
        out.push('\n');
    }
    Some(LogTail {
        file: path
            .file_name()
            .map_or_else(String::new, |f| f.to_string_lossy().into_owned()),
        lines: out,
    })
}

/// The text of a report. `log` is the end of the program's log; `None`
/// when the program keeps no log (the command line) or it cannot be read.
pub fn format_report(app: &str, unix_time: u64, crash: &Crash, log: Option<&LogTail>) -> String {
    let mut t = format!(
        "FluutCAM crash report\n\
         This file stays on your computer. Nothing in it has been sent anywhere,\n\
         and it holds no project data.\n\
         \n\
         Application: {app}\n\
         Version: {}\n\
         Operating system: {} {}\n\
         Time (Unix seconds): {unix_time}\n\
         Crash: {}\n",
        build_info::version_string(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        crash.kind(),
    );
    match crash {
        Crash::Panic(f) => t.push_str(&format!(
            "Thread: {}\n\
             Panic: {}\n\
             Location: {}\n\
             \n\
             Backtrace:\n{}\n",
            f.thread.as_deref().unwrap_or("unnamed"),
            f.message,
            f.location.as_deref().unwrap_or("unknown"),
            f.backtrace.trim_end(),
        )),
        Crash::Native(n) => t.push_str(&format!(
            "Exit status: {}\n\
             \n\
             The program stopped without a Rust panic, so there is no backtrace.\n",
            n.status
        )),
    }
    t.push('\n');
    match log {
        Some(l) => {
            t.push_str(&format!(
                "Last log lines (from {}, at most {LOG_TAIL_LINES}):\n",
                l.file
            ));
            t.push_str(&l.lines);
        }
        None => t.push_str("Last log lines: none (no log file).\n"),
    }
    t
}

/// Writes `text` as a new `crash-<time>-<pid>.txt` in `dir`, for this
/// process.
pub fn write_report(dir: &Path, unix_time: u64, text: &str) -> io::Result<PathBuf> {
    write_report_for(dir, unix_time, std::process::id(), text)
}

/// Writes `text` as a new `crash-<time>-<pid>.txt` in `dir`, for the
/// process `pid` (the watcher writes for its child). The user's home
/// folder in it becomes `~` ([`mask_own_home`]).
pub fn write_report_for(dir: &Path, unix_time: u64, pid: u32, text: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("crash-{unix_time}-{pid}.txt"));
    std::fs::write(&path, mask_own_home(text))?;
    Ok(path)
}

/// [`mask_home`] with this user's home folder and this platform's rules;
/// the text unchanged when the home folder is unknown.
pub fn mask_own_home(text: &str) -> String {
    match std::env::home_dir() {
        Some(h) => mask_home(text, &h.to_string_lossy(), cfg!(windows)),
        None => text.to_owned(),
    }
}

/// Replaces every `home` (the user's home folder) in `text` with `~`, so a
/// report names no user (issue #67): in panic messages, log lines and
/// anywhere else. On Windows (`windows`) the match ignores case and takes
/// `/` and `\` as the same. A match must end the folder name, so the home
/// `C:\Users\ann` leaves `C:\Users\anne` alone. A home of fewer than three
/// characters (`/`, `C:\`) is not masked.
pub fn mask_home(text: &str, home: &str, windows: bool) -> String {
    let home: Vec<char> = home.trim_end_matches(['/', '\\']).chars().collect();
    if home.len() < 3 {
        return text.to_owned();
    }
    let sep = |c: char| c == '/' || c == '\\';
    let same = |a: char, b: char| {
        a == b || (windows && ((sep(a) && sep(b)) || a.to_lowercase().eq(b.to_lowercase())))
    };
    let t: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < t.len() {
        let end = i + home.len();
        let hit = end <= t.len()
            && t[i..end].iter().zip(&home).all(|(a, b)| same(*a, *b))
            && t.get(end)
                .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-')));
        if hit {
            out.push('~');
            i = end;
        } else {
            out.push(t[i]);
            i += 1;
        }
    }
    out
}

/// The unseen report that process `pid` wrote, if any.
pub fn report_of(dir: &Path, pid: u32) -> Option<PathBuf> {
    let end = format!("-{pid}.txt");
    pending(dir).into_iter().find(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(&end))
    })
}

fn is_report(p: &Path) -> bool {
    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        n.starts_with("crash-") && n.ends_with(".txt") && !n.ends_with(".seen.txt")
    })
}

/// Reports in `dir` nobody has been told about yet, oldest name first.
pub fn pending(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_report(p))
        .collect();
    v.sort();
    v
}

/// Marks a report as seen by renaming it to `crash-….seen.txt`, so the user
/// is not asked twice. The file stays for the user to keep or delete.
pub fn mark_seen(path: &Path) -> io::Result<PathBuf> {
    let seen = path.with_extension("seen.txt");
    std::fs::rename(path, &seen)?;
    Ok(seen)
}

/// Tells the user about pending reports and, when `ask` is set, offers to
/// print them. All reports are marked seen afterwards. Returns how many
/// there were.
pub fn offer_to_show(
    dir: &Path,
    ask: bool,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> io::Result<usize> {
    let reports = pending(dir);
    if reports.is_empty() {
        return Ok(0);
    }
    writeln!(
        out,
        "fluut: the last run crashed. {} report(s) saved in {}.\n\
         Nothing was sent. You can read or delete the files.",
        reports.len(),
        dir.display()
    )?;
    if ask {
        write!(out, "Show the report now? [y/N] ")?;
        out.flush()?;
        let mut answer = String::new();
        input.read_line(&mut answer)?;
        if answer.trim().eq_ignore_ascii_case("y") {
            for r in &reports {
                writeln!(
                    out,
                    "\n--- {} ---\n{}",
                    r.display(),
                    std::fs::read_to_string(r)?
                )?;
            }
        }
    }
    for r in &reports {
        mark_seen(r)?;
    }
    Ok(reports.len())
}

pub(crate) fn unix_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Installs the panic hook for the program `app`. The report goes to `dir`
/// and ends with the last lines of the log at `log`, if any; the previous
/// hook still runs first, so the usual panic message is still shown (and,
/// in the window, logged before the log is read).
/// Panics caught by [`fluut_cam::region::catch_quiet`] (region retries) are
/// skipped: neither a report nor a message.
pub fn install_in(app: &'static str, dir: PathBuf, log: Option<PathBuf>) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // A panic inside a region operation is retried there or becomes a
        // diagnostic on the toolpath; it is not a crash.
        if fluut_cam::region::in_catch_quiet() {
            return;
        }
        previous(info);
        let message = match info.payload().downcast_ref::<&str>() {
            Some(s) => (*s).to_owned(),
            None => info
                .payload()
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "(non-text panic payload)".to_owned()),
        };
        let facts = PanicFacts {
            message,
            location: info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())),
            thread: std::thread::current().name().map(str::to_owned),
            backtrace: std::backtrace::Backtrace::force_capture().to_string(),
        };
        let tail = log.as_deref().and_then(|l| log_tail(l, LOG_TAIL_LINES));
        let t = unix_time();
        let text = format_report(app, t, &Crash::Panic(facts), tail.as_ref());
        // A failing write must not turn into a second panic.
        if let Ok(path) = write_report(&dir, t, &text) {
            eprintln!(
                "{app}: a crash report was saved to {}. It stays on this computer.",
                path.display()
            );
        }
    }));
}

/// [`install_in`] with the default [`crash_dir`]; does nothing when the
/// data directory is unknown. `log` is the program's log file, if it keeps
/// one. Returns the directory.
pub fn install(app: &'static str, log: Option<PathBuf>) -> Option<PathBuf> {
    let dir = crash_dir()?;
    install_in(app, dir.clone(), log);
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let m: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |k| m.get(k).map(OsString::from)
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fluut-crash-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn data_dir_per_platform() {
        let e = env(&[("LOCALAPPDATA", "/L"), ("HOME", "/h")]);
        assert_eq!(data_dir_from("windows", &e), Some("/L/FluutCAM".into()));
        assert_eq!(
            data_dir_from("macos", &e),
            Some("/h/Library/Application Support/FluutCAM".into())
        );
        assert_eq!(
            data_dir_from("linux", &e),
            Some("/h/.local/share/fluutcam".into())
        );
        let x = env(&[("XDG_DATA_HOME", "/x"), ("HOME", "/h")]);
        assert_eq!(data_dir_from("linux", &x), Some("/x/fluutcam".into()));
        assert_eq!(data_dir_from("linux", env(&[])), None);
    }

    #[test]
    fn override_wins_on_every_platform() {
        let e = env(&[(DATA_DIR_ENV, "/data"), ("HOME", "/h")]);
        assert_eq!(data_dir_from("macos", &e), Some("/data".into()));
        assert_eq!(data_dir_from("windows", env(&[(DATA_DIR_ENV, "")])), None);
    }

    fn panic(message: &str) -> Crash {
        Crash::Panic(PanicFacts {
            message: message.into(),
            location: Some("a.rs:1:2".into()),
            thread: Some("main".into()),
            backtrace: "frame 0
frame 1
"
            .into(),
        })
    }

    #[test]
    fn report_names_version_system_panic_and_backtrace() {
        let t = format_report("fluut", 42, &panic("boom"), None);
        assert!(t.starts_with(
            "FluutCAM crash report
"
        ));
        assert!(t.contains(
            "Application: fluut
"
        ));
        assert!(t.contains(&format!(
            "Version: {}
",
            build_info::version_string()
        )));
        assert!(t.contains(&format!(
            "Operating system: {} {}
",
            std::env::consts::OS,
            std::env::consts::ARCH
        )));
        assert!(t.contains(
            "Time (Unix seconds): 42
Crash: panic
"
        ));
        assert!(t.contains(
            "Thread: main
Panic: boom
Location: a.rs:1:2
"
        ));
        assert!(t.contains(
            "Backtrace:
frame 0
frame 1

"
        ));
        assert!(t.contains("no project data"));
        assert!(
            t.ends_with(
                "Last log lines: none (no log file).
"
            ),
            "{t}"
        );
    }

    #[test]
    fn unknown_facts_are_spelled_out() {
        let t = format_report("fluutcam", 0, &Crash::Panic(PanicFacts::default()), None);
        assert!(t.contains(
            "Thread: unnamed
"
        ));
        assert!(t.contains(
            "Location: unknown
"
        ));
    }

    #[test]
    fn a_native_report_names_the_crash_and_has_no_backtrace() {
        let n = native::classify("windows", Some(0xC000_00FD_u32 as i32), None).unwrap();
        let t = format_report("fluutcam", 7, &Crash::Native(n), None);
        assert!(
            t.contains(
                "Crash: stack overflow
"
            ),
            "{t}"
        );
        assert!(
            t.contains(
                "Exit status: Windows exception code 0xC00000FD
"
            ),
            "{t}"
        );
        assert!(t.contains("no backtrace"), "{t}");
        assert!(!t.contains("Backtrace:"), "{t}");
    }

    #[test]
    fn a_report_ends_with_the_log_tail() {
        let dir = temp("tail");
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("fluutcam.log");
        let lines: String = (0..200)
            .map(|i| {
                format!(
                    "line {i}
"
                )
            })
            .collect();
        std::fs::write(&log, lines).unwrap();
        let tail = log_tail(&log, LOG_TAIL_LINES).unwrap();
        assert_eq!(tail.file, "fluutcam.log", "the name only, no folder");
        assert_eq!(tail.lines.lines().count(), LOG_TAIL_LINES);
        assert!(tail.lines.starts_with(&format!(
            "line {}
",
            200 - LOG_TAIL_LINES
        )));
        assert!(tail.lines.ends_with(
            "line 199
"
        ));
        let t = format_report("fluutcam", 1, &panic("boom"), Some(&tail));
        assert!(
            t.ends_with(&format!(
                "Last log lines (from fluutcam.log, at most {LOG_TAIL_LINES}):
{}",
                tail.lines
            )),
            "{t}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_short_log_gives_all_its_lines_and_a_missing_one_none() {
        let dir = temp("short");
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("fluutcam.log");
        std::fs::write(
            &log, "one
two",
        )
        .unwrap();
        assert_eq!(
            log_tail(&log, 50).unwrap().lines,
            "one
two
"
        );
        assert_eq!(log_tail(&dir.join("missing.log"), 50), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_long_log_is_read_from_its_end_only() {
        let dir = temp("long");
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("fluutcam.log");
        // Far more than the part that is read; the first line read is cut.
        let lines: String = (0..20_000)
            .map(|i| {
                format!(
                    "a longer line {i}
"
                )
            })
            .collect();
        std::fs::write(&log, lines).unwrap();
        let tail = log_tail(&log, 3).unwrap();
        assert_eq!(
            tail.lines,
            "a longer line 19997
a longer line 19998
a longer line 19999
"
        );
        let all = log_tail(&log, usize::MAX).unwrap();
        assert!(all.lines.starts_with("a longer line "), "no cut line");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_home_folder_becomes_a_tilde() {
        let t = "panic: cannot read /home/ann/part.fluut\nlog: /home/ann\n/home/anne/x /home/ann";
        assert_eq!(
            mask_home(t, "/home/ann/", false),
            "panic: cannot read ~/part.fluut\nlog: ~\n/home/anne/x ~"
        );
        // Unix paths keep their case.
        assert_eq!(mask_home("/HOME/ANN/x", "/home/ann", false), "/HOME/ANN/x");
    }

    #[test]
    fn on_windows_the_home_folder_matches_in_any_case_and_with_either_slash() {
        let home = r"C:\Users\Ann";
        let t = r"C:\Users\Ann\a.fluut c:\users\ann\b C:/Users/ANN/c C:\Users\Anne\d";
        assert_eq!(
            mask_home(t, home, true),
            r"~\a.fluut ~\b ~/c C:\Users\Anne\d"
        );
        assert_eq!(
            mask_home(t, home, false),
            t.replace(r"C:\Users\Ann\a", r"~\a")
        );
    }

    #[test]
    fn a_tiny_home_masks_nothing() {
        assert_eq!(mask_home("/a/b", "/", false), "/a/b");
        assert_eq!(mask_home(r"C:\x", r"C:\", true), r"C:\x");
    }

    #[test]
    fn a_written_report_names_no_home_folder() {
        let Some(home) = std::env::home_dir() else {
            return;
        };
        let home = home.to_string_lossy().into_owned();
        let dir = temp("masked");
        let text = format!(
            "Panic: cannot read {home}{}part.fluut\n",
            std::path::MAIN_SEPARATOR
        );
        let p = write_report_for(&dir, 1, 1, &text).unwrap();
        let written = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            written,
            format!(
                "Panic: cannot read ~{}part.fluut\n",
                std::path::MAIN_SEPARATOR
            )
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_report_of_a_process_is_found_by_its_id() {
        let dir = temp("pid");
        let p = write_report_for(&dir, 5, 4242, "x").unwrap();
        assert!(p.ends_with("crash-5-4242.txt"));
        assert_eq!(report_of(&dir, 4242), Some(p));
        assert_eq!(report_of(&dir, 424), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pending_lists_unseen_reports_only() {
        let dir = temp("pending");
        let a = write_report(&dir, 1, "a").unwrap();
        write_report(&dir, 2, "b").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(pending(&dir).len(), 2);
        let seen = mark_seen(&a).unwrap();
        assert!(seen.to_string_lossy().ends_with(".seen.txt"));
        assert!(seen.is_file() && !a.exists());
        assert_eq!(pending(&dir).len(), 1);
        assert!(pending(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_pending_prints_nothing() {
        let dir = temp("none");
        let mut out = Vec::new();
        assert_eq!(
            offer_to_show(&dir, true, &mut io::empty(), &mut out).unwrap(),
            0
        );
        assert!(out.is_empty());
    }

    #[test]
    fn offer_prints_the_report_on_yes_and_marks_it_seen() {
        let dir = temp("yes");
        write_report(&dir, 1, "REPORT TEXT").unwrap();
        let mut out = Vec::new();
        let n = offer_to_show(&dir, true, &mut "y\n".as_bytes(), &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert_eq!(n, 1);
        assert!(out.contains("Nothing was sent"));
        assert!(out.contains("REPORT TEXT"));
        assert!(pending(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn offer_keeps_the_text_back_on_no_or_when_not_asking() {
        for (ask, input) in [(true, "n\n"), (false, "y\n")] {
            let dir = temp("no");
            write_report(&dir, 1, "REPORT TEXT").unwrap();
            let mut out = Vec::new();
            offer_to_show(&dir, ask, &mut input.as_bytes(), &mut out).unwrap();
            assert!(!String::from_utf8(out).unwrap().contains("REPORT TEXT"));
            assert!(pending(&dir).is_empty(), "told once");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
