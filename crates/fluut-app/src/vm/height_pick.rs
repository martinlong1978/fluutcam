// SPDX-License-Identifier: MIT OR Apache-2.0

//! Picking a height on the model (design D20 §3.1, §3.2, #242): which rows
//! there are, what the faces, edges and corners of a Setup measure, and the
//! edits that tie or untie a row.
//!
//! The number that is shown for a pick is the number that the calculation
//! uses: both come from [`fluut_cam::level`], on the same bodies with the
//! same frame. Nothing here measures a height itself.

use crate::jobs::Edit;
use crate::scene::{SetupScene, drawn_edges};
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::viewport::camera::Camera;
use crate::vm::entry::{EntryUnit, evaluate};
use crate::vm::inspector::z_text;
use crate::vm::section::{cut_away, outline};
use fluut_cam::geometry::{BodyGeom, SetupBody, vertex_id};
use fluut_cam::level::{self, NoHeight};
use fluut_geom::Affine;
use fluut_model::edit::Edit as ModelEdit;
use fluut_model::params::{HeightSpec, PValue, Sel, height_toml};
use fluut_model::project::DisplayUnit;
use fluut_model::{FieldKind, Params, ToolpathTypeId};
use glam::{Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// One of the five heights of a toolpath, in the order of the menus: the
/// one that is picked most comes first.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum HeightRow {
    #[default]
    Bottom,
    Top,
    Feed,
    Retract,
    Clearance,
}

impl HeightRow {
    pub const ALL: [HeightRow; 5] = [
        HeightRow::Bottom,
        HeightRow::Top,
        HeightRow::Feed,
        HeightRow::Retract,
        HeightRow::Clearance,
    ];

    pub fn field(self) -> &'static str {
        match self {
            HeightRow::Bottom => "heights.bottom",
            HeightRow::Top => "heights.top",
            HeightRow::Feed => "heights.feed",
            HeightRow::Retract => "heights.retract",
            HeightRow::Clearance => "heights.clearance",
        }
    }

    pub fn of_field(field: &str) -> Option<HeightRow> {
        HeightRow::ALL.into_iter().find(|r| r.field() == field)
    }

    /// The name of the row of a toolpath of `kind`, as the inspector has it:
    /// for some types **Top** is the start depth.
    pub fn name(self, kind: Option<ToolpathTypeId>) -> String {
        use ToolpathTypeId::{Engrave, Pocket2d};
        match (self, kind) {
            (HeightRow::Top, Some(Pocket2d | Engrave)) => tr("param-pocket_2d-heights-top-label"),
            _ => self.label(),
        }
    }

    pub fn label(self) -> String {
        tr(match self {
            HeightRow::Bottom => "height-row-bottom",
            HeightRow::Top => "height-row-top",
            HeightRow::Feed => "height-row-feed",
            HeightRow::Retract => "height-row-retract",
            HeightRow::Clearance => "height-row-clearance",
        })
    }

    /// The rows that a toolpath of type `kind` has.
    pub fn of_type(kind: ToolpathTypeId) -> Vec<HeightRow> {
        let has = |r: &HeightRow| Params::meta(kind, r.field()).is_some();
        HeightRow::ALL.into_iter().filter(has).collect()
    }
}

/// A corner that can be pointed at.
#[derive(Clone, PartialEq, Debug)]
pub struct Corner {
    /// `v-<stem>.<n>`.
    pub id: String,
    /// Its place in the Setup's frame.
    pub at: [f32; 3],
    pub body: String,
}

/// The model of one Setup as the calculation measures heights on it.
#[derive(Debug)]
pub struct PickSource {
    /// The bodies that the Setup machines, in the model frame.
    bodies: Vec<SetupBody>,
    /// Model to work frame.
    to_work: Affine,
    pub corners: Vec<Corner>,
    /// The top of the model in the work frame: what **Use the number only**
    /// and a typed number are measured from.
    pub model_top: f64,
}

impl PickSource {
    pub fn new(bodies: Vec<SetupBody>, to_work: Affine, model_top: f64) -> PickSource {
        let mut corners = Vec::new();
        for body in &bodies {
            let BodyGeom::Brep(b) = &body.geom else {
                continue;
            };
            // Inside a flat of a mesh are points of its triangles, and no
            // corners: only the ends of the edges that are drawn.
            let mut drawn = vec![!b.from_mesh; b.vertices.len()];
            if b.from_mesh {
                for (e, on) in b.edges.iter().zip(drawn_edges(b)) {
                    if on {
                        drawn[e.v0 as usize] = true;
                        drawn[e.v1 as usize] = true;
                    }
                }
            }
            for (v, _) in drawn.iter().enumerate().filter(|(_, on)| **on) {
                let p = to_work.apply_point(b.vertices[v].p);
                corners.push(Corner {
                    id: vertex_id(&body.id, b.corner_id(v as u32)),
                    at: [p.x(), p.y(), p.z()].map(|c| c as f32),
                    body: body.id.clone(),
                });
            }
        }
        PickSource {
            bodies,
            to_work,
            corners,
            model_top,
        }
    }

    /// The Z of `sel`: the function that the calculation uses.
    ///
    /// # Errors
    ///
    /// Why it has none.
    pub fn height(&self, sel: &Sel) -> Result<f64, NoHeight> {
        level::height(&self.bodies, sel, &self.to_work)
    }

    /// The corner that `sel` names.
    pub fn corner(&self, sel: &Sel) -> Option<&Corner> {
        let Sel::Vertex(id) = sel else { return None };
        self.corners.iter().find(|c| c.id == *id)
    }
}

/// What is under the pointer and has a height.
#[derive(Clone, PartialEq, Debug)]
pub struct HeightHit {
    pub sel: Sel,
    pub z: f64,
}

/// The state of a height pick, in [`crate::vm::pick::PickMode`].
#[derive(Clone, PartialEq, Debug, Default)]
pub struct HeightPick {
    pub hover: Option<HeightHit>,
    /// The number being typed in the banner.
    pub typed: String,
}

/// `Face`, `Edge` or `Corner`.
pub fn what(sel: &Sel) -> String {
    tr(match sel {
        Sel::Edge(_) => "height-tied-edge",
        Sel::Vertex(_) => "height-tied-vertex",
        _ => "height-tied-face",
    })
}

/// `Face at Z -15.000`.
pub fn hit_text(hit: &HeightHit, unit: DisplayUnit) -> String {
    let z = z_text(hit.z, unit);
    tr_args("height-tied", &[("what", &what(&hit.sel)), ("z", &z)])
}

/// Why a click on `sel` gives no height, for the banner.
pub fn refusal(sel: &Sel, why: &NoHeight, unit: DisplayUnit) -> String {
    let face = matches!(sel, Sel::Face(_));
    match why {
        NoHeight::Slopes(z) => tr_args(
            if face {
                "height-pick-slopes-face"
            } else {
                "height-pick-slopes-edge"
            },
            &[("lo", &z_text(z.lo, unit)), ("hi", &z_text(z.hi, unit))],
        ),
        NoHeight::Unreadable => tr("height-pick-unreadable"),
        NoHeight::Missing => tr("height-pick-missing"),
    }
}

/// How near the pointer must be to a corner, points: as in Measure.
pub const CORNER_SNAP: f32 = 8.0;

/// The corner that the pointer at `pointer` is on, in a view of `size`: the
/// nearest on the screen within [`CORNER_SNAP`] of those that are seen, and
/// of two at one place on the screen the nearer one. A corner behind the
/// model, of a hidden body or cut away by a section is not seen.
pub fn corner_at<'a>(
    source: &'a PickSource,
    scene: &SetupScene,
    hidden: &BTreeSet<String>,
    section: Option<[f32; 4]>,
    camera: &Camera,
    size: Vec2,
    pointer: Vec2,
) -> Option<&'a Corner> {
    let eye = camera.ray(size * 0.5, size).0;
    let forward = camera.ray(size * 0.5, size).1;
    let mut near: Vec<(i64, f32, Vec2, &Corner)> = (source.corners.iter())
        .filter(|c| !hidden.contains(&c.body))
        .filter(|c| section.is_none_or(|clip| !cut_away(clip, c.at)))
        .filter_map(|c| {
            let at = Vec3::from(c.at);
            let q = camera.project(at, size)?;
            let d = q.distance(pointer);
            // Places that are one on the screen are told apart by depth.
            (d <= CORNER_SNAP).then_some((d.round() as i64, (at - eye).dot(forward), q, c))
        })
        .collect();
    near.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let hidden_faces: Vec<bool> = (scene.face_body.iter())
        .map(|b| (scene.body_ids.get(*b as usize)).is_some_and(|b| hidden.contains(b)))
        .collect();
    near.into_iter()
        .find(|(_, _, q, c)| seen(scene, &hidden_faces, section, camera.ray(*q, size), c.at))
        .map(|x| x.3)
}

/// Whether nothing of the model is between the eye and the point `at`, along
/// the ray `(origin, dir)` that goes through it.
fn seen(
    scene: &SetupScene,
    hidden_faces: &[bool],
    section: Option<[f32; 4]>,
    (origin, dir): (Vec3, Vec3),
    at: [f32; 3],
) -> bool {
    let at = Vec3::from(at);
    // The drawn triangles stand off the model by up to the chord.
    let near = (2.0 * scene.chord as f32).max(0.05);
    let limit = (at - origin).dot(dir) - near;
    let mesh = &scene.mesh;
    !mesh.indices.as_chunks::<3>().0.iter().any(|tri| {
        let face = mesh.face.get(tri[0] as usize).copied().unwrap_or(0);
        if hidden_faces.get(face as usize).copied().unwrap_or(false) {
            return false;
        }
        let [a, b, c] = tri.map(|i| Vec3::from(mesh.positions[i as usize]));
        // Möller and Trumbore.
        let (e1, e2) = (b - a, c - a);
        let p = dir.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-9 {
            return false;
        }
        let s = origin - a;
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = dir.dot(q) / det;
        let t = e2.dot(q) / det;
        u >= -1e-5
            && v >= -1e-5
            && u + v <= 1.0 + 1e-5
            && t < limit
            && section.is_none_or(|clip| !cut_away(clip, (origin + dir * t).to_array()))
    })
}

/// The line at height `z`: round the stock box, and where a level plane
/// there cuts the model. Pairs of points.
pub fn line_at(scene: &SetupScene, hidden_faces: &[bool], z: f64) -> Vec<[f32; 3]> {
    let z = z as f32;
    let mut out = Vec::new();
    if let Some(b) = scene.stock {
        let ring = [
            [b.min[0], b.min[1], z],
            [b.max[0], b.min[1], z],
            [b.max[0], b.max[1], z],
            [b.min[0], b.max[1], z],
        ];
        for i in 0..4 {
            out.extend([ring[i], ring[(i + 1) % 4]]);
        }
    }
    // A plane on a flat face has no one cut: just above it, and on top of the
    // part, where nothing is above, just below.
    let cut = |at: f32| {
        let mut c = outline(&scene.mesh, hidden_faces, [0.0, 0.0, 1.0, at]);
        for p in &mut c {
            p[2] = z;
        }
        c
    };
    let above = cut(z + 1e-3);
    out.extend(if above.is_empty() {
        cut(z - 1e-3)
    } else {
        above
    });
    out
}

/// The edit that ties row `row` of `toolpath` to `sel`.
pub fn tie(toolpath: &str, row: HeightRow, sel: Sel) -> Edit {
    Edit::PickHeight {
        toolpath: toolpath.to_owned(),
        field: row.field().to_owned(),
        sel,
    }
}

/// The edit that gives `row` the number `z` with no tie: from Model top, so
/// that a later change of the work zero or of the stock does not move the cut
/// in the part (D20 §3.1).
pub fn number_only(toolpath: &str, row: HeightRow, z: f64, model_top: f64) -> Edit {
    // Without the dust of the subtraction: a millionth of a millimetre.
    let offset = ((z - model_top) * 1e6).round() / 1e6;
    let h = HeightSpec::new("model_top", offset + 0.0);
    let text = height_toml(&h, None);
    Edit::Model(ModelEdit::set_toolpath_field(
        toolpath,
        row.field(),
        Some(&text),
    ))
}

/// A typed height, in mm.
///
/// # Errors
///
/// A message for the banner.
pub fn typed_z(text: &str, unit: DisplayUnit) -> Result<f64, String> {
    let entry = EntryUnit::of(FieldKind::Length, unit);
    evaluate(text.trim(), entry, None)
        .ok()
        .filter(|z| z.is_finite())
        .ok_or_else(|| tr_args("inspector-invalid-entry", &[("text", text)]))
}

/// The value of a height field of a toolpath, if it has one of its own.
pub fn local(params: &Params, row: HeightRow) -> Option<&HeightSpec> {
    match params.get(row.field()) {
        Some(PValue::Height(h)) => Some(h),
        _ => None,
    }
}

/// The heights of the selected toolpath, as the commands need them.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct HeightsVm {
    /// Its type, which can have a name of its own for a row.
    pub kind: Option<ToolpathTypeId>,
    /// The rows that its type has.
    pub rows: Vec<HeightRow>,
    /// Heights can be picked in its Setup.
    pub pickable: bool,
    /// The rows with a value of their own.
    pub set: Vec<HeightRow>,
    /// What each row comes to.
    pub z: BTreeMap<HeightRow, f64>,
    /// For a row that is tied to the model, the number that it has, or had
    /// when what it was tied to was lost, and the top of the model.
    numbers: BTreeMap<HeightRow, (f64, f64)>,
}

impl HeightsVm {
    pub fn new(s: &Snapshot, toolpath: &str) -> Option<HeightsVm> {
        let (setup, t) = s.project.toolpath(toolpath)?;
        let rows = HeightRow::of_type(t.kind());
        let source = s.pick_sources.get(&setup.id);
        let mut out = HeightsVm {
            pickable: source.is_some(),
            rows,
            kind: Some(t.kind()),
            ..HeightsVm::default()
        };
        for &row in &out.rows {
            let z = s.heights.get(toolpath).and_then(|z| z.get(row.field()));
            if let Some(z) = z {
                out.z.insert(row, *z);
            }
            let Some(h) = local(&t.params, row) else {
                continue;
            };
            out.set.push(row);
            let (Some(source), true) = (source, h.pick().is_some()) else {
                continue;
            };
            // A lost or unproven pick has no height now: its old one, with
            // the offset of the row.
            let lost = s.broken.get(toolpath).into_iter().flatten();
            let lost = lost.filter(|b| b.field == row.field());
            let lost = lost.filter_map(|b| b.height);
            let unproven = s.unproven.get(toolpath).into_iter().flatten();
            let unproven = unproven.filter(|u| u.field == row.field());
            let old = lost.chain(unproven.filter_map(|u| u.was)).next();
            if let Some(z) = z.copied().or_else(|| old.map(|z| z + h.offset())) {
                out.numbers.insert(row, (z, source.model_top));
            }
        }
        Some(out)
    }

    /// What **Use the number only** writes for `row`: its height and the top
    /// of the model. None for a row that is not tied, or whose height nobody
    /// knows.
    pub fn number(&self, row: HeightRow) -> Option<(f64, f64)> {
        self.numbers.get(&row).copied()
    }
}

/// A [`PickSource`] in a snapshot: equal only to itself.
#[derive(Clone, Debug)]
pub struct Shared(pub Arc<PickSource>);

impl PartialEq for Shared {
    fn eq(&self, other: &Shared) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::ops::Deref for Shared {
    type Target = PickSource;
    fn deref(&self) -> &PickSource {
        &self.0
    }
}
