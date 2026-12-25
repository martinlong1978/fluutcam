// SPDX-License-Identifier: MIT OR Apache-2.0

//! Clean outlines: what a font fills (the non-zero rule, whatever the
//! direction of its contours) as a region, and letters that run into each
//! other united.
//!
//! Loops that do not meet are only sorted into borders and holes, which keeps
//! their lines and arcs exactly. The booleans of `fluut-cam` are used where
//! loops cross or touch.

use fluut_cam::path2::{seg_closest, seg_split};
use fluut_cam::region::{RegionFailure, seg_distance};
use fluut_cam::{Inside, Loop2, Region2, Seg2, Vertex};
use fluut_geom::{Point2, Vec2};
use std::collections::BTreeMap;

/// Curves nearer than this (mm) meet.
const MEET: f64 = 1e-6;

type Box4 = [f64; 4];

fn seg_box(s: &Seg2) -> Box4 {
    let mut b = [
        s.a.x().min(s.b.x()),
        s.a.y().min(s.b.y()),
        s.a.x().max(s.b.x()),
        s.a.y().max(s.b.y()),
    ];
    if let Some(g) = s.arc() {
        for k in 0..4 {
            let a = f64::from(k) * std::f64::consts::FRAC_PI_2;
            if g.contains_angle(a) {
                let p = g.point(a);
                b = join(b, [p.x(), p.y(), p.x(), p.y()]);
            }
        }
    }
    b
}

fn join(a: Box4, b: Box4) -> Box4 {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn overlap(a: Box4, b: Box4) -> bool {
    a[0] <= b[2] + MEET && b[0] <= a[2] + MEET && a[1] <= b[3] + MEET && b[1] <= a[3] + MEET
}

pub(crate) fn region_box(r: &Region2) -> Box4 {
    r.segs()
        .map(|s| seg_box(&s))
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], join)
}

/// Calls `f` for every pair of boxes that overlap, until it returns true.
fn for_overlaps(boxes: &[Box4], mut f: impl FnMut(usize, usize) -> bool) -> bool {
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| boxes[a][0].total_cmp(&boxes[b][0]).then(a.cmp(&b)));
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if boxes[j][0] > boxes[i][2] + MEET {
                break;
            }
            if overlap(boxes[i], boxes[j]) && f(i.min(j), i.max(j)) {
                return true;
            }
        }
    }
    false
}

/// The points where two segments meet.
fn meetings(s: &Seg2, t: &Seg2) -> Vec<Point2> {
    let mut c = vec![s.a, s.b, t.a, t.b];
    // Line `p + u·d` against the circle of an arc.
    let line_circle = |l: &Seg2, centre: Point2, r: f64, c: &mut Vec<Point2>| {
        let d = l.b - l.a;
        let len = d.length();
        if len == 0.0 {
            return;
        }
        let d = d * (1.0 / len);
        let along = (centre - l.a).dot(d);
        let h = d.perp_dot(centre - l.a).abs();
        if h <= r + MEET {
            let k = (r * r - h * h).max(0.0).sqrt();
            c.push(l.a + d * (along - k));
            c.push(l.a + d * (along + k));
        }
    };
    match (s.arc(), t.arc()) {
        (None, None) => {
            let (d, e) = (s.b - s.a, t.b - t.a);
            let den = d.perp_dot(e);
            if den != 0.0 {
                c.push(s.a + d * ((t.a - s.a).perp_dot(e) / den));
            }
        }
        (None, Some(g)) => line_circle(s, g.centre, g.radius, &mut c),
        (Some(g), None) => line_circle(t, g.centre, g.radius, &mut c),
        (Some(g), Some(h)) => {
            let d = h.centre - g.centre;
            let l = d.length();
            if l > MEET && l <= g.radius + h.radius + MEET {
                let d = d * (1.0 / l);
                let a = (l * l + g.radius * g.radius - h.radius * h.radius) / (2.0 * l);
                let k = (g.radius * g.radius - a * a).max(0.0).sqrt();
                let m = g.centre + d * a;
                let n = Vec2::new(-d.y(), d.x());
                c.push(m + n * k);
                c.push(m + n * -k);
            }
        }
    }
    c.retain(|&p| seg_distance(s, p) <= MEET && seg_distance(t, p) <= MEET);
    c
}

/// Cuts a closed chain of segments where it crosses or touches itself, into
/// loops that do not. Every part keeps the direction that it had, so the
/// winding number of each point stays.
fn uncross(segs: Vec<Seg2>) -> Vec<Vec<Seg2>> {
    let n = segs.len();
    let boxes: Vec<Box4> = segs.iter().map(seg_box).collect();
    let mut cuts: Vec<Vec<f64>> = vec![Vec::new(); n];
    for_overlaps(&boxes, |i, j| {
        for p in meetings(&segs[i], &segs[j]) {
            for k in [i, j] {
                let s = &segs[k];
                if p.distance(s.a) > MEET && p.distance(s.b) > MEET {
                    cuts[k].push(seg_closest(s, p));
                }
            }
        }
        false
    });
    let mut walk = Vec::with_capacity(n);
    for (s, mut at) in segs.into_iter().zip(cuts) {
        at.sort_by(f64::total_cmp);
        let mut rest = s;
        let mut from = 0.0;
        for t in at {
            let u = (t - from) / (1.0 - from);
            if u <= 0.0 || u >= 1.0 || rest.point_at(u).distance(rest.a) <= MEET {
                continue;
            }
            let (a, b) = seg_split(&rest, u);
            walk.push(a);
            rest = b;
            from = t;
        }
        walk.push(rest);
    }
    // A point that the walk reaches again closes a loop.
    let key = |p: Point2| ((p.x() / MEET).round() as i64, (p.y() / MEET).round() as i64);
    let mut seen: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    let mut stack: Vec<Seg2> = Vec::new();
    let mut loops = Vec::new();
    for s in walk {
        let k = key(s.a);
        let near = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |y| (k.0 + x, k.1 + y)))
            .filter_map(|k| seen.get(&k).copied())
            .find(|&i| i < stack.len() && stack[i].a.distance(s.a) <= MEET);
        if let Some(i) = near {
            let part: Vec<Seg2> = stack.split_off(i);
            for p in &part {
                seen.remove(&key(p.a));
            }
            loops.push(part);
        }
        seen.insert(key(s.a), stack.len());
        stack.push(s);
    }
    loops.push(stack);
    loops
}

/// A loop from a closed chain; `None` when it has no area.
fn to_loop(segs: &[Seg2]) -> Option<Loop2> {
    Loop2 {
        verts: segs
            .iter()
            .map(|s| Vertex {
                p: s.a,
                bulge: s.bulge,
            })
            .collect(),
    }
    .tidied()
}

fn solid(l: &Loop2) -> Region2 {
    Region2 {
        loops: vec![if l.is_ccw() { l.clone() } else { l.reversed() }],
    }
}

fn add(to: &mut BTreeMap<i32, Region2>, level: i32, r: Region2) -> Result<(), RegionFailure> {
    if level == 0 || r.is_empty() {
        return Ok(());
    }
    let joined = match to.remove(&level) {
        Some(have) => have.try_union(&r)?,
        None => r,
    };
    to.insert(level, joined);
    Ok(())
}

/// Where the winding number is not zero, when loops meet: a region is kept
/// for each winding number, and each loop moves what it covers one up or
/// down.
fn by_levels(loops: &[Loop2]) -> Result<Region2, RegionFailure> {
    let mut levels: BTreeMap<i32, Region2> = BTreeMap::new();
    for l in loops {
        let d = if l.is_ccw() { 1 } else { -1 };
        let cover = solid(l);
        let mut next = BTreeMap::new();
        let mut bare = cover.clone();
        for (&w, r) in &levels {
            add(&mut next, w, r.try_subtract(&cover)?)?;
            add(&mut next, w + d, r.try_intersect(&cover)?)?;
            bare = bare.try_subtract(r)?;
        }
        add(&mut next, d, bare)?;
        levels = next;
    }
    let mut out = Region2::empty();
    for r in levels.into_values() {
        out = if out.is_empty() {
            r
        } else {
            out.try_union(&r)?
        };
    }
    Ok(out)
}

/// The region that closed contours (chains of lines and arcs) fill by the
/// non-zero rule.
pub(crate) fn fill(contours: Vec<Vec<Seg2>>) -> Result<Region2, RegionFailure> {
    let loops: Vec<Loop2> = contours
        .into_iter()
        .filter(|c| !c.is_empty())
        .flat_map(uncross)
        .filter_map(|s| to_loop(&s))
        .collect();
    let segs: Vec<(usize, Seg2)> = loops
        .iter()
        .enumerate()
        .flat_map(|(i, l)| l.segs().map(move |s| (i, s)))
        .collect();
    let boxes: Vec<Box4> = segs.iter().map(|s| seg_box(&s.1)).collect();
    let meet = for_overlaps(&boxes, |i, j| {
        segs[i].0 != segs[j].0 && !meetings(&segs[i].1, &segs[j].1).is_empty()
    });
    if meet {
        return by_levels(&loops);
    }
    // No two loops meet: each lies wholly inside or outside each other one,
    // and it is a border when the rule fills one of its sides only.
    let solids: Vec<(Box4, Region2, i32)> = loops
        .iter()
        .map(|l| {
            let r = solid(l);
            (region_box(&r), r, if l.is_ccw() { 1 } else { -1 })
        })
        .collect();
    let mut out = Region2::empty();
    for (i, l) in loops.into_iter().enumerate() {
        let p = l.verts[0].p;
        let around: i32 = solids
            .iter()
            .enumerate()
            .filter(|&(j, (b, r, _))| {
                j != i && overlap(*b, [p.x(), p.y(), p.x(), p.y()]) && r.contains(p) == Inside::In
            })
            .map(|(_, s)| s.2)
            .sum();
        let inside = around + solids[i].2;
        if (around == 0) != (inside == 0) {
            let want_ccw = inside != 0;
            out.loops.push(if l.is_ccw() == want_ccw {
                l
            } else {
                l.reversed()
            });
        }
    }
    Ok(out)
}

/// Whether the two regions share a point: borders that meet, or one inside
/// the other.
fn touches(a: &Region2, b: &Region2) -> bool {
    let segs: Vec<(bool, Seg2)> = a
        .segs()
        .map(|s| (false, s))
        .chain(b.segs().map(|s| (true, s)))
        .collect();
    let boxes: Vec<Box4> = segs.iter().map(|s| seg_box(&s.1)).collect();
    if for_overlaps(&boxes, |i, j| {
        segs[i].0 != segs[j].0 && !meetings(&segs[i].1, &segs[j].1).is_empty()
    }) {
        return true;
    }
    let holds = |x: &Region2, y: &Region2| {
        y.loops
            .iter()
            .any(|l| x.contains(l.verts[0].p) == Inside::In)
    };
    holds(a, b) || holds(b, a)
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Unites the regions that touch. Each result has the index of the first
/// region in it. An error has the index of a region that could not be added.
pub(crate) fn unite(items: Vec<Region2>) -> Result<Vec<(usize, Region2)>, (usize, RegionFailure)> {
    let boxes: Vec<Box4> = items.iter().map(region_box).collect();
    let mut parent: Vec<usize> = (0..items.len()).collect();
    for_overlaps(&boxes, |i, j| {
        let (a, b) = (root(&mut parent, i), root(&mut parent, j));
        if a != b && touches(&items[i], &items[j]) {
            parent[a.max(b)] = a.min(b);
        }
        false
    });
    let mut groups: BTreeMap<usize, Vec<(usize, Region2)>> = BTreeMap::new();
    for (i, r) in items.into_iter().enumerate() {
        if !r.is_empty() {
            groups.entry(root(&mut parent, i)).or_default().push((i, r));
        }
    }
    let mut out = Vec::new();
    for (_, mut g) in groups {
        // Pairs of neighbours, then pairs of those: a long joined word does
        // not grow one region letter by letter.
        while g.len() > 1 {
            let mut next = Vec::with_capacity(g.len().div_ceil(2));
            let mut it = g.into_iter();
            while let Some((i, a)) = it.next() {
                next.push(match it.next() {
                    Some((j, b)) => (i, a.try_union(&b).map_err(|e| (j, e))?),
                    None => (i, a),
                });
            }
            g = next;
        }
        out.extend(g);
    }
    Ok(out)
}
