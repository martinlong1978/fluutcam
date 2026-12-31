// SPDX-License-Identifier: MIT OR Apache-2.0

//! `scallop` (D09 §4.7, D15b §5.4): passes one stepover apart along the
//! surface, from the outline of the picked faces inwards. Finishing type.
//!
//! Pass 0 is the outline: the last places from which the tool touches a
//! picked face within the slope limits. Pass k + 1 is the line of all places
//! one stepover from pass k, in space ([`crate::rings`], on the mesh of the
//! tool-centre surface of [`crate::skin`]), so steep parts and flats get the
//! same distance and nothing has to be inserted.

use super::contour::{link_runs, waterline_grow};
use crate::follow::{LINK_STEPS, Run, SAMPLE_STEPS, Setup, inside, merge, setup};
use crate::monitor::{Monitor, Share, Steps, check};
use crate::region::Region2;
use crate::rings::{RINGS, from_near, order, rings, without_end};
use crate::skin::{MESH, Skin, Slopes};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType};
use fluut_geom::{Point2, Point3};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{CutDirection, OffsetOrder, RetractPolicy};
use rayon::prelude::*;

#[derive(Debug)]
pub struct Scallop;

impl ToolpathType for Scallop {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Scallop
    }

    fn role(&self) -> Role {
        Role::Finish
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let mut st = setup(input, "scallop")?;
        let Some(sc) = st.params.scallop().cloned() else {
            return Err(CamError::Unavailable("not a scallop toolpath".into()));
        };
        let s = st.stepover(input, sc.scallop_height, sc.stepover)?;
        let (region, inner) = touch_region(&mut st, input)?;
        let set = Loops {
            stepover: s,
            direction: sc.direction,
            cut_direction: sc.cut_direction,
            continuous: sc.continuous,
        };
        let slopes = Slopes {
            min: sc.min_slope_deg.to_radians(),
            max: sc.max_slope_deg.to_radians(),
            overlap: 0.0,
        };
        let steps = input.steps(SAMPLE_STEPS + LINK_STEPS);
        let mut diags = std::mem::take(&mut st.diags);
        let (skin, runs) = set.runs(&st, &inner, slopes, input.monitor, &steps, SAMPLE_STEPS);
        if runs.is_empty() {
            diags.push(Diagnostic::warning(
                "cam.scallop.empty",
                "no part of the region is cut: check the slope limits, heights and boundary",
            ));
        }
        let retract = sc.continuous.then_some(RetractPolicy::StayDown);
        let way = |a: Point3, b: Point3| link(skin.as_ref()?, &region, a, b);
        link_runs(
            &st,
            input,
            &region,
            &runs,
            diags,
            "scallop",
            None,
            Some(&way),
            retract,
            Some(&steps),
        )
    }
}

/// Where the tool centre may be, and where the passes go: as much inside a
/// boundary as their straight pieces may go out of it. The tool touches a
/// picked face from up to its radius beside it; without picks it stays over
/// the bodies.
pub(crate) fn touch_region(
    st: &mut Setup,
    input: &StrategyInput,
) -> Result<(Region2, Region2), CamError> {
    let grow = if st.params.geometry.drive_faces.is_empty() {
        0.0
    } else {
        waterline_grow(st, input)
    };
    let region = st.region(input, grow)?;
    let inner = match st.params.geometry.boundary {
        Some(_) => region.offset(-st.params.passes.machining_tolerance.max(1e-4)),
        None => region.clone(),
    };
    Ok((region, inner))
}

/// The way along `skin` from `a` to `b` that stays in `region`.
pub(crate) fn link(skin: &Skin, region: &Region2, a: Point3, b: Point3) -> Option<Vec<Point3>> {
    let xy = |p: Point3| Point2::new(p.x(), p.y());
    let way = skin.link(a, b)?;
    (way.windows(2).all(|w| inside(region, xy(w[0]), xy(w[1])))).then_some(way)
}

/// Scallop pass settings: `scallop`, or the shallow part of
/// `steep_and_shallow`.
#[derive(Clone, Debug)]
pub(crate) struct Loops {
    pub stepover: f64,
    pub direction: OffsetOrder,
    pub cut_direction: CutDirection,
    pub continuous: bool,
}

impl Loops {
    /// The cut runs in machining order, and the surface they are on for the
    /// links between them; `size` of `steps` are for it.
    pub fn runs<'a>(
        &self,
        st: &'a Setup<'a>,
        region: &'a Region2,
        slopes: Slopes,
        monitor: Option<&'a dyn Monitor>,
        steps: &Steps,
        size: u64,
    ) -> (Option<Skin<'a>>, Vec<Run>) {
        // About as the time goes.
        let (few, many) = (size / 10, size * 6 / 10);
        let mesh = Share::new(steps, many, MESH);
        let skin = Skin::new(st, region, self.stepover, slopes, monitor, Some(&mesh));
        mesh.finish();
        let of = Share::new(steps, few, RINGS);
        let lines = (skin.as_ref())
            .map(|k| rings(k, self.stepover, monitor, Some(&of)))
            .unwrap_or_default();
        of.finish();
        // The lines have the part not yet cut on their left. Outside in it
        // is on the right for climb (spindle M3); inside out it is on the
        // other side.
        let flip = (self.direction == OffsetOrder::OutsideIn)
            == (self.cut_direction == CutDirection::Climb);
        let long = lines.iter().map(|l| 2 * l.pts.len() as u64).sum();
        let of = Share::new(steps, size - few - many, long);
        let traced: Vec<Vec<Vec<Point3>>> = (lines.par_iter())
            .map(|l| {
                let Some(skin) = &skin else {
                    return Vec::new();
                };
                let mut parts = skin.trace(&l.pts, Some(&of));
                let k = parts.len();
                if l.closed() && k > 1 {
                    // It starts anywhere: not a break.
                    let first = parts.remove(0);
                    let last = &mut parts[k - 2];
                    if last.last() == first.first() {
                        last.extend(&first[1..]);
                    } else {
                        parts.push(first);
                    }
                }
                for p in &mut parts {
                    check(monitor);
                    *p = merge(
                        std::mem::take(p),
                        0.25 * st.params.passes.machining_tolerance,
                    );
                    if flip {
                        p.reverse();
                    }
                }
                if flip {
                    parts.reverse();
                }
                parts
            })
            .collect();
        of.finish();
        let whole: Vec<Vec<Point3>> = traced.iter().map(|t| t.concat()).collect();
        let mut turn = order(&lines, &whole);
        if self.direction == OffsetOrder::InsideOut {
            turn.reverse();
        }
        let mut out: Vec<Run> = Vec::new();
        for (id, i) in turn.into_iter().enumerate() {
            check(monitor);
            for r in &traced[i] {
                let full = r.len() > 3 && r[0] == r[r.len() - 1];
                let mut r = match out.last().and_then(|o| o.pts.last()) {
                    Some(&at) if full => from_near(r, at),
                    _ => r.clone(),
                };
                if full && self.continuous {
                    r = without_end(&r, self.stepover);
                }
                out.push(Run {
                    pts: r,
                    pass: id + 1,
                    span: 0,
                    level: false,
                });
            }
        }
        (skin, out)
    }
}
