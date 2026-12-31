// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tool-centre surface as a mesh, with its upright parts, and exact paths
//! on it (D09 §4.7).
//!
//! The tip height of a drop, τ(x, y), stands over a point of the XY plane. As
//! a surface in space it has upright pieces too, where τ jumps beside a wall.
//! Seen from above they are a line, and a surface that is nearly upright is
//! hardly more, so a pattern laid out in XY cannot space passes on them. Here
//! the surface is a mesh of triangles that are about as large on a wall as on
//! a flat:
//!
//! - **Corners.** A drop at every point of a square grid of cell `e` over the
//!   places from which the tool can touch the picked faces.
//! - **Steep cells.** Every cell is two triangles, and every side of one that
//!   rises by more than 1.5 `e` gets a corner at each level, `e` apart, that
//!   it passes: where τ goes through the level on that line, by bisection.
//!   Both triangles at a side have the same corners on it, so the mesh is
//!   closed, and the triangles between two levels are strips.
//! - **What is cut.** A corner is cut when the tool may be there (region,
//!   `bottom`, `top`) and touches a picked face within the slope limits. On a
//!   cliff the face is the one beside the tool ([`crate::waterline::wall`]).
//!   Rolling round an edge that a picked face shares with another one does
//!   not count. The limit is found to half the tolerance on each side
//!   between a corner that is cut and one that is not.
//!
//! The mesh only says where a path goes. The path itself is exact: each point
//! is moved along the normal of the mesh onto the tool-centre surface
//! ([`Skin::settle`]), and a chord is kept only when drops along it, close
//! enough together to see everything, find it within a quarter of the
//! tolerance of that surface ([`Skin::trace`]).

use crate::follow::{ABOVE_TOP, Setup};
use crate::leads::drop_spacing;
use crate::monitor::{Monitor, Share, check};
use crate::region::{Inside, Region2, seg_nearest};
use crate::surface::{Hit, SurfaceQuery};
use crate::waterline::wall;
use fluut_geom::{Point2, Point3, Vec2, Vec3};
use rayon::prelude::*;

/// Cells per side of a tile, in which cells are left out or taken together.
const TILE: usize = 8;
/// A side that rises by more than this many cells gets corners between.
const STEEP: f64 = 1.5;
/// The most grid points; a coarser cell is used beyond.
const MOST: f64 = 8e6;
/// A cliff is found to this distance in XY, mm.
const SIDE: f64 = 1e-6;
/// Drops together in one piece of parallel work.
const BATCH: usize = 256;

/// The units of progress of making a mesh ([`Skin::new`]).
pub(crate) const MESH: u64 = 1000;

/// What the tool touches at a place of the tool-centre surface.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) struct Touch {
    /// A picked face, and not only its outline.
    pub on: bool,
    pub slope: f64,
}

impl Touch {
    const NONE: Touch = Touch {
        on: false,
        slope: 0.0,
    };
}

/// A place of the tool-centre surface.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) struct Spot {
    pub p: Point3,
    pub touch: Touch,
    /// The normal of the surface there, upwards; `None` beside a cliff or at
    /// a limit of the heights.
    face: Option<Vec3>,
}

impl Spot {
    /// The place `p` that the drop `h` is at.
    fn on(p: Point3, h: Option<&Hit>) -> Spot {
        Spot {
            p,
            touch: h.map_or(Touch::NONE, |h| Touch {
                on: h.inner,
                slope: h.slope,
            }),
            face: h.filter(|h| (h.tip - p.z()).abs() <= 1e-3).map(facing),
        }
    }

    /// A place beside a cliff.
    fn upright(p: Point3, touch: Touch) -> Spot {
        Spot {
            p,
            touch,
            face: None,
        }
    }
}

/// The normal of the tool-centre surface at a drop.
fn facing(h: &Hit) -> Vec3 {
    let g = Vec3::new(-h.grad.x(), -h.grad.y(), 1.0);
    g * (1.0 / g.length())
}

/// How far a curve can be off its chord if it leaves the chord by a slope
/// that would take it to `a` at the other end, and comes back by one that
/// would have it at `b` at the first. Bent one way it lies within the two
/// tangents; else half the larger is exact for two creases and a middle on
/// the chord.
fn bulge(a: f64, b: f64) -> f64 {
    if a * b > 0.0 {
        (a * b / (a + b)).abs()
    } else {
        0.5 * a.abs().max(b.abs())
    }
}

/// A point with the normal of the surface there, outwards.
pub(crate) type Node = (Point3, Vec3);

/// Which slopes are cut.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Slopes {
    /// Radians, both inclusive.
    pub min: f64,
    pub max: f64,
    /// How far beyond the limits the cut goes on, along the surface, mm.
    pub overlap: f64,
}

/// Where the tool centre may be in XY, by tiles so that most places need no
/// look at the outline.
struct Limit<'a> {
    region: &'a Region2,
    lo: Point2,
    size: f64,
    nx: usize,
    ny: usize,
    /// Per tile: inside, outside, or on the outline.
    tiles: Vec<Option<bool>>,
}

impl Limit<'_> {
    fn new(region: &Region2, lo: Point2, size: f64, nx: usize, ny: usize) -> Limit<'_> {
        let half = 0.5 * size * std::f64::consts::SQRT_2 * (1.0 + 1e-9);
        let tiles = (0..nx * ny)
            .into_par_iter()
            .map(|k| {
                let c = lo + Vec2::new((k % nx) as f64 + 0.5, (k / nx) as f64 + 0.5) * size;
                (region.boundary_distance(c) > half).then(|| region.contains(c) != Inside::Out)
            })
            .collect();
        Limit {
            region,
            lo,
            size,
            nx,
            ny,
            tiles,
        }
    }

    fn contains(&self, p: Point2) -> bool {
        let (i, j) = (
            ((p.x() - self.lo.x()) / self.size).floor(),
            ((p.y() - self.lo.y()) / self.size).floor(),
        );
        if i < 0.0 || j < 0.0 || i >= self.nx as f64 || j >= self.ny as f64 {
            return false;
        }
        self.tiles[i as usize + j as usize * self.nx]
            .unwrap_or_else(|| self.region.contains(p) != Inside::Out)
    }
}

/// A drop as the mesh takes it: the tip kept between [`Skin::low`] and
/// [`Skin::high`].
#[derive(Copy, Clone, Debug)]
struct Drop {
    tip: f64,
    touch: Touch,
}

/// The mesh of the part of the tool-centre surface that is cut, and a little
/// beyond.
pub(crate) struct Skin<'a> {
    q: &'a SurfaceQuery<'a>,
    limit: Limit<'a>,
    bottom: f64,
    top: f64,
    /// Tips are kept between these: beyond them nothing is cut.
    low: f64,
    high: f64,
    tol: f64,
    slopes: Slopes,
    monitor: Option<&'a dyn Monitor>,
    /// The cell.
    pub e: f64,
    /// Corners, sorted by the cubes of [`Cubes`].
    pub pts: Vec<Point3>,
    normals: Vec<[f32; 3]>,
    /// Which corners are cut.
    pub cut: Vec<bool>,
    /// Anti-clockwise seen from outside, the lowest corner first, sorted.
    pub tris: Vec<[u32; 3]>,
    /// Where the cut ends on the sides between a corner that is cut and one
    /// that is not, by the side's corners (the lower first).
    pub ends: Vec<([u32; 2], Point3)>,
    pub cubes: Cubes,
}

/// Space in cubes, for looking up what is near.
#[derive(Clone, Debug)]
pub(crate) struct Cubes {
    lo: Point3,
    pub size: f64,
    /// The cubes that hold corners, sorted, with the first corner of each and
    /// the number of corners at the end.
    of: Vec<(u64, u32)>,
}

impl Cubes {
    /// The place of a cube along each axis. Points are kept in the range.
    pub fn at(&self, p: Point3) -> [i64; 3] {
        let i = |x: f64, lo: f64| ((x - lo) / self.size).floor() as i64;
        [
            i(p.x(), self.lo.x()),
            i(p.y(), self.lo.y()),
            i(p.z(), self.lo.z()),
        ]
    }

    pub fn key([x, y, z]: [i64; 3]) -> u64 {
        let k = |v: i64| (v + (1 << 20)).clamp(0, (1 << 21) - 1) as u64;
        k(z) << 42 | k(y) << 21 | k(x)
    }

    pub fn origin(&self) -> Point3 {
        self.lo
    }

    /// The corners in the cube `key`.
    pub fn corners(&self, key: u64) -> std::ops::Range<u32> {
        match self.of.binary_search_by_key(&key, |c| c.0) {
            Ok(i) if i + 1 < self.of.len() => self.of[i].1..self.of[i + 1].1,
            _ => 0..0,
        }
    }
}

impl std::fmt::Debug for Skin<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Skin")
            .field("e", &self.e)
            .field("corners", &self.pts.len())
            .field("triangles", &self.tris.len())
            .finish_non_exhaustive()
    }
}

fn xy(p: Point3) -> Point2 {
    Point2::new(p.x(), p.y())
}

fn lift(p: Point2, z: f64) -> Point3 {
    Point3::new(p.x(), p.y(), z)
}

/// The corners of a mesh before it is cut down: a grid point each, then the
/// corners on the steep sides.
struct Raw {
    pts: Vec<Point3>,
    touch: Vec<Touch>,
    tris: Vec<[u32; 3]>,
}

impl<'a> Skin<'a> {
    /// The mesh for passes `s` apart over what the tool cuts in `region`,
    /// `share` counting [`MESH`] units. `None` when nothing is cut.
    pub fn new(
        st: &'a Setup<'a>,
        region: &'a Region2,
        s: f64,
        slopes: Slopes,
        monitor: Option<&'a dyn Monitor>,
        share: Option<&Share>,
    ) -> Option<Skin<'a>> {
        let q = &st.q;
        let tol = st.params.passes.machining_tolerance.max(1e-4);
        if region.is_empty() {
            return None;
        }
        let (rlo, rhi) = region.bbox();
        let r = q.radius();
        // The tool touches a face only with its axis within its radius of it.
        let boxes: Vec<[f64; 4]> = q
            .drive_boxes()
            .map(|b| {
                [
                    (b.min.x() - r).max(rlo.x()),
                    (b.min.y() - r).max(rlo.y()),
                    (b.max.x() + r).min(rhi.x()),
                    (b.max.y() + r).min(rhi.y()),
                ]
            })
            .filter(|b| b[0] <= b[2] && b[1] <= b[3])
            .collect();
        let (mut zlo, mut zhi) = (f64::INFINITY, f64::NEG_INFINITY);
        for b in q.drive_boxes() {
            zlo = zlo.min(b.min.z());
            zhi = zhi.max(b.max.z());
        }
        if boxes.is_empty() {
            return None;
        }
        // Fine enough for the passes and for the roundings a tool of this
        // size leaves, and no more points than there is room for.
        let want = (s / 2.2).min(r / 8.0).max(1e-3);
        let area = covered(
            &boxes,
            rlo,
            rhi,
            (4.0 * want).max((rhi - rlo).length() / 2000.0),
        );
        let e = want.max((area / MOST).sqrt());
        // Off the edges of the region by an odd part of a cell, so that no
        // line of the grid runs along the edges of the part.
        let lo = rlo + Vec2::new(-1.382, -1.293) * e;
        let size = TILE as f64 * e;
        let count = |d: f64| ((d + 2.7 * e) / size).ceil().max(1.0) as usize;
        let (tx, ty) = (count(rhi.x() - rlo.x()), count(rhi.y() - rlo.y()));
        let limit = Limit::new(region, lo, size, tx, ty);
        let mut tiles = vec![false; tx * ty];
        for b in &boxes {
            let at = |v: f64, lo: f64, n: usize| {
                (((v - lo) / size).floor().max(0.0) as usize).min(n - 1)
            };
            let (i0, i1) = (at(b[0] - e, lo.x(), tx), at(b[2] + e, lo.x(), tx));
            let (j0, j1) = (at(b[1] - e, lo.y(), ty), at(b[3] + e, lo.y(), ty));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    tiles[i + j * tx] = limit.tiles[i + j * tx] != Some(false);
                }
            }
        }
        let h = &st.heights;
        let (corner, stock) = (q.cutter().corner(), st.params.passes.stock_to_leave);
        let mut skin = Skin {
            q,
            limit,
            bottom: h.bottom,
            top: h.top,
            low: h.bottom.max(zlo + stock.min(0.0) - corner) - 1.618 * e,
            high: h.top.min(zhi + stock.max(0.0)) + 1.618 * e,
            tol,
            slopes,
            monitor,
            e,
            pts: Vec::new(),
            normals: Vec::new(),
            cut: Vec::new(),
            tris: Vec::new(),
            ends: Vec::new(),
            cubes: Cubes {
                lo: lift(lo, h.bottom),
                size: 1.0,
                of: Vec::new(),
            },
        };
        if skin.high <= skin.low {
            return None;
        }
        let units = |n: u64| {
            if let Some(s) = share {
                s.add(n);
            }
        };
        let raw = skin.raw(lo, (tx, ty), &tiles, share);
        skin.keep(raw, s);
        units(50);
        if !skin.cut.contains(&true) {
            return None;
        }
        skin.find_ends(None, share.map(|s| (s, 150)));
        if slopes.overlap > 0.0 {
            skin.widen();
        }
        skin.cut.contains(&true).then_some(skin)
    }

    /// Whether the tool may be at `p` at all.
    fn allowed(&self, p: Point3) -> bool {
        p.z() >= self.bottom - 1e-9 && p.z() <= self.top + ABOVE_TOP && self.limit.contains(xy(p))
    }

    /// Whether the slope is within the limits (inclusive).
    fn sloped(&self, t: &Touch) -> bool {
        const EPS: f64 = 1e-12;
        t.slope >= self.slopes.min - EPS && t.slope <= self.slopes.max + EPS
    }

    fn is_cut(&self, s: &Spot) -> bool {
        s.touch.on && self.sloped(&s.touch) && self.allowed(s.p)
    }

    /// [`Drop::tip`] of a hit.
    fn clamped(&self, h: Option<&Hit>) -> f64 {
        h.map_or(self.low, |h| h.tip.clamp(self.low, self.high))
    }

    /// Whether a place that [`Skin::settle`] found is on the surface, and not
    /// where the surface is cut off because it goes on above all that is cut:
    /// there the tool would be in a wall higher than the picked faces.
    fn is_real(&self, p: Point3) -> bool {
        p.z() < self.high - 1e-6
    }

    fn drop(&self, p: Point2) -> Drop {
        let h = self.q.drop(p.x(), p.y());
        Drop {
            tip: self.clamped(h.as_ref()),
            touch: h.map_or(Touch::NONE, |h| Touch {
                on: h.inner,
                slope: h.slope,
            }),
        }
    }

    /// The corners and triangles over `tiles` (`t` of them each way from
    /// `lo`).
    fn raw(&self, lo: Point2, t: (usize, usize), tiles: &[bool], share: Option<&Share>) -> Raw {
        let e = self.e;
        let (nx, ny) = (t.0 * TILE + 1, t.1 * TILE + 1);
        let cell =
            |i: usize, j: usize| i + 1 < nx && j + 1 < ny && tiles[i / TILE + j / TILE * t.0];
        let at = |i: usize, j: usize| lo + Vec2::new(i as f64, j as f64) * e;
        // The grid points in use.
        let used = |i: usize, j: usize| {
            cell(i, j)
                || i > 0 && cell(i - 1, j)
                || j > 0 && cell(i, j - 1)
                || i > 0 && j > 0 && cell(i - 1, j - 1)
        };
        let mut id = vec![u32::MAX; nx * ny];
        let mut grid: Vec<[u32; 2]> = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                if used(i, j) {
                    id[i + j * nx] = grid.len() as u32;
                    grid.push([i as u32, j as u32]);
                }
            }
        }
        // Progress of `n` pieces of work that together count `units`.
        let part = |units: u64, n: usize| {
            let done = std::sync::atomic::AtomicU64::new(0);
            move || {
                check(self.monitor);
                if let Some(s) = share {
                    let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let n = n as u64;
                    s.add((k + 1) * units / n - k * units / n);
                }
            }
        };
        let tick = part(350, grid.len().div_ceil(BATCH));
        let drops: Vec<Drop> = grid
            .par_chunks(BATCH)
            .flat_map_iter(|c| {
                tick();
                (c.iter())
                    .map(|&[i, j]| self.drop(at(i as usize, j as usize)))
                    .collect::<Vec<_>>()
            })
            .collect();
        // The sides that start at a grid point: along X, along Y, across.
        let side = |i: usize, j: usize, k: usize| -> Option<(usize, usize)> {
            let on = match k {
                0 => cell(i, j) || j > 0 && cell(i, j - 1),
                1 => cell(i, j) || i > 0 && cell(i - 1, j),
                _ => cell(i, j),
            };
            on.then_some(match k {
                0 => (i + 1, j),
                1 => (i, j + 1),
                _ => (i + 1, j + 1),
            })
        };
        let rise: f64 = (grid.par_iter().enumerate())
            .map(|(n, &[i, j])| {
                (0..3)
                    .filter_map(|k| side(i as usize, j as usize, k))
                    .map(|(a, b)| {
                        let d = (drops[id[a + b * nx] as usize].tip - drops[n].tip).abs();
                        if d > STEEP * e { (d / e).ceil() } else { 0.0 }
                    })
                    .sum::<f64>()
            })
            .collect::<Vec<_>>()
            .iter()
            .sum();
        // Levels, so far apart that there is room for the corners.
        let dz = e * (rise / (4.0 * MOST)).max(1.0);
        let tick = part(400, grid.len().div_ceil(BATCH));
        let sides: Vec<[Vec<Spot>; 3]> = (0..grid.len())
            .into_par_iter()
            .chunks(BATCH)
            .flat_map_iter(|c| {
                tick();
                c.into_iter()
                    .map(|n| {
                        let [i, j] = grid[n].map(|v| v as usize);
                        [0, 1, 2].map(|k| match side(i, j, k) {
                            None => Vec::new(),
                            Some((a, b)) => {
                                let m = id[a + b * nx] as usize;
                                self.side((at(i, j), &drops[n]), (at(a, b), &drops[m]), dz)
                            }
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut first = Vec::with_capacity(3 * grid.len());
        let mut n = grid.len() as u32;
        for s in sides.iter().flatten() {
            first.push(n);
            n += s.len() as u32;
        }
        let spots = || sides.iter().flatten().flatten();
        let mut pts: Vec<Point3> = (grid.iter().zip(&drops))
            .map(|(&[i, j], d)| lift(at(i as usize, j as usize), d.tip))
            .collect();
        pts.extend(spots().map(|s| s.p));
        let mut touch: Vec<Touch> = drops.iter().map(|d| d.touch).collect();
        touch.extend(spots().map(|s| s.touch));
        // The corners of a side from one grid point to another.
        let chain = |a: (usize, usize), b: (usize, usize)| -> Vec<u32> {
            let (f, g, back) = if a <= b { (a, b, false) } else { (b, a, true) };
            let k = match (g.0 - f.0, g.1 - f.1) {
                (1, 0) => 0,
                (0, 1) => 1,
                _ => 2,
            };
            let n = id[f.0 + f.1 * nx] as usize;
            let i0 = first[3 * n + k];
            let mut c = vec![n as u32];
            // Sorted upwards.
            let up = drops[n].tip <= drops[id[g.0 + g.1 * nx] as usize].tip;
            let m = sides[n][k].len() as u32;
            if up {
                c.extend(i0..i0 + m);
            } else {
                c.extend((i0..i0 + m).rev());
            }
            c.push(id[g.0 + g.1 * nx]);
            if back {
                c.reverse();
            }
            c
        };
        let tris: Vec<[u32; 3]> = grid
            .par_iter()
            .flat_map_iter(|&[i, j]| {
                let (i, j) = (i as usize, j as usize);
                let mut out = Vec::new();
                if cell(i, j) {
                    let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                    for t in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
                        strip(
                            t,
                            &chain,
                            |p| drops[id[p.0 + p.1 * nx] as usize].tip,
                            &pts,
                            &mut out,
                        );
                    }
                }
                out
            })
            .collect();
        Raw { pts, touch, tris }
    }

    /// The corners on the side from `a` to `b`, `dz` apart in Z, upwards.
    fn side(&self, a: (Point2, &Drop), b: (Point2, &Drop), dz: f64) -> Vec<Spot> {
        let (lo, hi) = if a.1.tip <= b.1.tip { (a, b) } else { (b, a) };
        if hi.1.tip - lo.1.tip <= STEEP * dz.max(self.e) {
            return Vec::new();
        }
        // Not right beside an end.
        let k0 = ((lo.1.tip - self.low + 0.3 * dz) / dz).ceil() as i64;
        let k1 = ((hi.1.tip - self.low - 0.3 * dz) / dz).floor() as i64;
        let zs: Vec<f64> = (k0..=k1).map(|k| self.low + k as f64 * dz).collect();
        let mut out = Vec::with_capacity(zs.len());
        self.cross((lo.0, *lo.1), (hi.0, *hi.1), &zs, &mut out);
        out.sort_by(|a, b| a.p.z().total_cmp(&b.p.z()));
        out
    }

    /// Where the tip goes through each of `zs` between `lo`, where it is not
    /// above any of them, and `hi`, where it is above all.
    fn cross(&self, lo: (Point2, Drop), hi: (Point2, Drop), zs: &[f64], out: &mut Vec<Spot>) {
        if zs.is_empty() {
            return;
        }
        check(self.monitor);
        let d = hi.0 - lo.0;
        let rise = hi.1.tip - lo.1.tip;
        let straight = |lo: &(Point2, Drop), hi: &(Point2, Drop), z: f64| {
            let t = ((z - lo.1.tip) / (hi.1.tip - lo.1.tip)).clamp(0.0, 1.0);
            let p = lo.0 + (hi.0 - lo.0) * t;
            let (a, b) = (lo.1.touch, hi.1.touch);
            let touch = if a.on == b.on && self.sloped(&a) == self.sloped(&b) {
                if t < 0.5 { a } else { b }
            } else {
                // The cut ends between them.
                self.drop(p).touch
            };
            Spot::upright(lift(p, z), touch)
        };
        if rise <= 0.1 * self.e {
            out.extend(zs.iter().map(|&z| straight(&lo, &hi, z)));
            return;
        }
        if d.length() <= 0.5 * self.tol {
            let n = d * (1.0 / d.length().max(1e-300));
            self.down(lo.0, hi.0, n, zs, out);
            return;
        }
        let m = lo.0 + d * 0.5;
        let dm = self.drop(m);
        let k = zs.partition_point(|&z| z < dm.tip);
        if (dm.tip - 0.5 * (lo.1.tip + hi.1.tip)).abs() <= 0.1 * self.e {
            // As good as straight: the mesh is no finer.
            out.extend(zs[..k].iter().map(|&z| straight(&lo, &(m, dm), z)));
            out.extend(zs[k..].iter().map(|&z| straight(&(m, dm), &hi, z)));
            return;
        }
        self.cross(lo, (m, dm), &zs[..k], out);
        self.cross((m, dm), hi, &zs[k..], out);
    }

    /// The corners at the tips `zs` beside a cliff ([`Skin::beside`]), from
    /// the top down: where the wall goes back below, a level has the touch of
    /// the one above it, as [`wall`] looks for it. Levels between two with
    /// the same touch, no farther apart than that looks, have it too.
    fn down(&self, at: Point2, inn: Point2, n: Vec2, zs: &[f64], out: &mut Vec<Spot>) {
        let far = 0.25 * self.q.radius();
        let mut above: Option<(usize, Touch)> = None;
        let mut k = zs.len();
        while k > 0 {
            check(self.monitor);
            let top = above.map_or(k - 1, |a| {
                zs.partition_point(|&z| z < zs[a.0] - far).min(k - 1)
            });
            let look = |k: usize, above: Option<(usize, Touch)>| {
                self.beside(at, inn, n, zs[k], above.map(|a| a.1))
            };
            let touch = look(top, above);
            let same = above.is_some_and(|(_, a)| {
                a.on == touch.on
                    && self.sloped(&a) == self.sloped(&touch)
                    && (a.slope - touch.slope).abs() < 0.02
            });
            let mut last = above;
            for i in (top + 1..k).rev() {
                let t = if same { touch } else { look(i, last) };
                last = Some((i, t));
                out.push(Spot::upright(lift(at, zs[i]), t));
            }
            let touch = if same || top + 1 == k {
                touch
            } else {
                look(top, last)
            };
            out.push(Spot::upright(lift(at, zs[top]), touch));
            above = Some((top, touch));
            k = top;
        }
    }

    /// What the tool touches at tip `z` beside a cliff: its axis at `out`,
    /// from where the tip is above `z` at `inn`, along `n`; `above` is what it
    /// touches a little higher, if that is known.
    fn beside(&self, out: Point2, inn: Point2, n: Vec2, z: f64, above: Option<Touch>) -> Touch {
        let Some(pin) = self.q.probe(inn.x(), inn.y()) else {
            return Touch::NONE;
        };
        let n = if pin.toward.length() > 0.5 {
            pin.toward
        } else {
            n
        };
        let at = match above {
            Some(t) => (self.q.wall_at(out, n, z, self.tol))
                .map_or(Some(t), |(slope, on)| Some(Touch { on, slope })),
            None => {
                wall(self.q, out, n, pin.tip, z, self.tol).map(|(slope, on)| Touch { on, slope })
            }
        };
        at.unwrap_or(Touch {
            on: pin.inner,
            slope: pin.slope,
        })
    }

    /// Takes over the triangles of `raw` with a corner where the tool touches
    /// a picked face and may be, for passes `s` apart.
    fn keep(&mut self, raw: Raw, s: f64) {
        check(self.monitor);
        let Raw {
            pts,
            mut touch,
            tris,
        } = raw;
        let mut normal = vec![Vec3::ZERO; pts.len()];
        for t in &tris {
            let [a, b, c] = t.map(|i| pts[i as usize]);
            let n = (b - a).cross(c - a);
            for i in t {
                normal[*i as usize] += n;
            }
        }
        check(self.monitor);
        // A corner by itself between others that are cut: the contact is on a
        // seam between two picked faces, or a tie between two faces.
        let may: Vec<bool> = pts.par_iter().map(|&p| self.allowed(p)).collect();
        let mut alone: Vec<bool> = touch.iter().zip(&may).map(|(t, &m)| m && !t.on).collect();
        for t in &tris {
            for k in 0..3 {
                let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
                let on = |i: usize| touch[i].on && may[i];
                if alone[a] && !on(b) {
                    alone[a] = false;
                }
                if alone[b] && !on(a) {
                    alone[b] = false;
                }
            }
        }
        for (t, a) in touch.iter_mut().zip(&alone) {
            t.on |= a;
        }
        let near: Vec<bool> = (touch.iter().zip(&may)).map(|(t, &m)| t.on && m).collect();
        let tris: Vec<[u32; 3]> = (tris.into_iter())
            .filter(|t| t.iter().any(|&i| near[i as usize]))
            .collect();
        let mut used = vec![false; pts.len()];
        for &i in tris.iter().flatten() {
            used[i as usize] = true;
        }
        check(self.monitor);
        self.cubes.size = reach_of(s, self.e);
        let mut order: Vec<(u64, u32)> = (0..pts.len() as u32)
            .filter(|&i| used[i as usize])
            .map(|i| (Cubes::key(self.cubes.at(pts[i as usize])), i))
            .collect();
        order.par_sort_unstable();
        check(self.monitor);
        let mut to = vec![u32::MAX; pts.len()];
        for (new, &(key, old)) in order.iter().enumerate() {
            to[old as usize] = new as u32;
            if self.cubes.of.last().is_none_or(|c| c.0 != key) {
                self.cubes.of.push((key, new as u32));
            }
        }
        self.cubes.of.push((u64::MAX, order.len() as u32));
        let old = || order.iter().map(|o| o.1 as usize);
        self.pts = old().map(|i| pts[i]).collect();
        self.normals = old()
            .map(|i| {
                let n = normal[i];
                let n = n * (1.0 / n.length().max(1e-300));
                [n.x() as f32, n.y() as f32, n.z() as f32]
            })
            .collect();
        self.cut = old()
            .map(|i| near[i] && (alone[i] || self.sloped(&touch[i])))
            .collect();
        self.tris = (tris.par_iter())
            .map(|t| {
                let t = t.map(|i| to[i as usize]);
                let k = (0..3).min_by_key(|&k| t[k]).unwrap_or(0);
                [t[k], t[(k + 1) % 3], t[(k + 2) % 3]]
            })
            .collect();
        self.tris.par_sort_unstable();
        check(self.monitor);
    }

    /// Finds where the cut ends ([`Skin::ends`]): where [`Skin::is_cut`] says
    /// so or, with `more`, where that does too.
    fn find_ends(
        &mut self,
        more: Option<&(dyn Fn(&Spot) -> bool + Sync)>,
        share: Option<(&Share, u64)>,
    ) {
        let mut sides: Vec<[u32; 2]> = (self.tris.par_iter())
            .flat_map_iter(|t| {
                (0..3)
                    .map(|k| [t[k], t[(k + 1) % 3]])
                    .filter(|&[a, b]| self.cut[a as usize] != self.cut[b as usize])
                    .map(|[a, b]| [a.min(b), a.max(b)])
            })
            .collect();
        sides.par_sort_unstable();
        sides.dedup();
        let n = sides.len().div_ceil(16) as u64;
        let done = std::sync::atomic::AtomicU64::new(0);
        self.ends = (sides.par_chunks(16))
            .flat_map_iter(|c| {
                check(self.monitor);
                if let Some((s, units)) = share {
                    let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    s.add((k + 1) * units / n - k * units / n);
                }
                (c.iter())
                    .map(|&[a, b]| {
                        let (i, o) = if self.cut[a as usize] { (a, b) } else { (b, a) };
                        ([a, b], self.end(self.node(i), self.node(o), more))
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
    }

    /// The last place that is cut on the way from the corner `i` to `o`.
    fn end(&self, i: Node, o: Node, more: Option<&(dyn Fn(&Spot) -> bool + Sync)>) -> Point3 {
        let len = (o.0 - i.0).length();
        let (mut lo, mut hi, mut p) = (0.0, 1.0, i.0);
        while (hi - lo) * len > 0.5 * self.tol {
            check(self.monitor);
            let t = 0.5 * (lo + hi);
            let (m, n) = between(&i, &o, t);
            // Where the way leaves the region no drop is needed.
            let ok = self.settle(m, n, 0.6 * len, 0.1 * self.tol).filter(|s| {
                self.is_cut(s) || more.is_some_and(|f| s.touch.on && self.allowed(s.p) && f(s))
            });
            match ok {
                Some(s) => (lo, p) = (t, s.p),
                None => hi = t,
            }
        }
        p
    }

    /// Lets the cut go on beyond the slope limits by [`Slopes::overlap`],
    /// where the tool still touches a picked face.
    fn widen(&mut self) {
        let ov = self.slopes.overlap;
        let lines: Vec<(Point3, Point3)> = self.outline();
        let near = Near::new(&lines, ov + 2.0 * self.e, ov + 2.0 * self.e, self.cubes.lo);
        let within = |p: Point3| near.nearest(&lines, p).is_some_and(|(d, _)| d <= ov);
        let cut: Vec<bool> = (0..self.pts.len())
            .into_par_iter()
            .map(|i| {
                if self.cut[i] || !within(self.pts[i]) {
                    return self.cut[i];
                }
                check(self.monitor);
                let (p, n) = self.node(i as u32);
                self.settle(p, n, self.e, 0.1 * self.tol)
                    .is_some_and(|s| s.touch.on && self.allowed(s.p))
            })
            .collect();
        self.cut = cut;
        self.find_ends(Some(&|s: &Spot| within(s.p)), None);
    }

    /// The pieces of the line where the cut ends.
    fn outline(&self) -> Vec<(Point3, Point3)> {
        let at = |a: u32, b: u32| {
            let i = self
                .ends
                .binary_search_by_key(&[a.min(b), a.max(b)], |e| e.0);
            i.ok().map(|i| self.ends[i].1)
        };
        (self.tris.iter())
            .filter_map(|t| {
                let mut p = (0..3).filter_map(|k| at(t[k], t[(k + 1) % 3]));
                Some((p.next()?, p.next()?))
            })
            .collect()
    }

    /// The triangles whose lowest corner is one of `at`.
    pub fn tris_of(&self, at: &std::ops::Range<u32>) -> &[[u32; 3]] {
        let from = self.tris.partition_point(|t| t[0] < at.start);
        let to = self.tris.partition_point(|t| t[0] < at.end);
        &self.tris[from..to]
    }

    /// How far a pass may be off the mesh lines it is made of.
    pub fn fine(&self, s: f64) -> f64 {
        (0.005 * s).min(0.25 * self.tol)
    }

    /// Corner `i` and its normal.
    pub fn node(&self, i: u32) -> Node {
        let n = self.normals[i as usize].map(f64::from);
        (self.pts[i as usize], Vec3::new(n[0], n[1], n[2]))
    }

    /// The normal of the corner nearest `p`, within a cell or two.
    fn normal_near(&self, p: Point3) -> Option<Vec3> {
        let r = self.cubes.size.min(2.5 * self.e);
        let v = Vec3::new(r, r, r);
        let (a, b) = (self.cubes.at(p - v), self.cubes.at(p + v));
        let mut best: Option<(f64, u32)> = None;
        for z in a[2]..=b[2] {
            for y in a[1]..=b[1] {
                for x in a[0]..=b[0] {
                    for i in self.cubes.corners(Cubes::key([x, y, z])) {
                        let d = (self.pts[i as usize] - p).length();
                        if d <= r && best.is_none_or(|b| (d, i) < b) {
                            best = Some((d, i));
                        }
                    }
                }
            }
        }
        best.map(|(_, i)| self.node(i).1)
    }

    /// The place of the tool-centre surface on the line through `x` along
    /// `n`, no more than `reach` from `x`: the tip there is not in the model,
    /// and `fine` further in it would be.
    pub fn settle(&self, x: Point3, n: Vec3, reach: f64, fine: f64) -> Option<Spot> {
        let side = Vec2::new(n.x(), n.y());
        if side.length() < 0.02 || n.z() > 0.9998 {
            let h = self.q.drop(x.x(), x.y());
            let tip = self.clamped(h.as_ref());
            return ((tip - x.z()).abs() <= reach).then(|| Spot::on(lift(xy(x), tip), h.as_ref()));
        }
        // How far the tip is above the surface at `x + n t`: rises with `t`.
        let at = |t: f64| {
            let p = x + n * t;
            let h = self.q.drop(p.x(), p.y());
            let tip = self.clamped(h.as_ref());
            (p, p.z() - tip, tip, h)
        };
        // Where the surface would be if it went on as it is at `t`.
        let next = |t: f64, f: f64, h: Option<&Hit>| {
            let rate = n.z() - h.map_or(0.0, |h| h.grad.x() * n.x() + h.grad.y() * n.y());
            (rate > 1e-6).then(|| t - f / rate)
        };
        let done = |(p, f, tip, h): (Point3, f64, f64, Option<Hit>)| {
            (f.abs() <= fine).then(|| Spot::on(lift(xy(p), tip), h.as_ref()))
        };
        let first = at(0.0);
        if let Some(s) = done(first) {
            return Some(s);
        }
        // Bracket: `lo` in the model, `hi` out of it.
        let sign = if first.1 < 0.0 { 1.0 } else { -1.0 };
        let mut near = (0.0, first);
        let guess = next(0.0, first.1, first.3.as_ref()).filter(|g| g * sign > 0.0);
        let mut step = match guess {
            Some(g) if g.abs() <= reach => 1.02 * g.abs() + 1e-6,
            _ => (reach / 16.0).max(2e-6),
        };
        let mut far = None;
        while far.is_none() {
            let t = near.0 + sign * step;
            let t = t.clamp(-reach, reach);
            if (t - near.0).abs() < 1e-9 {
                return None;
            }
            let v = at(t);
            if let Some(s) = done(v) {
                return Some(s);
            }
            if (v.1 < 0.0) == (first.1 < 0.0) {
                near = (t, v);
                step *= 2.0;
            } else {
                far = Some((t, v));
            }
        }
        let far = far?;
        let (mut lo, mut hi) = if sign > 0.0 { (near, far) } else { (far, near) };
        let mut half = false;
        while hi.0 - lo.0 > fine {
            let width = hi.0 - lo.0;
            let mid = 0.5 * (lo.0 + hi.0);
            // From the nearer side, else in the middle.
            let v = if hi.1.1 < -lo.1.1 { &hi } else { &lo };
            let t = (!half)
                .then(|| next(v.0, v.1.1, v.1.3.as_ref()))
                .flatten()
                .filter(|t| *t > lo.0 + 1e-3 * width && *t < hi.0 - 1e-3 * width)
                .unwrap_or(mid);
            let v = at(t);
            if let Some(s) = done(v) {
                return Some(s);
            }
            if v.1 < 0.0 {
                lo = (t, v);
            } else {
                hi = (t, v);
            }
            half = hi.0 - lo.0 > 0.5 * width;
        }
        let (p, _, tip, h) = hi.1;
        // Beside a cliff, or on a slope that a micrometre is too much for.
        if p.z() - tip <= 1e-3 {
            return Some(Spot::on(p, h.as_ref()));
        }
        let touch = self.beside(
            xy(p),
            xy(lo.1.0),
            side * (-1.0 / side.length()),
            p.z(),
            None,
        );
        Some(Spot::upright(p, touch))
    }

    /// Whether the tip at `x` is within `lim` of the tool-centre surface,
    /// whose normal is about `n`, and not in the model by more.
    /// `None` if not, else the normal of the surface there if it is the drop.
    fn close(&self, x: Point3, n: Vec3, lim: f64) -> Option<Option<Vec3>> {
        let hit = self.q.drop(x.x(), x.y());
        let tip = |h: Option<Hit>| h.map_or(f64::NEG_INFINITY, |h| h.tip);
        let up = x.z() - tip(hit);
        let face = (hit.map(|h| facing(&h))).filter(|n| up.abs() * n.z() <= lim);
        if up.abs() <= lim {
            return Some(face);
        }
        if up < 0.0 {
            // A tool smaller by `lim` all round, about the same place, goes
            // there: this one is in the model by no more than that.
            return (self.q.held(x.x(), x.y(), lim) <= x.z() + 1e-9).then_some(face);
        }
        // Never lower than `bottom`, whatever is below.
        let y = x - n * lim;
        let near = y.z() <= tip(self.q.drop(y.x(), y.y()))
            || y.z() <= self.bottom && x.z() <= self.bottom + lim;
        near.then_some(face)
    }

    /// Whether the straight move from `a` to `b` follows the surface, which
    /// has the normals `faces` at its ends: drops along it find it near, and
    /// the slopes at two of them next to each other leave no room for a
    /// crease between them, which neither would see.
    fn follows(&self, a: &Node, b: &Node, faces: [Option<Vec3>; 2]) -> bool {
        let lim = 0.25 * self.tol;
        let len = (b.0 - a.0).length();
        let k = (len / drop_spacing(self.q.radius(), self.tol)).ceil() as usize;
        let k = k.max(2);
        let u = (b.0 - a.0) * (1.0 / len);
        // How fast the surface rises over the chord.
        let rate = |n: Vec3, face: Option<Vec3>| {
            let (n, f) = (n - u * n.dot(u), face?);
            let up = f.dot(n) / n.length();
            (up > 0.05).then(|| -f.dot(u) / up)
        };
        let mut rates = vec![None; k + 1];
        (rates[0], rates[k]) = (rate(a.1, faces[0]), rate(b.1, faces[1]));
        // The middle first: it fails the most.
        for i in std::iter::once(k / 2).chain((1..k).filter(|&i| i != k / 2)) {
            check(self.monitor);
            let (m, n) = between(a, b, i as f64 / k as f64);
            let Some(face) = self.close(m, n, lim) else {
                return false;
            };
            rates[i] = rate(n, face);
        }
        let step = len / k as f64;
        rates.windows(2).all(|r| match *r {
            [Some(a), Some(b)] => bulge(a * step, -b * step) <= lim,
            _ => true,
        })
    }

    /// `line` with more points where a straight piece of it goes out of the
    /// region, as at a corner of the region that the mesh cuts off: along the
    /// outline of the region there.
    fn within(&self, line: &[Node]) -> Vec<Node> {
        let lim = 0.25 * self.tol;
        let region = self.limit.region;
        let mut out: Vec<Node> = line.first().copied().into_iter().collect();
        for w in line.windows(2) {
            let mut at = w[0];
            let mut stack = vec![(w[1], 0)];
            while let Some((to, depth)) = stack.pop() {
                check(self.monitor);
                let len = (to.0 - at.0).length();
                let n = (2.0 * len / self.e).ceil().max(2.0) as usize;
                // The farthest out.
                let mut worst = (lim, None);
                if depth < 24 {
                    for i in 1..n {
                        let m = between(&at, &to, i as f64 / n as f64);
                        let p = xy(m.0);
                        if !self.limit.contains(p) {
                            let d = region.boundary_distance(p);
                            if d > worst.0 {
                                worst = (d, Some(m));
                            }
                        }
                    }
                }
                let Some(m) = worst.1 else {
                    out.push(to);
                    at = to;
                    continue;
                };
                let p = xy(m.0);
                let q = (region.segs())
                    .map(|s| seg_nearest(&s, p))
                    .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
                    .unwrap_or(p);
                let d = self.drop(q);
                // On a cliff the height is that of the piece.
                let z = if (d.tip - m.0.z()).abs() <= self.e {
                    d.tip
                } else {
                    m.0.z()
                };
                stack.push((to, depth + 1));
                stack.push(((lift(q, z), m.1), depth + 1));
            }
        }
        out
    }

    /// The path along the surface through `line`: exact at every point and
    /// within a quarter of the tolerance between. In pieces where a place
    /// cannot be passed so. `share` counts two units for a point of `line`.
    pub fn trace(&self, line: &[Node], share: Option<&Share>) -> Vec<Vec<Point3>> {
        let exact: Vec<(Node, Option<Vec3>)> = (self.within(line).iter())
            .filter_map(|&(p, n)| {
                check(self.monitor);
                if let Some(s) = share {
                    s.add(1);
                }
                let s = (self.settle(p, n, 2.5 * self.e, SIDE)).filter(|s| self.is_real(s.p))?;
                // Rounding must not put it below the bottom.
                Some(((lift(xy(s.p), s.p.z().max(self.bottom)), n), s.face))
            })
            .collect();
        let mut out: Vec<Vec<Point3>> = Vec::new();
        let mut cur: Vec<Point3> = exact.first().map(|e| e.0.0).into_iter().collect();
        for w in exact.windows(2) {
            if let Some(s) = share {
                s.add(1);
            }
            let mut stack = vec![(w[1], 0)];
            let mut at = w[0];
            while let Some((to, depth)) = stack.pop() {
                let ((a, na), (b, nb)) = (at, to);
                let len = (b.0 - a.0).length();
                if len <= 1e-7 {
                    continue;
                }
                // The middle of a chord this short is in the model by no more
                // than half its length.
                if len <= 0.25 * self.tol || self.follows(&a, &b, [na, nb]) {
                    cur.push(b.0);
                    at = to;
                    continue;
                }
                let (m, n) = between(&a, &b, 0.5);
                let mid = (self.settle(m, n, (0.75 * len).max(2.0 * self.tol), SIDE)).filter(|s| {
                    let p = s.p;
                    depth < 40
                        && self.is_real(p)
                        && (p - a.0).length() > 1e-7
                        && (p - b.0).length() > 1e-7
                });
                match mid {
                    Some(s) => {
                        let p = lift(xy(s.p), s.p.z().max(self.bottom));
                        stack.push((to, depth + 1));
                        stack.push((((p, n), s.face), depth + 1));
                    }
                    None => {
                        out.push(std::mem::replace(&mut cur, vec![b.0]));
                        at = to;
                    }
                }
            }
        }
        out.push(cur);
        out.retain(|l| l.len() > 1);
        out
    }

    /// A way along the surface from `a` to `b`, both on it, on picked faces
    /// all along: near the straight line between them if there is one, else
    /// over the one in the XY plane.
    pub fn link(&self, a: Point3, b: Point3) -> Option<Vec<Point3>> {
        self.way(a, b).or_else(|| self.over(a, b))
    }

    fn may_pass(&self, s: &Spot) -> bool {
        s.touch.on && self.allowed(s.p)
    }

    /// The way over the straight line from `a` to `b` in the XY plane.
    fn over(&self, a: Point3, b: Point3) -> Option<Vec<Point3>> {
        let (pa, pb) = (xy(a), xy(b));
        let n = ((pb - pa).length() / self.e).ceil().max(1.0) as usize;
        let mut line: Vec<Node> = Vec::with_capacity(n + 1);
        for k in 0..=n {
            check(self.monitor);
            let p = pa + (pb - pa) * (k as f64 / n as f64);
            let h = self.q.drop(p.x(), p.y())?;
            let at = lift(p, h.tip);
            if k > 0 && k < n && !(h.inner && self.allowed(at)) {
                return None;
            }
            line.push((at, facing(&h)));
        }
        // The ends may be beside a cliff, where the drop is another place.
        line[0].0 = a;
        line[n].0 = b;
        self.joined(&line, a, b)
    }

    /// The path through `line`, from `a` to `b`, if it is in one piece.
    fn joined(&self, line: &[Node], a: Point3, b: Point3) -> Option<Vec<Point3>> {
        let mut way = self.trace(line, None);
        let mut way = (way.len() == 1).then(|| way.remove(0))?;
        let k = way.len() - 1;
        if (way[0] - a).length() > 1e-5 || (way[k] - b).length() > 1e-5 {
            return None;
        }
        (way[0], way[k]) = (a, b);
        Some(way)
    }

    /// The way near the straight line from `a` to `b`.
    fn way(&self, a: Point3, b: Point3) -> Option<Vec<Point3>> {
        let len = (b - a).length();
        let n = (len / self.e).ceil().max(1.0) as usize;
        let (na, nb) = (self.normal_near(a)?, self.normal_near(b)?);
        let mut line: Vec<Node> = vec![(a, na)];
        let mut last = na;
        for k in 1..n {
            let m = a.lerp(b, k as f64 / n as f64);
            // Off the chord by no more than a few cells.
            let s = self.settle(m, self.normal_near(m).unwrap_or(last), 3.0 * self.e, SIDE)?;
            last = self.normal_near(s.p)?;
            if !self.may_pass(&s) {
                return None;
            }
            line.push((s.p, last));
        }
        line.push((b, nb));
        let way = self.joined(&line, a, b)?;
        let long: f64 = way.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        (long <= 2.0 * len + self.e).then_some(way)
    }
}

/// How far a pass is felt on the mesh: the passes it gives, what is left
/// over at a [`SPARE`] and the longest side.
pub(crate) fn reach_of(s: f64, e: f64) -> f64 {
    (ahead(s, e) as f64 + 2.5 * SPARE) * s + 3.1 * e
}

/// A part less than this many stepovers wider than a pass is not given one:
/// the middle of it has the next ([`crate::rings`]).
pub(crate) const SPARE: f64 = 0.1;

/// How many passes are found from one: so many that the last is more than a
/// side of the mesh away.
pub(crate) fn ahead(s: f64, e: f64) -> usize {
    ((2.15 * e / s).ceil() as usize).max(1)
}

/// The point `t` of the way from `a` to `b`, and the normal there.
pub(crate) fn between(a: &Node, b: &Node, t: f64) -> Node {
    let n = a.1 * (1.0 - t) + b.1 * t;
    let l = n.length();
    let n = if l > 1e-6 { n * (1.0 / l) } else { a.1 };
    (a.0.lerp(b.0, t), n)
}

/// The triangles of the grid triangle `t` (anti-clockwise), whose sides hold
/// more corners: strips from its highest corner down.
fn strip(
    t: [(usize, usize); 3],
    chain: &impl Fn((usize, usize), (usize, usize)) -> Vec<u32>,
    tip: impl Fn((usize, usize)) -> f64,
    pts: &[Point3],
    out: &mut Vec<[u32; 3]>,
) {
    let top = (0..3)
        .max_by(|&a, &b| tip(t[a]).total_cmp(&tip(t[b])))
        .unwrap_or(0);
    let low = (0..3)
        .filter(|&k| k != top)
        .min_by(|&a, &b| tip(t[a]).total_cmp(&tip(t[b])))
        .unwrap_or(0);
    let mid = 3 - top - low;
    let long = chain(t[top], t[low]);
    let mut short = chain(t[top], t[mid]);
    short.extend(&chain(t[mid], t[low])[1..]);
    // Down the long side and up the others is anti-clockwise, or not.
    let ccw = (top + 1) % 3 == low;
    let z = |i: u32| pts[i as usize].z();
    let (mut i, mut j) = (0, 0);
    while i + 1 < long.len() || j + 1 < short.len() {
        // The highest and the lowest corner are on both sides: neither gets
        // a fan over the corners of one side, which are in line with it.
        let on_long = if j + 1 >= short.len() || j > 0 && i == 0 && long.len() > 2 {
            true
        } else if i + 1 >= long.len() || i > 0 && j == 0 {
            false
        } else if i + 2 >= long.len() || j + 2 >= short.len() {
            j + 2 >= short.len()
        } else {
            z(long[i + 1]) >= z(short[j + 1])
        };
        let (a, b) = (long[i], short[j]);
        let c = if on_long {
            i += 1;
            long[i]
        } else {
            j += 1;
            short[j]
        };
        if a != b && a != c && b != c {
            out.push(if ccw { [a, c, b] } else { [a, b, c] });
        }
    }
}

/// The area that `boxes` cover, about, counted in squares of `size`.
fn covered(boxes: &[[f64; 4]], lo: Point2, hi: Point2, size: f64) -> f64 {
    let n = |d: f64| (d / size).floor() as usize + 1;
    let (nx, ny) = (n(hi.x() - lo.x()), n(hi.y() - lo.y()));
    let mut on = vec![false; nx * ny];
    for b in boxes {
        let at = |v: f64, lo: f64, n: usize| (((v - lo) / size).max(0.0) as usize).min(n - 1);
        for j in at(b[1], lo.y(), ny)..=at(b[3], lo.y(), ny) {
            for i in at(b[0], lo.x(), nx)..=at(b[2], lo.x(), nx) {
                on[i + j * nx] = true;
            }
        }
    }
    on.iter().filter(|&&o| o).count() as f64 * size * size
}

/// Which of some straight pieces are near a place, by cubes.
#[derive(Debug)]
pub(crate) struct Near {
    lo: Point3,
    size: f64,
    /// The cubes with pieces within reach, sorted, and the pieces of each.
    cubes: Vec<(u64, u32)>,
    pieces: Vec<u32>,
}

impl Near {
    /// For places up to `reach` from the pieces, by cubes of `size` from `lo`.
    pub fn new(of: &[(Point3, Point3)], reach: f64, size: f64, lo: Point3) -> Near {
        let grid = Cubes {
            lo,
            size,
            of: Vec::new(),
        };
        let mut at: Vec<(u64, u32)> = (of.par_iter().enumerate())
            .flat_map_iter(|(i, (a, b))| {
                let v = Vec3::new(reach, reach, reach);
                let lo = Point3::new(a.x().min(b.x()), a.y().min(b.y()), a.z().min(b.z())) - v;
                let hi = Point3::new(a.x().max(b.x()), a.y().max(b.y()), a.z().max(b.z())) + v;
                let (lo, hi) = (grid.at(lo), grid.at(hi));
                let mut out = Vec::new();
                for z in lo[2]..=hi[2] {
                    for y in lo[1]..=hi[1] {
                        out.extend((lo[0]..=hi[0]).map(|x| (Cubes::key([x, y, z]), i as u32)));
                    }
                }
                out
            })
            .collect();
        at.par_sort_unstable();
        let mut cubes: Vec<(u64, u32)> = Vec::new();
        for (k, (key, _)) in at.iter().enumerate() {
            if cubes.last().is_none_or(|c| c.0 != *key) {
                cubes.push((*key, k as u32));
            }
        }
        Near {
            lo,
            size,
            cubes,
            pieces: at.into_iter().map(|a| a.1).collect(),
        }
    }

    /// The cubes with pieces, and the pieces near each.
    pub fn cubes(&self) -> impl IndexedParallelIterator<Item = (u64, &[u32])> + '_ {
        (0..self.cubes.len())
            .into_par_iter()
            .map(|i| (self.cubes[i].0, self.of(i)))
    }

    fn of(&self, i: usize) -> &[u32] {
        let end = (self.cubes.get(i + 1)).map_or(self.pieces.len(), |c| c.1 as usize);
        &self.pieces[self.cubes[i].1 as usize..end]
    }

    /// The nearest piece of `of` to `p` and how far it is, if one is within
    /// reach.
    pub fn nearest(&self, of: &[(Point3, Point3)], p: Point3) -> Option<(f64, u32)> {
        let grid = Cubes {
            lo: self.lo,
            size: self.size,
            of: Vec::new(),
        };
        let key = Cubes::key(grid.at(p));
        let i = self.cubes.binary_search_by_key(&key, |c| c.0).ok()?;
        nearest(of, self.of(i), p)
    }
}

/// The nearest to `p` of the `some` of the pieces `of`, and how far it is.
pub(crate) fn nearest(of: &[(Point3, Point3)], some: &[u32], p: Point3) -> Option<(f64, u32)> {
    let mut best: Option<(f64, u32)> = None;
    for &i in some {
        let (a, b) = of[i as usize];
        let v = on_piece(p, a, b) - p;
        let d = v.dot(v);
        if best.is_none_or(|b| (d, i) < b) {
            best = Some((d, i));
        }
    }
    best.map(|(d, i)| (d.sqrt(), i))
}

/// The point of the straight piece from `a` to `b` nearest `p`.
pub(crate) fn on_piece(p: Point3, a: Point3, b: Point3) -> Point3 {
    let d = b - a;
    let l2 = d.dot(d);
    let t = if l2 > 0.0 {
        ((p - a).dot(d) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    a + d * t
}
