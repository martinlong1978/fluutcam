// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parameter values as stored in the document (D15 §1.3–§1.4).

use super::meta::{FieldKind, FieldMeta};
use std::collections::BTreeMap;
use std::fmt::Write;

/// A number as written in the file. `int` remembers the TOML integer form,
/// so a file round-trips byte for byte (D06 §7.2).
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Num {
    pub v: f64,
    pub int: bool,
}

impl Num {
    pub fn float(v: f64) -> Num {
        Num { v, int: false }
    }

    pub fn int(i: i64) -> Num {
        Num {
            v: i as f64,
            int: true,
        }
    }

    /// Shortest round-trip form; floats always show a decimal point or an
    /// exponent, so they read back as floats.
    pub fn to_toml(self) -> String {
        if self.int {
            format!("{}", self.v as i64)
        } else {
            format!("{:?}", self.v)
        }
    }

    fn from_toml(v: &toml::Value) -> Result<Num, String> {
        match v {
            toml::Value::Integer(i) => Ok(Num::int(*i)),
            toml::Value::Float(x) if x.is_finite() => Ok(Num::float(*x)),
            toml::Value::Float(_) => Err("expected a finite number".into()),
            _ => Err(format!("expected a number, found {}", v.type_str())),
        }
    }
}

/// One selected entity (D15 §2.3.1).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Sel {
    Body(String),
    Face(String),
    Edge(String),
    /// A corner of a body, `v-<stem>.<n>`. Only a height holds one (D20 §4).
    Vertex(String),
    /// Artwork on the Sheet: `a1` for all of it, `a1/e-g1.1.17` for one of
    /// its curves (D19 §3.6). Outside this crate it is made with
    /// [`Sel::artwork`].
    Artwork(String),
}

impl Sel {
    pub fn id(&self) -> &str {
        match self {
            Sel::Body(s) | Sel::Face(s) | Sel::Edge(s) | Sel::Vertex(s) | Sel::Artwork(s) => s,
        }
    }

    /// The same kind of pick, of entity `id`.
    pub fn with_id(&self, id: String) -> Sel {
        match self {
            Sel::Body(_) => Sel::Body(id),
            Sel::Face(_) => Sel::Face(id),
            Sel::Edge(_) => Sel::Edge(id),
            Sel::Vertex(_) => Sel::Vertex(id),
            Sel::Artwork(_) => Sel::Artwork(id),
        }
    }

    /// All of artwork `id`, or one curve of it.
    pub fn artwork(id: &str, curve: Option<&str>) -> Sel {
        Sel::Artwork(match curve {
            None => id.to_owned(),
            Some(c) => format!("{id}/{c}"),
        })
    }

    /// The artwork that a pick of artwork names, and the curve if it is one.
    pub fn in_artwork(&self) -> Option<(&str, Option<&str>)> {
        let Sel::Artwork(s) = self else {
            return None;
        };
        Some(s.split_once('/').map_or((s, None), |(a, c)| (a, Some(c))))
    }

    /// In file syntax, with the name of a face or edge.
    fn to_toml(&self, name: Option<&str>) -> String {
        if let Some((artwork, curve)) = self.in_artwork() {
            let curve = curve.map_or(String::new(), |c| format!(", curve = {}", quote(c)));
            return format!("{{ artwork = {}{curve} }}", quote(artwork));
        }
        let name = name.filter(|_| !matches!(self, Sel::Body(_)));
        let name = name.map_or(String::new(), |n| format!(", name = {}", quote(n)));
        format!("{{ {} = {}{name} }}", self.key(), quote(self.id()))
    }

    fn key(&self) -> &'static str {
        match self {
            Sel::Body(_) => "body",
            Sel::Face(_) => "face",
            Sel::Edge(_) => "edge",
            Sel::Vertex(_) => "vertex",
            Sel::Artwork(_) => "artwork",
        }
    }
}

/// What a height is measured from (D15 §2.4, D20 §4.1).
#[derive(Clone, PartialEq, Debug)]
pub enum HeightRef {
    /// A reference by name, as `stock_top`.
    Named(String),
    /// A face, an edge or a corner of the model that the height is tied to.
    /// It has a height only in the frame of its Setup, so whoever reads a
    /// height must ask [`HeightEnv`](crate::resolve::HeightEnv) for it, and
    /// must stop when it is not there.
    Pick(Sel),
}

/// `{ ref, offset }` (D15 §2.4).
#[derive(Clone, PartialEq, Debug)]
pub struct HeightSpec {
    pub reference: HeightRef,
    pub offset: Option<Num>,
}

impl HeightSpec {
    pub fn new(reference: &str, offset: f64) -> HeightSpec {
        HeightSpec {
            reference: HeightRef::Named(reference.to_owned()),
            offset: (offset != 0.0).then_some(Num::float(offset)),
        }
    }

    /// A height tied to `pick`.
    pub fn tied(pick: Sel, offset: f64) -> HeightSpec {
        HeightSpec {
            reference: HeightRef::Pick(pick),
            offset: (offset != 0.0).then_some(Num::float(offset)),
        }
    }

    /// The name of the reference; `None` for a tied height.
    pub fn named(&self) -> Option<&str> {
        match &self.reference {
            HeightRef::Named(s) => Some(s),
            HeightRef::Pick(_) => None,
        }
    }

    /// What the height is tied to.
    pub fn pick(&self) -> Option<&Sel> {
        match &self.reference {
            HeightRef::Named(_) => None,
            HeightRef::Pick(p) => Some(p),
        }
    }

    pub fn offset(&self) -> f64 {
        self.offset.map_or(0.0, |n| n.v)
    }
}

/// A stored parameter value.
#[derive(Clone, PartialEq, Debug)]
pub enum PValue {
    Num(Num),
    Bool(bool),
    /// An enum value, or the string of a `Text` field (D15b §7).
    Enum(String),
    Height(HeightSpec),
    Selection(Vec<Sel>),
    Point([Num; 3]),
    Points(Vec<[Num; 3]>),
    Table(ParamMap),
    Tables(Vec<ParamMap>),
}

impl PValue {
    /// The value in file syntax (an inline TOML value), as an edit carries
    /// it.
    pub fn to_toml(&self) -> String {
        write_value(self)
    }

    pub fn num(&self) -> Option<f64> {
        match self {
            PValue::Num(n) => Some(n.v),
            _ => None,
        }
    }

    /// Every pick in the value, wherever it is: in a selection, in a height,
    /// or in the fields of a table. The match has no `_` arm, so a new kind
    /// of value must say here whether it holds picks.
    pub fn picks(&self) -> Vec<&Sel> {
        match self {
            PValue::Selection(items) => items.iter().collect(),
            PValue::Height(h) => h.pick().into_iter().collect(),
            PValue::Table(m) => m.iter().flat_map(|(_, v)| v.picks()).collect(),
            PValue::Tables(l) => l
                .iter()
                .flat_map(|m| m.iter().flat_map(|(_, v)| v.picks()))
                .collect(),
            PValue::Num(_)
            | PValue::Bool(_)
            | PValue::Enum(_)
            | PValue::Point(_)
            | PValue::Points(_) => Vec::new(),
        }
    }

    /// Gives every pick that [`PValue::picks`] lists the id `f` returns.
    /// Two picks of one selection that become one entity are one pick.
    pub(crate) fn move_picks(&mut self, f: &mut dyn FnMut(&Sel) -> String) {
        match self {
            PValue::Selection(items) => {
                let mut new: Vec<Sel> = Vec::new();
                for s in items.iter() {
                    let s = s.with_id(f(s));
                    if !new.contains(&s) {
                        new.push(s);
                    }
                }
                *items = new;
            }
            PValue::Height(h) => {
                if let HeightRef::Pick(p) = &mut h.reference {
                    *p = p.with_id(f(p));
                }
            }
            PValue::Table(m) => m.move_picks(f),
            PValue::Tables(l) => l.iter_mut().for_each(|m| m.move_picks(f)),
            PValue::Num(_)
            | PValue::Bool(_)
            | PValue::Enum(_)
            | PValue::Point(_)
            | PValue::Points(_) => {}
        }
    }
}

/// Values of one group (or inline table), in field order. Absent keys are
/// not stored.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ParamMap {
    entries: Vec<(&'static str, PValue)>,
}

/// Whether unknown keys are errors or warnings (D15 §1.4).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Unknown {
    Error,
    Warn,
}

impl ParamMap {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&PValue> {
        self.entries.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &PValue)> {
        self.entries.iter().map(|(k, v)| (*k, v))
    }

    fn move_picks(&mut self, f: &mut dyn FnMut(&Sel) -> String) {
        self.entries.iter_mut().for_each(|(_, v)| v.move_picks(f));
    }

    /// The same values with `key` set or cleared. `fields` are those of the
    /// list this is an entry of ([`FieldMeta::item_fields`]).
    ///
    /// # Errors
    ///
    /// No field has this key.
    pub fn with(
        mut self,
        fields: &[FieldMeta],
        key: &str,
        value: Option<PValue>,
    ) -> Result<ParamMap, String> {
        self.put(fields.iter(), key, value)?;
        Ok(self)
    }

    /// Sets or clears `key`, keeping field order. `fields` lists the fields
    /// this map may hold.
    pub(crate) fn put<'a>(
        &mut self,
        fields: impl Iterator<Item = &'a FieldMeta>,
        key: &str,
        value: Option<PValue>,
    ) -> Result<(), String> {
        let order: Vec<&'static str> = fields.map(|m| m.key).collect();
        let Some(&k) = order.iter().find(|&&k| k == key) else {
            return Err(format!("unknown key `{key}`"));
        };
        self.entries.retain(|(e, _)| *e != k);
        if let Some(v) = value {
            self.entries.push((k, v));
            let pos = |k: &str| order.iter().position(|&o| o == k).unwrap_or(usize::MAX);
            self.entries.sort_by_key(|(k, _)| pos(k));
        }
        Ok(())
    }

    /// Reads a TOML table against `fields`. `path` prefixes messages.
    pub(crate) fn from_toml<'a>(
        fields: impl Iterator<Item = &'a FieldMeta> + Clone,
        t: &toml::Table,
        path: &str,
        unknown: Unknown,
        known_elsewhere: &dyn Fn(&str) -> bool,
        warnings: &mut Vec<String>,
    ) -> Result<ParamMap, String> {
        for k in t.keys() {
            if fields.clone().any(|m| m.key == k) {
                continue;
            }
            if known_elsewhere(k) {
                return Err(format!("`{path}.{k}` is not used by this toolpath type"));
            }
            match unknown {
                Unknown::Error => return Err(format!("unknown key `{path}.{k}`")),
                Unknown::Warn => warnings.push(format!("unknown key `{path}.{k}` ignored")),
            }
        }
        let mut entries = Vec::new();
        for m in fields {
            if let Some(v) = t.get(m.key) {
                let p = format!("{path}.{}", m.key);
                let val =
                    convert(m, v, &p, unknown, warnings).map_err(|e| format!("`{p}`: {e}"))?;
                entries.push((m.key, val));
            }
        }
        Ok(ParamMap { entries })
    }

    /// `{ k = v, … }` for an inline table.
    pub(crate) fn inline(&self) -> String {
        if self.entries.is_empty() {
            return "{}".into();
        }
        let parts: Vec<String> = self
            .entries
            .iter()
            .map(|(k, v)| format!("{k} = {}", write_value(v)))
            .collect();
        format!("{{ {} }}", parts.join(", "))
    }

    /// `key = value` lines with aligned `=`; picks carry their names
    /// from `names`.
    pub(crate) fn write_lines(
        &self,
        out: &mut String,
        indent: &str,
        names: &BTreeMap<String, String>,
    ) {
        let w = self.entries.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
        for (k, v) in &self.entries {
            let _ = writeln!(out, "{indent}{k:<w$} = {}", write_value_named(v, names));
        }
    }
}

pub(crate) fn convert(
    m: &FieldMeta,
    v: &toml::Value,
    path: &str,
    unknown: Unknown,
    warnings: &mut Vec<String>,
) -> Result<PValue, String> {
    use toml::Value as V;
    let found = || format!("found {}", v.type_str());
    Ok(match m.kind {
        FieldKind::Length
        | FieldKind::Feed
        | FieldKind::Speed
        | FieldKind::Angle
        | FieldKind::Duration => PValue::Num(Num::from_toml(v)?),
        FieldKind::Count => match v {
            V::Integer(i) => PValue::Num(Num::int(*i)),
            _ => return Err(format!("expected an integer, {}", found())),
        },
        FieldKind::Bool => match v {
            V::Boolean(b) => PValue::Bool(*b),
            _ => return Err(format!("expected true or false, {}", found())),
        },
        FieldKind::Enum(allowed) => match v {
            V::String(s) if allowed.contains(&s.as_str()) => PValue::Enum(s.clone()),
            V::String(s) => {
                return Err(format!("`{s}` is not one of {}", allowed.join(", ")));
            }
            _ => return Err(format!("expected a string, {}", found())),
        },
        FieldKind::Text => match v {
            V::String(s) => PValue::Enum(s.clone()),
            _ => return Err(format!("expected a string, {}", found())),
        },
        FieldKind::Height => PValue::Height(height(v, m.height_refs(), true)?),
        FieldKind::XPos => PValue::Height(height(v, m.height_refs(), false)?),
        FieldKind::Selection => PValue::Selection(selection(v)?),
        FieldKind::Point => PValue::Point(point(v)?),
        FieldKind::Points => match v {
            V::Array(a) => PValue::Points(a.iter().map(point).collect::<Result<_, _>>()?),
            _ => return Err(format!("expected an array of points, {}", found())),
        },
        FieldKind::Table(sub) => match v {
            V::Table(t) => PValue::Table(ParamMap::from_toml(
                sub.iter(),
                t,
                path,
                unknown,
                &|_| false,
                warnings,
            )?),
            _ => return Err(format!("expected an inline table, {}", found())),
        },
        FieldKind::Tables(sub) => {
            let shape = || format!("expected a list of {{ {} = … }}", sub[0].key);
            let V::Array(items) = v else {
                return Err(shape());
            };
            let mut out = Vec::with_capacity(items.len());
            for (i, it) in items.iter().enumerate() {
                let t = it.as_table().ok_or_else(shape)?;
                // An unknown key could be a feed or a depth that the user
                // counts on.
                out.push(ParamMap::from_toml(
                    sub.iter(),
                    t,
                    &format!("{path}[{}]", i + 1),
                    Unknown::Error,
                    &|_| false,
                    warnings,
                )?);
            }
            PValue::Tables(out)
        }
    })
}

/// `{ ref, offset }`. `tied`: the reference may be a pick of the model. An
/// X position takes names only.
fn height(v: &toml::Value, refs: &[&str], tied: bool) -> Result<HeightSpec, String> {
    let toml::Value::Table(t) = v else {
        return Err(format!(
            "expected {{ ref, offset }}, found {}",
            v.type_str()
        ));
    };
    if let Some(k) = t.keys().find(|k| *k != "ref" && *k != "offset") {
        return Err(format!("unknown key `{k}` in a height"));
    }
    let reference = match t.get("ref") {
        Some(toml::Value::String(s)) if refs.contains(&s.as_str()) => HeightRef::Named(s.clone()),
        Some(toml::Value::String(s)) => {
            let what = if tied {
                "a height reference"
            } else {
                "an X reference"
            };
            return Err(format!("`{s}` is not {what} ({})", refs.join(", ")));
        }
        Some(toml::Value::Table(p)) if tied => HeightRef::Pick(height_pick(p)?),
        Some(toml::Value::Table(_)) => {
            return Err(format!(
                "an X position is not tied to the model: `ref` is one of {}",
                refs.join(", ")
            ));
        }
        _ => return Err("a height needs `ref`".into()),
    };
    let offset = t.get("offset").map(Num::from_toml).transpose()?;
    Ok(HeightSpec { reference, offset })
}

/// The pick that a height is tied to: a face, an edge or a corner.
fn height_pick(t: &toml::Table) -> Result<Sel, String> {
    const SHAPE: &str = "a tied height has `ref = { face | edge | vertex = id [, name = \"…\"] }`";
    if t.keys()
        .any(|k| !["face", "edge", "vertex", "name"].contains(&k.as_str()))
    {
        return Err(SHAPE.into());
    }
    let pick = model_pick(t, SHAPE)?;
    let start = match &pick {
        Sel::Face(_) => "f-",
        Sel::Edge(_) => "e-",
        Sel::Vertex(_) => "v-",
        Sel::Body(_) | Sel::Artwork(_) => return Err(SHAPE.into()),
    };
    if !pick.id().starts_with(start) {
        return Err(format!("`{}` is no {}", pick.id(), pick.key()));
    }
    Ok(pick)
}

fn selection(v: &toml::Value) -> Result<Vec<Sel>, String> {
    let toml::Value::Array(items) = v else {
        return Err(format!("expected an array, found {}", v.type_str()));
    };
    items
        .iter()
        .map(|it| {
            const SHAPE: &str = "each item must be { body | face | edge = id [, name = \"…\"] } or \
                                 { artwork = id [, curve = id] }";
            let t = it.as_table().ok_or(SHAPE)?;
            if t.contains_key("artwork") || t.contains_key("curve") {
                return artwork_pick(t).map_err(|e| e.unwrap_or_else(|| SHAPE.into()));
            }
            match model_pick(t, SHAPE)? {
                Sel::Vertex(id) => Err(format!(
                    "`{id}` is a corner, and only a height can be tied to one"
                )),
                s => Ok(s),
            }
        })
        .collect()
}

/// One pick of the model, `{ face = id [, name = "…"] }`; `shape` is the
/// message for a table of another form.
fn model_pick(t: &toml::Table, shape: &str) -> Result<Sel, String> {
    // A pick may carry its name (spec 02 §2.1).
    let name = match t.get("name") {
        None => None,
        Some(toml::Value::String(s)) => Some(s),
        Some(_) => return Err("a pick's `name` is a string".into()),
    };
    let mut keys = t.iter().filter(|(k, _)| *k != "name");
    let (Some((k, id)), None) = (keys.next(), keys.next()) else {
        return Err(shape.into());
    };
    if name.is_some() && k == "body" {
        return Err("a body pick has no `name`".into());
    }
    let id = id.as_str().ok_or("ids are strings")?.to_owned();
    if id.contains('/') {
        return Err(format!(
            "`{id}` is no {k}: a curve on a Sheet is {{ artwork = id, curve = id }}"
        ));
    }
    match k.as_str() {
        "body" => Ok(Sel::Body(id)),
        "face" => Ok(Sel::Face(id)),
        "edge" => Ok(Sel::Edge(id)),
        "vertex" => Ok(Sel::Vertex(id)),
        _ => Err(format!("`{k}` is not body, face or edge")),
    }
}

/// `{ artwork = "a1" }` or `{ artwork = "a1", curve = "e-g1.1.17" }`; the
/// error `None` for a table of another shape.
fn artwork_pick(t: &toml::Table) -> Result<Sel, Option<String>> {
    if t.contains_key("name") {
        return Err(Some("a pick of artwork has no `name`".into()));
    }
    if t.keys().any(|k| k != "artwork" && k != "curve") {
        return Err(None);
    }
    let id = |k: &str| match t.get(k) {
        None => Ok(None),
        Some(toml::Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(Some("ids are strings".to_owned())),
    };
    let artwork = id("artwork")?.ok_or(None)?;
    let curve = id("curve")?;
    if artwork.contains('/') || artwork.is_empty() {
        return Err(Some(format!(
            "`{artwork}` is no artwork: a curve of it is {{ artwork = id, curve = id }}"
        )));
    }
    match curve {
        Some(c) if !c.starts_with("e-") || c.contains('/') => {
            Err(Some(format!("`{c}` is no curve of an artwork")))
        }
        _ => Ok(Sel::artwork(artwork, curve)),
    }
}

fn point(v: &toml::Value) -> Result<[Num; 3], String> {
    match v.as_array().map(Vec::as_slice) {
        Some([x, y, z]) => Ok([Num::from_toml(x)?, Num::from_toml(y)?, Num::from_toml(z)?]),
        _ => Err("expected a point [x, y, z]".into()),
    }
}

/// `(id, name)` of each pick with a name in the file form of a field: the
/// items of a selection, or the `ref` of a tied height.
pub(crate) fn pick_names(v: &toml::Value) -> Vec<(String, String)> {
    let items = match v {
        toml::Value::Array(items) => items.as_slice(),
        toml::Value::Table(t) => t.get("ref").map_or(&[][..], std::slice::from_ref),
        _ => &[],
    };
    items
        .iter()
        .filter_map(|it| {
            let t = it.as_table()?;
            let name = t.get("name")?.as_str()?;
            let id = ["face", "edge", "vertex"].iter().find_map(|k| t.get(*k))?;
            Some((id.as_str()?.to_owned(), name.to_owned()))
        })
        .collect()
}

/// A selection in file form, each pick with its name when it has one:
/// `[{ face = "f-0.3", name = "F2:top" }, …]`.
pub fn selection_toml(items: &[(Sel, Option<String>)]) -> String {
    let parts: Vec<String> = items.iter().map(|(s, n)| s.to_toml(n.as_deref())).collect();
    format!("[{}]", parts.join(", "))
}

/// A height in file form, with the name of what it is tied to:
/// `{ ref = { face = "f-0.3", name = "F2:top" }, offset = -0.5 }`.
pub fn height_toml(h: &HeightSpec, name: Option<&str>) -> String {
    let r = match &h.reference {
        HeightRef::Named(s) => quote(s),
        HeightRef::Pick(p) => p.to_toml(name),
    };
    match h.offset {
        None => format!("{{ ref = {r} }}"),
        Some(o) => format!("{{ ref = {r}, offset = {} }}", o.to_toml()),
    }
}

/// [`write_value`], with the names of picks in `names` (id → name).
pub(crate) fn write_value_named(v: &PValue, names: &BTreeMap<String, String>) -> String {
    match v {
        PValue::Selection(items) if !names.is_empty() => {
            let named: Vec<(Sel, Option<String>)> = items
                .iter()
                .map(|s| (s.clone(), names.get(s.id()).cloned()))
                .collect();
            selection_toml(&named)
        }
        PValue::Height(h) => {
            let name = h.pick().and_then(|p| names.get(p.id()));
            height_toml(h, name.map(String::as_str))
        }
        _ => write_value(v),
    }
}

/// TOML basic string.
pub(crate) fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn write_point(p: &[Num; 3]) -> String {
    format!(
        "[{}, {}, {}]",
        p[0].to_toml(),
        p[1].to_toml(),
        p[2].to_toml()
    )
}

pub(crate) fn write_value(v: &PValue) -> String {
    match v {
        PValue::Num(n) => n.to_toml(),
        PValue::Bool(b) => b.to_string(),
        PValue::Enum(s) => quote(s),
        PValue::Height(h) => height_toml(h, None),
        PValue::Selection(items) => {
            let parts: Vec<String> = items.iter().map(|s| s.to_toml(None)).collect();
            format!("[{}]", parts.join(", "))
        }
        PValue::Point(p) => write_point(p),
        PValue::Points(ps) => {
            let parts: Vec<String> = ps.iter().map(write_point).collect();
            format!("[{}]", parts.join(", "))
        }
        PValue::Table(m) => m.inline(),
        PValue::Tables(l) => {
            let parts: Vec<String> = l.iter().map(ParamMap::inline).collect();
            format!("[{}]", parts.join(", "))
        }
    }
}
