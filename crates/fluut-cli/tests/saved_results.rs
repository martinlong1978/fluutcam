// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saved results and the project lock on the command line (issue #66):
//! `calc` takes the results the window kept, and the commands that write a
//! project wait while a window has it open.

use fluut_core::lock::{ProjectLock, lock_path};
use fluut_core::{OpenOptions, Session, Targets};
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

/// The `block` project in a fresh folder.
fn block(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    for f in ["block.fluut", "block.step", "tools/shop.toml"] {
        std::fs::copy(here(&format!("projects/block/{f}")), d.join(f)).unwrap();
    }
    d.join("block.fluut")
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn calc_takes_the_results_the_window_kept() {
    let p = block("saved-calc");
    // As the window does: calculate with the cache, save, close.
    let opts = OpenOptions {
        cache: true,
        lock: true,
        journal: true,
        ..OpenOptions::default()
    };
    let mut w = Session::open_with(&p, &opts).unwrap();
    w.calculate(&Targets::All);
    w.save().unwrap();
    w.close();
    let (code, out, err) = fluut(&["calc", s(&p)]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.matches(": up to date;").count(), 3, "{out}");
    assert!(!out.contains(": calculated;"), "{out}");
    // Also while a window has the project open: calc only reads.
    let held = ProjectLock::acquire(&p, false).unwrap();
    let (code, out, _) = fluut(&["calc", s(&p)]);
    assert_eq!(code, 0);
    assert_eq!(out.matches(": up to date;").count(), 3, "{out}");
    drop(held);
}

#[test]
fn calc_without_a_cache_folder_starts_none() {
    let p = block("saved-none");
    for _ in 0..2 {
        let (code, out, err) = fluut(&["calc", s(&p)]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out.matches(": calculated;").count(), 3, "{out}");
    }
    assert!(!fluut_core::cache::cache_dir(&p).exists());
    assert!(!lock_path(&p).exists());
}

#[test]
fn commands_that_write_wait_for_the_window() {
    let p = block("saved-locked");
    let before = std::fs::read(&p).unwrap();
    let script = p.with_file_name("job.rhai");
    std::fs::write(&script, "let p = fluut.project;\np.save();\n").unwrap();
    let held = ProjectLock::acquire(&p, false).unwrap();
    let pid = held.owner().pid.to_string();
    for args in [
        vec!["model", "update", s(&p)],
        vec!["recover", s(&p)],
        vec!["run", s(&script), s(&p)],
    ] {
        let (code, _, err) = fluut(&args);
        assert_eq!(code, 2, "{args:?}: {err}");
        assert!(err.contains("is open in FluutCAM"), "{args:?}: {err}");
        assert!(err.contains(&format!("(process {pid})")), "{err}");
        assert!(err.contains("close it there first"), "{err}");
    }
    assert_eq!(std::fs::read(&p).unwrap(), before);
    // Once the window has closed, they run.
    drop(held);
    let (code, out, err) = fluut(&["recover", s(&p)]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("nothing to recover"), "{out}");
    let (code, _, err) = fluut(&["run", s(&script), s(&p)]);
    assert_eq!(code, 0, "{err}");
    assert!(!lock_path(&p).exists(), "released at the end");
}
