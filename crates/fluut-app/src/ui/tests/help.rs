// SPDX-License-Identifier: MIT OR Apache-2.0

//! The (i) help indicator beside each setting (#24): hover shows the text,
//! a click keeps it open until the next click anywhere.

use super::*;

const MARK: &str = "About this setting";

fn shows(h: &Harness<'static, State>, text: &str) -> bool {
    h.query_by_label_contains(text).is_some()
}

/// A click at `pos`, away from any mark.
fn click_at(h: &mut Harness<'static, State>, pos: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(3);
}

#[test]
fn a_help_mark_shows_its_text_on_hover_and_keeps_it_open_on_a_click() {
    let mut h = harness();
    h.step();
    app(&mut h).ui.show_settings = true;
    h.run_steps(3);
    let text = "at most once a day";
    // One mark for each setting of the window.
    assert_eq!(
        h.get_all_by_label(MARK).count(),
        crate::ui::updates::SETTINGS.len()
    );
    assert!(!shows(&h, text));
    // Hover: the text shows while the pointer is there.
    h.get_all_by_label(MARK).next().unwrap().hover();
    h.run_steps(30);
    assert!(shows(&h, text), "the tooltip shows on hover");
    // Off the mark it goes; a click keeps it open with the pointer away.
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run_steps(3);
    assert!(!shows(&h, text));
    h.get_all_by_label(MARK).next().unwrap().click();
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run_steps(3);
    assert!(shows(&h, text), "a click keeps the text open");
    // The next click anywhere closes it.
    click_at(&mut h, egui::pos2(5.0, 880.0));
    assert!(!shows(&h, text), "a click elsewhere closes it");
    // A second click on the mark closes it too.
    h.get_all_by_label(MARK).next().unwrap().click();
    h.run_steps(2);
    assert!(shows(&h, text));
    h.get_all_by_label(MARK).next().unwrap().click();
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run_steps(3);
    assert!(!shows(&h, text));
}

#[test]
fn every_setting_of_the_settings_window_has_help() {
    for (label, help) in crate::ui::updates::SETTINGS {
        let text = crate::text::help_text(help, None);
        assert!(text.is_some_and(|t| t.len() > 20), "{label} has no help");
    }
}
