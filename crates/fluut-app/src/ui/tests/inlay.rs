// SPDX-License-Identifier: MIT OR Apache-2.0

//! A project with an inlay in the window (#147). The window cannot edit an
//! inlay yet, but it calculates, simulates, posts and saves it, shows its
//! toolpaths and messages, and never changes it.

use super::*;
use crate::jobs::{CalcTargets, PostRequest};
use crate::session::ToolpathStatus;
use crate::vm::ribbon::current_setup;
use crate::vm::timeline::Program;
use fluut_model::edit::Edit;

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

/// An inlay has no row yet: a click on one of its toolpaths, in the view, on
/// the timeline or in a message, selects the Sheet that it is on.
#[test]
fn a_toolpath_of_an_inlay_selects_its_sheet() {
    let (p, _d) = copy("inlay_select", |s| s);
    let mut h = opened(p);
    app(&mut h).ui.select_toolpath("i1~plug~2");
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s2".into()));
    app(&mut h).ui.select_toolpath("i1~pocket~1");
    h.run_steps(3);
    let sel = app(&mut h).ui.selection.clone();
    assert_eq!(sel, Selection::Setup("s1".into()));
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
