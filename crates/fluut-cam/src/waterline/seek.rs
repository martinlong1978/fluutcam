// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the seed lines of a [`Waterline`] step over (#161, D09 §4.4): places
//! smaller than the gap between the lines and between the samples on one.
//!
//! - A **bump**: the tool is held up where the contours say it is not. A ball
//!   on a flat is held up by a bump of height `b` over a disc of radius
//!   √(2Rb) only, 0.24 mm for 0.01 mm under a 6 mm ball.
//! - **Room**: the tool goes down to the level where the contours say it does
//!   not, in a pocket between walls hardly wider than the tool.
//!
//! The search splits squares in four. A square is done when what is in it is
//! known: no contour passes through it, and it is closed all over (a tool
//! smaller by half its diagonal is held up at its centre) or open all over
//! (nothing high enough is under the tool anywhere in it), as the contours
//! have it. So the
//! drops go where the contours pass and where walls meet, and large flats and
//! the inside of walls cost few. What is found is a seed for one more contour.

use super::{Contour, DELTA, WPoint, Waterline, seg_dist};
use crate::follow::CUTOFF;
use crate::monitor::Share;
use crate::region::{Inside, Region2};
use fluut_geom::{Point2, Vec2};
use rayon::prelude::*;
use std::cell::OnceCell;

/// What to look for, and how closely.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Closely {
    /// Look for bumps as well as for room.
    pub bumps: bool,
    /// The side of the smallest squares that a known contour passes through,
    /// mm. Room next to a contour that no such square fits in is not found.
    pub beside: f64,
    /// The side of the smallest squares elsewhere, mm.
    pub alone: f64,
}

/// A place where the contours are wrong.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Spot {
    /// Index of the level.
    pub level: usize,
    pub p: Point2,
    /// The tool is held up above the level here; else it has room.
    pub bump: bool,
}

/// Rounds of search and tracing. One finds what there is, the next that
/// nothing is left; more only where a new contour shows more.
const ROUNDS: usize = 4;
/// The part of the tolerance the tool may be held up by without a contour.
const LOW: f64 = 0.25;
/// No bump that stands this part of the tolerance above a level is missed.
const HIGH: f64 = 1.0;

/// Most parts the work is shared out in: after a cancel each looks for it
/// once more.
const PARTS: usize = 32;

/// Which ways to look from a find for the contour round it.
const AXES: [Vec2; 4] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(-1.0, 0.0),
    Vec2::new(0.0, 1.0),
    Vec2::new(0.0, -1.0),
];

/// The contours of a level by rows of Y.
struct Index {
    segs: Vec<(Point2, Point2)>,
    rows: Vec<Vec<u32>>,
    y0: f64,
    dy: f64,
}

impl Index {
    fn new(wl: &Waterline, cs: &[Contour]) -> Index {
        let (lo, hi) = wl.region.bbox();
        let (y0, dy) = (lo.y(), 0.125 * wl.q.radius());
        let n = ((hi.y() - y0) / dy).ceil().max(1.0) as usize;
        let mut x = Index {
            segs: Vec::new(),
            rows: vec![Vec::new(); n],
            y0,
            dy,
        };
        for w in cs.iter().flat_map(|c| c.pts.windows(2)) {
            let (a, b) = (w[0].p, w[1].p);
            let i = x.segs.len() as u32;
            x.segs.push((a, b));
            for r in x.span(a.y().min(b.y()), a.y().max(b.y())) {
                x.rows[r].push(i);
            }
        }
        x
    }

    /// The rows from `lo` to `hi`.
    fn span(&self, lo: f64, hi: f64) -> std::ops::RangeInclusive<usize> {
        let last = self.rows.len() - 1;
        let row = |y: f64| (((y - self.y0) / self.dy).floor().max(0.0) as usize).min(last);
        row(lo)..=row(hi)
    }

    /// Whether a contour passes within `d` of `p`.
    fn near(&self, p: Point2, d: f64) -> bool {
        self.span(p.y() - d, p.y() + d).any(|r| {
            self.rows[r].iter().any(|&i| {
                let (a, b) = self.segs[i as usize];
                a.x().min(b.x()) <= p.x() + d
                    && a.x().max(b.x()) >= p.x() - d
                    && seg_dist(p, a, b) <= d
            })
        })
    }

    /// Whether `p` is open, by the first contour at its Y from there up to
    /// `x1`: the material is on a contour's right. `None` without one.
    fn open(&self, p: Point2, x1: f64) -> Option<bool> {
        let mut first: Option<(f64, bool)> = None;
        for &i in &self.rows[*self.span(p.y(), p.y()).start()] {
            let (a, b) = self.segs[i as usize];
            // Half open: a joint counts once.
            if (a.y() <= p.y()) == (b.y() <= p.y()) {
                continue;
            }
            let x = a.x() + (b.x() - a.x()) * (p.y() - a.y()) / (b.y() - a.y());
            if x >= p.x() && x <= x1 && first.is_none_or(|(f, _)| x < f) {
                first = Some((x, b.y() > a.y()));
            }
        }
        first.map(|f| f.1)
    }

    /// Whether the contours, those of level `z`, have `p` in the open: by the
    /// first one along X, or by a drop on the region's edge if there is none.
    /// `end` holds where the region ends along X, and the tip height there.
    fn open_at(&self, wl: &Waterline, z: f64, p: Point2, end: &OnceCell<(f64, f64)>) -> bool {
        let &(x1, t) = end.get_or_init(|| {
            let spans = wl.region.clip_line(p, Vec2::new(1.0, 0.0));
            let here = spans.iter().find(|s| s.0 <= 1e-9 && s.1 >= 0.0);
            let x1 = p.x() + here.map_or(0.0, |s| s.1);
            (x1, wl.tau(Point2::new(x1, p.y())))
        });
        self.open(p, x1).unwrap_or(t <= z + DELTA)
    }
}

/// Several levels over one domain, with the contours known so far.
struct Search<'a> {
    wl: &'a Waterline<'a>,
    domain: &'a Region2,
    /// The domain or the region is more than one box, or not the same.
    shaped: bool,
    zs: &'a [f64],
    known: Vec<Index>,
    how: Closely,
    /// Half the diagonal of a square in which no bump is missed.
    cover: f64,
    /// The contours are this good; nothing nearer to one is a find.
    slack: f64,
}

/// A square, by its centre and half its side.
#[derive(Copy, Clone, Debug)]
struct Square {
    c: Point2,
    half: f64,
}

impl<'a> Search<'a> {
    fn new(
        wl: &'a Waterline<'a>,
        zs: &'a [f64],
        cs: &[Vec<Contour>],
        domain: &'a Region2,
        how: Closely,
    ) -> Search<'a> {
        // Where a point that stands `HIGH - LOW` of the tolerance over what
        // is sampled holds the tool up: a disc of this radius.
        let c = wl.q.cutter();
        let up = ((HIGH - LOW) * wl.tol).min(c.corner());
        let rho = c.radius() - c.corner() + (up * (2.0 * c.corner() - up)).max(0.0).sqrt();
        let slack = wl.tol.min(0.5 * rho);
        Search {
            wl,
            domain,
            shaped: !(is_box(wl.region) && domain == wl.region),
            zs,
            known: cs.par_iter().map(|c| Index::new(wl, c)).collect(),
            how,
            cover: rho - slack,
            slack,
        }
    }

    /// Whether the contours have `p` in the open at level `k`
    /// ([`Index::open_at`]).
    fn open(&self, k: usize, p: Point2, end: &OnceCell<(f64, f64)>) -> bool {
        self.known[k].open_at(self.wl, self.zs[k], p, end)
    }

    /// Every place found, in a fixed order. `units` of the waterline's steps
    /// are for it.
    fn spots(&self, units: u64) -> Vec<Spot> {
        if self.domain.is_empty() || self.wl.region.is_empty() || self.zs.is_empty() {
            if let Some(s) = self.wl.steps {
                s.add(units);
            }
            return Vec::new();
        }
        let side = 2.0 * self.wl.q.radius();
        let (lo, hi) = self.domain.bbox();
        let n = |a: f64, b: f64| ((b - a) / side).ceil().max(1.0) as usize;
        let (nx, ny) = (n(lo.x(), hi.x()), n(lo.y(), hi.y()));
        let all: Vec<usize> = (0..self.zs.len()).collect();
        let share = (self.wl.steps).map(|s| Share::new(s, units, (nx * ny) as u64));
        let mut out: Vec<Spot> = (0..nx * ny)
            .into_par_iter()
            .with_min_len((nx * ny).div_ceil(PARTS))
            .flat_map_iter(|i| {
                self.wl.check();
                let sq = Square {
                    c: Point2::new(
                        lo.x() + side * ((i % nx) as f64 + 0.5),
                        lo.y() + side * ((i / nx) as f64 + 0.5),
                    ),
                    half: 0.5 * side,
                };
                let mut v = Vec::new();
                self.square(sq, &all, &mut v);
                if let Some(s) = &share {
                    s.add(1);
                }
                v
            })
            .collect();
        out.extend(self.edges());
        out
    }

    /// The places in `sq` where the contours of `levels` are wrong, at most
    /// one per level and smallest square.
    fn square(&self, sq: Square, levels: &[usize], out: &mut Vec<Spot>) {
        let wl = self.wl;
        wl.check();
        let (c, side) = (sq.c, 2.0 * sq.half);
        let e = sq.half * std::f64::consts::SQRT_2;
        let (mut within, mut cut_through) = (true, false);
        if self.shaped {
            // What is held up over a square past the domain reaches into it.
            if self.domain.contains(c) == Inside::Out && self.domain.boundary_distance(c) > 2.0 * e
            {
                return;
            }
            within = wl.region.contains(c) != Inside::Out;
            let d = wl.region.boundary_distance(c);
            if !within && d > e {
                return;
            }
            cut_through = d < e;
        }
        let end = OnceCell::new();
        let drop = OnceCell::new();
        let tip = || *drop.get_or_init(|| wl.tau(c));
        let held = OnceCell::new();
        let mut left = Vec::new();
        for &k in levels {
            let z = self.zs[k] + DELTA;
            let low = self.zs[k] + LOW * wl.tol;
            let mut found = |bump: bool| {
                out.push(Spot {
                    level: k,
                    p: c,
                    bump,
                });
            };
            if cut_through || self.known[k].near(c, e) {
                if side > self.how.beside || (self.how.bumps && e > self.cover) {
                    left.push(k);
                } else if within && !self.known[k].near(c, self.slack) {
                    if self.open(k, c, &end) {
                        if self.how.bumps && tip() > low {
                            found(true);
                        }
                    } else if tip() <= z {
                        found(false);
                    }
                }
                continue;
            }
            // Open all over, or closed all over.
            if self.open(k, c, &end) {
                let h = Vec2::new(sq.half, sq.half);
                if !self.how.bumps || wl.q.none_above(c + h * -1.0, c + h, low) {
                    continue;
                }
                if e <= self.cover.max(0.5 * wl.q.radius()) && tip() > low {
                    found(true);
                } else if e > self.cover {
                    left.push(k);
                }
                continue;
            }
            if e > 0.75 * wl.q.radius() {
                left.push(k);
                continue;
            }
            if *held.get_or_init(|| wl.q.held(c.x(), c.y(), e)) > z {
                continue;
            }
            let t = tip();
            if t <= z {
                found(false);
                continue;
            }
            // Room between slopes is as wide as the tool is above the level
            // beside it, or more; between upright walls it has any width.
            let upright = t - z > side && side > wl.tol;
            if side > self.how.alone || upright {
                left.push(k);
            }
        }
        if left.is_empty() {
            return;
        }
        let h = 0.5 * sq.half;
        for (dx, dy) in [(-h, -h), (h, -h), (-h, h), (h, h)] {
            let sq = Square {
                c: c + Vec2::new(dx, dy),
                half: h,
            };
            self.square(sq, &left, out);
        }
    }

    /// Bumps that only just reach in over the edge of the region or of the
    /// domain: samples along both, as close as the trace takes them.
    fn edges(&self) -> Vec<Spot> {
        if !self.how.bumps {
            return Vec::new();
        }
        let wl = self.wl;
        let segs: Vec<_> = wl.region.segs().chain(self.domain.segs()).collect();
        segs.par_iter()
            .with_min_len(segs.len().div_ceil(PARTS).max(1))
            .flat_map_iter(|s| {
                wl.check();
                let n = (s.length() / wl.pinch).ceil().max(1.0) as usize;
                let mut v = Vec::new();
                for i in 0..n {
                    let p = s.point_at(i as f64 / n as f64);
                    let on = |r: &Region2| {
                        r.contains(p) != Inside::Out || r.boundary_distance(p) <= self.slack
                    };
                    if on(self.domain) && on(wl.region) {
                        let end = OnceCell::new();
                        v.extend((0..self.zs.len()).filter_map(|k| self.bump_at(k, p, &end)));
                    }
                }
                v
            })
            .collect()
    }

    /// A bump at `p` that the contours of `level` do not have.
    fn bump_at(&self, level: usize, p: Point2, end: &OnceCell<(f64, f64)>) -> Option<Spot> {
        let low = self.zs[level] + LOW * self.wl.tol;
        (!self.wl.q.none_above(p, p, low)
            && !self.known[level].near(p, self.slack)
            && self.wl.tau(p) > low
            && self.open(level, p, end))
        .then_some(Spot {
            level,
            p,
            bump: true,
        })
    }
}

fn is_box(r: &Region2) -> bool {
    let (lo, hi) = r.bbox();
    r.loops.len() == 1 && *r == Region2::rect(lo.x(), lo.y(), hi.x(), hi.y())
}

impl Waterline<'_> {
    /// Looks over `domain`, a part of the region, for what the contours `cs`
    /// of the levels `zs` lack, and adds the contours of what it finds.
    /// Returns the places no contour could be found for: the contours are
    /// wrong there. `units` of the steps are for it.
    pub fn seek(
        &self,
        zs: &[f64],
        cs: &mut [Vec<Contour>],
        domain: &Region2,
        how: Closely,
        units: u64,
    ) -> Vec<Spot> {
        let mut failed: Vec<Spot> = Vec::new();
        for round in 0..ROUNDS {
            let search = Search::new(self, zs, cs, domain, how);
            let spots = search.spots(if round == 0 { units } else { 0 });
            let done: Vec<(usize, Vec<Spot>)> = cs
                .par_iter_mut()
                .enumerate()
                .map(|(k, c)| {
                    let here: Vec<Spot> = spots.iter().filter(|s| s.level == k).copied().collect();
                    self.add_at(zs, k, c, &here)
                })
                .collect();
            let added: usize = done.iter().map(|d| d.0).sum();
            // What the last round added is not looked over again.
            failed = if round + 1 == ROUNDS && added > 0 {
                spots
            } else {
                done.into_iter().flat_map(|d| d.1).collect()
            };
            if added == 0 {
                break;
            }
        }
        // One place for each pocket, not one for each square. Every place on a
        // bump: they can be in different areas.
        let mut out: Vec<Spot> = Vec::new();
        for s in failed {
            let same = |t: &Spot| {
                let near = t.p.distance(s.p) <= self.q.radius();
                !s.bump && !t.bump && t.level == s.level && near
            };
            if !out.iter().any(same) {
                out.push(s);
            }
        }
        out
    }

    /// A place in `area` where the tool has room at level `z`, if `area` is
    /// left as a whole: nothing of `good` is in it and none of the `told`
    /// places. An area can be too narrow for the squares.
    pub fn room_left(
        &self,
        area: &Region2,
        z: f64,
        good: &[Region2],
        told: &[&[Point2]],
    ) -> Option<Point2> {
        let (lo, hi) = area.bbox();
        let mid = Point2::new(0.5 * (lo.x() + hi.x()), 0.5 * (lo.y() + hi.y()));
        let mut at: Vec<Point2> = Vec::new();
        for u in [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)] {
            let spans = area.clip_line(mid, u);
            at.extend(spans.iter().map(|s| mid + u * (0.5 * (s.0 + s.1))));
        }
        let cut = |p: &Point2| good.iter().any(|a| a.contains(*p) != Inside::Out);
        let told =
            told.iter().copied().flatten().any(|p| {
                area.contains(*p) != Inside::Out || area.boundary_distance(*p) <= self.tol
            });
        if told || at.iter().any(cut) {
            return None;
        }
        at.into_iter().find(|p| self.tau(*p) <= z + DELTA)
    }

    /// Traces the contours through the `spots` of level `k` that `cs` does
    /// not have. How many, and the spots that none could be found for.
    fn add_at(
        &self,
        zs: &[f64],
        k: usize,
        cs: &mut Vec<Contour>,
        spots: &[Spot],
    ) -> (usize, Vec<Spot>) {
        let (mut added, mut failed) = (0, Vec::new());
        if spots.is_empty() {
            return (added, failed);
        }
        let z = zs[k];
        let mut now = Index::new(self, cs);
        for s in spots {
            self.check();
            // A contour just added can account for it.
            if now.open_at(self, z, s.p, &OnceCell::new()) != s.bump {
                continue;
            }
            let mut found = false;
            for c in self.ways_round(s, z, cs) {
                cs.push(c);
                let with = Index::new(self, cs);
                if with.open_at(self, z, s.p, &OnceCell::new()) != s.bump {
                    (found, now) = (true, with);
                    added += 1;
                    break;
                }
                cs.pop();
            }
            if !found && (s.bump || !self.joins(s.p, z, &now)) {
                failed.push(*s);
            }
        }
        (added, failed)
    }

    /// The contours next to `s` along X and Y that are not in `known`, the
    /// ones round some room only if they are whole.
    fn ways_round<'b>(
        &'b self,
        s: &'b Spot,
        z: f64,
        known: &[Contour],
    ) -> impl Iterator<Item = Contour> + use<'b> {
        let here = self.side(s.p, z);
        let seeds: Vec<WPoint> = AXES
            .iter()
            .filter(|_| here.inside == s.bump)
            .filter_map(|&u| {
                let mut near = (s.p, here);
                let far = self.walk(s.p, u).find_map(|p| {
                    let sp = self.side(p, z);
                    if sp.inside != here.inside {
                        return Some((p, sp));
                    }
                    near = (p, sp);
                    None
                })?;
                let (inn, out) = if here.inside {
                    (near, far)
                } else {
                    (far, near)
                };
                let (p, pin) = self.bisect(inn.0, out.0, z, inn.1, out.1)?;
                let n = if here.inside { u * -1.0 } else { u };
                let on = |c: &Contour| {
                    (c.pts.windows(2)).any(|w| seg_dist(p, w[0].p, w[1].p) <= 0.5 * self.tol)
                };
                (!known.iter().any(on)).then(|| self.point(p, &pin, n, z))
            })
            .collect();
        (seeds.into_iter())
            .map(move |w| self.trace(w, z))
            .filter(|c| s.bump || !c.lost())
    }

    /// Whether the room at `p` is joined to what is open by the contours
    /// `known` of level `z`, but for less than `tol/4`: at the level of a flat
    /// they can go round noise.
    fn joins(&self, p: Point2, z: f64, known: &Index) -> bool {
        AXES.iter().any(|&u| {
            self.walk(p, u)
                .take_while(|&q| self.tau(q) <= z + LOW * self.tol)
                .any(|q| known.open_at(self, z, q, &OnceCell::new()))
        })
    }

    /// Points from `p` along `u` to the edge of the region: close together at
    /// first, and never further apart than material of any width that matters.
    fn walk(&self, p: Point2, u: Vec2) -> impl Iterator<Item = Point2> + use<> {
        let spans = self.region.clip_line(p, u);
        let end = spans.iter().find(|e| e.0 <= 1e-9 && e.1 > CUTOFF);
        let end = end.map_or(0.0, |e| e.1);
        let (mut at, mut step, most) = (0.0, 0.25 * self.tol, 0.5 * self.pinch);
        std::iter::from_fn(move || {
            if at >= end {
                return None;
            }
            at = (at + step).min(end);
            step = (2.0 * step).min(most);
            Some(p + u * at)
        })
    }
}
