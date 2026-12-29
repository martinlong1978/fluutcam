// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::{CalcTargets, Edit, Jobs, Outcome};
use crate::session::tests::opened;
use crate::vm::playback::PlaybackVm;
use crate::vm::playback::StockColour;
use crate::vm::tree::enable_edit;

fn program(j: &Jobs) -> Program {
    Program::new(j.snapshot.as_ref().unwrap())
}

fn calculated(name: &str) -> Jobs {
    let mut j = opened(name);
    j.calculate(CalcTargets::All);
    assert!(matches!(j.wait(), Some(Outcome::Calculated { .. })));
    j
}

fn ids(p: &Program) -> Vec<&str> {
    p.clips.iter().map(|c| c.toolpath.as_str()).collect()
}

/// A program of one Setup with clips of these durations, s.
fn made_of(durations: &[f64]) -> Program {
    let mut t = 0.0;
    let clips: Vec<Clip> = durations
        .iter()
        .enumerate()
        .map(|(i, d)| {
            t += d;
            Clip {
                toolpath: format!("t{i}"),
                name: format!("Toolpath {i}"),
                detail: String::new(),
                tool: String::new(),
                status: RowStatus::Done,
                group: 0,
                start: t - d,
                end: t,
                length: String::new(),
            }
        })
        .collect();
    Program {
        groups: vec![Group {
            setup: "s1".into(),
            label: "Setup 1".into(),
            clips: 0..clips.len(),
            start: 0.0,
            duration: t,
        }],
        duration: t,
        clips,
        ..Program::default()
    }
}

#[test]
fn clips_follow_the_machining_order_with_the_time_estimates() {
    let j = calculated("flipside");
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    assert_eq!(ids(&p), ["t1", "t2", "t3", "t4"]);
    assert_eq!(p.groups.len(), 2);
    assert_eq!(p.groups[1].clips, 2..4);
    // Times start again in each Setup, as its simulation's do.
    assert_eq!(p.clips[2].start, 0.0);
    assert_eq!(p.clips[1].start, p.clips[0].end);
    for c in &p.clips {
        assert!((c.end - c.start - s.times[&c.toolpath]).abs() < 1e-9);
        assert_eq!(c.status, RowStatus::of(s.status(&c.toolpath)));
    }
    // The second Setup starts where the first ends.
    assert_eq!(p.groups[1].start, p.groups[0].duration);
    let total: f64 = s.times.values().sum();
    assert!((p.duration - total).abs() < 1e-9);
    assert_eq!(p.missing, 0);
    assert_eq!(p.total, clock(total));
    // The length is that of the toolpath stats.
    let length: f64 = s
        .stats
        .values()
        .map(|x| x.cut_length + x.rapid_length)
        .sum();
    assert_eq!(p.length, format!("{} mm", fmt_num(length.round())));
    let lines: Vec<&str> = p.totals_tip.lines().collect();
    assert_eq!(lines[0], format!("Estimated time {}", clock(total)));
    assert!(lines[1].starts_with("Cutting ") && lines[1].contains("rapids "));
}

#[test]
fn a_toolpath_with_no_result_has_no_time_and_the_total_says_so() {
    let j = opened("block");
    let p = program(&j);
    assert_eq!(ids(&p), ["t1", "t2", "t3"]);
    assert!(p.clips.iter().all(|c| c.start == c.end));
    assert!(p.clips.iter().all(|c| c.status == RowStatus::NotCalculated));
    assert_eq!((p.duration, p.missing), (0.0, 3));
    assert_eq!(p.total, "No time yet");
    assert_eq!(p.length, "");
    assert_eq!(p.time_text(Some(Spot { clip: 1, t: 0.0 })), p.total);
    // One calculated: the total is at least that.
    let mut j = opened("block");
    j.calculate(CalcTargets::Toolpaths(vec!["t1".into()]));
    j.wait();
    let p = program(&j);
    assert_eq!(p.missing, 2);
    assert_eq!(p.total, format!("{}+", clock(p.duration)));
    assert!(p.length.ends_with(" mm+"), "{}", p.length);
}

#[test]
fn a_disabled_toolpath_stays_in_its_place_and_is_not_missing() {
    let mut j = calculated("block");
    j.edit(Edit::Model(
        enable_edit(&Selection::of_toolpath("t2"), false).unwrap(),
    ));
    j.wait_snapshot().unwrap();
    j.calculate(CalcTargets::All);
    j.wait();
    let p = program(&j);
    assert_eq!(ids(&p), ["t1", "t2", "t3"]);
    assert_eq!(p.clips[1].status, RowStatus::Disabled);
    assert_eq!(p.clips[1].start, p.clips[1].end);
    assert_eq!(p.missing, 0);
}

/// The simulation's clips are the strip's clips, at the same times.
#[test]
fn a_simulated_setup_has_the_clips_of_its_simulation() {
    let mut j = calculated("block");
    let before = program(&j);
    j.simulate("s1");
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    let v = &s.sims["s1"];
    for (c, w) in p.clips.iter().zip(&v.clips) {
        assert_eq!((&c.toolpath, c.start, c.end), (&w.toolpath, w.start, w.end));
    }
    assert_eq!(p.groups[0].duration, v.duration);
    // Simulating changes no time on the strip.
    for (a, b) in before.clips.iter().zip(&p.clips) {
        assert!((a.start - b.start).abs() < 1e-6 && (a.end - b.end).abs() < 1e-6);
    }
}

#[test]
fn markers_show_tool_changes_index_moves_and_clamps() {
    let kinds = |p: &Program| -> Vec<(MarkerKind, usize)> {
        p.markers.iter().map(|m| (m.kind, m.clip)).collect()
    };
    // One tool for the whole job, and an index move to each Setup.
    let j = opened("flipside");
    let p = program(&j);
    assert_eq!(kinds(&p), [(MarkerKind::Index, 0), (MarkerKind::Index, 2)]);
    assert!(p.markers[1].text.contains("180"), "{}", p.markers[1].text);
    assert!(p.groups[1].label.contains("A180°"), "{}", p.groups[1].label);
    // With a clamp on the rotary axis, each index move clamps.
    let mut s = (**j.snapshot.as_ref().unwrap()).clone();
    s.rotary_clamp = true;
    let p = Program::new(&s);
    assert_eq!(
        kinds(&p),
        [
            (MarkerKind::Index, 0),
            (MarkerKind::Clamp, 0),
            (MarkerKind::Index, 2),
            (MarkerKind::Clamp, 2)
        ]
    );
    // `shaft`: a 6 mm end mill, a stop with no tool, then a ball mill.
    let p = program(&opened("shaft"));
    assert_eq!(kinds(&p), [(MarkerKind::Tool, 2)]);
    assert!(p.markers[0].text.contains(&p.clips[2].tool));
}

/// A width for every clip, at least the smallest; the rest of the width
/// by time.
#[test]
fn the_layout_keeps_a_smallest_clip_and_shares_the_rest_by_time() {
    let p = made_of(&[100.0, 1.0, 300.0]);
    let l = Layout::new(&p, 822.0);
    assert!((l.width - 822.0).abs() < 0.01);
    let w: Vec<f32> = l.clips.iter().map(|c| c[1] - c[0]).collect();
    assert_eq!(w[1], MIN_CLIP);
    assert!(
        (w[0] - 200.0).abs() < 0.1 && (w[2] - 600.0).abs() < 0.1,
        "{w:?}"
    );
    // Clips touch: no gap within a Setup.
    assert_eq!(l.clips[0][1], l.clips[1][0]);
    assert_eq!(l.clips[2][1], l.width);
}

/// A toolpath with no time has room for a name while there is some; with
/// no times at all the toolpaths share the strip.
#[test]
fn toolpaths_with_no_time_are_readable() {
    let widths = |d: &[f64], view: f32| -> Vec<f32> {
        let l = Layout::new(&made_of(d), view);
        assert!((l.width - view).abs() < 0.01 || l.width > view, "{l:?}");
        l.clips.iter().map(|c| c[1] - c[0]).collect()
    };
    assert_eq!(widths(&[0.0; 4], 800.0), [200.0; 4]);
    let w = widths(&[0.0, 50.0, 0.0, 50.0], 1000.0);
    assert_eq!((w[0], w[2]), (NO_TIME, NO_TIME));
    assert_eq!(w[1], w[3]);
    let mut d = vec![0.0; 100];
    d[0] = 10.0;
    assert!(widths(&d, 900.0).iter().all(|w| *w >= MIN_CLIP));
}

#[test]
fn a_hundred_short_clips_scroll_and_a_long_one_stays_longer() {
    let mut d = vec![5.0; 100];
    d[40] = 5000.0;
    let p = made_of(&d);
    let l = Layout::new(&p, 900.0);
    assert!(l.width > 900.0);
    assert!(l.clips.iter().all(|c| c[1] - c[0] >= MIN_CLIP - 0.01));
    assert!(l.clips[40][1] - l.clips[40][0] > 10.0 * MIN_CLIP);
    // Only those in view are painted.
    let seen = l.visible(0.0, 900.0);
    assert_eq!(seen.start, 0);
    assert!(seen.len() <= (900.0 / MIN_CLIP) as usize + 1, "{seen:?}");
    let last = l.visible(l.width - 10.0, l.width);
    assert_eq!(last, 99..100);
}

#[test]
fn hitting_a_place_and_drawing_the_playhead_are_inverse() {
    let p = made_of(&[100.0, 0.0, 300.0, 2.0]);
    let l = Layout::new(&p, 500.0);
    for (clip, t) in [(0, 25.0), (2, 100.0), (2, 399.0), (3, 401.0)] {
        let x = l.x_of(&p, Spot { clip, t });
        let back = l.hit(&p, x + 0.001).unwrap();
        assert_eq!(back.clip, clip);
        assert!((back.t - t).abs() < 0.1, "{back:?}");
    }
    // Beyond the ends is the first or the last.
    assert_eq!(l.hit(&p, -50.0), Some(Spot { clip: 0, t: 0.0 }));
    assert_eq!(l.hit(&p, 9e9), Some(Spot { clip: 3, t: 402.0 }));
    // A toolpath with no time is hit too: it starts and ends at one time.
    let x = (l.clips[1][0] + l.clips[1][1]) / 2.0;
    assert_eq!(l.hit(&p, x), Some(Spot { clip: 1, t: 100.0 }));
    assert_eq!(
        Layout::new(&made_of(&[]), 500.0).hit(&made_of(&[]), 3.0),
        None
    );
}

#[test]
fn a_setup_with_no_toolpaths_has_room_for_its_name() {
    let mut p = made_of(&[10.0]);
    p.groups.push(Group {
        setup: "s2".into(),
        label: "Setup 2".into(),
        clips: 1..1,
        start: 10.0,
        duration: 0.0,
    });
    let l = Layout::new(&p, 400.0);
    assert_eq!(l.groups.len(), 2);
    assert!(l.groups[1][1] - l.groups[1][0] >= EMPTY_GROUP);
    assert!(l.groups[1][0] > l.groups[0][1]);
    assert!((l.width - 400.0).abs() < 0.1);
}

/// With a simulation, the strip and the Simulation tab have one playhead.
#[test]
fn scrubbing_in_simulate_moves_the_simulation() {
    let mut j = calculated("block");
    j.simulate("s1");
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    let mut cx = Scrub {
        stage: Stage::Simulate,
        selection: Selection::Setup("s1".into()),
        playback: Playback::default(),
        at: None,
    };
    let t = (p.clips[1].start + p.clips[1].end) / 2.0;
    cx.to(&p, &s, Spot { clip: 1, t });
    assert_eq!(cx.playback.t, t);
    assert_eq!(cx.playback.setup.as_deref(), Some("s1"));
    // The worker is asked for that stock.
    assert_eq!(cx.playback.wanted(false), Some(t));
    // The selection stays.
    assert_eq!(cx.selection, Selection::Setup("s1".into()));
    let spot = cx.playhead(&p, &s).unwrap();
    assert_eq!(spot, Spot { clip: 1, t });
    let v = PlaybackVm::new(&s.sims["s1"], &cx.playback, StockColour::Plain);
    assert!(v.clips[1].current);
    // Moving the Simulation tab's slider moves the strip's playhead.
    cx.playback.seek(0.0, v.duration);
    assert_eq!(cx.playhead(&p, &s), Some(Spot { clip: 0, t: 0.0 }));
    cx.playback.seek(v.duration, v.duration);
    assert_eq!(cx.playhead(&p, &s).unwrap().clip, 2);
}

#[test]
fn scrubbing_into_another_simulated_setup_shows_that_setup() {
    let mut j = calculated("flipside");
    for id in ["s1", "s2"] {
        j.simulate(id);
        j.wait();
    }
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    let mut cx = Scrub {
        stage: Stage::Simulate,
        selection: Selection::Toolpath("t1".into()),
        playback: Playback::default(),
        at: None,
    };
    cx.to(
        &p,
        &s,
        Spot {
            clip: 3,
            t: p.clips[3].start,
        },
    );
    assert_eq!(cx.selection, Selection::Setup("s2".into()));
    assert_eq!(cx.playback.setup.as_deref(), Some("s2"));
    assert_eq!(cx.playback.t, p.clips[3].start);
    assert_eq!(cx.playback.duration, s.sims["s2"].duration);
}

/// Where nothing is simulated, scrubbing selects the toolpath under the
/// playhead, on whichever stage, and the playhead stays there.
#[test]
fn scrubbing_elsewhere_selects_the_toolpath() {
    let j = calculated("flipside");
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    for stage in [Stage::Toolpaths, Stage::Simulate] {
        let mut cx = Scrub {
            stage,
            selection: Selection::Setup("s1".into()),
            playback: Playback::default(),
            at: None,
        };
        let spot = Spot {
            clip: 2,
            t: p.clips[2].end / 2.0,
        };
        cx.to(&p, &s, spot);
        assert_eq!(cx.stage, stage);
        assert_eq!(cx.selection, Selection::Toolpath("t3".into()));
        assert_eq!(cx.playhead(&p, &s), Some(spot));
        assert_eq!(cx.playback, Playback::default());
        // Selecting another toolpath in the Browser takes the playhead to
        // its start.
        cx.selection = Selection::Toolpath("t2".into());
        let start = p.clips[1].start;
        assert_eq!(cx.playhead(&p, &s), Some(Spot { clip: 1, t: start }));
        cx.selection = Selection::Setup("s2".into());
        assert_eq!(cx.playhead(&p, &s), Some(spot));
        cx.selection = Selection::Setup("s1".into());
        assert_eq!(cx.playhead(&p, &s), Some(Spot { clip: 0, t: 0.0 }));
    }
}

/// Into a simulated Setup, scrubbing from another stage opens the Simulate
/// stage, where the result shows (#214). The selection stays.
#[test]
fn scrubbing_a_simulation_opens_simulate() {
    let mut j = calculated("block");
    j.simulate("s1");
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    let mut cx = Scrub {
        stage: Stage::Toolpaths,
        selection: Selection::Toolpath("t2".into()),
        playback: Playback::default(),
        at: None,
    };
    let t = p.clips[1].start + 1.0;
    cx.to(&p, &s, Spot { clip: 1, t });
    assert_eq!(cx.stage, Stage::Simulate);
    assert_eq!(cx.selection, Selection::Toolpath("t2".into()));
    assert_eq!(cx.playback.t, t);
    assert_eq!(cx.playhead(&p, &s), Some(Spot { clip: 1, t }));
}

#[test]
fn the_time_under_the_playhead_counts_from_the_start_of_the_program() {
    let j = calculated("flipside");
    let p = program(&j);
    let t = 3.0;
    let now = p.time_text(Some(Spot { clip: 2, t }));
    assert_eq!(
        now,
        format!("{} / {}", clock(p.groups[0].duration + t), p.total)
    );
    assert_eq!(p.time_text(None), p.total);
}

#[test]
fn the_tooltip_of_a_clip_has_its_whole_name_state_tool_and_time() {
    let j = calculated("block");
    let p = program(&j);
    let tip = p.tooltip(1, p.clips[1].status);
    for part in [
        "Pocket floor raster",
        &p.clips[1].detail,
        &p.clips[1].tool,
        &RowStatus::Done.text(),
        &clock(p.clips[1].end - p.clips[1].start),
    ] {
        assert!(!part.is_empty() && tip.contains(part), "{part}: {tip}");
    }
    // No time where there is none.
    let p = program(&opened("block"));
    let tip = p.tooltip(0, RowStatus::NotCalculated);
    assert!(
        tip.contains("Not calculated") && !tip.contains("0:00"),
        "{tip}"
    );
}

#[test]
fn the_strip_is_one_line_when_closed_or_in_a_low_window() {
    let mut v = Strip::default();
    assert!(v.open && v.full());
    v.low = true;
    assert!(!v.full());
    v.low = false;
    v.open = false;
    assert!(!v.full());
}

/// A toolpath with two tools has a clip for each, with a tool change between
/// them (#144).
#[test]
fn a_plan_has_a_clip_for_each_tool() {
    use crate::session::tests::plans::{TWO, planned};
    let mut j = planned(TWO);
    let p = program(&j);
    assert_eq!(ids(&p), ["t1~1", "t1~2", "t2", "t3"]);
    // Two of the three toolpaths are one clip; the pocket is not two.
    assert_eq!(p.missing, 3);
    j.calculate(CalcTargets::All);
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    let names: Vec<&str> = p.clips.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names[..2],
        ["Pocket, 12 mm flat end mill", "Pocket, 6 mm flat"]
    );
    assert_eq!(p.clips[1].tool, "6 mm flat");
    for c in &p.clips {
        assert!((c.end - c.start - s.times[&c.toolpath]).abs() < 1e-9);
        assert_eq!(c.status, RowStatus::of(s.status(&c.toolpath)));
    }
    let of = |id: &str| s.times[id];
    let total = of("t1") + of("t2") + of("t3");
    assert!((p.duration - total).abs() < 1e-9);
    let changes: Vec<usize> = (p.markers.iter())
        .filter(|m| m.kind == MarkerKind::Tool)
        .map(|m| m.clip)
        .collect();
    assert_eq!(changes, [1]);
    // The pocket starts where its first part does.
    assert_eq!(p.clip_of("t1"), Some(0));
    assert_eq!(p.clip_of("t1~2"), Some(1));
}

/// Scrubbing in a part selects its toolpath, and the playhead stays where it
/// was put.
#[test]
fn scrubbing_through_a_plan_selects_the_toolpath() {
    use crate::session::tests::plans::{TWO, planned};
    let mut j = planned(TWO);
    j.calculate(CalcTargets::All);
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let p = program(&j);
    let mut x = Scrub {
        stage: Stage::Toolpaths,
        selection: Selection::None,
        playback: Playback::default(),
        at: None,
    };
    let to = Spot {
        clip: 1,
        t: p.clips[1].start + 1.0,
    };
    x.to(&p, &s, to);
    assert_eq!(x.selection, Selection::Toolpath("t1".into()));
    assert_eq!(x.at.as_ref().map(|a| &*a.toolpath), Some("t1~2"));
    assert_eq!(x.playhead(&p, &s), Some(to));
}
