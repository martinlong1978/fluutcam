// SPDX-License-Identifier: MIT OR Apache-2.0

//! The depth of each thing that a 2-D toolpath cuts (#169). A height that
//! refers to the selection is that of the floor or chain that is cut, as for
//! the holes of `drill` and `bore`: one toolpath may have picks of different
//! depth, and none is cut to the depth of another.

use crate::chain::{Chain, Piece};
use crate::copies::{Use, distinct, same_way};
use crate::drive::{areas, nest};
use crate::holes::shortest_order;
use crate::layout::levels;
use crate::region::Region2;
use crate::strategy::places;
use crate::toolpath::StrategyInput;
use fluut_geom::{Interval, Point2, Point3};
use fluut_model::Diagnostic;
use fluut_model::resolve::{HeightEnv, Order, ResolvedHeights, ResolvedParams};

/// Bottoms this close are the same, mm: the corners of a flat of a mesh are
/// not at exactly one height.
const SAME: f64 = 1e-3;

/// The most that the edges of one loop may differ in height and still be one
/// level, mm, however coarse the machining tolerance is.
const LEVEL: f64 = 0.1;

/// How far apart in height the edges of one loop may be: the machining
/// tolerance, and not the model tolerance alone, because edges of real CAD
/// files stand a few micrometres off, which the model tolerance of an exact
/// body (0.0001 mm) would refuse. A step within the machining tolerance is
/// no more than any cut may be out. A tolerance set coarse for roughing
/// stops at [`LEVEL`], so that it does not hide a real step.
pub(crate) fn level_within(input: &StrategyInput, p: &ResolvedParams) -> f64 {
    let tol = p.passes.machining_tolerance.max(1e-4);
    tol.min(LEVEL).max(input.geometry.tol_model())
}

/// A height that says how deep a toolpath cuts.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Depth {
    Bottom,
    /// Of a V-carving, whose depth is measured down from it.
    Top,
}

/// The error that the edges of one picked loop or chain, which lie at the
/// heights `z`, do not say how deep to cut, when `of` is taken from the
/// selection (#240). `at` is the lowest place.
pub(crate) fn not_level(
    input: &StrategyInput,
    p: &ResolvedParams,
    of: Depth,
    z: Interval,
    at: Point3,
    closed: bool,
) -> Option<Diagnostic> {
    let (spec, name, field, say) = match of {
        Depth::Bottom => (
            &p.heights.bottom,
            "Bottom",
            "heights.bottom",
            "how deep to cut",
        ),
        Depth::Top => (&p.heights.top, "Top", "heights.top", "where the surface is"),
    };
    if spec.named() != Some("selection") || z.hi - z.lo <= level_within(input, p) {
        return None;
    }
    // As typed from Model top; never "-0.000".
    let offset = |h: f64| {
        let o = h - input.env.model_top;
        if o.abs() < 5e-4 { 0.0 } else { o }
    };
    let what = if closed { "loop" } else { "chain" };
    let message = format!(
        "the edges of a picked {what} are not at one height: they lie between Z {:.3} and Z \
         {:.3}, the lowest about {}, so `Selection` does not say {say}. Choose another reference \
         for {name}, such as Model top, and give the offset: {:.3} mm is the highest of these \
         edges, {:.3} mm the lowest",
        z.lo,
        z.hi,
        places(&[at]),
        offset(z.hi),
        offset(z.lo),
    );
    let d = Diagnostic::error("cam.geometry.chain_heights", message);
    Some(d.at(field).with_places(vec![[at.x(), at.y(), at.z()]]))
}

/// The errors of [`not_level`] for the `chains` joined from picked `curves`
/// and picked `walls`. Walls have a height range by nature: a chain with a
/// wall in it is refused only where a picked edge of it goes below the foot
/// of its walls.
pub(crate) fn uneven<'a>(
    input: &StrategyInput,
    p: &ResolvedParams,
    of: Depth,
    chains: impl IntoIterator<Item = &'a Chain>,
    curves: &[Piece],
    walls: &[Piece],
) -> Vec<Diagnostic> {
    let join = input.geometry.tol_model().max(1e-5);
    let within = level_within(input, p);
    let mut out = Vec::new();
    for ch in chains {
        if ch.z.hi - ch.z.lo <= within {
            continue;
        }
        let middle = |q: &Piece| q.segs[q.segs.len() / 2].point_at(0.5);
        let on = |q: &&Piece| {
            !q.segs.is_empty()
                && q.z.lo >= ch.z.lo - within
                && q.z.hi <= ch.z.hi + within
                && ch.path.closest(middle(q)).1 <= join
        };
        let lowest = |v: &'_ [Piece]| {
            v.iter()
                .filter(on)
                .min_by(|a, b| a.z.lo.total_cmp(&b.z.lo))
                .map(|q| (middle(q), q.z.lo))
        };
        let edge = lowest(curves);
        if let Some(wall) = lowest(walls)
            && edge.is_none_or(|e| e.1 >= wall.1 - within)
        {
            continue;
        }
        let (xy, z) = edge.unwrap_or((ch.path.start(), ch.z.lo));
        let at = Point3::new(xy.x(), xy.y(), z);
        out.extend(not_level(input, p, of, ch.z, at, ch.path.closed));
    }
    out
}

/// `chains` without the closed ones that are islands in others: an area has
/// the height of its outer loop, so an island gives no depth.
pub(crate) fn outer_chains(chains: &[Chain], tol: f64) -> Vec<&Chain> {
    let once = distinct(chains.to_vec(), tol, Use::Nest).chains;
    let drawn = nest(once.iter().map(Chain::ccw_loop).collect());
    let islands: Vec<&Chain> = (drawn.loops.iter().zip(&once))
        .filter(|(l, c)| c.path.closed && !l.is_ccw())
        .map(|(_, c)| c)
        .collect();
    (chains.iter())
        .filter(|c| {
            !islands
                .iter()
                .any(|i| same_way(&i.path.segs, &c.path.segs, tol))
        })
        .collect()
}

/// The heights with `z` as the selection.
pub(crate) fn heights_at(
    input: &StrategyInput,
    p: &ResolvedParams,
    z: Interval,
) -> Result<ResolvedHeights, Diagnostic> {
    p.heights.resolve(&HeightEnv {
        selection: Some((z.lo, z.hi)),
        ..input.env.clone()
    })
}

/// The bottom height of a pick at `z`, which `what` names, below `top`.
pub(crate) fn bottom_at(
    input: &StrategyInput,
    p: &ResolvedParams,
    z: Interval,
    top: f64,
    what: &str,
) -> Result<f64, Diagnostic> {
    let bottom = heights_at(input, p, z)?.bottom;
    if bottom < top {
        return Ok(bottom);
    }
    Err(Diagnostic::error(
        "param.heights.order",
        format!(
            "the bottom of {what} at Z {:.3} is at Z {bottom:.3}, which is not below the top \
             height at Z {top:.3}: raise the top, or leave this pick out",
            z.lo
        ),
    )
    .at("heights"))
}

/// Floors that meet, and are cleared together from the top down to the depth
/// of each.
#[derive(Clone, Debug)]
pub(crate) struct Pocket {
    /// The depths, the highest first, each with what is cleared above it and
    /// below the one before: every floor that is as deep, or deeper.
    pub steps: Vec<(f64, Region2)>,
}

/// One level of a [`Pocket`].
#[derive(Copy, Clone, Debug)]
pub(crate) struct Level {
    pub z: f64,
    /// The level above, or the top.
    pub from: f64,
    /// Index into [`Pocket::steps`].
    pub step: usize,
}

impl Pocket {
    /// The levels from `top` down, with `leave` on every floor.
    pub fn levels(&self, top: f64, leave: f64, step_down: Option<f64>) -> Vec<Level> {
        let mut out = Vec::new();
        let mut from = top;
        for (step, (bottom, _)) in self.steps.iter().enumerate() {
            for z in levels(from, bottom + leave, step_down, None) {
                out.push(Level { z, from, step });
                from = z;
            }
        }
        out
    }
}

/// The pockets of closed `chains` and `floors`, each cut to its own bottom
/// height. Loops of chains inside others are islands; an area between loops
/// has the height of its outer loop. A loop that is there twice counts once.
///
/// Floors that meet are one pocket: the step between them is not a wall for
/// the higher one. With one depth for all there is one pocket of everything.
pub(crate) fn pockets(
    input: &StrategyInput,
    p: &ResolvedParams,
    top: f64,
    chains: &[Chain],
    floors: Vec<(Region2, Interval)>,
    tol: f64,
) -> Result<Vec<Pocket>, Diagnostic> {
    let chains = distinct(chains.to_vec(), 0.5 * tol, Use::Nest).chains;
    let drawn = nest(chains.iter().map(|c| c.ccw_loop()).collect());
    // `nest` keeps the order of the loops, and `areas` that of the outer ones.
    let outer = (drawn.loops.iter().zip(&chains))
        .filter(|(l, _)| l.is_ccw())
        .map(|(_, c)| c.z);
    let mut parts: Vec<(f64, Region2)> = Vec::new();
    for (a, z) in areas(&drawn).into_iter().zip(outer) {
        parts.push((bottom_at(input, p, z, top, "the curves")?, a));
    }
    for (f, z) in &floors {
        parts.push((bottom_at(input, p, *z, top, "the floor")?, f.clone()));
    }
    let (lo, hi) = parts
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.0), hi.max(p.0))
        });
    if hi - lo <= SAME {
        let mut clear = drawn;
        for (f, _) in floors {
            clear = if clear.is_empty() { f } else { clear.union(&f) };
        }
        let lo = if lo.is_finite() { lo } else { top };
        return Ok(vec![Pocket {
            steps: vec![(lo, clear)],
        }]);
    }
    // Floors of an odd shape can be in more than one piece.
    let parts: Vec<(f64, Region2)> = parts
        .iter()
        .flat_map(|(z, r)| areas(r).into_iter().map(|a| (*z, a)))
        .collect();
    let mut group: Vec<usize> = (0..parts.len()).collect();
    for i in 0..parts.len() {
        for j in 0..i {
            if group[i] != group[j] && meet(&parts[i].1, &parts[j].1) {
                let (a, b) = (group[i].min(group[j]), group[i].max(group[j]));
                group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
            }
        }
    }
    let mut out = Vec::new();
    for g in 0..parts.len() {
        let own: Vec<&(f64, Region2)> = (parts.iter().zip(&group))
            .filter(|(_, k)| **k == g)
            .map(|(p, _)| p)
            .collect();
        if !own.is_empty() {
            out.push(pocket(&own, tol));
        }
    }
    Ok(out)
}

/// The pocket of `parts` that meet.
fn pocket(parts: &[&(f64, Region2)], tol: f64) -> Pocket {
    let mut zs: Vec<f64> = parts.iter().map(|p| p.0).collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    // The highest and the lowest of each depth.
    let mut depths: Vec<(f64, f64)> = Vec::new();
    for z in zs {
        match depths.last_mut() {
            Some(d) if d.0 - z <= SAME => d.1 = z,
            _ => depths.push((z, z)),
        }
    }
    let joined = |v: Vec<&Region2>| -> Region2 {
        v.into_iter().fold(Region2::empty(), |acc, r| {
            if acc.is_empty() {
                r.clone()
            } else {
                acc.union(r)
            }
        })
    };
    let steps = depths
        .iter()
        .enumerate()
        .map(|(k, &(_, z))| {
            let above = |b: f64| k > 0 && b > z + SAME;
            let of = |up: bool| {
                (parts.iter())
                    .filter(|p| above(p.0) == up)
                    .map(|p| &p.1)
                    .collect::<Vec<_>>()
            };
            let mut clear = joined(of(false));
            // A floor that hangs over a deeper one is not cut away for it.
            let over = joined(of(true));
            if !over.is_empty() && !clear.intersect(&over).offset(-tol).is_empty() {
                clear = clear.subtract(&over);
            }
            (z, clear)
        })
        .collect();
    Pocket { steps }
}

/// The order of the areas of every level, as `[pocket, level, area]`, with
/// `counts` areas on each level: level by level over all pockets, or area by
/// area. Where the areas change from level to level, with rest machining and
/// where floors of different depth meet, `by_area` goes pocket by pocket, or
/// with rest machining and one depth level by level.
pub(crate) fn in_order(
    lays: &[Vec<Level>],
    counts: &[Vec<usize>],
    order: Order,
    rest: bool,
) -> Vec<[usize; 3]> {
    let mut out = Vec::new();
    for (k, (lay, counts)) in lays.iter().zip(counts).enumerate() {
        let same = !rest && lay.iter().all(|l| l.step == 0);
        if order == Order::ByArea && same {
            for a in 0..counts.first().copied().unwrap_or(0) {
                out.extend((0..lay.len()).map(|l| [k, l, a]));
            }
        } else {
            for (l, n) in counts.iter().enumerate() {
                out.extend((0..*n).map(|a| [k, l, a]));
            }
        }
    }
    if order == Order::ByLevel {
        // Stable: pockets and areas keep their order on a level.
        out.sort_by(|a, b| lays[b[0]][b[1]].z.total_cmp(&lays[a[0]][a[1]].z));
    }
    out
}

/// The areas of [`in_order`] put so that the way between them is short, from
/// `from` on: with `by_level` those of each height, and with `by_area` what is
/// cut from top to bottom at one place, pocket after pocket. `middle` is
/// where an area is; one without passes has none.
pub(crate) fn shortest(
    order: Vec<[usize; 3]>,
    lays: &[Vec<Level>],
    how: Order,
    from: Point2,
    middle: impl Fn([usize; 3]) -> Option<Point2>,
) -> Vec<[usize; 3]> {
    let z = |[k, l, _]: [usize; 3]| lays[k][l].z;
    // What stays together: the areas of one level of a pocket, or one area at
    // each level.
    let mut units: Vec<Vec<[usize; 3]>> = Vec::new();
    for at in order.into_iter().filter(|at| middle(*at).is_some()) {
        let column = |u: &Vec<[usize; 3]>| {
            u.last().is_some_and(|b| {
                how == Order::ByArea && b[0] == at[0] && b[2] == at[2] && b[1] + 1 == at[1]
            })
        };
        match units.last_mut() {
            Some(u) if column(u) => u.push(at),
            _ => units.push(vec![at]),
        }
    }
    // Units that may change places: at one height, or anywhere when each has
    // all its levels.
    let whole = |u: &Vec<[usize; 3]>| {
        let last = u.last().map_or(0, |a| a[1]);
        u[0][1] == 0 && last + 1 == lays[u[0][0]].len()
    };
    let free = |a: &Vec<[usize; 3]>, b: &Vec<[usize; 3]>| match how {
        Order::ByLevel => z(a[0]) == z(b[0]),
        Order::ByArea => (whole(a) && whole(b)) || (a[0][0] == b[0][0] && a[0][1] == b[0][1]),
    };
    let mut out = Vec::new();
    let mut here = from;
    let mut rest = units.as_slice();
    while let Some(a) = rest.first() {
        let n = rest.iter().take_while(|b| free(a, b)).count();
        let (now, later) = rest.split_at(n);
        rest = later;
        let at: Vec<Point2> = now.iter().filter_map(|u| middle(u[0])).collect();
        for i in shortest_order(&at, here) {
            here = at[i];
            out.extend(now[i].iter().copied());
        }
    }
    out
}

/// `(chain, level)` for the levels `lays` of each chain, the highest first.
pub(crate) fn by_level(lays: &[Vec<f64>]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = (lays.iter().enumerate())
        .flat_map(|(c, zs)| (0..zs.len()).map(move |l| (c, l)))
        .collect();
    out.sort_by(|a, b| lays[b.0][b.1].total_cmp(&lays[a.0][a.1]));
    out
}

/// Whether two areas touch along an edge or lie over each other.
fn meet(a: &Region2, b: &Region2) -> bool {
    let near = |(lo, hi): (Point2, Point2), (l, h): (Point2, Point2)| {
        lo.x() <= h.x() + SAME
            && l.x() <= hi.x() + SAME
            && lo.y() <= h.y() + SAME
            && l.y() <= hi.y() + SAME
    };
    near(a.bbox(), b.bbox()) && areas(&a.union(b)).len() < areas(a).len() + areas(b).len()
}
