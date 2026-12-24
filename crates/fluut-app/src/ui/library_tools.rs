// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Tools window (spec 02 §2.4, issue #63): the tool libraries on the
//! left, grouped by library with their tools below each, and on the right
//! the library or tool chosen. Opened from the Library tab (**Tools**). What
//! it shows and does is in [`crate::vm::library_tools`]; this file paints it.
//!
//! There is no path field: a copy goes into the `tools/` folder of the
//! project or of the user folder, under a name made from the library's id.

use super::UiState;
use crate::brand::{self, c};
use crate::jobs::{Edit, Jobs};
use crate::text::{data, tr, tr_args};
use crate::vm::library_tools::{
    Errors, LibraryRow, PresetField, SHAPES, Selected, ToolEditor, ToolField, applies, copy_in,
    destinations, rows, shape_label_id,
};
use crate::vm::machines::Destination;
use eframe::egui::{self, RichText};
use fluut_model::library::LayerKind;
use std::path::Path;

/// Width of a number entry.
const NUMBER: f32 = 90.0;
/// Room for the label column and the spacing beside the name entry.
const LABELS: f32 = 170.0;
/// Width of a text entry.
const TEXT: f32 = 240.0;
/// Height of the list and the form; the window does not grow past it.
const BODY: f32 = 540.0;
/// Room below each for its buttons.
const FOOT: f32 = 40.0;

fn layer_label(layer: LayerKind) -> String {
    tr(match layer {
        LayerKind::BuiltIn => "tools-builtin",
        LayerKind::User => "tools-user",
        LayerKind::Project => "tools-project",
    })
}

/// A path as shown: the user folder's by its whole path, the project's by
/// its place in the project folder.
fn where_stored(row: &LibraryRow, file: &Path) -> String {
    match row.layer {
        LayerKind::User => tr_args("tools-file-user", &[("file", &file.display().to_string())]),
        _ => {
            let parent = file.parent().and_then(Path::file_name);
            let shown = match (parent, file.file_name()) {
                (Some(d), Some(f)) => format!("{}/{}", d.to_string_lossy(), f.to_string_lossy()),
                _ => file.display().to_string(),
            };
            tr_args("tools-file", &[("file", &shown)])
        }
    }
}

/// A text entry for `f`.
fn entry(ui: &mut egui::Ui, e: &mut ToolEditor, f: ToolField, width: f32, errors: &Errors) {
    let named = ui.label(tr(f.label_id())).id;
    ui.horizontal(|ui| {
        let mut text = e.form.text(f).unwrap_or_default().to_owned();
        let mut edit = egui::TextEdit::singleline(&mut text).desired_width(width);
        if errors.contains_key(&f) {
            edit = edit.text_color(c(brand::RED));
        }
        let r = ui
            .add_enabled_ui(!e.read_only(), |ui| {
                let size = egui::vec2(width, ui.spacing().interact_size.y);
                ui.add_sized(size, edit)
            })
            .inner
            .labelled_by(named)
            .on_hover_text(tr(f.label_id()));
        if r.changed() {
            e.edit(f, |form| {
                if let Some(t) = form.text_mut(f) {
                    *t = text;
                }
            });
        }
        if r.lost_focus() {
            e.end_typing();
        }
        let unit = f.unit();
        if !unit.is_empty() {
            ui.label(unit);
        }
    });
    match errors.get(&f) {
        Some(why) => ui.label(RichText::new(why).color(c(brand::RED))),
        None => ui.label(""),
    };
    ui.end_row();
}

fn heading(ui: &mut egui::Ui, id: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(tr(id)).strong());
}

/// The form of the selected tool.
fn form(ui: &mut egui::Ui, e: &mut ToolEditor, errors: &Errors) {
    let shape = e.form.shape;
    // The name is the one long entry: it takes the form's width less the label column.
    let name = (ui.available_width() - LABELS).max(TEXT);
    heading(ui, "tools-group-general");
    egui::Grid::new("tool_general")
        .num_columns(3)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            entry(ui, e, ToolField::Name, name, errors);
            entry(ui, e, ToolField::Number, NUMBER, errors);
        });
    heading(ui, "tools-group-geometry");
    egui::Grid::new("tool_geometry")
        .num_columns(3)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            let named = ui.label(tr(ToolField::Shape.label_id())).id;
            let mut picked = None;
            ui.add_enabled_ui(!e.read_only(), |ui| {
                egui::ComboBox::from_id_salt("tool_shape")
                    .selected_text(tr(shape_label_id(shape)))
                    .width(TEXT)
                    .show_ui(ui, |ui| {
                        for s in SHAPES {
                            if ui
                                .selectable_label(s == shape, tr(shape_label_id(s)))
                                .clicked()
                                && s != shape
                            {
                                picked = Some(s);
                            }
                        }
                    })
                    .response
                    .labelled_by(named);
            });
            if let Some(s) = picked {
                e.edit(ToolField::Shape, |f| f.shape = s);
            }
            ui.label("");
            ui.end_row();
            for f in [
                ToolField::Diameter,
                ToolField::CornerRadius,
                ToolField::HalfAngle,
                ToolField::TipDiameter,
                ToolField::PointAngle,
                ToolField::Pitch,
                ToolField::FluteLength,
                ToolField::OverallLength,
                ToolField::ShankDiameter,
            ] {
                if applies(shape, f) {
                    entry(ui, e, f, NUMBER, errors);
                }
            }
            let named = ui.label(tr(ToolField::CentreCutting.label_id())).id;
            let mut v = e.form.centre_cutting;
            let r = ui
                .add_enabled(!e.read_only(), egui::Checkbox::without_text(&mut v))
                .labelled_by(named);
            let enabled = !e.read_only();
            r.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    enabled,
                    v,
                    tr(ToolField::CentreCutting.label_id()),
                )
            });
            if r.changed() {
                e.edit(ToolField::CentreCutting, |f| f.centre_cutting = v);
            }
            ui.label("");
            ui.end_row();
        });
    heading(ui, "tools-group-holder");
    egui::Grid::new("tool_holder")
        .num_columns(3)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            entry(ui, e, ToolField::HolderDiameter, NUMBER, errors);
            entry(ui, e, ToolField::HolderLength, NUMBER, errors);
        });
    heading(ui, "tools-group-presets");
    if e.form.presets.is_empty() {
        ui.label(RichText::new(tr("tools-no-presets")).weak());
    }
    for i in 0..e.form.presets.len() {
        ui.label(
            RichText::new(tr_args(
                "tools-preset-title",
                &[("n", &(i + 1).to_string())],
            ))
            .weak(),
        );
        egui::Grid::new(("tool_preset", i))
            .num_columns(3)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for p in PresetField::ALL {
                    let width = if p == PresetField::Material {
                        TEXT
                    } else {
                        NUMBER
                    };
                    entry(ui, e, ToolField::Preset(i, p), width, errors);
                }
            });
    }
    ui.add_space(6.0);
    ui.label(RichText::new(tr("tools-units-note")).weak());
}

/// The copy buttons of a library. Returns the folder a copy was asked for.
fn copy_buttons(ui: &mut egui::Ui, row: &LibraryRow, user: bool) -> Option<Destination> {
    let mut copy = None;
    ui.horizontal_wrapped(|ui| {
        for to in destinations(row) {
            let builtin = row.layer == LayerKind::BuiltIn;
            let (label, help) = match (to, builtin) {
                (Destination::Project, true) => ("tools-make-copy", "tools-read-only"),
                (Destination::User, true) => ("tools-make-user-copy", "tools-copy-to-user-help"),
                (Destination::Project, false) => {
                    ("tools-copy-to-project", "tools-copy-to-project-help")
                }
                (Destination::User, false) => ("tools-copy-to-user", "tools-copy-to-user-help"),
            };
            let enabled = to == Destination::Project || user;
            if ui
                .add_enabled(enabled, egui::Button::new(tr(label)))
                .on_hover_text(tr(help))
                .clicked()
            {
                copy = Some(to);
            }
        }
    });
    copy
}

/// The list of libraries with their tools, and the copy menus. Returns the
/// choice (library, tool) and a copy asked for. A row's menu has the
/// buttons of its pane (#72).
fn list(
    ui: &mut egui::Ui,
    rows: &[LibraryRow],
    selected: Option<&Selected>,
    user: bool,
    asked: &mut Asked,
) {
    let mut pick = None;
    let mut copy = None;
    egui::ScrollArea::vertical()
        .id_salt("tools_list")
        .max_height(BODY - FOOT)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (i, r) in rows.iter().enumerate() {
                let on = selected.is_some_and(|s| s.library == r.key && s.tool.is_none());
                let row = ui
                    .selectable_label(on, RichText::new(&r.name).strong())
                    .on_hover_text(data(&r.reference));
                if row.clicked() || row.secondary_clicked() {
                    pick = Some((r.key.clone(), None));
                }
                row.context_menu(|ui| {
                    if let Some(to) = copy_buttons(ui, r, user) {
                        copy = Some((i, to));
                        ui.close();
                    }
                    if r.editable() && ui.button(tr("tools-add")).clicked() {
                        asked.add = Some(i);
                        ui.close();
                    }
                });
                ui.label(
                    RichText::new(format!("{} · {}", r.reference, layer_label(r.layer)))
                        .small()
                        .weak(),
                );
                if r.overridden {
                    ui.label(RichText::new(tr("tools-overridden")).small().weak());
                }
                for t in &r.tools {
                    let on = selected
                        .is_some_and(|s| s.library == r.key && s.tool.as_deref() == Some(&t.id));
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            let row = ui
                                .selectable_label(on, t.title())
                                .on_hover_text(t.summary());
                            if row.clicked() || row.secondary_clicked() {
                                pick = Some((r.key.clone(), Some(t.id.clone())));
                            }
                            row.context_menu(|ui| {
                                let delete = egui::Button::new(tr("tools-delete"));
                                if ui.add_enabled(r.editable(), delete).clicked() {
                                    asked.ask_delete = Some(Selected {
                                        library: r.key.clone(),
                                        tool: Some(t.id.clone()),
                                    });
                                    ui.close();
                                }
                            });
                            ui.label(RichText::new(t.summary()).small().weak());
                            if r.overridden {
                                ui.label(RichText::new(tr("tools-tool-replaced")).small().weak());
                            }
                        });
                    });
                }
                ui.add_space(6.0);
            }
        });
    ui.separator();
    for (to, label) in [
        (Destination::Project, "tools-new-from"),
        (Destination::User, "tools-new-user-from"),
    ] {
        ui.add_enabled_ui(to == Destination::Project || user, |ui| {
            ui.menu_button(tr(label), |ui| {
                for (i, r) in rows.iter().enumerate() {
                    if ui.button(&r.name).clicked() {
                        copy = Some((i, to));
                        ui.close();
                    }
                }
            });
        });
    }
    asked.pick = pick.or(asked.pick.take());
    asked.copy = copy.or(asked.copy.take());
}

/// Makes a copy of `from` in the folder `to` names and selects it once the
/// library reads it. The list's menus and the buttons all come here.
fn make(
    jobs: &mut Jobs,
    state: &mut UiState,
    from: &LibraryRow,
    rows: &[LibraryRow],
    to: Destination,
    dir: &Path,
) {
    let w = &mut state.library_tools;
    match copy_in(from, rows, to, dir, jobs.user_dir.as_deref()) {
        Ok(m) => {
            jobs.edit(Edit::ReloadToolLibraries);
            let shown = match to {
                Destination::Project => format!("tools/{}", file_name(&m.file)),
                Destination::User => m.file.display().to_string(),
            };
            w.note = Some((
                false,
                tr_args("tools-made", &[("id", &m.id), ("file", &shown)]),
            ));
            w.select_file = Some(m.file);
        }
        Err(why) => {
            w.note = Some((true, tr_args("tools-make-failed", &[("reason", &why)])));
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A library, and perhaps one of its tools, chosen in the list.
type Pick = (String, Option<String>);

/// What the right side asked for in one frame.
#[derive(Default)]
struct Asked {
    save: bool,
    /// Load what the file has now, over the form.
    reload: bool,
    close: bool,
    copy: Option<(usize, Destination)>,
    add: Option<usize>,
    delete: Option<Selected>,
    /// Ask whether to delete this tool: a menu's **Delete tool**.
    ask_delete: Option<Selected>,
    cancel_delete: bool,
    pick: Option<Pick>,
}

/// The window, while it is open.
pub fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    if !state.library_tools.open {
        return;
    }
    let Some(snap) = jobs.snapshot.clone() else {
        state.library_tools.open = false;
        return;
    };
    let rows = rows(&snap.tool_entries);
    let dir = snap
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let user = jobs.user_dir.is_some();
    state.library_tools.sync(&rows, &snap.tool_entries);
    let mut keep_open = true;
    let mut asked = Asked::default();
    egui::Window::new(tr("tools-title"))
        .id(egui::Id::new("tools_window"))
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(true)
        .default_width(900.0)
        .default_pos(ctx.content_rect().center() - egui::vec2(450.0, BODY / 2.0 + 50.0))
        .show(ctx, |ui| {
            let w = &mut state.library_tools;
            if w.confirm.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("tools-unsaved")).color(c(brand::AMBER)));
                    if ui.button(tr("tools-discard")).clicked() {
                        w.discard();
                    }
                    if ui.button(tr("tools-keep")).clicked() {
                        w.keep_editing();
                    }
                });
                ui.separator();
            }
            ui.horizontal_top(|ui| {
                ui.set_height(BODY);
                ui.vertical(|ui| {
                    ui.set_width(270.0);
                    let selected = w.selected.clone();
                    list(ui, &rows, selected.as_ref(), user, &mut asked);
                });
                ui.separator();
                ui.vertical(|ui| {
                    detail(ui, w, &rows, user, &mut asked);
                });
            });
            if let Some((err, text)) = &w.note {
                let colour = if *err { brand::RED } else { brand::GREEN };
                ui.label(RichText::new(text).color(c(colour)));
            }
            if w.editor.as_ref().is_some_and(|e| e.changed)
                && ui.button(tr("tools-load-new")).clicked()
            {
                asked.reload = true;
            }
        });
    apply(jobs, state, &rows, &dir, asked);
    if !keep_open {
        state.library_tools.close();
    }
}

/// The right side: the library, or the tool, chosen.
fn detail(
    ui: &mut egui::Ui,
    w: &mut crate::vm::library_tools::ToolsWindow,
    rows: &[LibraryRow],
    user: bool,
    asked: &mut Asked,
) {
    let Some(sel) = w.selected.clone() else {
        return;
    };
    let Some(index) = rows.iter().position(|r| r.key == sel.library) else {
        return;
    };
    let row = &rows[index];
    egui::ScrollArea::vertical()
        .id_salt("tool_detail")
        .max_height(BODY - FOOT)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            match (&sel.tool, w.editor.as_mut()) {
                (Some(_), Some(_)) => {
                    let title = row
                        .tools
                        .iter()
                        .find(|t| Some(&t.id) == sel.tool.as_ref())
                        .map(|t| t.title())
                        .unwrap_or_default();
                    ui.label(RichText::new(title).heading());
                    ui.label(RichText::new(&row.name).weak());
                }
                _ => {
                    ui.label(RichText::new(&row.name).heading());
                }
            }
            match &row.file {
                Some(f) => {
                    ui.label(RichText::new(where_stored(row, f)).weak());
                }
                None => {
                    ui.label(RichText::new(tr("tools-read-only")).color(c(brand::AMBER)));
                }
            }
            if let Some(to) = copy_buttons(ui, row, user) {
                asked.copy = Some((index, to));
            }
            if let Some(p) = &row.extends {
                ui.label(RichText::new(tr_args("tools-extends", &[("parent", p)])).weak());
            }
            if row.overridden {
                ui.label(RichText::new(tr("tools-overridden")).weak());
            }
            match (&sel.tool, w.editor.as_mut()) {
                (Some(_), Some(e)) => {
                    let errors = if e.read_only() {
                        Errors::new()
                    } else {
                        e.errors()
                    };
                    form(ui, e, &errors);
                }
                _ => {
                    if row.editable() && ui.button(tr("tools-add")).clicked() {
                        asked.add = Some(index);
                    }
                    if row.tools.is_empty() {
                        ui.label(RichText::new(tr("tools-no-tools")).weak());
                    } else {
                        ui.label(RichText::new(tr("tools-library-help")).weak());
                    }
                }
            }
        });
    ui.separator();
    if let Some(d) = w.delete.clone() {
        ui.horizontal_wrapped(|ui| {
            let tool = d.tool.clone().unwrap_or_default();
            ui.label(
                RichText::new(tr_args("tools-delete-ask", &[("tool", &data(&tool))]))
                    .color(c(brand::AMBER)),
            );
            if ui.button(tr("tools-delete-yes")).clicked() {
                asked.delete = Some(d.clone());
            }
            if ui.button(tr("tools-delete-no")).clicked() {
                asked.cancel_delete = true;
            }
        });
        return;
    }
    ui.horizontal(|ui| {
        if let Some(e) = w.editor.as_mut() {
            if ui
                .add_enabled(e.can_undo(), egui::Button::new(tr("tools-undo")))
                .clicked()
            {
                e.undo();
            }
            if ui
                .add_enabled(e.can_redo(), egui::Button::new(tr("tools-redo")))
                .clicked()
            {
                e.redo();
            }
            let can_save = !e.read_only() && e.is_dirty();
            if ui
                .add_enabled(can_save, egui::Button::new(tr("tools-save")))
                .clicked()
            {
                asked.save = true;
            }
            if ui
                .add_enabled(!e.read_only(), egui::Button::new(tr("tools-delete")))
                .clicked()
            {
                asked.delete = None;
                w.delete = Some(sel.clone());
            }
        }
        if ui.button(tr("tools-close")).clicked() {
            asked.close = true;
        }
    });
}

/// Does what the frame asked for.
fn apply(jobs: &mut Jobs, state: &mut UiState, rows: &[LibraryRow], dir: &Path, asked: Asked) {
    if asked.cancel_delete {
        state.library_tools.delete = None;
    }
    if let Some((library, tool)) = &asked.pick {
        state.library_tools.select(library, tool.as_deref());
    }
    if let Some(d) = &asked.ask_delete {
        state.library_tools.delete = Some(d.clone());
    }
    if asked.save {
        let w = &mut state.library_tools;
        if let Some(e) = w.editor.as_mut() {
            w.note = Some(match e.save() {
                Ok(f) => {
                    // The library reads the file again: the toolpaths' Tool
                    // lists and the checks use it at once.
                    jobs.edit(Edit::ReloadToolLibraries);
                    (false, tr_args("tools-saved", &[("file", &file_name(&f))]))
                }
                Err(crate::vm::library_tools::SaveError::Invalid(_)) => (
                    true,
                    crate::vm::library_tools::SaveError::Invalid(Errors::new()).text(),
                ),
                Err(err) => (true, err.text()),
            });
        }
    }
    if asked.reload {
        let w = &mut state.library_tools;
        if let Some(e) = w.editor.as_mut() {
            w.note = e.reload().err().map(|err| (true, err.text()));
            jobs.edit(Edit::ReloadToolLibraries);
        }
    }
    if let Some(i) = asked.add
        && let Some(row) = rows.get(i)
    {
        let w = &mut state.library_tools;
        match crate::vm::library_tools::add_tool(row) {
            Ok(id) => {
                jobs.edit(Edit::ReloadToolLibraries);
                w.note = Some((false, tr_args("tools-added", &[("tool", &data(&id))])));
                w.select_tool = Some(Selected {
                    library: row.key.clone(),
                    tool: Some(id),
                });
            }
            Err(why) => {
                w.note = Some((true, tr_args("tools-add-failed", &[("reason", &why)])));
            }
        }
    }
    if let Some(d) = &asked.delete
        && let Some(row) = rows.iter().find(|r| r.key == d.library)
        && let Some(tool) = &d.tool
    {
        let w = &mut state.library_tools;
        w.delete = None;
        match crate::vm::library_tools::delete_tool(row, tool) {
            Ok(()) => {
                jobs.edit(Edit::ReloadToolLibraries);
                w.editor = None;
                w.selected = Some(Selected {
                    library: row.key.clone(),
                    tool: None,
                });
                w.note = Some((false, tr_args("tools-deleted", &[("tool", &data(tool))])));
            }
            Err(why) => {
                w.note = Some((true, tr_args("tools-delete-failed", &[("reason", &why)])));
            }
        }
    }
    if let Some((i, to)) = asked.copy
        && let Some(from) = rows.get(i)
    {
        make(jobs, state, from, rows, to, dir);
    }
    if asked.close {
        state.library_tools.close();
    }
}

/// While the window is open, Ctrl+Z and Ctrl+Y step through its form.
/// Returns whether the window took the key.
pub fn undo_key(state: &mut UiState, redo: bool) -> bool {
    let w = &mut state.library_tools;
    if !w.open {
        return false;
    }
    if let Some(e) = w.editor.as_mut() {
        if redo {
            e.redo();
        } else {
            e.undo();
        }
    }
    true
}

/// The ribbon command **Tools**.
pub fn open(state: &mut UiState) {
    state.library_tools.show();
}
