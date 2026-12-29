// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools that draw in the 2D view (#139): a drag, or a click and typed
//! sizes; for lines and arcs a click for each point. Nothing changes in the
//! project before a shape is whole.

use super::UiState;
use super::flat::Flat;
use crate::brand::{self, c};
use crate::change::Change;
use crate::jobs::{Edit, Jobs};
use crate::plane::{Map2, P2};
use crate::scene::SetupScene;
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::artwork::draw::{
    Drawn, Step, Tool, dragged_shape, path_shape, set_setting, setting_rows, start_shape,
};
use crate::vm::artwork::select::ArtworkSel;
use crate::vm::artwork::snap::Catcher;
use crate::vm::setup::{RowVm, RowWidget};
use crate::vm::view2d::Steps;
use eframe::egui::{self, Align2, Key, Modifiers, PointerButton, Pos2, Shape, Stroke, Vec2};
use fluut_core::artwork::{shape_box, shape_lines};
use fluut_model::project::{ArtworkKind, DisplayUnit, Half};
use std::collections::{BTreeMap, BTreeSet};

/// About how wide the window of the typed sizes is, points.
const SIZES: f32 = 350.0;
/// How near the pointer must be to a place to catch at it, points.
const REACH: f64 = 10.0;

/// A shape that is being drawn. Places are in the frame of the scene.
#[derive(Debug, Default)]
pub struct Drawing {
    /// The Sheet drawn on.
    sheet: String,
    /// Where the drag of a shape started.
    from: Option<P2>,
    /// The place under the pointer, caught.
    pointer: Option<P2>,
    /// The start and the steps of a path.
    path: Option<(P2, Vec<Step>)>,
    /// The next step of the path is an arc.
    arc: bool,
    /// The point that the next arc goes through.
    through: Option<P2>,
    /// A click without a drag: the sizes are typed.
    typed: Option<Typed>,
}

/// The window of the typed sizes.
#[derive(Debug)]
struct Typed {
    at: P2,
    kind: ArtworkKind,
    /// What is typed and not yet in `kind`, by the key of the row.
    entries: BTreeMap<String, String>,
    error: Option<String>,
    /// The first field has had the keys.
    focused: bool,
}

impl Drawing {
    /// Something is begun that Esc gives up before it ends the tool.
    fn begun(&self) -> bool {
        self.from.is_some() || self.path.is_some() || self.typed.is_some()
    }
}

/// The ids of all artwork and inlays: what a new one is not among.
pub(super) fn taken_ids(s: &Snapshot) -> (u64, BTreeSet<String>) {
    let ids = s.project.artwork.iter().map(|a| a.id.clone());
    let inlays = s.project.inlays.iter().map(|i| i.id.clone());
    (s.edits, ids.chain(inlays).collect())
}

/// Selects the artwork that an edit added, or the pocket of the inlay.
pub(super) fn select_new(jobs: &Jobs, state: &mut UiState) {
    let (Some((edits, had)), Some(s)) = (&state.select_new, &jobs.snapshot) else {
        return;
    };
    if s.edits <= *edits {
        return;
    }
    let inlay = s.project.inlays.iter().find(|i| !had.contains(&i.id));
    if let Some(i) = inlay {
        let item = Selection::half(&i.id, Half::Pocket);
        state.select_new = None;
        return state.select(item);
    }
    let new: BTreeSet<String> = (s.project.artwork.iter())
        .map(|a| a.id.clone())
        .filter(|id| !had.contains(id))
        .collect();
    state.select_new = None;
    let Some(first) = new.first() else {
        return;
    };
    let on = (s.project.setups.iter()).find(|st| st.placed(first).is_some());
    state.selection = ArtworkSel::several(on.map(|st| st.id.as_str()), new).into();
}

/// Sends the shape, moved from the frame of the scene to the sheet.
fn send(jobs: &mut Jobs, state: &mut UiState, sheet: &str, corner: P2, mut drawn: Drawn) {
    drawn.centre = [drawn.centre[0] - corner[0], drawn.centre[1] - corner[1]];
    state.select_new = jobs.snapshot.as_ref().map(|s| taken_ids(s));
    jobs.edit(Edit::Change(Change::Draw {
        sheet: sheet.to_owned(),
        drawn: Box::new(drawn),
    }));
}

/// The shape of a path in the frame of the scene, and sends it.
fn finish(jobs: &mut Jobs, state: &mut UiState, corner: P2, closed: bool) {
    let Some(d) = state.drawing.as_mut() else {
        return;
    };
    let Some((from, steps)) = d.path.take() else {
        return;
    };
    d.through = None;
    let sheet = d.sheet.clone();
    if let Some(drawn) = path_shape(from, &steps, closed) {
        send(jobs, state, &sheet, corner, drawn);
    }
}

/// Where the sheet of the scene starts.
fn corner(scene: &SetupScene) -> P2 {
    scene.plane.sheet.map_or([0.0; 2], |b| [b[0], b[1]])
}

/// The place under `q`, caught at what a drag catches at unless Alt is down.
fn caught(
    flat: &Flat,
    scene: &SetupScene,
    maps: &[Map2],
    state: &UiState,
    q: Pos2,
    alt: bool,
    unit: DisplayUnit,
) -> P2 {
    let p = flat.mm(q);
    if !state.view2d.snap || alt {
        return p;
    }
    let pieces: Vec<Option<Map2>> = maps.iter().copied().map(Some).collect();
    let grid = state
        .view2d
        .grid
        .then(|| Steps::new(flat.mm_per_pt(), unit).minor);
    let reach = REACH * flat.mm_per_pt();
    Catcher::new(&scene.plane, &pieces, grid, reach)
        .and_then(|c| c.point(p))
        .map_or(p, |f| f.at)
}

/// The keys of a tool, before anything else takes them: Esc gives up what is
/// begun and then ends the tool; Enter ends a path, Backspace takes its last
/// point and A changes between lines and arcs.
pub(super) fn keys(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    let Some(tool) = state.view2d.draw else {
        state.drawing = None;
        return;
    };
    if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
        return;
    }
    let press = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
    if press(Key::Escape) {
        if state.drawing.as_ref().is_some_and(Drawing::begun) {
            state.drawing = None;
        } else {
            state.view2d.draw = None;
        }
        return;
    }
    if tool != Tool::Line {
        return;
    }
    let Some(d) = state.drawing.as_mut().filter(|d| d.path.is_some()) else {
        return;
    };
    if press(Key::A) {
        d.arc = !d.arc;
        d.through = None;
    }
    if press(Key::Backspace)
        && d.through.take().is_none()
        && let Some((_, steps)) = &mut d.path
        && steps.pop().is_none()
    {
        d.path = None;
    }
    if press(Key::Enter) {
        let scene = jobs.snapshot.as_ref().and_then(|s| s.scenes.get(&d.sheet));
        let from = scene.map_or([0.0; 2], |s| corner(s));
        finish(jobs, state, from, false);
    }
}

/// The pointer while a tool is on.
pub(super) fn run(
    ui: &egui::Ui,
    resp: &egui::Response,
    (jobs, state): (&mut Jobs, &mut UiState),
    (flat, scene, sheet, maps): (&Flat, &SetupScene, &str, &[Map2]),
) {
    let Some(tool) = state.view2d.draw else {
        return;
    };
    let Some(snap) = jobs.snapshot.clone() else {
        return;
    };
    let unit = snap.project.units;
    let mut d = state.drawing.take().unwrap_or_default();
    if d.sheet != sheet {
        d = Drawing {
            sheet: sheet.to_owned(),
            ..Drawing::default()
        };
    }
    let alt = ui.input(|i| i.modifiers.alt);
    let at = |state: &UiState, q: Pos2| caught(flat, scene, maps, state, q, alt, unit);
    d.pointer = resp.hover_pos().map(|q| at(state, q));
    let pressed = ui.input(|i| i.pointer.press_origin());
    let (mut shape, mut end) = (None, None);
    if tool == Tool::Line {
        // A small slip of the pointer is a click too.
        let click =
            resp.clicked_by(PointerButton::Primary) || resp.drag_stopped_by(PointerButton::Primary);
        if click && let Some(q) = resp.interact_pointer_pos() {
            let p = at(state, q);
            let near = |a: P2| {
                let far = flat.px(a).distance(flat.px(p));
                f64::from(far) <= REACH
            };
            match &mut d.path {
                None => d.path = Some((p, Vec::new())),
                Some((from, steps)) => {
                    let last = steps.last().map_or(*from, |s| s.end());
                    if near(*from) && !steps.is_empty() && d.through.is_none() {
                        end = Some(true);
                    } else if near(last) {
                        // A double click ends the path.
                        end = resp.double_clicked().then_some(false);
                    } else if !d.arc {
                        steps.push(Step::Line(p));
                    } else if let Some(through) = d.through.take() {
                        steps.push(Step::Arc(through, p));
                    } else {
                        d.through = Some(p);
                    }
                }
            }
        }
    } else {
        if resp.drag_started_by(PointerButton::Primary) {
            d.from = pressed.map(|q| at(state, q));
            d.typed = None;
        }
        if resp.drag_stopped_by(PointerButton::Primary)
            && let Some(from) = d.from.take()
            && let Some(q) = resp.interact_pointer_pos()
        {
            shape = dragged_shape(tool, from, at(state, q), unit);
        }
        if resp.clicked_by(PointerButton::Primary)
            && let Some(q) = resp.interact_pointer_pos()
            && let Some(kind) = start_shape(tool, unit)
        {
            d.typed = Some(Typed {
                at: at(state, q),
                kind,
                entries: BTreeMap::new(),
                error: None,
                focused: false,
            });
        }
    }
    let sheet = d.sheet.clone();
    state.drawing = Some(d);
    if let Some(drawn) = shape {
        send(jobs, state, &sheet, corner(scene), drawn);
    }
    if let Some(closed) = end {
        finish(jobs, state, corner(scene), closed);
    }
}

/// Puts what is typed into the shape, in the order that it can be taken.
/// Returns why something is left.
fn take_entries(t: &mut Typed, unit: DisplayUnit) -> Option<String> {
    loop {
        let mut error = None;
        let had = t.entries.len();
        t.entries.retain(
            |key, text| match set_setting(&mut t.kind, key, text, unit) {
                Ok(()) => false,
                Err(e) => {
                    error = Some(e);
                    true
                }
            },
        );
        if t.entries.len() == had || t.entries.is_empty() {
            return error;
        }
    }
}

/// One row of the window of typed sizes. Returns whether its field gave up
/// the keys just now.
fn row(ui: &mut egui::Ui, t: &mut Typed, r: &RowVm, unit: DisplayUnit, first: bool) -> bool {
    let mut left = false;
    let label = ui.label(&r.label);
    match &r.widget {
        RowWidget::Choice(choices) => {
            let now = choices.iter().find(|c| c.0 == r.value);
            let mut picked = None;
            egui::ComboBox::from_id_salt(("draw", &r.key))
                .selected_text(now.map_or("", |c| c.1.as_str()))
                .show_ui(ui, |ui| {
                    for (value, text) in choices {
                        if ui.selectable_label(*value == r.value, text).clicked() {
                            picked = Some(value.clone());
                        }
                    }
                })
                .response
                .labelled_by(label.id);
            if let Some(v) = picked {
                t.entries.insert(r.key.clone(), v);
                t.error = take_entries(t, unit);
            }
        }
        widget => {
            let mut text = t.entries.get(&r.key).cloned().unwrap_or(r.value.clone());
            let field = ui
                .horizontal(|ui| {
                    let field = egui::TextEdit::singleline(&mut text)
                        .desired_width(80.0)
                        .id_salt(("draw", &r.key));
                    let field = ui.add(field).labelled_by(label.id);
                    if let RowWidget::Number { unit: Some(u) } = widget {
                        ui.label(*u);
                    }
                    field
                })
                .inner;
            // The first size can be typed at once.
            if first && !std::mem::replace(&mut t.focused, true) {
                field.request_focus();
            }
            if field.changed() {
                t.entries.insert(r.key.clone(), text);
            }
            if field.lost_focus() {
                t.error = take_entries(t, unit);
                left = true;
            }
        }
    }
    ui.end_row();
    left
}

/// What the tool draws over the view, and its window of hints and sizes.
pub(super) fn draw(
    ui: &mut egui::Ui,
    (jobs, state): (&mut Jobs, &mut UiState),
    (flat, scene): (&Flat, &SetupScene),
) {
    let (Some(tool), Some(snap)) = (state.view2d.draw, jobs.snapshot.clone()) else {
        return;
    };
    let unit = snap.project.units;
    let Some(d) = &state.drawing else {
        return;
    };
    let painter = ui.painter_at(flat.rect);
    let stroke = Stroke::new(1.5, c(brand::CUTTER_ORANGE));
    let shown = |shape: &Drawn| {
        let turn = Map2::from(&fluut_core::artwork::turned(shape.turn));
        for line in shape_lines(&shape.kind) {
            let points = line.into_iter().map(|p| {
                let p = turn.apply(p);
                flat.px([p[0] + shape.centre[0], p[1] + shape.centre[1]])
            });
            painter.add(Shape::line(points.collect(), stroke));
        }
    };
    if let (Some(from), Some(to)) = (d.from, d.pointer)
        && let Some(shape) = dragged_shape(tool, from, to, unit)
    {
        shown(&shape);
    }
    if let Some(t) = &d.typed {
        shown(&Drawn {
            kind: t.kind.clone(),
            centre: t.at,
            turn: 0.0,
        });
    }
    if let Some((from, steps)) = &d.path {
        let mut steps = steps.clone();
        if let Some(p) = d.pointer {
            steps.push(match d.through {
                Some(through) => Step::Arc(through, p),
                None => Step::Line(p),
            });
        }
        if let Some(shape) = path_shape(*from, &steps, false) {
            shown(&shape);
        }
        painter.circle_stroke(flat.px(*from), 4.0, stroke);
    }
    if let Some(p) = d.pointer {
        painter.circle_stroke(flat.px(p), 3.0, stroke);
    }
    panel(ui, (jobs, state), (tool, unit), (flat, scene));
}

/// The hint of the tool, the buttons of a path and the typed sizes.
fn panel(
    ui: &mut egui::Ui,
    (jobs, state): (&mut Jobs, &mut UiState),
    (tool, unit): (Tool, DisplayUnit),
    (flat, scene): (&Flat, &SetupScene),
) {
    let Some(mut d) = state.drawing.take() else {
        return;
    };
    // A shape that is dragged needs no window: the hint is at the bottom.
    if tool != Tool::Line && d.typed.is_none() {
        state.drawing = Some(d);
        return;
    }
    let (mut create, mut end, mut stop) = (false, None, false);
    let name = tr(tool.label());
    let (id, pos) = match &d.typed {
        // Beside the shape, on the side with more room.
        Some(t) => {
            let at = flat.px(t.at);
            let half = shape_box(&t.kind).map_or(0.0, |b| (b[2] - b[0]) / 2.0);
            let gap = (half / flat.mm_per_pt()) as f32 + 16.0;
            let x = if at.x < flat.rect.center().x {
                (at.x + gap).min(flat.rect.right() - SIZES)
            } else {
                (at.x - gap - SIZES).max(flat.inner().left())
            };
            let id = egui::Id::new(("draw_sizes", t.at[0].to_bits(), t.at[1].to_bits()));
            (id, Pos2::new(x, at.y - 40.0))
        }
        None => (
            egui::Id::new("draw_path"),
            flat.inner().min + Vec2::splat(8.0),
        ),
    };
    egui::Window::new(tr_args("draw-title", &[("name", &name)]))
        .id(id)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::LEFT_TOP)
        .default_pos(pos)
        .show(ui.ctx(), |ui| {
            if tool == Tool::Line {
                ui.horizontal(|ui| {
                    for (arc, id) in [(false, "draw-segment-line"), (true, "draw-segment-arc")] {
                        if ui.selectable_label(d.arc == arc, tr(id)).clicked() {
                            d.arc = arc;
                            d.through = None;
                        }
                    }
                });
                if d.arc {
                    ui.label(tr("draw-hint-arc"));
                }
                ui.horizontal(|ui| {
                    let steps = d.path.as_ref().map_or(0, |p| p.1.len());
                    let open = egui::Button::new(tr("draw-finish"));
                    if ui.add_enabled(steps > 0, open).clicked() {
                        end = Some(false);
                    }
                    let close = egui::Button::new(tr("draw-close"));
                    if ui.add_enabled(steps > 0, close).clicked() {
                        end = Some(true);
                    }
                    if ui.button(tr("draw-end")).clicked() {
                        stop = true;
                    }
                });
                return;
            }
            let Some(t) = &mut d.typed else {
                return;
            };
            let mut left = false;
            egui::Grid::new("draw_sizes").num_columns(2).show(ui, |ui| {
                for (i, r) in setting_rows(&t.kind, unit).iter().enumerate() {
                    left |= row(ui, t, r, unit, i == 0);
                }
            });
            if let Some(e) = &t.error {
                ui.colored_label(c(brand::RED), e);
            }
            let ours = ui.memory(|m| m.focused().is_none()) || left;
            let mut enter = ours && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            let esc = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            ui.horizontal(|ui| {
                enter |= ui.button(tr("draw-create")).clicked();
                stop = ui.button(tr("draw-cancel")).clicked() || esc;
            });
            if enter {
                t.error = take_entries(t, unit);
                create = t.error.is_none();
            }
        });
    if let Some(closed) = end {
        state.drawing = Some(d);
        finish(jobs, state, corner(scene), closed);
        return;
    }
    if create && let Some(t) = d.typed.take() {
        let sheet = d.sheet.clone();
        state.drawing = Some(d);
        let drawn = Drawn {
            kind: t.kind,
            centre: t.at,
            turn: 0.0,
        };
        send(jobs, state, &sheet, corner(scene), drawn);
        return;
    }
    if stop {
        // Cancel gives up the sizes; End tool ends the tool.
        if d.typed.take().is_none() {
            state.view2d.draw = None;
            return;
        }
    }
    state.drawing = Some(d);
}
