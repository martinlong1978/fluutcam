// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random parts whose shape is known by construction, as points that are on
//! them ([`super::audit`]): plates with pockets, islands and bosses, several
//! bodies on a slab, turned bodies, meshes, and any of them turned.

#![allow(dead_code)]

use super::audit::Cloud;
use super::cam::load;
use super::prisms::Prism;
use super::step::{Kind, Profile, Writer};
use super::turned::{To, turned};
use fluut_cam::cutter::synth::Lcg;
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry, face_id};
use fluut_geom::{Affine, Point3, Rigid, Vec3};
use fluut_topo::MeshBody;
use fluut_topo::mesh::{adjacency, to_breps};
use std::f64::consts::TAU;

pub struct Rng(pub Lcg);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut r = Lcg(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xa0d1);
        for _ in 0..4 {
            r.uniform();
        }
        Rng(r)
    }
    pub fn at(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.0.uniform()
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.0.uniform() < p
    }
    pub fn pick(&mut self, n: usize) -> usize {
        ((self.0.uniform() * n as f64) as usize).min(n - 1)
    }
    pub fn of<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.pick(v.len())]
    }
    /// As people draw: often a round number.
    pub fn size(&mut self, lo: f64, hi: f64) -> f64 {
        let v = self.at(lo, hi);
        match self.pick(3) {
            0 => v,
            1 => (v * 2.0).round() / 2.0,
            _ => v.round(),
        }
        .clamp(lo, hi)
    }
}

/// A part and what is known of it.
#[derive(Clone, Debug)]
pub struct Known {
    pub name: String,
    pub geometry: SetupGeometry,
    /// Points on the part, before [`Known::moved`] in its first pose.
    pub points: Vec<[f64; 3]>,
    /// Face ids of upward floors, tops and shoulders, with their Z.
    pub flats: Vec<(String, f64)>,
    /// Face ids of the walls of each pocket or boss, its lower and upper Z,
    /// and whether it is a pocket.
    pub walls: Vec<Wall>,
}

#[derive(Clone, Debug)]
pub struct Wall {
    pub faces: Vec<String>,
    pub low: f64,
    pub high: f64,
    pub pocket: bool,
    /// The radius of a round one.
    pub round: Option<f64>,
    pub profile: Profile,
}

impl Known {
    pub fn cloud(&self) -> Cloud {
        Cloud::new(&self.points)
    }

    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &self.points {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        (lo, hi)
    }

    /// The part turned by `deg` about the direction `axis`, and then moved
    /// so that it stands on Z 0 at the origin.
    pub fn moved(&self, axis: [f64; 3], deg: f64) -> Known {
        let q = glam::DQuat::from_axis_angle(
            glam::DVec3::from_array(axis).normalize(),
            deg.to_radians(),
        );
        let turn = Rigid::from_rotation_translation(q, Vec3::ZERO);
        let p = |r: &Rigid, p: &[f64; 3]| {
            let p = r.apply_point(Point3::new(p[0], p[1], p[2]));
            [p.x(), p.y(), p.z()]
        };
        let mut lo = [f64::INFINITY; 3];
        for v in &self.points {
            let v = p(&turn, v);
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
            }
        }
        let all = Rigid::from_rotation_translation(q, Vec3::new(-lo[0], -lo[1], -lo[2]));
        Known {
            name: format!("{} turned {deg:.2} about {axis:?}", self.name),
            geometry: SetupGeometry::transformed(&self.geometry.bodies, &Affine::from_rigid(&all))
                .unwrap(),
            points: self.points.iter().map(|v| p(&all, v)).collect(),
            flats: Vec::new(),
            walls: Vec::new(),
        }
    }
}

/// `p` turned by `deg` and moved by `by`.
pub fn placed(p: &Profile, deg: f64, by: [f64; 2]) -> Profile {
    let (s, c) = libm::sincos(deg.to_radians());
    let at = |v: [f64; 2]| [v[0] * c - v[1] * s + by[0], v[0] * s + v[1] * c + by[1]];
    Profile {
        pts: p.pts.iter().map(|v| at(*v)).collect(),
        kinds: (p.kinds.iter())
            .map(|k| match *k {
                Kind::Arc { centre, ccw } => Kind::Arc {
                    centre: at(centre),
                    ccw,
                },
                k => k,
            })
            .collect(),
    }
}

/// Points round `p`, at most `step` apart.
pub fn round(p: &Profile, step: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for i in 0..p.pts.len() {
        let (a, b) = (p.pts[i], p.pts[(i + 1) % p.pts.len()]);
        match p.kinds[i] {
            Kind::Arc { centre, ccw } => {
                let ang = |v: [f64; 2]| libm::atan2(v[1] - centre[1], v[0] - centre[0]);
                let r = libm::hypot(a[0] - centre[0], a[1] - centre[1]);
                let turn = if ccw {
                    (ang(b) - ang(a)).rem_euclid(TAU)
                } else {
                    -(ang(a) - ang(b)).rem_euclid(TAU)
                };
                let n = (r * turn.abs() / step).ceil().max(1.0) as usize;
                out.extend((0..n).map(|k| {
                    let (s, c) = libm::sincos(ang(a) + turn * k as f64 / n as f64);
                    [centre[0] + r * c, centre[1] + r * s]
                }));
            }
            _ => {
                let l = libm::hypot(b[0] - a[0], b[1] - a[1]);
                let n = (l / step).ceil().max(1.0) as usize;
                out.extend((0..n).map(|k| {
                    let t = k as f64 / n as f64;
                    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
                }));
            }
        }
    }
    out
}

/// Whether `q` is inside the polygon `ring`.
pub fn inside(ring: &[[f64; 2]], q: [f64; 2]) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > q[1]) != (b[1] > q[1])
            && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        {
            odd = !odd;
        }
    }
    odd
}

/// How near two rings of points come.
fn gap(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    let mut d = f64::INFINITY;
    for p in a {
        for q in b {
            d = d.min(libm::hypot(p[0] - q[0], p[1] - q[1]));
        }
    }
    d
}

fn random_profile(rng: &mut Rng, lo: f64, hi: f64) -> (Profile, Option<f64>) {
    let (w, h) = (rng.size(lo, hi), rng.size(lo, hi));
    match rng.pick(5) {
        0 => {
            let r = 0.5 * w;
            (Profile::circle(0.0, 0.0, r), Some(r))
        }
        1 | 2 => (Profile::rect(-0.5 * w, -0.5 * h, 0.5 * w, 0.5 * h), None),
        // A slot with round ends, nearly: a hair of straight is left.
        3 => {
            let h = h.min(0.6 * w).max(0.5 * lo);
            let r = 0.499 * h;
            (
                Profile::rounded_rect(-0.5 * w, -0.5 * h, 0.5 * w, 0.5 * h, r),
                None,
            )
        }
        _ => {
            let r = rng.at(0.1, 0.45) * w.min(h);
            (
                Profile::rounded_rect(-0.5 * w, -0.5 * h, 0.5 * w, 0.5 * h, r),
                None,
            )
        }
    }
}

/// An outline, its radius if it is a circle, and points round it: close
/// together, and far apart.
type Hole = (Profile, Option<f64>, Vec<[f64; 2]>, Vec<[f64; 2]>);

struct Plate {
    w: Writer,
    faces: u32,
    points: Vec<[f64; 3]>,
    flats: Vec<(String, f64)>,
    walls: Vec<Wall>,
    /// How dense the points of faces are.
    dense: f64,
    top: f64,
}

impl Plate {
    /// The flat at `z` inside `outer`, with random pockets and bosses in it.
    /// `through`: how many of the pockets may go through to Z 0; their
    /// outlines are returned.
    fn flat(&mut self, rng: &mut Rng, outer: &Profile, z: f64, deep: u32) -> Vec<Profile> {
        let ring = round(outer, 0.05);
        let coarse: Vec<_> = ring.iter().copied().step_by(5).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &ring {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let size = (hi[0] - lo[0]).min(hi[1] - lo[1]);
        let mut holes: Vec<Hole> = Vec::new();
        let want = if deep == 0 {
            2 + rng.pick(5)
        } else {
            rng.pick(4)
        };
        // Thin walls and gaps now and then.
        let near = rng.of(&[0.3, 1.0, 3.0]);
        for _ in 0..60 {
            if holes.len() == want {
                break;
            }
            let (p, r) = random_profile(rng, 2.0, (0.8 * size).max(2.5));
            let deg = if rng.chance(0.5) {
                0.0
            } else {
                rng.at(0.0, 180.0)
            };
            let by = [0, 1].map(|i| rng.size(lo[i], hi[i]));
            let p = placed(&p, deg, by);
            let all = round(&p, 0.05);
            let few: Vec<_> = all.iter().copied().step_by(5).collect();
            let clear = few.iter().all(|q| inside(&coarse, *q))
                && gap(&few, &coarse) > near
                && holes.iter().all(|h| {
                    gap(&few, &h.3) > near && !inside(&h.3, few[0]) && !inside(&few, h.3[0])
                });
            if clear {
                holes.push((p, r, all, few));
            }
        }
        // This face.
        let list: Vec<Profile> = holes.iter().map(|h| h.0.clone()).collect();
        self.w.cap(outer, &list, z, true);
        self.flats.push((face_id("b-1", self.faces), z));
        self.faces += 1;
        let step = self.dense;
        let n = [0, 1].map(|i| ((hi[i] - lo[i]) / step) as usize);
        for i in 0..=n[0] {
            for j in 0..=n[1] {
                let q = [lo[0] + i as f64 * step, lo[1] + j as f64 * step];
                if inside(&coarse, q)
                    && gap(&[q], &coarse) > 0.02
                    && holes.iter().all(|h| !inside(&h.3, q))
                {
                    self.points.push([q[0], q[1], z]);
                }
            }
        }
        let mut through = Vec::new();
        for (p, round, all, _) in holes {
            let up = rng.chance(if deep == 0 { 0.5 } else { 0.7 });
            // A wall is at least half a millimetre high.
            let up = if z < 1.0 {
                true
            } else {
                up && z + 0.5 < self.top
            };
            let to = if up {
                if rng.chance(0.4) {
                    self.top
                } else {
                    rng.size(z + 0.5, self.top.max(z + 0.6))
                }
            } else if rng.chance(0.25) {
                0.0
            } else {
                rng.size((0.1 * z).max(0.5), z - 0.4)
            };
            let (a, b) = (z.min(to), z.max(to));
            self.w.walls(&p, a, b, up);
            let faces = (0..p.pts.len() as u32)
                .map(|k| face_id("b-1", self.faces + k))
                .collect();
            self.faces += p.pts.len() as u32;
            self.walls.push(Wall {
                faces,
                low: a,
                high: b,
                pocket: !up,
                round,
                profile: p.clone(),
            });
            self.wall_points(&all, a, b);
            if to == 0.0 {
                through.push(p);
            } else {
                through.extend(self.flat(rng, &p, to, deep + 1 + u32::from(up)));
            }
        }
        through
    }

    fn wall_points(&mut self, ring: &[[f64; 2]], a: f64, b: f64) {
        self.points.extend(ring.iter().map(|p| [p[0], p[1], b]));
        let n = ((b - a) / self.dense).ceil() as usize;
        let skip = (self.dense / 0.1).round().max(1.0) as usize;
        for k in 0..n {
            let z = a + (b - a) * k as f64 / n as f64;
            let r = if k == 0 { 1 } else { skip };
            self.points
                .extend(ring.iter().step_by(r).map(|p| [p[0], p[1], z]));
        }
    }
}

/// A plate of up to 60 × 45 × 20 with pockets, islands and bosses. `dense`:
/// how far apart the points on its faces are.
pub fn plate(rng: &mut Rng, dense: f64) -> Known {
    let (w, d) = (rng.size(20.0, 60.0), rng.size(20.0, 45.0));
    let top = 20.0;
    let z = if rng.chance(0.5) {
        top
    } else {
        rng.size(4.0, 19.0)
    };
    let outer = match rng.pick(3) {
        0 => Profile::rounded_rect(0.0, 0.0, w, d, rng.at(1.0, 9.0)),
        _ => Profile::rect(0.0, 0.0, w, d),
    };
    let mut p = Plate {
        w: Writer::new([0.0; 3]),
        faces: 0,
        points: Vec::new(),
        flats: Vec::new(),
        walls: Vec::new(),
        dense,
        top,
    };
    p.w.walls(&outer, 0.0, z, true);
    p.walls.push(Wall {
        faces: (0..outer.pts.len() as u32)
            .map(|k| face_id("b-1", k))
            .collect(),
        low: 0.0,
        high: z,
        pocket: false,
        round: None,
        profile: outer.clone(),
    });
    p.faces = outer.pts.len() as u32;
    let ring = round(&outer, 0.05);
    p.wall_points(&ring, 0.0, z);
    let through = p.flat(rng, &outer, z, 0);
    p.w.cap(&outer, &through, 0.0, false);
    let mut geometry = load(&decimals(&p.w.finish("plate")));
    // The id is `b-1` whatever the file calls it.
    geometry.bodies[0].id = "b-1".into();
    Known {
        name: "plate".into(),
        geometry,
        points: p.points,
        flats: p.flats,
        walls: p.walls,
    }
}

/// STEP wants a point in every number, also in `6e-17`.
pub fn decimals(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for part in text.split_inclusive(['(', ',', ')']) {
        let number = part.trim_end_matches(['(', ',', ')']);
        match number.split_once('e') {
            Some((m, e)) if number.parse::<f64>().is_ok() && !m.contains('.') => {
                out += &format!("{m}.0e{e}{}", &part[number.len()..]);
            }
            _ => out += part,
        }
    }
    out
}

/// Points along a profile of `(radius, z)`, at most `step` apart.
fn along(z0: f64, steps: &[To], step: f64) -> Vec<[f64; 2]> {
    let mut out = vec![[0.0, z0]];
    let mut at = [0.0, z0];
    for s in steps {
        match *s {
            To::Line(r, z) => {
                let n = (libm::hypot(r - at[0], z - at[1]) / step).ceil().max(1.0) as usize;
                out.extend((1..=n).map(|k| {
                    let t = k as f64 / n as f64;
                    [at[0] + t * (r - at[0]), at[1] + t * (z - at[1])]
                }));
                at = [r, z];
            }
            To::Arc { centre, to, ccw } => {
                let ang = |p: [f64; 2]| libm::atan2(p[1] - centre[1], p[0] - centre[0]);
                let r = libm::hypot(at[0] - centre[0], at[1] - centre[1]);
                let turn = if ccw {
                    (ang(to) - ang(at)).rem_euclid(TAU)
                } else {
                    -(ang(at) - ang(to)).rem_euclid(TAU)
                };
                let a = ang(at);
                let n = (r * turn.abs() / step).ceil().max(1.0) as usize;
                out.extend((1..=n).map(|k| {
                    let (s, c) = libm::sincos(a + turn * k as f64 / n as f64);
                    [centre[0] + r * c, centre[1] + r * s]
                }));
                at = to;
            }
        }
    }
    out
}

/// A turned body, its axis upright through `c`, from Z `z0`.
pub fn turned_body(c: [f64; 2], z0: f64, steps: &[To], dense: f64) -> Known {
    let t = turned(c, z0, steps);
    let mut points = Vec::new();
    for [r, z] in along(z0, steps, dense) {
        let n = (TAU * r / dense).ceil().max(1.0) as usize;
        points.extend((0..n).map(|k| {
            let (s, co) = libm::sincos(TAU * k as f64 / n as f64);
            [c[0] + r * co, c[1] + r * s, z]
        }));
    }
    Known {
        name: "turned".into(),
        geometry: t.geometry,
        points,
        flats: Vec::new(),
        walls: Vec::new(),
    }
}

/// A random turned profile up to `h` high and `r` in radius, from `z0`.
pub fn random_turned(rng: &mut Rng, c: [f64; 2], z0: f64, r: f64, h: f64, dense: f64) -> Known {
    let mut steps = Vec::new();
    let r0 = rng.at(0.4, 1.0) * r;
    steps.push(To::Line(r0, z0));
    let mut at = [r0, z0];
    let kind = rng.pick(4);
    let top = z0 + h;
    match kind {
        // A cone, sharp or cut off.
        0 => {
            let end = if rng.chance(0.4) {
                0.0
            } else {
                rng.at(0.1, 0.9) * r0
            };
            steps.push(To::Line(end, top));
            if end > 0.0 {
                steps.push(To::Line(0.0, top));
            }
        }
        // A dome on a cylinder.
        1 => {
            let ball = r0.min(0.9 * h);
            if ball < r0 {
                steps.push(To::Line(r0, top - ball));
                steps.push(To::Line(ball, top - ball));
            } else {
                steps.push(To::Line(r0, top - r0));
            }
            steps.push(To::Arc {
                centre: [0.0, top - ball],
                to: [0.0, top],
                ccw: true,
            });
        }
        // Steps in and out.
        _ => {
            let n = 1 + rng.pick(4);
            for k in 1..=n {
                // Exactly `top` at the end: the last face is level.
                let z = if k == n {
                    top
                } else {
                    z0 + h * k as f64 / n as f64
                };
                let slope = rng.chance(0.4);
                let q = rng.at(0.25, 1.0) * r;
                if slope && (q - at[0]).abs() > 0.05 {
                    steps.push(To::Line(q, z));
                } else {
                    steps.push(To::Line(at[0], z));
                    if k < n && (q - at[0]).abs() > 0.05 {
                        steps.push(To::Line(q, z));
                    }
                }
                at = match steps[steps.len() - 1] {
                    To::Line(r, z) => [r, z],
                    To::Arc { to, .. } => to,
                };
            }
            steps.push(To::Line(0.0, top));
        }
    }
    let mut k = turned_body(c, z0, &steps, dense);
    k.name = format!("turned {steps:?}");
    k
}

/// Points of an upright prism from `z0` to `z1`.
fn prism_points(ring: &[[f64; 2]], z0: f64, z1: f64, dense: f64) -> Vec<[f64; 3]> {
    let p = Profile {
        pts: ring.to_vec(),
        kinds: vec![Kind::Line; ring.len()],
    };
    let mut plate = Plate {
        w: Writer::new([0.0; 3]),
        faces: 0,
        points: Vec::new(),
        flats: Vec::new(),
        walls: Vec::new(),
        dense,
        top: z1,
    };
    let edge = round(&p, 0.05);
    plate.wall_points(&edge, z0, z1);
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in ring {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let n = [0, 1].map(|i| ((hi[i] - lo[i]) / dense) as usize);
    for i in 0..=n[0] {
        for j in 0..=n[1] {
            let q = [lo[0] + i as f64 * dense, lo[1] + j as f64 * dense];
            if inside(ring, q) {
                plate.points.push([q[0], q[1], z1]);
                plate.points.push([q[0], q[1], z0]);
            }
        }
    }
    plate.points
}

/// A random convex outline of up to `r` about `c`.
pub fn random_ring(rng: &mut Rng, c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    if rng.chance(0.4) {
        let (w, h) = (rng.at(0.1, 1.4) * r, rng.at(0.1, 1.4) * r);
        let deg = if rng.chance(0.5) {
            0.0
        } else {
            rng.at(0.0, 180.0)
        };
        return Prism::block(c, w, h, deg, 1.0).outline;
    }
    let n = 3 + rng.pick(5);
    let turn = rng.at(0.0, TAU);
    (0..n)
        .map(|k| {
            let (s, co) = libm::sincos(turn + TAU * (k as f64 + rng.at(-0.35, 0.35)) / n as f64);
            [c[0] + r * co, c[1] + r * s]
        })
        .collect()
}

/// A slab with prisms and turned bodies on it or in it, each its own body.
pub fn bodies(rng: &mut Rng, dense: f64) -> Known {
    let (w, d) = (rng.size(25.0, 60.0), rng.size(20.0, 45.0));
    let base = rng.size(1.0, 8.0);
    let slab = vec![[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]];
    let mut out = Known {
        name: "bodies".into(),
        geometry: SetupGeometry { bodies: vec![] },
        points: prism_points(&slab, 0.0, base, dense),
        flats: Vec::new(),
        walls: Vec::new(),
    };
    let add = |out: &mut Known, mut g: SetupGeometry| {
        for b in &mut g.bodies {
            b.id = format!("b-{}", out.geometry.bodies.len() + 1);
            out.geometry.bodies.push(b.clone());
        }
    };
    add(
        &mut out,
        super::prisms::Prisms(vec![Prism::new(&slab, base)]).geometry(),
    );
    for _ in 0..1 + rng.pick(5) {
        let c = [rng.size(0.0, w), rng.size(0.0, d)];
        let r = rng.at(1.0, 12.0);
        if rng.chance(0.5) {
            let ring = random_ring(rng, c, r);
            let top = rng.size(base + 0.2, 20.0);
            out.points.extend(prism_points(&ring, 0.0, top, dense));
            add(
                &mut out,
                super::prisms::Prisms(vec![Prism::new(&ring, top)]).geometry(),
            );
        } else {
            let z = if rng.chance(0.6) {
                base
            } else {
                rng.at(0.0, base)
            };
            let h = rng.size(1.0, 20.0 - z);
            let t = random_turned(rng, c, z, r, h, dense);
            out.name = format!("{} + {} at {c:?}", out.name, t.name);
            out.points.extend(t.points);
            add(&mut out, t.geometry);
        }
    }
    out
}

/// A body of triangles.
pub fn mesh_body(name: &str, positions: Vec<Point3>, tris: Vec<[u32; 3]>) -> SetupGeometry {
    let (neighbours, _) = adjacency(&tris);
    let m = MeshBody {
        name: name.into(),
        tol_model: 1e-4,
        positions,
        tris,
        neighbours,
    };
    let bodies = to_breps(&m)
        .into_iter()
        .enumerate()
        .map(|(i, mut b)| {
            fluut_topo::pcurve::compute(&mut b);
            SetupBody {
                id: format!("b-{}", i + 1),
                geom: BodyGeom::Brep(b),
            }
        })
        .collect();
    SetupGeometry { bodies }
}

/// A closed mesh whose top is a height field of `nx` × `ny` cells of `h` mm:
/// hills, terraces and steep steps.
pub fn terrain(rng: &mut Rng, nx: usize, ny: usize, h: f64, dense: f64) -> Known {
    let hills: Vec<[f64; 5]> = (0..2 + rng.pick(4))
        .map(|_| {
            [
                rng.at(0.0, nx as f64 * h),
                rng.at(0.0, ny as f64 * h),
                rng.at(2.0, 10.0),
                rng.at(-6.0, 10.0),
                rng.at(0.0, 2.0).floor(),
            ]
        })
        .collect();
    let base = 8.0;
    let mut pos = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (i as f64 * h, j as f64 * h);
            let mut z: f64 = base;
            for [cx, cy, r, up, sharp] in &hills {
                let d = libm::hypot(x - cx, y - cy) / r;
                z += if *sharp > 0.0 {
                    if d < 1.0 { *up } else { 0.0 }
                } else {
                    up * libm::exp(-d * d)
                };
            }
            pos.push(Point3::new(x, y, z.clamp(1.0, 20.0)));
        }
    }
    let top = |i: usize, j: usize| (j * (nx + 1) + i) as u32;
    let mut tris = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (top(i, j), top(i + 1, j), top(i + 1, j + 1), top(i, j + 1));
            tris.extend([[a, b, c], [a, c, d]]);
        }
    }
    // The sides as upright strips: a fan would fold over a valley.
    let mut border: Vec<u32> = (0..nx).map(|i| top(i, 0)).collect();
    border.extend((0..ny).map(|j| top(nx, j)));
    border.extend((1..=nx).rev().map(|i| top(i, ny)));
    border.extend((1..=ny).rev().map(|j| top(0, j)));
    let low = pos.len() as u32;
    let n = border.len() as u32;
    for &k in &border {
        let p = pos[k as usize];
        pos.push(Point3::new(p.x(), p.y(), 0.0));
    }
    let mid = pos.len() as u32;
    pos.push(Point3::new(0.5 * nx as f64 * h, 0.5 * ny as f64 * h, 0.0));
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (border[i as usize], border[j as usize]);
        tris.extend([
            [low + i, low + j, b],
            [low + i, b, a],
            [mid, low + j, low + i],
        ]);
    }
    let points = on_triangles(&pos, &tris, dense);
    Known {
        name: "terrain".into(),
        geometry: mesh_body("terrain", pos, tris),
        points,
        flats: Vec::new(),
        walls: Vec::new(),
    }
}

/// Points on every triangle, at most about `dense` apart.
pub fn on_triangles(pos: &[Point3], tris: &[[u32; 3]], dense: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for t in tris {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let l = a.distance(b).max(b.distance(c)).max(c.distance(a));
        let n = (l / dense).ceil().max(1.0) as usize;
        for i in 0..=n {
            for j in 0..=n - i {
                let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                let p = a + (b - a) * u + (c - a) * v;
                out.push([p.x(), p.y(), p.z()]);
            }
        }
    }
    out
}

/// The prisms and slab of [`bodies`] as closed shells of triangles in one
/// mesh.
pub fn mesh_blocks(rng: &mut Rng, dense: f64) -> Known {
    let (w, d) = (rng.size(25.0, 50.0), rng.size(20.0, 40.0));
    let base = rng.size(1.0, 8.0);
    let mut pos: Vec<Point3> = Vec::new();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let mut points = Vec::new();
    let mut add = |ring: &[[f64; 2]], z1: f64| {
        let n = ring.len() as u32;
        let k = pos.len() as u32;
        for z in [0.0, z1] {
            pos.extend(ring.iter().map(|p| Point3::new(p[0], p[1], z)));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            tris.extend([[k + i, k + j, k + n + j], [k + i, k + n + j, k + n + i]]);
        }
        for i in 1..n - 1 {
            tris.extend([[k, k + i + 1, k + i], [k + n, k + n + i, k + n + i + 1]]);
        }
        points.extend(prism_points(ring, 0.0, z1, dense));
    };
    add(&[[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]], base);
    for _ in 0..1 + rng.pick(4) {
        let c = [rng.at(3.0, w - 3.0), rng.at(3.0, d - 3.0)];
        let r = rng.at(1.0, 9.0);
        let ring = random_ring(rng, c, r);
        let top = rng.size(base + 0.2, 20.0);
        add(&ring, top);
    }
    Known {
        name: "mesh of blocks".into(),
        geometry: mesh_body("blocks", pos, tris),
        points,
        flats: Vec::new(),
        walls: Vec::new(),
    }
}

/// A shaft along X of up to `n` lengths, each its own body and as a rule
/// about the axis: bars of any outline, thin blades, turned ones.
pub fn bar(rng: &mut Rng, n: usize, dense: f64) -> Known {
    let mut out = Known {
        name: "bar".into(),
        geometry: SetupGeometry { bodies: vec![] },
        points: Vec::new(),
        flats: Vec::new(),
        walls: Vec::new(),
    };
    let mut x = 0.0;
    for _ in 0..1 + rng.pick(n) {
        let long = rng.size(0.5, 20.0);
        let c = if rng.chance(0.7) {
            [0.0; 2]
        } else {
            [rng.at(-3.0, 3.0), rng.at(-3.0, 3.0)]
        };
        let (what, geometry, points) = match rng.pick(5) {
            0 => {
                let r = rng.size(3.0, 15.0);
                let t = random_turned(rng, [0.0; 2], 0.0, r, long, dense);
                (t.name, t.geometry, t.points)
            }
            k => {
                let ring = match k {
                    1 => {
                        let half = rng.size(3.0, 10.0);
                        Prism::block([0.0; 2], 2.0 * half, 2.0 * half, 0.0, 1.0).outline
                    }
                    2 => {
                        let (w, t) = (rng.size(8.0, 28.0), rng.at(0.3, 2.0));
                        let by = [rng.at(-2.0, 2.0), rng.at(-2.0, 2.0)];
                        Prism::block(by, w, t, rng.at(0.0, 180.0), 1.0).outline
                    }
                    _ => {
                        let r = rng.at(3.0, 14.0);
                        random_ring(rng, c, r)
                    }
                };
                let g = super::prisms::Prisms(vec![Prism::new(&ring, long)]).geometry();
                (
                    format!("{ring:.3?}"),
                    g,
                    prism_points(&ring, 0.0, long, dense),
                )
            }
        };
        out.name = format!("{}, {long:.3} of {what}", out.name);
        lay(&mut out, &geometry, &points, x);
        x += long;
    }
    out
}

/// Lays the upright length `g` with its points down along X from `x` on,
/// about the axis X, and adds it to `out`: its Z goes to X, its X to Z.
fn lay(out: &mut Known, g: &SetupGeometry, points: &[[f64; 3]], x: f64) {
    let m = glam::DMat3::from_cols(glam::DVec3::Z, -glam::DVec3::Y, glam::DVec3::X);
    let to = Affine::from_mat3_translation(m, Vec3::new(x, 0.0, 0.0));
    let g = SetupGeometry::transformed(&g.bodies, &to).unwrap();
    for mut b in g.bodies {
        b.id = format!("b-{}", out.geometry.bodies.len() + 1);
        out.geometry.bodies.push(b);
    }
    (out.points).extend(points.iter().map(|p| [p[2] + x, -p[1], p[0]]));
}

/// A shaft along X of prisms with the outlines and lengths `of`, each from
/// where the one before it ends. The first coordinate of an outline is
/// upwards at A = 0.
pub fn shaft_of(of: &[(&[[f64; 2]], f64)], dense: f64) -> Known {
    let mut out = Known {
        name: "shaft".into(),
        geometry: SetupGeometry { bodies: vec![] },
        points: Vec::new(),
        flats: Vec::new(),
        walls: Vec::new(),
    };
    let mut x = 0.0;
    for (ring, long) in of {
        let g = super::prisms::Prisms(vec![Prism::new(ring, *long)]).geometry();
        lay(&mut out, &g, &prism_points(ring, 0.0, *long, dense), x);
        x += long;
    }
    out
}

/// The upright part `k` laid down along X from 0, about the axis X.
pub fn lying(k: &Known) -> Known {
    let mut out = Known {
        name: format!("{} lying", k.name),
        geometry: SetupGeometry { bodies: vec![] },
        points: Vec::new(),
        flats: Vec::new(),
        walls: Vec::new(),
    };
    lay(&mut out, &k.geometry, &k.points, 0.0);
    out
}

/// A closed outline of straight lines about `c`, up to `r` from it, that can
/// be seen as a whole from `c`: a star, a gear, a polygon, a round shape in
/// short lines.
fn star(rng: &mut Rng, c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    let (n, low) = match rng.pick(4) {
        0 => (2 * (3 + rng.pick(5)), rng.at(0.25, 0.9)),
        1 => (3 + rng.pick(5), 1.0),
        2 => (120, 1.0),
        _ => (5 + rng.pick(20), 0.0),
    };
    let turn = rng.of(&[0.0, 0.3, 1.1]);
    (0..n)
        .map(|k| {
            let q = match low {
                0.0 => rng.at(0.3, 1.0),
                l if k % 2 == 1 => l,
                _ => 1.0,
            };
            let (s, co) = libm::sincos(turn + TAU * k as f64 / n as f64);
            [c[0] + q * r * co, c[1] + q * r * s]
        })
        .collect()
}

/// The top of a sign: a slab with closed curves on it, some with a second
/// one inside. Each curve is a wire body, named by `faces` of a wall, and
/// its `pocket` says that it is not inside another. The points are the
/// curves and the top outside the shapes.
pub fn sign(rng: &mut Rng, dense: f64) -> Known {
    let (w, d, z) = (60.0, 44.0, 10.0);
    let slab = vec![[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]];
    let mut out = Known {
        name: "sign".into(),
        geometry: super::prisms::Prisms(vec![Prism::new(&slab, z)]).geometry(),
        points: vec![[0.0; 3], [w, d, 0.0]],
        flats: Vec::new(),
        walls: Vec::new(),
    };
    out.geometry.bodies[0].id = "b-1".into();
    for c in [[12.0, 11.0], [36.0, 11.0], [12.0, 33.0], [40.0, 32.0]] {
        if !out.walls.is_empty() && rng.chance(0.3) {
            continue;
        }
        let ring = {
            let r = rng.at(1.0, 9.0);
            star(rng, c, r)
        };
        let mut rings = vec![ring.clone()];
        if rng.chance(0.4) {
            let f = rng.at(0.2, 0.85);
            let at = |p: &[f64; 2]| [c[0] + f * (p[0] - c[0]), c[1] + f * (p[1] - c[1])];
            rings.push(ring.iter().map(at).collect());
        }
        for (i, ring) in rings.into_iter().enumerate() {
            let mut line: Vec<_> = ring.iter().map(|p| [p[0], p[1], z]).collect();
            if rng.chance(0.5) {
                line.reverse();
            }
            line.push(line[0]);
            let mut body = super::cam::wire(&line).bodies.remove(0);
            body.id = format!("b-w{}", out.walls.len());
            out.walls.push(Wall {
                faces: vec![body.id.clone()],
                low: z,
                high: z,
                pocket: i == 0,
                round: None,
                profile: Profile {
                    kinds: vec![Kind::Line; ring.len()],
                    pts: ring,
                },
            });
            out.geometry.bodies.push(body);
        }
    }
    for w in &out.walls {
        (out.points).extend(round(&w.profile, 0.05).iter().map(|p| [p[0], p[1], z]));
    }
    for i in 0..=(w / dense) as usize {
        for j in 0..=(d / dense) as usize {
            let q = [i as f64 * dense, j as f64 * dense];
            let n = (out.walls.iter()).filter(|w| inside(&w.profile.pts, q));
            if n.count() % 2 == 0 {
                out.points.push([q[0], q[1], z]);
            }
        }
    }
    out
}
