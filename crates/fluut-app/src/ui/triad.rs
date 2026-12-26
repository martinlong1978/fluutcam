// SPDX-License-Identifier: MIT OR Apache-2.0

//! The axis triad at the origin of the work frame W, drawn by `egui` over
//! the viewport (D13 §6). The tip of each axis has its name, X, Y or Z, in
//! the colour of the axis on a backdrop, so it reads in both themes and at
//! any zoom (#19).
//!
//! While a direction of a Setup is picked (#18), the triad shows the axes
//! of the model instead, both ways: a solid arm for +X, +Y and +Z and a
//! dashed one for -X, -Y and -Z, each with its name. A click on an arm, or
//! on its name, picks that direction, as choosing it in the dropdown does.
//! The arm under the pointer is drawn thicker and names the direction in
//! full.

use crate::brand::{self, Palette, Rgb, c};
use crate::scene::SetupScene;
use crate::text::tr_args;
use crate::viewport::Camera;
use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use fluut_model::project::AxisDir;

/// How far past the tip of an axis its name sits, points.
const LABEL_GAP: f32 = 11.0;
/// From the origin to the middle of its mark, in the order of preference.
const MARK_PLACES: [Vec2; 4] = [
    Vec2::new(-40.0, 18.0),
    Vec2::new(40.0, 18.0),
    Vec2::new(-40.0, -18.0),
    Vec2::new(40.0, -18.0),
];
/// How far an axis and its name must stay from the middle of the mark.
const MARK_CLEAR: f32 = 38.0;
/// How near an arm the pointer must be to pick it, points.
const HIT_RADIUS: f32 = 7.0;
/// Near the origin every arm is near: no arm is picked there, points.
const ORIGIN_DEAD: f32 = 8.0;
/// Half the size of the target of a name, points.
const LABEL_HIT: Vec2 = Vec2::new(12.0, 10.0);

/// One axis of the triad on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub from: Pos2,
    pub to: Pos2,
    pub colour: Rgb,
    pub label: String,
    /// The centre of the label.
    pub label_at: Pos2,
    /// While a direction is picked: the direction of the model the arm
    /// shows, which a click on it picks.
    pub pick: Option<AxisDir>,
}

/// The triad as last drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Triad {
    pub origin: Option<Pos2>,
    pub arms: Vec<Arm>,
    /// The arm under the pointer, while a direction is picked.
    pub hover: Option<AxisDir>,
    /// What the zero lies on, beside the origin: `Z0 top` on a Sheet. From
    /// above, a zero on the table looks the same as one on the top.
    pub mark: Option<String>,
    /// Seen straight from above, in the 2D view: Z points at the user, so it
    /// has no arm, and the origin has the sign of a work zero.
    pub flat: bool,
}

/// The model axes in W when W is the model frame.
pub const MODEL_FRAME: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The X, Y and Z axes with their colours.
const AXES: [(glam::Vec3, Rgb, &str); 3] = [
    (glam::Vec3::X, brand::RED, "X"),
    (glam::Vec3::Y, brand::GREEN, "Y"),
    (glam::Vec3::Z, brand::BLUE, "Z"),
];

/// The length of the arms in W, mm: a part of the size of the scene.
pub fn arm_length(scene: Option<&SetupScene>) -> f32 {
    scene.and_then(|s| s.bounds).map_or(10.0, |b| {
        ((b.max[0] - b.min[0]).max(b.max[1] - b.min[1]) * 0.12).max(1.0)
    })
}

/// Where the label of an arm from `from` to `to` goes: past the tip, along
/// the arm on the screen; up and right of the tip when the arm points at
/// the eye.
fn label_at(from: Pos2, to: Pos2) -> Pos2 {
    let d = to - from;
    if d.length() < 1.0 {
        to + Vec2::new(LABEL_GAP, -LABEL_GAP) * std::f32::consts::FRAC_1_SQRT_2
    } else {
        to + d.normalized() * LABEL_GAP
    }
}

/// The direction of the model along axis `i` (0 X, 1 Y, 2 Z), `+` or `-`.
fn axis_dir(i: usize, positive: bool) -> AxisDir {
    match (i, positive) {
        (0, true) => AxisDir::PosX,
        (0, false) => AxisDir::NegX,
        (1, true) => AxisDir::PosY,
        (1, false) => AxisDir::NegY,
        (2, true) => AxisDir::PosZ,
        _ => AxisDir::NegZ,
    }
}

fn is_negative(d: AxisDir) -> bool {
    matches!(d, AxisDir::NegX | AxisDir::NegY | AxisDir::NegZ)
}

/// The distance from `q` to the segment `a`–`b`.
fn to_segment(q: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() < 1e-6 {
        0.0
    } else {
        ((q - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    };
    (a + ab * t).distance(q)
}

impl Triad {
    /// The triad `len` mm long, seen by `camera` in `rect`: the axes of W,
    /// or with `model` (the directions in W of the model's +X, +Y, +Z) the
    /// six directions of the model that a direction pick takes.
    pub fn new(camera: &Camera, rect: Rect, len: f32, model: Option<[[f32; 3]; 3]>) -> Triad {
        let size = glam::Vec2::new(rect.width(), rect.height());
        let px = |v: glam::Vec3| {
            camera
                .project(v, size)
                .map(|q| rect.min + Vec2::new(q.x, q.y))
        };
        let Some(o) = px(glam::Vec3::ZERO) else {
            return Triad::default();
        };
        let arm = |w: glam::Vec3, colour: Rgb, label: String, pick: Option<AxisDir>| {
            let to = px(w * len)?;
            Some(Arm {
                from: o,
                to,
                colour,
                label,
                label_at: label_at(o, to),
                pick,
            })
        };
        let arms = match model {
            None => AXES
                .iter()
                .take(if camera.flat { 2 } else { 3 })
                .filter_map(|(axis, colour, name)| arm(*axis, *colour, (*name).to_owned(), None))
                .collect(),
            Some(m) => AXES
                .iter()
                .enumerate()
                .flat_map(|(i, (_, colour, _))| {
                    let w = glam::Vec3::from(m[i]);
                    [true, false].map(|positive| {
                        let d = axis_dir(i, positive);
                        let w = if positive { w } else { -w };
                        arm(w, *colour, d.as_str().to_owned(), Some(d))
                    })
                })
                .flatten()
                .collect(),
        };
        Triad {
            origin: Some(o),
            arms,
            hover: None,
            mark: None,
            flat: camera.flat && model.is_none(),
        }
    }

    /// The direction a click at `q` picks: the nearest arm or name within
    /// reach, away from the origin.
    pub fn hit(&self, q: Pos2) -> Option<AxisDir> {
        let o = self.origin?;
        if o.distance(q) < ORIGIN_DEAD {
            return None;
        }
        self.arms
            .iter()
            .filter_map(|a| {
                let on_name = Rect::from_center_size(a.label_at, LABEL_HIT * 2.0).contains(q);
                let d = if on_name {
                    0.0
                } else {
                    to_segment(q, a.from, a.to)
                };
                (d <= HIT_RADIUS).then_some((d, a.pick?))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, d)| d)
    }

    /// The middle of the mark: the first place beside the origin `o` that no
    /// axis or name covers, else the one with the most room.
    fn mark_at(&self, o: Pos2) -> Pos2 {
        let room = |at: &Pos2| {
            let far = |a: &Arm| to_segment(*at, a.from + (a.label_at - a.from) * 0.3, a.label_at);
            self.arms.iter().map(far).fold(f32::INFINITY, f32::min)
        };
        let places = MARK_PLACES.map(|d| o + d);
        (places.iter().find(|at| room(at) >= MARK_CLEAR))
            .or_else(|| (places.iter()).max_by(|a, b| room(a).total_cmp(&room(b))))
            .copied()
            .unwrap_or(o)
    }

    pub fn draw(&self, painter: &egui::Painter, p: &Palette) {
        let Some(o) = self.origin else {
            return;
        };
        for a in &self.arms {
            let hovered = a.pick.is_some() && a.pick == self.hover;
            let stroke = Stroke::new(if hovered { 4.5 } else { 2.5 }, c(a.colour));
            if a.pick.is_some_and(is_negative) {
                painter.extend(egui::Shape::dashed_line(&[a.from, a.to], stroke, 5.0, 4.0));
            } else {
                painter.line_segment([a.from, a.to], stroke);
            }
        }
        if self.flat {
            super::flat::zero_sign(painter, o);
        } else {
            painter.circle(o, 4.0, c(brand::PAPER), Stroke::new(1.5, c(brand::INK)));
        }
        let hovered = |a: &&Arm| a.pick.is_some() && a.pick == self.hover;
        for a in self.arms.iter().filter(|a| !hovered(a)) {
            let colour = text_colour(a.colour, p);
            label(
                painter,
                a.label_at,
                Align2::CENTER_CENTER,
                &a.label,
                colour,
                p,
            );
        }
        if let Some(mark) = &self.mark {
            let ink = c(p.text);
            label(
                painter,
                self.mark_at(o),
                Align2::CENTER_CENTER,
                mark,
                ink,
                p,
            );
        }
        // The arm under the pointer names its direction in full, as the
        // dropdown does, beyond its tip and on top of the other names.
        if let Some((a, d)) = self.arms.iter().find(hovered).zip(self.hover) {
            let text = tr_args("orientation-axis", &[("axis", d.as_str())]);
            let along = (a.label_at - a.to) / LABEL_GAP;
            let side = if along.x >= 0.0 {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            };
            let colour = text_colour(a.colour, p);
            label(painter, a.to + along * 4.0, side, &text, colour, p);
        }
    }
}

/// The colour of an axis name: the axis colour, darker on a light theme so
/// that it reads on the light backdrop.
pub fn text_colour(axis: Rgb, p: &Palette) -> egui::Color32 {
    if p.dark {
        c(axis)
    } else {
        c(axis).lerp_to_gamma(c(brand::INK), 0.45)
    }
}

/// Text placed at `at` by `align`, on a backdrop of the theme's base
/// colour.
fn label(
    painter: &egui::Painter,
    at: Pos2,
    align: Align2,
    text: &str,
    colour: egui::Color32,
    p: &Palette,
) {
    let font = egui::FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font, colour);
    let rect = align.anchor_size(at, galley.size());
    painter.rect_filled(
        rect.expand2(Vec2::new(3.0, 1.0)),
        egui::CornerRadius::same(3),
        c(p.base).gamma_multiply(0.8),
    );
    painter.galley(rect.min, galley, colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 600.0))
    }

    #[test]
    fn each_axis_has_its_name_past_its_tip() {
        let cam = Camera::fit(None);
        let t = Triad::new(&cam, rect(), 20.0, None);
        let names: Vec<&str> = t.arms.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(names, ["X", "Y", "Z"]);
        let o = t.origin.unwrap();
        for a in &t.arms {
            assert_eq!(a.from, o);
            // Past the tip, on the line from the origin.
            let along = (a.to - o).normalized();
            let past = a.label_at - a.to;
            assert!((past.length() - LABEL_GAP).abs() < 1e-3, "{a:?}");
            assert!(past.normalized().dot(along) > 0.999, "{a:?}");
            assert!(rect().contains(a.label_at));
        }
    }

    /// The mark of the zero covers no name of an axis, from any side.
    #[test]
    fn the_mark_keeps_clear_of_the_names_from_every_side() {
        let mut cam = Camera::fit(None);
        for step in 0..72 {
            let t = Triad::new(&cam, rect(), 20.0, None);
            let at = t.mark_at(t.origin.unwrap());
            // Half of `Z0 table` and of the name of an axis.
            let mark = Rect::from_center_size(at, Vec2::new(60.0, 20.0));
            for a in &t.arms {
                let name = Rect::from_center_size(a.label_at, Vec2::new(12.0, 16.0));
                assert!(!mark.intersects(name), "step {step}: {} covered", a.label);
            }
            cam.orbit(13.0, 0.0);
        }
    }

    #[test]
    fn the_labels_keep_their_distance_at_any_zoom() {
        let mut cam = Camera::fit(None);
        let near = Triad::new(&cam, rect(), 20.0, None);
        cam.zoom(-20.0);
        let far = Triad::new(&cam, rect(), 20.0, None);
        for (a, b) in near.arms.iter().zip(&far.arms) {
            assert!((a.to - a.from).length() > (b.to - b.from).length());
            assert!(((a.label_at - a.to).length() - (b.label_at - b.to).length()).abs() < 1e-3);
        }
    }

    #[test]
    fn an_axis_pointing_at_the_eye_has_its_label_beside_the_tip() {
        let o = Pos2::new(10.0, 10.0);
        let at = label_at(o, o);
        assert!(((at - o).length() - LABEL_GAP).abs() < 1e-3);
    }

    #[test]
    fn a_direction_pick_shows_the_model_axes_both_ways() {
        let cam = Camera::fit(None);
        // The model turned: its +X is W's +Y, its +Y W's -X.
        let turned = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let t = Triad::new(&cam, rect(), 20.0, Some(turned));
        let names: Vec<&str> = t.arms.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(names, ["+X", "-X", "+Y", "-Y", "+Z", "-Z"]);
        let w = Triad::new(&cam, rect(), 20.0, None);
        // The model's +X arm is where W's Y arm is, in the X colour.
        let x = &t.arms[0];
        assert_eq!(x.pick, Some(AxisDir::PosX));
        assert_eq!(x.colour, brand::RED);
        assert!(x.to.distance(w.arms[1].to) < 1e-3);
        // -X points the other way from the origin.
        let o = t.origin.unwrap();
        assert!((t.arms[1].to - o).dot(x.to - o) < 0.0);
    }

    #[test]
    fn a_click_on_an_arm_or_its_name_picks_its_direction() {
        let cam = Camera::fit(None);
        let t = Triad::new(&cam, rect(), 20.0, Some(MODEL_FRAME));
        for a in &t.arms {
            let d = a.pick.unwrap();
            let mid = a.from + (a.to - a.from) * 0.75;
            assert_eq!(t.hit(mid), Some(d), "{a:?}");
            assert_eq!(t.hit(a.label_at), Some(d), "{a:?}");
        }
        // Not at the origin, and not far from every arm.
        assert_eq!(t.hit(t.origin.unwrap()), None);
        assert_eq!(t.hit(rect().left_top()), None);
        // W's triad picks nothing.
        let w = Triad::new(&cam, rect(), 20.0, None);
        assert_eq!(w.hit(w.arms[0].label_at), None);
    }

    #[test]
    fn names_are_darker_on_the_light_theme() {
        let dark = text_colour(brand::GREEN, &brand::DARK);
        let light = text_colour(brand::GREEN, &brand::LIGHT);
        assert_eq!(dark, c(brand::GREEN));
        assert!(light.g() < dark.g());
    }
}
