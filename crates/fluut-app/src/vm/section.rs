// SPDX-License-Identifier: MIT OR Apache-2.0

//! Section view (S 08 §8.3, #61): a clipping plane through the model.
//!
//! The section is a view state (D13 §2, `DisplayOptions`): it is not saved
//! in the project, and it changes no toolpath and no simulation. It cuts
//! away the model's faces and edges, and the simulated stock, on one side
//! of the plane; the toolpaths, the stock box and the fixtures are drawn
//! whole. The model's cut is outlined where the plane meets its faces, and
//! the inside of the model and of the stock shows through the cut in a
//! flat cap colour.

use crate::scene::{Bounds, FaceGeom, Mesh, SetupScene};
use crate::text::tr;

type V = [f64; 3];

/// The plane of a section: across an axis of the scene's frame, or along a
/// picked flat face.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum SectionPlane {
    X,
    Y,
    Z,
    /// A flat face's outward unit normal and a point of its plane.
    Face {
        normal: V,
        point: V,
    },
}

impl SectionPlane {
    /// The unit normal the offset is measured along.
    pub fn normal(self) -> V {
        match self {
            SectionPlane::X => [1.0, 0.0, 0.0],
            SectionPlane::Y => [0.0, 1.0, 0.0],
            SectionPlane::Z => [0.0, 0.0, 1.0],
            SectionPlane::Face { normal, .. } => normal,
        }
    }
}

/// Section view, while it is on: in `UiState`.
#[derive(Clone, PartialEq, Debug)]
pub struct SectionState {
    pub plane: SectionPlane,
    /// Where the plane is along its normal, mm: the plane is the points
    /// whose dot product with the normal is the offset.
    pub offset: f64,
    /// Keep the other side: what is beyond the plane along its normal.
    pub flip: bool,
    /// The next click on a flat face sets the plane.
    pub picking: bool,
    /// Why the last face click was refused.
    pub refused: Option<String>,
    /// The face under the pointer while picking, by pick index.
    pub hover: Option<u32>,
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The corners of a box.
fn corners(b: &Bounds) -> impl Iterator<Item = V> + '_ {
    (0..8).map(move |i| {
        std::array::from_fn(|k| f64::from(if i >> k & 1 == 0 { b.min[k] } else { b.max[k] }))
    })
}

impl SectionState {
    /// A section across Z through the middle of `bounds`, cutting away the
    /// top half.
    pub fn new(bounds: Option<&Bounds>) -> SectionState {
        let mut s = SectionState {
            plane: SectionPlane::Z,
            offset: 0.0,
            flip: false,
            picking: false,
            refused: None,
            hover: None,
        };
        s.centre(bounds);
        s
    }

    /// Sets the plane, through the middle of `bounds` for an axis, or
    /// along the face for a face.
    pub fn set_plane(&mut self, plane: SectionPlane, bounds: Option<&Bounds>) {
        self.plane = plane;
        self.picking = false;
        self.refused = None;
        self.hover = None;
        match plane {
            SectionPlane::Face { normal, point } => self.offset = dot(normal, point),
            _ => self.centre(bounds),
        }
    }

    fn centre(&mut self, bounds: Option<&Bounds>) {
        if let Some((lo, hi)) = self.range(bounds) {
            self.offset = 0.5 * (lo + hi);
        }
    }

    /// How far the offset can go: the box's extent along the normal.
    pub fn range(&self, bounds: Option<&Bounds>) -> Option<(f64, f64)> {
        let b = bounds.filter(|b| !b.is_empty())?;
        let n = self.plane.normal();
        let (lo, hi) = corners(b)
            .map(|c| dot(c, n))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| {
                (lo.min(d), hi.max(d))
            });
        Some((lo, hi))
    }

    /// What the renderer cuts away: the points `p` with `m·p > d`, as
    /// `[m, d]`.
    pub fn clip(&self) -> [f32; 4] {
        let n = self.plane.normal();
        let (m, d) = if self.flip {
            (n.map(|v| -v), -self.offset)
        } else {
            (n, self.offset)
        };
        [m[0] as f32, m[1] as f32, m[2] as f32, d as f32]
    }

    /// A click on face `face` of `scene` while picking: a flat face sets
    /// the plane along it; any other is refused, and the pick stays on.
    pub fn pick_face(&mut self, scene: &SetupScene, face: u32) {
        match scene.face_geom.get(face as usize) {
            Some(FaceGeom::Plane { point, normal }) => {
                let plane = SectionPlane::Face {
                    normal: *normal,
                    point: *point,
                };
                self.set_plane(plane, scene.bounds.as_ref());
            }
            _ => self.refused = Some(tr("section-not-flat")),
        }
    }
}

/// The box of what a section cuts: the scene's faces and edges, or its
/// whole box when it has none.
pub fn model_bounds(scene: &SetupScene) -> Option<Bounds> {
    let b = Bounds::of(&scene.mesh.positions).union(&Bounds::of(&scene.edges.points));
    if b.is_empty() { scene.bounds } else { Some(b) }
}

/// Whether a point is cut away by `clip` (see [`SectionState::clip`]).
pub fn cut_away(clip: [f32; 4], p: [f32; 3]) -> bool {
    clip[0] * p[0] + clip[1] * p[1] + clip[2] * p[2] > clip[3]
}

/// The outline of the cut: where the plane of `clip` crosses the triangles
/// of `mesh` whose faces are not hidden (by face pick index), as a line
/// list (pairs of points).
pub fn outline(mesh: &Mesh, hidden: &[bool], clip: [f32; 4]) -> Vec<[f32; 3]> {
    let side = |p: [f32; 3]| clip[0] * p[0] + clip[1] * p[1] + clip[2] * p[2] - clip[3];
    let mut out = Vec::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let face = mesh.face.get(tri[0] as usize).copied().unwrap_or(0);
        if hidden.get(face as usize).copied().unwrap_or(false) {
            continue;
        }
        let p = [0, 1, 2].map(|k| mesh.positions[tri[k] as usize]);
        let d = p.map(side);
        let mut cut = Vec::with_capacity(2);
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            // Each edge that changes side crosses the plane once; a corner on
            // the plane counts for the edge that leaves it.
            if (d[i] > 0.0) != (d[j] > 0.0) {
                let t = d[i] / (d[i] - d[j]);
                cut.push(std::array::from_fn(|k| p[i][k] + t * (p[j][k] - p[i][k])));
            }
        }
        if let [a, b] = cut[..] {
            out.extend([a, b]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Bounds {
        Bounds {
            min: [0.0, 0.0, 0.0],
            max: [10.0, 20.0, 30.0],
        }
    }

    #[test]
    fn a_new_section_cuts_the_top_half_away() {
        let s = SectionState::new(Some(&cube()));
        assert_eq!(s.plane, SectionPlane::Z);
        assert_eq!(s.offset, 15.0);
        assert_eq!(s.range(Some(&cube())), Some((0.0, 30.0)));
        let clip = s.clip();
        assert!(cut_away(clip, [5.0, 5.0, 20.0]));
        assert!(!cut_away(clip, [5.0, 5.0, 10.0]));
    }

    #[test]
    fn flip_keeps_the_other_side() {
        let mut s = SectionState::new(Some(&cube()));
        s.flip = true;
        let clip = s.clip();
        assert!(!cut_away(clip, [5.0, 5.0, 20.0]));
        assert!(cut_away(clip, [5.0, 5.0, 10.0]));
    }

    #[test]
    fn an_axis_plane_starts_in_the_middle() {
        let mut s = SectionState::new(Some(&cube()));
        s.set_plane(SectionPlane::Y, Some(&cube()));
        assert_eq!(s.offset, 10.0);
        assert_eq!(s.range(Some(&cube())), Some((0.0, 20.0)));
        assert!(cut_away(s.clip(), [0.0, 15.0, 0.0]));
    }

    #[test]
    fn a_face_plane_starts_on_the_face() {
        let mut s = SectionState::new(Some(&cube()));
        let h = 0.5_f32.sqrt();
        let plane = SectionPlane::Face {
            normal: [f64::from(h), 0.0, f64::from(h)],
            point: [10.0, 0.0, 0.0],
        };
        s.set_plane(plane, Some(&cube()));
        assert!((s.offset - 10.0 * f64::from(h)).abs() < 1e-6);
        let (lo, hi) = s.range(Some(&cube())).unwrap();
        assert!(lo.abs() < 1e-6 && (hi - 40.0 * f64::from(h)).abs() < 1e-4);
    }

    /// One square face in z = 0 cut by x = 0.25: one segment across it.
    #[test]
    fn the_outline_crosses_the_faces_that_are_shown() {
        let mesh = Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            face: vec![0; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            ranges: vec![[0, 4]],
        };
        let clip = [1.0, 0.0, 0.0, 0.25];
        let lines = outline(&mesh, &[false], clip);
        assert_eq!(lines.len(), 4, "two segments, one per triangle");
        assert!(lines.iter().all(|p| (p[0] - 0.25).abs() < 1e-6));
        assert!(outline(&mesh, &[true], clip).is_empty());
        // A plane that misses the face.
        assert!(outline(&mesh, &[false], [1.0, 0.0, 0.0, 5.0]).is_empty());
    }

    #[test]
    fn only_a_flat_face_sets_the_plane() {
        let scene = SetupScene {
            face_geom: vec![
                FaceGeom::Cylinder {
                    origin: [0.0; 3],
                    axis: [0.0, 0.0, 1.0],
                    radius: 1.0,
                },
                FaceGeom::Plane {
                    point: [0.0, 0.0, 4.0],
                    normal: [0.0, 0.0, 1.0],
                },
            ],
            ..SetupScene::default()
        };
        let mut s = SectionState::new(Some(&cube()));
        s.picking = true;
        s.pick_face(&scene, 0);
        assert!(s.picking && s.refused.is_some());
        assert_eq!(s.plane, SectionPlane::Z);
        s.pick_face(&scene, 1);
        assert!(!s.picking && s.refused.is_none());
        assert_eq!(s.offset, 4.0);
        assert!(matches!(s.plane, SectionPlane::Face { .. }));
    }
}
