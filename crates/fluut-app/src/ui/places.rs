// SPDX-License-Identifier: MIT OR Apache-2.0

//! The places that a message of a toolpath is about (#144): such a message
//! is a link that goes to them one by one, and the view marks them while the
//! toolpath is selected.

use super::UiState;
use super::viewport::ViewportState;
use crate::brand::{self, c};
use crate::session::Snapshot;
use crate::text::tr;
use crate::vm::Selection;
use eframe::egui::{self, Pos2, Stroke, Vec2};
use fluut_model::project::{half_of, plan_id};

/// The text of a message as a link to `places`. A click selects the toolpath
/// and goes to the first place, or the one after that shown now.
pub(super) fn link(
    ui: &mut egui::Ui,
    state: &mut UiState,
    toolpath: &str,
    text: egui::RichText,
    places: &[[f64; 3]],
) -> egui::Response {
    let r = ui.add(egui::Link::new(text.underline()));
    if r.clicked() {
        let shown = state.place.as_ref();
        let now = shown.and_then(|p| places.iter().position(|q| q == p));
        let next = now.map_or(0, |i| (i + 1) % places.len());
        if let Some(p) = places.get(next) {
            let plan = Selection::Toolpath(plan_id(toolpath).to_owned());
            if half_of(toolpath).is_some() {
                state.select_toolpath(toolpath);
            // A tool of it that is chosen stays so.
            } else if state.selection != plan {
                state.select(plan);
            }
            state.place = Some(*p);
            state.go_to = Some(*p);
        }
    }
    r.on_hover_text(tr("messages-places-help"))
}

/// The places of the messages of the selected toolpath.
fn of_selection(s: &Snapshot, state: &UiState) -> Vec<[f64; 3]> {
    let Selection::Toolpath(id) = &state.selection else {
        return Vec::new();
    };
    let all = s.diagnostics(id).iter();
    all.flat_map(|d| d.places.iter().copied()).collect()
}

fn vec3(p: [f64; 3]) -> glam::Vec3 {
    glam::Vec3::from(p.map(|v| v as f32))
}

/// Turns the view to the place that a click asked for.
pub(super) fn go(vs: &mut ViewportState, state: &mut UiState) {
    if let Some(p) = state.go_to.take() {
        vs.camera.target = vec3(p);
    }
}

/// Rings round the places, over all else in the view: the one looked at like
/// a finding of the simulation.
pub(super) fn draw(
    painter: &egui::Painter,
    vs: &mut ViewportState,
    state: &UiState,
    s: &Snapshot,
    rect: egui::Rect,
) {
    let size = glam::Vec2::new(rect.width(), rect.height());
    let mut marks: Vec<(Pos2, bool)> = (of_selection(s, state).into_iter())
        .filter_map(|p| {
            let q = vs.camera.project(vec3(p), size)?;
            Some((rect.min + Vec2::new(q.x, q.y), state.place == Some(p)))
        })
        .collect();
    // The one looked at is over the others.
    marks.sort_by_key(|m| m.1);
    for (at, chosen) in &marks {
        let (radius, width, colour) = if *chosen {
            (10.0, 2.5, brand::RED)
        } else {
            (7.0, 2.0, brand::AMBER)
        };
        // A dark edge: the ring is seen on a light toolpath and a light sheet.
        painter.circle_stroke(*at, radius, Stroke::new(width + 2.0, c(brand::INK)));
        painter.circle_stroke(*at, radius, Stroke::new(width, c(colour)));
    }
    vs.place_marks = marks;
}
