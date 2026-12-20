// SPDX-License-Identifier: MIT OR Apache-2.0

//! Post block merging (D10 §2, spec 05 §5.2.2) and `flatten`.
//!
//! A block in a layer is `{ mode?, lines?, replace_line?, remove_line?,
//! before?, after? }`. Each line is a string or `{ id?, when?, line }`. The
//! merged block is `{ lines = [...] }`, every line a table that also records
//! the layer that supplied or last changed it (`layer`), for `explain`.
//!
//! `mode = "noop"` declares a block that writes nothing: it merges to
//! `{ lines = [], noop = true }`. That differs from `mode = "remove"`, which
//! leaves the block unset (`{ lines = [] }`), so the engine falls back as if
//! the post had no such block (spec 05 §5.2.2, issue #78).

use fluut_model::{DefError, DefRef, DefStore, LayerId, ModeMerger, Resolved, resolve};
use std::collections::BTreeSet;
use toml::{Table, Value};

#[cfg(test)]
mod tests;

/// The schema name and major version of native post files (spec 02 §2).
pub const POST_FORMAT: &str = "fluut.post/1";

const LINE_KEYS: [&str; 4] = ["id", "when", "line", "layer"];

/// The [`ModeMerger`] for posts: handles every `blocks.<name>` table.
#[derive(Debug, Default)]
pub struct PostMerger;

fn is_block_path(path: &str) -> bool {
    path.strip_prefix("blocks.")
        .is_some_and(|name| !name.is_empty() && !name.contains('.'))
}

impl ModeMerger for PostMerger {
    fn handles(&self, path: &str) -> bool {
        is_block_path(path) || path == "dialect"
    }

    fn merge_mode(
        &self,
        path: &str,
        parent: Option<&Value>,
        child: &Table,
        layer: &LayerId,
    ) -> Result<Value, DefError> {
        let err = |msg: String| DefError::Merge {
            layer: layer.clone(),
            path: path.to_owned(),
            msg,
        };
        if path == "dialect" {
            if child.contains_key("mode") {
                return Err(err("`mode` is not allowed on `dialect`".into()));
            }
            let mut out = match parent {
                Some(Value::Table(t)) => t.clone(),
                _ => Table::new(),
            };
            change_dialect(&mut out, child).map_err(err)?;
            return Ok(Value::Table(out));
        }
        if !is_block_path(path) {
            return Err(err("`mode` is only allowed on `blocks.<name>`".into()));
        }
        let parent_lines = match parent {
            None => Vec::new(),
            Some(p) => p
                .get("lines")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|l| line_table(&l, None).map_err(err))
                .collect::<Result<Vec<_>, _>>()?,
        };
        let mode = match child.get("mode") {
            None => "replace",
            Some(Value::String(m)) => m.as_str(),
            Some(v) => return Err(err(format!("`mode` must be a string, not {v}"))),
        };
        let allowed: &[&str] = match mode {
            "patch" => &["mode", "replace_line", "remove_line", "before", "after"],
            "noop" => &["mode"],
            _ => &["mode", "lines"],
        };
        if let Some(k) = child.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(err(format!("`{k}` is not allowed with mode `{mode}`")));
        }
        let own = || -> Result<Vec<Table>, DefError> {
            match child.get("lines") {
                None => Ok(Vec::new()),
                Some(v) => lines_of(v, layer).map_err(err),
            }
        };
        let lines = match mode {
            "replace" => own()?,
            "append" => [parent_lines, own()?].concat(),
            "prepend" => [own()?, parent_lines].concat(),
            "remove" | "noop" => Vec::new(),
            "patch" => patch(parent_lines, child, layer).map_err(err)?,
            m => {
                return Err(err(format!(
                    "unknown mode `{m}` (replace, append, prepend, remove, noop, patch)"
                )));
            }
        };
        let mut ids = BTreeSet::new();
        for l in &lines {
            if let Some(id) = l.get("id").and_then(Value::as_str)
                && !ids.insert(id)
            {
                return Err(err(format!("duplicate line id `{id}`")));
            }
        }
        let mut out = Table::new();
        out.insert(
            "lines".into(),
            Value::Array(lines.into_iter().map(Value::Table).collect()),
        );
        if mode == "noop" {
            out.insert("noop".into(), Value::Boolean(true));
        }
        Ok(Value::Table(out))
    }
}

/// The `[dialect]` lists a layer may add to or remove from, with the
/// letter their codes start with (none for word letters).
const DIALECT_LISTS: [(&str, Option<char>); 5] = [
    ("g_codes", Some('G')),
    ("m_codes", Some('M')),
    ("axes", None),
    ("words", None),
    ("integer_words", None),
];

/// Applies one layer's `[dialect]` table to the dialect so far: a key the
/// layer gives replaces the parent's value, then `remove_<list>` and
/// `add_<list>` change the parent's lists (spec 05 §5.5.3). Codes compare
/// by value (`G00` is `G0`); a code added that is listed already is kept
/// once.
fn change_dialect(dialect: &mut Table, layer: &Table) -> Result<(), String> {
    for (k, v) in layer {
        match k.strip_prefix("add_").or_else(|| k.strip_prefix("remove_")) {
            None => {
                dialect.insert(k.clone(), v.clone());
            }
            Some(list) if DIALECT_LISTS.iter().any(|(l, _)| *l == list) => {}
            Some(_) => {
                return Err(format!(
                    "unknown key `{k}`: `add_` and `remove_` go with g_codes, m_codes, \
                     axes, words or integer_words"
                ));
            }
        }
    }
    for (list, letter) in DIALECT_LISTS {
        let add = dialect_items(layer, &format!("add_{list}"), letter)?;
        let remove = dialect_items(layer, &format!("remove_{list}"), letter)?;
        if add.is_empty() && remove.is_empty() {
            continue;
        }
        if let Some((_, c)) = add.iter().find(|(_, a)| remove.iter().any(|(_, r)| r == a)) {
            return Err(format!("{c} is in both `add_{list}` and `remove_{list}`"));
        }
        let mut items = match dialect.get(list) {
            None => Vec::new(),
            Some(_) => dialect_items(dialect, list, letter)?,
        };
        for (text, key) in remove {
            let Some(i) = items.iter().position(|(_, k)| *k == key) else {
                return Err(format!(
                    "`remove_{list}` names {text}, which the list does not have"
                ));
            };
            items.remove(i);
        }
        for (text, key) in add {
            if !items.iter().any(|(_, k)| *k == key) {
                items.push((text, key));
            }
        }
        dialect.insert(
            list.to_owned(),
            Value::Array(items.into_iter().map(|(t, _)| Value::String(t)).collect()),
        );
    }
    Ok(())
}

/// The strings of list `key`, each with the value it compares by.
fn dialect_items(
    t: &Table,
    key: &str,
    letter: Option<char>,
) -> Result<Vec<(String, String)>, String> {
    let Some(v) = t.get(key) else {
        return Ok(Vec::new());
    };
    let bad = || format!("`{key}` must be a list of strings");
    let mut out = Vec::new();
    for item in v.as_array().ok_or_else(bad)? {
        let text = item.as_str().ok_or_else(bad)?;
        let compare = match letter {
            Some(l) => crate::dialect::normalise_code(text)
                .filter(|c| c.starts_with(l))
                .ok_or_else(|| format!("`{key}` names `{text}`, which is not a {l} code"))?,
            None => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_alphabetic() => {
                        c.to_ascii_uppercase().to_string()
                    }
                    _ => return Err(format!("`{key}` names `{text}`, which is not one letter")),
                }
            }
        };
        out.push((text.to_owned(), compare));
    }
    Ok(out)
}

/// Applies the `add_<list>` and `remove_<list>` keys a machine's post
/// overrides left in `[dialect]` (spec 05 §5.2.3), then drops them.
fn settle_dialect(resolved: &mut Resolved) -> Result<(), String> {
    let Some(Value::Table(d)) = resolved.table.get_mut("dialect") else {
        return Ok(());
    };
    let changes: Table = d
        .iter()
        .filter(|(k, _)| k.starts_with("add_") || k.starts_with("remove_"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if changes.is_empty() {
        return Ok(());
    }
    d.retain(|k, _| !changes.contains_key(k));
    change_dialect(d, &changes)
}

/// Normalises one line to a table. `layer`, if given, replaces any recorded
/// layer.
fn line_table(v: &Value, layer: Option<&LayerId>) -> Result<Table, String> {
    let mut t = match v {
        Value::String(s) => {
            let mut t = Table::new();
            t.insert("line".into(), Value::String(s.clone()));
            t
        }
        Value::Table(t) => {
            if let Some(k) = t.keys().find(|k| !LINE_KEYS.contains(&k.as_str())) {
                return Err(format!("unknown line key `{k}`"));
            }
            for k in LINE_KEYS {
                if let Some(x) = t.get(k)
                    && !x.is_str()
                {
                    return Err(format!("line `{k}` must be a string"));
                }
            }
            if !t.contains_key("line") {
                return Err("line table without `line`".into());
            }
            t.clone()
        }
        _ => return Err(format!("a line must be a string or table, not {v}")),
    };
    if let Some(l) = layer {
        t.insert("layer".into(), Value::String(l.0.clone()));
    }
    Ok(t)
}

fn lines_of(v: &Value, layer: &LayerId) -> Result<Vec<Table>, String> {
    v.as_array()
        .ok_or_else(|| "`lines` must be an array".to_owned())?
        .iter()
        .map(|l| line_table(l, Some(layer)))
        .collect()
}

fn position(lines: &[Table], id: &str) -> Result<usize, String> {
    lines
        .iter()
        .position(|l| l.get("id").and_then(Value::as_str) == Some(id))
        .ok_or_else(|| format!("no line with id `{id}`"))
}

fn id_table<'a>(child: &'a Table, key: &str) -> Result<Option<&'a Table>, String> {
    match child.get(key) {
        None => Ok(None),
        Some(Value::Table(t)) => Ok(Some(t)),
        Some(_) => Err(format!("`{key}` must be a table of line id = value")),
    }
}

/// Applies `replace_line`, `remove_line`, `before`, `after` in that order
/// (D10 §2).
fn patch(mut lines: Vec<Table>, child: &Table, layer: &LayerId) -> Result<Vec<Table>, String> {
    if let Some(t) = id_table(child, "replace_line")? {
        for (id, text) in t {
            let i = position(&lines, id)?;
            let text = text
                .as_str()
                .ok_or_else(|| format!("replace_line.{id} must be a string"))?;
            lines[i].insert("line".into(), Value::String(text.to_owned()));
            lines[i].insert("layer".into(), Value::String(layer.0.clone()));
        }
    }
    if let Some(v) = child.get("remove_line") {
        let ids = v
            .as_array()
            .ok_or_else(|| "`remove_line` must be an array of ids".to_owned())?;
        for id in ids {
            let id = id
                .as_str()
                .ok_or_else(|| "`remove_line` must be an array of ids".to_owned())?;
            let i = position(&lines, id)?;
            lines.remove(i);
        }
    }
    for (key, offset) in [("before", 0), ("after", 1)] {
        if let Some(t) = id_table(child, key)? {
            for (id, new) in t {
                let i = position(&lines, id)? + offset;
                let new = lines_of(new, layer)?;
                lines.splice(i..i, new);
            }
        }
    }
    Ok(lines)
}

/// Resolves a post and applies machine overrides, if any (spec 05 §5.2.2,
/// §5.2.3).
pub fn resolve_post(
    store: &dyn DefStore,
    r: &DefRef,
    overrides: Option<(&Table, &LayerId)>,
) -> Result<Resolved, DefError> {
    let mut out = resolve(store, r, &PostMerger)?;
    if let Some((ov, layer)) = overrides {
        fluut_model::apply_overrides(&mut out, ov, layer)?;
        settle_dialect(&mut out).map_err(|msg| DefError::Merge {
            layer: layer.clone(),
            path: "dialect".to_owned(),
            msg,
        })?;
    }
    Ok(out)
}

/// The resolved post as a standalone post file: no `extends`, no mixins, no
/// `mode` keys except `mode = "noop"` for a no-op block; line ids and
/// conditions kept (spec 05 §5.2.4).
pub fn flatten(resolved: &Resolved, id: &str, version: &str) -> String {
    let mut t = Table::new();
    t.insert("format".into(), Value::String(POST_FORMAT.into()));
    t.insert("id".into(), Value::String(id.into()));
    t.insert("version".into(), Value::String(version.into()));
    let mut body = resolved.table.clone();
    if let Some(Value::Table(blocks)) = body.get_mut("blocks") {
        for (_, b) in blocks.iter_mut() {
            if b.get("noop").and_then(Value::as_bool) == Some(true) {
                let mut t = Table::new();
                t.insert("mode".into(), Value::String("noop".into()));
                *b = Value::Table(t);
                continue;
            }
            let Some(Value::Array(lines)) = b.get_mut("lines") else {
                continue;
            };
            for l in lines.iter_mut() {
                if let Value::Table(lt) = l {
                    lt.remove("layer");
                    if lt.len() == 1
                        && let Some(Value::String(s)) = lt.get("line")
                    {
                        *l = Value::String(s.clone());
                    }
                }
            }
        }
    }
    t.extend(body);
    toml::to_string(&t).expect("a TOML table always serialises")
}
