// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::sweep::tests::Lcg;
use crate::tool::Pose;

/// A move of the machine: the tip from `a` to `b` while A goes from the
/// first angle to the second, in radians.
#[derive(Copy, Clone, Debug)]
struct Move {
    a: DVec3,
    b: DVec3,
    turn: (f64, f64),
}

impl Move {
    /// The tool at `t` in 0 to 1, in the stock's frame.
    fn pose(&self, t: f64, length: f64) -> Pose {
        let m = self.a + (self.b - self.a) * t;
        let (s, c) = libm::sincos(self.turn.0 + (self.turn.1 - self.turn.0) * t);
        let back = |p: DVec3| DVec3::new(p.x, p.y * c + p.z * s, p.z * c - p.y * s);
        Pose {
            tip: back(m),
            axis: back(DVec3::Z),
            length,
        }
    }

    fn sweep(&self, tool: Tool, length: f64) -> Sweep {
        Sweep::new(tool, self.pose(0.0, length), self.pose(1.0, length))
    }
}

/// How far `p` is outside a tool in a pose, less than 0 inside. The top of
/// the shank is flat: it is above the stock.
fn outside(pose: &Pose, tool: &Tool, p: DVec3) -> f64 {
    let d = p - pose.tip;
    let h = d.dot(pose.axis);
    let rho = (d - pose.axis * h).length();
    if let Some((tip, tan)) = tool.cone {
        let face = (rho - tip - h * tan) / (1.0 + tan * tan).sqrt();
        return face.max(rho - tool.radius).max(-h).max(h - pose.length);
    }
    let r = tool.corner;
    let (e, g) = (rho - tool.core(), r - h);
    let body = if e <= 0.0 || g <= 0.0 {
        e.max(g) - r
    } else {
        (e * e + g * g).sqrt() - r
    };
    body.max(h - pose.length - r)
}

/// The least of [`outside`] on the way, by looking at many places and closer
/// at the best ones.
fn nearest(m: &Move, s: &Sweep, p: DVec3) -> f64 {
    const N: usize = 200;
    let f = |t: f64| outside(&m.pose(t, s.p0.length), &s.tool, p);
    let v: Vec<f64> = (0..=N).map(|i| f(i as f64 / N as f64)).collect();
    let mut best = f64::INFINITY;
    for i in 0..=N {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(N));
        if v[i] > v[a] || v[i] > v[b] || v[i] > 1.0 {
            continue;
        }
        let (mut a, mut b) = (a as f64 / N as f64, b as f64 / N as f64);
        for _ in 0..40 {
            let (x, y) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if f(x) <= f(y) { b = y } else { a = x }
        }
        best = best.min(v[i]).min(f(0.5 * (a + b)));
    }
    best
}

fn tools() -> [Tool; 6] {
    [
        Tool::flat(3.0),
        Tool::flat(10.0),
        Tool::bull(10.0, 2.0),
        Tool::bull(3.0, 2.5),
        Tool::cone(5.0, 0.5, 0.7),
        Tool::cone(3.0, 2.0, 0.1),
    ]
}

/// Moves of every kind: turns alone, wraps along X, ramps and plunges that
/// turn, with the tool beside the axis or past it.
fn some_move(r: &mut Lcg) -> Move {
    let at = r.range(-3.0, 3.0);
    let a = DVec3::new(
        r.range(-2.0, 2.0),
        if r.next() < 0.5 { 0.0 } else { at },
        r.range(-3.0, 40.0),
    );
    let way = [0.0, 0.3, 4.0][(r.next() * 3.0) as usize];
    let mut d = DVec3::ZERO;
    for k in 0..3 {
        if r.next() < 0.5 {
            d[k] = r.range(-way, way);
        }
    }
    let from = r.range(-4.0, 4.0);
    let by = [0.01, 0.08, 0.16, 0.7][(r.next() * 4.0) as usize];
    let by = if r.next() < 0.5 { by } else { -by };
    Move {
        a,
        b: a + d,
        turn: (from, from + by),
    }
}

/// The cuts on random lines against the tool put at many places of its way.
/// Nothing that it takes may be missing, and nothing may be cut that is
/// farther from it than the slack.
#[test]
fn cuts_are_what_the_tool_takes_on_its_way() {
    let mut r = Lcg(205);
    let (mut held, mut free, mut parts) = (0, 0, 0);
    for round in 0..1200 {
        let m = some_move(&mut r);
        let tool = tools()[round % 6];
        let s = m.sweep(tool, 12.0);
        let t = Turning::new(&s).unwrap();
        // A line through or near the tool at some time, along an axis or at
        // an angle round X.
        let p = m.pose(r.next(), 12.0);
        let side = DVec3::new(r.range(-1.1, 1.1), r.range(-1.1, 1.1), 0.0) * tool.radius;
        let (sn, cs) = (p.axis.y, p.axis.z);
        let up = r.range(-0.4, 3.0);
        let through = p.tip + DVec3::new(side.x, side.y * cs + up * sn, up * cs - side.y * sn);
        let angle = r.range(-3.2, 3.2);
        let e = match round % 5 {
            0 => DVec3::X,
            1 => DVec3::Y,
            2 => DVec3::Z,
            3 => DVec3::new(0.0, libm::sin(angle), libm::cos(angle)),
            // As the tool's bottom: the worst for a line that grazes it.
            _ => DVec3::new(0.0, cs, -sn),
        };
        let o = through - e * 30.0;
        let mut cuts = Vec::new();
        t.cuts((o, e), (-100.0, 160.0), |_, _| true, &mut cuts);
        assert!(cuts.windows(2).all(|w| w[0].1 < w[1].0), "{cuts:?}");
        parts += usize::from(cuts.len() > 1);
        for k in 0..100 {
            // All along it, and close to the ends of the cuts.
            let u = if k % 2 == 0 || cuts.is_empty() {
                r.range(10.0, 50.0)
            } else {
                let c = cuts[k / 4 % cuts.len()];
                (if k % 4 == 1 { c.0 } else { c.1 }) + r.range(-0.02, 0.02)
            };
            let q = o + e * u;
            let far = nearest(&m, &s, q);
            let what = || format!("{round} {tool:?} {m:?}: {u} in {cuts:?}, {far}");
            if cuts.iter().any(|c| c.0 <= u && u <= c.1) {
                assert!(far <= 2.0 * SLACK, "too much: {}", what());
                assert!(far > 0.0 || t.holds(q), "not held: {}", what());
                held += 1;
            } else {
                assert!(far >= -1e-9, "missing: {}", what());
                free += 1;
            }
        }
    }
    assert!(held > 20_000 && free > 20_000, "{held} {free}");
    // A bottom that turns past the level of a line cuts it on both sides.
    assert!(parts > 5, "{parts}");
}

/// A bottom at radius 40 that turns: between its edges the hull of the ends
/// is half the radius of the tool times the angle lower.
#[test]
fn a_flat_bottom_cuts_no_deeper_than_its_radius() {
    let by = 0.09;
    let tip = DVec3::new(0.0, 0.0, 40.0);
    let m = Move {
        a: tip,
        b: tip,
        turn: (-0.5 * by, 0.5 * by),
    };
    let s = m.sweep(Tool::flat(10.0), 10.0);
    let hull = crate::gjk::ray_cast(|n| s.support(n), DVec3::ZERO, DVec3::Z, 60.0, 1e-4);
    assert!((40.0 - hull.unwrap() - 0.45).abs() < 0.05, "{hull:?}");
    for y in [-1.0, 0.0, 0.7, 1.7] {
        for x in [0.0, 3.0, 9.9] {
            let (low, _) = s.ray(DVec3::new(x, y, 0.0), DVec3::Z).unwrap();
            let r = (low * low + y * y).sqrt();
            assert!((40.0 - r).abs() <= SLACK, "{x} {y}: {r}");
        }
    }
    // The line just below the middle of the bottom meets it on both sides.
    let mut cuts = Vec::new();
    let line = (DVec3::new(0.0, -20.0, 39.9), DVec3::Y);
    let t = Turning::new(&s).unwrap();
    t.cuts(line, (0.0, 40.0), |_, _| true, &mut cuts);
    assert_eq!(cuts.len(), 2, "{cuts:?}");
    assert!(cuts[0].1 < 18.0 && cuts[1].0 > 22.0, "{cuts:?}");
}
