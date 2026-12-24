// SPDX-License-Identifier: MIT OR Apache-2.0

//! The post warnings window (issue #78): after a post whose fallbacks
//! changed what the machine does (arcs written as lines, dwells left out),
//! one row per kind with its summary, which opens to the Setups and
//! toolpaths where it happened. After a post that stopped on lines the
//! controller does not accept (#87), the same window lists one row per
//! reason, which opens to the lines.

use crate::jobs::{JobKind, Jobs, Outcome};
use crate::vm::status::failure_lines;
use fluut_post::PostWarning;

/// The code of a post that stopped on lines the controller does not
/// accept: its message is the summary, then one line per detail.
pub const DIALECT_CODE: &str = "post.dialect";

/// One row: a summary that opens to its details.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub summary: String,
    pub details: Vec<String>,
}

/// What the window shows.
#[derive(Clone, PartialEq, Debug)]
pub struct Shown {
    /// Nothing was written: the rows say why.
    pub failed: bool,
    /// Every error of the last job, opened from the status bar (#117), not
    /// the lines of a dialect refusal.
    pub all_errors: bool,
    pub rows: Vec<Row>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct PostWarnings {
    /// `Jobs::finished` when the last job was looked at.
    seen: u64,
    /// The rows shown, while the window is open.
    open: Option<Shown>,
}

impl PostWarnings {
    /// Opens the window when a post with warnings, or a post that stopped
    /// on lines the controller does not accept, has just finished, and
    /// closes it when another post has.
    pub fn observe(&mut self, jobs: &Jobs) {
        if jobs.finished == self.seen {
            return;
        }
        self.seen = jobs.finished;
        match &jobs.last {
            Some((_, Outcome::Posted { warnings, .. })) => {
                self.open = (!warnings.is_empty()).then(|| Shown {
                    failed: false,
                    all_errors: false,
                    rows: warnings.iter().map(row).collect(),
                });
            }
            Some((JobKind::Post, Outcome::Failed(d))) => {
                let rows: Vec<Row> = d
                    .iter()
                    .filter(|x| x.code == DIALECT_CODE)
                    .map(|x| {
                        let mut lines = x.message.lines();
                        let first = lines.next().unwrap_or_default();
                        Row {
                            summary: first
                                .strip_prefix("cannot post: ")
                                .unwrap_or(first)
                                .to_owned(),
                            details: lines.map(|l| l.trim().to_owned()).collect(),
                        }
                    })
                    .collect();
                self.open = (!rows.is_empty()).then_some(Shown {
                    failed: true,
                    all_errors: false,
                    rows,
                });
            }
            _ => {}
        }
    }

    /// What to show, if the window is open.
    pub fn shown(&self) -> Option<&Shown> {
        self.open.as_ref()
    }

    /// Opens the window with every error of the last job, each with its
    /// Setup and toolpath (#117). Nothing opens after a job that did not
    /// fail.
    pub fn show_errors(&mut self, jobs: &Jobs) {
        let Some((_, Outcome::Failed(d))) = &jobs.last else {
            return;
        };
        let project = jobs.snapshot.as_ref().map(|s| &s.project);
        let rows = failure_lines(d, project)
            .into_iter()
            .map(|l| {
                let mut lines = l.lines();
                let summary = lines.next().unwrap_or_default().to_owned();
                Row {
                    summary,
                    details: lines.map(|l| l.trim().to_owned()).collect(),
                }
            })
            .collect();
        self.open = Some(Shown {
            failed: true,
            all_errors: true,
            rows,
        });
    }

    pub fn close(&mut self) {
        self.open = None;
    }
}

/// The row of `w`, in the window's language (#83).
fn row(w: &PostWarning) -> Row {
    let c = crate::text::catalog();
    Row {
        summary: w.summary_in(c),
        details: w.details_in(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluut_model::Diagnostic;
    use fluut_post::WarningKind;

    fn warning() -> PostWarning {
        PostWarning {
            kind: WarningKind::DwellsDropped,
            count: 1,
            toolpaths: 1,
            items: vec![fluut_post::WarningItem {
                place: Some(("Top".into(), "Spot".into())),
                count: 1,
                reason: fluut_post::Reason::msg("post-reason-no-dwell-block"),
            }],
        }
    }

    /// The rows come from the text catalogue, in the window's language
    /// (#83).
    #[test]
    fn rows_read_in_the_window_language() {
        assert_eq!(
            row(&warning()),
            Row {
                summary: "dwells left out: 1 dwell in 1 toolpath".into(),
                details: vec![
                    "Setup \"Top\", toolpath \"Spot\": 1 dwell; the post has no `dwell` block"
                        .into()
                ],
            }
        );
        crate::text::set_lang(crate::text::Lang::Pseudo);
        let r = row(&warning());
        crate::text::set_lang(crate::text::Lang::English);
        assert!(r.summary.starts_with('⟦'), "{}", r.summary);
        assert!(!r.details[0].contains("dwell block"), "{}", r.details[0]);
    }

    #[test]
    fn opens_once_per_post_with_warnings() {
        let mut j = Jobs::start(|| {});
        let mut w = PostWarnings::default();
        w.observe(&j);
        assert!(w.shown().is_none());
        j.finished = 1;
        j.last = Some((
            JobKind::Post,
            Outcome::Posted {
                files: Vec::new(),
                removed: Vec::new(),
                warnings: vec![warning()],
            },
        ));
        w.observe(&j);
        assert_eq!(
            w.shown(),
            Some(&Shown {
                failed: false,
                all_errors: false,
                rows: vec![row(&warning())]
            })
        );
        w.close();
        // The same finished job does not open it again.
        w.observe(&j);
        assert!(w.shown().is_none());
        // Another job leaves it closed; a post without warnings closes it.
        j.finished = 2;
        j.last = Some((JobKind::Calculate, Outcome::Calculated { count: 1 }));
        w.observe(&j);
        assert!(w.shown().is_none());
    }

    /// A post that stopped on lines the controller does not accept (#87)
    /// lists each reason with its lines; another failure does not open
    /// the window.
    #[test]
    fn a_post_stopped_by_its_dialect_lists_the_reasons() {
        let mut j = Jobs::start(|| {});
        let mut w = PostWarnings::default();
        j.finished = 1;
        j.last = Some((
            JobKind::Post,
            Outcome::Failed(vec![Diagnostic::error(
                DIALECT_CODE,
                "cannot post: the controller does not accept G64: why (2 lines)\n  \
                 The program: line 3: G64\n  Setup \"Top\": line 9: G64",
            )]),
        ));
        w.observe(&j);
        assert_eq!(
            w.shown(),
            Some(&Shown {
                failed: true,
                all_errors: false,
                rows: vec![Row {
                    summary: "the controller does not accept G64: why (2 lines)".into(),
                    details: vec![
                        "The program: line 3: G64".into(),
                        "Setup \"Top\": line 9: G64".into()
                    ],
                }]
            })
        );
        j.finished = 2;
        j.last = Some((
            JobKind::Post,
            Outcome::Failed(vec![Diagnostic::error("post.load", "no such post")]),
        ));
        w.observe(&j);
        assert!(w.shown().is_none());
    }
}
