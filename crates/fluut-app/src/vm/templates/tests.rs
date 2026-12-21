// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_model::library::{DefKind, Library};
use fluut_model::project::{Setup, Toolpath};
use std::sync::Arc;

const PARALLEL: &str = "format = \"fluut.template/1\"\nid = \"fluut/parallel\"\nversion = \"1.0\"\n\
name = \"Parallel finish\"\nkind = \"toolpath\"\n[toolpath]\ntype = \"parallel\"\n";

fn project() -> Project {
    let mut p = Project::new("T", "fluut/generic-3axis-router@1");
    let mut s = Setup::new("s1", "Top");
    s.toolpaths.push(Toolpath::new(
        "t1",
        "Finish",
        ToolpathTypeId::Parallel,
        "fluut/starter#ball-6",
    ));
    p.setups.push(Arc::new(s));
    p
}

fn folder(name: &str) -> PathBuf {
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir()
        .join("fluut-app-templates")
        .join(format!("{name}-{}-{call}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rows_of(project: &Path, user: &Path) -> Vec<TemplateRow> {
    let mut l = Library::new();
    l.add(DefKind::Template, LayerKind::BuiltIn, "b", PARALLEL)
        .unwrap();
    l.load_defs_dir(user, LayerKind::User);
    l.load_defs_dir(project, LayerKind::Project);
    rows(&l.template_infos())
}

#[test]
fn rows_come_from_every_layer_with_where_they_are_from() {
    let (p, u) = (folder("rows-p"), folder("rows-u"));
    let from = From::Setup("s1".into());
    save(
        &project(),
        &from,
        "Top job",
        Destination::Project,
        &p,
        Some(&u),
        &[],
    )
    .unwrap();
    save(
        &project(),
        &From::Toolpath("t1".into()),
        "Fin",
        Destination::User,
        &p,
        Some(&u),
        &[],
    )
    .unwrap();
    let r = rows_of(&p, &u);
    assert_eq!(
        r.iter()
            .map(|r| (r.layer, r.name.as_str()))
            .collect::<Vec<_>>(),
        [
            (LayerKind::BuiltIn, "Parallel finish"),
            (LayerKind::User, "Fin"),
            (LayerKind::Project, "Top job"),
        ]
    );
    assert!(r[0].file.is_none());
    assert_eq!(
        r[1].file.as_deref(),
        Some(u.join("templates/fin.template.toml").as_path())
    );
    assert_eq!(r[2].kind, Some(Kind::Setup));
    assert_eq!(r[0].toolpath_type, Some(ToolpathTypeId::Parallel));
}

#[test]
fn saving_names_the_file_after_the_template_and_never_overwrites() {
    let (p, u) = (folder("save-p"), folder("save-u"));
    let from = From::Toolpath("t1".into());
    let a = save(
        &project(),
        &from,
        "Fin ish!",
        Destination::Project,
        &p,
        None,
        &[],
    )
    .unwrap();
    assert_eq!(a.id, "user/fin-ish");
    assert!(a.file.ends_with("templates/fin-ish.template.toml"));
    // The same name again takes the next free one; so does a name that
    // only the other layer's list knows.
    let rows = rows_of(&p, &u);
    let b = save(
        &project(),
        &from,
        "Fin ish",
        Destination::Project,
        &p,
        None,
        &rows,
    )
    .unwrap();
    assert_eq!(b.id, "user/fin-ish-2");
    assert!(b.file.is_file() && a.file.is_file());
    assert!(
        std::fs::read_to_string(&a.file)
            .unwrap()
            .contains("Fin ish!")
    );
}

#[test]
fn saving_needs_a_name_a_folder_and_something_to_save() {
    let p = folder("refuse-p");
    let from = From::Toolpath("t1".into());
    assert!(save(&project(), &from, "  ", Destination::Project, &p, None, &[]).is_err());
    let e = save(&project(), &from, "x", Destination::User, &p, None, &[]).unwrap_err();
    assert!(e.contains("user folder"), "{e}");
    let e = save(
        &project(),
        &From::Toolpath("nope".into()),
        "x",
        Destination::Project,
        &p,
        None,
        &[],
    )
    .unwrap_err();
    assert!(e.contains("nope"), "{e}");
    assert!(!p.join("templates").exists());
}

#[test]
fn a_saved_template_is_loaded_back_and_the_window_keeps_a_selection() {
    let (p, u) = (folder("back-p"), folder("back-u"));
    let proj = project();
    let from = From::Setup("s1".into());
    assert_eq!(from.name_in(&proj).as_deref(), Some("Top"));
    save(&proj, &from, "Top", Destination::Project, &p, None, &[]).unwrap();
    let r = rows_of(&p, &u);
    assert!(r.iter().any(|r| r.id == "user/top" && r.problem.is_none()));
    let mut w = TemplatesWindow::default();
    w.show(Some("s1".into()));
    w.sync(&r);
    assert_eq!(w.selected.as_deref(), Some(r[0].reference.as_str()));
    w.start_save(From::Toolpath("t1".into()), &proj);
    assert_eq!(w.save.as_ref().unwrap().name, "Finish");
    assert_eq!(destinations(), [Destination::Project, Destination::User]);
}
