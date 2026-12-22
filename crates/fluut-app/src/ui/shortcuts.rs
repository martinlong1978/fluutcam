// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Keyboard shortcuts window (S 08 §8.8, #112): every command with its
//! keys, to change, clear or put back. What the rules are is in
//! [`crate::vm::shortcuts`].

use super::UiState;
use crate::brand::{Palette, c};
use crate::text::{tr, tr_args};
use crate::vm::ribbon::Command;
use crate::vm::shortcuts::{Chord, Refused};
use eframe::egui;

/// The height of the list before it scrolls.
const LIST_HEIGHT: f32 = 420.0;

/// The window's own state.
#[derive(Debug, Default)]
pub struct KeysWindow {
    pub open: bool,
    /// What the list is narrowed to.
    pub filter: String,
    /// The command whose new keys the next key press gives.
    pub recording: Option<Command>,
    /// The change that was refused.
    pub refused: Option<Change>,
}

/// A change that could not be made.
#[derive(Debug, Clone)]
pub struct Change {
    command: Command,
    why: Refused,
    /// It was a reset to the default keys.
    reset: bool,
}

/// While keys are being recorded, takes the key press before anything else
/// in the window sees it. Call at the start of the frame.
pub fn capture(ctx: &egui::Context, state: &mut UiState) {
    let Some(command) = state.keys_window.recording else {
        return;
    };
    if !state.keys_window.open {
        state.keys_window.recording = None;
        return;
    }
    let mut pressed = None;
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            let chord = match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some(Chord {
                    command: modifiers.command,
                    alt: modifiers.alt,
                    shift: modifiers.shift,
                    key: key.name().to_owned(),
                }),
                // `egui` turns these chords into events of their own.
                egui::Event::Copy => Some(Chord::ctrl("C")),
                egui::Event::Cut => Some(Chord::ctrl("X")),
                egui::Event::Paste(_) => Some(Chord::ctrl("V")),
                egui::Event::Key { .. } | egui::Event::Text(_) => return false,
                _ => return true,
            };
            pressed = pressed.take().or(chord);
            false
        });
    });
    let Some(chord) = pressed else {
        return;
    };
    state.keys_window.recording = None;
    if chord == Chord::plain("Escape") {
        return;
    }
    if let Err(why) = state.keys.set(command, Some(chord)) {
        state.keys_window.refused = Some(Change {
            command,
            why,
            reset: false,
        });
    }
}

/// The commands a key can run: not those that only open a menu.
fn listed(filter: &str, state: &UiState) -> Vec<Command> {
    let filter = filter.trim().to_lowercase();
    Command::all()
        .into_iter()
        .filter(|c| !c.menu_only())
        .filter(|&c| {
            filter.is_empty()
                || c.label().to_lowercase().contains(&filter)
                || state.keys.all_text(c).to_lowercase().contains(&filter)
        })
        .collect()
}

/// The refusal, with the way to go ahead all the same.
fn refusal(ui: &mut egui::Ui, state: &mut UiState) {
    let Some(change) = state.keys_window.refused.clone() else {
        return;
    };
    let name = change.command.label();
    match &change.why {
        Refused::Reserved(why) => {
            ui.label(egui::RichText::new(tr(why.message_id())).color(c(crate::brand::AMBER)));
            if ui.button(tr("shortcuts-ok")).clicked() {
                state.keys_window.refused = None;
            }
        }
        Refused::Used { chord, by } => {
            let text = tr_args(
                "shortcuts-used",
                &[("keys", &chord.text()), ("command", &by.label())],
            );
            ui.label(egui::RichText::new(text).color(c(crate::brand::AMBER)));
            ui.horizontal(|ui| {
                if ui
                    .button(tr_args("shortcuts-take", &[("command", &name)]))
                    .clicked()
                {
                    if change.reset {
                        state.keys.take_back(change.command);
                    } else {
                        let _ = state.keys.take(change.command, chord.clone());
                    }
                    state.keys_window.refused = None;
                }
                if ui.button(tr("shortcuts-keep")).clicked() {
                    state.keys_window.refused = None;
                }
            });
        }
    }
}

pub fn show(ctx: &egui::Context, state: &mut UiState) {
    if !state.keys_window.open {
        state.keys_window = KeysWindow::default();
        return;
    }
    let p = Palette::get(state.dark);
    let mut open = true;
    egui::Window::new(tr("shortcuts-title"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(560.0);
            let search = ui.add(
                egui::TextEdit::singleline(&mut state.keys_window.filter)
                    .hint_text(tr("shortcuts-search"))
                    .desired_width(f32::INFINITY),
            );
            search.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, tr("shortcuts-search"))
            });
            if let Some(command) = state.keys_window.recording {
                ui.horizontal(|ui| {
                    let name = command.label();
                    ui.strong(tr_args("shortcuts-press", &[("command", &name)]));
                    if ui.button(tr("shortcuts-cancel")).clicked() {
                        state.keys_window.recording = None;
                    }
                });
            }
            refusal(ui, state);
            ui.separator();
            let commands = listed(&state.keys_window.filter, state);
            egui::ScrollArea::vertical()
                .max_height(LIST_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Grid::new("shortcuts_list")
                        .num_columns(3)
                        .striped(true)
                        .min_col_width(150.0)
                        .show(ui, |ui| {
                            for command in commands {
                                row(ui, state, command, p);
                                ui.end_row();
                            }
                        });
                });
            ui.separator();
            let changed = state.keys.any_changed();
            if ui
                .add_enabled(changed, egui::Button::new(tr("shortcuts-reset-all")))
                .clicked()
            {
                state.keys.reset_all();
                state.keys_window.recording = None;
                state.keys_window.refused = None;
            }
        });
    state.keys_window.open = open;
}

fn row(ui: &mut egui::Ui, state: &mut UiState, command: Command, p: &Palette) {
    ui.label(command.label());
    let keys = state.keys.all_text(command);
    let keys = if keys.is_empty() {
        egui::RichText::new(tr("shortcuts-none")).color(c(p.weak_text))
    } else {
        egui::RichText::new(keys).strong()
    };
    ui.label(keys);
    ui.horizontal(|ui| {
        if ui.button(tr("shortcuts-change")).clicked() {
            state.keys_window.recording = Some(command);
            state.keys_window.refused = None;
        }
        let has = !state.keys.chords(command).is_empty();
        if ui
            .add_enabled(has, egui::Button::new(tr("shortcuts-remove")))
            .clicked()
        {
            state.keys_window.refused = None;
            let _ = state.keys.set(command, None);
        }
        let changed = state.keys.is_changed(command);
        if ui
            .add_enabled(changed, egui::Button::new(tr("shortcuts-reset")))
            .clicked()
        {
            state.keys_window.refused = state.keys.reset(command).err().map(|why| Change {
                command,
                why,
                reset: true,
            });
        }
    });
}
