// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Tools window: the libraries by layer, a copy of a built-in library,
//! editing, adding and deleting a tool, and undo (issue #63).

use super::editing::enter;
use super::machines::{flipside, until};
use super::*;
use crate::text::tr;
use egui::accesskit::Role;

/// The project `flipside` (its `tools/shop.toml` is library `shop`, tool
/// `flat-6`) in a fresh folder, with a user folder holding `user_files` (as
/// `(path under the user folder, text)`). The user folder is the test's own.
pub(super) fn opened_with(
    name: &str,
    with_user: bool,
    user_files: &[(&str, &str)],
) -> (Harness<'static, State>, PathBuf, PathBuf) {
    let file = flipside(name);
    let user = file.parent().unwrap().join("user-folder");
    for (f, text) in user_files {
        let p = user.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    // The project's post has a name of its own, so the lists tell it from the
    // built-in one it is made from.
    let post = file.parent().unwrap().join("posts/linuxcnc-4x.post.toml");
    let text = std::fs::read_to_string(&post).unwrap();
    std::fs::write(&post, text.replace("LinuxCNC, 4 axes", "Shop four axes")).unwrap();
    let folder = with_user.then(|| user.clone());
    let mut h =
        Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(
                move |ui, app: &mut State| {
                    app.get_or_insert_with(|| {
                        FluutApp::new(ui.ctx(), None, None, Instant::now())
                            .with_jobs(Jobs::start_in(|| {}, false, folder.clone()))
                    })
                    .frame(ui);
                },
                None,
            );
    h.step();
    open(&mut h, file.clone());
    (h, file.parent().unwrap().to_path_buf(), user)
}

fn open_window(h: &mut Harness<'static, State>) {
    stage(h, "LIBRARY");
    click(h, "Tools");
    h.run_steps(3);
    assert!(app(h).ui.library_tools.open);
}

fn open_tool(h: &mut Harness<'static, State>, library: &str, tool: &str) {
    h.get_all_by_label(library).next().unwrap().click();
    h.run_steps(3);
    h.get_all_by_label(tool).next().unwrap().click();
    h.run_steps(3);
}

const MINE: &str = "format = \"fluut.tools/1\"\nid = \"shop\"\nname = \"The user's shop\"\n\n\
[[tool]]\nid = \"flat-6\"\nname = \"6 mm flat\"\nnumber = 1\nshape = \"flat\"\ndiameter = 6\n";

#[test]
fn tools_lists_every_library_with_its_layer_and_marks_a_replaced_one() {
    let (mut h, _, _) = opened_with("t_list", true, &[("tools/mine.toml", MINE)]);
    open_window(&mut h);
    see(&h, "Starter tools");
    see(&h, "Test shop");
    see(&h, "The user's shop");
    see(&h, "fluut/starter@1 · Built-in");
    see(&h, "shop@1 · Project");
    see(&h, "shop@1 · User folder");
    // The user's `shop` is replaced by the project's: one library is marked.
    assert_eq!(
        h.query_all_by_label_contains("Replaced: a tool library with the same id")
            .count(),
        1
    );
    // Each library lists its tools.
    see(&h, "6 mm ball end mill");
    see(&h, "Flat, 6 mm, T1");
}

#[test]
fn a_built_in_library_is_read_only_and_copied_to_the_project() {
    let (mut h, dir, _) = opened_with("t_copy", false, &[]);
    open_window(&mut h);
    // The first library is the built-in one.
    see(
        &h,
        "Built-in tool libraries cannot be changed. Make a copy to change it.",
    );
    assert!(
        h.query_by_label("Add tool").is_none(),
        "no adding to a built-in library"
    );
    click(&mut h, "Make a copy to edit");
    until(&mut h, |s| {
        s.tool_entries
            .iter()
            .any(|e| e.lib.id == "user/starter-copy")
    });
    let file = dir.join("tools/starter-copy.toml");
    assert!(file.is_file());
    see_contains(&h, "Made user/starter-copy in tools/starter-copy.toml");
    see(&h, "Copy of Starter tools");
    // The new library is the one shown, in the project layer, and editable.
    see_contains(&h, "File: tools/starter-copy.toml");
    see(&h, "Add tool");
}

#[test]
fn without_a_user_folder_the_user_copy_buttons_are_disabled() {
    let (mut h, _, _) = opened_with("t_no-user", false, &[]);
    open_window(&mut h);
    assert!(!enabled(&h, "Make a copy in the user folder"));
    assert!(enabled(&h, "Make a copy to edit"));
}

#[test]
fn a_project_library_is_copied_to_the_user_folder_and_back() {
    let (mut h, _, user) = opened_with("t_user-copy", true, &[]);
    open_window(&mut h);
    click(&mut h, "Test shop");
    h.run_steps(3);
    click(&mut h, "Copy to the user folder");
    until(&mut h, |s| {
        s.tool_entries.iter().any(|e| {
            e.lib.id == "user/shop-copy" && e.layer == fluut_model::library::LayerKind::User
        })
    });
    assert!(user.join("tools/shop-copy.toml").is_file());
    see_contains(&h, "shop-copy@1 · User folder");
    // The copy offers the way back, and a copy keeps the tools.
    see(&h, "Copy to the project");
    see(&h, "Copy of Test shop");
}

#[test]
fn a_tool_is_edited_saved_and_the_project_uses_it_at_once() {
    let (mut h, dir, _) = opened_with("t_edit", false, &[]);
    open_window(&mut h);
    open_tool(&mut h, "Test shop", "6 mm flat");
    assert!(!enabled(&h, "Save"));
    enter(&mut h, "Tool name", "6 mm router bit");
    enter(&mut h, "Diameter", "6.35");
    assert!(enabled(&h, "Save"));
    click(&mut h, "Save");
    until(&mut h, |s| {
        s.tools
            .get("shop#flat-6")
            .is_some_and(|t| t.name == "6 mm router bit")
    });
    let text = std::fs::read_to_string(dir.join("tools/shop.toml")).unwrap();
    assert!(
        text.contains("6 mm router bit") && text.contains("6.35"),
        "{text}"
    );
    see_contains(&h, "Saved shop.toml.");
    assert!(!enabled(&h, "Save"));
    // Saving a tool library is not a change to the project.
    assert!(!snapshot(&mut h).dirty);
}

#[test]
fn a_wrong_entry_shows_its_error_and_is_not_saved() {
    let (mut h, dir, _) = opened_with("t_wrong", false, &[]);
    open_window(&mut h);
    open_tool(&mut h, "Test shop", "6 mm flat");
    let before = std::fs::read_to_string(dir.join("tools/shop.toml")).unwrap();
    enter(&mut h, "Diameter", "wide");
    see(&h, "Enter a number of zero or more.");
    click(&mut h, "Save");
    h.run_steps(3);
    assert_eq!(
        std::fs::read_to_string(dir.join("tools/shop.toml")).unwrap(),
        before
    );
}

#[test]
fn a_built_in_tool_shows_its_fields_but_cannot_be_changed() {
    let (mut h, _, _) = opened_with("t_builtin-tool", false, &[]);
    open_window(&mut h);
    open_tool(&mut h, "Starter tools", "6 mm ball end mill");
    assert!(
        h.get_by_role_and_label(Role::TextInput, "Diameter")
            .accesskit_node()
            .is_disabled()
    );
    assert!(!enabled(&h, "Save"));
    assert!(!enabled(&h, "Delete tool"));
    // Its cutting data is there.
    see(&h, "Cutting data");
    h.get_by_role_and_label(Role::TextInput, "Spindle speed");
}

#[test]
fn the_name_field_uses_the_width_of_the_form_read_only_and_editable() {
    let (mut h, _, _) = opened_with("t_name-width", false, &[]);
    open_window(&mut h);
    let width = |h: &Harness<'static, State>| {
        let name = h
            .get_by_role_and_label(Role::TextInput, "Tool name")
            .accesskit_node()
            .raw_bounds()
            .unwrap();
        // The form is the window's right part, past the 270 wide list.
        let win = h
            .ctx
            .memory(|m| m.area_rect(egui::Id::new("tools_window")))
            .unwrap();
        ((name.x1 - name.x0) as f32, win.right() - name.x0 as f32)
    };
    // Read-only (a built-in library) and editable (a project one).
    open_tool(&mut h, "Starter tools", "6 mm ball end mill");
    let (read_only, room) = width(&h);
    assert!(read_only > 0.8 * room, "read-only {read_only} of {room}");
    open_tool(&mut h, "Test shop", "6 mm flat");
    let (editable, room) = width(&h);
    assert!(editable > 0.8 * room, "editable {editable} of {room}");
    assert!((read_only - editable).abs() < 2.0);
}

#[test]
fn ctrl_z_steps_back_in_the_window_not_in_the_project() {
    let (mut h, _, _) = opened_with("t_undo", false, &[]);
    open_window(&mut h);
    open_tool(&mut h, "Test shop", "6 mm flat");
    enter(&mut h, "Diameter", "9");
    let rev = snapshot(&mut h).revision;
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    let e = app(&mut h).ui.library_tools.editor.clone().unwrap();
    assert_eq!(e.form.diameter, "6");
    assert!(e.can_redo());
    assert_eq!(snapshot(&mut h).revision, rev);
    click(&mut h, "Redo change");
    h.run_steps(2);
    assert_eq!(
        app(&mut h)
            .ui
            .library_tools
            .editor
            .as_ref()
            .unwrap()
            .form
            .diameter,
        "9"
    );
}

#[test]
fn closing_with_changes_asks_first() {
    let (mut h, _, _) = opened_with("t_close", false, &[]);
    open_window(&mut h);
    open_tool(&mut h, "Test shop", "6 mm flat");
    enter(&mut h, "Diameter", "9");
    click(&mut h, "Close");
    h.run_steps(3);
    see(&h, "This tool has changes that are not saved.");
    click(&mut h, "Keep editing");
    h.run_steps(2);
    assert!(app(&mut h).ui.library_tools.open);
    click(&mut h, "Close");
    h.run_steps(2);
    click(&mut h, "Discard changes");
    h.run_steps(3);
    assert!(!app(&mut h).ui.library_tools.open);
}

#[test]
fn a_tool_is_added_and_then_deleted_after_asking() {
    let (mut h, dir, _) = opened_with("t_add-delete", false, &[]);
    open_window(&mut h);
    click(&mut h, "Test shop");
    h.run_steps(3);
    click(&mut h, "Add tool");
    until(&mut h, |s| s.tools.get("shop#new-tool").is_some());
    let text = std::fs::read_to_string(dir.join("tools/shop.toml")).unwrap();
    assert!(text.contains("new-tool"), "{text}");
    see_contains(&h, "Added the tool new-tool.");
    // The new tool is the one shown.
    h.get_by_role_and_label(Role::TextInput, "Tool name");
    click(&mut h, "Delete tool");
    h.run_steps(3);
    see_contains(&h, "Delete the tool new-tool from its library?");
    // Keep first.
    click(&mut h, "Keep");
    h.run_steps(2);
    assert!(
        h.query_by_label_contains("Delete the tool new-tool")
            .is_none()
    );
    click(&mut h, "Delete tool");
    h.run_steps(3);
    click_last(&mut h, "Delete");
    until(&mut h, |s| s.tools.get("shop#new-tool").is_none());
    see_contains(&h, "Deleted the tool new-tool.");
    assert!(
        !std::fs::read_to_string(dir.join("tools/shop.toml"))
            .unwrap()
            .contains("new-tool")
    );
    // The library is shown again, with its other tool.
    see(&h, "Add tool");
}

#[test]
fn keys_reach_the_windows_buttons() {
    let (mut h, _, _) = opened_with("t_keys", false, &[]);
    open_window(&mut h);
    open_tool(&mut h, "Test shop", "6 mm flat");
    // Tab walks the window's controls: the text fields take the keyboard
    // focus one after another, then the buttons.
    h.get_by_role_and_label(Role::TextInput, "Tool name")
        .focus();
    h.run_steps(2);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..80 {
        h.key_press(egui::Key::Tab);
        h.run_steps(1);
        if let Some(label) = h
            .query_all_by_role(Role::Button)
            .find(|n| n.accesskit_node().is_focused())
            .and_then(|n| n.accesskit_node().label())
        {
            seen.insert(label.to_owned());
        }
    }
    assert!(seen.contains("Close"), "{seen:?}");
}

/// The label is on screen at least once: a library or post name shows in the
/// list and again as the heading of its details.
pub(super) fn see(h: &Harness<'static, State>, label: &str) {
    assert!(
        h.query_all_by_label(label).next().is_some(),
        "no `{label}` on screen"
    );
}

pub(super) fn see_contains(h: &Harness<'static, State>, text: &str) {
    assert!(
        h.query_all_by_label_contains(text).next().is_some(),
        "nothing with `{text}` on screen"
    );
}

/// Clicks the first widget with the label: the list comes before the
/// details.
pub(super) fn click(h: &mut Harness<'static, State>, label: &str) {
    // A long list has the widget below its end: scroll to it first.
    h.get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no `{label}`"))
        .scroll_to_me();
    h.run_steps(5);
    h.get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no `{label}`"))
        .click();
    h.run_steps(3);
}

/// Clicks the last widget with the label: the window's own buttons come
/// after the ribbon's of the same name (Rename, Delete).
pub(super) fn click_last(h: &mut Harness<'static, State>, label: &str) {
    h.get_all_by_label(label)
        .last()
        .unwrap_or_else(|| panic!("no `{label}`"))
        .click();
    h.run_steps(3);
}

/// A library and a tool have their pane's buttons on a right-click menu
/// (#72).
#[test]
fn a_library_and_a_tool_have_a_menu() {
    let (mut h, _, _) = opened_with("t_menu", false, &[]);
    open_window(&mut h);
    h.get_all_by_label("Test shop")
        .next()
        .unwrap()
        .scroll_to_me();
    h.run_steps(5);
    h.get_all_by_label("Test shop")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    click(&mut h, "Add tool");
    until(&mut h, |s| s.tools.get("shop#new-tool").is_some());
    h.run_steps(3);
    h.get_all_by_role_and_label(Role::Button, &tr("tools-new-tool-name"))
        .next()
        .unwrap()
        .scroll_to_me();
    h.run_steps(5);
    h.get_all_by_role_and_label(Role::Button, &tr("tools-new-tool-name"))
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    click_last(&mut h, "Delete tool");
    h.run_steps(3);
    see_contains(&h, "from its library?");
}

/// The library file is changed while its tool is open (#154).
#[test]
fn a_tool_that_changed_in_its_file_is_loaded_again_and_not_overwritten() {
    let (mut h, dir, _) = opened_with("t_stale", false, &[]);
    open_window(&mut h);
    open_tool(&mut h, "Test shop", "6 mm flat");
    let file = dir.join("tools/shop.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let newer = text.replacen("6 mm flat", "6 mm worn", 1);
    assert_ne!(newer, text);
    std::fs::write(&file, &newer).unwrap();
    enter(&mut h, "Diameter", "6.35");
    assert!(h.query_by_label("Load the new values").is_none());
    click(&mut h, "Save");
    h.run_steps(3);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
    see_contains(&h, "Not saved: this tool has changed in its file");
    click(&mut h, "Load the new values");
    until(&mut h, |s| {
        s.tools
            .get("shop#flat-6")
            .is_some_and(|t| t.name == "6 mm worn")
    });
    h.run_steps(3);
    assert!(h.query_by_label("Load the new values").is_none());
    let e = app(&mut h).ui.library_tools.editor.as_ref().unwrap();
    assert!(!e.is_dirty() && e.form.name == "6 mm worn");
    enter(&mut h, "Diameter", "5.9");
    click(&mut h, "Save");
    h.run_steps(3);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("6 mm worn") && text.contains("5.9"), "{text}");
}
