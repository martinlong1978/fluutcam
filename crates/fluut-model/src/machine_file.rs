// SPDX-License-Identifier: MIT OR Apache-2.0

//! Machine files written by the Machines window (spec 02 §2.3): a new
//! machine that extends another, a copy under a new id, and the main fields
//! written back into an existing file.
//!
//! Files are edited with `toml_edit`, so the user's comments, key order and
//! layout survive: a key whose value does not change is not touched, and a
//! changed value keeps the comment after it. A key the form does not know
//! (gear ranges, unknown keys, post overrides other than the values of
//! options) is left as it is.
//!
//! A machine that `extends` another writes only what differs from its
//! parent: a value equal to the parent's is not added to the file, and an
//! empty value is removed, so the parent's value applies again.

use crate::defs::Def;
use crate::machine::{
    CENTRE_KEYS, ChangerKind, Direction, MACHINE_FORMAT, MachineFields, RotaryAxis,
    ToolChangeStyle, TouchPlate, ZProbe,
};
use std::collections::BTreeMap;
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

#[cfg(test)]
mod tests;

/// The fields the Machines window edits, in file units (mm, mm/min,
/// rev/min, degrees).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MachineSpec {
    pub id: String,
    pub name: String,
    /// Post reference, e.g. `fluut/linuxcnc@1`.
    pub post: Option<String>,
    /// The machine is homed before a program runs (#172).
    pub homed: bool,
    /// X, Y and Z travel, each `[min, max]`.
    pub travel: [Option<[f64; 2]>; 3],
    pub rpm: Option<[f64; 2]>,
    pub max_cut: Option<f64>,
    pub max_rapid: Option<f64>,
    pub changer: ChangerKind,
    pub slots: Option<u32>,
    /// How tools are changed (issue #80).
    pub style: ToolChangeStyle,
    /// A Z re-probe after each change with the pause style.
    pub reprobe_z: bool,
    /// How the re-probe sets Z.
    pub z_probe: ZProbe,
    pub touch_plate: Option<TouchPlate>,
    /// Retract and park at the end of each program.
    pub park_at_end: bool,
    pub rotary: Vec<RotaryAxis>,
    /// The values the machine gives post options (#111), by name: the
    /// `"options.<name>.value"` entries of its `post_overrides`. An option
    /// that is not here has the post's default.
    pub options: BTreeMap<String, toml::Value>,
}

impl MachineSpec {
    /// The spec of a resolved machine.
    pub fn from_fields(id: &str, f: &MachineFields) -> MachineSpec {
        MachineSpec {
            id: id.to_owned(),
            name: f.name.clone(),
            post: f.post.clone(),
            homed: f.homed,
            travel: [f.travel.x, f.travel.y, f.travel.z],
            rpm: f.spindle.rpm,
            max_cut: f.feed.max_cut,
            max_rapid: f.feed.max_rapid,
            changer: f.tool_changer.kind,
            slots: f.tool_changer.slots,
            style: f.tool_changer.style,
            reprobe_z: f.tool_changer.reprobe_z,
            z_probe: f.tool_changer.z_probe,
            touch_plate: f.touch_plate,
            park_at_end: f.park.at_end,
            rotary: f.axis.rotary.clone(),
            options: f
                .option_overrides()
                .into_iter()
                .filter(|o| o.key == "value")
                .map(|o| (o.name, o.value))
                .collect(),
        }
    }
}

fn parse(src: &str) -> Result<DocumentMut, String> {
    src.parse::<DocumentMut>().map_err(|e| e.to_string())
}

/// The text of a new machine `id` that extends `parent` (`id@major`) and
/// has its own name: every other value comes from the parent.
pub fn new_extending(id: &str, name: &str, parent: &str) -> String {
    let q = |s: &str| Value::from(s).to_string();
    format!(
        "# Made in the FluutCAM Machines window. Values not given here come\n\
         # from the machine it extends.\n\
         format  = {}\n\
         id      = {}\n\
         version = \"1.0\"\n\
         name    = {}\n\
         extends = {}\n",
        q(MACHINE_FORMAT),
        q(id),
        q(name),
        q(parent)
    )
}

/// A copy of the machine file `src` as machine `id` named `name`, version
/// 1.0; everything else, comments included, is kept.
pub fn copy_text(src: &str, id: &str, name: &str) -> Result<String, String> {
    let mut doc = parse(src)?;
    let root = doc.as_table_mut();
    set(root, "id", Value::from(id));
    set(root, "version", Value::from("1.0"));
    set(root, "name", Value::from(name));
    Ok(doc.to_string())
}

/// Writes `spec` into the machine file `src`. `parent` is the spec of the
/// machine it extends, if it extends one.
pub fn write(
    src: &str,
    spec: &MachineSpec,
    parent: Option<&MachineSpec>,
) -> Result<String, String> {
    let mut doc = parse(src)?;
    let root = doc.as_table_mut();
    let same = |f: &dyn Fn(&MachineSpec) -> bool| parent.is_some_and(f);
    set(root, "id", Value::from(spec.id.as_str()));
    put(
        root,
        &["name"],
        Some(Value::from(spec.name.as_str())),
        same(&|p| p.name == spec.name),
    );
    put(
        root,
        &["post"],
        spec.post.as_deref().map(Value::from),
        same(&|p| p.post == spec.post),
    );
    // A default is written only to change a key the file has, or to
    // differ from the parent: a file without the key has the default.
    let default_or = |v: Value, is_default: bool| (parent.is_some() || !is_default).then_some(v);
    put(
        root,
        &["homed"],
        default_or(Value::from(spec.homed), !spec.homed),
        same(&|p| p.homed == spec.homed),
    );
    for (i, k) in ["x", "y", "z"].into_iter().enumerate() {
        put(
            root,
            &["travel", k],
            spec.travel[i].map(|v| numbers(&v)),
            same(&|p| p.travel[i] == spec.travel[i]),
        );
    }
    put(
        root,
        &["spindle", "rpm"],
        spec.rpm.map(|v| numbers(&v)),
        same(&|p| p.rpm == spec.rpm),
    );
    put(
        root,
        &["feed", "max_cut"],
        spec.max_cut.map(number),
        same(&|p| p.max_cut == spec.max_cut),
    );
    put(
        root,
        &["feed", "max_rapid"],
        spec.max_rapid.map(number),
        same(&|p| p.max_rapid == spec.max_rapid),
    );
    put(
        root,
        &["tool_changer", "kind"],
        Some(Value::from(spec.changer.as_str())),
        same(&|p| p.changer == spec.changer),
    );
    put(
        root,
        &["tool_changer", "slots"],
        spec.slots.map(|n| Value::from(i64::from(n))),
        same(&|p| p.slots == spec.slots),
    );
    put(
        root,
        &["tool_changer", "style"],
        default_or(
            Value::from(spec.style.as_str()),
            spec.style == ToolChangeStyle::default(),
        ),
        same(&|p| p.style == spec.style),
    );
    put(
        root,
        &["tool_changer", "reprobe_z"],
        default_or(Value::from(spec.reprobe_z), spec.reprobe_z),
        same(&|p| p.reprobe_z == spec.reprobe_z),
    );
    put(
        root,
        &["tool_changer", "z_probe"],
        default_or(
            Value::from(spec.z_probe.as_str()),
            spec.z_probe == ZProbe::default(),
        ),
        same(&|p| p.z_probe == spec.z_probe),
    );
    let plate = spec.touch_plate;
    let same_plate = same(&|p| p.touch_plate == plate);
    put(
        root,
        &["touch_plate", "position"],
        plate.map(|p| numbers(&p.position)),
        same_plate,
    );
    for (key, v) in [
        ("thickness", plate.map(|p| p.thickness)),
        ("probe_feed", plate.map(|p| p.probe_feed)),
        ("max_depth", plate.map(|p| p.max_depth)),
    ] {
        put(root, &["touch_plate", key], v.map(number), same_plate);
    }
    // A plate without its values does not read; none at all is no plate.
    if root
        .get("touch_plate")
        .and_then(Item::as_table_like)
        .is_some_and(|t| t.is_empty())
    {
        root.remove("touch_plate");
    }
    put(
        root,
        &["park", "at_end"],
        default_or(Value::from(spec.park_at_end), !spec.park_at_end),
        same(&|p| p.park_at_end == spec.park_at_end),
    );
    put_rotary(root, spec, parent);
    put_options(root, spec, parent);
    Ok(doc.to_string())
}

/// `v` as an item value; `None` for one that cannot stand in a file.
fn edit_value(v: &toml::Value) -> Option<Value> {
    match v {
        toml::Value::String(s) => Some(Value::from(s.as_str())),
        toml::Value::Integer(i) => Some(Value::from(*i)),
        toml::Value::Float(f) => Some(number(*f)),
        toml::Value::Boolean(b) => Some(Value::from(*b)),
        other => other.to_string().parse().ok(),
    }
}

/// `item` as a machine reads it, without its layout: a date reads as text.
fn plain(item: &Item) -> Option<toml::Value> {
    let text = format!("v = {}", item.as_value()?);
    match text.parse::<toml::Table>().ok()?.remove("v")? {
        toml::Value::Datetime(d) => Some(toml::Value::String(d.to_string())),
        v => Some(v),
    }
}

/// Every place of `t` that holds an option's value: the option's name, and
/// the keys that lead to it. A path may be one quoted key
/// (`"options.x.value"`), dotted keys or tables.
fn option_places(t: &dyn TableLike) -> Vec<(String, Vec<String>)> {
    fn walk(
        t: &dyn TableLike,
        path: &[String],
        keys: &[String],
        out: &mut Vec<(String, Vec<String>)>,
    ) {
        for (k, item) in t.iter() {
            let mut path = path.to_vec();
            path.extend(k.split('.').map(str::to_owned));
            let mut keys = keys.to_vec();
            keys.push(k.to_owned());
            if path[0] != "options" {
                continue;
            }
            if path.len() == 3 && path[2] == "value" {
                out.push((path[1].clone(), keys));
            } else if path.len() < 3
                && let Some(t) = item.as_table_like()
            {
                walk(t, &path, &keys, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(t, &[], &[], &mut out);
    out
}

/// The values of the post options (#111). Only these entries of
/// `post_overrides` are changed, and only where the value changes.
fn put_options(root: &mut Table, spec: &MachineSpec, parent: Option<&MachineSpec>) {
    const TABLE: &str = "post_overrides";
    let places = root
        .get(TABLE)
        .and_then(Item::as_table_like)
        .map(option_places)
        .unwrap_or_default();
    for (name, keys) in &places {
        let Some(t) = root.get_mut(TABLE).and_then(Item::as_table_like_mut) else {
            return;
        };
        match spec.options.get(name) {
            Some(v) => {
                let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
                let Some((key, dirs)) = keys.split_last() else {
                    continue;
                };
                if let Some(t) = table_at(t, dirs, false)
                    && t.get(key).and_then(plain).as_ref() != Some(v)
                    && let Some(v) = edit_value(v)
                {
                    set(t, key, v);
                }
            }
            None => {
                let homeless = remove_option(t, keys);
                if let Some(text) = homeless
                    && let Some(Item::Table(t)) = root.get_mut(TABLE)
                {
                    append_suffix(t.decor_mut(), &text);
                }
            }
        }
    }
    let missing: Vec<(&String, Value)> = spec
        .options
        .iter()
        .filter(|(name, _)| !places.iter().any(|(n, _)| n == *name))
        .filter(|(name, v)| parent.is_none_or(|p| p.options.get(*name) != Some(*v)))
        .filter_map(|(name, v)| Some((name, edit_value(v)?)))
        .collect();
    if !missing.is_empty()
        && let Some(t) = table_at(root, &[TABLE], true)
    {
        for (name, v) in missing {
            set(t, &format!("options.{name}.value"), v);
        }
    }
    // The heading goes with its last entry, unless it has a comment.
    if !places.is_empty()
        && let Some(Item::Table(t)) = root.get(TABLE)
        && t.is_empty()
        && !has_comment(t.decor())
    {
        root.remove(TABLE);
    }
}

fn has_comment(d: &toml_edit::Decor) -> bool {
    [d.prefix(), d.suffix()]
        .into_iter()
        .flatten()
        .any(|r| r.as_str().is_some_and(|s| s.contains('#')))
}

/// Removes the entry at `keys`, and the tables it leaves empty. A comment
/// right above the entry, or on its line, is about it and goes too; one
/// with an empty line after it is kept: before the next entry, else after
/// the one before. Returned when the table has no other entry.
fn remove_option(t: &mut dyn TableLike, keys: &[String]) -> Option<String> {
    let (first, rest) = keys.split_first()?;
    if !rest.is_empty() {
        let mut homeless = None;
        if let Some(inner) = t.get_mut(first).and_then(Item::as_table_like_mut) {
            homeless = remove_option(inner, rest);
            if !inner.is_empty() {
                return homeless;
            }
        }
        t.remove(first);
        return homeless;
    }
    let above = t
        .key(first)
        .and_then(|k| k.leaf_decor().prefix()?.as_str())
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let keep = above
        .rfind("\n\n")
        .map(|i| above[..i + 2].to_owned())
        .filter(|s| s.contains('#'));
    let names: Vec<String> = t.iter().map(|(k, _)| k.to_owned()).collect();
    let at = names.iter().position(|k| k == first);
    t.remove(first);
    let (keep, at) = (keep?, at?);
    if let Some(next) = names.get(at + 1)
        && let Some(mut k) = t.key_mut(next)
    {
        let d = k.leaf_decor_mut();
        let own = d.prefix().and_then(|p| p.as_str()).unwrap_or_default();
        let joined = format!("{keep}{own}");
        d.set_prefix(joined);
    } else if at > 0
        && let Some(Item::Value(v)) = t.get_mut(&names[at - 1])
    {
        append_suffix(v.decor_mut(), &keep);
    } else {
        return Some(keep);
    }
    None
}

/// Puts the comment lines `text` on the lines after the item of `d`.
fn append_suffix(d: &mut toml_edit::Decor, text: &str) {
    let own = d.suffix().and_then(|p| p.as_str()).unwrap_or_default();
    let joined = format!("{own}\n{}", text.trim_end());
    d.set_suffix(joined);
}

/// `v` as a TOML number: an integer when it is whole, as people write
/// them. Noise from a unit conversion (`48in` is 1219.1999999999998 mm)
/// is rounded away at a millionth.
fn number(v: f64) -> Value {
    let r = (v * 1e6).round() / 1e6;
    let v = if (r - v).abs() <= 1e-9 * v.abs().max(1.0) {
        r
    } else {
        v
    };
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}

fn numbers(v: &[f64]) -> Value {
    let mut a = Array::new();
    for x in v {
        a.push(number(*x));
    }
    Value::Array(a)
}

fn as_number(v: &Value) -> Option<f64> {
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
}

/// Whether two values are equal as data (`10000` and `10000.0` are).
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| same_value(a, b))
        }
        _ => match (as_number(a), as_number(b)) {
            (Some(x), Some(y)) => x == y,
            _ => match (a.as_str(), b.as_str()) {
                (Some(x), Some(y)) => x == y,
                _ => a.as_bool().is_some() && a.as_bool() == b.as_bool(),
            },
        },
    }
}

/// Sets `key` in `t`. An equal value is left as written; a changed one
/// keeps the spacing and the comment around it.
fn set(t: &mut dyn TableLike, key: &str, v: Value) {
    match t.get_mut(key) {
        Some(Item::Value(old)) => {
            if !same_value(old, &v) {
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

fn lookup<'a>(t: &'a dyn TableLike, path: &[&str]) -> Option<&'a Item> {
    let (first, rest) = path.split_first()?;
    let item = t.get(first)?;
    if rest.is_empty() {
        Some(item)
    } else {
        lookup(item.as_table_like()?, rest)
    }
}

/// The table at `dirs`, made when `create` is set and it is missing.
fn table_at<'a>(
    t: &'a mut dyn TableLike,
    dirs: &[&str],
    create: bool,
) -> Option<&'a mut dyn TableLike> {
    let Some((first, rest)) = dirs.split_first() else {
        return Some(t);
    };
    if t.get(first).and_then(Item::as_table_like).is_none() {
        if !create {
            return None;
        }
        t.insert(first, Item::Table(Table::new()));
    }
    table_at(t.get_mut(first)?.as_table_like_mut()?, rest, create)
}

/// Writes `new` at `path`, or removes the key when it is `None`.
/// `inherited`: the value equals the parent's, so it is added only to
/// update a key the file has already.
fn put(root: &mut Table, path: &[&str], new: Option<Value>, inherited: bool) {
    let Some((key, dirs)) = path.split_last() else {
        return;
    };
    if inherited && lookup(root, path).is_none() {
        return;
    }
    match new {
        None => {
            if let Some(t) = table_at(root, dirs, false) {
                t.remove(key);
            }
        }
        Some(v) => {
            if let Some(t) = table_at(root, dirs, true) {
                set(t, key, v);
            }
        }
    }
}

fn put_rotary(root: &mut Table, spec: &MachineSpec, parent: Option<&MachineSpec>) {
    // With a travel of its own the machine does not take a position from the
    // machine it extends (`Machine::resolve`), so one that is to stay is
    // written (#215).
    let stays = |p: &MachineSpec| {
        (0..3).any(|k| {
            p.travel[k] != spec.travel[k] && spec.rotary.iter().any(|a| a.centre[k].is_some())
        })
    };
    let inherited = parent.is_some_and(|p| p.rotary == spec.rotary && !stays(p));
    if inherited && lookup(root, &["axis", "rotary"]).is_none() {
        return;
    }
    if spec.rotary.is_empty() {
        if parent.is_some_and(|p| !p.rotary.is_empty()) {
            // An empty list replaces the parent's axes.
            if let Some(axis) = table_at(root, &["axis"], true) {
                axis.insert("rotary", Item::Value(Value::Array(Array::new())));
            }
            if let Some(Item::Table(t)) = root.get_mut("axis") {
                t.set_implicit(false);
            }
        } else if let Some(axis) = table_at(root, &["axis"], false) {
            axis.remove("rotary");
            if axis.is_empty() {
                root.remove("axis");
            }
        }
        return;
    }
    if root.get("axis").and_then(Item::as_table_like).is_none() {
        let mut t = Table::new();
        t.set_implicit(true);
        root.insert("axis", Item::Table(t));
    }
    let Some(axis) = table_at(root, &["axis"], false) else {
        return;
    };
    if !matches!(axis.get("rotary"), Some(Item::ArrayOfTables(_))) {
        axis.insert("rotary", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let Some(Item::ArrayOfTables(list)) = axis.get_mut("rotary") else {
        return;
    };
    while list.len() > spec.rotary.len() {
        list.remove(list.len() - 1);
    }
    for (i, a) in spec.rotary.iter().enumerate() {
        if i >= list.len() {
            list.push(Table::new());
        }
        if let Some(t) = list.get_mut(i) {
            write_axis(t, a);
        }
    }
}

fn write_axis(t: &mut Table, a: &RotaryAxis) {
    set(t, "name", Value::from(a.name.as_str()));
    set(t, "parallel_to", Value::from(a.parallel_to.as_str()));
    write_centre(t, &a.centre);
    set(t, "continuous", Value::from(a.continuous));
    if a.direction != Direction::RightHand || t.contains_key("direction") {
        let d = match a.direction {
            Direction::RightHand => "right_hand",
            Direction::LeftHand => "left_hand",
        };
        set(t, "direction", Value::from(d));
    }
    for (key, code) in [("clamp", &a.clamp), ("unclamp", &a.unclamp)] {
        match code {
            Some(c) => set(t, key, Value::from(c.as_str())),
            None => {
                t.remove(key);
            }
        }
    }
    if a.limits_deg.is_empty() {
        t.remove("limits_deg");
    } else {
        set(t, "limits_deg", numbers(&a.limits_deg));
    }
    if a.unwind || t.contains_key("unwind") {
        set(t, "unwind", Value::from(a.unwind));
    }
    match a.max_rpm {
        Some(v) => set(t, "max_rpm", Value::from(v)),
        None => {
            t.remove("max_rpm");
        }
    }
}

/// Writes the coordinates of `centre` that are known, in the form the file
/// has: a list needs all three.
fn write_centre(t: &mut Table, centre: &[Option<f64>; 3]) {
    if centre.iter().all(Option::is_none) {
        t.remove("centre");
        return;
    }
    let is_table = |t: &Table| t.get("centre").is_some_and(Item::is_table_like);
    if let ([Some(x), Some(y), Some(z)], false) = (centre, is_table(t)) {
        set(t, "centre", numbers(&[*x, *y, *z]));
        return;
    }
    if !is_table(t) {
        set(t, "centre", Value::InlineTable(InlineTable::new()));
    }
    if let Some(c) = t.get_mut("centre").and_then(Item::as_table_like_mut) {
        for (k, v) in CENTRE_KEYS.iter().zip(centre) {
            match v {
                Some(v) => set(c, k, number(*v)),
                None => {
                    c.remove(k);
                }
            }
        }
        c.fmt();
    }
}

/// Whether `text` reads as a machine definition.
pub fn check(text: &str) -> Result<Def, String> {
    let def = Def::from_toml(text).map_err(|e| e.to_string())?;
    match def.table.get("format").and_then(|v| v.as_str()) {
        Some(MACHINE_FORMAT) => Ok(def),
        _ => Err(format!("`format` is not `{MACHINE_FORMAT}`")),
    }
}
