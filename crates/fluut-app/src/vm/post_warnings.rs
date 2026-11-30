// SPDX-License-Identifier: MIT OR Apache-2.0

//! The post warnings window (issue #78): after a post whose fallbacks
//! changed what the machine does (arcs written as lines, dwells left out),
//! one row per kind with its summary, which opens to the Setups and
//! toolpaths where it happened.

use crate::jobs::{Jobs, Outcome};
use fluut_post::PostWarning;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct PostWarnings {
    /// `Jobs::finished` when the last job was looked at.
    seen: u64,
    /// The warnings shown, while the window is open.
    open: Option<Vec<PostWarning>>,
}

impl PostWarnings {
    /// Opens the window when a post with warnings has just finished, and
    /// closes it when a post without warnings has.
    pub fn observe(&mut self, jobs: &Jobs) {
        if jobs.finished == self.seen {
            return;
        }
        self.seen = jobs.finished;
        if let Some((_, Outcome::Posted { warnings, .. })) = &jobs.last {
            self.open = (!warnings.is_empty()).then(|| warnings.clone());
        }
    }

    /// The warnings to show, if the window is open.
    pub fn shown(&self) -> Option<&[PostWarning]> {
        self.open.as_deref()
    }

    pub fn close(&mut self) {
        self.open = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::JobKind;
    use fluut_post::WarningKind;

    fn warning() -> PostWarning {
        PostWarning {
            kind: WarningKind::DwellsDropped,
            summary: "dwells left out: 1 dwell in 1 toolpath".into(),
            details: vec!["Setup \"Top\", toolpath \"Spot\": 1 dwell; why".into()],
        }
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
                warnings: vec![warning()],
            },
        ));
        w.observe(&j);
        assert_eq!(w.shown(), Some(&[warning()][..]));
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
}
