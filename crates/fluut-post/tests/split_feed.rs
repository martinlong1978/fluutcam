// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every file of a split program stands on its own (#119): read by itself,
//! as a controller starts it, each cut has its feed in effect, at the value
//! the toolpath means, and the modal words its moves need.

mod rotary_time;

use fluut_geom::Point3;
use fluut_model::DefRef;
use fluut_model::machine::ToolChangeStyle;
use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult};
use fluut_post::builtin::builtin_store;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{CompiledPost, Post, PostJob, PostOutput, Provenance, post, resolve_post};
use rotary_time::{read_cuts, read_moves};
use std::sync::Arc;

/// `base` with `mixins` and the `extra` TOML.
fn leaf(base: &str, mixins: &[&str], extra: &str) -> CompiledPost {
    let mut s = builtin_store();
    let m: Vec<String> = mixins.iter().map(|m| format!("'{m}'")).collect();
    s.insert_toml(&format!(
        "id = 'test/s'\nversion = '1.0'\nextends = '{base}'\nmixins = [{}]\n{extra}",
        m.join(", ")
    ))
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("test/s").unwrap(), None).unwrap();
    CompiledPost::compile(Post::load(&r).unwrap()).unwrap()
}

/// Reads each file of `out` on its own. Every cut that the line map names
/// has the feed of its toolpath segment in effect.
fn check(name: &str, job: &PostJob, cp: &CompiledPost, out: &PostOutput, rotary: Option<char>) {
    let mut checked = 0;
    for (k, text) in out.files.iter().enumerate() {
        let cuts = std::panic::catch_unwind(|| read_cuts(text, rotary))
            .unwrap_or_else(|e| panic!("{name}: file {}: {}\n{text}", k + 1, panic_text(&e)));
        for cut in cuts {
            let Some(e) = out
                .line_map
                .iter()
                .find(|e| e.file == k && e.line == cut.line)
            else {
                continue;
            };
            let tp = &job.setups[e.setup].toolpaths[e.toolpath];
            let seg = &tp.result.passes()[e.pass].segments[e.segment];
            let Some(want) = seg.motion().and_then(|m| tp.feeds.get(m.feed)) else {
                continue;
            };
            if cut.inverse || (cp.post.feed.max > 0.0 && want > cp.post.feed.max) {
                continue;
            }
            let got = cut.feed * cut.unit;
            checked += 1;
            assert!(
                (got - want).abs() <= 0.01 * want + 0.6 * cut.unit,
                "{name}: file {}, line {}: `{}` cuts at {got}, the toolpath means {want}",
                k + 1,
                cut.line + 1,
                cut.text
            );
        }
    }
    assert!(checked > 0, "{name}: no cut was checked");
}

fn panic_text(e: &Box<dyn std::any::Any + Send>) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

/// Feeds of the toolpaths, set before posting.
#[derive(Copy, Clone, Debug)]
enum Feeds {
    /// As the reference suite has them.
    Reference,
    /// Plunge, ramp and the rest equal the cut feed, and every toolpath has
    /// the same one.
    Equal,
    /// All different.
    Different,
}

fn set_feeds(job: &mut PostJob, f: Feeds) {
    for tp in job.setups.iter_mut().flat_map(|s| &mut s.toolpaths) {
        if matches!(f, Feeds::Equal) {
            tp.feeds.cut = 1000.0;
        }
        let c = tp.feeds.cut;
        match f {
            Feeds::Reference => {}
            Feeds::Equal => {
                tp.feeds.plunge = c;
                tp.feeds.ramp = c;
                tp.feeds.lead_in = c;
                tp.feeds.lead_out = c;
                tp.feeds.transition = c;
            }
            Feeds::Different => {
                tp.feeds.plunge = c * 0.3;
                tp.feeds.ramp = c * 0.5;
                tp.feeds.lead_in = c * 0.6;
                tp.feeds.lead_out = c * 0.7;
                tp.feeds.transition = c * 0.8;
            }
        }
    }
}

const SPLIT: &str = "[output]\nmax_file_size = 400";

fn run(
    name: &str,
    base: &str,
    mixins: &[&str],
    rotary: Option<char>,
    feeds: Feeds,
    style: Option<ToolChangeStyle>,
    split: bool,
) {
    let cp = leaf(base, mixins, if split { SPLIT } else { "" });
    let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::default());
    set_feeds(&mut job, feeds);
    if let Some(s) = style {
        job.machine.tool_change = s;
    }
    let out = post(&job, &cp).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(out.files.len() > 1, "{name}: one file only");
    check(name, &job, &cp, &out, rotary);
}

const POSTS: [&str; 24] = [
    "fluut/gcode@1",
    "fluut/grbl@1",
    "fluut/linuxcnc@1",
    "fluut/linuxcnc-4x@1",
    "fluut/grblhal@1",
    "fluut/grblhal-4x@1",
    "fluut/fluidnc@1",
    "fluut/fluidnc-4x@1",
    "fluut/pathpilot@1",
    "fluut/pathpilot-4x@1",
    "fluut/planetcnc@1",
    "fluut/mach3@1",
    "fluut/mach3-4x@1",
    "fluut/mach4@1",
    "fluut/mach4-4x@1",
    "fluut/uccnc@1",
    "fluut/uccnc-4x@1",
    "fluut/reprap@1",
    "fluut/reprap-4x@1",
    "fluut/marlin@1",
    "fluut/masso@1",
    "fluut/masso-4x@1",
    "fluut/centroid@1",
    "fluut/centroid-4x@1",
];

#[test]
fn each_file_of_a_split_program_has_its_feed() {
    for base in POSTS {
        for feeds in [Feeds::Reference, Feeds::Equal, Feeds::Different] {
            for inch in [false, true] {
                // Marlin's inches are a build option (#39).
                if inch && base.contains("marlin") {
                    continue;
                }
                let mixins: &[&str] = if inch { &["fluut/mixin/inch@1"] } else { &[] };
                let rotary = base.contains("4x").then_some('A');
                let name = format!("{base} split, {feeds:?}, inch {inch}");
                run(&name, base, mixins, rotary, feeds, None, true);
            }
        }
    }
}

#[test]
fn each_file_of_a_split_rotary_program_in_g93_has_its_feed() {
    for feeds in [Feeds::Equal, Feeds::Different] {
        for inch in [false, true] {
            let mut mixins = vec!["fluut/mixin/rotary-a@1"];
            if inch {
                mixins.push("fluut/mixin/inch@1");
            }
            for base in ["fluut/linuxcnc@1", "fluut/grblhal@1", "fluut/fluidnc@1"] {
                let name = format!("{base} rotary split, {feeds:?}, inch {inch}");
                run(&name, base, &mixins, Some('A'), feeds, None, true);
            }
        }
    }
}

#[test]
fn each_file_of_a_program_with_one_file_per_tool_has_its_feed() {
    for base in POSTS.into_iter().filter(|p| !p.contains("4x")) {
        for feeds in [Feeds::Reference, Feeds::Equal, Feeds::Different] {
            let name = format!("{base} one file per tool, {feeds:?}");
            let style = Some(ToolChangeStyle::OneFilePerTool);
            run(&name, base, &[], None, feeds, style, false);
        }
    }
}

/// A toolpath of two passes linked by a rapid that stays low, and the
/// clearance height of its start. With `turn`, the passes turn the axis.
fn low_link(turn: bool, clear: f64, low: f64) -> Arc<ToolpathResult> {
    let at = |x: f64, z: f64, a: f64| AxisPos {
        xyz: Point3::new(x, 0.0, z),
        a: turn.then_some(a),
        b: None,
    };
    let m = |motion, feed| MotionInfo::new(motion, feed, 0.01);
    let line = |a, b, mo| Segment::Line { a, b, m: mo };
    let first = |from: AxisPos, to: AxisPos, a1: f64| {
        if turn {
            Segment::Rotary {
                a: from,
                b: AxisPos { a: Some(a1), ..to },
                radius: low,
                m: m(Motion::Cut, FeedRef::Cut),
            }
        } else {
            line(from, to, m(Motion::Cut, FeedRef::Cut))
        }
    };
    let (p0, p1) = (at(0.0, clear, 0.0), at(10.0, clear, 0.0));
    let p2 = at(10.0, low, 0.0);
    let p3 = at(10.0, low, if turn { 90.0 } else { 0.0 });
    let p3 = if turn { p3 } else { at(15.0, low, 0.0) };
    let p4 = at(30.0, low, p3.a.unwrap_or(0.0));
    let p5 = at(30.0, low - 3.0, p4.a.unwrap_or(0.0));
    let rapid = m(Motion::Rapid, FeedRef::Rapid);
    let one = Pass::new(
        PassKind::Cut,
        vec![
            line(p0, p1, rapid),
            line(p1, p2, m(Motion::Plunge, FeedRef::Plunge)),
            first(p2, p3, 90.0),
        ],
    );
    let link = Pass::new(PassKind::Link, vec![line(p3, p4, rapid)]);
    // The second pass starts with a cut, from where the link ended.
    let end = AxisPos {
        xyz: Point3::new(35.0, 0.0, low),
        a: p4.a.map(|a| a + 90.0),
        b: None,
    };
    let two = Pass::new(
        PassKind::Cut,
        vec![
            if turn {
                first(p4, end, end.a.unwrap())
            } else {
                line(p4, p5, m(Motion::Plunge, FeedRef::Plunge))
            },
            line(
                if turn { end } else { p5 },
                if turn {
                    AxisPos {
                        xyz: Point3::new(36.0, 0.0, low),
                        ..end
                    }
                } else {
                    at(35.0, low - 3.0, 0.0)
                },
                m(Motion::Cut, FeedRef::Cut),
            ),
        ],
    );
    Arc::new(ToolpathResult::new(vec![one, link, two]).unwrap())
}

/// Each file that ends for size ends at clearance height or higher, before
/// the spindle stops; each later file goes over the start of its pass, at
/// clearance, then down to it, before any move that cuts (#119).
fn check_safe(name: &str, out: &PostOutput, clear: f64, low: f64) {
    assert!(out.files.len() > 1, "{name}: one file only");
    for (k, text) in out.files.iter().enumerate() {
        let moves = read_moves(text);
        if k + 1 < out.files.len() {
            let last = moves.iter().rev().find(|m| m.spindle).unwrap();
            assert!(
                last.to[2].unwrap() >= clear - 1e-6,
                "{name}: file {} ends low: `{}`\n{text}",
                k + 1,
                last.text
            );
        }
        if k == 0 {
            continue;
        }
        let Some(cut) = moves.iter().position(|m| m.cuts) else {
            continue;
        };
        let before = &moves[..cut];
        let over = before.iter().position(|m| {
            m.to[2].unwrap_or(0.0) >= clear - 1e-6
                && m.to[0].is_some_and(|x| (x - 30.0).abs() < 1e-6)
        });
        let down = before
            .iter()
            .rposition(|m| m.to[2].is_some_and(|z| (z - low).abs() < 1e-6));
        assert!(
            over.is_some()
                && down.is_some_and(|d| d > over.unwrap())
                && before[over.unwrap()..].iter().all(|m| m.spindle),
            "{name}: file {} does not go over the start and down before it cuts\n{text}",
            k + 1
        );
    }
}

#[test]
fn a_file_split_at_a_low_link_ends_and_starts_at_clearance() {
    for (name, mixins, turn, clear, low) in [
        ("3-axis", &[][..], false, 25.0, -5.0),
        ("rotary", &["fluut/mixin/rotary-a@1"][..], true, 40.0, 12.0),
    ] {
        let cp = leaf("fluut/linuxcnc@1", mixins, "[output]\nmax_file_size = 200");
        let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::default());
        job.setups
            .retain(|s| s.name == if turn { "Wrap" } else { "Top" });
        job.setups[0].toolpaths.truncate(1);
        job.setups[0].toolpaths[0].result = low_link(turn, clear, low);
        let out = post(&job, &cp).unwrap_or_else(|e| panic!("{name}: {e}"));
        check_safe(name, &out, clear, low);
    }
}
