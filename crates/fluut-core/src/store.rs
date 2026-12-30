// SPDX-License-Identifier: MIT OR Apache-2.0

//! The model store (D06 §5): geometry sources loaded once per session, with
//! entity ids. STEP, craft exchange (`.craftx`), STL, DXF and SVG give
//! bodies.

use fluut_cam::blind::BlindFaces;
use fluut_cam::geometry::{BodyGeom, SetupBody};
use fluut_io_2d::Unit;
use fluut_model::Diagnostic;
use fluut_model::hash::sha256_hex;
use fluut_model::project::{GeometrySource, SourceKind};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The bodies of one geometry source and the hash of its file.
#[derive(Debug, Clone, Default)]
pub struct LoadedSource {
    pub hash: String,
    pub bodies: Vec<SetupBody>,
    /// For a linked model (`craftx`): what the file says about the design.
    pub link: Option<LinkInfo>,
    /// The bodies whose file names no unit of length: they were read as if it
    /// were in millimetres (#191).
    pub no_unit: Vec<String>,
    /// The file is a mesh that is not closed (`model.geometry.mesh.open`).
    pub open_mesh: bool,
    /// The layers of a drawing with a curve that could not be read, also
    /// those of which nothing could be (#206).
    pub unread_layers: Vec<String>,
    /// When the file was last written, as the file system says; the Model
    /// panel shows it as the time the design was saved.
    pub modified: Option<std::time::SystemTime>,
}

/// The design behind a linked model, as its exchange file gives it
/// (spec 02 §2.6.4), for the Model panel and the update report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LinkInfo {
    pub source_id: String,
    pub revision: String,
    /// The app (and its version) that wrote the file.
    pub app: Option<String>,
    pub app_version: Option<String>,
    /// The manifest's content hash, as given.
    pub content_hash: Option<String>,
    /// Display unit of the design.
    pub units: Option<String>,
    /// Exposed design parameters, read only.
    pub params: Vec<fluut_io_craftx::Param>,
    pub material: Option<String>,
    pub part_number: Option<String>,
}

/// Id of body `k` of part `bodies/<n>.step` of the design `source_id`:
/// `b-x<8 hex digits of the id's SHA-256>-<n>`, then `-<k>` after the
/// first body of a part. Stable across revisions of one design, and apart
/// from another design's.
pub fn craftx_body_id(source_id: &str, n: u32, k: usize) -> String {
    let h = sha256_hex(source_id.as_bytes());
    let h = h.strip_prefix("sha256:").unwrap_or(&h);
    let mut id = format!("b-x{}-{n}", &h[..8.min(h.len())]);
    if k > 0 {
        id.push_str(&format!("-{k}"));
    }
    id
}

#[derive(Debug, Clone, Default)]
pub struct ModelStore {
    /// Shared with the copies that long jobs work on, until one changes.
    sources: Arc<BTreeMap<String, LoadedSource>>,
    /// A number for the contents of each source that no other contents have,
    /// also not in another store.
    numbers: BTreeMap<String, u64>,
    /// Artwork as it lies on the Sheets, made from the drawings here.
    pub(crate) placed: crate::artwork::Memo,
}

impl ModelStore {
    pub fn new() -> ModelStore {
        ModelStore::default()
    }

    /// Adds a source built in memory (tests, scripts).
    pub fn insert(&mut self, id: &str, src: LoadedSource) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        self.numbers.insert(id.to_owned(), n);
        Arc::make_mut(&mut self.sources).insert(id.to_owned(), src);
    }

    /// The same sources, with a memo of its own: a copy that a job works on
    /// shares no lock with this store (#266).
    pub(crate) fn apart(&self) -> ModelStore {
        ModelStore {
            sources: self.sources.clone(),
            numbers: self.numbers.clone(),
            placed: self.placed.apart(),
        }
    }

    /// See [`ModelStore::numbers`].
    pub(crate) fn number(&self, id: &str) -> Option<u64> {
        self.numbers.get(id).copied()
    }

    pub fn source(&self, id: &str) -> Option<&LoadedSource> {
        self.sources.get(id)
    }

    /// Forgets source `id`.
    pub fn remove(&mut self, id: &str) {
        Arc::make_mut(&mut self.sources).remove(id);
        self.numbers.remove(id);
    }

    /// Every source, by id.
    pub fn sources(&self) -> impl Iterator<Item = (&str, &LoadedSource)> {
        self.sources.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Every body of every source, by source id.
    pub fn bodies(&self) -> impl Iterator<Item = &SetupBody> + Clone {
        self.sources.values().flat_map(|s| s.bodies.iter())
    }

    /// Loads a source from its file, relative to `dir`. A changed file is a
    /// warning (spec 02 §2.6.3); a missing or unreadable one an error.
    pub fn load(&mut self, g: &GeometrySource, dir: &Path) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let path = dir.join(&g.path);
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                out.push(Diagnostic::error(
                    "model.geometry.missing",
                    format!("geometry `{}`: cannot read {}: {e}", g.id, path.display()),
                ));
                return out;
            }
        };
        let hash = sha256_hex(&bytes);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if let Some(h) = &g.hash
            && *h != hash
        {
            out.push(Diagnostic::warning(
                "model.geometry.changed",
                format!(
                    "geometry `{}`: {} changed since it was imported",
                    g.id, g.path
                ),
            ));
        }
        let mut link = None;
        let mut no_unit = Vec::new();
        let mut open_mesh = false;
        let mut unread_layers = Vec::new();
        let bodies = match g.kind {
            SourceKind::Step => load_step(g, &bytes, &mut no_unit, &mut out),
            SourceKind::Craftx => load_craftx(g, &bytes, &mut no_unit, &mut out).map(|(b, l)| {
                link = Some(l);
                b
            }),
            SourceKind::Dxf | SourceKind::Svg => load_2d(g, &bytes, &mut unread_layers, &mut out),
            SourceKind::Stl => load_stl(g, &bytes, &mut open_mesh, &mut out),
            SourceKind::Bitmap => {
                out.push(Diagnostic::error(
                    "model.geometry.kind.unsupported",
                    format!(
                        "geometry `{}`: {} files are not supported yet",
                        g.id,
                        g.kind.as_str()
                    ),
                ));
                None
            }
        };
        let Some(bodies) = bodies else {
            return out;
        };
        if !no_unit.is_empty() {
            out.push(Diagnostic::warning(
                "model.geometry.unit_assumed",
                format!(
                    "geometry `{}`: the file names no unit of length that FluutCAM knows, so \
                     millimetres are taken for {}: compare the size with your design",
                    g.id,
                    body_list(&no_unit)
                ),
            ));
        }
        for e in &g.bodies {
            if !bodies.iter().any(|b| b.id == e.id) {
                out.push(Diagnostic::warning(
                    "model.geometry.body_missing",
                    format!(
                        "geometry `{}`: body `{}` is no longer in the file",
                        g.id, e.id
                    ),
                ));
            }
        }
        self.insert(
            &g.id,
            LoadedSource {
                hash,
                bodies,
                link,
                no_unit,
                open_mesh,
                unread_layers,
                modified,
            },
        );
        out
    }
}

/// `ids` for a message: the first of them and the number of the others.
pub(crate) fn body_list(ids: &[String]) -> String {
    const NAMED: usize = 3;
    let named: Vec<String> = (ids.iter().take(NAMED))
        .map(|id| format!("`{id}`"))
        .collect();
    let bodies = if ids.len() == 1 { "body" } else { "bodies" };
    let more = match ids.len().saturating_sub(NAMED) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!("{bodies} {}{more}", named.join(", "))
}

fn load_step(
    g: &GeometrySource,
    bytes: &[u8],
    no_unit: &mut Vec<String>,
    out: &mut Vec<Diagnostic>,
) -> Option<Vec<SetupBody>> {
    let model = match fluut_io_step::parse(bytes) {
        Ok(m) => m,
        Err(e) => {
            out.push(Diagnostic::error(
                "model.geometry.step",
                format!(
                    "geometry `{}`: not a valid STEP file ({:?}): {}",
                    g.id, e.pos, e.msg
                ),
            ));
            return None;
        }
    };
    let bodies: Vec<SetupBody> = fluut_io_step::map_bodies(&model)
        .into_iter()
        .map(|b| {
            let id = format!("b-{}", b.id);
            if b.units.assumed && !b.body.faces.is_empty() {
                no_unit.push(id.clone());
            }
            SetupBody {
                id,
                geom: BodyGeom::Brep(b.body),
            }
        })
        .collect();
    note_lost(g, &bodies, out);
    let elsewhere = fluut_io_step::parts_elsewhere(&model);
    if !elsewhere.is_empty() {
        const NAMED: usize = 5;
        let named: Vec<String> = (elsewhere.iter().take(NAMED))
            .map(|n| format!("`{n}`"))
            .collect();
        let more = match elsewhere.len().saturating_sub(NAMED) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        let (parts, have, they) = match elsewhere.len() {
            1 => ("1 part".to_owned(), "has", "it is"),
            n => (format!("{n} parts"), "have", "they are"),
        };
        out.push(Diagnostic::warning(
            "model.geometry.parts_elsewhere",
            format!(
                "geometry `{}`: {parts} of the assembly {have} no shape in this file, most \
                 likely because {they} in another file, which is not read, so no toolpath keeps \
                 off: {}{more}",
                g.id,
                named.join(", ")
            ),
        ));
    }
    Some(bodies)
}

/// A warning for each body that is not whole (#189): the calculation and the
/// simulation stop on it, unless the Setup leaves it out. Such a body is kept
/// even if nothing of it could be read, so that they know of it.
fn note_lost(g: &GeometrySource, bodies: &[SetupBody], out: &mut Vec<Diagnostic>) {
    for b in bodies {
        let Some(lost) = BlindFaces::lost_of(b) else {
            continue;
        };
        out.push(if has_shape(b) {
            Diagnostic::warning(
                "model.geometry.faces_skipped",
                format!(
                    "geometry `{}`: {lost}; no toolpath is calculated on this body",
                    g.id
                ),
            )
        } else {
            Diagnostic::warning(
                "model.geometry.body_skipped",
                format!(
                    "geometry `{}`: {lost}; no toolpath is calculated with this body",
                    g.id
                ),
            )
        });
    }
}

/// Whether anything of `b` could be read.
pub(crate) fn has_shape(b: &SetupBody) -> bool {
    match &b.geom {
        BodyGeom::Brep(x) => !x.faces.is_empty(),
        BodyGeom::Wire(_) => true,
    }
}

/// A craft exchange file (spec 02 §2.6.4): its STEP bodies with their face
/// names, and what it says about the design. Reader findings keep their
/// `import.craftx.*` codes.
fn load_craftx(
    g: &GeometrySource,
    bytes: &[u8],
    no_unit: &mut Vec<String>,
    out: &mut Vec<Diagnostic>,
) -> Option<(Vec<SetupBody>, LinkInfo)> {
    let diag = |f: &fluut_io_craftx::Finding| {
        let m = format!("geometry `{}` ({}): {}", g.id, g.path, f.message);
        match f.severity {
            fluut_io_craftx::Severity::Error => Diagnostic::error(f.code, m),
            fluut_io_craftx::Severity::Warning => Diagnostic::warning(f.code, m),
        }
    };
    let mut x = match fluut_io_craftx::read(bytes, &fluut_io_craftx::Options::default()) {
        Ok(x) => x,
        Err(fs) => {
            out.extend(fs.iter().map(diag));
            return None;
        }
    };
    out.extend(x.warnings.iter().map(diag));
    if let Some(l) = &g.link
        && l.source_id != x.source_id
    {
        out.push(Diagnostic::warning(
            "model.link.source_id",
            format!(
                "geometry `{}`: {} now holds design `{}`, not the linked design `{}`; its faces may not match the picks",
                g.id, g.path, x.source_id, l.source_id
            ),
        ));
    }
    let mut bodies: Vec<SetupBody> = Vec::new();
    let mut last = None;
    let mut k = 0;
    let parts = std::mem::take(&mut x.bodies);
    for b in parts {
        k = if last == Some(b.index) { k + 1 } else { 0 };
        last = Some(b.index);
        let id = craftx_body_id(&x.source_id, b.index, k);
        if b.step.units.assumed && !b.step.body.faces.is_empty() {
            no_unit.push(id.clone());
        }
        bodies.push(SetupBody {
            id,
            geom: BodyGeom::Brep(b.step.body),
        });
    }
    note_lost(g, &bodies, out);
    Some((bodies, link_info(x)))
}

fn link_info(x: fluut_io_craftx::Exchange) -> LinkInfo {
    LinkInfo {
        source_id: x.source_id,
        revision: x.revision,
        app: x.source.app,
        app_version: x.source.version,
        content_hash: x.content_hash,
        units: x.units,
        params: x.params,
        material: x.meta.material,
        part_number: x.meta.part_number,
    }
}

/// What the craft exchange file `path` says about its design, without
/// adding it anywhere: to tell whether a project already links it.
pub fn read_link(path: &Path) -> Result<LinkInfo, Vec<Diagnostic>> {
    let bytes = std::fs::read(path).map_err(|e| {
        vec![Diagnostic::error(
            "model.import.read",
            format!("cannot read {}: {e}", path.display()),
        )]
    })?;
    fluut_io_craftx::read(&bytes, &fluut_io_craftx::Options::default())
        .map(link_info)
        .map_err(|fs| {
            fs.iter()
                .filter(|f| f.severity == fluut_io_craftx::Severity::Error)
                .map(|f| Diagnostic::error(f.code, format!("{}: {}", path.display(), f.message)))
                .collect()
        })
}

/// Modelling tolerance of imported 2-D and mesh bodies, in mm.
pub(crate) const TOL_IMPORT: f64 = 1e-4;

/// The project's `unit` as mm per file unit: `Ok(None)` when not given, an
/// error when not a unit.
fn unit_scale(g: &GeometrySource, out: &mut Vec<Diagnostic>) -> Result<Option<f64>, ()> {
    let Some(u) = g.unit.as_deref() else {
        return Ok(None);
    };
    match Unit::parse(u) {
        Some(u) => Ok(Some(u.mm())),
        None => {
            let known: Vec<&str> = Unit::ALL.iter().map(|u| u.as_str()).collect();
            out.push(Diagnostic::error(
                "model.geometry.unit.unknown",
                format!(
                    "geometry `{}`: unit `{u}` is not one of {}",
                    g.id,
                    known.join(", ")
                ),
            ));
            Err(())
        }
    }
}

fn unit_missing(g: &GeometrySource, suggested: Option<Unit>) -> Diagnostic {
    let hint = suggested.map_or(String::new(), |u| {
        format!(" (the file suggests `{}`)", u.as_str())
    });
    Diagnostic::error(
        "model.geometry.unit.missing",
        format!(
            "geometry `{}`: {} files carry no reliable unit; set `unit`{hint}",
            g.id,
            g.kind.as_str()
        ),
    )
}

/// DXF and SVG: one wire body per DXF layer, or one for the SVG file, with
/// ids `b-g1.1`, `b-g1.2`, … in file order. The id of the source is in them,
/// because a project can have several drawings (D19 §3.6).
fn load_2d(
    g: &GeometrySource,
    bytes: &[u8],
    unread: &mut Vec<String>,
    out: &mut Vec<Diagnostic>,
) -> Option<Vec<SetupBody>> {
    let scale = unit_scale(g, out).ok()?;
    let opts = fluut_io_2d::Options {
        scale,
        tol_model: TOL_IMPORT,
        limits: fluut_io_2d::Limits::default(),
    };
    let dxf = g.kind == SourceKind::Dxf;
    let read = if dxf {
        fluut_io_2d::read_dxf(bytes, &opts)
    } else {
        fluut_io_2d::read_svg(bytes, &opts)
    };
    let r = match read {
        Ok(r) => r,
        Err(e) => {
            out.push(Diagnostic::error(
                if dxf {
                    "model.geometry.dxf"
                } else {
                    "model.geometry.svg"
                },
                format!(
                    "geometry `{}`: not a readable {} file: {e}",
                    g.id,
                    g.kind.as_str()
                ),
            ));
            return None;
        }
    };
    if dxf && scale.is_none() {
        out.push(unit_missing(g, r.report.unit));
        return None;
    }
    let rep = &r.report;
    let mut notes: Vec<String> = Vec::new();
    if rep.dropped > 0 {
        notes.push(format!("{} malformed curves dropped", rep.dropped));
    }
    for (what, list) in [("unsupported", &rep.unsupported), ("ignored", &rep.ignored)] {
        if !list.is_empty() {
            let items: Vec<String> = list.iter().map(|(k, n)| format!("{n} {k}")).collect();
            notes.push(format!("{what}: {}", items.join(", ")));
        }
    }
    notes.extend(rep.warnings.iter().cloned());
    if rep.more_warnings > 0 {
        notes.push(format!("{} more warnings", rep.more_warnings));
    }
    for n in notes {
        out.push(Diagnostic::warning(
            "model.geometry.import",
            format!("geometry `{}`: {n}", g.id),
        ));
    }
    if let Some(first) = rep.texts.first() {
        let texts = match rep.text_count {
            1 => "a text that is not outlines".to_owned(),
            n => format!("{n} texts that are not outlines"),
        };
        let more = match rep.texts.len() {
            0 | 1 => String::new(),
            _ => {
                let named = rep.texts.iter().skip(1).take(4);
                let named: Vec<String> = named.map(|t| format!(", \"{t}\"")).collect();
                named.concat()
            }
        };
        let rest = if rep.text_count > 5 { ", …" } else { "" };
        out.push(Diagnostic::warning(
            "art.text.ignored",
            format!(
                "geometry `{}`: the drawing has {texts}: \"{first}\"{more}{rest}. Text is not cut: \
                 change it to outlines in the drawing program",
                g.id
            ),
        ));
    }
    if rep.hidden > 0 {
        out.push(Diagnostic::warning(
            "art.hidden.imported",
            format!(
                "geometry `{}`: the drawing hides {}. They stay hidden, and a pick of the whole \
                 drawing leaves them out",
                g.id,
                curves(rep.hidden)
            ),
        ));
    }
    if rep.stroked > 0 {
        out.push(Diagnostic::warning(
            "art.stroke.only",
            format!(
                "geometry `{}`: {} of the drawing only a line with a width. The middle of the line \
                 is used",
                g.id,
                match rep.stroked {
                    1 => "1 shape is".to_owned(),
                    n => format!("{n} shapes are"),
                }
            ),
        ));
    }
    let bodies: Vec<SetupBody> = (r.wires.into_iter().enumerate())
        .map(|(i, w)| SetupBody {
            id: format!("b-{}.{}", g.id, i + 1),
            geom: BodyGeom::Wire(w),
        })
        .collect();
    unread.extend(r.report.lost_layers.iter().map(ToString::to_string));
    for b in &bodies {
        if let BodyGeom::Wire(w) = &b.geom
            && !w.lost.is_empty()
        {
            unread.push(w.name.clone());
        }
    }
    for l in &r.report.lost_layers {
        out.push(Diagnostic::warning(
            "model.geometry.curves_skipped",
            format!(
                "geometry `{}`: no curve of layer `{l}` could be read, so the layer is not there",
                g.id
            ),
        ));
    }
    for lost in bodies.iter().filter_map(BlindFaces::lost_curves) {
        out.push(Diagnostic::warning(
            "model.geometry.curves_skipped",
            format!(
                "geometry `{}`: {lost}; no toolpath is calculated that picks the whole drawing",
                g.id
            ),
        ));
    }
    Some(bodies)
}

fn curves(n: u32) -> String {
    match n {
        1 => "1 curve".to_owned(),
        n => format!("{n} curves"),
    }
}

/// STL: one body per connected shell, every triangle a planar face (D05 §2.5),
/// with ids `b-1`, `b-2`, … in order of their first triangle.
fn load_stl(
    g: &GeometrySource,
    bytes: &[u8],
    open: &mut bool,
    out: &mut Vec<Diagnostic>,
) -> Option<Vec<SetupBody>> {
    let scale = unit_scale(g, out).ok()?;
    let Some(scale) = scale else {
        out.push(unit_missing(g, None));
        return None;
    };
    let opts = fluut_io_mesh::Options {
        scale: Some(scale),
        tol_model: TOL_IMPORT,
        limits: fluut_io_mesh::Limits::default(),
    };
    let m = match fluut_io_mesh::read_stl(bytes, &opts) {
        Ok(m) => m,
        Err(e) => {
            out.push(Diagnostic::error(
                "model.geometry.stl",
                format!("geometry `{}`: not a readable STL file: {e}", g.id),
            ));
            return None;
        }
    };
    let r = &m.report;
    let mut notes: Vec<String> = Vec::new();
    if r.dropped > 0 {
        notes.push(format!("{} degenerate triangles dropped", r.dropped));
    }
    if r.flipped {
        notes.push("triangle order reversed to match the file normals".into());
    }
    if r.open_edges > 0 {
        notes.push(format!(
            "{} open edges in {} holes",
            r.open_edges, r.boundary_loops
        ));
    }
    if r.non_manifold_edges > 0 {
        notes.push(format!("{} non-manifold edges", r.non_manifold_edges));
    }
    if r.inconsistent_edges > 0 {
        notes.push(format!(
            "{} edges between triangles of opposite orientation",
            r.inconsistent_edges
        ));
    }
    notes.extend(r.warnings.iter().cloned());
    for n in notes {
        out.push(Diagnostic::warning(
            "model.geometry.import",
            format!("geometry `{}`: {n}", g.id),
        ));
    }
    *open = !r.is_closed();
    if *open {
        out.push(Diagnostic::warning(
            "model.geometry.mesh.open",
            format!(
                "geometry `{}`: the mesh is not a closed, consistent surface; toolpaths follow its triangles, but results near the gaps may be wrong",
                g.id
            ),
        ));
    }
    let mut bodies = Vec::new();
    for (i, mut b) in fluut_topo::mesh::to_breps(&m.body).into_iter().enumerate() {
        fluut_topo::pcurve::compute(&mut b);
        // Nothing says which of the bodies a lost triangle belongs to.
        b.lost.extend(r.lost.iter().cloned());
        bodies.push(SetupBody {
            id: format!("b-{}", i + 1),
            geom: BodyGeom::Brep(b),
        });
    }
    note_lost(g, &bodies, out);
    Some(bodies)
}
