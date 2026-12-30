// SPDX-License-Identifier: MIT OR Apache-2.0

//! `contour_2d` (D09 §2.4, D15 §3, D19 §4.4): profiles along drive chains at
//! one or more depths, with finishing and spring passes, a last pass, a skin,
//! compensation and tabs. What a curve holds is cut before the curve itself
//! (see [`super::profiles`]).

use super::depths::{Depth, bottom_at, by_level, uneven};
use super::profiles::{self, Nesting, Parts};
use crate::chain::{Chain, Piece, chain_pieces, crossing};
use crate::control;
use crate::copies::{Use, distinct};
use crate::drive::{curve_pieces, wall_pieces};
use crate::geometry::SetupGeometry;
use crate::gouge::{self, Own};
use crate::layout::levels;
use crate::leads::{Model, Tab};
use crate::link::{Cut, LeadRoom, LinkCx, StockFloor, Turn, link_over, tool_normal};
use crate::moves::finish;
use crate::path2::Path2;
use crate::region::{Region2, RegionOp, Seg2, guard};
use crate::toolpath::{CamError, Generated, Near, Role, StrategyInput, ToolpathType, prepare, tag};
use cavalier_contours::polyline::{PlineCreation, PlineSource, PlineSourceMut, Polyline};
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{
    Compensation, Contour2d as Params, CutDirection, GeometryGroup, Order, Side, TabMode, resolve,
};
use fluut_path::{CompSide, ToolpathResult};

#[derive(Debug)]
pub struct Contour2d;

/// The selection Z range of chains, for the `selection` height reference.
pub(crate) fn selection_z(chains: &[Chain]) -> Option<(f64, f64)> {
    chains.iter().fold(None, |acc, c| {
        Some(match acc {
            None => (c.z.lo, c.z.hi),
            Some((lo, hi)) => (f64::min(lo, c.z.lo), f64::max(hi, c.z.hi)),
        })
    })
}

/// The picked curves and the picked walls, as they are before they are joined.
pub(crate) fn drive_pieces(
    g: &SetupGeometry,
    geo: &GeometryGroup,
    tol: f64,
) -> Result<Vec<Piece>, Diagnostic> {
    let mut pieces = curve_pieces(g, &geo.drive_curves, tol / 4.0, "geometry.drive_curves")?;
    pieces.extend(wall_pieces(
        g,
        &geo.drive_faces,
        &geo.excluded_faces,
        tol / 4.0,
    )?);
    Ok(pieces)
}

impl ToolpathType for Contour2d {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Contour2d
    }

    fn role(&self) -> Role {
        Role::Finish
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let tp = input.toolpath;
        let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
        let r0 = resolve(&tp.params, input.tool, input.material);
        let tol = r0.passes.machining_tolerance.max(1e-4);
        let g = input.geometry;
        let pieces = drive_pieces(g, &r0.geometry, tol).map_err(|d| fail(vec![d]))?;
        let chains = chain_pieces(pieces, g.tol_model().max(1e-5));
        let chains = distinct(chains, 0.5 * tol, Use::Follow).chains;
        let prep = prepare(input, selection_z(&chains)).map_err(|e| match e {
            CamError::Invalid(d) => fail(d),
            e => e,
        })?;
        let mut diags = prep.warnings;
        let Some(c) = prep.params.contour().cloned() else {
            return Err(CamError::Unavailable("not a contour_2d toolpath".into()));
        };
        let mut errors = Vec::new();
        if chains.is_empty() {
            errors.push(Diagnostic::error(
                "cam.geometry.drive.empty",
                "the drive selection gives no curves to profile",
            ));
        }
        for ch in &chains {
            if ch.self_intersects() {
                errors.push(Diagnostic::error(
                    "cam.geometry.chain_self_intersects",
                    "a drive chain intersects itself",
                ));
            }
        }
        let auto = c.side == Some(Side::Auto);
        if auto && chains.iter().any(|ch| !ch.path.closed) {
            errors.push(
                Diagnostic::error(
                    "param.contour_2d.side.closure",
                    "the side `auto` needs closed curves: for an open one set `left`, `right` \
                     or `on`",
                )
                .at("passes.side"),
            );
        }
        // Which side is the part is not known where two curves cross.
        if auto && errors.is_empty() {
            errors.extend(crossing(&chains, tol));
        }
        let nesting = Nesting::of(&chains);
        let sides: Vec<Side> = (chains.iter())
            .zip(&nesting.depth)
            .map(|(ch, &depth)| side_of(&c, ch, depth))
            .collect();
        for (ch, side) in chains.iter().zip(&sides) {
            let wrong = if ch.path.closed {
                matches!(side, Side::Left | Side::Right)
            } else {
                matches!(side, Side::Inside | Side::Outside)
            };
            if wrong && !auto {
                errors.push(
                    Diagnostic::error(
                        "param.contour_2d.side.closure",
                        "inside and outside need closed chains; left and right need open ones",
                    )
                    .at("passes.side"),
                );
            }
        }
        if !c.start_points.is_empty() && chains.iter().all(|ch| !ch.path.closed) {
            diags.push(
                Diagnostic::warning(
                    "param.contour_2d.start_point.open",
                    "the start points are ignored: every chain is open",
                )
                .at("passes.start_points"),
            );
        }
        if !errors.is_empty() {
            diags.extend(errors);
            return Err(fail(diags));
        }
        let p = &prep.params;
        let h = prep.heights;
        let d = input.tool.diameter;
        let r = input.tool.radius();
        let stl = p.passes.stock_to_leave;
        let base = match c.compensation {
            Compensation::Control => stl,
            _ => r + stl,
        };
        // Every chain goes down to its own bottom height, which a sloping or
        // stepped one does not give.
        let curves = curve_pieces(
            g,
            &r0.geometry.drive_curves,
            tol / 4.0,
            "geometry.drive_curves",
        )
        .map_err(|d| fail(vec![d]))?;
        let walls = wall_pieces(
            g,
            &r0.geometry.drive_faces,
            &r0.geometry.excluded_faces,
            tol / 4.0,
        )
        .map_err(|d| fail(vec![d]))?;
        errors.extend(uneven(input, p, Depth::Bottom, &chains, &curves, &walls));
        let mut bottoms = Vec::new();
        for ch in &chains {
            match bottom_at(input, p, ch.z, h.top, "a chain") {
                Ok(z) => bottoms.push(z),
                Err(d) => errors.push(d),
            }
        }
        if !errors.is_empty() {
            diags.extend(errors);
            return Err(fail(diags));
        }
        // The underside of the stock, which lies on the table.
        let underside = input.stock.map(|b| b.min.z());
        // Where the passes end, and where the last pass ends: a skin stays
        // above the underside, unless the last pass cuts it off.
        let deep: Vec<f64> = bottoms
            .iter()
            .map(|z| z + p.passes.stock_to_leave_axial)
            .collect();
        let shallow: Vec<f64> = bottoms
            .iter()
            .zip(&deep)
            .map(|(z, &deep)| match c.skin {
                skin if skin > 0.0 => deep.max(underside.unwrap_or(*z) + skin),
                _ => deep,
            })
            .collect();
        let lays: Vec<Vec<f64>> = shallow
            .iter()
            .map(|&bottom| {
                let count = c.depth_count.map(|n| n.max(1) as usize);
                levels(h.top, bottom, c.step_down, count)
            })
            .collect();
        let n_fin = c.finishing_pass_count.clamp(0, 10) as usize;
        let spring = c.spring_pass_count.clamp(0, 5) as usize;
        let cuts_skin = c.skin > 0.0 && c.skin_cut_off;
        let start_points: Vec<Point2> = c.start_points.iter().map(|&q| input.point_xy(q)).collect();
        let tab_on = c.tabs.mode != TabMode::Off;
        let tab_slope = libm::tan(c.tabs.ramp_angle_deg.to_radians());
        // The height of a tab is what is left of the stock: a cut that goes
        // past the underside leaves nothing there.
        let tab_tops: Vec<f64> = bottoms
            .iter()
            .map(|&z| underside.map_or(z, |u| z.max(u)) + c.tabs.height)
            .collect();
        let mut tab_points = points_of_tabs(input, &c, &chains, d, &mut diags);
        // Offset paths per chain and finishing index (0 = final offset).
        // Steps: the offsets of each chain, its levels, the linking, then the check of the cuts.
        let steps = input
            .steps(lays.iter().map(|zs| zs.len() + 1).sum::<usize>() as u64 + 1 + gouge::STEPS);
        let mut plans = Vec::new();
        let (mut loose, mut loose_again) = (0usize, false);
        for (ci, ch) in chains.iter().enumerate() {
            steps.tick();
            let side = sides[ci];
            let allowance = match side {
                Side::On => 0.0,
                _ => c.last_pass_allowance,
            };
            let has_last = allowance > 0.0 || cuts_skin || c.last_pass_direction != c.direction;
            let at = |off: f64, dir: CutDirection, diags: &mut Vec<Diagnostic>| {
                let paths = offset_chain(ch, side, off, dir);
                if paths.is_empty() {
                    diags.push(Diagnostic::warning(
                        "cam.contour_2d.offset_empty",
                        format!(
                            "an offset of {off} mm vanishes: the chain is too small for the tool"
                        ),
                    ));
                }
                paths
            };
            let mut offs = Vec::new();
            for i in 0..=n_fin {
                let off = if side == Side::On {
                    0.0
                } else {
                    base + allowance + i as f64 * c.finishing_stepover
                };
                offs.push(at(off, c.direction, &mut diags));
                if side == Side::On {
                    break;
                }
            }
            let last = has_last.then(|| {
                let off = if side == Side::On { 0.0 } else { base };
                at(off, c.last_pass_direction, &mut diags)
            });
            let tabs = std::mem::take(&mut tab_points[ci]);
            let shortest = offs
                .iter()
                .chain(&last)
                .flatten()
                .map(|p| p.0.length())
                .fold(f64::INFINITY, f64::min);
            let tabs = match tabs {
                TabPoints::Placed(at) => at,
                TabPoints::None => Vec::new(),
                TabPoints::Spread(nominal) => {
                    let ramp = (tab_tops[ci] - bottoms[ci]).max(0.0) / tab_slope;
                    let room = c.tabs.width + d + 2.0 * ramp;
                    spread_tabs(
                        ch,
                        &nominal,
                        r + 0.5 * c.tabs.width,
                        room,
                        shortest,
                        &mut diags,
                    )
                }
            };
            // Whether what this curve holds comes free of the sheet.
            let nothing_left = side == Side::Inside && {
                let l = Region2 {
                    loops: vec![ch.ccw_loop()],
                };
                l.offset(-(2.0 * r + stl.max(0.0))).loops.is_empty()
            };
            let held = tab_on && !tabs.is_empty() && underside.is_some_and(|u| tab_tops[ci] > u);
            let through = |z: f64| underside.is_some_and(|u| z <= u + 1e-6);
            if ch.path.closed && !held && !nothing_left && offs.iter().any(|o| !o.is_empty()) {
                let in_passes = through(shallow[ci]);
                let in_last = has_last && through(if cuts_skin { deep[ci] } else { shallow[ci] });
                loose += usize::from(in_passes || in_last);
                let more = (side != Side::On && n_fin > 0) || has_last || spring > 0;
                loose_again |= (in_passes && more) || (in_last && spring > 0);
            }
            plans.push(Plan {
                offs,
                last,
                tabs,
                last_z: if cuts_skin { deep[ci] } else { shallow[ci] },
                start: None,
                allowance,
            });
        }
        for &q in &start_points {
            if let Some(i) = profiles::nearest(&chains, q, |ch| ch.path.closed)
                && plans[i].start.is_none()
            {
                plans[i].start = Some(q);
            }
        }
        if loose_again && input.on_sheet() {
            diags.push(
                Diagnostic::error(
                    "cam.contour_2d.last_pass_loose",
                    "a part comes free before the passes are done, and a later pass would cut \
                     it: use tabs or a skin, or leave out the finishing, spring and last passes",
                )
                .at("passes.tabs.mode"),
            );
        }
        if loose > 0 {
            let what = match loose {
                1 => "a part comes free: it has".into(),
                n => format!("{n} parts come free: they have"),
            };
            diags.push(Diagnostic::warning(
                "cam.contour_2d.part_loose",
                format!("{what} no tabs and no skin"),
            ));
        }
        if diags.iter().any(Diagnostic::is_error) {
            return Err(fail(diags));
        }
        let comp = |t: Turn| match c.compensation {
            Compensation::Computer => None,
            _ => Some(match t {
                Turn::Left => CompSide::Left,
                Turn::Right => CompSide::Right,
            }),
        };
        let tab_on = c.tabs.mode != TabMode::Off;
        let tab_slope = libm::tan(c.tabs.ramp_angle_deg.to_radians());
        let offset_by = (c.compensation == Compensation::Control).then_some(r);
        let mut cuts = Vec::new();
        let near = input.near();
        let mut prev_end: Option<Point2> = None;
        let mut overlap = false;
        // The passes of chain `ci` along `paths` at `z`, `by` farther off the
        // curve than the final offset.
        let mut put = |ci: usize,
                       paths: &[(Path2, Turn)],
                       z: f64,
                       ramp_from: f64,
                       by: f64,
                       cuts: &mut Vec<Cut>| {
            let plan = &plans[ci];
            let on = sides[ci] == Side::On;
            let tab_top = tab_tops[ci];
            for (path, turn) in paths {
                let mut path = path.clone();
                if path.closed
                    && let Some(q) = plan.start.or(prev_end)
                {
                    path = path.rotated(near(&path, q).0, 1e-9);
                }
                let mut profile = Vec::new();
                let mut left = Vec::new();
                if tab_on && z < tab_top && !plan.tabs.is_empty() {
                    let (pp, pr, ov) = tab_profile(
                        &path,
                        &plan.tabs,
                        near,
                        z,
                        tab_top,
                        0.5 * (c.tabs.width + d),
                        (tab_top - z) / tab_slope,
                    );
                    path = pp;
                    profile = pr;
                    overlap |= ov;
                    // A tab fills the slot that the pass cuts.
                    left.extend(plan.tabs.iter().map(|&t| {
                        let (q, dir) = path.at(near(&path, t).0);
                        let aside = tool_normal(dir, *turn) * offset_by.unwrap_or(0.0);
                        Tab {
                            at: q + aside,
                            along: dir,
                            half: [0.5 * c.tabs.width, r],
                            r,
                        }
                    }));
                }
                prev_end = Some(path.end());
                cuts.push(Cut {
                    path,
                    z,
                    profile,
                    tool_side: *turn,
                    comp: comp(*turn),
                    ramp_from,
                    area: None,
                    // On a curve the tool is where the user put it; beside
                    // one it stays as far off as the pass.
                    lead_room: match r + stl + by {
                        off if !on && off > 0.0 => LeadRoom::Off(off),
                        _ => LeadRoom::Free,
                    },
                    tabs: left,
                });
            }
        };
        // Level `li` of chain `ci`, with the finishing passes where they are.
        let mut level = |ci: usize, li: usize, cuts: &mut Vec<Cut>| {
            steps.tick();
            let plan = &plans[ci];
            let z = lays[ci][li];
            let ramp_from = if li == 0 { h.top } else { lays[ci][li - 1] };
            let all = li == lays[ci].len() - 1 || c.finish_every_level;
            for i in (0..=if all { n_fin } else { 0 }).rev() {
                if let Some(paths) = plan.offs.get(i) {
                    let by = plan.allowance + i as f64 * c.finishing_stepover;
                    put(ci, paths, z, ramp_from, by, cuts);
                }
            }
        };
        let order = p.linking.order;
        // What a curve holds is done, its last pass too, before the curve.
        let groups = match order {
            Order::ByLevel => nesting.groups(),
            Order::ByArea => nesting.one_by_one().into_iter().map(|i| vec![i]).collect(),
        };
        let mut after = Vec::new();
        for group in &groups {
            let deep: Vec<Vec<f64>> = group.iter().map(|&ci| lays[ci].clone()).collect();
            match order {
                Order::ByLevel => {
                    for (k, li) in by_level(&deep) {
                        level(group[k], li, &mut cuts);
                    }
                }
                Order::ByArea => {
                    for &ci in group {
                        for li in 0..lays[ci].len() {
                            level(ci, li, &mut cuts);
                        }
                    }
                }
            }
            after.push((cuts.len(), group.clone()));
        }
        // The last and spring passes of each group, after its levels.
        let mut levels_of = cuts.into_iter();
        let mut cuts = Vec::new();
        let mut taken = 0;
        for (end, group) in after {
            cuts.extend(levels_of.by_ref().take(end - taken));
            taken = end;
            for &ci in &group {
                let plan = &plans[ci];
                if let Some(paths) = &plan.last {
                    put(ci, paths, plan.last_z, h.top, 0.0, &mut cuts);
                }
                let (paths, z, ramp_from) = match (&plan.last, plan.offs.first()) {
                    (Some(paths), _) => (paths, plan.last_z, plan.last_z),
                    (None, Some(paths)) => {
                        let li = lays[ci].len() - 1;
                        let from = if li == 0 { h.top } else { lays[ci][li - 1] };
                        (paths, lays[ci][li], from)
                    }
                    (None, None) => continue,
                };
                for _ in 0..spring {
                    put(ci, paths, z, ramp_from, 0.0, &mut cuts);
                }
            }
        }
        if overlap {
            diags.push(Diagnostic::warning(
                "cam.contour_2d.tabs.overlap",
                "tabs and their ramps overlap; overlapping tabs were merged",
            ));
        }
        let curves: Vec<Path2> = chains.iter().map(|ch| ch.path.clone()).collect();
        let model = Model::of(input, &p.linking, stl, tol)?;
        let cx = LinkCx {
            heights: h,
            material_top: input.env.stock_top.max(h.top),
            linking: &p.linking,
            tool_diameter: d,
            tol,
            safe: &[],
            curves: &curves,
            model: model.as_ref(),
            offset_by,
            monitor: input.monitor,
        };
        let passes = link_over(&cuts, &cx, StockFloor::of(input), &mut diags);
        if diags.iter().any(Diagnostic::is_error) {
            return Err(fail(diags));
        }
        steps.tick();
        let passes = finish(
            passes,
            p.passes.output_arcs,
            p.passes.max_segment_length,
            tol,
        );
        if let Some(r) = offset_by {
            if let Some(d) = control::check(&passes, r, tol, &|| steps.check()) {
                diags.push(d);
                return Err(fail(diags));
            }
            diags.push(
                Diagnostic::warning(
                    "cam.contour_2d.compensation.radius",
                    format!(
                        "the machine moves the tool to the side by the radius that is entered \
                         there. FluutCAM checked the path with the radius in the project, {r} mm: \
                         do not enter a larger one. Some controls go round outside corners in \
                         straight lines, at a square corner up to {:.2} mm farther out: keep \
                         clamps that much farther away",
                        0.42 * r
                    ),
                )
                .at("passes.compensation"),
            );
        }
        if auto {
            // The way of the tool, also where the control moves it aside.
            let mut result = ToolpathResult::new(passes.clone()).map_err(CamError::Path)?;
            if let Some(r) = offset_by {
                result = control::moved(&result, r, tol, control::Back::Low)
                    .map_err(CamError::Path)?
                    .result;
            }
            let into = Parts::of(&chains).cut_into(
                &result,
                r + stl.min(0.0),
                input.env.stock_top,
                tol,
                &|| steps.check(),
            );
            if let Some((into, at)) = into {
                diags.push(profiles::part_cut(into, at));
                return Err(fail(diags));
            }
        }
        let own = Own {
            into: -p.passes.stock_to_leave.min(p.passes.stock_to_leave_axial),
            offset_by,
            ..Own::default()
        };
        gouge::warn(input, &passes, own, tol, &steps, &mut diags);
        let result = ToolpathResult::new(passes).map_err(CamError::Path)?;
        if let Some(r) = offset_by {
            // The checks and the simulation need the way of the tool: fail
            // here if there is none.
            control::moved(&result, r, tol, control::Back::Low).map_err(CamError::Path)?;
        }
        Ok(Generated {
            result,
            diagnostics: tag(diags, tp),
        })
    }
}

/// The side for a chain that `depth` curves hold: as set, else `outside`
/// (closed) or `right` (open). With `auto` an outline is cut outside and a
/// hole inside.
fn side_of(c: &Params, ch: &Chain, depth: usize) -> Side {
    match c.side {
        Some(Side::Auto) if depth.is_multiple_of(2) => Side::Outside,
        Some(Side::Auto) => Side::Inside,
        Some(side) => side,
        None if ch.path.closed => Side::Outside,
        None => Side::Right,
    }
}

/// What one chain is cut with.
struct Plan {
    /// Paths by finishing index, 0 the nearest to the curve.
    offs: Vec<Vec<(Path2, Turn)>>,
    /// The paths of the last pass, when there is one.
    last: Option<Vec<(Path2, Turn)>>,
    tabs: Vec<Point2>,
    /// Where the last pass cuts.
    last_z: f64,
    start: Option<Point2>,
    /// What the passes before the last leave on the wall.
    allowance: f64,
}

/// Tool-centre paths for one chain at offset `d` to `side`, oriented for
/// `dir` (spindle M3: climb keeps the material on the right of travel), each
/// with the side the tool is on.
pub(crate) fn offset_chain(
    ch: &Chain,
    side: Side,
    d: f64,
    dir: CutDirection,
) -> Vec<(Path2, Turn)> {
    let climb = dir == CutDirection::Climb;
    let turn = if climb || side == Side::On {
        Turn::Left
    } else {
        Turn::Right
    };
    let mut out = Vec::new();
    if ch.path.closed {
        let reg = Region2 {
            loops: vec![ch.ccw_loop()],
        };
        let res = match side {
            Side::Inside => reg.offset(-d),
            Side::Outside => reg.offset(d),
            _ => reg,
        };
        let ccw = match side {
            Side::Inside => climb,
            Side::Outside => !climb,
            _ => true,
        };
        for l in res.loops.iter().filter(|l| l.is_ccw()) {
            let p = Path2::from_loop(l);
            out.push((if ccw { p } else { p.reversed() }, turn));
        }
    } else {
        let paths = match side {
            Side::Left => offset_open(&ch.path, d),
            Side::Right => offset_open(&ch.path, -d),
            _ => vec![ch.path.clone()],
        };
        let keep = match side {
            Side::Left => climb,
            Side::Right => !climb,
            _ => true,
        };
        for p in paths {
            out.push((if keep { p } else { p.reversed() }, turn));
        }
    }
    out
}

/// Open path offset to the left by `d` (right when negative).
pub(crate) fn offset_open(p: &Path2, d: f64) -> Vec<Path2> {
    if d == 0.0 {
        return vec![p.clone()];
    }
    let mut pl: Polyline<f64> = Polyline::with_capacity(p.segs.len() + 1, false);
    for s in &p.segs {
        pl.add(s.a.x(), s.a.y(), s.bulge);
    }
    pl.add(p.end().x(), p.end().y(), 0.0);
    guard(RegionOp::Offset, || pl.parallel_offset(d))
        .unwrap_or_else(|e| e.raise())
        .iter()
        .map(|o| {
            let v: Vec<_> = o.iter_vertexes().collect();
            let segs = v
                .windows(2)
                .map(|w| Seg2 {
                    a: Point2::new(w[0].x, w[0].y),
                    b: Point2::new(w[1].x, w[1].y),
                    bulge: w[0].bulge,
                })
                .filter(|s| s.a.distance(s.b) > 1e-12)
                .collect();
            Path2::open(segs)
        })
        .filter(|p| !p.is_empty())
        .collect()
}

/// The tabs asked for on a chain.
#[derive(Clone, Debug, Default)]
enum TabPoints {
    #[default]
    None,
    /// Where the user put them.
    Placed(Vec<Point2>),
    /// Arc lengths on the curve, to be moved off its corners.
    Spread(Vec<f64>),
}

/// Tab centres of each chain (D15 §3.2): evenly by count or distance, or the
/// stored points, each snapped to the curve that it is nearest to.
fn points_of_tabs(
    input: &StrategyInput,
    c: &Params,
    chains: &[Chain],
    d: f64,
    diags: &mut Vec<Diagnostic>,
) -> Vec<TabPoints> {
    let mut placed = vec![Vec::new(); chains.len()];
    if c.tabs.mode == TabMode::Points {
        for &q in &c.tabs.points {
            let q = input.point_xy(q);
            let Some(i) = profiles::nearest(chains, q, |_| true) else {
                continue;
            };
            let path = &chains[i].path;
            let (s, dist) = input.near()(path, q);
            if dist > d {
                diags.push(Diagnostic::warning(
                    "cam.contour_2d.tabs.moved",
                    format!("a tab point moved {dist:.3} mm to reach the chain"),
                ));
            }
            if dist.is_finite() {
                placed[i].push(path.at(s).0);
            }
        }
    }
    chains
        .iter()
        .zip(placed)
        .map(|(ch, placed)| {
            let (len, closed) = (ch.path.length(), ch.path.closed);
            match c.tabs.mode {
                TabMode::Off => TabPoints::None,
                TabMode::Points => TabPoints::Placed(placed),
                TabMode::Count => {
                    let n = c.tabs.count.max(1) as usize;
                    TabPoints::Spread(
                        (0..n)
                            .map(|k| {
                                if closed {
                                    (k as f64 + 0.5) * len / n as f64
                                } else {
                                    (k + 1) as f64 * len / (n + 1) as f64
                                }
                            })
                            .collect(),
                    )
                }
                TabMode::Distance => {
                    let step = c.tabs.distance;
                    let mut v = Vec::new();
                    let mut s = 0.5 * step;
                    while s < len && step > 0.0 {
                        v.push(s);
                        s += step;
                    }
                    // A short curve is held too.
                    if v.is_empty() {
                        v.push(0.5 * len);
                    }
                    TabPoints::Spread(v)
                }
            }
        })
        .collect()
}

/// The automatic tabs of a chain: at `nominal`, moved off corners and small
/// arcs by `margin`, each with `room` along the shortest pass to itself.
fn spread_tabs(
    ch: &Chain,
    nominal: &[f64],
    margin: f64,
    room: f64,
    shortest: f64,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Point2> {
    let places = if room <= shortest {
        // `room` is along the pass; on a hole the curve is longer.
        let apart = room * (ch.path.length() / shortest).max(1.0);
        profiles::tab_places(&ch.path, nominal, margin, apart)
    } else {
        profiles::Places::default()
    };
    if places.at.len() < nominal.len() {
        diags.push(Diagnostic::warning(
            "cam.contour_2d.tabs.dropped",
            format!(
                "a curve has room for {} of its {} tabs",
                places.at.len(),
                nominal.len()
            ),
        ));
    }
    if places.at_a_bend {
        diags.push(Diagnostic::warning(
            "cam.contour_2d.tabs.corner",
            "a curve has no place away from its corners and small arcs: its tabs are on them",
        ));
    }
    places.at.iter().map(|&s| ch.path.at(s).0).collect()
}

/// The Z profile of a pass over its tabs: up to `top` over each tab, with
/// flats of half width `half` and ramps of length `ramp`. A closed path is
/// rotated so no tab straddles its start. Returns the path, the profile
/// and whether tabs overlapped.
fn tab_profile(
    path: &Path2,
    tabs: &[Point2],
    near: Near,
    z: f64,
    top: f64,
    half: f64,
    ramp: f64,
) -> (Path2, Vec<(f64, f64)>, bool) {
    let mut path = path.clone();
    let len = path.length();
    let intervals = |p: &Path2| -> Vec<[f64; 4]> {
        let mut v: Vec<[f64; 4]> = tabs
            .iter()
            .map(|&t| {
                let s = near(p, t).0;
                [s - half - ramp, s - half, s + half, s + half + ramp]
            })
            .collect();
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
        v
    };
    let mut iv = intervals(&path);
    if path.closed {
        for _ in 0..tabs.len() {
            let Some(w) = iv.iter().find(|i| i[0] < 0.0 || i[3] > len) else {
                break;
            };
            path = path.rotated(w[3].rem_euclid(len), 1e-9);
            iv = intervals(&path);
        }
    }
    let mut merged: Vec<[f64; 4]> = Vec::new();
    let mut overlap = false;
    for i in iv {
        match merged.last_mut() {
            Some(m) if i[0] < m[3] => {
                overlap = true;
                m[2] = m[2].max(i[2]);
                m[3] = m[3].max(i[3]);
            }
            _ => merged.push(i),
        }
    }
    let mut pts = vec![(f64::NEG_INFINITY, z)];
    for m in &merged {
        pts.extend([(m[0], z), (m[1], top), (m[2], top), (m[3], z)]);
    }
    pts.push((f64::INFINITY, z));
    let z_at = |s: f64| -> f64 {
        for w in pts.windows(2) {
            if s <= w[1].0 {
                if !w[0].0.is_finite() || !w[1].0.is_finite() || w[1].0 <= w[0].0 {
                    return w[1].1;
                }
                return w[0].1 + (w[1].1 - w[0].1) * (s - w[0].0) / (w[1].0 - w[0].0);
            }
        }
        z
    };
    let mut ss: Vec<f64> = pts
        .iter()
        .map(|p| p.0)
        .filter(|&s| s > 1e-9 && s < len - 1e-9)
        .collect();
    ss.insert(0, 0.0);
    ss.push(len);
    ss.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let profile = ss.into_iter().map(|s| (s, z_at(s))).collect();
    (path, profile, overlap)
}
