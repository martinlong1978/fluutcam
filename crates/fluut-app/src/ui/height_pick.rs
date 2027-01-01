// SPDX-License-Identifier: MIT OR Apache-2.0

//! A height pick in the viewport (design D20 §3.2, #242): the banner with the
//! typed number, the number beside the pointer, the ring round a corner and
//! the line at the height.

use super::UiState;
use crate::brand::{self, c};
use crate::jobs::Jobs;
use crate::text::{data, tr, tr_args};
use crate::vm::height_pick::{self, HeightRow};
use crate::vm::inspector::z_text;
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};
use fluut_model::Sel;

/// What the banner asks for.
enum Answer {
    Done,
    Cancel,
}

/// The banner at the top of the viewport while a height is picked; nothing
/// for another pick. It ends the pick itself, with a typed number or
/// without.
pub fn banner(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, rect: Rect) {
    let Some(snap) = jobs.snapshot.clone() else {
        return;
    };
    let Some(mode) = state.pick.as_mut() else {
        return;
    };
    let Some(row) = mode.height_row() else {
        return;
    };
    let tp = mode.toolpath.clone();
    let name = snap
        .toolpath(&tp)
        .map_or_else(String::new, |t| data(&t.name));
    let kind = snap.toolpath(&tp).map(|t| t.kind());
    let text = tr_args(
        "height-pick-banner",
        &[("height", &row.name(kind)), ("name", &name)],
    );
    let unit = snap.project.units;
    let refused = mode.refused.clone();
    let Some(pick) = mode.height.as_mut() else {
        return;
    };
    let hover = pick.hover.as_ref().map(|h| height_pick::hit_text(h, unit));
    // Clear of the view cube in the top-right corner.
    let width = (rect.width() - 2.0 * (super::view_cube::SIDE + 50.0)).clamp(220.0, 460.0);
    let place = Rect::from_min_size(
        egui::pos2(rect.center().x - width / 2.0, rect.top() + 8.0),
        Vec2::new(width, 0.0),
    );
    let mut answer = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
    egui::Frame::popup(ui.style()).show(&mut child, |ui| {
        ui.set_width(width);
        let orange = c(brand::CUTTER_ORANGE);
        ui.add(egui::Label::new(egui::RichText::new(text).color(orange)).wrap());
        if let Some(h) = hover {
            ui.label(h);
        }
        if let Some(why) = refused {
            ui.add(egui::Label::new(egui::RichText::new(why).color(c(brand::RED))).wrap());
        }
        ui.horizontal(|ui| {
            let label = ui.label(tr("height-pick-typed"));
            let entry = egui::TextEdit::singleline(&mut pick.typed).desired_width(80.0);
            let r = ui.add(entry).labelled_by(label.id);
            if r.lost_focus() {
                ui.input(|i| {
                    if i.key_pressed(egui::Key::Enter) {
                        answer = Some(Answer::Done);
                    } else if i.key_pressed(egui::Key::Escape) {
                        answer = Some(Answer::Cancel);
                    }
                });
            }
            if ui.button(tr("pick-done")).clicked() {
                answer = Some(Answer::Done);
            }
            if ui.button(tr("height-pick-cancel")).clicked() {
                answer = Some(Answer::Cancel);
            }
        });
    });
    // Enter is Done also with the pointer on the model.
    let enter = egui::Key::Enter;
    if answer.is_none()
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, enter))
    {
        answer = Some(Answer::Done);
    }
    match answer {
        Some(Answer::Done) => done(jobs, state, &tp, row),
        Some(Answer::Cancel) => state.pick = None,
        None => {}
    }
}

/// **Done**: a typed number is the height, with no tie; without one nothing
/// changes.
fn done(jobs: &mut Jobs, state: &mut UiState, tp: &str, row: HeightRow) {
    let (Some(snap), Some(mode)) = (jobs.snapshot.clone(), state.pick.as_mut()) else {
        return;
    };
    let typed = mode
        .height
        .as_ref()
        .map_or("", |p| p.typed.trim())
        .to_owned();
    if !typed.is_empty() {
        let top = mode.source(&snap).map(|s| s.model_top);
        let z = height_pick::typed_z(&typed, snap.project.units);
        match (z, top) {
            (Ok(z), Some(top)) => {
                state
                    .entries
                    .remove(&format!("{tp}/{}/offset", row.field()));
                jobs.edit(height_pick::number_only(tp, row, z, top));
            }
            (Err(why), _) => {
                mode.refused = Some(why);
                return;
            }
            (_, None) => return,
        }
    }
    state.pick = None;
}

/// The line at a height, on the screen.
pub fn line(
    painter: &egui::Painter,
    px: &impl Fn(glam::Vec3) -> Option<Pos2>,
    points: &[[f32; 3]],
) {
    let stroke = Stroke::new(2.0, c(brand::AMBER));
    for s in points.as_chunks::<2>().0 {
        if let (Some(a), Some(b)) = (px(s[0].into()), px(s[1].into())) {
            painter.line_segment([a, b], stroke);
        }
    }
}

/// A Z in an amber box beside `at`.
pub fn number(painter: &egui::Painter, at: Pos2, z: f64, unit: fluut_model::project::DisplayUnit) {
    let text = tr_args("height-at", &[("z", &z_text(z, unit))]);
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(13.0), c(brand::INK));
    let at = at + Vec2::new(14.0, 10.0);
    let size = galley.size() + Vec2::new(10.0, 6.0);
    painter.rect_filled(Rect::from_min_size(at, size), 4.0, c(brand::AMBER));
    painter.galley(at + Vec2::new(5.0, 3.0), galley, c(brand::INK));
}

/// The ring round the corner that is pointed at or tied to.
pub fn ring(painter: &egui::Painter, at: Pos2, hover: bool) {
    let colour = if hover {
        brand::BLUE
    } else {
        brand::CUTTER_ORANGE
    };
    painter.circle_stroke(at, 6.0, Stroke::new(2.0, c(colour)));
}

/// The corner that `sel` names, if it is one.
pub fn corner_of<'a>(
    mode: &crate::vm::pick::PickMode,
    snap: &'a crate::session::Snapshot,
    sel: &Sel,
) -> Option<&'a height_pick::Corner> {
    mode.source(snap)?.corner(sel)
}
