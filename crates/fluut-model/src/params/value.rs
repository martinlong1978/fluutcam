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
    /// Artwork on the Sheet: `a1` for all of it, `a1/e-g1.1.17` for one of
    /// its curves (D19 §3.6). Outside this crate it is made with
    /// [`Sel::artwork`].
    Artwork(String),
}

impl Sel {
    pub fn id(&self) -> &str {
        match self {
            Sel::Body(s) | Sel::Face(s) | Sel::Edge(s) | Sel::Artwork(s) => s,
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
            Sel::Artwork(_) => "artwork",
        }
    }
}

/// `{ ref, offset }` (D15 §2.4).
#[derive(Clone, PartialEq, Debug)]
pub struct HeightSpec {
    pub reference: String,
    pub offset: Option<Num>,
}

impl HeightSpec {
    pub fn new(reference: &str, offset: f64) -> HeightSpec {
        HeightSpec {
            reference: reference.to_owned(),
            offset: (offset != 0.0).then_some(Num::float(offset)),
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
        FieldKind::Height => PValue::Height(height(v, m.height_refs(), "a height reference")?),
        FieldKind::XPos => PValue::Height(height(v, m.height_refs(), "an X reference")?),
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

fn height(v: &toml::Value, refs: &[&str], what: &str) -> Result<HeightSpec, String> {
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
        Some(toml::Value::String(s)) if refs.contains(&s.as_str()) => s.clone(),
        Some(toml::Value::String(s)) => {
            return Err(format!("`{s}` is not {what} ({})", refs.join(", ")));
        }
        _ => return Err("a height needs `ref`".into()),
    };
    let offset = t.get("offset").map(Num::from_toml).transpose()?;
    Ok(HeightSpec { reference, offset })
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
            // A face or edge may carry its name (spec 02 §2.1).
            let name = match t.get("name") {
                None => None,
                Some(toml::Value::String(s)) => Some(s),
                Some(_) => return Err("a pick's `name` is a string".into()),
            };
            let mut keys = t.iter().filter(|(k, _)| *k != "name");
            let (Some((k, id)), None) = (keys.next(), keys.next()) else {
                return Err(SHAPE.into());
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
                _ => Err(format!("`{k}` is not body, face or edge")),
            }
        })
        .collect()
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

/// `(id, name)` of each face or edge pick with a name in a selection's
/// file form.
pub(crate) fn selection_names(v: &toml::Value) -> Vec<(String, String)> {
    let Some(items) = v.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|it| {
            let t = it.as_table()?;
            let name = t.get("name")?.as_str()?;
            let id = t.get("face").or_else(|| t.get("edge"))?.as_str()?;
            Some((id.to_owned(), name.to_owned()))
        })
        .collect()
}

/// A selection in file form, each pick with its name when it has one:
/// `[{ face = "f-0.3", name = "F2:top" }, …]`.
pub fn selection_toml(items: &[(Sel, Option<String>)]) -> String {
    let parts: Vec<String> = items.iter().map(|(s, n)| s.to_toml(n.as_deref())).collect();
    format!("[{}]", parts.join(", "))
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
        PValue::Height(h) => match h.offset {
            None => format!("{{ ref = {} }}", quote(&h.reference)),
            Some(o) => format!(
                "{{ ref = {}, offset = {} }}",
                quote(&h.reference),
                o.to_toml()
            ),
        },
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
