// SPDX-License-Identifier: MIT OR Apache-2.0

//! 3-D roughing in Z levels (D15b §4, D09 §4.1–§4.2): `optimised_load_3d` and
//! `pocket_3d`.
//!
//! At each level z, from the top down:
//! - above(z): everything the solids have above z − `stock_to_leave_axial`
//!   (plus [`DELTA`], CH-03), seen from above: the plane section there,
//!   joined with the outline of the faces above it that look down
//!   ([`crate::overhang`]), so a lip is not cut from below wherever it is
//!   widest, between two levels too (#124);
//! - forbidden(z): above(z) grown by R + `stock_to_leave`, and by the error
//!   of the outline where a curved or sloped overhang added to it. R at
//!   every height: the flank of a ball or bull nose is narrower near the
//!   tip, so for them this errs on the safe side;
//! - centres(z): the stock outline grown by R (cut by `boundary`), minus
//!   forbidden(z);
//! - material(z): the stock left above z within reach of centres(z);
//! - clear(z): centres(z) within R of material(z), cleared with the
//!   `optimised_load_2d` engine or the `pocket_2d` patterns.
//!
//! With faces picked, only the stock over them is cleared: centres(z) is then
//! what [`super::over_faces`] takes of the centres above, and material(z) what
//! lies over the faces or where the tool goes at a lower level (#241).
//!
//! The stock is the Setup's (or with `rest_from` the in-process stock) and
//! is updated after each level, so `optimised_load_3d` fine levels (cut after the
//! main level below them) see only the steps left on shallow areas.

use super::boundary::{apply_boundary, boundary_region};
use super::optimised_load_2d::{AreaPlan, Standing, plan_area, wider_than, widest};
use super::over_faces::OverFaces;
use super::pocket_2d::{Passes, area_passes, first_least};
use crate::chain::Piece;
use crate::drive::{areas, faces, is_horizontal_plane};
use crate::geometry::{BodyGeom, face_z_range};
use crate::layout::levels;
use crate::link::{Cut, LeadRoom, LinkCx, StockFloor, Turn, link_over};
use crate::moves::finish;
use crate::optimised_load::Params as OlParams;
use crate::overhang::{AHEAD, Above, SLIT, beyond, seen_from_above};
use crate::path2::Path2;
use crate::region::cover::without_slits;
use crate::region::{Inside, Region2, at_height};
use crate::section::{Section, Sectioner};
use crate::spike::pocket::stadium;
use crate::stock::{LayeredStock, rest_level, rest_material, union_all};
use crate::toolpath::{CamError, Generated, StrategyInput, prepare, tag};
use fluut_geom::{Point2, Surface, Vec2};
use fluut_model::Diagnostic;
use fluut_model::params::{Sel, ToolpathTypeId};
use fluut_model::resolve::{BoundarySide, CutDirection, Pocket2d, ResolvedParams, resolve};
use fluut_path::ToolpathResult;
use fluut_topo::BrepBody;
use std::collections::BTreeSet;

/// Sections are taken this far above their level (CH-03), mm.
pub const DELTA: f64 = 1e-4;
/// The part of the machining tolerance that the outline of a curved
/// overhang may be off by, per source of error ([`crate::overhang`]).
const OUTLINE: f64 = 0.05;

/// The clearing method of a level.
enum Method {
    OptimisedLoad { params: OlParams, fine: Option<f64> },
    Pocket { pk: Pocket2d, stepover: f64 },
}

/// One level to cut: its Z, the Z cleared above it (ramps start there),
/// and whether it is a fine level.
#[derive(Copy, Clone, Debug)]
struct Level {
    z: f64,
    from: f64,
    fine: bool,
    /// The height whose section, with all that the part has above it, the
    /// level keeps clear of: its own, or a lower one where its own does not
    /// close (#208).
    clear_of: f64,
}

pub fn generate(input: &StrategyInput) -> Result<Generated, CamError> {
    let tp = input.toolpath;
    let kind = tp.kind();
    let ty = kind.as_str();
    let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
    let r0 = resolve(&tp.params, input.tool, input.material);
    let g = input.geometry;
    let geo = &r0.geometry;
    let tol = r0.passes.machining_tolerance.max(1e-4);
    // Face sets (D15 §2.3.2): empty drive faces = every face.
    let excluded =
        faces(g, &geo.excluded_faces, &[], "geometry.excluded_faces").map_err(|d| fail(vec![d]))?;
    let all: Vec<Sel> = g
        .bodies
        .iter()
        .filter(|b| matches!(b.geom, BodyGeom::Brep(_)))
        .map(|b| Sel::Body(b.id.clone()))
        .collect();
    let drive = if geo.drive_faces.is_empty() {
        faces(g, &all, &geo.excluded_faces, "geometry.drive_faces")
    } else {
        faces(
            g,
            &geo.drive_faces,
            &geo.excluded_faces,
            "geometry.drive_faces",
        )
    }
    .map_err(|d| fail(vec![d]))?;
    let mut drive_ids: BTreeSet<String> = drive.iter().map(|x| x.2.clone()).collect();
    if let Some(c) = &geo.check_faces {
        // A check face of a body that is picked whole is a check face.
        for (_, _, id) in
            faces(g, c, &geo.excluded_faces, "geometry.check_faces").map_err(|d| fail(vec![d]))?
        {
            drive_ids.remove(&id);
        }
    }
    let excluded_ids: BTreeSet<String> = excluded.iter().map(|x| x.2.clone()).collect();
    let mut sel: Option<(f64, f64)> = None;
    for (b, f, _) in &drive {
        let z = face_z_range(b, *f, tol / 4.0);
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
    let boundary = boundary_region(input, p, tol).map_err(fail)?;
    if drive.is_empty() {
        diags.push(Diagnostic::error(
            "cam.geometry.drive.empty",
            "the Setup has no solid faces to rough",
        ));
        return Err(fail(diags));
    }
    let Some(stock_box) = input.stock else {
        diags.push(Diagnostic::error(
            "cam.stock.missing",
            "3-D roughing needs the Setup stock",
        ));
        return Err(fail(diags));
    };
    let r = input.tool.radius();
    let d = input.tool.diameter;
    let stl = p.passes.stock_to_leave;
    let sta = p.passes.stock_to_leave_axial;
    let (method, step, flats) = method(p, kind, r, d)?;
    let climb = match &method {
        Method::OptimisedLoad { params, .. } => params.climb,
        Method::Pocket { pk, .. } => pk.direction == CutDirection::Climb,
    };
    // Picked faces limit the area, and a flat beside them asks for no level.
    let limited = tp.params.limited_to_faces();
    let over = if limited {
        let of: Vec<_> = (drive.iter())
            .map(|(b, f, id)| (id.as_str(), *b, *f))
            .collect();
        let shadow = seen_from_above(&of, OUTLINE * tol)
            .map_err(|m| fail(vec![Diagnostic::error(&format!("cam.{ty}.section"), m)]))?
            .unwrap_or_else(|e| e.raise());
        let Some(over) = OverFaces::new(&shadow, r, -stl, tol) else {
            diags.push(not_from_above());
            return Err(fail(diags));
        };
        Some(over)
    } else {
        None
    };
    let flats: Vec<(&BrepBody, u32)> = match (flats, &over) {
        (false, _) => Vec::new(),
        (true, Some(_)) => drive.iter().map(|x| (x.0, x.1)).collect(),
        (true, None) => (g.bodies.iter())
            .filter_map(|b| match &b.geom {
                BodyGeom::Brep(b) => Some(b),
                BodyGeom::Wire(_) => None,
            })
            .flat_map(|b| (0..b.faces.len() as u32).map(move |f| (b, f)))
            .collect(),
    };
    let mut lv = layout(p, h.top, h.bottom, step, &flats, &method, tol);
    // Starting stock (D15b §1.10).
    let mut stock = match (p.geometry.rest_previous, input.in_process) {
        (true, Some(s)) => s.clone(),
        _ => LayeredStock::planar(&stock_box),
    };
    let rest_tol = stock.rest_tolerance(tol);
    let outline = Region2::rect(
        stock_box.min.x(),
        stock_box.min.y(),
        stock_box.max.x(),
        stock_box.max.y(),
    );
    let mut region = outline.offset(r);
    if let (Some(b), Some(bp)) = (&boundary, &p.geometry.boundary) {
        region = apply_boundary(&region, b, bp, r);
    }
    // Only the part near the faces matters then: what the tool may reach, and
    // as far again as anything there keeps it off.
    let near_faces = over.as_ref().map(|o| {
        let window = o.window();
        region = region.intersect(&window);
        let (lo, hi) = window.bbox();
        let by = Vec2::new(1.0, 1.0) * (1.5 * r + stl.abs() + 1.0);
        (lo + by * -1.0, hi + by)
    });
    // Steps: the sections, the levels, then the linking.
    crate::blind::check(g)?;
    let sectioner = Sectioner::watched(g, tol, input.monitor)
        .map_err(|m| fail(vec![Diagnostic::error(&format!("cam.{ty}.section"), m)]))?;
    // Forbidden regions, accumulated from the top down over every level.
    let mut heights: Vec<f64> = lv.iter().map(|l| l.z).collect();
    heights.sort_by(|a, b| b.total_cmp(a));
    heights.dedup();
    let mut forbidden: Vec<(f64, Region2)> = Vec::new();
    let steps = input.steps((heights.len() + lv.len()) as u64 + 1);
    // The sections are joined first and grown once: joining grown
    // regions whose edges nearly coincide leaves notches.
    let mut acc_sec = Region2::empty();
    // With what hangs over between the levels, and above the first one.
    let at = |z: f64| z - sta + DELTA;
    // A level may keep clear of a height a little below it ([`just_below`]).
    let floor = heights.last().map_or(f64::INFINITY, |&z| at(z) - tol);
    let mut above = Above::new(g, floor, OUTLINE * tol)
        .map_err(|m| fail(vec![Diagnostic::error(&format!("cam.{ty}.section"), m)]))?;
    if let Some((lo, hi)) = near_faces {
        above = above.within(lo, hi);
    }
    // Levels whose section does not close are not cut (#43); others take
    // their place (#208).
    let mut sections: Vec<(f64, Option<Section>)> = Vec::new();
    for &z in &heights {
        steps.tick();
        sections.push((z, section_near(&sectioner, at(z), tol)));
    }
    let mut lower: Vec<(f64, f64)> = Vec::new();
    for k in 0..sections.len() {
        let z = sections[k].0;
        if sections[k].1.is_none()
            && let Some((q, s)) = just_below(&sectioner, at(z), &region, r, tol)
        {
            let q = z + (q - at(z));
            lower.push((z, q));
            sections.push((q, Some(s)));
        }
    }
    let (closed, told) = close_levels(&lv, h.top, step, |z| {
        if lower.iter().any(|l| l.0 == z) {
            return true;
        }
        let k = sections.iter().position(|s| s.0 == z).unwrap_or_else(|| {
            steps.check();
            sections.push((z, section_near(&sectioner, at(z), tol)));
            sections.len() - 1
        });
        sections[k].1.is_some()
    });
    lv = closed;
    for l in &mut lv {
        if let Some(q) = lower.iter().find(|q| q.0 == l.clear_of) {
            l.clear_of = q.1;
        }
    }
    if let Some(told) = told {
        diags.push(Diagnostic::warning(
            &format!("cam.{ty}.section.open"),
            format!("the section of the part does not close at Z {told}"),
        ));
    }
    sections.retain(|s| lv.iter().any(|l| l.clear_of == s.0));
    sections.sort_by(|a, b| b.0.total_cmp(&a.0));
    let ahead: Vec<f64> = sections.iter().map(|s| at(s.0)).collect();
    for (i, (z, s)) in sections.into_iter().enumerate() {
        steps.check();
        if i % AHEAD == 0 {
            above.ahead(&ahead[i..ahead.len().min(i + AHEAD)]);
        }
        let Some(mut s) = s else { continue };
        let f = at_height(z, || {
            if let Some((lo, hi)) = near_faces {
                s = cropped(s, lo, hi);
            }
            acc_sec = if acc_sec.is_empty() {
                s.region.clone()
            } else {
                acc_sec.union(&s.region)
            };
            let (all, error) = above.down_to(at(z), &acc_sec).unwrap_or_else(|e| e.raise());
            let own = std::mem::replace(&mut s.region, all);
            grown(
                &s,
                &own,
                r + error,
                stl,
                &drive_ids,
                &excluded_ids,
                p.geometry.check_faces.is_some(),
                tol,
            )
        });
        forbidden.push((z, f));
    }
    let forbidden_at = |z: f64| -> &Region2 {
        &forbidden
            .iter()
            .find(|(k, _)| *k == z)
            .expect("every level has a forbidden region")
            .1
    };
    let over_at = over.as_ref().map(|o| {
        // From the top down; the fine levels come after the one below them.
        let mut by_z: Vec<usize> = (0..lv.len()).collect();
        by_z.sort_by(|&a, &b| lv[b].z.total_cmp(&lv[a].z));
        let free = by_z
            .iter()
            .map(|&i| region.subtract(forbidden_at(lv[i].clear_of)));
        let mut out: Vec<_> = by_z.iter().copied().zip(o.levels(free)).collect();
        out.sort_by_key(|x| x.0);
        out
    });
    let turn = if climb { Turn::Left } else { Turn::Right };
    let mut safe: Vec<Region2> = Vec::new();
    let mut cuts: Vec<Cut> = Vec::new();
    let (mut standing, mut fell_back) = (Standing::default(), false);
    // The first place of material that the tool cannot reach.
    let mut unreachable: Option<[f64; 3]> = None;
    // Nothing outside the boundary is asked for.
    let asked = match (&boundary, &p.geometry.boundary) {
        (Some(b), Some(bp)) => match bp.side {
            BoundarySide::Inside => outline.intersect(b),
            BoundarySide::Outside => outline.subtract(b),
        },
        _ => outline.clone(),
    };
    let asked = match &over {
        Some(o) => asked.intersect(&o.area),
        None => asked,
    };
    let near = input.near();
    // The last two levels that were cut, other than the fine ones, which are
    // cut after the main level below them.
    let mut cut_to: [Option<f64>; 2] = [None; 2];
    for (i, l) in lv.iter().enumerate() {
        steps.tick();
        at_height(l.z, || {
            let over = over_at.as_ref().map(|o| &o[i].1);
            let mut centres = match over {
                Some(o) => o.centres.clone(),
                None => region.subtract(forbidden_at(l.clear_of)),
            };
            steps.check();
            let reach = centres.offset(r);
            let above = stock.above(rest_level(l.z, rest_tol));
            let mut mat = rest_material(&above, &reach, rest_tol);
            if let (true, Method::OptimisedLoad { fine: Some(f), .. }) = (l.fine, &method) {
                // Only steps wider than the fine step-down (D15b §4.1).
                mat = mat.offset(-0.5 * f);
                if !mat.is_empty() {
                    mat = mat.offset(0.5 * f).intersect(&reach);
                }
            }
            // What has to go. `mat` still says all that the tool can meet.
            let goal = match over {
                Some(o) if !mat.is_empty() => {
                    // Not the strip that a cut beside the area has left.
                    let goal = mat.intersect(&o.goal);
                    Region2 {
                        loops: (areas(&goal).into_iter())
                            .filter(|a| !a.offset(-rest_tol).is_empty())
                            .flat_map(|a| a.loops)
                            .collect(),
                    }
                }
                _ => mat.clone(),
            };
            if !l.fine && (l.clear_of - l.z).abs() <= tol && unreachable.is_none() {
                // Material that should go but the tool cannot reach.
                // With axial stock to leave, the plane of the last levels can be
                // under the part, so the part at the level itself counts too.
                let part = |z: f64| {
                    section_near(&sectioner, z, tol)
                        .map(|s| s.region.offset(stl.max(0.0)))
                        .unwrap_or_default()
                };
                let mut section = part(at(l.clear_of));
                if sta > 0.0 {
                    section = section.union(&part(l.z + DELTA));
                }
                let want = above.intersect(&asked).subtract(&section);
                // Inside corners are left by any round tool; a part that holds
                // a disc of R/4 is a gap the tool cannot enter.
                let left = want.subtract(&reach).offset(-0.25 * r);
                if !left.is_empty() && left.area() > tol * tol {
                    unreachable = inside(&left).map(|q| [q.x(), q.y(), l.z]);
                }
            }
            if let Method::OptimisedLoad { params, .. } = &method {
                // What the search left on the level cut before this one: a cut
                // here would go through that and its own step at once (#202).
                if let Some(from) = cut_to[usize::from(!l.fine)] {
                    let high = stock.above(rest_level(from, rest_tol)).intersect(&reach);
                    let high = wider_than(&high, widest(params, rest_tol));
                    if !high.is_empty() {
                        match over {
                            Some(o) => standing.add(&high.intersect(&o.goal), l.z),
                            None => standing.add(&high, l.z),
                        }
                        centres = centres.subtract(&high.offset(r));
                    }
                }
                if !l.fine {
                    cut_to = [cut_to[1], Some(l.z)];
                }
            }
            if goal.is_empty() {
                return;
            }
            let clear = centres.intersect(&goal.offset(r));
            let parts: Vec<Region2> = areas(&clear)
                .into_iter()
                .filter(|a| a.area() > tol * tol)
                .collect();
            let mut swept = Vec::new();
            // The areas of a level have nothing to do with each other: the
            // nearest to where the tool is comes next (#245).
            let passes: Vec<Passes> = match &method {
                Method::OptimisedLoad { .. } => Vec::new(),
                Method::Pocket { pk, stepover } => {
                    let of = |a: &Region2| {
                        let layout = p.passes.pass_layout;
                        area_passes(a, pk, *stepover, d, layout, tol, input.monitor)
                    };
                    parts.iter().map(of).collect()
                }
            };
            let mut left: Vec<usize> = (0..parts.len()).collect();
            while !left.is_empty() {
                steps.check();
                let far = |i: usize, q: Point2| match passes.get(i) {
                    Some(p) => p.far(q, near),
                    None if parts[i].contains(q) != Inside::Out => 0.0,
                    None => parts[i].boundary_distance(q),
                };
                let at = cuts.last().map(|c| c.path.end());
                let k = at.map_or(0, |q| first_least(left.iter().map(|&i| far(i, q))));
                let i = left.remove(k);
                let a = &parts[i];
                match &method {
                    Method::OptimisedLoad { params, .. } => {
                        let out = plan_area(
                            a,
                            Some(&mat),
                            params,
                            &p.linking.ramp,
                            tol,
                            &mut safe,
                            input.monitor,
                        );
                        match over {
                            Some(o) => standing.add(&out.left.intersect(&o.goal), l.z),
                            None => standing.add(&out.left, l.z),
                        }
                        fell_back |= out.fell_back;
                        swept.push(out.done.intersect(&mat));
                        emit_plan(&out.plan, l, turn, &mut cuts);
                    }
                    Method::Pocket { .. } => {
                        safe.push(a.clone());
                        let si = safe.len() - 1;
                        for mut path in passes[i].in_order(at, near) {
                            if path.closed
                                && let Some(c) = cuts.last()
                            {
                                path = path.rotated(near(&path, c.path.end()).0, 1e-9);
                            }
                            cuts.push(Cut {
                                area: Some(si),
                                ..Cut::flat(path, l.z, turn, l.from)
                            });
                        }
                        swept.push(a.offset(r - tol));
                    }
                }
            }
            stock.remove_swept(l.z, &union_all(swept));
        });
    }
    if fell_back {
        diags.push(Diagnostic::warning(
            "cam.linking.ramp_fallback",
            "the helix does not fit in a region; the tool plunges there",
        ));
    }
    diags.extend(standing.told(ty));
    if let Some([x, y, z]) = unreachable {
        diags.push(Diagnostic::warning(
            &format!("cam.{ty}.region.unreachable"),
            format!(
                "part of a level is narrower than the tool, or lies under an overhang, and is left \
                 uncut: the first at ({x:.3}, {y:.3}, {z:.3})"
            ),
        ));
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
    let result = ToolpathResult::new(passes).map_err(CamError::Path)?;
    Ok(Generated {
        result,
        diagnostics: tag(diags, tp),
    })
}

/// A point inside the largest area of `r`, away from its edges.
pub(super) fn inside(r: &Region2) -> Option<Point2> {
    let a = areas(r)
        .into_iter()
        .max_by(|a, b| a.area().total_cmp(&b.area()))?;
    let (lo, hi) = a.bbox();
    let y = 0.5 * (lo.y() + hi.y());
    let across = a.clip_line(Point2::new(0.0, y), Vec2::new(1.0, 0.0));
    let widest = across
        .into_iter()
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
        .unwrap_or((lo.x(), hi.x()));
    Some(Point2::new(0.5 * (widest.0 + widest.1), y))
}

/// The section at `z`, or when it does not close the first one that does
/// a little above it, by up to half the machining tolerance `tol`: a level
/// cut against it goes at most that deep into the part. `None` when none
/// closes (#43).
fn section_near(sectioner: &Sectioner, z: f64, tol: f64) -> Option<Section> {
    [0.0, 0.125, 0.25, 0.5]
        .iter()
        .find_map(|k| sectioner.section(z + k * tol).ok())
}

/// The part of a section in the rectangle from `lo` to `hi`, and the pieces
/// that come near it.
fn cropped(s: Section, lo: Point2, hi: Point2) -> Section {
    let meets = |p: &Piece| {
        let mut it = p
            .segs
            .iter()
            .flat_map(|s| (0..=4).map(move |k| s.point_at(0.25 * k as f64)));
        let Some(q) = it.next() else { return false };
        let (mut a, mut b) = (q, q);
        for q in it {
            a = Point2::new(a.x().min(q.x()), a.y().min(q.y()));
            b = Point2::new(b.x().max(q.x()), b.y().max(q.y()));
        }
        // An arc bulges beyond five points on it by less than its box again.
        let by = 0.5 * (b - a).length();
        a.x() - by <= hi.x() && b.x() + by >= lo.x() && a.y() - by <= hi.y() && b.y() + by >= lo.y()
    };
    let window = Region2::rect(lo.x(), lo.y(), hi.x(), hi.y());
    Section {
        region: s.region.intersect(&window),
        pieces: s.pieces.into_iter().filter(|(p, _)| meets(p)).collect(),
    }
}

/// For a height `z` where the section of the part does not close: a height
/// less than the tolerance below it where it does, and the section there, if
/// a tool of radius `r` has no room in `region` that this takes away.
///
/// What the part has above `z` is in the section below it too, or in what
/// hangs over between the two, so a level at `z` that keeps clear of both goes
/// nowhere too deep. It loses the places that the part has at the lower height
/// only. The lowest line of a channel is the common case: a plane that
/// touches it has no section that closes, and just above it the channel is
/// still narrower than any tool. Such a level needs no other in its place.
fn just_below(
    sectioner: &Sectioner,
    z: f64,
    region: &Region2,
    r: f64,
    tol: f64,
) -> Option<(f64, Section)> {
    let (q, low) = [0.125, 0.25, 0.5, 0.9]
        .iter()
        .map(|k| z - k * tol)
        .find_map(|q| Some((q, sectioner.section(q).ok()?)))?;
    // A level at `z` keeps clear of the part at every height above it, so its
    // room is in the room there: this is all that can be lost, and more.
    let high = [1.0, 2.0, 4.0, 8.0, 16.0]
        .iter()
        .find_map(|k| sectioner.section(z + k * tol).ok())?;
    let room = |s: &Section| region.subtract(&s.region.offset(r));
    let lost = room(&high).subtract(&room(&low)).offset(-tol);
    lost.is_empty().then_some((q, low))
}

fn not_from_above() -> Diagnostic {
    Diagnostic::error(
        "param.geometry.drive_faces.not_from_above",
        "none of the picked faces can be seen from above, so there is no area to clear. Pick a \
         floor, a slope or a rounded face, not an upright wall or the underside of the part. To \
         clear the stock over the whole part, pick nothing",
    )
    .at("geometry.drive_faces")
}

/// The clearing method, the step-down and whether flats add levels.
fn method(
    p: &ResolvedParams,
    kind: ToolpathTypeId,
    r: f64,
    d: f64,
) -> Result<(Method, Option<f64>, bool), CamError> {
    if let Some(a) = p.optimised_load_3d() {
        let params = OlParams {
            min_radius: a.min_cutting_radius,
            climb: a.direction == CutDirection::Climb,
            sag: 0.25 * p.passes.machining_tolerance.max(1e-4),
            ..OlParams::new(r, a.optimal_load)
        };
        return Ok((
            Method::OptimisedLoad {
                params,
                fine: a.fine_step_down,
            },
            a.step_down,
            a.flat_detection,
        ));
    }
    if let Some(pk) = p.pocket_3d() {
        return Ok((
            Method::Pocket {
                pk: pk.pocket.clone(),
                stepover: pk.pocket.stepover.unwrap_or(0.4 * d),
            },
            pk.pocket.step_down,
            pk.flat_detection,
        ));
    }
    Err(CamError::Unavailable(format!(
        "{kind} is not a 3-D roughing type"
    )))
}

/// The levels in cutting order (D15b §4): even levels and flat levels top
/// down; fine levels between two main levels after the lower one. `flats` are
/// the faces whose flats add levels.
#[allow(clippy::too_many_arguments)]
fn layout(
    p: &ResolvedParams,
    top: f64,
    bottom: f64,
    step: Option<f64>,
    flats: &[(&BrepBody, u32)],
    method: &Method,
    tol: f64,
) -> Vec<Level> {
    let sta = p.passes.stock_to_leave_axial;
    let mut main = levels(top, bottom, step, None);
    for &(body, fi) in flats {
        let f = &body.faces[fi as usize];
        let s = &body.surfaces[f.surface as usize];
        if !is_horizontal_plane(s) {
            continue;
        }
        let Surface::Plane { frame } = s else {
            continue;
        };
        // Upward-facing flats only: floors and shelves.
        let up = (frame.z.get().z() > 0.0) == f.same_sense;
        let z = face_z_range(body, fi, tol).hi + sta;
        if up && z > bottom + 1e-9 && z < top - 1e-9 {
            main.push(z);
        }
    }
    main.sort_by(|a, b| b.total_cmp(a));
    main.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let fine = match method {
        Method::OptimisedLoad { fine: Some(f), .. } => Some(*f),
        _ => None,
    };
    let mut out = Vec::new();
    for (i, &z) in main.iter().enumerate() {
        let from = if i == 0 { top } else { main[i - 1] };
        out.push(Level {
            z,
            from,
            fine: false,
            clear_of: z,
        });
        if let (Some(f), true) = (fine, i > 0) {
            let upper = main[i - 1];
            for zf in levels(upper, z, Some(f), None) {
                if zf > z + 1e-9 {
                    out.push(Level {
                        z: zf,
                        from: upper,
                        fine: true,
                        clear_of: zf,
                    });
                }
            }
        }
    }
    out
}

/// How far from a level whose section does not close another one is looked
/// for, as parts of the way to the next level.
const BESIDE: [f64; 5] = [0.03125, 0.0625, 0.125, 0.25, 0.5];

/// The levels `lv` with others in the place of those where the section of the
/// part does not close, and what to say about them: at which heights it does
/// not, and what is cut and left there. Leaving such a level out
/// would make the next one cut through two steps at once (#208).
///
/// The nearest height above it and the nearest below it that close are cut
/// instead. Where more than a step is still between two levels, others are
/// put there that keep clear of all that the lower one keeps clear of: the
/// part has nothing above that one outside it. Below the last level that
/// closes nothing is cut.
fn close_levels(
    lv: &[Level],
    top: f64,
    step: Option<f64>,
    mut closes: impl FnMut(f64) -> bool,
) -> (Vec<Level>, Option<String>) {
    let mut open: Vec<f64> = lv.iter().map(|l| l.z).filter(|&z| !closes(z)).collect();
    if open.is_empty() {
        return (lv.to_vec(), None);
    }
    open.sort_by(|a, b| b.total_cmp(a));
    let main: Vec<f64> = lv.iter().filter(|l| !l.fine).map(|l| l.z).collect();
    let (mut cut, mut beside) = (Vec::new(), Vec::new());
    for (i, &z) in main.iter().enumerate() {
        if closes(z) {
            cut.push(z);
            continue;
        }
        let upper = if i == 0 { top } else { main[i - 1] };
        for next in std::iter::once(upper).chain(main.get(i + 1).copied()) {
            let near = BESIDE.iter().map(|k| z + k * (next - z));
            beside.extend(near.into_iter().find(|&q| closes(q)));
        }
    }
    let falling = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| b.total_cmp(a));
        v.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    };
    falling(&mut beside);
    cut.extend(&beside);
    falling(&mut cut);
    let mut out = Vec::new();
    // Heights between which the levels are those of the lower one.
    let mut filled = Vec::new();
    let mut above = top;
    for &z in &cut {
        let n = step.map_or(1.0, |s| ((above - z) / s - 1e-6).ceil().max(1.0)) as usize;
        let mut from = above;
        for k in 1..=n {
            let q = if k == n {
                z
            } else {
                above + (z - above) * k as f64 / n as f64
            };
            out.push(Level {
                z: q,
                from,
                fine: false,
                clear_of: z,
            });
            from = q;
        }
        if n > 1 {
            filled.push((above, z));
        } else {
            // The fine ones between the two, after the lower one.
            let fine = lv
                .iter()
                .filter(|l| l.fine && l.z > z + 1e-9 && l.z < above - 1e-9 && closes(l.z));
            out.extend(fine.map(|l| Level { from: above, ..*l }));
        }
        above = z;
    }
    let list = |v: &[f64]| {
        let v: Vec<String> = v.iter().map(|z| format!("{z:.3}")).collect();
        v.join(", ")
    };
    let mut told = list(&open);
    if !beside.is_empty() {
        told += &format!("; levels at Z {} are cut in their place", list(&beside));
    }
    if lv.iter().any(|l| l.fine && open.contains(&l.z)) {
        told += "; a fine level there is left out";
    }
    for (a, z) in filled {
        told += &format!(
            "; between Z {a:.3} and Z {z:.3} only what the level at Z {z:.3} cuts too is cut, and \
             the rest is left there"
        );
    }
    let last = main.last().copied().unwrap_or(above);
    if above > last + 1e-9 {
        told += &format!("; nothing is cut below Z {above:.3}");
    }
    (out, Some(told))
}

/// The section grown into the region the tool centre must avoid. Drive
/// faces get `stock_to_leave`; check faces none (D15b §9, decision 6). `s`
/// holds the part above the level, `own` its section there: what hangs
/// beyond the section gets `stock_to_leave` whichever its faces are, and no
/// less than none.
#[allow(clippy::too_many_arguments)]
fn grown(
    s: &Section,
    own: &Region2,
    r: f64,
    stl: f64,
    drive: &BTreeSet<String>,
    excluded: &BTreeSet<String>,
    has_check: bool,
    tol: f64,
) -> Region2 {
    let all_drive = !has_check
        && s.pieces
            .iter()
            .all(|(_, id)| drive.contains(id) || excluded.contains(id));
    if all_drive || stl == 0.0 {
        return s.region.offset(r + stl);
    }
    let base = s.region.offset(r + stl.min(0.0));
    let (extra, which): (f64, bool) = if stl > 0.0 {
        (r + stl, true)
    } else {
        (r, false)
    };
    let bands: Vec<Region2> = s
        .pieces
        .iter()
        .filter(|(_, id)| drive.contains(id) == which)
        .map(|(pc, _)| swept_piece(pc, extra))
        .collect();
    let near = base.union(&union_all(bands));
    let hanging = beyond(&s.region, own, tol).unwrap_or_else(|e| e.raise());
    if hanging.is_empty() {
        return near;
    }
    // Where it runs beside the section it is full of slits (#237).
    let hanging = without_slits(&hanging, SLIT).unwrap_or_else(|e| e.raise());
    near.union(&hanging.offset(r + stl.max(0.0)))
}

/// The region within `w` of a piece (arcs as chords, grown by their
/// sagitta so nothing within `w` is missed).
fn swept_piece(p: &Piece, w: f64) -> Region2 {
    let mut parts = Vec::new();
    for s in &p.segs {
        let path = Path2::open(vec![*s]);
        let n = (s.length() / (0.25 * w).max(1e-3)).ceil().clamp(1.0, 256.0) as usize;
        let len = path.length();
        let pts: Vec<_> = (0..=n)
            .map(|k| path.at(len * k as f64 / n as f64).0)
            .collect();
        for q in pts.windows(2) {
            parts.push(stadium(q[0], q[1], w * 1.01));
        }
    }
    union_all(parts)
}

/// Adds the cuts of one optimised-load area plan at level `l`.
fn emit_plan(plan: &AreaPlan, l: &Level, turn: Turn, cuts: &mut Vec<Cut>) {
    if let Some((path, s)) = &plan.entry {
        cuts.push(Cut {
            area: Some(*s),
            lead_room: LeadRoom::Cleared(plan.whole),
            ..Cut::flat(path.clone(), l.z, turn, l.from)
        });
    }
    for (path, s) in &plan.passes {
        cuts.push(Cut {
            area: Some(*s),
            lead_room: LeadRoom::Cleared(plan.whole),
            ..Cut::flat(path.clone(), l.z, turn, l.z)
        });
    }
    let mut prev_end = cuts.last().map(|c| c.path.end());
    for (path, s) in &plan.finish {
        let mut path = path.clone();
        if path.closed
            && let Some(q) = prev_end
        {
            path = path.rotated(path.closest(q).0, 1e-9);
        }
        prev_end = Some(path.end());
        cuts.push(Cut {
            area: Some(*s),
            lead_room: LeadRoom::Cleared(plan.whole),
            ..Cut::flat(path, l.z, turn, l.z)
        });
    }
}
