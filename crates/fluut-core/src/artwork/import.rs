// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bringing a drawing in as artwork, and taking artwork out again (D19 §3.3).

use super::{Box2, bounds, drawing, is_drawing};
use crate::ops::{ImportReport, declared_unit, fail, next_id, source_kind};
use crate::session::Session;
use crate::store::ModelStore;
use fluut_cam::geometry::BodyGeom;
use fluut_model::Diagnostic;
use fluut_model::edit::{ArtworkEdit, Edit, EditError};
use fluut_model::project::{Artwork, GeometrySource, Placed, SetupKind, SourceKind};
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
    /// Width and height of what the drawing shows, mm; `None` when it has no
    /// curve.
    pub size: Option<[f64; 2]>,
    /// How many curves it shows, and how many it hides.
    pub shown: usize,
    pub hidden: usize,
    /// The names of its layers, in order.
    pub layers: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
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
    let mut out = DrawingLook {
        declared,
        needs_unit,
        size: None,
        shown: 0,
        hidden: 0,
        layers: Vec::new(),
        diagnostics,
    };
    let (mut seen, mut hidden) = (Vec::new(), Vec::new());
    let mut layers = BTreeSet::new();
    for b in &all {
        let BodyGeom::Wire(w) = &b.geom else { continue };
        for (i, c) in w.curves.iter().enumerate() {
            let to = if w.is_hidden(i) {
                &mut hidden
            } else {
                &mut seen
            };
            to.push(c.clone());
            layers.extend(w.look(i).and_then(|l| l.layer.clone()));
        }
    }
    let round = if seen.is_empty() { &hidden } else { &seen };
    out.size = bounds(round).map(|b: Box2| [b[2] - b[0], b[3] - b[1]]);
    (out.shown, out.hidden) = (seen.len(), hidden.len());
    out.layers = layers.into_iter().collect();
    Ok(out)
}

fn not_a_drawing<T>(file: &Path) -> Result<T, Vec<Diagnostic>> {
    fail(
        "model.import.kind",
        format!("{}: not a DXF or SVG file", file.display()),
    )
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
        let picks = (self.project.setups.iter())
            .flat_map(|s| s.toolpaths.iter())
            .flat_map(|t| t.params.selections());
        let picked = picks.filter_map(|(_, s)| Some(s.in_artwork()?.0.to_owned()));
        let ids = self.project.ids().map(str::to_owned);
        next_id(&ids.chain(picked).collect(), "a")
    }

    /// Whether Setup `id` is a Sheet.
    pub fn is_sheet(&self, id: &str) -> bool {
        fluut_model::setup::resolve_setup(&self.project, id)
            .is_ok_and(|r| r.kind == SetupKind::Sheet)
    }

    /// The toolpaths that pick artwork `id` or a curve of it: Setup and
    /// toolpath, in project order.
    pub fn artwork_users(&self, id: &str) -> Vec<(String, String)> {
        let all = self.project.setups.iter();
        let all = all.flat_map(|s| s.toolpaths.iter().map(move |t| (s, t)));
        all.filter(|(_, t)| {
            let picks = t.params.selections();
            picks
                .iter()
                .any(|(_, s)| s.in_artwork().is_some_and(|(a, _)| a == id))
        })
        .map(|(s, t)| (s.id.clone(), t.id.clone()))
        .collect()
    }

    /// Takes artwork `id` out of the project, one undo step. Its drawing goes
    /// with it, unless other artwork shows it or there is a Setup that cuts
    /// the drawings of the project themselves. The toolpaths that pick it
    /// stay, with an error.
    pub fn remove_artwork(&mut self, id: &str) -> Result<(), EditError> {
        let Some(a) = self.project.artwork(id) else {
            return Err(EditError(format!("artwork `{id}` is not in the project")));
        };
        let source = a.source().to_owned();
        let shared = (self.project.artwork.iter()).any(|x| x.id != id && x.source() == source);
        let model = (self.project.setups.iter()).any(|s| !self.is_sheet(&s.id));
        let known = self.project.source(&source).is_some_and(is_drawing);
        let edit = Edit::Artwork(ArtworkEdit::Remove(id.to_owned()));
        let edit = if shared || model || !known {
            edit
        } else {
            Edit::Group {
                label: edit.label(),
                edits: vec![edit, Edit::RemoveGeometry(source.clone())],
            }
        };
        self.apply(edit)?;
        if self.project.source(&source).is_none() {
            self.store.remove(&source);
        }
        Ok(())
    }
}
