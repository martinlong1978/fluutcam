// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bringing a drawing in as artwork, and taking artwork out again (D19 §3.3).

use super::{Box2, Summary, drawing, is_drawing};
use crate::ops::{ImportReport, declared_unit, fail, next_id, source_kind};
use crate::session::Session;
use crate::store::ModelStore;
use fluut_cam::geometry::{BodyGeom, SetupBody};
use fluut_model::Diagnostic;
use fluut_model::edit::{ArtworkEdit, Edit, EditError};
use fluut_model::project::{Artwork, GeometrySource, Placed, Project, SetupKind, SourceKind};
use std::collections::BTreeSet;
use std::path::Path;

/// What an import of artwork added.
#[derive(Clone, PartialEq, Debug)]
pub struct ArtworkImport {
    /// The id of the new artwork.
    pub artwork: String,
    pub file: ImportReport,
}

/// A drawing file as it would come in, to choose its unit by its size.
#[derive(Clone, PartialEq, Debug)]
pub struct DrawingLook {
    /// The unit that the file names. For a DXF file it is a suggestion only.
    pub declared: Option<&'static str>,
    /// Whether the size depends on the unit that the user chooses: an SVG file
    /// says its own.
    pub needs_unit: bool,
    /// The unit that it was read with.
    pub unit: Option<String>,
    /// Width and height of what the drawing shows, mm; `None` when it has no
    /// curve.
    pub size: Option<[f64; 2]>,
    /// What it shows as lines for a small picture, from 0 to its size. Not
    /// all of a very large drawing.
    pub lines: Vec<Vec<[f64; 2]>>,
    /// How many curves it shows, and how many it hides.
    pub shown: usize,
    pub hidden: usize,
    /// The names of its layers, in order.
    pub layers: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// The units that a DXF file is most often drawn in.
const UNITS: [&str; 5] = ["mm", "cm", "m", "in", "ft"];

/// Points of [`DrawingLook::lines`] in all, about.
const POINTS: usize = 20_000;

fn mm_of(unit: &str) -> Option<f64> {
    fluut_io_2d::Unit::parse(unit).map(fluut_io_2d::Unit::mm)
}

/// An id for new artwork in `p`; see [`Session::free_artwork_id`].
pub fn free_artwork_id(p: &Project) -> String {
    let picks = (p.setups.iter())
        .flat_map(|s| s.toolpaths.iter())
        .flat_map(|t| t.params.selections());
    let picked = picks.filter_map(|(_, s)| Some(s.in_artwork()?.0.to_owned()));
    let ids = p.ids().map(str::to_owned);
    // An inlay keeps the id of removed artwork too, and must not get another.
    let inlaid = p.inlays.iter().map(|i| i.artwork.clone());
    next_id(&ids.chain(picked).chain(inlaid).collect(), "a")
}

impl DrawingLook {
    /// The units to choose from; none when the file says its own.
    pub fn units(&self) -> Vec<&'static str> {
        if !self.needs_unit {
            return Vec::new();
        }
        let more = self.declared.filter(|d| !UNITS.contains(d));
        more.into_iter().chain(UNITS).collect()
    }

    /// Width and height, mm, when `unit` is the unit of the file.
    pub fn size_in(&self, unit: &str) -> Option<[f64; 2]> {
        let [w, h] = self.size?;
        if !self.needs_unit {
            return Some([w, h]);
        }
        let f = mm_of(unit)? / mm_of(self.unit.as_deref()?)?;
        Some([w * f, h * f])
    }
}

/// What a drawing shows, as lines from the lower left corner of `b`.
fn lines(bodies: &[SetupBody], b: Box2) -> Vec<Vec<[f64; 2]>> {
    let chord = (b[2] - b[0]).max(b[3] - b[1]).max(1e-6) / 500.0;
    let (mut out, mut points) = (Vec::new(), 0);
    for body in bodies {
        let BodyGeom::Wire(w) = &body.geom else {
            continue;
        };
        let shown = (w.curves.iter().enumerate()).filter(|(i, _)| !w.is_hidden(*i));
        for (_, c) in shown {
            if points > POINTS {
                return out;
            }
            let line = c.curve.tessellate(c.range, chord).into_iter();
            let line: Vec<_> = line.map(|(_, p)| [p.x() - b[0], p.y() - b[1]]).collect();
            points += line.len();
            out.push(line);
        }
    }
    out
}

/// Looks at the drawing `file` as an import with `unit` would read it
/// (`mm`, `in`, …; an SVG file needs none). Nothing changes.
pub fn look(file: &Path, unit: Option<&str>) -> Result<DrawingLook, Vec<Diagnostic>> {
    let kind = source_kind(file).filter(|k| matches!(k, SourceKind::Dxf | SourceKind::Svg));
    let Some(kind) = kind else {
        return not_a_drawing(file);
    };
    let needs_unit = kind == SourceKind::Dxf;
    let declared = std::fs::read(file)
        .ok()
        .and_then(|b| declared_unit(kind, &b));
    let g = GeometrySource {
        id: "g".into(),
        path: file.to_string_lossy().into_owned(),
        kind,
        hash: None,
        unit: unit
            .map(str::to_owned)
            .or_else(|| needs_unit.then(|| "mm".to_owned())),
        bodies: Vec::new(),
        link: None,
    };
    let mut store = ModelStore::new();
    let diagnostics = store.load(&g, Path::new(""));
    let all = drawing(&Artwork::file("a", "", "g"), &g, &store);
    let Some(all) = all.filter(|_| !diagnostics.iter().any(Diagnostic::is_error)) else {
        return Err(diagnostics);
    };
    let all_of = Summary::of(&all);
    let mut layers = BTreeSet::new();
    for b in &all {
        let BodyGeom::Wire(w) = &b.geom else { continue };
        layers.extend(w.looks.iter().filter_map(|l| l.layer.clone()));
    }
    Ok(DrawingLook {
        declared,
        needs_unit,
        unit: g.unit,
        size: all_of.size,
        lines: all_of.room.map_or_else(Vec::new, |b| lines(&all, b)),
        shown: all_of.shown,
        hidden: all_of.hidden,
        layers: layers.into_iter().collect(),
        diagnostics,
    })
}

fn not_a_drawing<T>(file: &Path) -> Result<T, Vec<Diagnostic>> {
    fail(
        "model.import.kind",
        format!("{}: not a DXF or SVG file", file.display()),
    )
}

fn is_sheet(p: &Project, id: &str) -> bool {
    fluut_model::setup::resolve_setup(p, id).is_ok_and(|r| r.kind == SetupKind::Sheet)
}

/// The edit of [`Session::remove_artwork`].
pub fn remove_edit(p: &Project, ids: &[&str]) -> Result<Edit, EditError> {
    let mut edits = Vec::new();
    let mut sources = BTreeSet::new();
    for id in ids {
        let Some(a) = p.artwork(id) else {
            return Err(EditError(format!("artwork `{id}` is not in the project")));
        };
        sources.extend(a.source());
        edits.push(Edit::Artwork(ArtworkEdit::Remove((*id).to_owned())));
    }
    for left in p.artwork.iter().filter(|x| !ids.contains(&x.id.as_str())) {
        if let Some(s) = left.source() {
            sources.remove(s);
        }
    }
    if p.setups.iter().any(|s| !is_sheet(p, &s.id)) {
        sources.clear();
    }
    sources.retain(|s| p.source(s).is_some_and(is_drawing));
    let label = match &edits[..] {
        [one] => one.label(),
        _ => "Remove artwork".into(),
    };
    let geometry = sources.into_iter().map(str::to_owned);
    edits.extend(geometry.map(Edit::RemoveGeometry));
    Ok(Edit::Group { label, edits })
}

impl Session {
    /// Adds the drawing `file` as artwork, named after the file, and puts it
    /// in the middle of `sheet` when one is given: one undo step. `unit` as in
    /// [`Session::import_model_unit`].
    pub fn import_artwork(
        &mut self,
        file: &Path,
        unit: Option<&str>,
        sheet: Option<&str>,
    ) -> Result<ArtworkImport, Vec<Diagnostic>> {
        if let Some(s) = sheet
            && !self.is_sheet(s)
        {
            return fail("art.unknown", format!("Setup `{s}` is not a Sheet"));
        }
        if !source_kind(file).is_some_and(|k| matches!(k, SourceKind::Dxf | SourceKind::Svg)) {
            return not_a_drawing(file);
        }
        let read = self.read_import(file, unit)?;
        let id = self.free_artwork_id();
        let name = file.file_stem().map(|s| s.to_string_lossy().into_owned());
        let name = name.unwrap_or_default();
        let place = sheet.map(|s| Edit::Artwork(ArtworkEdit::place(s, None, &Placed::new(&id))));
        let file = self.add_import(read, |source, add| {
            let mut edits = vec![add];
            let a = Artwork::file(&id, &name, source);
            edits.push(Edit::Artwork(ArtworkEdit::add(None, &a)));
            edits.extend(place);
            Edit::Group {
                label: "Import artwork".into(),
                edits,
            }
        })?;
        Ok(ArtworkImport { artwork: id, file })
    }

    /// An id for new artwork. Not that of removed artwork which a toolpath
    /// still picks: that toolpath would cut the new one.
    pub fn free_artwork_id(&self) -> String {
        free_artwork_id(&self.project)
    }

    /// Whether Setup `id` is a Sheet.
    pub fn is_sheet(&self, id: &str) -> bool {
        is_sheet(&self.project, id)
    }

    /// The toolpaths that pick artwork `id` or a curve of it: Setup and
    /// toolpath, in project order.
    pub fn artwork_users(&self, id: &str) -> Vec<(String, String)> {
        let all = super::users(&self.project, id).into_iter();
        all.map(|(s, t)| (s.id.clone(), t.id.clone())).collect()
    }

    /// Takes the artwork `ids` out of the project, one undo step. A drawing
    /// goes with it, unless other artwork shows it or there is a Setup that
    /// cuts the drawings of the project themselves. The toolpaths that pick
    /// the artwork stay, with an error.
    pub fn remove_artwork(&mut self, ids: &[&str]) -> Result<(), EditError> {
        let edit = remove_edit(&self.project, ids)?;
        let had: Vec<String> = self.project.geometry.iter().map(|g| g.id.clone()).collect();
        self.apply(edit)?;
        for s in had.iter().filter(|s| self.project.source(s).is_none()) {
            self.store.remove(s);
        }
        Ok(())
    }
}
