// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn plate() -> Region2 {
    Region2::rect(0.0, 0.0, 100.0, 60.0).with_hole(&Region2::circle(50.0, 30.0, 10.0))
}

#[test]
fn areas() {
    assert!(close(Region2::rect(0.0, 0.0, 4.0, 3.0).area(), 12.0, 1e-12));
    assert!(close(
        Region2::circle(1.0, 2.0, 3.0).area(),
        9.0 * PI,
        1e-12
    ));
    assert!(close(plate().area(), 6000.0 - 100.0 * PI, 1e-9));
    // A clockwise polygon is turned counter-clockwise.
    let cw = Region2::polygon(&[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]);
    assert!(close(cw.area(), 1.0, 1e-12));
}

#[test]
fn hole_is_clockwise() {
    let p = plate();
    assert!(p.loops[0].is_ccw());
    assert!(!p.loops[1].is_ccw());
}

#[test]
fn reversed_twice_is_identity() {
    let l = &plate().loops[0];
    assert_eq!(&l.reversed().reversed(), l);
    let c = &Region2::circle(0.0, 0.0, 2.0).loops[0];
    assert!(close(c.reversed().area(), -4.0 * PI, 1e-12));
}

#[test]
fn contains_in_on_out() {
    let p = plate();
    assert_eq!(p.contains(Point2::new(10.0, 10.0)), Inside::In);
    assert_eq!(p.contains(Point2::new(50.0, 30.0)), Inside::Out); // in the hole
    assert_eq!(p.contains(Point2::new(60.0, 30.0)), Inside::On); // on the hole
    assert_eq!(p.contains(Point2::new(0.0, 30.0)), Inside::On);
    assert_eq!(p.contains(Point2::new(-1.0, 30.0)), Inside::Out);
    assert_eq!(p.contains(Point2::new(50.0, 41.0)), Inside::In);
}

#[test]
fn support_of_circle_is_exact() {
    let c = Region2::circle(1.0, 2.0, 3.0);
    let (s, co) = libm::sincos(PI / 6.0);
    let dir = Vec2::new(co, s);
    let (lo, hi) = c.support(dir);
    let centre = 1.0 * co + 2.0 * s;
    assert!(close(lo, centre - 3.0, 1e-12), "{lo}");
    assert!(close(hi, centre + 3.0, 1e-12), "{hi}");
}

#[test]
fn bbox_of_plate_ignores_hole() {
    let (lo, hi) = plate().bbox();
    assert_eq!((lo.x(), lo.y(), hi.x(), hi.y()), (0.0, 0.0, 100.0, 60.0));
}

#[test]
fn arc_geometry() {
    // Quarter arc counter-clockwise from (1, 0) to (0, 1) about the origin.
    let s = Seg2 {
        a: Point2::new(1.0, 0.0),
        b: Point2::new(0.0, 1.0),
        bulge: libm::tan(PI / 8.0),
    };
    let g = s.arc().unwrap();
    assert!(g.centre.distance(Point2::new(0.0, 0.0)) < 1e-12);
    assert!(close(g.radius, 1.0, 1e-12));
    assert!(close(g.sweep, PI / 2.0, 1e-12));
    assert!(close(s.length(), PI / 2.0, 1e-12));
    let m = s.point_at(0.5);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    assert!(m.distance(Point2::new(h, h)) < 1e-12);
}

#[test]
fn pline_round_trip() {
    let p = plate();
    for l in &p.loops {
        assert_eq!(&Loop2::from_pline(&l.to_pline()), l);
    }
}

#[test]
fn perimeter() {
    assert!(close(plate().perimeter(), 320.0 + 20.0 * PI, 1e-9));
}

fn ccw_outer_cw_holes(r: &Region2) {
    // Holes are the loops contained in another loop; every other loop is an
    // outer loop. Here it is enough that the signs add up.
    let outers = r.loops.iter().filter(|l| l.is_ccw()).count();
    assert!(outers >= 1 || r.is_empty());
}

#[test]
fn offset_rectangle_out_and_in() {
    let r = Region2::rect(0.0, 0.0, 10.0, 6.0);
    let g = r.offset(1.0);
    // Rectangle grown by 1 with round corners: 60 + 2·(10+6)·1 + π.
    assert!(close(g.area(), 60.0 + 32.0 + PI, 1e-9), "{}", g.area());
    assert_eq!(g.loops.len(), 1);
    assert!(g.loops[0].is_ccw());
    let s = r.offset(-1.0);
    assert!(close(s.area(), 8.0 * 4.0, 1e-9), "{}", s.area());
    assert!(s.offset(-2.0).is_empty());
}

#[test]
fn offset_circle() {
    let c = Region2::circle(0.0, 0.0, 5.0);
    assert!(close(c.offset(2.0).area(), 49.0 * PI, 1e-9));
    assert!(close(c.offset(-2.0).area(), 9.0 * PI, 1e-9));
    assert!(c.offset(-5.5).is_empty());
}

#[test]
fn offset_plate_hole_grows() {
    let p = plate();
    let s = p.offset(-5.0);
    // Outer 90×50, hole radius 15.
    assert!(close(s.area(), 4500.0 - 225.0 * PI, 1e-6), "{}", s.area());
    assert_eq!(s.loops.len(), 2);
    ccw_outer_cw_holes(&s);
    // At −10 the hole (radius 20) meets the outer boundary (y = 10 and 50);
    // past that the region splits into a left and a right piece.
    let split = p.offset(-16.0);
    assert_eq!(split.loops.len(), 2, "{:?}", split.loops.len());
    assert!(split.loops.iter().all(Loop2::is_ccw));
    for l in &split.loops {
        assert!(close(l.area(), split.area() / 2.0, 1e-6));
    }
}

#[test]
fn offset_to_exactly_half_the_width() {
    // A 50 × 30 slot with corner radius 5 offset inward by 15 collapses to
    // its centre line. The offset used to hit a debug assertion in
    // `cavalier_contours` (a zero-length segment); now it must just be
    // empty or a sliver, at every nearby distance.
    let k = core::f64::consts::SQRT_2 - 1.0;
    let slot = Region2 {
        loops: vec![Loop2 {
            verts: vec![
                Vertex::new(20.0, 15.0, 0.0),
                Vertex::new(60.0, 15.0, k),
                Vertex::new(65.0, 20.0, 0.0),
                Vertex::new(65.0, 40.0, k),
                Vertex::new(60.0, 45.0, 0.0),
                Vertex::new(20.0, 45.0, k),
                Vertex::new(15.0, 40.0, 0.0),
                Vertex::new(15.0, 20.0, k),
            ],
        }],
    };
    assert!(close(slot.area(), 1500.0 - (4.0 - PI) * 25.0, 1e-9));
    for d in [-14.999_999, -15.0, -15.000_001, -(3.0 + 2.4 * 5.0)] {
        let s = slot.offset(d);
        assert!(s.area() < 1e-3, "d={d} area={}", s.area());
    }
}

#[test]
fn offset_zero_and_empty() {
    assert_eq!(plate().offset(0.0), plate());
    assert!(Region2::empty().offset(3.0).is_empty());
}

fn check_ops(a: &Region2, b: &Region2, tol: f64) {
    let (u, i, d) = (a.union(b), a.intersect(b), a.subtract(b));
    let (aa, ab) = (a.area(), b.area());
    assert!(
        close(u.area() + i.area(), aa + ab, tol),
        "u {} i {}",
        u.area(),
        i.area()
    );
    assert!(
        close(d.area(), aa - i.area(), tol),
        "d {} i {}",
        d.area(),
        i.area()
    );
    assert!(i.area() >= -tol && d.area() >= -tol);
    for r in [&u, &i, &d] {
        assert_simple(r);
    }
}

#[test]
fn booleans_of_rectangles() {
    let a = Region2::rect(0.0, 0.0, 10.0, 10.0);
    let b = Region2::rect(5.0, 5.0, 15.0, 15.0);
    assert!(close(a.intersect(&b).area(), 25.0, 1e-9));
    assert!(close(a.union(&b).area(), 175.0, 1e-9));
    assert!(close(a.subtract(&b).area(), 75.0, 1e-9));
    assert_eq!(a.union(&b).loops.len(), 1);
    check_ops(&a, &b, 1e-6);
}

#[test]
fn booleans_disjoint_and_contained() {
    let a = Region2::rect(0.0, 0.0, 10.0, 10.0);
    let far = Region2::rect(20.0, 0.0, 30.0, 10.0);
    assert!(a.intersect(&far).is_empty());
    assert_eq!(a.union(&far).loops.len(), 2);
    let d = a.subtract(&far);
    assert_eq!(d.loops.len(), 1);
    assert!(close(d.area(), 100.0, 1e-12));
    let inner = Region2::circle(5.0, 5.0, 2.0);
    let ring = a.subtract(&inner);
    assert_eq!(ring.loops.len(), 2);
    assert!(close(ring.area(), 100.0 - 4.0 * PI, 1e-9));
    assert!(close(a.intersect(&inner).area(), 4.0 * PI, 1e-9));
    assert!(close(a.union(&inner).area(), 100.0, 1e-9));
    check_ops(&a, &inner, 1e-9);
}

#[test]
fn booleans_touching_edge() {
    let a = Region2::rect(0.0, 0.0, 10.0, 10.0);
    let b = Region2::rect(10.0, 0.0, 20.0, 10.0);
    let u = a.union(&b);
    assert!(close(u.area(), 200.0, 1e-9));
    assert_eq!(u.loops.len(), 1);
    assert!(a.intersect(&b).area().abs() < 1e-9);
    assert!(close(a.subtract(&b).area(), 100.0, 1e-9));
    // Same rectangle: coincident everywhere.
    assert!(close(a.union(&a).area(), 100.0, 1e-9));
    assert!(close(a.intersect(&a).area(), 100.0, 1e-9));
    assert!(a.subtract(&a).is_empty());
}

#[test]
fn plate_minus_disc_across_hole() {
    let p = plate();
    let disc = Region2::circle(62.0, 30.0, 6.0);
    let r = p.subtract(&disc);
    // The disc and the hole overlap in a lens; numeric check of areas.
    check_ops(&p, &disc, 1e-9);
    assert_eq!(r.loops.len(), 2);
    assert!(r.area() < p.area());
}

/// No two vertices of a loop at the same point, so a loop can neither touch
/// nor cross itself at a vertex.
fn assert_simple(r: &Region2) {
    for l in &r.loops {
        for (i, u) in l.verts.iter().enumerate() {
            for v in &l.verts[i + 1..] {
                assert!(
                    u.p.distance(v.p) > 1e-7,
                    "loop passes {:?} twice: {:?}",
                    u.p,
                    l.verts
                );
            }
        }
    }
}

/// Areas of the loops, sorted.
fn loop_areas(r: &Region2) -> Vec<f64> {
    let mut a: Vec<f64> = r.loops.iter().map(Loop2::area).collect();
    a.sort_by(f64::total_cmp);
    a
}

#[test]
fn booleans_squares_sharing_a_corner() {
    let a = Region2::rect(0.0, 0.0, 1.0, 1.0);
    let b = Region2::rect(1.0, 1.0, 2.0, 2.0);
    for u in [a.union(&b), b.union(&a)] {
        assert_simple(&u);
        assert_eq!(loop_areas(&u).len(), 2, "{u:?}");
        for x in loop_areas(&u) {
            assert!(close(x, 1.0, 1e-12), "{u:?}");
        }
    }
    assert!(a.intersect(&b).area().abs() < 1e-12);
    assert!(close(a.subtract(&b).area(), 1.0, 1e-12));
    // The big square minus the diagonal pair leaves the other diagonal pair,
    // which also touch at the centre.
    let big = Region2::rect(0.0, 0.0, 2.0, 2.0);
    let d = big.subtract(&a.union(&b));
    assert_simple(&d);
    assert_eq!(loop_areas(&d).len(), 2, "{d:?}");
    assert!(close(d.area(), 2.0, 1e-12));
    let i = big.intersect(&a.union(&b));
    assert_simple(&i);
    assert_eq!(i.loops.len(), 2);
}

#[test]
fn square_minus_tangent_disc() {
    let sq = Region2::rect(0.0, 0.0, 4.0, 4.0);
    // Touches the bottom edge at (2, 0) from inside.
    let inside = Region2::circle(2.0, 1.0, 1.0);
    let d = sq.subtract(&inside);
    assert_simple(&d);
    let areas = loop_areas(&d);
    assert_eq!(areas.len(), 2, "{d:?}");
    assert!(
        close(areas[0], -PI, 1e-9) && close(areas[1], 16.0, 1e-12),
        "{areas:?}"
    );
    assert!(close(sq.union(&inside).area(), 16.0, 1e-9));
    assert!(close(sq.intersect(&inside).area(), PI, 1e-9));
    // Touches the bottom edge at (2, 0) from outside.
    let outside = Region2::circle(2.0, -1.0, 1.0);
    for u in [sq.union(&outside), outside.union(&sq)] {
        assert_simple(&u);
        let areas = loop_areas(&u);
        assert_eq!(areas.len(), 2, "{u:?}");
        assert!(
            close(areas[0], PI, 1e-9) && close(areas[1], 16.0, 1e-12),
            "{areas:?}"
        );
    }
    let d = sq.subtract(&outside);
    assert_simple(&d);
    assert!(close(d.area(), 16.0, 1e-12));
}

#[test]
fn disc_tangent_to_hole() {
    // A disc subtracted from a ring touches the ring's hole at one point:
    // the result has one outer loop and two holes that touch there.
    let ring = Region2::rect(0.0, 0.0, 10.0, 10.0).with_hole(&Region2::circle(5.0, 5.0, 2.0));
    let disc = Region2::circle(8.0, 5.0, 1.0);
    let d = ring.subtract(&disc);
    assert_simple(&d);
    assert!(close(d.area(), 100.0 - 5.0 * PI, 1e-9));
    assert_eq!(d.loops.len(), 3, "{d:?}");
    assert_eq!(d.loops.iter().filter(|l| l.is_ccw()).count(), 1);
    check_ops(&ring, &disc, 1e-9);
}

#[test]
fn union_of_nearly_collinear_stadiums() {
    // Two consecutive steps of an optimised-load pass, swept by R = 3: their
    // straight sides are almost collinear and overlap.
    let a = Region2 {
        loops: vec![Loop2 {
            verts: vec![
                Vertex::new(85.79290117169626, 51.50368067174173, 0.0),
                Vertex::new(86.54289987192651, 51.50507697147379, 1.0),
                Vertex::new(86.53172947407005, 57.50506657331575, 0.0),
                Vertex::new(85.7817307738398, 57.503670273583694, 1.0),
            ],
        }],
    };
    let b = Region2 {
        loops: vec![Loop2 {
            verts: vec![
                Vertex::new(86.54222287068346, 51.505075787464875, 0.0),
                Vertex::new(87.29222186691594, 51.50630283688617, 1.0),
                Vertex::new(87.28240547154557, 57.50629480674596, 0.0),
                Vertex::new(86.5324064753131, 57.50506775732467, 1.0),
            ],
        }],
    };
    let u = a.union(&b);
    // Scanline integration of the two inputs gives 37.2743.
    assert!(close(u.area(), 37.2743, 1e-3), "{u:?}");
    assert_eq!(u.loops.len(), 1);
    check_ops(&a, &b, 1e-6);
    // Here a corner of `b` is 4e-4 along the edge from the crossing, close
    // enough for the piece between them to pass near `a`'s edge at its
    // middle but not at its end.
    let a = Region2 {
        loops: vec![Loop2 {
            verts: vec![
                Vertex::new(37.25114451005001, 45.379930205364545, 0.0),
                Vertex::new(36.67505541474776, 44.89969968335055, 1.0),
                Vertex::new(40.51689959085974, 40.29098692093255, 0.0),
                Vertex::new(41.09298868616199, 40.77121744294655, 1.0),
            ],
        }],
    };
    let b = Region2 {
        loops: vec![Loop2 {
            verts: vec![
                Vertex::new(36.67569122130502, 44.900229545991294, 0.0),
                Vertex::new(36.099469660342585, 44.42015797561661, 1.0),
                Vertex::new(39.940042223340036, 39.810385487917124, 0.0),
                Vertex::new(40.516263784302474, 40.29045705829181, 1.0),
            ],
        }],
    };
    // The two caps of radius 3 overlap almost fully: the lens is 9π.
    assert!(close(a.intersect(&b).area(), 9.0 * PI, 1e-3));
    check_ops(&a, &b, 1e-6);
}

mod props {
    use super::*;
    use proptest::prelude::*;

    fn shape() -> impl Strategy<Value = Region2> {
        prop_oneof![
            (0.0..20.0f64, 0.0..20.0f64, 1.0..15.0f64, 1.0..15.0f64)
                .prop_map(|(x, y, w, h)| Region2::rect(x, y, x + w, y + h)),
            (0.0..20.0f64, 0.0..20.0f64, 0.5..10.0f64)
                .prop_map(|(x, y, r)| Region2::circle(x, y, r)),
        ]
    }

    /// Unions of rectangles and discs on a coarse grid, so that edges
    /// coincide and corners and tangent points touch often.
    fn grid_shape() -> impl Strategy<Value = Region2> {
        let rect = (0..5i32, 0..5i32, 1..3i32, 1..3i32).prop_map(|(x, y, w, h)| {
            let (x, y) = (f64::from(x), f64::from(y));
            Region2::rect(x, y, x + f64::from(w), y + f64::from(h))
        });
        let disc =
            (1..5i32, 1..5i32).prop_map(|(x, y)| Region2::circle(f64::from(x), f64::from(y), 1.0));
        prop::collection::vec(prop_oneof![rect, disc], 1..4)
            .prop_map(|v| v.iter().fold(Region2::empty(), |acc, r| acc.union(r)))
    }

    proptest! {
        #[test]
        fn area_identities(a in shape(), b in shape(), c in shape()) {
            let ab = a.union(&b);
            check_ops(&ab, &c, 1e-6);
            check_ops(&a.subtract(&b), &c, 1e-6);
        }

        #[test]
        fn grid_area_identities(a in grid_shape(), b in grid_shape()) {
            check_ops(&a, &b, 1e-6);
        }
    }
}

#[test]
fn clip_line_through_plate() {
    let iv = plate().clip_line(Point2::new(-5.0, 30.0), Vec2::new(1.0, 0.0));
    assert_eq!(iv.len(), 2, "{iv:?}");
    let want = [(5.0, 45.0), (65.0, 105.0)];
    for (got, want) in iv.iter().zip(want) {
        assert!(
            close(got.0, want.0, 1e-12) && close(got.1, want.1, 1e-12),
            "{iv:?}"
        );
    }
    // Through the hole off-centre: chord ends at x = 50 ± √(100 − 36).
    let iv = plate().clip_line(Point2::new(0.0, 36.0), Vec2::new(2.0, 0.0));
    assert!(close(iv[0].1, (50.0 - 8.0) / 2.0, 1e-12), "{iv:?}");
    assert!(close(iv[1].0, (50.0 + 8.0) / 2.0, 1e-12), "{iv:?}");
}

#[test]
fn clip_line_tangent_and_edge() {
    let c = Region2::circle(0.0, 0.0, 5.0);
    assert!(
        c.clip_line(Point2::new(-10.0, 5.0), Vec2::new(1.0, 0.0))
            .is_empty()
    );
    let r = Region2::rect(0.0, 0.0, 10.0, 6.0);
    let iv = r.clip_line(Point2::new(-1.0, 0.0), Vec2::new(1.0, 0.0));
    assert_eq!(iv, vec![(1.0, 11.0)]);
    let iv = r.clip_line(Point2::new(0.0, 0.0), Vec2::new(1.0, 1.0));
    assert_eq!(iv, vec![(0.0, 6.0)]);
}

#[test]
fn steep_lines_meeting_end_to_end_do_not_overlap() {
    // Two almost collinear, almost vertical segments that only share an
    // end. `line_line_intr` divided by the 3e-5 X extent of the second one
    // (more than `eps`) and reported an overlap 0.11 mm along it.
    use cavalier_contours::core::math::{LineLineIntr, Vector2, line_line_intr};
    let a = Vector2::new(-5.25394371263927, 42.21079446367146);
    let b = Vector2::new(-5.253939252133978, 42.10113256533973);
    let c = Vector2::new(-5.253970535472758, 41.35137972498433);
    match line_line_intr(a, b, b, c, 1e-5_f64) {
        LineLineIntr::TrueIntersect { seg2_t, .. } => assert!(seg2_t.abs() < 1e-12, "{seg2_t}"),
        r => panic!("{r:?}"),
    }
}

#[test]
fn offset_of_a_sliver_triangle() {
    // A triangle 0.86 mm long and 3e-5 mm wide, from a section of the dome
    // (`optimised_load_3d_on_the_dome` in `tests/rough3d.rs`). Its raw
    // offset has the two segments of the test above, and the false overlap
    // made an offset slice start off its segment, a debug assertion in
    // `cavalier_contours`.
    let hole = Loop2 {
        verts: vec![
            Vertex::new(-2.253944715120961, 42.21091648883799, 0.0),
            Vertex::new(-2.2539402546156686, 42.10125459050626, 0.0),
            Vertex::new(-2.2539715380825056, 41.35125459115869, 0.0),
        ],
    };
    assert!(!hole.is_ccw());
    let len = (hole.verts[0].p - hole.verts[2].p).length();
    for d in [3.0, 2.999_999] {
        // Clockwise, it is a hole that a growth fills.
        let r = Region2 {
            loops: vec![hole.clone()],
        }
        .offset_raw(d);
        assert!(r.is_empty(), "{r:?}");
        // Counter-clockwise, it grows to a stadium.
        let r = Region2 {
            loops: vec![hole.reversed()],
        }
        .offset_raw(d);
        assert!(
            close(r.area(), 2.0 * d * len + PI * d * d, 1e-3),
            "{}",
            r.area()
        );
    }
}

#[test]
fn forced_failures_are_typed() {
    let square = Region2::rect(0.0, 0.0, 10.0, 10.0);
    fault::set(true);
    let offset = square.try_offset(1.0);
    let boolean = square.try_union(&Region2::rect(5.0, 5.0, 15.0, 15.0));
    let raised = std::panic::catch_unwind(|| square.offset(-1.0));
    let open = std::panic::catch_unwind(|| {
        let line = crate::path2::Path2::open(vec![Seg2 {
            a: Point2::new(0.0, 0.0),
            b: Point2::new(5.0, 0.0),
            bulge: 0.0,
        }]);
        crate::strategy::contour_2d::offset_open(&line, 1.0)
    });
    fault::set(false);
    let forced = |op| RegionFailure::new(op, "forced region failure");
    assert_eq!(offset, Err(forced(RegionOp::Offset)));
    assert_eq!(boolean, Err(forced(RegionOp::Boolean)));
    for r in [raised.map(|_| ()), open.map(|_| ())] {
        let e = r.unwrap_err();
        assert_eq!(
            e.downcast_ref::<RegionFailure>(),
            Some(&forced(RegionOp::Offset))
        );
    }
    // Off again.
    assert!(close(
        square.try_offset(1.0).unwrap().area(),
        140.0 + PI,
        1e-9
    ));
}

#[test]
fn offsets_at_near_tangent_contacts() {
    // Found by the `region` fuzz target. A circle 1.5 µm past the edge of
    // a strip, and one 1 µm short of a rectangle's edge, leave micrometre
    // bumps where the offset slices meet almost tangentially. The offset
    // of the closed loop came back open, which the shape offset took as a
    // loop (a debug assertion in `cavalier_contours`).
    let a = Region2::rect(13.75, 13.75, 13.750001, 21.250002)
        .union(&Region2::circle(15.75, 15.750003, 2.0000015));
    let r = a.try_offset(-1.46875).unwrap();
    assert!(
        close(r.area(), PI * 0.5312515f64.powi(2), 1e-5),
        "{}",
        r.area()
    );
    let b = Region2::rect(10.500001, 4.0, 26.250004, 19.750003)
        .subtract(&Region2::circle(15.75, 10.500003, 5.2500005))
        .offset(3.1875);
    // The same area as a release build without the fix.
    let r = b.try_offset(-4.0).unwrap();
    assert!(close(r.area(), 94.32710442594538, 1e-9), "{}", r.area());
}

#[test]
fn offset_of_loops_touching_at_a_vertex() {
    // Found by the `region` fuzz target. A triangle with a corner on a
    // strip's corner, grown by 3.97: the shape offset closed its result
    // with a second vertex on top of the first, and the zero-length arc
    // made a later boolean fail a debug assertion in `cavalier_contours`.
    let a = Region2::polygon(&[
        (15.500002, 2.500001),
        (15.750003, 15.750003),
        (10.500001, 10.500001),
    ])
    .union(&Region2::rect(15.750003, 0.0, 16.250003, 15.750003));
    assert_eq!(a.loops.len(), 2);
    let g = a.try_offset(3.96875).unwrap();
    for l in &g.loops {
        let n = l.verts.len();
        for i in 0..n {
            let d = (l.verts[(i + 1) % n].p - l.verts[i].p).length();
            assert!(d > 1e-6, "{l:?}");
        }
    }
    let b = Region2::rect(0.0, 12.250003, 15.750003, 27.500003);
    let u = g.try_union(&b).unwrap();
    assert!(u.area() > g.area().max(b.area()), "{}", u.area());
}

/// The ring of fuzz class 3 (docs/plan/2026-11-03-region-micro-loops.md):
/// a disc minus a disc that a third disc overlaps by 2e-6 mm, which leaves
/// a sliver bump 2e-6 mm high on the hole.
fn ring_with_a_sliver_bump() -> Region2 {
    Region2::circle(5.250001, 5.250001, 7.500001)
        .subtract(&Region2::circle(1e-6, 5.250001, 2.6250015))
        .union(&Region2::circle(5.250001, 5.250001, 2.6250005))
}

fn vertex_count(r: &Region2) -> usize {
    r.loops.iter().map(|l| l.verts.len()).sum()
}

#[test]
fn chained_offsets_of_a_ring_with_a_sliver_bump() {
    // Found by the `region` fuzz target (class 3). The fifth offset failed
    // a debug assertion in `parametric_from_point` (from
    // `line_circle_intr`); release builds gave a region larger than before
    // the shrink.
    let mut r = ring_with_a_sliver_bump();
    for d in [-1.34375, -1.34375, 3.5625, -1.375] {
        r = r.try_offset(d).unwrap();
    }
    let before = r.area();
    let r = r.try_offset(-1.34375).unwrap();
    assert!(r.area() < before, "{} after {before}", r.area());
    assert!(r.area() > 0.0);
}

#[test]
fn vertex_counts_stay_bounded_under_chained_offsets() {
    // The same ring, offset in and out again and again. Without the clean-up
    // the loops multiplied: 27 vertices became 110, 1 168 and then
    // 20 million in three more offsets, with the area out of all bounds.
    let mut r = ring_with_a_sliver_bump();
    let start = r.area();
    for _ in 0..6 {
        for d in [-1.34375, -1.34375, 3.5625, -1.375] {
            let before = r.area();
            r = r.try_offset(d).unwrap();
            // A growth holds the region, a shrink lies inside it.
            assert!((r.area() - before) * d >= 0.0, "{before} to {}", r.area());
            assert!(r.loops.len() <= 1, "{} loops", r.loops.len());
            assert!(vertex_count(&r) <= 20, "{} vertices", vertex_count(&r));
            assert!(r.area() >= 0.0 && r.area() < 2.0 * start, "{}", r.area());
        }
    }
}

#[test]
fn tidied_removes_only_tiny_features() {
    let l = |pts: &[(f64, f64)]| Loop2 {
        verts: pts.iter().map(|&(x, y)| Vertex::new(x, y, 0.0)).collect(),
    };
    // A spike 5 mm long and 2e-6 mm wide, a vertex 3e-6 mm from the next
    // and a notch 4e-6 mm deep in 2e-4 mm segments go. One vertex on the
    // top edge stays, between two long lines.
    let t = l(&[
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (5.0, 10.0),
        (5.000001, 15.0),
        (5.000002, 10.0),
        (4.9999, 10.0),
        (4.9998, 9.999996),
        (4.9997, 10.0),
        (0.0, 10.0),
        (0.0, 3e-6),
    ])
    .tidied()
    .unwrap();
    assert_eq!(t.verts.len(), 5, "{t:?}");
    assert!(close(t.area(), 100.0, 1e-4), "{}", t.area());
    // A vertex where two long lines meet in the same direction stays (it
    // is a point of the G-code), however straight.
    let t = l(&[
        (0.0, 0.0),
        (5.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (0.0, 10.0),
    ])
    .tidied()
    .unwrap();
    assert_eq!(t.verts.len(), 5);
    // A loop 5e-6 mm wide goes altogether.
    assert!(
        l(&[(0.0, 0.0), (1.0, 0.0), (1.0, 5e-6), (0.0, 5e-6)])
            .tidied()
            .is_none()
    );
    // A short arc with a sagitta of 5e-7 mm becomes a line; a longer one
    // stays an arc.
    let arc = |chord: f64, sagitta: f64| Loop2 {
        verts: vec![
            Vertex::new(0.0, 0.0, 2.0 * sagitta / chord),
            Vertex::new(chord, 0.0, 0.0),
            Vertex::new(chord, 1.0, 0.0),
            Vertex::new(0.0, 1.0, 0.0),
        ],
    };
    assert_eq!(arc(5e-4, 5e-7).tidied().unwrap().verts[0].bulge, 0.0);
    assert_ne!(arc(1e-2, 5e-7).tidied().unwrap().verts[0].bulge, 0.0);
}

#[test]
fn polygons_without_area_are_empty() {
    // Found by the `region` fuzz target: a triangle 2e-6 mm across
    // intersected with a "triangle" with two equal points failed a debug
    // assertion in `parametric_from_point` (from `line_line_intr`, a
    // zero-length edge) on every retry.
    let a = Region2::polygon(&[(0.750002, 0.750002), (0.75, 0.750002), (0.750002, 0.75)]);
    let b = Region2::polygon(&[(0.750002, 0.750002), (0.750002, 0.750002), (7.75, 3.75)]);
    assert!(a.is_empty() && b.is_empty());
    let c = Region2::rect(0.0, 0.0, 1.0, 1.0);
    assert!(c.try_intersect(&b).unwrap().is_empty());
    // Repeated points are left out of a polygon with area.
    let d = Region2::polygon(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 0.0)]);
    assert_eq!(d.loops[0].verts.len(), 3);
    assert!(close(d.area(), 0.5, 1e-12));
}

#[test]
fn intersection_with_a_nearly_vertical_line() {
    // Found by the `region` fuzz target. The shrunk union holds a line
    // 1.07e-3 mm long with an X extent of 6e-10 mm. `line_circle_intr`
    // took it as vertical, and the intersection points with the circle,
    // 2 700 line lengths away, came out 1.6e-6 mm off it: a debug assertion
    // in `parametric_from_point` on every retry.
    let c = Region2::circle(4.000001, 5.750002, 2.875001);
    let a = c
        .union(&Region2::circle(5.750002, 5.750001, 4.625))
        .offset(0.125)
        .offset(-2.71875);
    let r = a.try_intersect(&c).unwrap();
    assert!(r.area() > 0.0 && r.area() < a.area(), "{}", r.area());
}

/// The loop of the collapsing-arc growth: a concave arc of radius 3 (from
/// the last vertex to the first) in a 0.26 mm² loop.
fn loop_with_a_concave_arc_of_radius_3() -> Region2 {
    Region2 {
        loops: vec![Loop2 {
            verts: vec![
                Vertex::new(20.412821428802026, 19.30420795048225, -6.621615729048858e-6),
                Vertex::new(20.412899018905485, 19.30422508437571, 0.0),
                Vertex::new(20.46410677843245, 19.69318663440609, 0.0),
                Vertex::new(20.5415041911791, 20.38041847575817, 0.0),
                Vertex::new(19.991516959012024, 20.379028816162474, -0.09711078463494548),
            ],
        }],
    }
}

#[test]
fn growth_where_a_concave_arc_collapses_to_a_point() {
    // `optimised_load::shrink` grows the holes of a cleared region by
    // R − 1e-6. With a concave arc of radius R the arc's offset radius is
    // 1e-6 mm, and `cavalier_contours` gave no loop at all (2.9999 and 3.0
    // give 36.9 mm²; docs/plan/2026-11-04-region-empty-growth.md).
    let a = loop_with_a_concave_arc_of_radius_3();
    let retries = thread_containment_retries();
    let mut last = 0.0;
    // Around the collapse, the area grows smoothly with the distance.
    for d in [
        2.9999, 2.99999, 2.999999, 2.9999999, 3.0, 3.0000001, 3.000001, 3.00001,
    ] {
        let g = a.try_offset(d).unwrap();
        assert_eq!(g.loops.len(), 1);
        assert!(
            g.area() > last && close(g.area(), 36.916, 3e-3),
            "{d}: {}",
            g.area()
        );
        last = g.area();
    }
    assert_eq!(thread_containment_retries(), retries);
}

/// The loop of the short-collinear-lines growth: three lines 0.014 to
/// 0.042 mm long, collinear within 4.3e-5 mm, next to a nearly tangent arc.
fn loop_with_short_nearly_collinear_lines() -> Region2 {
    Region2 {
        loops: vec![Loop2 {
            verts: vec![
                Vertex::new(6.964288267857258, 7.479660399608717, -0.07626804134349185),
                Vertex::new(7.312397383992374, 5.2892095561762975, 0.0),
                Vertex::new(7.312455771167016, 5.267258283738914, 0.0),
                Vertex::new(7.312444408467266, 5.224778705253155, 0.0),
                Vertex::new(7.312397383992378, 5.2107924438222035, -0.07626804134344047),
                Vertex::new(6.964288267857265, 3.020341600391289, 0.23291380525219202),
                Vertex::new(8.062502000000002, 5.250001000000001, 0.23291380525219368),
            ],
        }],
    }
}

#[test]
fn growth_of_short_nearly_collinear_lines() {
    // Grown by 3.5625, `cavalier_contours` took the offsets of the two
    // concave corners between the lines for overlaps, failed the assertion
    // in `parametric_from_point` (from `line_line_join`) and, in release
    // builds, dropped the whole growth.
    let a = loop_with_short_nearly_collinear_lines();
    let g = a.try_offset(3.5625).unwrap();
    assert_eq!(g.loops.len(), 1);
    assert!(close(g.area(), 76.735, 1e-3), "{}", g.area());
    // The lines keep their (trimmed) offsets, 3.5625 mm out.
    let x = g.loops[0]
        .verts
        .iter()
        .filter(|v| close(v.p.x(), 7.3124 - 3.5625, 1e-4));
    assert_eq!(x.count(), 4, "{g:?}");
}

#[test]
fn wrong_offsets_are_retried_then_raised() {
    // A growth must hold its input and a shrink must lie inside it. A result
    // that does not is retried like a panic and, if every retry is wrong
    // too, is a `RegionFailure`, never a silently wrong region.
    let square = Region2::rect(0.0, 0.0, 10.0, 10.0);
    for (wrong, d) in [
        (fault::Wrong::Empty, 1.0),
        (fault::Wrong::Moved, 1.0),
        (fault::Wrong::Moved, -1.0),
    ] {
        fault::set_wrong(Some(wrong));
        let r = square.try_offset(d);
        fault::set_wrong(None);
        let e = r.unwrap_err();
        assert_eq!(e.op, RegionOp::Offset);
        assert!(e.message.contains("input"), "{}", e.message);
        assert_eq!(e.code(), "cam.region.offset_failed");
    }
    // Only the first attempt wrong: the retry gives the right answer.
    let retries = thread_containment_retries();
    fault::set_wrong_once(fault::Wrong::Empty);
    let g = square.try_offset(1.0).unwrap();
    assert!(close(g.area(), 140.0 + PI, 1e-5), "{}", g.area());
    assert_eq!(thread_containment_retries(), retries + 1);
    // An empty shrink is right.
    assert!(square.try_offset(-6.0).unwrap().is_empty());
}

#[test]
fn offsets_hold_their_input() {
    // The guard accepts ordinary growths and shrinks, with holes, arcs and
    // offsets below the clean-up tolerance.
    let retries = thread_containment_retries();
    let p = plate();
    for d in [
        -20.0, -5.0, -1e-6, 1e-7, 1e-4, 0.5, 3.0, 9.999999, 10.0, 25.0,
    ] {
        let o = p.try_offset(d).unwrap();
        assert!((o.area() - p.area()) * d >= 0.0, "{d}");
    }
    let ring = ring_with_a_sliver_bump();
    for d in [-1.34375, 1.34375, 3.5625] {
        ring.try_offset(d).unwrap();
    }
    assert_eq!(thread_containment_retries(), retries);
}

/// From `rest_after_roughing_cuts_little`: a frame round 10–70 × 10–50 and a
/// ring round a 35–45 × 25–35 hole, both about 0.01 mm wide.
fn thin_frame_and_ring() -> Region2 {
    Region2 {
        loops: vec![
            Loop2 {
                verts: vec![
                    Vertex::new(10.01, 47.0, -0.41421356237309503),
                    Vertex::new(13.0, 49.99, 0.0),
                    Vertex::new(33.783450803936034, 49.99, 0.0),
                    Vertex::new(67.0, 49.99, -0.41421356237309503),
                    Vertex::new(69.99, 47.0, 0.0),
                    Vertex::new(69.99, 13.0, -0.41421356237309503),
                    Vertex::new(67.0, 10.01, 0.0),
                    Vertex::new(13.0, 10.01, -0.41421356237309503),
                    Vertex::new(10.01, 13.0, 0.0),
                ],
            },
            Loop2 {
                verts: vec![
                    Vertex::new(35.07553891311464, 35.01, 0.0),
                    Vertex::new(35.04602562873344, 35.00850780917998, 0.0),
                    Vertex::new(34.99999878830466, 35.00000447656944, 0.0),
                    Vertex::new(34.999997416109444, 35.00000385115426, 0.0),
                    Vertex::new(34.999996317113286, 35.00000281855016, 0.0),
                    Vertex::new(34.99999560751484, 35.00000148793603, 0.0),
                    Vertex::new(34.99999542404506, 35.000000753999956, 0.0),
                    Vertex::new(34.99, 34.877860196654964, 0.0),
                    Vertex::new(34.99, 25.117477419952895, 0.0),
                    Vertex::new(34.99925496047504, 24.999881997331833, 0.0),
                    Vertex::new(34.99928259283219, 24.99976690028097, 0.0),
                    Vertex::new(34.99932789013475, 24.999657542918783, 0.0),
                    Vertex::new(34.99938973701279, 24.999556617986507, 0.0),
                    Vertex::new(34.99946661059091, 24.999466610590925, 0.0),
                    Vertex::new(34.99955661798651, 24.999389737012798, 0.0),
                    Vertex::new(34.99965754291881, 24.999327890134737, 0.0),
                    Vertex::new(34.99976690028096, 24.99928259283219, 0.0),
                    Vertex::new(34.99988199733182, 24.999254960475046, 0.0),
                    Vertex::new(35.11747741995293, 24.990000000000002, 0.0),
                    Vertex::new(44.88252258004709, 24.990000000000002, 0.0),
                    Vertex::new(45.000118002668174, 24.999254960475042, 0.0),
                    Vertex::new(45.00023309971903, 24.999282592832188, 0.0),
                    Vertex::new(45.00034245708118, 24.999327890134737, 0.0),
                    Vertex::new(45.000443382013486, 24.999389737012795, 0.0),
                    Vertex::new(45.000533389409114, 24.999466610590947, 0.0),
                    Vertex::new(45.00061026298722, 24.999556617986524, 0.0),
                    Vertex::new(45.00067210986524, 24.999657542918765, 0.0),
                    Vertex::new(45.000717407167805, 24.99976690028095, 0.0),
                    Vertex::new(45.00074503952496, 24.999881997331848, 0.0),
                    Vertex::new(45.01, 25.1174774199529, 0.0),
                    Vertex::new(45.01, 34.88252258004711, 0.0),
                    Vertex::new(45.00074503952496, 35.000118002668174, 0.0),
                    Vertex::new(45.00071740716781, 35.000233099719026, 0.0),
                    Vertex::new(45.000672109865256, 35.0003424570812, 0.0),
                    Vertex::new(45.000610262987195, 35.00044338201351, 0.0),
                    Vertex::new(45.000533389409085, 35.000533389409085, 0.0),
                    Vertex::new(45.00044338201351, 35.000610262987195, 0.0),
                    Vertex::new(45.0003424570812, 35.000672109865256, 0.0),
                    Vertex::new(45.000233099719026, 35.00071740716781, 0.0),
                    Vertex::new(45.000118002668174, 35.00074503952496, 0.0),
                    Vertex::new(44.88252258004711, 35.01, 0.0),
                ],
            },
            Loop2 {
                verts: vec![
                    Vertex::new(10.0, 47.0, 0.0),
                    Vertex::new(10.0, 13.0, 0.4142135623730951),
                    Vertex::new(13.0, 10.0, 0.0),
                    Vertex::new(67.0, 10.0, 0.4142135623730951),
                    Vertex::new(70.0, 13.0, 0.0),
                    Vertex::new(70.0, 47.0, 0.4142135623730951),
                    Vertex::new(67.0, 50.0, 0.0),
                    Vertex::new(13.0, 50.0, 0.4142135623730951),
                ],
            },
            Loop2 {
                verts: vec![
                    Vertex::new(35.0, 25.0, 0.0),
                    Vertex::new(35.0, 35.0, 0.0),
                    Vertex::new(45.0, 35.0, 0.0),
                    Vertex::new(45.0, 25.0, 0.0),
                ],
            },
        ],
    }
}

#[test]
fn shrinking_a_thin_ring_around_a_hole_leaves_nothing() {
    // Shrunk by 0.02, `cavalier_contours` returned the grown hole alone (a
    // region of area −100.8), which the containment guard rejected on
    // every retry.
    let r = thin_frame_and_ring();
    assert!(close(r.area(), 2.344, 1e-3), "{}", r.area());
    let o = r.try_offset(-0.02).unwrap();
    assert!(o.is_empty(), "{o:?}");
    // A hole that does lie in the shrink stays.
    let thick =
        Region2::rect(30.0, 20.0, 50.0, 40.0).with_hole(&Region2::rect(35.0, 25.0, 45.0, 35.0));
    let o = thick.try_offset(-0.5).unwrap();
    assert_eq!(o.loops.len(), 2);
}

#[test]
fn shrink_of_a_thin_triangle_to_near_its_inradius() {
    // Found by the `region` fuzz target: a disc minus a thin triangle,
    // grown by 0.6875, 4.9e-4 mm less than the triangle's inradius. The
    // shrunk triangle has sides 1.1e-3 and 6.6e-3 mm long, 0.16 rad apart at
    // its tip; `line_line_intr` took the two long ones for overlapping
    // (perp product under its epsilon), and slicing there failed the debug
    // assertion in `PlineViewData::create` on every retry.
    let tri = Region2::polygon(&[(5.250001, 5.000001), (5.250001, 3.5), (14.500003, 5.250001)]);
    let s = tri.try_offset(-0.6875).unwrap();
    assert!(s.area() > 0.0 && s.area() < 1e-5, "{}", s.area());
    let mut r = Region2::circle(3.750003, 7.000001, 7.0);
    for d in [3.0, 3.96875] {
        r = r.try_offset(d).unwrap();
    }
    r = r.try_subtract(&tri).unwrap();
    for d in [0.6875, -1.3125, -3.21875] {
        let before = r.area();
        r = r.try_offset(d).unwrap();
        assert!(
            (r.area() - before) * d > 0.0,
            "{d}: {before} to {}",
            r.area()
        );
    }
}

#[test]
fn growths_of_a_shape_with_spike_tips() {
    // Found by the `region` fuzz target through the containment guard. A
    // disc and a bar 3.5 mm high, shrunk by 1.75: the bar collapses to its
    // middle line, and the shape ends in two tips where concave arcs of
    // radius 1.75 meet back to back. Rounding leaves each tip turning back a
    // micro-radian on the inner side, `cavalier_contours` took them as inner
    // joins whose offsets do not cross, and every growth came back empty.
    let s = Region2::circle(9.250001, 5.5, 5.0)
        .union(&Region2::rect(
            2.500002,
            3.750003,
            18.250004999999998,
            7.250005,
        ))
        .try_offset(-1.75)
        .unwrap();
    assert_eq!(s.loops.len(), 1);
    let mut last = s.area();
    for d in [0.5, 1.0, 1.75, 3.0, 3.78125] {
        let g = s.try_offset(d).unwrap();
        assert_eq!(g.loops.len(), 1, "{d}");
        assert!(g.area() > last, "{d}: {}", g.area());
        last = g.area();
    }
    // The tips grow round: the growth reaches d left of the left tip.
    let g = s.try_offset(1.0).unwrap();
    let (lo, _) = g.bbox();
    assert!(close(lo.x(), s.bbox().0.x() - 1.0, 1e-6), "{lo:?}");
}

#[test]
fn growth_of_a_loop_pinched_at_a_tangent_hole_is_never_wrong() {
    // Found by the `region` fuzz target through the containment guard (open,
    // docs/plan/2026-11-04-region-empty-growth.md): a circular cut whose
    // circle touches the left edge leaves one loop pinched to a channel
    // 0.01 mm wide. Grown by up to 2.9 its offset is right (an outer loop
    // and a hole); from about 2.95 `cavalier_contours` returns only a part
    // of it (144 mm² for 3.0, where the input alone is 395 mm²). The guard
    // must then report a failure, never return the part.
    let mut r = Region2::rect(8.250001, 8.250001, 24.000003999999997, 24.000003999999997)
        .subtract(&Region2::rect(15.750003, 15.750003, 31.500006, 31.500006));
    r = r.try_offset(3.875).unwrap();
    r = r
        .try_subtract(&Region2::circle(11.0, 15.25, 6.625001))
        .unwrap();
    r = r
        .try_union(&Region2::circle(8.250001, 3.750002, 5.625))
        .unwrap();
    let g = r.try_offset(2.9).unwrap();
    assert_eq!(g.loops.len(), 2);
    // Now right (docs/plan/2026-11-04-region-touching-booleans.md).
    for d in [2.95, 3.0, 3.65625] {
        check_offset(&r, d);
    }
}

#[test]
fn union_with_a_micrometre_strip_across_a_notch() {
    // Found by the `region` fuzz target (release build) through the
    // containment guard of a later shrink: a U-shaped region and a
    // strip 1e-6 mm high along its bottom edge, across the notch. The union
    // came back as the notch alone, a hole with no outer loop (area −6.56):
    // the side probe that classifies coincident pieces (1e-5 mm) reaches
    // across the strip.
    let a = Region2::rect(15.250002, 15.750003, 31.000005, 18.500003)
        .try_subtract(&Region2::rect(15.750003, 15.750003, 19.500006, 17.500004))
        .unwrap();
    let strip = Region2::rect(15.750003, 15.750003, 29.500003999999997, 15.750003999999999);
    // The strip closes the mouth of the notch, which becomes a hole: the
    // plain boolean gives that exactly, now that the bottom walls, which
    // match end to end, are classified by their directions (#74). It used
    // to come back as the U shape alone, from the retry without loops
    // narrower than `TIDY`.
    let u = a.try_union(&strip).unwrap();
    let across = (19.500006 - 15.750003) * (15.750003999999999 - 15.750003);
    assert!(close(u.area(), a.area() + across, 1e-12), "{}", u.area());
    assert_eq!(u.loops.len(), 2);
    ccw_outer_cw_holes(&u);
}

#[test]
fn booleans_with_impossible_areas_are_retried_then_raised() {
    // The boolean guard accepts ordinary results.
    let p = plate();
    let c = Region2::circle(50.0, 30.0, 20.0);
    assert!(close(p.try_union(&c).unwrap().area(), 6000.0, 1e-6));
    assert!(close(p.try_intersect(&c).unwrap().area(), 300.0 * PI, 1e-6));
    assert!(close(
        p.try_subtract(&c).unwrap().area(),
        6000.0 - 400.0 * PI,
        1e-6
    ));
    assert!(p.try_subtract(&p).unwrap().area().abs() < 1e-9);
}

#[test]
fn union_at_a_near_tangent_crossing() {
    // From `optimised_load_3d_on_the_dome`, caught by the boolean guard: at
    // a near-tangent crossing the two regions were cut 2.5e-7 mm apart, the
    // stitching found no piece starting within `JOIN` (1e-7) and dropped
    // the loop, so the union came back empty.
    let [a, b]: [Region2; 2] = include!("test_data/dome_union.rs");
    let i = a.try_intersect(&b).unwrap();
    let u = a.try_union(&b).unwrap();
    assert_eq!(u.loops.len(), 1);
    assert!(
        close(u.area(), a.area() + b.area() - i.area(), 1e-6),
        "{} {} {} {}",
        u.area(),
        a.area(),
        b.area(),
        i.area()
    );
}

// Fuzz findings of docs/plan/2026-11-04-region-touching-booleans.md: exact
// inputs, checked against a point oracle as well as the guards.

/// Whether `r` agrees with `inside` at the points of a 60 × 60 grid over
/// `bbox` that lie farther than `margin` from where the answer changes
/// (`near` gives that distance).
fn agrees_on_grid(
    r: &Region2,
    bbox: (Point2, Point2),
    margin: f64,
    inside: impl Fn(Point2) -> bool,
    near: impl Fn(Point2) -> f64,
) -> Result<(), String> {
    let (lo, hi) = bbox;
    let n = 60;
    for i in 0..=n {
        for j in 0..=n {
            let p = Point2::new(
                lo.x() + (hi.x() - lo.x()) * f64::from(i) / f64::from(n),
                lo.y() + (hi.y() - lo.y()) * f64::from(j) / f64::from(n),
            );
            if near(p) <= margin {
                continue;
            }
            let want = inside(p);
            let got = r.contains(p) == Inside::In;
            if want != got {
                return Err(format!("at {p:?}: want {want}, got {got}"));
            }
        }
    }
    Ok(())
}

fn grown_box(a: &Region2, b: &Region2, d: f64) -> (Point2, Point2) {
    let (a0, a1) = a.bbox();
    let (b0, b1) = b.bbox();
    (
        Point2::new(a0.x().min(b0.x()) - d, a0.y().min(b0.y()) - d),
        Point2::new(a1.x().max(b1.x()) + d, a1.y().max(b1.y()) + d),
    )
}

/// The boolean `op` of `a` and `b` succeeds and agrees with the point
/// oracle away from both boundaries.
fn check_boolean(a: &Region2, b: &Region2, op: boolean::Op) -> Region2 {
    let r = match op {
        boolean::Op::Union => a.try_union(b),
        boolean::Op::Intersect => a.try_intersect(b),
        boolean::Op::Subtract => a.try_subtract(b),
    }
    .unwrap_or_else(|e| panic!("{op:?}: {e}"));
    let ins = |r: &Region2, p| r.contains(p) == Inside::In;
    agrees_on_grid(
        &r,
        grown_box(a, b, 1.0),
        1e-4,
        |p| match op {
            boolean::Op::Union => ins(a, p) || ins(b, p),
            boolean::Op::Intersect => ins(a, p) && ins(b, p),
            boolean::Op::Subtract => ins(a, p) && !ins(b, p),
        },
        |p| a.boundary_distance(p).min(b.boundary_distance(p)),
    )
    .unwrap_or_else(|e| panic!("{op:?}: {e}"));
    r
}

/// The offset of `a` by `d` succeeds and agrees with the point oracle:
/// a point is in a growth when it is in `a` or within `d` of it, and in a
/// shrink when it is in `a` farther than `-d` from its boundary.
fn check_offset(a: &Region2, d: f64) -> Region2 {
    let r = a
        .try_offset(d)
        .unwrap_or_else(|e| panic!("offset {d}: {e}"));
    agrees_on_grid(
        &r,
        grown_box(a, a, d.abs() + 1.0),
        1e-4,
        |p| {
            let inside = a.contains(p) == Inside::In;
            if d > 0.0 {
                inside || a.boundary_distance(p) < d
            } else {
                inside && a.boundary_distance(p) > -d
            }
        },
        |p| {
            let e = a.boundary_distance(p);
            (e - d.abs()).abs().min(e)
        },
    )
    .unwrap_or_else(|e| panic!("offset {d}: {e}"));
    r
}

use boolean::Op::{Intersect as I, Subtract as S, Union as U};

#[test]
fn union_with_a_circle_moved_by_a_micrometre() {
    // crash-18a2186f62c6d45d: the union came back empty.
    let r = check_boolean(
        &Region2::circle(2.250002, 7.500001, 3.7500005),
        &Region2::circle(7.500001, 3.500002, 3.7500005),
        U,
    );
    check_boolean(&r, &Region2::circle(7.500001, 3.500003, 3.7500005), U);
}

#[test]
fn union_with_a_triangle_along_an_edge_to_its_corner() {
    // crash-780b89c27004a023: a triangle whose base runs along the bottom
    // edge of a strip, within a micrometre, to the strip's corner.
    let r = check_boolean(
        &Region2::rect(2.250002, 7.250001, 16.000004999999998, 7.500002),
        &Region2::circle(5.250001, 5.250001, 2.6250005),
        U,
    );
    check_boolean(
        &r,
        &Region2::polygon(&[(7.25, 15.75), (14.5, 7.25), (2.250002, 7.250001)]),
        U,
    );
}

#[test]
fn union_of_a_lens_with_a_nearly_equal_circle() {
    // crash-f41f9c680d99400b and crash-325601795d4772b5.
    let r = check_boolean(
        &Region2::circle(8.500002, 7.500001, 3.7500005),
        &Region2::circle(7.500001, 7.500001, 3.7500005),
        U,
    );
    let r = check_boolean(&r, &Region2::circle(7.500001, 7.500001, 4.250001), I);
    check_boolean(&r, &Region2::circle(8.500001, 7.500001, 3.7500005), U);
    let r = check_boolean(
        &Region2::circle(8.500002, 7.500001, 3.7500005),
        &Region2::circle(7.5, 7.500001, 3.7500005),
        U,
    );
    let r = check_boolean(&r, &Region2::circle(7.500001, 6.250003, 3.7500005), I);
    check_boolean(&r, &Region2::circle(7.500001, 7.500001, 3.7500005), U);
}

#[test]
fn unions_with_a_grown_micrometre_slot() {
    // crash-a5cb7ed7647ed0cd, crash-76d1b90458b2526a, crash-0dc66a892500a679
    // and crash-d174e4a7ac77c07a: a circle cut by a slot 3 µm wide, grown
    // (the slot closes to two touching round ends), then grown again or
    // united with a rectangle or a circle.
    for (y0, y1) in [(6.000001, 6.000004000000001), (6.000003, 6.000006000000001)] {
        let r = check_boolean(
            &Region2::circle(9.5, 3.25, 4.7500015),
            &Region2::rect(5.0, y0, 14.000001, y1),
            S,
        );
        let r = check_offset(&r, 1.59375);
        check_offset(&r, 0.21875);
        check_boolean(
            &r,
            &Region2::rect(6.000001, 3.500003, 15.500003, 8.500003),
            U,
        );
        check_boolean(&r, &Region2::circle(15.25, 4.0, 2.5), U);
        check_boolean(
            &r,
            &Region2::rect(0.750002, 5.750003, 6.000003, 11.000004),
            U,
        );
    }
}

#[test]
fn union_with_a_triangle_touching_a_grown_corner() {
    // crash-96cfde04162293c4: a square with a micrometre slit along an
    // edge, grown, and a triangle with a vertex at the slit's end.
    let r = check_boolean(
        &Region2::rect(15.750003, 15.750002, 31.500006, 31.500005),
        &Region2::rect(2.250001, 15.750003, 18.000004, 15.750005),
        S,
    );
    let r = check_offset(&r, 3.96875);
    check_boolean(
        &r,
        &Region2::polygon(&[(15.750003, 15.750003), (0.0, 0.0), (0.0, 1.500001)]),
        U,
    );
}

#[test]
fn growth_of_a_triangle_against_a_rectangle() {
    // crash-43cc10cc710e7b9e and crash-2194050ce0d00b59: a triangle whose
    // right edge runs along the left edge of a rectangle, 1 µm apart.
    let r = check_boolean(
        &Region2::polygon(&[
            (14.5, 10.750001),
            (15.750003, 15.500001),
            (15.750002, 2.000001),
        ]),
        &Region2::rect(15.750003, 6.500001, 24.500006, 13.000002),
        U,
    );
    check_offset(&r, 0.5);
    let r = check_boolean(
        &r,
        &Region2::polygon(&[(13.500001, 9.750003), (3.750001, 12.25), (12.25, 9.0)]),
        S,
    );
    check_offset(&r, 0.5);
}

#[test]
fn growth_of_a_rectangle_cut_by_a_triangle_at_its_corner() {
    // crash-3761b54d85fa7f0b.
    let r = check_boolean(
        &Region2::rect(5.500001, 0.0, 21.250004, 4.250001),
        &Region2::polygon(&[
            (5.500002, 2e-6),
            (4.000001, 12.250001),
            (12.750002, 3.750002),
        ]),
        S,
    );
    check_offset(&r, 3.84375);
}

#[test]
fn growths_of_a_circle_cut_by_an_internally_tangent_circle() {
    // crash-3a7a81a90f8c518d and crash-76ffaa7a0c4079c5: the hole touches
    // the outer circle (within 1.5 µm), which pinches the loop to a
    // channel micrometres wide: the class of
    // `growth_of_a_loop_pinched_at_a_tangent_hole_is_never_wrong`.
    let r = check_boolean(
        &Region2::circle(15.750003, 5.000002, 7.8750015),
        &Region2::circle(15.750003, 2.0, 4.8750005),
        S,
    );
    check_offset(&r, 3.96875);
    let r = check_boolean(
        &Region2::circle(15.750003, 15.750003, 7.8750015),
        &Region2::circle(11.75, 15.750003, 3.8750015),
        S,
    );
    check_offset(&r, 3.75);
}

#[test]
fn shrinks_next_to_micrometre_features() {
    // crash-7257fe63b4f84b29: a triangle with a notch whose floor lies 1 µm
    // above its base, and a circle over the notch.
    let r = check_boolean(
        &Region2::polygon(&[(0.500002, 0.0), (15.0, 0.0), (15.0, 15.500003)]),
        &Region2::rect(4.25, 1e-6, 9.250002, 5.500003),
        S,
    );
    let r = check_boolean(&r, &Region2::circle(5.250001, 5.250001, 2.625001), U);
    check_offset(&r, -0.0625);
    // crash-dbae1f8bcc9ae547: a ring 1 µm wide, cut by a circle, shrunk.
    let r = check_boolean(
        &Region2::circle(15.750003, 13.750003, 6.8750015),
        &Region2::circle(15.750003, 13.750003, 6.8750005),
        S,
    );
    let r = check_boolean(&r, &Region2::circle(1e-6, 7.500001, 4.0), S);
    check_offset(&r, -0.9375);
}

#[test]
fn union_of_two_thin_triangles_meeting_at_a_corner() {
    // crash-f98475400e9e8ff1: two thin triangles whose top edges run
    // together within 2 µm and meet at a corner; a vertex of one cuts the
    // other's edge at its foot, 2 µm away, which stitching must bridge.
    let r = check_boolean(
        &Region2::polygon(&[(14.5, 15.75), (15.750002, 15.750002), (2.750001, 14.75)]),
        &Region2::polygon(&[(15.5, 14.750003), (15.750003, 15.75), (2.250001, 15.750003)]),
        U,
    );
    let r = check_offset(&r, 3.875);
    check_boolean(&r, &Region2::rect(15.75, 2.250001, 31.500003, 18.000001), U);
}

#[test]
fn growth_of_parts_separated_by_a_micrometre_slit() {
    // crash-dc36715129325e0e: three quarters of a disc cut by a slit 1 µm
    // wide into two parts that touch at a vertex. Grown, their offsets
    // overlapped and were left as two overlapping loops.
    let r = check_boolean(
        &Region2::circle(15.750003, 15.750003, 7.8750015),
        &Region2::rect(15.750003, 15.750003, 31.500006, 31.500006),
        S,
    );
    let r = check_boolean(
        &r,
        &Region2::rect(15.750003, 7.500002, 15.750003999999999, 16.000002000000002),
        S,
    );
    check_offset(&r, 0.25);
}

#[test]
fn shrink_of_a_wall_thinner_than_the_tolerance() {
    // crash-3b893fe9e5ce3fdf: a rounded square with a hole whose top lies
    // 5 µm below the square's top after a first shrink. Shrunk again,
    // `cavalier_contours` kept the slices along the wall (they lie within
    // its tolerance of the right distance) and returned the outer loop alone.
    let r = check_offset(
        &Region2::rect(8.750003, 2.500002, 18.750005, 11.750005),
        3.25,
    );
    let r = check_boolean(
        &r,
        &Region2::rect(10.750001, 7.0, 18.250000999999997, 14.5),
        S,
    );
    let r = check_offset(&r, -0.25);
    check_offset(&r, -0.25);
}

#[test]
fn growth_after_a_growth_over_a_sliver_notch() {
    // crash-35233d7b34fd0181: a growth that left two overlapping outer
    // loops, then a union with them.
    let r = check_offset(
        &Region2::rect(0.250003, 4.500001, 16.000006, 5.000001),
        3.96875,
    );
    let r = check_boolean(
        &r,
        &Region2::polygon(&[(1e-6, 0.250001), (0.0, 0.0), (0.0, 15.5)]),
        S,
    );
    let r = check_offset(&r, 1.28125);
    check_boolean(
        &r,
        &Region2::polygon(&[(0.0, 0.0), (0.0, 15.750003), (9.0, 15.5)]),
        U,
    );
}

#[test]
fn shrink_where_a_bar_collapses_to_a_line() {
    // crash-f356c4ed54396d53 and crash-d485bf30f55f716b: shrunk by half its
    // width, the bottom bar collapses to a line. `cavalier_contours` gave
    // the offset as three open pieces, and closing each on its own cut the
    // region with a chord (which only the boundary-distance check caught).
    for c in [
        Region2::circle(2.25, 11.000003, 6.5),
        Region2::circle(1.500002, 5.000003, 7.0000005),
    ] {
        let r = check_boolean(
            &Region2::rect(3e-6, 9.000001, 15.750005999999999, 13.250001),
            &c,
            S,
        );
        let r = check_boolean(
            &r,
            &Region2::rect(3.000001, 6.000001, 18.250002, 7.750001),
            U,
        );
        let r = check_offset(&r, 1.59375);
        let r = check_offset(&r, -2.46875);
        check_offset(&r, 2.59375);
    }
}

#[test]
fn chained_offsets_and_unions_of_slotted_shapes() {
    // crash-4a254080354276fb and crash-a533d5d7739c9504.
    let r = check_boolean(
        &Region2::rect(8.750003, 2.500002, 18.000006, 13.000004),
        &Region2::rect(9.250003, 8.5, 17.500006, 16.750003),
        S,
    );
    let r = check_offset(&r, 1.90625);
    let r = check_boolean(&r, &Region2::circle(5.000001, 7.5, 4.6250015), U);
    let r = check_offset(&r, 0.71875);
    let r = check_offset(&r, -2.875);
    check_offset(&r, 3.25);
    let r = check_boolean(
        &Region2::circle(13.0, 8.500002, 2.7500005),
        &Region2::rect(5.250003, 6.000001, 14.250004, 6.000004000000001),
        S,
    );
    let r = check_offset(&r, 1.59375);
    let r = check_boolean(&r, &Region2::circle(15.750002, 15.750003, 0.3750015), U);
    let r = check_offset(&r, 0.15625);
    check_boolean(&r, &Region2::circle(15.750001, 0.500001, 7.1250005), U);
}

#[test]
fn unions_of_neighbouring_tool_sweeps() {
    // Two cases a first version of the fixes broke (`plate2d` stock
    // and `optimised_load_2d`): a piece that leaves the other boundary at
    // a shallow crossing, or passes a corner of the other region within
    // 1e-5, is in or out, not coincident.
    let sweep = |v: &[(f64, f64, f64)]| Region2 {
        loops: vec![Loop2 {
            verts: v.iter().map(|&(x, y, b)| Vertex::new(x, y, b)).collect(),
        }],
    };
    let a = sweep(&[
        (23.040682371760212, 29.408472298426553, 0.0),
        (23.44128140103625, 28.774421497825294, 1.0),
        (28.513687805846317, 31.979213732033593, 0.0),
        (28.11308877657028, 32.61326453263485, 1.0),
    ]);
    let b = sweep(&[
        (23.436932835585324, 28.781324990426292, 0.0),
        (23.835805991711112, 28.146187048462302, 1.0),
        (28.91690952742303, 31.337172297468605, 0.0),
        (28.518036371297242, 31.972310239432595, 1.0),
    ]);
    for op in [U, I, S] {
        check_boolean(&a, &b, op);
    }
    let a = sweep(&[
        (20.625646812321374, 41.12078325151428, 0.41421357043836043),
        (24.236941986694912, 38.92106789358608, 0.0),
        (24.375846739610573, 38.95480990047169, 0.0),
        (24.516912132565633, 38.9317099367993, 0.9519406876498898),
        (25.771019303926998, 44.77131670744463, 0.8679659302601681),
        (20.271571611768643, 42.5783944840968, 0.0),
    ]);
    let b = sweep(&[
        (26.011339660141225, 40.93404009551572, 0.2898861542158794),
        (26.141492785513694, 44.12966536976743, 0.0),
        (25.766492785513694, 44.77918442260576, 0.7855794096822968),
        (20.190178050343654, 43.14803857856022, 0.09172220706685985),
        (20.01076461945772, 42.075089907002365, 0.0),
        (20.03663852505372, 40.57531307660085, 0.9999999999999999),
        (26.01574882225442, 40.6784637135769, 0.0),
    ]);
    for op in [U, I, S] {
        check_boolean(&a, &b, op);
    }
}

#[test]
fn growth_of_a_grown_strip_with_a_micrometre_slit() {
    // crash-cc2e80593715d9c4 (fuzzing after the fixes, debug assertions):
    // the first growth leaves a vertex where the left edge turns by 8e-6
    // rad, and every growth of that by more than about 1.3 came back empty
    // (docs/plan/2026-11-11-region-retry.md, cause 1).
    let r = check_boolean(
        &Region2::rect(0.500002, 3e-6, 1.0000019999999998, 3.000003),
        &Region2::rect(0.500002, 0.500002, 0.5000049999999999, 2.000002),
        S,
    );
    let r = check_offset(&r, 1.625);
    check_offset(&r, 3.96875);
}

#[test]
fn growth_after_a_shrink_of_unions_with_a_thin_triangle() {
    // crash-f5007002f8629b1e (fuzzing after the fixes, release): the shrink
    // left a lobe 5e-5 mm wide touching the tip of a sharp corner, which
    // tidying turned into a loop crossing itself, and every growth of that
    // came back empty (docs/plan/2026-11-11-region-retry.md, cause 2).
    let r = check_boolean(
        &Region2::rect(4.000001, 0.250001, 18.500002, 5.250003),
        &Region2::circle(2.25, 11.000003, 2.250001),
        S,
    );
    let r = check_boolean(
        &r,
        &Region2::rect(4.0, 6.750001, 10.750001000000001, 13.500002),
        U,
    );
    let r = check_boolean(
        &r,
        &Region2::polygon(&[(15.500002, 6.000001), (1.750002, 11.000003), (0.0, 0.0)]),
        U,
    );
    let r = check_offset(&r, -3.75);
    check_offset(&r, 1.0);
}

// docs/plan/2026-11-11-region-retry.md.

/// A rectangle `w` × `h` whose left edge has a vertex at height `y`, moved
/// inward (right) by `dent`: the edge turns there by about
/// `dent / y + dent / (h − y)` rad.
fn rect_with_a_dented_edge(w: f64, h: f64, y: f64, dent: f64) -> Region2 {
    Region2::polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (dent, y)])
}

#[test]
fn growth_across_a_vertex_turning_by_micro_radians() {
    // Cause 1: the offsets of two lines that meet at an angle below
    // `pos_equal_eps` (1e-5) rad are parallel for `line_line_intr` but not
    // collinear when one is long, so the inner join had no crossing, the
    // raw offset an invalid gap and no self-intersection to cut it, and
    // `cavalier_contours` dropped the whole growth. Before the fix this
    // growth came back empty from `cavalier_contours` and only the retries
    // got it right, if they did.
    // The edge turns by 9.4e-6 rad between lines 1.6 and 0.4 long.
    let r = rect_with_a_dented_edge(2.0, 2.0, 0.4, 3e-6);
    let raw = r.loops[0].to_pline().parallel_offset(-4.0);
    assert_eq!(raw.len(), 1, "cavalier_contours dropped the growth");
    let before = thread_containment_retries();
    let o = check_offset(&r, 4.0);
    assert_eq!(
        thread_containment_retries(),
        before,
        "the growth was retried"
    );
    // The exact growth of the square by 4, less the dent's share.
    let want = 4.0 + 2.0 * 4.0 * 4.0 + PI * 16.0;
    assert!(close(o.area(), want, 1e-4), "area {}", o.area());
}

#[test]
fn growths_across_vertices_turning_by_micro_radians() {
    // Cause 1 over a sweep of edge lengths, dents (inward and outward) and
    // distances: every growth and shrink holds at the first attempt and
    // agrees with the point oracle.
    let before = thread_containment_retries();
    for (h, y) in [
        (2.0, 0.4),
        (1.2, 0.2),
        (1.9, 1.5),
        (3.0, 0.5),
        (12.0, 4.0),
        (0.6, 0.2),
    ] {
        for dent in [1e-6, 3e-6, 8e-6, -3e-6] {
            let r = rect_with_a_dented_edge(2.0, h, y, dent);
            for d in [0.25, 1.0, 3.96875, 12.0, -0.25] {
                let o = check_offset(&r, d);
                let (w, hh) = (2.0, h);
                let want = if d > 0.0 {
                    w * hh + 2.0 * (w + hh) * d + PI * d * d
                } else {
                    (w + 2.0 * d) * (hh + 2.0 * d)
                };
                // The dent changes the area by at most its height times
                // its depth.
                assert!(
                    close(o.area(), want, h * dent.abs() + 1e-6),
                    "h {h} y {y} dent {dent} d {d}: area {} for {want}",
                    o.area()
                );
            }
        }
    }
    assert_eq!(
        thread_containment_retries(),
        before,
        "an offset was retried"
    );
}

#[test]
fn tidied_parts_split_a_loop_where_it_touches_itself_before_tidying() {
    // Cause 2: a triangle with a lobe 5e-5 mm wide touching its tip `p`,
    // which lies on the straight line from `a` to `b` and on the one from
    // `c` to `d`. Tidying first removed `p` twice (a vertex between lines in
    // the same direction), which left a loop crossing itself near the tip.
    let p = (10.0, 0.0);
    let b = (0.0, 5.0);
    let c = (0.0, 0.0);
    let d = (10.0001, 0.0);
    let a = (10.0001, -0.00005);
    let l = Loop2 {
        verts: [p, b, c, p, d, a]
            .iter()
            .map(|&(x, y)| Vertex::new(x, y, 0.0))
            .collect(),
    };
    let parts = l.clone().tidied_parts();
    let outer: Vec<&Loop2> = parts.iter().filter(|l| l.is_ccw()).collect();
    assert_eq!(outer.len(), 1, "{parts:?}");
    assert_eq!(outer[0].verts.len(), 3, "{parts:?}");
    assert!(close(outer[0].area(), 25.0, 1e-12));
    for l in &parts {
        assert!(
            boolean::split_touching(l.verts.clone()).len() == 1,
            "{parts:?}"
        );
    }
    // Tidied first, the triangle lost its tip and crosses itself.
    let t = l.tidied().unwrap();
    assert!(!t.verts.iter().any(|v| v.p == Point2::new(p.0, p.1)));
    assert_eq!(boolean::split_touching(t.verts.clone()).len(), 1);
}

/// Two regions whose left walls coincide over most of their length (#73).
/// At two places the wall of `a` leaves the shared line at a shallow angle,
/// ends at a vertex `h` inside `b`, and turns back out across the wall of
/// `b`: a wedge 20 mm long and a few micrometres wide. The wall of `b`
/// along the wedge lies within the coincidence tolerance of `a` at every
/// sampled point, and both its ends are on `a`, but the piece of `a`
/// ends `h` away from `b`. With `h` just above the tolerance (`JOIN` for
/// the first wedge, `SNAP` for the second), only one side took the wedge
/// as coincident, both dropped their piece, and the union came back empty.
/// Also returns the area of `b` outside `a` (the two wedges).
fn wedged_walls() -> (Region2, Region2, f64) {
    let (h1, h2) = (1.2e-7, 6e-6);
    let a = Region2::polygon(&[
        (60.0, 10.0),
        (0.0, 10.0),
        (0.0, -20.0),
        (h1, -40.0),
        (-1.0, -41.0),
        (-1.0, -59.0),
        (0.0, -60.0),
        (h2, -80.0),
        (-1.0, -81.0),
        (-1.0, -110.0),
        (60.0, -110.0),
    ]);
    let b = Region2::rect(0.0, -100.0, 50.0, 0.0);
    // Each wedge is the triangle between the wall of `b` (x = 0), the
    // vertex (h, y1) and the point where `a` crosses back to x < 0.
    let wedge = |h: f64| 0.5 * h * (20.0 + h / (1.0 + h));
    (a, b, wedge(h1) + wedge(h2))
}

#[test]
fn union_where_walls_part_at_a_shallow_angle() {
    let (a, b, outside) = wedged_walls();
    let want = a.area() + outside;
    let u = a.try_union(&b).unwrap();
    assert!(close(u.area(), want, 1e-9), "{} {}", u.area(), want);
    let u = b.try_union(&a).unwrap();
    assert!(close(u.area(), want, 1e-9), "{} {}", u.area(), want);
}

#[test]
fn booleans_where_walls_part_at_a_shallow_angle_in_each_mode() {
    // Each mode on its own, for every operation and both orders: the
    // pieces along a wedge are decided the same way from both sides.
    let (a, b, outside) = wedged_walls();
    let (sa, sb) = (a.area(), b.area());
    let inter = sb - outside;
    // Snapped mode takes boundaries within `SNAP` as one, so it may drop
    // the narrower wedge (1.2e-6 mm²); never more.
    for (mode, tol) in [(boolean::Mode::Plain, 1e-9), (boolean::Mode::Snapped, 2e-6)] {
        for (x, y, x_minus_y) in [(&a, &b, sa - inter), (&b, &a, outside)] {
            let cases = [
                (boolean::Op::Union, sa + outside),
                (boolean::Op::Intersect, inter),
                (boolean::Op::Subtract, x_minus_y),
            ];
            for (op, want) in cases {
                let r = boolean::boolean(x, y, op, mode);
                assert!(
                    close(r.area(), want, tol),
                    "{mode:?} {op:?}: {} {want}",
                    r.area()
                );
            }
        }
    }
}

/// Exact areas of the union, the intersection, `a` minus `b` and `b` minus
/// `a` of a pair of regions, and their numbers of loops in that order.
struct Exact {
    union: f64,
    inter: f64,
    a_minus_b: f64,
    b_minus_a: f64,
    loops: [usize; 4],
}

/// Every boolean of `a` and `b`, in both orders and in each of `modes`,
/// has its exact area and number of loops (#74). The loops are counted
/// too, because two loops that share an edge have the area of the one
/// loop they should have been.
fn booleans_are_exact(a: &Region2, b: &Region2, want: &Exact, modes: &[boolean::Mode]) {
    let [n_union, n_inter, n_a_minus_b, n_b_minus_a] = want.loops;
    let mut wrong = Vec::new();
    for &mode in modes {
        for (x, y, x_minus_y, name) in [
            (a, b, (want.a_minus_b, n_a_minus_b), "a, b"),
            (b, a, (want.b_minus_a, n_b_minus_a), "b, a"),
        ] {
            for (op, (area, loops)) in [
                (boolean::Op::Union, (want.union, n_union)),
                (boolean::Op::Intersect, (want.inter, n_inter)),
                (boolean::Op::Subtract, x_minus_y),
            ] {
                let r = boolean::boolean(x, y, op, mode);
                if !close(r.area(), area, 1e-9) || r.loops.len() != loops {
                    wrong.push(format!(
                        "{mode:?} {op:?} ({name}): {} in {} loops for {area} in {loops}",
                        r.area(),
                        r.loops.len()
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Strip widths narrower than the old side probe (1e-5 mm). Snapped mode
/// takes boundaries within `SNAP` (5e-6) as one, so it gets only those
/// above it.
const NARROW: [f64; 4] = [1e-6, 3e-6, 6e-6, 9e-6];

fn modes_for(w: f64) -> &'static [boolean::Mode] {
    if w > 5e-6 {
        &[boolean::Mode::Plain, boolean::Mode::Snapped]
    } else {
        &[boolean::Mode::Plain]
    }
}

#[test]
fn booleans_with_a_narrow_strip_along_a_wall_with_the_same_side() {
    // `b` lies inside the square `a` along its bottom wall (and a little
    // beyond its left side): a strip `w` high with a stem 2 mm wide well
    // away from the middle of the wall. The bottom walls coincide and both
    // regions lie above them. A probe 1e-5 mm above the wall left `b`
    // through its top wall, so the matching pieces were classed outside
    // (snapped) or opposite (plain), the intersection lost its loop and
    // came back empty.
    for w in NARROW {
        let a = Region2::rect(0.0, 0.0, 10.0, 10.0);
        let b = Region2::polygon(&[
            (-3.0, 0.0),
            (10.0, 0.0),
            (10.0, w),
            (9.0, w),
            (9.0, 6.0),
            (7.0, 6.0),
            (7.0, w),
            (-3.0, w),
        ]);
        let inter = 10.0 * w + 2.0 * (6.0 - w);
        let want = Exact {
            union: 100.0 + 3.0 * w,
            inter,
            a_minus_b: 100.0 - inter,
            b_minus_a: 3.0 * w,
            loops: [1, 1, 1, 1],
        };
        booleans_are_exact(&a, &b, &want, modes_for(w));
    }
}

#[test]
fn booleans_with_a_narrow_strip_along_a_wall_with_opposite_sides() {
    // As above, but `b` lies below the bottom wall of `a`: the matching
    // pieces run in opposite directions. Probes 1e-5 mm to either side
    // both missed `b`, so snapped mode classed the wall of `a` outside and
    // kept it in the union, next to its twin from `b`: the union had the
    // right area but came back as two loops sharing the wall.
    for w in NARROW {
        let a = Region2::rect(0.0, 0.0, 10.0, 10.0);
        let b = Region2::polygon(&[
            (-3.0, -w),
            (7.0, -w),
            (7.0, -6.0),
            (9.0, -6.0),
            (9.0, -w),
            (10.0, -w),
            (10.0, 0.0),
            (-3.0, 0.0),
        ]);
        let sb = 13.0 * w + 2.0 * (6.0 - w);
        let want = Exact {
            union: 100.0 + sb,
            inter: 0.0,
            a_minus_b: 100.0,
            b_minus_a: sb,
            loops: [1, 0, 1, 1],
        };
        booleans_are_exact(&a, &b, &want, modes_for(w));
    }
}

#[test]
fn booleans_where_both_regions_narrow_along_a_shared_wall() {
    // The case of #74: both regions are narrower than the probe where
    // their walls coincide, so each side classed its matching piece
    // outside the other, and the intersection, the strip itself, came back
    // empty in snapped mode.
    for w in NARROW {
        let a = Region2::polygon(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, w),
            (2.0, w),
            (2.0, 6.0),
            (0.0, 6.0),
        ]);
        let b = Region2::polygon(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 6.0),
            (8.0, 6.0),
            (8.0, w),
            (0.0, w),
        ]);
        let stem = 2.0 * (6.0 - w);
        let want = Exact {
            union: 10.0 * w + 2.0 * stem,
            inter: 10.0 * w,
            a_minus_b: stem,
            b_minus_a: stem,
            loops: [1, 1, 1, 1],
        };
        booleans_are_exact(&a, &b, &want, modes_for(w));
    }
}

#[test]
fn booleans_with_a_narrow_ring_inside_a_circle() {
    // Arcs: a ring `w` wide whose outside is the circle `a`. The probe
    // into the circle from its arcs crossed the ring into its hole.
    for w in NARROW {
        let a = Region2::circle(0.0, 0.0, 10.0);
        let b = Region2::circle(0.0, 0.0, 10.0).with_hole(&Region2::circle(0.0, 0.0, 10.0 - w));
        let ring = PI * (100.0 - (10.0 - w) * (10.0 - w));
        let want = Exact {
            union: 100.0 * PI,
            inter: ring,
            a_minus_b: 100.0 * PI - ring,
            b_minus_a: 0.0,
            loops: [1, 2, 1, 0],
        };
        booleans_are_exact(&a, &b, &want, modes_for(w));
    }
}

#[test]
fn booleans_where_a_shared_wall_is_narrow_away_from_its_middle() {
    // As reported in #74, plain mode right and snapped mode wrong: each
    // region is a block with a foot `w` high along the shared bottom wall,
    // and the blocks overlap over the middle of the wall. Plain mode probes
    // only the midpoint, inside both blocks; snapped mode also probes the
    // quarter points, where the other region is only its foot, and classed
    // the matching pieces outside. The intersection (the overlap of the
    // blocks with both feet) came back empty.
    for w in NARROW {
        let a = Region2::polygon(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, w),
            (6.0, w),
            (6.0, 6.0),
            (0.0, 6.0),
        ]);
        let b = Region2::polygon(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 6.0),
            (4.0, 6.0),
            (4.0, w),
            (0.0, w),
        ]);
        let inter = 12.0 + 8.0 * w;
        let sa = 36.0 + 4.0 * w;
        let want = Exact {
            union: 2.0 * sa - inter,
            inter,
            a_minus_b: sa - inter,
            b_minus_a: sa - inter,
            loops: [1, 1, 1, 1],
        };
        booleans_are_exact(&a, &b, &want, modes_for(w));
    }
}

#[test]
fn a_speck_does_not_fail_a_union() {
    // The section just above the lowest corner of a tilted block: 0.0004 mm
    // wide, an area the boolean leaves out.
    let speck = Region2::polygon(&[(0.0, 0.0), (4e-4, 0.0), (1.7e-4, 2.3e-4)]);
    assert_eq!(speck.loops.len(), 1);
    let square = Region2::rect(5.0, 5.0, 6.0, 6.0);
    assert!(speck.try_union(&Region2::empty()).is_ok());
    assert!((square.try_union(&speck).unwrap().area() - 1.0).abs() < 1e-6);
}

/// A bar with an outline that goes forth, back and forth again over the same
/// edge, the three lines less than a micrometre apart and across each other
/// (#237).
fn folded_bar() -> Region2 {
    let at = [
        (0.0, 0.0),
        (30.0, 0.0),
        (30.0, 10.0),
        (22.0, 10.0),
        (18.0, 10.000_4),
        (14.0, 9.999_8),
        (18.0, 9.999_9),
        (21.0, 10.000_3),
        (12.0, 10.0),
        (0.0, 10.0),
    ];
    Region2 {
        loops: vec![Loop2 {
            verts: at.iter().map(|&(x, y)| Vertex::new(x, y, 0.0)).collect(),
        }],
    }
}

#[test]
fn a_crossing_is_told_from_a_touch() {
    let at = folded_bar().crossing().unwrap();
    assert!((12.0..=22.0).contains(&at.x()) && close(at.y(), 10.0, 1e-3));
    let square = Region2::rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(square.crossing(), None);
    assert_eq!(Region2::circle(0.0, 0.0, 5.0).crossing(), None);
    // Two squares that touch at a corner.
    let mut two = square.clone();
    two.loops
        .extend(Region2::rect(10.0, 10.0, 20.0, 20.0).loops);
    assert_eq!(two.crossing(), None);
    // An outline that runs back over itself.
    let mut spike = square;
    spike.loops[0].verts.insert(1, Vertex::new(12.0, 0.0, 0.0));
    assert!(spike.crossing().is_some());
}

#[test]
fn a_folded_outline_is_resolved_and_grows() {
    let r = folded_bar();
    let plain = r.resolved().unwrap();
    assert_eq!(plain.crossing(), None);
    // Nothing of it is lost, and next to nothing is added.
    assert!(
        plain.area() >= 300.0 - 1e-6 && plain.area() < 300.01,
        "{}",
        plain.area()
    );
    for s in r.segs() {
        let p = s.point_at(0.5);
        let by = plain.boundary_distance(p);
        assert!(
            plain.contains(p) != Inside::Out || by <= 5.0 * TIDY,
            "{by} at {p:?}"
        );
    }
    let g = r.try_offset(3.0).unwrap();
    assert!(
        close(g.area(), 300.0 + 80.0 * 3.0 + 9.0 * PI, 0.05),
        "{}",
        g.area()
    );
}
