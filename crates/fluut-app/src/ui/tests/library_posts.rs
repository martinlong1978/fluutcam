// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Posts window: every post with its layer, version, axes and badge,
//! copy, rename, delete, the system's text editor and load errors (#63).

use super::library_tools::{click, click_last, opened_with, see, see_contains};
use super::machines::until;
use super::*;
use egui::accesskit::Role;

fn open_window(h: &mut Harness<'static, State>) {
    stage(h, "LIBRARY");
    click(h, "Posts");
    h.run_steps(3);
    assert!(app(h).ui.library_posts.open);
}

#[test]
fn posts_lists_every_post_with_layer_version_axes_and_the_untested_badge() {
    let (mut h, _, _) = opened_with("p_list", false, &[]);
    open_window(&mut h);
    see(&h, "RS-274/NGC G-code");
    see(&h, "fluut/gcode@1 · Built-in");
    see(&h, "Version 1.11");
    // The built-in posts say they are untested, as the post list does.
    assert!(h.query_all_by_label("untested").count() >= 1);
    h.get_all_by_label("Axes: X Y Z").next().unwrap();
    // The project's own post, with its rotary axis.
    see(&h, "Shop four axes");
    see(&h, "LinuxCNC, 4 axes");
    see(&h, "shop/linuxcnc-4x@1 · Project");
    h.get_all_by_label("Axes: X Y Z A").next().unwrap();
    // Mixins are not posts to choose.
    assert!(h.query_by_label_contains("fluut/mixin").is_none());
}

#[test]
fn a_built_in_post_is_read_only_and_copied_to_the_project() {
    let (mut h, dir, _) = opened_with("p_copy", false, &[]);
    open_window(&mut h);
    click(&mut h, "RS-274/NGC G-code");
    h.run_steps(3);
    see(
        &h,
        "Built-in posts cannot be changed. Make a copy to change it.",
    );
    assert!(h.query_by_label("Delete post").is_none());
    assert!(h.query_by_label("Open in text editor").is_none());
    click(&mut h, "Make a copy to edit");
    until(&mut h, |s| {
        s.post_defs.iter().any(|e| e.def.id == "user/gcode-copy")
    });
    assert!(dir.join("posts/gcode-copy.post.toml").is_file());
    see_contains(&h, "Made user/gcode-copy in posts/gcode-copy.post.toml");
    // The copy is shown, and is the project's to change.
    see_contains(&h, "File: posts/gcode-copy.post.toml");
    see(&h, "Open in text editor");
    see(&h, "Delete post");
}

#[test]
fn without_a_user_folder_the_user_copy_button_is_disabled() {
    let (mut h, _, _) = opened_with("p_no-user", false, &[]);
    open_window(&mut h);
    assert!(!enabled(&h, "Make a copy in the user folder"));
}

#[test]
fn a_project_post_is_copied_to_the_user_folder() {
    let (mut h, _, user) = opened_with("p_user-copy", true, &[]);
    open_window(&mut h);
    click(&mut h, "Shop four axes");
    h.run_steps(3);
    click(&mut h, "Copy to the user folder");
    until(&mut h, |s| {
        s.post_defs
            .iter()
            .any(|e| e.def.id == "user/linuxcnc-4x-copy")
    });
    assert!(user.join("posts/linuxcnc-4x-copy.post.toml").is_file());
    see_contains(&h, "linuxcnc-4x-copy@1 · User folder");
    see(&h, "Copy to the project");
}

#[test]
fn a_project_post_is_renamed_and_the_id_stays() {
    let (mut h, dir, _) = opened_with("p_rename", false, &[]);
    open_window(&mut h);
    click(&mut h, "Shop four axes");
    h.run_steps(3);
    assert!(
        h.get_all_by_label("Rename")
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
    see_contains(&h, "The id stays shop/linuxcnc-4x");
    super::editing::enter(&mut h, "Post name", "Shop mill");
    assert!(
        !h.get_all_by_label("Rename")
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
    click_last(&mut h, "Rename");
    until(&mut h, |s| {
        s.post_defs.iter().any(|e| {
            e.def.id == "shop/linuxcnc-4x"
                && e.def.table.get("name").and_then(|n| n.as_str()) == Some("Shop mill")
        })
    });
    see(&h, "Renamed to Shop mill.");
    let text = std::fs::read_to_string(dir.join("posts/linuxcnc-4x.post.toml")).unwrap();
    assert!(text.contains("Shop mill") && text.contains("id      = \"shop/linuxcnc-4x\""));
    see(&h, "Shop mill");
}

#[test]
fn a_project_post_opens_in_the_text_editor_and_reload_reads_it_again() {
    let (mut h, dir, _) = opened_with("p_editor", false, &[]);
    open_window(&mut h);
    click(&mut h, "Shop four axes");
    h.run_steps(3);
    click(&mut h, "Open in text editor");
    h.run_steps(2);
    let opened = app(&mut h).ui.library_posts.opened.clone().unwrap();
    assert_eq!(opened.file_name().unwrap(), "linuxcnc-4x.post.toml");
    see_contains(&h, "Opened linuxcnc-4x.post.toml.");
    // The file is changed in the editor; Reload reads it.
    let file = dir.join("posts/linuxcnc-4x.post.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("Shop four axes", "Edited outside")).unwrap();
    click(&mut h, "Reload");
    until(&mut h, |s| {
        s.post_defs
            .iter()
            .any(|e| e.def.table.get("name").and_then(|n| n.as_str()) == Some("Edited outside"))
    });
    h.get_all_by_label("Edited outside").next().unwrap();
}

#[test]
fn a_project_post_is_deleted_after_asking() {
    let (mut h, dir, _) = opened_with("p_delete", false, &[]);
    open_window(&mut h);
    click(&mut h, "Shop four axes");
    h.run_steps(3);
    click(&mut h, "Delete post");
    h.run_steps(3);
    see_contains(&h, "Delete the post file linuxcnc-4x.post.toml?");
    click(&mut h, "Keep");
    h.run_steps(2);
    assert!(dir.join("posts/linuxcnc-4x.post.toml").is_file());
    click(&mut h, "Delete post");
    h.run_steps(3);
    click_last(&mut h, "Delete");
    until(&mut h, |s| {
        !s.post_defs.iter().any(|e| e.def.id == "shop/linuxcnc-4x")
    });
    assert!(!dir.join("posts/linuxcnc-4x.post.toml").exists());
    see_contains(&h, "Deleted shop/linuxcnc-4x.");
}

#[test]
fn a_post_that_does_not_load_shows_the_loaders_message_with_its_line() {
    let (mut h, dir, _) = opened_with("p_broken", false, &[]);
    std::fs::write(
        dir.join("posts/broken.post.toml"),
        "format = \"fluut.post/1\"\nid = \"shop/broken\"\nversion = [\n",
    )
    .unwrap();
    open_window(&mut h);
    click(&mut h, "Reload");
    until(&mut h, |s| {
        s.warnings
            .iter()
            .any(|d| d.message.contains("broken.post.toml"))
    });
    click(&mut h, "broken");
    h.run_steps(3);
    see(&h, "This post cannot be used:");
    assert!(
        h.query_all_by_label_contains("line 3").count() >= 1,
        "the message names the line"
    );
    // A broken file can be opened in the editor and deleted.
    see(&h, "Open in text editor");
    assert!(
        h.query_all_by_role_and_label(Role::TextInput, "Post name")
            .next()
            .is_none()
    );
}

/// A post has its pane's buttons on a right-click menu (#72).
#[test]
fn a_post_has_a_menu() {
    let (mut h, _, _) = opened_with("p_menu", false, &[]);
    open_window(&mut h);
    // The project's posts are at the end of the list.
    h.get_all_by_label("Shop four axes")
        .next()
        .unwrap()
        .scroll_to_me();
    h.run_steps(5);
    h.get_all_by_label("Shop four axes")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    click_last(&mut h, "Delete post");
    h.run_steps(3);
    see_contains(&h, "linuxcnc-4x.post.toml");
}
