// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_model::library::DefKind;

const MINE: &str = r#"# A shop post.
format  = "fluut.post/1"
id      = "shop/mine"
version = "1.2"
name    = "Shop LinuxCNC"
extends = "fluut/linuxcnc@1"

[tested]
by   = "tester"
with = "LinuxCNC 2.9"
"#;

struct Setup {
    project: PathBuf,
    user: PathBuf,
    defs: Vec<Entry>,
    warnings: Vec<Diagnostic>,
}

/// Fresh project and user folders holding `posts/` files, loaded over the
/// built-in posts.
fn setup(name: &str, project: &[(&str, &str)], user: &[(&str, &str)]) -> Setup {
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir()
        .join("fluut-app-library-posts")
        .join(format!("{name}-{}-{call}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (p, u) = (root.join("project"), root.join("user"));
    for (dir, files) in [(&p, project), (&u, user)] {
        std::fs::create_dir_all(dir.join("posts")).unwrap();
        for (f, text) in files {
            std::fs::write(dir.join("posts").join(f), text).unwrap();
        }
    }
    let mut l = fluut_core::session::builtin_library();
    let mut warnings = l.load_defs_dir(&u, LayerKind::User);
    warnings.extend(l.load_defs_dir(&p, LayerKind::Project));
    let defs = l
        .entries()
        .iter()
        .filter(|e| e.kind == DefKind::Post)
        .cloned()
        .collect();
    Setup {
        project: p,
        user: u,
        defs,
        warnings,
    }
}

impl Setup {
    fn rows(&self) -> Vec<PostRow> {
        rows(&self.defs, &self.warnings, &self.project, Some(&self.user))
    }
}

fn named<'a>(rows: &'a [PostRow], id: &str, layer: LayerKind) -> &'a PostRow {
    rows.iter()
        .find(|r| r.id == id && r.layer == layer)
        .unwrap_or_else(|| panic!("{id} in {layer:?}"))
}

#[test]
fn rows_say_layer_version_axes_and_the_untested_badge() {
    let s = setup("rows", &[("mine.post.toml", MINE)], &[]);
    let rows = s.rows();
    // The built-in posts, no mixins, and the project's.
    let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "fluut/centroid",
            "fluut/centroid-4x",
            "fluut/fluidnc",
            "fluut/fluidnc-4x",
            "fluut/gcode",
            "fluut/grbl",
            "fluut/grblhal",
            "fluut/grblhal-4x",
            "fluut/linuxcnc",
            "fluut/linuxcnc-4x",
            "fluut/mach3",
            "fluut/mach3-4x",
            "fluut/mach4",
            "fluut/mach4-4x",
            "fluut/marlin",
            "fluut/masso",
            "fluut/masso-4x",
            "fluut/pathpilot",
            "fluut/pathpilot-4x",
            "fluut/planetcnc",
            "fluut/reprap",
            "fluut/reprap-4x",
            "fluut/uccnc",
            "fluut/uccnc-4x",
            "shop/mine"
        ]
    );
    let g = named(&rows, "fluut/gcode", LayerKind::BuiltIn);
    assert!(!g.editable() && g.file.is_none());
    assert_eq!(g.axes, ["X", "Y", "Z"]);
    assert_eq!(g.extension, "nc");
    assert_eq!(g.untested.as_deref(), Some("untested"));
    assert_eq!(g.version, "1.10");
    assert_eq!(g.name, "RS-274/NGC G-code");
    let four = named(&rows, "fluut/linuxcnc-4x", LayerKind::BuiltIn);
    assert_eq!(four.axes, ["X", "Y", "Z", "A"]);
    let mine = named(&rows, "shop/mine", LayerKind::Project);
    assert!(mine.editable());
    assert_eq!(mine.reference, "shop/mine@1");
    assert_eq!(mine.name, "Shop LinuxCNC");
    // It says a tester ran its programs: no badge.
    assert_eq!(mine.untested, None);
    assert!(mine.problems.is_empty());
}

#[test]
fn a_post_a_nearer_layer_replaces_is_marked() {
    let s = setup(
        "override",
        &[("mine.post.toml", MINE)],
        &[("mine.post.toml", MINE)],
    );
    let rows = s.rows();
    assert!(named(&rows, "shop/mine", LayerKind::User).overridden);
    assert!(!named(&rows, "shop/mine", LayerKind::Project).overridden);
}

#[test]
fn a_post_that_does_not_load_shows_the_loaders_lines() {
    // Valid TOML, a post the loader refuses: it extends one that is not there.
    let missing = MINE.replace("fluut/linuxcnc@1", "shop/nowhere@1");
    // Not TOML at all: the line of the mistake is in the message.
    let garbled = "format = \"fluut.post/1\"\nid = \"shop/bad\"\nversion = [\n";
    let s = setup(
        "broken",
        &[("mine.post.toml", &missing), ("bad.post.toml", garbled)],
        &[],
    );
    let rows = s.rows();
    let mine = named(&rows, "shop/mine", LayerKind::Project);
    assert!(!mine.problems.is_empty());
    assert!(mine.axes.is_empty());
    assert!(
        mine.problems.join(" ").contains("nowhere"),
        "{:?}",
        mine.problems
    );
    // The unreadable file is a row of its own, in the project layer.
    let bad = rows.iter().find(|r| r.id == "bad").unwrap();
    assert_eq!(bad.layer, LayerKind::Project);
    assert!(bad.editable());
    assert!(
        bad.problems.iter().any(|l| l.contains("line")),
        "{:?}",
        bad.problems
    );
    assert!(destinations(bad).is_empty());
}

#[test]
fn a_built_in_post_is_copied_to_either_folder_without_the_testing_claim() {
    let s = setup("copy", &[], &[]);
    let rows = s.rows();
    let gcode = named(&rows, "fluut/gcode", LayerKind::BuiltIn);
    assert_eq!(
        destinations(gcode),
        [Destination::Project, Destination::User]
    );
    let made = copy_in(
        gcode,
        &rows,
        Destination::Project,
        &s.project,
        Some(&s.user),
    )
    .unwrap();
    assert_eq!(made.id, "user/gcode-copy");
    assert_eq!(
        made.file,
        s.project.join("posts").join("gcode-copy.post.toml")
    );
    let text = std::fs::read_to_string(&made.file).unwrap();
    assert!(
        text.contains("id      = \"user/gcode-copy\"") || text.contains("id = \"user/gcode-copy\"")
    );
    // The copy is a post of the project that loads.
    let mut l = fluut_core::session::builtin_library();
    assert!(l.load_defs_dir(&s.project, LayerKind::Project).is_empty());
    let copy = Setup {
        defs: l
            .entries()
            .iter()
            .filter(|e| e.kind == DefKind::Post)
            .cloned()
            .collect(),
        ..setup("copy-b", &[], &[])
    };
    let rows = copy.rows();
    let c = named(&rows, "user/gcode-copy", LayerKind::Project);
    assert!(c.problems.is_empty(), "{:?}", c.problems);
    assert_eq!(c.name, "Copy of RS-274/NGC G-code");
    assert_eq!(c.version, "1.0");
    // The next copy takes the next free name; to the user folder.
    let made = copy_in(gcode, &rows, Destination::User, &s.project, Some(&s.user)).unwrap();
    assert_eq!(made.id, "user/gcode-copy-2");
    assert_eq!(
        made.file,
        s.user.join("posts").join("gcode-copy-2.post.toml")
    );
    assert!(copy_in(gcode, &rows, Destination::User, &s.project, None).is_err());
}

#[test]
fn a_project_post_is_renamed_and_deleted_and_a_built_in_one_is_not() {
    let s = setup("edit", &[("mine.post.toml", MINE)], &[]);
    let rows = s.rows();
    let mine = named(&rows, "shop/mine", LayerKind::Project);
    assert_eq!(destinations(mine), [Destination::User]);
    rename(mine, "  Shop mill  ").unwrap();
    let text = std::fs::read_to_string(mine.file.clone().unwrap()).unwrap();
    assert!(text.contains("name    = \"Shop mill\"") || text.contains("name = \"Shop mill\""));
    assert!(text.contains("# A shop post.") && text.contains("id      = \"shop/mine\""));
    assert!(rename(mine, "   ").is_err());
    delete(mine).unwrap();
    assert!(!mine.file.clone().unwrap().exists());
    let gcode = named(&rows, "fluut/gcode", LayerKind::BuiltIn);
    assert!(rename(gcode, "x").is_err());
    assert!(delete(gcode).is_err());
}

#[test]
fn the_window_keeps_a_row_selected_and_fills_the_rename_field() {
    let s = setup("window", &[("mine.post.toml", MINE)], &[]);
    let rows = s.rows();
    let mut w = PostsWindow::default();
    w.show();
    w.sync(&rows);
    assert_eq!(w.selected.as_deref(), Some("fluut/centroid"));
    assert_eq!(w.rename_text, "Centroid CNC12");
    let mine = named(&rows, "shop/mine", LayerKind::Project);
    w.select(&mine.key);
    w.sync(&rows);
    assert_eq!(w.rename_text, "Shop LinuxCNC");
    w.delete = Some(mine.key.clone());
    w.select("fluut/grbl");
    assert!(w.delete.is_none());
    // The selected file went away: the first row is shown.
    w.select(&mine.key);
    let fewer: Vec<PostRow> = rows.iter().filter(|r| r.key != mine.key).cloned().collect();
    w.sync(&fewer);
    assert_eq!(w.selected.as_deref(), Some("fluut/centroid"));
    w.close();
    assert!(!w.open);
}
