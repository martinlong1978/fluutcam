// SPDX-License-Identifier: MIT OR Apache-2.0

//! Picking selections on the model (S 08 §8.4, D15 §2.3): which entities a
//! field takes, what a click does to its selection, and what the viewport
//! highlights. Selections hold the persistent ids of spec 03 §3.5, never
//! pick indices, so re-import keeps them.

use crate::change;
use crate::jobs::Edit;
use crate::scene::{FaceGeom, FaceKind, SetupScene};
use crate::session::Snapshot;
use crate::vm::Selection;
use crate::vm::height_pick::{self, HeightPick, HeightRow, PickSource};
use crate::vm::inspector::value_edit;
use crate::vm::setup::{setup_axis_change, setup_pick_change};
use fluut_model::project::{AxisDir, AxisPick, Half, Orientation, StockSpec, half_id};
use fluut_model::setup::resolve_setup;
use fluut_model::{PValue, Params, Sel, ToolpathTypeId};

/// What a selection field accepts.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PickFilter {
    Faces,
    /// Cylindrical faces (hole pickers).
    Cylinders,
    /// Edges, wire curves and planar faces (their loops).
    Curves,
    /// Whole bodies: any face or curve stands for its body.
    Bodies,
    /// A direction: planar and cylindrical faces, and edges.
    Directions,
    /// A height: what is level, and any corner (#242).
    Heights,
}

/// What a Setup pick is for (spec 03 §3.9): its bodies, the stock body or
/// one of the orientation directions.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SetupPick {
    Bodies,
    StockBody,
    ToolAxis,
    XAxis,
    RotaryAxis,
    AZero,
}

impl SetupPick {
    /// The message id of the field the pick fills in.
    pub fn label_id(self) -> &'static str {
        match self {
            SetupPick::Bodies => "setup-bodies",
            SetupPick::StockBody => "stock-body",
            SetupPick::ToolAxis => "orientation-tool-axis",
            SetupPick::XAxis => "orientation-x-axis",
            SetupPick::RotaryAxis => "orientation-rotary-axis",
            SetupPick::AZero => "orientation-a-zero",
        }
    }

    /// Whole bodies are picked on the model scene, which shows them all.
    pub fn shows_model(self) -> bool {
        matches!(self, SetupPick::Bodies | SetupPick::StockBody)
    }

    /// A pick that fills one value ends after the first hit.
    fn single(self) -> bool {
        self != SetupPick::Bodies
    }

    fn filter(self) -> PickFilter {
        if self.shows_model() {
            PickFilter::Bodies
        } else {
            PickFilter::Directions
        }
    }
}

impl PickFilter {
    /// The filter of field `path` of a toolpath of type `kind`.
    pub fn of(kind: ToolpathTypeId, path: &str) -> PickFilter {
        match path {
            "geometry.drive_curves" | "geometry.boundary.curves" | "geometry.border.curves" => {
                PickFilter::Curves
            }
            "geometry.drive_faces"
                if matches!(kind, ToolpathTypeId::Drill | ToolpathTypeId::Bore) =>
            {
                PickFilter::Cylinders
            }
            _ => PickFilter::Faces,
        }
    }

    pub fn wants_edges(self) -> bool {
        matches!(
            self,
            PickFilter::Curves
                | PickFilter::Bodies
                | PickFilter::Directions
                | PickFilter::Heights
        )
    }

    fn takes_face(self, kind: FaceKind) -> bool {
        match self {
            PickFilter::Faces | PickFilter::Bodies | PickFilter::Heights => true,
            PickFilter::Cylinders => kind == FaceKind::Cylinder,
            PickFilter::Curves => kind == FaceKind::Plane,
            PickFilter::Directions => matches!(kind, FaceKind::Plane | FaceKind::Cylinder),
        }
    }
}

/// Pick mode: the field being picked for, in `UiState`.
#[derive(Clone, PartialEq, Debug)]
pub struct PickMode {
    pub toolpath: String,
    pub path: String,
    pub filter: PickFilter,
    /// What is under the pointer and acceptable.
    pub hover: Option<Sel>,
    /// The closed loop of the last edge picked, when it is not all selected.
    pub offer: Vec<Sel>,
    /// For a Setup pick: the Setup and what is picked. `toolpath` is empty.
    pub setup: Option<(String, SetupPick)>,
    /// A single-value pick has taken its value: leave the mode.
    pub done: bool,
    /// Why the last click was refused (an A = 0 along the rotary axis, for
    /// example); the pick stays open.
    pub refused: Option<String>,
    /// The artwork that the pick is inside of: a click takes one curve of it,
    /// and not the whole artwork (D19 §5.1).
    pub inside: Option<String>,
    /// The single curves of an artwork that the last click replaced by all of
    /// it: a double click brings them back.
    replaced: Option<(String, Vec<Sel>)>,
    /// For a height pick: what is under the pointer, and the typed number.
    /// `path` is the height's field.
    pub height: Option<HeightPick>,
}

impl PickMode {
    pub fn new(kind: ToolpathTypeId, toolpath: &str, path: &str) -> PickMode {
        PickMode {
            toolpath: toolpath.to_owned(),
            path: path.to_owned(),
            filter: PickFilter::of(kind, path),
            hover: None,
            offer: Vec::new(),
            setup: None,
            done: false,
            refused: None,
            inside: None,
            replaced: None,
            height: None,
        }
    }

    /// A pick for a field of Setup `setup`.
    pub fn for_setup(setup: &str, role: SetupPick) -> PickMode {
        PickMode {
            toolpath: String::new(),
            path: role.label_id().to_owned(),
            filter: role.filter(),
            hover: None,
            offer: Vec::new(),
            setup: Some((setup.to_owned(), role)),
            done: false,
            refused: None,
            inside: None,
            replaced: None,
            height: None,
        }
    }

    /// A pick of the height of `row` of toolpath `toolpath`.
    pub fn for_height(kind: ToolpathTypeId, toolpath: &str, row: HeightRow) -> PickMode {
        PickMode {
            filter: PickFilter::Heights,
            height: Some(HeightPick::default()),
            ..PickMode::new(kind, toolpath, row.field())
        }
    }

    /// The row that a height pick is for.
    pub fn height_row(&self) -> Option<HeightRow> {
        self.height.as_ref()?;
        HeightRow::of_field(&self.path)
    }

    /// The model that a height is picked on.
    pub fn source<'a>(&self, s: &'a Snapshot) -> Option<&'a PickSource> {
        let (setup, _) = s.project.toolpath(&self.toolpath)?;
        s.pick_sources.get(&setup.id).map(|x| &**x)
    }

    /// What is picked now: a toolpath field's items, or the Setup's bodies,
    /// stock body or direction.
    pub fn current(&self, s: &Snapshot) -> Vec<Sel> {
        let Some((setup, role)) = &self.setup else {
            if let Some(row) = self.height_row() {
                let t = s.project.toolpath(&self.toolpath);
                let h = t.and_then(|(_, t)| height_pick::local(&t.params, row));
                return h.and_then(|h| h.pick()).cloned().into_iter().collect();
            }
            return selected(s, &self.toolpath, &self.path);
        };
        let Ok(r) = resolve_setup(&s.project, setup) else {
            return Vec::new();
        };
        let of = |p: &AxisPick| match p {
            AxisPick::Face(id) => vec![Sel::Face(id.clone())],
            AxisPick::Edge(id) => vec![Sel::Edge(id.clone())],
            AxisPick::Axis(_) => Vec::new(),
        };
        match (role, &r.orientation, &r.stock) {
            (SetupPick::Bodies, ..) => r.geometry.bodies.map_or_else(
                || {
                    s.project
                        .geometry
                        .iter()
                        .flat_map(|g| g.bodies.iter().map(|b| Sel::Body(b.id.clone())))
                        .collect()
                },
                |b| b.into_iter().map(Sel::Body).collect(),
            ),
            (SetupPick::StockBody, _, Some(StockSpec::Body { body })) => {
                vec![Sel::Body(body.clone())]
            }
            (SetupPick::ToolAxis, Orientation::ThreeAxis { tool_axis: p, .. }, _)
            | (SetupPick::XAxis, Orientation::ThreeAxis { x_axis: p, .. }, _)
            | (SetupPick::RotaryAxis, Orientation::Rotary { rotary_axis: p, .. }, _) => of(p),
            (
                SetupPick::AZero,
                Orientation::Rotary {
                    a_zero_toward: Some(p),
                    ..
                },
                _,
            ) => of(p),
            _ => Vec::new(),
        }
    }

    /// The scene the pick happens in: the Setup of the toolpath.
    fn scene<'a>(&self, s: &'a Snapshot) -> Option<&'a SetupScene> {
        if let Some((setup, role)) = &self.setup {
            return if role.shows_model() {
                s.all_bodies.as_deref()
            } else {
                s.scenes.get(setup).map(|a| &**a)
            };
        }
        let (setup, _) = s.project.toolpath(&self.toolpath)?;
        s.scenes.get(&setup.id).map(|a| &**a)
    }

    /// Whether the entity may go in this field.
    pub fn accepts(&self, s: &Snapshot, sel: &Sel) -> bool {
        // Only what has one height.
        if self.height.is_some() {
            return self.source(s).is_some_and(|m| m.height(sel).is_ok());
        }
        let Some(scene) = self.scene(s) else {
            return false;
        };
        match sel {
            Sel::Face(id) => scene
                .faces
                .iter()
                .position(|f| f == id)
                .is_some_and(|i| self.filter.takes_face(scene.face_kinds[i])),
            Sel::Artwork(id) if !id.contains('/') => {
                let of = format!("{id}/");
                self.filter.wants_edges() && scene.edge_ids.iter().any(|e| e.starts_with(&of))
            }
            Sel::Edge(id) | Sel::Artwork(id) => {
                self.filter.wants_edges() && scene.edge_ids.contains(id)
            }
            // No field takes a corner yet but a height (D20 step 2).
            Sel::Body(_) | Sel::Vertex(_) => false,
        }
    }

    /// Whether a click on the model chooses whole bodies.
    pub fn picks_bodies(&self) -> bool {
        self.filter == PickFilter::Bodies
    }

    /// What a click takes when `under` is under the pointer: all of an
    /// artwork, or one curve of the artwork that the pick is inside of.
    pub fn taken(&self, under: &Sel) -> Sel {
        match under.in_artwork() {
            Some((a, Some(_))) if self.inside.as_deref() != Some(a) => Sel::artwork(a, None),
            _ => under.clone(),
        }
    }

    /// A click in a view on `under`, as the scene names it; `double` for the
    /// second click of a double click. On artwork the levels are those of the
    /// selection ([`crate::vm::artwork::select`]): a click takes all of it, a
    /// double click goes inside and takes one curve.
    pub fn click(&mut self, s: &Snapshot, under: &Sel, double: bool) -> Option<Edit> {
        let artwork = match under.in_artwork() {
            Some((a, Some(_))) if self.setup.is_none() => a.to_owned(),
            _ => return self.hit(s, under),
        };
        if !self.accepts(s, under) {
            return None;
        }
        if self.inside.as_ref() == Some(&artwork) {
            // The first click of a double click took the curve already.
            return (!double).then(|| self.hit(s, under)).flatten();
        }
        let whole = Sel::artwork(&artwork, None);
        if double {
            let had = self.replaced.take().filter(|(a, _)| *a == artwork);
            let mut add = had.map_or_else(Vec::new, |(_, curves)| curves);
            if !add.contains(under) {
                add.push(under.clone());
            }
            self.inside = Some(artwork);
            self.offer = self.rest_of_loop(s, under, &add);
            return Some(change::select(&self.toolpath, &self.path, add, vec![whole]));
        }
        self.inside = None;
        self.offer.clear();
        let mut items = selected(s, &self.toolpath, &self.path);
        let had = items.contains(&whole);
        items.retain(|x| matches!(x.in_artwork(), Some((a, Some(_))) if a == artwork));
        self.replaced = Some((artwork, items.clone()));
        let (add, remove) = if had {
            (Vec::new(), vec![whole])
        } else {
            (vec![whole], items)
        };
        Some(change::select(&self.toolpath, &self.path, add, remove))
    }

    /// One level up: whether the pick was inside an artwork, which it leaves.
    pub fn up(&mut self) -> bool {
        self.offer.clear();
        self.replaced = None;
        self.inside.take().is_some()
    }

    /// The closed loop through `sel`, without what `items` has of it.
    fn rest_of_loop(&self, s: &Snapshot, sel: &Sel, items: &[Sel]) -> Vec<Sel> {
        let (Sel::Edge(id) | Sel::Artwork(id), Some(scene)) = (sel, self.scene(s)) else {
            return Vec::new();
        };
        let all = loop_of(scene, id).into_iter();
        all.filter(|e| !items.contains(e)).collect()
    }

    /// A click on `sel`: the edit that toggles it, if the field takes it.
    /// An edge just added offers its closed loop.
    pub fn hit(&mut self, s: &Snapshot, sel: &Sel) -> Option<Edit> {
        if self.height.is_some() {
            return self.hit_height(s, sel);
        }
        if !self.accepts(s, sel) {
            return None;
        }
        if let Some((setup, role)) = &self.setup {
            let single = role.single();
            let e = self.take(setup_pick_change(s, setup, *role, sel))?;
            self.done = single;
            return Some(e);
        }
        let mut items = selected(s, &self.toolpath, &self.path);
        let added = !items.contains(sel);
        if added {
            items.push(sel.clone());
        }
        self.offer = if added {
            self.rest_of_loop(s, sel, &items)
        } else {
            Vec::new()
        };
        let (add, remove) = if added {
            // One curve and all of its artwork together say nothing more.
            let whole = match sel.in_artwork() {
                Some((a, Some(_))) => Some(Sel::artwork(a, None)),
                _ => None,
            };
            let whole = whole.filter(|w| items.contains(w));
            (vec![sel.clone()], whole.into_iter().collect())
        } else {
            (Vec::new(), vec![sel.clone()])
        };
        Some(change::select(&self.toolpath, &self.path, add, remove))
    }

    /// A click on `sel` in a height pick: the edit that ties the row to it,
    /// which ends the pick, or why it has no single height.
    fn hit_height(&mut self, s: &Snapshot, sel: &Sel) -> Option<Edit> {
        let row = self.height_row()?;
        let found = self.source(s)?.height(sel);
        let e = found.map_err(|why| height_pick::refusal(sel, &why, s.project.units));
        let e = e.map(|_| height_pick::tie(&self.toolpath, row, sel.clone()));
        let e = self.take(e)?;
        self.done = true;
        Some(e)
    }

    /// Whether this picks a Setup's direction, which an axis of the model
    /// can also give.
    pub fn picks_direction(&self) -> bool {
        self.setup.is_some() && self.filter == PickFilter::Directions
    }

    /// A click on axis `dir` of the model (the viewport triad): the edit that
    /// sets the direction to it, as the dropdown does. It ends the pick.
    pub fn hit_axis(&mut self, s: &Snapshot, dir: AxisDir) -> Option<Edit> {
        let (setup, role) = self.setup.as_ref().filter(|_| self.picks_direction())?;
        let e = setup_axis_change(s, setup, *role, dir);
        let e = self.take(e)?;
        self.done = true;
        Some(e)
    }

    /// The edit of a Setup pick, or `None` with why it was refused.
    fn take(&mut self, e: Result<Edit, String>) -> Option<Edit> {
        match e {
            Ok(e) => {
                self.refused = None;
                Some(e)
            }
            Err(why) => {
                self.refused = Some(why);
                None
            }
        }
    }

    /// Takes up the offer: the edit that adds the rest of the loop.
    pub fn accept_offer(&mut self) -> Option<Edit> {
        if self.offer.is_empty() || self.setup.is_some() {
            return None;
        }
        let add = std::mem::take(&mut self.offer);
        Some(change::select(&self.toolpath, &self.path, add, Vec::new()))
    }
}

/// The pick of the edge or curve `id` of a scene: on a Sheet a curve of
/// artwork.
pub fn edge_sel(id: &str) -> Sel {
    match id.split_once('/') {
        Some((artwork, curve)) => Sel::artwork(artwork, Some(curve)),
        None => Sel::Edge(id.to_owned()),
    }
}

/// The first closed loop through the edge, as selections: horizontal face
/// loops come first in `SetupScene::edge_loops`.
fn loop_of(scene: &SetupScene, id: &str) -> Vec<Sel> {
    let Some(at) = scene.edge_ids.iter().position(|e| e == id) else {
        return Vec::new();
    };
    scene
        .edge_loops
        .iter()
        .find(|l| l.contains(&(at as u32)))
        .map_or_else(Vec::new, |l| {
            l.iter()
                .map(|i| edge_sel(&scene.edge_ids[*i as usize]))
                .collect()
        })
}

/// The selection held by field `path`.
pub fn selected(s: &Snapshot, toolpath: &str, path: &str) -> Vec<Sel> {
    match s
        .project
        .toolpath(toolpath)
        .map(|(_, t)| t.params.get(path))
    {
        Some(Some(PValue::Selection(v))) => v.clone(),
        _ => Vec::new(),
    }
}

const FACES: &str = "geometry.drive_faces";

/// The faces that the messages of `toolpath` offer to pick and that it does
/// not have yet (#238).
pub fn lower_faces(s: &Snapshot, toolpath: &str) -> Vec<String> {
    let has = selected(s, toolpath, FACES);
    let mut out: Vec<String> = Vec::new();
    for f in s.diagnostics(toolpath).iter().flat_map(|d| &d.marks.faces) {
        if !out.contains(f) && !has.iter().any(|h| h.id() == f) {
            out.push(f.clone());
        }
    }
    out
}

/// The edit that picks `faces` beside the floors of `toolpath`.
pub fn lower_edit(toolpath: &str, faces: &[String]) -> Edit {
    let add = faces.iter().map(|f| Sel::Face(f.clone())).collect();
    change::select(toolpath, FACES, add, Vec::new())
}

/// The edit that removes one item.
pub fn remove_edit(toolpath: &str, path: &str, sel: &Sel) -> Edit {
    change::select(toolpath, path, Vec::new(), vec![sel.clone()])
}

/// The edit that empties a selection.
pub fn clear_edit(toolpath: &str, path: &str) -> Edit {
    value_edit(toolpath, path, None)
}

/// The field of a new toolpath of `kind` that takes the picked face, edge or
/// artwork, and what goes into it (#72), by what the type machines: floors,
/// walls, holes, curves, or any face. `None` when the pick would be no use
/// to the type.
pub fn seed(
    s: &Snapshot,
    kind: ToolpathTypeId,
    sel: &Selection,
) -> Option<(&'static str, Vec<Sel>)> {
    const CURVES: &str = "geometry.drive_curves";
    use ToolpathTypeId as T;
    let has = |path| Params::meta(kind, path).is_some();
    match sel {
        Selection::Edge { setup, edge } => {
            let scene = s.scenes.get(setup)?;
            let known = scene.edge_ids.contains(edge);
            (known && has(CURVES)).then(|| (CURVES, vec![edge_sel(edge)]))
        }
        Selection::Artwork(a) if a.sheet.is_some() => has(CURVES).then(|| (CURVES, a.picks())),
        Selection::Face { setup, face } => {
            let scene = s.scenes.get(setup)?;
            let i = scene.faces.iter().position(|f| f == face)?;
            // In the Setup's frame the tool axis is Z.
            let up = match scene.face_geom.get(i)? {
                FaceGeom::Plane { normal, .. } => Some(normal[2].abs()),
                _ => None,
            };
            let floor = up.is_some_and(|z| z > 1.0 - 1e-6);
            let cylinder = scene.face_kinds.get(i) == Some(&FaceKind::Cylinder);
            let wall = cylinder || up.is_some_and(|z| z < 1e-6);
            let path = match kind {
                T::Face | T::Pocket2d | T::OptimisedLoad2d => floor.then_some(FACES),
                T::Contour2d | T::Chamfer2d if floor => Some(CURVES),
                T::Contour2d | T::Chamfer2d => wall.then_some(FACES),
                T::Drill | T::Bore => cylinder.then_some(FACES),
                T::Trace | T::Engrave => floor.then_some(CURVES),
                _ => Some(FACES),
            }?;
            has(path).then(|| (path, vec![Sel::Face(face.clone())]))
        }
        _ => None,
    }
}

/// What the viewport tints: pick indices of faces and edges.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Highlight {
    pub faces: Vec<u32>,
    pub edges: Vec<u32>,
    pub hover_face: Option<u32>,
    pub hover_edges: Vec<u32>,
}

/// Adds what the scene draws of `sel` to what is tinted.
pub fn light(scene: &SetupScene, sel: &Sel, h: &mut Highlight) {
    indices(scene, sel, h);
}

fn indices(scene: &SetupScene, sel: &Sel, h: &mut Highlight) {
    match sel {
        // The scene draws faces and edges.
        Sel::Vertex(_) => {}
        Sel::Face(id) => h
            .faces
            .extend(scene.faces.iter().position(|f| f == id).map(|i| i as u32)),
        Sel::Artwork(id) if !id.contains('/') => {
            let of = format!("{id}/");
            let all = scene.edge_ids.iter().enumerate();
            h.edges.extend(
                all.filter(|(_, e)| e.starts_with(&of))
                    .map(|(i, _)| i as u32),
            );
        }
        Sel::Edge(id) | Sel::Artwork(id) => h.edges.extend(
            scene
                .edge_ids
                .iter()
                .position(|e| e == id)
                .map(|i| i as u32),
        ),
        Sel::Body(id) => {
            let stem = id.strip_prefix("b-").unwrap_or(id);
            let (f, e) = (format!("f-{stem}."), format!("e-{stem}."));
            for (i, x) in scene.faces.iter().enumerate() {
                if x.starts_with(&f) {
                    h.faces.push(i as u32);
                }
            }
            for (i, x) in scene.edge_ids.iter().enumerate() {
                if x.starts_with(&e) {
                    h.edges.push(i as u32);
                }
            }
        }
    }
}

/// The highlight of a frame: in pick mode the field being picked, else
/// every selection of the selected toolpath.
pub fn highlight(
    s: &Snapshot,
    scene: &SetupScene,
    sel: &Selection,
    pick: Option<&PickMode>,
) -> Highlight {
    let mut h = Highlight::default();
    if let Some(p) = pick {
        for x in p.current(s) {
            indices(scene, &x, &mut h);
        }
        let mut hover = Highlight::default();
        if let Some(x) = &p.hover {
            indices(scene, x, &mut hover);
        }
        h.hover_face = hover.faces.first().copied();
        h.hover_edges = hover.edges;
    } else if let Selection::Body(id) = sel {
        // A body selected in the Browser lights up (#61).
        indices(scene, &Sel::Body(id.clone()), &mut h);
    } else if let Selection::Edge { edge, .. } = sel {
        indices(scene, &edge_sel(edge), &mut h);
    } else if let Selection::Artwork(a) = sel {
        for x in a.picks() {
            indices(scene, &x, &mut h);
        }
    } else if let Selection::Half { inlay, half } = sel
        && let Some(i) = s.project.inlay(inlay)
    {
        // On the Sheet of the other half none of these curves is.
        let artwork = match half {
            Half::Pocket => i.artwork.clone(),
            Half::Plug => half_id(inlay, *half),
        };
        indices(scene, &Sel::artwork(&artwork, None), &mut h);
    } else if let Selection::Toolpath(id) = sel
        && let Some((_, t)) = s.project.toolpath(id)
    {
        for (path, _) in Params::leaf_fields(t.kind()) {
            if let Some(PValue::Selection(items)) = t.params.get(&path) {
                for x in items {
                    indices(scene, x, &mut h);
                }
            }
        }
    }
    h
}

#[cfg(test)]
mod tests;
