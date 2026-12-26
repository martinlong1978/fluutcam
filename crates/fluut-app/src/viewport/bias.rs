// SPDX-License-Identifier: MIT OR Apache-2.0

//! Depth bias of lines (edges, stock box, toolpaths, fixtures).
//!
//! An exact edge lies on faces that are only triangulated, so the faces can
//! stand a display chord in front of it; and rasterising rounds depths by a
//! pixel or two. The vertex shader therefore pulls every line toward the eye,
//! along its own ray so it does not move on the screen, by
//! `max(chord, two pixels at that depth)`: enough to win against the faces it
//! lies on, and still far less than the model is thick.
//! `vs_line` in `shader.wgsl` repeats [`line_pull`]; keep them in step.

use super::Camera;

/// Pixels of depth the pull always covers.
pub const PULL_PIXELS: f32 = 2.0;

/// The display chord tolerance as a fraction of the model's size (the same
/// as the face meshes', #21).
pub const CHORD_FRACTION: f32 = 1e-3;

/// The smallest chord, mm.
pub const MIN_CHORD: f32 = 1e-3;

/// The chord of a model with the bounding-box diagonal `diagonal`, mm.
#[must_use]
pub fn chord_of(diagonal: f32) -> f32 {
    (diagonal * CHORD_FRACTION).max(MIN_CHORD)
}

/// The uniform the shader reads: x the chord, y the world size of
/// [`PULL_PIXELS`] per unit of view depth, for a viewport `height_px` tall
/// with vertical field of view `fov_y`.
#[must_use]
pub fn pull_params(chord: f32, fov_y: f32, height_px: f32) -> [f32; 4] {
    let per_px = 2.0 * (fov_y * 0.5).tan() / height_px.max(1.0);
    [chord, PULL_PIXELS * per_px, 0.0, 0.0]
}

/// [`pull_params`] for what `c` sees. Every depth of the flat view has the
/// clip W 1, so the pixels have their size there at once.
#[must_use]
pub fn pull_of(chord: f32, c: &Camera, height_px: f32) -> [f32; 4] {
    if c.flat {
        [chord, PULL_PIXELS * c.mm_per_px(height_px), 0.0, 0.0]
    } else {
        pull_params(chord, c.fov_y, height_px)
    }
}

/// The distance, mm, to pull a line toward the eye at view depth `depth`.
#[must_use]
pub fn line_pull(params: [f32; 4], depth: f32) -> f32 {
    params[0].max(params[1] * depth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewport::Camera;
    use glam::{Vec3, Vec4Swizzles};

    const HEIGHT: f32 = 800.0;

    /// Depth-buffer value (0..1) of `p`.
    fn depth(c: &Camera, p: Vec3) -> f32 {
        let clip = c.view_proj(1.5) * p.extend(1.0);
        clip.z / clip.w
    }

    /// `p` pulled toward the eye as the shader does.
    fn pulled(c: &Camera, params: [f32; 4], p: Vec3) -> Vec3 {
        let view_depth = (c.view_proj(1.5) * p.extend(1.0)).w;
        p + (c.eye() - p).normalize() * line_pull(params, view_depth)
    }

    /// A 100 mm cube about the target, seen from `distance`, looking down
    /// the X axis: its near face is x = 50 and its far face x = -50.
    fn setup(distance: f32) -> (Camera, [f32; 4]) {
        let c = Camera {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance,
            fov_y: 35f32.to_radians(),
            flat: false,
            roll: 0.0,
        };
        let chord = chord_of(100.0 * 3f32.sqrt());
        (c, pull_params(chord, c.fov_y, HEIGHT))
    }

    #[test]
    fn an_edge_on_a_face_wins_and_a_back_edge_loses_at_both_extremes() {
        // From just outside the cube (close in), through fitting it, to far
        // out where it is a few pixels across.
        for distance in [150.0, 300.0, 1000.0, 3000.0] {
            let (c, params) = setup(distance);
            let face = Vec3::new(50.0, 3.0, 4.0);
            let back = Vec3::new(-50.0, 3.0, 4.0);
            // An edge on the near face is in front of the face's depth.
            let on_face = depth(&c, pulled(&c, params, face));
            assert!(on_face < depth(&c, face), "{distance}: {on_face}");
            // The far edge, pulled, stays behind the near face.
            assert!(
                depth(&c, pulled(&c, params, back)) > depth(&c, face),
                "{distance}: back edge shows through"
            );
        }
    }

    #[test]
    fn the_pull_is_the_chord_close_in_and_two_pixels_far_out() {
        let (c, params) = setup(60.0);
        assert!((line_pull(params, 10.0) - params[0]).abs() < 1e-6);
        // Far out, two pixels: depth * 2 * 2 tan(fov/2) / height.
        let d = 5000.0;
        let px = d * 2.0 * (c.fov_y * 0.5).tan() / HEIGHT;
        assert!((line_pull(params, d) - 2.0 * px).abs() < 1e-3 * px);
        // And it is a small fraction of the distance, unlike the old 4 %.
        assert!(line_pull(params, d) < 0.01 * d);
    }

    #[test]
    fn the_pull_does_not_move_the_line_on_screen() {
        let (c, params) = setup(300.0);
        let p = Vec3::new(50.0, 7.0, -9.0);
        let a = c.view_proj(1.5) * p.extend(1.0);
        let b = c.view_proj(1.5) * pulled(&c, params, p).extend(1.0);
        assert!((a.xy() / a.w - b.xy() / b.w).length() < 1e-5);
    }

    #[test]
    fn the_chord_has_a_floor() {
        assert_eq!(chord_of(0.0), MIN_CHORD);
        assert!((chord_of(1000.0) - 1.0).abs() < 1e-6);
    }
}
