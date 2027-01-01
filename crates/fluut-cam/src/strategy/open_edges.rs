// SPDX-License-Identifier: MIT OR Apache-2.0

//! Floors with lower ground beside them (#238, D09 §2.2).
//!
//! The edge of a picked floor is a wall only where the part goes up there.
//! Where the part beside it is lower, the edge is open: the tool may go past
//! it, but no farther than it must to cut the floor clean.
//!
//! **What is a wall** is asked of the part itself, and not of the faces that
//! share an edge with the floor. For a floor cut at the height z the tool keeps
//! off all that the part has above z, seen from above: the section there, and
//! what hangs over ([`Above`]). This only grows downwards, so it holds for
//! every level above the floor too, also for walls that begin higher up. In a
//! file with coarse edges a wall can begin some hundredths above the floor. So
//! sections a little higher are looked at as well: what they have beyond the
//! lowest one is a wall too.
//!
//! **How far the tool goes** past an open edge is the rule of [`OverFaces`]:
//! centres as deep inside the floor as the tool radius come first, and others
//! only where those leave something of the floor, no farther out than it takes.
//! A step of a pocket gets the centres of the steps below it as well, so that
//! the tool never goes through more than one step-down beside the floor.
//!
//! **Picked curves** have walls all round, whatever the part does there.
//!
//! Where nothing of this changes what the tool can reach, a pocket has the same
//! centres as with closed edges, to the last digit.

use super::depths::Pocket;
use super::over_faces::OverFaces;
use super::rough3d::DELTA;
use crate::Monitor;
use crate::drive::areas;
use crate::floors::{Floor, Lower, lower_beside};
use crate::geometry::SetupGeometry;
use crate::overhang::Above;
use crate::region::{Region2, RegionFailure, at_height};
use crate::section::Sectioner;
use crate::stock::{StockFrame, rest_level};
use crate::toolpath::StrategyInput;
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use fluut_model::tools::{Tool, ToolShape};

/// Each source of error in the outline of an overhang is this part of the
/// tolerance, as in 3-D roughing.
const OUTLINE: f64 = 0.05;

/// How far above a floor more sections are taken, mm. Edges of coarse files
/// stand some hundredths off.
const HIGHER: [f64; 2] = [0.1, 0.02];

/// The edges of a floor may stand this much over the depth it is cut to, mm,
/// and count as being at it.
const LEVEL: f64 = 0.1;

/// What is beside the floors of one step of a pocket.
#[derive(Clone, Debug)]
pub(crate) struct Ground {
    /// What the tool keeps off: the part above the step, and what is outside
    /// picked curves.
    walls: Region2,
    /// How far the true outline of the walls may stand off it.
    error: f64,
    /// The floors of this step and of the deeper ones, with the lower faces
    /// that are picked beside them.
    floors: Region2,
    /// Areas that picked curves alone bound.
    drawn: Region2,
    /// The highest of the floors of this step.
    top: f64,
}

/// A cutter, as a pocket uses it.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Cutter {
    pub radius: f64,
    /// How far from its axis it cuts a floor clean.
    pub clean: f64,
    /// What it leaves on the walls.
    pub off: f64,
}

impl Cutter {
    /// The tool, with passes `stepover` apart. The corner of a ball or bull
    /// tool leaves as much at an open edge as between two passes.
    pub fn of(tool: &Tool, stepover: f64, off: f64) -> Cutter {
        let r = tool.radius();
        let flat = match tool.shape {
            ToolShape::Flat | ToolShape::Drill => r,
            ToolShape::Ball => 0.0,
            ToolShape::Bull => r - tool.corner_radius(),
            ToolShape::V => tool.tip_radius(),
            ToolShape::Taper => tool.tip_radius() - tool.corner_radius(),
        };
        Cutter {
            radius: r,
            clean: flat.max(0.5 * stepover).max(0.05 * r).min(r),
            off,
        }
    }

    /// A flat cutter.
    pub fn flat(radius: f64, off: f64) -> Cutter {
        Cutter {
            radius,
            clean: radius,
            off,
        }
    }
}

/// Where the tool centre goes at one step of a pocket.
#[derive(Clone, Debug)]
pub(crate) struct Centres {
    pub all: Region2,
    /// With an open edge, what there is to clear, and where the walls let the
    /// centre be. `None` where the step is as with closed edges.
    pub open: Option<Open>,
}

#[derive(Clone, Debug)]
pub(crate) struct Open {
    /// What the cutter has to clear of all that it can: the floors, and what
    /// it goes through beside them at a lower step.
    pub goal: Region2,
    pub free: Region2,
}

/// `r` without what is narrower than about twice `by`.
fn opened(r: &Region2, by: f64) -> Region2 {
    let core = r.offset(-by);
    if core.is_empty() {
        core
    } else {
        core.offset(by)
    }
}

/// `a` and `b` together; one of them as it is where the other has nothing
/// wider than `by` beyond it.
fn with(a: Region2, b: &Region2, by: f64) -> Region2 {
    if a.is_empty() {
        return b.clone();
    }
    if b.is_empty() || b.subtract(&a).offset(-0.5 * by).is_empty() {
        return a;
    }
    if a.subtract(b).offset(-0.5 * by).is_empty() {
        return b.clone();
    }
    a.union(b)
}

fn without_small(r: &Region2, least: f64) -> Region2 {
    Region2 {
        loops: (areas(r).into_iter())
            .filter(|a| a.area() > least)
            .flat_map(|a| a.loops)
            .collect(),
    }
}

fn all_of(parts: impl IntoIterator<Item = Region2>) -> Region2 {
    parts.into_iter().fold(Region2::empty(), |a, b| {
        if a.is_empty() {
            b
        } else if b.is_empty() {
            a
        } else {
            a.union(&b)
        }
    })
}

fn rect_round(r: &Region2, by: f64) -> Region2 {
    let (lo, hi) = r.bbox();
    Region2::rect(lo.x() - by, lo.y() - by, hi.x() + by, hi.y() + by)
}

/// What the part covers above a height.
struct Cover {
    at: f64,
    /// The region and the error of its outline.
    seen: (Region2, f64),
}

/// What the part covers above each of the `heights`, inside `window`.
///
/// # Errors
/// Why it cannot be worked out.
fn covers(
    g: &SetupGeometry,
    mut heights: Vec<f64>,
    window: &Region2,
    tol: f64,
    monitor: Option<&dyn Monitor>,
) -> Result<Vec<Cover>, String> {
    heights.sort_by(|a, b| b.total_cmp(a));
    heights.dedup();
    let Some(&lowest) = heights.last() else {
        return Ok(Vec::new());
    };
    let sectioner = Sectioner::watched(g, tol, monitor)?;
    let (lo, hi) = window.bbox();
    let mut above = Above::new(g, lowest, OUTLINE * tol)?.within(lo, hi);
    let mut sections = Region2::empty();
    let mut out = Vec::new();
    for at in heights {
        crate::monitor::check(monitor);
        let here = [0.0, 0.125, 0.25, 0.5]
            .iter()
            .find_map(|k| sectioner.section(at + k * tol).ok())
            .ok_or_else(|| format!("the section of the part does not close at Z {at:.3}"))?;
        let seen = at_height(at, || {
            sections = with(here.region.intersect(window), &sections, tol);
            for up in HIGHER {
                // One that does not close says nothing more.
                if let Ok(s) = sectioner.section(at + up.max(tol)) {
                    let s = s.region.intersect(window);
                    sections = with(std::mem::take(&mut sections), &s, tol);
                }
            }
            above.down_to(at, &sections).unwrap_or_else(|e| e.raise())
        });
        out.push(Cover { at, seen });
    }
    Ok(out)
}

/// What is beside each step of `pockets`, for cutters whose centre keeps up to
/// `reach` off the walls. `bottom` gives the depth a floor is cut to, and
/// `curves` says whether curves are picked too.
///
/// # Errors
/// Why the part cannot be looked at. The edges are closed then.
pub(crate) fn grounds(
    input: &StrategyInput,
    pockets: &[Pocket],
    floors: &[Floor],
    curves: bool,
    bottom: impl Fn(&Floor) -> f64,
    reach: f64,
    tol: f64,
) -> Result<Vec<Vec<Ground>>, String> {
    let all = all_of(
        pockets
            .iter()
            .filter_map(|k| Some(k.steps.first()?.1.clone())),
    );
    if all.is_empty() {
        return Ok(pockets.iter().map(|_| Vec::new()).collect());
    }
    let window = rect_round(&all, 2.0 * reach.max(0.0) + 1.0);
    // The height just above the floors of a step: some of their edges may
    // stand a little over it.
    let tops = |z: f64| -> f64 {
        (floors.iter())
            .filter(|f| (bottom(f) - z).abs() <= 2e-3)
            .map(|f| f.top)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let step_at = |z: f64| {
        let over = (floors.iter())
            .filter(|f| (bottom(f) - z).abs() <= 2e-3)
            .map(|f| f.top)
            .filter(|t| *t > z && *t <= z + LEVEL);
        over.fold(z, f64::max) + DELTA
    };
    let mut heights = Vec::new();
    for (z, _) in pockets.iter().flat_map(|k| &k.steps) {
        heights.push(step_at(*z));
    }
    // A floor that is cut deeper than it lies stands over its own step.
    let sunk: Vec<&Floor> = (floors.iter())
        .filter(|f| f.top > bottom(f) + LEVEL)
        .collect();
    heights.extend(sunk.iter().map(|f| f.top + DELTA));
    let covers = covers(input.geometry, heights, &window, tol, input.monitor)?;
    let cover = |at: f64| -> &(Region2, f64) {
        let c = covers.iter().find(|c| c.at == at);
        &c.expect("every height has been looked at").seen
    };
    let own = all_of(floors.iter().map(|f| f.region.clone()));
    let ground = |(z, clear): &(f64, Region2)| {
        let at = step_at(*z);
        let (mut walls, mut error) = cover(at).clone();
        for f in sunk.iter().filter(|f| f.top + DELTA > at) {
            let (over, e) = cover(f.top + DELTA);
            let given = f.region.subtract(over);
            // Where the floor ends at a lower face its outline and that of the
            // section are the same edge twice.
            walls = opened(&walls.subtract(&given), tol);
            walls = with(walls, over, tol);
            error = error.max(*e);
        }
        let (mut of_floors, mut drawn) = (clear.clone(), Region2::empty());
        if curves {
            let on_floor = |a: &Region2| !a.intersect(&own).offset(-tol).is_empty();
            let (a, b): (Vec<_>, Vec<_>) = areas(clear).into_iter().partition(on_floor);
            of_floors = all_of(a);
            drawn = all_of(b);
            let inner = opened(&of_floors.subtract(&own), tol);
            if !inner.is_empty() {
                // The tool may cut the part inside the curves, and nothing
                // outside them that is no floor. The wall is thin, as it is
                // none for what is on the other side of a floor.
                let round = inner.offset((8.0 * tol).max(0.2));
                let round = opened(&round.subtract(&inner).subtract(&own), tol);
                walls = with(walls.subtract(&inner), &round, tol);
            }
        }
        Ground {
            walls,
            error,
            floors: of_floors,
            drawn,
            top: tops(*z).max(*z),
        }
    };
    Ok((pockets.iter())
        .map(|k| {
            k.steps
                .iter()
                .map(|s| at_height(s.0, || ground(s)))
                .collect()
        })
        .collect())
}

/// Where the centre of `c` goes at each step of `pocket`. `zone` is what the
/// machining boundary leaves of a region of centres, and `grounds` is empty
/// when all edges are closed.
pub(crate) fn centres(
    pocket: &Pocket,
    grounds: &[Ground],
    c: Cutter,
    zone: &dyn Fn(Region2) -> Region2,
    tol: f64,
) -> Vec<Centres> {
    let by = c.radius + c.off;
    let least = 2.0 * tol;
    let mut out: Vec<Centres> = Vec::new();
    for (k, (z, clear)) in pocket.steps.iter().enumerate().rev() {
        let closed = zone(clear.offset(-by));
        let Some(g) = grounds.get(k).filter(|g| !g.floors.is_empty()) else {
            out.push(Centres {
                all: closed,
                open: None,
            });
            continue;
        };
        out.push(at_height(*z, || {
            let window = rect_round(&g.floors, 1.1 * by.max(c.radius) + 1.0);
            let free = zone(window.subtract(&g.walls.offset(by + g.error)));
            let lower = out.last().map(|l| &l.all);
            let own = if g.drawn.is_empty() {
                closed.clone()
            } else {
                zone(g.floors.offset(-by))
            };
            let blocked = || !own.subtract(&free).offset(-tol).is_empty();
            let left = || {
                let goal = g.floors.intersect(&free.offset(c.clean));
                !goal
                    .subtract(&own.offset(c.clean))
                    .offset(-least)
                    .is_empty()
            };
            let deeper =
                || lower.is_some_and(|l| !l.subtract(&closed).offset(-0.1 * tol).is_empty());
            if !blocked() && !left() && !deeper() {
                return Centres {
                    all: closed,
                    open: None,
                };
            }
            let mut all = Region2::empty();
            let mut goal = Region2::empty();
            if let Some(over) = OverFaces::new(&g.floors, c.clean, -c.off, tol) {
                all = over.centres(&free);
                // Round curves instead of the steps in which it goes out.
                let by = 0.25 * c.clean;
                all = all.offset(by).offset(-by).intersect(&free);
                goal = over.area.intersect(&free.offset(c.clean));
            }
            if let Some(l) = lower {
                let more = opened(&l.subtract(&all), 0.1 * tol);
                if !more.is_empty() {
                    // A little larger, so that no slit is left beside it.
                    all = all.union(&more.offset(0.2 * tol)).intersect(&free);
                }
                goal = all_of([goal, l.offset(c.radius)]);
            }
            all = without_small(&all, tol * tol);
            if !g.drawn.is_empty() {
                let drawn = zone(g.drawn.offset(-by));
                goal = all_of([goal, drawn.offset(c.radius)]);
                all = all_of([all, drawn]);
            }
            Centres {
                all,
                open: Some(Open { goal, free }),
            }
        }));
    }
    out.reverse();
    out
}

impl Ground {
    /// The areas to clear, each `off` its walls, and not off its open edges.
    ///
    /// # Errors
    /// The region could not be calculated.
    pub fn wanted(&self, off: f64) -> Result<Region2, RegionFailure> {
        let floors = (self.floors).try_subtract(&self.walls.try_offset(off + self.error)?)?;
        if self.drawn.is_empty() {
            return Ok(floors);
        }
        floors.try_union(&self.drawn.try_offset(-off)?)
    }

    /// Whether the part is lower than the floor somewhere along its edge.
    fn is_open(&self) -> bool {
        let band = self.floors.offset(0.5).subtract(&self.floors.offset(0.05));
        let band = band.subtract(&self.walls.offset(0.02 + self.error));
        !opened(&band, 0.1).is_empty()
    }
}

/// Material that stands beside a floor because the passes on both sides do not
/// meet over it.
#[derive(Debug)]
struct Rib {
    /// The lines across it, each with its middle.
    across: Vec<(Point2, Point2, Point2)>,
    wide: f64,
    at: Point2,
    z: f64,
    faces: Vec<String>,
    level: bool,
}

impl Rib {
    fn bbox(&self) -> (Point2, Point2) {
        let ends = self.across.iter().flat_map(|(p, q, _)| [*p, *q]);
        ends.fold(
            (
                Point2::new(f64::INFINITY, f64::INFINITY),
                Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
            ),
            |(lo, hi), p| {
                (
                    Point2::new(lo.x().min(p.x()), lo.y().min(p.y())),
                    Point2::new(hi.x().max(p.x()), hi.y().max(p.y())),
                )
            },
        )
    }

    fn area(&self) -> f64 {
        let (lo, hi) = self.bbox();
        (hi.x() - lo.x()) * (hi.y() - lo.y())
    }

    /// Whether some lines of both are as near as `by`.
    fn meets(&self, o: &Rib, by: f64) -> bool {
        let near = |p: &(Point2, Point2, Point2)| o.across.iter().any(|q| p.2.distance(q.2) < by);
        self.across.iter().any(near)
    }

    fn take(&mut self, o: Rib) {
        if o.wide > self.wide {
            (self.wide, self.at) = (o.wide, o.at);
        }
        self.across.extend(o.across);
        self.level |= o.level;
        for f in o.faces {
            if !self.faces.contains(&f) {
                self.faces.push(f);
            }
        }
    }
}

/// How far apart the lines across a rib are, mm.
const LINES: f64 = 0.5;

/// The ribs in the area `a`: where two sides of it that the tool made, the
/// edge of `swept`, are opposite each other with nothing but `a` between them.
/// The width is that of the largest circle there. A rib is longer than it is
/// wide, unless it is most of the area: a notch between two passes that go past
/// the same edge is none.
fn between(a: &Region2, swept: &Region2) -> Vec<Rib> {
    const ON: f64 = 0.05;
    let mut runs: Vec<(f64, Rib)> = Vec::new();
    let mut go_on = false;
    for s in a.segs() {
        let n = (s.length() / LINES).ceil().clamp(1.0, 4000.0) as usize;
        for i in 0..n {
            let line = || {
                let t = (i as f64 + 0.5) / n as f64;
                let p = s.point_at(t);
                if swept.boundary_distance(p) > ON {
                    return None;
                }
                // The material is on the left of its outline.
                let inward = crate::path2::left(crate::path2::seg_tangent(&s, t));
                let from = p + inward * 1e-4;
                let across = a.clip_line(from, inward);
                let (_, w) = (across.into_iter()).find(|(t0, t1)| *t0 <= 0.0 && *t1 > 0.0)?;
                let q = from + inward * w;
                if swept.boundary_distance(q) > ON {
                    return None;
                }
                // The side over there looks back.
                let (_, other, t) = (a.segs())
                    .map(|s| {
                        let t = crate::path2::seg_closest(&s, q);
                        (s.point_at(t).distance(q), s, t)
                    })
                    .min_by(|x, y| x.0.total_cmp(&y.0))?;
                let back = crate::path2::left(crate::path2::seg_tangent(&other, t));
                (back.dot(inward) < -0.7).then_some((p, q, p + inward * (0.5 * w)))
            };
            let Some((p, q, mid)) = line() else {
                go_on = false;
                continue;
            };
            let wide = 2.0 * a.boundary_distance(mid);
            let long = s.length() / n as f64;
            match runs.last_mut().filter(|_| go_on) {
                Some((l, r)) => {
                    *l += long;
                    r.across.push((p, q, mid));
                    if wide > r.wide {
                        (r.wide, r.at) = (wide, mid);
                    }
                }
                None => runs.push((
                    long,
                    Rib {
                        across: vec![(p, q, mid)],
                        wide,
                        at: mid,
                        z: 0.0,
                        faces: Vec::new(),
                        level: false,
                    },
                )),
            }
            go_on = true;
        }
    }
    // Each rib is seen from both of its sides.
    let all: f64 = runs.iter().map(|(l, r)| 0.5 * l * r.wide).sum();
    let most = a.area() < 2.0 * all;
    let mut out: Vec<Rib> = Vec::new();
    for (_, r) in runs.into_iter().filter(|(l, r)| most || *l > r.wide) {
        match out.iter_mut().find(|o| o.meets(&r, 3.0 * LINES)) {
            Some(o) => o.take(r),
            None => out.push(r),
        }
    }
    out
}

/// The warning about material that the tool leaves standing over lower ground
/// that is not picked, between its passes on both sides. `swept` is what it
/// clears at each step of each pocket, and `picked` says which faces need not
/// be offered.
pub(crate) fn ribs(
    input: &StrategyInput,
    pockets: &[Pocket],
    grounds: &[Vec<Ground>],
    swept: &[Vec<Region2>],
    picked: &dyn Fn(&str) -> bool,
    tol: f64,
) -> Option<Diagnostic> {
    let steps: Vec<(f64, &Ground, &Region2)> = (pockets.iter().zip(grounds).zip(swept))
        .flat_map(|((k, g), swept)| k.steps.iter().zip(g).zip(swept))
        .map(|((s, g), swept)| (s.0, g, swept))
        .collect();
    let mut zs: Vec<f64> = (steps.iter())
        .filter(|(_, g, swept)| !swept.is_empty() && g.is_open())
        .map(|s| s.0)
        .collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() <= 2e-3);
    let mut found: Vec<Rib> = Vec::new();
    for z in zs {
        // What another pocket clears at this height or below it stands no more.
        let low = || steps.iter().filter(|s| s.0 <= z + 2e-3);
        let here = || low().filter(|s| s.0 >= z - 2e-3);
        // A failure here is no reason to refuse the toolpath.
        let more = crate::region::catch_quiet(|| {
            let g = Ground {
                walls: all_of(here().map(|s| s.1.walls.clone())),
                error: here().map(|s| s.1.error).fold(0.0, f64::max),
                floors: all_of(low().map(|s| s.1.floors.clone())),
                drawn: Region2::empty(),
                top: here().map(|s| s.1.top).fold(z, f64::max),
            };
            let swept = all_of(low().map(|s| s.2.clone()));
            ribs_of(input, z, &g, &swept, picked, tol).unwrap_or_default()
        });
        match more {
            Ok(more) => {
                // One that goes on below a higher floor is there once.
                for r in more {
                    if !found.iter().any(|o| o.meets(&r, 3.0 * LINES)) {
                        found.push(r);
                    }
                }
            }
            Err(e) if e.is::<crate::Cancelled>() => std::panic::resume_unwind(e),
            Err(_) => {}
        }
    }
    found.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let largest = found.first()?;
    let (lo, hi) = largest.bbox();
    let place = |r: &Rib| format!("({:.3}, {:.3}, {:.3})", r.at.x(), r.at.y(), r.z);
    let count = match found.len() {
        1 => String::new(),
        n => format!(" There are {n} such places, and this is the largest."),
    };
    let level = if found.iter().any(|r| r.level) {
        ". A face among them that is level is then a floor too, and is cut to its own depth"
    } else {
        ""
    };
    let message = format!(
        "the passes beside lower ground that is not picked do not meet: material stands above the \
         floor over an area of {:.1} x {:.1} mm, up to {:.2} mm between the passes, at {}.{count} \
         Pick the lower faces there as well to mill it away{level}",
        hi.x() - lo.x(),
        hi.y() - lo.y(),
        largest.wide,
        place(largest),
    );
    let mut faces: Vec<String> = Vec::new();
    for f in found.iter().flat_map(|r| &r.faces) {
        if !faces.contains(f) {
            faces.push(f.clone());
        }
    }
    let at = found.iter().map(|r| [r.at.x(), r.at.y(), r.z]).collect();
    Some(
        Diagnostic::warning("cam.geometry.rib_left", message)
            .with_places(at)
            .with_faces(faces),
    )
}

fn ribs_of(
    input: &StrategyInput,
    z: f64,
    g: &Ground,
    swept: &Region2,
    picked: &dyn Fn(&str) -> bool,
    tol: f64,
) -> Result<Vec<Rib>, RegionFailure> {
    let most = g.top + tol.max(input.geometry.tol_model());
    // What lies between two passes is inside the rectangle round them.
    let near = rect_round(swept, 0.0);
    let lower: Vec<(Lower, bool)> = lower_beside(
        input.geometry,
        &g.floors,
        &near,
        most,
        picked,
        tol,
        input.monitor,
    )?;
    let mut ground = Region2::empty();
    for (l, _) in lower.iter().filter(|(l, _)| !l.area.is_empty()) {
        // Without the slits between two outlines of one edge.
        let one = l.area.try_offset(0.5 * tol)?;
        ground = if ground.is_empty() {
            one
        } else {
            ground.try_union(&one)?
        };
    }
    if ground.is_empty() {
        return Ok(Vec::new());
    }
    let walls = g.walls.try_offset(g.error)?;
    let mut left = ground.try_subtract(swept)?.try_subtract(&walls)?;
    // What stays over a floor is in a corner that the tool does not reach.
    left = left.try_subtract(&g.floors)?;
    let stock = (input.in_process).filter(|s| s.frame == StockFrame::Planar);
    if let Some(st) = stock {
        let t = st.rest_tolerance(tol);
        left = left.try_intersect(&st.above(rest_level(z, t)))?;
    } else if let Some(b) = input.stock {
        if b.max.z() <= z + tol {
            return Ok(Vec::new());
        }
        left = left.try_intersect(&Region2::rect(b.min.x(), b.min.y(), b.max.x(), b.max.y()))?;
    }
    // A rib thinner than a tenth of a millimetre breaks off by itself.
    let least = (2.0 * tol).max(0.05);
    let core = left.try_offset(-least)?;
    let mut out = Vec::new();
    for c in areas(&core) {
        crate::monitor::check(input.monitor);
        let area = c.try_offset(least)?;
        for mut rib in between(&area, swept) {
            rib.z = z;
            let mut large = Vec::new();
            for (l, level) in &lower {
                // Under the rib, or between it and the floor.
                let under = |(p, q, _): &(Point2, Point2, Point2)| {
                    let (lo, hi) = to_floors(&g.floors, *p, *q);
                    let along = l.area.clip_line(*p, (*q - *p) * (1.0 / p.distance(*q)));
                    (along.iter()).any(|(a, b)| b.min(hi) - a.max(lo) > 0.05)
                };
                if l.area.is_empty() {
                    continue;
                }
                match rib.across.iter().filter(|a| under(a)).count() {
                    0 => {}
                    // A rib that only ends over a level face, such as at the
                    // mouth of a channel, is no reason to clear all of it.
                    n if *level && 2 * n < rib.across.len() => large.push(l.id.clone()),
                    _ => {
                        rib.faces.push(l.id.clone());
                        rib.level |= *level;
                    }
                }
            }
            if rib.faces.is_empty() {
                rib.level = !large.is_empty();
                rib.faces = large;
            }
            out.push(rib);
        }
    }
    Ok(out)
}

/// The part of the line from `p` to `q`, by its distance from `p`, with what
/// goes on to the next floor on both sides. Where there is none it ends at the
/// rib.
fn to_floors(floors: &Region2, p: Point2, q: Point2) -> (f64, f64) {
    let w = p.distance(q);
    let on = floors.clip_line(p, (q - p) * (1.0 / w));
    let lo = (on.iter().map(|f| f.1))
        .filter(|t| *t <= 0.05)
        .fold(f64::NEG_INFINITY, f64::max);
    let hi = (on.iter().map(|f| f.0))
        .filter(|t| *t >= w - 0.05)
        .fold(f64::INFINITY, f64::min);
    let or = |t: f64, e: f64| if t.is_finite() { t } else { e };
    (or(lo, 0.0), or(hi, w))
}

/// The warning that the edges are closed because of `why`.
pub(crate) fn closed(why: &str) -> Diagnostic {
    Diagnostic::warning(
        "cam.geometry.edges_closed",
        format!(
            "the edges of the floors are walls here, also where the part is lower beside them: \
             {why}"
        ),
    )
}

/// `free`, where the walls let the centre be, without its rim. An edge of an
/// area of centres goes along a wall where it is outside this.
pub(crate) fn inner(free: &Region2, tol: f64) -> Region2 {
    free.offset(-2.0 * tol)
}
