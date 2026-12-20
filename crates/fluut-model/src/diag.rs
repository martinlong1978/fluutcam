// SPDX-License-Identifier: MIT OR Apache-2.0

//! Diagnostics with stable codes (D15 §1.7).

use crate::project::Project;
use std::fmt;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Severity {
    /// The toolpath cannot be calculated.
    Error,
    /// Calculation runs; the message is shown.
    Warning,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diagnostic {
    /// `param.…` for parameter rules, `cam.…` for calculation findings.
    pub code: String,
    pub severity: Severity,
    pub message: String,
    /// Toolpath id, when the diagnostic belongs to one.
    pub toolpath: Option<String>,
    /// Field path (`passes.step_down`), when it belongs to one.
    pub field: Option<String>,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            code: code.to_owned(),
            severity: Severity::Error,
            message: message.into(),
            toolpath: None,
            field: None,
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
        Some(match project.toolpath(id) {
            Some((s, t)) => format!(
                "Setup \"{}\", toolpath \"{}\"",
                name(&s.name, &s.id),
                name(&t.name, &t.id)
            ),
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
}
