// SPDX-License-Identifier: MIT OR Apache-2.0

//! The drop query (D07 §2–§3): highest tool position along −Z, by
//! best-first branch and bound over the primitive BVH.

use super::geom::{Prim, QueryGeometry, SubBox};
use super::profile::Cutter;
use super::proof::{self, Bowl};
use super::solve::{self, Axis, Contact, ContactOn, Seeding, SolveStats};
use fluut_geom::Aabb3;

/// Options of a drop query.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct DropOptions {
    pub seeding: Seeding,
    /// Stop when no bound beats the best contact by more than this (mm).
    pub slack: f64,
    /// Ignore contacts below this tip height.
    pub floor: f64,
    /// Stop at the first contact at or above this tip height: the result
    /// is then some contact that high, not the highest.
    pub ceiling: f64,
    /// Search the boundaries of faces whose contact fell outside their trim
    /// (see [`drop`]). Off, a model gap between edges can be missed; the
    /// query is then much cheaper over holes.
    pub rims: bool,
}

impl Default for DropOptions {
    fn default() -> Self {
        DropOptions {
            seeding: Seeding::default(),
            slack: 1e-7,
            floor: f64::NEG_INFINITY,
            ceiling: f64::INFINITY,
            rims: true,
        }
    }
}

/// Upper bound of `p.z − h(d(p))` over a box; −∞ outside the footprint
/// (as far as [`Axis::reach`]).
pub fn bound(b: &Aabb3, ax: Axis, c: &Cutter) -> f64 {
    let dx = (b.min.x() - ax.x).max(ax.x - b.max.x()).max(0.0);
    let dy = (b.min.y() - ax.y).max(ax.y - b.max.y()).max(0.0);
    let d = libm::hypot(dx, dy);
    if d > ax.reach(c) {
        f64::NEG_INFINITY
    } else {
        b.max.z() - c.h(d.min(c.radius()))
    }
}

/// [`bound`] over the sub-boxes of a B-spline patch or edge: the highest
/// bound of any of them, which is at most the bound of the whole box.
pub fn sub_bound(subs: &[SubBox], ax: Axis, c: &Cutter) -> f64 {
    // A cell's bound is at most its top (`h ≥ 0` in the footprint), so a
    // cell whose top does not beat the best so far cannot change the
    // maximum and is skipped.
    let mut best = f64::NEG_INFINITY;
    for b in subs {
        if f64::from(b.max_z) > best {
            best = best.max(cell_bound(b, ax, c));
        }
    }
    best
}

pub(super) fn cell_bound(b: &SubBox, ax: Axis, c: &Cutter) -> f64 {
    let dx = (f64::from(b.min_x) - ax.x)
        .max(ax.x - f64::from(b.max_x))
        .max(0.0);
    let dy = (f64::from(b.min_y) - ax.y)
        .max(ax.y - f64::from(b.max_y))
        .max(0.0);
    // `hypot` is at least the larger side: such a cell is out of reach.
    let reach = ax.reach(c);
    if dx.max(dy) > reach {
        return f64::NEG_INFINITY;
    }
    let d = libm::hypot(dx, dy);
    if d <= reach {
        f64::from(b.max_z) - c.h(d.min(c.radius()))
    } else {
        f64::NEG_INFINITY
    }
}

/// Highest contact on primitive `i`.
pub fn solve_prim(
    g: &QueryGeometry,
    i: u32,
    ax: Axis,
    c: &Cutter,
    seeding: &Seeding,
    stats: &mut SolveStats,
) -> Option<Contact> {
    match g.prims[i as usize] {
        Prim::Vertex(v) => {
            stats.vertices += 1;
            solve::vertex(g, v, ax, c)
        }
        Prim::Edge(e) => {
            stats.edges += 1;
            if seeding.split_edges {
                solve::edge_split(g, e, ax, c)
            } else {
                solve::edge(g, e, ax, c)
            }
        }
        Prim::Face { face, uv } => solve::face(g, face, uv, g.prim_box(i), ax, c, seeding, stats),
    }
}

/// The highest tool position with its axis through `(x, y)`, or `None` if
/// nothing above `opts.floor` is under the tool.
pub fn drop(
    g: &QueryGeometry,
    c: &Cutter,
    x: f64,
    y: f64,
    opts: &DropOptions,
    stats: &mut SolveStats,
) -> Option<Contact> {
    let ax = Axis { x, y };
    let mut best: Option<Contact> = None;
    // Face primitives that may hold a higher contact than their solve gave,
    // with their faces.
    let mut open: Vec<(u32, u32)> = Vec::new();
    // Faces whose highest stationary point is outside their trim, with its τ.
    let mut trimmed: Vec<(u32, f64)> = Vec::new();
    g.bvh.best_first_refined(
        opts.floor,
        |b| bound(b, ax, c) - opts.slack,
        // A B-spline patch or edge goes back into the queue under the
        // bound of its sub-boxes, so that the primitives are solved in the
        // order of the tighter bounds and those that cannot beat the best
        // contact are never solved.
        |i, bound| {
            let subs = g.sub_boxes(i);
            if subs.is_empty() {
                bound
            } else {
                bound.min(sub_bound(subs, ax, c) - opts.slack)
            }
        },
        |i, _| {
            let r = match g.prims[i as usize] {
                Prim::Face { face, uv } => {
                    let (r, seen) = solve::face_trimmed(
                        g,
                        face,
                        uv,
                        g.prim_box(i),
                        ax,
                        c,
                        &opts.seeding,
                        stats,
                    );
                    if !seen.settled {
                        open.push((i, face));
                    }
                    if seen.trimmed > r.map_or(f64::NEG_INFINITY, |r| r.tau) {
                        trimmed.push((face, seen.trimmed));
                    }
                    r
                }
                _ => solve_prim(g, i, ax, c, &opts.seeding, stats),
            }?;
            if r.tau > opts.floor && best.is_none_or(|b| r.tau > b.tau) {
                best = Some(r);
            }
            // At the ceiling nothing more is needed: end the search.
            Some(if r.tau >= opts.ceiling {
                f64::INFINITY
            } else {
                r.tau
            })
        },
    );
    let have = |best: Option<Contact>| best.map_or(opts.floor, |b| b.tau.max(opts.floor));
    // The boundary of such a face, where it beats every contact by more
    // than the trim chord: the edges missed it (a model gap).
    let floor = best.map_or(opts.floor, |b| b.tau.max(opts.floor));
    if opts.rims && floor < opts.ceiling {
        // Highest τ first per face, so `dedup` keeps it.
        trimmed.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        trimmed.dedup_by(|a, b| a.0 == b.0);
        for (face, t) in trimmed {
            if t <= floor + g.trim_chord {
                continue;
            }
            stats.rims += 1;
            let base = floor + g.trim_chord;
            let above = best.map_or(base, |b| b.tau.max(base));
            if let Some(r) = solve::rim(g, face, ax, c, above)
                && r.tau > floor + g.trim_chord
                && best.is_none_or(|b| r.tau > b.tau)
            {
                best = Some(r);
            }
        }
    }
    // The rest is proof: no face solved from seeds has a contact higher
    // than the best, or that contact is taken (see `proof`).
    for (i, face) in open {
        if have(best) >= opts.ceiling {
            break;
        }
        if let Some(r) = prove(g, i, face, ax, c, have(best), best.as_ref(), stats) {
            stats.missed += 1;
            best = Some(r);
        }
    }
    best
}

/// The contact of face primitive `i` above `floor` that its solve missed, if
/// there is one ([`proof::above`]).
#[allow(clippy::too_many_arguments)]
fn prove(
    g: &QueryGeometry,
    i: u32,
    face: u32,
    ax: Axis,
    c: &Cutter,
    floor: f64,
    best: Option<&Contact>,
    stats: &mut SolveStats,
) -> Option<Contact> {
    let q = g.faces[face as usize].as_ref()?;
    let surface = |f: u32| &g.body.surfaces[g.body.faces[f as usize].surface as usize];
    let bowl = best.and_then(|b| {
        let on = match b.on {
            ContactOn::Face { face, .. } => Some(surface(face)),
            _ => None,
        };
        Bowl::at(b, on, ax, c)
    });
    let (starts, subs) = (g.starts(i), g.sub_boxes(i));
    proof::above(
        q,
        face,
        surface(face),
        starts,
        subs,
        ax,
        c,
        floor,
        best,
        bowl,
        stats,
    )
}

/// As [`drop`], but solves every primitive (no pruning); for tests.
pub fn drop_all(
    g: &QueryGeometry,
    c: &Cutter,
    x: f64,
    y: f64,
    seeding: &Seeding,
    stats: &mut SolveStats,
) -> Option<Contact> {
    let ax = Axis { x, y };
    let mut best: Option<Contact> = None;
    for i in 0..g.prims.len() as u32 {
        if let Some(r) = solve_prim(g, i, ax, c, seeding, stats)
            && best.is_none_or(|b| r.tau > b.tau)
        {
            best = Some(r);
        }
    }
    for i in 0..g.prims.len() as u32 {
        if let Prim::Face { face, .. } = g.prims[i as usize]
            && let floor = best.map_or(f64::NEG_INFINITY, |b| b.tau)
            && let Some(r) = prove(g, i, face, ax, c, floor, best.as_ref(), stats)
        {
            best = Some(r);
        }
    }
    best
}
