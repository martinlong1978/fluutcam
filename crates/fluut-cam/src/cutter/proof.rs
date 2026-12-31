// SPDX-License-Identifier: MIT OR Apache-2.0

//! Proof that a face has no contact above a given tip height (D07 §4.5).
//!
//! The numeric face solver starts Newton from a few seeds. None of them
//! need reach the highest contact, and nothing in it can tell: a run that
//! does not converge is the normal case. Where every seed failed, the drop
//! took the next best contact of the whole part, however far below (#153).
//!
//! Here the face is covered with parameter cells. A cell is let go when one
//! of these holds, each a bound over the whole cell from the point and the
//! first derivatives at its middle and proven bounds of the second:
//!
//! - it is outside the tool's footprint;
//! - no point of it can hold the tool higher than the height to beat;
//! - no point of it can be a contact, because the tool would have to stand
//!   somewhere else: the highest point of a face is then on the rim of the
//!   cell or of the face, which the other cells and the edges have;
//! - it is outside the face's trim.
//!
//! Other cells are halved. Cells around a contact stay, so the solver runs
//! from them, which raises the height to beat, and then they go as well.
//! What is left when the work runs out is not dropped: its bound is the
//! answer, so that the tool stays too high rather than too low.

use super::drop::cell_bound;
use super::geom::{QueryFace, SUB_GRID, SubBox, second_derivative_bounds};
use super::profile::Cutter;
use super::solve::{Axis, Contact, ContactOn, Seen, SolveStats, refine, rim_of};
use fluut_geom::{Curve3, Interval, SurfDerivs, Surface, UvBox, Vec3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A contact no more than this higher than the best is not looked for (mm).
pub const TOL: f64 = 1e-7;

/// Cells smaller than this are not halved again (mm): the tool is beside
/// their points by less.
const SMALLEST: f64 = 1e-8;

/// Cells looked at before the bound is taken for the answer. Few drops need
/// a hundred; the most are for a tool exactly over the middle of a hollow
/// cone or bowl, which touches all round.
const MOST_CELLS: usize = 40_000;

/// Cells looked at before the boundary of the face is searched. A ball that
/// only just goes into a wall that is upright, or all but, rests on the top
/// of it, where the face is trimmed. If the edge there is out of reach by a
/// model gap, halving cells comes to that place, on a line across them, only
/// after thousands (#265).
const RIM_CELLS: usize = 64;

/// How the normal of a surface turns, where it is known in closed form.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Round {
    No,
    /// With `u` only, by this much of it (cylinder and cone).
    Line(f64),
    /// As the point moves on a sphere of this radius.
    Ball(f64),
    /// At most as `u` and `v` together (torus).
    Tube,
}

/// Bounds over a smooth piece of a surface.
#[derive(Copy, Clone, PartialEq, Debug)]
struct Bend {
    /// Of `|Suu|`, `|Suv|` and `|Svv|`.
    second: [f64; 3],
    /// Of `|Suuu|`, `|Suuv|`, `|Suvv|` and `|Svvv|`; infinite where not
    /// known.
    third: [f64; 4],
}

/// A smooth piece of a face to start from.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Start {
    pub uv: UvBox,
    bend: Bend,
    /// For a surface of revolution its axis: `Suu` and `Suv` are square to
    /// it.
    axis: Option<Vec3>,
    round: Round,
    /// Whether the surface has a crease along the side at `u.lo`, `u.hi`,
    /// `v.lo`, `v.hi`. A crease can hold a tool without being a contact of
    /// the surface on either side.
    crease: [bool; 4],
}

/// Largest `|C″|` and `|C‴|` of a profile curve over `r`, a smooth piece of
/// it.
fn curve_bend(c: &Curve3, r: Interval) -> [f64; 2] {
    // Twice the largest of samples: not proven, for the few kinds that have
    // no closed form.
    let sampled = || {
        let most = (0..=32)
            .map(|i| c.derivs(r.at(f64::from(i) / 32.0), 2)[2].length())
            .fold(0.0, f64::max);
        [2.0 * most, f64::INFINITY]
    };
    match c {
        Curve3::Line { .. } => [0.0; 2],
        Curve3::Circle { radius, .. } => [*radius; 2],
        Curve3::Ellipse { a, b, .. } => [a.max(*b); 2],
        Curve3::BSpline(b) => b.derivative_bounds(r.at(0.5)).unwrap_or_else(sampled),
        Curve3::Offset { .. } => sampled(),
    }
}

/// Bounds of the derivatives of `s` over the smooth piece `uv`.
fn bend(s: &Surface, uv: UvBox) -> Bend {
    let most_v = |f: &dyn Fn(f64) -> f64| {
        // `f` is a length with slope at most `|C′|`: samples and the slope.
        let n = 16;
        (0..=n)
            .map(|i| f(uv.v.at(f64::from(i) / f64::from(n))))
            .fold(0.0, f64::max)
    };
    let (second, third) = match s {
        Surface::Plane { .. } => ([0.0; 3], [0.0; 4]),
        Surface::Cylinder { r, .. } => ([*r, 0.0, 0.0], [*r, 0.0, 0.0, 0.0]),
        Surface::Cone { semi_angle, .. } => {
            let (uu, _) = second_derivative_bounds(s, uv).unwrap_or((0.0, 0.0));
            let t = libm::tan(*semi_angle).abs();
            ([uu, t, 0.0], [uu, t, 0.0, 0.0])
        }
        Surface::Sphere { r, .. } => ([*r; 3], [*r; 4]),
        Surface::Torus { major, minor, .. } => {
            let (far, r) = (major + minor, *minor);
            ([far, r, r], [far, r, r, r])
        }
        Surface::Extrusion { profile, .. } => {
            let [uu, uuu] = curve_bend(profile, uv.u);
            ([uu, 0.0, 0.0], [uuu, 0.0, 0.0, 0.0])
        }
        Surface::Revolution {
            profile,
            axis_origin,
            axis,
        } => {
            let [vv, vvv] = curve_bend(profile, uv.v);
            let step = uv.v.length() / 16.0;
            let speed = most_v(&|v| profile.derivs(v, 1)[1].length()) + 0.5 * step * vv;
            let a = axis.get();
            let from = most_v(&|v| {
                let w = profile.eval(v) - *axis_origin;
                (w - a * w.dot(a)).length()
            });
            let far = from + 0.5 * step * speed;
            ([far, speed, vv], [far, speed, vv, vvv])
        }
        Surface::BSpline(b) => b
            .derivative_bounds(uv)
            .unwrap_or_else(|| (grid(s, uv), [f64::INFINITY; 4])),
        Surface::Offset { .. } => (grid(s, uv), [f64::INFINITY; 4]),
    };
    Bend { second, third }
}

/// Twice the largest second derivatives of a grid of samples (not proven).
fn grid(s: &Surface, uv: UvBox) -> [f64; 3] {
    let mut m = [0.0f64; 3];
    for i in 0..=8 {
        for j in 0..=8 {
            let d = s.derivs(uv.u.at(f64::from(i) / 8.0), uv.v.at(f64::from(j) / 8.0));
            for (m, x) in m.iter_mut().zip([d.suu, d.suv, d.svv]) {
                *m = m.max(2.0 * x.length());
            }
        }
    }
    m
}

/// Whether the surface turns by a corner where `at(−e)` and `at(e)` meet.
fn creased(s: &Surface, at: impl Fn(f64, f64) -> (f64, f64)) -> bool {
    // The turn is a polynomial along the side for a polynomial surface of low
    // degree: zero at this many places, it is zero.
    (0..12).any(|i| {
        let x = (f64::from(i) + 0.5) / 12.0;
        let n = |e: f64| {
            let (u, v) = at(e, x);
            s.normal(u, v)
        };
        match (n(-1.0), n(1.0)) {
            (Some(a), Some(b)) => a.get().cross(b.get()).length() > 1e-6 || a.dot(b.get()) < 0.0,
            _ => false,
        }
    })
}

/// The smooth pieces of `s` over `uv`, a part of the box `whole` of the
/// face. `closes` says of `u` and of `v` whether the two ends of `whole` are one
/// line of the surface, which the face goes across.
pub fn starts(s: &Surface, uv: UvBox, whole: UvBox, closes: [bool; 2]) -> Vec<Start> {
    let axis = match s {
        Surface::Cylinder { frame, .. }
        | Surface::Cone { frame, .. }
        | Surface::Sphere { frame, .. }
        | Surface::Torus { frame, .. } => Some(frame.z.get()),
        Surface::Revolution { axis, .. } => Some(axis.get()),
        _ => None,
    };
    let round = match s {
        Surface::Cylinder { .. } => Round::Line(1.0),
        Surface::Cone { semi_angle, .. } => Round::Line(libm::cos(*semi_angle).abs()),
        Surface::Sphere { r, .. } => Round::Ball(*r),
        Surface::Torus { .. } => Round::Tube,
        _ => Round::No,
    };
    let (us, vs) = s.breaks(uv);
    let pieces = matches!(
        s,
        Surface::BSpline(_) | Surface::Extrusion { .. } | Surface::Revolution { .. }
    );
    let mut out = Vec::new();
    for u in us.windows(2) {
        for v in vs.windows(2) {
            let c = UvBox::new(
                Interval { lo: u[0], hi: u[1] },
                Interval { lo: v[0], hi: v[1] },
            );
            if c.u.length() <= 0.0 || c.v.length() <= 0.0 {
                continue;
            }
            let (eu, ev) = (1e-7 * c.u.length(), 1e-7 * c.v.length());
            let can = |at: f64, along_u: bool| match s {
                Surface::BSpline(b) => b.can_crease(at, along_u),
                _ => true,
            };
            let along_v =
                |edge: f64| can(edge, false) && creased(s, |e, x| (edge + e * eu, c.v.at(x)));
            let along_u =
                |edge: f64| can(edge, true) && creased(s, |e, x| (c.u.at(x), edge + e * ev));
            // Where the ends meet, across from one to the other.
            let across = |r: Interval, step: f64, e: f64| {
                if e < 0.0 {
                    r.hi + e * step
                } else {
                    r.lo + e * step
                }
            };
            let end_u = || creased(s, |e, x| (across(whole.u, eu, e), c.v.at(x)));
            let end_v = || creased(s, |e, x| (c.u.at(x), across(whole.v, ev, e)));
            let side_u = |at: f64, inside: bool| {
                pieces
                    && if inside {
                        along_v(at)
                    } else {
                        closes[0] && end_u()
                    }
            };
            let side_v = |at: f64, inside: bool| {
                pieces
                    && if inside {
                        along_u(at)
                    } else {
                        closes[1] && end_v()
                    }
            };
            let crease = [
                side_u(c.u.lo, c.u.lo > whole.u.lo + eu),
                side_u(c.u.hi, c.u.hi < whole.u.hi - eu),
                side_v(c.v.lo, c.v.lo > whole.v.lo + ev),
                side_v(c.v.hi, c.v.hi < whole.v.hi - ev),
            ];
            out.push(Start {
                uv: c,
                bend: bend(s, c),
                axis,
                round,
                crease,
            });
        }
    }
    out
}

/// A cell: its middle and half its sides in `u` and `v`.
#[derive(Copy, Clone, Debug)]
struct Cell {
    u: f64,
    v: f64,
    a: f64,
    b: f64,
    start: u32,
    /// Bounds over the start or over a cell this is part of, and the depth of
    /// that cell.
    bend: Bend,
    bent_at: u8,
    /// How often the solver was started in it or a cell it is part of.
    tried: u8,
    depth: u8,
}

/// What a cell that stays may hold.
struct Look {
    /// No point of the cell holds the tool higher.
    bound: f64,
    /// The tip height that touches a point of the cell under the tool, and
    /// the point: the middle, or one nearer the axis.
    sample: Option<(f64, f64, f64)>,
    /// How far the unit normal may turn from that at the middle.
    turn: f64,
    /// Lengths of the half sides.
    size: (f64, f64),
    /// Above 0 where the side in `u` loosens the bounds more.
    votes: f64,
}

/// A paraboloid about the tool axis that the tool lies above and touches
/// all round where it touches the part: `h(d) ≥ h₀ + μ/2 (d² − d₀²)`, as
/// `h` is convex in `d²`.
#[derive(Copy, Clone, Debug)]
pub struct Bowl {
    mu: f64,
    /// `h₀ − μ/2 d₀²`.
    h: f64,
}

impl Bowl {
    /// The one through contact `t`; for a contact on the rim of a flat tool
    /// it has the slope of the surface `s` it is on.
    pub fn at(t: &Contact, s: Option<&Surface>, ax: Axis, c: &Cutter) -> Option<Bowl> {
        let r = c.radius();
        let d = ax.lateral(t.point).min(r);
        let mu = if d < r * (1.0 - 1e-9) {
            c.dh_over_d(d)
        } else if c.corner() == 0.0
            && let ContactOn::Face { u, v, .. } = t.on
        {
            let n = s?.normal(u, v)?.get();
            let w = t.point - fluut_geom::Point3::new(ax.x, ax.y, t.point.z());
            (-n.dot(w) / (n.z() * d * d)).max(0.0)
        } else {
            return None;
        };
        let h = c.h(d) - 0.5 * mu * d * d;
        (mu.is_finite() && h.is_finite()).then_some(Bowl { mu, h })
    }

    /// The most that the tip height can be over `cell`, whose middle is `w`
    /// from the axis, from the second derivatives there and the bounds of
    /// the third. Exact to the third order beside the contact, where the
    /// bounds from the first derivatives leave many small cells. With how
    /// much of it depends on either side.
    fn bound(&self, d: &SurfDerivs, w: Vec3, cell: &Cell, axis: Option<Vec3>) -> (f64, (f64, f64)) {
        let (a, b) = (cell.a, cell.b);
        let mu = self.mu;
        let k = Vec3::new(-mu * w.x(), -mu * w.y(), 1.0);
        let flat = |x: Vec3, y: Vec3| x.x() * y.x() + x.y() * y.y();
        // z − μ/2 d² over the cell: its value, slopes and bends at the
        // middle, and how far it can get from those.
        let at = d.p.z() - self.h - 0.5 * mu * flat(w, w);
        let (gu, gv) = (k.dot(d.su), k.dot(d.sv));
        let muu = k.dot(d.suu) - mu * flat(d.su, d.su);
        let muv = k.dot(d.suv) - mu * flat(d.su, d.sv);
        let mvv = k.dot(d.svv) - mu * flat(d.sv, d.sv);
        let [uuu, uuv, uvv, vvv] = cell.bend.third;
        // About an axis all but the last are square to it.
        let round = axis.map_or(k, |z| k.cross(z)).length();
        let third = (round * (uuu * a * a * a + 3.0 * a * b * (uuv * a + uvv * b))
            + k.length() * vvv * b * b * b)
            / 6.0;
        let first = d.su.length() * a + d.sv.length() * b;
        let [uu, uv, vv] = cell.bend.second;
        let second = 0.5 * (uu * a * a + vv * b * b) + uv * a * b;
        let off = third + mu * first * second;
        let (most, (x, y)) = quadratic_top((gu, gv), (muu, muv, mvv), (a, b));
        let (x, y) = (
            x + round * (uuu * a * a * a + a * b * (2.0 * uuv * a + uvv * b))
                + mu * d.su.length() * a * second,
            y + round * a * b * (uuv * a + 2.0 * uvv * b)
                + k.length() * vvv * b * b * b
                + mu * d.sv.length() * b * second,
        );
        (at + most + off, (x, y))
    }
}

/// No less than the most of `gu·x + gv·y + (muu·x² + mvv·y²)/2 + muv·x·y` for
/// `|x| ≤ a` and `|y| ≤ b`, with how much of it depends on either side.
fn quadratic_top(
    (gu, gv): (f64, f64),
    (muu, muv, mvv): (f64, f64, f64),
    (a, b): (f64, f64),
) -> (f64, (f64, f64)) {
    let mut most = gu.abs() * a
        + gv.abs() * b
        + 0.5 * (muu.max(0.0) * a * a + mvv.max(0.0) * b * b)
        + muv.abs() * a * b;
    // Along `v` first, then what that leaves along `u`; and the other
    // way round. Along a level ridge, as the top of a lying cylinder or
    // of a ring, one of them leaves nothing.
    let one_side = |gu: f64, gv: f64, muu: f64, mvv: f64, a: f64| {
        let (g, m) = (gu - gv * muv / mvv, muu - muv * muv / mvv);
        let rest = if m < 0.0 && g.abs() < -m * a {
            -0.5 * g * g / m
        } else {
            g.abs() * a + 0.5 * m * a * a
        };
        rest - 0.5 * gv * gv / mvv
    };
    if mvv < 0.0 {
        most = most.min(one_side(gu, gv, muu, mvv, a));
    }
    if muu < 0.0 {
        most = most.min(one_side(gv, gu, mvv, muu, b));
    }
    let (x, y) = (
        gu.abs() * a + 0.5 * muu.max(0.0) * a * a,
        gv.abs() * b + 0.5 * mvv.max(0.0) * b * b,
    );
    let part = if x + y > 0.0 { most / (x + y) } else { 0.0 };
    (most, (part * x, part * y))
}

/// How near `cell`, whose middle is `w` from the axis, gets to it: as
/// [`Bowl::bound`] for the square of the distance. Exact to the third order
/// beside the nearest point of the surface, where every bound that is of the
/// first order along one side of the cell leaves cells ever narrower along
/// that side (#265).
fn nearest(d: &SurfDerivs, w: Vec3, cell: &Cell) -> (f64, (f64, f64)) {
    let (a, b) = (cell.a, cell.b);
    let flat = |x: Vec3, y: Vec3| x.x() * y.x() + x.y() * y.y();
    let (most, (x, y)) = quadratic_top(
        (-2.0 * flat(w, d.su), -2.0 * flat(w, d.sv)),
        (
            -2.0 * (flat(w, d.suu) + flat(d.su, d.su)),
            -2.0 * (flat(w, d.suv) + flat(d.su, d.sv)),
            -2.0 * (flat(w, d.svv) + flat(d.sv, d.sv)),
        ),
        (a, b),
    );
    let far = flat(w, w).sqrt();
    let [uuu, uuv, uvv, vvv] = cell.bend.third;
    let [uu, uv, vv] = cell.bend.second;
    let second = 0.5 * (uu * a * a + vv * b * b) + uv * a * b;
    // The third order of the surface along `w`, and what the first and the
    // second make together.
    let third_u = far * a * a * (uuu * a + 2.0 * uuv * b) / 3.0;
    let third_v = far * b * b * (vvv * b + 2.0 * uvv * a) / 3.0;
    let cross = far * a * b * (uuv * a + uvv * b) / 3.0;
    let both_u = 2.0 * flat(d.su, d.su).sqrt() * a * second;
    let both_v = 2.0 * flat(d.sv, d.sv).sqrt() * b * second;
    let off = third_u + third_v + cross + both_u + both_v;
    let near = (far * far - most - off).max(0.0).sqrt();
    let half = 0.5 / far.max(f64::MIN_POSITIVE);
    (
        near,
        (half * (x + third_u + both_u), half * (y + third_v + both_v)),
    )
}

/// The bounds over `cell`, or `None` if nothing in it can hold the tool
/// above `beat`.
#[allow(clippy::too_many_arguments)]
fn look(
    s: &Surface,
    st: &Start,
    cell: &Cell,
    ax: Axis,
    c: &Cutter,
    bowl: Option<&Bowl>,
    beat: f64,
) -> Option<Look> {
    let (a, b) = (cell.a, cell.b);
    let (p, su, sv) = s.derivs1(cell.u, cell.v);
    let [mut uu, uv, vv] = cell.bend.second;
    if st.axis.is_some() {
        // |Suu| and |Su| are both the distance from the axis.
        uu = uu.min(su.length() + uv * b);
    }
    // How far the surface is from the plane at the middle: about the axis,
    // and along it.
    let (round, along) = (0.5 * uu * a * a + uv * a * b, 0.5 * vv * b * b);
    // How far `k · S` gets from the middle: the part of each side.
    let parts = |k: Vec3| {
        let len = k.length();
        let round = match st.axis {
            Some(z) => round * k.cross(z).length(),
            None => round * len,
        };
        (
            k.dot(su).abs() * a + round,
            k.dot(sv).abs() * b + along * len,
        )
    };
    let reach = |k: Vec3| {
        let (x, y) = parts(k);
        x + y
    };
    let w = Vec3::new(p.x() - ax.x, p.y() - ax.y, 0.0);
    let d0 = w.length();
    let side = if d0 > 0.0 {
        w / d0
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    // The nearest the cell gets to the axis: from the middle in the direction
    // away from the axis, or exactly along one side and by its length along
    // the other. The latter lets go of a tool just beside a level line, which
    // the first does only bit by bit along the line.
    let flat = |k: Vec3| Vec3::new(k.x(), k.y(), 0.0);
    let (fu, fv) = (flat(su), flat(sv));
    let to_side = |k: Vec3, half: f64| {
        let l = k.length_squared();
        let t = if l > 0.0 {
            (-w.dot(k) / l).clamp(-half, half)
        } else {
            0.0
        };
        (w + k * t).length()
    };
    let by_side = parts(side);
    let (lu, lv) = (fu.length() * a + round, fv.length() * b + along);
    let (mut near, mut by) = [
        (d0 - by_side.0 - by_side.1, by_side),
        (to_side(fv, b) - lu - along, (lu, along)),
        (to_side(fu, a) - lv - round, (round, lv)),
    ]
    .into_iter()
    .fold((f64::NEG_INFINITY, (0.0, 0.0)), |m, x| {
        if x.0 > m.0 { x } else { m }
    });
    let rad = ax.reach(c);
    if near > rad {
        return None;
    }
    if d0 > rad && cell.bend.third[0] < f64::INFINITY {
        let (n, by_n) = nearest(&s.derivs(cell.u, cell.v), w, cell);
        if n > rad {
            return None;
        }
        if n > near {
            (near, by) = (n, by_n);
        }
    }
    // Each bound below is off by the way across the cell in some direction.
    // Every one says which side makes up more of that: they vote on the side
    // to halve.
    let share = |(x, y): (f64, f64)| {
        if x + y > 0.0 { (x - y) / (x + y) } else { 0.0 }
    };
    // Halving helps to leave the footprint, or to get below `beat`, only
    // where the way across the cell is much of what is missing.
    let missing = (rad - near).max(1e-300);
    let leave = share(by) * ((by.0 + by.1) / missing).min(1.0);
    let mut votes = leave;
    let mut vote = |at: f64, (x, y): (f64, f64)| {
        let bound = at + x + y;
        votes += share((x, y)) * ((x + y) / (bound - beat).max(1e-300)).min(1.0);
        bound
    };
    let up = Vec3::new(0.0, 0.0, 1.0);
    let mut bound = vote(p.z() - c.h(near.clamp(0.0, c.radius())), parts(up));
    if bound <= beat {
        return None;
    }
    let (rf, r) = (c.flat_radius(), c.corner());
    let nn = su.cross(sv);
    let len = nn.length();
    let mut turn = f64::INFINITY;
    if len > 0.0 {
        let mut n = nn / len;
        if n.z() < 0.0 {
            n = -n;
        }
        let level = libm::hypot(n.x(), n.y());
        // How steeply the surface rises away from the axis, and the tool.
        let away = if n.z() > 1e-9 {
            (-n.dot(side) / n.z()).max(0.0)
        } else {
            0.0
        };
        let own = if r > 0.0 && d0 < c.radius() * (1.0 - 1e-9) {
            c.dh(d0)
        } else {
            away
        };
        let mut same = false;
        for slope in [own, away] {
            if slope == 0.0 || (slope == away && own == away && std::mem::replace(&mut same, true))
            {
                continue;
            }
            // As below, with the slope of the tool over the middle, or on a
            // flat tool's rim with one that takes out the way across it:
            // off by how fast the tip height changes across the cell. Close
            // to a contact it changes slowly, but it is lower.
            let k = Vec3::new(-slope * side.x(), -slope * side.y(), 1.0);
            let at = p.z() + slope * (rf - d0) + r * ((1.0 + slope * slope).sqrt() - 1.0);
            let b1 = vote(at, parts(k));
            bound = bound.min(b1);
            if bound <= beat {
                return None;
            }
        }
        if n.z() > 1e-9 {
            // For every slope g, z − h(d) ≤ z − g·(xy − q) + h*(g), with
            // h* the conjugate of the tool's profile h: the tool lies above
            // each of its tangent planes. With the slope of the surface at
            // the middle the first derivatives drop out, so the bound is off
            // by the sag only.
            let g = level / n.z();
            let k = Vec3::new(n.x() / n.z(), n.y() / n.z(), 1.0);
            let own = (1.0 + g * g).sqrt();
            let at = p.z() + k.x() * w.x() + k.y() * w.y() + rf * g + r * (own - 1.0);
            let b2 = vote(at, parts(k));
            bound = bound.min(b2);
            if bound <= beat {
                return None;
            }
        }
        turn = match st.round {
            Round::No => {
                // Su × Sv changes by no more than `by`.
                let (eu, ev) = (uu * a + uv * b, uv * a + vv * b);
                let by = su.length() * ev + sv.length() * eu + eu * ev;
                if by < len {
                    std::f64::consts::SQRT_2 * by / len
                } else {
                    f64::INFINITY
                }
            }
            Round::Line(k) => k * a,
            Round::Ball(r) => ((su.length() / r).min(1.0) + b) * a + b,
            Round::Tube => a + b,
        };
        if turn < f64::INFINITY {
            // Where the tool stands to touch at a point with this normal:
            // q = xy + (R − r)·n̂ + r·n_xy. It must be the axis somewhere in
            // the cell.
            let away = |sign: f64| {
                let (nx, ny) = (sign * n.x(), sign * n.y());
                if turn < level {
                    let gx = w.x() + rf * nx / level + r * nx;
                    let gy = w.y() + rf * ny / level + r * ny;
                    let off = libm::hypot(gx, gy);
                    if off == 0.0 {
                        return false;
                    }
                    let k = Vec3::new(gx / off, gy / off, 0.0);
                    let swing = (std::f64::consts::SQRT_2 * turn / level).min(2.0);
                    off > reach(k) + rf * swing + r * turn
                } else {
                    near > rf + r * (level + turn).min(1.0)
                }
            };
            let s0 = st.uv;
            let on_crease = (st.crease[0] && cell.u - a <= s0.u.lo)
                || (st.crease[1] && cell.u + a >= s0.u.hi)
                || (st.crease[2] && cell.v - b <= s0.v.lo)
                || (st.crease[3] && cell.v + b >= s0.v.hi);
            if !on_crease && away(1.0) && (n.z() > turn || away(-1.0)) {
                return None;
            }
        }
    }
    if let Some(bowl) = bowl
        && cell.bend.third[0] < f64::INFINITY
    {
        let (b3, (x, y)) = bowl.bound(&s.derivs(cell.u, cell.v), w, cell, st.axis);
        if b3 < bound {
            bound = b3;
            votes = leave + share((x, y)) * ((x + y) / (b3 - beat).max(1e-300)).min(1.0);
        }
        if bound <= beat {
            return None;
        }
    }
    let sample = match ax.tau(c, p) {
        Some(tau) => Some((tau, cell.u, cell.v)),
        None => {
            // The middle is beside the tool. Where the highest contact is
            // on the tool's rim just at a side of the cell, no middle of a
            // smaller cell gets under it either: go towards the axis, along
            // one side and then the other.
            let flat = |x: Vec3, y: Vec3| x.x() * y.x() + x.y() * y.y();
            let step = |w: Vec3, d: Vec3, half: f64| {
                let l = flat(d, d);
                if l > 0.0 {
                    (-flat(w, d) / l).clamp(-half, half)
                } else {
                    0.0
                }
            };
            let dv = step(w, sv, b);
            let du = step(w + sv * dv, su, a);
            let (u, v) = (cell.u + du, cell.v + dv);
            ax.tau(c, s.eval(u, v)).map(|tau| (tau, u, v))
        }
    };
    Some(Look {
        bound,
        sample,
        turn,
        size: (su.length() * a, sv.length() * b),
        votes,
    })
}

/// A cell with its bound, in the order of the bounds.
struct Highest(f64, Cell);

impl PartialEq for Highest {
    fn eq(&self, o: &Highest) -> bool {
        self.cmp(o).is_eq()
    }
}

impl Eq for Highest {}

impl PartialOrd for Highest {
    fn partial_cmp(&self, o: &Highest) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Highest {
    fn cmp(&self, o: &Highest) -> Ordering {
        self.0.total_cmp(&o.0)
    }
}

/// The highest contact of the face more than [`TOL`] above `floor`, if it
/// has one. `held` is the contact at `floor`, if there is one, and `known`
/// its paraboloid.
#[allow(clippy::too_many_arguments)]
pub fn above(
    q: &QueryFace,
    face: u32,
    s: &Surface,
    starts: &[Start],
    subs: &[SubBox],
    ax: Axis,
    c: &Cutter,
    floor: f64,
    held: Option<&Contact>,
    known: Option<Bowl>,
    stats: &mut SolveStats,
) -> Option<Contact> {
    let mut bowl = known;
    let mut best: Option<Contact> = None;
    let mut beat = floor + TOL;
    let mut stack: Vec<(f64, Cell)> = Vec::with_capacity(64);
    let mut push_box = |uv: UvBox, start: u32, bound: f64| {
        stack.push((
            bound,
            Cell {
                u: uv.u.at(0.5),
                v: uv.v.at(0.5),
                a: 0.5 * uv.u.length(),
                b: 0.5 * uv.v.length(),
                start,
                bend: starts[start as usize].bend,
                bent_at: 0,
                tried: 0,
                depth: 0,
            },
        ));
    };
    for (i, st) in starts.iter().enumerate() {
        if subs.is_empty() {
            push_box(st.uv, i as u32, f64::INFINITY);
            continue;
        }
        let n = SUB_GRID;
        for (k, sb) in subs.iter().enumerate() {
            if f64::from(sb.max_z) <= beat {
                continue;
            }
            let bound = cell_bound(sb, ax, c);
            if bound > beat {
                let part = |r: Interval, i: usize| Interval {
                    lo: r.at(i as f64 / n as f64),
                    hi: r.at((i + 1) as f64 / n as f64),
                };
                let uv = UvBox::new(part(st.uv.u, k / n), part(st.uv.v, k % n));
                push_box(uv, i as u32, bound);
            }
        }
    }
    if stack.is_empty() {
        return None;
    }
    stats.proofs += 1;
    let mut cells = 0;
    // Depth first is the cheapest. A proof that takes long goes on with the
    // highest bound first, so that what is left at the end is close.
    let mut heap: BinaryHeap<Highest> = BinaryHeap::new();
    while let Some((bound, cell)) = match heap.pop() {
        Some(Highest(b, c)) => Some((b, c)),
        None => stack.pop(),
    } {
        if bound <= beat {
            continue;
        }
        cells += 1;
        if cells == RIM_CELLS {
            stats.rims += 1;
            if let Some(r) = rim_of(q, face, s, ax, c, beat) {
                beat = r.tau + TOL;
                bowl = Bowl::at(&r, Some(s), ax, c).or(bowl);
                best = Some(r);
            }
            if bound <= beat {
                continue;
            }
        }
        if cells >= MOST_CELLS / 2 {
            heap.extend(stack.drain(..).map(|(b, c)| Highest(b, c)));
        }
        let st = &starts[cell.start as usize];
        let Some(l) = look(s, st, &cell, ax, c, bowl.as_ref(), beat) else {
            continue;
        };
        let uv = UvBox::new(
            Interval {
                lo: cell.u - cell.a,
                hi: cell.u + cell.a,
            },
            Interval {
                lo: cell.v - cell.b,
                hi: cell.v + cell.b,
            },
        );
        if !q.trim.meets(uv) {
            continue;
        }
        let mut won = false;
        if let Some((tau, u, v)) = l.sample
            && tau > beat
            && q.trim.contains(u, v)
        {
            beat = tau + TOL;
            won = true;
            best = Some(Contact {
                tau,
                point: s.eval(u, v),
                on: ContactOn::Face { face, u, v },
            });
        }
        let mut cell = cell;
        if cells > MOST_CELLS {
            // Not proved: the bound of what is left, on the safe side.
            // The point is that of the best contact, which is just below it.
            stats.unproved += 1;
            stats.proof_cells += cells as u64;
            let top = l.bound.min(bound).max(heap.peek().map_or(beat, |x| x.0));
            let (u, v) = (cell.u, cell.v);
            let found = best.or(held.copied()).unwrap_or(Contact {
                tau: beat,
                point: s.eval(u, v),
                on: ContactOn::Face { face, u, v },
            });
            return Some(Contact {
                tau: top.max(beat),
                ..found
            });
        }
        // The surface is nearly flat over the cell: if a contact is here,
        // Newton finds it from the middle. Again from much smaller cells,
        // if it did not.
        let wanted = [0.3, 0.03, 3e-3, 3e-4, 3e-5];
        if won
            && wanted
                .get(usize::from(cell.tried))
                .is_some_and(|&t| l.turn < t)
        {
            cell.tried += 1;
            let mut out = Seen::new(false);
            let at = best.map(|b| b.on).and_then(|on| match on {
                ContactOn::Face { u, v, .. } => Some((u, v)),
                _ => None,
            });
            // Also if it is higher by less than `TOL`: this is the contact.
            if let Some(r) = refine(q, face, s, ax, c, at, stats, &mut out)
                && best.is_none_or(|b| r.tau > b.tau)
            {
                beat = r.tau + TOL;
                best = Some(r);
            }
        }
        if won && let Some(b) = &best {
            bowl = Bowl::at(b, Some(s), ax, c).or(bowl);
        }
        let bound = l.bound.min(bound);
        if bound <= beat || l.size.0 + l.size.1 < SMALLEST {
            continue;
        }
        // Halve the longer side of a cell that is large beside the tool,
        // else the one that loosens the bounds more; now and then the longer
        // all the same.
        let (la, lb) = l.size;
        let halve_u = if la.max(lb) < c.radius() && !cell.depth.is_multiple_of(4) {
            l.votes > 0.1 || (l.votes > -0.1 && cell.depth.is_multiple_of(2))
        } else {
            la >= lb
        };
        if let Surface::BSpline(b) = s
            && cell.depth >= cell.bent_at + if b.is_rational() { 1 } else { 4 }
            && let Some((second, third)) = b.derivative_bounds(uv)
        {
            // Closer bounds: those of a whole patch are loose where it
            // bends unevenly, above all with weights.
            cell.bend = Bend { second, third };
            cell.bent_at = cell.depth;
        }
        let mut half = cell;
        half.depth = cell.depth.saturating_add(1);
        if halve_u {
            half.a *= 0.5;
        } else {
            half.b *= 0.5;
        }
        for sign in [-1.0, 1.0] {
            let mut h = half;
            if halve_u {
                h.u += sign * half.a;
            } else {
                h.v += sign * half.b;
            }
            stack.push((bound, h));
        }
    }
    stats.proof_cells += cells as u64;
    best
}
