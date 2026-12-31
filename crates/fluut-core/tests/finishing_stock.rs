// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every toolpath that cuts updates the in-process stock (#47, D08 §7): a
//! second finishing toolpath sees the first's result, a rotary Setup's
//! second toolpath sees the first's, and an indexed Setup after a rotary
//! one starts from what the rotary finishing left.

use fluut_core::{JobState, NodeId, Session, Targets};
use fluut_path::{Motion, ToolpathResult};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The reference project `sample` with its project file changed by `edit`
/// and its tool library by `tools`, in a folder of its own.
fn sample(
    sample: &str,
    name: &str,
    edit: impl FnOnce(String) -> String,
    tools: impl FnOnce(String) -> String,
) -> Session {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(sample);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&src, &dir);
    let lib = dir.join("tools/shop.toml");
    let text = tools(std::fs::read_to_string(&lib).unwrap());
    std::fs::write(&lib, text).unwrap();
    let file = dir.join(format!("{sample}.fluut"));
    let text = edit(std::fs::read_to_string(&file).unwrap());
    std::fs::write(&file, text).unwrap();
    Session::open(&file, &[]).unwrap()
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

fn enable(s: &mut Session, ids: &[&str], on: bool) {
    for id in ids {
        s.project.toolpath_mut(id).unwrap().enabled = Some(on);
    }
}

fn all_done(s: &mut Session) {
    let r = s.calculate(&Targets::All);
    assert!(
        r.iter()
            .all(|r| matches!(r.state, JobState::Done { .. } | JobState::Skipped)),
        "{r:?}"
    );
}

/// Length of the moves that feed down to an entry (`Plunge`): the tool
/// feeds from the rapid floor above the stock it knows of.
fn plunges(r: &ToolpathResult) -> f64 {
    r.segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Plunge))
        .map(|s| s.length())
        .sum()
}

/// Length of the moves that do not cut: lifts, rapids and descents.
fn air(r: &ToolpathResult) -> f64 {
    r.segments()
        .filter(|s| {
            s.motion()
                .is_some_and(|m| matches!(m.motion, Motion::Rapid | Motion::Retract))
        })
        .map(|s| s.length())
        .sum()
}

fn cut_length(r: &ToolpathResult) -> f64 {
    r.segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
        .map(|s| s.length())
        .sum()
}

#[test]
fn a_second_finishing_toolpath_sees_the_first() {
    // `dome`: waterline and flats, then a spiral over the dome. Alone, the
    // spiral feeds down to its entries from above the uncut block; after
    // the waterline it lifts and feeds from above what the waterline left,
    // so it spends less in the air. Its cuts do not change.
    let mut s = sample("dome", "finish-after-finish", |t| t, |t| t);
    let g = s.graph();
    for t in ["t1", "t2"] {
        assert!(
            g.nodes[&NodeId::Result("t3".into())]
                .deps
                .contains(&NodeId::Result(t.into())),
            "{t}"
        );
    }
    enable(&mut s, &["t1", "t2"], false);
    all_done(&mut s);
    let alone = s.result("t3").unwrap();
    enable(&mut s, &["t1", "t2"], true);
    all_done(&mut s);
    let after = s.result("t3").unwrap();
    assert!(
        plunges(&after) < plunges(&alone) - 1.0,
        "{} {}",
        plunges(&after),
        plunges(&alone)
    );
    assert!(
        air(&after) < air(&alone) - 1.0,
        "{} {}",
        air(&after),
        air(&alone)
    );
    assert!((cut_length(&after) - cut_length(&alone)).abs() < 1e-6);
}

#[test]
fn editing_a_finishing_toolpath_recalculates_the_ones_after_it() {
    use fluut_model::params::{Num, PValue};
    let mut s = sample("dome", "finish-edit", |t| t, |t| t);
    all_done(&mut s);
    let g0 = s.graph();
    s.project
        .toolpath_mut("t1")
        .unwrap()
        .params
        .set("passes.step_down", Some(PValue::Num(Num::float(3.0))))
        .unwrap();
    let changed = s.graph().changed(&g0);
    for t in ["t2", "t3", "t4", "t5"] {
        assert!(
            changed.contains(&NodeId::Result(t.into())),
            "{t}: {changed:?}"
        );
        assert!(s.is_stale(t), "{t}");
    }
    // Calculating the last one alone calculates the others first.
    let r = s.calculate(&Targets::Toolpaths(vec!["t5".into()]));
    let ids: Vec<&str> = r.iter().map(|r| r.toolpath.as_str()).collect();
    assert_eq!(ids, ["t1", "t2", "t3", "t4", "t5"]);
    assert!(r.iter().all(|r| r.state == JobState::Done { cached: false }
        || r.state == JobState::Done { cached: true }));
    assert!(!s.is_stale("t5"));
}

/// The `shaft` tool library with a short holder on the ball: 6 mm out,
/// Ø8. On the square's flats (tip at radius 10) its bottom is at radius
/// 16, inside the uncut Ø34 stock and clear of the roughed part.
fn short_holder(t: String) -> String {
    t.replace(
        "id            = \"ball-6\"",
        "id            = \"ball-6\"\noverall_length = 6\nholder = { diameter = 8, length = 30 }",
    )
}

#[test]
fn a_rotary_toolpath_sees_the_rough_before_it() {
    let mut s = sample("shaft", "rotary-after-rough", |t| t, short_holder);
    // Without the rough the holder meets the uncut cylinder over the
    // square, and those cuts are left out.
    enable(&mut s, &["t1"], false);
    all_done(&mut s);
    let alone = s.result("t2").unwrap();
    enable(&mut s, &["t1"], true);
    all_done(&mut s);
    let after = s.result("t2").unwrap();
    assert!(
        cut_length(&after) > cut_length(&alone) + 10.0,
        "{} {}",
        cut_length(&after),
        cut_length(&alone)
    );
    // The rough changes the finishing's cache key.
    let g = s.graph();
    assert!(
        g.nodes[&NodeId::Result("t2".into())]
            .deps
            .contains(&NodeId::Result("t1".into()))
    );
}

#[test]
fn an_indexed_setup_after_a_rotary_one_starts_from_its_finishing() {
    // A flat finish over the shaft turned a quarter. Its links lift over
    // the stock the rotary Setup left: lower once the rotary finishing
    // has cut the square and the diameters to size.
    let child = "\n[[setup]]\nid          = \"s2\"\nname        = \"Flats\"\nkind        = \"indexed\"\nbased_on    = \"s1\"\nindex_angle = { mode = \"absolute\", value = 90 }\nstock       = { kind = \"from_previous\" }\n\n  [[setup.toolpath]]\n  id   = \"c1\"\n  name = \"Top\"\n  type = \"parallel\"\n  tool = \"shop#ball-6\"\n\n    [setup.toolpath.passes]\n    stepover = 3\n";
    let mut s = sample("shaft", "indexed-after-rotary", |t| t + child, |t| t);
    let g = s.graph();
    for t in ["t1", "t2", "t3", "t4"] {
        assert!(
            g.nodes[&NodeId::Result("c1".into())]
                .deps
                .contains(&NodeId::Result(t.into())),
            "{t}"
        );
    }
    enable(&mut s, &["t2", "t3", "t4"], false);
    all_done(&mut s);
    let rough_only = s.result("c1").unwrap();
    enable(&mut s, &["t2", "t3", "t4"], true);
    all_done(&mut s);
    let finished = s.result("c1").unwrap();
    assert!(
        air(&finished) + plunges(&finished) < air(&rough_only) + plunges(&rough_only),
        "{} {}",
        air(&finished) + plunges(&finished),
        air(&rough_only) + plunges(&rough_only)
    );
}

/// Says to stop once only, the `at`-th time it is asked, and counts how often
/// it is asked before the first report of progress.
struct Once {
    at: u64,
    asked: AtomicU64,
    before: AtomicU64,
}

impl fluut_cam::Monitor for Once {
    fn cancelled(&self) -> bool {
        self.asked.fetch_add(1, Relaxed) + 1 == self.at
    }

    fn progress(&self, _: u64, _: u64) {
        let _ = (self.before).compare_exchange(0, self.asked.load(Relaxed), Relaxed, Relaxed);
    }
}

/// The stock that the earlier toolpaths leave took seconds to work out before
/// a toolpath began, without a look for a cancel (#265). A cancel there stops
/// the toolpath: it must not go on with a stock that is cut in part.
#[test]
fn a_cancel_while_the_stock_is_worked_out_stops_the_toolpath() {
    // `dome` with a roughing in front, then flats and a spiral.
    let rough = |t: String| {
        t.replacen(r#"type = "contour""#, r#"type = "pocket_3d""#, 1)
            .replacen("min_slope_deg       = 30", "", 1)
    };
    let run = |at| {
        let mut s = sample("dome", &format!("stock-cancel-{at}"), rough, |t| t);
        let r = s.calculate(&Targets::Toolpaths(vec!["t1".into(), "t2".into()]));
        let done = |r: &fluut_core::JobReport| matches!(r.state, JobState::Done { .. });
        assert!(r.len() == 2 && r.iter().all(done), "{r:?}");
        let m = Once {
            at,
            asked: AtomicU64::new(0),
            before: AtomicU64::new(0),
        };
        let r = s.calculate_monitored(&Targets::Toolpaths(vec!["t3".into()]), &m);
        (r.last().unwrap().state.clone(), m.before.into_inner())
    };
    let (state, before) = run(u64::MAX);
    assert_eq!(state, JobState::Done { cached: false });
    assert!(before > 20, "asked {before} times before the first step");
    for at in [1, before / 2, before] {
        assert_eq!(run(at).0, JobState::Cancelled, "{at} of {before}");
    }
}
