// SPDX-License-Identifier: MIT OR Apache-2.0

//! What was wrong with a model file when it was read, said again at the
//! toolpaths that use it (#206): the import may be long ago, and its messages
//! are not in the window before a program is saved.

use super::{JobReport, Session};
use fluut_cam::geometry::{BodyGeom, SetupGeometry};
use fluut_model::params::ToolpathTypeId;
use fluut_model::project::{ArtworkKind, SourceKind, StockSpec, Toolpath};
use fluut_model::resolve::resolve;
use fluut_model::setup::{ResolvedSetup, resolve_all};
use fluut_model::{Diagnostic, Sel};

impl Session {
    /// The bodies that Setup `r` uses of meshes that are not closed. Nothing
    /// says which body of a file has the gap.
    pub(super) fn open_meshes(&self, r: &ResolvedSetup) -> Vec<String> {
        let stock = match r.stock.as_ref().or(r.carried_stock.as_ref()) {
            Some(StockSpec::Body { body }) => Some(body),
            _ => None,
        };
        let used = |id: &String| {
            let own = r.geometry.bodies.as_ref();
            own.is_none_or(|b| b.contains(id)) || stock == Some(id)
        };
        (self.store.sources())
            .filter(|(id, s)| s.open_mesh && self.source_is_for(r, id))
            .flat_map(|(_, s)| s.bodies.iter().map(|b| b.id.clone()))
            .filter(used)
            .collect()
    }

    /// The layers with curves that could not be read, of the drawings of
    /// which `t` picks single curves. A pick of a whole layer or artwork stops
    /// by itself where one is missing.
    fn unread_layers(&self, t: &Toolpath) -> Vec<String> {
        let Some(tool) = self.tools.get(t.tool_ref()) else {
            return Vec::new();
        };
        let geo = resolve(&t.params, tool, None).geometry;
        let limit = geo.boundary.iter().flat_map(|b| &b.curves);
        let border = geo.border.iter().flat_map(|b| &b.curves);
        let picks: Vec<&Sel> = (geo.drive_curves.iter().chain(limit).chain(border)).collect();
        let edges: Vec<&str> = (picks.iter())
            .filter_map(|s| match s {
                Sel::Edge(id) => Some(id.as_str()),
                _ => None,
            })
            .collect();
        // Of artwork, those layers that it shows.
        let art = |source: &str, layer: &str| {
            let mut single = (picks.iter())
                .filter_map(|s| s.in_artwork())
                .filter_map(|(a, curve)| curve.and(self.project.artwork(a)));
            single.any(|a| {
                let ArtworkKind::File { source: s, layers } = &a.kind else {
                    return false;
                };
                let named = |l: &Vec<String>| l.iter().any(|x| x == layer);
                // Nobody knows on which layer of an SVG file a lost curve was.
                let svg = (self.project.source(source)).is_some_and(|g| g.kind == SourceKind::Svg);
                s == source && (svg || layers.as_ref().is_none_or(named))
            })
        };
        let mut out = Vec::new();
        for (id, s) in self.store.sources() {
            let shown = s.unread_layers.iter().filter(|l| art(id, l));
            out.extend(shown.cloned());
            if s.unread_layers.is_empty() {
                continue;
            }
            let wires = SetupGeometry {
                bodies: (s.bodies.iter())
                    .filter(|b| matches!(b.geom, BodyGeom::Wire(_)))
                    .cloned()
                    .collect(),
            };
            if edges.iter().any(|id| wires.edge(id).is_some()) {
                out.extend(s.unread_layers.iter().cloned());
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// The warnings `cam.geometry.drawing_incomplete`, on each toolpath that
    /// picks single curves of a drawing that was not read whole, and
    /// `model.geometry.mesh.open`, once for each Setup, on its first toolpath.
    pub(super) fn add_model_warnings(&self, reports: &mut [JobReport]) {
        let sources = || self.store.sources().map(|(_, s)| s);
        if !sources().any(|s| s.open_mesh || !s.unread_layers.is_empty()) {
            return;
        }
        let mut add = |t: &Toolpath, d: Diagnostic| {
            if let Some(r) = reports.iter_mut().find(|r| r.toolpath == t.id) {
                r.diagnostics.push(d);
            }
        };
        let divided = self.divided();
        let resolved = resolve_all(divided.project());
        for s in &divided.project().setups {
            let mut all = (s.toolpaths.iter())
                .filter(|t| t.is_enabled() && t.kind() != ToolpathTypeId::ManualNc);
            for t in all.clone() {
                let layers = self.unread_layers(t);
                if layers.is_empty() {
                    continue;
                }
                let named: Vec<String> = layers.iter().map(|l| format!("`{l}`")).collect();
                let of = if layers.len() == 1 { "layer" } else { "layers" };
                add(
                    t,
                    Diagnostic::warning(
                        "cam.geometry.drawing_incomplete",
                        format!(
                            "the drawing of the picked curves has curves that could not be read, \
                             on {of} {}: an outline or an island can be missing from what you see. \
                             Compare it with the original",
                            named.join(", ")
                        ),
                    )
                    .at("geometry"),
                );
            }
            let r = resolved.iter().flatten().find(|r| r.id == s.id);
            let open = r.map_or_else(Vec::new, |r| self.open_meshes(r));
            if let Some(t) = all.next()
                && !open.is_empty()
            {
                add(
                    t,
                    Diagnostic::warning(
                        "model.geometry.mesh.open",
                        format!(
                            "the mesh of {} is not a closed, consistent surface; toolpaths follow \
                             its triangles, but results near the gaps may be wrong",
                            crate::store::body_list(&open)
                        ),
                    ),
                );
            }
        }
    }
}
