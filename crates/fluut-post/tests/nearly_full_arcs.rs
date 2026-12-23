// SPDX-License-Identifier: MIT OR Apache-2.0

//! An arc whose ends are close together, a turn of nearly 360 degrees, must
//! not move when its numbers are rounded (#130). Its centre is put on the
//! bisector of the rounded ends (D10 §4.4), and the closer the ends, the
//! further rounding turns that bisector: 0.0005 mm of rounding over ends
//! 0.002 mm apart moved a 5 mm circle by more than 1 mm.

use fluut_geom::{Point3, UnitVec3};
use fluut_model::DefRef;
use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult};
use fluut_post::builtin::builtin_store;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{CompiledPost, Post, Provenance, post, resolve_post};
use std::sync::Arc;

const R: f64 = 5.0;

fn word(line: &str, letter: char) -> Option<f64> {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(letter))
        .map(|v| v.parse().unwrap())
}

/// Posts one arc of `sweep` degrees from angle `start` about (10, 7), and
/// returns how far the circles written for it are from that circle, mm.
fn strays(id: &str, inch: bool, start: f64, sweep: f64) -> f64 {
    let mut store = builtin_store();
    let mixins = if inch {
        "mixins = ['fluut/mixin/inch@1']"
    } else {
        ""
    };
    store
        .insert_toml(&format!(
            "id = 'test/arc'\nversion = '1.0'\nextends = '{id}@1'\n{mixins}"
        ))
        .unwrap();
    let r = resolve_post(&store, &DefRef::parse("test/arc").unwrap(), None).unwrap();
    let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
    let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, "test/arc"));

    let (centre, z) = (Point3::new(10.00037, 7.00021, -1.0), -1.0);
    let (a0, sw) = (start.to_radians(), sweep.to_radians());
    let on = |a: f64| {
        AxisPos::xyz(Point3::new(
            centre.x() + R * libm::cos(a),
            centre.y() + R * libm::sin(a),
            z,
        ))
    };
    let arc = Segment::Arc {
        a: on(a0),
        b: on(a0 + sw),
        centre,
        normal: UnitVec3::Z,
        sweep: sw,
        m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01),
    };
    let mut tp = job.setups[0].toolpaths[0].clone();
    tp.result = Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, vec![arc])]).unwrap());
    job.setups.truncate(1);
    job.setups[0].toolpaths = vec![tp];
    let out = post(&job, &cp).unwrap();

    let unit = if inch { 25.4 } else { 1.0 };
    let (mut x, mut y) = (0.0, 0.0);
    let (mut worst, mut arcs): (f64, usize) = (0.0, 0);
    for line in out.files[0].lines().filter(|l| !l.starts_with('(')) {
        if let (Some(i), Some(j)) = (word(line, 'I'), word(line, 'J')) {
            let c = [(x + i) * unit, (y + j) * unit];
            let off = libm::hypot(c[0] - centre.x(), c[1] - centre.y());
            let radius = libm::hypot(i, j) * unit;
            worst = worst.max(off + (radius - R).abs());
            arcs += 1;
        }
        x = word(line, 'X').unwrap_or(x);
        y = word(line, 'Y').unwrap_or(y);
    }
    // Where the ends round to one point the arc is written as lines, which
    // follow the circle by themselves.
    let lines = out.files[0]
        .lines()
        .filter(|l| l.starts_with("G1 "))
        .count();
    assert!(arcs > 0 || lines > 20, "no arc in {}", out.files[0]);
    worst
}

#[test]
fn a_nearly_full_turn_keeps_its_circle() {
    let mut bad = Vec::new();
    for (inch, limit) in [(false, 0.005), (true, 0.012)] {
        for id in ["fluut/linuxcnc", "fluut/grbl"] {
            for start in [0.0, 37.0, 90.0, 181.0, 263.0] {
                for sweep in [200.0, 300.0, 359.0, 359.9, 359.98, -359.0, -359.98] {
                    let off = strays(id, inch, start, sweep);
                    if off > limit {
                        bad.push(format!(
                            "{id} inch={inch} start={start} sweep={sweep}: {off:.4} mm"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} arcs stray:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
