// SPDX-License-Identifier: MIT OR Apache-2.0

//! `pocket_2d` (D09 §2.2, D15 §4): clears closed regions in Z steps with
//! offset rings or a zig-zag raster and a final contour.

use super::contour::places;
use super::contour_2d::selection_z;
use super::depths::{Level, Pocket, in_order, pockets};
use crate::chain::{chain_pieces, crossing};
use crate::drive::{areas, curve_pieces, floor_regions, nest};
use crate::gouge::{self, Own};
use crate::layout::{layout_even, layout_fixed};
use crate::link::{Cut, LinkCx, StockFloor, Turn, link_over};
use crate::moves::finish;
use crate::path2::Path2;
use crate::region::{Region2, Seg2};
use crate::stock::{rest_level, rest_material};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, prepare, tag};
use fluut_geom::{Point2, Vec2};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{
    BoundarySide, Containment, CutDirection, OffsetOrder, PassLayout, Pattern,
    Pocket2d as Pocket2dParams, resolve,
};
use fluut_path::ToolpathResult;

#[derive(Debug)]
pub struct Pocket2d;

/// The areas of one level: an index into the safe regions and the passes.
type LevelPlan = Vec<(usize, Vec<Path2>)>;

/// Safety cap on rings per level.
const MAX_RINGS: usize = 10_000;

impl ToolpathType for Pocket2d {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Pocket2d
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
        let Some(pk) = p.pocket().cloned() else {
            return Err(CamError::Unavailable("not a pocket_2d toolpath".into()));
        };
        let mut errors = Vec::new();
        errors.extend(crossing(&chains, 0.5 * tol));
        for ch in &chains {
            if !ch.path.closed {
                errors.push(Diagnostic::error(
                    "cam.pocket_2d.region.open",
                    format!(
                        "a drive chain is not closed and cannot bound a pocket: it stops at {}",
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
        let mut boundary = None;
        if let Some(b) = &p.geometry.boundary {
            let bc = chain_pieces(
                curve_pieces(g, &b.curves, tol / 4.0, "geometry.boundary.curves")
                    .map_err(|d| fail(vec![d]))?,
                join,
            );
            if bc.iter().any(|c| !c.path.closed) {
                errors.push(
                    Diagnostic::error(
                        "param.geometry.boundary.open",
                        "a boundary chain is not closed",
                    )
                    .at("geometry.boundary.curves"),
                );
            }
            errors.extend(crossing(&bc, 0.5 * tol).map(|d| d.at("geometry.boundary.curves")));
            boundary = Some(nest(
                bc.iter()
                    .filter(|c| c.path.closed)
                    .map(|c| c.ccw_loop())
                    .collect(),
            ));
        }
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
            let (Some(b), Some(bp)) = (&boundary, &p.geometry.boundary) else {
                return centre;
            };
            let grow = match bp.containment {
                Containment::Inside => -r,
                Containment::Centre => 0.0,
                Containment::Outside => r,
            };
            match bp.side {
                BoundarySide::Inside => centre.intersect(&b.offset(grow)),
                BoundarySide::Outside => centre.subtract(&b.offset(-grow)),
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
                    "cam.pocket_2d.region.unreachable",
                    "a region is narrower than the tool and is left uncut",
                ));
            }
        }
        let stepover = pk.stepover.unwrap_or(0.4 * d);
        let leave = p.passes.stock_to_leave_axial;
        let lays: Vec<Vec<Level>> = pockets
            .iter()
            .map(|k| k.levels(h.top, leave, pk.step_down))
            .collect();
        let climb = pk.direction == CutDirection::Climb;
        let turn = if climb { Turn::Left } else { Turn::Right };
        let area_paths =
            |a: &Region2| area_passes(a, &pk, stepover, p.passes.pass_layout, tol, input.monitor);
        // With rest machining each level clears only the tool-centre
        // positions within R of the stock left between it and the level
        // above (D15 §4); levels that meet the same stock share passes.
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
        // Per pocket and level: indices into `safe` and the passes of each
        // area.
        let mut plans: Vec<Vec<LevelPlan>> = Vec::new();
        // Steps: the levels, the linking, then the check of the cuts.
        let steps = input.steps(lays.iter().map(Vec::len).sum::<usize>() as u64 + 1 + gouge::STEPS);
        for ((k, lay), centres) in pockets.iter().zip(&lays).zip(&centres) {
            let windows = windows(k, lay);
            let mut own: Vec<LevelPlan> = Vec::new();
            let mut seen: Vec<(usize, Option<Region2>, LevelPlan)> = Vec::new();
            for (li, l) in lay.iter().enumerate() {
                steps.tick();
                let w = windows.as_ref().map(|w| w[li].clone());
                if let Some((.., plan)) = seen.iter().find(|(s, k, _)| *s == l.step && *k == w) {
                    own.push(plan.clone());
                    continue;
                }
                let centre = &centres[l.step];
                let parts = match &w {
                    None => areas(centre),
                    Some(w) => areas(&centre.intersect(&w.offset(r)))
                        .into_iter()
                        .filter(|a| a.area() > tol * tol)
                        .collect(),
                };
                let plan: LevelPlan = parts
                    .iter()
                    .map(|a| {
                        safe.push(a.clone());
                        (safe.len() - 1, area_paths(a))
                    })
                    .collect();
                seen.push((l.step, w, plan.clone()));
                own.push(plan);
            }
            plans.push(own);
        }
        let mut cuts = Vec::new();
        let mut prev_end: Option<Point2> = None;
        let mut emit = |[ki, li, ai]: [usize; 3], cuts: &mut Vec<Cut>| {
            let Level { z, from, .. } = lays[ki][li];
            let (si, paths) = &plans[ki][li][ai];
            for path in paths {
                let mut path = path.clone();
                if path.closed
                    && let Some(q) = prev_end
                {
                    path = path.rotated(path.closest(q).0, 1e-9);
                }
                prev_end = Some(path.end());
                cuts.push(Cut {
                    area: Some(*si),
                    ..Cut::flat(path, z, turn, from)
                });
            }
        };
        let counts: Vec<Vec<usize>> = plans
            .iter()
            .map(|k| k.iter().map(Vec::len).collect())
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

/// The passes of one area `a` of the tool-centre region at one level,
/// before Z: offset rings or a raster with a final contour (D15 §4.1).
pub(crate) fn area_passes(
    a: &Region2,
    pk: &Pocket2dParams,
    stepover: f64,
    layout: PassLayout,
    tol: f64,
    mon: Option<&dyn crate::Monitor>,
) -> Vec<Path2> {
    let climb = pk.direction == CutDirection::Climb;
    let orient = |path: Path2| if climb { path } else { path.reversed() };
    let mut v = Vec::new();
    match pk.pattern {
        Pattern::Offset => {
            let rings = offset_rings(a, stepover, tol, mon);
            let mut rings: Vec<Vec<Path2>> = rings
                .iter()
                .map(|ls| ls.iter().map(|l| orient(Path2::from_loop(l))).collect())
                .collect();
            if pk.offset_order == OffsetOrder::InsideOut {
                rings.reverse();
            }
            v.extend(rings.into_iter().flatten());
        }
        Pattern::Raster => {
            let ang = pk.pass_angle_deg.to_radians();
            let (sn, cs) = libm::sincos(ang);
            let u = Vec2::new(cs, sn);
            let n = Vec2::new(-sn, cs);
            let (lo, hi) = a.support(n);
            let pos = match layout {
                PassLayout::Even => layout_even(lo, hi, stepover),
                PassLayout::FixedFromEdge => layout_fixed(lo, hi, stepover),
            };
            let mut k = 0;
            for off in pos {
                crate::monitor::check(mon);
                let o = Point2::new(n.x() * off, n.y() * off);
                let mut lines: Vec<Path2> = a
                    .clip_line(o, u)
                    .into_iter()
                    .filter(|(t0, t1)| t1 - t0 > tol)
                    .map(|(t0, t1)| {
                        Path2::open(vec![Seg2 {
                            a: o + u * t0,
                            b: o + u * t1,
                            bulge: 0.0,
                        }])
                    })
                    .collect();
                if k % 2 == 1 {
                    lines.reverse();
                    lines = lines.into_iter().map(|l| l.reversed()).collect();
                }
                if !lines.is_empty() {
                    k += 1;
                }
                v.extend(lines);
            }
            v.extend(a.loops.iter().map(|l| orient(Path2::from_loop(l))));
        }
    }
    v
}

/// Offset rings of the tool-centre region `a`, outermost first: rings at
/// −k·s until the region is empty (D09 §2.2). Where a part of the region
/// runs out less than a stepover inside ring k (a thin band, or the
/// middle), the loops of the ring at −(k + ½)·s that pass through that part
/// are added after ring k, so no point is more than s/2 from a pass
/// (D08 §11 stepover test).
fn offset_rings(
    a: &Region2,
    s: f64,
    tol: f64,
    mon: Option<&dyn crate::Monitor>,
) -> Vec<Vec<crate::region::Loop2>> {
    let mut levels = Vec::new();
    let mut cur = a.clone();
    while !cur.is_empty() && levels.len() < MAX_RINGS {
        crate::monitor::check(mon);
        levels.push(cur);
        cur = a.offset(-(levels.len() as f64) * s);
    }
    let mut out = Vec::new();
    for k in 0..levels.len() {
        crate::monitor::check(mon);
        out.push(levels[k].loops.clone());
        let half = levels[k].offset(-0.5 * s);
        if half.is_empty() {
            continue;
        }
        let left = match levels.get(k + 1) {
            Some(next) => half.subtract(&next.offset(0.5 * s + 1e-6)),
            None => half.clone(),
        };
        if left.area().abs() <= tol * s {
            continue;
        }
        let extra: Vec<_> = half
            .loops
            .iter()
            .filter(|l| {
                l.segs()
                    .any(|sg| left.contains(sg.point_at(0.5)) != crate::region::Inside::Out)
            })
            .cloned()
            .collect();
        if !extra.is_empty() {
            out.push(extra);
        }
    }
    out
}
