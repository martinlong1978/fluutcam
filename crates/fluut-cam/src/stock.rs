// SPDX-License-Identifier: MIT OR Apache-2.0

//! In-process stock as layered exact 2-D regions (D08 §7, spec 04
//! §4.12.6, OQ-11).
//!
//! The region at key `k` is the material in the slab from the next key
//! below (or the stock bottom) up to `k`. A cut with its tip at `z` clears
//! the slabs above `z`; a level inside a slab splits it, and the new lower
//! slab is a copy of the old one.
//!
//! - **Planar** stock: keys are Z values, regions are in XY of W.
//! - **Cylindrical** stock (rotary Setups): keys are radii, regions are in
//!   (x, θ) with θ in radians over [0, 2π): the unrolled cylinder (x, θ·r)
//!   scaled by 1/r, so one region serves every radius of its slab.
//!
//! Updates from a result never take away material that was not cut: arcs
//! become chords inside a radius reduced by the tolerance, ramps count at
//! their top, and a tool clears its full radius only above its corner or
//! cone height.
//!
//! A child Setup turned about the rotary axis gets the stock
//! [`LayeredStock::reframed`] (D08 §7, CH-15): never smaller than the
//! material it came from. A quarter turn slices the layers again; after any
//! other turn the layers hold the child's own cuts only, and the material
//! comes from the stock of each earlier Setup, turned (`prism`, #106).
//!
//! Beside the layers each stock has a [`TopMap`] (#47): a grid of the
//! height above which there is no material, which every toolpath that cuts
//! lowers ([`LayeredStock::carve`]), 3-D finishing and rotary types too.
//! Every query takes the lower of the two.

pub mod map;
mod prism;

pub use map::{Dirty, MapKind, Profile, TopMap};

use crate::region::{Inside, Loop2, Region2, Vertex};
use crate::spike::pocket::{stadium, swept_path};
use fluut_geom::{Aabb3, Point2};
use fluut_model::tools::{Tool, ToolShape};
use fluut_path::{Motion, Segment, ToolpathResult, linearize};
use prism::{Prisms, Source, is_quarter};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Largest slab height when a stock is re-sliced a quarter turn on or from
/// a solid of revolution, mm †.
pub const RESLICE_STEP: f64 = 1.0;

/// What the levels of a stock are.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum StockFrame {
    /// Z levels; regions in XY.
    Planar,
    /// Radii about the rotary axis (X); regions in (x, θ).
    Cylindrical,
}

/// A level key ordered by `total_cmp`.
#[derive(Copy, Clone, Debug)]
struct Key(f64);

impl PartialEq for Key {
    fn eq(&self, o: &Key) -> bool {
        self.0.total_cmp(&o.0) == Ordering::Equal
    }
}
impl Eq for Key {}
impl PartialOrd for Key {
    fn partial_cmp(&self, o: &Key) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Key {
    fn cmp(&self, o: &Key) -> Ordering {
        self.0.total_cmp(&o.0)
    }
}

/// Material left after earlier toolpaths (D08 §7).
#[derive(Clone, Debug, PartialEq)]
pub struct LayeredStock {
    pub frame: StockFrame,
    levels: BTreeMap<Key, Region2>,
    /// The stock bottom (planar) or the axis, 0 (cylindrical).
    pub bottom: f64,
    /// The top of the material over a grid (#47); `None` for a stock made
    /// without one, whose layers alone hold the material.
    map: Option<TopMap>,
    /// The largest tolerance of the toolpaths that shaped the stock, mm
    /// ([`LayeredStock::shaped_to`]).
    coarsest: f64,
    /// Regions the map has cleared, by level.
    memo: Memo,
    /// What earlier Setups left, for a stock carried on from them.
    carried: Carried,
}

/// Where a stock that was [`LayeredStock::reframed`] comes from.
#[derive(Clone, Debug, Default, PartialEq)]
struct Carried {
    /// The stock each earlier Setup left, in its own frame, first to last.
    sources: Vec<Source>,
    /// Their material in this frame, when a turn is no multiple of 90°. The
    /// layers are then a block round it, less this Setup's cuts.
    prisms: Option<Arc<Prisms>>,
    /// This Setup has cut the stock, in the layers or the map.
    cut: bool,
    /// This Setup has cut the map.
    carved: bool,
}

/// The last regions [`LayeredStock::cleared`] made, by the bits of their
/// level. Clones share it until one of them changes its map; it takes no
/// part in equality.
#[derive(Clone, Debug, Default)]
struct Memo(Arc<std::sync::Mutex<Vec<(u64, Region2)>>>);

impl PartialEq for Memo {
    fn eq(&self, _: &Memo) -> bool {
        true
    }
}

/// The most regions a [`Memo`] keeps.
const MEMO: usize = 32;

/// How a tool sweeps: its radius and the height above the tip where it
/// reaches that radius.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Sweep {
    pub radius: f64,
    pub lift: f64,
}

impl Sweep {
    pub fn of(tool: &Tool) -> Sweep {
        let r = tool.radius();
        let lift = match tool.shape {
            ToolShape::Flat => 0.0,
            ToolShape::Ball | ToolShape::Bull => tool.corner_radius(),
            ToolShape::V | ToolShape::Taper => tool.cone_height().unwrap_or(0.0),
            ToolShape::Drill => r / libm::tan(0.5 * tool.point_angle().to_radians()),
        };
        Sweep {
            radius: r,
            lift: lift.max(0.0),
        }
    }
}

impl LayeredStock {
    /// A block: the XY rectangle of `b` from its bottom to its top.
    pub fn planar(b: &Aabb3) -> LayeredStock {
        let mut levels = BTreeMap::new();
        levels.insert(
            Key(b.max.z()),
            Region2::rect(b.min.x(), b.min.y(), b.max.x(), b.max.y()),
        );
        LayeredStock {
            frame: StockFrame::Planar,
            levels,
            bottom: b.min.z(),
            map: Some(TopMap::planar(
                b.min.x(),
                b.min.y(),
                b.max.x(),
                b.max.y(),
                b.max.z(),
            )),
            coarsest: 0.0,
            memo: Memo::default(),
            carried: Carried::default(),
        }
    }

    /// A cylinder of `radius` about X from `x0` to `x1`.
    pub fn cylindrical(radius: f64, x0: f64, x1: f64) -> LayeredStock {
        let mut levels = BTreeMap::new();
        levels.insert(Key(radius), Region2::rect(x0, 0.0, x1, TAU));
        LayeredStock {
            frame: StockFrame::Cylindrical,
            levels,
            bottom: 0.0,
            map: Some(TopMap::cylindrical(radius, x0, x1)),
            coarsest: 0.0,
            memo: Memo::default(),
            carried: Carried::default(),
        }
    }

    /// The top map, if the stock has one.
    pub fn map(&self) -> Option<&TopMap> {
        self.map.as_ref()
    }

    /// Takes out what the cutting moves of `result` cut with a tool of
    /// profile `tool`, from the top map only (#47): every type that cuts
    /// does this; the 2-D and roughing types also cut the layers
    /// ([`LayeredStock::apply`]).
    pub fn carve(&mut self, result: &ToolpathResult, tool: &Profile) {
        if let Some(m) = &mut self.map {
            m.carve(result.segments(), tool);
            self.memo = Memo::default();
            self.carried.cut = true;
            self.carried.carved = true;
        }
    }

    /// Records that a toolpath of tolerance `tol` shaped this stock. What
    /// it cut lies up to its tolerance past its tool, and a child Setup's
    /// stock keeps the largest (#55).
    pub fn shaped_to(&mut self, tol: f64) {
        self.coarsest = self.coarsest.max(tol);
    }

    /// The tolerance to which a toolpath of tolerance `tol` knows this
    /// stock: the larger of its own and those of the toolpaths that shaped
    /// it. Rest roughing leaves material less than twice this thick, beside
    /// a cut ([`rest_material`]) and above a level ([`rest_level`]).
    pub fn rest_tolerance(&self, tol: f64) -> f64 {
        self.coarsest.max(tol)
    }

    /// The cells the map has cleared down to `lo`, as a region in the
    /// frame of the layers.
    fn cleared(&self, lo: f64) -> Option<Region2> {
        let m = self.map.as_ref()?;
        // Nothing cleared that low; cells with no material at all lie in
        // the margin only for maps made from the stock itself.
        if !m.has_holes() && m.low().is_some_and(|l| l > f64::from(map::up(lo))) {
            return None;
        }
        let key = lo.to_bits();
        if let Ok(memo) = self.memo.0.lock()
            && let Some((_, r)) = memo.iter().find(|(k, _)| *k == key)
        {
            return (!r.is_empty()).then(|| r.clone());
        }
        let c = m.cleared(lo);
        if let Ok(mut memo) = self.memo.0.lock() {
            if memo.len() >= MEMO {
                memo.remove(0);
            }
            memo.push((key, c.clone()));
        }
        (!c.is_empty()).then_some(c)
    }

    /// `r` without the cells the map has cleared down to `lo`.
    ///
    /// Planar: the result is then opened by half a cell, which drops the
    /// slivers, at most a cell wide, that the cells' staircase leaves along
    /// a cut: material a cell wide or less next to what a finishing
    /// toolpath cut is not rest material.
    fn less_cleared(&self, r: Region2, lo: f64) -> Region2 {
        // The prisms know the tops that a carried map starts with, and more
        // exactly.
        if r.is_empty() || (self.carried.prisms.is_some() && !self.carried.carved) {
            return r;
        }
        let Some(c) = self.cleared(lo) else {
            return r;
        };
        let out = r.subtract(&c);
        match &self.map {
            Some(m) if m.kind == MapKind::Planar && !out.is_empty() => {
                let h = 0.5 * m.cell();
                let o = out.offset(-h);
                if o.is_empty() {
                    o
                } else {
                    o.offset(h).intersect(&out)
                }
            }
            _ => out,
        }
    }

    /// The highest key: the stock top or outer radius.
    pub fn top(&self) -> f64 {
        self.levels.keys().next_back().map_or(self.bottom, |k| k.0)
    }

    /// The highest material anywhere, `None` when there is none.
    pub fn highest(&self) -> Option<f64> {
        let layers = (self.levels.iter().rev()).find(|(_, r)| !r.is_empty())?;
        let l = layers.0.0;
        match &self.map {
            Some(m) => m.high().map(|h| h.min(l)),
            None => Some(l),
        }
    }

    /// The level keys, from the bottom up.
    pub fn keys(&self) -> Vec<f64> {
        self.levels.keys().map(|k| k.0).collect()
    }

    /// The material at height `z`: the region of the slab holding `z`,
    /// without the cells the map has cleared down to `z`.
    pub fn at(&self, z: f64) -> Region2 {
        if z <= self.bottom {
            return Region2::empty();
        }
        let r = self
            .levels
            .range(Key(z)..)
            .next()
            .map_or_else(Region2::empty, |(_, r)| r.clone());
        let r = match &self.carried.prisms {
            Some(p) => p.within(&r, z, z),
            None => r,
        };
        self.less_cleared(r, z)
    }

    /// The material anywhere above `z`: the union of the slabs above it,
    /// without the cells the map has cleared to `z`.
    pub fn above(&self, z: f64) -> Region2 {
        let r = self.layers_above(z);
        self.less_cleared(r, z.max(self.bottom))
    }

    /// As [`LayeredStock::above`], from the layers alone.
    fn layers_above(&self, z: f64) -> Region2 {
        let z = z.max(self.bottom);
        if let Some(p) = &self.carried.prisms {
            return self.prisms_between(p, z, f64::INFINITY);
        }
        let mut parts: Vec<Region2> = self
            .levels
            .range((
                std::ops::Bound::Excluded(Key(z)),
                std::ops::Bound::Unbounded,
            ))
            .map(|(_, r)| r.clone())
            .filter(|r| !r.is_empty())
            .collect();
        parts.dedup();
        union_all(parts)
    }

    /// The material between `lo` and `hi`: the union of the slabs that
    /// reach into (`lo`, `hi`], without the cells the map has cleared to
    /// `lo`. `hi` may be infinite.
    pub fn between(&self, lo: f64, hi: f64) -> Region2 {
        let r = self.layers_between(lo, hi);
        self.less_cleared(r, lo.max(self.bottom))
    }

    /// As [`LayeredStock::between`], from the layers alone, which do not know
    /// what a tool that is not flat cut below its full width.
    pub(crate) fn layers_between(&self, lo: f64, hi: f64) -> Region2 {
        let lo = lo.max(self.bottom);
        if let Some(p) = &self.carried.prisms {
            return self.prisms_between(p, lo, hi);
        }
        let mut parts = Vec::new();
        for (k, r) in self.levels.range((
            std::ops::Bound::Excluded(Key(lo)),
            std::ops::Bound::Unbounded,
        )) {
            if !r.is_empty() && parts.last() != Some(r) {
                parts.push(r.clone());
            }
            if k.0 >= hi {
                break;
            }
        }
        union_all(parts)
    }

    /// The material of `p` between `lo` and `hi` that this Setup has not
    /// cut: that of each slab, over the part of it in the range.
    fn prisms_between(&self, p: &Prisms, lo: f64, hi: f64) -> Region2 {
        // Slabs next to each other with one region are one.
        let mut runs: Vec<(f64, f64, &Region2)> = Vec::new();
        let mut a = self.bottom;
        for (Key(k), r) in &self.levels {
            let (z0, z1) = (a.max(lo), k.min(hi));
            a = *k;
            if z0 >= z1 {
                continue;
            }
            match runs.last_mut() {
                Some(l) if l.2 == r => l.1 = z1,
                _ => runs.push((z0, z1, r)),
            }
        }
        union_all(
            runs.into_iter()
                .map(|(z0, z1, r)| p.within(r, z0, z1))
                .filter(|r| !r.is_empty())
                .collect(),
        )
    }

    /// The material each level of a toolpath meets: for level `i`, the
    /// slabs between it and level `i − 1` (everything above for the first).
    pub fn windows(&self, zs: &[f64]) -> Vec<Region2> {
        (0..zs.len())
            .map(|i| {
                let hi = if i == 0 { f64::INFINITY } else { zs[i - 1] };
                self.between(zs[i], hi)
            })
            .collect()
    }

    /// Splits the slab holding `z` at `z`; both halves keep its region.
    pub fn ensure_level(&mut self, z: f64) {
        if z <= self.bottom || self.levels.contains_key(&Key(z)) {
            return;
        }
        if let Some((_, r)) = self.levels.range(Key(z)..).next() {
            let r = r.clone();
            self.levels.insert(Key(z), r);
        }
    }

    /// Takes `swept` out of every slab above a cut with its tip at `z`.
    pub fn remove_swept(&mut self, z: f64, swept: &Region2) {
        if swept.is_empty() {
            return;
        }
        self.carried.cut = true;
        self.ensure_level(z);
        let lo = (
            std::ops::Bound::Excluded(Key(z)),
            std::ops::Bound::Unbounded,
        );
        for (_, r) in self.levels.range_mut(lo) {
            if !r.is_empty() {
                *r = r.subtract(swept);
            }
        }
    }

    /// The highest material within `r` of `p`: no material under a tool of
    /// radius `r` at `p` lies above it. The lower of the layers' answer and
    /// the map's. `None` when there is none, and for cylindrical stock.
    pub fn top_near(&self, p: Point2, r: f64) -> Option<f64> {
        let l = self.layers_top_near(p, r)?;
        match &self.map {
            Some(m) => m.top_near(p, r).map(|t| t.min(l)),
            None => Some(l),
        }
    }

    /// The key of the highest slab with material within `r` of `p`, from
    /// the layers alone.
    pub fn layers_top_near(&self, p: Point2, r: f64) -> Option<f64> {
        if self.frame != StockFrame::Planar {
            return None;
        }
        self.levels
            .iter()
            .rev()
            .find(|(_, reg)| {
                !reg.is_empty() && (reg.contains(p) != Inside::Out || reg.boundary_distance(p) <= r)
            })
            .map(|(k, _)| k.0)
    }

    /// As [`LayeredStock::top_near`], for a tool of radius `r` moving along
    /// the segment `a`–`b` (a rapid, and the lift and descent at its ends).
    pub fn top_along(&self, a: Point2, b: Point2, r: f64) -> Option<f64> {
        let l = self.layers_top_along(a, b, r)?;
        match &self.map {
            Some(m) => m.top_along(a, b, r).map(|t| t.min(l)),
            None => Some(l),
        }
    }

    /// The key of the highest slab with material within `r` of any point
    /// of the segment `a`–`b`, from the layers alone. Conservative: the
    /// segment is sampled at most `r / 2` apart and each sample reaches `r`
    /// plus its distance to the farthest point it stands for, so the answer
    /// is never below the exact one.
    pub fn layers_top_along(&self, a: Point2, b: Point2, r: f64) -> Option<f64> {
        self.layers_top_along_within(a, b, r, 0.25 * r)
    }

    /// As [`LayeredStock::layers_top_along`], reaching at most `tol` past
    /// `r`: the segment is sampled at most `2 tol` apart.
    pub fn layers_top_along_within(&self, a: Point2, b: Point2, r: f64, tol: f64) -> Option<f64> {
        if self.frame != StockFrame::Planar {
            return None;
        }
        let len = (b - a).length();
        let n = if tol > 0.0 {
            ((0.5 * len / tol).ceil() as usize).clamp(1, 100_000)
        } else {
            1
        };
        let reach = r + 0.5 * len / n as f64;
        let pts: Vec<Point2> = (0..=n)
            .map(|i| a + (b - a) * (i as f64 / n as f64))
            .collect();
        self.levels
            .iter()
            .rev()
            .find(|(_, reg)| {
                !reg.is_empty()
                    && pts.iter().any(|&p| {
                        reg.contains(p) != Inside::Out || reg.boundary_distance(p) <= reach
                    })
            })
            .map(|(k, _)| k.0)
    }

    /// The stock of a child Setup whose work frame is this one turned by
    /// `turn` degrees about X (D08 §7, CH-15): planar, and never smaller
    /// than this stock.
    ///
    /// - A half turn is exact.
    /// - A quarter turn slices the layers again ([`LayeredStock::resliced`]):
    ///   the walls along X become exact floors of the child (#55).
    /// - At any other angle, and after a rotary Setup, the child answers from
    ///   the stock of every earlier Setup, each turned once from its own
    ///   frame ([`Prisms`], #106). Its material is at most a cell of the map
    ///   larger along X, however many Setups there are.
    pub fn reframed(&self, turn: f64) -> LayeredStock {
        let planar = self.frame == StockFrame::Planar;
        let (s, c) = sin_cos_deg(turn);
        if planar && s == 0.0 && c == 1.0 {
            return self.clone();
        }
        let mut sources: Vec<Source> = self
            .carried
            .sources
            .iter()
            .map(|x| x.turned(turn))
            .collect();
        // A Setup that cut nothing left what it was given.
        if sources.is_empty() || self.carried.cut {
            let mut own = self.clone();
            own.carried = Carried::default();
            sources.push(Source::new(Arc::new(own), turn));
        }
        let mut out = match &sources[..] {
            _ if planar && self.carried.prisms.is_none() && is_quarter(turn) => self.resliced(turn),
            // Setups that cut nothing between: back to a quarter turn.
            [one] if one.stock.frame == StockFrame::Planar && is_quarter(one.turn) => {
                one.stock.resliced(one.turn)
            }
            _ => match Prisms::new(&sources) {
                Some(p) => LayeredStock::from_prisms(p),
                None => LayeredStock::nothing(),
            },
        };
        out.carried.sources = sources;
        out.carried.cut = false;
        out.coarsest = self.coarsest;
        out
    }

    /// A planar stock with no material.
    fn nothing() -> LayeredStock {
        LayeredStock {
            frame: StockFrame::Planar,
            levels: BTreeMap::new(),
            bottom: 0.0,
            map: None,
            coarsest: 0.0,
            memo: Memo::default(),
            carried: Carried::default(),
        }
    }

    /// The stock with the material of `p`: one slab, and the top map.
    fn from_prisms(p: Prisms) -> LayeredStock {
        LayeredStock {
            levels: BTreeMap::from([(Key(p.z.1), p.block())]),
            bottom: p.z.0,
            map: Some(p.top_map()),
            carried: Carried {
                prisms: Some(Arc::new(p)),
                ..Carried::default()
            },
            ..LayeredStock::nothing()
        }
    }

    /// This planar stock turned by `turn` degrees, a multiple of 90, as
    /// layers. Half turns are exact. A quarter turn slices the slabs again as
    /// prisms at most [`RESLICE_STEP`] high, each child slab the union of
    /// boxes round the parts of the parent's slabs that turn into it; the
    /// slabs also end at the parent's walls along X ([`walls_along_x`]). The
    /// layers are first cut by the map ([`LayeredStock::baked`]), and the
    /// child gets the map turned into its frame ([`TopMap::turned`]).
    fn resliced(&self, turn: f64) -> LayeredStock {
        let (s, c) = sin_cos_deg(turn);
        if s == 0.0 && c == 1.0 {
            return self.clone();
        }
        let mut out = self.baked().reframed_layers(s, c);
        out.map = self.map.as_ref().map(|m| m.turned(self.bottom, turn));
        out
    }

    /// The layers of this stock without the cells its map has cleared to
    /// each slab's floor, with no map: never smaller than the material.
    pub fn baked(&self) -> LayeredStock {
        let mut out = self.clone();
        out.map = None;
        if self.map.is_none() {
            return out;
        }
        let mut lo = self.bottom;
        for (k, r) in out.levels.iter_mut() {
            *r = self.less_cleared(std::mem::take(r), lo);
            lo = k.0;
        }
        out
    }

    /// [`LayeredStock::resliced`] of the layers, for a turn of sine `s`
    /// and cosine `c` that is not the identity.
    fn reframed_layers(&self, s: f64, c: f64) -> LayeredStock {
        let mut levels = BTreeMap::new();
        if s == 0.0 {
            // Slab (lo, k] turns into [-k, -lo), mirrored in Y.
            let mut lo = self.bottom;
            for (k, r) in &self.levels {
                levels.insert(Key(-lo), mirror_y(r));
                lo = k.0;
            }
            return LayeredStock {
                frame: StockFrame::Planar,
                levels,
                bottom: -self.top(),
                map: None,
                coarsest: 0.0,
                memo: Memo::default(),
                carried: Carried::default(),
            };
        }
        // Each parent slab: (z0, z1, region, outer loop boxes).
        let mut slabs = Vec::new();
        let mut lo = self.bottom;
        for (k, r) in &self.levels {
            if !r.is_empty() {
                slabs.push((lo, k.0, r, outer_boxes(r)));
            }
            lo = k.0;
        }
        let turned_z = |y: f64, z: f64| y * s + z * c;
        let (mut z_lo, mut z_hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for (z0, z1, _, boxes) in &slabs {
            for (a, b) in boxes {
                for y in [a.y(), b.y()] {
                    for z in [*z0, *z1] {
                        z_lo = z_lo.min(turned_z(y, z));
                        z_hi = z_hi.max(turned_z(y, z));
                    }
                }
            }
        }
        if z_lo >= z_hi {
            return LayeredStock {
                frame: StockFrame::Planar,
                levels,
                bottom: 0.0,
                map: None,
                coarsest: 0.0,
                memo: Memo::default(),
                carried: Carried::default(),
            };
        }
        // At a quarter turn the parent's walls along X are floors of the
        // child: its slabs end at them, so a level there has no material
        // above it (#55).
        let walls = if c == 0.0 {
            let regions: Vec<&Region2> = slabs.iter().map(|sl| sl.2).collect();
            walls_along_x(&regions, s, (z_lo, z_hi))
        } else {
            Vec::new()
        };
        let mut a = z_lo;
        for b in reslice(z_lo, z_hi, &walls) {
            let mut parts = Vec::new();
            for (z0, z1, r, _) in &slabs {
                parts.extend(turned_part(r, (*z0, *z1), (a, b), (s, c)));
            }
            levels.insert(Key(b), union_all(parts));
            a = b;
        }
        LayeredStock {
            frame: StockFrame::Planar,
            levels,
            bottom: z_lo,
            map: None,
            coarsest: 0.0,
            memo: Memo::default(),
            carried: Carried::default(),
        }
    }

    /// Planar stock holding the solid of revolution about X made of the
    /// `pieces` `(x0, x1, radius)`, sliced at most [`RESLICE_STEP`] high:
    /// in each slab a piece is the box of its widest section there.
    pub fn revolved(pieces: &[(f64, f64, f64)]) -> LayeredStock {
        let rho = pieces.iter().map(|p| p.2).fold(0.0, f64::max);
        let mut levels = BTreeMap::new();
        if rho <= 0.0 {
            return LayeredStock {
                frame: StockFrame::Planar,
                levels,
                bottom: 0.0,
                map: None,
                coarsest: 0.0,
                memo: Memo::default(),
                carried: Carried::default(),
            };
        }
        let n = (2.0 * rho / RESLICE_STEP).ceil().max(1.0) as usize;
        let h = 2.0 * rho / n as f64;
        for i in 1..=n {
            let a = -rho + (i - 1) as f64 * h;
            let b = if i == n { rho } else { -rho + i as f64 * h };
            // The smallest |z| in the slab.
            let m = if a <= 0.0 && b >= 0.0 {
                0.0
            } else {
                a.abs().min(b.abs())
            };
            let parts = pieces
                .iter()
                .filter(|p| p.2 > m && p.1 > p.0)
                .map(|&(x0, x1, r)| {
                    let w = (r * r - m * m).sqrt();
                    Region2::rect(x0, -w, x1, w)
                })
                .collect();
            levels.insert(Key(b), union_all(parts));
        }
        LayeredStock {
            frame: StockFrame::Planar,
            levels,
            bottom: -rho,
            map: Some(TopMap::revolved(pieces)),
            coarsest: 0.0,
            memo: Memo::default(),
            carried: Carried::default(),
        }
    }

    /// Takes out what `result` cut with a tool that sweeps as `sweep`.
    /// `tol` is the chord tolerance for arcs.
    pub fn apply(&mut self, result: &ToolpathResult, sweep: Sweep, tol: f64) {
        let _ = self.apply_while(result, sweep, tol, &mut || true);
    }

    /// As [`LayeredStock::apply`], as long as `go` says so. Returns whether
    /// it came to the end; a stock that is cut in part is of no use.
    #[must_use = "the stock is of no use when this is false"]
    pub fn apply_while(
        &mut self,
        result: &ToolpathResult,
        sweep: Sweep,
        tol: f64,
        go: &mut dyn FnMut() -> bool,
    ) -> bool {
        let cuts = match self.frame {
            StockFrame::Planar => planar_cuts(result, sweep, tol, go),
            StockFrame::Cylindrical => Some(cylindrical_cuts(result, sweep, tol)),
        };
        let Some(cuts) = cuts else {
            return false;
        };
        // From the top down, so each cut sees fewer slabs to clip.
        for (k, parts) in cuts.into_iter().rev() {
            if !go() {
                return false;
            }
            let swept = union_all(parts);
            self.remove_swept(k.0 + sweep.lift, &swept);
        }
        true
    }
}

/// The stock in `window` that lies in the region to clear, shrunk by
/// twice `tol`. This drops the slivers [`LayeredStock::apply`] leaves
/// along every cut, and material a tool already reached to within the
/// tolerance; neither is stock to rough.
pub fn rest_material(window: &Region2, region: &Region2, tol: f64) -> Region2 {
    window.intersect(region).offset(-2.0 * tol)
}

/// The height from which a level at `z` takes rest material, for the
/// tolerance `tol` of [`LayeredStock::rest_tolerance`]: material less than twice the tolerance
/// above a level is not stock to rough, as [`rest_material`] drops
/// slivers that narrow beside a cut. A wall cut by an earlier Setup lies
/// up to a tolerance past the tool, and turned a quarter it is a floor
/// (#55).
pub fn rest_level(z: f64, tol: f64) -> f64 {
    z + 2.0 * tol
}

/// Sine and cosine of `deg` degrees, exact at multiples of 90°.
pub fn sin_cos_deg(deg: f64) -> (f64, f64) {
    let q = deg.rem_euclid(360.0);
    if q == 0.0 {
        (0.0, 1.0)
    } else if q == 90.0 {
        (1.0, 0.0)
    } else if q == 180.0 {
        (0.0, -1.0)
    } else if q == 270.0 {
        (-1.0, 0.0)
    } else {
        let t = deg.to_radians();
        (libm::sin(t), libm::cos(t))
    }
}

/// `r` mirrored in Y (y to -y), loops kept counter-clockwise outside.
fn mirror_y(r: &Region2) -> Region2 {
    Region2 {
        loops: r
            .loops
            .iter()
            .map(|l| {
                Loop2 {
                    verts: l
                        .verts
                        .iter()
                        .map(|v| Vertex::new(v.p.x(), -v.p.y(), -v.bulge))
                        .collect(),
                }
                .reversed()
            })
            .collect(),
    }
}

/// Bounding boxes of the outer (counter-clockwise) loops of `r`.
fn outer_boxes(r: &Region2) -> Vec<(Point2, Point2)> {
    r.loops
        .iter()
        .filter(|l| l.is_ccw())
        .map(|l| {
            Region2 {
                loops: vec![l.clone()],
            }
            .bbox()
        })
        .collect()
}

/// Largest change in Y along an edge that [`walls_along_x`] counts as
/// along X, mm: the rounding of the region operations.
const FLAT: f64 = 1e-9;

/// Shortest wall along X that [`walls_along_x`] keeps, mm.
const MIN_WALL: f64 = 0.5;

/// The heights in a child Setup turned a quarter (sine `s` = ±1) of the
/// straight edges along X of `regions`, within (`lo`, `hi`): the parent's
/// walls there, which the turn makes floors. The longest first, at most
/// four per [`RESLICE_STEP`] of the height, so that the staircase of a
/// region cut by the map's cells cannot multiply the slabs.
fn walls_along_x(regions: &[&Region2], s: f64, (lo, hi): (f64, f64)) -> Vec<f64> {
    let mut found: Vec<(f64, f64)> = Vec::new();
    for r in regions {
        for l in &r.loops {
            for e in l.segs() {
                let len = (e.b.x() - e.a.x()).abs();
                if e.bulge != 0.0 || (e.a.y() - e.b.y()).abs() > FLAT || len < MIN_WALL {
                    continue;
                }
                // The higher end: the slab below holds the whole edge.
                let z = (e.a.y() * s).max(e.b.y() * s);
                if z > lo && z < hi {
                    found.push((len, z));
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let cap = 4 * (((hi - lo) / RESLICE_STEP).ceil() as usize + 1);
    let mut zs: Vec<f64> = found.into_iter().take(cap).map(|(_, z)| z).collect();
    zs.sort_by(f64::total_cmp);
    zs.dedup();
    zs
}

/// The slab tops of a stock re-sliced from `lo` to `hi`: the `walls`, and
/// between them (and the ends) even steps of at most [`RESLICE_STEP`].
fn reslice(lo: f64, hi: f64, walls: &[f64]) -> Vec<f64> {
    let mut out = Vec::new();
    let mut a = lo;
    for &b in walls
        .iter()
        .filter(|&&w| w > lo && w < hi)
        .chain([hi].iter())
    {
        if b <= a {
            continue;
        }
        let n = ((b - a) / RESLICE_STEP).ceil().max(1.0) as usize;
        let h = (b - a) / n as f64;
        out.extend((1..n).map(|i| a + i as f64 * h));
        out.push(b);
        a = b;
    }
    out
}

/// Rounding margin of the boxes of a re-sliced stock, mm.
const GROW: f64 = 1e-6;

/// Boxes in the child's XY round the material of the parent slab
/// (`z.0`, `z.1`] with region `r` that turns (sine and cosine `sc`) into
/// the child slab (`ab.0`, `ab.1`]. The parent points that land there lie
/// in the parallelogram P = {z0 <= z <= z1, a <= y sin + z cos <= b} of YZ;
/// `r` is cut to the Y range of P, and each outer loop of the cut gives the
/// box of its X range by the range of y' = y cos - z sin over P within the
/// Y range of the loop.
fn turned_part(r: &Region2, z: (f64, f64), ab: (f64, f64), sc: (f64, f64)) -> Vec<Region2> {
    let (s, c) = sc;
    // The corners of P as (y, z).
    let at = |t: f64, zz: f64| ((t - zz * c) / s, zz);
    let p = [at(ab.0, z.0), at(ab.1, z.0), at(ab.1, z.1), at(ab.0, z.1)];
    let (y0, y1) = p
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| {
            (a.min(q.0), b.max(q.0))
        });
    let (bmin, bmax) = r.bbox();
    if bmax.y() < y0 || bmin.y() > y1 {
        return Vec::new();
    }
    let cut = r.intersect(&Region2::rect(
        bmin.x() - 1.0,
        y0.max(bmin.y() - 1.0),
        bmax.x() + 1.0,
        y1.min(bmax.y() + 1.0),
    ));
    outer_boxes(&cut)
        .into_iter()
        // A loop of no height is an edge of the cut, not material.
        .filter(|(a, b)| b.y() > a.y())
        .filter_map(|(a, b)| {
            let q = clip_y(&p, a.y(), b.y());
            let q = if q.is_empty() { p.to_vec() } else { q };
            let (u0, u1) = q
                .iter()
                .map(|(y, zz)| y * c - zz * s)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(u, v), w| {
                    (u.min(w), v.max(w))
                });
            (b.x() > a.x() && u1 > u0)
                .then(|| Region2::rect(a.x() - GROW, u0 - GROW, b.x() + GROW, u1 + GROW))
        })
        .collect()
}

/// The convex polygon `p` (points `(y, z)`) cut to `y0 <= y <= y1`.
fn clip_y(p: &[(f64, f64)], y0: f64, y1: f64) -> Vec<(f64, f64)> {
    fn half(pts: &[(f64, f64)], keep: impl Fn(f64) -> bool, edge: f64) -> Vec<(f64, f64)> {
        let n = pts.len();
        let mut out = Vec::new();
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            if keep(a.0) {
                out.push(a);
            }
            if keep(a.0) != keep(b.0) {
                let t = (edge - a.0) / (b.0 - a.0);
                out.push((edge, a.1 + t * (b.1 - a.1)));
            }
        }
        out
    }
    let q = half(p, |y| y >= y0, y0);
    half(&q, |y| y <= y1, y1)
}

/// Union of many regions as a balanced tree.
pub fn union_all(mut parts: Vec<Region2>) -> Region2 {
    if parts.is_empty() {
        return Region2::empty();
    }
    while parts.len() > 1 {
        parts = parts
            .chunks(2)
            .map(|c| match c {
                [a, b] => a.union(b),
                [a] => a.clone(),
                _ => unreachable!(),
            })
            .collect();
    }
    parts.pop().unwrap_or_default()
}

/// Whether a move can cut material.
fn cuts(seg: &Segment) -> bool {
    seg.motion().is_some_and(|m| m.motion != Motion::Rapid)
}

/// Swept regions of the planar moves of `result`, keyed by tip Z. Level
/// runs are joined into polylines; a sloped move counts at the lowest
/// level run at or above its top (or not at all). `None` when `go` says to stop.
fn planar_cuts(
    result: &ToolpathResult,
    sweep: Sweep,
    tol: f64,
    go: &mut dyn FnMut() -> bool,
) -> Option<BTreeMap<Key, Vec<Region2>>> {
    let r = (sweep.radius - tol).max(0.0);
    let mut level: BTreeMap<Key, Vec<Region2>> = BTreeMap::new();
    let mut sloped: Vec<(f64, Point2, Point2)> = Vec::new();
    let mut run: Vec<Point2> = Vec::new();
    let mut run_z = f64::NAN;
    let flush = |run: &mut Vec<Point2>, z: f64, level: &mut BTreeMap<Key, Vec<Region2>>| {
        if run.len() >= 2 {
            level.entry(Key(z)).or_default().push(swept_path(run, r));
        }
        run.clear();
    };
    for seg in result.segments() {
        if !go() {
            return None;
        }
        if let Segment::Cycle { at, cycle, .. } = seg {
            flush(&mut run, run_z, &mut level);
            level
                .entry(Key(cycle.depth_z))
                .or_default()
                .push(Region2::circle(at.xyz.x(), at.xyz.y(), r));
            continue;
        }
        if !cuts(seg) {
            flush(&mut run, run_z, &mut level);
            continue;
        }
        for line in linearize(seg, tol) {
            let (Some(a), Some(b)) = (line.start(), line.end()) else {
                continue;
            };
            let (pa, pb) = (
                Point2::new(a.xyz.x(), a.xyz.y()),
                Point2::new(b.xyz.x(), b.xyz.y()),
            );
            let (za, zb) = (a.xyz.z(), b.xyz.z());
            if za == zb {
                if za != run_z || run.last() != Some(&pa) {
                    flush(&mut run, run_z, &mut level);
                    run_z = za;
                    run.push(pa);
                }
                run.push(pb);
            } else {
                flush(&mut run, run_z, &mut level);
                if pa != pb {
                    sloped.push((za.max(zb), pa, pb));
                }
            }
        }
    }
    flush(&mut run, run_z, &mut level);
    let keys: Vec<Key> = level.keys().copied().collect();
    for (top, a, b) in sloped {
        if let Some(k) = keys.iter().find(|k| k.0 >= top) {
            level.entry(*k).or_default().push(stadium(a, b, r));
        }
    }
    Some(level)
}

/// Swept strips of the rotary moves of `result`, keyed by CL radius.
fn cylindrical_cuts(
    result: &ToolpathResult,
    sweep: Sweep,
    tol: f64,
) -> BTreeMap<Key, Vec<Region2>> {
    let w = (sweep.radius - tol).max(0.0);
    let mut out: BTreeMap<Key, Vec<Region2>> = BTreeMap::new();
    for seg in result.segments() {
        let Segment::Rotary { a, b, radius, .. } = seg else {
            continue;
        };
        if !cuts(seg) || a.xyz.x() != b.xyz.x() {
            continue;
        }
        let (Some(t0), Some(t1)) = (a.a, b.a) else {
            continue;
        };
        let x = a.xyz.x();
        for (lo, hi) in wrap(t0.to_radians(), t1.to_radians()) {
            out.entry(Key(*radius))
                .or_default()
                .push(Region2::rect(x - w, lo, x + w, hi));
        }
    }
    out
}

/// The θ intervals in [0, 2π] covered by turning from `t0` to `t1`.
pub fn wrap(t0: f64, t1: f64) -> Vec<(f64, f64)> {
    let len = (t1 - t0).abs();
    if len >= TAU - 1e-12 {
        return vec![(0.0, TAU)];
    }
    if len == 0.0 {
        return Vec::new();
    }
    let s = t0.min(t1).rem_euclid(TAU);
    if s + len <= TAU {
        vec![(s, s + len)]
    } else {
        vec![(s, TAU), (0.0, s + len - TAU)]
    }
}

#[cfg(test)]
mod tests;
