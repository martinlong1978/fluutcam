// SPDX-License-Identifier: MIT OR Apache-2.0

//! The view cube (issue #20): its 26 regions, where they are on the screen
//! for a camera, which one is under a point, and the view each asks for.
//! Toolkit-independent; `ui::view_cube` draws it and runs its input.
//!
//! The cube's axes are those of the viewport's model space, which is the
//! work frame W of the Setup shown: **Top** is +Z, **Front** is the -Y side
//! (the view from Front looks toward +Y), **Right** is +X. The default view
//! of [`Camera::framing`] looks from the Front, Right and Top.
//!
//! Each face is cut into a 3 × 3 grid of tiles: the middle tile is the face,
//! the side tiles belong to the edge they touch and the corner tiles to the
//! corner, as on other CAD view cubes. So an edge or a corner can be clicked
//! also while the faces beside it are edge-on.

use super::Camera;
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Where the face's middle tile ends, in face units (the face is -1..1).
pub const INNER: f32 = 0.62;
/// Faces turned further away than this (cosine) are not drawn or hit.
const MIN_FACING: f32 = 1e-3;
/// Half the side of the square, in cube units (the cube is -1..1). A
/// vertex reaches at most √3 from the centre, so at this size the cube can
/// stand out of its square by up to [`OVERHANG`] of the half side; the
/// usual views stay inside.
const FIT: f32 = 1.5;
/// How far, as a fraction of the half side, the cube can reach past its
/// square in the worst view.
pub const OVERHANG: f32 = 1.732_051 / FIT - 1.0;
/// Tile edges along each face axis.
const STOPS: [f32; 4] = [-1.0, -INNER, INNER, 1.0];

/// A region of the cube: per axis (X, Y, Z) -1, 0 or +1. One non-zero
/// component is a face, two an edge, three a corner.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Region(pub [i8; 3]);

impl Region {
    pub const TOP: Region = Region([0, 0, 1]);
    pub const BOTTOM: Region = Region([0, 0, -1]);
    pub const FRONT: Region = Region([0, -1, 0]);
    pub const BACK: Region = Region([0, 1, 0]);
    pub const LEFT: Region = Region([-1, 0, 0]);
    pub const RIGHT: Region = Region([1, 0, 0]);
    pub const FACES: [Region; 6] = [
        Region::TOP,
        Region::BOTTOM,
        Region::FRONT,
        Region::BACK,
        Region::LEFT,
        Region::RIGHT,
    ];

    /// Every region: 6 faces, 12 edges, 8 corners.
    pub fn all() -> impl Iterator<Item = Region> {
        (0..27)
            .map(|i| Region([(i % 3) as i8 - 1, (i / 3 % 3) as i8 - 1, (i / 9) as i8 - 1]))
            .filter(|r| r.0 != [0; 3])
    }

    /// How many faces meet at it: 1 for a face, 2 an edge, 3 a corner.
    #[must_use]
    pub fn faces(self) -> usize {
        self.0.iter().filter(|&&c| c != 0).count()
    }

    /// The unit direction from the cube's centre to the region: the
    /// direction the camera looks from.
    #[must_use]
    pub fn dir(self) -> Vec3 {
        Vec3::new(
            f32::from(self.0[0]),
            f32::from(self.0[1]),
            f32::from(self.0[2]),
        )
        .normalize()
    }

    /// The faces that meet at it, Top or Bottom first, then Front or Back,
    /// then Left or Right.
    #[must_use]
    pub fn face_list(self) -> Vec<Region> {
        [2, 1, 0]
            .into_iter()
            .filter(|&a| self.0[a] != 0)
            .map(|a| {
                let mut r = [0; 3];
                r[a] = self.0[a];
                Region(r)
            })
            .collect()
    }

    /// The message id of a face's label; `None` for an edge or a corner.
    #[must_use]
    pub fn label_id(self) -> Option<&'static str> {
        Some(match self {
            Region::TOP => "view-cube-top",
            Region::BOTTOM => "view-cube-bottom",
            Region::FRONT => "view-cube-front",
            Region::BACK => "view-cube-back",
            Region::LEFT => "view-cube-left",
            Region::RIGHT => "view-cube-right",
            _ => return None,
        })
    }
}

/// One tile of a face as it is seen: its region, its face, its corners on
/// the screen, and how squarely the face looks at the camera (0..1].
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub region: Region,
    pub face: Region,
    pub corners: [Vec2; 4],
    pub facing: f32,
}

/// The cube drawn in a square of the screen for a camera's orientation, by
/// orthographic projection (the cube shows only the orientation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubeView {
    right: Vec3,
    up: Vec3,
    back: Vec3,
    centre: Vec2,
    /// Screen units per cube unit (the cube is -1..1).
    scale: f32,
}

impl CubeView {
    /// The cube for `camera` in a square of side `side` round `centre`
    /// (screen units, y down).
    #[must_use]
    pub fn new(camera: &Camera, centre: Vec2, side: f32) -> CubeView {
        let [right, up, back] = camera.axes();
        CubeView {
            right,
            up,
            back,
            centre,
            scale: side * 0.5 / FIT,
        }
    }

    /// Screen position of a point of cube space.
    #[must_use]
    pub fn to_screen(&self, p: Vec3) -> Vec2 {
        self.centre + Vec2::new(p.dot(self.right), -p.dot(self.up)) * self.scale
    }

    /// Screen units per cube unit.
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// How squarely `face` looks at the camera: its normal against the
    /// direction to the eye.
    #[must_use]
    pub fn facing(&self, face: Region) -> f32 {
        face.dir().dot(self.back)
    }

    /// The tiles of the faces turned toward the camera. The cube is convex,
    /// so these do not overlap and need no depth sort.
    #[must_use]
    pub fn tiles(&self) -> Vec<Tile> {
        let mut out = Vec::new();
        for face in Region::FACES {
            let facing = self.facing(face);
            if facing <= MIN_FACING {
                continue;
            }
            let (_, i, j) = face_axes(face);
            let point = |u: f32, v: f32| self.to_screen(face_point(face, u, v));
            for bi in 0..3 {
                for bj in 0..3 {
                    let (u0, u1) = (STOPS[bi], STOPS[bi + 1]);
                    let (v0, v1) = (STOPS[bj], STOPS[bj + 1]);
                    let mut region = face.0;
                    region[i] = bi as i8 - 1;
                    region[j] = bj as i8 - 1;
                    out.push(Tile {
                        region: Region(region),
                        face,
                        corners: [point(u0, v0), point(u1, v0), point(u1, v1), point(u0, v1)],
                        facing,
                    });
                }
            }
        }
        out
    }

    /// The region under screen point `q`, if any.
    #[must_use]
    pub fn hit(&self, q: Vec2) -> Option<Region> {
        self.tiles()
            .into_iter()
            .find(|t| inside(&t.corners, q))
            .map(|t| t.region)
    }
}

/// A face's axis, then its two other axes in turn (X, Y, Z order).
fn face_axes(face: Region) -> (usize, usize, usize) {
    let a = face.0.iter().position(|&c| c != 0).expect("a face");
    (a, (a + 1) % 3, (a + 2) % 3)
}

/// The point of `face` at face coordinates `u`, `v` (each -1..1), along the
/// face's two other axes in turn.
#[must_use]
pub fn face_point(face: Region, u: f32, v: f32) -> Vec3 {
    let (a, i, j) = face_axes(face);
    let mut p = [0.0; 3];
    p[a] = f32::from(face.0[a]);
    p[i] = u;
    p[j] = v;
    Vec3::from(p)
}

/// Whether `q` is inside the convex quad `c` (either winding), with a small
/// tolerance so a point on a shared border is in both tiles.
fn inside(c: &[Vec2; 4], q: Vec2) -> bool {
    let mut sign = 0.0f32;
    for k in 0..4 {
        let (a, b) = (c[k], c[(k + 1) % 4]);
        let e = b - a;
        let cross = e.perp_dot(q - a);
        let tol = 1e-4 * e.length().max(1e-6);
        if cross.abs() <= tol {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

/// `yaw` moved by whole turns to within half a turn of `near`, so a turn
/// from `near` to it takes the short way.
#[must_use]
pub fn unwrap_yaw(yaw: f32, near: f32) -> f32 {
    yaw + TAU * ((near - yaw) / TAU).round()
}

/// The camera that looks at `region` straight on: from its direction,
/// keeping `from`'s target, distance, field of view and roll: a face click
/// leaves the roll as it is, as in Fusion; Home clears it. Top and Bottom
/// (straight down or up) have the Front side toward the bottom of the
/// screen for Top and toward the top for Bottom, as the plan view of a
/// drawing.
#[must_use]
pub fn view_for(region: Region, from: &Camera) -> Camera {
    let d = region.dir();
    let pitch = d.z.clamp(-1.0, 1.0).asin();
    let yaw = if d.x.abs() + d.y.abs() < 1e-6 {
        -FRAC_PI_2
    } else {
        d.y.atan2(d.x)
    };
    Camera {
        yaw: unwrap_yaw(yaw, from.yaw),
        pitch,
        flat: false,
        ..*from
    }
}

/// The camera a fraction `t` (0..1) of the way from `from` to `to`, eased
/// in and out. Yaw, pitch and roll turn evenly; the caller unwraps `to.yaw`.
#[must_use]
pub fn tween(from: &Camera, to: &Camera, t: f32) -> Camera {
    if t >= 1.0 {
        return *to;
    }
    let s = t.max(0.0);
    let e = s * s * (3.0 - 2.0 * s);
    let lerp = |a: f32, b: f32| a + (b - a) * e;
    Camera {
        target: from.target.lerp(to.target, e),
        yaw: lerp(from.yaw, to.yaw),
        pitch: lerp(from.pitch, to.pitch),
        distance: lerp(from.distance, to.distance),
        fov_y: lerp(from.fov_y, to.fov_y),
        roll: lerp(from.roll, to.roll),
        flat: from.flat && to.flat,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(yaw: f32, pitch: f32) -> Camera {
        Camera {
            yaw,
            pitch,
            ..Camera::fit(None)
        }
    }

    const SIDE: f32 = 100.0;
    const C: Vec2 = Vec2::new(500.0, 60.0);

    fn view(c: &Camera) -> CubeView {
        CubeView::new(c, C, SIDE)
    }

    /// Screen point of cube point `p` for camera `c`.
    fn at(c: &Camera, p: Vec3) -> Vec2 {
        view(c).to_screen(p)
    }

    #[test]
    fn there_are_six_faces_twelve_edges_and_eight_corners() {
        let all: Vec<Region> = Region::all().collect();
        assert_eq!(all.len(), 26);
        for (n, count) in [(1, 6), (2, 12), (3, 8)] {
            assert_eq!(all.iter().filter(|r| r.faces() == n).count(), count);
        }
        for f in Region::FACES {
            assert_eq!(f.faces(), 1);
            assert!(f.label_id().is_some());
        }
        assert_eq!(Region([1, -1, 1]).label_id(), None);
        assert_eq!(
            Region([1, -1, 1]).face_list(),
            vec![Region::TOP, Region::FRONT, Region::RIGHT]
        );
    }

    #[test]
    fn from_the_front_the_middle_is_front_and_the_rim_is_edges_and_corners() {
        let c = view_for(Region::FRONT, &Camera::fit(None));
        let v = view(&c);
        assert_eq!(v.hit(C), Some(Region::FRONT));
        // Near the top of the face: the edge with Top.
        assert_eq!(
            v.hit(at(&c, Vec3::new(0.0, -1.0, 0.85))),
            Some(Region([0, -1, 1]))
        );
        // Near its top right: the corner of Top, Front and Right. Right
        // is +X, on the right of the screen.
        let tr = at(&c, Vec3::new(0.85, -1.0, 0.85));
        assert!(tr.x > C.x && tr.y < C.y);
        assert_eq!(v.hit(tr), Some(Region([1, -1, 1])));
        // Only the front face is seen.
        assert!(v.tiles().iter().all(|t| t.face == Region::FRONT));
        // Outside the square of the face: nothing.
        assert_eq!(v.hit(at(&c, Vec3::new(1.3, -1.0, 0.0))), None);
    }

    #[test]
    fn from_the_top_y_is_up_the_screen() {
        let c = view_for(Region::TOP, &Camera::fit(None));
        assert!((c.pitch - FRAC_PI_2).abs() < 1e-6);
        let v = view(&c);
        assert_eq!(v.hit(C), Some(Region::TOP));
        let up = C - Vec2::new(0.0, 0.85 * v.scale());
        assert_eq!(v.hit(up), Some(Region([0, 1, 1])));
        let below = C + Vec2::new(0.0, 0.85 * v.scale());
        assert_eq!(v.hit(below), Some(Region([0, -1, 1])));
    }

    #[test]
    fn the_default_view_shows_top_front_and_right() {
        let c = Camera::fit(None);
        let v = view(&c);
        let mut faces: Vec<Region> = v.tiles().iter().map(|t| t.face).collect();
        faces.dedup();
        assert_eq!(faces, vec![Region::TOP, Region::FRONT, Region::RIGHT]);
        for f in [Region::TOP, Region::FRONT, Region::RIGHT] {
            assert_eq!(v.hit(at(&c, f.dir())), Some(f), "{f:?}");
        }
        // A corner of the square, outside the cube's outline.
        assert_eq!(v.hit(C - Vec2::splat(SIDE * 0.49)), None);
    }

    #[test]
    fn every_region_asks_for_the_view_that_looks_at_it() {
        let home = Camera::fit(None);
        for r in Region::all() {
            let c = view_for(r, &home);
            let [_, _, back] = c.axes();
            assert!((back - r.dir()).length() < 1e-5, "{r:?}");
            assert_eq!(c.target, home.target);
            assert_eq!(c.distance, home.distance);
            // Looking at it, it is in the middle of the cube.
            assert_eq!(view(&c).hit(C), Some(r), "{r:?}");
        }
    }

    #[test]
    fn standard_views_follow_the_work_frame() {
        let home = Camera::fit(None);
        let eye_dir = |r| {
            let c = view_for(r, &home);
            (c.eye() - c.target).normalize()
        };
        assert!((eye_dir(Region::FRONT) - Vec3::NEG_Y).length() < 1e-5);
        assert!((eye_dir(Region::RIGHT) - Vec3::X).length() < 1e-5);
        assert!((eye_dir(Region::TOP) - Vec3::Z).length() < 1e-5);
        let iso = view_for(Region([1, -1, 1]), &home);
        assert!((iso.pitch - (1.0f32 / 3f32.sqrt()).asin()).abs() < 1e-5);
        let edge = view_for(Region([0, -1, 1]), &home);
        assert!((edge.pitch - std::f32::consts::FRAC_PI_4).abs() < 1e-5);
    }

    #[test]
    fn views_take_the_short_way_round() {
        let from = cam(6.0, 0.3);
        let to = view_for(Region::FRONT, &from);
        assert!((to.yaw - (TAU - FRAC_PI_2)).abs() < 1e-5, "{}", to.yaw);
        assert!((unwrap_yaw(-0.6, 13.0) - (-0.6 + 2.0 * TAU)).abs() < 1e-4);
    }

    #[test]
    fn a_turn_from_upside_down_lands_upright_without_a_spin() {
        // Over the top and round: the camera's up points down.
        let from = cam(2.0, 2.6);
        assert!(from.axes()[1].z < 0.0);
        let mut to = view_for(Region::FRONT, &from);
        to.yaw = unwrap_yaw(to.yaw, from.yaw);
        let mut last = from;
        for k in 1..=20 {
            let c = tween(&from, &to, k as f32 / 20.0);
            // Each step turns the eye a little, never a wild jump.
            let step = (c.eye() - last.eye()).length() / c.distance;
            assert!(step < 0.6, "{k}: {step}");
            last = c;
        }
        assert!(last.axes()[1].z > 0.99, "{last:?}");
        assert!((last.eye() - last.target).normalize().dot(Vec3::NEG_Y) > 0.999);
    }

    #[test]
    fn tween_runs_from_start_to_end() {
        let a = cam(0.0, 0.2);
        let mut b = cam(1.0, 1.0);
        b.target = Vec3::new(10.0, 0.0, 0.0);
        b.distance = a.distance * 2.0;
        assert_eq!(tween(&a, &b, 0.0), a);
        assert_eq!(tween(&a, &b, 1.0), b);
        assert_eq!(tween(&a, &b, 7.0), b);
        let mid = tween(&a, &b, 0.5);
        assert!((mid.yaw - 0.5).abs() < 1e-6);
        assert!((mid.target.x - 5.0).abs() < 1e-5);
    }

    #[test]
    fn a_point_on_a_shared_border_is_inside() {
        let sq = [
            Vec2::ZERO,
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
        ];
        assert!(inside(&sq, Vec2::new(0.5, 0.5)));
        assert!(inside(&sq, Vec2::new(1.0, 0.5)));
        assert!(!inside(&sq, Vec2::new(1.1, 0.5)));
        let mut rev = sq;
        rev.reverse();
        assert!(inside(&rev, Vec2::new(0.2, 0.9)));
    }
}
