// SPDX-License-Identifier: MIT OR Apache-2.0

//! `drill` (D09 §3.1, D15b §3.1): one canned cycle per hole, holes from
//! coaxial cylinder stacks or circles, in shortest or selection order.

use crate::blind::{BlindFaces, QueryError};
use crate::cutter::profile::Cutter;
use crate::holes::{Access, Stack, blocked, by_hand, find, open_stacks, shortest_order};
use crate::link::{LinkCx, Raised, StockFloor, material_along, rapid_floor_at};
use crate::moves::{Mv, Out};
use crate::region::Inside;
use crate::strategy::boundary::boundary_region;
use crate::strategy::depths::{Depth, heights_at, not_level};
use crate::surface::{FaceSets, SurfaceQuery};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, prepare, tag};
use fluut_geom::{Interval, Point2, Point3};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{
    BoundarySide, DepthTo, DrillCycle, HeightEnv, HoleOrder, RetractMode, resolve,
};
use fluut_path::{CycleKind, CycleParams, PassKind, ToolpathResult};

#[derive(Debug)]
pub struct Drill;

impl ToolpathType for Drill {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Drill
    }

    fn role(&self) -> Role {
        Role::Hole
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let tp = input.toolpath;
        let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
        let r0 = resolve(&tp.params, input.tool, input.material);
        let tol = r0.passes.machining_tolerance.max(1e-4);
        let d = input.tool.diameter;
        let mut found =
            find(input.geometry, &r0.geometry, "drill", tol, false).map_err(|e| fail(vec![e]))?;
        // `boundary` keeps the holes whose axis is inside (D15b §3.1).
        if let (Some(b), Some(bp)) = (
            boundary_region(input, &r0, tol).map_err(fail)?,
            &r0.geometry.boundary,
        ) {
            found.cyls.retain(|h| {
                let inside = b.contains(h.centre) != Inside::Out;
                inside == (bp.side == BoundarySide::Inside)
            });
        }
        // A circle made of edges at different heights gives no depth (#240).
        let heights: Vec<_> = (found.cyls.iter().filter(|c| c.circle))
            .filter_map(|c| {
                let z = Interval { lo: c.lo, hi: c.hi };
                let at = Point3::new(c.centre.x() + c.radius, c.centre.y(), c.lo);
                not_level(input, &r0, Depth::Bottom, z, at, true)
            })
            .collect();
        found.errors.extend(heights);
        // Holes that the tool cannot get into from above (#173).
        let by_hand = by_hand(&r0.geometry);
        let access = Access::new(input.geometry, tol);
        let low = |h: &Stack| {
            let z = Interval {
                lo: h.bottom,
                hi: h.top,
            };
            heights_at(input, &r0, z).map_or(h.bottom, |z| z.bottom.max(h.bottom))
        };
        let (holes, shut) = open_stacks(&found.cyls, d, tol, &access, !by_hand, low);
        if !shut.is_empty() {
            let d = blocked("drill", &shut, by_hand);
            if by_hand {
                found.errors.push(d);
            } else {
                found.warnings.push(d);
            }
        }
        if holes.is_empty() {
            if found.errors.is_empty() {
                found.errors.push(Diagnostic::error(
                    "cam.geometry.drive.empty",
                    "the selection gives no holes to drill",
                ));
            }
            found.warnings.extend(found.errors);
            return Err(fail(found.warnings));
        }
        let sel = holes.iter().fold(None, |acc: Option<(f64, f64)>, h| {
            Some(match acc {
                None => (h.bottom, h.top),
                Some((lo, hi)) => (lo.min(h.bottom), hi.max(h.top)),
            })
        });
        let prep = prepare(input, sel).map_err(|e| match e {
            CamError::Invalid(mut v) => {
                v.extend(found.errors.iter().cloned());
                v.extend(found.warnings.iter().cloned());
                fail(v)
            }
            e => e,
        })?;
        let mut diags = prep.warnings;
        diags.extend(found.warnings);
        let p = &prep.params;
        let Some(dr) = p.drill().cloned() else {
            return Err(CamError::Unavailable("not a drill toolpath".into()));
        };
        if !found.errors.is_empty() {
            diags.extend(found.errors);
            return Err(fail(diags));
        }
        let order: Vec<usize> = match dr.hole_order {
            HoleOrder::Selection => (0..holes.len()).collect(),
            HoleOrder::Shortest => shortest_order(
                &holes.iter().map(|h| h.centre).collect::<Vec<_>>(),
                input.holes_from(),
            ),
        };
        let kind = match dr.cycle {
            DrillCycle::Drill => CycleKind::Drill,
            DrillCycle::Spot | DrillCycle::Dwell => CycleKind::Spot,
            DrillCycle::Peck => CycleKind::Peck,
            DrillCycle::ChipBreak => CycleKind::ChipBreak,
            DrillCycle::Tap => CycleKind::Tap,
            DrillCycle::Ream => CycleKind::Ream,
            DrillCycle::Bore => CycleKind::Bore,
        };
        let peck =
            matches!(dr.cycle, DrillCycle::Peck | DrillCycle::ChipBreak).then_some(dr.peck_depth);
        let point = input.tool.point_angle().to_radians();
        let extra = match dr.depth_to {
            DepthTo::Tip => 0.0,
            DepthTo::FullDiameter => 0.5 * d / libm::tan(0.5 * point),
        };
        let blocks = LinkCheck::new(input, d)?;
        let mut out = Out::new(tol);
        let mut raised = Raised::default();
        let mut mismatch = false;
        let mut deep = false;
        let mut lowest = f64::INFINITY;
        let mut prev: Option<(Point2, f64)> = None;
        // Steps: the holes.
        let steps = input.steps(order.len() as u64);
        for &i in &order {
            steps.tick();
            let hole: Stack = holes[i];
            let env = HeightEnv {
                selection: Some((hole.bottom, hole.top)),
                ..input.env.clone()
            };
            let h = p.heights.resolve(&env).map_err(|e| fail(vec![e]))?;
            // A bottom that is tied to the model is where the user says, and
            // never another height (design D20 §7).
            let free = p.heights.bottom.pick().is_none();
            let bottom = match hole.cone_tip {
                Some(tip) if dr.to_cone_tip && !hole.circle && free => tip,
                _ => h.bottom,
            };
            let depth_z = bottom - extra;
            lowest = lowest.min(depth_z);
            if dr.cycle != DrillCycle::Spot && (hole.diameter - d).abs() > 0.05 * d {
                mismatch = true;
            }
            if input
                .tool
                .flute_length
                .is_some_and(|fl| h.top - depth_z > fl)
            {
                deep = true;
            }
            // The R plane: the feed height, but not below the stock top +
            // the safety distance, since the cycle rapids to it and the
            // material above this hole's top may not have been cut (D08
            // §8.2).
            // With the in-process stock, the floor is above the material
            // within the tool radius of this hole instead.
            let c = hole.centre;
            let r_z = rapid_floor_at(
                &LinkCx {
                    heights: h,
                    material_top: input.env.stock_top.max(h.top),
                    linking: &p.linking,
                    tool_diameter: d,
                    tol,
                    safe: &[],
                    curves: &[],
                    model: None,
                    offset_by: None,
                    monitor: input.monitor,
                },
                StockFloor::of(input),
                c,
            );
            match prev {
                None => {
                    out.start(Point3::new(c.x(), c.y(), prep.heights.clearance));
                    out.line(Point3::new(c.x(), c.y(), h.retract.max(r_z)), Mv::Rapid);
                }
                Some((q, r_plane)) => {
                    // Between holes: at the retract height (G98), or at the
                    // R plane (G99) unless something is in the way.
                    let low = r_plane.max(r_z);
                    let z = match dr.retract_mode {
                        RetractMode::Feed if !blocks.blocked(q, c, low) => low,
                        // Never below the material on the way (#177).
                        _ => {
                            let top = material_along(
                                StockFloor::of(input),
                                q,
                                c,
                                input.env.stock_top.max(h.top),
                            );
                            (raised.over(h.retract, top, p.linking.safety_distance)).max(low)
                        }
                    };
                    out.line(Point3::new(q.x(), q.y(), z), Mv::Rapid);
                    out.line(Point3::new(c.x(), c.y(), z), Mv::Rapid);
                }
            }
            out.line(Point3::new(c.x(), c.y(), r_z), Mv::Rapid);
            out.pass(PassKind::Link, None);
            out.cycle(CycleParams {
                kind,
                top_z: h.top,
                depth_z,
                retract_z: r_z,
                peck,
                dwell_s: (dr.dwell_s > 0.0).then_some(dr.dwell_s),
            });
            out.pass(PassKind::Cut, None);
            prev = Some((c, r_z));
        }
        if let Some(q) = out.cur() {
            out.line(
                Point3::new(q.x(), q.y(), prep.heights.clearance),
                Mv::Retract,
            );
            out.pass(PassKind::Retract, None);
        }
        raised.report(prep.heights.retract, "Z", &mut diags);
        if mismatch {
            diags.push(Diagnostic::warning(
                "cam.drill.diameter_mismatch",
                "a hole's diameter differs from the tool diameter by more than 5 %",
            ));
        }
        if deep {
            diags.push(Diagnostic::warning(
                "cam.drill.depth.flute",
                "a hole is deeper than the flute length",
            ));
        }
        // The validation sees the bottom height only: the point, and a cone
        // tip that the drill goes to, are lower (#183).
        let under = input.env.stock_bottom - lowest;
        if !input.on_sheet() && under > 1e-9 && (extra > 0.0 || dr.to_cone_tip) {
            diags.retain(|d| d.code != "param.heights.below_stock");
            diags.push(
                Diagnostic::warning(
                    "param.heights.below_stock",
                    format!(
                        "the point of the drill goes to Z {lowest:.3}, {under:.3} mm below the \
                         stock bottom {}: it drills into what lies under the stock",
                        input.env.stock_bottom
                    ),
                )
                .at("heights.bottom"),
            );
        }
        let result = ToolpathResult::new(out.passes).map_err(CamError::Path)?;
        Ok(Generated {
            result,
            diagnostics: tag(diags, tp),
        })
    }
}

/// Whether a move between holes at a height meets the model or the stock
/// (D15b §3.1: raised to the retract height when blocked).
struct LinkCheck<'a> {
    query: Option<SurfaceQuery<'a>>,
    stock_top: f64,
}

impl<'a> LinkCheck<'a> {
    fn new(input: &'a StrategyInput, d: f64) -> Result<LinkCheck<'a>, BlindFaces> {
        if let Some(b) = BlindFaces::lost(input.geometry) {
            return Err(b);
        }
        let query = Cutter::flat(d)
            .ok_or(QueryError::Cutter)
            .and_then(|c| SurfaceQuery::new(input.geometry, &FaceSets::default(), c, 0.0));
        Ok(LinkCheck {
            query: match query {
                Ok(q) => Some(q),
                Err(QueryError::Cutter) => None,
                Err(QueryError::Blind(b)) => return Err(b),
            },
            stock_top: input.env.stock_top,
        })
    }

    fn blocked(&self, a: Point2, b: Point2, z: f64) -> bool {
        let model = self
            .query
            .as_ref()
            .map_or(f64::NEG_INFINITY, |q| q.link_bound(a, b));
        z < model.max(self.stock_top)
    }
}
