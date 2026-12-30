// SPDX-License-Identifier: MIT OR Apache-2.0

//! Plane sections of solids (spec 04 §4.4) on the test parts.

mod support;

use fluut_cam::cutter::synth::{Builder, line, sculpted};
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_cam::region::Inside;
use fluut_cam::section::Sectioner;
use fluut_cam::{Cancelled, Monitor};
use fluut_geom::{Curve3, Frame, Interval, Point2, Point3, Surface, Vec3};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use support::cam::load;
use support::parts::Rng;
use support::step;

fn area_at(text: &str, z: f64) -> f64 {
    let g = load(text);
    let s = Sectioner::new(&g, 0.01).unwrap();
    s.section(z).unwrap().region.area()
}

#[test]
fn block_with_pocket_and_island() {
    let text = step::pocket_block([0.0; 3]);
    // Below the floor: the whole block; above: the walls and the island.
    assert!((area_at(&text, 5.0) - 4800.0).abs() < 1e-6);
    assert!((area_at(&text, 16.0) - 2500.0).abs() < 1e-6);
    let g = load(&text);
    let s = Sectioner::new(&g, 0.01).unwrap();
    let r = s.section(16.0).unwrap().region;
    assert_eq!(r.contains(Point2::new(40.0, 30.0)), Inside::In);
    assert_eq!(r.contains(Point2::new(20.0, 30.0)), Inside::Out);
    assert_eq!(r.contains(Point2::new(5.0, 30.0)), Inside::In);
    // Above the part: nothing.
    assert!(s.section(25.0).unwrap().region.is_empty());
}

#[test]
fn rounded_boss_and_holes() {
    // 40 × 30 with 5 mm corners.
    let want = 1200.0 - (4.0 - std::f64::consts::PI) * 25.0;
    assert!((area_at(&step::boss([0.0; 3]), 5.0) - want).abs() < 1e-6);
    // 80 × 50 block, two Ø5 through holes, a Ø10 counterbore and a Ø22
    // blind hole at Z 13.
    let r = |d: f64| std::f64::consts::PI * d * d / 4.0;
    let want = 4000.0 - 2.0 * r(5.0) - r(10.0) - r(22.0);
    let got = area_at(&step::holes([0.0; 3]), 13.0);
    assert!((got - want).abs() < 1e-3, "{got} {want}");
}

#[test]
fn curved_top() {
    // The ridge: a 60 × 40 block whose top is a convex cylinder along X.
    // At Z 12 the cylinder of radius 40 is cut where |y − 20| ≤ w.
    let zc = step::ridge_axis_z();
    let w = (40.0f64 * 40.0 - (12.0 - zc) * (12.0 - zc)).sqrt();
    let got = area_at(&step::ridge([0.0; 3]), 12.0);
    assert!((got - 60.0 * 2.0 * w).abs() < 1e-6, "{got} {}", 120.0 * w);
}

#[test]
fn sections_move_with_the_part() {
    let a = area_at(&step::pocket_block([0.0; 3]), 16.0);
    let b = area_at(&step::pocket_block([0.123, -4.5, 0.0]), 16.0);
    assert!((a - b).abs() < 1e-6);
}

#[test]
fn shaft_sections() {
    let text = step::shaft([0.0; 3]);
    let pi = std::f64::consts::PI;
    assert!((area_at(&text, 10.0) - pi * 225.0).abs() < 1e-6);
    assert!((area_at(&text, 40.0) - 400.0).abs() < 1e-6);
    assert!((area_at(&text, 70.0) - pi * 64.0).abs() < 1e-6);
}

/// The cone shaft turned so that its axis is X (model Z → X, model X → −Z),
/// as an indexed Setup turns a rotary part.
fn cone_shaft_on_x() -> fluut_cam::geometry::SetupGeometry {
    let g = load(&step::cone_shaft([0.0; 3]));
    let m = glam::DMat3::from_cols(
        glam::DVec3::new(0.0, 0.0, -1.0),
        glam::DVec3::new(0.0, 1.0, 0.0),
        glam::DVec3::new(1.0, 0.0, 0.0),
    );
    fluut_cam::geometry::SetupGeometry::transformed(
        &g.bodies,
        &fluut_geom::Affine::from_mat3_translation(m, fluut_geom::Vec3::new(0.0, 0.0, 0.0)),
    )
    .unwrap()
}

#[test]
fn turned_cone_just_inside_its_rim_closes() {
    // Planes parallel to the axis just inside the Ø18 rim cut the frustum in
    // a short hyperbola arc over its vertex, where the two half-cones meet
    // (#43). The section is the cap, the two cylinder lines and that arc.
    let g = cone_shaft_on_x();
    let s = Sectioner::new(&g, 0.01).unwrap();
    for z in [8.9, 8.95, 8.98, 8.99, 8.995] {
        let sec = s.section(z).unwrap_or_else(|e| panic!("Z {z}: {e}"));
        // Width 2w over the 10 mm cylinder, and a little more over the cone.
        let w = (81.0f64 - z * z).sqrt();
        let a = sec.region.area();
        assert!(
            a > 20.0 * w && a < 20.0 * w + 2.0 * w * (9.0 - z),
            "Z {z}: {a}"
        );
    }
}

#[test]
fn turned_cone_closes_at_coarse_tolerances() {
    // The frustum's sections are marched curves that stand off the cone by
    // up to half the machining tolerance between their nodes. Such a piece
    // still lies on the face (#43).
    let g = cone_shaft_on_x();
    for tol in [0.05, 0.1, 0.2] {
        let s = Sectioner::new(&g, tol).unwrap();
        for z in [7.0, 7.5, 8.0, 8.5, 8.9] {
            let sec = s
                .section(z)
                .unwrap_or_else(|e| panic!("tolerance {tol}, Z {z}: {e}"));
            let w = (81.0f64 - z * z).sqrt();
            let a = sec.region.area();
            assert!(
                a > 20.0 * w - tol && a < 20.0 * w + 2.0 * w * (9.0 - z),
                "tolerance {tol}, Z {z}: {a}"
            );
        }
    }
}

#[test]
fn edges_off_their_faces_by_more_than_the_model_tolerance() {
    // The model tolerance is 1e-6; the skewed edge leaves the X 10 face by
    // up to 4e-4 (2e-4 at Z 5), within the 1e-3 the pieces are joined by.
    // Its crossing still ends the X 10 face's section line (#43).
    let g = load(&step::skewed_block(4e-4));
    let s = Sectioner::new(&g, 0.01).unwrap();
    for z in [1.0, 5.0, 9.0] {
        let a = s
            .section(z)
            .unwrap_or_else(|e| panic!("Z {z}: {e}"))
            .region
            .area();
        assert!((a - 100.0).abs() < 1e-2, "Z {z}: {a}");
    }
}

#[test]
fn short_chords_of_curved_trims_at_coarse_tolerances() {
    // The cone shaft on X, turned about X so that no point of the trim
    // polygons lies at the bottom of its round ends. Just above the bottom
    // the Z 0 end is cut in a chord about 1 mm long, whose middle
    // lies inside the end's circle by less than a coarse machining
    // tolerance (#43). It still bounds the section.
    let g = load(&step::cone_shaft([0.0; 3]));
    let m = glam::DMat3::from_cols(
        glam::DVec3::new(0.0, 0.6, -0.8),
        glam::DVec3::new(0.0, 0.8, 0.6),
        glam::DVec3::new(1.0, 0.0, 0.0),
    );
    let g = fluut_cam::geometry::SetupGeometry::transformed(
        &g.bodies,
        &fluut_geom::Affine::from_mat3_translation(m, fluut_geom::Vec3::new(0.0, 0.0, 0.0)),
    )
    .unwrap();
    for tol in [0.01, 0.1, 0.2] {
        let s = Sectioner::new(&g, tol).unwrap();
        for d in [0.01, 0.02, 0.04] {
            let z = -9.0 + d;
            let sec = s
                .section(z)
                .unwrap_or_else(|e| panic!("tolerance {tol}, Z {z}: {e}"));
            let w = (81.0f64 - z * z).sqrt();
            let a = sec.region.area();
            assert!(
                (a - 20.0 * w).abs() < 0.1 * w,
                "tolerance {tol}, Z {z}: {a}"
            );
        }
    }
}

/// Cancels after `after` checks, and counts them.
struct Count {
    after: u64,
    checks: AtomicU64,
}

impl Count {
    fn new(after: u64) -> Count {
        Count {
            after,
            checks: 0.into(),
        }
    }
}

impl Monitor for Count {
    fn cancelled(&self) -> bool {
        self.checks.fetch_add(1, Relaxed) >= self.after
    }
}

/// Preparing the faces and one section of many faces look for a cancel at
/// every face, and stop at the first check that finds one (#42).
#[test]
fn a_cancel_stops_inside_one_section() {
    let g = SetupGeometry {
        bodies: vec![SetupBody {
            id: "b-s".into(),
            geom: BodyGeom::Brep(sculpted(5, 6.0, 4)),
        }],
    };
    let faces = 25;
    let cancelled = |r: std::thread::Result<()>| r.unwrap_err().is::<Cancelled>();
    // While the faces are prepared.
    let m = Count::new(faces / 2);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = Sectioner::watched(&g, 0.01, Some(&m));
    }));
    assert!(cancelled(r));
    assert_eq!(m.checks.load(Relaxed), faces / 2 + 1);
    // Inside one section.
    let m = Count::new(u64::MAX);
    let s = Sectioner::watched(&g, 0.01, Some(&m)).unwrap();
    let before = m.checks.load(Relaxed);
    let _ = s.section(3.0);
    let checks = m.checks.load(Relaxed) - before;
    assert!(checks >= faces, "{checks} checks");
    let m = Count::new(before + checks / 2);
    let s = Sectioner::watched(&g, 0.01, Some(&m)).unwrap();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = s.section(3.0);
    }));
    assert!(cancelled(r));
    assert_eq!(m.checks.load(Relaxed), before + checks / 2 + 1);
}

/// A monitor changes nothing in a section.
#[test]
fn a_watched_section_is_the_same() {
    let g = load(&step::pocket_block([0.0; 3]));
    let m = Count::new(u64::MAX);
    let plain = Sectioner::new(&g, 0.01).unwrap();
    let watched = Sectioner::watched(&g, 0.01, Some(&m)).unwrap();
    for z in [5.0, 16.0] {
        let (a, b) = (plain.section(z).unwrap(), watched.section(z).unwrap());
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }
}

/// A slot with 4.7 mm lines between its corner arcs, and a sliver of a face
/// that belongs to nothing, in one body that states a tolerance of `tol` mm. Pieces were joined over 1000 times that and shorter ones passed over,
/// so that the slot's corner arcs ran 4.7 mm into the part (#243).
fn slot_that_states(tol: f64) -> SetupGeometry {
    let mut w = step::Writer::new([0.0; 3]);
    let outer = step::Profile::rect(0.0, 0.0, 60.0, 100.0);
    let slot = step::Profile::rounded_rect(20.0, 10.0, 37.4, 89.3, 6.35);
    // A sliver 2e-5 mm wide on the outside: a face with a piece shorter than
    // any gap that is joined across, which is left over.
    w.walls(&outer, 0.0, 20.0, true);
    w.walls(&slot, 5.0, 20.0, false);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&slot, &[], 5.0, true);
    w.cap(&outer, std::slice::from_ref(&slot), 20.0, true);
    let sliver = [
        ([30.0, 0.0, 8.0], [30.0 + 2e-5, 0.0, 8.0], step::Kind::Line),
        (
            [30.0 + 2e-5, 0.0, 8.0],
            [30.0 + 2e-5, 0.0, 12.0],
            step::Kind::Line,
        ),
        (
            [30.0 + 2e-5, 0.0, 12.0],
            [30.0, 0.0, 12.0],
            step::Kind::Line,
        ),
        ([30.0, 0.0, 12.0], [30.0, 0.0, 8.0], step::Kind::Line),
    ];
    w.plane_face(&sliver, [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
    let mut g = load(&w.finish("slot"));
    for b in &mut g.bodies {
        if let BodyGeom::Brep(b) = &mut b.geom {
            b.tol_model = tol;
        }
    }
    g
}

#[test]
fn short_sides_are_kept_whatever_tolerance_the_file_states() {
    let corners = (4.0 - std::f64::consts::PI) * 6.35 * 6.35;
    let want = 6000.0 - (17.4 * 79.3 - corners);
    for tol in [1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2, 1e-1] {
        let g = slot_that_states(tol);
        let s = Sectioner::new(&g, 0.01).unwrap();
        for z in [7.0, 10.0, 15.0] {
            let r = s
                .section(z)
                .unwrap_or_else(|e| panic!("states {tol}, Z {z}: {e}"))
                .region;
            assert!(
                (r.area() - want).abs() < 1e-2,
                "states {tol}, Z {z}: {} instead of {want}, {:?}",
                r.area(),
                r.loops
            );
        }
    }
}

/// A ring as a wall of plane faces from Z 0 to 10, whose edges stand off the
/// faces: every corner of the upper end is moved by up to `off`, and each face
/// is the plane through three of its four corners. Gives, for a height, the
/// two ends of each face's section, from the corners alone.
struct Rough {
    low: Vec<[f64; 2]>,
    high: Vec<[f64; 2]>,
}

impl Rough {
    fn new(rng: &mut Rng, ring: Vec<[f64; 2]>, off: f64) -> Rough {
        let high = ring
            .iter()
            .map(|p| [p[0] + rng.at(-off, off), p[1] + rng.at(-off, off)])
            .collect();
        Rough { low: ring, high }
    }

    fn add(&self, w: &mut step::Writer, outward: bool) {
        let n = self.low.len();
        let at = |i: usize, z: f64| {
            let p = if z == 0.0 {
                self.low[i % n]
            } else {
                self.high[i % n]
            };
            [p[0], p[1], z]
        };
        for i in 0..n {
            let (a, b, c, d) = (at(i, 0.0), at(i + 1, 0.0), at(i + 1, 10.0), at(i, 10.0));
            let (u, v) = (
                glam::DVec3::from(b) - glam::DVec3::from(a),
                glam::DVec3::from(c) - glam::DVec3::from(b),
            );
            let nrm = u.cross(v).normalize() * if outward { 1.0 } else { -1.0 };
            let l = step::Kind::Line;
            w.plane_face(
                &[(a, b, l), (b, c, l), (c, d, l), (d, a, l)],
                nrm.into(),
                u.normalize().into(),
            );
        }
    }

    fn sides(&self, z: f64) -> Vec<[Point2; 2]> {
        let t = z / 10.0;
        let at = |i: usize| {
            let (a, b) = (self.low[i % self.low.len()], self.high[i % self.low.len()]);
            Point2::new(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
        };
        (0..self.low.len()).map(|i| [at(i), at(i + 1)]).collect()
    }
}

/// A round wall in one face goes round once: its section ran on past the seam
/// by a hundredth of a turn (#243).
#[test]
fn a_face_all_the_way_round_does_not_overlap_itself() {
    let r = 4.5;
    let at = |z: f64| Point3::new(r, 0.0, z);
    let turn = Interval {
        lo: 0.0,
        hi: std::f64::consts::TAU,
    };
    let frame = |z: f64| {
        let (up, x) = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0));
        Frame::new(Point3::new(0.0, 0.0, z), up, x).unwrap()
    };
    let mut b = Builder::new("round");
    let ring = |b: &mut Builder, z: f64| {
        b.edge(
            Some(Curve3::Circle {
                frame: frame(z),
                radius: r,
            }),
            turn,
            at(z),
        )
    };
    let (low, high) = (ring(&mut b, 0.0), ring(&mut b, 10.0));
    let (seam, range) = line(at(0.0), at(10.0)).unwrap();
    let seam = b.edge(Some(seam), range, at(0.0));
    b.face(
        Surface::Cylinder {
            frame: frame(0.0),
            r,
        },
        true,
        &[vec![
            (low, true),
            (seam, true),
            (high, false),
            (seam, false),
        ]],
    );
    let mut body = b.build();
    for states in [1e-7, 1e-4, 1e-2] {
        body.tol_model = states;
        let g = SetupGeometry {
            bodies: vec![SetupBody {
                id: "b-r".into(),
                geom: BodyGeom::Brep(body.clone()),
            }],
        };
        let a = Sectioner::new(&g, 0.01).unwrap().section(5.0).unwrap();
        let want = std::f64::consts::PI * r * r;
        let got = a.region.area();
        assert!(
            (got - want).abs() < 1e-6,
            "states {states}: {got} instead of {want}"
        );
    }
}

/// A rectangle, counter-clockwise, with some of its corners cut off by one or
/// two short sides, from 0.02 mm to 6 mm long.
fn cut_corners(rng: &mut Rng, lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
    let corners = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ];
    let to = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
    let mut out = Vec::new();
    for (i, c) in corners.into_iter().enumerate() {
        let (before, after) = (to[(i + 3) % 4], to[i]);
        let c1 = 0.02 * libm::pow(300.0, rng.at(0.0, 1.0));
        match rng.pick(3) {
            0 => out.push(c),
            1 => {
                out.push([c[0] - before[0] * c1, c[1] - before[1] * c1]);
                out.push([c[0] + after[0] * c1, c[1] + after[1] * c1]);
            }
            _ => {
                out.push([c[0] - before[0] * c1, c[1] - before[1] * c1]);
                out.push([
                    c[0] + 0.3 * c1 * (after[0] - before[0]),
                    c[1] + 0.3 * c1 * (after[1] - before[1]),
                ]);
                out.push([c[0] + after[0] * c1, c[1] + after[1] * c1]);
            }
        }
    }
    out
}

/// Bodies with short sides, thin walls and edges that stand off their faces,
/// which state any tolerance: the outline has all the sides of the body at
/// that height, and nothing else (#243). `SECTION_CASES` and `SECTION_SEED`
/// for a longer search.
#[test]
fn the_outline_has_every_side_of_the_body() {
    let env = |k: &str, d: u64| std::env::var(k).map_or(d, |v| v.parse().unwrap());
    let (cases, seed) = (env("SECTION_CASES", 300), env("SECTION_SEED", 1));
    for case in 0..cases {
        let mut rng = Rng::new(seed * 1_000_000 + case);
        let states = libm::pow(10.0, rng.at(-7.0, -1.0));
        let off = if rng.chance(0.3) {
            0.0
        } else {
            libm::pow(10.0, rng.at(-6.0, -2.3))
        };
        let mut rings = vec![Rough::new(
            &mut rng,
            vec![[0.0, 0.0], [90.0, 0.0], [90.0, 60.0], [0.0, 60.0]],
            off,
        )];
        // Openings side by side, with thin walls between them.
        let mut x = 5.0;
        while x < 60.0 {
            let w = rng.at(13.0, 24.0);
            let y = rng.at(4.0, 20.0);
            let hi = [x + w, y + rng.at(13.0, 35.0)];
            let mut ring = cut_corners(&mut rng, [x, y], hi);
            ring.reverse();
            rings.push(Rough::new(&mut rng, ring, off));
            x += w + 0.03 * libm::pow(100.0, rng.at(0.0, 1.0));
        }
        let mut w = step::Writer::new([0.0; 3]);
        for r in &rings {
            r.add(&mut w, true);
        }
        let mut g = load(&w.finish("rough"));
        for b in &mut g.bodies {
            if let BodyGeom::Brep(b) = &mut b.geom {
                b.tol_model = states;
            }
        }
        let s = Sectioner::new(&g, 0.01).unwrap();
        for z in [rng.at(0.5, 3.0), rng.at(3.0, 9.5)] {
            let what = format!("case {case}, Z {z}, states {states:.1e}, off {off:.1e}");
            let r = s
                .section(z)
                .unwrap_or_else(|e| panic!("{what}: {e}"))
                .region;
            assert_eq!(r.loops.len(), rings.len(), "{what}");
            let sides: Vec<[Point2; 2]> = rings.iter().flat_map(|r| r.sides(z)).collect();
            let near = 2.0 * off + 1e-6;
            let mut length = 0.0;
            for [a, b] in &sides {
                length += a.distance(*b);
                for k in 0..=8 {
                    let t = f64::from(k) / 8.0;
                    let p = Point2::new(a.x() + (b.x() - a.x()) * t, a.y() + (b.y() - a.y()) * t);
                    let d = r.boundary_distance(p);
                    assert!(
                        d <= near,
                        "{what}: the side at {p:?} is {d} off the outline"
                    );
                }
            }
            let n = sides.len() as f64;
            assert!(
                (r.perimeter() - length).abs() <= 4.0 * n * near,
                "{what}: {} for {length}",
                r.perimeter()
            );
            assert_eq!(r.contains(Point2::new(1.0, 1.0)), Inside::In, "{what}");
        }
    }
}
