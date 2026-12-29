// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Machines window (spec 02 §2.3): the list of machines on the left,
//! the form of the selected one on the right. Opened from the Library tab
//! (**Machines**) and from a Setup's context menu (**Edit machine…**). What
//! it shows and does is in [`crate::vm::machines`]; this file paints it.
//!
//! There is no path field: a new machine goes into the project's
//! `machines/` folder under a name made from its id.

use super::{UiState, built_in, help};
use crate::brand::{self, c};
use crate::jobs::{Edit, Jobs};
use crate::posts::{PostChoice, badge, untested_note, untested_short};
use crate::text::{data, tr, tr_args};
use crate::vm::built_in::{BuiltInCommand, BuiltIns};
use crate::vm::machines::options::{OptionEntry, OptionRow};
use crate::vm::machines::{
    AxisField, Destination, Errors, Field, MachineEditor, MachineForm, MachineRow, SaveError,
    destinations, make_in, rows, style_label_id, unit_label, z_probe_label_id,
};
use eframe::egui::{self, RichText};
use fluut_model::FieldKind;
use fluut_model::library::LayerKind;
use fluut_model::machine::{ChangerKind, Direction, ToolChangeStyle, ZProbe};
use fluut_post::OptionType;
use std::path::Path;

/// Width of a number entry.
const NUMBER: f32 = 80.0;
/// Width of a text entry.
const TEXT: f32 = 240.0;
/// Width of the text entry or list of a post option.
const OPTION: f32 = 180.0;
/// Height of the list and the form; the window does not grow past it.
const BODY: f32 = 540.0;
/// Room below each for its buttons.
const FOOT: f32 = 40.0;

/// The label of a row, with its help; returns the label's id for the
/// widgets it names.
fn label(ui: &mut egui::Ui, f: Field) -> egui::Id {
    ui.horizontal(|ui| {
        let id = ui.label(tr(f.label_id())).on_hover_text(tr(f.help_id())).id;
        help::mark(ui, f, &tr(f.help_id()));
        id
    })
    .inner
}

fn error(ui: &mut egui::Ui, errors: &Errors, fields: &[Field]) {
    let mut text: Vec<&str> = Vec::new();
    for t in fields.iter().filter_map(|f| errors.get(f)) {
        if !text.contains(&t.as_str()) {
            text.push(t);
        }
    }
    if text.is_empty() {
        ui.label("");
    } else {
        ui.label(RichText::new(text.join(" ")).color(c(brand::RED)));
    }
}

/// A text entry for `f`; `hint` is the inherited value.
fn entry(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    f: Field,
    width: f32,
    hint: Option<&str>,
    named: egui::Id,
    errors: &Errors,
) {
    let mut text = e.form.text(f).unwrap_or_default().to_owned();
    let enabled = !e.read_only() && !(f == Field::Id && e.id_locked);
    let mut edit = egui::TextEdit::singleline(&mut text).desired_width(width);
    if let Some(h) = hint.filter(|h| !h.is_empty()) {
        edit = edit.hint_text(h);
    }
    if errors.contains_key(&f) {
        edit = edit.text_color(c(brand::RED));
    }
    let r = ui
        .add_enabled(enabled, edit)
        .labelled_by(named)
        .on_hover_text(tr(f.help_id()));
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
}

/// A min/max row: two entries, the unit and the errors.
#[allow(clippy::too_many_arguments)]
fn pair(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    parent: Option<&MachineForm>,
    head: Field,
    fields: [Field; 2],
    unit: &str,
    errors: &Errors,
) {
    let named = label(ui, head);
    ui.horizontal(|ui| {
        for (i, f) in fields.into_iter().enumerate() {
            if i == 1 {
                ui.label("–");
            }
            let hint = parent
                .and_then(|p| p.text(f))
                .map(str::to_owned)
                .or_else(|| {
                    Some(tr(if i == 0 {
                        "machines-min"
                    } else {
                        "machines-max"
                    }))
                });
            entry(ui, e, f, NUMBER, hint.as_deref(), named, errors);
        }
        ui.label(unit);
    });
    error(ui, errors, &fields);
    ui.end_row();
}

/// A single entry row.
#[allow(clippy::too_many_arguments)]
fn single(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    parent: Option<&MachineForm>,
    f: Field,
    width: f32,
    unit: &str,
    errors: &Errors,
) {
    let named = label(ui, f);
    ui.horizontal(|ui| {
        let hint = parent.and_then(|p| p.text(f)).map(str::to_owned);
        entry(ui, e, f, width, hint.as_deref(), named, errors);
        if !unit.is_empty() {
            ui.label(unit);
        }
    });
    error(ui, errors, &[f]);
    ui.end_row();
}

/// A dropdown row; `pick` returns the new value when one is chosen.
fn choice<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    f: Field,
    current: T,
    options: &[(T, String)],
    set: impl FnOnce(&mut MachineForm, T),
) {
    let named = label(ui, f);
    let shown = options
        .iter()
        .find(|(v, _)| *v == current)
        .map_or_else(String::new, |(_, l)| l.clone());
    let mut picked = None;
    ui.add_enabled_ui(!e.read_only(), |ui| {
        egui::ComboBox::from_id_salt(("machine", f))
            .selected_text(shown)
            .width(TEXT)
            .show_ui(ui, |ui| {
                for (v, l) in options {
                    if ui.selectable_label(*v == current, l).clicked() && *v != current {
                        picked = Some(v.clone());
                    }
                }
            })
            .response
            .labelled_by(named)
            .on_hover_text(tr(f.help_id()));
    });
    if let Some(v) = picked {
        e.edit(f, |form| set(form, v));
    }
    ui.label("");
    ui.end_row();
}

/// The post references to offer: none, the current one, then the
/// library's posts as `id@major`.
fn post_refs(current: &str, posts: &[PostChoice]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), tr("machines-post-none"))];
    let mut refs: Vec<String> = posts
        .iter()
        .map(|p| format!("{}@{}", p.id, p.major))
        .collect();
    if !current.is_empty() && !refs.iter().any(|r| r == current) {
        refs.insert(0, current.to_owned());
    }
    v.extend(refs.into_iter().map(|r| {
        let label = match badge(posts, &r) {
            Some(b) => tr_args("machines-post-badge", &[("post", &r), ("badge", &b)]),
            None => data(&r),
        };
        (r, label)
    }));
    v
}

fn grid(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(3)
        .spacing([12.0, 6.0])
        .striped(false)
        .show(ui, add);
}

fn heading(ui: &mut egui::Ui, id: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(tr(id)).strong());
}

/// What the pane of a machine asked for.
#[derive(Default)]
struct Head {
    /// The folder a copy was asked for (**Make a copy**, **Copy to…**).
    copy: Option<Destination>,
    command: Option<BuiltInCommand>,
}

/// The copy buttons of a machine, in its pane and on its menu; `user` is
/// whether there is a user folder to copy to.
fn copy_buttons(ui: &mut egui::Ui, row: &MachineRow, user: bool) -> Option<Destination> {
    let mut copy = None;
    ui.horizontal_wrapped(|ui| {
        for to in destinations(row) {
            let (label, help) = match (to, row.builtin) {
                (Destination::Project, true) => {
                    ("machines-make-copy", "built-in-copy-hint-machine")
                }
                (Destination::User, true) => {
                    ("machines-make-user-copy", "machines-copy-to-user-help")
                }
                (Destination::Project, false) => {
                    ("machines-copy-to-project", "machines-copy-to-project-help")
                }
                (Destination::User, false) => {
                    ("machines-copy-to-user", "machines-copy-to-user-help")
                }
            };
            let enabled = to == Destination::Project || user;
            // A machine that does not resolve makes no copy that would.
            let enabled = enabled && !(row.builtin && row.problem.is_some());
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

/// The file of a machine that is one: the user's, the project's or the
/// built-in one.
fn path_of<'a>(row: &'a MachineRow, built_ins: &'a BuiltIns) -> Option<&'a Path> {
    match &row.file {
        Some(f) => Some(f),
        None => built_ins.file(&row.id).map(|f| f.path.as_path()),
    }
}

/// The name, the file, the marks and the buttons of the selected machine.
fn head(ui: &mut egui::Ui, row: &MachineRow, built_ins: &BuiltIns, user: bool) -> Head {
    let file = row.builtin.then(|| built_ins.file(&row.id)).flatten();
    ui.label(RichText::new(&row.name).heading());
    match &row.file {
        Some(f) => {
            ui.label(RichText::new(where_stored(row, f)).weak());
        }
        None => built_in::notes(ui, built_ins, file, "built-in-copy-hint-machine"),
    }
    Head {
        copy: copy_buttons(ui, row, user),
        command: built_in::command_buttons(ui, built_ins, file, path_of(row, built_ins)),
    }
}

/// The form of the selected machine.
fn form(ui: &mut egui::Ui, e: &mut MachineEditor, posts: &[PostChoice], errors: &Errors) {
    let unit = e.unit;
    if let Some(p) = &e.extends {
        ui.label(RichText::new(tr_args("machines-extends", &[("parent", p)])).weak());
    }
    let parent = e.parent.as_ref().map(|p| MachineForm::of(p, unit));
    let parent = parent.as_ref();
    let len = unit_label(FieldKind::Length, unit);
    let feed = unit_label(FieldKind::Feed, unit);
    let rpm = unit_label(FieldKind::Speed, unit);

    heading(ui, "machines-group-general");
    grid(ui, "machine_general", |ui| {
        single(ui, e, parent, Field::Name, TEXT, "", errors);
        single(ui, e, None, Field::Id, TEXT, "", errors);
        let current = e.form.post.clone();
        choice(
            ui,
            e,
            Field::Post,
            current.clone(),
            &post_refs(&current, posts),
            |f, v| {
                f.post = v;
            },
        );
    });
    if e.id_locked && !e.read_only() {
        let why = if e.built_in.is_some() {
            "machines-id-built-in"
        } else {
            "machines-id-locked"
        };
        ui.label(RichText::new(tr(why)).weak());
    }
    dropped_note(ui, e, posts);
    if let Some(note) = untested_note(posts, &e.form.post)
        && let Some(short) = untested_short(posts, &e.form.post)
    {
        ui.label(RichText::new(short).weak()).on_hover_text(note);
    }

    heading(ui, "machines-group-travel");
    grid(ui, "machine_travel", |ui| {
        for a in 0..3 {
            pair(
                ui,
                e,
                parent,
                Field::Travel(a, 0),
                [Field::Travel(a, 0), Field::Travel(a, 1)],
                len,
                errors,
            );
        }
        // A tool changer finds its slots only on a homed machine.
        let forced = e.form.changer == ChangerKind::Atc;
        let on = e.form.is_homed();
        check(ui, e, Field::Homed, on, !e.read_only() && !forced);
    });

    heading(ui, "machines-group-spindle");
    grid(ui, "machine_spindle", |ui| {
        pair(
            ui,
            e,
            parent,
            Field::Rpm(0),
            [Field::Rpm(0), Field::Rpm(1)],
            rpm,
            errors,
        );
        single(ui, e, parent, Field::MaxCut, NUMBER, feed, errors);
        single(ui, e, parent, Field::MaxRapid, NUMBER, feed, errors);
    });

    heading(ui, "machines-group-changer");
    grid(ui, "machine_changer", |ui| {
        let kinds = [
            (ChangerKind::None, tr("machines-changer-none")),
            (ChangerKind::Manual, tr("machines-changer-manual")),
            (ChangerKind::Atc, tr("machines-changer-atc")),
        ];
        let current = e.form.changer;
        choice(ui, e, Field::Changer, current, &kinds, |f, v| f.changer = v);
        if e.form.changer == ChangerKind::Atc {
            single(ui, e, parent, Field::Slots, NUMBER, "", errors);
        }
        tool_change_rows(ui, e, parent, posts, errors);
    });
    tool_change_notes(ui, e, posts);

    heading(ui, "machines-group-options");
    post_options(ui, e, posts, errors);

    heading(ui, "machines-group-axes");
    axes(ui, e, errors);
}

/// A check box row for `field`, named by its label.
fn check(ui: &mut egui::Ui, e: &mut MachineEditor, field: Field, on: bool, enabled: bool) {
    let named = label(ui, field);
    let mut v = on;
    let r = ui
        .add_enabled(enabled, egui::Checkbox::without_text(&mut v))
        .labelled_by(named)
        .on_hover_text(tr(field.help_id()));
    // Screen readers name the box by its row.
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, v, tr(field.label_id()))
    });
    if r.changed() {
        e.edit(field, |f| match field {
            Field::Reprobe => f.reprobe_z = v,
            Field::Homed => f.homed = v,
            Field::ParkAtEnd => f.park_at_end = v,
            _ => {}
        });
    }
    ui.label("");
    ui.end_row();
}

/// The tool change style (#80): only the choices the machine's default
/// post can write; for a pause, the re-probe and how it sets Z, with the
/// touch plate; then the park at the end of each program. Rows of the Tool
/// changer grid.
fn tool_change_rows(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    parent: Option<&MachineForm>,
    posts: &[PostChoice],
    errors: &Errors,
) {
    let choices = e.form.style_choices(posts);
    let current = e.form.style;
    let mut options: Vec<(ToolChangeStyle, String)> = choices
        .offered
        .iter()
        .map(|s| (*s, tr(style_label_id(*s))))
        .collect();
    if !choices.offered.contains(&current) {
        options.push((current, tr(style_label_id(current))));
    }
    choice(ui, e, Field::Style, current, &options, |f, v| f.style = v);
    if e.form.style == ToolChangeStyle::Pause {
        let forced = !choices.length_offset;
        let on = e.form.reprobe_z || forced;
        check(ui, e, Field::Reprobe, on, !e.read_only() && !forced);
        if on {
            let probes = ZProbe::ALL.map(|z| (z, tr(z_probe_label_id(z))));
            let current = e.form.z_probe;
            choice(ui, e, Field::ZProbe, current, &probes, |f, v| f.z_probe = v);
        }
        if e.form.uses_plate(choices.length_offset) {
            plate_rows(ui, e, parent, errors);
        }
    }
    let on = e.form.park_at_end;
    check(ui, e, Field::ParkAtEnd, on, !e.read_only());
}

/// The touch plate: its X and Y, thickness, probe feed and depth.
fn plate_rows(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    parent: Option<&MachineForm>,
    errors: &Errors,
) {
    let unit = e.unit;
    let len = unit_label(FieldKind::Length, unit);
    let feed = unit_label(FieldKind::Feed, unit);
    let named = label(ui, Field::Plate(0));
    ui.horizontal(|ui| {
        for k in 0..2 {
            ui.label(["X", "Y"][k]);
            let hint = parent
                .and_then(|p| p.text(Field::Plate(k)))
                .map(str::to_owned);
            entry(
                ui,
                e,
                Field::Plate(k),
                NUMBER,
                hint.as_deref(),
                named,
                errors,
            );
        }
        ui.label(len);
    });
    error(ui, errors, &[Field::Plate(0), Field::Plate(1)]);
    ui.end_row();
    single(ui, e, parent, Field::Plate(2), NUMBER, len, errors);
    single(ui, e, parent, Field::Plate(3), NUMBER, feed, errors);
    single(ui, e, parent, Field::Plate(4), NUMBER, len, errors);
}

/// Under the Tool changer grid: a style the post cannot write, why the
/// re-probe is locked, a touch plate the post cannot probe, what a machine
/// that is not homed cannot do, and the post's M6 note.
fn tool_change_notes(ui: &mut egui::Ui, e: &MachineEditor, posts: &[PostChoice]) {
    let choices = e.form.style_choices(posts);
    if let Some(p) = e.form.style_problem(posts) {
        wrapped(ui, RichText::new(p).color(c(brand::AMBER)));
    }
    if e.form.style == ToolChangeStyle::Pause && !choices.length_offset {
        wrapped(ui, RichText::new(tr("machines-reprobe-always")).weak());
    }
    if e.form.uses_plate(choices.length_offset) && !choices.probe {
        let text = tr_args("machines-plate-no-probe", &[("post", &e.form.post)]);
        wrapped(ui, RichText::new(text).color(c(brand::AMBER)));
    }
    if !e.form.is_homed() {
        // What the program cannot do without machine coordinates (#172).
        let mut notes = Vec::new();
        if e.form.uses_plate(choices.length_offset) && choices.probe {
            notes.push("machines-plate-not-homed");
        }
        if e.form.park_at_end || e.form.style == ToolChangeStyle::Pause {
            notes.push("machines-park-not-homed");
        }
        for n in notes {
            wrapped(ui, RichText::new(tr(n)).color(c(brand::AMBER)));
        }
    }
    if e.form.style.is_m6() && !choices.m6_note.is_empty() {
        wrapped(ui, RichText::new(data(&choices.m6_note)).weak());
    }
}

fn wrapped(ui: &mut egui::Ui, text: RichText) {
    ui.add(egui::Label::new(text).wrap());
}

/// Under the default post: the values that saving drops, as the post was
/// changed to one without those options (#111).
fn dropped_note(ui: &mut egui::Ui, e: &MachineEditor, posts: &[PostChoice]) {
    let dropped: Vec<String> = e.dropped(posts).into_iter().map(|d| d.text).collect();
    if !dropped.is_empty() {
        let args = [
            ("post", e.form.post.as_str()),
            ("options", &dropped.join(", ")),
        ];
        let text = tr_args("machines-options-dropped", &args);
        wrapped(ui, RichText::new(text).color(c(brand::AMBER)));
    }
}

/// The options of the machine's default post (#111): one row for each
/// option of the post's table. The post's texts are shown as plain text.
fn post_options(ui: &mut egui::Ui, e: &mut MachineEditor, posts: &[PostChoice], errors: &Errors) {
    let post = e.form.post.clone();
    let rows = e.options(posts);
    if rows.is_empty() {
        let text = if post.is_empty() {
            tr("machines-options-no-post")
        } else if e.form.post_in(posts).is_none() {
            tr_args("machines-options-unknown-post", &[("post", &post)])
        } else {
            tr_args("machines-options-none", &[("post", &post)])
        };
        wrapped(ui, RichText::new(text).weak());
    }
    grid(ui, "machine_options", |ui| {
        for (i, row) in rows.iter().enumerate() {
            option_row(ui, e, posts, i, row, errors);
        }
    });
    let ignored = e.ignored(posts);
    if !ignored.is_empty() {
        let args = [("post", post.as_str()), ("options", &ignored.join(", "))];
        let text = tr_args("machines-options-ignored", &args);
        wrapped(ui, RichText::new(text).weak());
    }
}

/// The row of option `i`: its name and help, its box or list, and its error
/// or its default and range.
fn option_row(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    posts: &[PostChoice],
    i: usize,
    row: &OptionRow,
    errors: &Errors,
) {
    let (label, help) = (row.label(), row.help());
    let named = ui
        .horizontal(|ui| {
            let id = ui.label(&label).on_hover_text(&help).id;
            help::mark(ui, ("post_option", &row.name), &help);
            id
        })
        .inner;
    let wrong = errors.get(&Field::Option(i)).cloned();
    ui.horizontal(|ui| {
        if row.is_list() {
            option_list(ui, e, posts, i, row, named, wrong.is_some());
            return;
        }
        let number = row.ty() == OptionType::Number;
        let mut text = row.text();
        let mut edit = egui::TextEdit::singleline(&mut text).desired_width(if number {
            NUMBER
        } else {
            OPTION
        });
        if row.entry.is_none() {
            edit = edit.hint_text(row.hint());
        }
        if wrong.is_some() {
            edit = edit.text_color(c(brand::RED));
        }
        let r = ui
            .add_enabled(!e.read_only(), edit)
            .labelled_by(named)
            .on_hover_text(&help);
        if r.changed() {
            e.type_option(posts, i, &text);
        }
        if r.lost_focus() {
            e.end_typing();
        }
        ui.label(row.unit_label());
        if row.entry.is_some()
            && !e.read_only()
            && ui
                .small_button(tr("machines-option-reset"))
                .on_hover_text(tr("machines-option-reset-help"))
                .clicked()
        {
            e.choose_option(posts, i, None);
        }
    });
    let text = match wrong {
        Some(why) => RichText::new(why).color(c(brand::RED)),
        None => RichText::new(row.note()).weak(),
    };
    wrapped(ui, text);
    ui.end_row();
}

/// The list of a choice or a yes or no option: the default, then the
/// choices. A value that is none of them is shown until another is chosen.
fn option_list(
    ui: &mut egui::Ui,
    e: &mut MachineEditor,
    posts: &[PostChoice],
    i: usize,
    row: &OptionRow,
    named: egui::Id,
    wrong: bool,
) {
    let mut shown = RichText::new(match row.entry {
        None => row.default_choice(),
        Some(_) => row.text(),
    });
    if wrong {
        shown = shown.color(c(brand::RED));
    }
    let mut picked = None;
    ui.add_enabled_ui(!e.read_only(), |ui| {
        egui::ComboBox::from_id_salt(("machine_option", &row.name))
            .selected_text(shown)
            .width(OPTION)
            .show_ui(ui, |ui| {
                let none = row.entry.is_none();
                if ui.selectable_label(none, row.default_choice()).clicked() && !none {
                    picked = Some(None);
                }
                for (v, name) in row.choices() {
                    let on = matches!(&row.entry, Some(OptionEntry::Stored(x)) if *x == v);
                    if ui.selectable_label(on, name).clicked() && !on {
                        picked = Some(Some(v));
                    }
                }
            })
            .response
            .labelled_by(named)
            .on_hover_text(row.help());
    });
    if let Some(v) = picked {
        e.choose_option(posts, i, v);
    }
}

fn axes(ui: &mut egui::Ui, e: &mut MachineEditor, errors: &Errors) {
    let unit = e.unit;
    let len = unit_label(FieldKind::Length, unit);
    let deg = unit_label(FieldKind::Angle, unit);
    let rev = unit_label(FieldKind::Speed, unit);
    if e.form.axes.is_empty() {
        ui.label(RichText::new(tr("machines-no-axes")).weak());
    }
    let mut remove = None;
    for i in 0..e.form.axes.len() {
        let a = |x| Field::Axis(i, x);
        let title = tr_args("machines-axis", &[("name", &e.form.axes[i].name)]);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).strong());
            if !e.read_only() && ui.small_button(tr("machines-remove-axis")).clicked() {
                remove = Some(i);
            }
        });
        grid(ui, &format!("machine_axis_{i}"), |ui| {
            single(ui, e, None, a(AxisField::Name), 40.0, "", errors);
            let current = e.form.axes[i].parallel_to.clone();
            let along = [
                ("X".to_owned(), tr("machines-parallel-x")),
                ("Y".to_owned(), tr("machines-parallel-y")),
            ];
            choice(ui, e, a(AxisField::ParallelTo), current, &along, |f, v| {
                f.axes[i].parallel_to = v;
            });
            let named = label(ui, a(AxisField::Centre(0)));
            ui.horizontal(|ui| {
                let unknown = tr("machines-centre-unknown");
                for k in e.form.axes[i].across() {
                    ui.label(["X", "Y", "Z"][k]);
                    let f = a(AxisField::Centre(k));
                    entry(ui, e, f, NUMBER, Some(&unknown), named, errors);
                }
                ui.label(len);
            });
            error(ui, errors, &[0, 1, 2].map(|k| a(AxisField::Centre(k))));
            ui.end_row();
            let named = label(ui, a(AxisField::Continuous));
            let mut on = e.form.axes[i].continuous;
            let field = a(AxisField::Continuous);
            let r = ui
                .add_enabled(!e.read_only(), egui::Checkbox::without_text(&mut on))
                .labelled_by(named)
                .on_hover_text(tr(field.help_id()));
            // Screen readers name the box by its row.
            r.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    !e.read_only(),
                    on,
                    tr(field.label_id()),
                )
            });
            if r.changed() {
                e.edit(a(AxisField::Continuous), |f| f.axes[i].continuous = on);
            }
            ui.label("");
            ui.end_row();
            if e.form.axes[i].continuous {
                let named = label(ui, a(AxisField::Unwind));
                let mut on = e.form.axes[i].unwind;
                let field = a(AxisField::Unwind);
                let r = ui
                    .add_enabled(!e.read_only(), egui::Checkbox::without_text(&mut on))
                    .labelled_by(named)
                    .on_hover_text(tr(field.help_id()));
                r.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Checkbox,
                        !e.read_only(),
                        on,
                        tr(field.label_id()),
                    )
                });
                if r.changed() {
                    e.edit(a(AxisField::Unwind), |f| f.axes[i].unwind = on);
                }
                ui.label("");
                ui.end_row();
            } else {
                pair(
                    ui,
                    e,
                    None,
                    a(AxisField::Limit(0)),
                    [a(AxisField::Limit(0)), a(AxisField::Limit(1))],
                    deg,
                    errors,
                );
            }
            let current = e.form.axes[i].direction;
            let senses = [
                (Direction::RightHand, tr("machines-direction-right")),
                (Direction::LeftHand, tr("machines-direction-left")),
            ];
            choice(ui, e, a(AxisField::Direction), current, &senses, |f, v| {
                f.axes[i].direction = v;
            });
            single(ui, e, None, a(AxisField::Clamp), NUMBER, "", errors);
            single(ui, e, None, a(AxisField::Unclamp), NUMBER, "", errors);
            single(ui, e, None, a(AxisField::MaxRpm), NUMBER, rev, errors);
        });
        let check = e.position_to_check(i);
        if !check.is_empty() {
            let axes = check.join(", ");
            let text = tr_args("machines-centre-check", &[("axes", &axes)]);
            wrapped(ui, RichText::new(text).color(c(brand::AMBER)));
        }
    }
    if let Some(i) = remove {
        e.remove_axis(i);
    }
    if !e.read_only() && e.form.axes.len() < 3 && ui.button(tr("machines-add-axis")).clicked() {
        e.add_axis();
    }
}

/// A path as shown: relative to the project folder where it is inside it.
fn shown_path(p: &Path) -> String {
    let parent = p.parent().and_then(Path::file_name);
    match (parent, p.file_name()) {
        (Some(d), Some(f)) => format!("{}/{}", d.to_string_lossy(), f.to_string_lossy()),
        _ => p.display().to_string(),
    }
}

/// Where a machine's file is, as the form says it: a project machine by its
/// place in the project folder, a user machine by its whole path.
fn where_stored(row: &MachineRow, file: &Path) -> String {
    match row.layer {
        LayerKind::User => tr_args(
            "machines-file-user",
            &[("file", &file.display().to_string())],
        ),
        _ => tr_args("machines-file", &[("file", &shown_path(file))]),
    }
}

/// What the list of machines asked for.
#[derive(Default)]
struct Listed {
    pick: Option<String>,
    copy: Option<(usize, Destination)>,
    /// A command of the row's menu, and the row.
    command: Option<(usize, BuiltInCommand)>,
}

/// The list of machines, and New machine from….
fn list(
    ui: &mut egui::Ui,
    rows: &[MachineRow],
    selected: Option<&str>,
    user: bool,
    built_ins: &BuiltIns,
) -> Listed {
    let mut asked = Listed::default();
    egui::ScrollArea::vertical()
        .id_salt("machines_list")
        .max_height(BODY - FOOT)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (i, r) in rows.iter().enumerate() {
                let on = selected == Some(r.key.as_str());
                let file = r.builtin.then(|| built_ins.file(&r.id)).flatten();
                let item = ui
                    .selectable_label(on, RichText::new(&r.name).strong())
                    .on_hover_text(data(&r.reference));
                if item.clicked() || item.secondary_clicked() {
                    asked.pick = Some(r.key.clone());
                }
                // The buttons of its pane.
                item.context_menu(|ui| {
                    if let Some(to) = copy_buttons(ui, r, user) {
                        asked.copy = Some((i, to));
                        ui.close();
                    }
                    let path = path_of(r, built_ins);
                    if let Some(c) = built_in::command_buttons(ui, built_ins, file, path) {
                        asked.command = Some((i, c));
                        ui.close();
                    }
                });
                let layer = match r.layer {
                    LayerKind::BuiltIn => tr("machines-builtin"),
                    LayerKind::User => tr("machines-user"),
                    LayerKind::Project => tr("machines-project"),
                };
                ui.label(
                    RichText::new(format!("{} · {layer}", r.reference))
                        .small()
                        .weak(),
                );
                built_in::marks(ui, file);
                if r.overridden {
                    ui.label(RichText::new(tr("machines-overridden")).small().weak());
                }
                let used = if r.used_by.is_empty() {
                    tr("machines-unused")
                } else {
                    tr_args("machines-used-by", &[("setups", &r.used_by.join(", "))])
                };
                ui.label(RichText::new(used).small());
                if let Some(p) = &r.problem {
                    ui.label(RichText::new(p).small().color(c(brand::RED)));
                }
                ui.add_space(4.0);
            }
        });
    ui.separator();
    for (to, label) in [
        (Destination::Project, "machines-new-from"),
        (Destination::User, "machines-new-user-from"),
    ] {
        ui.add_enabled_ui(to == Destination::Project || user, |ui| {
            ui.menu_button(tr(label), |ui| {
                for (i, r) in rows.iter().enumerate() {
                    if r.problem.is_none() && ui.button(&r.name).clicked() {
                        asked.copy = Some((i, to));
                        ui.close();
                    }
                }
            });
        });
    }
    asked
}

/// Makes a machine from `from` in the folder `to` names and selects it once
/// the library reads it. The list's menus and the form's buttons all come
/// here.
fn make(
    jobs: &mut Jobs,
    state: &mut UiState,
    from: &MachineRow,
    rows: &[MachineRow],
    to: Destination,
    dir: &Path,
) {
    let w = &mut state.machines;
    match make_in(from, rows, to, dir, jobs.user_dir.as_deref()) {
        Ok(m) => {
            jobs.edit(Edit::ReloadDefinitions);
            let shown = match to {
                Destination::Project => shown_path(&m.file),
                Destination::User => m.file.display().to_string(),
            };
            w.note = Some((
                false,
                tr_args("machines-made", &[("id", &m.id), ("file", &shown)]),
            ));
            w.select_file = Some(m.file);
        }
        Err(why) => {
            w.note = Some((true, tr_args("machines-make-failed", &[("reason", &why)])));
        }
    }
}

/// The window, while it is open.
pub fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    if !state.machines.open {
        return;
    }
    let Some(snap) = jobs.snapshot.clone() else {
        state.machines.open = false;
        return;
    };
    let unit = snap.project.units;
    let defs = &snap.machine_defs;
    let rows = rows(defs, &snap.project);
    let dir = snap
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let user = jobs.user_dir.is_some();
    let built_ins = built_in::view(jobs, state);
    state
        .machines
        .sync(&rows, defs, &snap.posts, unit, &built_ins);
    let mut keep_open = true;
    let mut picked = None;
    let mut copy_row: Option<(usize, Destination)> = None;
    let mut save = false;
    let mut reload = false;
    let mut close = false;
    let mut command: Option<(usize, BuiltInCommand)> = None;
    egui::Window::new(tr("machines-title"))
        .id(egui::Id::new("machines_window"))
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(true)
        .default_width(900.0)
        .default_pos(ctx.content_rect().center() - egui::vec2(450.0, BODY / 2.0 + 50.0))
        .show(ctx, |ui| {
            let w = &mut state.machines;
            if w.confirm.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("machines-unsaved")).color(c(brand::AMBER)));
                    if ui.button(tr("machines-discard")).clicked() {
                        w.discard();
                    }
                    if ui.button(tr("machines-keep")).clicked() {
                        w.keep_editing();
                    }
                });
                ui.separator();
            }
            ui.horizontal_top(|ui| {
                // A fixed height, so the separator between list and form
                // does not stretch the window.
                ui.set_height(BODY);
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    let asked = list(ui, &rows, w.selected.as_deref(), user, &built_ins);
                    picked = asked.pick;
                    copy_row = asked.copy;
                    command = asked.command;
                });
                ui.separator();
                ui.vertical(|ui| {
                    let row = w
                        .selected
                        .as_ref()
                        .and_then(|k| rows.iter().find(|r| &r.key == k));
                    let Some(row) = row else {
                        return;
                    };
                    let index = rows.iter().position(|r| r.key == row.key);
                    let mut head_of = |ui: &mut egui::Ui| {
                        let asked = head(ui, row, &built_ins, user);
                        if let Some(i) = index {
                            copy_row = asked.copy.map(|to| (i, to)).or(copy_row.take());
                            command = asked.command.map(|c| (i, c)).or(command.take());
                        }
                    };
                    let Some(e) = w.editor.as_mut() else {
                        head_of(ui);
                        if let Some(p) = &row.problem {
                            ui.add(egui::Label::new(RichText::new(p).color(c(brand::RED))).wrap());
                        }
                        return;
                    };
                    let taken = taken(&rows, &e.key);
                    let errors = if e.read_only() {
                        Errors::new()
                    } else {
                        e.errors(&taken, &snap.posts)
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("machine_form")
                        .max_height(BODY - FOOT)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            head_of(ui);
                            form(ui, e, &snap.posts, &errors);
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(e.can_undo(), egui::Button::new(tr("machines-undo")))
                            .clicked()
                        {
                            e.undo();
                        }
                        if ui
                            .add_enabled(e.can_redo(), egui::Button::new(tr("machines-redo")))
                            .clicked()
                        {
                            e.redo();
                        }
                        let can_save = !e.read_only() && e.is_dirty();
                        if ui
                            .add_enabled(can_save, egui::Button::new(tr("machines-save")))
                            .clicked()
                        {
                            save = true;
                        }
                        if ui.button(tr("machines-close")).clicked() {
                            close = true;
                        }
                    });
                });
            });
            if let Some((err, text)) = &w.note {
                let colour = if *err { brand::RED } else { brand::GREEN };
                ui.label(RichText::new(text).color(c(colour)));
            }
            if w.editor.as_ref().is_some_and(|e| e.changed)
                && ui.button(tr("machines-load-new")).clicked()
            {
                reload = true;
            }
        });
    if let Some(k) = picked {
        state.machines.select(&k);
    }
    if save {
        let w = &mut state.machines;
        if let Some(e) = w.editor.as_mut() {
            let taken = taken(&rows, &e.key);
            w.note = Some(match e.save(defs, &snap.posts, &taken) {
                Ok(f) => {
                    // The library reads the file again: the Setup inspector's
                    // Machine list and the checks use it at once.
                    jobs.edit(Edit::ReloadDefinitions);
                    (
                        false,
                        tr_args("machines-saved", &[("file", &shown_path(&f))]),
                    )
                }
                Err(SaveError::Invalid(_)) => (true, SaveError::Invalid(Errors::new()).text()),
                Err(err) => (true, err.text()),
            });
        }
    }
    if reload {
        let w = &mut state.machines;
        if let Some(e) = w.editor.as_mut()
            && let Some(row) = rows.iter().find(|r| r.key == e.key)
        {
            let done = e.reload(row, defs, &snap.posts);
            w.note = done.err().map(|err| (true, err.text()));
            jobs.edit(Edit::ReloadDefinitions);
        }
    }
    if let Some((i, to)) = copy_row
        && let Some(from) = rows.get(i)
    {
        make(jobs, state, from, &rows, to, &dir);
    }
    if let Some((i, command)) = command
        && let Some(row) = rows.get(i)
    {
        let id = row.builtin.then_some(row.id.as_str());
        let path = path_of(row, &built_ins);
        built_in::run(command, jobs, state, &built_ins, id, &row.name, path);
    }
    if close || !keep_open {
        state.machines.close();
        built_in::look_again(state);
    }
}

/// The ids of the machines other than `key`.
fn taken(rows: &[MachineRow], key: &str) -> Vec<String> {
    rows.iter()
        .filter(|r| r.key != key)
        .map(|r| r.id.clone())
        .collect()
}

/// While the window is open, Ctrl+Z and Ctrl+Y step through its form.
/// Returns whether the window took the key.
pub fn undo_key(state: &mut UiState, redo: bool) -> bool {
    let w = &mut state.machines;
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

/// The project's machine, for **Edit machine…**.
pub fn edit_for(state: &mut UiState, reference: Option<&str>) {
    state.machines.show_for(reference);
}
