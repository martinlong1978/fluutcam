// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pass along the wall of `pocket_2d` with its allowance, the order of
//! the pockets, the start depth, and what the tools of a plan leave in the
//! corners (D19 §4.3).

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::SetupGeometry;
use fluut_cam::stock::LayeredStock;
use fluut_cam::strategy::{Reach, pocket_left};
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use support::cam::*;

const DEEP: &str = "[heights]\nbottom = { ref = \"stock_top\", offset = -8 }\n";

fn stock() -> Stock {
    Stock::new([-10.0, -10.0, -20.0], [110.0, 70.0, 0.0])
}

/// Closed polygons on the top of the stock, as one body.
fn drawing(loops: &[Vec<[f64; 2]>]) -> SetupGeometry {
    use fluut_cam::geometry::BodyGeom;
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

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

const ALL: &str = "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n";

fn pocket(g: &SetupGeometry, tool: &str, passes: &str) -> Generated {
    run(g, &with(tool, passes), stock())
}

fn with(tool: &str, passes: &str) -> fluut_model::project::Toolpath {
    let t = format!("{}{DEEP}[passes]\n{passes}", ALL);
    tp("pocket_2d", tool, &t)
}

/// The cut moves at `z` in order: true for one along the wall of the
/// rectangle `r`, `off` from it.
fn on_wall(g: &Generated, z: f64, r: [f64; 4], off: f64) -> Vec<bool> {
    let near = |p: Point2| {
        let d = [
            p.x() - r[0],
            r[0] + r[2] - p.x(),
            p.y() - r[1],
            r[1] + r[3] - p.y(),
        ];
        (d.iter().copied().fold(f64::INFINITY, f64::min) - off).abs() < 1e-6
    };
    cuts(g)
        .iter()
        .filter(|s| (end(s).z() - z).abs() < 1e-9 && s.length() > 1.0)
        .map(|s| {
            let (a, b) = (xy(start(s)), xy(end(s)));
            near(a) && near(b) && near(a + (b - a) * 0.5)
        })
        .collect()
}

fn nearest(g: &Generated, r: [f64; 4]) -> f64 {
    let mut least = f64::INFINITY;
    for s in cuts(g) {
        for p in [xy(start(s)), xy(end(s))] {
            for d in [
                p.x() - r[0],
                r[0] + r[2] - p.x(),
                p.y() - r[1],
                r[1] + r[3] - p.y(),
            ] {
                least = least.min(d);
            }
        }
    }
    least
}

const R: [f64; 4] = [0.0, 0.0, 60.0, 40.0];

fn one() -> SetupGeometry {
    drawing(&[rect(0.0, 0.0, 60.0, 40.0)])
}

fn first_of(v: &[bool]) -> (usize, usize) {
    let n = v.iter().filter(|x| **x).count();
    (v.iter().position(|x| *x).unwrap_or(v.len()), n)
}

/// The four sides, of which one can be in two pieces where the way round
/// starts.
fn sides(n: usize) -> bool {
    n == 4 || n == 5
}

#[test]
fn the_pass_along_the_wall_is_first_or_last_with_every_pattern() {
    let g = one();
    for pattern in ["offset", "raster"] {
        for order in ["inside_out", "outside_in"] {
            for wa in ["", "wall_allowance = 0.5\n"] {
                let base = format!(
                    "pattern = \"{pattern}\"\noffset_order = \"{order}\"\nstep_down = 4\n{wa}"
                );
                for z in [-4.0, -8.0] {
                    // A raster can have its outermost lines along the wall too.
                    let last = pocket(&g, "f6", &format!("{base}wall_pass = \"last\"\n"));
                    let v = on_wall(&last, z, R, 3.0);
                    let n = v.iter().rev().take_while(|x| **x).count();
                    assert!(n >= 4, "last {base} {z} {v:?}");
                    let first = pocket(&g, "f6", &format!("{base}wall_pass = \"first\"\n"));
                    let v = on_wall(&first, z, R, 3.0);
                    let n = v.iter().take_while(|x| **x).count();
                    assert!(n >= 4, "first {base} {z} {v:?}");
                    let len = |g: &Generated| cuts(g).iter().map(|s| s.length()).sum::<f64>();
                    assert!((len(&first) - len(&last)).abs() < 1e-6);
                    assert!(v.len() > 8);
                }
            }
        }
    }
}

#[test]
fn an_allowance_without_a_place_for_the_pass_puts_it_last() {
    let g = one();
    let a = pocket(&g, "f6", "step_down = 4\nwall_allowance = 0.5\n");
    let b = "step_down = 4\nwall_allowance = 0.5\nwall_pass = \"last\"\n";
    assert_eq!(a.result, pocket(&g, "f6", b).result);
}

#[test]
fn the_other_passes_leave_the_allowance() {
    let g = one();
    for pattern in ["offset", "raster"] {
        let p = format!("pattern = \"{pattern}\"\nstep_down = 8\nwall_allowance = 0.5\n");
        let r = pocket(&g, "f6", &p);
        let v = on_wall(&r, -8.0, R, 3.0);
        let (at, _) = first_of(&v);
        // All before those keep 3.5 mm off.
        let near = cuts(&r)
            .iter()
            .filter(|s| s.length() > 1.0)
            .take(at)
            .map(|s| {
                let p = [xy(start(s)), xy(end(s))];
                p.iter()
                    .map(|p| p.x().min(60.0 - p.x()).min(p.y()).min(40.0 - p.y()))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(f64::INFINITY, f64::min);
        assert!((near - 3.5).abs() < 1e-6, "{pattern} {near}");
    }
}

#[test]
fn no_pass_along_the_wall_leaves_it_and_says_so() {
    let g = one();
    let r = pocket(
        &g,
        "f6",
        "step_down = 8\nwall_allowance = 0.5\nwall_pass = \"none\"\n",
    );
    assert!((nearest(&r, R) - 3.5).abs() < 1e-6);
    assert!(codes(&r).contains(&"cam.pocket_2d.wall_left".to_owned()));
    let raster = "step_down = 8\npattern = \"raster\"\nwall_pass = \"none\"\n";
    let r = pocket(&g, "f6", raster);
    let along = cuts(&r)
        .iter()
        .filter(|s| (end(s).x() - start(s).x()).abs() < 1e-9 && s.length() > 5.0)
        .count();
    assert_eq!(along, 0);
    assert!(codes(&r).contains(&"cam.pocket_2d.wall_left".to_owned()));
    let plain = pocket(&g, "f6", "step_down = 8\n");
    assert!(!codes(&plain).contains(&"cam.pocket_2d.wall_left".to_owned()));
}

#[test]
fn the_wall_pass_of_a_rest_toolpath_goes_all_the_way_round() {
    let g = one();
    let big = pocket(
        &g,
        "f20",
        "step_down = 8\nstock_to_leave = 0.5\nstock_to_leave_axial = 0\n",
    );
    let st = after(&LayeredStock::planar(&stock().aabb()), &big, "f20");
    let t = tp(
        "pocket_2d",
        "f6",
        &format!(
            "{}rest_from = \"previous\"\n{DEEP}[passes]\nstep_down = 4\nwall_allowance = 0.5\n",
            ALL
        ),
    );
    let r = run_rest(&g, &t, stock(), &st);
    for z in [-4.0, -8.0] {
        let v = on_wall(&r, z, R, 3.0);
        assert!(sides(v.iter().filter(|x| **x).count()), "{v:?}");
    }
    // The allowance is not rest material: only the corners are cleared, and
    // the way round is 4 long sides on each level.
    let mid = cuts(&r)
        .iter()
        .flat_map(|s| fluut_path::linearize(s, 0.01))
        .filter(|s| {
            let p = xy(end(s));
            (15.0..45.0).contains(&p.x()) && p.y() > 3.1 && p.y() < 36.9
        })
        .count();
    assert_eq!(mid, 0);
}

#[test]
fn the_shortest_order_goes_to_the_nearest_pocket_next() {
    // Drawn far, near, far, near.
    let xs = [0.0, 80.0, 20.0, 60.0, 40.0];
    let loops: Vec<_> = xs.iter().map(|x| rect(*x, 0.0, 12.0, 12.0)).collect();
    let g = drawing(&loops);
    let visits = |r: &Generated| {
        let mut v: Vec<i64> = cuts(r)
            .iter()
            .map(|s| (end(s).x() / 20.0).floor() as i64)
            .collect();
        v.dedup();
        v
    };
    let run = |more: &str, link: &str| {
        let t = format!("{}{DEEP}[passes]\nstep_down = 4\n{more}{link}", ALL);
        super_run(&g, &t)
    };
    let as_drawn = run("", "");
    assert_eq!(visits(&as_drawn)[..5], [0, 4, 1, 3, 2]);
    let short = run("pocket_order = \"shortest\"\n", "");
    assert_eq!(visits(&short), [0, 1, 2, 3, 4, 3, 2, 1, 0]);
    let by_area = "[linking]\norder = \"by_area\"\n";
    let short = run("pocket_order = \"shortest\"\n", by_area);
    assert_eq!(visits(&short), [0, 1, 2, 3, 4]);
    // The same passes in another order.
    let len = |r: &Generated| cuts(r).iter().map(|s| s.length()).sum::<f64>();
    assert!((len(&short) - len(&as_drawn)).abs() < 1e-6);
}

fn super_run(g: &SetupGeometry, groups: &str) -> Generated {
    run(g, &tp("pocket_2d", "f6", groups), stock())
}

#[test]
fn material_above_the_start_depth_is_said() {
    let g = one();
    let low = format!(
        "{}[heights]\ntop = {{ ref = \"stock_top\", offset = -3 }}\nbottom = {{ ref = \
         \"stock_top\", offset = -8 }}\n[passes]\nstep_down = 5\n",
        ALL
    );
    let low = tp("pocket_2d", "f6", &low);
    let code = "cam.pocket_2d.start_not_cleared".to_owned();
    let whole = LayeredStock::planar(&stock().aabb());
    assert!(codes(&run_rest(&g, &low, stock(), &whole)).contains(&code));
    // A pocket of the same shape to the start depth took it away.
    let up = tp(
        "pocket_2d",
        "f6",
        &format!(
            "{}[heights]\nbottom = {{ ref = \"stock_top\", offset = -3 }}\n[passes]\nstep_down = \
             3\n",
            ALL
        ),
    );
    let st = after(&whole, &run_rest(&g, &up, stock(), &whole), "f6");
    assert!(!codes(&run_rest(&g, &low, stock(), &st)).contains(&code));
    // A thin layer on the walls, as roughing leaves it, is no news: up to a
    // tenth of the tool. More is.
    for (leave, said) in [(0.5, false), (0.8, true)] {
        let up = tp(
            "pocket_2d",
            "f6",
            &format!(
                "{}[heights]\nbottom = {{ ref = \"stock_top\", offset = -3 }}\n[passes]\n\
                 step_down = 3\nstock_to_leave = {leave}\nstock_to_leave_axial = 0\n",
                ALL
            ),
        );
        let st = after(&whole, &run_rest(&g, &up, stock(), &whole), "f6");
        let c = codes(&run_rest(&g, &low, stock(), &st));
        assert_eq!(c.contains(&code), said, "{leave} mm on the walls");
    }
    // A slot hardly wider than the tool has no middle beside such a layer.
    let slot = drawing(&[rect(0.0, 0.0, 60.0, 6.4)]);
    assert!(codes(&run_rest(&slot, &low, stock(), &whole)).contains(&code));
    // From the top there is nothing to say.
    let r = run_rest(&g, &with("f6", "step_down = 4\n"), stock(), &whole);
    assert!(!codes(&r).contains(&code));
}

/// What tools of these radii leave of `g`, with the message.
fn left(g: &SetupGeometry, radii: &[f64], more: &str) -> Vec<(String, String)> {
    (left_at(g, radii, more).into_iter())
        .map(|d| (d.code, d.message))
        .collect()
}

fn left_at(g: &SetupGeometry, radii: &[f64], more: &str) -> Vec<Diagnostic> {
    let t = with("f3", &format!("step_down = 8\n{more}"));
    let reach: Vec<Reach> = (radii.iter())
        .map(|r| Reach {
            radius: *r,
            leave: 0.0,
        })
        .collect();
    let tool = tool("f3");
    let input = input_of(g, &t, &tool, stock(), None);
    pocket_left(&input, &reach)
}

fn area_of(m: &str) -> f64 {
    m.split(' ').next().unwrap().parse().unwrap()
}

#[test]
fn square_corners_are_left_with_their_size() {
    let g = one();
    let v = left(&g, &[6.0, 1.5], "");
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].0, "cam.pocket_2d.left");
    assert!(v[0].1.contains("in 4 places"), "{}", v[0].1);
    // Four times r²(1 − π/4).
    let want = 4.0 * 1.5 * 1.5 * (1.0 - std::f64::consts::FRAC_PI_4);
    assert!((area_of(&v[0].1) - want).abs() < 0.02, "{} {want}", v[0].1);
    // All the places, for the window: each in a corner, on the floor.
    let places = left_at(&g, &[6.0, 1.5], "").remove(0).marks.places;
    assert_eq!(places.len(), 4);
    for c in [[0.0, 0.0], [60.0, 0.0], [0.0, 40.0], [60.0, 40.0]] {
        let near = |p: &&[f64; 3]| (p[0] - c[0]).abs() < 1.0 && (p[1] - c[1]).abs() < 1.0;
        assert_eq!(places.iter().filter(near).count(), 1, "{c:?} {places:?}");
    }
    assert!(places.iter().all(|p| p[2] == -8.0), "{places:?}");
}

fn polygon(c: [f64; 2], r: f64, n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let (s, k) = libm::sincos(std::f64::consts::TAU * i as f64 / n as f64);
            [c[0] + r * k, c[1] + r * s]
        })
        .collect()
}

#[test]
fn a_round_corner_that_the_tool_fits_is_not_left() {
    let circle = wire_circle(30.0, 20.0, 0.0, 1.51);
    assert_eq!(left(&circle, &[1.5], ""), []);
    // Such a hole is not cut at all.
    let circle = wire_circle(30.0, 20.0, 0.0, 1.5);
    assert_eq!(left(&circle, &[1.5], "").len(), 1);
    let circle = wire_circle(30.0, 20.0, 0.0, 10.0);
    assert_eq!(left(&circle, &[1.5], ""), []);
    assert_eq!(left(&circle, &[6.0, 1.5], ""), []);
    // Facets as fine as the tolerance, 0.01 mm.
    for r in [2.0, 10.0, 25.0] {
        let n = (std::f64::consts::PI / libm::sqrt(2.0 * 0.01 / r)).ceil() as usize;
        let g = drawing(&[polygon([30.0, 30.0], r, n)]);
        let v = left(&g, &[1.5], "machining_tolerance = 0.01\n");
        assert_eq!(v, [], "{r} {n}");
    }
    // Eight sides are corners.
    let g = drawing(&[polygon([30.0, 30.0], 20.0, 8)]);
    let v = left(&g, &[6.0], "machining_tolerance = 0.01\n");
    assert!(v[0].1.contains("in 8 places"), "{v:?}");
}

#[test]
fn a_neck_that_no_tool_enters_is_left() {
    // Two rooms with a passage of 2 mm between them.
    let g = drawing(&[vec![
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 9.0],
        [30.0, 9.0],
        [30.0, 0.0],
        [50.0, 0.0],
        [50.0, 20.0],
        [30.0, 20.0],
        [30.0, 11.0],
        [20.0, 11.0],
        [20.0, 20.0],
        [0.0, 20.0],
    ]]);
    let v = left(&g, &[1.5], "");
    assert!(v[0].1.contains("in 9 places"), "{v:?}");
    let v = left(&g, &[1.5, 0.9], "");
    assert!(v[0].1.contains("in 8 places"), "{v:?}");
}

#[test]
fn what_another_toolpath_took_is_not_left() {
    let g = one();
    let whole = LayeredStock::planar(&stock().aabb());
    let small = run_rest(&g, &with("f6", "step_down = 8\n"), stock(), &whole);
    let st = after(&whole, &small, "f6");
    let t = with("f20", "step_down = 8\n");
    let tl = tool("f20");
    let reach = [Reach {
        radius: 10.0,
        leave: 0.0,
    }];
    let places = |st: Option<&LayeredStock>| {
        let input = input_of(&g, &t, &tl, stock(), st);
        pocket_left(&input, &reach)
    };
    let all = area_of(&places(Some(&whole))[0].message);
    let less = area_of(&places(Some(&st))[0].message);
    let corner = |r: f64| 4.0 * r * r * (1.0 - std::f64::consts::FRAC_PI_4);
    assert!((all - corner(10.0)).abs() < 0.2, "{all}");
    assert!((less - corner(3.0)).abs() < 0.2, "{less}");
}

/// What a round tool of radius `r` leaves in a corner of `t` radians.
fn corner(r: f64, t: f64) -> f64 {
    r * r * (1.0 / libm::tan(0.5 * t) - 0.5 * (std::f64::consts::PI - t))
}

/// A parallelogram with a corner of `deg`, its sides 40 mm apart.
fn slanted(deg: f64) -> Vec<[f64; 2]> {
    let t = deg.to_radians();
    let dx = 40.0 / libm::tan(t);
    let l = 40.0 / libm::sin(t);
    vec![[0.0, 0.0], [l, 0.0], [l + dx, 40.0], [dx, 40.0]]
}

/// The measurement asked for in D19 §12: the size in the message against
/// the size by hand, and against the stock that is worked out from the
/// finished passes.
#[test]
fn the_size_of_what_is_left_is_right_for_every_corner() {
    let mut worst = [0.0f64; 2];
    for deg in [35.0, 45.0, 60.0, 75.0, 90.0] {
        for r in [1.5, 3.0] {
            let g = drawing(&[slanted(deg)]);
            let t = f64::to_radians(deg);
            let want = 2.0 * (corner(r, t) + corner(r, std::f64::consts::PI - t));
            let v = left(&g, &[r], "");
            let got = area_of(&v[0].1);
            assert!(v[0].1.contains("in 4 places"), "{deg} {r}: {}", v[0].1);
            worst[0] = worst[0].max((got - want).abs() / want);
            // The same from the stock after the pocket is cut.
            let name = if r == 1.5 { "f3" } else { "f6" };
            let big = Stock::new([-10.0, -10.0, -20.0], [140.0, 70.0, 0.0]);
            let whole = LayeredStock::planar(&big.aabb());
            let cut = run_rest(&g, &with(name, "step_down = 8\n"), big, &whole);
            let st = after(&whole, &cut, name);
            let pts: Vec<(f64, f64)> = slanted(deg).iter().map(|p| (p[0], p[1])).collect();
            let inside = fluut_cam::Region2::polygon(&pts);
            let there = st.between(-7.9, 0.0).intersect(&inside).area();
            println!("{deg}° r {r}: by hand {want:.3}, message {got:.3}, stock {there:.3} mm²");
            worst[1] = worst[1].max((there - want).abs() / want);
        }
    }
    println!(
        "at most {:.2} % and {:.2} % off",
        100.0 * worst[0],
        100.0 * worst[1]
    );
    assert!(worst[0] < 0.01, "{worst:?}");
}

#[test]
fn a_place_smaller_than_the_tolerance_is_not_told() {
    // At 150 degrees a tool of 3 mm stands 0.05 mm off the corner.
    let g = drawing(&[polygon([30.0, 30.0], 20.0, 12)]);
    let v = left(&g, &[1.5], "machining_tolerance = 0.01\n");
    assert!(v[0].1.contains("in 12 places"), "{v:?}");
    let v = left(&g, &[1.5], "machining_tolerance = 0.03\n");
    assert_eq!(v, []);
}
