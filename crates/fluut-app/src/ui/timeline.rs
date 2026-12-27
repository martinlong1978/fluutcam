// SPDX-License-Identifier: MIT OR Apache-2.0

//! The program timeline strip (S 08 §8.7, D13 §7, #59): a thin painted
//! widget over [`crate::vm::timeline`]. Setups and toolpaths as clips, a
//! lane below them with the markers and the playhead, and the totals at
//! the left. The arrow folds the strip to one line.

use super::ribbon::{self, run_view};
use super::{UiState, browser};
use crate::brand::{self, Palette, c};
use crate::dialogs::Dialogs;
use crate::jobs::Jobs;
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::playback::clock;
use crate::vm::ribbon::Command;
use crate::vm::timeline::{At, Layout, MarkerKind, Program, Scrub, Spot, Strip, playhead};
use crate::vm::tree::{RowStatus, calculating};
use eframe::egui::{self, Align2, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use fluut_model::project::plan_id;
use std::ops::Range;
use std::sync::Arc;

/// Below this window height, points, the strip is one line: the viewport
/// needs the room more.
const LOW_WINDOW: f32 = 700.0;

/// Heights of the rows of the strip: Setups, toolpaths, and the lane of
/// the playhead.
const SETUPS: f32 = 17.0;
const CLIPS: f32 = 22.0;
const LANE: f32 = 18.0;
/// Room for the scroll bar, when the program is wider than the window.
const SCROLL: f32 = 9.0;
/// Width of the title and totals.
const TOTALS: f32 = 150.0;
/// Room at both ends for the playhead's knob.
const PAD: f32 = 7.0;
/// Width of a marker, so that two on one clip stand side by side.
const MARKER: f32 = 11.0;

/// The strip's state, and what it holds between frames.
#[derive(Debug, Default)]
pub struct Timeline {
    pub strip: Strip,
    /// Where the playhead was put with no simulation.
    pub at: Option<At>,
    /// Height of the strip in the last frame, points, for the tests.
    pub height: f32,
    /// How often the program was built, for the tests.
    pub built: u64,
    cache: Option<Cache>,
    /// Place of the playhead and the selected clip that were last brought
    /// into view.
    seen: (Option<f32>, Option<usize>),
}

/// The program of one snapshot, laid out for one width.
#[derive(Debug)]
struct Cache {
    revision: u64,
    program: Arc<Program>,
    view: f32,
    layout: Arc<Layout>,
}

impl Timeline {
    /// The program of `s`, built when the snapshot is new.
    fn program(&mut self, s: &Snapshot) -> Arc<Program> {
        if let Some(k) = self.cache.as_ref().filter(|k| k.revision == s.revision) {
            return k.program.clone();
        }
        self.built += 1;
        let program = Arc::new(Program::new(s));
        self.cache = Some(Cache {
            revision: s.revision,
            program: program.clone(),
            view: f32::NAN,
            layout: Arc::default(),
        });
        program
    }

    /// The layout of that program for a view `view` points wide.
    fn layout(&mut self, view: f32) -> Arc<Layout> {
        let Some(k) = self.cache.as_mut() else {
            return Arc::default();
        };
        if k.view != view {
            k.layout = Arc::new(Layout::new(&k.program, view));
            k.view = view;
        }
        k.layout.clone()
    }
}

/// The strip, above the status bar. Nothing without a project.
pub fn show(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, dialogs: &mut Dialogs) {
    let Some(snap) = jobs.snapshot.clone() else {
        state.timeline.cache = None;
        state.timeline.height = 0.0;
        return;
    };
    state.timeline.strip.low = ui.ctx().content_rect().height() < LOW_WINDOW;
    let program = state.timeline.program(&snap);
    // The tool chosen of a toolpath with several has the playhead.
    let put = state.timeline.at.clone();
    let put = match state.part() {
        Some(part) => put.filter(|a| a.toolpath == part).or_else(|| {
            Some(At {
                toolpath: part.to_owned(),
                t: 0.0,
            })
        }),
        None => put,
    };
    let at = playhead(
        &program,
        &snap,
        &state.selection,
        &state.playback,
        put.as_ref(),
    );
    let p = *Palette::get(state.dark);
    let full = state.timeline.strip.full();
    // The two states have their own panel: a panel keeps its last height.
    let shown = egui::Panel::bottom(if full { "timeline" } else { "timeline_line" })
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(c(p.base))
                .inner_margin(egui::Margin::symmetric(6, if full { 6 } else { 2 })),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
            ui.horizontal_top(|ui| {
                if !full {
                    fold(ui, jobs, state, &p);
                    totals(ui, &program, at, &p);
                    return;
                }
                ui.vertical(|ui| {
                    ui.set_width(TOTALS);
                    ui.horizontal(|ui| fold(ui, jobs, state, &p));
                    totals(ui, &program, at, &p);
                });
                if program.clips.is_empty() {
                    ui.label(egui::RichText::new(tr("timeline-empty")).color(c(p.weak_text)));
                    return;
                }
                let cx = Cx {
                    snap: &snap,
                    program: &program,
                    at,
                    p: &p,
                };
                program_strip(ui, &cx, jobs, state, dialogs);
            });
        });
    state.timeline.height = shown.response.rect.height();
}

/// The arrow that folds and opens the strip, and its title. It runs the
/// ribbon's own command.
fn fold(ui: &mut egui::Ui, jobs: &Jobs, state: &mut UiState, p: &Palette) {
    let Strip { open, low } = state.timeline.strip;
    let text = tr(match (low, open) {
        (true, _) => "timeline-low",
        (false, true) => "timeline-close",
        (false, false) => "timeline-open",
    });
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, !low, &text));
    let col = match (low, resp.hovered()) {
        (true, _) => c(p.line),
        (false, true) => c(brand::CUTTER_ORANGE),
        (false, false) => c(p.weak_text),
    };
    // Down to fold it, up to open it.
    let d = if open && !low { 2.0 } else { -2.0 };
    let o = r.center();
    let arrow = [
        o + Vec2::new(-4.5, -d),
        o + Vec2::new(0.0, d),
        o + Vec2::new(4.5, -d),
    ];
    ui.painter()
        .add(Shape::line(arrow.to_vec(), Stroke::new(1.75, col)));
    if resp.clicked() {
        let vm = ribbon::vm_for(jobs, state, &state.selection);
        run_view(Command::Timeline, &vm, state);
    }
    resp.on_hover_text(text);
    ui.label(egui::RichText::new(tr("timeline-title")).strong());
}

/// The time under the playhead and the totals.
fn totals(ui: &mut egui::Ui, program: &Program, at: Option<Spot>, p: &Palette) {
    ui.label(program.time_text(at))
        .on_hover_text(&program.totals_tip);
    if program.length.is_empty() {
        return;
    }
    ui.label(egui::RichText::new(&program.length).color(c(p.weak_text)))
        .on_hover_text(&program.totals_tip);
}

/// What the painting reads.
struct Cx<'a> {
    snap: &'a Snapshot,
    program: &'a Program,
    at: Option<Spot>,
    p: &'a Palette,
}

/// The Setups, the toolpaths and the lane, scrolling when they are wider
/// than the window. Only what is in view is laid out and painted.
fn program_strip(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    let width = ui.available_width();
    let layout = state.timeline.layout((width - 2.0 * PAD).max(1.0));
    let content = layout.width + 2.0 * PAD;
    let scrolls = content > width + 0.5;
    let height = SETUPS + CLIPS + LANE + if scrolls { SCROLL } else { 0.0 };
    // The wheel scrolls it sideways.
    ui.style_mut().always_scroll_the_only_direction = true;
    egui::ScrollArea::horizontal()
        .id_salt("timeline_strip")
        .auto_shrink([false, true])
        .show_viewport(ui, |ui, view| {
            let (all, _) = ui.allocate_exact_size(Vec2::new(content, height), Sense::hover());
            let left = all.left() + PAD;
            let seen = (view.left() - PAD)..(view.right() - PAD);
            let rows = Rows {
                left,
                top: all.top(),
                seen: seen.clone(),
            };
            let clips = layout.visible(seen.start, seen.end);
            setups(ui, cx, &rows, &layout, jobs, state, dialogs);
            for i in clips.clone() {
                clip(
                    ui,
                    cx,
                    (i, rows.clip(layout.clips[i])),
                    jobs,
                    state,
                    dialogs,
                );
            }
            lane(ui, cx, &rows, &layout, clips, state);
            follow(ui, cx, &rows, &layout, state);
        });
}

/// Where the rows of the strip are on the screen.
struct Rows {
    left: f32,
    top: f32,
    /// The part of the layout in view.
    seen: Range<f32>,
}

impl Rows {
    fn span(&self, x: [f32; 2], top: f32, height: f32) -> Rect {
        Rect::from_min_max(
            Pos2::new(self.left + x[0], self.top + top),
            Pos2::new(self.left + x[1], self.top + top + height),
        )
    }

    fn clip(&self, x: [f32; 2]) -> Rect {
        self.span(x, SETUPS, CLIPS)
    }

    /// The middle of the lane, at `x` of the layout.
    fn lane(&self, x: f32) -> Pos2 {
        Pos2::new(self.left + x, self.top + SETUPS + CLIPS + LANE / 2.0)
    }
}

/// `text` from `at`, cut with "…" at `width`.
fn cut_text(ui: &egui::Ui, at: Pos2, width: f32, text: &str, colour: egui::Color32) {
    let galley = egui::WidgetText::from(egui::RichText::new(text).size(11.5)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width,
        egui::TextStyle::Body,
    );
    let at = at - Vec2::new(0.0, galley.size().y / 2.0);
    ui.painter().galley(at, galley, colour);
}

/// The Setups: a click selects one, a right click opens its menu, as in
/// the Browser.
fn setups(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    rows: &Rows,
    layout: &Layout,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    for (g, x) in cx.program.groups.iter().zip(&layout.groups) {
        if x[1] <= rows.seen.start || x[0] >= rows.seen.end {
            continue;
        }
        let rect = rows.span(*x, 0.0, SETUPS - 2.0);
        let item = Selection::Setup(g.setup.clone());
        let id = egui::Id::new(("timeline_setup", &g.setup));
        let r = ui.interact(rect.intersect(ui.clip_rect()), id, Sense::click());
        r.widget_info(|| {
            let label = tr_args("timeline-setup-label", &[("name", &g.label)]);
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, false, label)
        });
        ui.painter().rect_filled(rect, 3.0, c(cx.p.raised));
        // An outline only: a Setup can be as wide as the window.
        if state.selection == item || r.hovered() {
            outline(ui, rect, c(brand::CUTTER_ORANGE));
        }
        // The name stays in view while its Setup is.
        let start = rect.left().max(ui.clip_rect().left()) + 5.0;
        let at = Pos2::new(start, rect.center().y);
        cut_text(ui, at, rect.right() - 4.0 - start, &g.label, c(cx.p.text));
        row_response(r, &item, &g.label, jobs, state, dialogs);
    }
}

fn outline(ui: &egui::Ui, rect: Rect, colour: egui::Color32) {
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, colour),
        egui::StrokeKind::Inside,
    );
}

/// What a click and a right click on a Setup or a toolpath do: what they
/// do on its row of the Browser.
fn row_response(
    r: egui::Response,
    item: &Selection,
    tooltip: &str,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    if r.clicked() || r.secondary_clicked() {
        state.select(item.clone());
    }
    r.context_menu(|ui| browser::object_menu(ui, jobs, state, dialogs, item));
    r.on_hover_text(tooltip);
}

/// One toolpath: filled when it has a result, an outline when not, with
/// the Browser's mark of its state and as much of its name as fits.
fn clip(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    (i, rect): (usize, Rect),
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    let k = &cx.program.clips[i];
    let status = match calculating(jobs.running.as_ref()) {
        Some((id, percent)) if id == k.toolpath => RowStatus::Calculating(percent),
        _ => k.status,
    };
    let rect = rect.shrink2(Vec2::new(0.5, 1.0));
    let id = egui::Id::new(("timeline_clip", &k.toolpath));
    let r = ui.interact(rect.intersect(ui.clip_rect()), id, Sense::click());
    r.widget_info(|| {
        let args = [("name", k.name.as_str()), ("status", &status.text())];
        let label = tr_args("timeline-clip-label", &args);
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, false, label)
    });
    let on = match state.part() {
        Some(part) => part == k.toolpath,
        None => state.selection == Selection::Toolpath(plan_id(&k.toolpath).to_owned()),
    };
    let done = matches!(status, RowStatus::Done | RowStatus::Warning);
    if on {
        let fill = ui.visuals().selection.bg_fill;
        ui.painter().rect_filled(rect, 3.0, fill);
    } else if done {
        ui.painter().rect_filled(rect, 3.0, c(cx.p.raised));
    }
    let edge = match status {
        _ if on || r.hovered() => brand::CUTTER_ORANGE,
        RowStatus::Stale => brand::AMBER,
        RowStatus::Error | RowStatus::Broken => brand::RED,
        _ => cx.p.line,
    };
    outline(ui, rect, c(edge));
    // A clip cut by the left end keeps its mark and name in view.
    let start = rect
        .left()
        .max(ui.clip_rect().left())
        .min(rect.right() - 20.0);
    let mark = Pos2::new(start + 10.5, rect.center().y);
    browser::paint_status(ui.painter(), mark, status);
    let room = rect.right() - 4.0 - (mark.x + 10.0);
    if room > 12.0 {
        let colour = if on || done {
            cx.p.text
        } else {
            cx.p.weak_text
        };
        cut_text(ui, mark + Vec2::new(10.0, 0.0), room, &k.name, c(colour));
    }
    let tooltip = if r.hovered() {
        cx.program.tooltip(i, status)
    } else {
        String::new()
    };
    let taken = r.clicked() || r.secondary_clicked();
    let item = Selection::Toolpath(plan_id(&k.toolpath).to_owned());
    row_response(r, &item, &tooltip, jobs, state, dialogs);
    if taken {
        state.select_toolpath(&k.toolpath);
    }
}

/// The lane under the clips: where the toolpaths start, the markers and
/// the playhead. A click or a drag puts the playhead there.
fn lane(
    ui: &mut egui::Ui,
    cx: &Cx<'_>,
    rows: &Rows,
    layout: &Layout,
    clips: Range<usize>,
    state: &mut UiState,
) {
    let full = rows.span([-PAD, layout.width + PAD], SETUPS + CLIPS, LANE);
    let r = ui.interact(
        full.intersect(ui.clip_rect()),
        egui::Id::new("timeline_lane"),
        Sense::click_and_drag(),
    );
    r.widget_info(|| {
        let now = cx.at.map_or(0.0, |a| program_time(cx.program, a));
        egui::WidgetInfo::slider(true, now, tr("timeline-playhead"))
    });
    let line = Stroke::new(2.0, c(cx.p.line));
    for x in &layout.groups {
        ui.painter()
            .line_segment([rows.lane(x[0]), rows.lane(x[1])], line);
    }
    for i in clips.clone() {
        let o = rows.lane(layout.clips[i][0]);
        let tick = Stroke::new(1.0, c(cx.p.weak_text));
        ui.painter()
            .line_segment([o - Vec2::new(0.0, 4.0), o + Vec2::new(0.0, 4.0)], tick);
    }
    let pointer = r.hover_pos();
    let mut under = String::new();
    let (mut last, mut n) = (usize::MAX, 0.0);
    for m in cx.program.markers_of(&clips) {
        n = if m.clip == last { n + 1.0 } else { 0.0 };
        last = m.clip;
        let o = rows.lane(layout.clips[m.clip][0] + MARKER * n);
        marker(ui.painter(), o, m.kind, cx.p);
        if pointer.is_some_and(|q| (q.x - o.x).abs() <= MARKER) {
            if !under.is_empty() {
                under.push('\n');
            }
            under.push_str(&m.text);
        }
    }
    if let Some(at) = cx.at {
        let o = rows.lane(layout.x_of(cx.program, at));
        let accent = c(brand::CUTTER_ORANGE);
        let top = Pos2::new(o.x, rows.top + SETUPS);
        ui.painter()
            .line_segment([top, o], Stroke::new(1.5, accent));
        ui.painter()
            .circle(o, 5.0, accent, Stroke::new(1.5, c(cx.p.base)));
    }
    let held = r.is_pointer_button_down_on() && r.hover_pos().is_some() || r.dragged();
    if (held || r.clicked())
        && ui.input(|i| i.pointer.primary_down() || i.pointer.primary_released())
        && let Some(q) = r.interact_pointer_pos()
        && let Some(to) = layout.hit(cx.program, q.x - rows.left)
        && Some(to) != cx.at
    {
        scrub(cx, to, state);
        ui.ctx().request_repaint();
    }
    if let Some(to) = pointer.and_then(|q| layout.hit(cx.program, q.x - rows.left)) {
        let time = clock(program_time(cx.program, to));
        let mut text = format!("{time}  {}", cx.program.clips[to.clip].name);
        if !under.is_empty() {
            text.push('\n');
            text.push_str(&under);
        }
        r.on_hover_text_at_pointer(text);
    }
}

fn program_time(p: &Program, at: Spot) -> f64 {
    p.groups[p.clips[at.clip].group].start + at.t
}

/// Puts the playhead at `to` ([`Scrub::to`]).
fn scrub(cx: &Cx<'_>, to: Spot, state: &mut UiState) {
    let mut s = Scrub {
        stage: state.stage,
        selection: std::mem::take(&mut state.selection),
        playback: std::mem::take(&mut state.playback),
        at: state.timeline.at.take(),
    };
    s.to(cx.program, cx.snap, to);
    state.stage = s.stage;
    state.selection = s.selection;
    let clip = &cx.program.clips[to.clip];
    let setup = &cx.program.groups[clip.group].setup;
    if !cx.snap.sims.contains_key(setup) {
        // The path under the playhead lights up.
        state.select_toolpath(&clip.toolpath);
    }
    state.playback = s.playback;
    state.timeline.at = s.at;
}

/// A marker: each kind has its own shape.
fn marker(p: &egui::Painter, o: Pos2, kind: MarkerKind, pal: &Palette) {
    let ink = c(pal.text);
    let base = c(pal.base);
    let s = Stroke::new(1.5, ink);
    let square = Rect::from_center_size(o, Vec2::splat(7.0));
    match kind {
        MarkerKind::Tool => {
            let d = [(0.0, -5.0), (5.0, 0.0), (0.0, 5.0), (-5.0, 0.0)];
            let pts = d.iter().map(|d| o + Vec2::from(*d)).collect();
            p.add(Shape::convex_polygon(pts, ink, Stroke::NONE));
        }
        MarkerKind::Index => {
            p.circle(o, 4.5, base, s);
            p.text(
                o,
                Align2::CENTER_CENTER,
                "A",
                egui::FontId::proportional(8.0),
                ink,
            );
        }
        MarkerKind::Clamp => {
            p.rect_filled(square, 1.0, ink);
        }
        MarkerKind::Unclamp => {
            p.rect(square, 1.0, base, s, egui::StrokeKind::Middle);
        }
    }
}

/// Scrolls the playhead into view when it has moved, and the selected
/// toolpath when the selection has changed.
fn follow(ui: &egui::Ui, cx: &Cx<'_>, rows: &Rows, layout: &Layout, state: &mut UiState) {
    let x = cx.at.map(|a| layout.x_of(cx.program, a));
    let chosen = match &state.selection {
        Selection::Toolpath(id) => cx.program.clip_of(state.part().unwrap_or(id)),
        _ => None,
    };
    let (old_x, old_chosen) = std::mem::replace(&mut state.timeline.seen, (x, chosen));
    if let Some(x) = x.filter(|_| x != old_x) {
        ui.scroll_to_rect(rows.clip([x - 24.0, x + 24.0]), None);
    } else if let Some(i) = chosen.filter(|_| chosen != old_chosen) {
        ui.scroll_to_rect(rows.clip(layout.clips[i]), None);
    }
}
