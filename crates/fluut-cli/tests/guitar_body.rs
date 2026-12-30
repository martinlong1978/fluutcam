// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `guitar-body` project, a large real part (#237): every toolpath in it
//! calculates with every level, and the simulation finds no gouge, no
//! collision and no rapid in stock in any Setup, but for a graze ([`GRAZE`]). A
//! toolpath that is added to the project is checked without a change here. The
//! 3D pocket is calculated once more for the whole body, for the way it goes
//! between its cuts (#245).
//!
//! Run it with
//! `cargo test --release -p fluut-cli --test guitar_body -- --ignored --nocapture`.

use fluut_core::fluut_sim::{Check, Quiet};
use fluut_core::{JobState, Session, SimSettings, Targets};
use fluut_path::Segment;
use std::path::Path;

/// How far a rapid may go into the stock at the side of the cutter, mm. A
/// link that lands beside a wall at rapid does not see what is left on it when that is
/// thinner than this (`collision.rs`, the bridges), and Simulate reports it (#244).
/// The 3D pocket leaves its walls a few micrometres thicker than the 2D
/// pockets after it.
const GRAZE: f64 = 0.02;

/// How far `p` is from the tool axis on the straight move `s`, seen from
/// above; 0 for any other move, which no graze is allowed.
fn from_axis(s: &Segment, [px, py]: [f64; 2]) -> f64 {
    let Segment::Line { a, b, .. } = s else {
        return 0.0;
    };
    if a.a.is_some() || a.b.is_some() {
        return 0.0;
    }
    let (ax, ay) = (a.xyz.x(), a.xyz.y());
    let (dx, dy) = (b.xyz.x() - ax, b.xyz.y() - ay);
    let long = dx * dx + dy * dy;
    let t = if long > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (px - ax - dx * t, py - ay - dy * t);
    (x * x + y * y).sqrt()
}

#[test]
#[ignore = "takes many minutes: run with --release"]
fn every_toolpath_calculates_and_simulates_clean() {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/guitar-body/guitar-body.fluut");
    let mut s = Session::open(&file, &[]).unwrap();
    let setups: Vec<(String, usize)> = s
        .project
        .setups
        .iter()
        .map(|x| (x.id.clone(), x.toolpaths.len()))
        .collect();
    let mut bad = Vec::new();
    let reports = s.calculate(&Targets::All);
    let rough = reports.iter().find(|r| r.toolpath == "t5").unwrap();
    let rough = rough.stats.as_ref().unwrap();
    // The faces it is for cover some 1 % of the stock (#241).
    if !(20e3..150e3).contains(&rough.cut_length) || rough.rapid_length > 4e3 {
        bad.push(format!(
            "t5: cut {} mm, rapid {} mm",
            rough.cut_length, rough.rapid_length
        ));
    }
    for r in &reports {
        let cut = r.stats.as_ref().map_or(0.0, |t| t.cut_length);
        println!("{} {:?}: cut {cut:.0} mm", r.toolpath, r.state);
        if !matches!(r.state, JobState::Done { .. }) || cut < 1.0 {
            bad.push(format!("{}: {:?}, cut {cut} mm", r.toolpath, r.state));
        }
        // Warnings are expected: the flutes of the 6 mm tool are too short
        // for the deepest pockets, for example.
        for d in &r.diagnostics {
            println!("  {}: {}", d.code, d.message);
            // A level that is left out is only a warning.
            if d.is_error() || d.code.ends_with(".section.open") {
                bad.push(format!("{}: {}: {}", r.toolpath, d.code, d.message));
            }
        }
    }
    let toolpaths: usize = setups.iter().map(|x| x.1).sum();
    assert!(toolpaths > 0 && reports.len() == toolpaths);
    for (id, _) in &setups {
        let r = s.simulate(id, &SimSettings::default(), &Quiet).unwrap();
        for d in &r.diagnostics {
            println!("{id}: {}: {}", d.code, d.message);
            // Faces that are not checked, or findings that are not listed,
            // could hide something.
            let hides = matches!(&*d.code, "sim.face.unchecked" | "sim.findings.dropped");
            if hides || d.is_error() && d.code != "sim.rapid_in_stock" {
                bad.push(format!("{id}: {}: {}", d.code, d.message));
            }
        }
        for f in &r.sim.findings {
            if f.check == Check::RapidInStock {
                let clip = &r.sim.toolpaths[f.toolpath];
                let path = s.result(&clip.id).unwrap();
                let seg = path.segments().nth(f.segment).unwrap();
                let deep = clip.tool.tool.radius - from_axis(seg, [f.position.x, f.position.y]);
                println!(
                    "{id}: {}, segment {}: rapid {deep:.4} mm into the stock (#244 up to {GRAZE})",
                    clip.id, f.segment
                );
                if deep > GRAZE {
                    bad.push(format!(
                        "{id}: {}: a rapid {deep} mm into the stock at {:?}",
                        clip.id, f.position
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The 3D pocket without a limit to faces clears round the whole body, in
/// many rooms and round many islands: 5.3 km of cuts. Ring after ring over all of them
/// took 1718 m of rapid moves in 8285 links; one room after the other takes
/// 50 m (#245).
#[test]
#[ignore = "takes minutes: run with --release"]
fn the_whole_body_is_roughed_one_place_after_the_other() {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/guitar-body");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("guitar_whole_body");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(from.join("guitar-body.step"), dir.join("guitar-body.step")).unwrap();
    let text = std::fs::read_to_string(from.join("guitar-body.fluut")).unwrap();
    let (before, after) = text.split_once("    drive_faces = ").unwrap();
    let (faces, after) = after.split_once('\n').unwrap();
    assert!(before.ends_with("\"fluut/starter#ball-6\"\n\n    [setup.toolpath.geometry]\n"));
    assert!(faces.contains("f-12019.67"));
    let file = dir.join("guitar-body.fluut");
    std::fs::write(
        &file,
        format!("{before}    drive_faces = [{{ body = \"b-12019\" }}]\n{after}"),
    )
    .unwrap();
    let mut s = Session::open(&file, &[]).unwrap();
    let r = s.calculate(&Targets::Toolpaths(vec!["t5".into()]));
    let stats = r[0].stats.as_ref().unwrap();
    println!(
        "cut {:.0} mm, rapid {:.0} mm",
        stats.cut_length, stats.rapid_length
    );
    assert!(stats.cut_length > 5e6, "{} mm", stats.cut_length);
    assert!(stats.rapid_length < 60e3, "{} mm", stats.rapid_length);
}
