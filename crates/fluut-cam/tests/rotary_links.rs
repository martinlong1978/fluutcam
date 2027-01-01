// SPDX-License-Identifier: MIT OR Apache-2.0

//! The moves between the cuts of `rotary_rough` (#217): the order and the
//! direction of the cuts, how deep the tool rapids down, and how high it
//! lifts. The cuts themselves must not change, and no move between them may
//! touch the part or the stock left at that time, at any angle on its way.

mod support;

use fluut_cam::stock::{LayeredStock, Profile};
use fluut_cam::{Generated, RotaryAxisInfo, RotaryInfo, StrategyInput, calculate};
use fluut_geom::{Affine, Point3};
use fluut_model::project::SetupKind;
use fluut_model::resolve::HeightEnv;
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult};
use rayon::prelude::*;
use std::f64::consts::TAU;
use support::audit::{Around, Shape};
use support::cam::{codes, tp};
use support::parts::{Known, lying, shaft_of, turned_body};
use support::turned::To;

const FLAT_6: &str = "shape = \"flat\"\ndiameter = 6\nflute_length = 40";

fn made(text: &str) -> Tool {
    let lib = format!(
        "format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"t\"\n{text}\n\
         [[tool.preset]]\nmaterial = \"MDF\"\nrpm = 10000\nfeed = 1000\nplunge = 300\n\
         stepover = 2.4\nstep_down = 2\n"
    );
    ToolLibrary::parse(&lib).unwrap().0.tools.remove(0)
}

fn square(half: f64) -> [[f64; 2]; 4] {
    [[-half, -half], [half, -half], [half, half], [-half, half]]
}

/// A circle of radius `r` cut off at ±`flat`, as a polygon.
fn flats(r: f64, flat: f64) -> Vec<[f64; 2]> {
    let end = libm::acos(flat / r);
    let arc = |from: f64, to: f64| {
        (0..=24).map(move |i| {
            let (s, c) = libm::sincos(from + (to - from) * f64::from(i) / 24.0);
            [r * c, r * s]
        })
    };
    arc(end, TAU / 2.0 - end)
        .chain(arc(TAU / 2.0 + end, TAU - end))
        .collect()
}

/// Ø24 to X 18, then Ø16 to X 40.
fn round_part(dense: f64) -> Known {
    let steps = [
        To::Line(12.0, 0.0),
        To::Line(12.0, 18.0),
        To::Line(8.0, 18.0),
        To::Line(8.0, 40.0),
        To::Line(0.0, 40.0),
    ];
    lying(&turned_body([0.0; 2], 0.0, &steps, dense))
}

fn part(name: &str, dense: f64) -> Known {
    match name {
        "round" => round_part(dense),
        // A thin round neck, and a length of Ø24 with two flats.
        "flats" => shaft_of(&[(&square(5.0), 6.0), (&flats(12.0, 6.0), 24.0)], dense),
        "square" => shaft_of(&[(&square(8.0), 30.0)], dense),
        // An arm that stands off to one side of a square bar.
        "arm" => {
            let arm = [[-4.0, -3.0], [18.0, -3.0], [18.0, 3.0], [-4.0, 3.0]];
            shaft_of(
                &[(&square(5.0), 12.0), (&arm, 6.0), (&square(5.0), 12.0)],
                dense,
            )
        }
        // A bar that is off the axis to one side, beside an arm that stands
        // off to the other.
        "crank" => {
            let bar = [[-20.0, -7.0], [4.0, -7.0], [4.0, 7.0], [-20.0, 7.0]];
            let arm = [[-9.0, -7.0], [24.0, -7.0], [24.0, 7.0], [-9.0, 7.0]];
            shaft_of(&[(&bar, 14.0), (&arm, 5.0)], dense)
        }
        _ => unreachable!(),
    }
}

const FREE: RotaryAxisInfo = RotaryAxisInfo {
    continuous: true,
    unwind: false,
    reversed: false,
    limits_deg: None,
};

/// A part in its stock, 2 mm larger all round.
struct Job<'a> {
    k: &'a Known,
    kind: &'a str,
    tool: Tool,
    groups: String,
    axis: RotaryAxisInfo,
    /// What earlier toolpaths left, and those toolpaths.
    stock: Option<(&'a LayeredStock, &'a [ToolpathResult])>,
}

impl<'a> Job<'a> {
    fn new(k: &'a Known, groups: &str) -> Job<'a> {
        Job {
            k,
            kind: "rotary_rough",
            tool: made(FLAT_6),
            groups: format!("[passes]\nmachining_tolerance = 0.02\n{groups}"),
            axis: FREE,
            stock: None,
        }
    }

    fn far(&self) -> f64 {
        (self.k.points.iter())
            .map(|p| libm::hypot(p[1], p[2]))
            .fold(0.0, f64::max)
    }

    fn stock_r(&self) -> f64 {
        self.far() + 2.0
    }

    fn stock_x(&self) -> (f64, f64) {
        let (lo, hi) = self.k.bounds();
        (lo[0] - 4.0, hi[0] + 4.0)
    }

    fn try_run(&self) -> Result<Generated, Vec<String>> {
        let (lo, hi) = self.k.bounds();
        let r = self.stock_r();
        let input = StrategyInput {
            toolpath: &tp(self.kind, "t", &self.groups),
            geometry: &self.k.geometry,
            tool: &self.tool,
            material: Some("MDF"),
            setup_kind: SetupKind::Rotary,
            env: HeightEnv {
                setup_clearance: r + 8.0,
                stock_top: r,
                stock_bottom: 0.0,
                model_top: self.far(),
                model_bottom: 4.0,
                selection: None,
                picked: Default::default(),
            },
            stock: None,
            to_work: Affine::identity(),
            machine: None,
            post: None,
            in_process: self.stock.map(|s| s.0),
            flat_of: None,
            inlay: None,
            rotary: Some(RotaryInfo {
                stock_radius: r,
                stock_x: self.stock_x(),
                model_x: (lo[0], hi[0]),
                machine_axis: Some(self.axis),
            }),
            monitor: None,
        };
        calculate(&input).map_err(|e| e.diagnostics().into_iter().map(|d| d.code).collect())
    }

    fn run(&self) -> Generated {
        self.try_run().unwrap_or_else(|e| panic!("{e:?}"))
    }
}

/// A cut: X, radius, first angle in [0, 360) and length in degrees, each in
/// millionths, whichever way it is cut. A whole turn starts at 0.
type Cut = [i64; 4];

fn cut_of(s: &Segment) -> Cut {
    let (a, b) = (s.start().unwrap(), s.end().unwrap());
    let (p, q) = (a.a.unwrap(), b.a.unwrap());
    assert_eq!((a.xyz.x(), a.xyz.z()), (b.xyz.x(), b.xyz.z()));
    let round = |v: f64| (v * 1e6).round() as i64;
    let span = round((q - p).abs());
    let first = round(p.min(q)).rem_euclid(360_000_000);
    let first = if span == 360_000_000 { 0 } else { first };
    [round(a.xyz.x()), round(a.xyz.z()), first, span]
}

fn is(s: &Segment, m: Motion) -> bool {
    s.motion().is_some_and(|i| i.motion == m)
}

/// The cuts in the order they are made.
fn cuts(r: &Generated) -> Vec<Cut> {
    (r.result.segments().filter(|s| is(s, Motion::Cut)))
        .map(cut_of)
        .collect()
}

/// The number of `cuts`, their length in degrees, and a number that changes
/// with any of them.
fn digest(cuts: &[Cut]) -> (usize, i64, u64) {
    let mut c = cuts.to_vec();
    c.sort_unstable();
    let hash = c.iter().flatten().fold(0xcbf2_9ce4_8422_2325_u64, |h, v| {
        (h ^ *v as u64).wrapping_mul(0x0000_0100_0000_01b3)
    });
    (
        c.len(),
        c.iter().map(|c| c[3]).sum::<i64>() / 1_000_000,
        hash,
    )
}

/// The moves between the cuts of a toolpath.
#[derive(Copy, Clone, Debug, Default)]
struct Links {
    /// How many there are.
    n: usize,
    /// Length of the rapids, mm.
    rapid: f64,
    /// Length at the plunge feed, mm.
    plunge: f64,
    /// How far A turns, in turns.
    turns: f64,
}

fn links(r: &Generated) -> Links {
    let mut out = Links::default();
    for p in r
        .result
        .passes()
        .iter()
        .filter(|p| p.kind == PassKind::Link)
    {
        out.n += 1;
        for s in &p.segments {
            let (Some(a), Some(b)) = (s.start(), s.end()) else {
                continue;
            };
            out.turns += (b.a.unwrap() - a.a.unwrap()).abs() / 360.0;
            match s.motion().unwrap().feed {
                FeedRef::Rapid => out.rapid += s.length(),
                _ => out.plunge += s.length(),
            }
        }
    }
    out
}

/// What the brute force finds along the whole toolpath, by itself: the tool
/// and its holder are put at places at most 0.15 mm apart on every move
/// between cuts, X and A together, and compared with the points of the part,
/// and with the points of the stock, `step` mm apart, that no move before
/// took away. The deepest of each kind.
fn faults(job: &Job, r: &Generated, step: f64) -> Vec<String> {
    let cutter = Shape::of(&job.tool);
    // The parts that do not cut, as wide flat tools: may never meet anything.
    let above: Vec<(Shape, f64)> = fluut_cam::collision::parts(&job.tool)
        .iter()
        .filter(|p| p.radius > job.tool.radius())
        .map(|p| {
            let d = 2.0 * p.radius;
            let t = made(&format!("shape = \"flat\"\ndiameter = {d}"));
            (Shape::of(&t), p.bottom)
        })
        .collect();
    let part = Around::new(&job.k.points);
    let mut stock = Around::stock(job.stock_x(), job.stock_r(), step);
    for seg in job
        .stock
        .iter()
        .flat_map(|s| s.1)
        .flat_map(|t| t.segments())
    {
        let (a, b) = (seg.start().unwrap(), seg.end().unwrap());
        let (a0, a1) = (a.a.unwrap(), b.a.unwrap());
        let n = (a1 - a0).abs().ceil() as usize;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let p = a.xyz.lerp(b.xyz, t);
            stock.take(&cutter, [p.x(), p.y(), p.z()], a0 + (a1 - a0) * t);
        }
    }
    let mut worst: std::collections::BTreeMap<String, (f64, String)> = Default::default();
    let mut met = |what: String, hit: Option<(f64, [f64; 3])>, at: [f64; 4]| {
        let Some((deep, on)) = hit else { return };
        let w = worst.entry(what).or_default();
        if deep > w.0 {
            *w = (deep, format!("{deep:.4} deep at {at:.3?}, on {on:.3?}"));
        }
    };
    let allowed = 0.022;
    let of_pass: fn(&Pass) -> Vec<(PassKind, &Segment)> =
        |p| (p.segments.iter()).map(|s| (p.kind, s)).collect();
    for (kind, seg) in r.result.passes().iter().flat_map(of_pass) {
        let (Some(a), Some(b), Some(m)) = (seg.start(), seg.end(), seg.motion()) else {
            continue;
        };
        let (a0, a1) = (a.a.unwrap(), b.a.unwrap());
        let far = a.xyz.z().max(b.xyz.z());
        let way = a
            .xyz
            .distance(b.xyz)
            .max((a1 - a0).abs().to_radians() * far);
        // A step to the next ring at the feed is part of the cutting.
        let link = kind == PassKind::Link && m.motion == Motion::Link;
        let rapid = m.feed == FeedRef::Rapid || link;
        let n = (way / if rapid { 0.15 } else { CUT_STEP }).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let (p, turn) = (a.xyz.lerp(b.xyz, t), a0 + (a1 - a0) * t);
            let (tip, at) = ([p.x(), p.y(), p.z()], [p.x(), turn, p.z(), 0.0]);
            let what = format!("{:?}", m.motion);
            let hit = part.deepest(&cutter, tip, turn, allowed);
            met(format!("part, {what}"), hit, at);
            for (shape, bottom) in &above {
                let up = [tip[0], tip[1], tip[2] + bottom];
                let hit = part.deepest(shape, up, turn, allowed);
                met(format!("holder on the part, {what}"), hit, at);
                let hit = stock.deepest(shape, up, turn, allowed);
                met(format!("holder on the stock, {what}"), hit, at);
            }
            if rapid {
                // The points are far apart: any touch counts, but for what
                // the steps of the cuts leave at their sides.
                met(
                    format!("stock, {what}"),
                    stock.deepest(&cutter, tip, turn, CUT_STEP * CUT_STEP / (8.0 * cutter.r)),
                    at,
                );
            } else {
                stock.take(&cutter, tip, turn);
            }
        }
    }
    worst
        .into_iter()
        .map(|(k, v)| format!("{k}: {}", v.1))
        .collect()
}

/// How far apart [`faults`] looks along a cut, mm.
const CUT_STEP: f64 = 0.4;

const DIRECTIONS: [&str; 3] = ["zigzag", "climb", "conventional"];

/// The toolpaths of the version before #217: the cuts ([`digest`]), the
/// length of the rapids in mm, and the turns of A between the cuts.
struct Before {
    part: &'static str,
    cuts: (usize, i64, u64),
    /// By [`DIRECTIONS`].
    rapid: [f64; 3],
    turns: [f64; 3],
}

const BEFORE: [Before; 4] = [
    Before {
        part: "round",
        cuts: (36, 12960, 2_557_675_305_979_342_445),
        rapid: [521.3, 4588.0, 4588.0],
        turns: [0.0, 35.0, 35.0],
    },
    Before {
        part: "flats",
        cuts: (74, 9394, 9_910_922_855_574_579_739),
        rapid: [4313.2, 6161.0, 6203.0],
        turns: [27.68, 43.68, 43.87],
    },
    Before {
        part: "square",
        cuts: (70, 7129, 3_499_618_263_938_526_531),
        rapid: [3166.6, 4367.1, 5007.8],
        turns: [20.27, 31.05, 36.56],
    },
    Before {
        part: "arm",
        cuts: (148, 34358, 6_170_658_859_419_803_645),
        rapid: [5891.4, 19741.8, 20118.7],
        turns: [18.51, 107.93, 110.27],
    },
];

/// The cuts are the same ones, the layers still go from the outside in, and
/// the way between the cuts is shorter.
#[test]
fn the_same_cuts_with_shorter_ways_between_them() {
    for b in &BEFORE {
        let k = part(b.part, 2.0);
        for (i, dir) in DIRECTIONS.iter().enumerate() {
            let name = format!("{}, {dir}", b.part);
            let r = Job::new(&k, &format!("direction = \"{dir}\"\n")).run();
            assert_eq!(codes(&r), Vec::<String>::new(), "{name}");
            let c = cuts(&r);
            assert_eq!(digest(&c), b.cuts, "{name}");
            assert!(c.windows(2).all(|w| w[1][1] <= w[0][1]), "{name}");
            let l = links(&r);
            eprintln!("{name}: {l:?}, before {} mm, {}", b.rapid[i], b.turns[i]);
            let (rapid, turns) = MOST[i];
            // Nothing gets worse where the old way was short already.
            let short = b.turns[i] == 0.0;
            let rapid = if short { 1.0 } else { rapid };
            assert!(l.rapid <= rapid * b.rapid[i], "{name}: {l:?}");
            assert!(l.turns <= turns * b.turns[i], "{name}: {l:?}");
            // Every cut goes the way it was asked for.
            let sense = [0.0, 1.0, -1.0][i];
            for s in r.result.segments().filter(|s| is(s, Motion::Cut)) {
                let turn = s.end().unwrap().a.unwrap() - s.start().unwrap().a.unwrap();
                assert!(turn * sense >= 0.0, "{name}: {s:?}");
            }
        }
    }
}

/// The most of the rapids and of the turns of [`BEFORE`] that may be left,
/// by [`DIRECTIONS`].
const MOST: [(f64, f64); 3] = [(0.5, 0.2), (0.35, 0.25), (0.35, 0.25)];

/// A axes with limits, and one that must go back after a toolpath: A stays
/// within them, and the cuts are the same.
#[test]
fn a_stays_within_what_the_axis_can_do() {
    let limited = |lo: f64, hi: f64| RotaryAxisInfo {
        continuous: false,
        limits_deg: Some((lo, hi)),
        ..FREE
    };
    let cable = RotaryAxisInfo {
        unwind: true,
        ..FREE
    };
    for b in &BEFORE {
        let k = part(b.part, 2.0);
        for dir in DIRECTIONS {
            for (axis, lo, hi) in [
                (limited(-360.0, 360.0), -360.0, 360.0),
                (limited(0.0, 720.0), 0.0, 720.0),
                (cable, -360.0, 360.0),
            ] {
                let mut job = Job::new(&k, &format!("direction = \"{dir}\"\n"));
                job.axis = axis;
                let r = job.run();
                assert_eq!(digest(&cuts(&r)), b.cuts, "{}, {dir}, {axis:?}", b.part);
                let out = (r.result.segments().filter_map(|s| s.end()?.a))
                    .filter(|a| *a < lo || *a > hi)
                    .count();
                assert_eq!(out, 0, "{}, {dir}, {axis:?}", b.part);
            }
        }
        // A whole turn does not fit.
        let mut job = Job::new(&k, "");
        job.axis = limited(-100.0, 100.0);
        assert_eq!(job.try_run().unwrap_err(), ["param.rotary.limits"]);
    }
}

/// The brute force on all parts: nothing is met, anywhere on the way.
#[test]
fn no_move_between_the_cuts_meets_the_part_or_the_stock() {
    let mut of = Vec::new();
    for b in &BEFORE {
        of.extend([(b.part, "zigzag", ""), (b.part, "climb", "")]);
    }
    of.push((
        "flats",
        "zigzag",
        "[linking]\nramp = { kind = \"helix\", angle_deg = 10 }\n",
    ));
    of.push(("arm", "conventional", "[linking]\nretract = \"full\"\n"));
    for (name, dir) in [("flats", "climb"), ("arm", "zigzag")] {
        of.push((
            name,
            dir,
            "[linking]\nretract = \"stay_down\"\nsafety_distance = 0.1\n",
        ));
    }
    let bad: Vec<String> = of
        .par_iter()
        .flat_map_iter(|(name, dir, more)| {
            let t = std::time::Instant::now();
            let k = part(name, 0.5);
            let job = Job::new(&k, &format!("direction = \"{dir}\"\n{more}"));
            let bad = faults(&job, &job.run(), 1.1);
            eprintln!("{name}, {dir}, {more}: {:?}", t.elapsed());
            bad.into_iter()
                .map(move |b| format!("{name}, {dir}, {more}: {b}"))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The same for a holder that is close: just above the stock at the lowest
/// layer, and lower than that, where the cuts beside what is higher are left out.
/// Moves go lower than the retract radius there too.
#[test]
fn a_close_holder_stays_clear_on_the_way() {
    let holder = |length: f64| {
        made(&format!(
            "shape = \"flat\"\ndiameter = 6\nflute_length = {length}\n\
             overall_length = {length}\nholder = {{ diameter = 24, length = 30 }}"
        ))
    };
    let all = [
        ("flats", 10.5, "zigzag"),
        ("flats", 7.0, "climb"),
        ("square", 5.5, "climb"),
        ("square", 4.0, "zigzag"),
        ("arm", 17.0, "zigzag"),
        // Beside the arm the holder is 0.25 mm too low at the lowest layer:
        // the cuts stop where the arm comes by, and leave 2 mm there. The
        // moves back over it are high enough for the holder.
        ("arm", 13.0, "climb"),
        ("arm", 13.0, "conventional"),
        ("arm", 12.6, "zigzag"),
    ];
    let bad: Vec<String> = all
        .par_iter()
        .flat_map_iter(|&(name, length, dir)| {
            let k = part(name, 0.5);
            let mut job = Job::new(&k, &format!("direction = \"{dir}\"\n"));
            job.tool = holder(length);
            let r = job.run();
            let cut = codes(&r).contains(&"cam.collision.trimmed".to_owned());
            let low = low_links(&r, job.stock_r() + 5.0);
            eprintln!(
                "{name}, {length}: trimmed {cut}, {low} low links, {:?}",
                links(&r)
            );
            assert!(low > 0, "{name}, {length}");
            let bad = faults(&job, &r, 1.1);
            bad.into_iter()
                .map(move |b| format!("{name}, {length}, {dir}: {b}"))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// How many moves between cuts go across below the radius `r`.
fn low_links(res: &Generated, r: f64) -> usize {
    let across = |s: &Segment| {
        let (Some(a), Some(b)) = (s.start(), s.end()) else {
            return false;
        };
        (a.xyz.x() != b.xyz.x() || a.a != b.a) && a.xyz.z().max(b.xyz.z()) < r - 1e-6
    };
    (res.result.passes().iter())
        .filter(|p| p.kind == PassKind::Link && p.segments.iter().any(across))
        .count()
}

/// The tool rapids down to the safety distance above what is left, not to
/// the same radius everywhere: on the round part, where each layer is 2 mm
/// below the last, no plunge is longer than a layer and the safety distance,
/// but for those beside a wall that the tool touches: the shoulder at X 18,
/// and the stock beyond both ends.
#[test]
fn the_plunge_starts_just_above_what_is_left() {
    let k = part("round", 2.0);
    for policy in ["full", "minimum", "stay_down"] {
        for safety in [0.5, 2.0] {
            let more = format!("[linking]\nretract = \"{policy}\"\nsafety_distance = {safety}\n");
            let job = Job::new(&k, &more);
            let r = job.run();
            let plunges: Vec<f64> = (r.result.segments())
                .filter(|s| is(s, Motion::Plunge))
                .filter(|s| {
                    let x = s.end().unwrap().xyz.x();
                    (0.1..14.9).contains(&x) || (21.2..39.9).contains(&x)
                })
                .map(|s| s.start().unwrap().xyz.z() - s.end().unwrap().xyz.z())
                .collect();
            assert!(!plunges.is_empty());
            let most = plunges.iter().copied().fold(0.0, f64::max);
            let least = plunges.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(most <= 2.0 + safety + 0.05, "{policy} {safety}: {most}");
            assert!(least >= safety - 1e-9, "{policy} {safety}: {least}");
        }
    }
}

/// `full` goes to the clearance radius between the cuts, as before.
#[test]
fn full_lifts_to_the_clearance_radius() {
    let k = part("square", 2.0);
    let job = Job::new(&k, "[linking]\nretract = \"full\"\n");
    let r = job.run();
    assert_eq!(low_links(&r, job.stock_r() + 8.0), 0);
    // `minimum` never goes above the retract radius, 5 mm over the stock.
    let r = Job::new(&k, "").run();
    let top = (r
        .result
        .passes()
        .iter()
        .filter(|p| p.kind == PassKind::Link))
    .skip(1)
    .flat_map(|p| &p.segments)
    .map(|s| s.end().unwrap().xyz.z())
    .fold(0.0, f64::max);
    assert!(top <= job.stock_r() + 5.0 + 1e-9, "{top}");
    assert!(low_links(&r, job.stock_r() + 5.0) > 30);
}

/// A ring round the axis at radius `r` and `x`.
fn ring(r: f64, x: f64) -> ToolpathResult {
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let at = |a: f64| AxisPos {
        xyz: Point3::new(x, 0.0, r),
        a: Some(a),
        b: None,
    };
    let turn = Segment::Rotary {
        a: at(0.0),
        b: at(360.0),
        radius: r,
        m,
    };
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, vec![turn])]).unwrap()
}

/// `stay_down` stays at the layer over what an earlier toolpath cleared, and
/// lifts over what it did not.
#[test]
fn stay_down_stays_at_the_layer_where_the_way_is_clear() {
    let k = part("round", 0.5);
    // Two grooves down to the part, from X 21.3 to 40, with a rib between.
    let xs = [24.3, 25.5, 26.7, 34.0, 35.5, 37.0, 38.5, 40.0, 41.0];
    let before = xs.map(|x| ring(8.0, x));
    let tool = made(FLAT_6);
    let mut layers = LayeredStock::cylindrical(14.0, -4.0, 44.0);
    for b in &before {
        layers.carve(b, &Profile::of(&tool));
    }
    let run = |policy: &str| {
        let mut job = Job::new(
            &k,
            &format!(
                "[geometry]\nrest_from = \"previous\"\nx_start = {{ ref = \"model_left\", offset = 24 }}\n\
                 [heights]\nbottom = {{ ref = \"model_bottom\", offset = 4 }}\n\
                 [linking]\nretract = \"{policy}\"\n"
            ),
        );
        job.stock = Some((&layers, &before));
        let r = job.run();
        let bad = faults(&job, &r, 0.8);
        assert!(bad.is_empty(), "{policy}: {}", bad.join("\n"));
        r
    };
    let stays = |r: &Generated| {
        (r.result.passes().iter())
            .filter(|p| p.kind == PassKind::Link)
            .filter(|p| p.segments.iter().any(|s| is(s, Motion::Link)))
            .count()
    };
    let (down, least) = (run("stay_down"), run("minimum"));
    eprintln!("{:?} {:?} {:?}", stays(&down), links(&down), links(&least));
    assert_eq!(digest(&cuts(&down)), digest(&cuts(&least)));
    assert_eq!(stays(&least), 0);
    assert!(stays(&down) > 0);
    assert!(links(&down).rapid < links(&least).rapid);
}

/// The finishing types take the same moves between their cuts: along X with a
/// lift at every line, round A with one way down. The spiral has no way
/// between cuts.
#[test]
fn finishing_moves_are_clear_too() {
    let mut of = Vec::new();
    for name in ["flats", "square", "arm"] {
        for policy in ["minimum", "stay_down"] {
            of.push((name, "rotary_along_x", "stepover_deg = 15", "climb", policy));
        }
        of.push((
            name,
            "rotary_around_a",
            "stepover_x = 3",
            "zigzag",
            "minimum",
        ));
    }
    let bad: Vec<String> = of
        .par_iter()
        .flat_map_iter(|&(name, kind, step, dir, policy)| {
            let k = part(name, 0.5);
            let mut job = Job::new(
                &k,
                &format!("{step}\ndirection = \"{dir}\"\n[linking]\nretract = \"{policy}\"\n"),
            );
            job.kind = kind;
            let r = job.run();
            let bad = faults(&job, &r, 1.1);
            eprintln!("{name}, {kind}, {policy}: {:?}", links(&r));
            bad.into_iter()
                .map(move |b| format!("{name}, {kind}, {policy}: {b}"))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Where the holder does not get past the arm, cuts are left out, and the
/// moves over them were planned as if they had been made: they have to go
/// over what is left there. Here that is up to 4 mm, and the holder alone
/// would let the tool pass 0.5 mm over the layer that was not cut.
#[test]
fn a_move_goes_over_the_cuts_that_were_left_out() {
    let k = part("crank", 0.5);
    // The holder is a little too low at a layer in one of these.
    let all = [
        (12.0, "climb"),
        (12.3, "climb"),
        (12.6, "climb"),
        (12.3, "zigzag"),
    ];
    let bad: Vec<String> = all
        .par_iter()
        .flat_map_iter(|&(length, dir)| {
            let groups = format!(
                "radial_step_down = 4\nstepover_x = 1.5\ndirection = \"{dir}\"\n\
                 [linking]\nsafety_distance = 0.5\n"
            );
            let mut job = Job::new(&k, &groups);
            job.tool = made(&format!(
                "shape = \"flat\"\ndiameter = 3\nflute_length = {length}\n\
                 overall_length = {length}\nholder = {{ diameter = 16, length = 30 }}"
            ));
            let r = job.run();
            assert!(codes(&r).contains(&"cam.collision.trimmed".to_owned()));
            let bad = faults(&job, &r, 0.7);
            bad.into_iter()
                .map(move |b| format!("{length}, {dir}: {b}"))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
