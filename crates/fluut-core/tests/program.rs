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
