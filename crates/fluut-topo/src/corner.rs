// SPDX-License-Identifier: MIT OR Apache-2.0

//! The corners of a body as a height is tied to them (design D20 §4.2).
//!
//! In an exact body the number of a corner is the index of its vertex. The
//! vertices of a mesh come in the order of the file, so there the number is
//! a hash of the coordinates: the same corner has the same number in a file
//! written again, and a corner that moved has another one. The hash is of
//! the coordinates as the file has them, so ask the body in the model frame
//! and not a copy that was moved into a Setup.

use crate::BrepBody;
use fluut_geom::Point3;

fn hash(p: Point3) -> u32 {
    let mix = |h: u64, v: u64| {
        let x = (h ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        x ^ (x >> 32)
    };
    // Adding zero turns -0 into 0.
    let h = [p.x(), p.y(), p.z()]
        .iter()
        .fold(0x243f_6a88_85a3_08d3, |h, v| mix(h, (v + 0.0).to_bits()));
    // The high half: a round coordinate has zeros in its low bits, and
    // then only the high bits of the product know it.
    (h >> 32) as u32
}

impl BrepBody {
    /// The number of corner `v` (an index into `vertices`) in its id.
    pub fn corner_id(&self, v: u32) -> u32 {
        if self.from_mesh {
            hash(self.vertices[v as usize].p)
        } else {
            v
        }
    }

    /// The corner with number `id`. `None` when there is none, and also when
    /// two places of a mesh have the same number by chance: then nobody can
    /// say which one was meant.
    pub fn pick_corner(&self, id: u32) -> Option<u32> {
        if !self.from_mesh {
            return ((id as usize) < self.vertices.len()).then_some(id);
        }
        let mut with_id = (0u32..)
            .zip(&self.vertices)
            .filter(|(_, v)| hash(v.p) == id);
        let (first, v) = with_id.next()?;
        with_id.all(|(_, w)| w.p == v.p).then_some(first)
    }

    /// The faces that meet at corner `v`, as a user picks them: each number
    /// of [`BrepBody::pick_id`] once, ascending.
    pub fn corner_faces(&self, v: u32) -> Vec<u32> {
        let at = |c: &u32| {
            let e = &self.edges[self.coedges[*c as usize].edge as usize];
            e.v0 == v || e.v1 == v
        };
        let meets = |f: &u32| {
            (self.faces[*f as usize].loops.iter())
                .any(|&l| self.loops[l as usize].coedges.iter().any(at))
        };
        let mut out: Vec<u32> = (0..self.faces.len() as u32)
            .filter(meets)
            .map(|f| self.pick_id(f))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The corners where exactly the faces `faces` meet, which are sorted
    /// numbers as of [`BrepBody::corner_faces`].
    pub fn corners_between(&self, faces: &[u32]) -> Vec<u32> {
        let mut meet: Vec<Vec<u32>> = vec![Vec::new(); self.vertices.len()];
        for (f, face) in (0u32..).zip(&self.faces) {
            let pick = self.pick_id(f);
            for &l in &face.loops {
                for &c in &self.loops[l as usize].coedges {
                    let e = &self.edges[self.coedges[c as usize].edge as usize];
                    for v in [e.v0, e.v1] {
                        let m = &mut meet[v as usize];
                        if !m.contains(&pick) {
                            m.push(pick);
                        }
                    }
                }
            }
        }
        (0u32..)
            .zip(&mut meet)
            .filter_map(|(v, m)| {
                m.sort_unstable();
                (m[..] == *faces).then_some(v)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::BrepBody;
    use crate::Vertex;
    use fluut_geom::Point3;

    fn vertex(x: f64, y: f64, z: f64) -> Vertex {
        Vertex {
            p: Point3::new(x, y, z),
        }
    }

    #[test]
    fn a_corner_of_an_exact_body_is_known_by_its_index() {
        let b = BrepBody {
            vertices: vec![vertex(0.0, 0.0, 0.0), vertex(1.0, 2.0, 3.0)],
            ..BrepBody::default()
        };
        assert_eq!([b.corner_id(0), b.corner_id(1)], [0, 1]);
        assert_eq!(b.pick_corner(1), Some(1));
        assert_eq!(b.pick_corner(2), None);
    }

    #[test]
    fn a_corner_of_a_mesh_is_known_by_its_place() {
        let mesh = |v: Vec<Vertex>| BrepBody {
            vertices: v,
            from_mesh: true,
            ..BrepBody::default()
        };
        let (p, q) = (vertex(0.0, 5.0, 0.0), vertex(1.0, 2.0, 3.0));
        let a = mesh(vec![p.clone(), q.clone()]);
        let b = mesh(vec![q.clone(), p.clone()]);
        assert_eq!(a.corner_id(0), b.corner_id(1));
        assert_ne!(a.corner_id(0), a.corner_id(1));
        assert_eq!(b.pick_corner(a.corner_id(0)), Some(1));
        // -0 is 0, and a place that is there twice is one place.
        let c = mesh(vec![vertex(-0.0, 5.0, 0.0), p, q]);
        assert_eq!(c.pick_corner(a.corner_id(0)), Some(0));
        assert_eq!(
            a.pick_corner(mesh(vec![vertex(0.0, 5.0, 1e-9)]).corner_id(0)),
            None
        );
    }

    #[test]
    fn corners_at_round_places_have_their_own_numbers() {
        let at = |i: u32| f64::from(i) * 2.5 - 20.0;
        let all =
            (0..16u32).flat_map(|x| (0..16u32).flat_map(move |y| (0..16).map(move |z| (x, y, z))));
        let b = BrepBody {
            vertices: all.map(|(x, y, z)| vertex(at(x), at(y), at(z))).collect(),
            from_mesh: true,
            ..BrepBody::default()
        };
        for v in 0..b.vertices.len() as u32 {
            assert_eq!(
                b.pick_corner(b.corner_id(v)),
                Some(v),
                "{:?}",
                b.vertices[v as usize]
            );
        }
    }
}
