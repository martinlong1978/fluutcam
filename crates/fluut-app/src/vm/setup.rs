// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Setup inspector (S 08 §8.5, spec 03 §3.9): every field the Setup
//! owns, and the edits that change them. A field a `based_on` Setup takes
//! from its parent shows where it comes from and can be reset.

use super::entry::{EntryUnit, evaluate};
use super::fmt_num;
use super::inspector::{DiagVm, display, num_text};
use super::pick::SetupPick;
use crate::session::Snapshot;
use crate::text::{data, diagnostic, help_text, tr, tr_args};
use fluut_core::ops::{DEFAULT_STOCK_MARGIN, RotaryAxisName};
use fluut_model::edit::{Edit, setup_field_text};
use fluut_model::params::Num;
use fluut_model::project::{
    AngleMode, AxisDir, AxisPick, AxisX, ClearanceSpec, Corner, DisplayUnit, GeometrySel,
    IndexAngle, Orientation, Setup, SetupKind, StockSpec, ZeroSpec,
};
use fluut_model::setup::{
    FieldOrigin, ResolvedSetup, default_orientation, default_zero, resolve_setup,
};
use fluut_model::{Diagnostic, FieldKind, Sel};
use fluut_post::RotaryLetter;
use fluut_post::post::WorkOffsets;

/// How a Setup field is edited.
#[derive(Clone, PartialEq, Debug)]
pub enum RowWidget {
    Text,
    /// `(value, label)`.
    Choice(Vec<(String, String)>),
    Number {
        unit: Option<&'static str>,
    },
    /// A check box; the value is `true` or `false`.
    Check,
    /// Nine places on a sheet, `(value, label)`, drawn as a small picture of
    /// it: three rows from the back to the front, each from left to right.
    Places(Vec<(String, String)>),
    /// A few choices that all show, `(value, label)`: for one that must not
    /// be overlooked.
    Buttons(Vec<(String, String)>),
    /// A button captioned with the value; a click is the entry `true`.
    Action,
    ReadOnly,
}

/// Where the value of a row of a Setup based on another comes from (#29).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct OriginVm {
    /// The name of the Setup the value comes from, or would come from
    /// after a reset, on the row that says so: a list, or the first row of
    /// a field that has none. `None` in a Setup based on no other.
    pub from: Option<String>,
    /// The value is that Setup's: it is shown muted.
    pub inherited: bool,
    /// The Setup field that the row's "Use …'s" button clears. A row edited
    /// by a list has none: the list's first entry is the inheritance.
    pub reset: Option<&'static str>,
}

/// The value of a list entry that is the inheritance itself (#29): the
/// selected entry while the value is inherited, and choosing it resets
/// the field to the parent's.
pub const INHERIT: &str = "@inherited";

#[derive(Clone, PartialEq, Debug)]
pub struct RowVm {
    /// What [`setup_edit`] takes: `name`, `stock.margin.0`, `zero.choice`, …
    pub key: String,
    pub label: String,
    pub widget: RowWidget,
    /// The text shown, or the value of the option chosen.
    pub value: String,
    pub origin: OriginVm,
    /// A Pick button beside the row starts this pick on the model.
    pub pick: Option<SetupPick>,
    /// What the setting does, for the (i) beside its name (#24), with its
    /// unit.
    pub help: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct GroupVm {
    /// The message id of its heading; what `UiState::inspector_focus` holds.
    pub id: &'static str,
    pub label: String,
    pub rows: Vec<RowVm>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct SetupVm {
    pub id: String,
    pub title: String,
    pub groups: Vec<GroupVm>,
    /// Read-only `(label, value)`.
    pub info: Vec<(String, String)>,
    pub diagnostics: Vec<DiagVm>,
}

impl SetupVm {
    /// The row with key `key`.
    pub fn row(&self, key: &str) -> Option<&RowVm> {
        self.groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.key == key)
    }
}

/// The Setup field a row edits, when the field is inherited as a whole;
/// `None` for rows that are actions (add, remove, a local copy) or not
/// inherited (the name).
fn field_of(key: &str) -> Option<&'static str> {
    let parts: Vec<&str> = key.split('.').collect();
    Some(match parts.as_slice() {
        ["kind"] => "kind",
        ["material"] => "material",
        ["work_offset"] => "work_offset",
        ["index_angle"] => "index_angle",
        ["orientation", ..] => "orientation",
        ["stock", ..] => "stock",
        ["sheet", ..] => "sheet",
        ["cut_through"] => "cut_through",
        ["zero", ..] => "zero",
        ["clearance", ..] => "clearance",
        ["fixtures"] | ["fixtures", _, _] | ["fixtures", _, _, _] if !key.ends_with(".remove") => {
            "fixtures"
        }
        ["bodies" | "scale" | "mirror", ..] => "geometry",
        _ => return None,
    })
}

/// What a row shows: the label of the chosen entry, or its text with the
/// unit.
fn shown(r: &RowVm) -> String {
    match &r.widget {
        RowWidget::Choice(o) => o
            .iter()
            .find(|(v, _)| *v == r.value)
            .map_or_else(|| r.value.clone(), |(_, l)| l.clone()),
        RowWidget::Number { unit: Some(u) } if !r.value.is_empty() => {
            format!("{} {u}", r.value)
        }
        RowWidget::Check => tr(if r.value == "true" {
            "inspector-yes"
        } else {
            "inspector-no"
        }),
        _ => r.value.clone(),
    }
}

/// Shows where each value of a Setup based on another comes from (#29),
/// the same way on every row: a list's first entry is the inheritance,
/// "From Setup 1 (+Y of the model)", and is selected while the value is
/// inherited; any other row shows an inherited value muted with "from
/// Setup 1", and a local one has a button that takes the parent's back.
fn inheritance(s: &Snapshot, r: &ResolvedSetup, post: &str, groups: &mut [GroupVm]) {
    let Some(p) = r
        .based_on
        .as_deref()
        .and_then(|id| resolve_setup(&s.project, id).ok())
    else {
        return;
    };
    // What the parent shows on each row: what a reset gives.
    let theirs: std::collections::BTreeMap<String, String> = plain_groups(s, &p, post)
        .iter()
        .flat_map(|g| &g.rows)
        .map(|row| (row.key.clone(), shown(row)))
        .collect();
    let name = |id: &str| {
        s.project
            .setup(id)
            .map_or_else(|| data(id), |x| data(&x.name))
    };
    let rows = groups.iter_mut().flat_map(|g| &mut g.rows);
    let rows: Vec<&mut RowVm> = rows.collect();
    // A field edited by a list has its inheritance in the list.
    let listed: std::collections::BTreeSet<&str> = rows
        .iter()
        .filter(|row| matches!(row.widget, RowWidget::Choice(_)))
        .filter_map(|row| field_of(&row.key))
        .collect();
    let mut with_reset = std::collections::BTreeSet::new();
    for row in rows {
        let Some(field) = field_of(&row.key) else {
            continue;
        };
        let local = *r.origin(field) == FieldOrigin::Local;
        let source = match (r.origin(field), p.origin(field)) {
            (FieldOrigin::Inherited(a), _) | (_, FieldOrigin::Inherited(a)) => a.clone(),
            _ => p.id.clone(),
        };
        let from = name(&source);
        if let RowWidget::Choice(o) = &mut row.widget {
            // An empty choice would be "inherit" again.
            if row.key == "material" {
                o.retain(|(v, _)| !v.is_empty());
            }
            let label = match theirs.get(&row.key) {
                Some(v) if !v.is_empty() => {
                    tr_args("setup-from", &[("setup", &from), ("value", v)])
                }
                _ => tr_args("setup-from-only", &[("setup", &from)]),
            };
            o.insert(0, (INHERIT.to_owned(), label));
            if !local {
                row.value = INHERIT.to_owned();
            }
        }
        // A list says it itself; otherwise the first row of the field
        // carries "from …" or the button, and the others are only muted.
        let choice = matches!(row.widget, RowWidget::Choice(_));
        let first = !listed.contains(field) && with_reset.insert(field);
        row.origin = OriginVm {
            from: (choice || first).then_some(from),
            inherited: !local,
            reset: (first && local).then_some(field),
        };
    }
}

fn choices(items: &[(&str, &str)]) -> RowWidget {
    RowWidget::Choice(
        items
            .iter()
            .map(|(v, id)| ((*v).to_owned(), tr(id)))
            .collect(),
    )
}

fn length_row(key: String, label: String, mm: Option<f64>, unit: DisplayUnit) -> RowVm {
    RowVm {
        key,
        label,
        widget: RowWidget::Number {
            unit: display(FieldKind::Length, unit).0,
        },
        value: mm.map_or_else(String::new, |v| num_text(v, FieldKind::Length, unit)),
        origin: OriginVm::default(),
        pick: None,
        help: None,
    }
}

const STOCK_CHOICES: [(&str, &str); 4] = [
    ("margin", "stock-margin"),
    ("size", "stock-size"),
    ("cylinder", "stock-cylinder"),
    ("from_previous", "stock-from-previous"),
];

fn stock_key(st: &StockSpec) -> &'static str {
    match st {
        StockSpec::Block { size: Some(_), .. } => "size",
        StockSpec::Block { .. } => "margin",
        StockSpec::Cylinder { .. } => "cylinder",
        StockSpec::Body { .. } => "body",
        StockSpec::FromPrevious => "from_previous",
    }
}

fn stock_group(s: &Snapshot, r: &ResolvedSetup, unit: DisplayUnit) -> GroupVm {
    let st = r.stock.clone().unwrap_or_default();
    let offered: Vec<(&str, &str)> = STOCK_CHOICES
        .into_iter()
        .filter(|(k, _)| match *k {
            "cylinder" => r.kind.is_rotary(),
            "from_previous" => r.based_on.is_some(),
            _ => !r.kind.is_rotary(),
        })
        .collect();
    let mut widget = choices(&offered);
    // The material another Setup left is a kind of stock, not the parent's
    // stock value: it names that Setup (#29).
    if let (RowWidget::Choice(o), Some(parent)) = (&mut widget, r.based_on.as_deref()) {
        let name = s.project.setup(parent).map_or(parent, |x| x.name.as_str());
        for (v, l) in o.iter_mut() {
            if v == "from_previous" {
                *l = tr_args("stock-from-previous", &[("setup", name)]);
            }
        }
    }
    let has_bodies = project_bodies(s).next().is_some();
    if let RowWidget::Choice(o) = &mut widget
        && (matches!(st, StockSpec::Body { .. }) || has_bodies)
    {
        o.push(("body".to_owned(), tr("stock-body")));
    }
    let mut rows = vec![RowVm {
        key: "stock.kind".to_owned(),
        label: tr("setup-stock-kind"),
        widget,
        value: stock_key(&st).to_owned(),
        origin: OriginVm::default(),
        pick: None,
        help: None,
    }];
    let triple = |rows: &mut Vec<RowVm>, what: &str, ids: [&str; 3], v: Option<[Num; 3]>| {
        for (i, id) in ids.into_iter().enumerate() {
            rows.push(length_row(
                format!("stock.{what}.{i}"),
                tr(id),
                Some(v.map_or(0.0, |x| x[i].v)),
                unit,
            ));
        }
    };
    match &st {
        StockSpec::Block { size: Some(v), .. } => triple(
            &mut rows,
            "size",
            ["stock-size-x", "stock-size-y", "stock-size-z"],
            Some(*v),
        ),
        StockSpec::Block { margin, .. } => triple(
            &mut rows,
            "margin",
            ["stock-margin-x", "stock-margin-y", "stock-margin-top"],
            *margin,
        ),
        StockSpec::Cylinder { radius, length } => {
            rows.push(length_row(
                "stock.radius".to_owned(),
                tr("stock-radius"),
                Some(radius.v),
                unit,
            ));
            rows.push(length_row(
                "stock.length".to_owned(),
                tr("stock-length"),
                Some(length.v),
                unit,
            ));
        }
        StockSpec::Body { body } => rows.push(RowVm {
            key: "stock.body".to_owned(),
            label: tr("stock-body"),
            widget: options(project_bodies(s), Some(body), false),
            value: body.clone(),
            origin: OriginVm::default(),
            pick: Some(SetupPick::StockBody),
            help: None,
        }),
        StockSpec::FromPrevious => {}
    }
    GroupVm {
        id: "setup-stock",
        label: tr("setup-stock"),
        rows,
    }
}

const ZERO_THREE_AXIS: [(&str, &str); 10] = [
    ("top.front_left", "zero-top-front-left"),
    ("top.front_right", "zero-top-front-right"),
    ("top.back_left", "zero-top-back-left"),
    ("top.back_right", "zero-top-back-right"),
    ("top_centre", "zero-top-centre"),
    ("bottom.front_left", "zero-bottom-front-left"),
    ("bottom.front_right", "zero-bottom-front-right"),
    ("bottom.back_left", "zero-bottom-back-left"),
    ("bottom.back_right", "zero-bottom-back-right"),
    ("point", "zero-point"),
];

const ZERO_ROTARY: [(&str, &str); 3] = [
    ("stock_left", "zero-stock-left"),
    ("stock_right", "zero-stock-right"),
    ("at", "zero-at"),
];

pub(super) fn zero_key(z: &ZeroSpec) -> String {
    match z {
        ZeroSpec::StockTopCorner(c) => format!("top.{}", c.as_str()),
        ZeroSpec::StockBottomCorner(c) => format!("bottom.{}", c.as_str()),
        ZeroSpec::StockTopCentre => "top_centre".to_owned(),
        ZeroSpec::Point(_) => "point".to_owned(),
        ZeroSpec::OnAxis {
            x: AxisX::StockLeft,
        } => "stock_left".to_owned(),
        ZeroSpec::OnAxis {
            x: AxisX::StockRight,
        } => "stock_right".to_owned(),
        ZeroSpec::OnAxis { x: AxisX::At(_) } => "at".to_owned(),
        // Its rows are those of `sheet::zero_group`.
        ZeroSpec::Sheet { at, z } => format!("sheet.{}.{}", at.as_str(), z.as_str()),
    }
}

fn zero_group(r: &ResolvedSetup, unit: DisplayUnit) -> GroupVm {
    let widget = if r.kind.is_rotary() {
        choices(&ZERO_ROTARY)
    } else {
        choices(&ZERO_THREE_AXIS)
    };
    let mut rows = vec![RowVm {
        key: "zero.choice".to_owned(),
        label: tr("setup-zero-at"),
        widget,
        value: zero_key(&r.zero),
        origin: OriginVm::default(),
        pick: None,
        help: None,
    }];
    match &r.zero {
        ZeroSpec::Point(p) => {
            for (i, id) in ["zero-x", "zero-y", "zero-z"].into_iter().enumerate() {
                rows.push(length_row(
                    format!("zero.point.{i}"),
                    tr(id),
                    Some(p[i].v),
                    unit,
                ));
            }
        }
        ZeroSpec::OnAxis { x: AxisX::At(v) } => {
            rows.push(length_row(
                "zero.at".to_owned(),
                tr("zero-x"),
                Some(v.v),
                unit,
            ));
        }
        _ => {}
    }
    GroupVm {
        id: "setup-zero",
        label: tr("setup-zero"),
        rows,
    }
}

fn clearance_group(r: &ResolvedSetup, unit: DisplayUnit) -> GroupVm {
    let row = if r.kind.is_rotary() {
        let radius = match &r.clearance {
            Some(ClearanceSpec::Cylinder { radius }) => Some(radius.v),
            _ => None,
        };
        length_row(
            "clearance.radius".to_owned(),
            tr("clearance-radius"),
            radius,
            unit,
        )
    } else {
        let offset = r
            .clearance
            .as_ref()
            .and_then(ClearanceSpec::plane_offset)
            .unwrap_or(ClearanceSpec::DEFAULT_OFFSET);
        length_row(
            "clearance.offset".to_owned(),
            tr("clearance-offset"),
            Some(offset),
            unit,
        )
    };
    GroupVm {
        id: "setup-clearance",
        label: tr("setup-clearance"),
        rows: vec![row],
    }
}

/// The options of a dropdown that always shows the current value, even one
/// that is not on the list. `none` adds an empty choice.
fn options(
    list: impl Iterator<Item = (String, String)>,
    current: Option<&str>,
    none: bool,
) -> RowWidget {
    let mut o: Vec<(String, String)> = Vec::new();
    if none {
        o.push((String::new(), tr("inspector-none")));
    }
    o.extend(list);
    if let Some(c) = current
        && !o.iter().any(|(v, _)| v == c)
    {
        o.push((c.to_owned(), data(c)));
    }
    RowWidget::Choice(o)
}

/// The work offsets `post` can write (#82); none for a post Post does
/// not know.
fn post_offsets<'a>(s: &'a Snapshot, post: &str) -> Option<&'a WorkOffsets> {
    s.posts
        .iter()
        .find(|p| p.id == post)
        .map(|p| &p.work_offsets)
}

fn general_group(s: &Snapshot, r: &ResolvedSetup, post: &str) -> GroupVm {
    let materials = s.tools.materials().into_iter().map(|m| (m.clone(), m));
    // The Setup's offset as the post writes it (`g55` is `G55`), so the
    // list shows it chosen.
    let offset = post_offsets(s, post)
        .and_then(|o| o.find(&r.work_offset))
        .unwrap_or_else(|| r.work_offset.clone());
    let offsets = post_offsets(s, post)
        .map(WorkOffsets::list)
        .unwrap_or_default()
        .into_iter()
        .map(|o| {
            let label = data(&o);
            (o, label)
        });
    let plain = |key: &str, id: &str, widget, value: String| RowVm {
        key: key.to_owned(),
        label: tr(id),
        widget,
        value,
        origin: OriginVm::default(),
        pick: None,
        help: None,
    };
    // A Sheet keeps its kind, and no other Setup becomes one: the two have
    // nothing in common, not even what a toolpath can pick.
    let sheet = r.kind == SetupKind::Sheet;
    let kinds = (SetupKind::ALL.into_iter()).filter(|k| (*k == SetupKind::Sheet) == sheet);
    let mut rows = vec![
        based_on_row(s, r),
        plain("name", "setup-name-label", RowWidget::Text, data(&r.name)),
        plain(
            "kind",
            "setup-kind",
            RowWidget::Choice(
                kinds
                    .map(|k| {
                        (
                            k.as_str().to_owned(),
                            tr(&format!("setup-kind-{}", k.as_str())),
                        )
                    })
                    .collect(),
            ),
            r.kind.as_str().to_owned(),
        ),
        plain(
            "material",
            "setup-material",
            options(materials, r.material.as_deref(), true),
            r.material.clone().unwrap_or_default(),
        ),
        plain(
            "work_offset",
            "setup-work-offset",
            options(offsets, Some(&offset), false),
            data(&offset),
        ),
    ];
    if r.kind == SetupKind::Indexed {
        rows.push(plain(
            "index_angle",
            "setup-index-angle",
            RowWidget::Number {
                unit: display(FieldKind::Angle, s.project.units).0,
            },
            fmt_num(r.index_angle),
        ));
    }
    GroupVm {
        id: "setup-general",
        label: tr("setup-general"),
        rows,
    }
}

/// The Setup this one is based on (#26): "None", then the earlier Setups
/// it can be based on. A parent the rules would not offer, from a file, is
/// listed too, so the row shows it.
fn based_on_row(s: &Snapshot, r: &ResolvedSetup) -> RowVm {
    let mut o = vec![(String::new(), tr("setup-based-on-none"))];
    o.extend(based_on::parents(s, &r.id));
    if let Some(p) = r.based_on.as_deref()
        && !o.iter().any(|(id, _)| id == p)
    {
        let name = s.project.setup(p).map_or(p, |x| x.name.as_str());
        o.push((p.to_owned(), data(name)));
    }
    RowVm {
        key: "based_on".to_owned(),
        label: tr("setup-based-on"),
        widget: RowWidget::Choice(o),
        value: r.based_on.clone().unwrap_or_default(),
        origin: OriginVm::default(),
        pick: None,
        help: None,
    }
}

/// The groups of a Setup's rows, without where their values come from.
fn plain_groups(s: &Snapshot, r: &ResolvedSetup, post: &str) -> Vec<GroupVm> {
    let unit = s.project.units;
    if r.kind == SetupKind::Sheet {
        // No bodies, orientation or stock: a Sheet has no model.
        return vec![
            general_group(s, r, post),
            sheet::group(r, unit),
            sheet::zero_group(r),
            clearance_group(r, unit),
            fixtures::group(r, unit),
        ];
    }
    vec![
        general_group(s, r, post),
        bodies_group(s, r),
        orientation_group(s, r),
        stock_group(s, r, unit),
        zero_group(r, unit),
        clearance_group(r, unit),
        fixtures::group(r, unit),
        geometry_group(s, r),
    ]
}

impl SetupVm {
    /// The inspector of Setup `r`; `post` is the post chosen for Post.
    pub fn new(s: &Snapshot, r: &ResolvedSetup, post: &str) -> SetupVm {
        let toolpaths = s.project.setup(&r.id).map_or(0, |x| x.toolpaths.len());
        SetupVm {
            id: r.id.clone(),
            title: data(&r.name),
            groups: {
                let mut groups = plain_groups(s, r, post);
                inheritance(s, r, post, &mut groups);
                for row in groups.iter_mut().flat_map(|g| &mut g.rows) {
                    if row.help.is_none() {
                        let unit = match row.widget {
                            RowWidget::Number { unit } => unit,
                            _ => None,
                        };
                        let kind = r.kind;
                        row.help = sheet_help(&row.key)
                            .filter(|_| kind == SetupKind::Sheet)
                            .or_else(|| row_help(&row.key, kind.is_rotary()))
                            .and_then(|id| help_text(id, unit));
                    }
                }
                groups
            },
            info: {
                let mut info = vec![(tr("setup-toolpaths"), toolpaths.to_string())];
                // How the project's machine changes tools (#80); Edit
                // machine… changes it.
                if let Some(m) = s.machines.iter().find(|c| c.reference == r.machine) {
                    info.push((
                        tr("setup-tool-change"),
                        tr(crate::vm::machines::style_label_id(m.tool_change)),
                    ));
                }
                info
            },
            diagnostics: unsupported_axis_note(s, r)
                .into_iter()
                .chain(work_offset_note(s, r, post))
                .chain(post_axis_note(s, r, post))
                .chain(r.diagnostics.iter().map(DiagVm::of))
                .chain(
                    s.setup_notes
                        .get(&r.id)
                        .into_iter()
                        .flatten()
                        .map(DiagVm::of),
                )
                .collect(),
        }
    }
}

/// The help id of a row that a Sheet has alone, or that means something
/// else on it: clamps are measured from the sheet and not from the zero.
fn sheet_help(key: &str) -> Option<&'static str> {
    let parts: Vec<&str> = key.split('.').collect();
    Some(match parts.as_slice() {
        ["kind"] => "help-setup-kind-sheet",
        ["sheet", "width"] => "help-setup-sheet-width",
        ["sheet", "length"] => "help-setup-sheet-length",
        ["sheet", "thickness"] => "help-setup-sheet-thickness",
        ["cut_through"] => "help-setup-cut_through",
        ["zero", "place"] => "help-setup-sheet-zero-place",
        ["zero", "z"] => "help-setup-sheet-zero-z",
        ["clearance", "offset"] => "help-setup-sheet-clearance",
        ["fixtures", _, "min", _] => "help-setup-sheet-fixture-min",
        ["fixtures", _, "max", _] => "help-setup-sheet-fixture-max",
        _ => return None,
    })
}

/// The help id of Setup row `key` (#24); the rotary orientation rows
/// bring their own, naming the machine's axis.
fn row_help(key: &str, rotary: bool) -> Option<&'static str> {
    let parts: Vec<&str> = key.split('.').collect();
    Some(match parts.as_slice() {
        ["based_on"] => "help-setup-based_on",
        ["name"] => "help-setup-name",
        ["kind"] => "help-setup-kind",
        ["material"] => "help-setup-material",
        ["work_offset"] => "help-setup-work_offset",
        ["index_angle"] => "help-setup-index_angle",
        ["bodies", "all"] => "help-setup-bodies-all",
        ["bodies", _] => "help-setup-bodies-one",
        ["orientation", "tool_axis"] => "help-setup-tool_axis",
        ["orientation", "x_axis"] => "help-setup-x_axis",
        ["stock", "kind"] => "help-setup-stock-kind",
        ["stock", "margin", "0"] => "help-setup-stock-margin-0",
        ["stock", "margin", "1"] => "help-setup-stock-margin-1",
        ["stock", "margin", "2"] => "help-setup-stock-margin-2",
        ["stock", "size", _] => "help-setup-stock-size",
        ["stock", "radius"] => "help-setup-stock-radius",
        ["stock", "length"] => "help-setup-stock-length",
        ["stock", "body"] => "help-setup-stock-body",
        ["zero", "choice"] if rotary => "help-setup-zero-choice-rotary",
        ["zero", "choice"] => "help-setup-zero-choice",
        ["zero", "point", _] => "help-setup-zero-point",
        ["zero", "at"] => "help-setup-zero-at",
        ["clearance", "offset"] => "help-setup-clearance-offset",
        ["clearance", "radius"] => "help-setup-clearance-radius",
        ["fixtures"] => "help-setup-fixtures",
        ["fixtures", "local"] => "help-setup-fixtures-local",
        ["fixtures", "add"] if rotary => "help-setup-fixtures-add-rotary",
        ["fixtures", "add"] => "help-setup-fixtures-add",
        ["fixtures", "clear"] => "help-setup-fixtures-clear",
        ["fixtures", _, "remove"] => "help-setup-fixtures-remove",
        ["fixtures", _, "diameter"] => "help-setup-fixture-diameter",
        ["fixtures", _, "length"] => "help-setup-fixture-length",
        ["fixtures", _, "tip_diameter"] => "help-setup-fixture-tip_diameter",
        ["fixtures", _, "min", _] => "help-setup-fixture-min",
        ["fixtures", _, "max", _] => "help-setup-fixture-max",
        ["fixtures", _, "opens"] => "help-setup-fixture-opens",
        ["fixtures", _, "opening"] => "help-setup-fixture-opening",
        ["fixtures", _, "width"] => "help-setup-fixture-width",
        ["fixtures", _, "height"] => "help-setup-fixture-height",
        ["fixtures", _, "thickness"] => "help-setup-fixture-thickness",
        ["fixtures", _, "depth"] => "help-setup-fixture-depth",
        ["fixtures", _, "turns"] => "help-setup-fixture-turns",
        ["scale", "all"] => "help-setup-scale-all",
        ["scale", _] => "help-setup-scale-axis",
        ["mirror", _] => "help-setup-mirror-axis",
        _ => return None,
    })
}

/// `(id, label)` of every body of the project's sources, in order.
fn project_bodies(s: &Snapshot) -> impl Iterator<Item = (String, String)> + '_ {
    s.project.geometry.iter().flat_map(|g| {
        g.bodies.iter().map(|b| {
            let label = match &b.name {
                Some(n) => format!("{n} ({})", b.id),
                None => b.id.clone(),
            };
            (b.id.clone(), data(&label))
        })
    })
}

fn all_body_ids(s: &Snapshot) -> Vec<String> {
    project_bodies(s).map(|(id, _)| id).collect()
}

fn check_row(key: String, label: String, on: bool, pick: Option<SetupPick>) -> RowVm {
    RowVm {
        key,
        label,
        widget: RowWidget::Check,
        value: on.to_string(),
        origin: OriginVm::default(),
        pick,
        help: None,
    }
}

/// The bodies the Setup machines: All bodies, or one check box per body.
fn bodies_group(s: &Snapshot, r: &ResolvedSetup) -> GroupVm {
    let mut rows = vec![check_row(
        "bodies.all".to_owned(),
        tr("setup-bodies-all"),
        r.geometry.bodies.is_none(),
        Some(SetupPick::Bodies),
    )];
    for (id, label) in project_bodies(s) {
        let on = r.geometry.bodies.as_ref().is_none_or(|b| b.contains(&id));
        rows.push(check_row(format!("bodies.{id}"), label, on, None));
    }
    GroupVm {
        id: "setup-bodies",
        label: tr("setup-bodies"),
        rows,
    }
}

const AXIS_NAMES: [&str; 3] = ["X", "Y", "Z"];

/// Scale and mirror of the model about its origin, per axis.
fn geometry_group(_s: &Snapshot, r: &ResolvedSetup) -> GroupVm {
    let k = r.geometry.scale.map_or([1.0; 3], |k| k.map(|n| n.v));
    // One factor for every axis comes first: STEP solids take no other.
    let same = k[0] == k[1] && k[1] == k[2];
    let mut rows = vec![RowVm {
        key: "scale.all".to_owned(),
        label: tr("setup-scale-all"),
        widget: RowWidget::Number { unit: None },
        value: if same { fmt_num(k[0]) } else { String::new() },
        origin: OriginVm::default(),
        pick: None,
        help: None,
    }];
    // A file with a factor per axis shows them; the bodies decide whether
    // the frame accepts them.
    for (i, n) in AXIS_NAMES.into_iter().enumerate().filter(|_| !same) {
        let v = k[i];
        rows.push(RowVm {
            key: format!("scale.{i}"),
            label: tr_args("setup-scale-axis", &[("axis", n)]),
            widget: RowWidget::Number { unit: None },
            value: fmt_num(v),
            origin: OriginVm::default(),
            pick: None,
            help: None,
        });
    }
    for (i, n) in AXIS_NAMES.into_iter().enumerate() {
        let on = r.geometry.mirror.is_some_and(|m| m[i]);
        rows.push(check_row(
            format!("mirror.{i}"),
            tr_args("setup-mirror-axis", &[("axis", n)]),
            on,
            None,
        ));
    }
    GroupVm {
        id: "setup-geometry",
        label: tr("setup-geometry"),
        rows,
    }
}

/// The text of a pick as a dropdown value: `+Z`, `face:<id>`, `edge:<id>`.
fn pick_value(p: &AxisPick) -> String {
    match p {
        AxisPick::Axis(a) => a.as_str().to_owned(),
        AxisPick::Face(id) => format!("face:{id}"),
        AxisPick::Edge(id) => format!("edge:{id}"),
    }
}

fn parse_pick(text: &str) -> Option<AxisPick> {
    if let Some(id) = text.strip_prefix("face:") {
        return Some(AxisPick::Face(id.to_owned()));
    }
    if let Some(id) = text.strip_prefix("edge:") {
        return Some(AxisPick::Edge(id.to_owned()));
    }
    AxisDir::ALL
        .into_iter()
        .find(|a| a.as_str() == text)
        .map(AxisPick::Axis)
}

/// One orientation direction: the model axes `offer` keeps, the current
/// pick (shown even when `offer` drops it), and `none` as the empty choice
/// when given.
fn axis_row(
    (key, label, role): (&str, String, SetupPick),
    current: Option<&AxisPick>,
    none: Option<String>,
    offer: &dyn Fn(&AxisPick) -> bool,
) -> RowVm {
    let mut o: Vec<(String, String)> = Vec::new();
    if let Some(n) = none {
        o.push((String::new(), n));
    }
    for a in AxisDir::ALL {
        let pick = AxisPick::Axis(a);
        if offer(&pick) || current == Some(&pick) {
            let name = tr_args("orientation-axis", &[("axis", a.as_str())]);
            o.push((a.as_str().to_owned(), name));
        }
    }
    let value = current.map(pick_value).unwrap_or_default();
    match current {
        Some(AxisPick::Face(id)) => {
            o.push((value.clone(), tr_args("orientation-face", &[("id", id)])));
        }
        Some(AxisPick::Edge(id)) => {
            o.push((value.clone(), tr_args("orientation-edge", &[("id", id)])));
        }
        _ => {}
    }
    RowVm {
        key: key.to_owned(),
        label,
        widget: RowWidget::Choice(o),
        value,
        origin: OriginVm::default(),
        pick: Some(role),
        help: None,
    }
}

/// A direction this close to the rotary axis counts as along it: cos 1°.
/// Such a direction gives no A = 0 (spec 03 §3.9.3).
const ALONG_AXIS_COS: f64 = 0.999_847_695_156_391_3;

/// What A = 0 is when `a_zero_toward` is not given.
const DEFAULT_A_ZERO: AxisPick = AxisPick::Axis(AxisDir::PosZ);

/// The direction in the work frame of pick `p` of Setup `setup`, from its
/// scene; `None` when the scene does not have it.
fn work_dir(s: &Snapshot, setup: &str, p: &AxisPick) -> Option<[f64; 3]> {
    let scene = s.scenes.get(setup)?;
    let d = match p {
        AxisPick::Axis(a) => {
            let v = a.vector();
            let i = v.iter().position(|c| *c != 0.0)?;
            scene.model_axes?[i].map(|c| c * v[i] as f32)
        }
        AxisPick::Face(id) => {
            let i = scene.faces.iter().position(|f| f == id)?;
            (*scene.face_dirs.get(i)?)?
        }
        AxisPick::Edge(id) => {
            let i = scene.edge_ids.iter().position(|e| e == id)?;
            (*scene.edge_dirs.get(i)?)?
        }
    };
    Some(d.map(f64::from))
}

/// Whether directions `a` and `b` of Setup `setup` lie along one line;
/// `None` when the scene cannot tell (a face or edge of a frame that
/// failed). Model axes are compared exactly; others within 1°.
fn along(s: &Snapshot, setup: &str, a: &AxisPick, b: &AxisPick) -> Option<bool> {
    if let (AxisPick::Axis(x), AxisPick::Axis(y)) = (a, b) {
        let dot: f64 = x.vector().iter().zip(y.vector()).map(|(p, q)| p * q).sum();
        return Some(dot != 0.0);
    }
    let (u, v) = (work_dir(s, setup, a)?, work_dir(s, setup, b)?);
    let dot: f64 = u.iter().zip(v).map(|(p, q)| p * q).sum();
    let sq = |w: [f64; 3]| w.iter().map(|c| c * c).sum::<f64>();
    let len = (sq(u) * sq(v)).sqrt();
    (len > 0.0).then(|| dot.abs() >= ALONG_AXIS_COS * len)
}

/// Whether A = 0 toward `zero` (`None` is the default, +Z) lies along
/// rotary axis `axis`, and so gives no A = 0.
fn a_zero_along(s: &Snapshot, setup: &str, axis: &AxisPick, zero: Option<&AxisPick>) -> bool {
    along(s, setup, axis, zero.unwrap_or(&DEFAULT_A_ZERO)) == Some(true)
}

/// The A = 0 direction once the rotary axis is `axis`: `current` while it
/// is square to the axis, else the default (+Z), else the first model axis
/// square to the axis.
fn a_zero_for(
    s: &Snapshot,
    setup: &str,
    axis: &AxisPick,
    current: Option<AxisPick>,
) -> Option<AxisPick> {
    if !a_zero_along(s, setup, axis, current.as_ref()) {
        return current;
    }
    if !a_zero_along(s, setup, axis, None) {
        return None;
    }
    AxisDir::ALL
        .into_iter()
        .map(AxisPick::Axis)
        .find(|p| along(s, setup, axis, p) == Some(false))
        .or(current)
}

/// The machine's rotary axis as a Setup sees it.
#[derive(Clone, PartialEq, Debug)]
enum MachineRotary<'a> {
    /// An axis parallel to X: the one FluutCAM uses.
    AlongX(&'a RotaryAxisName),
    /// The machine has rotary axes, none of them parallel to X.
    Unsupported(&'a RotaryAxisName),
    /// A machine without a rotary axis, or one that is no longer in the
    /// library.
    Unknown,
}

fn machine_rotary<'a>(s: &'a Snapshot, r: &ResolvedSetup) -> MachineRotary<'a> {
    let Some(m) = s.machines.iter().find(|c| c.reference == r.machine) else {
        return MachineRotary::Unknown;
    };
    if let Some(a) = m.rotary_axes.iter().find(|a| a.parallel_to == "X") {
        return MachineRotary::AlongX(a);
    }
    m.rotary_axes
        .first()
        .map_or(MachineRotary::Unknown, MachineRotary::Unsupported)
}

/// A warning when the post chosen for Post cannot write the Setup's work
/// offset (#82): posting with it is refused.
fn work_offset_note(s: &Snapshot, r: &ResolvedSetup, post: &str) -> Option<DiagVm> {
    let offsets = post_offsets(s, post)?;
    if offsets.find(&r.work_offset).is_some() {
        return None;
    }
    let d = Diagnostic::warning(
        "setup.work_offset.post",
        format!(
            "the post {post} cannot write the work offset {}; posting with it is refused",
            r.work_offset
        ),
    );
    Some(DiagVm {
        text: tr_args(
            "setup-work-offset-not-offered",
            &[
                ("post", post),
                ("offset", &r.work_offset),
                ("offsets", &offsets.describe()),
            ],
        ),
        ..DiagVm::of(&d)
    })
}

/// A warning when the post chosen for Post does not have the machine's
/// rotary axis and the Setup turns it (#88): posting with it is refused.
fn post_axis_note(s: &Snapshot, r: &ResolvedSetup, post: &str) -> Option<DiagVm> {
    let turns = match r.kind {
        SetupKind::ThreeAxis | SetupKind::Sheet => false,
        SetupKind::Rotary => true,
        SetupKind::Indexed => r.index_angle.rem_euclid(360.0) != 0.0,
    };
    let MachineRotary::AlongX(a) = machine_rotary(s, r) else {
        return None;
    };
    let letter = RotaryLetter::from_name(&a.name)?;
    let p = s.posts.iter().find(|p| p.id == post)?;
    if !turns || p.rotary.contains(&letter) {
        return None;
    }
    let axis = letter.as_str();
    let d = Diagnostic::warning(
        "setup.rotary_axis.post",
        format!("the post {post} has no {axis} axis; posting with it is refused"),
    );
    Some(DiagVm {
        text: tr_args("setup-post-no-axis", &[("post", post), ("axis", axis)]),
        ..DiagVm::of(&d)
    })
}

/// The note a rotary or indexed Setup shows when its machine's rotary axes
/// all turn about another linear axis than X.
fn unsupported_axis_note(s: &Snapshot, r: &ResolvedSetup) -> Option<DiagVm> {
    if !r.kind.is_rotary() {
        return None;
    }
    let MachineRotary::Unsupported(a) = machine_rotary(s, r) else {
        return None;
    };
    let d = Diagnostic::warning(
        "setup.machine.rotary_axis",
        format!(
            "the machine's rotary axis {} turns about {}; only an axis parallel to X is supported",
            a.name, a.parallel_to
        ),
    );
    Some(DiagVm {
        text: tr_args(
            "setup-machine-rotary-unsupported",
            &[("axis", &a.name), ("linear", &a.parallel_to)],
        ),
        ..DiagVm::of(&d)
    })
}

/// Which model direction is up (and along X), or the rotary axis (spec 03
/// §3.9.3). The frame, and so the viewport, follows.
fn orientation_group(s: &Snapshot, r: &ResolvedSetup) -> GroupVm {
    let all = |_: &AxisPick| true;
    let rows = match &r.orientation {
        Orientation::ThreeAxis { tool_axis, x_axis } => vec![
            axis_row(
                (
                    "orientation.tool_axis",
                    tr("orientation-tool-axis"),
                    SetupPick::ToolAxis,
                ),
                Some(tool_axis),
                None,
                &all,
            ),
            axis_row(
                (
                    "orientation.x_axis",
                    tr("orientation-x-axis"),
                    SetupPick::XAxis,
                ),
                Some(x_axis),
                None,
                &all,
            ),
        ],
        Orientation::Rotary {
            rotary_axis,
            a_zero_toward,
        } => {
            // The work frame lays the model direction along its X, which is
            // the machine's axis parallel to X: A unless the machine names
            // it otherwise.
            let (axis, linear) = match machine_rotary(s, r) {
                MachineRotary::AlongX(a) => (a.name.as_str(), a.parallel_to.as_str()),
                _ => ("A", "X"),
            };
            let names = [("axis", axis), ("linear", linear)];
            // A = 0 offers what is not along the rotary axis; the current
            // value shows even when it is (a file can hold one, and the
            // frame reports it).
            let square = |p: &AxisPick| !a_zero_along(s, &r.id, rotary_axis, Some(p));
            let default = (a_zero_toward.is_none() || !a_zero_along(s, &r.id, rotary_axis, None))
                .then(|| tr("orientation-default-z"));
            let mut along_row = axis_row(
                (
                    "orientation.rotary_axis",
                    tr_args("orientation-rotary-axis-along", &names),
                    SetupPick::RotaryAxis,
                ),
                Some(rotary_axis),
                None,
                &all,
            );
            along_row.help = Some(tr_args("orientation-rotary-axis-help", &names));
            let mut zero = axis_row(
                (
                    "orientation.a_zero_toward",
                    tr("orientation-a-zero"),
                    SetupPick::AZero,
                ),
                a_zero_toward.as_ref(),
                default,
                &square,
            );
            zero.help = Some(tr_args("orientation-a-zero-help", &names));
            vec![along_row, zero]
        }
    };
    GroupVm {
        id: "setup-orientation",
        label: tr("setup-orientation"),
        rows,
    }
}

/// The orientation with direction `role` replaced by `pick` (`None` clears
/// the optional A = 0 direction). A new rotary axis brings an A = 0 square
/// to it in the same edit; an A = 0 along the rotary axis is refused.
fn orientation_with(
    s: &Snapshot,
    r: &ResolvedSetup,
    role: SetupPick,
    pick: Option<AxisPick>,
) -> Result<Orientation, String> {
    let no_field = || NO_FIELD.to_owned();
    Ok(match (r.orientation.clone(), role) {
        (Orientation::ThreeAxis { x_axis, .. }, SetupPick::ToolAxis) => Orientation::ThreeAxis {
            tool_axis: pick.ok_or_else(no_field)?,
            x_axis,
        },
        (Orientation::ThreeAxis { tool_axis, .. }, SetupPick::XAxis) => Orientation::ThreeAxis {
            tool_axis,
            x_axis: pick.ok_or_else(no_field)?,
        },
        (Orientation::Rotary { a_zero_toward, .. }, SetupPick::RotaryAxis) => {
            let rotary_axis = pick.ok_or_else(no_field)?;
            Orientation::Rotary {
                a_zero_toward: a_zero_for(s, &r.id, &rotary_axis, a_zero_toward),
                rotary_axis,
            }
        }
        (Orientation::Rotary { rotary_axis, .. }, SetupPick::AZero) => {
            if a_zero_along(s, &r.id, &rotary_axis, pick.as_ref()) {
                return Err(tr("orientation-a-zero-along"));
            }
            Orientation::Rotary {
                rotary_axis,
                a_zero_toward: pick,
            }
        }
        _ => return Err(no_field()),
    })
}

fn orientation_edit(setup: &str, o: Orientation) -> Edit {
    let mut t = Setup::new(setup, "");
    t.orientation = Some(o);
    let text = setup_field_text(&t, "orientation");
    Edit::set_setup_field(setup, "orientation", text.as_deref())
}

/// The edit that sets the Setup's bodies: `Err(true)` is "all bodies",
/// `Err(false)` the same list written out, `Ok((id, on))` adds or removes
/// one body.
fn bodies_edit(
    snap: &Snapshot,
    r: &ResolvedSetup,
    change: Result<(&str, bool), bool>,
) -> Result<Edit, String> {
    let all = all_body_ids(snap);
    let mut list = r.geometry.bodies.clone().unwrap_or_else(|| all.clone());
    let bodies = match change {
        Err(true) => None,
        // The list as it is: a body left out meanwhile stays out.
        Err(false) => Some(list),
        Ok((id, on)) => {
            if on && !list.iter().any(|b| b == id) {
                list.push(id.to_owned());
            } else if !on {
                list.retain(|b| b != id);
            }
            if list.is_empty() {
                return Err(tr("setup-bodies-one"));
            }
            // In the order of the model; every body is "all".
            list.sort_by_key(|b| all.iter().position(|a| a == b));
            (list != all).then_some(list)
        }
    };
    Ok(geometry_edit(
        r,
        GeometrySel {
            bodies,
            scale: r.geometry.scale,
            mirror: r.geometry.mirror,
        },
    ))
}

/// The edit that writes the Setup's `geometry` field as `g`.
fn geometry_edit(r: &ResolvedSetup, g: GeometrySel) -> Edit {
    let plain = g.bodies.is_none() && g.scale.is_none() && g.mirror.is_none();
    let mut t = Setup::new(&r.id, "");
    t.geometry = Some(g);
    // A child writes `{}` to override its parent's bodies.
    let text = (!plain || r.based_on.is_some())
        .then(|| setup_field_text(&t, "geometry"))
        .flatten();
    Edit::set_setup_field(&r.id, "geometry", text.as_deref())
}

/// The edit of a scale or mirror row: `scale.<i>` takes a non-zero number
/// (all ones is no scale), `mirror.<i>` takes `true` or `false`.
fn scale_mirror_edit(
    r: &ResolvedSetup,
    key: &str,
    text: &str,
    number: &dyn Fn() -> Result<Num, String>,
) -> Result<Edit, String> {
    let (what, i) = key.split_once('.').ok_or(NO_FIELD)?;
    let mut g = r.geometry.clone();
    if key == "scale.all" {
        let v = number()?;
        if v.v == 0.0 {
            return Err(tr("setup-entry-nonzero"));
        }
        g.scale = (v.v != 1.0).then_some([v; 3]);
        return Ok(geometry_edit(r, g));
    }
    let i = axis(i).ok_or(NO_FIELD)?;
    match what {
        "scale" => {
            let v = number()?;
            if v.v == 0.0 {
                return Err(tr("setup-entry-nonzero"));
            }
            let mut k = g.scale.unwrap_or([Num::int(1); 3]);
            k[i] = v;
            g.scale = k.iter().any(|n| n.v != 1.0).then_some(k);
        }
        "mirror" => {
            let mut m = g.mirror.unwrap_or([false; 3]);
            m[i] = text == "true";
            g.mirror = m.contains(&true).then_some(m);
        }
        _ => return Err(NO_FIELD.to_owned()),
    }
    Ok(geometry_edit(r, g))
}

/// The body a picked face, edge or body belongs to.
pub fn body_of(sel: &Sel) -> Option<String> {
    let id = sel.id();
    let stem = id
        .strip_prefix("f-")
        .or_else(|| id.strip_prefix("e-"))
        .or_else(|| id.strip_prefix("b-"))?;
    let stem = stem.rsplit_once('.').map_or(stem, |(a, _)| a);
    Some(format!("b-{stem}"))
}

/// What a pick on the model changes for `role` of Setup `setup`: a body
/// picked is left out if the window shows it machined, else taken in; the
/// others take a face or an edge.
///
/// # Errors
///
/// A message when the change is refused.
pub fn setup_pick_change(
    snap: &Snapshot,
    setup: &str,
    role: SetupPick,
    sel: &Sel,
) -> Result<crate::jobs::Edit, String> {
    let (key, text) = match role {
        SetupPick::Bodies => {
            let r = resolve_setup(&snap.project, setup).map_err(|d| diagnostic(&d))?;
            let body = body_of(sel).ok_or(NO_FIELD)?;
            let included = r.geometry.bodies.as_ref().is_none_or(|b| b.contains(&body));
            (format!("bodies.{body}"), (!included).to_string())
        }
        SetupPick::StockBody => ("stock.body".to_owned(), body_of(sel).ok_or(NO_FIELD)?),
        role => {
            let pick = match sel {
                Sel::Face(id) => AxisPick::Face(id.clone()),
                Sel::Edge(id) => AxisPick::Edge(id.clone()),
                Sel::Body(_) => return Err(NO_FIELD.to_owned()),
            };
            (direction_row(role)?.to_owned(), pick_value(&pick))
        }
    };
    crate::change::setup_entry(snap, setup, &key, &text)
}

/// What setting orientation direction `role` of Setup `setup` to the model
/// axis `dir` changes: what choosing it in the row's dropdown does, and what
/// a click on that axis of the viewport triad does (#18).
///
/// # Errors
///
/// A message when the change is refused.
pub fn setup_axis_change(
    snap: &Snapshot,
    setup: &str,
    role: SetupPick,
    dir: AxisDir,
) -> Result<crate::jobs::Edit, String> {
    let text = pick_value(&AxisPick::Axis(dir));
    crate::change::setup_entry(snap, setup, direction_row(role)?, &text)
}

/// The row of a Setup's direction.
fn direction_row(role: SetupPick) -> Result<&'static str, String> {
    Ok(match role {
        SetupPick::ToolAxis => "orientation.tool_axis",
        SetupPick::XAxis => "orientation.x_axis",
        SetupPick::RotaryAxis => "orientation.rotary_axis",
        SetupPick::AZero => "orientation.a_zero_toward",
        SetupPick::Bodies | SetupPick::StockBody => return Err(NO_FIELD.to_owned()),
    })
}

fn zero_from(choice: &str, r: &ResolvedSetup) -> Option<ZeroSpec> {
    Some(match choice {
        "top_centre" => ZeroSpec::StockTopCentre,
        "point" => match &r.zero {
            ZeroSpec::Point(p) => ZeroSpec::Point(*p),
            _ => ZeroSpec::Point([Num::float(0.0); 3]),
        },
        "stock_left" => ZeroSpec::OnAxis {
            x: AxisX::StockLeft,
        },
        "stock_right" => ZeroSpec::OnAxis {
            x: AxisX::StockRight,
        },
        "at" => match &r.zero {
            ZeroSpec::OnAxis { x: AxisX::At(v) } => ZeroSpec::OnAxis { x: AxisX::At(*v) },
            _ => ZeroSpec::OnAxis {
                x: AxisX::At(Num::float(0.0)),
            },
        },
        c => {
            let (place, name) = c.split_once('.')?;
            let at = Corner::ALL.into_iter().find(|x| x.as_str() == name)?;
            match place {
                "top" => ZeroSpec::StockTopCorner(at),
                "bottom" => ZeroSpec::StockBottomCorner(at),
                _ => return None,
            }
        }
    })
}

/// The stock box of the Setup's scene, as `(x, y, z)` sizes in mm, rounded
/// to a thousandth: what a size or a cylinder starts from.
fn stock_box(s: &Snapshot, setup: &str) -> Option<[f64; 3]> {
    let b = s.scenes.get(setup)?.stock?;
    Some(std::array::from_fn(|i| {
        (f64::from(b.max[i] - b.min[i]) * 1000.0).round() / 1000.0
    }))
}

fn stock_from(kind: &str, s: &Snapshot, r: &ResolvedSetup) -> Option<StockSpec> {
    let own = r.stock.clone().filter(|x| x.kind() != "from_previous");
    let current = own.or_else(|| r.carried_stock.clone());
    Some(match kind {
        "margin" => StockSpec::Block {
            margin: Some(match current {
                Some(StockSpec::Block {
                    margin: Some(m), ..
                }) => m,
                _ => DEFAULT_STOCK_MARGIN.map(Num::int),
            }),
            size: None,
        },
        "size" => StockSpec::Block {
            margin: None,
            size: Some(match current {
                Some(StockSpec::Block { size: Some(v), .. }) => v,
                _ => stock_box(s, &r.id)
                    .unwrap_or([100.0, 100.0, 20.0])
                    .map(Num::float),
            }),
        },
        "cylinder" => match current {
            Some(c @ StockSpec::Cylinder { .. }) => c,
            _ => {
                let b = stock_box(s, &r.id).unwrap_or([100.0, 50.0, 50.0]);
                StockSpec::Cylinder {
                    radius: Num::float(b[1].max(b[2]) / 2.0),
                    length: Num::float(b[0]),
                }
            }
        },
        "from_previous" => StockSpec::FromPrevious,
        "body" => {
            // One the Setup does not machine; else the first.
            let all = all_body_ids(s);
            let machined = r.geometry.bodies.clone().unwrap_or_else(|| all.clone());
            let body = all
                .iter()
                .find(|b| !machined.contains(b))
                .or_else(|| all.first())?
                .clone();
            StockSpec::Body { body }
        }
        _ => return None,
    })
}

const NO_FIELD: &str = "no such field";

/// The stock after an entry in row `key`.
fn stock_entry(
    r: &ResolvedSetup,
    key: &str,
    length: &dyn Fn() -> Result<Num, String>,
) -> Result<StockSpec, String> {
    let positive = || {
        length().and_then(|v| {
            if v.v > 0.0 {
                Ok(v)
            } else {
                Err(tr("setup-entry-positive"))
            }
        })
    };
    let mut st = r.stock.clone().unwrap_or_default();
    match (key, &mut st) {
        ("stock.radius", StockSpec::Cylinder { radius, .. }) => *radius = positive()?,
        ("stock.length", StockSpec::Cylinder { length: l, .. }) => *l = positive()?,
        (k, StockSpec::Block { margin, size }) => {
            let (what, i) = k
                .strip_prefix("stock.")
                .and_then(|k| k.split_once('.'))
                .ok_or(NO_FIELD)?;
            let i = axis(i).ok_or(NO_FIELD)?;
            match what {
                "margin" => {
                    let v = length()?;
                    if v.v < 0.0 {
                        return Err(tr("setup-entry-not-negative"));
                    }
                    margin.get_or_insert([Num::float(0.0); 3])[i] = v;
                }
                "size" => size.get_or_insert([Num::float(0.0); 3])[i] = positive()?,
                _ => return Err(NO_FIELD.to_owned()),
            }
        }
        _ => return Err(NO_FIELD.to_owned()),
    }
    Ok(st)
}

fn axis(k: &str) -> Option<usize> {
    k.parse::<usize>().ok().filter(|i| *i < 3)
}

/// The edit for a new value of row `key`, or why it is not one. `text` is
/// the entry, or the value of the option chosen.
///
/// # Errors
///
/// A message for display under the row.
pub fn setup_edit(snap: &Snapshot, setup: &str, key: &str, text: &str) -> Result<Edit, String> {
    let r = resolve_setup(&snap.project, setup).map_err(|d| diagnostic(&d))?;
    let unit = snap.project.units;
    let text = text.trim();
    let eval = |kind: FieldKind| {
        evaluate(text, EntryUnit::of(kind, unit), None)
            .map(Num::float)
            .map_err(|e| {
                tr_args(
                    "inspector-invalid-entry",
                    &[("text", &format!("{text} ({e})"))],
                )
            })
    };
    let length = || eval(FieldKind::Length);
    if text == INHERIT {
        return inherit_edit(snap, &r, key);
    }
    let mut t = Setup::new(setup, "");
    let field = match key.split_once('.').map_or(key, |(a, _)| a) {
        "kind" => return kind_edit(snap, &r, text),
        "based_on" => {
            let parent = (!text.is_empty()).then_some(text);
            return based_on::base_on_edit(snap, setup, parent);
        }
        "bodies" => {
            let on = text == "true";
            return match key.strip_prefix("bodies.") {
                Some("all") => bodies_edit(snap, &r, Err(on)),
                Some(id) => bodies_edit(snap, &r, Ok((id, on))),
                None => Err(NO_FIELD.to_owned()),
            };
        }
        "fixtures" => return fixtures::edit(snap, &r, key, text, &length),
        "sheet" | "cut_through" | "zero" if r.kind == SetupKind::Sheet => {
            return sheet::edit(&r, key, text, &length);
        }
        "scale" | "mirror" => return scale_mirror_edit(&r, key, text, &|| eval(FieldKind::Count)),
        "orientation" => {
            let role = match key {
                "orientation.tool_axis" => SetupPick::ToolAxis,
                "orientation.x_axis" => SetupPick::XAxis,
                "orientation.rotary_axis" => SetupPick::RotaryAxis,
                "orientation.a_zero_toward" => SetupPick::AZero,
                _ => return Err(NO_FIELD.to_owned()),
            };
            let pick = if text.is_empty() {
                None
            } else {
                Some(parse_pick(text).ok_or(NO_FIELD)?)
            };
            let o = orientation_with(snap, &r, role, pick)?;
            return Ok(orientation_edit(setup, o));
        }
        "name" => {
            if text.is_empty() {
                return Err(tr("setup-name-empty"));
            }
            t.name = text.to_owned();
            "name"
        }
        // An empty choice goes back to inherited or unset.
        "material" if text.is_empty() => {
            return Ok(Edit::set_setup_field(setup, "material", None));
        }
        "material" => {
            t.material = Some(text.to_owned());
            "material"
        }
        "work_offset" => {
            t.work_offset = Some(text.to_owned());
            "work_offset"
        }
        "index_angle" => {
            let mode = snap
                .project
                .setup(setup)
                .and_then(|x| x.index_angle.as_ref())
                .map_or(AngleMode::Absolute, |a| a.mode);
            t.index_angle = Some(IndexAngle {
                mode,
                value: eval(FieldKind::Angle)?,
            });
            "index_angle"
        }
        "stock" => {
            t.stock = Some(if key == "stock.kind" {
                stock_from(text, snap, &r).ok_or(NO_FIELD)?
            } else if key == "stock.body" {
                StockSpec::Body {
                    body: text.to_owned(),
                }
            } else {
                stock_entry(&r, key, &length)?
            });
            "stock"
        }
        "zero" => {
            t.zero = Some(match key {
                "zero.choice" => zero_from(text, &r).ok_or(NO_FIELD)?,
                "zero.at" => ZeroSpec::OnAxis {
                    x: AxisX::At(length()?),
                },
                k => {
                    let i = k
                        .strip_prefix("zero.point.")
                        .and_then(axis)
                        .ok_or(NO_FIELD)?;
                    let ZeroSpec::Point(mut p) = r.zero.clone() else {
                        return Err(NO_FIELD.to_owned());
                    };
                    p[i] = length()?;
                    ZeroSpec::Point(p)
                }
            });
            "zero"
        }
        "clearance" => {
            let v = length()?;
            t.clearance = Some(if key == "clearance.radius" {
                if v.v <= 0.0 {
                    return Err(tr("setup-entry-positive"));
                }
                ClearanceSpec::Cylinder { radius: v }
            } else {
                ClearanceSpec::Plane { offset: Some(v) }
            });
            "clearance"
        }
        _ => return Err(NO_FIELD.to_owned()),
    };
    Ok(Edit::set_setup_field(
        setup,
        field,
        setup_field_text(&t, field).as_deref(),
    ))
}

/// The edit that changes the kind of a Setup. Rotary and indexed share what
/// a Setup holds, so only `kind` is written. Crossing to or from three_axis
/// also writes what the other class needs (orientation, zero, stock and
/// clearance), as one undo step. Toolpaths the new kind does not allow keep
/// their place and show their validation.
fn kind_edit(snap: &Snapshot, r: &ResolvedSetup, text: &str) -> Result<Edit, String> {
    let kind = SetupKind::ALL
        .into_iter()
        .find(|k| k.as_str() == text)
        .ok_or(NO_FIELD)?;
    if kind != r.kind && (kind == SetupKind::Sheet || r.kind == SetupKind::Sheet) {
        return Err(NO_FIELD.to_owned());
    }
    if kind.is_rotary()
        && let Some(m) = snap.machines.iter().find(|c| c.reference == r.machine)
        && !m.rotary
    {
        return Err(tr_args("setup-kind-needs-rotary", &[("machine", &m.name)]));
    }
    let id = r.id.as_str();
    let mut edits = vec![Edit::set_setup_field(
        id,
        "kind",
        Some(&format!("\"{}\"", kind.as_str())),
    )];
    if kind.is_rotary() != r.kind.is_rotary() {
        let mut t = Setup::new(id, "");
        t.orientation = Some(default_orientation(kind));
        t.zero = Some(default_zero(kind));
        let stock = if r.stock == Some(StockSpec::FromPrevious) {
            None
        } else {
            let want = if kind.is_rotary() {
                "cylinder"
            } else {
                "margin"
            };
            stock_from(want, snap, r)
        };
        t.stock = stock;
        for field in ["orientation", "zero", "stock"] {
            if let Some(v) = setup_field_text(&t, field) {
                edits.push(Edit::set_setup_field(id, field, Some(&v)));
            }
        }
        edits.push(Edit::set_setup_field(id, "clearance", None));
    }
    if edits.len() == 1 {
        return Ok(edits.remove(0));
    }
    Ok(Edit::Group {
        label: format!("Change kind of {id}"),
        edits,
    })
}

/// The edit that makes row `key` take its value from the parent again: the
/// field is cleared. Taking the parent's kind also rewrites what the other
/// class of kind needs, as a change of kind does, in one undo step.
fn inherit_edit(snap: &Snapshot, r: &ResolvedSetup, key: &str) -> Result<Edit, String> {
    let field = field_of(key).ok_or(NO_FIELD)?;
    if field != "kind" {
        return Ok(reset_edit(&r.id, field));
    }
    let parent = r
        .based_on
        .as_deref()
        .and_then(|p| resolve_setup(&snap.project, p).ok())
        .ok_or(NO_FIELD)?;
    let unset = Edit::set_setup_field(&r.id, "kind", None);
    Ok(match kind_edit(snap, r, parent.kind.as_str())? {
        Edit::Group { label, mut edits } => {
            edits[0] = unset;
            Edit::Group { label, edits }
        }
        _ => unset,
    })
}

/// The edit that resets `field` to inherited.
pub fn reset_edit(setup: &str, field: &str) -> Edit {
    Edit::set_setup_field(setup, field, None)
}

pub mod based_on;
mod fixtures;
pub mod sheet;
pub use fixtures::FixtureKind;

#[cfg(test)]
mod tests;
