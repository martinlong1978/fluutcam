// SPDX-License-Identifier: MIT OR Apache-2.0

//! Plans: one toolpath of the project with several tools (D19 §4.2).
//!
//! Before anything looks at the toolpaths, [`Divided::new`] puts normal
//! toolpaths with one tool each in the place of such a toolpath. Their ids
//! are `t5~1`, `t5~2`. The graph, the results, the stock left over, the
//! simulation, the times and the program see these parts only, and need to
//! know nothing about plans. So a plan gives the same program as its parts
//! made by hand.
//!
//! The parts are never in the project: they are not saved, and an edit names
//! the toolpath in the project. [`plan_id`] gives it for the id of a part.
//!
//! [`parts`] is the only place that knows how a type is divided. The halves
//! of an inlay are divided in [`crate::inlay`], and take their turn among the
//! toolpaths of their Sheets.

use fluut_cam::StrategyInput;
use fluut_cam::strategy::{FlatOf, InlayCut, Reach, flat_depth, pocket_left};
use fluut_model::hash::toolpath_r_text;
use fluut_model::params::{Group, HeightSpec, Num, PValue, ParamMap, Params, ToolpathTypeId};
use fluut_model::project::{
    FLAT_TOOLS, PART, Project, Row, TOOL_LIST, Toolpath, rows, tool_list_field,
};
use fluut_model::resolve::{Lines, resolve};
use fluut_model::tools::{Tool, ToolStore};
use fluut_model::validate::ValidateCx;
use fluut_model::{Diagnostic, validate};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a part of a plan is, beside the toolpath made for it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Part {
    /// The toolpath of the project, or the inlay.
    pub plan: String,
    /// Its place in the plan, from 1.
    pub number: usize,
    /// How many parts the plan has.
    pub of: usize,
    /// How near each tool of the plan comes to the walls. Only the last part
    /// of a pocket has it: its calculation says what no tool reaches.
    pub reach: Vec<Reach>,
    /// Of a tool that clears the flat areas of a V-carving: the part of the
    /// V tool, whose floor it is.
    pub flat_of: Option<Toolpath>,
    /// What it cuts of an inlay.
    pub inlay: Option<InlayCut>,
    /// What is not as usual about the plan here.
    pub notes: Vec<Diagnostic>,
    /// Why it cannot be calculated: it stands for a half of an inlay that
    /// could not be divided.
    pub errors: Vec<Diagnostic>,
}

impl Part {
    fn is_last(&self) -> bool {
        self.number == self.of
    }

    /// What the result of the part has from the rest of the plan, for its
    /// hash: all that [`Part::told`] looks at, and the V-carving whose floor
    /// it clears.
    pub(crate) fn text(&self, tools: &ToolStore, material: Option<&str>) -> String {
        let mut s = format!("last = {} {:?}", self.is_last(), self.reach);
        if let Some(v) = &self.flat_of {
            let v = toolpath_r_text(v, tools.get(v.tool_ref()), material);
            s.push_str(&format!("\nflat areas of:\n{v}"));
        }
        if let Some(i) = &self.inlay {
            s.push_str(&format!("\ninlay = {i:?}"));
        }
        for e in &self.errors {
            s.push_str(&format!("\nerror {}: {}", e.code, e.message));
        }
        s
    }

    /// The V-carving for the calculation of the part.
    pub(crate) fn flat_of<'a>(&'a self, tools: &'a ToolStore) -> Option<FlatOf<'a>> {
        let toolpath = self.flat_of.as_ref()?;
        let tool = tools.get(toolpath.tool_ref())?;
        Some(FlatOf { toolpath, tool })
    }

    /// The messages of the part's calculation as those of the plan: what one
    /// tool does not do is no news when another one does it.
    pub(crate) fn told(&self, input: &StrategyInput, diags: &mut Vec<Diagnostic>) {
        if self.flat_of.is_some() {
            // The V tool clears what is too narrow for this one.
            diags.retain(|d| d.code != "cam.pocket_2d.region.unreachable");
            for d in diags {
                if d.code == "cam.pocket_2d.start_not_cleared" {
                    d.code = "cam.engrave.start_not_cleared".into();
                }
            }
            return;
        }
        diags.retain(|d| match d.code.as_str() {
            // `cam.pocket_2d.left` says it for all the tools together.
            "cam.pocket_2d.region.unreachable" => false,
            // What the last tool leaves standing is what all of them leave, and
            // the edges of the floors are the same for each tool.
            "cam.pocket_2d.wall_left" | "cam.geometry.rib_left" | "cam.geometry.edges_closed" => {
                self.is_last()
            }
            _ => true,
        });
        if !self.reach.is_empty() {
            diags.extend(pocket_left(input, &self.reach));
        }
    }
}

/// A project with each plan divided into its parts.
#[derive(Clone, Debug)]
pub struct Divided<'a> {
    project: Cow<'a, Project>,
    parts: BTreeMap<String, Part>,
}

impl<'a> Divided<'a> {
    pub fn new(p: &'a Project, tools: &ToolStore) -> Divided<'a> {
        let mut out = Divided {
            project: Cow::Borrowed(p),
            parts: BTreeMap::new(),
        };
        for (i, s) in p.setups.iter().enumerate() {
            let rows = rows(p, &s.id);
            let whole = |r: &Row| matches!(r, Row::Toolpath(t) if t.tool_list().is_none());
            if rows.iter().all(whole) {
                continue;
            }
            let mut toolpaths = Vec::new();
            for r in rows {
                let made = match r {
                    Row::Toolpath(t) => {
                        let made = parts(t, tools);
                        if made.is_empty() {
                            toolpaths.push(t.clone());
                        }
                        made
                    }
                    Row::Half(i, half) => crate::inlay::parts(p, tools, i, half),
                };
                for (tp, part) in made {
                    out.parts.insert(tp.id.clone(), part);
                    toolpaths.push(tp);
                }
            }
            let s = &mut out.project.to_mut().setups[i];
            Arc::make_mut(s).toolpaths = toolpaths;
        }
        for i in &p.inlays {
            let plug = i.plug.setup.as_ref().and_then(|s| p.setup_index(s));
            let (Some(k), Some((art, placed))) = (plug, crate::inlay::plug_on_sheet(p, i)) else {
                continue;
            };
            let q = out.project.to_mut();
            q.artwork.push(art);
            Arc::make_mut(&mut q.setups[k]).artwork.push(placed);
        }
        out
    }

    /// The project with the parts as its toolpaths.
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// What `id` is a part of; `None` for a toolpath of the project.
    pub fn part(&self, id: &str) -> Option<&Part> {
        self.parts.get(id)
    }

    /// The toolpath whose picks the calculation of `t` gets: `t`, or the
    /// V-carving whose flat areas it clears.
    pub fn picks_of<'b>(&'b self, t: &'b Toolpath) -> &'b Toolpath {
        let v = self.part(&t.id).and_then(|p| p.flat_of.as_ref());
        v.unwrap_or(t)
    }

    /// The toolpaths that `id` of the project is calculated as, in their
    /// order: itself when it is no plan. For the id of a part, that part. An
    /// inlay is all toolpaths of its two halves, and `i1~plug` those of one.
    pub fn parts_of(&self, id: &str) -> Vec<&Toolpath> {
        let all = self.project.setups.iter().flat_map(|s| &s.toolpaths);
        all.filter(|t| self.is_of(&t.id, id)).collect()
    }

    /// Whether the toolpath `t` of the divided project is `id`, or a part of
    /// it.
    pub fn is_of(&self, t: &str, id: &str) -> bool {
        let part = || {
            let rest = t.strip_prefix(id).and_then(|r| r.strip_prefix(PART));
            rest.is_some() && self.parts.contains_key(t)
        };
        t == id || part()
    }

    /// The notes on the parts, as warnings of a calculation.
    pub(crate) fn notes(&self) -> impl Iterator<Item = &Diagnostic> {
        self.parts.values().flat_map(|p| &p.notes)
    }
}

/// The parts of `t`, or nothing when it is to stay whole: it has no list of
/// tools, or one with an error, which the validation then gives.
fn parts(t: &Toolpath, tools: &ToolStore) -> Vec<(Toolpath, Part)> {
    let Some(list) = t.tool_list() else {
        return Vec::new();
    };
    if !validate::tool_list(t).is_empty() {
        return Vec::new();
    }
    let sizes: Vec<Option<f64>> = (list.iter())
        .map(|e| tools.get(tool_of(e)).map(|x| x.diameter))
        .collect();
    let made: Vec<Toolpath> = match t.kind() {
        ToolpathTypeId::Pocket2d => pocket(t, list, tools),
        ToolpathTypeId::Engrave => carving(t, list, tools),
        // No other type has a list.
        _ => return Vec::new(),
    };
    let of = made.len();
    // The last part of a V-carving is the V tool.
    let v = (t.kind() == ToolpathTypeId::Engrave).then(|| made.last().cloned());
    let v = v.flatten();
    let reach: Vec<Reach> = (made.iter().zip(list).zip(&sizes))
        .filter_map(|((tp, _), d)| {
            Some(Reach {
                radius: 0.5 * (*d)?,
                leave: leave(tp),
            })
        })
        .collect();
    let part = |(i, tp): (usize, Toolpath)| {
        let field = tool_list_field(t.kind()).unwrap_or(TOOL_LIST);
        let mut notes: Vec<Diagnostic> =
            (order_note(&sizes, i, field, &tp.id).into_iter()).collect();
        if of == 1 && v.is_some() {
            // Only the whole toolpath still has the list that is not used.
            let all = validate::validate(t, &ValidateCx::of(tools, t.tool_ref()));
            let unused = |d: &Diagnostic| d.code == "param.engrave.lines.unused";
            notes.extend(all.into_iter().filter(unused).map(|d| d.on(&tp.id)));
        }
        let p = Part {
            plan: t.id.clone(),
            number: i + 1,
            of,
            reach: if i + 1 == of && v.is_none() {
                reach.clone()
            } else {
                Vec::new()
            },
            flat_of: v.clone().filter(|_| i + 1 < of),
            notes,
            ..Part::default()
        };
        (tp, p)
    };
    made.into_iter().enumerate().map(part).collect()
}

/// The warning that tool `i` of a list, from 0, whose diameters are `sizes`,
/// is larger than the one before it.
pub(crate) fn order_note(
    sizes: &[Option<f64>],
    i: usize,
    field: &str,
    toolpath: &str,
) -> Option<Diagnostic> {
    let d = (*sizes.get(i)?)?;
    let b = (*sizes.get(i.checked_sub(1)?)?)?;
    (d > b).then(|| {
        let d = Diagnostic::warning(
            "param.tools.order",
            format!(
                "tool {} of the list is larger than the one before it ({d} mm after {b} mm): it \
                 finds little left to cut. Put the larger tools first",
                i + 1
            ),
        );
        d.at(field).on(toolpath)
    })
}

/// Whether a message with this code, which one part gives, is about the plan
/// and not about the tool of that part.
pub fn is_of_plan(code: &str) -> bool {
    matches!(
        code,
        "cam.pocket_2d.left"
            | "cam.pocket_2d.left_unknown"
            | "cam.pocket_2d.wall_left"
            | "cam.geometry.rib_left"
            | "cam.geometry.edges_closed"
    )
}

/// What the pocket `t` leaves on its walls, mm.
fn leave(t: &Toolpath) -> f64 {
    let num = |path: &str| t.params.get(path).and_then(PValue::num).unwrap_or(0.0);
    let stock = num("passes.stock_to_leave");
    if no_wall_pass(t) {
        stock + num("passes.wall_allowance")
    } else {
        stock
    }
}

fn no_wall_pass(t: &Toolpath) -> bool {
    t.params.get("passes.wall_pass") == Some(&PValue::Enum("none".into()))
}

pub(crate) fn tool_of(entry: &ParamMap) -> &str {
    match entry.get("tool") {
        Some(PValue::Enum(s)) => s,
        _ => "",
    }
}

/// The toolpath `t` with the tool of `entry` alone, and what the entry has in
/// place of the tool's preset, as part `number`.
pub(crate) fn with_tool(
    t: &Toolpath,
    entry: &ParamMap,
    number: usize,
    tools: &ToolStore,
) -> Toolpath {
    let r = tool_of(entry);
    let name = tools.get(r).map_or(r, tool_name);
    let mut tp = Toolpath {
        id: format!("{}{PART}{number}", t.id),
        name: format!("{}, {name}", t.name),
        tool: r.to_owned(),
        ..t.clone()
    };
    set(&mut tp, TOOL_LIST, None);
    for (key, path) in [
        ("spindle_rpm", "tool_params.spindle_rpm"),
        ("feed", "tool_params.feed.cut"),
        ("step_down", "passes.step_down"),
        ("stepover", "passes.stepover"),
    ] {
        if let Some(v) = entry.get(key) {
            set(&mut tp, path, Some(v.clone()));
        }
    }
    tp
}

pub(crate) fn tool_name(t: &Tool) -> &str {
    if t.name.is_empty() { &t.id } else { &t.name }
}

/// Sets a field that the type has, to a value of its kind.
pub(crate) fn set(t: &mut Toolpath, path: &str, v: Option<PValue>) {
    let r = t.params.set(path, v);
    debug_assert!(r.is_ok(), "{path}: {r:?}");
}

/// A pocket: the first tool takes all of it, and each next one what is left.
/// All but the last leave the wall allowance on the wall, and the last has
/// the settings of the wall (D19 §4.3).
fn pocket(t: &Toolpath, list: &[ParamMap], tools: &ToolStore) -> Vec<Toolpath> {
    let num = |path: &str| t.params.get(path).and_then(PValue::num);
    let stock = num("passes.stock_to_leave").unwrap_or(0.0);
    let floor = num("passes.stock_to_leave_axial").unwrap_or(stock);
    let allowance = num("passes.wall_allowance").unwrap_or(0.0);
    let never = no_wall_pass(t);
    let one = |(i, e): (usize, &ParamMap)| {
        let mut tp = with_tool(t, e, i + 1, tools);
        if i > 0 {
            let v = PValue::Enum("previous".into());
            set(&mut tp, "geometry.rest_from", Some(v));
        }
        if i + 1 < list.len() {
            set(&mut tp, "passes.wall_allowance", None);
            // Without an allowance the way round of these tools is a pass
            // along the wall too.
            if allowance != 0.0 || !never {
                set(&mut tp, "passes.wall_pass", None);
            }
            if allowance != 0.0 {
                let v = |x| Some(PValue::Num(Num::float(x)));
                set(&mut tp, "passes.stock_to_leave", v(stock + allowance));
                // Left empty it would follow the wall: the floor has no
                // allowance.
                set(&mut tp, "passes.stock_to_leave_axial", v(floor));
            }
        }
        tp
    };
    list.iter().enumerate().map(one).collect()
}

/// The V-carving `t`: a pocket for each tool that clears its flat areas, and
/// then the V tool, which takes the walls and what the others left. Nothing
/// when the V tool or its depth is not right: the validation says so.
fn carving(t: &Toolpath, list: &[ParamMap], tools: &ToolStore) -> Vec<Toolpath> {
    let Some(tool) = tools.get(t.tool_ref()) else {
        return Vec::new();
    };
    let Some((deep, foot)) = flat_depth(t, tool) else {
        return Vec::new();
    };
    let lines = resolve(&t.params, tool, None).engrave().map(|e| e.lines);
    // Lines have no flat areas.
    let list = if lines == Some(Lines::All) { &[] } else { list };
    let previous = || Some(PValue::Enum("previous".into()));
    let base = clearing(t, deep, foot);
    let mut made: Vec<Toolpath> = (list.iter().enumerate())
        .map(|(i, e)| {
            let mut tp = with_tool(&base, e, i + 1, tools);
            if i > 0 {
                set(&mut tp, "geometry.rest_from", previous());
            }
            tp
        })
        .collect();
    let n = made.len() + 1;
    let mut v = Toolpath {
        id: format!("{}{PART}{n}", t.id),
        name: format!("{}, {}", t.name, tool_name(tool)),
        ..t.clone()
    };
    set(&mut v, FLAT_TOOLS, None);
    if n > 1 {
        set(&mut v, "geometry.rest_from", previous());
    }
    made.push(v);
    made
}

/// The flat areas of the V-carving `t` as a pocket, `deep` below the surface
/// and `foot` inside the edge, without a tool. It has all settings of `t`
/// that are not about the V tool itself.
pub(crate) fn clearing(t: &Toolpath, deep: f64, foot: f64) -> Toolpath {
    let kind = ToolpathTypeId::Pocket2d;
    let mut tp = Toolpath {
        params: Params::new(kind),
        ..t.clone()
    };
    for group in Group::ALL {
        for m in kind.group_fields(group) {
            let path = format!("{}.{}", group.key(), m.key);
            let of_v = matches!(
                path.as_str(),
                "tool_params.spindle_rpm"
                    | "tool_params.feed"
                    | "geometry.rest_from"
                    | "passes.stepover"
                    | "passes.step_down"
                    | "linking.ramp"
            );
            if !of_v && let Some(v) = t.params.get(&path) {
                set(&mut tp, &path, Some(v.clone()));
            }
        }
    }
    // Below the surface of the carving, also where that is tied to a face.
    let mut bottom = match t.params.get("heights.top") {
        Some(PValue::Height(h)) => h.clone(),
        _ => HeightSpec::new("stock_top", 0.0),
    };
    let offset = bottom.offset() - deep;
    bottom.offset = (offset != 0.0).then_some(Num::float(offset));
    let num = |x| Some(PValue::Num(Num::float(x)));
    set(&mut tp, "heights.bottom", Some(PValue::Height(bottom)));
    set(&mut tp, "passes.stock_to_leave", num(foot));
    set(&mut tp, "passes.stock_to_leave_axial", num(0.0));
    tp
}
