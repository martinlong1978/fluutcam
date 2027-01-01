// SPDX-License-Identifier: MIT OR Apache-2.0

//! Toolpath parameters: field metadata, stored values, load and save
//! (D06 §3, D15).
//!
//! Every group is stored as a [`ParamMap`] checked against the type's field
//! table. Load, save, validation and the result hash all walk the same
//! table, so they cannot disagree about which fields exist.

mod meta;
mod tables;
pub(crate) mod value;

#[cfg(test)]
mod tests;

pub use meta::{Class, ConstVal, DefaultRule, FieldKind, FieldMeta, Group, ToolpathTypeId};
pub use tables::{FEED_REFS, HEIGHT_REFS, X_REFS};
pub use value::{HeightRef, HeightSpec, Num, PValue, ParamMap, Sel, height_toml, selection_toml};

use std::collections::BTreeMap;
use std::fmt::Write;
use value::Unknown;

/// All parameter groups of one toolpath.
#[derive(Clone, PartialEq, Debug)]
pub struct Params {
    kind: ToolpathTypeId,
    groups: [ParamMap; 5],
    /// Face, edge and corner names of the picks, by entity id (spec 02 §2.1).
    /// Only ids some pick holds are kept.
    names: BTreeMap<String, String>,
}

impl Params {
    /// No local values: every field takes its default.
    pub fn new(kind: ToolpathTypeId) -> Params {
        Params {
            kind,
            groups: Default::default(),
            names: BTreeMap::new(),
        }
    }

    pub fn kind(&self) -> ToolpathTypeId {
        self.kind
    }

    pub fn group(&self, g: Group) -> &ParamMap {
        &self.groups[g.index()]
    }

    /// The field at `path` (`group.key` or `group.key.sub`), if the type
    /// declares it.
    pub fn meta(kind: ToolpathTypeId, path: &str) -> Option<&'static FieldMeta> {
        let mut it = path.split('.');
        let g = Group::from_key(it.next()?)?;
        let key = it.next()?;
        let m = kind.group_fields(g).find(|m| m.key == key)?;
        match it.next() {
            None => Some(m),
            Some(sub) if it.next().is_none() => m.sub_fields().iter().find(|s| s.key == sub),
            Some(_) => None,
        }
    }

    /// Whether the picked faces limit where the toolpath cuts: the 3-D
    /// roughing types clear the stock over them only (D15b §4). Without a
    /// pick, and with a whole body among the picks, there is no such limit.
    pub fn limited_to_faces(&self) -> bool {
        let rough = matches!(
            self.kind,
            ToolpathTypeId::Pocket3d | ToolpathTypeId::OptimisedLoad3d
        );
        rough
            && matches!(self.get("geometry.drive_faces"), Some(PValue::Selection(s))
                if !s.is_empty() && !s.iter().any(|s| matches!(s, Sel::Body(_))))
    }

    /// The default of the field at `path` for this toolpath: never
    /// [`DefaultRule::ByFaces`], but the constant it means here.
    pub fn default_of(&self, path: &str) -> Option<DefaultRule> {
        Params::meta(self.kind, path).map(|m| match m.default {
            DefaultRule::ByFaces { picked, .. } if self.limited_to_faces() => {
                DefaultRule::Const(picked)
            }
            DefaultRule::ByFaces { whole, .. } => DefaultRule::Const(whole),
            d => d,
        })
    }

    /// Every leaf field of the type with its path, in canonical order.
    pub fn leaf_fields(kind: ToolpathTypeId) -> Vec<(String, &'static FieldMeta)> {
        let mut out = Vec::new();
        for m in kind.fields() {
            let base = format!("{}.{}", m.group.key(), m.key);
            match m.kind {
                FieldKind::Table(sub) => {
                    for s in sub {
                        out.push((format!("{base}.{}", s.key), s));
                    }
                }
                _ => out.push((base, m)),
            }
        }
        out
    }

    /// The local value at `path`, or `None` when absent.
    pub fn get(&self, path: &str) -> Option<&PValue> {
        let mut it = path.split('.');
        let g = Group::from_key(it.next()?)?;
        let v = self.groups[g.index()].get(it.next()?)?;
        match it.next() {
            None => Some(v),
            Some(sub) => match v {
                PValue::Table(t) => t.get(sub),
                _ => None,
            },
        }
    }

    /// The toolpath starts from the in-process stock of the earlier
    /// toolpaths in its Setup (`rest_from = "previous"`, D15 §2.3.2).
    pub fn reads_in_process(&self) -> bool {
        matches!(self.get("geometry.rest_from"), Some(PValue::Enum(s)) if s == "previous")
    }

    /// The result depends on the in-process stock: rest machining, or
    /// links that stop above it (D08 §8.2).
    pub fn reads_stock(&self) -> bool {
        self.reads_in_process() || self.kind.links_over_stock()
    }

    pub fn is_set(&self, path: &str) -> bool {
        self.get(path).is_some()
    }

    /// Sets (`Some`) or clears (`None`) a local value. The value must fit
    /// the field kind; ranges are checked by validation, not here.
    pub fn set(&mut self, path: &str, value: Option<PValue>) -> Result<(), String> {
        self.set_value(path, value)?;
        self.prune_names();
        Ok(())
    }

    fn set_value(&mut self, path: &str, value: Option<PValue>) -> Result<(), String> {
        let meta = Params::meta(self.kind, path)
            .ok_or_else(|| format!("`{path}` is not a field of {}", self.kind))?;
        if let Some(v) = &value
            && !fits(meta, v)
        {
            return Err(format!("`{path}`: wrong kind of value"));
        }
        let mut it = path.split('.');
        let g = Group::from_key(it.next().unwrap_or_default()).ok_or("bad group")?;
        let key = it.next().unwrap_or_default();
        let fields = self.kind.group_fields(g);
        let map = &mut self.groups[g.index()];
        match it.next() {
            None => map.put(fields, key, value),
            Some(sub) => {
                let parent = self
                    .kind
                    .group_fields(g)
                    .find(|m| m.key == key)
                    .ok_or("bad key")?;
                let mut t = match map.get(key) {
                    Some(PValue::Table(t)) => t.clone(),
                    _ => ParamMap::default(),
                };
                t.put(parent.sub_fields().iter(), sub, value)?;
                let v = (!t.is_empty()).then_some(PValue::Table(t));
                map.put(fields, key, v)
            }
        }
    }

    /// Sets or clears the value at `path` from its file form. Unknown keys
    /// inside an inline table are errors here.
    pub fn set_toml(&mut self, path: &str, value: Option<&toml::Value>) -> Result<(), String> {
        let meta = Params::meta(self.kind, path)
            .ok_or_else(|| format!("`{path}` is not a field of {}", self.kind))?;
        let v = match value {
            None => None,
            Some(v) => {
                let mut w = Vec::new();
                Some(
                    value::convert(meta, v, path, Unknown::Error, &mut w)
                        .map_err(|e| format!("`{path}`: {e}"))?,
                )
            }
        };
        self.set_value(path, v)?;
        // Names given with the picks replace the ones stored; picks given
        // without a name keep theirs.
        if matches!(meta.kind, FieldKind::Selection | FieldKind::Height)
            && let Some(v) = value
        {
            self.names.extend(value::pick_names(v));
        }
        self.prune_names();
        Ok(())
    }

    /// Gives picks other ids: `f(field, id)` is the new one, `None` for no
    /// change. It reaches every pick that [`Params::selections`] lists, those
    /// of tied heights too. A name goes with its pick, and two picks of one
    /// field that become one entity are one pick.
    pub fn move_selections(&mut self, f: &dyn Fn(&str, &str) -> Option<String>) {
        let mut names = BTreeMap::new();
        for (path, _) in Params::leaf_fields(self.kind) {
            let Some(mut v) = self.get(&path).filter(|v| !v.picks().is_empty()).cloned() else {
                continue;
            };
            v.move_picks(&mut |s| {
                let id = f(&path, s.id()).unwrap_or_else(|| s.id().to_owned());
                if let Some(n) = self.names.get(s.id()) {
                    names.insert(id.clone(), n.clone());
                }
                id
            });
            // The same field with the same kind of value: it fits.
            let _ = self.set_value(&path, Some(v));
        }
        self.names = names;
    }

    /// The name stored for the pick of entity `id`.
    pub fn pick_name(&self, id: &str) -> Option<&str> {
        self.names.get(id).map(String::as_str)
    }

    /// Whether any pick stores a name.
    pub fn has_pick_names(&self) -> bool {
        !self.names.is_empty()
    }

    /// The local value at `path` in file syntax, picks with their names,
    /// as an edit carries it.
    pub fn field_toml(&self, path: &str) -> Option<String> {
        self.get(path)
            .map(|v| value::write_value_named(v, &self.names))
    }

    /// Drops names of ids no pick holds.
    fn prune_names(&mut self) {
        if self.names.is_empty() {
            return;
        }
        let held: std::collections::BTreeSet<String> = self
            .selections()
            .into_iter()
            .map(|(_, s)| s.id().to_owned())
            .collect();
        self.names.retain(|id, _| held.contains(id));
    }

    /// Every pick with its field, in field order: the selected entities, and
    /// what heights are tied to.
    pub fn selections(&self) -> Vec<(String, Sel)> {
        let mut out = Vec::new();
        for (path, _) in Params::leaf_fields(self.kind) {
            if let Some(v) = self.get(&path) {
                out.extend(v.picks().into_iter().map(|s| (path.clone(), s.clone())));
            }
        }
        out
    }

    /// Reads the group tables of a toolpath table. Other keys of `tp` are
    /// left to the caller.
    pub fn from_toml(
        kind: ToolpathTypeId,
        tp: &toml::Table,
        warnings: &mut Vec<String>,
    ) -> Result<Params, String> {
        let mut p = Params::new(kind);
        for g in Group::ALL {
            let Some(v) = tp.get(g.key()) else { continue };
            let t = v
                .as_table()
                .ok_or_else(|| format!("`{}` must be a table", g.key()))?;
            let unknown = if g == Group::Passes {
                Unknown::Error
            } else {
                Unknown::Warn
            };
            p.groups[g.index()] = ParamMap::from_toml(
                kind.group_fields(g),
                t,
                g.key(),
                unknown,
                &|k| tables::known_in_any_type(g, k),
                warnings,
            )?;
        }
        for (path, _) in Params::leaf_fields(kind) {
            let holds_picks =
                |m: &FieldMeta| matches!(m.kind, FieldKind::Selection | FieldKind::Height);
            if Params::meta(kind, &path).is_some_and(holds_picks) {
                let mut v = Some(&toml::Value::Table(tp.clone()));
                for k in path.split('.') {
                    v = v.and_then(|x| x.get(k));
                }
                if let Some(v) = v {
                    p.names.extend(value::pick_names(v));
                }
            }
        }
        p.prune_names();
        Ok(p)
    }

    /// Writes the non-empty group tables of a toolpath in a Setup.
    pub fn write(&self, out: &mut String, indent: &str) {
        for g in Group::ALL {
            let m = &self.groups[g.index()];
            if m.is_empty() {
                continue;
            }
            let _ = writeln!(out, "\n{indent}[setup.toolpath.{}]", g.key());
            m.write_lines(out, indent, &self.names);
        }
    }

    /// Canonical text of every field of class `class`, one `path = value`
    /// line each, absent fields as `path = -`. The result hash uses the R
    /// lines (D15 §1.8).
    pub fn class_text(&self, class: Class) -> String {
        let mut out = String::new();
        for (path, m) in Params::leaf_fields(self.kind) {
            if m.class != class {
                continue;
            }
            match self.get(&path) {
                Some(v) => {
                    let _ = writeln!(out, "{path} = {}", value::write_value(v));
                }
                None => {
                    let _ = writeln!(out, "{path} = -");
                }
            }
        }
        out
    }
}

fn fits(meta: &FieldMeta, v: &PValue) -> bool {
    match (meta.kind, v) {
        (
            FieldKind::Length
            | FieldKind::Feed
            | FieldKind::Speed
            | FieldKind::Angle
            | FieldKind::Duration,
            PValue::Num(_),
        ) => true,
        (FieldKind::Count, PValue::Num(n)) => n.int,
        (FieldKind::Bool, PValue::Bool(_)) => true,
        (FieldKind::Text, PValue::Enum(_)) => true,
        (FieldKind::Enum(allowed), PValue::Enum(s)) => allowed.contains(&s.as_str()),
        (kind @ (FieldKind::Height | FieldKind::XPos), PValue::Height(h)) => match &h.reference {
            HeightRef::Named(s) => meta.height_refs().contains(&s.as_str()),
            HeightRef::Pick(p) => {
                kind == FieldKind::Height
                    && matches!(p, Sel::Face(_) | Sel::Edge(_) | Sel::Vertex(_))
            }
        },
        (FieldKind::Selection, PValue::Selection(s)) => {
            !s.iter().any(|s| matches!(s, Sel::Vertex(_)))
        }
        (FieldKind::Point, PValue::Point(_)) => true,
        (FieldKind::Points, PValue::Points(_)) => true,
        // Sub-fields were checked when the table was read.
        (FieldKind::Table(_), PValue::Table(_)) => true,
        (FieldKind::Tables(_), PValue::Tables(_)) => true,
        _ => false,
    }
}
