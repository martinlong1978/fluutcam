// SPDX-License-Identifier: MIT OR Apache-2.0

//! Radial drops and rotary output for `rotary` Setups (spec 04 §4.7, D09
//! §5).
//!
//! In the work frame W the rotary axis is X. The tool stands at machine
//! (x, 0, r) with A = θ and touches the part point (x, r·sin θ, r·cos θ):
//! the part turned by R_x(θ) brings that direction to +Z. The radial drop
//! at (x, θ) is therefore the vertical S2 drop at (x, 0) on the bodies
//! turned by θ. Turned query geometries are built once per angle and kept.

use crate::between::{Look, Reach};
use crate::blind::QueryError;
use crate::collision::Over;
use crate::cutter::Cutter;
use crate::geometry::SetupGeometry;
use crate::monitor::Steps;
use crate::moves::Mv;
use crate::surface::{FaceSets, SurfaceQuery};
use fluut_geom::{Affine, Point3, Surface, Vec3};
use fluut_model::resolve::RetractPolicy;
use fluut_path::{AxisPos, Pass, PassKind, Segment};
use glam::DMat3;
use rayon::prelude::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// R_x(θ): turns the direction (0, sin θ, cos θ) to +Z.
pub fn turn_x(theta: f64) -> Affine {
    let (s, c) = libm::sincos(theta);
    let m = DMat3::from_cols(
        glam::DVec3::new(1.0, 0.0, 0.0),
        glam::DVec3::new(0.0, c, s),
        glam::DVec3::new(0.0, -s, c),
    );
    Affine::from_mat3_translation(m, Vec3::ZERO)
}

/// How much wider than asked a band in Y counts, mm: far more than the
/// rounding of a turned point (about 1e-13 of its radius and of A in
/// turns).
pub(crate) const BAND_EPS: f64 = 1e-9;

/// The highest a point can be that is at most `r` from the rotary axis, at
/// an angle from `p0` to `p1` from the top (radians, `p0 <= p1`: the
/// point's angle less A) and at machine Y from `y0` to `y1`; 0 when only
/// points level with the axis or below it are, or none.
///
/// The point at distance `s` and angle `φ` is at Y `s·sin φ`, Z `s·cos φ`.
/// Take `φ` from 0 to 90° and the band `lo ≤ s·sin φ ≤ hi` (the other side
/// is its mirror image). Then `Z ≤ min(r, hi / sin φ)·cos φ`, which only
/// falls as `φ` grows, and `s ≤ r` leaves only `sin φ ≥ lo / r`: the
/// highest is at the smallest such `φ` of the range. Exact but for
/// [`BAND_EPS`].
pub(crate) fn sector_top(r: f64, (p0, p1): (f64, f64), (y0, y1): (f64, f64)) -> f64 {
    let (y0, y1) = (y0 - BAND_EPS, y1 + BAND_EPS);
    let side = |f0: f64, f1: f64, lo: f64, hi: f64| -> f64 {
        let (f0, f1, lo) = (f0.max(0.0), f1.min(FRAC_PI_2), lo.max(0.0));
        if f0 > f1 || hi < 0.0 || lo > r {
            return 0.0;
        }
        let f = if lo > 0.0 {
            f0.max(libm::asin(lo / r))
        } else {
            f0
        };
        if f > f1 {
            return 0.0;
        }
        let (s, c) = libm::sincos(f);
        let reach = if r * s > hi { hi / s } else { r };
        (reach * c).max(0.0)
    };
    if p1 - p0 >= TAU {
        return side(0.0, PI, y0, y1).max(side(0.0, PI, -y1, -y0));
    }
    // Shifted by whole turns so that its middle is in (−π, π]: then the top
    // is at −2π, 0 or 2π.
    let k = ((0.5 * (p0 + p1) + PI) / TAU).floor() * TAU;
    let (p0, p1) = (p0 - k, p1 - k);
    let mut top = 0.0f64;
    for t in [-TAU, 0.0, TAU] {
        top = top
            .max(side(p0 - t, p1 - t, y0, y1))
            .max(side(t - p1, t - p0, -y1, -y0));
    }
    top
}

/// Number of equal angle steps over a turn so that a chord at radius `r`
/// stays within `tol` (spec 04 §4.7.4: r·(1 − cos(Δθ/2)) ≤ tol/2).
/// Callers refine between samples where the drop leaves the chord.
pub fn grid_count(r: f64, tol: f64) -> usize {
    let r = r.max(tol);
    let d = 2.0 * libm::acos((1.0 - 0.5 * tol / r).clamp(-1.0, 1.0));
    ((TAU / d.max(1e-6)).ceil() as usize).clamp(16, 20_000)
}

/// The bodies turned to a list of angles.
#[derive(Debug)]
pub struct Turned {
    pub angles: Vec<f64>,
    pub geoms: Vec<SetupGeometry>,
}

impl Turned {
    pub fn new(g: &SetupGeometry, angles: Vec<f64>) -> Result<Turned, String> {
        Turned::with_steps(g, angles, None)
    }

    /// As [`Turned::new`], in parallel, one step of `steps` per angle.
    pub fn with_steps(
        g: &SetupGeometry,
        angles: Vec<f64>,
        steps: Option<&Steps>,
    ) -> Result<Turned, String> {
        let geoms = angles
            .par_iter()
            .map(|&t| {
                let r = SetupGeometry::transformed(&g.bodies, &turn_x(t));
                if let Some(s) = steps {
                    s.tick();
                }
                r
            })
            .collect::<Result<_, _>>()?;
        Ok(Turned { angles, geoms })
    }

    /// `n` equal steps over a turn, from θ = 0.
    pub fn grid(g: &SetupGeometry, n: usize) -> Result<Turned, String> {
        Turned::new(g, (0..n).map(|k| TAU * k as f64 / n as f64).collect())
    }
}

/// Fine angles per step of the grid: the refinement between two grid
/// angles halves the step at most six times ([`FINE`] = 2⁶).
pub const FINE: usize = 64;

/// `e` on bodies turned by `angle`, with places on the bodies as they were.
fn turned_back(e: QueryError, angle: f64) -> QueryError {
    match e {
        QueryError::Blind(b) => QueryError::Blind(b.moved(&turn_x(-angle))),
        e => e,
    }
}

/// Radial drop queries on turned geometry.
#[derive(Debug)]
pub struct Radial<'a> {
    qs: Vec<SurfaceQuery<'a>>,
    /// The untouched bodies, for drops at angles off the grid.
    base: Option<&'a SetupGeometry>,
    sets: FaceSets,
    cutter: Cutter,
    stl: f64,
}

impl<'a> Radial<'a> {
    /// # Errors
    /// As [`SurfaceQuery::new`], with places on the bodies before they are
    /// turned.
    pub fn new(
        t: &'a Turned,
        sets: &FaceSets,
        cutter: Cutter,
        stl: f64,
    ) -> Result<Radial<'a>, QueryError> {
        Radial::with_steps(t, sets, cutter, stl, None)
    }

    /// As [`Radial::new`], in parallel, one step of `steps` per angle.
    pub fn with_steps(
        t: &'a Turned,
        sets: &FaceSets,
        cutter: Cutter,
        stl: f64,
        steps: Option<&Steps>,
    ) -> Result<Radial<'a>, QueryError> {
        let qs: Vec<Result<_, QueryError>> = t
            .geoms
            .par_iter()
            .zip(&t.angles)
            .map(|(g, &angle)| {
                let q = SurfaceQuery::new(g, sets, cutter, stl).map_err(|e| turned_back(e, angle));
                if let Some(s) = steps {
                    s.tick();
                }
                q
            })
            .collect();
        // Not from the threads: the first error is the same on every run.
        let qs = qs.into_iter().collect::<Result<_, _>>()?;
        Ok(Radial {
            qs,
            base: None,
            sets: sets.clone(),
            cutter,
            stl,
        })
    }

    /// Allows [`Radial::drop_at`] on the bodies `g` (untouched).
    pub fn with_base(mut self, g: &'a SetupGeometry) -> Radial<'a> {
        self.base = Some(g);
        self
    }

    /// The query at any angle `theta` (radians), built for it alone.
    /// `None` without a base. Stops the calculation at a face it cannot see
    /// ([`crate::blind::BlindFaces::raise`]).
    fn query_at(&self, theta: f64) -> Option<SurfaceQuery<'static>> {
        let g = SetupGeometry::transformed(&self.base?.bodies, &turn_x(theta)).ok()?;
        match SurfaceQuery::new(&g, &self.sets, self.cutter, self.stl) {
            Ok(q) => Some(q.into_owned()),
            // The cutter was valid for the grid.
            Err(QueryError::Cutter) => None,
            Err(QueryError::Blind(b)) => b.moved(&turn_x(-theta)).raise(),
        }
    }

    /// The CL radius at `x` and any angle `theta` (radians); builds the
    /// turned query for this one drop. `None` without a base.
    pub fn drop_at(&self, theta: f64, x: f64) -> Option<f64> {
        self.query_at(theta)?.drop(x, 0.0).map(|h| h.tip)
    }

    /// Drops at the fine angles between two grid angles ([`FINE`] per grid
    /// step), each turned query built once and kept while the result lives
    /// (a refinement that comes back to the same angle on every turn of a
    /// spiral, or every ring, builds it once, not once per drop). The
    /// grid must be `self.len()` equal angles from 0. Before it builds a
    /// query it stops if `steps` was cancelled.
    pub fn fine<'r>(&'r self, steps: Option<&'r Steps<'r>>) -> FineDrops<'r, 'a> {
        FineDrops {
            radial: self,
            steps,
            qs: std::collections::BTreeMap::new(),
            other: None,
        }
    }

    pub fn len(&self) -> usize {
        self.qs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.qs.is_empty()
    }

    /// The query of angle `k`.
    pub(crate) fn query(&self, k: usize) -> &SurfaceQuery<'a> {
        &self.qs[k % self.qs.len()]
    }

    /// The radius of the part by X. The angles must be equal steps over a
    /// turn.
    pub(crate) fn reach(&self) -> Reach {
        Reach::new(&self.qs)
    }

    /// The CL radius (tool tip) at `x` on angle `k`, with the stock to
    /// leave; `None` when nothing is under the tool.
    pub fn drop(&self, k: usize, x: f64) -> Option<f64> {
        self.qs[k % self.qs.len()].drop(x, 0.0).map(|h| h.tip)
    }
}

/// Drops of a [`Radial`] at fine angles, with the queries built so far.
#[derive(Debug)]
pub struct FineDrops<'r, 'a> {
    radial: &'r Radial<'a>,
    steps: Option<&'r Steps<'r>>,
    /// By fine angle index (`FINE` per grid step); `None` where the base
    /// is missing.
    qs: std::collections::BTreeMap<usize, Option<SurfaceQuery<'static>>>,
    /// The last query off the fine angles, by the angle's bits.
    other: Option<(u64, Option<SurfaceQuery<'static>>)>,
}

impl FineDrops<'_, '_> {
    /// Fine-angle queries built so far.
    pub fn built(&self) -> usize {
        self.qs.len()
    }

    /// The CL radius at `x` and A = `deg` degrees ([`Look::at`]). `None`
    /// when nothing is under the tool.
    pub fn drop(&mut self, deg: f64, x: f64) -> Option<f64> {
        self.at(deg)?.drop(x, 0.0).map(|h| h.tip)
    }
}

impl Look for FineDrops<'_, '_> {
    /// On a grid angle, the grid's query; on a fine angle, its kept query;
    /// elsewhere, a query built for this angle, kept until the next such
    /// one. `None` without a base.
    fn at(&mut self, deg: f64) -> Option<&SurfaceQuery<'_>> {
        let r = self.radial;
        let n = r.qs.len();
        let steps = (n * FINE) as f64;
        let f = deg.rem_euclid(360.0) / 360.0 * steps;
        let i = f.round();
        let st = self.steps;
        let check = || {
            if let Some(s) = st {
                s.check();
            }
        };
        if (f - i).abs() > 1e-6 {
            if self.other.as_ref().is_none_or(|o| o.0 != deg.to_bits()) {
                check();
                self.other = Some((deg.to_bits(), r.query_at(deg.to_radians())));
            }
            return self.other.as_ref()?.1.as_ref();
        }
        let i = (i as usize) % (n * FINE);
        if i.is_multiple_of(FINE) {
            return Some(&r.qs[i / FINE]);
        }
        self.qs
            .entry(i)
            .or_insert_with(|| {
                check();
                r.query_at(TAU * i as f64 / steps)
            })
            .as_ref()
    }
}

/// Radius and X extent of a face from edge samples. Planes normal to X
/// (shaft ends) give none; planes parallel to X add their distance to the
/// axis (D15b §1.3).
pub fn face_extent(b: &fluut_topo::BrepBody, f: u32, tol: f64) -> Option<(f64, f64, f64, f64)> {
    let face = &b.faces[f as usize];
    let s = &b.surfaces[face.surface as usize];
    if let Surface::Plane { frame } = s
        && frame.z.get().x().abs() > 1.0 - 1e-9
    {
        return None;
    }
    let bb = b.face_box(f, tol);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &l in &face.loops {
        for &c in &b.loops[l as usize].coedges {
            for p in b.edge_points(b.coedges[c as usize].edge, tol) {
                let r = libm::hypot(p.y(), p.z());
                lo = lo.min(r);
                hi = hi.max(r);
            }
        }
    }
    if let Surface::Plane { frame } = s
        && frame.z.get().x().abs() < 1e-9
    {
        let o = frame.origin;
        let n = frame.z.get();
        lo = lo.min((o.y() * n.y() + o.z() * n.z()).abs());
    }
    (lo <= hi).then_some((lo, hi, bb.min.x(), bb.max.x()))
}

/// The radius range of the faces of `g` (D15b §1.3 `model_top`,
/// `model_bottom`), from [`face_extent`].
pub fn radius_range(g: &SetupGeometry, tol: f64) -> Option<(f64, f64)> {
    let mut out: Option<(f64, f64)> = None;
    for b in &g.bodies {
        let crate::geometry::BodyGeom::Brep(body) = &b.geom else {
            continue;
        };
        for f in 0..body.faces.len() as u32 {
            if let Some((lo, hi, _, _)) = face_extent(body, f, tol) {
                out = Some(out.map_or((lo, hi), |(a, c)| (a.min(lo), c.max(hi))));
            }
        }
    }
    out
}

/// A rotary position: X, CL radius and A in degrees.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct RPos {
    pub x: f64,
    pub r: f64,
    pub a: f64,
}

impl RPos {
    pub fn new(x: f64, r: f64, a: f64) -> RPos {
        RPos { x, r, a }
    }

    fn of(p: &AxisPos) -> RPos {
        RPos {
            x: p.xyz.x(),
            r: p.xyz.z(),
            a: p.a.unwrap_or(0.0),
        }
    }

    fn axis(self) -> AxisPos {
        AxisPos {
            xyz: Point3::new(self.x, 0.0, self.r),
            a: Some(self.a),
            b: None,
        }
    }
}

/// How the toolpath moves between cuts (D15b §1.3: heights are radii).
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct RLinks {
    pub clearance: f64,
    pub retract: f64,
    pub feed: f64,
    /// How high the tool lifts between cuts; `full`: to the clearance.
    pub lift: RetractPolicy,
    /// The distance that rapids keep over the part and the stock.
    pub safety: f64,
}

/// Builds rotary passes: cuts at fixed A as lines, A changes as rotary
/// segments with their CL radius (spec 04 §4.7.5).
#[derive(Debug)]
pub struct RotOut<'w> {
    tol: f32,
    links: RLinks,
    passes: Vec<Pass>,
    segs: Vec<Segment>,
    kind: PassKind,
    cur: Option<AxisPos>,
    /// What the moves between the cuts go over, less the first `carved`
    /// passes; `None`: they go at the retract radius.
    over: Option<Over<'w>>,
    carved: usize,
}

/// Radii within this are the same (the coaxial fast path, spec 04 §4.7.3).
const SAME_R: f64 = 1e-7;

impl<'w> RotOut<'w> {
    pub fn new(tol: f64, links: RLinks) -> RotOut<'w> {
        RotOut {
            tol: tol as f32,
            links,
            passes: Vec::new(),
            segs: Vec::new(),
            kind: PassKind::Link,
            cur: None,
            over: None,
            carved: 0,
        }
    }

    /// Lets the moves between the cuts go as low as `over` shows them to be
    /// free (D09 §5.6).
    pub(crate) fn low_over(mut self, over: Option<Over<'w>>) -> RotOut<'w> {
        self.over = over;
        self
    }

    pub fn cur(&self) -> Option<RPos> {
        self.cur.as_ref().map(RPos::of)
    }

    fn pass(&mut self, kind: PassKind) {
        if kind != self.kind && !self.segs.is_empty() {
            let segs = std::mem::take(&mut self.segs);
            self.passes.push(Pass::new(self.kind, segs));
        }
        self.kind = kind;
    }

    /// A move to `p`: a line when A is fixed, else a rotary segment at the
    /// larger radius.
    pub fn to(&mut self, p: RPos, mv: Mv) {
        let b = p.axis();
        let Some(a) = self.cur else {
            self.cur = Some(b);
            return;
        };
        if a.same_bits(&b) {
            return;
        }
        let m = mv.info(self.tol);
        let seg = if a.a == b.a {
            Segment::Line { a, b, m }
        } else {
            Segment::Rotary {
                a,
                b,
                radius: a.xyz.z().max(b.xyz.z()),
                m,
            }
        };
        self.segs.push(seg);
        self.cur = Some(b);
    }

    /// Moves to the start of a cut at `p` from wherever the tool is: up,
    /// across, down in rapid and then a plunge (D09 §5.6).
    ///
    /// - **Up** to the retract radius, or with `full` to the clearance. With
    ///   `minimum` and `stay_down` only to the safety distance over what the
    ///   way across is shown to need ([`Over::need`]), if that is lower. With
    ///   `stay_down` the tool does not lift at all where the way is free at
    ///   the radius it is at.
    /// - **Down** in rapid to the safety distance over what is left at `p`,
    ///   and never past the feed radius.
    pub fn approach(&mut self, p: RPos) {
        self.pass(PassKind::Link);
        let l = self.links;
        let to = p.axis();
        if let Some(o) = &mut self.over {
            o.carve(&self.passes[self.carved..]);
            self.carved = self.passes.len();
        }
        let need = |a: &AxisPos| self.over.as_ref().map(|o| o.need(a, &to));
        let left = need(&to);
        if let Some(c) = self.cur {
            let (from, across) = (c.xyz.z(), need(&c));
            let low = from.max(p.r);
            let high = match l.lift {
                RetractPolicy::Full => l.clearance,
                RetractPolicy::Minimum | RetractPolicy::StayDown => l.retract,
            }
            .max(low);
            let here = RPos::of(&c);
            let straight = c.xyz.x() == p.x && c.a == to.a;
            match (l.lift, across) {
                (RetractPolicy::Minimum | RetractPolicy::StayDown, Some(_)) if straight => {}
                (RetractPolicy::StayDown, Some(n)) if n <= low + f64::from(self.tol) => {
                    let r = low.max(n);
                    self.to(RPos { r, ..here }, Mv::Link);
                    self.to(RPos { r, ..p }, Mv::Link);
                }
                (RetractPolicy::Minimum | RetractPolicy::StayDown, Some(n)) => {
                    let r = (n.max(low) + l.safety).min(high);
                    self.to(RPos { r, ..here }, Mv::Retract);
                    self.to(RPos { r, ..p }, Mv::Rapid);
                }
                _ => {
                    self.to(RPos { r: high, ..here }, Mv::Retract);
                    self.to(RPos { r: high, ..p }, Mv::Rapid);
                }
            }
        } else {
            self.to(
                RPos {
                    r: l.clearance,
                    ..p
                },
                Mv::Rapid,
            );
        }
        let feed = match left {
            Some(n) => l.feed.min(n.max(p.r) + l.safety),
            None => l.feed,
        }
        .max(p.r);
        if self.cur().is_some_and(|c| c.r > feed) {
            self.to(RPos { r: feed, ..p }, Mv::Rapid);
        }
        self.to(p, Mv::Plunge);
    }

    /// A cut through `pts` (the tool is at `pts[0]`). Runs of samples at
    /// one radius whose X is linear in A become one rotary segment.
    pub fn cut(&mut self, pts: &[RPos]) {
        self.pass(PassKind::Cut);
        let mut i = 0;
        while i + 1 < pts.len() {
            let p0 = pts[i];
            let mut j = i + 1;
            if pts[j].a != p0.a {
                let rate = (pts[j].x - p0.x) / (pts[j].a - p0.a);
                while j + 1 < pts.len() {
                    let q = pts[j + 1];
                    let same_r = (q.r - p0.r).abs() <= SAME_R;
                    let monotone = (q.a - pts[j].a) * (pts[j].a - p0.a) > 0.0;
                    let linear = (p0.x + rate * (q.a - p0.a) - q.x).abs() <= 1e-9;
                    if !(same_r && monotone && linear && (pts[j].r - p0.r).abs() <= SAME_R) {
                        break;
                    }
                    j += 1;
                }
            }
            let end = pts[j];
            let end = if (end.r - p0.r).abs() <= SAME_R {
                RPos { r: p0.r, ..end }
            } else {
                end
            };
            self.to(end, Mv::Cut);
            i = j;
        }
    }

    /// A move along the cut that stays down (a ring link).
    pub fn link_down(&mut self, p: RPos) {
        self.pass(PassKind::Cut);
        self.to(p, Mv::Link);
    }

    /// A radial descent while A turns: from the current position to `p`.
    pub fn ramp(&mut self, p: RPos) {
        self.pass(PassKind::Ramp);
        self.to(p, Mv::Ramp);
    }

    /// Up to the clearance and the passes.
    pub fn finish(mut self) -> Vec<Pass> {
        if let Some(c) = self.cur() {
            self.pass(PassKind::Retract);
            if c.r < self.links.clearance {
                self.to(
                    RPos {
                        r: self.links.clearance,
                        ..c
                    },
                    Mv::Retract,
                );
            }
        }
        self.pass(PassKind::Link);
        self.passes
    }
}
