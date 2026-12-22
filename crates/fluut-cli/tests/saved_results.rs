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

/// A kept result that no longer fits is only for the window to show
/// (#109): `calc`, `post` and `sim` give what they give without any.
#[test]
fn the_commands_never_use_an_out_of_date_result() {
    // Each command on a project with old results, and on one with none.
    let pair = |name: &str| {
        let old = block(&format!("saved-old-{name}"));
        let opts = OpenOptions {
            cache: true,
            ..OpenOptions::default()
        };
        let mut w = Session::open_with(&old, &opts).unwrap();
        w.calculate(&Targets::All);
        w.save().unwrap();
        let id = w.project.setups[0].toolpaths[0].id.clone();
        drop(w);
        let text = std::fs::read_to_string(&old).unwrap();
        let mut p = fluut_model::project::read(&text).unwrap().project;
        let v = fluut_model::PValue::Num(fluut_model::Num::float(0.7));
        let t = p.toolpath_mut(&id).unwrap();
        t.params.set("passes.stock_to_leave", Some(v)).unwrap();
        let text = fluut_model::project::write(&p);
        std::fs::write(&old, &text).unwrap();
        let none = block(&format!("saved-new-{name}"));
        std::fs::write(&none, &text).unwrap();
        (id, old, none)
    };
    // The lengths and times, whatever was taken from the cache.
    let numbers = |out: &str| out.replace(": up to date;", ": calculated;");

    let (id, old, none) = pair("calc");
    let (_, want, _) = fluut(&["calc", s(&none)]);
    let (code, out, err) = fluut(&["calc", s(&old)]);
    assert_eq!(code, 0, "{err}");
    let line = out.lines().find(|l| l.starts_with(&id)).unwrap();
    assert!(line.contains(": calculated;"), "{out}");
    assert_eq!(numbers(&out), want);

    let (_, old, none) = pair("post");
    let program = |p: &Path| {
        let nc = p.with_extension("nc");
        let fixed = ["--date", "2026-12-22", "--time", "12:00:00"];
        let args = [&["post", s(p), "-o", s(&nc)][..], &fixed].concat();
        let (code, _, err) = fluut(&args);
        assert_eq!(code, 0, "{err}");
        std::fs::read_to_string(nc).unwrap()
    };
    assert_eq!(program(&old), program(&none));

    let (_, old, none) = pair("sim");
    let simulated = |p: &Path| {
        let (code, out, err) = fluut(&["sim", s(p), "--error", "0.25"]);
        assert_eq!(code, 0, "{err}");
        // Without how long the simulation itself took.
        let cut = |l: &str| match (l.find(" in "), l.find(" s; ")) {
            (Some(a), Some(b)) => format!("{}{}", &l[..a], &l[b..]),
            _ => numbers(l),
        };
        out.lines().map(cut).collect::<Vec<_>>()
    };
    assert_eq!(simulated(&old), simulated(&none));
}
