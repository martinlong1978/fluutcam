// SPDX-License-Identifier: MIT OR Apache-2.0

//! Selectable faces of a mesh body (design D03 §1.2, CH-06).
//!
//! A mesh has one planar face per triangle, so a user would have to pick
//! hundreds of them for one flat. [`Regions`] groups the triangles at
//! import, so that one pick takes a whole flat, hole wall or blend, as on a
//! STEP face.
//!
//! The rule:
//!
//! 1. **Patches.** Triangles that share an edge and lie in one plane (within
//!    [`PLANE_TOL`], and 0.25 degrees for the normals) form a patch. The
//!    largest triangle left starts each patch, so the order of the triangles
//!    in the file does not matter.
//! 2. **Flats.** A patch is a flat of its own when the surface bends only at
//!    its border: across its smooth border edges it reaches at least three
//!    times as far as the facet beyond, and the surface turns by at least
//!    half a degree. A facet of a curved wall is as wide as its neighbours,
//!    so it is no flat.
//! 3. **The rest** is joined across every edge where the surface turns by
//!    less than 25 degrees.
//!
//! What it cannot tell apart: curved surfaces that blend into each other
//! without a crease (a cylinder and the fillet at its foot), two flats less
//! than 25 degrees apart that meet directly, and a flat that is narrower
//! than three facets of the blend beside it. A curve meshed in steps of more
//! than 25 degrees falls into one region per facet, and a region ends at an
//! open edge or at one that more than two triangles use.

use crate::brep::BrepBody;
use crate::mesh::{NONE, adjacency};
use fluut_geom::{Frame, Point3, Surface, UnitVec3, Vec3};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// The farthest a vertex of a flat patch stands off its plane, mm. STL
/// coordinates are 32-bit and welded within 1e-4 mm, so a plane that is not
/// parallel to an axis is never exact.
pub const PLANE_TOL: f64 = 5e-3;
/// Cosine of the most (0.25 degrees) a triangle of a patch may lean.
const COPLANAR_COS: f64 = 0.999_990_480_720_734_3;
/// Cosine of the least turn (0.5 degrees) at the border of a flat. A mesh
/// finer than that bends inside its patches as much as between them, so
/// their size says nothing.
const STEP_COS: f64 = 0.999_961_923_064_171_3;
/// Cosine of the turn (25 degrees) from which an edge is sharp. Not a round
/// part of a turn on purpose: the facets of an 18-sided cylinder meet at
/// exactly 20 degrees and those of a 12-sided one at 30, and rounding in the
/// file would put some of their edges on either side of such a limit.
pub const SMOOTH_COS: f64 = 0.906_307_787_036_65;
/// How many times wider than the facets beyond its border a flat is.
const WIDE: f64 = 3.0;
/// The share of a flat's smooth border that may miss the rule, for the odd
/// sliver beside it.
const MISS: f64 = 0.02;

/// The triangles of a mesh body in selectable groups. Empty for a body that
/// is not a mesh.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Regions {
    /// Region of each face (triangle).
    of: Vec<u32>,
    /// Faces by region, ascending in each; region `r` has
    /// `faces[start[r]..start[r + 1]]`.
    faces: Vec<u32>,
    start: Vec<u32>,
    flat: Vec<bool>,
    ids: Vec<u32>,
    /// `(id, region)`, sorted.
    by_id: Vec<(u32, u32)>,
}

impl Regions {
    /// The number of regions, in the order of their first triangle.
    pub fn len(&self) -> usize {
        self.flat.len()
    }

    pub fn is_empty(&self) -> bool {
        self.flat.is_empty()
    }

    /// The region of face `f`.
    pub fn of(&self, f: u32) -> u32 {
        self.of[f as usize]
    }

    /// The faces of region `r`, ascending.
    pub fn faces(&self, r: u32) -> &[u32] {
        let r = r as usize;
        &self.faces[self.start[r] as usize..self.start[r + 1] as usize]
    }

    /// Whether region `r` lies in one plane (within [`PLANE_TOL`]).
    pub fn is_flat(&self, r: u32) -> bool {
        self.flat[r as usize]
    }

    /// The persistent number of region `r`: a hash of its triangles. It
    /// depends neither on their order in the file nor on the other regions,
    /// and changes when the region does, so a stored pick finds the same
    /// region or none (D03 §1.2).
    pub fn id(&self, r: u32) -> u32 {
        self.ids[r as usize]
    }

    /// The region with persistent number `id`.
    pub fn find(&self, id: u32) -> Option<u32> {
        let i = self.by_id.binary_search_by_key(&id, |x| x.0).ok()?;
        Some(self.by_id[i].1)
    }

    /// Groups `tris`. Every triangle must have a plane (not zero area).
    pub fn group(p: &[Point3], tris: &[[u32; 3]]) -> Regions {
        if tris.is_empty() {
            return Regions::default();
        }
        let m = Facets::new(p, tris);
        let patches = Patches::new(&m);
        let mut hulls = vec![Vec::new(); patches.len()];
        let flat: Vec<bool> = (0..patches.len() as u32)
            .map(|q| patches.is_flat(&m, q, &mut hulls))
            .collect();
        let mut parent: Vec<u32> = (0..patches.len() as u32).collect();
        for t in 0..tris.len() as u32 {
            let a = patches.of[t as usize];
            m.each_neighbour(t, |u| {
                let b = patches.of[u as usize];
                if a != b
                    && !flat[a as usize]
                    && !flat[b as usize]
                    && patches.normal(&m, t).dot(patches.normal(&m, u)) > SMOOTH_COS
                {
                    union(&mut parent, a, b);
                }
            });
        }
        // Regions in the order of their first triangle.
        let mut index = vec![NONE; patches.len()];
        let mut n = 0;
        let of: Vec<u32> = patches
            .of
            .iter()
            .map(|&q| {
                let root = find(&mut parent, q) as usize;
                if index[root] == NONE {
                    index[root] = n;
                    n += 1;
                }
                index[root]
            })
            .collect();
        Regions::build(&m, of, n as usize)
    }

    fn build(m: &Facets, of: Vec<u32>, n: usize) -> Regions {
        let mut start = vec![0u32; n + 1];
        for &r in &of {
            start[r as usize + 1] += 1;
        }
        for r in 0..n {
            start[r + 1] += start[r];
        }
        let mut at = start.clone();
        let mut faces = vec![0u32; of.len()];
        for (f, &r) in of.iter().enumerate() {
            faces[at[r as usize] as usize] = f as u32;
            at[r as usize] += 1;
        }
        let group = |r: usize| &faces[start[r] as usize..start[r + 1] as usize];
        let flat = (0..n).map(|r| m.is_plane(group(r))).collect();
        let mut by_id: Vec<(u32, u32)> = Vec::with_capacity(n);
        let mut ids = Vec::with_capacity(n);
        // Two regions with one hash (doubled triangles, or chance) take the
        // next free numbers, the first region first.
        let mut taken = BTreeSet::new();
        for r in 0..n {
            let mut id = m.hash(group(r));
            while !taken.insert(id) {
                id = id.wrapping_add(1);
            }
            ids.push(id);
            by_id.push((id, r as u32));
        }
        by_id.sort_unstable();
        Regions {
            of,
            faces,
            start,
            flat,
            ids,
            by_id,
        }
    }
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

fn union(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (find(parent, a), find(parent, b));
    parent[a.max(b) as usize] = a.min(b);
}

/// The triangles with their planes and neighbours.
struct Facets<'a> {
    p: &'a [Point3],
    tris: &'a [[u32; 3]],
    normals: Vec<Vec3>,
    /// Twice the area.
    size: Vec<f64>,
    /// Too thin for its normal to mean anything.
    sliver: Vec<bool>,
    /// Across each edge, or [`NONE`].
    nb: Vec<[u32; 3]>,
    /// Neighbours across an edge that other triangles meet in pieces.
    split: BTreeMap<u32, Vec<u32>>,
}

impl<'a> Facets<'a> {
    fn new(p: &'a [Point3], tris: &'a [[u32; 3]]) -> Facets<'a> {
        let n = tris.len();
        let mut normals = Vec::with_capacity(n);
        let mut size = Vec::with_capacity(n);
        let mut sliver = Vec::with_capacity(n);
        for t in tris {
            let [a, b, c] = t.map(|v| p[v as usize]);
            let x = (b - a).cross(c - a);
            let len = x.length();
            let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
            let height = len / longest;
            normals.push(x * (1.0 / len));
            size.push(len);
            sliver.push(height < PLANE_TOL && height < 0.1 * longest);
        }
        let (nb, counts) = adjacency(tris);
        let split = if counts.open > 0 {
            split_edges(p, tris, &nb)
        } else {
            BTreeMap::new()
        };
        Facets {
            p,
            tris,
            normals,
            size,
            sliver,
            nb,
            split,
        }
    }

    fn each_neighbour(&self, t: u32, mut f: impl FnMut(u32)) {
        for u in self.nb[t as usize] {
            if u != NONE {
                f(u);
            }
        }
        if !self.split.is_empty()
            && let Some(v) = self.split.get(&t)
        {
            v.iter().for_each(|&u| f(u));
        }
    }

    fn corners(&self, t: u32) -> [Point3; 3] {
        self.tris[t as usize].map(|v| self.p[v as usize])
    }

    /// Whether the triangles lie in one plane.
    fn is_plane(&self, tris: &[u32]) -> bool {
        let mut area = Vec3::new(0.0, 0.0, 0.0);
        let mut total = 0.0;
        let mut mid = Vec3::new(0.0, 0.0, 0.0);
        for &t in tris {
            let s = self.size[t as usize];
            area += self.normals[t as usize] * s;
            total += s;
            for q in self.corners(t) {
                mid += q.to_vec() * (s / 3.0);
            }
        }
        // All one way: the sum is as long as its parts.
        let len = area.length();
        if len < 0.999 * total {
            return false;
        }
        let (n, mid) = (area * (1.0 / len), mid * (1.0 / total));
        tris.iter().all(|&t| {
            self.corners(t)
                .iter()
                .all(|q| (q.to_vec() - mid).dot(n).abs() <= PLANE_TOL)
        })
    }

    /// A hash of the triangles: of their corners' coordinates, whichever
    /// corner comes first and in whichever order the triangles come.
    fn hash(&self, tris: &[u32]) -> u32 {
        let mix = |h: u64, v: u64| {
            let x = (h ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            x ^ (x >> 32)
        };
        let sum = tris.iter().fold(0u64, |sum, &t| {
            // Adding zero turns -0 into 0.
            let c = self
                .corners(t)
                .map(|q| [q.x(), q.y(), q.z()].map(|v| (v + 0.0).to_bits()));
            let first = (0..3).min_by_key(|&k| c[k]).unwrap_or(0);
            let h = (0..3)
                .flat_map(|k| c[(first + k) % 3])
                .fold(0x243f_6a88_85a3_08d3, mix);
            sum.wrapping_add(h)
        });
        let h = mix(sum, tris.len() as u64);
        (h ^ (h >> 32)) as u32
    }
}

/// The edges `a → b` of `edges` that others run back along in pieces,
/// `b → c → a` with `c` on the edge: a T-junction, as a triangle of zero
/// area that was dropped leaves behind. Gives the index of the edge and of
/// its pieces. `edges` is sorted.
fn split_runs(p: impl Fn(u32) -> Point3, edges: &[(u32, u32)]) -> Vec<(usize, Vec<usize>)> {
    let mut out = Vec::new();
    for (i, &(a, b)) in edges.iter().enumerate() {
        let (pa, pb) = (p(a), p(b));
        let len = pa.distance(pb);
        let mut at = b;
        let mut run = Vec::new();
        while at != a {
            let from = edges.partition_point(|e| e.0 < at);
            // The nearest next point on the way back to `a`.
            let left = p(at).distance(pa);
            let next = edges[from..]
                .iter()
                .take_while(|e| e.0 == at)
                .enumerate()
                .filter_map(|(k, &(_, c))| {
                    let pc = p(c);
                    let (da, db) = (pc.distance(pa), pc.distance(pb));
                    // On the segment: the way over `c` is no longer.
                    let on = da < left && da + db - len <= PLANE_TOL * PLANE_TOL / len;
                    on.then_some((da, from + k, c))
                })
                .max_by(|x, y| x.0.total_cmp(&y.0));
            let Some((_, k, c)) = next else { break };
            run.push(k);
            at = c;
        }
        if at == a && run.len() > 1 {
            out.push((i, run));
        }
    }
    out
}

/// For each triangle with an open edge that others meet in pieces, or with
/// such a piece: the triangles on the other side.
fn split_edges(p: &[Point3], tris: &[[u32; 3]], nb: &[[u32; 3]]) -> BTreeMap<u32, Vec<u32>> {
    let mut open: Vec<((u32, u32), u32)> = Vec::new();
    for (t, tri) in tris.iter().enumerate() {
        for k in 0..3 {
            if nb[t][k] == NONE {
                open.push(((tri[k], tri[(k + 1) % 3]), t as u32));
            }
        }
    }
    open.sort_unstable();
    let edges: Vec<(u32, u32)> = open.iter().map(|x| x.0).collect();
    let mut out: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (i, run) in split_runs(|v| p[v as usize], &edges) {
        for k in run {
            out.entry(open[i].1).or_default().push(open[k].1);
            out.entry(open[k].1).or_default().push(open[i].1);
        }
    }
    out
}

/// Triangles in common planes.
struct Patches {
    /// Patch of each triangle.
    of: Vec<u32>,
    /// Triangles by patch, as in [`Regions`].
    tris: Vec<u32>,
    start: Vec<u32>,
    normals: Vec<Vec3>,
}

impl Patches {
    fn new(m: &Facets) -> Patches {
        let n = m.tris.len();
        // The largest first, as its plane is the surest; slivers last.
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_unstable_by(|&a, &b| {
            let (i, j) = (a as usize, b as usize);
            m.sliver[i]
                .cmp(&m.sliver[j])
                .then(m.size[j].total_cmp(&m.size[i]))
                .then(a.cmp(&b))
        });
        let mut s = Patches {
            of: vec![NONE; n],
            tris: Vec::with_capacity(n),
            start: vec![0],
            normals: Vec::new(),
        };
        for seed in order {
            if s.of[seed as usize] != NONE {
                continue;
            }
            let q = s.normals.len() as u32;
            let nrm = m.normals[seed as usize];
            let o = m.corners(seed)[0];
            s.of[seed as usize] = q;
            s.tris.push(seed);
            let mut k = s.tris.len() - 1;
            while k < s.tris.len() {
                let t = s.tris[k];
                k += 1;
                m.each_neighbour(t, |u| {
                    let i = u as usize;
                    if s.of[i] == NONE
                        && (m.sliver[i] || m.normals[i].dot(nrm) >= COPLANAR_COS)
                        && m.corners(u)
                            .iter()
                            .all(|c| (*c - o).dot(nrm).abs() <= PLANE_TOL)
                    {
                        s.of[i] = q;
                        s.tris.push(u);
                    }
                });
            }
            s.normals.push(nrm);
            s.start.push(s.tris.len() as u32);
        }
        s
    }

    fn len(&self) -> usize {
        self.normals.len()
    }

    fn tris(&self, q: u32) -> &[u32] {
        let q = q as usize;
        &self.tris[self.start[q] as usize..self.start[q + 1] as usize]
    }

    /// The normal of triangle `t`, or of its patch when it is too thin to
    /// have one of its own.
    fn normal(&self, m: &Facets, t: u32) -> Vec3 {
        if m.sliver[t as usize] {
            self.normals[self.of[t as usize] as usize]
        } else {
            m.normals[t as usize]
        }
    }

    /// How far patch `q` reaches from its edge `a`–`b`: from the corners of
    /// its convex `hull`.
    fn reach(&self, m: &Facets, q: u32, hull: &[u32], a: Point3, b: Point3) -> f64 {
        let Some(side) = UnitVec3::new(self.normals[q as usize].cross(b - a)) else {
            return 0.0;
        };
        hull.iter()
            .map(|&v| (m.p[v as usize] - a).dot(side.get()).abs())
            .fold(0.0, f64::max)
    }

    /// The corners of the convex hull of patch `q` in its plane, worked out
    /// once: a large flat has a border edge for each of many facets.
    fn hull<'h>(&self, m: &Facets, q: u32, hulls: &'h mut [Vec<u32>]) -> &'h [u32] {
        let h = &mut hulls[q as usize];
        if h.is_empty() {
            *h = self.hull_of(m, q);
        }
        h
    }

    fn hull_of(&self, m: &Facets, q: u32) -> Vec<u32> {
        let tris = self.tris(q);
        if let [t] = tris {
            return m.tris[*t as usize].to_vec();
        }
        let n = self.normals[q as usize];
        // Drop the axis the plane faces most.
        let (nx, ny, nz) = (n.x().abs(), n.y().abs(), n.z().abs());
        let at = |v: u32| {
            let c = m.p[v as usize];
            if nz >= nx && nz >= ny {
                (c.x(), c.y(), v)
            } else if ny >= nx {
                (c.x(), c.z(), v)
            } else {
                (c.y(), c.z(), v)
            }
        };
        let mut vs: Vec<(f64, f64, u32)> = tris
            .iter()
            .flat_map(|&t| m.tris[t as usize])
            .map(at)
            .collect();
        vs.sort_unstable_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.2.cmp(&b.2))
        });
        vs.dedup_by_key(|v| v.2);
        let mut out = half_hull(vs.iter());
        out.extend(half_hull(vs.iter().rev()));
        out
    }

    /// Whether patch `q` is a flat face and not a facet of a curved one
    /// (rule 2 of the module). One triangle alone is never called a flat:
    /// in a mesh that was thinned out every triangle is a patch.
    fn is_flat(&self, m: &Facets, q: u32, hulls: &mut [Vec<u32>]) -> bool {
        let tris = self.tris(q);
        if tris.len() < 2 {
            return false;
        }
        let nrm = self.normals[q as usize];
        // The smooth border edges.
        let mut border: Vec<(u32, Point3, Point3)> = Vec::new();
        let mut total = 0.0;
        for &t in tris {
            let c = m.corners(t);
            for (k, &u) in m.nb[t as usize].iter().enumerate() {
                if u == NONE || self.of[u as usize] == q || nrm.dot(self.normal(m, u)) <= SMOOTH_COS
                {
                    continue;
                }
                let (a, b) = (c[k], c[(k + 1) % 3]);
                total += a.distance(b);
                border.push((u, a, b));
            }
        }
        if border.is_empty() {
            return true;
        }
        let mut miss = 0.0;
        for (u, a, b) in border {
            let o = self.of[u as usize];
            let turns = nrm.dot(self.normal(m, u)) <= STEP_COS;
            let mut reach = |q| self.reach(m, q, self.hull(m, q, hulls), a, b);
            if !turns || reach(q) < WIDE * reach(o) {
                miss += a.distance(b);
                if miss > MISS * total {
                    return false;
                }
            }
        }
        true
    }
}

/// One side of the convex hull of sorted points, without its last point.
fn half_hull<'a>(it: impl Iterator<Item = &'a (f64, f64, u32)>) -> Vec<u32> {
    let mut out: Vec<(f64, f64, u32)> = Vec::new();
    for &v in it {
        while let [.., a, b] = out[..] {
            if (b.0 - a.0) * (v.1 - a.1) - (b.1 - a.1) * (v.0 - a.0) > 0.0 {
                break;
            }
            out.pop();
        }
        out.push(v);
    }
    out.pop();
    out.into_iter().map(|v| v.2).collect()
}

/// What a user picks as one face: the number in its id (`f-<stem>.<id>`) and
/// the faces of the body it stands for.
#[derive(Debug, Clone, PartialEq)]
pub struct PickFace<'a> {
    pub id: u32,
    pub faces: Cow<'a, [u32]>,
}

impl BrepBody {
    /// The faces a user picks, in order: every face of an exact body by its
    /// index, every region of a mesh by its persistent number.
    pub fn pick_faces(&self) -> impl Iterator<Item = PickFace<'_>> {
        let n = if self.regions.is_empty() {
            self.faces.len()
        } else {
            self.regions.len()
        };
        (0..n as u32).map(|i| {
            if self.regions.is_empty() {
                PickFace {
                    id: i,
                    faces: Cow::Owned(vec![i]),
                }
            } else {
                PickFace {
                    id: self.regions.id(i),
                    faces: Cow::Borrowed(self.regions.faces(i)),
                }
            }
        })
    }

    /// The face a user picks as number `id`.
    pub fn pick_face(&self, id: u32) -> Option<PickFace<'_>> {
        let faces = if self.regions.is_empty() {
            ((id as usize) < self.faces.len()).then(|| Cow::Owned(vec![id]))?
        } else {
            Cow::Borrowed(self.regions.faces(self.regions.find(id)?))
        };
        Some(PickFace { id, faces })
    }

    /// The number of the pick that face `f` belongs to.
    pub fn pick_id(&self, f: u32) -> u32 {
        if self.regions.is_empty() {
            f
        } else {
            self.regions.id(self.regions.of(f))
        }
    }

    /// The surface of a picked face, and whether its normal is the
    /// surface's: the plane of a flat region of a mesh, and `None` for a
    /// curved one.
    pub fn pick_surface(&self, pick: &PickFace<'_>) -> Option<(Cow<'_, Surface>, bool)> {
        let face = self.faces.get(*pick.faces.first()? as usize)?;
        let surface = self.surfaces.get(face.surface as usize)?;
        if self.regions.is_empty() {
            return Some((Cow::Borrowed(surface), face.same_sense));
        }
        let r = self.regions.find(pick.id)?;
        let Surface::Plane { frame } = surface else {
            return None;
        };
        if !self.regions.is_flat(r) {
            return None;
        }
        let (o, n) = plane(self, &pick.faces)?;
        let frame = Frame::new(o, n.get(), frame.x.get())?;
        Some((Cow::Owned(Surface::plane(frame)), true))
    }
}

/// For each edge of a mesh body, whether it borders a pick: two different
/// regions meet at it, or it is open or used by more than two triangles.
pub fn border_edges(b: &BrepBody) -> Vec<bool> {
    let mut uses = vec![(0u8, NONE); b.edges.len()];
    let mut out = vec![false; b.edges.len()];
    for f in 0..b.faces.len() as u32 {
        let pick = b.pick_id(f);
        for &l in &b.faces[f as usize].loops {
            for &c in &b.loops[l as usize].coedges {
                let e = b.coedges[c as usize].edge as usize;
                let (n, first) = &mut uses[e];
                if *n == 0 {
                    *first = pick;
                } else if *first != pick {
                    out[e] = true;
                }
                *n = n.saturating_add(1);
            }
        }
    }
    for (o, (n, _)) in out.iter_mut().zip(uses) {
        *o |= n != 2;
    }
    out
}

/// A point of a group of mesh faces and the sum of their areas as vectors,
/// each towards the side its loop runs counter-clockwise on.
fn area(b: &BrepBody, faces: &[u32]) -> Option<(Point3, Vec3)> {
    let corner = |c: u32| b.vertices[b.coedge_ends(c).0 as usize].p;
    let mut sum = Vec3::new(0.0, 0.0, 0.0);
    let mut first = None;
    for &f in faces {
        for &l in &b.faces[f as usize].loops {
            if let [x, y, z] = b.loops[l as usize].coedges[..] {
                let (p, q, r) = (corner(x), corner(y), corner(z));
                sum += (q - p).cross(r - p);
                first.get_or_insert(p);
            }
        }
    }
    Some((first?, sum))
}

/// The plane of a group of mesh faces: a point of it and its outward unit
/// normal, from their areas. `None` when they cancel out.
pub fn plane(b: &BrepBody, faces: &[u32]) -> Option<(Point3, UnitVec3)> {
    let (p, sum) = area(b, faces)?;
    // The loops of a mirrored body run clockwise; its surfaces still face
    // out.
    let out: f64 = faces
        .iter()
        .map(
            |&f| match &b.surfaces[b.faces[f as usize].surface as usize] {
                Surface::Plane { frame } => frame.z.dot(sum),
                _ => 0.0,
            },
        )
        .sum();
    Some((p, UnitVec3::new(if out < 0.0 { -sum } else { sum })?))
}

/// The border of a group of mesh faces as closed polylines (the last point
/// is not repeated), with the faces on the left seen from outside: the
/// outer loops, and the holes the other way round. Points on a straight run
/// are left out.
pub fn outline(b: &BrepBody, faces: &[u32]) -> Vec<Vec<Point3>> {
    rings(b, faces)
        .iter()
        .map(|r| {
            let ring: Vec<Point3> = r.iter().map(|s| b.vertices[s.0 as usize].p).collect();
            without_straight_points(&ring)
        })
        .filter(|r| r.len() > 2)
        .collect()
}

/// Where the border of a group of mesh faces stops without closing, so that
/// [`outline`] lacks a ring: at an edge that more than two triangles share, or
/// that two run along the same way. Empty for a sound mesh.
pub fn loose_ends(b: &BrepBody, faces: &[u32]) -> Vec<Point3> {
    let ends = trace(b, faces).1;
    ends.iter().map(|&v| b.vertices[v as usize].p).collect()
}

/// The rings of [`outline`] with every edge: the vertex each edge starts at
/// and the edge.
pub fn rings(b: &BrepBody, faces: &[u32]) -> Vec<Vec<(u32, u32)>> {
    trace(b, faces).0
}

/// The closed rings of the border of `faces`, and the vertices where runs of
/// it stop that do not close.
fn trace(b: &BrepBody, faces: &[u32]) -> (Vec<Vec<(u32, u32)>>, Vec<u32>) {
    let p = |v: u32| b.vertices[v as usize].p;
    let mut faces = faces.to_vec();
    faces.sort_unstable();
    faces.dedup();
    // Edges that two of the faces share run both ways and cancel.
    let mut all: Vec<(u32, bool)> = Vec::with_capacity(3 * faces.len());
    for &f in &faces {
        for &l in &b.faces[f as usize].loops {
            for &c in &b.loops[l as usize].coedges {
                let c = &b.coedges[c as usize];
                all.push((c.edge, c.forward));
            }
        }
    }
    all.sort_unstable();
    // (from, to), and the edge.
    let mut edges: Vec<((u32, u32), u32)> = all
        .chunk_by(|x, y| x.0 == y.0)
        .filter_map(|run| {
            let e = run[0].0;
            let (v0, v1) = (b.edges[e as usize].v0, b.edges[e as usize].v1);
            let forward = run.iter().filter(|c| c.1).count();
            match (2 * forward).cmp(&run.len()) {
                Ordering::Greater => Some(((v0, v1), e)),
                Ordering::Less => Some(((v1, v0), e)),
                Ordering::Equal => None,
            }
        })
        .collect();
    edges.sort_unstable();
    let ends: Vec<(u32, u32)> = edges.iter().map(|e| e.0).collect();
    let mut used = vec![false; edges.len()];
    for (i, run) in split_runs(p, &ends) {
        if !used[i] && run.iter().all(|&k| !used[k]) {
            used[i] = true;
            run.into_iter().for_each(|k| used[k] = true);
        }
    }
    let n = area(b, &faces).map_or(Vec3::new(0.0, 0.0, 1.0), |x| x.1);
    let (mut out, mut loose) = (Vec::new(), Vec::new());
    for first in 0..edges.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let ((start, mut at), e) = edges[first];
        let mut prev = start;
        let mut ring = vec![(start, e)];
        while at != start {
            let from = ends.partition_point(|e| e.0 < at);
            // Where the border touches itself, the next edge is the first
            // one clockwise from the way back: the faces lie between them.
            let back = p(prev) - p(at);
            let turn = |k: usize| clockwise(back, p(ends[k].1) - p(at), n);
            let next = (from..ends.len())
                .take_while(|&k| ends[k].0 == at)
                .filter(|&k| !used[k])
                .min_by(|&x, &y| turn(x).total_cmp(&turn(y)));
            let Some(k) = next else { break };
            used[k] = true;
            ring.push((at, edges[k].1));
            prev = at;
            at = ends[k].1;
        }
        if at == start {
            out.push(ring);
        } else {
            loose.push(at);
        }
    }
    (out, loose)
}

/// How far clockwise about `n` from `a` to `d` is, as a number in (0, 4]
/// that grows with the angle.
fn clockwise(a: Vec3, d: Vec3, n: Vec3) -> f64 {
    let (x, y) = (a.dot(d), a.cross(n).dot(d));
    let s = x.abs() + y.abs();
    if s == 0.0 || (y == 0.0 && x > 0.0) {
        4.0
    } else if y >= 0.0 {
        1.0 - x / s
    } else {
        3.0 + x / s
    }
}

/// `ring` without the points that lie between their neighbours.
fn without_straight_points(ring: &[Point3]) -> Vec<Point3> {
    let between = |a: Point3, p: Point3, b: Point3| {
        UnitVec3::new(b - a).is_some_and(|d| {
            let v = p - a;
            let along = v.dot(d.get());
            (v - d.get() * along).length() <= 1e-6 && along >= 0.0 && along <= a.distance(b)
        })
    };
    let n = ring.len();
    // Start at a corner, so the first point can stay.
    let corner = (0..n)
        .find(|&i| !between(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]))
        .unwrap_or(0);
    let mut out = vec![ring[corner]];
    for k in 1..n {
        let q = ring[(corner + k) % n];
        if !between(out[out.len() - 1], q, ring[(corner + k + 1) % n]) {
            out.push(q);
        }
    }
    out
}

#[cfg(test)]
mod tests;
