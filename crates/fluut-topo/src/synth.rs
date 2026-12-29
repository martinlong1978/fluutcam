// SPDX-License-Identifier: MIT OR Apache-2.0

//! Shapes made in code, for tests and benchmarks: loose triangles as an STL
//! file holds them, counter-clockwise seen from outside, and a face with one
//! long spline round it.

use crate::brep::{BrepBody, Coedge, Edge, Face, Loop, Shell, Vertex};
use crate::mesh::{MeshBody, adjacency, weld_points};
use fluut_geom::{BSplineCurve3, Curve3, Frame, Point3, Surface, Vec3};
use std::sync::Arc;

pub type Tri = [Point3; 3];

/// A point of the unit circle, `deg` degrees from +X.
fn unit(deg: f64) -> (f64, f64) {
    let (s, c) = libm::sincos(deg.to_radians());
    (c, s)
}

/// Points of an arc about `c` from `from` to `to` degrees in `n` steps,
/// both ends included.
pub fn arc(c: [f64; 2], r: f64, from: f64, to: f64, n: usize) -> Vec<[f64; 2]> {
    (0..=n)
        .map(|k| {
            let (x, y) = unit(from + (to - from) * k as f64 / n as f64);
            [c[0] + r * x, c[1] + r * y]
        })
        .collect()
}

/// The profile of a `w × h` block with its upper right edge rounded with
/// radius `r` in `n` steps: counter-clockwise, in X and Z.
pub fn filleted(w: f64, h: f64, r: f64, n: usize) -> Vec<[f64; 2]> {
    let mut v = vec![[0.0, 0.0], [w, 0.0]];
    v.extend(arc([w - r, h - r], r, 0.0, 90.0, n));
    v.push([0.0, h]);
    v
}

/// A convex `profile` in X and Z (counter-clockwise seen from −Y), swept
/// from Y 0 to `depth`: two triangles per side, and the ends as fans.
pub fn extrude(profile: &[[f64; 2]], depth: f64) -> Vec<Tri> {
    let n = profile.len();
    let p = |i: usize, y: f64| Point3::new(profile[i % n][0], y, profile[i % n][1]);
    let mut t = Vec::new();
    for i in 0..n {
        let (a, b) = (p(i, 0.0), p(i + 1, 0.0));
        let (c, d) = (p(i + 1, depth), p(i, depth));
        t.push([a, c, b]);
        t.push([a, d, c]);
    }
    for i in 1..n - 1 {
        t.push([p(0, 0.0), p(i, 0.0), p(i + 1, 0.0)]);
        t.push([p(0, depth), p(i + 1, depth), p(i, depth)]);
    }
    t
}

/// A box from `lo` to `hi`.
pub fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Vec<Tri> {
    let t = extrude(
        &[
            [lo[0], lo[2]],
            [hi[0], lo[2]],
            [hi[0], hi[2]],
            [lo[0], hi[2]],
        ],
        hi[1] - lo[1],
    );
    moved(&t, [0.0, lo[1], 0.0])
}

/// A sphere about the origin in `n` steps round and `n / 2` from pole to
/// pole.
pub fn sphere(r: f64, n: usize) -> Vec<Tri> {
    let rings = n / 2;
    let p = |i: usize, j: usize| {
        let (cz, sz) = unit(180.0 * j as f64 / rings as f64);
        // The poles are one point, and the last column is the first.
        let sz = if j == 0 || j == rings { 0.0 } else { sz };
        let (x, y) = unit(360.0 * (i % n) as f64 / n as f64);
        Point3::new(r * sz * x, r * sz * y, r * cz)
    };
    let mut t = Vec::new();
    for j in 0..rings {
        for i in 0..n {
            let (a, b) = (p(i, j), p(i + 1, j));
            let (c, d) = (p(i + 1, j + 1), p(i, j + 1));
            if j > 0 {
                t.push([a, c, b]);
            }
            if j + 1 < rings {
                t.push([a, d, c]);
            }
        }
    }
    t
}

/// A 60 × 40 × 20 block with a rectangular pocket 8 deep from (15, 10) to
/// (45, 30): the top is a frame of eight cells round the pocket.
pub fn pocket_block() -> Vec<Tri> {
    const X: [f64; 4] = [0.0, 15.0, 45.0, 60.0];
    const Y: [f64; 4] = [0.0, 10.0, 30.0, 40.0];
    const TOP: f64 = 20.0;
    const FLOOR: f64 = 12.0;
    let p = |i: usize, j: usize, z: f64| Point3::new(X[i], Y[j], z);
    let mut t = Vec::new();
    let mut quad = |a, b, c, d| t.extend([[a, b, c], [a, c, d]]);
    for i in 0..3 {
        for j in 0..3 {
            let z = if (i, j) == (1, 1) { FLOOR } else { TOP };
            quad(
                p(i, j, z),
                p(i + 1, j, z),
                p(i + 1, j + 1, z),
                p(i, j + 1, z),
            );
            quad(
                p(i, j, 0.0),
                p(i, j + 1, 0.0),
                p(i + 1, j + 1, 0.0),
                p(i + 1, j, 0.0),
            );
        }
    }
    // A wall from `lo` to `hi` along each step of a border, outside on the
    // right of `a` → `b`.
    let mut wall = |a: (usize, usize), b: (usize, usize), lo: f64, hi: f64| {
        quad(
            p(a.0, a.1, lo),
            p(b.0, b.1, lo),
            p(b.0, b.1, hi),
            p(a.0, a.1, hi),
        );
    };
    for k in 0..3 {
        wall((k, 0), (k + 1, 0), 0.0, TOP);
        wall((3, k), (3, k + 1), 0.0, TOP);
        wall((k + 1, 3), (k, 3), 0.0, TOP);
        wall((0, k + 1), (0, k), 0.0, TOP);
    }
    wall((2, 1), (1, 1), FLOOR, TOP);
    wall((2, 2), (2, 1), FLOOR, TOP);
    wall((1, 2), (2, 2), FLOOR, TOP);
    wall((1, 1), (1, 2), FLOOR, TOP);
    t
}

/// The triangles turned a quarter about X, so that Y becomes Z: an
/// [`extrude`]d part stands up.
pub fn upright(t: &[Tri]) -> Vec<Tri> {
    let go = |p: Point3| Point3::new(p.x(), -p.z(), p.y());
    t.iter().map(|x| x.map(go)).collect()
}

/// The triangles moved by `by`.
pub fn moved(t: &[Tri], by: [f64; 3]) -> Vec<Tri> {
    let go = |p: Point3| Point3::new(p.x() + by[0], p.y() + by[1], p.z() + by[2]);
    t.iter().map(|x| x.map(go)).collect()
}

/// The triangles as an imported mesh: coordinates as an STL file rounds
/// them, then welded.
pub fn mesh(t: &[Tri]) -> MeshBody {
    let round = |p: Point3| {
        let [x, y, z] = [p.x(), p.y(), p.z()].map(|v| f64::from(v as f32));
        Point3::new(x, y, z)
    };
    let soup: Vec<Point3> = t.iter().flatten().map(|&p| round(p)).collect();
    let rep = weld_points(&soup, 1e-4);
    let mut index = vec![0u32; soup.len()];
    let mut positions = Vec::new();
    for (i, &r) in rep.iter().enumerate() {
        if r as usize == i {
            index[i] = positions.len() as u32;
            positions.push(soup[i]);
        }
    }
    let tris: Vec<[u32; 3]> = rep
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| c.map(|k| index[k as usize]))
        .collect();
    let neighbours = adjacency(&tris).0;
    MeshBody {
        name: "mesh".into(),
        tol_model: 1e-4,
        positions,
        tris,
        neighbours,
    }
}

/// The triangles as a binary STL file.
pub fn stl(t: &[Tri]) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out.extend((t.len() as u32).to_le_bytes());
    for tri in t {
        out.extend([0u8; 12]);
        for p in tri {
            for v in [p.x(), p.y(), p.z()] {
                out.extend((v as f32).to_le_bytes());
            }
        }
        out.extend([0u8; 2]);
    }
    out
}

/// The outline of a body with a narrow horn as one closed cubic spline of
/// about 2.7 m, as a CAD program writes the border of a flat front.
pub fn horned() -> Curve3 {
    let poles: Vec<Point3> = [
        [0.0, 0.0],
        [400.0, -20.0],
        [800.0, 0.0],
        [820.0, 150.0],
        [600.0, 200.0],
        [560.0, 210.0],
        [540.0, 240.0],
        [560.0, 300.0],
        [640.0, 380.0],
        [650.0, 395.0],
        [640.0, 402.0],
        [600.0, 390.0],
        [480.0, 320.0],
        [420.0, 260.0],
        [300.0, 250.0],
        [100.0, 240.0],
        [0.0, 200.0],
        [-20.0, 100.0],
        [0.0, 0.0],
    ]
    .map(|[x, y]| Point3::new(x, y, 0.0))
    .to_vec();
    let spans = poles.len() - 3;
    let knots = [0.0; 3]
        .into_iter()
        .chain((0..=spans).map(|i| i as f64))
        .chain([spans as f64; 3])
        .collect();
    Curve3::BSpline(Arc::new(
        BSplineCurve3::new(3, knots, poles, None).expect("a valid spline"),
    ))
}

/// The flat face inside [`horned`], with its p-curve.
pub fn horned_face() -> BrepBody {
    let c = horned();
    let range = c.natural_range().expect("a spline has ends");
    let p = c.eval(range.lo);
    let frame = Frame::new(
        Point3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(1.0, 0.0, 0.0),
    );
    let mut b = BrepBody {
        name: "horned".into(),
        tol_model: 1e-6,
        surfaces: vec![Surface::Plane {
            frame: frame.expect("a valid frame"),
        }],
        vertices: vec![Vertex { p }],
        curves: vec![c],
        edges: vec![Edge {
            curve: Some(0),
            range,
            v0: 0,
            v1: 0,
        }],
        coedges: vec![Coedge {
            edge: 0,
            forward: true,
        }],
        loops: vec![Loop {
            outer: true,
            coedges: vec![0],
        }],
        faces: vec![Face {
            surface: 0,
            same_sense: true,
            loops: vec![0],
        }],
        shells: vec![Shell {
            faces: vec![0],
            closed: false,
        }],
        ..BrepBody::default()
    };
    crate::pcurve::compute(&mut b);
    b
}
