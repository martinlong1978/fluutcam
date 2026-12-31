// SPDX-License-Identifier: MIT OR Apache-2.0

//! The top map of an in-process stock (D08 §7, CH-14, #47).
//!
//! A grid that holds, per cell, a height above which the cell has no
//! material: Z over XY cells for planar stock, the radius over (X, θ) cells
//! for the stock of a rotary Setup (θ is the part angle that A turns to the
//! top, as in the cylindrical layers). Every toolpath that cuts lowers it,
//! so it follows the 3-D finishing and rotary types, which the layered
//! regions do not.
//!
//! - **Never below the material.** A cut lowers a cell only to a height
//!   that one real tool position clears over the whole cell, and only where
//!   the whole cell lies inside the tool's footprint. Values are `f32`,
//!   rounded up.
//! - **Queries** descend a max pyramid, so the highest material within a
//!   radius costs about the radius over the cell size.
//! - Cells are at least [`MIN_CELL`] and a map has at most about
//!   [`MAX_CELLS`] cells; the grid reaches 1.5 cells past the stock, so no
//!   cell edge lies on the stock's edge, and the outer ring of cells holds
//!   no material.

use crate::radial::sector_top;
use crate::region::{Loop2, Region2, Vertex};
use fluut_geom::{Point2, Point3};
use fluut_model::tools::{Tool, ToolShape};
use fluut_path::{AxisPos, Motion, Segment, linearize};
use rayon::prelude::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// The smallest cell, mm.
pub const MIN_CELL: f64 = 0.2;
/// About the most cells a map has.
pub const MAX_CELLS: f64 = 1.0e6;
/// Rows of level 0 per unit of parallel carving.
const BAND: usize = 8;

/// What the values of a map are.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum MapKind {
    /// Z over XY.
    Planar,
    /// The radius about X over (x, θ), θ in radians.
    Cylindrical,
}

/// The lower surface of a tool above its tip: an upper bound of the true
/// one, so a cut never seems to reach lower than it does.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Profile {
    pub radius: f64,
    shape: Shape,
    /// The height above the tip where the flutes end, and the radius of the
    /// tool from there up as the collision check keeps it clear: what is
    /// farther out than that and higher than the flutes reach is not cut
    /// (#248). `None` when the tool cuts all the way up.
    pub flutes: Option<(f64, f64)>,
}

#[derive(Copy, Clone, PartialEq, Debug)]
enum Shape {
    /// A flat bottom out to `flat`, then a corner of radius `corner`.
    Round { flat: f64, corner: f64 },
    /// Flat out to `tip`, then rising `slope` per mm, plus `add`.
    Cone { tip: f64, slope: f64, add: f64 },
    /// The same height everywhere.
    Level(f64),
}

impl Profile {
    pub fn of(tool: &Tool) -> Profile {
        let r = tool.radius().max(0.0);
        let shape = match tool.shape {
            ToolShape::Flat | ToolShape::Ball | ToolShape::Bull => {
                let c = tool.corner_radius().clamp(0.0, r);
                Shape::Round {
                    flat: r - c,
                    corner: c,
                }
            }
            ToolShape::V | ToolShape::Taper => match tool.v_angle() {
                Some(a) => Shape::Cone {
                    tip: tool.tip_radius().min(r),
                    slope: 1.0 / libm::tan(a),
                    // A taper's tip corner, left out of the cone, lies
                    // under it by at most its radius.
                    add: if tool.shape == ToolShape::Taper {
                        tool.corner_radius().max(0.0)
                    } else {
                        0.0
                    },
                },
                None => Shape::Level(tool.profile_height()),
            },
            ToolShape::Drill => {
                let half = (0.5 * tool.point_angle()).to_radians();
                if half > 0.0 && half < FRAC_PI_2 {
                    Shape::Cone {
                        tip: 0.0,
                        slope: 1.0 / libm::tan(half),
                        add: 0.0,
                    }
                } else {
                    Shape::Level(0.0)
                }
            }
        };
        let parts = tool.parts();
        let flutes = match (parts.flute_length, parts.shank) {
            (Some(f), None) => Some((f.max(tool.profile_height()), r - fluut_path::FLUTE_GAP)),
            // A wider shank stays clear of all there is above the flutes.
            _ => None,
        };
        Profile {
            radius: r,
            shape,
            flutes,
        }
    }

    /// Whether a cut at the height `z` takes material away that goes up to
    /// `top`, at the distance `d` from the axis.
    fn reaches(&self, d: f64, z: f64, top: f64) -> bool {
        self.flutes
            .is_none_or(|(f, clear)| d <= clear || top <= z + f + fluut_path::TOUCH)
    }

    /// A flat cutter of radius `r`.
    pub fn flat(r: f64) -> Profile {
        Profile {
            radius: r,
            shape: Shape::Round {
                flat: r,
                corner: 0.0,
            },
            flutes: None,
        }
    }

    /// A ball cutter of radius `r`.
    pub fn ball(r: f64) -> Profile {
        Profile {
            radius: r,
            shape: Shape::Round {
                flat: 0.0,
                corner: r,
            },
            flutes: None,
        }
    }

    /// The height of the bottom above the tip at `d` from the axis
    /// (`d <= radius`).
    pub fn h(&self, d: f64) -> f64 {
        match self.shape {
            Shape::Round { flat, corner } => {
                let e = (d - flat).max(0.0).min(corner);
                corner - (corner * corner - e * e).max(0.0).sqrt()
            }
            Shape::Cone { tip, slope, add } => (d - tip).max(0.0) * slope + add,
            Shape::Level(h) => h,
        }
    }
}

/// Cells changed by a cut: columns `i0..i1`, rows `j0..j1`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Dirty {
    pub i0: usize,
    pub i1: usize,
    pub j0: usize,
    pub j1: usize,
}

impl Dirty {
    fn join(self, o: Dirty) -> Dirty {
        Dirty {
            i0: self.i0.min(o.i0),
            i1: self.i1.max(o.i1),
            j0: self.j0.min(o.j0),
            j1: self.j1.max(o.j1),
        }
    }
}

/// The top of the material over a grid.
#[derive(Clone, Debug, PartialEq)]
pub struct TopMap {
    pub kind: MapKind,
    pub(super) x0: f64,
    pub(super) y0: f64,
    pub(super) dx: f64,
    pub(super) dy: f64,
    pub(super) nx: usize,
    pub(super) ny: usize,
    /// Level 0 holds the cells (row-major, `j * nx + i`); level `k + 1`
    /// the maximum of each 2 × 2 block of level `k`.
    pub(super) levels: Arc<Vec<Vec<f32>>>,
    /// The lowest cell with material (+∞ when none).
    low: f32,
    /// Cells inside the stock's outline may hold no material (maps made
    /// by a turn or a revolution); otherwise only the margin has none.
    holes: bool,
}

/// `v` as `f32`, rounded up.
pub(crate) fn up(v: f64) -> f32 {
    let f = v as f32;
    if f64::from(f) < v { f.next_up() } else { f }
}

/// A node of the pyramid: its box, in the map's coordinates.
#[derive(Copy, Clone, Debug)]
struct NodeBox {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

/// Cell size for a stock of `w` × `h`.
fn cell_size(w: f64, h: f64) -> f64 {
    (w.max(0.0) * h.max(0.0) / MAX_CELLS).sqrt().max(MIN_CELL)
}

/// Cells along an extent of `w` with 1.5 cells of margin each side.
pub(super) fn count(w: f64, g: f64) -> usize {
    ((w.max(0.0) / g).ceil() as usize + 3).max(3)
}

impl TopMap {
    fn build(
        kind: MapKind,
        (x0, y0): (f64, f64),
        (dx, dy): (f64, f64),
        (nx, ny): (usize, usize),
        cells: Vec<f32>,
    ) -> TopMap {
        let mut m = TopMap {
            kind,
            x0,
            y0,
            dx,
            dy,
            nx,
            ny,
            levels: Arc::new(vec![cells]),
            low: f32::INFINITY,
            holes: false,
        };
        m.low = m.levels[0]
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(f32::INFINITY, f32::min);
        m.rebuild_all();
        m
    }

    /// Planar: the cells of a stock turned into its frame, square, `g` wide.
    pub(super) fn with_holes(
        corner: (f64, f64),
        g: f64,
        size: (usize, usize),
        cells: Vec<f32>,
    ) -> TopMap {
        let mut m = TopMap::build(MapKind::Planar, corner, (g, g), size, cells);
        m.holes = true;
        m
    }

    /// The block of `x0..x1` × `y0..y1` up to `top`.
    pub fn planar(x0: f64, y0: f64, x1: f64, y1: f64, top: f64) -> TopMap {
        let g = cell_size(x1 - x0, y1 - y0);
        let (nx, ny) = (count(x1 - x0, g), count(y1 - y0, g));
        let (ox, oy) = (x0 - 1.5 * g, y0 - 1.5 * g);
        let t = up(top);
        let mut cells = vec![f32::NEG_INFINITY; nx * ny];
        for j in 0..ny {
            let (a, b) = (oy + j as f64 * g, oy + (j + 1) as f64 * g);
            if b <= y0 || a >= y1 {
                continue;
            }
            for i in 0..nx {
                let (c, d) = (ox + i as f64 * g, ox + (i + 1) as f64 * g);
                if d > x0 && c < x1 {
                    cells[j * nx + i] = t;
                }
            }
        }
        TopMap::build(MapKind::Planar, (ox, oy), (g, g), (nx, ny), cells)
    }

    /// The cylinder of `radius` about X from `x0` to `x1`.
    pub fn cylindrical(radius: f64, x0: f64, x1: f64) -> TopMap {
        let g = cell_size(x1 - x0, TAU * radius);
        let nx = count(x1 - x0, g);
        let ny = ((TAU * radius / g).ceil() as usize).max(16);
        let dy = TAU / ny as f64;
        let ox = x0 - 1.5 * g;
        let t = up(radius);
        let mut cells = vec![f32::NEG_INFINITY; nx * ny];
        for i in 0..nx {
            let (c, d) = (ox + i as f64 * g, ox + (i + 1) as f64 * g);
            if d > x0 && c < x1 && radius > 0.0 {
                for j in 0..ny {
                    cells[j * nx + i] = t;
                }
            }
        }
        // Row j covers θ from (j − ½)·dy: row 0 holds θ = 0.
        TopMap::build(
            MapKind::Cylindrical,
            (ox, -0.5 * dy),
            (g, dy),
            (nx, ny),
            cells,
        )
    }

    /// Planar: the solid of revolution about X made of the `pieces`
    /// `(x0, x1, radius)`.
    pub fn revolved(pieces: &[(f64, f64, f64)]) -> TopMap {
        let rho = pieces.iter().map(|p| p.2).fold(0.0, f64::max);
        let x0 = pieces.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let x1 = pieces.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        if rho <= 0.0 || x0 >= x1 {
            return TopMap::planar(0.0, 0.0, 0.0, 0.0, f64::NEG_INFINITY);
        }
        let g = cell_size(x1 - x0, 2.0 * rho);
        let (nx, ny) = (count(x1 - x0, g), count(2.0 * rho, g));
        let (ox, oy) = (x0 - 1.5 * g, -rho - 1.5 * g);
        let mut cells = vec![f32::NEG_INFINITY; nx * ny];
        for j in 0..ny {
            let (a, b) = (oy + j as f64 * g, oy + (j + 1) as f64 * g);
            // The smallest |y| in the row.
            let m = if a <= 0.0 && b >= 0.0 {
                0.0
            } else {
                a.abs().min(b.abs())
            };
            for i in 0..nx {
                let (c, d) = (ox + i as f64 * g, ox + (i + 1) as f64 * g);
                let top = pieces
                    .iter()
                    .filter(|p| p.1 > c && p.0 < d && p.2 > m)
                    .map(|p| (p.2 * p.2 - m * m).sqrt())
                    .fold(f64::NEG_INFINITY, f64::max);
                if top.is_finite() {
                    cells[j * nx + i] = up(top);
                }
            }
        }
        let mut m = TopMap::build(MapKind::Planar, (ox, oy), (g, g), (nx, ny), cells);
        m.holes = true;
        m
    }

    /// The cell size along X (and Y for planar maps), mm.
    pub fn cell(&self) -> f64 {
        self.dx
    }

    /// The value of the cell holding `(x, y)` (θ for cylindrical maps),
    /// `None` outside the grid or where it has no material.
    pub fn value_at(&self, x: f64, y: f64) -> Option<f64> {
        let i = ((x - self.x0) / self.dx).floor();
        let mut j = ((y - self.y0) / self.dy).floor();
        if self.kind == MapKind::Cylindrical {
            j = j.rem_euclid(self.ny as f64);
        }
        if i < 0.0 || j < 0.0 || i >= self.nx as f64 || j >= self.ny as f64 {
            return None;
        }
        let v = self.levels[0][j as usize * self.nx + i as usize];
        v.is_finite().then_some(f64::from(v))
    }

    /// Whether cells inside the stock's outline may hold no material.
    pub fn has_holes(&self) -> bool {
        self.holes
    }

    /// The lowest cell with material, `None` when there is none.
    pub fn low(&self) -> Option<f64> {
        self.low.is_finite().then_some(f64::from(self.low))
    }

    /// The highest cell, `None` when there is no material.
    pub fn high(&self) -> Option<f64> {
        let v = self.levels.last().map_or(f32::NEG_INFINITY, |l| l[0]);
        v.is_finite().then_some(f64::from(v))
    }

    fn dims(&self, k: usize) -> (usize, usize) {
        let s = 1usize << k;
        (self.nx.div_ceil(s), self.ny.div_ceil(s))
    }

    fn rebuild_all(&mut self) {
        let (nx, ny) = (self.nx, self.ny);
        self.rebuild(Dirty {
            i0: 0,
            i1: nx,
            j0: 0,
            j1: ny,
        });
    }

    /// Recomputes the pyramid over the cells `d`.
    pub fn rebuild(&mut self, d: Dirty) {
        let mut k = 0;
        let (mut i0, mut i1, mut j0, mut j1) = (d.i0, d.i1, d.j0, d.j1);
        loop {
            let (w, h) = self.dims(k);
            if w <= 1 && h <= 1 {
                break;
            }
            let (pw, ph) = self.dims(k + 1);
            let levels = Arc::make_mut(&mut self.levels);
            if levels.len() <= k + 1 {
                levels.push(vec![f32::NEG_INFINITY; pw * ph]);
            }
            (i0, i1, j0, j1) = (i0 / 2, i1.div_ceil(2), j0 / 2, j1.div_ceil(2));
            let (lo, hi) = levels.split_at_mut(k + 1);
            let (src, dst) = (&lo[k], &mut hi[0]);
            for j in j0..j1.min(ph) {
                for i in i0..i1.min(pw) {
                    let mut v = f32::NEG_INFINITY;
                    for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let (ci, cj) = (2 * i + a, 2 * j + b);
                        if ci < w && cj < h {
                            v = v.max(src[cj * w + ci]);
                        }
                    }
                    dst[j * pw + i] = v;
                }
            }
            k += 1;
        }
    }

    /// The largest value of a box `f` accepts: `f` gives an upper bound of
    /// what a node of the pyramid (its box and largest cell) can hold, or
    /// `None` to leave it out; on a cell it gives the answer for the cell.
    /// `f` must not grow from a node to its children.
    fn best(&self, f: impl Fn(&NodeBox, f64) -> Option<f64>) -> Option<f64> {
        let top = self.levels.len() - 1;
        let mut best = f64::NEG_INFINITY;
        let mut stack = Vec::with_capacity(64);
        let (w, h) = self.dims(top);
        for j in 0..h {
            for i in 0..w {
                stack.push((top, i, j));
            }
        }
        while let Some((k, i, j)) = stack.pop() {
            let (w, _) = self.dims(k);
            let v = self.levels[k][j * w + i];
            if !v.is_finite() || f64::from(v) <= best {
                continue;
            }
            let Some(u) = f(&self.node(k, i, j), f64::from(v)) else {
                continue;
            };
            if u <= best {
                continue;
            }
            if k == 0 {
                best = u;
                continue;
            }
            let (cw, ch) = self.dims(k - 1);
            for (a, c) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (ci, cj) = (2 * i + a, 2 * j + c);
                if ci < cw && cj < ch {
                    stack.push((k - 1, ci, cj));
                }
            }
        }
        best.is_finite().then_some(best)
    }

    /// Planar: the highest material in a cell that comes within `r` of
    /// `p`; `None` when there is none.
    pub fn top_near(&self, p: Point2, r: f64) -> Option<f64> {
        self.best(|b, v| (box_dist2(b, p) <= r * r).then_some(v))
    }

    /// Planar: calls `f` with the middle and the value of each cell that comes
    /// within `r` of the segment `a`–`b` and is higher than `lo`, until it
    /// says `false`. Whether it never did.
    pub(crate) fn cells_above(
        &self,
        a: Point2,
        b: Point2,
        r: f64,
        lo: f64,
        mut f: impl FnMut([f64; 2], f64) -> bool,
    ) -> bool {
        let top = self.levels.len() - 1;
        let (w, h) = self.dims(top);
        let mut stack: Vec<(usize, usize, usize)> = (0..h)
            .flat_map(|j| (0..w).map(move |i| (top, i, j)))
            .collect();
        while let Some((k, i, j)) = stack.pop() {
            let (w, _) = self.dims(k);
            let v = f64::from(self.levels[k][j * w + i]);
            if v <= lo || seg_box_dist2(&self.node(k, i, j), a, b) > r * r {
                continue;
            }
            if k == 0 {
                let mid = |i: usize, o: f64, d: f64| o + (i as f64 + 0.5) * d;
                if !f([mid(i, self.x0, self.dx), mid(j, self.y0, self.dy)], v) {
                    return false;
                }
                continue;
            }
            let (cw, ch) = self.dims(k - 1);
            for (a, c) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (ci, cj) = (2 * i + a, 2 * j + c);
                if ci < cw && cj < ch {
                    stack.push((k - 1, ci, cj));
                }
            }
        }
        true
    }

    /// The box of a node of the pyramid.
    fn node(&self, k: usize, i: usize, j: usize) -> NodeBox {
        let s = (1usize << k) as f64;
        NodeBox {
            x0: self.x0 + i as f64 * s * self.dx,
            x1: self.x0 + ((((i + 1) << k).min(self.nx)) as f64) * self.dx,
            y0: self.y0 + j as f64 * s * self.dy,
            y1: self.y0 + ((((j + 1) << k).min(self.ny)) as f64) * self.dy,
        }
    }

    /// Planar: as [`TopMap::top_near`] for every point of the segment
    /// `a`–`b`.
    pub fn top_along(&self, a: Point2, b: Point2, r: f64) -> Option<f64> {
        self.best(|bx, v| (seg_box_dist2(bx, a, b) <= r * r).then_some(v))
    }

    /// Cylindrical: the largest radius of the cells within `r` along X of
    /// `xa`..`xb`, at any angle.
    pub fn radius_near(&self, xa: f64, xb: f64, r: f64) -> Option<f64> {
        let (lo, hi) = (xa.min(xb) - r, xa.max(xb) + r);
        self.best(|b, v| (b.x1 >= lo && b.x0 <= hi).then_some(v))
    }

    /// Cylindrical: an upper bound of the machine Z of the material under a
    /// part of radius `r` on the move from `a` to `b` (`None` when none is
    /// within `r` along X), never above [`TopMap::radius_near`].
    ///
    /// The material of a cell is at most its value from the axis, at the
    /// cell's angles. A point of it at X `d` or more from every X of the
    /// move is under the part only within `√(r² − d²)` of the tool's axis
    /// along Y. So the cell counts at the highest its sector comes
    /// ([`sector_top`]) in the band that far round the Y range of the move,
    /// at any A of the move. X, Y and A are each taken over the whole move,
    /// whatever the others are: the bound does not need the axes to move
    /// together.
    pub fn top_in_band(&self, a: &AxisPos, b: &AxisPos, r: f64) -> Option<f64> {
        let range = |p: f64, q: f64| (p.min(q), p.max(q));
        let (xl, xh) = range(a.xyz.x(), b.xyz.x());
        let (yl, yh) = range(a.xyz.y(), b.xyz.y());
        let (al, ah) = range(
            a.a.unwrap_or(0.0).to_radians(),
            b.a.unwrap_or(0.0).to_radians(),
        );
        self.best(|n, v| {
            let d = (n.x0 - xh).max(xl - n.x1).max(0.0);
            if d > r {
                return None;
            }
            let w = (r * r - d * d).sqrt();
            Some(sector_top(v, (n.y0 - ah, n.y1 - al), (yl - w, yh + w)).min(v))
        })
    }

    /// Cylindrical: the highest machine Z of material within `r` of the
    /// vertical line through `(x, y)` of the work frame while the part has
    /// turned by `a_deg` (`p_W = R_x(A)·p_S`).
    pub fn machine_top(&self, x: f64, y: f64, r: f64, a_deg: f64) -> Option<f64> {
        let a = a_deg.to_radians();
        self.best(|b, v| {
            let dxm = (b.x0 - x).max(x - b.x1).max(0.0);
            if dxm >= r {
                return None;
            }
            let w = (r * r - dxm * dxm).sqrt();
            let (p0, p1) = phi_range(b.y0 - a, b.y1 - a);
            let cmax = cos_max(p0, p1);
            if cmax <= 0.0 {
                return Some(0.0);
            }
            let smin = abs_sin_min(p0, p1);
            let reach = if smin > 0.0 {
                v.min((y.abs() + w) / smin)
            } else {
                v
            };
            Some((cmax * reach).max(0.0))
        })
    }

    /// The cells with no material above `lo` (and none at all), as a
    /// region in the map's coordinates (θ for cylindrical maps), without
    /// the outer ring of cells. For cylindrical maps the region continues
    /// past 2π by one row where the row at θ = 0 is in it. Cells are
    /// compared as stored: a cell carved to exactly `lo` is cleared,
    /// although `f32` rounds it up.
    pub fn cleared(&self, lo: f64) -> Region2 {
        let lim = up(lo);
        let (nx, ny) = (self.nx, self.ny);
        let rows = if self.kind == MapKind::Cylindrical {
            ny + 1
        } else {
            ny
        };
        let cells = &self.levels[0];
        let ring = |i: usize, j: usize| {
            i == 0 || i + 1 == nx || (self.kind == MapKind::Planar && (j == 0 || j + 1 == ny))
        };
        let inside = |i: isize, j: isize| -> bool {
            if i < 0 || j < 0 || i as usize >= nx || j as usize >= rows {
                return false;
            }
            let (i, j) = (i as usize, j as usize);
            let jj = j % ny;
            !ring(i, jj) && cells[jj * nx + i] <= lim
        };
        let mask: Vec<bool> = (0..rows)
            .flat_map(|j| (0..nx).map(move |i| (i as isize, j as isize)))
            .map(|(i, j)| inside(i, j))
            .collect();
        if !mask.iter().any(|m| *m) {
            return Region2::empty();
        }
        let at = |i: isize, j: isize| -> bool {
            i >= 0
                && j >= 0
                && (i as usize) < nx
                && (j as usize) < rows
                && mask[j as usize * nx + i as usize]
        };
        trace(nx, rows, at)
            .into_iter()
            .map(|pts| Loop2 {
                verts: pts
                    .into_iter()
                    .map(|(i, j)| {
                        Vertex::new(
                            self.x0 + i as f64 * self.dx,
                            self.y0 + j as f64 * self.dy,
                            0.0,
                        )
                    })
                    .collect(),
            })
            .fold(Region2::empty(), |mut r, l| {
                r.loops.push(l);
                r
            })
    }

    /// Lowers the map by the cutting moves of `segs` with a tool of profile
    /// `tool` (rapids do not cut). Returns the cells changed; the pyramid
    /// is up to date.
    pub fn carve<'s>(
        &mut self,
        segs: impl IntoIterator<Item = &'s Segment>,
        tool: &Profile,
    ) -> Option<Dirty> {
        let d = match self.kind {
            MapKind::Planar => self.carve_planar(segs, tool),
            MapKind::Cylindrical => self.carve_rotary(segs, tool),
        };
        if let Some(d) = d {
            self.rebuild(d);
        }
        d
    }

    fn carve_planar<'s>(
        &mut self,
        segs: impl IntoIterator<Item = &'s Segment>,
        tool: &Profile,
    ) -> Option<Dirty> {
        let mut pieces = Vec::new();
        for_pieces(segs, |a, b, e| pieces.push(Piece::new(a, b, e)));
        let r = tool.radius;
        slabs(&mut pieces, r, libm::hypot(self.dx, self.dy));
        let (nx, ny) = (self.nx, self.ny);
        // Pieces by band of rows.
        let bands = ny.div_ceil(BAND);
        let mut by_band: Vec<Vec<u32>> = vec![Vec::new(); bands];
        let mut dirty: Option<Dirty> = None;
        for (k, p) in pieces.iter().enumerate() {
            if p.e >= r {
                continue;
            }
            let (bx0, bx1, by0, by1) = p.bbox(r - p.e);
            let Some(d) = self.cells_of(bx0, bx1, by0, by1) else {
                continue;
            };
            dirty = Some(dirty.map_or(d, |o| o.join(d)));
            for band in by_band
                .iter_mut()
                .take(d.j1.div_ceil(BAND))
                .skip(d.j0 / BAND)
            {
                band.push(k as u32);
            }
        }
        let dirty = dirty?;
        let (x0, y0, dx, dy) = (self.x0, self.y0, self.dx, self.dy);
        let levels = Arc::make_mut(&mut self.levels);
        let lowest = levels[0]
            .par_chunks_mut(BAND * nx)
            .zip(by_band.par_iter())
            .enumerate()
            .map(|(bi, (rows, list))| {
                let mut low = f32::INFINITY;
                for &k in list {
                    let p = &pieces[k as usize];
                    let (bx0, bx1, by0, by1) = p.bbox(r - p.e);
                    let i0 = (((bx0 - x0) / dx).floor().max(0.0) as usize).min(nx);
                    let i1 = ((((bx1 - x0) / dx).floor() + 1.0).max(0.0) as usize).min(nx);
                    let j0 = (((by0 - y0) / dy).floor().max(0.0) as usize).max(bi * BAND);
                    let j1 = ((((by1 - y0) / dy).floor() + 1.0).max(0.0) as usize)
                        .min(((bi + 1) * BAND).min(ny));
                    for j in j0..j1 {
                        let cy0 = y0 + j as f64 * dy;
                        let row = &mut rows[(j - bi * BAND) * nx..(j - bi * BAND + 1) * nx];
                        for (i, cell) in row.iter_mut().enumerate().take(i1).skip(i0) {
                            if !cell.is_finite() {
                                continue;
                            }
                            let cx0 = x0 + i as f64 * dx;
                            if !p.in_slab(cx0 + 0.5 * dx, cy0 + 0.5 * dy) {
                                continue;
                            }
                            if let Some(v) = p.clears(cx0, cy0, dx, dy, tool, f64::from(*cell))
                                && v < f64::from(*cell)
                            {
                                *cell = up(v);
                                low = low.min(*cell);
                            }
                        }
                    }
                }
                low
            })
            .reduce(|| f32::INFINITY, f32::min);
        self.low = self.low.min(lowest);
        Some(dirty)
    }

    /// The cells overlapping `x0..x1` × `y0..y1`, `None` when none do.
    fn cells_of(&self, x0: f64, x1: f64, y0: f64, y1: f64) -> Option<Dirty> {
        let fi = |x: f64| ((x - self.x0) / self.dx).floor();
        let fj = |y: f64| ((y - self.y0) / self.dy).floor();
        let (a, b, c, d) = (fi(x0), fi(x1) + 1.0, fj(y0), fj(y1) + 1.0);
        if b <= 0.0 || d <= 0.0 || a >= self.nx as f64 || c >= self.ny as f64 {
            return None;
        }
        Some(Dirty {
            i0: a.max(0.0) as usize,
            i1: (b as usize).min(self.nx),
            j0: c.max(0.0) as usize,
            j1: (d as usize).min(self.ny),
        })
    }

    fn carve_rotary<'s>(
        &mut self,
        segs: impl IntoIterator<Item = &'s Segment>,
        tool: &Profile,
    ) -> Option<Dirty> {
        let r = tool.radius;
        let top = self.high()?;
        // Samples at most half a cell apart at the top radius.
        let step = 0.5 * self.dx.min(top.max(1e-3) * self.dy);
        let mut dirty: Option<Dirty> = None;
        // Runs along X at one A, runs round A at one X, and positions
        // sampled along the other moves. A cell is lowered by one real
        // position of a run: the one nearest its middle. Straight up or down,
        // the lowest position clears all that the others do.
        let mut positions: Vec<Run> = Vec::new();
        for_rotary_pieces(segs, |a, b, e| {
            let same = |u: f64, v: f64| (u - v).abs() <= 1e-9;
            let down = a.2.min(b.2);
            if (a.0, a.1, a.3) == (b.0, b.1, b.3) && down > 0.0 {
                let at = a.3.to_radians();
                positions.push(Run {
                    x: (a.0, a.0),
                    y: a.1,
                    z: down,
                    a: (at, at),
                    e,
                });
                return;
            }
            if same(a.1, b.1) && same(a.2, b.2) && (same(a.3, b.3) || same(a.0, b.0)) {
                let (aa, ab) = (a.3.to_radians(), b.3.to_radians());
                positions.push(Run {
                    x: (a.0.min(b.0), a.0.max(b.0)),
                    y: a.1,
                    z: a.2,
                    a: (aa.min(ab), aa.max(ab)),
                    e,
                });
                return;
            }
            let da = (b.3 - a.3).to_radians().abs() * a.2.max(b.2).max(top);
            let len = (b.0 - a.0)
                .abs()
                .max((b.1 - a.1).abs())
                .max((b.2 - a.2).abs())
                .max(da);
            let n = ((len / step).ceil() as usize).clamp(1, 1 << 20);
            for k in 0..=n {
                let f = k as f64 / n as f64;
                let x = a.0 + (b.0 - a.0) * f;
                let at = (a.3 + (b.3 - a.3) * f).to_radians();
                positions.push(Run {
                    x: (x, x),
                    y: a.1 + (b.1 - a.1) * f,
                    z: a.2 + (b.2 - a.2) * f,
                    a: (at, at),
                    e,
                });
            }
        });
        let (nx, ny) = (self.nx, self.ny);
        let (x0, y0, dx, dy) = (self.x0, self.y0, self.dx, self.dy);
        // Each run's columns and (wrapping) rows, and the runs by band of
        // rows, so that the bands are carved in parallel.
        let reach_of = |p: &Run| {
            let (yt, zt, e) = (p.y, p.z, p.e);
            if e >= r || zt <= 0.0 {
                return None;
            }
            let reach = r - e;
            let i0 = ((p.x.0 - reach - x0) / dx).floor().max(0.0) as usize;
            let i1 = ((((p.x.1 + reach - x0) / dx).floor() + 1.0).max(0.0) as usize).min(nx);
            if i0 >= i1 {
                return None;
            }
            let w = if zt > reach + yt.abs() {
                libm::asin((reach + yt.abs()) / zt)
            } else {
                FRAC_PI_2
            };
            let j0 = ((p.a.0 - w - y0) / dy).floor() as i64 - 1;
            let j1 = ((p.a.1 + w - y0) / dy).floor() as i64 + 1;
            let span = ((j1 - j0 + 1).max(0) as usize).min(ny);
            Some((i0, i1, j0.rem_euclid(ny as i64) as usize, span))
        };
        let spans: Vec<_> = positions.par_iter().map(reach_of).collect();
        let bands = ny.div_ceil(BAND);
        let mut by_band: Vec<Vec<u32>> = vec![Vec::new(); bands];
        for (k, sp) in spans.iter().enumerate() {
            let Some((i0, i1, j0, span)) = *sp else {
                continue;
            };
            let mut j = j0;
            let mut left = span;
            while left > 0 {
                let b = j / BAND;
                by_band[b].push(k as u32);
                let run = ((b + 1) * BAND).min(ny) - j;
                left = left.saturating_sub(run);
                j = (j + run) % ny;
            }
            let d = if j0 + span <= ny {
                Dirty {
                    i0,
                    i1,
                    j0,
                    j1: j0 + span,
                }
            } else {
                Dirty {
                    i0,
                    i1,
                    j0: 0,
                    j1: ny,
                }
            };
            dirty = Some(dirty.map_or(d, |o| o.join(d)));
        }
        let levels = Arc::make_mut(&mut self.levels);
        let lowest = levels[0]
            .par_chunks_mut(BAND * nx)
            .zip(by_band.par_iter())
            .enumerate()
            .map(|(bi, (rows, list))| {
                let mut low = f32::INFINITY;
                let band_rows = rows.len() / nx;
                for &k in list {
                    let p = &positions[k as usize];
                    let (yt, zt, e) = (p.y, p.z, p.e);
                    let Some((i0, i1, j0, span)) = spans[k as usize] else {
                        continue;
                    };
                    let mid = 0.5 * (p.a.0 + p.a.1);
                    let half = 0.5 * (p.a.1 - p.a.0);
                    for jr in 0..band_rows {
                        let j = bi * BAND + jr;
                        if (j + ny - j0) % ny >= span {
                            continue;
                        }
                        let t0 = y0 + j as f64 * dy;
                        // The A of the run nearest the row's middle.
                        let off = t0 + 0.5 * dy - mid;
                        let off = off - TAU * ((off + PI) / TAU).floor();
                        let at = mid + off.clamp(-half, half);
                        let (p0, p1) = phi_range(t0 - at, t0 + dy - at);
                        let amax = p0.abs().max(p1.abs());
                        if amax >= FRAC_PI_2 {
                            continue;
                        }
                        let (s0, s1) = (libm::sin(p0), libm::sin(p1));
                        let c = libm::cos(amax);
                        // Nothing in this row gets lower than this.
                        let least = up(zt / c);
                        let row = &mut rows[jr * nx..(jr + 1) * nx];
                        for (i, cell) in row.iter_mut().enumerate().take(i1).skip(i0) {
                            if !cell.is_finite() || *cell <= least {
                                continue;
                            }
                            let rho = f64::from(*cell);
                            let cx0 = x0 + i as f64 * dx;
                            let xt = (cx0 + 0.5 * dx).clamp(p.x.0, p.x.1);
                            let dxm = (cx0 - xt).abs().max((cx0 + dx - xt).abs());
                            let (ylo, yhi) = (
                                0.0f64.min(rho * s0).min(rho * s1),
                                0.0f64.max(rho * s0).max(rho * s1),
                            );
                            let lat = (ylo - yt).abs().max((yhi - yt).abs());
                            let d = (dxm * dxm + lat * lat).sqrt() + e;
                            if d > r || !tool.reaches(d, zt, rho) {
                                continue;
                            }
                            let v = (zt + tool.h(d)) / c;
                            if v < rho {
                                *cell = up(v);
                                low = low.min(*cell);
                            }
                        }
                    }
                }
                low
            })
            .reduce(|| f32::INFINITY, f32::min);
        self.low = self.low.min(lowest);
        dirty
    }

    /// Planar: this map's material turned by `turn` degrees about X into
    /// the frame of a child Setup (`p' = R_x(turn)·p`, D08 §7), as a planar
    /// map. Planar material reaches down to `floor`; cylindrical material
    /// in to the axis. Never smaller than the material it came from: each
    /// parent column (or wedge, as a polygon round it) is turned and clipped
    /// to each child column, and the child column takes the highest corner
    /// of the clipped polygon.
    pub fn turned(&self, floor: f64, turn: f64) -> TopMap {
        let (s, c) = super::sin_cos_deg(turn);
        let rot = |y: f64, z: f64| (y * c - z * s, y * s + z * c);
        let (nx, ny) = (self.nx, self.ny);
        // Per column, the turned polygons.
        let polys: Vec<Vec<[(f64, f64); 4]>> = (0..nx)
            .into_par_iter()
            .map(|i| {
                let mut out = Vec::new();
                for j in 0..ny {
                    let v = self.levels[0][j * nx + i];
                    if !v.is_finite() {
                        continue;
                    }
                    let v = f64::from(v);
                    let (a, b) = (
                        self.y0 + j as f64 * self.dy,
                        self.y0 + (j + 1) as f64 * self.dy,
                    );
                    let pts: [(f64, f64); 4] = match self.kind {
                        MapKind::Planar => {
                            if v <= floor {
                                continue;
                            }
                            [rot(a, floor), rot(b, floor), rot(b, v), rot(a, v)]
                        }
                        MapKind::Cylindrical => {
                            if v <= 0.0 {
                                continue;
                            }
                            super::prism::wedge(a, b, v).map(|(y, z)| rot(y, z))
                        }
                    };
                    out.push(pts);
                }
                out
            })
            .collect();
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in polys.iter().flatten().flatten() {
            lo = lo.min(p.0);
            hi = hi.max(p.0);
        }
        let g = self.dx;
        if lo >= hi {
            let mut m = TopMap::build(
                MapKind::Planar,
                (self.x0, 0.0),
                (g, g),
                (nx, 3),
                vec![f32::NEG_INFINITY; nx * 3],
            );
            m.holes = true;
            return m;
        }
        let cy = count(hi - lo, g);
        let oy = lo - 1.5 * g;
        let cols: Vec<Vec<f32>> = polys
            .par_iter()
            .map(|ps| {
                let mut col = vec![f32::NEG_INFINITY; cy];
                for p in ps {
                    let (a, b) = p
                        .iter()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| {
                            (a.min(q.0), b.max(q.0))
                        });
                    let j0 = (((a - oy) / g).floor().max(0.0) as usize).min(cy);
                    let j1 = ((((b - oy) / g).floor() + 1.0).max(0.0) as usize).min(cy);
                    for (j, v) in col.iter_mut().enumerate().take(j1).skip(j0) {
                        let (c0, c1) = (oy + j as f64 * g, oy + (j + 1) as f64 * g);
                        let z = top_in_slab(p, c0, c1);
                        if z.is_finite() {
                            *v = v.max(up(z));
                        }
                    }
                }
                col
            })
            .collect();
        let mut cells = vec![f32::NEG_INFINITY; nx * cy];
        for (i, col) in cols.iter().enumerate() {
            for (j, v) in col.iter().enumerate() {
                cells[j * nx + i] = *v;
            }
        }
        let mut m = TopMap::build(MapKind::Planar, (self.x0, oy), (g, g), (nx, cy), cells);
        m.holes = true;
        m
    }
}

/// The highest point of the convex polygon `p` between `y0` and `y1`
/// (`-∞` when they do not meet): its corners in the slab and where its
/// edges cross the slab's sides.
fn top_in_slab(p: &[(f64, f64); 4], y0: f64, y1: f64) -> f64 {
    let mut m = f64::NEG_INFINITY;
    for i in 0..4 {
        let (a, b) = (p[i], p[(i + 1) % 4]);
        if a.0 >= y0 && a.0 <= y1 {
            m = m.max(a.1);
        }
        for edge in [y0, y1] {
            if (a.0 < edge) != (b.0 < edge) {
                let t = (edge - a.0) / (b.0 - a.0);
                m = m.max(a.1 + t * (b.1 - a.1));
            }
        }
    }
    m
}

/// A straight piece of a cutting move: tip from `a` to `b`, standing off
/// the true path by at most `e`.
#[derive(Copy, Clone, Debug)]
struct Piece {
    a: Point3,
    b: Point3,
    e: f64,
    /// How far before `a` and past `b`, along the piece in XY, it carves:
    /// infinite (the whole round end) unless a piece joins it there.
    m0: f64,
    m1: f64,
}

impl Piece {
    fn new(a: Point3, b: Point3, e: f64) -> Piece {
        Piece {
            a,
            b,
            e,
            m0: f64::INFINITY,
            m1: f64::INFINITY,
        }
    }

    /// The unit direction and length of the piece in XY, `None` when it
    /// is (nearly) vertical.
    fn dir(&self) -> Option<(f64, f64, f64)> {
        let (ux, uy) = (self.b.x() - self.a.x(), self.b.y() - self.a.y());
        let l = libm::hypot(ux, uy);
        (l > 1e-6).then(|| (ux / l, uy / l, l))
    }

    /// The box of the cells the piece carves, `reach` round it.
    fn bbox(&self, reach: f64) -> (f64, f64, f64, f64) {
        let full = (
            self.a.x().min(self.b.x()) - reach,
            self.a.x().max(self.b.x()) + reach,
            self.a.y().min(self.b.y()) - reach,
            self.a.y().max(self.b.y()) + reach,
        );
        let Some((ux, uy, l)) = self.dir() else {
            return full;
        };
        let (m0, m1) = (self.m0.min(reach), self.m1.min(reach));
        let (s0, s1) = (-m0, l + m1);
        let mut b = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for s in [s0, s1] {
            for w in [-reach, reach] {
                let x = self.a.x() + s * ux - w * uy;
                let y = self.a.y() + s * uy + w * ux;
                b = (b.0.min(x), b.1.max(x), b.2.min(y), b.3.max(y));
            }
        }
        (
            b.0.max(full.0),
            b.1.min(full.1),
            b.2.max(full.2),
            b.3.min(full.3),
        )
    }

    /// Whether the piece carves the cell centred at `(cx, cy)`: past its
    /// ends only as far as its margins there. A neighbour that joins it
    /// carves the rest; leaving a cell to the neighbour only ever leaves
    /// more material, never less.
    fn in_slab(&self, cx: f64, cy: f64) -> bool {
        if self.m0.is_infinite() && self.m1.is_infinite() {
            return true;
        }
        let Some((ux, uy, l)) = self.dir() else {
            return true;
        };
        let s = (cx - self.a.x()) * ux + (cy - self.a.y()) * uy;
        s >= -self.m0 && s <= l + self.m1
    }

    fn at(&self, t: f64) -> Point3 {
        self.a.lerp(self.b, t)
    }

    /// The height to which the piece clears the whole cell at `(x0, y0)`
    /// of `dx` × `dy`: from the position nearest its centre, or the lower
    /// end, at the distance of the cell's farthest corner; `None` where no
    /// position covers the cell, or the flutes do not reach up to `top`, the
    /// height of the material there.
    fn clears(&self, x0: f64, y0: f64, dx: f64, dy: f64, tool: &Profile, top: f64) -> Option<f64> {
        let reach = tool.radius - self.e;
        let (cx, cy) = (x0 + 0.5 * dx, y0 + 0.5 * dy);
        let (ux, uy) = (self.b.x() - self.a.x(), self.b.y() - self.a.y());
        let len2 = ux * ux + uy * uy;
        let t = if len2 > 0.0 {
            (((cx - self.a.x()) * ux + (cy - self.a.y()) * uy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = self.at(t);
        let near2 = (q.x() - cx).powi(2) + (q.y() - cy).powi(2);
        if near2 > reach * reach {
            return None;
        }
        let from = |q: Point3| -> Option<f64> {
            let fx = (x0 - q.x()).abs().max((x0 + dx - q.x()).abs());
            let fy = (y0 - q.y()).abs().max((y0 + dy - q.y()).abs());
            let d = (fx * fx + fy * fy).sqrt();
            // Straight down the flutes began at the higher end.
            let up = if len2 > 0.0 {
                q.z()
            } else {
                self.a.z().max(self.b.z())
            };
            (d <= reach && tool.reaches(d + self.e, up, top)).then(|| q.z() + tool.h(d + self.e))
        };
        let mut v = from(q);
        let low = if self.a.z() <= self.b.z() {
            self.a
        } else {
            self.b
        };
        if low.z() < q.z()
            && let Some(w) = from(low)
        {
            v = Some(v.map_or(w, |v| v.min(w)));
        }
        v
    }
}

/// Sets the margins of pieces that join end to end with a turn of less
/// than a right angle in XY: a cell beyond the joint is carved by the
/// piece whose span holds it, and the margin, `reach · sin(turn)` and a
/// cell's diagonal, covers the wedge outside the turn. This leaves out
/// the many overlapping round ends of a path of short pieces.
fn slabs(pieces: &mut [Piece], reach: f64, diag: f64) {
    for k in 1..pieces.len() {
        let (p, q) = (pieces[k - 1], pieces[k]);
        if p.b.distance(q.a) > 1e-9 || p.e != q.e {
            continue;
        }
        let (Some(u), Some(v)) = (p.dir(), q.dir()) else {
            continue;
        };
        let dot = u.0 * v.0 + u.1 * v.1;
        if dot <= 0.0 {
            continue;
        }
        let m = reach * (u.0 * v.1 - u.1 * v.0).abs() + diag;
        pieces[k - 1].m1 = m;
        pieces[k].m0 = m;
    }
}

/// The cutting moves of `segs` as straight pieces `(a, b, e)`: lines as
/// they are, arcs, helices and splines as chords within their tolerance
/// `e`, a cycle as its bottom point.
fn for_pieces<'s>(
    segs: impl IntoIterator<Item = &'s Segment>,
    mut f: impl FnMut(Point3, Point3, f64),
) {
    for seg in segs {
        let Some(m) = seg.motion() else { continue };
        if m.motion == Motion::Rapid {
            continue;
        }
        match seg {
            Segment::Cycle { at, cycle, .. } => {
                let p = Point3::new(at.xyz.x(), at.xyz.y(), cycle.depth_z);
                f(p, p, 0.0);
            }
            Segment::Line { a, b, .. } | Segment::Rotary { a, b, .. } => f(a.xyz, b.xyz, 0.0),
            _ => {
                let tol = f64::from(m.tol).clamp(1e-4, 0.1);
                for l in linearize(seg, tol) {
                    if let (Some(a), Some(b)) = (l.start(), l.end()) {
                        f(a.xyz, b.xyz, tol);
                    }
                }
            }
        }
    }
}

/// A tool position, or a run of them along X at one A or round A at one
/// X, in machine coordinates: X range, Y, Z, A range (radians) and the
/// chord tolerance.
#[derive(Clone, Copy, Debug)]
struct Run {
    x: (f64, f64),
    y: f64,
    z: f64,
    a: (f64, f64),
    e: f64,
}

/// The cutting moves of a rotary toolpath as straight machine moves
/// `((x, y, z, A), (x, y, z, A), e)`.
fn for_rotary_pieces<'s>(
    segs: impl IntoIterator<Item = &'s Segment>,
    mut f: impl FnMut((f64, f64, f64, f64), (f64, f64, f64, f64), f64),
) {
    let q = |p: &fluut_path::AxisPos| (p.xyz.x(), p.xyz.y(), p.xyz.z(), p.a.unwrap_or(0.0));
    for seg in segs {
        let Some(m) = seg.motion() else { continue };
        if m.motion == Motion::Rapid {
            continue;
        }
        match seg {
            Segment::Cycle { at, cycle, .. } => {
                let mut p = q(at);
                p.2 = cycle.depth_z;
                f(p, p, 0.0);
            }
            Segment::Line { a, b, .. } | Segment::Rotary { a, b, .. } => f(q(a), q(b), 0.0),
            _ => {
                let tol = f64::from(m.tol).clamp(1e-4, 0.1);
                for l in linearize(seg, tol) {
                    if let (Some(a), Some(b)) = (l.start(), l.end()) {
                        f(q(a), q(b), tol);
                    }
                }
            }
        }
    }
}

/// `[a, b]` shifted by whole turns so that its middle is in (−π, π].
fn phi_range(a: f64, b: f64) -> (f64, f64) {
    let m = 0.5 * (a + b);
    let k = ((m + PI) / TAU).floor();
    (a - k * TAU, b - k * TAU)
}

/// The largest cosine on `[a, b]`.
fn cos_max(a: f64, b: f64) -> f64 {
    if b - a >= TAU || has_multiple(a, b, TAU, 0.0) {
        return 1.0;
    }
    libm::cos(a).max(libm::cos(b))
}

/// The smallest |sine| on `[a, b]`.
fn abs_sin_min(a: f64, b: f64) -> f64 {
    if b - a >= PI || has_multiple(a, b, PI, 0.0) {
        return 0.0;
    }
    libm::sin(a).abs().min(libm::sin(b).abs())
}

/// Whether `[a, b]` holds `off + k·period` for some whole `k`.
fn has_multiple(a: f64, b: f64, period: f64, off: f64) -> bool {
    let k = ((a - off) / period).ceil();
    off + k * period <= b
}

/// Squared distance from `p` to the box `b`.
fn box_dist2(b: &NodeBox, p: Point2) -> f64 {
    let dx = (b.x0 - p.x()).max(p.x() - b.x1).max(0.0);
    let dy = (b.y0 - p.y()).max(p.y() - b.y1).max(0.0);
    dx * dx + dy * dy
}

/// Squared distance from the segment `a`–`b` to the box `bx`.
fn seg_box_dist2(bx: &NodeBox, a: Point2, b: Point2) -> f64 {
    if seg_hits_box(bx, a, b) {
        return 0.0;
    }
    let mut d = box_dist2(bx, a).min(box_dist2(bx, b));
    for (x, y) in [
        (bx.x0, bx.y0),
        (bx.x1, bx.y0),
        (bx.x1, bx.y1),
        (bx.x0, bx.y1),
    ] {
        d = d.min(point_seg_dist2(Point2::new(x, y), a, b));
    }
    d
}

fn point_seg_dist2(p: Point2, a: Point2, b: Point2) -> f64 {
    let (ux, uy) = (b.x() - a.x(), b.y() - a.y());
    let len2 = ux * ux + uy * uy;
    let t = if len2 > 0.0 {
        (((p.x() - a.x()) * ux + (p.y() - a.y()) * uy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (qx, qy) = (a.x() + t * ux, a.y() + t * uy);
    (p.x() - qx).powi(2) + (p.y() - qy).powi(2)
}

/// Whether the segment `a`–`b` meets the box (Liang–Barsky).
fn seg_hits_box(bx: &NodeBox, a: Point2, b: Point2) -> bool {
    let (dx, dy) = (b.x() - a.x(), b.y() - a.y());
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a.x() - bx.x0),
        (dx, bx.x1 - a.x()),
        (-dy, a.y() - bx.y0),
        (dy, bx.y1 - a.y()),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// The boundary loops of the cells `at` holds on an `nx` × `ny` grid, as
/// grid corners: outer loops counter-clockwise, holes clockwise. Cells
/// that touch only at a corner are kept apart, and points along a straight
/// run are left out.
fn trace(nx: usize, ny: usize, at: impl Fn(isize, isize) -> bool) -> Vec<Vec<(usize, usize)>> {
    use std::collections::BTreeMap;
    // Edges with the cell on their left, by start corner.
    let mut out: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for j in 0..ny {
        for i in 0..nx {
            let (ii, jj) = (i as isize, j as isize);
            if !at(ii, jj) {
                continue;
            }
            let mut add = |a: (usize, usize), b: (usize, usize)| {
                out.entry(a).or_default().push(b);
            };
            if !at(ii, jj - 1) {
                add((i, j), (i + 1, j));
            }
            if !at(ii + 1, jj) {
                add((i + 1, j), (i + 1, j + 1));
            }
            if !at(ii, jj + 1) {
                add((i + 1, j + 1), (i, j + 1));
            }
            if !at(ii - 1, jj) {
                add((i, j + 1), (i, j));
            }
        }
    }
    let dir = |a: (usize, usize), b: (usize, usize)| {
        (b.0 as isize - a.0 as isize, b.1 as isize - a.1 as isize)
    };
    let mut loops = Vec::new();
    while let Some((&start, _)) = out.iter().next() {
        let mut pts = vec![start];
        let mut cur = start;
        let mut heading: Option<(isize, isize)> = None;
        while let Some(nexts) = out.get_mut(&cur) {
            // At a corner shared by two diagonal cells, turn left.
            let pick = match heading {
                Some(h) if nexts.len() > 1 => nexts
                    .iter()
                    .position(|&n| {
                        let d = dir(cur, n);
                        h.0 * d.1 - h.1 * d.0 > 0
                    })
                    .unwrap_or(0),
                _ => 0,
            };
            let next = nexts.swap_remove(pick);
            if nexts.is_empty() {
                out.remove(&cur);
            }
            heading = Some(dir(cur, next));
            if next == start {
                break;
            }
            pts.push(next);
            cur = next;
        }
        // Leave out points along straight runs.
        let n = pts.len();
        let kept: Vec<(usize, usize)> = (0..n)
            .filter(|&k| {
                let (p, q, r) = (pts[(k + n - 1) % n], pts[k], pts[(k + 1) % n]);
                dir(p, q) != dir(q, r)
            })
            .map(|k| pts[k])
            .collect();
        if kept.len() >= 4 {
            loops.push(kept);
        }
    }
    loops
}

#[cfg(test)]
mod tests;
