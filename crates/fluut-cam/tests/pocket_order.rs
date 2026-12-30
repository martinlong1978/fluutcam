// SPDX-License-Identifier: MIT OR Apache-2.0

//! The order of the passes that clear an area (#245): one place is cleared
//! completely before the next, and no pass meets more stock than the passes
//! of its own part left it when the rings were cut offset after offset.
//!
//! The measure is a grid of cells over the drawn walls. It knows a pass only
//! by where the path goes: how far off the walls it is, which cells further in
//! hang together with it, and which cells the tool goes over.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{BodyGeom, SetupGeometry};
use fluut_geom::Point2;
use fluut_path::{Motion, PassKind, linearize};
use support::cam::*;
use support::parts::Rng;

type Ring = Vec<[f64; 2]>;

const R: f64 = 3.0;

/// Closed polygons on the top of the stock, as one body.
fn drawing(loops: &[Ring]) -> SetupGeometry {
    let mut out: Option<SetupGeometry> = None;
    for l in loops {
        let mut pts: Vec<[f64; 3]> = l.iter().map(|p| [p[0], p[1], 0.0]).collect();
        pts.push(pts[0]);
        let one = wire(&pts);
        match &mut out {
            None => out = Some(one),
            Some(g) => {
                let (BodyGeom::Wire(a), BodyGeom::Wire(b)) =
                    (&mut g.bodies[0].geom, &one.bodies[0].geom)
                else {
                    unreachable!()
                };
                a.curves.extend(b.curves.iter().cloned());
            }
        }
    }
    out.unwrap()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Ring {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// A channel along X with rooms above it: each `(x, width, neck, height)`,
/// from left to right.
fn comb(channel: f64, rooms: &[[f64; 4]]) -> Ring {
    let end = rooms.last().map_or(20.0, |r| r[0] + r[1]);
    let mut out = vec![[0.0, 0.0], [end, 0.0], [end, channel]];
    for &[x, w, neck, h] in rooms.iter().rev() {
        let (a, b) = (x + 0.5 * (w - neck), x + 0.5 * (w + neck));
        let y = channel + 4.0;
        out.extend([[b, channel], [b, y], [x + w, y], [x + w, y + h]]);
        out.extend([[x, y + h], [x, y], [a, y], [a, channel]]);
    }
    out.push([0.0, channel]);
    out.dedup();
    out
}

/// Rooms of random size on a channel, some with an island.
fn random(rng: &mut Rng) -> Vec<Ring> {
    let mut rooms = Vec::new();
    let mut islands = Vec::new();
    let channel = rng.at(7.0, 16.0);
    let mut x = 0.0;
    for _ in 0..2 + rng.pick(3) {
        let (w, h) = (rng.at(12.0, 40.0), rng.at(10.0, 40.0));
        let neck = rng.at(4.0, w);
        rooms.push([x, w, neck, h]);
        if w > 26.0 && h > 26.0 && rng.chance(0.6) {
            let (iw, ih) = (rng.at(3.0, w - 20.0), rng.at(3.0, h - 20.0));
            let (dx, dy) = (rng.at(8.0, w - iw - 8.0), rng.at(8.0, h - ih - 8.0));
            islands.push(rect(x + dx, channel + 4.0 + dy, iw, ih));
        }
        x += w + rng.at(1.0, 6.0);
    }
    let mut out = vec![comb(channel, &rooms)];
    out.extend(islands);
    out
}

fn calculate(walls: &[Ring], passes: &str) -> Generated {
    let t = format!(
        "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n\
         [heights]\nbottom = {{ ref = \"stock_top\", offset = -3 }}\n\
         [passes]\nstep_down = 3\n{passes}"
    );
    let stock = Stock::new([-10.0, -10.0, -20.0], [220.0, 80.0, 0.0]);
    run(&drawing(walls), &tp("pocket_2d", "f6", &t), stock)
}

/// The passes in the order they are cut, as points no more than `step` apart.
fn passes(r: &Generated, step: f64) -> Vec<Vec<Point2>> {
    let mut out = Vec::new();
    for p in r.result.passes() {
        if p.kind != PassKind::Cut {
            continue;
        }
        let mut pts: Vec<Point2> = Vec::new();
        let cut = |s: &&fluut_path::Segment| s.motion().is_some_and(|i| i.motion == Motion::Cut);
        for l in p
            .segments
            .iter()
            .filter(cut)
            .flat_map(|s| linearize(s, 0.01))
        {
            let (a, b) = (xy(start(&l)), xy(end(&l)));
            let n = (a.distance(b) / step).ceil().max(1.0) as usize;
            if pts.is_empty() {
                pts.push(a);
            }
            pts.extend((1..=n).map(|k| a + (b - a) * (k as f64 / n as f64)));
        }
        out.push(pts);
    }
    out
}

/// How far the tool goes from the end of each pass to the next.
fn jumps(passes: &[Vec<Point2>]) -> Vec<f64> {
    let far = |w: &[Vec<Point2>]| w[0].last().unwrap().distance(w[1][0]);
    passes.windows(2).map(far).collect()
}

struct Grid {
    lo: Point2,
    h: f64,
    nx: usize,
    ny: usize,
    /// How far each cell is off the walls; less than 0 outside them.
    off: Vec<f64>,
}

impl Grid {
    fn new(walls: &[Ring], h: f64) -> Grid {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in walls.iter().flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let n = |k: usize| ((hi[k] - lo[k]) / h).ceil() as usize + 1;
        let mut g = Grid {
            lo: Point2::new(lo[0], lo[1]),
            h,
            nx: n(0),
            ny: n(1),
            off: Vec::new(),
        };
        g.off = (0..g.nx * g.ny)
            .map(|i| g.off_walls(walls, g.at(i)))
            .collect();
        g
    }

    fn at(&self, i: usize) -> Point2 {
        let (x, y) = ((i % self.nx) as f64, (i / self.nx) as f64);
        Point2::new(self.lo.x() + x * self.h, self.lo.y() + y * self.h)
    }

    fn off_walls(&self, walls: &[Ring], p: Point2) -> f64 {
        let (mut least, mut inside) = (f64::INFINITY, false);
        for w in walls {
            for (k, a) in w.iter().enumerate() {
                let b = w[(k + 1) % w.len()];
                let (a, b) = (Point2::new(a[0], a[1]), Point2::new(b[0], b[1]));
                let (d, q) = (b - a, p - a);
                let t = (q.dot(d) / d.dot(d)).clamp(0.0, 1.0);
                least = least.min(p.distance(a + d * t));
                let up = (a.y() > p.y()) != (b.y() > p.y());
                if up && p.x() < a.x() + (p.y() - a.y()) / d.y() * d.x() {
                    inside = !inside;
                }
            }
        }
        if inside { least } else { -least }
    }

    /// The cells within `r` of `p`.
    fn near(&self, p: Point2, r: f64, mut f: impl FnMut(usize)) {
        let of = |v: f64, lo: f64, n: usize| {
            let k = |v: f64| ((v - lo) / self.h).clamp(0.0, (n - 1) as f64);
            (k(v - r).ceil() as usize, k(v + r).floor() as usize)
        };
        let (x0, x1) = of(p.x(), self.lo.x(), self.nx);
        let (y0, y1) = of(p.y(), self.lo.y(), self.ny);
        for i in (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| y * self.nx + x)) {
            if self.at(i).distance(p) <= r {
                f(i);
            }
        }
    }

    /// The cells the tool goes over.
    fn swept(&self, pass: &[Point2]) -> Vec<bool> {
        let mut out = vec![false; self.off.len()];
        for p in pass {
            self.near(*p, R, |i| out[i] = true);
        }
        out
    }

    /// The cells that hang together with `pass` through others that are more
    /// than `off` off the walls.
    fn part(&self, pass: &[Point2], off: f64) -> Vec<bool> {
        let mut seen = vec![false; self.off.len()];
        let mut open = Vec::new();
        for p in pass {
            self.near(*p, 2.5 * self.h, |i| {
                if self.off[i] >= off && !seen[i] {
                    seen[i] = true;
                    open.push(i);
                }
            });
        }
        while let Some(i) = open.pop() {
            let x = i % self.nx;
            let beside = [
                (x > 0).then(|| i - 1),
                (x + 1 < self.nx).then(|| i + 1),
                i.checked_sub(self.nx),
                Some(i + self.nx).filter(|j| *j < self.off.len()),
            ];
            for j in beside.into_iter().flatten() {
                if self.off[j] >= off && !seen[j] {
                    seen[j] = true;
                    open.push(j);
                }
            }
        }
        seen
    }
}

/// No pass of `r` goes over more uncut cells than when only the passes of its
/// own part that lie further in (or with `outside_in` further out) are cut.
fn assert_order(walls: &[Ring], r: &Generated, stepover: f64, outside_in: bool, about: &str) {
    let g = Grid::new(walls, 0.25 * stepover);
    let all = passes(r, 0.5 * g.h);
    let off: Vec<f64> = all
        .iter()
        .map(|p| g.off_walls(walls, p[p.len() / 2]))
        .collect();
    let swept: Vec<Vec<bool>> = all.iter().map(|p| g.swept(p)).collect();
    // What of the area is further in than each pass.
    let part: Vec<Vec<bool>> = (all.iter().zip(&off))
        .map(|(p, o)| g.part(p, o + g.h))
        .collect();
    let holds = |i: usize, j: usize| {
        let mut any = false;
        g.near(all[j][0], g.h, |c| any |= part[i][c]);
        any && off[j] > off[i] + 0.25 * stepover
    };
    let mut cut = vec![false; g.off.len()];
    let mut related = 0;
    for i in 0..all.len() {
        let mut own = vec![false; g.off.len()];
        for (j, swept) in swept.iter().enumerate() {
            if if outside_in { holds(j, i) } else { holds(i, j) } {
                related += 1;
                own.iter_mut().zip(swept).for_each(|(o, s)| *o |= s);
            }
        }
        let met = |gone: &[bool]| {
            let left = swept[i].iter().zip(gone);
            left.filter(|(s, g)| **s && !**g).count()
        };
        let (now, then) = (met(&cut), met(&own));
        assert!(
            now <= then,
            "{about}: pass {i} of {} at {:?} meets {now} cells, {then} in its own part",
            all.len(),
            all[i][0]
        );
        cut.iter_mut().zip(&swept[i]).for_each(|(c, s)| *c |= s);
    }
    assert!(
        related > all.len() / 2,
        "{about}: the measure sees no parts"
    );
}

/// Three rooms on a channel: a jump for each room and each piece of the channel
/// between and beside them, not for each ring in them.
#[test]
fn a_room_is_finished_before_the_next() {
    let rooms = [
        [0.0, 40.0, 10.0, 40.0],
        [45.0, 40.0, 10.0, 40.0],
        [90.0, 40.0, 10.0, 40.0],
    ];
    let walls = [comb(10.0, &rooms)];
    for order in ["inside_out", "outside_in"] {
        let r = calculate(
            &walls,
            &format!("stepover = 1\noffset_order = \"{order}\"\n"),
        );
        let all = passes(&r, 1.0);
        assert!(all.len() > 45, "{order}: {} passes", all.len());
        let far: Vec<f64> = jumps(&all).into_iter().filter(|j| *j > 6.0).collect();
        assert!(far.len() <= 6, "{order}: {far:?}");
        assert_order(&walls, &r, 1.0, order == "outside_in", order);
    }
    // The lines of a raster that cross the rooms are in three pieces each.
    let r = calculate(&walls, "stepover = 1\npattern = \"raster\"\n");
    let all = passes(&r, 1.0);
    assert!(all.len() > 100, "raster: {} passes", all.len());
    let far: Vec<f64> = jumps(&all).into_iter().filter(|j| *j > 6.0).collect();
    assert!(far.len() <= 6, "raster: {far:?}");
}

#[test]
fn random_pockets_with_offset_rings() {
    let mut rng = Rng::new(245);
    for n in 0..24 {
        let walls = random(&mut rng);
        let s = rng.at(1.2, 3.0);
        for order in ["inside_out", "outside_in"] {
            let about = format!("part {n}, {order}, stepover {s:.3}");
            let r = calculate(
                &walls,
                &format!("stepover = {s}\noffset_order = \"{order}\"\n"),
            );
            assert_order(&walls, &r, s, order == "outside_in", &about);
        }
    }
}

/// A piece of a raster line meets no more than when all the lines before its
/// own are cut.
#[test]
fn random_pockets_with_a_raster() {
    let mut rng = Rng::new(2450);
    for n in 0..24 {
        let walls = random(&mut rng);
        let (s, deg) = (rng.at(1.2, 5.0), rng.at(0.0, 180.0));
        let r = calculate(
            &walls,
            &format!(
                "stepover = {s}\npattern = \"raster\"\npass_angle_deg = {deg}\nwall_pass = \"none\"\n"
            ),
        );
        let g = Grid::new(&walls, 0.5);
        let all = passes(&r, 0.25);
        let (sn, cs) = libm::sincos(deg.to_radians());
        let line = |p: &Vec<Point2>| cs * p[0].y() - sn * p[0].x();
        let swept: Vec<Vec<bool>> = all.iter().map(|p| g.swept(p)).collect();
        let mut cut = vec![false; g.off.len()];
        for i in 0..all.len() {
            let mut before = vec![false; g.off.len()];
            for j in (0..all.len()).filter(|&j| line(&all[j]) < line(&all[i]) - 0.01) {
                before.iter_mut().zip(&swept[j]).for_each(|(o, s)| *o |= s);
            }
            let met = |gone: &[bool]| {
                let left = swept[i].iter().zip(gone);
                left.filter(|(s, g)| **s && !**g).count()
            };
            let (now, then) = (met(&cut), met(&before));
            assert!(
                now <= then,
                "part {n}, {deg:.1}°, {s:.2}: piece {i} at {:?} meets {now} cells, not {then}",
                all[i][0]
            );
            cut.iter_mut().zip(&swept[i]).for_each(|(c, s)| *c |= s);
        }
    }
}
