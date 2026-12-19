// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Post writes (#69): the Save dialog for a program of one file, the
//! folder dialog for several, and the question before files are replaced.

use super::*;
use crate::jobs::{JobKind, Outcome};

/// `holes` (two tools) in a temporary folder, on a machine that takes one
/// file per tool; the window at the Post stage.
fn two_files(name: &str) -> (Harness<'static, State>, PathBuf) {
    let d = temp(name);
    let from = project("holes").parent().unwrap().to_path_buf();
    for sub in ["tools", "machines"] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    for f in ["holes.fluut", "holes.step", "tools/shop.toml"] {
        std::fs::copy(from.join(f), d.join(f)).unwrap();
    }
    let machine = std::fs::read_to_string(from.join("machines/router.machine.toml")).unwrap();
    std::fs::write(
        d.join("machines/router.machine.toml"),
        machine + "\n[tool_changer]\nstyle = \"one_file_per_tool\"\n",
    )
    .unwrap();
    let mut h = harness();
    h.step();
    open(&mut h, d.join("holes.fluut"));
    app(&mut h).ui.clock = fixed_clock;
    stage(&mut h, "POST");
    let out = d.join("programs");
    std::fs::create_dir_all(&out).unwrap();
    (h, out)
}

const FOLDER: DialogKind = DialogKind::PostFolder { files: 2 };

fn files(d: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn several_files_ask_for_a_folder() {
    let (mut h, out) = two_files("post_folder");
    scripted(&mut h).answer(FOLDER, out.clone());
    h.get_by_label("Post").click();
    settle(&mut h);
    let asked = scripted(&mut h).asked().last().cloned().unwrap();
    assert_eq!(asked.kind, FOLDER);
    assert_eq!(asked.name, "holes.nc");
    assert_eq!(asked.dir.as_deref(), out.parent());
    // Named as the command line names them, each a program of its own.
    assert_eq!(files(&out), ["holes.2.nc", "holes.nc"]);
    let second = std::fs::read_to_string(out.join("holes.2.nc")).unwrap();
    assert!(second.contains("(Tool 2 of 2:"), "{second}");
    h.get_by_label(&format!(
        "Wrote {}, {}",
        out.join("holes.nc").display(),
        out.join("holes.2.nc").display()
    ));
}

#[test]
fn files_are_listed_before_any_is_replaced() {
    let (mut h, out) = two_files("post_replace");
    let old = out.join("holes.2.nc");
    std::fs::write(&old, "old").unwrap();
    scripted(&mut h).answer(FOLDER, out.clone());
    h.get_by_label("Post").click();
    settle(&mut h);
    h.get_by_label("Replace these files?");
    h.get_by_label("holes.nc (new)");
    h.get_by_label("holes.2.nc (replaces the file there)");
    assert_eq!(files(&out), ["holes.2.nc"]);
    // Another place: the folder dialog again.
    let other = out.join("other");
    std::fs::create_dir_all(&other).unwrap();
    scripted(&mut h).answer(FOLDER, other.clone());
    h.get_by_label("Choose another place…").click();
    settle(&mut h);
    assert_eq!(files(&other), ["holes.2.nc", "holes.nc"]);
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");
    // Cancel writes nothing; Replace writes all.
    scripted(&mut h).answer(FOLDER, out.clone());
    h.get_by_label("Post").click();
    settle(&mut h);
    // The ribbon has a Cancel too, for jobs.
    h.get_all_by_label("Cancel").last().unwrap().click();
    settle(&mut h);
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");
    assert!(!out.join("holes.nc").exists());
    assert_eq!(
        app(&mut h).jobs.last,
        Some((JobKind::Post, Outcome::Cancelled))
    );
    scripted(&mut h).answer(FOLDER, out.clone());
    h.get_by_label("Post").click();
    settle(&mut h);
    h.get_by_label("Replace").click();
    settle(&mut h);
    assert!(out.join("holes.nc").exists());
    assert_ne!(std::fs::read_to_string(&old).unwrap(), "old");
}

#[test]
fn a_closed_dialog_writes_nothing() {
    let (mut h, out) = two_files("post_closed");
    h.get_by_label("Post").click();
    settle(&mut h);
    assert_eq!(
        app(&mut h).jobs.last,
        Some((JobKind::Post, Outcome::Cancelled))
    );
    assert!(app(&mut h).ui.posting.is_none());
    assert!(files(&out).is_empty());
}

/// One file: the Save dialog asks about a file that is there. An extension
/// FluutCAM added was not in its question, so the window asks.
#[test]
fn one_file_asks_only_what_the_save_dialog_did_not() {
    let d = temp("post_one");
    std::fs::copy(project("block"), d.join("block.fluut")).unwrap();
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    app(&mut h).ui.clock = fixed_clock;
    stage(&mut h, "POST");
    scripted(&mut h).script_confirms_overwrite(true);
    let out = d.join("one.nc");
    std::fs::write(&out, "old").unwrap();
    scripted(&mut h).answer(DialogKind::PostOutput, d.join("one"));
    h.get_by_label("Post").click();
    settle(&mut h);
    h.get_by_label("one.nc (replaces the file there)");
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "old");
    scripted(&mut h).answer(DialogKind::PostOutput, out.clone());
    h.get_by_label("Post").click();
    settle(&mut h);
    assert!(h.query_by_label("Replace these files?").is_none());
    assert!(std::fs::read_to_string(&out).unwrap().contains("G21"));
}

/// The project changed while the dialog was open: the program is made again,
/// and the place asked for again, since it may have other files now.
#[test]
fn a_change_behind_the_dialog_makes_the_program_again() {
    let (mut h, out) = two_files("post_stale");
    // The program is made, and the edit comes before a place is chosen.
    let j = &mut app(&mut h).jobs;
    j.post(crate::jobs::PostRequest {
        post: "fluut/gcode".into(),
        output: None,
        date: "d".into(),
        time: "t".into(),
    });
    assert!(matches!(j.wait(), Some(Outcome::Programmed(_))));
    let rename = fluut_model::edit::Edit::SetName("Renamed".into());
    j.edit(crate::jobs::Edit::Model(rename));
    j.wait_snapshot().unwrap();
    for _ in 0..2 {
        scripted(&mut h).answer(FOLDER, out.clone());
    }
    settle(&mut h);
    let asked = scripted(&mut h).asked();
    assert_eq!(asked.iter().filter(|a| a.kind == FOLDER).count(), 2);
    let text = std::fs::read_to_string(out.join("holes.nc")).unwrap();
    assert!(text.contains("(Project: Renamed)"), "{text}");
}
