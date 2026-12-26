// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fingerprints of picked faces, edges, curves and bodies (spec 03 §3.5
//! item 5, #178): making them, comparing them, and finding what a pick meant
//! in a model file that has changed.
//!
//! A fingerprint fits an entity of the same kind, at the same place and with
//! the same size, to within what a file rounds. It says nothing of the way an
//! entity changed: a face that grew is another face here, and the user looks
//! at it.
//!
//! The ids here are those in a source. A curve of artwork, `a1/e-g1.1.17`, is
//! looked at in its drawing, as `e-g1.1.17`: where the artwork lies does not
//! change what was picked (D19 §3.6).

use crate::names::{self, Outcome};
use crate::reimport::{curve_points, face_bounds};
use fluut_cam::geometry::{BodyGeom, SetupBody, edge_id, face_id};
use fluut_geom::{Curve3, Interval, Point3, Surface, Vec3};
use fluut_model::picks::PickPrint;
use fluut_topo::region::{PickFace, border_edges};
use fluut_topo::{BrepBody, WireCurve};
use std::collections::BTreeMap;

/// How far places and lengths may differ, mm: files round their numbers to
/// a few micrometres, and curves are measured on chords.
const TOL_AT: f64 = 5e-3;

/// How far directions (unit vectors) and angles (radians) may differ.
const TOL_DIR: f64 = 1e-4;

/// The kind of a body of a linked model, whose id is that of the design.
const LINKED: &str = "linked_body";

fn v3(p: Point3) -> [f64; 3] {
    [p.x(), p.y(), p.z()]
}

fn d3(v: Vec3) -> [f64; 3] {
    [v.x(), v.y(), v.z()]
}

/// `x` as the project file holds it: six decimals, and no `-0`.
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

fn print(kind: &str, name: Option<String>, dir: &[f64], at: &[f64]) -> PickPrint {
    PickPrint {
        kind: kind.to_owned(),
        source: None,
        name,
        dir: dir.iter().map(|x| round(*x)).collect(),
        at: at.iter().map(|x| round(*x)).collect(),
    }
}

/// Whether two fingerprints are of one thing, in whatever source. An unknown
/// one is of nothing.
pub fn fits(a: &PickPrint, b: &PickPrint) -> bool {
    let near = |a: &[f64], b: &[f64], tol: f64| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
    };
    !a.is_unknown()
        && a.kind == b.kind
        && a.name == b.name
        && near(&a.dir, &b.dir, TOL_DIR)
        && near(&a.at, &b.at, TOL_AT)
}

/// The body that `id` names, or whose face or edge it names.
pub fn body_of(id: &str) -> Option<String> {
    if id.starts_with("b-") {
        return Some(id.to_owned());
    }
    let rest = id.strip_prefix("f-").or_else(|| id.strip_prefix("e-"))?;
    Some(format!("b-{}", rest.rsplit_once('.')?.0))
}

/// The points at a quarter, half and three quarters of a curve's length, and
/// the length.
fn along(points: &[Point3]) -> ([Point3; 3], f64) {
    let steps: Vec<f64> = points.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let total: f64 = steps.iter().sum();
    let at = |part: f64| {
        let mut left = part * total;
        for (w, l) in points.windows(2).zip(&steps) {
            if left <= *l && *l > 0.0 {
                return w[0] + (w[1] - w[0]) * (left / l);
            }
            left -= l;
        }
        *points.last().unwrap_or(&Point3::new(0.0, 0.0, 0.0))
    };
    ([at(0.25), at(0.5), at(0.75)], total)
}

/// What sort of curve `c` is, in the words of a fingerprint, and the radius of
/// a circle or an arc of one.
pub(crate) fn curve_kind(c: &WireCurve) -> (&'static str, Option<f64>) {
    match &c.curve {
        Curve3::Line { .. } => ("line", None),
        Curve3::Circle { radius, .. } if is_whole(c.range) => ("circle", Some(*radius)),
        Curve3::Circle { radius, .. } => ("arc", Some(*radius)),
        Curve3::Ellipse { .. } => ("ellipse", None),
        _ => ("curve", None),
    }
}

/// Whether the part `r` of a circle is all of it.
fn is_whole(r: Interval) -> bool {
    (r.hi - r.lo).abs() >= std::f64::consts::TAU - 1e-9
}

/// The fingerprint of a curve from its start to its end: turned round, it is
/// another one, because an open contour has a left and a right side.
fn curve_print(c: Option<&Curve3>, r: Interval, ends: (Point3, Point3)) -> PickPrint {
    let kind = match c {
        None | Some(Curve3::Line { .. }) => {
            let at = [v3(ends.0), v3(ends.1)].concat();
            return print("line", None, &[], &at);
        }
        Some(Curve3::Circle { frame, radius }) => {
            if is_whole(r) {
                // All of it, wherever it starts and whichever way it goes.
                let z = d3(frame.z.get());
                let flip = z.iter().find(|x| x.abs() > 1e-6).is_some_and(|x| *x < 0.0);
                let dir = if flip { z.map(|x| -x) } else { z };
                let o = v3(frame.origin);
                return print("circle", None, &dir, &[o[0], o[1], o[2], *radius]);
            }
            "arc"
        }
        Some(Curve3::Ellipse { .. }) => "ellipse",
        Some(_) => "curve",
    };
    let points = c.map(|c| curve_points(c, r)).unwrap_or_default();
    let (mid, length) = along(&points);
    let mut at = v3(ends.0).to_vec();
    at.extend(mid.iter().flat_map(|p| v3(*p)));
    at.extend(v3(ends.1));
    at.push(length);
    print(kind, None, &[], &at)
}

/// The length and the middle of the outline of `faces`: the edges that only
/// one of them has, once.
fn outline(b: &BrepBody, faces: &[u32]) -> (f64, [f64; 3]) {
    let mut uses: BTreeMap<u32, u32> = BTreeMap::new();
    for &f in faces {
        for &l in &b.faces[f as usize].loops {
            for &c in &b.loops[l as usize].coedges {
                *uses.entry(b.coedges[c as usize].edge).or_default() += 1;
            }
        }
    }
    let (mut length, mut sum) = (0.0, [0.0; 3]);
    for (e, _) in uses.iter().filter(|(_, n)| **n == 1) {
        let e = &b.edges[*e as usize];
        let points = match e.curve {
            Some(c) => curve_points(&b.curves[c as usize], e.range),
            None => vec![b.vertices[e.v0 as usize].p, b.vertices[e.v1 as usize].p],
        };
        for w in points.windows(2) {
            let l = (w[1] - w[0]).length();
            length += l;
            let (p, q) = (v3(w[0]), v3(w[1]));
            for i in 0..3 {
                sum[i] += 0.5 * l * (p[i] + q[i]);
            }
        }
    }
    let mid = if length > 0.0 {
        sum.map(|x| x / length)
    } else {
        sum
    };
    (length, mid)
}

/// The area and its middle of triangles `faces` of a mesh.
fn area(b: &BrepBody, faces: &[u32]) -> [f64; 4] {
    let (mut total, mut sum) = (0.0, [0.0; 3]);
    for &f in faces {
        let Some(&l) = b.faces[f as usize].loops.first() else {
            continue;
        };
        let corner = |c: &u32| {
            let c = &b.coedges[*c as usize];
            let e = &b.edges[c.edge as usize];
            b.vertices[if c.forward { e.v0 } else { e.v1 } as usize].p
        };
        let p: Vec<Point3> = b.loops[l as usize].coedges.iter().map(corner).collect();
        if let [p, q, r] = p[..] {
            let a = 0.5 * (q - p).cross(r - p).length();
            total += a;
            let (p, q, r) = (v3(p), v3(q), v3(r));
            for i in 0..3 {
                sum[i] += a * (p[i] + q[i] + r[i]) / 3.0;
            }
        }
    }
    let mid = if total > 0.0 {
        sum.map(|x| x / total)
    } else {
        sum
    };
    // The root of the area is a length, as the tolerance is.
    [total.sqrt(), mid[0], mid[1], mid[2]]
}

fn face_print(b: &BrepBody, f: &PickFace<'_>) -> PickPrint {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &i in f.faces.iter() {
        let x = face_bounds(b, i as usize);
        for k in 0..3 {
            lo[k] = lo[k].min(x[k]);
            hi[k] = hi[k].max(x[k + 3]);
        }
    }
    let (length, mid) = outline(b, &f.faces);
    let mut at = [lo, hi, mid].concat();
    at.push(length);
    let Some((surface, same_sense)) = b.pick_surface(f) else {
        at.extend(area(b, &f.faces));
        return print("mesh", None, &[], &at);
    };
    let sense = if same_sense { 1.0 } else { -1.0 };
    let mut dir = Vec::new();
    let kind = match &*surface {
        Surface::Plane { frame } => {
            dir.extend(d3(frame.z.get()).map(|x| x * sense));
            "plane"
        }
        Surface::Cylinder { frame, r } => {
            let (d, o) = (d3(frame.z.get()), v3(frame.origin));
            let t = d[0] * o[0] + d[1] * o[1] + d[2] * o[2];
            dir.extend(d);
            dir.push(sense);
            // Where its axis is, whatever point of it the file names.
            at.extend([0, 1, 2].map(|i| o[i] - t * d[i]));
            at.push(*r);
            "cylinder"
        }
        Surface::Cone {
            frame,
            r,
            semi_angle,
        } => {
            let (d, o) = (d3(frame.z.get()), v3(frame.origin));
            let back = r / libm::tan(*semi_angle);
            dir.extend(d);
            dir.extend([*semi_angle, sense]);
            at.extend([0, 1, 2].map(|i| o[i] - back * d[i]));
            "cone"
        }
        Surface::Sphere { frame, r } => {
            dir.push(sense);
            at.extend(v3(frame.origin));
            at.push(*r);
            "sphere"
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            dir.extend(d3(frame.z.get()));
            dir.push(sense);
            at.extend(v3(frame.origin));
            at.extend([*major, *minor]);
            "torus"
        }
        s => {
            dir.push(sense);
            inside(s, &mut at);
            "surface"
        }
    };
    print(kind, None, &dir, &at)
}

/// What tells a free-form surface from another with the same outline: the
/// middle of its poles and their mean distance from it.
fn inside(s: &Surface, at: &mut Vec<f64>) {
    match s {
        Surface::BSpline(b) => {
            let (nu, nv) = b.pole_counts();
            let poles = || (0..nu).flat_map(|i| (0..nv).map(move |j| v3(b.pole(i, j))));
            let n = (nu * nv).max(1) as f64;
            let mut mid = [0.0; 3];
            for p in poles() {
                for i in 0..3 {
                    mid[i] += p[i] / n;
                }
            }
            let far: f64 = poles()
                .map(|p| {
                    (0..3)
                        .map(|i| (p[i] - mid[i]) * (p[i] - mid[i]))
                        .sum::<f64>()
                })
                .sum();
            at.extend(mid);
            at.push((far / n).sqrt());
        }
        Surface::Offset { basis, dist } => {
            inside(basis, at);
            at.push(*dist);
        }
        // Swept surfaces: their outline shows the curve that is swept.
        _ => {}
    }
}

/// The fingerprint of `id`, which is `body` or one of its faces and edges.
fn print_in(body: &SetupBody, id: &str) -> Option<PickPrint> {
    if id == body.id {
        return Some(body_print(body));
    }
    let (face, _, i) = names::split_pick(id)?;
    match &body.geom {
        BodyGeom::Wire(w) => {
            let c = w.curve(i).filter(|_| !face)?;
            let ends = (c.curve.eval(c.range.lo), c.curve.eval(c.range.hi));
            Some(curve_print(Some(&c.curve), c.range, ends))
        }
        BodyGeom::Brep(b) => {
            let mut p = if face {
                face_print(b, &b.pick_face(i)?)
            } else {
                let e = b.edges.get(i as usize)?;
                let ends = (b.vertices[e.v0 as usize].p, b.vertices[e.v1 as usize].p);
                curve_print(e.curve.map(|c| &b.curves[c as usize]), e.range, ends)
            };
            if b.names.has_faces() {
                p.name = names::pick_name([body], id);
            }
            Some(p)
        }
    }
}

fn body_print(body: &SetupBody) -> PickPrint {
    let named = |n: &str| (!n.is_empty()).then(|| n.to_owned());
    match &body.geom {
        // The id holds the design's own id (`craftx_body_id`): the body is
        // the same one, however it changed.
        BodyGeom::Brep(_) if body.id.starts_with("b-x") => {
            print(LINKED, Some(body.id.clone()), &[], &[])
        }
        BodyGeom::Brep(b) => {
            let mut at = vec![f64::INFINITY; 3];
            at.resize(6, f64::NEG_INFINITY);
            for f in 0..b.faces.len() {
                let x = face_bounds(b, f);
                for i in 0..3 {
                    at[i] = at[i].min(x[i]);
                    at[i + 3] = at[i + 3].max(x[i + 3]);
                }
            }
            if !at.iter().all(|x| x.is_finite()) {
                at.clear();
            }
            print("body", named(&b.name), &[], &at)
        }
        // A layer is known by its name, which a drawing has once; what is on
        // it may change, as the user picked all of it.
        BodyGeom::Wire(w) => print("layer", named(&w.name), &[], &[]),
    }
}

/// The fingerprint of `id` in `bodies`; `None` when it is not there.
pub fn print_of<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody>,
    id: &str,
) -> Option<PickPrint> {
    let body = body_of(id)?;
    print_in(bodies.into_iter().find(|b| b.id == body)?, id)
}

/// Whether `id` in `bodies` is what `print` was made of. In a model with
/// named faces the name decides.
pub fn is_same<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody> + Clone,
    id: &str,
    print: &PickPrint,
) -> bool {
    if let Some(name) = print.name.as_deref().filter(|_| !id.starts_with("b-"))
        && let Some(holds) = names::pick_holds(bodies.clone(), id, name)
    {
        return holds;
    }
    print_of(bodies, id).is_some_and(|p| {
        // A model that lost its names is compared by shape.
        let p = PickPrint {
            name: if id.starts_with("b-") {
                p.name
            } else {
                print.name.clone()
            },
            ..p
        };
        fits(print, &p)
    })
}

/// Finds picks in the bodies of one source by their fingerprints. The
/// fingerprints of the bodies are made when the first pick needs them.
#[derive(Debug)]
pub struct Finder<'a> {
    bodies: &'a [SetupBody],
    all: std::cell::OnceCell<Vec<(String, String, PickPrint)>>,
}

impl<'a> Finder<'a> {
    pub fn new(bodies: &'a [SetupBody]) -> Finder<'a> {
        Finder {
            bodies,
            all: std::cell::OnceCell::new(),
        }
    }

    /// Every body, face and edge that can be picked: `(body, id, print)`.
    fn all(&self) -> &[(String, String, PickPrint)] {
        self.all.get_or_init(|| {
            let mut out = Vec::new();
            for b in self.bodies {
                let mut ids = vec![b.id.clone()];
                match &b.geom {
                    BodyGeom::Wire(w) => {
                        ids.extend((0..w.curves.len()).map(|i| edge_id(&b.id, w.number(i))));
                    }
                    BodyGeom::Brep(x) => {
                        ids.extend(x.pick_faces().map(|f| face_id(&b.id, f.id)));
                        let border = x.from_mesh.then(|| border_edges(x));
                        let pickable = |i: &u32| border.as_ref().is_none_or(|b| b[*i as usize]);
                        let edges = (0..x.edges.len() as u32).filter(pickable);
                        ids.extend(edges.map(|i| edge_id(&b.id, i)));
                    }
                }
                for id in ids {
                    if let Some(p) = print_in(b, &id) {
                        out.push((b.id.clone(), id, p));
                    }
                }
            }
            out
        })
    }

    /// The entity that pick `id` with `print` means: the one with its number
    /// if it fits, else the only one that fits in its body, or, with none
    /// there, in the whole source. `None` when nothing or several fit.
    pub fn find(&self, id: &str, print: &PickPrint) -> Option<String> {
        if print.is_unknown() {
            return None;
        }
        if is_same(self.bodies, id, print) {
            return Some(id.to_owned());
        }
        let body = body_of(id)?;
        if let Some((face, _, _)) = names::split_pick(id)
            && let Some(name) = &print.name
            && let Some(b) = names::brep(self.bodies, &body)
            && b.names.has_faces()
        {
            let found = if face {
                names::find_face(&b.names, name)
            } else {
                names::find_edge(b, name, None)
            };
            return match found.entities[..] {
                [i] if found.outcome == Outcome::Exact => Some(if face {
                    face_id(&body, i)
                } else {
                    edge_id(&body, i)
                }),
                _ => None,
            };
        }
        let kind = id.get(..2)?;
        let fit = |x: &&(String, String, PickPrint)| x.1.starts_with(kind) && fits(print, &x.2);
        let own: Vec<_> = (self.all().iter().filter(fit))
            .filter(|x| x.0 == body)
            .take(2)
            .collect();
        let found = if own.is_empty() {
            self.all().iter().filter(fit).take(2).collect()
        } else {
            own
        };
        match found[..] {
            [x] => Some(x.1.clone()),
            _ => None,
        }
    }
}

/// Whether an open curve goes the other way in `b` than in `a`, or the axis
/// of a round face does. Then a contour changes its side, and a Setup that
/// takes an axis from it is turned over.
pub fn turned_round(a: &PickPrint, b: &PickPrint) -> bool {
    if a.kind != b.kind {
        return false;
    }
    let apart = |p: &[f64], q: &[f64]| -> f64 {
        p.iter().zip(q).map(|(x, y)| (x - y) * (x - y)).sum::<f64>()
    };
    match a.kind.as_str() {
        "line" | "arc" | "ellipse" | "curve" => {
            let ends = |p: &PickPrint| {
                let n = p.at.len() / 3 * 3;
                Some((p.at.get(..3)?.to_vec(), p.at.get(n - 3..n)?.to_vec()))
            };
            let (Some((a0, a1)), Some((b0, b1))) = (ends(a), ends(b)) else {
                return false;
            };
            apart(&a0, &b0) + apart(&a1, &b1) > apart(&a0, &b1) + apart(&a1, &b0)
        }
        "cylinder" | "cone" | "torus" => {
            let n = 3.min(a.dir.len()).min(b.dir.len());
            a.dir[..n]
                .iter()
                .zip(&b.dir[..n])
                .map(|(x, y)| x * y)
                .sum::<f64>()
                < 0.0
        }
        _ => false,
    }
}
