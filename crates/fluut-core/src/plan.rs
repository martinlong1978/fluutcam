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
//! [`parts`] is the only place that knows how a type is divided.

use fluut_cam::StrategyInput;
use fluut_cam::strategy::{Reach, pocket_left};
use fluut_model::params::{Num, PValue, ParamMap, ToolpathTypeId};
use fluut_model::project::{PART, Project, TOOL_LIST, Toolpath, plan_id};
use fluut_model::tools::{Tool, ToolStore};
use fluut_model::{Diagnostic, validate};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a part of a plan is, beside the toolpath made for it.
#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    /// The toolpath of the project.
    pub plan: String,
    /// Its place in the plan, from 1.
    pub number: usize,
    /// How many parts the plan has.
    pub of: usize,
    /// How near each tool of the plan comes to the walls. Only the last part
    /// of a pocket has it: its calculation says what no tool reaches.
    pub reach: Vec<Reach>,
    /// What is not as usual about the plan here.
    pub notes: Vec<Diagnostic>,
}

impl Part {
    fn is_last(&self) -> bool {
        self.number == self.of
    }

    /// What the result of the part has from the rest of the plan, for its
    /// hash: all that [`Part::told`] looks at.
    pub(crate) fn text(&self) -> String {
        format!("last = {} {:?}", self.is_last(), self.reach)
    }

    /// The messages of the part's calculation as those of the plan: what one
    /// tool does not do is no news when another one does it.
    pub(crate) fn told(&self, input: &StrategyInput, diags: &mut Vec<Diagnostic>) {
        diags.retain(|d| match d.code.as_str() {
            // `cam.pocket_2d.left` says it for all the tools together.
            "cam.pocket_2d.region.unreachable" => false,
            "cam.pocket_2d.wall_left" => self.is_last(),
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
            if s.toolpaths.iter().all(|t| t.tool_list().is_none()) {
                continue;
            }
            let mut toolpaths = Vec::new();
            for t in &s.toolpaths {
                let made = parts(t, tools);
                if made.is_empty() {
                    toolpaths.push(t.clone());
                }
                for (tp, part) in made {
                    out.parts.insert(tp.id.clone(), part);
                    toolpaths.push(tp);
                }
            }
            let s = &mut out.project.to_mut().setups[i];
            Arc::make_mut(s).toolpaths = toolpaths;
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

    /// The toolpaths that `id` of the project is calculated as, in their
    /// order: itself when it is no plan. For the id of a part, that part.
    pub fn parts_of(&self, id: &str) -> Vec<&Toolpath> {
        let all = self.project.setups.iter().flat_map(|s| &s.toolpaths);
        all.filter(|t| t.id == id || (self.parts.contains_key(&t.id) && plan_id(&t.id) == id))
            .collect()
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
        // No other type has a list.
        _ => return Vec::new(),
    };
    let of = made.len();
    let reach: Vec<Reach> = (made.iter().zip(list).zip(&sizes))
        .filter_map(|((tp, _), d)| {
            Some(Reach {
                radius: 0.5 * (*d)?,
                leave: leave(tp),
            })
        })
        .collect();
    let part = |(i, tp): (usize, Toolpath)| {
        let mut notes = Vec::new();
        if let (Some(Some(d)), Some(before)) = (sizes.get(i), i.checked_sub(1))
            && let Some(Some(b)) = sizes.get(before)
            && d > b
        {
            let d = Diagnostic::warning(
                "param.tools.order",
                format!(
                    "tool {} of the list is larger than the one before it ({d} mm after {b} mm): \
                     it finds little left to cut. Put the larger tools first",
                    i + 1
                ),
            );
            notes.push(d.at(TOOL_LIST).on(&tp.id));
        }
        let p = Part {
            plan: t.id.clone(),
            number: i + 1,
            of,
            reach: if i + 1 == of {
                reach.clone()
            } else {
                Vec::new()
            },
            notes,
        };
        (tp, p)
    };
    made.into_iter().enumerate().map(part).collect()
}

/// Whether a message with this code, which one part gives, is about the plan
/// and not about the tool of that part.
pub fn is_of_plan(code: &str) -> bool {
    matches!(
        code,
        "cam.pocket_2d.left" | "cam.pocket_2d.left_unknown" | "cam.pocket_2d.wall_left"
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

fn tool_of(entry: &ParamMap) -> &str {
    match entry.get("tool") {
        Some(PValue::Enum(s)) => s,
        _ => "",
    }
}

/// The toolpath `t` with the tool of `entry` alone, and what the entry has in
/// place of the tool's preset, as part `number`.
fn with_tool(t: &Toolpath, entry: &ParamMap, number: usize, tools: &ToolStore) -> Toolpath {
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

fn tool_name(t: &Tool) -> &str {
    if t.name.is_empty() { &t.id } else { &t.name }
}

/// Sets a field that the type has, to a value of its kind.
fn set(t: &mut Toolpath, path: &str, v: Option<PValue>) {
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
