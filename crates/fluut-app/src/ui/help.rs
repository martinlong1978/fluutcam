// SPDX-License-Identifier: MIT OR Apache-2.0

//! The help indicator (#24): a small (i) beside a setting's name. Hovering
//! it shows the setting's help text; a click keeps the text open until the
//! next click anywhere, or Esc, for touch screens and longer texts. Every
//! setting uses this one widget, so they look and behave the same in both
//! themes.

use crate::text::tr;
use eframe::egui;

/// The side of the indicator, in points.
pub const SIZE: f32 = 14.0;
/// The widest the help text gets before it wraps.
const TEXT_WIDTH: f32 = 300.0;

/// Where the context keeps the indicator that is open, if any.
fn open_key() -> egui::Id {
    egui::Id::new(("fluut", "open help"))
}

/// The indicator whose text is held open by a click, if any.
pub fn open(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.data(|d| d.get_temp::<egui::Id>(open_key()))
}

fn set_open(ctx: &egui::Context, id: Option<egui::Id>) {
    ctx.data_mut(|d| match id {
        Some(id) => {
            d.insert_temp(open_key(), id);
        }
        None => d.remove::<egui::Id>(open_key()),
    });
}

/// Shows the (i) for `text`. `salt` makes its id unique (the setting's key).
pub fn mark(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
) -> egui::Response {
    let id = ui.make_persistent_id(("help-mark", salt));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(SIZE, SIZE), egui::Sense::hover());
    let resp = ui.interact(rect, id, egui::Sense::click());
    let ctx = ui.ctx().clone();
    let was_open = open(&ctx) == Some(id);
    // A click anywhere closes an open text; a click on a closed mark opens
    // its own.
    let clicked_elsewhere = ui.input(|i| i.pointer.any_click()) && !resp.clicked();
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let now_open = if resp.clicked() {
        !was_open
    } else {
        was_open && !clicked_elsewhere && !escape
    };
    if now_open != was_open {
        set_open(&ctx, now_open.then_some(id));
    }
    let v = ui.visuals();
    let colour = if now_open || resp.hovered() {
        v.strong_text_color()
    } else {
        v.weak_text_color()
    };
    let painter = ui.painter();
    let c = rect.center();
    painter.circle_stroke(c, SIZE / 2.0 - 1.0, egui::Stroke::new(1.0, colour));
    painter.text(
        c,
        egui::Align2::CENTER_CENTER,
        "i",
        egui::FontId::proportional(SIZE - 4.0),
        colour,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("help-mark")));
    ui.ctx().accesskit_node_builder(resp.id, |n| {
        n.set_description(text);
    });
    if now_open {
        let at = rect.left_bottom() + egui::vec2(0.0, 4.0);
        egui::Area::new(id.with("text"))
            .order(egui::Order::Tooltip)
            .fixed_pos(at)
            .constrain(true)
            .interactable(false)
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(TEXT_WIDTH);
                    ui.add(egui::Label::new(text).wrap());
                });
            });
        resp
    } else {
        resp.on_hover_ui(|ui| {
            ui.set_max_width(TEXT_WIDTH);
            ui.add(egui::Label::new(text).wrap());
        })
    }
}
