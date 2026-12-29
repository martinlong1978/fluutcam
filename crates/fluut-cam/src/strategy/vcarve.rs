// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a V tool carves (D19 §4.5): the region from the picked curves, its
//! sloped walls and its flat floor, the areas that other tools may clear on
//! that floor, and the lines. `engrave` cuts it with the V tool, and
//! `pocket_2d` clears its floor for it, both from this one description.

use super::contour::places;
use super::contour_2d::selection_z;
use super::depths::{Depth, heights_at, outer_chains, uneven};
use super::pocket_2d::{inside, offset_rings, rings_end};
use crate::chain::{Chain, chain_pieces, crossing};
use crate::copies::{Use, distinct};
use crate::drive::{areas, curve_pieces, nest};
use crate::path2::Path2;
use crate::region::{Inside, Region2};
use crate::spike::pocket::swept_path;
use crate::stock::{LayeredStock, StockFrame, rest_level, rest_material, union_all};
use crate::toolpath::{CamError, Prepared, StrategyInput, prepare, tag};
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use fluut_model::project::{SetupKind, Toolpath};
use fluut_model::resolve::{Border, Lines, ResolvedParams, resolve};
use fluut_model::tools::Tool;

/// The V-carving whose flat areas a `pocket_2d` clears, with its tool. The
/// pocket is this floor, and not what its own curves bound.
#[derive(Copy, Clone, Debug)]
pub struct FlatOf<'a> {
    pub toolpath: &'a Toolpath,
    pub tool: &'a Tool,
}

/// A gap of an open curve, as a part of its length, up to which it is most
/// likely meant to be closed.
const NEARLY: f64 = 0.02;

const DRIVE: &str = "geometry.drive_curves";
pub(crate) const BORDER: &str = "geometry.border.curves";

/// The walls that a V tool gives a shape, and the floor between them. The
/// walls go through the edge of the shape at one depth, and get closer
/// further down.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) struct Walls {
    /// Of the half angle of the tool.
    pub tan: f64,
    /// Radius of its flat tip.
    pub tip: f64,
    /// The depth at which the shape has its own size: 0 for a carving, whose
    /// edge is on the surface.
    pub edge: f64,
    /// The depth of the floor, and the largest one of the tip.
    pub limit: f64,
}

impl Walls {
    /// Those that `input` cuts, or whose floor it clears.
    pub fn of_input(input: &StrategyInput) -> Option<Walls> {
        if let Some(i) = &input.inlay {
            return Some(i.walls());
        }
        match input.flat_of {
            Some(f) => Walls::of(f.toolpath, f.tool),
            None => Walls::of(input.toolpath, input.tool),
        }
    }

    /// Those of the V-carving `tp` with `tool`: `None` for a tool or a depth
    /// that the validation refuses.
    pub fn of(tp: &Toolpath, tool: &Tool) -> Option<Walls> {
        let limit = resolve(&tp.params, tool, None).engrave()?.max_depth?;
        let tan = libm::tan(tool.v_angle()?);
        (tan > 0.0 && limit > 0.0).then_some(Walls {
            tan,
            tip: tool.tip_radius(),
            edge: 0.0,
            limit,
        })
    }

    /// The depth of the tip at a point with this clearance.
    pub fn depth(&self, rho: f64) -> f64 {
        (self.edge + (rho - self.tip) / self.tan).clamp(0.0, self.limit)
    }

    /// How far the foot of the walls is inside the shape.
    pub fn foot(&self) -> f64 {
        (self.limit - self.edge) * self.tan
    }

    /// The clearance at which the tip is on the floor and the cone on the
    /// wall.
    pub fn on_floor(&self) -> f64 {
        self.tip + self.foot()
    }

    /// Where the tip can go on the floor.
    pub fn floor(&self, shape: &Region2) -> Region2 {
        shape.offset(-self.on_floor())
    }
}

/// How deep the flat areas of the V-carving `tp` with `tool` are, and how far
/// the foot of the walls round them is inside the edge of the shapes, mm:
/// what an end mill that clears them has to keep to.
pub fn flat_depth(tp: &Toolpath, tool: &Tool) -> Option<(f64, f64)> {
    Walls::of(tp, tool).map(|w| (w.limit, w.foot()))
}

/// Shapes and lines, each with the height of the surface that it is cut from.
#[derive(Debug)]
pub(crate) struct Carving {
    pub shapes: Vec<(f64, Region2)>,
    pub lines: Vec<(f64, Chain)>,
    pub tol: f64,
    pub prep: Prepared,
    /// The heights that the picked curves lie between.
    pub selection: Option<(f64, f64)>,
    /// Of an inlay: the shapes as they are drawn.
    pub artwork: Option<Region2>,
}

/// The closed `chains` as the edges of shapes, and the others as lines.
pub(crate) fn sorted(chains: Vec<Chain>, lines: Lines) -> (Vec<Chain>, Vec<Chain>) {
    (chains.into_iter()).partition(|c| c.path.closed && lines == Lines::Open)
}

/// The curves of the V-carving `input`, checked.
pub(crate) fn carving(input: &StrategyInput) -> Result<Carving, CamError> {
    let tp = input.toolpath;
    let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
    let r0 = resolve(&tp.params, input.tool, input.material);
    let Some(e) = r0.engrave().cloned() else {
        return Err(CamError::Unavailable("not an engrave toolpath".into()));
    };
    let tol = r0.passes.machining_tolerance.max(1e-4);
    let g = input.geometry;
    let read = |sel: &[fluut_model::params::Sel], field: &str| {
        curve_pieces(g, sel, tol / 4.0, field)
            .map(|p| chain_pieces(p, g.tol_model().max(1e-5)))
            .map_err(|d| fail(vec![d]))
    };
    let picked =
        curve_pieces(g, &r0.geometry.drive_curves, tol / 4.0, DRIVE).map_err(|d| fail(vec![d]))?;
    let chains = chain_pieces(picked.clone(), g.tol_model().max(1e-5));
    let selection = selection_z(&chains);
    let mut prep = prepare(input, selection).map_err(|e| match e {
        CamError::Invalid(d) => fail(d),
        e => e,
    })?;
    let stopped = |prep: &mut Prepared, errors: Vec<Diagnostic>| {
        let mut d = std::mem::take(&mut prep.warnings);
        d.extend(errors);
        Err(fail(d))
    };
    let mut errors = Vec::new();
    if chains.is_empty() {
        errors.push(Diagnostic::error(
            "cam.geometry.drive.empty",
            "the drive selection gives no curves to engrave",
        ));
    }
    let (chains, open) = sorted(chains, e.lines);
    let own = (outer_chains(&chains, 0.5 * tol).into_iter()).chain(&open);
    errors.extend(uneven(input, &prep.params, Depth::Top, own, &picked, &[]));
    errors.extend(crossing(&chains, 0.5 * tol));
    errors.extend(chains.iter().filter(|c| c.self_intersects()).map(|_| {
        Diagnostic::error(
            "cam.geometry.chain_self_intersects",
            "a drive chain intersects itself",
        )
    }));
    if e.line_depth.is_none() {
        errors.extend(open.iter().map(|c| {
            Diagnostic::error(
                "cam.pocket_2d.region.open",
                format!(
                    "a drive chain is not closed and cannot bound a shape: it stops at {}. Close \
                     it, or give a depth or a width for lines",
                    places(&[c.stop()])
                ),
            )
        }));
    } else {
        prep.warnings.extend(nearly_closed(&open));
    }
    // The validation cannot know that there are shapes.
    let depth = "passes.max_depth";
    if !chains.is_empty() && input.setup_kind == SetupKind::Sheet && !tp.params.is_set(depth) {
        let why = "there are closed curves, which are the edges of shapes";
        errors.push(
            Diagnostic::error(
                "param.sheet.depth",
                format!("give a depth in `{depth}`: {why}, and a drawing has no depth"),
            )
            .at(depth),
        );
    }
    let border = match &r0.geometry.border {
        Some(b) if e.lines == Lines::Open => Some((b, read(&b.curves, BORDER)?)),
        _ => None,
    };
    if let Some((b, curves)) = &border
        && errors.is_empty()
    {
        errors.extend(border_errors(b, curves, &chains, 0.5 * tol));
    }
    if !errors.is_empty() {
        return stopped(&mut prep, errors);
    }
    let mut shapes = match shapes(input, &prep.params, chains, border, 0.5 * tol) {
        Ok(s) => s,
        Err(d) => return stopped(&mut prep, vec![d]),
    };
    let mut lines = Vec::new();
    for c in distinct(open, 0.5 * tol, Use::Follow).chains {
        let h = heights_at(input, &prep.params, c.z).map_err(|d| fail(vec![d]))?;
        lines.push((h.top, c));
    }
    let artwork = (input.inlay.is_some()).then(|| Region2 {
        loops: shapes.iter().flat_map(|s| s.1.loops.clone()).collect(),
    });
    if let (Some(i), Some(a), Some(&(top, _))) = (&input.inlay, &artwork, shapes.first()) {
        // A Sheet has one surface.
        shapes = vec![(top, i.region(a))];
    }
    Ok(Carving {
        shapes,
        artwork,
        lines,
        tol,
        prep,
        selection,
    })
}

/// The regions between closed `chains`, by the height of their surface.
fn shapes(
    input: &StrategyInput,
    p: &ResolvedParams,
    chains: Vec<Chain>,
    border: Option<(&Border, Vec<Chain>)>,
    tol: f64,
) -> Result<Vec<(f64, Region2)>, Diagnostic> {
    let chains = distinct(chains, tol, Use::Nest).chains;
    if chains.is_empty() {
        return Ok(Vec::new());
    }
    let region = nest(chains.iter().map(Chain::ccw_loop).collect());
    // Each shape has its own top height, that of its outer loop; `nest` keeps
    // the order of the loops, and `areas` that of the outer ones.
    let outer = (region.loops.iter().zip(&chains)).filter(|(l, _)| l.is_ccw());
    let mut tops = Vec::new();
    for (_, c) in outer {
        tops.push(heights_at(input, p, c.z)?.top);
    }
    let first = tops[0];
    let level = tops.iter().all(|t| *t == first);
    if let Some((b, curves)) = border {
        if !level {
            return Err(Diagnostic::error(
                "cam.engrave.border.heights",
                "the shapes inside the border are not at one height, so the surface round them is \
                 not clear: use `stock_top` for the top height, or a toolpath for each height",
            )
            .at("heights.top"));
        }
        let round = match b.distance {
            Some(d) => region.offset(d).subtract(&region),
            // Every shape is inside the border, so it is an island in it.
            None => {
                let mut all = distinct(curves, tol, Use::Nest).chains;
                all.extend(chains);
                nest(all.iter().map(Chain::ccw_loop).collect())
            }
        };
        return Ok(vec![(first, round)]);
    }
    if level {
        return Ok(vec![(first, region)]);
    }
    let mut out: Vec<(f64, Region2)> = Vec::new();
    for (a, top) in areas(&region).into_iter().zip(tops) {
        match out.iter_mut().find(|s| s.0 == top) {
            Some(s) => s.1.loops.extend(a.loops),
            None => out.push((top, a)),
        }
    }
    Ok(out)
}

/// What is wrong with the border `b` with these `curves` round the shapes of
/// `chains`.
fn border_errors(b: &Border, curves: &[Chain], chains: &[Chain], tol: f64) -> Option<Diagnostic> {
    if chains.is_empty() {
        return Some(
            Diagnostic::error(
                "cam.engrave.border.shapes",
                "there is a border, and no closed curve in it: only lines are picked",
            )
            .at("geometry.border"),
        );
    }
    if b.distance.is_some() {
        return None;
    }
    if let Some(c) = curves.iter().find(|c| !c.path.closed) {
        let d = Diagnostic::error(
            "cam.engrave.border.open",
            format!(
                "the border is not closed: it stops at {}",
                places(&[c.stop()])
            ),
        );
        return Some(d.at(BORDER));
    }
    if curves.iter().any(Chain::self_intersects) {
        let d = Diagnostic::error(
            "cam.geometry.chain_self_intersects",
            "the border intersects itself",
        );
        return Some(d.at(BORDER));
    }
    if let Some(d) = crossing(curves, tol) {
        return Some(d.at(BORDER));
    }
    // Also where the two are the same, which `crossing` takes for copies.
    let round = nest(curves.iter().map(Chain::ccw_loop).collect());
    let within = |c: &&Chain| {
        let near = |p: Point2| round.boundary_distance(p) <= 2.0 * tol;
        let on = c.path.segs.iter().flat_map(|s| [s.a, s.point_at(0.5)]);
        let (mut some, mut all) = (false, true);
        for p in on {
            some |= !near(p) && round.contains(p) == Inside::Out;
            all &= near(p);
        }
        some || all
    };
    let out: Vec<_> = chains.iter().filter(within).map(Chain::stop).collect();
    let both: Vec<Chain> = curves.iter().chain(chains).cloned().collect();
    if let Some(d) = crossing(&both, tol).filter(|d| d.code != "cam.geometry.chains_near") {
        return Some(d.at(BORDER));
    }
    (!out.is_empty()).then(|| {
        Diagnostic::error(
            "cam.engrave.border.outside",
            format!(
                "the border does not go round every shape: about {}",
                places(&out)
            ),
        )
        .at(BORDER)
    })
}

/// The warning about lines that are most likely outlines with a gap.
fn nearly_closed(lines: &[Chain]) -> Option<Diagnostic> {
    let gap = |c: &&Chain| {
        let g = c.path.start().distance(c.path.end());
        !c.path.closed && c.path.segs.len() > 1 && g <= NEARLY * c.path.length()
    };
    let at: Vec<_> = lines.iter().filter(gap).map(Chain::stop).collect();
    (!at.is_empty()).then(|| {
        Diagnostic::warning(
            "cam.engrave.nearly_closed",
            format!(
                "a curve is cut as a line, and it is nearly closed: if it is the edge of a shape, \
                 close the gap at {}",
                places(&at)
            ),
        )
        .with_places(at.iter().map(|p| [p.x(), p.y(), p.z()]).collect())
    })
}

/// The passes of the V tool on a floor: what they stay in, and the rings in
/// the order they are cut.
#[derive(Debug, Default)]
pub(crate) struct FloorPasses {
    pub areas: Vec<(Region2, Vec<Path2>)>,
}

/// The part of the tip region `floor` that is still to be cleared: all of it,
/// or with rest machining where the stock is still there between `bottom` and
/// `top`. `foot` is the whole floor, up to the walls.
pub(crate) fn floor_left(
    input: &StrategyInput,
    floor: &Region2,
    foot: &Region2,
    (top, bottom): (f64, f64),
    tol: f64,
) -> Region2 {
    let rest = (input.in_process)
        .filter(|s| s.frame == StockFrame::Planar)
        .filter(|_| input.toolpath.params.reads_in_process());
    // The layers alone: the cells of the map lose what is narrower than they
    // are, and a pointed tool is there for just that.
    let Some(st) = rest else {
        return floor.clone();
    };
    let there = st.layers_between(rest_level(bottom, tol), top);
    floor.intersect(&rest_material(&there, foot, tol).offset(4.0 * tol))
}

/// Passes `stepover` apart over `todo`, the part of `floor` that is to be
/// cleared. The way round the floor is not among them.
pub(crate) fn floor_passes(
    input: &StrategyInput,
    floor: &Region2,
    todo: &Region2,
    stepover: f64,
    tol: f64,
) -> Result<FloorPasses, Diagnostic> {
    let whole = areas(floor);
    let same = |a: &Region2, b: &Region2| {
        let ((a0, a1), (b0, b1)) = (a.bbox(), b.bbox());
        a0.distance(b0) + a1.distance(b1) <= tol && (a.area() - b.area()).abs() <= tol * tol
    };
    let mut out = FloorPasses::default();
    for a in areas(todo) {
        input.check();
        if a.area() <= tol * tol {
            continue;
        }
        let rings = offset_rings(&a, stepover, tol, input.monitor);
        if rings_end(&rings) {
            return Err(Diagnostic::error(
                "cam.engrave.stepover.small",
                format!(
                    "a stepover of {stepover} mm gives too many passes on the flat areas: make it \
                     larger, or add a tool that clears them"
                ),
            )
            .at("passes.stepover"));
        }
        // Of a whole floor the outermost ring is the way round it.
        let own = usize::from(whole.iter().any(|f| same(f, &a)));
        let mut paths: Vec<Vec<Path2>> = (rings.iter().skip(own))
            .map(|r| r.iter().map(Path2::from_loop).collect())
            .collect();
        paths.reverse();
        let paths: Vec<Path2> = paths.into_iter().flatten().collect();
        if !paths.is_empty() {
            out.areas.push((a, paths));
        }
    }
    Ok(out)
}

/// The warning that a flat area stays, with the places.
pub(crate) fn flat_left(floors: &[(f64, Region2)], deep: f64) -> Option<Diagnostic> {
    let mut at: Vec<(f64, [f64; 3])> = Vec::new();
    for (z, r) in floors {
        for a in areas(r) {
            let p = inside(&a);
            at.push((a.area(), [p.x(), p.y(), *z]));
        }
    }
    at.sort_by(|a, b| b.0.total_cmp(&a.0));
    (!at.is_empty()).then(|| {
        Diagnostic::warning(
            "cam.engrave.flat_area",
            format!(
                "areas wider than the V cuts at max depth {deep} are left flat: nothing clears \
                 them"
            ),
        )
        .with_places(at.into_iter().map(|a| a.1).collect())
    })
}

/// The warning that there is stock above the surface that the carving starts
/// from. The cone gets wider upwards, so it also cuts what stands beside the
/// edge there.
pub(crate) fn start_not_cleared(
    input: &StrategyInput,
    c: &Carving,
    walls: &Walls,
    line: Option<f64>,
) -> Option<Diagnostic> {
    let st = (input.in_process).filter(|s| s.frame == StockFrame::Planar)?;
    let tol = st.rest_tolerance(c.tol);
    let highest = st.highest()?;
    let radius = input.tool.radius();
    let mut tops: Vec<f64> = (c.shapes.iter().map(|s| s.0))
        .chain(c.lines.iter().map(|l| l.0))
        .collect();
    tops.sort_by(f64::total_cmp);
    tops.dedup();
    let meets = |top: f64| -> bool {
        if top + 2.0 * tol >= highest {
            return false;
        }
        layers_over(st, rest_level(top, tol))
            .into_iter()
            .any(|(up, there)| {
                input.check();
                let wider = ((up - top) * walls.tan).min(radius);
                let mut cut: Vec<Region2> = (c.shapes.iter())
                    .filter(|s| s.0 == top)
                    .map(|(_, r)| r.offset(wider))
                    .collect();
                if let Some(deep) = line {
                    let half = (walls.tip + deep * walls.tan + wider).min(radius);
                    let on = c.lines.iter().filter(|l| l.0 == top);
                    cut.extend(on.map(|(_, l)| swept_path(&points(&l.path, c.tol), half)));
                }
                !rest_material(&there, &union_all(cut), tol).is_empty()
            })
    };
    let top = tops.into_iter().find(|t| meets(*t))?;
    Some(
        Diagnostic::warning(
            "cam.engrave.start_not_cleared",
            format!(
                "material above the start depth, Z {top:.3}, is not cleared by an earlier \
                 toolpath: the tool goes through it"
            ),
        )
        .at("heights.top"),
    )
}

/// The stock above `z` in slabs, each with its top.
fn layers_over(st: &LayeredStock, z: f64) -> Vec<(f64, Region2)> {
    let mut lo = z;
    let mut out = Vec::new();
    for k in st.keys().into_iter().filter(|k| *k > z) {
        out.push((k, st.between(lo, k)));
        lo = k;
    }
    out
}

/// Points along a path, its arcs within `tol`.
fn points(p: &Path2, tol: f64) -> Vec<Point2> {
    let mut out = vec![p.start()];
    for s in &p.segs {
        let n = s.arc().map_or(1, |a| {
            let step = 2.0 * libm::acos((1.0 - tol / a.radius).clamp(0.0, 1.0));
            (a.sweep.abs() / step.max(1e-3)).ceil().max(1.0) as usize
        });
        out.extend((1..=n).map(|k| s.point_at(k as f64 / n as f64)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hole of an inlay and its plug, from the same shape: the plug is
    /// the carving of what is round the shape, whose walls go through the
    /// edge at the depth where the two faces meet.
    #[test]
    fn walls_can_go_through_the_edge_below_the_surface() {
        let hole = Walls {
            tan: 0.5,
            tip: 0.25,
            edge: 0.0,
            limit: 5.0,
        };
        assert_eq!((hole.foot(), hole.on_floor()), (2.5, 2.75));
        assert_eq!(hole.depth(0.25), 0.0);
        assert_eq!(hole.depth(1.25), 2.0);
        assert_eq!(hole.depth(9.0), 5.0);
        let plug = Walls {
            edge: 4.5,
            limit: 5.5,
            ..hole
        };
        assert_eq!((plug.foot(), plug.on_floor()), (0.5, 0.75));
        // On the edge of the shape the tip is above the meeting depth by what
        // it is wide.
        assert_eq!(plug.depth(0.25), 4.5);
        assert_eq!(plug.depth(0.0), 4.0);
        assert_eq!(plug.depth(9.0), 5.5);
        let round = Region2::rect(0.0, 0.0, 40.0, 40.0);
        let floor = plug.floor(&round);
        assert!((floor.area() - 38.5 * 38.5).abs() < 1e-9);
    }
}
