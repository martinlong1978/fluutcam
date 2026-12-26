// SPDX-License-Identifier: MIT OR Apache-2.0

//! A Sheet in the window (#136): made with the shared command, its size and
//! its zero typed and chosen in the inspector, and nothing shown that a
//! Sheet does not have.

use super::editing::{click_menu, enter, newer, newer_from};
use super::*;
use crate::jobs::CalcTargets;
use crate::session::ToolpathStatus;
use crate::session::tests::opened;
use crate::vm::handles::{handles, zero_targets};
use crate::vm::inspector::{InspectorVm, Widget};
use crate::vm::playback::{PlaybackVm, StockColour};
use crate::vm::setup::{RowWidget, SetupVm, setup_edit};
use crate::vm::tree::TreeVm;
use egui::accesskit::Role;
use fluut_model::project::{Fixture, SetupKind, SheetAt, SheetZ, ZeroSpec};
use fluut_model::setup::resolve_setup;

#[test]
fn a_sheet_opens_calculates_and_simulates_in_the_window() {
    let mut h = harness();
    h.step();
    open(&mut h, project("sheet"));
    for tab in ["SETUP", "TOOLPATHS", "SIMULATE", "POST", "MODEL"] {
        stage(&mut h, tab);
        app(&mut h).ui.selection = Selection::Setup("s1".into());
        h.run_steps(3);
        app(&mut h).ui.selection = Selection::Toolpath("t2".into());
        h.run_steps(3);
    }
    stage(&mut h, "SETUP");
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    h.run_steps(3);
    assert!(enabled(&h, "New 3-axis Setup"));
    for on in ["New Sheet", "Stock", "Work zero"] {
        // The inspector has a heading "Work zero" too.
        let b = h.get_all_by_role_and_label(Role::Button, on).next();
        assert!(!b.unwrap().accesskit_node().is_disabled(), "{on}");
    }
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    let s = snapshot(&mut h);
    // No model, so no number for what is left on it.
    let vm = PlaybackVm::new(&s.sims["s1"], &Playback::default(), StockColour::Rest);
    assert!(!vm.has_part);
    assert!(vm.summary.starts_with("Rays "), "{}", vm.summary);
    assert!(!vm.summary.contains("rest on the part"), "{}", vm.summary);
    assert!(vm.findings.len() == 1, "{:?}", vm.findings);
    for t in ["t1", "t2", "t3"] {
        let done = [ToolpathStatus::Done, ToolpathStatus::Warning];
        assert!(done.contains(&s.status(t)), "{t}: {:?}", s.status(t));
    }
}

#[test]
fn the_inspector_shows_only_what_a_sheet_has() {
    let j = opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let r = resolve_setup(&s.project, "s1").unwrap();
    let vm = SetupVm::new(&s, &r, "fluut/linuxcnc");
    let ids: Vec<&str> = vm.groups.iter().map(|g| g.id).collect();
    assert_eq!(
        ids,
        [
            "setup-general",
            "setup-sheet",
            "setup-zero",
            "setup-clearance",
            "setup-fixtures"
        ]
    );
    let rows = || vm.groups.iter().flat_map(|g| &g.rows);
    let value = |key: &str| rows().find(|r| r.key == key).unwrap().value.clone();
    assert_eq!(value("sheet.width"), "120");
    assert_eq!(value("sheet.length"), "80");
    assert_eq!(value("sheet.thickness"), "6");
    assert_eq!(value("cut_through"), "0.2");
    assert_eq!(value("zero.place"), "centre");
    assert_eq!(value("zero.z"), "top");
    assert!(rows().all(|r| r.help.is_some()), "a row has no help");
    let kind = rows().find(|r| r.key == "kind").unwrap();
    assert_eq!(kind.value, "sheet");
    let only = vec![("sheet".to_owned(), "Sheet".to_owned())];
    assert_eq!(kind.widget, RowWidget::Choice(only));
    assert!(setup_edit(&s, "s1", "kind", "three_axis").is_err());
    // Nothing to drag: from above, a zero on the top and one on the table
    // are the same point.
    assert!(handles(&s, "s1").is_empty());
    assert!(zero_targets(&s, "s1").is_empty());
}

fn sheet_of(h: &mut Harness<'static, State>, id: &str) -> fluut_model::setup::ResolvedSetup {
    resolve_setup(&snapshot(h).project, id).unwrap()
}

/// Clicks the radio button `label` and waits for its edit.
fn radio(h: &mut Harness<'static, State>, label: &str) {
    let find = |h: &Harness<'static, State>| {
        (h.query_by_role_and_label(Role::RadioButton, label)).map(|n| n.rect())
    };
    wait_for(h, label, |h| find(h).is_some());
    h.get_by_role_and_label(Role::RadioButton, label)
        .scroll_to_me();
    h.run_steps(4);
    let r = snapshot(h).revision;
    h.get_by_role_and_label(Role::RadioButton, label).click();
    newer_from(h, r, label);
}

/// From a new project to a finished Sheet, by clicking and typing.
#[test]
fn a_new_sheet_is_unfinished_until_its_size_is_typed() {
    let mut h = harness();
    h.step();
    let dir = temp("new-sheet");
    scripted(&mut h).answer(DialogKind::New(DisplayUnit::Mm), dir.join("panel"));
    h.get_by_label("New project").click();
    settle(&mut h);
    h.get_by_label("Millimetres").click();
    settle(&mut h);
    stage(&mut h, "SETUP");
    h.get_by_label("New Sheet").click();
    settle(&mut h);
    let Selection::Setup(id) = app(&mut h).ui.selection.clone() else {
        panic!("the new Setup is selected");
    };
    let r = sheet_of(&mut h, &id);
    assert_eq!((r.kind, r.sheet), (SetupKind::Sheet, None));
    assert_eq!(r.cut_through.v, 0.0);
    // The inspector points at the size; the view and the message say what
    // is missing.
    assert_eq!(app(&mut h).ui.inspector_focus, Some("setup-sheet"));
    let error = |h: &mut Harness<'static, State>| -> Option<String> {
        let r = sheet_of(h, &id);
        let d = (r.diagnostics.iter()).find(|d| d.code == "setup.sheet.size")?;
        Some(d.message.clone())
    };
    assert!(
        error(&mut h)
            .unwrap()
            .contains("its width, length, thickness")
    );
    let shown =
        |h: &mut Harness<'static, State>| crate::vm::setup::sheet::unfinished(&sheet_of(h, &id));
    assert!(shown(&mut h).unwrap().contains("Width (X), Length (Y)"));
    // One at a time, each with a unit if the user likes.
    for (label, text, left) in [
        ("Width (X)", "600", Some("its length, thickness")),
        ("Thickness (Z)", "1/2in", Some("its length,")),
        ("Length (Y)", "400", None),
    ] {
        let r = snapshot(&mut h).revision;
        enter(&mut h, label, text);
        newer_from(&mut h, r, label);
        match (error(&mut h), left) {
            (None, None) => {}
            (Some(said), Some(left)) => assert!(said.contains(left), "{said}"),
            other => panic!("{label}: {other:?}"),
        }
    }
    assert_eq!(shown(&mut h), None);
    let size = sheet_of(&mut h, &id).sheet.unwrap().mm();
    assert_eq!(size, Some([600.0, 400.0, 12.7]));
    let scene = snapshot(&mut h).scenes[&id].clone();
    assert!(scene.stock.is_some(), "the view shows the sheet");
    // No sheet is 0 thick, and nothing is changed by a refused entry.
    let r = snapshot(&mut h).revision;
    enter(&mut h, "Thickness (Z)", "0");
    h.run_steps(3);
    h.get_by_label("Must be above 0.");
    enter(&mut h, "Allowed into the table", "-1");
    h.run_steps(3);
    h.get_by_label("Must not be negative.");
    assert_eq!(snapshot(&mut h).revision, r);
    enter(&mut h, "Allowed into the table", "0.3");
    newer(&mut h, r);
    assert_eq!(sheet_of(&mut h, &id).cut_through.v, 0.3);
    // Undo takes back one number.
    let r = snapshot(&mut h).revision;
    h.get_by_label("Undo").click();
    newer(&mut h, r);
    assert_eq!(sheet_of(&mut h, &id).cut_through.v, 0.0);
    assert_eq!(sheet_of(&mut h, &id).sheet.unwrap().mm(), size);
}

/// Each of the nine places, on the top and on the table, is one click, and
/// keeps the other half of the zero. The choice of Z shows in the inspector,
/// beside the zero mark and on the row of the Browser.
#[test]
fn the_zero_of_a_sheet_is_chosen_on_its_picture() {
    let mut h = harness();
    h.step();
    open(&mut h, project("sheet"));
    stage(&mut h, "SETUP");
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    button(&h, "Work zero").click();
    h.run_steps(4);
    let zero = |h: &mut Harness<'static, State>| match sheet_of(h, "s1").zero {
        ZeroSpec::Sheet { at, z } => (at.as_str(), z.as_str()),
        z => panic!("{z:?}"),
    };
    assert_eq!(zero(&mut h), ("centre", "top"));
    for (label, at) in [
        ("Back left corner", "back_left"),
        ("Middle of the back edge", "back"),
        ("Back right corner", "back_right"),
        ("Middle of the left edge", "left"),
        ("Centre", "centre"),
        ("Middle of the right edge", "right"),
        ("Front left corner", "front_left"),
        ("Middle of the front edge", "front"),
        ("Front right corner", "front_right"),
    ] {
        radio(&mut h, label);
        assert_eq!(zero(&mut h), (at, "top"));
    }
    let mark = |h: &mut Harness<'static, State>| {
        let s = snapshot(h);
        TreeVm::new(Some(&s), None, &Selection::None).setups[0]
            .zero
            .clone()
    };
    assert_eq!(mark(&mut h).as_deref(), Some("Z0 top"));
    h.get_by_label("Z0 top");
    radio(&mut h, "Table");
    assert_eq!(zero(&mut h), ("front_right", "table"));
    assert_eq!(mark(&mut h).as_deref(), Some("Z0 table"));
    h.get_by_label("Z0 table");
    assert_eq!(SheetAt::ALL.len() * SheetZ::ALL.len(), 18);
}

/// A clamp is measured from the front left corner of the sheet, on its top,
/// so a new one is on the sheet wherever the work zero is.
#[test]
fn a_new_clamp_is_on_the_sheet_for_every_work_zero() {
    let clamp = |at: &str, z: &str| {
        let mut j = opened("sheet");
        for (k, v) in [("zero.place", at), ("zero.z", z), ("fixtures.add", "clamp")] {
            let s = j.snapshot.clone().unwrap();
            if let Ok(e) = crate::change::setup_entry(&s, "s1", k, v) {
                j.edit(e);
                j.wait_snapshot().unwrap();
            }
        }
        let s = j.snapshot.clone().unwrap();
        match &s.project.setups[0].fixtures.as_ref().unwrap()[..] {
            [Fixture::Clamp { min, max, .. }] => (min.map(|n| n.v), max.map(|n| n.v)),
            f => panic!("{f:?}"),
        }
    };
    let first = clamp("front_left", "top");
    let (min, max) = first;
    // It stands at the back edge of the sheet of 120 x 80 x 6, from the
    // table to its top, as on other stock.
    assert!(min[0] > 0.0 && max[0] < 120.0, "{first:?}");
    assert_eq!((min[1], min[2], max[2]), (80.0, -6.0, 0.0), "{first:?}");
    for (at, z) in [
        ("centre", "top"),
        ("back_right", "table"),
        ("front", "table"),
    ] {
        assert_eq!(clamp(at, z), first, "{at}, {z}");
    }
    // A chuck is for a rotary axis.
    let j = opened("sheet");
    let s = j.snapshot.clone().unwrap();
    assert!(crate::change::setup_entry(&s, "s1", "fixtures.add", "chuck").is_err());
}

#[test]
fn a_missing_depth_shows_as_not_set() {
    let field = |on: &str, name: &str| {
        let mut j = opened(on);
        let id = {
            let s = j.snapshot.clone().unwrap();
            let last = s.project.setups[0].id.clone();
            j.add_toolpath(&last, fluut_model::ToolpathTypeId::Pocket2d);
            j.wait();
            let s = j.snapshot.clone().unwrap();
            s.project.setups[0].toolpaths.last().unwrap().id.clone()
        };
        let s = j.snapshot.clone().unwrap();
        let vm = InspectorVm::new(Some(&s), &Selection::Toolpath(id), "fluut/linuxcnc");
        let InspectorVm::Toolpath(t) = vm else {
            panic!()
        };
        let all = t.tabs.into_iter().flat_map(|g| g.fields);
        all.into_iter().find(|f| f.path == name).unwrap()
    };
    let refs = |w: &Widget| match w {
        Widget::Height {
            refs, reference, ..
        } => (
            refs.iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
            reference.clone(),
        ),
        w => panic!("{w:?}"),
    };
    let f = field("sheet", "heights.bottom");
    assert_eq!((f.value.as_str(), f.set), ("", false));
    assert_eq!(f.default_text, "Default: not set");
    assert!(!f.diagnostics.is_empty(), "no message at the field");
    let (offered, shown) = refs(&f.widget);
    assert_eq!(shown, "");
    assert!(offered.iter().any(|r| r == "stock_top"));
    assert!(
        !offered
            .iter()
            .any(|r| r.starts_with("model_") || r == "work_zero")
    );
    // A 3-axis Setup keeps its default.
    let f = field("plate", "heights.bottom");
    assert_ne!(f.value, "");
    assert!(refs(&f.widget).0.iter().any(|r| r == "model_top"));
}

#[test]
fn a_sheet_based_on_a_sheet_shows_what_it_inherits() {
    let mut h = harness();
    h.step();
    open(&mut h, project("sheet"));
    stage(&mut h, "SETUP");
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    h.run_steps(3);
    // A Sheet based on a Sheet has its size, and shows from where.
    app(&mut h).jobs.add_setup(SetupKind::Sheet, Some("s1"));
    settle(&mut h);
    let id = snapshot(&mut h).project.setups[1].id.clone();
    assert_eq!(app(&mut h).ui.selection, Selection::Setup(id.clone()));
    let size = |h: &mut Harness<'static, State>| sheet_of(h, &id).sheet.unwrap().mm();
    assert_eq!(size(&mut h), Some([120.0, 80.0, 6.0]));
    h.get_all_by_label("from Front").next().unwrap();
    let r = snapshot(&mut h).revision;
    enter(&mut h, "Width (X)", "100");
    newer(&mut h, r);
    assert_eq!(size(&mut h), Some([100.0, 80.0, 6.0]));
    assert_eq!(
        sheet_of(&mut h, "s1").sheet.unwrap().mm(),
        Some([120.0, 80.0, 6.0])
    );
    let r = snapshot(&mut h).revision;
    let b = h.get_all_by_label("Use Front's value").next().unwrap();
    b.click();
    newer(&mut h, r);
    assert_eq!(size(&mut h), Some([120.0, 80.0, 6.0]));
}

#[test]
fn the_model_row_makes_a_sheet_from_its_menu() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    let row = h.get_all_by_label("Model").next().unwrap();
    row.click_secondary();
    h.run_steps(3);
    let sub = h.get_all_by_label_contains("New Setup").last().unwrap();
    sub.click();
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "New Sheet");
    newer(&mut h, r);
    let s = snapshot(&mut h);
    assert_eq!(
        s.project.setups.last().unwrap().kind,
        Some(SetupKind::Sheet)
    );
    assert_eq!(app(&mut h).ui.inspector_focus, Some("setup-sheet"));
}

/// Two rows changed before the window has the project as the first left it:
/// both edits are made from the same old snapshot. The worker makes each
/// from the project as it is by then (#131), so both hold. A place that
/// went back while the user chose the table would be a wrong zero.
#[test]
fn two_edits_from_one_old_snapshot_both_hold() {
    let mut j = opened("sheet");
    j.add_setup(SetupKind::Sheet, Some("s1"));
    j.wait();
    let child = j.snapshot.as_ref().unwrap().project.setups[1].id.clone();
    let what = |s: &crate::session::Snapshot, id: &str| {
        let r = resolve_setup(&s.project, id).unwrap();
        let ZeroSpec::Sheet { at, z } = r.zero else {
            panic!("{:?}", r.zero)
        };
        (r.sheet.unwrap().mm().unwrap(), at.as_str(), z.as_str())
    };
    // The first Sheet has its own fields; the second inherits both.
    for id in [child.as_str(), "s1"] {
        for (first, second, want) in [
            (
                ("sheet.width", "200"),
                ("sheet.thickness", "9"),
                ([200.0, 80.0, 9.0], "centre", "top"),
            ),
            (
                ("zero.place", "back_left"),
                ("zero.z", "table"),
                ([200.0, 80.0, 9.0], "back_left", "table"),
            ),
            (
                ("zero.z", "top"),
                ("zero.place", "front"),
                ([200.0, 80.0, 9.0], "front", "top"),
            ),
        ] {
            let old = j.snapshot.clone().unwrap();
            let before = what(&old, id);
            let edits =
                [first, second].map(|(k, v)| crate::change::setup_entry(&old, id, k, v).unwrap());
            let mut one = None;
            for e in edits {
                j.edit(e);
                let s = j.wait_snapshot().unwrap();
                one.get_or_insert_with(|| what(&s, id));
            }
            let now = |j: &crate::jobs::Jobs| what(j.snapshot.as_ref().unwrap(), id);
            assert_eq!(now(&j), want, "{id}: {first:?}, {second:?}");
            // Each is an undo step of its own.
            j.undo();
            j.wait();
            assert_eq!(Some(now(&j)), one, "{id}: {second:?} undone");
            j.undo();
            j.wait();
            assert_eq!(now(&j), before, "{id}: {first:?} undone");
            for _ in 0..2 {
                j.redo();
                j.wait();
            }
            assert_eq!(now(&j), want);
        }
    }
}

fn artwork_edit(j: &mut crate::jobs::Jobs, key: &str, value: &str) {
    j.edit(crate::jobs::Edit::Model(fluut_model::edit::Edit::Artwork(
        fluut_model::edit::ArtworkEdit::SetPlace {
            setup: "s1".into(),
            artwork: "a1".into(),
            key: key.into(),
            value: Some(value.into()),
        },
    )));
    j.wait_snapshot().unwrap();
}

/// The view of a Sheet is drawn again when artwork on it moves or is hidden.
#[test]
fn the_view_follows_the_artwork() {
    let mut j = opened("sheet");
    let outline = |j: &crate::jobs::Jobs| {
        let scene = j.snapshot.as_ref().unwrap().scenes["s1"].clone();
        let own = scene.edge_ids.iter().filter(|e| e.starts_with("a1/"));
        (own.count(), scene.edges.points.clone())
    };
    let (n, before) = outline(&j);
    assert!(n > 0);
    artwork_edit(&mut j, "at", "[7, 0]");
    let moved = outline(&j);
    assert_eq!(moved.0, n);
    assert_ne!(moved.1, before);
    artwork_edit(&mut j, "hidden", "true");
    assert_eq!(outline(&j).0, 0);
    // It still cuts.
    j.calculate(CalcTargets::All);
    j.wait();
    let s = j.snapshot.clone().unwrap();
    assert!(s.paths.contains_key("t3"), "the outline has a result");
}

/// A drawing that comes into a project with a Sheet lies on it, and one undo
/// takes it away again.
#[test]
fn an_imported_drawing_lies_on_the_sheet() {
    let dir = temp("drawing");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10">
        <rect id="r" width="20" height="10" fill="none" stroke="black"/>
        <circle id="c" cx="5" cy="5" r="2" display="none"/></svg>"#;
    std::fs::write(dir.join("label.svg"), svg).unwrap();
    // The import copies the file beside the project.
    let mut j = crate::jobs::Jobs::start(|| {});
    j.open(super::lock::copy_of("sheet", "drawing-on"));
    j.wait();
    let before = j.snapshot.clone().unwrap().project.clone();
    j.place_artwork(dir.join("label.svg"), None, "s1");
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let a = s.project.artwork.last().unwrap();
    assert_eq!((a.id.as_str(), a.name.as_str()), ("a4", "label"));
    let on = s.project.setups[0].artwork.last().unwrap();
    assert_eq!((on.artwork.as_str(), on.anchor.as_str()), ("a4", "centre"));
    // Only what the drawing shows is in the view.
    let own = s.scenes["s1"].edge_ids.iter();
    assert_eq!(own.filter(|e| e.starts_with("a4/")).count(), 4);
    j.undo();
    j.wait();
    assert_eq!(j.snapshot.as_ref().unwrap().project.artwork, before.artwork);
    assert_eq!(j.snapshot.as_ref().unwrap().project.setups, before.setups);
}
