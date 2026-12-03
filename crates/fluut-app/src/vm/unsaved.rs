// SPDX-License-Identifier: MIT OR Apache-2.0

//! The "unsaved changes" question (issue #31). An action that would throw
//! away unsaved changes (closing the window, New, Open) waits in a
//! [`Guard`] until the user has chosen Save, Don't save or Cancel and, for
//! Save, until the save has finished. The guard knows nothing of `egui`:
//! the frame feeds it the state of the jobs and the dialogs and does what
//! it answers.

use fluut_model::project::DisplayUnit;
use std::path::PathBuf;

/// The action that waits for the answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Open(PathBuf),
    /// A new project: its file, unit and machine (`id@major`, #95).
    New(PathBuf, DisplayUnit, String),
    /// Close the window.
    Close,
}

/// The user's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Save,
    Discard,
    Cancel,
}

/// What the frame does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing yet.
    Wait,
    /// Start saving to the project's file.
    Save,
    /// Open the native Save as dialog.
    AskPath,
    /// Start saving as this file.
    SaveAs(PathBuf),
    /// Go on with the action.
    Run(Next),
    /// Stay where we are, nothing changed. The error of a failed save is
    /// in the status line.
    Stop,
}

/// How the last job ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Yes,
    Failed,
    /// The last job was something else.
    Other,
}

/// What the frame sees of the jobs and the dialogs.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// A job runs.
    pub busy: bool,
    /// Jobs finished so far.
    pub finished: u64,
    /// How the last job ended.
    pub last: Saved,
    /// A file dialog is open.
    pub dialog_open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Asking,
    /// Save chosen; start it when no job runs.
    WantSave,
    /// Save chosen on a project without a file; the dialog is to be opened.
    WantPath,
    /// The Save as dialog is open.
    AwaitPath(Option<PathBuf>),
    /// The save runs; `since` jobs had finished when it started.
    Saving {
        since: u64,
    },
}

/// An action waiting for the answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guard {
    pub next: Next,
    phase: Phase,
}

impl Guard {
    pub fn new(next: Next) -> Guard {
        Guard {
            next,
            phase: Phase::Asking,
        }
    }

    /// The question shows (no choice made yet).
    pub fn is_asking(&self) -> bool {
        self.phase == Phase::Asking
    }

    /// The Save as dialog is expected to answer.
    pub fn awaits_path(&self) -> bool {
        matches!(self.phase, Phase::AwaitPath(_))
    }

    /// The answer of the Save as dialog.
    pub fn path_picked(&mut self, path: PathBuf) {
        if let Phase::AwaitPath(p) = &mut self.phase {
            *p = Some(path);
        }
    }

    /// The user chose. `has_file` is whether the project's file exists.
    pub fn choose(&mut self, c: Choice, has_file: bool) -> Step {
        if !self.is_asking() {
            return Step::Wait;
        }
        match c {
            Choice::Cancel => Step::Stop,
            Choice::Discard => Step::Run(self.next.clone()),
            Choice::Save => {
                self.phase = if has_file {
                    Phase::WantSave
                } else {
                    Phase::WantPath
                };
                Step::Wait
            }
        }
    }

    /// Called every frame after a choice of Save.
    pub fn poll(&mut self, seen: Seen) -> Step {
        match self.phase.clone() {
            Phase::Asking => Step::Wait,
            Phase::WantSave if !seen.busy => {
                self.phase = Phase::Saving {
                    since: seen.finished,
                };
                Step::Save
            }
            Phase::WantPath if !seen.dialog_open => {
                self.phase = Phase::AwaitPath(None);
                Step::AskPath
            }
            Phase::WantSave | Phase::WantPath => Step::Wait,
            Phase::AwaitPath(Some(p)) if !seen.busy => {
                self.phase = Phase::Saving {
                    since: seen.finished,
                };
                Step::SaveAs(p)
            }
            Phase::AwaitPath(None) if !seen.dialog_open => Step::Stop,
            Phase::AwaitPath(_) => Step::Wait,
            Phase::Saving { since } if seen.finished > since && !seen.busy => {
                if seen.last == Saved::Yes {
                    Step::Run(self.next.clone())
                } else {
                    Step::Stop
                }
            }
            Phase::Saving { .. } => Step::Wait,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(busy: bool, finished: u64, last: Saved, dialog_open: bool) -> Seen {
        Seen {
            busy,
            finished,
            last,
            dialog_open,
        }
    }

    fn idle(finished: u64, last: Saved) -> Seen {
        seen(false, finished, last, false)
    }

    fn open() -> Next {
        Next::Open("a.fluut".into())
    }

    #[test]
    fn the_question_waits_for_an_answer() {
        let mut g = Guard::new(Next::Close);
        assert!(g.is_asking());
        assert_eq!(g.poll(idle(0, Saved::Other)), Step::Wait);
    }

    #[test]
    fn dont_save_goes_on_at_once() {
        let mut g = Guard::new(open());
        assert_eq!(g.choose(Choice::Discard, true), Step::Run(open()));
    }

    #[test]
    fn cancel_stops_and_changes_nothing() {
        let mut g = Guard::new(Next::Close);
        assert_eq!(g.choose(Choice::Cancel, true), Step::Stop);
        assert_eq!(g.choose(Choice::Cancel, false), Step::Stop);
    }

    #[test]
    fn save_saves_then_goes_on() {
        let mut g = Guard::new(Next::Close);
        assert_eq!(g.choose(Choice::Save, true), Step::Wait);
        assert_eq!(g.poll(idle(3, Saved::Other)), Step::Save);
        // The save runs: nothing happens yet.
        assert_eq!(g.poll(seen(true, 3, Saved::Other, false)), Step::Wait);
        assert_eq!(g.poll(idle(4, Saved::Yes)), Step::Run(Next::Close));
    }

    #[test]
    fn save_waits_for_a_running_job() {
        let mut g = Guard::new(Next::Close);
        g.choose(Choice::Save, true);
        assert_eq!(g.poll(seen(true, 3, Saved::Other, false)), Step::Wait);
        assert_eq!(g.poll(idle(4, Saved::Other)), Step::Save);
    }

    #[test]
    fn a_failed_save_does_not_go_on() {
        let mut g = Guard::new(Next::Close);
        g.choose(Choice::Save, true);
        assert_eq!(g.poll(idle(0, Saved::Other)), Step::Save);
        assert_eq!(g.poll(idle(1, Saved::Failed)), Step::Stop);
    }

    #[test]
    fn save_without_a_file_asks_for_one_first() {
        let mut g = Guard::new(open());
        assert_eq!(g.choose(Choice::Save, false), Step::Wait);
        assert_eq!(g.poll(idle(0, Saved::Other)), Step::AskPath);
        assert!(g.awaits_path());
        // The dialog is open: wait.
        assert_eq!(g.poll(seen(false, 0, Saved::Other, true)), Step::Wait);
        g.path_picked("b.fluut".into());
        assert_eq!(
            g.poll(idle(0, Saved::Other)),
            Step::SaveAs("b.fluut".into())
        );
        assert_eq!(g.poll(idle(1, Saved::Yes)), Step::Run(open()));
    }

    #[test]
    fn cancelling_save_as_cancels_the_action() {
        let mut g = Guard::new(Next::Close);
        g.choose(Choice::Save, false);
        assert_eq!(g.poll(idle(0, Saved::Other)), Step::AskPath);
        assert_eq!(g.poll(seen(false, 0, Saved::Other, true)), Step::Wait);
        // The dialog closed without a path.
        assert_eq!(g.poll(idle(0, Saved::Other)), Step::Stop);
    }

    #[test]
    fn a_failed_save_as_does_not_go_on() {
        let mut g = Guard::new(Next::Close);
        g.choose(Choice::Save, false);
        g.poll(idle(0, Saved::Other));
        g.path_picked("b.fluut".into());
        assert_eq!(
            g.poll(idle(0, Saved::Other)),
            Step::SaveAs("b.fluut".into())
        );
        assert_eq!(g.poll(idle(1, Saved::Failed)), Step::Stop);
    }

    #[test]
    fn a_second_choice_is_ignored() {
        let mut g = Guard::new(Next::Close);
        g.choose(Choice::Save, true);
        assert_eq!(g.choose(Choice::Discard, true), Step::Wait);
    }
}
