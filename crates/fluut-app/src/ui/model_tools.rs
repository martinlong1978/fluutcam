// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panels of the Model tab's tools over the viewport (#61): Measure
//! with its values to copy, and Section view with its plane, offset and
//! flip. Both are view states: nothing here edits the project.

use super::UiState;
use super::viewport::shown_scene;
use crate::brand::{Palette, c};
use crate::jobs::Jobs;
use crate::text::tr;
use crate::vm::inspector::display as display_unit;
use crate::vm::measure::MeasureVm;
use crate::vm::section::{SectionPlane, SectionState, model_bounds};
use eframe::egui::{self, Rect, Vec2};
use fluut_model::FieldKind;

/// The width of a panel's text.
const WIDTH: f32 = 260.0;

fn frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(c(p.panel).gamma_multiply(0.96))
        .stroke(egui::Stroke::new(1.0, c(p.line)))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(8.0)
}

/// The panels of the tools that are on, at the top left of the viewport.
pub(super) fn panels(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, rect: Rect) {
    if state.display.measure.is_none() && state.display.section.is_none() {
        return;
    }
    let Some(snap) = jobs.snapshot.clone() else {
        return;
    };
    let p = *Palette::get(state.dark);
    let scene = shown_scene(&snap, &state.selection);
    let unit = snap.project.units;
    egui::Area::new(egui::Id::new("model_tools"))
        .fixed_pos(rect.left_top() + Vec2::new(10.0, 32.0))
        .constrain_to(rect)
        .show(ui.ctx(), |ui| {
            ui.set_max_width(WIDTH + 20.0);
            if let Some(m) = &state.display.measure {
                let vm = MeasureVm::new(scene.as_deref(), m, unit);
                let mut end = false;
                let mut clear = false;
                frame(&p).show(ui, |ui| measure(ui, &vm, &p, (&mut clear, &mut end)));
                if let Some(m) = &mut state.display.measure
                    && clear
                {
                    m.picks.clear();
                }
                if end {
                    state.display.measure = None;
                }
                ui.add_space(6.0);
            }
            if state.display.section.is_some() {
                let bounds = scene.as_deref().and_then(model_bounds);
                let mut close = false;
                frame(&p).show(ui, |ui| {
                    if let Some(s) = &mut state.display.section {
                        close = section(ui, s, bounds.as_ref(), unit, &p);
                    }
                });
                if close {
                    state.display.section = None;
                }
            }
        });
}

/// The Measure panel: what to do, what is picked, the values with a Copy
/// button each, Copy all, Clear and Cancel.
fn measure(ui: &mut egui::Ui, vm: &MeasureVm, p: &Palette, (clear, end): (&mut bool, &mut bool)) {
    ui.set_width(WIDTH);
    ui.label(egui::RichText::new(tr("measure-title")).strong());
    ui.label(egui::RichText::new(&vm.prompt).color(c(p.weak_text)));
    for x in &vm.picked {
        ui.label(egui::RichText::new(x).small());
    }
    if !vm.rows.is_empty() {
        ui.add_space(4.0);
        egui::Grid::new("measure_rows")
            .num_columns(3)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                for r in &vm.rows {
                    ui.label(egui::RichText::new(&r.label).color(c(p.weak_text)));
                    ui.label(egui::RichText::new(&r.text).strong());
                    let copy = ui
                        .small_button(tr("measure-copy"))
                        .on_hover_text(tr("measure-copy-tooltip"));
                    if copy.clicked() {
                        ui.ctx().copy_text(r.copy.clone());
                    }
                    ui.end_row();
                }
            });
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let all = ui.add_enabled(
            !vm.rows.is_empty(),
            egui::Button::new(tr("measure-copy-all")),
        );
        if all.clicked() {
            ui.ctx().copy_text(vm.copy_all.clone());
        }
        if ui
            .add_enabled(
                !vm.picked.is_empty(),
                egui::Button::new(tr("measure-clear")),
            )
            .clicked()
        {
            *clear = true;
        }
        if ui
            .button(tr("measure-cancel"))
            .on_hover_text(tr("measure-cancel-tooltip"))
            .clicked()
        {
            *end = true;
        }
    });
}

/// The Section view panel: the plane, its offset to drag or type, Flip and
/// Close. `true` when Close was clicked.
fn section(
    ui: &mut egui::Ui,
    s: &mut SectionState,
    bounds: Option<&crate::scene::Bounds>,
    unit: fluut_model::project::DisplayUnit,
    p: &Palette,
) -> bool {
    ui.set_width(WIDTH);
    ui.label(egui::RichText::new(tr("section-title")).strong());
    ui.horizontal(|ui| {
        ui.label(tr("section-plane"));
        for (plane, label) in [
            (SectionPlane::X, "X"),
            (SectionPlane::Y, "Y"),
            (SectionPlane::Z, "Z"),
        ] {
            if ui.selectable_label(s.plane == plane, label).clicked() {
                s.set_plane(plane, bounds);
            }
        }
        let face = matches!(s.plane, SectionPlane::Face { .. });
        let pick = ui
            .selectable_label(face || s.picking, tr("section-face"))
            .on_hover_text(tr("section-face-tooltip"));
        if pick.clicked() {
            s.picking = !s.picking;
            s.refused = None;
        }
    });
    if s.picking {
        ui.label(egui::RichText::new(tr("section-picking")).color(c(p.weak_text)));
    }
    let (sym, scale) = display_unit(FieldKind::Length, unit);
    let (lo, hi) = s.range(bounds).unwrap_or((s.offset - 1.0, s.offset + 1.0));
    let mut v = s.offset / scale;
    ui.horizontal(|ui| {
        ui.label(tr("section-offset"));
        let slider = egui::Slider::new(&mut v, lo / scale..=hi / scale)
            .clamping(egui::SliderClamping::Never)
            .suffix(sym.map(|u| format!(" {u}")).unwrap_or_default());
        if ui
            .add(slider)
            .on_hover_text(tr("section-offset-tooltip"))
            .changed()
        {
            s.offset = v * scale;
        }
    });
    ui.checkbox(&mut s.flip, tr("section-flip"))
        .on_hover_text(tr("section-flip-tooltip"));
    ui.label(
        egui::RichText::new(tr("section-note"))
            .small()
            .color(c(p.weak_text)),
    );
    ui.button(tr("section-close")).clicked()
}
