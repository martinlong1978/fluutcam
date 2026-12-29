// SPDX-License-Identifier: MIT OR Apache-2.0

//! A toolpath with a list of tools in the window's data (#144): what the
//! Browser, the timeline and the inspector read of it and of its parts.

use super::*;
use crate::vm::tool_list::ToolAct;
use fluut_model::Severity;
use fluut_model::params::ParamMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The file of `block`, its pocket with these tools in place of its one.
pub(crate) fn plan_file(tools: &str) -> PathBuf {
    let from = project("block");
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let d = temp(&format!("pocket-tools-{n}"));
    std::fs::create_dir_all(d.join("tools")).unwrap();
    for f in ["block.step", "tools/shop.toml"] {
        std::fs::copy(from.with_file_name(f), d.join(f)).unwrap();
    }
    let text = std::fs::read_to_string(&from).unwrap().replace('\r', "");
    let one = "  tool = \"shop#flat-6\"\n";
    let steps = "    stepover             = 2.4\n    step_down            = 4.0\n";
    assert!(text.contains(one) && text.contains(steps));
    let list = format!("    tools = {tools}\n");
    let text = text.replacen(one, "", 1).replacen(steps, &list, 1);
    let file = d.join("block.fluut");
    std::fs::write(&file, text).unwrap();
    file
}

pub(crate) fn planned(tools: &str) -> Jobs {
    let mut j = Jobs::start(|| {});
    j.open(plan_file(tools));
    assert!(matches!(j.wait(), Some(Outcome::Opened { .. })));
    j
}

pub(crate) const TWO: &str = "[{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\" }]";

fn snap(j: &Jobs) -> Arc<Snapshot> {
    j.snapshot.clone().unwrap()
}

/// Sets the tools of the pocket.
fn set_tools(j: &mut Jobs, tools: &str) -> Arc<Snapshot> {
    j.edit(Edit::Model(fluut_model::edit::Edit::set_toolpath_field(
        "t1",
        "passes.tools",
        Some(tools),
    )));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(s.edit_error, None);
    s
}

fn current(s: ToolpathStatus) -> bool {
    matches!(s, ToolpathStatus::Done | ToolpathStatus::Warning)
}

#[test]
fn a_plan_has_a_part_for_each_tool() {
    let j = planned(TWO);
    let s = snap(&j);
    let t = s.project.toolpath("t1").unwrap().1;
    let named: Vec<(&str, &str)> = (s.calculated_as(t).iter())
        .map(|p| (&*p.id, &*p.name))
        .collect();
    let want = [
        ("t1~1", "Pocket, 12 mm flat end mill"),
        ("t1~2", "Pocket, 6 mm flat"),
    ];
    assert_eq!(named, want);
    assert_eq!(s.toolpath("t1~2").unwrap().tool, "shop#flat-6");
    // Another toolpath is what it is calculated as.
    let t = s.project.toolpath("t2").unwrap().1;
    assert_eq!(s.calculated_as(t), std::slice::from_ref(t));
    assert_eq!(s.toolpath("t2").unwrap().name, "Pocket floor raster");
    assert!(s.toolpath("t1~3").is_none() && s.toolpath("t2~1").is_none());
}

/// Each part is a step of the job, and the toolpath has their results
/// together.
#[test]
fn a_calculated_plan_has_the_state_time_and_length_of_its_parts() {
    let mut j = planned(TWO);
    for id in ["t1", "t1~1", "t1~2"] {
        assert_eq!(snap(&j).status(id), ToolpathStatus::NotCalculated, "{id}");
    }
    j.calculate(CalcTargets::All);
    let progress = j.running.as_ref().unwrap().cx.progress.clone();
    let mut steps = Vec::new();
    while j.running.is_some() {
        assert!(j.wait_event());
        if let Some(t) = j.running.as_ref().and_then(|r| r.toolpath.clone())
            && steps.last() != Some(&t)
        {
            steps.push(t);
        }
    }
    assert_eq!(steps, ["t1~1", "t1~2", "t2", "t3"]);
    assert_eq!(progress.get(), (4, 4));
    // The user has three toolpaths.
    assert_eq!(j.last.clone().unwrap().1, Outcome::Calculated { count: 3 });
    let s = snap(&j);
    for id in ["t1", "t1~1", "t1~2"] {
        assert!(current(s.status(id)), "{id}: {:?}", s.status(id));
    }
    let sum = |f: &dyn Fn(&str) -> f64| f("t1~1") + f("t1~2");
    assert!(s.times["t1~1"] > 0.0 && s.times["t1~2"] > 0.0);
    assert_eq!(s.times["t1"], sum(&|id| s.times[id]));
    let cut = |id: &str| s.stats[id].cut_length;
    assert_eq!(cut("t1"), sum(&cut));
    let rapid = |id: &str| s.stats[id].rapid_length;
    assert_eq!(rapid("t1"), sum(&rapid));
    for id in ["t1~1", "t1~2"] {
        assert!(!s.drawn(id).unwrap().1, "{id}");
    }
}

/// A plan is current only when every part is.
#[test]
fn a_plan_is_out_of_date_with_one_of_its_parts() {
    let mut j = planned(TWO);
    j.calculate(CalcTargets::All);
    j.wait();
    let s = set_tools(
        &mut j,
        "[{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\", stepover = 2 }]",
    );
    assert!(current(s.status("t1~1")), "{:?}", s.status("t1~1"));
    assert_eq!(s.status("t1~2"), ToolpathStatus::Stale);
    assert_eq!(s.status("t1"), ToolpathStatus::Stale);
    assert!(s.times.contains_key("t1~1"));
    assert!(!s.times.contains_key("t1") && !s.stats.contains_key("t1"));
    assert!(s.drawn("t1~2").unwrap().1);
    // One tool more: it was never calculated, and the pocket was.
    let s = set_tools(
        &mut j,
        "[{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\" }, \
         { tool = \"fluut/starter#flat-6\" }]",
    );
    assert_eq!(s.status("t1~3"), ToolpathStatus::NotCalculated);
    assert_eq!(s.status("t1"), ToolpathStatus::Stale);
    // Only what is out of date is calculated again.
    j.calculate(CalcTargets::Toolpaths(vec!["t1".into()]));
    assert_eq!(j.wait(), Some(Outcome::Calculated { count: 1 }));
    assert!(current(snap(&j).status("t1")));
}

#[test]
fn a_plan_fails_with_one_of_its_parts() {
    let mut j = planned("[{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#gone\" }]");
    let s = snap(&j);
    assert_eq!(s.status("t1~1"), ToolpathStatus::NotCalculated);
    assert_eq!(s.status("t1~2"), ToolpathStatus::Error);
    assert_eq!(s.status("t1"), ToolpathStatus::Error);
    j.calculate(CalcTargets::All);
    // The other two toolpaths.
    assert_eq!(j.wait(), Some(Outcome::Calculated { count: 2 }));
    let s = snap(&j);
    assert!(current(s.status("t1~1")));
    assert_eq!(s.status("t1"), ToolpathStatus::Error);
    let errors: Vec<_> = (s.diagnostics("t1").iter())
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (&*d.code, d.toolpath.as_deref()))
        .collect();
    assert_eq!(errors, [("param.tool.missing", Some("t1~2"))]);
    // A list that is wrong as a whole has no parts, and says why.
    let s = set_tools(&mut j, "[]");
    assert!(s.parts.is_empty());
    assert_eq!(s.status("t1"), ToolpathStatus::Error);
    assert_eq!(s.diagnostics("t1")[0].code, "param.tools.empty");
}

#[test]
fn a_disabled_plan_has_disabled_parts() {
    let mut j = planned(TWO);
    j.edit(Edit::Model(
        crate::vm::tree::enable_edit(&crate::vm::Selection::of_toolpath("t1"), false).unwrap(),
    ));
    let s = j.wait_snapshot().unwrap();
    for id in ["t1", "t1~1", "t1~2"] {
        assert_eq!(s.status(id), ToolpathStatus::Disabled, "{id}");
    }
}

/// The toolpath has the messages of its parts. One that all of them give is
/// there once, as its own; one of a single tool is that tool's.
#[test]
fn a_plan_has_the_messages_of_its_parts() {
    // Both tools cut below the stock, and one turns too fast.
    let mut j = planned(
        "[{ tool = \"fluut/starter#flat-12\", spindle_rpm = 90000 }, { tool = \"shop#flat-6\" }]",
    );
    j.edit(Edit::Model(fluut_model::edit::Edit::set_toolpath_field(
        "t1",
        "heights.bottom",
        Some("{ ref = \"stock_bottom\", offset = -0.2 }"),
    )));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(s.edit_error, None);
    j.calculate(CalcTargets::All);
    j.wait();
    let s = snap(&j);
    let of = |code: &str| -> Vec<&str> {
        (s.diagnostics("t1").iter())
            .filter(|d| d.code == code)
            .map(|d| d.toolpath.as_deref().unwrap_or_default())
            .collect()
    };
    let codes: Vec<_> = (s.diagnostics("t1").iter())
        .map(|d| (&d.code, &d.toolpath))
        .collect();
    assert_eq!(of("param.heights.below_stock"), ["t1"], "{codes:?}");
    assert_eq!(
        of("param.tool_params.spindle_rpm.machine_range"),
        ["t1~1"],
        "{codes:?}"
    );
    // A part has its own, all of them.
    for (id, n) in [("t1~1", 1), ("t1~2", 0)] {
        let d = s.diagnostics(id).iter();
        let rpm = d.filter(|d| d.code == "param.tool_params.spindle_rpm.machine_range");
        assert_eq!(rpm.count(), n, "{id}");
        let d = &mut s.diagnostics(id).iter();
        assert!(d.any(|d| d.code == "param.heights.below_stock"), "{id}");
    }
    assert_eq!(s.status("t1"), ToolpathStatus::Warning);
}

/// Cancelled between two parts: the toolpath is not calculated.
#[test]
fn a_plan_with_a_part_missing_is_not_calculated() {
    let mut j = planned(TWO);
    j.calculate(CalcTargets::All);
    while (j.running.as_ref()).is_some_and(|r| r.toolpath.as_deref() != Some("t1~2")) {
        assert!(j.wait_event());
    }
    j.cancel();
    assert_eq!(j.wait(), Some(Outcome::Cancelled));
    let s = snap(&j);
    assert!(current(s.status("t1~1")));
    if !current(s.status("t1~2")) {
        assert_eq!(s.status("t1"), ToolpathStatus::NotCalculated);
        assert!(!s.times.contains_key("t1"));
    }
}

/// The simulation has a clip and a name for each part.
#[test]
fn the_simulation_names_the_parts() {
    let mut j = planned(TWO);
    j.simulate("s1");
    assert!(matches!(j.wait(), Some(Outcome::Simulated { .. })));
    let s = snap(&j);
    let clips: Vec<(&str, &str)> = (s.sims["s1"].clips.iter())
        .map(|c| (&*c.toolpath, &*c.name))
        .collect();
    let want = [
        ("t1~1", "Pocket, 12 mm flat end mill"),
        ("t1~2", "Pocket, 6 mm flat"),
        ("t2", "Pocket floor raster"),
        ("t3", "Cut out"),
    ];
    assert_eq!(clips, want);
    // It calculated them for that, and the stage shows it.
    assert!(current(s.status("t1")));
}

/// The results kept on the disk are there again after the project is opened.
#[test]
fn a_plan_opens_with_its_saved_results() {
    let mut j = planned(TWO);
    let file = snap(&j).path.clone();
    let mut j2 = Jobs::start_in(|| {}, true, None);
    drop(j.wait());
    drop(j);
    j2.open(file.clone());
    j2.wait();
    j2.calculate(CalcTargets::All);
    j2.wait();
    let before = snap(&j2);
    drop(j2);
    let mut j = Jobs::start_in(|| {}, true, None);
    j.open(file);
    j.wait();
    let s = snap(&j);
    assert!(current(s.status("t1")), "{:?}", s.status("t1"));
    assert_eq!(s.times["t1"], before.times["t1"]);
    assert_eq!(s.diagnostics("t1"), before.diagnostics("t1"));
}

fn tools_of(s: &Snapshot) -> (String, Option<Vec<String>>) {
    let t = s.project.toolpath("t1").unwrap().1;
    let list = t.tool_list().map(|l| {
        let one = |e| fluut_model::PValue::Table(ParamMap::clone(e)).to_toml();
        l.iter().map(one).collect()
    });
    (t.tool.clone(), list)
}

/// Does it as the window does, and checks that it is one step to undo and
/// never an error in the list.
fn act(j: &mut Jobs, act: ToolAct) -> Arc<Snapshot> {
    let before = snap(j);
    let e = crate::change::tools(&before, "t1", act).expect("something to do");
    j.edit(e);
    let s = j.wait_snapshot().unwrap();
    assert_eq!(s.edit_error, None);
    j.undo();
    j.wait();
    assert_eq!(snap(j).project, before.project, "one step");
    j.redo();
    j.wait();
    let s = snap(j);
    let wrong: Vec<_> = (s.diagnostics("t1").iter())
        .filter(|d| d.code.starts_with("param.tools.") && d.severity == Severity::Error)
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    s
}

fn value(key: &'static str, v: f64) -> ToolAct {
    let value = Some(fluut_model::PValue::Num(fluut_model::Num::float(v)));
    ToolAct::Value { at: 1, key, value }
}

const STARTER_6: &str = "fluut/starter#flat-6";

/// `block` with a 12 mm tool and values typed for it.
fn typed() -> Jobs {
    let mut j = opened("block");
    for (key, v) in [
        ("tool", "\"fluut/starter#flat-12\""),
        ("tool_params.spindle_rpm", "9000"),
        ("tool_params.feed.cut", "700.0"),
        ("tool_params.feed.plunge", "50.0"),
    ] {
        let e = fluut_model::edit::Edit::set_toolpath_field("t1", key, Some(v));
        j.edit(Edit::Model(e));
        assert_eq!(j.wait_snapshot().unwrap().edit_error, None);
    }
    j
}

/// The first tool added makes a list: the tool there was is the first in it,
/// with what was typed for it. The new one is the next smaller of its kind.
#[test]
fn adding_a_tool_keeps_the_one_there_was_and_its_values() {
    let mut j = typed();
    let s = act(&mut j, ToolAct::Add);
    let (tool, list) = tools_of(&s);
    assert_eq!(tool, "");
    let list = list.unwrap();
    assert_eq!(
        list[0],
        "{ tool = \"fluut/starter#flat-12\", spindle_rpm = 9000, feed = 700.0, \
         step_down = 4.0, stepover = 2.4 }"
    );
    assert_eq!(list.len(), 2);
    assert_eq!(list[1], format!("{{ tool = \"{STARTER_6}\" }}"));
    // A plunge feed has no place in the list: it comes from the presets.
    let t = s.project.toolpath("t1").unwrap().1;
    for path in [
        "tool_params.spindle_rpm",
        "tool_params.feed.cut",
        "tool_params.feed.plunge",
        "passes.stepover",
        "passes.step_down",
    ] {
        assert_eq!(t.params.get(path), None, "{path}");
    }
    assert_eq!(s.parts["t1"].len(), 2);
    // One more, behind the last. There is no smaller one: the same again.
    let (_, list) = tools_of(&act(&mut j, ToolAct::Add));
    assert_eq!(list.unwrap()[2], format!("{{ tool = \"{STARTER_6}\" }}"));
}

/// The way back takes the first tool and its values.
#[test]
fn one_tool_again_has_the_values_of_the_first_in_the_list() {
    let mut j = typed();
    let before = snap(&j);
    act(&mut j, ToolAct::Add);
    let s = act(&mut j, ToolAct::One);
    assert_eq!(tools_of(&s), ("fluut/starter#flat-12".into(), None));
    let (was, is) = (&before.project, &s.project);
    let get = |p: &fluut_model::project::Project, path: &str| {
        p.toolpath("t1").unwrap().1.params.get(path).cloned()
    };
    for path in [
        "tool_params.spindle_rpm",
        "tool_params.feed.cut",
        "passes.stepover",
        "passes.step_down",
    ] {
        assert!(get(was, path).is_some());
        assert_eq!(get(is, path), get(was, path), "{path}");
    }
    assert!(crate::change::tools(&s, "t1", ToolAct::One).is_none());
}

#[test]
fn the_tools_of_a_list_are_changed_one_by_one() {
    let mut j = planned(TWO);
    let s = act(&mut j, value("stepover", 1.5));
    let two = "{ tool = \"shop#flat-6\", stepover = 1.5 }";
    let one = "{ tool = \"fluut/starter#flat-12\" }";
    assert_eq!(tools_of(&s).1.unwrap(), [one, two]);
    let s = act(&mut j, ToolAct::Move { at: 1, up: true });
    assert_eq!(tools_of(&s).1.unwrap(), [two, one]);
    // Nothing is above the first or below the last.
    assert!(crate::change::tools(&s, "t1", ToolAct::Move { at: 0, up: true }).is_none());
    assert!(crate::change::tools(&s, "t1", ToolAct::Move { at: 1, up: false }).is_none());
    act(&mut j, ToolAct::Move { at: 0, up: false });
    // A typed value stays with another tool, as it does without a list.
    let reference = STARTER_6.to_owned();
    let s = act(&mut j, ToolAct::Use { at: 1, reference });
    let three = format!("{{ tool = \"{STARTER_6}\", stepover = 1.5 }}");
    assert_eq!(tools_of(&s).1.unwrap(), [one, &three]);
    let clear = ToolAct::Value {
        at: 1,
        key: "stepover",
        value: None,
    };
    let s = act(&mut j, clear);
    assert_eq!(
        tools_of(&s).1.unwrap()[1],
        format!("{{ tool = \"{STARTER_6}\" }}")
    );
    // The one that is left is the tool of the toolpath.
    act(&mut j, value("feed", 300.0));
    let s = act(&mut j, ToolAct::Remove { at: 0 });
    assert_eq!(tools_of(&s), (STARTER_6.into(), None));
    let t = s.project.toolpath("t1").unwrap().1;
    let feed = t.params.get("tool_params.feed.cut");
    assert_eq!(feed.and_then(fluut_model::PValue::num), Some(300.0));
}

/// The list may change before a click is worked off (#131): the click means
/// the tool that was shown at that place, and does nothing without it.
#[test]
fn a_change_finds_its_tool_in_a_list_that_moved() {
    let mut j = planned(TWO);
    let s = snap(&j);
    let e = |act| crate::change::tools(&s, "t1", act).unwrap();
    let edits = [
        e(ToolAct::Move { at: 0, up: false }),
        e(value("feed", 300.0)),
        e(ToolAct::Remove { at: 1 }),
    ];
    for x in edits {
        j.edit(x);
    }
    let last = loop {
        let s = j.wait_snapshot().unwrap();
        if s.edit_error.is_some() {
            break s;
        }
    };
    // It was moved up, then got its feed there. It is not the one that was
    // to be removed any more.
    let want = [
        "{ tool = \"shop#flat-6\", feed = 300.0 }",
        "{ tool = \"fluut/starter#flat-12\" }",
    ];
    assert_eq!(tools_of(&last).1.unwrap(), want);
    let why = last.edit_error.as_deref().unwrap();
    assert!(why.starts_with("The list of tools changed"), "{why}");
}

/// The tools that clear the flat areas of a V-carving are beside its own
/// tool: they come and go without a change to it (#146).
#[test]
fn a_v_carving_gets_tools_for_its_flat_areas() {
    let mut j = opened("vcarve");
    let before = snap(&j);
    assert!(crate::change::tools(&before, "t1", ToolAct::One).is_none());
    let s = act(&mut j, ToolAct::Add);
    let v = "shop#v-90".to_owned();
    let six = format!("{{ tool = \"{STARTER_6}\" }}");
    assert_eq!(tools_of(&s), (v.clone(), Some(vec![six.clone()])));
    // The settings of the V tool are still its own.
    let step = |s: &Snapshot| {
        let t = s.project.toolpath("t1").unwrap().1;
        (t.params.get("passes.step_down")).and_then(fluut_model::PValue::num)
    };
    assert_eq!(step(&s), Some(1.2));
    let names: Vec<&str> = s.parts["t1"].iter().map(|p| &*p.tool).collect();
    assert_eq!(names, [STARTER_6, "shop#v-90"]);
    // One more goes behind it. There is no smaller one: the same again.
    let s = act(&mut j, ToolAct::Add);
    assert_eq!(tools_of(&s).1.unwrap(), [six.clone(), six]);
    let s = act(&mut j, value("feed", 300.0));
    let typed = format!("{{ tool = \"{STARTER_6}\", feed = 300.0 }}");
    assert_eq!(tools_of(&s).1.unwrap()[1], typed);
    assert_eq!(step(&s), Some(1.2));
    // Without the last of them the V tool works alone again.
    act(&mut j, ToolAct::Remove { at: 1 });
    let s = act(&mut j, ToolAct::Remove { at: 0 });
    assert_eq!(tools_of(&s), (v.clone(), None));
    assert_eq!(s.project, before.project);
    act(&mut j, ToolAct::Add);
    act(&mut j, ToolAct::Add);
    let s = act(&mut j, ToolAct::One);
    assert_eq!(tools_of(&s), (v, None));
    assert_eq!(s.project, before.project);
}

/// A V-carving without a tool yet can have the tools for its flat areas.
#[test]
fn tools_for_flat_areas_do_not_need_the_v_tool_first() {
    let mut j = opened("vcarve");
    let e = fluut_model::edit::Edit::set_toolpath_field("t1", "tool", None);
    j.edit(Edit::Model(e));
    j.wait_snapshot().unwrap();
    let s = act(&mut j, ToolAct::Add);
    assert_eq!(tools_of(&s).1.unwrap().len(), 1);
}
