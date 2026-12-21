// SPDX-License-Identifier: MIT OR Apache-2.0

//! `fluut recover <project> [--discard]`: deals with the unsaved changes a
//! crash left in the project's journal (`name.fluut-autosave`, D06 §7.3).
//!
//! Without `--discard` it replays the journal onto the project file and
//! saves the project. With `--discard` it removes the journal and leaves
//! the project file as it is. Exit status 0, or 2 on an error.
//!
//! The commands that save a project (`run` with a project, `model update`,
//! `recover`) refuse to start while FluutCAM has the project open (its lock,
//! `name.fluut.lock`, spec 01 §1.9), and while such a journal exists,
//! because their save would make the changes impossible to recover;
//! [`refuse_pending`] is that check. They hold the lock while they run.

use fluut_core::lock::{Probe, probe};
use fluut_core::{OpenOptions, Session};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Debug, PartialEq, Eq)]
pub struct RecoverArgs {
    pub project: PathBuf,
    pub discard: bool,
}

/// Parses the arguments after `recover`.
pub fn parse(it: impl Iterator<Item = String>) -> Result<RecoverArgs, String> {
    let (mut project, mut discard) = (None, false);
    for arg in it {
        match arg.as_str() {
            "--discard" => discard = true,
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s if project.is_none() => project = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected argument {s}")),
        }
    }
    Ok(RecoverArgs {
        project: project.ok_or("no project file")?,
        discard,
    })
}

/// `Some(exit status)` after saying why, when another FluutCAM has
/// `project` open: the caller must stop. A stale lock does not stop it.
pub fn refuse_locked(project: &Path) -> Option<ExitCode> {
    let (Probe::Held(o) | Probe::Unknown(o)) = probe(project) else {
        return None;
    };
    eprintln!(
        "fluut: {} is open in FluutCAM: {}.\n\
         fluut: close it there first, then try again.",
        project.display(),
        o.describe()
    );
    Some(ExitCode::from(2))
}

/// `Some(exit status)` after saying why, when another FluutCAM has
/// `project` open, or a crash left unsaved changes for it: the caller must
/// stop.
pub fn refuse_pending(project: &Path) -> Option<ExitCode> {
    if let Some(code) = refuse_locked(project) {
        return Some(code);
    }
    let n = Session::pending_recovery(project)?;
    eprintln!(
        "fluut: {} has {n} unsaved change{} left by a session that did not end properly.\n\
         fluut: run `fluut recover {0}` to apply and save them, or \
         `fluut recover {0} --discard` to throw them away, then try again.",
        project.display(),
        if n == 1 { "" } else { "s" },
    );
    Some(ExitCode::from(2))
}

pub fn run(a: &RecoverArgs) -> ExitCode {
    // An open window's journal is its own, not a crash's.
    if let Some(code) = refuse_locked(&a.project) {
        return code;
    }
    let Some(n) = Session::pending_recovery(&a.project) else {
        outln!("nothing to recover for {}", a.project.display());
        return ExitCode::SUCCESS;
    };
    if a.discard {
        return match Session::discard_recovery(&a.project) {
            Ok(()) => {
                outln!("discarded {n} unsaved changes of {}", a.project.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("fluut: cannot remove the journal: {e}");
                ExitCode::from(2)
            }
        };
    }
    let opts = OpenOptions {
        journal: true,
        recover: true,
        lock: true,
        ..crate::user::open_options()
    };
    let mut s = match Session::open_with(&a.project, &opts) {
        Ok(s) => s,
        Err(d) => {
            for x in d {
                eprintln!("{x}");
            }
            return ExitCode::from(2);
        }
    };
    if let Err(d) = s.save() {
        eprintln!("{d}");
        return ExitCode::from(2);
    }
    s.close();
    outln!(
        "recovered {n} unsaved change{} and saved {}",
        if n == 1 { "" } else { "s" },
        a.project.display()
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Result<RecoverArgs, String> {
        parse(v.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn arguments() {
        let a = args(&["p.fluut"]).unwrap();
        assert_eq!((a.project, a.discard), ("p.fluut".into(), false));
        assert!(args(&["--discard", "p.fluut"]).unwrap().discard);
        assert!(args(&[]).is_err());
        assert!(args(&["a", "b"]).is_err());
        assert!(args(&["a", "--x"]).is_err());
    }
}
