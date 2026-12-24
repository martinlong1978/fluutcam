// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a whole program needs before it is posted: a number of its own for
//! each tool (#167), and a stop where the part must be held another way
//! (#168).

use fluut_core::session::PROGRAM_CHECKS;
use fluut_core::{PostOptions, Session, Targets};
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
