// SPDX-License-Identifier: MIT OR Apache-2.0

//! Geometry and topology mapping (design D04 §5) for the S1 spike: every
//! body root becomes a `fluut_topo::BrepBody` in mm and radians. Faces, shells
//! and bodies whose geometry is unsupported or broken are left out and named
//! in `BrepBody::lost`, so that no toolpath is calculated without them (#189).
//! A part of an assembly becomes a body for each of its places (D04 §4).

use crate::parse::{Param, RawEntity, RawModel};
use crate::schema::{BODY_KINDS, BOUNDED_SURFACES, UNREAD_BODY_KINDS, Units, part, parts, units};
use fluut_geom::{
    BSplineCurve2, BSplineCurve3, BSplineSurface, Curve2, Curve3, Frame, Interval, Point2, Point3,
    Surface, Tol, UnitVec3, Vec2, Vec3,
};
use fluut_topo::pcurve::{self, Stats};
use fluut_topo::trim::{self, Outer};
use fluut_topo::{BrepBody, Coedge, Edge, EntityName, Face, Loop, Lost, LostKind, Shell, Vertex};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod assembly;
use assembly::{Assembly, Place};

/// Why an entity could not be mapped.
#[derive(Debug, Clone, PartialEq)]
pub struct MapError {
    pub id: u64,
    pub msg: String,
}

type R<T> = Result<T, MapError>;

fn fail<T>(id: u64, msg: impl Into<String>) -> R<T> {
    Err(MapError {
        id,
        msg: msg.into(),
    })
}

#[derive(Debug, Clone)]
pub struct MappedBody {
    /// The number of the body in the file. A part that is there more than once
    /// has it for its first place, and numbers that the file does not use for
    /// the others.
    pub id: u64,
    pub kind: String,
    /// With what could not be read of it in [`BrepBody::lost`].
    pub body: BrepBody,
    pub units: Units,
    /// P-curves: read from the file (`given`) or projected (D04 §5.2).
    pub pcurves: Stats,
    /// Coedges whose file p-curves were all unusable (unsupported, or off
    /// the 3-D edge by more than `tol_model`) and were projected instead.
    pub pcurves_rejected: usize,
    /// Outer loops of faces bounded only by `FACE_BOUND`.
    pub outer: OuterStats,
    /// STEP id of each face, indexed like `body.faces`.
    pub face_ids: Vec<u64>,
    /// STEP id of each edge, indexed like `body.edges`.
    pub edge_ids: Vec<u64>,
    /// `ADVANCED_FACE` or `EDGE_CURVE` names carried by more than one
    /// entity of the body; they are left out of `body.names`.
    pub repeated_names: Vec<String>,
}

impl MappedBody {
    /// A body that a file has only in a form that cannot be read: the note of
    /// it, and nothing else.
    pub fn unread(number: u64, kind: &str, why: &str) -> MappedBody {
        MappedBody {
            id: number,
            kind: kind.to_owned(),
            body: BrepBody {
                tol_model: 1e-6,
                lost: vec![Lost {
                    kind: LostKind::Body,
                    number,
                    at: None,
                    why: why.to_owned(),
                }],
                ..BrepBody::default()
            },
            units: Units::default(),
            pcurves: Stats::default(),
            pcurves_rejected: 0,
            outer: OuterStats::default(),
            face_ids: Vec::new(),
            edge_ids: Vec::new(),
            repeated_names: Vec::new(),
        }
    }
}

/// How the outer loops of faces with no `FACE_OUTER_BOUND` (allowed in
/// AP203) were chosen. The mapper first takes the loop that is widest in
/// 3-D; once the p-curves are known, [`trim::outer_loop`] decides in the
/// parameter plane and the widest loop stays only where it cannot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OuterStats {
    /// Faces with no `FACE_OUTER_BOUND`.
    pub faces: usize,
    /// Of those, faces with one loop: nothing to choose.
    pub single: usize,
    /// Decided by containment in the parameter plane.
    pub contains: usize,
    /// Decided among loops that wrap round the surface (bands).
    pub wraps: usize,
    /// Undecided faces, where the widest loop was kept.
    pub fallback: Vec<FaceRef>,
    /// Faces where the choice differs from the widest loop.
    pub changed: Vec<OuterChange>,
}

/// A face of a mapped body: its index in `BrepBody::faces` and its STEP id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceRef {
    pub face: u32,
    pub id: u64,
}

/// A face whose outer loop is not its widest one. Loops are indices into
/// `Face::loops`, which follow the order of the face's bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OuterChange {
    pub face: FaceRef,
    pub widest: usize,
    pub chosen: usize,
}

/// Most bodies that the uses of parts in assemblies may give.
const MOST_BODIES: usize = 20_000;

/// The names of the parts of the assemblies in the file that have no shape in
/// it: most likely they are in files of their own, which are not read.
pub fn parts_elsewhere(m: &RawModel) -> Vec<String> {
    Assembly::new(m).parts_elsewhere()
}

/// Maps every body root in the file. One that cannot be read, or whose kind
/// is not supported, comes without faces and with itself in
/// [`BrepBody::lost`]: it is part of the model all the same. So does one whose
/// place in an assembly cannot be read.
pub fn map_bodies(m: &RawModel) -> Vec<MappedBody> {
    let ctx = body_contexts(m);
    let assembly = Assembly::new(m);
    let mut free = (m.index.keys().next_back())
        .and_then(|&last| last.checked_add(1))
        .unwrap_or(1);
    let mut out = Vec::new();
    for (&id, &slot) in &m.index {
        let e = &m.entities[slot as usize];
        let Some(kind) = parts(m, e)
            .into_iter()
            .map(|(n, _)| n)
            .find(|n| BODY_KINDS.contains(n) || UNREAD_BODY_KINDS.contains(n))
        else {
            continue;
        };
        if !is_shape(m, e, kind) {
            continue;
        }
        let u = ctx.get(&id).map_or_else(Units::default, |&c| units(m, c));
        let places = match assembly.places(id) {
            Ok(p) if p.len() == 1 || out.len() + p.len() <= MOST_BODIES => p,
            Ok(_) => {
                let why = format!("the parts of its assembly are more than {MOST_BODIES} bodies");
                out.push(MappedBody::unread(id, kind, &why));
                continue;
            }
            Err(why) => {
                out.push(MappedBody {
                    units: u,
                    ..MappedBody::unread(id, kind, &why)
                });
                continue;
            }
        };
        for (k, place) in places.into_iter().enumerate() {
            let place = place.moves();
            let mut b = map_body(m, (id, kind), u, place);
            b.units.assumed |= place.is_some_and(|p| p.no_unit);
            if k > 0 {
                while m.index.contains_key(&free) {
                    free = free.wrapping_add(1);
                }
                b.id = free;
                free = free.wrapping_add(1);
                if !b.body.name.is_empty() {
                    b.body.name = format!("{} ({})", b.body.name, k + 1);
                }
            }
            out.push(b);
        }
    }
    out
}

/// The body `root` (its number and kind) at `place`.
fn map_body(m: &RawModel, root: (u64, &str), u: Units, place: Option<Place>) -> MappedBody {
    let (id, kind) = root;
    let mut mp = Mapper::new(m, u);
    mp.to = place;
    if let Err(e) = mp.body(id, kind) {
        mp.lose(LostKind::Body, id, &e);
    }
    mp.b.pcurves = vec![None; mp.b.coedges.len()];
    for (c, pc) in std::mem::take(&mut mp.file_pcurves) {
        mp.b.pcurves[c as usize] = Some(pc);
    }
    let given: Vec<bool> = mp.b.pcurves.iter().map(Option::is_some).collect();
    let pcurves = pcurve::compute(&mut mp.b);
    let outer = mp.choose_outer(&given);
    let repeated_names = mp.b.names.drop_repeated();
    MappedBody {
        id,
        kind: kind.to_owned(),
        body: mp.b,
        units: u,
        pcurves,
        pcurves_rejected: mp.pcurves_rejected,
        outer,
        face_ids: mp.face_ids,
        edge_ids: mp.edge_ids,
        repeated_names,
    }
}

/// Whether `e`, of `kind`, adds a shape to the model. Not so a mesh of a solid
/// or shell that is in the file as an exact one too: its last attribute then
/// says of which. Nor a set of loose curves and points, with no surface that
/// has a border.
fn is_shape(m: &RawModel, e: &RawEntity, kind: &str) -> bool {
    let is_a = |p: &Param, want: &dyn Fn(&str) -> bool| {
        let Param::Ref(r) = p else { return false };
        m.get(*r)
            .is_some_and(|e| parts(m, e).iter().any(|(n, _)| want(n)))
    };
    match (kind, part(m, e, kind)) {
        ("TESSELLATED_SOLID" | "TESSELLATED_SHELL", Some(p)) => !p
            .get(2)
            .is_some_and(|of| is_a(of, &|n| BODY_KINDS.contains(&n) || n.ends_with("_SHELL"))),
        ("GEOMETRIC_SET", Some([_, Param::List(items)])) => items
            .iter()
            .any(|i| is_a(i, &|n| BOUNDED_SURFACES.contains(&n))),
        ("GEOMETRIC_SET", _) => false,
        _ => true,
    }
}

/// Body root → representation context, from every representation that
/// lists the body among its items.
fn body_contexts(m: &RawModel) -> BTreeMap<u64, u64> {
    let mut out = BTreeMap::new();
    for e in &m.entities {
        for (name, p) in parts(m, e) {
            if !name.ends_with("REPRESENTATION") {
                continue;
            }
            if let [_, Param::List(items), Param::Ref(ctx)] = p {
                for it in items {
                    if let Param::Ref(i) = it {
                        out.insert(*i, *ctx);
                    }
                }
            }
        }
    }
    out
}

/// The `name` attribute (the first one) of a representation item, unless
/// it is empty (D04 §5.2).
fn entity_name(p: &[Param]) -> Option<&str> {
    match p.first() {
        Some(Param::Str(s)) if !s.trim().is_empty() => Some(s),
        _ => None,
    }
}

fn real(id: u64, p: Option<&Param>) -> R<f64> {
    match p {
        Some(Param::Real(x)) => Ok(*x),
        Some(Param::Int(i)) => Ok(*i as f64),
        Some(Param::Typed(_, x)) => real(id, Some(x)),
        _ => fail(id, "expected a number"),
    }
}

fn int(id: u64, p: Option<&Param>) -> R<i64> {
    match p {
        Some(Param::Int(i)) => Ok(*i),
        _ => fail(id, "expected an integer"),
    }
}

fn reference(id: u64, p: Option<&Param>) -> R<u64> {
    match p {
        Some(Param::Ref(r)) => Ok(*r),
        _ => fail(id, "expected a reference"),
    }
}

fn list(id: u64, p: Option<&Param>) -> R<&[Param]> {
    match p {
        Some(Param::List(l)) => Ok(l),
        _ => fail(id, "expected a list"),
    }
}

fn boolean(id: u64, p: Option<&Param>) -> R<bool> {
    match p {
        Some(Param::Enum(e)) if &**e == "T" => Ok(true),
        Some(Param::Enum(e)) if &**e == "F" => Ok(false),
        _ => fail(id, "expected .T. or .F."),
    }
}

fn reals(id: u64, p: Option<&Param>) -> R<Vec<f64>> {
    list(id, p)?.iter().map(|x| real(id, Some(x))).collect()
}

fn refs(id: u64, p: Option<&Param>) -> R<Vec<u64>> {
    list(id, p)?
        .iter()
        .map(|x| reference(id, Some(x)))
        .collect()
}

/// Knot vector from distinct knots and multiplicities.
fn expand_knots(id: u64, mults: &[i64], knots: &[f64]) -> R<Vec<f64>> {
    if mults.len() != knots.len() || mults.iter().any(|m| !(1..=64).contains(m)) {
        return fail(id, "bad knot multiplicities");
    }
    Ok(knots
        .iter()
        .zip(mults)
        .flat_map(|(&k, &m)| std::iter::repeat_n(k, m as usize))
        .collect())
}

struct Mapper<'a> {
    m: &'a RawModel,
    len: f64,
    ang: f64,
    /// Where the body is, unless it is where its own numbers say.
    to: Option<Place>,
    tol: Tol,
    b: BrepBody,
    curves: BTreeMap<u64, u32>,
    surfaces: BTreeMap<u64, u32>,
    vertices: BTreeMap<u64, u32>,
    edges: BTreeMap<u64, u32>,
    depth: u32,
    /// Edge → (surface id, 2-D curve id) of each `PCURVE` of its
    /// `SURFACE_CURVE` or `SEAM_CURVE`.
    edge_pcurves: BTreeMap<u32, Vec<(u64, u64)>>,
    /// Coedge → usable file p-curve.
    file_pcurves: BTreeMap<u32, Curve2>,
    pcurves_rejected: usize,
    /// Faces with no `FACE_OUTER_BOUND`, with their STEP ids.
    no_outer: Vec<(u32, u64)>,
    /// STEP id of each face and edge added, by index.
    face_ids: Vec<u64>,
    edge_ids: Vec<u64>,
}

impl<'a> Mapper<'a> {
    fn new(m: &'a RawModel, u: Units) -> Self {
        let tol_model = u.uncertainty_mm.unwrap_or(1e-6).clamp(1e-7, 1e-2);
        Mapper {
            m,
            len: u.length_mm,
            ang: u.angle_rad,
            to: None,
            tol: Tol::for_machining(tol_model, 0.01),
            b: BrepBody {
                tol_model,
                ..Default::default()
            },
            curves: BTreeMap::new(),
            surfaces: BTreeMap::new(),
            vertices: BTreeMap::new(),
            edges: BTreeMap::new(),
            depth: 0,
            edge_pcurves: BTreeMap::new(),
            file_pcurves: BTreeMap::new(),
            pcurves_rejected: 0,
            no_outer: Vec::new(),
            face_ids: Vec::new(),
            edge_ids: Vec::new(),
        }
    }

    /// Notes that part `id` of the body could not be read, because of `e`.
    fn lose(&mut self, kind: LostKind, id: u64, e: &MapError) {
        let why = if e.id == id {
            e.msg.clone()
        } else {
            format!("#{}: {}", e.id, e.msg)
        };
        self.b.lost.push(Lost {
            kind,
            number: id,
            at: self.place(id),
            why,
        });
    }

    /// A place on the edges of the entity `id`, which could not be read: the
    /// first vertex in it, else the first corner of a polygon.
    fn place(&self, id: u64) -> Option<Point3> {
        /// Entities to look at: a face has its first vertex among its first
        /// ten.
        const MOST: usize = 10_000;
        fn refs(p: &Param, out: &mut Vec<u64>) {
            match p {
                Param::Ref(r) => out.push(*r),
                Param::List(l) => l.iter().for_each(|p| refs(p, out)),
                Param::Typed(_, p) => refs(p, out),
                _ => {}
            }
        }
        let mut seen = BTreeSet::new();
        let mut stack = vec![id];
        let mut corner = None;
        while let Some(id) = stack.pop() {
            if !seen.insert(id) || seen.len() > MOST {
                continue;
            }
            let Some(e) = self.m.get(id) else { continue };
            let mut next = Vec::new();
            for (name, params) in parts(self.m, e) {
                let from = next.len();
                params.iter().for_each(|p| refs(p, &mut next));
                let points = || next[from..].iter().find_map(|&r| self.point(r).ok());
                match name {
                    "VERTEX_POINT" => {
                        if let Some(p) = points() {
                            return Some(p);
                        }
                    }
                    "POLY_LOOP" if corner.is_none() => corner = points(),
                    _ => {}
                }
            }
            // In the order of the file.
            stack.extend(next.into_iter().rev());
        }
        corner
    }

    fn entity(&self, id: u64) -> R<&'a RawEntity> {
        self.m.get(id).ok_or(MapError {
            id,
            msg: "dangling reference".into(),
        })
    }

    /// The single part of a simple entity, with its name.
    fn simple(&self, id: u64) -> R<(&'a str, &'a [Param])> {
        let m = self.m;
        match self.entity(id)? {
            RawEntity::Simple { kind, params, .. } => Ok((m.keywords.name(*kind), params)),
            RawEntity::Complex { .. } => fail(id, "unexpected complex entity"),
        }
    }

    fn expect(&self, id: u64, want: &str) -> R<&'a [Param]> {
        let (n, p) = self.simple(id)?;
        if n == want {
            Ok(p)
        } else {
            fail(id, format!("expected {want}, found {n}"))
        }
    }

    fn point(&self, id: u64) -> R<Point3> {
        let p = self.own_point(id)?;
        Ok(self.to.map_or(p, |t| t.point(p)))
    }

    fn direction(&self, id: u64) -> R<Vec3> {
        Ok(self.turned(self.own_direction(id)?))
    }

    fn turned(&self, v: Vec3) -> Vec3 {
        self.to.map_or(v, |t| t.vec(v))
    }

    /// The point as the file has it, before the body is put in its place.
    fn own_point(&self, id: u64) -> R<Point3> {
        let p = self.expect(id, "CARTESIAN_POINT")?;
        let c = reals(id, p.get(1))?;
        let s = self.len;
        match c[..] {
            [x, y, z] => Ok(Point3::new(x * s, y * s, z * s)),
            [x, y] => Ok(Point3::new(x * s, y * s, 0.0)),
            _ => fail(id, "point needs 2 or 3 coordinates"),
        }
    }

    /// As [`Mapper::own_point`].
    fn own_direction(&self, id: u64) -> R<Vec3> {
        let p = self.expect(id, "DIRECTION")?;
        match reals(id, p.get(1))?[..] {
            [x, y, z] => Ok(Vec3::new(x, y, z)),
            [x, y] => Ok(Vec3::new(x, y, 0.0)),
            _ => fail(id, "direction needs 2 or 3 components"),
        }
    }

    fn unit(&self, id: u64, v: Vec3) -> R<UnitVec3> {
        UnitVec3::new(v).ok_or(MapError {
            id,
            msg: "zero direction".into(),
        })
    }

    fn frame(&self, id: u64) -> R<Frame> {
        let p = self.expect(id, "AXIS2_PLACEMENT_3D")?;
        let o = self.own_point(reference(id, p.get(1))?)?;
        let z = match p.get(2) {
            Some(Param::Ref(r)) => self.own_direction(*r)?,
            _ => Vec3::new(0.0, 0.0, 1.0),
        };
        let x = match p.get(3) {
            Some(Param::Ref(r)) => self.own_direction(*r)?,
            _ => Vec3::new(1.0, 0.0, 0.0),
        };
        Frame::new(o, z, x)
            .or_else(|| {
                // Reference direction parallel to the axis: pick any.
                // Directions need not be unit length (some exporters scale
                // them by the unit conversion), so compare the unit axis.
                let zu = z.length();
                let alt = if zu > 0.0 && (z.x() / zu).abs() < 0.9 {
                    Vec3::new(1.0, 0.0, 0.0)
                } else {
                    Vec3::new(0.0, 1.0, 0.0)
                };
                Frame::new(o, z, alt)
            })
            .and_then(|f| self.to.map_or(Some(f), |t| t.frame(&f)))
            .ok_or(MapError {
                id,
                msg: "degenerate placement".into(),
            })
    }

    fn curve(&mut self, id: u64) -> R<u32> {
        if let Some(&c) = self.curves.get(&id) {
            return Ok(c);
        }
        self.depth += 1;
        if self.depth > 16 {
            self.depth -= 1;
            return fail(id, "curve nesting too deep");
        }
        let c = self.curve_geom(id);
        self.depth -= 1;
        let c = c?;
        self.b.curves.push(c);
        let i = self.b.curves.len() as u32 - 1;
        self.curves.insert(id, i);
        Ok(i)
    }

    fn curve_geom(&mut self, id: u64) -> R<Curve3> {
        let e = self.entity(id)?;
        if let RawEntity::Complex { .. } = e {
            return self.bspline_curve(id, e);
        }
        let (name, p) = self.simple(id)?;
        let s = self.len;
        let bad = |what: &str| MapError {
            id,
            msg: format!("invalid {what}"),
        };
        match name {
            "LINE" => {
                let o = self.point(reference(id, p.get(1))?)?;
                let v = self.expect(reference(id, p.get(2))?, "VECTOR")?;
                let d = self.direction(reference(id, v.get(1))?)?;
                Ok(Curve3::line(o, self.unit(id, d)?))
            }
            "CIRCLE" => {
                let f = self.frame(reference(id, p.get(1))?)?;
                Curve3::circle(f, real(id, p.get(2))? * s).ok_or_else(|| bad("circle"))
            }
            "ELLIPSE" => {
                let f = self.frame(reference(id, p.get(1))?)?;
                let (a, b) = (real(id, p.get(2))? * s, real(id, p.get(3))? * s);
                Curve3::ellipse(f, a, b).ok_or_else(|| bad("ellipse"))
            }
            "B_SPLINE_CURVE_WITH_KNOTS" => self.bspline_curve(id, e),
            "SURFACE_CURVE" | "SEAM_CURVE" => {
                let c = self.curve(reference(id, p.get(1))?)?;
                Ok(self.b.curves[c as usize].clone())
            }
            n => fail(id, format!("unsupported curve {n}")),
        }
    }

    fn bspline_curve(&self, id: u64, e: &RawEntity) -> R<Curve3> {
        let (deg, knots, poles, weights) = self.bspline_parts(id, e)?;
        let poles: Vec<Point3> = poles.into_iter().map(|r| self.point(r)).collect::<R<_>>()?;
        BSplineCurve3::new(deg, knots, poles, weights)
            .map(|c| Curve3::BSpline(Arc::new(c)))
            .map_err(|err| MapError {
                id,
                msg: format!("B-spline curve: {err:?}"),
            })
    }

    /// Degree, expanded knots, pole references and weights of a B-spline
    /// curve in simple or complex form.
    #[allow(clippy::type_complexity)]
    fn bspline_parts(
        &self,
        id: u64,
        e: &RawEntity,
    ) -> R<(u8, Vec<f64>, Vec<u64>, Option<Vec<f64>>)> {
        let m = self.m;
        // Simple form: (name, degree, poles, form, closed, self_int, mults, knots, spec).
        // Complex form: B_SPLINE_CURVE(degree, poles, …), _WITH_KNOTS(mults, knots, …).
        let (deg, poles, mults, knots) = match e {
            RawEntity::Simple { params: p, .. } => (p.get(1), p.get(2), p.get(6), p.get(7)),
            RawEntity::Complex { .. } => {
                let b = part(m, e, "B_SPLINE_CURVE").ok_or(MapError {
                    id,
                    msg: "unsupported complex curve".into(),
                })?;
                let k = part(m, e, "B_SPLINE_CURVE_WITH_KNOTS").ok_or(MapError {
                    id,
                    msg: "B-spline curve without knots".into(),
                })?;
                (b.first(), b.get(1), k.first(), k.get(1))
            }
        };
        let weights = match part(m, e, "RATIONAL_B_SPLINE_CURVE") {
            Some(w) => Some(reals(id, w.first())?),
            None => None,
        };
        let deg = int(id, deg)?;
        let poles = refs(id, poles)?;
        let mults: Vec<i64> = list(id, mults)?
            .iter()
            .map(|x| int(id, Some(x)))
            .collect::<R<_>>()?;
        let knots = expand_knots(id, &mults, &reals(id, knots)?)?;
        let deg = u8::try_from(deg).map_err(|_| MapError {
            id,
            msg: "bad degree".into(),
        })?;
        Ok((deg, knots, poles, weights))
    }

    /// A 2-D curve of a `PCURVE`, its coordinates multiplied by `scale`
    /// (the units of the surface's u and v).
    fn curve2(&self, id: u64, scale: (f64, f64)) -> R<Curve2> {
        let (su, sv) = scale;
        let e = self.entity(id)?;
        let pt = |r: u64| -> R<Point2> {
            let p = self.expect(r, "CARTESIAN_POINT")?;
            match reals(r, p.get(1))?[..] {
                [x, y] | [x, y, _] => Ok(Point2::new(x * su, y * sv)),
                _ => fail(r, "2-D point needs 2 coordinates"),
            }
        };
        let dir = |r: u64| -> R<(f64, f64)> {
            let p = self.expect(r, "DIRECTION")?;
            let (x, y) = match reals(r, p.get(1))?[..] {
                [x, y] | [x, y, _] => (x, y),
                _ => return fail(r, "2-D direction needs 2 components"),
            };
            let n = libm::hypot(x, y);
            if n.is_finite() && n > 0.0 {
                Ok((x / n, y / n))
            } else {
                fail(r, "zero direction")
            }
        };
        let spline = |e: &RawEntity| -> R<Curve2> {
            let (deg, knots, poles, weights) = self.bspline_parts(id, e)?;
            let poles = poles.into_iter().map(pt).collect::<R<_>>()?;
            BSplineCurve2::new(deg, knots, poles, weights)
                .map(|c| Curve2::BSpline(Arc::new(c)))
                .map_err(|err| MapError {
                    id,
                    msg: format!("2-D B-spline curve: {err:?}"),
                })
        };
        if let RawEntity::Complex { .. } = e {
            return spline(e);
        }
        let (name, p) = self.simple(id)?;
        match name {
            "LINE" => {
                let o = pt(reference(id, p.get(1))?)?;
                let v = self.expect(reference(id, p.get(2))?, "VECTOR")?;
                let (dx, dy) = dir(reference(id, v.get(1))?)?;
                let mag = real(id, v.get(2))?;
                Ok(Curve2::Line {
                    origin: o,
                    dir: Vec2::new(dx * mag * su, dy * mag * sv),
                })
            }
            "CIRCLE" | "ELLIPSE" => {
                let pl = self.expect(reference(id, p.get(1))?, "AXIS2_PLACEMENT_2D")?;
                let c = pt(reference(id, pl.get(1))?)?;
                let (xx, xy) = match pl.get(2) {
                    Some(Param::Ref(r)) => dir(*r)?,
                    _ => (1.0, 0.0),
                };
                let r1 = real(id, p.get(2))?;
                let r2 = if name == "ELLIPSE" {
                    real(id, p.get(3))?
                } else {
                    r1
                };
                if !(r1.is_finite() && r2.is_finite() && r1 > 0.0 && r2 > 0.0) {
                    return fail(id, "bad radius");
                }
                Ok(Curve2::Ellipse {
                    centre: c,
                    a: Vec2::new(xx * r1 * su, xy * r1 * sv),
                    b: Vec2::new(-xy * r2 * su, xx * r2 * sv),
                })
            }
            "B_SPLINE_CURVE_WITH_KNOTS" => spline(e),
            n => fail(id, format!("unsupported 2-D curve {n}")),
        }
    }

    /// Units of a surface's (u, v) in the file: lengths or angles.
    fn param_scale(&self, s: &Surface) -> Option<(f64, f64)> {
        let (len, ang) = (self.len, self.ang);
        fn curve(c: &Curve3, len: f64, ang: f64) -> f64 {
            match c {
                Curve3::Line { .. } => len,
                Curve3::Circle { .. } | Curve3::Ellipse { .. } => ang,
                Curve3::BSpline(_) => 1.0,
                Curve3::Offset { basis, .. } => curve(basis, len, ang),
            }
        }
        Some(match s {
            Surface::Plane { .. } => (len, len),
            Surface::Cylinder { .. } | Surface::Cone { .. } => (ang, len),
            Surface::Sphere { .. } | Surface::Torus { .. } => (ang, ang),
            Surface::BSpline(_) => (1.0, 1.0),
            Surface::Extrusion { profile, .. } => (curve(profile, len, ang), len),
            Surface::Revolution { profile, .. } => (ang, curve(profile, len, ang)),
            Surface::Offset { .. } => return None,
        })
    }

    /// `pc` with its parameter changed to the edge's, if it then lies
    /// within `tol_model` of the edge: as is, or after the affine change of
    /// parameter that matches the edge's ends.
    fn fit_param(&self, surface: u32, edge: u32, pc: &Curve2) -> Option<Curve2> {
        let s = &self.b.surfaces[surface as usize];
        let e = &self.b.edges[edge as usize];
        let c3 = &self.b.curves[e.curve? as usize];
        let tol = self.b.tol_model;
        let ok = |a: f64, b: f64| {
            pc.reparametrised(a, b)
                .filter(|r| pcurve::deviation(s, c3, e.range, r) <= tol)
        };
        if let Some(r) = ok(0.0, 1.0) {
            return Some(r);
        }
        let (t0, t1) = (e.range.lo, e.range.hi);
        let h = t1 - t0;
        if h.is_nan() || h <= 0.0 {
            return None;
        }
        let s0 = pcurve::locate(s, pc, c3.eval(t0), t0, tol)?;
        let s1 = pcurve::locate(s, pc, c3.eval(t1), t1, tol)?;
        let period = match pc {
            Curve2::Ellipse { .. } => Some(std::f64::consts::TAU),
            Curve2::BSpline(b) => Some(b.domain().length()),
            Curve2::Line { .. } => None,
        };
        let mut ends = vec![s1];
        if let Some(p) = period {
            ends.extend([s1 + p, s1 - p]);
        }
        for s1 in ends {
            let mut b = (s1 - s0) / h;
            if matches!(pc, Curve2::Ellipse { .. }) && (b.abs() - 1.0).abs() < 1e-6 {
                b = b.signum();
            }
            if let Some(r) = ok(s0 - b * t0, b) {
                return Some(r);
            }
        }
        None
    }

    /// Maps the file p-curves of one face's coedges, if any. The two
    /// p-curves of a seam edge go to its two coedges in the order that
    /// best joins them to their neighbours.
    fn face_pcurves(&mut self, sid: u64, surface: u32, lids: &[u32]) {
        let Some(scale) = self.param_scale(&self.b.surfaces[surface as usize]) else {
            return;
        };
        let mut per_edge: BTreeMap<u32, Vec<Curve2>> = BTreeMap::new();
        let mut uses: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        let mut order = Vec::new();
        for &l in lids {
            for &c in &self.b.loops[l as usize].coedges {
                let edge = self.b.coedges[c as usize].edge;
                let Some(list) = self.edge_pcurves.get(&edge) else {
                    continue;
                };
                if !list.iter().any(|(s, _)| *s == sid) {
                    continue;
                }
                order.push((l, c));
                uses.entry(edge).or_default().push(c);
                if per_edge.contains_key(&edge) {
                    continue;
                }
                let ok: Vec<Curve2> = list
                    .iter()
                    .filter(|(s, _)| *s == sid)
                    .filter_map(|&(_, c2)| self.curve2(c2, scale).ok())
                    .filter_map(|pc| self.fit_param(surface, edge, &pc))
                    .collect();
                per_edge.insert(edge, ok);
            }
        }
        let mut got: BTreeMap<u32, Curve2> = BTreeMap::new();
        let mut seams = Vec::new();
        for (edge, cs) in &uses {
            let cands = &per_edge[edge];
            if cs.len() == 2 {
                // A seam needs both p-curves; else both coedges are projected.
                if cands.len() >= 2 {
                    seams.push((cs[0], cs[1], cands[0].clone(), cands[1].clone()));
                }
            } else if let Some(pc) = cands.first() {
                for &c in cs {
                    got.insert(c, pc.clone());
                }
            }
        }
        for (ca, cb, a, b) in seams {
            let cost = |x: &Curve2, y: &Curve2| {
                self.joint_gap(ca, x, lids, &got) + self.joint_gap(cb, y, lids, &got)
            };
            let (pa, pb) = if cost(&b, &a) < cost(&a, &b) {
                (b, a)
            } else {
                (a, b)
            };
            got.insert(ca, pa);
            got.insert(cb, pb);
        }
        for (_, c) in order {
            match got.remove(&c) {
                Some(pc) => {
                    self.file_pcurves.insert(c, pc);
                }
                None => self.pcurves_rejected += 1,
            }
        }
    }

    /// Distance in (u, v) from coedge `c` with p-curve `pc` to the ends of
    /// its neighbours in the loop that already have one.
    fn joint_gap(&self, c: u32, pc: &Curve2, lids: &[u32], got: &BTreeMap<u32, Curve2>) -> f64 {
        let ends = |c: u32, pc: &Curve2| {
            let ce = &self.b.coedges[c as usize];
            let r = self.b.edges[ce.edge as usize].range;
            let (p, q) = (pc.eval(r.lo), pc.eval(r.hi));
            if ce.forward { (p, q) } else { (q, p) }
        };
        let (start, end) = ends(c, pc);
        let mut gap = 0.0;
        for &l in lids {
            let cs = &self.b.loops[l as usize].coedges;
            let Some(i) = cs.iter().position(|&x| x == c) else {
                continue;
            };
            let n = cs.len();
            let (prev, next) = (cs[(i + n - 1) % n], cs[(i + 1) % n]);
            if let Some(p) = got.get(&prev) {
                gap += ends(prev, p).1.distance(start);
            }
            if let Some(p) = got.get(&next) {
                gap += ends(next, p).0.distance(end);
            }
        }
        gap
    }

    fn surface(&mut self, id: u64) -> R<u32> {
        if let Some(&s) = self.surfaces.get(&id) {
            return Ok(s);
        }
        let s = self.surface_geom(id)?;
        self.b.surfaces.push(s);
        let i = self.b.surfaces.len() as u32 - 1;
        self.surfaces.insert(id, i);
        Ok(i)
    }

    fn surface_geom(&mut self, id: u64) -> R<Surface> {
        let e = self.entity(id)?;
        if let RawEntity::Complex { .. } = e {
            return self.bspline_surface(id, e);
        }
        let (name, p) = self.simple(id)?;
        let s = self.len;
        let bad = |what: &str| MapError {
            id,
            msg: format!("invalid {what}"),
        };
        match name {
            "PLANE" => Ok(Surface::plane(self.frame(reference(id, p.get(1))?)?)),
            "CYLINDRICAL_SURFACE" => {
                let f = self.frame(reference(id, p.get(1))?)?;
                Surface::cylinder(f, real(id, p.get(2))? * s).ok_or_else(|| bad("cylinder"))
            }
            "CONICAL_SURFACE" => {
                let f = self.frame(reference(id, p.get(1))?)?;
                let (r, a) = (real(id, p.get(2))? * s, real(id, p.get(3))? * self.ang);
                Surface::cone(f, r, a).ok_or_else(|| bad("cone"))
            }
            "SPHERICAL_SURFACE" => {
                let f = self.frame(reference(id, p.get(1))?)?;
                Surface::sphere(f, real(id, p.get(2))? * s).ok_or_else(|| bad("sphere"))
            }
            "TOROIDAL_SURFACE" | "DEGENERATE_TOROIDAL_SURFACE" => {
                let f = self.frame(reference(id, p.get(1))?)?;
                let (a, b) = (real(id, p.get(2))? * s, real(id, p.get(3))? * s);
                Surface::torus(f, a, b).ok_or_else(|| bad("torus"))
            }
            "SURFACE_OF_LINEAR_EXTRUSION" => {
                let c = self.curve(reference(id, p.get(1))?)?;
                let v = self.expect(reference(id, p.get(2))?, "VECTOR")?;
                let d = self.direction(reference(id, v.get(1))?)?;
                Ok(Surface::extrusion(
                    self.b.curves[c as usize].clone(),
                    self.unit(id, d)?,
                ))
            }
            "SURFACE_OF_REVOLUTION" => {
                let c = self.curve(reference(id, p.get(1))?)?;
                let ax = self.expect(reference(id, p.get(2))?, "AXIS1_PLACEMENT")?;
                let o = self.point(reference(id, ax.get(1))?)?;
                let d = match ax.get(2) {
                    Some(Param::Ref(r)) => self.direction(*r)?,
                    _ => self.turned(Vec3::new(0.0, 0.0, 1.0)),
                };
                Ok(Surface::revolution(
                    self.b.curves[c as usize].clone(),
                    o,
                    self.unit(id, d)?,
                ))
            }
            "B_SPLINE_SURFACE_WITH_KNOTS" => self.bspline_surface(id, e),
            n => fail(id, format!("unsupported surface {n}")),
        }
    }

    fn bspline_surface(&self, id: u64, e: &RawEntity) -> R<Surface> {
        let m = self.m;
        // Simple: (name, du, dv, poles, form, uc, vc, si, umults, vmults, uknots, vknots, spec).
        let (du, dv, poles, um, vm, uk, vk) = match e {
            RawEntity::Simple { params: p, .. } => (
                p.get(1),
                p.get(2),
                p.get(3),
                p.get(8),
                p.get(9),
                p.get(10),
                p.get(11),
            ),
            RawEntity::Complex { .. } => {
                let b = part(m, e, "B_SPLINE_SURFACE").ok_or(MapError {
                    id,
                    msg: "unsupported complex surface".into(),
                })?;
                let k = part(m, e, "B_SPLINE_SURFACE_WITH_KNOTS").ok_or(MapError {
                    id,
                    msg: "B-spline surface without knots".into(),
                })?;
                (
                    b.first(),
                    b.get(1),
                    b.get(2),
                    k.first(),
                    k.get(1),
                    k.get(2),
                    k.get(3),
                )
            }
        };
        let rows = list(id, poles)?;
        let nu = rows.len();
        let mut pts = Vec::new();
        let mut nv = 0;
        for r in rows {
            let row = refs(id, Some(r))?;
            if nv != 0 && row.len() != nv {
                return fail(id, "ragged pole grid");
            }
            nv = row.len();
            for p in row {
                pts.push(self.point(p)?);
            }
        }
        let weights = match part(m, e, "RATIONAL_B_SPLINE_SURFACE") {
            Some(w) => {
                let mut out = Vec::new();
                for r in list(id, w.first())? {
                    out.extend(reals(id, Some(r))?);
                }
                Some(out)
            }
            None => None,
        };
        let ints = |p: Option<&Param>| -> R<Vec<i64>> {
            list(id, p)?.iter().map(|x| int(id, Some(x))).collect()
        };
        let ku = expand_knots(id, &ints(um)?, &reals(id, uk)?)?;
        let kv = expand_knots(id, &ints(vm)?, &reals(id, vk)?)?;
        let deg = |p| {
            u8::try_from(int(id, p)?).map_err(|_| MapError {
                id,
                msg: "bad degree".into(),
            })
        };
        BSplineSurface::new(deg(du)?, deg(dv)?, ku, kv, pts, nu, nv, weights)
            .map(|s| Surface::BSpline(Arc::new(s)))
            .map_err(|err| MapError {
                id,
                msg: format!("B-spline surface: {err:?}"),
            })
    }

    fn vertex(&mut self, id: u64) -> R<u32> {
        if let Some(&v) = self.vertices.get(&id) {
            return Ok(v);
        }
        let p = self.expect(id, "VERTEX_POINT")?;
        let pt = self.point(reference(id, p.get(1))?)?;
        self.b.vertices.push(Vertex { p: pt });
        let i = self.b.vertices.len() as u32 - 1;
        self.vertices.insert(id, i);
        Ok(i)
    }

    fn edge(&mut self, id: u64) -> R<u32> {
        if let Some(&e) = self.edges.get(&id) {
            return Ok(e);
        }
        let p = self.expect(id, "EDGE_CURVE")?;
        let vs = self.vertex(reference(id, p.get(1))?)?;
        let ve = self.vertex(reference(id, p.get(2))?)?;
        let cref = reference(id, p.get(3))?;
        let c = self.curve(cref)?;
        let same = boolean(id, p.get(4))?;
        let (v0, v1) = if same { (vs, ve) } else { (ve, vs) };
        let curve = &self.b.curves[c as usize];
        let (p0, p1) = (
            self.b.vertices[v0 as usize].p,
            self.b.vertices[v1 as usize].p,
        );
        let range = match curve.natural_range() {
            Some(nat) => {
                let (mut t0, _) = curve.closest(p0, nat, &self.tol);
                let (mut t1, _) = curve.closest(p1, nat, &self.tol);
                let periodic = matches!(curve, Curve3::Circle { .. } | Curve3::Ellipse { .. });
                if periodic && (v0 == v1 || t1 <= t0) {
                    t1 += std::f64::consts::TAU;
                } else if v0 == v1
                    && t0 == t1
                    && curve.eval(nat.lo).distance(curve.eval(nat.hi)) <= self.b.tol_model
                {
                    // A closed B-spline used whole: both ends map to one parameter.
                    (t0, t1) = (nat.lo, nat.hi);
                }
                let closed = curve.eval(nat.lo).distance(curve.eval(nat.hi)) <= self.tol.model;
                if !periodic && v0 == v1 && closed {
                    // A closed B-spline edge runs over the whole curve; the
                    // vertex projects to either end.
                    Some(nat)
                } else {
                    Interval::new(t0.min(t1), t0.max(t1))
                }
            }
            None => {
                let big = Interval { lo: -1e9, hi: 1e9 };
                let (t0, _) = curve.closest(p0, big, &self.tol);
                let (t1, _) = curve.closest(p1, big, &self.tol);
                Interval::new(t0.min(t1), t0.max(t1))
            }
        }
        .ok_or(MapError {
            id,
            msg: "bad edge range".into(),
        })?;
        self.b.edges.push(Edge {
            curve: Some(c),
            range,
            v0,
            v1,
        });
        let i = self.b.edges.len() as u32 - 1;
        self.edges.insert(id, i);
        self.edge_ids.push(id);
        if let Some(n) = entity_name(p) {
            self.b.names.set_edge(i, Some(EntityName::new(n)));
        }
        self.record_pcurves(i, cref);
        Ok(i)
    }

    /// Notes the `PCURVE`s of an edge's `SURFACE_CURVE` or `SEAM_CURVE`.
    /// Broken ones are ignored: the edge is then projected.
    fn record_pcurves(&mut self, edge: u32, curve: u64) {
        let Ok((name, cp)) = self.simple(curve) else {
            return;
        };
        if name != "SURFACE_CURVE" && name != "SEAM_CURVE" {
            return;
        }
        let Ok(items) = refs(curve, cp.get(2)) else {
            return;
        };
        let mut out = Vec::new();
        for it in items {
            let Ok(pp) = self.expect(it, "PCURVE") else {
                continue;
            };
            let (Ok(s), Ok(rep)) = (reference(it, pp.get(1)), reference(it, pp.get(2))) else {
                continue;
            };
            let Ok(dp) = self.expect(rep, "DEFINITIONAL_REPRESENTATION") else {
                continue;
            };
            if let Ok(cs) = refs(rep, dp.get(1))
                && let Some(&c2) = cs.first()
            {
                out.push((s, c2));
            }
        }
        if !out.is_empty() {
            self.edge_pcurves.insert(edge, out);
        }
    }

    /// A face bound as a loop; `orientation` false reverses it.
    fn bound(&mut self, id: u64) -> R<Loop> {
        let (name, p) = self.simple(id)?;
        let outer = match name {
            "FACE_OUTER_BOUND" => true,
            "FACE_BOUND" => false,
            n => return fail(id, format!("unsupported bound {n}")),
        };
        let lp = reference(id, p.get(1))?;
        let orient = boolean(id, p.get(2))?;
        let (lname, lpar) = self.simple(lp)?;
        let mut coedges = Vec::new();
        match lname {
            "EDGE_LOOP" => {
                for oe in refs(lp, lpar.get(1))? {
                    let op = self.expect(oe, "ORIENTED_EDGE")?;
                    let ec = reference(oe, op.get(3))?;
                    let edge = self.edge(ec)?;
                    let o = boolean(oe, op.get(4))?;
                    let same = boolean(ec, self.expect(ec, "EDGE_CURVE")?.get(4))?;
                    coedges.push(Coedge {
                        edge,
                        forward: o == same,
                    });
                }
            }
            "VERTEX_LOOP" => {}
            n => return fail(lp, format!("unsupported loop {n}")),
        }
        if !orient {
            coedges.reverse();
            for c in &mut coedges {
                c.forward = !c.forward;
            }
        }
        let mut ids = Vec::with_capacity(coedges.len());
        for c in coedges {
            self.b.coedges.push(c);
            ids.push(self.b.coedges.len() as u32 - 1);
        }
        Ok(Loop {
            outer,
            coedges: ids,
        })
    }

    fn face(&mut self, id: u64) -> R<u32> {
        let (name, p) = self.simple(id)?;
        if name != "ADVANCED_FACE" && name != "FACE_SURFACE" {
            return fail(id, format!("unsupported face {name}"));
        }
        let mut loops = Vec::new();
        for b in refs(id, p.get(1))? {
            loops.push(self.bound(b)?);
        }
        // AP203 allows faces whose bounds are all FACE_BOUND. One of them
        // is then the outer one: for now the widest in 3-D; `choose_outer`
        // decides in the parameter plane once the p-curves are known.
        let no_outer = !loops.iter().any(|l| l.outer);
        if no_outer {
            let width = |l: &Loop| trim::loop_width(&self.b, &l.coedges);
            let widest =
                (0..loops.len()).max_by(|&i, &j| width(&loops[i]).total_cmp(&width(&loops[j])));
            if let Some(i) = widest {
                loops[i].outer = true;
            }
        }
        let sid = reference(id, p.get(2))?;
        let surface = self.surface(sid)?;
        let same_sense = boolean(id, p.get(3))?;
        let mut lids = Vec::new();
        for l in loops {
            self.b.loops.push(l);
            lids.push(self.b.loops.len() as u32 - 1);
        }
        self.face_pcurves(sid, surface, &lids);
        self.b.faces.push(Face {
            surface,
            same_sense,
            loops: lids,
        });
        let fi = self.b.faces.len() as u32 - 1;
        self.face_ids.push(id);
        if let Some(n) = entity_name(p) {
            self.b.names.set_face(fi, Some(EntityName::new(n)));
        }
        if no_outer {
            self.no_outer.push((fi, id));
        }
        Ok(fi)
    }

    /// Chooses the outer loop of each face with no `FACE_OUTER_BOUND` in
    /// its parameter plane, and re-aligns the p-curves of a face whose
    /// outer loop changes (alignment starts from the outer loop). `given`
    /// marks the p-curves read from the file.
    fn choose_outer(&mut self, given: &[bool]) -> OuterStats {
        let mut st = OuterStats::default();
        for (f, id) in std::mem::take(&mut self.no_outer) {
            st.faces += 1;
            let lids = self.b.faces[f as usize].loops.clone();
            if lids.len() <= 1 {
                st.single += 1;
                continue;
            }
            let widest = lids
                .iter()
                .position(|&l| self.b.loops[l as usize].outer)
                .unwrap_or(0);
            let chosen = match trim::outer_loop(&self.b, f) {
                Outer::Contains(i) => {
                    st.contains += 1;
                    i
                }
                Outer::Wraps(i) => {
                    st.wraps += 1;
                    i
                }
                Outer::Undecided => {
                    st.fallback.push(FaceRef { face: f, id });
                    continue;
                }
            };
            if chosen != widest {
                for (k, &l) in lids.iter().enumerate() {
                    self.b.loops[l as usize].outer = k == chosen;
                }
                pcurve::align_face(&mut self.b, f, given);
                st.changed.push(OuterChange {
                    face: FaceRef { face: f, id },
                    widest,
                    chosen,
                });
            }
        }
        st
    }

    /// The shell `id`, or the note that it is lost.
    fn shell(&mut self, id: u64) {
        if let Err(e) = self.shell_faces(id) {
            self.lose(LostKind::Shell, id, &e);
        }
    }

    fn shell_faces(&mut self, id: u64) -> R<()> {
        let (name, p) = self.simple(id)?;
        let (closed, faces) = match name {
            "CLOSED_SHELL" => (true, refs(id, p.get(1))?),
            "OPEN_SHELL" => (false, refs(id, p.get(1))?),
            "ORIENTED_CLOSED_SHELL" => return self.shell_faces(reference(id, p.get(2))?),
            n => return fail(id, format!("unsupported shell {n}")),
        };
        let mut fs = Vec::new();
        for f in faces {
            match self.face(f) {
                Ok(i) => fs.push(i),
                Err(e) => self.lose(LostKind::Face, f, &e),
            }
        }
        self.b.shells.push(Shell { faces: fs, closed });
        Ok(())
    }

    fn body(&mut self, id: u64, kind: &str) -> R<()> {
        let e = self.entity(id)?;
        let p = part(self.m, e, kind).unwrap_or_default();
        self.b.name = match p.first() {
            Some(Param::Str(s)) => s.to_string(),
            _ => String::new(),
        };
        match kind {
            "MANIFOLD_SOLID_BREP" => self.shell(reference(id, p.get(1))?),
            "BREP_WITH_VOIDS" => {
                self.shell(reference(id, p.get(1))?);
                for v in refs(id, p.get(2))? {
                    self.shell(v);
                }
            }
            "SHELL_BASED_SURFACE_MODEL" => {
                for s in refs(id, p.get(1))? {
                    self.shell(s);
                }
            }
            n => return fail(id, format!("unsupported body {n}")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
