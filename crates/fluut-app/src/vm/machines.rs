// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Machines window (spec 02 §2.3): the machines of the library, which
//! Setups use each, and the form that edits a machine of the project's
//! `machines/` folder. No `egui` here.
//!
//! - A built-in machine is changed in its file in the user folder (#226),
//!   when there is one that can be written to. **New machine from…** writes a
//!   new file in `machines/`: a built-in machine is extended (`extends`), a
//!   project machine is copied, comments and all.
//! - The form holds the text of each field, so a wrong entry stays on
//!   screen with its error under it. Lengths and feeds are in the project's
//!   unit and accept the inspector's entries (`48in`, `2*3000`).
//! - Undo and redo step through the form's changes; typing in one field is
//!   one step. They are the window's own: saving writes the file and is not
//!   a step of the project's undo, and the window's history survives a
//!   save, so an undone change is written by the next save.
//! - The **Post options** part is built from the option table of the
//!   machine's default post ([`options`], #111): a new option in a post
//!   needs no code here.
//! - Saving keeps the file's comments (`fluut_model::machine_file`), checks
//!   that the library reads the new file, and writes it in one rename.

use super::built_in::{BuiltIns, Opened, Target, WriteError};
use super::fmt_num;
use super::inspector::num_text;
use crate::posts::PostChoice;
use crate::text::{data, tr, tr_args};
use crate::vm::entry::{EntryUnit, evaluate};
use fluut_model::FieldKind;
use fluut_model::defs::{Def, DefRef, MemStore, Version, VersionReq};
use fluut_model::library::{Entry, LayerKind};
use fluut_model::machine::{
    ChangerKind, Direction, Machine, OptionOverride, RotaryAxis, ToolChangeStyle, TouchPlate,
    ZProbe,
};
use fluut_model::machine_file::{self, MachineSpec};
use fluut_model::project::{DisplayUnit, Project};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod options;

use options::OptionEntry;

/// One machine of the list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MachineRow {
    /// Where it came from: the built-in name or the file path. Unique.
    pub key: String,
    pub id: String,
    pub version: String,
    /// `id@major`, as the project names it.
    pub reference: String,
    /// Its name, or its id when it has none.
    pub name: String,
    pub builtin: bool,
    /// The folder it is in: built-in, the user folder or the project.
    pub layer: LayerKind,
    /// A machine of a higher layer has the same id and version, so projects
    /// use that one (project, then user, then built-in).
    pub overridden: bool,
    /// The file, for a project machine.
    pub file: Option<PathBuf>,
    /// "The project" when it is the project's machine, which every Setup
    /// uses (#95); else empty.
    pub used_by: Vec<String>,
    pub rotary: bool,
    /// Why the machine does not resolve, if it does not.
    pub problem: Option<String>,
}

/// The machines of `layer` and the layers below it (higher layers win on equal
/// versions): what a machine of
/// `layer` is read against, even when a higher layer replaces it for the
/// project.
pub(crate) fn store_upto(defs: &[Entry], layer: LayerKind) -> MemStore {
    let mut v: Vec<&Entry> = defs.iter().filter(|e| e.layer <= layer).collect();
    v.sort_by_key(|e| e.layer);
    let mut s = MemStore::new();
    for e in v {
        s.insert_arc(e.def.clone());
    }
    s
}

/// The entry `r` resolves to, as the library finds it.
fn find<'a>(defs: &'a [Entry], r: &DefRef) -> Option<&'a Entry> {
    defs.iter()
        .filter(|e| e.def.id == r.id && r.version.matches(e.def.version))
        .max_by_key(|e| (e.def.version, e.layer))
}

pub(crate) fn exact(id: &str, v: Version) -> DefRef {
    DefRef {
        id: id.to_owned(),
        version: VersionReq::Exact(v),
    }
}

/// The unit shown beside a field of `kind`.
pub fn unit_label(kind: FieldKind, unit: DisplayUnit) -> &'static str {
    let e = EntryUnit::of(kind, unit);
    fluut_i18n::unit_symbol(e.dim, crate::vm::entry::length_unit(unit))
}

/// The rows: built-in machines first, then the project's, each by id.
pub fn rows(defs: &[Entry], project: &Project) -> Vec<MachineRow> {
    let of_project = DefRef::parse(&project.machine)
        .ok()
        .and_then(|m| find(defs, &m));
    let mut v: Vec<&Entry> = defs.iter().collect();
    v.sort_by(|a, b| (a.layer, &a.def.id, a.def.version).cmp(&(b.layer, &b.def.id, b.def.version)));
    v.into_iter()
        .map(|e| {
            let resolved =
                Machine::resolve(&store_upto(defs, e.layer), &exact(&e.def.id, e.def.version));
            let name = match &resolved {
                Ok(m) if !m.fields.name.is_empty() => m.fields.name.clone(),
                _ => e.def.id.clone(),
            };
            let builtin = e.layer == LayerKind::BuiltIn;
            MachineRow {
                key: e.source.clone(),
                id: e.def.id.clone(),
                version: e.def.version.to_string(),
                reference: format!("{}@{}", e.def.id, e.def.version.major),
                name: data(name),
                builtin,
                layer: e.layer,
                overridden: defs.iter().any(|o| {
                    o.layer > e.layer && o.def.id == e.def.id && o.def.version == e.def.version
                }),
                file: (!builtin).then(|| PathBuf::from(&e.source)),
                used_by: of_project
                    .filter(|m| m.source == e.source)
                    .map(|_| tr("machines-used-by-project"))
                    .into_iter()
                    .collect(),
                rotary: resolved.as_ref().is_ok_and(Machine::has_rotary),
                problem: resolved
                    .err()
                    .map(|err| tr_args("machines-problem", &[("reason", &err.to_string())])),
            }
        })
        .collect()
}

/// A part of a rotary axis.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum AxisField {
    Name,
    ParallelTo,
    /// X, Y or Z of the centre.
    Centre(usize),
    Continuous,
    /// Turn the axis back after a toolpath that wound it up (#120).
    Unwind,
    /// The lower or upper limit.
    Limit(usize),
    Direction,
    Clamp,
    Unclamp,
    /// The highest speed of the axis (#118).
    MaxRpm,
}

/// A field of the form: what its error, its help and its undo step are
/// keyed by.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Field {
    Id,
    Name,
    Post,
    /// Axis (X, Y, Z) and end (min, max).
    Travel(usize, usize),
    /// Min or max.
    Rpm(usize),
    MaxCut,
    MaxRapid,
    Changer,
    Slots,
    /// The tool change style (#80).
    Style,
    /// The Z re-probe of a pause.
    Reprobe,
    /// How the re-probe sets Z: a stop or the touch plate.
    ZProbe,
    /// The touch plate: X, Y, thickness, probe feed, maximum depth.
    Plate(usize),
    /// The machine is homed before each program (#172).
    Homed,
    /// Retract and park at the end of each program.
    ParkAtEnd,
    Axis(usize, AxisField),
    /// Adding or removing an axis.
    Axes,
    /// An option of the default post, by its place in
    /// [`MachineEditor::options`]. Its label and help are the post's.
    Option(usize),
}

impl Field {
    /// Typing changes a text field one character at a time; those changes
    /// make one undo step.
    fn is_text(self) -> bool {
        !matches!(
            self,
            Field::Post
                | Field::Changer
                | Field::Style
                | Field::Reprobe
                | Field::ZProbe
                | Field::Homed
                | Field::ParkAtEnd
                | Field::Axes
                | Field::Axis(
                    _,
                    AxisField::ParallelTo
                        | AxisField::Continuous
                        | AxisField::Unwind
                        | AxisField::Direction
                )
        )
    }

    /// The message of the field's label.
    pub fn label_id(self) -> &'static str {
        match self {
            Field::Id => "machines-field-id",
            Field::Name => "machines-field-name",
            Field::Post => "machines-field-post",
            Field::Travel(0, _) => "machines-field-travel-x",
            Field::Travel(1, _) => "machines-field-travel-y",
            Field::Travel(..) => "machines-field-travel-z",
            Field::Rpm(_) => "machines-field-rpm",
            Field::MaxCut => "machines-field-max-cut",
            Field::MaxRapid => "machines-field-max-rapid",
            Field::Changer => "machines-field-changer",
            Field::Slots => "machines-field-slots",
            Field::Style => "machines-field-style",
            Field::Reprobe => "machines-field-reprobe",
            Field::ZProbe => "machines-field-z-probe",
            Field::Plate(0 | 1) => "machines-field-plate-position",
            Field::Plate(2) => "machines-field-plate-thickness",
            Field::Plate(3) => "machines-field-probe-feed",
            Field::Plate(_) => "machines-field-probe-depth",
            Field::Homed => "machines-field-homed",
            Field::ParkAtEnd => "machines-field-park-at-end",
            Field::Axes => "machines-field-axes",
            Field::Option(_) => "machines-group-options",
            Field::Axis(_, a) => match a {
                AxisField::Name => "machines-field-axis-name",
                AxisField::ParallelTo => "machines-field-axis-parallel",
                AxisField::Centre(_) => "machines-field-axis-centre",
                AxisField::Continuous => "machines-field-axis-continuous",
                AxisField::Unwind => "machines-field-axis-unwind",
                AxisField::Limit(_) => "machines-field-axis-limits",
                AxisField::Direction => "machines-field-axis-direction",
                AxisField::Clamp => "machines-field-axis-clamp",
                AxisField::Unclamp => "machines-field-axis-unclamp",
                AxisField::MaxRpm => "machines-field-axis-max-rpm",
            },
        }
    }

    /// The message of the field's help, for the (i) beside it.
    pub fn help_id(self) -> &'static str {
        match self {
            Field::Id => "machines-help-id",
            Field::Name => "machines-help-name",
            Field::Post => "machines-help-post",
            Field::Travel(..) => "machines-help-travel",
            Field::Rpm(_) => "machines-help-rpm",
            Field::MaxCut => "machines-help-max-cut",
            Field::MaxRapid => "machines-help-max-rapid",
            Field::Changer => "machines-help-changer",
            Field::Slots => "machines-help-slots",
            Field::Style => "machines-help-style",
            Field::Reprobe => "machines-help-reprobe",
            Field::ZProbe => "machines-help-z-probe",
            Field::Plate(0 | 1) => "machines-help-plate-position",
            Field::Plate(2) => "machines-help-plate-thickness",
            Field::Plate(3) => "machines-help-probe-feed",
            Field::Plate(_) => "machines-help-probe-depth",
            Field::Homed => "machines-help-homed",
            Field::ParkAtEnd => "machines-help-park-at-end",
            Field::Axes => "machines-help-axes",
            Field::Option(_) => "machines-help-options",
            Field::Axis(_, a) => match a {
                AxisField::Name => "machines-help-axis-name",
                AxisField::ParallelTo => "machines-help-axis-parallel",
                AxisField::Centre(_) => "machines-help-axis-centre",
                AxisField::Continuous => "machines-help-axis-continuous",
                AxisField::Unwind => "machines-help-axis-unwind",
                AxisField::Limit(_) => "machines-help-axis-limits",
                AxisField::Direction => "machines-help-axis-direction",
                AxisField::Clamp => "machines-help-axis-clamp",
                AxisField::Unclamp => "machines-help-axis-unclamp",
                AxisField::MaxRpm => "machines-help-axis-max-rpm",
            },
        }
    }
}

/// A rotary axis as typed.
#[derive(Clone, PartialEq, Debug)]
pub struct AxisForm {
    pub name: String,
    /// `X` or `Y`.
    pub parallel_to: String,
    /// Where the axis stands, X, Y and Z; empty where it is not known.
    pub centre: [String; 3],
    pub continuous: bool,
    /// Turn the axis back after a toolpath that wound it up (#120).
    pub unwind: bool,
    pub limits: [String; 2],
    pub direction: Direction,
    pub clamp: String,
    pub unclamp: String,
    /// The highest speed, rev/min; empty for none.
    pub max_rpm: String,
}

/// The form as typed: text for the entries, values for the choices.
#[derive(Clone, PartialEq, Debug)]
pub struct MachineForm {
    pub id: String,
    pub name: String,
    /// Post reference; empty for none.
    pub post: String,
    pub travel: [[String; 2]; 3],
    pub rpm: [String; 2],
    pub max_cut: String,
    pub max_rapid: String,
    pub changer: ChangerKind,
    pub slots: String,
    /// How tools are changed (#80).
    pub style: ToolChangeStyle,
    pub reprobe_z: bool,
    pub z_probe: ZProbe,
    /// The touch plate as typed: X, Y, thickness, probe feed, maximum
    /// depth.
    pub plate: [String; 5],
    /// The machine is homed before each program. A tool changer needs it
    /// ([`MachineForm::is_homed`]).
    pub homed: bool,
    pub park_at_end: bool,
    pub axes: Vec<AxisForm>,
    /// The values given to post options, by name; one that is not here has
    /// the post's default. Values the post does not declare are here too.
    pub options: BTreeMap<String, OptionEntry>,
}

/// Errors by field, for display under each.
pub type Errors = BTreeMap<Field, String>;

/// The message of a tool change style's name (#80).
pub fn style_label_id(s: ToolChangeStyle) -> &'static str {
    match s {
        ToolChangeStyle::OneFilePerTool => "machines-style-one-file-per-tool",
        ToolChangeStyle::Pause => "machines-style-pause",
        ToolChangeStyle::M6TouchOff => "machines-style-m6-touch-off",
        ToolChangeStyle::M6ToolTable => "machines-style-m6-tool-table",
    }
}

/// The message of a re-probe's name.
pub fn z_probe_label_id(z: ZProbe) -> &'static str {
    match z {
        ZProbe::Prompt => "machines-z-probe-prompt",
        ZProbe::TouchPlate => "machines-z-probe-touch-plate",
    }
}

/// The unit of each touch plate value.
const PLATE_KINDS: [FieldKind; 5] = [
    FieldKind::Length,
    FieldKind::Length,
    FieldKind::Length,
    FieldKind::Feed,
    FieldKind::Length,
];

/// What the machine's default post says about the tool change setting.
#[derive(Clone, PartialEq, Debug)]
pub struct StyleChoices {
    /// The styles to offer.
    pub offered: Vec<ToolChangeStyle>,
    /// Shown beside the setting with an M6 style.
    pub m6_note: String,
    /// The post has a tool length offset: the re-probe of a pause can be
    /// turned off.
    pub length_offset: bool,
    /// The post has a probing cycle for the touch plate.
    pub probe: bool,
    /// The post is in the library. Without one (no post, or one that is
    /// gone), every style is offered: the post is chosen when posting,
    /// which refuses a style it cannot write.
    pub known: bool,
}

fn unit_of(kind: FieldKind, unit: DisplayUnit) -> EntryUnit {
    EntryUnit::of(kind, unit)
}

fn shown(v: Option<f64>, kind: FieldKind, unit: DisplayUnit) -> String {
    v.map_or_else(String::new, |v| num_text(v, kind, unit))
}

fn pair_text(v: Option<[f64; 2]>, kind: FieldKind, unit: DisplayUnit) -> [String; 2] {
    [
        shown(v.map(|p| p[0]), kind, unit),
        shown(v.map(|p| p[1]), kind, unit),
    ]
}

impl AxisForm {
    fn of(a: &RotaryAxis, unit: DisplayUnit) -> AxisForm {
        AxisForm {
            name: a.name.clone(),
            parallel_to: a.parallel_to.to_ascii_uppercase(),
            centre: a.centre.map(|v| shown(v, FieldKind::Length, unit)),
            continuous: a.continuous,
            unwind: a.unwind,
            limits: match a.limits_deg.as_slice() {
                [lo, hi] => [fmt_num(*lo), fmt_num(*hi)],
                _ => [String::new(), String::new()],
            },
            direction: a.direction,
            clamp: a.clamp.clone().unwrap_or_default(),
            unclamp: a.unclamp.clone().unwrap_or_default(),
            max_rpm: shown(a.max_rpm, FieldKind::Speed, unit),
        }
    }

    /// A new axis named `name`, along X; where it stands is not known.
    fn new(name: &str) -> AxisForm {
        AxisForm {
            name: name.to_owned(),
            parallel_to: "X".to_owned(),
            centre: Default::default(),
            continuous: true,
            unwind: false,
            limits: [String::new(), String::new()],
            direction: Direction::RightHand,
            clamp: String::new(),
            unclamp: String::new(),
            max_rpm: String::new(),
        }
    }

    /// The coordinates that say where the axis stands: those across it. The
    /// one along it says nothing, as the axis is a line.
    pub fn across(&self) -> [usize; 2] {
        match self.parallel_to.as_str() {
            "Y" => [0, 2],
            _ => [1, 2],
        }
    }
}

/// Reads one number; `None` for an empty field.
fn read(
    text: &str,
    kind: FieldKind,
    unit: DisplayUnit,
    field: Field,
    errs: &mut Errors,
) -> Option<f64> {
    if text.trim().is_empty() {
        return None;
    }
    match evaluate(text, unit_of(kind, unit), None) {
        Ok(v) => Some(v),
        Err(_) => {
            errs.insert(field, tr("machines-error-number"));
            None
        }
    }
}

/// Reads a `[min, max]` pair: both empty is `None`, one empty is an error.
/// `equal`: min may equal max.
fn read_pair(
    text: &[String; 2],
    kind: FieldKind,
    unit: DisplayUnit,
    field: impl Fn(usize) -> Field,
    equal: bool,
    errs: &mut Errors,
) -> Option<[f64; 2]> {
    let blank = |i: usize| text[i].trim().is_empty();
    if blank(0) && blank(1) {
        return None;
    }
    for i in 0..2 {
        if blank(i) {
            errs.insert(field(i), tr("machines-error-both"));
        }
    }
    let lo = read(&text[0], kind, unit, field(0), errs);
    let hi = read(&text[1], kind, unit, field(1), errs);
    let (lo, hi) = (lo?, hi?);
    let ordered = if equal { lo <= hi } else { lo < hi };
    if !ordered {
        let id = if equal {
            "machines-error-below-min"
        } else {
            "machines-error-not-above-min"
        };
        errs.insert(field(1), tr(id));
        return None;
    }
    Some([lo, hi])
}

/// Why `id` cannot be a machine id, if it cannot.
fn id_problem(id: &str, taken: &[String]) -> Option<String> {
    let ok_char = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
    if id.is_empty() {
        Some(tr("machines-error-id-empty"))
    } else if !id.chars().all(ok_char) || id.starts_with('/') || id.ends_with('/') {
        Some(tr("machines-error-id-chars"))
    } else if id.starts_with("fluut/") {
        Some(tr("machines-error-id-reserved"))
    } else if taken.iter().any(|t| t == id) {
        Some(tr("machines-error-id-taken"))
    } else {
        None
    }
}

impl MachineForm {
    /// The form of `spec`, in the project unit.
    pub fn of(spec: &MachineSpec, unit: DisplayUnit) -> MachineForm {
        let len = FieldKind::Length;
        MachineForm {
            id: spec.id.clone(),
            name: spec.name.clone(),
            post: spec.post.clone().unwrap_or_default(),
            travel: spec.travel.map(|t| pair_text(t, len, unit)),
            rpm: pair_text(spec.rpm, FieldKind::Speed, unit),
            max_cut: shown(spec.max_cut, FieldKind::Feed, unit),
            max_rapid: shown(spec.max_rapid, FieldKind::Feed, unit),
            changer: spec.changer,
            slots: spec.slots.map_or_else(String::new, |n| n.to_string()),
            style: spec.style,
            reprobe_z: spec.reprobe_z,
            z_probe: spec.z_probe,
            plate: {
                let p = spec.touch_plate;
                let v = [
                    p.map(|p| p.position[0]),
                    p.map(|p| p.position[1]),
                    p.map(|p| p.thickness),
                    p.map(|p| p.probe_feed),
                    p.map(|p| p.max_depth),
                ];
                std::array::from_fn(|i| shown(v[i], PLATE_KINDS[i], unit))
            },
            homed: spec.homed,
            park_at_end: spec.park_at_end,
            axes: spec.rotary.iter().map(|a| AxisForm::of(a, unit)).collect(),
            options: spec
                .options
                .iter()
                .map(|(n, v)| (n.clone(), OptionEntry::Stored(v.clone())))
                .collect(),
        }
    }

    /// Programs may move in machine coordinates: as
    /// `MachineFields::is_homed`, for the form.
    pub fn is_homed(&self) -> bool {
        self.homed || self.changer == ChangerKind::Atc
    }

    /// The machine's default post, if the library has it.
    pub fn post_in<'a>(&self, posts: &'a [PostChoice]) -> Option<&'a PostChoice> {
        let id = self.post.split('@').next().unwrap_or_default();
        posts.iter().find(|p| !id.is_empty() && p.id == id)
    }

    /// The tool change styles the machine's default post can write.
    pub fn style_choices(&self, posts: &[PostChoice]) -> StyleChoices {
        match self.post_in(posts) {
            Some(p) => StyleChoices {
                offered: p.styles.clone(),
                m6_note: p.m6_note.clone(),
                length_offset: p.length_offset,
                probe: p.probe,
                known: true,
            },
            None => StyleChoices {
                offered: ToolChangeStyle::ALL.to_vec(),
                m6_note: String::new(),
                length_offset: true,
                probe: true,
                known: false,
            },
        }
    }

    /// Why the chosen style will not post with the machine's default post,
    /// if it will not.
    pub fn style_problem(&self, posts: &[PostChoice]) -> Option<String> {
        let s = self.style;
        let c = self.style_choices(posts);
        (c.known && !c.offered.contains(&s)).then(|| {
            tr_args(
                "machines-style-not-offered",
                &[("post", &self.post), ("style", &tr(style_label_id(s)))],
            )
        })
    }

    /// The text of a text field; `None` for a choice or a missing axis.
    pub fn text(&self, f: Field) -> Option<&str> {
        let a = |i: usize| self.axes.get(i);
        Some(match f {
            Field::Id => &self.id,
            Field::Name => &self.name,
            Field::Travel(x, i) => self.travel.get(x)?.get(i)?,
            Field::Rpm(i) => self.rpm.get(i)?,
            Field::MaxCut => &self.max_cut,
            Field::MaxRapid => &self.max_rapid,
            Field::Slots => &self.slots,
            Field::Plate(i) => self.plate.get(i)?,
            Field::Axis(i, AxisField::Name) => &a(i)?.name,
            Field::Axis(i, AxisField::Centre(k)) => a(i)?.centre.get(k)?,
            Field::Axis(i, AxisField::Limit(k)) => a(i)?.limits.get(k)?,
            Field::Axis(i, AxisField::Clamp) => &a(i)?.clamp,
            Field::Axis(i, AxisField::Unclamp) => &a(i)?.unclamp,
            Field::Axis(i, AxisField::MaxRpm) => &a(i)?.max_rpm,
            _ => return None,
        })
    }

    /// The text of a text field, to change.
    pub fn text_mut(&mut self, f: Field) -> Option<&mut String> {
        Some(match f {
            Field::Id => &mut self.id,
            Field::Name => &mut self.name,
            Field::Travel(x, i) => self.travel.get_mut(x)?.get_mut(i)?,
            Field::Rpm(i) => self.rpm.get_mut(i)?,
            Field::MaxCut => &mut self.max_cut,
            Field::MaxRapid => &mut self.max_rapid,
            Field::Slots => &mut self.slots,
            Field::Plate(i) => self.plate.get_mut(i)?,
            Field::Axis(i, x) => {
                let a = self.axes.get_mut(i)?;
                match x {
                    AxisField::Name => &mut a.name,
                    AxisField::Centre(k) => a.centre.get_mut(k)?,
                    AxisField::Limit(k) => a.limits.get_mut(k)?,
                    AxisField::Clamp => &mut a.clamp,
                    AxisField::Unclamp => &mut a.unclamp,
                    AxisField::MaxRpm => &mut a.max_rpm,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// The values, or the error of each field that is wrong. `taken` are
    /// the ids of the other machines. The post options are the editor's
    /// ([`MachineEditor::spec`]): they are read with the post's table.
    pub fn spec(&self, unit: DisplayUnit, taken: &[String]) -> Result<MachineSpec, Errors> {
        let mut errs = Errors::new();
        if let Some(why) = id_problem(&self.id, taken) {
            errs.insert(Field::Id, why);
        }
        if self.name.trim().is_empty() {
            errs.insert(Field::Name, tr("machines-error-name-empty"));
        }
        let travel: [Option<[f64; 2]>; 3] = std::array::from_fn(|a| {
            read_pair(
                &self.travel[a],
                FieldKind::Length,
                unit,
                |i| Field::Travel(a, i),
                false,
                &mut errs,
            )
        });
        let rpm = read_pair(
            &self.rpm,
            FieldKind::Speed,
            unit,
            Field::Rpm,
            true,
            &mut errs,
        );
        if evaluate(&self.rpm[0], unit_of(FieldKind::Speed, unit), None).is_ok_and(|v| v < 0.0) {
            errs.insert(Field::Rpm(0), tr("machines-error-negative"));
        }
        let positive = |text: &str, f: Field, errs: &mut Errors| {
            let v = read(text, FieldKind::Feed, unit, f, errs)?;
            if v <= 0.0 {
                errs.insert(f, tr("machines-error-positive"));
            }
            Some(v)
        };
        let max_cut = positive(&self.max_cut, Field::MaxCut, &mut errs);
        let max_rapid = positive(&self.max_rapid, Field::MaxRapid, &mut errs);
        let slots = if self.changer == ChangerKind::Atc && !self.slots.trim().is_empty() {
            match self.slots.trim().parse::<u32>() {
                Ok(n) if n >= 1 => Some(n),
                _ => {
                    errs.insert(Field::Slots, tr("machines-error-slots"));
                    None
                }
            }
        } else {
            None
        };
        let touch_plate = self.touch_plate(unit, &mut errs);
        let rotary = self.axes(unit, &mut errs);
        if !errs.is_empty() {
            return Err(errs);
        }
        Ok(MachineSpec {
            id: self.id.clone(),
            name: self.name.trim().to_owned(),
            post: (!self.post.is_empty()).then(|| self.post.clone()),
            travel,
            rpm,
            max_cut,
            max_rapid,
            changer: self.changer,
            slots,
            style: self.style,
            reprobe_z: self.reprobe_z,
            z_probe: self.z_probe,
            touch_plate,
            homed: self.homed,
            park_at_end: self.park_at_end,
            rotary,
            options: BTreeMap::new(),
        })
    }

    /// Gives each number whose text is still the one the form was filled
    /// with the value that text was made from. The form shows a number
    /// rounded and in the project unit, so reading the text back would
    /// change a value nobody edited (#114). `spec` is [`MachineForm::spec`]
    /// of this form, `saved` the form as it was filled and `base` the
    /// values it was filled from.
    fn keep_unedited(&self, spec: &mut MachineSpec, saved: &MachineForm, base: &MachineSpec) {
        fn keep(now: &str, then: &str, new: &mut f64, old: Option<f64>) {
            if let (true, Some(old)) = (now == then, old) {
                *new = old;
            }
        }
        fn pair(
            now: &[String; 2],
            then: &[String; 2],
            new: &mut Option<[f64; 2]>,
            old: Option<[f64; 2]>,
        ) {
            if let Some(n) = new {
                for i in 0..2 {
                    keep(&now[i], &then[i], &mut n[i], old.map(|o| o[i]));
                }
            }
        }
        for a in 0..3 {
            pair(
                &self.travel[a],
                &saved.travel[a],
                &mut spec.travel[a],
                base.travel[a],
            );
        }
        pair(&self.rpm, &saved.rpm, &mut spec.rpm, base.rpm);
        if let Some(n) = &mut spec.max_cut {
            keep(&self.max_cut, &saved.max_cut, n, base.max_cut);
        }
        if let Some(n) = &mut spec.max_rapid {
            keep(&self.max_rapid, &saved.max_rapid, n, base.max_rapid);
        }
        if let (Some(n), Some(o)) = (&mut spec.touch_plate, base.touch_plate) {
            let old = [
                o.position[0],
                o.position[1],
                o.thickness,
                o.probe_feed,
                o.max_depth,
            ];
            let mut v = [
                n.position[0],
                n.position[1],
                n.thickness,
                n.probe_feed,
                n.max_depth,
            ];
            for i in 0..5 {
                keep(&self.plate[i], &saved.plate[i], &mut v[i], Some(old[i]));
            }
            *n = TouchPlate {
                position: [v[0], v[1]],
                thickness: v[2],
                probe_feed: v[3],
                max_depth: v[4],
            };
        }
        // An axis is the same one when its place and name are.
        for (i, (now, new)) in self.axes.iter().zip(&mut spec.rotary).enumerate() {
            let (Some(then), Some(old)) = (saved.axes.get(i), base.rotary.get(i)) else {
                continue;
            };
            if !now.name.trim().eq_ignore_ascii_case(then.name.trim()) {
                continue;
            }
            for k in 0..3 {
                if let Some(n) = new.centre[k].as_mut() {
                    keep(&now.centre[k], &then.centre[k], n, old.centre[k]);
                }
            }
            if let Some(n) = new.max_rpm.as_mut() {
                keep(&now.max_rpm, &then.max_rpm, n, old.max_rpm);
            }
            if new.limits_deg.len() == 2 && old.limits_deg.len() == 2 {
                for k in 0..2 {
                    keep(
                        &now.limits[k],
                        &then.limits[k],
                        &mut new.limits_deg[k],
                        Some(old.limits_deg[k]),
                    );
                }
            }
        }
    }

    /// The re-probe uses the touch plate: a pause that re-probes with it.
    pub fn uses_plate(&self, length_offset: bool) -> bool {
        self.style == ToolChangeStyle::Pause
            && (self.reprobe_z || !length_offset)
            && self.z_probe == ZProbe::TouchPlate
    }

    /// The touch plate. With the touch plate chosen, every value is needed
    /// (thickness 0 or more, feed and depth above 0); otherwise the plate
    /// is kept only when all its values read.
    fn touch_plate(&self, unit: DisplayUnit, errs: &mut Errors) -> Option<TouchPlate> {
        let needed = self.z_probe == ZProbe::TouchPlate;
        let mut own = Errors::new();
        let mut v = [0.0; 5];
        for (i, text) in self.plate.iter().enumerate() {
            let f = Field::Plate(i);
            match read(text, PLATE_KINDS[i], unit, f, &mut own) {
                Some(x) if i == 2 && x < 0.0 => {
                    own.insert(f, tr("machines-error-negative"));
                }
                Some(x) if i > 2 && x <= 0.0 => {
                    own.insert(f, tr("machines-error-positive"));
                }
                Some(x) => v[i] = x,
                None if !own.contains_key(&f) => {
                    own.insert(f, tr("machines-error-plate-needed"));
                }
                None => {}
            }
        }
        if !own.is_empty() {
            if needed {
                errs.extend(own);
            }
            return None;
        }
        Some(TouchPlate {
            position: [v[0], v[1]],
            thickness: v[2],
            probe_feed: v[3],
            max_depth: v[4],
        })
    }

    fn axes(&self, unit: DisplayUnit, errs: &mut Errors) -> Vec<RotaryAxis> {
        let mut out = Vec::new();
        for (i, a) in self.axes.iter().enumerate() {
            let f = |x| Field::Axis(i, x);
            let name = a.name.trim().to_ascii_uppercase();
            if !["A", "B", "C"].contains(&name.as_str()) {
                errs.insert(f(AxisField::Name), tr("machines-error-axis-name"));
            } else if self.axes[..i]
                .iter()
                .any(|b| b.name.trim().eq_ignore_ascii_case(&name))
            {
                errs.insert(f(AxisField::Name), tr("machines-error-axis-twice"));
            }
            let centre: [Option<f64>; 3] = std::array::from_fn(|k| {
                let field = f(AxisField::Centre(k));
                read(&a.centre[k], FieldKind::Length, unit, field, errs)
            });
            let limits = if a.continuous {
                Vec::new()
            } else {
                for k in 0..2 {
                    if a.limits[k].trim().is_empty() {
                        errs.insert(f(AxisField::Limit(k)), tr("machines-error-required"));
                    }
                }
                read_pair(
                    &a.limits,
                    FieldKind::Angle,
                    unit,
                    |k| f(AxisField::Limit(k)),
                    false,
                    errs,
                )
                .map_or_else(Vec::new, |p| p.to_vec())
            };
            let mut code = |text: &str, x: AxisField| {
                if text.contains(['\n', '\r']) {
                    errs.insert(f(x), tr("machines-error-one-line"));
                }
                let t = text.trim();
                (!t.is_empty()).then(|| t.to_owned())
            };
            let clamp = code(&a.clamp, AxisField::Clamp);
            let unclamp = code(&a.unclamp, AxisField::Unclamp);
            // The axis would turn against its clamp, or never be held (#69).
            for (one, other, empty) in [
                (&clamp, &unclamp, AxisField::Unclamp),
                (&unclamp, &clamp, AxisField::Clamp),
            ] {
                if one.is_some() && other.is_none() {
                    errs.insert(f(empty), tr("machines-error-clamp-pair"));
                }
            }
            let max_rpm = read(
                &a.max_rpm,
                FieldKind::Speed,
                unit,
                f(AxisField::MaxRpm),
                errs,
            );
            if max_rpm.is_some_and(|v| v <= 0.0) {
                errs.insert(f(AxisField::MaxRpm), tr("machines-error-positive"));
            }
            out.push(RotaryAxis {
                name,
                parallel_to: a.parallel_to.clone(),
                centre,
                continuous: a.continuous,
                direction: a.direction,
                clamp,
                unclamp,
                limits_deg: limits,
                max_rpm,
                unwind: a.unwind,
            });
        }
        out
    }
}

/// Why a save did not happen.
#[derive(Clone, PartialEq, Debug)]
pub enum SaveError {
    /// A built-in machine.
    ReadOnly,
    /// Fields are wrong; their errors show under them.
    Invalid(Errors),
    /// The file, or the machine it extends, is not what was opened (#154).
    Changed,
    /// The file could not be read, written or read back (text for the
    /// user).
    Failed(String),
}

/// `defs` as their files are now: the library can be behind them (#154). A
/// file that cannot be read keeps what the library has.
fn from_disk(defs: &[Entry]) -> Vec<Entry> {
    let mut v = defs.to_vec();
    for e in v.iter_mut().filter(|e| e.layer != LayerKind::BuiltIn) {
        let text = std::fs::read_to_string(&e.source).ok();
        if let Some(def) = text.and_then(|t| machine_file::check(&t).ok()) {
            e.def = Arc::new(def);
        }
    }
    v
}

/// The reference and the values of the machine that `e` extends.
fn parent_of(defs: &[Entry], e: &Entry) -> (Option<String>, Option<MachineSpec>) {
    let extends = e.def.table.get("extends").and_then(|v| v.as_str());
    let parent = extends
        .and_then(|r| DefRef::parse(r).ok())
        .and_then(|r| Machine::resolve(&store_upto(defs, e.layer), &r).ok())
        .map(|p| MachineSpec::from_fields(&p.id, &p.fields));
    (extends.map(str::to_owned), parent)
}

impl SaveError {
    pub fn text(&self) -> String {
        match self {
            SaveError::ReadOnly => tr("machines-read-only"),
            SaveError::Invalid(_) => tr("machines-save-invalid"),
            SaveError::Changed => tr("machines-save-changed"),
            SaveError::Failed(why) => tr_args("machines-save-failed", &[("reason", why)]),
        }
    }
}

/// The machine being looked at or edited.
#[derive(Clone, Debug)]
pub struct MachineEditor {
    /// The row it shows.
    pub key: String,
    /// The project file; `None` for a built-in machine.
    pub file: Option<PathBuf>,
    /// Setups use it, so its id does not change.
    pub id_locked: bool,
    /// The machine it extends, and that machine's values: an empty field
    /// takes them.
    pub extends: Option<String>,
    pub parent: Option<MachineSpec>,
    /// The unit the form's lengths and feeds are typed in: the project's
    /// when the form was opened.
    pub unit: DisplayUnit,
    pub form: MachineForm,
    /// What the machine changes in the post's options besides their values
    /// (`"options.x.max"`).
    option_keys: Vec<OptionOverride>,
    /// Options the file gave a value when it was opened, though its post
    /// did not declare them: hand-written, and kept.
    foreign: BTreeSet<String>,
    saved: MachineForm,
    /// The values the file has, which the texts of `saved` were made from:
    /// a field whose text is still the one it was filled with keeps its
    /// value from here, not the rounded one its text says (#114).
    base: MachineSpec,
    /// The file as it was opened, or saved here last.
    def: Arc<Def>,
    /// The last save found that the file has changed: the window offers to
    /// load the new values.
    pub changed: bool,
    undo: Vec<MachineForm>,
    redo: Vec<MachineForm>,
    /// The text field the last change was typed in.
    typing: Option<Field>,
    /// Set for a built-in machine that can be changed (#226).
    pub built_in: Option<Opened>,
}

impl MachineEditor {
    /// The editor of `row`; `None` when the machine does not resolve.
    /// `posts` are the library's.
    pub fn open(
        row: &MachineRow,
        defs: &[Entry],
        posts: &[PostChoice],
        unit: DisplayUnit,
    ) -> Option<MachineEditor> {
        let e = defs.iter().find(|e| e.source == row.key)?;
        let s = store_upto(defs, e.layer);
        let m = Machine::resolve(&s, &exact(&e.def.id, e.def.version)).ok()?;
        let (extends, parent) = parent_of(defs, e);
        let base = MachineSpec::from_fields(&m.id, &m.fields);
        let form = MachineForm::of(&base, unit);
        let declared = form.post_in(posts).map(|p| &p.options);
        let foreign = form
            .options
            .keys()
            .filter(|n| !declared.is_some_and(|d| d.contains_key(*n)))
            .cloned()
            .collect();
        let mut option_keys = m.fields.option_overrides();
        option_keys.retain(|o| o.key != "value");
        Some(MachineEditor {
            key: row.key.clone(),
            file: row.file.clone(),
            id_locked: !row.used_by.is_empty(),
            extends,
            parent,
            unit,
            option_keys,
            foreign,
            saved: form.clone(),
            base,
            def: e.def.clone(),
            changed: false,
            form,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
            built_in: None,
        })
    }

    /// Lets this built-in machine be changed in its file. Its id stays.
    pub fn edit_built_in(&mut self, opened: Opened) {
        if let Ok(def) = machine_file::check(&opened.text) {
            self.def = Arc::new(def);
        }
        self.id_locked = true;
        self.built_in = Some(opened);
    }

    /// Drops the changes made here and not saved.
    pub fn discard_changes(&mut self) {
        self.form = self.saved.clone();
        self.undo.clear();
        self.redo.clear();
        self.typing = None;
        self.changed = false;
    }

    /// What a save writes to.
    fn target(&self) -> Option<Target> {
        match &self.built_in {
            Some(o) => Some(o.target.clone()),
            None => self.file.clone().map(Target::File),
        }
    }

    /// Shows the machine as its file has it now, without the changes made
    /// here.
    pub fn reload(
        &mut self,
        row: &MachineRow,
        defs: &[Entry],
        posts: &[PostChoice],
    ) -> Result<(), SaveError> {
        let target = self.target().ok_or(SaveError::ReadOnly)?;
        let text = target.read().map_err(SaveError::Failed)?;
        let def = machine_file::check(&text).map_err(SaveError::Failed)?;
        let mut defs = from_disk(defs);
        if self.built_in.is_some()
            && let Some(e) = defs.iter_mut().find(|e| e.source == row.key)
        {
            e.def = Arc::new(def);
        }
        let mut new = MachineEditor::open(row, &defs, posts, self.unit)
            .ok_or_else(|| SaveError::Failed(tr("machines-gone")))?;
        if let Some(o) = self.built_in.take() {
            new.edit_built_in(Opened { text, ..o });
        }
        *self = new;
        Ok(())
    }

    pub fn read_only(&self) -> bool {
        self.file.is_none() && self.built_in.is_none()
    }

    /// Changes the form. Changes typed in one text field one after another
    /// are one undo step.
    pub fn edit(&mut self, field: Field, change: impl FnOnce(&mut MachineForm)) {
        if self.read_only() || (field == Field::Id && self.id_locked) {
            return;
        }
        let before = self.form.clone();
        change(&mut self.form);
        if self.form == before {
            return;
        }
        let same_run = field.is_text() && self.typing == Some(field);
        if !same_run {
            self.undo.push(before);
        }
        self.typing = field.is_text().then_some(field);
        self.redo.clear();
    }

    /// Typing in a field ended (it lost focus): the next change is a new
    /// step.
    pub fn end_typing(&mut self) {
        self.typing = None;
    }

    /// Adds a rotary axis with the first free name of A, B and C.
    pub fn add_axis(&mut self) {
        let used: Vec<String> = self
            .form
            .axes
            .iter()
            .map(|a| a.name.trim().to_ascii_uppercase())
            .collect();
        let name = ["A", "B", "C"]
            .into_iter()
            .find(|n| !used.iter().any(|u| u == n))
            .unwrap_or("A");
        self.edit(Field::Axes, |f| f.axes.push(AxisForm::new(name)));
    }

    pub fn remove_axis(&mut self, i: usize) {
        if i < self.form.axes.len() {
            self.edit(Field::Axes, |f| {
                f.axes.remove(i);
            });
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.form, prev));
            self.typing = None;
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.form, next));
            self.typing = None;
        }
    }

    /// The travels, as X, Y and Z, that were changed since the file was read
    /// while rotary axis `i` still stands where it did: its position may be
    /// that of another machine, or be measured in another way (#215).
    pub fn position_to_check(&self, i: usize) -> Vec<&'static str> {
        let (Some(now), Some(then)) = (self.form.axes.get(i), self.saved.axes.get(i)) else {
            return Vec::new();
        };
        now.across()
            .into_iter()
            .filter(|&k| {
                self.form.travel[k] != self.saved.travel[k]
                    && !now.centre[k].trim().is_empty()
                    && now.centre[k] == then.centre[k]
            })
            .map(|k| ["X", "Y", "Z"][k])
            .collect()
    }

    /// The form differs from the file.
    pub fn is_dirty(&self) -> bool {
        self.form != self.saved
    }

    /// The values of the form and of its post options, or the error of each
    /// field that is wrong.
    pub fn spec(&self, taken: &[String], posts: &[PostChoice]) -> Result<MachineSpec, Errors> {
        // A built-in machine keeps its id, which no machine of the user's
        // own may have.
        let form = if self.built_in.is_some() {
            let mut own = self.form.clone();
            own.id = "user/built-in".to_owned();
            own.spec(self.unit, &[]).map(|mut s| {
                s.id.clone_from(&self.form.id);
                s
            })
        } else {
            self.form.spec(self.unit, taken)
        };
        match (form, self.option_values(posts)) {
            (Ok(mut spec), Ok(options)) => {
                self.form.keep_unedited(&mut spec, &self.saved, &self.base);
                spec.options = options;
                Ok(spec)
            }
            (form, options) => {
                let mut errs = form.err().unwrap_or_default();
                errs.extend(options.err().unwrap_or_default());
                Err(errs)
            }
        }
    }

    /// The errors of the form now.
    pub fn errors(&self, taken: &[String], posts: &[PostChoice]) -> Errors {
        self.spec(taken, posts).err().unwrap_or_default()
    }

    /// Writes the form into the machine's file. `defs` is the library's
    /// machines (to check that the new file resolves), `posts` its posts;
    /// `taken` the ids of the other machines.
    pub fn save(
        &mut self,
        defs: &[Entry],
        posts: &[PostChoice],
        taken: &[String],
    ) -> Result<PathBuf, SaveError> {
        let Some(target) = self.target() else {
            return Err(SaveError::ReadOnly);
        };
        let spec = self.spec(taken, posts).map_err(SaveError::Invalid)?;
        let fail = |e: &dyn std::fmt::Display| SaveError::Failed(e.to_string());
        let text = target.read().map_err(SaveError::Failed)?;
        let now = machine_file::check(&text).map_err(|e| fail(&e))?;
        let defs = &from_disk(defs);
        let e = defs.iter().find(|e| e.source == self.key);
        self.changed = now != *self.def || e.is_some_and(|e| parent_of(defs, e).1 != self.parent);
        if self.changed {
            return Err(SaveError::Changed);
        }
        let new = machine_file::write(&text, &spec, self.parent.as_ref()).map_err(|e| fail(&e))?;
        // The library must read what is written.
        let def = machine_file::check(&new).map_err(|e| fail(&e))?;
        let mut s = MemStore::new();
        let mut others: Vec<&Entry> = defs.iter().filter(|e| e.source != self.key).collect();
        others.sort_by_key(|e| e.layer);
        for e in others {
            s.insert_arc(e.def.clone());
        }
        let r = exact(&def.id, def.version);
        let def = Arc::new(def);
        s.insert_arc(def.clone());
        Machine::resolve(&s, &r).map_err(|e| fail(&e))?;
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
        // The options the new post does not have are no longer in the file.
        for d in self.dropped(posts) {
            self.form.options.remove(&d.name);
        }
        self.saved = self.form.clone();
        self.base = spec;
        self.def = def;
        self.typing = None;
        Ok(target.path().to_path_buf())
    }
}

/// Writes `text` beside `file`, then renames it over `file`.
pub(crate) fn write_atomic(file: &Path, text: &str) -> std::io::Result<()> {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Where a machine is made: the project's `machines/` folder, or the user
/// folder shared by every project.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Destination {
    Project,
    User,
}

/// Where a copy of `from` can go: a built-in machine to either folder, a
/// project machine to the user folder, a user machine to the project.
pub fn destinations(from: &MachineRow) -> Vec<Destination> {
    destinations_from(from.layer)
}

/// Where a copy of something in `layer` can go (the Machines, Tools and
/// Posts windows all use this rule).
pub fn destinations_from(layer: LayerKind) -> Vec<Destination> {
    match layer {
        LayerKind::BuiltIn => vec![Destination::Project, Destination::User],
        LayerKind::User => vec![Destination::Project],
        LayerKind::Project => vec![Destination::User],
    }
}

/// [`new_from`] in the folder `to` names: the one command the Machines
/// window's copy buttons and menus share. `user` is the user folder, if there
/// is one.
pub fn make_in(
    from: &MachineRow,
    rows: &[MachineRow],
    to: Destination,
    project: &Path,
    user: Option<&Path>,
) -> Result<Made, String> {
    match (to, user) {
        (Destination::Project, _) => new_from(from, rows, project),
        (Destination::User, Some(u)) => new_from(from, rows, u),
        (Destination::User, None) => Err(tr("machines-no-user-folder")),
    }
}

/// A machine **New machine from…** wrote.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Made {
    pub id: String,
    pub file: PathBuf,
}

/// `s` as a file and id word: lower case, `-` for anything else.
pub(crate) fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let t = out.trim_matches('-');
    if t.is_empty() {
        "machine".to_owned()
    } else {
        t.to_owned()
    }
}

/// Writes a new machine in `dir/machines/` made from `from`: a built-in
/// machine is extended, a project machine copied. The id is
/// `user/<name>-copy` (then `-copy-2`, …), free among `rows` and as a file.
pub fn new_from(from: &MachineRow, rows: &[MachineRow], dir: &Path) -> Result<Made, String> {
    let last = from.id.rsplit('/').next().unwrap_or(&from.id);
    let base = format!("{}-copy", slug(last));
    let folder = dir.join("machines");
    let (id, file) = (1..)
        .map(|n| {
            let word = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            (
                format!("user/{word}"),
                folder.join(format!("{word}.machine.toml")),
            )
        })
        .find(|(id, f)| !rows.iter().any(|r| &r.id == id) && !f.exists())
        .expect("a free name");
    let name = tr_args("machines-copy-name", &[("name", &from.name)]);
    let text = match &from.file {
        None => machine_file::new_extending(&id, &name, &from.reference),
        Some(src) => {
            let t = std::fs::read_to_string(src).map_err(|e| e.to_string())?;
            machine_file::copy_text(&t, &id, &name)?
        }
    };
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
        .map_err(|e| e.to_string())?;
    Ok(Made { id, file })
}

/// Whether two paths name one file.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// What waits for "Discard changes?".
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Pending {
    /// Show this row.
    Select(String),
    Close,
}

/// The state of the window.
#[derive(Clone, Debug, Default)]
pub struct MachinesWindow {
    pub open: bool,
    /// The row shown, by key.
    pub selected: Option<String>,
    pub editor: Option<MachineEditor>,
    /// Select the row a machine reference names, once the list has it.
    pub select_reference: Option<String>,
    /// Select the row of this file, once the library has read it.
    pub select_file: Option<PathBuf>,
    /// A choice that would drop unsaved changes.
    pub confirm: Option<Pending>,
    /// The result of the last save or copy: `(is error, text)`.
    pub note: Option<(bool, String)>,
}

impl MachinesWindow {
    /// Opens the window, at the machine `reference` names if given.
    pub fn show_for(&mut self, reference: Option<&str>) {
        self.open = true;
        if let Some(r) = reference {
            self.select_reference = Some(r.to_owned());
        }
    }

    /// Once per frame: follows pending selections, and opens the editor of
    /// the selected row.
    pub fn sync(
        &mut self,
        rows: &[MachineRow],
        defs: &[Entry],
        posts: &[PostChoice],
        unit: DisplayUnit,
        built_ins: &BuiltIns,
    ) {
        if let Some(r) = self.select_reference.take()
            && let Ok(r) = DefRef::parse(&r)
            && let Some(e) = find(defs, &r)
        {
            self.request(e.source.clone());
        }
        if let Some(f) = &self.select_file
            && let Some(row) = rows
                .iter()
                .find(|r| r.file.as_deref().is_some_and(|x| same_file(x, f)))
        {
            let key = row.key.clone();
            self.select_file = None;
            // Keep the note that says the file was made.
            let note = self.note.take();
            self.request(key);
            self.note = self.note.take().or(note);
        }
        if self.selected.is_none() {
            self.selected = rows.first().map(|r| r.key.clone());
        }
        let Some(key) = self.selected.clone() else {
            self.editor = None;
            return;
        };
        let Some(row) = rows.iter().find(|r| r.key == key) else {
            // The file went away.
            self.selected = None;
            self.editor = None;
            return;
        };
        let file = row.builtin.then(|| built_ins.file(&row.id)).flatten();
        // A form without changes follows a file that says something new.
        if let Some(e) = self.editor.as_ref().filter(|e| e.key == key)
            && let Some(o) = &e.built_in
            && let Some(f) = file
            && o.follows(f.text())
            && !e.is_dirty()
        {
            self.editor = None;
        }
        match &mut self.editor {
            // The project's unit changed: a form without changes is shown
            // again in the new unit; one with changes keeps its own.
            Some(e) if e.key == key && (e.unit == unit || e.is_dirty()) => {
                // The list may have changed which Setups use it.
                e.id_locked = row.builtin || !row.used_by.is_empty();
            }
            _ => {
                self.editor = MachineEditor::open(row, defs, posts, unit);
                if let (Some(e), Some(f)) = (self.editor.as_mut(), file)
                    && let Some(target) = built_ins.target(&row.id)
                {
                    e.edit_built_in(Opened::new(target, f.text()));
                }
            }
        }
        // What the snapshot says now, to tell the next change from it.
        if let (Some(o), Some(f)) = (self.editor.as_mut().and_then(|e| e.built_in.as_mut()), file) {
            o.seen = f.text().to_owned();
        }
    }

    fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(MachineEditor::is_dirty)
    }

    fn request(&mut self, key: String) {
        if self.selected.as_deref() == Some(key.as_str()) {
            return;
        }
        if self.dirty() {
            self.confirm = Some(Pending::Select(key));
        } else {
            self.selected = Some(key);
            self.editor = None;
            self.note = None;
        }
    }

    /// The user chose another row.
    pub fn select(&mut self, key: &str) {
        self.request(key.to_owned());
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
        self.note = None;
    }

    /// "Discard changes": does what waited.
    pub fn discard(&mut self) {
        match self.confirm.take() {
            Some(Pending::Select(key)) => {
                self.selected = Some(key);
                self.editor = None;
                self.note = None;
            }
            Some(Pending::Close) => self.shut(),
            None => {}
        }
    }

    pub fn keep_editing(&mut self) {
        self.confirm = None;
    }
}

#[cfg(test)]
mod option_tests;
#[cfg(test)]
pub(crate) mod tests;
