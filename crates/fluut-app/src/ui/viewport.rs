// SPDX-License-Identifier: MIT OR Apache-2.0

//! The viewport widget: the renderer's texture as an image, camera input,
//! picking on click, and the work-zero triad drawn by `egui` on top
//! (D13 §6: overlays drawn by `egui`).
//!
//! It shows the Setup of the selection (or the first Setup) in its work
//! frame, with that Setup's toolpaths.

use super::UiState;
use super::arrange::{self, Arrange, Shown};
use super::flat::Flat;
use super::triad::{MODEL_FRAME, Triad, arm_length};
use crate::brand::{self, Palette, c};
use crate::dialogs::Dialogs;
use crate::gpu::GpuErrors;
use crate::jobs::Jobs;
use crate::plane::Map2;
use crate::scene::{PathFrame, SetupScene};
use crate::session::{Frame as SimFrame, Snapshot};
use crate::text::{data, field_label, tr, tr_args};
use crate::viewport::{Camera, FrameState, Pick, PickMask, Renderer, Tints};
use crate::vm::artwork::drag::Grip;
use crate::vm::artwork::draw::Tool;
use crate::vm::artwork::select::{Click, clicked, menu_on, plug_of};
use crate::vm::artwork::{name_of, selected_text};
use crate::vm::height_pick::{self, HeightHit};
use crate::vm::measure::{MeasurePick, MeasureState, MeasureVm, nearest_point};
use crate::vm::pick::{PickMode, SetupPick, edge_sel, highlight, light};
use crate::vm::playback::StockColour;
use crate::vm::ribbon::{RibbonCx, RibbonVm, Stage, Target};
use crate::vm::setup::sheet;
use crate::vm::tree::half_name;
use crate::vm::{Display, Selection, bodies, section};
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, Vec2};
use eframe::egui_wgpu;
use fluut_core::artwork::split;
use fluut_core::fluut_sim::StockMesh;
use fluut_model::project::{SetupKind, plan_id};
use fluut_model::{Params, Sel};
use std::sync::Arc;

/// What has been uploaded: the Setup, its scene and its toolpath lines (by
/// pointer, since snapshots share them through `Arc`s). The renderer keeps
/// the stock blocks it shows itself.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Uploaded {
    setup: String,
    scene: usize,
    /// With whether each is out of date: the same lines are then dimmed.
    /// A hidden one is as one with no lines.
    paths: Vec<(usize, bool)>,
    frame: PathFrame,
}

pub struct ViewportState {
    pub camera: Camera,
    renderer: Option<Renderer>,
    texture: Option<egui::TextureId>,
    uploaded: Option<Uploaded>,
    /// Toolpath ids in pick order.
    toolpaths: Vec<String>,
    /// Those of them that the last frame drew: the calculated ones that are
    /// not hidden (#247).
    pub(crate) paths: Vec<String>,
    /// What the camera was last fitted to.
    fitted: Option<String>,
    drawn: Option<FrameState>,
    /// What the tints were last worked out for.
    tinted: Option<TintKey>,
    /// Where the pointer was for the last hover pick.
    hover_at: Option<Pos2>,
    /// The line at a height that is picked or shown, and what it was made
    /// from: the scene, the height and the hidden faces.
    height_line: Option<HeightLine>,
    /// The handle being dragged.
    pub(super) handle_drag: Option<super::handles::HandleDrag>,
    /// Where each handle was drawn last frame, in screen points.
    pub(crate) handle_marks: Vec<(crate::vm::handles::HandleKind, Pos2)>,
    /// What the left button does to artwork in the 2D view.
    pub(super) arrange: Arrange,
    /// The axis triad as last drawn.
    pub(crate) triad: Triad,
    /// The view cube in the corner.
    pub(super) cube: super::view_cube::CubeState,
    /// What the section outline was last made for: the scene, the clip
    /// and the hidden faces.
    outlined: Option<(usize, [u32; 4], Vec<bool>)>,
    /// What of the simulation the last frame showed.
    pub(crate) sim: SimShown,
    /// Where the last frame marked the places of the messages of the selected
    /// toolpath, and whether each is the one looked at.
    pub(crate) place_marks: Vec<(Pos2, bool)>,
}

/// What of the simulation the viewport shows (#214).
#[derive(Copy, Clone, Default, PartialEq, Debug)]
pub(crate) struct SimShown {
    /// The simulated stock, in place of the model's faces.
    pub stock: bool,
    /// The tool marker at the playhead.
    pub tool: Option<[f32; 3]>,
    /// The ring round the finding looked at.
    pub finding: Option<[f32; 3]>,
}

/// The highlight changes only with the document or these.
type TintKey = (
    u64,
    String,
    Selection,
    Option<PickMode>,
    Option<MeasureState>,
    Option<u32>,
    Option<(String, height_pick::HeightRow)>,
);

impl std::fmt::Debug for ViewportState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewportState")
            .field("camera", &self.camera)
            .field("uploaded", &self.uploaded)
            .finish_non_exhaustive()
    }
}

impl ViewportState {
    /// Where the handle `g` of the selected artwork is on the screen, in the
    /// 2D view.
    pub fn artwork_handle(&self, g: Grip) -> Option<Pos2> {
        let marks = &self.arrange.marks;
        marks.iter().find(|m| m.0 == g).map(|m| m.1)
    }

    pub fn new(render: Option<&egui_wgpu::RenderState>) -> ViewportState {
        ViewportState {
            camera: Camera::fit(None),
            renderer: render.map(|rs| Renderer::new(&rs.device)),
            texture: None,
            uploaded: None,
            toolpaths: Vec::new(),
            paths: Vec::new(),
            fitted: None,
            drawn: None,
            tinted: None,
            hover_at: None,
            height_line: None,
            place_marks: Vec::new(),
            handle_drag: None,
            handle_marks: Vec::new(),
            arrange: Arrange::default(),
            triad: Default::default(),
            cube: Default::default(),
            outlined: None,
            sim: SimShown::default(),
        }
    }
}

type HeightLine = ((usize, u64, Vec<bool>), Vec<[f32; 3]>);

impl ViewportState {
    /// The line at a height that is drawn now, pairs of points, for tests.
    pub fn height_points(&self) -> &[[f32; 3]] {
        self.height_line.as_ref().map_or(&[], |l| &l.1)
    }
}

/// What a height pick finds at `pos`: a corner that is near, else the face or
/// edge under the pointer. It need not have a height.
#[expect(clippy::too_many_arguments)]
fn height_under(
    r: &mut Renderer,
    rs: &egui_wgpu::RenderState,
    frame: &FrameState,
    (snap, scene): (&Snapshot, Option<&SetupScene>),
    mode: &PickMode,
    hidden: &std::collections::BTreeSet<String>,
    rect: Rect,
    (pos, ppp): (Pos2, f32),
) -> Option<Sel> {
    let size = glam::Vec2::new(rect.width(), rect.height());
    let local = pos - rect.min;
    let at = glam::Vec2::new(local.x, local.y);
    let corner = mode.source(snap).zip(scene).and_then(|(m, sc)| {
        height_pick::corner_at(m, sc, hidden, frame.section, &frame.camera, size, at)
    });
    if let Some(c) = corner {
        return Some(Sel::Vertex(c.id.clone()));
    }
    let px = local * ppp;
    let (x, y) = (px.x as u32, px.y as u32);
    entity(
        scene,
        r.pick_masked(&rs.device, &rs.queue, frame, x, y, pick_mask(mode)),
    )
}

/// What a pick means in a pick mode.
fn pick_mask(mode: &PickMode) -> PickMask {
    PickMask {
        faces: true,
        edges: mode.filter.wants_edges(),
        toolpaths: false,
    }
}

/// The entity a pick hit, by its persistent id. The outline of a plug is none:
/// no toolpath can pick it.
fn entity(scene: Option<&SetupScene>, p: Pick) -> Option<Sel> {
    let s = scene?;
    match p {
        Pick::Face(i) => s.faces.get(i as usize).cloned().map(Sel::Face),
        Pick::Edge(i) => (s.edge_ids.get(i as usize))
            .map(|e| edge_sel(e))
            .filter(|x| x.in_artwork().is_none_or(|(a, _)| plug_of(a).is_none())),
        Pick::Toolpath(_) | Pick::None => None,
    }
}

/// How near the pointer must be to a point for Measure to snap to it,
/// points.
const POINT_SNAP: f32 = 8.0;

/// A click or hover on the model for Measure: a point within
/// [`POINT_SNAP`] of the pointer, else the edge or face under it.
fn measure_hit(
    r: &mut Renderer,
    rs: &egui_wgpu::RenderState,
    frame: &FrameState,
    scene: &SetupScene,
    hidden_bodies: &[bool],
    (rect, pos, ppp): (Rect, Pos2, f32),
) -> Option<MeasurePick> {
    let size = glam::Vec2::new(rect.width(), rect.height());
    let screen = |p: [f64; 3]| {
        let v = glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
        frame.camera.project(v, size).map(|q| [q.x, q.y])
    };
    let local = pos - rect.min;
    let at = [local.x, local.y];
    if let Some(p) = nearest_point(scene, hidden_bodies, frame.section, screen, at, POINT_SNAP) {
        return Some(MeasurePick::Point(p));
    }
    let px = local * ppp;
    let mask = PickMask {
        faces: true,
        edges: true,
        toolpaths: false,
    };
    match r.pick_masked(&rs.device, &rs.queue, frame, px.x as u32, px.y as u32, mask) {
        Pick::Face(i) => Some(MeasurePick::Face(i)),
        Pick::Edge(i) => Some(MeasurePick::Edge(i)),
        Pick::Toolpath(_) | Pick::None => None,
    }
}

/// A face under the pointer, for a section's face pick.
fn face_hit(
    r: &mut Renderer,
    rs: &egui_wgpu::RenderState,
    frame: &FrameState,
    local: Vec2,
) -> Option<u32> {
    let mask = PickMask {
        faces: true,
        edges: false,
        toolpaths: false,
    };
    match r.pick_masked(
        &rs.device,
        &rs.queue,
        frame,
        local.x as u32,
        local.y as u32,
        mask,
    ) {
        Pick::Face(i) => Some(i),
        _ => None,
    }
}

/// Which bodies of `scene` are hidden, by its body index.
fn hidden_bodies(scene: &SetupScene, state: &UiState) -> Vec<bool> {
    scene
        .body_ids
        .iter()
        .map(|b| state.display.hidden.contains(b))
        .collect()
}

/// A banner at the top of the viewport, with the reason the last click
/// was refused under it.
fn banner(painter: &egui::Painter, rect: Rect, text: String, refused: Option<&str>) {
    // It wraps clear of the view cube in the top-right corner.
    let wrap = (rect.width() - 2.0 * (super::view_cube::SIDE + 50.0)).max(120.0);
    let galley = painter.layout(
        text,
        egui::FontId::proportional(14.0),
        c(brand::CUTTER_ORANGE),
        wrap,
    );
    let at = rect.center_top() + Vec2::new(-galley.size().x / 2.0, 10.0);
    let below = at.y + galley.size().y + 4.0;
    painter.galley(at, galley, c(brand::CUTTER_ORANGE));
    if let Some(why) = refused {
        let galley = painter.layout(
            why.to_owned(),
            egui::FontId::proportional(13.0),
            c(brand::RED),
            wrap,
        );
        let at = egui::pos2(rect.center().x - galley.size().x / 2.0, below);
        painter.galley(at, galley, c(brand::RED));
    }
}

/// The scene shown under `id`: a Setup's, or the whole model's.
fn scene_of<'a>(s: &'a Snapshot, id: &str) -> Option<&'a Arc<SetupScene>> {
    s.scenes.get(id).or_else(|| {
        s.all_bodies
            .as_ref()
            .filter(|_| id == crate::session::MODEL_SCENE)
    })
}

/// The axis triad: W's axes, or while a direction is picked the model's,
/// with the one under `pointer` (#18, #19).
fn triad(
    camera: &Camera,
    rect: Rect,
    scene: Option<&SetupScene>,
    pick: Option<&PickMode>,
    pointer: Option<Pos2>,
) -> Triad {
    let model = pick
        .filter(|m| m.picks_direction())
        .map(|_| scene.and_then(|s| s.model_axes).unwrap_or(MODEL_FRAME));
    let mut t = Triad::new(camera, rect, arm_length(scene), model);
    t.hover = pointer.and_then(|q| t.hit(q));
    t
}

/// The Setup the viewport shows for a selection.
pub fn shown_setup(s: &Snapshot, sel: &Selection) -> Option<String> {
    crate::vm::ribbon::current_setup(s, sel)
}

/// The scene the viewport shows for a selection: its Setup's, or with no
/// Setup the model's.
pub(super) fn shown_scene(s: &Snapshot, sel: &Selection) -> Option<Arc<SetupScene>> {
    let id = shown_setup(s, sel).unwrap_or_else(|| crate::session::MODEL_SCENE.to_owned());
    scene_of(s, &id).cloned()
}

/// The toolpaths of `setup` that are drawn: calculated and not hidden.
fn drawn_paths(s: &Snapshot, setup: &str, display: &Display) -> Vec<String> {
    let runs = s.runs(setup).iter().map(|t| &t.id);
    runs.filter(|id| s.drawn(id).is_some() && display.draws(id))
        .cloned()
        .collect()
}

/// Uploads what the viewport shows of `setup`: its scene, the `shown` ones of
/// its toolpaths in
/// `frame` (only rotary toolpaths differ, #44) and the simulated `stock`.
/// Picking and the highlight of the selected toolpath use these same lines.
fn upload(
    vs: &mut ViewportState,
    rs: &egui_wgpu::RenderState,
    (s, errors): (&Snapshot, &GpuErrors),
    (setup, frame, shown): (&str, PathFrame, &[String]),
    stock: Option<&[Arc<StockMesh>]>,
) {
    let Some(scene) = scene_of(s, setup) else {
        return;
    };
    let ids: Vec<String> = s.runs(setup).iter().map(|t| t.id.clone()).collect();
    // A hidden one keeps its index and has no lines, so it is neither drawn
    // nor picked.
    let drawn = |id: &str| s.drawn(id).filter(|_| shown.iter().any(|x| x == id));
    let key = Uploaded {
        setup: setup.to_owned(),
        scene: Arc::as_ptr(scene) as usize,
        paths: ids
            .iter()
            .map(|id| drawn(id).map_or((0, false), |(p, old)| (Arc::as_ptr(p) as usize, old)))
            .collect(),
        frame,
    };
    let Some(r) = vs.renderer.as_mut() else {
        return;
    };
    // The stock blocks: only the changed ones are uploaded (D11 §4).
    if r.set_stock(&rs.device, stock) > 0 {
        vs.drawn = None;
    }
    if vs.uploaded.as_ref() == Some(&key) {
        return;
    }
    let same_scene = vs
        .uploaded
        .as_ref()
        .is_some_and(|u| u.setup == key.setup && u.scene == key.scene);
    if !same_scene {
        // What could not be drawn of the scene before is gone with it.
        errors.clear();
        r.set_scene(&rs.device, &scene.mesh, &scene.edges, scene.stock.as_ref());
    }
    let lines: Vec<Option<&crate::scene::Lines>> = ids
        .iter()
        .map(|id| drawn(id).map(|(p, _)| p.get(frame)))
        .collect();
    r.set_toolpaths(&rs.device, &lines);
    r.set_stale(
        ids.iter()
            .map(|id| s.stale_paths.contains_key(id))
            .collect(),
    );
    vs.toolpaths = ids;
    vs.uploaded = Some(key);
    vs.drawn = None;
}

/// Which of the toolpaths drawn, `ids`, are the selected one: the tool chosen
/// of one with several, or all of its tools. From the first to after the last.
fn lit(ids: &[String], state: &UiState) -> Option<(u32, u32)> {
    // A hidden selection dims none of the others.
    let row = state.selection.row_id()?;
    if !state.display.draws_row(&row) {
        return None;
    }
    let on = |id: &String| match state.part() {
        Some(part) => id == part,
        None => Selection::of_toolpath(id) == state.selection,
    };
    let (a, b) = (ids.iter().position(on)?, ids.iter().rposition(on)?);
    Some((a as u32, b as u32 + 1))
}

/// The tool of a toolpath with several that a click took.
fn picked_part(ids: &[String], picked: Pick) -> Option<String> {
    let Pick::Toolpath(i) = picked else {
        return None;
    };
    ids.get(i as usize).filter(|t| plan_id(t) != *t).cloned()
}

/// The view that shows everything of `scene`: in the 2D view the whole sheet
/// from above.
fn home(scene: Option<&SetupScene>, flat: bool, size: Vec2) -> Camera {
    let bounds = scene.and_then(|s| s.bounds.as_ref());
    if flat {
        Camera::fit_flat(bounds, v2(size), super::flat::ROOM)
    } else {
        Camera::fit(bounds)
    }
}

fn v2(v: Vec2) -> glam::Vec2 {
    glam::Vec2::new(v.x, v.y)
}

/// Shows `setup` flat or in 3D, as the user chose (D19 §5.1), and all of it
/// when another Setup was shown before. Returns whether it is a Sheet.
fn keep_view(
    vs: &mut ViewportState,
    state: &mut UiState,
    s: &Snapshot,
    setup: &str,
    size: Vec2,
) -> bool {
    let kind = fluut_model::setup::resolve_setup(&s.project, setup).map(|r| r.kind);
    let on_sheet = kind == Ok(SetupKind::Sheet);
    let flat = state.view2d.shows(on_sheet);
    vs.camera.flat = flat;
    if !flat {
        state.view2d.draw = None;
    }
    if let Some(scene) = scene_of(s, setup) {
        // A Sheet is shown again when it gets its size, and in another project.
        let shown = if on_sheet {
            let sized = scene.plane.sheet.is_some();
            format!("{}: {setup}, {sized}", s.path.display())
        } else {
            setup.to_owned()
        };
        if vs.fitted.as_ref() != Some(&shown) {
            vs.camera = home(Some(scene), flat, size);
            vs.fitted = Some(shown);
        }
    }
    on_sheet
}

/// The pointer on the camera. A turn leaves the 2D view.
fn move_camera(
    ui: &egui::Ui,
    resp: &egui::Response,
    vs: &mut ViewportState,
    state: &mut UiState,
    on_sheet: bool,
) {
    use egui::PointerButton as B;
    let size = resp.rect.size();
    let d = resp.drag_delta();
    // The left button is for the artwork in the 2D view, so a Sheet turns
    // with Shift and the middle button too.
    let shift = ui.input(|i| i.modifiers.shift);
    let turns = on_sheet && shift && resp.dragged_by(B::Middle);
    if turns || (!vs.camera.flat && resp.dragged_by(B::Primary)) {
        if vs.camera.flat {
            vs.camera = vs.camera.from_above();
            state.view2d.choose(false);
        }
        vs.camera.orbit(d.x, d.y);
    } else if resp.dragged_by(B::Middle) || resp.dragged_by(B::Secondary) {
        vs.camera.pan(d.x, d.y, size.y);
    }
    if let Some(at) = resp.hover_pos() {
        let steps = ui.input(|i| i.smooth_scroll_delta.y) / 50.0;
        if steps != 0.0 && vs.camera.flat {
            let at = v2(at - resp.rect.min);
            vs.camera.zoom_at(steps, at, v2(size));
        } else if steps != 0.0 {
            vs.camera.zoom(steps);
        }
    }
}

/// The left button in the 2D view of a Sheet, where it is for the artwork,
/// unless a tool waits for a click. Gives also where each artwork of the scene
/// is now: a drag moves it before the project does.
fn arrange_artwork<'a>(
    ui: &egui::Ui,
    resp: &egui::Response,
    (jobs, state): (&mut Jobs, &mut UiState),
    vs: &mut ViewportState,
    (snap, scene, setup): (&'a Snapshot, Option<&'a Arc<SetupScene>>, &'a str),
    flat: Option<&'a Flat>,
) -> (Option<Shown<'a>>, Vec<Map2>) {
    let Some(scene) = scene else {
        vs.arrange.give_up();
        return (None, Vec::new());
    };
    let picking = state.display.section.as_ref().is_some_and(|s| s.picking);
    let waits = state.pick.is_some() || state.display.measure.is_some() || picking;
    // A tool that draws has the left button; a pick and Measure end it.
    if waits {
        state.view2d.draw = None;
    }
    if let Some(flat) = flat
        && state.view2d.draw.is_some()
    {
        vs.arrange.give_up();
        let maps = vs.arrange.maps(snap, setup, scene);
        super::draw::run(ui, resp, (jobs, state), (flat, scene, setup, &maps));
        return (None, maps);
    }
    let shown = flat.filter(|_| !waits).map(|flat| Shown {
        flat,
        scene,
        setup,
        snap,
    });
    match &shown {
        Some(on) => {
            let maps = vs.arrange.maps(snap, setup, scene);
            arrange::run(ui, resp, (jobs, state), &mut vs.arrange, on, &maps);
        }
        None => vs.arrange.give_up(),
    }
    (shown, vs.arrange.maps(snap, setup, scene))
}

/// What a click on a Sheet hits. In the 2D view the curves are found without
/// the graphics card, unless toolpaths count too.
fn sheet_hit(
    (r, rs, frame): (&mut Renderer, &egui_wgpu::RenderState, &FrameState),
    on: Option<&Shown<'_>>,
    maps: &[Map2],
    (rect, pos, ppp): (Rect, Pos2, f32),
    mask: PickMask,
) -> Pick {
    if let Some(on) = on.filter(|_| !mask.toolpaths) {
        let reach = arrange::LINE_REACH * on.flat.mm_per_pt();
        let hit = crate::plane::hit(on.scene, maps, on.flat.mm(pos), reach);
        return hit.map_or(Pick::None, Pick::Edge);
    }
    let local = (pos - rect.min) * ppp;
    let (x, y) = (local.x as u32, local.y as u32);
    r.pick_masked(&rs.device, &rs.queue, frame, x, y, mask)
}

/// What a right click on edge `i` of the scene selects (#72).
fn edge_selection(s: &SetupScene, now: &Selection, setup: &str, i: u32) -> Option<Selection> {
    s.edge_ids.get(i as usize).map(|e| match split(e) {
        Some(_) => menu_on(now, setup, e),
        None => Selection::Edge {
            setup: setup.to_owned(),
            edge: e.clone(),
        },
    })
}

/// The view cube, after the roll commands' request goes to it. The roll
/// glyphs below it run the shared view command (#27, #30).
fn show_cube(
    ui: &mut egui::Ui,
    jobs: &Jobs,
    state: &mut UiState,
    vs: &mut ViewportState,
    rect: Rect,
    home: Camera,
) {
    vs.cube.roll_by(std::mem::take(&mut state.view_roll));
    let flat = vs.camera.flat;
    let asked = super::view_cube::show(ui, &mut vs.camera, &mut vs.cube, rect, state.dark, home);
    // The cube turned the view out of 2D.
    if flat && !vs.camera.flat {
        state.view2d.choose(false);
    }
    if let Some(c) = asked {
        let vm = RibbonVm::new(
            jobs,
            RibbonCx {
                stage: state.stage,
                selection: &state.selection,
                playback: &state.playback,
                path_frame: state.path_frame,
                view2d: state.view2d,
                display: &state.display,
                strip: state.timeline.strip,
                show_stock: state.show_stock,
                keys: &state.keys,
            },
        );
        super::ribbon::run_view(c, &vm, state);
    }
}

/// The context menu of the viewport (#27): the commands of what the right
/// click hit (a face or a toolpath), or of the background, and the view
/// commands. They are the ribbon's own: the same label, keys and enabled
/// state, run by the same code.
fn menu(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, dialogs: &mut Dialogs) {
    let selection = state.selection.clone();
    let target = state
        .viewport_menu
        .unwrap_or_else(|| Target::of(&selection));
    let vm = RibbonVm::new(
        jobs,
        RibbonCx {
            stage: state.stage,
            selection: &selection,
            playback: &state.playback,
            path_frame: state.path_frame,
            view2d: state.view2d,
            display: &state.display,
            strip: state.timeline.strip,
            show_stock: state.show_stock,
            keys: &state.keys,
        },
    );
    let run_with = (jobs, state, dialogs);
    super::ribbon::context_menu(ui, &vm, target, true, &mut false, run_with);
}

/// The Setup the viewport shows.
fn viewed_setup(snap: &Snapshot, state: &UiState) -> Option<String> {
    // With no Setup yet, the model alone is shown.
    let setup = shown_setup(snap, &state.selection).or_else(|| {
        snap.scenes
            .contains_key(crate::session::MODEL_SCENE)
            .then(|| crate::session::MODEL_SCENE.to_owned())
    })?;
    // Picking whole bodies shows every body of the model.
    let bodies =
        state.pick.as_ref().is_some_and(PickMode::picks_bodies) && snap.all_bodies.is_some();
    Some(if bodies {
        crate::session::MODEL_SCENE.to_owned()
    } else {
        setup
    })
}

/// The simulated stock of `setup`, while the simulation is current.
fn sim_frame(jobs: &Jobs, snap: &Snapshot, setup: &str) -> Option<Arc<SimFrame>> {
    jobs.frame
        .clone()
        .filter(|f| f.setup == setup && snap.sims.contains_key(setup))
}

/// The stock drawn in place of the model's faces.
fn shown_stock<'a>(frame: Option<&'a SimFrame>, state: &UiState) -> Option<&'a [Arc<StockMesh>]> {
    frame
        .and_then(|f| f.blocks.as_deref())
        .filter(|_| state.stage == Stage::Simulate && state.show_stock && state.pick.is_none())
}

/// What the viewport shows of the simulation: something on the Simulate
/// stage only (#214), every other stage shows the model and the toolpaths.
fn sim_shown(jobs: &Jobs, state: &UiState, snap: &Snapshot) -> SimShown {
    if state.stage != Stage::Simulate {
        return SimShown::default();
    }
    let frame = viewed_setup(snap, state).and_then(|id| sim_frame(jobs, snap, &id));
    let stock = shown_stock(frame.as_deref(), state).is_some();
    // The tool at the playhead, on the toolpaths as drawn (#45), and the
    // finding looked at.
    let tool = frame
        .filter(|_| stock)
        .and_then(|f| match state.path_frame {
            PathFrame::Part => f.tool,
            PathFrame::Machine => f.tool_machine,
        });
    SimShown {
        stock,
        tool,
        finding: state.focus,
    }
}

pub fn show(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    vs: &mut ViewportState,
    render: Option<&egui_wgpu::RenderState>,
) {
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let label = tr("viewport-label");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, &label));
    resp.context_menu(|ui| menu(ui, jobs, state, dialogs));
    vs.sim = jobs
        .snapshot
        .as_ref()
        .map_or_else(SimShown::default, |snap| sim_shown(jobs, state, snap));
    vs.paths = jobs.snapshot.as_ref().map_or_else(Vec::new, |snap| {
        let setup = viewed_setup(snap, state).unwrap_or_default();
        drawn_paths(snap, &setup, &state.display)
    });
    let p = Palette::get(state.dark);
    let painter = ui.painter_at(rect);
    let (Some(rs), Some(snap)) = (render, jobs.snapshot.clone()) else {
        painter.rect_filled(rect, 0.0, c(p.base));
        if render.is_none() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tr("viewport-no-gpu"),
                egui::FontId::proportional(13.0),
                c(p.weak_text),
            );
        }
        if let Some(snap) = jobs.snapshot.clone() {
            let setup = viewed_setup(&snap, state).unwrap_or_default();
            let on_sheet = keep_view(vs, state, &snap, &setup, rect.size());
            super::places::go(vs, state);
            move_camera(ui, &resp, vs, state, on_sheet);
            let scene = scene_of(&snap, &setup);
            let flat = vs.camera.flat.then_some(Flat {
                camera: vs.camera,
                rect,
            });
            let (on, _) = arrange_artwork(
                ui,
                &resp,
                (jobs, state),
                vs,
                (&snap, scene, &setup),
                flat.as_ref(),
            );
            super::places::draw(&painter, vs, state, &snap, rect);
            if let Some(on) = &on {
                arrange::draw(ui, state.dark, &mut vs.arrange, on, &state.selection);
            }
            if let (Some(f), Some(sc)) = (&flat, scene) {
                super::draw::draw(ui, (jobs, state), (f, sc));
            }
            let home = home(scene.map(|s| &**s), vs.camera.flat, rect.size());
            show_cube(ui, jobs, state, vs, rect, home);
            if on_sheet {
                super::flat::switch(ui, jobs, state, rect);
            }
            super::height_pick::banner(ui, jobs, state, rect);
            super::model_tools::panels(ui, jobs, state, rect);
        }
        return;
    };
    let Some(setup) = viewed_setup(&snap, state) else {
        return;
    };
    let frame = sim_frame(jobs, &snap, &setup);
    let stock = shown_stock(frame.as_deref(), state);
    upload(
        vs,
        rs,
        (&snap, &state.gpu_errors),
        (&setup, state.path_frame, &vs.paths.clone()),
        stock,
    );
    let size = rect.size();
    let on_sheet = keep_view(vs, state, &snap, &setup, size);
    super::places::go(vs, state);
    move_camera(ui, &resp, vs, state, on_sheet);
    let measuring = state.pick.is_none() && state.display.measure.is_some();
    let section_picking =
        state.pick.is_none() && state.display.section.as_ref().is_some_and(|s| s.picking);
    let clip = state
        .display
        .section
        .as_ref()
        .map(section::SectionState::clip);
    let selected_tp = lit(&vs.toolpaths, state);
    let scene = scene_of(&snap, &setup);
    let flat = vs.camera.flat.then_some(Flat {
        camera: vs.camera,
        rect,
    });
    let (shown, maps) = arrange_artwork(
        ui,
        &resp,
        (jobs, state),
        vs,
        (&snap, scene, &setup),
        flat.as_ref(),
    );
    let face = match &state.selection {
        Selection::Face { face, .. } => scene
            .and_then(|s| s.faces.iter().position(|f| f == face))
            .map(|i| i as u32),
        _ => None,
    };
    let frame = FrameState {
        camera: vs.camera,
        dark: state.dark,
        face,
        toolpath: selected_tp,
        stock_colour: if stock.is_some() {
            state.stock_colour
        } else {
            StockColour::Plain
        },
        section: clip,
    };
    let ppp = ui.ctx().pixels_per_point();
    let (w, h) = ((size.x * ppp).round() as u32, (size.y * ppp).round() as u32);
    let Some(r) = vs.renderer.as_mut() else {
        return;
    };
    // Hidden bodies (#61); picking whole bodies shows them all.
    let all_bodies = state.pick.as_ref().is_some_and(PickMode::picks_bodies);
    let scene_key = scene.map_or(0, |s| Arc::as_ptr(s) as usize);
    let (hidden_faces, hidden_edges) = match scene {
        Some(sc) if !all_bodies => bodies::masks(sc, &state.display.hidden),
        _ => (Vec::new(), Vec::new()),
    };
    let hidden_by_body = match scene {
        Some(sc) if !all_bodies => hidden_bodies(sc, state),
        _ => Vec::new(),
    };
    if r.set_hidden(hidden_faces.clone(), hidden_edges) {
        vs.drawn = None;
    }
    let moved = scene.map_or_else(Vec::new, |s| arrange::moved(s, &maps));
    if r.set_moved(moved) {
        vs.drawn = None;
    }
    // The outline of a section's cut, made again when it moves.
    let outline_key = clip.map(|c| (scene_key, c.map(f32::to_bits), hidden_faces.clone()));
    if vs.outlined != outline_key {
        let pts = match (clip, scene) {
            (Some(c), Some(sc)) => section::outline(&sc.mesh, &hidden_faces, c),
            _ => Vec::new(),
        };
        r.set_section_lines(&rs.device, &pts);
        vs.outlined = outline_key;
        vs.drawn = None;
    }
    if let Some(m) = state.display.measure.as_mut() {
        m.keep_scene(scene_key);
    }
    let resized = r.ensure_size(&rs.device, w, h);
    if resized || vs.texture.is_none() {
        let view = r.view().expect("sized");
        let mut er = rs.renderer.write();
        vs.texture = Some(match vs.texture {
            Some(id) => {
                er.update_egui_texture_from_wgpu_texture(
                    &rs.device,
                    view,
                    wgpu::FilterMode::Linear,
                    id,
                );
                id
            }
            None => er.register_native_texture(&rs.device, view, wgpu::FilterMode::Linear),
        });
    }
    // What is under the pointer, while picking; only when it moved.
    let pointer = resp.hover_pos();
    let mut triad = triad(
        &vs.camera,
        rect,
        scene.map(|s| &**s),
        state.pick.as_ref(),
        pointer,
    );
    if triad.hover.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some(mode) = state.pick.as_mut().filter(|m| m.height.is_some()) {
        // Also when the model or the camera moved under a pointer that rests.
        let under = pointer.and_then(|pos| {
            let at = (pos, ppp);
            let scene = scene.map(|s| &**s);
            let hidden = &state.display.hidden;
            let on = (&*snap, scene);
            if pointer == vs.hover_at && vs.drawn == Some(frame) {
                return mode.height.as_ref()?.hover.as_ref().map(|h| h.sel.clone());
            }
            height_under(r, rs, &frame, on, mode, hidden, rect, at)
        });
        vs.hover_at = pointer;
        let hit = under.and_then(|sel| {
            let z = mode.source(&snap)?.height(&sel).ok()?;
            Some(HeightHit { sel, z })
        });
        mode.hover = hit.as_ref().map(|h| h.sel.clone());
        if let Some(pick) = mode.height.as_mut() {
            pick.hover = hit;
        }
    } else if let Some(mode) = state.pick.as_mut() {
        if pointer != vs.hover_at {
            vs.hover_at = pointer;
            // An axis of the triad under the pointer hides the model.
            mode.hover = pointer.filter(|_| triad.hover.is_none()).and_then(|pos| {
                let local = (pos - rect.min) * ppp;
                let (x, y) = (local.x as u32, local.y as u32);
                let hit = r.pick_masked(&rs.device, &rs.queue, &frame, x, y, pick_mask(mode));
                let under = entity(scene.map(|s| &**s), hit);
                under
                    .filter(|e| mode.accepts(&snap, e))
                    .map(|e| mode.taken(&e))
            });
        }
    } else if (measuring || section_picking)
        && let Some(sc) = scene
    {
        if pointer != vs.hover_at {
            vs.hover_at = pointer;
            let over = pointer.filter(|q| rect.contains(*q));
            if let Some(m) = state.display.measure.as_mut().filter(|_| measuring) {
                m.hover = over
                    .and_then(|q| measure_hit(r, rs, &frame, sc, &hidden_by_body, (rect, q, ppp)));
            }
            if let Some(sec) = state.display.section.as_mut().filter(|_| section_picking) {
                sec.hover = over.and_then(|q| face_hit(r, rs, &frame, (q - rect.min) * ppp));
            }
        }
    } else {
        vs.hover_at = None;
    }
    let tool_measure = state.display.measure.clone().filter(|_| measuring);
    let tool_face = state
        .display
        .section
        .as_ref()
        .filter(|_| section_picking)
        .and_then(|s| s.hover);
    let key = (
        snap.revision,
        setup.clone(),
        state.selection.clone(),
        state.pick.clone(),
        tool_measure.clone(),
        tool_face,
        state.display.height.clone(),
    );
    if vs.tinted.as_ref() != Some(&key) {
        let mut h = scene.map_or_else(Default::default, |s| {
            highlight(&snap, s, &state.selection, state.pick.as_ref())
        });
        // **Show on the model** lights what the row is tied to.
        if state.pick.is_none()
            && let (Some((t, row)), Some(sc)) = (&state.display.height, scene)
            && let Some((_, t)) = snap.project.toolpath(t)
            && let Some(sel) = height_pick::local(&t.params, *row).and_then(|h| h.pick())
        {
            light(sc, sel, &mut h);
        }
        // Measure's picks and what is under the pointer (#61).
        if let Some(m) = &tool_measure {
            h.faces.clear();
            h.edges.clear();
            for p in &m.picks {
                match p {
                    MeasurePick::Face(i) => h.faces.push(*i),
                    MeasurePick::Edge(i) => h.edges.push(*i),
                    MeasurePick::Point(_) => {}
                }
            }
            h.hover_face = None;
            h.hover_edges.clear();
            match m.hover {
                Some(MeasurePick::Face(i)) => h.hover_face = Some(i),
                Some(MeasurePick::Edge(i)) => h.hover_edges = vec![i],
                _ => {}
            }
        }
        if section_picking {
            h.hover_face = tool_face;
        }
        if r.set_tints(Tints {
            faces: h.faces,
            edges: h.edges,
            hover_face: h.hover_face,
            hover_edges: h.hover_edges,
        }) {
            vs.drawn = None;
        }
        vs.tinted = Some(key);
    }
    if resized || vs.drawn != Some(frame) {
        r.render(&rs.device, &rs.queue, &frame);
        vs.drawn = Some(frame);
    }
    let resolved = fluut_model::setup::resolve_setup(&snap.project, &setup).ok();
    let view_mask = match (on_sheet, state.stage) {
        (true, Stage::Draw) => PickMask::DRAW,
        (true, _) => PickMask::SHEET,
        (false, _) => PickMask::VIEW,
    };
    // Picking on a click (not a drag). A double click on artwork goes inside
    // it (D19 §5.1); anywhere else it shows everything.
    let double = resp.double_clicked();
    let mut on_artwork = false;
    if resp.clicked()
        && state.view2d.draw.is_none()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        state.viewport_menu = None;
        let local = (pos - rect.min) * ppp;
        // Only a direction pick has arms to click.
        if let Some(dir) = triad.hit(pos)
            && let Some(mode) = state.pick.as_mut()
        {
            if let Some(e) = mode.hit_axis(&snap, dir) {
                jobs.edit(e);
            }
        } else if let Some(mode) = state.pick.as_mut().filter(|m| m.height.is_some()) {
            let on = (&*snap, scene.map(|s| &**s));
            let hidden = &state.display.hidden;
            let under = height_under(r, rs, &frame, on, mode, hidden, rect, (pos, ppp));
            if let Some(e) = under.and_then(|sel| mode.hit(&snap, &sel)) {
                jobs.edit(e);
            }
        } else if let Some(mode) = state.pick.as_mut() {
            let (x, y) = (local.x as u32, local.y as u32);
            let hit = r.pick_masked(&rs.device, &rs.queue, &frame, x, y, pick_mask(mode));
            if let Some(under) = entity(scene.map(|s| &**s), hit) {
                on_artwork = under.in_artwork().is_some();
                if let Some(e) = mode.click(&snap, &under, double) {
                    jobs.edit(e);
                }
                // What a click takes here may be another thing now.
                vs.hover_at = None;
            }
        } else if section_picking {
            let hit = face_hit(r, rs, &frame, local);
            if let (Some(sec), Some(sc)) = (state.display.section.as_mut(), scene) {
                match hit {
                    Some(i) => sec.pick_face(sc, i),
                    None => sec.refused = Some(tr("section-not-flat")),
                }
            }
        } else if measuring {
            let hit = scene
                .and_then(|sc| measure_hit(r, rs, &frame, sc, &hidden_by_body, (rect, pos, ppp)));
            if let (Some(m), Some(p)) = (state.display.measure.as_mut(), hit) {
                m.add(p);
            }
        } else {
            let at = (rect, pos, ppp);
            let picked = sheet_hit((r, rs, &frame), shown.as_ref(), &maps, at, view_mask);
            let shift = ui.input(|i| i.modifiers.shift);
            state.part = picked_part(&vs.toolpaths, picked);
            state.selection = match picked {
                Pick::Face(i) => scene.and_then(|s| s.faces.get(i as usize)).map_or(
                    Selection::Setup(setup.clone()),
                    |f| Selection::Face {
                        setup: setup.clone(),
                        face: f.clone(),
                    },
                ),
                Pick::Toolpath(i) => vs
                    .toolpaths
                    .get(i as usize)
                    .map_or(Selection::Setup(setup.clone()), |t| {
                        Selection::of_toolpath(t)
                    }),
                Pick::Edge(i) => {
                    let edge = scene.and_then(|s| s.edge_ids.get(i as usize));
                    let curve = edge.filter(|e| split(e).is_some());
                    on_artwork = curve.is_some();
                    match edge {
                        Some(e) if !on_artwork => Selection::Edge {
                            setup: setup.clone(),
                            edge: e.clone(),
                        },
                        _ => clicked(
                            &state.selection,
                            &setup,
                            curve.map(String::as_str),
                            Click::of(double, shift),
                        ),
                    }
                }
                // A click on a handle is not one beside the artwork.
                Pick::None if vs.arrange.on_handle(pos) => {
                    on_artwork = true;
                    state.selection.clone()
                }
                Pick::None => clicked(&state.selection, &setup, None, Click::of(double, shift)),
            };
        }
    }
    if double && !on_artwork && state.view2d.draw.is_none() {
        vs.camera = home(scene.map(|s| &**s), vs.camera.flat, size);
        ui.ctx().request_repaint();
    }
    // A right click without a drag picks what is under the pointer, so the
    // menu is that object's; where nothing is, it is the background's
    // (#27).
    if resp.secondary_clicked()
        && state.pick.is_none()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let at = (rect, pos, ppp);
        let picked = sheet_hit((r, rs, &frame), shown.as_ref(), &maps, at, view_mask);
        let hit = match picked {
            Pick::Face(i) => scene
                .and_then(|s| s.faces.get(i as usize))
                .map(|f| Selection::Face {
                    setup: setup.clone(),
                    face: f.clone(),
                }),
            Pick::Toolpath(i) => vs
                .toolpaths
                .get(i as usize)
                .map(|t| Selection::of_toolpath(t)),
            Pick::Edge(i) => scene.and_then(|s| edge_selection(s, &state.selection, &setup, i)),
            Pick::None => None,
        };
        state.viewport_menu = match hit {
            Some(sel) => {
                state.part = picked_part(&vs.toolpaths, picked);
                state.selection = sel;
                None
            }
            None => Some(Target::Background),
        };
    }
    let plane = scene.map(|s| &s.plane);
    let sheet = plane.and_then(|p| p.sheet);
    if let Some(f) = &flat {
        let steps = state.view2d.grid.then(|| f.steps(snap.project.units));
        f.under(&painter, p, sheet, steps);
    }
    if let Some(id) = vs.texture {
        painter.image(
            id,
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
    if let Some(f) = &flat {
        let shapes = plane.map_or_else(Vec::new, |p| super::flat::shapes(p, &maps));
        f.over(&painter, p, sheet, &shapes);
    }
    // Overlay: the work-zero triad at the origin of W, with its labels.
    let camera = vs.camera;
    let px = |v: glam::Vec3| {
        camera
            .project(v, glam::Vec2::new(size.x, size.y))
            .map(|q| rect.min + Vec2::new(q.x, q.y))
    };
    if triad.arms.iter().all(|a| a.pick.is_none()) {
        triad.mark = resolved.as_ref().and_then(sheet::zero_mark);
    }
    triad.draw(&painter, p);
    vs.triad = triad;
    if let (Some(f), Some(sc)) = (&flat, scene) {
        super::draw::draw(ui, (jobs, state), (f, sc));
    }
    // Over the triad: a handle can lie under one of its names.
    if let Some(on) = &shown {
        arrange::draw(ui, state.dark, &mut vs.arrange, on, &state.selection);
    }
    if let Some(q) = vs.sim.tool.and_then(|p| px(glam::Vec3::from(p))) {
        painter.circle(
            q,
            5.0,
            c(brand::CUTTER_ORANGE),
            Stroke::new(1.5, c(brand::INK)),
        );
    }
    if let Some(q) = vs.sim.finding.and_then(|p| px(glam::Vec3::from(p))) {
        painter.circle_stroke(q, 9.0, Stroke::new(2.5, c(brand::RED)));
    }
    super::places::draw(&painter, vs, state, &snap, rect);
    // A height that is picked or shown: the line at it, the number beside
    // the pointer and the ring round a corner (D20 §3.2).
    let mode = state.pick.as_ref().filter(|m| m.height.is_some());
    let hover = mode.and_then(|m| m.height.as_ref()?.hover.clone());
    let shown = state.display.height.as_ref().and_then(|(t, row)| {
        let z = snap.heights.get(t)?.get(row.field())?;
        Some((t, *row, *z))
    });
    let z = match mode {
        Some(_) => hover.as_ref().map(|h| h.z),
        None => shown.map(|(_, _, z)| z),
    };
    match (z, scene) {
        (Some(z), Some(sc)) => {
            let key = (scene_key, z.to_bits(), hidden_faces.clone());
            if vs.height_line.as_ref().is_none_or(|(k, _)| *k != key) {
                let points = height_pick::line_at(sc, &hidden_faces, z);
                vs.height_line = Some((key, points));
            }
        }
        _ => vs.height_line = None,
    }
    super::height_pick::line(&painter, &px, vs.height_points());
    // The corner that is pointed at, and the one that the row is tied to.
    let ringed = mode.and_then(|m| Some((m, m.current(&snap).pop()?, false)));
    let pointed = mode
        .zip(hover.as_ref())
        .map(|(m, h)| (m, h.sel.clone(), true));
    for (m, sel, over) in ringed.into_iter().chain(pointed) {
        let at = super::height_pick::corner_of(m, &snap, &sel);
        if let Some(q) = at.and_then(|c| px(glam::Vec3::from(c.at))) {
            super::height_pick::ring(&painter, q, over);
        }
    }
    let unit = snap.project.units;
    if let (Some(pos), Some(h)) = (pointer, &hover) {
        super::height_pick::number(&painter, pos, h.z, unit);
    } else if mode.is_none()
        && let (Some((_, _, z)), Some(q)) = (shown, vs.height_points().first())
        && let Some(q) = px(glam::Vec3::from(*q))
    {
        super::height_pick::number(&painter, q, z, unit);
    }
    // Measure's points and its dimension line (#61).
    if let (Some(m), Some(sc)) = (&tool_measure, scene) {
        measure_overlay(&painter, &px, m, sc, snap.project.units);
    }
    // Handles of the selected Setup: its work zero and stock margins.
    let handled = matches!(&state.selection, Selection::Setup(id) if *id == setup);
    if handled && state.pick.is_none() && !measuring && !section_picking {
        super::handles::overlay(ui, jobs, vs, &snap, &setup, rect);
    } else {
        vs.handle_marks.clear();
        vs.handle_drag = None;
    }
    // The rulers are over all of the picture; the words and the controls keep
    // clear of them.
    let full = rect;
    let rect = match &flat {
        Some(f) => {
            f.rulers(&painter, p, sheet, snap.project.units, pointer);
            f.inner()
        }
        None => full,
    };
    // In pick mode: what is being picked, and how to leave. A height pick
    // has a banner with controls.
    super::height_pick::banner(ui, jobs, state, rect);
    if state.pick.as_ref().is_some_and(|m| m.height.is_some()) {
    } else if let Some(mode) = &state.pick {
        let (field, banner_id) = match &mode.setup {
            Some((_, role)) => (
                tr(role.label_id()),
                match role {
                    SetupPick::Bodies => "pick-banner",
                    SetupPick::StockBody => "pick-banner-one",
                    _ => "pick-banner-direction",
                },
            ),
            None => (
                snap.project
                    .toolpath(&mode.toolpath)
                    .and_then(|(_, t)| Params::meta(t.kind(), &mode.path))
                    .map_or_else(String::new, field_label),
                match &mode.inside {
                    Some(_) => "pick-banner-inside",
                    None if on_sheet && mode.filter.wants_edges() => "pick-banner-artwork",
                    None => "pick-banner",
                },
            ),
        };
        let inside = mode.inside.as_deref();
        let name = inside.map_or_else(String::new, |a| name_of(&snap.project, a));
        let text = tr_args(banner_id, &[("field", &field), ("name", &name)]);
        banner(&painter, rect, text, mode.refused.as_deref());
    } else if section_picking {
        let why = state
            .display
            .section
            .as_ref()
            .and_then(|s| s.refused.clone());
        banner(&painter, rect, tr("section-banner"), why.as_deref());
    } else if measuring {
        banner(&painter, rect, tr("measure-banner"), None);
    } else if let Some(text) = resolved.as_ref().and_then(sheet::unfinished) {
        banner(&painter, rect, text, None);
    } else if let Some(why) = state.gpu_errors.get() {
        banner(&painter, rect, tr("viewport-draw-failed"), Some(&why));
    }
    // What is selected in the view, and the controls.
    let picked = match &state.selection {
        Selection::Face { face, .. } => Some(tr_args("viewport-picked-face", &[("id", face)])),
        Selection::Edge { edge, .. } => Some(tr_args("viewport-picked-edge", &[("id", edge)])),
        Selection::Toolpath(t) => snap
            .toolpath(state.part().unwrap_or(t))
            .map(|tp| tr_args("viewport-picked-toolpath", &[("name", &data(&tp.name))])),
        Selection::Artwork(a) => Some(selected_text(&snap.project, a)),
        Selection::Half { inlay, half } => (snap.project.inlay(inlay)).map(|i| half_name(i, *half)),
        _ => None,
    };
    if let Some(t) = picked {
        painter.text(
            rect.left_top() + Vec2::new(10.0, 10.0),
            egui::Align2::LEFT_TOP,
            t,
            egui::FontId::proportional(13.0),
            c(brand::CUTTER_ORANGE),
        );
    }
    let help = tr(match (on_sheet, vs.camera.flat) {
        _ if state.view2d.draw == Some(Tool::Line) => "draw-hint-line",
        _ if state.view2d.draw.is_some() => "draw-hint-shape",
        (true, true) => "viewport-help-flat",
        (true, false) => "viewport-help-sheet",
        (false, _) => "viewport-help",
    });
    // It wraps clear of the switches at the right.
    let room = if on_sheet {
        super::flat::SWITCH_ROOM
    } else {
        0.0
    };
    let help = painter.layout(
        help,
        egui::FontId::proportional(12.0),
        c(p.weak_text),
        (rect.width() - 20.0 - room).max(120.0),
    );
    let at = rect.left_bottom() + Vec2::new(10.0, -10.0 - help.size().y);
    painter.galley(at, help, c(p.weak_text));
    let home = home(scene.map(|s| &**s), vs.camera.flat, size);
    show_cube(ui, jobs, state, vs, rect, home);
    if on_sheet {
        super::flat::switch(ui, jobs, state, rect);
    }
    super::model_tools::panels(ui, jobs, state, rect);
}

/// Measure's picked points, the point under the pointer and the
/// dimension line with its first value.
fn measure_overlay(
    painter: &egui::Painter,
    px: &impl Fn(glam::Vec3) -> Option<Pos2>,
    m: &MeasureState,
    scene: &SetupScene,
    unit: fluut_model::project::DisplayUnit,
) {
    let at = |p: [f64; 3]| px(glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32));
    let ring = Stroke::new(2.0, c(brand::CUTTER_ORANGE));
    for p in &m.picks {
        if let MeasurePick::Point(p) = p
            && let Some(q) = at(*p)
        {
            painter.circle_stroke(q, 6.0, ring);
            painter.circle_filled(q, 2.0, c(brand::CUTTER_ORANGE));
        }
    }
    if let Some(MeasurePick::Point(p)) = m.hover
        && let Some(q) = at(p)
    {
        painter.circle_stroke(q, 7.0, Stroke::new(1.5, c(brand::BLUE)));
    }
    let vm = MeasureVm::new(Some(scene), m, unit);
    let (Some((a, b)), Some(text)) = (vm.line, vm.headline()) else {
        return;
    };
    let (Some(a), Some(b)) = (at(a), at(b)) else {
        return;
    };
    let line = Stroke::new(2.0, c(brand::AMBER));
    painter.line_segment([a, b], line);
    for q in [a, b] {
        painter.circle_filled(q, 3.0, c(brand::AMBER));
    }
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(13.0),
        c(brand::INK),
    );
    let mid = a + (b - a) * 0.5;
    let label = Rect::from_center_size(mid, galley.size() + Vec2::new(10.0, 6.0));
    painter.rect_filled(label, 4.0, c(brand::AMBER));
    painter.galley(label.min + Vec2::new(5.0, 3.0), galley, c(brand::INK));
}
