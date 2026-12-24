// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rapids at a clearance or retract height that was typed below the material
//! (#177): they go over the material, and a warning says so.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_cam::region::Region2;
use fluut_cam::stock::LayeredStock;
use fluut_path::Motion;
use support::cam::{Stock, codes, load, moves, run, run_rest, tp};
use support::step::{Profile, Writer};

const RETRACT: &str = "cam.linking.retract.raised";
const CLEARANCE: &str = "cam.linking.clearance.raised";

fn block() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0])
}

/// A block of 60 × 40 × 20 mm with two round pockets of 12 mm, 10 mm deep:
/// faces 4 to 7 are their walls, 8 and 9 their floors.
fn part() -> SetupGeometry {
    let mut w = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let two = [
        Profile::circle(12.0, 20.0, 6.0),
        Profile::circle(48.0, 20.0, 6.0),
    ];
    w.walls(&outer, 0.0, 20.0, true);
    for p in &two {
        w.walls(p, 10.0, 20.0, false);
    }
    for p in &two {
        w.cap(p, &[], 10.0, true);
    }
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, &two, 20.0, true);
    let mut g = load(&w.finish("part"));
    g.bodies[0].id = "b-1".into();
    g
}

fn picks(faces: &[u32]) -> String {
    let list: Vec<String> = (faces.iter())
        .map(|&f| format!("{{ face = \"{}\" }}", face_id("b-1", f)))
        .collect();
    format!("[geometry]\ndrive_faces = [{}]\n", list.join(", "))
}

/// Heights in mm from the stock top.
fn heights(clearance: f64, retract: f64, feed: f64, top: f64) -> String {
    let one = |n: &str, z: f64| format!("{n} = {{ ref = \"stock_top\", offset = {z:?} }}\n");
    format!(
        "[heights]\n{}{}{}{}",
        one("clearance", clearance),
        one("retract", retract),
        one("feed", feed),
        one("top", top)
    )
}

/// The lowest Z of the rapids that go sideways.
fn lowest(r: &Generated) -> f64 {
    let ends = |s: &&fluut_path::Segment| (s.start().unwrap().xyz, s.end().unwrap().xyz);
    [Motion::Rapid, Motion::Retract]
        .iter()
        .flat_map(|m| moves(r, *m))
        .map(|s| ends(&s))
        .filter(|(a, b)| (a.x() - b.x()).abs() + (a.y() - b.y()).abs() > 1e-9)
        .map(|(a, b)| a.z().min(b.z()))
        .fold(f64::INFINITY, f64::min)
}

fn start_and_end(r: &Generated) -> [f64; 2] {
    let all: Vec<_> = r.result.segments().collect();
    [
        all[0].start().unwrap().xyz.z(),
        all[all.len() - 1].end().unwrap().xyz.z(),
    ]
}

/// `[type, tool, picks and own values]` of toolpaths that go from one pocket
/// to the other.
fn over_both() -> Vec<[String; 3]> {
    let row = |a: &str, b: &str, c: String| [a.into(), b.into(), c];
    let full = "[linking]\nretract = \"full\"\n";
    vec![
        row("pocket_2d", "f6", format!("{}{full}", picks(&[8, 9]))),
        row("bore", "f6", format!("{}{full}", picks(&[4, 5, 6, 7]))),
        row("drill", "d5", picks(&[4, 5, 6, 7])),
        row("contour", "f6", format!("{}{full}", picks(&[4, 5, 6, 7]))),
        row("parallel", "f6", format!("{}{full}", picks(&[8, 9]))),
    ]
}

#[test]
fn a_low_retract_height_is_raised_with_a_warning() {
    let g = part();
    for [kind, tool, own] in over_both() {
        let t = tp(
            &kind,
            &tool,
            &format!("{own}{}", heights(10.0, -6.0, -7.0, -8.0)),
        );
        let r = run(&g, &t, block());
        // The stock top and the safety distance of 2 mm by default.
        assert!(lowest(&r) >= 21.0, "{kind}: {}", lowest(&r));
        let said: Vec<_> = (r.diagnostics.iter().filter(|d| d.code == RETRACT)).collect();
        assert_eq!(said.len(), 1, "{kind}: {:?}", codes(&r));
        assert!(said[0].message.contains("Z 14.000"), "{}", said[0].message);
        assert!(!codes(&r).contains(&CLEARANCE.into()));
        // As typed where that is above the material.
        let t = tp(
            &kind,
            &tool,
            &format!("{own}{}", heights(10.0, 1.5, 1.0, 0.0)),
        );
        let r = run(&g, &t, block());
        assert!(!codes(&r).contains(&RETRACT.into()), "{kind}");
    }
}

#[test]
fn where_the_material_is_gone_a_low_retract_height_stays() {
    let g = part();
    let mut stock = LayeredStock::planar(&block().aabb());
    stock.remove_swept(11.0, &Region2::rect(-1.0, -1.0, 61.0, 41.0));
    for [kind, tool, own] in over_both() {
        // The walls of the part end where the material does.
        if kind == "contour" || kind == "parallel" {
            continue;
        }
        let t = tp(
            &kind,
            &tool,
            &format!("{own}{}", heights(10.0, -6.0, -7.0, -9.0)),
        );
        let r = run_rest(&g, &t, block(), &stock);
        assert!(
            !codes(&r).contains(&RETRACT.into()),
            "{kind}: {:?}",
            codes(&r)
        );
        assert_eq!(lowest(&r), 14.0, "{kind}");
    }
}

#[test]
fn a_low_clearance_height_is_raised_with_a_warning() {
    let g = part();
    for [kind, tool, own] in over_both() {
        let t = tp(
            &kind,
            &tool,
            &format!("{own}{}", heights(-5.0, -6.0, -7.0, -8.0)),
        );
        let r = run(&g, &t, block());
        assert!(
            codes(&r).contains(&CLEARANCE.into()),
            "{kind}: {:?}",
            codes(&r)
        );
        let [a, b] = start_and_end(&r);
        assert!(a > 20.5 && b > 20.5, "{kind}: {a} {b}");
        // Over what is left of the stock it stays as typed.
        let mut stock = LayeredStock::planar(&block().aabb());
        stock.remove_swept(11.0, &Region2::rect(-1.0, -1.0, 61.0, 41.0));
        let r = run_rest(&g, &t, block(), &stock);
        assert!(!codes(&r).contains(&CLEARANCE.into()), "{kind}");
        assert_eq!(start_and_end(&r), [15.0, 15.0], "{kind}");
    }
}
