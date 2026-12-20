// SPDX-License-Identifier: MIT OR Apache-2.0

//! Autosave on the command line (issue #65): what a crash left in the
//! journal is never overwritten silently, and `fluut recover` deals with it.

use fluut_core::{OpenOptions, Session};
use fluut_model::edit::Edit;
use std::path::{Path, PathBuf};
use std::process::Command;

fn here(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(p)
}

fn fluut(args: &[&str]) -> (u8, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_fluut"))
        .env("FLUUT_DATA_DIR", env!("CARGO_TARGET_TMPDIR"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1) as u8,
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// The `block` project in a fresh folder, with a session that changed its
/// name and was then lost: what a crash leaves. Returns the project file.
fn crashed(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    for f in ["block.fluut", "block.step", "tools/shop.toml"] {
        std::fs::copy(here(&format!("projects/block/{f}")), d.join(f)).unwrap();
    }
    let path = d.join("block.fluut");
    let opts = OpenOptions {
        journal: true,
        ..OpenOptions::default()
    };
    let mut s = Session::open_with(&path, &opts).unwrap();
    s.apply(Edit::SetName("Before the crash".into())).unwrap();
    drop(s);
    assert_eq!(Session::pending_recovery(&path), Some(1));
    path
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn recover_applies_the_changes_and_saves() {
    let p = crashed("recover-apply");
    let (code, out, err) = fluut(&["recover", s(&p)]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("recovered 1 unsaved change"), "{out}");
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains("Before the crash"), "{text}");
    assert_eq!(Session::pending_recovery(&p), None);
    assert!(!fluut_model::journal::journal_path(&p).exists());
}

#[test]
fn recover_discard_throws_the_changes_away() {
    let p = crashed("recover-discard");
    let before = std::fs::read(&p).unwrap();
    let (code, out, _) = fluut(&["recover", s(&p), "--discard"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("discarded"), "{out}");
    assert_eq!(std::fs::read(&p).unwrap(), before);
    assert_eq!(Session::pending_recovery(&p), None);
}

#[test]
fn recover_with_nothing_to_recover_says_so() {
    let p = crashed("recover-none");
    assert_eq!(fluut(&["recover", s(&p), "--discard"]).0, 0);
    let (code, out, _) = fluut(&["recover", s(&p)]);
    assert_eq!(code, 0);
    assert!(out.contains("nothing to recover"), "{out}");
}

#[test]
fn a_command_that_saves_refuses_to_bury_the_changes() {
    let p = crashed("recover-refuse-run");
    let script = p.with_file_name("job.rhai");
    std::fs::write(&script, "let p = fluut.project; p.save();").unwrap();
    let before = std::fs::read(&p).unwrap();
    let (code, _, err) = fluut(&["run", s(&script), s(&p)]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("fluut recover"), "{err}");
    // Nothing was written, and the journal is still there.
    assert_eq!(std::fs::read(&p).unwrap(), before);
    assert_eq!(Session::pending_recovery(&p), Some(1));
    // The same for the model update.
    let (code, _, err) = fluut(&["model", "update", s(&p)]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("fluut recover"), "{err}");
    assert_eq!(Session::pending_recovery(&p), Some(1));
}

#[test]
fn a_script_run_that_ends_leaves_nothing_to_recover() {
    let p = crashed("recover-run");
    fluut(&["recover", s(&p), "--discard"]);
    let script = p.with_file_name("job.rhai");
    // An edit that is never saved.
    std::fs::write(
        &script,
        "let p = fluut.project; let t = p.toolpath(\"t2\"); t.enabled = false;",
    )
    .unwrap();
    let (code, _, err) = fluut(&["run", s(&script), s(&p)]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(Session::pending_recovery(&p), None);
    assert!(!fluut_model::journal::journal_path(&p).exists());
}
