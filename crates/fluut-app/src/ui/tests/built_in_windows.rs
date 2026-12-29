// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Machines, Posts and Tools windows on the definitions that FluutCAM
//! ships (#226): changing them in place, the marks, the commands, the
//! differences and the notice after an update.

use super::editing::enter;
use super::library_tools::{click, click_last, opened_with, see, see_contains};
use super::machines::until;
use super::*;
use crate::ui::data_folder::Opener;
use egui::accesskit::Role;
use fluut_core::builtins::{
    Builtins, CODE_BROKEN, CODE_NEWER, Kind, Originals, State as FileState,
};
use std::sync::{Arc, Mutex, mpsc};

const MACHINE: &str = "built-in/machines/generic-3axis-router.machine.toml";
const TOOLS: &str = "built-in/tools/starter.tools.toml";
const POST: &str = "built-in/posts/linuxcnc.post.toml";
const MIXIN: &str = "built-in/posts/mixin/inch.post.toml";

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

fn state_of(h: &mut Harness<'static, State>, id: &str) -> FileState {
    let s = app(h).jobs.snapshot.clone().unwrap();
    s.built_in_files.iter().find(|f| f.id == id).unwrap().state
}

fn is_changed(s: &crate::session::Snapshot, id: &str) -> bool {
    s.built_in_files
        .iter()
        .any(|f| f.id == id && f.state.is_changed())
}

fn open_window(h: &mut Harness<'static, State>, name: &str) {
    stage(h, "LIBRARY");
    click(h, name);
    h.run_steps(3);
}

/// The window reads a file that the test wrote.
fn reread(h: &mut Harness<'static, State>) {
    let jobs = &mut app(h).jobs;
    jobs.edit(crate::jobs::Edit::ReloadDefinitions);
    jobs.edit(crate::jobs::Edit::ReloadToolLibraries);
    sync(h);
    h.run_steps(3);
}

fn button_enabled(h: &Harness<'static, State>, label: &str) -> bool {
    use egui_kittest::kittest::NodeT;
    let node = h.get_all_by_role_and_label(Role::Button, label).next();
    !node.unwrap().accesskit_node().is_disabled()
}

/// Answers the question of a reset.
fn say_yes(h: &mut Harness<'static, State>) {
    see_contains(h, "are lost");
    h.get_by_role_and_label(Role::Button, "Reset").click();
    h.run_steps(3);
}

fn right_click(h: &mut Harness<'static, State>, label: &str) {
    h.get_all_by_label(label).next().unwrap().scroll_to_me();
    h.run_steps(5);
    h.get_all_by_label(label).next().unwrap().click_secondary();
    h.run_steps(3);
}

fn set_machine_rapid(h: &mut Harness<'static, State>, value: &str) {
    let field = "Max rapid feed";
    h.get_by_role_and_label(Role::TextInput, field)
        .scroll_to_me();
    h.run_steps(3);
    enter(h, field, value);
}

#[test]
fn a_built_in_machine_is_changed_in_place_marked_and_reset() {
    let (mut h, _, user) = opened_with("bw_machine", true, &[]);
    let file = user.join(MACHINE);
    let original = read(&file);
    open_window(&mut h, "Machines");
    click(&mut h, "Generic 3-axis router");
    see_contains(&h, "a copy is the better way");
    see(
        &h,
        "File: built-in/machines/generic-3axis-router.machine.toml",
    );
    assert!(h.query_by_label("Changed").is_none());
    assert!(!button_enabled(&h, "Reset to original"));
    assert!(!button_enabled(&h, "Show differences"));
    assert!(button_enabled(&h, "Show in folder"));

    set_machine_rapid(&mut h, "1234");
    click(&mut h, "Save");
    h.run_steps(3);
    let note = app(&mut h).ui.machines.note.clone();
    assert!(note.as_ref().is_some_and(|(e, _)| !e), "{note:?}");
    until(&mut h, |s| is_changed(s, "fluut/generic-3axis-router"));
    let new = read(&file);
    assert!(new.contains("max_rapid = 1234"), "{new}");
    // The comments of the file stay.
    assert!(new.contains("# A generic 3-axis router"), "{new}");
    see(&h, "Changed");
    assert!(h.query_by_label("Newer original").is_none());

    // The menu of the row has the command too.
    right_click(&mut h, "Generic 3-axis router");
    click_last(&mut h, "Reset to original");
    say_yes(&mut h);
    until(&mut h, |s| !is_changed(s, "fluut/generic-3axis-router"));
    assert_eq!(read(&file), original);
    see_contains(&h, "is the original again");
    let e = app(&mut h).ui.machines.editor.as_ref().unwrap();
    assert!(!e.is_dirty());
    assert_eq!(
        e.form.text(crate::vm::machines::Field::MaxRapid),
        Some("15000")
    );
}

#[test]
fn a_built_in_machine_that_changed_in_its_file_is_not_overwritten() {
    let (mut h, _, user) = opened_with("bw_stale", true, &[]);
    let file = user.join(MACHINE);
    let original = read(&file);
    open_window(&mut h, "Machines");
    click(&mut h, "Generic 3-axis router");
    set_machine_rapid(&mut h, "1234");
    let theirs = original.replace("max_rapid = 15000", "max_rapid = 2222");
    std::fs::write(&file, &theirs).unwrap();
    click(&mut h, "Save");
    let note = app(&mut h).ui.machines.note.clone();
    assert!(
        note.as_ref()
            .is_some_and(|(_, t)| t.contains("has changed in its file")),
        "{note:?}"
    );
    assert_eq!(read(&file), theirs);
    // The typed value stays until the new ones are asked for.
    let e = app(&mut h).ui.machines.editor.as_ref().unwrap();
    assert!(e.is_dirty());
    click(&mut h, "Load the new values");
    until(&mut h, |s| is_changed(s, "fluut/generic-3axis-router"));
    let e = app(&mut h).ui.machines.editor.as_ref().unwrap();
    assert_eq!(
        e.form.text(crate::vm::machines::Field::MaxRapid),
        Some("2222")
    );
}

#[test]
fn a_machine_file_with_an_error_is_marked_and_repaired_by_reset() {
    let (mut h, _, user) = opened_with("bw_broken", true, &[]);
    let file = user.join(MACHINE);
    let original = read(&file);
    std::fs::write(&file, "id = [\n").unwrap();
    reread(&mut h);
    let s = app(&mut h).jobs.snapshot.clone().unwrap();
    assert!(s.warnings.iter().any(|d| d.code == CODE_BROKEN));
    // The messages name the command, not a file to delete.
    see_contains(&h, "use Reset to original");
    assert!(h.query_by_label_contains("delete the file").is_none());

    open_window(&mut h, "Machines");
    click(&mut h, "fluut/generic-3axis-router");
    see(&h, "Error");
    see_contains(&h, "generic-3axis-router.machine.toml:1:");
    click(&mut h, "Reset to original");
    say_yes(&mut h);
    until(&mut h, |s| s.warnings.iter().all(|d| d.code != CODE_BROKEN));
    assert_eq!(read(&file), original);
}

#[test]
fn a_tool_of_a_built_in_library_is_changed_added_deleted_and_reset() {
    let (mut h, _, user) = opened_with("bw_tools", true, &[]);
    let file = user.join(TOOLS);
    let original = read(&file);
    open_window(&mut h, "Tools");
    click(&mut h, "6 mm flat end mill");
    see_contains(&h, "For tools of your own, a copy is the better way");
    h.get_by_role_and_label(Role::TextInput, "Tool name")
        .scroll_to_me();
    h.run_steps(3);
    enter(&mut h, "Tool name", "My bit");
    click(&mut h, "Save");
    until(&mut h, |s| {
        s.tools
            .get("fluut/starter#flat-6")
            .is_some_and(|t| t.name == "My bit")
    });
    let new = read(&file);
    assert!(new.contains("# The starter tool library"), "{new}");
    see(&h, "Changed");
    assert_eq!(
        state_of(&mut h, "fluut/starter"),
        FileState::Changed {
            newer_original: false
        }
    );

    click(&mut h, "Starter tools");
    click_last(&mut h, "Add tool");
    until(&mut h, |s| s.tools.get("fluut/starter#new-tool").is_some());
    h.run_steps(3);
    click_last(&mut h, "Delete tool");
    click_last(&mut h, "Delete");
    until(&mut h, |s| s.tools.get("fluut/starter#new-tool").is_none());

    click(&mut h, "Starter tools");
    click(&mut h, "Reset to original");
    say_yes(&mut h);
    until(&mut h, |s| !is_changed(s, "fluut/starter"));
    assert_eq!(read(&file), original);
}

#[test]
fn a_broken_tool_library_has_a_row_and_is_repaired_by_reset() {
    let (mut h, _, user) = opened_with("bw_tools-broken", true, &[]);
    let file = user.join(TOOLS);
    let original = read(&file);
    std::fs::write(&file, "format = 'fluut.tools/1'\nid = [\n").unwrap();
    reread(&mut h);
    open_window(&mut h, "Tools");
    click(&mut h, "fluut/starter");
    see(&h, "Error");
    see_contains(&h, "starter.tools.toml:2:");
    assert!(h.query_by_label("Add tool").is_none());
    click(&mut h, "Reset to original");
    say_yes(&mut h);
    until(&mut h, |s| s.tools.get("fluut/starter#flat-6").is_some());
    assert_eq!(read(&file), original);
}

#[test]
fn a_built_in_post_is_opened_in_the_editor_renamed_and_reset() {
    let (mut h, _, user) = opened_with("bw_post", true, &[]);
    let file = user.join(POST);
    let original = read(&file);
    open_window(&mut h, "Posts");
    click(&mut h, "LinuxCNC");
    see_contains(&h, "For a post of your own, a copy is the better way");
    assert!(h.query_by_label("Delete post").is_none());
    click(&mut h, "Open in text editor");
    assert_eq!(app(&mut h).ui.library_posts.opened.as_deref(), Some(&*file));

    // A file that was deleted is written again to be edited.
    std::fs::remove_file(&file).unwrap();
    app(&mut h).ui.library_posts.opened = None;
    click(&mut h, "Open in text editor");
    assert_eq!(read(&file), original);
    reread(&mut h);

    h.get_by_label("Post name").scroll_to_me();
    h.run_steps(3);
    enter(&mut h, "Post name", "Mine");
    click(&mut h, "Rename");
    until(&mut h, |s| is_changed(s, "fluut/linuxcnc"));
    assert!(read(&file).contains("\"Mine\""));
    see(&h, "Changed");

    right_click(&mut h, "Mine");
    click_last(&mut h, "Reset to original");
    say_yes(&mut h);
    until(&mut h, |s| !is_changed(s, "fluut/linuxcnc"));
    assert_eq!(read(&file), original);
}

#[test]
fn a_changed_or_broken_mixin_has_a_row() {
    let (mut h, _, user) = opened_with("bw_mixin", true, &[]);
    let file = user.join(MIXIN);
    let original = read(&file);
    open_window(&mut h, "Posts");
    assert!(h.query_by_label("Inch programs").is_none());
    std::fs::write(&file, format!("{original}# mine\n")).unwrap();
    reread(&mut h);
    click(&mut h, "Inch programs");
    see(&h, "Changed");
    assert!(h.query_by_label("Error").is_none());
    assert!(h.query_by_label("This post cannot be used:").is_none());
    assert!(h.query_by_label("Make a copy").is_none() || !button_enabled(&h, "Make a copy"));

    std::fs::write(&file, "id = [\n").unwrap();
    reread(&mut h);
    click(&mut h, "fluut/mixin/inch");
    see(&h, "Error");
    click(&mut h, "Reset to original");
    say_yes(&mut h);
    until(&mut h, |s| !is_changed(s, "fluut/mixin/inch"));
    assert_eq!(read(&file), original);
}

/// The user folder as an older FluutCAM with other originals of the machine
/// left it, and a change by the user.
fn older(user: &std::path::Path) -> String {
    let (id, text) = fluut_model::machine::BUILTIN_MACHINES[0];
    let old = text.replace("max_rapid = 15000", "max_rapid = 9000");
    let originals = Originals::new("0.0.1", [(Kind::Machine, id, old.as_str())]);
    Builtins::with_originals(user, Arc::new(originals)).start();
    let file = user.join(MACHINE);
    let mine = read(&file).replace("max_rapid = 9000", "max_rapid = 4321");
    std::fs::write(&file, &mine).unwrap();
    mine
}

fn newer(name: &str) -> (Harness<'static, State>, PathBuf, String) {
    let user = std::env::temp_dir()
        .join("fluut-app-newer")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&user);
    let mine = older(&user);
    let file = super::machines::flipside(name);
    let folder = Some(user.clone());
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
    open(&mut h, file);
    (h, user.join(MACHINE), mine)
}

#[test]
fn a_newer_original_is_said_once_with_the_way_to_the_differences() {
    let (mut h, _, _) = newer("bw_notice");
    let s = app(&mut h).jobs.snapshot.clone().unwrap();
    let said = s.warnings.iter().filter(|d| d.code == CODE_NEWER);
    assert_eq!(said.count(), 1);
    click(&mut h, "Show differences");
    see_contains(&h, "compared with the original");
    see_contains(&h, "- max_rapid = 15000");
    see_contains(&h, "+ max_rapid = 4321");
    click(&mut h, "Close differences");
    assert!(h.query_by_label("Close differences").is_none());
}

#[test]
fn keep_mine_ends_the_notice_and_keeps_the_file() {
    let (mut h, file, mine) = newer("bw_keep");
    open_window(&mut h, "Machines");
    click(&mut h, "Generic 3-axis router");
    see(&h, "Newer original");
    see_contains(&h, "has a newer original");
    click(&mut h, "Keep mine");
    until(&mut h, |s| s.warnings.iter().all(|d| d.code != CODE_NEWER));
    assert_eq!(read(&file), mine);
    assert!(h.query_by_label("Newer original").is_none());
    see(&h, "Changed");
    assert!(h.query_by_label("Take the new original").is_none());
}

#[test]
fn take_the_new_original_asks_and_replaces_the_file() {
    let (mut h, file, _) = newer("bw_take");
    click(&mut h, "Show differences");
    click(&mut h, "Take the new original");
    see_contains(&h, "are lost");
    h.get_by_role_and_label(Role::Button, "Keep my file")
        .click();
    h.run_steps(3);
    assert!(read(&file).contains("4321"));
    click(&mut h, "Take the new original");
    say_yes(&mut h);
    until(&mut h, |s| !is_changed(s, "fluut/generic-3axis-router"));
    assert_eq!(
        read(&file),
        fluut_model::machine::BUILTIN_MACHINES[0]
            .1
            .replace("\r\n", "\n")
    );
    see_contains(&h, "says the same as the original");
}

#[test]
fn show_in_folder_opens_the_folder_of_any_definition_that_is_a_file() {
    let (mut h, dir, user) = opened_with("bw_folder", true, &[]);
    let opened: Arc<Mutex<Vec<PathBuf>>> = Default::default();
    let seen = opened.clone();
    app(&mut h).ui.data_folder.opener = Opener::new(move |p| {
        seen.lock().unwrap().push(p.to_owned());
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(Ok(()));
        rx
    });
    open_window(&mut h, "Machines");
    click(&mut h, "Generic 3-axis router");
    click(&mut h, "Show in folder");
    click(&mut h, "Router with rotary axis");
    click(&mut h, "Show in folder");
    let want = [
        std::path::absolute(user.join("built-in/machines")).unwrap(),
        std::path::absolute(dir.join("machines")).unwrap(),
    ];
    assert_eq!(*opened.lock().unwrap(), want);
}

#[test]
fn without_a_user_folder_editing_is_off_with_the_reason() {
    let (mut h, _, _) = opened_with("bw_none", false, &[]);
    open_window(&mut h, "Machines");
    click(&mut h, "Generic 3-axis router");
    see_contains(&h, "Editing is off: there is no user folder");
    assert!(!enabled(&h, "Save"));
    assert!(h.query_by_label("Reset to original").is_none());
    app(&mut h).ui.machines.close();
    open_window(&mut h, "Posts");
    click(&mut h, "LinuxCNC");
    see_contains(&h, "Editing is off");
    assert!(h.query_by_label("Open in text editor").is_none());
}

#[test]
fn a_folder_that_cannot_be_written_to_turns_editing_off() {
    let (mut h, _, _) = opened_with("bw_locked", true, &[]);
    app(&mut h).ui.built_in_ui.fail_writes("denied");
    open_window(&mut h, "Tools");
    click(&mut h, "6 mm flat end mill");
    see_contains(&h, "cannot be written to (denied)");
    assert!(!enabled(&h, "Save"));
    assert!(!enabled(&h, "Delete tool"));
}
