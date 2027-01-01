// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Tools window of the Library tab (spec 02 §2.4, issue #63): every tool
//! library the project can use, grouped by library, with where each comes
//! from, and the form that edits one tool. No `egui` here.
//!
//! - A built-in library is changed in its file in the user folder (#226),
//!   when there is one that can be written to. A copy goes to the project's `tools/`
//!   folder or the user folder, as in the Machines window
//!   ([`super::machines::Destination`]).
//! - A library of the project or the user folder is edited in place: a tool's
//!   fields, a new tool, a deleted tool. The file keeps its comments
//!   (`fluut_model::tool_file`); lengths are in millimetres, as in the file.
//! - A library that a nearer layer replaces (same id and version) is marked.
//! - Undo and redo step through the form's changes (the window's own, like the
//!   Machines window); saving, adding and deleting write the file and reload
//!   the tool libraries.

use super::built_in::{BuiltIns, Opened, Target, WriteError};
use super::fmt_num;
use super::form_history::History;
use super::machines::{Destination, Made, destinations_from, same_file, slug};
use crate::text::{data, tr, tr_args};
use fluut_core::builtins::{BuiltinFile, Kind};
use fluut_model::ChangedFile;
use fluut_model::library::{LayerKind, ToolEntry};
use fluut_model::tool_file;
use fluut_model::tools::{BUILTIN_TOOLS, Holder, Preset, Tool, ToolLibrary, ToolShape};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One tool of a library.
#[derive(Clone, PartialEq, Debug)]
pub struct ToolRow {
    pub id: String,
    pub name: String,
    pub number: u32,
    pub shape: ToolShape,
    pub diameter: f64,
}

impl ToolRow {
    /// The name, or the id when the tool has none.
    pub fn title(&self) -> String {
        if self.name.is_empty() {
            data(&self.id)
        } else {
            data(&self.name)
        }
    }

    /// "Flat, 6 mm, T1".
    pub fn summary(&self) -> String {
        tr_args(
            "tools-summary",
            &[
                ("shape", &tr(shape_label_id(self.shape))),
                ("diameter", &fmt_num(self.diameter)),
                ("number", &self.number.to_string()),
            ],
        )
    }
}

/// One tool library of the list.
#[derive(Clone, PartialEq, Debug)]
pub struct LibraryRow {
    /// Where it came from: the library id for a built-in one, else its file
    /// path. Unique.
    pub key: String,
    pub id: String,
    pub version: String,
    /// `id@major`.
    pub reference: String,
    /// Its name, or its id when it has none.
    pub name: String,
    pub layer: LayerKind,
    /// A library of a nearer layer has the same id and version, so projects
    /// use that one.
    pub overridden: bool,
    /// The file; `None` for a built-in library.
    pub file: Option<PathBuf>,
    /// The changed file of a built-in library (#226).
    pub changed: Option<Arc<ChangedFile>>,
    pub extends: Option<String>,
    pub tools: Vec<ToolRow>,
}

impl LibraryRow {
    /// The library file can be changed.
    pub fn editable(&self) -> bool {
        self.layer != LayerKind::BuiltIn && self.file.is_some()
    }
}

/// The rows, built-in libraries first, then the user's, then the project's,
/// each by id. `entries` come lowest layer first and in load order (a later
/// one replaces an earlier one with the same id and version).
pub fn rows(entries: &[ToolEntry]) -> Vec<LibraryRow> {
    let mut v: Vec<LibraryRow> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let lib = &e.lib;
            let builtin = e.layer == LayerKind::BuiltIn;
            let name = if lib.name.is_empty() {
                &lib.id
            } else {
                &lib.name
            };
            LibraryRow {
                key: e.source.clone(),
                id: lib.id.clone(),
                version: lib.version().to_string(),
                reference: format!("{}@{}", lib.id, lib.version().major),
                name: data(name),
                layer: e.layer,
                overridden: entries[i + 1..]
                    .iter()
                    .any(|o| o.lib.id == lib.id && o.lib.version() == lib.version()),
                file: (!builtin).then(|| PathBuf::from(&e.source)),
                changed: e.changed.clone(),
                extends: lib.extends.clone(),
                tools: lib
                    .tools
                    .iter()
                    .map(|t| ToolRow {
                        id: t.id.clone(),
                        name: t.name.clone(),
                        number: t.number,
                        shape: t.shape,
                        diameter: t.diameter,
                    })
                    .collect(),
            }
        })
        .collect();
    v.sort_by(|a, b| (a.layer, &a.id, &a.version).cmp(&(b.layer, &b.id, &b.version)));
    v
}

/// A row for each built-in library whose file has an error: the library has
/// none of them, and they have to be found to be repaired or reset (#226).
pub fn add_broken(rows: &mut Vec<LibraryRow>, files: &[BuiltinFile]) {
    let broken = files
        .iter()
        .filter(|f| f.kind == Kind::Tools && f.problem.is_some());
    for f in broken {
        rows.push(LibraryRow {
            key: f.id.clone(),
            id: f.id.clone(),
            version: String::new(),
            reference: f.id.clone(),
            name: data(&f.id),
            layer: LayerKind::BuiltIn,
            overridden: false,
            file: None,
            changed: None,
            extends: None,
            tools: Vec::new(),
        });
    }
    rows.sort_by(|a, b| (a.layer, &a.id, &a.version).cmp(&(b.layer, &b.id, &b.version)));
}

/// The id of the text that names a shape.
pub fn shape_label_id(s: ToolShape) -> &'static str {
    match s {
        ToolShape::Flat => "tools-shape-flat",
        ToolShape::Ball => "tools-shape-ball",
        ToolShape::Bull => "tools-shape-bull",
        ToolShape::V => "tools-shape-v",
        ToolShape::Taper => "tools-shape-taper",
        ToolShape::Drill => "tools-shape-drill",
    }
}

/// Every shape, in the order the list offers.
pub const SHAPES: [ToolShape; 6] = [
    ToolShape::Flat,
    ToolShape::Ball,
    ToolShape::Bull,
    ToolShape::V,
    ToolShape::Taper,
    ToolShape::Drill,
];

/// A part of a preset (the cutting data for one material).
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum PresetField {
    Material,
    Rpm,
    Feed,
    Plunge,
    Stepover,
    StepoverRough,
    StepDown,
    OptimalLoad,
}

impl PresetField {
    pub const ALL: [PresetField; 8] = [
        PresetField::Material,
        PresetField::Rpm,
        PresetField::Feed,
        PresetField::Plunge,
        PresetField::Stepover,
        PresetField::StepoverRough,
        PresetField::StepDown,
        PresetField::OptimalLoad,
    ];

    pub fn label_id(self) -> &'static str {
        match self {
            PresetField::Material => "tools-preset-material",
            PresetField::Rpm => "tools-preset-rpm",
            PresetField::Feed => "tools-preset-feed",
            PresetField::Plunge => "tools-preset-plunge",
            PresetField::Stepover => "tools-preset-stepover",
            PresetField::StepoverRough => "tools-preset-stepover-rough",
            PresetField::StepDown => "tools-preset-step-down",
            PresetField::OptimalLoad => "tools-preset-optimal-load",
        }
    }

    /// The unit shown beside the field.
    pub fn unit(self) -> &'static str {
        match self {
            PresetField::Material => "",
            PresetField::Rpm => "rev/min",
            PresetField::Feed | PresetField::Plunge => "mm/min",
            PresetField::Stepover
            | PresetField::StepoverRough
            | PresetField::StepDown
            | PresetField::OptimalLoad => "mm",
        }
    }
}

/// A field of the form: what its error and its undo step are keyed by.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum ToolField {
    Name,
    Number,
    Shape,
    Diameter,
    CornerRadius,
    FluteLength,
    CentreCutting,
    HalfAngle,
    TipDiameter,
    PointAngle,
    Pitch,
    OverallLength,
    ShankDiameter,
    HolderDiameter,
    HolderLength,
    /// A preset, by its place in the tool, and a part of it.
    Preset(usize, PresetField),
}

impl ToolField {
    fn is_text(self) -> bool {
        !matches!(self, ToolField::Shape | ToolField::CentreCutting)
    }

    pub fn label_id(self) -> &'static str {
        match self {
            ToolField::Name => "tools-field-name",
            ToolField::Number => "tools-field-number",
            ToolField::Shape => "tools-field-shape",
            ToolField::Diameter => "tools-field-diameter",
            ToolField::CornerRadius => "tools-field-corner-radius",
            ToolField::FluteLength => "tools-field-flute-length",
            ToolField::CentreCutting => "tools-field-centre-cutting",
            ToolField::HalfAngle => "tools-field-half-angle",
            ToolField::TipDiameter => "tools-field-tip-diameter",
            ToolField::PointAngle => "tools-field-point-angle",
            ToolField::Pitch => "tools-field-pitch",
            ToolField::OverallLength => "tools-field-overall-length",
            ToolField::ShankDiameter => "tools-field-shank-diameter",
            ToolField::HolderDiameter => "tools-field-holder-diameter",
            ToolField::HolderLength => "tools-field-holder-length",
            ToolField::Preset(_, p) => p.label_id(),
        }
    }

    /// The unit shown beside the field.
    pub fn unit(self) -> &'static str {
        match self {
            ToolField::HalfAngle | ToolField::PointAngle => "°",
            ToolField::Name | ToolField::Number | ToolField::Shape | ToolField::CentreCutting => "",
            ToolField::Preset(_, p) => p.unit(),
            _ => "mm",
        }
    }
}

/// Whether the form shows `field` for a tool of `shape`.
pub fn applies(shape: ToolShape, field: ToolField) -> bool {
    match field {
        ToolField::CornerRadius => shape == ToolShape::Bull,
        ToolField::HalfAngle | ToolField::TipDiameter => {
            matches!(shape, ToolShape::V | ToolShape::Taper)
        }
        ToolField::PointAngle => shape == ToolShape::Drill,
        _ => true,
    }
}

/// The text of the fields of one preset.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct PresetForm {
    pub texts: BTreeMap<PresetField, String>,
}

/// The form of one tool: the text of each field, so a wrong entry stays on
/// screen with its error under it.
#[derive(Clone, PartialEq, Debug)]
pub struct ToolForm {
    pub name: String,
    pub number: String,
    pub shape: ToolShape,
    pub centre_cutting: bool,
    pub diameter: String,
    pub corner_radius: String,
    pub flute_length: String,
    pub half_angle: String,
    pub tip_diameter: String,
    pub point_angle: String,
    pub pitch: String,
    pub overall_length: String,
    pub shank_diameter: String,
    pub holder_diameter: String,
    pub holder_length: String,
    pub presets: Vec<PresetForm>,
}

fn show(v: Option<f64>) -> String {
    v.map(fmt_num).unwrap_or_default()
}

impl ToolForm {
    pub fn of(t: &Tool) -> ToolForm {
        ToolForm {
            name: t.name.clone(),
            number: t.number.to_string(),
            shape: t.shape,
            centre_cutting: t.centre_cutting,
            diameter: fmt_num(t.diameter),
            corner_radius: show(t.corner_radius),
            flute_length: show(t.flute_length),
            half_angle: show(t.half_angle_deg),
            tip_diameter: show(t.tip_diameter),
            point_angle: show(t.point_angle_deg),
            pitch: show(t.pitch),
            overall_length: show(t.overall_length),
            shank_diameter: show(t.shank_diameter),
            holder_diameter: show(t.holder.as_ref().map(|h| h.diameter)),
            holder_length: show(t.holder.as_ref().map(|h| h.length)),
            presets: t
                .presets
                .iter()
                .map(|p| PresetForm {
                    texts: [
                        (PresetField::Material, p.material.clone()),
                        (PresetField::Rpm, show(p.rpm)),
                        (PresetField::Feed, show(p.feed)),
                        (PresetField::Plunge, show(p.plunge)),
                        (PresetField::Stepover, show(p.stepover)),
                        (PresetField::StepoverRough, show(p.stepover_rough)),
                        (PresetField::StepDown, show(p.step_down)),
                        (PresetField::OptimalLoad, show(p.optimal_load)),
                    ]
                    .into_iter()
                    .collect(),
                })
                .collect(),
        }
    }

    /// The text of a text field.
    pub fn text(&self, f: ToolField) -> Option<&str> {
        Some(match f {
            ToolField::Name => &self.name,
            ToolField::Number => &self.number,
            ToolField::Diameter => &self.diameter,
            ToolField::CornerRadius => &self.corner_radius,
            ToolField::FluteLength => &self.flute_length,
            ToolField::HalfAngle => &self.half_angle,
            ToolField::TipDiameter => &self.tip_diameter,
            ToolField::PointAngle => &self.point_angle,
            ToolField::Pitch => &self.pitch,
            ToolField::OverallLength => &self.overall_length,
            ToolField::ShankDiameter => &self.shank_diameter,
            ToolField::HolderDiameter => &self.holder_diameter,
            ToolField::HolderLength => &self.holder_length,
            ToolField::Preset(i, p) => {
                return self.presets.get(i)?.texts.get(&p).map(String::as_str);
            }
            ToolField::Shape | ToolField::CentreCutting => return None,
        })
    }

    pub fn text_mut(&mut self, f: ToolField) -> Option<&mut String> {
        Some(match f {
            ToolField::Name => &mut self.name,
            ToolField::Number => &mut self.number,
            ToolField::Diameter => &mut self.diameter,
            ToolField::CornerRadius => &mut self.corner_radius,
            ToolField::FluteLength => &mut self.flute_length,
            ToolField::HalfAngle => &mut self.half_angle,
            ToolField::TipDiameter => &mut self.tip_diameter,
            ToolField::PointAngle => &mut self.point_angle,
            ToolField::Pitch => &mut self.pitch,
            ToolField::OverallLength => &mut self.overall_length,
            ToolField::ShankDiameter => &mut self.shank_diameter,
            ToolField::HolderDiameter => &mut self.holder_diameter,
            ToolField::HolderLength => &mut self.holder_length,
            ToolField::Preset(i, p) => {
                return self.presets.get_mut(i)?.texts.get_mut(&p);
            }
            ToolField::Shape | ToolField::CentreCutting => return None,
        })
    }
}

/// The error of each wrong field.
pub type Errors = BTreeMap<ToolField, String>;

/// A number the user typed: empty is "none", else a finite number of at
/// least zero.
fn number(text: &str) -> Result<Option<f64>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(Some)
        .ok_or_else(|| tr("tools-error-number"))
}

impl ToolForm {
    /// The tool the form says, over `base` (which gives the id and the keys
    /// the form does not show), or the error of each wrong field.
    pub fn tool(&self, base: &Tool) -> Result<Tool, Errors> {
        let mut errors = Errors::new();
        let mut get = |f: ToolField, text: &str| match number(text) {
            Ok(v) => v,
            Err(e) => {
                errors.insert(f, e);
                None
            }
        };
        let diameter = get(ToolField::Diameter, &self.diameter);
        let corner_radius = get(ToolField::CornerRadius, &self.corner_radius);
        let flute_length = get(ToolField::FluteLength, &self.flute_length);
        let half_angle_deg = get(ToolField::HalfAngle, &self.half_angle);
        let tip_diameter = get(ToolField::TipDiameter, &self.tip_diameter);
        let point_angle_deg = get(ToolField::PointAngle, &self.point_angle);
        let pitch = get(ToolField::Pitch, &self.pitch);
        let overall_length = get(ToolField::OverallLength, &self.overall_length);
        let shank_diameter = get(ToolField::ShankDiameter, &self.shank_diameter);
        let hd = get(ToolField::HolderDiameter, &self.holder_diameter);
        let hl = get(ToolField::HolderLength, &self.holder_length);
        if !errors.contains_key(&ToolField::Diameter) && diameter.is_none_or(|d| d <= 0.0) {
            errors.insert(ToolField::Diameter, tr("tools-error-diameter"));
        }
        let holder = match (hd, hl) {
            (Some(diameter), Some(length)) => Some(Holder { diameter, length }),
            (None, None) => None,
            _ => {
                let f = if hd.is_none() {
                    ToolField::HolderDiameter
                } else {
                    ToolField::HolderLength
                };
                errors.entry(f).or_insert_with(|| tr("tools-error-holder"));
                None
            }
        };
        let number_text = self.number.trim();
        let tool_number = if number_text.is_empty() {
            0
        } else {
            number_text.parse::<u32>().unwrap_or_else(|_| {
                errors.insert(ToolField::Number, tr("tools-error-t-number"));
                0
            })
        };
        let mut presets = Vec::new();
        for (i, p) in self.presets.iter().enumerate() {
            let t = |f: PresetField| p.texts.get(&f).map_or("", String::as_str);
            let mut num = |f: PresetField| match number(t(f)) {
                Ok(v) => v,
                Err(e) => {
                    errors.insert(ToolField::Preset(i, f), e);
                    None
                }
            };
            let (rpm, feed, plunge) = (
                num(PresetField::Rpm),
                num(PresetField::Feed),
                num(PresetField::Plunge),
            );
            let (stepover, stepover_rough, step_down, optimal_load) = (
                num(PresetField::Stepover),
                num(PresetField::StepoverRough),
                num(PresetField::StepDown),
                num(PresetField::OptimalLoad),
            );
            let material = t(PresetField::Material).trim().to_owned();
            if material.is_empty() {
                errors.insert(
                    ToolField::Preset(i, PresetField::Material),
                    tr("tools-error-material"),
                );
            }
            presets.push(Preset {
                material,
                rpm,
                feed,
                plunge,
                stepover,
                stepover_rough,
                step_down,
                optimal_load,
            });
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Tool {
            id: base.id.clone(),
            name: self.name.trim().to_owned(),
            number: tool_number,
            shape: self.shape,
            diameter: diameter.unwrap_or_default(),
            corner_radius,
            flute_length,
            centre_cutting: self.centre_cutting,
            half_angle_deg,
            tip_diameter,
            point_angle_deg,
            pitch,
            overall_length,
            shank_diameter,
            holder,
            names: base.names.clone(),
            presets,
        })
    }
}

/// Why a save did not happen.
#[derive(Clone, PartialEq, Debug)]
pub enum SaveError {
    /// A built-in library.
    ReadOnly,
    /// Fields are wrong; their errors show under them.
    Invalid(Errors),
    /// The file has another tool than the one that was opened (#154).
    Changed,
    /// The file could not be read, written or read back (text for the user).
    Failed(String),
}

impl SaveError {
    pub fn text(&self) -> String {
        match self {
            SaveError::ReadOnly => tr("tools-read-only"),
            SaveError::Invalid(_) => tr("tools-save-invalid"),
            SaveError::Changed => tr("tools-save-changed"),
            SaveError::Failed(why) => tr_args("tools-save-failed", &[("reason", why)]),
        }
    }
}

/// The tool being looked at or edited.
#[derive(Clone, Debug)]
pub struct ToolEditor {
    /// The library's key, and the tool's id.
    pub library: String,
    pub tool: String,
    /// The library file; `None` for a built-in library.
    pub file: Option<PathBuf>,
    pub form: ToolForm,
    saved: ToolForm,
    /// The tool as the library has it: it gives the id and the keys the form
    /// does not show.
    base: Tool,
    /// The last save found that the file has changed: the window offers to
    /// load the new values.
    pub changed: bool,
    history: History<ToolForm, ToolField>,
    /// Set for a tool of a built-in library that can be changed (#226).
    pub built_in: Option<Opened>,
}

impl ToolEditor {
    /// The editor of tool `tool` of the library `row`, read from `entries`;
    /// `None` when there is no such tool.
    pub fn open(row: &LibraryRow, tool: &str, entries: &[ToolEntry]) -> Option<ToolEditor> {
        let lib = &entries.iter().find(|e| e.source == row.key)?.lib;
        let t = lib.tool(tool)?;
        let form = ToolForm::of(t);
        Some(ToolEditor {
            library: row.key.clone(),
            tool: tool.to_owned(),
            file: row.file.clone().filter(|_| row.editable()),
            saved: form.clone(),
            form,
            base: t.clone(),
            changed: false,
            history: History::default(),
            built_in: None,
        })
    }

    pub fn read_only(&self) -> bool {
        self.file.is_none() && self.built_in.is_none()
    }

    /// Drops the changes made here and not saved.
    pub fn discard_changes(&mut self) {
        self.form = self.saved.clone();
        self.history = History::default();
        self.changed = false;
    }

    /// What a save writes to.
    fn target(&self) -> Option<Target> {
        match &self.built_in {
            Some(o) => Some(o.target.clone()),
            None => self.file.clone().map(Target::File),
        }
    }

    /// Changes the form; changes typed in one text field one after another
    /// are one undo step.
    pub fn edit(&mut self, field: ToolField, change: impl FnOnce(&mut ToolForm)) {
        if self.read_only() {
            return;
        }
        self.history
            .edit(&mut self.form, field, field.is_text(), change);
    }

    pub fn end_typing(&mut self) {
        self.history.end_typing();
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        self.history.undo(&mut self.form);
    }

    pub fn redo(&mut self) {
        self.history.redo(&mut self.form);
    }

    pub fn is_dirty(&self) -> bool {
        self.form != self.saved
    }

    pub fn errors(&self) -> Errors {
        self.form.tool(&self.base).err().unwrap_or_default()
    }

    /// Shows the tool as its file has it now, without the changes made here.
    pub fn reload(&mut self) -> Result<(), SaveError> {
        let target = self.target().ok_or(SaveError::ReadOnly)?;
        let text = target.read().map_err(SaveError::Failed)?;
        let lib = ToolLibrary::parse(&text).map_err(SaveError::Failed)?.0;
        let t = lib
            .tool(&self.tool)
            .ok_or_else(|| SaveError::Failed(tr("tools-gone")))?;
        self.form = ToolForm::of(t);
        self.saved = self.form.clone();
        self.base = t.clone();
        self.changed = false;
        self.history = History::default();
        if let Some(o) = self.built_in.as_mut() {
            o.text = text;
        }
        Ok(())
    }

    /// Writes the form into the library's file, if the file still has the
    /// tool that was opened: the library can be behind its file (#154).
    pub fn save(&mut self) -> Result<PathBuf, SaveError> {
        let Some(target) = self.target() else {
            return Err(SaveError::ReadOnly);
        };
        let tool = self.form.tool(&self.base).map_err(SaveError::Invalid)?;
        let fail = |e: &dyn std::fmt::Display| SaveError::Failed(e.to_string());
        let text = target.read().map_err(SaveError::Failed)?;
        let now = ToolLibrary::parse(&text).map_err(|e| fail(&e))?.0;
        self.changed = now.tool(&tool.id).is_some_and(|t| *t != self.base);
        if self.changed {
            return Err(SaveError::Changed);
        }
        let new = tool_file::write_tool(&text, &tool).map_err(|e| fail(&e))?;
        // The library must read what is written.
        let read = ToolLibrary::parse(&new).map_err(|e| fail(&e))?.0;
        target.write(&text, &new).map_err(|e| match e {
            WriteError::Changed => {
                self.changed = true;
                SaveError::Changed
            }
            WriteError::Failed(why) => SaveError::Failed(why),
        })?;
        if let Some(o) = self.built_in.as_mut() {
            o.text = new;
        }
        self.saved = self.form.clone();
        self.base = read.tool(&tool.id).cloned().unwrap_or(tool);
        self.history.end_typing();
        Ok(target.path().to_path_buf())
    }
}

/// The text of a library's file; for a built-in library, the changed file or
/// the embedded one.
fn library_text(from: &LibraryRow) -> Result<String, String> {
    match (&from.file, &from.changed) {
        (Some(f), _) => std::fs::read_to_string(f).map_err(|e| e.to_string()),
        (None, Some(c)) => Ok(c.text.clone()),
        (None, None) => BUILTIN_TOOLS
            .iter()
            .find(|(id, _)| *id == from.id)
            .map(|(_, t)| (*t).to_owned())
            .ok_or_else(|| from.id.clone()),
    }
}

/// Where a copy of `from` can go.
pub fn destinations(from: &LibraryRow) -> Vec<Destination> {
    destinations_from(from.layer)
}

/// The one command the Tools window's copy buttons and menus share: a copy
/// of `from` in the folder `to` names. `user` is the user folder, if there is
/// one.
pub fn copy_in(
    from: &LibraryRow,
    rows: &[LibraryRow],
    to: Destination,
    project: &Path,
    user: Option<&Path>,
) -> Result<Made, String> {
    match (to, user) {
        (Destination::Project, _) => copy_to(from, rows, project),
        (Destination::User, Some(u)) => copy_to(from, rows, u),
        (Destination::User, None) => Err(tr("machines-no-user-folder")),
    }
}

/// Writes a copy of `from` in `dir/tools/`. The id is `user/<name>-copy`
/// (then `-copy-2`, …), free among `rows` and as a file.
fn copy_to(from: &LibraryRow, rows: &[LibraryRow], dir: &Path) -> Result<Made, String> {
    let last = from.id.rsplit('/').next().unwrap_or(&from.id);
    let base = format!("{}-copy", slug(last));
    let folder = dir.join("tools");
    let (id, file) = (1..)
        .map(|n| {
            let word = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            (format!("user/{word}"), folder.join(format!("{word}.toml")))
        })
        .find(|(id, f)| !rows.iter().any(|r| &r.id == id) && !f.exists())
        .expect("a free name");
    let name = tr_args("tools-copy-name", &[("name", &from.name)]);
    let text = tool_file::copy_library(&library_text(from)?, &id, &name)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
        .map_err(|e| e.to_string())?;
    Ok(Made { id, file })
}

/// A new tool for a library: a 6 mm flat end mill with a free id.
fn new_tool(taken: &[Tool]) -> Tool {
    let id = (1..)
        .map(|n| {
            if n == 1 {
                "new-tool".to_owned()
            } else {
                format!("new-tool-{n}")
            }
        })
        .find(|id| !taken.iter().any(|t| &t.id == id))
        .expect("a free id");
    let next = taken.iter().map(|t| t.number).max().unwrap_or(0) + 1;
    Tool {
        id,
        name: tr("tools-new-tool-name"),
        number: next,
        shape: ToolShape::Flat,
        diameter: 6.0,
        corner_radius: None,
        flute_length: None,
        centre_cutting: true,
        half_angle_deg: None,
        tip_diameter: None,
        point_angle_deg: None,
        pitch: None,
        overall_length: None,
        shank_diameter: None,
        holder: None,
        names: BTreeMap::new(),
        presets: Vec::new(),
    }
}

/// The file of an editable library, or why it cannot be changed.
fn editable_file(row: &LibraryRow) -> Result<&PathBuf, String> {
    row.file
        .as_ref()
        .filter(|_| row.editable())
        .ok_or_else(|| tr("tools-read-only"))
}

/// Adds a new tool to the library `row`; returns its id.
pub fn add_tool(row: &LibraryRow) -> Result<String, String> {
    add_tool_to(&Target::File(editable_file(row)?.clone()))
}

/// Adds a new tool to the library at `target`; returns its id.
pub fn add_tool_to(target: &Target) -> Result<String, String> {
    let text = target.read()?;
    // From the file: the row is behind while a job runs (#131).
    let tool = new_tool(&ToolLibrary::parse(&text)?.0.tools);
    let new = tool_file::add_tool(&text, &tool)?;
    write_library(target, &text, &new)?;
    Ok(tool.id)
}

/// Removes tool `id` from the library `row`.
pub fn delete_tool(row: &LibraryRow, id: &str) -> Result<(), String> {
    delete_tool_from(&Target::File(editable_file(row)?.clone()), id)
}

/// Removes tool `id` from the library at `target`.
pub fn delete_tool_from(target: &Target, id: &str) -> Result<(), String> {
    let text = target.read()?;
    let new = tool_file::remove_tool(&text, id)?;
    write_library(target, &text, &new)
}

/// Writes `new` if it is a library.
fn write_library(target: &Target, before: &str, new: &str) -> Result<(), String> {
    ToolLibrary::parse(new)?;
    target.write(before, new).map_err(|e| match e {
        WriteError::Changed => tr("built-in-changed-outside"),
        WriteError::Failed(why) => why,
    })
}

/// What is shown: a library, or one of its tools.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Selected {
    pub library: String,
    pub tool: Option<String>,
}

/// What waits for "Discard changes?".
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Pending {
    Select(Selected),
    Close,
}

/// The state of the window.
#[derive(Clone, Debug, Default)]
pub struct ToolsWindow {
    pub open: bool,
    pub selected: Option<Selected>,
    pub editor: Option<ToolEditor>,
    /// Select the library of this file, once the library has read it.
    pub select_file: Option<PathBuf>,
    /// Select this tool, once the library has read it.
    pub select_tool: Option<Selected>,
    /// A choice that would drop unsaved changes.
    pub confirm: Option<Pending>,
    /// Waiting for "Delete this tool?": the library's key and the tool.
    pub delete: Option<Selected>,
    /// The result of the last save, copy, add or delete: `(is error, text)`.
    pub note: Option<(bool, String)>,
}

impl ToolsWindow {
    pub fn show(&mut self) {
        self.open = true;
    }

    /// Once per frame: follows pending selections, and opens the editor of
    /// the selected tool.
    pub fn sync(&mut self, rows: &[LibraryRow], entries: &[ToolEntry], built_ins: &BuiltIns) {
        if let Some(f) = &self.select_file
            && let Some(row) = rows
                .iter()
                .find(|r| r.file.as_deref().is_some_and(|x| same_file(x, f)))
        {
            let sel = Selected {
                library: row.key.clone(),
                tool: None,
            };
            self.select_file = None;
            self.follow(sel);
        }
        if let Some(s) = &self.select_tool
            && rows.iter().any(|r| {
                r.key == s.library && r.tools.iter().any(|t| Some(&t.id) == s.tool.as_ref())
            })
        {
            let sel = self.select_tool.take().expect("checked");
            self.follow(sel);
        }
        if self.selected.is_none() {
            self.selected = rows.first().map(|r| Selected {
                library: r.key.clone(),
                tool: None,
            });
        }
        let Some(sel) = self.selected.clone() else {
            self.editor = None;
            return;
        };
        let Some(row) = rows.iter().find(|r| r.key == sel.library) else {
            // The file went away.
            self.selected = None;
            self.editor = None;
            return;
        };
        let Some(tool) = sel.tool else {
            self.editor = None;
            return;
        };
        if !row.tools.iter().any(|t| t.id == tool) {
            // The tool went away: show its library.
            if self.select_tool.is_none() {
                self.selected = Some(Selected {
                    library: sel.library,
                    tool: None,
                });
            }
            self.editor = None;
            return;
        }
        let builtin = row.layer == LayerKind::BuiltIn;
        let file = builtin.then(|| built_ins.file(&row.id)).flatten();
        // A form without changes follows a file that says something new.
        if let Some(e) = &self.editor
            && let Some(o) = &e.built_in
            && let Some(f) = file
            && o.follows(f.text())
            && !e.is_dirty()
        {
            self.editor = None;
        }
        match &self.editor {
            Some(e) if e.library == sel.library && e.tool == tool => {}
            _ => {
                self.editor = ToolEditor::open(row, &tool, entries);
                if let (Some(e), Some(f)) = (self.editor.as_mut(), file) {
                    let target = built_ins.target(&row.id);
                    e.built_in = target.map(|t| Opened::new(t, f.text()));
                }
            }
        }
        // What the snapshot says now, to tell the next change from it.
        if let (Some(o), Some(f)) = (self.editor.as_mut().and_then(|e| e.built_in.as_mut()), file) {
            o.seen = f.text().to_owned();
        }
    }

    /// Shows `sel`, keeping the note that says what was just made.
    fn follow(&mut self, sel: Selected) {
        let note = self.note.take();
        self.request(sel);
        self.note = self.note.take().or(note);
    }

    fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(ToolEditor::is_dirty)
    }

    fn request(&mut self, sel: Selected) {
        if self.selected.as_ref() == Some(&sel) {
            return;
        }
        if self.dirty() {
            self.confirm = Some(Pending::Select(sel));
        } else {
            self.go(sel);
        }
    }

    fn go(&mut self, sel: Selected) {
        self.selected = Some(sel);
        self.editor = None;
        self.delete = None;
        self.note = None;
    }

    /// The user chose another library or tool.
    pub fn select(&mut self, library: &str, tool: Option<&str>) {
        self.request(Selected {
            library: library.to_owned(),
            tool: tool.map(str::to_owned),
        });
    }

    pub fn close(&mut self) {
        if self.dirty() {
            self.confirm = Some(Pending::Close);
        } else {
            self.shut();
        }
    }

    fn shut(&mut self) {
        self.open = false;
        self.editor = None;
        self.confirm = None;
        self.delete = None;
        self.note = None;
    }

    /// "Discard changes": does what waited.
    pub fn discard(&mut self) {
        match self.confirm.take() {
            Some(Pending::Select(sel)) => self.go(sel),
            Some(Pending::Close) => self.shut(),
            None => {}
        }
    }

    pub fn keep_editing(&mut self) {
        self.confirm = None;
    }
}

#[cfg(test)]
mod tests;
