// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Undo history window (S 08 §8.8, #112): the steps by name, the oldest
//! first. Choosing one goes back or forward to the state just after it.

use super::UiState;
use crate::brand::{Palette, c};
use crate::jobs::Jobs;
use crate::text::{data, tr, tr_args};
use eframe::egui;

/// The height of the list before it scrolls.
const LIST_HEIGHT: f32 = 360.0;

pub fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    if !state.history_open {
        return;
    }
    let Some(snap) = jobs.snapshot.clone() else {
        state.history_open = false;
        return;
    };
    let p = Palette::get(state.dark);
    let busy = jobs.is_busy();
    let done = snap.undo_labels.len();
    let total = done + snap.redo_labels.len();
    let mut chosen = None;
    let mut open = true;
    egui::Window::new(tr("history-title"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 160.0))
        .show(ctx, |ui| {
            ui.set_width(280.0);
            if busy {
                ui.label(egui::RichText::new(tr("history-busy")).color(c(crate::brand::AMBER)));
            }
            if total == 0 {
                ui.label(egui::RichText::new(tr("history-empty")).color(c(p.weak_text)));
                return;
            }
            egui::ScrollArea::vertical()
                .max_height(LIST_HEIGHT)
                .auto_shrink([false, true])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for step in 0..=total {
                        let label = if step == 0 {
                            tr("history-start")
                        } else {
                            let name = if step <= done {
                                &snap.undo_labels[done - step]
                            } else {
                                &snap.redo_labels[step - done - 1]
                            };
                            tr_args(
                                "history-step",
                                &[("n", &step.to_string()), ("name", &data(name))],
                            )
                        };
                        let mut text = egui::RichText::new(label);
                        if step > done {
                            text = text.color(c(p.weak_text));
                        }
                        let button = egui::Button::new(text)
                            .selected(step == done)
                            .min_size(egui::vec2(260.0, 0.0))
                            .right_text("");
                        if ui.add_enabled(!busy, button).clicked() && step != done {
                            chosen = Some(step as isize - done as isize);
                        }
                    }
                });
            ui.weak(tr("history-hint"));
        });
    state.history_open = open;
    if let Some(steps) = chosen {
        jobs.travel(steps);
    }
}
