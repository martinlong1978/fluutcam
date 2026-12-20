// SPDX-License-Identifier: MIT OR Apache-2.0

//! The post warnings window (issue #78): one collapsing row per kind of
//! fallback, such as "arcs written as lines: 214 moves in 3 toolpaths",
//! with the Setups and toolpaths inside. After a post that stopped on lines
//! the controller does not accept (#87), one row per reason, with the
//! lines inside.

use super::UiState;
use crate::text::tr;
use eframe::egui;

pub fn show(ctx: &egui::Context, state: &mut UiState) {
    let Some(shown) = state.post_warnings.shown() else {
        return;
    };
    let (title, intro) = if shown.all_errors {
        ("errors-title", "errors-intro")
    } else if shown.failed {
        ("post-failed-title", "post-failed-intro")
    } else {
        ("post-warnings-title", "post-warnings-intro")
    };
    let mut close = false;
    egui::Window::new(tr(title))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.label(tr(intro));
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .id_salt("post_warnings_rows")
                .show(ui, |ui| {
                    for (i, w) in shown.rows.iter().enumerate() {
                        if w.details.is_empty() {
                            ui.label(&w.summary);
                            continue;
                        }
                        egui::CollapsingHeader::new(&w.summary)
                            .id_salt(("post_warning", i))
                            .default_open(false)
                            .show(ui, |ui| {
                                for d in &w.details {
                                    ui.label(d);
                                }
                            });
                    }
                });
            ui.add_space(4.0);
            if ui.button(tr("post-warnings-close")).clicked() {
                close = true;
            }
        });
    if close {
        state.post_warnings.close();
    }
}
