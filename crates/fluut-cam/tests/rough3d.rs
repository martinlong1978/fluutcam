// SPDX-License-Identifier: MIT OR Apache-2.0

//! 3-D roughing (D15b §4, D09 §4.1–§4.2): `pocket_3d` and `optimised_load_3d` on
//! the pocket block and the ridge.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::SetupGeometry;
use fluut_cam::region::{Inside, Region2};
use fluut_cam::section::Sectioner;
use fluut_cam::stock::LayeredStock;
use fluut_geom::Point2;
use support::cam::*;
use support::prisms::{Prism, Prisms};
use support::step;

fn block_stock() -> Stock {
    Stock::new([0.0, 0.0, 0.0], [80.0, 60.0, 20.0])
}

/// The ridge (crest at Z 15.36) in a stock 1 mm higher and 5 mm wider.
fn ridge_stock() -> Stock {
    Stock::new([-5.0, -5.0, 0.0], [65.0, 45.0, 16.5]).model(0.0, 15.36)
}

/// Every cut point keeps `clear` (R + stock to leave, less a little) from
/// the section of the part at its Z.
fn assert_clear_of_part(g: &SetupGeometry, r: &Generated, clear: f64) {
    let s = Sectioner::new(g, 0.01).unwrap();
    let mut cache: Vec<(f64, Region2)> = Vec::new();
    for seg in cuts(r) {
        for l in fluut_path::linearize(seg, 0.01) {
            for p in [start(&l), end(&l)] {
                let z = p.z();
                let i = match cache.iter().position(|(k, _)| *k == z) {
                    Some(i) => i,
                    None => {
                        let reg = s.section(z + 1e-4).unwrap().region;
                        cache.push((z, reg.offset(clear - 0.01)));
                        cache.len() - 1
                    }
                };
                assert_eq!(
                    cache[i].1.contains(xy(p)),
                    Inside::Out,
                    "cut point {p:?} is inside the part grown by {clear}"
                );
            }
        }
    }
}

fn cut_length(r: &Generated) -> f64 {
    cuts(r).iter().map(|s| s.length()).sum()
}

#[test]
fn pocket_3d_levels_with_flats() {
    let g = load(&step::pocket_block([0.0; 3]));
    // Even levels every 5 from 20, plus the floor at 12; nothing to cut
    // below the floor.
    let t = tp("pocket_3d", "f6", "[passes]\nstep_down = 5\n");
    let r = run(&g, &t, block_stock());
    assert_eq!(cut_levels(&r), vec![15.0, 12.0]);
    assert_clear_of_part(&g, &r, 3.0);
    // Without flat detection the floor is missed.
    let t = tp(
        "pocket_3d",
        "f6",
        "[passes]\nstep_down = 5\nflat_detection = false\n",
    );
    assert_eq!(cut_levels(&run(&g, &t, block_stock())), vec![15.0]);
    // Axial stock to leave lifts the flat level.
    let t = tp(
        "pocket_3d",
        "f6",
        "[passes]\nstep_down = 5\nstock_to_leave = 0.5\nstock_to_leave_axial = 0.25\n",
    );
    let r = run(&g, &t, block_stock());
    assert_eq!(cut_levels(&r), vec![15.0, 12.25]);
    assert_clear_of_part(&g, &r, 3.5);
}

/// The messages about material that the tool cannot reach.
fn unreachable(kind: &str, r: &Generated) -> Vec<String> {
    let code = format!("cam.{kind}.region.unreachable");
    let own = r.diagnostics.iter().filter(|d| d.code == code);
    own.map(|d| d.message.clone()).collect()
}

/// Both 3-D roughing types name material that they leave, and where (#183).
#[test]
fn a_gap_narrower_than_the_tool_is_named() {
    let g = load(&step::pocket_block([0.0; 3]));
    for (kind, load) in [
        ("pocket_3d", ""),
        ("optimised_load_3d", "optimal_load = 2\n"),
    ] {
        // A 20 mm tool cannot pass beside the island (15 mm gaps).
        let at = |tool: &str, more: &str| {
            let t = tp(
                kind,
                tool,
                &format!("{more}[passes]\nstep_down = 8\n{load}"),
            );
            unreachable(kind, &run(&g, &t, block_stock()))
        };
        let m = at("f20", "");
        assert_eq!(m.len(), 1, "{kind}: {m:?}");
        // The place is in the pocket, in material that is not the part.
        let place = m[0].split("the first at (").nth(1).unwrap();
        let p: Vec<f64> = place
            .split(')')
            .next()
            .unwrap()
            .split(", ")
            .map(|v| v.parse().unwrap())
            .collect();
        let section = Sectioner::new(&g, 0.01)
            .unwrap()
            .section(p[2] + 1e-3)
            .unwrap();
        let q = Point2::new(p[0], p[1]);
        assert_eq!(section.region.contains(q), Inside::Out, "{kind}: {}", m[0]);
        assert!((0.0..80.0).contains(&p[0]) && (0.0..60.0).contains(&p[1]));
        // A tool that fits has no message.
        assert_eq!(at("f6", ""), [""; 0], "{kind}");
    }
}

/// With stock to leave, the last level looks for the part below its own
/// bottom, where there is none: the part itself is not material that is left.
#[test]
fn the_part_is_not_named_with_stock_to_leave() {
    let g = load(&step::pocket_block([0.0; 3]));
    let wide = Stock::new([-10.0, -10.0, 0.0], [90.0, 70.0, 20.0]).model(0.0, 20.0);
    for (kind, load) in [
        ("pocket_3d", ""),
        ("optimised_load_3d", "optimal_load = 2\n"),
    ] {
        let more = "stock_to_leave = 0.5\nstock_to_leave_axial = 0.5\nstep_down = 8\n";
        let t = tp(kind, "f6", &format!("[passes]\n{more}{load}"));
        let m = unreachable(kind, &run(&g, &t, wide));
        assert_eq!(m, [""; 0], "{kind}");
    }
}

/// What lies outside the boundary is not asked for, so it is not named.
#[test]
fn material_outside_the_boundary_is_not_named() {
    let mut g = load(&step::pocket_block([0.0; 3]));
    // Inside the pocket, left of the island.
    let (x0, y0, x1, y1) = (11.0, 12.0, 30.0, 48.0);
    let ring = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
    g.bodies
        .extend(wire(&ring.map(|p| [p[0], p[1], 20.0])).bodies);
    let limit = "[geometry]\nboundary = { curves = [{ body = \"b-w\" }] }\n";
    for (kind, load) in [
        ("pocket_3d", ""),
        ("optimised_load_3d", "optimal_load = 2\n"),
    ] {
        let at = |tool: &str| {
            let t = tp(
                kind,
                tool,
                &format!("{limit}[passes]\nstep_down = 8\n{load}"),
            );
            unreachable(kind, &run(&g, &t, block_stock()))
        };
        assert_eq!(at("f6"), [""; 0], "{kind}");
        // A tool wider than the area inside it leaves all of that.
        assert_eq!(at("f20").len(), 1, "{kind}");
    }
}

#[test]
fn optimised_load_3d_on_a_curved_top() {
    let g = load(&step::ridge([0.0; 3]));
    let t = tp(
        "optimised_load_3d",
        "f6",
        "[passes]\noptimal_load = 1.5\nstep_down = 3\nstock_to_leave = 0.3\n",
    );
    let r = run(&g, &t, ridge_stock());
    // Down the curved top, then around the walls inside the wider stock.
    let levels = cut_levels(&r);
    assert_eq!(levels.last(), Some(&0.0), "{levels:?}");
    assert_clear_of_part(&g, &r, 3.3);
}

#[test]
fn optimised_load_3d_fine_levels_cut_less() {
    let g = load(&step::ridge([0.0; 3]));
    let coarse = tp(
        "optimised_load_3d",
        "f6",
        "[passes]\noptimal_load = 1.5\nstep_down = 4\n",
    );
    let fine = tp(
        "optimised_load_3d",
        "f6",
        "[passes]\noptimal_load = 1.5\nstep_down = 4\nfine_step_down = 1\n",
    );
    let a = run(&g, &coarse, ridge_stock());
    let b = run(&g, &fine, ridge_stock());
    let (la, lb) = (cut_levels(&a), cut_levels(&b));
    assert!(lb.len() > la.len(), "{la:?} {lb:?}");
    assert_clear_of_part(&g, &b, 3.0);
    // A fine level clears only steps, so it cuts much less than a main one.
    let at = |r: &Generated, z: f64| -> f64 {
        cuts(r)
            .iter()
            .filter(|s| (end(s).z() - z).abs() < 1e-9)
            .map(|s| s.length())
            .sum()
    };
    let fine_z: Vec<f64> = lb.iter().filter(|z| !la.contains(z)).copied().collect();
    let main_cut = at(&b, la[0]);
    for z in fine_z {
        assert!(at(&b, z) < main_cut, "{z}: {} {main_cut}", at(&b, z));
    }
}

#[test]
fn optimised_load_3d_clears_the_ridge() {
    // What cannot be cleared, and its message, are in `optimised_pocket.rs`.
    let g = load(&step::ridge([0.0; 3]));
    let t = tp(
        "optimised_load_3d",
        "f6",
        "[passes]\noptimal_load = 1.5\nstep_down = 4\n",
    );
    let r = run(&g, &t, ridge_stock());
    assert!(
        !codes(&r).contains(&"cam.optimised_load_3d.incomplete".into()),
        "{:?}",
        codes(&r)
    );
}

#[test]
fn rest_after_roughing_cuts_little() {
    let g = load(&step::pocket_block([0.0; 3]));
    let first = tp("pocket_3d", "f6", "[passes]\nstep_down = 4\n");
    let a = run(&g, &first, block_stock());
    let st = after(&LayeredStock::planar(&block_stock().aabb()), &a, "f6");
    let again = tp(
        "pocket_3d",
        "f6",
        "[geometry]\nrest_from = \"previous\"\n[passes]\nstep_down = 4\n",
    );
    let b = run_rest(&g, &again, block_stock(), &st);
    assert!(
        cut_length(&b) < 0.05 * cut_length(&a),
        "{} {}",
        cut_length(&b),
        cut_length(&a)
    );
    // A 6 mm rest after a 20 mm roughing cuts the gaps by the island.
    let big = tp("pocket_3d", "f20", "[passes]\nstep_down = 8\n");
    let st = after(
        &LayeredStock::planar(&block_stock().aabb()),
        &run(&g, &big, block_stock()),
        "f20",
    );
    let rest = tp(
        "optimised_load_3d",
        "f6",
        "[geometry]\nrest_from = \"previous\"\n[passes]\noptimal_load = 1.5\nstep_down = 8\n",
    );
    let c = run_rest(&g, &rest, block_stock(), &st);
    let near = |p: Point2| {
        cuts(&c)
            .iter()
            .flat_map(|s| fluut_path::linearize(s, 0.01))
            .map(|s| xy(start(&s)).distance(p).min(xy(end(&s)).distance(p)))
            .fold(f64::INFINITY, f64::min)
    };
    assert!(near(Point2::new(40.0, 17.5)) < 3.0);
    assert!(near(Point2::new(20.0, 30.0)) > 4.0);
}

#[test]
fn optimised_load_3d_on_the_dome() {
    // Once panicked in `cavalier_contours` (an offset slice ending on a
    // vertex; docs/plan/2026-11-03-cavalier-panic.md).
    let g = load(&step::dome([0.0; 3]));
    let t = tp(
        "optimised_load_3d",
        "f6",
        "[passes]\nstep_down = 4\nstock_to_leave = 0.5\n",
    );
    let r = run(&g, &t, Stock::new([-5.0, -5.0, 0.0], [85.0, 65.0, 29.0]));
    assert!(!cuts(&r).is_empty());
    assert_clear_of_part(&g, &r, 3.5);
}

#[test]
fn levels_whose_section_does_not_close_are_cut_as_the_one_below() {
    // The boss's shell is open, so its levels cannot be sectioned; the
    // levels through the block still are, and are cut (#43). Above them only
    // what they cut too is cut (#208, `open_levels.rs`).
    let g = load(&step::open_boss());
    let stock = Stock::new([-10.0, -10.0, 0.0], [90.0, 70.0, 20.0]);
    for kind in ["pocket_3d", "optimised_load_3d"] {
        let t = tp(kind, "f6", "[passes]\nstep_down = 5\n");
        let r = run(&g, &t, stock);
        let levels = cut_levels(&r);
        assert!(levels.contains(&5.0), "{kind}: {levels:?}");
        let mut from = 20.0;
        for z in levels {
            assert!(from - z < 5.0 + 1e-6, "{kind}: {from} to {z}");
            from = z;
        }
        let code = format!("cam.{kind}.section.open");
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == code)
            .unwrap_or_else(|| panic!("{kind}: {:?}", codes(&r)));
        assert!(d.message.contains("Z 15.000"), "{}", d.message);
        // The block is the part's outline at every height.
        for s in cuts(&r) {
            for l in fluut_path::linearize(s, 0.01) {
                let p = end(&l);
                let (x, y) = (p.x(), p.y());
                let out = libm::hypot((x - 80.0).max(-x).max(0.0), (y - 60.0).max(-y).max(0.0));
                assert!(out > 2.98, "{kind}: {p:?}");
            }
        }
    }
}

/// Rooms with walls all round are cut one after the other on a level, each
/// time the nearest that is left, and the next level begins in the room where
/// the last one ended (#245).
#[test]
fn the_nearest_room_is_cut_next() {
    let (nx, ny, room, wall) = (4, 3, 20.0, 4.0);
    let pitch = room + wall;
    let (w, d) = (f64::from(nx) * pitch + wall, f64::from(ny) * pitch + wall);
    let along = |n: i32| (0..=n).map(move |k| f64::from(k) * pitch + 0.5 * wall);
    let mut walls: Vec<Prism> = (along(nx))
        .map(|x| Prism::block([x, 0.5 * d], wall, d, 0.0, 20.0))
        .collect();
    walls.extend(along(ny).map(|y| Prism::block([0.5 * w, y], w, wall, 0.0, 20.0)));
    let g = Prisms(walls).geometry();
    let stock = Stock::new([0.0, 0.0, 0.0], [w, d, 20.0]);
    for (kind, passes) in [
        ("pocket_3d", "step_down = 5"),
        ("optimised_load_3d", "step_down = 5\noptimal_load = 1.5"),
    ] {
        let t = tp(kind, "f6", &format!("[passes]\n{passes}\n"));
        let r = run(&g, &t, stock);
        // The rooms in the order in which they are cut.
        let mut rooms: Vec<(f64, [i32; 2])> = Vec::new();
        for s in cuts(&r) {
            let p = end(s);
            let at = [p.x(), p.y()].map(|v| (v / pitch) as i32);
            let new = (rooms.last()).is_none_or(|l| l.1 != at || (l.0 - p.z()).abs() > 1e-6);
            let flat = (start(s).z() - p.z()).abs() < 1e-9;
            if new && flat {
                rooms.push((p.z(), at));
            }
        }
        let levels = cut_levels(&r).len();
        assert_eq!(rooms.len(), levels * 12, "{kind}: {rooms:?}");
        let mut far = 0;
        for q in rooms.windows(2) {
            let by = |k: usize| (q[1].1[k] - q[0].1[k]).abs();
            let steps = by(0).max(by(1));
            if q[0].0 == q[1].0 {
                far += i32::from(steps > 1);
            } else {
                assert_eq!(steps, 0, "{kind}: a level begins in another room: {q:?}");
            }
        }
        // Always the nearest can leave a room out that is then far away.
        assert!(far <= levels as i32, "{kind}: {far} long ways: {rooms:?}");
    }
}
