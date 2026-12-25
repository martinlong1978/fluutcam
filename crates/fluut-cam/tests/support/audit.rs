// SPDX-License-Identifier: MIT OR Apache-2.0

//! A separate measure of whole toolpaths, for any part (#166).
//!
//! A part is known by points that are on it by construction. A tool at a
//! place is a convex shape without a top, so how deep a point is in it is a
//! distance to a few planes and one rounded edge. The deepest point in the
//! tool along the whole path is then a lower bound of the deepest cut: a
//! fault that this measure finds is real, whatever the program thinks. It
//! uses nothing of the program but the path itself: no drops, no regions, no
//! sections, no stock and no linking code.
//!
//! The stock is a set of upright columns, each a point in XY with the height
//! that is left on it. Each move takes from a column what the tool reaches
//! on its way, so what a rapid move goes through is known at each column.

#![allow(dead_code)]

use fluut_cam::Generated;
use fluut_geom::Point3;
use fluut_model::tools::{Tool, ToolShape};
use fluut_path::{FeedRef, Motion, Pass, PassKind, Segment};

/// The cutting part of a tool, without a top.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub r: f64,
    /// Corner radius; the radius for a ball.
    pub corner: f64,
    /// Tip radius, sine and cosine of the half angle.
    pub cone: Option<(f64, f64, f64)>,
    /// How far the shape goes below the tip that the path is of.
    pub low: f64,
}

impl Shape {
    pub fn of(t: &Tool) -> Shape {
        let r = 0.5 * t.diameter;
        let cone = |half: f64, tip: f64| {
            let (s, c) = libm::sincos(half.to_radians());
            Some((0.5 * tip, s, c))
        };
        let (corner, cone) = match t.shape {
            ToolShape::Ball => (r, None),
            ToolShape::Bull => (t.corner_radius.unwrap(), None),
            ToolShape::V | ToolShape::Taper => (
                0.0,
                cone(t.half_angle_deg.unwrap(), t.tip_diameter.unwrap_or(0.0)),
            ),
            ToolShape::Drill => (0.0, cone(0.5 * t.point_angle_deg.unwrap_or(118.0), 0.0)),
            _ => (0.0, None),
        };
        Shape {
            r,
            corner,
            cone,
            low: 0.0,
        }
    }

    /// The tool that must stay clear of the part when `side` is to be left
    /// on walls and `down` on floors, by a type that goes by levels.
    pub fn by_levels(self, side: f64, down: f64) -> Shape {
        Shape {
            r: self.r + side,
            corner: if self.corner > 0.0 {
                (self.corner + side).max(0.0)
            } else {
                0.0
            },
            low: down,
            ..self
        }
    }

    /// The tool grown by `s` in every direction: what must stay clear when a
    /// 3-D finishing type leaves that much.
    pub fn grown(self, s: f64) -> Shape {
        Shape {
            r: self.r + s,
            corner: self.corner + s,
            low: s,
            ..self
        }
    }

    /// How deep a point is in the tool, `rho` from its axis and `up` above
    /// its tip: the distance to the tool's surface, below 0 outside. It
    /// grows with `up` and falls with `rho`.
    pub fn depth(&self, rho: f64, up: f64) -> f64 {
        let up = up + self.low;
        if let Some((tip, s, c)) = self.cone {
            return (self.r - rho).min(up).min(up * s - (rho - tip) * c);
        }
        let (k, core) = (self.corner, self.r - self.corner);
        if up >= k {
            if rho <= core {
                up.min(self.r - rho)
            } else {
                self.r - rho
            }
        } else if rho <= core {
            up
        } else {
            k - libm::hypot(rho - core, k - up)
        }
    }
}

const CELL: f64 = 1.0;

/// Points in square cells of 1 mm, the highest first.
#[derive(Clone, Debug)]
pub struct Cloud {
    lo: [f64; 2],
    n: [usize; 2],
    cells: Vec<Vec<[f64; 3]>>,
}

impl Cloud {
    pub fn new(points: &[[f64; 3]]) -> Cloud {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in points {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let n = [0, 1].map(|i| ((hi[i] - lo[i]) / CELL) as usize + 1);
        let mut cells = vec![Vec::new(); n[0] * n[1]];
        for p in points {
            let [i, j] = [0, 1].map(|i| (((p[i] - lo[i]) / CELL) as usize).min(n[i] - 1));
            cells[j * n[0] + i].push(*p);
        }
        for c in &mut cells {
            c.sort_by(|a: &[f64; 3], b| b[2].total_cmp(&a[2]));
        }
        Cloud { lo, n, cells }
    }

    /// Calls `f` with the cells within `r` of `(x, y)` and how far each is.
    fn near(&self, x: f64, y: f64, r: f64, mut f: impl FnMut(usize, f64)) {
        let at = [x, y];
        let mut span = [(0usize, 0usize); 2];
        for i in 0..2 {
            let a = (at[i] - r - self.lo[i]) / CELL;
            let b = (at[i] + r - self.lo[i]) / CELL;
            if b < 0.0 || a >= self.n[i] as f64 {
                return;
            }
            span[i] = (a.max(0.0) as usize, (b as usize).min(self.n[i] - 1));
        }
        for j in span[1].0..=span[1].1 {
            for i in span[0].0..=span[0].1 {
                let off = |k: usize, c: usize| {
                    let a = self.lo[k] + c as f64 * CELL;
                    (a - at[k]).max(at[k] - a - CELL).max(0.0)
                };
                let d = libm::hypot(off(0, i), off(1, j));
                if d <= r {
                    f(j * self.n[0] + i, d);
                }
            }
        }
    }

    /// The point deepest in the tool `s` with its tip at `p`, where it is
    /// deeper than `than`.
    pub fn deepest(&self, s: &Shape, p: Point3, than: f64) -> Option<(f64, [f64; 3])> {
        let mut best = (than, None);
        self.near(p.x(), p.y(), s.r - than.min(0.0), |c, d| {
            for q in &self.cells[c] {
                if s.depth(d, q[2] - p.z()) <= best.0 {
                    break;
                }
                let rho = libm::hypot(q[0] - p.x(), q[1] - p.y());
                let deep = s.depth(rho, q[2] - p.z());
                if deep > best.0 {
                    best = (deep, Some(*q));
                }
            }
        });
        best.1.map(|q| (best.0, q))
    }

    /// The highest point within a cylinder of radius `r` about `(x, y)`.
    pub fn top(&self, x: f64, y: f64, r: f64) -> Option<f64> {
        let mut top = None::<f64>;
        self.near(x, y, r, |c, _| {
            for q in &self.cells[c] {
                if top.is_some_and(|t| q[2] <= t) {
                    break;
                }
                if libm::hypot(q[0] - x, q[1] - y) <= r {
                    top = Some(q[2]);
                }
            }
        });
        top
    }
}

/// What is left of a block of stock, on columns `step` apart.
#[derive(Clone, Debug)]
pub struct Columns {
    lo: [f64; 2],
    n: [usize; 2],
    step: f64,
    pub top: Vec<f64>,
}

impl Columns {
    pub fn block(min: [f64; 3], max: [f64; 3], step: f64) -> Columns {
        // Off the round numbers, so that no column is on a wall or a line.
        let lo = [min[0] + 0.0137, min[1] + 0.0171];
        let n = [0, 1].map(|i| ((max[i] - lo[i]) / step) as usize + 1);
        Columns {
            lo,
            n,
            step,
            top: vec![max[2]; n[0] * n[1]],
        }
    }

    pub fn at(&self, k: usize) -> [f64; 2] {
        [
            self.lo[0] + (k % self.n[0]) as f64 * self.step,
            self.lo[1] + (k / self.n[0]) as f64 * self.step,
        ]
    }

    /// The column at `p`, or `None` beside the block.
    pub fn nearest(&self, p: [f64; 2]) -> Option<usize> {
        let mut at = [0; 2];
        for i in 0..2 {
            let k = ((p[i] - self.lo[i]) / self.step).round();
            if k < 0.0 || k >= self.n[i] as f64 {
                return None;
            }
            at[i] = k as usize;
        }
        Some(at[1] * self.n[0] + at[0])
    }

    pub fn near(&self, a: Point3, b: Point3, r: f64, mut f: impl FnMut(usize)) {
        let mut span = [(0usize, 0usize); 2];
        for (i, (p, q)) in [(a.x(), b.x()), (a.y(), b.y())].into_iter().enumerate() {
            let lo = ((p.min(q) - r - self.lo[i]) / self.step).ceil();
            let hi = ((p.max(q) + r - self.lo[i]) / self.step).floor();
            if hi < 0.0 || lo >= self.n[i] as f64 {
                return;
            }
            span[i] = (lo.max(0.0) as usize, (hi as usize).min(self.n[i] - 1));
        }
        for j in span[1].0..=span[1].1 {
            for i in span[0].0..=span[0].1 {
                f(j * self.n[0] + i);
            }
        }
    }

    /// How deep the tool goes into the stock on its way from `a` to `b`, and
    /// at which column; the move then takes it away.
    pub fn sweep(&mut self, s: &Shape, a: Point3, b: Point3) -> (f64, [f64; 2]) {
        let mut worst = (f64::NEG_INFINITY, [0.0; 2]);
        let d = b - a;
        let flat = d.x() * d.x() + d.y() * d.y();
        let mut hit = Vec::new();
        self.near(a, b, s.r, |k| hit.push(k));
        for k in hit {
            let c = self.at(k);
            let top = self.top[k];
            if top <= a.z().min(b.z()) {
                continue;
            }
            // Where the axis passes nearest, and the ends.
            let t = if flat > 0.0 {
                (((c[0] - a.x()) * d.x() + (c[1] - a.y()) * d.y()) / flat).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut left = top;
            for t in [0.0, t, 1.0] {
                let p = a.lerp(b, t);
                let rho = libm::hypot(c[0] - p.x(), c[1] - p.y());
                let deep = s.depth(rho, top - p.z());
                if deep > worst.0 {
                    worst = (deep, c);
                }
                if rho < s.r {
                    left = left.min(p.z() + under(s, rho));
                }
            }
            self.top[k] = left;
        }
        worst
    }
}

/// The height of the tool's lower side above its tip, `rho` from the axis.
fn under(s: &Shape, rho: f64) -> f64 {
    if let Some((tip, sin, cos)) = s.cone {
        return ((rho - tip) * cos / sin).max(0.0);
    }
    let e = (rho - (s.r - s.corner)).max(0.0);
    s.corner - (s.corner * s.corner - e * e).max(0.0).sqrt()
}

/// The worst of one kind of move.
#[derive(Clone, Copy, Debug)]
pub struct Worst {
    pub deep: f64,
    pub motion: Motion,
    /// The tip of the tool.
    pub tip: [f64; 3],
    /// The point of the part, or the column of the stock.
    pub at: [f64; 3],
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// A warning of a cut into the part that is not there.
    pub false_alarm: bool,
    /// The deepest cut into the part, for each kind of move that goes in.
    pub part: Vec<Worst>,
    /// The deepest that a rapid move goes into what is left of the stock.
    pub rapid: Option<Worst>,
    /// The deepest that a link in the feed goes into it.
    pub link: Option<Worst>,
}

impl Report {
    pub fn deepest(&self) -> Option<Worst> {
        (self.part.iter().copied()).max_by(|a, b| a.deep.total_cmp(&b.deep))
    }
}

/// The longest step along a move, mm.
const STEP: f64 = 0.1;

/// Follows the whole path of `res`. A place where the part is more than
/// `allowed` in the tool `grown` counts as a cut into the part. `stock` is
/// what the tool `s` meets, and is cut as the path goes on.
pub fn follow(
    res: &Generated,
    s: &Shape,
    grown: &Shape,
    part: &Cloud,
    allowed: f64,
    mut stock: Option<&mut Columns>,
) -> Report {
    let mut out = Report::default();
    let mut look = |p: Point3, m: Motion| {
        let i = out.part.iter().position(|w| w.motion == m);
        let than = i.map_or(allowed, |i| out.part[i].deep);
        // What is to be left is no matter to a tool that does not cut.
        let away = matches!(m, Motion::Rapid | Motion::Retract);
        let tool = if away { s } else { grown };
        if let Some((deep, at)) = part.deepest(tool, p, than) {
            let w = Worst {
                deep,
                motion: m,
                tip: [p.x(), p.y(), p.z()],
                at,
            };
            match i {
                Some(i) => out.part[i] = w,
                None => out.part.push(w),
            }
        }
    };
    let mut rapid = None::<Worst>;
    let mut link = None::<Worst>;
    for seg in res.result.segments() {
        // A cycle goes straight down and up again.
        if let Segment::Cycle { at, cycle, .. } = seg {
            let p = at.xyz;
            let low = Point3::new(p.x(), p.y(), cycle.depth_z);
            look(low, Motion::Plunge);
            if let Some(c) = stock.as_deref_mut() {
                c.sweep(s, p, low);
            }
            continue;
        }
        let Some(info) = seg.motion() else { continue };
        for l in fluut_path::linearize(seg, 1e-3) {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            let n = (a.distance(b) / STEP).ceil().max(1.0) as usize;
            // Straight up or down, and level over nothing, is quick to see.
            for k in 0..=n {
                look(a.lerp(b, k as f64 / n as f64), info.motion);
            }
            let Some(c) = stock.as_deref_mut() else {
                continue;
            };
            let parts = if a.z() == b.z() { 1 } else { n };
            for k in 0..parts {
                let at = |k: usize| a.lerp(b, k as f64 / parts as f64);
                let (deep, col) = c.sweep(s, at(k), at(k + 1));
                let w = Worst {
                    deep,
                    motion: info.motion,
                    tip: [at(k + 1).x(), at(k + 1).y(), at(k + 1).z()],
                    at: [col[0], col[1], f64::NAN],
                };
                let slot = if info.feed == FeedRef::Rapid {
                    &mut rapid
                } else if info.motion == Motion::Link {
                    &mut link
                } else {
                    continue;
                };
                if slot.is_none_or(|x| x.deep < deep) {
                    *slot = Some(w);
                }
            }
        }
    }
    out.rapid = rapid;
    out.link = link;
    out
}

/// How deep the stock is in front of the tool, for each kind of move in the
/// feed: the worst of each, in the order found. For a move across it is the
/// height of the material that the tool meets above its cutting edge there;
/// for one straight down, all that it goes down through. With it the largest
/// share of the tool's cross section that is under more than `most` of it.
pub fn loads(res: &Generated, s: &Shape, left: &mut Columns, most: f64) -> Vec<(Worst, f64)> {
    let mut out: Vec<(Worst, f64)> = Vec::new();
    // The material over the tool's edge with the tip at `p`.
    let over = |left: &Columns, p: Point3| {
        let mut worst = (f64::NEG_INFINITY, [0.0; 2]);
        let (mut under_more, mut all) = (0.0, 0.0);
        left.near(p, p, s.r, |k| {
            let c = left.at(k);
            let rho = libm::hypot(c[0] - p.x(), c[1] - p.y());
            // Beside a wall the tool only rubs.
            if rho < s.r - 0.05 {
                let high = left.top[k] - p.z() - under(s, rho);
                all += 1.0;
                under_more += f64::from(u8::from(high > most));
                if high > worst.0 {
                    worst = (high, c);
                }
            }
        });
        (worst, under_more / f64::max(all, 1.0))
    };
    for seg in res.result.segments() {
        let Some(info) = seg.motion() else { continue };
        for l in fluut_path::linearize(seg, 1e-3) {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            let upright = a.x() == b.x() && a.y() == b.y();
            let n = if upright {
                1
            } else {
                (a.distance(b) / STEP).ceil().max(1.0) as usize
            };
            for k in 0..n {
                let (p, q) = (
                    a.lerp(b, k as f64 / n as f64),
                    a.lerp(b, (k + 1) as f64 / n as f64),
                );
                if info.feed != FeedRef::Rapid && !(upright && b.z() >= a.z()) {
                    let ((deep, c), share) = over(left, q);
                    let motion = if upright { Motion::Plunge } else { info.motion };
                    let w = Worst {
                        deep,
                        motion,
                        tip: [q.x(), q.y(), q.z()],
                        at: [c[0], c[1], f64::NAN],
                    };
                    match out.iter_mut().find(|o| o.0.motion == motion) {
                        Some(o) => {
                            if o.0.deep < deep {
                                o.0 = w;
                            }
                            o.1 = o.1.max(share);
                        }
                        None => out.push((w, share)),
                    }
                }
                left.sweep(s, p, q);
            }
        }
    }
    out
}

/// How much of the rim of the tool is in the stock on each move at cutting
/// feed or ramp feed that goes across: the angle in degrees, the tip, and
/// how far the tool went for it. It is measured on `left`, which the moves
/// then take away: 180 is a slot of the full width.
pub fn engaged(res: &Generated, s: &Shape, left: &mut Columns) -> Vec<(f64, [f64; 3], f64)> {
    const RIM: usize = 180;
    let mut out = Vec::new();
    for seg in res.result.segments() {
        let Some(info) = seg.motion() else { continue };
        for l in fluut_path::linearize(seg, 1e-3) {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            let n = (a.distance(b) / STEP).ceil().max(1.0) as usize;
            let across = (a.z() - b.z()).abs() < 1e-9;
            for k in 0..n {
                let (p, q) = (
                    a.lerp(b, k as f64 / n as f64),
                    a.lerp(b, (k + 1) as f64 / n as f64),
                );
                if across && info.feed != FeedRef::Rapid {
                    let hit = (0..RIM)
                        .filter(|i| {
                            let (y, x) =
                                libm::sincos((*i as f64).to_radians() * 360.0 / RIM as f64);
                            let at = [q.x() + s.r * x, q.y() + s.r * y];
                            left.nearest(at).is_some_and(|t| left.top[t] > q.z() + 0.05)
                        })
                        .count();
                    let deg = hit as f64 * 360.0 / RIM as f64;
                    out.push((deg, [q.x(), q.y(), q.z()], p.distance(q)));
                }
                left.sweep(s, p, q);
            }
        }
    }
    out
}

/// Points round a rotary axis along X, in slices of 0.5 mm along it, the
/// farthest from the axis first.
#[derive(Clone, Debug)]
pub struct Around {
    x0: f64,
    /// x, distance from the axis, y and z.
    slices: Vec<Vec<[f64; 4]>>,
}

const SLICE: f64 = 0.5;

impl Around {
    pub fn new(points: &[[f64; 3]]) -> Around {
        let x0 = points.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let mut slices = Vec::new();
        for p in points {
            let i = ((p[0] - x0) / SLICE) as usize;
            if slices.len() <= i {
                slices.resize(i + 1, Vec::new());
            }
            slices[i].push([p[0], libm::hypot(p[1], p[2]), p[1], p[2]]);
        }
        for s in &mut slices {
            s.sort_by(|a: &[f64; 4], b| b[1].total_cmp(&a[1]));
        }
        Around { x0, slices }
    }

    /// The points of a block of stock, a cylinder of radius `r`.
    pub fn stock(x: (f64, f64), r: f64, step: f64) -> Around {
        let mut points = Vec::new();
        let n = (r / step) as i64;
        let mut at = x.0 + 0.013;
        while at < x.1 {
            for j in -n..=n {
                for k in -n..=n {
                    let (y, z) = (j as f64 * step + 0.0071, k as f64 * step + 0.0053);
                    if libm::hypot(y, z) < r {
                        points.push([at, y, z]);
                    }
                }
            }
            at += step;
        }
        Around::new(&points)
    }

    fn near(&self, x: f64, r: f64) -> std::ops::Range<usize> {
        let at = |x: f64| ((x - self.x0) / SLICE).max(0.0) as usize;
        let hi = if x + r < self.x0 { 0 } else { at(x + r) + 1 };
        at(x - r).min(self.slices.len())..hi.min(self.slices.len())
    }

    /// The point deepest in the tool with its tip at `p`, the part turned by
    /// `a` degrees about X, where it is deeper than `than`. The point as it
    /// is on the part.
    pub fn deepest(&self, s: &Shape, p: [f64; 3], a: f64, than: f64) -> Option<(f64, [f64; 3])> {
        let (sin, cos) = libm::sincos(a.to_radians());
        let mut best = (than, None);
        for i in self.near(p[0], s.r) {
            for &[x, far, y, z] in &self.slices[i] {
                // The highest that the point gets, on the tool's axis.
                if s.depth(0.0, far - p[2]) <= best.0 {
                    break;
                }
                // Turned by +a about X.
                let (ty, tz) = (y * cos - z * sin, y * sin + z * cos);
                let deep = s.depth(libm::hypot(x - p[0], ty - p[1]), tz - p[2]);
                if deep > best.0 {
                    best = (deep, Some([x, y, z]));
                }
            }
        }
        best.1.map(|q| (best.0, q))
    }

    /// Takes away the points in the tool.
    pub fn take(&mut self, s: &Shape, p: [f64; 3], a: f64) {
        let (sin, cos) = libm::sincos(a.to_radians());
        for i in self.near(p[0], s.r) {
            let v = &mut self.slices[i];
            let n = v.partition_point(|q| q[1] > p[2]);
            let mut k = 0;
            v.retain(|&[x, _, y, z]| {
                k += 1;
                k > n || {
                    let (ty, tz) = (y * cos - z * sin, y * sin + z * cos);
                    s.depth(libm::hypot(x - p[0], ty - p[1]), tz - p[2]) <= 0.0
                }
            });
        }
    }
}

/// [`follow`] for a rotary Setup: the part turns about X by the A of the
/// path, which goes evenly along each move with X, Y and Z.
pub fn follow_turned(
    res: &Generated,
    s: &Shape,
    grown: &Shape,
    part: &Around,
    allowed: f64,
    mut stock: Option<&mut Around>,
) -> Report {
    let mut out = Report::default();
    let of_pass: fn(&Pass) -> Vec<(PassKind, &Segment)> =
        |p| (p.segments.iter()).map(|s| (p.kind, s)).collect();
    for (kind, seg) in res.result.passes().iter().flat_map(of_pass) {
        let Some(info) = seg.motion() else { continue };
        let ends = [seg.start().unwrap(), seg.end().unwrap()];
        let [(p, a), (q, b)] = ends.map(|e| (e.xyz, e.a.unwrap_or(0.0)));
        let turn = (b - a).abs().to_radians() * p.z().max(q.z());
        // A way between cuts at the feed goes over what is left, and the
        // stock may have been no larger than the part.
        let away = matches!(info.motion, Motion::Rapid | Motion::Retract)
            || (kind == PassKind::Link && info.motion == Motion::Link);
        let way = p.distance(q).max(turn);
        // Small tools need small steps to see a sharp edge at its deepest.
        let n = (way / (0.05 * s.r).clamp(0.02, STEP)).ceil().max(1.0) as usize;
        let mut gone = f64::INFINITY;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let (at, a) = (p.lerp(q, t), a + (b - a) * t);
            let at = [at.x(), at.y(), at.z()];
            let i = out.part.iter().position(|w| w.motion == info.motion);
            let than = i.map_or(allowed, |i| out.part[i].deep);
            let tool = if away { s } else { grown };
            if let Some((deep, on)) = part.deepest(tool, at, a, than) {
                let w = Worst {
                    deep,
                    motion: info.motion,
                    tip: [at[0], a, at[2]],
                    at: on,
                };
                match i {
                    Some(i) => out.part[i] = w,
                    None => out.part.push(w),
                }
            }
            let Some(left) = stock.as_deref_mut() else {
                continue;
            };
            if info.feed == FeedRef::Rapid {
                let than = out.rapid.map_or(0.0, |w| w.deep);
                if let Some((deep, on)) = left.deepest(s, at, a, than) {
                    out.rapid = Some(Worst {
                        deep,
                        motion: info.motion,
                        tip: [at[0], a, at[2]],
                        at: on,
                    });
                }
            }
            gone += way / n as f64;
            if gone > 0.25 * s.r || k == n {
                left.take(s, at, a);
                gone = 0.0;
            }
        }
    }
    out
}
