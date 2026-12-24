// SPDX-License-Identifier: MIT OR Apache-2.0

//! The time of every rotary cut of the reference suite, read back from the
//! program (#116): what the controller does with it is what the toolpath
//! means, in mm and in inches, with each rotary mixin.

mod rotary_time;

use fluut_geom::Point3;
use fluut_model::DefRef;
use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult};
use fluut_post::builtin::builtin_store;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{
    CompiledPost, Post, PostJob, PostOutput, Provenance, RotaryLetter, WarningKind, post,
    resolve_post,
};
use rotary_time::{Meant, measure, read, total_minutes, within_one_percent};
use std::sync::Arc;

/// LinuxCNC with the rotary mixin `letter`, in the unit `unit`.
fn rotary_post(letter: &str, inch: bool, extra: &str) -> CompiledPost {
    let mut s = builtin_store();
    let unit = if inch { ", 'fluut/mixin/inch@1'" } else { "" };
    s.insert_toml(&format!(
        "id = 'test/r'\nversion = '1.0'\nextends = 'fluut/linuxcnc@1'\n\
         mixins = ['fluut/mixin/rotary-{letter}@1'{unit}]\n{extra}"
    ))
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("test/r").unwrap(), None).unwrap();
    CompiledPost::compile(Post::load(&r).unwrap()).unwrap()
}

/// The built-in 4-axis posts (#36 to #40), with `inch` and `extra` on top.
fn four_axis_posts(inch: bool, extra: &str) -> Vec<(&'static str, CompiledPost)> {
    let unit = if inch { "'fluut/mixin/inch@1'" } else { "" };
    [
        "fluut/linuxcnc-4x",
        "fluut/pathpilot-4x",
        "fluut/grblhal-4x",
        "fluut/fluidnc-4x",
        "fluut/mach3-4x",
        "fluut/mach4-4x",
        "fluut/uccnc-4x",
        "fluut/reprap-4x",
        "fluut/masso-4x",
        "fluut/centroid-4x",
    ]
    .into_iter()
    .map(|base| {
        let mut s = builtin_store();
        s.insert_toml(&format!(
            "id = 'test/r'\nversion = '1.0'\nextends = '{base}@1'\nmixins = [{unit}]\n{extra}"
        ))
        .unwrap();
        let r = resolve_post(&s, &DefRef::parse("test/r").unwrap(), None).unwrap();
        (
            base,
            CompiledPost::compile(Post::load(&r).unwrap()).unwrap(),
        )
    })
    .collect()
}

fn meant(job: &PostJob, s: usize, t: usize) -> Meant {
    let tp = &job.setups[s].toolpaths[t];
    (tp.feeds, tp.result.clone())
}

fn check(name: &str, job: &PostJob, out: &PostOutput, letter: char) {
    within_one_percent(name, &measure(name, out, letter, &|s, t| meant(job, s, t)));
    let all: Vec<Meant> = job
        .setups
        .iter()
        .flat_map(|s| &s.toolpaths)
        .map(|t| (t.feeds, t.result.clone()))
        .collect();
    let want = total_minutes(&all);
    let got: f64 = out
        .files
        .iter()
        .flat_map(|f| read(f, letter))
        .map(|c| c.minutes)
        .sum();
    assert!(
        (got / want - 1.0).abs() < 0.01,
        "{name}: {got} and {want} min"
    );
}

const LETTERS: [(&str, RotaryLetter, char); 3] = [
    ("a", RotaryLetter::A, 'A'),
    ("b", RotaryLetter::B, 'B'),
    ("c", RotaryLetter::C, 'C'),
];

#[test]
fn the_reference_suite_cuts_at_the_feed_it_means() {
    for (name, letter, l) in LETTERS {
        for inch in [false, true] {
            let cp = rotary_post(name, inch, "");
            let opts = SuiteOptions::for_post(&cp);
            let mut job = reference_job(opts, Provenance::default());
            job.machine.rotary.letter = letter;
            let out = post(&job, &cp).unwrap();
            let unit = if inch { "inch" } else { "mm" };
            check(&format!("reference, {name}, {unit}"), &job, &out, l);
        }
    }
}

/// The same for the built-in 4-axis posts, and none of their cuts turns the
/// axis faster than its limit (#116, #118).
#[test]
fn the_built_in_four_axis_posts_keep_the_feed_and_the_speed_limit() {
    for inch in [false, true] {
        for (base, cp) in four_axis_posts(inch, "") {
            let name = format!("{base}, inch {inch}");
            let job = reference_job(SuiteOptions::for_post(&cp), Provenance::default());
            let out = post(&job, &cp).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(out.files[0].contains("\nG93\n") || out.files[0].contains("G93 "));
            check(&name, &job, &out, 'A');
        }
        // These cuts turn 1.5 times, which PathPilot's post refuses.
        for (base, cp) in four_axis_posts(inch, "[dialect]\nmax_angle = 0") {
            let name = format!("{base}, inch {inch}");
            let mut job = limited(cuts(1000.0, [0.0, 20.0, 0.0], &near_the_axis()), Some(3.0));
            // A style every one of these posts offers.
            job.machine.tool_change = fluut_model::machine::ToolChangeStyle::OneFilePerTool;
            let out = post(&job, &cp).unwrap_or_else(|e| panic!("{name}: {e}"));
            let found = measure(&name, &out, 'A', &|s, t| meant(&job, s, t));
            assert!(found.asked <= 3.0 && found.asked > 2.97, "{name}");
            assert!(found.faster < 1.01, "{name}: {}", found.faster);
        }
    }
}

/// Cuts through `to` (X, radius, A) at `feed`, in the reference suite's
/// rotary Setup.
fn cuts(feed: f64, from: [f64; 3], to: &[[f64; 3]]) -> PostJob {
    let ax = |[x, r, a]: [f64; 3]| AxisPos {
        xyz: Point3::new(x, 0.0, r),
        a: Some(a),
        b: None,
    };
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let mut at = ax(from);
    let segs = to
        .iter()
        .map(|&p| {
            let (a, b) = (at, ax(p));
            at = b;
            if a.a == b.a {
                Segment::Line { a, b, m }
            } else {
                Segment::Rotary {
                    a,
                    b,
                    radius: a.xyz.z().max(b.xyz.z()),
                    m,
                }
            }
        })
        .collect();
    let opts = SuiteOptions {
        rotary: true,
        ..SuiteOptions::for_post(&rotary_post("a", false, ""))
    };
    let mut job = reference_job(opts, Provenance::default());
    // Without the warning that the machine must be homed (#172).
    job.machine.homed = false;
    job.setups.retain(|s| s.name == "Wrap");
    let tp = &mut job.setups[0].toolpaths[0];
    tp.feeds.cut = feed;
    tp.result = Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap());
    job
}

/// The cuts of the issue, and harder ones: a small move with a large turn,
/// a radius that changes over the move, slow and fast feeds, tiny moves.
#[test]
fn hard_cuts_run_at_the_feed_they_mean() {
    let mut path = vec![
        [0.0, 10.0, 90.0],
        [0.004, 10.0, 92.88],
        [0.004, 10.0, 452.88],
        // The radius halves over a quarter turn, and grows again.
        [3.0, 5.0, 542.88],
        [3.0, 20.0, 560.0],
        // A wall: almost straight up.
        [3.0, 35.0, 560.5],
        [80.0, 35.0, 560.6],
    ];
    // Steps near the last decimal, which round to none, one or two units.
    let mut p = [80.0, 35.0, 560.6];
    for i in 0..400 {
        let k = f64::from(i);
        p = [
            p[0] + 0.000_37 * (1.0 + k % 7.0),
            p[1] - 0.000_21 * (k % 5.0),
            p[2] + 0.000_9 * (1.0 + k % 11.0),
        ];
        path.push(p);
    }
    for inch in [false, true] {
        let cp = rotary_post("a", inch, "");
        for feed in [0.02, 3.0, 1000.0, 24_000.0] {
            let job = cuts(feed, [0.0, 10.0, 0.0], &path);
            let out = post(&job, &cp).unwrap();
            let unit = if inch { "inch" } else { "mm" };
            check(&format!("F{feed}, {unit}"), &job, &out, 'A');
        }
    }
}

/// The reader finds the fault of #116: degrees per minute where X moves too.
#[test]
fn the_reader_finds_a_cut_that_is_too_fast() {
    let g = "G21 G94\nG0 X0 Y0 Z10 A0\nG1 X0.004 A2.88 F41340\n";
    let c = read(g, 'A');
    assert_eq!(c.len(), 1);
    let rpm = c[0].turn / 360.0 / c[0].minutes;
    assert!((rpm - 82_680.0).abs() < 1.0, "{rpm}");
    // Alone, the same F is degrees per minute, and right.
    let c = read("G21 G94\nG0 X0 Y0 Z10 A0\nG1 A2.88 F41340\n", 'A');
    assert!((c[0].turn / 360.0 / c[0].minutes - 114.83).abs() < 0.01);
}

// The highest speed of the rotary axis (#118). The independent reader
// measures the axis from the posted text alone.

/// A path with cuts far from the axis, which need no limit, and cuts near
/// it, which do: 1000 mm/min at a radius of 1 mm is 159 rev/min.
fn near_the_axis() -> [[f64; 3]; 7] {
    [
        [0.0, 20.0, 90.0],
        [0.0, 20.0, 180.0],
        [0.0, 1.0, 180.0],
        [0.0, 1.0, 270.0],
        [12.0, 1.0, 450.0],
        [12.0, 15.0, 450.0],
        [12.0, 15.0, 540.0],
    ]
}

fn limited(mut job: PostJob, rpm: Option<f64>) -> PostJob {
    job.machine.rotary.max_rpm = rpm;
    job
}

/// How fast the axis turns on a cut, rev/min.
fn rpm(c: &rotary_time::Cut) -> f64 {
    c.turn / 360.0 / c.minutes
}

#[test]
fn no_posted_rotary_line_turns_the_axis_faster_than_its_limit() {
    for inch in [false, true] {
        let cp = rotary_post("a", inch, "");
        for limit in [3.0, 30.0, 100.0] {
            let job = limited(
                cuts(1000.0, [0.0, 20.0, 0.0], &near_the_axis()),
                Some(limit),
            );
            let out = post(&job, &cp).unwrap();
            let name = format!("limit {limit}, inch {inch}");
            let found = measure(&name, &out, 'A', &|s, t| meant(&job, s, t));
            assert!(found.cuts >= 5, "{name}");
            assert!(found.asked <= limit, "{name}: {} rev/min", found.asked);
            // A cut that needed it turns at the limit, not far below.
            if limit < 100.0 {
                assert!(found.asked > limit * 0.99, "{name}: {}", found.asked);
            }
            // Nothing is faster than the toolpath means.
            assert!(found.faster < 1.01, "{name}: {}", found.faster);
        }
    }
}

#[test]
fn lines_that_needed_no_limit_are_written_as_they_were() {
    let cp = rotary_post("a", false, "");
    let job = cuts(1000.0, [0.0, 20.0, 0.0], &near_the_axis());
    let plain = post(&limited(job.clone(), None), &cp).unwrap();
    let kept = post(&limited(job, Some(30.0)), &cp).unwrap();
    assert_eq!(plain.files.len(), kept.files.len());
    let (mut same, mut changed) = (0, 0);
    for (p, k) in plain.files.iter().zip(&kept.files) {
        assert_eq!(p.lines().count(), k.lines().count());
        let fast: Vec<usize> = read(p, 'A')
            .iter()
            .filter(|c| rpm(c) > 30.0)
            .map(|c| c.line)
            .collect();
        for (i, (a, b)) in p.lines().zip(k.lines()).enumerate() {
            if fast.contains(&i) {
                assert_ne!(a, b, "line {}", i + 1);
                changed += 1;
            } else {
                assert_eq!(a, b, "line {}", i + 1);
                same += 1;
            }
        }
    }
    assert!(changed > 0 && same > 0);
    // A limit nothing reaches changes nothing.
    let job = cuts(1000.0, [0.0, 20.0, 0.0], &near_the_axis());
    let high = post(&limited(job, Some(100_000.0)), &cp).unwrap();
    assert_eq!(high.files, plain.files);
    assert!(high.warnings.is_empty());
}

#[test]
fn a_limited_toolpath_warns_once_with_its_setup_and_name() {
    let cp = rotary_post("a", false, "");
    let job = limited(cuts(1000.0, [0.0, 20.0, 0.0], &near_the_axis()), Some(30.0));
    let out = post(&job, &cp).unwrap();
    let w: Vec<_> = out
        .warnings
        .iter()
        .filter(|w| w.kind == WarningKind::RotarySpeedLimited)
        .collect();
    assert_eq!(w.len(), 1);
    assert_eq!((w[0].toolpaths, w[0].items.len()), (1, 1));
    let d = w[0].details().concat();
    assert!(
        d.contains("Setup \"Wrap\"") && d.contains("30 rev/min") && d.contains("longer"),
        "{d}"
    );
    // A second limited toolpath is a second item, not a second warning.
    let mut two = job.clone();
    let mut again = two.setups[0].toolpaths[0].clone();
    again.name = "Wrap again".into();
    two.setups[0].toolpaths.push(again);
    let out = post(&two, &cp).unwrap();
    let w: Vec<_> = out
        .warnings
        .iter()
        .filter(|w| w.kind == WarningKind::RotarySpeedLimited)
        .collect();
    assert_eq!((w.len(), w[0].toolpaths, w[0].items.len()), (1, 2, 2));
    // No warning where nothing is limited.
    let slow = limited(cuts(10.0, [0.0, 20.0, 0.0], &near_the_axis()), Some(30.0));
    assert!(post(&slow, &cp).unwrap().warnings.is_empty());
}

/// Posts that write the feed in degrees per minute (G94) obey it too.
#[test]
fn feeds_in_degrees_per_minute_obey_the_limit() {
    let turns = [[0.0, 1.0, 90.0], [0.0, 1.0, 270.0], [0.0, 1.0, 360.0]];
    for method in ["degrees", "linear_only"] {
        let cp = rotary_post("a", false, &format!("[feed]\nrotary_method = '{method}'"));
        for limit in [0.5, 2.0] {
            let job = limited(cuts(1000.0, [0.0, 1.0, 0.0], &turns), Some(limit));
            let out = post(&job, &cp).unwrap();
            let all: Vec<_> = out.files.iter().flat_map(|f| read(f, 'A')).collect();
            assert!(!all.is_empty(), "{method}");
            for c in &all {
                assert!(rpm(c) <= limit, "{method} {limit}: {} {}", c.text, rpm(c));
            }
            assert!(
                out.warnings
                    .iter()
                    .any(|w| w.kind == WarningKind::RotarySpeedLimited),
                "{method}"
            );
        }
    }
}
