// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cutting parts out of a sheet (`contour_2d` with `side = "auto"`, D19
//! §4.4), on random layouts of parts, holes and islands.
//!
//! What is asked of the finished path is measured with the geometry of this
//! file alone: rectangles and circles with their own distances, never the
//! regions, offsets or nesting of the strategy.
//!
//! (a) no curve is cut after the work on a curve that holds it has begun,
//! (b) no tool goes into a part by more than the tolerance,
//! (c) every curve is cut to its depth all the way round, but for tabs and
//!     skin.
//!
//! `SHEET_PROFILE_CASES` sets the number of layouts (default 80).

mod support;

use fluut_cam::cutter::synth::Lcg;
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_cam::{Generated, StrategyInput, calculate};
use fluut_geom::{Affine, Curve3, Frame, Interval, Point3, UnitVec3, Vec3};
use fluut_model::project::SetupKind;
use fluut_path::{Motion, Segment};
use std::collections::BTreeMap;
use support::cam::{Stock, codes, tool, tp};

const TOL: f64 = 0.01;
/// Sheet thickness.
const T: f64 = 9.0;

#[derive(Copy, Clone, Debug)]
enum Shape {
    /// Centre and half sizes.
    Rect([f64; 2], [f64; 2]),
    Circle([f64; 2], f64),
}

impl Shape {
    /// Distance from the outline; less than 0 inside.
    fn sdf(&self, p: [f64; 2]) -> f64 {
        match *self {
            Shape::Circle(c, r) => libm::hypot(p[0] - c[0], p[1] - c[1]) - r,
            Shape::Rect(c, h) => {
                let x = (p[0] - c[0]).abs() - h[0];
                let y = (p[1] - c[1]).abs() - h[1];
                libm::hypot(x.max(0.0), y.max(0.0)) + x.max(y).min(0.0)
            }
        }
    }

    /// Points about `step` apart on the outline.
    fn outline(&self, step: f64) -> Vec<[f64; 2]> {
        match *self {
            Shape::Circle(c, r) => {
                let n = (std::f64::consts::TAU * r / step).ceil() as usize;
                (0..n)
                    .map(|i| {
                        let (s, co) = libm::sincos(std::f64::consts::TAU * i as f64 / n as f64);
                        [c[0] + r * co, c[1] + r * s]
                    })
                    .collect()
            }
            Shape::Rect(..) => {
                let v = self.corners();
                let mut out = Vec::new();
                for i in 0..4 {
                    let (a, b) = (v[i], v[(i + 1) % 4]);
                    let n = (libm::hypot(b[0] - a[0], b[1] - a[1]) / step).ceil() as usize;
                    out.extend((0..n).map(|k| {
                        let t = k as f64 / n as f64;
                        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
                    }));
                }
                out
            }
        }
    }

    fn corners(&self) -> Vec<[f64; 2]> {
        match *self {
            Shape::Circle(..) => Vec::new(),
            Shape::Rect(c, h) => vec![
                [c[0] - h[0], c[1] - h[1]],
                [c[0] + h[0], c[1] - h[1]],
                [c[0] + h[0], c[1] + h[1]],
                [c[0] - h[0], c[1] + h[1]],
            ],
        }
    }

    fn curves(&self) -> Vec<fluut_topo::WireCurve> {
        match *self {
            Shape::Circle(c, r) => {
                let f = Frame::new(
                    Point3::new(c[0], c[1], 0.0),
                    Vec3::new(0.0, 0.0, 1.0),
                    Vec3::new(1.0, 0.0, 0.0),
                )
                .unwrap();
                vec![fluut_topo::WireCurve {
                    curve: Curve3::circle(f, r).unwrap(),
                    range: Interval {
                        lo: 0.0,
                        hi: std::f64::consts::TAU,
                    },
                }]
            }
            Shape::Rect(..) => {
                let v = self.corners();
                (0..4)
                    .map(|i| {
                        let a = Point3::new(v[i][0], v[i][1], 0.0);
                        let b = Point3::new(v[(i + 1) % 4][0], v[(i + 1) % 4][1], 0.0);
                        fluut_topo::WireCurve {
                            curve: Curve3::line(a, UnitVec3::new(b - a).unwrap()),
                            range: Interval {
                                lo: 0.0,
                                hi: a.distance(b),
                            },
                        }
                    })
                    .collect()
            }
        }
    }
}

/// A curve of the layout and the one that holds it directly.
#[derive(Copy, Clone, Debug)]
struct Curve {
    shape: Shape,
    holder: Option<usize>,
    depth: usize,
}

struct Rng(Lcg);

impl Rng {
    fn in_(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.0.uniform()
    }
    fn n(&mut self, n: usize) -> usize {
        (self.0.uniform() * n as f64) as usize % n
    }
    fn chance(&mut self, p: f64) -> bool {
        self.0.uniform() < p
    }
}

/// A rectangle or a circle of about `half` about `c`, whose outline is
/// nowhere farther from `c` than `half` in X or Y.
fn shape(g: &mut Rng, c: [f64; 2], half: f64, round: bool) -> Shape {
    if round {
        Shape::Circle(c, half)
    } else {
        Shape::Rect(c, [half, half * g.in_(0.85, 1.0)])
    }
}

/// Parts in cells 100 mm square. No two curves are closer than 9 mm, so a
/// 6 mm tool with a last pass fits between any two, and each cut is beside
/// one curve only.
fn layout(g: &mut Rng) -> Vec<Curve> {
    let mut out: Vec<Curve> = Vec::new();
    let cells = 1 + g.n(4);
    for k in 0..cells {
        let c = [60.0 + 100.0 * (k % 2) as f64, 60.0 + 100.0 * (k / 2) as f64];
        let add = |shape, holder: Option<usize>, out: &mut Vec<Curve>| {
            let depth = holder.map_or(0, |h: usize| out[h].depth + 1);
            out.push(Curve {
                shape,
                holder,
                depth,
            });
            out.len() - 1
        };
        match g.n(3) {
            // A plain part.
            0 => {
                let (half, round) = (g.in_(20.0, 40.0), g.chance(0.4));
                add(shape(g, c, half, round), None, &mut out);
            }
            // A part with one or two holes side by side.
            1 => {
                let half = g.in_(36.0, 40.0);
                let o = add(Shape::Rect(c, [half, half]), None, &mut out);
                for side in [-1.0, 1.0] {
                    if side > 0.0 && g.chance(0.4) {
                        continue;
                    }
                    let (h, round) = (g.in_(7.0, 11.0), g.chance(0.5));
                    let at = [c[0] + side * 15.0, c[1] + g.in_(-8.0, 8.0)];
                    add(shape(g, at, h, round), Some(o), &mut out);
                }
            }
            // An island with a hole inside a hole.
            _ => {
                let round = g.chance(0.3);
                let o = add(shape(g, c, 40.0, false), None, &mut out);
                let h = add(Shape::Circle(c, 27.0), Some(o), &mut out);
                let i = add(shape(g, c, 13.0, round), Some(h), &mut out);
                let small = g.in_(7.0, 8.0);
                add(Shape::Circle(c, small), Some(i), &mut out);
            }
        }
    }
    out
}

#[derive(Debug)]
struct Case {
    curves: Vec<Curve>,
    /// Pick order.
    order: Vec<usize>,
    tool: &'static str,
    tabs: bool,
    skin: f64,
    cut_off: bool,
    last: f64,
    finishing: usize,
    by_area: bool,
    through: f64,
    passes: String,
    linking: String,
}

const TAB_W: f64 = 5.0;
const TAB_H: f64 = 2.0;

fn case(seed: u64) -> Case {
    let mut g = Rng(Lcg(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 7));
    for _ in 0..4 {
        g.0.uniform();
    }
    let curves = layout(&mut g);
    let mut order: Vec<usize> = (0..curves.len()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, g.n(i + 1));
    }
    let tool = if g.chance(0.5) { "f6" } else { "f3" };
    let tabs = g.chance(0.4);
    let skin = if !tabs && g.chance(0.5) {
        g.in_(0.2, 0.8)
    } else {
        0.0
    };
    let held = tabs || skin > 0.0;
    let cut_off = skin > 0.0 && g.chance(0.4);
    // A pass after the part is cut through needs something that holds it.
    let last = if held && g.chance(0.5) {
        g.in_(0.2, 0.8)
    } else {
        0.0
    };
    let finishing = usize::from(held && !cut_off && g.chance(0.25));
    let by_area = g.chance(0.5);
    let through = [0.0, 0.3, 1.0][g.n(3)];
    let mut passes = format!("side = \"auto\"\nstep_down = {}\n", [3.0, 4.0, 9.5][g.n(3)]);
    if tabs {
        let mode = if g.chance(0.5) {
            format!("mode = \"count\", count = {}", 2 + g.n(3))
        } else {
            "mode = \"distance\", distance = 45".into()
        };
        passes += &format!("tabs = {{ {mode}, width = {TAB_W}, height = {TAB_H} }}\n");
    }
    if skin > 0.0 {
        passes += &format!("skin = {skin}\nskin_cut_off = {cut_off}\n");
    }
    if last > 0.0 {
        passes += &format!("last_pass_allowance = {last}\n");
        if g.chance(0.5) {
            passes += "last_pass_direction = \"conventional\"\n";
        }
    }
    if finishing > 0 {
        passes += "finishing_pass_count = 1\nfinishing_stepover = 0.3\n";
    }
    if g.chance(0.3) {
        passes += "direction = \"conventional\"\n";
    }
    if g.chance(0.4) {
        let c = curves[g.n(curves.len())].shape.outline(1.0);
        let p = c[g.n(c.len())];
        passes += &format!("start_points = [[{}, {}, 0]]\n", p[0], p[1]);
    }
    let mut linking = String::new();
    if by_area {
        linking += "order = \"by_area\"\n";
    }
    if g.chance(0.3) {
        linking += "lead_in = { kind = \"arc\", radius = 9, length = 3 }\n";
    }
    if g.chance(0.3) {
        linking += "ramp = { kind = \"profile\", angle_deg = 4 }\n";
    }
    Case {
        curves,
        order,
        tool,
        tabs,
        skin,
        cut_off,
        last,
        finishing,
        by_area,
        through,
        passes,
        linking,
    }
}

fn calculate_case(c: &Case) -> Result<Generated, Vec<String>> {
    run(
        c.curves.iter().map(|k| k.shape.curves()).collect(),
        &c.order,
        c.tool,
        c.through,
        &c.passes,
        &c.linking,
    )
}

/// A contour on the picked curves of a sheet, one body for each.
fn run(
    curves: Vec<Vec<fluut_topo::WireCurve>>,
    order: &[usize],
    name: &str,
    through: f64,
    passes: &str,
    linking: &str,
) -> Result<Generated, Vec<String>> {
    let geometry = SetupGeometry {
        bodies: curves
            .into_iter()
            .enumerate()
            .map(|(i, curves)| SetupBody {
                id: format!("b-{i}"),
                geom: BodyGeom::Wire(fluut_topo::WireBody {
                    name: format!("c{i}"),
                    tol_model: 1e-6,
                    curves,
                    ..Default::default()
                }),
            })
            .collect(),
    };
    let sel: Vec<String> = order
        .iter()
        .map(|i| format!("{{ body = \"b-{i}\" }}"))
        .collect();
    let t = tp(
        "contour_2d",
        name,
        &format!(
            "[geometry]\ndrive_curves = [{}]\n[heights]\n\
             bottom = {{ ref = \"stock_bottom\", offset = {} }}\n[passes]\n{}[linking]\n{}",
            sel.join(", "),
            -through,
            passes,
            linking
        ),
    );
    let tool = tool(name);
    let stock = Stock::new([0.0, 0.0, -T], [220.0, 220.0, 0.0]);
    let input = StrategyInput {
        toolpath: &t,
        geometry: &geometry,
        tool: &tool,
        material: Some("MDF"),
        setup_kind: SetupKind::Sheet,
        env: stock.env(),
        stock: Some(stock.aabb()),
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: None,
        monitor: None,
    };
    calculate(&input).map_err(|e| {
        e.diagnostics()
            .into_iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect()
    })
}

/// A point of the path: place, motion and the number of its move.
#[derive(Copy, Clone)]
struct At {
    p: [f64; 3],
    m: Motion,
    n: usize,
}

/// Points at most `step` apart along every move that goes below the top of
/// the sheet.
fn walk(r: &Generated, step: f64) -> Vec<At> {
    let mut out = Vec::new();
    for (n, s) in r.result.segments().enumerate() {
        let Some(info) = s.motion() else { continue };
        let m = info.motion;
        let (Some(a), Some(b)) = (s.start(), s.end()) else {
            continue;
        };
        let (a, b) = (a.xyz, b.xyz);
        if a.z().min(b.z()) >= -1e-9 {
            continue;
        }
        let mut push = |p: Point3| {
            if p.z() < -1e-9 {
                out.push(At {
                    p: [p.x(), p.y(), p.z()],
                    m,
                    n,
                });
            }
        };
        match *s {
            Segment::Arc {
                centre,
                normal,
                sweep,
                ..
            }
            | Segment::Helix {
                centre,
                normal,
                sweep,
                ..
            } => {
                let n = normal.get();
                let from = a - centre;
                let r0 = from - n * from.dot(n);
                let (h0, h1) = (from.dot(n), (b - centre).dot(n));
                let w = n.cross(r0);
                let k = ((r0.length() * sweep.abs()) / step).ceil().max(1.0) as usize;
                for i in 0..=k {
                    let (si, co) = libm::sincos(sweep * i as f64 / k as f64);
                    let h = h0 + (h1 - h0) * i as f64 / k as f64;
                    push(centre + n * h + r0 * co + w * si);
                }
            }
            Segment::Line { .. } => {
                let k = (a.distance(b) / step).ceil().max(1.0) as usize;
                for i in 0..=k {
                    push(a.lerp(b, i as f64 / k as f64));
                }
            }
            _ => panic!("a move this test cannot measure: {s:?}"),
        }
    }
    out
}

/// How far `p` is from the part whose outline is `o`: the material inside it
/// and outside the curves it holds. 0 or less inside.
fn from_part(c: &Case, o: usize, p: [f64; 2]) -> f64 {
    c.curves
        .iter()
        .filter(|k| k.holder == Some(o))
        .map(|k| -k.shape.sdf(p))
        .fold(c.curves[o].shape.sdf(p), f64::max)
}

/// What is wrong with the finished path of `c`.
fn faults(c: &Case, r: &Generated) -> Vec<String> {
    let mut out = Vec::new();
    let radius = tool(c.tool).radius();
    let step = 0.2;
    let pts = walk(r, step);
    // The depth that the path reaches.
    let bottom = if c.skin > 0.0 && !c.cut_off {
        -T + c.skin
    } else {
        -T - c.through
    };
    if let Some(low) = pts.iter().map(|a| a.p[2]).reduce(f64::min)
        && low < bottom - 1e-6
    {
        out.push(format!("(c) goes to Z {low}, below {bottom}"));
    }
    // (b) No tool in a part.
    let parts: Vec<usize> = (0..c.curves.len())
        .filter(|&i| c.curves[i].depth.is_multiple_of(2))
        .collect();
    let mut worst: (f64, usize, Option<At>) = (0.0, 0, None);
    for a in &pts {
        for &o in &parts {
            let into = radius - from_part(c, o, [a.p[0], a.p[1]]);
            if into > worst.0 {
                worst = (into, o, Some(*a));
            }
        }
    }
    if worst.0 > TOL {
        let a = worst.2.unwrap();
        out.push(format!(
            "(b) {:.3} mm into part {} at {:?} ({:?})",
            worst.0, worst.1, a.p, a.m
        ));
    }
    // Which curve each cut is beside.
    let reach = radius + c.last + 0.3 * c.finishing as f64 + TOL;
    let mut first = vec![usize::MAX; c.curves.len()];
    let mut last = vec![0; c.curves.len()];
    for a in pts
        .iter()
        .filter(|a| matches!(a.m, Motion::Cut | Motion::Ramp))
    {
        let p = [a.p[0], a.p[1]];
        for (i, k) in c.curves.iter().enumerate() {
            if k.shape.sdf(p).abs() <= reach {
                first[i] = first[i].min(a.n);
                last[i] = last[i].max(a.n);
            }
        }
    }
    // (a) The inner ones first.
    for (i, k) in c.curves.iter().enumerate() {
        let mut h = k.holder;
        while let Some(o) = h {
            if last[i] >= first[o] {
                out.push(format!(
                    "(a) curve {i} is cut at move {} after its holder {o} is begun at move {}",
                    last[i], first[o]
                ));
            }
            h = c.curves[o].holder;
        }
    }
    // (c) Every curve all the way round.
    // By squares as wide as the tool reaches.
    let cell = radius + TOL + step;
    let key = |x: f64, y: f64| ((x / cell).floor() as i64, (y / cell).floor() as i64);
    let mut deep: BTreeMap<(i64, i64), Vec<[f64; 2]>> = BTreeMap::new();
    for a in pts.iter().filter(|a| a.p[2] <= bottom + 1e-6) {
        deep.entry(key(a.p[0], a.p[1]))
            .or_default()
            .push([a.p[0], a.p[1]]);
    }
    // The lowest the tool comes by each square.
    let mut near: BTreeMap<(i64, i64), Vec<[f64; 3]>> = BTreeMap::new();
    for a in &pts {
        near.entry(key(a.p[0], a.p[1])).or_default().push(a.p);
    }
    let lowest = |q: &[f64; 2]| {
        let (i, j) = key(q[0], q[1]);
        (i - 1..=i + 1)
            .flat_map(|i| (j - 1..=j + 1).map(move |j| (i, j)))
            .filter_map(|c| near.get(&c))
            .flatten()
            // Only what touches the wall: no more than the radius away.
            .filter(|a| libm::hypot(a[0] - q[0], a[1] - q[1]) <= radius + TOL)
            .map(|a| a[2])
            .fold(f64::INFINITY, f64::min)
    };
    let reached = |q: &[f64; 2]| {
        let (i, j) = key(q[0], q[1]);
        (i - 1..=i + 1).any(|i| {
            (j - 1..=j + 1).any(|j| {
                deep.get(&(i, j)).is_some_and(|v| {
                    v.iter()
                        .any(|a| libm::hypot(a[0] - q[0], a[1] - q[1]) <= cell)
                })
            })
        })
    };
    let ds = 0.25;
    for (i, k) in c.curves.iter().enumerate() {
        let line = k.shape.outline(ds);
        let n = line.len();
        let hole = k.depth % 2 == 1;
        let corners = k.shape.corners();
        let missed: Vec<bool> = line
            .iter()
            .map(|q| {
                // A round tool cannot reach into the corner of a hole.
                if hole
                    && corners
                        .iter()
                        .any(|v| libm::hypot(q[0] - v[0], q[1] - v[1]) <= radius + 0.05)
                {
                    return false;
                }
                !reached(q)
            })
            .collect();
        // The stretches not cut.
        let mut runs = Vec::new();
        for s in 0..n {
            if missed[s] && !missed[(s + n - 1) % n] {
                let len = (0..n).take_while(|d| missed[(s + d) % n]).count();
                runs.push((s, len));
            }
        }
        if missed.iter().all(|m| *m) {
            out.push(format!("(c) curve {i} is not cut at all"));
        } else if !c.tabs && !runs.is_empty() {
            let q = line[runs[0].0];
            out.push(format!(
                "(c) curve {i} is not cut through at {q:?}, without tabs"
            ));
        }
        if c.tabs {
            if runs.is_empty() {
                out.push(format!("(c) curve {i} has no tab left"));
            }
            for (s, len) in runs {
                // What is left in the tab: its height, above the underside.
                // In a hole, a run that ends in a corner that is left out
                // above may show only the slope of its tab.
                let cut_short = hole
                    && [(s + n - 1) % n, (s + len) % n].iter().any(|&e| {
                        corners.iter().any(|v| {
                            libm::hypot(line[e][0] - v[0], line[e][1] - v[1]) <= radius + 0.05
                        })
                    });
                let left = (0..len)
                    .map(|d| lowest(&line[(s + d) % n]))
                    .fold(f64::NEG_INFINITY, f64::max)
                    + T;
                if !cut_short && (left - TAB_H).abs() > 1e-6 {
                    out.push(format!("(tabs) curve {i}: a tab of {left} mm"));
                }
                // The tab, and the slopes up to it.
                let long = len as f64 * ds;
                // The tool stands off the wall, so at the wall the tab is
                // as long as the way of its centre over it: on a circle,
                // longer or shorter by the radii.
                let slopes = 2.0 * (TAB_H + c.through);
                let wall = match k.shape {
                    Shape::Circle(_, r) if hole => r / (r - radius - c.finishing as f64 * 0.3),
                    Shape::Circle(_, r) => r / (r + radius),
                    Shape::Rect(..) => 1.0,
                };
                if long > (TAB_W + 2.0 * radius + slopes) * wall + 1.0 {
                    out.push(format!("(c) curve {i} is left uncut over {long} mm"));
                }
                // Automatic tabs keep off corners.
                let mid = line[(s + len / 2) % n];
                let near = corners
                    .iter()
                    .map(|v| libm::hypot(mid[0] - v[0], mid[1] - v[1]))
                    .fold(f64::INFINITY, f64::min);
                // (The corners of a hole are left out above, so only an
                // outline shows where its tabs are.)
                if !hole && near < radius + 0.5 * TAB_W - 0.5 {
                    out.push(format!(
                        "(tabs) curve {i}: a tab {near:.2} mm from a corner"
                    ));
                }
            }
        }
    }
    // The part comes free exactly when nothing holds it.
    let loose = !c.tabs && (c.skin == 0.0 || c.cut_off);
    let said = codes(r).iter().any(|k| k == "cam.contour_2d.part_loose");
    if loose != said {
        out.push(format!("part_loose: loose {loose}, warned {said}"));
    }
    out
}

#[test]
fn random_layouts_are_cut_out_in_a_safe_order() {
    let cases: u64 = std::env::var("SHEET_PROFILE_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(80);
    let mut bad = Vec::new();
    let (mut tabbed, mut skinned, mut nested, mut lasts) = (0, 0, 0, 0);
    for seed in 0..cases {
        let c = case(seed);
        tabbed += usize::from(c.tabs);
        skinned += usize::from(c.skin > 0.0);
        nested += usize::from(c.curves.iter().any(|k| k.depth > 0));
        lasts += usize::from(c.last > 0.0);
        let found = match calculate_case(&c) {
            Ok(r) => faults(&c, &r),
            Err(e) => e,
        };
        if !found.is_empty() {
            let shown = found.iter().take(4).cloned().collect::<Vec<_>>();
            bad.push(format!(
                "seed {seed} ({} curves, {}, by_area {}): {shown:#?}\n{}[linking]\n{}",
                c.curves.len(),
                c.tool,
                c.by_area,
                c.passes,
                c.linking
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {cases} layouts:\n{}",
        bad.len(),
        bad.iter().take(5).cloned().collect::<Vec<_>>().join("\n")
    );
    // The layouts have in them what they are to test.
    if cases >= 40 {
        assert!(tabbed > 5 && skinned > 5 && nested > 10 && lasts > 3);
    }
}

/// The curves of `shapes` as picked, with `passes` and the default linking.
fn picked(shapes: &[Shape], tool: &str, passes: &str) -> Result<Generated, Vec<String>> {
    let order: Vec<usize> = (0..shapes.len()).collect();
    let curves = shapes.iter().map(Shape::curves).collect();
    run(curves, &order, tool, 0.0, passes, "")
}

fn said(r: &Result<Generated, Vec<String>>, code: &str) -> bool {
    match r {
        Ok(r) => codes(r).iter().any(|k| k == code),
        Err(e) => e.iter().any(|d| d.starts_with(&format!("{code}:"))),
    }
}

const PART: Shape = Shape::Rect([40.0, 40.0], [30.0, 20.0]);

#[test]
fn an_open_curve_has_no_side_by_itself() {
    let line = vec![PART.curves()[0].clone()];
    let auto = run(vec![line.clone()], &[0], "f6", 0.0, "side = \"auto\"\n", "");
    assert!(
        said(&auto, "param.contour_2d.side.closure"),
        "{:?}",
        auto.err()
    );
    assert!(run(vec![line], &[0], "f6", 0.0, "side = \"on\"\n", "").is_ok());
}

#[test]
fn parts_too_close_for_the_tool_are_an_error() {
    let two = [PART, Shape::Rect([104.0, 40.0], [30.0, 20.0])];
    let passes = "side = \"auto\"\n";
    assert!(said(&picked(&two, "f6", passes), "cam.contour_2d.part_cut"));
    assert!(picked(&two, "f3", passes).is_ok());
}

#[test]
fn a_loose_part_is_not_cut_again() {
    let last = "side = \"auto\"\nlast_pass_allowance = 0.5\n";
    let free = picked(&[PART], "f6", last);
    assert!(
        said(&free, "cam.contour_2d.last_pass_loose"),
        "{:?}",
        free.err()
    );
    let held = picked(
        &[PART],
        "f6",
        &format!("{last}tabs = {{ mode = \"count\" }}\n"),
    );
    assert!(held.is_ok(), "{:?}", held.err());
}

#[test]
fn tabs_and_a_skin_are_an_error() {
    let passes = "side = \"auto\"\nskin = 0.5\ntabs = { mode = \"count\" }\n";
    assert!(said(
        &picked(&[PART], "f6", passes),
        "param.contour_2d.tabs.skin"
    ));
}

#[test]
fn a_hole_that_is_cleared_whole_leaves_no_part() {
    let tabs = "side = \"inside\"\n";
    let loose = "cam.contour_2d.part_loose";
    let small = picked(&[Shape::Circle([40.0, 40.0], 5.0)], "f6", tabs);
    assert!(small.is_ok() && !said(&small, loose));
    let large = picked(&[Shape::Circle([40.0, 40.0], 10.0)], "f6", tabs);
    assert!(said(&large, loose));
}

#[test]
fn too_many_tabs_are_dropped_and_a_small_circle_is_all_bend() {
    let many = "side = \"auto\"\ntabs = { mode = \"count\", count = 40 }\n";
    assert!(said(
        &picked(&[PART], "f6", many),
        "cam.contour_2d.tabs.dropped"
    ));
    let few = "side = \"auto\"\ntabs = { mode = \"count\", count = 2 }\n";
    let circle = picked(&[Shape::Circle([40.0, 40.0], 2.5)], "f3", few);
    let round = picked(&[PART], "f6", few);
    assert!(!said(&round, "cam.contour_2d.tabs.corner"));
    assert!(
        said(&circle, "cam.contour_2d.tabs.corner"),
        "{:?}",
        circle.map(|r| codes(&r))
    );
}

#[test]
fn each_curve_starts_where_it_is_told() {
    let two = [PART, Shape::Rect([140.0, 40.0], [30.0, 20.0])];
    // The middle of the right side of the first, of the top of the second.
    let r = picked(
        &two,
        "f6",
        "side = \"on\"\nstart_points = [[70, 40, 0], [140, 60, 0]]\n",
    )
    .unwrap();
    // Where the lead-ins end.
    let starts: Vec<Point3> = r
        .result
        .segments()
        .filter(|s| s.motion().is_some_and(|i| i.motion == Motion::LeadIn))
        .filter_map(|s| s.end().map(|e| e.xyz))
        .collect();
    for want in [[70.0, 40.0], [140.0, 60.0]] {
        assert!(
            starts
                .iter()
                .any(|p| libm::hypot(p.x() - want[0], p.y() - want[1]) < 0.01),
            "no entry at {want:?}: {starts:?}"
        );
    }
}

#[test]
fn a_profile_ramp_goes_over_the_tabs() {
    let r = run(
        vec![PART.curves()],
        &[0],
        "f6",
        0.0,
        "side = \"auto\"\nstep_down = 3\ntabs = { mode = \"count\", height = 2 }\n",
        "lead_in = { kind = \"none\" }\nramp = { kind = \"profile\", angle_deg = 5 }\n",
    )
    .unwrap();
    assert!(!codes(&r).iter().any(|k| k == "cam.linking.ramp_fallback"));
    // A plunge ends no lower than the passes before it have cut: the level
    // itself is entered along the outline.
    let mut cut = 0.0_f64;
    for s in r.result.segments() {
        let (Some(info), Some(end)) = (s.motion(), s.end()) else {
            continue;
        };
        match info.motion {
            Motion::Plunge => assert!(end.xyz.z() >= cut - 1e-9, "into the material: {s:?}"),
            Motion::Cut => cut = cut.min(end.xyz.z()),
            _ => {}
        }
    }
    assert!((cut + T).abs() < 1e-9);
}

#[test]
fn a_tab_is_as_high_as_typed_above_the_underside() {
    let passes = "side = \"auto\"\ntabs = { mode = \"count\", height = 1 }\n";
    // Past the underside, to it, and short of it (the cut stops above).
    for through in [0.2, 1.0, 0.0, -1.0] {
        let r = run(vec![PART.curves()], &[0], "f6", through, passes, "").unwrap();
        let bottom = -T - through;
        let top = bottom.max(-T) + 1.0;
        let flat: Vec<f64> = r
            .result
            .segments()
            .filter(|s| s.motion().is_some_and(|i| i.motion == Motion::Cut))
            .filter_map(|s| Some((s.start()?.xyz.z(), s.end()?.xyz.z())))
            .filter(|(a, b)| (a - b).abs() < 1e-9 && *a > bottom + 1e-6 && *a <= top + 1e-6)
            .map(|(a, _)| a)
            .collect();
        assert!(
            !flat.is_empty() && flat.iter().all(|z| (z - top).abs() < 1e-6),
            "{through}: tabs at {flat:?}, not {top}"
        );
        assert!(!codes(&r).iter().any(|k| k == "cam.contour_2d.part_loose"));
    }
}
