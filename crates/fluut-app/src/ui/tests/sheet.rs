// SPDX-License-Identifier: MIT OR Apache-2.0

//! A project with a Sheet in the window (#136). The window has no editor for
//! it yet: it opens, calculates and simulates it, and shows nothing that a
//! Sheet does not have.

use super::*;
use crate::jobs::CalcTargets;
use crate::session::ToolpathStatus;
use crate::session::tests::opened;
use crate::vm::handles::{handles, zero_targets};
use crate::vm::inspector::{InspectorVm, Widget};
use crate::vm::playback::{PlaybackVm, StockColour};
use crate::vm::setup::{RowWidget, SetupVm, setup_edit};
use fluut_model::project::SetupKind;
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
    for off in ["Stock", "Work zero"] {
        assert!(!enabled(&h, off), "{off}");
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
    assert_eq!(ids, ["setup-general", "setup-clearance"]);
    let kind = (vm.groups[0].rows.iter())
        .find(|r| r.key == "kind")
        .unwrap();
    assert_eq!(kind.value, "sheet");
    let only = vec![("sheet".to_owned(), "Sheet".to_owned())];
    assert_eq!(kind.widget, RowWidget::Choice(only));
    assert!(setup_edit(&s, "s1", "kind", "three_axis").is_err());
    // Nothing to drag, and no place for the zero that it cannot have.
    assert!(handles(&s, "s1").is_empty());
    assert!(zero_targets(&s, "s1").is_empty());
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
fn no_command_makes_a_sheet_yet() {
    use crate::vm::ribbon::Command;
    use crate::vm::setup::based_on::{child_kinds, parents};
    let sheet = |c: &Command| {
        matches!(
            c,
            Command::NewSetup(SetupKind::Sheet) | Command::NewBasedOn(SetupKind::Sheet)
        )
    };
    assert!(!Command::all().iter().any(sheet));
    assert!(child_kinds(SetupKind::Sheet).is_empty());
    assert!(!child_kinds(SetupKind::ThreeAxis).contains(&SetupKind::Sheet));
    let j = opened("sheet");
    assert!(parents(&j.snapshot.clone().unwrap(), "s1").is_empty());
}
