// SPDX-License-Identifier: MIT OR Apache-2.0

//! The stock an indexed Setup carries on from another at a different
//! angle (#55, D08 §7, CH-15): turned into its frame, never less than the
//! material left, and exact enough that the second Setup does not rough
//! again the faces the first one cut.

use fluut_core::SimSettings;
use fluut_core::fluut_sim::Quiet;
use fluut_core::{JobState, NodeId, Session, Targets};
use fluut_path::{Motion, ToolpathResult};
use std::path::{Path, PathBuf};

/// The `flipside` part on the 4-axis router: a block roughed from the top
/// at 0° (`r1`), then rest roughed from another side (`r2`, from
/// `based_on = s1`) at `angle` degrees.
const PROJECT: &str = r#"format  = "fluut.project/1"
name    = "Two sides"
units   = "mm"
machine = "shop/router-4x@1"

[[geometry]]
id   = "g1"
path = "flipside.step"
kind = "step"

  [[geometry.body]]
  id   = "b-1142"
  name = "two_sided"

[[setup]]
id          = "s1"
name        = "Top"
kind        = "indexed"
material    = "MDF"
orientation = { rotary_axis = "+X" }
index_angle = { mode = "absolute", value = 0 }
stock       = { kind = "block", margin = [5, 5, 1] }
zero        = { x = "stock_left" }

  [[setup.toolpath]]
  id   = "r1"
  name = "Rough"
  type = "pocket_3d"
  tool = "shop#flat-6"

    [setup.toolpath.passes]
    stock_to_leave = 0.5

[[setup]]
id          = "s2"
name        = "Side"
based_on    = "s1"
index_angle = { mode = "absolute", value = ANGLE }
stock       = { kind = "from_previous" }

  [[setup.toolpath]]
  id   = "r2"
  name = "Rest"
  type = "pocket_3d"
  tool = "shop#flat-6"

    [setup.toolpath.geometry]
    rest_from = "previous"

    [setup.toolpath.passes]
    stock_to_leave = 0.5
"#;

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

/// `text` as a project beside the `flipside` model, machine and tools, in
/// a folder of its own under the build's temporary folder.
fn open(name: &str, text: &str) -> Session {
    let src =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/flipside");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&src, &dir);
    let _ = std::fs::remove_file(dir.join("flipside.fluut"));
    let file = dir.join("sides.fluut");
    std::fs::write(&file, text).unwrap();
    Session::open(&file, &[]).unwrap()
}

fn two_sides(name: &str, angle: f64) -> Session {
    open(name, &PROJECT.replace("ANGLE", &angle.to_string()))
}

fn all_done(s: &mut Session) {
    let r = s.calculate(&Targets::All);
    assert!(
        r.iter()
            .all(|r| matches!(r.state, JobState::Done { .. } | JobState::Skipped)),
        "{r:?}"
    );
}

fn cut_length(r: &ToolpathResult) -> f64 {
    r.segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
        .map(|s| s.length())
        .sum()
}

/// Length of the cutting moves of `r` with the tip between `lo` and `hi`.
fn cut_between(r: &ToolpathResult, lo: f64, hi: f64) -> f64 {
    r.segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
        .filter(|s| {
            [s.start(), s.end()]
                .iter()
                .all(|p| p.is_some_and(|p| (lo..=hi).contains(&p.xyz.z())))
        })
        .map(|s| s.length())
        .sum()
}

/// The rest rough of `s2` after the rough of `s1`, and alone.
fn after_and_alone(s: &mut Session) -> (f64, f64) {
    all_done(s);
    let after = s.result("r2").unwrap();
    s.project.toolpath_mut("r1").unwrap().enabled = Some(false);
    all_done(s);
    let alone = s.result("r2").unwrap();
    s.project.toolpath_mut("r1").unwrap().enabled = Some(true);
    (cut_length(&after), cut_length(&alone))
}

fn coarse() -> SimSettings {
    SimSettings {
        error: 0.25,
        ..SimSettings::default()
    }
}

#[test]
fn a_side_setup_does_not_rough_again_the_faces_the_top_setup_cut() {
    // Turned a quarter, the side of the part the top rough cut to 0.5 mm
    // from the model (Y 25.5) is a floor of the side Setup, at its level
    // for the model's side face + 0.5 mm. The rest rough cuts no pass
    // there: the 0.01 mm the top rough's tolerance leaves is not rest.
    let mut s = two_sides("indexed-quarter-faces", 90.0);
    all_done(&mut s);
    let r2 = s.result("r2").unwrap();
    let at_face = cut_between(&r2, 25.4, 25.6);
    assert!(at_face < 1.0, "{at_face} mm cut at the face");
    let (after, alone) = after_and_alone(&mut s);
    assert!(after < 0.05 * alone, "{after} {alone}");
}

#[test]
fn rapids_of_a_side_setup_stay_out_of_the_material_left() {
    // The simulation of a Setup a quarter turn on starts from the stock
    // its parent's simulation left, so it sees every rapid that meets the
    // material really there.
    let mut s = two_sides("indexed-quarter-rapids", 90.0);
    all_done(&mut s);
    let st = coarse();
    s.simulate("s1", &st, &Quiet).unwrap();
    let r = s.simulate("s2", &st, &Quiet).unwrap();
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert!(!codes.contains(&"sim.stock.full"), "{codes:?}");
    assert!(!codes.contains(&"sim.rapid_in_stock"), "{codes:?}");
}

#[test]
fn a_flip_starts_from_exactly_the_stock_left() {
    // A half turn keeps the layers as they are, mirrored: the rest rough
    // from the bottom meets only what the top rough could not reach.
    let mut s = two_sides("indexed-flip", 180.0);
    let (after, alone) = after_and_alone(&mut s);
    assert!(after < 0.02 * alone, "{after} {alone}");
    let st = coarse();
    all_done(&mut s);
    s.simulate("s1", &st, &Quiet).unwrap();
    let r = s.simulate("s2", &st, &Quiet).unwrap();
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert!(!codes.contains(&"sim.rapid_in_stock"), "{codes:?}");
}

#[test]
fn a_setup_at_45_degrees_starts_from_the_stock_left() {
    // At an angle that is not a quarter turn the child reads the turned
    // stock itself (#106): never less than the material, and far less than
    // the block.
    let mut s = two_sides("indexed-45", 45.0);
    let (after, alone) = after_and_alone(&mut s);
    assert!(after < 0.2 * alone, "{after} {alone}");
}

/// The codes of a Setup's simulation.
fn sim_codes(r: &fluut_core::SimResult) -> Vec<&str> {
    r.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

/// The volume of material, from the rays along Z. Those along X lie in the
/// faces of a stock at 0°, so they count a row too many or too few.
fn volume(d: &fluut_core::fluut_sim::TriDexel) -> f64 {
    d.volumes()[2]
}

#[test]
fn simulate_at_any_angle_starts_from_the_stock_left() {
    // #107: the start stock of the second Setup is the first one's final
    // stock, turned, and no full block. The turned part has edges and faces
    // that lean out between two levels, and neither rough cuts into them
    // (#124), from the stock left and from the full block.
    for angle in [30.0, 45.0, 60.0] {
        let mut s = two_sides(&format!("indexed-sim-{angle}"), angle);
        all_done(&mut s);
        let st = coarse();
        let r = s.simulate("s2", &st, &Quiet).unwrap();
        let codes = sim_codes(&r);
        assert!(!codes.contains(&"sim.stock.full"), "{codes:?}");
        assert!(!codes.contains(&"sim.rapid_in_stock"), "{codes:?}");
        assert!(!codes.contains(&"sim.gouge"), "{angle}: {codes:?}");
        let parent = s.simulation("s1", &st).expect("simulated first");
        let full = volume(parent.sim.stock_initial());
        let left = volume(parent.sim.stock_final());
        let start = volume(r.sim.stock_initial());
        assert!(left < 0.9 * full, "{left} {full}");
        assert!((start - left).abs() < 0.001 * full, "{start} {left} {full}");
        // The rest is what both Setups left, not what the second alone
        // would leave.
        let rest = r.sim.rest.unwrap().off_part;
        s.project.toolpath_mut("r1").unwrap().enabled = Some(false);
        all_done(&mut s);
        let alone = s.simulate("s2", &st, &Quiet).unwrap();
        let codes = sim_codes(&alone);
        assert!(!codes.contains(&"sim.gouge"), "{angle} alone: {codes:?}");
        let alone = alone.sim.rest.unwrap().off_part;
        assert!(rest < 0.9 * alone, "{rest} {alone}");
    }
}

#[test]
fn a_chain_of_setups_simulates_from_all_their_cuts() {
    // A third Setup, 30° on from the second at 45°. Its start stock has the
    // cuts of both.
    let third = "\n[[setup]]\nid          = \"s3\"\nname        = \"Third\"\nbased_on    = \"s2\"\nindex_angle = { mode = \"absolute\", value = 75 }\nstock       = { kind = \"from_previous\" }\n";
    let text = PROJECT.replace("ANGLE", "45") + third;
    let mut s = open("indexed-sim-chain", &text);
    all_done(&mut s);
    let st = coarse();
    let r = s.simulate("s3", &st, &Quiet).unwrap();
    let before = s.simulation("s2", &st).expect("simulated first");
    let left = volume(before.sim.stock_final());
    let first = volume(before.sim.stock_initial());
    let start = volume(r.sim.stock_initial());
    assert!(left < first, "the second Setup cut: {left} {first}");
    assert!((start - left).abs() < 0.001 * first, "{start} {left}");
}

#[test]
fn turning_the_parent_makes_the_rest_of_the_child_stale() {
    // The child's stock is the parent's turned by the difference of their
    // angles, so it changes with the parent's angle even before the
    // parent has a toolpath.
    let text = PROJECT.replace("ANGLE", "90");
    let start = text.find("  [[setup.toolpath]]\n  id   = \"r1\"").unwrap();
    let end = text.find("[[setup]]\nid          = \"s2\"").unwrap();
    let text = format!("{}{}", &text[..start], &text[end..]);
    let mut s = open("indexed-parent-turned", &text);
    all_done(&mut s);
    assert!(!s.is_stale("r2"));
    let g = s.graph();
    assert!(
        g.nodes[&NodeId::Result("r2".into())]
            .deps
            .contains(&NodeId::Setup("s1".into()))
    );
    s.project.setup_mut("s1").unwrap().index_angle = Some(fluut_model::project::IndexAngle {
        mode: fluut_model::project::AngleMode::Absolute,
        value: fluut_model::params::Num::float(30.0),
    });
    assert!(s.is_stale("r2"));
    all_done(&mut s);
    assert!(!s.is_stale("r2"));
}

#[test]
fn editing_the_parents_rough_makes_the_rest_of_the_child_stale() {
    use fluut_model::params::{Num, PValue};
    let mut s = two_sides("indexed-parent-edited", 90.0);
    all_done(&mut s);
    assert!(!s.is_stale("r2"));
    s.project
        .toolpath_mut("r1")
        .unwrap()
        .params
        .set("passes.stock_to_leave", Some(PValue::Num(Num::float(1.0))))
        .unwrap();
    assert!(s.is_stale("r2"));
    let r = s.calculate(&Targets::Toolpaths(vec!["r2".into()]));
    let ids: Vec<&str> = r.iter().map(|r| r.toolpath.as_str()).collect();
    assert_eq!(ids, ["r1", "r2"]);
}

/// `PROJECT` at `angle` degrees, with the rough of `s1` at the machining
/// tolerance `parent` and the rest rough of `s2` at `child`.
fn tolerances(name: &str, angle: &str, parent: f64, child: f64) -> Session {
    let text = PROJECT.replace("ANGLE", angle);
    let mut parts = text.split("    stock_to_leave = 0.5\n");
    let (a, b, c) = (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next().unwrap(),
    );
    let line = |t: f64| format!("    stock_to_leave = 0.5\n    machining_tolerance = {t}\n");
    open(name, &format!("{a}{}{b}{}{c}", line(parent), line(child)))
}

#[test]
fn a_coarser_parent_tolerance_does_not_bring_the_face_pass_back() {
    // The rough of `s1` leaves its walls up to 0.05 mm past the tool. The
    // rest rough at 0.01 reads the stock from twice the larger of the two
    // tolerances above each level, so it still cuts no pass on the face.
    let mut s = tolerances("indexed-coarse-parent", "90", 0.05, 0.01);
    all_done(&mut s);
    let r2 = s.result("r2").unwrap();
    let at_face = cut_between(&r2, 25.4, 25.6);
    assert!(at_face < 1.0, "{at_face} mm cut at the face");
}

/// A saved result of the parent that no longer fits is shown after a
/// reopen (#109), and is never the stock its child starts from.
#[test]
fn an_out_of_date_parent_is_not_the_stock_of_its_child() {
    let mut s = two_sides("indexed-saved-stale", 90.0);
    let path = s.path.clone().unwrap();
    drop(s);
    let opts = fluut_core::OpenOptions {
        cache: true,
        ..Default::default()
    };
    s = Session::open_with(&path, &opts).unwrap();
    all_done(&mut s);
    let old = (s.result("r1").unwrap(), s.result("r2").unwrap());
    drop(s);
    // Both roughs in one replace would change both: only the parent's.
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text.replacen("stock_to_leave = 0.5", "stock_to_leave = 3.0", 1);
    std::fs::write(&path, text).unwrap();
    let mut fresh = Session::open(&path, &[]).unwrap();
    all_done(&mut fresh);

    let mut s = Session::open_with(&path, &opts).unwrap();
    assert!(s.load_results().is_empty());
    assert_eq!(*s.last_result("r1").unwrap(), *old.0);
    assert_eq!(*s.last_result("r2").unwrap(), *old.1);
    // Nor is it simulated, or the start of the child's simulation.
    for setup in ["s1", "s2"] {
        assert!(s.simulate(setup, &coarse(), &Quiet).is_err());
    }
    s.calculate(&Targets::Toolpaths(vec!["r2".into()]));
    let r2 = s.result("r2").unwrap();
    assert_eq!(*r2, *fresh.result("r2").unwrap());
    assert_ne!(*r2, *old.1, "the parent leaves more now");
    assert_eq!(*s.result("r1").unwrap(), *fresh.result("r1").unwrap());
}

#[test]
fn changing_the_parents_tolerance_makes_the_rest_of_the_child_stale() {
    use fluut_model::params::{Num, PValue};
    let mut s = tolerances("indexed-parent-tolerance", "90", 0.05, 0.01);
    all_done(&mut s);
    assert!(!s.is_stale("r2"));
    s.project
        .toolpath_mut("r1")
        .unwrap()
        .params
        .set(
            "passes.machining_tolerance",
            Some(PValue::Num(Num::float(0.02))),
        )
        .unwrap();
    assert!(s.is_stale("r2"));
}

#[test]
fn a_coarser_parent_tolerance_is_not_rest_beside_the_walls() {
    // At the same angle the 0.05 mm is a sliver along every wall, not a
    // skin on a floor. The same rough again finds nothing to cut.
    let mut s = tolerances("indexed-coarse-walls", "0", 0.05, 0.01);
    let (after, alone) = after_and_alone(&mut s);
    assert!(after < 0.01 * alone, "{after} {alone}");
}
