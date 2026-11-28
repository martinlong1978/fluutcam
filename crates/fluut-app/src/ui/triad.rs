// SPDX-License-Identifier: MIT OR Apache-2.0

//! The axis triad at the origin of the work frame W, drawn by `egui` over
//! the viewport (D13 §6). The tip of each axis has its name, X, Y or Z, in
//! the colour of the axis on a backdrop, so it reads in both themes and at
//! any zoom (#19).

use crate::brand::{self, Palette, Rgb, c};
use crate::scene::SetupScene;
use crate::viewport::Camera;
use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};

/// How far past the tip of an axis its name sits, points.
const LABEL_GAP: f32 = 11.0;

/// One axis of the triad on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub from: Pos2,
    pub to: Pos2,
    pub colour: Rgb,
    pub label: String,
    /// The centre of the label.
    pub label_at: Pos2,
}

/// The triad as last drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Triad {
    pub origin: Option<Pos2>,
    pub arms: Vec<Arm>,
}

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

impl Triad {
    /// The triad of W's axes, `len` mm long, seen by `camera` in `rect`.
    pub fn new(camera: &Camera, rect: Rect, len: f32) -> Triad {
        let size = glam::Vec2::new(rect.width(), rect.height());
        let px = |v: glam::Vec3| {
            camera
                .project(v, size)
                .map(|q| rect.min + Vec2::new(q.x, q.y))
        };
        let Some(o) = px(glam::Vec3::ZERO) else {
            return Triad::default();
        };
        let arms = AXES
            .iter()
            .filter_map(|(axis, colour, name)| {
                let to = px(*axis * len)?;
                Some(Arm {
                    from: o,
                    to,
                    colour: *colour,
                    label: (*name).to_owned(),
                    label_at: label_at(o, to),
                })
            })
            .collect();
        Triad {
            origin: Some(o),
            arms,
        }
    }

    pub fn draw(&self, painter: &egui::Painter, p: &Palette) {
        let Some(o) = self.origin else {
            return;
        };
        for a in &self.arms {
            painter.line_segment([a.from, a.to], Stroke::new(2.5, c(a.colour)));
        }
        painter.circle(o, 4.0, c(brand::PAPER), Stroke::new(1.5, c(brand::INK)));
        for a in &self.arms {
            label(painter, a.label_at, &a.label, text_colour(a.colour, p), p);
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

/// Text centred on `at`, on a backdrop of the theme's base colour.
fn label(painter: &egui::Painter, at: Pos2, text: &str, colour: egui::Color32, p: &Palette) {
    let font = egui::FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font, colour);
    let rect = Align2::CENTER_CENTER.anchor_size(at, galley.size());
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
        let t = Triad::new(&cam, rect(), 20.0);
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

    #[test]
    fn the_labels_keep_their_distance_at_any_zoom() {
        let mut cam = Camera::fit(None);
        let near = Triad::new(&cam, rect(), 20.0);
        cam.zoom(-20.0);
        let far = Triad::new(&cam, rect(), 20.0);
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
    fn names_are_darker_on_the_light_theme() {
        let dark = text_colour(brand::GREEN, &brand::DARK);
        let light = text_colour(brand::GREEN, &brand::LIGHT);
        assert_eq!(dark, c(brand::GREEN));
        assert!(light.g() < dark.g());
    }
}
