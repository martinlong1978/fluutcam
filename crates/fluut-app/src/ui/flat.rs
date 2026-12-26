// SPDX-License-Identifier: MIT OR Apache-2.0

//! The 2D view of a Sheet (D19 §5.1): what the widget layer draws of it round
//! the picture of the renderer, and its switch.

use super::UiState;
use super::ribbon::{run_view, vm_for};
use crate::brand::{Palette, c};
use crate::jobs::Jobs;
use crate::text::tr;
use crate::vm::ribbon::Command;
use eframe::egui::{self, Rect, Vec2};

/// Free room round the sheet when all of it shows, points.
pub(super) const ROOM: f32 = 48.0;
/// From the corner of the viewport to the switch, points.
const MARGIN: f32 = 10.0;

/// The switch between the 2D and the 3D view, at the bottom right of the
/// viewport of a Sheet.
pub(super) fn switch(ui: &mut egui::Ui, jobs: &Jobs, state: &mut UiState, rect: Rect) {
    let p = *Palette::get(state.dark);
    let vm = vm_for(jobs, state, &state.selection);
    let item = vm.item(Command::FlatView);
    let mut asked = None;
    egui::Area::new(egui::Id::new("view_switch"))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(rect.right_bottom() - Vec2::splat(MARGIN))
        .constrain_to(rect)
        .show(ui.ctx(), |ui| {
            super::group_frame(&p).inner_margin(3.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (flat, text) in [(true, "view-2d"), (false, "view-3d")] {
                        let on = item.checked == flat;
                        let text = egui::RichText::new(tr(text)).color(c(p.text));
                        let r = ui.add(egui::Button::selectable(on, text));
                        if r.on_hover_text(&item.tooltip).clicked() && !on {
                            asked = Some(Command::FlatView);
                        }
                    }
                });
            });
        });
    if let Some(c) = asked {
        run_view(c, &vm, state);
    }
}
