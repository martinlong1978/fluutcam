// SPDX-License-Identifier: MIT OR Apache-2.0

//! End to end: STEP or DXF file + TOML project → G-code from the `fluut`
//! binary.
//! Golden output per reference project, translation invariance (spec 04
//! §4.12.7 (3)), and the command line's exit status.
//!
//! `FLUUT_BLESS=1` rewrites the STEP inputs (from the test writer) and the
//! golden G-code after a deliberate change; review the diff by eye.

#[path = "../../fluut-cam/tests/support/step.rs"]
mod step;

use fluut_core::{PostOptions, Session, Targets};
use fluut_path::Segment;
use std::path::{Path, PathBuf};
use std::process::Command;

fn here(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(p)
}

fn bless() -> bool {
    std::env::var_os("FLUUT_BLESS").is_some()
}

fn check_file(path: &Path, text: &str) {
    if bless() {
        std::fs::write(path, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(path)
        .unwrap_or_else(|_| panic!("{} missing: run with FLUUT_BLESS=1", path.display()));
    if want != text {
        let line = text
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "{} differs at line {}:\n  got:  {:?}\n  want: {:?}",
            path.display(),
            line + 1,
            text.lines().nth(line),
            want.lines().nth(line)
        );
    }
}

fn fluut(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_fluut"))
        .env("FLUUT_DATA_DIR", env!("CARGO_TARGET_TMPDIR"))
        .args(args)
        .output()
        .unwrap()
}

fn tmp(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn step_inputs_match_the_writer() {
    check_file(&here("projects/boss/boss.step"), &step::boss([0.0; 3]));
    check_file(
        &here("projects/block/block.step"),
        &step::pocket_block([0.0; 3]),
    );
    check_file(&here("projects/ridge/ridge.step"), &step::ridge([0.0; 3]));
    check_file(
        &here("projects/plate2d/plate2d.step"),
        &step::plate([0.0; 3]),
    );
    check_file(&here("projects/holes/holes.step"), &step::holes([0.0; 3]));
    check_file(&here("projects/dome/dome.step"), &step::dome([0.0; 3]));
    check_file(
        &here("projects/rough3d/rough3d.step"),
        &step::ridge([0.0; 3]),
    );
    check_file(&here("projects/shaft/shaft.step"), &step::shaft([0.0; 3]));
    check_file(
        &here("projects/flipside/flipside.step"),
        &step::two_sided([0.0; 3]),
    );
}

#[test]
fn projects_are_canonical() {
    for p in [
        "projects/boss/boss.fluut",
        "projects/block/block.fluut",
        "projects/ridge/ridge.fluut",
        "projects/plate/plate.fluut",
        "projects/plate2d/plate2d.fluut",
        "projects/holes/holes.fluut",
        "projects/dome/dome.fluut",
        "projects/rough3d/rough3d.fluut",
        "projects/shaft/shaft.fluut",
        "projects/flipside/flipside.fluut",
    ] {
        let text = std::fs::read_to_string(here(p)).unwrap();
        let l = fluut_model::project::read(&text).unwrap();
        assert!(l.warnings.is_empty(), "{p}: {:?}", l.warnings);
        assert_eq!(fluut_model::project::write(&l.project), text, "{p}");
    }
}

/// Posts `project` and compares with the golden file. `warnings` are the
/// codes the run must report, in order.
fn golden(project: &str, post: &str, name: &str, warnings: &[&str]) {
    golden_at(&here(project), post, name, warnings);
}

/// Copies the project folder of `project` and puts the copy on a Grbl
/// router: the project's machine with Grbl's post and one file with pauses,
/// a style Grbl can write (#80, #95); it is homed (#172). Returns the copy's project file.
fn on_grbl_machine(project: &str) -> PathBuf {
    let from = here(project);
    let stem = from.file_name().unwrap().to_owned();
    let d = tmp(&format!("grbl-{}", stem.to_string_lossy()));
    copy_dir(from.parent().unwrap(), &d);
    let text = std::fs::read_to_string(&from).unwrap();
    let line = text.lines().find(|l| l.starts_with("machine ")).unwrap();
    let machine = line.split('"').nth(1).unwrap();
    std::fs::create_dir_all(d.join("machines")).unwrap();
    std::fs::write(
        d.join("machines/grbl.machine.toml"),
        format!(
            "format = 'fluut.machine/1'\nid = 'shop/grbl-router'\nversion = '1.0'\n\
             name = 'Grbl router'\nextends = '{machine}'\npost = 'fluut/grbl@1'\n\
             homed = true\n\
             [tool_changer]\nstyle = 'pause'\n"
        ),
    )
    .unwrap();
    let text = text.replacen(line, "machine = \"shop/grbl-router@1\"", 1);
    std::fs::write(d.join(&stem), text).unwrap();
    d.join(stem)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// [`golden`] for a project file anywhere.
fn golden_at(project: &Path, post: &str, name: &str, warnings: &[&str]) {
    let out = tmp(&format!("golden-{name}")).join("out.nc");
    let o = fluut(&[
        "post",
        project.to_str().unwrap(),
        "--post",
        post,
        "-o",
        out.to_str().unwrap(),
        "--date",
        "2026-11-01",
        "--time",
        "12:00:00",
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{name}: {err}");
    let codes: Vec<&str> = err
        .lines()
        .filter_map(|l| {
            l.split_whitespace()
                .find(|w| w.starts_with("param.") || w.starts_with("cam."))
        })
        .map(|c| c.trim_end_matches(':'))
        .collect();
    assert_eq!(codes, warnings, "{name}: {err}");
    let text = std::fs::read_to_string(&out).unwrap();
    check_file(&here(&format!("golden/{name}")), &text);
}

#[test]
fn golden_contour_2d() {
    golden(
        "projects/boss/boss.fluut",
        "fluut/linuxcnc",
        "boss-linuxcnc.ngc",
        &[],
    );
}

#[test]
fn golden_pocket_2d_and_cut_out() {
    // The cut-out goes 0.2 mm into the spoilboard. The profile ramp of the
    // last level goes over the tabs.
    let w = ["param.heights.below_stock"];
    golden(
        "projects/block/block.fluut",
        "fluut/linuxcnc",
        "block-linuxcnc.ngc",
        &w,
    );
    // Grbl cannot write M6: the same project on a Grbl router.
    golden_at(
        &on_grbl_machine("projects/block/block.fluut"),
        "fluut/grbl",
        "block-grbl.gcode",
        &w,
    );
}

#[test]
fn golden_parallel() {
    golden(
        "projects/ridge/ridge.fluut",
        "fluut/linuxcnc",
        "ridge-linuxcnc.ngc",
        &[],
    );
}

#[test]
fn golden_3d_finishing() {
    // One toolpath of each 3-D finishing type (D15b §5) on the dome.
    golden(
        "projects/dome/dome.fluut",
        "fluut/linuxcnc",
        "dome-linuxcnc.ngc",
        &[],
    );
    let o = fluut(&["calc", here("projects/dome/dome.fluut").to_str().unwrap()]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        out.lines()
            .filter(|l| l.contains(": calculated; cut "))
            .count(),
        DOME.toolpaths.len(),
        "{out}"
    );
}

#[test]
fn golden_dxf_outline() {
    // DXF layers drive both 2-D types: a rounded pocket and a hole on
    // POCKET, a cut-out of lines and arcs on OUTLINE.
    golden(
        "projects/plate/plate.fluut",
        "fluut/linuxcnc",
        "plate-linuxcnc.ngc",
        &[],
    );
    let o = fluut(&["calc", here("projects/plate/plate.fluut").to_str().unwrap()]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(out.contains("t1 \"Pocket and hole\": calculated"), "{out}");
    assert!(out.contains("t2 \"Cut out\": calculated"), "{out}");
}

#[test]
fn golden_2d_types() {
    golden(
        "projects/plate2d/plate2d.fluut",
        "fluut/linuxcnc",
        "plate2d-linuxcnc.ngc",
        &[],
    );
}

#[test]
fn golden_hole_types() {
    // LinuxCNC has a native peck cycle; Grbl has no cycles, so the drill
    // toolpath is expanded into moves (D10 §5). The point of the drill goes
    // below the stock (#183).
    let w = ["param.heights.below_stock"];
    golden(
        "projects/holes/holes.fluut",
        "fluut/linuxcnc",
        "holes-linuxcnc.ngc",
        &w,
    );
    golden_at(
        &on_grbl_machine("projects/holes/holes.fluut"),
        "fluut/grbl",
        "holes-grbl.gcode",
        &["param.drill.cycle.expanded", "param.heights.below_stock"],
    );
}

#[test]
fn golden_roughing_3d() {
    // An optimised-load roughing, then a rest roughing with a smaller tool that
    // starts from the in-process stock. Some rest areas are too small for
    // the helix.
    golden(
        "projects/rough3d/rough3d.fluut",
        "fluut/linuxcnc",
        "rough3d-linuxcnc.ngc",
        &["cam.linking.ramp_fallback"],
    );
}

#[test]
fn golden_rotary() {
    // A rotary Setup posted with a project post that adds the A axis to
    // LinuxCNC; the machine has a continuous A axis.
    golden(
        "projects/shaft/shaft.fluut",
        "shop/linuxcnc-4x",
        "shaft-linuxcnc-4x.ngc",
        &[],
    );
}

#[test]
fn golden_two_sided() {
    // An indexed Setup at 0° pockets the top and half the window; a child
    // at 180° carries its stock, pockets the bottom and finishes the window
    // from the in-process stock: its rest pocket stops where the top
    // Setup broke through. The post indexes A between the Setups.
    golden(
        "projects/flipside/flipside.fluut",
        "shop/linuxcnc-4x",
        "flipside-linuxcnc-4x.ngc",
        &[],
    );
    let g = std::fs::read_to_string(here("golden/flipside-linuxcnc-4x.ngc")).unwrap();
    let a0 = g.lines().position(|l| l == "G0 A0").unwrap();
    let a180 = g.lines().position(|l| l == "G0 A180").unwrap();
    assert!(a0 < a180);
    // Before the turn the tool rises clear of the block's corners
    // (y ±30, z 9 about the axis) by the clearance offset.
    let z: f64 = g.lines().nth(a180 - 1).unwrap()["G0 Z".len()..]
        .parse()
        .unwrap();
    assert!(
        (z - (30.0f64 * 30.0 + 9.0 * 9.0).sqrt() - 10.0).abs() < 1e-3,
        "{z}"
    );
}

/// A machine whose A axis turns the part left-handed, with a clamp on a
/// digital output (#69): the program turns the part to the same side.
#[test]
fn two_sided_on_a_left_hand_axis_with_a_clamp() {
    let d = tmp("flip-left");
    for sub in ["tools", "posts", "machines"] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    for f in [
        "flipside.fluut",
        "flipside.step",
        "posts/linuxcnc-4x.post.toml",
        "tools/shop.toml",
    ] {
        std::fs::copy(here(&format!("projects/flipside/{f}")), d.join(f)).unwrap();
    }
    let m = std::fs::read_to_string(here("projects/flipside/machines/router-4x.machine.toml"))
        .unwrap()
        .replace(
            "continuous  = true",
            "continuous  = true\ndirection = \"left_hand\"\nclamp = \"M64 P0\"\nunclamp = \"M65 P0\"",
        );
    std::fs::write(d.join("machines/router-4x.machine.toml"), m).unwrap();
    let out = d.join("out.ngc");
    let o = fluut(&[
        "post",
        d.join("flipside.fluut").to_str().unwrap(),
        "--post",
        "fluut/linuxcnc-4x",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let g = std::fs::read_to_string(out).unwrap();
    let turns: Vec<&str> = g
        .lines()
        .filter(|l| {
            l.starts_with("M6") && l.contains('P') || l.contains('A') && !l.starts_with('(')
        })
        .collect();
    assert_eq!(
        turns,
        ["M65 P0", "G0 A0", "M64 P0", "M65 P0", "G0 A-180", "M64 P0"]
    );
}

/// UAT-PST-35: an indexed Setup that needs a turn is refused by a post
/// that cannot turn the part (#100); a Setup at 0° needs none.
#[test]
fn two_sided_with_a_post_that_cannot_turn_fails() {
    let out = tmp("flip-no-rotary").join("out.ngc");
    let o = fluut(&[
        "post",
        here("projects/flipside/flipside.fluut").to_str().unwrap(),
        "--post",
        "fluut/linuxcnc",
        "-o",
        out.to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(!out.exists());
    assert!(
        err.contains(
            "error post.emit: Setup \"Bottom\": cannot post: the Setup is turned to A180, and \
             the post fluut/linuxcnc has no A axis (its axes: X, Y, Z); choose a post with a \
             rotary A axis"
        ),
        "{err}"
    );
    assert!(!err.contains("Setup \"Top\""), "{err}");
}

/// `flipside` in a work folder, on its machine with the rotary axis changed
/// by `edit`, posted with a post over LinuxCNC with the mixin `mixin`:
/// the error stream, and the program if there is one.
fn flipside_with_axis(
    name: &str,
    mixin: &str,
    edit: impl Fn(String) -> String,
) -> (String, Option<String>) {
    let d = tmp(name);
    copy_dir(&here("projects/flipside"), &d);
    let m = d.join("machines/router-4x.machine.toml");
    let text = std::fs::read_to_string(&m).unwrap();
    std::fs::write(&m, edit(text)).unwrap();
    std::fs::write(
        d.join("posts/mine.post.toml"),
        format!(
            "format = 'fluut.post/1'\nid = 'shop/mine'\nversion = '1.0'\nname = 'Mine'\n\
             extends = 'fluut/linuxcnc@1'\nmixins = ['{mixin}@1']\n"
        ),
    )
    .unwrap();
    let out = d.join("out.ngc");
    let o = fluut(&[
        "post",
        d.join("flipside.fluut").to_str().unwrap(),
        "--post",
        "shop/mine",
        "-o",
        out.to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    let text = std::fs::read_to_string(out).ok();
    assert_eq!(o.status.success(), text.is_some(), "{err}");
    (err, text)
}

/// UAT-PST-68: a post with the inch mixin writes inches and says so (#88).
#[test]
fn a_post_with_the_inch_mixin_writes_inches() {
    let d = tmp("inch");
    copy_dir(&here("projects/block"), &d);
    std::fs::create_dir_all(d.join("posts")).unwrap();
    std::fs::write(
        d.join("posts/inch.post.toml"),
        "format = 'fluut.post/1'\nid = 'shop/inch'\nversion = '1.0'\nname = 'Inch'\n\
         extends = 'fluut/linuxcnc@1'\nmixins = ['fluut/mixin/inch']\n",
    )
    .unwrap();
    let run = |id: &str| {
        let out = d.join("out.ngc");
        let o = fluut(&[
            "post",
            d.join("block.fluut").to_str().unwrap(),
            "--post",
            id,
            "-o",
            out.to_str().unwrap(),
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        std::fs::read_to_string(out).unwrap()
    };
    let deepest = |g: &str| {
        g.lines()
            .flat_map(str::split_whitespace)
            .filter_map(|w| w.strip_prefix('Z')?.parse::<f64>().ok())
            .fold(0.0, f64::min)
    };
    let (mm, inch) = (run("fluut/linuxcnc"), run("shop/inch"));
    assert!(mm.contains("\nG21\n") && !mm.contains("G20"));
    assert!(inch.contains("\nG20\n") && !inch.contains("G21"));
    let (a, b) = (deepest(&mm), deepest(&inch));
    assert!(a < -1.0 && (a - b * 25.4).abs() < 0.002, "{a} mm, {b} in");
}

/// UAT-PST-67: a program of a post no one has run comes with a note that
/// asks for a report; a post that says who ran it has none (#88).
#[test]
fn an_untested_post_asks_for_a_report() {
    let d = tmp("tested");
    copy_dir(&here("projects/block"), &d);
    std::fs::create_dir_all(d.join("posts")).unwrap();
    let run = |tested: &str| {
        std::fs::write(
            d.join("posts/mine.post.toml"),
            format!(
                "format = 'fluut.post/1'\nid = 'shop/mine'\nversion = '1.0'\nname = 'Mine'\n\
                 extends = 'fluut/linuxcnc@1'\n{tested}"
            ),
        )
        .unwrap();
        let o = fluut(&[
            "post",
            d.join("block.fluut").to_str().unwrap(),
            "--post",
            "shop/mine@1",
            "-o",
            d.join("out.ngc").to_str().unwrap(),
        ]);
        let err = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(o.status.success(), "{err}");
        err
    };
    let note = "note: the post shop/mine is untested: no one has told us yet";
    assert!(run("").contains(note));
    assert!(run("[tested]\nby = 'none'").contains(note));
    // An interpreter in a test is said, and is not a run on a machine (#130).
    let err = run("[tested]\nby = 'interpreter'\nwith = 'rs274'");
    assert!(
        err.contains("note: programs of the post shop/mine pass rs274"),
        "{err}"
    );
    let err = run("[tested]\nby = 'tester'\nwith = 'LinuxCNC 2.9'");
    assert!(!err.contains("untested"), "{err}");
    // A claim that does not say what ran it is none.
    let err = run("[tested]\nby = 'tester'");
    assert!(
        err.contains("warning: post: tested.with: say what ran the programs") && err.contains(note),
        "{err}"
    );
}

/// UAT-PST-65 and 66: the program turns the axis the machine has, by its
/// name, and a post without that axis is refused (#88).
#[test]
fn the_program_turns_the_axis_the_machine_names() {
    let named = |l: &str| {
        let l = format!("name        = \"{l}\"");
        move |m: String| {
            assert!(m.contains("name        = \"A\""));
            m.replace("name        = \"A\"", &l)
        }
    };
    let turns = |g: &str, l: char| -> Vec<String> {
        g.lines()
            .filter(|x| x.starts_with(&format!("G0 {l}")))
            .map(str::to_owned)
            .collect()
    };
    for (name, l) in [("b", 'B'), ("c", 'C')] {
        let mixin = format!("fluut/mixin/rotary-{name}");
        let up = l.to_string();
        let (err, g) = flipside_with_axis(&format!("axis-{name}"), &mixin, named(&up));
        let g = g.expect(&err);
        assert_eq!(turns(&g, l), [format!("G0 {l}0"), format!("G0 {l}180")]);
        assert!(turns(&g, 'A').is_empty());
    }
    // The machine's axis is B, the post's is A.
    let (err, g) = flipside_with_axis("axis-b-on-a", "fluut/mixin/rotary-a", named("B"));
    assert!(g.is_none());
    assert!(
        err.contains(
            "Setup \"Bottom\": cannot post: the Setup is turned to B180, and the post \
             shop/mine has no B axis (its axes: X, Y, Z, A); choose a post with a rotary B axis"
        ),
        "{err}"
    );
}

/// A rotary axis along Y, or one whose name is no word letter, cannot cut a
/// rotary Setup: the program would turn another axis (#88).
#[test]
fn a_rotary_axis_that_programs_cannot_turn_stops_posting() {
    let along_y = |m: String| {
        assert!(m.contains("parallel_to = \"X\""));
        m.replace("parallel_to = \"X\"", "parallel_to = \"Y\"")
    };
    let (err, g) = flipside_with_axis("axis-y", "fluut/mixin/rotary-a", along_y);
    assert!(g.is_none());
    assert!(
        err.contains(
            "error setup.machine.rotary_axis: Setup \"Top\": cannot post: the rotary axis A of \
             the machine shop/router-4x turns about Y, and rotary Setups need one parallel to X"
        ),
        "{err}"
    );
    let fourth = |m: String| m.replace("name        = \"A\"", "name        = \"Fourth\"");
    let (err, g) = flipside_with_axis("axis-name", "fluut/mixin/rotary-a", fourth);
    assert!(g.is_none());
    assert!(err.contains("must be named A, B or C"), "{err}");
}

#[test]
fn two_sided_turn_above_the_z_travel_fails() {
    let d = tmp("flip-travel");
    for sub in ["tools", "posts", "machines"] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    for f in [
        "flipside.fluut",
        "flipside.step",
        "tools/shop.toml",
        "posts/linuxcnc-4x.post.toml",
    ] {
        std::fs::copy(here(&format!("projects/flipside/{f}")), d.join(f)).unwrap();
    }
    let m = std::fs::read_to_string(here("projects/flipside/machines/router-4x.machine.toml"))
        .unwrap()
        .replace("[spindle]", "[travel]\nz = [-100, 30]\n\n[spindle]");
    std::fs::write(d.join("machines/router-4x.machine.toml"), m).unwrap();
    let mut s = Session::open(&d.join("flipside.fluut"), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let e = s.post("shop/linuxcnc-4x", &store, &opts).unwrap_err();
    assert!(
        e.iter().any(|d| d.code == "setup.clearance.index_travel"),
        "{e:?}"
    );
}

/// A copy of `flipside` in a temporary folder: `tool_extra` goes after the
/// tool's flute length, `fixtures` (the value of a `fixtures` key) is given
/// to Setup `s1`, and the machine's Z travel ends at `top` when given.
/// Calculates and posts; returns the session, the calculation's reports and
/// the post's result.
#[allow(clippy::type_complexity)]
fn flipside_run(
    name: &str,
    tool_extra: &str,
    fixtures: Option<&str>,
    top: Option<f64>,
) -> (
    Session,
    Vec<fluut_core::JobReport>,
    Result<(fluut_post::PostOutput, Vec<fluut_core::JobReport>), Vec<fluut_model::Diagnostic>>,
) {
    let d = tmp(name);
    for sub in ["tools", "posts", "machines"] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    for f in ["flipside.step", "posts/linuxcnc-4x.post.toml"] {
        std::fs::copy(here(&format!("projects/flipside/{f}")), d.join(f)).unwrap();
    }
    let mut project = std::fs::read_to_string(here("projects/flipside/flipside.fluut")).unwrap();
    if let Some(f) = fixtures {
        let zero = "zero        = { x = \"stock_left\" }\n";
        project = project.replacen(zero, &format!("{zero}fixtures    = {f}\n"), 1);
    }
    std::fs::write(d.join("flipside.fluut"), project).unwrap();
    let t = std::fs::read_to_string(here("projects/flipside/tools/shop.toml"))
        .unwrap()
        .replace(
            "flute_length  = 25",
            &format!("flute_length  = 25\n{tool_extra}"),
        );
    std::fs::write(d.join("tools/shop.toml"), t).unwrap();
    let mut m =
        std::fs::read_to_string(here("projects/flipside/machines/router-4x.machine.toml")).unwrap();
    if let Some(top) = top {
        m = m.replace(
            "[spindle]",
            &format!("[travel]\nz = [-200, {top}]\n\n[spindle]"),
        );
    }
    std::fs::write(d.join("machines/router-4x.machine.toml"), m).unwrap();
    let mut s = Session::open(&d.join("flipside.fluut"), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let reports = s.calculate(&Targets::All);
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let posted = s.post("shop/linuxcnc-4x", &store, &opts);
    (s, reports, posted)
}

/// `flipside` with a tool of `overall_length` 60 and a holder 40 long on a
/// machine whose Z travel ends at `top`: the post's result.
fn flipside_with_travel(name: &str, top: f64) -> Result<(), Vec<fluut_model::Diagnostic>> {
    flipside_run(
        name,
        "overall_length = 60\nholder = { diameter = 20, length = 40 }",
        None,
        Some(top),
    )
    .2
    .map(|_| ())
}

#[test]
fn two_sided_turn_checks_the_spindle_gauge_line() {
    // The turn height is 41.321 (the block's corners + 10); the tool and
    // its holder reach 100 above the tip. A travel top of 80 clears the
    // tip but not the spindle.
    let e = flipside_with_travel("flip-gauge-short", 80.0).unwrap_err();
    let d = e
        .iter()
        .find(|d| d.code == "setup.clearance.index_travel")
        .unwrap_or_else(|| panic!("{e:?}"));
    assert!(d.message.contains("tool tip at Z 41.321"), "{}", d.message);
    assert!(
        d.message.contains("gauge line at Z 141.321"),
        "{}",
        d.message
    );
    assert!(d.message.contains("ends at Z 80.000"), "{}", d.message);
    // With room for the tool and holder above the turn height it posts.
    flipside_with_travel("flip-gauge-long", 150.0).unwrap();
}

#[test]
fn two_sided_invariance_along_x() {
    // Moving the part along the rotary axis, with the zero on the stock
    // end, moves nothing in the program.
    let post = |shift: f64, name: &str| -> (Session, String) {
        let d = tmp(name);
        for sub in ["tools", "posts", "machines"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        for f in [
            "flipside.fluut",
            "tools/shop.toml",
            "posts/linuxcnc-4x.post.toml",
            "machines/router-4x.machine.toml",
        ] {
            std::fs::copy(here(&format!("projects/flipside/{f}")), d.join(f)).unwrap();
        }
        std::fs::write(d.join("flipside.step"), step::two_sided([shift, 0.0, 0.0])).unwrap();
        let mut s = Session::open(&d.join("flipside.fluut"), &[]).unwrap();
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        let store = s.library.mem_store(fluut_model::library::DefKind::Post);
        let opts = PostOptions {
            date: "2026-11-01".into(),
            time: "12:00:00".into(),
            notes: String::new(),
        };
        let (out, _) = s.post("shop/linuxcnc-4x", &store, &opts).unwrap();
        (s, out.files.concat())
    };
    let (mut sa, ga) = post(0.0, "flip-a");
    let (mut sb, gb) = post(7.123457, "flip-b");
    assert_eq!(ga, gb);
    sa.calculate(&Targets::All);
    sb.calculate(&Targets::All);
    for id in ["t1", "t2", "t3", "t4"] {
        let (ra, rb) = (sa.result(id).unwrap(), sb.result(id).unwrap());
        assert_eq!(ra.segments().count(), rb.segments().count(), "{id}");
        for (p, q) in ra.segments().zip(rb.segments()) {
            for (u, v) in [(p.start(), q.start()), (p.end(), q.end())] {
                if let (Some(u), Some(v)) = (u, v) {
                    assert!(u.xyz.distance(v.xyz) <= 1e-6, "{id}");
                }
            }
        }
    }
}

/// The 4-axis post without a `manual_nc` block.
const NO_MANUAL_POST: &str = r#"format  = "fluut.post/1"
id      = "test/no-manual"
version = "1.0"
name    = "No manual NC"
extends = "shop/linuxcnc-4x@1"

[blocks.manual_nc]
lines = []
"#;

#[test]
fn manual_nc_needs_the_post_block() {
    let mut s = Session::open(&here("projects/shaft/shaft.fluut"), &[]).unwrap();
    let mut store = s.library.mem_store(fluut_model::library::DefKind::Post);
    store.insert_toml(NO_MANUAL_POST).unwrap();
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let e = s.post("test/no-manual", &store, &opts).unwrap_err();
    assert!(e.iter().any(|d| d.code == "param.manual_nc.post"), "{e:?}");
    let (out, _) = s.post("shop/linuxcnc-4x", &store, &opts).unwrap();
    let g = out.files.concat();
    // The stop comes after the roughing, before the next tool, with no tool
    // change of its own.
    let stop = g.lines().position(|l| l == "M0").unwrap();
    let t2 = g.lines().position(|l| l == "T2 M6").unwrap();
    assert!(stop < t2);
    assert_eq!(g.lines().filter(|l| l.ends_with(" M6")).count(), 2);
}

#[test]
fn rotary_invariance_along_x() {
    // Moving the part along the rotary axis, with the zero on the stock
    // end, moves nothing in the program.
    let post = |shift: f64, name: &str| -> (Session, String) {
        let d = tmp(name);
        for sub in ["tools", "posts", "machines"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        for f in [
            "shaft.fluut",
            "tools/shop.toml",
            "posts/linuxcnc-4x.post.toml",
            "machines/router-4x.machine.toml",
        ] {
            std::fs::copy(here(&format!("projects/shaft/{f}")), d.join(f)).unwrap();
        }
        std::fs::write(d.join("shaft.step"), step::shaft([0.0, 0.0, shift])).unwrap();
        let mut s = Session::open(&d.join("shaft.fluut"), &[]).unwrap();
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        let store = s.library.mem_store(fluut_model::library::DefKind::Post);
        let opts = PostOptions {
            date: "2026-11-01".into(),
            time: "12:00:00".into(),
            notes: String::new(),
        };
        let (out, _) = s.post("shop/linuxcnc-4x", &store, &opts).unwrap();
        (s, out.files.concat())
    };
    let (mut sa, ga) = post(0.0, "rot-a");
    let (mut sb, gb) = post(7.123457, "rot-b");
    assert_eq!(ga, gb);
    sa.calculate(&Targets::All);
    sb.calculate(&Targets::All);
    for id in ["t1", "t2", "t3", "t4"] {
        let (ra, rb) = (sa.result(id).unwrap(), sb.result(id).unwrap());
        for (p, q) in ra.segments().zip(rb.segments()) {
            for (u, v) in [(p.start(), q.start()), (p.end(), q.end())] {
                if let (Some(u), Some(v)) = (u, v) {
                    assert!(u.xyz.distance(v.xyz) <= 1e-6, "{id}");
                    assert_eq!(u.a, v.a, "{id}");
                }
            }
        }
    }
}

/// A post that extends `fluut/gcode` with a tap cycle.
const TAP_POST: &str = r#"format  = "fluut.post/1"
id      = "test/tap"
version = "1.0"
name    = "Tap test"
extends = "fluut/gcode@1"

[blocks.cycle_tap]
lines = ["[CYCLE_RETURN] G84 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] [F]"]
"#;

/// `holes` in a work folder `name`, with its drill toolpath tapping at
/// 0.8 mm; returns the project file.
fn holes_tapped(name: &str) -> PathBuf {
    let d = tmp(name);
    copy_dir(&here("projects/holes"), &d);
    let tools = std::fs::read_to_string(here("projects/holes/tools/shop.toml"))
        .unwrap()
        .replace(
            "shape         = \"drill\"",
            "shape         = \"drill\"\npitch         = 0.8",
        );
    std::fs::write(d.join("tools/shop.toml"), tools).unwrap();
    let text = std::fs::read_to_string(here("projects/holes/holes.fluut")).unwrap();
    let text = text
        .replace("cycle        = \"peck\"", "cycle        = \"tap\"")
        .replace("type = \"bore\"", "type = \"bore\"\n  enabled = false");
    std::fs::write(d.join("holes.fluut"), text).unwrap();
    d.join("holes.fluut")
}

/// UAT-PST-63: a refusal names the Setup and the toolpath, not the
/// toolpath's id (#115).
#[test]
fn a_post_refusal_names_the_setup_and_the_toolpath() {
    let p = holes_tapped("tap-names");
    let out = p.with_file_name("out.nc");
    let o = fluut(&[
        "post",
        p.to_str().unwrap(),
        "--post",
        "fluut/gcode",
        "-o",
        out.to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(
        err.lines().any(|l| l
            == "error [Setup \"Top\", toolpath \"Drill 5 mm\"] param.drill.tap.post: the post \
                cannot emit a tap cycle, and taps cannot be expanded"),
        "{err}"
    );
    assert!(!err.contains("[t2]"), "{err}");
    assert!(!out.exists());
}

/// UAT-PST-64: a post without canned cycles has no `cycle_return` option
/// (#115): a machine that sets it is told so, and the value is ignored.
#[test]
fn a_post_without_cycles_has_no_cycle_return_option() {
    let d = tmp("no-cycle-return");
    copy_dir(&here("projects/holes"), &d);
    let m = d.join("machines/router.machine.toml");
    let text = std::fs::read_to_string(&m).unwrap()
        + "\n[tool_changer]\nstyle = \"pause\"\n\
           [post_overrides]\n\"options.cycle_return.value\" = \"initial\"\n";
    std::fs::write(&m, text).unwrap();
    let post = |id: &str| {
        let out = d.join("out.nc");
        let o = fluut(&[
            "post",
            d.join("holes.fluut").to_str().unwrap(),
            "--post",
            id,
            "-o",
            out.to_str().unwrap(),
        ]);
        let err = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(o.status.success(), "{err}");
        err
    };
    let err = post("fluut/grbl");
    assert!(
        err.contains("option `cycle_return` is set by shop/router@1.0, but the post does not"),
        "{err}"
    );
    let err = post("fluut/linuxcnc");
    assert!(!err.contains("cycle_return"), "{err}");
}

#[test]
fn taps_feed_at_rpm_times_pitch() {
    let mut s = Session::open(&holes_tapped("tap"), &[]).unwrap();
    let mut store = fluut_post::builtin::builtin_store();
    store.insert_toml(TAP_POST).unwrap();
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (out, _) = s.post("test/tap", &store, &opts).unwrap();
    let g = out.files.concat();
    // 3000 rev/min × 0.8 mm.
    let tap = g.lines().find(|l| l.starts_with("G99 G84")).unwrap();
    assert!(tap.ends_with("F2400"), "{tap}");
    // A post without a tap cycle cannot post it.
    let e = s
        .post("fluut/gcode", &fluut_post::builtin::builtin_store(), &opts)
        .unwrap_err();
    assert!(e.iter().any(|d| d.code == "param.drill.tap.post"), "{e:?}");
    // LinuxCNC taps with G84 (#86).
    let (out, _) = s.post("fluut/linuxcnc", &store, &opts).unwrap();
    let g = out.files.concat();
    let taps: Vec<&str> = g.lines().filter(|l| l.contains("G84")).collect();
    assert!(!taps.is_empty());
    assert!(taps.iter().all(|l| l.ends_with("F2400")), "{taps:?}");
}

#[test]
fn calc_reports_each_toolpath() {
    let o = fluut(&["calc", here("projects/block/block.fluut").to_str().unwrap()]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        out.lines()
            .filter(|l| l.contains(": calculated; cut "))
            .count(),
        3,
        "{out}"
    );
    let o = fluut(&["calc", here("projects/ridge/ridge.fluut").to_str().unwrap()]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        out.lines()
            .filter(|l| l.contains(": calculated; cut "))
            .count(),
        2,
        "{out}"
    );
}

/// A toolpath with several tools has a line for each, and a message names
/// the tool (D19 §4.2).
#[test]
fn calc_shows_each_tool_of_a_list() {
    let d = tmp("tool-list");
    let from = here("projects/block");
    std::fs::create_dir_all(d.join("tools")).unwrap();
    for f in ["block.step", "tools/shop.toml"] {
        std::fs::copy(from.join(f), d.join(f)).unwrap();
    }
    let text = std::fs::read_to_string(from.join("block.fluut")).unwrap();
    let text = text.replacen("  tool = \"shop#flat-6\"\n", "", 1).replacen(
        "    stepover             = 2.4\n    step_down            = 4.0\n",
        "    tools = [{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\" }]\n",
        1,
    );
    let p = d.join("block.fluut");
    std::fs::write(&p, text).unwrap();
    let o = fluut(&["calc", p.to_str().unwrap()]);
    let out = String::from_utf8_lossy(&o.stdout);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    for (id, tool) in [("t1~1", "12 mm flat"), ("t1~2", "6 mm flat")] {
        let line = out
            .lines()
            .find(|l| l.starts_with(&format!("{id} \"Pocket, ")));
        let line = line.unwrap_or_else(|| panic!("{out}"));
        assert!(line.contains(tool), "{line}");
        assert!(line.contains(": calculated; cut ") && line.contains(", time "));
    }
    let left = err.lines().find(|l| l.contains("cam.pocket_2d.left"));
    let left = left.unwrap_or_else(|| panic!("{err}"));
    assert!(left.contains("toolpath \"Pocket, 6 mm flat"), "{left}");
    let o = fluut(&[
        "post",
        p.to_str().unwrap(),
        "-o",
        d.join("p.nc").to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let g = std::fs::read_to_string(d.join("p.nc")).unwrap();
    assert!(
        g.contains("Pocket, 12 mm flat") && g.contains("Pocket, 6 mm flat"),
        "{g}"
    );
}

/// A V-carving with a tool for its flat areas has a line for each, and the V
/// tool comes last (D19 §4.5). A tool that fits nowhere has nothing in the
/// program, and the V tool clears the flat areas alone.
#[test]
fn a_v_carving_has_a_line_for_each_of_its_tools() {
    let d = tmp("v-carving-tools");
    let from = here("projects/vcarve");
    std::fs::create_dir_all(d.join("tools")).unwrap();
    std::fs::copy(from.join("vcarve.dxf"), d.join("vcarve.dxf")).unwrap();
    // Its V tool has the number of the starter tool that clears.
    let tools = std::fs::read_to_string(from.join("tools/shop.toml")).unwrap();
    let own = "number         = 1\n";
    assert!(tools.contains(own));
    let tools = tools.replace(own, "number         = 7\n");
    std::fs::write(d.join("tools/shop.toml"), tools).unwrap();
    let text = std::fs::read_to_string(from.join("vcarve.fluut")).unwrap();
    let p = d.join("vcarve.fluut");
    let picks = "drive_curves = [{ body = \"b-g1.1\" }]\n";
    let deep = "    max_depth         = 2\n";
    assert!(text.contains(picks) && text.contains(deep));
    let flat = format!("{deep}    flat_tools = [{{ tool = \"fluut/starter#flat-6\" }}]\n");
    let border = format!("{picks}    border = {{ distance = 8 }}\n");
    for (raised, mills) in [(true, 1), (false, 0)] {
        let mut text = text.replacen(deep, &flat, 1);
        if raised {
            text = text.replacen(picks, &border, 1);
        }
        std::fs::write(&p, text).unwrap();
        let o = fluut(&["calc", p.to_str().unwrap()]);
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let lines: Vec<&str> = (out.lines())
            .filter(|l| l.contains(": calculated; cut "))
            .collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert!(lines[0].starts_with("t1~1 ") && lines[0].contains("6 mm flat"));
        assert!(lines[1].starts_with("t1~2 "), "{out}");
        let nc = d.join("v.nc");
        let o = fluut(&["post", p.to_str().unwrap(), "-o", nc.to_str().unwrap()]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let g = std::fs::read_to_string(&nc).unwrap();
        let changes = g.lines().filter(|l| l.contains("M6")).count();
        assert_eq!(changes, mills + 1, "{g}");
    }
}

#[test]
fn calc_prints_times_and_sim_verifies() {
    let o = fluut(&["calc", here("projects/boss/boss.fluut").to_str().unwrap()]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        out.contains("t1 \"Profile outside\": calculated; cut "),
        "{out}"
    );
    assert!(out.contains(", time 0:"), "{out}");
    let o = fluut(&["sim", here("projects/boss/boss.fluut").to_str().unwrap()]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(out.contains("s1 \"Top\": simulated at 0.2 mm"), "{out}");
}

/// Simulation errors a reference project may report, with the reason:
/// `(project, toolpath, code, reason)`. Anything else fails
/// `reference_projects_simulate_clean`.
const ALLOWED_FINDINGS: &[(&str, &str, &str, &str)] = &[
    (
        "plate2d",
        "Score around the pocket",
        "sim.gouge",
        "the score line is cut 0.8 mm into the model's top face by design",
    ),
    (
        "plate2d",
        "Chamfer outer edge",
        "sim.gouge",
        "the chamfer is cut into the model's sharp outer edge by design",
    ),
];

#[test]
fn reference_projects_simulate_clean() {
    // Every reference project through the simulation's checks: rapids in
    // stock, gouges, holder and shank collisions. The default 0.2 mm rays:
    // the optimised-load pocket of `plate2d` once cut 0.15 mm into its island,
    // which 0.5 mm rays miss. One thread per project.
    let projects = [
        "boss", "block", "ridge", "plate", "plate2d", "holes", "dome", "rough3d", "shaft",
        "vcarve", "flipside",
    ];
    let outputs: Vec<(&str, String)> = std::thread::scope(|sc| {
        let hs: Vec<_> = projects
            .iter()
            .map(|&p| {
                sc.spawn(move || {
                    let path = here(&format!("projects/{p}/{p}.fluut"));
                    let o = fluut(&["sim", path.to_str().unwrap()]);
                    (p, String::from_utf8_lossy(&o.stderr).into_owned())
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut unexpected = Vec::new();
    for (p, err) in outputs {
        // `error [Setup "Top", toolpath "Score"] code: message` or
        // `error code: message` (#115).
        for l in err.lines().filter(|l| l.starts_with("error ")) {
            let rest = &l["error ".len()..];
            let (tp, rest) = match rest.strip_prefix('[') {
                Some(r) => r.split_once("] ").unwrap(),
                None => ("", rest),
            };
            let tp = tp
                .split_once("toolpath \"")
                .map_or(tp, |(_, t)| t.trim_end_matches('"'));
            let code = rest.split(':').next().unwrap();
            if !ALLOWED_FINDINGS
                .iter()
                .any(|a| (a.0, a.1, a.2) == (p, tp, code))
            {
                unexpected.push(format!("{p}: {l}"));
            }
        }
    }
    assert!(unexpected.is_empty(), "{}", unexpected.join("\n"));
}

/// Without `--post` the project's post is used: the one chosen in it, else
/// its machine's (#69). `--post` wins.
#[test]
fn the_post_comes_from_the_project_then_its_machine() {
    let d = tmp("post-default");
    copy_dir(&here("projects/block"), &d);
    let file = d.join("block.fluut");
    let out = d.join("out.nc");
    let run = |extra: &[&str]| {
        let mut args = vec!["post", file.to_str().unwrap(), "-o", out.to_str().unwrap()];
        args.extend(extra);
        let o = fluut(&args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        (
            String::from_utf8_lossy(&o.stdout).into_owned(),
            std::fs::read_to_string(&out).unwrap(),
        )
    };
    let (said, text) = run(&[]);
    assert!(
        said.contains("post fluut/gcode@1 (the machine's)"),
        "{said}"
    );
    assert!(text.contains("(Post: fluut/gcode)"), "{text}");
    let mut s = Session::open(&file, &[]).unwrap();
    s.apply(fluut_model::edit::Edit::SetPost(Some(
        "fluut/linuxcnc@1".into(),
    )))
    .unwrap();
    s.save().unwrap();
    drop(s);
    let (said, text) = run(&[]);
    assert!(
        said.contains("post fluut/linuxcnc@1 (chosen in the project)"),
        "{said}"
    );
    assert!(text.contains("(Post: fluut/linuxcnc)"), "{text}");
    let (said, text) = run(&["--post", "fluut/gcode"]);
    assert!(!said.contains("post fluut/"), "{said}");
    assert!(text.contains("(Post: fluut/gcode)"), "{text}");
}

#[test]
fn errors_and_usage() {
    let d = tmp("errors");
    let text = std::fs::read_to_string(here("projects/boss/boss.fluut"))
        .unwrap()
        .replace("shop#flat-6", "shop#flat-8");
    std::fs::write(d.join("p.fluut"), text).unwrap();
    std::fs::copy(here("projects/boss/boss.step"), d.join("boss.step")).unwrap();
    let o = fluut(&[
        "calc",
        d.join("p.fluut").to_str().unwrap(),
        "--tools",
        here("projects/boss/tools/shop.toml").to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("param.tool.missing"));
    assert_eq!(fluut(&["calc"]).status.code(), Some(2));
    assert_eq!(fluut(&["post", "x.fluut"]).status.code(), Some(2));
    assert_eq!(fluut(&["frobnicate", "x"]).status.code(), Some(2));
    assert_eq!(
        fluut(&["calc", "/nonexistent/p.fluut"]).status.code(),
        Some(1)
    );
    assert!(fluut(&["--version"]).status.success());
}

#[test]
fn an_earlier_crash_report_is_announced_once() {
    let data = tmp("crash-data");
    let reports = data.join("crashes");
    std::fs::create_dir_all(&reports).unwrap();
    std::fs::write(reports.join("crash-1-2.txt"), "report").unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_fluut"))
            .env("FLUUT_DATA_DIR", env!("CARGO_TARGET_TMPDIR"))
            .arg("calc")
            .env("FLUUT_DATA_DIR", &data)
            .output()
            .unwrap()
    };
    let first = String::from_utf8_lossy(&run().stderr).into_owned();
    assert!(first.contains("the last run crashed"), "{first}");
    assert!(first.contains("Nothing was sent"), "{first}");
    assert!(reports.join("crash-1-2.seen.txt").is_file());
    let second = String::from_utf8_lossy(&run().stderr).into_owned();
    assert!(!second.contains("crashed"), "{second}");
}

#[test]
fn version_names_the_workspace_version() {
    let o = fluut(&["--version"]);
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        format!("fluut {}", fluut_core::build_info::version_string())
    );
}

/// A reference project: its directory and STEP stem, the writer of its
/// part, the toolpaths, and the work zero (the front left stock top
/// corner) for an unshifted part.
struct Reference {
    name: &'static str,
    part: fn([f64; 3]) -> String,
    toolpaths: &'static [&'static str],
    zero: [f64; 3],
}

const BLOCK: Reference = Reference {
    name: "block",
    part: step::pocket_block,
    toolpaths: &["t1", "t2", "t3"],
    zero: [10.0, 5.0, 20.0],
};

const PLATE: Reference = Reference {
    name: "plate2d",
    part: step::plate,
    toolpaths: &["t1", "t4", "t2", "t3"],
    zero: [-5.0, -5.0, 21.0],
};

const HOLES: Reference = Reference {
    name: "holes",
    part: step::holes,
    toolpaths: &["t1", "t2"],
    zero: [0.0, 0.0, 15.0],
};

/// The stock top is 1 above the crest of the ridge (stock margin).
const RIDGE: Reference = Reference {
    name: "ridge",
    part: step::ridge,
    toolpaths: &["t1", "t2"],
    zero: [-5.0, -5.0, 16.358983848622453],
};

/// The stock top is 1 above the dome top (stock margin).
const DOME: Reference = Reference {
    name: "dome",
    part: step::dome,
    toolpaths: &["t1", "t2", "t3", "t4", "t5"],
    zero: [-5.0, -5.0, 29.0],
};

/// The ridge again, roughed in 3-D.
const ROUGH3D: Reference = Reference {
    name: "rough3d",
    part: step::ridge,
    toolpaths: &["t1", "t2"],
    zero: [-5.0, -5.0, 16.358983848622453],
};

/// The project `r` in `dir` with the model moved by `shift`, and the work
/// zero given as a point moved by the same offset when `point` is set.
fn shifted(r: &Reference, dir: &Path, shift: [f64; 3], point: bool) -> PathBuf {
    let n = r.name;
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    std::fs::write(dir.join(format!("{n}.step")), (r.part)(shift)).unwrap();
    std::fs::copy(
        here(&format!("projects/{n}/tools/shop.toml")),
        dir.join("tools/shop.toml"),
    )
    .unwrap();
    // The project's own machines, as `holes` has.
    let machines = here(&format!("projects/{n}/machines"));
    if machines.is_dir() {
        copy_dir(&machines, &dir.join("machines"));
    }
    let mut p = std::fs::read_to_string(here(&format!("projects/{n}/{n}.fluut"))).unwrap();
    if point {
        p = p.replace(
            "zero     = { method = \"stock_top_corner\", corner = \"front_left\" }",
            &format!(
                "zero     = {{ method = \"point\", at = [{:?}, {:?}, {:?}] }}",
                r.zero[0] + shift[0],
                r.zero[1] + shift[1],
                r.zero[2] + shift[2]
            ),
        );
        assert!(p.contains("\"point\""));
    }
    let path = dir.join(format!("{n}.fluut"));
    std::fs::write(&path, p).unwrap();
    path
}

fn post_text(path: &Path) -> (Session, String) {
    let mut s = Session::open(path, &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (out, _) = s
        .post(
            "fluut/linuxcnc",
            &fluut_post::builtin::builtin_store(),
            &opts,
        )
        .unwrap();
    (s, out.files.concat())
}

#[test]
fn translation_invariance() {
    // Spec 04 §4.12.7 (3): a non-round offset of model and work zero
    // together moves no toolpath coordinate by more than ε_s, and the
    // G-code is the same.
    let shift = [0.123457, -0.987651, 0.31];
    for r in [&BLOCK, &RIDGE, &PLATE, &HOLES, &DOME, &ROUGH3D] {
        for point in [true, false] {
            let n = r.name;
            let a = shifted(r, &tmp(&format!("inv-{n}-a-{point}")), [0.0; 3], point);
            let b = shifted(r, &tmp(&format!("inv-{n}-b-{point}")), shift, point);
            let (mut sa, ga) = post_text(&a);
            let (mut sb, gb) = post_text(&b);
            assert_eq!(ga, gb, "{n}: G-code differs (zero as point: {point})");
            sa.calculate(&Targets::All);
            sb.calculate(&Targets::All);
            for id in r.toolpaths {
                let (ra, rb) = (sa.result(id).unwrap(), sb.result(id).unwrap());
                let (xa, xb): (Vec<&Segment>, Vec<&Segment>) =
                    (ra.segments().collect(), rb.segments().collect());
                assert_eq!(xa.len(), xb.len(), "{n} {id}");
                let mut worst: f64 = 0.0;
                for (p, q) in xa.iter().zip(&xb) {
                    for (u, v) in [(p.start(), q.start()), (p.end(), q.end())] {
                        if let (Some(u), Some(v)) = (u, v) {
                            worst = worst.max(u.xyz.distance(v.xyz));
                        }
                    }
                }
                assert!(worst <= 1e-6, "{n} {id}: {worst}");
            }
        }
    }
}

/// Without an update key in the build the command stops before any network
/// use. (Once the maintainer adds the key, a run would use the network, so
/// the test then does nothing.)
#[test]
fn update_check_without_a_key_exits_3_and_says_so() {
    if fluut_core::update::has_key() {
        return;
    }
    let o = Command::new(env!("CARGO_BIN_EXE_fluut"))
        .arg("update-check")
        .env(
            "FLUUT_DATA_DIR",
            std::env::temp_dir().join("fluut-cli-update"),
        )
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&o.stderr).contains("no update key in this build"));
}

/// The Z of the rapid before `G0 A180` in the posted program.
fn z_before_the_second_turn(out: &fluut_post::PostOutput) -> f64 {
    let g = &out.files[0];
    let a180 = g.lines().position(|l| l == "G0 A180").unwrap();
    g.lines().nth(a180 - 1).unwrap()["G0 Z".len()..]
        .parse()
        .unwrap()
}

#[test]
fn a_chuck_bigger_than_the_part_raises_the_turn_retract() {
    // Without fixtures: the block's corners (31.321) + 10, as the golden file.
    let (_, _, posted) = flipside_run("fx_none", "", None, None);
    let z = z_before_the_second_turn(&posted.unwrap().0);
    assert!((z - 41.321).abs() < 1e-3, "{z}");
    // A chuck of radius 50 against the stock's start face: the 6 mm tool
    // reaches past the face into its X range, so the retract clears it.
    let chuck = "[{ kind = \"chuck\", diameter = 100, length = 20 }]";
    let (_, _, posted) = flipside_run("fx_chuck", "", Some(chuck), None);
    let out = posted.unwrap().0;
    let z = z_before_the_second_turn(&out);
    assert!((z - 60.0).abs() < 1e-6, "{z}");
}

/// UAT-SET-93: a clamp that stands on the table is not turned, and the tool
/// rises over its top before A turns. Both Setups are told that their
/// clearance height is below it, and no toolpath meets it.
#[test]
fn a_turn_goes_over_a_fixture_that_stands_on_the_table() {
    let clamp = "[{ kind = \"clamp\", min = [0, 60, -30], max = [90, 80, 70], turns = false }]";
    let (mut s, reports, posted) = flipside_run("fx_table", "", Some(clamp), None);
    let z = z_before_the_second_turn(&posted.unwrap().0);
    assert!((z - 80.0).abs() < 1e-6, "{z}");
    for r in &reports {
        let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains(&"cam.fixture.clearance"), "{codes:?}");
        assert!(!codes.contains(&"cam.fixture.cut"), "{codes:?}");
    }
    let st = fluut_core::SimSettings {
        error: 0.25,
        ..Default::default()
    };
    for id in ["s1", "s2"] {
        let r = s.simulate(id, &st, &fluut_core::fluut_sim::Quiet).unwrap();
        assert!(
            r.diagnostics.iter().all(|d| d.code != "sim.fixture"),
            "{:?}",
            r.diagnostics
        );
    }
}

/// A clamp above the axis is met in `s1` (A = 0). In `s2` (A = 180) it is
/// under the part when it turns, and met again when it stands still.
#[test]
fn a_fixture_that_stands_still_is_met_at_every_index_angle() {
    let st = fluut_core::SimSettings {
        error: 0.25,
        ..Default::default()
    };
    for (turns, met) in [(true, [true, false]), (false, [true, true])] {
        let clamp = format!(
            "[{{ kind = \"clamp\", min = [0, -30, 1], max = [90, 30, 9], turns = {turns} }}]"
        );
        let name = format!("fx_still_{turns}");
        let (mut s, _, _) = flipside_run(&name, "", Some(&clamp), None);
        let got = ["s1", "s2"].map(|id| {
            let r = s.simulate(id, &st, &fluut_core::fluut_sim::Quiet).unwrap();
            r.diagnostics.iter().any(|d| d.code == "sim.fixture")
        });
        assert_eq!(got, met, "turns = {turns}");
    }
}

/// Fixtures lower than the clearance height that no move between cuts
/// meets: neither the turns nor the moves rise.
#[test]
fn low_fixtures_leave_the_program_unchanged() {
    let want = flipside_run("fx_ref", "", None, None).2.unwrap().0.files;
    for (name, f) in [
        (
            "fx_small_chuck",
            "[{ kind = \"chuck\", diameter = 20, length = 20 }]",
        ),
        (
            "fx_far_clamp",
            "[{ kind = \"clamp\", min = [300, -60, -5], max = [320, 60, 5] }]",
        ),
        (
            "fx_small_tail",
            "[{ kind = \"tailstock\", diameter = 20, length = 20 }]",
        ),
    ] {
        let got = flipside_run(name, "", Some(f), None).2.unwrap().0.files;
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn a_chuck_that_reaches_the_z_travel_fails_the_post() {
    // The turn height is 60; with the tool and holder (100) above it, the
    // spindle gauge line is at 160, above a travel top of 150.
    let chuck = "[{ kind = \"chuck\", diameter = 100, length = 20 }]";
    let (_, _, posted) = flipside_run(
        "fx_chuck_travel",
        "overall_length = 60\nholder = { diameter = 20, length = 40 }",
        Some(chuck),
        Some(150.0),
    );
    let e = posted.unwrap_err();
    let d = e
        .iter()
        .find(|d| d.code == "setup.clearance.index_travel")
        .unwrap_or_else(|| panic!("{e:?}"));
    assert!(d.message.contains("tool tip at Z 60.000"), "{}", d.message);
}

fn length_warnings(reports: &[fluut_core::JobReport]) -> Vec<&fluut_model::Diagnostic> {
    reports
        .iter()
        .flat_map(|r| r.diagnostics.iter())
        .filter(|d| d.code == "cam.tool.length_missing")
        .collect()
}

#[test]
fn a_tool_without_a_length_is_warned_about_once_when_travel_needs_it() {
    // Four toolpaths use the tool; the machine has a Z travel, so the check
    // before the A turn needs the length. One warning for the tool.
    let (_, reports, posted) = flipside_run("len_missing", "", None, Some(500.0));
    let w = length_warnings(&reports);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].severity, fluut_model::Severity::Warning);
    assert!(w[0].message.contains("tool `flat-6` has no overall length"));
    assert!(w[0].message.contains("Setup `s2`"), "{}", w[0].message);
    assert!(w[0].toolpath.is_some());
    // The post reports it once too, and still posts.
    let (_, post_reports) = posted.unwrap();
    assert_eq!(length_warnings(&post_reports).len(), 1);
    // With the length set there is none.
    let (_, reports, posted) = flipside_run("len_set", "overall_length = 60", None, Some(500.0));
    assert!(length_warnings(&reports).is_empty());
    assert!(length_warnings(&posted.unwrap().1).is_empty());
    // Without a travel limit nothing needs the length.
    let (_, reports, _) = flipside_run("len_no_travel", "", None, None);
    assert!(length_warnings(&reports).is_empty());
}

#[test]
fn a_holder_without_a_length_is_warned_about_by_calculate_and_simulate() {
    let holder = "holder = { diameter = 20, length = 40 }";
    let (mut s, reports, _) = flipside_run("len_holder", holder, None, None);
    let w = length_warnings(&reports);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].message.contains("holder"), "{}", w[0].message);
    let st = fluut_core::SimSettings {
        error: 0.25,
        ..Default::default()
    };
    let r = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let n = r
        .diagnostics
        .iter()
        .filter(|d| d.code == "cam.tool.length_missing")
        .count();
    assert_eq!(n, 1, "{:?}", r.diagnostics);
}

#[test]
fn the_simulation_reports_a_toolpath_that_hits_a_fixture() {
    // A clamp across the top of the stock: the pockets cut through it.
    let clamp = "[{ kind = \"clamp\", min = [0, -30, -9], max = [90, 30, 9] }]";
    let (mut s, _, _) = flipside_run("fx_sim_hit", "", Some(clamp), None);
    let st = fluut_core::SimSettings {
        error: 0.25,
        ..Default::default()
    };
    let r = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let hits: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.code == "sim.fixture")
        .collect();
    assert!(!hits.is_empty(), "{:?}", r.diagnostics);
    assert!(hits[0].message.contains("clamp"), "{}", hits[0].message);
    assert!(hits[0].toolpath.is_some());
    // The same project with the clamp out of the way is clean.
    let far = "[{ kind = \"clamp\", min = [300, -60, -5], max = [320, 60, 5] }]";
    let (mut s, _, _) = flipside_run("fx_sim_clear", "", Some(far), None);
    let r = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    assert!(
        r.diagnostics.iter().all(|d| d.code != "sim.fixture"),
        "{:?}",
        r.diagnostics
    );
}

/// The top pocket goes in on a helix of radius 3 round (26.4, 2.4), which
/// starts and ends each turn at y = -0.6. A thin clamp on its far side is
/// met by the middle of the first turn only (#129).
#[test]
fn the_simulation_finds_a_fixture_in_the_middle_of_a_helix() {
    let clamp = "[{ kind = \"clamp\", min = [26, 3, 0], max = [27, 4, 8.7] }]";
    let (mut s, _, _) = flipside_run("fx_sim_helix", "", Some(clamp), None);
    let st = fluut_core::SimSettings {
        error: 0.25,
        ..Default::default()
    };
    let r = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let d = r
        .diagnostics
        .iter()
        .find(|d| d.code == "sim.fixture")
        .unwrap_or_else(|| panic!("{:?}", r.diagnostics));
    assert_eq!(d.toolpath.as_deref(), Some("t1"));
    assert!(d.message.ends_with("segment 2"), "{}", d.message);
}

/// A copy of the sample `project` whose first Setup, a 3-axis one, has
/// `fixtures` (the value of the key), and the arguments before its path.
fn with_fixtures(name: &str, project: &str, fixtures: &str) -> String {
    let d = tmp(name);
    copy_dir(&here(&format!("projects/{project}")), &d);
    let p = d.join(format!("{project}.fluut"));
    let text = std::fs::read_to_string(&p).unwrap();
    let kind = "kind     = \"three_axis\"\n";
    assert!(text.contains(kind));
    let text = text.replacen(kind, &format!("{kind}fixtures = {fixtures}\n"), 1);
    std::fs::write(&p, text).unwrap();
    p.to_str().unwrap().to_owned()
}

/// UAT-CLI: a clamp between two drilled holes of a 3-axis Setup. The canned
/// cycles end before it, the tool rises over it and comes down again.
#[test]
fn a_posted_drill_goes_over_a_clamp_between_two_holes() {
    let clamp = "[{ kind = \"clamp\", min = [5, 22, -5], max = [25, 28, 20] }]";
    let p = with_fixtures("fx_drill", "holes", clamp);
    let out = tmp("fx_drill_out").join("out.ngc");
    let o = fluut(&["post", &p, "-o", out.to_str().unwrap()]);
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(o.status.success(), "{err}");
    // The clearance height is 10: the user is told that it is too low.
    assert!(err.contains("cam.fixture.clearance"), "{err}");
    assert!(!err.contains("cam.fixture.cut"), "{err}");
    let g = std::fs::read_to_string(&out).unwrap();
    let drill = &g[g.find("(Drill 5 mm)").unwrap()..];
    let (mut y, mut z) = (f64::NAN, f64::NAN);
    let mut over = 0;
    for l in drill.lines().filter(|l| !l.starts_with('(')) {
        let word = |c: char| {
            l.split(' ')
                .find_map(|w| w.strip_prefix(c)?.parse::<f64>().ok())
        };
        let cycle = l.contains("G83") || l.starts_with('Y');
        let (ny, nz) = (word('Y').unwrap_or(y), word('Z').unwrap_or(z));
        // The tool is 5 wide; the clamp covers y 22 to 28 at x 15.
        if y.max(ny) > 19.5 && y.min(ny) < 30.5 && y != ny {
            assert!(z >= 21.0 && nz >= 21.0, "{l} in {drill}");
            over += 1;
        }
        y = ny;
        z = if cycle { word('R').unwrap_or(z) } else { nz };
    }
    assert!(over >= 1, "{drill}");
}

/// UAT-CLI: a vise low on the stock is clear of a pocket, and its jaws are
/// in the way of the cut round the part: Calculate and Simulate say so.
#[test]
fn a_cut_through_a_vise_is_reported_and_a_clear_one_is_not() {
    let vise = "[{ kind = \"vise\", opens = \"Y\", width = 80, height = 40, \
                thickness = 20, depth = 5 }]";
    let p = with_fixtures("fx_vise", "block", vise);
    let o = fluut(&["calc", &p]);
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(o.status.success(), "{err}");
    let cuts: Vec<&str> = err
        .lines()
        .filter(|l| l.contains("cam.fixture.cut"))
        .collect();
    assert_eq!(cuts.len(), 1, "{err}");
    assert!(
        cuts[0].contains("Cut out") && cuts[0].contains("vise"),
        "{err}"
    );
    let mut s = Session::open(std::path::Path::new(&p), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s.calculate(&Targets::All);
    let st = fluut_core::SimSettings {
        error: 0.25,
        ..Default::default()
    };
    let r = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let hits: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.code == "sim.fixture")
        .collect();
    assert_eq!(hits.len(), 1, "{:?}", r.diagnostics);
    assert_eq!(hits[0].toolpath.as_deref(), Some("t3"));
    assert!(hits[0].message.contains("vise"), "{}", hits[0].message);
}

/// A copy of `boss` with the post file `post` in its `posts` folder.
fn boss_with_post(name: &str, post: &str) -> PathBuf {
    let d = tmp(name);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    std::fs::create_dir_all(d.join("posts")).unwrap();
    for f in ["boss.fluut", "boss.step", "tools/shop.toml"] {
        std::fs::copy(here(&format!("projects/boss/{f}")), d.join(f)).unwrap();
    }
    std::fs::write(d.join("posts/mine.post.toml"), post).unwrap();
    d
}

#[test]
fn post_fallback_warnings_are_printed_grouped_with_details() {
    let d = boss_with_post(
        "post-fallbacks",
        "format = 'fluut.post/1'\nid = 'user/no-arcs'\nversion = '1.0'\n\
         extends = 'fluut/linuxcnc@1'\n[arcs]\nenabled = false\n",
    );
    let out = d.join("out.ngc");
    let o = fluut(&[
        "post",
        d.join("boss.fluut").to_str().unwrap(),
        "--post",
        "user/no-arcs",
        "-o",
        out.to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    let lines: Vec<&str> = err.lines().collect();
    let i = lines
        .iter()
        .position(|l| l.starts_with("warning: post: arcs written as lines: "))
        .unwrap_or_else(|| panic!("{err}"));
    assert!(lines[i].ends_with(" in 1 toolpath"), "{err}");
    assert!(
        lines[i + 1].starts_with("  Setup \"")
            && lines[i + 1].ends_with("the post writes no arcs (arcs.enabled = false)"),
        "{err}"
    );
    let text = std::fs::read_to_string(&out).unwrap();
    let arc = |w: &str| w == "G2" || w == "G3";
    assert!(
        !text.lines().any(|l| l.split_whitespace().any(arc)),
        "{text}"
    );
}

#[test]
fn post_options_from_a_user_post_reach_the_output() {
    let d = boss_with_post(
        "post-options",
        "format = 'fluut.post/1'\nid = 'user/delay'\nversion = '1.0'\n\
         extends = 'fluut/linuxcnc@1'\n\
         [options.spindle_start_delay]\ntype = 'number'\ndefault = 0\nmin = 0\n\
         help = 'Seconds to wait after the spindle starts.'\nvalue = 2.5\n\
         [blocks.spindle_on]\nmode = 'append'\n\
         lines = [{ when = 'option.spindle_start_delay > 0', \
         line = 'G4 P[option.spindle_start_delay]' }]\n",
    );
    let out = d.join("out.ngc");
    let o = fluut(&[
        "post",
        d.join("boss.fluut").to_str().unwrap(),
        "--post",
        "user/delay",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let text = std::fs::read_to_string(&out).unwrap();
    let l: Vec<&str> = text.lines().collect();
    let i = l.iter().position(|x| x.ends_with(" M3")).unwrap();
    assert_eq!(l[i + 1], "G4 P2.5", "{text}");
}

#[test]
fn the_post_definition_warnings_come_once() {
    let d = boss_with_post(
        "post-definition-warnings",
        "format = 'fluut.post/1'\nid = 'user/typo'\nversion = '1.0'\n\
         extends = 'fluut/linuxcnc@1'\n[arcs]\nenabeld = true\n",
    );
    let mut s = Session::open(&d.join("boss.fluut"), &[]).unwrap();
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (out, _) = s.post("user/typo", &store, &opts).unwrap();
    assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
    assert_eq!(out.warnings[0].summary(), "post definition: 1 warning");
    assert_eq!(out.warnings[0].details(), ["unknown key `arcs.enabeld`"]);
}

/// `holes` with a dwell drilling cycle, posted with a Grbl post whose
/// `dwell` block is `mode`; returns the program and the error stream.
fn holes_dwell(name: &str, mode: &str) -> (String, String) {
    let p = on_grbl_machine("projects/holes/holes.fluut");
    let d = tmp(name);
    copy_dir(p.parent().unwrap(), &d);
    std::fs::create_dir_all(d.join("posts")).unwrap();
    let p = std::fs::read_to_string(&p)
        .unwrap()
        .replace("cycle        = \"peck\"", "cycle        = \"dwell\"");
    std::fs::write(d.join("holes.fluut"), p).unwrap();
    std::fs::write(
        d.join("posts/grbl-dwell.post.toml"),
        format!(
            "format = 'fluut.post/1'\nid = 'user/grbl-dwell'\nversion = '1.0'\n\
             extends = 'fluut/grbl@1'\n[blocks.dwell]\nmode = '{mode}'\n"
        ),
    )
    .unwrap();
    let out = d.join("out.gcode");
    let o = fluut(&[
        "post",
        d.join("holes.fluut").to_str().unwrap(),
        "--post",
        "user/grbl-dwell",
        "-o",
        out.to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(o.status.success(), "{err}");
    (std::fs::read_to_string(&out).unwrap(), err)
}

#[test]
fn an_unset_dwell_warns_and_a_noop_dwell_does_not() {
    let (text, err) = holes_dwell("dwell-unset", "remove");
    assert!(err.contains("warning: post: dwells left out: "), "{err}");
    assert!(!text.contains("G4"), "{text}");
    let (text, err) = holes_dwell("dwell-noop", "noop");
    assert!(!err.contains("dwells left out"), "{err}");
    assert!(!text.contains("G4"), "{text}");
}

#[test]
fn a_noop_on_a_motion_block_is_refused() {
    let d = boss_with_post(
        "noop-rapid",
        "format = 'fluut.post/1'\nid = 'user/bad'\nversion = '1.0'\n\
         extends = 'fluut/linuxcnc@1'\n[blocks.rapid]\nmode = 'noop'\n",
    );
    let o = fluut(&[
        "post",
        d.join("boss.fluut").to_str().unwrap(),
        "--post",
        "user/bad",
        "-o",
        d.join("out.ngc").to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success());
    assert!(err.contains("blocks.rapid cannot be a no-op"), "{err}");
}

#[test]
fn a_machine_sets_a_post_option_and_another_post_ignores_it() {
    let d = tmp("machine-option");
    for sub in ["tools", "posts", "machines"] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    for f in ["flipside.fluut", "flipside.step", "tools/shop.toml"] {
        std::fs::copy(here(&format!("projects/flipside/{f}")), d.join(f)).unwrap();
    }
    let post = std::fs::read_to_string(here("projects/flipside/posts/linuxcnc-4x.post.toml"))
        .unwrap()
        + "
[options.air_seconds]
type = 'number'
default = 0
min = 0
max = 60
help = 'Seconds to wait for the air to build up.'
[blocks.header]
mode = 'append'
lines = ['G4 P[option.air_seconds]']
";
    std::fs::write(d.join("posts/linuxcnc-4x.post.toml"), post).unwrap();
    let m = std::fs::read_to_string(here("projects/flipside/machines/router-4x.machine.toml"))
        .unwrap()
        + "
[post_overrides]
\"options.air_seconds.value\" = 7
\"options.blend_tolerance.value\" = 0.1
\"options.spindle_start_delay.value\" = 3
";
    std::fs::write(d.join("machines/router-4x.machine.toml"), m).unwrap();
    let mut s = Session::open(&d.join("flipside.fluut"), &[]).unwrap();
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (out, _) = s.post("shop/linuxcnc-4x", &store, &opts).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let l: Vec<&str> = out.files[0].lines().collect();
    assert!(l.contains(&"G4 P7"), "{l:?}");
    // The built-in blend tolerance (#85), in the header.
    assert!(l.contains(&"G64 P0.1"), "{l:?}");
    // The built-in spindle start delay (#83): a dwell after each start.
    let i = l.iter().position(|x| x.ends_with(" M3")).unwrap();
    assert_eq!(l[i + 1], "G4 P3");
    // Another post does not have the air option: the value is ignored. It
    // has the blend tolerance and the start delay.
    let (out, _) = s.post("fluut/linuxcnc-4x", &store, &opts).unwrap();
    assert!(!out.files[0].contains("G4 P7"));
    assert!(out.files[0].contains("G64 P0.1"));
    assert!(out.files[0].contains("G4 P3"));
    assert_eq!(out.warnings[0].summary(), "post definition: 1 warning");
    assert!(
        out.warnings[0].details()[0]
            .starts_with("option `air_seconds` is set by shop/router-4x@1.0,"),
        "{:?}",
        out.warnings
    );
}

/// Posts `boss` with a post over `fluut/gcode` that adds `body`; returns the
/// program, or the error stream when posting fails.
fn boss_with_gcode_child(name: &str, body: &str) -> Result<String, String> {
    let d = boss_with_post(
        name,
        &format!(
            "format = 'fluut.post/1'\nid = 'user/mine'\nversion = '1.0'\n\
             extends = 'fluut/gcode@1'\n{body}\n"
        ),
    );
    let out = d.join("out.nc");
    let o = fluut(&[
        "post",
        d.join("boss.fluut").to_str().unwrap(),
        "--post",
        "user/mine",
        "-o",
        out.to_str().unwrap(),
    ]);
    if o.status.success() {
        Ok(std::fs::read_to_string(&out).unwrap())
    } else {
        assert!(!out.exists(), "nothing is written when posting fails");
        Err(String::from_utf8_lossy(&o.stderr).into_owned())
    }
}

/// UAT-PST-22: the program end of a post, changed, a no-op and unset.
#[test]
fn the_program_end_is_declared_by_every_post() {
    let last = |t: &str| t.lines().last().unwrap().to_owned();
    let t = boss_with_gcode_child("end-root", "").unwrap();
    assert_eq!(last(&t), "M30");
    let t = boss_with_gcode_child("end-m2", "[blocks.program_end]\nlines = ['M2']").unwrap();
    assert_eq!(last(&t), "M2");
    assert!(!t.contains("M30"), "{t}");
    let t = boss_with_gcode_child("end-noop", "[blocks.program_end]\nmode = 'noop'").unwrap();
    assert_eq!(last(&t), "M5");
    let e =
        boss_with_gcode_child("end-unset", "[blocks.program_end]\nmode = 'remove'").unwrap_err();
    assert!(e.contains("block `program_end` is required"), "{e}");
}

/// UAT-PST-23: `%` lines, a program number and a start block.
#[test]
fn percent_lines_and_a_program_number_frame_the_program() {
    let body = "[program]\npercent = true\n\
                [options.o_number]\ntype = 'number'\ndefault = 0\nmin = 0\n\
                help = 'Program number.'\nvalue = 1234\n\
                [blocks.program_start]\nlines = ['(MY SHOP)']\n\
                [line_numbering]\nenabled = true";
    let t = boss_with_gcode_child("tape", body).unwrap();
    let l: Vec<&str> = t.lines().collect();
    assert_eq!(&l[..3], ["%", "O1234", "N10 (MY SHOP)"]);
    assert!(l[3].starts_with("(FluutCAM "), "{t}");
    assert_eq!(l[l.len() - 1], "%");
    assert!(l[l.len() - 2].ends_with(" M30"), "{t}");
    let t = boss_with_gcode_child("tape-0", &body.replace("value = 1234", "value = 0")).unwrap();
    assert_eq!(
        &t.lines().take(2).collect::<Vec<_>>(),
        &["%", "N10 (MY SHOP)"]
    );
}

/// `holes` (two tools) posted with a post over `fluut/gcode` that adds
/// `body`, on a machine that changes tools by `style`; returns the program,
/// or the error stream when posting fails.
fn holes_with_gcode_child(name: &str, body: &str, style: &str) -> Result<String, String> {
    let d = tmp(name);
    copy_dir(&here("projects/holes"), &d);
    std::fs::create_dir_all(d.join("posts")).unwrap();
    let m = std::fs::read_to_string(d.join("machines/router.machine.toml")).unwrap();
    std::fs::write(
        d.join("machines/router.machine.toml"),
        format!("{m}\n[tool_changer]\nstyle = '{style}'\n"),
    )
    .unwrap();
    std::fs::write(
        d.join("posts/mine.post.toml"),
        format!(
            "format = 'fluut.post/1'\nid = 'user/mine'\nversion = '1.0'\n\
             extends = 'fluut/gcode@1'\n{body}\n"
        ),
    )
    .unwrap();
    let out = d.join("out.nc");
    let o = fluut(&[
        "post",
        d.join("holes.fluut").to_str().unwrap(),
        "--post",
        "user/mine",
        "-o",
        out.to_str().unwrap(),
    ]);
    if o.status.success() {
        Ok(std::fs::read_to_string(&out).unwrap())
    } else {
        assert!(!out.exists(), "nothing is written when posting fails");
        Err(String::from_utf8_lossy(&o.stderr).into_owned())
    }
}

/// UAT-PST-24: the tool length method of a post.
#[test]
fn the_tool_length_method_decides_the_length_code() {
    let t = holes_with_gcode_child(
        "length-g43h",
        "[blocks.tool_length]\nlines = ['G43 H[T]']",
        "m6_tool_table",
    )
    .unwrap();
    let l: Vec<&str> = t.lines().collect();
    for n in [1, 2] {
        let i = l.iter().position(|x| *x == format!("T{n} M6")).unwrap();
        assert_eq!(l[i + 1], format!("G43 H{n}"), "{t}");
    }
    let t = holes_with_gcode_child(
        "length-g431",
        "[tool_length]\nmethod = 'g43_1'",
        "m6_touch_off",
    )
    .unwrap();
    assert!(t.contains("T2 M6") && !t.contains("G43"), "{t}");
    // No length offset: M6 with a touch off.
    let t = holes_with_gcode_child(
        "length-none",
        "[tool_length]\nmethod = 'none'",
        "m6_touch_off",
    )
    .unwrap();
    assert!(t.contains("T2 M6") && !t.contains("G43"), "{t}");
    let e = holes_with_gcode_child(
        "length-none-g43",
        "[tool_length]\nmethod = 'none'\n[blocks.tool_length]\nlines = ['G43 H[T]']",
        "m6_touch_off",
    )
    .unwrap_err();
    assert!(e.contains("blocks.tool_length writes a length code"), "{e}");
}

/// `holes` (two tools) on a machine whose tool change is `style`, posted
/// with `post`. Returns the files written (`out.nc`, `out.2.nc`, …) and
/// the error stream (#80).
fn holes_on_machine(name: &str, style: &str, post: &str) -> (Vec<String>, String) {
    holes_homed(name, style, post, true)
}

/// As [`holes_on_machine`], on a machine that is homed or not (#172).
fn holes_homed(name: &str, style: &str, post: &str, homed: bool) -> (Vec<String>, String) {
    let d = tmp(name);
    copy_dir(&here("projects/holes"), &d);
    // The sample's own machine, `shop/router`, with `style`.
    std::fs::write(
        d.join("machines/router.machine.toml"),
        format!(
            "format = 'fluut.machine/1'\nid = 'shop/router'\nversion = '1.0'\n\
             name = 'Router'\nextends = 'fluut/generic-3axis-router@1'\n\
             homed = {homed}\n\
             [spindle]\nrpm = [1000, 24000]\n[tool_changer]\n{style}\n"
        ),
    )
    .unwrap();
    let out = d.join("out.nc");
    let o = fluut(&[
        "post",
        d.join("holes.fluut").to_str().unwrap(),
        "--post",
        post,
        "-o",
        out.to_str().unwrap(),
    ]);
    let files = ["out.nc", "out.2.nc", "out.3.nc"]
        .iter()
        .filter_map(|f| std::fs::read_to_string(d.join(f)).ok())
        .collect();
    (files, String::from_utf8_lossy(&o.stderr).into_owned())
}

/// UAT-PST-112 and 113, UAT-MCH-27: a machine that is not homed gets no move
/// in machine coordinates, and a homed one gets a program that says so. The
/// first move of each tool is along Z alone (#170, #172).
#[test]
fn machine_coordinates_need_a_homed_machine() {
    let style = "style = 'pause'\n[park]\nat_end = true";
    let codes = |f: &str| {
        f.lines()
            .filter(|l| !l.starts_with('('))
            .any(|l| ["G53", "G28", "G30"].iter().any(|c| l.contains(c)))
    };
    let told = "home the machine before you run this";
    let firsts = |f: &str| -> Vec<String> {
        let l: Vec<&str> = f.lines().collect();
        (0..l.len())
            .filter(|&i| l[i].ends_with("M3"))
            .filter_map(|i| l[i..].iter().find(|x| x.contains("G0 ")))
            .map(|x| (*x).to_owned())
            .collect()
    };
    let (files, err) = holes_homed("not-homed", style, "fluut/grbl", false);
    assert!(
        !codes(&files[0]) && !files[0].contains(told),
        "{}",
        files[0]
    );
    assert!(err.contains("safe retracts in work coordinates"), "{err}");
    assert!(err.contains("parks left out"), "{err}");
    assert!(err.contains("not set as homed"), "{err}");
    assert_eq!(firsts(&files[0]), ["G0 Z10", "G0 Z10"]);

    let (files, err) = holes_homed("homed", style, "fluut/grbl", true);
    assert!(codes(&files[0]) && files[0].contains(told), "{}", files[0]);
    assert!(
        err.contains("home the machine before you run this program"),
        "{err}"
    );
    assert!(!err.contains("parks left out"), "{err}");
    assert_eq!(firsts(&files[0]), ["G53 G0 Z0", "G53 G0 Z0"]);
}

/// UAT-PST-25: one file per tool.
#[test]
fn one_file_per_tool_writes_a_program_for_each_tool() {
    let (files, err) = holes_on_machine(
        "style-files",
        "style = 'one_file_per_tool'",
        "fluut/linuxcnc",
    );
    assert_eq!(files.len(), 2, "{err}");
    assert!(files[0].contains("(Tool 1 of 2: T1 "), "{}", files[0]);
    assert!(files[0].contains("(First tool)"));
    assert!(files[1].contains("(Tool 2 of 2: T2 "), "{}", files[1]);
    assert!(files[1].contains("(Follows T1: "));
    for f in &files {
        assert!(!f.contains("M6") && !f.contains("G43"), "{f}");
        assert!(f.trim_end().ends_with("M30"), "{f}");
        assert!(f.contains("G54"), "each file has the work offset: {f}");
    }
}

/// UAT-PST-26: one file with pauses, with and without the Z re-probe.
#[test]
fn a_pause_parks_stops_and_asks_for_a_re_probe() {
    let (files, err) = holes_on_machine("style-pause", "style = 'pause'", "fluut/grbl");
    assert_eq!(files.len(), 1, "{err}");
    let l: Vec<&str> = files[0].lines().collect();
    let i = l.iter().position(|x| *x == "M5").unwrap() + 1;
    assert!(l[i].starts_with("G53 G0 Z"), "{}", l[i]);
    assert_eq!(l[i + 1], "G91 G30 X0 Y0");
    assert_eq!(l[i + 2], "G90");
    assert!(l[i + 3].starts_with("M0 (Change to T2: "), "{}", l[i + 3]);
    assert!(
        l[i + 4].starts_with("M0 (Set Z zero for T2 in G54: "),
        "{}",
        l[i + 4]
    );
    // Without the re-probe, LinuxCNC applies the stored length instead.
    let (files, _) = holes_on_machine(
        "style-pause-table",
        "style = 'pause'\nreprobe_z = false",
        "fluut/linuxcnc",
    );
    let l: Vec<&str> = files[0].lines().collect();
    let i = l
        .iter()
        .position(|x| x.starts_with("M0 (Change to T2"))
        .unwrap();
    assert_eq!(l[i + 1], "G43 H2");
    assert!(!files[0].contains("Set Z zero"));
}

/// UAT-PST-27: M6 styles, and a style the post cannot write.
#[test]
fn m6_styles_and_a_style_the_post_cannot_write() {
    let (files, _) = holes_on_machine("style-m6", "style = 'm6_touch_off'", "fluut/gcode");
    assert!(files[0].contains("T2 M6") && !files[0].contains("G43"));
    let (files, err) = holes_on_machine("style-refused", "style = 'm6_tool_table'", "fluut/grbl");
    assert!(files.is_empty(), "nothing is written");
    assert!(
        err.contains("toolpath \"Bore 22 mm\": cannot post: the machine's tool change style \"m6_tool_table\""),
        "{err}"
    );
    assert!(err.contains("one_file_per_tool, pause"), "{err}");
}

/// UAT-PST-29: a pause that re-probes Z with a touch plate, and a post
/// without a probing cycle.
#[test]
fn a_touch_plate_re_probes_with_g38_2() {
    let plate = "style = 'pause'\nz_probe = 'touch_plate'\n[touch_plate]\n\
                 position = [-20, -20]\nthickness = 12.7\nprobe_feed = 60\nmax_depth = 50";
    let (files, err) = holes_on_machine("plate-lcnc", plate, "fluut/linuxcnc");
    assert_eq!(files.len(), 1, "{err}");
    let l: Vec<&str> = files[0].lines().collect();
    let i = l
        .iter()
        .position(|x| x.starts_with("M0 (Change to T2"))
        .unwrap();
    assert_eq!(
        l[i + 1..i + 7],
        [
            "G53 G0 Z0",
            "G0 X-20 Y-20",
            "G91 G38.2 Z-50 F60",
            "G90",
            "G10 L20 P0 Z12.7",
            "G0 Z10"
        ][..],
        "{}",
        files[0]
    );
    assert!(!files[0].contains("Set Z zero"));
    // The root post has no probing cycle: the stop, with a warning.
    let (files, err) = holes_on_machine("plate-root", plate, "fluut/gcode");
    assert!(files[0].contains("M0 (Set Z zero for T2"), "{err}");
    assert!(!files[0].contains("G38.2"));
    assert!(
        err.contains("touch plate re-probes written as stops: 1 re-probe"),
        "{err}"
    );
    // The touch plate needs its table: the machine cannot be read, so the
    // project cannot be opened and nothing is posted (#95).
    let (files, err) = holes_on_machine(
        "plate-missing",
        "style = 'pause'\nz_probe = 'touch_plate'",
        "fluut/linuxcnc",
    );
    assert!(
        err.contains("project.machine.unknown") && err.contains("needs a [touch_plate] table"),
        "{err}"
    );
    assert!(files.is_empty(), "{files:?}");
}

/// UAT-PST-115: files of an earlier program with more files stay in the
/// folder, and the command names them (#182).
#[test]
fn files_of_an_earlier_program_are_named() {
    let style = "style = 'one_file_per_tool'";
    let (files, err) = holes_on_machine("leftover", style, "fluut/linuxcnc");
    assert_eq!(files.len(), 2);
    assert!(!err.contains("earlier program"), "{err}");
    for (k, f) in files.iter().enumerate() {
        assert!(f.contains(&format!("(File {} of 2)\n", k + 1)), "{f}");
    }
    let d = tmp("leftover");
    copy_dir(&here("projects/holes"), &d);
    for f in ["out.2.nc", "out.3.nc", "out.5.nc"] {
        std::fs::write(d.join(f), "old").unwrap();
    }
    let out = d.join("out.nc");
    let project = d.join("holes.fluut");
    let o = fluut(&[
        "post",
        project.to_str().unwrap(),
        "--post",
        "fluut/linuxcnc",
        "-o",
        out.to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    assert!(
        err.contains("warning: post: files of an earlier program are still in the folder"),
        "{err}"
    );
    let named = |f: &str| err.contains(&format!("  {}\n", d.join(f).display()));
    assert!(
        named("out.2.nc") && named("out.3.nc") && !named("out.5.nc"),
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(d.join("out.2.nc")).unwrap(), "old");
}

/// UAT-PST-30: park at the end of the program, off by default.
#[test]
fn a_machine_parks_at_the_end_of_the_program() {
    let (files, err) = holes_on_machine("park-off", "style = 'm6_tool_table'", "fluut/linuxcnc");
    assert!(!files[0].contains("G30"), "{err}");
    let (files, err) = holes_on_machine(
        "park-on",
        "style = 'm6_tool_table'\n[park]\nat_end = true",
        "fluut/linuxcnc",
    );
    let l: Vec<&str> = files[0].lines().collect();
    let end = l.iter().rposition(|x| *x == "M5").unwrap();
    assert_eq!(
        l[end..],
        ["M5", "G53 G0 Z0", "G91 G30 X0 Y0", "G90", "M30"][..],
        "{err}"
    );
}

/// Posts `boss` with `post` (id `user/mine`); the exit code, the error
/// stream and the program if one was written.
fn post_boss(name: &str, post: &str) -> (Option<i32>, String, Option<String>) {
    let d = boss_with_post(name, post);
    let out = d.join("out.nc");
    let o = fluut(&[
        "post",
        d.join("boss.fluut").to_str().unwrap(),
        "--post",
        "user/mine",
        "-o",
        out.to_str().unwrap(),
    ]);
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
        std::fs::read_to_string(&out).ok(),
    )
}

/// UAT-PST-31: a code the post's controller does not accept stops posting
/// (#87): exit status 1, no file, and the error lists every such line by
/// reason, naming where each is.
#[test]
fn a_code_the_controller_does_not_accept_stops_posting() {
    // LinuxCNC's header writes G40; the child takes G40 out of its
    // dialect and writes it again at each toolpath.
    let post = |dialect: &str| {
        format!(
            "format = 'fluut.post/1'\nid = 'user/mine'\nversion = '1.0'\n\
             extends = 'fluut/linuxcnc@1'\n{dialect}\
             [blocks.toolpath_start]\nmode = 'append'\nlines = ['G40']\n"
        )
    };
    let (code, err, text) = post_boss(
        "dialect-no-g40",
        &post("[dialect]\nremove_g_codes = ['G40']\n"),
    );
    assert_eq!(code, Some(1), "{err}");
    assert!(text.is_none(), "nothing is written");
    assert!(
        err.contains(
            "error post.dialect: cannot post: the controller does not accept G40: \
             it is not in the post's dialect.g_codes ("
        ),
        "{err}"
    );
    assert!(
        err.contains("\n  The program: line 7: G17 G40 G49 G80 G90 G91.1 G94 G97\n"),
        "{err}"
    );
    assert!(err.contains("\n  Setup \"Top\", toolpath \""), "{err}");
    // LinuxCNC accepts G40.
    let (code, err, text) = post_boss("dialect-g40", &post(""));
    assert_eq!(code, Some(0), "{err}");
    assert!(text.unwrap().contains("\nG40\n"));
}

/// UAT-PST-32: a Setup's work offset the post cannot write stops posting,
/// naming the Setup and the offsets it offers (#82); a code another
/// declaration covers names it.
#[test]
fn a_work_offset_or_a_feature_the_post_lacks_stops_posting() {
    let d = boss_with_post(
        "dialect-offset",
        "format = 'fluut.post/1'\nid = 'user/mine'\nversion = '1.0'\nextends = 'fluut/gcode@1'\n",
    );
    // A machine whose tool change Grbl can write: one file per tool.
    std::fs::create_dir_all(d.join("machines")).unwrap();
    std::fs::write(
        d.join("machines/files.machine.toml"),
        "format = 'fluut.machine/1'\nid = 'shop/files'\nversion = '1.0'\n\
         extends = 'fluut/generic-3axis-router@1'\n[tool_changer]\nstyle = 'one_file_per_tool'\n",
    )
    .unwrap();
    let p = std::fs::read_to_string(d.join("boss.fluut"))
        .unwrap()
        .replace(
            "kind     = \"three_axis\"",
            "kind     = \"three_axis\"\nwork_offset = \"G59.1\"",
        )
        .replace("fluut/generic-3axis-router@1", "shop/files@1");
    std::fs::write(d.join("boss.fluut"), p).unwrap();
    let run = |post: &str| {
        let out = d.join("out.gcode");
        let _ = std::fs::remove_file(&out);
        let o = fluut(&[
            "post",
            d.join("boss.fluut").to_str().unwrap(),
            "--post",
            post,
            "-o",
            out.to_str().unwrap(),
        ]);
        (
            o.status.code(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
            out.exists(),
        )
    };
    let (code, err, written) = run("fluut/grbl");
    assert_eq!(code, Some(1), "{err}");
    assert!(!written);
    // Grbl has G54 to G59 only (#82, D18).
    assert!(
        err.contains(
            "error post.emit: Setup \"Top\": cannot post: the work offset \"G59.1\" is not \
             one this post can write (it offers: G54, G55, G56, G57, G58, G59); choose one \
             of them for the Setup"
        ),
        "{err}"
    );
    let (code, err, written) = run("fluut/linuxcnc");
    assert_eq!(code, Some(0), "{err}");
    assert!(written);
    // A post that turns G53 off cannot write a pause's machine retract.
    let (code, err, text) = post_boss(
        "dialect-g53",
        "format = 'fluut.post/1'\nid = 'user/mine'\nversion = '1.0'\n\
         extends = 'fluut/linuxcnc@1'\n[blocks.footer]\nlines = ['G53 G0 Z0']\n\
         [machine_moves]\ng53 = false\n",
    );
    assert_eq!(code, Some(1), "{err}");
    assert!(text.is_none());
    assert!(
        err.contains("the post does not declare machine-coordinate moves (machine_moves.g53)"),
        "{err}"
    );
}

/// UAT-PST-45: the machine chooses the path control (#85). LinuxCNC writes
/// it after the header; grbl has none, so it is left out with a warning.
#[test]
fn a_machine_chooses_the_path_control() {
    let d = boss_with_post(
        "path-control",
        "format = 'fluut.post/1'\nid = 'user/mine'\nversion = '1.0'\nextends = 'fluut/gcode@1'\n",
    );
    std::fs::create_dir_all(d.join("machines")).unwrap();
    let p = std::fs::read_to_string(d.join("boss.fluut"))
        .unwrap()
        .replace("fluut/generic-3axis-router@1", "shop/blend@1");
    std::fs::write(d.join("boss.fluut"), p).unwrap();
    let run = |post: &str, overrides: &str| {
        std::fs::write(
            d.join("machines/blend.machine.toml"),
            format!(
                "format = 'fluut.machine/1'\nid = 'shop/blend'\nversion = '1.0'\n\
                 extends = 'fluut/generic-3axis-router@1'\n\
                 [tool_changer]\nstyle = 'one_file_per_tool'\n\
                 [post_overrides]\n{overrides}"
            ),
        )
        .unwrap();
        let out = d.join("out.nc");
        let _ = std::fs::remove_file(&out);
        let o = fluut(&[
            "post",
            d.join("boss.fluut").to_str().unwrap(),
            "--post",
            post,
            "-o",
            out.to_str().unwrap(),
        ]);
        let err = String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n");
        assert!(o.status.success(), "{err}");
        (std::fs::read_to_string(&out).unwrap(), err)
    };
    let (text, err) = run(
        "fluut/linuxcnc",
        "\"options.path_control.value\" = 'exact_stop'\n",
    );
    assert!(
        text.contains("\nG61.1\n") && !text.contains("G64"),
        "{text}"
    );
    assert!(!err.contains("warning: post"), "{err}");
    let blend = "\"options.path_control.value\" = 'blend'\n\
                 \"options.blend_tolerance.value\" = 0.05\n";
    let (text, err) = run("fluut/linuxcnc", blend);
    assert!(text.contains("\nG64 P0.05\n"), "{text}");
    assert!(!err.contains("warning: post"), "{err}");
    let (text, err) = run("fluut/grbl", blend);
    assert!(!text.contains("G64"), "{text}");
    assert!(
        err.contains("warning: post: path control left out: 1 time\n"),
        "{err}"
    );
    assert!(
        err.contains("the controller has no blending (path_control.codes does not list G64)"),
        "{err}"
    );
}

/// UAT-PST-47 to 49: arcs in the R form, split at 90 degrees (#85); a form
/// the post gives no sweep limit stops posting, and so does an R that
/// cannot say the radius; the option `arc_form` gives absolute centres.
#[test]
fn a_post_writes_arcs_in_the_r_form_split_at_its_limit() {
    let t = boss_with_gcode_child(
        "arcs-r90",
        "[arcs]\ncentre_mode = 'r'\nmax_sweep_deg = { r = 90 }",
    )
    .unwrap();
    let arcs: Vec<&str> = t
        .lines()
        .filter(|l| l.contains("G2 ") || l.contains("G3 "))
        .collect();
    assert!(!arcs.is_empty());
    for l in arcs {
        assert!(l.contains(" R") && !l.contains(" I"), "{l}");
    }
    let e = boss_with_gcode_child("arcs-abs", "[arcs]\ncentre_mode = 'ijk_absolute'").unwrap_err();
    assert!(
        e.contains("arcs.centre_mode = \"ijk_absolute\" needs a sweep limit"),
        "{e}"
    );
    let e = boss_with_gcode_child(
        "arcs-coarse",
        "[arcs]\ncentre_mode = 'r'\nmax_sweep_deg = { r = 90 }\n\
         [words.R]\ndecimals = 0\nscale = 0.01",
    )
    .unwrap_err();
    assert!(e.contains("Setup \"Top\", toolpath \""), "{e}");
    assert!(
        e.contains("an arc in the R form (arcs.centre_mode = \"r\") is further"),
        "{e}"
    );
    let t = boss_with_gcode_child(
        "arcs-option",
        "[arcs]\nmax_sweep_deg = { ijk_absolute = 360 }\n[options.arc_form]\ntype = 'choice'\n\
         choices = ['ijk_incremental', 'ijk_absolute']\ndefault = 'ijk_incremental'\n\
         help = 'As set.'\nvalue = 'ijk_absolute'\n[blocks.header]\nmode = 'append'\n\
         lines = [{ when = \"option.arc_form == 'ijk_absolute'\", line = 'G90.1' }]\n\
         [dialect]\nadd_g_codes = ['G90.1']",
    )
    .unwrap();
    assert!(t.contains("\nG90.1\n"), "{t}");
    // The part lies above and right of the zero, so no centre has a
    // negative coordinate; offsets from the starts do.
    let arcs: Vec<&str> = t.lines().filter(|l| l.contains("G2 ")).collect();
    assert!(!arcs.is_empty());
    for l in arcs {
        assert!(
            l.contains(" I") && !l.contains("I-") && !l.contains("J-"),
            "{l}"
        );
    }
}

/// A post from the command line has no simulation, and says so (#174).
#[test]
fn a_post_says_that_it_does_not_simulate() {
    let (_, err) = holes_homed("post-no-sim", "style = 'pause'", "fluut/linuxcnc", true);
    assert!(
        err.contains("note: `fluut post` does not simulate"),
        "{err}"
    );
    assert!(err.contains("in the Setup \"Top\"\n"), "{err}");
}
