// SPDX-License-Identifier: MIT OR Apache-2.0

//! **Open application data** (#228): the folder in use, from the Library tab,
//! the command palette and the Settings window. No test opens a window of the
//! desktop: each gives the opener.

use super::*;
use crate::ui::data_folder::Opener;
use egui::accesskit::Role;
use std::sync::{Arc, Mutex, mpsc};

const OPEN: &str = "Open application data";

type Opened = Arc<Mutex<Vec<PathBuf>>>;

/// A window whose data folder, which does not exist yet, is returned, with
/// the folders the opener was given. The opener fails when `fails`.
fn window(name: &str, fails: bool) -> (Harness<'static, State>, PathBuf, Opened) {
    let dir = temp(name).join("data");
    let _ = std::fs::remove_dir_all(&dir);
    let mut h = harness();
    h.step();
    app(&mut h).jobs.user_dir = Some(dir.clone());
    let opened = Opened::default();
    let seen = opened.clone();
    app(&mut h).ui.data_folder.opener = Opener::new(move |p| {
        seen.lock().unwrap().push(p.to_owned());
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(match fails {
            true => Err(std::io::Error::other("no file manager")),
            false => Ok(()),
        });
        rx
    });
    (h, dir, opened)
}

fn button_of<'a>(h: &'a Harness<'static, State>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::Button, label)
}

#[test]
fn the_library_tab_makes_the_folder_and_opens_it_without_a_project() {
    let (mut h, dir, opened) = window("data_library", false);
    stage(&mut h, "LIBRARY");
    assert!(!dir.exists());
    button_of(&h, OPEN).click();
    h.run_steps(3);
    assert!(dir.is_dir());
    assert_eq!(*opened.lock().unwrap(), [dir]);
    // Nothing to tell when it opens.
    assert!(h.query_by_label("Copy path").is_none());
}

#[test]
fn the_palette_has_the_command() {
    let (mut h, dir, opened) = window("data_palette", false);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("application data".into()));
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(*opened.lock().unwrap(), [dir]);
}

#[test]
fn the_settings_window_shows_the_path_and_opens_it() {
    let (mut h, dir, opened) = window("data_settings", false);
    app(&mut h).ui.show_settings = true;
    h.run_steps(3);
    h.get_by_label(&dir.display().to_string());
    button_of(&h, OPEN).click();
    h.run_steps(3);
    assert_eq!(*opened.lock().unwrap(), [dir]);
}

/// Without a file manager the path shows, with a button that copies it.
#[test]
fn a_folder_that_cannot_be_opened_shows_its_path_to_copy() {
    let (mut h, dir, _) = window("data_fails", true);
    stage(&mut h, "LIBRARY");
    button_of(&h, OPEN).click();
    h.run_steps(3);
    let path = dir.display().to_string();
    h.get_by_label(&path);
    button_of(&h, "Copy path").click();
    h.step();
    let commands = &h.output().platform_output.commands;
    let copied = egui::OutputCommand::CopyText(path.clone());
    assert!(commands.contains(&copied), "{commands:?}");
    h.run_steps(2);
    button_of(&h, "Close").click();
    h.run_steps(3);
    assert!(h.query_by_label(&path).is_none());
}

/// A folder that cannot be made is told the same way.
#[test]
fn a_folder_that_cannot_be_made_is_not_opened() {
    let (mut h, dir, opened) = window("data_unmade", false);
    let file = dir.with_file_name("a-file");
    std::fs::write(&file, "").unwrap();
    app(&mut h).jobs.user_dir = Some(file.join("data"));
    stage(&mut h, "LIBRARY");
    button_of(&h, OPEN).click();
    h.run_steps(3);
    assert!(opened.lock().unwrap().is_empty());
    button_of(&h, "Copy path");
}

/// A window that knows no data folder greys the command.
#[test]
fn without_a_data_folder_the_command_is_greyed_out() {
    let mut h = harness();
    h.step();
    stage(&mut h, "LIBRARY");
    assert!(!enabled(&h, OPEN));
}
