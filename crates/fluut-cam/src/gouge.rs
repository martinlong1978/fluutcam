// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where a 2-D toolpath cuts into the model (#171). These types follow the
//! curves, walls and floors that are picked and do not look at what else is
//! there. That may be on purpose, since a drawing can ask for what the model
//! does not have, so it is a warning and no error.
//!
//! The tool is taken smaller by `s` on all sides. While the part is still in
//! its way, the tool is in the part by at least `s`: at the least depth that
//! counts this finds the places, and a search for the greatest such `s` gives
//! the depth. The part is asked from above, so whatever hangs over the tool
//! counts too: the cutter and the shank go up through it. A shank that is
//! wider than the cutter, and the holder, are for [`crate::collision`].

use crate::cutter::Cutter;
use crate::leads::drop_spacing;
use crate::monitor::{Share, Steps};
use crate::strategy::places;
use crate::surface::{FaceSets, SurfaceQuery};
use crate::toolpath::StrategyInput;
use fluut_geom::{Point2, Point3};
use fluut_model::Diagnostic;
use fluut_model::tools::{Tool, ToolShape};
use fluut_path::{CompSide, Motion, Pass, Segment, linearize};
use rayon::prelude::*;

/// What a toolpath may take of the part.
#[derive(Copy, Clone, Debug, Default)]
pub(crate) struct Own {
    /// It leaves less than nothing on the part by this much, mm.
    pub into: f64,
    /// It cuts its own edge off by this much sideways (a chamfer), mm.
    pub edge: f64,
    /// Its own shape is below this height, and only the part above counts:
    /// for lines and letters that are cut into a face.
    pub below: Option<f64>,
    /// The tool radius, when the control moves the tool to the side.
    pub offset_by: Option<f64>,
}

/// The tool, and the part it is held against.
struct Held<'a> {
    q: SurfaceQuery<'a>,
    tool: &'a Tool,
    below: Option<f64>,
    edge: f64,
    /// The radius of a shank that is narrower than the cutter, and the
    /// height above the tip where it starts.
    neck: Option<(f64, f64)>,
}

/// What is in the way of the tool.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Way {
    Clear,
    /// The part hangs over the cutter beside a narrower shank.
    Under,
    Part,
}

/// Most discs a tool with a cone is taken as.
const DISCS: f64 = 60.0;
/// Steps of the progress that the check takes.
pub(crate) const STEPS: u64 = 48;
/// Most places that are told apart.
const PLACES: usize = 50;

impl Held<'_> {
    /// The tool smaller by `s`, as cutters at heights above its tip. None of
    /// them reaches out of it.
    fn smaller(&self, s: f64) -> Vec<(f64, Cutter)> {
        let (r, c) = (self.tool.radius(), self.tool.corner_radius());
        let cone = (self.tool.cone_height())
            .filter(|h| matches!(self.tool.shape, ToolShape::V | ToolShape::Taper) && *h > 0.0);
        if cone.is_none() && self.below.is_none() {
            return (Cutter::new(2.0 * (r - s), (c - s).max(0.0)).into_iter())
                .map(|c| (s, c))
                .collect();
        }
        let height = cone.unwrap_or(c);
        let rt = self.tool.tip_radius();
        let n = (height / 0.1).ceil().clamp(1.0, DISCS) as usize;
        (0..=n)
            .filter_map(|k| {
                let h = height * k as f64 / n as f64;
                let wide = match cone {
                    Some(_) => rt + (r - rt) * k as f64 / n as f64,
                    None => r - c + (c * c - (c - h) * (c - h)).max(0.0).sqrt(),
                };
                Some((h + s - self.edge, Cutter::flat(2.0 * (wide - s))?))
            })
            .collect()
    }

    /// Whether the part is in the way of `cutters` ([`Held::smaller`]) with
    /// the tip of the whole tool at `p`.
    fn way(&self, cutters: &[(f64, Cutter)], p: Point3) -> Way {
        const EPS: f64 = 1e-9;
        let least = self.below.unwrap_or(f64::NEG_INFINITY);
        let mut under = false;
        for (h, c) in cutters {
            let floor = (p.z() + h).max(least);
            let Some(top) =
                (self.q.top_with(c, p.x(), p.y(), floor)).filter(|top| *top > floor + EPS)
            else {
                continue;
            };
            let Some((r, up)) = self.neck.filter(|n| top > p.z() + n.1) else {
                return Way::Part;
            };
            let from = (p.z() + up).max(least);
            let neck = Cutter::flat(2.0 * r).and_then(|c| self.q.top_with(&c, p.x(), p.y(), from));
            if neck.is_some_and(|top| top > from + EPS) {
                return Way::Part;
            }
            under = true;
        }
        if under { Way::Under } else { Way::Clear }
    }

    /// The greatest `s` at which the part is in the way at `p`, which is at
    /// least `least`.
    fn depth(&self, p: Point3, least: f64) -> f64 {
        let (mut lo, mut hi) = (least, self.tool.radius());
        while hi - lo > 1e-3 * hi {
            let s = 0.5 * (lo + hi);
            if self.way(&self.smaller(s), p) == Way::Part {
                lo = s;
            } else {
                hi = s;
            }
        }
        lo
    }
}

/// The places of the tool on `s`, `step` apart at most, except its start.
fn along(s: &Segment, chord: f64, step: f64, side: Option<f64>, out: &mut Vec<Point3>) {
    for l in linearize(s, chord) {
        let (Some(a), Some(b)) = (l.start(), l.end()) else {
            continue;
        };
        let (a, b) = (a.xyz, b.xyz);
        let d = b - a;
        let flat = (d.x() * d.x() + d.y() * d.y()).sqrt();
        if flat < 1e-9 {
            // Straight down: the lowest place has all the others.
            if side.is_none() {
                out.push(if a.z() < b.z() { a } else { b });
            }
            continue;
        }
        let n = (flat / step).ceil().max(1.0) as usize;
        let off = side.map_or((0.0, 0.0), |r| (-d.y() / flat * r, d.x() / flat * r));
        out.extend((0..=n).map(|k| {
            let p = a + d * (k as f64 / n as f64);
            Point3::new(p.x() + off.0, p.y() + off.1, p.z())
        }));
    }
}

/// Warns where `passes` cut into the model by more than the machining
/// tolerance `tol`, apart from what is the toolpath's [`Own`]. Takes [`STEPS`]
/// of `steps`.
pub(crate) fn warn(
    input: &StrategyInput,
    passes: &[Pass],
    own: Own,
    tol: f64,
    steps: &Steps,
    diags: &mut Vec<Diagnostic>,
) {
    let tool = input.tool;
    let r = tool.radius();
    // The path itself is within the tolerance, and is followed here in
    // chords and steps that add half of it.
    let least = own.into.max(0.0) + own.edge + 1.5 * tol;
    let Some(q) = Cutter::flat(2.0 * r)
        .and_then(|c| SurfaceQuery::new(input.geometry, &FaceSets::default(), c, 0.0))
        .filter(|_| least < r)
    else {
        steps.add(STEPS);
        return;
    };
    let neck = match (tool.shank_diameter, tool.flute_length) {
        (Some(d), Some(up)) if 0.5 * d < r - 1e-6 => Some((0.5 * d, up)),
        _ => None,
    };
    let held = Held {
        q,
        tool,
        below: own.below.map(|z| z + 1.5 * tol),
        edge: own.edge,
        neck,
    };
    let mut at = Vec::new();
    for p in passes {
        for s in &p.segments {
            let Some(m) = s.motion() else { continue };
            if matches!(m.motion, Motion::Rapid | Motion::Retract) {
                continue;
            }
            // The control has the tool at the side only in the cut itself.
            let side = match (own.offset_by, p.comp) {
                (Some(r), Some(CompSide::Left)) => Some(r),
                (Some(r), Some(CompSide::Right)) => Some(-r),
                _ => None,
            };
            if own.offset_by.is_some() && (side.is_none() || m.motion != Motion::Cut) {
                continue;
            }
            along(s, 0.25 * tol, drop_spacing(r, tol), side, &mut at);
        }
    }
    at.dedup_by(|a, b| (*a - *b).length() < 1e-9);
    let cutters = held.smaller(least);
    let block = at.len().div_ceil(STEPS as usize).max(64);
    let share = Share::new(steps, STEPS, at.len() as u64);
    let ways: Vec<Way> = (at.par_chunks(block))
        .flat_map_iter(|block| {
            // A cancel stops every block that has not begun.
            steps.check();
            let ways: Vec<Way> = block.iter().map(|p| held.way(&cutters, *p)).collect();
            share.add(block.len() as u64);
            ways
        })
        .collect();
    share.finish();
    let near = 2.0 * tool.diameter;
    // The deepest place of each part of the toolpath that is in the part.
    let mut found: Vec<(Point3, f64)> = Vec::new();
    let mut under: Vec<Point3> = Vec::new();
    let is_near = |a: Point3, b: Point3| {
        Point2::new(a.x(), a.y()).distance(Point2::new(b.x(), b.y())) <= near
    };
    for (k, (p, way)) in at.iter().zip(&ways).enumerate() {
        if k % 1024 == 0 {
            input.check();
        }
        match way {
            Way::Clear => {}
            Way::Under => {
                if under.len() < PLACES && !under.iter().any(|q| is_near(*q, *p)) {
                    under.push(*p);
                }
            }
            Way::Part => {
                let Some(i) = found.iter().position(|f| is_near(f.0, *p)) else {
                    if found.len() < PLACES {
                        found.push((*p, held.depth(*p, least)));
                    }
                    continue;
                };
                let deeper = found[i].1 * 1.02 + 1e-3;
                if deeper < r && held.way(&held.smaller(deeper), *p) == Way::Part {
                    found[i] = (*p, held.depth(*p, deeper));
                }
            }
        }
    }
    if !found.is_empty() {
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        let list: Vec<Point3> = found.iter().map(|f| f.0).collect();
        diags.push(Diagnostic::warning(
            "cam.model.cut_into",
            format!(
                "the tool goes {:.3} mm into the model, with its tip at {}. If the model shows \
                 the part as you want it, change the picks, the depth or the tool",
                found[0].1,
                places(&list)
            ),
        ));
    }
    if !under.is_empty() {
        diags.push(Diagnostic::warning(
            "cam.model.overhang",
            format!(
                "the model hangs over the tool beside its narrower shank, so what is below the \
                 overhang was not checked: the tip is at {}",
                places(&under)
            ),
        ));
    }
}
