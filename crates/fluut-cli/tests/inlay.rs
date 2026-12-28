// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `inlay` reference project (#147): a star as a pocket in one sheet and
//! as a plug in another. Calculated, simulated, put together and posted from
//! the command line, and made by a script. That the halves fit is measured in
//! `fluut-core/tests/inlay.rs`.
//!
//! `FLUUT_BLESS=1` rewrites the golden G-code after a deliberate change;
//! review the diff by eye.

use std::path::{Path, PathBuf};
use std::process::Command;

fn here(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(p)
}

fn tmp(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("inlay-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Whether it went well, what it printed, and what it complained about.
fn fluut(args: &[&str]) -> (bool, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_fluut"))
        .env("FLUUT_DATA_DIR", env!("CARGO_TARGET_TMPDIR"))
        .args(args)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (o.status.success(), text(&o.stdout), text(&o.stderr))
}

fn project() -> String {
    std::fs::read_to_string(here("projects/inlay/inlay.fluut")).unwrap()
}

/// The project with a change, in a folder of its own.
fn changed(name: &str, from: &str, to: &str) -> PathBuf {
    let text = project();
    assert!(text.contains(from));
    let p = tmp(name).join("inlay.fluut");
    std::fs::write(&p, text.replacen(from, to, 1)).unwrap();
    p
}

fn post(p: &Path, out: &Path) -> (bool, String, String) {
    fluut(&[
        "post",
        p.to_str().unwrap(),
        "--post",
        "fluut/linuxcnc",
        "-o",
        out.to_str().unwrap(),
        "--date",
        "2026-12-28",
        "--time",
        "12:00:00",
    ])
}

#[test]
fn the_project_is_canonical() {
    let text = project();
    let l = fluut_model::project::read(&text).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    assert_eq!(fluut_model::project::write(&l.project), text);
}

#[test]
fn golden_inlay() {
    let out = tmp("golden").join("out.ngc");
    let (ok, _, err) = post(&here("projects/inlay/inlay.fluut"), &out);
    assert!(ok, "{err}");
    let got = std::fs::read_to_string(&out).unwrap();
    let golden = here("golden/inlay-linuxcnc.ngc");
    if std::env::var_os("FLUUT_BLESS").is_some() {
        std::fs::write(&golden, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&golden).expect("run with FLUUT_BLESS=1");
    assert!(got == want, "{} differs", golden.display());
}

#[test]
fn the_simulation_puts_the_halves_together() {
    let (ok, out, err) = fluut(&["sim", here("projects/inlay/inlay.fluut").to_str().unwrap()]);
    assert!(ok, "{out}\n{err}");
    for part in ["i1~pocket~1", "i1~pocket~2", "i1~plug~1", "i1~plug~2"] {
        assert!(out.contains(part), "{out}");
    }
    let line = out
        .lines()
        .find(|l| l.starts_with("i1 \"Star\": "))
        .unwrap();
    assert!(line.contains("the halves fit; glue gap 0."), "{line}");
}

/// Without the stop the plug would be cut into the sheet of the pocket.
#[test]
fn a_program_for_both_sheets_needs_a_stop() {
    let p = changed("stop", "kind = \"stop\"", "kind = \"optional_stop\"");
    let out = p.with_file_name("out.ngc");
    let (ok, _, err) = post(&p, &out);
    assert!(!ok && !out.exists());
    assert!(err.contains("inlay.sheet.change"), "{err}");
}

/// What is wrong with the inlay is said with the inlay and the half, and no
/// program is written.
#[test]
fn an_inlay_that_cannot_be_cut_writes_no_program() {
    let p = changed("deep", "pocket_depth = 5", "pocket_depth = 9");
    let out = p.with_file_name("out.ngc");
    let (ok, _, err) = post(&p, &out);
    assert!(!ok && !out.exists());
    assert!(err.contains("inlay.sheet.thin"), "{err}");
    assert!(
        err.contains("Setup \"Lid\", inlay \"Star\", pocket"),
        "{err}"
    );
    assert!(
        err.contains("Setup \"Contrast\", inlay \"Star\", plug"),
        "{err}"
    );
}

/// A half without a sheet: the other one is cut, with a warning.
#[test]
fn a_plug_on_no_sheet_is_a_warning() {
    let p = changed(
        "half",
        "plug         = { setup = \"s2\", after = \"t1\", ",
        "plug         = { ",
    );
    let out = p.with_file_name("out.ngc");
    let (ok, _, err) = post(&p, &out);
    assert!(ok, "{err}");
    assert!(err.contains("inlay.half.missing"), "{err}");
    assert!(err.contains("the plug of \"Star\" is on no Sheet"), "{err}");
}

/// The script of the guide makes the same inlay.
#[test]
fn a_script_makes_the_inlay_and_posts_both_sheets() {
    let script = std::fs::read_to_string(here("projects/inlay/inlay.rhai")).unwrap();
    let guide = std::fs::read_to_string(here("../../../docs/wiki/Make-an-Inlay.md")).unwrap();
    assert!(guide.contains(&script), "the guide has another script");
    let d = tmp("script");
    let p = d.join("p.fluut");
    let start = project();
    let start = &start[..start.find("[[artwork]]").unwrap()];
    std::fs::write(&p, start).unwrap();
    let file = d.join("inlay.rhai");
    std::fs::write(&file, &script).unwrap();
    let (ok, out, err) = fluut(&["run", file.to_str().unwrap(), p.to_str().unwrap()]);
    assert!(ok, "{out}\n{err}");
    assert!(out.contains("Star: calculated"), "{out}");
    let code = |s: &str| -> Vec<String> {
        let moves = s.lines().filter(|l| l.starts_with(['G', 'X', 'Y', 'Z']));
        moves.map(str::to_owned).collect()
    };
    // The moves of the reference program, one half after the other.
    let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap();
    let (lid, contrast) = (code(&read("lid.ngc")), code(&read("contrast.ngc")));
    let golden = code(&std::fs::read_to_string(here("golden/inlay-linuxcnc.ngc")).unwrap());
    for half in [&lid, &contrast] {
        assert!(half.len() > 50);
        let missing = half.iter().filter(|l| !golden.contains(l)).count();
        assert!(missing < 6, "{missing} of {}", half.len());
    }
}
