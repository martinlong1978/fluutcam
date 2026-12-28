// SPDX-License-Identifier: MIT OR Apache-2.0

//! The list of tools of a toolpath (#144) as the inspector shows it, in the
//! place of its one tool: each tool with its state and time and with what it
//! has in place of its presets. The tools that clear the flat areas of a
//! V-carving (#146) are a list beside its V tool.

use super::*;
use crate::vm::playback::clock;
use crate::vm::tool_list::{VALUES, is_of_one_tool, list_meta, tool_of};
use crate::vm::tree::PartRow;
use fluut_model::project::{FLAT_TOOLS, part_of, tool_list_field};

#[derive(Clone, PartialEq, Debug)]
pub struct ToolListVm {
    /// The toolpath has a tool of its own beside the list, which cuts last.
    pub beside: bool,
    /// "3 tools", and the time of all of them once it is known.
    pub summary: String,
    pub help: String,
    pub entries: Vec<ToolEntryVm>,
    /// What is wrong with the list as a whole.
    pub diagnostics: Vec<DiagVm>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ToolEntryVm {
    /// "Tool 2".
    pub label: String,
    pub tool: ToolChoiceVm,
    /// Its state and its time; `None` while the list has an error.
    pub part: Option<PartRow>,
    /// The values in place of its presets. The path of each ends with its
    /// key, `passes.tools.1.feed`.
    pub values: Vec<FieldVm>,
    pub can_move_up: bool,
    pub can_move_down: bool,
}

/// Where a message about a toolpath with a list of tools belongs.
#[derive(Copy, Clone, PartialEq, Debug)]
enum At<'a> {
    /// The list as a whole.
    List,
    /// A value of a tool, or its picker (`tool`). `None`: all the tools.
    Tool(Option<usize>, &'a str),
}

/// Where `d` belongs in the list of `tp`; `None` when it belongs somewhere
/// else, or there is no list.
fn at(tp: &Toolpath, d: &Diagnostic) -> Option<At<'static>> {
    let list = tp.tool_list()?;
    let of_list = tool_list_field(tp.kind())?;
    let field = d.field.as_deref()?;
    let part = d.toolpath.as_deref().and_then(part_of);
    let number = part.and_then(|(_, n)| n.checked_sub(1));
    // What is not about a tool of the list is about the tool beside it.
    if of_list == FLAT_TOOLS && field != of_list && number.is_none_or(|n| n >= list.len()) {
        return None;
    }
    if d.code.starts_with("param.tools.") {
        // `param.tools.value` names the field that is wrong beside a list.
        return match (field == "tool" || field == of_list, number) {
            (true, Some(n)) => Some(At::Tool(Some(n), "tool")),
            (true, None) => Some(At::List),
            (false, _) => None,
        };
    }
    let own = VALUES.iter().find(|(_, path)| *path == field);
    match own {
        Some((key, _)) => Some(At::Tool(number, key)),
        // A preset without the plunge feed: the tool has to change.
        None if field == "tool" || is_of_one_tool(field) => Some(At::Tool(number, "tool")),
        None => None,
    }
}

/// The messages that the list does not show.
pub(super) fn others(tp: &Toolpath, diags: &[Diagnostic]) -> Vec<Diagnostic> {
    (diags.iter().filter(|d| at(tp, d).is_none()).cloned()).collect()
}

impl ToolListVm {
    pub(super) fn new(
        cx: &Cx,
        s: &Snapshot,
        parts: Vec<PartRow>,
        diags: &[Diagnostic],
    ) -> Option<ToolListVm> {
        let list = cx.tp.tool_list()?;
        let (field, m) = list_meta(cx.tp.kind())?;
        let beside = field == FLAT_TOOLS;
        let of = |want: &dyn Fn(At) -> bool| {
            let here = diags.iter().filter(|d| at(cx.tp, d).is_some_and(want));
            here.map(DiagVm::of).collect::<Vec<_>>()
        };
        let mut parts = parts.into_iter();
        let mut entries = Vec::new();
        for (i, e) in list.iter().enumerate() {
            let here = |key: &'static str| {
                of(&move |a| matches!(a, At::Tool(n, k) if k == key && n.is_none_or(|n| n == i)))
            };
            let tool = tool_of(e);
            let own = Cx {
                tool: s.tools.get(tool),
                ..*cx
            };
            let values = (m.item_fields().iter())
                .filter(|f| f.key != "tool")
                .map(|f| FieldVm {
                    diagnostics: here(f.key),
                    label: field_label_of(cx.tp.kind().as_str(), &format!("{field}.{}", f.key), f),
                    ..own.field_of(
                        format!("{field}.{i}.{}", f.key),
                        f,
                        e.get(f.key),
                        &format!("help-passes-tools-{}", f.key),
                    )
                });
            entries.push(ToolEntryVm {
                label: tr_args("tools-entry", &[("number", &(i + 1).to_string())]),
                values: values.collect(),
                tool: ToolChoiceVm {
                    diagnostics: here("tool"),
                    ..tool_choice(cx, &s.tools, tool, &[])
                },
                part: parts.next(),
                can_move_up: i > 0,
                can_move_down: i + 1 < list.len(),
            });
        }
        let summary = if beside {
            // The time of the toolpath is not that of the list.
            tr_args("tools-flat", &[("count", &list.len().to_string())])
        } else {
            let count = tools_text(list.len());
            let time = s.times.get(&cx.tp.id).map(|t| clock(*t));
            time.map_or(count.clone(), |t| format!("{count}, {t}"))
        };
        let help = format!("help-{}", field.replace('.', "-"));
        Some(ToolListVm {
            beside,
            summary,
            help: help_text(&help, None).unwrap_or_default(),
            entries,
            diagnostics: of(&|a| a == At::List),
        })
    }

    /// How many errors the list shows.
    pub(super) fn errors(&self) -> usize {
        let of = |e: &ToolEntryVm| {
            let values = e.values.iter().flat_map(|f| &f.diagnostics);
            values
                .chain(&e.tool.diagnostics)
                .filter(|d| d.error)
                .count()
        };
        self.diagnostics.iter().filter(|d| d.error).count()
            + self.entries.iter().map(of).sum::<usize>()
    }
}

/// "2 tools".
pub(super) fn tools_text(count: usize) -> String {
    tr_args("tools-count", &[("count", &count.to_string())])
}
