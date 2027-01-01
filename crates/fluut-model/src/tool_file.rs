// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tool library files written by the Tools window (spec 02 §2.4): one tool
//! written back, a tool added or removed, and a copy of a whole library under
//! a new id.
//!
//! Files are edited with `toml_edit`, so comments, key order and layout
//! survive. A key whose value does not change is not touched, and a changed
//! value keeps the comment after it. Keys the window does not know (the
//! `names` table, unknown keys) are left as they are.

use crate::tools::{Holder, Preset, Tool, ToolShape};
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

/// The `shape` word of a shape, as the file spells it.
pub fn shape_word(s: ToolShape) -> &'static str {
    match s {
        ToolShape::Flat => "flat",
        ToolShape::Ball => "ball",
        ToolShape::Bull => "bull",
        ToolShape::V => "v",
        ToolShape::Taper => "taper",
        ToolShape::Drill => "drill",
    }
}

fn parse(src: &str) -> Result<DocumentMut, String> {
    src.parse::<DocumentMut>().map_err(|e| e.to_string())
}

/// A copy of the library file `src` as library `id` named `name`, version
/// 1.0. Everything else, comments included, is kept.
pub fn copy_library(src: &str, id: &str, name: &str) -> Result<String, String> {
    let mut doc = parse(src)?;
    let root = doc.as_table_mut();
    set(root, "id", Value::from(id));
    set(root, "name", Value::from(name));
    root.remove("version");
    Ok(doc.to_string())
}

/// The `[[tool]]` tables of the document.
fn tools_mut(doc: &mut DocumentMut) -> Result<&mut ArrayOfTables, String> {
    let root = doc.as_table_mut();
    if root.get("tool").is_none() {
        root.insert("tool", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    root.get_mut("tool")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| "the tools are not written as `[[tool]]` tables".to_owned())
}

fn is_tool(t: &Table, id: &str) -> bool {
    t.get("id").and_then(Item::as_str) == Some(id)
}

/// Writes `tool` into the library file `src`, over the tool with the same
/// id.
pub fn write_tool(src: &str, tool: &Tool) -> Result<String, String> {
    let mut doc = parse(src)?;
    let tools = tools_mut(&mut doc)?;
    let t = tools
        .iter_mut()
        .find(|t| is_tool(t, &tool.id))
        .ok_or_else(|| format!("the library has no tool `{}`", tool.id))?;
    fill(t, tool);
    Ok(doc.to_string())
}

/// Adds `tool` at the end of the library file `src`.
pub fn add_tool(src: &str, tool: &Tool) -> Result<String, String> {
    let mut doc = parse(src)?;
    let tools = tools_mut(&mut doc)?;
    if tools.iter().any(|t| is_tool(t, &tool.id)) {
        return Err(format!("the library has a tool `{}` already", tool.id));
    }
    let mut t = Table::new();
    fill(&mut t, tool);
    tools.push(t);
    Ok(doc.to_string())
}

/// Removes the tool `id` from the library file `src`.
pub fn remove_tool(src: &str, id: &str) -> Result<String, String> {
    let mut doc = parse(src)?;
    let tools = tools_mut(&mut doc)?;
    let at = tools
        .iter()
        .position(|t| is_tool(t, id))
        .ok_or_else(|| format!("the library has no tool `{id}`"))?;
    tools.remove(at);
    Ok(doc.to_string())
}

fn fill(t: &mut Table, tool: &Tool) {
    set(t, "id", Value::from(tool.id.as_str()));
    set(t, "name", Value::from(tool.name.as_str()));
    set(t, "number", Value::from(i64::from(tool.number)));
    set(t, "shape", Value::from(shape_word(tool.shape)));
    set(t, "diameter", Value::from(tool.diameter));
    for (key, v) in [
        ("corner_radius", tool.corner_radius),
        ("flute_length", tool.flute_length),
        ("half_angle_deg", tool.half_angle_deg),
        ("tip_diameter", tool.tip_diameter),
        ("point_angle_deg", tool.point_angle_deg),
        ("pitch", tool.pitch),
        ("overall_length", tool.overall_length),
        ("shank_diameter", tool.shank_diameter),
    ] {
        put(t, key, v);
    }
    // `centre_cutting` is on unless the file says otherwise.
    if tool.centre_cutting {
        t.remove("centre_cutting");
    } else {
        set(t, "centre_cutting", Value::from(false));
    }
    put_holder(t, tool.holder.as_ref());
    put_presets(t, &tool.presets);
}

fn put_holder(t: &mut Table, h: Option<&Holder>) {
    let Some(h) = h else {
        t.remove("holder");
        return;
    };
    match t.get_mut("holder").and_then(Item::as_table_like_mut) {
        Some(old) => {
            set(old, "diameter", Value::from(h.diameter));
            set(old, "length", Value::from(h.length));
        }
        None => {
            let mut i = InlineTable::new();
            i.insert("diameter", Value::from(h.diameter));
            i.insert("length", Value::from(h.length));
            t.insert("holder", Item::Value(Value::InlineTable(i)));
        }
    }
}

fn put_presets(t: &mut Table, presets: &[Preset]) {
    if presets.is_empty() {
        t.remove("preset");
        return;
    }
    if t.get("preset").and_then(Item::as_array_of_tables).is_none() {
        t.insert("preset", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let Some(list) = t.get_mut("preset").and_then(Item::as_array_of_tables_mut) else {
        return;
    };
    while list.len() > presets.len() {
        list.remove(list.len() - 1);
    }
    while list.len() < presets.len() {
        list.push(Table::new());
    }
    for (p, e) in list.iter_mut().zip(presets) {
        set(p, "material", Value::from(e.material.as_str()));
        for (key, v) in [
            ("rpm", e.rpm),
            ("feed", e.feed),
            ("plunge", e.plunge),
            ("stepover", e.stepover),
            ("stepover_rough", e.stepover_rough),
            ("step_down", e.step_down),
            ("optimal_load", e.optimal_load),
        ] {
            put(p, key, v);
        }
    }
}

/// Sets or removes a number.
fn put(t: &mut dyn TableLike, key: &str, v: Option<f64>) {
    match v {
        Some(v) => set(t, key, Value::from(v)),
        None => {
            t.remove(key);
        }
    }
}

/// Whether `old` already says what `new` says (`6` and `6.0` agree).
fn same(old: &Value, new: &Value) -> bool {
    match (old.as_float().or(old.as_integer().map(|i| i as f64)), new) {
        (Some(a), Value::Float(b)) => a == *b.value(),
        _ => {
            old.as_str().zip(new.as_str()).is_some_and(|(a, b)| a == b)
                || old
                    .as_integer()
                    .zip(new.as_integer())
                    .is_some_and(|(a, b)| a == b)
                || old
                    .as_bool()
                    .zip(new.as_bool())
                    .is_some_and(|(a, b)| a == b)
        }
    }
}

fn set(t: &mut dyn TableLike, key: &str, v: Value) {
    match t.get_mut(key) {
        Some(Item::Value(old)) => {
            if !same(old, &v) {
                let decor = old.decor().clone();
                *old = v;
                *old.decor_mut() = decor;
            }
        }
        _ => {
            t.insert(key, Item::Value(v));
        }
    }
}

#[cfg(test)]
mod tests;
