// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_model::library::{DefKind, LayerKind, Library};
use fluut_model::machine::BUILTIN_MACHINES;
use fluut_model::project::{Project, Setup, SetupKind};

const SHOP: &str = r#"# The shop's router.
format  = "fluut.machine/1"
id      = "shop/router-4x"
version = "1.0"
name    = "Router with rotary axis"
post    = "shop/linuxcnc-4x@1"

[spindle]
rpm = [6000, 24000]   # from the manual

[feed]
max_cut   = 10000
max_rapid = 15000

[[axis.rotary]]
name        = "A"
parallel_to = "X"
centre      = [0, 0, 0]
continuous  = true

[tool_changer]
kind = "manual"
"#;

/// A temporary project folder with `machines/` holding `files`: a new one
/// for each call, as tests that share a name run at the same time.
pub(crate) fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir()
        .join("fluut-app-machines")
        .join(format!("{name}-{}-{call}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("machines")).unwrap();
    for (f, text) in files {
        std::fs::write(d.join("machines").join(f), text).unwrap();
    }
    d
}

fn library(dir: &Path) -> Library {
    let mut lib = Library::new();
    for (id, text) in BUILTIN_MACHINES {
        lib.add(DefKind::Machine, LayerKind::BuiltIn, id, text)
            .unwrap();
    }
    assert!(lib.load_defs_dir(dir, LayerKind::Project).is_empty());
    lib
}

pub(super) fn defs(dir: &Path) -> Vec<Entry> {
    library(dir)
        .entries()
        .iter()
        .filter(|e| e.kind == DefKind::Machine)
        .cloned()
        .collect()
}

/// A project on `machine` with two Setups, which use it (#95).
fn on(machine: &str) -> Project {
    let mut p = Project::new("P", machine);
    for (i, name) in ["Top", "Bottom"].iter().enumerate() {
        let mut s = Setup::new(&format!("s{i}"), name);
        s.kind = Some(SetupKind::ThreeAxis);
        p.setups.push(s.into());
    }
    p
}

fn project() -> Project {
    on("fluut/generic-3axis-router@1")
}

fn row<'a>(rows: &'a [MachineRow], id: &str) -> &'a MachineRow {
    rows.iter().find(|r| r.id == id).unwrap()
}

fn editor_for(dir: &Path, id: &str, p: &Project) -> MachineEditor {
    let d = defs(dir);
    let rows = rows(&d, p);
    MachineEditor::open(row(&rows, id), &d, crate::posts::choices(), DisplayUnit::Mm).unwrap()
}

#[test]
fn rows_list_the_built_in_machines_then_the_project_ones_and_the_projects() {
    let dir = folder("rows", &[("router-4x.machine.toml", SHOP)]);
    let p = on("shop/router-4x@1");
    let rows = rows(&defs(&dir), &p);
    let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "fluut/generic-3axis-router",
            "fluut/generic-4axis-router",
            "shop/router-4x"
        ]
    );
    let shop = row(&rows, "shop/router-4x");
    assert!(!shop.builtin);
    assert_eq!(shop.reference, "shop/router-4x@1");
    assert_eq!(shop.name, "Router with rotary axis");
    // The project's machine, which every Setup uses (#95).
    assert_eq!(shop.used_by, ["The project"]);
    assert!(shop.rotary);
    assert!(
        shop.file
            .as_ref()
            .unwrap()
            .ends_with("router-4x.machine.toml")
    );
    let generic = row(&rows, "fluut/generic-3axis-router");
    assert!(generic.builtin && generic.file.is_none());
    assert!(generic.used_by.is_empty());
    assert!(row(&rows, "fluut/generic-4axis-router").used_by.is_empty());
    assert!(rows.iter().all(|r| r.problem.is_none()));
}

#[test]
fn a_machine_whose_parent_is_missing_says_so() {
    let bad = "format = \"fluut.machine/1\"\nid = \"user/bad\"\nversion = \"1.0\"\nname = \"Bad\"\nextends = \"user/nothing@1\"\n";
    let dir = folder("problem", &[("bad.machine.toml", bad)]);
    let rows = rows(&defs(&dir), &project());
    let r = row(&rows, "user/bad");
    assert!(r.problem.as_deref().unwrap().contains("user/nothing@1"));
    assert!(
        MachineEditor::open(r, &defs(&dir), crate::posts::choices(), DisplayUnit::Mm).is_none()
    );
}

#[test]
fn the_form_shows_the_machine_in_the_project_unit() {
    let dir = folder("form", &[]);
    let e = editor_for(&dir, "fluut/generic-3axis-router", &project());
    assert!(e.read_only());
    assert_eq!(e.form.name, "Generic 3-axis router");
    assert_eq!(e.form.travel[0], ["0".to_owned(), "1000".to_owned()]);
    assert_eq!(e.form.max_cut, "10000");
    assert_eq!(e.form.post, "fluut/gcode@1");
    let d = defs(&dir);
    let rows = rows(&d, &project());
    let row = row(&rows, "fluut/generic-3axis-router");
    let inch = MachineEditor::open(row, &d, crate::posts::choices(), DisplayUnit::Inch).unwrap();
    assert_eq!(inch.form.travel[2], ["-5.9055".to_owned(), "0".to_owned()]);
    // 10000 mm/min in in/min.
    assert_eq!(inch.form.max_cut, "393.7008");
    assert_eq!(inch.form.rpm, ["6000".to_owned(), "24000".to_owned()]);
}

#[test]
fn a_built_in_machine_cannot_be_edited() {
    let dir = folder("ro", &[]);
    let mut e = editor_for(&dir, "fluut/generic-3axis-router", &project());
    e.edit(Field::Name, |f| f.name = "Mine".into());
    assert_eq!(e.form.name, "Generic 3-axis router");
    assert!(!e.can_undo() && !e.is_dirty());
    assert!(matches!(
        e.save(&[], crate::posts::choices(), &[]),
        Err(SaveError::ReadOnly)
    ));
}

#[test]
fn typing_in_one_field_is_one_undo_step_and_redo_brings_it_back() {
    let dir = folder("undo", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    for t in ["R", "Ro", "Rou"] {
        e.edit(Field::Name, |f| f.name = t.into());
    }
    e.edit(Field::MaxCut, |f| f.max_cut = "9".into());
    e.edit(Field::MaxCut, |f| f.max_cut = "90".into());
    assert!(e.is_dirty());
    e.undo();
    assert_eq!(
        (e.form.name.as_str(), e.form.max_cut.as_str()),
        ("Rou", "10000")
    );
    e.undo();
    assert_eq!(e.form.name, "Router with rotary axis");
    assert!(!e.can_undo() && !e.is_dirty());
    e.redo();
    e.redo();
    assert_eq!(e.form.max_cut, "90");
    assert!(!e.can_redo());
    // Leaving the field ends the step: the next change is its own.
    e.end_typing();
    e.edit(Field::MaxCut, |f| f.max_cut = "900".into());
    e.undo();
    assert_eq!(e.form.max_cut, "90");
}

#[test]
fn choices_and_axes_are_one_step_each() {
    let dir = folder("steps", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.edit(Field::Changer, |f| f.changer = ChangerKind::Atc);
    e.edit(Field::Changer, |f| f.changer = ChangerKind::None);
    e.add_axis();
    e.add_axis();
    assert_eq!(e.form.axes.len(), 3);
    assert_eq!(e.form.axes[1].name, "B");
    e.remove_axis(0);
    assert_eq!(e.form.axes[0].name, "B");
    e.undo();
    assert_eq!(e.form.axes.len(), 3);
    e.undo();
    e.undo();
    assert_eq!(e.form.axes.len(), 1);
    e.undo();
    assert_eq!(e.form.changer, ChangerKind::Atc);
}

#[test]
fn each_field_is_checked_with_its_own_message() {
    let dir = folder("check", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    let taken = [
        "fluut/generic-3axis-router".to_owned(),
        "user/other".to_owned(),
    ];
    let check = |e: &MachineEditor| e.form.spec(DisplayUnit::Mm, &taken).unwrap_err();
    e.edit(Field::Id, |f| f.id = "user/other".into());
    e.edit(Field::Name, |f| f.name = "  ".into());
    e.edit(Field::Travel(0, 0), |f| {
        f.travel[0] = ["10".into(), "5".into()]
    });
    e.edit(Field::Travel(1, 0), |f| {
        f.travel[1] = ["0".into(), String::new()]
    });
    e.edit(Field::Rpm(0), |f| f.rpm = ["-1".into(), "x".into()]);
    e.edit(Field::MaxCut, |f| f.max_cut = "0".into());
    e.edit(Field::Changer, |f| f.changer = ChangerKind::Atc);
    e.edit(Field::Slots, |f| f.slots = "2.5".into());
    let errs = check(&e);
    for f in [
        Field::Id,
        Field::Name,
        Field::Travel(0, 1),
        Field::Travel(1, 1),
        Field::Rpm(0),
        Field::Rpm(1),
        Field::MaxCut,
        Field::Slots,
    ] {
        assert!(errs.contains_key(&f), "{f:?} in {errs:?}");
    }
    assert!(!errs.contains_key(&Field::MaxRapid));
    for (id, why) in [
        ("fluut/mine", Field::Id),
        ("has space", Field::Id),
        ("a@1", Field::Id),
        ("", Field::Id),
    ] {
        e.edit(Field::Id, |f| f.id = id.into());
        assert!(check(&e).contains_key(&why), "{id}");
    }
}

#[test]
fn rotary_axes_are_checked() {
    let dir = folder("axes", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.add_axis();
    e.edit(Field::Axis(1, AxisField::Name), |f| {
        f.axes[1].name = "A".into()
    });
    e.edit(Field::Axis(1, AxisField::Continuous), |f| {
        f.axes[1].continuous = false;
    });
    e.edit(Field::Axis(1, AxisField::Centre(2)), |f| {
        f.axes[1].centre[2] = "low".into();
    });
    e.edit(Field::Axis(1, AxisField::Clamp), |f| {
        f.axes[1].clamp = "M10\nM0".into()
    });
    let errs = e.form.spec(DisplayUnit::Mm, &[]).unwrap_err();
    for f in [
        AxisField::Name,
        AxisField::Centre(2),
        AxisField::Limit(0),
        AxisField::Limit(1),
        AxisField::Clamp,
    ] {
        assert!(errs.contains_key(&Field::Axis(1, f)), "{f:?} in {errs:?}");
    }
    e.edit(Field::Axis(1, AxisField::Name), |f| {
        f.axes[1].name = "Q".into()
    });
    assert!(
        e.form
            .spec(DisplayUnit::Mm, &[])
            .unwrap_err()
            .contains_key(&Field::Axis(1, AxisField::Name))
    );
    // A valid second axis with limits and codes.
    e.edit(Field::Axis(1, AxisField::Name), |f| {
        let a = &mut f.axes[1];
        a.name = "B".into();
        a.parallel_to = "Y".into();
        a.centre[2] = "-50".into();
        a.limits = ["-90".into(), "90".into()];
        a.clamp = "M10".into();
        a.direction = Direction::LeftHand;
    });
    // One clamp code needs the other (#69): the error is at the empty one.
    let errs = e.form.spec(DisplayUnit::Mm, &[]).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs.contains_key(&Field::Axis(1, AxisField::Unclamp)));
    e.edit(Field::Axis(1, AxisField::Unclamp), |f| {
        f.axes[1].unclamp = "M11".into()
    });
    let spec = e.form.spec(DisplayUnit::Mm, &[]).unwrap();
    let b = &spec.rotary[1];
    assert_eq!((b.name.as_str(), b.parallel_to.as_str()), ("B", "Y"));
    assert_eq!(b.limits_deg, [-90.0, 90.0]);
    assert_eq!(b.clamp.as_deref(), Some("M10"));
    assert_eq!(b.unclamp.as_deref(), Some("M11"));
    assert_eq!(b.direction, Direction::LeftHand);
}

#[test]
fn entries_take_units_and_arithmetic() {
    let dir = folder("units", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.edit(Field::Travel(0, 1), |f| {
        f.travel[0] = ["0".into(), "48in".into()]
    });
    e.edit(Field::MaxCut, |f| f.max_cut = "2*3000".into());
    let s = e.form.spec(DisplayUnit::Mm, &[]).unwrap();
    assert_eq!(s.travel[0], Some([0.0, 48.0 * 25.4]));
    assert_eq!(s.max_cut, Some(6000.0));
    // A project in inches reads plain numbers as inches.
    let s = e.form.spec(DisplayUnit::Inch, &[]).unwrap();
    assert_eq!(s.max_cut, Some(6000.0 * 25.4));
}

#[test]
fn save_writes_the_file_keeps_its_comments_and_undo_stays_in_the_window() {
    let dir = folder("save", &[("router-4x.machine.toml", SHOP)]);
    let file = dir.join("machines/router-4x.machine.toml");
    let d = defs(&dir);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.edit(Field::MaxCut, |f| f.max_cut = "8000".into());
    e.edit(Field::Travel(2, 0), |f| {
        f.travel[2] = ["-200".into(), "0".into()]
    });
    let saved = e.save(&d, crate::posts::choices(), &[]).unwrap();
    assert_eq!(saved, file);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("max_cut   = 8000"), "{text}");
    assert!(text.contains("z = [-200, 0]"), "{text}");
    assert!(
        text.contains("rpm = [6000, 24000]   # from the manual"),
        "{text}"
    );
    assert!(text.starts_with("# The shop's router."), "{text}");
    assert!(!e.is_dirty());
    // The library reads it back with the new values.
    let rows = rows(&defs(&dir), &project());
    let again = MachineEditor::open(
        row(&rows, "shop/router-4x"),
        &defs(&dir),
        crate::posts::choices(),
        DisplayUnit::Mm,
    )
    .unwrap();
    assert_eq!(again.form, e.form);
    // Undo still steps back in the form; the file changes on the next save.
    assert!(e.can_undo());
    e.undo();
    assert!(e.is_dirty());
}

#[test]
fn save_refuses_a_form_with_errors_and_leaves_the_file() {
    let dir = folder("refuse", &[("router-4x.machine.toml", SHOP)]);
    let file = dir.join("machines/router-4x.machine.toml");
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.edit(Field::MaxCut, |f| f.max_cut = "fast".into());
    assert!(matches!(
        e.save(&defs(&dir), crate::posts::choices(), &[]),
        Err(SaveError::Invalid(_))
    ));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), SHOP);
    assert!(e.is_dirty());
}

#[test]
fn the_id_of_the_project_machine_is_locked() {
    let dir = folder("locked", &[("router-4x.machine.toml", SHOP)]);
    let used = editor_for(&dir, "shop/router-4x", &on("shop/router-4x@1"));
    assert!(used.id_locked);
    let free = editor_for(&dir, "shop/router-4x", &project());
    assert!(!free.id_locked);
    let mut used = used;
    used.edit(Field::Id, |f| f.id = "shop/other".into());
    assert_eq!(used.form.id, "shop/router-4x");
}

#[test]
fn new_from_a_built_in_machine_extends_it() {
    let dir = folder("new-builtin", &[]);
    let d = defs(&dir);
    let rows = rows(&d, &project());
    let made = new_from(row(&rows, "fluut/generic-4axis-router"), &rows, &dir).unwrap();
    assert_eq!(made.id, "user/generic-4axis-router-copy");
    assert_eq!(
        made.file,
        dir.join("machines")
            .join("generic-4axis-router-copy.machine.toml")
    );
    let text = std::fs::read_to_string(&made.file).unwrap();
    assert!(
        text.contains("extends = \"fluut/generic-4axis-router@1\""),
        "{text}"
    );
    assert!(
        text.contains("name    = \"Generic router with rotary axis (copy)\""),
        "{text}"
    );
    // It loads, has the parent's axis, and is not read-only.
    let d = defs(&dir);
    let rows = super::rows(&d, &project());
    let r = row(&rows, "user/generic-4axis-router-copy");
    assert!(r.rotary && !r.builtin);
    let mut e = MachineEditor::open(r, &d, crate::posts::choices(), DisplayUnit::Mm).unwrap();
    assert!(!e.read_only());
    assert_eq!(e.parent.as_ref().unwrap().id, "fluut/generic-4axis-router");
    // Saving an unchanged copy writes nothing new: the parent's values stay
    // with the parent.
    e.edit(Field::MaxRapid, |f| f.max_rapid = "20000".into());
    e.save(&d, crate::posts::choices(), &[]).unwrap();
    let after = std::fs::read_to_string(&made.file).unwrap();
    assert!(after.contains("max_rapid = 20000"), "{after}");
    assert!(!after.contains("max_cut"), "{after}");
    // A second copy gets the next free id and file.
    let d = defs(&dir);
    let rows = super::rows(&d, &project());
    let next = new_from(row(&rows, "fluut/generic-4axis-router"), &rows, &dir).unwrap();
    assert_eq!(next.id, "user/generic-4axis-router-copy-2");
    assert!(
        next.file
            .ends_with("generic-4axis-router-copy-2.machine.toml")
    );
}

#[test]
fn new_from_a_project_machine_copies_its_file() {
    let dir = folder("new-project", &[("router-4x.machine.toml", SHOP)]);
    let d = defs(&dir);
    let rows = rows(&d, &project());
    let made = new_from(row(&rows, "shop/router-4x"), &rows, &dir).unwrap();
    assert_eq!(made.id, "user/router-4x-copy");
    let text = std::fs::read_to_string(&made.file).unwrap();
    assert!(text.starts_with("# The shop's router."), "{text}");
    assert!(
        text.contains("rpm = [6000, 24000]   # from the manual"),
        "{text}"
    );
    assert!(!text.contains("extends"), "{text}");
}

#[test]
fn new_from_makes_the_machines_folder() {
    let dir = folder("no-folder", &[]);
    std::fs::remove_dir_all(dir.join("machines")).unwrap();
    let d = defs(&dir);
    let rows = rows(&d, &project());
    let made = new_from(row(&rows, "fluut/generic-3axis-router"), &rows, &dir).unwrap();
    assert!(made.file.is_file());
}

#[test]
fn every_field_has_help_text() {
    let mut fields = vec![
        Field::Id,
        Field::Name,
        Field::Post,
        Field::Travel(0, 0),
        Field::Rpm(0),
        Field::MaxCut,
        Field::MaxRapid,
        Field::Changer,
        Field::Slots,
        Field::Style,
        Field::Reprobe,
        Field::Option(0),
    ];
    for a in [
        AxisField::Name,
        AxisField::ParallelTo,
        AxisField::Centre(0),
        AxisField::Continuous,
        AxisField::Unwind,
        AxisField::Limit(0),
        AxisField::Direction,
        AxisField::Clamp,
        AxisField::MaxRpm,
        AxisField::Unclamp,
    ] {
        fields.push(Field::Axis(0, a));
    }
    for f in fields {
        let id = f.help_id();
        assert_ne!(crate::text::tr(id), id, "{f:?}");
        let label = f.label_id();
        assert_ne!(crate::text::tr(label), label, "{f:?}");
    }
}

#[test]
fn the_window_asks_before_it_drops_changes() {
    let dir = folder("window", &[("router-4x.machine.toml", SHOP)]);
    let d = defs(&dir);
    let p = on("shop/router-4x@1");
    let rows = rows(&d, &p);
    let mut w = MachinesWindow::default();
    w.show_for(Some("shop/router-4x@1"));
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Mm,
        &Default::default(),
    );
    assert!(w.open);
    let shop = row(&rows, "shop/router-4x").key.clone();
    assert_eq!(w.selected.as_deref(), Some(shop.as_str()));
    let e = w.editor.as_mut().unwrap();
    e.edit(Field::Name, |f| f.name = "Changed".into());
    let generic = row(&rows, "fluut/generic-3axis-router").key.clone();
    w.select(&generic);
    assert_eq!(w.confirm, Some(Pending::Select(generic.clone())));
    assert_eq!(w.selected.as_deref(), Some(shop.as_str()));
    w.keep_editing();
    assert_eq!(w.confirm, None);
    w.close();
    assert_eq!(w.confirm, Some(Pending::Close));
    assert!(w.open);
    w.discard();
    assert!(!w.open && w.editor.is_none());
    // Without changes nothing is asked.
    w.show_for(None);
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Mm,
        &Default::default(),
    );
    w.select(&generic);
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Mm,
        &Default::default(),
    );
    assert_eq!(w.confirm, None);
    assert_eq!(
        w.editor.as_ref().unwrap().form.name,
        "Generic 3-axis router"
    );
    // A new file is selected once the library has it.
    w.select_file = Some(dir.join("machines/router-4x.machine.toml"));
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Mm,
        &Default::default(),
    );
    assert_eq!(w.selected.as_deref(), Some(shop.as_str()));
    assert!(w.select_file.is_none());
}

#[test]
fn text_fields_are_read_and_set_by_field() {
    let dir = folder("text", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    assert_eq!(e.form.text(Field::Rpm(1)), Some("24000"));
    assert_eq!(e.form.text(Field::Axis(0, AxisField::Name)), Some("A"));
    assert_eq!(e.form.text(Field::Changer), None);
    assert_eq!(e.form.text(Field::Axis(3, AxisField::Name)), None);
    e.edit(Field::Axis(0, AxisField::Centre(1)), |f| {
        *f.text_mut(Field::Axis(0, AxisField::Centre(1))).unwrap() = "12".into();
    });
    assert_eq!(e.form.axes[0].centre[1], "12");
    assert_eq!(unit_label(FieldKind::Feed, DisplayUnit::Inch), "in/min");
    assert_eq!(unit_label(FieldKind::Speed, DisplayUnit::Mm), "rpm");
}

#[test]
fn the_form_keeps_the_unit_it_was_typed_in() {
    let dir = folder("unit-change", &[("router-4x.machine.toml", SHOP)]);
    let d = defs(&dir);
    let p = project();
    let rows = rows(&d, &p);
    let mut w = MachinesWindow::default();
    w.show_for(Some("shop/router-4x@1"));
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Mm,
        &Default::default(),
    );
    // Unchanged: shown again in inches.
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Inch,
        &Default::default(),
    );
    assert_eq!(w.editor.as_ref().unwrap().form.max_cut, "393.7008");
    // Changed: the typed text keeps its unit, and is saved in it.
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Mm,
        &Default::default(),
    );
    let e = w.editor.as_mut().unwrap();
    e.edit(Field::MaxCut, |f| f.max_cut = "8000".into());
    w.sync(
        &rows,
        &d,
        crate::posts::choices(),
        DisplayUnit::Inch,
        &Default::default(),
    );
    let e = w.editor.as_mut().unwrap();
    assert_eq!(e.unit, DisplayUnit::Mm);
    e.save(&d, crate::posts::choices(), &[]).unwrap();
    let text = std::fs::read_to_string(dir.join("machines/router-4x.machine.toml")).unwrap();
    assert!(text.contains("max_cut   = 8000"), "{text}");
}

// ---- Tool change style (#80) ----

fn with_post(post: &str) -> MachineForm {
    let mut f = editor_for(
        &folder("style-form", &[]),
        "fluut/generic-3axis-router",
        &project(),
    )
    .form;
    f.post = post.to_owned();
    f
}

#[test]
fn the_tool_change_choices_come_from_the_machines_post() {
    use ToolChangeStyle as S;
    let posts = crate::posts::choices();
    let grbl = with_post("fluut/grbl@1").style_choices(posts);
    assert_eq!(grbl.offered, [S::OneFilePerTool, S::Pause]);
    assert!(grbl.known && grbl.length_offset && grbl.m6_note.is_empty());
    let lcnc = with_post("fluut/linuxcnc@1").style_choices(posts);
    assert_eq!(lcnc.offered, S::ALL);
    assert!(
        lcnc.m6_note.contains("hal_manualtoolchange"),
        "{}",
        lcnc.m6_note
    );
    // No post, or one the library does not have: every choice, since the
    // post is chosen when posting.
    for p in ["", "shop/gone@1"] {
        let c = with_post(p).style_choices(posts);
        assert_eq!(c.offered, S::ALL, "{p}");
        assert!(!c.known, "{p}");
    }
}

#[test]
fn a_style_the_post_cannot_write_is_flagged() {
    let posts = crate::posts::choices();
    let mut f = with_post("fluut/grbl@1");
    f.style = ToolChangeStyle::OneFilePerTool;
    assert_eq!(f.style_problem(posts), None, "the default is fine");
    f.style = ToolChangeStyle::M6ToolTable;
    let p = f.style_problem(posts).unwrap();
    assert!(p.contains("fluut/grbl@1"), "{p}");
    f.style = ToolChangeStyle::Pause;
    assert_eq!(f.style_problem(posts), None);
    f.post = "shop/gone@1".into();
    f.style = ToolChangeStyle::M6ToolTable;
    assert_eq!(
        f.style_problem(posts),
        None,
        "an unknown post is not judged"
    );
}

#[test]
fn every_style_and_re_probe_has_a_label() {
    let mut seen = Vec::new();
    for s in ToolChangeStyle::ALL {
        let l = crate::text::tr(style_label_id(s));
        assert!(!l.contains("machines-"), "{l}");
        assert!(!seen.contains(&l), "{l}");
        seen.push(l);
    }
    for z in ZProbe::ALL {
        let l = crate::text::tr(z_probe_label_id(z));
        assert!(!l.contains("machines-"), "{l}");
        assert!(!seen.contains(&l), "{l}");
        seen.push(l);
    }
}

#[test]
fn the_style_and_re_probe_are_undo_steps_and_saved() {
    let dir = folder("style-save", &[("router-4x.machine.toml", SHOP)]);
    let file = dir.join("machines/router-4x.machine.toml");
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    assert_eq!(
        e.form.style,
        ToolChangeStyle::OneFilePerTool,
        "a machine without the key makes one file per tool"
    );
    assert!(e.form.reprobe_z);
    e.edit(Field::Style, |f| f.style = ToolChangeStyle::Pause);
    e.edit(Field::Reprobe, |f| f.reprobe_z = false);
    e.undo();
    assert!(e.form.reprobe_z);
    e.redo();
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("style = \"pause\""), "{text}");
    assert!(text.contains("reprobe_z = false"), "{text}");
    assert!(text.contains("kind = \"manual\""), "{text}");
    let rows = rows(&defs(&dir), &project());
    let again = MachineEditor::open(
        row(&rows, "shop/router-4x"),
        &defs(&dir),
        crate::posts::choices(),
        DisplayUnit::Mm,
    )
    .unwrap();
    assert_eq!(again.form.style, ToolChangeStyle::Pause);
    assert!(!again.form.reprobe_z);
}

#[test]
fn the_touch_plate_is_needed_only_when_chosen_and_is_saved() {
    let dir = folder("plate-save", &[("router-4x.machine.toml", SHOP)]);
    let file = dir.join("machines/router-4x.machine.toml");
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.edit(Field::Style, |f| f.style = ToolChangeStyle::Pause);
    assert!(!e.form.uses_plate(true), "a stop by default");
    // Partly typed while the stop is chosen: not an error, and not kept.
    e.form.plate[2] = "15".into();
    assert!(
        e.errors(&[], crate::posts::choices()).is_empty(),
        "{:?}",
        e.errors(&[], crate::posts::choices())
    );
    e.edit(Field::ZProbe, |f| f.z_probe = ZProbe::TouchPlate);
    assert!(e.form.uses_plate(true));
    let errs = e.errors(&[], crate::posts::choices());
    for i in [0, 1, 3, 4] {
        assert!(errs.contains_key(&Field::Plate(i)), "{i}: {errs:?}");
    }
    for (i, v) in ["10", "-20", "15", "0", "40"].into_iter().enumerate() {
        e.form.plate[i] = v.into();
    }
    let errs = e.errors(&[], crate::posts::choices());
    assert_eq!(
        errs.keys().collect::<Vec<_>>(),
        [&Field::Plate(3)],
        "{errs:?}"
    );
    e.form.plate[3] = "50".into();
    e.edit(Field::ParkAtEnd, |f| f.park_at_end = true);
    e.edit(Field::Homed, |f| f.homed = true);
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    for want in [
        "z_probe = \"touch_plate\"",
        "position = [10, -20]",
        "thickness = 15",
        "probe_feed = 50",
        "max_depth = 40",
        "at_end = true",
        "homed = true",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    let rows = rows(&defs(&dir), &project());
    let again = MachineEditor::open(
        row(&rows, "shop/router-4x"),
        &defs(&dir),
        crate::posts::choices(),
        DisplayUnit::Mm,
    )
    .unwrap();
    assert_eq!(again.form.z_probe, ZProbe::TouchPlate);
    assert_eq!(again.form.plate[1], "-20");
    assert!(again.form.park_at_end);
    assert!(again.form.homed && again.form.is_homed());
    // In inches the plate is shown and read in inches.
    let inch = MachineEditor::open(
        row(&rows, "shop/router-4x"),
        &defs(&dir),
        crate::posts::choices(),
        DisplayUnit::Inch,
    )
    .unwrap();
    assert_eq!(inch.form.plate[4], "1.5748");
}

#[test]
fn the_post_says_whether_it_can_probe_a_touch_plate() {
    let posts = crate::posts::choices();
    assert!(with_post("fluut/linuxcnc@1").style_choices(posts).probe);
    assert!(with_post("fluut/grbl@1").style_choices(posts).probe);
    assert!(!with_post("fluut/gcode@1").style_choices(posts).probe);
}

#[test]
fn a_new_machine_takes_its_parents_style() {
    let dir = folder("style-new", &[]);
    let d = defs(&dir);
    let rows = rows(&d, &project());
    let made = new_from(row(&rows, "fluut/generic-3axis-router"), &rows, &dir).unwrap();
    let d = defs(&dir);
    let rows = super::rows(&d, &project());
    let e = MachineEditor::open(
        row(&rows, &made.id),
        &d,
        crate::posts::choices(),
        DisplayUnit::Mm,
    )
    .unwrap();
    assert_eq!(e.form.style, ToolChangeStyle::M6ToolTable);
}

/// A machine whose values a form in inches shows rounded (#114).
const ODD: &str = r#"format  = "fluut.machine/1"
id      = "shop/odd"
version = "1.0"
name    = "Odd"

[travel]
x = [0, 1220]
y = [-0.00013, 610.0001]
z = [-150.1234567, 0]

[spindle]
rpm = [6000, 24000]

[feed]
max_cut   = 10000.00032
max_rapid = 15000.5

[tool_changer]
kind = "manual"
style = "pause"
z_probe = "touch_plate"

[touch_plate]
position  = [10.00003, 20.00007]
thickness = 19.05001
probe_feed = 100.00009
max_depth = 40.00004

[[axis.rotary]]
name        = "A"
parallel_to = "X"
centre      = [0.00004, 25.40003, 0]
continuous  = false
limits_deg  = [-90.00004, 90.00004]
"#;

fn inch_editor(dir: &Path, id: &str) -> MachineEditor {
    let d = defs(dir);
    let rows = rows(&d, &project());
    MachineEditor::open(
        row(&rows, id),
        &d,
        crate::posts::choices(),
        DisplayUnit::Inch,
    )
    .unwrap()
}

fn saved_text(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join("machines").join(name)).unwrap()
}

#[test]
fn saving_in_inches_changes_only_what_was_edited() {
    let dir = folder("inch-save", &[("odd.machine.toml", ODD)]);
    let mut e = inch_editor(&dir, "shop/odd");
    // The form shows rounded inches, not the file's values.
    assert_eq!(e.form.max_cut, "393.7008");
    e.edit(Field::Name, |f| f.name = "Odd router".to_owned());
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    assert_eq!(
        saved_text(&dir, "odd.machine.toml"),
        ODD.replace("name    = \"Odd\"", "name    = \"Odd router\"")
    );
}

#[test]
fn an_edited_field_is_written_and_the_others_keep_their_values() {
    let dir = folder("inch-edit", &[("odd.machine.toml", ODD)]);
    let mut e = inch_editor(&dir, "shop/odd");
    e.edit(Field::MaxRapid, |f| f.max_rapid = "600".to_owned());
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    assert_eq!(
        saved_text(&dir, "odd.machine.toml"),
        ODD.replace("max_rapid = 15000.5", "max_rapid = 15240")
    );
}

#[test]
fn typing_a_fields_text_back_keeps_its_exact_value() {
    let dir = folder("inch-back", &[("odd.machine.toml", ODD)]);
    let mut e = inch_editor(&dir, "shop/odd");
    let (cut, plate) = (e.form.max_cut.clone(), e.form.plate[2].clone());
    e.edit(Field::MaxCut, |f| f.max_cut = "1".to_owned());
    e.edit(Field::Plate(2), |f| f.plate[2] = "2".to_owned());
    e.end_typing();
    e.edit(Field::MaxCut, |f| f.max_cut = cut);
    e.edit(Field::Plate(2), |f| f.plate[2] = plate);
    e.edit(Field::Name, |f| f.name = "Odd router".to_owned());
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    assert_eq!(
        saved_text(&dir, "odd.machine.toml"),
        ODD.replace("name    = \"Odd\"", "name    = \"Odd router\"")
    );
}

#[test]
fn a_saved_value_is_the_base_of_the_next_save() {
    let dir = folder("inch-twice", &[("odd.machine.toml", ODD)]);
    let mut e = inch_editor(&dir, "shop/odd");
    e.edit(Field::MaxCut, |f| f.max_cut = "400".to_owned());
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    e.edit(Field::Name, |f| f.name = "Odd router".to_owned());
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    let text = saved_text(&dir, "odd.machine.toml");
    assert!(text.contains("max_cut   = 10160"), "{text}");
    assert!(text.contains("z = [-150.1234567, 0]"), "{text}");
}

#[test]
fn a_machine_that_extends_another_keeps_the_values_it_does_not_edit() {
    let child = "format = \"fluut.machine/1\"\nid = \"shop/child\"\nversion = \"1.0\"\nname = \"Child\"\nextends = \"shop/odd@1\"\n\n[feed]\nmax_cut = 9000.00021\n";
    let dir = folder(
        "inch-extends",
        &[("odd.machine.toml", ODD), ("child.machine.toml", child)],
    );
    let mut e = inch_editor(&dir, "shop/child");
    e.edit(Field::Name, |f| f.name = "Child router".to_owned());
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    assert_eq!(
        saved_text(&dir, "child.machine.toml"),
        child.replace("name = \"Child\"", "name = \"Child router\"")
    );
}

/// `user` as the user folder, holding `files` in `machines/`.
fn with_user(
    name: &str,
    project_files: &[(&str, &str)],
    user_files: &[(&str, &str)],
) -> (PathBuf, PathBuf, Vec<Entry>) {
    let dir = folder(name, project_files);
    let user = folder(&format!("{name}-user"), user_files);
    let mut lib = Library::new();
    for (id, text) in BUILTIN_MACHINES {
        lib.add(DefKind::Machine, LayerKind::BuiltIn, id, text)
            .unwrap();
    }
    assert!(lib.load_defs_dir(&user, LayerKind::User).is_empty());
    assert!(lib.load_defs_dir(&dir, LayerKind::Project).is_empty());
    let defs = lib
        .entries()
        .iter()
        .filter(|e| e.kind == DefKind::Machine)
        .cloned()
        .collect();
    (dir, user, defs)
}

#[test]
fn rows_say_which_folder_each_machine_is_from_and_what_overrides_it() {
    let mine = SHOP.replace("Router with rotary axis", "Shared router");
    let project_one = SHOP.replace("Router with rotary axis", "Project router");
    let (_, _, d) = with_user(
        "layers",
        &[("router-4x.machine.toml", &project_one)],
        &[
            ("router-4x.machine.toml", &mine),
            (
                "other.machine.toml",
                &mine.replace("shop/router-4x", "shop/other"),
            ),
        ],
    );
    let rows = rows(&d, &project());
    let layers: Vec<(&str, LayerKind, bool)> = rows
        .iter()
        .map(|r| (r.name.as_str(), r.layer, r.overridden))
        .collect();
    assert_eq!(
        layers,
        [
            ("Generic 3-axis router", LayerKind::BuiltIn, false),
            ("Generic router with rotary axis", LayerKind::BuiltIn, false),
            ("Shared router", LayerKind::User, false),
            ("Shared router", LayerKind::User, true),
            ("Project router", LayerKind::Project, false),
        ]
    );
    // A user machine has a file, so it is edited and saved in place.
    assert!(rows[3].file.is_some() && !rows[3].builtin);
}

#[test]
fn copies_go_to_the_other_folder_and_a_built_in_machine_to_either() {
    let (_, _, d) = with_user(
        "dest",
        &[("router-4x.machine.toml", SHOP)],
        &[(
            "other.machine.toml",
            &SHOP.replace("shop/router-4x", "shop/other"),
        )],
    );
    let rows = rows(&d, &project());
    use Destination::{Project, User};
    assert_eq!(
        destinations(row(&rows, "fluut/generic-3axis-router")),
        [Project, User]
    );
    assert_eq!(destinations(row(&rows, "shop/router-4x")), [User]);
    assert_eq!(destinations(row(&rows, "shop/other")), [Project]);
}

#[test]
fn a_machine_is_made_in_the_user_folder_and_found_by_the_project() {
    let (dir, user, d) = with_user("make-user", &[], &[]);
    let rows = rows(&d, &project());
    let made = make_in(
        row(&rows, "fluut/generic-4axis-router"),
        &rows,
        Destination::User,
        &dir,
        Some(&user),
    )
    .unwrap();
    assert_eq!(
        made.file,
        user.join("machines/generic-4axis-router-copy.machine.toml")
    );
    // Not in the project's folder.
    assert!(
        !dir.join("machines/generic-4axis-router-copy.machine.toml")
            .exists()
    );
    let mut lib = Library::new();
    for (id, text) in BUILTIN_MACHINES {
        lib.add(DefKind::Machine, LayerKind::BuiltIn, id, text)
            .unwrap();
    }
    assert!(lib.load_defs_dir(&user, LayerKind::User).is_empty());
    let r = DefRef::parse("user/generic-4axis-router-copy@1").unwrap();
    assert!(lib.machine(&r).unwrap().has_rotary());
    // A project machine goes to the user folder as a copy of its file.
    let (dir, user, d) = with_user("copy-user", &[("router-4x.machine.toml", SHOP)], &[]);
    let rows = super::rows(&d, &project());
    let made = make_in(
        row(&rows, "shop/router-4x"),
        &rows,
        Destination::User,
        &dir,
        Some(&user),
    )
    .unwrap();
    assert!(made.file.starts_with(&user));
    assert!(
        std::fs::read_to_string(&made.file)
            .unwrap()
            .contains("# The shop's router.")
    );
    // Without a user folder it is refused, with words.
    let e = make_in(
        row(&rows, "shop/router-4x"),
        &rows,
        Destination::User,
        &dir,
        None,
    )
    .unwrap_err();
    assert!(e.contains("user folder"), "{e}");
}

/// The highest speed of a rotary axis is read from its field, kept when
/// the text is not touched, and must be above 0 (#118).
#[test]
fn the_highest_speed_of_a_rotary_axis_is_a_field_of_its_form() {
    let dir = folder("axis-speed", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.add_axis();
    let at = |e: &MachineEditor| e.form.spec(DisplayUnit::Mm, &[]);
    let field = Field::Axis(1, AxisField::MaxRpm);
    e.edit(Field::Axis(1, AxisField::Centre(1)), |f| {
        f.axes[1].name = "B".into();
        f.axes[1].parallel_to = "Y".into();
    });
    assert_eq!(at(&e).unwrap().rotary[1].max_rpm, None);
    e.edit(field, |f| f.axes[1].max_rpm = "12.5".into());
    assert_eq!(at(&e).unwrap().rotary[1].max_rpm, Some(12.5));
    for bad in ["0", "-4", "fast"] {
        e.edit(field, |f| f.axes[1].max_rpm = bad.into());
        assert!(at(&e).unwrap_err().contains_key(&field), "{bad}");
    }
    // A form made from a spec shows the speed in rev/min, in either unit.
    e.edit(field, |f| f.axes[1].max_rpm = "20".into());
    let spec = at(&e).unwrap();
    for unit in [DisplayUnit::Mm, DisplayUnit::Inch] {
        assert_eq!(MachineForm::of(&spec, unit).axes[1].max_rpm, "20");
    }
}

/// An axis that turns without limit may ask to be turned back after a
/// toolpath (#120): the setting is read from its row, written to the file,
/// and a new axis does not ask.
#[test]
fn the_unwind_setting_of_a_rotary_axis_is_a_field_of_its_form() {
    let dir = folder("axis-unwind", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    e.add_axis();
    let at = |e: &MachineEditor| e.form.spec(DisplayUnit::Mm, &[]).unwrap();
    assert!(!at(&e).rotary[1].unwind);
    e.edit(Field::Axis(1, AxisField::Unwind), |f| {
        f.axes[1].unwind = true;
    });
    let spec = at(&e);
    assert!(spec.rotary[1].unwind);
    for unit in [DisplayUnit::Mm, DisplayUnit::Inch] {
        assert!(MachineForm::of(&spec, unit).axes[1].unwind);
    }
}

/// The file changed after the editor was opened (#154): Save would write the
/// old values back.
#[test]
fn a_machine_that_changed_since_it_was_opened_is_not_saved_over() {
    let dir = folder("stale", &[("router-4x.machine.toml", SHOP)]);
    let old = defs(&dir);
    let mut first = editor_for(&dir, "shop/router-4x", &project());
    let mut late = first.clone();
    first.edit(Field::MaxCut, |f| f.max_cut = "3000".into());
    let file = first.save(&old, crate::posts::choices(), &[]).unwrap();
    let newer = std::fs::read_to_string(&file).unwrap();
    late.edit(Field::Name, |f| f.name = "Late".into());
    assert!(late.save(&old, crate::posts::choices(), &[]).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
    // What the editor saved itself is not in the way.
    first.edit(Field::Name, |f| f.name = "Mine".into());
    first.save(&old, crate::posts::choices(), &[]).unwrap();
}

/// The form shows the values of the machine it extends.
#[test]
fn a_machine_whose_parent_changed_is_not_saved() {
    let child = "format = \"fluut.machine/1\"\nid = \"shop/child\"\nversion = \"1.0\"\nname = \"Child\"\nextends = \"shop/odd@1\"\n";
    let dir = folder(
        "stale-parent",
        &[("odd.machine.toml", ODD), ("child.machine.toml", child)],
    );
    let old = defs(&dir);
    let mut e = editor_for(&dir, "shop/child", &project());
    std::fs::write(
        dir.join("machines/odd.machine.toml"),
        ODD.replace("max_rapid = 15000.5", "max_rapid = 9000"),
    )
    .unwrap();
    e.edit(Field::Name, |f| f.name = "Late".into());
    assert!(e.save(&old, crate::posts::choices(), &[]).is_err());
    assert_eq!(saved_text(&dir, "child.machine.toml"), child);
}

// ---- The position of a rotary axis (#215) ----

const Z: Field = Field::Axis(0, AxisField::Centre(2));

fn shop_file(dir: &Path) -> PathBuf {
    dir.join("machines/router-4x.machine.toml")
}

/// A new axis, like a built-in machine, does not say where it stands: the
/// fields are empty, and that is no error.
#[test]
fn a_position_that_is_not_known_is_an_empty_field() {
    let dir = folder("centre-none", &[("router-4x.machine.toml", SHOP)]);
    let e = editor_for(&dir, "fluut/generic-4axis-router", &project());
    assert_eq!(e.form.axes[0].centre, [""; 3]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    assert_eq!(e.form.axes[0].centre, ["0"; 3]);
    e.add_axis();
    assert_eq!(e.form.axes[1].centre, [""; 3]);
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    let text = std::fs::read_to_string(shop_file(&dir)).unwrap();
    assert_eq!(text.matches("centre").count(), 1, "{text}");
}

/// The fields are those that say something: not the one along the axis.
#[test]
fn the_position_has_a_field_for_each_direction_across_the_axis() {
    let dir = folder("centre-across", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    assert_eq!(e.form.axes[0].across(), [1, 2]);
    e.edit(Field::Axis(0, AxisField::ParallelTo), |f| {
        f.axes[0].parallel_to = "Y".into();
    });
    assert_eq!(e.form.axes[0].across(), [0, 2]);
}

/// One value is measured, saved, and cleared again.
#[test]
fn a_position_is_given_and_cleared_again() {
    let dir = folder("centre-clear", &[]);
    let d = defs(&dir);
    let all = rows(&d, &project());
    let made = new_from(row(&all, "fluut/generic-4axis-router"), &all, &dir).unwrap();
    let id = "user/generic-4axis-router-copy";
    let saved = |text: &str| {
        let mut e = editor_for(&dir, id, &project());
        e.edit(Z, |f| f.axes[0].centre[2] = text.into());
        e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
        let shown = editor_for(&dir, id, &project()).form.axes[0].centre.clone();
        (shown, std::fs::read_to_string(&made.file).unwrap())
    };
    let (shown, text) = saved("-85.5");
    assert_eq!(shown, ["", "", "-85.5"]);
    assert!(text.contains("centre = { z = -85.5 }"), "{text}");
    let (shown, text) = saved(" ");
    assert_eq!(shown, [""; 3]);
    assert!(!text.contains("centre"), "{text}");
}

/// An empty field does not take the value of the machine that it extends.
#[test]
fn a_cleared_position_does_not_come_back_from_the_parent() {
    let child = "format = \"fluut.machine/1\"\nid = \"shop/child\"\nversion = \"1.0\"\n\
                 name = \"Child\"\nextends = \"shop/router-4x@1\"\n";
    let dir = folder(
        "centre-parent",
        &[
            ("router-4x.machine.toml", SHOP),
            ("child.machine.toml", child),
        ],
    );
    let mut e = editor_for(&dir, "shop/child", &project());
    assert_eq!(e.form.axes[0].centre, ["0"; 3]);
    e.edit(Z, |f| f.axes[0].centre[2] = String::new());
    e.save(&defs(&dir), crate::posts::choices(), &[]).unwrap();
    let e = editor_for(&dir, "shop/child", &project());
    assert_eq!(e.form.axes[0].centre, ["0", "0", ""]);
}

/// A new travel beside an old position is pointed out until the position is
/// changed or cleared: it can be that of the machine the file was copied
/// from.
#[test]
fn a_new_travel_asks_to_check_the_position() {
    let dir = folder("centre-check", &[("router-4x.machine.toml", SHOP)]);
    let mut e = editor_for(&dir, "shop/router-4x", &project());
    assert!(e.position_to_check(0).is_empty());
    let travel = |e: &mut MachineEditor, a: usize| {
        e.edit(Field::Travel(a, 0), |f| {
            f.travel[a] = ["-100".into(), "0".into()];
        });
    };
    travel(&mut e, 0);
    assert!(e.position_to_check(0).is_empty(), "X is along the axis");
    travel(&mut e, 1);
    travel(&mut e, 2);
    assert_eq!(e.position_to_check(0), ["Y", "Z"]);
    e.edit(Z, |f| f.axes[0].centre[2] = "-80".into());
    assert_eq!(e.position_to_check(0), ["Y"]);
    e.edit(Field::Axis(0, AxisField::Centre(1)), |f| {
        f.axes[0].centre[1] = String::new();
    });
    assert!(e.position_to_check(0).is_empty());
    assert!(e.position_to_check(7).is_empty());
}
