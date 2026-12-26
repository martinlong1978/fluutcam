// SPDX-License-Identifier: MIT OR Apache-2.0

//! Orbit camera: yaw and pitch about a target, Z up (CAM convention). It can
//! be flat too (D19 §5.1): straight from above, without perspective.
//! Promoted from the S4 spike (`spikes/s4-common`).

use crate::scene::Bounds;
use glam::{Mat4, Vec2, Vec3, Vec4Swizzles};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// The turn of one roll command (the view cube's roll arrows), radians.
pub const ROLL_STEP: f32 = std::f32::consts::FRAC_PI_2;

/// Radians of orbit per pixel of drag.
const ORBIT_PER_PX: f32 = 0.008;

/// `a` moved by whole turns into -π..=π.
#[must_use]
pub fn wrap_angle(a: f32) -> f32 {
    let w = a - TAU * ((a + PI) / TAU).floor();
    if w <= -PI { w + TAU } else { w }
}

/// Orbit camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    /// Angle about Z, radians.
    pub yaw: f32,
    /// Angle above the XY plane, radians. Orbiting carries it past straight
    /// up and down, so the camera can go over the top and turn upside down;
    /// [`Camera::orbit`] keeps it within -π..=π.
    pub pitch: f32,
    /// Distance from target to eye, mm.
    pub distance: f32,
    /// Vertical field of view, radians.
    pub fov_y: f32,
    /// Turn of the view about the line of sight, radians: the model appears
    /// turned this far counterclockwise on the screen (#30). It stays through
    /// orbit, pan and zoom; Home clears it. [`Camera::rolled`] keeps it
    /// within -π..=π.
    pub roll: f32,
    /// The 2D view: straight down, X to the right and Y up, every depth in
    /// one size. The angles are kept, for the way back to 3D. What lies at
    /// the target has the same size in both.
    pub flat: bool,
}

/// How far above and below the target the flat view sees, mm.
const FLAT_DEPTH: f32 = 5000.0;

impl Camera {
    /// A camera that frames the box `min..max` from above at an angle.
    #[must_use]
    pub fn framing(min: Vec3, max: Vec3) -> Self {
        let radius = ((max - min).length() * 0.5).max(1.0);
        let fov_y = 35f32.to_radians();
        Self {
            target: (min + max) * 0.5,
            yaw: -0.6,
            pitch: 0.75,
            distance: radius / (fov_y * 0.5).sin() * 0.85,
            fov_y,
            roll: 0.0,
            flat: false,
        }
    }

    /// The flat view that shows all of `b` in a viewport of `size` points,
    /// with `room` points free on every side.
    #[must_use]
    pub fn fit_flat(b: Option<&Bounds>, size: Vec2, room: f32) -> Self {
        let whole = Self::fit(b);
        let extent = b.filter(|b| !b.is_empty()).map_or(Vec2::splat(100.0), |b| {
            Vec2::new(b.max[0] - b.min[0], b.max[1] - b.min[1])
        });
        let free = (size - 2.0 * room).max(Vec2::splat(1.0));
        let per_px = (extent / free).max_element().max(1e-3);
        let height = per_px * size.y.max(1.0);
        Self {
            distance: height * 0.5 / (whole.fov_y * 0.5).tan(),
            flat: true,
            ..whole
        }
    }

    /// The same view in 3D, straight from above: where a turn out of the flat
    /// view starts.
    #[must_use]
    pub fn from_above(&self) -> Self {
        Self {
            yaw: -FRAC_PI_2,
            pitch: FRAC_PI_2,
            roll: 0.0,
            flat: false,
            ..*self
        }
    }

    /// How much one pixel is at the depth of the target, mm, in a viewport
    /// `height` pixels tall. In the flat view it is so at every depth.
    #[must_use]
    pub fn mm_per_px(&self, height: f32) -> f32 {
        2.0 * self.distance * (self.fov_y * 0.5).tan() / height.max(1.0)
    }

    /// The place in the plane of the sheet under pixel `pos` of the flat view.
    #[must_use]
    pub fn plane(&self, pos: Vec2, size: Vec2) -> [f64; 2] {
        let per_px = f64::from(self.mm_per_px(size.y));
        let by = pos - size * 0.5;
        [
            f64::from(self.target.x) + f64::from(by.x) * per_px,
            f64::from(self.target.y) - f64::from(by.y) * per_px,
        ]
    }

    /// A camera that frames `b`, or a 100 mm box at the origin when `b` is
    /// empty.
    #[must_use]
    pub fn fit(b: Option<&Bounds>) -> Self {
        match b.filter(|b| !b.is_empty()) {
            Some(b) => Self::framing(Vec3::from(b.min), Vec3::from(b.max)),
            None => Self::framing(Vec3::splat(-50.0), Vec3::splat(50.0)),
        }
    }

    /// Eye position.
    #[must_use]
    pub fn eye(&self) -> Vec3 {
        if self.flat {
            return self.target + Vec3::Z * self.distance;
        }
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + self.distance * Vec3::new(cp * cy, cp * sy, sp)
    }

    /// The camera's axes in the model: right and up on the screen, and back
    /// toward the eye. Up is the camera's own, so a view straight down or up
    /// (pitch ±90°, as the view cube's Top and Bottom) is defined too. A roll
    /// turns right and up about back.
    #[must_use]
    pub fn axes(&self) -> [Vec3; 3] {
        if self.flat {
            return [Vec3::X, Vec3::Y, Vec3::Z];
        }
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let back = Vec3::new(cp * cy, cp * sy, sp);
        let up = Vec3::new(-sp * cy, -sp * sy, cp);
        let right = up.cross(back);
        let (sr, cr) = self.roll.sin_cos();
        [right * cr - up * sr, up * cr + right * sr, back]
    }

    /// This camera turned a further `delta` radians about the line of sight
    /// (positive: the model turns counterclockwise on the screen), with the
    /// roll kept within -π..=π.
    #[must_use]
    pub fn rolled(&self, delta: f32) -> Camera {
        Camera {
            roll: wrap_angle(self.roll + delta),
            ..*self
        }
    }

    fn view(&self) -> Mat4 {
        let [_, up, _] = self.axes();
        glam::camera::rh::view::look_at_mat4(self.eye(), self.target, up)
    }

    fn proj(&self, aspect: f32) -> Mat4 {
        if self.flat {
            let up = self.mm_per_px(1.0) * 0.5;
            let right = up * aspect.max(1e-3);
            // The eye is in no one's way: near is behind it.
            let near = self.distance - FLAT_DEPTH;
            let far = self.distance + FLAT_DEPTH;
            return glam::camera::rh::proj::directx::orthographic(
                -right, right, -up, up, near, far,
            );
        }
        let near = (self.distance * 0.01).max(0.01);
        let far = self.distance * 20.0;
        glam::camera::rh::proj::directx::perspective(self.fov_y, aspect.max(1e-3), near, far)
    }

    /// Combined view and projection for `wgpu` clip space (depth 0..1).
    #[must_use]
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj(aspect) * self.view()
    }

    /// Orbit by a drag of `dx`, `dy` pixels. A vertical drag is continuous:
    /// it goes over the top and on round, and the model turns upside down.
    /// While it is upside down (the camera's up has a negative Z) the yaw
    /// turns the other way, so a sideways drag still moves the near side of
    /// the model with the mouse.
    ///
    /// The drag is taken on the screen, so with a roll it is turned back to
    /// the unrolled view first: dragging right still moves the near side of
    /// the model to the right.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        let (sr, cr) = self.roll.sin_cos();
        // The drag with y up, turned by -roll.
        let (vx, vy) = (dx, -dy);
        let (dx, dy) = (vx * cr + vy * sr, vx * sr - vy * cr);
        let upside_down = self.pitch.cos() < 0.0;
        let dyaw = dx * ORBIT_PER_PX;
        self.yaw -= if upside_down { -dyaw } else { dyaw };
        let pitch = self.pitch + dy * ORBIT_PER_PX;
        self.pitch = wrap_angle(pitch);
    }

    /// Pan by a drag of `dx`, `dy` pixels in a viewport `height` pixels tall:
    /// the point under the cursor at the target's depth follows the cursor.
    pub fn pan(&mut self, dx: f32, dy: f32, height: f32) {
        let mm_per_px = self.mm_per_px(height);
        let view = self.view();
        let right = view.row(0).xyz();
        let up = view.row(1).xyz();
        self.target += (-dx * right + dy * up) * mm_per_px;
    }

    /// Zoom by `steps` (positive = closer); each step is 10 %.
    pub fn zoom(&mut self, steps: f32) {
        self.distance = (self.distance * 0.9f32.powf(steps)).clamp(1.0, 1e5);
    }

    /// Zoom of the flat view by `steps` about pixel `pos`: what is under it
    /// stays there.
    pub fn zoom_at(&mut self, steps: f32, pos: Vec2, size: Vec2) {
        let before = self.plane(pos, size);
        self.zoom(steps);
        let after = self.plane(pos, size);
        self.target.x += (before[0] - after[0]) as f32;
        self.target.y += (before[1] - after[1]) as f32;
    }

    /// Pixel position of a model point in a `size` viewport, origin top left.
    /// `None` when the point is behind the eye.
    #[must_use]
    pub fn project(&self, p: Vec3, size: Vec2) -> Option<Vec2> {
        if self.flat {
            let by = (p - self.target).truncate() / self.mm_per_px(size.y);
            return Some(size * 0.5 + Vec2::new(by.x, -by.y));
        }
        let clip = self.view_proj(size.x / size.y) * p.extend(1.0);
        if clip.w <= 1e-6 {
            return None;
        }
        let ndc = clip.xy() / clip.w;
        Some(Vec2::new(
            (ndc.x + 1.0) * 0.5 * size.x,
            (1.0 - ndc.y) * 0.5 * size.y,
        ))
    }

    /// The ray through pixel `pos` of a `size` viewport (origin top left):
    /// a point on it and the unit direction.
    #[must_use]
    pub fn ray(&self, pos: Vec2, size: Vec2) -> (Vec3, Vec3) {
        if self.flat {
            let [x, y] = self.plane(pos, size);
            return (Vec3::new(x as f32, y as f32, self.eye().z), -Vec3::Z);
        }
        let inv = self.view_proj(size.x / size.y).inverse();
        let ndc = Vec2::new(pos.x / size.x * 2.0 - 1.0, 1.0 - pos.y / size.y * 2.0);
        let at = |z: f32| {
            let p = inv * glam::Vec4::new(ndc.x, ndc.y, z, 1.0);
            p.xyz() / p.w
        };
        let near = at(0.0);
        (near, (at(1.0) - near).normalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Camera {
        Camera::framing(Vec3::splat(-10.0), Vec3::splat(10.0))
    }

    #[test]
    fn orbit_keeps_distance_and_target() {
        let mut c = cam();
        let d = (c.eye() - c.target).length();
        c.orbit(120.0, -40.0);
        assert!(((c.eye() - c.target).length() - d).abs() < 1e-3);
        assert_eq!(c.target, cam().target);
    }

    #[test]
    fn orbiting_up_goes_over_the_top_and_round() {
        let mut c = cam();
        c.pitch = 0.0;
        let start = c.eye() - c.target;
        let half_turn = std::f32::consts::PI / ORBIT_PER_PX;
        c.orbit(0.0, half_turn);
        // Over the top to the far side, upside down.
        assert!((c.eye() - c.target + start).length() < 1e-2, "{c:?}");
        assert!(c.axes()[1].z < -0.99, "up {:?}", c.axes()[1]);
        c.orbit(0.0, half_turn);
        assert!((c.eye() - c.target - start).length() < 1e-2, "{c:?}");
        assert!(c.axes()[1].z > 0.99);
        assert!(
            c.pitch.abs() <= std::f32::consts::PI,
            "pitch stays wrapped: {}",
            c.pitch
        );
    }

    #[test]
    fn a_sideways_drag_turns_the_model_the_same_way_upside_down() {
        let size = Vec2::new(800.0, 600.0);
        // How far the point nearest the eye moves across the screen for a
        // small drag to the right.
        let shift = |pitch: f32| {
            let mut c = cam();
            c.pitch = pitch;
            let near = c.target + c.axes()[2] * (c.distance * 0.5);
            let before = c.project(near, size).unwrap();
            c.orbit(5.0, 0.0);
            c.project(near, size).unwrap().x - before.x
        };
        let (upright, flipped) = (shift(0.4), shift(std::f32::consts::PI - 0.4));
        assert!(
            upright != 0.0 && upright.signum() == flipped.signum(),
            "{upright} {flipped}"
        );
    }

    #[test]
    fn four_quarter_rolls_bring_the_view_back() {
        let c = cam();
        let mut r = c;
        for _ in 0..4 {
            r = r.rolled(std::f32::consts::FRAC_PI_2);
        }
        assert!(r.roll.abs() < 1e-5, "{}", r.roll);
        let size = Vec2::new(800.0, 600.0);
        let p = Vec3::new(3.0, -4.0, 5.0);
        assert!((r.project(p, size).unwrap() - c.project(p, size).unwrap()).length() < 1e-2);
        let back = c.rolled(-1.0).rolled(1.0);
        assert!(back.roll.abs() < 1e-6);
    }

    #[test]
    fn a_roll_keeps_the_target_and_distance_and_turns_the_view() {
        let c = cam();
        let size = Vec2::new(800.0, 600.0);
        let r = c.rolled(std::f32::consts::FRAC_PI_2);
        assert_eq!(
            (r.target, r.distance, r.yaw, r.pitch),
            (c.target, c.distance, c.yaw, c.pitch)
        );
        assert!((r.eye() - c.eye()).length() < 1e-4);
        let t = r.project(r.target, size).unwrap();
        assert!((t - size * 0.5).length() < 1e-3, "{t}");
        // A point that was to the right of the target is now above it: the
        // model turned counterclockwise.
        let right = c.axes()[0] * 5.0;
        let a = c.project(c.target + right, size).unwrap() - size * 0.5;
        let b = r.project(r.target + right, size).unwrap() - size * 0.5;
        assert!(a.x > 1.0 && a.y.abs() < 1e-2, "{a}");
        assert!(b.y < -1.0 && b.x.abs() < 1e-2, "{b}");
        let [rr, ru, rb] = r.axes();
        assert!((rr.cross(ru) - rb).length() < 1e-5);
    }

    #[test]
    fn roll_stays_through_orbit_pan_and_zoom() {
        let mut c = cam().rolled(0.9);
        c.orbit(30.0, -12.0);
        c.pan(10.0, 5.0, 600.0);
        c.zoom(2.0);
        assert!((c.roll - 0.9).abs() < 1e-6, "{}", c.roll);
    }

    #[test]
    fn orbiting_after_a_roll_follows_the_pointer() {
        let size = Vec2::new(800.0, 600.0);
        let moved = |roll: f32, drag: Vec2| {
            let mut c = cam().rolled(roll);
            let near = c.target + c.axes()[2] * (c.distance * 0.5);
            let before = c.project(near, size).unwrap();
            c.orbit(drag.x, drag.y);
            c.project(near, size).unwrap() - before
        };
        for roll in [0.7, std::f32::consts::FRAC_PI_2, 3.0, -2.0] {
            for drag in [
                Vec2::new(5.0, 0.0),
                Vec2::new(0.0, 5.0),
                Vec2::new(-4.0, 3.0),
            ] {
                // The near side of the model goes the way the pointer does:
                // on the screen, whatever the roll.
                let rolled = moved(roll, drag);
                let cos = rolled.normalize().dot(drag.normalize());
                assert!(cos > 0.85, "roll {roll} drag {drag}: {rolled} (cos {cos})");
            }
        }
    }

    #[test]
    fn a_ray_through_a_projected_point_passes_through_it_after_a_roll() {
        let c = cam().rolled(2.2);
        let size = Vec2::new(800.0, 600.0);
        for p in [Vec3::new(3.0, -4.0, 5.0), Vec3::new(-8.0, 2.0, -1.0)] {
            let px = c.project(p, size).unwrap();
            let (o, d) = c.ray(px, size);
            let off = (p - o) - d * (p - o).dot(d);
            assert!(off.length() < 1e-2, "{off}");
        }
    }

    #[test]
    fn pan_after_a_roll_moves_the_point_under_the_cursor_with_it() {
        let mut c = cam().rolled(1.3);
        let size = Vec2::new(800.0, 600.0);
        let before = c.project(Vec3::ZERO, size).unwrap();
        c.pan(50.0, 20.0, size.y);
        let after = c.project(Vec3::ZERO, size).unwrap();
        assert!((after - before - Vec2::new(50.0, 20.0)).length() < 1.0);
    }

    #[test]
    fn pan_moves_target_with_cursor() {
        let mut c = cam();
        let size = Vec2::new(800.0, 600.0);
        let before = c.project(Vec3::ZERO, size).unwrap();
        c.pan(50.0, 20.0, size.y);
        let after = c.project(Vec3::ZERO, size).unwrap();
        // The scene follows the drag: the origin moves by about the drag.
        assert!(
            (after - before - Vec2::new(50.0, 20.0)).length() < 1.0,
            "{before} {after}"
        );
    }

    #[test]
    fn pan_upside_down_moves_the_point_under_the_cursor_with_it() {
        let mut c = cam();
        c.pitch = std::f32::consts::PI - 0.5;
        let size = Vec2::new(800.0, 600.0);
        let before = c.project(Vec3::ZERO, size).unwrap();
        c.pan(50.0, 20.0, size.y);
        let after = c.project(Vec3::ZERO, size).unwrap();
        assert!(
            (after - before - Vec2::new(50.0, 20.0)).length() < 1.0,
            "{before} {after}"
        );
    }

    #[test]
    fn zoom_moves_closer() {
        let mut c = cam();
        let d = c.distance;
        c.zoom(1.0);
        assert!(c.distance < d);
    }

    #[test]
    fn fit_frames_the_bounds() {
        let b = Bounds {
            min: [0.0, 0.0, -10.0],
            max: [100.0, 50.0, 0.0],
        };
        let c = Camera::fit(Some(&b));
        assert_eq!(c.target, Vec3::new(50.0, 25.0, -5.0));
        let size = Vec2::new(800.0, 600.0);
        for corner in [Vec3::from(b.min), Vec3::from(b.max)] {
            let p = c.project(corner, size).unwrap();
            assert!(
                p.x > 0.0 && p.x < size.x && p.y > 0.0 && p.y < size.y,
                "{p}"
            );
        }
        assert_eq!(Camera::fit(None).target, Vec3::ZERO);
    }

    #[test]
    fn axes_are_right_handed_and_match_the_view() {
        for (yaw, pitch) in [(-0.6, 0.75), (2.0, -1.2), (0.3, 0.0)] {
            let c = Camera {
                yaw,
                pitch,
                ..cam()
            };
            let [r, u, b] = c.axes();
            assert!((r.cross(u) - b).length() < 1e-5);
            assert!(((c.eye() - c.target).normalize() - b).length() < 1e-5);
            // The old view (Z up) and the camera's own up agree off the poles.
            let old = glam::camera::rh::view::look_at_mat4(c.eye(), c.target, Vec3::Z);
            assert!(old.abs_diff_eq(c.view(), 1e-4), "{yaw} {pitch}");
        }
    }

    #[test]
    fn a_view_straight_down_has_x_right_and_y_up() {
        let c = Camera {
            yaw: -std::f32::consts::FRAC_PI_2,
            pitch: std::f32::consts::FRAC_PI_2,
            ..cam()
        };
        let size = Vec2::new(800.0, 600.0);
        let o = c.project(Vec3::ZERO, size).unwrap();
        let x = c.project(Vec3::X, size).unwrap() - o;
        let y = c.project(Vec3::Y, size).unwrap() - o;
        assert!(x.x > 1.0 && x.y.abs() < 1e-2, "{x}");
        assert!(y.y < -1.0 && y.x.abs() < 1e-2, "{y}");
    }

    const SHEET: Bounds = Bounds {
        min: [-20.0, 0.0, -18.0],
        max: [580.0, 400.0, 0.0],
    };
    const SIZE: Vec2 = Vec2::new(800.0, 600.0);

    fn flat() -> Camera {
        Camera::fit_flat(Some(&SHEET), SIZE, 40.0)
    }

    #[test]
    fn the_flat_view_has_x_right_and_y_up_and_no_perspective() {
        let c = flat();
        let at = |x: f32, y: f32, z: f32| c.project(Vec3::new(x, y, z), SIZE).unwrap();
        let o = at(0.0, 0.0, 0.0);
        let (x, y) = (at(10.0, 0.0, 0.0) - o, at(0.0, 10.0, 0.0) - o);
        assert!(x.x > 1.0 && x.y == 0.0, "{x}");
        assert!(y.y < -1.0 && y.x == 0.0, "{y}");
        assert_eq!(x.x, -y.y);
        // Depth changes neither place nor size.
        assert_eq!(at(10.0, 5.0, 0.0), at(10.0, 5.0, -300.0));
        // The matrix for the graphics card says the same.
        let clip = c.view_proj(SIZE.x / SIZE.y) * glam::Vec4::new(37.0, 210.0, -18.0, 1.0);
        assert_eq!(clip.w, 1.0);
        assert!((0.0..=1.0).contains(&clip.z), "{clip}");
        let px = Vec2::new((clip.x + 1.0) * 0.5 * SIZE.x, (1.0 - clip.y) * 0.5 * SIZE.y);
        assert!((px - at(37.0, 210.0, -18.0)).length() < 1e-2, "{px}");
    }

    #[test]
    fn a_ray_of_the_flat_view_goes_straight_down_through_its_point() {
        let c = flat();
        let p = Vec3::new(123.0, 45.0, -6.0);
        let px = c.project(p, SIZE).unwrap();
        let (o, d) = c.ray(px, SIZE);
        assert_eq!(d, -Vec3::Z);
        assert!((o - p).truncate().length() < 1e-3, "{o}");
        assert!(o.z > 0.0);
        let [x, y] = c.plane(px, SIZE);
        assert!((x - 123.0).abs() < 1e-3 && (y - 45.0).abs() < 1e-3);
    }

    #[test]
    fn the_flat_fit_shows_the_whole_sheet_with_room_round_it() {
        for size in [SIZE, Vec2::new(300.0, 900.0), Vec2::new(1600.0, 300.0)] {
            let c = Camera::fit_flat(Some(&SHEET), size, 40.0);
            let a = c.project(Vec3::from(SHEET.min), size).unwrap();
            let b = c.project(Vec3::from(SHEET.max), size).unwrap();
            // Y is up: the least Y is at the bottom.
            let free = [a.x, size.y - a.y, size.x - b.x, b.y];
            let least = free.into_iter().fold(f32::INFINITY, f32::min);
            assert!((least - 40.0).abs() < 0.1, "{size}: {free:?}");
        }
        let none = Camera::fit_flat(None, SIZE, 40.0);
        assert_eq!(none.target, Vec3::ZERO);
    }

    #[test]
    fn zoom_of_the_flat_view_keeps_what_is_under_the_pointer() {
        let mut c = flat();
        let at = Vec2::new(650.0, 120.0);
        let before = c.plane(at, SIZE);
        c.zoom_at(3.0, at, SIZE);
        let after = c.plane(at, SIZE);
        assert!(c.distance < flat().distance);
        assert!((before[0] - after[0]).abs() < 1e-3, "{before:?} {after:?}");
        assert!((before[1] - after[1]).abs() < 1e-3, "{before:?} {after:?}");
    }

    #[test]
    fn pan_of_the_flat_view_follows_the_pointer() {
        let mut c = flat();
        let before = c.project(Vec3::ZERO, SIZE).unwrap();
        c.pan(50.0, 20.0, SIZE.y);
        let after = c.project(Vec3::ZERO, SIZE).unwrap();
        assert!((after - before - Vec2::new(50.0, 20.0)).length() < 1e-2);
    }

    /// From 2D to 3D and back is the same place in the same size, and the 3D
    /// angles come back.
    #[test]
    fn the_flat_view_keeps_the_angles_and_the_size_of_the_other() {
        let c = cam();
        let f = Camera { flat: true, ..c };
        assert_eq!(Camera { flat: false, ..f }, c);
        let target = |c: &Camera| c.project(c.target, SIZE).unwrap();
        assert!((target(&f) - target(&c)).length() < 1e-2);
        let above = f.from_above();
        for p in [Vec3::X * 8.0, Vec3::Y * 8.0] {
            let (a, b) = (f.project(p, SIZE).unwrap(), above.project(p, SIZE).unwrap());
            assert!((a - b).length() < 0.05, "{a} {b}");
        }
    }

    #[test]
    fn target_projects_to_centre() {
        let c = cam();
        let p = c.project(c.target, Vec2::new(640.0, 480.0)).unwrap();
        assert!((p - Vec2::new(320.0, 240.0)).length() < 1e-3);
    }

    #[test]
    fn a_ray_through_a_projected_point_passes_through_it() {
        let c = cam();
        let size = Vec2::new(800.0, 600.0);
        for p in [Vec3::new(3.0, -4.0, 5.0), Vec3::new(-8.0, 2.0, -1.0)] {
            let px = c.project(p, size).unwrap();
            let (o, d) = c.ray(px, size);
            let off = (p - o) - d * (p - o).dot(d);
            assert!(off.length() < 1e-2, "{off}");
            assert!((d.length() - 1.0).abs() < 1e-4);
        }
    }
}
