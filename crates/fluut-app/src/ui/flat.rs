// SPDX-License-Identifier: MIT OR Apache-2.0

//! The 2D view of a Sheet (D19 §5.1): what the widget layer draws of it round
//! the picture of the renderer, and its switches.
//!
//! The picture is clear where nothing is drawn. The sheet and its grid are
//! under it, so they never cover a line; what marks artwork past the edge,
//! the work zero and the rulers are over it.

use super::UiState;
use super::ribbon::{run_view, vm_for};
use crate::brand::{self, Palette, c};
use crate::jobs::Jobs;
use crate::plane::{Box2, Map2, P2, Plane, hatch};
use crate::text::tr;
use crate::viewport::Camera;
use crate::vm::ribbon::Command;
use crate::vm::view2d::{Steps, marks};
use eframe::egui::{self, Align2, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use fluut_model::project::DisplayUnit;

/// Free room round the sheet when all of it shows, points.
pub(super) const ROOM: f32 = 48.0;
/// From the corner of the viewport to the switches, points.
const MARGIN: f32 = 10.0;
/// What the texts at the bottom leave free for the switches, points.
pub(super) const SWITCH_ROOM: f32 = 250.0;
/// The rulers: the height of the one at the top, and the width of the one at
/// the left, points.
const RULERS: Vec2 = Vec2::new(38.0, 20.0);
/// Between the lines of the hatch, points.
const HATCH: f64 = 9.0;

/// The flat view in the viewport `rect`.
#[derive(Copy, Clone, Debug)]
pub(super) struct Flat {
    pub camera: Camera,
    pub rect: Rect,
}

impl Flat {
    /// Where the place `p` of the frame of the scene is on the screen.
    pub fn px(&self, p: P2) -> Pos2 {
        let size = glam::Vec2::new(self.rect.width(), self.rect.height());
        let p = glam::Vec3::new(p[0] as f32, p[1] as f32, 0.0);
        let q = self.camera.project(p, size).unwrap_or_default();
        self.rect.min + Vec2::new(q.x, q.y)
    }

    /// The place under the point `q` of the screen.
    pub fn mm(&self, q: Pos2) -> P2 {
        let size = glam::Vec2::new(self.rect.width(), self.rect.height());
        let q = q - self.rect.min;
        self.camera.plane(glam::Vec2::new(q.x, q.y), size)
    }

    /// How much a point of the screen is, mm.
    pub fn mm_per_pt(&self) -> f64 {
        f64::from(self.camera.mm_per_px(self.rect.height()))
    }

    fn box_px(&self, b: Box2) -> Rect {
        Rect::from_two_pos(self.px([b[0], b[1]]), self.px([b[2], b[3]]))
    }

    /// The viewport without the rulers.
    pub fn inner(&self) -> Rect {
        Rect::from_min_max(self.rect.min + RULERS, self.rect.max)
    }

    pub fn steps(&self, unit: DisplayUnit) -> Steps {
        Steps::new(self.mm_per_pt(), unit)
    }

    /// The machine table, the sheet on it and its grid: under the picture.
    pub fn under(&self, painter: &Painter, p: &Palette, sheet: Option<Box2>, grid: Option<Steps>) {
        let (table, top) = if p.dark {
            (p.base, p.raised)
        } else {
            (p.raised, p.base)
        };
        painter.rect_filled(self.rect, 0.0, c(table));
        let Some(b) = sheet else {
            return;
        };
        let on = self.box_px(b);
        painter.rect_filled(on, 0.0, c(top));
        let Some(steps) = grid else {
            return;
        };
        let seen = on.intersect(self.rect);
        if !seen.is_positive() {
            return;
        }
        let (a, z) = (self.mm(seen.left_bottom()), self.mm(seen.right_top()));
        let line = c(if p.dark {
            brand::STOCK_GREY
        } else {
            brand::SLATE
        });
        let (faint, clear) = (line.gamma_multiply(0.14), line.gamma_multiply(0.34));
        // The lines count from the front left corner, as the rulers do.
        for (step, colour) in [(steps.minor, faint), (steps.major, clear)] {
            let stroke = Stroke::new(1.0, colour);
            for (_, x) in marks(a[0] - b[0], z[0] - b[0], step) {
                painter.vline(self.px([b[0] + x, 0.0]).x, seen.y_range(), stroke);
            }
            for (_, y) in marks(a[1] - b[1], z[1] - b[1], step) {
                painter.hline(seen.x_range(), self.px([0.0, b[1] + y]).y, stroke);
            }
        }
    }

    /// The edge of the sheet, and a hatch on what is past it.
    pub fn over(&self, painter: &Painter, p: &Palette, sheet: Option<Box2>, shapes: &[Vec<P2>]) {
        let Some(b) = sheet else {
            return;
        };
        let red = c(brand::RED);
        for shape in shapes {
            let lines = hatch(shape, b, HATCH * self.mm_per_pt());
            if lines.is_empty() {
                continue;
            }
            for [from, to] in lines {
                let stroke = Stroke::new(1.0, red.gamma_multiply(0.8));
                painter.line_segment([self.px(from), self.px(to)], stroke);
            }
            let round: Vec<Pos2> = shape.iter().map(|q| self.px(*q)).collect();
            painter.add(Shape::closed_line(round, Stroke::new(1.5, red)));
        }
        let edge = c(if p.dark { brand::PAPER } else { brand::INK });
        let stroke = Stroke::new(1.5, edge);
        painter.rect_stroke(self.box_px(b), 0.0, stroke, egui::StrokeKind::Middle);
    }

    /// The rulers at the top and at the left, in the unit of the project from
    /// the front left corner of the sheet, with a mark at the pointer.
    pub fn rulers(
        &self,
        painter: &Painter,
        p: &Palette,
        sheet: Option<Box2>,
        unit: DisplayUnit,
        pointer: Option<Pos2>,
    ) {
        let (r, inner) = (self.rect, self.inner());
        let top = Rect::from_min_max(r.min, Pos2::new(r.right(), inner.top()));
        let left = Rect::from_min_max(r.min, Pos2::new(inner.left(), r.bottom()));
        let zero = sheet.map_or([0.0; 2], |b| [b[0], b[1]]);
        let steps = self.steps(unit);
        let (a, z) = (self.mm(inner.left_bottom()), self.mm(inner.right_top()));
        let ink = c(p.weak_text);
        let font = FontId::proportional(10.0);
        let is_major = |v: f64| {
            let k = v / steps.major;
            (k - k.round()).abs() < 1e-6
        };
        for (side, axis) in [(top, 0), (left, 1)] {
            painter.rect_filled(side, 0.0, c(p.panel));
            let clip = painter.with_clip_rect(side);
            for (_, v) in marks(a[axis] - zero[axis], z[axis] - zero[axis], steps.minor) {
                let mut at = [0.0; 2];
                at[axis] = zero[axis] + v;
                let at = self.px(at);
                let long = if is_major(v) { 7.0 } else { 3.0 };
                let stroke = Stroke::new(1.0, ink);
                let text = || ruler_text(v / unit.mm());
                if axis == 0 {
                    clip.vline(at.x, side.bottom() - long..=side.bottom(), stroke);
                    if is_major(v) {
                        let to = Pos2::new(at.x + 3.0, side.top() + 2.0);
                        clip.text(to, Align2::LEFT_TOP, text(), font.clone(), ink);
                    }
                } else {
                    clip.hline(side.right() - long..=side.right(), at.y, stroke);
                    if is_major(v) {
                        let to = Pos2::new(side.right() - 8.0, at.y);
                        clip.text(to, Align2::RIGHT_CENTER, text(), font.clone(), ink);
                    }
                }
            }
        }
        if let Some(q) = pointer.filter(|q| inner.contains(*q)) {
            let mark = Stroke::new(1.5, c(brand::CUTTER_ORANGE));
            painter.vline(q.x, top.y_range(), mark);
            painter.hline(left.x_range(), q.y, mark);
        }
        // The corner says which unit the numbers have.
        let corner = Rect::from_min_max(r.min, inner.min);
        painter.rect_filled(corner, 0.0, c(p.panel));
        let unit = tr(match unit {
            DisplayUnit::Mm => "ruler-mm",
            DisplayUnit::Inch => "ruler-inch",
        });
        painter.text(corner.center(), Align2::CENTER_CENTER, unit, font, ink);
        let line = Stroke::new(1.0, c(p.line));
        painter.hline(r.x_range(), inner.top(), line);
        painter.vline(inner.left(), r.y_range(), line);
    }
}

/// A number of a ruler: as short as it can be.
fn ruler_text(v: f64) -> String {
    let text = format!("{:.6}", if v.abs() < 5e-7 { 0.0 } else { v });
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The shapes of the artwork that `plane` holds, each where `maps` puts it, for
/// [`Flat::over`].
pub(super) fn shapes(plane: &Plane, maps: &[Map2]) -> Vec<Vec<P2>> {
    (plane.pieces.iter().zip(maps))
        .map(|(p, m)| p.hull.iter().map(|q| m.apply(*q)).collect())
        .collect()
}

/// The sign of the work zero on a sheet: a circle with two dark quarters.
pub(super) fn zero_sign(painter: &Painter, o: Pos2) {
    const R: f32 = 8.0;
    let ink = c(brand::INK);
    painter.circle(o, R, c(brand::PAPER), Stroke::new(1.5, ink));
    for start in [0.0, std::f32::consts::PI] {
        let mut quarter = vec![o];
        quarter.extend((0..=8).map(|k| {
            let a = start + std::f32::consts::FRAC_PI_2 * k as f32 / 8.0;
            o + Vec2::angled(a) * R
        }));
        painter.add(Shape::convex_polygon(quarter, ink, Stroke::NONE));
    }
}

/// The switches at the bottom right of the viewport of a Sheet: 2D or 3D, and
/// what the 2D view shows.
pub(super) fn switch(ui: &mut egui::Ui, jobs: &Jobs, state: &mut UiState, rect: Rect) {
    let p = *Palette::get(state.dark);
    let vm = vm_for(jobs, state, &state.selection);
    let item = vm.item(Command::FlatView);
    let mut asked = None;
    let text = |t: String| egui::RichText::new(t).color(c(p.text));
    egui::Area::new(egui::Id::new("view_switch"))
        .order(egui::Order::Middle)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(rect.right_bottom() - Vec2::splat(MARGIN))
        .constrain_to(rect)
        .show(ui.ctx(), |ui| {
            super::group_frame(&p).inner_margin(3.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (flat, name) in [(true, "view-2d"), (false, "view-3d")] {
                        let on = item.checked == flat;
                        let r = ui.add(egui::Button::selectable(on, text(tr(name))));
                        if r.on_hover_text(&item.tooltip).clicked() && !on {
                            asked = Some(Command::FlatView);
                        }
                    }
                    if !item.checked {
                        return;
                    }
                    for x in SWITCHES.map(|x| vm.item(x)) {
                        let mut on = x.checked;
                        let r = ui.add(egui::Checkbox::new(&mut on, text(x.label)));
                        if r.on_hover_text(&x.tooltip).clicked() {
                            asked = Some(x.command);
                        }
                    }
                });
            });
        });
    if let Some(c) = asked {
        run_view(c, &vm, state);
    }
}

/// What the 2D view can show or not.
const SWITCHES: [Command; 2] = [Command::Grid, Command::Snap];
