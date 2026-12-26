// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork in the panels (D19 §5.2): its rows in the Browser, its inspector,
//! and the question before artwork goes that a toolpath uses.

use super::inspector::{Columns, GRID_SPACING, Reply, commit, inspector_commands, row, section};
use super::{UiState, browser, ribbon};
use crate::brand::{self, Palette, c};
use crate::dialogs::Dialogs;
use crate::jobs::{Edit, Jobs};
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::artwork::select::{ArtworkSel, added};
use crate::vm::artwork::{ArtworkRow, ArtworkVm, ArtworksVm, KEEP, UserVm, edit, users_of};
use crate::vm::ribbon::Command;
use eframe::egui::{self, Sense, Stroke, StrokeKind, Vec2};

/// What the delete of artwork waits for an answer about.
#[derive(Clone, PartialEq, Debug)]
pub struct Deleting {
    /// The artwork that goes.
    pub ids: Vec<String>,
    pub title: String,
    /// The toolpaths that cut it.
    pub users: Vec<UserVm>,
}

/// Deletes the artwork `item`. When toolpaths cut it, a window names them
/// first.
pub(super) fn delete(jobs: &mut Jobs, state: &mut UiState, item: &Selection) {
    let (Some(s), Selection::Artwork(sel)) = (jobs.snapshot.clone(), item) else {
        return;
    };
    let ids: Vec<String> = sel.artworks().into_iter().map(str::to_owned).collect();
    let users = users_of(&s, &ids);
    if users.is_empty() {
        return jobs.edit(Edit::RemoveArtwork(ids));
    }
    let names = ArtworksVm::new(&s, sel).names.join(", ");
    state.delete_artwork = Some(Deleting {
        ids,
        title: tr_args("artwork-delete-title", &[("names", &names)]),
        users,
    });
}

/// The question of [`delete`]: Enter deletes, Esc keeps the artwork.
pub(super) fn delete_prompt(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    let Some(d) = state.delete_artwork.clone() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(&d.title)
        .id(egui::Id::new("delete_artwork"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(tr("artwork-delete-users"));
            for u in &d.users {
                ui.label(format!("• {}", u.label));
            }
            ui.label(tr("artwork-delete-stay"));
            ui.horizontal(|ui| {
                if ui.button(tr("artwork-delete-yes")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("artwork-delete-no")).clicked() {
                    answer = Some(false);
                }
            });
        });
    let key = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    if answer.is_none() && key(egui::Key::Escape) {
        answer = Some(false);
    }
    if answer.is_none() && key(egui::Key::Enter) {
        answer = Some(true);
    }
    if let Some(yes) = answer {
        state.delete_artwork = None;
        if yes {
            jobs.edit(Edit::RemoveArtwork(d.ids));
        }
    }
}

/// A square in the colour of a drawing or a layer.
fn swatch(ui: &mut egui::Ui, colour: Option<[u8; 3]>, p: &Palette) {
    let Some([r, g, b]) = colour else {
        return;
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    let fill = egui::Color32::from_rgb(r, g, b);
    let line = Stroke::new(1.0, c(p.weak_text));
    let painter = ui.painter();
    painter.rect(rect, 2.0, fill, line, StrokeKind::Inside);
}

/// The rows of the artwork on `sheet`, or of what is on none.
pub(super) fn rows(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    snap: &Snapshot,
    sheet: Option<&str>,
    list: &[ArtworkRow],
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    for a in list {
        let head = |ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, d: &mut Dialogs| {
            header(ui, (jobs, state, d), snap, sheet, a, p);
        };
        if a.parts.is_empty() {
            ui.horizontal(|ui| {
                // In line with the names that have an arrow before them.
                ui.add_space(ui.spacing().indent);
                head(ui, jobs, state, dialogs);
            });
            continue;
        }
        let id = ui.make_persistent_id(("artwork", sheet, &a.id));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| head(ui, jobs, state, dialogs))
            .body(|ui| {
                for part in &a.parts {
                    ui.horizontal(|ui| {
                        swatch(ui, part.colour, p);
                        // The view has curves only of artwork that it draws.
                        let r = ui.add_enabled(
                            sheet.is_some() && a.shown,
                            egui::Button::selectable(part.selected, &part.label),
                        );
                        if r.on_hover_text(tr("artwork-part-help")).clicked() {
                            state.selection = part.item.clone().into();
                        }
                    });
                }
            });
    }
}

/// The eye, the colour and the name of an artwork.
fn header(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    snap: &Snapshot,
    sheet: Option<&str>,
    a: &ArtworkRow,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    let item = Selection::from(ArtworkSel::whole(sheet, &a.id));
    if sheet.is_some() {
        let look = browser::Eye {
            shown: a.shown,
            warn: a.cut_unseen,
            label: tr_args("artwork-shown", &[("name", &a.label)]),
            hover: a.eye.clone(),
        };
        if browser::eye(ui, &look, p) {
            let vm = ribbon::vm_for(jobs, state, &item);
            ribbon::run(Command::ToggleBody, &vm, jobs, state, dialogs);
        }
    }
    swatch(ui, a.colour, p);
    let before = state.selection.clone();
    let row = (&item, a.label.as_str(), a.selected);
    let Some(r) = browser::name_row(ui, jobs, state, dialogs, snap, row) else {
        return;
    };
    if r.clicked() && ui.input(|i| i.modifiers.shift) {
        state.selection = added(&before, sheet, &a.id);
    }
    if a.mirrored {
        let sign = egui::RichText::new(tr("artwork-mirrored")).small();
        ui.label(sign.color(c(p.weak_text)));
    }
    if a.cut_unseen {
        let sign = egui::RichText::new(tr("artwork-cut-sign")).small();
        ui.label(sign.color(c(brand::AMBER))).on_hover_text(&a.eye);
    }
}

/// The inspector of one artwork: Settings, Place, and the toolpaths that use
/// it.
pub(super) fn inspector(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    a: &ArtworkVm,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    ui.heading(&a.title);
    ui.label(egui::RichText::new(&a.subtitle).color(c(p.weak_text)));
    inspector_commands(ui, (jobs, state, dialogs));
    for n in &a.notes {
        ui.add(egui::Label::new(egui::RichText::new(n).small()).wrap());
    }
    ui.separator();
    let sheet = match &state.selection {
        Selection::Artwork(x) => x.sheet.clone(),
        _ => None,
    };
    // Its own place in the list, not that of what was shown before.
    let scroll = egui::ScrollArea::vertical().id_salt(("artwork", &a.id));
    scroll.show(ui, |ui| {
        let cols = Columns::of(ui, &a.groups, &[]);
        for g in &a.groups {
            section(ui, &g.label, p);
            ui.add_space(4.0);
            egui::Grid::new(("artwork", &a.id, g.id))
                .num_columns(2)
                .spacing(GRID_SPACING)
                .min_col_width(cols.label)
                .show(ui, |ui| {
                    for r in &g.rows {
                        let mut r = r.clone();
                        if r.key == KEEP {
                            r.value = state.keep_size.to_string();
                        }
                        let at = sheet.as_deref().unwrap_or_default();
                        let path = format!("artwork/{at}/{}/{}", a.id, r.key);
                        let Some(Reply::Text(text)) = row(ui, state, (&path, None), &r, p, cols)
                        else {
                            continue;
                        };
                        if r.key == KEEP {
                            state.keep_size = text == "true";
                        } else if let Some(s) = jobs.snapshot.clone() {
                            let keep = state.keep_size;
                            let e = edit::entry(&s, (at, &a.id), &r.key, &text, keep);
                            commit(ui, jobs, state, &path, e);
                        }
                    }
                });
            ui.add_space(10.0);
        }
        section(ui, &tr("artwork-used-by"), p);
        ui.add_space(4.0);
        if a.users.is_empty() {
            ui.label(egui::RichText::new(tr("artwork-used-by-none")).color(c(p.weak_text)));
        }
        for u in &a.users {
            if ui.link(&u.label).clicked() {
                state.selection = Selection::Toolpath(u.toolpath.clone());
            }
        }
    });
}

/// The inspector of several artworks: their names and the commands for all.
pub(super) fn several(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    a: &ArtworksVm,
    p: &Palette,
) {
    ui.heading(&a.title);
    inspector_commands(ui, run_with);
    ui.separator();
    for n in &a.names {
        ui.label(n);
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tr("artwork-several-help")).color(c(p.weak_text)));
}
