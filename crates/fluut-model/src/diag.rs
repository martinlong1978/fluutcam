// SPDX-License-Identifier: MIT OR Apache-2.0

//! Diagnostics with stable codes (D15 §1.7).

use crate::params::{PValue, ToolpathTypeId};
use crate::project::{Half, Inlay, PART, Project, half_id, half_of, part_of, plan_id};
use std::fmt;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Severity {
    /// The toolpath cannot be calculated.
    Error,
    /// Calculation runs; the message is shown.
    Warning,
}

/// What a diagnostic points at, for the window to offer. In a box of its own,
/// as few have any and an error is to stay small.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Marks {
    /// Where it is, in the work frame of the Setup, mm. The message names
    /// only the first few.
    pub places: Vec<[f64; 3]>,
    /// The ids of faces that can be picked to do something about it: one
    /// command picks them all (#238).
    pub faces: Vec<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Diagnostic {
    /// `param.…` for parameter rules, `cam.…` for calculation findings.
    pub code: String,
    pub severity: Severity,
    pub message: String,
    /// Toolpath id, when the diagnostic belongs to one.
    pub toolpath: Option<String>,
    /// Field path (`passes.step_down`), when it belongs to one.
    pub field: Option<String>,
    pub marks: Box<Marks>,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            code: code.to_owned(),
            severity: Severity::Error,
            message: message.into(),
            toolpath: None,
            field: None,
            marks: Box::default(),
        }
    }

    pub fn warning(code: &str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            severity: Severity::Warning,
            ..Diagnostic::error(code, message)
        }
    }

    pub fn at(mut self, field: &str) -> Diagnostic {
        self.field = Some(field.to_owned());
        self
    }

    pub fn on(mut self, toolpath: &str) -> Diagnostic {
        self.toolpath = Some(toolpath.to_owned());
        self
    }

    pub fn with_places(mut self, places: Vec<[f64; 3]>) -> Diagnostic {
        self.marks.places = places;
        self
    }

    pub fn with_faces(mut self, faces: Vec<String>) -> Diagnostic {
        self.marks.faces = faces;
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Fluent message id: the code with `.` replaced by `-` (D15 §1.7).
    pub fn fluent_id(&self) -> String {
        self.code.replace('.', "-")
    }

    /// The diagnostic as the command line prints it, naming the Setup and
    /// the toolpath of `project` in place of the toolpath's id (#115):
    /// `error [Setup "Top", toolpath "Drill 5 mm"] code: message`. One
    /// without a name is given by its id.
    pub fn named(&self, project: &Project) -> String {
        self.line(self.place(project).as_deref())
    }

    /// Where the diagnostic happened: `Setup "Top", toolpath "Drill 5 mm"`,
    /// or the toolpath's id when the project does not have it. `None` for a
    /// diagnostic on no toolpath. The command line and the window's status
    /// bar share it (#115, #117).
    pub fn place(&self, project: &Project) -> Option<String> {
        let id = self.toolpath.as_deref()?;
        let name = |n: &str, id: &str| if n.trim().is_empty() { id } else { n }.to_owned();
        // A project divided into the parts has the id itself, and in its
        // name that of the tool.
        if let Some(i) = half_of(id).and_then(|(i, h)| Some((project.inlay(i)?, h))) {
            return Some(inlay_place(project, id, i));
        }
        let found = project.toolpath(id).map(|x| (x, true));
        let found = found.or_else(|| Some((project.toolpath(plan_id(id))?, false)));
        Some(match found {
            Some(((s, t), whole)) => {
                // The tool of a part of a list (D19 §4.2), by its id: the
                // project does not have its name.
                let n = part_of(id)
                    .filter(|_| !whole)
                    .and_then(|(_, n)| n.checked_sub(1));
                let entry = n.and_then(|n| t.tool_list()?.get(n)?.get("tool"));
                let tool = match entry {
                    Some(PValue::Enum(r)) => r.as_str(),
                    // After the tools for its flat areas comes the V tool.
                    _ if n.is_some() && t.kind() == ToolpathTypeId::Engrave => t.tool_ref(),
                    _ => "",
                };
                let tool = tool.rsplit_once('#').map_or(tool, |x| x.1);
                let tool = match tool {
                    "" => String::new(),
                    t => format!(", tool \"{t}\""),
                };
                format!(
                    "Setup \"{}\", toolpath \"{}\"{tool}",
                    name(&s.name, &s.id),
                    name(&t.name, &t.id)
                )
            }
            None => id.to_owned(),
        })
    }

    fn line(&self, place: Option<&str>) -> String {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let place = place.map_or_else(String::new, |p| format!(" [{p}]"));
        format!("{sev}{place} {}: {}", self.code, self.message)
    }
}

/// The place of the half or part `id` of an inlay: `Setup "Lid", inlay
/// "Star", pocket, tool "v60"`.
fn inlay_place(project: &Project, id: &str, (i, half): (&Inlay, Half)) -> String {
    let name = |n: &str, id: &str| if n.trim().is_empty() { id } else { n }.to_owned();
    let mut out = String::new();
    if let Some(s) = i.half(half).setup.as_deref() {
        let s = project
            .setup(s)
            .map_or(s.to_owned(), |s| name(&s.name, &s.id));
        out = format!("Setup \"{s}\", ");
    }
    out.push_str(&format!(
        "inlay \"{}\", {}",
        name(&i.name, &i.id),
        half.as_str()
    ));
    let part = id.strip_prefix(&half_id(&i.id, half));
    let part = part.and_then(|r| r.strip_prefix(PART)?.parse::<usize>().ok());
    if let Some(n) = part {
        let mill = n.checked_sub(1).and_then(|n| i.clear_tools.get(n));
        let tool = match mill.map(|e| e.get("tool")) {
            Some(Some(PValue::Enum(r))) => r.as_str(),
            // After the tools for the floors comes the V tool.
            _ => &i.tool,
        };
        let tool = tool.rsplit_once('#').map_or(tool, |x| x.1);
        if !tool.is_empty() {
            out.push_str(&format!(", tool \"{tool}\""));
        }
    }
    out
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.line(self.toolpath.as_deref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::ToolpathTypeId;
    use crate::project::{Setup, Toolpath};

    /// The command line names the Setup and the toolpath (#115); an id the
    /// project does not have, or an empty name, stays an id.
    #[test]
    fn a_named_diagnostic_gives_the_setup_and_the_toolpath() {
        let d = Diagnostic::error("param.x", "no").on("t9");
        let p = Project::new("P", "fluut/generic-3axis-router@1");
        assert_eq!(d.to_string(), "error [t9] param.x: no");
        assert_eq!(d.named(&p), "error [t9] param.x: no");
        let mut p = p;
        let mut s = Setup::new("s1", "Top");
        for (id, name) in [("t9", "Drill 5 mm"), ("t10", "")] {
            let t = Toolpath::new(id, name, ToolpathTypeId::Drill, "shop/bits#d5");
            s.toolpaths.push(t);
        }
        p.setups.push(s.into());
        assert_eq!(
            d.named(&p),
            "error [Setup \"Top\", toolpath \"Drill 5 mm\"] param.x: no"
        );
        let e = Diagnostic::error("param.x", "no").on("t10");
        assert_eq!(
            e.named(&p),
            "error [Setup \"Top\", toolpath \"t10\"] param.x: no"
        );
        let w = Diagnostic::warning("param.x", "no");
        assert_eq!(w.named(&p), "warning param.x: no");
    }

    /// A message on a part of a toolpath with a list of tools is one of that
    /// toolpath, with the tool of the part (D19 §4.2).
    #[test]
    fn a_part_is_named_by_its_toolpath_and_its_tool() {
        let mut p = Project::new("P", "fluut/generic-3axis-router@1");
        let mut s = Setup::new("s1", "Top");
        let mut t = Toolpath::new("t1", "Pocket", ToolpathTypeId::Pocket2d, "");
        let list = "x = [{ tool = \"shop#a\" }, { tool = \"shop/bits#b 3\" }]";
        let list: toml::Table = list.parse().unwrap();
        t.params.set_toml("passes.tools", list.get("x")).unwrap();
        s.toolpaths.push(t);
        p.setups.push(s.into());
        let place = |id: &str| Diagnostic::error("x", "no").on(id).place(&p).unwrap();
        assert_eq!(
            place("t1~2"),
            "Setup \"Top\", toolpath \"Pocket\", tool \"b 3\""
        );
        assert_eq!(place("t1"), "Setup \"Top\", toolpath \"Pocket\"");
        // A part that is gone since.
        assert_eq!(place("t1~3"), "Setup \"Top\", toolpath \"Pocket\"");
        assert_eq!(place("t2~1"), "t2~1");
    }
}
