// SPDX-License-Identifier: MIT OR Apache-2.0

//! "Show fit" (D19 §7.1): the two halves of an inlay as the simulation left
//! them, put together.
//!
//! The plug is turned over and lies in the pocket with its face `pocket_depth
//! − glue_gap` below the surface, as it is made for. At each place the gap is
//! what is free between the two, in depth; across a V wall it is `tan α`
//! times that. A gap below 0 is an overlap: the wood of both halves is there.
//!
//! Only places up to the border are compared. Beyond it the plug's sheet has
//! its full height, and has to be cut off before the halves go together.

use super::Session;
use crate::artwork::{Lying, on_sheet, picked};
use crate::frame::SetupFrame;
use crate::sim::{SimResult, SimSettings};
use fluut_cam::region::Loop2;
use fluut_cam::strategy::{Fit, artwork_region};
use fluut_cam::{Region2, strategy::Step};
use fluut_geom::{Affine, Point2, Point3, Vec2};
use fluut_model::Diagnostic;
use fluut_model::project::{Half, half_id};
use fluut_model::setup::resolve_setup;
use fluut_sim::Monitor;
use rayon::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The most places that are compared.
const MOST: f64 = 4e6;
/// Of the region that is compared, mm.
const TOL: f64 = 0.01;
/// What still counts as the surface of a sheet, mm.
const FLUSH: f64 = 0.02;

/// A place of a cross-section, in mm below the surface of the pocket's sheet.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct SectionPoint {
    /// Along the section.
    pub at: f64,
    /// Where the wood of the pocket's sheet begins.
    pub pocket: f64,
    /// Where the wood of the plug ends.
    pub plug: f64,
}

impl SectionPoint {
    pub fn gap(&self) -> f64 {
        self.pocket - self.plug
    }
}

/// How two halves are at a place.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Contact {
    /// Closer than the simulation can tell.
    Touching,
    Gap,
    Overlap,
}

/// The halves of an inlay put together. Places are on the pocket's sheet, mm
/// from its front left corner.
#[derive(Clone, PartialEq, Debug)]
pub struct InlayFit {
    pub inlay: String,
    /// The first place, and how far apart they are.
    pub origin: [f64; 2],
    pub step: f64,
    /// Places along X and along Y.
    pub size: [usize; 2],
    /// The gap in depth at each place, row by row along X, mm. Below 0 the
    /// halves overlap. NaN where nothing is compared.
    pub gaps: Vec<f32>,
    /// How deep the pocket is at the same places, mm; NaN where nothing is
    /// compared.
    pub floors: Vec<f32>,
    /// Tangent of the half angle of the V tool: times this, a gap in depth is
    /// one across a wall.
    pub tan: f64,
    /// What the simulation is not exact by across a wall, mm.
    pub error: f64,
    /// The deepest overlap across a wall, mm, and where; 0 for none.
    pub overlap: f64,
    pub overlap_at: Option<[f64; 2]>,
    /// The widest gap between the walls of both, across them, mm, and where.
    /// A flat tip leaves up to its width in the corners.
    pub wall_gap: f64,
    pub wall_gap_at: Option<[f64; 2]>,
    /// The least and the greatest gap between the face of the plug and the
    /// floor of the pocket, mm. `None` when no floor is under the plug.
    pub glue_gap: Option<[f64; 2]>,
    /// The same between the surfaces of the two sheets.
    pub surface_gap: Option<[f64; 2]>,
}

impl InlayFit {
    /// The gap in depth at the place nearest to `q`, mm.
    pub fn at(&self, q: [f64; 2]) -> Option<f64> {
        let k: [f64; 2] = std::array::from_fn(|k| ((q[k] - self.origin[k]) / self.step).round());
        if (0..2).any(|i| !(k[i] >= 0.0 && k[i] < self.size[i] as f64)) {
            return None;
        }
        let g = self.gaps[k[1] as usize * self.size[0] + k[0] as usize];
        (!g.is_nan()).then_some(f64::from(g))
    }

    /// The joint cut through along X (`along` 0) or along Y (1), at `across` on
    /// the other axis: a line for each stretch where the halves are compared.
    pub fn section(&self, along: usize, across: f64) -> Vec<Vec<SectionPoint>> {
        let other = 1 - along;
        let k = ((across - self.origin[other]) / self.step).round();
        let mut out = vec![Vec::new()];
        if !(k >= 0.0 && k < self.size[other] as f64) {
            return Vec::new();
        }
        for i in 0..self.size[along] {
            let (x, y) = if along == 0 {
                (i, k as usize)
            } else {
                (k as usize, i)
            };
            let n = y * self.size[0] + x;
            let (pocket, gap) = (f64::from(self.floors[n]), f64::from(self.gaps[n]));
            if gap.is_nan() {
                out.push(Vec::new());
            } else if let Some(l) = out.last_mut() {
                l.push(SectionPoint {
                    at: self.origin[along] + i as f64 * self.step,
                    pocket,
                    plug: pocket - gap,
                });
            }
        }
        out.retain(|l| !l.is_empty());
        out
    }

    /// The first and the last place along an axis, mm.
    pub fn range(&self, axis: usize) -> [f64; 2] {
        let last = self.size[axis].saturating_sub(1) as f64;
        [self.origin[axis], self.origin[axis] + last * self.step]
    }

    /// What a gap in depth means, with the error of the simulation.
    pub fn contact(&self, gap: f64) -> Contact {
        match gap * self.tan {
            w if w < -self.error => Contact::Overlap,
            w if w <= self.error => Contact::Touching,
            _ => Contact::Gap,
        }
    }

    /// What was found, in one line for the command line.
    pub fn text(&self) -> String {
        let at = |q: Option<[f64; 2]>| {
            q.map_or(String::new(), |[x, y]| {
                format!(" at {x:.2}, {y:.2} on the sheet")
            })
        };
        let mut out = if self.fits() {
            "the halves fit".to_owned()
        } else {
            format!(
                "THE HALVES OVERLAP by {:.2} mm across the wall{}",
                self.overlap,
                at(self.overlap_at)
            )
        };
        let mut gap = |what: &str, g: Option<[f64; 2]>| {
            if let Some([a, b]) = g {
                out.push_str(&format!("; {what} {a:.2} to {b:.2} mm"));
            }
        };
        gap("glue gap", self.glue_gap);
        gap("between the sheets", self.surface_gap);
        out.push_str(&format!(
            "; widest gap in a wall {:.2} mm{}; the simulation is exact to {:.2} mm",
            self.wall_gap,
            at(self.wall_gap_at.filter(|_| self.wall_gap > self.error)),
            self.error
        ));
        out
    }

    /// Whether the halves go together as far as the simulation can tell.
    pub fn fits(&self) -> bool {
        self.overlap <= self.error
    }
}

/// How deep a half is at a place of its sheet; `None` beside the sheet.
type Depth<'a> = dyn Fn([f64; 2]) -> Option<f64> + Sync + 'a;
/// From a place of one sheet to one of another.
type Map<'a> = dyn Fn([f64; 2]) -> [f64; 2] + Sync + 'a;

/// A region whose loops are looked up by their place along Y, so that a line
/// along X needs only those that it can cross.
struct Rows {
    /// The loops, each with where it begins and ends.
    loops: Vec<([f64; 2], Loop2)>,
}

impl Rows {
    fn new(r: Region2) -> Rows {
        let one = |l: Loop2| {
            let r = Region2 { loops: vec![l] };
            let (a, b) = r.support(Vec2::new(0.0, 1.0));
            // More than any tolerance of the region.
            r.loops.into_iter().map(move |l| ([a - 1e-3, b + 1e-3], l))
        };
        let loops = r.loops.into_iter().flat_map(one).collect();
        Rows { loops }
    }

    /// The parts of the line along X at `y` that are in the region, from `x`.
    fn at(&self, x: f64, y: f64) -> Vec<(f64, f64)> {
        let near = self.loops.iter().filter(|([a, b], _)| *a <= y && y <= *b);
        let loops: Vec<Loop2> = near.map(|(_, l)| l.clone()).collect();
        if loops.is_empty() {
            return Vec::new();
        }
        Region2 { loops }.clip_line(Point2::new(x, y), Vec2::new(1.0, 0.0))
    }
}

/// Where the halves are compared, on the pocket's sheet.
struct Where {
    lo: Point2,
    hi: Point2,
    all: Rows,
    /// Over the floor of the pocket.
    floor: Rows,
    /// Not over the floor round the plug.
    wall: Rows,
}

impl Where {
    /// For the edge `shape` of the inlay, as far as `border` from it. The
    /// foot of a wall is not known better than by `res`.
    fn new(fit: &Fit, shape: &Region2, border: f64, res: f64) -> Where {
        let wall = fit.surface_gap * fit.tan + fit.tip + res;
        let by = [border, -(fit.pocket_depth * fit.tan + fit.tip + res), wall];
        let [all, floor, wall] = by.map(|d| shape.offset(d));
        let (lo, hi) = all.bbox();
        Where {
            lo,
            hi,
            all: Rows::new(all),
            floor: Rows::new(floor),
            wall: Rows::new(wall),
        }
    }
}

/// What one row of places has.
#[derive(Default)]
struct Row {
    /// The number of a place, its gap and the floor there.
    cells: Vec<(usize, f32, f32)>,
    overlap: (f64, Option<[f64; 2]>),
    wall_gap: (f64, Option<[f64; 2]>),
    glue_gap: Option<[f64; 2]>,
    surface_gap: Option<[f64; 2]>,
}

/// Compares the two halves at places `step` apart. `to_plug` maps a place of
/// the pocket's sheet to that of the plug. `None` when `monitor` cancels.
fn compare(
    fit: &Fit,
    place: &Where,
    step: f64,
    hole: &Depth,
    plug: &Depth,
    to_plug: &Map,
    monitor: &dyn Monitor,
) -> Option<InlayFit> {
    let (lo, hi) = (place.lo, place.hi);
    let count = |a: f64, b: f64| ((b - a) / step).floor() as usize + 1;
    let size = [count(lo.x(), hi.x()), count(lo.y(), hi.y())];
    let add = |x: &mut Option<[f64; 2]>, [c, d]: [f64; 2]| {
        *x = Some(x.map_or([c, d], |[a, b]| [a.min(c), b.max(d)]));
    };
    let done = AtomicU64::new(0);
    let one = |j: usize| -> Option<Row> {
        if monitor.cancelled() {
            return None;
        }
        let y = lo.y() + j as f64 * step;
        let row = |r: &Rows| r.at(lo.x(), y);
        let (floor, wall) = (row(&place.floor), row(&place.wall));
        let on = |r: &[(f64, f64)], x: f64| r.iter().any(|(a, b)| *a <= x && x <= *b);
        let mut out = Row::default();
        for (a, b) in row(&place.all) {
            let first = (a / step).ceil().max(0.0) as usize;
            let last = ((b / step).floor().max(0.0) as usize).min(size[0] - 1);
            for i in first..=last {
                let q = [lo.x() + i as f64 * step, y];
                let (Some(down), Some(off)) = (hole(q), plug(to_plug(q))) else {
                    continue;
                };
                let gap = down - (fit.face() - off);
                out.cells.push((i, gap as f32, down as f32));
                let across = gap * fit.tan;
                if -across > out.overlap.0 {
                    out.overlap = (-across, Some(q));
                }
                let x = i as f64 * step;
                if on(&floor, x) {
                    add(&mut out.glue_gap, [gap; 2]);
                } else if !on(&wall, x) {
                    add(&mut out.surface_gap, [gap; 2]);
                } else if down > FLUSH && off > FLUSH && across > out.wall_gap.0 {
                    out.wall_gap = (across, Some(q));
                }
            }
        }
        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
        monitor.progress(n, size[1] as u64);
        Some(out)
    };
    let rows: Vec<Row> = (0..size[1])
        .into_par_iter()
        .map(one)
        .collect::<Option<_>>()?;
    let mut out = InlayFit {
        inlay: String::new(),
        origin: [lo.x(), lo.y()],
        step,
        size,
        gaps: vec![f32::NAN; size[0] * size[1]],
        floors: vec![f32::NAN; size[0] * size[1]],
        tan: fit.tan,
        error: 0.0,
        overlap: 0.0,
        overlap_at: None,
        wall_gap: 0.0,
        wall_gap_at: None,
        glue_gap: None,
        surface_gap: None,
    };
    for (j, r) in rows.into_iter().enumerate() {
        for (i, gap, floor) in r.cells {
            out.gaps[j * size[0] + i] = gap;
            out.floors[j * size[0] + i] = floor;
        }
        if r.overlap.0 > out.overlap {
            (out.overlap, out.overlap_at) = r.overlap;
        }
        if r.wall_gap.0 > out.wall_gap {
            (out.wall_gap, out.wall_gap_at) = r.wall_gap;
        }
        for (all, g) in [
            (&mut out.glue_gap, r.glue_gap),
            (&mut out.surface_gap, r.surface_gap),
        ] {
            if let Some(g) = g {
                add(all, g);
            }
        }
    }
    Some(out)
}

/// A half where it lies, and its simulation.
struct Side {
    sim: Arc<SimResult>,
    frame: SetupFrame,
    lying: Arc<Lying>,
}

impl Side {
    /// How deep the sheet is cut at a place, between its rays along Z.
    fn depth(&self, q: [f64; 2]) -> Option<f64> {
        let d = self.sim.sim.stock_final();
        let g = &d.grids[2];
        let p = self.frame.to_work.apply_point(Point3::new(q[0], q[1], 0.0));
        let u = (p.x() - d.origin.x) / d.res - 0.5;
        let v = (p.y() - d.origin.y) / d.res - 0.5;
        let (nu, nv) = (g.nu as f64, g.nv as f64);
        if !(u >= -0.5 && v >= -0.5 && u <= nu - 0.5 && v <= nv - 0.5) {
            return None;
        }
        // The outer half of a cell has no ray beyond it.
        let cell = |x: f64, n: usize| {
            let k = (x.floor().max(0.0) as usize).min(n.saturating_sub(2));
            (k, (x - k as f64).clamp(0.0, 1.0))
        };
        let ((i, s), (j, t)) = (cell(u, g.nu), cell(v, g.nv));
        let top = |i: usize, j: usize| {
            let r = g.ray(i.min(g.nu - 1), j.min(g.nv - 1));
            r.last().map_or(0.0, |x| f64::from(x.hi))
        };
        let row = |j: usize| (1.0 - s) * top(i, j) + s * top(i + 1, j);
        let z = d.origin.z + (1.0 - t) * row(j) + t * row(j + 1);
        Some(p.z() - z)
    }
}

/// The map in the plane that undoes `a`.
fn undo(a: &Affine) -> impl Fn([f64; 2]) -> [f64; 2] + use<> {
    let m = a.matrix();
    let o = a.apply_point(Point3::new(0.0, 0.0, 0.0));
    let (x, y) = (m.x_axis, m.y_axis);
    let det = x.x * y.y - y.x * x.y;
    move |q| {
        let v = [q[0] - o.x(), q[1] - o.y()];
        [
            (v[0] * y.y - v[1] * y.x) / det,
            (x.x * v[1] - x.y * v[0]) / det,
        ]
    }
}

impl Session {
    /// Puts the simulated halves of `inlay` together. Both need a current
    /// simulation with these `settings`, else the error is
    /// `inlay.fit.stale`; what is wrong with the inlay itself comes first.
    /// When `monitor` cancels, the error is `inlay.fit.cancelled`.
    pub fn inlay_fit(
        &self,
        inlay: &str,
        settings: &SimSettings,
        monitor: &dyn Monitor,
    ) -> Result<InlayFit, Vec<Diagnostic>> {
        let err = |code: &str, m: String| vec![Diagnostic::error(code, m)];
        let Some(i) = self.project.inlay(inlay) else {
            return Err(err(
                "inlay.missing",
                format!("inlay `{inlay}` is not in the project"),
            ));
        };
        let wrong = crate::inlay::errors(&self.project, &self.tools, i);
        if !wrong.is_empty() {
            return Err(wrong);
        }
        let divided = self.divided();
        let stale = |half: Half, why: &str| {
            err(
                "inlay.fit.stale",
                format!(
                    "simulate both halves of \"{}\" first: the {} {why}",
                    i.title(),
                    half.as_str()
                ),
            )
        };
        let side = |half: Half| -> Result<Side, Vec<Diagnostic>> {
            let spec = i.half(half);
            let Some(s) = &spec.setup else {
                return Err(stale(half, "is on no Sheet"));
            };
            if !spec.enabled {
                return Err(stale(half, "is switched off"));
            }
            if self.is_stale(&half_id(&i.id, half)) {
                return Err(stale(half, "is not calculated"));
            }
            let Some(sim) = self.simulation(s, settings) else {
                return Err(stale(half, "has no current simulation"));
            };
            let r = resolve_setup(&self.project, s).map_err(|d| vec![d])?;
            let frame = SetupFrame::new(&r, Vec::new()).map_err(|d| vec![d])?;
            let id = crate::inlay::artwork_of(i, half);
            let lying = on_sheet(divided.project(), &self.store, &r)
                .into_iter()
                .find(|l| l.artwork == id);
            let Some(lying) = lying else {
                return Err(stale(half, "has no artwork"));
            };
            Ok(Side { sim, frame, lying })
        };
        let (hole, plug) = (side(Half::Pocket)?, side(Half::Plug)?);
        let part = divided.parts_of(&half_id(&i.id, Half::Pocket));
        let cut = |id: &str| divided.part(id).and_then(|p| p.inlay);
        let carved = (part.into_iter())
            .filter_map(|t| Some((t, cut(&t.id)?)))
            .find(|(_, c)| c.step == Step::Pocket);
        let Some((t, c)) = carved else {
            return Err(stale(Half::Pocket, "is not calculated"));
        };
        let picks = divided.picks_of(t);
        let taken = picked(std::slice::from_ref(&hole.lying), picks).geometry;
        let Some(drawn) = artwork_region(&taken, &picks.params, TOL) else {
            return Err(stale(Half::Pocket, "has no closed curve"));
        };
        let res = [hole.sim.sim.res, plug.sim.sim.res];
        // Not the last places at the border: a tool with an upright side ends
        // there, and between two rays nobody knows where.
        let edge = 1.5 * res[1] + TOL;
        let border = (c.border - edge).max(0.0);
        let place = Where::new(&c.fit, &c.fit.shape(&drawn), border, res[0].max(res[1]));
        let area = (place.hi.x() - place.lo.x()) * (place.hi.y() - place.lo.y());
        let step = res[0].min(res[1]).max((area / MOST).sqrt());
        let back = undo(&hole.lying.place);
        let there = plug.lying.place;
        let to_plug = |q: [f64; 2]| {
            let d = back(q);
            let p = there.apply_point(Point3::new(d[0], d[1], 0.0));
            [p.x(), p.y()]
        };
        let fit = compare(
            &c.fit,
            &place,
            step,
            &|q| hole.depth(q),
            &|q| plug.depth(q),
            &to_plug,
            monitor,
        );
        let Some(fit) = fit else {
            return Err(err("inlay.fit.cancelled", "the fit was cancelled".into()));
        };
        Ok(InlayFit {
            inlay: i.id.clone(),
            // Half the space between the rays, for each half.
            error: 0.5 * (res[0] + res[1]),
            ..fit
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluut_sim::Quiet;

    const FIT: Fit = Fit {
        tan: 1.0,
        tip: 0.0,
        pocket_depth: 5.0,
        glue_gap: 0.5,
        surface_gap: 1.0,
    };

    /// A square of 30 mm, cut with a V tool of 90 degrees; `more` is cut too
    /// little off the walls of the plug.
    fn square(more: f64) -> InlayFit {
        // How far inside the edge a place is.
        let deep = |q: [f64; 2]| {
            let inside = q[0].min(q[1]).min(30.0 - q[0]).min(30.0 - q[1]);
            let past = q.map(|v| (-v).max(v - 30.0).max(0.0));
            if inside < 0.0 {
                -libm::hypot(past[0], past[1])
            } else {
                inside
            }
        };
        let hole = move |q: [f64; 2]| Some(deep(q).clamp(0.0, 5.0));
        let plug = move |q: [f64; 2]| Some((4.5 - more - deep([-q[0], q[1]])).clamp(0.0, 5.5));
        let place = Where::new(&FIT, &Region2::rect(0.0, 0.0, 30.0, 30.0), 8.0, 0.05);
        let mut f = compare(&FIT, &place, 0.25, &hole, &plug, &|q| [-q[0], q[1]], &Quiet).unwrap();
        f.error = 0.05;
        f
    }

    #[test]
    fn a_plug_that_fits_touches_the_walls_and_has_both_gaps() {
        let f = square(0.0);
        assert!(f.fits() && f.overlap < 1e-6, "{}", f.overlap);
        assert_eq!(f.size, [185, 185]);
        let near = |x: Option<[f64; 2]>, v: f64| {
            let [a, b] = x.unwrap();
            assert!((a - v).abs() < 1e-3 && (b - v).abs() < 1e-3, "{a} {b} {v}");
        };
        near(f.glue_gap, 0.5);
        near(f.surface_gap, 1.0);
        let at = |x: f64, y: f64| f.contact(f.at([x, y]).unwrap());
        assert_eq!(at(3.0, 15.0), Contact::Touching);
        assert_eq!(at(15.0, 15.0), Contact::Gap);
        assert_eq!(at(-6.0, 15.0), Contact::Gap);
        assert!(f.at([-8.6, 15.0]).is_none());
    }

    /// Cancels after some rows, and keeps the furthest progress.
    #[derive(Default)]
    struct Stop(AtomicU64);

    impl Monitor for Stop {
        fn cancelled(&self) -> bool {
            self.0.load(Ordering::Relaxed) >= 5
        }

        fn progress(&self, done: u64, total: u64) {
            assert!(done <= total && total == 185);
            self.0.fetch_max(done, Ordering::Relaxed);
        }
    }

    #[test]
    fn it_stops_when_it_is_cancelled() {
        let place = Where::new(&FIT, &Region2::rect(0.0, 0.0, 30.0, 30.0), 8.0, 0.05);
        let flat = |_: [f64; 2]| Some(0.0);
        let stop = Stop::default();
        assert!(compare(&FIT, &place, 0.25, &flat, &flat, &|q| q, &stop).is_none());
        assert!(stop.0.load(Ordering::Relaxed) < 185);
    }

    #[test]
    fn a_section_has_the_pocket_and_the_plug() {
        let f = square(0.0);
        for along in [0, 1] {
            let [l] = &f.section(along, 15.0)[..] else {
                panic!("one line");
            };
            let [a, b] = f.range(along);
            assert!(l[0].at >= a && l[l.len() - 1].at <= b && b - a > 40.0);
            let at = |x: f64| *l.iter().find(|p| (p.at - x).abs() < 0.13).unwrap();
            // Over the floor, on a wall, and beside the inlay.
            assert!((at(15.0).pocket - 5.0).abs() < 1e-3);
            assert!((at(15.0).gap() - 0.5).abs() < 1e-3);
            assert!(at(3.0).gap().abs() < 1e-3);
            assert!(at(-4.0).pocket.abs() < 1e-3);
            assert!((at(-4.0).plug + 1.0).abs() < 1e-3);
        }
        assert!(f.section(0, 100.0).is_empty());
    }

    #[test]
    fn a_plug_that_is_too_wide_overlaps() {
        let f = square(0.2);
        assert!(!f.fits());
        assert!((f.overlap - 0.2).abs() < 1e-3, "{}", f.overlap);
        assert!(f.overlap_at.is_some());
        assert_eq!(f.contact(f.at([3.0, 15.0]).unwrap()), Contact::Overlap);
    }
}
