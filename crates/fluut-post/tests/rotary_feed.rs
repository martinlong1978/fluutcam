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
    CompiledPost, Post, PostJob, PostOutput, Provenance, RotaryLetter, post, resolve_post,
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
