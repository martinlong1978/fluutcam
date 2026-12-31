// SPDX-License-Identifier: MIT OR Apache-2.0

//! Passes at an even distance along the tool-centre surface (D09 §4.7).
//!
//! Pass 0 is the line where the cut ends on the mesh of that surface
//! ([`Skin`]): the outline of the picked faces, as the places from which the
//! tool touches them. Pass k + 1 is the line of all places, not yet passed,
//! that are one stepover from the nearest point of pass k, in space. So each
//! of its points is exactly a stepover from the pass before it, on a flat as
//! on a wall, and every place between the two is nearer than a stepover to
//! the pass before.
//!
//! - **On the mesh.** The distance to pass k is worked out at the corners
//!   within reach and taken as linear between them. A side longer than a
//!   stepover would jump over a pass, so with coarse cells one pass gives the
//!   next few ([`ahead`]).
//! - **The middle.** Passes from two sides meet with up to two stepovers
//!   between them, and where the surface turns sharply inwards the way over
//!   it from one pass to the next is longer than the straight one. Where that
//!   leaves a place farther than [`FAR`] stepovers from every pass there is
//!   one more, along the middle: the places whose nearest points of the
//!   passes are on two sides of it.
//! - **Order.** A pass lies inside the one it came from, so the passes are a
//!   forest. Each tree is cut from its root down, one branch after the other.

use crate::monitor::{Share, check};
use crate::skin::{Near, Node, SPARE, Skin, ahead, between, nearest, on_piece, reach_of};
use fluut_geom::{Point3, Vec3};
use rayon::prelude::*;

/// The units of progress of [`Rings::new`].
pub(crate) const RINGS: u64 = 1000;

/// The farthest a place may be from the nearest pass, in stepovers, before
/// there is one more pass.
const FAR: f64 = 0.55;
/// A place this far from every pass gets one even if it is short.
const PEAK: f64 = 0.62;

/// One pass, or a piece of one, on the mesh.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    /// A closed one ends with its first point.
    pub pts: Vec<Node>,
    /// The line it came from.
    pub parent: Option<usize>,
}

impl Line {
    pub fn closed(&self) -> bool {
        self.pts.len() > 3 && self.pts[0].0 == self.pts[self.pts.len() - 1].0
    }
}

/// Key of a node of a chain, and where it is.
type Knot = (u64, Node);

fn side_key(a: u32, b: u32) -> u64 {
    u64::from(a.min(b)) << 32 | u64::from(a.max(b))
}

/// The passes over `skin`, `s` apart, in an order in which each is inside
/// what the ones before it have cut round. They run with the part that is
/// not yet passed on their left, seen from outside.
pub(crate) fn rings(
    skin: &Skin,
    s: f64,
    monitor: Option<&dyn crate::Monitor>,
    share: Option<&Share>,
) -> Vec<Line> {
    let n = skin.pts.len();
    let m = ahead(s, skin.e);
    let reach = reach_of(s, skin.e);
    // Lines this near to a straight one are taken as straight.
    let fine = skin.fine(s);
    // Per corner: still to pass, and the distance from the last pass that
    // came near it.
    let mut open = without_specks(skin, 0.25 * s);
    let mut dist = vec![f64::INFINITY; n];
    // The last round that came near it.
    let mut seen = vec![0u32; n];
    let mut round = 0;
    let all = open.iter().filter(|o| **o).count().max(1) as u64;
    let mut left = all;
    let mut lines: Vec<Line> = Vec::new();
    // Pass 0, along the ends of the cut.
    let ends: Vec<(Knot, Knot)> = (skin.tris.par_iter())
        .filter_map(|t| {
            let at = |a: u32, b: u32| -> Knot {
                let i = skin
                    .ends
                    .binary_search_by_key(&[a.min(b), a.max(b)], |e| e.0);
                let p = i.map_or(skin.pts[a as usize], |i| skin.ends[i].1);
                (
                    side_key(a, b),
                    (p, between(&skin.node(a), &skin.node(b), 0.5).1),
                )
            };
            cross(t, |i| skin.cut[i as usize], at)
        })
        .collect();
    let mut last: Vec<usize> = Vec::new();
    // The tool only brushes a face that has a shorter outline.
    let speck = |pts: &[Node]| length(pts) < 0.5 * s;
    for pts in chains(ends).into_iter().filter(|p| !speck(p)) {
        last.push(lines.len());
        lines.push(Line {
            pts: thinned(pts, fine),
            parent: None,
        });
    }
    while !last.is_empty() && left > 0 {
        check(monitor);
        round += 1;
        let mut pieces: Vec<(Point3, Point3)> = Vec::new();
        let mut of: Vec<usize> = Vec::new();
        for &l in &last {
            for w in lines[l].pts.windows(2) {
                pieces.push((w[0].0, w[1].0));
                of.push(l);
            }
        }
        let near = Near::new(&pieces, reach, skin.cubes.size, skin.cubes.origin());
        // The corners within reach.
        let found: Vec<Found> = near
            .cubes()
            .map(|(key, some)| {
                let at = skin.cubes.corners(key);
                let d = (at.clone())
                    .map(|i| {
                        nearest(&pieces, some, skin.pts[i as usize])
                            .filter(|d| d.0 <= reach)
                            .unwrap_or((f64::INFINITY, u32::MAX))
                    })
                    .collect();
                (at, d)
            })
            .filter(|(at, _)| !at.is_empty())
            .collect();
        check(monitor);
        for (at, ds) in &found {
            for (i, d) in at.clone().zip(ds) {
                if d.1 != u32::MAX {
                    dist[i as usize] = d.0;
                    seen[i as usize] = round;
                }
            }
        }
        // Parts hardly wider than a pass: their middle is enough.
        for k in (1..=m).rev() {
            let level = k as f64 * s;
            for part in parts(skin, &found, &open, &dist, &seen, round, level) {
                let peak = part.iter().map(|&i| dist[i as usize]).fold(0.0, f64::max);
                // The mesh makes the limit a little uneven: small parts
                // that are just over it are what is left of a long one.
                let small = || {
                    let first = skin.pts[part[0] as usize];
                    (part.iter()).all(|&i| (skin.pts[i as usize] - first).length() < 3.0 * s)
                };
                if peak <= level + SPARE * s || peak <= level + 2.5 * SPARE * s && small() {
                    for i in part {
                        dist[i as usize] = level;
                    }
                }
            }
        }
        // Signed: what is passed is behind the line.
        let value = |i: u32| {
            let d = dist[i as usize];
            if open[i as usize] { d } else { -d }
        };
        let mut next: Vec<usize> = Vec::new();
        for k in 1..=m {
            let level = k as f64 * s;
            let links: Vec<(Knot, Knot)> = (found.par_iter())
                .flat_map_iter(|(at, _)| {
                    skin.tris_of(at).iter().filter_map(|t| {
                        if !t.iter().any(|&i| open[i as usize]) {
                            return None;
                        }
                        let at = |a: u32, b: u32| -> Knot {
                            let (a, b) = (a.min(b), a.max(b));
                            let (x, y) = (value(a), value(b));
                            let t = ((level - x) / (y - x)).clamp(0.0, 1.0);
                            let t = if t.is_finite() { t } else { 0.5 };
                            (side_key(a, b), between(&skin.node(a), &skin.node(b), t))
                        };
                        cross(t, |i| value(i) > level, at)
                    })
                })
                .collect();
            for pts in chains(links) {
                let parent = nearest_line(&near, &pieces, &of, pts[0].0);
                if k == m {
                    next.push(lines.len());
                }
                lines.push(Line {
                    pts: thinned(pts, fine),
                    parent,
                });
            }
        }
        let far = m as f64 * s;
        for (at, _) in &found {
            for i in at.clone() {
                let i = i as usize;
                if open[i] && dist[i] <= far {
                    open[i] = false;
                    left -= 1;
                }
            }
        }
        if let Some(s) = share {
            s.reach(((all - left) as f64 / all as f64 * RINGS as f64) as u64);
        }
        last = next;
    }
    check(monitor);
    // One more of them can still leave a place on the far side of a fold.
    for _ in 0..3 {
        if !fill(&mut lines, s, skin, monitor) {
            break;
        }
    }
    if let Some(s) = share {
        s.reach(RINGS);
    }
    lines
}

/// The corners of one cube, and how far each is from which piece.
type Found = (std::ops::Range<u32>, Vec<(f64, u32)>);

/// The group `i` is in, by the lowest of its members.
fn root(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

/// The corners that are cut, without those of parts no larger than `size`
/// about a corner: the tool only brushes a face there.
fn without_specks(skin: &Skin, size: f64) -> Vec<bool> {
    let mut cut = skin.cut.clone();
    let mut up: Vec<u32> = (0..cut.len() as u32).collect();
    for t in &skin.tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if cut[a as usize] && cut[b as usize] {
                let (a, b) = (root(&mut up, a), root(&mut up, b));
                up[a.max(b) as usize] = a.min(b);
            }
        }
    }
    let of: Vec<u32> = (0..cut.len() as u32).map(|i| root(&mut up, i)).collect();
    let mut large = vec![false; cut.len()];
    for (i, &r) in of.iter().enumerate() {
        if (skin.pts[i] - skin.pts[r as usize]).length() > size {
            large[r as usize] = true;
        }
    }
    for (c, r) in cut.iter_mut().zip(of) {
        *c &= large[r as usize];
    }
    cut
}

/// The corners that are farther than `level`, by the parts of the surface
/// that they are joined in; those of this `round` only.
fn parts(
    skin: &Skin,
    found: &[Found],
    open: &[bool],
    dist: &[f64],
    seen: &[u32],
    round: u32,
    level: f64,
) -> Vec<Vec<u32>> {
    let far = |i: u32| open[i as usize] && dist[i as usize] > level;
    // By the lowest corner of the part, found through any of it.
    let mut ids: Vec<u32> = (found.iter())
        .flat_map(|(at, _)| at.clone())
        .filter(|&i| far(i) && seen[i as usize] == round)
        .collect();
    ids.sort_unstable();
    let mut up: Vec<u32> = (0..ids.len() as u32).collect();
    for (at, _) in found {
        for t in skin.tris_of(at) {
            let mut last: Option<u32> = None;
            for &i in t.iter().filter(|&&i| far(i)) {
                let Ok(k) = ids.binary_search(&i) else {
                    continue;
                };
                if let Some(l) = last {
                    let (a, b) = (root(&mut up, l), root(&mut up, k as u32));
                    up[a.max(b) as usize] = a.min(b);
                }
                last = Some(k as u32);
            }
        }
    }
    let mut out: Vec<Vec<u32>> = vec![Vec::new(); ids.len()];
    for (k, &i) in ids.iter().enumerate() {
        out[root(&mut up, k as u32) as usize].push(i);
    }
    out.retain(|p| !p.is_empty());
    out
}

/// The line the piece nearest to `p` is of.
fn nearest_line(
    near: &Near,
    pieces: &[(Point3, Point3)],
    of: &[usize],
    p: Point3,
) -> Option<usize> {
    near.nearest(pieces, p).map(|(_, i)| of[i as usize])
}

/// The piece of a line of equal height in the triangle `t` between the
/// corners that are `up` and those that are not, with the former on its left.
fn cross(
    t: &[u32; 3],
    up: impl Fn(u32) -> bool,
    at: impl Fn(u32, u32) -> Knot,
) -> Option<(Knot, Knot)> {
    let u = t.map(&up);
    // The corner by itself.
    let k = (0..3).find(|&k| u[k] != u[(k + 1) % 3] && u[k] != u[(k + 2) % 3])?;
    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
    let (x, y) = (at(a, b), at(a, c));
    Some(if u[k] { (x, y) } else { (y, x) })
}

/// The nearest point of the passes to a corner, and how far it is.
type Foot = Option<(f64, Point3)>;

/// Where the middle between two passes, or two parts of one, crosses the
/// side from `a` to `b`: the points of the passes nearest to its ends are
/// apart and in other directions.
fn middle(skin: &Skin, a: u32, b: u32, foot: &[Foot]) -> Option<Knot> {
    let (a, b) = (a.min(b), a.max(b));
    let ((da, fa), (db, fb)) = (foot[a as usize]?, foot[b as usize]?);
    let (na, nb) = (skin.node(a), skin.node(b));
    let turned = (na.0 - fa).dot(nb.0 - fb) < 0.77 * da * db;
    if !turned || (fb - fa).length() <= 0.33 * (da + db) {
        return None;
    }
    // As far from one foot as from the other: linear along the side.
    let of = |p: Point3| {
        let (u, v) = (p - fa, p - fb);
        u.dot(u) - v.dot(v)
    };
    let (x, y) = (of(na.0), of(nb.0));
    let t = if (y - x).abs() > 1e-12 {
        (-x / (y - x)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    Some((side_key(a, b), between(&na, &nb, t)))
}

/// The lines along the middle between passes where that is farther than half
/// a stepover from all of them; `near` are their `pieces`.
fn middles(
    skin: &Skin,
    near: &Near,
    pieces: &[(Point3, Point3)],
    s: f64,
    monitor: Option<&dyn crate::Monitor>,
) -> Vec<Vec<Node>> {
    let foot: Vec<Foot> = (skin.pts.par_chunks(1024))
        .flat_map_iter(|c| {
            check(monitor);
            c.iter().map(|&p| {
                near.nearest(pieces, p).map(|(d, i)| {
                    let (a, b) = pieces[i as usize];
                    (d, on_piece(p, a, b))
                })
            })
        })
        .collect();
    let links: Vec<(Knot, Knot)> = (skin.tris.par_chunks(1024))
        .flat_map_iter(|c| {
            check(monitor);
            c.iter().flat_map(|t| {
                let mut out: Vec<(Knot, Knot)> = Vec::new();
                if !t.iter().any(|&i| skin.cut[i as usize]) {
                    return out;
                }
                let far = |k: &Knot| near.nearest(pieces, k.1.0).is_some_and(|d| d.0 > 0.5 * s);
                let knots: Vec<Knot> = (0..3)
                    .filter_map(|k| middle(skin, t[k], t[(k + 1) % 3], &foot).filter(far))
                    .collect();
                match knots[..] {
                    [a, b] => out.push((a, b)),
                    [a, b, c] => {
                        let p = Point3::ORIGIN
                            + ((a.1.0 - Point3::ORIGIN)
                                + (b.1.0 - Point3::ORIGIN)
                                + (c.1.0 - Point3::ORIGIN))
                                * (1.0 / 3.0);
                        // No side has this key: its corners are not in order.
                        let key = u64::from(t[1].max(t[2])) << 32 | u64::from(t[0]);
                        let mid = (key, (p, a.1.1));
                        out.extend([a, b, c].map(|k| (k, mid)));
                    }
                    _ => {}
                }
                out
            })
        })
        .collect();
    paths(links, (0.5 * s).max(1.5 * skin.e))
}

/// Joins directed links into lines: a closed one ends with its first point.
fn chains(mut links: Vec<(Knot, Knot)>) -> Vec<Vec<Node>> {
    links.par_sort_unstable_by_key(|l| (l.0.0, l.1.0));
    let find = |k: u64| links.binary_search_by_key(&k, |l| l.0.0).ok();
    let mut to: Vec<u64> = links.iter().map(|l| l.1.0).collect();
    to.sort_unstable();
    let mut used = vec![false; links.len()];
    let mut out = Vec::new();
    // Lines with a start first, then the closed ones.
    let starts: Vec<usize> = (0..links.len())
        .filter(|&i| to.binary_search(&links[i].0.0).is_err())
        .collect();
    for i in starts.into_iter().chain(0..links.len()) {
        if used[i] {
            continue;
        }
        let mut pts = vec![links[i].0.1];
        let mut at = Some(i);
        while let Some(k) = at.filter(|&k| !used[k]) {
            used[k] = true;
            pts.push(links[k].1.1);
            at = find(links[k].1.0);
        }
        if at == Some(i) {
            let k = pts.len() - 1;
            pts[k] = pts[0];
        }
        out.push(pts);
    }
    out
}

/// Joins links that have no direction into lines, from one junction or end
/// to the next, without the side branches shorter than `spur`.
fn paths(links: Vec<(Knot, Knot)>, spur: f64) -> Vec<Vec<Node>> {
    let mut both: Vec<(Knot, Knot)> = links.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).collect();
    both.sort_unstable_by_key(|l| (l.0.0, l.1.0));
    both.dedup_by_key(|l| (l.0.0, l.1.0));
    let of = |k: u64| {
        let from = both.partition_point(|l| l.0.0 < k);
        let to = both.partition_point(|l| l.0.0 <= k);
        from..to
    };
    // The same link the other way.
    let back = |i: usize| of(both[i].1.0).find(|&b| both[b].1.0 == both[i].0.0);
    let mut gone = vec![false; both.len()];
    let on = |k: u64, gone: &[bool]| of(k).filter(|&i| !gone[i]).count();
    let next = |i: usize, gone: &[bool]| {
        let b = back(i);
        of(both[i].1.0).find(|&n| !gone[n] && Some(n) != b)
    };
    for i in 0..both.len() {
        if gone[i] || on(both[i].0.0, &gone) != 1 {
            continue;
        }
        // From an end to the first junction.
        let (mut branch, mut long, mut at) = (Vec::new(), 0.0, Some(i));
        while let Some(k) = at {
            branch.push(k);
            long += (both[k].1.1.0 - both[k].0.1.0).length();
            let n = on(both[k].1.0, &gone);
            if n > 2 || long > spur {
                if n > 2 && long <= spur {
                    for k in branch {
                        gone[k] = true;
                        if let Some(b) = back(k) {
                            gone[b] = true;
                        }
                    }
                }
                break;
            }
            at = next(k, &gone);
        }
    }
    let mut used = gone.clone();
    let mut out = Vec::new();
    let ends = (0..both.len()).filter(|&i| on(both[i].0.0, &gone) != 2);
    for i in ends.chain(0..both.len()) {
        if used[i] {
            continue;
        }
        let mut pts = vec![both[i].0.1];
        let mut at = Some(i);
        while let Some(k) = at.filter(|&k| !used[k]) {
            used[k] = true;
            if let Some(b) = back(k) {
                used[b] = true;
            }
            pts.push(both[k].1.1);
            at = (on(both[k].1.0, &gone) == 2)
                .then(|| next(k, &gone))
                .flatten();
        }
        out.push(smooth(pts));
    }
    out
}

/// Takes the steps of the mesh out of a line, whose ends stay.
fn smooth(mut pts: Vec<Node>) -> Vec<Node> {
    let n = pts.len();
    let ring = n > 4 && pts[0].0 == pts[n - 1].0;
    for _ in 0..4 {
        let was = pts.clone();
        let mean =
            |a: usize, b: usize, c: usize| between(&between(&was[a], &was[c], 0.5), &was[b], 0.5);
        for (i, p) in pts.iter_mut().enumerate().take(n - 1).skip(1) {
            *p = mean(i - 1, i, i + 1);
        }
        if ring {
            pts[0] = mean(n - 2, 0, 1);
            pts[n - 1] = pts[0];
        }
    }
    pts
}

/// `pts` without those within `tol` of the straight line between the ones
/// that are kept.
fn thinned(pts: Vec<Node>, tol: f64) -> Vec<Node> {
    // So long that few points are left, and short enough for long lines.
    const MOST: usize = 64;
    let n = pts.len();
    let mut out = vec![pts[0]];
    let mut i = 0;
    while i < n - 1 {
        let mut j = i + 1;
        while j + 1 < n && j - i < MOST {
            let (a, b) = (pts[i], pts[j + 1]);
            let near = |k: usize| (on_piece(pts[k].0, a.0, b.0) - pts[k].0).length() <= tol;
            if a.1.dot(b.1) < 0.9 || !(i + 1..=j).all(near) {
                break;
            }
            j += 1;
        }
        if (pts[j].0 - pts[i].0).length() > 1e-9 || j == n - 1 {
            out.push(pts[j]);
        }
        i = j;
    }
    out
}

fn length(l: &[Node]) -> f64 {
    l.windows(2).map(|w| (w[1].0 - w[0].0).length()).sum()
}

/// Places farther than [`PEAK`] from every pass that no line of [`middles`]
/// goes through, as the middle of a last ring hardly larger than a cell.
fn spots(
    skin: &Skin,
    near: &Near,
    pieces: &[(Point3, Point3)],
    s: f64,
    monitor: Option<&dyn crate::Monitor>,
) -> Vec<Node> {
    let far = |p: Point3| near.nearest(pieces, p).map_or(0.0, |d| d.0);
    let dist: Vec<f64> = (skin.pts.par_chunks(1024))
        .flat_map_iter(|c| {
            check(monitor);
            c.iter().map(|&p| far(p))
        })
        .collect();
    let mut top: Vec<bool> = (0..dist.len())
        .map(|i| skin.cut[i] && dist[i] > 0.4 * s)
        .collect();
    for t in &skin.tris {
        for k in 0..3 {
            let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
            let low = if dist[a] < dist[b] { a } else { b };
            top[low] = false;
        }
    }
    // From there up to the farthest place near it.
    let ids: Vec<u32> = (0..dist.len() as u32)
        .filter(|&i| top[i as usize])
        .collect();
    let mut tops: Vec<(f64, Node)> = (ids.par_iter())
        .map(|&i| {
            check(monitor);
            let (start, n) = skin.node(i);
            let side = if n.z().abs() < 0.9 {
                Vec3::new(0.0, 0.0, 1.0)
            } else {
                Vec3::new(1.0, 0.0, 0.0)
            };
            let u = n.cross(side);
            let u = u * (1.0 / u.length().max(1e-9));
            let v = n.cross(u);
            let (mut p, mut d, mut step) = (start, dist[i as usize], 0.5 * skin.e);
            while step > 0.01 * s {
                let next = (0..8)
                    .map(|k| {
                        let (y, x) = libm::sincos(f64::from(k) * std::f64::consts::FRAC_PI_4);
                        let q = p + (u * x + v * y) * step;
                        (far(q), q)
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                match next.filter(|q| q.0 > d && (q.1 - start).length() <= 1.5 * skin.e) {
                    Some(q) => (d, p) = q,
                    None => step *= 0.5,
                }
            }
            (d, (p, n))
        })
        .filter(|t| t.0 > PEAK * s)
        .collect();
    tops.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Node> = Vec::new();
    for (_, t) in tops {
        if out.iter().all(|o| (o.0 - t.0).length() > 0.5 * s) {
            out.push(t);
        }
    }
    out
}

/// Adds the parts of the middles that are farther than [`FAR`] from every line.
/// A short one, as in a sharp corner of the passes, is a way out and back of
/// the line that comes nearest to it, so the tool stays down. Whether there
/// were any.
fn fill(lines: &mut Vec<Line>, s: f64, skin: &Skin, monitor: Option<&dyn crate::Monitor>) -> bool {
    let mut of: Vec<(usize, usize)> = Vec::new();
    let mut pieces: Vec<(Point3, Point3)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        of.extend((1..l.pts.len()).map(|k| (i, k)));
        pieces.extend(l.pts.windows(2).map(|w| (w[0].0, w[1].0)));
    }
    if pieces.is_empty() {
        return false;
    }
    let line: Vec<usize> = of.iter().map(|o| o.0).collect();
    let near = Near::new(&pieces, 1.5 * s, 1.5 * s, skin.cubes.origin());
    let found: Vec<Vec<Line>> = middles(skin, &near, &pieces, s, monitor)
        .into_par_iter()
        .map(|l| {
            check(monitor);
            // Close enough together to see where it comes near a pass.
            let mut pts: Vec<Node> = vec![l[0]];
            for w in l.windows(2) {
                let n = ((w[1].0 - w[0].0).length() / (0.2 * s)).ceil().max(1.0) as usize;
                pts.extend((1..=n).map(|k| between(&w[0], &w[1], k as f64 / n as f64)));
            }
            let far: Vec<f64> = (pts.iter())
                .map(|p| near.nearest(&pieces, p.0).map_or(f64::INFINITY, |d| d.0) / s)
                .collect();
            let mut out = Vec::new();
            let mut i = 0;
            while i < pts.len() {
                // From where it is half a stepover away to where it is again.
                let j = (i..pts.len()).find(|&j| far[j] <= 0.5).unwrap_or(pts.len());
                if j > i + 1 {
                    let part = &pts[i..j];
                    let peak = far[i..j].iter().copied().fold(0.0, f64::max);
                    let long = length(part);
                    if peak > PEAK || peak > FAR && long > 1.5 * s {
                        out.push(Line {
                            pts: thinned(part.to_vec(), skin.fine(s)),
                            parent: nearest_line(&near, &pieces, &line, part[0].0),
                        });
                    }
                }
                i = j + 1;
            }
            out
        })
        .collect();
    let mut found: Vec<Line> = found.into_iter().flatten().collect();
    let any = !found.is_empty();
    if !any {
        found.extend(
            spots(skin, &near, &pieces, s, monitor)
                .into_iter()
                .map(|p| Line {
                    pts: vec![p],
                    parent: nearest_line(&near, &pieces, &line, p.0),
                }),
        );
    }
    // By line, the piece of it and how far along that, the way there.
    let mut ways: Vec<(usize, usize, f64, Vec<Node>)> = Vec::new();
    for mut l in found {
        let at = |p: &Node| near.nearest(&pieces, p.0);
        let (a, b) = (at(&l.pts[0]), at(&l.pts[l.pts.len() - 1]));
        let far = |x: Option<(f64, u32)>| x.map_or(f64::INFINITY, |x| x.0);
        if far(b) < far(a) {
            l.pts.reverse();
        }
        let to = if far(b) < far(a) { b } else { a };
        match to.filter(|t| t.0 <= 1.5 * s && length(&l.pts) <= 4.0 * s) {
            Some((_, i)) => {
                let (line, k) = of[i as usize];
                let (p, q) = pieces[i as usize];
                let from = on_piece(l.pts[0].0, p, q);
                ways.push((
                    line,
                    k,
                    (from - p).length() / (q - p).length().max(1e-300),
                    l.pts,
                ));
            }
            None => lines.push(l),
        }
    }
    // The last first: those before keep their places.
    ways.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(b.2.total_cmp(&a.2)));
    for (line, k, t, way) in ways {
        let pts = &mut lines[line].pts;
        let (a, b) = (pts[k - 1], pts[k]);
        // `b` may be the start of a way put in before: as good.
        let from = between(&a, &b, t);
        let back = way.iter().rev().skip(1).copied();
        let new: Vec<Node> = std::iter::once(from)
            .chain(way.iter().copied())
            .chain(back)
            .chain([from])
            .collect();
        pts.splice(k..k, new);
    }
    any
}

/// The order in which the lines are cut from the outside in, the nearest
/// first where there are more than one; `from` has the points of each.
pub(crate) fn order(lines: &[Line], from: &[Vec<Point3>]) -> Vec<usize> {
    let mut inside: Vec<Vec<usize>> = vec![Vec::new(); lines.len()];
    let mut roots: Vec<usize> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        match l.parent {
            Some(p) => inside[p].push(i),
            None => roots.push(i),
        }
    }
    let mut out = Vec::with_capacity(lines.len());
    let mut at: Option<Point3> = None;
    let mut stack = vec![roots];
    while let Some(open) = stack.last_mut() {
        // The nearest of those that are left at this depth.
        let far = |i: usize| match at {
            None => 0.0,
            Some(p) => (from[i].iter()).fold(f64::INFINITY, |d, q| d.min((*q - p).length())),
        };
        let next = if open.len() < 2 {
            open.len().checked_sub(1)
        } else {
            (0..open.len())
                .map(|k| (far(open[k]), open[k], k))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .map(|b| b.2)
        };
        let Some(k) = next else {
            stack.pop();
            continue;
        };
        let i = open.remove(k);
        out.push(i);
        let r = &from[i];
        if r.len() > 1 {
            at = Some(match at {
                Some(p) if r[0] == r[r.len() - 1] => closest(r, p).1,
                _ => r[r.len() - 1],
            });
        }
        stack.push(std::mem::take(&mut inside[i]));
    }
    out
}

/// The point of `r` nearest `q`, as the piece it is on and how far along.
fn closest(r: &[Point3], q: Point3) -> (usize, Point3) {
    let mut best = (f64::INFINITY, 0, r[0]);
    for (i, w) in r.windows(2).enumerate() {
        let p = on_piece(q, w[0], w[1]);
        let d = (p - q).length();
        if d < best.0 - 1e-9 {
            best = (d, i, p);
        }
    }
    (best.1, best.2)
}

/// A closed line from its point nearest `q` round to it again.
pub(crate) fn from_near(r: &[Point3], q: Point3) -> Vec<Point3> {
    let (i, p) = closest(r, q);
    let n = r.len() - 1;
    // At a corner of the line: from there, not from beside it.
    let near = |k: usize| (r[k] - p).length() <= 1e-6;
    let (head, k) = if near(i) {
        (r[i], i + 1)
    } else if near(i + 1) {
        (r[i + 1], i + 2)
    } else {
        (p, i + 1)
    };
    let mut out = vec![head];
    out.extend((k..k + n).map(|k| r[k % n]).filter(|p| *p != head));
    out.push(head);
    out
}

/// `r` without its last `len`, whole when it is hardly longer.
pub(crate) fn without_end(r: &[Point3], len: f64) -> Vec<Point3> {
    let total: f64 = r.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    if total <= 2.0 * len {
        return r.to_vec();
    }
    let mut left = total - len;
    let mut out = vec![r[0]];
    for w in r.windows(2) {
        let l = (w[1] - w[0]).length();
        if l >= left {
            // At a corner of the line: to there, not to beside it.
            if l - left <= 1e-6 {
                out.push(w[1]);
            } else if left > 1e-6 {
                out.push(w[0].lerp(w[1], left / l));
            }
            break;
        }
        out.push(w[1]);
        left -= l;
    }
    out
}
