// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window between a drawing file and its place on a Sheet (D19 §5.3):
//! the unit of the file and the size it gives, against the sheet, before
//! anything changes.

use super::UiState;
use crate::brand::{self, Palette, c};
use crate::jobs::Jobs;
use crate::text::{data, tr, tr_args};
use crate::vm::Selection;
use crate::vm::artwork::place::{Placing, picture, sheets};
use crate::vm::ribbon::current_setup;
use eframe::egui::{self, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::path::{Path, PathBuf};

/// The size of the picture, points.
const PICTURE: [f32; 2] = [260.0, 170.0];

/// Whether `p` is a drawing, which lies on a Sheet as artwork.
fn is_drawing(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase());
    ext.is_some_and(|e| crate::dialogs::DRAWING_EXTENSIONS.contains(&e.as_str()))
}

/// The Sheet that the drawing `path` is meant for: the current one, else the
/// first. `None` for another file, and in a project without a Sheet: the file
/// is a model there.
pub(super) fn sheet_for(jobs: &Jobs, selection: &Selection, path: &Path) -> Option<String> {
    let s = jobs.snapshot.as_ref().filter(|_| is_drawing(path))?;
    let all = sheets(s);
    let now = current_setup(s, selection);
    let now = now.filter(|id| all.iter().any(|x| x.id == *id));
    now.or_else(|| all.first().map(|x| x.id.clone()))
}

/// Reads `path`, which was chosen for a Sheet; the answer opens the window.
pub(super) fn picked(jobs: &mut Jobs, state: &UiState, path: PathBuf) {
    if let Some(sheet) = sheet_for(jobs, &state.selection, &path) {
        jobs.look_at_drawing(path, &sheet);
    }
}

/// The window of [`Placing`]: Enter places the drawing, Esc leaves the
/// project as it is.
pub(super) fn prompt(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    if let Some(read) = jobs.drawing.take()
        && let Some(s) = jobs.snapshot.as_ref()
    {
        state.placing = Placing::new(s, read);
    }
    // The Sheet can go while the question shows, by an undo of a job.
    let there = |p: &Placing| {
        let s = jobs.snapshot.as_ref();
        s.is_some_and(|s| sheets(s).iter().any(|x| x.id == p.on().id))
    };
    state.placing.take_if(|p| !there(p));
    let Some(p) = state.placing.as_mut() else {
        return;
    };
    let file = p.read.path.file_name();
    let file = data(file.map_or_else(String::new, |n| n.to_string_lossy().into_owned()));
    let mut answer = None;
    egui::Window::new(tr_args("place-title", &[("file", &file)]))
        .id(egui::Id::new("place_artwork"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| answer = content(ui, p, jobs.is_busy()));
    let key = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    let popup = egui::Popup::is_any_open(ctx);
    if answer.is_none() && !popup && key(egui::Key::Escape) {
        answer = Some(false);
    }
    if answer.is_none() && !popup && !jobs.is_busy() && p.can_place() && key(egui::Key::Enter) {
        answer = Some(true);
    }
    if let Some(yes) = answer {
        let p = state.placing.take().filter(|_| yes);
        if let Some(p) = p {
            let unit = p.unit.map(str::to_owned);
            jobs.place_artwork(p.read.path.clone(), unit, &p.on().id);
        }
    }
}

fn content(ui: &mut egui::Ui, p: &mut Placing, busy: bool) -> Option<bool> {
    let colours = Palette::get(ui.visuals().dark_mode);
    let weak = |t: String| egui::RichText::new(t).color(c(colours.weak_text));
    ui.set_max_width(360.0);
    draw(ui, p, colours);
    egui::Grid::new("place_artwork_facts")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            let label = ui.label(tr("place-on"));
            if p.sheets.len() > 1 {
                let list = egui::ComboBox::from_id_salt("place_artwork_sheet")
                    .selected_text(p.on().name.clone())
                    .show_ui(ui, |ui| {
                        for (i, s) in p.sheets.iter().enumerate() {
                            ui.selectable_value(&mut p.sheet, i, &s.name);
                        }
                    });
                list.response.labelled_by(label.id);
            } else {
                ui.label(&p.on().name);
            }
            ui.end_row();
            ui.label(tr("place-sheet-size"));
            ui.label(p.sheet_text());
            ui.end_row();
            ui.label(tr("place-size"));
            ui.label(egui::RichText::new(p.size_text()).strong());
            ui.end_row();
        });
    let units = p.units();
    if units.is_empty() {
        ui.label(weak(tr("place-unit-own")));
    } else {
        ui.add_space(4.0);
        ui.label(tr("place-unit-ask"));
        for (u, text) in units {
            ui.radio_value(&mut p.unit, Some(u), text);
        }
    }
    if let Some(w) = p.warning() {
        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new(w).strong()).wrap());
    }
    // A drawing can have many; the rest is under Messages after the import.
    for n in p.notes().into_iter().take(3) {
        ui.add(egui::Label::new(weak(n)).wrap());
    }
    ui.add_space(4.0);
    let mut answer = None;
    ui.horizontal(|ui| {
        let place = egui::Button::new(tr("place-yes"));
        if ui.add_enabled(p.can_place() && !busy, place).clicked() {
            answer = Some(true);
        }
        if ui.button(tr("place-no")).clicked() {
            answer = Some(false);
        }
    });
    answer
}

/// The sheet with the drawing in its middle, to scale.
fn draw(ui: &mut egui::Ui, p: &Placing, colours: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(PICTURE[0], PICTURE[1]), Sense::hover());
    let Some(art) = p.size() else {
        return;
    };
    let inner = rect.shrink(4.0);
    let sizes = (f64::from(inner.width()), f64::from(inner.height()));
    let (sheet, at, scale) = picture(p.on().size, art, sizes.0, sizes.1);
    let painter = ui.painter_at(rect);
    if p.on().size.is_some() {
        let frame = egui::Rect::from_min_size(
            inner.min + vec2(sheet[0] as f32, sheet[1] as f32),
            vec2(sheet[2] as f32, sheet[3] as f32),
        );
        let line = Stroke::new(1.0, c(colours.weak_text));
        painter.rect(frame, 0.0, c(colours.base), line, StrokeKind::Inside);
    }
    // The lines have the size that the file was read with.
    let read = p.read.look.size.map_or(1.0, |s| s[0].max(s[1]));
    let factor = art[0].max(art[1]) / read.max(1e-12) / scale;
    let line = Stroke::new(1.25, c(brand::CUTTER_ORANGE));
    for l in &p.read.look.lines {
        let points = l.iter().map(|q| {
            let x = at[0] + q[0] * factor;
            let y = at[1] + at[3] - q[1] * factor;
            inner.min + vec2(x as f32, y as f32)
        });
        painter.line(points.map(|q| pos2(q.x, q.y)).collect(), line);
    }
}
