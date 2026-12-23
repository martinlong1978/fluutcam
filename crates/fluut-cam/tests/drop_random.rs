// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random drops against known points of random parts (#153).
//!
//! A tool at height `τ` over a point `p` of the part, a distance `d` from
//! the tool's axis, is in the part where `τ < p.z − h(d)`. So each point of
//! the part gives a lower bound of the drop, with no solver at all. The
//! points here are chosen on the faces and edges by their parameters, and
//! the tool is then placed over the point: most often where it would rest
//! on exactly that point. A drop below the bound is a gouge.
//!
//! Each part is a few faces of every kind, in every direction, cut out of
//! their surfaces by parameter lines, often with a window in the middle, so
//! that which points belong to a face is known without the program's own
//! trims. Beside each point its close neighbours are looked at too.
//!
//! From above, each drop must touch a point that is on the part: the height
//! goes with the point, and the point is on the face it names.
//!
//! `DROP_RANDOM_CASES=<n>` sets the number of parts, `DROP_RANDOM_SEED=<n>`
//! other parts, `DROP_RANDOM_KIND=<text>` one kind of surface and
//! `DROP_RANDOM_PART=<n>` one part (with `DROP_RANDOM_CASES=1`).

use fluut_cam::cutter::solve::{Axis, SolveStats};
use fluut_cam::cutter::synth::{Builder, Lcg, line};
use fluut_cam::cutter::{
    BuildOptions, Contact, ContactOn, Cutter, DropOptions, QueryGeometry, drop,
};
use fluut_geom::{
    BSplineCurve3, BSplineSurface, Curve3, Frame, Interval, Point3, Surface, UnitVec3, UvBox, Vec3,
};
use fluut_topo::BrepBody;
use fluut_topo::mesh::{MeshBody, adjacency, to_breps};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn iv(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

struct Rng(Lcg);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut r = Lcg(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5eed);
        for _ in 0..4 {
            r.uniform();
        }
        Rng(r)
    }
    fn at(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.0.uniform()
    }
    /// Even over the logarithm.
    fn log(&mut self, lo: f64, hi: f64) -> f64 {
        libm::exp(self.at(libm::log(lo), libm::log(hi)))
    }
    fn chance(&mut self, p: f64) -> bool {
        self.0.uniform() < p
    }
    fn pick(&mut self, n: usize) -> usize {
        ((self.0.uniform() * n as f64) as usize).min(n - 1)
    }
    /// A direction: often along an axis or in a plane of two, as in parts.
    fn dir(&mut self) -> Vec3 {
        let axes = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        match self.pick(4) {
            0 => {
                let a = axes[self.pick(3)];
                if self.chance(0.5) { a } else { -a }
            }
            1 => {
                let k = self.pick(3);
                let (s, c) = libm::sincos(self.at(0.0, TAU));
                axes[k] * c + axes[(k + 1) % 3] * s
            }
            _ => loop {
                let v = Vec3::new(self.at(-1.0, 1.0), self.at(-1.0, 1.0), self.at(-1.0, 1.0));
                if v.length() > 0.1 && v.length() < 1.0 {
                    break v;
                }
            },
        }
    }
    fn frame(&mut self, o: Point3) -> Frame {
        loop {
            let (z, x) = (self.dir(), self.dir());
            if let Some(f) = Frame::new(o, z, x)
                && z.cross(x).length() > 0.05
            {
                break f;
            }
        }
    }
}

/// A face and the parameters it covers: `uv` without the window.
struct Known {
    kind: &'static str,
    s: Surface,
    uv: UvBox,
    window: Option<UvBox>,
    /// The part's outside is where `Su × Sv` points.
    same_sense: bool,
}

const KINDS: [&str; 9] = [
    "plane",
    "cylinder",
    "cone",
    "sphere",
    "torus",
    "extrusion",
    "revolution",
    "bspline",
    "rational",
];

/// The curve of the surface at `v` over `u`, or at `u` over `v`.
fn iso(s: &Surface, along_u: bool, at: f64, r: Interval) -> Option<(Curve3, Interval)> {
    use fluut_cam::cutter::synth::{iso_u, iso_v};
    match s {
        Surface::Extrusion { profile, dir } => {
            if along_u {
                let o = dir.get() * at;
                Some((moved(profile, o), r))
            } else {
                line(s.eval(at, r.lo), s.eval(at, r.hi))
            }
        }
        Surface::Revolution {
            axis_origin, axis, ..
        } => {
            if along_u {
                let p = s.eval(0.0, at);
                let a = axis.get();
                let c = *axis_origin + a * (p - *axis_origin).dot(a);
                let x = p - c;
                Some((Curve3::circle(Frame::new(c, a, x)?, x.length())?, r))
            } else {
                None
            }
        }
        _ if along_u => iso_v(s, at, r),
        _ => iso_u(s, at, r),
    }
}

fn moved(c: &Curve3, by: Vec3) -> Curve3 {
    match c {
        Curve3::Line { origin, dir } => Curve3::line(*origin + by, *dir),
        Curve3::Circle { frame, radius } => {
            let f = Frame {
                origin: frame.origin + by,
                ..*frame
            };
            Curve3::circle(f, *radius).unwrap()
        }
        Curve3::BSpline(b) => {
            let poles = b.poles().iter().map(|p| *p + by).collect();
            Curve3::BSpline(Arc::new(
                BSplineCurve3::new(b.degree(), b.knots().to_vec(), poles, None).unwrap(),
            ))
        }
        _ => unreachable!(),
    }
}

/// `c` turned by `a` about the axis.
fn turned(c: &Curve3, o: Point3, axis: Vec3, a: f64) -> Curve3 {
    let (s, k) = libm::sincos(a);
    let rot = |v: Vec3| v * k + axis.cross(v) * s + axis * (axis.dot(v) * (1.0 - k));
    match c {
        Curve3::Line { origin, dir } => {
            Curve3::line(o + rot(*origin - o), UnitVec3::new(rot(dir.get())).unwrap())
        }
        Curve3::Circle { frame, radius } => {
            let f = Frame::new(
                o + rot(frame.origin - o),
                rot(frame.z.get()),
                rot(frame.x.get()),
            )
            .unwrap();
            Curve3::circle(f, *radius).unwrap()
        }
        Curve3::BSpline(b) => {
            let poles = b.poles().iter().map(|p| o + rot(*p - o)).collect();
            Curve3::BSpline(Arc::new(
                BSplineCurve3::new(b.degree(), b.knots().to_vec(), poles, None).unwrap(),
            ))
        }
        _ => unreachable!(),
    }
}

/// Knots of a clamped curve of `n` poles.
fn knots(n: usize, p: usize) -> Vec<f64> {
    let inner = n - p;
    let mut k = vec![0.0; p + 1];
    k.extend((1..inner).map(|i| i as f64 / inner as f64));
    k.extend(vec![1.0; p + 1]);
    k
}

/// A part of `whole`: all of it, or a piece.
fn piece(rng: &mut Rng, whole: Interval) -> Interval {
    if rng.chance(0.25) {
        return whole;
    }
    let len = whole.length();
    let l = rng.log(0.02, 0.98) * len;
    let lo = whole.lo + rng.at(0.0, len - l);
    iv(lo, lo + l)
}

/// Turns, at any place about the axis.
fn turn(rng: &mut Rng) -> Interval {
    let p = piece(rng, iv(0.0, TAU));
    let by = rng.at(-PI, PI);
    if p.length() == TAU && rng.chance(0.5) {
        return p;
    }
    iv(p.lo + by, p.hi + by)
}

/// A face of `kind` about `o`, about `size` large, added to `b`.
fn add(b: &mut Builder, rng: &mut Rng, kind: &'static str, o: Point3, size: f64) -> Option<Known> {
    let f = rng.frame(o);
    let len = size * rng.log(0.2, 4.0);
    let along = iv(-0.5 * len, 0.5 * len);
    let r = size * rng.at(0.1, 1.0);
    let profile = |rng: &mut Rng, off: Vec3, x: Vec3, y: Vec3| -> (Curve3, Interval) {
        // A curve in the plane of x and y.
        match rng.pick(3) {
            0 => {
                let fr = Frame::new(o + off, x.cross(y), x).unwrap();
                (Curve3::circle(fr, 0.4 * r).unwrap(), turn(rng))
            }
            1 => {
                let n = 4 + rng.pick(5);
                let poles = (0..n)
                    .map(|i| {
                        let a = (i as f64 / (n - 1) as f64 - 0.5) * size;
                        o + off + y * a + x * (rng.at(-0.4, 0.4) * r)
                    })
                    .collect();
                let c = BSplineCurve3::new(3, knots(n, 3), poles, None).unwrap();
                (Curve3::BSpline(Arc::new(c)), iv(0.0, 1.0))
            }
            _ => {
                let d = y + x * rng.at(-1.0, 1.0);
                let c = Curve3::line(o + off, UnitVec3::new(d).unwrap());
                (c, iv(-0.3 * r, 0.3 * r))
            }
        }
    };
    let (s, uv) = match kind {
        "plane" => (Surface::plane(f), UvBox::new(along, iv(-r, r))),
        "cylinder" => (
            Surface::cylinder(f, r)?,
            UvBox::new(turn(rng), piece(rng, along)),
        ),
        "cone" => {
            let a = rng.at(0.02, 1.5) * if rng.chance(0.5) { 1.0 } else { -1.0 };
            let t = libm::tan(a);
            let s = Surface::cone(f, r, a)?;
            // On one side of the apex, sometimes up to it.
            let apex = -r / t;
            let end = if rng.chance(0.2) {
                apex
            } else {
                apex * rng.at(0.0, 0.95)
            };
            let far = -apex.signum() * rng.at(0.1, 1.0) * (0.5 * size / t.abs()).min(len);
            (s, UvBox::new(turn(rng), iv(end.min(far), end.max(far))))
        }
        "sphere" => (
            Surface::sphere(f, r)?,
            UvBox::new(turn(rng), piece(rng, iv(-0.5 * PI, 0.5 * PI))),
        ),
        "torus" => {
            let minor = r * rng.log(0.05, 0.9);
            let (mut u, mut v) = (turn(rng), turn(rng));
            // A whole torus has no boundary to give it: leave a gap.
            if u.length() == TAU && v.length() == TAU {
                if rng.chance(0.5) {
                    u.hi -= 0.1;
                } else {
                    v.hi -= 0.1;
                }
            }
            (Surface::torus(f, r, minor)?, UvBox::new(u, v))
        }
        "extrusion" => {
            let z = f.z.get() + f.x.get() * rng.at(-0.5, 0.5);
            let (c, u) = profile(rng, Vec3::new(0.0, 0.0, 0.0), f.x.get(), f.y().get());
            (
                Surface::extrusion(c, UnitVec3::new(z).unwrap()),
                UvBox::new(u, along),
            )
        }
        "revolution" => {
            let (c, v) = profile(rng, f.x.get() * r, f.x.get(), f.z.get());
            let mut u = turn(rng);
            if u.length() == TAU && v.length() == TAU {
                u.hi -= 0.1;
            }
            (Surface::revolution(c, o, f.z), UvBox::new(u, v))
        }
        _ => {
            let (n, m) = (4 + rng.pick(4), 4 + rng.pick(4));
            let bump = r * rng.log(0.02, 1.0);
            let mut poles = Vec::new();
            for i in 0..n {
                for j in 0..m {
                    let (a, c) = (i as f64 / (n - 1) as f64, j as f64 / (m - 1) as f64);
                    poles.push(
                        o + f.x.get() * ((a - 0.5) * len)
                            + f.y().get() * ((c - 0.5) * 2.0 * r)
                            + f.z.get() * rng.at(-bump, bump),
                    );
                }
            }
            let w = (kind == "rational")
                .then(|| (0..n * m).map(|_| rng.at(0.5, 2.0)).collect::<Vec<_>>());
            let s = BSplineSurface::new(
                3,
                3,
                knots(n, 3),
                knots(m, 3),
                poles.clone(),
                n,
                m,
                w.clone(),
            )
            .ok()?;
            let curve = |ix: Vec<usize>, k: usize| {
                let ps = ix.iter().map(|&i| poles[i]).collect();
                let ws = w.as_ref().map(|w| ix.iter().map(|&i| w[i]).collect());
                Curve3::BSpline(Arc::new(
                    BSplineCurve3::new(3, knots(k, 3), ps, ws).unwrap(),
                ))
            };
            let bd = [
                curve((0..n).map(|i| i * m).collect(), n),
                curve((0..m).map(|j| (n - 1) * m + j).collect(), m),
                curve((0..n).map(|i| i * m + m - 1).collect(), n),
                curve((0..m).collect(), m),
            ];
            let s = Surface::BSpline(Arc::new(s));
            b.bspline_patch(s.clone(), bd);
            return Some(Known {
                kind,
                s,
                uv: UvBox::new(iv(0.0, 1.0), iv(0.0, 1.0)),
                window: None,
                same_sense: true,
            });
        }
    };
    let window = rng.chance(0.4).then(|| {
        let cut = |rng: &mut Rng, i: Interval| {
            let (a, c) = (rng.at(0.02, 0.98), rng.at(0.02, 0.98));
            let (a, c) = (a.min(c), a.max(c).max(a.min(c) + 0.01));
            iv(i.at(a), i.at(c))
        };
        UvBox::new(cut(rng, uv.u), cut(rng, uv.v))
    });
    let mut ring = |uv: UvBox| -> Option<Vec<(u32, bool)>> {
        let mut side = |along_u: bool, at: f64, r: Interval| -> Option<u32> {
            let p = if along_u {
                s.eval(r.lo, at)
            } else {
                s.eval(at, r.lo)
            };
            let c = match &s {
                Surface::Revolution {
                    profile,
                    axis_origin,
                    axis,
                } if !along_u => Some((turned(profile, *axis_origin, axis.get(), at), r)),
                _ => iso(&s, along_u, at, r),
            };
            // A pole or an apex: an edge of no length.
            let c =
                c.filter(|(c, r)| c.eval(r.lo).distance(c.eval(r.at(0.3))) > 1e-9 * (1.0 + size));
            Some(match c {
                Some((c, r)) => {
                    assert!(c.eval(r.lo).distance(p) < 1e-6, "{kind} {along_u}");
                    b.edge(Some(c), r, p)
                }
                None => b.edge(None, iv(0.0, 0.0), p),
            })
        };
        Some(vec![
            (side(true, uv.v.lo, uv.u)?, true),
            (side(false, uv.u.hi, uv.v)?, true),
            (side(true, uv.v.hi, uv.u)?, false),
            (side(false, uv.u.lo, uv.v)?, false),
        ])
    };
    let mut loops = vec![ring(uv)?];
    if let Some(w) = window {
        let mut l = ring(w)?;
        l.reverse();
        loops.push(l.into_iter().map(|(e, f)| (e, !f)).collect());
    }
    let same_sense = rng.chance(0.5);
    if !same_sense {
        for l in &mut loops {
            l.reverse();
            for e in l.iter_mut() {
                e.1 = !e.1;
            }
        }
    }
    b.face(s.clone(), same_sense, &loops);
    Some(Known {
        kind,
        s,
        uv,
        window,
        same_sense,
    })
}

struct Part {
    body: BrepBody,
    known: Vec<Known>,
}

fn part(rng: &mut Rng, only: Option<&str>) -> Part {
    let mut b = Builder::new("random");
    let mut known = Vec::new();
    let size = rng.log(1.0, 60.0);
    // Away from the origin, as in a setup.
    let o = Point3::new(
        rng.at(-80.0, 80.0),
        rng.at(-80.0, 80.0),
        rng.at(-20.0, 20.0),
    );
    for _ in 0..1 + rng.pick(4) {
        let kinds: Vec<&'static str> = KINDS
            .into_iter()
            .filter(|k| only.is_none_or(|o| *k == o))
            .collect();
        let kind = kinds[rng.pick(kinds.len())];
        let at =
            o + Vec3::new(rng.at(-1.0, 1.0), rng.at(-1.0, 1.0), rng.at(-1.0, 1.0)) * (0.5 * size);
        known.extend(add(&mut b, rng, kind, at, size));
    }
    Part {
        body: b.build(),
        known,
    }
}

impl Known {
    fn has(&self, u: f64, v: f64) -> bool {
        self.uv.contains(u, v)
            && self
                .window
                .is_none_or(|w| u <= w.u.lo || u >= w.u.hi || v <= w.v.lo || v >= w.v.hi)
    }

    /// Whether a point of the face is within a hundredth of the point at
    /// `(u, v)`, any number of turns away.
    fn near(&self, u: f64, v: f64) -> bool {
        let p = self.s.eval(u, v);
        let (pu, pv) = self.s.periodicity();
        let turns = |p: Option<f64>| (-3..=3).map(move |i| f64::from(i) * p.unwrap_or(0.0));
        let ok = |u: f64, v: f64| self.has(u, v) && self.s.eval(u, v).distance(p) < 1e-2;
        turns(pu).any(|tu| {
            turns(pv).any(|tv| {
                let u = (u + tu).clamp(self.uv.u.lo, self.uv.u.hi);
                let v = (v + tv).clamp(self.uv.v.lo, self.uv.v.hi);
                ok(u, v)
                    || self.window.is_some_and(|w| {
                        ok(w.u.lo, v) || ok(w.u.hi, v) || ok(u, w.v.lo) || ok(u, w.v.hi)
                    })
            })
        })
    }

    /// Parameters on the face: often close to its boundary.
    fn place(&self, rng: &mut Rng) -> (f64, f64) {
        loop {
            let mut at = |i: Interval, w: Option<Interval>| {
                if rng.chance(0.4) {
                    let off = i.length() * rng.log(1e-6, 0.1);
                    let ends = w.unwrap_or(i);
                    match rng.pick(4) {
                        0 => i.lo + off,
                        1 => i.hi - off,
                        2 => ends.lo - off,
                        _ => ends.hi + off,
                    }
                } else {
                    i.at(rng.0.uniform())
                }
            };
            let u = at(self.uv.u, self.window.map(|w| w.u));
            let v = at(self.uv.v, self.window.map(|w| w.v));
            if self.has(u, v) {
                return (u, v);
            }
        }
    }
}

fn tool(rng: &mut Rng, size: f64) -> (&'static str, Cutter) {
    let r = rng.log(5e-4, 2.0 * size.max(5.0));
    match rng.pick(3) {
        0 => ("flat", Cutter::flat(2.0 * r).unwrap()),
        1 => ("ball", Cutter::ball(2.0 * r).unwrap()),
        _ => {
            let c = r * rng.at(0.02, 0.98);
            ("bull", Cutter::new(2.0 * r, c).unwrap())
        }
    }
}

/// A point counts only this far inside the tool's side (mm): a tool that
/// is no more than this into a wall is as good as beside it.
const SIDE: f64 = 1e-6;

/// How far below a known point a drop may be (mm).
const TOL: f64 = 1e-6;

/// How far above its contact a drop may be (mm): a contact that could not
/// be proved to be the highest gives way to a bound just above it.
const OVER: f64 = 1e-3;

/// How far the tool at `t` is above the point it touches.
fn over(t: &Contact, ax: Axis, c: &Cutter) -> f64 {
    let d = ax.lateral(t.point).min(c.radius());
    t.tau - (t.point.z() - c.h(d))
}

struct Fault {
    kind: &'static str,
    tool: &'static str,
    low: f64,
    text: String,
}

/// The drops of part `seed`: how many, and those that are too low.
fn check(seed: u64, only: Option<&str>, stats: &mut SolveStats) -> (usize, Vec<Fault>) {
    let mut rng = Rng::new(seed);
    let p = part(&mut rng, only);
    let q = QueryGeometry::new(&p.body, &BuildOptions::default())
        .unwrap_or_else(|e| panic!("part {seed}: {e:?}"));
    for (k, f) in p.known.iter().zip(&q.faces) {
        let t = &f.as_ref().unwrap().trim;
        let mut bad = 0;
        for _ in 0..50 {
            let (u, v) = k.place(&mut rng);
            let d = k.s.derivs(u, v);
            let (du, dv) = (1e-2 / d.su.length(), 1e-2 / d.sv.length());
            let clear = [(du, 0.0), (-du, 0.0), (0.0, dv), (0.0, -dv)]
                .iter()
                .all(|e| k.has(u + e.0, v + e.1));
            bad += usize::from(clear && !t.contains(u, v));
        }
        // The trim is a polyline: points a hundredth inside the face are.
        assert_eq!(
            bad, 0,
            "part {seed} {}: points of the face outside its trim; {:?} {:?}",
            k.kind, k.uv, k.window
        );
    }
    let mut faults = Vec::new();
    let mut n = 0;
    let size = 20.0;
    for _ in 0..60 {
        if p.known.is_empty() {
            break;
        }
        let k = &p.known[rng.pick(p.known.len())];
        let (u, v) = k.place(&mut rng);
        let (name, c) = tool(&mut rng, size);
        let at = k.s.eval(u, v);
        let Some(nn) = k.s.normal(u, v) else { continue };
        // Out of the material: a face that looks down always has more of
        // the part above it (or it would not be a solid).
        let nn = if k.same_sense { nn.get() } else { -nn.get() };
        if nn.z() < 0.0 {
            continue;
        }
        let r = c.radius();
        let flat = c.flat_radius();
        let l = libm::hypot(nn.x(), nn.y());
        // Where the tool rests on the point, or any place over it.
        let (dx, dy) = if rng.chance(0.7) && l > 1e-6 {
            let d = flat + c.corner() * l;
            // Not on the very rim, where the point is out of the count.
            let d = d - 2.0 * SIDE;
            (nn.x() / l * d, nn.y() / l * d)
        } else {
            let (s, co) = libm::sincos(rng.at(0.0, TAU));
            let d = (r - 2.0 * SIDE) * rng.at(0.0, 1.0).sqrt();
            (co * d, s * d)
        };
        let ax = Axis {
            x: at.x() + dx,
            y: at.y() + dy,
        };
        // The highest of the point and its neighbours.
        let mut want = f64::NEG_INFINITY;
        let mut from = (u, v);
        let d = k.s.derivs(u, v);
        for step in [0.0, 1e-3, 1e-2, 0.1, 0.5] {
            for a in 0..8 {
                let (sa, ca) = libm::sincos(f64::from(a) * PI / 4.0);
                let uu = u + ca * step * r / d.su.length().max(1e-9);
                let vv = v + sa * step * r / d.sv.length().max(1e-9);
                let up = |n: UnitVec3| (n.get().z() >= 0.0) == k.same_sense;
                if !k.has(uu, vv) || !k.s.normal(uu, vv).is_some_and(up) {
                    continue;
                }
                let p = k.s.eval(uu, vv);
                let t = p.z() - c.h(ax.lateral(p) + SIDE);
                if t > want {
                    want = t;
                    from = (uu, vv);
                }
            }
        }
        if want == f64::NEG_INFINITY {
            continue;
        }
        n += 1;
        let hit = drop(&q, &c, ax.x, ax.y, &DropOptions::default(), stats);
        if let Some(t) = &hit {
            let o = over(t, ax, &c);
            assert!(o < OVER, "part {seed} {name} {c:?} {ax:?}: {o} too high");
            if let ContactOn::Face { face, u, v } = t.on {
                let k = &p.known[face as usize];
                assert!(
                    k.near(u, v),
                    "part {seed} {name} {c:?} {ax:?}: rests beside the {}",
                    k.kind
                );
            }
        }
        let got = hit.map_or(f64::NEG_INFINITY, |c| c.tau);
        if got < want - TOL {
            faults.push(Fault {
                kind: k.kind,
                tool: name,
                low: want - got,
                text: format!(
                    "part {seed} {} {name} R {r:.5} r {:.5} at ({:?}, {:?}): {got:.6}, must be {want:.6} ({:.3e} low); touches at {from:?}",
                    k.kind,
                    c.corner(),
                    ax.x,
                    ax.y,
                    want - got,
                ),
            });
        }
    }
    (n, faults)
}

#[test]
fn no_drop_is_below_a_known_point_of_the_part() {
    let var = |n: &str| std::env::var(n).ok();
    let num = |n: &str, d: u64| var(n).and_then(|v| v.parse().ok()).unwrap_or(d);
    let cases = num("DROP_RANDOM_CASES", 120);
    let base = num("DROP_RANDOM_SEED", 0);
    let kind = var("DROP_RANDOM_KIND");
    let (mut n, mut faults) = (0, Vec::new());
    let mut stats = SolveStats::default();
    // Parts of longer runs that found something the first ones do not have: an
    // edge that leaves the footprint for a moment, cones up to their apex, a
    // sphere with a hole of a thousandth of a millimetre at its pole, a thin
    // leaning tube, and flat tools beside such a tube or in a hole they nearly
    // fit, where the proof did not end.
    let found = [
        5_001_861, 11_001_800, 12_002_659, 13_002_706, 13_002_714, 20_000_381, 35_004_147,
        20_002_396, 24_003_599, 27_000_811, 30_000_153, 31_001_783, 31_004_923, 53_000_159,
    ];
    for i in (0..cases).map(|i| base * 1_000_000 + i).chain(found) {
        let (k, f) = check(num("DROP_RANDOM_PART", i), kind.as_deref(), &mut stats);
        n += k;
        faults.extend(f);
    }
    let mut by: BTreeMap<(&str, &str), (usize, f64)> = BTreeMap::new();
    for f in &faults {
        let e = by.entry((f.kind, f.tool)).or_insert((0, 0.0));
        e.0 += 1;
        e.1 = e.1.max(f.low);
    }
    faults.sort_by(|a, b| b.low.total_cmp(&a.low));
    let list: Vec<&str> = faults.iter().take(12).map(|f| f.text.as_str()).collect();
    println!("{n} drops, {} too low, {stats:?}", faults.len());
    let by: Vec<String> = by.iter().map(|(k, v)| format!("{k:?}: {v:?}")).collect();
    assert!(
        faults.is_empty(),
        "{} of {n} drops too low\n{}\n{}",
        faults.len(),
        by.join("\n"),
        list.join("\n")
    );
    // The bound in place of a contact is for hopeless places only.
    let n = n as u64;
    assert!(stats.unproved <= n / 10_000, "{stats:?}");
}

/// The same for meshes: a hilly sheet of triangles with some left out, in
/// any direction, and points all over its triangles.
#[test]
fn no_drop_is_below_a_known_point_of_a_mesh() {
    let cases = std::env::var("DROP_RANDOM_CASES").ok();
    let cases = cases.and_then(|v| v.parse().ok()).unwrap_or(60);
    let mut faults = Vec::new();
    let mut stats = SolveStats::default();
    for seed in 0..cases {
        let mut rng = Rng::new(seed + 7_000_000);
        let n = 2 + rng.pick(6);
        let size = rng.log(0.5, 40.0);
        let o = Point3::new(rng.at(-80.0, 80.0), rng.at(-80.0, 80.0), 0.0);
        let f = rng.frame(o);
        let hill = size * rng.log(0.01, 1.0) / n as f64;
        let mut positions = Vec::new();
        for i in 0..=n {
            for j in 0..=n {
                let (a, c) = (i as f64 / n as f64, j as f64 / n as f64);
                positions.push(
                    f.origin
                        + f.x.get() * (a * size)
                        + f.y().get() * (c * size)
                        + f.z.get() * rng.at(-hill, hill),
                );
            }
        }
        let mut tris = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let k = |i: usize, j: usize| (i * (n + 1) + j) as u32;
                for t in [
                    [k(i, j), k(i + 1, j), k(i + 1, j + 1)],
                    [k(i, j), k(i + 1, j + 1), k(i, j + 1)],
                ] {
                    if tris.is_empty() || rng.chance(0.85) {
                        tris.push(t);
                    }
                }
            }
        }
        let (neighbours, _) = adjacency(&tris);
        let m = MeshBody {
            name: "random".into(),
            tol_model: 1e-6,
            positions,
            tris,
            neighbours,
        };
        let bodies = to_breps(&m);
        let parts: Vec<_> = bodies
            .iter()
            .map(|b| QueryGeometry::new(b, &BuildOptions::default()).unwrap())
            .collect();
        for _ in 0..60 {
            let t = m.tris[rng.pick(m.tris.len())].map(|i| m.positions[i as usize]);
            let (mut a, mut b) = (rng.at(0.0, 1.0), rng.at(0.0, 1.0));
            if a + b > 1.0 {
                (a, b) = (1.0 - a, 1.0 - b);
            }
            let p = t[0] + (t[1] - t[0]) * a + (t[2] - t[0]) * b;
            let (name, c) = tool(&mut rng, size);
            let nn = (t[1] - t[0]).cross(t[2] - t[0]);
            let nn = if nn.z() < 0.0 { -nn } else { nn };
            let l = libm::hypot(nn.x(), nn.y());
            let (s, co) = libm::sincos(rng.at(0.0, TAU));
            let (dir, d) = if l > 1e-9 && rng.chance(0.7) {
                let d = c.flat_radius() + c.corner() * l / nn.length();
                ((nn.x() / l, nn.y() / l), d)
            } else {
                ((co, s), c.radius() * rng.at(0.0, 1.0))
            };
            let d = d - 2.0 * SIDE;
            let ax = Axis {
                x: p.x() + dir.0 * d,
                y: p.y() + dir.1 * d,
            };
            let want = p.z() - c.h(ax.lateral(p) + SIDE);
            let got = parts
                .iter()
                .filter_map(|q| drop(q, &c, ax.x, ax.y, &DropOptions::default(), &mut stats))
                .map(|t| {
                    assert!(over(&t, ax, &c) < OVER, "mesh {seed} {name} {c:?} {ax:?}");
                    t.tau
                })
                .fold(f64::NEG_INFINITY, f64::max);
            if got < want - TOL {
                faults.push(format!(
                    "mesh {seed} {name} R {:.5} r {:.5} at ({:?}, {:?}): {got:.6}, must be {want:.6}",
                    c.radius(),
                    c.corner(),
                    ax.x,
                    ax.y
                ));
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} too low:\n{}",
        faults.len(),
        faults[..faults.len().min(12)].join("\n")
    );
}
