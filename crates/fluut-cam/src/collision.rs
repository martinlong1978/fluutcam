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
//! - **Drilling cycles.** The tool goes down in the hole, so its bottom is
//!   the one place to check. A cycle is left out whole, never made less deep
//!   (#200). The cutter above its flutes is no wider than the hole it makes:
//!   the drill type has a warning of its own for that.
//! - **Compensation in the control.** With `control` the tool is checked where
//!   the control moves it ([`control::moved`], #197); the program keeps the
//!   path.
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
//! - **Contact with the stock.** The cutter above its flutes is as wide as
//!   the cut, so it may touch the walls that the toolpath has cut, and only
//!   not go into them (#248). Where the top map has something in its way, the
//!   cuts themselves say whether it is stock ([`contact`]). The holder and a
//!   wider shank stay clear of all that the map has.
//! - **Trim and link.** Cut, lead and ramp passes keep their clear pieces
//!   (an arc or helix that is cut becomes lines within its tolerance). A
//!   link or retract that collides is left out. Wherever the moves no
//!   longer join, the tool goes up to the lowest height from which the
//!   whole tool clears the model and the stock across the gap, plus the
//!   toolpath's safety distance ([`Bridges`], #92; in a rotary Setup at
//!   the A the move turns through, [`Radii`], #97, and only over what is
//!   within the part's width in Y, #104), across, and plunges down; to the toolpath's top (its clearance) when nothing lower clears.
//!   Straight up and down is clear where its ends are, because a part that
//!   clears the model at one height clears it higher up too.
//!   Where [`MOSTLY`] of the cutting is left out, in more than [`MANY`]
//!   pieces, every gap is crossed at the top: the toolpath is of no use then.
//! - **Report.** Where much is left out, first the share of it, the reason
//!   and what to do (#268). One warning per part with the number of places, the length
//!   of cutting moves left out, the first place, and the stick-out (holder)
//!   or flute length (flute, shank) that would clear every place.

use crate::blind::{BlindFaces, QueryError};
use crate::control;
use crate::cutter::Cutter;
use crate::geometry::{BodyGeom, SetupGeometry};
use crate::monitor::{Cancelled, Monitor, Steps};
use crate::radial::turn_x;
use crate::stock::{LayeredStock, MapKind, Profile, StockFrame, TopMap};
use crate::surface::{FaceSets, SurfaceQuery};
use crate::toolpath::{CamError, Generated, StrategyInput};
use contact::{Ask, Cuts};
use fluut_geom::{Aabb3, Point2, Point3};
use fluut_model::Diagnostic;
use fluut_model::project::SetupKind;
use fluut_model::resolve::Compensation;
use fluut_model::tools::{Tool, ToolShape};
use fluut_path::{
    AxisPos, CompSide, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult,
    linearize,
};
use radii::Radii;
use rayon::prelude::*;
use std::collections::BTreeMap;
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
const FLUTE_GAP: f64 = fluut_path::FLUTE_GAP;
/// A part this little above its bottom does not count, mm (the tolerance
/// Simulate allows too); also the length to which a change between clear
/// and colliding is bisected.
const EPS: f64 = fluut_path::TOUCH;
/// Radius of the pin that finds the model above the tip, mm.
const PIN: f64 = 1e-3;
/// A tip this far below the model straight above it cuts the model on
/// purpose (2-D types), mm: the model is not the material there.
const INSIDE: f64 = 0.05;
/// The most a rotary grid step moves the model at its largest radius, mm.
const ROTARY_SHIFT: f64 = 0.05;
/// How deep a contact may be that is only between two checked places of a
/// move, mm: see [`World::fine`].
const UNSEEN: f64 = 0.02;
/// The same for the flute part against the stock, where contact is told from
/// entry exactly ([`contact`]): the entry between two checked places that are
/// free, where the whole way between them could not be shown to be.
const UNSEEN_ENTRY: f64 = 5e-4;
/// The part of the cutting that is left out from which that is the first
/// thing to say.
const MOSTLY: f64 = 0.25;
/// With so much left out, and in more pieces than this, the tool goes from
/// one to the next at the top.
const MANY: usize = 1000;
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
    tool: &'a Tool,
    /// How far above the material the tool crosses a gap, mm.
    safety: f64,
    /// The tool radius and the tolerance, if the control offsets the path
    /// (`control` compensation).
    control: Option<[f64; 2]>,
}

impl<'a> Check<'a> {
    pub fn new(input: &StrategyInput<'a>) -> Option<Check<'a>> {
        let breps = input
            .geometry
            .bodies
            .iter()
            .any(|b| matches!(b.geom, BodyGeom::Brep(_)));
        let check = Check::of(input);
        (!check.parts.is_empty() && (breps || check.stock.is_some())).then_some(check)
    }

    fn of(input: &StrategyInput<'a>) -> Check<'a> {
        let rotary = input.setup_kind == SetupKind::Rotary;
        let params =
            fluut_model::resolve::resolve(&input.toolpath.params, input.tool, input.material);
        Check {
            geometry: input.geometry,
            parts: parts(input.tool),
            rotary,
            stock: StockStart::of(input, rotary),
            profile: Profile::of(input.tool),
            tool: input.tool,
            safety: params.linking.safety_distance.max(0.0),
            control: params
                .contour()
                .filter(|c| c.compensation == Compensation::Control)
                .map(|_| {
                    let tol = params.passes.machining_tolerance.max(1e-4);
                    [input.tool.radius(), tol]
                }),
        }
    }

    /// Trims `g` where the tool's parts would meet the model, reporting
    /// progress and looking for a cancel through `monitor`.
    pub fn apply(
        &self,
        g: Generated,
        monitor: Option<&dyn Monitor>,
    ) -> Result<Generated, CamError> {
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

    fn apply_with(&self, g: Generated, steps: &Progress) -> Result<Generated, CamError> {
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
        let world = World::new(self.geometry, &parts, self.rotary, None)?;
        if world.model.is_none() && map.is_none() {
            return Ok(g);
        }
        // The stock the bridges over the gaps start from.
        let bridge_map = map.clone();
        // Where the control moves the tool aside, the parts are there too
        // (#197). The passes are the same, one for one.
        let moved = self
            .control
            .map(|[r, tol]| control::moved(&g.result, r, tol, control::Back::Low))
            .transpose()
            .map_err(CamError::Path)?;
        let passes = moved.as_ref().map_or(&g.result, |m| &m.result).passes();
        // The model, in parallel over the passes.
        let mut checked: Vec<PassOut> = if world.model.is_some() {
            passes
                .par_iter()
                .zip(g.result.passes())
                .map(|(p, own)| {
                    let out = world.pass(p, steps);
                    steps.add(own.segments.len() as u64);
                    out
                })
                .collect()
        } else {
            passes.iter().map(PassOut::kept_whole).collect()
        };
        // The stock, in order, each piece against what the pieces before
        // it left.
        if let (Some(mut map), Some(start)) = (map, &self.stock) {
            let own = g.result.passes();
            // What this toolpath has cut, for the part that may touch it.
            let mut cuts = (parts.iter())
                .find(|p| p.kind == PartKind::Flute)
                .map(|p| Cuts::new(p, self.profile, self.rotary, start.block()));
            // A rotary type went as low between its cuts as the cuts before
            // let it (#217). Once one of them is left out, the cutter may
            // meet what it would have cut.
            let mut short = false;
            for ((p, own), out) in passes.iter().zip(own).zip(checked.iter_mut()) {
                if self.rotary && short && self.meets_left(p, &map) {
                    out.items = vec![Item::Gap];
                    out.changed = true;
                }
                self.stock_pass(p, out, &parts, start, (&mut map, &mut cuts), steps);
                short |= out.changed;
                steps.add(own.segments.len() as u64);
            }
        }
        if checked.iter().all(|c| !c.changed) {
            let kept: Vec<Zone> = checked.into_iter().flat_map(|c| c.kept).collect();
            let mut g = g;
            g.diagnostics
                .extend(report(&parts, &[], &kept, self.rotary));
            return Ok(g);
        }
        // The control cannot move the tool aside in the middle of a pass:
        // after a gap it would go down on the edge (#156).
        let cut_up = |(p, c): (&Pass, &PassOut)| p.comp.is_some() && c.changed;
        if self.control.is_some() && passes.iter().zip(&checked).any(cut_up) {
            let (zones, kept): (Vec<_>, Vec<_>) =
                checked.into_iter().map(|c| (c.zones, c.kept)).unzip();
            let mut g = g;
            g.diagnostics
                .extend(report(&parts, &zones.concat(), &kept.concat(), self.rotary));
            g.diagnostics.push(Diagnostic::error(
                "cam.collision.compensation",
                "moves must be left out to keep the tool clear, and with `control` compensation \
                 the control cannot start again in the middle of a pass: use a longer tool, or \
                 the compensation `computer`",
            ));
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
        let mut bridges = Bridges::new(
            self,
            &parts,
            world.model.as_ref(),
            bridge_map.map(|m| (m, self.stock.as_ref().and_then(StockStart::layers))),
            FLUTE_GAP,
        );
        let share = left_out(g.result.passes(), &checked);
        let gaps = gaps(&checked);
        // Little is left between them: not worth the time to find how low
        // the tool can cross each.
        bridges.high = share >= MOSTLY && gaps.len() > MANY;
        bridges.plan(&gaps, steps);
        // A rotary type rapids down to just above what is left at each place
        // (#217): the highest of these says nothing about another place.
        let floor = if self.rotary { f64::INFINITY } else { floor };
        let mut b = Builder::new(top, floor, Some(bridges));
        let mut zones = Vec::new();
        let mut kept = Vec::new();
        for (p, c) in g.result.passes().iter().zip(checked) {
            steps.check();
            zones.extend(c.zones);
            kept.extend(c.kept);
            if self.control.is_some() && !c.changed {
                // The program has the path, not the way of the tool.
                for s in &p.segments {
                    b.push(s.clone(), p.kind, p.comp);
                }
                b.flush();
                continue;
            }
            for item in c.items {
                match item {
                    Item::Seg(s) => b.push(s, p.kind, p.comp),
                    Item::Gap => b.detached = true,
                }
            }
            b.flush();
        }
        b.finish();
        let result = ToolpathResult::new(b.passes).map_err(CamError::Path)?;
        let mut diagnostics = g.diagnostics;
        diagnostics.extend(report(&parts, &zones, &kept, self.rotary));
        if share >= MOSTLY
            && let Some(d) = mostly(&parts, &zones, share)
        {
            diagnostics.insert(0, d);
        }
        Ok(Generated {
            result,
            diagnostics,
        })
    }
}

impl Check<'_> {
    /// Whether the cutter meets the stock left in `map` on the pass `p`
    /// between two cuts of a rotary toolpath. The way straight up out of a
    /// cut and the plunge do not count.
    fn meets_left(&self, p: &Pass, map: &TopMap) -> bool {
        let rn = self.tool.radius() - FLUTE_GAP;
        let across = |s: &Segment| {
            let (Some(a), Some(b), Some(m)) = (s.start(), s.end(), s.motion()) else {
                return false;
            };
            let up = a.xyz.x() == b.xyz.x() && a.a == b.a && b.xyz.z() >= a.xyz.z();
            if up || !matches!(m.motion, Motion::Rapid | Motion::Retract | Motion::Link) {
                return false;
            }
            let top = if short_turn(a, b) {
                map.top_in_band(a, b, rn)
            } else {
                map.radius_near(a.xyz.x(), b.xyz.x(), rn)
            };
            top.is_some_and(|t| t > a.xyz.z().min(b.xyz.z()) + EPS)
        };
        matches!(p.kind, PassKind::Link | PassKind::Retract) && p.segments.iter().any(across)
    }

    /// Checks what the model check of pass `p` kept (`out`) against the
    /// stock in `map`, a piece at a time, carving each piece's kept cutting
    /// moves into `map` after it, and taking all of them into `cuts`.
    fn stock_pass(
        &self,
        p: &Pass,
        out: &mut PassOut,
        parts: &[Part],
        start: &StockStart,
        (map, cuts): (&mut TopMap, &mut Option<Cuts>),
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
                    cuts: cuts.as_ref(),
                    rotary: self.rotary,
                }),
                rotary: self.rotary,
                step: step_of(parts),
            };
            let checked = world.pass(&piece, steps);
            drop(world);
            if let Some(cuts) = cuts {
                cuts.add(
                    checked.items.iter().filter_map(|i| match i {
                        Item::Seg(s) => Some(s),
                        Item::Gap => None,
                    }),
                    true,
                );
                // Where a move was left out the stock is not cut, but it would
                // be with longer flutes.
                if checked.changed && cutting(piece.kind) {
                    cuts.add(&piece.segments, false);
                }
            }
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

    /// Without what the parts of `kind` meet.
    fn without(mut self, parts: &[Part], kind: PartKind) -> Eval {
        for (k, _) in parts.iter().enumerate().filter(|(_, p)| p.kind == kind) {
            self.bad &= !(1 << k);
            self.stock &= !(1 << k);
            self.need[k] = f64::NEG_INFINITY;
        }
        self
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
    fn new(g: &'g SetupGeometry, parts: &[Part], widen: f64) -> Result<Frame<'g>, QueryError> {
        let cutters = parts
            .iter()
            .map(|p| Cutter::flat(2.0 * (p.radius + widen)))
            .collect::<Option<Vec<_>>>()
            .ok_or(QueryError::Cutter)?;
        let pin = Cutter::flat(2.0 * PIN).ok_or(QueryError::Cutter)?;
        let q = SurfaceQuery::new(g, &FaceSets::default(), pin, 0.0)?;
        Ok(Frame { q, cutters, pin })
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

    /// No part, `more` wider and lower than it is, meets the model on the
    /// straight move from `a` to `b`.
    ///
    /// Every point under a part on the way is within `√(r² + (d/2)²)` of
    /// one of the ends, `d` apart: along the move it is between the ends,
    /// and so at most `d/2` from the nearer one, or it is beyond an end,
    /// which is then nearer to it than the place on the way was. So drops
    /// of parts that wide at the ends, both as low as the lower end, see
    /// all of the way.
    fn covered(&self, parts: &[Part], a: &AxisPos, b: &AxisPos, more: f64) -> bool {
        let (pa, pb) = (xy(a), xy(b));
        let d = (pb - pa).length();
        let low = a.xyz.z().min(b.xyz.z());
        parts.iter().all(|p| {
            let r = p.radius + more;
            let Some(c) = Cutter::flat(2.0 * (r * r + 0.25 * d * d).sqrt()) else {
                return false;
            };
            let floor = low + p.bottom - more + EPS;
            let clear = |q: Point2| self.q.top_with(&c, q.x(), q.y(), floor).is_none();
            clear(pa) && (d == 0.0 || clear(pb))
        })
    }
}

/// The model in W (3-axis and indexed Setups), or turned with A (rotary).
enum Model<'g> {
    Flat(Frame<'g>),
    Rotary(Rotary<'g>),
}

/// Rotary Setups: turned frames on a grid of A, and the bounds on the
/// model the check and the bridges use ([`Radii`]).
struct Rotary<'g> {
    base: &'g SetupGeometry,
    /// Grid step, radians.
    step: f64,
    /// How far the model moves within half a step, mm: the parts are
    /// widened and lowered by it.
    shift: f64,
    slots: Vec<OnceLock<Option<Frame<'static>>>>,
    /// The model as the drops see it, unturned.
    query: SurfaceQuery<'g>,
    /// Made for the first check bound or bridge.
    radii: OnceLock<Radii>,
}

impl Rotary<'_> {
    fn frame(&self, parts: &[Part], a_deg: f64) -> Option<&Frame<'static>> {
        let n = self.slots.len();
        let a = a_deg.to_radians().rem_euclid(TAU);
        self.slot(parts, ((a / self.step).round() as usize) % n)
    }

    /// The frame of slot `i`.
    fn slot(&self, parts: &[Part], i: usize) -> Option<&Frame<'static>> {
        self.slots[i]
            .get_or_init(|| {
                let turn = i as f64 * self.step;
                let g = SetupGeometry::transformed(&self.base.bodies, &turn_x(turn)).ok()?;
                match Frame::new(&g, parts, self.shift) {
                    Ok(f) => Some(f.into_owned()),
                    Err(QueryError::Cutter) => None,
                    // Seen before it was turned, but not now.
                    Err(QueryError::Blind(b)) => b.moved(&turn_x(-turn)).raise(),
                }
            })
            .as_ref()
    }

    /// The model's height under the tool as A turns, for the check and
    /// the bridges (#97, #105).
    fn radii(&self) -> &Radii {
        self.radii.get_or_init(|| Radii::new(&self.query))
    }

    /// No part can meet the model on the short move from `a` to `b`, by the
    /// drops of wider and lower parts in one turned frame.
    ///
    /// The frame is at an angle that is at most `off` from every A of the
    /// move. A point of the model that a part can meet is no farther from
    /// the axis than the model is near those X ([`Radii::reach_near`]), so
    /// between the frame and any place of the move it goes at most that far
    /// times `off`. The frame is on a grid as coarse as the turn allows, so
    /// that moves near each other share it.
    fn covered(&self, parts: &[Part], a: &AxisPos, b: &AxisPos) -> bool {
        let widest = parts.iter().map(|p| p.radius).fold(0.0, f64::max);
        let (xa, xb) = (a.xyz.x(), b.xyz.x());
        let reach = self
            .radii()
            .reach_near(xa.min(xb) - widest, xa.max(xb) + widest);
        if !reach.is_finite() {
            return false;
        }
        let (aa, ab) = (a.a.unwrap_or(0.0), b.a.unwrap_or(0.0));
        let half = 0.5 * (ab - aa).abs().to_radians();
        let mid = (0.5 * (aa + ab)).to_radians().rem_euclid(TAU);
        let mut every = 1.0;
        while 2.0 * every * self.step <= half {
            every *= 2.0;
        }
        let i = (mid / (self.step * every)).round() * every;
        // Past the last slot is the first one, a whole turn on.
        let (i, at) = if i as usize >= self.slots.len() {
            (0, TAU)
        } else {
            (i as usize, i * self.step)
        };
        let off = half + (mid - at).abs();
        self.slot(parts, i)
            .is_some_and(|f| f.covered(parts, a, b, reach * off + EPS))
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

    /// The box that holds all of the material, seen from above (planar only):
    /// its lower and its upper corner.
    fn block(&self) -> Option<[[f64; 2]; 2]> {
        match *self {
            StockStart::Block(b) => Some([[b.min.x(), b.min.y()], [b.max.x(), b.max.y()]]),
            StockStart::Cylinder { .. } => None,
            StockStart::Layered(s) => {
                let r = Some(s.above(f64::NEG_INFINITY)).filter(|r| !r.is_empty())?;
                let (a, b) = r.bbox();
                // The layers are rounded.
                Some([[a.x() - EPS, a.y() - EPS], [b.x() + EPS, b.y() + EPS]])
            }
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
    /// The cuts that made it, where contact is to be told from entry.
    cuts: Option<&'a Cuts>,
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

    /// The cuts, for a part of `kind`: only the cutter above its flutes may
    /// touch what they left.
    fn cuts_for(&self, kind: PartKind) -> Option<&Cuts> {
        self.cuts.filter(|_| kind == PartKind::Flute)
    }

    /// Whether the part `p` only touches the stock on the move from `a` to `b`,
    /// its lowest tip at `low`, where no stock near it is higher than `top`:
    /// the quick answer of [`Cuts::same_way`].
    fn touches(&self, p: &Part, (a, b): (&AxisPos, &AxisPos), low: f64, top: f64) -> bool {
        self.cuts_for(p.kind)
            .is_some_and(|c| c.same_way(&Ask { a, b, top }, low + p.bottom))
    }

    /// As [`Stock::touches`], by the full answer of [`Cuts::swept`].
    fn brushes(&self, p: &Part, (a, b): (&AxisPos, &AxisPos), low: f64, top: f64) -> bool {
        self.cuts_for(p.kind)
            .is_some_and(|c| c.swept(&Ask { a, b, top }, low + p.bottom, self.map))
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

    /// As [`Stock::bound`]; in a rotary Setup only at the angles that the
    /// move turns through, and only what is not beside the part.
    fn bound_near(&self, a: &AxisPos, b: &AxisPos, r: f64) -> f64 {
        if (self.rotary || self.map.kind == MapKind::Cylindrical) && short_turn(a, b) {
            let top = self.map.top_in_band(a, b, r);
            return top.unwrap_or(f64::NEG_INFINITY);
        }
        self.bound(a, b, r)
    }
}

/// Drops along a bridge are at most this far apart, mm.
const BRIDGE_STEP: f64 = 0.2;
/// A piece of a bridge whose bound is this little above the highest need
/// found so far is not refined, mm.
const BRIDGE_TOL: f64 = 0.02;

/// The heights at which the tool crosses the gaps the check leaves (#92):
/// the lowest tip height from which every part of the tool, and the cutter
/// itself, clears the model and the stock along the straight move across,
/// plus the toolpath's safety distance. The stock is the one the check
/// started from, lowered by every move kept before the gap.
///
/// In a rotary Setup the move across turns A. The model counts at the A it
/// turns through while it is in reach, at its true radius ([`Radii`], #97),
/// and only where it is not beside the part along Y
/// ([`Radii::need_in_band`], #104). So does the stock
/// ([`TopMap::top_in_band`]), over the whole ranges of X, Y and A of the
/// move, so that no part meets it even if the axes do not move together. As
/// the model is inside the stock but where a cut went into it, that holds for
/// the model too. A move that turns A by a half turn or more
/// ([`short_turn`]) counts what is beside the part as well, and the stock at
/// every angle: some controllers turn it the other way round.
struct Bridges<'w> {
    /// The check's parts and, last, the cutter: from the tip up, as wide as
    /// the tool.
    parts: Vec<Part>,
    /// Per part, the cutter whose drops give its need on the model, and how
    /// far its tip is below the part's: see [`Bridges::new`].
    cutters: Vec<(Cutter, f64)>,
    /// The check's parts, as the turned frames of a rotary model know them.
    checked: Vec<Part>,
    /// What the model needs of the bridges to come ([`Bridges::plan`]):
    /// where each ends, its need across and at its end.
    pre: Vec<(AxisPos, f64, f64)>,
    /// The bridges built so far.
    used: usize,
    model: Option<&'w Model<'w>>,
    stock: Option<(TopMap, Option<&'w LayeredStock>)>,
    profile: Profile,
    rotary: bool,
    safety: f64,
    /// Every bridge is at the top, and only the way down from it is worked
    /// out.
    high: bool,
}

impl<'w> Bridges<'w> {
    /// The drops along a bridge are [`BRIDGE_STEP`] (`s`) apart at most.
    /// Every point of a part between two drops is within `s` along the move
    /// of one of them, on the side away from it, so a part widened from
    /// radius `ρ` to `√(ρ² + s²)` at the drops covers the part at every
    /// position between them. A flat cylinder (the holder, a shank, a flat
    /// cutter) is widened as it is; a ball or bull cutter by its corner,
    /// about the same centre, so its tip is lower by the corner's growth.
    fn new(
        check: &Check<'w>,
        parts: &[Part],
        model: Option<&'w Model<'w>>,
        stock: Option<(TopMap, Option<&'w LayeredStock>)>,
        slim: f64,
    ) -> Bridges<'w> {
        let tool = check.tool;
        let s2 = BRIDGE_STEP * BRIDGE_STEP;
        let wide = |rho: f64| (rho * rho + s2).sqrt();
        let mut all = parts.to_vec();
        let mut cutters: Vec<(Cutter, f64)> = Vec::with_capacity(parts.len() + 1);
        for p in parts {
            if let Some(c) = Cutter::flat(2.0 * wide(p.radius)) {
                cutters.push((c, 0.0));
            }
        }
        // The cutter, `slim` narrower with the same tip, so a wall the
        // cut only touches does not lift the bridge.
        let rn = (tool.radius() - slim).max(PIN);
        let corner = match tool.shape {
            ToolShape::Ball | ToolShape::Bull => tool.corner_radius().clamp(0.0, rn),
            ToolShape::Flat | ToolShape::V | ToolShape::Taper | ToolShape::Drill => 0.0,
        };
        let own = if corner > 0.0 {
            let cw = wide(corner);
            Cutter::new(2.0 * (rn - corner + cw), cw).map(|c| (c, cw - corner))
        } else {
            Cutter::flat(2.0 * wide(rn)).map(|c| (c, 0.0))
        };
        if let Some(c) = own {
            all.push(Part {
                // Never reported: the cutter itself is not trimmed.
                kind: PartKind::Flute,
                radius: rn,
                bottom: 0.0,
            });
            cutters.push(c);
        }
        // A part whose cutter could not be made: no bridge below the top.
        if cutters.len() != all.len() {
            all.clear();
        }
        Bridges {
            parts: all,
            cutters,
            checked: parts.to_vec(),
            pre: Vec::new(),
            used: 0,
            model,
            stock,
            profile: check.profile,
            rotary: check.rotary,
            safety: check.safety,
            high: false,
        }
    }

    /// Takes the cutting moves of `passes` out of the stock.
    fn carve(&mut self, passes: &[Pass]) {
        if let Some((map, _)) = &mut self.stock
            && !passes.is_empty()
        {
            map.carve(passes.iter().flat_map(|p| &p.segments), &self.profile);
        }
    }

    /// Whether the bridges can be lower than the top.
    fn usable(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Works out, in parallel, what the model needs of the bridges over
    /// `gaps` (from, to), in the order the builder asks for them.
    fn plan(&mut self, gaps: &[(AxisPos, AxisPos)], steps: &Progress) {
        let this = &*self;
        let pre: Vec<(AxisPos, f64, f64)> = gaps
            .par_iter()
            .map(|(c, to)| {
                steps.check();
                (*to, this.model_need(c, to), this.model_at(to))
            })
            .collect();
        self.pre = pre;
        self.used = 0;
    }

    /// The bridge from `a` to `b`: the height of the move across, never
    /// below either end, and how low the tool may rapid down to `b` after
    /// it: the type's own rapid floor `floor`, but no more than the safety
    /// distance above the highest model and stock within the cutter's
    /// radius there and never below them, nor below `b`. (The parts that do
    /// not cut clear at `b`, so they clear higher up too.)
    fn next(&mut self, a: &AxisPos, b: &AxisPos, floor: f64) -> (f64, f64) {
        let (across, at) = match self.pre.get(self.used) {
            Some((to, need, at)) if to.same_bits(b) => (*need, *at),
            _ => {
                debug_assert!(self.pre.is_empty(), "the gaps are out of step");
                (self.model_need(a, b), self.model_at(b))
            }
        };
        self.used += 1;
        let across = across.max(self.stock_need(a, b));
        (
            (across + self.safety).max(a.xyz.z()).max(b.xyz.z()),
            self.landing(b, at, floor),
        )
    }

    /// How low the tool may rapid down to `b` from straight above it, where
    /// the model comes up to `model`: see [`Bridges::next`].
    fn landing(&self, b: &AxisPos, model: f64, floor: f64) -> f64 {
        let at = model.max(self.stock_at(b));
        floor.min(at + self.safety).max(at).max(b.xyz.z())
    }

    /// The highest model within the cutter's radius of `to`'s axis.
    fn model_at(&self, to: &AxisPos) -> f64 {
        let (x, y) = (to.xyz.x(), to.xyz.y());
        let Some((cut, (c, lift))) = self.parts.last().zip(self.cutters.last()) else {
            return f64::INFINITY;
        };
        match self.model {
            None => f64::NEG_INFINITY,
            Some(Model::Flat(f)) => {
                f.q.top_with(c, x, y, f64::NEG_INFINITY)
                    .map_or(f64::NEG_INFINITY, |t| t + lift)
            }
            Some(Model::Rotary(r)) => {
                match (
                    r.frame(&self.checked, to.a.unwrap_or(0.0)),
                    Cutter::flat(2.0 * (cut.radius + r.shift)),
                ) {
                    (Some(f), Some(c)) => {
                        f.q.top_with(&c, x, y, f64::NEG_INFINITY)
                            .map_or(f64::NEG_INFINITY, |t| t + r.shift)
                    }
                    // No turned frame: the bound the bridges use.
                    _ => r.radii().need(to, to, &[(cut.radius, 0.0)]),
                }
            }
        }
    }

    /// The highest stock within the cutter's radius of `to`'s axis.
    fn stock_at(&self, to: &AxisPos) -> f64 {
        let (Some(cut), Some((map, layers))) = (self.parts.last(), &self.stock) else {
            return f64::NEG_INFINITY;
        };
        Stock {
            layers: *layers,
            map,
            cuts: None,
            rotary: self.rotary,
        }
        .top_at(to, cut.radius + EPS)
        .unwrap_or(f64::NEG_INFINITY)
    }

    /// The lowest tip height at which no part meets the stock along the
    /// move (−∞ when no stock is near).
    fn stock_need(&self, a: &AxisPos, b: &AxisPos) -> f64 {
        let Some((map, layers)) = self.stock.as_ref().filter(|_| !self.high) else {
            return f64::NEG_INFINITY;
        };
        let planar = !self.rotary && map.kind == MapKind::Planar;
        let (pa, pb) = (xy(a), xy(b));
        self.parts
            .iter()
            .map(|p| {
                let top = if planar {
                    // The layers sampled finely: their usual reach of a
                    // quarter radius past the part would lift a bridge
                    // beside a wall over the wall.
                    map.top_along(pa, pb, p.radius).and_then(|m| match layers {
                        Some(l) => l
                            .layers_top_along_within(pa, pb, p.radius, BRIDGE_TOL)
                            .map(|t| t.min(m)),
                        None => Some(m),
                    })
                } else if short_turn(a, b) {
                    // Only at the A the move turns through, and only what
                    // is not beside the part.
                    map.top_in_band(a, b, p.radius)
                } else {
                    map.radius_near(a.xyz.x(), b.xyz.x(), p.radius)
                };
                top.unwrap_or(f64::NEG_INFINITY) - p.bottom
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The lowest tip height at which no part meets the model along the
    /// move (−∞ when the model is not near).
    fn model_need(&self, a: &AxisPos, b: &AxisPos) -> f64 {
        if self.high {
            return f64::INFINITY;
        }
        match self.model {
            None => f64::NEG_INFINITY,
            Some(Model::Rotary(r)) => {
                let parts: Vec<(f64, f64)> =
                    self.parts.iter().map(|p| (p.radius, p.bottom)).collect();
                if short_turn(a, b) {
                    r.radii().need_in_band(a, b, &parts)
                } else {
                    r.radii().need(a, b, &parts)
                }
            }
            Some(Model::Flat(f)) => self.flat_need(&f.q, xy(a), xy(b)),
        }
    }

    /// Branch and bound along the XY move from `a` to `b`: the primitive
    /// boxes bound each piece; a piece that could raise the answer is
    /// halved, with a drop of the widened parts at its middle, until it is
    /// no longer than [`BRIDGE_STEP`], when the drops at its ends cover it.
    /// Never below the true need, and at most [`BRIDGE_TOL`] above it (plus
    /// the widening) where the bound prunes.
    fn flat_need(&self, q: &SurfaceQuery, a: Point2, b: Point2) -> f64 {
        let d = b - a;
        let len = d.length();
        let at = |t: f64| a + d * t;
        let drop = |t: f64| -> f64 {
            let p = at(t);
            self.parts
                .iter()
                .zip(&self.cutters)
                .filter_map(|(part, (c, lift))| {
                    q.top_with(c, p.x(), p.y(), f64::NEG_INFINITY)
                        .map(|tip| tip + lift - part.bottom)
                })
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let bound = |t0: f64, t1: f64| -> f64 {
            let (p, r) = (at(t0), at(t1));
            self.parts
                .iter()
                .map(|part| q.bound_within(part.radius, p, r) - part.bottom)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let mut best = drop(0.0).max(drop(1.0));
        let mut out = best;
        let mut stack = vec![(0.0f64, 1.0f64)];
        while let Some((t0, t1)) = stack.pop() {
            if (t1 - t0) * len <= BRIDGE_STEP {
                continue;
            }
            let u = bound(t0, t1);
            if u <= best + BRIDGE_TOL {
                out = out.max(u);
                continue;
            }
            let tm = 0.5 * (t0 + t1);
            best = best.max(drop(tm));
            stack.push((tm, t1));
            stack.push((t0, tm));
        }
        out.max(best)
    }
}

/// What the moves between the cuts of a rotary type have to go over (#217):
/// the model, and the stock that the toolpath starts from.
pub(crate) struct Ground<'a> {
    check: Check<'a>,
    model: Option<Model<'a>>,
    map: TopMap,
}

impl<'a> Ground<'a> {
    /// `None` when the stock is not known, or the parts of the tool have no
    /// height query: then no move can be shown to be free.
    pub fn new(input: &StrategyInput<'a>) -> Option<Ground<'a>> {
        let check = Check::of(input);
        let map = check.stock.as_ref()?.map()?;
        if !check.rotary || map.kind != MapKind::Cylindrical {
            return None;
        }
        // The type itself stops at a face that cannot be seen.
        let model = Model::new(check.geometry, &check.parts, true).ok()?;
        Some(Ground { check, model, map })
    }

    /// The heights over it, with nothing cut yet.
    pub fn over(&self) -> Option<Over<'_>> {
        let b = Bridges::new(
            &self.check,
            &self.check.parts,
            self.model.as_ref(),
            Some((self.map.clone(), None)),
            0.0,
        );
        b.usable().then_some(Over(b))
    }
}

/// How low the tool may be between two cuts of a rotary type: the bounds of
/// [`Bridges`], with the cutter at its full width, over the stock that the
/// cuts so far have left.
pub(crate) struct Over<'w>(Bridges<'w>);

impl std::fmt::Debug for Over<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Over").finish_non_exhaustive()
    }
}

impl Over<'_> {
    /// Takes the cutting moves of `passes` out of the stock.
    pub fn carve(&mut self, passes: &[Pass]) {
        self.0.carve(passes);
    }

    /// The lowest radius of the tip at which no part of the tool, the cutter
    /// among them, meets the model or the stock on the move from `a` to `b`,
    /// at any A between (−∞ when nothing is near). A tip at this radius may
    /// touch. The stock counts at every X and A of the move together, so
    /// the axes need not go evenly; when A turns by a half turn or more it
    /// counts at every angle, as does the model, since some controllers go
    /// the other way round ([`short_turn`]).
    pub fn need(&self, a: &AxisPos, b: &AxisPos) -> f64 {
        let stock = self.0.stock_need(a, b);
        // The model at its farthest from the axis there, at any A, is quick
        // to see, and mostly lower than what is left round it.
        let far = match self.0.model {
            None => return stock,
            Some(Model::Flat(_)) => f64::INFINITY,
            Some(Model::Rotary(r)) => {
                let (lo, hi) = (a.xyz.x().min(b.xyz.x()), a.xyz.x().max(b.xyz.x()));
                (self.0.parts.iter())
                    .map(|p| r.radii().reach_near(lo - p.radius, hi + p.radius) - p.bottom)
                    .fold(f64::NEG_INFINITY, f64::max)
            }
        };
        if far <= stock {
            return stock;
        }
        stock.max(self.0.model_need(a, b))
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
    ) -> Result<World<'g>, BlindFaces> {
        if let Some(b) = BlindFaces::lost(g) {
            return Err(b);
        }
        Ok(World {
            parts: parts.to_vec(),
            model: match Model::new(g, parts, rotary) {
                Ok(m) => m,
                Err(QueryError::Cutter) => None,
                Err(QueryError::Blind(b)) => return Err(b),
            },
            stock,
            rotary,
            step: step_of(parts),
        })
    }
}

/// Whether the moves of a pass of `kind` make the part: they are cut to
/// pieces where they collide, and the others are left out whole.
fn cutting(kind: PassKind) -> bool {
    matches!(kind, PassKind::Cut | PassKind::Lead | PassKind::Ramp)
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
    fn new(
        g: &'g SetupGeometry,
        parts: &[Part],
        rotary: bool,
    ) -> Result<Option<Model<'g>>, QueryError> {
        Ok(Some(if rotary {
            // The model's largest radius, from the primitive boxes, for
            // the A grid step.
            let pin = Cutter::flat(2.0 * PIN).ok_or(QueryError::Cutter)?;
            let q = SurfaceQuery::new(g, &FaceSets::default(), pin, 0.0)?;
            let mut rmax = 0.0f64;
            for b in q.boxes() {
                let y = b.min.y().abs().max(b.max.y().abs());
                let z = b.min.z().abs().max(b.max.z().abs());
                rmax = rmax.max((y * y + z * z).sqrt());
            }
            if rmax <= 0.0 {
                return Ok(None);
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
                query: q,
                radii: OnceLock::new(),
            })
        } else {
            Model::Flat(Frame::new(g, parts, 0.0)?)
        }))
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
                    && !s.touches(part, (p, p), z, t)
                    && !s.brushes(part, (p, p), z, t)
                {
                    e.bad |= 1 << k;
                    e.stock |= 1 << k;
                    // What a part that may touch the stock needs is worked
                    // out later: [`World::needed`].
                    if s.cuts_for(part.kind).is_none() {
                        e.need[k] = e.need[k].max(t - z);
                    }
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
            Some(Model::Rotary(r)) => {
                let parts: Vec<(f64, f64)> =
                    self.parts.iter().map(|p| (p.radius, p.bottom)).collect();
                r.radii().need(a, b, &parts) <= low + EPS
            }
        };
        model
            && self.stock.as_ref().is_none_or(|s| {
                self.parts.iter().all(|p| {
                    let top = s.bound(a, b, p.radius);
                    top <= low + p.bottom + EPS || s.touches(p, (a, b), low, top)
                })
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

    /// No part can meet the model or the stock on the short move from `a`
    /// to `b`: tighter than [`World::clear`], and slower.
    fn covered(&self, a: &AxisPos, b: &AxisPos) -> bool {
        let model = match &self.model {
            None => true,
            Some(Model::Flat(f)) => f.covered(&self.parts, a, b, 0.0),
            Some(Model::Rotary(r)) => r.covered(&self.parts, a, b),
        };
        let low = a.xyz.z().min(b.xyz.z());
        model
            && self.stock.as_ref().is_none_or(|s| {
                self.parts.iter().all(|p| {
                    let top = s.bound_near(a, b, p.radius);
                    top <= low + p.bottom + EPS
                        || s.touches(p, (a, b), low, top)
                        || s.brushes(p, (a, b), low, top)
                })
            })
    }

    /// The move from `a` to `b` is so short that checks at its ends see
    /// every contact on it that is deeper than [`UNSEEN`].
    ///
    /// - **The turn.** The turned frames that the ends are checked in are at
    ///   most one grid step apart, and each holds for half a step to both
    ///   sides ([`Rotary::shift`]), so they hold for every A between. The
    ///   stock has no frames: it goes at most [`ROTARY_SHIFT`] at its
    ///   largest radius near the part.
    /// - **The way across.** A part of radius `r` at both ends, `d` apart,
    ///   leaves at most `√(r² + (d/2)²) − r` of its way free beside them.
    /// - **The way down.** What only the higher end is over is missed by at
    ///   most the way down. Straight down the lower end sees everything.
    fn fine(&self, a: &AxisPos, b: &AxisPos) -> bool {
        let d = (xy(b) - xy(a)).length();
        let down = (b.xyz.z() - a.xyz.z()).abs();
        let slim = self
            .parts
            .iter()
            .map(|p| p.radius)
            .fold(f64::INFINITY, f64::min);
        if d > 0.0 && ((slim * slim + 0.25 * d * d).sqrt() - slim > UNSEEN || down.min(d) > UNSEEN)
        {
            return false;
        }
        let turn = self.turn(a, b);
        if turn == 0.0 {
            return true;
        }
        let model = match &self.model {
            Some(Model::Rotary(r)) => turn <= r.step,
            _ => true,
        };
        model
            && self.stock.as_ref().is_none_or(|s| {
                let near = |p: &Part| s.map.radius_near(a.xyz.x(), b.xyz.x(), p.radius);
                let far = self.parts.iter().filter_map(near).fold(0.0, f64::max);
                turn * far <= ROTARY_SHIFT
            })
    }

    /// The stock knows the cuts that made it, and which part may touch them.
    /// (In a rotary Setup only the quick answer uses them.)
    fn exact(&self) -> Option<&Part> {
        let s = self.stock.as_ref().filter(|s| !s.rotary)?;
        self.parts.iter().find(|p| s.cuts_for(p.kind).is_some())
    }

    /// As [`World::fine`], for an entry of the part `p` that is deeper than
    /// [`UNSEEN_ENTRY`].
    fn finer(&self, p: &Part, a: &AxisPos, b: &AxisPos) -> bool {
        let d = (xy(b) - xy(a)).length();
        let down = (b.xyz.z() - a.xyz.z()).abs();
        let free = (p.radius * p.radius + 0.25 * d * d).sqrt() - p.radius;
        free <= UNSEEN_ENTRY && down.min(d) <= UNSEEN_ENTRY
    }

    /// How far A turns from `a` to `b` in a rotary Setup, radians.
    fn turn(&self, a: &AxisPos, b: &AxisPos) -> f64 {
        match (self.rotary, a.a, b.a) {
            (true, Some(x), Some(y)) => (y - x).to_radians().abs(),
            _ => 0.0,
        }
    }

    /// Spans `(t0, t1, bad, what)` of the straight move from `a` to `b`,
    /// covering 0 to 1 in order. A bad span starts and ends at clear
    /// positions (or at the ends of the move).
    fn spans(&self, a: &AxisPos, b: &AxisPos, steps: &Progress) -> Vec<Span> {
        let len = self.length(a, b);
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
        // With the tip on the axis a turn has no length, but the part turns.
        if len == 0.0 && self.turn(a, b) == 0.0 {
            let e = self.eval(a);
            push(0.0, 1.0, e.is_bad(), e);
            return out;
        }
        // The places checked so far, by the bits of `t`.
        let mut memo: BTreeMap<u64, Eval> = BTreeMap::new();
        let mut at = |t: f64| -> Eval {
            *memo.entry(t.to_bits()).or_insert_with(|| {
                steps.check();
                self.eval(&lerp(a, b, t))
            })
        };
        let mut leaves = Vec::new();
        self.leaves(a, b, (0.0, 1.0), len, &mut at, &mut leaves, 0);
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

    /// The pieces of `[t0, t1]` that are not known to be clear all the way,
    /// in order. Each is either no longer than [`World::step`] with a
    /// contact (`at`) at both ends, or so short that nothing is missed
    /// between its ends ([`World::fine`]).
    ///
    /// A piece is clear when the bound says so ([`World::clear`]) or, once
    /// it is short, when wider parts do ([`World::covered`]), which have all
    /// the way that the piece moves and turns as clearance. Any other piece
    /// is halved (#201). So the pieces are short only where the clearance
    /// is small.
    #[allow(clippy::too_many_arguments)]
    fn leaves(
        &self,
        a: &AxisPos,
        b: &AxisPos,
        (t0, t1): (f64, f64),
        len: f64,
        at: &mut dyn FnMut(f64) -> Eval,
        out: &mut Vec<(f64, f64)>,
        depth: u32,
    ) {
        let (p, q) = (lerp(a, b, t0), lerp(a, b, t1));
        if self.clear(&p, &q) {
            return;
        }
        if (t1 - t0) * len <= self.step || depth >= 40 {
            let part = self.exact();
            let fine = depth >= 40 || self.fine(&p, &q);
            if fine && part.is_none() {
                out.push((t0, t1));
                return;
            }
            if self.covered(&p, &q) {
                return;
            }
            if fine && (depth >= 40 || part.is_none_or(|x| self.finer(x, &p, &q))) {
                out.push((t0, t1));
                return;
            }
            if at(t0).is_bad() && at(t1).is_bad() {
                out.push((t0, t1));
                return;
            }
        }
        let m = 0.5 * (t0 + t1);
        self.leaves(a, b, (t0, m), len, at, out, depth + 1);
        self.leaves(a, b, (m, t1), len, at, out, depth + 1);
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

    /// What the bad span `s` of the straight move from `a` to `b` met, with
    /// the flute length that clears all of it when longer flutes keep every
    /// move.
    fn needed(&self, a: &AxisPos, b: &AxisPos, s: &Span) -> Eval {
        let mut e = s.what;
        let Some(stock) = &self.stock else {
            return e;
        };
        for (k, part) in self.parts.iter().enumerate() {
            let Some(cuts) = stock.cuts_for(part.kind) else {
                continue;
            };
            if e.stock & (1 << k) == 0 {
                continue;
            }
            let (p, q) = (lerp(a, b, s.t0), lerp(a, b, s.t1));
            // Straight down the lowest place needs the most.
            let level = (xy(&q) - xy(&p)).length();
            let n = if level == 0.0 && self.turn(&p, &q) == 0.0 {
                1.0
            } else {
                let down = (q.xyz.z() - p.xyz.z()).abs() / UNSEEN;
                (self.length(&p, &q) / self.step).max(down).ceil().max(1.0)
            };
            for i in 0..n as usize {
                let (p, q) = (lerp(&p, &q, i as f64 / n), lerp(&p, &q, (i + 1) as f64 / n));
                let ask = Ask {
                    a: &p,
                    b: &q,
                    top: stock.bound_near(&p, &q, part.radius),
                };
                let need = cuts.need(&ask, p.xyz.z().min(q.xyz.z()), stock.map);
                e.need[k] = e.need[k].max(need);
            }
        }
        e
    }

    /// Whether the part of `kind` is among those that `e` met.
    fn meets(&self, kind: PartKind, e: &Eval) -> bool {
        (self.parts.iter().enumerate()).any(|(k, p)| p.kind == kind && e.bad & (1 << k) != 0)
    }

    /// Checks one pass.
    fn pass(&self, p: &Pass, steps: &Progress) -> PassOut {
        let cutting = cutting(p.kind);
        // The world without the cuts, for a first look at the curves.
        let plain = self.exact().map(|_| World {
            parts: self.parts.clone(),
            model: None,
            stock: self.stock.map(|s| Stock { cuts: None, ..s }),
            ..*self
        });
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
                    close(&mut zone, &mut out.zones);
                    let e = self.eval(&bottom).without(&self.parts, PartKind::Flute);
                    if e.is_bad() {
                        out.changed = true;
                        out.items.push(Item::Gap);
                        // Each hole is a place of its own.
                        let mut z = Zone::at(bottom);
                        z.what.merge(&e);
                        z.length = (cycle.top_z - cycle.depth_z).abs();
                        out.zones.push(z);
                    } else {
                        out.items.push(Item::Seg(seg.clone()));
                    }
                }
                _ => {
                    let (Some(_), Some(_)) = (seg.start(), seg.end()) else {
                        out.items.push(Item::Seg(seg.clone()));
                        continue;
                    };
                    let straight = matches!(seg, Segment::Line { .. } | Segment::Rotary { .. });
                    let look = |w: &World, tol: f64| {
                        let pieces = if straight {
                            vec![seg.clone()]
                        } else {
                            linearize(seg, tol)
                        };
                        let spans: Vec<Vec<Span>> = pieces
                            .iter()
                            .map(|s| match (s.start(), s.end()) {
                                (Some(a), Some(b)) => w.spans(a, b, steps),
                                _ => Vec::new(),
                            })
                            .collect();
                        (pieces, spans)
                    };
                    let tol = seg
                        .motion()
                        .map_or(0.01, |m| f64::from(m.tol))
                        .clamp(1e-4, 0.1);
                    // The chords of a curve are too far from it to tell contact
                    // from entry: where the map alone does not clear them,
                    // closer ones are asked about.
                    let (pieces, spans) = match plain.as_ref().filter(|_| !straight) {
                        None => look(self, tol),
                        Some(w) => {
                            let first = look(w, tol);
                            let flute = |s: &Span| s.bad && w.meets(PartKind::Flute, &s.what);
                            if first.1.iter().flatten().any(flute) {
                                look(self, tol.min(contact::FINE))
                            } else {
                                first
                            }
                        }
                    };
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
                                z.what.merge(&self.needed(a, b, s));
                                z.length += (s.t1 - s.t0) * len;
                            } else if (s.t1 - s.t0) * len > 1e-6 || len == 0.0 {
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

/// How much of the cutting of `passes` the check left out, 0 to 1.
fn left_out(passes: &[Pass], checked: &[PassOut]) -> f64 {
    let length = |s: &Segment| match s {
        Segment::Cycle { cycle, .. } => (cycle.top_z - cycle.depth_z).abs(),
        _ if s.motion().is_some_and(|m| m.motion != Motion::Rapid) => s.length(),
        _ => 0.0,
    };
    let all: f64 = (passes.iter())
        .flat_map(|p| p.segments.iter().map(move |s| (p.kind, s)))
        .filter(|(k, s)| cutting(*k) || matches!(s, Segment::Cycle { .. }))
        .map(|(_, s)| length(s))
        .sum();
    let out: f64 = (checked.iter().flat_map(|c| &c.zones))
        .map(|z| z.length)
        .sum();
    if all > 0.0 { out / all } else { 0.0 }
}

/// The gaps the [`Builder`] links round, in its order: where the kept moves
/// stop and where they start again (as [`Builder::push`] finds them).
fn gaps(checked: &[PassOut]) -> Vec<(AxisPos, AxisPos)> {
    let mut out = Vec::new();
    let mut cur: Option<AxisPos> = None;
    let mut detached = false;
    for item in checked.iter().flat_map(|c| &c.items) {
        match item {
            Item::Gap => detached = true,
            Item::Seg(s) => {
                if let Some(start) = s.start() {
                    if let Some(c) = cur
                        && (detached || !c.same_bits(start))
                    {
                        out.push((c, *start));
                    }
                    detached = false;
                    cur = s.end().copied();
                }
            }
        }
    }
    out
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

/// Whether the move from `a` to `b` turns A by less than a half turn, so
/// that a controller that takes the shorter way round (a setting of Mach3,
/// UCCNC with a rollover: D18, rotary angles) turns through the same angles.
fn short_turn(a: &AxisPos, b: &AxisPos) -> bool {
    // Under 180° by more than a post rounds.
    (b.a.unwrap_or(0.0) - a.a.unwrap_or(0.0)).abs() <= 179.9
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

/// Builds the trimmed passes, linking round each gap at its bridge height.
struct Builder<'w> {
    passes: Vec<Pass>,
    segs: Vec<Segment>,
    kind: PassKind,
    comp: Option<CompSide>,
    cur: Option<AxisPos>,
    detached: bool,
    top: f64,
    /// The tool rapids down to here before it plunges, or to above the
    /// material at the place if that is lower, and never from above `top`.
    floor: f64,
    tol: f32,
    /// The bridge heights; `None` crosses every gap at the top.
    bridges: Option<Bridges<'w>>,
    /// The passes carved into the bridges' stock so far.
    carved: usize,
}

impl<'w> Builder<'w> {
    fn new(top: f64, floor: f64, bridges: Option<Bridges<'w>>) -> Builder<'w> {
        Builder {
            passes: Vec::new(),
            segs: Vec::new(),
            kind: PassKind::Link,
            comp: None,
            cur: None,
            detached: false,
            top,
            floor,
            tol: 0.01,
            bridges,
            carved: 0,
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

    /// Up to the bridge height (the top when nothing lower clears),
    /// across, rapid down to the entry height above `to` (the floor at the
    /// toolpath's start) and plunge to `to`, as one link pass.
    fn link(&mut self, to: AxisPos) {
        let high = |p: AxisPos, top: f64| AxisPos {
            xyz: Point3::new(p.xyz.x(), p.xyz.y(), top.max(p.xyz.z())),
            ..p
        };
        let (kind, comp) = (self.kind, self.comp);
        // With nothing before it, the toolpath starts above `to` at the top.
        let (h, entry) = match (self.cur, self.bridges.as_mut()) {
            (Some(c), Some(br)) if br.usable() => {
                br.carve(&self.passes[self.carved..]);
                self.carved = self.passes.len();
                let (h, entry) = br.next(&c, &to, self.floor);
                (h.min(self.top), entry)
            }
            // A rotary type has no floor of its own. Where the stock is not
            // known the tool plunges all the way.
            (None, Some(br))
                if br.usable() && br.stock.is_some() && self.floor == f64::INFINITY =>
            {
                (self.top, br.landing(&to, br.model_at(&to), self.floor))
            }
            _ => (self.top, self.floor.min(self.top)),
        };
        self.kind = PassKind::Link;
        self.comp = None;
        let over = high(to, h);
        if let Some(c) = self.cur {
            let up = high(c, h);
            self.line(c, up, Motion::Retract, FeedRef::Rapid);
            self.line(up, over, Motion::Rapid, FeedRef::Rapid);
        }
        let down = AxisPos {
            xyz: Point3::new(
                to.xyz.x(),
                to.xyz.y(),
                entry.max(to.xyz.z()).min(over.xyz.z()),
            ),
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

/// What to use so that a part of kind `kind` stays clear: `need` of its
/// lowest height above the tip.
fn longer(kind: PartKind, need: f64) -> String {
    // Up to 0.1 mm; a part within EPS of the model clears it.
    let need = libm::ceil((need - EPS) * 10.0) / 10.0;
    match kind {
        PartKind::Holder => format!("a stick-out (overall length) of at least {need:.1} mm"),
        PartKind::Flute | PartKind::Shank => format!("a flute length of at least {need:.1} mm"),
    }
}

/// The first message where `share` of the cutting was left out in `zones`:
/// the part that most of it is for, and what to do.
fn mostly(parts: &[Part], zones: &[Zone], share: f64) -> Option<Diagnostic> {
    let of = |k: usize| zones.iter().filter(move |z| z.what.bad & (1 << k) != 0);
    let (_, k) = (0..parts.len())
        .map(|k| (of(k).map(|z| z.length).sum::<f64>(), k))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
    let kind = parts[k].kind;
    let need = of(k).map(|z| z.what.need[k]).fold(0.0, f64::max);
    let stock: f64 = (of(k).filter(|z| z.what.stock & (1 << k) != 0))
        .map(|z| z.length)
        .sum();
    let stock = stock > 0.5 * of(k).map(|z| z.length).sum::<f64>();
    let verb = match kind {
        PartKind::Flute => "go into",
        _ => "touch",
    };
    let (what, first) = if stock {
        (
            "stock that is still there",
            "clear the stock there first with a roughing toolpath, or use",
        )
    } else {
        ("the model", "use")
    };
    Some(Diagnostic::warning(
        "cam.collision.mostly_left_out",
        format!(
            "{:.0} % of the cutting is left out, because the {} would {verb} {what}: {first} a tool with {}",
            100.0 * share,
            kind.words(),
            longer(kind, need)
        ),
    ))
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
            // Only touching is no reason for that part.
            let verb = match p.kind {
                PartKind::Flute => "go into",
                _ => "touch",
            };
            found.push(format!(
                "would {verb} {what} in {n} {}: {length:.1} mm of cutting moves were left out and linked round above the part, the first at {}",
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
        let why = if p.kind == PartKind::Holder || mine.is_empty() {
            ""
        } else {
            "material is left there because the flutes are too short: "
        };
        let fix = format!("{why}{}", longer(p.kind, need));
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

mod contact;
mod radii;
#[cfg(test)]
mod tests;
