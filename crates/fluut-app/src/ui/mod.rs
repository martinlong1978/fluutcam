// SPDX-License-Identifier: MIT OR Apache-2.0

//! The widget layer (D13 §6): `egui` with `egui_dock`.
//!
//! Widgets read view models and send requests to the job layer; they never
//! change the document themselves (D13 §1). The window repaints on input
//! and when the worker wakes it; while a job runs it repaints each frame so
//! the progress shows.

mod about;
mod arrange;
mod artwork;
mod browser;
mod built_in;
mod crash;
pub mod data_folder;
mod draw;
mod fit;
mod flat;
mod guide;
mod handles;
mod height_pick;
mod help;
mod history;
mod icons;
mod inlay;
mod inspector;
mod library_posts;
mod library_tools;
mod linked;
mod machines;
mod model_tools;
mod palette;
mod place;
mod places;
mod post_import;
mod post_warnings;
mod posting;
mod project;
mod ribbon;
mod shortcuts;
mod simulation;
mod templates;
mod timeline;
mod tool_import;
mod tool_libs;
mod tools;
mod triad;
mod updates;
mod view_cube;
mod viewport;

use crate::bench::Bench;
use crate::brand::{self, Palette, c};
use crate::dialogs::Dialogs;
use crate::jobs::{CalcTargets, Created, Edit, JobKind, Jobs, Outcome};
use crate::text::{data, diagnostic, tr, tr_args};
use crate::updates::Updates;
use crate::vm::Selection;
use crate::vm::artwork::place::Placing;
use crate::vm::artwork::select::ArtworkSel;
use crate::vm::guide::GuideState;
use crate::vm::inspector::tool_edit;
use crate::vm::pick::PickMode;
use crate::vm::playback::{Playback, StockColour};
use crate::vm::ribbon::{Command, Stage};
use crate::vm::status::StatusVm;
use eframe::egui::{self, Color32, CornerRadius, Stroke};
use eframe::egui_wgpu;
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use fluut_core::fluut_sim::Step;
use fluut_model::project::{DisplayUnit, half_of};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

pub use viewport::ViewportState;

/// Dock tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Browser,
    Viewport,
    Inspector,
    Messages,
    Simulation,
}

/// UI state that is not part of the document (D13 §2 `UiState`).
#[derive(Debug)]
pub struct UiState {
    /// The ribbon tab. Changing it changes the ribbon, nothing else.
    pub stage: Stage,
    pub selection: Selection,
    /// One tool of the selected toolpath, when it has several (`t1~2`): the
    /// view shows its path alone. [`UiState::part`] reads it.
    pub part: Option<String>,
    pub dark: bool,
    /// What the graphics card refused to draw (#231); the real window fills
    /// it, so that tests still fail on such an error.
    pub gpu_errors: crate::gpu::GpuErrors,
    /// The row of the Setup inspector that Stock or Work zero pointed at:
    /// the message id of its name.
    pub inspector_focus: Option<&'static str>,
    pub show_about: bool,
    /// Why a link of the About dialog did not open.
    pub about_note: Option<String>,
    pub show_settings: bool,
    /// **Open application data** (#228).
    pub data_folder: data_folder::DataFolder,
    /// The differences and the reset question of a shipped definition (#226).
    pub built_in_ui: built_in::BuiltInUi,
    /// Inspector tab per toolpath type (by group index).
    pub inspector_tab: usize,
    /// Text being typed into number fields, by field path, until it is
    /// committed.
    pub entries: BTreeMap<String, String>,
    /// Why the last entry was refused: `(field path, message)`.
    pub entry_error: Option<(String, String)>,
    /// What a toolpath lost when it got a list of tools: its id, and the
    /// names of the feeds.
    pub tools_note: Option<(String, String)>,
    /// Date and time for the post header; tests pin it.
    pub clock: fn() -> (String, String),
    /// Simulation playhead.
    pub playback: Playback,
    /// Show the simulated stock instead of the faces.
    pub show_stock: bool,
    /// How the simulated stock is coloured.
    pub stock_colour: StockColour,
    /// How far the step buttons move the playhead.
    pub step: Step,
    /// The finding looked at, in the work frame.
    pub focus: Option<[f32; 3]>,
    /// The place of a message that the user went to, in the work frame, and
    /// the one that the view is to turn to in the next frame.
    pub place: Option<[f64; 3]>,
    pub go_to: Option<[f64; 3]>,
    /// The browser row being renamed.
    pub renaming: Option<browser::Renaming>,
    /// The selection field being picked on the model.
    pub pick: Option<PickMode>,
    /// The height row that was picked last: what **Pick height** takes.
    pub last_height: crate::vm::height_pick::HeightRow,
    /// A new project waiting for its unit and machine (#95).
    pub new_project: Option<project::NewProject>,
    /// A close, Open or New waiting for the answer to the unsaved-changes
    /// question (issue #31).
    pub pending: Option<crate::vm::unsaved::Guard>,
    /// The window was told to close: the next close request goes through.
    pub closing: bool,
    /// The Vectric post import (D10 §6.1).
    pub post_import: crate::vm::post_import::PostImport,
    /// The tool library import (D16 §10.2).
    pub tool_import: crate::vm::tool_import::ToolImport,
    /// The Machines window (spec 02 §2.3).
    pub machines: crate::vm::machines::MachinesWindow,
    /// The Tools window of the Library tab (#63).
    pub library_tools: crate::vm::library_tools::ToolsWindow,
    /// The Posts window of the Library tab (#63).
    pub library_posts: crate::vm::library_posts::PostsWindow,
    pub templates: crate::vm::templates::TemplatesWindow,
    /// The program Post made, until it is written (#69).
    pub posting: Option<posting::Posting>,
    /// The program was out of date: make it again once no job runs.
    pub post_again: bool,
    /// The warnings of the last post, while their window shows (#78).
    pub post_warnings: crate::vm::post_warnings::PostWarnings,
    /// The browser's "Add tool library…" button was pressed; the frame
    /// opens the dialog (the browser has no access to the dialogs).
    pub add_tool_library: bool,
    /// Why the last library was not added, or that it was listed already.
    pub tool_lib_note: Option<String>,
    /// The "Getting started" card.
    pub guide: GuideState,
    /// Change detection for the linked models (spec 02 §2.6.3).
    pub links: crate::session::watch::LinkWatch,
    /// Change detection for the shipped definitions in the user folder.
    pub built_in: crate::session::watch::BuiltInWatch,
    /// The report of the last update, while it shows.
    pub update_report: Option<crate::vm::link::ReportVm>,
    /// "Update instead?" for a `.craftx` file the project links already.
    pub link_offer: Option<linked::Offer>,
    /// A `.craftx` file from the command line, until it is handled.
    pub launching: Option<PathBuf>,
    /// The launch file was sent to be read.
    pub launch_sent: Option<PathBuf>,
    /// A `.craftx` file waiting for its new project.
    pub new_for_link: Option<linked::NewForLink>,
    /// Turns of the view about the line of sight that commands asked for
    /// (radians, summed); the viewport starts the turn (#30).
    pub view_roll: f32,
    /// How rotary toolpaths are drawn: wrapped round the part, or as the
    /// machine moves (#44).
    pub path_frame: crate::scene::PathFrame,
    /// The 2D view of a Sheet (D19 §5.1).
    pub view2d: crate::vm::view2d::View2d,
    /// What a tool has begun to draw (#139).
    pub drawing: Option<draw::Drawing>,
    /// The artwork there was before an edit that adds some: the new one gets
    /// selected.
    pub select_new: Option<(u64, std::collections::BTreeSet<String>)>,
    /// What the last right click in the viewport hit: `Some(Background)`
    /// when nothing, so the menu is the background's; `None` otherwise (#27).
    pub viewport_menu: Option<crate::vm::ribbon::Target>,
    /// The crash report dialog after a restart (#67).
    pub crash: crate::vm::crash::CrashDialog,
    /// Opens a folder or an address on the desktop; tests replace it.
    pub open_external: fn(&std::ffi::OsStr) -> std::io::Result<()>,
    /// Width and height of artwork keep their proportions while one is typed.
    pub keep_size: bool,
    /// The windows about inlays (#147).
    pub inlay: inlay::InlayUi,
    /// Artwork that toolpaths use, to be deleted when the user says so.
    pub delete_artwork: Option<artwork::Deleting>,
    /// A drawing that was read, until the user says how it comes in.
    pub placing: Option<Placing>,
    /// Hidden bodies, Measure and Section view: how the viewport shows the
    /// model, never saved in the project (#61).
    pub display: crate::vm::Display,
    /// The program timeline along the bottom (#59).
    pub timeline: timeline::Timeline,
    /// The command palette, while it shows (#60).
    pub palette: Option<palette::Open>,
    /// The widget that had the keys before the palette opened; they go back
    /// to it on the next frame.
    pub focus_back: Option<(egui::Id, u8)>,
    /// The keys of the commands, with the user's changes (#112).
    pub keys: crate::vm::shortcuts::Keymap,
    /// The Keyboard shortcuts window (#112).
    pub keys_window: shortcuts::KeysWindow,
    /// The Undo history window shows (#112).
    pub history_open: bool,
    /// The Browser row to bring into view, and for how many more frames.
    pub reveal: Option<(browser::Reveal, u8)>,
}

impl Default for UiState {
    fn default() -> Self {
        UiState {
            stage: Stage::default(),
            selection: Selection::None,
            part: None,
            dark: true,
            gpu_errors: Default::default(),
            inspector_focus: None,
            show_about: false,
            about_note: None,
            show_settings: false,
            data_folder: data_folder::DataFolder::default(),
            built_in_ui: Default::default(),
            inspector_tab: 3,
            entries: BTreeMap::new(),
            entry_error: None,
            tools_note: None,
            clock: crate::session::now_utc,
            playback: Playback::default(),
            show_stock: true,
            stock_colour: StockColour::Plain,
            step: Step::Move,
            focus: None,
            place: None,
            go_to: None,
            renaming: None,
            pick: None,
            last_height: Default::default(),
            new_project: None,
            pending: None,
            closing: false,
            post_import: Default::default(),
            tool_import: Default::default(),
            machines: Default::default(),
            library_tools: Default::default(),
            library_posts: Default::default(),
            templates: Default::default(),
            posting: None,
            post_again: false,
            post_warnings: Default::default(),
            add_tool_library: false,
            tool_lib_note: None,
            guide: GuideState::default(),
            links: Default::default(),
            built_in: Default::default(),
            update_report: None,
            link_offer: None,
            launching: None,
            launch_sent: None,
            new_for_link: None,
            view_roll: 0.0,
            path_frame: crate::scene::PathFrame::Part,
            view2d: Default::default(),
            viewport_menu: None,
            crash: Default::default(),
            open_external: crate::desktop::open,
            keep_size: true,
            inlay: Default::default(),
            delete_artwork: None,
            placing: None,
            display: Default::default(),
            timeline: Default::default(),
            palette: None,
            focus_back: None,
            drawing: None,
            select_new: None,
            keys: Default::default(),
            keys_window: Default::default(),
            history_open: false,
            reveal: None,
        }
    }
}

impl UiState {
    /// Selects `item`, all of it.
    pub fn select(&mut self, item: Selection) {
        self.selection = item;
        self.part = None;
    }

    /// Selects the toolpath `id`, or the half of an inlay; for the id of a
    /// part, that part of it too.
    pub fn select_toolpath(&mut self, id: &str) {
        let item = Selection::of_toolpath(id);
        let whole = item.row_id().as_deref() == Some(id);
        self.select(item);
        self.part = (!whole).then(|| id.to_owned());
    }

    /// The part of the selected toolpath that is chosen.
    pub fn part(&self) -> Option<&str> {
        let part = self.part.as_deref()?;
        (self.selection == Selection::of_toolpath(part)).then_some(part)
    }
}

/// The application.
pub struct FluutApp {
    pub jobs: Jobs,
    pub ui: UiState,
    pub view: ViewportState,
    /// The update check (spec 06 §6.4). Off until [`FluutApp::with_updates`].
    pub updates: Updates,
    /// The native file dialogs.
    pub dialogs: Dialogs,
    dock: DockState<Tab>,
    render: Option<egui_wgpu::RenderState>,
    bench: Bench,
    /// Bench mode: the project has been calculated.
    bench_ready: bool,
    /// Snapshot revision the selection was last checked against.
    seen: u64,
}

impl std::fmt::Debug for FluutApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FluutApp")
            .field("ui", &self.ui)
            .finish_non_exhaustive()
    }
}

/// The default layout: browser left, inspector right, messages below the
/// viewport (S 08 §8.2).
fn default_dock() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewport]);
    let tree = dock.main_surface_mut();
    let [rest, _] = tree.split_left(NodeIndex::root(), 0.2, vec![Tab::Browser]);
    let [rest, _] = tree.split_right(rest, 0.68, vec![Tab::Inspector]);
    tree.split_below(rest, 0.8, vec![Tab::Messages, Tab::Simulation]);
    dock
}

impl FluutApp {
    /// Builds the app. `render` is `None` without a GPU (tests): the
    /// viewport then shows a notice. `open` is a project to open at start.
    pub fn new(
        ctx: &egui::Context,
        render: Option<egui_wgpu::RenderState>,
        open: Option<PathBuf>,
        t0: Instant,
    ) -> FluutApp {
        FluutApp::new_with(ctx, render, open, t0, false, None)
    }

    /// As [`FluutApp::new`], saying whether edits are journalled beside the
    /// project for crash recovery (the real window does; tests do not, as
    /// they open the sample projects in place), and the user folder (`user_dir`) every project reads machines,
    /// posts and tools from.
    pub fn new_with(
        ctx: &egui::Context,
        render: Option<egui_wgpu::RenderState>,
        open: Option<PathBuf>,
        t0: Instant,
        journal: bool,
        user_dir: Option<PathBuf>,
    ) -> FluutApp {
        ctx.set_fonts(brand::fonts());
        let ui = UiState::default();
        brand::apply_theme(ctx, ui.dark);
        let wake = ctx.clone();
        let mut jobs = Jobs::start_in(move || wake.request_repaint(), journal, user_dir);
        let wake = ctx.clone();
        let dialogs = Dialogs::new(move || wake.request_repaint());
        if let Some(p) = open {
            jobs.open(p);
        }
        FluutApp {
            jobs,
            view: ViewportState::new(render.as_ref()),
            ui,
            updates: Updates::off(),
            dialogs,
            dock: default_dock(),
            render,
            bench: Bench::from_env(t0),
            bench_ready: false,
            seen: 0,
        }
    }

    /// Turns the update check on: the first-start question, the daily check
    /// once the user has opted in, and Settings. A window built without this
    /// (tests) never asks and never uses the network.
    pub fn with_updates(mut self, updates: Updates) -> FluutApp {
        // The "Getting started" card shows until the user has closed it.
        self.ui.guide.open = !updates.guide_dismissed();
        self.ui.timeline.strip.open = !updates.timeline_folded();
        self.ui.keys = crate::vm::shortcuts::Keymap::from_settings(updates.shortcuts());
        self.updates = updates;
        self
    }

    /// Looks for crash reports in `dir` that the user has not been shown;
    /// the newest opens in the crash report dialog (#67).
    pub fn with_crash_reports(mut self, dir: &std::path::Path) -> FluutApp {
        self.ui.crash = crate::vm::crash::CrashDialog::load(dir);
        self
    }

    /// Replaces the worker, for a test that needs its journal on or off.
    #[cfg(test)]
    pub(crate) fn with_jobs(mut self, jobs: Jobs) -> FluutApp {
        self.jobs = jobs;
        self
    }

    /// Opens the linked model `path` (`fluutcam <file.craftx>`): in a new
    /// project, or, when the project opened with it links the same design,
    /// with the offer to update that model instead (spec 02 §2.6.4).
    pub fn open_linked(mut self, path: PathBuf) -> FluutApp {
        self.ui.launching = Some(path);
        self
    }

    /// Brings a dock tab to the front (the screenshot tool uses it).
    pub fn show_tab(&mut self, tab: Tab) {
        if let Some(found) = self.dock.find_tab(&tab) {
            let _ = self.dock.set_active_tab(found);
        }
    }

    /// Requests from the widgets go through here.
    pub fn edit(&mut self, e: Edit) {
        self.jobs.edit(e);
    }

    /// Keeps the selection valid after the document changes.
    fn on_snapshot(&mut self) {
        let Some(s) = self.jobs.snapshot.clone() else {
            return;
        };
        if s.revision == self.seen {
            return;
        }
        self.seen = s.revision;
        let valid = match &self.ui.selection {
            Selection::None => false,
            Selection::Model => true,
            Selection::ToolLibrary(i) => *i < s.project.tool_libraries.len(),
            Selection::Setup(id)
            | Selection::Face { setup: id, .. }
            | Selection::Edge { setup: id, .. } => s.project.setup(id).is_some(),
            Selection::Toolpath(id) => s.project.toolpath(id).is_some(),
            Selection::Half { inlay, .. } => s.project.inlay(inlay).is_some(),
            Selection::Body(id) => crate::vm::bodies::all(&s).contains(id),
            Selection::Artwork(a) => {
                let kept = a.kept(&s);
                let valid = kept != Selection::None;
                if valid {
                    self.ui.selection = kept;
                }
                valid
            }
        };
        if (self.ui.part.as_deref()).is_some_and(|p| s.toolpath(p).is_none()) {
            self.ui.part = None;
        }
        // Bodies no longer in the model are not hidden any more.
        let all = crate::vm::bodies::all(&s);
        self.ui.display.hidden.retain(|b| all.contains(b));
        let rows = crate::vm::paths::all(&s);
        self.ui.display.hidden_paths.retain(|t| rows.contains(t));
        if !valid {
            self.ui.selection = s
                .project
                .setups
                .first()
                .map_or(Selection::None, |st| Selection::Setup(st.id.clone()));
        }
        if let Some(e) = &s.edit_error {
            self.ui.entry_error = Some((String::new(), e.clone()));
        }
    }

    /// One frame of UI. Separate from `eframe::App` so tests can drive it.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        if self.jobs.poll() {
            self.on_snapshot();
        }
        // What an add operation made becomes the selection.
        match self.jobs.created.take() {
            Some(Created::Setup(id)) => self.ui.selection = Selection::Setup(id),
            Some(Created::Toolpath(id)) => {
                // The guide chose a tool for the toolpath it asked for.
                if let Some(tool) = self.ui.guide.pending_tool.take() {
                    self.jobs.edit(Edit::Model(tool_edit(&id, &tool)));
                }
                self.ui.select_toolpath(&id);
            }
            Some(Created::Artwork { id, sheet }) => {
                self.ui.selection = ArtworkSel::whole(Some(&sheet), &id).into();
            }
            None => {}
        }
        self.ui.guide.observe(self.jobs.last.as_ref());
        // Keys being recorded are for nothing else.
        shortcuts::capture(ui.ctx(), &mut self.ui);
        arrange::keys(ui.ctx(), &mut self.view.arrange);
        let modal = self.modal_open();
        draw::select_new(&self.jobs, &mut self.ui);
        if !modal && self.ui.palette.is_none() {
            draw::keys(ui.ctx(), &mut self.jobs, &mut self.ui);
        }
        palette::frame(
            ui.ctx(),
            &mut self.jobs,
            &mut self.ui,
            &mut self.dialogs,
            modal,
        );
        let esc_is_free = self.esc_is_free(ui.ctx());
        self.keep_pick(ui.ctx());
        self.keep_display(ui.ctx());
        project::intercept_close(ui.ctx(), &mut self.jobs, &mut self.ui);
        if let Some(p) = self.dialogs.poll() {
            use crate::dialogs::DialogKind as K;
            match p.kind {
                K::ImportToolsSource | K::ImportToolsTarget => {
                    tool_import::picked(ui.ctx(), &self.jobs, &mut self.ui, &mut self.dialogs, p)
                }
                K::ImportPostSource | K::ImportPostTarget => {
                    post_import::picked(ui.ctx(), &self.jobs, &mut self.ui, &mut self.dialogs, p)
                }
                K::AddToolLibrary => tool_libs::picked(&mut self.jobs, &mut self.ui, p),
                K::PostOutput | K::PostFolder { .. } => {
                    let confirmed = self.dialogs.confirms_overwrite();
                    posting::picked(&mut self.jobs, &mut self.ui, p, confirmed);
                }
                _ => project::picked(ui.ctx(), &mut self.jobs, &mut self.ui, p),
            }
        }
        if std::mem::take(&mut self.ui.add_tool_library) {
            tool_libs::ask(&self.jobs, &mut self.dialogs);
        }
        linked::tick(ui.ctx(), &mut self.jobs, &mut self.ui, &mut self.dialogs);
        tool_import::tick(ui.ctx(), &mut self.ui, &self.dialogs);
        post_import::tick(ui.ctx(), &mut self.ui, &self.dialogs);
        if self.bench.timing_frames() && !self.bench_ready && !self.jobs.is_busy() {
            // Time frames with the toolpaths on screen: calculate first, and
            // with `FLUUT_BENCH_SIM` simulate the first Setup too.
            match &self.jobs.last {
                Some((JobKind::Open, Outcome::Opened { .. })) => {
                    self.jobs.calculate(CalcTargets::All);
                }
                Some((JobKind::Calculate, _)) if self.bench.simulate() => {
                    let first = self
                        .jobs
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.project.setups.first().map(|st| st.id.clone()));
                    match first {
                        Some(id) => {
                            self.jobs.simulate(&id);
                            // The stock shows on this stage only.
                            self.ui.stage = Stage::Simulate;
                        }
                        None => self.bench_ready = true,
                    }
                }
                _ => self.bench_ready = true,
            }
            if self.bench_ready {
                let info = self.render.as_ref().map(|r| {
                    let a = r.adapter.get_info();
                    format!(
                        "adapter=\"{}\" backend={:?} type={:?} driver=\"{} {}\" format={:?}",
                        a.name, a.backend, a.device_type, a.driver, a.driver_info, r.target_format
                    )
                });
                let sim = self
                    .jobs
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| !s.sims.is_empty());
                let px = ui.ctx().content_rect().size() * ui.ctx().pixels_per_point();
                self.bench.header(info, px, sim);
            }
        }
        self.playback(ui.ctx());
        self.updates.tick();
        if self.updates.is_active() {
            // So a day-old session still checks without input.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(3600));
        }
        let timing = !self.bench.timing_frames() || self.bench_ready;
        if timing && self.bench.frame(&mut self.view.camera) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.bench.continuous() || self.jobs.is_busy() {
            ui.ctx().request_repaint();
        }
        let p = *Palette::get(self.ui.dark);
        egui::Panel::top("title")
            .frame(egui::Frame::new().fill(c(p.base)).inner_margin(6.0))
            .show(ui, |ui| self.title_bar(ui, &p));
        egui::Panel::top("ribbon")
            .frame(egui::Frame::new().fill(c(p.raised)).inner_margin(6.0))
            .show(ui, |ui| {
                ribbon::show(ui, &mut self.jobs, &mut self.ui, &mut self.dialogs);
            });
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(c(p.base)).inner_margin(6.0))
            .show(ui, |ui| self.status_bar(ui, &p));
        timeline::show(ui, &mut self.jobs, &mut self.ui, &mut self.dialogs);
        self.updates
            .set_timeline_folded(!self.ui.timeline.strip.open);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(c(p.base)))
            .show(ui, |ui| {
                let mut tabs = Tabs {
                    jobs: &mut self.jobs,
                    ui: &mut self.ui,
                    dialogs: &mut self.dialogs,
                    view: &mut self.view,
                    render: self.render.as_ref(),
                };
                DockArea::new(&mut self.dock)
                    .show_close_buttons(false)
                    .show_leaf_close_all_buttons(false)
                    .tab_context_menus(false)
                    .show_inside(ui, &mut tabs);
            });
        project::units_prompt(ui.ctx(), &mut self.jobs, &mut self.ui);
        place::prompt(ui.ctx(), &mut self.jobs, &mut self.ui);
        artwork::delete_prompt(ui.ctx(), &mut self.jobs, &mut self.ui);
        inlay::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        project::unsaved_prompt(ui.ctx(), &mut self.jobs, &mut self.ui, &mut self.dialogs);
        project::recovery_prompt(ui.ctx(), &mut self.jobs, &self.ui);
        project::lock_prompt(ui.ctx(), &mut self.jobs, &self.ui);
        linked::offer(ui.ctx(), &mut self.jobs, &mut self.ui, &mut self.dialogs);
        linked::report(ui.ctx(), &mut self.ui);
        tool_import::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        post_import::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        machines::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        library_tools::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        library_posts::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        built_in::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        templates::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        posting::prompt(ui.ctx(), &mut self.jobs, &mut self.ui, &mut self.dialogs);
        self.ui.post_warnings.observe(&self.jobs);
        post_warnings::show(ui.ctx(), &mut self.ui);
        guide::show(
            ui.ctx(),
            &mut self.jobs,
            &mut self.ui,
            &mut self.dialogs,
            &mut self.updates,
        );
        about::show(ui.ctx(), &mut self.ui);
        history::show(ui.ctx(), &mut self.jobs, &mut self.ui);
        shortcuts::show(ui.ctx(), &mut self.ui);
        self.updates.set_shortcuts(self.ui.keys.to_settings());
        let data = self.jobs.user_dir.clone();
        if updates::settings(ui.ctx(), &mut self.ui, &mut self.updates, data.as_deref()) {
            let vm = ribbon::vm_for(&self.jobs, &self.ui, &self.ui.selection);
            let (jobs, state) = (&mut self.jobs, &mut self.ui);
            ribbon::run(Command::OpenDataFolder, &vm, jobs, state, &mut self.dialogs);
        }
        self.ui.data_folder.show(ui.ctx());
        updates::prompt(ui.ctx(), &mut self.updates);
        crash::show(ui.ctx(), &mut self.ui);
        self.leave_artwork(ui.ctx(), esc_is_free);
    }

    /// A modal dialog or a question of the window shows: the palette does
    /// not open over it.
    fn modal_open(&self) -> bool {
        let ui = &self.ui;
        ui.pending.is_some()
            || ui.crash.shown().is_some()
            || ui.new_project.is_some()
            || ui.link_offer.is_some()
            || ui.delete_artwork.is_some()
            || ui.inlay.asks()
            || ui.built_in_ui.asks()
            || ui.placing.is_some()
            || self.jobs.recovery.is_some()
            || self.jobs.locked.is_some()
            || self.updates.needs_prompt()
    }

    /// Pick mode ends with Esc, and when its toolpath is no longer the
    /// selection.
    fn keep_pick(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.ui.pick else {
            return;
        };
        let esc = !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let elsewhere = match &p.setup {
            Some((setup, _)) => self.ui.selection != Selection::Setup(setup.clone()),
            None => self.ui.selection != Selection::Toolpath(p.toolpath.clone()),
        };
        let done = p.done;
        let esc = esc && !self.ui.pick.as_mut().is_some_and(PickMode::up);
        if esc || done || elsewhere {
            self.ui.pick = None;
        }
    }

    /// Whether nothing else waits for Esc: a text field, a list, a help
    /// text, a tool on the model or a window that asks something.
    fn esc_is_free(&self, ctx: &egui::Context) -> bool {
        let display = &self.ui.display;
        !(ctx.egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ctx)
            || help::open(ctx).is_some()
            || self.modal_open()
            || self.ui.palette.is_some()
            || self.ui.renaming.is_some()
            || self.ui.pick.is_some()
            || display.height.is_some()
            || display.measure.is_some()
            || display.section.as_ref().is_some_and(|s| s.picking))
    }

    /// Esc goes one level up from selected artwork: from its curves to all of
    /// it, and from there to the Sheet (D19 §5.1). `free` is
    /// [`FluutApp::esc_is_free`] of the start of the frame, and this runs at
    /// its end: a window that closes with Esc has taken the key by then.
    fn leave_artwork(&mut self, ctx: &egui::Context, free: bool) {
        if let Selection::Artwork(a) = &self.ui.selection
            && free
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.ui.selection = a.up();
        }
    }

    /// One tool on the model at a time: a field's pick ends Measure and a
    /// section's face pick. Esc ends a section's face pick, else Measure.
    fn keep_display(&mut self, ctx: &egui::Context) {
        // A height that is shown goes with its toolpath.
        let shown = self.ui.display.height.as_ref().map(|(t, _)| t.clone());
        if shown.is_some_and(|t| self.ui.selection != Selection::Toolpath(t)) {
            self.ui.display.height = None;
        }
        let d = &mut self.ui.display;
        if self.ui.pick.is_some() {
            d.measure = None;
            if let Some(s) = &mut d.section {
                s.picking = false;
            }
            return;
        }
        let picking = d.section.as_ref().is_some_and(|s| s.picking);
        let nothing = !picking && d.measure.is_none() && d.height.is_none();
        if nothing || ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            match d.section.as_mut().filter(|s| s.picking) {
                Some(s) => {
                    s.picking = false;
                    s.refused = None;
                }
                None if d.measure.is_some() => d.measure = None,
                None => d.height = None,
            }
        }
    }

    /// Moves the playhead while playing, and asks the worker for the stock
    /// at the playhead when it has none waiting (D11 §4).
    fn playback(&mut self, ctx: &egui::Context) {
        let Some(s) = self.jobs.snapshot.clone() else {
            return;
        };
        let Some(setup) = viewport::shown_setup(&s, &self.ui.selection) else {
            return;
        };
        let Some(v) = s.sims.get(&setup) else {
            return;
        };
        let pb = &mut self.ui.playback;
        // Off the Simulate stage nothing shows it: a playback waits where
        // it was left (#214).
        pb.playing &= self.ui.stage == Stage::Simulate;
        if pb.setup.as_deref() != Some(&setup) || pb.duration != v.duration {
            pb.reset(&setup, v.duration);
            self.ui.focus = None;
            // Going over to a Setup simulated before: the stock held is the
            // other one's. A new simulation sends its own.
            let shown = self.jobs.frame.as_ref().map(|f| &f.setup);
            if shown != Some(&setup) && !self.jobs.is_busy() {
                pb.sent = None;
            }
        }
        if pb.tick(f64::from(ctx.input(|i| i.stable_dt)), v.duration) || pb.playing {
            ctx.request_repaint();
        }
        if let Some(t) = pb.wanted(self.jobs.scrubbing > 0) {
            pb.sent = Some(t);
            self.jobs.scrub(&setup, t);
        }
    }

    fn title_bar(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(14.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(r.center(), 6.0, c(brand::CUTTER_ORANGE));
            ui.label(egui::RichText::new(tr("app-title")).strong());
            let name = self.jobs.snapshot.as_ref().map_or_else(
                || tr("app-untitled"),
                |s| {
                    let mut name = s.file_name();
                    if s.read_only {
                        name = tr_args("title-read-only", &[("name", &name)]);
                    }
                    if self.jobs.unsaved() {
                        name.push_str(" *");
                    }
                    name
                },
            );
            ui.label(egui::RichText::new(name).color(c(p.weak_text)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("title-about")).clicked() {
                    self.ui.show_about = true;
                }
                if ui.button(tr("title-settings")).clicked() {
                    self.ui.show_settings = true;
                }
                let commands = ui
                    .button(tr("title-commands"))
                    .on_hover_text(palette::tooltip());
                if commands.clicked() {
                    let modal = self.modal_open();
                    palette::toggle(ui.ctx(), &mut self.ui, modal);
                }
                if ui.button(tr("title-guide")).clicked() {
                    // What the user did last is what the next start shows.
                    self.ui.guide.open = !self.ui.guide.open;
                    self.updates.set_guide_dismissed(!self.ui.guide.open);
                }
                let theme = if self.ui.dark {
                    "title-theme-light"
                } else {
                    "title-theme-dark"
                };
                if ui.button(tr(theme)).clicked() {
                    self.ui.dark = !self.ui.dark;
                    brand::apply_theme(ui.ctx(), self.ui.dark);
                }
                if let Some(units) = self.jobs.snapshot.as_ref().map(|s| s.project.units) {
                    let clicked = ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(units.as_str())
                                    .strong()
                                    .color(c(brand::INK)),
                            )
                            .fill(c(brand::STOCK_GREY)),
                        )
                        .on_hover_text(tr("title-units"))
                        .clicked();
                    if clicked {
                        let other = match units {
                            DisplayUnit::Mm => DisplayUnit::Inch,
                            DisplayUnit::Inch => DisplayUnit::Mm,
                        };
                        self.jobs
                            .edit(Edit::Model(fluut_model::edit::Edit::SetUnits(
                                other.as_str().to_owned(),
                            )));
                    }
                }
                // The project's machine, beside its unit (#95).
                if let Some(s) = self.jobs.snapshot.clone()
                    && let Some(m) = project::machine_choice(ui, &s.project.machine, &s.machines)
                {
                    self.jobs
                        .edit(Edit::Model(fluut_model::edit::Edit::SetMachine(m)));
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let vm = StatusVm::new(&self.jobs);
        ui.horizontal(|ui| {
            let colour = if vm.failed { c(brand::RED) } else { c(p.text) };
            if let Some(f) = vm.progress {
                ui.add(
                    egui::ProgressBar::new(f)
                        .desired_width(160.0)
                        .show_percentage(),
                );
            }
            let text = egui::RichText::new(&vm.text).color(colour);
            if vm.errors {
                // Failed with errors the window lists (#117).
                let hint = tr("job-failed-hint");
                let label = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                if label.on_hover_text(hint).clicked() {
                    self.ui.post_warnings.show_errors(&self.jobs);
                }
            } else {
                ui.label(text);
            }
            if updates::notice(ui, &self.updates) {
                self.ui.show_settings = true;
            }
            linked::notice(ui, &mut self.jobs, &mut self.ui);
            if vm.cancellable && ui.button(tr("ribbon-cancel")).clicked() {
                self.jobs.cancel();
            }
        });
    }
}

impl eframe::App for FluutApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.bench.cpu_usage(frame.info().cpu_usage);
        self.frame(ui);
    }
}

struct Tabs<'a> {
    jobs: &'a mut Jobs,
    ui: &'a mut UiState,
    dialogs: &'a mut Dialogs,
    view: &'a mut ViewportState,
    render: Option<&'a egui_wgpu::RenderState>,
}

impl TabViewer for Tabs<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::new(*tab)
    }

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        tr(match tab {
            Tab::Browser => "tab-browser",
            Tab::Viewport => "tab-viewport",
            Tab::Inspector => "tab-inspector",
            Tab::Messages => "tab-messages",
            Tab::Simulation => "tab-simulation",
        })
        .into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        match tab {
            Tab::Browser => browser::show(ui, self.jobs, self.ui, self.dialogs),
            Tab::Viewport => {
                viewport::show(ui, self.jobs, self.ui, self.dialogs, self.view, self.render);
            }
            Tab::Inspector => inspector::show(ui, self.jobs, self.ui, self.dialogs),
            Tab::Messages => messages(ui, self.jobs, self.ui),
            Tab::Simulation => simulation::show(ui, self.jobs, self.ui, self.view),
        }
    }
}

/// Load warnings and the diagnostics of every toolpath.
fn messages(ui: &mut egui::Ui, jobs: &Jobs, state: &mut UiState) {
    let Some(s) = &jobs.snapshot else {
        ui.label(tr("messages-empty"));
        return;
    };
    let mut rows: Vec<(&str, String, &fluut_model::Diagnostic)> = (s.warnings.iter())
        .map(|d| ("", String::new(), d))
        .collect();
    for st in &s.project.setups {
        let of_inlays = s.runs(&st.id).iter().filter(|t| half_of(&t.id).is_some());
        for t in st.toolpaths.iter().chain(of_inlays) {
            // A message on one tool of several has the name of that part.
            let of =
                |d: &fluut_model::Diagnostic| d.toolpath.as_deref().and_then(|id| s.toolpath(id));
            let name = |d| data(&of(d).unwrap_or(t).name);
            rows.extend((s.diagnostics(&t.id).iter()).map(|d| (&*t.id, name(d), d)));
        }
    }
    if rows.is_empty() {
        ui.label(tr("messages-empty"));
        return;
    }
    let p = Palette::get(state.dark);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (id, who, d) in rows {
            ui.horizontal_wrapped(|ui| {
                let (sev, col) = if d.is_error() {
                    ("severity-error", brand::RED)
                } else {
                    ("severity-warning", brand::AMBER)
                };
                ui.label(egui::RichText::new(tr(sev)).color(c(col)).strong());
                if !who.is_empty() {
                    ui.label(egui::RichText::new(who).color(c(p.weak_text)));
                }
                let r = if d.marks.places.is_empty() {
                    ui.label(diagnostic(d))
                } else {
                    places::link(ui, state, id, diagnostic(d).into(), &d.marks.places)
                };
                r.on_hover_text(&d.code);
                if let Some(f) = changed_file_of(s, d)
                    && ui.small_button(tr("built-in-differences")).clicked()
                {
                    state.built_in_ui.differences = Some(f.id.clone());
                }
            });
        }
    });
}

/// The changed shipped definition that a message about one names.
fn changed_file_of<'a>(
    s: &'a crate::session::Snapshot,
    d: &fluut_model::Diagnostic,
) -> Option<&'a fluut_core::builtins::BuiltinFile> {
    if !d.code.starts_with("def.builtin.") {
        return None;
    }
    let mut changed = s.built_in_files.iter().filter(|f| f.state.is_changed());
    changed.find(|f| d.message.contains(&f.path.display().to_string()))
}

/// A small rounded frame for ribbon groups.
fn group_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(c(p.panel))
        .stroke(Stroke::new(1.0, c(p.line)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(6.0)
}

/// Colour of a status or severity.
fn status_colour(rgb: brand::Rgb) -> Color32 {
    c(rgb)
}

#[cfg(test)]
pub(crate) mod tests;
