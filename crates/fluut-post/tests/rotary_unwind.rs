// SPDX-License-Identifier: MIT OR Apache-2.0

//! After a toolpath that turned the rotary axis many times, where the axis
//! goes next (#120). The posted text is read back by a reader that knows
//! nothing of the emitter: every A word, with the line it is on.
//!
//! - A machine whose axis turns without limit goes the short way: the next
//!   A is the angle that is the same on the part and nearest to where the
//!   axis stands, and every later A keeps its distance from it.
//! - An axis with limits, or one that is asked to unwind, goes back to the
//!   angle the next toolpath is written at.

mod rotary_time;

use fluut_geom::Point3;
use fluut_model::DefRef;
use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult};
use fluut_post::builtin::builtin_store;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{CompiledPost, Post, PostJob, PostOutput, Provenance, post, resolve_post};
use rotary_time::read;
use std::sync::Arc;

fn leaf(extra: &str) -> CompiledPost {
    leaf_over(
        "fluut/linuxcnc",
        &format!("mixins = ['fluut/mixin/rotary-a@1']\n{extra}"),
    )
}

fn leaf_over(base: &str, body: &str) -> CompiledPost {
    let mut s = builtin_store();
    s.insert_toml(&format!(
        "id = 'test/u'\nversion = '1.0'\nextends = '{base}@1'\n{body}"
    ))
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("test/u").unwrap(), None).unwrap();
    CompiledPost::compile(Post::load(&r).unwrap()).unwrap()
}

/// A rotary toolpath of `passes` passes: each goes to its start at clearance,
/// down, cuts while it turns the axis, and up. Together they turn the axis
/// from `from` to `to` degrees.
fn turns(from: f64, to: f64, passes: usize) -> Arc<ToolpathResult> {
    let (clear, low) = (40.0, 12.0);
    let at = |z: f64, a: f64| AxisPos {
        xyz: Point3::new(10.0, 0.0, z),
        a: Some(a),
        b: None,
    };
    let m = |motion, feed| MotionInfo::new(motion, feed, 0.01);
    let rapid = m(Motion::Rapid, FeedRef::Rapid);
    let angle = |i: usize| from + (to - from) * i as f64 / passes as f64;
    let passes = (0..passes)
        .map(|i| {
            let (a0, a1) = (angle(i), angle(i + 1));
            let go = (i == 0).then(|| Segment::Line {
                a: AxisPos {
                    xyz: Point3::new(0.0, 0.0, clear),
                    a: Some(a0),
                    b: None,
                },
                b: at(clear, a0),
                m: rapid,
            });
            Pass::new(
                PassKind::Cut,
                go.into_iter()
                    .chain([
                        Segment::Line {
                            a: at(clear, a0),
                            b: at(low, a0),
                            m: m(Motion::Plunge, FeedRef::Plunge),
                        },
                        Segment::Rotary {
                            a: at(low, a0),
                            b: at(low, a1),
                            radius: low,
                            m: m(Motion::Cut, FeedRef::Cut),
                        },
                        Segment::Line {
                            a: at(low, a1),
                            b: at(clear, a1),
                            m: rapid,
                        },
                    ])
                    .collect(),
            )
        })
        .collect();
    Arc::new(ToolpathResult::new(passes).unwrap())
}

/// The Wrap Setup with two toolpaths: a spiral of 87 turns (A0 to A31320,
/// as measured on a test model), then a toolpath of one turn that starts
/// at 270 degrees on the part. The Side Setup, indexed to 90 degrees,
/// follows when `side`.
fn job(side: bool) -> PostJob {
    let mut job = reference_job(SuiteOptions::for_post(&leaf("")), Provenance::default());
    job.setups
        .retain(|s| s.name == "Wrap" || (side && s.name == "Side"));
    job.setups.sort_by_key(|s| s.name != "Wrap");
    let wrap = &mut job.setups[0];
    wrap.toolpaths.truncate(1);
    wrap.toolpaths[0].result = turns(0.0, 31320.0, 4);
    let mut next = wrap.toolpaths[0].clone();
    next.name = "Next".into();
    next.result = turns(270.0, 630.0, 3);
    wrap.toolpaths.push(next);
    job
}

/// One A word of a program: its file and line, the motion code in effect
/// and the value.
#[derive(Clone, Debug)]
struct Word {
    file: usize,
    line: usize,
    rapid: bool,
    a: f64,
    text: String,
}

/// Every A word of every file, in order, as a controller reads them.
fn words(out: &PostOutput) -> Vec<Word> {
    let mut all = Vec::new();
    for (file, text) in out.files.iter().enumerate() {
        let mut motion = -1;
        for (line, raw) in text.lines().enumerate() {
            let code = raw.split(['(', ';']).next().unwrap_or("");
            let mut a = None;
            for w in code.split_whitespace() {
                let (l, v) = w.split_at(1);
                let Ok(v) = v.parse::<f64>() else { continue };
                match l {
                    "G" if (0.0..=3.0).contains(&v) => motion = v as i32,
                    "A" => a = Some(v),
                    _ => {}
                }
            }
            if let Some(a) = a {
                all.push(Word {
                    file,
                    line,
                    rapid: motion == 0,
                    a,
                    text: code.trim().to_owned(),
                });
            }
        }
    }
    all
}

/// Whether `a` and `b` are the same angle on the part.
fn same_on_part(a: f64, b: f64) -> bool {
    let d = (a - b).rem_euclid(360.0);
    d < 0.01 || 360.0 - d < 0.01
}

fn run(extra: &str, mutate: impl Fn(&mut PostJob), side: bool) -> PostOutput {
    let cp = leaf(extra);
    let mut j = job(side);
    mutate(&mut j);
    post(&j, &cp).unwrap_or_else(|e| panic!("{e}"))
}

fn continuous(j: &mut PostJob) {
    j.machine.rotary.continuous = true;
}

/// The A words of toolpath `t` of Setup 0, from the one that positions the
/// axis at its start (the line before its first mapped line) to its last.
fn of_toolpath(out: &PostOutput, t: usize) -> Vec<Word> {
    let all = words(out);
    let first = out
        .line_map
        .iter()
        .find(|e| (e.setup, e.toolpath) == (0, t))
        .map(|e| (e.file, e.line))
        .unwrap_or_else(|| panic!("no line of toolpath {t}"));
    let last = out
        .line_map
        .iter()
        .rfind(|e| (e.setup, e.toolpath) == (0, t))
        .map(|e| (e.file, e.line))
        .unwrap();
    let start = all
        .iter()
        .rposition(|w| (w.file, w.line) < first)
        .unwrap_or(0);
    all.into_iter()
        .skip(start)
        .take_while(|w| (w.file, w.line) <= last)
        .collect()
}

/// The word that positions the axis at the start of toolpath `t`.
fn first_of(out: &PostOutput, t: usize) -> Word {
    of_toolpath(out, t).remove(0)
}

/// The same on the grblHAL and FluidNC posts (#37): large angles as they
/// stand, then the short way.
#[test]
fn the_grbl_family_takes_the_nearest_angle_after_a_spiral() {
    for base in ["fluut/grblhal", "fluut/fluidnc"] {
        let mut j = job(false);
        continuous(&mut j);
        j.machine.tool_change = fluut_model::machine::ToolChangeStyle::Pause;
        let out = post(&j, &leaf_over(base, "mixins = ['fluut/mixin/rotary-a@1']"))
            .unwrap_or_else(|e| panic!("{base}: {e}"));
        let next = first_of(&out, 1);
        assert!((next.a - 31320.0).abs() <= 180.0, "{base}: `{}`", next.text);
        assert!(same_on_part(next.a, 270.0), "{base}: `{}`", next.text);
    }
}

#[test]
fn a_continuous_axis_takes_the_nearest_angle_after_a_spiral() {
    let out = run("", continuous, false);
    let all = words(&out);
    let next = first_of(&out, 1);
    // The spiral ends at A31320; the next toolpath starts at 270 degrees.
    assert!(
        (next.a - 31320.0).abs() <= 180.0,
        "the axis is sent {} turns: `{}`",
        (next.a - 31320.0) / 360.0,
        next.text
    );
    assert!(same_on_part(next.a, 270.0), "`{}`", next.text);
    assert!(next.rapid, "`{}`", next.text);
    // No A word of the program is a long way from the one before it.
    for p in all.windows(2) {
        assert!(
            (p[1].a - p[0].a).abs() <= 180.0,
            "`{}` after `{}`",
            p[1].text,
            p[0].text
        );
    }
}

#[test]
fn the_toolpath_after_the_spiral_turns_as_it_means() {
    for (name, extra, mutate) in [
        ("continuous", "", continuous as fn(&mut PostJob)),
        ("limited", "", |_: &mut PostJob| {}),
    ] {
        let out = run(extra, mutate, false);
        let cuts: Vec<_> = out.files.iter().flat_map(|f| read(f, 'A')).collect();
        let total: f64 = cuts.iter().map(|c| c.turn).sum();
        // 87 turns, then one: nothing is added or lost by the turn between.
        assert!(
            (total - (31320.0 + 360.0)).abs() < 0.5,
            "{name}: the cuts turn {total} degrees"
        );
        // The part is cut at the angles the toolpaths mean: the last A word
        // is the end of the second toolpath, 630 degrees on the part.
        let all = words(&out);
        let last = all.last().unwrap();
        assert!(same_on_part(last.a, 630.0), "{name}: `{}`", last.text);
        // The first toolpath ends where it ends.
        let before = of_toolpath(&out, 0).pop().unwrap();
        assert!(
            (before.a - 31320.0).abs() < 1e-6,
            "{name}: `{}`",
            before.text
        );
        // The second toolpath: its cut is one turn on from its start.
        let next = of_toolpath(&out, 1);
        let (lo, hi) = (next.first().unwrap().a, next.last().unwrap().a);
        assert!((hi - lo - 360.0).abs() < 1e-6, "{name}: {lo} to {hi}");
    }
}

#[test]
fn an_axis_with_limits_goes_back_as_before() {
    // Not continuous: the axis has limits (a machine with a travel).
    let out = run("", |j| j.machine.rotary.continuous = false, false);
    let next = first_of(&out, 1);
    assert_eq!(next.a, 270.0, "`{}`", next.text);
    assert!(next.rapid);
}

#[test]
fn a_continuous_axis_that_unwinds_goes_back_too() {
    let out = run(
        "",
        |j| {
            j.machine.rotary.continuous = true;
            j.machine.rotary.unwind = true;
        },
        false,
    );
    let next = first_of(&out, 1);
    assert_eq!(next.a, 270.0, "`{}`", next.text);
}

#[test]
fn a_left_handed_axis_takes_the_nearest_angle_in_its_own_sense() {
    let out = run(
        "",
        |j| {
            j.machine.rotary.continuous = true;
            j.machine.rotary.reversed = true;
        },
        false,
    );
    let next = first_of(&out, 1);
    // The spiral ends at A-31320; 270 degrees of the part is A-270.
    assert!((next.a + 31320.0).abs() <= 180.0, "`{}`", next.text);
    assert!(same_on_part(next.a, -270.0), "`{}`", next.text);
    let all = words(&out);
    for p in all.windows(2) {
        assert!((p[1].a - p[0].a).abs() <= 180.0, "`{}`", p[1].text);
    }
}

#[test]
fn an_index_turn_after_a_spiral_takes_the_nearest_angle() {
    // The Side Setup is indexed to 90 degrees.
    let out = run("", continuous, true);
    let all = words(&out);
    let index = all
        .iter()
        .find(|w| w.rapid && same_on_part(w.a, 90.0) && w.a > 100.0)
        .unwrap_or_else(|| panic!("no index turn in {all:#?}"));
    assert!(
        (index.a - 31590.0).abs() <= 180.0 + 1e-6,
        "the index turn is `{}`",
        index.text
    );
    for p in all.windows(2) {
        assert!((p[1].a - p[0].a).abs() <= 180.0, "`{}`", p[1].text);
    }
    // An axis with limits turns to A90.
    let out = run("", |j| j.machine.rotary.continuous = false, true);
    assert!(
        words(&out).iter().any(|w| w.a == 90.0 && w.rapid),
        "{:#?}",
        words(&out)
    );
}

#[test]
fn a_later_file_of_a_split_program_starts_at_the_right_angle() {
    for size in [300, 450, 700, 1200] {
        let cp = leaf(&format!("[output]\nmax_file_size = {size}"));
        let mut j = job(false);
        continuous(&mut j);
        let out = post(&j, &cp).unwrap_or_else(|e| panic!("{size}: {e}"));
        assert!(out.files.len() > 2, "{size}: {} files", out.files.len());
        let all = words(&out);
        for (k, p) in all.windows(2).enumerate() {
            // Within a file or across two: the axis never turns more than a
            // half turn between two A words, and every file that writes the
            // axis writes where it stands.
            assert!(
                (p[1].a - p[0].a).abs() <= 180.0,
                "{size}: file {} line {}: `{}` after `{}` (word {k})",
                p[1].file + 1,
                p[1].line + 1,
                p[1].text,
                p[0].text
            );
        }
        // The second toolpath is cut at the angles it means, whichever file
        // it lands in.
        let next = of_toolpath(&out, 1);
        assert!(same_on_part(next.first().unwrap().a, 270.0), "{size}");
        assert!(same_on_part(next.last().unwrap().a, 630.0), "{size}");
    }
}

/// Tormach, Duet and Centroid do not say what the controller does with an
/// angle beyond 360 degrees (D18), so a spiral is refused (#36, #39, #40). On Mach3, Mach4 and UCCNC a
/// setting of the axis can turn it the wrong way (#38). On a machine that is
/// known to take such angles, a post without the limit goes the short way
/// after it, as LinuxCNC's does, and splits the program as well.
#[test]
fn a_spiral_is_refused_until_the_limit_is_lifted() {
    for base in [
        "fluut/pathpilot-4x",
        "fluut/mach3-4x",
        "fluut/mach4-4x",
        "fluut/uccnc-4x",
        "fluut/reprap-4x",
        "fluut/centroid-4x",
    ] {
        let mut j = job(false);
        continuous(&mut j);
        let e = post(&j, &leaf_over(base, "")).unwrap_err().to_string();
        assert!(
            e.contains("A turns beyond 360 degrees") && e.contains("dialect.max_angle"),
            "{base}: {e}"
        );
        assert!(e.contains("Wrap") && e.contains("A450"), "{base}: {e}");
        for split in ["", "[output]\nmax_file_size = 450"] {
            let cp = leaf_over(base, &format!("[dialect]\nmax_angle = 0\n{split}"));
            let out = post(&j, &cp).unwrap_or_else(|e| panic!("{base}: {e}"));
            assert_eq!(out.files.len() > 1, !split.is_empty(), "{base}");
            let next = first_of(&out, 1);
            assert!(same_on_part(next.a, 270.0), "{base}: `{}`", next.text);
            for p in words(&out).windows(2) {
                assert!((p[1].a - p[0].a).abs() <= 180.0, "{base}: `{}`", p[1].text);
            }
        }
    }
}

/// Cuts from one angle to another, each with a rapid turn to its start at
/// clearance and then the plunge at once, with no rapid down between.
fn turn_and_plunge(cuts: &[(f64, f64)]) -> Arc<ToolpathResult> {
    let (clear, low) = (40.0, 12.0);
    let at = |z: f64, a: f64| AxisPos {
        xyz: Point3::new(10.0, 0.0, z),
        a: Some(a),
        b: None,
    };
    let m = |motion, feed| MotionInfo::new(motion, feed, 0.01);
    let rapid = m(Motion::Rapid, FeedRef::Rapid);
    let mut segs = Vec::new();
    let mut stands: Option<f64> = None;
    for &(a0, a1) in cuts {
        if let Some(a) = stands {
            segs.push(Segment::Rotary {
                a: at(clear, a),
                b: at(clear, a0),
                radius: clear,
                m: rapid,
            });
        }
        segs.extend([
            Segment::Line {
                a: at(clear, a0),
                b: at(low, a0),
                m: m(Motion::Plunge, FeedRef::Plunge),
            },
            Segment::Rotary {
                a: at(low, a0),
                b: at(low, a1),
                radius: low,
                m: m(Motion::Cut, FeedRef::Cut),
            },
            Segment::Line {
                a: at(low, a1),
                b: at(clear, a1),
                m: rapid,
            },
        ]);
        stands = Some(a1);
    }
    Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap())
}

/// The whole turns a rapid leaves out stay left out for the plunge right
/// after it (#218). It turned the axis back by them at the plunge feed.
#[test]
fn a_plunge_after_a_turn_the_short_way_does_not_turn_the_axis() {
    let cuts = [
        (0.0, 350.0),
        (10.0, 100.0),
        (330.0, 200.0),
        (6700.0, 6900.0),
        (30.0, 60.0),
        (300.0, -30.0),
    ];
    for reversed in [false, true] {
        let out = run(
            "",
            |j| {
                continuous(j);
                j.machine.rotary.reversed = reversed;
                j.setups[0].toolpaths.truncate(1);
                j.setups[0].toolpaths[0].result = turn_and_plunge(&cuts);
            },
            false,
        );
        let all = words(&out);
        // The angle at the end of each line, and the turn of each feed move.
        let mut turned = 0.0;
        for p in all.windows(2) {
            let d = p[1].a - p[0].a;
            assert!(
                d.abs() <= 180.0,
                "{reversed}: `{}` after `{}`",
                p[1].text,
                p[0].text
            );
            if !p[1].rapid {
                turned += d.abs();
                assert!(
                    !p[1].text.contains('Z') || d.abs() < 1e-6,
                    "{reversed}: `{}` after `{}`",
                    p[1].text,
                    p[0].text
                );
            }
        }
        let meant: f64 = cuts.iter().map(|(a, b)| (b - a).abs()).sum();
        assert!(
            (turned - meant).abs() < 0.01,
            "{reversed}: the feed moves turn {turned}, not {meant}"
        );
        let sign = if reversed { -1.0 } else { 1.0 };
        assert!(same_on_part(all.last().unwrap().a, sign * -30.0));
    }
}
