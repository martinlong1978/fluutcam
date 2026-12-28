// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inlays (D19 §3.9, §4.6): one object with two halves, a pocket and a plug,
//! each on a Sheet. The two cannot get different depths or tools, because
//! there is one of each. The toolpaths are made from it in `fluut-core`.
//!
//! **Order.** Each half is a row among the toolpaths of its Sheet. It has the
//! row that it comes after, and not a number: so the file says in words where
//! it is, and a toolpath that is added elsewhere moves nothing. [`rows`] gives
//! the order, and [`set_rows`] writes one.

use super::read::{LoadError, R, err};
use super::write::{Block, inline};
use super::*;
use crate::params::value::quote;
use std::collections::BTreeSet;
use toml::{Table, Value};

/// One of the two parts that are glued together.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Half {
    Pocket,
    Plug,
}

impl Half {
    pub const ALL: [Half; 2] = [Half::Pocket, Half::Plug];

    pub fn as_str(self) -> &'static str {
        match self {
            Half::Pocket => "pocket",
            Half::Plug => "plug",
        }
    }

    pub fn parse(s: &str) -> Option<Half> {
        Half::ALL.into_iter().find(|h| h.as_str() == s)
    }

    pub fn other(self) -> Half {
        match self {
            Half::Pocket => Half::Plug,
            Half::Plug => Half::Pocket,
        }
    }
}

/// Where a half is.
#[derive(Clone, PartialEq, Debug)]
pub struct HalfSpec {
    /// The Sheet that it is cut from; `None` until one is chosen.
    pub setup: Option<String>,
    /// The row of that Sheet that it comes after: the id of a toolpath, or
    /// that of a half ([`half_id`]). `None` for the first row.
    pub after: Option<String>,
    pub enabled: bool,
    /// Where the plug lies, as [`Placed`] has it. The pocket lies where its
    /// artwork is placed, and does not use these.
    pub anchor: SheetAt,
    pub at: [Num; 2],
    pub turn: Num,
}

impl HalfSpec {
    /// In the middle of the Sheet `setup`, before its toolpaths.
    pub fn on(setup: Option<&str>) -> HalfSpec {
        HalfSpec {
            setup: setup.map(str::to_owned),
            after: None,
            enabled: true,
            anchor: SheetAt::Centre,
            at: [Num::int(0); 2],
            turn: Num::int(0),
        }
    }
}

/// A V inlay. Lengths are in mm.
#[derive(Clone, PartialEq, Debug)]
pub struct Inlay {
    pub id: String,
    pub name: String,
    pub artwork: String,
    /// The V tool of both halves; empty until one is chosen.
    pub tool: String,
    /// What the V tool has in place of its preset.
    pub spindle_rpm: Option<Num>,
    pub feed: Option<Num>,
    pub step_down: Option<Num>,
    pub stepover: Option<Num>,
    /// `None` until it is given: a guess would be cut.
    pub pocket_depth: Option<Num>,
    /// Between the floor of the pocket and the face of the plug.
    pub glue_gap: Num,
    /// Between the two sheets.
    pub surface_gap: Num,
    /// How far round the plug its sheet is cleared.
    pub border: Num,
    /// The tools that clear the floors of both halves, before the V tool:
    /// entries as in a list of tools (D19 §4.2).
    pub clear_tools: Vec<ParamMap>,
    pub pocket: HalfSpec,
    pub plug: HalfSpec,
}

impl Inlay {
    pub fn new(id: &str, name: &str, artwork: &str, tool: &str) -> Inlay {
        Inlay {
            id: id.to_owned(),
            name: name.to_owned(),
            artwork: artwork.to_owned(),
            tool: tool.to_owned(),
            spindle_rpm: None,
            feed: None,
            step_down: None,
            stepover: None,
            pocket_depth: None,
            glue_gap: Num::float(GLUE_GAP),
            surface_gap: Num::float(SURFACE_GAP),
            border: Num::int(BORDER),
            clear_tools: Vec::new(),
            pocket: HalfSpec::on(None),
            plug: HalfSpec::on(None),
        }
    }

    pub fn half(&self, half: Half) -> &HalfSpec {
        match half {
            Half::Pocket => &self.pocket,
            Half::Plug => &self.plug,
        }
    }

    pub fn half_mut(&mut self, half: Half) -> &mut HalfSpec {
        match half {
            Half::Pocket => &mut self.pocket,
            Half::Plug => &mut self.plug,
        }
    }

    /// Its name, or its id when it has none.
    pub fn title(&self) -> &str {
        if self.name.trim().is_empty() {
            &self.id
        } else {
            &self.name
        }
    }
}

const GLUE_GAP: f64 = 0.5;
const SURFACE_GAP: f64 = 1.0;
const BORDER: i64 = 10;

/// The id of a half as a row of its Sheet: `i1~pocket`. Its parts are
/// `i1~pocket~1` and so on ([`PART`]).
pub fn half_id(inlay: &str, half: Half) -> String {
    format!("{inlay}{PART}{}", half.as_str())
}

/// The inlay and the half of `id`, the id of a half or of a part of it.
pub fn half_of(id: &str) -> Option<(&str, Half)> {
    let (inlay, rest) = id.split_once(PART)?;
    let half = rest.split_once(PART).map_or(rest, |(h, _)| h);
    Some((inlay, Half::parse(half)?))
}

/// A row of a Setup, in machining order.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Row<'a> {
    Toolpath(&'a Toolpath),
    Half(&'a Inlay, Half),
}

impl Row<'_> {
    pub fn id(&self) -> String {
        match self {
            Row::Toolpath(t) => t.id.clone(),
            Row::Half(i, h) => half_id(&i.id, *h),
        }
    }
}

/// The toolpaths of `setup` and the halves on it, in machining order. Halves
/// that come after the same row are in the order of the inlays, a pocket
/// before its plug.
pub fn rows<'a>(p: &'a Project, setup: &str) -> Vec<Row<'a>> {
    let mut out: Vec<Row> = (p.setup(setup).into_iter())
        .flat_map(|s| s.toolpaths.iter().map(Row::Toolpath))
        .collect();
    let all = (p.inlays.iter()).flat_map(|i| Half::ALL.map(|h| (i, h)));
    let mut left: Vec<(&Inlay, Half)> = all
        .filter(|(i, h)| i.half(*h).setup.as_deref() == Some(setup))
        .collect();
    // From the last to the first: each goes right behind its row, and so
    // before those that are there already.
    left.reverse();
    while !left.is_empty() {
        let before = left.len();
        left.retain(|&(i, h)| {
            let at = match &i.half(h).after {
                None => Some(0),
                Some(a) => out.iter().position(|r| r.id() == *a).map(|k| k + 1),
            };
            if let Some(at) = at {
                out.insert(at, Row::Half(i, h));
            }
            at.is_none()
        });
        if left.len() == before {
            // Rows that wait for each other; no file and no edit gives them.
            out.extend(left.drain(..).rev().map(|(i, h)| Row::Half(i, h)));
        }
    }
    out
}

/// The ids of the rows of `setup`.
pub(crate) fn row_ids(p: &Project, setup: &str) -> Vec<String> {
    rows(p, setup).iter().map(Row::id).collect()
}

/// Lets each half on `setup` come after the row that is before it in
/// `order`, which has every row of the Setup.
pub(crate) fn set_rows(p: &mut Project, order: &[String]) {
    for (k, id) in order.iter().enumerate() {
        let Some((inlay, half)) = half_of(id) else {
            continue;
        };
        if let Some(i) = p.inlays.iter_mut().find(|i| i.id == inlay) {
            i.half_mut(half).after = k.checked_sub(1).map(|b| order[b].clone());
        }
    }
}

/// The keys of an inlay that can change, in file order after `id`.
pub(crate) const INLAY_KEYS: [&str; 12] = [
    "name",
    "artwork",
    "tool",
    "spindle_rpm",
    "feed",
    "step_down",
    "stepover",
    "pocket_depth",
    "glue_gap",
    "surface_gap",
    "border",
    "clear_tools",
];

/// The keys of a half, in file order. A pocket has no place of its own.
pub(crate) const HALF_KEYS: [&str; 6] = ["setup", "after", "enabled", "anchor", "at", "turn"];

/// The keys of a half that say where it lies.
const PLACE: [&str; 3] = ["anchor", "at", "turn"];

/// The number of an inlay that `k` names.
fn number<'a>(i: &'a mut Inlay, k: &str) -> Option<&'a mut Option<Num>> {
    match k {
        "spindle_rpm" => Some(&mut i.spindle_rpm),
        "feed" => Some(&mut i.feed),
        "step_down" => Some(&mut i.step_down),
        "stepover" => Some(&mut i.stepover),
        "pocket_depth" => Some(&mut i.pocket_depth),
        _ => None,
    }
}

/// The list of tools in file form: a tool with nothing but its name is a
/// string.
fn tools_text(l: &[ParamMap]) -> String {
    let one = |m: &ParamMap| match m.get("tool") {
        Some(PValue::Enum(t)) if m.iter().count() == 1 => quote(t),
        _ => m.inline(),
    };
    let l: Vec<String> = l.iter().map(one).collect();
    format!("[{}]", l.join(", "))
}

/// The file value of `k`, or `None` when absent.
pub(crate) fn inlay_value(i: &Inlay, k: &str) -> Option<String> {
    let num = |n: Option<Num>| n.map(Num::to_toml);
    match k {
        "name" => Some(quote(&i.name)),
        "artwork" => Some(quote(&i.artwork)),
        "tool" => (!i.tool.is_empty()).then(|| quote(&i.tool)),
        "spindle_rpm" => num(i.spindle_rpm),
        "feed" => num(i.feed),
        "step_down" => num(i.step_down),
        "stepover" => num(i.stepover),
        "pocket_depth" => num(i.pocket_depth),
        "glue_gap" => Some(i.glue_gap.to_toml()),
        "surface_gap" => Some(i.surface_gap.to_toml()),
        "border" => Some(i.border.to_toml()),
        "clear_tools" => (!i.clear_tools.is_empty()).then(|| tools_text(&i.clear_tools)),
        _ => None,
    }
}

/// The file value of `k` of a half, or `None` when it is what an absent one
/// means.
pub(crate) fn half_value(i: &Inlay, half: Half, k: &str) -> Option<String> {
    let h = i.half(half);
    if half == Half::Pocket && PLACE.contains(&k) {
        return None;
    }
    match k {
        "setup" => h.setup.as_deref().map(quote),
        "after" => h.after.as_deref().map(quote),
        "enabled" => (!h.enabled).then(|| "false".to_owned()),
        "anchor" => Some(quote(h.anchor.as_str())),
        "at" => Some(super::artwork::pair(&h.at)),
        "turn" => Some(h.turn.to_toml()),
        _ => None,
    }
}

pub(crate) fn write_inlay(out: &mut String, i: &Inlay) {
    out.push_str("\n[[inlay]]\n");
    let mut b = Block::new();
    b.put("id", quote(&i.id));
    b.opt("name", inlay_value(i, "name"));
    b.put("kind", quote("v"));
    for k in &INLAY_KEYS[1..] {
        b.opt(k, inlay_value(i, k));
    }
    for half in Half::ALL {
        let of = |k: &'static str| (k, half_value(i, half, k));
        b.put(half.as_str(), inline(&HALF_KEYS.map(of)));
    }
    b.write(out, "");
}

impl Cx<'_> {
    /// An error for a key that nobody knows: without it the two halves would
    /// be cut in another way than the file says.
    fn strict(&self, t: &Table, known: &[&str]) -> R<()> {
        match t.keys().find(|k| !known.contains(&k.as_str())) {
            Some(k) => err(format!("`{}` is not known", self.key(k))),
            None => Ok(()),
        }
    }

    pub(super) fn inlay(&mut self, t: &Table) -> R<Inlay> {
        let fixed = ["id", "kind", "pocket", "plug"];
        let known: Vec<&str> = fixed.into_iter().chain(INLAY_KEYS).collect();
        self.strict(t, &known)?;
        let kind = self.req_str(t, "kind")?;
        self.one_of("kind", &kind, &["v"])?;
        self.req_str(t, "artwork")?;
        let mut i = Inlay::new(&self.req_str(t, "id")?, "", "", "");
        for k in INLAY_KEYS {
            if let Some(v) = t.get(k) {
                self.inlay_key(&mut i, k, Some(v))?;
            }
        }
        for half in Half::ALL {
            let Some(v) = t.get(half.as_str()) else {
                continue;
            };
            let h = self.table_of(half.as_str(), v)?;
            let mut cx = self.at(half.as_str());
            cx.strict(h, &HALF_KEYS)?;
            for k in HALF_KEYS {
                if let Some(v) = h.get(k) {
                    cx.half_key(&mut i, half, k, Some(v))?;
                }
            }
        }
        Ok(i)
    }

    /// Sets one of [`INLAY_KEYS`] from its file value; `None` for what an
    /// absent one means.
    pub(crate) fn inlay_key(&mut self, i: &mut Inlay, k: &str, v: Option<&Value>) -> R<()> {
        if let Some(n) = number(i, k) {
            *n = v.map(|v| self.num(v, k)).transpose()?;
            return Ok(());
        }
        let new = Inlay::new("", "", "", "");
        let or = |cx: &Self, n: Num| v.map_or(Ok(n), |v| cx.num(v, k));
        match (k, v) {
            ("name", None) => i.name.clear(),
            ("name", Some(v)) => i.name = self.str_of(k, v)?,
            ("artwork", Some(v)) => i.artwork = self.str_of(k, v)?,
            ("tool", None) => i.tool.clear(),
            ("tool", Some(v)) => i.tool = self.str_of(k, v)?,
            ("glue_gap", _) => i.glue_gap = or(self, new.glue_gap)?,
            ("surface_gap", _) => i.surface_gap = or(self, new.surface_gap)?,
            ("border", _) => i.border = or(self, new.border)?,
            ("clear_tools", None) => i.clear_tools.clear(),
            ("clear_tools", Some(v)) => i.clear_tools = self.tools(k, v)?,
            _ => return err(format!("`{}` cannot be changed so", self.key(k))),
        }
        Ok(())
    }

    /// A list of tools, each a name or a table as in a toolpath.
    fn tools(&self, k: &str, v: &Value) -> R<Vec<ParamMap>> {
        let entry = |x: &Value| match x {
            Value::String(s) => Value::Table(
                [("tool".to_owned(), Value::String(s.clone()))]
                    .into_iter()
                    .collect(),
            ),
            x => x.clone(),
        };
        let v = match v {
            Value::Array(a) => Value::Array(a.iter().map(entry).collect()),
            v => v.clone(),
        };
        // The reader of toolpaths knows such lists.
        let mut p = Params::new(ToolpathTypeId::Engrave);
        p.set_toml(FLAT_TOOLS, Some(&v))
            .map_err(|e| LoadError(format!("`{}`: {e}", self.key(k))))?;
        match p.get(FLAT_TOOLS) {
            Some(PValue::Tables(l)) => Ok(l.clone()),
            _ => Ok(Vec::new()),
        }
    }

    /// Sets one of [`HALF_KEYS`] from its file value; `None` for what an
    /// absent one means.
    pub(crate) fn half_key(
        &mut self,
        i: &mut Inlay,
        half: Half,
        k: &str,
        v: Option<&Value>,
    ) -> R<()> {
        if half == Half::Pocket && PLACE.contains(&k) {
            return err(format!(
                "`{}`: the pocket lies where its artwork is placed on the Sheet",
                self.key(k)
            ));
        }
        let h = i.half_mut(half);
        let new = HalfSpec::on(None);
        match (k, v) {
            ("setup", v) => h.setup = v.map(|v| self.str_of(k, v)).transpose()?,
            ("after", v) => h.after = v.map(|v| self.str_of(k, v)).transpose()?,
            ("enabled", v) => h.enabled = v.map_or(Ok(true), |v| self.bool_of(k, v))?,
            ("anchor", None) => h.anchor = new.anchor,
            ("anchor", Some(v)) => {
                let s = self.str_of(k, v)?;
                h.anchor = self.pick(k, &s, &SheetAt::ALL, SheetAt::as_str)?;
            }
            ("at", v) => h.at = v.map_or(Ok(new.at), |v| self.num2(v, k))?,
            ("turn", v) => h.turn = v.map_or(Ok(new.turn), |v| self.num(v, k))?,
            _ => return err(format!("`{}` is not a setting of a half", self.key(k))),
        }
        Ok(())
    }
}

/// Each half is on a Setup of the project, after a row of it, and no two
/// halves wait for each other.
pub(crate) fn check_rows(p: &Project) -> R<()> {
    for i in &p.inlays {
        for half in Half::ALL {
            let h = i.half(half);
            let what = || format!("inlay `{}`: its {}", i.id, half.as_str());
            let Some(setup) = &h.setup else {
                if h.after.is_some() {
                    return err(format!("{} is on no Setup, so it is after nothing", what()));
                }
                continue;
            };
            let Some(s) = p.setup(setup) else {
                return err(format!(
                    "{} is on Setup `{setup}`, which is not in the project",
                    what()
                ));
            };
            // Up to a toolpath or the start.
            let mut at = h.after.clone();
            let mut seen = BTreeSet::from([half_id(&i.id, half)]);
            while let Some(a) = at.take() {
                if s.toolpath(&a).is_some() {
                    break;
                }
                let of = half_of(&a).filter(|(x, y)| half_id(x, *y) == a);
                let of = of.and_then(|(x, y)| Some(p.inlay(x)?.half(y)));
                let Some(of) = of.filter(|o| o.setup.as_ref() == Some(setup)) else {
                    return err(format!(
                        "{} comes after `{a}`, which is no toolpath and no half of an inlay on \
                         Setup `{setup}`",
                        what()
                    ));
                };
                if !seen.insert(a) {
                    return err(format!("{} comes after itself", what()));
                }
                at.clone_from(&of.after);
            }
        }
    }
    Ok(())
}
