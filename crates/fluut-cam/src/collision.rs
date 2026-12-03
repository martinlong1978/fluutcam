// SPDX-License-Identifier: MIT OR Apache-2.0

//! Holder and shank collision avoidance while calculating (spec 04 §4.14,
//! D07 §6, D08 §4.4 and §8.2).
//!
//! After a toolpath type has made its result, every move is checked against
//! the parts of the tool that do not cut ([`Tool::parts`], the same parts
//! Simulate checks): the cutter above its flute length (or a wider shank
//! from there up) and the holder from the overall length up. Each part is
//! a vertical cylinder about the tool axis, so the highest point of the
//! model within its radius is the drop of a flat cutter of its diameter
//! (D07 §6); the part collides where that point is above the part's bottom.
//!
//! - **Bound first.** The highest primitive box within the part's radius
//!   along a move (or, in a rotary Setup, the largest radius of the
//!   primitives near its X) clears most moves without a drop. A move that
//!   is not cleared is halved until its pieces are cleared or shorter than
//!   half the smallest part radius; drops run at the ends of those pieces,
//!   and each change between clear and colliding is bisected to 1 µm.
//! - **The model is not always material.** Where the tip is inside the
//!   model (a 2-D toolpath cutting a feature the model does not have) the
//!   model says nothing about the material round the tool; such places are
//!   not checked.
//! - **Rotary Setups.** Positions are in the machine frame at their A, so
//!   the bodies turned by A ([`turn_x`]) are queried the same way. Turned
//!   queries are built when needed on a grid of A; the parts are widened and
//!   lowered by the most a grid step moves the model at its largest radius.
//! - **The stock.** Each part is also checked against the stock: the
//!   in-process stock the toolpath is given (its layers and its top map),
//!   else the stock box, or the stock cylinder of a rotary Setup, as a top
//!   map ([`Stock`]). The model is checked first, in parallel over the
//!   passes; the stock then in order, a piece of at most [`PIECE`] mm of
//!   cutting at a time, each piece against the stock left by the pieces
//!   before it: the toolpath's own earlier passes count (#47). The pin
//!   filter above does not apply to the stock.
//! - **Trim and link.** Cut, lead and ramp passes keep their clear pieces
//!   (an arc or helix that is cut becomes lines within its tolerance). A
//!   link or retract that collides is left out. Wherever the moves no
//!   longer join, the tool goes up to the toolpath's top (its clearance),
//!   across and plunges down: straight up and down is clear where its ends
//!   are, because a part that clears the model at one height clears it
//!   higher up too.
//! - **Report.** One warning per part with the number of places, the length
//!   of cutting moves left out, the first place, and the stick-out (holder)
//!   or flute length (flute, shank) that would clear every place.

use crate::cutter::Cutter;
use crate::geometry::{BodyGeom, SetupGeometry};
use crate::monitor::{Cancelled, Monitor, Steps};
use crate::radial::turn_x;
use crate::stock::{LayeredStock, MapKind, Profile, StockFrame, TopMap};
use crate::surface::{FaceSets, SurfaceQuery};
use crate::toolpath::{Generated, StrategyInput};
use fluut_geom::{Aabb3, Point2, Point3};
use fluut_model::Diagnostic;
use fluut_model::project::SetupKind;
use fluut_model::tools::Tool;
use fluut_path::{
    AxisPos, CompSide, FeedRef, Motion, MotionInfo, Pass, PassKind, PathError, Segment,
    ToolpathResult, linearize,
};
use rayon::prelude::*;
use std::f64::consts::TAU;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// What part of the tool met the model.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum PartKind {
    /// The cutter above its flute length.
    Flute,
    /// A shank wider than the cutter, from the flute length up.
    Shank,
    /// The holder, from the tool's overall length up.
    Holder,
}

impl PartKind {
    fn words(self) -> &'static str {
        match self {
            PartKind::Flute => "tool above its flute length",
            PartKind::Shank => "shank",
            PartKind::Holder => "holder",
        }
    }
}

/// A part of the tool that does not cut: a cylinder about the tool axis
/// from `bottom` above the tip up.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Part {
    pub kind: PartKind,
    pub radius: f64,
    pub bottom: f64,
}

/// The flute part is this much narrower than the cutter, so a wall the
/// cutter only touches (within the toolpath's tolerance) is not a
/// collision.
const FLUTE_GAP: f64 = 0.02;
/// A part this little above its bottom does not count, mm; also the
/// length to which a change between clear and colliding is bisected.
const EPS: f64 = 1e-3;
/// Radius of the pin that finds the model above the tip, mm.
const PIN: f64 = 1e-3;
/// A tip this far below the model straight above it cuts the model on
/// purpose (2-D types), mm: the model is not the material there.
const INSIDE: f64 = 0.05;
/// The most a rotary grid step moves the model at its largest radius, mm.
const ROTARY_SHIFT: f64 = 0.05;
/// The shortest piece the bound search makes, mm.
const MIN_STEP: f64 = 0.05;
/// Whether the parts meeting the stock are trimmed like the parts meeting
/// the model. The stock follows every earlier toolpath and the toolpath's
/// own earlier pieces (#47), so it is. With `false` a place that meets the
/// stock keeps its moves and is only reported.
const TRIM_STOCK: bool = true;
/// The most cutting a piece of the stock check holds, mm: the stock a
/// piece is checked against includes every piece before it.
const PIECE: f64 = 20.0;

/// The parts of `tool` that calculation avoids.
pub fn parts(tool: &Tool) -> Vec<Part> {
    let p = tool.parts();
    let r = tool.radius();
    let mut out = Vec::new();
    if let Some(f) = p.flute_length {
        let bottom = f.max(tool.profile_height());
        match p.shank {
            Some(s) => out.push(Part {
                kind: PartKind::Shank,
                radius: s,
                bottom,
            }),
            None if r > 2.0 * FLUTE_GAP => out.push(Part {
                kind: PartKind::Flute,
                radius: r - FLUTE_GAP,
                bottom,
            }),
            None => {}
        }
    }
    if let Some((hr, hb, _)) = p.holder {
        out.push(Part {
            kind: PartKind::Holder,
            radius: hr,
            bottom: hb,
        });
    }
    out
}

/// The collision check of one toolpath calculation, when there is anything
/// to check: a part of the tool that does not cut, and a body with faces.
#[derive(Debug)]
pub struct Check<'a> {
    geometry: &'a SetupGeometry,
    parts: Vec<Part>,
    rotary: bool,
    stock: Option<StockStart<'a>>,
    /// The tool's cutting profile, to carve each piece into the stock.
    profile: Profile,
}

impl<'a> Check<'a> {
    pub fn new(input: &StrategyInput<'a>) -> Option<Check<'a>> {
        let parts = parts(input.tool);
        let breps = input
            .geometry
            .bodies
            .iter()
            .any(|b| matches!(b.geom, BodyGeom::Brep(_)));
        let rotary = input.setup_kind == SetupKind::Rotary;
        let stock = StockStart::of(input, rotary);
        (!parts.is_empty() && (breps || stock.is_some())).then_some(Check {
            geometry: input.geometry,
            parts,
            rotary,
            stock,
            profile: Profile::of(input.tool),
        })
    }

    /// Trims `g` where the tool's parts would meet the model, reporting
    /// progress and looking for a cancel through `monitor`.
    pub fn apply(
        &self,
        g: Generated,
        monitor: Option<&dyn Monitor>,
    ) -> Result<Generated, PathError> {
        let tail = monitor.map(Tail);
        let m = tail.as_ref().map(|t| t as &dyn Monitor);
        // The model, then the stock.
        let phases = if self.stock.is_some() { 2 } else { 1 };
        let total = (phases * g.result.segments().count()).max(1) as u64;
        let steps = Progress {
            steps: Steps::new(m, 0, total),
            m,
            stop: AtomicBool::new(false),
        };
        let out = self.apply_with(g, &steps);
        steps.add(total.saturating_sub(steps.steps.done()));
        out
    }

    fn apply_with(&self, g: Generated, steps: &Progress) -> Result<Generated, PathError> {
        let stats = *g.result.stats();
        if stats.bounds.is_empty() {
            return Ok(g);
        }
        let low = stats.bounds.min.z();
        let top = stats.bounds.max.z();
        // Only parts that can reach the model or the stock at the lowest
        // tip.
        let model = self.geometry.bounds(0.1);
        let mut reach = if model.is_empty() {
            f64::NEG_INFINITY
        } else if self.rotary {
            let y = model.min.y().abs().max(model.max.y().abs());
            let z = model.min.z().abs().max(model.max.z().abs());
            (y * y + z * z).sqrt()
        } else {
            model.max.z()
        };
        // The bounds of `SetupGeometry::bounds` sample curved edges 0.1 mm
        // apart; a margin keeps the cut-off on the safe side.
        reach += 0.25 + if self.rotary { ROTARY_SHIFT } else { 0.0 };
        let map = self.stock.as_ref().and_then(StockStart::map);
        if let Some(m) = &map {
            reach = reach.max(m.high().unwrap_or(f64::NEG_INFINITY) + EPS);
        }
        let parts: Vec<Part> = self
            .parts
            .iter()
            .copied()
            .filter(|p| low + p.bottom < reach)
            .collect();
        if parts.is_empty() {
            return Ok(g);
        }
        let world = World::new(self.geometry, &parts, self.rotary, None);
        if world.model.is_none() && map.is_none() {
            return Ok(g);
        }
        let passes = g.result.passes();
        // The model, in parallel over the passes.
        let mut checked: Vec<PassOut> = if world.model.is_some() {
            passes
                .par_iter()
                .map(|p| {
                    let out = world.pass(p, steps);
                    steps.add(p.segments.len() as u64);
                    out
                })
                .collect()
        } else {
            passes.iter().map(PassOut::kept_whole).collect()
        };
        // The stock, in order, each piece against what the pieces before
        // it left.
        if let (Some(mut map), Some(start)) = (map, &self.stock) {
            for (p, out) in passes.iter().zip(checked.iter_mut()) {
                self.stock_pass(p, out, &parts, start, &mut map, steps);
                steps.add(p.segments.len() as u64);
            }
        }
        if checked.iter().all(|c| !c.changed) {
            let kept: Vec<Zone> = checked.into_iter().flat_map(|c| c.kept).collect();
            let mut g = g;
            g.diagnostics
                .extend(report(&parts, &[], &kept, self.rotary));
            return Ok(g);
        }
        // The type rapids down to its plunges: the highest place it starts
        // one is safe to rapid down to again.
        let floor = g
            .result
            .segments()
            .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Plunge))
            .filter_map(|s| s.start().map(|p| p.xyz.z()))
            .fold(f64::NEG_INFINITY, f64::max);
        let mut b = Builder::new(top, floor);
        let mut zones = Vec::new();
        let mut kept = Vec::new();
        for (p, c) in passes.iter().zip(checked) {
            zones.extend(c.zones);
            kept.extend(c.kept);
            for item in c.items {
                match item {
                    Item::Seg(s) => b.push(s, p.kind, p.comp),
                    Item::Gap => b.detached = true,
                }
            }
            b.flush();
        }
        b.finish();
        let result = ToolpathResult::new(b.passes)?;
        let mut diagnostics = g.diagnostics;
        diagnostics.extend(report(&parts, &zones, &kept, self.rotary));
        Ok(Generated {
            result,
            diagnostics,
        })
    }
}

impl Check<'_> {
    /// Checks what the model check of pass `p` kept (`out`) against the
    /// stock in `map`, a piece at a time, carving each piece's kept cutting
    /// moves into `map` after it.
    fn stock_pass(
        &self,
        p: &Pass,
        out: &mut PassOut,
        parts: &[Part],
        start: &StockStart,
        map: &mut TopMap,
        steps: &Progress,
    ) {
        let items = std::mem::take(&mut out.items);
        let mut next: Vec<Item> = Vec::with_capacity(items.len());
        let mut run: Vec<Segment> = Vec::new();
        let mut piece_len = 0.0;
        let mut flush = |run: &mut Vec<Segment>, next: &mut Vec<Item>, out: &mut PassOut| {
            if run.is_empty() {
                return;
            }
            steps.check();
            let piece = Pass {
                kind: p.kind,
                segments: std::mem::take(run),
                comp: p.comp,
            };
            let world = World {
                parts: parts.to_vec(),
                model: None,
                stock: Some(Stock {
                    layers: start.layers(),
                    map,
                    rotary: self.rotary,
                }),
                rotary: self.rotary,
                step: step_of(parts),
            };
            let checked = world.pass(&piece, steps);
            drop(world);
            let kept: Vec<Item> = if TRIM_STOCK {
                out.changed |= checked.changed;
                out.zones.extend(checked.zones);
                checked.items
            } else {
                out.kept.extend(checked.zones);
                piece.segments.into_iter().map(Item::Seg).collect()
            };
            map.carve(
                kept.iter().filter_map(|i| match i {
                    Item::Seg(s) => Some(s),
                    Item::Gap => None,
                }),
                &self.profile,
            );
            next.extend(kept);
        };
        for item in items {
            match item {
                Item::Gap => {
                    flush(&mut run, &mut next, out);
                    piece_len = 0.0;
                    next.push(Item::Gap);
                }
                Item::Seg(seg) => {
                    let len = if seg.motion().is_some_and(|m| m.motion != Motion::Rapid) {
                        seg.length()
                    } else {
                        0.0
                    };
                    if piece_len > 0.0 && piece_len + len > PIECE {
                        flush(&mut run, &mut next, out);
                        piece_len = 0.0;
                    }
                    piece_len += len;
                    run.push(seg);
                }
            }
        }
        flush(&mut run, &mut next, out);
        out.items = next;
    }
}

/// The check's progress and cancel. Once one thread has seen the cancel
/// the others stop at their next check without asking the monitor again.
struct Progress<'a> {
    steps: Steps<'a>,
    m: Option<&'a dyn Monitor>,
    stop: AtomicBool,
}

impl Progress<'_> {
    fn check(&self) {
        if self.stop.load(Relaxed) || self.m.is_some_and(|m| m.cancelled()) {
            self.stop.store(true, Relaxed);
            std::panic::resume_unwind(Box::new(Cancelled));
        }
    }

    fn add(&self, n: u64) {
        self.check();
        if self.m.is_some() {
            // Reports only: the check above looked for a cancel.
            self.steps.add_quietly(n);
        }
    }
}

/// The progress of a type before the check: 90 % of the bar.
pub(crate) struct Head<'a>(pub &'a dyn Monitor);

impl Monitor for Head<'_> {
    fn cancelled(&self) -> bool {
        self.0.cancelled()
    }

    fn progress(&self, done: u64, total: u64) {
        self.0
            .progress(done.saturating_mul(9), total.saturating_mul(10));
    }
}

/// The progress of the check: the last 10 % of the bar.
struct Tail<'a>(&'a dyn Monitor);

impl Monitor for Tail<'_> {
    fn cancelled(&self) -> bool {
        self.0.cancelled()
    }

    fn progress(&self, done: u64, total: u64) {
        let t = total.saturating_mul(10);
        self.0
            .progress(total.saturating_mul(9).saturating_add(done), t);
    }
}

/// What a position meets: a bit per part, and per part the height above
/// the tip that its bottom would need.
#[derive(Copy, Clone, PartialEq, Debug)]
struct Eval {
    bad: u8,
    /// The parts that met the stock.
    stock: u8,
    need: [f64; 2],
}

impl Eval {
    const CLEAR: Eval = Eval {
        bad: 0,
        stock: 0,
        need: [f64::NEG_INFINITY; 2],
    };

    fn is_bad(&self) -> bool {
        self.bad != 0
    }

    fn merge(&mut self, o: &Eval) {
        self.bad |= o.bad;
        self.stock |= o.stock;
        for k in 0..2 {
            self.need[k] = self.need[k].max(o.need[k]);
        }
    }
}

/// The model as the parts see it in one frame: one query for the bounds
/// and drops of every part and of the pin.
struct Frame<'g> {
    q: SurfaceQuery<'g>,
    cutters: Vec<Cutter>,
    pin: Cutter,
}

impl<'g> Frame<'g> {
    fn new(g: &'g SetupGeometry, parts: &[Part], widen: f64) -> Option<Frame<'g>> {
        let cutters = parts
            .iter()
            .map(|p| Cutter::flat(2.0 * (p.radius + widen)))
            .collect::<Option<Vec<_>>>()?;
        let pin = Cutter::flat(2.0 * PIN)?;
        let q = SurfaceQuery::new(g, &FaceSets::default(), pin, 0.0)?;
        Some(Frame { q, cutters, pin })
    }

    fn into_owned(self) -> Frame<'static> {
        Frame {
            q: self.q.into_owned(),
            cutters: self.cutters,
            pin: self.pin,
        }
    }

    /// The parts at tip `(x, y, z)`, each `lower` lower than it is.
    fn eval(&self, parts: &[Part], x: f64, y: f64, z: f64, lower: f64) -> Eval {
        let mut e = Eval::CLEAR;
        for (k, (p, c)) in parts.iter().zip(&self.cutters).enumerate() {
            let floor = z + p.bottom - lower + EPS;
            if let Some(t) = self.q.top_with(c, x, y, floor) {
                e.bad |= 1 << k;
                e.need[k] = t - z + lower;
            }
        }
        if e.is_bad() && self.q.top_with(&self.pin, x, y, z + INSIDE).is_some() {
            return Eval::CLEAR;
        }
        e
    }
}

/// The model in W (3-axis and indexed Setups), or turned with A (rotary).
enum Model<'g> {
    Flat(Frame<'g>),
    Rotary(Rotary<'g>),
}

/// Rotary Setups: turned frames on a grid of A, and a bound on the
/// model's radius along X.
struct Rotary<'g> {
    base: &'g SetupGeometry,
    /// Grid step, radians.
    step: f64,
    /// How far the model moves within half a step, mm: the parts are
    /// widened and lowered by it.
    shift: f64,
    slots: Vec<OnceLock<Option<Frame<'static>>>>,
    /// Largest model radius per X bin.
    bins: Vec<f64>,
    x0: f64,
    bin: f64,
}

impl Rotary<'_> {
    fn frame(&self, parts: &[Part], a_deg: f64) -> Option<&Frame<'static>> {
        let n = self.slots.len();
        let a = a_deg.to_radians().rem_euclid(TAU);
        let i = ((a / self.step).round() as usize) % n;
        self.slots[i]
            .get_or_init(|| {
                let g =
                    SetupGeometry::transformed(&self.base.bodies, &turn_x(i as f64 * self.step))
                        .ok()?;
                Frame::new(&g, parts, self.shift).map(Frame::into_owned)
            })
            .as_ref()
    }

    /// The largest model radius within `r` of X from `xa` to `xb`.
    fn bound(&self, xa: f64, xb: f64, r: f64) -> f64 {
        let n = self.bins.len();
        let lo = ((xa.min(xb) - r - self.x0) / self.bin).floor();
        let hi = ((xa.max(xb) + r - self.x0) / self.bin).floor();
        if hi < 0.0 || lo >= n as f64 {
            return f64::NEG_INFINITY;
        }
        let lo = lo.max(0.0) as usize;
        let hi = (hi as usize).min(n - 1);
        self.bins[lo..=hi]
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

/// The stock a toolpath starts from: the in-process stock it is given,
/// else the Setup's stock block or, in a rotary Setup, the stock cylinder
/// (D08 §7).
#[derive(Copy, Clone, Debug)]
enum StockStart<'a> {
    Block(Aabb3),
    Cylinder { radius: f64, x0: f64, x1: f64 },
    Layered(&'a LayeredStock),
}

impl<'a> StockStart<'a> {
    fn of(input: &StrategyInput<'a>, rotary: bool) -> Option<StockStart<'a>> {
        if let Some(s) = input.in_process
            && s.map().is_some()
            && (s.frame == StockFrame::Cylindrical) == rotary
        {
            return Some(StockStart::Layered(s));
        }
        if rotary {
            let r = input.rotary?;
            let (x0, x1) = r.stock_x;
            return (r.stock_radius > 0.0 && x0 < x1).then_some(StockStart::Cylinder {
                radius: r.stock_radius,
                x0,
                x1,
            });
        }
        if let Some(s) = input.in_process
            && s.frame == StockFrame::Planar
        {
            return Some(StockStart::Layered(s));
        }
        input.stock.filter(|b| !b.is_empty()).map(StockStart::Block)
    }

    /// A top map of the material to carve the toolpath's pieces into.
    fn map(&self) -> Option<TopMap> {
        match *self {
            StockStart::Block(b) => Some(TopMap::planar(
                b.min.x(),
                b.min.y(),
                b.max.x(),
                b.max.y(),
                b.max.z(),
            )),
            StockStart::Cylinder { radius, x0, x1 } => Some(TopMap::cylindrical(radius, x0, x1)),
            StockStart::Layered(s) => match s.map() {
                Some(m) => Some(m.clone()),
                // Layers alone: their top over their box.
                None => {
                    let r = s.above(f64::NEG_INFINITY);
                    if r.is_empty() {
                        return None;
                    }
                    let (a, b) = r.bbox();
                    Some(TopMap::planar(a.x(), a.y(), b.x(), b.y(), s.top()))
                }
            },
        }
    }

    /// The layers that bound the material besides the map (planar only).
    fn layers(&self) -> Option<&'a LayeredStock> {
        match *self {
            StockStart::Layered(s) if s.frame == StockFrame::Planar => Some(s),
            _ => None,
        }
    }
}

/// The stock as the parts see it: a top map, lowered by the pieces of the
/// toolpath checked so far, and the layers of the in-process stock. In a
/// rotary Setup the map's radii are turned by each position's A.
#[derive(Copy, Clone, Debug)]
pub struct Stock<'a> {
    layers: Option<&'a LayeredStock>,
    map: &'a TopMap,
    rotary: bool,
}

impl Stock<'_> {
    /// The highest stock less than `r` from the tool axis at `p`; `None`
    /// when there is none.
    fn top_at(&self, p: &AxisPos, r: f64) -> Option<f64> {
        let r = (r - EPS).max(0.0);
        let (x, y) = (p.xyz.x(), p.xyz.y());
        if self.rotary || self.map.kind == MapKind::Cylindrical {
            return self.map.machine_top(x, y, r, p.a.unwrap_or(0.0));
        }
        let q = Point2::new(x, y);
        let m = self.map.top_near(q, r)?;
        match self.layers {
            Some(l) => l.layers_top_near(q, r).map(|t| t.min(m)),
            None => Some(m),
        }
    }

    /// An upper bound of [`Stock::top_at`] along the move from `a` to `b`
    /// (−∞ when no stock is near).
    fn bound(&self, a: &AxisPos, b: &AxisPos, r: f64) -> f64 {
        let (ax, ay, bx, by) = (a.xyz.x(), a.xyz.y(), b.xyz.x(), b.xyz.y());
        let v = if self.rotary || self.map.kind == MapKind::Cylindrical {
            self.map.radius_near(ax, bx, r)
        } else {
            let (pa, pb) = (Point2::new(ax, ay), Point2::new(bx, by));
            self.map
                .top_along(pa, pb, r)
                .and_then(|m| match self.layers {
                    Some(l) => l.layers_top_along(pa, pb, r).map(|t| t.min(m)),
                    None => Some(m),
                })
        };
        v.unwrap_or(f64::NEG_INFINITY)
    }
}

/// What the check needs of the Setup and the tool.
struct World<'g> {
    parts: Vec<Part>,
    /// `None` when the Setup has no body to query.
    model: Option<Model<'g>>,
    /// The stock, in the check of the stock: every place that meets it is
    /// bad.
    stock: Option<Stock<'g>>,
    /// A rotary Setup: a turn of A counts in a move's length.
    rotary: bool,
    /// Pieces of a move are halved down to this length, mm.
    step: f64,
}

impl<'g> World<'g> {
    fn new(
        g: &'g SetupGeometry,
        parts: &[Part],
        rotary: bool,
        stock: Option<Stock<'g>>,
    ) -> World<'g> {
        World {
            parts: parts.to_vec(),
            model: Model::new(g, parts, rotary),
            stock,
            rotary,
            step: step_of(parts),
        }
    }
}

/// Pieces of a move are halved down to half the smallest part radius.
fn step_of(parts: &[Part]) -> f64 {
    parts
        .iter()
        .map(|p| 0.5 * p.radius)
        .fold(f64::INFINITY, f64::min)
        .max(MIN_STEP)
}

impl<'g> Model<'g> {
    fn new(g: &'g SetupGeometry, parts: &[Part], rotary: bool) -> Option<Model<'g>> {
        Some(if rotary {
            // The model's radius by X, from the primitive boxes.
            let q = SurfaceQuery::new(g, &FaceSets::default(), Cutter::flat(2.0 * PIN)?, 0.0)?;
            let boxes: Vec<_> = q.boxes().copied().collect();
            let (mut x0, mut x1, mut rmax) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
            let radius = |b: &fluut_geom::Aabb3| {
                let y = b.min.y().abs().max(b.max.y().abs());
                let z = b.min.z().abs().max(b.max.z().abs());
                (y * y + z * z).sqrt()
            };
            for b in &boxes {
                x0 = x0.min(b.min.x());
                x1 = x1.max(b.max.x());
                rmax = rmax.max(radius(b));
            }
            if !(x0 <= x1 && rmax > 0.0) {
                return None;
            }
            let n = 512usize;
            let bin = ((x1 - x0) / n as f64).max(1e-3);
            let mut bins = vec![f64::NEG_INFINITY; n];
            for b in &boxes {
                let i0 = (((b.min.x() - x0) / bin).floor().max(0.0) as usize).min(n - 1);
                let i1 = (((b.max.x() - x0) / bin).floor().max(0.0) as usize).min(n - 1);
                let r = radius(b);
                for v in &mut bins[i0..=i1] {
                    *v = v.max(r);
                }
            }
            // Steps that move the model by at most ROTARY_SHIFT within
            // half a step, between 0.01° and 1°.
            let want = (2.0 * ROTARY_SHIFT / rmax).clamp(0.01f64.to_radians(), 1f64.to_radians());
            let count = (TAU / want).ceil() as usize;
            let step = TAU / count as f64;
            Model::Rotary(Rotary {
                base: g,
                step,
                shift: rmax * 0.5 * step,
                slots: (0..count).map(|_| OnceLock::new()).collect(),
                bins,
                x0,
                bin,
            })
        } else {
            Model::Flat(Frame::new(g, parts, 0.0)?)
        })
    }
}

impl World<'_> {
    fn eval(&self, p: &AxisPos) -> Eval {
        let (x, y, z) = (p.xyz.x(), p.xyz.y(), p.xyz.z());
        let mut e = match &self.model {
            None => Eval::CLEAR,
            Some(Model::Flat(f)) => f.eval(&self.parts, x, y, z, 0.0),
            Some(Model::Rotary(r)) => match r.frame(&self.parts, p.a.unwrap_or(0.0)) {
                Some(f) => f.eval(&self.parts, x, y, z, r.shift),
                None => Eval::CLEAR,
            },
        };
        if let Some(s) = &self.stock {
            for (k, part) in self.parts.iter().enumerate() {
                if let Some(t) = s.top_at(p, part.radius)
                    && t > z + part.bottom + EPS
                {
                    e.bad |= 1 << k;
                    e.stock |= 1 << k;
                    e.need[k] = e.need[k].max(t - z);
                }
            }
        }
        e
    }

    /// No part can meet the model or the stock on the straight move from
    /// `a` to `b`.
    fn clear(&self, a: &AxisPos, b: &AxisPos) -> bool {
        let low = a.xyz.z().min(b.xyz.z());
        let model = match &self.model {
            None => true,
            Some(Model::Flat(f)) => {
                let (pa, pb) = (xy(a), xy(b));
                self.parts
                    .iter()
                    .all(|p| f.q.bound_within(p.radius, pa, pb) <= low + p.bottom + EPS)
            }
            Some(Model::Rotary(r)) => self.parts.iter().all(|p| {
                r.bound(a.xyz.x(), b.xyz.x(), p.radius + r.shift) <= low + p.bottom - r.shift + EPS
            }),
        };
        model
            && self.stock.as_ref().is_none_or(|s| {
                self.parts
                    .iter()
                    .all(|p| s.bound(a, b, p.radius) <= low + p.bottom + EPS)
            })
    }

    /// Length of the move from `a` to `b` as the tool sees it: in a rotary
    /// Setup the turn of A counts at the larger radius.
    fn length(&self, a: &AxisPos, b: &AxisPos) -> f64 {
        let d = a.xyz.distance(b.xyz);
        match (self.rotary, a.a, b.a) {
            (true, Some(x), Some(y)) if x != y => {
                let arc = (y - x).to_radians().abs() * a.xyz.z().abs().max(b.xyz.z().abs());
                (d * d + arc * arc).sqrt()
            }
            _ => d,
        }
    }

    /// Spans `(t0, t1, bad, what)` of the straight move from `a` to `b`,
    /// covering 0 to 1 in order. A bad span starts and ends at clear
    /// positions (or at the ends of the move).
    fn spans(&self, a: &AxisPos, b: &AxisPos, steps: &Progress) -> Vec<Span> {
        let len = self.length(a, b);
        let mut leaves = Vec::new();
        self.leaves(a, b, 0.0, 1.0, len, &mut leaves, 0);
        let mut out: Vec<Span> = Vec::new();
        let mut push = |t0: f64, t1: f64, bad: bool, e: Eval| {
            if t1 <= t0 {
                return;
            }
            if let Some(last) = out.last_mut()
                && last.bad == bad
            {
                last.t1 = t1;
                last.what.merge(&e);
                return;
            }
            out.push(Span {
                t0,
                t1,
                bad,
                what: e,
            });
        };
        if len == 0.0 {
            let e = self.eval(a);
            push(0.0, 1.0, e.is_bad(), e);
            return out;
        }
        let mut memo: Option<(f64, Eval)> = None;
        let mut at = |t: f64| -> Eval {
            if let Some((mt, e)) = memo
                && mt == t
            {
                return e;
            }
            steps.check();
            let e = self.eval(&lerp(a, b, t));
            memo = Some((t, e));
            e
        };
        let mut t = 0.0;
        for (l0, l1) in leaves {
            if l0 > t {
                push(t, l0, false, Eval::CLEAR);
            }
            let s0 = at(l0);
            let s1 = at(l1);
            match (s0.is_bad(), s1.is_bad()) {
                (false, false) => push(l0, l1, false, Eval::CLEAR),
                (true, true) => {
                    let mut e = s0;
                    e.merge(&s1);
                    push(l0, l1, true, e);
                }
                (false, true) => {
                    let (c, mut e) = self.bisect(a, b, l0, l1, false, len, steps);
                    e.merge(&s1);
                    push(l0, c, false, Eval::CLEAR);
                    push(c, l1, true, e);
                }
                (true, false) => {
                    let (c, mut e) = self.bisect(a, b, l0, l1, true, len, steps);
                    e.merge(&s0);
                    push(l0, c, true, e);
                    push(c, l1, false, Eval::CLEAR);
                }
            }
            t = l1;
        }
        if t < 1.0 {
            push(t, 1.0, false, Eval::CLEAR);
        }
        out
    }

    /// The pieces of `[t0, t1]` that the bound does not clear, no longer
    /// than [`World::step`], in order.
    #[allow(clippy::too_many_arguments)]
    fn leaves(
        &self,
        a: &AxisPos,
        b: &AxisPos,
        t0: f64,
        t1: f64,
        len: f64,
        out: &mut Vec<(f64, f64)>,
        depth: u32,
    ) {
        if self.clear(&lerp(a, b, t0), &lerp(a, b, t1)) {
            return;
        }
        if (t1 - t0) * len <= self.step || depth >= 40 {
            out.push((t0, t1));
            return;
        }
        let m = 0.5 * (t0 + t1);
        self.leaves(a, b, t0, m, len, out, depth + 1);
        self.leaves(a, b, m, t1, len, out, depth + 1);
    }

    /// The change between `lo` and `hi`: from clear to bad (`from_bad`
    /// false) or from bad to clear, to [`EPS`]. Returns its clear side and
    /// what the bad positions met.
    #[allow(clippy::too_many_arguments)]
    fn bisect(
        &self,
        a: &AxisPos,
        b: &AxisPos,
        mut lo: f64,
        mut hi: f64,
        from_bad: bool,
        len: f64,
        steps: &Progress,
    ) -> (f64, Eval) {
        let mut what = Eval::CLEAR;
        while (hi - lo) * len > EPS {
            steps.check();
            let m = 0.5 * (lo + hi);
            if m <= lo || m >= hi {
                break;
            }
            let e = self.eval(&lerp(a, b, m));
            if e.is_bad() {
                what.merge(&e);
                if from_bad {
                    lo = m;
                } else {
                    hi = m;
                }
            } else if from_bad {
                hi = m;
            } else {
                lo = m;
            }
        }
        (if from_bad { hi } else { lo }, what)
    }

    /// Checks one pass.
    fn pass(&self, p: &Pass, steps: &Progress) -> PassOut {
        let cutting = matches!(p.kind, PassKind::Cut | PassKind::Lead | PassKind::Ramp);
        let mut out = PassOut::default();
        let mut zone: Option<Zone> = None;
        let close = |zone: &mut Option<Zone>, zones: &mut Vec<Zone>| {
            if let Some(z) = zone.take() {
                zones.push(z);
            }
        };
        for seg in &p.segments {
            steps.check();
            match seg {
                Segment::Marker { .. } => out.items.push(Item::Seg(seg.clone())),
                Segment::Cycle { at, cycle, .. } => {
                    let bottom = AxisPos {
                        xyz: Point3::new(at.xyz.x(), at.xyz.y(), cycle.depth_z),
                        ..*at
                    };
                    let e = self.eval(&bottom);
                    if e.is_bad() {
                        out.changed = true;
                        out.items.push(Item::Gap);
                        let z = zone.get_or_insert_with(|| Zone::at(bottom));
                        z.what.merge(&e);
                        z.length += (cycle.top_z - cycle.depth_z).abs();
                    } else {
                        close(&mut zone, &mut out.zones);
                        out.items.push(Item::Seg(seg.clone()));
                    }
                }
                _ => {
                    let (Some(_), Some(_)) = (seg.start(), seg.end()) else {
                        out.items.push(Item::Seg(seg.clone()));
                        continue;
                    };
                    let pieces = match seg {
                        Segment::Line { .. } | Segment::Rotary { .. } => vec![seg.clone()],
                        _ => {
                            let tol = seg
                                .motion()
                                .map_or(0.01, |m| f64::from(m.tol))
                                .clamp(1e-4, 0.1);
                            linearize(seg, tol)
                        }
                    };
                    let spans: Vec<Vec<Span>> = pieces
                        .iter()
                        .map(|s| match (s.start(), s.end()) {
                            (Some(a), Some(b)) => self.spans(a, b, steps),
                            _ => Vec::new(),
                        })
                        .collect();
                    if spans.iter().flatten().all(|s| !s.bad) {
                        close(&mut zone, &mut out.zones);
                        out.items.push(Item::Seg(seg.clone()));
                        continue;
                    }
                    out.changed = true;
                    if !cutting {
                        out.raised = true;
                        continue;
                    }
                    for (piece, spans) in pieces.iter().zip(&spans) {
                        let (Some(a), Some(b)) = (piece.start(), piece.end()) else {
                            continue;
                        };
                        let len = self.length(a, b);
                        for s in spans {
                            if s.bad {
                                out.items.push(Item::Gap);
                                let z = zone.get_or_insert_with(|| Zone::at(lerp(a, b, s.t0)));
                                z.what.merge(&s.what);
                                z.length += (s.t1 - s.t0) * len;
                            } else if (s.t1 - s.t0) * len > 1e-6 {
                                close(&mut zone, &mut out.zones);
                                if let Some(sub) = sub(piece, s.t0, s.t1) {
                                    out.items.push(Item::Seg(sub));
                                }
                            }
                        }
                    }
                }
            }
        }
        close(&mut zone, &mut out.zones);
        if out.raised {
            // A link that collides is left out whole; the builder links
            // round at the top instead.
            let mut items: Vec<Item> = p
                .segments
                .iter()
                .filter(|s| matches!(s, Segment::Marker { .. }))
                .map(|s| Item::Seg(s.clone()))
                .collect();
            items.push(Item::Gap);
            out.items = items;
            out.zones.clear();
        }
        out
    }
}

/// A piece of a move: `t0` to `t1`, clear or bad, and what it met.
#[derive(Copy, Clone, Debug)]
struct Span {
    t0: f64,
    t1: f64,
    bad: bool,
    what: Eval,
}

/// One place where cutting moves were left out.
#[derive(Copy, Clone, Debug)]
struct Zone {
    /// Where it starts (a machine position).
    at: AxisPos,
    what: Eval,
    /// Length of the moves left out, mm.
    length: f64,
}

impl Zone {
    fn at(at: AxisPos) -> Zone {
        Zone {
            at,
            what: Eval::CLEAR,
            length: 0.0,
        }
    }
}

// Most items are segments: boxing them would only add allocations.
#[allow(clippy::large_enum_variant)]
enum Item {
    Seg(Segment),
    /// Moves left out: the next move does not join the last one.
    Gap,
}

#[derive(Default)]
struct PassOut {
    items: Vec<Item>,
    zones: Vec<Zone>,
    /// Places where a part meets the stock whose moves were kept (with
    /// [`TRIM_STOCK`] off).
    kept: Vec<Zone>,
    /// Something was left out.
    changed: bool,
    /// A link or retract was left out whole.
    raised: bool,
}

impl PassOut {
    /// The pass as it is.
    fn kept_whole(p: &Pass) -> PassOut {
        PassOut {
            items: p.segments.iter().cloned().map(Item::Seg).collect(),
            ..PassOut::default()
        }
    }
}

fn xy(p: &AxisPos) -> Point2 {
    Point2::new(p.xyz.x(), p.xyz.y())
}

/// The position `t` of the way from `a` to `b`, all axes moving together;
/// exactly `a` at 0 and `b` at 1.
fn lerp(a: &AxisPos, b: &AxisPos, t: f64) -> AxisPos {
    if t <= 0.0 {
        return *a;
    }
    if t >= 1.0 {
        return *b;
    }
    let mix = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => Some(x + (y - x) * t),
        (x, _) => x,
    };
    AxisPos {
        xyz: a.xyz.lerp(b.xyz, t),
        a: mix(a.a, b.a),
        b: mix(a.b, b.b),
    }
}

/// The part `t0` to `t1` of a line or rotary piece; `None` when it has no
/// length.
fn sub(piece: &Segment, t0: f64, t1: f64) -> Option<Segment> {
    if t0 <= 0.0 && t1 >= 1.0 {
        return Some(piece.clone());
    }
    let (Some(a), Some(b), Some(m)) = (piece.start(), piece.end(), piece.motion()) else {
        return None;
    };
    let (p, q) = (lerp(a, b, t0), lerp(a, b, t1));
    if p.same_bits(&q) {
        return None;
    }
    Some(match piece {
        Segment::Rotary { radius, .. } if p.a != q.a => Segment::Rotary {
            a: p,
            b: q,
            radius: *radius,
            m: *m,
        },
        _ => Segment::Line { a: p, b: q, m: *m },
    })
}

/// Builds the trimmed passes, linking round each gap at the top.
struct Builder {
    passes: Vec<Pass>,
    segs: Vec<Segment>,
    kind: PassKind,
    comp: Option<CompSide>,
    cur: Option<AxisPos>,
    detached: bool,
    top: f64,
    /// The tool rapids down to here before it plunges (at most `top`).
    floor: f64,
    tol: f32,
}

impl Builder {
    fn new(top: f64, floor: f64) -> Builder {
        Builder {
            passes: Vec::new(),
            segs: Vec::new(),
            kind: PassKind::Link,
            comp: None,
            cur: None,
            detached: false,
            top,
            floor: floor.min(top),
            tol: 0.01,
        }
    }

    fn flush(&mut self) {
        if self.segs.iter().any(|s| s.start().is_some()) {
            let segs = std::mem::take(&mut self.segs);
            let mut p = Pass::new(self.kind, segs);
            p.comp = self.comp;
            self.passes.push(p);
        }
    }

    fn push(&mut self, s: Segment, kind: PassKind, comp: Option<CompSide>) {
        if let Some(m) = s.motion() {
            self.tol = m.tol;
        }
        if let Some(start) = s.start().copied() {
            let joins = self.cur.is_some_and(|c| c.same_bits(&start));
            if self.detached || !joins {
                self.flush();
                self.link(start);
            }
            self.detached = false;
            self.cur = s.end().copied();
        }
        if kind != self.kind || comp != self.comp {
            self.flush();
            self.kind = kind;
            self.comp = comp;
        }
        self.segs.push(s);
    }

    fn line(&mut self, a: AxisPos, b: AxisPos, motion: Motion, feed: FeedRef) {
        if a.same_bits(&b) {
            return;
        }
        let m = MotionInfo::new(motion, feed, self.tol);
        let seg = if a.a != b.a {
            Segment::Rotary {
                a,
                b,
                radius: a.xyz.z().max(b.xyz.z()),
                m,
            }
        } else {
            Segment::Line { a, b, m }
        };
        self.segs.push(seg);
    }

    /// Up to the top, across, rapid down to the floor and plunge to `to`,
    /// as one link pass.
    fn link(&mut self, to: AxisPos) {
        let high = |p: AxisPos, top: f64| AxisPos {
            xyz: Point3::new(p.xyz.x(), p.xyz.y(), top.max(p.xyz.z())),
            ..p
        };
        let (kind, comp) = (self.kind, self.comp);
        self.kind = PassKind::Link;
        self.comp = None;
        let over = high(to, self.top);
        // With nothing before it, the toolpath starts above `to`.
        if let Some(c) = self.cur {
            let up = high(c, self.top);
            self.line(c, up, Motion::Retract, FeedRef::Rapid);
            self.line(up, over, Motion::Rapid, FeedRef::Rapid);
        }
        let down = AxisPos {
            xyz: Point3::new(to.xyz.x(), to.xyz.y(), self.floor.max(to.xyz.z())),
            ..to
        };
        self.line(over, down, Motion::Rapid, FeedRef::Rapid);
        self.line(down, to, Motion::Plunge, FeedRef::Plunge);
        self.flush();
        self.kind = kind;
        self.comp = comp;
        self.cur = Some(to);
    }

    /// Back up to the top after the last moves were left out.
    fn finish(&mut self) {
        if self.detached
            && let Some(c) = self.cur
        {
            let up = AxisPos {
                xyz: Point3::new(c.xyz.x(), c.xyz.y(), self.top.max(c.xyz.z())),
                ..c
            };
            self.flush();
            self.kind = PassKind::Retract;
            self.comp = None;
            self.line(c, up, Motion::Retract, FeedRef::Rapid);
        }
        self.flush();
    }
}

/// One warning per part: the places where its moves were left out (`zones`,
/// they met the model or the stock) and the places where it meets the stock
/// and its moves were kept (`kept`, with [`TRIM_STOCK`] off), with the
/// stick-out or flute length that would clear them all.
fn report(parts: &[Part], zones: &[Zone], kept: &[Zone], rotary: bool) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let at_text = |at: AxisPos| {
        if rotary {
            format!(
                "X {:.3}, A {:.1}° at radius {:.3}",
                at.xyz.x(),
                at.a.unwrap_or(0.0),
                at.xyz.z()
            )
        } else {
            format!("({:.3}, {:.3}, {:.3})", at.xyz.x(), at.xyz.y(), at.xyz.z())
        }
    };
    let places = |n: usize| if n == 1 { "place" } else { "places" };
    for (k, p) in parts.iter().enumerate() {
        let mine: Vec<&Zone> = zones
            .iter()
            .filter(|z| z.what.bad & (1 << k) != 0)
            .collect();
        let only: Vec<&Zone> = kept.iter().filter(|z| z.what.bad & (1 << k) != 0).collect();
        if mine.is_empty() && only.is_empty() {
            continue;
        }
        let need = mine
            .iter()
            .chain(&only)
            .map(|z| z.what.need[k])
            .fold(f64::NEG_INFINITY, f64::max);
        // Up to 0.1 mm; a part within EPS of the model clears it.
        let need = libm::ceil((need - EPS) * 10.0) / 10.0;
        let part = p.kind.words();
        let mut found = Vec::new();
        if let Some(first) = mine.first() {
            let n = mine.len();
            let length: f64 = mine.iter().map(|z| z.length).sum();
            let stock = mine.iter().any(|z| z.what.stock & (1 << k) != 0);
            let model = mine.iter().any(|z| z.what.stock & (1 << k) == 0);
            let what = match (model, stock) {
                (true, true) => "the model and the stock",
                (false, true) => "the stock",
                _ => "the model",
            };
            found.push(format!(
                "would touch {what} in {n} {}: {length:.1} mm of cutting moves were left out and linked round above the part, the first at {}",
                places(n),
                at_text(first.at)
            ));
        }
        if let Some(first) = only.first() {
            let n = only.len();
            let length: f64 = only.iter().map(|z| z.length).sum();
            let more = if mine.is_empty() { "" } else { "more " };
            found.push(format!(
                "may touch the stock in {n} {more}{}: {length:.1} mm of cutting moves were kept, the first at {}",
                places(n),
                at_text(first.at)
            ));
        }
        let found = found.join("; it ");
        let fix = match p.kind {
            PartKind::Holder => format!("a stick-out (overall length) of at least {need:.1} mm"),
            PartKind::Flute | PartKind::Shank => {
                format!("a flute length of at least {need:.1} mm")
            }
        };
        let caveat = if only.is_empty() {
            ""
        } else {
            ". Check the places where it may touch the stock with Simulate"
        };
        out.push(Diagnostic::warning(
            "cam.collision.trimmed",
            format!("the {part} {found}; {fix} would clear it{caveat}"),
        ));
    }
    out
}

#[cfg(test)]
mod tests;
