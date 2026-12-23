// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a program of several toolpaths and Setups needs before it can be
//! posted. Each finding stops the post; the window and a calculation show it
//! before that as a warning, since the toolpaths themselves are good.
//!
//! **Tool numbers (#167).** The post changes the tool where the number
//! changes, so two different tools with one number would share one.

use super::{JobReport, Session};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::project::{Setup, Toolpath};
use fluut_model::tools::Tool;
use std::collections::BTreeMap;

const NUMBER: &str = "cam.tool.number_shared";

/// The codes of these checks. They read the whole project as it is now, so
/// one kept with a result may be out of date: ask
/// [`Session::program_warnings`].
pub const PROGRAM_CHECKS: [&str; 1] = [NUMBER];

/// A finding about a program.
pub(super) struct ProgramNote {
    code: &'static str,
    /// The toolpaths it shows on; the last one is where it goes wrong.
    toolpaths: Vec<String>,
    message: String,
}

impl ProgramNote {
    /// As the error that stops the post.
    pub fn error(&self) -> Diagnostic {
        let d = Diagnostic::error(self.code, format!("cannot post: {}", self.message));
        match self.toolpaths.last() {
            Some(t) => d.on(t),
            None => d,
        }
    }

    fn warnings(&self) -> impl Iterator<Item = Diagnostic> + '_ {
        let d = |t: &String| Diagnostic::warning(self.code, self.message.clone()).on(t);
        self.toolpaths.iter().map(d)
    }
}

/// A toolpath that moves a tool, when it is in the program.
fn moves(t: &&Toolpath) -> bool {
    t.is_enabled() && t.kind() != ToolpathTypeId::ManualNc
}

/// Whether two definitions are one tool: the same but for the cutting data.
/// So a tool of a library copied under another id is the same tool.
fn same_tool(a: &Tool, b: &Tool) -> bool {
    let bare = |t: &Tool| Tool {
        presets: Vec::new(),
        ..t.clone()
    };
    std::ptr::eq(a, b) || bare(a) == bare(b)
}

fn tool_name(t: &Tool) -> &str {
    if t.name.is_empty() { &t.id } else { &t.name }
}

impl Session {
    /// What stops a program of the Setups that `chosen` accepts.
    pub(super) fn program_notes(&self, chosen: &dyn Fn(&str) -> bool) -> Vec<ProgramNote> {
        let setups: Vec<&Setup> = self
            .project
            .setups
            .iter()
            .map(|s| &**s)
            .filter(|s| chosen(&s.id))
            .collect();
        self.shared_numbers(&setups)
    }

    /// The findings that would stop a program of every Setup, as warnings on
    /// their toolpaths. Quick: it needs no results.
    pub fn program_warnings(&self) -> Vec<Diagnostic> {
        let notes = self.program_notes(&|_| true);
        notes.iter().flat_map(ProgramNote::warnings).collect()
    }

    pub(super) fn add_program_warnings(&self, reports: &mut [JobReport]) {
        for d in self.program_warnings() {
            let rep = reports
                .iter_mut()
                .find(|r| Some(&r.toolpath) == d.toolpath.as_ref());
            if let Some(rep) = rep {
                rep.diagnostics.push(d);
            }
        }
    }

    /// For each number that different tools have, the first toolpath of each
    /// of those tools.
    fn shared_numbers(&self, setups: &[&Setup]) -> Vec<ProgramNote> {
        let mut by_number: BTreeMap<u32, Vec<(&Tool, &Toolpath)>> = BTreeMap::new();
        for t in setups.iter().flat_map(|s| s.toolpaths.iter()).filter(moves) {
            let Some(tool) = self.tools.get(t.tool_ref()) else {
                continue;
            };
            let tools = by_number.entry(tool.number).or_default();
            if !tools.iter().any(|(x, _)| same_tool(x, tool)) {
                tools.push((tool, t));
            }
        }
        by_number
            .into_iter()
            .filter(|(_, tools)| tools.len() > 1)
            .map(|(number, tools)| {
                let list: Vec<String> = tools
                    .iter()
                    .map(|(tool, t)| format!("\"{}\" (toolpath \"{}\")", tool_name(tool), t.name))
                    .collect();
                ProgramNote {
                    code: NUMBER,
                    toolpaths: tools.iter().map(|(_, t)| t.id.clone()).collect(),
                    message: format!(
                        "different tools have the number {number}: {}. The program would go from \
                         the one to the other without a tool change; give each tool a number of \
                         its own in its tool library",
                        list.join(" and ")
                    ),
                }
            })
            .collect()
    }
}
