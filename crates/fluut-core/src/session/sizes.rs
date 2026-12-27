// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tools that lack a size which a check needs (#179, #199): with no holder
//! nothing looks where the holder goes, with no flute length nothing looks
//! at the cutter above its flutes, and with no shank diameter the shank
//! counts as thick as the cutter. "Calculated" with no warning would look
//! like a pass, so each such tool is named, once for each size.
//!
//! The warning is left out only where the size cannot matter:
//!
//! - **The holder:** one of any shape up to [`WIDE`] across, right above the
//!   flutes, stays above the stock, the model and the fixtures. The overall
//!   length does not count: with no holder nobody has said that the holder
//!   starts there, and in many libraries it is the length in a catalogue.
//! - **The flutes:** nothing below the top of the stock and the model is cut.
//! - **The shank:** it stays above the stock, the model and the fixtures, or
//!   the cutter is as thick as [`SHANK`]. With no flute length that warning
//!   says it all.

use super::{JobReport, Session};
use crate::fixture::FixtureShape;
use crate::frame::SetupFrame;
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::setup::resolve_all;
use fluut_model::tools::Tool;
use fluut_path::{TOUCH, ToolpathResult};

/// The diameter of a holder wider than any that a router or a small mill
/// takes, mm.
const WIDE: f64 = 100.0;
/// The thickest shank of common router bits, 1/2 inch, mm.
const SHANK: f64 = 12.7;

/// The tools of a program already named, by size.
#[derive(Default)]
pub(super) struct Named<'a> {
    holder: Vec<&'a Tool>,
    flutes: Vec<&'a Tool>,
    shank: Vec<&'a Tool>,
}

impl<'a> Named<'a> {
    /// The warnings for `tool`, which makes `result` in the Setup of `frame`,
    /// that no toolpath before it gave.
    pub fn warnings(
        &mut self,
        tool: &'a Tool,
        result: &ToolpathResult,
        frame: &SetupFrame,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let new = |named: &[&Tool]| !named.iter().any(|t| std::ptr::eq(*t, tool));
        if new(&self.holder) && lacks_holder(tool) && holder_matters(tool, result, frame) {
            self.holder.push(tool);
            out.push(holder_warning(tool));
        }
        if new(&self.flutes)
            && lacks_flutes(tool)
            && lowest(result).is_some_and(|z| z < frame.top() - TOUCH)
        {
            self.flutes.push(tool);
            out.push(flutes_warning(tool));
        }
        if new(&self.shank)
            && lacks_shank(tool)
            && let Some(up) = tool.parts().flute_length
            && gets_to(tool, result, frame, up, SHANK)
        {
            self.shank.push(tool);
            out.push(shank_warning(tool));
        }
        out
    }
}

/// Whether `tool` has no holder that a check could use, whatever its length.
fn lacks_holder(tool: &Tool) -> bool {
    !tool
        .holder
        .as_ref()
        .is_some_and(|h| h.diameter > 0.0 && h.length > 0.0)
}

fn lacks_flutes(tool: &Tool) -> bool {
    tool.parts().flute_length.is_none()
}

/// Whether the shank of `tool` may be wider than its cutter, and the tool
/// does not say.
fn lacks_shank(tool: &Tool) -> bool {
    let known = tool
        .shank_diameter
        .is_some_and(|d| d.is_finite() && d > 0.0);
    !known && tool.diameter < SHANK - 1e-6
}

/// The lowest Z the tip goes to.
fn lowest(result: &ToolpathResult) -> Option<f64> {
    let b = result.stats().bounds;
    (!b.is_empty()).then(|| b.min.z())
}

/// Whether a holder of [`WIDE`] right above the flutes, which surely stick
/// out, could get to the stock, the model or a fixture.
fn holder_matters(tool: &Tool, result: &ToolpathResult, frame: &SetupFrame) -> bool {
    let flutes = tool.parts().flute_length.unwrap_or(0.0);
    gets_to(tool, result, frame, flutes, WIDE)
}

/// Whether a part of the tool from `length` above the tip up, `across` wide,
/// could get to the stock, the model or a fixture.
fn gets_to(
    tool: &Tool,
    result: &ToolpathResult,
    frame: &SetupFrame,
    length: f64,
    across: f64,
) -> bool {
    let Some(low) = lowest(result) else {
        return false;
    };
    let bottom = low + length + TOUCH;
    if bottom < frame.top() {
        return true;
    }
    // The control may move the tool aside by its radius.
    let reach = 0.5 * across + tool.radius();
    let b = result.stats().bounds;
    let meets = |lo: f64, hi: f64, min: f64, max: f64| lo <= max + reach && hi >= min - reach;
    frame.fixtures.iter().any(|f| {
        let (x0, x1) = f.x_range();
        let in_y = match f {
            FixtureShape::Box {
                min,
                max,
                turns: false,
                ..
            } => meets(min[1], max[1], b.min.y(), b.max.y()),
            _ => true,
        };
        bottom < f.top() && (b.is_empty() || (in_y && meets(x0, x1, b.min.x(), b.max.x())))
    })
}

fn holder_warning(tool: &Tool) -> Diagnostic {
    let known = |l: &f64| l.is_finite() && *l > 0.0;
    let length = match tool.overall_length.filter(known) {
        Some(l) => format!(
            ", and check that the overall length of the tool, {l} mm, is how far it sticks out of \
             the holder,"
        ),
        None => ", and the overall length of the tool, from the tip to where the holder starts,"
            .to_owned(),
    };
    Diagnostic::warning(
        "cam.tool.holder_missing",
        format!(
            "tool `{}` has no holder: neither calculation nor simulation checks whether the \
             holder, the collet or its nut meets the stock, the model or a fixture. Enter the \
             diameter and the length of the holder{length} in the tool library",
            tool.id
        ),
    )
}

fn flutes_warning(tool: &Tool) -> Diagnostic {
    Diagnostic::warning(
        "cam.tool.flute_length_missing",
        format!(
            "tool `{}` has no flute length: neither calculation nor simulation checks whether \
             the cutter above its flutes, or a shank wider than the cutter, meets the stock or \
             the model, and a cut deeper than the flutes gives no warning. Enter the flute \
             length in the tool library",
            tool.id
        ),
    )
}

fn shank_warning(tool: &Tool) -> Diagnostic {
    Diagnostic::warning(
        "cam.tool.shank_diameter_missing",
        format!(
            "tool `{}` has no shank diameter, and goes so deep that the shank gets near the stock, \
             the model or a fixture: FluutCAM takes the shank to be no wider than the cutter, so \
             neither calculation nor simulation checks whether a wider one meets them. Enter the \
             shank diameter in the tool library",
            tool.id
        ),
    )
}

impl Session {
    /// The warnings about missing sizes, each on the first report of a
    /// toolpath where the size matters. A toolpath with no result has
    /// nothing that a check could have missed.
    pub(super) fn add_size_warnings(&self, reports: &mut [JobReport]) {
        let mut named = Named::default();
        let graph = self.graph();
        let divided = self.divided();
        let project = divided.project();
        for (s, r) in project.setups.iter().zip(resolve_all(project)) {
            let Ok(r) = r else { continue };
            let mut frame = None;
            for t in s.toolpaths.iter().filter(|t| t.is_enabled()) {
                if t.kind() == ToolpathTypeId::ManualNc {
                    continue;
                }
                let Some(tool) = self.tools.get(t.tool_ref()) else {
                    continue;
                };
                if !lacks_holder(tool) && !lacks_flutes(tool) && !lacks_shank(tool) {
                    continue;
                }
                let Some(rep) = reports.iter_mut().find(|r| r.toolpath == t.id) else {
                    continue;
                };
                let hash = graph.hash(&crate::graph::NodeId::Result(t.id.clone()));
                let Some(result) = hash.and_then(|h| self.result_for(h)) else {
                    continue;
                };
                let frame = frame.get_or_insert_with(|| {
                    let bodies = self.setup_bodies(&r).ok()?;
                    SetupFrame::new(&r, bodies).ok()
                });
                let Some(frame) = frame else { break };
                let found = named.warnings(tool, &result, frame);
                rep.diagnostics
                    .extend(found.into_iter().map(|d| d.on(&t.id)));
            }
        }
    }
}
