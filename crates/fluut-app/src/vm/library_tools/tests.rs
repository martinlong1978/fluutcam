// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_model::library::Library;

const SHOP: &str = r#"# The shop's bits.
format = "fluut.tools/1"
id     = "shop/bits"
name   = "Shop bits"

[[tool]]
id       = "flat-6"  # the workhorse
name     = "6 mm flat"
number   = 1
shape    = "flat"
diameter = 6

  [[tool.preset]]
  material = "MDF"
  rpm      = 18000
  feed     = 2000

[[tool]]
id       = "ball-3"
name     = "3 mm ball"
number   = 2
shape    = "ball"
diameter = 3
"#;

/// A fresh folder holding project `tools/` and user `tools/` files.
fn folders(name: &str, project: &[(&str, &str)], user: &[(&str, &str)]) -> (PathBuf, PathBuf) {
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir()
        .join("fluut-app-library-tools")
        .join(format!("{name}-{}-{call}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (p, u) = (root.join("project"), root.join("user"));
    for (dir, files) in [(&p, project), (&u, user)] {
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        for (f, text) in files {
            std::fs::write(dir.join("tools").join(f), text).unwrap();
        }
    }
    (p, u)
}

pub(super) fn library(project: &Path, user: &Path) -> Library {
    let mut l = fluut_core::session::builtin_library();
    assert!(l.load_tools_dir(user, LayerKind::User).is_empty());
    assert!(l.load_tools_dir(project, LayerKind::Project).is_empty());
    l
}

fn entries(project: &Path, user: &Path) -> Vec<ToolEntry> {
    library(project, user)
        .tool_entries()
        .into_iter()
        .cloned()
        .collect()
}

fn named<'a>(rows: &'a [LibraryRow], id: &str, layer: LayerKind) -> &'a LibraryRow {
    rows.iter()
        .find(|r| r.id == id && r.layer == layer)
        .unwrap_or_else(|| panic!("{id} in {layer:?}"))
}

#[test]
fn rows_group_tools_by_library_and_name_the_layer() {
    let (p, u) = folders(
        "rows",
        &[("shop.toml", SHOP)],
        &[("mine.toml", &SHOP.replace("shop/bits", "user/mine"))],
    );
    let rows = rows(&entries(&p, &u));
    let layers: Vec<LayerKind> = rows.iter().map(|r| r.layer).collect();
    assert_eq!(
        layers,
        [LayerKind::BuiltIn, LayerKind::User, LayerKind::Project]
    );
    let starter = named(&rows, "fluut/starter", LayerKind::BuiltIn);
    assert!(starter.file.is_none() && !starter.editable());
    assert_eq!(starter.tools.len(), 5);
    let shop = named(&rows, "shop/bits", LayerKind::Project);
    assert!(shop.editable());
    assert_eq!(shop.reference, "shop/bits@1");
    assert_eq!(shop.name, "Shop bits");
    assert_eq!(
        shop.tools
            .iter()
            .map(|t| (t.id.as_str(), t.number))
            .collect::<Vec<_>>(),
        [("flat-6", 1), ("ball-3", 2)]
    );
    assert_eq!(shop.tools[0].summary(), "Flat, 6 mm, T1");
    assert!(rows.iter().all(|r| !r.overridden));
}

#[test]
fn a_library_a_nearer_layer_replaces_is_marked() {
    let (p, u) = folders(
        "over",
        &[("shop.toml", SHOP)],
        &[("shop.toml", &SHOP.replace("Shop bits", "From the user"))],
    );
    let rows = rows(&entries(&p, &u));
    assert!(named(&rows, "shop/bits", LayerKind::User).overridden);
    assert!(!named(&rows, "shop/bits", LayerKind::Project).overridden);
    // The same id with another version is another library.
    let (p, u) = folders(
        "over-version",
        &[(
            "shop.toml",
            &SHOP.replace("id     =", "version = \"2.0\"\nid     ="),
        )],
        &[("shop.toml", SHOP)],
    );
    let rows = self::rows(&entries(&p, &u));
    assert!(rows.iter().all(|r| !r.overridden));
}

#[test]
fn a_built_in_library_is_copied_to_either_folder_and_the_copy_has_a_new_id() {
    let (p, u) = folders("copy", &[], &[]);
    let rows = rows(&entries(&p, &u));
    let starter = named(&rows, "fluut/starter", LayerKind::BuiltIn);
    assert_eq!(
        destinations(starter),
        [Destination::Project, Destination::User]
    );
    let made = copy_in(starter, &rows, Destination::Project, &p, Some(&u)).unwrap();
    assert_eq!(made.id, "user/starter-copy");
    assert_eq!(made.file, p.join("tools/starter-copy.toml"));
    let lib = ToolLibrary::parse(&std::fs::read_to_string(&made.file).unwrap())
        .unwrap()
        .0;
    assert_eq!(lib.id, "user/starter-copy");
    assert_eq!(lib.tools.len(), 5);
    // A second copy gets the next free name, in the user folder.
    let rows = self::rows(&entries(&p, &u));
    let made = copy_in(starter, &rows, Destination::User, &p, Some(&u)).unwrap();
    assert_eq!(made.id, "user/starter-copy-2");
    assert_eq!(made.file, u.join("tools/starter-copy-2.toml"));
    // No user folder: refused.
    assert!(copy_in(starter, &rows, Destination::User, &p, None).is_err());
}

#[test]
fn a_project_library_is_copied_to_the_user_folder_and_back() {
    let (p, u) = folders("copy-over", &[("shop.toml", SHOP)], &[]);
    let rows = rows(&entries(&p, &u));
    let shop = named(&rows, "shop/bits", LayerKind::Project);
    assert_eq!(destinations(shop), [Destination::User]);
    let made = copy_in(shop, &rows, Destination::User, &p, Some(&u)).unwrap();
    assert_eq!(made.id, "user/bits-copy");
    let text = std::fs::read_to_string(&made.file).unwrap();
    assert!(text.contains("# The shop's bits."));
    let rows = self::rows(&entries(&p, &u));
    let mine = named(&rows, "user/bits-copy", LayerKind::User);
    assert_eq!(destinations(mine), [Destination::Project]);
    assert_eq!(mine.name, "Copy of Shop bits");
}

fn editor(rows: &[LibraryRow], entries: &[ToolEntry], lib: &str, tool: &str) -> ToolEditor {
    let row = rows.iter().find(|r| r.id == lib).unwrap();
    ToolEditor::open(row, tool, entries).unwrap()
}

#[test]
fn a_built_in_tool_is_read_only() {
    let (p, u) = folders("ro", &[], &[]);
    let e = entries(&p, &u);
    let rows = rows(&e);
    let mut ed = editor(&rows, &e, "fluut/starter", "flat-6");
    assert!(ed.read_only());
    ed.edit(ToolField::Name, |f| f.name = "x".into());
    assert!(!ed.is_dirty());
    assert_eq!(ed.save().unwrap_err(), SaveError::ReadOnly);
}

#[test]
fn a_tool_is_edited_saved_and_the_comments_stay() {
    let (p, u) = folders("edit", &[("shop.toml", SHOP)], &[]);
    let e = entries(&p, &u);
    let rows = rows(&e);
    let mut ed = editor(&rows, &e, "shop/bits", "flat-6");
    assert!(!ed.read_only() && !ed.is_dirty());
    ed.edit(ToolField::Name, |f| f.name = "6 mm router bit".into());
    ed.edit(ToolField::Diameter, |f| f.diameter = "6.35".into());
    ed.edit(ToolField::Preset(0, PresetField::Feed), |f| {
        f.presets[0].texts.insert(PresetField::Feed, "2400".into());
    });
    assert!(ed.is_dirty() && ed.errors().is_empty());
    let file = ed.save().unwrap();
    assert!(!ed.is_dirty());
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("# The shop's bits.") && text.contains("# the workhorse"));
    let lib = ToolLibrary::parse(&text).unwrap().0;
    let t = lib.tool("flat-6").unwrap();
    assert_eq!(t.name, "6 mm router bit");
    assert_eq!(t.diameter, 6.35);
    assert_eq!(t.presets[0].feed, Some(2400.0));
    assert_eq!(t.presets[0].rpm, Some(18000.0));
    // The other tool is as it was.
    assert_eq!(lib.tool("ball-3").unwrap().name, "3 mm ball");
}

#[test]
fn the_roughing_stepover_is_shown_saved_and_cleared() {
    let (p, u) = folders("rough", &[("shop.toml", SHOP)], &[]);
    let field = ToolField::Preset(0, PresetField::StepoverRough);
    assert_eq!(field.unit(), "mm");
    for (typed, want) in [("1.75", Some(1.75)), ("", None)] {
        let e = entries(&p, &u);
        let rows = rows(&e);
        let mut ed = editor(&rows, &e, "shop/bits", "flat-6");
        ed.edit(field, |f| {
            let texts = &mut f.presets[0].texts;
            texts.insert(PresetField::StepoverRough, typed.into());
        });
        let file = ed.save().unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.contains("stepover_rough"), want.is_some(), "{text}");
        let lib = ToolLibrary::parse(&text).unwrap().0;
        let t = lib.tool("flat-6").unwrap();
        assert_eq!(t.presets[0].stepover_rough, want);
        let form = ToolForm::of(t);
        assert_eq!(form.text(field), Some(typed));
    }
}

#[test]
fn a_wrong_entry_has_its_error_and_is_not_saved() {
    let (p, u) = folders("wrong", &[("shop.toml", SHOP)], &[]);
    let e = entries(&p, &u);
    let rows = rows(&e);
    let mut ed = editor(&rows, &e, "shop/bits", "flat-6");
    ed.edit(ToolField::Diameter, |f| f.diameter = "wide".into());
    ed.edit(ToolField::Number, |f| f.number = "-1".into());
    ed.edit(ToolField::HolderDiameter, |f| {
        f.holder_diameter = "20".into()
    });
    let errors = ed.errors();
    assert!(errors.contains_key(&ToolField::Diameter));
    assert!(errors.contains_key(&ToolField::Number));
    assert!(errors.contains_key(&ToolField::HolderLength), "{errors:?}");
    assert!(matches!(ed.save(), Err(SaveError::Invalid(_))));
    assert_eq!(
        std::fs::read_to_string(p.join("tools/shop.toml")).unwrap(),
        SHOP
    );
    // Zero is no diameter either.
    ed.edit(ToolField::Diameter, |f| f.diameter = "0".into());
    assert!(ed.errors().contains_key(&ToolField::Diameter));
}

#[test]
fn undo_and_redo_step_through_the_form() {
    let (p, u) = folders("undo", &[("shop.toml", SHOP)], &[]);
    let e = entries(&p, &u);
    let rows = rows(&e);
    let mut ed = editor(&rows, &e, "shop/bits", "flat-6");
    assert!(!ed.can_undo());
    ed.edit(ToolField::Name, |f| f.name.push('a'));
    ed.edit(ToolField::Name, |f| f.name.push('b'));
    ed.edit(ToolField::Shape, |f| f.shape = ToolShape::Ball);
    assert!(ed.can_undo() && !ed.can_redo());
    ed.undo();
    assert_eq!(ed.form.shape, ToolShape::Flat);
    ed.undo();
    assert_eq!(ed.form.name, "6 mm flat");
    assert!(!ed.is_dirty());
    ed.redo();
    assert_eq!(ed.form.name, "6 mm flatab");
}

#[test]
fn a_tool_is_added_and_deleted_in_an_editable_library_only() {
    let (p, u) = folders("add", &[("shop.toml", SHOP)], &[]);
    let e = entries(&p, &u);
    let rows = rows(&e);
    let shop = named(&rows, "shop/bits", LayerKind::Project);
    assert_eq!(add_tool(shop).unwrap(), "new-tool");
    let text = std::fs::read_to_string(p.join("tools/shop.toml")).unwrap();
    let lib = ToolLibrary::parse(&text).unwrap().0;
    assert_eq!(lib.tools.len(), 3);
    let t = lib.tool("new-tool").unwrap();
    assert_eq!((t.number, t.diameter), (3, 6.0));
    // The same row once more, as while a job runs: another id (#131).
    assert_eq!(add_tool(shop).unwrap(), "new-tool-2");
    delete_tool(shop, "new-tool-2").unwrap();
    // Read again: the next one has the next id.
    let rows = self::rows(&entries(&p, &u));
    let shop = named(&rows, "shop/bits", LayerKind::Project);
    assert_eq!(add_tool(shop).unwrap(), "new-tool-2");
    let rows = self::rows(&entries(&p, &u));
    let shop = named(&rows, "shop/bits", LayerKind::Project);
    delete_tool(shop, "flat-6").unwrap();
    let text = std::fs::read_to_string(p.join("tools/shop.toml")).unwrap();
    let lib = ToolLibrary::parse(&text).unwrap().0;
    assert!(lib.tool("flat-6").is_none());
    assert_eq!(lib.tools.len(), 3);
    assert!(text.contains("# The shop's bits."));
    // Built-in: refused.
    let starter = named(&rows, "fluut/starter", LayerKind::BuiltIn);
    assert!(add_tool(starter).is_err());
    assert!(delete_tool(starter, "flat-6").is_err());
}

#[test]
fn the_window_follows_the_selection_and_asks_before_dropping_changes() {
    let (p, u) = folders("window", &[("shop.toml", SHOP)], &[]);
    let e = entries(&p, &u);
    let rows = rows(&e);
    let mut w = ToolsWindow::default();
    w.show();
    w.sync(&rows, &e, &Default::default());
    // The first library is selected, with no tool.
    let first = rows[0].key.clone();
    assert_eq!(w.selected.as_ref().unwrap().library, first);
    assert!(w.editor.is_none());
    let shop = named(&rows, "shop/bits", LayerKind::Project).key.clone();
    w.select(&shop, Some("flat-6"));
    w.sync(&rows, &e, &Default::default());
    let ed = w.editor.as_mut().unwrap();
    ed.edit(ToolField::Name, |f| f.name = "changed".into());
    w.select(&shop, Some("ball-3"));
    assert_eq!(
        w.confirm,
        Some(Pending::Select(Selected {
            library: shop.clone(),
            tool: Some("ball-3".into())
        }))
    );
    w.keep_editing();
    assert_eq!(w.selected.as_ref().unwrap().tool.as_deref(), Some("flat-6"));
    w.close();
    assert_eq!(w.confirm, Some(Pending::Close));
    assert!(w.open);
    w.discard();
    assert!(!w.open && w.editor.is_none());
    // A tool that is gone shows its library.
    w.show();
    w.select(&shop, Some("flat-6"));
    w.sync(&rows, &e, &Default::default());
    delete_tool(named(&rows, "shop/bits", LayerKind::Project), "flat-6").unwrap();
    let e2 = entries(&p, &u);
    let rows2 = self::rows(&e2);
    w.sync(&rows2, &e2, &Default::default());
    assert_eq!(w.selected.as_ref().unwrap().tool, None);
}

/// The file changed after the editor was opened (#154): Save would write the
/// old values back.
#[test]
fn a_tool_that_changed_since_it_was_opened_is_not_saved_over() {
    let (p, u) = folders("stale", &[("shop.toml", SHOP)], &[]);
    let old = entries(&p, &u);
    let rows = rows(&old);
    let mut first = editor(&rows, &old, "shop/bits", "flat-6");
    first.edit(ToolField::Diameter, |f| f.diameter = "5.9".into());
    let file = first.save().unwrap();
    let newer = std::fs::read_to_string(&file).unwrap();
    // The library has not read the file again: this shows 6 mm.
    let mut late = editor(&rows, &old, "shop/bits", "flat-6");
    late.edit(ToolField::Name, |f| f.name = "Late".into());
    assert!(late.save().is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
    // Another tool of the same file is not in the way.
    let mut other = editor(&rows, &old, "shop/bits", "ball-3");
    other.edit(ToolField::Name, |f| f.name = "Ball".into());
    other.save().unwrap();
    // Nor is what the editor saved itself.
    first.edit(ToolField::Name, |f| f.name = "Mine".into());
    first.save().unwrap();
}
