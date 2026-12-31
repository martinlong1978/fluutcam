// SPDX-License-Identifier: MIT OR Apache-2.0

//! The passes of `scallop` on picked faces (#268), measured from the path
//! alone: the places from which the tool touches the faces, from the exact
//! shape of the part, are all within half a stepover or a little more of a
//! cut, the cuts are no longer than such a spacing needs, and they are in
//! few pieces.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_geom::{Point3, Vec3};
use fluut_model::tools::Tool;
use fluut_path::Motion;
use rayon::prelude::*;
use std::f64::consts::{FRAC_PI_2, TAU};
use support::finish::*;
use support::parts::Rng;
use support::step;
use support::turned::{To, turned};

/// A piece of a face: the point at `(u, v)` in 0–1 and the normal there.
type Patch = Box<dyn Fn(f64, f64) -> (Point3, Vec3) + Sync>;

fn length(l: &[Point3]) -> f64 {
    l.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// The tip of a round tool that leaves `stock` on `p` with normal `n`.
fn tip(tl: &Tool, stock: f64, (p, n): (Point3, Vec3)) -> Point3 {
    let (r, c) = (tl.radius(), tl.corner_radius());
    let side = libm::hypot(n.x(), n.y());
    let mut t = p + n * (c + stock) - Vec3::new(0.0, 0.0, c);
    if side > 1e-9 {
        t += Vec3::new(n.x(), n.y(), 0.0) * ((r - c) / side);
    }
    t
}

/// The cuts as short pieces in square columns, to look up what is near.
struct Cuts {
    pieces: Vec<(Point3, Point3)>,
    at: std::collections::HashMap<(i64, i64), Vec<usize>>,
    size: f64,
}

impl Cuts {
    fn new(runs: &[Vec<Point3>], size: f64) -> Cuts {
        let mut c = Cuts {
            pieces: Vec::new(),
            at: Default::default(),
            size,
        };
        for w in runs.iter().flat_map(|l| l.windows(2)) {
            let n = ((w[1] - w[0]).length() / size).ceil().max(1.0) as usize;
            for k in 0..n {
                let at = |k: usize| w[0].lerp(w[1], k as f64 / n as f64);
                let (a, b) = (at(k), at(k + 1));
                let m = a.lerp(b, 0.5);
                let (i, j) = c.cell(m);
                let id = c.pieces.len();
                c.pieces.push((a, b));
                c.at.entry((i, j)).or_default().push(id);
            }
        }
        c
    }

    fn cell(&self, p: Point3) -> (i64, i64) {
        (
            (p.x() / self.size).floor() as i64,
            (p.y() / self.size).floor() as i64,
        )
    }

    /// The distance from `p`, `size` / 2 or more if it is not near.
    fn far(&self, p: Point3) -> f64 {
        let (i, j) = self.cell(p);
        let mut d = f64::INFINITY;
        for x in i - 1..=i + 1 {
            for y in j - 1..=j + 1 {
                for &k in self.at.get(&(x, y)).into_iter().flatten() {
                    let (a, b) = self.pieces[k];
                    d = d.min(fluut_cam::follow::dist_to_seg(p, a, b));
                }
            }
        }
        d
    }
}

/// What the path does on the faces that `patches` are.
#[derive(Debug, Default)]
struct Measure {
    /// The farthest place from a cut, in stepovers, and where it is.
    far: f64,
    at: [f64; 3],
    /// The part of the area that is more than 0.6 stepovers from a cut.
    wide: f64,
    /// The length of the cuts by what one line a stepover would need.
    long: f64,
    pieces: usize,
    area: f64,
}

/// Measures the cuts of `r` over `patches` of the part `g`: places the tool
/// can be at, no lower than `bottom`.
fn measure(
    g: &SetupGeometry,
    r: &Generated,
    (tl, stock): (&Tool, f64),
    s: f64,
    patches: &[Patch],
    bottom: f64,
) -> Measure {
    let rs = runs(r);
    let cuts = Cuts::new(&rs, 4.0 * s);
    let q = reference(g, tl, stock);
    let mut m = Measure {
        pieces: rs.len(),
        ..Default::default()
    };
    let mut wide = 0.0;
    for f in patches {
        let c = |u: f64, v: f64| tip(tl, stock, f(u, v));
        // Steps of a third of a stepover, by the longest line each way.
        let n = |g: &dyn Fn(f64, f64) -> Point3| {
            let long = (0..=8)
                .map(|k| {
                    let l: Vec<Point3> = (0..=16)
                        .map(|i| g(i as f64 / 16.0, k as f64 / 8.0))
                        .collect();
                    length(&l)
                })
                .fold(0.0, f64::max);
            (long / (0.34 * s)).ceil().max(1.0) as usize
        };
        let (nu, nv) = (n(&c), n(&|a, b| c(b, a)));
        let (du, dv) = (1.0 / nu as f64, 1.0 / nv as f64);
        // Of each place its area and distance, if the tool can be there.
        let row = |i: usize| -> Vec<(f64, f64, Point3)> {
            (0..nv)
                .filter_map(|j| {
                    let (u, v) = ((i as f64 + 0.5) * du, (j as f64 + 0.5) * dv);
                    let p = c(u, v);
                    // Free with a little room.
                    let free = p + f(u, v).1 * 2e-3;
                    if p.z() < bottom
                        || q.drop(free.x(), free.y())
                            .is_some_and(|h| h.tip > free.z() + 1e-3)
                    {
                        return None;
                    }
                    let a = c(u + 0.4 * du, v) - c(u - 0.4 * du, v);
                    let b = c(u, v + 0.4 * dv) - c(u, v - 0.4 * dv);
                    Some((a.cross(b).length() / 0.64, cuts.far(p) / s, p))
                })
                .collect()
        };
        let rows: Vec<_> = (0..nu).into_par_iter().map(row).collect();
        for (area, d, p) in rows.into_iter().flatten() {
            m.area += area;
            if d > 0.6 {
                wide += area;
            }
            if d > m.far {
                m.far = d;
                m.at = [p.x(), p.y(), p.z()];
            }
        }
    }
    m.wide = wide / m.area.max(1e-9);
    m.long = rs.iter().map(|l| length(l)).sum::<f64>() * s / m.area.max(1e-9);
    m
}

const UP: Vec3 = Vec3::new(0.0, 0.0, 1.0);

fn flat(x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Patch {
    Box::new(move |u, v| {
        let p = Point3::new(x0 + (x1 - x0) * u, y0 + (y1 - y0) * v, z);
        (p, UP)
    })
}

/// The rounded edge from `p` to `q` (on its axis), from the side `out` up.
fn edge(p: Point3, q: Point3, out: Vec3, f: f64) -> Patch {
    Box::new(move |u, v| {
        let (s, c) = libm::sincos(v * FRAC_PI_2);
        let n = out * c + UP * s;
        (p.lerp(q, u) + n * f, n)
    })
}

/// The ball corner about `c`, a quarter turn from the angle `a`.
fn ball(c: Point3, a: f64, f: f64) -> Patch {
    Box::new(move |u, v| {
        let (s, k) = libm::sincos(v * FRAC_PI_2);
        let (y, x) = libm::sincos(a + u * FRAC_PI_2);
        let n = Vec3::new(x * k, y * k, s);
        (c + n * f, n)
    })
}

const CUSHION: [f64; 3] = [70.0, 45.0, 20.0];
const ROUND: f64 = 8.0;

/// The faces 9–17 of the cushion.
fn cushion_face(i: usize) -> Patch {
    let ([a, b, h], f) = (CUSHION, ROUND);
    let c = |i: usize| {
        let (x, y) = [(f, f), (a - f, f), (a - f, b - f), (f, b - f)][i % 4];
        Point3::new(x, y, h - f)
    };
    let turn = |i: usize| (i as f64 - 1.0) * FRAC_PI_2;
    match i {
        9 => flat(f, f, a - f, b - f, h),
        10..=13 => {
            let (s, k) = libm::sincos(turn(i - 10));
            edge(c(i - 10), c(i - 9), Vec3::new(k, s, 0.0), f)
        }
        _ => ball(c(i - 13), turn(i - 14), f),
    }
}

fn cushion() -> SetupGeometry {
    load_step(&step::cushion([0.0; 3], CUSHION, ROUND))
}

/// A scallop on `faces` of body 0 (all of the part if there are none).
fn scallop(
    g: &SetupGeometry,
    tool: &str,
    faces: &[usize],
    passes: &str,
) -> fluut_model::project::Toolpath {
    let list: Vec<String> = faces
        .iter()
        .map(|&i| format!("{{ face = \"{}\" }}", face_id(&g.bodies[0].id, i as u32)))
        .collect();
    let list = list.join(", ");
    tp(
        "scallop",
        tool,
        &format!("[geometry]\ndrive_faces = [{list}]\n[passes]\n{passes}\n"),
    )
}

/// Runs a scallop with the ball tool at stepover `s` over the picked faces
/// that `patches` are and checks what can be asked of any part.
#[track_caller]
#[allow(clippy::too_many_arguments)]
fn check(
    what: &str,
    g: &SetupGeometry,
    faces: &[usize],
    s: f64,
    more: &str,
    patches: &[Patch],
    long: f64,
    (edges, over): (f64, &[Patch]),
) -> (Generated, Measure) {
    let tl = tool("b6");
    let t = scallop(g, "b6", faces, &format!("stepover = {s}\n{more}"));
    let r = run(g, &t);
    let bottom = env(g).model_bottom;
    let m = measure(g, &r, (&tl, 0.0), s, patches, bottom);
    println!("{what}: {m:.3?} {:?}", warnings(&r));
    assert!(m.far <= 0.7, "{what}: {m:?}");
    assert!(m.wide <= 0.01, "{what}: {m:?}");
    let more = measure(g, &r, (&tl, 0.0), s, over, bottom).area;
    let most = long * (m.area + more) + 0.6 * s * edges;
    assert!(m.long * m.area <= most, "{what}: {m:?} {most}");
    assert_no_gouge(g, &r, &tl, 0.0, 0.01 + 1e-9);
    (r, m)
}

/// The case of #268: the closed band of rounded edges round a body, up to
/// upright. Long closed rings, on the band and nowhere else.
#[test]
fn a_band_of_rounded_edges_gives_closed_rings() {
    let g = cushion();
    let band: Vec<usize> = (10..18).collect();
    let patches: Vec<Patch> = band.iter().map(|&i| cushion_face(i)).collect();
    let s = 0.8;
    let (r, m) = check("band", &g, &band, s, "", &patches, 1.25, (0.0, &[]));
    // The way of the tool from flat to upright, and one more.
    let rings = (FRAC_PI_2 * (ROUND + 3.0) / s).ceil() as usize + 1;
    // The last pass, where the rings from both sides meet, may be in pieces.
    assert!(m.pieces <= rings + 3, "{} pieces, {rings} rings", m.pieces);
    let short = runs(&r).iter().filter(|l| length(l) < 150.0).count();
    assert!(short <= 4, "{short} short ones");
    for l in runs(&r) {
        let q = reference(&g, &tool("b6"), 0.0);
        for p in l {
            let inside = p.x() > ROUND + 0.1
                && p.x() < CUSHION[0] - ROUND - 0.1
                && p.y() > ROUND + 0.1
                && p.y() < CUSHION[1] - ROUND - 0.1;
            assert!(!inside, "{p:?} over the flat");
            assert!(q.drop(p.x(), p.y()).is_none_or(|h| h.tip < p.z() + 0.02));
        }
    }
}

/// The quarter-round of one rounded edge alone: up to where it is upright,
/// with nothing beyond its ends.
#[test]
fn one_rounded_edge() {
    let g = cushion();
    let s = 1.0;
    let (_, m) = check(
        "edge",
        &g,
        &[10],
        s,
        "",
        &[cushion_face(10)],
        1.4,
        (0.0, &[]),
    );
    assert!(m.pieces <= 12, "{m:?}");
}

/// Two edges with the flat top between them: each its own rings, none over
/// the top.
#[test]
fn two_groups_apart() {
    let g = cushion();
    let patches = vec![cushion_face(10), cushion_face(12)];
    let (r, m) = check("two", &g, &[10, 12], 1.0, "", &patches, 1.4, (0.0, &[]));
    assert!(m.pieces <= 24, "{m:?}");
    for p in cut_points(&r) {
        assert!(p.y() < ROUND + 0.1 || p.y() > CUSHION[1] - ROUND - 0.1);
    }
}

/// From the flat top over the edges and down the upright sides to the
/// bottom: the walls get passes as far apart as the rest and no more.
#[test]
fn from_flat_to_upright_down_to_the_bottom() {
    let g = cushion();
    let all: Vec<usize> = (0..8).chain(9..18).collect();
    let ([a, b, h], f) = (CUSHION, ROUND);
    let mut patches: Vec<Patch> = (9..18).map(cushion_face).collect();
    // Tool tips on a wall: its lowest corner radius is the tool's below it.
    patches.push(Box::new(move |u, v| {
        let n = Vec3::new(0.0, -1.0, 0.0);
        (Point3::new(f + (a - 2.0 * f) * u, 0.0, (h - f) * v), n)
    }));
    patches.push(Box::new(move |u, v| {
        let n = Vec3::new(1.0, 0.0, 0.0);
        (Point3::new(a, f + (b - 2.0 * f) * u, (h - f) * v), n)
    }));
    patches.push(Box::new(move |u, v| {
        let (s, c) = libm::sincos(-u * FRAC_PI_2);
        let n = Vec3::new(c, s, 0.0);
        (Point3::new(a - f, f, (h - f) * v) + n * f, n)
    }));
    let (r, _) = check(
        "all",
        &g,
        &all,
        1.2,
        "",
        &patches,
        f64::INFINITY,
        (0.0, &[]),
    );
    let low = cut_points(&r)
        .iter()
        .fold(f64::INFINITY, |l, p| l.min(p.z()));
    assert!((0.0..=0.01).contains(&low), "{low}");
    let long: f64 = runs(&r).iter().map(|l| length(l)).sum();
    // Top, edges and walls, for the tool centre.
    let round = 2.0 * (a + b - 4.0 * f);
    let area = (a - 2.0 * f) * (b - 2.0 * f)
        + round * (FRAC_PI_2 * (f + 3.0) + h - f - 3.0)
        + TAU * (f + 3.0) * (f + 3.0 + h - f - 3.0);
    assert!(long * 1.2 < 1.2 * area, "{long} for {area}");
}

/// The top of a plate with holes and a counterbore, and nothing in them.
#[test]
fn a_face_with_holes() {
    let g = load_step(&step::holes([0.0; 3]));
    let s = 1.5;
    let holes = [
        (15.0, 15.0, 2.5),
        (15.0, 35.0, 2.5),
        (40.0, 25.0, 5.0),
        (62.0, 25.0, 11.0),
    ];
    let edges = 2.0 * (80.0 + 50.0) + holes.iter().map(|h| TAU * h.2).sum::<f64>();
    // A flat that is left out where it is a hole.
    let n = 100;
    let patches: Vec<Patch> = (0..n * n)
        .filter_map(|k| {
            let (x, y) = (
                (k % n) as f64 * 80.0 / n as f64,
                (k / n) as f64 * 50.0 / n as f64,
            );
            let (w, h) = (80.0 / n as f64, 50.0 / n as f64);
            holes
                .iter()
                .all(|&(cx, cy, r)| libm::hypot(x + 0.5 * w - cx, y + 0.5 * h - cy) > r + w)
                .then(|| flat(x, y, x + w, y + h, 15.0))
        })
        .collect();
    let (r, _) = check("holes", &g, &[5], s, "", &patches, 1.25, (edges, &[]));
    let low = (cut_points(&r).into_iter())
        .min_by(|a, b| a.z().total_cmp(&b.z()))
        .unwrap();
    assert!(low.z() > 15.0 - 1e-3, "{low:?}");
}

/// Every tool shape, and stock to leave, on the band of rounded edges.
#[test]
fn other_tools_and_stock_to_leave() {
    let g = cushion();
    let band: Vec<usize> = (10..18).collect();
    let patches: Vec<Patch> = band.iter().map(|&i| cushion_face(i)).collect();
    let s = 1.6;
    for (id, stock) in [("f6", 0.0), ("r6", 0.0), ("r6", 0.4), ("b6", -0.5)] {
        let tl = tool(id);
        let t = scallop(
            &g,
            id,
            &band,
            &format!(
                "stepover = {s}\nstock_to_leave = {stock}\n[heights]\ntop = {{ ref = \"model_top\", offset = 1 }}\n"
            ),
        );
        let r = run(&g, &t);
        let m = measure(&g, &r, (&tl, stock), s, &patches, 0.0);
        println!("{id} {stock}: {m:.3?}");
        assert!(m.far <= 0.7 && m.wide <= 0.01, "{id} {stock}: {m:?}");
        assert!(m.pieces <= 20, "{id} {stock}: {m:?}");
        assert_no_gouge(&g, &r, &tl, stock, 0.01 + 1e-9);
    }
}

/// The slope limits are met on the surface, and what is between them is cut.
#[test]
fn slopes_between_limits() {
    let g = cushion();
    let band: Vec<usize> = (10..18).collect();
    let (lo, hi) = (25.0, 60.0);
    // The slope is 90° at the start of a patch and 0° at its end.
    let patches: Vec<Patch> = (band.iter())
        .map(|&i| {
            let f = cushion_face(i);
            let at = move |v: f64| 1.0 - (hi + (lo - hi) * v) / 90.0;
            Box::new(move |u, v| f(u, at(v))) as Patch
        })
        .collect();
    let s = 0.9;
    let t = scallop(
        &g,
        "b6",
        &band,
        &format!("stepover = {s}\nmin_slope_deg = {lo}\nmax_slope_deg = {hi}\n"),
    );
    let r = run(&g, &t);
    let tl = tool("b6");
    let m = measure(&g, &r, (&tl, 0.0), s, &patches, 0.0);
    assert!(m.far <= 0.7 && m.wide <= 0.01 && m.long <= 1.4, "{m:?}");
    let q = reference(&g, &tl, 0.0);
    for p in cut_points(&r) {
        let d = q.drop(p.x(), p.y()).unwrap().slope.to_degrees();
        assert!((lo - 0.1..=hi + 0.1).contains(&d), "{p:?} at {d}°");
    }
    assert_no_gouge(&g, &r, &tl, 0.0, 0.01 + 1e-9);
}

/// A boundary with sharp corners is never left, by the cuts and by the ways
/// between them.
#[test]
fn a_boundary_is_not_left() {
    let mut g = cushion();
    let star = [
        [35.0, -6.0],
        [48.0, 15.0],
        [76.0, 20.0],
        [45.0, 30.0],
        [20.0, 44.0],
        [24.0, 18.0],
    ];
    let mut pts: Vec<[f64; 3]> = star.iter().map(|p| [p[0], p[1], 20.0]).collect();
    pts.push(pts[0]);
    let mut limit = support::cam::wire(&pts).bodies.remove(0);
    limit.id = "b-limit".into();
    g.bodies.push(limit);
    let s = 1.3;
    for more in ["", "continuous = true\n"] {
        let t = tp(
            "scallop",
            "b6",
            &format!(
                "[geometry]\ndrive_faces = [{{ body = \"{}\" }}]\n\
                 boundary = {{ curves = [{{ body = \"b-limit\" }}], tool_containment = \"centre\" }}\n\
                 [passes]\nstepover = {s}\n{more}",
                g.bodies[0].id
            ),
        );
        let r = run(&g, &t);
        let left_of = |p: Point3, k: usize| {
            let (a, b) = (star[k], star[(k + 1) % 6]);
            let d = [b[0] - a[0], b[1] - a[1]];
            (d[0] * (p.y() - a[1]) - d[1] * (p.x() - a[0])) / libm::hypot(d[0], d[1])
        };
        // Out of the star: how far from its outline.
        let out = |p: Point3| {
            let mut on = false;
            let mut near = f64::INFINITY;
            for k in 0..6 {
                let (a, b) = (star[k], star[(k + 1) % 6]);
                if (a[1] > p.y()) != (b[1] > p.y()) && (left_of(p, k) > 0.0) == (b[1] > a[1]) {
                    on = !on;
                }
                let (a, b) = (
                    Point3::new(a[0], a[1], p.z()),
                    Point3::new(b[0], b[1], p.z()),
                );
                near = near.min(fluut_cam::follow::dist_to_seg(p, a, b));
            }
            if on { 0.0 } else { near }
        };
        let down = r.result.segments().filter(|s| {
            (s.motion()).is_some_and(|m| !matches!(m.motion, Motion::Rapid | Motion::Retract))
        });
        for l in down {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            for k in 0..=20 {
                let p = a.lerp(b, f64::from(k) / 20.0);
                assert!(out(p) <= 1e-6, "{more}{p:?} is {} out", out(p));
            }
        }
        // The flat top in it, to the outline.
        let inside: Vec<Patch> = (0..60 * 60)
            .filter_map(|k| {
                let (x, y) = (f64::from(k % 60) + 8.0, 0.5 * f64::from(k / 60) + 8.0);
                let on = |x: f64, y: f64| out(Point3::new(x, y, 20.0)) == 0.0;
                (x < 62.0 && y < 37.0 && on(x, y) && on(x + 0.5, y + 0.5))
                    .then(|| flat(x, y, x + 0.5, y + 0.5, 20.0))
            })
            .collect();
        let m = measure(&g, &r, (&tool("b6"), 0.0), s, &inside, 0.0);
        println!("star {more}: {m:.3?}");
        assert!(m.area > 100.0 && m.far <= 0.75, "{m:?}");
        assert_no_gouge(&g, &r, &tool("b6"), 0.0, 0.01 + 1e-9);
    }
}

/// Without picks all of the part is cut, with the tool centre over it.
#[test]
fn a_whole_body_without_picks() {
    let g = cushion();
    let patches: Vec<Patch> = (9..18).map(cushion_face).collect();
    let s = 1.4;
    let r = run(&g, &scallop(&g, "b6", &[], &format!("stepover = {s}")));
    let over = |p: Point3| {
        p.x() >= -0.0025
            && p.x() <= CUSHION[0] + 0.0025
            && p.y() >= -0.0025
            && p.y() <= CUSHION[1] + 0.0025
    };
    for p in cut_points(&r) {
        assert!(over(p), "{p:?}");
    }
    // Of the edges only what the tool touches from over the part.
    let rs = runs(&r);
    let cuts = Cuts::new(&rs, 4.0 * s);
    for f in &patches {
        for k in 0..400 {
            let p = tip(
                &tool("b6"),
                0.0,
                f(f64::from(k % 20) / 19.0, f64::from(k / 20) / 19.0),
            );
            if over(p) {
                assert!(cuts.far(p) <= 0.75 * s, "{p:?}: {}", cuts.far(p));
            }
        }
    }
    assert!(rs.len() <= 30, "{}", rs.len());
    assert_no_gouge(&g, &r, &tool("b6"), 0.0, 0.01 + 1e-9);
}

/// The shallow part of a steep and shallow toolpath with the pattern
/// `scallop`: rings a stepover apart up to the threshold and the overlap, no
/// pieces.
#[test]
fn the_shallow_part_of_steep_and_shallow() {
    let g = cushion();
    let faces: Vec<String> = (9..18)
        .map(|i| format!("{{ face = \"{}\" }}", face_id(&g.bodies[0].id, i)))
        .collect();
    let (s, limit, overlap) = (1.1, 50.0, 1.0);
    let t = tp(
        "steep_and_shallow",
        "b6",
        &format!(
            "[geometry]\ndrive_faces = [{}]\n[passes]\nthreshold_deg = {limit}\noverlap = {overlap}\n\
             steep = {{ step_down = 1 }}\nshallow = {{ pattern = \"scallop\", stepover = {s} }}\n",
            faces.join(", ")
        ),
    );
    let r = run(&g, &t);
    let shallow: Vec<Patch> = (9..18)
        .map(|i| {
            let f = cushion_face(i);
            let from = if i == 9 { 0.0 } else { 1.0 - limit / 90.0 };
            Box::new(move |u, v| f(u, from + (1.0 - from) * v)) as Patch
        })
        .collect();
    let m = measure(&g, &r, (&tool("b6"), 0.0), s, &shallow, 0.0);
    println!("steep and shallow: {m:.3?}");
    assert!(m.far <= 0.7 && m.wide <= 0.01, "{m:?}");
    let q = reference(&g, &tool("b6"), 0.0);
    // The overlap is along the surface, on a round of ROUND + 3.
    let most = limit + (overlap / (ROUND + 3.0)).to_degrees() + 0.3;
    let mut rings = 0;
    for l in runs(&r) {
        let slope = |p: &Point3| q.drop(p.x(), p.y()).map_or(90.0, |h| h.slope.to_degrees());
        // A level one on the slopes is of the steep part.
        if l.iter()
            .all(|p| (p.z() - l[0].z()).abs() < 1e-9 && slope(p) > limit - 1.0)
        {
            continue;
        }
        rings += 1;
        for p in &l {
            assert!(slope(p) <= most, "{p:?} at {}°", slope(p));
        }
    }
    // Half of the top, and the edges.
    let width = 0.5 * (CUSHION[1] - 2.0 * ROUND) + (ROUND + 3.0) * limit.to_radians() + overlap;
    assert!(rings <= (width / s).ceil() as usize + 3, "{rings}");
    assert_no_gouge(&g, &r, &tool("b6"), 0.0, 0.01 + 1e-9);
}

/// A part turned from a random profile of flats, slopes, steps, roundings
/// and hollows; some of its faces, in one or two groups.
struct Random {
    g: SetupGeometry,
    faces: Vec<usize>,
    patches: Vec<Patch>,
    /// The length of the circles they end at, for the tool tip.
    edges: f64,
    /// The rounds of the tool over the sharp edges between them.
    over: Vec<Patch>,
    what: String,
}

fn random(rng: &mut Rng, all: bool) -> Random {
    let c = [rng.at(-20.0, 20.0), rng.at(-20.0, 20.0)];
    let r0 = rng.at(18.0, 26.0);
    let mut at = [r0, rng.at(4.0, 8.0)];
    let mut steps = vec![To::Line(r0, 0.0), To::Line(at[0], at[1])];
    while at[0] > 3.0 {
        let d = rng.at(1.0, 9.0).min(at[0] - 0.5);
        let up = rng.at(0.5, 8.0);
        let step = match rng.pick(6) {
            0 => To::Line(at[0] - d, at[1]),
            1 | 2 => To::Line(at[0] - d, (at[1] + up * rng.of(&[1.0, 1.0, -1.0])).max(1.0)),
            3 => To::Line(at[0], (at[1] + up * rng.of(&[1.0, -1.0])).max(1.0)),
            4 => To::Arc {
                centre: [at[0] - d, at[1]],
                to: [at[0] - d, at[1] + d],
                ccw: true,
            },
            _ => To::Arc {
                centre: [at[0], at[1] + d],
                to: [at[0] - d, at[1] + d],
                ccw: false,
            },
        };
        let to = match step {
            To::Line(r, z) => [r, z],
            To::Arc { to, .. } => to,
        };
        let level = |s: &To, p: [f64; 2]| matches!(*s, To::Line(_, z) if z == p[1]);
        let upright = |s: &To, p: [f64; 2]| matches!(*s, To::Line(r, _) if r == p[0]);
        let before = match steps[steps.len() - 2] {
            To::Line(r, z) => [r, z],
            To::Arc { to, .. } => to,
        };
        let last = steps[steps.len() - 1];
        // Two in one plane or cylinder, or none at all.
        if level(&step, at) && level(&last, before)
            || upright(&step, at) && upright(&last, before)
            || libm::hypot(to[0] - at[0], to[1] - at[1]) < 0.3
        {
            continue;
        }
        steps.push(step);
        at = to;
    }
    steps.push(To::Line(0.0, at[1]));
    let g = turned(c, 0.0, &steps).geometry;
    // One or two groups of steps next to each other; never the bottom.
    let n = steps.len();
    let mut on = vec![all; n];
    if !all {
        for _ in 0..1 + rng.pick(2) {
            let i = 1 + rng.pick(n - 1);
            for o in on.iter_mut().skip(i).take(1 + rng.pick(4)) {
                *o = true;
            }
        }
    }
    on[0] = false;
    let mut faces = Vec::new();
    let (mut patches, mut over) = (Vec::<Patch>::new(), Vec::new());
    let mut was = false;
    let (mut p, mut face, mut edges) = ([0.0, 0.0], 0, 0.0);
    for (s, on) in steps.iter().zip(on) {
        let q = match *s {
            To::Line(r, z) => [r, z],
            To::Arc { to, .. } => to,
        };
        let k = if matches!(s, To::Line(..)) && p[1] == q[1] {
            1
        } else {
            2
        };
        if on {
            faces.extend(face..face + k);
            let f = turn(c, p, *s);
            for u in [0.0, 1.0] {
                let t = tip(&tool("b6"), 0.0, f(u, 0.0));
                edges += TAU * libm::hypot(t.x() - c[0], t.y() - c[1]);
            }
            if was && let Some(b) = patches.last() {
                let (n0, n1) = (b(1.0, 0.0).1, f(0.0, 0.0).1);
                // Turned outwards: anti-clockwise in (radius, Z).
                if n0.x() * n1.z() - n0.z() * n1.x() > 1e-6 {
                    over.push(round(c, p, n0, n1));
                }
            }
            patches.push(f);
        }
        face += k;
        was = on;
        p = q;
    }
    Random {
        g,
        faces,
        patches,
        edges,
        over,
        what: format!("{steps:.2?}"),
    }
}

/// The edge at the point `p` of a profile turned about `c`, with the normals
/// from `n0` to `n1`.
fn round(c: [f64; 2], p: [f64; 2], n0: Vec3, n1: Vec3) -> Patch {
    Box::new(move |u, v| {
        let n = n0 * (1.0 - u) + n1 * u;
        let l = n.length().max(1e-9);
        let (y, x) = libm::sincos(v * TAU);
        (
            Point3::new(c[0] + p[0] * x, c[1] + p[0] * y, p[1]),
            Vec3::new(n.x() * x, n.x() * y, n.z()) * (1.0 / l),
        )
    })
}

/// The face that the step `s` of a profile from `p` turns about `c`.
fn turn(c: [f64; 2], p: [f64; 2], s: To) -> Patch {
    Box::new(move |u, v| {
        // The point of the profile and the normal there, away from the part,
        // which is on the left.
        let (at, n) = match s {
            To::Line(r, z) => {
                let d = [r - p[0], z - p[1]];
                let l = libm::hypot(d[0], d[1]);
                ([p[0] + d[0] * u, p[1] + d[1] * u], [d[1] / l, -d[0] / l])
            }
            To::Arc { centre, to, ccw } => {
                let a = |q: [f64; 2]| libm::atan2(q[1] - centre[1], q[0] - centre[0]);
                let turn = if ccw {
                    (a(to) - a(p)).rem_euclid(TAU)
                } else {
                    -(a(p) - a(to)).rem_euclid(TAU)
                };
                let (y, x) = libm::sincos(a(p) + turn * u);
                let r = libm::hypot(p[0] - centre[0], p[1] - centre[1]);
                let side = if ccw { 1.0 } else { -1.0 };
                ([centre[0] + r * x, centre[1] + r * y], [side * x, side * y])
            }
        };
        let (y, x) = libm::sincos(v * TAU);
        (
            Point3::new(c[0] + at[0] * x, c[1] + at[0] * y, at[1]),
            Vec3::new(n[0] * x, n[0] * y, n[1]),
        )
    })
}

/// Random faces of random turned parts.
#[test]
fn random_faces() {
    let count = std::env::var("CASES").map_or(3, |n| n.parse().unwrap());
    let from = std::env::var("FROM").map_or(0, |n| n.parse().unwrap());
    let mut bad = Vec::new();
    for seed in from..from + count {
        let mut rng = Rng::new(26800 + seed);
        let p = random(&mut rng, seed % 5 == 4);
        let s = rng.at(0.8, 2.5);
        let way = rng.of(&["", "direction = \"inside_out\"\n", "continuous = true\n"]);
        let what = format!("{seed}: {:?} s {s:.2} of {}", p.faces, p.what);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // One line a stepover, and half a one along every edge.
            check(
                &what,
                &p.g,
                &p.faces,
                s,
                way,
                &p.patches,
                1.3,
                (p.edges, &p.over),
            );
        }));
        if r.is_err() {
            bad.push(what);
        }
    }
    assert!(bad.is_empty(), "{} of {count} bad: {bad:#?}", bad.len());
}

/// A floor under walls much higher than it, round an island and in rounded
/// corners: the rings along the walls stay out of them, also where a place
/// on the mesh is a little inside.
#[test]
fn a_floor_between_higher_walls() {
    let g = load_step(&step::plate([0.0; 3]));
    let mut bad = Vec::new();
    for id in ["b6", "f6", "r6"] {
        for (s, tol) in [(1.1, 0.1), (2.3, 0.002)] {
            let tl = tool(id);
            let t = scallop(
                &g,
                id,
                &[14],
                &format!("stepover = {s}\nmachining_tolerance = {tol}"),
            );
            let r = run(&g, &t);
            let q = reference(&g, &tl, 0.0);
            let mut worst = (0.0, Point3::new(0.0, 0.0, 0.0));
            let mut low = f64::INFINITY;
            for p in cut_points(&r) {
                low = low.min(p.z());
                let Some(h) = q.drop(p.x(), p.y()) else {
                    continue;
                };
                // How deep, if a step of the tolerance sideways does not clear it.
                let clear = (0..16).any(|k| {
                    let (s, c) = libm::sincos(f64::from(k) * TAU / 16.0);
                    q.drop(p.x() + c * tol, p.y() + s * tol)
                        .is_none_or(|h| h.tip <= p.z() + 1e-6)
                });
                let d = h.tip - p.z();
                if d > tol && !clear && d > worst.0 {
                    worst = (d, p);
                }
            }
            assert!(low > 12.0 - 1e-9, "{id} {s} {tol}: {low}");
            assert!(
                runs(&r).len() < 40,
                "{id} {s} {tol}: {} pieces",
                runs(&r).len()
            );
            if worst.0 > 0.0 {
                bad.push((id, s, tol, worst));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
