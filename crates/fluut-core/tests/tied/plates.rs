// SPDX-License-Identifier: MIT OR Apache-2.0

//! Plates with pockets for the tests of tied heights: as a STEP file, as an
//! exchange file with named faces and as a mesh, each with its faces in any
//! order.

use crate::craftx::{Craftx, Face};
use crate::step::{Profile, Writer};
use fluut_geom::Point3;
use fluut_topo::synth::{self, Tri};

#[derive(Copy, Clone, PartialEq, Debug)]
pub enum File {
    Step,
    Named,
    Mesh,
}

impl File {
    pub const ALL: [File; 3] = [File::Step, File::Named, File::Mesh];

    pub fn name(self) -> &'static str {
        match self {
            File::Step => "part.step",
            File::Named => "part.craftx",
            File::Mesh => "part.stl",
        }
    }
}

/// A plate of 100 × 40 mm, `top` high, with room for four equal pockets side
/// by side.
#[derive(Clone, PartialEq, Debug)]
pub struct Plate {
    pub top: f64,
    /// The Z of the floor of the pocket in each place, if there is one.
    pub floors: [Option<f64>; 4],
}

/// What a level thing of the plate belongs to.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Part {
    Bottom,
    Top,
    Floor(usize),
}

pub fn pocket(k: usize) -> [f64; 4] {
    let x = 5.0 + 24.0 * k as f64;
    [x, 10.0, x + 18.0, 30.0]
}

impl Plate {
    /// What `points` of the plate belong to, if they are level.
    pub fn part_of(&self, points: &[Point3]) -> Option<Part> {
        let z = points[0].z();
        if points.iter().any(|p| (p.z() - z).abs() > 1e-9) {
            return None;
        }
        if z == 0.0 {
            return Some(Part::Bottom);
        }
        if z == self.top {
            return Some(Part::Top);
        }
        let inside = |k: &usize| {
            let [x0, y0, x1, y1] = pocket(*k);
            let on = |p: &Point3| {
                let (x, y) = (p.x(), p.y());
                x > x0 - 1e-6 && x < x1 + 1e-6 && y > y0 - 1e-6 && y < y1 + 1e-6
            };
            self.floors[*k] == Some(z) && points.iter().all(on)
        };
        (0..4).find(inside).map(Part::Floor)
    }

    /// The Z of `part`; `None` when it is gone.
    pub fn z(&self, part: Part) -> Option<f64> {
        match part {
            Part::Bottom => Some(0.0),
            Part::Top => Some(self.top),
            Part::Floor(k) => self.floors[k],
        }
    }

    /// The file, with the blocks of its faces in the order `order`, a
    /// permutation of 0..6.
    pub fn bytes(&self, file: File, order: &[usize]) -> Vec<u8> {
        match file {
            File::Mesh => synth::stl(&self.mesh(order)),
            File::Step => self.step(order).0.into_bytes(),
            File::Named => {
                let (text, names) = self.step(order);
                let faces = (0u32..).zip(&names).map(|(i, n)| Face::new(i, n));
                // The revision tells the files apart, as in a real one.
                let rev = order.iter().fold(1, |r, k| r * 7 + *k as u32);
                Craftx::new(text, faces.collect(), rev).bytes()
            }
        }
    }

    fn step(&self, order: &[usize]) -> (String, Vec<String>) {
        let mut w = Writer::new([0.0; 3]);
        let mut names = Vec::new();
        let outer = Profile::rect(0.0, 0.0, 100.0, 40.0);
        let floor = |k: usize| {
            let [x0, y0, x1, y1] = pocket(k);
            Profile::rect(x0, y0, x1, y1)
        };
        // Run the other way round, so that two faces share each edge.
        let back = |p: Profile| Profile {
            pts: p.pts.into_iter().rev().collect(),
            kinds: p.kinds,
        };
        let hole = |k: usize| back(floor(k));
        let walls = |f: &str| [1, 2, 3, 4].map(|i| format!("{f}:side:l{i}"));
        for &o in order {
            match o {
                4 => {
                    w.walls(&outer, 0.0, self.top, true);
                    names.extend(walls("F1"));
                }
                5 => {
                    let holes = (0..4).filter(|k| self.floors[*k].is_some());
                    let holes: Vec<Profile> = holes.map(hole).collect();
                    w.cap(&back(outer.clone()), &[], 0.0, false);
                    w.cap(&outer, &holes, self.top, true);
                    names.extend(["F1:bottom".to_owned(), "F1:top".to_owned()]);
                }
                k => {
                    let Some(z) = self.floors[k] else { continue };
                    let f = format!("P{k}");
                    w.cap(&floor(k), &[], z, true);
                    w.walls(&hole(k), z, self.top, true);
                    names.push(format!("{f}:floor"));
                    names.extend(walls(&f));
                }
            }
        }
        (w.finish("plate"), names)
    }

    /// The triangles of a grid of cells, each as high as its floor.
    fn mesh(&self, order: &[usize]) -> Vec<Tri> {
        let mut xs = vec![0.0, 100.0];
        for k in 0..4 {
            xs.extend([pocket(k)[0], pocket(k)[2]]);
        }
        xs.sort_by(f64::total_cmp);
        let ys = [0.0, 10.0, 30.0, 40.0];
        let (nx, ny) = (xs.len() - 1, ys.len() - 1);
        let high = |i: usize, j: usize| {
            let k = (0..4).find(|k| pocket(*k)[0] == xs[i] && j == 1);
            k.and_then(|k| self.floors[k]).unwrap_or(self.top)
        };
        let p = Point3::new;
        let mut t: Vec<Tri> = Vec::new();
        let mut quad = |a: Point3, b: Point3, c: Point3, d: Point3| {
            t.extend([[a, b, c], [a, c, d]]);
        };
        // A wall from `a` to `b`, seen from its right side.
        let mut upright = |a: [f64; 2], b: [f64; 2], lo: f64, hi: f64| {
            let at = |q: [f64; 2], z| p(q[0], q[1], z);
            quad(at(a, lo), at(b, lo), at(b, hi), at(a, hi));
        };
        for i in 0..nx {
            for j in 0..ny {
                let (x0, x1, y0, y1) = (xs[i], xs[i + 1], ys[j], ys[j + 1]);
                let h = high(i, j);
                // Towards lower X and Y: the neighbour, or the outside at 0.
                let left = if i == 0 { 0.0 } else { high(i - 1, j) };
                let front = if j == 0 { 0.0 } else { high(i, j - 1) };
                if h > left {
                    upright([x0, y1], [x0, y0], left, h);
                } else if left > h {
                    upright([x0, y0], [x0, y1], h, left);
                }
                if h > front {
                    upright([x0, y0], [x1, y0], front, h);
                } else if front > h {
                    upright([x1, y0], [x0, y0], h, front);
                }
                if i + 1 == nx {
                    upright([x1, y0], [x1, y1], 0.0, h);
                }
                if j + 1 == ny {
                    upright([x1, y1], [x0, y1], 0.0, h);
                }
            }
        }
        for i in 0..nx {
            for j in 0..ny {
                let (x0, x1, y0, y1) = (xs[i], xs[i + 1], ys[j], ys[j + 1]);
                let h = high(i, j);
                quad(p(x0, y0, h), p(x1, y0, h), p(x1, y1, h), p(x0, y1, h));
                quad(p(x0, y0, 0.), p(x0, y1, 0.), p(x1, y1, 0.), p(x1, y0, 0.));
            }
        }
        // Another order, and other first corners.
        let n = t.len();
        let step = [1, 5, 7, 11][order[0] % 4];
        let step = if n.is_multiple_of(step) { 1 } else { step };
        (0..n)
            .map(|i| {
                let [a, b, c] = t[(i * step + order[1]) % n];
                [[a, b, c], [b, c, a], [c, a, b]][order[2] % 3]
            })
            .collect()
    }
}
