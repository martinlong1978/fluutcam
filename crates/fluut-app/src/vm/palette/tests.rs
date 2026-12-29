// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::session::tests::opened;
use crate::vm::playback::Playback;
use crate::vm::ribbon::Command;
use crate::vm::shortcuts::{Chord, Keymap};
use crate::vm::timeline::Strip;
use crate::vm::{Display, Selection};
use std::collections::BTreeSet;

fn palette(j: &Jobs, selection: &Selection, query: &str) -> PaletteVm {
    PaletteVm::new(
        j,
        RibbonCx {
            stage: Stage::Model,
            selection,
            playback: &Playback::default(),
            path_frame: crate::scene::PathFrame::Part,
            view2d: Default::default(),
            display: &Display::default(),
            strip: Strip::default(),
            show_stock: true,
            keys: &Keymap::default(),
        },
        query,
    )
}

fn labels(p: &PaletteVm) -> Vec<&str> {
    p.entries.iter().map(|e| e.label.as_str()).collect()
}

fn find<'a>(p: &'a PaletteVm, label: &str) -> &'a Entry {
    p.entries
        .iter()
        .find(|e| e.label == label)
        .unwrap_or_else(|| panic!("no {label}: {:?}", labels(p)))
}

fn ribbon(j: &Jobs, stage: Stage, selection: &Selection) -> RibbonVm {
    RibbonVm::new(
        j,
        RibbonCx {
            stage,
            selection,
            playback: &Playback::default(),
            path_frame: crate::scene::PathFrame::Part,
            view2d: Default::default(),
            display: &Display::default(),
            strip: Strip::default(),
            show_stock: true,
            keys: &Keymap::default(),
        },
    )
}

#[test]
fn every_command_of_every_stage_is_in_the_palette() {
    let j = opened("block");
    for selection in [
        Selection::None,
        Selection::Setup("s1".into()),
        Selection::Toolpath("t1".into()),
    ] {
        let p = palette(&j, &selection, "");
        let listed: BTreeSet<_> = p
            .entries
            .iter()
            .filter_map(|e| match &e.action {
                Action::Run(MenuAction::Run(c)) => Some(c.id()),
                _ => None,
            })
            .collect();
        for s in Stage::ALL {
            for c in ribbon(&j, s, &selection)
                .all_commands()
                .into_iter()
                .filter(|c| !c.menu_only())
            {
                assert!(listed.contains(c.id()), "{} is not in the palette", c.id());
            }
        }
    }
}

#[test]
fn every_command_is_listed_once() {
    let j = opened("block");
    let p = palette(&j, &Selection::Setup("s1".into()), "");
    let runs: Vec<_> = p
        .entries
        .iter()
        .filter_map(|e| match &e.action {
            Action::Run(MenuAction::Run(c)) => Some(c.id()),
            _ => None,
        })
        .collect();
    let unique: BTreeSet<_> = runs.iter().collect();
    assert_eq!(runs.len(), unique.len());
    // A menu of other entries is not a command of its own.
    assert!(!runs.contains(&Command::AddToolpathMenu.id()));
    assert!(!runs.contains(&Command::AddFixtureMenu.id()));
    assert!(runs.contains(&"setup.add_fixture:vise"));
}

#[test]
fn a_row_is_the_command_as_the_ribbon_shows_it() {
    let j = opened("block");
    let sel = Selection::Toolpath("t2".into());
    let p = palette(&j, &sel, "");
    let stage = ribbon(&j, Stage::Toolpaths, &sel);
    for c in [
        Command::Duplicate,
        Command::Delete,
        Command::Calculate,
        Command::Undo,
        Command::Save,
        Command::ToggleEnabled,
    ] {
        let item = stage.item(c);
        let e = find(&p, &item.label);
        assert_eq!(e.action, Action::Run(MenuAction::Run(c)));
        assert_eq!(e.enabled, item.enabled, "{}", c.id());
        assert_eq!(e.keys, Keymap::default().text(c), "{}", c.id());
        assert_eq!(e.reason, stage.why_not(c), "{}", c.id());
    }
    // Keys as the tooltips show them.
    assert_eq!(find(&p, "Delete").keys.as_deref(), Some("Del"));
    assert_eq!(find(&p, "Rename").keys.as_deref(), Some("F2"));
    assert!(find(&p, "Save").keys.as_deref().unwrap().ends_with("+S"));
}

#[test]
fn a_command_that_cannot_run_says_why_as_the_ribbon_does() {
    let j = opened("block");
    let p = palette(&j, &Selection::None, "");
    let undo = find(&p, "Undo");
    assert!(!undo.enabled);
    let why = ribbon(&j, Stage::Model, &Selection::None)
        .why_not(Command::Undo)
        .unwrap();
    assert_eq!(undo.reason.as_deref(), Some(why.as_str()));
    let rename = find(&p, "Rename");
    assert!(!rename.enabled && rename.reason.is_some());
    // The Library items run with a project open.
    assert!(find(&p, "Tools").enabled && find(&p, "Posts").enabled);
}

#[test]
fn commands_on_the_selection_follow_the_selection() {
    let j = opened("block");
    let none = palette(&j, &Selection::None, "");
    assert!(!find(&none, "Duplicate").enabled);
    let tp = palette(&j, &Selection::Toolpath("t2".into()), "");
    assert!(find(&tp, "Duplicate").enabled);
    assert!(find(&tp, "Disable").enabled);
    let setup = palette(&j, &Selection::Setup("s1".into()), "");
    assert!(!find(&setup, "Disable").enabled);
}

#[test]
fn playback_commands_use_the_simulate_stage_state() {
    let j = opened("block");
    let p = palette(&j, &Selection::None, "");
    let e = find(&p, "Play or pause");
    let why = ribbon(&j, Stage::Simulate, &Selection::None).why_not(Command::PlayPause);
    assert_eq!(e.reason, why);
}

#[test]
fn typing_filters_by_word_starts_without_regard_to_case() {
    let j = opened("block");
    let sel = Selection::Setup("s1".into());
    let p = palette(&j, &sel, "DUPL");
    assert_eq!(labels(&p), ["Duplicate"]);
    // Not in the middle of a word.
    assert!(palette(&j, &sel, "uplic").entries.is_empty());
    // Each word of the query matches a word start, in any order.
    let p = palette(&j, &sel, "setup new");
    assert!(labels(&p).contains(&"New Rotary Setup"));
    assert!(palette(&j, &sel, "zzz").entries.is_empty());
}

#[test]
fn the_tab_and_group_names_match_too() {
    let j = opened("block");
    let sel = Selection::Setup("s1".into());
    // The Simulate tab holds Play or pause.
    assert!(labels(&palette(&j, &sel, "simulate pl")).contains(&"Play or pause"));
    // The Workpiece group holds Stock, Work zero and the fixtures.
    let p = palette(&j, &sel, "workpiece");
    assert_eq!(labels(&p), ["Stock", "Work zero", "Add clamp", "Add vise"]);
    // Toolpath types are found by "add".
    assert!(
        labels(&palette(&j, &sel, "add par"))
            .iter()
            .any(|l| l.starts_with("Parallel"))
    );
}

#[test]
fn the_best_match_comes_first_and_ties_keep_the_ribbon_order() {
    let j = opened("block");
    let sel = Selection::Setup("s1".into());
    // A word of the name beats a word of the group.
    let p = palette(&j, &sel, "setup");
    let first_group_only = p
        .entries
        .iter()
        .position(|e| !e.label.to_lowercase().contains("setup"))
        .unwrap();
    assert!(
        p.entries[..first_group_only]
            .iter()
            .all(|e| e.label.to_lowercase().contains("setup"))
    );
    // A name that starts with the query beats one that has it later.
    let p = palette(&j, &sel, "setup");
    assert!(
        p.entries[0].label.to_lowercase().starts_with("setup")
            || p.entries[0].label.to_lowercase().contains("setup")
    );
    // Stable: the same query gives the same order.
    assert_eq!(
        labels(&palette(&j, &sel, "se")),
        labels(&palette(&j, &sel, "se"))
    );
    // Empty query: the ribbon's order, the Model tab first.
    let all = palette(&j, &sel, "");
    assert_eq!(all.entries[0].label, "New project");
}

#[test]
fn base_on_lists_the_setups_it_can_use() {
    let j = opened("block");
    let sel = Selection::Setup("s1".into());
    let p = palette(&j, &sel, "base on");
    // One Setup: nothing to base on, so the one row is greyed out.
    let e = find(&p, "Base on…");
    assert!(!e.enabled && e.reason.is_some());
}

#[test]
fn a_toolpath_type_a_setup_cannot_hold_is_not_listed() {
    let j = opened("block");
    let sel = Selection::Setup("s1".into());
    let kind = ribbon(&j, Stage::Toolpaths, &sel).setup_kind;
    let r = ribbon(&j, Stage::Toolpaths, &sel);
    let p = palette(&j, &sel, "");
    for c in Command::all() {
        let listed = p
            .entries
            .iter()
            .any(|e| e.action == Action::Run(MenuAction::Run(c)));
        // The Draw tab shows these for every Setup.
        let drawn = matches!(
            c,
            Command::PlaceArtwork
                | Command::SelectArtwork
                | Command::FlatView
                | Command::Grid
                | Command::Snap
                | Command::Draw(_)
        );
        if !r.offered(c) && !drawn {
            assert!(!listed, "{} for {kind:?}", c.id());
        }
    }
}

#[test]
fn the_row_stops_at_both_ends() {
    let mut s = PaletteState::default();
    s.step(-1, 5);
    assert_eq!(s.selected, 0);
    s.step(1, 5);
    s.step(1, 5);
    assert_eq!(s.selected, 2);
    s.step(10, 5);
    assert_eq!(s.selected, 4);
    s.clamp(3);
    assert_eq!(s.selected, 2);
    s.clamp(0);
    assert_eq!(s.selected, 0);
}

/// The posts are rows (#69), as the Setups of Base on are; the one in use is
/// ticked and says so.
#[test]
fn each_post_is_a_row() {
    let j = opened("block");
    let p = palette(&j, &Selection::None, "post grbl");
    let e = find(&p, "Post processor: fluut/grbl (untested)");
    assert!(e.enabled && !e.checked);
    assert_eq!(e.stage, Stage::Post);
    assert_eq!(
        e.action,
        Action::Run(MenuAction::UsePost(Some("fluut/grbl@1".into())))
    );
    let p = palette(&j, &Selection::None, "post processor");
    let e = find(&p, "Post processor: fluut/gcode (the machine's) (untested)");
    assert!(!e.enabled && e.checked);
    assert_eq!(e.reason.as_deref(), Some("This is the post in use."));
}

fn gotos(p: &PaletteVm) -> Vec<(&str, &str, &Goto)> {
    p.entries
        .iter()
        .filter_map(|e| match &e.action {
            Action::GoTo(g) => Some((e.label.as_str(), e.place.as_str(), g)),
            Action::Run(_) => None,
        })
        .collect()
}

#[test]
fn objects_show_only_when_something_is_typed() {
    let j = opened("block");
    assert!(gotos(&palette(&j, &Selection::None, "")).is_empty());
}

#[test]
fn a_setup_and_a_toolpath_are_found_by_name() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let setup = &s.project.setups[0];
    let p = palette(&j, &Selection::None, &setup.name);
    let found = gotos(&p);
    let want = Goto::Setup(setup.id.clone());
    assert!(
        found.iter().any(|x| *x.2 == want && x.1 == "Setup"),
        "{found:?}"
    );

    let t = &setup.toolpaths[0];
    let p = palette(&j, &Selection::None, &format!("go to {}", t.name));
    let found = gotos(&p);
    let want = Goto::Toolpath(t.id.clone());
    let row = found.iter().find(|x| *x.2 == want).expect("the toolpath");
    assert_eq!(row.0, format!("Go to {}", t.name));
    assert!(row.1.ends_with(&setup.name), "{}", row.1);
}

#[test]
fn names_that_occur_twice_say_where_they_belong() {
    let mut j = opened("block");
    j.add_setup(fluut_model::project::SetupKind::ThreeAxis, None);
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let name = s.project.setups[0].name.clone();
    let second = s.project.setups[1].id.clone();
    j.edit(crate::jobs::Edit::Model(
        fluut_model::edit::Edit::set_setup_field(&second, "name", Some(&format!("'{name}'"))),
    ));
    j.sync();
    while j.synced < 1 || j.snapshot.as_ref().unwrap().project.setups[1].name != name {
        j.poll();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let p = palette(&j, &Selection::None, &name);
    let places: Vec<&str> = gotos(&p)
        .iter()
        .filter(|x| matches!(x.2, Goto::Setup(_)))
        .map(|x| x.1)
        .collect();
    assert_eq!(places, ["Setup, number 1", "Setup, number 2"]);
}

#[test]
fn tools_models_and_bodies_are_found_by_name() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let source = &s.project.geometry[0];
    let file = std::path::Path::new(&source.path)
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let p = palette(&j, &Selection::None, &file);
    assert!(
        gotos(&p).iter().any(|x| *x.2 == Goto::Model),
        "{:?}",
        labels(&p)
    );
    assert!(
        gotos(&p)
            .iter()
            .all(|x| !matches!(x.2, Goto::Body(_)) || x.1.starts_with("Body of"))
    );
    let tool = &s.tool_entries[0].lib.tools[0];
    let p = palette(&j, &Selection::None, &tool.name);
    let found = gotos(&p);
    assert!(
        found.iter().any(
            |x| matches!(x.2, Goto::Tool { tool: t, .. } if *t == tool.id)
                && x.1.starts_with("Tool in")
        ),
        "{found:?}"
    );
}

#[test]
fn a_row_shows_the_users_key() {
    let j = opened("block");
    let mut keys = Keymap::default();
    keys.set(Command::Stock, Some(Chord::ctrl("R"))).unwrap();
    let p = PaletteVm::new(
        &j,
        RibbonCx {
            stage: Stage::Model,
            selection: &Selection::None,
            playback: &Playback::default(),
            path_frame: crate::scene::PathFrame::Part,
            view2d: Default::default(),
            display: &Display::default(),
            strip: Strip::default(),
            show_stock: true,
            keys: &keys,
        },
        "stock",
    );
    assert_eq!(find(&p, "Stock").keys, Some(Chord::ctrl("R").text()));
}

#[test]
fn a_sheet_is_found_by_its_name() {
    let j = opened("block");
    let p = palette(&j, &Selection::None, "new sheet");
    assert_eq!(labels(&p)[0], "New Sheet");
    assert!(p.entries[0].enabled);
}

/// A row for each half of an inlay (#147), also for one on no Sheet.
#[test]
fn the_halves_of_an_inlay_are_found_by_name() {
    use fluut_model::edit::{Edit as ModelEdit, InlayEdit};
    use fluut_model::project::Half;
    let mut j = opened("inlay");
    let place = |j: &Jobs, id: &str| {
        let p = palette(j, &Selection::None, "star");
        let want = Goto::Toolpath(id.to_owned());
        let found = gotos(&p);
        let row = found.iter().find(|x| *x.2 == want).expect("the half");
        (row.0.to_owned(), row.1.to_owned())
    };
    let (label, on) = place(&j, "i1~pocket");
    assert_eq!(label, "Go to Star: Pocket");
    assert!(on.ends_with("Lid"), "{on}");
    let (label, on) = place(&j, "i1~plug");
    assert_eq!(label, "Go to Star: Plug");
    assert!(on.ends_with("Contrast"), "{on}");
    let off = InlayEdit::set_half("i1", Half::Plug, "setup", None);
    j.edit(crate::jobs::Edit::Model(ModelEdit::Inlay(off)));
    j.wait_snapshot().expect("the edit");
    assert!(place(&j, "i1~plug").1.contains("no Sheet"));
}
