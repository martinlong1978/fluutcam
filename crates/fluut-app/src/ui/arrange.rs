// SPDX-License-Identifier: MIT OR Apache-2.0

//! Working on artwork with the left button in the 2D view (D19 §5.1): a box
//! selects, a drag of the artwork moves it, and the handles on the frame round
//! it turn and size it.
//!
//! While the user drags, the view draws the lines that it has through a map.
//! The project changes at the end, by one edit that the worker makes; until
//! the new scene is here the map stays.

use super::UiState;
use super::flat::Flat;
use crate::brand::{self, Palette, c};
use crate::jobs::Jobs;
use crate::plane::{Box2, Map2, P2, Piece, hit};
use crate::scene::SetupScene;
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::artwork::drag::{Dragging, Frame, Grip, Landed, Pull, grips, landed_on};
use crate::vm::artwork::edit::{Act, act};
use crate::vm::artwork::select::{Click, Swept, What, added, clicked, plug_of, swept};
use crate::vm::artwork::snap::{Catcher, Found, Kind};
use crate::vm::inlay::move_plug;
use crate::vm::inspector::{display, num_text};
use crate::vm::ribbon::Stage;
use eframe::egui::{
    self, Align2, CursorIcon, Event, FontId, Key, PointerButton, Pos2, Rect, RichText, Shape,
    Stroke, Vec2,
};
use fluut_core::artwork::split;
use fluut_model::FieldKind;
use fluut_model::project::{DisplayUnit, Half, half_of};

/// How near the pointer must be to a line, and to a handle, points.
pub(super) const LINE_REACH: f64 = 6.0;
const HANDLE_REACH: f32 = 9.0;
/// How near a drag must be to a place to catch at it, points.
const CATCH_REACH: f64 = 9.0;
/// How near to a place of the artwork the user takes hold of it there, points.
/// It is more than the reach of a handle, which can lie on the place.
const HOLD_REACH: f64 = 20.0;
/// From the frame to the handle that turns, points.
const TURN_OUT: f32 = 26.0;
/// Half of the least size that a frame has on the screen, points: its handles
/// do not lie on each other.
const LEAST_HALF: f32 = 11.0;

/// What the left button is doing.
#[derive(Clone, PartialEq, Debug)]
enum Running {
    /// Draws a box from the one place to the other.
    Box {
        from: P2,
        to: P2,
    },
    Artwork(Box<Dragging>),
}

/// What the frame round the selection was last worked out for: the project,
/// the selection and the drags that have landed.
type FrameKey = (u64, Selection, usize);

/// The state of it.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Arrange {
    running: Option<Running>,
    /// Where the pointer was last. It can leave the window during a drag.
    pointer: Option<Pos2>,
    /// Enter was pressed: the drag ends before the button is let go.
    enter: bool,
    /// Drags whose edit the worker has not made yet.
    landed: Vec<Landed>,
    framed: Option<(FrameKey, Option<Frame>)>,
    /// Where the handles are on the screen.
    pub(super) marks: Vec<(Grip, Pos2)>,
}

/// What the view shows.
pub(super) struct Shown<'a> {
    pub flat: &'a Flat,
    pub scene: &'a SetupScene,
    pub setup: &'a str,
    pub snap: &'a Snapshot,
}

impl Shown<'_> {
    /// The front left corner of the sheet, in the frame of the scene.
    fn corner(&self) -> P2 {
        corner(self.scene)
    }
}

fn corner(scene: &SetupScene) -> P2 {
    scene.plane.sheet.map_or([0.0; 2], |b| [b[0], b[1]])
}

fn minus(p: P2) -> P2 {
    [-p[0], -p[1]]
}

impl Arrange {
    /// Ends what the user was doing without a result.
    pub fn give_up(&mut self) {
        self.running = None;
        self.enter = false;
        self.marks.clear();
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Whether a click at `q` is on a handle.
    pub fn on_handle(&self, q: Pos2) -> bool {
        self.grip_at(q).is_some()
    }

    fn grip_at(&self, q: Pos2) -> Option<Grip> {
        let near = |m: &&(Grip, Pos2)| m.1.distance(q) <= HANDLE_REACH;
        let all = self.marks.iter().filter(near);
        let one = all.min_by(|a, b| a.1.distance(q).total_cmp(&b.1.distance(q)));
        one.map(|m| m.0)
    }

    /// Where each artwork of the plane of `scene` is now, in its frame. Drags
    /// that the project `s` has are done with.
    pub fn maps(&mut self, s: &Snapshot, setup: &str, scene: &SetupScene) -> Vec<Map2> {
        self.landed.retain(|l| l.edit > s.edits);
        let o = minus(corner(scene));
        let moving = match &self.running {
            Some(Running::Artwork(d)) => Some((&d.frame.ids, Map2::from(&d.drag.affine()))),
            _ => None,
        };
        let map = |id: &String| {
            let m = if self.landed.is_empty() {
                Map2::default()
            } else {
                Map2::from(&landed_on(&self.landed, setup, id)).from_origin(o)
            };
            match &moving {
                Some((ids, by)) if ids.contains(id) => m.then(by),
                _ => m,
            }
        };
        (scene.plane.pieces.iter())
            .map(|p| map(&p.artwork))
            .collect()
    }

    /// The frame round the selected artwork, in the frame of the scene.
    fn frame(&mut self, on: &Shown<'_>, now: &Selection) -> Option<Frame> {
        let key = (on.snap.revision, now.clone(), self.landed.len());
        if self.framed.as_ref().is_none_or(|f| f.0 != key) {
            let frame = match now {
                Selection::Artwork(a) if a.sheet.as_deref() == Some(on.setup) && !a.is_inside() => {
                    Frame::of(on.snap, on.setup, &a.artworks(), &self.landed)
                }
                // The place of a pocket is that of its artwork.
                Selection::Half {
                    half: Half::Plug, ..
                } => {
                    let id = now.row_id().unwrap_or_default();
                    Frame::of(on.snap, on.setup, &[&id], &self.landed)
                }
                _ => None,
            };
            self.framed = Some((key, frame.map(|f| f.moved(on.corner()))));
        }
        self.framed.as_ref().and_then(|f| f.1.clone())
    }
}

/// The parts of the lines of `scene` that are not where the scene has them,
/// for the renderer.
pub(super) fn moved(scene: &SetupScene, maps: &[Map2]) -> Vec<(std::ops::Range<u32>, Map2)> {
    (scene.plane.pieces.iter().zip(maps))
        .filter(|(_, m)| **m != Map2::default())
        .map(|(p, m)| (p.edges.clone(), *m))
        .collect()
}

/// The keys of a drag, before anything else of the window sees them: while one
/// runs, no key is for another.
pub(super) fn keys(ctx: &egui::Context, a: &mut Arrange) {
    if a.running.is_none() {
        return;
    }
    let mut events = Vec::new();
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            let ours = matches!(
                e,
                Event::Key { pressed: true, .. }
                    | Event::Text(_)
                    | Event::Copy
                    | Event::Cut
                    | Event::Paste(_)
            );
            if ours {
                events.push(e.clone());
            }
            !ours
        });
    });
    for e in events {
        if let Event::Key {
            key: Key::Escape, ..
        } = e
        {
            a.give_up();
            return;
        }
        let Some(Running::Artwork(d)) = &mut a.running else {
            continue;
        };
        match e {
            Event::Text(t) | Event::Paste(t) => d.write(&t),
            Event::Key { key, modifiers, .. } => match key {
                Key::Backspace => d.rub_out(),
                Key::Enter => a.enter = true,
                Key::Tab => {
                    d.next_field(modifiers.shift);
                    // It is not for the focus of the window.
                    ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                }
                _ => {}
            },
            _ => {}
        }
    }
}

/// Where the handles of `f` are on the screen.
fn handles(f: &Frame, flat: &Flat) -> Vec<(Grip, Pos2)> {
    let o = flat.px(f.centre);
    // The axes of the frame on the screen, where Y goes down.
    let (s, c) = libm::sincos(f.turn.to_radians());
    let (u, v) = (
        Vec2::new(c as f32, -s as f32),
        Vec2::new(-s as f32, -c as f32),
    );
    let half = f
        .size
        .map(|v| ((v / 2.0 / flat.mm_per_pt()) as f32).max(LEAST_HALF));
    let at = |x: f32, y: f32| o + u * (x * half[0]) + v * (y * half[1]);
    (grips(f).into_iter())
        .map(|g| {
            let q = match g {
                Grip::Move => o,
                Grip::Turn => at(0.0, 1.0) + v * TURN_OUT,
                Grip::Size([x, y]) => at(f32::from(x), f32::from(y)),
            };
            (g, q)
        })
        .collect()
}

/// The pointer over a handle of a frame that is turned by `turn` degrees.
fn cursor(g: Grip, turn: f64) -> CursorIcon {
    let [x, y] = match g {
        Grip::Move => return CursorIcon::Move,
        Grip::Turn => return CursorIcon::Grab,
        Grip::Size(h) => h.map(f64::from),
    };
    let along = (libm::atan2(y, x).to_degrees() + turn).rem_euclid(180.0);
    match (along / 45.0).round() as i32 % 4 {
        0 => CursorIcon::ResizeHorizontal,
        1 => CursorIcon::ResizeNeSw,
        2 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeNwSe,
    }
}

/// Whether `p` is in the frame `f`.
fn in_frame(f: &Frame, p: P2) -> bool {
    let turn = Map2::from(&fluut_core::artwork::turned(-f.turn));
    let q = turn.apply([p[0] - f.centre[0], p[1] - f.centre[1]]);
    (0..2).all(|i| q[i].abs() <= f.size[i] / 2.0)
}

/// A round step for numbers that the pointer gives: a power of ten in the
/// unit of the project, and no more than a point of the screen.
fn round_step(mm_per_pt: f64, units: DisplayUnit) -> f64 {
    let point = mm_per_pt / units.mm();
    let mut step = if units == DisplayUnit::Mm { 1e-3 } else { 1e-4 };
    while step * 10.0 <= point && step < 0.999 {
        step *= 10.0;
    }
    step * units.mm()
}

/// Where each artwork that is not dragged is now; `None` while no drag runs.
fn still(a: &Arrange, scene: &SetupScene, maps: &[Map2]) -> Option<Vec<Option<Map2>>> {
    let Some(Running::Artwork(d)) = &a.running else {
        return None;
    };
    let all = scene.plane.pieces.iter().zip(maps);
    let one = |(p, m): (&Piece, &Map2)| (!d.frame.ids.contains(&p.artwork)).then_some(*m);
    Some(all.map(one).collect())
}

/// The place of the dragged artwork that catches at others: an end, middle or
/// centre of it that the user took hold of near `p`, else the nearest corner
/// of the frame.
fn hold(scene: &SetupScene, maps: &[Map2], f: &Frame, p: P2, reach: f64) -> P2 {
    let plane = &scene.plane;
    let far = |q: P2| {
        let d = [q[0] - p[0], q[1] - p[1]];
        d[0] * d[0] + d[1] * d[1]
    };
    let least = |all: &mut dyn Iterator<Item = P2>| all.min_by(|a, b| far(*a).total_cmp(&far(*b)));
    let own = |i: u32| {
        let k = plane.piece_at(i)?;
        let ours = f.ids.contains(&plane.pieces[k].artwork);
        ours.then(|| maps.get(k).copied().unwrap_or_default())
    };
    let mut spots = (plane.spots.iter()).filter_map(|(q, _, i)| Some(own(*i)?.apply(*q)));
    let spot = least(&mut spots).filter(|q| far(*q) <= reach * reach);
    let [x0, y0, x1, y1] = f.outline;
    let mut corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].into_iter();
    spot.or_else(|| least(&mut corners)).unwrap_or(p)
}

/// What a press at `q` takes hold of, and what is selected then.
fn begin(a: &mut Arrange, state: &mut UiState, on: &Shown<'_>, maps: &[Map2], q: Pos2, add: bool) {
    let p = on.flat.mm(q);
    // The simulation shows what was calculated: nothing moves under it.
    if state.stage == Stage::Simulate {
        a.running = Some(Running::Box { from: p, to: p });
        return;
    }
    let frame = a.frame(on, &state.selection);
    if let (Some(g), Some(f)) = (a.grip_at(q), &frame) {
        let d = Dragging::new(g, f.clone(), p, p);
        a.running = Some(Running::Artwork(d.into()));
        return;
    }
    let inside = matches!(&state.selection, Selection::Artwork(x)
        if x.sheet.as_deref() == Some(on.setup) && matches!(x.what, What::Curves { .. }));
    let reach = LINE_REACH * on.flat.mm_per_pt();
    let line = hit(on.scene, maps, p, reach).filter(|_| !inside);
    let of = |i: u32| on.scene.edge_ids.get(i as usize).map(String::as_str);
    let artwork = line.and_then(of).and_then(split).map(|x| x.0);
    let frame = match artwork {
        // What is under the pointer comes along, or is taken instead.
        Some(id) => {
            let plug = plug_of(id);
            let has = plug.as_ref() == Some(&state.selection)
                || matches!(&state.selection, Selection::Artwork(x) if x.has(Some(on.setup), id));
            if !has {
                state.selection = if add && plug.is_none() {
                    added(&state.selection, Some(on.setup), id)
                } else {
                    clicked(&state.selection, on.setup, line.and_then(of), Click::One)
                };
            }
            a.frame(on, &state.selection)
        }
        None => frame.filter(|f| !add && in_frame(f, p)),
    };
    a.running = Some(match frame {
        Some(f) => {
            let hold = hold(on.scene, maps, &f, p, HOLD_REACH * on.flat.mm_per_pt());
            let d = Dragging::new(Grip::Move, f, p, hold);
            Running::Artwork(d.into())
        }
        None => Running::Box { from: p, to: p },
    });
}

/// The left button on the view. `maps` are where each artwork is now.
pub(super) fn run(
    ui: &egui::Ui,
    resp: &egui::Response,
    (jobs, state): (&mut Jobs, &mut UiState),
    a: &mut Arrange,
    on: &Shown<'_>,
    maps: &[Map2],
) {
    let (origin, now, m, down) = ui.input(|i| {
        (
            i.pointer.press_origin(),
            i.pointer.latest_pos(),
            i.modifiers,
            i.pointer.primary_down(),
        )
    });
    if resp.drag_started_by(PointerButton::Primary)
        && let Some(q) = origin
    {
        begin(a, state, on, maps, q, m.shift);
    }
    let at = now.map(|q| on.flat.mm(q));
    a.pointer = now.or(a.pointer);
    let units = on.snap.project.units;
    // Alt lets a drag go where the pointer is.
    let catches = state.view2d.snap && !m.alt;
    let still = still(a, on.scene, maps).filter(|_| catches);
    let grid = state.view2d.grid.then(|| on.flat.steps(units).minor);
    let reach = CATCH_REACH * on.flat.mm_per_pt();
    let catcher = (still.as_ref()).and_then(|x| Catcher::new(&on.scene.plane, x, grid, reach));
    match (&mut a.running, at) {
        (Some(Running::Box { to, .. }), Some(p)) => *to = p,
        (Some(Running::Artwork(d)), Some(p)) => {
            d.update(&Pull {
                to: p,
                shift: m.shift,
                step: round_step(on.flat.mm_per_pt(), units),
                units,
                catch: catcher.as_ref(),
            });
            ui.ctx().set_cursor_icon(cursor(d.grip, d.frame.turn));
        }
        _ => {}
    }
    if a.running.is_some() && (a.enter || !down) {
        a.enter = false;
        match a.running.take() {
            Some(Running::Box { from, to }) => {
                let by = Swept {
                    area: area(from, to),
                    touches: to[0] < from[0],
                    add: m.shift,
                };
                state.selection = swept(&state.selection, on.setup, (on.scene, maps), &by);
            }
            Some(Running::Artwork(d)) => land(a, &d, jobs, state, on),
            None => {}
        }
    }
    // The handles, where the frame is now.
    a.marks.clear();
    let ready = state.stage != Stage::Simulate && !a.is_running();
    if let Some(f) = a.frame(on, &state.selection).filter(|_| ready) {
        a.marks = handles(&f, on.flat);
        if let Some(q) = resp.hover_pos() {
            let reach = LINE_REACH * on.flat.mm_per_pt();
            if let Some(g) = a.grip_at(q) {
                ui.ctx().set_cursor_icon(cursor(g, f.turn));
            } else if in_frame(&f, on.flat.mm(q))
                || hit(on.scene, maps, on.flat.mm(q), reach).is_some()
            {
                ui.ctx().set_cursor_icon(CursorIcon::Move);
            }
        }
    }
}

/// The end of a drag: one edit for the worker.
fn land(a: &mut Arrange, d: &Dragging, jobs: &mut Jobs, state: &mut UiState, on: &Shown<'_>) {
    if let Some(f) = d.fields.iter().find(|f| f.bad) {
        let why = tr_args("drag-bad", &[("text", &f.text)]);
        state.entry_error = Some((String::new(), why));
        return;
    }
    if d.drag.is_nothing() {
        return;
    }
    let drag = d.drag.from_origin(on.corner());
    let ids: Vec<&str> = d.frame.ids.iter().map(String::as_str).collect();
    let edit = match ids.first().and_then(|id| half_of(id)) {
        Some((inlay, _)) => move_plug(on.snap, inlay, drag),
        None => act(on.snap, on.setup, &ids, Act::Drag(drag)),
    };
    match edit {
        Ok(Some(e)) => {
            let before = jobs.last_edit();
            jobs.edit(e);
            // A project that is being opened takes no edit.
            if jobs.last_edit() != before {
                a.landed.push(Landed {
                    edit: jobs.last_edit(),
                    sheet: on.setup.to_owned(),
                    ids: d.frame.ids.clone(),
                    drag,
                });
            }
        }
        Ok(None) => {}
        Err(why) => state.entry_error = Some((String::new(), why)),
    }
}

fn area(a: P2, b: P2) -> Box2 {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}

/// What of it is over the picture.
pub(super) fn draw(ui: &egui::Ui, dark: bool, a: &mut Arrange, on: &Shown<'_>, now: &Selection) {
    let p = Palette::get(dark);
    let painter = ui.painter_at(on.flat.rect);
    match a.running.clone() {
        Some(Running::Box { from, to }) => draw_box(&painter, on, from, to),
        Some(Running::Artwork(d)) => {
            let m = Map2::from(&d.drag.affine());
            let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
                .map(|h| on.flat.px(m.apply(d.frame.at(h))));
            let stroke = Stroke::new(1.0, c(brand::CUTTER_ORANGE));
            painter.add(Shape::closed_line(corners.to_vec(), stroke));
            for f in &d.found {
                draw_found(&painter, p, on, f);
            }
            if let Some(q) = a.pointer {
                numbers(ui, p, &d, on, q);
            }
        }
        None => {
            if !a.marks.is_empty()
                && let Some(f) = a.frame(on, now)
            {
                draw_frame(
                    &painter,
                    &f,
                    &a.marks,
                    on.flat,
                    ui.input(|i| i.pointer.hover_pos()),
                );
            }
        }
    }
}

/// The sign and the word for what a drag has caught at.
fn draw_found(painter: &egui::Painter, p: &Palette, on: &Shown<'_>, f: &Found) {
    let o = on.flat.px(f.at);
    let green = c(brand::GREEN);
    let line = Stroke::new(2.0, green);
    if let Some(l) = f.line {
        let ends = l.map(|q| on.flat.px(q));
        painter.extend(Shape::dashed_line(&ends, Stroke::new(1.5, green), 5.0, 4.0));
    }
    let r = 5.5;
    let at = |x: f32, y: f32| o + Vec2::new(x * r, y * r);
    let closed = |q: Vec<Pos2>| {
        painter.add(Shape::closed_line(q, line));
    };
    let cross = |a: f32| {
        painter.line_segment([at(-1.0, -a), at(1.0, a)], line);
        painter.line_segment([at(-a, 1.0), at(a, -1.0)], line);
    };
    // Each has a shape of its own.
    match f.kind {
        Kind::End => closed(vec![
            at(-1.0, -1.0),
            at(1.0, -1.0),
            at(1.0, 1.0),
            at(-1.0, 1.0),
        ]),
        Kind::Middle => closed(vec![at(-1.1, 0.8), at(1.1, 0.8), at(0.0, -1.1)]),
        Kind::Centre => {
            painter.circle_stroke(o, r, line);
        }
        Kind::Crossing => cross(1.0),
        Kind::Grid => cross(0.0),
        Kind::SheetEdge => {
            closed(vec![
                at(-1.0, 0.0),
                at(0.0, -1.0),
                at(1.0, 0.0),
                at(0.0, 1.0),
            ]);
        }
        Kind::SheetCentre => {
            painter.circle_stroke(o, r, line);
            cross(0.0);
        }
        Kind::InLine => {
            painter.circle_filled(o, 3.0, green);
        }
    }
    let font = FontId::proportional(12.0);
    let word = painter.layout_no_wrap(tr(f.kind.label()), font, green);
    let to = o + Vec2::new(10.0, -10.0 - word.size().y);
    let back = Rect::from_min_size(to, word.size()).expand2(Vec2::new(4.0, 2.0));
    painter.rect_filled(back, 3.0, c(p.base).gamma_multiply(0.85));
    painter.galley(to, word, green);
}

fn draw_box(painter: &egui::Painter, on: &Shown<'_>, from: P2, to: P2) {
    let r = Rect::from_two_pos(on.flat.px(from), on.flat.px(to));
    let touches = to[0] < from[0];
    let (colour, word) = if touches {
        (c(brand::GREEN), "box-touches")
    } else {
        (c(brand::BLUE), "box-inside")
    };
    painter.rect_filled(r, 0.0, colour.gamma_multiply(0.12));
    let stroke = Stroke::new(1.5, colour);
    let round = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    // Dashes for the one that touches: the colour is not the only sign.
    if touches {
        painter.extend(Shape::dashed_line(&round, stroke, 6.0, 4.0));
    } else {
        painter.add(Shape::line(round.to_vec(), stroke));
    }
    let at = r.left_top() - Vec2::new(0.0, 4.0);
    painter.text(
        at,
        Align2::LEFT_BOTTOM,
        tr(word),
        FontId::proportional(12.0),
        colour,
    );
}

/// The frame round the selection with its handles.
fn draw_frame(
    painter: &egui::Painter,
    f: &Frame,
    marks: &[(Grip, Pos2)],
    flat: &Flat,
    pointer: Option<Pos2>,
) {
    let orange = c(brand::CUTTER_ORANGE);
    let ink = Stroke::new(1.0, c(brand::INK));
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|h| flat.px(f.at(h)));
    let thin = Stroke::new(1.0, orange.gamma_multiply(0.7));
    painter.extend(Shape::dashed_line(
        &[corners[0], corners[1], corners[2], corners[3], corners[0]],
        thin,
        5.0,
        4.0,
    ));
    let hot = |q: Pos2| pointer.is_some_and(|p| p.distance(q) <= HANDLE_REACH);
    for (g, q) in marks {
        let more = if hot(*q) { 1.5 } else { 0.0 };
        if *g == Grip::Turn {
            let up = [corners[2], corners[3]];
            let from = up[0] + (up[1] - up[0]) * 0.5;
            painter.line_segment([from, *q], thin);
            painter.circle(*q, 5.5 + more, orange, ink);
            continue;
        }
        let r = Rect::from_center_size(*q, Vec2::splat(8.0 + 2.0 * more));
        painter.rect(
            r,
            1.0,
            c(brand::PAPER),
            Stroke::new(1.5, orange),
            egui::StrokeKind::Middle,
        );
    }
}

/// The numbers of a drag, at the pointer.
fn numbers(ui: &egui::Ui, p: &Palette, d: &Dragging, on: &Shown<'_>, q: Pos2) {
    let units = on.snap.project.units;
    egui::Area::new(egui::Id::new("drag_numbers"))
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(q + Vec2::new(18.0, 18.0))
        .constrain_to(on.flat.inner())
        .show(ui.ctx(), |ui| {
            super::group_frame(p).inner_margin(6.0).show(ui, |ui| {
                egui::Grid::new("drag_numbers_grid")
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        for (i, f) in d.fields.iter().enumerate() {
                            number(ui, p, f, i == d.at, units);
                            ui.end_row();
                        }
                    });
            });
        });
}

fn number(
    ui: &mut egui::Ui,
    p: &Palette,
    f: &crate::vm::artwork::drag::Field,
    active: bool,
    units: DisplayUnit,
) {
    let unit = display(f.kind, units).0;
    let typed = !f.text.is_empty();
    let text = if typed {
        f.text.clone()
    } else {
        num_text(f.value, f.kind, units)
    };
    ui.label(RichText::new(tr(f.label)).size(12.0).color(c(p.weak_text)));
    let colour = match (f.bad, typed) {
        (true, _) => c(brand::RED),
        (_, true) => c(brand::CUTTER_ORANGE),
        _ => c(p.text),
    };
    let line = if active {
        c(brand::CUTTER_ORANGE)
    } else {
        c(p.line)
    };
    egui::Frame::new()
        .fill(c(p.base))
        .stroke(Stroke::new(1.0, line))
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.set_min_width(58.0);
            ui.label(RichText::new(text).size(13.0).color(colour));
        });
    let unit = match f.kind {
        FieldKind::Angle => "\u{b0}",
        _ => unit.unwrap_or_default(),
    };
    ui.label(RichText::new(unit).size(12.0).color(c(p.weak_text)));
}
