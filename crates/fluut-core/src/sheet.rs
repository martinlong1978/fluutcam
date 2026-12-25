// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Setup kind `sheet` (D19 §3.2): its frame without a model, which
//! drawings lie on it, and how deep a tool may go.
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
use fluut_geom::{Aabb3, Affine, Point3, Vec3};
use fluut_model::Diagnostic;
use fluut_model::params::Num;
use fluut_model::project::{
    ClearanceSpec, Corner, GeometrySource, SetupKind, SheetAt, SheetSize, SheetZ, SourceKind,
    ZeroSpec,
};
use fluut_model::setup::ResolvedSetup;
use fluut_path::{Segment, ToolpathResult};

/// Slack for the rounding of the arithmetic, mm, as for the travel of the
/// machine: a cut exactly to the limit is allowed.
const SLACK: f64 = 1e-6;

/// Whether the curves of `g` lie on every Sheet of the project: those of a
/// drawing do. Until a drawing can be placed (#137), its own origin lies on
/// the origin of the sheet and its Z 0 on the top. Bodies of a model are not
/// on a Sheet.
pub fn is_drawing(g: &GeometrySource) -> bool {
    matches!(g.kind, SourceKind::Dxf | SourceKind::Svg)
}

fn size_missing(s: &ResolvedSetup) -> Diagnostic {
    Diagnostic::error(
        "setup.sheet.size",
        format!(
            "Setup `{}`: the sheet needs a width, a length and a thickness above 0",
            s.id
        ),
    )
    .at("sheet")
}

/// The size and the work zero of a Sheet; `None` for another kind, and for a
/// Sheet with an error.
fn placed(s: &ResolvedSetup) -> Option<(SheetSize, SheetAt, SheetZ)> {
    match (s.kind, s.sheet, &s.zero) {
        (SetupKind::Sheet, Some(size), ZeroSpec::Sheet { at, z }) => {
            let sizes = [size.width.v, size.length.v, size.thickness.v];
            let good = sizes.iter().all(|v| v.is_finite() && *v > 0.0);
            good.then_some((size, *at, *z))
        }
        _ => None,
    }
}

/// The work zero of a Sheet from the front left corner of the sheet, with Z
/// from the table. Two Sheets on one table compare by it, also when they are
/// not of one thickness.
pub(crate) fn zero_on_table(s: &ResolvedSetup) -> Option<[f64; 3]> {
    let (size, at, z) = placed(s)?;
    let (fx, fy) = at.part();
    let up = match z {
        SheetZ::Top => size.thickness.v,
        SheetZ::Table => 0.0,
    };
    Some([fx * size.width.v, fy * size.length.v, up])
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
    let (size, _, z) = placed(s)?;
    Some(match z {
        SheetZ::Top => -size.thickness.v,
        SheetZ::Table => 0.0,
    })
}

/// The frame of a Sheet: the box of the stock is the sheet. `bodies` are the
/// curves of the drawings on it; there may be none.
pub(crate) fn frame(s: &ResolvedSetup, bodies: &[SetupBody]) -> Result<SetupFrame, Diagnostic> {
    let (size, at, z) = placed(s).ok_or_else(|| size_missing(s))?;
    let (w, l, t) = (size.width.v, size.length.v, size.thickness.v);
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
    let (size, at, z) = placed(s)?;
    let name = if s.name.is_empty() { &s.id } else { &s.name };
    let corner = match at {
        SheetAt::Corner(Corner::FrontLeft) => "the front left corner",
        SheetAt::Corner(Corner::FrontRight) => "the front right corner",
        SheetAt::Corner(Corner::BackLeft) => "the back left corner",
        SheetAt::Corner(Corner::BackRight) => "the back right corner",
        SheetAt::Centre => "the centre",
    };
    let n = |n: Num| format!("{}", n.v);
    let up = match z {
        SheetZ::Top => "Z0 is the TOP of the sheet, not the table",
        SheetZ::Table => "Z0 is the TABLE under the sheet, not the top of the sheet",
    };
    Some(vec![
        format!(
            "{name}: sheet {} x {} x {} mm",
            n(size.width),
            n(size.length),
            n(size.thickness)
        ),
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

#[cfg(test)]
mod tests;
