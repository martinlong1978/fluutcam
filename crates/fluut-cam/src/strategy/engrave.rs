// SPDX-License-Identifier: MIT OR Apache-2.0

//! `engrave` (D09 §2.6, D15b §2.4, D19 §4.5): V-carving along the exact
//! medial axis of closed shapes. On a branch with clearance radius ρ the tip
//! is at depth (ρ − Rt) / tan α, so the cone touches both walls. Where that
//! would pass `max_depth` the area has a flat floor: the tool runs round it
//! at `max_depth`, and clears what no tool before it did. Lines are followed
//! at one depth. What the curves mean is in [`super::vcarve`].

use super::inlay::Step;
use super::vcarve::{
    Carving, Walls, carving, flat_left, floor_left, floor_passes, start_not_cleared,
};
use crate::gouge::{self, Own};
use crate::layout::levels;
use crate::link::{Cut, LinkCx, StockFloor, Turn, link_over};
use crate::moves::finish;
use crate::path2::Path2;
use crate::region::medial::{Edge, MedialAxis, medial_axis_monitored, overcut};
use crate::region::{Loop2, Region2, Seg2};
use crate::toolpath::{CamError, Generated, Near, Role, StrategyInput, ToolpathType, tag};
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::LeadKind;
use fluut_path::ToolpathResult;

#[derive(Debug)]
pub struct Engrave;

impl Engrave {
    /// The flat areas of the shapes, where the tip of the V tool can go on
    /// them (D15b §2.4): the shapes shrunk by Rt + `max_depth` · tan α.
    pub fn flat_areas(input: &StrategyInput) -> Result<Region2, CamError> {
        let c = carving(input)?;
        let w = walls(input)?;
        Ok(Region2 {
            loops: (c.shapes.iter())
                .flat_map(|(_, r)| w.floor(r).loops)
                .collect(),
        })
    }
}

/// The walls and the floor of the shapes, after validation.
fn walls(input: &StrategyInput) -> Result<Walls, CamError> {
    Walls::of_input(input).ok_or_else(|| CamError::Unavailable("engrave needs a V tool".into()))
}

impl ToolpathType for Engrave {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Engrave
    }

    fn role(&self) -> Role {
        Role::Finish
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let tp = input.toolpath;
        let s = carving(input)?;
        let w = walls(input)?;
        if tp.tool_list().is_some() {
            // The session divides these before it calculates anything.
            return Err(CamError::Unavailable(
                "engrave with tools for its flat areas".into(),
            ));
        }
        let Some(e) = s.prep.params.engrave().cloned() else {
            return Err(CamError::Unavailable("not an engrave toolpath".into()));
        };
        // The ridge pass of an inlay cuts what is too high along the middle
        // of the shape: right to the end of each corner, and past the edge.
        let ridge = (input.inlay).filter(|i| i.step == Step::Ridge);
        let mut diags = s.prep.warnings.clone();
        diags.extend(start_not_cleared(input, &s, &w, e.line_depth));
        if let (Some(i), Some(a)) = (&input.inlay, &s.artwork) {
            let top = s.shapes.first().map_or(0.0, |x| x.0);
            let all = super::inlay::messages(i, a, top, s.tol);
            if all.iter().any(Diagnostic::is_error) {
                return Err(CamError::Invalid(tag(all, tp)));
            }
            diags.extend(all);
        }
        let fail = |m: String| {
            CamError::Invalid(tag(
                vec![Diagnostic::error("cam.engrave.medial_axis", m)],
                tp,
            ))
        };
        // Where the tip may go on the floor, for links that stay down.
        let mut safe: Vec<Region2> = Vec::new();
        let mut floors: Vec<(f64, Region2)> = Vec::new();
        // What to cut from each top height, and the levels.
        let mut plans: Vec<(f64, Vec<Item>, Vec<f64>)> = Vec::new();
        for (top, region) in &s.shapes {
            let axis =
                medial_axis_monitored(region, input.monitor).map_err(|e| fail(e.to_string()))?;
            input.check();
            let ends = match (ridge, e.corner_sharpening) {
                (Some(_), _) => Ends::Whole,
                (None, true) => Ends::Trimmed,
                (None, false) => Ends::Blunt,
            };
            let mut paths = paths_of(&carve_runs(&axis, &w, ends, s.tol));
            for p in &mut paths {
                split_at_tip(p, w.tip);
            }
            input.check();
            if ridge.is_none()
                && let Some(m) = too_deep(region, &paths, s.tol + 2.0 * axis.detail)
            {
                return Err(fail(m));
            }
            input.check();
            if let Some(i) = ridge {
                let cut = |pts: Vec<_>| Item::open(&pts, |rho| i.fit.ridge(rho));
                let items = paths.into_iter().map(cut).collect();
                plans.push((*top, order(items, input.near()), Vec::new()));
                continue;
            }
            let floor = w.floor(region);
            let mut first: Vec<Item> = Vec::new();
            let bottom = top - w.limit;
            let todo = if floor.is_empty() {
                Region2::empty()
            } else {
                let foot = region.offset(-w.foot());
                floor_left(input, &floor, &foot, (*top, bottom), s.tol)
            };
            if e.clear_flat {
                let on = floor_passes(input, &floor, &todo, e.stepover, s.tol)
                    .map_err(|d| CamError::Invalid(tag(vec![d], tp)))?;
                for (a, rings) in on.areas {
                    safe.push(a);
                    let area = Some(safe.len() - 1);
                    first.extend(rings.into_iter().map(|path| Item::Ring {
                        path,
                        depth: w.limit,
                        area,
                    }));
                }
            }
            let mut items: Vec<Item> = paths
                .into_iter()
                .map(|pts| Item::open(&pts, |rho| w.depth(rho)))
                .collect();
            // Along the border of a plug there is no wall to cut.
            let wall = |l: &&Loop2| match (&input.inlay, &s.artwork) {
                (Some(i), Some(a)) if i.cleared => !i.is_border(a, l.verts[0].p),
                _ => true,
            };
            items.extend(floor.loops.iter().filter(wall).map(|l| Item::Ring {
                path: Path2::from_loop(l),
                depth: w.limit,
                area: None,
            }));
            floors.push((bottom, todo));
            first.extend(order(items, input.near()));
            plans.push((*top, first, Vec::new()));
        }
        for (top, items) in line_items(&s, e.line_depth) {
            let items = order(items, input.near());
            match plans.iter_mut().find(|p| p.0 == top) {
                Some(p) => p.1.extend(items),
                None => plans.push((top, items, Vec::new())),
            }
        }
        for (top, items, zs) in &mut plans {
            let deepest = items.iter().map(Item::deepest).fold(0.0, f64::max);
            // Levels stop at the deepest point of the path: deeper levels
            // would repeat the last one.
            *zs = levels(*top, *top - deepest, e.step_down, None);
        }
        if !e.clear_flat {
            diags.extend(flat_left(&floors, w.limit));
        }
        let lowest = (plans.iter())
            .filter_map(|p| p.2.last())
            .fold(f64::INFINITY, |a, z| a.min(*z));
        if lowest < input.env.stock_bottom - 1e-9 && !input.on_sheet() {
            diags.push(Diagnostic::warning(
                "cam.engrave.below_stock",
                "the path goes below the stock bottom",
            ));
        }
        let top = plans.iter().map(|p| p.0).fold(s.prep.heights.top, f64::max);
        let mut cuts = Vec::new();
        // Steps: the levels, the linking, then the check of the cuts.
        let steps =
            input.steps(plans.iter().map(|p| p.2.len()).sum::<usize>() as u64 + 1 + gouge::STEPS);
        for (top, items, zs) in &plans {
            let mut from = *top;
            for &z in zs {
                steps.tick();
                // Not again what is at its full depth.
                for it in items.iter().filter(|it| top - it.deepest() < from - 1e-9) {
                    cuts.push(it.cut(*top, z));
                }
                from = z;
            }
        }
        let mut linking = s.prep.params.linking.clone();
        linking.lead_in.kind = LeadKind::None;
        linking.lead_out.kind = LeadKind::None;
        let cx = LinkCx {
            heights: s.prep.heights,
            material_top: input.env.stock_top.max(top),
            linking: &linking,
            tool_diameter: input.tool.diameter,
            tol: s.tol,
            safe: &safe,
            curves: &[],
            model: None,
            offset_by: None,
            monitor: input.monitor,
        };
        let passes = link_over(&cuts, &cx, StockFloor::of(input), &mut diags);
        steps.tick();
        let p = &s.prep.params.passes;
        let passes = finish(passes, p.output_arcs, p.max_segment_length, s.tol);
        let own = Own {
            below: Some(top),
            ..Own::default()
        };
        gouge::warn(input, &passes, own, s.tol, &steps, &mut diags);
        let result = ToolpathResult::new(passes).map_err(CamError::Path)?;
        Ok(Generated {
            result,
            diagnostics: tag(diags, tp),
        })
    }
}

/// The lines by the height of their surface, each at the depth `deep`.
fn line_items(c: &Carving, deep: Option<f64>) -> Vec<(f64, Vec<Item>)> {
    let mut out: Vec<(f64, Vec<Item>)> = Vec::new();
    let Some(deep) = deep else {
        return out;
    };
    for (top, line) in &c.lines {
        let path = line.path.clone();
        let item = if path.closed {
            Item::Ring {
                path,
                depth: deep,
                area: None,
            }
        } else {
            let depth = vec![deep; path.segs.len() + 1];
            Item::Open { path, depth }
        };
        match out.iter_mut().find(|p| p.0 == *top) {
            Some(p) => p.1.push(item),
            None => out.push((*top, vec![item])),
        }
    }
    out
}

/// The message for paths that would cut into the walls, further than
/// `allow`. The depth follows from the clearance, so a clearance that came
/// out too large cuts too deep: better no path than that one. This is a
/// second line of defence and not expected to find anything.
fn too_deep(region: &Region2, paths: &[Vec<(Point2, f64)>], allow: f64) -> Option<String> {
    let (p, over) = overcut(region, paths, allow)?;
    Some(format!(
        "no path was made: near X{:.3} Y{:.3} it would cut {over:.3} past the edge of the shape; \
         check there for curves that cross or lie on each other",
        p.x(),
        p.y()
    ))
}

/// How a run of the axis ends.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum End {
    /// A node where the run meets others.
    Node(usize),
    /// A convex corner of the boundary (clearance 0), possibly cut back.
    Corner,
    /// The edge of a flat area.
    Flat,
    /// Any other end: an arc centre, or where loops touch.
    Free,
}

/// How far the tool goes into the corners.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Ends {
    /// As far as it cuts something.
    Trimmed,
    /// Not into the corners round a flat area.
    Blunt,
    /// To the very end.
    Whole,
}

/// A piece of the axis to cut: points with their clearance radius.
#[derive(Clone, Debug)]
struct Run {
    pts: Vec<(Point2, f64)>,
    ends: [End; 2],
}

/// A sample of the axis: point, radius, and where it came from.
#[derive(Clone, Copy, Debug)]
struct Sample {
    p: Point2,
    rho: f64,
    edge: usize,
    u: f64,
}

/// The parts of the axis the V tool follows: chains between branch nodes,
/// sampled, with insignificant corner ends pruned, flat areas cut out and
/// the ends shallower than the tip trimmed.
fn carve_runs(axis: &MedialAxis, w: &Walls, how: Ends, tol: f64) -> Vec<Run> {
    let rmax = w.on_floor();
    let z_scale = 1.0 / w.tan;
    let mut out = Vec::new();
    for (chain, ends) in chains(axis) {
        let mut pts: Vec<Sample> = Vec::new();
        for &(e, fwd) in &chain {
            let edge = &axis.edges[e];
            let mut us = axis.sample(edge, 0.25 * tol, z_scale);
            if !fwd {
                us.reverse();
            }
            for u in us {
                let (p, rho) = axis.eval(edge, u);
                if pts.last().is_some_and(|q| q.p == p) {
                    continue;
                }
                pts.push(Sample { p, rho, edge: e, u });
            }
        }
        if pts.len() < 2 {
            continue;
        }
        let corner = |end: End| end == End::Corner && how != Ends::Whole;
        // Prune corner ends whose cut alone removes less than the
        // tolerance.
        let gap_ok = |q: &Sample| -> bool {
            let edge = &axis.edges[q.edge];
            let (fl, fr) = axis.feet(edge, q.u);
            let (a, b) = (fl - q.p, fr - q.p);
            let (la, lb) = (a.length(), b.length());
            if la == 0.0 || lb == 0.0 {
                return true;
            }
            let c = (a.dot(b) / (la * lb)).clamp(-1.0, 1.0);
            // cos(φ/2) from cos φ.
            let half = (0.5 * (1.0 + c)).sqrt();
            if half <= 0.0 {
                return false;
            }
            let gap = q.rho * (1.0 / half - 1.0);
            gap * z_scale.max(1.0) <= tol
        };
        let mut lo = 0;
        let mut hi = pts.len();
        if corner(ends[0]) {
            while lo < hi && gap_ok(&pts[lo]) {
                lo += 1;
            }
            lo = lo.saturating_sub(1);
        }
        if corner(ends[1]) {
            while hi > lo && gap_ok(&pts[hi - 1]) {
                hi -= 1;
            }
            hi = (hi + 1).min(pts.len());
        }
        if hi < lo + 2 {
            continue;
        }
        let mut pts: Vec<(Point2, f64)> = pts[lo..hi].iter().map(|q| (q.p, q.rho)).collect();
        // Where a shape is as wide as the V at max depth there is no flat
        // area, even when the numbers of the drawing make it a hair wider:
        // the floor there is too thin to be one, and nothing else cuts it.
        for q in &mut pts {
            if q.1 <= rmax + tol {
                q.1 = q.1.min(rmax);
            }
        }
        for mut run in split_flat(&pts, ends, rmax) {
            if how == Ends::Blunt
                && run.ends.contains(&End::Flat)
                && run.ends.contains(&End::Corner)
            {
                continue;
            }
            if how != Ends::Whole {
                trim_tip(&mut run, w.tip);
            }
            if run.pts.len() >= 2 {
                out.push(run);
            }
        }
    }
    out
}

/// Edges in walking order, each with `true` when walked from `a` to `b`.
type Chain = Vec<(usize, bool)>;

/// Chains of oriented edges between nodes that are not of degree 2, and
/// closed chains through degree-2 nodes only. Each comes with its end
/// kinds.
fn chains(axis: &MedialAxis) -> Vec<(Chain, [End; 2])> {
    let n = axis.nodes.len();
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, e) in axis.edges.iter().enumerate() {
        at[e.a].push(i);
        at[e.b].push(i);
    }
    let end_of = |v: usize| -> End {
        if at[v].len() != 1 {
            End::Node(v)
        } else if axis.nodes[v].radius <= 10.0 * axis.tol {
            End::Corner
        } else {
            End::Free
        }
    };
    let other = |e: &Edge, v: usize| if e.a == v { e.b } else { e.a };
    let mut used = vec![false; axis.edges.len()];
    let mut out = Vec::new();
    let walk = |start: usize, first: usize, used: &mut Vec<bool>| {
        let mut chain = Vec::new();
        let (mut v, mut e) = (start, first);
        loop {
            used[e] = true;
            let edge = &axis.edges[e];
            chain.push((e, edge.a == v));
            v = other(edge, v);
            if at[v].len() != 2 || v == start {
                break;
            }
            match at[v].iter().copied().find(|&x| !used[x]) {
                Some(x) => e = x,
                None => break,
            }
        }
        (chain, v)
    };
    for (v, inc) in at.iter().enumerate() {
        if inc.len() == 2 {
            continue;
        }
        for &e in inc {
            if used[e] {
                continue;
            }
            let (chain, w) = walk(v, e, &mut used);
            out.push((chain, [end_of(v), end_of(w)]));
        }
    }
    // Cycles through degree-2 nodes only (an annulus).
    for e in 0..axis.edges.len() {
        if !used[e] {
            let v = axis.edges[e].a;
            let (chain, _) = walk(v, e, &mut used);
            out.push((chain, [End::Node(v), End::Node(v)]));
        }
    }
    out
}

/// The parts of `pts` with radius below `rmax`, split where the radius
/// crosses it (linearly between samples).
fn split_flat(pts: &[(Point2, f64)], ends: [End; 2], rmax: f64) -> Vec<Run> {
    let inside = |r: f64| r <= rmax;
    let cross = |a: (Point2, f64), b: (Point2, f64)| -> (Point2, f64) {
        let f = ((rmax - a.1) / (b.1 - a.1)).clamp(0.0, 1.0);
        (a.0 + (b.0 - a.0) * f, rmax)
    };
    let mut out = Vec::new();
    let mut cur: Vec<(Point2, f64)> = Vec::new();
    let mut start_end = ends[0];
    for (i, &q) in pts.iter().enumerate() {
        if inside(q.1) {
            if cur.is_empty() && i > 0 {
                cur.push(cross(pts[i - 1], q));
                start_end = End::Flat;
            }
            cur.push(q);
        } else if !cur.is_empty() {
            cur.push(cross(pts[i - 1], q));
            out.push(Run {
                pts: std::mem::take(&mut cur),
                ends: [start_end, End::Flat],
            });
        }
    }
    if !cur.is_empty() {
        out.push(Run {
            pts: cur,
            ends: [start_end, ends[1]],
        });
    }
    out
}

/// Drops the parts of corner ends where the radius is below the tip
/// radius: the depth there is 0.
fn trim_tip(run: &mut Run, rt: f64) {
    if rt <= 0.0 {
        return;
    }
    let cut = |pts: &mut Vec<(Point2, f64)>| {
        let k = pts.iter().position(|q| q.1 > rt);
        match k {
            None => pts.clear(),
            Some(0) => {}
            Some(k) => {
                let (a, b) = (pts[k - 1], pts[k]);
                let f = ((rt - a.1) / (b.1 - a.1)).clamp(0.0, 1.0);
                pts.drain(..k);
                pts.insert(0, (a.0 + (b.0 - a.0) * f, rt));
            }
        }
    };
    if run.ends[0] == End::Corner {
        cut(&mut run.pts);
    }
    if run.ends[1] == End::Corner {
        run.pts.reverse();
        cut(&mut run.pts);
        run.pts.reverse();
    }
}

/// Adds the points where the clearance passes the tip radius, as at a neck
/// too narrow for the tip. The depth is 0 on one side of them and follows
/// the clearance on the other: straight from sample to sample it would be
/// too deep in between.
fn split_at_tip(pts: &mut Vec<(Point2, f64)>, rt: f64) {
    let mut out: Vec<(Point2, f64)> = Vec::with_capacity(pts.len());
    for &q in pts.iter() {
        if let Some(&p) = out.last()
            && (p.1 - rt) * (q.1 - rt) < 0.0
        {
            let m = p.0 + (q.0 - p.0) * ((rt - p.1) / (q.1 - p.1));
            if m != p.0 && m != q.0 {
                out.push((m, rt));
            }
        }
        out.push(q);
    }
    *pts = out;
}

/// Runs joined end to end at the nodes they share, into as few paths as a
/// greedy walk gives.
fn paths_of(runs: &[Run]) -> Vec<Vec<(Point2, f64)>> {
    let mut at: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (i, r) in runs.iter().enumerate() {
        for e in r.ends {
            if let End::Node(v) = e {
                at.entry(v).or_default().push(i);
            }
        }
    }
    let mut used = vec![false; runs.len()];
    let mut out = Vec::new();
    let mut here: Option<Point2> = None;
    let open_end = |i: usize, k: usize, used: &[bool]| -> bool {
        // An end where no other unused run continues.
        match runs[i].ends[k] {
            End::Node(v) => at[&v].iter().filter(|&&j| !used[j]).count() == 1,
            _ => true,
        }
    };
    while used.iter().any(|u| !u) {
        // Start at a dead end nearest the last position, else at any end.
        let mut best: Option<(bool, f64, usize, usize)> = None;
        for i in (0..runs.len()).filter(|&i| !used[i]) {
            for k in 0..2 {
                let p = if k == 0 {
                    runs[i].pts[0].0
                } else {
                    runs[i].pts[runs[i].pts.len() - 1].0
                };
                let d = here.map_or(0.0, |h| h.distance(p));
                let dead = open_end(i, k, &used);
                let key = (!dead, d, i, k);
                if best.is_none_or(|b| {
                    (key.0, key.1)
                        .partial_cmp(&(b.0, b.1))
                        .is_some_and(|o| o.is_lt())
                }) {
                    best = Some(key);
                }
            }
        }
        let Some((_, _, mut i, mut k)) = best else {
            break;
        };
        let mut path: Vec<(Point2, f64)> = Vec::new();
        loop {
            used[i] = true;
            let mut pts = runs[i].pts.clone();
            if k == 1 {
                pts.reverse();
            }
            let far = runs[i].ends[1 - k];
            if path.is_empty() {
                path = pts;
            } else {
                path.extend(pts.into_iter().skip(1));
            }
            let End::Node(v) = far else {
                break;
            };
            let Some(&j) = at[&v].iter().find(|&&j| !used[j]) else {
                break;
            };
            k = if runs[j].ends[0] == End::Node(v) {
                0
            } else {
                1
            };
            i = j;
        }
        here = path.last().map(|q| q.0);
        out.push(path);
    }
    out
}

/// A path to cut at every level: open with a depth at each point, along the
/// axis or a line, or a closed ring at one depth.
#[derive(Clone, Debug)]
enum Item {
    Open {
        path: Path2,
        depth: Vec<f64>,
    },
    Ring {
        path: Path2,
        depth: f64,
        /// The part of the floor that it clears, where links stay down.
        area: Option<usize>,
    },
}

impl Item {
    fn open(pts: &[(Point2, f64)], depth: impl Fn(f64) -> f64) -> Item {
        let segs = pts
            .windows(2)
            .map(|w| Seg2 {
                a: w[0].0,
                b: w[1].0,
                bulge: 0.0,
            })
            .collect();
        Item::Open {
            path: Path2::open(segs),
            depth: pts.iter().map(|q| depth(q.1)).collect(),
        }
    }

    /// The largest depth.
    fn deepest(&self) -> f64 {
        match self {
            Item::Open { depth, .. } => depth.iter().copied().fold(0.0, f64::max),
            Item::Ring { depth, .. } => *depth,
        }
    }

    fn reversed(self) -> Item {
        match self {
            Item::Open { path, mut depth } => {
                depth.reverse();
                Item::Open {
                    path: path.reversed(),
                    depth,
                }
            }
            r => r,
        }
    }

    /// The cut at level `z`: depths clipped to it.
    fn cut(&self, top: f64, z: f64) -> Cut {
        match self {
            Item::Ring { path, depth, area } => Cut {
                area: *area,
                ..Cut::flat(path.clone(), (top - depth).max(z), Turn::Left, top)
            },
            Item::Open { path, depth } => {
                let mut acc = 0.0;
                let mut profile = Vec::with_capacity(depth.len());
                profile.push((0.0, (top - depth[0]).max(z)));
                for (s, d) in path.segs.iter().zip(&depth[1..]) {
                    acc += s.length();
                    profile.push((acc, (top - d).max(z)));
                }
                let mut c = Cut::flat(path.clone(), z, Turn::Left, top);
                c.profile = profile;
                c
            }
        }
    }
}

/// Items in a nearest-next order: open paths may be reversed, rings start
/// at their point nearest the last end.
fn order(items: Vec<Item>, near: Near) -> Vec<Item> {
    let mut left: Vec<Option<Item>> = items.into_iter().map(Some).collect();
    let mut out = Vec::new();
    let mut here: Option<Point2> = None;
    while left.iter().any(Option::is_some) {
        let mut best: Option<(f64, usize, bool)> = None;
        for (i, it) in left.iter().enumerate() {
            let Some(it) = it else {
                continue;
            };
            let cands: Vec<(f64, bool)> = match (it, here) {
                (_, None) => vec![(0.0, false)],
                (Item::Open { path, .. }, Some(h)) => vec![
                    (h.distance(path.start()), false),
                    (h.distance(path.end()), true),
                ],
                (Item::Ring { path, .. }, Some(h)) => {
                    vec![(path.at(near(path, h).0).0.distance(h), false)]
                }
            };
            for (d, rev) in cands {
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, i, rev));
                }
            }
        }
        let Some((_, i, rev)) = best else {
            break;
        };
        let Some(mut it) = left[i].take() else {
            break;
        };
        if rev {
            it = it.reversed();
        }
        if let (Item::Ring { path, .. }, Some(h)) = (&mut it, here) {
            *path = path.rotated(near(path, h).0, 1e-9);
        }
        here = Some(match &it {
            Item::Open { path, .. } | Item::Ring { path, .. } => path.end(),
        });
        out.push(it);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn necks_narrower_than_the_tip_get_points() {
        let at = |x: f64| Point2::new(x, 0.0);
        let mut p = vec![(at(0.0), 2.0), (at(10.0), 0.0), (at(20.0), 2.0)];
        split_at_tip(&mut p, 0.5);
        assert_eq!(p.len(), 5);
        assert_eq!((p[1], p[3]), ((at(7.5), 0.5), (at(12.5), 0.5)));
        let q = p.clone();
        split_at_tip(&mut p, 0.5);
        assert_eq!(p, q);
    }

    #[test]
    fn a_wrong_clearance_gives_a_message() {
        let r = Region2::rect(0.0, 0.0, 20.0, 4.0);
        let path = |rho: f64| {
            vec![vec![
                (Point2::new(2.0, 2.0), 2.0),
                (Point2::new(9.0, 2.0), rho),
            ]]
        };
        assert_eq!(too_deep(&r, &path(2.0), 0.01), None);
        assert_eq!(too_deep(&r, &path(2.009), 0.01), None);
        let m = too_deep(&r, &path(2.5), 0.01).unwrap();
        assert!(m.contains("X9.000 Y2.000 it would cut 0.500 past"), "{m}");
    }
}
