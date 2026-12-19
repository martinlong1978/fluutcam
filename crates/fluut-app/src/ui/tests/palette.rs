// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command palette in the window (#60): Ctrl+K, typing, the arrow keys,
//! Enter and Escape, with the same commands as the ribbon.

use super::editing::newer;
use super::*;

const CTRL: egui::Modifiers = egui::Modifiers::COMMAND;

fn block() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    h
}

fn open_palette(h: &mut Harness<'static, State>) {
    h.key_press_modifiers(CTRL, egui::Key::K);
    h.run_steps(3);
}

fn is_open(h: &mut Harness<'static, State>) -> bool {
    app(h).ui.palette.is_some()
}

fn type_text(h: &mut Harness<'static, State>, text: &str) {
    h.event(egui::Event::Text(text.to_owned()));
    h.run_steps(3);
}

#[test]
fn ctrl_k_opens_and_closes_the_palette_and_the_search_box_has_focus() {
    let mut h = block();
    assert!(!is_open(&mut h));
    open_palette(&mut h);
    assert!(is_open(&mut h));
    h.get_by_label("Command palette");
    let focused = h.ctx.memory(|m| m.focused());
    assert_eq!(focused, Some(egui::Id::new("palette_search")));
    h.key_press_modifiers(CTRL, egui::Key::K);
    h.run_steps(3);
    assert!(!is_open(&mut h));
}

#[test]
fn escape_closes_and_gives_focus_back() {
    let mut h = block();
    h.get_by_label("Save").focus();
    h.run_steps(2);
    let before = h.ctx.memory(|m| m.focused()).expect("a button has focus");
    open_palette(&mut h);
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(!is_open(&mut h));
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(before));
}

#[test]
fn typing_filters_and_enter_runs_the_command_on_the_selection() {
    let mut h = block();
    app(&mut h).ui.selection = Selection::Toolpath("t2".into());
    h.run_steps(2);
    let before = snapshot(&mut h).project.setups[0].toolpaths.len();
    let r = snapshot(&mut h).revision;
    open_palette(&mut h);
    type_text(&mut h, "dupl");
    h.key_press(egui::Key::Enter);
    newer(&mut h, r);
    assert!(!is_open(&mut h));
    assert_eq!(
        snapshot(&mut h).project.setups[0].toolpaths.len(),
        before + 1
    );
}

#[test]
fn the_arrow_keys_move_the_row() {
    let mut h = block();
    open_palette(&mut h);
    assert_eq!(app(&mut h).ui.palette.as_ref().unwrap().state.selected, 0);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.palette.as_ref().unwrap().state.selected, 2);
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.palette.as_ref().unwrap().state.selected, 1);
}

#[test]
fn enter_on_a_command_that_cannot_run_does_nothing() {
    let mut h = block();
    app(&mut h).ui.selection = Selection::None;
    h.run_steps(2);
    let r = snapshot(&mut h).revision;
    open_palette(&mut h);
    type_text(&mut h, "undo");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    // Still open, and says why.
    assert!(is_open(&mut h));
    assert_eq!(snapshot(&mut h).revision, r);
    h.get_by_label_contains("nothing to undo");
}

#[test]
fn a_click_on_a_row_runs_it_and_a_click_outside_closes() {
    let mut h = block();
    open_palette(&mut h);
    type_text(&mut h, "stock");
    h.get_all_by_label("Stock").last().unwrap().click();
    h.run_steps(3);
    assert!(!is_open(&mut h));
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    open_palette(&mut h);
    h.hover_at(egui::pos2(5.0, 890.0));
    h.event(egui::Event::PointerButton {
        pos: egui::pos2(5.0, 890.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.event(egui::Event::PointerButton {
        pos: egui::pos2(5.0, 890.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
    assert!(!is_open(&mut h));
}

#[test]
fn other_shortcuts_do_not_fire_while_it_is_open() {
    let mut h = block();
    open_palette(&mut h);
    h.key_press_modifiers(CTRL, egui::Key::N);
    h.run_steps(3);
    assert!(!app(&mut h).dialogs.is_open());
    assert!(is_open(&mut h));
}

#[test]
fn it_does_not_open_over_a_modal_dialog() {
    let mut h = block();
    app(&mut h).ui.pending = Some(crate::vm::unsaved::Guard::new(
        crate::vm::unsaved::Next::Close,
    ));
    h.run_steps(2);
    open_palette(&mut h);
    assert!(!is_open(&mut h));
}

#[test]
fn the_title_bar_offers_the_palette_with_its_keys() {
    let mut h = block();
    h.get_by_label("Commands").click();
    h.run_steps(3);
    assert!(is_open(&mut h));
}
