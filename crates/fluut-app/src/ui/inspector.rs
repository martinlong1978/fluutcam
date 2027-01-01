// SPDX-License-Identifier: MIT OR Apache-2.0

//! The inspector (S 08 §8.5): the selected item's fields, from
//! [`InspectorVm`]. Changes apply at once as edits; there is no dialog.

use super::{UiState, artwork, help};
use crate::brand::{self, Palette, c};
use crate::change;
use crate::dialogs::Dialogs;
use crate::jobs::Edit;
use crate::jobs::Jobs;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::artwork::pick_text;
use crate::vm::height_pick::HeightRow;
use crate::vm::inspector::{
    BodyVm, DiagVm, FieldVm, InspectorVm, ToolChoiceVm, ToolpathVm, Widget, number_edit,
    points_edit, tool_edit, value_edit,
};
use crate::vm::pick::{PickMode, SetupPick, clear_edit, remove_edit};
use crate::vm::ribbon::{Command, MenuAction, MenuItemVm, RibbonVm, Target};
use crate::vm::setup::{GroupVm, INHERIT, RowVm, RowWidget, SetupVm, reset_edit};
use eframe::egui;
use fluut_model::{Group, PValue, Sel};

/// The text of a message, coloured by how bad it is.
fn diag_text(d: &DiagVm) -> egui::RichText {
    let (sev, col) = if d.error {
        ("severity-error", brand::RED)
    } else {
        ("severity-warning", brand::AMBER)
    };
    let text = format!("{}: {}", tr(sev), d.text);
    egui::RichText::new(text).color(c(col)).small()
}

pub(super) fn diag(ui: &mut egui::Ui, d: &DiagVm) {
    ui.add(egui::Label::new(diag_text(d)).wrap())
        .on_hover_text(&d.code);
}

pub fn show(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, dialogs: &mut Dialogs) {
    let snap = jobs.snapshot.as_deref();
    let post = snap.map_or("", |s| s.post_id());
    let vm = InspectorVm::new(snap, &state.selection, post);
    let p = *Palette::get(state.dark);
    match vm {
        InspectorVm::Empty(text) => {
            ui.label(text);
        }
        InspectorVm::Setup(s) => setup(ui, (jobs, state, dialogs), &s, &p),
        InspectorVm::Toolpath(t) => toolpath(ui, (jobs, state, dialogs), &t, &p),
        InspectorVm::Inlay(i) => super::inlay::inspector(ui, (jobs, state, dialogs), &i, &p),
        InspectorVm::Body(b) => body(ui, (jobs, state, dialogs), &b, &p),
        InspectorVm::Artwork(a) => artwork::inspector(ui, (jobs, state, dialogs), &a, &p),
        InspectorVm::Artworks(a) => artwork::several(ui, (jobs, state, dialogs), &a, &p),
        InspectorVm::Model(info) => model(ui, (jobs, state, dialogs), &info, &p),
        InspectorVm::ToolLibrary(row) => tool_library(ui, (jobs, state, dialogs), &row, &p),
    }
}

/// A body of the model (#61): Hide or Show, Isolate and Show all, whether
/// the viewport shows it, then what it is.
fn body(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    b: &BodyVm,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    title(ui, &b.title, (jobs, state, dialogs));
    let shown = if state.display.hidden.contains(&b.id) {
        "body-hidden"
    } else {
        "body-shown"
    };
    ui.label(egui::RichText::new(tr(shown)).color(c(p.weak_text)));
    ui.separator();
    egui::Grid::new(("body", &b.id))
        .num_columns(2)
        .spacing(GRID_SPACING)
        .show(ui, |ui| {
            for (k, v) in &b.info {
                ui.label(egui::RichText::new(k).color(c(p.weak_text)));
                ui.label(v);
                ui.end_row();
            }
        });
}

/// The model (#72): its commands and its files.
fn model(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    files: &[(String, String)],
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    title(ui, &tr("browser-model"), (jobs, state, dialogs));
    ui.separator();
    egui::Grid::new("model_files")
        .num_columns(2)
        .spacing(GRID_SPACING)
        .show(ui, |ui| {
            ui.label(egui::RichText::new(tr("body-file")).color(c(p.weak_text)));
            ui.label(egui::RichText::new(tr("model-bodies")).color(c(p.weak_text)));
            ui.end_row();
            for (file, bodies) in files {
                ui.label(file);
                ui.label(bodies);
                ui.end_row();
            }
        });
}

/// A tool library of the project (#72).
fn tool_library(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    row: &crate::vm::tool_libs::ToolLibRow,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    title(ui, &row.name, (jobs, state, dialogs));
    ui.label(egui::RichText::new(&row.reference).color(c(p.weak_text)));
    if let Some(why) = &row.problem {
        ui.label(egui::RichText::new(why).color(c(brand::AMBER)));
    }
}

/// The widths that line the Setup editor's rows up: the label column of
/// every group, the combo boxes and the Pick button (#16, #17).
#[derive(Copy, Clone, Debug)]
pub(super) struct Columns {
    pub(super) label: f32,
    combo: f32,
    pick: f32,
}

/// Grid spacing of the editor: between the columns, and between rows.
pub(super) const GRID_SPACING: [f32; 2] = [12.0, 4.0];
/// The widest a combo box gets; a narrow panel makes them narrower.
const COMBO_MAX: f32 = 180.0;
const COMBO_MIN: f32 = 100.0;
/// The widest the dropdown of the tools gets.
const TOOL_PICKER: f32 = 360.0;

fn text_width(ui: &egui::Ui, text: impl Into<egui::WidgetText>) -> f32 {
    text.into()
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
}

impl Columns {
    pub(super) fn of(ui: &egui::Ui, groups: &[GroupVm], info: &[(String, String)]) -> Columns {
        let width = ui.available_width();
        let label = groups
            .iter()
            .flat_map(|g| &g.rows)
            .filter(|r| r.widget != RowWidget::Check)
            .map(|r| r.label.as_str())
            .chain(info.iter().map(|(k, _)| k.as_str()))
            .map(|t| text_width(ui, t) + help::SIZE + ui.spacing().item_spacing.x)
            .fold(0.0, f32::max)
            .clamp(80.0, (width * 0.45).max(80.0));
        let pad = ui.spacing().button_padding.x * 2.0;
        let pick = text_width(ui, tr("pick-start")).max(text_width(ui, tr("pick-done"))) + pad;
        let value = width - label - GRID_SPACING[0];
        let combo = (value - pick - ui.spacing().item_spacing.x).clamp(COMBO_MIN, COMBO_MAX);
        Columns { label, combo, pick }
    }
}

/// A section heading of the inspector (#16): its text over a line across
/// the panel. Screen readers hear it as a heading.
pub(super) fn section(ui: &mut egui::Ui, text: &str, p: &Palette) -> egui::Response {
    let galley = egui::WidgetText::from(egui::RichText::new(text).strong().size(14.5)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        ui.available_width(),
        egui::TextStyle::Body,
    );
    let size = egui::vec2(ui.available_width(), galley.size().y + 4.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.galley(rect.left_top(), galley, c(p.text));
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0, c(p.line)),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    ui.ctx().accesskit_node_builder(resp.id, |n| {
        n.set_role(egui::accesskit::Role::Heading);
        n.clear_value();
        n.set_label(text);
    });
    resp
}

/// The line with the name of the selected object, with **⋯** at its right
/// end: the menu of its commands (#227). A long name is cut short.
pub(super) fn title(
    ui: &mut egui::Ui,
    name: &str,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            more_commands(ui, run_with);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(name).heading()).truncate());
            });
        });
    });
}

/// The size of the **⋯** button, and of one of its dots.
const MORE: egui::Vec2 = egui::vec2(24.0, 20.0);
const DOT: f32 = 1.75;

/// A **⋯** button named `name`: three dots, which the font does not have as
/// a letter.
fn dots(ui: &mut egui::Ui, id: egui::Id, name: String) -> egui::Response {
    let (_, rect) = ui.allocate_space(MORE);
    let r = ui.interact(rect, id, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    let visuals = ui.style().interact(&r);
    if r.hovered() || r.has_focus() {
        ui.painter().rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    for i in [-1.0, 0.0, 1.0] {
        let at = rect.center() + egui::vec2(i * 3.0 * DOT, 0.0);
        ui.painter().circle_filled(at, DOT, visuals.fg_stroke.color);
    }
    r.on_hover_text(name)
}

/// The line under a height: **Pick**, what the row comes to and its **⋯**.
fn height_line(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    tp: &str,
    row: HeightRow,
    z: Option<&str>,
) {
    let (jobs, state, dialogs) = run_with;
    let selection = Selection::Toolpath(tp.to_owned());
    let vm = super::ribbon::vm_for(jobs, state, &selection);
    let mut chosen = None;
    ui.horizontal(|ui| {
        // A Sheet has no model to pick on.
        let pick = Command::PickHeightOf(row);
        if vm.offered(pick) {
            let item = vm.item(pick);
            let on = (state.pick.as_ref())
                .is_some_and(|p| p.toolpath == tp && p.height_row() == Some(row));
            let button = egui::Button::new(tr("pick-start")).selected(on);
            if ui
                .add_enabled(item.enabled, button)
                .on_hover_text(&item.tooltip)
                .on_disabled_hover_text(&item.tooltip)
                .clicked()
            {
                chosen = Some(MenuAction::Run(pick));
            }
        }
        if let Some(z) = z {
            ui.label(z);
        }
        if vm.offered(pick) {
            let id = egui::Id::new(("height_more", tp, row.field()));
            let name = tr_args(
                "inspector-height-more",
                &[(
                    "height",
                    &row.name(vm.heights.as_ref().and_then(|h| h.kind)),
                )],
            );
            let r = dots(ui, id, name);
            egui::Popup::menu(&r).show(|ui| {
                let commands = [
                    pick,
                    Command::UseHeightNumber(row),
                    Command::ShowHeight(row),
                    Command::ResetHeight(row),
                ];
                let items: Vec<MenuItemVm> = commands.map(|c| menu_entry(&vm, c)).into();
                if let Some(a) = super::ribbon::menu_items(ui, &items) {
                    chosen = Some(a);
                }
            });
        }
    });
    if let Some(a) = chosen {
        super::ribbon::run_action(&a, &vm, jobs, state, dialogs);
    }
}

/// `c` as an entry of a menu.
fn menu_entry(vm: &RibbonVm, c: Command) -> MenuItemVm {
    let item = vm.item(c);
    MenuItemVm {
        label: item.label,
        tooltip: item.tooltip,
        enabled: item.enabled,
        checked: item.checked,
        badge: None,
        action: MenuAction::Run(c),
    }
}

/// **⋯**: the context menu that the object has in the Browser (#27, #227),
/// from the same list and run by the same code.
fn more_commands(ui: &mut egui::Ui, run_with: (&mut Jobs, &mut UiState, &mut Dialogs)) {
    let (jobs, state, dialogs) = run_with;
    // A fixed id, so the menu stays open whatever is drawn before it.
    let id = egui::Id::new("inspector_more");
    let r = dots(ui, id, tr("inspector-more"));
    // Opened with a key, the menu takes the keyboard.
    let take = id.with("take_focus");
    if r.clicked() {
        let key = !r.clicked_by(egui::PointerButton::Primary);
        ui.data_mut(|d| d.insert_temp(take, key));
    }
    egui::Popup::menu(&r).show(|ui| {
        let selection = state.selection.clone();
        let vm = super::ribbon::vm_for(jobs, state, &selection);
        let mut focus = ui.data(|d| d.get_temp(take)).unwrap_or(false);
        let target = Target::of(&selection);
        let run_with = (jobs, state, dialogs);
        super::ribbon::context_menu(ui, &vm, target, false, &mut focus, run_with);
        ui.data_mut(|d| d.insert_temp(take, focus));
    });
}

/// The commands that answer a message, in sight beside it while there is
/// something to do: Confirm picks, and the one that picks the lower faces
/// beside a floor. They are in the menu of the object too.
fn answers(ui: &mut egui::Ui, run_with: (&mut Jobs, &mut UiState, &mut Dialogs)) {
    let (jobs, state, dialogs) = run_with;
    let selection = state.selection.clone();
    let vm = super::ribbon::vm_for(jobs, state, &selection);
    let mut all = Vec::new();
    all.extend((!vm.unproven.is_empty()).then_some(Command::ConfirmPicks));
    all.extend((!vm.lower.is_empty()).then_some(Command::PickLower));
    // A chain of edges at several heights says nothing about the depth
    // (#240): the height it asks for can be picked.
    if let (Selection::Toolpath(id), Some(s)) = (&selection, &jobs.snapshot) {
        for d in s.diagnostics(id) {
            let row = d.field.as_deref().and_then(HeightRow::of_field);
            if d.code == "cam.geometry.chain_heights"
                && let Some(c) = row.map(Command::PickHeightOf)
                && !all.contains(&c)
            {
                all.push(c);
            }
        }
    }
    if !all.is_empty() {
        super::ribbon::command_row(ui, &vm, &all, (jobs, state, dialogs));
    }
}

/// Add tool under the picker of the one tool of toolpath `id`; a list of
/// tools has its own.
fn add_tool(ui: &mut egui::Ui, run_with: (&mut Jobs, &mut UiState, &mut Dialogs), id: &str) {
    let (jobs, state, dialogs) = run_with;
    let selection = Selection::Toolpath(id.to_owned());
    let vm = super::ribbon::vm_for(jobs, state, &selection);
    super::ribbon::command_row(ui, &vm, &[Command::AddTool], (jobs, state, dialogs));
}

/// The Setup editor: one section per group, each a grid whose columns line
/// up with the others'. The group Stock or Work zero pointed at is
/// outlined and scrolled to.
fn setup(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    s: &SetupVm,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    title(ui, &s.title, (jobs, state, dialogs));
    for d in &s.diagnostics {
        diag(ui, d);
    }
    answers(ui, (jobs, state, dialogs));
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        let cols = Columns::of(ui, &s.groups, &s.info);
        for (i, g) in s.groups.iter().enumerate() {
            if i > 0 {
                ui.add_space(10.0);
            }
            let head = section(ui, &g.label, p);
            if state.inspector_focus == Some(g.id) {
                let rect = head.rect.expand2(egui::vec2(2.0, 2.0));
                ui.painter().rect_stroke(
                    rect,
                    egui::CornerRadius::same(3),
                    egui::Stroke::new(1.5, c(brand::CUTTER_ORANGE)),
                    egui::StrokeKind::Outside,
                );
                head.scroll_to_me(Some(egui::Align::TOP));
            }
            ui.add_space(4.0);
            egui::Grid::new(("setup", &s.id, g.id))
                .num_columns(2)
                .spacing(GRID_SPACING)
                .min_col_width(cols.label)
                .show(ui, |ui| {
                    for r in &g.rows {
                        setup_row(ui, jobs, state, &s.id, r, p, cols);
                    }
                });
        }
        ui.add_space(10.0);
        egui::Grid::new(("info", &s.id))
            .num_columns(2)
            .spacing(GRID_SPACING)
            .min_col_width(cols.label)
            .show(ui, |ui| {
                for (k, v) in &s.info {
                    ui.label(egui::RichText::new(k).color(c(p.weak_text)));
                    ui.label(v);
                    ui.end_row();
                }
            });
    });
}

fn setup_row(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    id: &str,
    r: &RowVm,
    p: &Palette,
    cols: Columns,
) {
    let path = format!("setup/{id}/{}", r.key);
    match row(ui, state, (&path, Some(id)), r, p, cols) {
        Some(Reply::Reset(field)) => {
            state.entries.remove(&path);
            jobs.edit(Edit::Model(reset_edit(id, field)));
        }
        Some(Reply::Text(text)) => {
            if let Some(snap) = jobs.snapshot.clone() {
                let e = change::setup_entry(&snap, id, &r.key, &text);
                commit(ui, jobs, state, &path, e.map(Some));
            }
        }
        None => {}
    }
}

/// What the user did in a row.
pub(super) enum Reply {
    /// A new value.
    Text(String),
    /// Back to what the parent of the Setup has in this field.
    Reset(&'static str),
}

/// Sends the edit of a row, or keeps why there is none, for under the row.
pub(super) fn commit(
    ui: &egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    path: &str,
    e: Result<Option<Edit>, String>,
) {
    match e {
        Ok(e) => {
            state.entry_error = None;
            if let Some(e) = e {
                jobs.edit(e);
            }
        }
        Err(msg) => {
            state.entry_error = Some((path.to_owned(), msg));
            ui.ctx().request_repaint();
        }
    }
}

/// A row of a grid of the inspector: its name and its control. `path` names
/// it among all rows; a row of a Setup can have a Pick button.
pub(super) fn row(
    ui: &mut egui::Ui,
    state: &mut UiState,
    (path, setup): (&str, Option<&str>),
    r: &RowVm,
    p: &Palette,
    cols: Columns,
) -> Option<Reply> {
    // A check box carries its own label.
    let check = matches!(r.widget, RowWidget::Check);
    // The name and its (i); a check box has both beside the box.
    let label = ui
        .horizontal(|ui| {
            // A long name wraps, so the controls keep their room.
            let room = cols.label - help::SIZE - ui.spacing().item_spacing.x;
            ui.set_max_width(cols.label);
            let text = if check { "" } else { r.label.as_str() };
            let label = ui
                .scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(text).wrap())
                })
                .inner;
            if let Some(text) = r.help.as_deref().filter(|_| !check) {
                help::mark(ui, path, text);
            }
            label
        })
        .inner;
    let mut reply = None;
    ui.vertical(|ui| {
        let mut commit = None;
        ui.horizontal(|ui| {
            match &r.widget {
                RowWidget::ReadOnly => {
                    ui.label(&r.value);
                }
                RowWidget::Text => commit = entry(ui, state, path, &r.value, None, label.id, ""),
                RowWidget::Number { unit } => {
                    let help = tr("inspector-entry-help");
                    let muted = r.origin.inherited.then_some(c(p.weak_text));
                    commit = entry_with(ui, state, (path, &r.value), *unit, label.id, &help, muted);
                }
                RowWidget::Action => {
                    if ui.button(&r.value).clicked() {
                        commit = Some("true".to_owned());
                    }
                }
                RowWidget::Check => {
                    let mut on = r.value == "true";
                    if ui.checkbox(&mut on, &r.label).changed() {
                        commit = Some(on.to_string());
                    }
                    if let Some(text) = &r.help {
                        help::mark(ui, path, text);
                    }
                }
                RowWidget::Places(options) => {
                    commit = places(ui, path, options, &r.value, p);
                }
                RowWidget::Buttons(options) => {
                    ui.vertical(|ui| {
                        // The empty circle of the other choice shows too.
                        let ring = egui::Stroke::new(1.0, c(p.weak_text));
                        ui.visuals_mut().widgets.inactive.bg_stroke = ring;
                        for (v, l) in options {
                            let on = *v == r.value;
                            if ui.radio(on, l).clicked() && !on {
                                commit = Some(v.clone());
                            }
                        }
                    });
                }
                RowWidget::Choice(options) => {
                    let shown = options
                        .iter()
                        .find(|(v, _)| *v == r.value)
                        .map_or(r.value.as_str(), |(_, l)| l.as_str());
                    // The inheritance is muted, in the box and in the list.
                    let text = |v: &str, l: &str| {
                        let t = egui::RichText::new(l);
                        if v == INHERIT {
                            t.color(c(p.weak_text))
                        } else {
                            t
                        }
                    };
                    // Every combo box has the same width; a long value is
                    // cut short, and its tooltip has all of it.
                    let size = egui::vec2(cols.combo, ui.spacing().interact_size.y);
                    let layout = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(size, layout, |ui| {
                        egui::ComboBox::from_id_salt(path)
                            .selected_text(text(&r.value, shown))
                            .width(cols.combo)
                            .truncate()
                            .show_ui(ui, |ui| {
                                for (v, l) in options {
                                    if ui.selectable_label(*v == r.value, text(v, l)).clicked()
                                        && *v != r.value
                                    {
                                        commit = Some(v.clone());
                                    }
                                }
                            })
                            .response
                            .labelled_by(label.id)
                            .on_hover_text(shown);
                    });
                }
            }
            // Pick on the same line, right of the control (#17).
            if let Some((role, id)) = r.pick.zip(setup) {
                setup_pick_button(ui, state, id, role, cols.pick);
            }
        });
        // Where a value that is not a list's comes from (#29).
        let listed = matches!(r.widget, RowWidget::Choice(_));
        let marked = r.origin.inherited || r.origin.reset.is_some();
        if let Some(from) = r.origin.from.as_deref().filter(|_| !listed && marked) {
            ui.horizontal(|ui| {
                if r.origin.inherited {
                    let t = tr_args("setup-from-marker", &[("setup", from)]);
                    ui.label(egui::RichText::new(t).small().color(c(p.weak_text)));
                }
                if let Some(field) = r.origin.reset {
                    let t = tr_args("setup-use-inherited", &[("setup", from)]);
                    let b = egui::Button::new(egui::RichText::new(t).small()).frame(false);
                    if ui.add(b).clicked() {
                        reply = Some(Reply::Reset(field));
                    }
                }
            });
        }
        if let Some(text) = commit {
            reply = Some(Reply::Text(text));
        }
        entry_message(ui, state, path);
    });
    ui.end_row();
    reply
}

/// The size of the picture of a sheet, and of the target of a place on it.
const SHEET_PICTURE: egui::Vec2 = egui::vec2(120.0, 80.0);
const PLACE: egui::Vec2 = egui::vec2(28.0, 22.0);

/// A sheet seen from above with nine places on it, the front at the bottom,
/// and the name of the chosen one under it. Each place is a radio button:
/// it has its name for a screen reader and takes the keyboard.
fn places(
    ui: &mut egui::Ui,
    path: &str,
    options: &[(String, String)],
    value: &str,
    p: &Palette,
) -> Option<String> {
    let mut chosen = None;
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(SHEET_PICTURE, egui::Sense::hover());
        let sheet = rect.shrink2(PLACE / 2.0);
        let line = egui::Stroke::new(1.5, c(p.weak_text));
        ui.painter()
            .rect_stroke(sheet, 0.0, line, egui::StrokeKind::Middle);
        for (i, (v, name)) in options.iter().enumerate() {
            let part = |n: usize| n as f32 / 2.0;
            let at = sheet.lerp_inside(egui::vec2(part(i % 3), part(i / 3)));
            let target = egui::Rect::from_center_size(at, PLACE);
            let id = ui.id().with((path, i));
            let on = v == value;
            let r = ui.interact(target, id, egui::Sense::click());
            let kind = egui::WidgetType::RadioButton;
            r.widget_info(|| egui::WidgetInfo::selected(kind, true, on, name));
            let colour = if on {
                c(brand::CUTTER_ORANGE)
            } else {
                c(p.base)
            };
            let ring = if r.hovered() || r.has_focus() {
                egui::Stroke::new(2.0, c(brand::CUTTER_ORANGE))
            } else {
                line
            };
            let size = if on { 6.0 } else { 4.0 };
            ui.painter().circle(at, size, colour, ring);
            if r.on_hover_text(name).clicked() && !on {
                chosen = Some(v.clone());
            }
        }
        if let Some((_, name)) = options.iter().find(|(v, _)| v == value) {
            ui.label(name);
        }
    });
    chosen
}

/// Pick or Done beside a Setup row: starts or ends the pick on the model.
fn setup_pick_button(
    ui: &mut egui::Ui,
    state: &mut UiState,
    setup: &str,
    role: SetupPick,
    width: f32,
) {
    let picking = state
        .pick
        .as_ref()
        .is_some_and(|p| p.setup.as_ref() == Some(&(setup.to_owned(), role)));
    let name = tr(role.label_id());
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    if picking {
        if ui
            .add_sized(size, egui::Button::new(tr("pick-done")))
            .clicked()
        {
            state.pick = None;
        }
    } else if ui
        .add_sized(size, egui::Button::new(tr("pick-start")))
        .on_hover_text(tr_args("pick-start-for", &[("field", &name)]))
        .clicked()
    {
        state.pick = Some(PickMode::for_setup(setup, role));
    }
}

pub(super) fn entry_message(ui: &mut egui::Ui, state: &UiState, path: &str) {
    if let Some((at, msg)) = &state.entry_error
        && at == path
    {
        ui.label(egui::RichText::new(msg).small().color(c(brand::RED)));
    }
}

/// A text entry that shows `value`, or the text being typed, and returns
/// the text once, on Enter or when focus leaves, if it changed.
pub(super) fn entry(
    ui: &mut egui::Ui,
    state: &mut UiState,
    key: &str,
    value: &str,
    unit: Option<&str>,
    label: egui::Id,
    help: &str,
) -> Option<String> {
    entry_with(ui, state, (key, value), unit, label, help, None)
}

/// [`entry`], with the value shown in `muted` while it is not being typed:
/// an inherited value (#29).
fn entry_with(
    ui: &mut egui::Ui,
    state: &mut UiState,
    (key, value): (&str, &str),
    unit: Option<&str>,
    label: egui::Id,
    help: &str,
    muted: Option<egui::Color32>,
) -> Option<String> {
    let mut text = state
        .entries
        .get(key)
        .cloned()
        .unwrap_or_else(|| value.to_owned());
    let mut edit = egui::TextEdit::singleline(&mut text).desired_width(110.0);
    if let Some(colour) = muted.filter(|_| !state.entries.contains_key(key)) {
        edit = edit.text_color(colour);
    }
    let mut r = ui.add(edit).labelled_by(label);
    if !help.is_empty() {
        r = r.on_hover_text(help);
    }
    if r.changed() {
        state.entries.insert(key.to_owned(), text.clone());
    }
    if let Some(u) = unit {
        ui.label(u);
    }
    if r.lost_focus() && state.entries.remove(key).is_some() && text.trim() != value {
        return Some(text);
    }
    None
}

fn toolpath(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    t: &ToolpathVm,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    title(ui, &t.title, (jobs, state, dialogs));
    ui.label(egui::RichText::new(&t.subtitle).color(c(p.weak_text)));
    if !state.display.draws_row(&t.id) {
        ui.label(egui::RichText::new(tr("toolpath-hidden")).color(c(p.weak_text)));
    }
    super::linked::broken_banner(ui, (jobs, state, dialogs), &t.id);
    for d in &t.general {
        if d.places.is_empty() {
            diag(ui, d);
        } else {
            super::places::link(ui, state, &t.id, diag_text(d), &d.places).on_hover_text(&d.code);
        }
    }
    answers(ui, (jobs, state, dialogs));
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for (i, tab) in t.tabs.iter().enumerate() {
            let label = if tab.errors > 0 {
                format!("{} ({})", tab.label, tab.errors)
            } else {
                tab.label.clone()
            };
            if ui
                .selectable_label(state.inspector_tab == i, label)
                .clicked()
            {
                state.inspector_tab = i;
            }
        }
    });
    ui.separator();
    let Some(tab) = t.tabs.get(state.inspector_tab) else {
        return;
    };
    let tools = tab.group == Group::ToolParams;
    if tools && t.tools.as_ref().is_none_or(|l| l.beside) {
        let name = tr(if t.tools.is_some() {
            "inspector-v-tool"
        } else {
            "inspector-tool"
        });
        tool_row(ui, jobs, &t.id, &t.tool, &name);
        if t.tools.is_none() {
            add_tool(ui, (jobs, state, dialogs), &t.id);
        }
        ui.separator();
    }
    egui::ScrollArea::vertical().show(ui, |ui| {
        if let Some(list) = t.tools.as_ref().filter(|_| tools) {
            super::tools::show(ui, (jobs, state, dialogs), &t.id, list, p);
            ui.separator();
        }
        egui::Grid::new(("fields", &t.id, tab.group.key()))
            .num_columns(2)
            .spacing([12.0, 4.0])
            .min_col_width(110.0)
            .show(ui, |ui| {
                for f in tab.fields.iter().filter(|f| f.visible) {
                    field(ui, (jobs, state, dialogs), &t.id, f, p);
                }
            });
    });
}

/// The tool dropdown, with why the tool does not suit under it.
fn tool_row(ui: &mut egui::Ui, jobs: &mut Jobs, tp: &str, v: &ToolChoiceVm, name: &str) {
    let chosen = ui
        .horizontal(|ui| {
            let label = ui.label(name);
            help::mark(ui, ("tool", tp), &v.help);
            tool_picker(ui, ("tool", tp), v, label.id)
        })
        .inner;
    if let Some(r) = chosen {
        jobs.edit(Edit::Model(tool_edit(tp, &r)));
    }
    for d in &v.diagnostics {
        diag(ui, d);
    }
}

/// The dropdown of the tools, and the reference of the one chosen in it.
pub(super) fn tool_picker(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    v: &ToolChoiceVm,
    label: egui::Id,
) -> Option<String> {
    let shown = v
        .options
        .iter()
        .find(|(r, _)| *r == v.value)
        .map_or(v.value.as_str(), |(_, l)| l.as_str());
    let mut chosen = None;
    // A long name is cut short, and its tooltip has all of it.
    egui::ComboBox::from_id_salt(salt)
        .selected_text(shown)
        .width(ui.available_width().min(TOOL_PICKER))
        .truncate()
        .show_ui(ui, |ui| {
            for (r, l) in &v.options {
                if ui.selectable_label(*r == v.value, l).clicked() && *r != v.value {
                    chosen = Some(r.clone());
                }
            }
        })
        .response
        .labelled_by(label)
        .on_hover_text(shown);
    chosen
}

fn field(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    tp: &str,
    f: &FieldVm,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    let label = ui
        .horizontal(|ui| {
            let label = ui.label(&f.label);
            if let Some(text) = &f.help {
                help::mark(ui, (tp, &f.path), text);
            }
            label
        })
        .inner;
    ui.vertical(|ui| {
        ui.horizontal(|ui| match &f.widget {
            Widget::Number { .. } => number(ui, jobs, state, tp, f, label.id),
            Widget::Enum { options } => {
                let mut chosen = None;
                if options.len() <= 4 {
                    for (v, l) in options {
                        if ui.selectable_label(f.value == *v, l).clicked() && f.value != *v {
                            chosen = Some(v.clone());
                        }
                    }
                } else {
                    egui::ComboBox::from_id_salt(("enum", tp, &f.path))
                        .selected_text(&f.value)
                        .show_ui(ui, |ui| {
                            for (v, l) in options {
                                if ui.selectable_label(f.value == *v, l).clicked() {
                                    chosen = Some(v.clone());
                                }
                            }
                        });
                }
                if let Some(v) = chosen {
                    jobs.edit(value_edit(tp, &f.path, Some(PValue::Enum(v))));
                }
            }
            Widget::Bool => {
                let mut on = f.value == tr("inspector-yes");
                if ui.checkbox(&mut on, "").labelled_by(label.id).changed() {
                    jobs.edit(value_edit(tp, &f.path, Some(PValue::Bool(on))));
                }
            }
            Widget::Height {
                z: _,
                refs,
                reference,
                tied,
                offset,
                unit,
            } => height(
                ui,
                jobs,
                state,
                tp,
                f,
                label.id,
                (refs, reference, tied.as_deref(), offset, *unit),
            ),
            Widget::Selection { items } => selection(ui, jobs, state, tp, f, items),
            Widget::Text => {
                let key = format!("{tp}/{}", f.path);
                if let Some(t) = entry(ui, state, &key, &f.value, None, label.id, "") {
                    let v = (!t.is_empty()).then_some(PValue::Enum(t));
                    jobs.edit(value_edit(tp, &f.path, v));
                }
            }
            Widget::Points { unit } => {
                let key = format!("{tp}/{}", f.path);
                let help = tr("inspector-points-help");
                let shown = entry(ui, state, &key, &f.value, *unit, label.id, &help);
                if let (Some(t), Some(snap)) = (shown, jobs.snapshot.clone()) {
                    finish(jobs, state, &f.path, points_edit(&snap, tp, &f.path, &t));
                }
            }
            // The Tool tab has them, in the place of the one tool.
            Widget::Tools => {}
            Widget::ReadOnly => {
                ui.label(&f.value).on_hover_text(tr("inspector-read-only"));
            }
        });
        if let (Widget::Height { z, .. }, Some(row)) = (&f.widget, HeightRow::of_field(&f.path)) {
            height_line(ui, (jobs, state, dialogs), tp, row, z.as_deref());
        }
        let picked = matches!(f.widget, Widget::Selection { .. });
        if f.set && !picked && f.widget != Widget::ReadOnly {
            let reset =
                egui::Button::new(egui::RichText::new(tr("inspector-reset")).small()).frame(false);
            if ui.add(reset).clicked() {
                state.entries.remove(&format!("{tp}/{}", f.path));
                jobs.edit(value_edit(tp, &f.path, None));
            }
        } else if !f.set {
            ui.label(
                egui::RichText::new(&f.default_text)
                    .small()
                    .color(c(p.weak_text)),
            );
        }
        if let Some(note) = &f.note {
            let text = egui::RichText::new(note).small().color(c(p.weak_text));
            ui.add(egui::Label::new(text).wrap());
        }
        entry_message(ui, state, &f.path);
        for d in &f.diagnostics {
            diag(ui, d);
        }
    });
    ui.end_row();
}

fn unit_of(w: &Widget) -> Option<&'static str> {
    match w {
        Widget::Number { unit } => *unit,
        _ => None,
    }
}

/// A number field: shows the value, or the text being typed; commits on
/// Enter or when focus leaves.
fn number(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    tp: &str,
    f: &FieldVm,
    label: egui::Id,
) {
    let key = format!("{tp}/{}", f.path);
    let help = tr("inspector-entry-help");
    let Some(text) = entry(ui, state, &key, &f.value, unit_of(&f.widget), label, &help) else {
        return;
    };
    let Some(snap) = jobs.snapshot.clone() else {
        return;
    };
    finish(jobs, state, &f.path, number_edit(&snap, tp, &f.path, &text));
}

/// Sends the edit of an entry, or shows why there is none.
fn finish(jobs: &mut Jobs, state: &mut UiState, path: &str, r: Result<Edit, String>) {
    match r {
        Ok(e) => {
            state.entry_error = None;
            jobs.edit(e);
        }
        Err(msg) => state.entry_error = Some((path.to_owned(), msg)),
    }
}

/// How many picked items a field lists; the count says the rest.
const MAX_ITEMS: usize = 12;

/// A selection: its count, Pick or Done, Clear, and its items with Remove.
/// While this field is being picked, the closed loop on offer.
fn selection(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    tp: &str,
    f: &FieldVm,
    items: &[Sel],
) {
    let Some(snap) = jobs.snapshot.clone() else {
        return;
    };
    let picking = state
        .pick
        .as_ref()
        .is_some_and(|p| p.toolpath == tp && p.path == f.path);
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let count = items.len().to_string();
            ui.label(tr_args("inspector-items", &[("count", &count)]));
            if picking {
                if ui.button(tr("pick-done")).clicked() {
                    state.pick = None;
                }
            } else if ui.button(tr("pick-start")).clicked()
                && let Some((_, t)) = snap.project.toolpath(tp)
            {
                state.pick = Some(PickMode::new(t.kind(), tp, &f.path));
            }
            if !items.is_empty() && ui.button(tr("pick-clear")).clicked() {
                jobs.edit(clear_edit(tp, &f.path));
            }
        });
        for s in items.iter().take(MAX_ITEMS) {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(pick_text(&snap.project, s)).small());
                let b = egui::Button::new(egui::RichText::new(tr("pick-remove")).small());
                if ui.add(b.frame(false)).clicked() {
                    jobs.edit(remove_edit(tp, &f.path, s));
                }
            });
        }
        if let Some(mode) = state.pick.as_mut().filter(|_| picking)
            && !mode.offer.is_empty()
        {
            let n = (mode.offer.len() + 1).to_string();
            if ui
                .button(tr_args("pick-add-loop", &[("count", &n)]))
                .clicked()
                && let Some(e) = mode.accept_offer()
            {
                jobs.edit(e);
            }
        }
    });
}

/// `refs`, reference, offset and unit of a height.
type HeightView<'a> = (
    &'a [(String, String)],
    &'a str,
    Option<&'a str>,
    &'a str,
    Option<&'static str>,
);

/// A height: its reference, and its offset beside it.
fn height(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    tp: &str,
    f: &FieldVm,
    label: egui::Id,
    (refs, reference, tied, offset, unit): HeightView<'_>,
) {
    let Some(snap) = jobs.snapshot.clone() else {
        return;
    };
    let named = refs.iter().find(|(v, _)| v == reference);
    let shown = tied.unwrap_or_else(|| named.map_or(reference, |(_, l)| l.as_str()));
    let mut chosen = None;
    egui::ComboBox::from_id_salt(("height", tp, &f.path))
        .selected_text(shown)
        .width(130.0)
        .show_ui(ui, |ui| {
            // What it is tied to now is in the list, so that the list shows
            // it chosen.
            if let Some(t) = tied {
                let _ = ui.selectable_label(true, t);
            }
            for (v, l) in refs {
                if ui.selectable_label(v == reference, l).clicked() && v != reference {
                    chosen = Some(v.clone());
                }
            }
        })
        .response
        .labelled_by(label);
    if let Some(r) = chosen {
        let e = change::height(&snap, tp, &f.path, Some(&r), None);
        finish(jobs, state, &f.path, e);
    }
    let key = format!("{tp}/{}/offset", f.path);
    let help = tr("inspector-height-offset");
    let off = ui.label("+");
    if let Some(t) = entry(ui, state, &key, offset, unit, off.id, &help) {
        let e = change::height(&snap, tp, &f.path, None, Some(&t));
        finish(jobs, state, &f.path, e);
    }
}
