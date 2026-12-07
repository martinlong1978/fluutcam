// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the holder check leaves moves out, the tool crosses each gap only
//! as high as the whole tool needs over the model and the stock (#92): a
//! dense finishing toolpath with a short holder on the `dome` sample takes
//! far less time than with every gap crossed at the clearance height, and
//! Simulate finds nothing wrong with it.

use fluut_core::fluut_sim::Check;
use fluut_core::{JobState, Session, SimSettings, Targets};
use fluut_path::{Motion, PassKind};
use std::path::{Path, PathBuf};

/// The `dome` sample, in a folder `name` of its own, with a third tool (`ball-6h`,
/// the 6 mm ball 8 mm out of a Ø30 holder) and a parallel finishing toolpath
/// with it at the given tolerance and stepover after the waterline and the
/// flats; the other finishing toolpaths are left out.
fn dome_dense(name: &str, tolerance: f64, stepover: f64) -> Session {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/dome");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&src, &dir);
    let lib = dir.join("tools/shop.toml");
    let mut tools = std::fs::read_to_string(&lib).unwrap();
    tools.push_str(
        "\n[[tool]]\nid = \"ball-6h\"\nname = \"6 mm ball, short holder\"\nnumber = 3\n\
         shape = \"ball\"\ndiameter = 6.0\nflute_length = 30\noverall_length = 8\n\
         holder = { diameter = 30, length = 40 }\n\n  [[tool.preset]]\n  material = \"MDF\"\n\
         rpm = 18000\n  feed = 2500\n  plunge = 600\n  stepover = 1.0\n",
    );
    std::fs::write(&lib, tools).unwrap();
    let file = dir.join("dome.fluut");
    let text = std::fs::read_to_string(&file).unwrap();
    let cut = text.find("  [[setup.toolpath]]\n  id   = \"t3\"").unwrap();
    let text = format!(
        "{}  [[setup.toolpath]]\n  id   = \"d1\"\n  name = \"Dense parallel\"\n  \
         type = \"parallel\"\n  tool = \"shop#ball-6h\"\n\n    [setup.toolpath.passes]\n    \
         machining_tolerance = {tolerance}\n    stepover            = {stepover}\n",
        &text[..cut]
    );
    std::fs::write(&file, text).unwrap();
    Session::open(&file, &[]).unwrap()
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

#[test]
fn a_dense_trimmed_toolpath_crosses_its_gaps_low() {
    let mut s = dome_dense("holder-bridges", 0.02, 0.5);
    let reports = s.calculate(&Targets::All);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.state, JobState::Done { .. })),
        "{reports:?}"
    );
    let d1 = reports.iter().find(|r| r.toolpath == "d1").unwrap();
    assert!(
        d1.diagnostics
            .iter()
            .any(|d| d.code == "cam.collision.trimmed"),
        "{:?}",
        d1.diagnostics
    );
    // Heavily trimmed: hundreds of gaps, most crossed below the clearance.
    let r = s.result("d1").unwrap();
    let top = r.stats().bounds.max.z();
    let mut across = Vec::new();
    let mut high = 0;
    let mut i = 0;
    for p in r.passes() {
        for seg in &p.segments {
            if p.kind == PassKind::Link
                && seg.motion().is_some_and(|m| m.motion == Motion::Rapid)
                && let (Some(a), Some(b)) = (seg.start(), seg.end())
                && a.xyz.z() == b.xyz.z()
            {
                if a.xyz.z() < top {
                    across.push(i);
                } else {
                    high += 1;
                }
            }
            i += 1;
        }
    }
    let low = across.len();
    assert!(low > 200, "{low} low, {high} at the top");
    assert!(low > 10 * high, "{low} low, {high} at the top");
    // With every gap crossed at the clearance height it took 10:54 (654 s);
    // without the holder, cutting everything, 4:24.
    let t = s.time_estimate("d1").unwrap();
    assert!(t < 300.0, "{t} s");
    // Simulate: no move across a gap meets anything, and nothing in the
    // Setup gouges or rapids through material.
    let sim = s
        .simulate(
            "s1",
            &SimSettings {
                error: 0.25,
                ..SimSettings::default()
            },
            &fluut_core::fluut_sim::Quiet,
        )
        .unwrap();
    let d1 = sim.sim.toolpaths.len() - 1;
    let bad: Vec<_> = sim
        .sim
        .findings
        .iter()
        .filter(|f| {
            matches!(f.check, Check::Gouge | Check::RapidInStock)
                || (f.toolpath == d1 && across.contains(&f.segment))
        })
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// The dense toolpath of UAT-TP-50. Where its trimmed cuts end on the flat
/// round the dome the holder is level with the stock's top, within the
/// tolerance of the collision check: no finding in Simulate (#96).
#[test]
fn simulate_accepts_the_holder_touches_the_collision_check_accepts() {
    let mut s = dome_dense("holder-touches", 0.005, 0.1);
    let reports = s.calculate(&Targets::All);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.state, JobState::Done { .. })),
        "{reports:?}"
    );
    let sim = s
        .simulate("s1", &SimSettings::default(), &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let holder: Vec<_> = sim
        .sim
        .findings
        .iter()
        .filter(|f| f.check == Check::Holder)
        .collect();
    assert!(
        holder.is_empty(),
        "{} holder findings, the first {:?}",
        holder.len(),
        holder.first()
    );
}
