// SPDX-License-Identifier: MIT OR Apache-2.0

//! The session adapter: the only module that calls `fluut-core`.
//!
//! A worker thread owns the `fluut_core::Session` and runs every request:
//! open, edit, calculate, post, simulate and scrub. After each step it sends
//! the UI a fresh [`Snapshot`] (D01 §3.1: snapshots, not locks). Scrub
//! requests that queue up while the worker is busy are served once, at the
//! latest time asked for.
//!
//! A calculation, simulation, fit or post runs [`apart`], on a copy of the
//! project, and the worker takes in what it works out. Edits and saves are
//! made meanwhile. What a job that the window dropped works out is thrown away
//! (#266).
//!
//! `fluut-core` has no job ids, so this module adds them around its API: a
//! calculation runs one toolpath at a time and checks the cancel token between
//! toolpaths.

mod apart;

use crate::jobs::{
    Edit, Event, HistoryStep, JobCx, LockChoice, LockOffer, Outcome, PostRequest, Program,
    Progress, Recovery, RecoveryOffer, Request,
};
use crate::plane::Plane;
use crate::posts::LibraryPosts;
use crate::scene::{SetupScene, SnapPoint, ToolpathLines, snap_points};
use crate::text::tr;
use crate::vm::height_pick::{PickSource, Shared};
use crate::vm::machines::Destination;
use crate::vm::templates;
use apart::{End, News, NewsChannel, Stock, Tell, Work};
use fluut_cam::geometry::SetupBody;
use fluut_cam::geometry::SetupGeometry;
use fluut_core::artwork::{Lying, Summary, summary};
use fluut_core::builtins::{BuiltinFile, Builtins};
use fluut_core::fluut_sim::{Check, Monitor, Player, Step, StockMesh};
use fluut_core::lock::{Probe, ProjectLock};
use fluut_core::ops::{MachineChoice, TemplateTarget};
// The machine's speed and feed checks (`validate` with its limits).
use fluut_core::session::{INLAY_CHECKS, MACHINE_CHECKS, PROGRAM_CHECKS};
use fluut_core::{
    Divided, JobReport, JobState, NodeId, OpenOptions, Session, SetupFrame, tied_rows,
};
use fluut_core::{InlayFit, SimResult, SimSettings};
use fluut_geom::{Aabb3, Affine, Point3};
use fluut_model::PValue;
use fluut_model::params::HeightSpec;
use fluut_model::project::{DisplayUnit, Project, StockSpec};
use fluut_model::project::{Half, Inlay, SetupKind, Toolpath, half_id, half_of, plan_id};
use fluut_model::resolve::HeightEnv;
use fluut_model::setup::{ResolvedSetup, resolve_all};
use fluut_model::tools::{Tool, ToolStore};
use fluut_model::validate::{MachineLimits, ValidateCx, validate};
use fluut_model::{Diagnostic, Params, Severity};
use fluut_path::{PathStats, ToolpathResult};
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// How long the worker waits for a request before it writes the journal out.
const JOURNAL_IDLE: Duration = Duration::from_secs(1);

/// Toolpath state shown in the browser (S 08 §8.6). "Calculating" is not
/// here: the UI takes it from the running job.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ToolpathStatus {
    NotCalculated,
    Done,
    /// Done, with warnings.
    Warning,
    /// Calculated earlier; its inputs have changed since.
    Stale,
    /// Cannot be calculated: a validation or calculation error.
    Error,
    Disabled,
    /// A named pick is no longer in the model (spec 03 §3.5 item 4):
    /// calculation and posting refuse it until it is picked again.
    Broken,
}

/// A linked model as the Model panel shows it (spec 02 §2.6.4).
#[derive(Clone, PartialEq, Debug)]
pub struct LinkView {
    /// The geometry source id.
    pub source: String,
    /// The file, as the project names it.
    pub path: String,
    pub source_id: String,
    /// The revision the project holds.
    pub revision: String,
    /// The app that wrote the file, and its version.
    pub app: Option<String>,
    pub app_version: Option<String>,
    /// When the file was written.
    pub saved: Option<std::time::SystemTime>,
    /// The design's parameters: name, value and unit, read only.
    pub params: Vec<(String, String, Option<String>)>,
    pub material: Option<String>,
    pub part_number: Option<String>,
}

/// What a fit is worked out from: an inlay and the simulations of the Sheets
/// of its pocket and its plug.
#[derive(Debug)]
struct FitOf(Inlay, [Arc<SimResult>; 2]);

impl FitOf {
    fn same(&self, o: &FitOf) -> bool {
        self.0 == o.0 && (self.1.iter().zip(&o.1)).all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

/// `None` when a half has no current simulation; `sim` gives that of a Setup.
fn fit_of(i: &Inlay, sim: impl Fn(&str) -> Option<Arc<SimResult>>) -> Option<FitOf> {
    let of = |h: Half| sim(i.half(h).setup.as_ref()?);
    Some(FitOf(i.clone(), [of(Half::Pocket)?, of(Half::Plug)?]))
}

pub type FitResult = Result<Arc<InlayFit>, Vec<Diagnostic>>;

/// The document and its results as of one moment. Immutable; the worker
/// sends a new one after every change.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// Increases with every snapshot of a session.
    pub revision: u64,
    pub path: PathBuf,
    pub project: Project,
    /// The toolpaths that a toolpath with a list of tools is calculated as,
    /// one for each tool, by its id ([`fluut_core::Divided`], D19 §4.2). They
    /// are not in the project, so no edit names them. The maps by toolpath
    /// id below have them too, and [`Snapshot::calculated_as`] gives them.
    pub parts: BTreeMap<String, Vec<Toolpath>>,
    /// All that is calculated for a Setup, by its id, in machining order:
    /// [`Snapshot::runs`].
    runs: BTreeMap<String, Vec<Toolpath>>,
    pub tools: ToolStore,
    /// The machines the project can be on.
    pub machines: Vec<MachineChoice>,
    /// Every machine definition of the library, built-in and the
    /// project's own, with where it came from (the Machines window).
    pub machine_defs: Vec<fluut_model::library::Entry>,
    /// Every post definition of the library (the Posts window), with where
    /// it came from.
    pub post_defs: Vec<fluut_model::library::Entry>,
    /// The templates of every layer, one per id (the Templates window).
    pub templates: Vec<fluut_model::template::TemplateInfo>,
    /// Every tool library with its layer and file, lowest layer first (the
    /// Tools window).
    pub tool_entries: Vec<fluut_model::library::ToolEntry>,
    /// The posts Post can use: the built-in ones and the project's own.
    pub posts: Vec<crate::posts::PostChoice>,
    /// [`LibraryPosts::loaded`] so far: what a test counts (#123).
    pub posts_loaded: usize,
    /// The post the programs are written with (#69): the one chosen in the
    /// project, else the machine's. `None` when the machine names none.
    pub post: Option<fluut_core::PostInUse>,
    /// The machine's own post, `id@major`.
    pub machine_post: Option<String>,
    /// Load findings and Setup frame errors.
    pub warnings: Vec<Diagnostic>,
    /// Per Setup id: what is not sure about its model
    /// ([`Session::setup_notes`]).
    pub setup_notes: BTreeMap<String, Vec<Diagnostic>>,
    pub status: BTreeMap<String, ToolpathStatus>,
    /// Per toolpath: validation, plus the calculation's diagnostics when its
    /// result is current.
    pub diagnostics: BTreeMap<String, Vec<Diagnostic>>,
    pub stats: BTreeMap<String, PathStats>,
    /// Per Setup id, in its work frame.
    pub scenes: BTreeMap<String, Arc<SetupScene>>,
    /// Every artwork of the project in short, by id. Not the ones whose file
    /// is not loaded.
    pub artwork: BTreeMap<String, Arc<Summary>>,
    /// Per Sheet: its artwork where it lies, the hidden too, and the plugs of
    /// inlays, `i1~plug`.
    pub lying: BTreeMap<String, Vec<Arc<Lying>>>,
    /// Every body of the model, in the model frame: what picking whole
    /// bodies shows. `None` while no geometry is imported.
    pub all_bodies: Option<Arc<SetupScene>>,
    /// Per toolpath id, for current results only.
    pub paths: BTreeMap<String, Arc<ToolpathLines>>,
    /// The last result of each toolpath that is stale or broken, to draw
    /// dimmed (S 08 §8.6). For looking at only: it no longer fits the
    /// project, so it has no time, no lengths and no part in a simulation.
    pub stale_paths: BTreeMap<String, Arc<ToolpathLines>>,
    /// Why the last edit was refused, if it was.
    pub edit_error: Option<String>,
    /// The number of the last edit that was made or refused.
    pub edits: u64,
    /// Where the edits after that one are written down, while the project
    /// has a journal (#154).
    pub waiting: Option<fluut_model::journal::Waiting>,
    /// Estimated machining time per toolpath with a current result, s.
    pub times: BTreeMap<String, f64>,
    /// [`Session::times_worked_out`] so far: what a test counts (#123).
    pub times_worked: usize,
    /// Current simulations, by Setup id.
    pub sims: BTreeMap<String, Arc<SimView>>,
    /// The two halves of an inlay put together, by its id, or what is wrong
    /// (D19 §7.1): those that [`crate::jobs::Jobs::fit`] was asked for, until
    /// the inlay or a simulation changes.
    pub fits: BTreeMap<String, FitResult>,
    /// The project differs from its file (the title shows `*`).
    pub dirty: bool,
    /// Opened read-only: another FluutCAM has the project open, so Save
    /// is Save as (spec 01 §1.9).
    pub read_only: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The label of the edit that undo would undo.
    pub undo_label: Option<String>,
    /// The undo steps, the newest first, and the redo steps, the next first
    /// (the history list, #112).
    pub undo_labels: Vec<String>,
    pub redo_labels: Vec<String>,
    /// What names each of those steps, in the same order.
    pub undo_ids: Vec<u64>,
    pub redo_ids: Vec<u64>,
    /// The linked models, for the Model panel.
    pub links: Vec<LinkView>,
    /// The linked models' files and the hashes the project holds, for
    /// change detection.
    pub linked_files: Vec<fluut_core::watch::LinkedFile>,
    /// The definitions that FluutCAM ships, with the state of their files in
    /// the user folder (#226); empty without a user folder.
    pub built_in_files: Arc<Vec<BuiltinFile>>,
    /// Those files with their hashes as read, for the window's watch.
    pub built_in_watched: Vec<fluut_core::watch::LinkedFile>,
    /// Per toolpath: its named picks that are no longer in the model.
    pub broken: BTreeMap<String, Vec<fluut_core::BrokenPick>>,
    /// Per toolpath and Setup: its own picks that may mean something else
    /// since the model file changed (#178).
    pub unproven: BTreeMap<String, Vec<fluut_core::UnprovenPicks>>,
    /// Per toolpath: the Z in its Setup of each height that is tied to the
    /// model, by field. Not one that has none, or that is not proven.
    pub tied: BTreeMap<String, BTreeMap<String, f64>>,
    /// Per toolpath: what each height comes to, by field. Not one that
    /// depends on the selection, on a lost pick or on a Sheet.
    pub heights: BTreeMap<String, BTreeMap<String, f64>>,
    /// Per Setup whose heights can be picked on the model.
    pub pick_sources: BTreeMap<String, Shared>,
    /// The project's machine clamps its rotary axis after an index move.
    pub rotary_clamp: bool,
}

/// The directions in W of the model's +X, +Y and +Z.
fn model_axes_of(fr: &SetupFrame) -> [[f32; 3]; 3] {
    let m = fr.to_work.matrix();
    [m.x_axis, m.y_axis, m.z_axis].map(|v| v.normalize_or_zero().as_vec3().to_array())
}

/// The model points of a Setup's frame the work zero snaps to, with their
/// place in W and in the model frame M.
fn snap_points_of(fr: &SetupFrame) -> Vec<SnapPoint> {
    use glam::DVec3;
    let origin = fr.to_work.apply_point(Point3::new(0.0, 0.0, 0.0));
    let origin = DVec3::new(origin.x(), origin.y(), origin.z());
    let back = fr.to_work.matrix().inverse();
    snap_points(&fr.geometry)
        .into_iter()
        .map(|w| {
            let m = back * (DVec3::from(w) - origin);
            SnapPoint {
                at: w.map(|v| v as f32),
                model: m.into(),
                axis_x: w[0] + fr.zero_x.unwrap_or(0.0),
            }
        })
        .collect()
}

/// What each height of `t` comes to, as the calculation resolves it.
/// `tied` has the Z of each row that is tied to the model. A row that depends
/// on the selection or on a pick without a Z has none.
fn height_values(
    t: &Toolpath,
    tool: &Tool,
    material: Option<&str>,
    env: &HeightEnv,
    tied: Option<&BTreeMap<String, f64>>,
) -> BTreeMap<String, f64> {
    let mut rows = fluut_model::resolve::resolve(&t.params, tool, material).heights;
    let mut env = HeightEnv {
        // Not a number: every row that depends on it comes to none.
        selection: Some((f64::NAN, f64::NAN)),
        ..env.clone()
    };
    let mut picked = BTreeMap::new();
    for (field, h) in [
        ("heights.clearance", &mut rows.clearance),
        ("heights.retract", &mut rows.retract),
        ("heights.feed", &mut rows.feed),
        ("heights.top", &mut rows.top),
        ("heights.bottom", &mut rows.bottom),
    ] {
        let Some(pick) = h.pick() else {
            continue;
        };
        match tied.and_then(|z| z.get(field)) {
            Some(z) => {
                picked.insert(pick.clone(), *z);
            }
            None => *h = HeightSpec::new("selection", 0.0),
        }
    }
    env.picked = Arc::new(picked);
    let Ok(z) = rows.resolve(&env) else {
        return BTreeMap::new();
    };
    [
        ("heights.clearance", z.clearance),
        ("heights.retract", z.retract),
        ("heights.feed", z.feed),
        ("heights.top", z.top),
        ("heights.bottom", z.bottom),
    ]
    .into_iter()
    .filter(|(field, z)| z.is_finite() && Params::meta(t.kind(), field).is_some())
    .map(|(field, z)| (field.to_owned(), z))
    .collect()
}

/// The id under which `Snapshot::scenes` holds the model alone (all bodies
/// in the model frame) while the project has no Setup.
pub const MODEL_SCENE: &str = "";

/// A toolpath on the simulation timeline (D13 §7).
#[derive(Clone, PartialEq, Debug)]
pub struct ClipView {
    pub toolpath: String,
    pub name: String,
    /// Program times, s.
    pub start: f64,
    pub end: f64,
}

/// A verification finding, in the Setup's work frame.
#[derive(Clone, PartialEq, Debug)]
pub struct FindingView {
    pub check: Check,
    pub toolpath: String,
    pub name: String,
    pub segment: usize,
    pub position: [f32; 3],
    /// Gouge depth, mm.
    pub depth: f64,
}

/// What a simulation reports besides its findings (#152): a fixture in the
/// tool's way, a face that was not checked.
#[derive(Clone, PartialEq, Debug)]
pub struct SimNoteView {
    /// Its Setup, and its toolpath when it is on one.
    pub place: String,
    pub diagnostic: Diagnostic,
    /// Where to look, in the Setup's work frame, where that is known.
    pub position: Option<[f32; 3]>,
}

/// What the UI shows of a Setup's simulation.
#[derive(Clone, Debug)]
pub struct SimView {
    pub setup: String,
    pub res: f64,
    pub duration: f64,
    pub clips: Vec<ClipView>,
    pub findings: Vec<FindingView>,
    pub notes: Vec<SimNoteView>,
    /// Rest material on the part, mm³, and its thickest point, mm.
    pub rest: Option<(f64, f64)>,
    result: Arc<SimResult>,
}

impl SimView {
    /// `project` is the divided one: the simulation has the parts.
    fn new(r: Arc<SimResult>, project: &Project) -> SimView {
        let name = |id: &str| {
            project
                .toolpath(id)
                .map_or_else(|| id.to_owned(), |(_, t)| t.name.clone())
        };
        let sim = &r.sim;
        SimView {
            setup: r.setup.clone(),
            res: sim.res,
            duration: sim.duration(),
            clips: sim
                .toolpaths
                .iter()
                .map(|c| ClipView {
                    toolpath: c.id.clone(),
                    name: name(&c.id),
                    start: c.start,
                    end: c.end,
                })
                .collect(),
            findings: sim
                .findings
                .iter()
                .map(|f| {
                    let id = &sim.toolpaths[f.toolpath].id;
                    FindingView {
                        check: f.check,
                        toolpath: id.clone(),
                        name: name(id),
                        segment: f.segment,
                        position: f.position.as_vec3().to_array(),
                        depth: f.depth,
                    }
                })
                .collect(),
            notes: r
                .notes
                .iter()
                .map(|n| SimNoteView {
                    place: n.diagnostic.place(project).unwrap_or_else(|| {
                        let name = project.setup(&r.setup).map(|s| s.name.trim());
                        let name = name.filter(|n| !n.is_empty()).unwrap_or(&r.setup);
                        format!("Setup \"{name}\"")
                    }),
                    diagnostic: n.diagnostic.clone(),
                    position: n.place.map(|p| p.map(|v| v as f32)),
                })
                .collect(),
            rest: sim.rest.map(|x| (x.on_part, x.max)),
            result: r.clone(),
        }
    }

    /// The program time one move, pass or toolpath on from `t`, or back.
    /// A binary search: cheap enough for the UI thread.
    pub fn step(&self, t: f64, unit: Step, forward: bool) -> f64 {
        self.result.sim.step(t, unit, forward)
    }

    /// Whether the stock can be coloured by rest material.
    pub fn has_part(&self) -> bool {
        self.result.sim.has_part()
    }
}

/// The stock of a simulated Setup at one time, for the viewport.
#[derive(Clone, Debug)]
pub struct Frame {
    pub setup: String,
    pub t: f64,
    /// The stock mesh in blocks (`fluut_sim::MeshTiles`); `None` when the
    /// Setup has no current simulation. A block that did not change since
    /// the last frame is the same `Arc`.
    pub blocks: Option<Vec<Arc<StockMesh>>>,
    /// Blocks rebuilt for this frame.
    pub rebuilt: usize,
    /// The tool tip in the Setup's stock frame: on the toolpaths as drawn
    /// round the part (#45).
    pub tool: Option<[f32; 3]>,
    /// The tool tip in machine coordinates, on the toolpaths as the
    /// Machine axes view draws them. The same as `tool` but in rotary
    /// Setups.
    pub tool_machine: Option<[f32; 3]>,
    /// Scrub requests this frame answers.
    pub requests: usize,
}

impl Frame {
    /// Volume of the stock mesh, mm³ (for tests).
    pub fn volume(&self) -> f64 {
        self.blocks.iter().flatten().map(|b| b.volume()).sum()
    }
}

impl Snapshot {
    /// The id of the post in use, without its version; empty for none.
    pub fn post_id(&self) -> &str {
        self.post
            .as_ref()
            .and_then(|p| p.reference.split('@').next())
            .unwrap_or_default()
    }

    pub fn file_name(&self) -> String {
        file_name(&self.path)
    }

    pub fn status(&self, toolpath: &str) -> ToolpathStatus {
        self.status
            .get(toolpath)
            .copied()
            .unwrap_or(ToolpathStatus::NotCalculated)
    }

    pub fn diagnostics(&self, toolpath: &str) -> &[Diagnostic] {
        self.diagnostics.get(toolpath).map_or(&[], Vec::as_slice)
    }

    /// What `t` is calculated as: its parts, or itself.
    pub fn calculated_as<'a>(&'a self, t: &'a Toolpath) -> &'a [Toolpath] {
        self.parts
            .get(&t.id)
            .map_or(std::slice::from_ref(t), Vec::as_slice)
    }

    /// The toolpath `id`: of the project, or a part of one.
    pub fn toolpath(&self, id: &str) -> Option<&Toolpath> {
        let parts = || self.runs.values().flatten().find(|t| t.id == id);
        (self.project.toolpath(id).map(|(_, t)| t)).or_else(parts)
    }

    /// The ids of the toolpaths of `setup` in the project, and of those that
    /// inlays have on it.
    pub fn ids_on(&self, setup: &str) -> Vec<String> {
        let own = self.project.setup(setup).into_iter();
        let own = own.flat_map(|s| s.toolpaths.iter());
        let inlays = self.runs(setup).iter();
        own.chain(inlays.filter(|t| half_of(&t.id).is_some()))
            .map(|t| t.id.clone())
            .collect()
    }

    /// What is calculated for the Setup `setup`, in machining order: its
    /// toolpaths, one with a list of tools as its parts, and the toolpaths
    /// of the halves of inlays on it, which have no toolpath in the project
    /// (#147).
    pub fn runs(&self, setup: &str) -> &[Toolpath] {
        self.runs.get(setup).map_or(&[], Vec::as_slice)
    }

    /// What the view draws of a toolpath, and whether it is out of date.
    pub fn drawn(&self, toolpath: &str) -> Option<(&Arc<ToolpathLines>, bool)> {
        let stale = || self.stale_paths.get(toolpath).map(|p| (p, true));
        self.paths.get(toolpath).map(|p| (p, false)).or_else(stale)
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Starts the worker thread. With `persist`, a project is journalled, its
/// results are kept in its result cache, and it is locked while open
/// (issues #65, #66); tests that open the sample projects in place do
/// without.
pub(crate) fn spawn(
    wake: Box<dyn Fn() + Send>,
    persist: bool,
    user_dir: Option<PathBuf>,
) -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = channel();
    let (ev_tx, ev_rx) = channel();
    // For the jobs that run apart, to say there is news.
    let requests = req_tx.clone();
    std::thread::Builder::new()
        .name("fluut-session".into())
        .spawn(move || {
            let (news_tx, news_rx) = channel();
            // Before the first project reads them (D06 §4.1a).
            if let Some(u) = &user_dir {
                Builtins::in_user_dir(u).start();
            }
            let mut w = Worker {
                tx: ev_tx,
                wake,
                state: None,
                last: None,
                revision: 0,
                edits: 0,
                persist,
                user_dir,
                clock: std::time::Instant::now(),
                requests,
                news: (news_tx, news_rx),
                current: None,
                pool: None,
                #[cfg(test)]
                stick: None,
                #[cfg(test)]
                syncs: Vec::new(),
            };
            let mut pending = VecDeque::new();
            loop {
                let r = match pending.pop_front() {
                    Some(r) => r,
                    // An idle second writes the journal out (D06 §7.3).
                    None => match req_rx.recv_timeout(JOURNAL_IDLE) {
                        Ok(r) => r,
                        Err(RecvTimeoutError::Timeout) => {
                            w.sync_journal(false);
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => {
                            w.sync_journal(true);
                            break;
                        }
                    },
                };
                // The window has closed.
                if let Request::Quit = r {
                    w.sync_journal(true);
                    break;
                }
                let Request::Scrub { .. } = r else {
                    w.run(r);
                    w.sync_journal(false);
                    continue;
                };
                // Serve only the latest of the scrubs that have queued up.
                let (mut latest, mut n) = (r, 1);
                while let Ok(x) = req_rx.try_recv() {
                    if let Request::Scrub { .. } = x {
                        latest = x;
                        n += 1;
                    } else {
                        pending.push_back(x);
                    }
                }
                if let Request::Scrub { setup, t } = latest {
                    w.scrub(&setup, t, n);
                }
            }
            // The project goes before the event channel, so a window that
            // waits for the channel to close finds its lock released.
            drop(w.state.take());
        })
        .expect("cannot start the session thread");
    (req_tx, ev_rx)
}

/// The last calculation report of a toolpath and the result hash it was for.
#[derive(Debug)]
struct Report {
    hash: String,
    report: JobReport,
}

#[derive(Debug)]
struct State {
    session: Session,
    path: PathBuf,
    reports: BTreeMap<String, Report>,
    lines: BTreeMap<String, (Arc<ToolpathResult>, Arc<ToolpathLines>)>,
    /// Scenes by Setup id, with the Setup node hash they were built for.
    scenes: BTreeMap<String, (String, Arc<SetupScene>)>,
    /// The model alone, with the key of the sources it was built for.
    model_scene: Option<(String, Arc<SetupScene>)>,
    /// The artwork in short, with the key of what each was made from.
    artwork: BTreeMap<String, (String, Arc<Summary>)>,
    frame_errors: BTreeMap<String, Diagnostic>,
    /// Model to work frame of each scene that has a frame.
    to_work: BTreeMap<String, Affine>,
    /// The references of the heights of each such Setup.
    envs: BTreeMap<String, HeightEnv>,
    pick_sources: BTreeMap<String, Shared>,
    edit_error: Option<String>,
    sim_settings: SimSettings,
    /// The posts offered, kept while their definitions stay.
    posts: LibraryPosts,
    /// Views of the simulations, with the result they show.
    sim_views: BTreeMap<String, Arc<SimView>>,
    /// How the halves of inlays fit, with the inlay and the simulations that
    /// it was worked out from.
    fits: BTreeMap<String, (FitOf, FitResult)>,
    /// The stock shown per Setup, with the result it plays.
    players: BTreeMap<String, (Arc<SimResult>, Player)>,
    /// Where to show how far the scenes are, while a job waits for them.
    progress: Option<Arc<Progress>>,
}

struct Worker {
    tx: Sender<Event>,
    wake: Box<dyn Fn() + Send>,
    state: Option<State>,
    /// The snapshot last sent: the project as it is, for [`Edit::Change`].
    last: Option<Arc<Snapshot>>,
    revision: u64,
    /// The number of the last edit.
    edits: u64,
    /// Whether edits are journalled (issue #65), results cached and the
    /// project locked (issue #66).
    persist: bool,
    /// The user folder every project opens with (D06 §4.1).
    user_dir: Option<PathBuf>,
    /// Zero of the journal's clock.
    clock: std::time::Instant,
    /// The worker's own request channel, for the jobs to wake it.
    requests: Sender<Request>,
    /// What the jobs that run apart tell.
    news: NewsChannel,
    /// The job that runs apart, until it ends or is dropped.
    current: Option<JobCx>,
    /// The threads the jobs calculate on, until a job is dropped with them.
    pool: Option<Arc<rayon::ThreadPool>>,
    /// Holds the next job that runs apart.
    #[cfg(test)]
    stick: Option<apart::Stick>,
    /// The [`Request::Sync`]s that wait for the job to end.
    #[cfg(test)]
    syncs: Vec<u64>,
}

impl Worker {
    fn send(&self, e: Event) {
        // The UI may have gone; nothing to do then.
        let _ = self.tx.send(e);
        (self.wake)();
    }

    fn finish(&self, cx: &JobCx, outcome: Outcome) {
        self.send(Event::Finished {
            job: cx.id,
            outcome,
        });
    }

    fn run(&mut self, r: Request) {
        // A job after a refused edit: the refusal is old news.
        // Nor is a test's `Sync` a job.
        #[cfg(test)]
        if let Request::Sync(n) = r {
            self.syncs.push(n);
            self.answer_syncs();
            return;
        }
        let own = matches!(
            r,
            Request::Edit(..) | Request::Scrub { .. } | Request::JobNews | Request::Abandon(_)
        );
        if !own && let Some(st) = self.state.as_mut() {
            st.edit_error = None;
        }
        match r {
            Request::Open(cx, path, recovery, lock) => self.open(&cx, path, recovery, lock),
            Request::New(cx, path, units, machine) => {
                let outcome = self.new_project(&path, units, &machine);
                self.finish(&cx, outcome);
            }
            Request::Save(cx, path) => {
                let outcome = self.save(path.as_deref());
                self.finish(&cx, outcome);
            }
            Request::Import(cx, path, unit) => {
                let outcome = self.import(&cx, &path, unit.as_deref());
                self.finish(&cx, outcome);
            }
            Request::Reimport(cx) => {
                let outcome = self.reimport();
                self.finish(&cx, outcome);
            }
            Request::Update { cx, sources, from } => {
                let outcome = self.update(&sources, from.as_deref());
                self.finish(&cx, outcome);
            }
            Request::ReadLink(cx, path) => {
                let outcome = self.read_link(path);
                self.finish(&cx, outcome);
            }
            Request::ReadDrawing(cx, path, sheet) => {
                let outcome = match fluut_core::artwork::import::look(&path, None) {
                    Ok(look) => Outcome::DrawingRead(crate::jobs::DrawingRead {
                        path,
                        sheet,
                        look: Arc::new(look),
                    }),
                    Err(d) => Outcome::Failed(d),
                };
                self.finish(&cx, outcome);
            }
            Request::PlaceArtwork(cx, path, unit, sheet) => {
                let outcome = self.place_artwork(&path, unit.as_deref(), &sheet);
                self.finish(&cx, outcome);
            }
            Request::AddSetup {
                cx,
                kind,
                based_on,
                name,
            } => {
                let outcome = self.change(|s| {
                    s.add_setup(kind, based_on.as_deref(), &name)
                        .map(|id| Outcome::SetupAdded { id, name })
                });
                self.finish(&cx, outcome);
            }
            Request::AddToolpath {
                cx,
                setup,
                kind,
                name,
                pick,
            } => {
                let outcome = self.change(|s| {
                    s.add_toolpath_with(&setup, kind, &name, pick)
                        .map(|id| Outcome::ToolpathAdded { id, name })
                });
                self.finish(&cx, outcome);
            }
            Request::Duplicate { cx, toolpath, name } => {
                let outcome = self.change(|s| {
                    s.duplicate_toolpath(&toolpath, &name)
                        .map(|id| Outcome::ToolpathAdded { id, name })
                });
                self.finish(&cx, outcome);
            }
            Request::DuplicateSetup { cx, setup, name } => {
                let outcome = self.change(|s| {
                    s.duplicate_setup(&setup, &name)
                        .map(|id| Outcome::SetupDuplicated { id, name })
                });
                self.finish(&cx, outcome);
            }
            Request::ApplyTemplate {
                cx,
                template,
                setup,
                name,
            } => {
                let outcome = self.change(|s| {
                    let target = match &setup {
                        Some(setup) => TemplateTarget::Toolpath { setup, name: &name },
                        None => TemplateTarget::Setup { name: &name },
                    };
                    s.apply_template(&template, target).map(|id| {
                        if setup.is_some() {
                            Outcome::ToolpathAdded {
                                id,
                                name: name.clone(),
                            }
                        } else {
                            Outcome::SetupAdded {
                                id,
                                name: name.clone(),
                            }
                        }
                    })
                });
                self.finish(&cx, outcome);
            }
            Request::SaveTemplate { cx, from, name, to } => {
                let outcome = self.save_template(&from, name, to);
                self.finish(&cx, outcome);
            }
            Request::Undo(cx) => {
                let outcome = self.change(|s| {
                    Ok(s.undo()
                        .map_or(Outcome::Cancelled, |o| Outcome::Undone { label: o.label }))
                });
                self.finish(&cx, outcome);
            }
            Request::Redo(cx) => {
                let outcome = self.change(|s| {
                    Ok(s.redo()
                        .map_or(Outcome::Cancelled, |o| Outcome::Redone { label: o.label }))
                });
                self.finish(&cx, outcome);
            }
            Request::Travel(cx, to) => {
                let outcome = self.change(|s| travel(s, to));
                self.finish(&cx, outcome);
            }
            Request::Calculate(cx, targets) => self.start(cx, Work::Calculate(targets)),
            Request::Post(cx, req) => self.post(cx, req),
            Request::WriteProgram(cx, p, files, old) => {
                self.refresh_built_in();
                let outcome = if self.out_of_date(&p) {
                    Outcome::Stale
                } else {
                    write_program(&p.files, files, old, p.warnings)
                };
                self.finish(&cx, outcome);
            }
            Request::Simulate(cx, setup) => {
                let work = |st: &State| Work::Simulate(setup, st.sim_settings);
                self.start_with(cx, work);
            }
            Request::Fit(cx, inlay) => {
                let work = |st: &State| Work::Fit(inlay, st.sim_settings);
                self.start_with(cx, work);
            }
            Request::JobNews => self.job_news(),
            Request::Abandon(id) => {
                if self.current.as_ref().is_some_and(|c| c.id == id) {
                    // Its threads may never be free again.
                    self.current = None;
                    self.pool = None;
                    #[cfg(test)]
                    self.answer_syncs();
                }
            }
            // The loop ends before it gets here.
            Request::Quit => {}
            Request::Scrub { setup, t } => self.scrub(&setup, t, 1),
            Request::Edit(n, e) => {
                self.edits = n;
                self.edit(e);
                if let Some(st) = self.state.as_mut()
                    && let Err(e) = st.session.settle_waiting(n)
                {
                    log::warn!("the journal does not say that an edit was made: {e}");
                }
                self.send(Event::Edited(n));
            }
            #[cfg(test)]
            Request::Sync(_) => {}
            #[cfg(test)]
            Request::Stick(s) => self.stick = Some(s),
            #[cfg(test)]
            Request::Hold(wait) => {
                if let Ok(wait) = wait.lock() {
                    let _ = wait.recv();
                }
            }
        }
    }

    fn start(&mut self, cx: JobCx, work: Work) {
        self.start_with(cx, |_| work);
    }

    /// Starts a job that runs apart, on a copy of the project as it is now.
    fn start_with(&mut self, cx: JobCx, work: impl FnOnce(&State) -> Work) {
        let Some(st) = self.state.as_ref() else {
            return self.finish(&cx, Outcome::Failed(vec![no_project()]));
        };
        let work = work(st);
        let copy = st.session.apart();
        if self.pool.is_none() {
            self.pool = apart::pool();
        }
        let tell = Tell {
            cx: cx.clone(),
            news: self.news.0.clone(),
            wake: self.requests.clone(),
        };
        let started = apart::start(
            copy,
            work,
            tell,
            self.pool.clone(),
            #[cfg(test)]
            self.stick.take(),
        );
        match started {
            Ok(()) => self.current = Some(cx),
            Err(e) => {
                let d = Diagnostic::error("app.job.start", e.to_string());
                self.finish(&cx, Outcome::Failed(vec![d]));
            }
        }
    }

    /// Takes in what the jobs tell. What a dropped job tells is thrown away.
    fn job_news(&mut self) {
        while let Ok((cx, news)) = self.news.1.try_recv() {
            // The last word of a job: its result is the window's from here.
            let ends = matches!(news, News::Done(_));
            if cx.cancel.is_dropped() || ends && !cx.cancel.take() {
                #[cfg(test)]
                self.send(Event::Discarded);
                continue;
            }
            match news {
                News::Step(toolpath) => self.send(Event::Step {
                    job: cx.id,
                    toolpath,
                }),
                News::Gained(gains, reports) => {
                    if let Some(st) = self.state.as_mut() {
                        st.session.take_in(gains);
                        for r in reports {
                            st.reports.insert(r.report.toolpath.clone(), r);
                        }
                    }
                    self.snapshot();
                }
                News::Calculated => {
                    if let Some(st) = self.state.as_mut() {
                        st.add_whole_program_warnings();
                        self.snapshot();
                    }
                }
                News::Done(end) => {
                    self.current = None;
                    let outcome = self.end(end);
                    self.finish(&cx, outcome);
                    #[cfg(test)]
                    self.answer_syncs();
                }
            }
        }
    }

    /// What is left to do for a job that has ended.
    fn end(&mut self, end: End) -> Outcome {
        match end {
            End::Outcome(o) => o,
            End::Simulated {
                findings,
                setup,
                stock,
            } => {
                let Stock {
                    result,
                    player,
                    frame,
                } = *stock;
                if let Some(st) = self.state.as_mut()
                    // Not when an edit has made it out of date.
                    && (st.sim_views.get(&setup))
                        .is_some_and(|v| Arc::ptr_eq(&v.result, &result))
                {
                    st.players.insert(setup, (result, player));
                    self.send(Event::Frame(Arc::new(frame)));
                }
                Outcome::Simulated { findings }
            }
            End::Fitted { inlay, of, fit } => {
                let name = of.0.title().to_owned();
                if let Some(st) = self.state.as_mut() {
                    st.fits.insert(inlay, (*of, fit));
                }
                self.snapshot();
                Outcome::Fitted { name }
            }
            End::Posted { program, output } => self.posted(*program, output),
        }
    }

    /// Writes a program that is made, or hands it to the window.
    fn posted(&mut self, mut p: Program, output: Option<PathBuf>) -> Outcome {
        // The project may have changed while it was made.
        if self.out_of_date(&p) {
            return Outcome::Stale;
        }
        let Some(first) = output else {
            if let Some(st) = self.state.as_mut() {
                let id = p.post.split('@').next().unwrap_or(&p.post);
                let posts = st.posts.choices(&st.session.library);
                p.extension = crate::posts::extension_in(posts, id);
            }
            return Outcome::Programmed(Box::new(p));
        };
        let files = fluut_core::post_files(&first, p.files.len());
        write_program(&p.files, files, Vec::new(), p.warnings)
    }

    #[cfg(test)]
    fn answer_syncs(&mut self) {
        if self.current.as_ref().is_none_or(|c| c.cancel.is_dropped()) {
            for n in std::mem::take(&mut self.syncs) {
                self.send(Event::Synced(n));
            }
        }
    }

    /// Sends the stock of `setup` at time `t`, answering `n` requests. The
    /// Setup's player cuts on from the last frame and rebuilds only the
    /// blocks that changed (D11 §4).
    fn scrub(&mut self, setup: &str, t: f64, n: usize) {
        let mut frame = Frame {
            setup: setup.to_owned(),
            t,
            blocks: None,
            rebuilt: 0,
            tool: None,
            tool_machine: None,
            requests: n,
        };
        if let Some(st) = self.state.as_mut() {
            let views = &st.sim_views;
            st.players
                .retain(|k, (r, _)| views.get(k).is_some_and(|v| Arc::ptr_eq(r, &v.result)));
            if let Some(v) = st.sim_views.get(setup) {
                let sim = &v.result.sim;
                let t = t.min(v.duration);
                let chords = if t >= sim.duration() {
                    sim.chords.len()
                } else {
                    sim.chords_at(t)
                };
                if let Some((_, p)) = st.players.get_mut(setup) {
                    frame.rebuilt = p.seek(sim, chords).len();
                } else {
                    let p = Player::new(sim, chords);
                    frame.rebuilt = p.mesh().blocks().len();
                    st.players.insert(setup.to_owned(), (v.result.clone(), p));
                }
                let p = &st.players[setup].1;
                frame.blocks = Some(p.mesh().blocks().to_vec());
                let at = sim.tool_at(t).map(|(_, p)| p);
                frame.tool = at.map(|p| p.tip.as_vec3().to_array());
                frame.tool_machine = at.map(|p| p.machine_tip().as_vec3().to_array());
            }
        }
        self.send(Event::Frame(Arc::new(frame)));
    }

    /// Makes `st` the open project. The project it replaces is closed
    /// without saving (the UI has asked about unsaved changes), which
    /// removes its journal.
    fn replace_state(&mut self, st: State) {
        if let Some(old) = self.state.replace(st) {
            old.session.close();
        }
    }

    /// Writes the journal out when it is due, or at once with `force`.
    fn sync_journal(&mut self, force: bool) {
        let now = if force {
            u64::MAX
        } else {
            u64::try_from(self.clock.elapsed().as_millis()).unwrap_or(u64::MAX - 1)
        };
        if let Some(st) = self.state.as_mut() {
            // A failed sync is not a failed edit: the records are written.
            let _ = st.session.sync_journal(now);
        }
    }

    fn open(&mut self, cx: &JobCx, path: PathBuf, recovery: Recovery, lock: LockChoice) {
        // Loading; the scenes are counted once the project is read.
        cx.progress.set_total(2);
        // Opening the project that is already open starts it afresh: its
        // own journal is not a crash's, and its lock is released.
        if self.state.as_ref().is_some_and(|s| s.path == path)
            && let Some(old) = self.state.take()
        {
            old.session.close();
        }
        // Another FluutCAM with the project open comes before any journal:
        // that journal is its own, not a crash's (spec 01 §1.9).
        let mut read_only = lock == LockChoice::ReadOnly;
        let mut notes: Vec<Diagnostic> = Vec::new();
        if self.persist && !read_only {
            let offer = |owner, can_take_over| {
                Outcome::LockOffered(LockOffer {
                    path: path.clone(),
                    owner,
                    can_take_over,
                })
            };
            match fluut_core::lock::probe(&path) {
                Probe::Held(owner) => return self.finish(cx, offer(owner, false)),
                Probe::Unknown(owner) if lock != LockChoice::TakeOver => {
                    return self.finish(cx, offer(owner, true));
                }
                _ => {}
            }
        }
        let found = if read_only {
            None
        } else {
            Session::pending_recovery(&path)
        };
        if let (Recovery::Ask, Some(changes)) = (recovery, found) {
            self.finish(
                cx,
                Outcome::RecoveryOffered(RecoveryOffer {
                    path,
                    changes,
                    lock,
                }),
            );
            return;
        }
        if recovery == Recovery::Discard
            && let Err(e) = Session::discard_recovery(&path)
        {
            let d = Diagnostic::error(
                "model.journal.discard",
                format!(
                    "{}: {e}",
                    fluut_model::journal::journal_path(&path).display()
                ),
            );
            self.finish(cx, Outcome::Failed(vec![d]));
            return;
        }
        let mut opts = OpenOptions {
            journal: self.persist,
            cache: self.persist,
            lock: self.persist,
            take_over: lock == LockChoice::TakeOver,
            read_only,
            recover: recovery == Recovery::Recover,
            user_dir: self.user_dir.clone(),
            ..OpenOptions::default()
        };
        let mut opened = Session::open_with(&path, &opts);
        // A folder that cannot hold the lock file (a read-only share, say)
        // cannot take a save either: the project opens read-only.
        if let Err(d) = &opened
            && let Some(why) = d
                .iter()
                .find(|d| d.code == fluut_core::lock::CODE_UNAVAILABLE)
        {
            log::warn!("{}; opening it read-only", why.message);
            notes.push(Diagnostic::warning(
                "app.project.read_only",
                format!("{} is open read-only: {}", file_name(&path), why.message),
            ));
            read_only = true;
            opts.read_only = true;
            opened = Session::open_with(&path, &opts);
        }
        match opened {
            Ok(mut session) => {
                session.warnings.extend(notes);
                let mut st = State::new(session, path.clone());
                // Results saved in the cache (OQ-03): the project opens
                // with those that are still current, and shows the others
                // as stale.
                st.load_results();
                st.show_steps(&cx.progress);
                self.replace_state(st);
                self.snapshot();
                let file = file_name(&path);
                let outcome = match found {
                    _ if read_only => Outcome::OpenedReadOnly { file },
                    Some(changes) if recovery == Recovery::Recover => {
                        Outcome::Recovered { file, changes }
                    }
                    _ => Outcome::Opened { file },
                };
                self.finish(cx, outcome);
            }
            Err(d) => self.finish(cx, Outcome::Failed(d)),
        }
    }

    /// Starts an empty project on `machine` and makes it the open one.
    fn new_project(&mut self, path: &Path, units: DisplayUnit, machine: &str) -> Outcome {
        // The file's lock before the file: another FluutCAM may have a
        // project of that name open.
        let lock = if self.persist {
            let mut file = path.to_path_buf();
            if file.extension().is_none() {
                file.set_extension("fluut");
            }
            match ProjectLock::acquire(&file, false) {
                Ok(l) => Some(l),
                Err(e) => {
                    return Outcome::Failed(vec![Diagnostic::error(
                        "model.project.locked",
                        format!("{}: {e}", file.display()),
                    )]);
                }
            }
        } else {
            None
        };
        match Session::new_project_in(path, units, machine, self.user_dir.as_deref()) {
            Ok(mut session) => {
                if let Some(l) = lock {
                    session.attach_lock(l);
                }
                if self.persist {
                    session.start_cache();
                    if let Err(d) = session.start_journal() {
                        session.warnings.push(d);
                    }
                }
                let file = session.path.clone().unwrap_or_else(|| path.to_path_buf());
                let name = file_name(&file);
                self.replace_state(State::new(session, file));
                self.snapshot();
                Outcome::Created { file: name }
            }
            Err(d) => Outcome::Failed(d),
        }
    }

    /// Saves to the project's file, or as `path`.
    fn save(&mut self, path: Option<&Path>) -> Outcome {
        let Some(st) = self.state.as_mut() else {
            return Outcome::Failed(vec![no_project()]);
        };
        let r = match path {
            Some(p) => st.session.save_as(p),
            None => st.session.save(),
        };
        if let Err(d) = r {
            return Outcome::Failed(vec![d]);
        }
        // A read-only project saved as a file of its own is journalled
        // from now on.
        if self.persist
            && let Err(d) = st.session.start_journal()
        {
            st.session.warnings.push(d);
        }
        if let Some(p) = &st.session.path {
            st.path = p.clone();
        }
        let file = file_name(&st.path);
        self.snapshot();
        Outcome::Saved { file }
    }

    /// Writes a template from the project as it is now, and reads the
    /// project's templates again.
    fn save_template(&mut self, from: &templates::From, name: String, to: Destination) -> Outcome {
        let Some(st) = self.state.as_mut() else {
            return Outcome::Failed(vec![no_project()]);
        };
        let made = templates::save(
            &st.session.project,
            from,
            &name,
            to,
            st.path.parent().unwrap_or(Path::new("")),
            self.user_dir.as_deref(),
            &templates::rows(&st.session.library.template_infos()),
        );
        match made {
            Ok(made) => {
                st.session.reload_definitions();
                self.snapshot();
                Outcome::TemplateSaved { name, made }
            }
            Err(why) => Outcome::TemplateRefused(why),
        }
    }

    /// Imports a model file. In a project with a Sheet a drawing comes in as
    /// artwork, in the middle of the first one.
    fn import(&mut self, cx: &JobCx, path: &Path, unit: Option<&str>) -> Outcome {
        let Some(st) = self.state.as_mut() else {
            return Outcome::Failed(vec![no_project()]);
        };
        cx.progress
            .set(0, st.session.project.setups.len() as u64 + 3);
        let done = st.session.import_model_unit(path, unit);
        match done {
            Ok(r) => {
                for d in r.diagnostics {
                    push_unique(&mut st.session.warnings, d);
                }
                st.edit_error = None;
                st.show_steps(&cx.progress);
                self.snapshot();
                Outcome::Imported {
                    file: file_name(path),
                    bodies: r.bodies.len(),
                }
            }
            Err(d) => Outcome::Failed(d),
        }
    }

    /// Puts the drawing `path` in the middle of the Sheet `sheet`.
    fn place_artwork(&mut self, path: &Path, unit: Option<&str>, sheet: &str) -> Outcome {
        let Some(st) = self.state.as_mut() else {
            return Outcome::Failed(vec![no_project()]);
        };
        match st.session.import_artwork(path, unit, Some(sheet)) {
            Ok(r) => {
                for d in r.file.diagnostics {
                    push_unique(&mut st.session.warnings, d);
                }
                st.edit_error = None;
                let new = st.session.project.artwork(&r.artwork);
                let name = new.map_or_else(String::new, |a| a.name.clone());
                self.snapshot();
                Outcome::ArtworkPlaced {
                    id: r.artwork,
                    name,
                    sheet: sheet.to_owned(),
                }
            }
            Err(d) => Outcome::Failed(d),
        }
    }

    /// Re-imports every geometry source, in project order, with one report
    /// each (as an update). The first failure stops it; the sources done
    /// stay re-imported.
    fn reimport(&mut self) -> Outcome {
        let Some(st) = self.state.as_mut() else {
            return Outcome::Failed(vec![no_project()]);
        };
        let ids: Vec<String> = st
            .session
            .project
            .geometry
            .iter()
            .map(|g| g.id.clone())
            .collect();
        let mut reports = Vec::new();
        for id in ids {
            match st.session.reimport(&id) {
                Ok(r) => {
                    // The report shows the picks; the rest goes to Messages.
                    for d in r.other_diagnostics() {
                        push_unique(&mut st.session.warnings, d);
                    }
                    reports.push(r);
                }
                Err(d) => {
                    self.snapshot();
                    return Outcome::Failed(d);
                }
            }
        }
        st.edit_error = None;
        self.snapshot();
        Outcome::Reimported { reports }
    }

    /// Updates linked models (spec 03 §3.5 item 4): re-reads each file and
    /// re-finds every named pick by its name. `from` is a file to read
    /// instead of the source's own, when one source is updated. The first
    /// failure stops it; the sources done stay updated.
    fn update(&mut self, sources: &[String], from: Option<&Path>) -> Outcome {
        let Some(st) = self.state.as_mut() else {
            return Outcome::Failed(vec![no_project()]);
        };
        let mut reports = Vec::new();
        for id in sources {
            let from = from.filter(|_| sources.len() == 1);
            match st.session.reimport_from(id, from) {
                Ok(r) => {
                    // The report shows the picks; the rest goes to Messages.
                    for d in r.other_diagnostics() {
                        push_unique(&mut st.session.warnings, d);
                    }
                    reports.push(r);
                }
                Err(d) => {
                    self.snapshot();
                    return Outcome::Failed(d);
                }
            }
        }
        st.edit_error = None;
        self.snapshot();
        Outcome::Updated { reports }
    }

    /// Reads which design a `.craftx` file holds, and which source of the
    /// open project links it.
    fn read_link(&mut self, path: PathBuf) -> Outcome {
        match fluut_core::store::read_link(&path) {
            Ok(l) => {
                let linked = self
                    .state
                    .as_ref()
                    .and_then(|st| st.session.linked_source(&l.source_id))
                    .map(str::to_owned);
                Outcome::LinkRead(crate::jobs::LinkRead {
                    path,
                    source_id: l.source_id,
                    revision: l.revision,
                    linked,
                })
            }
            Err(d) => Outcome::Failed(d),
        }
    }

    /// Runs a session change and sends a snapshot; a refusal is a failed
    /// job and the project stays as it was.
    fn change(&mut self, f: impl FnOnce(&mut Session) -> Result<Outcome, Diagnostic>) -> Outcome {
        let Some(st) = self.state.as_mut() else {
            return Outcome::Failed(vec![no_project()]);
        };
        st.edit_error = None;
        match f(&mut st.session) {
            Ok(o) => {
                self.snapshot();
                o
            }
            Err(d) => Outcome::Failed(vec![d]),
        }
    }

    fn edit(&mut self, e: Edit) {
        // Made now, from the project as it is (#131).
        let e = match e {
            Edit::Change(c) => {
                let Some(now) = &self.last else {
                    return;
                };
                match c.edit(now) {
                    Ok(Some(e)) => e,
                    refused => {
                        if let Some(st) = self.state.as_mut() {
                            st.edit_error = refused.err();
                        }
                        return self.snapshot();
                    }
                }
            }
            e => e,
        };
        let Some(st) = self.state.as_mut() else {
            return;
        };
        st.edit_error = match e {
            Edit::SetParam {
                toolpath,
                path,
                value,
            } => {
                let text = value.as_ref().map(PValue::to_toml);
                let edit =
                    fluut_model::edit::Edit::set_toolpath_field(&toolpath, &path, text.as_deref());
                st.session.apply(edit).err().map(|e| e.0)
            }
            Edit::Model(edit) => st.session.apply(edit).err().map(|e| e.0),
            Edit::RemoveArtwork(ids) => {
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                st.session.remove_artwork(&ids).err().map(|e| e.0)
            }
            Edit::MakeInlays {
                sheet,
                artworks,
                plugs,
            } => {
                let made = st.session.make_inlays(&sheet, &artworks, &plugs);
                made.err().map(|d| d.message)
            }
            Edit::CopyInlay { inlay, name } => {
                let made = st.session.duplicate_inlay(&inlay, &name);
                made.err().map(|d| d.message)
            }
            Edit::ReloadToolLibraries => {
                st.session.reload_tool_libraries();
                None
            }
            Edit::ReloadDefinitions => {
                st.session.reload_definitions();
                None
            }
            Edit::ConfirmPicks { owner, seen } => {
                if st.session.own_unproven_picks(&owner) == seen {
                    st.session.confirm_picks(&owner).err().map(|e| e.0)
                } else {
                    Some(tr("why-picks-changed"))
                }
            }
            Edit::PickHeight {
                toolpath,
                field,
                sel,
            } => st
                .session
                .pick_height(&toolpath, &field, &sel)
                .err()
                .map(|e| e.0),
            // Made into one of the others above.
            Edit::Change(_) => None,
        };
        self.snapshot();
    }

    /// A shipped definition may have changed in its file since the window
    /// last looked (#226).
    fn refresh_built_in(&mut self) {
        let st = self.state.as_mut();
        if st.is_some_and(|st| st.session.refresh_built_in()) {
            self.snapshot();
        }
    }

    /// Whether the project, or a definition it uses, is no longer what `p`
    /// was made from.
    fn out_of_date(&self, p: &Program) -> bool {
        self.state.as_ref().is_none_or(|st| {
            // The machine's definition may name another post by now.
            st.session.project != p.project
                || st.session.definitions_key(&p.post) != p.made_with
                || !p.named
                    && st
                        .session
                        .post_in_use()
                        .map_or(true, |u| u.reference != p.post)
        })
    }

    /// Starts the job that posts, with the post decided here.
    fn post(&mut self, cx: JobCx, req: PostRequest) {
        self.refresh_built_in();
        // Decided here, from the project this program is made of (#127).
        let Some(st) = self.state.as_ref() else {
            return self.finish(&cx, Outcome::Failed(vec![no_project()]));
        };
        let post = match &req.post {
            Some(p) => p.clone(),
            None => match st.session.post_in_use() {
                Ok(p) => p.reference,
                Err(d) => return self.finish(&cx, Outcome::Failed(vec![d])),
            },
        };
        self.send(Event::Posting {
            job: cx.id,
            post: post.clone(),
        });
        self.start_with(cx, |st| Work::Post(post, req, st.sim_settings));
    }

    /// Builds and sends a snapshot of the current state.
    fn snapshot(&mut self) {
        let Some(st) = self.state.as_mut() else {
            return;
        };
        self.revision += 1;
        let mut snap = st.snapshot(self.revision);
        snap.edits = self.edits;
        let snap = Arc::new(snap);
        self.last = Some(snap.clone());
        self.send(Event::Snapshot(snap));
    }
}

/// The scene of `g`, whose meshing shows in `progress` as the part of its
/// current step.
fn scene_of_bodies(
    g: &SetupGeometry,
    stock: Option<&Aabb3>,
    progress: Option<&Progress>,
) -> SetupScene {
    match progress {
        Some(p) => SetupScene::with_progress(g, stock, &|done, total| {
            p.set_part(done as u64, total as u64)
        }),
        None => SetupScene::new(g, stock),
    }
}

/// Engine progress and cancel through a job's context: the engine's
/// `done` of `total` is how far the job's current step is.
struct JobMonitor<'a>(&'a JobCx);

impl Monitor for JobMonitor<'_> {
    fn cancelled(&self) -> bool {
        self.0.cancel.is_cancelled()
    }

    fn progress(&self, done: u64, total: u64) {
        self.0.progress.set_part(done, total);
    }
}

impl fluut_cam::Monitor for JobMonitor<'_> {
    fn cancelled(&self) -> bool {
        self.0.cancel.is_cancelled()
    }

    fn progress(&self, done: u64, total: u64) {
        self.0.progress.set_part(done, total);
    }
}

/// Undoes or redoes until the project is in the state `to` names.
fn travel(s: &mut Session, to: HistoryStep) -> Result<Outcome, Diagnostic> {
    let (undo, redo) = s.history_ids();
    let at = |list: &[u64]| list.iter().position(|x| *x == to.id);
    // Steps back are negative.
    let steps = match (at(&undo), at(&redo)) {
        (Some(i), _) => -((i + usize::from(!to.after)) as isize),
        (None, Some(i)) => (i + usize::from(to.after)) as isize,
        (None, None) => {
            return Err(Diagnostic::error("app.history.gone", tr("history-gone")));
        }
    };
    let mut last = None;
    for _ in 0..steps.unsigned_abs() {
        let out = if steps < 0 { s.undo() } else { s.redo() };
        let Some(out) = out else {
            break;
        };
        last = Some(out.label);
    }
    Ok(match last {
        None => Outcome::Cancelled,
        Some(label) if steps < 0 => Outcome::Undone { label },
        Some(label) => Outcome::Redone { label },
    })
}

fn no_project() -> Diagnostic {
    Diagnostic::error("app.project.none", "no project is open")
}

/// Writes each text of a program to its file. Then deletes the files `old`
/// of an earlier program: only once the new one is there.
fn write_program(
    texts: &[String],
    files: Vec<PathBuf>,
    old: Vec<PathBuf>,
    warnings: Vec<fluut_post::PostWarning>,
) -> Outcome {
    for (path, text) in files.iter().zip(texts) {
        if let Err(e) = std::fs::write(path, text) {
            return Outcome::Failed(vec![Diagnostic::error(
                "app.post.write",
                format!("cannot write {}: {e}", path.display()),
            )]);
        }
    }
    for f in &old {
        if let Err(e) = std::fs::remove_file(f) {
            return Outcome::Failed(vec![Diagnostic::error(
                "app.post.remove",
                format!(
                    "the program is written, but the file {} of an earlier program cannot be \
                     deleted: {e}. Do not run it",
                    f.display()
                ),
            )]);
        }
    }
    Outcome::Posted {
        files,
        removed: old,
        warnings,
    }
}

/// The state of a toolpath whose parts have the states `parts`: done only
/// when each of them is.
fn status_of_all(parts: &[ToolpathStatus]) -> ToolpathStatus {
    use ToolpathStatus::{Broken, Disabled, Done, Error, NotCalculated, Stale, Warning};
    // The one that asks most of the user first.
    let order = [Disabled, Broken, Error, Stale, NotCalculated, Warning, Done];
    let found = order.into_iter().find(|s| parts.contains(s));
    found.unwrap_or(NotCalculated)
}

/// The messages of the toolpath `id` whose parts have the messages `parts`.
/// What all of them say is said once, by the toolpath itself, and so is what
/// one part says for all. The others stay those of their part.
fn told_by_all(id: &str, parts: &[&[Diagnostic]]) -> Vec<Diagnostic> {
    let own = |d: &Diagnostic| d.clone().on(id);
    let by_all = |d: &Diagnostic| {
        fluut_core::plan::is_of_plan(&d.code)
            || parts.iter().all(|p| p.iter().any(|x| own(x) == own(d)))
    };
    let all = || parts.iter().flat_map(|p| p.iter());
    let mut out = Vec::new();
    for d in all().filter(|d| by_all(d)) {
        push_unique(&mut out, own(d));
    }
    for d in all().filter(|d| !by_all(d)) {
        push_unique(&mut out, d.clone());
    }
    out
}

fn push_unique(v: &mut Vec<Diagnostic>, d: Diagnostic) {
    if !v.contains(&d) {
        v.push(d);
    }
}

impl State {
    /// The toolpaths are calculated one at a time, so a warning that needs
    /// the results of all of them, such as the one about the travel of the
    /// machine, can only come after the last (#174). It takes the place of
    /// what the steps found with fewer results.
    fn add_whole_program_warnings(&mut self) {
        let found = self.session.whole_program_warnings();
        for (id, r) in &mut self.reports {
            let own = &mut r.report.diagnostics;
            own.retain(|d| !Session::is_whole_program_code(&d.code));
            own.extend(
                found
                    .iter()
                    .filter(|d| d.toolpath.as_ref() == Some(id))
                    .cloned(),
            );
        }
    }

    /// Takes the results the cache holds for the project as it is now,
    /// with their reports, as if calculated, and the last ones of the other
    /// toolpaths to show as stale (#109).
    fn load_results(&mut self) {
        let graph = self.session.graph();
        for report in self.session.load_results() {
            let hash = graph
                .hash(&NodeId::Result(report.toolpath.clone()))
                .unwrap_or_default()
                .to_owned();
            self.reports
                .insert(report.toolpath.clone(), Report { hash, report });
        }
    }

    /// The steps of showing a project that was just loaded: reading it, a
    /// scene for each Setup and one of the whole model. The bar counts them
    /// as [`State::snapshot`] makes the scenes (#231).
    fn show_steps(&mut self, progress: &Arc<Progress>) {
        progress.set(1, self.session.project.setups.len() as u64 + 2);
        self.progress = Some(progress.clone());
    }

    fn new(session: Session, path: PathBuf) -> State {
        State {
            progress: None,
            session,
            path,
            reports: BTreeMap::new(),
            lines: BTreeMap::new(),
            scenes: BTreeMap::new(),
            model_scene: None,
            artwork: BTreeMap::new(),
            frame_errors: BTreeMap::new(),
            to_work: BTreeMap::new(),
            envs: BTreeMap::new(),
            pick_sources: BTreeMap::new(),
            edit_error: None,
            sim_settings: SimSettings::default(),
            posts: LibraryPosts::default(),
            sim_views: BTreeMap::new(),
            fits: BTreeMap::new(),
            players: BTreeMap::new(),
        }
    }

    /// The scene of all bodies in the model frame, rebuilt when a source
    /// changes.
    fn model_scene(&mut self) -> Option<Arc<SetupScene>> {
        let key: String = self
            .session
            .store
            .sources()
            .map(|(id, s)| {
                // The same file in another unit is another model.
                let unit = self.session.project.source(id).map(|g| &g.unit);
                format!("{id}:{}:{unit:?};", s.hash)
            })
            .collect();
        if key.is_empty() {
            return None;
        }
        if self.model_scene.as_ref().is_none_or(|(k, _)| *k != key) {
            let g = SetupGeometry {
                bodies: self.session.store.bodies().cloned().collect(),
            };
            let scene = scene_of_bodies(&g, None, self.progress.as_deref());
            self.model_scene = Some((key, Arc::new(scene)));
        }
        self.model_scene.as_ref().map(|(_, s)| s.clone())
    }

    /// Every artwork in short, worked out again when its file, its unit or
    /// its layers change.
    fn artwork(&mut self) -> BTreeMap<String, Arc<Summary>> {
        let (p, store) = (&self.session.project, &self.session.store);
        let loaded: BTreeMap<&str, &str> = store.sources().map(|(id, s)| (id, &*s.hash)).collect();
        let mut out = BTreeMap::new();
        for a in &p.artwork {
            let id = a.source();
            let unit = id.and_then(|id| p.source(id)).map(|g| &g.unit);
            let hash = id.and_then(|id| loaded.get(id));
            let key = format!("{hash:?}:{unit:?}:{:?}", a.kind);
            let sum = match self.artwork.get(&a.id).filter(|(k, _)| *k == key) {
                Some((_, sum)) => sum.clone(),
                None => match summary(p, store, &a.id) {
                    Some(sum) => Arc::new(sum),
                    None => continue,
                },
            };
            out.insert(a.id.clone(), (key, sum));
        }
        self.artwork = out;
        let all = self.artwork.iter();
        all.map(|(id, (_, sum))| (id.clone(), sum.clone()))
            .collect()
    }

    fn setup_bodies(&self, divided: &Divided, s: &ResolvedSetup) -> Vec<SetupBody> {
        if s.kind == SetupKind::Sheet {
            // The plugs of inlays too: they are drawn mirrored, as they lie.
            let on = self.session.drawn_on(divided, s);
            let mut on: Vec<SetupBody> = on.iter().flat_map(|a| a.bodies.clone()).collect();
            // Hidden artwork still cuts, but it is not drawn.
            let placed = self.session.project.setup(&s.id);
            on.retain(|b| {
                let id = fluut_core::artwork::split(&b.id).map(|(a, _)| a);
                let place = id.and_then(|a| placed.and_then(|p| p.placed(a)));
                !place.is_some_and(|p| p.hidden)
            });
            return on;
        }
        let all = self.session.store.bodies();
        match &s.geometry.bodies {
            None => all.cloned().collect(),
            Some(ids) => {
                // A stock body comes along, for the frame to take out again.
                let stock = match &s.stock {
                    Some(StockSpec::Body { body }) => Some(body),
                    _ => None,
                };
                all.filter(|b| ids.contains(&b.id) || stock == Some(&b.id))
                    .cloned()
                    .collect()
            }
        }
    }

    fn snapshot(&mut self, revision: u64) -> Snapshot {
        let graph = self.session.graph();
        let divided = self.session.divided();
        let project = self.session.project.clone();
        // Setup scenes, rebuilt only when the hash of the Setup changes, or
        // of the artwork on a Sheet.
        let mut scenes = BTreeMap::new();
        let resolved = resolve_all(&project);
        for (s, rs) in project.setups.iter().zip(resolved.iter().cloned()) {
            let hash = graph
                .hash(&NodeId::Artwork(s.id.clone()))
                .or_else(|| graph.hash(&NodeId::Setup(s.id.clone())))
                .unwrap_or_default()
                .to_owned();
            if self.scenes.get(&s.id).is_none_or(|(h, _)| *h != hash) {
                let fixtures = rs.as_ref().map(|r| r.fixtures.clone()).unwrap_or_default();
                let on_sheet = rs.as_ref().is_ok_and(|r| r.kind == SetupKind::Sheet);
                let kind = rs.as_ref().ok().map(|r| r.kind);
                // A body that is the stock is not machined, and has no
                // heights to pick.
                let stock = rs.as_ref().ok().and_then(|r| match &r.stock {
                    Some(StockSpec::Body { body }) => Some(body.clone()),
                    _ => None,
                });
                let mut machined = Vec::new();
                let frame = rs.and_then(|rs| {
                    machined = self.setup_bodies(&divided, &rs);
                    SetupFrame::new(&rs, machined.clone())
                });
                self.envs.remove(&s.id);
                self.pick_sources.remove(&s.id);
                let scene = match frame {
                    Ok(fr) => {
                        self.frame_errors.remove(&s.id);
                        self.to_work.insert(s.id.clone(), fr.to_work);
                        let env = fr.height_env();
                        if !matches!(kind, Some(SetupKind::Rotary | SetupKind::Sheet)) {
                            machined.retain(|b| Some(&b.id) != stock.as_ref());
                            let source = PickSource::new(machined, fr.to_work, env.model_top);
                            let source = Shared(Arc::new(source));
                            self.pick_sources.insert(s.id.clone(), source);
                        }
                        self.envs.insert(s.id.clone(), env);
                        let progress = self.progress.as_deref();
                        let mut scene = scene_of_bodies(&fr.geometry, Some(&fr.stock), progress);
                        scene.snap = snap_points_of(&fr);
                        scene.model_axes = Some(model_axes_of(&fr));
                        scene.add_fixtures(&fixtures, &fr.held);
                        if on_sheet {
                            scene.plane = Plane::new(&scene);
                        }
                        scene
                    }
                    Err(d) => {
                        self.frame_errors.insert(s.id.clone(), d);
                        self.to_work.remove(&s.id);
                        SetupScene::default()
                    }
                };
                self.scenes.insert(s.id.clone(), (hash, Arc::new(scene)));
            }
            scenes.insert(s.id.clone(), self.scenes[&s.id].1.clone());
            if let Some(p) = &self.progress {
                p.advance();
            }
        }
        let lying = (resolved.iter().flatten())
            .filter(|r| r.kind == SetupKind::Sheet)
            .map(|r| (r.id.clone(), self.session.drawn_on(&divided, r)))
            .collect();
        let artwork = self.artwork();
        let all_bodies = self.model_scene();
        // The scenes are made: what is left of the snapshot is quick.
        if let Some(p) = self.progress.take() {
            p.advance();
        }
        if project.setups.is_empty()
            && let Some(m) = &all_bodies
        {
            scenes.insert(MODEL_SCENE.to_owned(), m.clone());
        }
        // The kind decides which toolpath types validate (rotary types run in
        // rotary Setups only), and it may be inherited.
        let kinds: BTreeMap<String, SetupKind> = resolved
            .iter()
            .flatten()
            .map(|r| (r.id.clone(), r.kind))
            .collect();
        // So is the material: the Setup's own field is empty when it is
        // inherited, and the tool's preset is the one for the resolved
        // material (#113).
        let materials: BTreeMap<String, String> = resolved
            .iter()
            .flatten()
            .filter_map(|r| Some((r.id.clone(), r.material.clone()?)))
            .collect();
        // The machine's speed and feed limits, also inherited: checked here
        // with the library as it is now, so a machine saved in the Machines
        // window is checked at once, without calculating again.
        let by_ref = self.session.machines();
        let limits: BTreeMap<String, MachineLimits> = resolved
            .iter()
            .flatten()
            .filter_map(|r| {
                let m = by_ref.get(&r.machine)?.as_ref().ok()?;
                Some((r.id.clone(), m.limits()?))
            })
            .collect();
        // What would stop a program of the whole project, as it is now.
        let mut program: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
        for d in self.session.program_warnings() {
            if let Some(t) = d.toolpath.clone() {
                program.entry(t).or_default().push(d);
            }
        }
        let divided = Divided::new(&project, &self.session.tools);
        let mut parts: BTreeMap<String, Vec<Toolpath>> = BTreeMap::new();
        for t in project.setups.iter().flat_map(|s| &s.toolpaths) {
            let made = divided.parts_of(&t.id);
            if t.tool_list().is_some() && made.iter().any(|p| p.id != t.id) {
                parts.insert(t.id.clone(), made.into_iter().cloned().collect());
            }
        }
        // A half of an inlay is always in parts.
        for i in &project.inlays {
            for id in Half::ALL.map(|h| half_id(&i.id, h)) {
                let made: Vec<Toolpath> = divided.parts_of(&id).into_iter().cloned().collect();
                if !made.is_empty() {
                    parts.insert(id, made);
                }
            }
        }
        let runs: BTreeMap<String, Vec<Toolpath>> = (divided.project().setups.iter())
            .map(|s| (s.id.clone(), s.toolpaths.clone()))
            .collect();
        // What is wrong with the inlays, before they are calculated too.
        let (inlays, no_half): (Vec<Diagnostic>, Vec<Diagnostic>) =
            (self.session.inlay_notes(&divided).into_iter()).partition(|d| d.toolpath.is_some());
        let mut status = BTreeMap::new();
        let mut diagnostics: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
        let mut stats: BTreeMap<String, PathStats> = BTreeMap::new();
        let mut paths = BTreeMap::new();
        let mut stale_paths = BTreeMap::new();
        let mut broken = BTreeMap::new();
        let owners = (project.setups.iter())
            .flat_map(|s| std::iter::once(&s.id).chain(s.toolpaths.iter().map(|t| &t.id)));
        let mut tied: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
        let mut heights = BTreeMap::new();
        let unproven = owners
            .map(|id| (id.clone(), self.session.own_unproven_picks(id)))
            .filter(|(_, u)| !u.is_empty())
            .collect();
        for (s, rs) in project.setups.iter().zip(&resolved) {
            let rs = rs.as_ref().ok();
            // Each toolpath, and each part of one with a list of tools: the
            // picks are those of the toolpath in the project.
            // A toolpath of an inlay has none in the project.
            let all = runs[&s.id].iter().map(|t| {
                let whole = s.toolpaths.iter().find(|w| w.id == plan_id(&t.id));
                (whole.unwrap_or(t), t)
            });
            for (whole, t) in all {
                let cx = ValidateCx {
                    material: materials.get(&s.id).map(String::as_str),
                    setup_kind: kinds.get(&s.id).copied().unwrap_or(SetupKind::ThreeAxis),
                    machine: limits.get(&s.id),
                    ..ValidateCx::of(&self.session.tools, &t.tool)
                };
                let mut diags = validate(t, &cx);
                // Known before the calculation says it too.
                for d in divided.part(&t.id).iter().flat_map(|p| &p.notes) {
                    push_unique(&mut diags, d.clone());
                }
                let of_inlay = half_of(&t.id).is_some();
                for d in inlays.iter().filter(|d| d.toolpath.as_ref() == Some(&t.id)) {
                    push_unique(&mut diags, d.clone());
                }
                let blocked = of_inlay && diags.iter().any(Diagnostic::is_error);
                if let Some(r) = rs {
                    // The place of a plug is in the divided project only.
                    let picks = (!of_inlay).then(|| self.session.wrong_picks(r, whole));
                    for d in picks.into_iter().flatten() {
                        push_unique(&mut diags, d.on(&t.id));
                    }
                    for d in self.session.carving_too_deep(r, &divided, t) {
                        push_unique(&mut diags, d);
                    }
                }
                let hash = graph
                    .hash(&NodeId::Result(t.id.clone()))
                    .unwrap_or_default();
                let report = self
                    .reports
                    .get(&t.id)
                    .filter(|r| r.hash == hash)
                    .map(|r| &r.report);
                // The calculation's messages. A result that fits again after
                // an edit or undo, or that a copy shares, has no report of
                // its own: its messages are kept with it. The machine checks
                // above are newer than either's, whose hash does not cover
                // feeds and speeds.
                let kept = report.map_or_else(
                    || self.session.saved_diagnostics(hash),
                    |r| r.diagnostics.as_slice(),
                );
                for d in kept
                    .iter()
                    .filter(|d| !MACHINE_CHECKS.contains(&d.code.as_str()))
                    .filter(|d| !PROGRAM_CHECKS.contains(&d.code.as_str()))
                    .filter(|d| !INLAY_CHECKS.contains(&d.code.as_str()))
                {
                    let mut d = d.clone();
                    if d.toolpath.is_some() {
                        d = d.on(&t.id);
                    }
                    push_unique(&mut diags, d);
                }
                for d in program.remove(&t.id).into_iter().flatten() {
                    push_unique(&mut diags, d);
                }
                let mut broken_picks = self.session.broken_picks(&whole.id);
                let mut unproven_picks = self.session.unproven_picks(&whole.id);
                if let (Some(r), Some(to)) = (rs, self.to_work.get(&s.id)) {
                    (self.session).say_heights(to, &mut broken_picks, &mut unproven_picks);
                    let lost = |f: Option<&str>| {
                        broken_picks.iter().any(|b| Some(&*b.field) == f)
                            || unproven_picks.iter().any(|u| Some(&*u.field) == f)
                    };
                    let found = self.session.tied_heights(r, to, t);
                    for d in found.errors {
                        if !lost(d.field.as_deref()) {
                            push_unique(&mut diags, d);
                        }
                    }
                    for (field, sel) in tied_rows(&t.params) {
                        if let Some(z) = found.z.get(&sel).filter(|_| !lost(Some(&field))) {
                            tied.entry(whole.id.clone()).or_default().insert(field, *z);
                        }
                    }
                }
                let env = self.envs.get(&s.id);
                let own = tied.get(&whole.id);
                if let (Some(env), Some(tool)) = (env, self.session.tools.get(&t.tool)) {
                    let material = rs.and_then(|r| r.material.as_deref());
                    let rows = height_values(t, tool, material, env, own);
                    heights.insert(whole.id.clone(), rows);
                }
                for b in &broken_picks {
                    push_unique(&mut diags, b.diagnostic(&whole.name).on(&t.id));
                }
                for u in &unproven_picks {
                    push_unique(&mut diags, u.diagnostic(Some(&t.id)));
                }
                let result = self.session.result_for(hash);
                let has_error = diags.iter().any(|d| d.severity == Severity::Error)
                    || report.is_some_and(|r| r.state == JobState::Failed);
                let st = if !t.is_enabled() {
                    ToolpathStatus::Disabled
                } else if !broken_picks.is_empty() || !unproven_picks.is_empty() {
                    ToolpathStatus::Broken
                } else if blocked {
                    ToolpathStatus::Error
                } else if let Some(res) = &result {
                    stats.insert(t.id.clone(), *res.stats());
                    if diags.iter().any(|d| d.severity == Severity::Warning) {
                        ToolpathStatus::Warning
                    } else {
                        ToolpathStatus::Done
                    }
                } else if has_error {
                    ToolpathStatus::Error
                } else if self.session.old_result(&t.id).is_some() {
                    ToolpathStatus::Stale
                } else {
                    ToolpathStatus::NotCalculated
                };
                let (seen, drawn) = match st {
                    ToolpathStatus::Done | ToolpathStatus::Warning => (result, &mut paths),
                    ToolpathStatus::Stale | ToolpathStatus::Broken => {
                        let old = || self.session.old_result(&t.id);
                        (result.or_else(old), &mut stale_paths)
                    }
                    _ => (None, &mut paths),
                };
                if let Some(res) = &seen {
                    // A rotary toolpath is drawn wrapped round the part, to
                    // the display chord of the Setup's bodies (#44).
                    let rotary = cx.setup_kind == SetupKind::Rotary;
                    let lines = match self.lines.get(&t.id) {
                        Some((r, l)) if Arc::ptr_eq(r, res) && l.is_rotary() == rotary => l.clone(),
                        _ => {
                            let l = Arc::new(if rotary {
                                let chord = scenes.get(&s.id).map_or(0.05, |sc| sc.chord);
                                ToolpathLines::rotary(res, chord)
                            } else {
                                ToolpathLines::new(res)
                            });
                            self.lines.insert(t.id.clone(), (res.clone(), l.clone()));
                            l
                        }
                    };
                    drawn.insert(t.id.clone(), lines);
                }
                status.insert(t.id.clone(), st);
                diagnostics.insert(t.id.clone(), diags);
                if !broken_picks.is_empty() {
                    broken.insert(whole.id.clone(), broken_picks);
                }
            }
        }
        // All at once, with this graph; only what an edit changed is worked
        // out again (#123).
        let timed = paths.keys().map(String::as_str).collect();
        let mut times = self.session.time_estimates(&graph, &timed);
        // The toolpaths with a list of tools, from their parts.
        for (id, made) in &parts {
            let ids = || made.iter().map(|t| t.id.as_str());
            let all: Vec<ToolpathStatus> = ids().map(|p| status[p]).collect();
            let st = status_of_all(&all);
            status.insert(id.clone(), st);
            let told: Vec<&[Diagnostic]> = ids().map(|p| &*diagnostics[p]).collect();
            let told = told_by_all(id, &told);
            diagnostics.insert(id.clone(), told);
            if let Some(sum) = ids().map(|p| times.get(p)).sum() {
                times.insert(id.clone(), sum);
            }
            let sum = (ids().map(|p| stats.get(p).copied())).reduce(|a, b| {
                let (a, b) = (a?, b?);
                Some(PathStats {
                    cut_length: a.cut_length + b.cut_length,
                    rapid_length: a.rapid_length + b.rapid_length,
                    bounds: a.bounds.union(&b.bounds),
                })
            });
            if let Some(sum) = sum.flatten() {
                stats.insert(id.clone(), sum);
            }
        }
        let mut sims = BTreeMap::new();
        for s in &project.setups {
            let Some(r) = self.session.simulation(&s.id, &self.sim_settings) else {
                self.sim_views.remove(&s.id);
                continue;
            };
            let view = match self.sim_views.get(&s.id) {
                Some(v) if Arc::ptr_eq(&v.result, &r) => v.clone(),
                _ => {
                    let v = Arc::new(SimView::new(r, divided.project()));
                    self.sim_views.insert(s.id.clone(), v.clone());
                    v
                }
            };
            sims.insert(s.id.clone(), view);
        }
        let sim_of = |id: &str| sims.get(id).map(|v: &Arc<SimView>| v.result.clone());
        let current = |id: &str, of: &FitOf| {
            let now = project.inlay(id).and_then(|i| fit_of(i, sim_of));
            now.is_some_and(|now| now.same(of))
        };
        self.fits.retain(|id, (of, _)| current(id, of));
        let fits = (self.fits.iter())
            .map(|(id, (_, fit))| (id.clone(), fit.clone()))
            .collect();
        let setup_notes = (resolved.iter().flatten())
            .map(|r| (r.id.clone(), self.session.setup_notes(r)))
            .collect();
        let mut warnings = self.session.warnings.clone();
        warnings.extend(self.frame_errors.values().cloned());
        warnings.extend(no_half);
        Snapshot {
            revision,
            path: self.path.clone(),
            project,
            parts,
            runs,
            tools: self.session.tools.clone(),
            machines: self.session.machine_choices(),
            machine_defs: self
                .session
                .library
                .entries()
                .iter()
                .filter(|e| e.kind == fluut_model::library::DefKind::Machine)
                .cloned()
                .collect(),
            templates: self.session.library.template_infos(),
            post_defs: self
                .session
                .library
                .entries()
                .iter()
                .filter(|e| e.kind == fluut_model::library::DefKind::Post)
                .cloned()
                .collect(),
            tool_entries: self
                .session
                .library
                .tool_entries()
                .into_iter()
                .cloned()
                .collect(),
            posts: self.posts.choices(&self.session.library).to_vec(),
            posts_loaded: self.posts.loaded(),
            post: self.session.post_in_use().ok(),
            machine_post: self
                .session
                .project_machine()
                .ok()
                .and_then(|m| m.fields.post),
            warnings,
            setup_notes,
            status,
            diagnostics,
            stats,
            scenes,
            artwork,
            lying,
            all_bodies,
            paths,
            stale_paths,
            edit_error: self.edit_error.clone(),
            edits: 0,
            waiting: self.session.waiting_edits(),
            times,
            times_worked: self.session.times_worked_out(),
            sims,
            fits,
            dirty: self.session.is_dirty(),
            read_only: self.session.is_read_only(),
            can_undo: self.session.can_undo(),
            can_redo: self.session.can_redo(),
            undo_label: self.session.undo_label(),
            undo_labels: self.session.undo_labels(),
            redo_labels: self.session.redo_labels(),
            undo_ids: self.session.history_ids().0,
            redo_ids: self.session.history_ids().1,
            links: self.links(),
            linked_files: self.session.linked_files(),
            built_in_files: self.session.built_in_files().clone(),
            built_in_watched: self.session.built_in_watched().to_vec(),
            broken,
            unproven,
            tied,
            heights,
            pick_sources: self.pick_sources.clone(),
            rotary_clamp: self
                .session
                .project_machine()
                .is_ok_and(|m| m.turning_axis().is_some_and(|a| a.clamp.is_some())),
        }
    }

    /// The linked models of the project, with what their files say.
    fn links(&self) -> Vec<LinkView> {
        self.session
            .project
            .geometry
            .iter()
            .filter_map(|g| {
                let link = g.link.as_ref()?;
                let loaded = self.session.store.source(&g.id);
                let info = loaded.and_then(|s| s.link.as_ref());
                Some(LinkView {
                    source: g.id.clone(),
                    path: g.path.clone(),
                    source_id: link.source_id.clone(),
                    revision: link.revision.clone(),
                    app: info.and_then(|i| i.app.clone()),
                    app_version: info.and_then(|i| i.app_version.clone()),
                    saved: loaded.and_then(|s| s.modified),
                    params: info.map_or_else(Vec::new, |i| {
                        i.params
                            .iter()
                            .map(|p| (p.name.clone(), p.value.clone(), p.unit.clone()))
                            .collect()
                    }),
                    material: info.and_then(|i| i.material.clone()),
                    part_number: info.and_then(|i| i.part_number.clone()),
                })
            })
            .collect()
    }
}

/// The current UTC date and time (`yyyy-mm-dd`, `hh:mm:ss`) for the post
/// header, as `fluut post` uses when none is given.
pub fn now_utc() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        format!("{y:04}-{m:02}-{d:02}"),
        format!("{:02}:{:02}:{:02}", rem / 3600, rem / 60 % 60, rem % 60),
    )
}

pub mod watch;

#[cfg(test)]
pub(crate) mod tests;
