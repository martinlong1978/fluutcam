// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a whole program needs before it is posted: a number of its own for
//! each tool (#167, #196), and a stop where the part must be held another way
//! (#168) or a work zero set again (#194).

use fluut_core::session::PROGRAM_CHECKS;
use fluut_core::{PostOptions, Session, SimSettings, SimState, Targets, machine_risks};
use fluut_model::edit::Edit;
use fluut_model::{Diagnostic, Severity};
use fluut_post::PostOutput;
use std::path::{Path, PathBuf};

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            // Kept results are not part of the project.
            if e.file_name() != ".fluut" {
                copy_tree(&e.path(), &t);
            }
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// A copy of the sample project `name` for the test `test`, its files
/// changed by `edit`: the file's path in the project and its text.
fn project(test: &str, name: &str, edit: impl Fn(&str, String) -> String) -> Session {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("program-{test}"));
    let _ = std::fs::remove_dir_all(&d);
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(name);
    copy_tree(&from, &d);
    let files = [
        format!("{name}.fluut"),
        "tools/shop.toml".to_owned(),
        "machines/router.machine.toml".to_owned(),
    ];
    for f in files {
        let p: PathBuf = d.join(&f);
        if let Ok(t) = std::fs::read_to_string(&p) {
            std::fs::write(&p, edit(&f, t)).unwrap();
        }
    }
    let s = Session::open(&d.join(format!("{name}.fluut")), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s
}

fn post(
    s: &mut Session,
    post_id: &str,
    setups: Option<&[String]>,
) -> Result<PostOutput, Vec<Diagnostic>> {
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-12-24".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    s.post_setups(post_id, &store, &opts, setups).map(|o| o.0)
}

/// The findings about the whole program after a calculation, as (toolpath,
/// code, severity), and the same as the window asks for them.
fn calculated(s: &mut Session) -> Vec<(String, String, Severity)> {
    let brief = |d: Diagnostic| (d.toolpath.clone().unwrap(), d.code.clone(), d.severity);
    let mut of_reports = Vec::new();
    for r in s.calculate(&Targets::All) {
        let own = r.diagnostics.into_iter();
        of_reports.extend(own.filter(|d| PROGRAM_CHECKS.contains(&d.code.as_str())));
    }
    let of_reports: Vec<_> = of_reports.into_iter().map(brief).collect();
    let live: Vec<_> = s.program_warnings().into_iter().map(brief).collect();
    assert_eq!(of_reports, live);
    live
}

const NUMBER: &str = "cam.tool.number_shared";

#[test]
fn two_tools_with_one_number_stop_the_post_in_every_style() {
    for style in [
        "one_file_per_tool",
        "pause",
        "m6_touch_off",
        "m6_tool_table",
    ] {
        let open = |number: &str| {
            project(
                &format!("number-{style}-{number}"),
                "holes",
                |f, t| match f {
                    "tools/shop.toml" => {
                        t.replace("number        = 2", &format!("number = {number}"))
                    }
                    "machines/router.machine.toml" => {
                        format!("{t}\n[tool_changer]\nstyle = \"{style}\"\n")
                    }
                    _ => t,
                },
            )
        };
        let mut s = open("1");
        let warn = |t: &str| (t.to_owned(), NUMBER.to_owned(), Severity::Warning);
        assert_eq!(calculated(&mut s), [warn("t1"), warn("t2")], "{style}");
        let e = post(&mut s, "fluut/linuxcnc", None).unwrap_err();
        assert_eq!(e.len(), 1, "{style}: {e:#?}");
        assert_eq!(
            (e[0].code.as_str(), e[0].severity),
            (NUMBER, Severity::Error)
        );
        for part in [
            "12 mm flat",
            "5 mm drill",
            "number 1",
            "Bore 22 mm",
            "Drill 5 mm",
        ] {
            assert!(e[0].message.contains(part), "{part} in {}", e[0].message);
        }
        let mut s = open("2");
        assert!(calculated(&mut s).is_empty());
        post(&mut s, "fluut/linuxcnc", None).unwrap();
    }
}

/// A toolpath that is switched off is in no program.
#[test]
fn a_disabled_toolpath_does_not_count_for_the_tool_numbers() {
    let mut s = project("number-off", "holes", |f, t| match f {
        "tools/shop.toml" => t.replace("number        = 2", "number = 1"),
        "holes.fluut" => t.replace(
            "  name = \"Drill 5 mm\"",
            "  name = \"Drill 5 mm\"\n  enabled = false",
        ),
        _ => t,
    });
    assert!(calculated(&mut s).is_empty());
    post(&mut s, "fluut/linuxcnc", None).unwrap();
}

const TURNED: &str = "setup.part.turned";

/// A Manual NC toolpath of `kind`.
fn manual(id: &str, kind: &str) -> String {
    format!(
        "\n  [[setup.toolpath]]\n  id   = \"{id}\"\n  name = \"Turn over\"\n  type = \"manual_nc\"\n\
         \n    [setup.toolpath.passes]\n    kind = \"{kind}\"\n"
    )
}

/// A Setup of the part of `block` that cuts round its sides, with `more`
/// keys and the toolpath text `first` before the cut.
fn sides(more: &str, first: &str) -> String {
    format!(
        "\n[[setup]]\nid = \"s2\"\nname = \"Bottom\"\nkind = \"three_axis\"\nmaterial = \"MDF\"\n\
         stock = {{ kind = \"block\", margin = [5, 5, 0] }}\n\
         zero = {{ method = \"stock_top_corner\", corner = \"front_left\" }}\n{more}\n{first}\n\
         \x20 [[setup.toolpath]]\n  id = \"u1\"\n  name = \"Sides\"\n  type = \"contour_2d\"\n\
         \x20 tool = \"shop#flat-6\"\n\n    [setup.toolpath.geometry]\n    drive_faces = \
         [{{ face = \"f-494.0\" }}, {{ face = \"f-494.1\" }}, {{ face = \"f-494.2\" }}, \
         {{ face = \"f-494.3\" }}]\n"
    )
}

const DOWN: &str = "orientation = { tool_axis = \"-Z\", x_axis = \"+X\" }";

/// Whether the program of `s` needs a stop that is not there: the post, a
/// calculation and the live check have to agree.
fn turned(s: &mut Session, post_id: &str) -> bool {
    let found = calculated(s);
    match post(s, post_id, None) {
        Ok(_) => {
            assert!(found.is_empty(), "{found:?}");
            false
        }
        Err(e) => {
            assert_eq!(found.len(), 1);
            assert_eq!(
                (found[0].1.as_str(), found[0].2),
                (TURNED, Severity::Warning)
            );
            assert_eq!((e.len(), e[0].code.as_str()), (1, TURNED), "{e:#?}");
            assert_eq!(e[0].toolpath.as_deref(), Some(found[0].0.as_str()));
            assert_eq!(e[0].severity, Severity::Error);
            true
        }
    }
}

#[test]
fn a_part_to_turn_over_needs_a_stop() {
    let vise = "fixtures = [{ kind = \"vise\", opens = \"Y\", width = 60, height = 10, \
                thickness = 10, depth = 5, turns = false }]\n";
    let stop = |k: &str| manual("m1", k);
    // The text of the case, and whether the program is refused.
    let cases: [(&str, String, bool); 10] = [
        ("no-fixtures", sides(DOWN, ""), true),
        (
            "one-vise",
            format!("VISE{}", sides(&format!("{vise}{DOWN}"), "")),
            true,
        ),
        (
            "stop-last",
            format!("{}{}", stop("stop"), sides(DOWN, "")),
            false,
        ),
        ("stop-first", sides(DOWN, &stop("stop")), false),
        ("optional", sides(DOWN, &stop("optional_stop")), true),
        (
            "offset",
            sides(&format!("{DOWN}\nwork_offset = \"G55\""), ""),
            true,
        ),
        ("same-way-up", sides("", ""), false),
        (
            "quarter-turn",
            sides("orientation = { tool_axis = \"+Z\", x_axis = \"+Y\" }", ""),
            true,
        ),
        (
            "mirror",
            sides("geometry = { mirror = [true, false, false] }", ""),
            true,
        ),
        // A picked face that looks the same way as the axis.
        (
            "picked",
            sides(
                "orientation = { tool_axis = { face = \"f-494.10\" }, x_axis = \"+X\" }",
                "",
            ),
            false,
        ),
    ];
    for (name, text, refused) in cases {
        let mut s = project(&format!("turn-{name}"), "block", |f, t| {
            if f != "block.fluut" {
                return t;
            }
            let (first, more) = match text.strip_prefix("VISE") {
                Some(x) => (vise, x),
                None => ("", text.as_str()),
            };
            let t = t.replacen(
                "material = \"MDF\"\n",
                &format!("material = \"MDF\"\n{first}"),
                1,
            );
            t + more
        });
        assert_eq!(turned(&mut s, "fluut/linuxcnc"), refused, "{name}");
        if refused {
            let e = post(&mut s, "fluut/linuxcnc", None).unwrap_err();
            for part in ["\"Top\"", "\"Bottom\"", "Manual NC", "Stop"] {
                assert!(e[0].message.contains(part), "{name}: {}", e[0].message);
            }
            // Each Setup in a program of its own is good.
            for id in ["s1", "s2"] {
                post(&mut s, "fluut/linuxcnc", Some(&[id.to_owned()])).unwrap();
            }
        }
    }
}

/// The rotary axis turns the part, so its Setups need no stop, unless they
/// hold the part on another axis or with another side at A = 0.
#[test]
fn a_turn_of_the_rotary_axis_needs_no_stop() {
    for (name, orientation, refused) in [
        ("same", "", false),
        (
            "a-zero",
            "{ rotary_axis = \"+X\", a_zero_toward = \"+Y\" }",
            true,
        ),
        ("end", "{ rotary_axis = \"-X\" }", true),
        ("axis", "{ rotary_axis = \"+Y\" }", true),
    ] {
        let s = project(&format!("axis-{name}"), "flipside", |f, t| match f {
            "flipside.fluut" if !orientation.is_empty() => t.replace(
                "based_on    = \"s1\"\n",
                &format!("based_on    = \"s1\"\norientation = {orientation}\n"),
            ),
            _ => t,
        });
        let found = s.program_warnings();
        assert_eq!(found.len(), usize::from(refused), "{name}: {found:?}");
        assert!(found.iter().all(|d| d.code == TURNED));
    }
}

/// From the table to the rotary axis the part is moved by hand.
#[test]
fn a_part_that_goes_on_the_rotary_axis_needs_a_stop() {
    let open = |test: &str, stop: &str| {
        project(test, "flipside", |f, t| match f {
            "flipside.fluut" => t
                .replace("kind        = \"indexed\"", "kind        = \"three_axis\"")
                .replace("orientation = { rotary_axis = \"+X\" }", "")
                .replace("index_angle = { mode = \"absolute\", value = 0 }", "")
                .replace(
                    "zero        = { x = \"stock_left\" }",
                    "zero = { method = \"stock_top_centre\" }",
                )
                .replace(
                    "based_on    = \"s1\"\n",
                    "kind = \"indexed\"\nmaterial = \"MDF\"\norientation = { rotary_axis = \
                     \"+X\" }\nzero = { x = \"stock_left\" }\n",
                )
                .replace(
                    "{ kind = \"from_previous\" }",
                    "{ kind = \"block\", margin = [5, 5, 1] }",
                )
                .replace(
                    "\n[[setup]]\nid          = \"s2\"",
                    &format!("{stop}\n[[setup]]\nid = \"s2\""),
                ),
            _ => t,
        })
    };
    let s = open("table-axis", "");
    let found = s.program_warnings();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].toolpath.as_deref(), Some("t3"));
    let s = open("table-axis-stop", &manual("m1", "stop"));
    assert!(s.program_warnings().is_empty());
}

const ZERO: &str = "setup.zero.shared_offset";

/// `holes` with only the drill, in a first Setup and in a second one with
/// `more` keys; `first` ends the first Setup, `second` starts the next.
fn drilled_twice(test: &str, more: &str, first: &str, second: &str) -> Session {
    project(test, "holes", |f, t| match f {
        "holes.fluut" => {
            let bore = t.find("  [[setup.toolpath]]\n  id   = \"t1\"").unwrap();
            let drill = t.find("  [[setup.toolpath]]\n  id   = \"t2\"").unwrap();
            let next = t[drill..].replace("\"t2\"", "\"t3\"");
            format!(
                "{}{}{first}\n[[setup]]\nid = \"s2\"\nname = \"Second\"\nbased_on = \"s1\"\n\
                 {more}\n{second}\n{next}",
                &t[..bore],
                &t[drill..]
            )
        }
        _ => t,
    })
}

fn zero(at: &str) -> String {
    format!("zero = {{ method = \"{at} }}")
}

/// One work offset has one zero on the machine (#194).
#[test]
fn two_work_zeros_in_one_offset_need_a_stop() {
    let across = zero("stock_top_corner\", corner = \"front_right\"");
    let along = zero("stock_top_corner\", corner = \"back_left\"");
    let down = zero("stock_bottom_corner\", corner = \"front_left\"");
    let same = zero("stock_top_corner\", corner = \"front_left\"");
    let g55 = format!("work_offset = \"G55\"\n{across}");
    let margin = "stock = { kind = \"block\", margin = [5, 0, 0] }".to_owned();
    let stop = manual("m1", "stop");
    let optional = manual("m1", "optional_stop");
    for (name, more, first, second, refused) in [
        ("x", &across, "", "", true),
        ("y", &along, "", "", true),
        ("z", &down, "", "", true),
        ("margin", &margin, "", "", true),
        ("optional", &down, optional.as_str(), "", true),
        ("same", &same, "", "", false),
        ("own-offset", &g55, "", "", false),
        ("stop-last", &down, stop.as_str(), "", false),
        ("stop-first", &down, "", stop.as_str(), false),
    ] {
        let mut s = drilled_twice(&format!("zero-{name}"), more, first, second);
        let found = calculated(&mut s);
        let r = post(&mut s, "fluut/linuxcnc", None);
        if refused {
            assert_eq!(
                found,
                [("t3".into(), ZERO.into(), Severity::Warning)],
                "{name}"
            );
            let e = r.unwrap_err();
            assert_eq!((e.len(), e[0].code.as_str()), (1, ZERO), "{name}: {e:#?}");
            for part in ["\"Top\"", "\"Second\"", "G54", "Manual NC", "Stop"] {
                assert!(e[0].message.contains(part), "{name}: {}", e[0].message);
            }
            continue;
        }
        assert!(found.is_empty(), "{name}: {found:?}");
        let text = r.unwrap().files.concat();
        let asks = text.contains("M5\n(Set the work zero of G54 for Second)\nM0\n");
        assert_eq!(asks, name.starts_with("stop"), "{name}: {text}");
    }
}

/// A Setup with another offset between the two changes nothing.
#[test]
fn the_zero_of_an_offset_is_compared_with_its_last_setup() {
    let third = "\n[[setup]]\nid = \"s3\"\nname = \"Third\"\nbased_on = \"s1\"\n\
                 zero = { method = \"stock_top_centre\" }\n";
    let mut s = project("zero-third", "holes", |f, t| match f {
        "holes.fluut" => {
            let drill = t.find("  [[setup.toolpath]]\n  id   = \"t2\"").unwrap();
            let of = |id: &str| t[drill..].replace("\"t2\"", id);
            format!(
                "{t}\n[[setup]]\nid = \"s2\"\nname = \"Second\"\nbased_on = \"s1\"\n\
                 work_offset = \"G55\"\n{}{third}{}",
                of("\"t3\""),
                of("\"t4\"")
            )
        }
        _ => t,
    });
    let found = calculated(&mut s);
    assert_eq!(found, [("t4".into(), ZERO.into(), Severity::Warning)]);
}

/// Indexed Setups have their zero on the axis: only its X can differ.
#[test]
fn the_zero_on_a_rotary_axis_can_differ_along_x() {
    for (at, refused) in [("stock_left", false), ("stock_right", true)] {
        let s = project(&format!("zero-axis-{at}"), "flipside", |f, t| match f {
            "flipside.fluut" => t
                .replace(
                    "{ kind = \"from_previous\" }",
                    "{ kind = \"block\", margin = [5, 5, 1] }",
                )
                .replace(
                    "based_on    = \"s1\"\n",
                    &format!("based_on    = \"s1\"\nzero = {{ x = \"{at}\" }}\n"),
                ),
            _ => t,
        });
        let found = s.program_warnings();
        assert_eq!(found.len(), usize::from(refused), "{at}: {found:?}");
        assert!(found.iter().all(|d| d.code == ZERO));
    }
}

const NO_NUMBER: &str = "cam.tool.number_missing";

/// No number is no tool (#196), also where the program would name it in a
/// comment only.
#[test]
fn a_tool_without_a_number_stops_the_post_in_every_style() {
    for style in [
        "one_file_per_tool",
        "pause",
        "m6_touch_off",
        "m6_tool_table",
    ] {
        // One tool, or both: two without a number do not share one.
        for both in [false, true] {
            let mut s = project(
                &format!("no-number-{style}-{both}"),
                "holes",
                |f, t| match f {
                    "tools/shop.toml" => {
                        let t = t.replace("number        = 2\n", "");
                        if both {
                            t.replace("number        = 1\n", "number = 0\n")
                        } else {
                            t
                        }
                    }
                    "machines/router.machine.toml" => {
                        format!("{t}\n[tool_changer]\nstyle = \"{style}\"\n")
                    }
                    _ => t,
                },
            );
            let warn = |t: &str| (t.to_owned(), NO_NUMBER.to_owned(), Severity::Warning);
            let want = if both {
                vec![warn("t1"), warn("t2")]
            } else {
                vec![warn("t2")]
            };
            assert_eq!(calculated(&mut s), want, "{style}");
            let e = post(&mut s, "fluut/linuxcnc", None).unwrap_err();
            assert_eq!(e.len(), want.len(), "{style}: {e:#?}");
            let e = e.last().unwrap();
            assert_eq!((e.code.as_str(), e.severity), (NO_NUMBER, Severity::Error));
            assert!(e.message.contains("5 mm drill"), "{}", e.message);
        }
    }
}

/// The states of the simulations of `s`.
fn states(s: &Session) -> Vec<SimState> {
    let all = s.simulation_checks(&SimSettings::default());
    all.into_iter().map(|c| c.state).collect()
}

/// What a post can say of the simulations (#174): not simulated, clean, out of
/// date, and with errors.
#[test]
fn the_state_of_a_simulation_is_known() {
    let mut s = project("sim-state", "holes", |_, t| t);
    s.calculate(&Targets::All);
    assert_eq!(states(&s), [SimState::Never]);
    let settings = SimSettings::default();
    s.simulate("s1", &settings, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let clean = SimState::Done {
        errors: 0,
        warnings: 0,
    };
    assert_eq!(states(&s), [clean]);
    s.apply(Edit::RemoveToolpath("t2".into())).unwrap();
    assert_eq!(states(&s), [SimState::OutOfDate]);
    // A clamp where the drill goes down.
    let mut hit = project("sim-state-hit", "holes", |f, t| {
        match f {
        "holes.fluut" => t.replacen(
            "material = \"MDF\"\n",
            "material = \"MDF\"\nfixtures = [{ kind = \"clamp\", min = [10, 10, -5], max = [20, 20, \
             3] }]\n",
            1,
        ),
        _ => t,
    }
    });
    let risks = machine_risks(&hit.calculate(&Targets::All));
    assert!(risks.iter().any(|d| d.code == "cam.fixture.cut"));
    hit.simulate("s1", &settings, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let SimState::Done { errors, .. } = states(&hit)[0] else {
        panic!("{:?}", states(&hit));
    };
    assert!(errors > 0);
    // A Setup that moves no tool has nothing to simulate.
    s.apply(Edit::RemoveToolpath("t1".into())).unwrap();
    assert!(states(&s).is_empty());
}

/// The warnings that can mean damage are shown before a program is saved
/// (#206).
#[test]
fn known_limits_that_can_damage_are_risks() {
    use fluut_core::session::is_machine_risk;
    for code in [
        "cam.geometry.drawing_incomplete",
        "cam.model.cut_into",
        "model.geometry.mesh.open",
    ] {
        assert!(is_machine_risk(code), "{code}");
    }
    assert!(!is_machine_risk("cam.geometry.chains_double"));
    // Almost every through cut goes a little below the stock: "Cut out" does.
    let mut s = project("risk-below", "block", |_, t| t);
    let all = s.calculate(&Targets::All);
    let below = |d: &Diagnostic| d.code == "param.heights.below_stock";
    assert!(all.iter().flat_map(|r| &r.diagnostics).any(below));
    assert!(!machine_risks(&all).iter().any(below));
}

/// The warnings that need every toolpath are the same when the toolpaths are
/// calculated one at a time, as the window does it (#174).
#[test]
fn one_toolpath_at_a_time_gives_the_same_warnings() {
    let open = |test: &str| {
        project(test, "holes", |f, t| match f {
            "machines/router.machine.toml" => format!("{t}\n[travel]\nz = [-36, 0]\n"),
            _ => t,
        })
    };
    let codes = |d: Vec<Diagnostic>| -> Vec<(Option<String>, String)> {
        d.into_iter()
            .filter(|d| Session::is_whole_program_code(&d.code))
            .map(|d| (d.toolpath, d.message))
            .collect()
    };
    let mut s = open("whole-all");
    let all = s.calculate(&Targets::All);
    let risks = machine_risks(&all);
    assert!(risks.iter().any(|d| d.code == "setup.travel.zero"));
    let all = codes(all.into_iter().flat_map(|r| r.diagnostics).collect());
    assert!(!all.is_empty());
    let mut s = open("whole-one");
    for t in ["t1", "t2"] {
        s.calculate(&Targets::Toolpaths(vec![t.into()]));
    }
    assert_eq!(codes(s.whole_program_warnings()), all);
}
