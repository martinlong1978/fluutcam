// SPDX-License-Identifier: MIT OR Apache-2.0

//! Templates (#54): save a Setup or a toolpath as a template, and make a
//! Setup or toolpath from one, from the ribbon, the context menu and the
//! inspector. The user folder is the test's own, never the real one.

use super::editing::enter;
use super::library_tools::{click, click_last, opened_with, see, see_contains};
use super::machines::until;
use super::*;
use egui::accesskit::Role;

/// A user-folder template for a pocket, to show the layers in the list.
const USER_POCKET: &str = "format = \"fluut.template/1\"\nid = \"user/deep-pocket\"\n\
version = \"1.0\"\nname = \"Deep pocket\"\nkind = \"toolpath\"\n\
[toolpath]\ntype = \"pocket_2d\"\n[toolpath.passes]\nstep_down = 2\n";

pub(super) fn select(h: &mut Harness<'static, State>, s: Selection) {
    app(h).ui.selection = s;
    h.run_steps(3);
}

fn buttons(h: &Harness<'static, State>, label: &str) -> usize {
    h.query_all_by_role_and_label(Role::Button, label).count()
}

/// Saves the selection as a template named `name` in the project folder, and
/// waits until the library lists it.
fn save_template(h: &mut Harness<'static, State>, name: &str, id: &str) {
    click(h, "Save as template");
    assert!(app(h).ui.templates.save.is_some());
    enter(h, "Template name", name);
    click(h, "Save template");
    let want = id.to_owned();
    until(h, move |s| s.templates.iter().any(|t| t.id == want));
    assert!(app(h).ui.templates.saved.is_some());
    // The form says what it wrote, where, until it is closed.
    see_contains(h, &format!("Saved {name} as {id} in templates/"));
    click(h, "Close");
    assert!(app(h).ui.templates.save.is_none());
}

#[test]
fn a_setup_is_saved_as_a_project_template_without_its_geometry() {
    let (mut h, dir, _) = opened_with("tpl_save_setup", false, &[]);
    stage(&mut h, "SETUP");
    select(&mut h, Selection::Setup("s1".into()));
    save_template(&mut h, "Top job", "user/top-job");
    let file = dir.join("templates/top-job.template.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("kind    = \"setup\""), "{text}");
    assert!(
        text.contains("Top pocket") && text.contains("pocket_2d"),
        "{text}"
    );
    assert!(
        !text.contains("drive_faces") && !text.contains("f-1142"),
        "{text}"
    );
    let t = snapshot(&mut h)
        .templates
        .iter()
        .find(|t| t.id == "user/top-job")
        .cloned()
        .unwrap();
    assert_eq!(t.layer, fluut_model::library::LayerKind::Project);
    assert!(t.problem.is_none(), "{:?}", t.problem);
}

/// A template has no model: a height that is tied to it goes to its default,
/// and the message after saving says which (D20 §8).
#[test]
fn a_tied_height_is_not_in_a_template_and_the_message_says_so() {
    let (mut h, dir, _) = opened_with("tpl_tied", false, &[]);
    stage(&mut h, "TOOLPATHS");
    let s = snapshot(&mut h);
    let (_, t) = s.project.toolpath("t1").unwrap();
    let (id, name) = (t.params.selections()[0].1.id().to_owned(), t.name.clone());
    let v = format!("{{ ref = {{ face = \"{id}\" }}, offset = 1 }}");
    let e = fluut_model::edit::Edit::set_toolpath_field("t1", "heights.bottom", Some(&v));
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(e));
    until(&mut h, |s| !s.tied.is_empty());
    select(&mut h, Selection::Toolpath("t1".into()));
    click(&mut h, "Save as template");
    enter(&mut h, "Template name", "Tied");
    click(&mut h, "Save template");
    until(&mut h, |s| s.templates.iter().any(|t| t.id == "user/tied"));
    see_contains(
        &h,
        &format!("these heights are not tied in it and have their default: Bottom of {name}."),
    );
    let text = std::fs::read_to_string(dir.join("templates/tied.template.toml")).unwrap();
    assert!(!text.contains("bottom"), "{text}");
}

#[test]
fn a_toolpath_is_saved_to_the_user_folder_and_the_choice_is_refused_without_one() {
    // No user folder: the choice is there but disabled.
    let (mut h, _, _) = opened_with("tpl_no_user", false, &[]);
    stage(&mut h, "TOOLPATHS");
    select(&mut h, Selection::Toolpath("t1".into()));
    click(&mut h, "Save as template");
    assert!(!enabled(&h, "The user folder (every project)"));
    assert!(enabled(&h, "The project (its templates folder)"));
    // With one, it holds the file.
    let (mut h, dir, user) = opened_with("tpl_user", true, &[]);
    stage(&mut h, "TOOLPATHS");
    select(&mut h, Selection::Toolpath("t1".into()));
    click(&mut h, "Save as template");
    enter(&mut h, "Template name", "Pocket 6");
    click(&mut h, "The user folder (every project)");
    click(&mut h, "Save template");
    until(&mut h, |s| {
        s.templates.iter().any(|t| t.id == "user/pocket-6")
    });
    let file = user.join("templates/pocket-6.template.toml");
    let text = std::fs::read_to_string(file).unwrap();
    assert!(
        text.contains("kind    = \"toolpath\"") && !text.contains("tool ="),
        "{text}"
    );
    assert!(!dir.join("templates").exists());
    let t = snapshot(&mut h)
        .templates
        .iter()
        .find(|t| t.id == "user/pocket-6")
        .cloned()
        .unwrap();
    assert_eq!(t.layer, fluut_model::library::LayerKind::User);
}

#[test]
fn a_saved_setup_template_makes_a_new_setup_in_one_undo_step() {
    let (mut h, _, _) = opened_with("tpl_make_setup", false, &[]);
    stage(&mut h, "SETUP");
    select(&mut h, Selection::Setup("s1".into()));
    save_template(&mut h, "Top job", "user/top-job");
    let before = snapshot(&mut h).project.setups.len();
    click(&mut h, "New from template");
    assert!(app(&mut h).ui.templates.open);
    see(&h, "Top job");
    see(&h, "Setup template");
    click(&mut h, "Make Setup");
    until(&mut h, |s| s.project.setups.len() == before + 1);
    // The window closed, the new Setup is selected and has the toolpaths.
    assert!(!app(&mut h).ui.templates.open);
    let s = snapshot(&mut h);
    let made = s.project.setups.last().unwrap();
    assert_eq!(made.name, "Top job");
    assert_eq!(made.toolpaths.len(), 2);
    assert_eq!(app(&mut h).ui.selection, Selection::Setup(made.id.clone()));
    // One undo takes the whole Setup away again.
    let r = s.revision;
    click(&mut h, "Undo");
    super::editing::newer(&mut h, r);
    assert_eq!(snapshot(&mut h).project.setups.len(), before);
}

#[test]
fn a_toolpath_template_adds_a_toolpath_to_the_current_setup() {
    let (mut h, _, _) = opened_with("tpl_make_tp", false, &[]);
    stage(&mut h, "TOOLPATHS");
    select(&mut h, Selection::Toolpath("t1".into()));
    save_template(&mut h, "Window pocket", "user/window-pocket");
    select(&mut h, Selection::Setup("s2".into()));
    let n = snapshot(&mut h)
        .project
        .setup("s2")
        .unwrap()
        .toolpaths
        .len();
    click(&mut h, "New from template");
    click(&mut h, "Window pocket");
    click_last(&mut h, "Add toolpath");
    until(&mut h, |s| {
        s.project.setup("s2").unwrap().toolpaths.len() == n + 1
    });
    let s = snapshot(&mut h);
    let t = s
        .project
        .setup("s2")
        .unwrap()
        .toolpaths
        .last()
        .unwrap()
        .clone();
    assert_eq!(t.name, "Window pocket");
    assert_eq!(t.template.as_deref(), Some("user/window-pocket@1.0"));
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath(t.id.clone()));
}

#[test]
fn the_list_shows_every_layer_and_one_row_per_id() {
    let (mut h, dir, _) = opened_with(
        "tpl_layers",
        true,
        &[("templates/deep.template.toml", USER_POCKET)],
    );
    // A project template in the same id replaces the user one.
    std::fs::create_dir_all(dir.join("templates")).unwrap();
    std::fs::write(
        dir.join("templates/mine.template.toml"),
        USER_POCKET
            .replace("user/deep-pocket", "user/mine")
            .replace("Deep pocket", "Shop pocket"),
    )
    .unwrap();
    std::fs::write(
        dir.join("templates/over.template.toml"),
        USER_POCKET.replace("Deep pocket", "Project deep pocket"),
    )
    .unwrap();
    app(&mut h).jobs.edit(crate::jobs::Edit::ReloadDefinitions);
    until(&mut h, |s| s.templates.len() == 2);
    stage(&mut h, "SETUP");
    select(&mut h, Selection::None);
    click(&mut h, "New from template");
    see(&h, "Shop pocket");
    see(&h, "Project deep pocket");
    // One row per id: the project's replaces the user folder's.
    assert!(h.query_all_by_label("Deep pocket").next().is_none());
    see_contains(&h, "user/mine@1.0 · Project");
    see_contains(&h, "user/deep-pocket@1.0 · Project");
    see_contains(&h, "File: templates/over.template.toml");
    // With nothing selected the toolpath goes to the Setup shown.
    assert!(
        !h.get_all_by_label("Add toolpath")
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn a_user_folder_template_is_listed_as_the_user_folders() {
    let (mut h, _, user) = opened_with(
        "tpl_user_list",
        true,
        &[("templates/deep.template.toml", USER_POCKET)],
    );
    stage(&mut h, "SETUP");
    select(&mut h, Selection::Setup("s1".into()));
    click(&mut h, "New from template");
    see_contains(&h, "user/deep-pocket@1.0 · User folder");
    see_contains(
        &h,
        &format!(
            "File: {}",
            user.join("templates").join("deep.template.toml").display()
        ),
    );
    see(&h, "Toolpath template: 2D pocket");
}

#[test]
fn both_commands_are_on_the_context_menu() {
    let (mut h, _, _) = opened_with("tpl_reach", false, &[]);
    stage(&mut h, "MODEL");
    h.get_all_by_label("Top pocket")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t1".into()));
    // The ribbon is on another stage: the menu has them, as the inspector's
    // menu does (`inspector_menu`).
    for label in ["New from template", "Save as template"] {
        assert_eq!(buttons(&h, label), 1, "{label} on the menu");
    }
    super::editing::click_menu(&mut h, "Save as template");
    h.run_steps(3);
    assert!(app(&mut h).ui.templates.save.is_some());
}

#[test]
fn nothing_selected_cannot_be_saved_as_a_template() {
    let (mut h, _, _) = opened_with("tpl_none", false, &[]);
    stage(&mut h, "SETUP");
    select(&mut h, Selection::None);
    assert!(!enabled(&h, "Save as template"));
    assert!(enabled(&h, "New from template"));
}
