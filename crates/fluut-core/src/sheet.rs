// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Setup kind `sheet` (D19 §3.2): its frame without a model, and how deep
//! a tool may go. The artwork on it is in [`crate::artwork`].
//!
//! **Two places.** The origin of the sheet is its front left corner, on the
//! top: X to the right, Y to the back, Z up. Drawings and clamps are placed
//! from there. The work zero is where the machine counts from. A new work zero
//! moves nothing on the sheet; it changes only the numbers of the program.
//!
//! **The limit.** Nothing may go deeper below the sheet than its
//! `cut_through`. [`check`] looks at the finished path and not at the depth
//! that was typed, so everything the calculation adds counts too: the point of
//! a drill, leads, ramps and helixes, retracts, moves over fixtures. It is
//! asked twice: before a result is kept, and again for each path of a program
//! right before the post writes it. So no way to a program goes round it, not
//! even a result from a cache. `manual_nc` has no path; what its text does is
//! the user's own.

use crate::fixture::Held;
use crate::frame::{SetupFrame, fixture_shapes};
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_cam::stock::Profile;
use fluut_geom::{Aabb3, Affine, Point3, Vec3};
use fluut_model::Diagnostic;
use fluut_model::project::Toolpath;
use fluut_model::project::{ClearanceSpec, Corner, SetupKind, SheetAt, SheetZ, ZeroSpec};
use fluut_model::resolve::{Lines, resolve};
use fluut_model::setup::ResolvedSetup;
use fluut_model::tools::Tool;
use fluut_path::{Segment, ToolpathResult};

/// Slack for the rounding of the arithmetic, mm, as for the travel of the
/// machine: a cut exactly to the limit is allowed.
const SLACK: f64 = 1e-6;

fn size_missing(s: &ResolvedSetup) -> Diagnostic {
    Diagnostic::error(
        "setup.sheet.size",
        format!(
            "Setup `{}`: the size of the sheet is not complete. Give its {}, above 0",
            s.id,
            s.sheet.unwrap_or_default().missing().join(", ")
        ),
    )
    .at("sheet")
}

/// The size (width, length, thickness, mm) and the work zero of a Sheet;
/// `None` for another kind, and for a Sheet with an error.
fn placed(s: &ResolvedSetup) -> Option<([f64; 3], SheetAt, SheetZ)> {
    match (s.kind, s.sheet, &s.zero) {
        (SetupKind::Sheet, Some(size), ZeroSpec::Sheet { at, z }) => Some((size.mm()?, *at, *z)),
        _ => None,
    }
}

/// The work zero of a Sheet from the front left corner of the sheet, with Z
/// from the table. Two Sheets on one table compare by it, also when they are
/// not of one thickness.
pub(crate) fn zero_on_table(s: &ResolvedSetup) -> Option<[f64; 3]> {
    let ([width, length, thickness], at, z) = placed(s)?;
    let (fx, fy) = at.part();
    let up = match z {
        SheetZ::Top => thickness,
        SheetZ::Table => 0.0,
    };
    Some([fx * width, fy * length, up])
}

/// The lowest Z in W that a tool may go to on a Sheet, from the Setup alone:
/// the underside of the sheet less `cut_through`. `None` when one of them is
/// no usable number.
fn lowest_allowed(s: &ResolvedSetup) -> Option<f64> {
    let through = Some(s.cut_through.v).filter(|v| v.is_finite() && *v >= 0.0)?;
    Some(underside(s)? - through)
}

/// The Z in W of the underside of the sheet, which lies on the table.
fn underside(s: &ResolvedSetup) -> Option<f64> {
    let ([_, _, thickness], _, z) = placed(s)?;
    Some(match z {
        SheetZ::Top => -thickness,
        SheetZ::Table => 0.0,
    })
}

/// The frame of a Sheet: the box of the stock is the sheet. `bodies` are the
/// artwork on it; there may be none.
pub(crate) fn frame(s: &ResolvedSetup, bodies: &[SetupBody]) -> Result<SetupFrame, Diagnostic> {
    let ([w, l, t], at, z) = placed(s).ok_or_else(|| size_missing(s))?;
    let (fx, fy) = at.part();
    // The work zero from the origin of the sheet.
    let zero = Vec3::new(
        fx * w,
        fy * l,
        match z {
            SheetZ::Top => 0.0,
            SheetZ::Table => -t,
        },
    );
    let shift = Vec3::ZERO - zero;
    let to_work = Affine::translation(shift);
    let drawn: Vec<SetupBody> = bodies
        .iter()
        .filter(|b| matches!(b.geom, BodyGeom::Wire(_)))
        .cloned()
        .collect();
    let geometry = SetupGeometry::transformed(&drawn, &to_work)
        .map_err(|e| Diagnostic::error("setup.geometry.transform", e))?;
    let stock = Aabb3 {
        min: Point3::new(0.0, 0.0, -t) + shift,
        max: Point3::new(w, l, 0.0) + shift,
    };
    let held = Held {
        clamps_from: [shift.x(), shift.y(), shift.z()],
        ..Held::flat(stock)
    };
    let offset = s
        .clearance
        .as_ref()
        .and_then(ClearanceSpec::plane_offset)
        .ok_or_else(|| {
            Diagnostic::error(
                "setup.sheet.clearance",
                format!("Setup `{}`: a Sheet needs a clearance plane", s.id),
            )
            .at("clearance")
        })?;
    Ok(SetupFrame::flat(
        to_work,
        geometry,
        stock,
        // Without a model, a default height that names one means the sheet.
        stock,
        stock.max.z() + offset,
        fixture_shapes(s, &held),
        held,
    ))
}

/// Where the work zero of a Sheet is, in words, for the head of the program
/// (D19 decision 10). With the wrong one of top and table, the program cuts
/// the table, or the air, by the thickness of the sheet.
pub(crate) fn zero_in_words(s: &ResolvedSetup) -> Option<Vec<String>> {
    let ([w, l, t], at, z) = placed(s)?;
    let name = if s.name.is_empty() { &s.id } else { &s.name };
    let corner = match at {
        SheetAt::Corner(Corner::FrontLeft) => "the front left corner",
        SheetAt::Corner(Corner::FrontRight) => "the front right corner",
        SheetAt::Corner(Corner::BackLeft) => "the back left corner",
        SheetAt::Corner(Corner::BackRight) => "the back right corner",
        SheetAt::Front => "the middle of the front edge",
        SheetAt::Back => "the middle of the back edge",
        SheetAt::Left => "the middle of the left edge",
        SheetAt::Right => "the middle of the right edge",
        SheetAt::Centre => "the centre",
    };
    let up = match z {
        SheetZ::Top => "Z0 is the TOP of the sheet, not the table",
        SheetZ::Table => "Z0 is the TABLE under the sheet, not the top of the sheet",
    };
    Some(vec![
        format!("{name}: sheet {w} x {l} x {t} mm"),
        format!("{} X0 Y0 is {corner} of the sheet", s.work_offset),
        format!("{} {up}", s.work_offset),
    ])
}

/// The lowest Z of the tip of the tool on `r`, which is the lowest point of
/// every tool; `None` for a path without a move.
pub fn lowest(r: &ToolpathResult) -> Option<f64> {
    let mut low: Option<f64> = None;
    // A height that is no number counts as below everything.
    let mut add = |z: f64| {
        let z = if z.is_nan() { f64::NEG_INFINITY } else { z };
        low = Some(low.map_or(z, |l| l.min(z)));
    };
    for seg in r.segments() {
        for p in seg.start().into_iter().chain(seg.end()) {
            add(p.xyz.z());
        }
        match seg {
            Segment::Cycle { cycle, .. } => {
                add(cycle.depth_z);
                add(cycle.top_z.min(cycle.retract_z));
            }
            Segment::Arc {
                a,
                centre,
                normal,
                sweep,
                ..
            } => {
                let n = normal.get();
                let from = a.xyz - *centre;
                let u = from - n * from.dot(n);
                let v = n.cross(u);
                // Z on the arc is that of the centre and
                // u.z cos θ + v.z sin θ, lowest half a turn from its top.
                let reach = (u.z() * u.z() + v.z() * v.z()).sqrt();
                if reach > 0.0 {
                    let bottom = libm::atan2(v.z(), u.z()) + std::f64::consts::PI;
                    let turn = std::f64::consts::TAU;
                    let way = if *sweep >= 0.0 { bottom } else { -bottom };
                    if way.rem_euclid(turn) <= sweep.abs() {
                        add(centre.z() - reach);
                    }
                }
            }
            // The whole circle counts at each height: never too high.
            Segment::Helix {
                a,
                b,
                centre,
                normal,
                ..
            } => {
                let n = normal.get();
                let from = a.xyz - *centre;
                let u = from - n * from.dot(n);
                let v = n.cross(u);
                let reach = (u.z() * u.z() + v.z() * v.z()).sqrt();
                if reach > 0.0 {
                    let on_axis = |p: Point3| (*centre + n * (p - *centre).dot(n)).z();
                    add(on_axis(a.xyz).min(on_axis(b.xyz)) - reach);
                }
            }
            // A spline lies within the hull of its poles.
            Segment::Spline { curve, .. } => {
                curve.poles().iter().for_each(|p| add(p.z()));
            }
            Segment::Line { .. } | Segment::Rotary { .. } | Segment::Marker { .. } => {}
        }
    }
    low
}

/// The finished path `r` against the depth that the Sheet `s` allows: the
/// error `cam.sheet.below_limit` when it goes deeper, the warning
/// `cam.sheet.cuts_table` when it goes below the sheet within the limit.
/// `None` for the other kinds of Setup.
pub fn check(s: &ResolvedSetup, r: &ToolpathResult) -> Option<Diagnostic> {
    if s.kind != SetupKind::Sheet {
        return None;
    }
    let z = lowest(r)?;
    let (Some(floor), Some(under)) = (lowest_allowed(s), underside(s)) else {
        // No limit is known, so nothing is allowed.
        return Some(size_missing(s));
    };
    let below = under - z;
    if z < floor - SLACK {
        return Some(Diagnostic::error(
            "cam.sheet.below_limit",
            format!(
                "the tool goes {below:.3} mm below the sheet. This Sheet allows {} mm \
                 (`cut_through`)",
                s.cut_through.v
            ),
        ));
    }
    (below > SLACK).then(|| {
        Diagnostic::warning(
            "cam.sheet.cuts_table",
            format!("the tool cuts {below:.3} mm into the table, as this Sheet allows"),
        )
    })
}

/// The depths that are typed for the V-carving `t`, against what the Sheet `s`
/// allows: known before the calculation, which can take long. [`check`] looks
/// at the finished path all the same. Empty for the other types and kinds of
/// Setup, and where the surface is not known yet.
pub fn carving_too_deep(s: &ResolvedSetup, t: &Toolpath, tool: &Tool) -> Vec<Diagnostic> {
    let r = resolve(&t.params, tool, s.material.as_deref());
    let Some(e) = r.engrave() else {
        return Vec::new();
    };
    let (Some(floor), Some(under), Some(([_, _, thick], ..))) =
        (lowest_allowed(s), underside(s), placed(s))
    else {
        return Vec::new();
    };
    let h = &r.heights.top;
    let top = match h.named() {
        // A drawing lies on the sheet.
        Some("stock_top" | "selection") => under + thick,
        Some("stock_bottom") => under,
        // The others, and a height tied to a model, are refused on a Sheet
        // (`param.heights.reference.sheet`).
        _ => return Vec::new(),
    } + h.offset.map_or(0.0, |o| o.v);
    let below = |d: f64| (top - d < floor - SLACK).then_some(under - top + d);
    let allowed = s.cut_through.v;
    let mut out = Vec::new();
    let deep = e.max_depth.filter(|_| t.params.is_set("passes.max_depth"));
    let deep = deep.filter(|_| e.lines == Lines::Open);
    if let Some(b) = deep.and_then(below) {
        let d = Diagnostic::error(
            "param.engrave.max_depth.sheet",
            format!(
                "the max depth goes {b:.3} mm below the sheet. This Sheet allows {allowed} mm \
                 (`cut_through`)"
            ),
        );
        out.push(d.at("passes.max_depth").on(&t.id));
    }
    let line = e.line_depth.and_then(below);
    if let Some(b) = line.filter(|_| t.params.is_set("passes.line_width")) {
        let d = Diagnostic::error(
            "param.engrave.line_width.sheet",
            format!(
                "the depth for this line width goes {b:.3} mm below the sheet. This Sheet allows \
                 {allowed} mm (`cut_through`)"
            ),
        );
        out.push(d.at("passes.line_width").on(&t.id));
    } else if let Some(b) = line {
        let d = Diagnostic::error(
            "param.engrave.line_depth.sheet",
            format!(
                "the line depth goes {b:.3} mm below the sheet. This Sheet allows {allowed} mm \
                 (`cut_through`)"
            ),
        );
        out.push(d.at("passes.line_depth").on(&t.id));
    }
    out
}

/// A warning for each edge of the Sheet `s` past which the tool cuts on the
/// path `r`; empty for the other kinds of Setup. Above the sheet a tool may go
/// where it likes.
pub(crate) fn past_edges(s: &ResolvedSetup, r: &ToolpathResult, tool: &Profile) -> Vec<Diagnostic> {
    let Some(([w, l, t], at, z)) = placed(s) else {
        return Vec::new();
    };
    let top = match z {
        SheetZ::Top => 0.0,
        SheetZ::Table => t,
    };
    let Some(b) = edge::swept(r, tool, top) else {
        return Vec::new();
    };
    // From the front left corner of the sheet.
    let (x, y) = (at.part().0 * w, at.part().1 * l);
    let over = crate::artwork::over_edge([b[0] + x, b[1] + y, b[2] + x, b[3] + y], [w, l]);
    let warning = |(side, d): (&str, f64)| {
        Diagnostic::warning(
            "cam.sheet.beyond_edge",
            format!("the tool cuts past the {side} edge of the sheet by {d:.3} mm"),
        )
    };
    over.into_iter().map(warning).collect()
}

mod edge;
#[cfg(test)]
mod tests;
