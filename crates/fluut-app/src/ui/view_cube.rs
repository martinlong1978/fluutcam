// SPDX-License-Identifier: MIT OR Apache-2.0

//! The view cube in the top-right corner of the viewport (issue #20), with
//! the home button beside it. It turns with the camera; a click on a face,
//! an edge or a corner turns the view to look from it, a drag orbits, and
//! Home goes back to the view the viewport fits a Setup with. Two curved
//! arrows under the cube roll the view 90° about the line of sight (#30). The geometry
//! and the views are in [`crate::viewport::cube`]; this draws them with the
//! `egui` painter and runs the input. The cube is a widget above the
//! viewport's own, so its clicks never reach the viewport's picking.

use crate::brand::{self, Palette, c};
use crate::text::{tr, tr_args};
use crate::viewport::Camera;
use crate::viewport::camera::wrap_angle;
use crate::viewport::cube::{CubeView, OVERHANG, Region, face_point, tween, unwrap_yaw, view_for};
use crate::vm::ribbon::Command;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

/// Side of the cube's square, points (so it scales with the UI).
pub const SIDE: f32 = 100.0;
/// Gap between the square and the viewport's top and right edges, points.
const MARGIN: f32 = 8.0;
/// Side of the home button, points.
const HOME: f32 = 22.0;
/// How long a turn to a new view takes, seconds.
const TURN_S: f64 = 0.3;
/// Side of a roll arrow's button, points.
const ARROW: f32 = 24.0;

/// The cube's state between frames.
#[derive(Clone, Debug, Default)]
pub struct CubeState {
    turn: Option<Turn>,
    /// Roll asked for and not yet started, radians (from the roll commands).
    pending_roll: f32,
    /// The font texture's size when the labels were last laid out: their
    /// texture coordinates are scaled by it.
    font_size: [usize; 2],
}

/// A turn of the camera in progress.
#[derive(Clone, Copy, Debug)]
struct Turn {
    from: Camera,
    to: Camera,
    start: f64,
    /// The camera this turn last set; another change stops it.
    last: Camera,
}

/// The square the cube is drawn in, for a viewport `rect`.
#[must_use]
pub fn square(rect: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(rect.right() - MARGIN - SIDE, rect.top() + MARGIN),
        Vec2::splat(SIDE),
    )
}

fn v2(p: Pos2) -> glam::Vec2 {
    glam::Vec2::new(p.x, p.y)
}

fn pos(p: glam::Vec2) -> Pos2 {
    Pos2::new(p.x, p.y)
}

/// The name of a region: a face's label, or the faces that meet at it.
fn name(r: Region) -> String {
    let faces: Vec<String> = r
        .face_list()
        .into_iter()
        .filter_map(Region::label_id)
        .map(tr)
        .collect();
    match faces.as_slice() {
        [a] => a.clone(),
        [a, b] => tr_args("view-cube-edge", &[("a", a), ("b", b)]),
        [a, b, c] => tr_args("view-cube-corner", &[("a", a), ("b", b), ("c", c)]),
        _ => String::new(),
    }
}

/// Starts a turn of the camera to `to`.
fn turn_to(st: &mut CubeState, camera: &Camera, mut to: Camera, now: f64) {
    to.yaw = unwrap_yaw(to.yaw, camera.yaw);
    to.roll = unwrap_yaw(to.roll, camera.roll);
    st.turn = Some(Turn {
        from: *camera,
        to,
        start: now,
        last: *camera,
    });
}

impl CubeState {
    /// Asks for a further roll of `delta` radians, as the roll commands do;
    /// the next frame starts the turn. Several add up.
    pub fn roll_by(&mut self, delta: f32) {
        self.pending_roll += delta;
    }
}

/// Draws and runs the cube over the viewport `rect`. `home` is the view the
/// home button goes to.
pub fn show(
    ui: &mut egui::Ui,
    camera: &mut Camera,
    st: &mut CubeState,
    rect: Rect,
    dark: bool,
    home: Camera,
) -> Option<Command> {
    let sq = square(rect);
    if rect.width() < SIDE + HOME + 3.0 * MARGIN || rect.height() < SIDE + 2.0 * MARGIN {
        return None;
    }
    let now = ui.input(|i| i.time);
    // A turn in progress, unless something else moved the camera.
    if let Some(t) = st.turn.as_mut() {
        if *camera == t.last {
            let f = ((now - t.start) / TURN_S) as f32;
            *camera = tween(&t.from, &t.to, f);
            t.last = *camera;
            if f >= 1.0 {
                st.turn = None;
                camera.roll = wrap_angle(camera.roll);
            } else {
                ui.ctx().request_repaint();
            }
        } else {
            st.turn = None;
        }
    }
    // A roll asked for by a command or an arrow: from where the turn in
    // progress is going, if one is.
    if st.pending_roll != 0.0 {
        let mut to = st.turn.map_or(*camera, |t| t.to);
        to.roll += st.pending_roll;
        st.pending_roll = 0.0;
        turn_to(st, camera, to, now);
        ui.ctx().request_repaint();
    }
    // The cube can stand a little out of its square in some views.
    let hit_rect = sq.expand(SIDE * 0.5 * OVERHANG);
    let resp = ui.interact(hit_rect, ui.id().with("view_cube"), Sense::click_and_drag());
    let label = tr("view-cube-label");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, &label));
    let cube = CubeView::new(camera, v2(sq.center()), SIDE);
    let hover = resp
        .hover_pos()
        .filter(|_| !resp.dragged())
        .and_then(|p| cube.hit(v2(p)));
    if resp.dragged() {
        let d = resp.drag_delta();
        if camera.flat {
            *camera = camera.from_above();
        }
        camera.orbit(d.x, d.y);
        st.turn = None;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if hover.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked()
        && let Some(r) = resp.interact_pointer_pos().and_then(|p| cube.hit(v2(p)))
    {
        // From above the 2D view is there already.
        if camera.flat && r != Region::TOP {
            *camera = camera.from_above();
        }
        if !camera.flat {
            turn_to(st, camera, view_for(r, camera), now);
        }
        ui.ctx().request_repaint();
    }
    paint(ui, st, &cube, rect, hover, Palette::get(dark));
    match hover {
        Some(r) => {
            resp.on_hover_text(name(r));
        }
        None => {
            resp.on_hover_text(tr("view-cube-tip"));
        }
    }
    home_button(ui, camera, st, sq, dark, home, now);
    // The 2D view has no roll.
    if camera.flat {
        return None;
    }
    roll_arrows(ui, sq, rect, dark)
}

/// The two roll arrows under the cube: anticlockwise at the left, clockwise
/// at the right. They show whenever the cube does; a click returns the roll
/// command, which the viewport runs as the ribbon once did.
fn roll_arrows(ui: &mut egui::Ui, sq: Rect, rect: Rect, dark: bool) -> Option<Command> {
    let mut asked = None;
    let top = sq.bottom() + SIDE * 0.5 * OVERHANG + 2.0;
    if top + ARROW + MARGIN > rect.bottom() {
        return None;
    }
    let p = Palette::get(dark);
    let arrows = [
        (
            false,
            "roll-ccw",
            "view-cube-roll-ccw",
            Pos2::new(sq.left() + HOME * 0.5, top),
        ),
        (
            true,
            "roll-cw",
            "view-cube-roll-cw",
            Pos2::new(sq.right() - ARROW - HOME * 0.5, top),
        ),
    ];
    for (clockwise, id, text, at) in arrows {
        let r = Rect::from_min_size(at, Vec2::splat(ARROW));
        let resp = ui.interact(r, ui.id().with(id), Sense::click());
        let label = tr(text);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        let hot = resp.hovered();
        paint_arrow(ui, r, clockwise, hot, p);
        if hot {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            asked = Some(if clockwise {
                Command::RollClockwise
            } else {
                Command::RollAnticlockwise
            });
            ui.ctx().request_repaint();
        }
        resp.on_hover_text(label);
    }
    asked
}

/// A curved arrow in `r`, turning clockwise or not: three quarters of a
/// circle with the head at its end.
fn paint_arrow(ui: &egui::Ui, r: Rect, clockwise: bool, hot: bool, p: &Palette) {
    let painter = ui.painter_at(r.expand(1.0));
    if hot {
        painter.rect_filled(r, 3.0, c(p.raised));
    }
    let ink = c(if hot { brand::CUTTER_ORANGE } else { p.text });
    let m = r.center();
    let radius = ARROW * 0.3;
    let stroke = Stroke::new(1.5, ink);
    // Screen angles, y down: the arc starts at the top and runs three
    // quarters of a turn, to the left (clockwise) or the right.
    let sign = if clockwise { 1.0 } else { -1.0 };
    let start = -std::f32::consts::FRAC_PI_2;
    let at = |a: f32| m + Vec2::new(a.cos(), a.sin()) * radius;
    let points: Vec<Pos2> = (0..=24)
        .map(|k| at(start + sign * std::f32::consts::PI * 1.5 * k as f32 / 24.0))
        .collect();
    let end = *points.last().expect("points");
    painter.add(Shape::line(points, stroke));
    // The head at the end, pointing along the arc's last direction (up).
    let head = 3.5;
    painter.add(Shape::line(
        vec![
            end + Vec2::new(-head, head),
            end,
            end + Vec2::new(head, head),
        ],
        stroke,
    ));
}

/// The fill of a face turned `facing` (0..1) toward the camera.
fn face_fill(p: &Palette, facing: f32) -> Color32 {
    let (dim, lit) = if p.dark {
        (brand::PANEL, brand::LINE)
    } else {
        (brand::LIGHT_LINE, brand::FLUTE_WHITE)
    };
    let t = facing.clamp(0.0, 1.0).sqrt();
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color32::from_rgb(
        mix(dim[0], lit[0]),
        mix(dim[1], lit[1]),
        mix(dim[2], lit[2]),
    )
}

fn paint(
    ui: &egui::Ui,
    st: &mut CubeState,
    cube: &CubeView,
    rect: Rect,
    hover: Option<Region>,
    p: &Palette,
) {
    let painter = ui.painter_at(rect);
    let tiles = cube.tiles();
    let outline = Stroke::new(
        1.0,
        c(if p.dark {
            brand::STOCK_GREY
        } else {
            brand::SLATE
        }),
    );
    // Whole faces first (one polygon each, so no seams between tiles), then
    // the tiles of the region under the pointer, then the labels and the
    // outlines.
    let faces: Vec<(Region, f32, Vec<Pos2>)> = Region::FACES
        .into_iter()
        .map(|f| (f, cube.facing(f)))
        .filter(|(f, _)| tiles.iter().any(|t| t.face == *f))
        .map(|(f, facing)| {
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .into_iter()
                .map(|(u, v)| pos(cube.to_screen(face_point(f, u, v))))
                .collect();
            (f, facing, corners)
        })
        .collect();
    for (_, facing, corners) in &faces {
        painter.add(Shape::convex_polygon(
            corners.clone(),
            face_fill(p, *facing),
            Stroke::NONE,
        ));
    }
    let accent = c(brand::CUTTER_ORANGE);
    for t in tiles.iter().filter(|t| Some(t.region) == hover) {
        let pts: Vec<Pos2> = t.corners.into_iter().map(pos).collect();
        painter.add(Shape::convex_polygon(pts, accent, Stroke::NONE));
    }
    for (face, _, corners) in faces {
        labels(ui, &painter, st, cube, face, p);
        painter.add(Shape::closed_line(corners, outline));
    }
}

/// Draws the label of `face` on it: the text is laid out flat, then its
/// mesh is mapped onto the face, so it turns and foreshortens with it. The
/// text reads upright when the view looks at the face straight on.
fn labels(
    ui: &egui::Ui,
    painter: &egui::Painter,
    st: &mut CubeState,
    cube: &CubeView,
    face: Region,
    p: &Palette,
) {
    let facing = cube.facing(face);
    let fade = ((facing - 0.15) / 0.35).clamp(0.0, 1.0);
    let Some(id) = face.label_id() else {
        return;
    };
    if fade <= 0.0 {
        return;
    }
    let colour = c(p.text).gamma_multiply(fade);
    // Cube units per text point: at most 1.5 wide and 0.5 high of the 2.
    let fit = |size: Vec2| (1.5 / size.x).min(0.5 / size.y);
    // Laid out at the size it shows when looked at straight on, so the
    // glyphs are not scaled down much (the font texture has no mipmaps).
    const TRIAL: f32 = 20.0;
    let trial = painter.layout_no_wrap(tr(id), egui::FontId::proportional(TRIAL), colour);
    if trial.size().x <= 0.0 || trial.size().y <= 0.0 {
        return;
    }
    let points = (TRIAL * fit(trial.size()) * cube.scale()).round().max(6.0);
    let galley = painter.layout_no_wrap(tr(id), egui::FontId::proportional(points), colour);
    let size = galley.size();
    let font_size = ui.ctx().fonts(|f| f.font_image_size());
    if font_size != st.font_size {
        // The texture grew: lay out again next frame with the new size.
        st.font_size = font_size;
        ui.ctx().request_repaint();
    }
    let uv = Vec2::new(1.0 / font_size[0] as f32, 1.0 / font_size[1] as f32);
    let [right, up, _] = view_for(face, &Camera::fit(None)).axes();
    let n = face.dir();
    let k = fit(size);
    let mut mesh = egui::Mesh::default();
    for row in &galley.rows {
        let base = mesh.vertices.len() as u32;
        mesh.indices
            .extend(row.row.visuals.mesh.indices.iter().map(|i| i + base));
        for v in &row.row.visuals.mesh.vertices {
            let at = row.pos.to_vec2() + v.pos.to_vec2();
            let q = n + right * ((at.x - size.x * 0.5) * k) + up * ((size.y * 0.5 - at.y) * k);
            let col = if v.color == Color32::PLACEHOLDER {
                colour
            } else {
                v.color
            };
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pos(cube.to_screen(q)),
                uv: Pos2::new(v.uv.x * uv.x, v.uv.y * uv.y),
                color: col,
            });
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The home button to the left of the cube.
fn home_button(
    ui: &mut egui::Ui,
    camera: &mut Camera,
    st: &mut CubeState,
    sq: Rect,
    dark: bool,
    home: Camera,
    now: f64,
) {
    let r = Rect::from_min_size(
        Pos2::new(sq.left() - HOME - 2.0, sq.top()),
        Vec2::splat(HOME),
    );
    let resp = ui.interact(r, ui.id().with("view_cube_home"), Sense::click());
    let label = tr("view-cube-home");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    let p = Palette::get(dark);
    let painter = ui.painter_at(r.expand(1.0));
    let hot = resp.hovered();
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        painter.rect_filled(r, 3.0, c(p.raised));
    }
    let ink = c(if hot { brand::CUTTER_ORANGE } else { p.text });
    // A small house: roof and walls with a door.
    let m = r.center();
    let s = HOME / 22.0;
    let at = |x: f32, y: f32| m + Vec2::new(x, y) * s;
    let stroke = Stroke::new(1.5 * s, ink);
    painter.add(Shape::line(
        vec![at(-7.0, -0.5), at(0.0, -7.0), at(7.0, -0.5)],
        stroke,
    ));
    painter.add(Shape::line(
        vec![at(-4.5, -2.5), at(-4.5, 6.0), at(4.5, 6.0), at(4.5, -2.5)],
        stroke,
    ));
    painter.rect_filled(Rect::from_min_max(at(-1.5, 1.5), at(1.5, 6.0)), 0.0, ink);
    if resp.clicked() {
        turn_to(st, camera, home, now);
        ui.ctx().request_repaint();
    }
    resp.on_hover_text(tr("view-cube-home-tip"));
}
