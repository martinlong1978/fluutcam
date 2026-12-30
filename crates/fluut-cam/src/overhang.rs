// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the part covers above a height, seen from above, with the lips and
//! other overhangs that no plane section at a cutting level shows (#124,
//! D09 §4.1).
//!
//! A tool with its tip at height z must keep clear of S(z), all the XY
//! points that have the part anywhere above z. S(z) is the section at z
//! joined with the outline of the faces above z that look down. *Proof:*
//! take a point of the part at height h > z and go straight down. Either the
//! part goes on all the way to z, and the point is in the section there, or
//! the way leaves the part between z and h, through a face that looks down.
//! The other way round, every face point above z is a point of the part. So
//! no lip can be missed, however thin it is and wherever its widest point
//! lies, and a part with no face that looks down needs its sections only.
//!
//! **Faces.** A plane face, and each triangle of a mesh, is a polygon. A
//! curved face is cut into cells in (u, v), each split into two triangles,
//! and the face's domain is clipped to each triangle and moved to space by
//! the linear map through the triangle's three corners. The face stands off
//! that map by at most
//! `(Δu²·|S_uu| + 2·Δu·Δv·|S_uv| + Δv²·|S_vv|) / 8`, so the cells are made
//! small enough for it. The pieces between two levels are cut to their
//! heights and united in one go ([`Cover`]), and what reaches beyond the
//! sections is kept for every level below.
//!
//! **Bound.** The true outline lies within the error [`Above::down_to`] gives
//! of its region: the sum of that bound, of the trim's chord, of the chords
//! of the sections' arcs, of the arcs fitted to the outline and of the grid
//! of the union. The caller adds it to the tool radius, so an overhang gets
//! that much more room, never less. The bound is exact for planes,
//! cylinders, cones, spheres and tori; for other surfaces the second
//! derivatives are sampled and doubled. Without an overhang the sections are
//! used as they are.
//!
//! **Which cells look down** is asked at nine points of each. A face that
//! leans out by less than [`LEAN`] counts as upright (1 nm per mm of
//! height: rounding in a turned part). A spot that looks down between the
//! nine points and at none of them turns by less than the square of an
//! eighth of the cell's own turn, which a cell as flat as these keeps far
//! below the bound.

use crate::chain::fitted_piece;
use crate::cutter::geom::second_derivative_bounds;
use crate::cutter::trim::{Trim, clip_loop};
use crate::drive::areas;
use crate::geometry::{BodyGeom, SetupGeometry, face_id};
use crate::region::boolean::Indexed;
use crate::region::cover::{COVER_ERROR, Cover, without_slits};
use crate::region::{Loop2, Region2, RegionFailure, TIDY, Vertex};
use fluut_geom::{Curve3, Interval, Point2, Point3, Surface, UvBox, Vec2};
use fluut_topo::BrepBody;
use rayon::prelude::*;

/// A face looks down when the Z part of its unit normal is below minus this.
const LEAN: f64 = 1e-6;
/// Most cells one face is cut into. A face that needs more gets larger cells
/// and a larger bound.
const MAX_CELLS: f64 = 1e6;
/// The widest slit in an outline that is closed, mm. Where a round edge runs
/// out on a wall, the outline of its face and that of the wall are the same
/// line, each within the tolerance, so the union of the two is full of slits
/// (#237). No tool fits into one.
pub(crate) const SLIT: f64 = 2e-3;
/// How far an outline may move when its corners are thinned out, as a part of
/// the tolerance.
const THIN: f64 = 0.1;
/// Levels whose overhangs are looked at together ([`Above::ahead`]). Each may
/// take some 100 MB.
pub const AHEAD: usize = 4;

/// A piece of a face that looks down.
#[derive(Debug)]
struct Piece {
    z: Interval,
    shape: Shape,
    /// How far the face may stand off the piece, mm.
    error: f64,
}

#[derive(Debug)]
enum Shape {
    /// Closed loops whose windings seen from above sum to 1 on the piece.
    Loops(Vec<Vec<Point3>>),
    /// Counter-clockwise seen from above.
    Triangle([Point3; 3]),
}

impl Piece {
    fn loops(v: Vec<Vec<Point3>>, error: f64) -> Option<Piece> {
        Some(Piece {
            z: z_range(v.iter().flatten())?,
            shape: Shape::Loops(v),
            error,
        })
    }

    fn triangle(mut t: [Point3; 3], error: f64) -> Option<Piece> {
        let o = turn(t);
        if o == 0.0 {
            return None;
        }
        if o < 0.0 {
            t.swap(1, 2);
        }
        Some(Piece {
            z: z_range(t.iter())?,
            shape: Shape::Triangle(t),
            error,
        })
    }
}

fn z_range<'a>(pts: impl Iterator<Item = &'a Point3>) -> Option<Interval> {
    let (lo, hi) = pts.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
        (a.min(p.z()), b.max(p.z()))
    });
    Interval::new(lo, hi)
}

/// Twice the signed area of a triangle seen from above.
fn turn([a, b, c]: [Point3; 3]) -> f64 {
    let (p, q) = (b - a, c - a);
    p.x() * q.y() - p.y() * q.x()
}

/// Which parts of a face are wanted.
#[derive(Clone, Copy, Debug)]
enum Look {
    Up,
    Down,
}

/// What the parts of `faces` that look up cover seen from above, with the id
/// of the body of each face: the area to clear over picked faces (#241). Its
/// true outline is within about `4 · tol`.
pub fn seen_from_above(
    faces: &[(&str, &BrepBody, u32)],
    tol: f64,
) -> Result<Result<Region2, RegionFailure>, String> {
    let all = Faces::of(faces, Look::Up, f64::NEG_INFINITY, tol)?;
    Ok(all
        .band(f64::NEG_INFINITY, f64::INFINITY, tol)
        .and_then(|(r, _)| without_slits(&r, SLIT.min(4.0 * tol)))
        .map(|r| fitted(r, tol)))
}

/// The faces of a Setup's solids that look down, prepared once for every
/// level.
#[derive(Debug)]
struct Faces {
    /// The highest top first.
    pieces: Vec<Piece>,
}

impl Faces {
    /// The faces of the solids of `g` that look down and reach above
    /// `floor`, with curved ones within about `tol` ([`Piece::error`] says
    /// exactly).
    fn new(g: &SetupGeometry, floor: f64, tol: f64) -> Result<Faces, String> {
        let mut jobs = Vec::new();
        for b in &g.bodies {
            if let BodyGeom::Brep(body) = &b.geom {
                jobs.extend((0..body.faces.len() as u32).map(|f| (b.id.as_str(), body, f)));
            }
        }
        Faces::of(&jobs, Look::Down, floor, tol)
    }

    /// The parts of `faces`, each with the id of its body, that look `look`
    /// and reach above `floor`.
    fn of(
        faces: &[(&str, &BrepBody, u32)],
        look: Look,
        floor: f64,
        tol: f64,
    ) -> Result<Faces, String> {
        let parts: Vec<Vec<Piece>> = faces
            .par_iter()
            .map(|&(id, body, f)| {
                face_pieces(body, f, look, tol).map_err(|e| {
                    format!(
                        "face {} cannot be looked at from above: {e}",
                        face_id(id, body.pick_id(f))
                    )
                })
            })
            .collect::<Result<_, _>>()?;
        let mut pieces: Vec<Piece> = parts
            .into_iter()
            .flatten()
            .filter(|p| p.z.hi > floor)
            .collect();
        pieces.sort_by(|a, b| b.z.hi.total_cmp(&a.z.hi));
        Ok(Faces { pieces })
    }

    /// The outline of what looks down above `lo` and not above `hi`, as
    /// polygons, and how far the true one may stand off it.
    fn band(&self, lo: f64, hi: f64, tol: f64) -> Band {
        let mut cover = Cover::default();
        let mut error = 0.0f64;
        for p in self.pieces.iter().take_while(|p| p.z.hi > lo) {
            if p.z.lo > hi {
                continue;
            }
            match &p.shape {
                Shape::Loops(v) => v.iter().for_each(|l| add(&mut cover, l, p.z, lo, hi)),
                Shape::Triangle(t) => add(&mut cover, t, p.z, lo, hi),
            }
            error = error.max(p.error);
        }
        // Where a round edge ends on an upright wall its triangles are so thin
        // that the outline has a corner every few tenths of a micrometre. All
        // that is done with it takes time for each one.
        let by = THIN * tol;
        Ok((thinned(&cover.union()?, by), error + by))
    }
}

/// `r`, a region of polygons, with fewer corners: its outline and the new one
/// are within `by` of each other. Two sides of a part about as thin as that can
/// cross.
fn thinned(r: &Region2, by: f64) -> Region2 {
    let one = |l: &Loop2| {
        let p: Vec<Point2> = l.verts.iter().map(|v| v.p).collect();
        let n = p.len();
        let mut keep = vec![p[0]];
        let mut i = 0;
        while i < n {
            // The directions from corner `i` that pass all corners so far
            // within `by`, as the sines and cosines to turn a vector by:
            // between `right` and `left`. The last corner that lies between
            // them, and is farther than all before it, ends the edge.
            let from = p[i];
            let mut fan: Option<(Vec2, Vec2)> = None;
            let (mut far, mut end) = (0.0f64, i + 1);
            for k in i + 1..=n {
                let d = p[k % n] - from;
                let long = d.length();
                let inside = fan.is_none_or(|(right, left)| {
                    right.perp_dot(d) >= 0.0 && left.perp_dot(d) <= 0.0
                });
                // A step back is passed too, if the way goes on after it.
                if long + by < far || !inside {
                    break;
                }
                if long > far {
                    (far, end) = (long, k);
                }
                if long <= by {
                    continue;
                }
                let sin = by / long;
                let cos = (1.0 - sin * sin).sqrt();
                let u = d * (1.0 / long);
                let turned = |s: f64| Vec2::new(u.x() * cos - u.y() * s, u.x() * s + u.y() * cos);
                let (r, l) = (turned(-sin), turned(sin));
                fan = Some(match fan {
                    None => (r, l),
                    Some((right, left)) => (
                        if right.perp_dot(r) > 0.0 { r } else { right },
                        if left.perp_dot(l) < 0.0 { l } else { left },
                    ),
                });
            }
            i = end;
            if i < n {
                keep.push(p[i]);
            }
        }
        if keep.len() < 3 {
            return l.clone();
        }
        Loop2 {
            verts: (keep.iter())
                .map(|p| Vertex::new(p.x(), p.y(), 0.0))
                .collect(),
        }
    };
    Region2 {
        loops: r.loops.iter().map(one).collect(),
    }
}

/// An outline, and how far the true one may stand off it.
type Band = Result<(Region2, f64), RegionFailure>;

/// What the part covers above a level that goes down step by step.
#[derive(Debug)]
pub struct Above {
    faces: Faces,
    tol: f64,
    /// The last height asked for.
    from: f64,
    /// The overhangs so far that reach beyond the sections, as polygons.
    hanging: Region2,
    error: f64,
    /// What [`Faces::band`] says, by the bits of its two heights.
    bands: Vec<(u64, u64, Band)>,
}

impl Above {
    /// For the solids of `g` and heights down to `floor`. Each source of
    /// error of an overhang's outline is kept to about `tol`, mm.
    pub fn new(g: &SetupGeometry, floor: f64, tol: f64) -> Result<Above, String> {
        Ok(Above {
            faces: Faces::new(g, floor, tol)?,
            tol,
            from: f64::INFINITY,
            hanging: Region2::empty(),
            error: 0.0,
            bands: Vec::new(),
        })
    }

    /// Without what lies outside the rectangle from `lo` to `hi`: the answers
    /// are right inside it only.
    pub fn within(mut self, lo: Point2, hi: Point2) -> Above {
        let beside = |pts: &[Point3]| {
            let out = |f: &dyn Fn(&Point3) -> bool| pts.iter().all(f);
            out(&|p| p.x() < lo.x())
                || out(&|p| p.x() > hi.x())
                || out(&|p| p.y() < lo.y())
                || out(&|p| p.y() > hi.y())
        };
        self.faces.pieces.retain(|p| match &p.shape {
            // A hole does not reach beyond the loop round it.
            Shape::Loops(v) => !v.iter().all(|l| beside(l)),
            Shape::Triangle(t) => !beside(t),
        });
        self
    }

    /// Prepares the next calls of [`Above::down_to`], for the heights `zs`,
    /// together. Their answers are the same without it, only later.
    pub fn ahead(&mut self, zs: &[f64]) {
        let hi = std::iter::once(self.from).chain(zs.iter().copied());
        let pairs: Vec<(f64, f64)> = zs.iter().copied().zip(hi).collect();
        self.bands = pairs
            .into_par_iter()
            .map(|(lo, hi)| {
                (
                    lo.to_bits(),
                    hi.to_bits(),
                    self.faces.band(lo, hi, self.tol),
                )
            })
            .collect();
    }

    /// What the part covers above `z`, and how far the true outline may
    /// reach beyond the region, mm. `sections` holds the sections of the
    /// part at `z` and at the heights before it; `z` goes down from call to
    /// call. Without an overhang the answer is `sections` itself, exact as
    /// it is. An overhang that reaches less than twice `tol` beyond the
    /// sections is not counted: a section of a free-form wall is no more
    /// exact itself, and an upright one wavers by as much.
    pub fn down_to(&mut self, z: f64, sections: &Region2) -> Result<(Region2, f64), RegionFailure> {
        let key = (z.to_bits(), self.from.to_bits());
        let ready = self.bands.iter().position(|b| (b.0, b.1) == key);
        let (band, error) = match ready {
            Some(k) => self.bands.swap_remove(k).2,
            None => self.faces.band(z, self.from, self.tol),
        }?;
        self.from = z;
        if !beyond(&band, sections, 2.0 * self.tol)?.is_empty() {
            let mut c = Cover::default();
            c.add_region(0, &band, self.tol);
            c.add_region(1, &self.hanging, self.tol);
            self.hanging = c.union_of_folded()?;
            // The union puts the overhangs of the levels above on its grid
            // once more.
            self.error = self.error.max(error) + COVER_ERROR;
        }
        // The sections are lines and arcs within a tolerance too, so the two
        // sides of a thin slot, or of two solids that touch, can cross.
        if self.hanging.is_empty() && sections.crossing().is_none() {
            return Ok((sections.clone(), 0.0));
        }
        let mut c = Cover::default();
        c.add_region(0, sections, self.tol);
        c.add_region(1, &self.hanging, self.tol);
        // The chords of the sections' arcs, and twice the arcs fitted.
        let error = self.error + 3.0 * self.tol + COVER_ERROR;
        let all = without_slits(&c.union_of_folded()?, SLIT.min(4.0 * self.tol))?;
        Ok((fitted(all, self.tol), error))
    }
}

/// The parts of `a` that reach more than `by` beyond `b`, or cover a gap in
/// it wider than about twice that, as polygons.
pub fn beyond(a: &Region2, b: &Region2, by: f64) -> Result<Region2, RegionFailure> {
    if a.is_empty() {
        return Ok(Region2::empty());
    }
    let mut c = Cover::default();
    c.add_region(0, a, 0.25 * by);
    c.add_region(1, b, 0.25 * by);
    let rest = c.difference()?;
    let edge = Indexed::new(b);
    let far = |p: &Region2| {
        p.area() > by * p.perimeter()
            || p.segs()
                .flat_map(|s| [s.a, s.point_at(0.5)])
                .any(|q| edge.distance_within(q, by).is_none())
    };
    Ok(Region2 {
        loops: areas(&rest)
            .into_iter()
            .filter(far)
            .flat_map(|p| p.loops)
            .collect(),
    })
}

/// The region with its polygons' runs of short edges as arcs and longer
/// lines, within `2 · tol`; a loop that does not keep its area (one about as
/// thin as `tol`) keeps its edges.
///
/// Each run is fitted by itself, so where two parts of the outline are only a
/// few times `tol` apart, their lines and arcs can cross. Such runs keep their
/// edges too, which do not cross (#237).
fn fitted(r: Region2, tol: f64) -> Region2 {
    let mut loops: Vec<Vec<Run>> = r.loops.iter().map(|l| runs(l, tol)).collect();
    loop {
        let f = Region2 {
            loops: loops
                .iter()
                .map(|l| Loop2 {
                    verts: l.iter().flat_map(|r| r.verts.iter().copied()).collect(),
                })
                .collect(),
        };
        let ix = Indexed::new(&f);
        // Whether the segment beginning at each vertex has to go.
        let mut bad = vec![false; ix.segs.len()];
        for (i, s) in ix.segs.iter().enumerate() {
            for (j, _) in ix.crossings(s) {
                (bad[i], bad[j]) = (true, true);
            }
            for j in ix.passed(s.a, TIDY) {
                (bad[i], bad[j]) = (true, true);
            }
        }
        let mut bad = bad.into_iter();
        let mut again = false;
        for run in loops.iter_mut().flatten() {
            let any = bad.by_ref().take(run.verts.len()).filter(|b| *b).count() > 0;
            if any && let Some(edges) = run.edges.take() {
                run.verts = edges;
                again = true;
            }
        }
        if !again {
            return f;
        }
    }
}

/// A stretch of an outline.
struct Run {
    verts: Vec<Vertex>,
    /// The edges of the polygon there, where `verts` is a line or an arc in
    /// their place.
    edges: Option<Vec<Vertex>>,
}

/// The lines and arcs of [`fitted`] for one loop.
fn runs(l: &Loop2, tol: f64) -> Vec<Run> {
    // The middle of each edge too, so that no arc fits through the corners
    // alone.
    let at = |p: Point2| Point3::new(p.x(), p.y(), 0.0);
    let mut pts: Vec<Point3> = l
        .segs()
        .flat_map(|s| [at(s.a), at(s.point_at(0.5))])
        .collect();
    pts.push(pts[0]);
    let mut out = Vec::new();
    // The points of `pts` that the segments so far cover.
    let mut i = 0;
    for s in fitted_piece(&pts, tol) {
        let Some(n) = pts[i + 1..].iter().position(|p| *p == at(s.b)) else {
            break;
        };
        let j = i + 1 + n;
        // The points lie within `tol` of the arc, but it bulges off a
        // long edge between two of them: `length² / 8 radius`.
        let bulges = s.arc().is_some_and(|a| {
            pts[i..=j]
                .windows(2)
                .any(|w| (w[1] - w[0]).length_squared() > 8.0 * a.radius * tol)
        });
        let edges = pts[i..j]
            .iter()
            .map(|p| Vertex::new(p.x(), p.y(), 0.0))
            .collect();
        out.push(if bulges {
            Run {
                verts: edges,
                edges: None,
            }
        } else {
            Run {
                verts: vec![Vertex {
                    p: s.a,
                    bulge: s.bulge,
                }],
                edges: Some(edges),
            }
        });
        i = j;
    }
    let f = Loop2 {
        verts: out.iter().flat_map(|r| r.verts.iter().copied()).collect(),
    };
    let whole = i + 1 == pts.len();
    let thick = l.area().abs() > 20.0 * tol * l.length();
    let same = (f.area() - l.area()).abs() <= 2.0 * tol * l.length();
    if whole && f.verts.len() > 1 && thick && same {
        return out;
    }
    vec![Run {
        verts: l.verts.clone(),
        edges: None,
    }]
}

/// Adds the part of a loop above `lo` and not above `hi`.
fn add(cover: &mut Cover, l: &[Point3], z: Interval, lo: f64, hi: f64) {
    let xy = |p: &Point3| Point2::new(p.x(), p.y());
    let cross = |a: &Point3, b: &Point3, t: f64| a.lerp(*b, t);
    if z.lo >= lo && z.hi <= hi {
        cover.add(0, l.iter().map(xy));
        return;
    }
    let mut c = clip_loop(l, |p| p.z() - lo, cross);
    if z.hi > hi {
        c = clip_loop(&c, |p| hi - p.z(), cross);
    }
    cover.add(0, c.iter().map(xy));
}

/// The pieces of face `f` that look down, or up.
fn face_pieces(b: &BrepBody, f: u32, look: Look, tol: f64) -> Result<Vec<Piece>, String> {
    let face = &b.faces[f as usize];
    let s = &b.surfaces[face.surface as usize];
    // The side the face looks to, turned round to ask for what looks up.
    let sense = match (face.same_sense, look) {
        (true, Look::Down) | (false, Look::Up) => 1.0,
        _ => -1.0,
    };
    let plane = match s {
        Surface::Plane { frame } => Some(frame.z.get().z()),
        _ => None,
    };
    if plane.is_some_and(|z| sense * z >= -LEAN) {
        return Ok(Vec::new());
    }
    if b.from_mesh {
        let l = &b.loops[face.loops[0] as usize].coedges;
        let v: Vec<Point3> = l
            .iter()
            .map(|&c| b.vertices[b.coedge_ends(c).0 as usize].p)
            .collect();
        let t = <[Point3; 3]>::try_from(v).map_err(|_| "it is not a triangle")?;
        return Ok(Piece::triangle(t, COVER_ERROR).into_iter().collect());
    }
    let trim = || Trim::build(b, f, tol).map_err(|e| e.to_string());
    // Twice the chord of the trim: the edge stands off its chord, and the
    // chord off the line between the same points in (u, v).
    if let Some(up) = plane {
        let loops: Vec<Vec<Point3>> = trim()?
            .domain_loops()
            .into_iter()
            .map(|mut l| {
                if up < 0.0 {
                    l.reverse();
                }
                l.iter().map(|p| s.eval(p[0], p[1])).collect()
            })
            .collect();
        let edges = if straight_edges(b, f) { 0.0 } else { 2.0 * tol };
        return Ok(Piece::loops(loops, edges + COVER_ERROR)
            .into_iter()
            .collect());
    }
    let trim = trim()?;
    let grid = Grid::new(s, trim.uv_box(), tol);
    let mut out = Vec::new();
    grid.pieces(s, sense, &trim, &mut out);
    for p in &mut out {
        p.error = 2.0 * tol + grid.error + COVER_ERROR;
    }
    Ok(out)
}

/// Whether the edges of face `f` are all lines.
fn straight_edges(b: &BrepBody, f: u32) -> bool {
    b.faces[f as usize]
        .loops
        .iter()
        .flat_map(|&l| &b.loops[l as usize].coedges)
        .all(|&c| {
            let e = &b.edges[b.coedges[c as usize].edge as usize];
            e.curve
                .is_some_and(|c| matches!(b.curves[c as usize], Curve3::Line { .. }))
        })
}

/// The cells a curved face is cut into: the lines between them in u and v.
struct Grid {
    us: Vec<f64>,
    vs: Vec<f64>,
    /// How far the face may stand off the triangles of a cell, mm.
    error: f64,
}

impl Grid {
    fn new(s: &Surface, uv: UvBox, tol: f64) -> Grid {
        let (bu, bv) = s.breaks(uv);
        let (mu, mv) = (bu.len() - 1, bv.len() - 1);
        let (mut nu, mut nv) = (vec![1.0f64; mu], vec![1.0f64; mv]);
        let mut bounds = Vec::with_capacity(mu * mv);
        for i in 0..mu {
            for j in 0..mv {
                let patch = UvBox::new(
                    Interval {
                        lo: bu[i],
                        hi: bu[i + 1],
                    },
                    Interval {
                        lo: bv[j],
                        hi: bv[j + 1],
                    },
                );
                let (lu, lv) = (patch.u.length(), patch.v.length());
                let (a, b, c) = second_derivatives(s, patch);
                let terms = [a, b, c].iter().filter(|&&x| x > 0.0).count().max(1);
                let share = 8.0 * tol / terms as f64;
                let u = (lu * (a / share).sqrt()).ceil().max(1.0);
                let v = (lv * (c / share).sqrt()).ceil().max(1.0);
                // The mixed term asks for a small enough cell area.
                let v = v.max((2.0 * lu * lv * b / (u * share)).ceil());
                nu[i] = nu[i].max(u);
                nv[j] = nv[j].max(v);
                bounds.push((lu, lv, a, b, c));
            }
        }
        let cells = nu.iter().sum::<f64>() * nv.iter().sum::<f64>();
        if cells > MAX_CELLS {
            let k = (MAX_CELLS / cells).sqrt();
            for n in nu.iter_mut().chain(&mut nv) {
                *n = (*n * k).ceil().max(1.0);
            }
        }
        let mut error = 0.0f64;
        for (k, &(lu, lv, a, b, c)) in bounds.iter().enumerate() {
            let (hu, hv) = (lu / nu[k / mv], lv / nv[k % mv]);
            error = error.max((hu * hu * a + 2.0 * hu * hv * b + hv * hv * c) / 8.0);
        }
        let lines = |br: &[f64], n: &[f64]| {
            let mut out = vec![br[0]];
            for (w, &n) in br.windows(2).zip(n) {
                let n = n as usize;
                out.extend((1..n).map(|k| w[0] + (w[1] - w[0]) * k as f64 / n as f64));
                out.push(w[1]);
            }
            out
        };
        Grid {
            us: lines(&bu, &nu),
            vs: lines(&bv, &nv),
            error,
        }
    }

    /// The pieces of the cells that look down, `sense` the side of the
    /// surface normal the face looks to. Cells are looked at in blocks of
    /// [`BLOCK`] by `BLOCK`: a block whose normals at nine points stay up by
    /// more than twice what they change from one point to the next has no
    /// cell that looks down.
    fn pieces(&self, s: &Surface, sense: f64, trim: &Trim, out: &mut Vec<Piece>) {
        // A point of the face, and the Z part of its unit normal; `None`
        // where it has no normal (a pole).
        let look = |u: f64, v: f64| -> (Point3, Option<f64>) {
            let (p, su, sv) = s.derivs1(u, v);
            let n = su.cross(sv);
            let l = n.length();
            let some = l > 1e-12 * su.length() * sv.length();
            (p, some.then(|| sense * n.z() / l))
        };
        let mut domain: Option<Vec<Vec<[f64; 2]>>> = None;
        for us in blocks(&self.us) {
            let mut strip: Option<Vec<Vec<[f64; 2]>>> = None;
            for vs in blocks(&self.vs) {
                let nine = |i: usize, j: usize| {
                    let at = |l: &[f64], k: usize| l[0] + (l[l.len() - 1] - l[0]) * 0.5 * k as f64;
                    look(at(us, i), at(vs, j)).1
                };
                if stays_up(nine) {
                    continue;
                }
                let domain = domain.get_or_insert_with(|| trim.domain_loops());
                let strip =
                    strip.get_or_insert_with(|| clipped(domain, 0, us[0], us[us.len() - 1]));
                let block = clipped(strip, 1, vs[0], vs[vs.len() - 1]);
                if !block.is_empty() {
                    cells(us, vs, &look, &block, out);
                }
            }
        }
    }
}

/// Cells per side of a block.
const BLOCK: usize = 8;

/// The lines between cells in runs of [`BLOCK`] cells, each run starting at
/// the line the last one ends at.
fn blocks(l: &[f64]) -> impl Iterator<Item = &[f64]> {
    (0..l.len() - 1)
        .step_by(BLOCK)
        .map(move |i| &l[i..=(i + BLOCK).min(l.len() - 1)])
}

/// Whether a face looks up all over a block, from the Z part of its normal
/// at three by three points.
fn stays_up(at: impl Fn(usize, usize) -> Option<f64>) -> bool {
    let z: Vec<Option<f64>> = (0..9).map(|k| at(k / 3, k % 3)).collect();
    let Some(z) = z.into_iter().collect::<Option<Vec<f64>>>() else {
        return false;
    };
    let mut change = 0.0f64;
    for k in 0..9 {
        if k % 3 < 2 {
            change = change.max((z[k + 1] - z[k]).abs());
        }
        if k < 6 {
            change = change.max((z[k + 3] - z[k]).abs());
        }
    }
    z.iter().all(|&z| z >= 2.0 * change && z >= -LEAN)
}

/// The pieces of the cells between the lines `us` and `vs` that look down,
/// cut to `domain`.
fn cells(
    us: &[f64],
    vs: &[f64],
    look: &impl Fn(f64, f64) -> (Point3, Option<f64>),
    domain: &[Vec<[f64; 2]>],
    out: &mut Vec<Piece>,
) {
    let half = |l: &[f64]| -> Vec<f64> {
        let mut h: Vec<f64> = l
            .windows(2)
            .flat_map(|w| [w[0], 0.5 * (w[0] + w[1])])
            .collect();
        h.extend(l.last());
        h
    };
    let (hu, hv) = (half(us), half(vs));
    // Per half line in u: the points and whether the face looks down.
    let column = |&u: &f64| -> Vec<(Point3, bool)> {
        hv.iter()
            .map(|&v| {
                let (p, z) = look(u, v);
                (p, z.is_some_and(|z| z < -LEAN))
            })
            .collect()
    };
    let mut next = column(&hu[0]);
    for (i, w) in us.windows(2).enumerate() {
        let left = next;
        let mid = column(&hu[2 * i + 1]);
        next = column(&hu[2 * i + 2]);
        let looks_down = |j: usize| (2 * j..=2 * j + 2).any(|k| left[k].1 || mid[k].1 || next[k].1);
        if !(0..vs.len() - 1).any(looks_down) {
            continue;
        }
        let strip = clipped(domain, 0, w[0], w[1]);
        for (j, vw) in vs.windows(2).enumerate() {
            if strip.is_empty() || !looks_down(j) {
                continue;
            }
            let cell = clipped(&strip, 1, vw[0], vw[1]);
            let area: f64 = cell.iter().map(|l| area2(l)).sum();
            let full = 2.0 * (w[1] - w[0]) * (vw[1] - vw[0]);
            if area <= 1e-12 * full {
                continue;
            }
            let p = [
                [left[2 * j].0, left[2 * j + 2].0],
                [next[2 * j].0, next[2 * j + 2].0],
            ];
            for t in [[(0, 0), (1, 0), (1, 1)], [(0, 0), (1, 1), (0, 1)]] {
                let corners = t.map(|(k, l): (usize, usize)| p[k][l]);
                if area >= (1.0 - 1e-12) * full {
                    out.extend(Piece::triangle(corners, 0.0));
                } else {
                    out.extend(mapped(&cell, t.map(|(k, l)| [w[k], vw[l]]), corners));
                }
            }
        }
    }
}

/// `loops` cut to `lo ..= hi` in coordinate `k`, those with nothing left
/// taken out.
fn clipped(loops: &[Vec<[f64; 2]>], k: usize, lo: f64, hi: f64) -> Vec<Vec<[f64; 2]>> {
    let to = |at: f64| {
        move |a: &[f64; 2], b: &[f64; 2], t: f64| {
            let mut c = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            c[k] = at;
            c
        }
    };
    loops
        .iter()
        .map(|l| {
            let c = clip_loop(l, |p| p[k] - lo, to(lo));
            clip_loop(&c, |p| hi - p[k], to(hi))
        })
        .filter(|l| l.len() > 2)
        .collect()
}

/// Twice the signed area of a loop.
fn area2(l: &[[f64; 2]]) -> f64 {
    l.iter()
        .zip(l.iter().skip(1).chain(l.first()))
        .map(|(p, q)| (p[0] - l[0][0]) * (q[1] - l[0][1]) - (p[1] - l[0][1]) * (q[0] - l[0][0]))
        .sum()
}

/// The part of `loops` in the triangle `uv` (counter-clockwise), moved to
/// space by the linear map that takes the triangle's corners to `corners`.
fn mapped(loops: &[Vec<[f64; 2]>], uv: [[f64; 2]; 3], corners: [Point3; 3]) -> Option<Piece> {
    let o = turn(corners);
    if o == 0.0 {
        return None;
    }
    let left = |a: [f64; 2], b: [f64; 2], p: &[f64; 2]| {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let whole = left(uv[0], uv[1], &uv[2]);
    let cross = |a: &[f64; 2], b: &[f64; 2], t: f64| [0, 1].map(|k| a[k] + t * (b[k] - a[k]));
    let mut out = Vec::new();
    for l in loops {
        let mut c = l.clone();
        for k in 0..3 {
            c = clip_loop(&c, |p| left(uv[k], uv[(k + 1) % 3], p), cross);
        }
        if c.len() < 3 {
            continue;
        }
        if o < 0.0 {
            c.reverse();
        }
        out.push(
            c.iter()
                .map(|p| {
                    let (s, t) = (left(uv[2], uv[0], p) / whole, left(uv[0], uv[1], p) / whole);
                    corners[0] + (corners[1] - corners[0]) * s + (corners[2] - corners[0]) * t
                })
                .collect(),
        );
    }
    Piece::loops(out, 0.0)
}

/// Bounds on `|S_uu|`, `|S_uv|` and `|S_vv|` over `uv`.
fn second_derivatives(s: &Surface, uv: UvBox) -> (f64, f64, f64) {
    if let Some((a, c)) = second_derivative_bounds(s, uv) {
        let b = match s {
            Surface::Cone { semi_angle, .. } => libm::tan(*semi_angle),
            Surface::Sphere { r, .. } => *r,
            Surface::Torus { minor, .. } => *minor,
            _ => 0.0,
        };
        return (a, b, c);
    }
    let mut m = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..=4 {
        for j in 0..=4 {
            let d = s.derivs(uv.u.at(f64::from(i) / 4.0), uv.v.at(f64::from(j) / 4.0));
            m.0 = m.0.max(d.suu.length());
            m.1 = m.1.max(d.suv.length());
            m.2 = m.2.max(d.svv.length());
        }
    }
    (2.0 * m.0, 2.0 * m.1, 2.0 * m.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_with_fewer_corners_stays_where_it_was() {
        // Outlines with corners much closer together than the bound, some
        // of them a step back, with sharp bends and holes between.
        let mut rng = crate::cutter::synth::Lcg(245);
        let by = 5e-5;
        for case in 0..30 {
            let ring = |r: f64, rng: &mut crate::cutter::synth::Lcg| {
                let bumps = 1.0 + (6.0 * rng.uniform()).floor();
                let deep = 0.3 * rng.uniform();
                let noise = 2e-6 * rng.uniform();
                let mut pts = Vec::new();
                let mut a = 0.0;
                while a < std::f64::consts::TAU - 1e-3 {
                    let b = a + 1e-3 * (rng.uniform() - 0.5);
                    let (s, c) = libm::sincos(b);
                    let wave = libm::sin(bumps * b).abs();
                    let r = r * (1.0 - deep * wave) + noise * rng.uniform();
                    pts.push((r * c, r * s));
                    a += if rng.uniform() < 0.999 { 6e-4 } else { 0.3 };
                }
                pts
            };
            let r = Region2::polygon(&ring(8.0, &mut rng))
                .subtract(&Region2::polygon(&ring(3.0, &mut rng)));
            let t = thinned(&r, by);
            let corners = |r: &Region2| r.loops.iter().map(|l| l.verts.len()).sum::<usize>();
            assert_eq!(t.loops.len(), r.loops.len());
            assert!(3 * corners(&t) < corners(&r), "case {case}");
            let (a, b) = (Indexed::new(&r), Indexed::new(&t));
            for (from, to) in [(&r, &b), (&t, &a)] {
                for s in from.segs() {
                    for k in 0..8 {
                        let q = s.point_at(f64::from(k) / 8.0);
                        let near = to.distance_within(q, by + 1e-9);
                        assert!(near.is_some(), "case {case}: {q:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_fitted_outline_stays_beside_its_edges() {
        // Outlines of long and short edges that bend by any angle. An arc
        // through the middle of one edge, a corner and the middle of the
        // next has all its points on the outline and runs far outside it
        // between them.
        let mut rng = crate::cutter::synth::Lcg(124);
        let tol = 2e-3;
        let mut arcs = 0;
        for case in 0..12 {
            let mut a = 0.0;
            let mut c = Vec::new();
            while a < std::f64::consts::TAU - 0.02 {
                let (s, k) = libm::sincos(a);
                let r = 3.0 + 0.02 * rng.uniform();
                c.push((r * k, r * s));
                a += if rng.uniform() < 0.7 { 0.01 } else { 0.15 };
            }
            let r = Region2::polygon(&c);
            let f = fitted(r.clone(), tol);
            arcs += f.segs().filter(|s| !s.is_line()).count();
            for s in r.segs().chain(f.segs()) {
                for k in 0..=12 {
                    let p = s.point_at(f64::from(k) / 12.0);
                    let off = r.boundary_distance(p).max(f.boundary_distance(p));
                    assert!(off <= 2.0 * tol, "case {case}: {off} at {p:?}");
                }
            }
        }
        assert!(arcs > 20, "{arcs}");
    }

    #[test]
    fn the_two_sides_of_a_slit_do_not_cross_when_fitted() {
        // A disc with a slit that follows an arc, narrower than what the two
        // sides may each move by.
        let tol = 2e-3;
        let mut rng = crate::cutter::synth::Lcg(237);
        for case in 0..40 {
            let wide = tol * (0.05 + 2.0 * rng.uniform());
            let side = |k: i32, off: f64, w: f64| {
                let a = 0.02 * f64::from(k) + w;
                let (s, c) = libm::sincos(a);
                ((6.0 + off) * c, (6.0 + off) * s)
            };
            // Round the outside from the mouth of the slit back to it, then
            // in along one side and out along the other.
            let mut pts: Vec<(f64, f64)> = (1..300)
                .map(|k| {
                    let (s, c) = libm::sincos(0.0209 * f64::from(k));
                    (12.0 * c, 12.0 * s)
                })
                .collect();
            pts.push((12.0, 0.0));
            pts.push((6.0 + wide, 0.0));
            pts.extend((1..60).map(|k| side(k, wide, 0.01 * rng.uniform())));
            pts.extend((1..60).rev().map(|k| side(k, 0.0, 0.01 * rng.uniform())));
            pts.push((6.0, 0.0));
            pts.push((12.0, -wide));
            let r = Region2::polygon(&pts);
            if r.crossing().is_some() {
                continue;
            }
            let f = fitted(r.clone(), tol);
            assert_eq!(f.crossing(), None, "case {case}, {wide} mm");
            assert!((f.area() - r.area()).abs() < 2.0 * tol * r.perimeter());
        }
    }

    #[test]
    fn short_edges_become_arcs() {
        let c = Region2::circle(0.0, 0.0, 10.0);
        let pts: Vec<(f64, f64)> = c
            .segs()
            .flat_map(|s| (0..200).map(move |k| s.point_at(f64::from(k) / 200.0)))
            .map(|p| (p.x(), p.y()))
            .collect();
        let f = fitted(Region2::polygon(&pts), 2e-3);
        assert!(f.loops[0].verts.len() < 8, "{f:?}");
        assert!((f.area() - c.area()).abs() < 0.13);
    }
}
