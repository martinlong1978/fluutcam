// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `guitar-body` project, a large real part (#237): every toolpath in it
//! calculates, and the simulation finds nothing wrong in any Setup. A
//! toolpath that is added to the project is checked without a change here.
//!
//! Run it with
//! `cargo test --release -p fluut-cli --test guitar_body -- --ignored --nocapture`.

use fluut_core::fluut_sim::Quiet;
use fluut_core::{JobState, Session, SimSettings, Targets};
use std::path::Path;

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
            if d.is_error() {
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
            // Faces that are not checked could hide a cut into them.
            if d.is_error() || d.code.starts_with("sim.") {
                bad.push(format!("{id}: {}: {}", d.code, d.message));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
