// SPDX-License-Identifier: MIT OR Apache-2.0

//! A project with shipped definitions that the user changed (D06 §4.1a,
//! #226): the program, its header, the warnings and the results.

#[path = "../../fluut-cam/tests/support/step.rs"]
mod step;

use fluut_core::builtins::{Builtins, CODE_BROKEN, CODE_NEWER, FOLDER, Kind, Originals};
use fluut_core::{OpenOptions, PostOptions, Session, Targets};
use fluut_model::library::DefKind;
use fluut_model::project::DisplayUnit;
use fluut_post::{PostOutput, WarningKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MACHINE: &str = "machines/generic-3axis-router.machine.toml";
const TOOLS: &str = "tools/starter.tools.toml";

fn project(body: &str) -> String {
    format!(
        r#"format  = "fluut.project/1"
name    = "Boss"
units   = "mm"
machine = "fluut/generic-3axis-router@1"

[[geometry]]
id   = "g1"
path = "boss.step"
kind = "step"

[[setup]]
id       = "s1"
name     = "Top"
kind     = "three_axis"
material = "MDF"
stock    = {{ kind = "block", margin = [5, 5, 1] }}

  [[setup.toolpath]]
  id   = "t1"
  name = "Profile"
  type = "contour_2d"
  tool = "fluut/starter#flat-6"

    [setup.toolpath.geometry]
    drive_curves = [{{ face = "f-{body}.8" }}]
"#
    )
}

/// A project, and a user folder with the shipped definitions as files.
fn workspace(name: &str) -> (PathBuf, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("built-in-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let user = dir.join("user");
    std::fs::create_dir_all(&user).unwrap();
    assert_eq!(Builtins::in_user_dir(&user).start().error, None);
    let text = step::boss([0.0; 3]);
    std::fs::write(dir.join("boss.step"), &text).unwrap();
    let solid = text.lines().find(|l| l.contains("MANIFOLD_SOLID_BREP"));
    let id = solid.and_then(|l| l.strip_prefix('#')?.split('=').next());
    std::fs::write(dir.join("p.fluut"), project(id.unwrap())).unwrap();
    (dir.join("p.fluut"), user)
}

fn open(p: &Path, user: Option<&Path>) -> Session {
    let opts = OpenOptions {
        user_dir: user.map(Path::to_owned),
        ..Default::default()
    };
    Session::open_with(p, &opts).unwrap()
}

/// Replaces `from` by `to` in the built-in file `name`.
fn change(user: &Path, name: &str, from: &str, to: &str) {
    let p = user.join(FOLDER).join(name);
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains(from), "{name} has no `{from}`");
    std::fs::write(&p, text.replacen(from, to, 1)).unwrap();
}

fn post(s: &mut Session, id: &str) -> Result<PostOutput, String> {
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let posts = s.library.mem_store(DefKind::Post);
    let done = s.post(id, &posts, &opts);
    done.map(|(o, _)| o).map_err(|d| {
        d.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn count(s: &Session, code: &str) -> usize {
    s.warnings.iter().filter(|d| d.code == code).count()
}

#[test]
fn a_changed_post_changes_the_program_and_its_header() {
    let (p, user) = workspace("post");
    let plain = post(&mut open(&p, None), "fluut/linuxcnc@1").unwrap();
    let mut s = open(&p, Some(&user));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    // Not changed: byte for byte the program of the originals.
    assert_eq!(post(&mut s, "fluut/linuxcnc@1").unwrap().files, plain.files);

    // The base of all posts: a header line for it in each of them.
    change(
        &user,
        "posts/gcode.post.toml",
        "when   = \"changed\"",
        "when = \"always\"",
    );
    let old = post(&mut s, "fluut/linuxcnc@1").unwrap();
    assert_eq!(old.files, plain.files, "read before a reload");
    assert!(s.refresh_built_in());
    assert!(!s.refresh_built_in());
    let new = post(&mut s, "fluut/linuxcnc@1").unwrap();
    let line = "(Changed built-in post: fluut/gcode)";
    let has = |o: &PostOutput, l: &str| o.files[0].lines().filter(|x| *x == l).count();
    assert_eq!(has(&new, line), 1, "{}", new.files[0]);
    assert!(!plain.files[0].contains("Changed"));
    let code = |o: &PostOutput| {
        let l = o.files[0].lines().filter(|l| !l.starts_with('('));
        l.collect::<Vec<_>>().join("\n")
    };
    assert_ne!(code(&new), code(&plain));
    // No newer original: no warning.
    assert_eq!(new.warnings, plain.warnings);
}

/// One line for each: the post, the mixin and the machine, in the comment
/// style of the post, also through a definition of the user's own.
#[test]
fn the_header_names_each_changed_definition() {
    let (p, user) = workspace("header");
    std::fs::create_dir_all(user.join("posts")).unwrap();
    std::fs::write(
        user.join("posts/own.post.toml"),
        "format = \"fluut.post/1\"\nid = \"user/own\"\nversion = \"1.0\"\n\
         extends = \"fluut/reprap@1\"\nmixins = [\"fluut/mixin/inch@1\"]\n",
    )
    .unwrap();
    for f in [
        "posts/reprap.post.toml",
        "posts/mixin/inch.post.toml",
        MACHINE,
    ] {
        let path = user.join(FOLDER).join(f);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}# mine\n")).unwrap();
    }
    let mut s = open(&p, Some(&user));
    let o = post(&mut s, "user/own").unwrap();
    let lines = o.files[0].lines().filter(|l| l.contains("Changed"));
    assert_eq!(
        lines.collect::<Vec<_>>(),
        [
            ";Changed built-in post: fluut/reprap",
            ";Changed built-in mixin: fluut/mixin/inch",
            ";Changed built-in machine: fluut/generic-3axis-router",
        ]
    );
}

/// The folder of a version whose originals were others, changed by the user,
/// then opened with this one.
#[test]
fn a_newer_original_is_a_notice_and_a_warning_when_posting() {
    let (p, user) = workspace("newer");
    std::fs::remove_dir_all(user.join(FOLDER)).unwrap();
    let shipped = Originals::shipped();
    let old: Vec<(Kind, String, String)> = shipped
        .files()
        .iter()
        .map(|o| (o.kind, o.id.clone(), format!("{}# old\n", o.text)))
        .collect();
    let old = old.iter().map(|(k, i, t)| (*k, i.as_str(), t.as_str()));
    let old = Arc::new(Originals::new("0.0.1", old));
    assert_eq!(Builtins::with_originals(&user, old).start().error, None);
    change(&user, "posts/linuxcnc.post.toml", "# old", "# mine");
    change(&user, MACHINE, "# old", "# mine");
    change(&user, TOOLS, "# old", "# mine");
    Builtins::in_user_dir(&user).start();

    let mut s = open(&p, Some(&user));
    assert_eq!(count(&s, CODE_NEWER), 3, "{:?}", s.warnings);
    let o = post(&mut s, "fluut/linuxcnc@1").unwrap();
    let w = o
        .warnings
        .iter()
        .find(|w| w.kind == WarningKind::NewerOriginals);
    let w = w.expect("a warning");
    assert_eq!(w.count, 2);
    let text = w.details().join("\n");
    assert!(text.contains("the post `fluut/linuxcnc`"), "{text}");
    assert!(
        text.contains("the machine `fluut/generic-3axis-router`"),
        "{text}"
    );
    // The user keeps the files: no notice and no warning; the header stays.
    let b = Builtins::in_user_dir(&user);
    for f in s.built_in_files().iter().filter(|f| f.state.is_changed()) {
        b.keep_mine(&f.id).unwrap();
    }
    s.reload_definitions();
    assert_eq!(count(&s, CODE_NEWER), 0);
    let o = post(&mut s, "fluut/linuxcnc@1").unwrap();
    assert!(
        o.warnings
            .iter()
            .all(|w| w.kind != WarningKind::NewerOriginals)
    );
    assert!(o.files[0].contains("Changed built-in post: fluut/linuxcnc"));
}

#[test]
fn a_file_with_an_error_stops_what_uses_it() {
    let (p, user) = workspace("broken");
    let mut s = open(&p, Some(&user));
    change(
        &user,
        "posts/linuxcnc.post.toml",
        "id",
        "id = \"twice\"\nid",
    );
    s.reload_definitions();
    assert_eq!(count(&s, CODE_BROKEN), 1, "{:?}", s.warnings);
    let e = post(&mut s, "fluut/linuxcnc@1").unwrap_err();
    assert!(e.contains("linuxcnc.post.toml:"), "{e}");
    post(&mut s, "fluut/mach4@1").unwrap();
    // An error that only the finished post shows.
    Builtins::in_user_dir(&user)
        .reset("fluut/linuxcnc")
        .unwrap();
    let mach4 = user.join(FOLDER).join("posts/mach4.post.toml");
    let text = std::fs::read_to_string(&mach4).unwrap();
    std::fs::write(&mach4, format!("{text}\n[words.X]\ndecimals = \"three\"\n")).unwrap();
    s.reload_definitions();
    let e = post(&mut s, "fluut/mach4@1").unwrap_err();
    let at = format!("mach4.post.toml:{}: ", text.lines().count() + 3);
    assert!(e.contains(&at), "{e}");
    Builtins::in_user_dir(&user).reset("fluut/mach4").unwrap();
    post(&mut s, "fluut/linuxcnc@1").unwrap();
    // The machine: with the line, and without the advice for a missing one.
    change(&user, MACHINE, "[travel]", "[travel");
    s.reload_definitions();
    let e = post(&mut s, "fluut/linuxcnc@1").unwrap_err();
    assert!(e.contains("generic-3axis-router.machine.toml:"), "{e}");
    assert!(!e.contains("Add its file"), "{e}");
    // The tools.
    Builtins::in_user_dir(&user)
        .reset("fluut/generic-3axis-router")
        .unwrap();
    change(&user, TOOLS, "shape", "shapes = [\nshape");
    s.reload_tool_libraries();
    let e = post(&mut s, "fluut/linuxcnc@1").unwrap_err();
    assert!(e.contains("starter.tools.toml:"), "{e}");
    assert_eq!(count(&s, CODE_BROKEN), 1, "{:?}", s.warnings);
}

/// Results are of the tool and machine that they were made with: a change of
/// the file makes them stale, and the same text again does not.
#[test]
fn a_changed_tool_or_machine_makes_results_stale() {
    let (p, user) = workspace("stale");
    let mut s = open(&p, Some(&user));
    s.calculate(&Targets::All);
    assert!(!s.is_stale("t1"));
    s.reload_tool_libraries();
    s.reload_definitions();
    assert!(!s.is_stale("t1"));
    let before = s.tools.get("fluut/starter#flat-6").unwrap().diameter;
    change(&user, TOOLS, "diameter", "diameter = 6.5 #");
    s.reload_tool_libraries();
    // The first tool of the file is the one the project uses.
    assert_ne!(
        s.tools.get("fluut/starter#flat-6").unwrap().diameter,
        before
    );
    assert!(s.is_stale("t1"));
    s.calculate(&Targets::All);
    assert!(!s.is_stale("t1"));
    change(&user, MACHINE, "max_cut   = 10000", "max_cut   = 9000");
    s.reload_definitions();
    assert!(s.is_stale("t1"));
    // The original again: the result made with it is still there.
    let b = Builtins::in_user_dir(&user);
    b.reset("fluut/generic-3axis-router").unwrap();
    s.reload_definitions();
    assert!(!s.is_stale("t1"));
}

/// A new project reads the user folder too, also for the machines it offers.
#[test]
fn a_new_project_has_the_definitions_of_the_user_folder() {
    let (p, user) = workspace("new");
    change(&user, MACHINE, "Generic 3-axis router", "My router");
    let path = p.with_file_name("new.fluut");
    let names = |u: Option<&Path>| -> Vec<String> {
        let l = Session::new_project_machines_in(&path, u);
        l.into_iter().map(|m| m.name).collect()
    };
    assert!(names(Some(&user)).contains(&"My router".to_owned()));
    assert!(!names(None).contains(&"My router".to_owned()));
    let m = "fluut/generic-3axis-router@1";
    let mut s = Session::new_project_in(&path, DisplayUnit::Mm, m, Some(&user)).unwrap();
    assert_eq!(s.project_machine().unwrap().fields.name, "My router");
    change(&user, MACHINE, "My router", "Your router");
    s.reload_definitions();
    assert_eq!(s.project_machine().unwrap().fields.name, "Your router");
    assert!(s.built_in_files().iter().any(|f| f.state.is_changed()));
}
