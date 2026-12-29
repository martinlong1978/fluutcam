// SPDX-License-Identifier: MIT OR Apache-2.0

//! V inlays in the window (#147): made from artwork, a row for each half, one
//! inspector for both, the plug in the 2D view, and how the halves fit.

use super::artwork::change;
use super::editing::{click_menu, enter};
use super::inspector_menu::from_more;
use super::view2d::{at, drag};
use super::*;
use crate::jobs::{CalcTargets, PostRequest};
use crate::session::ToolpathStatus;
use crate::vm::artwork::drag::Grip;
use crate::vm::artwork::select::ArtworkSel;
use crate::vm::fit::{FitState, FitVm};
use crate::vm::inspector::InspectorVm;
use crate::vm::ribbon::current_setup;
use crate::vm::timeline::Program;
use egui::accesskit::Role;
use egui::{Key, Modifiers, PointerButton};
use fluut_core::InlayFit;
use fluut_model::edit::Edit;
use fluut_model::project::{Half, Inlay, half_id};
use std::sync::Arc;

const PARTS: [&str; 5] = ["i1~pocket~1", "i1~pocket~2", "t1", "i1~plug~1", "i1~plug~2"];

/// A copy of the reference project, with `edit` made to its text.
fn copy(name: &str, edit: impl Fn(String) -> String) -> (PathBuf, PathBuf) {
    let d = temp(name);
    let text = std::fs::read_to_string(project("inlay")).unwrap();
    let p = d.join("inlay.fluut");
    std::fs::write(&p, edit(text)).unwrap();
    (p, d)
}

fn opened(p: PathBuf) -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, p);
    h.run_steps(2);
    h
}

fn pocket() -> Selection {
    Selection::half("i1", Half::Pocket)
}

fn plug() -> Selection {
    Selection::half("i1", Half::Plug)
}

fn star() -> Selection {
    ArtworkSel::whole(Some("s1"), "a1").into()
}

fn select(h: &mut Harness<'static, State>, x: Selection) {
    app(h).ui.select(x);
    h.run_steps(3);
}

/// The only inlay.
fn inlay(h: &mut Harness<'static, State>) -> Inlay {
    let s = snapshot(h);
    assert_eq!(s.project.inlays.len(), 1);
    s.project.inlays[0].clone()
}

fn undo(h: &mut Harness<'static, State>) {
    change(h, "Undo", |h| {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z)
    });
    h.run_steps(2);
}

fn redo(h: &mut Harness<'static, State>) {
    change(h, "Redo", |h| app(h).jobs.redo());
    h.run_steps(2);
}

/// A command from the menu of the inspector, which has the same list as the
/// menu of the row.
fn more(h: &mut Harness<'static, State>, label: &str) {
    change(h, label, |h| from_more(h, label));
    h.run_steps(3);
}

/// The reference project without its inlay.
fn plain(name: &str) -> Harness<'static, State> {
    let (p, _d) = copy(name, |s| {
        let (a, b) = (s.find("[[inlay]]").unwrap(), s.find("[[setup]]").unwrap());
        format!("{}{}", &s[..a], &s[b..])
    });
    let mut h = opened(p);
    assert!(snapshot(&mut h).project.inlays.is_empty());
    h
}

#[test]
fn a_project_with_an_inlay_works_in_every_stage() {
    let (p, _d) = copy("inlay_window", |s| s);
    let before = std::fs::read_to_string(&p).unwrap();
    let mut h = opened(p.clone());
    let all_stages = |h: &mut Harness<'static, State>| {
        for tab in ["MODEL", "SETUP", "TOOLPATHS", "SIMULATE", "POST"] {
            stage(h, tab);
            for s in ["s1", "s2"] {
                app(h).ui.selection = Selection::Setup(s.into());
                h.run_steps(3);
            }
            app(h).ui.selection = Selection::Toolpath("t1".into());
            h.run_steps(3);
        }
    };
    all_stages(&mut h);
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    let s = snapshot(&mut h);
    let made: Vec<&str> = (["s1", "s2"].iter())
        .flat_map(|id| s.runs(id).iter().map(|t| &*t.id))
        .collect();
    assert_eq!(made, PARTS);
    for t in PARTS {
        let done = [ToolpathStatus::Done, ToolpathStatus::Warning];
        assert!(done.contains(&s.status(t)), "{t}: {:?}", s.status(t));
        assert!(t == "t1" || s.drawn(t).is_some(), "{t}");
    }
    for id in ["s1", "s2"] {
        app(&mut h).jobs.simulate(id);
        settle(&mut h);
        // Playback has a clip for each tool.
        let s = snapshot(&mut h);
        assert!(s.sims.contains_key(id));
    }
    let s = snapshot(&mut h);
    let program = Program::new(&s);
    let clips: Vec<&str> = program.clips.iter().map(|c| &*c.toolpath).collect();
    assert_eq!(clips, PARTS);
    let cut = program.clips.iter().filter(|c| c.end > c.start).count();
    assert!(cut >= 4, "{cut}");
    all_stages(&mut h);
    // An edit, its undo and a save leave the inlay as it was.
    let e = Edit::set_setup_field("s1", "name", Some("\"Box\""));
    app(&mut h).edit(crate::jobs::Edit::Model(e));
    settle(&mut h);
    app(&mut h).jobs.save();
    settle(&mut h);
    let after = std::fs::read_to_string(&p).unwrap();
    assert_eq!(after, before.replace("\"Lid\"", "\"Box\""));
    app(&mut h).jobs.undo();
    settle(&mut h);
    app(&mut h).jobs.save();
    settle(&mut h);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
}

/// A click on a toolpath of an inlay, in the view, on the timeline or in a
/// message, selects the half that it cuts, and that tool of it.
#[test]
fn a_toolpath_of_an_inlay_selects_its_half() {
    let (p, _d) = copy("inlay_select", |s| s);
    let mut h = opened(p);
    app(&mut h).ui.select_toolpath("i1~plug~2");
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, plug());
    assert_eq!(app(&mut h).ui.part(), Some("i1~plug~2"));
    app(&mut h).ui.select_toolpath("i1~pocket~1");
    h.run_steps(3);
    let sel = app(&mut h).ui.selection.clone();
    assert_eq!(sel, pocket());
    let s = snapshot(&mut h);
    assert_eq!(current_setup(&s, &sel).as_deref(), Some("s1"));
}

/// Simulating a Sheet calculates the half of the inlay on it first, and so
/// does calculating the Sheet alone.
#[test]
fn a_sheet_is_calculated_with_its_half_of_the_inlay() {
    let (p, _d) = copy("inlay_sheet", |s| s);
    let mut h = opened(p);
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    let s = snapshot(&mut h);
    assert!(s.sims.contains_key("s1"));
    assert_eq!(s.status("i1~plug~1"), ToolpathStatus::NotCalculated);
    stage(&mut h, "TOOLPATHS");
    app(&mut h).ui.selection = Selection::Setup("s2".into());
    h.run_steps(3);
    h.get_all_by_label("Calculate selected")
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    settle(&mut h);
    let s = snapshot(&mut h);
    for t in ["i1~plug~1", "i1~plug~2", "t1"] {
        assert_ne!(s.status(t), ToolpathStatus::NotCalculated, "{t}");
    }
}

/// What is wrong with an inlay is in the Messages tab, before anything is
/// calculated, and nothing is posted.
#[test]
fn the_messages_of_an_inlay_are_shown() {
    let (p, d) = copy("inlay_wrong", |s| {
        s.replace("pocket_depth = 5\n", "pocket_depth = 8.8\n")
    });
    let mut h = opened(p);
    app(&mut h).show_tab(Tab::Messages);
    h.run_steps(3);
    let seen = |h: &Harness<'static, State>| {
        h.get_all_by_label_contains("nothing would be left under it")
            .count()
    };
    assert!(seen(&h) >= 1);
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    let s = snapshot(&mut h);
    assert!(!s.sims.contains_key("s1"));
    for t in s.runs("s1").iter().chain(&s.runs("s2")[1..]) {
        assert_eq!(s.status(&t.id), ToolpathStatus::Error, "{}", t.id);
    }
    assert!(!s.runs("s1").is_empty() && s.runs("s2").len() > 1);
    assert!(seen(&h) >= 1);
    let out = d.join("out.ngc");
    app(&mut h).jobs.post(PostRequest {
        post: Some("fluut/linuxcnc".into()),
        output: Some(out.clone()),
        date: String::new(),
        time: String::new(),
    });
    settle(&mut h);
    assert!(!out.exists());
}

#[test]
fn an_inlay_is_made_of_selected_artwork_in_one_step() {
    let mut h = plain("inlay_make");
    stage(&mut h, "TOOLPATHS");
    select(&mut h, star());
    // With one other Sheet nothing is asked.
    change(&mut h, "V inlay", |h| h.get_by_label("V inlay").click());
    h.run_steps(3);
    let i = inlay(&mut h);
    assert_eq!((i.artwork.as_str(), i.name.as_str()), ("a1", "Star"));
    assert_eq!(i.pocket.setup.as_deref(), Some("s1"));
    assert_eq!(i.plug.setup.as_deref(), Some("s2"));
    assert_eq!(i.tool, "fluut/starter#vbit-60");
    // The pocket is selected, and the inspector asks for its depth.
    assert_eq!(app(&mut h).ui.selection, pocket());
    assert!(h.query_all_by_label_contains("give the depth").count() > 0);
    enter(&mut h, "Pocket depth", "4");
    h.run_steps(2);
    assert_eq!(inlay(&mut h).pocket_depth.map(|d| d.v), Some(4.0));
    assert_eq!(h.query_all_by_label_contains("give the depth").count(), 0);
    undo(&mut h);
    undo(&mut h);
    assert!(snapshot(&mut h).project.inlays.is_empty());
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    redo(&mut h);
    assert_eq!(inlay(&mut h).pocket_depth, None);
}

/// What is missing is said, and the window follows what is selected next.
#[test]
fn the_window_says_what_an_inlay_misses() {
    let mut h = plain("inlay_missing");
    stage(&mut h, "TOOLPATHS");
    select(&mut h, Selection::Setup("s1".into()));
    h.get_by_label("V inlay").click();
    h.run_steps(3);
    h.get_by_label_contains("No artwork is selected");
    assert!(!enabled(&h, "Make the inlay"));
    select(&mut h, star());
    h.get_by_label("The pocket has the shape of Star.");
    h.get_by_label_contains("A new Sheet with the size").click();
    h.run_steps(2);
    change(&mut h, "Make", |h| h.get_by_label("Make the inlay").click());
    h.run_steps(3);
    let s = snapshot(&mut h);
    let new = s.project.setups.last().unwrap();
    assert_eq!((s.project.setups.len(), new.name.as_str()), (3, "Lid plug"));
    assert_eq!(new.sheet, s.project.setup("s1").unwrap().sheet);
    assert_eq!(inlay(&mut h).plug.setup.as_ref(), Some(&new.id));
    assert!(h.query_by_label("Make the inlay").is_none());
    // The Sheet goes with it.
    undo(&mut h);
    let s = snapshot(&mut h);
    assert_eq!((s.project.setups.len(), s.project.inlays.len()), (2, 0));
    // An open line has no inside.
    let (p, _d) = copy("inlay_open", |s| {
        let (a, b) = (s.find("[[artwork]]").unwrap(), s.find("[[setup]]").unwrap());
        let line = "[[artwork]]\nid = \"a1\"\nname = \"Star\"\nkind = \"curves\"\n\n\
                    [[artwork.curve]]\nid = \"c1\"\npath = \"M 0 0 L 30 0 L 30 20\"\n\n";
        format!("{}{line}{}", &s[..a], &s[b..])
    });
    let mut h = opened(p);
    stage(&mut h, "TOOLPATHS");
    select(&mut h, star());
    h.get_by_label("V inlay").click();
    h.run_steps(3);
    h.get_by_label_contains("Star has no closed shape");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label("Make the inlay").is_none());
}

#[test]
fn each_half_has_a_row_on_its_own_sheet() {
    let (p, _d) = copy("inlay_rows", |s| s);
    let mut h = opened(p);
    let row = |h: &Harness<'static, State>, l: &str| {
        h.query_all_by_role_and_label(Role::Button, l)
            .next()
            .map(|n| n.rect().top())
    };
    let top = |h: &Harness<'static, State>, l: &str| row(h, l).unwrap_or_else(|| panic!("{l}"));
    assert!(top(&h, "Star: Pocket") < top(&h, "Contrast"));
    assert!(top(&h, "Star: Plug") > top(&h, "Change the sheet"));
    h.get_by_role_and_label(Role::Button, "Star: Pocket")
        .click();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, pocket());
    // Back and forth.
    from_more(&mut h, "Other half");
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, plug());
    let s = snapshot(&mut h);
    assert_eq!(current_setup(&s, &plug()).as_deref(), Some("s2"));
    from_more(&mut h, "Other half");
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, pocket());
    // The menu of a row has it too.
    h.get_by_role_and_label(Role::Button, "Star: Plug")
        .click_secondary();
    h.run_steps(3);
    click_menu(&mut h, "Other half");
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, pocket());
}

#[test]
fn a_row_of_a_half_is_moved_renamed_copied_and_switched_off() {
    let (p, _d) = copy("inlay_row_edits", |s| s);
    let mut h = opened(p);
    let rows = |h: &mut Harness<'static, State>| -> Vec<String> {
        let s = snapshot(h);
        let all = fluut_model::project::rows(&s.project, "s2");
        all.iter().map(fluut_model::project::Row::id).collect()
    };
    select(&mut h, plug());
    more(&mut h, "Move up");
    assert_eq!(rows(&mut h), ["i1~plug", "t1"]);
    undo(&mut h);
    assert_eq!(rows(&mut h), ["t1", "i1~plug"]);
    redo(&mut h);
    assert_eq!(rows(&mut h), ["i1~plug", "t1"]);
    // The name is of the inlay, so both rows get it.
    h.key_press(Key::F2);
    h.run_steps(3);
    app(&mut h).ui.renaming.as_mut().unwrap().text = "Badge".into();
    change(&mut h, "Rename", |h| h.key_press(Key::Enter));
    h.run_steps(2);
    for l in ["Badge: Pocket", "Badge: Plug"] {
        assert!(h.query_all_by_label(l).count() > 0, "{l}");
    }
    undo(&mut h);
    assert_eq!(inlay(&mut h).name, "Star");
    // One half is switched off alone.
    let on = app(&mut h).ui.selection.clone();
    let a = app(&mut h);
    let vm = ribbon::vm_for(&a.jobs, &a.ui, &on);
    let toggle = vm.label(Command::ToggleEnabled);
    more(&mut h, &toggle);
    let i = inlay(&mut h);
    assert!(i.pocket.enabled && !i.plug.enabled);
    undo(&mut h);
    // A copy has both halves, and its pocket is selected.
    more(&mut h, "Duplicate");
    let s = snapshot(&mut h);
    let names: Vec<&str> = s.project.inlays.iter().map(|i| &*i.name).collect();
    assert_eq!(names, ["Star", "Star copy"]);
    let copy = Selection::half("i2", Half::Pocket);
    assert_eq!(app(&mut h).ui.selection, copy);
    undo(&mut h);
    inlay(&mut h);
}

#[test]
fn removing_a_half_asks_about_the_inlay() {
    let (p, _d) = copy("inlay_remove", |s| s);
    let mut h = opened(p);
    let delete = |h: &mut Harness<'static, State>| {
        select(h, plug());
        h.key_press(Key::Delete);
        h.run_steps(3);
        h.get_by_label("Delete both halves");
    };
    delete(&mut h);
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label("Delete both halves").is_none());
    inlay(&mut h);
    // Off its Sheet, the plug is under Model.
    delete(&mut h);
    change(&mut h, "take off", |h| {
        h.get_by_label("Only take the plug off").click();
    });
    h.run_steps(3);
    let i = inlay(&mut h);
    assert_eq!(
        (i.plug.setup, i.pocket.setup.as_deref()),
        (None, Some("s1"))
    );
    h.get_by_label("Halves of inlays on no Sheet");
    assert!(h.query_all_by_label("Star: Plug").count() > 0);
    undo(&mut h);
    assert_eq!(inlay(&mut h).plug.setup.as_deref(), Some("s2"));
    delete(&mut h);
    change(&mut h, "both", |h| h.key_press(Key::Enter));
    h.run_steps(3);
    assert!(snapshot(&mut h).project.inlays.is_empty());
    undo(&mut h);
    inlay(&mut h);
    redo(&mut h);
    assert!(snapshot(&mut h).project.inlays.is_empty());
}

#[test]
fn both_halves_show_the_same_values() {
    let (p, _d) = copy("inlay_values", |s| s);
    let mut h = opened(p);
    let vm = |h: &mut Harness<'static, State>, x: Selection| {
        let s = snapshot(h);
        match InspectorVm::new(Some(&s), &x, "") {
            InspectorVm::Inlay(i) => i,
            other => panic!("{other:?}"),
        }
    };
    let (a, b) = (vm(&mut h, pocket()), vm(&mut h, plug()));
    assert_eq!(a.groups, b.groups);
    assert_eq!((&a.values, &a.tool), (&b.values, &b.tool));
    for g in &a.groups {
        for r in &g.rows {
            let help = &r.row.help;
            assert!(
                help.as_ref().is_some_and(|t| !t.is_empty()),
                "{}",
                r.row.key
            );
        }
    }
    // D19: a glue gap, and no value that is called a fit.
    let keys = |k: &str| a.row(k).is_some();
    assert!(keys("glue_gap") && !keys("fit"));
    // Typed in one half, it is in both, one step each.
    select(&mut h, plug());
    enter(&mut h, "Glue gap", "0.8");
    enter(&mut h, "X", "3+1");
    let i = inlay(&mut h);
    assert_eq!((i.glue_gap.v, i.plug.at[0].v), (0.8, 4.0));
    assert_eq!(
        vm(&mut h, pocket()).row("glue_gap").unwrap().row.value,
        "0.8"
    );
    undo(&mut h);
    assert_eq!(inlay(&mut h).plug.at[0].v, 0.0);
    undo(&mut h);
    assert_eq!(inlay(&mut h).glue_gap.v, 0.5);
    redo(&mut h);
    assert_eq!(inlay(&mut h).glue_gap.v, 0.8);
    // What the engine finds wrong is on the row.
    enter(&mut h, "Pocket depth", "8.8");
    let v = vm(&mut h, pocket());
    let wrong = &v.row("pocket_depth").unwrap().diagnostics;
    assert!(
        wrong
            .iter()
            .any(|d| d.error && d.code == "inlay.sheet.thin")
    );
    h.run_steps(2);
    assert!(
        h.query_all_by_label_contains("nothing would be left under it")
            .count()
            > 0
    );
}

/// With inches the same lengths are typed and shown in inches.
#[test]
fn an_inlay_has_the_units_of_the_project() {
    let (p, _d) = copy("inlay_inch", |s| s.replace("= \"mm\"", "= \"inch\""));
    let mut h = opened(p);
    select(&mut h, pocket());
    enter(&mut h, "Glue gap", "0.02");
    assert!((inlay(&mut h).glue_gap.v - 0.508).abs() < 1e-9);
}

#[test]
fn the_tools_that_clear_the_floors_are_a_list() {
    let (p, _d) = copy("inlay_tools", |s| s);
    let mut h = opened(p);
    select(&mut h, pocket());
    more(&mut h, "Add tool");
    assert_eq!(inlay(&mut h).clear_tools.len(), 2);
    undo(&mut h);
    assert_eq!(inlay(&mut h).clear_tools.len(), 1);
    enter_tool(&mut h);
    let set = inlay(&mut h).clear_tools[0].get("stepover").cloned();
    assert_eq!(set.and_then(|v| v.num()), Some(1.5));
    undo(&mut h);
    more(&mut h, "Use one tool");
    assert!(inlay(&mut h).clear_tools.is_empty());
    undo(&mut h);
    assert_eq!(inlay(&mut h).clear_tools.len(), 1);
}

/// Types a stepover for the first clearing tool.
fn enter_tool(h: &mut Harness<'static, State>) {
    let s = snapshot(h);
    let act = crate::vm::tool_list::typed(&s, "i1", 0, "stepover", "1.5").unwrap();
    change(h, "stepover", |h| {
        let app = app(h);
        crate::ui::tools::act(&mut app.jobs, &mut app.ui, "i1", act);
    });
}

/// Before anything is calculated the plug lies mirrored on its Sheet; it is
/// selected and moved there, and it keeps its size.
#[test]
fn the_plug_is_drawn_selected_and_moved_in_the_2d_view() {
    let (p, _d) = copy("inlay_2d", |s| s.replace("turn = 0", "turn = 10"));
    let mut h = opened(p);
    select(&mut h, Selection::Setup("s2".into()));
    app(&mut h).ui.view2d.snap = false;
    h.run_steps(3);
    let s = snapshot(&mut h);
    let scene = &s.scenes["s2"];
    let piece = |x: &crate::scene::SetupScene| x.plane.pieces[0].clone();
    assert_eq!(piece(scene).artwork, "i1~plug");
    assert_eq!(s.lying["s2"][0].artwork, "i1~plug");
    let b = piece(scene).bounds();
    let middle = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let sheet = scene.plane.sheet.unwrap();
    let centre = [(sheet[0] + sheet[2]) / 2.0, (sheet[1] + sheet[3]) / 2.0];
    assert!((middle[0] - centre[0]).abs() < 1e-3 && (middle[1] - centre[1]).abs() < 1e-3);
    // A line of it is taken, not a place in the frame.
    let [a, c] = crate::plane::lines_of(scene, 0).next().unwrap();
    let on = [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0].map(|v| v as f32);
    let q = at(&mut h, on);
    let to = at(&mut h, [on[0] + 12.0, on[1] - 6.0]);
    change(&mut h, "the drag", |h| {
        drag(h, PointerButton::Primary, Modifiers::NONE, q, to - q);
    });
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, plug());
    let i = inlay(&mut h);
    let [x, y] = i.plug.at.map(|v| v.v);
    assert!((x - 12.0).abs() < 0.6 && (y + 6.0).abs() < 0.6, "{x} {y}");
    // It turns, and it has no handles for a size.
    let grips: Vec<Grip> = app(&mut h).view.arrange.marks.iter().map(|m| m.0).collect();
    assert_eq!(grips, [Grip::Turn]);
    undo(&mut h);
    assert_eq!(inlay(&mut h).plug.at.map(|v| v.v), [0.0; 2]);
    // The pocket's artwork is not touched.
    assert_eq!(
        snapshot(&mut h).project.setup("s1").unwrap().artwork[0].at[0].v,
        0.0
    );
}

#[test]
fn artwork_of_an_inlay_is_not_removed_without_a_question() {
    let (p, _d) = copy("inlay_artwork", |s| s);
    let mut h = opened(p);
    select(&mut h, star());
    h.get_by_label("V inlay Star");
    h.key_press(Key::Delete);
    h.run_steps(3);
    h.get_by_label("• V inlay Star");
    assert_eq!(snapshot(&mut h).project.artwork.len(), 1);
    change(&mut h, "Delete", |h| h.key_press(Key::Enter));
    assert!(snapshot(&mut h).project.artwork.is_empty());
    inlay(&mut h);
    undo(&mut h);
    assert_eq!(snapshot(&mut h).project.artwork.len(), 1);
}

#[test]
fn the_fit_is_shown_and_is_out_of_date_after_a_change() {
    let (p, _d) = copy("inlay_fit", |s| s);
    let mut h = opened(p);
    select(&mut h, pocket());
    from_more(&mut h, "Show fit");
    h.run_steps(3);
    h.get_by_label("Both halves have to be simulated first.");
    h.get_by_label("Simulate both halves").click();
    h.run_steps(3);
    wait_for(&mut h, "the fit", |h| {
        h.query_by_label("The halves fit.").is_some()
    });
    settle(&mut h);
    let s = snapshot(&mut h);
    let vm = FitVm::new(&s, "i1", false).unwrap();
    let FitState::Ready(f) = &vm.state else {
        panic!("{:?}", vm.state);
    };
    // Both gaps are those that are typed.
    for (g, want) in [(f.glue_gap, 0.5), (f.surface_gap, 1.0)] {
        let [a, b] = g.unwrap();
        assert!(a > want - 0.2 && b < want + 0.1, "{a} {b}");
    }
    assert_eq!(vm.rows.len(), 3);
    h.get_by_label("The joint cut through");
    // The place moves, and the section turns to the other axis.
    let window = |h: &mut Harness<'static, State>| {
        let w = app(h).ui.inlay.fit.clone().unwrap();
        (w.along, w.across.unwrap())
    };
    let (along, middle) = window(&mut h);
    assert_eq!(along, 0);
    let map = h.get_by_label("The joint from above").rect();
    let q = map.center() + egui::vec2(0.0, map.height() / 4.0);
    drag(
        &mut h,
        PointerButton::Primary,
        Modifiers::NONE,
        q,
        egui::vec2(0.0, 4.0),
    );
    h.run_steps(2);
    assert!(window(&mut h).1 < middle - 5.0);
    h.get_by_label("Cut along Y").click();
    h.run_steps(2);
    assert_eq!(window(&mut h).0, 1);
    // A new value: nothing old is shown for it.
    select(&mut h, pocket());
    enter(&mut h, "Glue gap", "0.8");
    h.run_steps(3);
    assert!(h.query_by_label("The halves fit.").is_none());
    h.get_by_label_contains("Out of date");
    undo(&mut h);
    h.run_steps(3);
    // The window goes with the inlay.
    let e = fluut_model::edit::InlayEdit::Remove("i1".into());
    change(&mut h, "remove", |h| {
        app(h).edit(crate::jobs::Edit::Model(Edit::Inlay(e)));
    });
    h.run_steps(3);
    assert!(app(&mut h).ui.inlay.fit.is_none());
}

/// An L of lines, in place of the star: not the same when it is mirrored.
const L: &str = "kind = \"curves\"\n\n[[artwork.curve]]\nid = \"c1\"\n\
                 path = \"M 0 0 L 40 0 L 40 14 L 12 14 L 12 46 L 0 46 Z\"\n";

/// The reference project with that L, and with the plug turned by 10 degrees.
fn with_l(s: &str) -> String {
    let (a, b) = (
        s.find("kind     = \"star\"").unwrap(),
        s.find("[[inlay]]").unwrap(),
    );
    format!("{}{L}\n{}", &s[..a], &s[b..]).replace("turn = 0", "turn = 10")
}

type Line = [[f64; 2]; 2];

/// The lines that are drawn of the only artwork on a Sheet.
fn drawn(s: &crate::session::Snapshot, sheet: &str) -> Vec<Line> {
    let scene = &s.scenes[sheet];
    let [piece] = &scene.plane.pieces[..] else {
        panic!("one artwork on {sheet}");
    };
    (piece.edges.clone())
        .flat_map(|i| crate::plane::lines_of(scene, i))
        .collect()
}

/// How far `q` is from the nearest of `lines`.
fn far(q: [f64; 2], lines: &[Line]) -> f64 {
    let one = |[a, b]: &Line| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let v = [q[0] - a[0], q[1] - a[1]];
        let len = d[0] * d[0] + d[1] * d[1];
        let t = ((v[0] * d[0] + v[1] * d[1]) / len.max(1e-12)).clamp(0.0, 1.0);
        libm::hypot(v[0] - t * d[0], v[1] - t * d[1])
    };
    lines.iter().map(one).fold(f64::INFINITY, f64::min)
}

/// Places along lines, 1 mm apart.
fn along(lines: &[Line]) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for [a, b] in lines {
        let n = libm::hypot(b[0] - a[0], b[1] - a[1]).ceil().max(1.0);
        for k in 0..=n as u32 {
            let t = f64::from(k) / n;
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

#[test]
fn the_plug_is_the_mirror_image_of_the_pocket_and_is_cut_there() {
    let (p, _d) = copy("inlay_mirror", |s| with_l(&s));
    let mut h = opened(p);
    let s = snapshot(&mut h);
    let (hole, plug) = (drawn(&s, "s1"), drawn(&s, "s2"));
    assert_eq!((hole.len(), plug.len()), (6, 6));
    // Turned over and by 10 degrees, with the middle of its box in the middle
    // of the sheet.
    let (sin, cos) = (
        libm::sin(10_f64.to_radians()),
        libm::cos(10_f64.to_radians()),
    );
    let worst = |flip: f64| {
        let turned: Vec<[f64; 2]> = (along(&hole).iter())
            .map(|[x, y]| [flip * x * cos - y * sin, flip * x * sin + y * cos])
            .collect();
        let middle = [0, 1].map(|k| {
            let v = turned.iter().map(|q| q[k]);
            0.5 * (v.clone().fold(f64::INFINITY, f64::min) + v.fold(f64::NEG_INFINITY, f64::max))
        });
        (turned.iter())
            .map(|q| far([0, 1].map(|k| q[k] - middle[k] + 50.0), &plug))
            .fold(0.0, f64::max)
    };
    assert!(worst(-1.0) < 1e-3, "{}", worst(-1.0));
    assert!(
        worst(1.0) > 5.0,
        "an L that is not mirrored is another shape"
    );

    // The V tool goes round that outline on the floor beside the plug: 1 mm
    // deeper than the edge, which is tan 30 degrees of that to the side.
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    let s = snapshot(&mut h);
    let l = &s.paths["i1~plug~2"].lines.points;
    let low = l.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
    assert!((low + 5.5).abs() < 0.01, "{low}");
    let floor: Vec<Line> = (l.as_chunks::<2>().0.iter())
        .filter(|x| x.iter().all(|p| p[2] < low + 0.01))
        .map(|x| x.map(|p| [f64::from(p[0]), f64::from(p[1])]))
        .collect();
    let beside = libm::tan(30_f64.to_radians());
    for q in along(&plug) {
        let d = far(q, &floor);
        // The way round an outer corner is no nearer than along a side.
        assert!(d > beside - 0.03 && d < beside * 1.5, "{q:?}: {d}");
    }
    // On the screen it is there too.
    select(&mut h, Selection::half("i1", Half::Plug));
    let [a, b] = plug[0];
    let q = at(&mut h, [0, 1].map(|k| (0.5 * (a[k] + b[k])) as f32));
    select(&mut h, Selection::Setup("s2".into()));
    h.hover_at(q);
    h.run_steps(2);
    drag(
        &mut h,
        PointerButton::Primary,
        Modifiers::NONE,
        q,
        egui::Vec2::ZERO,
    );
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.selection, self::plug());
}

#[test]
fn a_half_is_dragged_to_another_sheet() {
    let (p, _d) = copy("inlay_other_sheet", |s| {
        // A third sheet, and room for both halves on the first.
        let third = s[s.rfind("[[setup]]").unwrap()..].to_owned();
        let end = third.find("  [[setup.toolpath]]").unwrap();
        let third = third[..end].replace("\"s2\"", "\"s3\"");
        format!("{s}\n{}", third.replace("Contrast", "Third"))
    });
    let mut h = opened(p);
    let row = |h: &Harness<'static, State>, l: &str| {
        let all = h.query_all_by_label(l);
        let first = all.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
        first.unwrap_or_else(|| panic!("no {l}")).rect().center()
    };
    let (from, to) = (row(&h, "Star: Plug"), row(&h, "Third"));
    change(&mut h, "the drop", |h| {
        h.hover_at(from);
        h.run_steps(2);
        h.drag_at(from);
        h.run_steps(2);
        h.hover_at(from + egui::vec2(0.0, 8.0));
        h.run_steps(2);
        h.hover_at(to);
        h.run_steps(2);
        h.drop_at(to);
        h.run_steps(2);
    });
    h.run_steps(3);
    let on = |h: &mut Harness<'static, State>| {
        let i = inlay(h);
        (i.pocket.setup.unwrap(), i.plug.setup.unwrap(), i.plug.after)
    };
    assert_eq!(on(&mut h), ("s1".into(), "s3".into(), None));
    // The outline and the toolpaths went with it.
    let s = snapshot(&mut h);
    assert!(s.scenes["s2"].plane.pieces.is_empty());
    assert_eq!(s.scenes["s3"].plane.pieces[0].artwork, "i1~plug");
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    let s = snapshot(&mut h);
    let ids: Vec<String> = s.runs("s3").iter().map(|t| t.id.clone()).collect();
    assert_eq!(ids, ["i1~plug~1", "i1~plug~2"]);
    assert!(s.paths.contains_key("i1~plug~2"));
    undo(&mut h);
    assert_eq!(on(&mut h), ("s1".into(), "s2".into(), Some("t1".into())));
    assert!(snapshot(&mut h).scenes["s3"].plane.pieces.is_empty());
    redo(&mut h);
    assert_eq!(on(&mut h).1, "s3");
}

#[test]
fn the_handle_turns_the_plug() {
    let (p, _d) = copy("inlay_turn", |s| {
        with_l(&s).replace("turn = 10", "turn = 0")
    });
    let mut h = opened(p);
    select(&mut h, Selection::Setup("s2".into()));
    app(&mut h).ui.view2d.snap = false;
    select(&mut h, plug());
    let before = drawn(&snapshot(&mut h), "s2");
    let from = app(&mut h)
        .view
        .artwork_handle(Grip::Turn)
        .expect("the handle");
    let centre = at(&mut h, [50.0, 50.0]);
    // From above it to the left: a quarter turn, in steps of 15 degrees.
    let to = centre + egui::vec2(-90.0, -9.0);
    change(&mut h, "the turn", |h| {
        drag(h, PointerButton::Primary, Modifiers::SHIFT, from, to - from);
    });
    h.run_steps(3);
    let i = inlay(&mut h);
    assert_eq!(i.plug.turn.v, 90.0);
    // On the spot, and counter-clockwise as it is drawn.
    let after = drawn(&snapshot(&mut h), "s2");
    for [x, y] in along(&before) {
        let q = [50.0 - (y - 50.0), 50.0 + (x - 50.0)];
        assert!(far(q, &after) < 1e-3, "{q:?}");
    }
    undo(&mut h);
    assert_eq!(inlay(&mut h).plug.turn.v, 0.0);
    assert_eq!(drawn(&snapshot(&mut h), "s2"), before);
    redo(&mut h);
    assert_eq!(inlay(&mut h).plug.turn.v, 90.0);
}

/// Each selected artwork becomes an inlay, all in one step, and the plugs do
/// not lie on each other.
#[test]
fn several_artworks_become_an_inlay_each() {
    let (p, _d) = copy("inlay_several", |s| {
        let (a, b) = (s.find("[[inlay]]").unwrap(), s.find("[[setup]]").unwrap());
        let two = "[[artwork]]\nid = \"a2\"\nname = \"Dot\"\nkind = \"circle\"\n\
                   diameter = 20\n\n";
        let s = format!("{}{two}{}", &s[..a], &s[b..]);
        let s = s
            .replace("diameter = 60", "diameter = 40")
            .replace("inner    = 30", "inner    = 20");
        let on = "  at      = [0, 0]\n";
        let more = "\n  [[setup.artwork]]\n  artwork = \"a2\"\n  anchor  = \"centre\"\n  at      = [35, 0]\n";
        s.replacen(on, &format!("  at      = [-20, 0]\n{more}"), 1)
    });
    let mut h = opened(p);
    stage(&mut h, "TOOLPATHS");
    let both = ["a1", "a2"].map(str::to_owned).into();
    select(&mut h, ArtworkSel::several(Some("s1"), both).into());
    change(&mut h, "V inlay", |h| h.get_by_label("V inlay").click());
    h.run_steps(3);
    let s = snapshot(&mut h);
    let made: Vec<_> = (s.project.inlays.iter())
        .map(|i| (i.artwork.as_str(), i.name.as_str(), i.plug.at.map(|v| v.v)))
        .collect();
    assert_eq!(
        made,
        [("a1", "Star", [-20.0, 0.0]), ("a2", "Dot", [35.0, 0.0])]
    );
    for l in ["Star: Pocket", "Dot: Pocket", "Star: Plug", "Dot: Plug"] {
        assert!(h.query_all_by_label(l).count() > 0, "{l}");
    }
    let plugs: Vec<String> = (s.scenes["s2"].plane.pieces.iter())
        .map(|p| p.artwork.clone())
        .collect();
    let ids: Vec<&str> = s.project.inlays.iter().map(|i| &*i.id).collect();
    assert_eq!(
        plugs,
        ids.iter()
            .map(|i| half_id(i, Half::Plug))
            .collect::<Vec<_>>()
    );
    undo(&mut h);
    assert!(snapshot(&mut h).project.inlays.is_empty());
    redo(&mut h);
    assert_eq!(snapshot(&mut h).project.inlays.len(), 2);
}

/// The fit of the plug lying `by` places too far to the right. The engine makes
/// halves that fit, so a test has to push one aside.
fn pushed(f: &InlayFit, by: usize) -> InlayFit {
    let mut out = f.clone();
    out.overlap = 0.0;
    for j in 0..f.size[1] {
        for i in 0..f.size[0] {
            let n = j * f.size[0] + i;
            let plug = |n: usize| f.floors[n] - f.gaps[n];
            out.gaps[n] = if i < by {
                f32::NAN
            } else {
                f.floors[n] - plug(n - by)
            };
            let over = -f64::from(out.gaps[n]) * f.tan;
            if over > out.overlap {
                let q = [i, j].map(|k| k as f64 * f.step);
                out.overlap = over;
                out.overlap_at = Some([0, 1].map(|k| f.origin[k] + q[k]));
            }
        }
    }
    out
}

/// How much is painted in the red of an overlap, square points.
fn red(h: &Harness<'static, State>) -> f32 {
    let red = crate::brand::c(crate::brand::RED);
    let mut area = 0.0;
    for s in &h.output().shapes {
        let egui::Shape::Mesh(m) = &s.shape else {
            continue;
        };
        for t in m.indices.as_chunks::<3>().0 {
            let v = t.map(|k| m.vertices[k as usize]);
            if v.iter().all(|v| v.color == red) {
                let (a, b) = (v[1].pos - v[0].pos, v[2].pos - v[0].pos);
                area += 0.5 * (a.x * b.y - a.y * b.x).abs();
            }
        }
    }
    area
}

#[test]
fn halves_that_do_not_fit_are_shown_in_red_with_the_overlap() {
    let (p, _d) = copy("inlay_no_fit", |s| s);
    let mut h = opened(p);
    for sheet in ["s1", "s2"] {
        app(&mut h).jobs.simulate(sheet);
        settle(&mut h);
    }
    select(&mut h, pocket());
    from_more(&mut h, "Show fit");
    settle(&mut h);
    h.run_steps(3);
    h.get_by_label("The halves fit.");
    assert_eq!(red(&h), 0.0);
    let mut s = (*snapshot(&mut h)).clone();
    let f = pushed(s.fits["i1"].as_ref().unwrap(), 8);
    assert!(!f.fits());
    let across = f.overlap;
    let place = f.overlap_at.unwrap();
    s.fits.insert("i1".into(), Ok(Arc::new(f)));
    app(&mut h).jobs.snapshot = Some(Arc::new(s));
    // The cut starts at the deepest overlap.
    app(&mut h).ui.inlay.fit = Some(crate::ui::fit::FitWindow::new("i1"));
    h.run_steps(3);
    assert!(h.query_by_label("The halves fit.").is_none());
    h.get_by_label(&format!(
        "The halves do not fit: they overlap by {across:.2} mm across a wall."
    ));
    let cut = app(&mut h).ui.inlay.fit.as_ref().unwrap().across.unwrap();
    assert!((cut - place[1]).abs() < 0.01, "{cut} {place:?}");
    assert!(red(&h) > 20.0, "{}", red(&h));
    // The gap at the pointer, from the left wall to the right one.
    let r = h.get_by_label("The joint cut through").rect();
    let mut said = std::collections::BTreeSet::new();
    for k in 1..60 {
        let x = r.left() + r.width() * k as f32 / 60.0;
        h.hover_at(egui::pos2(x, r.center().y));
        h.run_steps(2);
        for word in ["overlap", "gap", "touching"] {
            let line = format!(": {word}, ");
            if h.query_by_label_contains(&line).is_some() {
                said.insert(word);
            }
        }
    }
    assert!(said.contains("overlap") && said.contains("gap"), "{said:?}");
}

/// The halves are put together by a job, only when the window is open. It
/// shows its progress, the rest of the window works, and it can be stopped.
#[test]
fn putting_the_halves_together_is_a_job_that_can_be_cancelled() {
    let (p, _d) = copy("inlay_fit_job", |s| s);
    let mut h = opened(p);
    for sheet in ["s1", "s2"] {
        app(&mut h).jobs.simulate(sheet);
        settle(&mut h);
    }
    assert!(snapshot(&mut h).fits.is_empty(), "nobody asked");
    select(&mut h, pocket());
    let hold = app(&mut h).jobs.hold();
    from_more(&mut h, "Show fit");
    h.run_steps(3);
    h.get_by_label("Putting the halves together…");
    h.get_by_label("Putting the halves of the inlay together");
    // Meanwhile the user goes elsewhere.
    select(&mut h, plug());
    assert_eq!(app(&mut h).ui.selection, plug());
    // The button of the window, not that of the status bar.
    let at = h
        .get_by_label("Putting the halves together…")
        .rect()
        .center();
    let far = |n: &egui_kittest::Node| n.rect().center().distance(at);
    h.get_all_by_role_and_label(Role::Button, "Cancel")
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap()
        .click();
    h.run_steps(2);
    let stopped = |r: &crate::jobs::Running| r.cx.cancel.is_cancelled();
    assert!(app(&mut h).jobs.running.as_ref().is_some_and(stopped));
    drop(hold);
    settle(&mut h);
    h.run_steps(5);
    // It does not begin again by itself.
    assert!(!app(&mut h).jobs.is_busy());
    assert!(snapshot(&mut h).fits.is_empty());
    h.get_by_label("Both halves are simulated.");
    h.get_by_label("Put the halves together").click();
    h.run_steps(2);
    settle(&mut h);
    h.run_steps(2);
    h.get_by_label("The halves fit.");
    // An edit of something else keeps it.
    let e = Edit::set_setup_field("s1", "name", Some("\"Box\""));
    let kept = snapshot(&mut h).fits["i1"].clone().unwrap();
    change(&mut h, "the name", |h| {
        app(h).edit(crate::jobs::Edit::Model(e));
    });
    let now = snapshot(&mut h).fits["i1"].clone().unwrap();
    assert!(Arc::ptr_eq(&kept, &now));
}
