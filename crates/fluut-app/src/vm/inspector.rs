// SPDX-License-Identifier: MIT OR Apache-2.0

//! The inspector (D13 §4, S 08 §8.5), generated from the D15 field metadata.
//!
//! A toolpath shows the five groups of spec 03 §3.10.2 as tabs. Each field
//! has its label, its value in the project unit, its default when unset,
//! whether `visible_if` shows it, and the validation messages that name it.
//! A Setup has its own editor, [`super::setup`].

use super::entry::{EntryUnit, dimension, evaluate, length_unit};
use super::setup::SetupVm;
use super::visible::visible;
use super::{Selection, fmt_num};
use crate::jobs::Edit;
use crate::session::Snapshot;
use crate::text::{
    data, diagnostic, field_help_id, field_label, field_label_of, help_text, tr, tr_args,
};
use crate::vm::artwork::{ArtworkVm, ArtworksVm};
use crate::vm::tool_libs::ToolLibRow;
use crate::vm::tool_list::is_of_one_tool;
use crate::vm::tree::{parts, tool_name};
use fluut_i18n::{display_scale, unit_symbol};
use fluut_model::edit::Edit as ModelEdit;
use fluut_model::params::{ConstVal, DefaultRule, HeightRef, HeightSpec, height_toml};
use fluut_model::project::{DisplayUnit, SetupKind, TOOL_LIST, Toolpath, part_of, tool_list_field};
use fluut_model::resolve::preset_key;
use fluut_model::tools::{Tool, ToolShape, ToolStore};
use fluut_model::{
    Diagnostic, FieldKind, FieldMeta, Group, Num, PValue, Params, Sel, Severity, ToolpathTypeId,
};
pub use inlay::{DEPTHS, InlayGroup, InlayRow, InlayVm};
use std::collections::BTreeMap;
use std::path::Path;
pub use tools::{ToolEntryVm, ToolListVm};

mod inlay;
mod tools;

/// How a field is edited.
#[derive(Clone, PartialEq, Debug)]
pub enum Widget {
    /// Text entry with expressions; `unit` is the suffix shown.
    Number {
        unit: Option<&'static str>,
    },
    /// One of the options `(value, label)`.
    Enum {
        options: Vec<(String, String)>,
    },
    Bool,
    /// A reference and an offset. `refs` are `(value, label)`.
    Height {
        /// The height that the row comes to, in words: `Z -15.000`. None
        /// where it is not known, as for `Selection`.
        z: Option<String>,
        refs: Vec<(String, String)>,
        /// Empty for a height that is tied to the model.
        reference: String,
        /// What it is tied to, in words. Choosing one of `refs` unties it.
        tied: Option<String>,
        offset: String,
        unit: Option<&'static str>,
    },
    /// A selection, picked on the model.
    Selection {
        items: Vec<Sel>,
    },
    /// Free text.
    Text,
    /// `x y z` in the display unit, points separated by `;`.
    Points {
        unit: Option<&'static str>,
    },
    /// The list of tools, which the Tool tab shows in the place of the one
    /// tool ([`ToolpathVm::tools`]).
    Tools,
    ReadOnly,
}

#[derive(Clone, PartialEq, Debug)]
pub struct DiagVm {
    pub error: bool,
    pub code: String,
    pub text: String,
    /// Where it is, to go to.
    pub places: Box<[[f64; 3]]>,
}

impl DiagVm {
    pub(super) fn of(d: &Diagnostic) -> DiagVm {
        DiagVm {
            error: d.severity == Severity::Error,
            code: d.code.clone(),
            text: diagnostic(d),
            places: d.marks.places.clone().into(),
        }
    }

    /// [`DiagVm::of`], with the name of the tool in front when only one of
    /// several tools of a toolpath gives it.
    fn of_tool(d: &Diagnostic, s: &Snapshot) -> DiagVm {
        let mut out = DiagVm::of(d);
        let part = d.toolpath.as_deref().filter(|id| part_of(id).is_some());
        if let Some(t) = part.and_then(|id| s.toolpath(id)) {
            out.text = format!("{}: {}", tool_name(s, &t.tool), out.text);
        }
        out
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct FieldVm {
    /// `group.key` or `group.key.sub`.
    pub path: String,
    pub label: String,
    pub widget: Widget,
    /// Effective value: the local value, else the default. Numbers in the
    /// display unit, without the unit; empty when there is none.
    pub value: String,
    /// The field has a local value (it is written to the file).
    pub set: bool,
    /// "Default: …", shown when the field is unset.
    pub default_text: String,
    /// What the value comes to, shown under it.
    pub note: Option<String>,
    pub visible: bool,
    pub diagnostics: Vec<DiagVm>,
    /// What the setting does, for the (i) beside its name (#24); `None`
    /// only for a setting the locale files do not describe yet.
    pub help: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct TabVm {
    pub group: Group,
    pub label: String,
    pub fields: Vec<FieldVm>,
    pub errors: usize,
}

/// The tool dropdown of a toolpath.
#[derive(Clone, PartialEq, Debug)]
pub struct ToolChoiceVm {
    /// The reference the toolpath holds.
    pub value: String,
    /// `(reference, label)`.
    pub options: Vec<(String, String)>,
    /// Why the tool does not suit, under the dropdown.
    pub diagnostics: Vec<DiagVm>,
    /// What the choice does, for the (i) beside it.
    pub help: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ToolpathVm {
    pub id: String,
    pub title: String,
    /// Type, Setup and tool.
    pub subtitle: String,
    pub tool: ToolChoiceVm,
    /// The list it has instead of the one tool, or beside it.
    pub tools: Option<ToolListVm>,
    pub tabs: Vec<TabVm>,
    /// Diagnostics that name no field.
    pub general: Vec<DiagVm>,
}

/// A body of the model (#61): what it is and where it is used. Whether the
/// viewport shows it is a view state, which the widget reads.
#[derive(Clone, PartialEq, Debug)]
pub struct BodyVm {
    pub id: String,
    pub title: String,
    /// `(label, value)`.
    pub info: Vec<(String, String)>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum InspectorVm {
    Empty(String),
    Setup(SetupVm),
    Toolpath(ToolpathVm),
    /// Either half of an inlay: the values are of both (#147).
    Inlay(InlayVm),
    Body(BodyVm),
    Artwork(ArtworkVm),
    /// More than one.
    Artworks(ArtworksVm),
    /// The model as a whole (#72): `(label, value)`.
    Model(Vec<(String, String)>),
    ToolLibrary(ToolLibRow),
}

/// Each file of the model and how many bodies it gives.
fn model_info(s: &Snapshot) -> Vec<(String, String)> {
    s.project
        .geometry
        .iter()
        .map(|g| (data(&g.path), g.bodies.len().to_string()))
        .collect()
}

impl BodyVm {
    fn new(s: &Snapshot, id: &str) -> Option<BodyVm> {
        let (source, body) = s
            .project
            .geometry
            .iter()
            .find_map(|g| g.bodies.iter().find(|b| b.id == id).map(|b| (g, b)))?;
        let title = match &body.name {
            Some(n) if !n.is_empty() => data(n),
            _ => tr_args("browser-body", &[("id", id)]),
        };
        let setups: Vec<String> = s
            .project
            .setups
            .iter()
            .filter(|st| {
                fluut_model::setup::resolve_setup(&s.project, &st.id).is_ok_and(|r| {
                    if r.kind == SetupKind::Sheet {
                        let mut on =
                            (st.artwork.iter()).filter_map(|x| s.project.artwork(&x.artwork));
                        return on.any(|a| a.source() == Some(source.id.as_str()));
                    }
                    r.geometry
                        .bodies
                        .as_ref()
                        .is_none_or(|b| b.iter().any(|x| x == id))
                })
            })
            .map(|st| data(&st.name))
            .collect();
        let mut info = vec![
            (tr("body-file"), data(&source.path)),
            (tr("body-kind"), data(source.kind.as_str())),
            (tr("body-id"), data(id)),
        ];
        if let Some(scene) = &s.all_bodies
            && let Some(b) = scene.body_ids.iter().position(|x| x == id)
        {
            let n = scene.face_body.iter().filter(|x| **x as usize == b).count();
            info.push((tr("body-faces"), n.to_string()));
        }
        info.push((
            tr("body-setups"),
            if setups.is_empty() {
                tr("body-setups-none")
            } else {
                setups.join(", ")
            },
        ));
        Some(BodyVm {
            id: id.to_owned(),
            title,
            info,
        })
    }
}

/// Display unit symbol and scale of a field kind.
pub(crate) fn display(kind: FieldKind, unit: DisplayUnit) -> (Option<&'static str>, f64) {
    let (dim, unit) = (dimension(kind), length_unit(unit));
    let sym = unit_symbol(dim, unit);
    ((!sym.is_empty()).then_some(sym), display_scale(dim, unit))
}

pub(crate) fn num_text(v: f64, kind: FieldKind, unit: DisplayUnit) -> String {
    fmt_num(v / display(kind, unit).1)
}

pub(crate) fn num_with_unit(v: f64, kind: FieldKind, unit: DisplayUnit) -> String {
    match display(kind, unit).0 {
        Some("°") => format!("{}°", num_text(v, kind, unit)),
        Some(u) => format!("{} {u}", num_text(v, kind, unit)),
        None => num_text(v, kind, unit),
    }
}

fn point_text(p: &[Num; 3]) -> String {
    format!(
        "({}, {}, {})",
        fmt_num(p[0].v),
        fmt_num(p[1].v),
        fmt_num(p[2].v)
    )
}

/// What a height is tied to, in words: `Face at Z -15.000`, with the Z if it
/// is known.
fn tied_text(sel: &Sel, z: Option<f64>, unit: DisplayUnit) -> String {
    let what = crate::vm::height_pick::what(sel);
    match z {
        Some(z) => tr_args("height-tied", &[("what", &what), ("z", &z_text(z, unit))]),
        None => tr_args("height-tied-unknown", &[("what", &what)]),
    }
}

/// A Z of `z` mm in the project's unit: to the thousandth of a millimetre,
/// and never "-0.000".
pub fn z_text(z: f64, unit: DisplayUnit) -> String {
    let z = z / display(FieldKind::Length, unit).1;
    let (places, least) = match unit {
        DisplayUnit::Mm => (3, 5e-4),
        DisplayUnit::Inch => (4, 5e-5),
    };
    let z = if z.abs() < least { 0.0 } else { z };
    format!("{z:.places$}")
}

/// A height and its offset; `z` is that of what it is tied to.
fn height_text(h: &HeightSpec, z: Option<f64>, unit: DisplayUnit) -> String {
    let (reference, off) = match &h.reference {
        HeightRef::Named(r) => (data(r), h.offset()),
        HeightRef::Pick(p) => (tied_text(p, z, unit), h.offset()),
    };
    if off == 0.0 {
        return reference;
    }
    let sign = if off < 0.0 { "−" } else { "+" };
    let off = num_with_unit(off.abs(), FieldKind::Length, unit);
    format!("{reference} {sign} {off}")
}

/// Text of a stored value, in the display unit for numbers.
fn value_text(v: &PValue, kind: FieldKind, unit: DisplayUnit) -> String {
    match v {
        PValue::Num(n) => num_text(n.v, kind, unit),
        PValue::Bool(b) => tr(if *b { "inspector-yes" } else { "inspector-no" }),
        PValue::Enum(s) => data(s),
        PValue::Height(h) => height_text(h, None, unit),
        PValue::Selection(s) => tr_args("inspector-items", &[("count", &s.len().to_string())]),
        PValue::Point(p) => point_text(p),
        PValue::Points(ps) => ps.iter().map(point_text).collect::<Vec<_>>().join(" "),
        PValue::Table(_) => String::new(),
        PValue::Tables(t) => tr_args("inspector-items", &[("count", &t.len().to_string())]),
    }
}

/// The default as a value, when it is a constant.
fn const_value(m: &FieldMeta) -> Option<PValue> {
    let (DefaultRule::Const(v) | DefaultRule::ByFaces { whole: v, .. }) = m.default else {
        return None;
    };
    Some(match v {
        ConstVal::Num(v) => PValue::Num(Num::float(v)),
        ConstVal::Bool(b) => PValue::Bool(b),
        ConstVal::Str(s) => PValue::Enum(s.to_owned()),
        ConstVal::Height(r, o) => PValue::Height(HeightSpec::new(r, o)),
    })
}

/// `m`, the field at `path`, with the default that it has in this toolpath:
/// some depend on what is picked.
fn as_in(p: &Params, path: &str, m: &FieldMeta) -> FieldMeta {
    FieldMeta {
        default: p.default_of(path).unwrap_or(m.default),
        ..*m
    }
}

struct Cx<'a> {
    tp: &'a Toolpath,
    tool: Option<&'a Tool>,
    material: Option<&'a str>,
    unit: DisplayUnit,
    /// It is on a Sheet.
    on_sheet: bool,
    /// The heights that are tied to the model ([`Snapshot::tied`]).
    tied: Option<&'a BTreeMap<String, f64>>,
    /// What each height comes to ([`Snapshot::heights`]).
    heights: Option<&'a BTreeMap<String, f64>>,
    /// Heights are radii.
    rotary: bool,
}

impl Cx<'_> {
    /// The Z of what the height `path` is tied to.
    fn tied_z(&self, path: &str) -> Option<f64> {
        self.tied?.get(path).copied()
    }

    /// What the height `path` comes to.
    fn row_z(&self, path: &str) -> Option<f64> {
        self.heights?.get(path).copied()
    }

    /// Whether field `path` of a toolpath on a Sheet has to be given: a depth
    /// has no default there (D19 decision 12).
    fn must_be_given(&self, path: &str) -> bool {
        self.on_sheet && fluut_model::sheet::missing_depth(&self.tp.params) == Some(path)
    }

    fn meta(&self, path: &str) -> Option<&'static FieldMeta> {
        Params::meta(self.tp.kind(), path)
    }

    /// The preset value this toolpath takes for `key`, which may be another
    /// one (#246).
    fn preset_key(&self, key: &'static str) -> &'static str {
        match self.tool {
            Some(t) => preset_key(self.tp.kind(), t, self.material, key),
            None => key,
        }
    }

    /// Value of a preset key for this tool and material.
    fn preset(&self, key: &'static str) -> Option<f64> {
        self.tool?.preset(self.material)?.get(self.preset_key(key))
    }

    /// The effective value as text: local value, else constant default,
    /// else the tool preset.
    fn effective(&self, path: &str) -> Option<String> {
        let m = self.meta(path)?;
        if let Some(v) = self.tp.params.get(path) {
            return Some(match v {
                PValue::Num(n) => n.v.to_string(),
                PValue::Enum(s) => s.clone(),
                PValue::Bool(b) => b.to_string(),
                other => value_text(other, m.kind, self.unit),
            });
        }
        match m.default {
            DefaultRule::Const(ConstVal::Num(v)) => Some(v.to_string()),
            DefaultRule::Const(ConstVal::Str(s)) => Some(s.to_owned()),
            DefaultRule::Const(ConstVal::Bool(b)) => Some(b.to_string()),
            DefaultRule::FromTool(k) => self.preset(k).map(|v| v.to_string()),
            _ => None,
        }
    }

    fn default_text(&self, m: &FieldMeta) -> String {
        let value = match m.default {
            DefaultRule::None => return tr("inspector-default-none"),
            DefaultRule::Const(_) | DefaultRule::ByFaces { .. } => {
                let v = const_value(m).expect("constant");
                match (&v, display(m.kind, self.unit).0) {
                    (PValue::Num(n), Some(_)) => num_with_unit(n.v, m.kind, self.unit),
                    _ => value_text(&v, m.kind, self.unit),
                }
            }
            DefaultRule::FromTool(k) => {
                let src = match self.preset_key(k) {
                    "stepover_rough" => tr("inspector-default-preset-rough"),
                    k => tr_args("inspector-default-preset", &[("key", k)]),
                };
                match self.preset(k) {
                    Some(v) => format!("{} ({src})", num_with_unit(v, m.kind, self.unit)),
                    None => src,
                }
            }
            DefaultRule::Computed(f) => data(f),
        };
        tr_args("inspector-default", &[("value", &value)])
    }

    fn widget(&self, path: &str, m: &FieldMeta, local: Option<&PValue>) -> Widget {
        match m.kind {
            FieldKind::Length
            | FieldKind::Feed
            | FieldKind::Speed
            | FieldKind::Angle
            | FieldKind::Duration
            | FieldKind::Count => Widget::Number {
                unit: display(m.kind, self.unit).0,
            },
            FieldKind::Bool => Widget::Bool,
            FieldKind::Height | FieldKind::XPos => {
                let h = match local {
                    Some(PValue::Height(h)) => Some(h.clone()),
                    _ if self.must_be_given(path) => None,
                    _ => match const_value(m) {
                        Some(PValue::Height(h)) => Some(h),
                        _ => None,
                    },
                };
                let off = h.as_ref().map_or(0.0, HeightSpec::offset);
                let named = h.as_ref().and_then(HeightSpec::named);
                let reference = named.unwrap_or_default().to_owned();
                let pick = h.as_ref().and_then(HeightSpec::pick);
                let tied = pick.map(|p| tied_text(p, self.tied_z(path), self.unit));
                let rotary = self.rotary;
                let z = self.row_z(path).map(|z| {
                    let id = if rotary {
                        "height-at-radius"
                    } else {
                        "height-at"
                    };
                    tr_args(id, &[("z", &z_text(z, self.unit))])
                });
                Widget::Height {
                    z,
                    refs: m
                        .height_refs()
                        .iter()
                        .filter(|r| {
                            !self.on_sheet
                                || !fluut_model::sheet::HEIGHT_REFS_NOT_ON_A_SHEET.contains(r)
                        })
                        .map(|r| ((*r).to_owned(), tr(&format!("height-ref-{r}"))))
                        .collect(),
                    reference,
                    tied,
                    offset: num_text(off, FieldKind::Length, self.unit),
                    unit: display(FieldKind::Length, self.unit).0,
                }
            }
            FieldKind::Selection => Widget::Selection {
                items: match local {
                    Some(PValue::Selection(v)) => v.clone(),
                    _ => Vec::new(),
                },
            },
            FieldKind::Text => Widget::Text,
            FieldKind::Point | FieldKind::Points => Widget::Points {
                unit: display(FieldKind::Length, self.unit).0,
            },
            FieldKind::Enum(opts) => Widget::Enum {
                options: opts.iter().map(|o| ((*o).to_owned(), data(*o))).collect(),
            },
            FieldKind::Tables(_) => Widget::Tools,
            _ => Widget::ReadOnly,
        }
    }

    fn field(&self, path: String, m: &FieldMeta) -> FieldVm {
        let kind = self.tp.kind();
        let m = &as_in(&self.tp.params, &path, m);
        let local = self.tp.params.get(&path);
        let help = field_help_id(kind.as_str(), &path);
        // One that is set where it must not be shows, to be mended.
        let instead = tool_list_field(kind) == Some(TOOL_LIST) && self.tp.tool_list().is_some();
        let wrong = local.is_some() && instead && is_of_one_tool(&path);
        let shown = visible(kind, &path, |p| self.effective(p)) || wrong;
        FieldVm {
            label: field_label_of(kind.as_str(), &path, m),
            visible: shown && !matches!(m.kind, FieldKind::Tables(_)),
            note: (path == "passes.stepover").then(|| self.ridges()).flatten(),
            ..self.field_of(path, m, local, &help)
        }
    }

    /// How high the ridges are that the V tool of a V-carving leaves where it
    /// clears a flat area itself (#146).
    fn ridges(&self) -> Option<String> {
        let tool = self.tool?;
        let alpha = tool.v_angle()?;
        let p = fluut_model::resolve::resolve(&self.tp.params, tool, self.material);
        let height = p.engrave()?.ridge(alpha, tool.tip_radius());
        let height = num_with_unit(height, FieldKind::Length, self.unit);
        Some(tr_args("inspector-ridges", &[("height", &height)]))
    }

    /// A field with the value `local`, or its default; without messages.
    fn field_of(&self, path: String, m: &FieldMeta, local: Option<&PValue>, help: &str) -> FieldVm {
        let missing = self.must_be_given(&path);
        let default = || const_value(m).filter(|_| !missing);
        let value = match local.cloned().or_else(default) {
            Some(v) => match &v {
                PValue::Point(p) => points_text(std::slice::from_ref(p), self.unit),
                PValue::Points(ps) => points_text(ps, self.unit),
                PValue::Height(h) => height_text(h, self.tied_z(&path), self.unit),
                v => value_text(v, m.kind, self.unit),
            },
            None => match m.default {
                DefaultRule::FromTool(k) => self
                    .preset(k)
                    .map_or_else(String::new, |v| num_text(v, m.kind, self.unit)),
                _ => String::new(),
            },
        };
        let widget = self.widget(&path, m, local);
        let unit = match &widget {
            Widget::Number { unit } | Widget::Height { unit, .. } | Widget::Points { unit } => {
                *unit
            }
            _ => None,
        };
        FieldVm {
            label: field_label(m),
            help: help_text(help, unit),
            widget,
            value,
            set: local.is_some(),
            default_text: if missing {
                tr("inspector-default-none")
            } else {
                self.default_text(m)
            },
            note: None,
            visible: true,
            diagnostics: Vec::new(),
            path,
        }
    }
}

impl InspectorVm {
    /// The inspector of `sel`. `post` is the post chosen for Post: a
    /// Setup offers the work offsets it can write (#82).
    pub fn new(snap: Option<&Snapshot>, sel: &Selection, post: &str) -> InspectorVm {
        let empty = || InspectorVm::Empty(tr("inspector-empty"));
        let Some(s) = snap else {
            return empty();
        };
        let unit = s.project.units;
        match sel {
            Selection::Toolpath(id) => match s.project.toolpath(id) {
                Some((setup, tp)) => {
                    // The Setup's material may be inherited (#113).
                    let resolved = fluut_model::setup::resolve_setup(&s.project, &setup.id).ok();
                    let on_sheet = (resolved.as_ref()).is_some_and(|r| r.kind == SetupKind::Sheet);
                    let rotary = (resolved.as_ref()).is_some_and(|r| r.kind == SetupKind::Rotary);
                    let material = resolved.and_then(|r| r.material);
                    let cx = Cx {
                        tp,
                        tool: s.tools.get(&tp.tool),
                        material: material.as_deref(),
                        unit,
                        on_sheet,
                        tied: s.tied.get(&tp.id),
                        heights: s.heights.get(&tp.id),
                        rotary,
                    };
                    InspectorVm::Toolpath(toolpath_vm(&cx, s, &setup.name))
                }
                None => empty(),
            },
            Selection::Half { inlay, half } => {
                InlayVm::new(s, inlay, *half).map_or_else(empty, InspectorVm::Inlay)
            }
            Selection::Setup(id)
            | Selection::Face { setup: id, .. }
            | Selection::Edge { setup: id, .. } => {
                match fluut_model::setup::resolve_setup(&s.project, id) {
                    Ok(st) => InspectorVm::Setup(SetupVm::new(s, &st, post)),
                    Err(_) => empty(),
                }
            }
            Selection::Body(id) => BodyVm::new(s, id).map_or_else(empty, InspectorVm::Body),
            Selection::Artwork(a) if a.one().is_none() => {
                InspectorVm::Artworks(ArtworksVm::new(s, a))
            }
            Selection::Artwork(a) => ArtworkVm::new(s, a).map_or_else(empty, InspectorVm::Artwork),
            Selection::Model => InspectorVm::Model(model_info(s)),
            Selection::ToolLibrary(i) => {
                let dir = s.path.parent().map(Path::to_path_buf).unwrap_or_default();
                crate::vm::tool_libs::rows(&s.project, &dir, &s.warnings)
                    .into_iter()
                    .nth(*i)
                    .map_or_else(empty, InspectorVm::ToolLibrary)
            }
            Selection::None => empty(),
        }
    }
}

fn toolpath_vm(cx: &Cx, s: &Snapshot, setup: &str) -> ToolpathVm {
    let all = s.diagnostics(&cx.tp.id);
    let list = ToolListVm::new(cx, s, parts(s, &cx.tp.id, None), all);
    let diags = &tools::others(cx.tp, all);
    let leaves = Params::leaf_fields(cx.tp.kind());
    let tabs = Group::ALL
        .into_iter()
        .map(|g| {
            let prefix = format!("{}.", g.key());
            let fields: Vec<FieldVm> = leaves
                .iter()
                .filter(|(p, _)| p.starts_with(&prefix))
                .map(|(p, m)| FieldVm {
                    diagnostics: (diags.iter())
                        .filter(|d| d.field.as_ref() == Some(p))
                        .map(|d| DiagVm::of_tool(d, s))
                        .collect(),
                    ..cx.field(p.clone(), m)
                })
                .collect();
            let own = list.as_ref().filter(|_| g == Group::ToolParams);
            let errors = fields
                .iter()
                .flat_map(|f| f.diagnostics.iter())
                .filter(|d| d.error)
                .count()
                + own.map_or(0, ToolListVm::errors);
            TabVm {
                group: g,
                label: tr(&format!("group-{}", g.key())),
                fields,
                errors,
            }
        })
        .collect();
    let paths: Vec<&str> = leaves.iter().map(|(p, _)| p.as_str()).collect();
    let general = diags
        .iter()
        .filter(|d| d.field.as_deref() != Some("tool"))
        .filter(|d| d.field.as_deref().is_none_or(|f| !paths.contains(&f)))
        .map(|d| DiagVm::of_tool(d, s))
        .collect();
    let tool = (list.as_ref()).map_or_else(
        || tool_name(s, &cx.tp.tool),
        |l| tools::tools_text(l.entries.len() + usize::from(l.beside)),
    );
    ToolpathVm {
        id: cx.tp.id.clone(),
        title: data(&cx.tp.name),
        subtitle: format!("{} · {setup} · {tool}", cx.tp.kind().as_str()),
        tool: tool_choice(cx, &s.tools, &cx.tp.tool, diags),
        tools: list,
        tabs,
        general,
    }
}

/// The name of a tool shape.
fn shape_label(s: ToolShape) -> String {
    tr(match s {
        ToolShape::Flat => "tool-shape-flat",
        ToolShape::Ball => "tool-shape-ball",
        ToolShape::Bull => "tool-shape-bull",
        ToolShape::V => "tool-shape-v",
        ToolShape::Taper => "tool-shape-taper",
        ToolShape::Drill => "tool-shape-drill",
    })
}

/// "library: type diameter, name".
pub(crate) fn tool_label(library: &str, t: &Tool, unit: DisplayUnit) -> String {
    let d = num_with_unit(t.diameter, FieldKind::Length, unit);
    let name = data(if t.name.is_empty() { &t.id } else { &t.name });
    tr_args(
        "inspector-tool-option",
        &[
            ("library", library),
            ("shape", &shape_label(t.shape)),
            ("diameter", &d),
            ("name", &name),
        ],
    )
}

/// The picker of a tool that has `value`.
fn tool_choice(cx: &Cx, tools: &ToolStore, value: &str, diags: &[Diagnostic]) -> ToolChoiceVm {
    let mut options = Vec::new();
    if cx.tp.kind() == ToolpathTypeId::ManualNc {
        options.push((String::new(), tr("inspector-none")));
    }
    for lib in tools.libraries() {
        let label = if lib.name.is_empty() {
            &lib.id
        } else {
            &lib.name
        };
        for t in &lib.tools {
            options.push((
                format!("{}#{}", lib.id, t.id),
                tool_label(label, t, cx.unit),
            ));
        }
    }
    let value = value.to_owned();
    if !options.iter().any(|(v, _)| *v == value) {
        options.insert(0, (value.clone(), data(&value)));
    }
    ToolChoiceVm {
        value,
        options,
        help: tr("help-tool"),
        diagnostics: diags
            .iter()
            .filter(|d| d.field.as_deref() == Some("tool"))
            .map(DiagVm::of)
            .collect(),
    }
}

/// The edit that gives a toolpath the tool `reference`; empty means none.
pub fn tool_edit(toolpath: &str, reference: &str) -> ModelEdit {
    let text = PValue::Enum(reference.to_owned()).to_toml();
    ModelEdit::set_toolpath_field(toolpath, "tool", (!reference.is_empty()).then_some(&*text))
}

/// The edit for an entry in a number field, or why it is not a value.
///
/// # Errors
///
/// A message for display under the field.
pub fn number_edit(
    snap: &Snapshot,
    toolpath: &str,
    path: &str,
    text: &str,
) -> Result<Edit, String> {
    let (_, tp) = snap.project.toolpath(toolpath).ok_or("no toolpath")?;
    let m = Params::meta(tp.kind(), path).ok_or("no field")?;
    Ok(Edit::SetParam {
        toolpath: toolpath.to_owned(),
        path: path.to_owned(),
        value: number_value(snap, m, &tp.tool, text)?,
    })
}

/// The value typed into a number field `m` of a toolpath with this tool;
/// `None` for an empty box.
///
/// # Errors
///
/// A message for display under the field.
pub fn number_value(
    snap: &Snapshot,
    m: &FieldMeta,
    tool: &str,
    text: &str,
) -> Result<Option<PValue>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let unit = EntryUnit::of(m.kind, snap.project.units);
    let v = evaluate(text, unit, snap.tools.get(tool)).map_err(|e| {
        tr_args(
            "inspector-invalid-entry",
            &[("text", &format!("{text} ({e})"))],
        )
    })?;
    Ok(Some(PValue::Num(if m.kind == FieldKind::Count {
        Num::int(v.round() as i64)
    } else {
        Num::float(v)
    })))
}

fn points_text(ps: &[[Num; 3]], unit: DisplayUnit) -> String {
    let one = |p: &[Num; 3]| {
        p.iter()
            .map(|c| num_text(c.v, FieldKind::Length, unit))
            .collect::<Vec<_>>()
            .join(" ")
    };
    ps.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// The edit for an entry in a height: a new reference, a new offset, or
/// both. Starts from the value in force, so changing one keeps the other.
///
/// # Errors
///
/// A message for display under the field.
pub fn height_edit(
    snap: &Snapshot,
    toolpath: &str,
    path: &str,
    reference: Option<&str>,
    offset: Option<&str>,
) -> Result<Edit, String> {
    let (_, tp) = snap.project.toolpath(toolpath).ok_or("no toolpath")?;
    let m = Params::meta(tp.kind(), path).ok_or("no field")?;
    let m = &as_in(&tp.params, path, m);
    let now = match tp.params.get(path).cloned().or_else(|| const_value(m)) {
        Some(PValue::Height(h)) => Some(h),
        _ => None,
    };
    let r = reference
        .map(|r| HeightRef::Named(r.to_owned()))
        .or_else(|| now.as_ref().map(|h| h.reference.clone()))
        .ok_or("no reference")?;
    let off = match offset.map(str::trim) {
        None => now.map_or(0.0, |h| h.offset()),
        Some("") => 0.0,
        Some(text) => {
            let unit = EntryUnit::of(FieldKind::Length, snap.project.units);
            evaluate(text, unit, snap.tools.get(&tp.tool)).map_err(|e| {
                tr_args(
                    "inspector-invalid-entry",
                    &[("text", &format!("{text} ({e})"))],
                )
            })?
        }
    };
    let h = match r {
        HeightRef::Named(r) => HeightSpec::new(&r, off),
        // The same pick, with its name.
        HeightRef::Pick(p) => {
            let name = tp.params.pick_name(p.id());
            let text = height_toml(&HeightSpec::tied(p.clone(), off), name);
            return Ok(Edit::Model(ModelEdit::set_toolpath_field(
                toolpath,
                path,
                Some(&text),
            )));
        }
    };
    Ok(value_edit(toolpath, path, Some(PValue::Height(h))))
}

/// The edit for an entry in a `Point` or `Points` field: `x y z`, points
/// separated by `;`, in the display unit. Empty clears the field.
///
/// # Errors
///
/// A message for display under the field.
pub fn points_edit(
    snap: &Snapshot,
    toolpath: &str,
    path: &str,
    text: &str,
) -> Result<Edit, String> {
    let (_, tp) = snap.project.toolpath(toolpath).ok_or("no toolpath")?;
    let m = Params::meta(tp.kind(), path).ok_or("no field")?;
    let text = text.trim();
    if text.is_empty() {
        return Ok(value_edit(toolpath, path, None));
    }
    let bad = |e: &str| {
        tr_args(
            "inspector-invalid-entry",
            &[("text", &format!("{text} ({e})"))],
        )
    };
    let unit = EntryUnit::of(FieldKind::Length, snap.project.units);
    let mut points = Vec::new();
    for part in text.split(';').filter(|p| !p.trim().is_empty()) {
        let c: Vec<&str> = part.split_whitespace().collect();
        let [x, y, z] = c[..] else {
            return Err(bad("x y z"));
        };
        let mut p = [Num::float(0.0); 3];
        for (slot, t) in p.iter_mut().zip([x, y, z]) {
            *slot = Num::float(evaluate(t, unit, None).map_err(|e| bad(&e))?);
        }
        points.push(p);
    }
    let value = match (m.kind, &points[..]) {
        (FieldKind::Point, [p]) => PValue::Point(*p),
        (FieldKind::Point, _) => return Err(bad("x y z")),
        _ => PValue::Points(points),
    };
    Ok(value_edit(toolpath, path, Some(value)))
}

/// The edit that sets an enum or bool field, or clears it (`None`).
pub fn value_edit(toolpath: &str, path: &str, value: Option<PValue>) -> Edit {
    Edit::SetParam {
        toolpath: toolpath.to_owned(),
        path: path.to_owned(),
        value,
    }
}

#[cfg(test)]
mod tests;
