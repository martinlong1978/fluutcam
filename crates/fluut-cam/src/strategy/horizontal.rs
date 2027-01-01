// SPDX-License-Identifier: MIT OR Apache-2.0

//! `horizontal` (D09 §4.5, D15b §5.2): finishes the flat faces only.
//! Finishing type.
//!
//! Flats are the planar drive faces facing +Z with Z in [bottom, top];
//! flats at equal Z are cleared together. The area of a flat is its face
//! region offset by −R (the tool stays on the flat), limited to where the
//! tool can reach the flat's height without touching anything else: the
//! waterline just above the flat with the cutter grown by the stock to
//! leave ([`crate::waterline`]), which keeps R + stock from vertical walls
//! and is exact for sloped ones. Each area is cleared at the flat's Z plus
//! the axial stock with offset rings (outside in) or a raster, as
//! `pocket_2d`, and linked with the 2-D linker.
//!
//! Where the part is lower beside a flat, the edge is open (#238): the tool
//! goes past it as far as it takes to cut the flat clean
//! ([`super::open_edges`]). What it may reach is found in the same way.

use super::contour::{lift, places, pocket_missed, waterline_grow};
use super::depths::{Pocket, level_within};
use super::open_edges::{Cutter, Ground, centres, closed, grounds, ribs};
use super::pocket_2d::has_face;
use crate::drive::{areas, flat_region, is_horizontal_plane, picks};
use crate::floors::{Floor, Lower, join_lower};
use crate::follow::{setup, setup_off};
use crate::layout::{layout_even, layout_fixed};
use crate::link::{Cut, LinkCx, StockFloor, Turn, link_over};
use crate::moves::finish;
use crate::path2::Path2;
use crate::region::{Inside, Loop2, Region2, Seg2};
use crate::scallop::is_mesh;
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, tag};
use crate::waterline::{Closely, Waterline};
use fluut_geom::{Interval, Point2, Point3, Surface, Vec2};
use fluut_model::Diagnostic;
use fluut_model::params::{Sel, ToolpathTypeId};
use fluut_model::resolve::{CutDirection, PassLayout, Pattern, ResolvedParams};
use fluut_path::ToolpathResult;
use fluut_topo::BrepBody;

#[derive(Debug)]
pub struct Horizontal;

/// Safety cap on rings per area.
const MAX_RINGS: usize = 10_000;

impl ToolpathType for Horizontal {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Horizontal
    }

    fn role(&self) -> Role {
        Role::Finish
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let mut st = setup(input, "horizontal")?;
        let Some(hz) = st.params.horizontal().cloned() else {
            return Err(CamError::Unavailable("not a horizontal toolpath".into()));
        };
        let g = input.geometry;
        let tol = st.params.passes.machining_tolerance;
        let h = st.heights;
        let tool = input.tool;
        let r = tool.radius();
        let stl = st.params.passes.stock_to_leave;
        let axial = st.params.passes.stock_to_leave_axial;
        let stepover = st.stepover(input, None, hz.stepover)?;
        if st.drive.iter().any(|d| is_mesh(d.0)) {
            st.diags.push(
                Diagnostic::warning(
                    "param.horizontal.drive_faces.mesh",
                    "the drive faces are a mesh: flats are found by the mesh heuristic",
                )
                .at("geometry.drive_faces"),
            );
        }
        // Flats: planar drive faces facing +Z within [bottom, top], grouped
        // by Z (highest first). A region of a mesh that is not flat can
        // still hold flat triangles, as the top of a dome.
        let ztol = g.tol_model().max(1e-6);
        let mut flats: Vec<(f64, Vec<Part>)> = Vec::new();
        for pick in st
            .drive
            .chunk_by(|a, b| std::ptr::eq(a.0, b.0) && a.2 == b.2)
        {
            let b = pick[0].0;
            let faces: Vec<u32> = pick.iter().map(|x| x.1).collect();
            let whole = b
                .pick_face(b.pick_id(faces[0]))
                .and_then(|p| b.pick_surface(&p));
            match whole {
                Some((s, sense)) => {
                    if !faces_up(&s, sense) {
                        continue;
                    }
                    // The top of the flat's edges, not its plane (`flat_z`):
                    // edges a little above the plane (a model gap) would hold
                    // a flat tool up within R of them, and the walls would
                    // cover the flat.
                    let top = |&f: &u32| crate::geometry::face_z_range(b, f, 1e-3).hi;
                    let z = faces.iter().map(top).fold(f64::NEG_INFINITY, f64::max);
                    add_flat(&mut flats, z, ztol, b, &faces);
                }
                None => {
                    for &f in &faces {
                        let face = &b.faces[f as usize];
                        if faces_up(&b.surfaces[face.surface as usize], face.same_sense) {
                            let z = crate::geometry::face_z_range(b, f, 1e-3).hi;
                            add_flat(&mut flats, z, ztol, b, &[f]);
                        }
                    }
                }
            }
        }
        flats.retain(|(z, _)| *z >= h.bottom - ztol && *z <= h.top + ztol);
        flats.sort_by(|a, b| b.0.total_cmp(&a.0));
        if flats.is_empty() {
            st.diags.push(Diagnostic::warning(
                "cam.horizontal.no_flats",
                "there are no flat faces in the selection between bottom and top",
            ));
        }
        let region = st.region(input, waterline_grow(&st, input))?;
        // Steps: the seed lines, the flats' levels, the search for what the
        // lines miss at each, then the linking.
        let levels = 2 * flats.len() as u64;
        let steps = input.steps(Waterline::seed_lines(&region, 0.5 * r) + levels + 1);
        let wl = Waterline::new(&st.q, &region, tol, 0.5 * r, 0.5 * r, Some(&steps));
        let climb = hz.direction == CutDirection::Climb;
        let turn = if climb { Turn::Left } else { Turn::Right };
        let orient = |p: Path2| if climb { p } else { p.reversed() };
        let mut safe: Vec<Region2> = Vec::new();
        let mut cuts: Vec<Cut> = Vec::new();
        let mut prev_end: Option<Point2> = None;
        // A flat whose edges do not close is left out: a gap can be in the
        // foot of an island.
        let mut open: Vec<Point3> = Vec::new();
        let regions: Vec<Region2> = flats
            .iter()
            .map(|(_, parts)| {
                parts.iter().fold(Region2::empty(), |flat, part| {
                    match flat_region(part.body, &part.faces, tol / 4.0, g.tol_model().max(1e-5)) {
                        Ok((f, _)) if flat.is_empty() => f,
                        Ok((f, _)) => flat.union(&f),
                        Err(at) => {
                            open.push(at);
                            flat
                        }
                    }
                })
            })
            .collect();
        let mut floors: Vec<Floor> = (regions.into_iter().zip(&flats))
            .map(|(f, (z, _))| Floor::flat(f, Interval { lo: *z, hi: *z }))
            .collect();
        if st.params.geometry.open_edges {
            let told = with_lower(input, &st.params, &mut floors, tol);
            st.diags.extend(told.map_err(CamError::Invalid)?);
        }
        let pockets: Vec<Pocket> = (floors.iter())
            .map(|f| Pocket {
                steps: vec![(f.top, f.region.clone())],
            })
            .collect();
        let mut beside: Vec<Vec<Ground>> = pockets.iter().map(|_| Vec::new()).collect();
        if st.params.geometry.open_edges {
            let reach = r + stl.max(0.0);
            match grounds(input, &pockets, &floors, false, |f| f.top, reach, tol) {
                Ok(g) => beside = g,
                Err(why) => st.diags.push(closed(&why)),
            }
        }
        // Where the tool stays on each flat, and where it goes past its edges.
        let on_flat: Vec<Region2> = floors
            .iter()
            .map(|f| f.region.offset(-r).intersect(&region))
            .collect();
        let cutter = Cutter::of(tool, stepover, stl);
        let zone = |c: Region2| c.intersect(&region);
        // The walls on the flat are traced below, closer than the ground is
        // known: a gap as wide as the tool must not shut here.
        let past: Vec<Option<Region2>> = (pockets.iter().zip(&beside).zip(&on_flat))
            .map(|((k, g), on)| {
                let c = centres(k, g, cutter, &zone, tol).swap_remove(0);
                c.open.map(|_| c.all.union(on))
            })
            .collect();
        let inner: Vec<&Region2> = (past.iter().zip(&on_flat))
            .map(|(p, f)| p.as_ref().unwrap_or(f))
            .collect();
        let closely = Closely {
            bumps: true,
            beside: r / 32.0,
            alone: r / 32.0,
        };
        let find = |wl: &Waterline, at: &[usize], stl: f64, inner: &[&Region2]| -> Vec<Areas> {
            let zs: Vec<f64> = at.iter().map(|&i| flats[i].0 + stl).collect();
            let walls = wl.levels(&zs);
            at.iter()
                .zip(zs)
                .zip(walls)
                .map(|((&i, z), walls)| {
                    let mut walls = [walls];
                    let unsure = wl.seek(&[z], &mut walls, inner[i], closely, 1);
                    let reach = wl.reach(&walls[0], z);
                    let mut lost: Vec<Point2> = Vec::new();
                    if reach.region.is_empty() {
                        lost.extend(reach.places());
                    }
                    let mut good = areas(&inner[i].intersect(&reach.region));
                    good.retain(|a| {
                        let bump = || {
                            let near = |p: Point2| {
                                a.contains(p) != Inside::Out || a.boundary_distance(p) <= tol
                            };
                            unsure.iter().find(|s| s.bump && near(s.p)).map(|s| s.p)
                        };
                        let bad = (reach.broken_in(a, tol))
                            .or_else(bump)
                            .or_else(|| wl.material_in(a, z));
                        lost.extend(bad);
                        bad.is_none()
                    });
                    let mut missed: Vec<Point2> = (unsure.iter())
                        .filter(|s| !s.bump && !good.iter().any(|a| a.contains(s.p) != Inside::Out))
                        .map(|s| s.p)
                        .collect();
                    missed.extend(
                        areas(inner[i])
                            .iter()
                            .filter_map(|a| wl.room_left(a, z, &good, &[&lost, &missed]))
                            .collect::<Vec<_>>(),
                    );
                    let at = |v: Vec<Point2>| v.iter().map(|p| lift(*p, flats[i].0)).collect();
                    Areas {
                        good,
                        lost: at(lost),
                        missed: at(missed),
                    }
                })
                .collect()
        };
        let all: Vec<usize> = (0..flats.len()).collect();
        let mut found = find(&wl, &all, stl, &inner);
        // Where a gap is as wide as the tool to a micron, one trace can go
        // through and the next turn back. A little further off the walls
        // there is no gap.
        for k in [0.25, 0.5] {
            let again: Vec<usize> = all
                .iter()
                .copied()
                .filter(|&i| !found[i].lost.is_empty())
                .collect();
            if again.is_empty() {
                break;
            }
            let off = setup_off(input, "horizontal", k * tol)?;
            let wl = Waterline::new(&off.q, &region, tol, 0.5 * r, 0.5 * r, Some(&steps));
            for (i, new) in again.iter().zip(find(&wl, &again, stl + k * tol, &inner)) {
                if new.lost.is_empty() {
                    found[*i] = new;
                }
            }
        }
        // Better no more than the flat itself than nothing.
        let again: Vec<usize> = (all.iter().copied())
            .filter(|&i| past[i].is_some() && !found[i].lost.is_empty())
            .collect();
        if !again.is_empty() {
            let on_flat: Vec<&Region2> = on_flat.iter().collect();
            for (i, new) in again.iter().zip(find(&wl, &again, stl, &on_flat)) {
                if new.lost.len() < found[*i].lost.len() {
                    found[*i] = new;
                }
            }
        }
        if input.in_process.is_some() {
            let swept = |f: &Areas| {
                let all = f.good.iter().flat_map(|a| a.loops.iter().cloned());
                let all = Region2 {
                    loops: all.collect(),
                };
                vec![all.offset(r)]
            };
            let swept: Vec<Vec<Region2>> = found.iter().map(swept).collect();
            let has = |id: &str| {
                let whole = st.params.geometry.drive_faces.is_empty();
                has_face(&st.params, id) || (whole && is_flat(input, id))
            };
            let told = ribs(input, &pockets, &beside, &swept, &has, tol);
            st.diags.extend(told);
        }
        let mut left_out: Vec<Point3> = Vec::new();
        let mut missed: Vec<Point3> = Vec::new();
        for ((z, _), found) in flats.iter().zip(found) {
            steps.check();
            let zc = z + axial;
            left_out.extend(found.lost);
            missed.extend(found.missed);
            for a in found.good {
                let ai = safe.len();
                let mut paths: Vec<Path2> = match hz.pattern {
                    Pattern::Offset => offset_rings(&a, stepover, tol, input.monitor)
                        .iter()
                        .flatten()
                        .map(|l| orient(Path2::from_loop(l)))
                        .collect(),
                    Pattern::Raster => raster(
                        &a,
                        hz.pass_angle_deg,
                        stepover,
                        st.params.passes.pass_layout,
                        tol,
                        input.monitor,
                    )
                    .into_iter()
                    .chain(a.loops.iter().map(|l| orient(Path2::from_loop(l))))
                    .collect(),
                };
                for path in &mut paths {
                    if path.closed
                        && let Some(q) = prev_end
                    {
                        *path = path.rotated(path.closest(q).0, 1e-9);
                    }
                    prev_end = Some(path.end());
                    cuts.push(Cut {
                        area: Some(ai),
                        ..Cut::flat(path.clone(), zc, turn, zc)
                    });
                }
                safe.push(a);
            }
        }
        let p = &st.params;
        let mut diags = std::mem::take(&mut st.diags);
        if !open.is_empty() {
            diags.push(Diagnostic::warning(
                "cam.horizontal.flat_open",
                format!(
                    "the edges of a flat do not close, so what stands on it is not known, and it \
                     is left out: {}",
                    places(&open)
                ),
            ));
        }
        if !left_out.is_empty() {
            diags.push(Diagnostic::warning(
                "cam.horizontal.outline_lost",
                format!(
                    "the outline of the walls on a flat could not be followed, and that part of the \
                     flat is left out: {}",
                    places(&left_out)
                ),
            ));
        }
        diags.extend(pocket_missed("horizontal", &missed));
        let cx = LinkCx {
            heights: h,
            material_top: input.env.stock_top.max(h.top),
            linking: &p.linking,
            tool_diameter: tool.diameter,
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
            diagnostics: tag(diags, input.toolpath),
        })
    }
}

/// Whether the face `id` is a flat that faces up.
fn is_flat(input: &StrategyInput, id: &str) -> bool {
    let face = input.geometry.face(id);
    face.and_then(|(b, p)| b.pick_surface(&p).map(|(s, sense)| faces_up(&s, sense)))
        .unwrap_or(false)
}

/// Adds the lower faces that are picked one by one beside `floors` to them.
/// Other faces that are not flat have nothing to cut here; the messages are
/// about those that touch a flat and reach above it.
fn with_lower(
    input: &StrategyInput,
    p: &ResolvedParams,
    floors: &mut [Floor],
    tol: f64,
) -> Result<Vec<Diagnostic>, Vec<Diagnostic>> {
    let field = "geometry.drive_faces";
    let sels: Vec<Sel> = (p.geometry.drive_faces.iter())
        .filter(|s| matches!(s, Sel::Face(_)))
        .cloned()
        .collect();
    let picked = picks(input.geometry, &sels, &p.geometry.excluded_faces, field);
    let mut lower = Vec::new();
    for f in picked.map_err(|d| vec![d])? {
        if (f.body.pick_surface(&f.pick)).is_some_and(|s| is_horizontal_plane(&s.0)) {
            continue;
        }
        // One that cannot be looked at from above is left alone.
        lower.extend(Lower::of(f.body, &f.pick, &f.id, tol / 4.0));
    }
    if lower.is_empty() {
        return Ok(Vec::new());
    }
    let wrong = join_lower(floors, &lower, level_within(input, p), tol / 4.0);
    let wrong = wrong.unwrap_or_else(|e| e.raise()).into_iter();
    Ok(wrong
        .filter(|d| d.code == "param.geometry.drive_faces.above_floor")
        .map(|d| Diagnostic::warning(&d.code, d.message).at(field))
        .collect())
}

/// What there is to cut of a flat.
struct Areas {
    /// Where the middle of the tool may go.
    good: Vec<Region2>,
    /// Places on outlines that are not whole, or where the outlines are
    /// wrong: nothing is known of an area with one, and it is left out.
    lost: Vec<Point3>,
    /// Places with room for the tool that are not in an area.
    missed: Vec<Point3>,
}

/// Faces of one body that make up a flat or a part of one: one face of an
/// exact body, or triangles of a mesh.
struct Part<'a> {
    body: &'a BrepBody,
    faces: Vec<u32>,
}

/// Adds flat `faces` of `body` to the flats at `z`. The triangles of a mesh
/// go in one part, whose outline is taken once.
fn add_flat<'a>(
    flats: &mut Vec<(f64, Vec<Part<'a>>)>,
    z: f64,
    ztol: f64,
    body: &'a BrepBody,
    faces: &[u32],
) {
    let i = match flats.iter().position(|(fz, _)| (fz - z).abs() <= ztol) {
        // At the higher of the two: neither is cut into, nor taken for a wall.
        Some(i) => {
            flats[i].0 = flats[i].0.max(z);
            i
        }
        None => {
            flats.push((z, Vec::new()));
            flats.len() - 1
        }
    };
    let parts = &mut flats[i].1;
    match parts
        .iter_mut()
        .find(|p| body.from_mesh && std::ptr::eq(p.body, body))
    {
        Some(p) => p.faces.extend(faces),
        None => parts.push(Part {
            body,
            faces: faces.to_vec(),
        }),
    }
}

/// Whether a surface is a horizontal plane that faces +Z.
fn faces_up(s: &Surface, same_sense: bool) -> bool {
    let sign = if same_sense { 1.0 } else { -1.0 };
    matches!(s, Surface::Plane { frame } if frame.z.get().z() * sign > 0.0)
        && is_horizontal_plane(s)
}

/// Zig-zag raster lines across `a` at `angle_deg` (D15 §4.1).
fn raster(
    a: &Region2,
    angle_deg: f64,
    s: f64,
    layout: PassLayout,
    tol: f64,
    mon: Option<&dyn crate::Monitor>,
) -> Vec<Path2> {
    let (sn, cs) = libm::sincos(angle_deg.to_radians());
    let u = Vec2::new(cs, sn);
    let n = Vec2::new(-sn, cs);
    let (lo, hi) = a.support(n);
    let pos = match layout {
        PassLayout::Even => layout_even(lo, hi, s),
        PassLayout::FixedFromEdge => layout_fixed(lo, hi, s),
    };
    let mut out = Vec::new();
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
        out.extend(lines);
    }
    out
}

/// Offset rings of the tool-centre region `a`, outermost first, with the
/// half-step rings where a part runs out between two rings (as
/// `pocket_2d`, D09 §2.2).
fn offset_rings(
    a: &Region2,
    s: f64,
    tol: f64,
    mon: Option<&dyn crate::Monitor>,
) -> Vec<Vec<Loop2>> {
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
        let extra: Vec<Loop2> = half
            .loops
            .iter()
            .filter(|l| {
                l.segs()
                    .any(|sg| left.contains(sg.point_at(0.5)) != Inside::Out)
            })
            .cloned()
            .collect();
        if !extra.is_empty() {
            out.push(extra);
        }
    }
    out
}
