// SPDX-License-Identifier: MIT OR Apache-2.0

//! The job layer (D01 §3, D13 §8): requests to the session worker, events
//! back, and per-job cancel and progress.
//!
//! The UI thread sends [`Request`]s and drains [`Event`]s without blocking.
//! Progress is atomics the UI samples each frame; cancellation is a shared
//! flag the job checks between steps and the engine checks inside them.
//!
//! A calculation, a simulation or a post runs apart from the worker, on a copy
//! of the project (#266): the worker makes edits and saves meanwhile, and a
//! job that has not stopped [`GRACE`] after **Cancel** is dropped, with all it
//! still works out.

use crate::text::{tr, tr_args};
use crate::vm::machines::{Destination, Made};
use crate::vm::templates::From as TemplateFrom;
use fluut_model::project::{DisplayUnit, SetupKind};
use fluut_model::{Diagnostic, PValue, Sel, ToolpathTypeId};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub use crate::session::{Frame, Snapshot};

mod keep;

/// Job number, unique per [`Jobs`].
pub type JobId = u64;

/// How long a job that was asked to stop may take before it is dropped.
pub const GRACE: Duration = Duration::from_secs(2);

/// Cooperative cancellation (D01 §3), and what becomes of the job's result.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<Token>);

#[derive(Debug, Default)]
struct Token {
    /// When the job was first asked to stop.
    asked: OnceLock<Instant>,
    /// [`RUNNING`], then [`TAKEN`] or [`DROPPED`], for good.
    fate: AtomicU8,
}

const RUNNING: u8 = 0;
const TAKEN: u8 = 1;
const DROPPED: u8 = 2;

impl CancelToken {
    pub fn cancel(&self) {
        self.0.asked.get_or_init(Instant::now);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.asked.get().is_some()
    }

    /// How long ago the job was asked to stop.
    fn asked_for(&self) -> Option<Duration> {
        self.0.asked.get().map(Instant::elapsed)
    }

    /// The worker takes the job's result. `false` when the window has dropped
    /// the job: nothing of it may be used.
    pub fn take(&self) -> bool {
        self.decide(TAKEN)
    }

    /// The window drops the job. `false` when the worker is taking its result.
    fn drop_job(&self) -> bool {
        self.decide(DROPPED)
    }

    fn decide(&self, to: u8) -> bool {
        let f = &self.0.fate;
        f.compare_exchange(RUNNING, to, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    pub fn is_dropped(&self) -> bool {
        self.0.fate.load(Ordering::SeqCst) == DROPPED
    }
}

/// Lock-free progress: `done` of `total` steps, and how far the current
/// step is (#32, #33: a long step moves the bar too).
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    /// The fraction of the current step done, in millionths.
    part: AtomicU64,
}

/// [`Progress::part`] for a whole step.
const PART: u64 = 1_000_000;

impl Progress {
    pub fn set_total(&self, n: u64) {
        self.total.store(n, Ordering::Relaxed);
    }

    /// One step done; the next starts at 0.
    pub fn advance(&self) {
        self.part.store(0, Ordering::Relaxed);
        self.done.fetch_add(1, Ordering::Relaxed);
    }

    /// Sets both counts at once (a job that reports its own steps).
    pub fn set(&self, done: u64, total: u64) {
        self.part.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        self.done.store(done, Ordering::Relaxed);
    }

    /// The current step is `done` of `total` of its own units along.
    pub fn set_part(&self, done: u64, total: u64) {
        let f = if total == 0 {
            0
        } else {
            ((done.min(total) as f64 / total as f64) * PART as f64) as u64
        };
        self.part.store(f, Ordering::Relaxed);
    }

    /// `(done, total)` steps.
    pub fn get(&self) -> (u64, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }

    /// Fraction done, with the part of the current step; 0 when the total
    /// is not known yet.
    pub fn fraction(&self) -> f32 {
        let (d, t) = self.get();
        if t == 0 {
            return 0.0;
        }
        let part = self.part.load(Ordering::Relaxed) as f64 / PART as f64;
        ((d as f64 + part) / t as f64).clamp(0.0, 1.0) as f32
    }
}

/// What a job needs from the job layer.
#[derive(Clone, Debug)]
pub struct JobCx {
    pub id: JobId,
    pub cancel: CancelToken,
    pub progress: Arc<Progress>,
}

/// Toolpaths to calculate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalcTargets {
    All,
    Toolpaths(Vec<String>),
}

/// A document edit (D01 §5 `Edit`). M4 replaces the application of edits
/// with `Session::apply`, which adds undo.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Sets (`Some`) or clears (`None`) a toolpath parameter at `path`
    /// (`group.key` or `group.key.sub`).
    SetParam {
        toolpath: String,
        path: String,
        value: Option<PValue>,
    },
    /// Any other change to the project, one undo step.
    Model(fluut_model::edit::Edit),
    /// What the user did to a list or a part of a value: the worker makes
    /// the edit from the project as it is then (#131).
    Change(crate::change::Change),
    /// Takes artwork out of the project, with its drawings where nothing else
    /// shows them. What picks it stays, with an error.
    RemoveArtwork(Vec<String>),
    /// Makes an inlay of each of the `artworks` on the Sheet `sheet`.
    MakeInlays {
        sheet: String,
        artworks: Vec<String>,
        plugs: fluut_core::ops::PlugSheet,
    },
    /// Copies an inlay, both halves of it.
    CopyInlay { inlay: String, name: String },
    /// Reads the project's tool library files again (a library file was
    /// written or changed); not a change to the project, so no undo step.
    ReloadToolLibraries,
    /// Reads the project's posts, machines and templates again (a post
    /// file was written beside the project); not a change to the project,
    /// so no undo step.
    ReloadDefinitions,
    /// The picks of a toolpath or Setup are right as they are (#178):
    /// those in `seen`, which the window showed, and no others.
    ConfirmPicks {
        owner: String,
        seen: Vec<fluut_core::UnprovenPicks>,
    },
    /// A height that the user pointed at on the model (#242): tied to `sel`,
    /// which is thereby proven, with no offset.
    PickHeight {
        toolpath: String,
        field: String,
        sel: fluut_model::Sel,
    },
}

impl Edit {
    /// Whether it changes the project; the others only read files again.
    fn changes_project(&self) -> bool {
        !matches!(self, Edit::ReloadToolLibraries | Edit::ReloadDefinitions)
    }
}

/// What a `.craftx` file says about its design, and whether the open
/// project links it already.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRead {
    pub path: PathBuf,
    pub source_id: String,
    pub revision: String,
    /// The source of the open project that links the design.
    pub linked: Option<String>,
}

/// A drawing that was read to be placed on a Sheet; nothing has changed yet
/// (#137).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingRead {
    pub path: PathBuf,
    /// The Sheet that it is meant for.
    pub sheet: String,
    pub look: Arc<fluut_core::artwork::import::DrawingLook>,
}

/// A state in the undo history: just after step `id`, or before it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct HistoryStep {
    pub id: u64,
    pub after: bool,
}

/// What to post and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostRequest {
    /// Post id, e.g. `fluut/linuxcnc`. `None`: the post of the project as
    /// it is when the program is made, its own or its machine's (#127).
    /// The window always passes `None`: what it shows may be behind.
    pub post: Option<String>,
    /// First output file; more files get `.2`, `.3`, … before the extension.
    /// `None`: make the program only ([`Outcome::Programmed`]), so the user
    /// can be asked where its files go (#69).
    pub output: Option<PathBuf>,
    /// Header date and time; the UI passes the current UTC time.
    pub date: String,
    pub time: String,
}

/// A program that is made and not written yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    /// The post it was made with: its reference.
    pub post: String,
    /// The post, the machine and the tools it was made with
    /// ([`fluut_core::Session::definitions_key`]).
    pub made_with: String,
    /// The request named the post; it is not the project's to change.
    pub named: bool,
    /// The extension of the post's files, without the dot.
    pub extension: String,
    /// The text of each file.
    pub files: Vec<String>,
    /// The post's warnings, one per kind (issue #78).
    pub warnings: Vec<fluut_post::PostWarning>,
    /// The Setups whose simulation is missing, out of date or has errors
    /// (#174).
    pub unchecked: Vec<fluut_core::SetupCheck>,
    /// The toolpath warnings that mean the machine may hit something.
    pub risks: Vec<Diagnostic>,
    /// The project it was made from.
    pub project: fluut_model::project::Project,
}

/// What opening a project does with the unsaved changes a crash left in
/// its journal (issue #65).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// Offer them, and open nothing, when there are any.
    Ask,
    /// Open the project with them applied.
    Recover,
    /// Throw them away, then open the project as saved.
    Discard,
}

/// What opening a project does about its lock (spec 01 §1.9, issue #66).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum LockChoice {
    /// Take the lock; a stale one is taken over. When another FluutCAM
    /// has the project open, ask, and open nothing.
    #[default]
    Normal,
    /// Open without the lock: look and calculate, Save as only.
    ReadOnly,
    /// Take a lock that cannot be checked (another computer, on a file
    /// system without file locks). A held lock is never taken.
    TakeOver,
}

/// Unsaved changes found for a project, waiting for the user's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryOffer {
    pub path: PathBuf,
    /// How many journal records there are.
    pub changes: usize,
    /// The lock choice the answer opens the project with.
    pub lock: LockChoice,
}

/// A project another FluutCAM has open, waiting for the user's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockOffer {
    pub path: PathBuf,
    /// Who has it open.
    pub owner: fluut_core::lock::Owner,
    /// The lock cannot be checked: the user may take it over.
    pub can_take_over: bool,
}

#[derive(Clone, Debug)]
pub enum Request {
    /// Opens a project; `Recovery` says what to do with the unsaved
    /// changes a crash left, `LockChoice` what to do about its lock.
    Open(JobCx, PathBuf, Recovery, LockChoice),
    New(JobCx, PathBuf, DisplayUnit, String),
    /// Saves to the project's file, or as the path.
    Save(JobCx, Option<PathBuf>),
    /// Imports a model file; the unit applies to STL and DXF files.
    Import(JobCx, PathBuf, Option<String>),
    /// Re-reads every geometry source from its file.
    Reimport(JobCx),
    /// Updates linked models: re-reads their files and re-finds every
    /// named pick by name. `from` is a file to read instead of the
    /// source's own (one source only).
    Update {
        cx: JobCx,
        sources: Vec<String>,
        from: Option<PathBuf>,
    },
    /// Reads which design a `.craftx` file holds.
    ReadLink(JobCx, PathBuf),
    /// Reads a drawing for the Sheet with this id.
    ReadDrawing(JobCx, PathBuf, String),
    /// Puts a drawing on a Sheet: file, unit and Sheet.
    PlaceArtwork(JobCx, PathBuf, Option<String>, String),
    AddSetup {
        cx: JobCx,
        kind: SetupKind,
        based_on: Option<String>,
        name: String,
    },
    AddToolpath {
        cx: JobCx,
        setup: String,
        kind: ToolpathTypeId,
        name: String,
        pick: Option<(&'static str, Vec<Sel>)>,
    },
    /// Copies a toolpath, under the name, just after itself.
    Duplicate {
        cx: JobCx,
        toolpath: String,
        name: String,
    },
    /// Copies a Setup with its toolpaths, under the name, just after itself.
    DuplicateSetup {
        cx: JobCx,
        setup: String,
        name: String,
    },
    /// Makes a new Setup (`setup` is `None`) or a new toolpath in Setup
    /// `setup`, named `name`, from template `template` (#54).
    ApplyTemplate {
        cx: JobCx,
        template: String,
        setup: Option<String>,
        name: String,
    },
    /// Writes the Setup or toolpath as a template named `name`, as the
    /// project is when its turn comes (#154).
    SaveTemplate {
        cx: JobCx,
        from: TemplateFrom,
        name: String,
        to: Destination,
    },
    Undo(JobCx),
    Redo(JobCx),
    /// Goes to a step of the undo history, named (#112, #131).
    Travel(JobCx, HistoryStep),
    Calculate(JobCx, CalcTargets),
    Post(JobCx, PostRequest),
    /// Writes a program to these files.
    /// The program, its files, and the files of an earlier program to remove.
    WriteProgram(JobCx, Box<Program>, Vec<PathBuf>, Vec<PathBuf>),
    /// Calculates what is stale in the Setup, then simulates it.
    Simulate(JobCx, String),
    /// Puts the simulated halves of the inlay together.
    Fit(JobCx, String),
    /// The stock of a simulated Setup at a program time, s. Only the
    /// latest of several waiting requests is served.
    Scrub {
        setup: String,
        t: f64,
    },
    /// An edit and its number, answered by [`Event::Edited`].
    Edit(u64, Edit),
    /// A job that runs apart has something to tell.
    JobNews,
    /// The window has dropped this job.
    Abandon(JobId),
    /// The window closes: the worker ends.
    Quit,
    /// Answered by [`Event::Synced`] once everything sent before it is done,
    /// the job that runs apart too.
    #[cfg(test)]
    Sync(u64),
    /// Keeps every thread of the next job that runs apart, as a toolpath that
    /// never looks for a cancel does, until the sender is dropped. The job
    /// then runs to its end; `true` sent makes it panic instead.
    #[cfg(test)]
    Stick(Arc<std::sync::Mutex<Receiver<bool>>>),
    /// Keeps the worker waiting until the sender is dropped.
    #[cfg(test)]
    Hold(Arc<std::sync::Mutex<Receiver<()>>>),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum JobKind {
    Open,
    New,
    Save,
    Import,
    Reimport,
    Update,
    ReadLink,
    ReadDrawing,
    PlaceArtwork,
    AddSetup,
    AddToolpath,
    Duplicate,
    ApplyTemplate,
    SaveTemplate,
    Undo,
    Redo,
    Calculate,
    Post,
    Simulate,
    /// The halves of an inlay put together (#147).
    Fit,
}

impl JobKind {
    /// Whether the job changes the project that is open.
    fn changes_project(self) -> bool {
        match self {
            JobKind::Import
            | JobKind::PlaceArtwork
            | JobKind::Reimport
            | JobKind::Update
            | JobKind::AddSetup
            | JobKind::AddToolpath
            | JobKind::Duplicate
            | JobKind::ApplyTemplate
            | JobKind::Undo
            | JobKind::Redo => true,
            JobKind::Open
            | JobKind::New
            | JobKind::Save
            | JobKind::ReadLink
            | JobKind::ReadDrawing
            | JobKind::SaveTemplate
            | JobKind::Calculate
            | JobKind::Post
            | JobKind::Simulate
            | JobKind::Fit => false,
        }
    }

    /// Work that is given up when the project is closed.
    pub fn stops_on_close(self) -> bool {
        matches!(
            self,
            JobKind::Calculate | JobKind::Simulate | JobKind::Fit | JobKind::Post
        )
    }
}

/// How a job ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Opened {
        file: String,
    },
    /// Opened with the unsaved changes of an earlier session applied.
    Recovered {
        file: String,
        changes: usize,
    },
    /// Not opened: a crash left changes, and the user is to say what to do
    /// with them.
    RecoveryOffered(RecoveryOffer),
    /// Opened read-only: another FluutCAM has the project open.
    OpenedReadOnly {
        file: String,
    },
    /// Not opened: another FluutCAM has the project open, and the user is
    /// to choose read-only or nothing.
    LockOffered(LockOffer),
    Created {
        file: String,
    },
    Saved {
        file: String,
    },
    Imported {
        file: String,
        bodies: usize,
    },
    /// Every geometry source re-imported, one report each (as for an
    /// update).
    Reimported {
        reports: Vec<fluut_core::reimport::ReimportReport>,
    },
    /// Linked models updated, one report each.
    Updated {
        reports: Vec<fluut_core::reimport::ReimportReport>,
    },
    /// The design a `.craftx` file holds.
    LinkRead(LinkRead),
    /// A drawing as it would come in.
    DrawingRead(DrawingRead),
    /// The artwork `id` is new on the Sheet `sheet`.
    ArtworkPlaced {
        id: String,
        name: String,
        sheet: String,
    },
    SetupAdded {
        id: String,
        name: String,
    },
    ToolpathAdded {
        id: String,
        name: String,
    },
    SetupDuplicated {
        id: String,
        name: String,
    },
    /// The template `name` is written.
    TemplateSaved {
        name: String,
        made: Made,
    },
    /// Why the template was not written.
    TemplateRefused(String),
    Undone {
        label: String,
    },
    Redone {
        label: String,
    },
    Calculated {
        count: usize,
    },
    /// The program is made; where it goes is not known yet.
    Programmed(Box<Program>),
    Posted {
        files: Vec<PathBuf>,
        /// The files of an earlier program that were deleted (#182).
        removed: Vec<PathBuf>,
        /// The post's warnings, one per kind (issue #78).
        warnings: Vec<fluut_post::PostWarning>,
    },
    /// How many findings and other diagnostics the simulation has.
    Simulated {
        findings: usize,
    },
    /// The halves of an inlay are together, or it is known why they cannot be.
    Fitted {
        name: String,
    },
    Cancelled,
    /// The job did not stop after **Cancel**, and the window has dropped it
    /// (#266).
    Abandoned,
    /// Not written: the project or its post changed after the program was
    /// made. It is to be made again.
    Stale,
    /// The diagnostics that stopped it.
    Failed(Vec<Diagnostic>),
}

#[derive(Clone, Debug)]
pub enum Event {
    /// The answer to [`Request::Sync`].
    #[cfg(test)]
    Synced(u64),
    /// Something of a dropped job came in and was thrown away.
    #[cfg(test)]
    Discarded,
    /// A step started: the toolpath being calculated, by id.
    Step {
        job: JobId,
        toolpath: String,
    },
    /// A post job started, with the post it uses.
    Posting {
        job: JobId,
        post: String,
    },
    /// The document or its results changed.
    Snapshot(Arc<Snapshot>),
    /// The edit with this number was made or refused; the snapshot that
    /// shows it was sent before.
    Edited(u64),
    /// A stock mesh for scrubbing.
    Frame(Arc<Frame>),
    Finished {
        job: JobId,
        outcome: Outcome,
    },
}

/// The running job as the UI sees it.
#[derive(Clone, Debug)]
pub struct Running {
    pub cx: JobCx,
    pub kind: JobKind,
    /// Toolpath of the current step, if any.
    pub toolpath: Option<String>,
    /// Post id or file name, for the status line.
    pub subject: String,
    /// It runs apart from the worker: saving does not wait for it, and it can
    /// be dropped.
    pub apart: bool,
}

/// The UI's handle on the worker.
#[derive(Debug)]
pub struct Jobs {
    /// The user folder, if any.
    pub user_dir: Option<PathBuf>,
    tx: Sender<Request>,
    rx: Receiver<Event>,
    next: JobId,
    pub running: Option<Running>,
    pub snapshot: Option<Arc<Snapshot>>,
    /// Outcome of the last finished job.
    pub last: Option<(JobKind, Outcome)>,
    /// The latest stock frame.
    pub frame: Option<Arc<Frame>>,
    /// Scrub requests sent and not yet answered.
    pub scrubbing: usize,
    /// What the last finished add operation made, until the UI takes it to
    /// select it.
    pub created: Option<Created>,
    /// The reports of the last update or re-import, until the UI takes them to show.
    pub updated: Option<Vec<fluut_core::reimport::ReimportReport>>,
    /// The last `.craftx` file read, until the UI takes it.
    pub link_read: Option<LinkRead>,
    /// The last drawing read, until the UI takes it.
    pub drawing: Option<DrawingRead>,
    /// The last program made and not written, until the UI takes it.
    pub program: Option<Program>,
    /// A program was not written because it was out of date, until the UI
    /// takes this and makes it again.
    pub stale_program: bool,
    /// Unsaved changes a crash left for a project that was to be opened,
    /// until the user answers.
    pub recovery: Option<RecoveryOffer>,
    /// A project to open that another FluutCAM has open, until the user
    /// answers.
    pub locked: Option<LockOffer>,
    /// What came of the last **Save as template**, until the UI takes it.
    pub template: Option<Result<Made, String>>,
    /// Why an edit was not made, until the next edit or job. Several edits
    /// can wait behind a job, and the snapshot has the answer to the last
    /// one only.
    pub refused: Option<String>,
    /// Jobs finished so far.
    pub finished: u64,
    /// The save that was asked for while a job runs, until it is done.
    saving: Option<JobId>,
    /// How the last save made while a job ran ended, until the next job.
    pub saved_meanwhile: Option<Outcome>,
    /// [`GRACE`]; a test sets its own.
    pub grace: Duration,
    /// How much of dropped jobs was thrown away.
    #[cfg(test)]
    pub(crate) discarded: usize,
    /// The number of the last edit.
    edits: u64,
    /// The edits sent that the worker has not come to yet, by number, and
    /// whether each changes the project.
    waiting: VecDeque<(u64, bool)>,
    /// Writes the waiting edits to the journal.
    keeper: Option<keep::Keeper>,
    /// The last [`Jobs::sync`] answered.
    #[cfg(test)]
    pub(crate) synced: u64,
}

/// An entity an operation added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Created {
    Setup(String),
    Toolpath(String),
    Artwork { id: String, sheet: String },
}

/// How long dropping [`Jobs`] waits for the worker to close the project.
const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

impl Drop for Jobs {
    /// Stops the running job and waits a moment for the worker to end, so
    /// the project's lock is released and its file removed before the
    /// window's process exits. A worker that does not end in time leaves
    /// the lock to the operating system: the next opener finds it stale.
    fn drop(&mut self) {
        if let Some(r) = &self.running {
            r.cx.cancel.cancel();
        }
        // A job that runs apart may go on; it holds nothing of the project,
        // and the process ends without it.
        let _ = self.tx.send(Request::Quit);
        let until = std::time::Instant::now() + CLOSE_WAIT;
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
}

impl Jobs {
    /// Starts the worker, without a journal. `wake` is called after each
    /// event is sent, so the UI can repaint (it must not block). Tests,
    /// examples and benches open the sample projects where they are, so
    /// they must not journal; the window asks for it with
    /// [`Jobs::start_with`].
    pub fn start(wake: impl Fn() + Send + 'static) -> Jobs {
        Jobs::start_with(wake, false)
    }

    /// As [`Jobs::start`], saying whether every edit is journalled in
    /// `name.fluut-autosave` beside the project (issue #65).
    pub fn start_with(wake: impl Fn() + Send + 'static, journal: bool) -> Jobs {
        Jobs::start_in(wake, journal, None)
    }

    /// As [`Jobs::start_with`], with the user folder (D06 §4.1) every project
    /// opened here reads machines, posts and tools from, and the Machines
    /// window saves to. Only the real window and tests of it have one.
    pub fn start_in(
        wake: impl Fn() + Send + 'static,
        journal: bool,
        user_dir: Option<PathBuf>,
    ) -> Jobs {
        let (tx, rx) = crate::session::spawn(Box::new(wake), journal, user_dir.clone());
        Jobs {
            user_dir,
            tx,
            rx,
            next: 1,
            running: None,
            snapshot: None,
            last: None,
            frame: None,
            scrubbing: 0,
            created: None,
            updated: None,
            link_read: None,
            drawing: None,
            program: None,
            stale_program: false,
            recovery: None,
            locked: None,
            template: None,
            refused: None,
            finished: 0,
            saving: None,
            saved_meanwhile: None,
            grace: GRACE,
            #[cfg(test)]
            discarded: 0,
            edits: 0,
            waiting: VecDeque::new(),
            keeper: journal.then(keep::Keeper::start).flatten(),
            #[cfg(test)]
            synced: 0,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// Whether the worker is free to save: no job runs, or one that runs
    /// apart from it.
    pub fn can_save(&self) -> bool {
        self.running.as_ref().is_none_or(|r| r.apart)
    }

    /// The number of the last edit sent; [`Snapshot::edits`] reaches it when it
    /// is made.
    pub fn last_edit(&self) -> u64 {
        self.edits
    }

    /// Whether edits wait for the worker.
    pub fn has_waiting_edits(&self) -> bool {
        self.waiting.iter().any(|(_, changes)| *changes)
    }

    /// Whether the project has changes that its file does not have, as the
    /// user sees it: with the edits that wait behind a job, and with the
    /// change that a running job makes. The snapshot alone does not know
    /// them (#154), so every question about unsaved changes asks here.
    pub fn unsaved(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| s.dirty)
            || self.has_waiting_edits()
            || (self.running.as_ref()).is_some_and(|r| r.kind.changes_project())
    }

    fn cx(&mut self) -> JobCx {
        let id = self.next;
        self.next += 1;
        JobCx {
            id,
            cancel: CancelToken::default(),
            progress: Arc::new(Progress::default()),
        }
    }

    fn start_job(&mut self, kind: JobKind, subject: String, req: impl FnOnce(JobCx) -> Request) {
        let cx = self.cx();
        self.refused = None;
        self.saved_meanwhile = None;
        self.running = Some(Running {
            cx: cx.clone(),
            kind,
            toolpath: None,
            subject,
            apart: false,
        });
        // A closed channel means the worker is gone; the job then never
        // finishes, which `poll` reports.
        let _ = self.tx.send(req(cx));
    }

    /// As [`Jobs::start_job`], for a job that runs apart from the worker.
    fn start_apart(&mut self, kind: JobKind, subject: String, req: impl FnOnce(JobCx) -> Request) {
        self.start_job(kind, subject, req);
        if let Some(r) = self.running.as_mut() {
            r.apart = true;
        }
    }

    /// Starts opening `path`. Ignored while a job runs.
    pub fn open(&mut self, path: PathBuf) {
        self.open_with(path, Recovery::Ask);
    }

    /// As [`Jobs::open`], saying what to do with unsaved changes a crash
    /// left for the project.
    pub fn open_with(&mut self, path: PathBuf, recovery: Recovery) {
        self.open_locked(path, recovery, LockChoice::Normal);
    }

    /// As [`Jobs::open_with`], saying also what to do about the project's
    /// lock.
    pub fn open_locked(&mut self, path: PathBuf, recovery: Recovery, lock: LockChoice) {
        if self.is_busy() {
            return;
        }
        self.recovery = None;
        self.locked = None;
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        self.start_job(JobKind::Open, name, |cx| {
            Request::Open(cx, path, recovery, lock)
        });
    }

    /// Starts a new empty project at `path` (`.fluut` is added when there
    /// is no extension) on `machine` (`id@major`, #95), written at once.
    /// Ignored while a job runs. The UI asks about unsaved changes before it
    /// calls this.
    pub fn new_project(&mut self, path: PathBuf, units: DisplayUnit, machine: &str) {
        if self.is_busy() {
            return;
        }
        let name = file_label(&path);
        let machine = machine.to_owned();
        self.start_job(JobKind::New, name, |cx| {
            Request::New(cx, path, units, machine)
        });
    }

    /// Saves the project to its file, also while a job runs apart. Ignored
    /// while another job runs or with no project.
    pub fn save(&mut self) {
        let name = self
            .snapshot
            .as_ref()
            .map_or_else(String::new, |s| s.file_name());
        self.save_to(name, None);
    }

    /// Saves the project as `path`, which becomes its file, as
    /// [`Jobs::save`] does.
    pub fn save_as(&mut self, path: PathBuf) {
        self.save_to(file_label(&path), Some(path));
    }

    fn save_to(&mut self, name: String, path: Option<PathBuf>) {
        if self.snapshot.is_none() || !self.can_save() {
            return;
        }
        if self.running.is_none() {
            return self.start_job(JobKind::Save, name, |cx| Request::Save(cx, path));
        }
        // Beside the running job: its place in the status stays.
        let cx = self.cx();
        self.refused = None;
        self.saving = Some(cx.id);
        self.saved_meanwhile = None;
        let _ = self.tx.send(Request::Save(cx, path));
    }

    /// Imports a model file (STEP, and STL, DXF or SVG by extension) as a
    /// new geometry source. The unit of an STL or DXF file is the
    /// project's. Ignored while a job runs or with no project.
    pub fn import_model(&mut self, path: PathBuf) {
        self.import_model_unit(path, None);
    }

    /// As [`Jobs::import_model`], with the unit of the file (`mm`, `in`).
    pub fn import_model_unit(&mut self, path: PathBuf, unit: Option<String>) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        let name = file_label(&path);
        self.start_job(JobKind::Import, name, |cx| Request::Import(cx, path, unit));
    }

    /// Re-reads the project's geometry files and matches their entities to
    /// the earlier ones. Ignored while a job runs or with no project.
    pub fn reimport(&mut self) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        self.start_job(JobKind::Reimport, String::new(), Request::Reimport);
    }

    /// Updates the linked models `sources` from their files (or from
    /// `from`, for one source). Ignored while a job runs or with no project.
    pub fn update(&mut self, sources: Vec<String>, from: Option<PathBuf>) {
        if self.is_busy() || self.snapshot.is_none() || sources.is_empty() {
            return;
        }
        let name = from.as_deref().map_or_else(String::new, file_label);
        self.start_job(JobKind::Update, name, |cx| Request::Update {
            cx,
            sources,
            from,
        });
    }

    /// Reads which design the `.craftx` file `path` holds. Ignored while a
    /// job runs.
    pub fn read_link(&mut self, path: PathBuf) {
        if self.is_busy() {
            return;
        }
        let name = file_label(&path);
        self.start_job(JobKind::ReadLink, name, |cx| Request::ReadLink(cx, path));
    }

    /// Reads the drawing `path`, meant for the Sheet `sheet`, to show its
    /// size. The project stays as it is. Ignored while a job runs or with no
    /// project.
    pub fn look_at_drawing(&mut self, path: PathBuf, sheet: &str) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        let (name, sheet) = (file_label(&path), sheet.to_owned());
        self.start_job(JobKind::ReadDrawing, name, |cx| {
            Request::ReadDrawing(cx, path, sheet)
        });
    }

    /// Puts the drawing `path` in the middle of the Sheet `sheet`, with the
    /// unit of the file. Ignored while a job runs or with no project.
    pub fn place_artwork(&mut self, path: PathBuf, unit: Option<String>, sheet: &str) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        let (name, sheet) = (file_label(&path), sheet.to_owned());
        self.start_job(JobKind::PlaceArtwork, name, |cx| {
            Request::PlaceArtwork(cx, path, unit, sheet)
        });
    }

    /// Adds a Setup of `kind`, optionally based on Setup `based_on`, named
    /// "Setup N". Ignored while a job runs or with no project.
    pub fn add_setup(&mut self, kind: SetupKind, based_on: Option<&str>) {
        if self.is_busy() {
            return;
        }
        let Some(s) = self.snapshot.as_ref() else {
            return;
        };
        let name = unused_name(
            &tr("setup-name"),
            s.project.setups.len() + 1,
            s.project.setups.iter().map(|x| x.name.as_str()),
        );
        let based_on = based_on.map(str::to_owned);
        self.start_job(JobKind::AddSetup, name.clone(), |cx| Request::AddSetup {
            cx,
            kind,
            based_on,
            name,
        });
    }

    /// Adds a toolpath of type `kind` to Setup `setup`, named "Type N".
    /// Ignored while a job runs or with no project.
    pub fn add_toolpath(&mut self, setup: &str, kind: ToolpathTypeId) {
        self.add_toolpath_with(setup, kind, None);
    }

    /// [`Jobs::add_toolpath`] with a picked face or edge in it already:
    /// the field and the entity (#72).
    pub fn add_toolpath_with(
        &mut self,
        setup: &str,
        kind: ToolpathTypeId,
        pick: Option<(&'static str, Vec<Sel>)>,
    ) {
        if self.is_busy() {
            return;
        }
        let Some(s) = self.snapshot.as_ref() else {
            return;
        };
        let label = tr(&format!("toolpath-type-{}", kind.as_str()));
        let all = || s.project.setups.iter().flat_map(|x| x.toolpaths.iter());
        let same = all().filter(|t| t.kind() == kind).count();
        let name = unused_name(&label, same + 1, all().map(|t| t.name.as_str()));
        let setup = setup.to_owned();
        self.start_job(JobKind::AddToolpath, name.clone(), |cx| {
            Request::AddToolpath {
                cx,
                setup,
                kind,
                name,
                pick,
            }
        });
    }

    /// Copies toolpath `id` to just after itself, as "name copy". Ignored
    /// while a job runs or with no project.
    pub fn duplicate_toolpath(&mut self, id: &str) {
        if self.is_busy() {
            return;
        }
        let Some((_, t)) = self.snapshot.as_ref().and_then(|s| s.project.toolpath(id)) else {
            return;
        };
        let name = tr_args("name-copy", &[("name", &t.name)]);
        let toolpath = id.to_owned();
        self.start_job(JobKind::Duplicate, name.clone(), |cx| Request::Duplicate {
            cx,
            toolpath,
            name,
        });
    }

    /// Copies Setup `id` to just after itself, as "name copy", numbered
    /// if a Setup already has that name. Ignored while a job runs or with
    /// no project.
    pub fn duplicate_setup(&mut self, id: &str) {
        if self.is_busy() {
            return;
        }
        let Some(project) = self.snapshot.as_ref().map(|s| &s.project) else {
            return;
        };
        let Some(s) = project.setup(id) else {
            return;
        };
        let of = if s.name.is_empty() { &s.id } else { &s.name };
        let base = tr_args("name-copy", &[("name", of)]);
        let mut name = base.clone();
        let mut n = 2;
        while project.setups.iter().any(|s| s.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        let setup = id.to_owned();
        self.start_job(JobKind::Duplicate, name.clone(), |cx| {
            Request::DuplicateSetup { cx, setup, name }
        });
    }

    /// Makes a new Setup (`setup` is `None`) or a new toolpath in Setup
    /// `setup` from template `reference` (an id with its version, from the
    /// template list), named `name`: one undo step. Ignored while a job
    /// runs or with no project.
    pub fn apply_template(&mut self, reference: &str, setup: Option<&str>, name: &str) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        let (template, setup, name) = (
            reference.to_owned(),
            setup.map(str::to_owned),
            name.to_owned(),
        );
        self.start_job(JobKind::ApplyTemplate, name.clone(), |cx| {
            Request::ApplyTemplate {
                cx,
                template,
                setup,
                name,
            }
        });
    }

    /// Writes `from` as a template named `name` in the folder `to`. The
    /// worker does it, after every edit made so far (#154). Ignored while a
    /// job runs or with no project.
    pub fn save_template(&mut self, from: TemplateFrom, name: &str, to: Destination) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        self.template = None;
        let name = name.trim().to_owned();
        self.start_job(JobKind::SaveTemplate, name.clone(), |cx| {
            Request::SaveTemplate { cx, from, name, to }
        });
    }

    /// Undoes the last edit. Ignored while a job runs or when there is
    /// nothing to undo.
    pub fn undo(&mut self) {
        if self.is_busy() || !self.snapshot.as_ref().is_some_and(|s| s.can_undo) {
            return;
        }
        self.start_job(JobKind::Undo, String::new(), Request::Undo);
    }

    /// Redoes the last undone edit. Ignored while a job runs or when there
    /// is nothing to redo.
    pub fn redo(&mut self) {
        if self.is_busy() || !self.snapshot.as_ref().is_some_and(|s| s.can_redo) {
            return;
        }
        self.start_job(JobKind::Redo, String::new(), Request::Redo);
    }

    /// Goes `steps` steps back (negative) or forward through the undo
    /// history, as one job. Ignored while a job runs, or when the history
    /// does not reach that far.
    pub fn travel(&mut self, steps: isize) {
        // The window's list names the step: the history may have moved on.
        let n = steps.unsigned_abs();
        let to = self.snapshot.as_ref().and_then(|s| {
            let step = |id, after| HistoryStep { id, after };
            let last = n.checked_sub(1)?;
            if steps > 0 {
                return Some(step(*s.redo_ids.get(last)?, true));
            }
            // Back to just after the step that is then the last done; with
            // none left, to before the first.
            match s.undo_ids.get(n) {
                Some(id) => Some(step(*id, true)),
                None => Some(step(*s.undo_ids.get(last)?, false)),
            }
        });
        let Some(to) = to.filter(|_| !self.is_busy()) else {
            return;
        };
        let kind = if steps < 0 {
            JobKind::Undo
        } else {
            JobKind::Redo
        };
        self.start_job(kind, String::new(), |cx| Request::Travel(cx, to));
    }

    /// Starts a calculation. Ignored while a job runs or with no project.
    pub fn calculate(&mut self, targets: CalcTargets) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        self.start_apart(JobKind::Calculate, String::new(), |cx| {
            Request::Calculate(cx, targets)
        });
    }

    /// Starts posting. Ignored while a job runs or with no project.
    pub fn post(&mut self, req: PostRequest) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        // Shown until the worker says which post it uses.
        let shown = self.snapshot.as_ref().and_then(|s| s.post.as_ref());
        let subject = req
            .post
            .clone()
            .or_else(|| shown.map(|p| p.reference.clone()))
            .unwrap_or_default();
        self.start_apart(JobKind::Post, subject, |cx| Request::Post(cx, req));
    }

    /// Writes `program` to `files`, one for each of its files, and then
    /// deletes the files `old` of an earlier program, as the user chose
    /// (#182). Ignored while a job runs.
    pub fn write_program(&mut self, program: Program, files: Vec<PathBuf>, old: Vec<PathBuf>) {
        if self.is_busy() {
            return;
        }
        let subject = program.post.clone();
        self.start_job(JobKind::Post, subject, |cx| {
            Request::WriteProgram(cx, Box::new(program), files, old)
        });
    }

    /// The user chose no place for the program.
    pub fn post_cancelled(&mut self) {
        self.last = Some((JobKind::Post, Outcome::Cancelled));
    }

    /// Starts simulating a Setup. Ignored while a job runs or with no
    /// project.
    pub fn simulate(&mut self, setup: &str) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        let setup = setup.to_owned();
        self.start_apart(JobKind::Simulate, setup.clone(), |cx| {
            Request::Simulate(cx, setup)
        });
    }

    /// Puts the simulated halves of an inlay together ([`Snapshot::fits`]).
    /// Ignored while a job runs or with no project.
    pub fn fit(&mut self, inlay: &str) {
        if self.is_busy() || self.snapshot.is_none() {
            return;
        }
        let inlay = inlay.to_owned();
        self.start_apart(JobKind::Fit, inlay.clone(), |cx| Request::Fit(cx, inlay));
    }

    /// Asks for the stock of `setup` at time `t`.
    pub fn scrub(&mut self, setup: &str, t: f64) {
        self.scrubbing += 1;
        let _ = self.tx.send(Request::Scrub {
            setup: setup.to_owned(),
            t,
        });
    }

    /// Sends an edit. Behind a job that does not run apart it waits for its
    /// turn, and counts as an unsaved change ([`Jobs::unsaved`]). It is refused
    /// while another project opens: it was made for the one that is being left.
    pub fn edit(&mut self, e: Edit) {
        let changes = e.changes_project();
        if changes {
            self.refused = None;
            let replaced = |r: &Running| matches!(r.kind, JobKind::Open | JobKind::New);
            if self.running.as_ref().is_some_and(replaced) {
                self.refused = Some(tr("change-other-project"));
                return;
            }
        }
        // Counted, so that a test sees what was sent after its `sync`.
        #[cfg(test)]
        {
            self.next += 1;
        }
        self.edits += 1;
        self.waiting.push_back((self.edits, changes));
        if changes && let (Some(k), Some(s)) = (&self.keeper, &self.snapshot) {
            k.keep(s, self.edits, &e);
        }
        let _ = self.tx.send(Request::Edit(self.edits, e));
    }

    /// Asks the worker to say when it has done everything sent so far, for
    /// the window tests: an edit is not a job, and a job's snapshot comes
    /// before its end. The number [`Jobs::synced`] then reaches.
    #[cfg(test)]
    pub(crate) fn sync(&mut self) -> u64 {
        self.next += 1;
        let n = self.next;
        if self.tx.send(Request::Sync(n)).is_err() {
            self.synced = n;
        }
        n
    }

    /// Keeps the worker from what is sent from now on until the returned
    /// sender is dropped, so that a test makes several edits from the same
    /// snapshot, as a user does during a long calculation.
    #[cfg(test)]
    pub(crate) fn hold(&mut self) -> Sender<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = self
            .tx
            .send(Request::Hold(Arc::new(std::sync::Mutex::new(rx))));
        tx
    }

    /// Whether anything but a scrub was sent after the [`Jobs::sync`] that
    /// returned `n`.
    #[cfg(test)]
    pub(crate) fn sent_since(&self, n: u64) -> bool {
        self.next > n
    }

    /// Keeps every thread of the next job that runs apart until the returned
    /// sender is dropped, whatever the job is asked: a toolpath that never
    /// looks for a cancel. `true` sent makes that job panic then.
    #[cfg(test)]
    pub(crate) fn stick(&mut self) -> Sender<bool> {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = self
            .tx
            .send(Request::Stick(Arc::new(std::sync::Mutex::new(rx))));
        tx
    }

    /// Asks the running job to stop at its next check. One that runs apart
    /// and has not stopped after [`Jobs::grace`] is then dropped.
    pub fn cancel(&self) {
        if let Some(r) = &self.running {
            r.cx.cancel.cancel();
        }
    }

    /// How long until the running job is to be dropped, once it was asked to
    /// stop.
    fn drops_in(&self) -> Option<Duration> {
        let r = self.running.as_ref().filter(|r| r.apart)?;
        Some(self.grace.saturating_sub(r.cx.cancel.asked_for()?))
    }

    /// Drops the job that did not stop in time. Returns whether it did.
    fn give_up(&mut self) -> bool {
        if self.drops_in() != Some(Duration::ZERO) {
            return false;
        }
        // Not while the worker takes its result: then it has stopped.
        let Some(r) = self.running.take_if(|r| r.cx.cancel.drop_job()) else {
            return false;
        };
        let _ = self.tx.send(Request::Abandon(r.cx.id));
        self.finished += 1;
        self.last = Some((r.kind, Outcome::Abandoned));
        true
    }

    /// Applies every waiting event. Returns `true` if anything changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.rx.try_recv() {
                // Not a change to anything shown.
                #[cfg(test)]
                Ok(Event::Synced(n)) => self.synced = n,
                #[cfg(test)]
                Ok(Event::Discarded) => self.discarded += 1,
                Ok(e) => {
                    changed = true;
                    self.apply(e);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if let Some(r) = self.running.take() {
                        let msg = Diagnostic::error("app.worker.stopped", "the worker stopped");
                        self.last = Some((r.kind, Outcome::Failed(vec![msg])));
                        changed = true;
                    }
                    break;
                }
            }
        }
        changed | self.give_up()
    }

    fn apply(&mut self, e: Event) {
        match e {
            #[cfg(test)]
            Event::Synced(n) => self.synced = n,
            #[cfg(test)]
            Event::Discarded => self.discarded += 1,
            Event::Step { job, toolpath } => {
                if let Some(r) = self.running.as_mut().filter(|r| r.cx.id == job) {
                    r.toolpath = Some(toolpath);
                }
            }
            Event::Posting { job, post } => {
                if let Some(r) = self.running.as_mut().filter(|r| r.cx.id == job) {
                    r.subject = post;
                }
            }
            Event::Snapshot(s) => self.snapshot = Some(s),
            Event::Edited(n) => {
                self.waiting.retain(|(w, _)| *w > n);
                // Later snapshots repeat the error; this one has it first.
                let made = self.snapshot.as_ref().filter(|s| s.edits == n);
                if let Some(e) = made.and_then(|s| s.edit_error.as_ref()) {
                    self.refused = Some(e.clone());
                }
            }
            Event::Frame(f) => {
                self.scrubbing = self.scrubbing.saturating_sub(f.requests);
                self.frame = Some(f);
            }
            Event::Finished { job, outcome } if self.saving == Some(job) => {
                self.saving = None;
                self.saved_meanwhile = Some(outcome);
            }
            Event::Finished { job, outcome } => {
                // A save that another one followed says nothing any more.
                if self.running.as_ref().is_none_or(|r| r.cx.id != job) {
                    return;
                }
                match &outcome {
                    Outcome::SetupAdded { id, .. } | Outcome::SetupDuplicated { id, .. } => {
                        self.created = Some(Created::Setup(id.clone()));
                    }
                    Outcome::ToolpathAdded { id, .. } => {
                        self.created = Some(Created::Toolpath(id.clone()));
                    }
                    Outcome::Updated { reports } | Outcome::Reimported { reports } => {
                        self.updated = Some(reports.clone());
                    }
                    Outcome::TemplateSaved { made, .. } => {
                        self.template = Some(Ok(made.clone()));
                    }
                    Outcome::TemplateRefused(why) => self.template = Some(Err(why.clone())),
                    Outcome::LinkRead(l) => self.link_read = Some(l.clone()),
                    Outcome::DrawingRead(d) => self.drawing = Some(d.clone()),
                    Outcome::ArtworkPlaced { id, sheet, .. } => {
                        self.created = Some(Created::Artwork {
                            id: id.clone(),
                            sheet: sheet.clone(),
                        });
                    }
                    Outcome::Programmed(p) => self.program = Some((**p).clone()),
                    Outcome::Stale => self.stale_program = true,
                    Outcome::RecoveryOffered(o) => self.recovery = Some(o.clone()),
                    Outcome::LockOffered(o) => self.locked = Some(o.clone()),
                    _ => {}
                }
                self.finished += 1;
                if let Some(r) = self.running.take_if(|r| r.cx.id == job) {
                    self.last = Some((r.kind, outcome));
                }
            }
        }
    }

    /// Waits (blocking) for one event and applies it, or for the time to drop
    /// the running job. `false` when the worker has stopped.
    pub fn wait_event(&mut self) -> bool {
        loop {
            if self.give_up() {
                return true;
            }
            let got = match self.drops_in() {
                Some(left) => self.rx.recv_timeout(left),
                None => self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match got {
                Ok(e) => {
                    self.apply(e);
                    return true;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.running = None;
                    return false;
                }
            }
        }
    }

    /// Waits (blocking) until the running job finishes, for tests and
    /// scripts. Returns its outcome.
    pub fn wait(&mut self) -> Option<Outcome> {
        while self.running.is_some() {
            if !self.wait_event() {
                return None;
            }
        }
        self.last.as_ref().map(|(_, o)| o.clone())
    }

    /// Waits for the next snapshot (after an edit, in tests).
    pub fn wait_snapshot(&mut self) -> Option<Arc<Snapshot>> {
        let rev = self.snapshot.as_ref().map(|s| s.revision);
        while self.snapshot.as_ref().map(|s| s.revision) == rev {
            if !self.wait_event() {
                return None;
            }
        }
        self.snapshot.clone()
    }
}

fn file_label(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// "`prefix` n", with n raised until no name in `taken` is the same.
fn unused_name<'a>(
    prefix: &str,
    first: usize,
    taken: impl Iterator<Item = &'a str> + Clone,
) -> String {
    (first..)
        .map(|n| tr_args("name-numbered", &[("name", prefix), ("n", &n.to_string())]))
        .find(|c| !taken.clone().any(|t| t == c))
        .unwrap_or_default()
}
