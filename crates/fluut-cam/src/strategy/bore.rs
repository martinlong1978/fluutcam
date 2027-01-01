// SPDX-License-Identifier: MIT OR Apache-2.0

//! `bore` (D09 §2.8, D15b §2.6): helical milling of cylindrical holes and
//! bosses, with an even pitch that ends exactly at the bottom.

use crate::gouge::{self, Own};
use crate::holes::{Access, Cyl, blocked, by_hand, find, shortest_order};
use crate::leads::{Fitted, Joint, Model, Room};
use crate::link::{
    LinkCx, Raised, StockFloor, Turn, link_height, material_along, rapid_floor_at, report_leads,
};
use crate::moves::{Mv, Out, finish};
use crate::path2::Path2;
use crate::region::{Region2, Seg2};
use crate::strategy::depths::{Depth, heights_at, not_level};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, prepare, tag};
use fluut_geom::{Interval, Point2, Point3, UnitVec3};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{BoreFeature, CutDirection, HeightEnv, LeadKind, resolve};
use fluut_path::{PassKind, ToolpathResult};
use std::f64::consts::TAU;

#[derive(Debug)]
pub struct Bore;

impl ToolpathType for Bore {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Bore
    }

    fn role(&self) -> Role {
        Role::Finish
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let tp = input.toolpath;
        let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
        let r0 = resolve(&tp.params, input.tool, input.material);
        let tol = r0.passes.machining_tolerance.max(1e-4);
        let mut found =
            find(input.geometry, &r0.geometry, "bore", tol, true).map_err(|d| fail(vec![d]))?;
        let mut cyls = std::mem::take(&mut found.cyls);
        let feature = r0.bore().map_or(BoreFeature::Hole, |b| b.feature);
        for c in cyls.iter_mut().filter(|c| c.circle) {
            c.boss = feature == BoreFeature::Boss;
        }
        let r = input.tool.radius();
        let stl = r0.passes.stock_to_leave;
        let fs = r0
            .bore()
            .filter(|b| b.finishing_pass)
            .map_or(0.0, |b| b.finishing_stepover);
        // Helix and final radii.
        let radii_of = |c: &Cyl| {
            if c.boss {
                (c.radius + r + stl + fs, c.radius + r + stl)
            } else {
                (c.radius - r - stl - fs, c.radius - r - stl)
            }
        };
        // A circle made of edges at different heights gives no depth (#240).
        let heights: Vec<_> = (cyls.iter().filter(|c| c.circle))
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
        let shut = |c: &Cyl| -> Option<Point3> {
            let (helix, last) = radii_of(c);
            if c.boss || c.drawn || helix <= 0.0 {
                return None;
            }
            let z = Interval { lo: c.lo, hi: c.hi };
            let low = heights_at(input, &r0, z).map_or(c.lo, |z| z.bottom.max(c.lo));
            (access.above_ring(c.centre, helix, r, low)).or_else(|| {
                access
                    .above_ring(c.centre, last, r, low)
                    .filter(|_| fs > 0.0)
            })
        };
        let at: Vec<Option<Point3>> = cyls.iter().map(shut).collect();
        let places: Vec<Point3> = at.iter().flatten().copied().collect();
        if !places.is_empty() {
            let d = blocked("bore", &places, by_hand);
            if by_hand {
                found.errors.push(d);
            } else {
                found.warnings.push(d);
                let mut open = at.iter().map(Option::is_none);
                cyls.retain(|_| open.next().unwrap_or(true));
            }
        }
        if cyls.is_empty() {
            if found.errors.is_empty() {
                found.errors.push(Diagnostic::error(
                    "cam.geometry.drive.empty",
                    "the selection gives no holes or bosses to bore",
                ));
            }
            found.warnings.extend(found.errors);
            return Err(fail(found.warnings));
        }
        let sel = cyls.iter().fold(None, |acc: Option<(f64, f64)>, c| {
            Some(match acc {
                None => (c.lo, c.hi),
                Some((lo, hi)) => (lo.min(c.lo), hi.max(c.hi)),
            })
        });
        let prep = prepare(input, sel).map_err(|e| match e {
            CamError::Invalid(mut d) => {
                d.extend(found.errors.iter().cloned());
                d.extend(found.warnings.iter().cloned());
                fail(d)
            }
            e => e,
        })?;
        let mut diags = prep.warnings;
        diags.extend(found.warnings);
        let p = &prep.params;
        let Some(b) = p.bore().cloned() else {
            return Err(CamError::Unavailable("not a bore toolpath".into()));
        };
        let mut errors = found.errors;
        let mut radii = Vec::new();
        for c in &cyls {
            let (helix, last) = radii_of(c);
            if !c.boss && helix <= 0.0 {
                errors.push(Diagnostic::error(
                    "cam.bore.hole_small",
                    format!(
                        "a Ø{} hole is too small for the tool and stock to leave",
                        2.0 * c.radius
                    ),
                ));
            } else if !c.boss && helix > r {
                diags.push(Diagnostic::warning(
                    "cam.bore.core_left",
                    format!(
                        "the helix in a Ø{} hole leaves a core in the centre: clear it first",
                        2.0 * c.radius
                    ),
                ));
            }
            radii.push((helix, last));
        }
        if !errors.is_empty() {
            diags.extend(errors);
            return Err(fail(diags));
        }
        let order = shortest_order(
            &cyls.iter().map(|c| c.centre).collect::<Vec<_>>(),
            input.holes_from(),
        );
        // What leads must keep off: the edges of the bosses, and the part.
        let rims: Vec<Path2> = cyls
            .iter()
            .filter(|c| c.boss)
            .map(|c| {
                let rim = Region2::circle(c.centre.x(), c.centre.y(), c.radius);
                Path2::from_loop(&rim.loops[0])
            })
            .collect();
        let model = Model::of(input, &p.linking, stl, tol)?;
        let (mut changed, mut dropped) = (0, 0);
        // The lead of `kind` into or out of `path` at `z`: the half circle
        // `hole` from or to the centre of a hole as it is or not at all, or
        // round a boss as `Joint::fit` finds.
        let mut fit = |path: &Path2, side: Turn, z: f64, hole: Option<Path2>, into: bool| {
            let joint = Joint {
                path,
                side,
                z,
                room: match hole {
                    Some(_) => Room::Free,
                    None => Room::Off {
                        curves: &rims,
                        by: r + stl,
                    },
                },
                cleared: None,
                tabs: &[],
                model: model.as_ref(),
                offset_by: None,
                tol,
            };
            let lead = if into {
                &p.linking.lead_in
            } else {
                &p.linking.lead_out
            };
            let f = match hole {
                _ if lead.kind == LeadKind::None => Fitted::default(),
                Some(l) => joint.fit_as_is(l, into),
                None => joint.fit(lead, into),
            };
            match f.path {
                Some(_) if f.changed => changed += 1,
                None if f.changed => dropped += 1,
                _ => {}
            }
            f.path
        };
        let mut out = Out::new(tol);
        let h0 = prep.heights;
        let mut raised = Raised::default();
        // Steps: the holes.
        let steps = input.steps(order.len() as u64 + gouge::STEPS);
        for (k, &i) in order.iter().enumerate() {
            steps.tick();
            let c = cyls[i];
            let env = HeightEnv {
                selection: Some((c.lo, c.hi)),
                ..input.env.clone()
            };
            let h = p.heights.resolve(&env).map_err(|d| fail(vec![d]))?;
            let link_cx = LinkCx {
                heights: h,
                material_top: input.env.stock_top.max(h.top),
                linking: &p.linking,
                tool_diameter: input.tool.diameter,
                tol,
                safe: &[],
                curves: &[],
                model: None,
                offset_by: None,
                monitor: input.monitor,
            };
            let bottom = h.bottom + p.passes.stock_to_leave_axial;
            let (rh, rf) = radii[i];
            // Climb keeps the material on the right (spindle M3): a hole
            // runs counter-clockwise, a boss clockwise.
            let ccw = (b.direction == CutDirection::Climb) != c.boss;
            let sweep = if ccw { TAU } else { -TAU };
            let cen = c.centre;
            let s = cen + fluut_geom::Vec2::new(rh, 0.0);
            let circle = |rad: f64| -> Path2 {
                let p = Path2::from_loop(&Region2::circle(cen.x(), cen.y(), rad).loops[0]);
                if ccw { p } else { p.reversed() }
            };
            let side = if ccw != c.boss {
                Turn::Left
            } else {
                Turn::Right
            };
            // Lead-in: from the hole centre (a half circle onto the helix),
            // or from outside the boss (D15b §2.6).
            let half = |a: Point2, b: Point2| {
                let bulge = if ccw { 1.0 } else { -1.0 };
                (!c.boss).then(|| Path2::open(vec![Seg2 { a, b, bulge }]))
            };
            let lead_in = fit(&circle(rh), side, h.top, half(cen, s), true);
            let entry = lead_in.as_ref().map_or(s, Path2::start);
            // Approach.
            match out.cur() {
                None => out.start(Point3::new(entry.x(), entry.y(), h0.clearance)),
                Some(q) => {
                    let z = link_height(q.z().max(h.top), &link_cx)
                        .max(link_height(h0.top.max(h.top), &link_cx));
                    // Never below the material on the way (#177).
                    let from = Point2::new(q.x(), q.y());
                    let top =
                        material_along(StockFloor::of(input), from, entry, link_cx.material_top);
                    let z = raised.over(z, top, p.linking.safety_distance);
                    out.line(Point3::new(q.x(), q.y(), z), Mv::Retract);
                    out.line(Point3::new(entry.x(), entry.y(), z), Mv::Rapid);
                }
            }
            let floor = rapid_floor_at(&link_cx, StockFloor::of(input), entry);
            if out.cur().is_some_and(|q| q.z() > floor) {
                out.line(Point3::new(entry.x(), entry.y(), floor), Mv::Rapid);
            }
            out.pass(PassKind::Link, None);
            out.line(Point3::new(entry.x(), entry.y(), h.top), Mv::Plunge);
            out.pass(PassKind::Ramp, None);
            if let Some(li) = &lead_in {
                out.path(li, Mv::LeadIn);
            }
            // Helix turns, even pitch, the last exactly at the bottom.
            let depth = h.top - bottom;
            let n = ((depth / b.pitch) - 1e-9).ceil().max(1.0) as usize;
            for t in 1..=n {
                steps.check();
                let z = if t == n {
                    bottom
                } else {
                    h.top - depth * t as f64 / n as f64
                };
                out.helix(cen, sweep, z, Mv::Cut);
            }
            let full = |o: &mut Out| {
                let Some(a) = o.cur() else { return };
                o.arc(
                    a,
                    Point3::new(cen.x(), cen.y(), a.z()),
                    UnitVec3::Z,
                    sweep,
                    Mv::Cut,
                );
            };
            if b.bottom_circle {
                full(&mut out);
            }
            let mut last = rh;
            if b.finishing_pass && (rf - rh).abs() > 0.0 {
                out.line(Point3::new(cen.x() + rf, cen.y(), bottom), Mv::Cut);
                full(&mut out);
                last = rf;
            }
            // Lead-out: back to the centre (hole) or out (boss).
            let e = cen + fluut_geom::Vec2::new(last, 0.0);
            let lead_out = fit(&circle(last), side, bottom, half(e, cen), false);
            if let Some(lo) = &lead_out {
                out.path(lo, Mv::LeadOut);
            }
            out.pass(PassKind::Cut, None);
            if k + 1 == order.len()
                && let Some(q) = out.cur()
            {
                out.line(Point3::new(q.x(), q.y(), h0.clearance), Mv::Retract);
                out.pass(PassKind::Retract, None);
            }
        }
        report_leads(changed, dropped, false, &mut diags);
        raised.report(h0.retract, "Z", &mut diags);
        let passes = finish(out.passes, p.passes.output_arcs, None, tol);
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
