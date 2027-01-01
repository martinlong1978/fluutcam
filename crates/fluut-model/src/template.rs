// SPDX-License-Identifier: MIT OR Apache-2.0

//! Toolpath and Setup templates (D06 §4.4, spec 03 §3.10.6, OQ-18).
//!
//! A template is a layered definition (`fluut.template/1`) resolved by the
//! generic merge. Applying it creates ordinary toolpaths or a Setup: later
//! template edits do not change them, and their `template` key only
//! records where they came from.
//!
//! ```toml
//! kind = "toolpath"
//! [toolpath]
//! type = "pocket_2d"
//! [toolpath.passes]
//! stepover = "0.4*tool.diameter"   # evaluated when applied
//! ```
//!
//! A Setup template has `kind = "setup"`, a `[setup]` table of Setup
//! fields (no `geometry`), and `[[toolpath]]` entries: inline toolpaths
//! (with `type`) or `{ template = "ref" }`, each with optional `name` and
//! `tool`.

use crate::defs::{DefError, DefRef, LayerId, ModeMerger, Resolved, resolve};
use crate::diag::Diagnostic;
use crate::edit::Edit;
use crate::expr::{eval, tool_names};
use crate::library::{DefKind, LayerKind, Library};
use crate::params::value::quote;
use crate::params::{FieldKind, FieldMeta, Group, Num, Params, ToolpathTypeId};
use crate::project::{
    AngleMode, Cx, IndexAngle, Project, Setup, SetupKind, StockSpec, TOOL_LIST, Toolpath,
    write_setup, write_toolpath,
};
use crate::setup::{FieldOrigin, merge, resolve_setup};
use crate::tools::ToolStore;
use toml::{Table, Value};

/// Templates have no mode tables of their own: a table with a `mode` key,
/// such as a Setup's `index_angle`, is a plain value that a later layer
/// replaces whole.
struct PlainValues;

impl ModeMerger for PlainValues {
    fn merge_mode(
        &self,
        _path: &str,
        _parent: Option<&Value>,
        child: &Table,
        _layer: &LayerId,
    ) -> Result<Value, DefError> {
        Ok(Value::Table(child.clone()))
    }
}

/// A template that cannot be applied.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
#[error("template {template}: {msg}")]
pub struct TemplateError {
    pub template: String,
    pub msg: String,
}

/// What a template is applied to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Target {
    /// A new toolpath in `setup` at `at` (`None` = last).
    Toolpath {
        setup: String,
        at: Option<usize>,
        id: String,
        name: Option<String>,
        tool: String,
    },
    /// A new Setup at `at`. Toolpath entries without a `tool` take `tool`.
    Setup {
        at: Option<usize>,
        id: String,
        name: Option<String>,
        tool: String,
    },
}

/// A resolved template.
#[derive(Clone, PartialEq, Debug)]
pub struct Template {
    /// `id@major.minor` of the template itself.
    pub layer: String,
    pub resolved: Resolved,
}

impl Template {
    pub fn kind(&self) -> Option<&str> {
        self.resolved.table.get("kind").and_then(Value::as_str)
    }
}

/// What a template is made from.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Source<'a> {
    /// A Setup with its toolpaths (by Setup id).
    Setup(&'a str),
    /// One toolpath (by toolpath id).
    Toolpath(&'a str),
}

/// The text of a template file (`fluut.template/1`, version 1.0) made from
/// a Setup or a toolpath of `project` (spec 03 §3.10.6). It holds the type
/// and parameters, never the geometry selection: a Setup template has no
/// `geometry`, no artwork, no `based_on` and no ids (what the Setup takes from
/// the one it is based on is written as its own), and a toolpath template has no tool
/// (the tool is chosen when it is applied). The inline toolpaths of a Setup
/// template keep their names and tools.
///
/// `id` is the template's id and `name` its display name.
pub fn save_text(
    project: &Project,
    from: Source<'_>,
    id: &str,
    name: &str,
) -> Result<String, TemplateError> {
    let fail = |msg: String| TemplateError {
        template: id.to_owned(),
        msg,
    };
    let (kind, body) = match from {
        Source::Toolpath(tp) => {
            let (_, t) = project
                .toolpath(tp)
                .ok_or_else(|| fail(format!("toolpath `{tp}` is not in the project")))?;
            let mut text = String::new();
            write_toolpath(&mut text, t);
            let mut one = file_table(&text, &fail)?
                .remove("setup")
                .and_then(first_table)
                .ok_or_else(|| fail("the toolpath could not be written".into()))?;
            let mut inner = first_of(&mut one, "toolpath", &fail)?;
            for k in ["id", "tool", "enabled", "template"] {
                inner.remove(k);
            }
            drop_selections(&mut inner);
            ("toolpath", [("toolpath".to_owned(), Value::Table(inner))])
        }
        Source::Setup(sid) => {
            let s = project
                .setup(sid)
                .ok_or_else(|| fail(format!("Setup `{sid}` is not in the project")))?;
            let s = standalone(project, s).map_err(|e| fail(e.message))?;
            let mut text = String::new();
            write_setup(&mut text, &s);
            let mut doc = file_table(&text, &fail)?;
            let mut setup = doc
                .remove("setup")
                .and_then(first_table)
                .ok_or_else(|| fail("the Setup could not be written".into()))?;
            let mut entries = match setup.remove("toolpath") {
                Some(Value::Array(a)) => a,
                _ => Vec::new(),
            };
            for k in ["id", "name", "based_on", "geometry", "artwork"] {
                setup.remove(k);
            }
            for e in &mut entries {
                if let Value::Table(t) = e {
                    for k in ["id", "enabled", "template"] {
                        t.remove(k);
                    }
                    drop_selections(t);
                }
            }
            // The entries come after the Setup's own table, as the loader
            // reads them.
            let mut body = vec![("setup".to_owned(), Value::Table(setup))];
            if !entries.is_empty() {
                body.push(("toolpath".to_owned(), Value::Array(entries)));
            }
            return finish("setup", id, name, body.into_iter().collect(), &fail);
        }
    };
    finish(kind, id, name, body.into_iter().collect(), &fail)
}

/// `s` as it is without the Setups it is based on, for a template, which
/// cannot name one (#219): what it takes from them is its own, and what
/// nobody set stays a default.
fn standalone(project: &Project, s: &Setup) -> Result<Setup, Diagnostic> {
    let mut own = s.clone();
    if s.based_on.is_none() {
        return Ok(own);
    }
    let r = resolve_setup(project, &s.id)?;
    own.based_on = None;
    // The bodies and the artwork are of this project.
    own.geometry = None;
    own.artwork.clear();
    let inherited = |f: &str| matches!(r.origin(f), FieldOrigin::Inherited(_));
    let alone = |own: &Setup| merge(own, None, &project.machine);
    // A field is written when it came from another Setup, or when the Setup
    // alone would have another value: a default of another kind of Setup.
    // The kind comes first, since the defaults depend on it.
    if inherited("kind") || alone(&own).kind != r.kind {
        own.kind = Some(r.kind);
    }
    let d = alone(&own);
    if inherited("material") {
        own.material.clone_from(&r.material);
    }
    if inherited("work_offset") || d.work_offset != r.work_offset {
        own.work_offset = Some(r.work_offset.clone());
    }
    if inherited("zero") || d.zero != r.zero {
        own.zero = Some(r.zero.clone());
    }
    if inherited("clearance") || d.clearance != r.clearance {
        own.clearance.clone_from(&r.clearance);
    }
    if inherited("fixtures") {
        own.fixtures = Some(r.fixtures.clone());
    }
    if r.kind == SetupKind::Sheet {
        if inherited("sheet") {
            own.sheet = r.sheet;
        }
        if inherited("cut_through") {
            own.cut_through = Some(r.cut_through);
        }
        return Ok(own);
    }
    if inherited("orientation") || d.orientation != r.orientation {
        own.orientation = Some(r.orientation.clone());
    }
    // An angle that adds to the parent's has nothing to add to.
    let relative = own.index_angle.as_ref().map(|a| a.mode) == Some(AngleMode::Relative);
    if relative || inherited("index_angle") || d.index_angle != r.index_angle {
        own.index_angle = Some(IndexAngle {
            mode: AngleMode::Absolute,
            value: Num::float(r.index_angle),
        });
    }
    // Nor is there a Setup to carry stock on from: its outline is the stock.
    let (stock, carried) = match &r.stock {
        Some(StockSpec::FromPrevious) => (&r.carried_stock, true),
        stock => (stock, false),
    };
    if carried || inherited("stock") || d.stock != *stock {
        own.stock.clone_from(stock);
    }
    Ok(own)
}

/// The heights that [`save_text`] leaves out because they are tied to the
/// model, as (toolpath name, field): in the template they have their
/// defaults, which the user should know (D20 §8).
pub fn tied_heights(project: &Project, from: Source<'_>) -> Vec<(String, String)> {
    let toolpaths: Vec<&Toolpath> = match from {
        Source::Toolpath(id) => project.toolpath(id).map(|(_, t)| t).into_iter().collect(),
        Source::Setup(id) => project
            .setup(id)
            .into_iter()
            .flat_map(|s| &s.toolpaths)
            .collect(),
    };
    let mut out = Vec::new();
    for t in toolpaths {
        for (path, m) in Params::leaf_fields(t.kind()) {
            let tied = t.params.get(&path).is_some_and(|v| !v.picks().is_empty());
            if m.kind == FieldKind::Height && tied {
                out.push((t.name.clone(), path));
            }
        }
    }
    out
}

/// Takes the picks of faces, edges and bodies out of a toolpath's table: a
/// template holds settings, not geometry (spec 03 §3.10.6). A height that
/// is tied to the model goes with them, whole: an offset from nothing says
/// nothing.
fn drop_selections(tp: &mut Table) {
    let Some(kind) = tp
        .get("type")
        .and_then(Value::as_str)
        .and_then(ToolpathTypeId::parse)
    else {
        return;
    };
    for g in Group::ALL {
        let Some(Value::Table(group)) = tp.get_mut(g.key()) else {
            continue;
        };
        group.retain(|k, v| {
            let path = format!("{}.{k}", g.key());
            match Params::meta(kind, &path).map(|m| m.kind) {
                Some(FieldKind::Selection) => false,
                Some(FieldKind::Height) => !v.get("ref").is_some_and(Value::is_table),
                _ => true,
            }
        });
        if group.is_empty() {
            tp.remove(g.key());
        }
    }
}

fn finish(
    kind: &str,
    id: &str,
    name: &str,
    body: Table,
    fail: &dyn Fn(String) -> TemplateError,
) -> Result<String, TemplateError> {
    let mut out = format!(
        "format  = \"fluut.template/1\"\nid      = {}\nversion = \"1.0\"\nname    = {}\nkind    = \"{kind}\"\n\n",
        quote(id),
        quote(name),
    );
    out.push_str(&toml::to_string(&body).map_err(|e| fail(e.to_string()))?);
    Ok(out)
}

fn file_table(text: &str, fail: &dyn Fn(String) -> TemplateError) -> Result<Table, TemplateError> {
    text.parse::<Table>().map_err(|e| fail(e.to_string()))
}

/// The first table of an array of tables, or the table itself.
fn first_table(v: Value) -> Option<Table> {
    match v {
        Value::Table(t) => Some(t),
        Value::Array(a) => a.into_iter().find_map(|x| x.as_table().cloned()),
        _ => None,
    }
}

fn first_of(
    t: &mut Table,
    key: &str,
    fail: &dyn Fn(String) -> TemplateError,
) -> Result<Table, TemplateError> {
    t.remove(key)
        .and_then(first_table)
        .ok_or_else(|| fail(format!("`{key}` is missing")))
}

/// One template of the library as a list shows it: the one that applies for
/// its id (the nearest layer, then the highest version).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TemplateInfo {
    pub id: String,
    /// `id@major.minor`.
    pub reference: String,
    /// Its name, or its id when it has none.
    pub name: String,
    /// `toolpath` or `setup`; `None` when the template does not resolve.
    pub kind: Option<String>,
    /// The toolpath type of a toolpath template.
    pub toolpath_type: Option<String>,
    pub layer: LayerKind,
    /// The file, or the built-in name.
    pub source: String,
    /// Why it cannot be applied; `None` when it can.
    pub problem: Option<String>,
}

impl Library {
    /// The templates of every layer, one per id: a template of a nearer
    /// layer replaces one of the same id further out. Lowest layer first,
    /// then by name.
    pub fn template_infos(&self) -> Vec<TemplateInfo> {
        let mut ids: Vec<&str> = self
            .entries()
            .iter()
            .filter(|e| e.kind == DefKind::Template)
            .map(|e| e.def.id.as_str())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let mut out = Vec::new();
        for id in ids {
            let r = DefRef {
                id: id.to_owned(),
                version: crate::defs::VersionReq::Latest,
            };
            let Some(e) = self.find(DefKind::Template, &r) else {
                continue;
            };
            let exact = DefRef {
                id: id.to_owned(),
                version: crate::defs::VersionReq::Exact(e.def.version),
            };
            let reference = exact.to_string();
            let t = self.template(&exact);
            let (kind, toolpath_type, name, problem) = match &t {
                Ok(t) => {
                    let table = &t.resolved.table;
                    (
                        t.kind().map(str::to_owned),
                        table
                            .get("toolpath")
                            .and_then(Value::as_table)
                            .and_then(|x| x.get("type"))
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                        table.get("name").and_then(Value::as_str).map(str::to_owned),
                        None,
                    )
                }
                Err(err) => (None, None, None, Some(err.msg.clone())),
            };
            out.push(TemplateInfo {
                id: id.to_owned(),
                reference,
                name: name
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| id.to_owned()),
                kind,
                toolpath_type,
                layer: e.layer,
                source: e.source.clone(),
                problem,
            });
        }
        out.sort_by(|a, b| (a.layer, &a.name, &a.id).cmp(&(b.layer, &b.name, &b.id)));
        out
    }

    /// Resolves a template and checks that every layer agrees on its kind
    /// and, for toolpath templates, its type.
    pub fn template(&self, r: &DefRef) -> Result<Template, TemplateError> {
        let fail = |msg: String| TemplateError {
            template: r.to_string(),
            msg,
        };
        let resolved = resolve(&self.store(DefKind::Template), r, &PlainValues)
            .map_err(|e| fail(e.to_string()))?;
        let mut kind: Option<String> = None;
        let mut ty: Option<String> = None;
        for l in &resolved.layers {
            let lr = DefRef::parse(&l.0).map_err(|e| fail(e.to_string()))?;
            let Some(e) = self.find(DefKind::Template, &lr) else {
                continue;
            };
            let t = &e.def.table;
            if let Some(k) = t.get("kind").and_then(Value::as_str) {
                if kind.as_deref().is_some_and(|x| x != k) {
                    return Err(fail(format!("layer {l} changes the kind to `{k}`")));
                }
                kind = Some(k.to_owned());
            }
            if let Some(y) = t
                .get("toolpath")
                .and_then(Value::as_table)
                .and_then(|x| x.get("type"))
                .and_then(Value::as_str)
            {
                if ty.as_deref().is_some_and(|x| x != y) {
                    return Err(fail(format!(
                        "layer {l} changes the toolpath type to `{y}`"
                    )));
                }
                ty = Some(y.to_owned());
            }
        }
        match kind.as_deref() {
            Some("toolpath" | "setup") => {}
            Some(k) => return Err(fail(format!("`kind` is `{k}`, not toolpath or setup"))),
            None => return Err(fail("`kind` is missing".into())),
        }
        let layer = resolved
            .layers
            .last()
            .map(|l| l.0.clone())
            .unwrap_or_default();
        Ok(Template { layer, resolved })
    }

    /// The edit that applies template `r` to `target`. `new_id` makes ids
    /// for the toolpaths of a Setup template.
    pub fn apply_template(
        &self,
        r: &DefRef,
        target: &Target,
        tools: &ToolStore,
        new_id: &mut dyn FnMut() -> String,
    ) -> Result<Edit, TemplateError> {
        let t = self.template(r)?;
        let fail = |msg: String| TemplateError {
            template: r.to_string(),
            msg,
        };
        let edit = match (t.kind(), target) {
            (
                Some("toolpath"),
                Target::Toolpath {
                    setup,
                    at,
                    id,
                    name,
                    tool,
                },
            ) => {
                let tp = instantiate(&t, id, name.as_deref(), tool, tools)?;
                Edit::add_toolpath(setup, *at, &tp)
            }
            (Some("setup"), Target::Setup { at, id, name, tool }) => {
                let s = self.setup_from(&t, id, name.as_deref(), tool, tools, new_id)?;
                Edit::add_setup(*at, &s)
            }
            (k, _) => {
                return Err(fail(format!(
                    "a {} template cannot be applied here",
                    k.unwrap_or("?")
                )));
            }
        };
        Ok(Edit::Group {
            label: format!("Apply template {r}"),
            edits: vec![edit],
        })
    }

    fn setup_from(
        &self,
        t: &Template,
        id: &str,
        name: Option<&str>,
        tool: &str,
        tools: &ToolStore,
        new_id: &mut dyn FnMut() -> String,
    ) -> Result<Setup, TemplateError> {
        let fail = |msg: String| TemplateError {
            template: t.layer.clone(),
            msg,
        };
        let table = &t.resolved.table;
        let mut s = Setup::new(id, "");
        let fields = match table.get("setup") {
            None => Table::new(),
            Some(Value::Table(x)) => x.clone(),
            Some(_) => return Err(fail("`setup` must be a table".into())),
        };
        let mut w = Vec::new();
        for (k, v) in &fields {
            if ["geometry", "id", "based_on", "artwork"].contains(&k.as_str()) {
                return Err(fail(format!(
                    "`setup.{k}` is chosen when the template is applied"
                )));
            }
            Cx::new(&mut w)
                .at("setup")
                .setup_key(&mut s, k, Some(v))
                .map_err(|e| fail(e.0))?;
        }
        if let Some(n) = name {
            s.name = n.to_owned();
        }
        let entries = match table.get("toolpath") {
            None => Vec::new(),
            Some(Value::Array(a)) => a.clone(),
            Some(_) => return Err(fail("`toolpath` must be [[toolpath]] entries".into())),
        };
        for (i, e) in entries.iter().enumerate() {
            let e = e
                .as_table()
                .ok_or_else(|| fail(format!("toolpath[{i}] must be a table")))?;
            let tid = new_id();
            let ename = e.get("name").and_then(Value::as_str);
            let etool = e.get("tool").and_then(Value::as_str).unwrap_or(tool);
            let tp = match e.get("template") {
                Some(Value::String(tr)) => {
                    let tr = DefRef::parse(tr).map_err(|x| fail(x.to_string()))?;
                    let sub = self.template(&tr)?;
                    if sub.kind() != Some("toolpath") {
                        return Err(fail(format!(
                            "toolpath[{i}]: {tr} is not a toolpath template"
                        )));
                    }
                    instantiate(&sub, &tid, ename, etool, tools)?
                }
                Some(_) => return Err(fail(format!("toolpath[{i}].template must be a reference"))),
                None => {
                    let mut inline = e.clone();
                    inline.remove("name");
                    inline.remove("tool");
                    let one = Template {
                        layer: t.layer.clone(),
                        resolved: Resolved {
                            table: [("toolpath".to_owned(), Value::Table(inline))]
                                .into_iter()
                                .collect(),
                            ..Resolved::default()
                        },
                    };
                    let mut tp = instantiate(&one, &tid, ename, etool, tools)?;
                    tp.template = Some(t.layer.clone());
                    tp
                }
            };
            s.toolpaths.push(tp);
        }
        Ok(s)
    }
}

/// A toolpath from a resolved toolpath template, with expressions
/// evaluated against `tool` (D15 §1.6).
pub fn instantiate(
    t: &Template,
    id: &str,
    name: Option<&str>,
    tool: &str,
    tools: &ToolStore,
) -> Result<Toolpath, TemplateError> {
    let fail = |msg: String| TemplateError {
        template: t.layer.clone(),
        msg,
    };
    let Some(Value::Table(src)) = t.resolved.table.get("toolpath") else {
        return Err(fail("`[toolpath]` is missing".into()));
    };
    let ty = src
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| fail("`toolpath.type` is missing".into()))?;
    let kind = ToolpathTypeId::parse(ty).ok_or_else(|| {
        fail(format!(
            "toolpath type `{ty}` is not supported by this build"
        ))
    })?;
    // The tools of a list are in the template, and there is no other.
    let tool = if has_tool_list(src) { "" } else { tool };
    let names = tool_names(tools.get(tool));
    let mut tp = src.clone();
    for g in Group::ALL {
        let Some(Value::Table(group)) = tp.get_mut(g.key()) else {
            continue;
        };
        for (k, v) in group.iter_mut() {
            let path = format!("{}.{k}", g.key());
            if let Some(m) = Params::meta(kind, &path) {
                if m.kind == FieldKind::Height && v.get("ref").is_some_and(Value::is_table) {
                    return Err(fail(format!(
                        "`{path}` is tied to a model, and a template has none: give a reference \
                         by name"
                    )));
                }
                evaluate(m, &path, v, &names, tools).map_err(fail)?;
            }
        }
    }
    tp.insert("id".into(), Value::String(id.to_owned()));
    let display = name
        .map(str::to_owned)
        .or_else(|| src.get("name").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| ty.to_owned());
    tp.insert("name".into(), Value::String(display));
    tp.insert("tool".into(), Value::String(tool.to_owned()));
    tp.insert("template".into(), Value::String(t.layer.clone()));
    let mut w = Vec::new();
    let out = Cx::new(&mut w)
        .at("toolpath")
        .toolpath(&tp)
        .map_err(|e| fail(e.0))?;
    if let Some(w) = w.first() {
        return Err(fail(w.clone()));
    }
    Ok(out)
}

fn has_tool_list(tp: &Table) -> bool {
    let list = TOOL_LIST.split_once('.');
    list.is_some_and(|(g, k)| tp.get(g).is_some_and(|g| g.get(k).is_some()))
}

/// Replaces an expression string in a number field (or inside an inline
/// table's number fields) by its value.
fn evaluate(
    meta: &FieldMeta,
    path: &str,
    v: &mut Value,
    names: &dyn Fn(&str) -> Option<f64>,
    tools: &ToolStore,
) -> Result<(), String> {
    let each = |fields: &[FieldMeta], t: &mut Table, names: &dyn Fn(&str) -> Option<f64>| {
        for f in fields {
            if let Some(x) = t.get_mut(f.key) {
                evaluate(f, &format!("{path}.{}", f.key), x, names, tools)?;
            }
        }
        Ok::<_, String>(())
    };
    match (meta.kind, &mut *v) {
        (
            FieldKind::Length | FieldKind::Feed | FieldKind::Speed | FieldKind::Angle,
            Value::String(s),
        ) => {
            *v = Value::Float(eval(s, names).map_err(|e| format!("`{path}`: {e}"))?);
        }
        (FieldKind::Count, Value::String(s)) => {
            let x = eval(s, names).map_err(|e| format!("`{path}`: {e}"))?;
            if x.fract() != 0.0 || x.abs() > 1e15 {
                return Err(format!("`{path}`: {x} is not a whole number"));
            }
            *v = Value::Integer(x as i64);
        }
        (FieldKind::Table(sub), Value::Table(t)) => each(sub, t, names)?,
        // Each item of a list of tools with its own tool.
        (FieldKind::Tables(sub), Value::Array(items)) => {
            for t in items.iter_mut().filter_map(Value::as_table_mut) {
                let own = t.get("tool").and_then(Value::as_str);
                let own = own.and_then(|r| tools.get(r));
                each(sub, t, &tool_names(own))?;
            }
        }
        _ => {}
    }
    Ok(())
}
