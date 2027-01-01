// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork where it lies on a Sheet (D19 §3.3, §3.7), and what a toolpath
//! takes of it.
//!
//! **Its place.** An artwork is made larger, mirrored and turned, in this
//! order; then it is moved so that the anchor of the box round the curves
//! that its drawing shows lies at the anchor of the sheet plus `at`. The
//! coordinates are those of the sheet: from its front left corner, Z 0 on the
//! top.
//!
//! **What a toolpath takes.** [`picked`] gives the curves that a toolpath
//! picks, and a text of exactly these. The calculation gets this geometry and
//! no other, and the hash of the result has this text ([`crate::graph`]). So a
//! toolpath cannot use a curve that its hash does not have.

use crate::store::ModelStore;
use fluut_cam::cutter::geom::curve_box;
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry, edge_id};
use fluut_geom::{Affine, Curve3, Interval, Vec3};
use fluut_io_2d::conic;
use fluut_model::Diagnostic;
use fluut_model::hash::sha256_hex;
use fluut_model::project::{
    Artwork, ArtworkKind, GeometrySource, Inlay, Placed, Project, Setup, SetupKind, SheetAt,
    SourceKind, Toolpath,
};
use fluut_model::setup::ResolvedSetup;
use fluut_topo::{CurveLook, Lost, LostKind, WireBody, WireCurve};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// A box in the plane of the sheet: least X and Y, greatest X and Y, mm.
pub type Box2 = [f64; 4];

/// Whether the file `g` is a drawing, which artwork can show.
pub fn is_drawing(g: &GeometrySource) -> bool {
    matches!(g.kind, SourceKind::Dxf | SourceKind::Svg)
}

/// What cuts an artwork.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum User<'a> {
    /// A toolpath that picks it or a curve of it, on its Setup.
    Toolpath(&'a Setup, &'a Toolpath),
    /// An inlay in its shape.
    Inlay(&'a Inlay),
}

/// What cuts artwork `id`, in project order: the toolpaths, then the inlays.
pub fn users<'a>(p: &'a Project, id: &str) -> Vec<User<'a>> {
    let all = (p.setups.iter()).flat_map(|s| s.toolpaths.iter().map(move |t| (&**s, t)));
    let toolpaths = all.filter(|(_, t)| {
        let picks = t.params.selections();
        (picks.iter()).any(|(_, s)| s.in_artwork().is_some_and(|(a, _)| a == id))
    });
    let inlays = p.inlays.iter().filter(|i| i.artwork == id);
    toolpaths
        .map(|(s, t)| User::Toolpath(s, t))
        .chain(inlays.map(User::Inlay))
        .collect()
}

/// `a1/e-g1.1.17` as the artwork `a1` and the id in its drawing. `None` for
/// an id that is not on a Sheet.
pub fn split(id: &str) -> Option<(&str, &str)> {
    id.split_once('/')
}

/// The curves of an artwork where it lies.
#[derive(Clone, Debug)]
pub struct Lying {
    /// Its id.
    pub artwork: String,
    /// The bodies of its drawing, `a1/b-g1.1`, in the coordinates of the
    /// sheet.
    pub bodies: Vec<SetupBody>,
    /// The box round what the drawing shows, or round everything when it
    /// shows nothing. `None` without a curve.
    pub bounds: Option<Box2>,
    /// From the drawing to the sheet.
    pub place: Affine,
    /// X and Y have different factors, and it has arcs: they are parts of
    /// ellipses now.
    pub bent_arcs: bool,
    /// Hash of each curve of each body.
    curves: Vec<Vec<String>>,
    /// Hash of what a pick of all of it takes.
    whole: String,
}

/// What [`Lying`] was made of.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Key {
    /// Tells the loaded contents of a source from every other; a shape has
    /// none.
    source: u64,
    artwork: String,
    /// All settings of its kind.
    kind: String,
    anchor: &'static str,
    mirror: bool,
    /// `at`, `turn`, `scale` and the size of the sheet.
    numbers: [u64; 7],
}

/// Artwork that was placed before. The graph asks for it with every look at a
/// result.
#[derive(Clone, Debug, Default)]
pub(crate) struct Memo(Arc<Mutex<BTreeMap<Key, Arc<Lying>>>>);

impl Memo {
    /// More than a project has on its Sheets at one time.
    const MAX: usize = 256;

    /// A copy that shares the artwork and not the lock.
    pub(crate) fn apart(&self) -> Memo {
        let now = self.0.lock().map(|m| m.clone()).unwrap_or_default();
        Memo(Arc::new(Mutex::new(now)))
    }

    fn get(&self, key: Key, make: impl FnOnce() -> Lying) -> Arc<Lying> {
        if let Ok(m) = self.0.lock()
            && let Some(x) = m.get(&key)
        {
            return x.clone();
        }
        let x = Arc::new(make());
        if let Ok(mut m) = self.0.lock() {
            if m.len() >= Memo::MAX {
                m.clear();
            }
            m.insert(key, x.clone());
        }
        x
    }
}

/// The artwork on the Sheet `r`, in drawing order. Left out is what cannot be
/// shown: an artwork that is not in the project, one whose file is not
/// loaded, and all of them on a sheet without a size.
pub fn on_sheet(p: &Project, store: &ModelStore, r: &ResolvedSetup) -> Vec<Arc<Lying>> {
    let size = r.sheet.and_then(|s| s.mm());
    let (SetupKind::Sheet, Some([w, l, _]), Some(s)) = (r.kind, size, p.setup(&r.id)) else {
        return Vec::new();
    };
    let lying = |x: &Placed| {
        let a = p.artwork(&x.artwork)?;
        let source = match a.source() {
            Some(s) => store.number(s)?,
            None => u64::MAX,
        };
        let key = Key {
            source,
            artwork: a.id.clone(),
            kind: format!("{:?}", a.kind),
            anchor: x.anchor.as_str(),
            mirror: x.mirror,
            numbers: [
                x.at[0].v,
                x.at[1].v,
                x.turn.v,
                x.scale[0].v,
                x.scale[1].v,
                w,
                l,
            ]
            .map(f64::to_bits),
        };
        let drawing = bodies_of(p, a, store)?;
        Some(store.placed.get(key, || lay(a, x, drawing, [w, l])))
    };
    s.artwork.iter().filter_map(lying).collect()
}

/// The bodies of artwork `a`, before it is placed: those of its drawing, or
/// the curves of its shape. `None` when its file is not loaded.
pub(crate) fn bodies_of(p: &Project, a: &Artwork, store: &ModelStore) -> Option<Vec<SetupBody>> {
    match a.source() {
        Some(s) => drawing(a, p.source(s).filter(|g| is_drawing(g))?, store),
        None => Some(shape::bodies(&a.kind)),
    }
}

/// The bodies of artwork `a` as its file has them: only the layers that it
/// names, and with a body for each layer of which nothing could be read, so
/// that a pick of all of it knows of it. `None` when the file is not loaded.
pub(crate) fn drawing(
    a: &Artwork,
    g: &GeometrySource,
    store: &ModelStore,
) -> Option<Vec<SetupBody>> {
    let src = store.source(&g.id)?;
    let ArtworkKind::File { layers, .. } = &a.kind else {
        return None;
    };
    let on = |l: &str| layers.as_ref().is_none_or(|x| x.iter().any(|y| y == l));
    let mut out = Vec::new();
    let mut names = BTreeSet::new();
    for b in &src.bodies {
        let BodyGeom::Wire(w) = &b.geom else {
            continue;
        };
        names.insert(w.name.as_str());
        let mut w = match layers {
            None => w.clone(),
            // A curve without a layer is on none that can be named.
            Some(_) => w.kept(|i| {
                let layer = w.look(i).and_then(|l| l.layer.as_deref());
                layer.is_some_and(on)
            }),
        };
        // A body of a DXF file is a layer. Nobody knows on which layer of an
        // SVG file the lost curves were.
        if g.kind == SourceKind::Dxf && !on(&w.name) && w.curves.is_empty() {
            w.lost.clear();
        }
        // Nothing of the layers that it names: a new layer elsewhere in the
        // file is no news for it.
        if layers.is_some() && w.curves.is_empty() && w.lost.is_empty() {
            continue;
        }
        out.push(SetupBody {
            id: b.id.clone(),
            geom: BodyGeom::Wire(w),
        });
    }
    let gone = (src.unread_layers.iter()).filter(|l| !names.contains(l.as_str()) && on(l));
    for (i, l) in gone.enumerate() {
        out.push(SetupBody {
            id: format!("b-{}.{}", g.id, src.bodies.len() + i + 1),
            geom: BodyGeom::Wire(WireBody {
                name: l.clone(),
                lost: vec![Lost {
                    kind: LostKind::Curve,
                    number: 0,
                    at: None,
                    why: "nothing of this layer could be read".into(),
                }],
                ..WireBody::default()
            }),
        });
    }
    if out.is_empty() {
        // On the Sheet, but with nothing in it: not the same as not there.
        out.push(SetupBody {
            id: format!("b-{}.0", g.id),
            geom: BodyGeom::Wire(WireBody::default()),
        });
    }
    Some(out)
}

/// One curve of artwork, for lists of them.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveInfo {
    /// The `curve` of a pick.
    pub id: String,
    pub look: CurveLook,
    /// `line`, `circle`, `arc`, `ellipse` or `curve`.
    pub kind: &'static str,
    /// Of a circle or an arc of one, mm.
    pub radius: Option<f64>,
    /// In the coordinates of the drawing.
    pub bounds: Option<Box2>,
}

/// Every curve of the artwork `id`, hidden ones too, as its drawing has them.
/// `None` when the project has no such artwork or its file is not loaded.
pub fn curves(p: &Project, store: &ModelStore, id: &str) -> Option<Vec<CurveInfo>> {
    let a = p.artwork(id)?;
    let mut out = Vec::new();
    for b in &bodies_of(p, a, store)? {
        let BodyGeom::Wire(w) = &b.geom else {
            continue;
        };
        for (i, c) in w.curves.iter().enumerate() {
            let (kind, radius) = crate::prints::curve_kind(c);
            out.push(CurveInfo {
                id: edge_id(&b.id, w.number(i)),
                look: w.look(i).cloned().unwrap_or_default(),
                kind,
                radius,
                bounds: bounds(std::slice::from_ref(c)),
            });
        }
    }
    Some(out)
}

/// The names of `layers` that the drawing does not have.
pub(crate) fn layers_gone<'a>(a: &'a Artwork, store: &ModelStore) -> Vec<&'a str> {
    let ArtworkKind::File { source, layers } = &a.kind else {
        return Vec::new();
    };
    let (Some(layers), Some(src)) = (layers, store.source(source)) else {
        return Vec::new();
    };
    let mut known: BTreeSet<&str> = src.unread_layers.iter().map(String::as_str).collect();
    for b in &src.bodies {
        if let BodyGeom::Wire(w) = &b.geom {
            known.extend(w.looks.iter().filter_map(|l| l.layer.as_deref()));
        }
    }
    let layers = layers.iter().map(String::as_str);
    layers.filter(|l| !known.contains(l)).collect()
}

/// The turn by `degrees`, counter-clockwise about the origin. Quarter turns are
/// exact.
pub fn turned(degrees: f64) -> Affine {
    let d = degrees.rem_euclid(360.0);
    let (s, c) = if d == 0.0 {
        (0.0, 1.0)
    } else if d == 90.0 {
        (1.0, 0.0)
    } else if d == 180.0 {
        (0.0, -1.0)
    } else if d == 270.0 {
        (-1.0, 0.0)
    } else {
        libm::sincos(d.to_radians())
    };
    Affine::from_mat3_translation(
        glam::DMat3::from_cols_array(&[c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0]),
        Vec3::ZERO,
    )
}

/// Where place `at` of the box `b` is.
fn point_of(at: SheetAt, b: Box2) -> [f64; 2] {
    let (fx, fy) = at.part();
    [b[0] + fx * (b[2] - b[0]), b[1] + fy * (b[3] - b[1])]
}

fn lay(a: &Artwork, p: &Placed, bodies: Vec<SetupBody>, sheet: [f64; 2]) -> Lying {
    let [sx, sy] = [p.scale[0].v, p.scale[1].v];
    let flip = if p.mirror { -1.0 } else { 1.0 };
    let shape = Affine::scale(flip * sx, sy, 1.0).then(&turned(p.turn.v));
    let wires: Vec<(String, WireBody)> = (bodies.into_iter())
        .filter_map(|b| match b.geom {
            BodyGeom::Wire(w) => Some((format!("{}/{}", a.id, b.id), w)),
            BodyGeom::Brep(_) => None,
        })
        .collect();
    let shown = wires.iter().any(|(_, w)| w.shown().next().is_some());
    let counted = |w: &WireBody, i: usize| !(shown && w.is_hidden(i));
    let mut round: Vec<WireCurve> = Vec::new();
    let mut bent_arcs = false;
    for (_, w) in &wires {
        for (i, c) in w.curves.iter().enumerate().filter(|(i, _)| counted(w, *i)) {
            round.extend(conic::transform(c, &shape));
            bent_arcs |= sx != sy
                && !w.is_hidden(i)
                && matches!(c.curve, Curve3::Circle { .. } | Curve3::Ellipse { .. });
        }
    }
    let b = bounds(&round).unwrap_or([0.0; 4]);
    let from = point_of(p.anchor, b);
    let to = point_of(p.anchor, [0.0, 0.0, sheet[0], sheet[1]]);
    let by = Vec3::new(
        to[0] + p.at[0].v - from[0],
        to[1] + p.at[1].v - from[1],
        0.0,
    );
    let place = shape.then(&Affine::translation(by));
    let mut out = Lying {
        artwork: a.id.clone(),
        bodies: Vec::new(),
        bounds: (!round.is_empty())
            .then(|| [b[0] + by.x(), b[1] + by.y(), b[2] + by.x(), b[3] + by.y()]),
        place,
        bent_arcs,
        curves: Vec::new(),
        whole: String::new(),
    };
    for (id, w) in wires {
        let w = placed_wire(w, &place);
        let hashes: Vec<String> = w
            .curves
            .iter()
            .map(|c| sha256_hex(format!("{c:?}").as_bytes()))
            .collect();
        out.curves.push(hashes);
        out.bodies.push(SetupBody {
            id,
            geom: BodyGeom::Wire(w),
        });
    }
    let mut text = String::new();
    for (b, hashes) in out.bodies.iter().zip(&out.curves) {
        let BodyGeom::Wire(w) = &b.geom else { continue };
        text.push_str(&format!(
            "{} {:?} {:?} {:?}\n",
            b.id, w.name, w.tol_model, w.lost
        ));
        for (i, h) in hashes.iter().enumerate().filter(|(i, _)| !w.is_hidden(*i)) {
            text.push_str(&format!("{} {h}\n", w.number(i)));
        }
    }
    out.whole = sha256_hex(text.as_bytes());
    out
}

/// The box round the curves of `l` that its place counts, each mapped by `m`,
/// which is of the coordinates of the sheet. `None` without a curve.
pub fn box_after(l: &Lying, m: &Affine) -> Option<Box2> {
    let wires = || {
        (l.bodies.iter()).filter_map(|b| match &b.geom {
            BodyGeom::Wire(w) => Some(w),
            BodyGeom::Brep(_) => None,
        })
    };
    let shown = wires().any(|w| w.shown().next().is_some());
    let mut round = Vec::new();
    for w in wires() {
        let counted = |i: &usize| !(shown && w.is_hidden(*i));
        let all = (0..w.curves.len()).filter(counted);
        round.extend(all.filter_map(|i| conic::transform(&w.curves[i], m).ok()));
    }
    bounds(&round)
}

/// The curves of a shape or of plain curves about its own origin; none for a
/// drawing.
fn shape_curves(kind: &ArtworkKind) -> Vec<Vec<WireCurve>> {
    (shape::bodies(kind).into_iter())
        .filter_map(|b| match b.geom {
            BodyGeom::Wire(w) => Some(w.curves),
            BodyGeom::Brep(_) => None,
        })
        .collect()
}

/// The exact box of a shape about its own origin, as its place counts it.
pub fn shape_box(kind: &ArtworkKind) -> Option<Box2> {
    bounds(&shape_curves(kind).concat())
}

/// Points along each line and arc of a shape, about its own origin: for a
/// picture of it while it is drawn.
pub fn shape_lines(kind: &ArtworkKind) -> Vec<Vec<[f64; 2]>> {
    const STEPS: u32 = 48;
    let all = shape_curves(kind).into_iter().flatten();
    all.map(|c| {
        let n = match c.curve {
            Curve3::Line { .. } => 1,
            _ => STEPS,
        };
        (0..=n)
            .map(|i| {
                let t = c.range.lo + (c.range.hi - c.range.lo) * f64::from(i) / f64::from(n);
                let p = c.curve.eval(t);
                [p.x(), p.y()]
            })
            .collect()
    })
    .collect()
}

/// The `at` of artwork whose box is `b` on a sheet of `sheet`: the opposite of
/// what [`on_sheet`] does with it.
pub fn at_of(anchor: SheetAt, b: Box2, sheet: [f64; 2]) -> [f64; 2] {
    let is = point_of(anchor, b);
    let from = point_of(anchor, [0.0, 0.0, sheet[0], sheet[1]]);
    [is[0] - from[0], is[1] - from[1]]
}

/// `w` mapped by `m`. A curve that is none any more, like one made so small
/// that it has no length, is lost: a pick of the whole says so.
fn placed_wire(w: WireBody, m: &Affine) -> WireBody {
    let maps: Vec<Option<WireCurve>> = (w.curves.iter())
        .map(|c| conic::transform(c, m).ok())
        .collect();
    let mut out = w.kept(|i| maps[i].is_some());
    out.lost.iter_mut().for_each(|l| {
        l.at = l.at.map(|p| m.apply_point(p));
    });
    for (i, _) in maps.iter().enumerate().filter(|(_, c)| c.is_none()) {
        out.lost.push(Lost {
            kind: LostKind::Curve,
            number: u64::from(w.number(i)),
            at: None,
            why: "with this size there is nothing left of it".into(),
        });
    }
    out.curves = maps.into_iter().flatten().collect();
    out
}

/// The exact box round `curves`, to a tenth of a nanometre in splines. The
/// poles of a spline are outside the curve, so their box would not do: an
/// artwork would not lie at the edge where the user put it.
pub(crate) fn bounds(curves: &[WireCurve]) -> Option<Box2> {
    const NEAR: f64 = 1e-7;
    // A side is found after some ten halvings. This stops at input that no
    // one foresaw; the box is a little too large then.
    const MOST: usize = 20_000;
    let mut splines = Vec::new();
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let add = |out: &mut Box2, x: f64, y: f64| {
        *out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
    };
    for c in curves {
        match &c.curve {
            Curve3::BSpline(b) => {
                for t in [c.range.lo, c.range.hi] {
                    let p = c.curve.eval(t);
                    add(&mut out, p.x(), p.y());
                }
                if b.segment_bounds(c.range, 1).is_some() {
                    splines.push(c);
                } else {
                    for (_, p) in c.curve.tessellate(c.range, 1e-5) {
                        add(&mut out, p.x(), p.y());
                    }
                }
            }
            _ => {
                let b = curve_box(&c.curve, c.range);
                add(&mut out, b.min.x(), b.min.y());
                add(&mut out, b.max.x(), b.max.y());
            }
        }
    }
    for side in 0..4 {
        let sign = if side < 2 { -1.0 } else { 1.0 };
        let reach = |c: &WireCurve, r: Interval| {
            let b = curve_box(&c.curve, r);
            sign * [b.min.x(), b.min.y(), b.max.x(), b.max.y()][side]
        };
        let mut best = sign * out[side];
        let mut open: Vec<(f64, &WireCurve, Interval)> = splines
            .iter()
            .map(|c| (reach(c, c.range), *c, c.range))
            .collect();
        // The one that reaches furthest is last.
        open.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut steps = 0;
        while let Some((far, c, r)) = open.pop() {
            if far <= best + NEAR {
                continue;
            }
            steps += 1;
            if steps > MOST {
                best = best.max(far);
                continue;
            }
            let mid = r.at(0.5);
            let p = c.curve.eval(mid);
            best = best.max(sign * [p.x(), p.y()][side % 2]);
            for r in [
                Interval { lo: r.lo, hi: mid },
                Interval { lo: mid, hi: r.hi },
            ] {
                let far = reach(c, r);
                if far > best + NEAR {
                    open.push((far, c, r));
                }
            }
        }
        out[side] = sign * best;
    }
    out.iter().all(|x| x.is_finite()).then_some(out)
}

/// What a toolpath takes of the artwork on its Sheet.
#[derive(Clone, Debug, Default)]
pub struct Picked {
    /// Only the curves that it picks, in the coordinates of the sheet. Of
    /// their looks only `hidden` is left: nothing else can change a result.
    pub geometry: SetupGeometry,
    /// Of everything in `geometry`, for the hash of the result.
    pub text: String,
}

/// The curves of `lying` that toolpath `t` picks. A pick that finds nothing is
/// in the text too: it is an error that a later change can put right.
pub fn picked(lying: &[Arc<Lying>], t: &Toolpath) -> Picked {
    // Whether all of an artwork is picked, and which single curves.
    let mut want: BTreeMap<String, (bool, BTreeSet<String>)> = BTreeMap::new();
    for (_, sel) in t.params.selections() {
        if let Some((a, curve)) = sel.in_artwork() {
            let w = want.entry(a.to_owned()).or_default();
            match curve {
                None => w.0 = true,
                Some(_) => {
                    w.1.insert(sel.id().to_owned());
                }
            }
        }
    }
    let mut out = Picked::default();
    for (id, (whole, mut single)) in want {
        let Some(a) = lying.iter().find(|a| a.artwork == id) else {
            out.text.push_str(&format!("{id:?} is not here\n"));
            continue;
        };
        if whole {
            out.text.push_str(&format!("{id:?} {}\n", a.whole));
        }
        for (b, hashes) in a.bodies.iter().zip(&a.curves) {
            let BodyGeom::Wire(w) = &b.geom else { continue };
            let mut taken = vec![false; w.curves.len()];
            for (i, h) in hashes.iter().enumerate() {
                let e = edge_id(&b.id, w.number(i));
                let one = single.remove(&e);
                if one {
                    let hidden = w.is_hidden(i);
                    out.text
                        .push_str(&format!("{e:?} {h} {hidden} {:?}\n", w.tol_model));
                }
                taken[i] = one || (whole && !w.is_hidden(i));
            }
            let mut k = w.kept(|i| taken[i]);
            for l in &mut k.looks {
                *l = Arc::new(CurveLook {
                    hidden: l.hidden,
                    ..CurveLook::default()
                });
            }
            if !whole {
                // Single curves do not need the rest of the drawing.
                k.name.clear();
                k.lost.clear();
            }
            out.geometry.bodies.push(SetupBody {
                id: b.id.clone(),
                geom: BodyGeom::Wire(k),
            });
        }
        for e in single {
            out.text.push_str(&format!("{e:?} is not here\n"));
        }
    }
    out
}

/// How far the box `b` hangs over each side of a sheet of this size.
pub(crate) fn over_edge(b: Box2, [w, l]: [f64; 2]) -> Vec<(&'static str, f64)> {
    // What an artwork that ends at the edge has by rounding is no news.
    const SLACK: f64 = 1e-6;
    let sides = [
        ("left", -b[0]),
        ("front", -b[1]),
        ("right", b[2] - w),
        ("back", b[3] - l),
    ];
    sides.into_iter().filter(|(_, d)| *d > SLACK).collect()
}

/// What to know about the artwork on the Sheet `r`, whatever toolpaths there
/// are: warnings.
pub(crate) fn notes(p: &Project, store: &ModelStore, r: &ResolvedSetup) -> Vec<Diagnostic> {
    let Some([w, l, _]) = r.sheet.and_then(|s| s.mm()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for a in on_sheet(p, store, r) {
        let Some(art) = p.artwork(&a.artwork) else {
            continue;
        };
        let name = title(art);
        if let Some(b) = a.bounds {
            for (side, d) in over_edge(b, [w, l]) {
                out.push(Diagnostic::warning(
                    "art.place.outside",
                    format!("{name} hangs over the {side} edge of the sheet by {d:.3} mm"),
                ));
            }
        }
        if a.bent_arcs {
            out.push(Diagnostic::warning(
                "art.scale.arcs",
                format!(
                    "the arcs of {name} are parts of ellipses now, because X and Y have \
                     different factors"
                ),
            ));
        }
        let gone = layers_gone(art, store);
        if !gone.is_empty() {
            let gone: Vec<String> = gone.iter().map(|l| format!("`{l}`")).collect();
            out.push(Diagnostic::warning(
                "art.layer.missing",
                format!(
                    "{name} takes only some layers, and its drawing has none named {}",
                    gone.join(", ")
                ),
            ));
        }
    }
    out
}

/// The name of an artwork for a message, with its id.
pub(crate) fn title(a: &Artwork) -> String {
    if a.name.is_empty() {
        format!("artwork `{}`", a.id)
    } else {
        format!("\"{}\" (`{}`)", a.name, a.id)
    }
}

/// The picks of `t` that cannot be on the Sheet `r`, before anything is
/// calculated: bodies, faces and edges of a model, and artwork that is not
/// there.
pub(crate) fn wrong_picks(
    p: &Project,
    store: &ModelStore,
    r: &ResolvedSetup,
    t: &Toolpath,
) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for (field, sel) in t.params.selections() {
        // `param.heights.reference.sheet` says it better.
        if field.starts_with("heights.") {
            continue;
        }
        let d = match (r.kind == SetupKind::Sheet, sel.in_artwork()) {
            (false, None) => continue,
            (false, Some((a, _))) => Diagnostic::error(
                "art.unknown",
                format!("artwork `{a}` can be picked only on a Sheet"),
            ),
            (true, None) => Diagnostic::error(
                "art.unknown",
                format!(
                    "`{}` is not on this Sheet: a toolpath on a Sheet picks artwork",
                    sel.id()
                ),
            ),
            (true, Some((a, _))) => {
                let on = p.setup(&r.id).is_some_and(|s| s.placed(a).is_some());
                match p.artwork(a) {
                    Some(art) if on => {
                        if art.source().is_none_or(|s| store.source(s).is_some()) {
                            continue;
                        }
                        Diagnostic::error(
                            "art.unknown",
                            format!("the file of {} is not loaded", title(art)),
                        )
                    }
                    Some(art) => Diagnostic::error(
                        "art.unknown",
                        format!("{} is not on this Sheet", title(art)),
                    ),
                    None => Diagnostic::error(
                        "art.unknown",
                        format!("artwork `{a}` is not in the project"),
                    ),
                }
            }
        };
        let d = d.at(&field).on(&t.id);
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

pub mod import;
pub(crate) mod shape;
mod summary;

pub use summary::{Part, Summary, summary};

#[cfg(test)]
mod tests;
