// SPDX-License-Identifier: MIT OR Apache-2.0

//! The browser (S 08 §8.2): Setups and toolpaths with status icons.

use super::{UiState, artwork, icons, ribbon, status_colour, tool_libs};
use crate::brand::{self, Palette, c};
use crate::change;
use crate::dialogs::Dialogs;
use crate::jobs::{Edit, Jobs};
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::ribbon::{Command, Target};
use crate::vm::tool_libs::ToolLibRow;
use crate::vm::tree::{
    self, BodyRow, PartRow, RowStatus, ToolpathRow, TreeVm, half_text, name_of, rename_edit,
};
use eframe::egui::{self, Pos2, Sense, Shape, Stroke, Vec2};
use fluut_model::project::Half;

fn colour(st: RowStatus) -> egui::Color32 {
    status_colour(match st {
        RowStatus::NotCalculated | RowStatus::Disabled => brand::STOCK_GREY,
        RowStatus::Calculating(_) | RowStatus::Done => brand::GREEN,
        RowStatus::Stale | RowStatus::Warning => brand::AMBER,
        RowStatus::Error | RowStatus::Broken => brand::RED,
    })
}

/// What a jump asks the Browser to bring into view (#112).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reveal {
    Row(Selection),
    /// The Model group.
    Model,
}

/// How many frames a jump keeps scrolling: its group may still be opening.
pub const REVEAL_FRAMES: u8 = 20;

/// Scrolls `r` into view when the jump is to `item`.
fn reveal(state: &UiState, r: &egui::Response, item: &Selection) {
    if matches!(&state.reveal, Some((Reveal::Row(x), _)) if x == item) {
        r.scroll_to_me(Some(egui::Align::Center));
    }
}

/// A row whose name is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renaming {
    pub item: Selection,
    pub text: String,
    /// Keyboard focus has been given to the field.
    pub focused: bool,
}

pub(super) fn start_rename(snap: &Snapshot, state: &mut UiState, item: &Selection) {
    if let Some(text) = name_of(snap, item) {
        state.renaming = Some(Renaming {
            item: item.clone(),
            text,
            focused: false,
        });
    }
}

/// The name field of the row being renamed: Enter or leaving commits, Esc
/// cancels.
fn rename_field(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState) {
    let Some(r) = state.renaming.as_mut() else {
        return;
    };
    let resp = ui.add(
        egui::TextEdit::singleline(&mut r.text)
            .desired_width(140.0)
            .hint_text(tr("browser-name")),
    );
    if !r.focused {
        r.focused = true;
        resp.request_focus();
        return;
    }
    if resp.lost_focus() {
        let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let e = rename_edit(&r.item, &r.text).filter(|_| !cancelled);
        state.renaming = None;
        if let Some(e) = e {
            jobs.edit(Edit::Model(e));
        }
    }
}

/// The name of a Setup or toolpath row: click selects, double click
/// renames, drag moves, right click selects it and opens its menu. The
/// menu offers the ribbon's own commands for the row (#27).
pub(super) fn name_row(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    snap: &Snapshot,
    row: (&Selection, &str, bool),
) -> Option<egui::Response> {
    let (item, label, selected) = row;
    if state.renaming.as_ref().is_some_and(|r| r.item == *item) {
        rename_field(ui, jobs, state);
        return None;
    }
    let hidden = item
        .row_id()
        .is_some_and(|id| !state.display.draws_row(&id));
    let weak = c(Palette::get(state.dark).weak_text);
    let text = egui::RichText::new(label);
    let text = if hidden { text.color(weak) } else { text };
    let r = ui
        .selectable_label(selected, text)
        .interact(Sense::click_and_drag());
    reveal(state, &r, item);
    // The menu of one of several selected rows is for all of them.
    if r.clicked() || r.secondary_clicked() && !selected {
        state.select(item.clone());
    }
    if r.double_clicked() {
        start_rename(snap, state, item);
    }
    r.dnd_set_drag_payload(item.clone());
    if r.dnd_hover_payload::<Selection>().is_some() {
        let y = r.rect.bottom();
        ui.painter().hline(
            r.rect.x_range(),
            y,
            Stroke::new(2.0, c(brand::CUTTER_ORANGE)),
        );
    }
    if let Some(from) = r.dnd_release_payload::<Selection>()
        && let Some(e) = change::drop(snap, &from, item)
    {
        jobs.edit(e);
    }
    let menu_of = if selected {
        state.selection.clone()
    } else {
        item.clone()
    };
    r.context_menu(|ui| object_menu(ui, jobs, state, dialogs, &menu_of));
    Some(r)
}

/// The context menu of the object of a row (#27).
pub(super) fn object_menu(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    item: &Selection,
) {
    let vm = ribbon::vm_for(jobs, state, item);
    let run_with = (jobs, state, dialogs);
    ribbon::context_menu(ui, &vm, Target::of(item), false, &mut false, run_with);
}

/// A body under Model (#61): its eye, which shows or hides it, and its
/// name, which selects it; right click opens its menu. The eye runs the
/// ribbon's own Hide body command.
fn body_row(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    b: &BodyRow,
    p: &Palette,
) {
    let item = Selection::Body(b.id.clone());
    let shown = !state.display.hidden.contains(&b.id);
    ui.horizontal(|ui| {
        let look = Eye {
            shown,
            warn: false,
            label: tr_args("browser-body-shown", &[("body", &b.label)]),
            hover: tr(if shown {
                "browser-body-hide"
            } else {
                "browser-body-show"
            }),
        };
        if eye(ui, &look, p) {
            let vm = ribbon::vm_for(jobs, state, &item);
            ribbon::run(Command::ToggleBody, &vm, jobs, state, dialogs);
        }
        let text = if shown {
            egui::RichText::new(&b.label)
        } else {
            egui::RichText::new(&b.label).color(c(p.weak_text))
        };
        let r = ui.selectable_label(b.selected, text);
        reveal(state, &r, &item);
        if r.clicked() || r.secondary_clicked() {
            state.selection = item.clone();
        }
        r.context_menu(|ui| object_menu(ui, jobs, state, dialogs, &item));
    });
}

/// What the eye of a row says.
pub(super) struct Eye {
    pub shown: bool,
    /// It is hidden, and is cut all the same.
    pub warn: bool,
    /// For a screen reader.
    pub label: String,
    pub hover: String,
}

/// The eye of a row: open when its object is shown, struck through when it
/// is hidden. Screen readers hear a check box. `true` when clicked.
pub(super) fn eye(ui: &mut egui::Ui, e: &Eye, p: &Palette) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    let shown = e.shown;
    r.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::WidgetType::Checkbox, true, &e.label);
        info.selected = Some(shown);
        info
    });
    let colour = if r.hovered() {
        c(brand::CUTTER_ORANGE)
    } else if e.warn {
        c(brand::AMBER)
    } else if shown {
        c(p.text)
    } else {
        c(p.weak_text)
    };
    let o = rect.center();
    let s = Stroke::new(1.3, colour);
    let lid = |sign: f32| {
        (0..=8)
            .map(|i| {
                let t = i as f32 / 8.0;
                let x = -6.5 + 13.0 * t;
                o + Vec2::new(x, sign * 4.5 * (1.0 - (2.0 * t - 1.0).powi(2)))
            })
            .collect::<Vec<Pos2>>()
    };
    let painter = ui.painter();
    painter.add(Shape::line(lid(-1.0), s));
    painter.add(Shape::line(lid(1.0), s));
    if shown {
        painter.circle_filled(o, 2.2, colour);
    } else {
        painter.line_segment([o + Vec2::new(-6.0, 6.0), o + Vec2::new(6.0, -6.0)], s);
    }
    let clicked = r.clicked();
    r.on_hover_text(&e.hover);
    clicked
}

/// Status icon: a different shape per state, so colour is not the only
/// signal (S 08 §8.9). Painted, since the UI font has no such glyphs.
pub(super) fn status_icon(ui: &mut egui::Ui, st: RowStatus, text: &str) {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    resp.on_hover_text(text);
    paint_status(ui.painter(), r.center(), st);
}

/// The mark of a status, 12 points across: the Browser's icon, which the
/// timeline's clips have too (#59).
pub(super) fn paint_status(p: &egui::Painter, o: Pos2, st: RowStatus) {
    let col = colour(st);
    match st {
        RowStatus::NotCalculated => {
            p.circle_stroke(o, 5.0, Stroke::new(1.5, col));
        }
        RowStatus::Disabled => {
            p.circle_stroke(o, 5.0, Stroke::new(1.0, col));
            p.line_segment(
                [o + Vec2::new(-4.0, 4.0), o + Vec2::new(4.0, -4.0)],
                Stroke::new(1.0, col),
            );
        }
        RowStatus::Done => {
            p.circle_filled(o, 5.0, col);
        }
        RowStatus::Stale => {
            p.circle_stroke(o, 5.0, Stroke::new(1.5, col));
            p.circle_filled(o, 2.5, col);
        }
        RowStatus::Calculating(pct) => {
            p.circle_stroke(o, 5.0, Stroke::new(1.5, c(brand::LINE)));
            let a = f32::from(pct.max(4)) / 100.0 * std::f32::consts::TAU;
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let t = a * i as f32 / 16.0 - std::f32::consts::FRAC_PI_2;
                    o + 5.0 * Vec2::new(t.cos(), t.sin())
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(2.0, col)));
        }
        RowStatus::Broken => {
            // A broken ring: the pick that held the toolpath is gone.
            let s = Stroke::new(1.5, col);
            for (a, b) in [(0.35_f32, 2.8_f32), (3.5, 5.95)] {
                let pts: Vec<Pos2> = (0..=8)
                    .map(|i| {
                        let t = a + (b - a) * i as f32 / 8.0;
                        o + 5.0 * Vec2::new(t.cos(), t.sin())
                    })
                    .collect();
                p.add(Shape::line(pts, s));
            }
            p.line_segment([o + Vec2::new(-2.5, -2.5), o + Vec2::new(2.5, 2.5)], s);
        }
        RowStatus::Warning | RowStatus::Error => {
            let pts = vec![
                o + Vec2::new(0.0, -6.0),
                o + Vec2::new(6.0, 5.0),
                o + Vec2::new(-6.0, 5.0),
            ];
            if st == RowStatus::Error {
                p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
            } else {
                p.add(Shape::closed_line(pts, Stroke::new(1.5, col)));
            }
        }
    }
}

/// A list with a heading that folds it.
fn list(
    ui: &mut egui::Ui,
    id: (&str, &str),
    heading: &str,
    open: bool,
    rows: impl FnOnce(&mut egui::Ui),
) {
    let id = ui.make_persistent_id(id);
    let state = egui::collapsing_header::CollapsingState::load_with_default_open;
    let mut group = state(ui.ctx(), id, true);
    if open {
        group.set_open(true);
    }
    let head = group.show_header(ui, |ui| ui.label(tr(heading)));
    head.body(rows);
}

fn toolpaths(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    snap: &Snapshot,
    rows: &[ToolpathRow],
) {
    for t in rows {
        ui.horizontal(|ui| {
            path_eye(ui, jobs, state, dialogs, t);
            status_icon(ui, t.status, &t.status_text);
            if let Some(half) = t.half {
                half_icon(ui, half, t.enabled, state.dark);
            }
            let all = t.selected && state.part().is_none();
            let row = (&t.item, t.label.as_str(), all);
            if let Some(r) = name_row(ui, jobs, state, dialogs, snap, row) {
                if t.mate {
                    mate_mark(ui, &r);
                }
                r.on_hover_text(&t.detail);
            }
        });
        for part in &t.parts {
            part_row(ui, jobs, state, dialogs, part);
        }
    }
}

/// The eye of a toolpath's row (#247): it shows or hides the path with the
/// ribbon's own command.
fn path_eye(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    t: &ToolpathRow,
) {
    let shown = state.display.draws_row(&t.id);
    let look = Eye {
        shown,
        warn: false,
        label: tr_args("browser-toolpath-shown", &[("name", &t.label)]),
        hover: tr(if shown {
            "browser-toolpath-hide"
        } else {
            "browser-toolpath-show"
        }),
    };
    if eye(ui, &look, Palette::get(state.dark)) {
        let vm = ribbon::vm_for(jobs, state, &t.item);
        ribbon::run(Command::ToggleBody, &vm, jobs, state, dialogs);
    }
}

/// The mark of a half of an inlay: which one it is.
fn half_icon(ui: &mut egui::Ui, half: Half, enabled: bool, dark: bool) {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
    let text = half_text(half);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, &text));
    let icon = tree::half_icon(half);
    icons::paint(ui, rect, icon, 16.0, enabled, Palette::get(dark));
    r.on_hover_text(&text);
}

/// The other half of the selected inlay has a frame.
fn mate_mark(ui: &egui::Ui, r: &egui::Response) {
    let line = Stroke::new(1.0, c(brand::CUTTER_ORANGE));
    ui.painter()
        .rect_stroke(r.rect, 3.0, line, egui::StrokeKind::Inside);
}

/// One tool of a toolpath with several: its state, its name and its time. A
/// click selects the toolpath and shows the path of this tool alone; the menu
/// is that of the toolpath.
fn part_row(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    part: &PartRow,
) {
    let weak = c(Palette::get(state.dark).weak_text);
    ui.horizontal(|ui| {
        ui.add_space(38.0);
        status_icon(ui, part.status, &part.status_text);
        let time = egui::RichText::new(&part.time).small().color(weak);
        let time = egui::WidgetText::from(time).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        // A long name is cut short, so that the time stays in view.
        let gap = ui.spacing().item_spacing.x;
        let room = (ui.available_width() - time.size().x - 2.0 * gap).max(40.0);
        let on = state.part() == Some(&*part.id);
        let r = ui
            .scope(|ui| {
                ui.set_max_width(room);
                ui.add(egui::Button::selectable(on, &part.label).truncate())
            })
            .inner
            .on_hover_text(&part.label);
        if r.clicked() || r.secondary_clicked() {
            state.select_toolpath(&part.id);
        }
        let whole = Selection::of_toolpath(&part.id);
        r.context_menu(|ui| object_menu(ui, jobs, state, dialogs, &whole));
        ui.label(time);
    });
}

pub fn show(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, dialogs: &mut Dialogs) {
    let vm = TreeVm::new(
        jobs.snapshot.as_deref(),
        jobs.running.as_ref(),
        &state.selection,
    );
    if let Some(e) = &vm.empty {
        ui.label(e);
        return;
    }
    let Some(snap) = jobs.snapshot.clone() else {
        return;
    };
    let p = Palette::get(state.dark);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for s in &vm.setups {
            let id = ui.make_persistent_id(("setup", &s.id));
            let mut group = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                true,
            );
            // A jump to one of its toolpaths or to its artwork opens a closed
            // group.
            let to = match &state.reveal {
                Some((Reveal::Row(i @ (Selection::Toolpath(_) | Selection::Half { .. })), _)) => {
                    s.toolpaths.iter().any(|x| x.item == *i)
                }
                Some((Reveal::Row(Selection::Artwork(a)), _)) => a.sheet.as_deref() == Some(&*s.id),
                _ => false,
            };
            if to {
                group.set_open(true);
            }
            group
                .show_header(ui, |ui| {
                    let item = Selection::Setup(s.id.clone());
                    name_row(
                        ui,
                        jobs,
                        state,
                        dialogs,
                        &snap,
                        (&item, &s.label, s.selected),
                    );
                    ui.label(egui::RichText::new(&s.detail).color(c(p.weak_text)).small());
                    if let Some(zero) = &s.zero {
                        ui.label(egui::RichText::new(zero).small());
                    }
                })
                .body(|ui| {
                    // A Sheet has two lists (D19 §5.2).
                    let Some(on) = &s.artwork else {
                        return toolpaths(ui, jobs, state, dialogs, &snap, &s.toolpaths);
                    };
                    list(ui, ("artwork_of", &s.id), "browser-artwork", to, |ui| {
                        if on.is_empty() {
                            let none = egui::RichText::new(tr("browser-artwork-none"));
                            ui.label(none.color(c(p.weak_text)));
                        }
                        artwork::rows(ui, (jobs, state, dialogs), &snap, Some(&s.id), on, p);
                    });
                    list(ui, ("toolpaths_of", &s.id), "browser-toolpaths", to, |ui| {
                        toolpaths(ui, jobs, state, dialogs, &snap, &s.toolpaths);
                    });
                });
        }
        let to_model = matches!(
            &state.reveal,
            Some((Reveal::Model | Reveal::Row(Selection::Body(_)), _))
        );
        let id = ui.make_persistent_id("model");
        let mut model =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
        if to_model {
            model.set_open(true);
        }
        model
            .show_header(ui, |ui| {
                // Selects the model, as a row of a Setup does (#72).
                let on = state.selection == Selection::Model;
                let r = ui.selectable_label(on, tr("browser-model"));
                if r.clicked() || r.secondary_clicked() {
                    state.selection = Selection::Model;
                }
                if matches!(state.reveal, Some((Reveal::Model, _))) {
                    r.scroll_to_me(Some(egui::Align::Center));
                }
                r.context_menu(|ui| object_menu(ui, jobs, state, dialogs, &Selection::Model));
            })
            .body(|ui| {
                for b in &vm.bodies {
                    body_row(ui, jobs, state, dialogs, b, p);
                }
                if !vm.loose.is_empty() {
                    let none = egui::RichText::new(tr("browser-artwork-loose"));
                    ui.label(none.color(c(p.weak_text)));
                    artwork::rows(ui, (jobs, state, dialogs), &snap, None, &vm.loose, p);
                }
                if !vm.loose_halves.is_empty() {
                    let none = egui::RichText::new(tr("browser-halves-loose"));
                    ui.label(none.color(c(p.weak_text)));
                    toolpaths(ui, jobs, state, dialogs, &snap, &vm.loose_halves);
                }
                super::linked::model_panel(ui, jobs, state, p);
            });
        tool_libraries(ui, jobs, state, dialogs, &vm.tool_libraries, p);
    });
    if let Some((_, frames)) = &mut state.reveal {
        *frames = frames.saturating_sub(1);
        if *frames == 0 {
            state.reveal = None;
        }
        ui.ctx().request_repaint();
    }
}

/// The tool libraries the project refers to: one row each with the file
/// name (the path as written on hover), why it is unavailable if it is,
/// and Remove; then the button that opens the native file dialog.
fn tool_libraries(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    rows: &[ToolLibRow],
    p: &Palette,
) {
    egui::CollapsingHeader::new(tr("browser-tool-libraries"))
        .default_open(true)
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.label(
                    egui::RichText::new(tr("browser-tool-libraries-none")).color(c(p.weak_text)),
                );
            }
            let mut remove = None;
            for (i, r) in rows.iter().enumerate() {
                ui.horizontal(|ui| {
                    if r.problem.is_some() {
                        status_icon(ui, RowStatus::Warning, &tr("status-warning"));
                    }
                    let item = Selection::ToolLibrary(i);
                    let on = state.selection == item;
                    let mut label = ui.selectable_label(on, &r.name);
                    label = label.on_hover_text(&r.reference);
                    if let Some(why) = &r.problem {
                        label = label.on_hover_text(why);
                    }
                    if label.clicked() || label.secondary_clicked() {
                        state.selection = item.clone();
                    }
                    label.context_menu(|ui| object_menu(ui, jobs, state, dialogs, &item));
                    if ui.small_button(tr("browser-tool-library-remove")).clicked() {
                        remove = Some(i);
                    }
                });
                if let Some(why) = &r.problem {
                    ui.label(egui::RichText::new(why).color(c(p.weak_text)).small());
                }
            }
            if let Some(i) = remove {
                tool_libs::remove(jobs, state, i);
            }
            if ui.button(tr("browser-tool-library-add")).clicked() {
                state.add_tool_library = true;
            }
            if let Some(note) = &state.tool_lib_note {
                ui.label(egui::RichText::new(note).color(c(p.weak_text)).small());
            }
        });
}
