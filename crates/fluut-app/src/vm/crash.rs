// SPDX-License-Identifier: MIT OR Apache-2.0

//! The crash report dialog (issue #67): at start, the newest crash report
//! the user has not been shown, with what happened in plain words, the
//! report text, Open folder, Send and Dismiss. Dismiss marks the reports as
//! shown (`crash-….seen.txt`), so they do not come back. Send copies the
//! report and opens a prefilled GitHub issue in the browser
//! ([`fluut_core::crash::issue`]); FluutCAM itself sends nothing.

use fluut_core::crash::{self, issue};
use std::path::{Path, PathBuf};

/// The report the dialog shows.
#[derive(Clone, PartialEq, Debug)]
pub struct Shown {
    pub path: PathBuf,
    /// The whole report, as in the file.
    pub text: String,
    /// The program that crashed: `fluutcam` or `fluut`.
    pub app: String,
    /// The `Crash:` line: `panic`, or a native kind such as `stack overflow`.
    pub kind: String,
    /// Older unshown reports in the same folder.
    pub earlier: usize,
}

impl Shown {
    /// The new-issue address for Send.
    pub fn issue_url(&self) -> String {
        issue::url(&self.text)
    }

    /// The report was a panic, not a native crash.
    pub fn is_panic(&self) -> bool {
        self.kind == "panic"
    }
}

/// The dialog's state.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CrashDialog {
    /// The crash folder.
    dir: Option<PathBuf>,
    /// The unshown reports, oldest first.
    reports: Vec<PathBuf>,
    shown: Option<Shown>,
    /// What the last button did, or why it failed.
    pub note: Option<String>,
}

impl CrashDialog {
    /// Looks in `dir` for reports not shown before; the dialog opens on the
    /// newest when there is one.
    pub fn load(dir: &Path) -> CrashDialog {
        let reports = crash::pending(dir);
        let shown = reports.last().map(|p| {
            let text = std::fs::read_to_string(p)
                .unwrap_or_else(|e| format!("The report {} cannot be read: {e}", p.display()));
            let field = |n| issue::field(&text, n).unwrap_or("unknown").to_owned();
            Shown {
                path: p.clone(),
                app: field("Application"),
                // A report with no `Crash:` line is taken as a panic.
                kind: issue::field(&text, "Crash").unwrap_or("panic").to_owned(),
                text,
                earlier: reports.len() - 1,
            }
        });
        CrashDialog {
            dir: Some(dir.to_owned()),
            reports,
            shown,
            note: None,
        }
    }

    /// What to show, while the dialog is open.
    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    /// The folder of the reports.
    pub fn folder(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Closes the dialog and marks every report it found as shown. The
    /// files stay for the user to keep or delete. A report that cannot be
    /// renamed comes back at the next start; the error says which.
    pub fn dismiss(&mut self) -> std::io::Result<()> {
        self.shown = None;
        self.note = None;
        let mut first_error = None;
        for r in std::mem::take(&mut self.reports) {
            if let Err(e) = crash::mark_seen(&r) {
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluut_core::crash::native::NativeCrash;
    use fluut_core::crash::{Crash, format_report, write_report_for};

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fluut-crash-vm-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn native_report(kind: &'static str) -> String {
        format_report(
            "fluutcam",
            1,
            &Crash::Native(NativeCrash {
                kind,
                status: "Windows exception code 0xC00000FD".into(),
            }),
            None,
        )
    }

    #[test]
    fn nothing_unshown_opens_nothing() {
        let d = temp("none");
        let mut v = CrashDialog::load(&d);
        assert_eq!(v.shown(), None);
        assert!(v.dismiss().is_ok());
        let missing = CrashDialog::load(&d.join("missing"));
        assert_eq!(missing.shown(), None);
    }

    #[test]
    fn an_unshown_report_is_shown_and_dismiss_marks_it_shown() {
        let d = temp("one");
        let p = write_report_for(&d, 10, 1, &native_report("stack overflow")).unwrap();
        let mut v = CrashDialog::load(&d);
        let s = v.shown().unwrap();
        assert_eq!(s.path, p);
        assert_eq!(s.app, "fluutcam");
        assert_eq!(s.kind, "stack overflow");
        assert!(!s.is_panic());
        assert_eq!(s.earlier, 0);
        assert!(
            s.text
                .contains("Exit status: Windows exception code 0xC00000FD")
        );
        assert!(s.issue_url().contains("stack%20overflow"));
        assert_eq!(v.folder(), Some(d.as_path()));
        v.dismiss().unwrap();
        assert_eq!(v.shown(), None);
        assert!(crash::pending(&d).is_empty());
        assert!(p.with_extension("seen.txt").is_file(), "the file stays");
        // Not shown again at the next start.
        assert_eq!(CrashDialog::load(&d).shown(), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_newest_of_several_is_shown_and_dismiss_marks_them_all() {
        let d = temp("several");
        write_report_for(&d, 10, 1, &native_report("abort")).unwrap();
        write_report_for(&d, 20, 2, &native_report("access violation")).unwrap();
        let mut v = CrashDialog::load(&d);
        let s = v.shown().unwrap();
        assert_eq!(s.kind, "access violation");
        assert_eq!(s.earlier, 1);
        v.dismiss().unwrap();
        assert!(crash::pending(&d).is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_report_without_a_crash_line_is_a_panic() {
        let d = temp("old");
        write_report_for(&d, 10, 1, "FluutCAM crash report\nApplication: fluut\n").unwrap();
        let v = CrashDialog::load(&d);
        let s = v.shown().unwrap();
        assert!(s.is_panic());
        assert_eq!(s.app, "fluut");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
