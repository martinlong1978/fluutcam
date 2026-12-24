//! 3-D roughing where the section of the part does not close at some levels
//! (#208): no level may go through more than one step down of the stock that
//! still stands, measured on the stock.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::SetupGeometry;
use support::audit::{Columns, Shape, loads};
use support::cam::*;
use support::step::{Profile, Writer};

/// A block of 40 x 30 x 10 mm with a boss of 12 x 10 x 10 mm on it. A side
/// of the boss is missing between the heights of `boss_gap`, and one of the
/// block up to the height of `block_gap`.
fn part(boss_gap: Option<(f64, f64)>, block_gap: Option<f64>) -> SetupGeometry {
    let block = Profile::rect(0.0, 0.0, 40.0, 30.0);
    let boss = Profile::rect(14.0, 10.0, 26.0, 20.0);
    let mut w = Writer::new([0.0; 3]);
    let mut walls = |p: &Profile, z0: f64, z1: f64, open: bool| {
        if z1 > z0 {
            w.walls(p, z0, z1, true);
            if open {
                w.drop_last_face();
            }
        }
    };
    let low = block_gap.unwrap_or(0.0);
    walls(&block, 0.0, low, true);
    walls(&block, low, 10.0, false);
    let (a, b) = boss_gap.unwrap_or((15.0, 15.0));
    walls(&boss, 10.0, a, false);
    walls(&boss, a, b, true);
    walls(&boss, b, 20.0, false);
    w.cap(&block, &[], 0.0, false);
    w.cap(&block, std::slice::from_ref(&boss), 10.0, true);
    w.cap(&boss, &[], 20.0, true);
    let mut g = load(&w.finish("part"));
    g.bodies[0].id = "b-1".into();
    g
}

/// Both types of 3-D roughing on `g`, which have to keep to `step`. Gives
/// the levels each cuts and what its message says.
fn rough(g: &SetupGeometry, step: f64) -> Vec<(Vec<f64>, String)> {
    let stock = Stock::new([-6.0, -6.0, 0.0], [46.0, 36.0, 20.0]);
    ["pocket_3d", "optimised_load_3d"]
        .into_iter()
        .map(|kind| {
            let t = tp(kind, "f6", &format!("[passes]\nstep_down = {step}\n"));
            let r = run(g, &t, stock);
            let mut left = Columns::block(stock.min, stock.max, 0.5);
            for (w, _) in loads(&r, &Shape::of(&tool("f6")), &mut left, step) {
                assert!(
                    w.deep < step + 0.02,
                    "{kind}: {:.3} mm deep, {:?} at {:.2?}; {:?}",
                    w.deep,
                    w.motion,
                    w.tip,
                    messages(&r)
                );
            }
            // Nothing of the part is cut.
            for (k, top) in left.top.iter().enumerate() {
                let [x, y] = left.at(k);
                let part = match () {
                    () if (14.1..25.9).contains(&x) && (10.1..19.9).contains(&y) => 20.0,
                    () if (0.1..39.9).contains(&x) && (0.1..29.9).contains(&y) => 10.0,
                    () => 0.0,
                };
                assert!(*top > part - 0.02, "{kind}: {top} at {x}, {y}");
            }
            let code = format!("cam.{kind}.section.open");
            let d = r.diagnostics.iter().find(|d| d.code == code);
            (
                cut_levels(&r),
                d.map_or(String::new(), |d| d.message.clone()),
            )
        })
        .collect()
}

fn messages(r: &Generated) -> Vec<&String> {
    r.diagnostics.iter().map(|d| &d.message).collect()
}

/// Whether `levels` has one at `z`.
fn has(levels: &[f64], z: f64) -> bool {
    levels.iter().any(|l| (l - z).abs() < 1e-6)
}

#[test]
fn a_level_that_does_not_close_is_cut_a_little_higher_and_lower() {
    for (levels, told) in rough(&part(Some((14.5, 15.5)), None), 5.0) {
        for z in [15.625, 14.375, 10.0, 5.0, 0.0] {
            assert!(has(&levels, z), "{z}: {levels:?}");
        }
        assert!(!has(&levels, 15.0), "{levels:?}");
        assert!(told.contains("Z 15.000"), "{told}");
        assert!(told.contains("Z 15.625, 14.375"), "{told}");
    }
}

#[test]
fn several_levels_that_do_not_close_are_cut_as_the_next_one_that_does() {
    for (levels, told) in rough(&part(Some((10.5, 18.5)), None), 2.5) {
        assert!(has(&levels, 10.0) && has(&levels, 0.0), "{levels:?}");
        for z in levels.windows(2) {
            assert!(z[0] - z[1] < 2.5 + 1e-6, "{levels:?}");
        }
        assert!(told.contains("Z 17.500, 15.000, 12.500"), "{told}");
        assert!(told.contains("the level at Z 10.000"), "{told}");
    }
}

#[test]
fn below_the_last_level_that_closes_nothing_is_cut() {
    for (levels, told) in rough(&part(None, Some(9.0)), 4.0) {
        assert!(has(&levels, 10.0), "{levels:?}");
        assert!(levels.iter().all(|&z| z >= 9.0), "{levels:?}");
        assert!(told.contains("nothing is cut below Z "), "{told}");
    }
}
