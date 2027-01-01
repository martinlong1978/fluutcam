// SPDX-License-Identifier: MIT OR Apache-2.0

//! `optimised_load_2d` (D09 §2.3, D15b §2.2): clears closed regions in Z steps
//! with constant tool engagement, then runs a contour of the region at
//! each level. The search is in [`crate::optimised_load`].

use super::depths::{Level, Pocket, in_order};
use super::open_edges::{Centres, Cutter, centres, ribs};
use super::pocket_2d::{has_face, no_room, shape};
use super::rough3d::inside;
use crate::drive::areas;
use crate::gouge::{self, Own};
use crate::link::{Cut, LeadRoom, LinkCx, StockFloor, Turn, link_over};
use crate::moves::finish;
use crate::optimised_load::{self, Cleared, Params};
use crate::path2::Path2;
use crate::region::{Inside, Region2, Seg2};
use crate::spike::pocket::{swept_loop, swept_path};
use crate::stock::{rest_level, rest_material, union_all};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, tag};
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{CutDirection, Ramp, RampKind};
use fluut_path::ToolpathResult;

#[derive(Debug)]
pub struct OptimisedLoad2d;

/// One area of the tool-centre region at every level: the optional entry
/// circle (for a helix ramp), the passes and the final contour.
pub(crate) struct AreaPlan {
    pub entry: Option<(Path2, usize)>,
    pub passes: Vec<(Path2, usize)>,
    pub finish: Vec<(Path2, usize)>,
    /// The whole area, which the leads stay in: the regions above are what
    /// is cleared before each cut.
    pub whole: usize,
}

impl ToolpathType for OptimisedLoad2d {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::OptimisedLoad2d
    }

    fn role(&self) -> Role {
        Role::Rough
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let tp = input.toolpath;
        let s = shape(input, "region")?;
        let (pockets, tol) = (&s.pockets, s.tol);
        let mut diags = s.prep.warnings.clone();
        let p = &s.prep.params;
        let h = s.prep.heights;
        let Some(ad) = p.optimised_load_2d().cloned() else {
            return Err(CamError::Unavailable(
                "not an optimised_load_2d toolpath".into(),
            ));
        };
        let r = input.tool.radius();
        let d = input.tool.diameter;
        let stl = p.passes.stock_to_leave;
        let (grounds, told) = s.grounds(input, r + stl.max(0.0));
        diags.extend(told);
        // The tool-centre region of each step of each pocket.
        let cutter = Cutter::of(input.tool, ad.optimal_load, stl);
        let zone = |c: Region2| s.zone(c, r);
        let centres: Vec<Vec<Centres>> = (pockets.iter().zip(&grounds))
            .map(|(k, g)| centres(k, g, cutter, &zone, tol))
            .collect();
        for _ in 0..no_room(pockets, &centres, r, stl, tol) {
            diags.push(Diagnostic::warning(
                "cam.optimised_load_2d.region.unreachable",
                "a region is narrower than the tool and is left uncut",
            ));
        }
        let swept: Vec<Vec<Region2>> = (centres.iter())
            .map(|k| k.iter().map(|c| c.all.offset(r)).collect())
            .collect();
        let has = |id: &str| has_face(p, id);
        diags.extend(ribs(input, pockets, &grounds, &swept, &has, tol));
        let climb = ad.direction == CutDirection::Climb;
        let params = Params {
            min_radius: ad.min_cutting_radius,
            climb,
            sag: 0.25 * tol,
            ..Params::new(r, ad.optimal_load)
        };
        let box_stock = input
            .stock
            .map(|b| Region2::rect(b.min.x(), b.min.y(), b.max.x(), b.max.y()));
        let leave = p.passes.stock_to_leave_axial;
        let lays: Vec<Vec<Level>> = pockets
            .iter()
            .map(|k| k.levels(h.top, leave, ad.step_down))
            .collect();
        // With rest machining a level meets only the stock left between it
        // and the level above; outside that the region counts as cleared,
        // as in an open pocket (D15b §2.2). Levels that meet the same stock
        // share one path search. Past an open edge the tool also meets what
        // is not to be cleared: each level has what there is to clear, and
        // all that stands where the tool goes.
        let rest = (input.in_process).filter(|_| p.geometry.rest_previous);
        type Window = (Region2, Region2);
        let windows = |k: &Pocket, lay: &[Level], of: &[Centres]| -> Option<Vec<Window>> {
            let st = rest?;
            let tol = st.rest_tolerance(tol);
            let from: Vec<f64> = lay.iter().map(|l| rest_level(l.z, tol)).collect();
            Some(
                (st.windows(&from).iter().zip(lay))
                    .map(|(w, l)| match &of[l.step] {
                        Centres {
                            all,
                            open: Some(open),
                        } => (
                            rest_material(w, &open.goal, tol),
                            rest_material(w, &all.offset(r), tol),
                        ),
                        _ => {
                            let w = rest_material(w, &k.steps[l.step].1, tol);
                            (w.clone(), w)
                        }
                    })
                    .collect(),
            )
        };
        // What only the path search may cut.
        let wide = widest(&params, tol);
        let mut safe: Vec<Region2> = Vec::new();
        let mut standing = Standing::default();
        let mut fell_back = false;
        // Pocket, step, stock left and what a level above left standing, and
        // the plans they share, with what they leave.
        type Key = (usize, usize, Option<Window>, Option<Region2>);
        type Set = (Key, Vec<Vec<AreaPlan>>, Vec<Region2>);
        let mut sets: Vec<Set> = Vec::new();
        // Per pocket and level: the index into `sets`.
        let mut level_set: Vec<Vec<usize>> = vec![Vec::new(); pockets.len()];
        let windows: Vec<_> = (pockets.iter().zip(&lays).zip(&centres))
            .map(|((k, lay), of)| windows(k, lay, of))
            .collect();
        let all = lays.iter().enumerate();
        let all: Vec<(usize, usize, Level)> = all
            .flat_map(|(ki, lay)| lay.iter().enumerate().map(move |(li, l)| (ki, li, *l)))
            .collect();
        // Steps: the levels, the linking, then the check of the cuts.
        let steps = input.steps(all.len() as u64 + 1 + gouge::STEPS);
        for (ki, li, l) in all {
            steps.tick();
            let w = windows[ki].as_ref().map(|w| w[li].clone());
            // The same path as the level above leaves the same as there.
            let above = level_set[ki].last().map(|&i| &sets[i]);
            if let Some((k, _, left)) = above
                && (k.1, &k.2) == (l.step, &w)
            {
                left.iter().for_each(|r| standing.add(r, l.z));
                let same = level_set[ki][li - 1];
                level_set[ki].push(same);
                continue;
            }
            // Another path keeps off what is left there: it would go through
            // that and its own step at once (#202).
            let high = above.and_then(|(k, _, left)| {
                let parts = left.iter().map(|r| wider_than(r, wide));
                let all = union_all(parts.chain(k.3.clone()).collect());
                (!all.is_empty()).then_some(all)
            });
            let key = (ki, l.step, w, high);
            if let Some(i) = sets.iter().position(|(k, ..)| *k == key) {
                sets[i].2.iter().for_each(|r| standing.add(r, l.z));
                level_set[ki].push(i);
                continue;
            }
            let mut centre = centres[ki][l.step].all.clone();
            if let Some(high) = &key.3 {
                centre = centre.subtract(&high.offset(r));
            }
            let (stock, parts) = match &key.2 {
                None => (box_stock.clone(), areas(&centre)),
                Some((goal, stands)) => (
                    Some(stands.clone()),
                    areas(&centre.intersect(&goal.offset(r)))
                        .into_iter()
                        .filter(|a| a.area() > tol * tol)
                        .collect(),
                ),
            };
            let (mut plans, mut left) = (Vec::new(), Vec::new());
            let mut plan = |a: &Region2, stock: Option<&Region2>| {
                let ramp = &p.linking.ramp;
                plan_area(a, stock, &params, ramp, tol, &mut safe, input.monitor)
            };
            for a in parts {
                let first = plan(&a, stock.as_ref());
                fell_back |= first.fell_back;
                let (mut own, mut stands) = (vec![first.plan], first.left);
                if centres[ki][l.step].open.is_some() {
                    for more in beyond(&a, &mut stands, r, tol, &mut plan) {
                        fell_back |= more.fell_back;
                        own.push(more.plan);
                    }
                }
                standing.add(&stands, l.z);
                left.push(stands);
                plans.push(own);
            }
            // What is kept off here stands at this level too.
            if let Some(high) = &key.3 {
                standing.add(high, l.z);
            }
            sets.push((key, plans, left));
            level_set[ki].push(sets.len() - 1);
        }
        if fell_back {
            diags.push(Diagnostic::warning(
                "cam.linking.ramp_fallback",
                "the helix does not fit in a region; the tool plunges there",
            ));
        }
        diags.extend(standing.told("optimised_load_2d"));
        let turn = if climb { Turn::Left } else { Turn::Right };
        let mut cuts = Vec::new();
        let near = input.near();
        let mut prev_end: Option<Point2> = None;
        let mut emit = |[ki, li, ai]: [usize; 3], cuts: &mut Vec<Cut>| {
            let Level { z, from, .. } = lays[ki][li];
            for plan in &sets[level_set[ki][li]].1[ai] {
                if let Some((path, s)) = &plan.entry {
                    cuts.push(Cut {
                        area: Some(*s),
                        lead_room: LeadRoom::Cleared(plan.whole),
                        ..Cut::flat(path.clone(), z, turn, from)
                    });
                }
                // Passes start in cleared material: no ramp, except the first
                // one of an open pocket, which starts outside the stock.
                for (path, s) in &plan.passes {
                    cuts.push(Cut {
                        area: Some(*s),
                        lead_room: LeadRoom::Cleared(plan.whole),
                        ..Cut::flat(path.clone(), z, turn, z)
                    });
                }
                for (path, s) in &plan.finish {
                    let mut path = path.clone();
                    if path.closed
                        && let Some(q) = prev_end.or(cuts.last().map(|c| c.path.end()))
                    {
                        path = path.rotated(near(&path, q).0, 1e-9);
                    }
                    prev_end = Some(path.end());
                    cuts.push(Cut {
                        area: Some(*s),
                        lead_room: LeadRoom::Cleared(plan.whole),
                        ..Cut::flat(path, z, turn, z)
                    });
                }
                prev_end = None;
            }
        };
        let counts: Vec<Vec<usize>> = level_set
            .iter()
            .map(|k| k.iter().map(|&i| sets[i].1.len()).collect())
            .collect();
        for at in in_order(&lays, &counts, p.linking.order, rest.is_some()) {
            emit(at, &mut cuts);
        }
        let cx = LinkCx {
            heights: h,
            material_top: input.env.stock_top.max(h.top),
            linking: &p.linking,
            tool_diameter: d,
            tol,
            safe: &safe,
            curves: &[],
            model: None,
            offset_by: None,
            monitor: input.monitor,
        };
        let passes = link_over(&cuts, &cx, StockFloor::of(input), &mut diags);
        steps.tick();
        let passes = finish(
            passes,
            p.passes.output_arcs,
            p.passes.max_segment_length,
            tol,
        );
        let own = Own {
            into: -p.passes.stock_to_leave.min(p.passes.stock_to_leave_axial),
            ..Own::default()
        };
        gouge::warn(input, &passes, own, tol, &steps, &mut diags);
        let result = ToolpathResult::new(passes).map_err(CamError::Path)?;
        Ok(Generated {
            result,
            diagnostics: tag(diags, tp),
        })
    }
}

/// What [`plan_area`] gives for one area.
pub(crate) struct AreaOut {
    pub plan: AreaPlan,
    /// The material the plan sweeps.
    pub done: Region2,
    /// Material above the tolerance that the plan leaves within reach of the
    /// tool.
    pub left: Region2,
    /// A helix entry did not fit.
    pub fell_back: bool,
}

/// Plans one area `a` of the tool-centre region: entry, passes, final
/// contour and sliver moves. Material outside `stock` counts as cleared:
/// where the whole tool has room there, the first cut enters from there (an
/// open pocket). Safe regions for links are pushed to `safe`.
///
/// The final contour and the sliver moves keep off whatever stands that is
/// wider than the load; it is left and reported (#202).
pub(crate) fn plan_area(
    a: &Region2,
    stock: Option<&Region2>,
    params: &Params,
    ramp: &Ramp,
    tol: f64,
    safe: &mut Vec<Region2>,
    mon: Option<&dyn crate::Monitor>,
) -> AreaOut {
    let r = params.r;
    let climb = params.climb;
    let orient = |path: Path2| if climb { path } else { path.reversed() };
    let mut fell_back = false;
    safe.push(a.clone());
    let whole = safe.len() - 1;
    let reach = optimised_load::within_reach(a);
    // What the tool can sweep, and what of it stands.
    let sweep = a.offset(r);
    let material = stock.map_or_else(|| sweep.clone(), |s| sweep.intersect(s));
    let deep = deepest(a, params.step);
    let mut entry = None;
    // Open pocket: the first cut enters from outside the stock, without a
    // ramp (D15b §2.2).
    let k0 = match stock.and_then(|s| outside(&sweep, s, &reach, r, tol)) {
        Some(o) => o,
        None => {
            let rad = match ramp.kind {
                RampKind::Helix => ramp.radius,
                _ => 0.0,
            };
            // A helix of another radius would not be the one asked for.
            let fits = rad > tol && a.boundary_distance(deep) >= rad + tol;
            fell_back = ramp.kind == RampKind::Helix && !fits;
            if fits {
                let c = Region2::circle(deep.x(), deep.y(), rad);
                safe.push(Region2::circle(deep.x(), deep.y(), rad + 1e-6));
                entry = Some((orient(Path2::from_loop(&c.loops[0])), safe.len() - 1));
                let all = Region2::circle(deep.x(), deep.y(), rad + r);
                // A wide helix leaves a post in its middle.
                if rad > r + tol {
                    all.subtract(&Region2::circle(deep.x(), deep.y(), rad - r))
                } else {
                    all
                }
            } else {
                Region2::circle(deep.x(), deep.y(), r)
            }
        }
    };
    let Cleared {
        passes,
        cleared,
        uncut: rest,
        ..
    } = optimised_load::clear(&material, a, k0, deep, params, mon);
    // Where a link may stay down. Where it cannot be worked out, no link does.
    let within = |s: &Region2| s.try_intersect(&reach).unwrap_or_else(|_| Region2::empty());
    let mut ps = Vec::new();
    for pass in passes {
        // The shrunk cleared region can reach past the tool-centre region
        // (around an island); a stay-down link must not.
        safe.push(within(&pass.safe));
        let segs = pass
            .pts
            .windows(2)
            .map(|w| Seg2 {
                a: w[0],
                b: w[1],
                bulge: 0.0,
            })
            .collect();
        ps.push((Path2::open(segs), safe.len() - 1));
    }
    // What only the search may cut, and where the tool would meet it.
    let wide = wider_than(&rest, widest(params, tol));
    let barred = wide.offset(r);
    // Final contour at R + stock to leave, in `direction`.
    safe.push(within(&optimised_load::shrink(&cleared, r - 1e-6)));
    let fin_safe = safe.len() - 1;
    let finish: Vec<(Path2, usize)> = a
        .loops
        .iter()
        .flat_map(|l| clear_of(Path2::from_loop(l), &barred, 0.125 * r))
        .map(|path| (orient(path), fin_safe))
        .collect();
    let swept_finish = finish
        .iter()
        .map(|(path, _)| {
            if path.closed {
                swept_loop(&path.to_loop(), r)
            } else {
                swept_open(path, r, params.sag)
            }
        })
        .fold(Region2::empty(), |acc, s| acc.union(&s));
    // Slivers left between passes: one short move from cleared
    // material to the tool position nearest each (D15b §2.2: the
    // path keeps φ ≤ φ*; these cut less).
    let mut left = rest.subtract(&swept_finish);
    let mut done = cleared.clone();
    for l in left.loops.iter().filter(|l| l.area() > tol * tol) {
        let n = l.verts.len() as f64;
        let (sx, sy) = l
            .verts
            .iter()
            .fold((0.0, 0.0), |(x, y), v| (x + v.p.x(), y + v.p.y()));
        let target = nearest_in(a, Point2::new(sx / n, sy / n));
        let inner = optimised_load::shrink(&done, r - 1e-6);
        // A move that would cut across an island is not made; its sliver
        // counts as left.
        let Some(from) = optimised_load::entry_towards(&inner, target, &reach) else {
            continue;
        };
        if from.distance(target) <= tol {
            continue;
        }
        let swept = swept_path(&[from, target], r);
        if !wide.is_empty() && !swept.intersect(&wide).offset(-tol).is_empty() {
            continue;
        }
        done = done.union(&swept);
        ps.push((
            Path2::open(vec![Seg2 {
                a: from,
                b: target,
                bulge: 0.0,
            }]),
            fin_safe,
        ));
    }
    left = left.subtract(&done);
    // Only material the tool reaches by more than the tolerance counts:
    // the edge of the reach is where offsets of different regions meet. A
    // sliver as narrow as `rest_material` drops counts as cut.
    let left = wider_than(&left.intersect(&a.offset(r - 2.0 * tol)), 4.0 * tol);
    AreaOut {
        plan: AreaPlan {
            entry,
            passes: ps,
            finish,
            whole,
        },
        done: done.union(&swept_finish),
        left,
        fell_back,
    }
}

/// The part of `sweep` outside `stock` where the whole tool has room, with
/// its centre in `reach`; `None` when there is no such place, and the tool
/// has to go down into the material. Stock is known to twice `tol`: a strip
/// that narrow beside a wall is no way in (#202).
fn outside(sweep: &Region2, stock: &Region2, reach: &Region2, r: f64, tol: f64) -> Option<Region2> {
    let out = sweep.subtract(stock);
    let less = r - (2.0 * tol).min(0.25 * r);
    let free = optimised_load::shrink(&out, less).intersect(reach);
    (free.area() > 0.0).then(|| free.offset(r).intersect(&out))
}

/// The widest that material may be where a move that the search did not make
/// goes through it: the load, or what counts as cut already.
pub(crate) fn widest(params: &Params, tol: f64) -> f64 {
    params.load().max(4.0 * tol)
}

/// The parts of `r` that are wider than `w`.
pub(crate) fn wider_than(r: &Region2, w: f64) -> Region2 {
    let core = optimised_load::shrink(r, 0.5 * w);
    if core.is_empty() {
        core
    } else {
        core.offset(0.5 * w)
    }
}

/// The parts of the closed `path` outside `barred`, looked for every `step`.
pub(super) fn clear_of(path: Path2, barred: &Region2, step: f64) -> Vec<Path2> {
    let len = path.length();
    let n = (len / step).ceil().max(1.0) as usize;
    let at = |i: usize| len * i as f64 / n as f64;
    let is_free = |p: &Path2, s: f64| barred.contains(p.at(s).0) != Inside::In;
    let first = (0..n).find(|&i| !barred.is_empty() && !is_free(&path, at(i)));
    let Some(first) = first else {
        return vec![path];
    };
    // From a barred place round to it again.
    let path = path.rotated(at(first), 1e-9);
    let free = |s: f64| is_free(&path, s);
    // Between a free place and a barred one, the last that is free.
    let edge = |mut good: f64, mut bad: f64| {
        for _ in 0..20 {
            let m = 0.5 * (good + bad);
            if free(m) {
                good = m;
            } else {
                bad = m;
            }
        }
        good
    };
    let mut out = Vec::new();
    let mut start = None;
    for i in 1..=n {
        match (start, i < n && free(at(i))) {
            (None, true) => start = Some(edge(at(i), at(i - 1))),
            (Some(s), false) => {
                let e = edge(at(i - 1), at(i));
                if e - s > step {
                    out.push(path.sub(s, e, 1e-9));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Plans for what the plan of the area `a` left, `stands`. Past an open edge
/// two parts of a floor can hang together by a strip that is too narrow for
/// the load. The search does not get through it, so the part behind it has an
/// entry of its own. What is not worth a hole stays in `stands`.
fn beyond(
    a: &Region2,
    stands: &mut Region2,
    r: f64,
    tol: f64,
    plan: &mut dyn FnMut(&Region2, Option<&Region2>) -> AreaOut,
) -> Vec<AreaOut> {
    let worth = 2.0 * std::f64::consts::PI * r * r;
    let mut out = Vec::new();
    // Each round leaves less, and the parts behind one strip after the other
    // are found in turn.
    loop {
        let before = out.len();
        // Where the whole tool is in what stands it goes down into it. Then
        // from the side, where there is room.
        let into = a.intersect(&optimised_load::shrink(stands, r - 4.0 * tol));
        for centres in [into, a.intersect(&stands.offset(r))] {
            if out.len() > before || stands.area() <= worth {
                break;
            }
            for part in areas(&centres) {
                let here = stands.intersect(&part.offset(r));
                if part.area() <= tol * tol || here.area() <= worth {
                    continue;
                }
                let more = plan(&part, Some(stands));
                if here.subtract(&more.left).area() <= worth {
                    continue;
                }
                *stands = wider_than(&stands.subtract(&more.done), 4.0 * tol);
                out.push(more);
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// What the levels of a toolpath leave standing, for its message.
#[derive(Debug, Default)]
pub(crate) struct Standing {
    places: usize,
    /// The largest: its area, its size and a point in it.
    largest: Option<(f64, [f64; 2], [f64; 3])>,
}

impl Standing {
    pub fn add(&mut self, left: &Region2, z: f64) {
        for a in areas(left) {
            self.places += 1;
            let (lo, hi) = a.bbox();
            if self.largest.is_none_or(|l| l.0 < a.area())
                && let Some(q) = inside(&a)
            {
                let size = [hi.x() - lo.x(), hi.y() - lo.y()];
                self.largest = Some((a.area(), size, [q.x(), q.y(), z]));
            }
        }
    }

    /// The message of a toolpath of type `ty`, if anything stands.
    pub fn told(&self, ty: &str) -> Option<Diagnostic> {
        let (_, [w, h], [x, y, z]) = self.largest?;
        let places = match self.places {
            1 => "1 place".to_owned(),
            n => format!("{n} places, counted on every level"),
        };
        Some(Diagnostic::warning(
            &format!("cam.{ty}.incomplete"),
            format!(
                "material is left standing where the tool found no way to cut it at the load \
                 asked for: {places}; the largest is {w:.2} x {h:.2} mm, at ({x:.3}, {y:.3}, \
                 {z:.3})"
            ),
        ))
    }
}

/// The region the tool sweeps along an open path.
pub(super) fn swept_open(path: &Path2, r: f64, sag: f64) -> Region2 {
    let mut pts = vec![path.start()];
    for s in &path.segs {
        let n = match s.arc() {
            None => 1,
            Some(g) => {
                let step = 2.0 * (2.0 * sag * g.radius).sqrt();
                (s.length() / step).ceil().max(1.0) as usize
            }
        };
        pts.extend((1..=n).map(|i| s.point_at(i as f64 / n as f64)));
    }
    swept_path(&pts, r)
}

/// A point of `a` far from its boundary: the middle of the last non-empty
/// inward offset (S3 spike).
fn deepest(a: &Region2, step: f64) -> Point2 {
    let mut last = a.clone();
    loop {
        let next = last.offset(-step);
        if next.is_empty() {
            break;
        }
        last = next;
    }
    let Some(l) = last
        .loops
        .iter()
        .filter(|l| l.is_ccw())
        .max_by(|x, y| x.area().total_cmp(&y.area()))
    else {
        return a
            .loops
            .first()
            .map_or(Point2::new(0.0, 0.0), |l| l.verts[0].p);
    };
    let n = l.verts.len() as f64;
    let (sx, sy) = l
        .verts
        .iter()
        .fold((0.0, 0.0), |(x, y), v| (x + v.p.x(), y + v.p.y()));
    let c = Point2::new(sx / n, sy / n);
    if a.contains(c) == Inside::In {
        c
    } else {
        l.verts[0].p
    }
}

/// `q` if it is in `r`, else the nearest point of the boundary of `r`.
fn nearest_in(r: &Region2, q: Point2) -> Point2 {
    if r.contains(q) != Inside::Out {
        return q;
    }
    nearest_on(r, q).unwrap_or(q)
}

/// The point of the boundary of `r` nearest to `q`, or `q` when it is
/// inside; `None` for an empty region.
fn nearest_on(r: &Region2, q: Point2) -> Option<Point2> {
    if r.is_empty() {
        return None;
    }
    if r.contains(q) == Inside::In {
        return Some(q);
    }
    r.segs()
        .map(|s| s.point_at(crate::path2::seg_closest(&s, q)))
        .min_by(|a, b| a.distance(q).total_cmp(&b.distance(q)))
}
