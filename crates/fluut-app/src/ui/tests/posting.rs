// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Post writes (#69): the Save dialog for a program of one file, the
//! folder dialog for several, and the question before files are replaced.

use super::*;
use crate::jobs::{JobKind, Outcome};

/// `holes` (two tools) in a temporary folder, on a machine that takes one
/// file per tool; the window at the Post stage.
fn two_files(name: &str) -> (Harness<'static, State>, PathBuf) {
    two_files_on(name, "")
}

/// As [`two_files`], with `more` text in the machine file.
fn two_files_on(name: &str, more: &str) -> (Harness<'static, State>, PathBuf) {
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
        machine + "\n[tool_changer]\nstyle = \"one_file_per_tool\"\n" + more,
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
    post_now(&mut h);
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
    post_now(&mut h);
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
    post_now(&mut h);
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
    post_now(&mut h);
    h.get_by_label("Replace").click();
    settle(&mut h);
    assert!(out.join("holes.nc").exists());
    assert_ne!(std::fs::read_to_string(&old).unwrap(), "old");
}

#[test]
fn a_closed_dialog_writes_nothing() {
    let (mut h, out) = two_files("post_closed");
    post_now(&mut h);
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
    post_now(&mut h);
    h.get_by_label("one.nc (replaces the file there)");
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "old");
    scripted(&mut h).answer(DialogKind::PostOutput, out.clone());
    post_now(&mut h);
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
        post: Some("fluut/gcode".into()),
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
    post_anyway(&mut h);
    // The program made again is asked about again.
    post_anyway(&mut h);
    let asked = scripted(&mut h).asked();
    assert_eq!(asked.iter().filter(|a| a.kind == FOLDER).count(), 2);
    let text = std::fs::read_to_string(out.join("holes.nc")).unwrap();
    assert!(text.contains("(Project: Renamed)"), "{text}");
}

/// `block` open at the Post stage, with its machine's post (`fluut/gcode`).
fn one_file() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    app(&mut h).ui.clock = fixed_clock;
    stage(&mut h, "POST");
    h
}

/// Sends the choice of `fluut/linuxcnc` and no frame or wait follows: the
/// window has not seen it yet.
fn choose_linuxcnc_unseen(h: &mut Harness<'static, State>) {
    let e = fluut_model::edit::Edit::SetPost(Some("fluut/linuxcnc@1".into()));
    app(h).jobs.edit(crate::jobs::Edit::Model(e));
}

/// Posts at once, as the Post command does, and checks that the program and
/// the name asked for are LinuxCNC's (#127).
fn posts_linuxcnc(mut h: Harness<'static, State>, name: &str) {
    let out = temp(name).join("out.ngc");
    scripted(&mut h).answer(DialogKind::PostOutput, out.clone());
    let a = app(&mut h);
    crate::ui::posting::start(&mut a.jobs, &a.ui);
    settle(&mut h);
    post_anyway(&mut h);
    let asked = scripted(&mut h).asked().last().cloned().unwrap();
    assert_eq!(asked.name, "block.ngc");
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("(Post: fluut/linuxcnc"), "{text}");
}

#[test]
fn post_at_once_uses_the_post_just_chosen() {
    let mut h = one_file();
    choose_linuxcnc_unseen(&mut h);
    posts_linuxcnc(h, "post_at_once");
}

#[test]
fn a_post_chosen_during_a_job_is_the_one_posted() {
    let mut h = one_file();
    app(&mut h).jobs.calculate(crate::jobs::CalcTargets::All);
    choose_linuxcnc_unseen(&mut h);
    // The job ends before the worker reads the choice.
    app(&mut h).jobs.wait().unwrap();
    posts_linuxcnc(h, "post_after_job");
}

/// The project changed behind the question before files are replaced: what
/// is written is made from the project as it is.
#[test]
fn a_change_behind_the_replace_question_makes_the_program_again() {
    let (mut h, out) = two_files("post_stale_replace");
    std::fs::write(out.join("holes.nc"), "old").unwrap();
    scripted(&mut h).answer(FOLDER, out.clone());
    post_now(&mut h);
    h.get_by_label("Replace these files?");
    let rename = fluut_model::edit::Edit::SetName("Renamed".into());
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(rename));
    scripted(&mut h).answer(FOLDER, out.clone());
    sync(&mut h);
    h.get_by_label("Replace").click();
    settle(&mut h);
    // The program made again is asked about again.
    post_anyway(&mut h);
    h.get_by_label("Replace").click();
    settle(&mut h);
    let text = std::fs::read_to_string(out.join("holes.nc")).unwrap();
    assert!(text.contains("(Project: Renamed)"), "{text}");
}

/// The files of an earlier program with more files are listed before the
/// new one is written, and go only where the user says so (#182).
#[test]
fn files_of_an_earlier_program_are_kept_or_deleted_as_chosen() {
    let (mut h, out) = two_files("post_leftover");
    for f in ["holes.3.nc", "holes.4.nc", "holes.6.nc"] {
        std::fs::write(out.join(f), "old").unwrap();
    }
    let ask = |h: &mut Harness<'static, State>| {
        scripted(h).answer(FOLDER, out.clone());
        post_now(h);
        h.get_by_label("holes.3.nc (earlier program)");
        h.get_by_label("holes.4.nc (earlier program)");
        assert!(h.query_by_label("holes.6.nc (earlier program)").is_none());
        assert!(h.query_by_label("Replace").is_none());
    };
    // Nothing is written or deleted before the answer, or with Esc.
    ask(&mut h);
    h.get_by_label("Files of an earlier program");
    h.get_by_label("holes.nc (new)");
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert_eq!(files(&out), ["holes.3.nc", "holes.4.nc", "holes.6.nc"]);
    // Kept.
    ask(&mut h);
    h.get_by_label("Write, and keep the old files").click();
    settle(&mut h);
    let all = [
        "holes.2.nc",
        "holes.3.nc",
        "holes.4.nc",
        "holes.6.nc",
        "holes.nc",
    ];
    assert_eq!(files(&out), all);
    assert_eq!(
        std::fs::read_to_string(out.join("holes.3.nc")).unwrap(),
        "old"
    );
    let first = std::fs::read_to_string(out.join("holes.nc")).unwrap();
    assert!(first.contains("(File 1 of 2)"), "{first}");
    // Deleted: those of the list only, and the status bar says so.
    ask(&mut h);
    h.get_by_label("Replace these files?");
    h.get_by_label("Write, and delete the old files").click();
    settle(&mut h);
    assert_eq!(files(&out), ["holes.2.nc", "holes.6.nc", "holes.nc"]);
    h.get_by_label_contains(&format!(
        "; deleted {}, {}",
        out.join("holes.3.nc").display(),
        out.join("holes.4.nc").display()
    ));
}

/// A program of one file over a longer one: the Save dialog knows of the
/// first file only.
#[test]
fn one_file_in_place_of_several_asks_about_the_others() {
    let d = temp("post_leftover_one");
    let mut h = one_file();
    scripted(&mut h).script_confirms_overwrite(true);
    for f in ["one.nc", "one.2.nc"] {
        std::fs::write(d.join(f), "old").unwrap();
    }
    scripted(&mut h).answer(DialogKind::PostOutput, d.join("one.nc"));
    post_now(&mut h);
    h.get_by_label("one.2.nc (earlier program)");
    assert_eq!(std::fs::read_to_string(d.join("one.nc")).unwrap(), "old");
    h.get_by_label("Write, and delete the old files").click();
    settle(&mut h);
    let nc = files(&d).into_iter().filter(|f| f.ends_with(".nc"));
    assert_eq!(nc.collect::<Vec<_>>(), ["one.nc"]);
}

const TITLE: &str = "Check before you run this program";

fn says(h: &Harness<'static, State>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Before the place is asked for, the window says which Setups have no good
/// simulation, with a way to it, and forbids nothing (#174).
#[test]
fn post_tells_what_the_simulation_did_not_check() {
    let mut h = one_file();
    let out = temp("post_check").join("out.nc");
    let post = |h: &mut Harness<'static, State>| {
        stage(h, "POST");
        h.get_by_label("Post").click();
        settle(h);
    };
    post(&mut h);
    h.get_by_label(TITLE);
    assert!(says(&h, "Setup \"Top\" is not simulated"));
    assert!(
        scripted(&mut h)
            .asked()
            .iter()
            .all(|a| a.kind != DialogKind::PostOutput)
    );
    // Esc: nothing is written.
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert_eq!(
        app(&mut h).jobs.last,
        Some((JobKind::Post, Outcome::Cancelled))
    );
    // The button goes there and simulates; then there is nothing to ask.
    post(&mut h);
    h.get_all_by_label("Simulate").last().unwrap().click();
    settle(&mut h);
    assert!(snapshot(&mut h).sims.contains_key("s1"));
    assert_eq!(app(&mut h).ui.stage, crate::vm::ribbon::Stage::Simulate);
    assert!(app(&mut h).ui.posting.is_none());
    // "Cut out" goes a little below the stock, which can mean a clamp or the
    // table (#206).
    post(&mut h);
    assert!(says(&h, "is below the stock bottom"));
    assert!(!says(&h, "is not simulated"));
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    let bottom = fluut_model::params::HeightSpec::new("stock_bottom", 0.0);
    app(&mut h).edit(crate::jobs::Edit::SetParam {
        toolpath: "t3".into(),
        path: "heights.bottom".into(),
        value: Some(fluut_model::PValue::Height(bottom)),
    });
    settle(&mut h);
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    scripted(&mut h).answer(DialogKind::PostOutput, out.clone());
    post(&mut h);
    assert!(h.query_by_label(TITLE).is_none());
    assert!(out.exists());
    // A change makes it out of date.
    let gone = fluut_model::edit::Edit::RemoveToolpath("t3".into());
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(gone));
    settle(&mut h);
    post(&mut h);
    assert!(says(&h, "Setup \"Top\": the simulation is out of date"));
    std::fs::remove_file(&out).unwrap();
    scripted(&mut h).answer(DialogKind::PostOutput, out.clone());
    post_anyway(&mut h);
    assert!(out.exists());
}

/// `holes` with a clamp where the drill goes down: the simulation has an
/// error, and the calculation a warning.
#[test]
fn post_tells_of_errors_in_the_simulation_and_of_a_fixture_in_the_way() {
    let (mut h, _) = two_files("post_check_hit");
    let clamp = "[{ kind = \"clamp\", min = [10, 10, -5], max = [20, 20, 3] }]";
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(
        fluut_model::edit::Edit::SetSetupField {
            setup: "s1".into(),
            key: "fixtures".into(),
            value: Some(clamp.into()),
        },
    ));
    settle(&mut h);
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    h.get_by_label("Post").click();
    settle(&mut h);
    assert!(says(&h, "Setup \"Top\": the simulation has errors ("));
    assert!(says(&h, "\"Drill 5 mm\": the tool meets"));
    // The button of the warning selects its toolpath.
    h.get_all_by_label("Show").last().unwrap().click();
    settle(&mut h);
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t2".into()));
    assert!(app(&mut h).ui.posting.is_none());
}

/// The warning about the travel needs the results of all toolpaths. It is
/// there after the first Calculate all, and Post tells of it (#174).
#[test]
fn the_travel_warning_comes_with_the_first_calculation() {
    let (mut h, _) = two_files_on("post_check_travel", "\n[travel]\nz = [-36, 0]\n");
    app(&mut h).jobs.calculate(crate::jobs::CalcTargets::All);
    settle(&mut h);
    let s = snapshot(&mut h);
    let travel = |d: &fluut_model::Diagnostic| d.code == "setup.travel.zero";
    let count = |s: &crate::session::Snapshot| {
        let all = s.diagnostics.values().flatten();
        all.filter(|d| travel(d)).count()
    };
    assert_eq!(count(&s), 1, "{:?}", s.diagnostics);
    h.get_by_label("Post").click();
    settle(&mut h);
    h.get_by_label(TITLE);
    assert!(says(&h, "work offset G54"));
    assert_eq!(count(&snapshot(&mut h)), 1);
}
