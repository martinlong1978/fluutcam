// SPDX-License-Identifier: MIT OR Apache-2.0

//! The side `auto` of `chamfer_2d` (D20 §6): the tool goes where the part is
//! not. What the side should be is known from how each part is made.

mod support;

use fluut_cam::geometry::{BodyGeom, EdgeRef, SetupGeometry, edge_id, edge_points, face_id};
use fluut_cam::{Generated, calculate};
use fluut_geom::{Affine, Point3};
use fluut_model::Diagnostic;
use support::audit::{Shape as Cutter, follow};
use support::cam::*;
use support::chamfered::{Plate, TOP};
use support::parts::{self, Known, Rng, inside, round};
use support::prisms::{Prism, Prisms};
use support::step::{Kind, Profile, Writer};
use support::turned::{To, turned};

/// The offset of the tool axis: the tip radius of `v90` and the tip offset.
const OFF: f64 = 0.1 + 0.5;
/// The tip below the edge, with the default width and tip offset.
const DEEP: f64 = 1.0 + 0.5;

fn faces(ids: &[String]) -> String {
    let v: Vec<String> = ids
        .iter()
        .map(|i| format!("{{ face = \"{i}\" }}"))
        .collect();
    format!("drive_faces = [{}]\n", v.join(", "))
}

fn curves(of: &str, ids: &[String]) -> String {
    let v: Vec<String> = ids
        .iter()
        .map(|i| format!("{{ {of} = \"{i}\" }}"))
        .collect();
    format!("drive_curves = [{}]\n", v.join(", "))
}

fn chamfer(picks: &str, side: Option<&str>) -> fluut_model::project::Toolpath {
    let side = side.map_or(String::new(), |s| format!("side = \"{s}\"\n"));
    tp(
        "chamfer_2d",
        "v90",
        &format!("[geometry]\n{picks}[passes]\n{side}"),
    )
}

/// The stock of a part: the box round it.
fn stock(g: &SetupGeometry) -> Stock {
    let b = g.bounds(0.01);
    Stock::new(
        [b.min.x(), b.min.y(), b.min.z()],
        [b.max.x(), b.max.y(), b.max.z()],
    )
}

fn result(
    g: &SetupGeometry,
    picks: &str,
    side: Option<&str>,
) -> Result<Generated, Vec<Diagnostic>> {
    result_in(g, picks, side, stock(g))
}

fn result_in(
    g: &SetupGeometry,
    picks: &str,
    side: Option<&str>,
    stock: Stock,
) -> Result<Generated, Vec<Diagnostic>> {
    let (t, tool) = (chamfer(picks, side), tool("v90"));
    calculate(&input_of(g, &t, &tool, stock, None)).map_err(|e| e.diagnostics())
}

#[track_caller]
fn made(g: &SetupGeometry, picks: &str) -> Generated {
    result(g, picks, None).unwrap_or_else(|e| panic!("{e:?}"))
}

/// The one error of a toolpath.
#[track_caller]
fn error(g: &SetupGeometry, picks: &str, side: Option<&str>) -> (String, String) {
    let e = result(g, picks, side).expect_err("no error");
    let e: Vec<_> = e.into_iter().filter(Diagnostic::is_error).collect();
    assert_eq!(e.len(), 1, "{e:?}");
    (e[0].code.clone(), e[0].message.clone())
}

#[track_caller]
fn unclear(g: &SetupGeometry, picks: &str, says: &[&str]) {
    let (code, message) = error(g, picks, None);
    assert_eq!(code, "cam.chamfer_2d.side.unclear", "{message}");
    for s in says {
        assert!(message.contains(s), "`{s}` is not in: {message}");
    }
}

/// Whether nothing is said but that leads were fitted in beside the part.
fn only_leads(r: &Generated) -> bool {
    (r.diagnostics.iter()).all(|d| d.code.starts_with("cam.linking.lead."))
}

/// The ends of the cuts, which are the same for the same path.
fn path(r: &Generated) -> Vec<[u64; 3]> {
    (cuts(r).iter())
        .flat_map(|s| [start(s), end(s)])
        .map(|p| [p.x(), p.y(), p.z()].map(f64::to_bits))
        .collect()
}

/// How far `p` is from the closed line `ring`.
fn off(ring: &[[f64; 2]], p: [f64; 2]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let t = (q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]);
            let t = t.clamp(0.0, 1.0);
            libm::hypot(q[0] - t * d[0], q[1] - t * d[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// Upright lines on the walls of a part, all of whose walls are upright: X, Y
/// and the lower and the upper Z. Its section is the same between two heights
/// where something starts or ends.
fn on_walls(k: &Known) -> Vec<[f64; 4]> {
    let s = fluut_cam::section::Sectioner::new(&k.geometry, 1e-3).unwrap();
    let b = k.geometry.bounds(0.01);
    let mut levels: Vec<f64> = (k.walls.iter())
        .flat_map(|w| [w.low, w.high])
        .chain(k.flats.iter().map(|f| f.1))
        .chain([b.min.z(), b.max.z()])
        .collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let mut points = Vec::new();
    for w in levels.windows(2) {
        for g in s.section(0.5 * (w[0] + w[1])).unwrap().region.segs() {
            let n = (g.length() / 0.1).ceil() as usize;
            let at = (0..n).map(|i| g.point_at(i as f64 / n as f64));
            points.extend(at.map(|q| [q.x(), q.y(), w[0], w[1]]));
        }
    }
    points
}

/// How deep the tool is in the part on its way round `ring`, whose edge is at
/// `z`, beside the chamfer that this edge is to get. It is worked out from the
/// ring and from lines on the walls of the part, and not from a toolpath.
/// Below 0 it stays off them. The points of `ring` are close together.
fn cut_beside(part: &[[f64; 4]], ring: &[[f64; 2]], z: f64, within: bool) -> f64 {
    // The tool gets wider upwards, so the highest place of a line that is not
    // in the chamfer is the deepest in the tool.
    let mut points: Vec<([f64; 2], f64)> = (part.iter())
        .filter_map(|&[x, y, low, high]| {
            let by = off(ring, [x, y]);
            // The chamfer is on the side of the part only.
            let other = by > 0.02 && inside(ring, [x, y]) == within;
            let h = if other || high > z + 1e-6 {
                high
            } else {
                high.min(z - 1.02 + by)
            };
            (by < 7.0 && h >= low).then_some(([x, y], h - z + DEEP))
        })
        .collect();
    points.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    // Places of the axis: beside each side, and round each corner.
    let mut axis = Vec::new();
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = libm::hypot(d[0], d[1]);
        for o in [OFF / l, -OFF / l] {
            axis.push([a[0] + o * d[1], a[1] - o * d[0]]);
            axis.push([b[0] + o * d[1], b[1] - o * d[0]]);
        }
        let c = ring[(i + ring.len() - 1) % ring.len()];
        let e = [a[0] - c[0], a[1] - c[1]];
        if (e[0] * d[1] - e[1] * d[0]).abs() > 0.3 * l * libm::hypot(e[0], e[1]) {
            axis.extend((0..12).map(|k| {
                let t = f64::from(k) * std::f64::consts::FRAC_PI_6;
                [a[0] + OFF * libm::cos(t), a[1] + OFF * libm::sin(t)]
            }));
        }
    }
    axis.retain(|p| inside(ring, *p) == within && off(ring, *p) > OFF - 6e-3);
    let v = Cutter::of(&tool("v90"));
    (axis.iter())
        .flat_map(|p| {
            let v = &v;
            let from = points.partition_point(|q| q.0[0] < p[0] - 6.1);
            (points[from..].iter())
                .take_while(|(q, _)| q[0] < p[0] + 6.1)
                .filter(|(q, _)| (q[1] - p[1]).abs() < 6.1)
                .map(move |(q, h)| v.depth(libm::hypot(q[0] - p[0], q[1] - p[1]), *h))
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Whether the cuts beside `ring`, whose edge is at `z`, are in it or round
/// it. They must be all of it, and on one side.
#[track_caller]
fn cut_inside(r: &Generated, ring: &[[f64; 2]], z: f64) -> bool {
    let off = |p: [f64; 2]| off(ring, p);
    let mut at = Vec::new();
    for s in cuts(r) {
        for l in fluut_path::linearize(s, 1e-3) {
            let (a, b) = (start(&l), end(&l));
            let n = (a.distance(b) / 0.2).ceil().max(1.0) as usize;
            at.extend((0..=n).map(|k| a.lerp(b, k as f64 / n as f64)));
        }
    }
    at.retain(|p| (p.z() - (z - DEEP)).abs() < 1e-6 && (off([p.x(), p.y()]) - OFF).abs() < 5e-3);
    assert!(
        at.len() > 8,
        "no cut beside the edge at Z {z}: {:?} {:?} {:?}",
        cut_levels(r),
        ring[0],
        r.diagnostics
    );
    let within: Vec<bool> = at.iter().map(|p| inside(ring, [p.x(), p.y()])).collect();
    assert!(within.iter().all(|w| *w == within[0]), "on both sides");
    within[0]
}

/// The edges of the part that `f` takes, all their points at `z`.
fn edges(g: &SetupGeometry, z: f64, f: impl Fn(f64, f64) -> bool) -> Vec<String> {
    let BodyGeom::Brep(b) = &g.bodies[0].geom else {
        panic!("no solid");
    };
    (0..b.edges.len() as u32)
        .filter(|&i| {
            let p = edge_points(EdgeRef::Brep(b, i), 0.01);
            p.iter()
                .all(|p| (p.z() - z).abs() < 1e-9 && f(p.x(), p.y()))
        })
        .map(|i| edge_id(&g.bodies[0].id, i))
        .collect()
}

/// A plate 80 × 60 whose top is at Z 10 up to X 60 and at Z 6 beyond, with a
/// through hole, and a boss up to Z 16 with a blind hole in it.
struct Part {
    g: SetupGeometry,
    outline: Profile,
    hole: Profile,
    boss: Profile,
    in_boss: Profile,
}

const WALL: f64 = 60.0;

/// The edges of a loop, its line, its height and whether the tool goes inside.
type Ring = (Vec<String>, Vec<[f64; 2]>, f64, bool);

fn part() -> Part {
    let mut w = Writer::new([0.0; 3]);
    let outline = Profile::rect(0.0, 0.0, WALL, 60.0);
    let hole = Profile::circle(48.0, 45.0, 5.0);
    let boss = Profile::rounded_rect(10.0, 10.0, 36.0, 34.0, 4.0);
    let in_boss = Profile::circle(22.0, 21.0, 4.0);
    let line = |a, b| (a, b, Kind::Line);
    for (y, n) in [(0.0, -1.0), (60.0, 1.0)] {
        let p = [
            [0.0, y, 0.0],
            [80.0, y, 0.0],
            [80.0, y, 6.0],
            [WALL, y, 6.0],
            [WALL, y, 10.0],
            [0.0, y, 10.0],
        ];
        let mut e: Vec<_> = (0..6).map(|i| line(p[i], p[(i + 1) % 6])).collect();
        if n > 0.0 {
            e = (0..6).rev().map(|i| line(p[(i + 1) % 6], p[i])).collect();
        }
        w.plane_face(&e, [0.0, n, 0.0], [1.0, 0.0, 0.0]);
    }
    for (x, a, b, n) in [
        (0.0, 0.0, 10.0, -1.0),
        (80.0, 0.0, 6.0, 1.0),
        (WALL, 6.0, 10.0, 1.0),
    ] {
        let p = [[x, 0.0, a], [x, 60.0, a], [x, 60.0, b], [x, 0.0, b]];
        let mut e: Vec<_> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
        if n < 0.0 {
            e = (0..4).rev().map(|i| line(p[(i + 1) % 4], p[i])).collect();
        }
        w.plane_face(&e, [n, 0.0, 0.0], [0.0, 1.0, 0.0]);
    }
    w.cap(
        &Profile::rect(0.0, 0.0, 80.0, 60.0),
        std::slice::from_ref(&hole),
        0.0,
        false,
    );
    w.cap(&outline, &[boss.clone(), hole.clone()], 10.0, true);
    w.cap(&Profile::rect(WALL, 0.0, 80.0, 60.0), &[], 6.0, true);
    w.walls(&hole, 0.0, 10.0, false);
    w.walls(&boss, 10.0, 16.0, true);
    w.cap(&boss, std::slice::from_ref(&in_boss), 16.0, true);
    w.walls(&in_boss, 4.0, 16.0, false);
    w.cap(&in_boss, &[], 4.0, true);
    Part {
        g: load(&w.finish("part")),
        outline,
        hole,
        boss,
        in_boss,
    }
}

impl Part {
    /// The edges of `p` at `z`.
    fn ring(&self, p: &Profile, z: f64) -> Vec<String> {
        let ring = round(p, 0.02);
        let near = |x: f64, y: f64| {
            (0..ring.len()).any(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let l = libm::hypot(b[0] - a[0], b[1] - a[1]);
                let (u, v) = (
                    libm::hypot(x - a[0], y - a[1]),
                    libm::hypot(x - b[0], y - b[1]),
                );
                u + v < l + 1e-3
            })
        };
        let BodyGeom::Brep(b) = &self.g.bodies[0].geom else {
            panic!("no solid");
        };
        // The writer runs a cap that looks down, the hole of a cap and the
        // foot of a wall all the same way round, and then it writes the edge
        // between two faces twice: two edges in the same place, of which one
        // is picked here.
        let mut seen: Vec<Vec<[i64; 3]>> = Vec::new();
        let e: Vec<String> = (0..b.edges.len() as u32)
            .filter(|&i| {
                let q = edge_points(EdgeRef::Brep(b, i), 0.01);
                let inside = (q.iter()).all(|q| (q.z() - z).abs() < 1e-9 && near(q.x(), q.y()));
                let mut at: Vec<[i64; 3]> = (q.iter())
                    .map(|q| [q.x(), q.y(), q.z()].map(|v| (v * 1e4).round() as i64))
                    .collect();
                at.sort_unstable();
                let new = inside && !seen.contains(&at);
                if new {
                    seen.push(at);
                }
                new
            })
            .map(|i| edge_id(&self.g.bodies[0].id, i))
            .collect();
        assert_eq!(e.len(), p.pts.len(), "{e:?}");
        e
    }

    /// The four loops with a side: their edges, outline, height and whether
    /// the tool goes inside.
    fn loops(&self) -> Vec<Ring> {
        [
            (&self.outline, 10.0, false),
            (&self.hole, 10.0, true),
            (&self.boss, 16.0, false),
            (&self.in_boss, 16.0, true),
        ]
        .map(|(p, z, inside)| (self.ring(p, z), round(p, 0.1), z, inside))
        .into()
    }
}

#[test]
fn each_loop_alone_and_all_in_every_order() {
    let p = part();
    let loops = p.loops();
    let mut length = 0.0;
    for (e, ring, z, want) in &loops {
        for side in [None, Some("auto")] {
            let r = result(&p.g, &curves("edge", e), side).unwrap();
            assert_eq!(cut_inside(&r, ring, *z), *want, "the loop at {:?}", ring[0]);
            assert!(only_leads(&r), "{:?}", r.diagnostics);
            length += 0.5 * cuts(&r).iter().map(|s| s.length()).sum::<f64>();
        }
    }
    let mut orders = 0;
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                let d = 6usize.wrapping_sub(a + b + c);
                if a == b || b == c || a == c || d > 3 || [a, b, c].contains(&d) {
                    continue;
                }
                orders += 1;
                let e: Vec<String> = [a, b, c, d]
                    .iter()
                    .flat_map(|&i| loops[i].0.clone())
                    .collect();
                let r = made(&p.g, &curves("edge", &e));
                for (_, ring, z, want) in &loops {
                    assert_eq!(cut_inside(&r, ring, *z), *want, "{a}{b}{c}{d}");
                }
                let all: f64 = cuts(&r).iter().map(|s| s.length()).sum();
                assert!((all - length).abs() < 1e-6, "{all} {length}");
            }
        }
    }
    assert_eq!(orders, 24);
}

#[test]
fn an_edge_at_the_foot_of_a_wall_has_no_side() {
    let p = part();
    // The foot of the boss is in the middle of the plate.
    let foot = p.ring(&p.boss, 10.0);
    unclear(
        &p.g,
        &curves("edge", &foot),
        &["the loop", "on both sides", "10.000)"],
    );
    // The step: only its edge at X 60 is at the foot of a wall.
    let step = edges(&p.g, 6.0, |_, _| true);
    unclear(
        &p.g,
        &curves("edge", &step),
        &["on both sides", "(60.000, 30.000, 6.000)"],
    );
    // The message names that loop among the others.
    let hole = p.ring(&p.hole, 10.0);
    let both = [hole.clone(), step].concat();
    unclear(
        &p.g,
        &curves("edge", &both),
        &["loop 2 of 2", "(60.000, 30.000, 6.000)"],
    );
    // The floor of the blind hole.
    let floor = p.ring(&p.in_boss, 4.0);
    unclear(&p.g, &curves("edge", &floor), &["on both sides"]);
    // Nothing is below the underside.
    let under = p.ring(&p.hole, 0.0);
    unclear(&p.g, &curves("edge", &under), &["on neither side"]);
    // A side that is set is not asked for.
    assert!(result(&p.g, &curves("edge", &under), Some("inside")).is_ok());
    // One message for each reason.
    let all = [hole, foot.clone(), under].concat();
    let e = result(&p.g, &curves("edge", &all), None).err().unwrap();
    let says: Vec<_> = e
        .iter()
        .map(|d| (d.code.as_str(), d.message.as_str()))
        .collect();
    assert_eq!(says.len(), 2, "{says:?}");
    assert!(
        says[0].1.contains("loop 2 of 3") && says[1].1.contains("loop 3 of 3"),
        "{says:?}"
    );
}

#[test]
fn open_chains_keep_right_and_can_ask_the_part() {
    let p = part();
    // The free edges of the step, without the foot of the wall.
    let step: Vec<String> = edges(&p.g, 6.0, |_, _| true)
        .into_iter()
        .filter(|e| !edges(&p.g, 6.0, |x, _| (x - WALL).abs() < 1e-9).contains(e))
        .collect();
    assert_eq!(step.len(), 3);
    // No stock above the step: the flutes would be too short for it.
    let low = || Stock::new([0.0; 3], [80.0, 60.0, 6.0]);
    let all = |s: Option<&str>| result_in(&p.g, &curves("edge", &step), s, low());
    // Without a side, and with `right`: the same toolpath.
    match (all(None), all(Some("right"))) {
        (Ok(a), Ok(b)) => {
            assert!(!path(&a).is_empty() && path(&a) == path(&b));
            assert_eq!(codes(&a), codes(&b));
        }
        (Err(a), Err(b)) => assert_eq!(a[0].code, b[0].code),
        (a, b) => panic!("{} {}", a.is_ok(), b.is_ok()),
    }
    // The chain ends at the wall at X 60, where the axis is 0.6 mm beside the
    // corner of it, so the tool is in the wall there, from the edge up. That
    // is an error for the side the part gives, and a warning for a set one.
    let cut = "cam.chamfer_2d.part_cut";
    let found: Vec<_> = ["left", "right"]
        .iter()
        .filter_map(|s| all(Some(s)).ok())
        .collect();
    assert_eq!(found.len(), 1, "of left and right one is in the part");
    assert!(codes(&found[0]).contains(&cut.to_string()));
    assert_eq!(error(&p.g, &curves("edge", &step), Some("auto")).0, cut);
    // The edge at X 80 alone is away from the wall: the tool is beyond it.
    let far = edges(&p.g, 6.0, |x, _| (x - 80.0).abs() < 1e-9);
    let far = curves("edge", &far);
    let r = result_in(&p.g, &far, Some("auto"), low()).unwrap();
    assert!(only_leads(&r), "{:?}", r.diagnostics);
    assert!(!cuts(&r).is_empty());
    let ends = r.result.segments().filter_map(|s| s.end()).map(|e| e.xyz);
    for q in ends.filter(|q| (q.z() - (6.0 - DEEP)).abs() < 1e-6) {
        assert!(q.x() > 80.0, "{q:?}");
    }
    let good = ["left", "right"]
        .map(|s| result_in(&p.g, &far, Some(s), low()).is_ok_and(|a| path(&a) == path(&r)));
    assert_ne!(good[0], good[1]);
}

/// The one flat face of a turned part at `z` that looks up.
fn cap(g: &SetupGeometry, z: f64) -> String {
    let BodyGeom::Brep(b) = &g.bodies[0].geom else {
        panic!("no solid");
    };
    let at: Vec<u32> = (0..b.faces.len() as u32)
        .filter(|&f| {
            let r = fluut_cam::geometry::face_z_range(b, f, 0.01);
            (r.lo - z).abs() < 1e-9 && (r.hi - z).abs() < 1e-9
        })
        .collect();
    assert_eq!(at.len(), 1);
    curves("face", &[face_id(&g.bodies[0].id, at[0])])
}

fn disc(r: f64) -> Vec<[f64; 2]> {
    round(&Profile::circle(0.0, 0.0, r), 0.1)
}

#[test]
fn walls_that_slope_below_the_edge() {
    // A wall that leans out or in below a top of radius 10: up to 45°, and
    // nearly flat.
    for (foot, want) in [
        (10.5, true),
        (18.0, true),
        (28.0, true),
        (7.0, true),
        (190.0, false),
    ] {
        let t = turned(
            [0.0; 2],
            0.0,
            &[
                To::Line(foot, 0.0),
                To::Line(foot, 2.0),
                To::Line(10.0, 10.0),
                To::Line(0.0, 10.0),
            ],
        );
        let pick = cap(&t.geometry, 10.0);
        match result(&t.geometry, &pick, None) {
            Ok(r) => assert!(want && !cut_inside(&r, &disc(10.0), 10.0), "{foot}"),
            // Where the wall leans far out the tip touches it.
            Err(e) if want => {
                assert!(foot > 10.5, "{foot}: {e:?}");
                assert_eq!(e[0].code, "cam.chamfer_2d.tip_gouge", "{foot}: {e:?}");
            }
            Err(_) => unclear(&t.geometry, &pick, &["on both sides"]),
        }
    }
    // A hole that gets wider or narrower downwards.
    for (foot, clear) in [(12.0, true), (9.5, true), (5.0, false)] {
        let t = turned(
            [0.0; 2],
            0.0,
            &[
                To::Line(30.0, 0.0),
                To::Line(30.0, 10.0),
                To::Line(10.0, 10.0),
                To::Line(foot, 2.0),
                To::Line(0.0, 2.0),
            ],
        );
        // The edge alone.
        let e = edges(&t.geometry, 10.0, |x, y| libm::hypot(x, y) < 11.0);
        match result(&t.geometry, &curves("edge", &e), None) {
            Ok(r) => assert!(clear && cut_inside(&r, &disc(10.0), 10.0), "{foot}"),
            Err(e) => {
                assert!(!clear, "{foot}: {e:?}");
                assert_eq!(e[0].code, "cam.chamfer_2d.tip_gouge", "{foot}: {e:?}");
            }
        }
    }
}

#[test]
fn an_edge_that_runs_into_a_fillet_is_not_sharp() {
    // The top goes over into a fillet, so the part is on both sides just
    // below the line between them.
    for r in [0.5, 2.0, 5.0] {
        let t = turned(
            [0.0; 2],
            0.0,
            &[
                To::Line(12.0, 0.0),
                To::Line(12.0, 10.0 - r),
                To::Arc {
                    centre: [12.0 - r, 10.0 - r],
                    to: [12.0 - r, 10.0],
                    ccw: true,
                },
                To::Line(0.0, 10.0),
            ],
        );
        unclear(&t.geometry, &cap(&t.geometry, 10.0), &["on both sides"]);
    }
}

#[test]
fn webs_thinner_than_the_chamfer() {
    // A tube whose wall is thinner than the chamfer is wide.
    let tube = |wall: f64| {
        let mut w = Writer::new([0.0; 3]);
        let (o, i) = (
            Profile::circle(0.0, 0.0, 10.0),
            Profile::circle(0.0, 0.0, 10.0 - wall),
        );
        w.walls(&o, 0.0, 12.0, true);
        w.walls(&i, 0.0, 12.0, false);
        w.cap(&o, std::slice::from_ref(&i), 0.0, false);
        w.cap(&o, std::slice::from_ref(&i), 12.0, true);
        load(&w.finish("tube"))
    };
    for wall in [0.8, 0.4, 0.1] {
        let g = tube(wall);
        let id = |k: [u32; 2]| faces(&k.map(|k| face_id(&g.bodies[0].id, k)));
        let (out, hole) = (made(&g, &id([0, 1])), made(&g, &id([2, 3])));
        assert!(!cut_inside(&out, &disc(10.0), 12.0), "{wall}");
        assert!(cut_inside(&hole, &disc(10.0 - wall), 12.0), "{wall}");
    }
    // Thinner than what can be asked for.
    let g = tube(0.03);
    let id = faces(&[0, 1].map(|k| face_id(&g.bodies[0].id, k)));
    unclear(&g, &id, &["on neither side"]);
}

#[test]
fn a_hole_too_small_for_the_tool_is_said() {
    let mut w = Writer::new([0.0; 3]);
    let sides = Profile::rect(0.0, 0.0, 30.0, 30.0);
    let hole = Profile::circle(15.0, 15.0, 0.5);
    w.walls(&sides, 0.0, 10.0, true);
    w.cap(&sides, std::slice::from_ref(&hole), 0.0, false);
    w.cap(&sides, std::slice::from_ref(&hole), 10.0, true);
    w.walls(&hole, 0.0, 10.0, false);
    let g = load(&w.finish("small"));
    let r = made(&g, &cap(&g, 10.0));
    assert!(!cut_inside(&r, &round(&sides, 0.1), 10.0));
    assert_eq!(codes(&r), ["cam.chamfer_2d.offset_empty"]);
    let m = &r.diagnostics[0].message;
    assert!(m.contains("loop 2 of 2") && m.contains("10.000)"), "{m}");
}

fn prism(c: [f64; 2], w: f64, d: f64, top: f64) -> Prism {
    Prism::block(c, w, d, 0.0, top)
}

/// The top face of prism `i`.
fn top(i: usize) -> String {
    curves("face", &[face_id(&format!("b-{i}"), 1)])
}

/// Prism `p` from `z` up.
fn on(mut g: SetupGeometry, i: usize, z: f64) -> SetupGeometry {
    let up = Affine::from_rigid(&fluut_geom::Rigid::from_rotation_translation(
        glam::DQuat::IDENTITY,
        fluut_geom::Vec3::new(0.0, 0.0, z),
    ));
    let b = SetupGeometry::transformed(&g.bodies[i..=i], &up).unwrap();
    g.bodies[i] = b.bodies[0].clone();
    g
}

#[test]
fn several_bodies_are_one_part() {
    let p = Prisms(vec![
        prism([20.0, 20.0], 40.0, 40.0, 10.0),
        prism([20.0, 20.0], 16.0, 12.0, 8.0),
    ]);
    // A block that stands on a plate.
    let g = on(p.geometry(), 1, 10.0);
    let ring = |p: &Prism| p.outline.clone();
    assert!(!cut_inside(&made(&g, &top(0)), &ring(&p.0[0]), 10.0));
    assert!(!cut_inside(&made(&g, &top(1)), &ring(&p.0[1]), 18.0));
    let foot = curves("face", &[face_id("b-1", 0)]);
    unclear(&g, &foot, &["on both sides"]);
    // Two blocks side by side: no edge where they touch.
    let g = Prisms(vec![
        prism([10.0, 10.0], 20.0, 20.0, 10.0),
        prism([30.0, 10.0], 20.0, 20.0, 10.0),
    ])
    .geometry();
    unclear(&g, &top(0), &["on both sides", "(20.000, 10.000, 10.000)"]);
    // A higher one beside the edge, nearer than the tip: the last word is
    // that of the check of the tip, which names the place.
    let near = Prisms(vec![
        prism([10.0, 10.0], 20.0, 20.0, 10.0),
        prism([30.0, 10.0], 19.0, 20.0, 14.0),
    ])
    .geometry();
    let (code, message) = error(&near, &top(0), None);
    assert_eq!(code, "cam.chamfer_2d.tip_gouge");
    assert!(message.contains("the loop"), "{message}");
    assert!(message.contains("(20.6"), "{message}");
    // Two of the same outline on each other: the edge between them is in the
    // middle of a wall, and the cone would go into the upper one.
    let p = Prisms(vec![
        prism([10.0, 10.0], 20.0, 20.0, 10.0),
        prism([10.0, 10.0], 20.0, 20.0, 5.0),
    ]);
    let g = on(p.geometry(), 1, 10.0);
    assert_eq!(error(&g, &top(0), None).0, "cam.chamfer_2d.part_cut");
}

/// A block whose top edge is at Z 10, with another body beside it or on it:
/// what starts within the reach of the tool is an error, and never cut. What
/// is out of its reach changes nothing.
#[test]
fn a_wall_or_a_step_within_the_reach_of_the_cone() {
    let block = || prism([10.0, 10.0], 20.0, 20.0, 10.0);
    let try_it = |other: Prism, z: f64| {
        let g = on(Prisms(vec![block(), other]).geometry(), 1, z);
        match result(&g, &top(0), None) {
            Ok(r) => {
                assert!(!cut_inside(&r, &block().outline, 10.0));
                assert!(only_leads(&r), "{:?}", r.diagnostics);
                None
            }
            Err(e) => Some(e[0].code.clone()),
        }
    };
    let (cut, tip) = ("cam.chamfer_2d.part_cut", "cam.chamfer_2d.tip_gouge");
    // On the block, `in_` from all its edges: also a low one. The cone is
    // 1 mm in at the edge, and wider above it.
    // The tool is 12 mm wide and its axis 0.6 mm off the edge. Over the block
    // it reaches 1 mm in at the height of the edge, as much more as it is
    // higher, and 5.4 mm in from 4.4 mm up.
    for (in_, high, want) in [
        (0.1, 8.0, Some(cut)),
        (0.5, 8.0, Some(cut)),
        (0.5, 0.3, Some(cut)),
        (0.9, 0.2, Some(cut)),
        (1.5, 8.0, Some(cut)),
        (1.5, 0.3, None),
        (5.0, 8.0, Some(cut)),
        (5.0, 3.8, None),
        (5.3, 8.0, Some(cut)),
        (5.5, 8.0, None),
    ] {
        let d = 20.0 - 2.0 * in_;
        let found = try_it(prism([10.0, 10.0], d, d, high), 10.0);
        assert_eq!(found.as_deref(), want, "{in_} in, {high} high");
    }
    // Beside it, `gap` off: as high as the edge, higher, and lower. There the
    // flat tip is from 0.5 to 0.7 mm off and 1.5 mm down, the cone is as much
    // higher as it is further off, so it is at the height of the edge 2.2 mm
    // off, and the widest part is 6.6 mm off.
    for (gap, high, want) in [
        (0.1, 10.0, Some(tip)),
        (0.6, 10.0, Some(tip)),
        (0.8, 10.0, Some(cut)),
        (1.4, 10.0, Some(cut)),
        (1.4, 18.0, Some(cut)),
        (1.7, 10.0, Some(cut)),
        (2.0, 10.0, Some(cut)),
        (2.3, 10.0, None),
        (3.0, 18.0, Some(cut)),
        (6.4, 18.0, Some(cut)),
        (6.8, 18.0, None),
        (0.9, 9.5, Some(cut)),
        (1.4, 9.5, Some(cut)),
        (1.8, 9.5, None),
    ] {
        let found = try_it(prism([30.0 + gap, 10.0], 20.0, 12.0, high), 0.0);
        assert_eq!(found.as_deref(), want, "{gap} off, {high} high");
    }
    // A step out of the wall below the edge, `out` wide and `down` from it.
    for (out, down, want) in [
        (0.1, 0.5, Some(cut)),
        (0.3, 0.5, Some(cut)),
        (0.4, 1.2, Some(cut)),
        (0.3, 1.6, None),
        (4.0, 1.2, Some(tip)),
        (4.0, 1.6, None),
    ] {
        let w = 20.0 + 2.0 * out;
        let found = try_it(prism([10.0, 10.0], w, w, 10.0 - down), 0.0);
        assert_eq!(found.as_deref(), want, "{out} out, {down} down");
    }
    // With a side that is set the user has the word, and is told.
    let g = on(
        Prisms(vec![block(), prism([10.0, 10.0], 19.0, 19.0, 0.3)]).geometry(),
        1,
        10.0,
    );
    let r = result(&g, &top(0), Some("outside")).unwrap();
    assert!(codes(&r).contains(&cut.to_string()), "{:?}", codes(&r));
}

/// Two edges closer together than the chamfers are wide, both picked: each is
/// cut as it should be, and neither is a cut into the part. With only one of
/// them picked the other would be cut too.
#[test]
fn a_slot_between_two_picked_edges() {
    let g = Prisms(vec![
        prism([10.0, 10.0], 20.0, 20.0, 10.0),
        prism([31.3, 10.0], 20.0, 20.0, 10.0),
    ])
    .geometry();
    let both = curves("face", &[face_id("b-0", 1), face_id("b-1", 1)]);
    assert!(only_leads(&made(&g, &both)));
    assert_eq!(error(&g, &top(0), None).0, "cam.chamfer_2d.part_cut");
}

#[test]
fn a_mesh_has_the_same_sides() {
    use fluut_topo::synth;
    let body = |t: &[synth::Tri]| {
        let mut b = fluut_topo::mesh::to_breps(&synth::mesh(t)).remove(0);
        fluut_topo::pcurve::compute(&mut b);
        SetupGeometry {
            bodies: vec![fluut_cam::geometry::SetupBody {
                id: "b-1".into(),
                geom: BodyGeom::Brep(b),
            }],
        }
    };
    let g = body(&synth::pocket_block());
    let BodyGeom::Brep(b) = &g.bodies[0].geom else {
        panic!("no solid");
    };
    // Each flat pick by its height.
    let flat = |z: f64| -> String {
        let at = b.pick_faces().find(|p| {
            p.faces.iter().all(|&f| {
                let r = fluut_cam::geometry::face_z_range(b, f, 0.01);
                (r.lo - z).abs() < 1e-6 && (r.hi - z).abs() < 1e-6
            })
        });
        curves("face", &[face_id("b-1", at.unwrap().id)])
    };
    let high = g.bounds(0.1).max.z();
    let (auto, bb) = (made(&g, &flat(high)), g.bounds(0.1));
    let [lo, hi] = [bb.min, bb.max];
    let sides = round(&Profile::rect(lo.x(), lo.y(), hi.x(), hi.y()), 0.1);
    assert!(!cut_inside(&auto, &sides, high));
    // The pocket: what is not outside is in it, off its walls.
    let within: Vec<Point3> = (cuts(&auto).iter())
        .map(|s| end(s))
        .filter(|p| inside(&sides, [p.x(), p.y()]))
        .collect();
    assert!(within.len() > 3);
    let part = fluut_cam::section::Sectioner::new(&g, 0.01).unwrap();
    let part = part.section(high - 0.5).unwrap().region;
    for p in within {
        let q = fluut_geom::Point2::new(p.x(), p.y());
        assert_eq!(part.contains(q), fluut_cam::Inside::Out, "{q:?}");
        assert!((part.boundary_distance(q) - OFF).abs() < 1e-3, "{q:?}");
    }
    unclear(&g, &flat(12.0), &["on both sides"]);
}

#[test]
fn turned_and_mirrored_parts() {
    let p = part();
    let turn = |axis: [f64; 3], deg: f64| {
        let q = glam::DQuat::from_axis_angle(
            glam::DVec3::from_array(axis).normalize(),
            deg.to_radians(),
        );
        Affine::from_rigid(&fluut_geom::Rigid::from_rotation_translation(
            q,
            fluut_geom::Vec3::new(3.0, -7.0, 11.0),
        ))
    };
    let moved = |a: &Affine| SetupGeometry::transformed(&p.g.bodies, a).unwrap();
    // Mirrored, scaled and turned about Z: as before.
    for a in [
        Affine::scale(-1.0, 1.0, 1.0),
        Affine::scale(1.0, -1.0, 1.0),
        Affine::scale(1.1, 1.1, 1.1),
        turn([0.0, 0.0, 1.0], 37.0),
    ] {
        let g = moved(&a);
        for (e, ring, z, want) in p.loops() {
            let to = |v: &[f64; 2], z: f64| a.apply_point(Point3::new(v[0], v[1], z));
            let ring: Vec<[f64; 2]> = (ring.iter().map(|v| to(v, z)))
                .map(|p| [p.x(), p.y()])
                .collect();
            let r = made(&g, &curves("edge", &e));
            assert_eq!(cut_inside(&r, &ring, to(&[0.0; 2], z).z()), want);
        }
    }
    // Upside down: the underside is the top, and only the through hole is in
    // it. What was an upper edge of it looks down now.
    for axis in [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.3, 1.0, 0.0]] {
        let a = turn(axis, 180.0);
        let g = moved(&a);
        for (profile, want) in [
            (&p.hole, true),
            (&Profile::rect(0.0, 0.0, 80.0, 60.0), false),
        ] {
            let at = |v: &[f64; 2]| a.apply_point(Point3::new(v[0], v[1], 0.0));
            let ring: Vec<[f64; 2]> = round(profile, 0.1)
                .iter()
                .map(at)
                .map(|p| [p.x(), p.y()])
                .collect();
            let r = made(&g, &curves("edge", &p.ring(profile, 0.0)));
            assert_eq!(cut_inside(&r, &ring, 11.0), want, "{axis:?}");
        }
        let under = curves("edge", &p.ring(&p.outline, 10.0)[..]);
        assert_eq!(error(&g, &under, None).0, "cam.chamfer_2d.side.unclear");
    }
    // On its side: the face at X 0 looks up.
    let a = turn([0.0, 1.0, 0.0], 90.0);
    let g = moved(&a);
    let high = g.bounds(0.1).max.z();
    let e = edges(&g, high, |_, _| true);
    let r = made(&g, &curves("edge", &e));
    let c = [
        [0.0, 0.0, 0.0],
        [0.0, 60.0, 0.0],
        [0.0, 60.0, 10.0],
        [0.0, 0.0, 10.0],
    ];
    let ring: Vec<[f64; 2]> = (c.iter())
        .map(|c| a.apply_point(Point3::new(c[0], c[1], c[2])))
        .map(|p| [p.x(), p.y()])
        .collect();
    assert!(!cut_inside(&r, &ring, high));
}

/// Closed squares about one point as one drawing, `size` wide.
fn squares(sizes: &[f64]) -> SetupGeometry {
    let mut all: Option<SetupGeometry> = None;
    for s in sizes {
        let s = 0.5 * s;
        let p = [
            [-s, -s, 0.0],
            [s, -s, 0.0],
            [s, s, 0.0],
            [-s, s, 0.0],
            [-s, -s, 0.0],
        ];
        let g = wire(&p);
        match &mut all {
            None => all = Some(g),
            Some(a) => {
                let (BodyGeom::Wire(a), BodyGeom::Wire(w)) =
                    (&mut a.bodies[0].geom, &g.bodies[0].geom)
                else {
                    panic!("no drawing");
                };
                a.curves.extend(w.curves.iter().cloned());
            }
        }
    }
    all.unwrap()
}

#[test]
fn without_a_part_the_curves_count() {
    let s = Stock::new([-50.0, -50.0, -10.0], [50.0, 50.0, 0.0]);
    for sizes in [[60.0, 40.0, 20.0], [20.0, 60.0, 40.0], [40.0, 20.0, 60.0]] {
        let g = squares(&sizes);
        let r = run(
            &g,
            &chamfer("drive_curves = [{ body = \"b-w\" }]\n", None),
            s,
        );
        for (size, want) in [(60.0, false), (40.0, true), (20.0, false)] {
            let h = 0.5 * size;
            let ring = round(&Profile::rect(-h, -h, h, h), 0.1);
            assert_eq!(cut_inside(&r, &ring, 0.0), want, "{size} of {sizes:?}");
        }
        // Without a side all of them had the tool outside before: that is
        // said, until the side is set.
        let other = "cam.chamfer_2d.side.inside";
        let said: Vec<_> = (r.diagnostics.iter()).filter(|d| d.code == other).collect();
        assert_eq!(said.len(), 1);
        assert!(said[0].message.contains(" of 3 at "), "{}", said[0].message);
        let auto = run(
            &g,
            &chamfer("drive_curves = [{ body = \"b-w\" }]\n", Some("auto")),
            s,
        );
        assert_eq!(path(&auto), path(&r));
        assert!(!codes(&auto).contains(&other.to_string()));
    }
    // Two curves that are nearly the same do not say what is inside.
    let g = squares(&[40.0, 40.05]);
    let t = chamfer("drive_curves = [{ body = \"b-w\" }]\n", None);
    assert_eq!(run_err(&g, &t, s), ["cam.geometry.chains_near"]);
    // An open curve has no side to count.
    let g = wire(&[[0.0, 0.0, 0.0], [30.0, 0.0, 0.0]]);
    let t = |side| chamfer("drive_curves = [{ body = \"b-w\" }]\n", side);
    assert_eq!(
        run_err(&g, &t(Some("auto")), s),
        ["param.chamfer_2d.side.closure"]
    );
    let (a, b) = (run(&g, &t(None), s), run(&g, &t(Some("right")), s));
    assert_eq!(path(&a), path(&b));
}

/// The edges at the top of each wall of random plates with pockets, islands,
/// bosses and thin webs in each other: `auto` is the side that follows from
/// how each was made, alone and all together, or an error where the tool has no
/// room on that side.
#[test]
fn random_plates_with_shapes_in_shapes() {
    let (mut sides, mut tip, mut cut, mut feet) = ([0usize; 2], 0, 0, 0);
    // The deepest cut into the part without a message, and the least deep one
    // with the error.
    let (mut silent, mut told) = (f64::NEG_INFINITY, f64::INFINITY);
    // Without optimisation the measure takes long.
    let all = !cfg!(debug_assertions);
    let seeds = if all { 200 } else { 30 };
    for seed in 0..seeds {
        let mut rng = Rng::new(seed);
        let k: Known = parts::plate(&mut rng, 5.0);
        let measured = all || seed < 4;
        let part = if measured { on_walls(&k) } else { Vec::new() };
        let mut good = Vec::new();
        for (i, w) in k.walls.iter().enumerate() {
            let at = format!("seed {seed}, wall {i}");
            let want = if w.pocket { "inside" } else { "outside" };
            let pick = faces(&w.faces);
            let auto = result(&k.geometry, &pick, None);
            let set = result(&k.geometry, &pick, Some(want));
            match (auto, set) {
                (Ok(a), Ok(b)) => {
                    assert_eq!(path(&a), path(&b), "{at}");
                    if !path(&a).is_empty() {
                        sides[usize::from(w.pocket)] += 1;
                        let ring = round(&w.profile, 0.1);
                        if measured {
                            let deep = cut_beside(&part, &ring, w.high, w.pocket);
                            assert!(deep < 0.08, "{at}: {deep} deep and not a word");
                            silent = silent.max(deep);
                        }
                        good.push((i, cuts(&a).iter().map(|s| s.length()).sum::<f64>()));
                    }
                }
                (Err(a), b) => match a[0].code.as_str() {
                    "cam.chamfer_2d.tip_gouge" => {
                        assert_eq!(b.err().unwrap()[0].code, a[0].code, "{at}");
                        tip += 1;
                    }
                    "cam.chamfer_2d.part_cut" => {
                        let b = b.unwrap();
                        assert!(codes(&b).contains(&a[0].code), "{at}: {:?}", codes(&b));
                        let ring = round(&w.profile, 0.1);
                        if measured {
                            let deep = cut_beside(&part, &ring, w.high, w.pocket);
                            assert!(deep > 0.0, "{at}: {deep}, and it is refused");
                            told = told.min(deep);
                        }
                        cut += 1;
                    }
                    _ => panic!("{at}: {a:?}"),
                },
                (Ok(_), Err(b)) => panic!("{at}: {b:?}"),
            }
        }
        // A floor has the part on both sides of its outline, and there is
        // nothing under the edge of the underside.
        for (f, z) in &k.flats {
            if !k.walls.iter().any(|w| (w.high - z).abs() < 1e-9) {
                let e = result(&k.geometry, &curves("face", std::slice::from_ref(f)), None);
                let code = &e.err().unwrap()[0].code;
                assert_eq!(code, "cam.chamfer_2d.side.unclear", "seed {seed}");
                feet += 1;
            }
        }
        // All of them in one toolpath, in any order.
        for i in (1..good.len()).rev() {
            good.swap(i, rng.pick(i + 1));
        }
        if !good.is_empty() {
            let all: Vec<String> = (good.iter())
                .flat_map(|g| k.walls[g.0].faces.clone())
                .collect();
            let r = made(&k.geometry, &faces(&all));
            let (one, sum) = (
                cuts(&r).iter().map(|s| s.length()).sum::<f64>(),
                good.iter().map(|g| g.1).sum::<f64>(),
            );
            assert!((one - sum).abs() < 1e-6 * sum, "seed {seed}: {one} {sum}");
        }
    }
    println!(
        "outside {}, inside {}, tip {tip}, part cut {cut}, feet {feet}; into the part up to \
         {silent:.3} mm without a message, from {told:.3} mm with one",
        sides[0], sides[1]
    );
    assert!(
        sides.iter().all(|n| *n > seeds as usize) && feet > seeds,
        "{sides:?} {feet}"
    );
}

/// Plates with many shapes, half raised and half openings, each with room
/// round it: one toolpath chamfers all of them and the outline, and the tool
/// never goes into the part as it should be afterwards.
#[test]
fn random_plates_of_many_shapes_are_all_chamfered() {
    let (mut raised, mut openings, mut deepest) = (0, 0, f64::NEG_INFINITY);
    let seeds = if cfg!(debug_assertions) { 10 } else { 25 };
    for seed in 0..seeds {
        let mut rng = Rng::new(1000 + seed);
        let p = Plate::random(&mut rng, 5, 4);
        let (g, cut) = (p.sharp(), p.chamfered(1.0));
        let all: Vec<String> = (0..p.shapes.len())
            .map(Some)
            .chain([None])
            .flat_map(|i| p.walls(i))
            .collect();
        let r = made(&g, &faces(&all));
        assert!(only_leads(&r), "seed {seed}: {:?}", r.diagnostics);
        for s in &p.shapes {
            let ring = round(&s.outline(0.0), 0.1);
            assert_eq!(
                cut_inside(&r, &ring, s.edge()),
                !s.raised(),
                "seed {seed}: {s:?}"
            );
            if s.raised() {
                raised += 1;
            } else {
                openings += 1;
            }
        }
        let [x, y] = p.size;
        assert!(!cut_inside(
            &r,
            &round(&Profile::rect(0.0, 0.0, x, y), 0.1),
            TOP
        ));
        // Points on the part as it should be, by its sections from below the
        // chamfers up to its tops.
        let s = fluut_cam::section::Sectioner::new(&cut, 1e-3).unwrap();
        let mut points = Vec::new();
        for k in 0..60 {
            let z = TOP - 1.6 + 0.08 * f64::from(k) + 0.0013;
            for g in s.section(z).unwrap().region.segs() {
                let n = (g.length() / 0.1).ceil() as usize;
                points.extend(
                    (0..n)
                        .map(|i| g.point_at(i as f64 / n as f64))
                        .map(|q| [q.x(), q.y(), z]),
                );
            }
        }
        let v = Cutter::of(&tool("v90"));
        let found = follow(&r, &v, &v, &support::audit::Cloud::new(&points), -1.0, None);
        deepest = found.part.iter().map(|w| w.deep).fold(deepest, f64::max);
    }
    println!("raised {raised}, openings {openings}, deepest {deepest:.5}");
    assert_eq!((raised, openings), (10 * seeds, 10 * seeds));
    assert!(deepest < 0.012, "{deepest}");
    assert!(deepest > -0.05, "the check saw nothing: {deepest}");
}
