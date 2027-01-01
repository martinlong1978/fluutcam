// SPDX-License-Identifier: MIT OR Apache-2.0

//! The session (D01 §5): one project, its definitions and geometry, the
//! result cache, and calculation and post jobs.

use crate::artwork::Lying;
use crate::builtins::{BuiltinFile, Builtins, Loaded};
use crate::cache::{DiskCache, Index};
use crate::fixture::clear::Clear;
use crate::frame::SetupFrame;
use crate::graph::{Graph, NodeId};
use crate::lock::{LockError, ProjectLock};
use crate::names::Outcome as PickOutcome;
use crate::plan::Divided;
use crate::prints::{Finder, print_of, turned_round};
use crate::reimport::{
    MatchedBy, Matching, ReimportReport, Unmatched, follow_corner, height_may_follow, match_bodies,
    references,
};
use crate::sim::{DropPart, SimNote, SimResult, SimSettings, assembly, feeds, kinematics};
use crate::store::{LoadedSource, ModelStore};
use crate::unproven::{CHANGED, put_back};
use crate::watch::{LinkedFile, Stamps};
use fluut_cam::control::{Back, Moved};
use fluut_cam::geometry::{SetupBody, SetupGeometry};
use fluut_cam::stock::{LayeredStock, Profile, StockFrame, Sweep};
use fluut_cam::{RotaryAxisInfo, RotaryInfo, StrategyInput};
use fluut_model::document::{Document, Outcome};
use fluut_model::edit::{Edit, EditError};
use fluut_model::hash::sha256_hex;
use fluut_model::journal::{Journal, Record, Waiting, file_hash, journal_path, recover};
use fluut_model::library::{DefKind, LayerKind, Library};
use fluut_model::machine::{BUILTIN_MACHINES, Direction, Machine, ZProbe};
use fluut_model::picks::{PickKey, PickMove, PickPrint, picks};
use fluut_model::project::{
    BodyEntry, Link, Project, SetupKind, StockSpec, Toolpath, plan_id, read,
};
use fluut_model::resolve::{Coolant, DrillCycle, HeightEnv, resolve};
use fluut_model::setup::{ResolvedSetup, resolve_all};
use fluut_model::tools::{BUILTIN_TOOLS, Tool, ToolLibrary, ToolStore};
use fluut_model::validate::{CycleSet, PostCaps, ValidateCx, validate};
use fluut_model::{DefError, DefRef, DefStore, Diagnostic, Severity};
use fluut_path::{PathStats, ToolpathResult};
use fluut_post::{
    CompiledPost, Feeds, MachineInfo, Post, PostJob, PostOutput, Provenance, RotaryLetter,
    RotaryOut, SetupJob, ToolInfo, ToolpathJob, post::CycleName, resolve_post,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub mod apart;
mod inlay_fit;
mod inlays;
mod model_notes;
mod program;
mod sizes;
mod table;
mod travel;

pub use inlay_fit::{Contact, InlayFit, SectionPoint};
pub use inlays::INLAY_CHECKS;
pub use program::{PROGRAM_CHECKS, SetupCheck, SimState, is_machine_risk, machine_risks};

/// What to calculate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Targets {
    All,
    Toolpaths(Vec<String>),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum JobState {
    /// Calculated now, or taken from the cache.
    Done {
        cached: bool,
    },
    Failed,
    /// Disabled toolpath.
    Skipped,
    /// A named pick is no longer in the model (spec 03 §3.5 item 4), or a
    /// pick may mean something else since the file changed (item 5): the
    /// toolpath is refused until it is picked again or confirmed.
    Broken,
    /// Stopped by its monitor; the toolpaths after it are not reported.
    Cancelled,
}

/// The outcome of one calculation job.
#[derive(Clone, PartialEq, Debug)]
pub struct JobReport {
    pub job: u64,
    pub toolpath: String,
    pub state: JobState,
    pub diagnostics: Vec<Diagnostic>,
    pub stats: Option<PathStats>,
}

/// Values for the post output that do not come from the project.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PostOptions {
    pub date: String,
    pub time: String,
    pub notes: String,
}

/// The post a project's programs are written with (#69).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PostInUse {
    /// `id@major`.
    pub reference: String,
    /// It is the machine's own post: none is chosen in the project.
    pub from_machine: bool,
}

/// The files of a program of `count` files whose first is `first`:
/// `out.ngc`, `out.2.ngc`, `out.3.ngc`, ….
pub fn post_files(first: &Path, count: usize) -> Vec<PathBuf> {
    (1..=count).map(|n| post_file(first, n)).collect()
}

/// File `n` of the program whose first file is `first`.
fn post_file(first: &Path, n: usize) -> PathBuf {
    if n <= 1 {
        return first.to_path_buf();
    }
    let stem = first
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    first.with_file_name(match first.extension() {
        Some(e) => format!("{stem}.{n}.{}", e.to_string_lossy()),
        None => format!("{stem}.{n}"),
    })
}

/// The files in the folder that go on with the names of [`post_files`],
/// without a gap: an earlier program with more files left them there (#182).
/// Run in order with the new ones, they would cut with old depths.
pub fn leftover_files(first: &Path, count: usize) -> Vec<PathBuf> {
    (count.max(1) + 1..)
        .map(|n| post_file(first, n))
        .take_while(|f| f.is_file())
        .collect()
}

/// Where definitions come from besides the built-in layer.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct OpenOptions {
    /// Extra tool library files, loaded after the project's `tools/`.
    pub tool_files: Vec<PathBuf>,
    /// The user definition folder (`posts/`, `machines/`, `templates/`,
    /// `tools/`); none when `None`.
    pub user_dir: Option<PathBuf>,
    /// Read and write results in `<project>.fluut-cache/` (D06 §7.5).
    pub cache: bool,
    /// Record edits in `<project>.fluut-autosave` (D06 §7.3).
    pub journal: bool,
    /// Replay a journal left for this project file by a crash.
    pub recover: bool,
    /// Take the project's lock, `<project>.lock` (spec 01 §1.9, D06 §7.4):
    /// opening fails with `model.project.locked` while another FluutCAM has
    /// the project open. A stale lock is taken over.
    pub lock: bool,
    /// With `lock`: also take a lock that cannot be checked (another
    /// computer, on a file system without file locks). Never a held one.
    pub take_over: bool,
    /// Open without the lock, for another FluutCAM has the project: no
    /// journal, no recovery, results read from the cache but not written,
    /// and Save refused (Save as to another file works).
    pub read_only: bool,
}

/// The built-in layer: posts and machines embedded in the binary.
pub fn builtin_library() -> Library {
    let mut l = Library::new();
    for (id, text) in fluut_post::builtin::BUILTIN_POSTS {
        l.add(DefKind::Post, LayerKind::BuiltIn, id, text)
            .unwrap_or_else(|e| panic!("built-in post {id}: {e}"));
    }
    for (id, text) in BUILTIN_MACHINES {
        l.add(DefKind::Machine, LayerKind::BuiltIn, id, text)
            .unwrap_or_else(|e| panic!("built-in machine {id}: {e}"));
    }
    for (id, text) in BUILTIN_TOOLS {
        let (lib, _) =
            ToolLibrary::parse(text).unwrap_or_else(|e| panic!("built-in tools {id}: {e}"));
        l.add_tools(LayerKind::BuiltIn, lib)
            .unwrap_or_else(|e| panic!("built-in tools {id}: {e}"));
    }
    l
}

/// The layers below those of a project: the shipped definitions, with the
/// files that the user changed, and the user folder `user`.
fn base_layers(user: Option<&Path>) -> Loaded {
    let Some(u) = user else {
        return Loaded {
            library: builtin_library(),
            ..Loaded::default()
        };
    };
    let mut l = Builtins::in_user_dir(u).load();
    l.findings.extend(l.library.load_dir(u, LayerKind::User));
    l
}

#[derive(Clone, Debug)]
struct Cached {
    result: Arc<ToolpathResult>,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Debug)]
pub struct Session {
    pub project: Project,
    /// The project as last saved or opened, for [`Session::is_dirty`].
    pub(crate) saved: Project,
    /// Directory of the project file; geometry paths are relative to it.
    pub dir: PathBuf,
    pub store: ModelStore,
    /// Posts, machines, templates and tool libraries (D06 §4.1).
    pub library: Library,
    /// The library's tools, all layers merged.
    pub tools: ToolStore,
    /// Load findings: project warnings, tool libraries, geometry.
    pub warnings: Vec<Diagnostic>,
    /// The project file, when the session has one.
    pub path: Option<PathBuf>,
    /// The `tool_libraries` references the project-layer tool libraries
    /// were loaded for; a change in `project` loads them again.
    pub(crate) tool_refs: Vec<String>,
    /// Tool library files from the command line, loaded after the
    /// project's own (`--tools`).
    pub(crate) extra_tool_files: Vec<PathBuf>,
    /// The user definition folder this session loaded (D06 §4.1), read
    /// again by [`Session::reload_definitions`].
    pub(crate) user_dir: Option<PathBuf>,
    /// The shipped definitions in the user folder, and their files as read.
    built_in: (Arc<Vec<BuiltinFile>>, Vec<LinkedFile>),
    cache: BTreeMap<String, Cached>,
    disk: Option<DiskCache>,
    /// Undo history and journal; kept in step with `project` by `apply`.
    doc: Document,
    /// What the machining times were worked out from (#123).
    pub(crate) times: crate::times::TimeMemo,
    /// Results calculated (not taken from a cache) in this session.
    pub calculated: usize,
    /// The project's lock while the session holds it.
    lock: Option<ProjectLock>,
    /// Opened read-only: another FluutCAM has the project.
    read_only: bool,
    /// Whether Save as takes the new file's lock (sessions opened with
    /// `lock` or `read_only`).
    locking: bool,
    next_job: u64,
    /// The last simulation of each Setup, with the key it was made for.
    sims: BTreeMap<String, (String, Arc<SimResult>)>,
    /// The last result of each toolpath, kept for viewing once it is stale
    /// or broken. Never an input to anything: [`Session::result`] is.
    pub(crate) last: BTreeMap<String, Arc<ToolpathResult>>,
    /// The node hash of each toolpath's last result, as the cache folder's
    /// index has it. It also names toolpaths deleted in this session, for
    /// undo; [`Session::save`] leaves those out of the file.
    index: Index,
    /// Where each pick lost by a re-import was, by pick id.
    pub(crate) places: BTreeMap<String, [f64; 3]>,
    /// Model versions replaced by re-imports, `(source id, version)`, for
    /// undo and redo.
    pub(crate) history: Vec<(String, LoadedSource)>,
    /// Fingerprints of the loaded faces, edges and bodies that are picked,
    /// by file hash, unit and id ([`Session::print_now`]).
    pub(crate) print_memo: Mutex<PrintMemo>,
}

/// See [`Session::print_memo`].
pub(crate) type PrintMemo = BTreeMap<(String, Option<String>, String), Option<PickPrint>>;

impl Session {
    pub fn new(project: Project, dir: PathBuf, store: ModelStore, library: Library) -> Session {
        Session {
            tool_refs: project.tool_libraries.clone(),
            extra_tool_files: Vec::new(),
            user_dir: None,
            built_in: Default::default(),
            doc: Document::new(project.clone()),
            saved: project.clone(),
            project,
            dir,
            store,
            tools: library.tools(),
            library,
            path: None,
            disk: None,
            calculated: 0,
            times: Default::default(),
            lock: None,
            read_only: false,
            locking: false,
            warnings: Vec::new(),
            cache: BTreeMap::new(),
            next_job: 1,
            sims: BTreeMap::new(),
            last: BTreeMap::new(),
            index: Index::new(),
            places: BTreeMap::new(),
            history: Vec::new(),
            print_memo: Mutex::default(),
        }
    }

    /// Opens a project file. Tool libraries come from `tools/*.toml` beside
    /// the project, then from the files the project lists in
    /// `tool_libraries`, then from `tool_files` (later ids replace earlier
    /// ones; D06 §7.2.1).
    pub fn open(path: &Path, tool_files: &[PathBuf]) -> Result<Session, Vec<Diagnostic>> {
        Session::open_with(
            path,
            &OpenOptions {
                tool_files: tool_files.to_vec(),
                ..OpenOptions::default()
            },
        )
    }

    /// Opens a project file with the definition layers of `opts`: built-in,
    /// then the user folder, then the folders beside the project.
    pub fn open_with(path: &Path, opts: &OpenOptions) -> Result<Session, Vec<Diagnostic>> {
        // The lock comes first: the file read below is the one locked.
        let lock = if opts.lock && !opts.read_only {
            Some(ProjectLock::acquire(path, opts.take_over).map_err(|e| vec![locked(path, &e)])?)
        } else {
            None
        };
        if let Some(o) = lock.as_ref().and_then(|l| l.took_over.as_ref()) {
            log::info!(
                "took over the lock of {} left by FluutCAM: {}",
                path.display(),
                o.describe()
            );
        }
        let bytes = std::fs::read(path).map_err(|e| {
            vec![Diagnostic::error(
                "model.project.load",
                format!("cannot read {}: {e}", path.display()),
            )]
        })?;
        let loaded = read(&String::from_utf8_lossy(&bytes)).map_err(|e| {
            vec![Diagnostic::error(
                "model.project.load",
                format!("{}: {e}", path.display()),
            )]
        })?;
        let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let mut warnings: Vec<Diagnostic> = loaded
            .warnings
            .into_iter()
            .map(|w| Diagnostic::warning("model.project.warning", w))
            .collect();
        let base = base_layers(opts.user_dir.as_deref());
        let mut library = base.library;
        warnings.extend(base.findings);
        warnings.extend(library.load_dir(&dir, LayerKind::Project));
        warnings.extend(library.load_tool_references(
            &dir,
            &loaded.project.tool_libraries,
            LayerKind::Project,
        ));
        for f in &opts.tool_files {
            warnings.extend(library.load_tools_file(f, LayerKind::Project));
        }
        let mut store = ModelStore::new();
        for g in &loaded.project.geometry {
            warnings.extend(store.load(g, &dir));
        }
        let mut s = Session::new(loaded.project, dir, store, library);
        s.extra_tool_files = opts.tool_files.clone();
        s.user_dir = opts.user_dir.clone();
        s.built_in = (base.files, base.watched);
        s.path = Some(path.to_owned());
        s.add_missing_prints();
        s.lock = lock;
        s.read_only = opts.read_only;
        s.locking = opts.lock || opts.read_only;
        if opts.cache {
            let disk = DiskCache::for_project(path);
            s.index = disk.index();
            s.disk = Some(disk);
        }
        let hash = file_hash(&bytes);
        // Read the old journal before a new one replaces it. A read-only
        // session leaves the journal to the project's owner.
        let records = if opts.recover && !opts.read_only {
            recover(&journal_path(path), &hash).ok().flatten()
        } else {
            None
        };
        if opts.journal && !opts.read_only {
            let j = Journal::create(&journal_path(path), &hash).map_err(|e| {
                vec![Diagnostic::error(
                    "model.journal.create",
                    format!("{}: {e}", journal_path(path).display()),
                )]
            })?;
            let doc = std::mem::replace(&mut s.doc, Document::new(Project::new("", "")));
            s.doc = doc.with_journal(j);
        }
        if let Some(records) = records {
            // Replayed through the new journal, so a second crash keeps them.
            // Edits that still waited come last, and are made as new ones.
            let done = records
                .iter()
                .position(|r| matches!(r, Record::Waiting(..)))
                .unwrap_or(records.len());
            let mut n = s.doc.replay(&records[..done]);
            s.project = s.doc.project().clone();
            // Replayed imports and tool library references need their
            // files loaded, as after an undo.
            s.sync_store();
            s.sync_tool_libraries();
            for r in &records[done..] {
                if let Record::Waiting(_, e) = r {
                    n += usize::from(s.apply(e.clone()).is_ok());
                }
            }
            warnings.append(&mut s.warnings);
            warnings.push(Diagnostic::warning(
                "model.journal.recovered",
                format!("recovered {n} of {} unsaved changes", records.len()),
            ));
        }
        let unknown = s.machine_errors();
        if !unknown.is_empty() {
            return Err(unknown);
        }
        warnings.extend(s.follow_changed_files());
        s.warnings = warnings;
        s.name_changed_files();
        Ok(s)
    }

    /// A session on a project without a file yet, with the definitions of
    /// FluutCAM, of the user folder `user_dir` and, with `dir`, of the
    /// folder that the project will be in.
    pub fn start(project: Project, dir: Option<PathBuf>, user_dir: Option<&Path>) -> Session {
        let mut base = base_layers(user_dir);
        if let Some(d) = &dir {
            let found = base.library.load_dir(d, LayerKind::Project);
            base.findings.extend(found);
        }
        let dir = dir.unwrap_or_default();
        let mut s = Session::new(project, dir, ModelStore::new(), base.library);
        s.user_dir = user_dir.map(Path::to_owned);
        s.built_in = (base.files, base.watched);
        s.warnings = base.findings;
        s
    }

    /// How many unsaved changes a crash left for the project file at
    /// `path`, if any (D06 §7.3: offered on open).
    pub fn pending_recovery(path: &Path) -> Option<usize> {
        let bytes = std::fs::read(path).ok()?;
        recover(&journal_path(path), &file_hash(&bytes))
            .ok()
            .flatten()
            .map(|r| r.len())
    }

    /// Throws away what a crash left for the project file at `path`: the
    /// user chose to. The project file is not touched.
    pub fn discard_recovery(path: &Path) -> std::io::Result<()> {
        fluut_model::journal::discard(&journal_path(path))
    }

    /// Starts the journal for a session that was started without one, such
    /// as a new project (`OpenOptions::journal` does this at open). Does
    /// nothing when the journal is on or the session has no project file.
    pub fn start_journal(&mut self) -> Result<(), Diagnostic> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        if self.doc.journal_mut().is_some() {
            return Ok(());
        }
        let target = journal_path(&path);
        let fail = |e: &dyn std::fmt::Display| {
            Diagnostic::error("model.journal.create", format!("{}: {e}", target.display()))
        };
        let bytes = std::fs::read(&path).map_err(|e| fail(&e))?;
        let j = Journal::create(&target, &file_hash(&bytes)).map_err(|e| fail(&e))?;
        self.sync_doc();
        let doc = std::mem::replace(&mut self.doc, Document::new(Project::new("", "")));
        self.doc = doc.with_journal(j);
        Ok(())
    }

    /// Where edits that wait for their turn are written down, while the
    /// session has a journal (#154).
    pub fn waiting_edits(&mut self) -> Option<Waiting> {
        self.doc.journal_mut().map(|j| j.waiting())
    }

    /// The waiting edits up to number `n` have been applied or refused. An
    /// error is not fatal: a recovery would then make them again.
    pub fn settle_waiting(&mut self, n: u64) -> std::io::Result<()> {
        self.doc.journal_mut().map_or(Ok(()), |j| j.settle(n))
    }

    pub(crate) fn doc_journal_mut(&mut self) -> Option<&mut Journal> {
        self.doc.journal_mut()
    }

    /// Writes the journal to disk if its records are older than a second
    /// (D06 §7.3: at most one `fsync` a second). `now_ms` is any
    /// increasing clock. An error is not fatal: the records are in the
    /// file, only not yet forced to the disk.
    pub fn sync_journal(&mut self, now_ms: u64) -> std::io::Result<bool> {
        match self.doc.journal_mut() {
            Some(j) => j.sync_if_due(now_ms),
            None => Ok(false),
        }
    }

    /// Ends the session and removes its journal: the project is closed
    /// without saving what is left of its changes (the user chose Don't
    /// save), or has none. A session that is only dropped, as after a
    /// crash, leaves the journal for the next start to offer.
    pub fn close(mut self) {
        if let Some(j) = self.doc_journal_take() {
            let path = j.path();
            drop(j);
            let _ = fluut_model::journal::discard(&path);
        }
        // Dropping the session releases the lock.
    }

    /// Whether the session was opened read-only, because another FluutCAM
    /// has the project open (spec 01 §1.9).
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// The lock the session holds on its project file, if any.
    pub fn project_lock(&self) -> Option<&ProjectLock> {
        self.lock.as_ref()
    }

    /// Makes the session hold `lock`, the lock of its project file (taken
    /// before a new project is written). Save as then locks the new file.
    pub fn attach_lock(&mut self, lock: ProjectLock) {
        self.lock = Some(lock);
        self.read_only = false;
        self.locking = true;
    }

    /// Starts the result cache for a new project, as
    /// [`OpenOptions::cache`] does at open. Does nothing when the cache is
    /// on or the session has no project file. A folder left by another
    /// project of that name loses its index: those results are not this
    /// project's.
    pub fn start_cache(&mut self) {
        if let (None, Some(path)) = (&self.disk, &self.path) {
            let disk = DiskCache::for_project(path);
            let other = disk.index() != self.index;
            self.disk = Some(disk);
            if other {
                self.write_index(&self.index);
            }
        }
    }

    /// Takes the results of the project's toolpaths that are saved in the
    /// result cache and still current, so a project opens with them (OQ-03).
    /// One report per enabled toolpath taken, in project order.
    ///
    /// A toolpath without a current result gets the one the cache's index
    /// names as its last, for [`Session::last_result`] only (#109): it stays
    /// stale. A file that is missing, damaged or from another FluutCAM
    /// version is not used: its toolpath is not calculated.
    pub fn load_results(&mut self) -> Vec<JobReport> {
        let Some(disk) = self.disk.clone() else {
            return Vec::new();
        };
        if !disk.dir().is_dir() {
            return Vec::new();
        }
        let graph = self.graph();
        let project = self.divided().project().clone();
        let resolved = resolve_all(&project);
        let saved = std::mem::take(&mut self.index);
        let mut reports = Vec::new();
        for (s, rs) in project.setups.iter().zip(&resolved) {
            for t in &s.toolpaths {
                let Some(hash) = graph.hash(&NodeId::Result(t.id.clone())) else {
                    continue;
                };
                if !self.take_saved(&disk, hash) {
                    // Kept under its own hash, so it is no result of the
                    // toolpath as it is now.
                    if let Some(old) = saved.get(&t.id)
                        && self.take_saved(&disk, old)
                    {
                        let r = self.cache[old].result.clone();
                        self.set_last(&t.id, old, r);
                    }
                    continue;
                }
                let c = self.cache[hash].clone();
                self.set_last(&t.id, hash, c.result.clone());
                if !t.is_enabled() {
                    continue;
                }
                let stats = Some(*c.result.stats());
                let mut diagnostics = c.diagnostics;
                if let Ok(rs) = rs {
                    self.machine_checks(t, rs, &mut diagnostics);
                }
                let job = self.next_job;
                self.next_job += 1;
                reports.push(JobReport {
                    job,
                    toolpath: t.id.clone(),
                    state: JobState::Done { cached: true },
                    diagnostics,
                    stats,
                });
            }
        }
        // Entries of toolpaths that are gone, or whose file is no use, go
        // now: a later toolpath must not find another one's result.
        if saved.keys().any(|id| !self.index.contains_key(id)) {
            self.write_index(&self.index);
        }
        self.add_model_warnings(&mut reports);
        self.add_program_warnings(&mut reports);
        self.add_table_warnings(&mut reports);
        self.add_travel_warnings(&mut reports);
        reports
    }

    /// Whether the result for `hash` is in memory, after reading it from
    /// the cache folder if it is not.
    fn take_saved(&mut self, disk: &DiskCache, hash: &str) -> bool {
        if !self.cache.contains_key(hash) {
            let Some((result, diagnostics)) = disk.get(hash) else {
                return false;
            };
            self.cache.insert(
                hash.to_owned(),
                Cached {
                    result: Arc::new(result),
                    diagnostics,
                },
            );
        }
        true
    }

    /// Makes `r`, the result for `hash`, the last one of toolpath `id`.
    /// Whether that is a change.
    fn set_last(&mut self, id: &str, hash: &str, r: Arc<ToolpathResult>) -> bool {
        self.last.insert(id.to_owned(), r);
        self.index
            .insert(id.to_owned(), hash.to_owned())
            .is_none_or(|h| h != hash)
    }

    /// As [`Session::set_last`] for a calculation, with the index file. The
    /// result's own file is written before.
    fn calculated_last(&mut self, id: &str, hash: &str, r: Arc<ToolpathResult>) {
        if self.set_last(id, hash, r) {
            self.write_index(&self.index);
        }
    }

    /// Writes `index` to the cache folder; a read-only session does not.
    /// Without it, old results are not shown: nothing else depends on it.
    fn write_index(&self, index: &Index) {
        if let Some(d) = self.disk.as_ref().filter(|_| !self.read_only)
            && let Err(e) = d.put_index(index)
        {
            log::info!(
                "result cache: cannot write {}: {e}",
                d.index_file().display()
            );
        }
    }

    /// After a change of the project or its tools: every toolpath with a
    /// current result has that one as its last. So undo takes the last
    /// result back with it, and a copy that is up to date has its own.
    fn keep_last(&mut self) {
        if self.cache.is_empty() {
            return;
        }
        let graph = self.graph();
        for (k, n) in &graph.nodes {
            if let NodeId::Result(id) = k
                && let Some(r) = self.cache.get(&n.hash).map(|c| c.result.clone())
            {
                self.set_last(id, &n.hash, r);
            }
        }
    }

    /// The project with each toolpath with several tools divided into its
    /// parts (D19 §4.2). All that is calculated, simulated or posted takes
    /// its toolpaths from here, and none from [`Session::project`].
    pub fn divided(&self) -> Divided<'_> {
        Divided::new(&self.project, &self.tools)
    }

    /// The ids of the toolpaths that have a result: of a plan, its parts.
    fn toolpath_ids(&self) -> BTreeSet<String> {
        let divided = self.divided();
        let all = divided.project().setups.iter();
        let all = all.flat_map(|s| s.toolpaths.iter());
        all.map(|t| t.id.clone()).collect()
    }

    /// The ids a new toolpath may not take: those of the project, and those
    /// of toolpaths deleted in this session, whose results undo brings back.
    pub(crate) fn taken_ids(&self) -> BTreeSet<String> {
        let project = self.project.ids().map(str::to_owned);
        let index = self.index.keys().map(|id| plan_id(id).to_owned());
        project.chain(index).collect()
    }

    /// Replaces the machine speed and feed checks in `diags`, a cached
    /// result's, with checks of the toolpath as it is now: they read feeds
    /// and speeds, which are not in the result's hash.
    fn machine_checks(
        &self,
        t: &fluut_model::project::Toolpath,
        rs: &ResolvedSetup,
        diags: &mut Vec<Diagnostic>,
    ) {
        diags.retain(|d| !MACHINE_CHECKS.contains(&d.code.as_str()));
        let Ok(m) = self.project_machine() else {
            return;
        };
        let Some(limits) = m.limits() else {
            return;
        };
        let cx = ValidateCx {
            material: rs.material.as_deref(),
            setup_kind: rs.kind,
            machine: Some(&limits),
            ..ValidateCx::of(&self.tools, t.tool_ref())
        };
        for d in validate(t, &cx) {
            if MACHINE_CHECKS.contains(&d.code.as_str()) {
                let d = if d.toolpath.is_some() { d } else { d.on(&t.id) };
                if !diags.contains(&d) {
                    diags.push(d);
                }
            }
        }
    }

    /// The depths of the V-carving `t`, or of the one whose flat areas it
    /// clears, that are below what the Sheet `r` allows.
    pub fn carving_too_deep(
        &self,
        r: &ResolvedSetup,
        divided: &Divided,
        t: &fluut_model::project::Toolpath,
    ) -> Vec<Diagnostic> {
        let v = divided.picks_of(t);
        let Some(tool) = self.tools.get(v.tool_ref()) else {
            return Vec::new();
        };
        let found = crate::sheet::carving_too_deep(r, v, tool);
        found.into_iter().map(|d| d.on(&t.id)).collect()
    }

    /// What is not sure about the model of Setup `r`, to be said at the Setup
    /// too: the import may be long ago. Now that is a size in a file without a
    /// unit (#191), and picks that may mean something else since the file
    /// changed (#178), which are errors.
    pub fn setup_notes(&self, r: &ResolvedSetup) -> Vec<Diagnostic> {
        let stock = match r.stock.as_ref().or(r.carried_stock.as_ref()) {
            Some(StockSpec::Body { body }) => Some(body),
            _ => None,
        };
        let used = |id: &String| {
            let own = r.geometry.bodies.as_ref();
            own.is_none_or(|b| b.contains(id)) || stock == Some(id)
        };
        let ids: Vec<String> = (self.store.sources())
            .filter(|(id, _)| self.source_is_for(r, id))
            .flat_map(|(_, s)| s.no_unit.iter().filter(|id| used(id)).cloned())
            .collect();
        let unproven = self.setup_unproven_picks(&r.id);
        let mut out: Vec<Diagnostic> = unproven.iter().map(|u| u.diagnostic(None)).collect();
        out.extend(crate::artwork::notes(&self.project, &self.store, r));
        if ids.is_empty() {
            return out;
        }
        out.push(Diagnostic::warning(
            "setup.geometry.unit_assumed",
            format!(
                "the file of {} names no unit of length, so millimetres are taken: compare the \
                 size with your design",
                crate::store::body_list(&ids)
            ),
        ));
        out
    }

    /// The lock Save as needs for `path`: none when the session does not
    /// lock, or already holds the lock of that file (`same`). The error
    /// `model.project.locked` when another FluutCAM has it open.
    pub(crate) fn lock_for_save_as(
        &self,
        path: &Path,
        same: bool,
    ) -> Result<Option<ProjectLock>, Diagnostic> {
        if !self.locking || (same && self.lock.is_some()) {
            return Ok(None);
        }
        ProjectLock::acquire(path, false)
            .map(Some)
            .map_err(|e| locked(path, &e))
    }

    /// After Save as to `path`: the new lock, if any, replaces the old one
    /// (released), the session is no longer read-only, and the result
    /// cache moves beside the new file with the current results in it.
    pub(crate) fn saved_as(&mut self, path: &Path, lock: Option<ProjectLock>) {
        if let Some(l) = lock {
            self.lock = Some(l);
        }
        self.read_only = false;
        if self.disk.is_some() {
            self.disk = Some(DiskCache::for_project(path));
            self.flush_results();
        }
    }

    /// Writes the current and the last results that the cache folder does
    /// not have yet, as after Save as into another folder, then the index.
    /// Returns the hashes the project still needs. Errors only cost time
    /// later.
    fn flush_results(&self) -> BTreeSet<String> {
        let Some(disk) = &self.disk else {
            return BTreeSet::new();
        };
        let ids = self.toolpath_ids();
        let mut index = self.index.clone();
        index.retain(|id, _| ids.contains(id));
        let mut wanted: BTreeSet<String> = index.values().cloned().collect();
        let graph = self.graph();
        wanted.extend(
            graph
                .nodes
                .iter()
                .filter(|(k, _)| matches!(k, NodeId::Result(_)))
                .map(|(_, n)| n.hash.clone()),
        );
        for hash in &wanted {
            if let Some(c) = self.cache.get(hash)
                && !disk.has(hash)
            {
                put(disk, hash, &c.result, &c.diagnostics);
            }
        }
        index.retain(|_, h| disk.has(h));
        if index != disk.index() {
            self.write_index(&index);
        }
        wanted
    }

    /// Applies an edit: one undo step, journalled when the journal is on
    /// (D01 §5: every mutation goes through here). Results whose inputs
    /// changed become stale through their hashes.
    /// Face and edge picks on a named model get their names in the same
    /// step (spec 02 §2.1). An edit that names a machine the library cannot
    /// load is refused (#95).
    pub fn apply(&mut self, edit: Edit) -> Result<Outcome, EditError> {
        self.check_machines(&edit)?;
        self.check_post(&edit)?;
        let edit = self.with_pick_names(edit);
        let edit = self.with_prints(edit);
        self.apply_as_is(edit)
    }

    /// [`Session::apply`] without naming picks.
    pub(crate) fn apply_as_is(&mut self, edit: Edit) -> Result<Outcome, EditError> {
        self.sync_doc();
        let before = self.toolpath_ids();
        let out = self.doc.apply(edit)?;
        self.project = self.doc.project().clone();
        self.sync_tool_libraries();
        // A new toolpath has no result yet, whatever had its id before.
        let mut dropped = false;
        for id in self.toolpath_ids().difference(&before) {
            self.last.remove(id);
            dropped |= self.index.remove(id).is_some();
        }
        if dropped {
            self.write_index(&self.index);
        }
        self.keep_last();
        self.name_changed_files();
        Ok(out)
    }

    /// Reads the shipped definitions of the user folder again, all kinds.
    /// Without a user folder they are the originals and stay.
    fn reload_built_in(&mut self) -> Vec<Diagnostic> {
        let Some(u) = &self.user_dir else {
            return Vec::new();
        };
        let l = Builtins::in_user_dir(u).load();
        self.library.set_built_in(l.library);
        self.tools = self.library.tools();
        self.built_in = (l.files, l.watched);
        l.findings
    }

    /// The shipped definitions with the state of their files, as last read;
    /// empty without a user folder.
    pub fn built_in_files(&self) -> &Arc<Vec<BuiltinFile>> {
        &self.built_in.0
    }

    /// The files of [`Session::built_in_files`] to look at for changes.
    pub fn built_in_watched(&self) -> &[LinkedFile] {
        &self.built_in.1
    }

    /// Reads the definitions again if a file of a shipped one is not what it
    /// was when it was read, so that a program is made with what the files
    /// say now. Returns whether it did.
    pub fn refresh_built_in(&mut self) -> bool {
        if Stamps::new().changed(&self.built_in.1, true).is_empty() {
            return false;
        }
        self.reload_definitions();
        self.reload_tool_libraries();
        true
    }

    /// Loads the tool libraries again: the user folder's `tools/`, then the
    /// project's `tools/`, the files the project lists and the command line
    /// files. Load findings replace the earlier tool library findings in
    /// `warnings`. Called when the list of references changes (an edit, undo
    /// or redo) and when the Tools window changed a file.
    pub fn reload_tool_libraries(&mut self) {
        self.library.remove_tool_libs(LayerKind::User);
        self.library.remove_tool_libs(LayerKind::Project);
        let mut found = self.reload_built_in();
        if let Some(u) = &self.user_dir {
            found.extend(self.library.load_tools_dir(u, LayerKind::User));
        }
        found.extend(self.library.load_tools_dir(&self.dir, LayerKind::Project));
        found.extend(self.library.load_tool_references(
            &self.dir,
            &self.project.tool_libraries,
            LayerKind::Project,
        ));
        for f in &self.extra_tool_files {
            found.extend(self.library.load_tools_file(f, LayerKind::Project));
        }
        self.tool_refs = self.project.tool_libraries.clone();
        self.tools = self.library.tools();
        self.warnings.retain(|d| {
            let of = ["project.tools.", "model.tools.", "def.builtin."];
            !of.iter().any(|c| d.code.starts_with(c))
        });
        self.warnings.extend(found);
        self.keep_last();
    }

    /// Loads the user-layer and project-layer posts, machines and templates
    /// again from the `posts`, `machines` and `templates` folders of the
    /// user folder and beside the project, so a file added while the
    /// project is open is found. Load findings replace
    /// the earlier definition findings in `warnings`.
    pub fn reload_definitions(&mut self) {
        self.library.remove_defs(LayerKind::User);
        self.library.remove_defs(LayerKind::Project);
        let mut found = self.reload_built_in();
        if let Some(u) = &self.user_dir {
            found.extend(self.library.load_defs_dir(u, LayerKind::User));
        }
        found.extend(self.library.load_defs_dir(&self.dir, LayerKind::Project));
        self.warnings.retain(|d| !d.code.starts_with("def."));
        self.warnings.extend(found);
        self.keep_last();
    }

    fn sync_tool_libraries(&mut self) {
        if self.tool_refs != self.project.tool_libraries {
            self.reload_tool_libraries();
        }
    }

    /// Opens an edit group: the edits until [`Session::end_group`] are one
    /// undo step (a script run, D12 §3.4).
    pub fn begin_group(&mut self, label: &str) {
        self.sync_doc();
        self.doc.begin_group(label);
    }

    /// Closes the group; its undo step, if it changed anything.
    pub fn end_group(&mut self) -> Option<Outcome> {
        self.sync_doc();
        self.doc.end_group()
    }

    /// Whether there is an edit to undo.
    pub fn can_undo(&self) -> bool {
        *self.doc.project() == self.project && self.doc.can_undo()
    }

    /// Whether there is an undone edit to redo.
    pub fn can_redo(&self) -> bool {
        *self.doc.project() == self.project && self.doc.can_redo()
    }

    /// The label of the edit that [`Session::undo`] would undo.
    pub fn undo_label(&self) -> Option<String> {
        (*self.doc.project() == self.project)
            .then(|| self.doc.undo_labels().next().map(str::to_owned))
            .flatten()
    }

    /// The labels of the undo steps, the newest first.
    pub fn undo_labels(&self) -> Vec<String> {
        if *self.doc.project() != self.project {
            return Vec::new();
        }
        self.doc.undo_labels().map(str::to_owned).collect()
    }

    /// The labels of the redo steps, the next first.
    pub fn redo_labels(&self) -> Vec<String> {
        if *self.doc.project() != self.project {
            return Vec::new();
        }
        self.doc.redo_labels().map(str::to_owned).collect()
    }

    /// What names each undo step and each redo step, in the order of
    /// [`Session::undo_labels`] and [`Session::redo_labels`].
    pub fn history_ids(&self) -> (Vec<u64>, Vec<u64>) {
        if *self.doc.project() != self.project {
            return (Vec::new(), Vec::new());
        }
        (self.doc.undo_ids().collect(), self.doc.redo_ids().collect())
    }

    pub fn undo(&mut self) -> Option<Outcome> {
        self.sync_doc();
        let out = self.doc.undo()?;
        self.project = self.doc.project().clone();
        self.restore_versions();
        self.sync_store();
        self.sync_tool_libraries();
        self.keep_last();
        self.name_changed_files();
        Some(out)
    }

    pub fn redo(&mut self) -> Option<Outcome> {
        self.sync_doc();
        let out = self.doc.redo()?;
        self.project = self.doc.project().clone();
        self.restore_versions();
        self.sync_store();
        self.sync_tool_libraries();
        self.keep_last();
        self.name_changed_files();
        Some(out)
    }

    /// Makes the model store hold the project's sources again after an undo
    /// or redo of an import: sources the project no longer lists are
    /// dropped, new ones are read from their files (problems go to
    /// `warnings`).
    fn sync_store(&mut self) {
        let gone: Vec<String> = self
            .store
            .sources()
            .map(|(id, _)| id.to_owned())
            .filter(|id| self.project.source(id).is_none())
            .collect();
        for id in gone {
            self.store.remove(&id);
        }
        for g in &self.project.geometry {
            if self.store.source(&g.id).is_none() {
                let d = self.store.load(g, &self.dir);
                self.warnings.extend(d);
            }
        }
    }

    /// A project changed directly (not through `apply`) starts a new
    /// history from its current state.
    fn sync_doc(&mut self) {
        if *self.doc.project() != self.project {
            let mut doc = Document::new(self.project.clone());
            if let Some(j) = self.doc_journal_take() {
                doc = doc.with_journal(j);
            }
            self.doc = doc;
        }
    }

    /// A new history from `p`; only before the journal starts.
    pub(crate) fn doc_restart(&mut self, p: Project) {
        self.doc = Document::new(p);
    }

    fn doc_journal_take(&mut self) -> Option<Journal> {
        let doc = std::mem::replace(&mut self.doc, Document::new(Project::new("", "")));
        doc.into_journal()
    }

    /// Saves the project to its file (atomic, with `.bak`; D06 §7.2),
    /// starts the journal afresh and removes cache files no longer needed
    /// (D06 §7.5).
    pub fn save(&mut self) -> Result<(), Diagnostic> {
        let path = self.path.clone().ok_or_else(|| {
            Diagnostic::error("model.project.save", "the session has no project file")
        })?;
        if self.read_only {
            return Err(Diagnostic::error(
                "model.project.read_only",
                format!(
                    "{} is open read-only, because another FluutCAM has it open: use Save as",
                    path.display()
                ),
            ));
        }
        if let Some(l) = &self.lock
            && !l.is_held()
        {
            return Err(Diagnostic::error(
                "model.project.locked",
                format!(
                    "{}: another FluutCAM took over this project's lock; use Save as",
                    path.display()
                ),
            ));
        }
        let saved = fluut_model::persist::save(&path, &self.project_for_file()).map_err(|e| {
            Diagnostic::error("model.project.save", format!("{}: {e}", path.display()))
        })?;
        self.saved = self.project.clone();
        if let Some(j) = self.doc.journal_mut() {
            j.reset(&file_hash(&saved.bytes)).map_err(|e| {
                Diagnostic::error(
                    "model.journal.reset",
                    format!("{}: {e}", j.path().display()),
                )
            })?;
        }
        let referenced = self.flush_results();
        if let Some(d) = &self.disk {
            // The project is saved; a cache folder that cannot be cleaned
            // only takes room.
            if let Err(e) = d.gc(&referenced, std::time::SystemTime::now()) {
                log::info!("result cache: cannot clean {}: {e}", d.dir().display());
            }
        }
        Ok(())
    }

    /// Re-reads geometry source `id` from its file and matches its
    /// entities to the ones loaded before (spec 03 §3.5). Named picks are
    /// found by name first, with an outcome each (`ReimportReport::picks`,
    /// D06 §5.1); a missing one leaves its toolpath broken. Matched
    /// selections are rewritten and the source's hash, link and body list
    /// updated, as one undo step. Unmatched selections are kept and
    /// reported. This is the update of a linked model.
    pub fn reimport(&mut self, id: &str) -> Result<ReimportReport, Vec<Diagnostic>> {
        self.reimport_from(id, None)
    }

    /// As [`Session::reimport`], reading `file` instead of the source's own
    /// file when given: the source then refers to `file` (relative to the
    /// project folder where they share one), in the same undo step. This is
    /// the update of a linked model from a file sent to another place.
    pub fn reimport_from(
        &mut self,
        id: &str,
        file: Option<&Path>,
    ) -> Result<ReimportReport, Vec<Diagnostic>> {
        let mut g = self.project.source(id).cloned().ok_or_else(|| {
            vec![Diagnostic::error(
                "model.geometry.missing",
                format!("geometry `{id}` is not in the project"),
            )]
        })?;
        let before = g.link.as_ref().map(|l| l.revision.clone());
        let old_hash = g.hash.clone();
        if let Some(f) = file {
            g.path = fluut_model::library::tool_ref_for(&self.dir, f);
        }
        let old_src = self.store.source(id).cloned();
        let old = old_src
            .as_ref()
            .map(|s| s.bodies.clone())
            .unwrap_or_default();
        let mut fresh = ModelStore::new();
        let mut diagnostics: Vec<Diagnostic> = fresh
            .load(&g, &self.dir)
            .into_iter()
            .filter(|d| {
                d.code != "model.geometry.changed" && d.code != "model.geometry.body_missing"
            })
            .collect();
        let Some(new) = fresh.source(id).cloned() else {
            return Err(diagnostics);
        };
        // Every pick of this source, and what it is in the new file. The old
        // model tells it for a pick that was right in it; else, and when the
        // file had changed before it was loaded, only the fingerprint does.
        let known = self.is_known_file(id);
        let same_file = known && old_src.as_ref().is_some_and(|s| s.hash == new.hash);
        let mut matching = if known {
            match_bodies(&old, &new.bodies)
        } else {
            Matching::default()
        };
        let finder = Finder::new(&new.bodies);
        let print_in_new = |n: &str| {
            print_of(&new.bodies, n).map(|p| PickPrint {
                source: Some(id.to_owned()),
                ..p
            })
        };
        let mut to: BTreeMap<PickKey, Option<String>> = BTreeMap::new();
        let mut prints: BTreeMap<PickKey, PickPrint> = BTreeMap::new();
        for k in picks(&self.project) {
            if self.source_of(&k) != Some(id) {
                continue;
            }
            // A curve of artwork is matched in the drawing. Its new id gets
            // the artwork back at the end.
            let (on, own) = match crate::artwork::split(&k.id) {
                Some((a, c)) => (Some(a.to_owned()), c.to_owned()),
                None => (None, k.id.clone()),
            };
            let was = (known && !self.is_doubtful(&k))
                .then(|| print_of(&old, &own))
                .flatten();
            let turned = |n: &str| {
                let edge = n.starts_with("e-") || k.field == "orientation";
                let now = print_of(&new.bodies, n);
                let pair = was.as_ref().zip(now.as_ref());
                edge && pair.is_some_and(|(a, b)| turned_round(a, b))
            };
            let stored = self.project.prints.get(&k);
            // Corners are matched one by one, when a height is tied to one.
            if was.is_some()
                && !matching.ids.contains_key(&own)
                && let Some(n) = follow_corner(&old, &new.bodies, &matching, &own)
            {
                matching.ids.insert(own.clone(), n);
            }
            let matched = matching.ids.get(&own).filter(|_| was.is_some());
            let by = was.as_ref().or(stored);
            let found = if same_file && !self.is_doubtful(&k) {
                Some(own.clone())
            } else if k.is_height() {
                let may = |n: &&(String, MatchedBy)| {
                    height_may_follow(&old, &new.bodies, &own, &n.0, n.1)
                };
                let safe = matched.filter(may).map(|(n, _)| n.clone());
                safe.or_else(|| finder.find_height(&own, by?))
            } else if let Some((n, _)) = matched {
                Some(n.to_owned()).filter(|n| !turned(n))
            } else {
                by.and_then(|p| finder.find(&own, p))
            };
            let print = match &found {
                Some(n) => print_in_new(n),
                // As it was: it fits nothing at this number.
                None => Some(PickPrint {
                    source: Some(id.to_owned()),
                    ..(stored.cloned().or(was)).unwrap_or_else(PickPrint::unknown)
                }),
            };
            if let Some(n) = &found {
                let by = (n.clone(), MatchedBy::Print);
                matching.ids.entry(own).or_insert(by);
            }
            if let Some(p) = print {
                prints.insert(k.clone(), p);
            }
            to.insert(k, found.map(|n| put_back(on.as_deref(), n)));
        }
        let known_old: &[SetupBody] = if known { &old } else { &[] };
        let (picks, pick_edits, by_name) = self.named_picks(known_old, &new.bodies, &matching, &to);
        let lost: Vec<&PickKey> = (to.iter())
            .filter(|(k, n)| n.is_none() && !by_name.contains(k))
            .map(|(k, _)| k)
            .collect();
        // In project order.
        let unmatched: Vec<Unmatched> = references(&self.project)
            .into_iter()
            .filter(|r| {
                let same = |k: &PickKey| (&k.owner, &k.field, &k.id) == (&r.owner, &r.field, &r.id);
                lost.iter().any(|k| same(k))
            })
            .collect();
        for p in &picks {
            let tp_name = self
                .project
                .toolpath(&p.owner)
                .map_or("", |(_, t)| t.name.as_str());
            diagnostics.extend(crate::linked::pick_diagnostic(p, tp_name));
        }
        for u in &unmatched {
            let d = Diagnostic::warning(
                "model.reimport.unmatched",
                format!(
                    "`{}` ({} of `{}`) cannot be found in the new {}; the selection is kept, and \
                     nothing is calculated with it until you pick again",
                    u.id, u.field, u.owner, g.path
                ),
            )
            .at(&u.field);
            let is_tp = self.project.toolpath(&u.owner).is_some();
            diagnostics.push(if is_tp { d.on(&u.owner) } else { d });
        }
        let mut ng = g.clone();
        ng.hash = Some(new.hash.clone());
        if let Some(l) = &new.link {
            ng.link = Some(Link {
                source_id: l.source_id.clone(),
                revision: l.revision.clone(),
            });
        }
        ng.bodies = new
            .bodies
            .iter()
            .map(|b| {
                let name = match &b.geom {
                    fluut_cam::geometry::BodyGeom::Brep(x) => x.name.clone(),
                    fluut_cam::geometry::BodyGeom::Wire(w) => w.name.clone(),
                };
                let old_name = g
                    .bodies
                    .iter()
                    .find(|e| matching.new_id(&e.id) == Some(&b.id))
                    .and_then(|e| e.name.clone());
                BodyEntry {
                    id: b.id.clone(),
                    name: if name.is_empty() {
                        old_name
                    } else {
                        Some(name)
                    },
                }
            })
            .collect();
        let moves: Vec<PickMove> = (to.iter())
            .filter_map(|(k, n)| Some((k, n.as_ref()?)))
            .filter(|(k, n)| **n != k.id && !by_name.contains(*k))
            .map(|(k, n)| PickMove {
                pick: k.clone(),
                to: n.clone(),
            })
            .collect();
        // The fingerprints of the picks as they are now. One found by name
        // may be several faces now.
        let mut after: BTreeMap<PickKey, PickPrint> = BTreeMap::new();
        for (mut k, p) in prints {
            if by_name.contains(&k) {
                continue;
            }
            if let Some(Some(n)) = to.get(&k) {
                k.id = n.clone();
            }
            after.insert(k, p);
        }
        for p in picks.iter().filter(|p| p.outcome != PickOutcome::Missing) {
            for n in &p.ids {
                let k = PickKey {
                    owner: p.owner.clone(),
                    field: p.field.clone(),
                    id: n.clone(),
                };
                after.extend(print_in_new(n).map(|x| (k, x)));
            }
        }
        let mut edits = vec![Edit::set_geometry(&ng)];
        if !moves.is_empty() {
            edits.push(Edit::MovePicks(moves));
        }
        // After the moves: these set the final picks of their fields.
        edits.extend(pick_edits);
        if !after.is_empty() {
            edits.push(Edit::SetPrints(after.into_iter().collect()));
        }
        let edit = Edit::Group {
            label: format!("Re-import {}", g.path),
            edits,
        };
        // Picks were named above from the new model; nothing more to name.
        self.apply_as_is(edit).map_err(|e| {
            vec![Diagnostic::error(
                "model.reimport.apply",
                format!("geometry `{id}`: {e}"),
            )]
        })?;
        if let Some(o) = old_src {
            self.keep_version(id, o);
        }
        self.store.insert(id, new);
        let head = format!("geometry `{id}`:");
        self.warnings
            .retain(|d| !(d.code == CHANGED && d.message.starts_with(&head)));
        for p in picks.iter().filter(|p| p.outcome == PickOutcome::Missing) {
            if let Some(at) = p.at {
                self.places.insert(p.id.clone(), at);
            }
        }
        let after = self
            .project
            .source(id)
            .and_then(|g| g.link.as_ref())
            .map(|l| l.revision.clone());
        let unchanged = old_hash.as_deref() == self.store.source(id).map(|s| s.hash.as_str());
        Ok(ReimportReport {
            source: id.to_owned(),
            path: g.path.clone(),
            revision_before: before,
            revision: after,
            unchanged,
            matching,
            unmatched,
            picks,
            diagnostics,
        })
    }

    /// The project's machine, resolved, by reference (#95: one machine per
    /// project).
    pub fn machines(&self) -> BTreeMap<String, Result<Machine, String>> {
        let m = self.project.machine.clone();
        let r = self.resolve_machine(&m);
        BTreeMap::from([(m, r)])
    }

    /// The machine `r` (`id@major`) from the library.
    pub fn resolve_machine(&self, r: &str) -> Result<Machine, String> {
        DefRef::parse(r)
            .map_err(|e| e.to_string())
            .and_then(|r| self.library.machine(&r).map_err(|e| e.to_string()))
    }

    /// The project's machine, which every Setup uses (#95). The error
    /// `project.machine.unknown` when the library cannot load it, as when
    /// its file was removed while the project is open.
    pub fn project_machine(&self) -> Result<Machine, Diagnostic> {
        let name = &self.project.machine;
        let r = DefRef::parse(name);
        r.and_then(|r| self.library.machine(&r)).map_err(|e| {
            let fix = match e {
                // The message says what to correct, and where.
                DefError::File(_) => "",
                _ => MACHINE_FIX,
            };
            let m = format!("the project's machine `{name}` cannot be loaded: {e}. {fix}");
            Diagnostic::error("project.machine.unknown", m.trim_end())
        })
    }

    /// Why the project cannot be used as it is: a machine the library
    /// cannot load (#95).
    pub fn machine_errors(&self) -> Vec<Diagnostic> {
        self.project_machine().err().into_iter().collect()
    }

    /// The post of the project's programs when none is named (#69): the one
    /// chosen in the project, else its machine's. The window, the command
    /// line and scripts all use it.
    pub fn post_in_use(&self) -> Result<PostInUse, Diagnostic> {
        if let Some(p) = &self.project.post {
            return Ok(PostInUse {
                reference: p.clone(),
                from_machine: false,
            });
        }
        let machine = self.project_machine()?;
        let reference = machine.fields.post.ok_or_else(|| {
            Diagnostic::error(
                "post.none",
                format!(
                    "no post is chosen, and the project's machine `{}` names none: choose a post",
                    self.project.machine
                ),
            )
        })?;
        Ok(PostInUse {
            reference,
            from_machine: true,
        })
    }

    /// What a program of the post `post` is made with besides the project:
    /// the post, the machine and the tools as they are now. It differs when
    /// a change in one of their files would make another program.
    pub fn definitions_key(&self, post: &str) -> String {
        let machine = self.project_machine();
        let r = DefRef::parse(post);
        let post = r.and_then(|r| {
            let store = self.library.mem_store(DefKind::Post);
            resolve_post(&store, &r, None)
        });
        let machine = machine.map(|m| (m.fields, m.resolved.changed));
        let post = post.map(|p| (p.table, p.changed));
        let divided = self.divided();
        let paths = divided.project().setups.iter().flat_map(|s| &s.toolpaths);
        let tools: BTreeMap<&str, Option<&Tool>> = paths
            .map(|t| (t.tool_ref(), self.tools.get(t.tool_ref())))
            .collect();
        sha256_hex(format!("{post:?}\n{machine:?}\n{tools:?}").as_bytes())
    }

    /// Refuses an edit that chooses a post the library cannot load.
    fn check_post(&self, edit: &Edit) -> Result<(), EditError> {
        match edit {
            Edit::SetPost(Some(p)) => {
                let cannot = |e: String| EditError(format!("the post `{p}` cannot be loaded: {e}"));
                let r = DefRef::parse(p).map_err(|e| cannot(e.to_string()))?;
                let store = self.library.mem_store(DefKind::Post);
                let resolved = resolve_post(&store, &r, None).map_err(|e| cannot(e.to_string()))?;
                Post::load(&resolved).map_err(|e| cannot(e.to_string()))?;
                Ok(())
            }
            Edit::Group { edits, .. } => edits.iter().try_for_each(|e| self.check_post(e)),
            _ => Ok(()),
        }
    }

    /// Refuses an edit that names a machine the library cannot load, or
    /// that leaves a rotary or indexed Setup on a machine without a rotary
    /// axis (#95). Only what the edit changes is checked: a file read with
    /// such a Setup still opens, and its other edits go through.
    fn check_machines(&self, edit: &Edit) -> Result<(), EditError> {
        fn touches(e: &Edit) -> bool {
            match e {
                Edit::SetMachine(_) | Edit::AddSetup { .. } | Edit::MoveSetup { .. } => true,
                Edit::SetSetupField { key, .. } => key == "kind" || key == "based_on",
                Edit::Group { edits, .. } => edits.iter().any(touches),
                _ => false,
            }
        }
        if !touches(edit) {
            return Ok(());
        }
        let (q, _) = fluut_model::edit::apply(&self.project, edit)?;
        let changed = q.machine != self.project.machine;
        let machine = if changed {
            self.resolve_machine(&q.machine).map_err(|e| {
                EditError(format!("the machine `{}` cannot be loaded: {e}", q.machine))
            })?
        } else {
            match self.resolve_machine(&q.machine) {
                Ok(m) => m,
                // Reported as `project.machine.unknown`.
                Err(_) => return Ok(()),
            }
        };
        if machine.has_rotary() {
            return Ok(());
        }
        let before = rotary_setups(&self.project);
        let new: Vec<String> = rotary_setups(&q)
            .into_iter()
            .filter(|s| changed || !before.contains(s))
            .map(|(_, name)| format!("`{name}`"))
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        let list = new.join(", ");
        Err(EditError(if changed {
            format!(
                "the machine `{}` has no rotary axis, but the rotary or indexed Setups {list} \
                 need one: change their kind or delete them first",
                q.machine
            )
        } else {
            format!(
                "the project's machine `{}` has no rotary axis, so it cannot hold the rotary or \
                 indexed Setup {list}: change the project machine first",
                q.machine
            )
        }))
    }

    /// The invalidation graph. The project's machine, as the library
    /// resolves it now, is one of its inputs: a result calculated for
    /// other machine limits or axes is stale.
    pub fn graph(&self) -> Graph {
        let machine = self
            .project_machine()
            .map_or_else(|_| "unknown".to_owned(), |m| format!("{:?}", m.fields));
        Graph::build(&self.divided(), &self.store, &self.tools, &machine)
    }

    /// The cached result of a toolpath, if its inputs have not changed. A
    /// plan has none of its own: its parts have ([`Session::divided`]).
    pub fn result(&self, toolpath: &str) -> Option<Arc<ToolpathResult>> {
        let h = self.graph();
        self.result_for(h.hash(&NodeId::Result(toolpath.to_owned()))?)
    }

    /// The result for `hash`, a result node's of [`Session::graph`]: as
    /// [`Session::result`], for many toolpaths of one graph.
    pub fn result_for(&self, hash: &str) -> Option<Arc<ToolpathResult>> {
        self.cache.get(hash).map(|c| c.result.clone())
    }

    /// The messages kept with the result for `hash`, a result node's; none
    /// when it is not in memory. Without those that depend on the post or
    /// on feeds and speeds when it came from the cache folder.
    pub fn saved_diagnostics(&self, hash: &str) -> &[Diagnostic] {
        self.cache.get(hash).map_or(&[], |c| &c.diagnostics)
    }

    /// Whether the toolpath has no current result; of a plan, one of its
    /// parts.
    pub fn is_stale(&self, toolpath: &str) -> bool {
        let divided = self.divided();
        let parts = divided.parts_of(toolpath);
        let graph = self.graph();
        parts.is_empty()
            || parts.iter().any(|t| {
                let hash = graph.hash(&NodeId::Result(t.id.clone()));
                hash.is_none_or(|h| !self.cache.contains_key(h))
            })
    }

    fn sim_key(&self, setup: &str, settings: &SimSettings) -> Option<String> {
        let g = self.graph();
        let h = g.hash(&NodeId::Simulation(setup.to_owned()))?;
        let machine = self.project_machine().ok()?;
        // Where A stands before this Setup is only known from the results of
        // the Setups before it, and those may come later.
        let divided = self.divided();
        let setups = &divided.project().setups;
        let fixtures = setups.iter().any(|s| s.fixtures.is_some());
        let missing: Vec<&str> = setups
            .iter()
            .take_while(|s| s.id != setup && fixtures)
            .flat_map(|s| s.toolpaths.iter().filter(|t| t.is_enabled()))
            .filter(|t| {
                let r = g.hash(&NodeId::Result(t.id.clone()));
                r.is_none_or(|r| self.result_for(r).is_none())
            })
            .map(|t| t.id.as_str())
            .collect();
        Some(format!(
            "{h}\n{}machine = {:?}\nnot calculated = {missing:?}\n",
            settings.text(),
            machine.fields
        ))
    }

    /// The Setup's simulation, if its inputs have not changed since.
    pub fn simulation(&self, setup: &str, settings: &SimSettings) -> Option<Arc<SimResult>> {
        let (key, r) = self.sims.get(setup)?;
        if !self.simulated_unproven_picks(setup).is_empty() {
            return None;
        }
        (self.sim_key(setup, settings).as_ref() == Some(key)).then(|| r.clone())
    }

    /// Simulates a Setup's enabled toolpaths in order (D11). Every one
    /// needs a current result: calculate first. Findings come back as
    /// diagnostics on their toolpaths; the result is kept until an input
    /// changes.
    pub fn simulate(
        &mut self,
        setup: &str,
        settings: &SimSettings,
        monitor: &dyn fluut_sim::Monitor,
    ) -> Result<Arc<SimResult>, Vec<Diagnostic>> {
        if let Some(r) = self.simulation(setup, settings) {
            return Ok(r);
        }
        let err = |code: &str, m: String| vec![Diagnostic::error(code, m)];
        let s = self
            .divided()
            .project()
            .setup(setup)
            .ok_or_else(|| {
                err(
                    "sim.setup.missing",
                    format!("Setup `{setup}` is not in the project"),
                )
            })?
            .clone();
        let unproven = self.simulated_unproven_picks(setup);
        if !unproven.is_empty() {
            return Err(unproven.iter().map(|u| u.diagnostic(None)).collect());
        }
        let rs = fluut_model::setup::resolve_setup(&self.project, setup).map_err(|d| vec![d])?;
        let machine = self.project_machine().map_err(|d| vec![d])?;
        let rotary = rs.kind == SetupKind::Rotary;
        let fr = self
            .setup_bodies(&rs)
            .and_then(|b| SetupFrame::new(&rs, b))
            .map_err(|d| vec![d])?;
        // A rotary Setup's stock is its cylinder on X, in the frame before
        // the A turn (D11 §2).
        let cylinder = match (&fr.rotary, fr.index.and_then(|i| i.cylinder)) {
            (Some(r), _) => Some((r.stock_radius, r.stock_x)),
            (None, c) => c,
        };
        let stock = match cylinder {
            Some((radius, (x0, x1))) => fluut_sim::Stock::Cylinder { x0, x1, radius },
            None => fluut_sim::Stock::Box {
                min: fr.stock.min,
                max: fr.stock.max,
            },
        };
        let res = fluut_sim::resolution(&stock, settings.error, settings.budget);
        let start = self.carried_sim_stock(&rs, settings, res, monitor)?;
        let mut notes = Vec::new();
        let mut missing = Vec::new();
        let mut inputs = Vec::new();
        // Where the control moves the tool aside, and the fixtures met.
        let mut ways = Vec::new();
        let mut hits = Vec::new();
        let mut warned: Vec<String> = Vec::new();
        let mut named = sizes::Named::default();
        // `manual_nc` has no tool and no motion (D15b §7).
        for t in s
            .toolpaths
            .iter()
            .filter(|t| t.is_enabled() && t.kind() != fluut_model::params::ToolpathTypeId::ManualNc)
        {
            let (Some(r), Some(tool)) = (self.result(&t.id), self.tools.get(t.tool_ref())) else {
                missing.push(t.id.clone());
                continue;
            };
            let Some(a) = assembly(tool) else {
                return Err(err(
                    "sim.tool.unsupported",
                    format!("toolpath `{}`: the tool has no usable size", t.id),
                ));
            };
            let way = |back| {
                crate::sim::moved(t, tool, &r, back)
                    .map_err(|e| fluut_cam::CamError::Path(e).diagnostics())
            };
            if let Some(hit) = met(&fr.fixtures, &r, way(Back::Low)?.as_ref(), &a, rotary) {
                hits.push(hit.note().on(&t.id));
            }
            ways.push(way(Back::High)?);
            // The holder starts at the overall length: without it the
            // holder is not simulated. Once per tool.
            if tool.holder.is_some()
                && tool.gauge_length().is_none()
                && !warned.iter().any(|w| w == t.tool_ref())
            {
                warned.push(t.tool_ref().to_owned());
                notes.push(SimNote::from(length_warning(tool, &[], true).on(&t.id)));
            }
            // Nor is a part whose size the tool does not give.
            let lacking = named.warnings(tool, &r, &fr).into_iter();
            notes.extend(lacking.map(|d| SimNote::from(d.on(&t.id))));
            inputs.push((
                t.id.clone(),
                r,
                a,
                feeds(&t.params, tool, rs.material.as_deref()),
            ));
        }
        if !missing.is_empty() {
            return Err(err(
                "sim.result.missing",
                format!("calculate first: {}", missing.join(", ")),
            ));
        }
        // The gouge tolerance is the toolpaths' machining tolerance.
        let tol = inputs
            .iter()
            .flat_map(|(_, r, ..)| r.segments().filter_map(|x| x.motion()))
            .map(|m| f64::from(m.tol))
            .fold(0.0, f64::max);
        let tol = if tol > 0.0 { tol } else { 0.01 };
        let programs: Vec<fluut_sim::Program> = inputs
            .iter()
            .zip(&ways)
            .map(|((id, r, a, f), way)| fluut_sim::Program {
                id: id.clone(),
                way: way.as_ref().map(|w| fluut_sim::Way {
                    result: &w.result,
                    of: &w.of,
                }),
                result: r,
                tool: *a,
                feeds: *f,
            })
            .collect();
        let run = fluut_sim::Settings {
            res,
            rotary,
            kinematics: kinematics(&machine),
            tol,
        };
        if rs.kind == SetupKind::Indexed
            && let Some(d) = self.check_turn(setup, start.as_ref(), &stock, run.res)
        {
            notes.push(match inputs.first() {
                Some((id, ..)) => d.on(id),
                None => d,
            });
        }
        notes.extend(hits);
        if let Some(si) = self.project.setup_index(setup)
            && let Some(table) = self.table(&|_| true)
        {
            let found = table.notes(Some((si, start.as_ref())));
            let found = found.iter().filter(|n| n.setup == si);
            notes.extend(found.filter_map(table::TableNote::sim_note));
        }
        // A rotary part is checked along the radius at every angle (D11 §5).
        let (part, turning);
        let mut turned = None;
        let against = if rs.kind == SetupKind::Sheet {
            // An empty list of findings would look like "all is well".
            notes.push(SimNote::from(Diagnostic::warning(
                "sim.part.none",
                "there is no model to compare with. Cuts that are too deep in the drawing are not \
                 found",
            )));
            None
        } else if rotary {
            turning = crate::sim::TurningPart::new(&fr.geometry).ok_or_else(|| {
                err(
                    "sim.part.turn",
                    format!("Setup `{setup}`: the bodies cannot be turned about the rotary axis"),
                )
            })?;
            turned = Some(&turning);
            Some(fluut_sim::Against::Around(&turning))
        } else {
            let blind;
            (part, blind) = DropPart::new(&fr.geometry);
            notes.extend(blind.iter().flat_map(crate::sim::blind));
            Some(fluut_sim::Against::Top(&part))
        };
        let open = self.open_meshes(&rs);
        if !open.is_empty() {
            notes.push(SimNote::from(Diagnostic::warning(
                "sim.part.mesh_open",
                format!(
                    "the mesh of {} is not closed, and the simulation compares with the same \
                     mesh: it cannot find a tool that cuts too deep at a gap",
                    crate::store::body_list(&open)
                ),
            )));
        }
        let sim =
            fluut_sim::Simulation::run_against(stock, start, &programs, &run, against, monitor)
                .map_err(|_| err("sim.cancelled", "the simulation was cancelled".into()))?;
        let mut diagnostics = crate::sim::diagnostics(&sim);
        // A clean result must not hide a face that was not checked (#128).
        let blind = turned.and_then(crate::sim::TurningPart::blind);
        notes.extend(blind.iter().flat_map(crate::sim::blind));
        let unchecked = turned.and_then(|t| t.unchecked(&sim));
        notes.extend(unchecked.map(SimNote::from));
        if sim.dropped > 0 {
            notes.push(SimNote::from(Diagnostic::warning(
                "sim.findings.dropped",
                format!("{} more findings not listed", sim.dropped),
            )));
        }
        diagnostics.extend(notes.iter().map(|n| n.diagnostic.clone()));
        let r = Arc::new(SimResult {
            setup: setup.to_owned(),
            sim,
            notes,
            diagnostics,
            tol,
        });
        if let Some(key) = self.sim_key(setup, settings) {
            self.sims.insert(setup.to_owned(), (key, r.clone()));
        }
        Ok(r)
    }

    /// The index turn at the start of `setup` (D11 §5): the tool where the
    /// post leaves it, at the end of the last toolpath before it that moves,
    /// raised to the turn height, against the Setup's start stock (`start`,
    /// else the full `stock` at `res`) turned about X. The error
    /// `sim.index_turn` when material reaches the tool; `None` when the
    /// turn is clear, or when nothing has moved the tool on the axis yet.
    fn check_turn(
        &self,
        setup: &str,
        start: Option<&fluut_sim::TriDexel>,
        stock: &fluut_sim::Stock,
        res: f64,
    ) -> Option<SimNote> {
        let divided = self.divided();
        let project = divided.project();
        let si = project.setup_index(setup)?;
        let h = self.turn_heights().0.get(si).copied().flatten()?;
        let resolved = resolve_all(project);
        // Where the program left the tool, and the Setup where that was.
        let (ri, t) = program::last_before(project, si, &self.in_program())?;
        let r = &resolved[ri];
        // The frame of a three_axis Setup or a Sheet does not lie on the axis.
        if !r.as_ref().ok()?.kind.is_rotary() {
            return None;
        }
        let end = *self
            .result(&t.id)?
            .segments()
            .filter_map(|s| s.end())
            .last()?;
        let a = assembly(self.tools.get(t.tool_ref())?)?;
        let p = end.xyz;
        let tip = glam::DVec3::new(p.x(), p.y(), p.z().max(h));
        let full;
        let d = match start {
            Some(d) => d,
            None => {
                full = fluut_sim::TriDexel::new(stock, res);
                &full
            }
        };
        let depth = fluut_sim::index_turn(d, &a, tip)?;
        Some(SimNote {
            diagnostic: Diagnostic::error(
                "sim.index_turn",
                format!(
                    "the stock turns {depth:.3} mm into the tool, at ({:.3}, {:.3}, {:.3}) \
                     from `{}`, before Setup `{setup}`",
                    tip.x, tip.y, tip.z, t.id
                ),
            ),
            place: Some(tip.to_array()),
        })
    }

    /// The simulated stock a `from_previous` Setup starts from: its
    /// parent's final stock, simulated first, turned by the difference of
    /// their index angles. A multiple of 90° maps its rays onto the child's.
    /// At any other angle the raw stock and the cuts of every Setup it
    /// carries on from are turned and cut into rays at spacing `res`
    /// ([`fluut_sim::carried`], #107). `None` for a Setup with a stock of
    /// its own.
    fn carried_sim_stock(
        &mut self,
        rs: &ResolvedSetup,
        settings: &SimSettings,
        res: f64,
        monitor: &dyn fluut_sim::Monitor,
    ) -> Result<Option<fluut_sim::TriDexel>, Vec<Diagnostic>> {
        // The Setups it carries on from, the nearest first.
        let mut chain: Vec<ResolvedSetup> = Vec::new();
        while let Some(id) = carried_from(chain.last().unwrap_or(rs)) {
            let r = fluut_model::setup::resolve_setup(&self.project, id).map_err(|d| vec![d])?;
            chain.push(r);
        }
        let Some(pr) = chain.first() else {
            return Ok(None);
        };
        let parent = self.simulate(&pr.id, settings, monitor)?;
        let quarters = (setup_angle(rs) - setup_angle(pr)) / 90.0;
        if quarters == quarters.round() {
            let mut d = parent.sim.stock_final().clone();
            for _ in 0..(quarters.round() as i64).rem_euclid(4) {
                d = d.turned_quarter();
            }
            return Ok(Some(d));
        }
        let mut sims = Vec::new();
        for r in chain.iter().rev() {
            let turn = fluut_sim::Turn::degrees(setup_angle(rs) - setup_angle(r));
            sims.push((self.simulate(&r.id, settings, monitor)?, turn));
        }
        let earlier: Vec<fluut_sim::Earlier> = sims
            .iter()
            .map(|(r, turn)| fluut_sim::Earlier {
                sim: &r.sim,
                turn: *turn,
            })
            .collect();
        fluut_sim::carried(&earlier, res, monitor).map_err(|_| {
            vec![Diagnostic::error(
                "sim.cancelled",
                "the simulation was cancelled",
            )]
        })
    }

    /// Whether source `id` can be in Setup `s`: a Sheet has only the drawings
    /// of the artwork on it.
    pub(crate) fn source_is_for(&self, s: &ResolvedSetup, id: &str) -> bool {
        s.kind != SetupKind::Sheet || {
            let on = self.project.setup(&s.id).into_iter();
            let mut on = on.flat_map(|s| &s.artwork);
            let shows = |a: &str| {
                let a = self.project.artwork(a);
                a.is_some_and(|a| a.source() == Some(id))
            };
            on.any(|x| shows(&x.artwork)) || {
                let mut plugs = self.project.inlays.iter();
                plugs.any(|i| i.plug.setup.as_ref() == Some(&s.id) && shows(&i.artwork))
            }
        }
    }

    /// The artwork on the Sheet `s`, where it lies.
    pub fn artwork_on(&self, s: &ResolvedSetup) -> Vec<Arc<Lying>> {
        crate::artwork::on_sheet(&self.project, &self.store, s)
    }

    /// The same with the plugs of inlays, as `divided` has them: artwork
    /// `i1~plug`, mirrored, at the place of the plug.
    pub fn drawn_on(&self, divided: &Divided, s: &ResolvedSetup) -> Vec<Arc<Lying>> {
        crate::artwork::on_sheet(divided.project(), &self.store, s)
    }

    /// The picks of `t` that cannot be on its Setup `s`: known before
    /// anything is calculated.
    pub fn wrong_picks(&self, s: &ResolvedSetup, t: &Toolpath) -> Vec<Diagnostic> {
        crate::artwork::wrong_picks(&self.project, &self.store, s, t)
    }

    /// The bodies Setup `s` works with, in the model frame: those it names,
    /// or all. A Sheet has the curves of its artwork, in the coordinates of
    /// the sheet.
    pub fn setup_bodies(&self, s: &ResolvedSetup) -> Result<Vec<SetupBody>, Diagnostic> {
        if s.kind == SetupKind::Sheet {
            let on = self.artwork_on(s);
            return Ok(on.iter().flat_map(|a| a.bodies.iter().cloned()).collect());
        }
        // A stock body comes along, for the frame to take out again.
        let stock = match &s.stock {
            Some(StockSpec::Body { body }) => Some(body),
            _ => None,
        };
        match &s.geometry.bodies {
            None => Ok(self.store.bodies().cloned().collect()),
            Some(ids) => ids
                .iter()
                .chain(stock.filter(|b| !ids.contains(b)))
                .map(|id| {
                    self.store
                        .bodies()
                        .find(|b| b.id == *id)
                        .cloned()
                        .ok_or_else(|| {
                            Diagnostic::error(
                                "setup.geometry.missing",
                                format!("Setup `{}`: body `{id}` is not in the model", s.id),
                            )
                        })
                })
                .collect(),
        }
    }

    /// Calculates the targets, one job per toolpath, in project order. Up
    /// to date results come from the cache.
    pub fn calculate(&mut self, targets: &Targets) -> Vec<JobReport> {
        self.calculate_with(targets, None, &fluut_cam::Quiet)
    }

    /// As [`Session::calculate`], reporting each calculation's progress to
    /// `monitor` and stopping when it cancels: the toolpath it stopped is
    /// reported [`JobState::Cancelled`] and the ones after it are not.
    pub fn calculate_monitored(
        &mut self,
        targets: &Targets,
        monitor: &dyn fluut_cam::Monitor,
    ) -> Vec<JobReport> {
        self.calculate_with(targets, None, monitor)
    }

    fn calculate_with(
        &mut self,
        targets: &Targets,
        post: Option<PostCaps>,
        monitor: &dyn fluut_cam::Monitor,
    ) -> Vec<JobReport> {
        let graph = self.graph();
        let mut reports = Vec::new();
        let mine = self.project.clone();
        let divided = Divided::new(&mine, &self.tools);
        let project = divided.project();
        let resolved = resolve_all(project);
        let plan = stock_plan(&divided, &resolved, targets, &self.tools);
        let meeting = self.halves_that_meet(&divided, &resolved);
        // The final in-process stock of each Setup a later one carries.
        let mut finals: BTreeMap<String, LayeredStock> = BTreeMap::new();
        // Once a cancel is seen it stays: the stock may then be cut in part,
        // and nothing more is calculated with it.
        let mut stopped = false;
        let mut go = || {
            stopped |= monitor.cancelled();
            !stopped
        };
        for (si, (s, rs)) in project.setups.iter().zip(&resolved).enumerate() {
            let SetupPlan {
                wanted,
                feed_until,
                source,
            } = &plan[si];
            if !wanted.iter().any(|w| *w) {
                continue;
            }
            let mut frame: Option<Result<SetupFrame, Diagnostic>> = None;
            let mut stock: Option<LayeredStock> = None;
            if feed_until.is_some()
                && let Ok(r) = rs
            {
                let fr = frame.get_or_insert_with(|| {
                    self.setup_bodies(r).and_then(|b| SetupFrame::new(r, b))
                });
                if let Ok(f) = fr {
                    stock = Some(carried_stock(r, &resolved, project, &finals, f));
                }
            }
            for (ti, t) in s.toolpaths.iter().enumerate() {
                if !wanted[ti] {
                    continue;
                }
                // Update the stock from this toolpath's result while a
                // later toolpath, or a child Setup, still reads it.
                let feeds_stock = feed_until.is_some_and(|l| ti < l) && t.kind().updates_stock();
                let job = self.next_job;
                self.next_job += 1;
                let report = |state, diagnostics, stats| JobReport {
                    job,
                    toolpath: t.id.clone(),
                    state,
                    diagnostics,
                    stats,
                };
                if !t.is_enabled() {
                    reports.push(report(JobState::Skipped, Vec::new(), None));
                    continue;
                }
                // A named pick lost by an update: refused, by name (spec 03
                // §3.5 item 4). The last result stays for viewing.
                let mut broken = self.broken_picks(plan_id(&t.id));
                // A pick that may be something else since the model file
                // changed (#178), here or in the Setup.
                let mut unproven = self.unproven_picks(plan_id(&t.id));
                let lost = (broken.iter().map(|b| &b.field))
                    .chain(unproven.iter().map(|u| &u.field))
                    .any(|f| f.starts_with("heights."));
                // The message says the old height, if the Setup has a frame.
                if lost && let Ok(r) = rs {
                    let fr = frame.get_or_insert_with(|| {
                        self.setup_bodies(r).and_then(|b| SetupFrame::new(r, b))
                    });
                    if let Ok(f) = fr {
                        self.say_heights(&f.to_work, &mut broken, &mut unproven);
                    }
                }
                if !broken.is_empty() {
                    let d = broken.iter().map(|b| b.diagnostic(&t.name).on(&t.id));
                    let d = d.collect();
                    reports.push(report(JobState::Broken, d, None));
                    continue;
                }
                if !unproven.is_empty() {
                    let d = unproven.iter().map(|u| u.diagnostic(Some(&t.id)));
                    reports.push(report(JobState::Broken, d.collect(), None));
                    continue;
                }
                // A half of an inlay that cannot be cut, or that another one on
                // the Sheet would spoil. This is not in the hash of the
                // results, so it is asked before they are.
                let mut errors = divided.part(&t.id).map_or(Vec::new(), |p| p.errors.clone());
                errors.extend(meeting.get(&t.id).into_iter().flatten().cloned());
                if !errors.is_empty() {
                    reports.push(report(JobState::Failed, errors, None));
                    continue;
                }
                let hash = graph
                    .hash(&NodeId::Result(t.id.clone()))
                    .unwrap_or_default()
                    .to_owned();
                if let Some(d) = self.disk.clone() {
                    self.take_saved(&d, &hash);
                }
                if let Some(c) = self.cache.get(&hash).cloned() {
                    self.calculated_last(&t.id, &hash, c.result.clone());
                    if feeds_stock
                        && let (Some(st), Some(tool), Ok(rs)) =
                            (stock.as_mut(), self.tools.get(t.tool_ref()), &rs)
                    {
                        update_stock(st, &c.result, t, tool, rs, &mut go);
                    }
                    let st = *c.result.stats();
                    let mut diagnostics = c.diagnostics;
                    if let Ok(rs) = rs {
                        self.machine_checks(t, rs, &mut diagnostics);
                    }
                    reports.push(report(
                        JobState::Done { cached: true },
                        diagnostics,
                        Some(st),
                    ));
                    continue;
                }
                let rs = match &rs {
                    Ok(r) => r,
                    Err(d) => {
                        reports.push(report(JobState::Failed, vec![d.clone().on(&t.id)], None));
                        continue;
                    }
                };
                let machine = match self.project_machine() {
                    Ok(m) => m,
                    Err(d) => {
                        reports.push(report(JobState::Failed, vec![d.on(&t.id)], None));
                        continue;
                    }
                };
                // `manual_nc` has no tool and no geometry (D15b §7).
                if t.kind() == fluut_model::params::ToolpathTypeId::ManualNc {
                    match fluut_cam::strategy::manual_nc(t, rs.kind) {
                        Ok(g) => {
                            self.calculated += 1;
                            if let Some(d) = self.disk.as_ref().filter(|_| !self.read_only) {
                                put(d, &hash, &g.result, &g.diagnostics);
                            }
                            let st = *g.result.stats();
                            let result = Arc::new(g.result);
                            self.calculated_last(&t.id, &hash, result.clone());
                            self.cache.insert(
                                hash,
                                Cached {
                                    result,
                                    diagnostics: g.diagnostics.clone(),
                                },
                            );
                            reports.push(report(
                                JobState::Done { cached: false },
                                g.diagnostics,
                                Some(st),
                            ));
                        }
                        Err(e) => reports.push(report(JobState::Failed, e.diagnostics(), None)),
                    }
                    continue;
                }
                let Some(tool) = self.tools.get(t.tool_ref()) else {
                    let d = validate(t, &ValidateCx::of(&self.tools, t.tool_ref()));
                    reports.push(report(JobState::Failed, d, None));
                    continue;
                };
                let fr = frame.get_or_insert_with(|| {
                    self.setup_bodies(rs).and_then(|b| SetupFrame::new(rs, b))
                });
                let fr = match fr {
                    Ok(f) => f,
                    Err(d) => {
                        reports.push(report(JobState::Failed, vec![d.clone().on(&t.id)], None));
                        continue;
                    }
                };
                if !go() {
                    reports.push(report(JobState::Cancelled, Vec::new(), None));
                    return reports;
                }
                // Artwork that is not there, or picks of another kind of
                // Setup: said here by name.
                let mut wrong = crate::artwork::wrong_picks(project, &self.store, rs, t);
                wrong.extend(self.carving_too_deep(rs, &divided, t));
                // The heights that are tied to the model. Without one there is
                // no toolpath.
                let tied = self.tied_heights(rs, &fr.to_work, t);
                wrong.extend(tied.errors);
                if !wrong.is_empty() {
                    reports.push(report(JobState::Failed, wrong, None));
                    continue;
                }
                // On a Sheet the calculation gets the curves that the
                // toolpath picks and nothing else: those that the hash of the
                // result has.
                let on_sheet = match rs.kind {
                    SetupKind::Sheet => {
                        // With the plugs, which are artwork of the parts.
                        let on = crate::artwork::on_sheet(project, &self.store, rs);
                        let taken = crate::artwork::picked(&on, divided.picks_of(t));
                        match SetupGeometry::transformed(&taken.geometry.bodies, &fr.to_work) {
                            Ok(g) => Some(g),
                            Err(e) => {
                                let d = Diagnostic::error("setup.geometry.transform", e);
                                reports.push(report(JobState::Failed, vec![d.on(&t.id)], None));
                                continue;
                            }
                        }
                    }
                    _ => None,
                };
                let in_process = if crate::graph::uses_stock(t, Some(tool)) {
                    stock.as_ref()
                } else {
                    None
                };
                let input = StrategyInput {
                    toolpath: t,
                    geometry: on_sheet.as_ref().unwrap_or(&fr.geometry),
                    tool,
                    material: rs.material.as_deref(),
                    setup_kind: rs.kind,
                    env: HeightEnv {
                        picked: Arc::new(tied.z),
                        ..fr.height_env()
                    },
                    stock: Some(fr.stock),
                    to_work: fr.to_work,
                    machine: machine.limits(),
                    post,
                    in_process,
                    flat_of: divided.part(&t.id).and_then(|p| p.flat_of(&self.tools)),
                    inlay: divided.part(&t.id).and_then(|p| p.inlay),
                    rotary: fr.rotary_info().map(|i| RotaryInfo {
                        machine_axis: rotary_axis(&machine),
                        ..i
                    }),
                    monitor: Some(monitor),
                };
                let g = fluut_cam::calculate(&input)
                    .and_then(|g| over_fixtures(g, &input, fr))
                    // Last, on the path as it will be kept.
                    .and_then(|g| within_sheet(g, t, tool, rs));
                match g {
                    Ok(mut g) => {
                        if let Some(part) = divided.part(&t.id) {
                            part.told(&input, &mut g.diagnostics);
                        }
                        self.calculated += 1;
                        if feeds_stock && let Some(st) = stock.as_mut() {
                            update_stock(st, &g.result, t, tool, rs, &mut go);
                        }
                        if let Some(d) = self.disk.as_ref().filter(|_| !self.read_only) {
                            put(d, &hash, &g.result, &g.diagnostics);
                        }
                        let st = *g.result.stats();
                        let result = Arc::new(g.result);
                        self.calculated_last(&t.id, &hash, result.clone());
                        self.cache.insert(
                            hash,
                            Cached {
                                result,
                                diagnostics: g.diagnostics.clone(),
                            },
                        );
                        reports.push(report(
                            JobState::Done { cached: false },
                            g.diagnostics,
                            Some(st),
                        ));
                    }
                    Err(fluut_cam::CamError::Cancelled) => {
                        reports.push(report(JobState::Cancelled, Vec::new(), None));
                        return reports;
                    }
                    Err(e) => reports.push(report(JobState::Failed, e.diagnostics(), None)),
                }
            }
            if *source && let Some(st) = stock {
                finals.insert(s.id.clone(), st);
            }
        }
        for d in divided.notes() {
            let mut on = reports.iter_mut().filter(|r| r.state != JobState::Skipped);
            if let Some(rep) = on.find(|r| Some(&r.toolpath) == d.toolpath.as_ref()) {
                rep.diagnostics.push(d.clone());
            }
        }
        self.add_missing_halves(&mut reports);
        self.add_length_warnings(&mut reports);
        self.add_size_warnings(&mut reports);
        self.add_model_warnings(&mut reports);
        // A program can have fewer Setups: the post looks at its own.
        if post.is_none() {
            self.add_program_warnings(&mut reports);
            self.add_table_warnings(&mut reports);
            self.add_travel_warnings(&mut reports);
        }
        reports
    }

    /// The warnings about a program of every Setup that need the results of
    /// all toolpaths, on their toolpaths, and those about the model files:
    /// tools without a size, open meshes, drawings not read whole, fixtures
    /// from one Setup to the next, and the travel of the machine. For who
    /// calculates the toolpaths one at a time (#174); [`Session::calculate`]
    /// gives them itself.
    pub fn whole_program_warnings(&self) -> Vec<Diagnostic> {
        let divided = self.divided();
        let all = divided.project().setups.iter().flat_map(|s| &s.toolpaths);
        let mut reports: Vec<JobReport> = all
            .map(|t| JobReport {
                job: 0,
                toolpath: t.id.clone(),
                state: JobState::Skipped,
                diagnostics: Vec::new(),
                stats: None,
            })
            .collect();
        self.add_length_warnings(&mut reports);
        self.add_size_warnings(&mut reports);
        self.add_model_warnings(&mut reports);
        self.add_table_warnings(&mut reports);
        self.add_travel_warnings(&mut reports);
        let on = |r: JobReport| {
            let id = r.toolpath;
            r.diagnostics.into_iter().map(move |d| d.on(&id))
        };
        reports.into_iter().flat_map(on).collect()
    }

    /// Whether [`Session::whole_program_warnings`] gives warnings with this
    /// code.
    pub fn is_whole_program_code(code: &str) -> bool {
        code.starts_with("setup.travel.")
            || [
                "cam.geometry.drawing_incomplete",
                "cam.tool.flute_length_missing",
                "cam.tool.holder_missing",
                "cam.tool.length_missing",
                "cam.tool.shank_diameter_missing",
                "model.geometry.mesh.open",
                "setup.fixtures.change",
                "setup.fixtures.left",
                "setup.fixtures.overlap",
                "setup.fixtures.turn",
            ]
            .contains(&code)
    }

    /// The findings about the fixtures from one Setup to the next and about
    /// the turns of A past those on the table ([`table`]), as if all Setups
    /// ran in one program. Warnings, as every finding about a fixture is in
    /// a calculation: the toolpaths themselves are good.
    fn add_table_warnings(&self, reports: &mut [JobReport]) {
        let Some(table) = self.table(&|_| true) else {
            return;
        };
        for n in table.notes(None) {
            if let Some(rep) = reports
                .iter_mut()
                .find(|r| Some(&r.toolpath) == n.toolpath.as_ref())
            {
                rep.diagnostics.push(n.diagnostic(false));
            }
        }
    }

    /// The warnings about the travel of the machine ([`travel`]) for a
    /// program of every Setup, so that they show where a calculation's
    /// messages do. What no work zero can put right is for the post, which
    /// stops with it.
    fn add_travel_warnings(&self, reports: &mut [JobReport]) {
        let Ok(machine) = self.project_machine() else {
            return;
        };
        let turns = self.turn_heights().0;
        let table = self.table(&|_| true);
        let approaches = table.map(|t| t.approaches(&turns)).unwrap_or_default();
        let moves = travel::PostMoves {
            no_g53: !machine.fields.is_homed(),
            park: None,
        };
        let notes = self.travel_notes(&machine, &|_| true, &turns, &approaches, &moves);
        for (t, d) in notes {
            if d.severity == Severity::Warning
                && let Some(rep) = reports.iter_mut().find(|r| r.toolpath == t)
            {
                rep.diagnostics.push(d.on(&t));
            }
        }
    }

    /// The warning `cam.tool.length_missing`, once per tool, on the first report
    /// of a toolpath that uses a tool with no overall length whose length a
    /// check needs: the Z travel check before an A turn (the tool in the
    /// spindle), and the holder, which starts at the overall length.
    fn add_length_warnings(&self, reports: &mut [JobReport]) {
        let divided = self.divided();
        let used = || {
            divided
                .project()
                .setups
                .iter()
                .flat_map(|s| s.toolpaths.iter())
                .filter(|t| {
                    t.is_enabled() && t.kind() != fluut_model::params::ToolpathTypeId::ManualNc
                })
        };
        let lacks = |r: &str| {
            self.tools
                .get(r)
                .is_some_and(|t| t.gauge_length().is_none())
        };
        if !used().any(|t| lacks(t.tool_ref())) {
            return;
        }
        // Tool reference -> the Setups whose turn clearance needs it, and
        // whether its holder needs it.
        let mut need: BTreeMap<String, (Vec<String>, bool)> = BTreeMap::new();
        for t in used() {
            let r = t.tool_ref();
            if lacks(r) && self.tools.get(r).is_some_and(|t| t.holder.is_some()) {
                need.entry(r.to_owned()).or_default().1 = true;
            }
        }
        for (setup, tool) in self.turn_heights().2 {
            need.entry(tool).or_default().0.push(setup);
        }
        for (tref, (setups, holder)) in need {
            let Some(tool) = self.tools.get(&tref) else {
                continue;
            };
            let Some(t) =
                used().find(|t| t.tool_ref() == tref && reports.iter().any(|r| r.toolpath == t.id))
            else {
                continue;
            };
            let d = length_warning(tool, &setups, holder).on(&t.id);
            if let Some(rep) = reports.iter_mut().find(|r| r.toolpath == t.id) {
                rep.diagnostics.push(d);
            }
        }
    }

    /// Calculates what is stale, then posts every enabled toolpath with the
    /// post `post_id` from `posts`. Fails with the error diagnostics when a
    /// toolpath cannot be calculated or posted.
    pub fn post(
        &mut self,
        post_id: &str,
        posts: &dyn DefStore,
        opts: &PostOptions,
    ) -> Result<(PostOutput, Vec<JobReport>), Vec<Diagnostic>> {
        self.post_setups(post_id, posts, opts, None)
    }

    /// As [`Session::post`], for the Setups with the ids in `setups` only
    /// (`None`: every Setup).
    pub fn post_setups(
        &mut self,
        post_id: &str,
        posts: &dyn DefStore,
        opts: &PostOptions,
        setups: Option<&[String]>,
    ) -> Result<(PostOutput, Vec<JobReport>), Vec<Diagnostic>> {
        if let Some(ids) = setups
            && let Some(id) = ids.iter().find(|id| self.project.setup(id).is_none())
        {
            return Err(vec![Diagnostic::error(
                "post.setup.missing",
                format!("Setup `{id}` is not in the project"),
            )]);
        }
        let chosen = |id: &str| setups.is_none_or(|ids| ids.iter().any(|x| x == id));
        let err = |code: &str, m: String| vec![Diagnostic::error(code, m)];
        let r = DefRef::parse(post_id).map_err(|e| err("post.load", format!("{post_id}: {e}")))?;
        // The project's machine: its post overrides apply (spec 05 §5.2.3)
        // and its name and tool change go into the output.
        let machine = self.project_machine().map_err(|d| vec![d])?;
        let turning = self.project.setups.iter().zip(resolve_all(&self.project));
        let turning: Vec<&str> = turning
            .filter(|(s, r)| chosen(&s.id) && r.as_ref().is_ok_and(|r| r.kind.is_rotary()))
            .map(|(s, _)| {
                if s.name.is_empty() {
                    s.id.as_str()
                } else {
                    s.name.as_str()
                }
            })
            .collect();
        if let (Some(first), Some(why)) = (turning.first(), rotary_axis_gap(&machine)) {
            return Err(err(
                "setup.machine.rotary_axis",
                format!("Setup \"{first}\": cannot post: {why}"),
            ));
        }
        let overrides = machine
            .layer()
            .map(|l| (&machine.fields.post_overrides, l))
            .filter(|(t, _)| !t.is_empty());
        let resolved = resolve_post(posts, &r, overrides)
            .map_err(|e| err("post.load", format!("{post_id}: {e}")))?;
        let loaded = Post::load(&resolved).map_err(|e| {
            let e = resolved.place(&e.to_string());
            err("post.load", format!("{post_id}: {e}"))
        })?;
        let cp = CompiledPost::compile(loaded).map_err(|es| {
            es.into_iter()
                .map(|e| resolved.place(&e.to_string()))
                .map(|e| Diagnostic::error("post.compile", format!("{post_id}: {e}")))
                .collect::<Vec<_>>()
        })?;
        let has = |b: &str| cp.blocks.get(b).is_some_and(|l| !l.is_empty());
        let caps = PostCaps {
            cutter_comp: has("cutter_comp_left")
                && has("cutter_comp_right")
                && has("cutter_comp_off"),
            coolant: has("coolant_on"),
            helix: cp.post.helix.enabled,
            cycles: CycleSet::of(
                &CycleName::ALL
                    .into_iter()
                    .filter(|c| cp.post.declares_cycle(*c))
                    .map(CycleName::as_str)
                    .collect::<Vec<_>>(),
            ),
        };
        let targets = match setups {
            None => Targets::All,
            Some(_) => Targets::Toolpaths(
                self.divided()
                    .project()
                    .setups
                    .iter()
                    .filter(|s| chosen(&s.id))
                    .flat_map(|s| s.toolpaths.iter().map(|t| t.id.clone()))
                    .collect(),
            ),
        };
        let mut reports = self.calculate_with(&targets, Some(caps), &fluut_cam::Quiet);
        let project = self.divided().project().clone();
        // `manual_nc` needs the post's `manual_nc` block (D15b §7).
        if !has("manual_nc") {
            let chosen_tps = project.setups.iter().filter(|s| chosen(&s.id));
            for t in chosen_tps.flat_map(|s| s.toolpaths.iter()) {
                if t.is_enabled()
                    && t.kind() == fluut_model::params::ToolpathTypeId::ManualNc
                    && let Some(rep) = reports.iter_mut().find(|r| r.toolpath == t.id)
                {
                    rep.diagnostics.push(
                        Diagnostic::error(
                            "param.manual_nc.post",
                            format!("post `{post_id}` has no manual_nc block"),
                        )
                        .on(&t.id),
                    );
                }
            }
        }
        // Post-dependent rules also for toolpaths taken from the cache.
        for (s, rs) in project.setups.iter().zip(resolve_all(&project)) {
            if !chosen(&s.id) {
                continue;
            }
            let material = rs.ok().and_then(|r| r.material);
            for t in s.toolpaths.iter().filter(|t| t.is_enabled()) {
                let Some(rep) = reports.iter_mut().find(|r| r.toolpath == t.id) else {
                    continue;
                };
                let cx = ValidateCx {
                    material: material.as_deref(),
                    post: Some(&caps),
                    ..ValidateCx::of(&self.tools, t.tool_ref())
                };
                for d in validate(t, &cx) {
                    let post_rule = POST_RULES.contains(&d.code.as_str());
                    if post_rule && !rep.diagnostics.contains(&d) {
                        rep.diagnostics.push(d);
                    }
                }
            }
        }
        let errors: Vec<Diagnostic> = reports
            .iter()
            .flat_map(|r| r.diagnostics.iter())
            .filter(|d| d.severity == Severity::Error)
            .cloned()
            .collect();
        // The fixtures of this program: what is sure to happen stops the
        // post, the rest are warnings.
        let table = self.table(&chosen);
        let mut met = Vec::new();
        for n in table.iter().flat_map(|t| t.notes(None)) {
            if n.sure > table::Sure::Maybe {
                met.push(n.diagnostic(true));
            } else if let Some(rep) = reports
                .iter_mut()
                .find(|r| Some(&r.toolpath) == n.toolpath.as_ref())
            {
                rep.diagnostics.push(n.diagnostic(false));
            }
        }
        if setups.is_some() {
            self.calculate_spindle_tools(&chosen);
        }
        let (turns, travel, _) = self.turn_heights();
        let program = self.program_notes(&chosen).into_iter();
        let errors: Vec<Diagnostic> = errors
            .into_iter()
            .chain(program.map(|n| n.error()))
            .chain(met)
            .chain(
                travel
                    .into_iter()
                    .filter(|(id, _)| chosen(id))
                    .map(|(_, d)| d),
            )
            .collect();
        if !errors.is_empty() {
            return Err(errors);
        }
        let approaches = table.map(|t| t.approaches(&turns)).unwrap_or_default();
        // Where the program goes against the travel of the machine.
        let park = &cp.post.park;
        let homed = machine.fields.is_homed();
        let moves = travel::PostMoves {
            no_g53: !(cp.post.machine_moves.g53 && homed),
            park: (homed && park.method == fluut_post::post::ParkMethod::G53)
                .then(|| park.position.unwrap_or([0.0, 0.0])),
        };
        let notes = self.travel_notes(&machine, &chosen, &turns, &approaches, &moves);
        let (errors, warnings): (Vec<_>, Vec<_>) = notes
            .into_iter()
            .partition(|(_, d)| d.severity == Severity::Error);
        if !errors.is_empty() {
            return Err(errors.into_iter().map(|(t, d)| d.on(&t)).collect());
        }
        for (t, d) in warnings {
            if let Some(rep) = reports.iter_mut().find(|r| r.toolpath == t) {
                rep.diagnostics.push(d.on(&t));
            }
        }
        let mut job = self.post_job(&resolved, &r.id, opts, &machine, &turns, &approaches);
        if setups.is_some() {
            let names: Vec<&str> = project
                .setups
                .iter()
                .zip(resolve_all(&project))
                .filter(|(_, r)| r.is_ok())
                .map(|(s, _)| s.id.as_str())
                .collect();
            let mut i = 0;
            job.setups.retain(|_| {
                let keep = names.get(i).is_some_and(|id| chosen(id));
                i += 1;
                keep
            });
        }
        // The Setups whose work zero the operator sets again at a stop.
        let again = self.zeros_set_again(&chosen);
        let ids = project.setups.iter().zip(resolve_all(&project));
        let ids = ids.filter(|(s, r)| r.is_ok() && chosen(&s.id));
        let mut too_deep = Vec::new();
        for (s, (from, r)) in job.setups.iter_mut().zip(ids) {
            s.new_zero = again.contains(&from.id);
            let Ok(r) = r else { continue };
            // The very paths that the post writes, whatever way they came
            // here: nothing goes deeper than a Sheet allows.
            for t in &s.toolpaths {
                let found = crate::sheet::check(&r, &t.result).filter(Diagnostic::is_error);
                let Some(d) = found else { continue };
                let is = |id: &str| self.result(id).is_some_and(|x| Arc::ptr_eq(&x, &t.result));
                too_deep.push(match from.toolpaths.iter().find(|t| is(&t.id)) {
                    Some(t) => d.on(&t.id),
                    None => d,
                });
            }
        }
        if !too_deep.is_empty() {
            return Err(too_deep);
        }
        // The post's own warnings are in `cp` and come out first, once.
        let out = fluut_post::post(&job, &cp).map_err(|e| match e {
            // One error per reason, the summary first and each line below
            // (#87), as the CLI and the window show them.
            fluut_post::EmitError::Dialect(d) => d
                .groups
                .iter()
                .map(|g| {
                    let mut m = format!("cannot post: {}", g.summary());
                    for line in g.details() {
                        m.push_str("\n  ");
                        m.push_str(&line);
                    }
                    Diagnostic::error("post.dialect", m)
                })
                .collect(),
            e => err("post.emit", e.to_string()),
        })?;
        Ok((out, reports))
    }

    /// The Z the tool rises to before A turns at each Setup's start (spec
    /// 05 §5.6), by Setup in project order. An indexed Setup turns, and so
    /// does a rotary one after another Setup; the height is the larger turn
    /// clearance of the Setup and of the Setup before it, since the work on
    /// the table is one of the two. Also `(setup, error)` for each height
    /// whose spindle gauge line is above the machine's Z travel
    /// (`setup.clearance.index_travel`), and `(setup, tool)` for each height
    /// that was checked against that travel for a tool with no overall
    /// length (`cam.tool.length_missing`). A Setup's own height counts the
    /// fixtures within the X range its tools reach (`Session::tool_reach`).
    #[allow(clippy::type_complexity)]
    fn turn_heights(
        &self,
    ) -> (
        Vec<Option<f64>>,
        Vec<(String, Diagnostic)>,
        Vec<(String, String)>,
    ) {
        let mut heights = Vec::new();
        let mut errors = Vec::new();
        let mut unmeasured = Vec::new();
        let mut prev: Option<Option<f64>> = None;
        let in_program = self.in_program();
        for (si, r) in resolve_all(&self.project).into_iter().enumerate() {
            let Ok(r) = r else {
                heights.push(None);
                continue;
            };
            let own = self
                .setup_bodies(&r)
                .and_then(|b| SetupFrame::new(&r, b))
                .ok()
                .and_then(|f| f.turn_clearance_reaching(self.tool_reach(si, &in_program)));
            let turns = match r.kind {
                SetupKind::Indexed => true,
                SetupKind::Rotary => prev.is_some(),
                SetupKind::ThreeAxis | SetupKind::Sheet => false,
            };
            let h = own
                .into_iter()
                .chain(prev.flatten())
                .reduce(f64::max)
                .filter(|_| turns);
            prev = Some(own);
            heights.push(h);
            // W's zero lies on the axis: Z in W is machine Z − the axis's,
            // where the machine gives it (#215).
            let Some(h) = h else { continue };
            let Ok(m) = self.project_machine() else {
                continue;
            };
            let axis = m.turning_axis().and_then(|a| a.centre[2]);
            if let (Some([_, top]), Some(axis)) = (m.fields.travel.z, axis) {
                // The turn comes before the Setup's first tool change: the
                // tool of the Setups before is in the spindle.
                let divided = self.divided();
                let last = program::last_before(divided.project(), si, &in_program);
                let tref = last.map(|(_, t)| t.tool_ref());
                let tool = tref.and_then(|r| self.tools.get(r));
                if let (Some(t), Some(tref)) = (tool, tref)
                    && t.gauge_length().is_none()
                {
                    unmeasured.push((r.id.clone(), tref.to_owned()));
                }
                if let Some(d) = travel_error(&r.id, h, tool, top, axis, travel::machine_name(&m)) {
                    errors.push((r.id.clone(), d));
                }
            }
        }
        (heights, errors, unmeasured)
    }

    /// How far beyond the ends of the stock in X the tools of Setup `si`
    /// reach: the largest cutter radius among its toolpaths that cut. A
    /// fixture within that range of the stock can be met by the tool.
    fn tool_reach(
        &self,
        si: usize,
        in_program: &dyn Fn(&fluut_model::project::Toolpath) -> bool,
    ) -> f64 {
        self.divided().project().setups[si]
            .toolpaths
            .iter()
            .filter(|t| in_program(t))
            .filter_map(|t| self.tools.get(t.tool_ref()))
            .map(|t| t.radius())
            .fold(0.0, f64::max)
    }

    /// Calculates what says which tool is in the spindle at a turn of the
    /// Setups that `chosen` accepts, when it lies in a Setup that is left out
    /// of the program: the toolpaths before it, from the last one, as far as
    /// the first that cuts (#224). Their messages are not the program's.
    fn calculate_spindle_tools(&mut self, chosen: &dyn Fn(&str) -> bool) {
        let divided = self.divided();
        let project = divided.project();
        let mut walks: Vec<Vec<String>> = Vec::new();
        for (si, r) in resolve_all(project).into_iter().enumerate() {
            if r.is_ok_and(|r| r.kind.is_rotary() && chosen(&r.id)) {
                let before = project.setups[..si].iter().rev();
                let before = before.flat_map(|s| s.toolpaths.iter().rev()).filter(|t| {
                    t.is_enabled() && t.kind() != fluut_model::params::ToolpathTypeId::ManualNc
                });
                walks.push(before.map(|t| t.id.clone()).collect());
            }
        }
        for ids in walks {
            for id in ids {
                if self.result(&id).is_none() {
                    self.calculate(&Targets::Toolpaths(vec![id.clone()]));
                }
                // What cannot be calculated counts as one that cuts.
                if self.result(&id).is_none_or(|r| fluut_post::moves_tool(&r)) {
                    break;
                }
            }
        }
    }

    fn post_job(
        &self,
        resolved: &fluut_model::Resolved,
        post_id: &str,
        opts: &PostOptions,
        m: &Machine,
        turns: &[Option<f64>],
        approaches: &[Option<fluut_post::Approach>],
    ) -> PostJob {
        let mut setups = Vec::new();
        let divided = self.divided();
        let project = divided.project();
        let setups_r = resolve_all(project);
        for (si, (s, rs)) in project.setups.iter().zip(&setups_r).enumerate() {
            let Ok(rs) = rs else { continue };
            let mut toolpaths = Vec::new();
            for t in s.toolpaths.iter().filter(|t| t.is_enabled()) {
                if t.kind() == fluut_model::params::ToolpathTypeId::ManualNc {
                    // No tool: the post keeps the active one (D15b §9,
                    // decision 16) and emits only the markers.
                    let Some(result) = self.result(&t.id) else {
                        continue;
                    };
                    let prev = toolpaths.last().cloned();
                    toolpaths.push(ToolpathJob {
                        name: t.name.clone(),
                        kind: t.kind().as_str().to_owned(),
                        result,
                        ..prev.unwrap_or_else(|| ToolpathJob {
                            name: String::new(),
                            kind: String::new(),
                            tool: ToolInfo::default(),
                            spindle_rpm: 0.0,
                            coolant: fluut_post::Coolant::Off,
                            feeds: Feeds::default(),
                            tap_pitch: None,
                            chip_break_retract: None,
                            safe_z: 0.0,
                            result: Arc::new(ToolpathResult::new(Vec::new()).expect("empty")),
                        })
                    });
                    continue;
                }
                let (Some(result), Some(tool)) = (self.result(&t.id), self.tools.get(t.tool_ref()))
                else {
                    continue;
                };
                let p = resolve(&t.params, tool, rs.material.as_deref());
                let f = p.tool.feed;
                let rpm = p.tool.spindle_rpm.unwrap_or(0.0);
                // A tap feeds at rpm × pitch, set at post time (D15b §3.1):
                // the post works it out for the speed it writes (#86).
                let tap_pitch = p
                    .drill()
                    .filter(|d| d.cycle == DrillCycle::Tap)
                    .and_then(|d| d.pitch);
                let plunge = match tap_pitch {
                    Some(pitch) => rpm * pitch,
                    None => f.plunge.unwrap_or(0.0),
                };
                let safe_z = result
                    .segments()
                    .find_map(|x| x.start())
                    .map_or(0.0, |a| a.xyz.z());
                toolpaths.push(ToolpathJob {
                    name: t.name.clone(),
                    kind: t.kind().as_str().to_owned(),
                    tool: ToolInfo {
                        number: tool.number,
                        name: if tool.name.is_empty() {
                            tool.id.clone()
                        } else {
                            tool.name.clone()
                        },
                        diameter: tool.diameter,
                        corner_radius: tool.corner_radius(),
                    },
                    spindle_rpm: p.tool.spindle_rpm.unwrap_or(0.0),
                    coolant: match p.tool.coolant {
                        Coolant::Off => fluut_post::Coolant::Off,
                        Coolant::Flood => fluut_post::Coolant::Flood,
                        Coolant::Mist => fluut_post::Coolant::Mist,
                    },
                    feeds: Feeds {
                        cut: f.cut.unwrap_or(0.0),
                        plunge,
                        ramp: f.ramp.unwrap_or(0.0),
                        lead_in: f.lead_in.unwrap_or(0.0),
                        lead_out: f.lead_out.unwrap_or(0.0),
                        transition: f.transition.unwrap_or(0.0),
                    },
                    tap_pitch,
                    chip_break_retract: p.drill().map(|d| d.chip_break_retract),
                    safe_z,
                    result,
                });
            }
            setups.push(SetupJob {
                name: s.name.clone(),
                kind: match rs.kind {
                    // The machine sees no difference.
                    SetupKind::ThreeAxis | SetupKind::Sheet => fluut_post::SetupKind::ThreeAxis,
                    SetupKind::Rotary => fluut_post::SetupKind::Rotary,
                    SetupKind::Indexed => fluut_post::SetupKind::Indexed,
                },
                work_offset: rs.work_offset.clone(),
                index_a: (rs.kind == SetupKind::Indexed).then_some(rs.index_angle),
                turn_z: turns.get(si).copied().flatten(),
                approach: approaches.get(si).copied().flatten(),
                new_zero: false,
                zero_words: crate::sheet::zero_in_words(rs).unwrap_or_default(),
                toolpaths,
            });
        }
        PostJob {
            project_name: self.project.name.clone(),
            notes: opts.notes.clone(),
            date: opts.date.clone(),
            time: opts.time.clone(),
            provenance: Provenance::of(resolved, post_id).on_machine(&m.resolved),
            machine: MachineInfo {
                name: if m.fields.name.is_empty() {
                    m.id.clone()
                } else {
                    m.fields.name.clone()
                },
                tool_changer: m.fields.tool_changer.kind.as_str().into(),
                has_rotary: m.has_rotary(),
                rotary: rotary_out(m),
                tool_change: m.fields.tool_changer.style,
                reprobe_z: m.fields.tool_changer.reprobe_z,
                homed: m.fields.is_homed(),
                z_top: m.fields.travel.z.map(|[_, top]| top),
                touch_plate: (m.fields.tool_changer.z_probe == ZProbe::TouchPlate)
                    .then_some(m.fields.touch_plate)
                    .flatten(),
                park_at_end: m.fields.park.at_end,
            },
            setups,
        }
    }
}

/// How to fix a machine the library cannot load (#95).
const MACHINE_FIX: &str = "Add its file to the project's `machines` folder, or name a machine \
     FluutCAM has, such as `fluut/generic-3axis-router@1`";

/// The rotary and indexed Setups of `p`, as (id, name).
fn rotary_setups(p: &Project) -> Vec<(String, String)> {
    p.setups
        .iter()
        .zip(resolve_all(p))
        .filter(|(_, r)| r.as_ref().is_ok_and(|r| r.kind.is_rotary()))
        .map(|(s, _)| {
            let name = if s.name.is_empty() { &s.id } else { &s.name };
            (s.id.clone(), name.clone())
        })
        .collect()
}

/// Why the rotary axes `m` has cannot cut a rotary or indexed Setup (#88):
/// none lies along X, or the one that does has a name that is no word
/// letter, so a program would turn another axis or none. A machine with no
/// rotary axis at all is not checked here: such Setups are refused when
/// they are made (#95).
fn rotary_axis_gap(m: &Machine) -> Option<String> {
    let axes = &m.fields.axis.rotary;
    match m.turning_axis() {
        Some(a) if RotaryLetter::from_name(&a.name).is_none() => Some(format!(
            "the rotary axis \"{}\" of the machine {} must be named A, B or C, the letter of \
             its angles in the program",
            a.name, m.id
        )),
        Some(_) => None,
        None => axes.first().map(|a| {
            format!(
                "the rotary axis {} of the machine {} turns about {}, and rotary Setups need one \
                 parallel to X",
                a.name,
                m.id,
                a.parallel_to.to_ascii_uppercase()
            )
        }),
    }
}

/// What a program needs of the rotary axis along X: its letter, sense and
/// clamp codes (#69, #88).
fn rotary_out(m: &Machine) -> RotaryOut {
    let Some(a) = m.turning_axis() else {
        return RotaryOut::default();
    };
    let code = |c: &Option<String>| {
        c.as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_owned)
    };
    RotaryOut {
        letter: RotaryLetter::from_name(&a.name).unwrap_or_default(),
        reversed: a.direction == Direction::LeftHand,
        clamp: code(&a.clamp),
        unclamp: code(&a.unclamp),
        max_rpm: a.max_rpm,
        continuous: a.continuous,
        unwind: a.unwind,
    }
}

/// What a calculation needs of the A axis.
fn rotary_axis(m: &Machine) -> Option<RotaryAxisInfo> {
    let a = m.turning_axis()?;
    Some(RotaryAxisInfo {
        continuous: a.continuous,
        unwind: a.unwind,
        reversed: a.direction == Direction::LeftHand,
        limits_deg: match a.limits_deg.as_slice() {
            [lo, hi] => Some((*lo, *hi)),
            _ => None,
        },
    })
}

/// What a calculation does in one Setup.
struct SetupPlan {
    /// Toolpaths to calculate (or take from the cache).
    wanted: Vec<bool>,
    /// The in-process stock is kept, and updated by the toolpaths before
    /// this index; `None` when nothing reads it.
    feed_until: Option<usize>,
    /// A later `from_previous` Setup starts from this one's final stock.
    source: bool,
}

/// Which toolpaths to calculate for `targets`, and where the in-process
/// stock is needed (D08 §7). A toolpath that uses the stock
/// ([`crate::graph::uses_stock`]) needs every earlier toolpath of its Setup
/// and the whole of the Setup its stock comes from (`from_previous`, spec
/// 03 §3.9.6). From the last Setup back, so chains of children reach their
/// first ancestor.
fn stock_plan(
    divided: &Divided,
    resolved: &[Result<ResolvedSetup, Diagnostic>],
    targets: &Targets,
    tools: &fluut_model::tools::ToolStore,
) -> Vec<SetupPlan> {
    let p = divided.project();
    // Who names a plan means all its parts, and who names an inlay both halves.
    let wants = |ids: &Vec<String>, id: &String| ids.iter().any(|x| divided.is_of(id, x));
    let mut plan: Vec<SetupPlan> = p
        .setups
        .iter()
        .map(|s| SetupPlan {
            wanted: s
                .toolpaths
                .iter()
                .map(|t| match targets {
                    Targets::All => true,
                    Targets::Toolpaths(ids) => wants(ids, &t.id),
                })
                .collect(),
            feed_until: None,
            source: false,
        })
        .collect();
    for si in (0..p.setups.len()).rev() {
        let s = &p.setups[si];
        let sp = &mut plan[si];
        if sp.source {
            sp.wanted.iter_mut().for_each(|w| *w = true);
            sp.feed_until = Some(s.toolpaths.len());
        } else {
            sp.feed_until = s.toolpaths.iter().zip(&sp.wanted).rposition(|(t, w)| {
                *w && t.is_enabled() && crate::graph::uses_stock(t, tools.get(t.tool_ref()))
            });
            if let Some(i) = sp.feed_until {
                sp.wanted[..i].iter_mut().for_each(|w| *w = true);
            }
        }
        if sp.feed_until.is_some()
            && let Ok(r) = &resolved[si]
            && let Some(parent) = carried_from(r)
            && let Some(pi) = p.setup_index(parent)
        {
            plan[pi].source = true;
        }
    }
    plan
}

/// The Setup whose stock `r` starts from, for `stock = from_previous`.
fn carried_from(r: &ResolvedSetup) -> Option<&str> {
    match r.stock {
        Some(fluut_model::project::StockSpec::FromPrevious) => r.based_on.as_deref(),
        _ => None,
    }
}

/// The resolved rotary position of a Setup in degrees: its index angle,
/// 0 for `three_axis` and `rotary` Setups.
fn setup_angle(r: &ResolvedSetup) -> f64 {
    if r.kind == SetupKind::Indexed {
        r.index_angle
    } else {
        0.0
    }
}

/// The in-process stock a Setup starts from: its parent's final stock
/// turned into its frame for `from_previous` (D08 §7, CH-15), else its
/// own stock. Parent and child share the rotary axis and the zero (spec
/// 03 §3.9.4), so the child's frame is the parent's turned about X by the
/// difference of their angles.
fn carried_stock(
    r: &ResolvedSetup,
    resolved: &[Result<ResolvedSetup, Diagnostic>],
    p: &Project,
    finals: &BTreeMap<String, LayeredStock>,
    f: &SetupFrame,
) -> LayeredStock {
    let own = f.initial_stock();
    let Some(pid) = carried_from(r) else {
        return own;
    };
    let (Some(parent), Some(Ok(pr))) = (
        finals.get(pid),
        p.setup_index(pid).and_then(|i| resolved.get(i)),
    ) else {
        return own;
    };
    match (parent.frame, own.frame) {
        (StockFrame::Cylindrical, StockFrame::Cylindrical) => parent.clone(),
        // A rotary child of a planar parent: its own cylinder holds all
        // the material.
        (StockFrame::Planar, StockFrame::Cylindrical) => own,
        _ => parent.reframed(setup_angle(r) - setup_angle(pr)),
    }
}

/// Takes what `result` cut out of `stock` (D08 §7): out of its top map for
/// every type that cuts, and out of its layers for the 2-D and roughing
/// types (#47). The stock keeps the toolpath's tolerance, for the rest
/// roughing that reads it (#55). It stops when `go` says so: the stock is
/// then of no use.
fn update_stock(
    stock: &mut LayeredStock,
    result: &ToolpathResult,
    t: &fluut_model::project::Toolpath,
    tool: &fluut_model::tools::Tool,
    rs: &ResolvedSetup,
    go: &mut dyn FnMut() -> bool,
) {
    let p = resolve(&t.params, tool, rs.material.as_deref());
    let tol = p.passes.machining_tolerance.max(1e-4);
    stock.shaped_to(tol);
    // The control has the tool beside the path, not on it.
    let aside =
        crate::sim::control_radius(t, tool).map(|r| fluut_cam::control::surely_cut(result, r, tol));
    let result = match &aside {
        None => result,
        Some(Ok(r)) => r,
        // Nothing counts as cut then.
        Some(Err(_)) => return,
    };
    let whole = !t.kind().updates_layers() || stock.apply_while(result, Sweep::of(tool), tol, go);
    if !whole || !go() {
        return;
    }
    stock.carve(result, &Profile::of(tool));
}

/// The first place where the tool meets a fixture: on `way` if the control
/// moves it aside there, else on `result`. The segment is that of `result`.
fn met(
    fixtures: &[crate::fixture::FixtureShape],
    result: &ToolpathResult,
    way: Option<&Moved>,
    tool: &fluut_sim::Assembly,
    turning: bool,
) -> Option<crate::fixture::check::Hit> {
    let path = way.map_or(result, |w| &w.result);
    let mut hit = crate::fixture::check::finding(fixtures, path, tool, turning)?;
    if let Some(w) = way {
        hit.segment = w.of[hit.segment];
    }
    Some(hit)
}

/// `g`, with a note when it cuts into the table or past an edge; an error when
/// it goes deeper than its Sheet allows ([`crate::sheet::check`]).
fn within_sheet(
    mut g: fluut_cam::Generated,
    t: &fluut_model::project::Toolpath,
    tool: &fluut_model::tools::Tool,
    s: &ResolvedSetup,
) -> Result<fluut_cam::Generated, fluut_cam::CamError> {
    let found = crate::sheet::check(s, &g.result).map(|d| d.on(&t.id));
    let too_deep = found.as_ref().is_some_and(Diagnostic::is_error);
    g.diagnostics.extend(found);
    if too_deep {
        return Err(fluut_cam::CamError::Invalid(g.diagnostics));
    }
    // A face goes past every edge: that is how it leaves no rim.
    if s.kind == SetupKind::Sheet && t.kind() != fluut_model::params::ToolpathTypeId::Face {
        let way =
            crate::sim::moved(t, tool, &g.result, Back::Low).map_err(fluut_cam::CamError::Path)?;
        let path = way.as_ref().map_or(&g.result, |w| &w.result);
        let past = crate::sheet::past_edges(s, path, &Profile::of(tool));
        g.diagnostics.extend(past.into_iter().map(|d| d.on(&t.id)));
    }
    Ok(g)
}

/// The moves of `g` between cuts over the fixtures of its Setup, with a
/// warning where a move that cuts meets one, and one where the toolpath's
/// clearance height is not above them ([`crate::fixture::clear`]).
fn over_fixtures(
    mut g: fluut_cam::Generated,
    input: &StrategyInput,
    fr: &SetupFrame,
) -> Result<fluut_cam::Generated, fluut_cam::CamError> {
    let Some(tool) = assembly(input.tool) else {
        return Ok(g);
    };
    let turning = fr.rotary.is_some();
    let safety = resolve(&input.toolpath.params, input.tool, input.material)
        .linking
        .safety_distance;
    let clear = Clear::new(&fr.fixtures, turning, &tool, safety, input.env.stock_top);
    let Some(clear) = clear else {
        return Ok(g);
    };
    let mut warn = |code: &str, m: String| {
        g.diagnostics
            .push(Diagnostic::warning(code, m).on(&input.toolpath.id));
    };
    let ends = |r: &ToolpathResult| {
        let first = r.segments().find_map(|s| s.start().map(|p| p.xyz.z()));
        let last = r.segments().filter_map(|s| s.end()).last();
        first
            .into_iter()
            .chain(last.map(|p| p.xyz.z()))
            .reduce(f64::min)
    };
    // One that turns with A raises them as it raises the turn: no news.
    if let (Some(z), Some(top)) = (ends(&g.result), crate::fixture::still_top(&fr.fixtures))
        && z <= top
    {
        warn(
            "cam.fixture.clearance",
            format!(
                "the clearance height (Z {z:.3}) is not above the fixtures, whose top is at Z \
                 {top:.3}: the toolpath starts and ends at Z {:.3} instead",
                clear.over_all()
            ),
        );
    }
    if let Some(r) = clear.apply(&g.result).map_err(fluut_cam::CamError::Path)? {
        g.result = r;
    }
    let way = crate::sim::moved(input.toolpath, input.tool, &g.result, Back::Low)
        .map_err(fluut_cam::CamError::Path)?;
    if let Some(hit) = met(&fr.fixtures, &g.result, way.as_ref(), &tool, turning) {
        warn(
            "cam.fixture.cut",
            format!(
                "the tool meets {}: only the moves between cuts go over a fixture",
                hit.text()
            ),
        );
    }
    Ok(g)
}

/// Stores a result in the cache folder, without the diagnostics that
/// depend on the post or on feeds and speeds: those are checked again when
/// it is used. A cache that cannot be written only costs time.
fn put(disk: &DiskCache, hash: &str, r: &ToolpathResult, diags: &[Diagnostic]) {
    let keep: Vec<Diagnostic> = diags
        .iter()
        .filter(|d| {
            !POST_RULES.contains(&d.code.as_str()) && !MACHINE_CHECKS.contains(&d.code.as_str())
        })
        .cloned()
        .collect();
    if let Err(e) = disk.put(hash, r, &keep) {
        log::info!(
            "result cache: cannot write {}: {e}",
            disk.file(hash).display()
        );
    }
}

/// The error of a lock that kept a project from opening for editing.
fn locked(path: &Path, e: &LockError) -> Diagnostic {
    let msg = format!("{}: {e}", path.display());
    match e {
        LockError::Io(_) => Diagnostic::error(crate::lock::CODE_UNAVAILABLE, msg),
        _ => Diagnostic::error("model.project.locked", msg),
    }
}

/// The codes of the machine's speed and feed checks: they read the feeds
/// and speed, which are not in a result's hash.
pub const MACHINE_CHECKS: [&str; 2] = [
    "param.tool_params.spindle_rpm.machine_range",
    "param.tool_params.feed.machine_max",
];

/// Validation codes that depend on the post. They are checked again at
/// post time for toolpaths taken from the cache.
const POST_RULES: &[&str] = &[
    "param.contour_2d.compensation.post",
    "param.tool_params.coolant.unsupported",
    "param.bore.helix.post",
    "param.drill.tap.post",
    "param.drill.cycle.expanded",
];

/// The error `setup.clearance.index_travel` when A turns at Setup `setup`
/// with the tool tip at Z `tip` in W, the Z travel of machine `machine` ends
/// at machine Z `top` and its rotary axis stands at machine Z `axis`, where W
/// has its zero. Travel limits are machine coordinates of the spindle gauge
/// line (spec 02 §2.3), so the gauge line, at the tip + the gauge length of
/// `tool`, is compared; with no known length, the tip.
fn travel_error(
    setup: &str,
    tip: f64,
    tool: Option<&fluut_model::tools::Tool>,
    top: f64,
    axis: f64,
    machine: &str,
) -> Option<Diagnostic> {
    let given = travel::given_by(machine);
    let top = top - axis;
    let gauge = tool.and_then(|t| t.gauge_length().map(|l| (t, l)));
    let line = tip + gauge.map_or(0.0, |(_, l)| l);
    if line <= top {
        return None;
    }
    let what = match (gauge, tool) {
        (Some((t, l)), _) => format!(
            "the spindle gauge line at Z {line:.3} (tool `{}`, gauge length {l:.3})",
            t.id
        ),
        (None, Some(t)) => format!(
            "the spindle gauge line at Z {line:.3} (tool `{}` has no overall length: \
             gauge length taken as 0)",
            t.id
        ),
        (None, None) => format!("the spindle gauge line at Z {line:.3} (no tool known)"),
    };
    Some(
        Diagnostic::error(
            "setup.clearance.index_travel",
            format!(
                "Setup `{setup}`: A turns with the tool tip at Z {tip:.3}, clear of the stock \
                 and the part, and {what}; the machine's Z travel ends at Z {top:.3} from the \
                 rotary axis, which stands at machine Z {axis:.3} ({given}), so the spindle would \
                 reach the top of its travel"
            ),
        )
        .at("clearance"),
    )
}

/// The warning `cam.tool.length_missing` for `tool`, which has no overall
/// length, when the turn clearance before A turns at `setups` is checked
/// against the Z travel and/or when its holder (`holder`) is to be checked.
fn length_warning(tool: &fluut_model::tools::Tool, setups: &[String], holder: bool) -> Diagnostic {
    let mut needs = Vec::new();
    if !setups.is_empty() {
        let names: Vec<String> = setups.iter().map(|s| format!("`{s}`")).collect();
        needs.push(format!(
            "the retract before A turns at Setup {} is checked against the machine's Z travel at the tool tip only, so a long tool can still pass it and reach the top of the travel",
            names.join(", ")
        ));
    }
    if holder {
        needs.push(
            "its holder starts at the overall length, so neither calculation nor simulation can place it, and toolpaths are not kept clear of it"
                .to_owned(),
        );
    }
    Diagnostic::warning(
        "cam.tool.length_missing",
        format!(
            "tool `{}` has no overall length: {}",
            tool.id,
            needs.join("; ")
        ),
    )
}

#[cfg(test)]
mod travel_tests {
    use super::travel_error;
    use fluut_model::tools::ToolLibrary;

    fn tool(extra: &str) -> fluut_model::tools::Tool {
        let src = format!(
            "format = \"fluut.tools/1\"
id = \"t\"
[[tool]]
id = \"flat-6\"
             shape = \"flat\"
diameter = 6.0
{extra}
"
        );
        ToolLibrary::parse(&src).unwrap().0.tools.remove(0)
    }

    #[test]
    fn the_gauge_line_is_checked_not_the_tip() {
        let t = tool(
            "overall_length = 60
holder = { diameter = 20, length = 40 }",
        );
        // The tip at 41.321 clears a travel top of 80; the gauge line does not.
        let d = travel_error("s2", 41.321, Some(&t), 80.0, 0.0, "M").unwrap();
        assert_eq!(d.code, "setup.clearance.index_travel");
        assert!(d.message.contains("tool tip at Z 41.321"), "{}", d.message);
        assert!(
            d.message.contains("gauge line at Z 141.321"),
            "{}",
            d.message
        );
        assert!(d.message.contains("gauge length 100.000"), "{}", d.message);
        assert!(d.message.contains("ends at Z 80.000"), "{}", d.message);
        assert!(travel_error("s2", 41.321, Some(&t), 141.321, 0.0, "M").is_none());
        assert!(travel_error("s2", 41.321, Some(&t), 150.0, 0.0, "M").is_none());
    }

    #[test]
    fn without_a_length_the_tip_is_checked() {
        let t = tool("");
        assert!(travel_error("s2", 41.0, Some(&t), 50.0, 0.0, "M").is_none());
        let d = travel_error("s2", 41.0, Some(&t), 30.0, 0.0, "M").unwrap();
        assert!(d.message.contains("no overall length"), "{}", d.message);
        let d = travel_error("s2", 41.0, None, 30.0, 0.0, "M").unwrap();
        assert!(d.message.contains("no tool known"), "{}", d.message);
    }
}
