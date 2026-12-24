// SPDX-License-Identifier: MIT OR Apache-2.0

//! `optimised_load_2d` (D09 §2.3, D15b §2.2): clears closed regions in Z steps
//! with constant tool engagement, then runs a contour of the region at
//! each level. The search is in [`crate::optimised_load`].

use super::boundary::{apply_boundary, boundary_region};
use super::contour::places;
use super::contour_2d::selection_z;
use super::depths::{Level, Pocket, in_order, pockets};
use crate::chain::{chain_pieces, crossing};
use crate::drive::{areas, curve_pieces, floor_regions};
use crate::gouge::{self, Own};
use crate::link::{Cut, LeadRoom, LinkCx, StockFloor, Turn, link_over};
use crate::moves::finish;
use crate::optimised_load::{self, Cleared, Params};
use crate::path2::Path2;
use crate::region::{Inside, Region2, Seg2};
use crate::spike::pocket::{swept_loop, swept_path};
use crate::stock::{rest_level, rest_material};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, prepare, tag};
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{CutDirection, Ramp, RampKind, resolve};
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
        let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
        let r0 = resolve(&tp.params, input.tool, input.material);
        let tol = r0.passes.machining_tolerance.max(1e-4);
        let g = input.geometry;
        let join = g.tol_model().max(1e-5);
        let chains = chain_pieces(
            curve_pieces(
                g,
                &r0.geometry.drive_curves,
                tol / 4.0,
                "geometry.drive_curves",
            )
            .map_err(|d| fail(vec![d]))?,
            join,
        );
        let floors = floor_regions(
            g,
            &r0.geometry.drive_faces,
            &r0.geometry.excluded_faces,
            tol / 4.0,
        )
        .map_err(|d| fail(vec![d]))?;
        let mut sel = selection_z(&chains);
        for (_, z) in &floors {
            sel = Some(match sel {
                None => (z.lo, z.hi),
                Some((lo, hi)) => (lo.min(z.lo), hi.max(z.hi)),
            });
        }
        let prep = prepare(input, sel).map_err(|e| match e {
            CamError::Invalid(d) => fail(d),
            e => e,
        })?;
        let mut diags = prep.warnings;
        let p = &prep.params;
        let h = prep.heights;
        let Some(ad) = p.optimised_load_2d().cloned() else {
            return Err(CamError::Unavailable(
                "not an optimised_load_2d toolpath".into(),
            ));
        };
        let mut errors = Vec::new();
        errors.extend(crossing(&chains, 0.5 * tol));
        for ch in &chains {
            if !ch.path.closed {
                errors.push(Diagnostic::error(
                    "cam.pocket_2d.region.open",
                    format!(
                        "a drive chain is not closed and cannot bound a region: it stops at {}",
                        places(&[ch.stop()])
                    ),
                ));
            } else if ch.self_intersects() {
                errors.push(Diagnostic::error(
                    "cam.geometry.chain_self_intersects",
                    "a drive chain intersects itself",
                ));
            }
        }
        let boundary = match boundary_region(input, p, tol) {
            Ok(b) => b,
            Err(d) => {
                errors.extend(d);
                None
            }
        };
        if !errors.is_empty() {
            diags.extend(errors);
            return Err(fail(diags));
        }
        let pockets = pockets(input, p, h.top, &chains, floors, tol).map_err(|d| {
            diags.push(d);
            fail(std::mem::take(&mut diags))
        })?;
        let r = input.tool.radius();
        let d = input.tool.diameter;
        let stl = p.passes.stock_to_leave;
        // The tool-centre region of each step of each pocket.
        let centre_of = |clear: &Region2| {
            let centre = clear.offset(-(r + stl));
            match (&boundary, &p.geometry.boundary) {
                (Some(b), Some(bp)) => apply_boundary(&centre, b, bp, r),
                _ => centre,
            }
        };
        let steps_of = |k: &Pocket| k.steps.iter().map(|(_, c)| centre_of(c)).collect();
        let centres: Vec<Vec<Region2>> = pockets.iter().map(steps_of).collect();
        for a in pockets
            .iter()
            .flat_map(|k| &k.steps)
            .flat_map(|s| areas(&s.1))
        {
            if a.offset(-(r + stl)).is_empty() {
                diags.push(Diagnostic::warning(
                    "cam.optimised_load_2d.region.unreachable",
                    "a region is narrower than the tool and is left uncut",
                ));
            }
        }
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
        // share one path search.
        let rest = (input.in_process).filter(|_| p.geometry.rest_previous);
        let windows = |k: &Pocket, lay: &[Level]| -> Option<Vec<Region2>> {
            let st = rest?;
            let tol = st.rest_tolerance(tol);
            let from: Vec<f64> = lay.iter().map(|l| rest_level(l.z, tol)).collect();
            Some(
                (st.windows(&from).iter().zip(lay))
                    .map(|(w, l)| rest_material(w, &k.steps[l.step].1, tol))
                    .collect(),
            )
        };
        let mut safe: Vec<Region2> = Vec::new();
        let mut incomplete = false;
        let mut fell_back = false;
        // Pocket, step and stock left, and the plans they share.
        type Set = ((usize, usize, Option<Region2>), Vec<AreaPlan>);
        let mut sets: Vec<Set> = Vec::new();
        // Per pocket and level: the index into `sets`.
        let mut level_set: Vec<Vec<usize>> = vec![Vec::new(); pockets.len()];
        let windows: Vec<_> = (pockets.iter().zip(&lays))
            .map(|(k, lay)| windows(k, lay))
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
            let key = (ki, l.step, w);
            if let Some(i) = sets.iter().position(|(k, _)| *k == key) {
                level_set[ki].push(i);
                continue;
            }
            let centre = &centres[ki][l.step];
            let (stock, parts) = match &key.2 {
                None => (box_stock.clone(), areas(centre)),
                Some(w) => (
                    Some(w.clone()),
                    areas(&centre.intersect(&w.offset(r)))
                        .into_iter()
                        .filter(|a| a.area() > tol * tol)
                        .collect(),
                ),
            };
            let mut plans = Vec::new();
            for a in parts {
                let out = plan_area(
                    &a,
                    stock.as_ref(),
                    &params,
                    &p.linking.ramp,
                    tol,
                    &mut safe,
                    input.monitor,
                );
                incomplete |= out.incomplete;
                fell_back |= out.fell_back;
                plans.push(out.plan);
            }
            sets.push((key, plans));
            level_set[ki].push(sets.len() - 1);
        }
        if fell_back {
            diags.push(Diagnostic::warning(
                "cam.linking.ramp_fallback",
                "the helix does not fit in a region; the tool plunges there",
            ));
        }
        if incomplete {
            diags.push(Diagnostic::warning(
                "cam.optimised_load_2d.incomplete",
                "material above the tolerance is left after the path search stopped",
            ));
        }
        let turn = if climb { Turn::Left } else { Turn::Right };
        let mut cuts = Vec::new();
        let mut prev_end: Option<Point2> = None;
        let mut emit = |[ki, li, ai]: [usize; 3], cuts: &mut Vec<Cut>| {
            let Level { z, from, .. } = lays[ki][li];
            let plan = &sets[level_set[ki][li]].1[ai];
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
                if let Some(q) = prev_end.or(cuts.last().map(|c| c.path.end())) {
                    path = path.rotated(path.closest(q).0, 1e-9);
                }
                prev_end = Some(path.end());
                cuts.push(Cut {
                    area: Some(*s),
                    lead_room: LeadRoom::Cleared(plan.whole),
                    ..Cut::flat(path, z, turn, z)
                });
            }
            prev_end = None;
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
    pub incomplete: bool,
    /// A helix entry did not fit.
    pub fell_back: bool,
}

/// Plans one area `a` of the tool-centre region: entry, passes, final
/// contour and sliver moves. Material outside `stock` counts as cleared;
/// where there is any, the first cut enters from there (an open pocket).
/// Safe regions for links are pushed to `safe`.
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
    let material = a.offset(r);
    // Open pocket: the region reaches outside the stock, so the
    // first cut enters from there, without a ramp (D15b §2.2).
    let outside = stock
        .map(|s| material.subtract(s))
        .filter(|o| o.area() > tol * material.perimeter());
    let deep = deepest(a, params.step);
    let mut entry = None;
    let k0 = match &outside {
        Some(o) => o.clone(),
        None => {
            let rad = match ramp.kind {
                RampKind::Helix => ramp.radius.min(a.boundary_distance(deep) - tol),
                _ => 0.0,
            };
            if rad > tol {
                let c = Region2::circle(deep.x(), deep.y(), rad);
                safe.push(Region2::circle(deep.x(), deep.y(), rad + 1e-6));
                entry = Some((orient(Path2::from_loop(&c.loops[0])), safe.len() - 1));
                Region2::circle(deep.x(), deep.y(), rad + r).intersect(&material)
            } else {
                if ramp.kind == RampKind::Helix {
                    fell_back = true;
                }
                Region2::circle(deep.x(), deep.y(), r).intersect(&material)
            }
        }
    };
    let Cleared {
        passes,
        cleared,
        stats,
    } = optimised_load::clear(&material, a, k0, deep, params, mon);
    let reach = optimised_load::within_reach(a);
    let mut ps = Vec::new();
    for pass in passes {
        // The shrunk cleared region can reach past the tool-centre region
        // (around an island); a stay-down link must not.
        safe.push(pass.safe.intersect(&reach));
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
    // Final contour at R + stock to leave, in `direction`.
    safe.push(optimised_load::shrink(&cleared, r - 1e-6).intersect(&reach));
    let fin_safe = safe.len() - 1;
    let finish: Vec<(Path2, usize)> = a
        .loops
        .iter()
        .map(|l| (orient(Path2::from_loop(l)), fin_safe))
        .collect();
    let swept_finish = a
        .loops
        .iter()
        .map(|l| swept_loop(l, r))
        .fold(Region2::empty(), |acc, s| acc.union(&s));
    // Slivers left between passes: one short move from cleared
    // material to the tool position nearest each (D15b §2.2: the
    // path keeps φ ≤ φ*; these cut less).
    let mut left = material.subtract(&cleared).subtract(&swept_finish);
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
        done = done.union(&swept_path(&[from, target], r));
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
    // the edge of the reach is where offsets of different regions meet.
    let left = left.intersect(&a.offset(r - 2.0 * tol));
    let incomplete = stats.stop == "max passes" || !left.offset(-tol).is_empty();
    AreaOut {
        plan: AreaPlan {
            entry,
            passes: ps,
            finish,
            whole,
        },
        done: done.union(&swept_finish),
        incomplete,
        fell_back,
    }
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
