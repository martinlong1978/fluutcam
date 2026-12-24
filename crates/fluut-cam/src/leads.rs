// SPDX-License-Identifier: MIT OR Apache-2.0

//! Leads in the plane of a pass that keep out of the part (D08 §8.3, #132).
//!
//! A lead leaves the pass, which its strategy has placed, for ground that
//! nothing has looked at. So each one is checked against what the tool must
//! keep out of there, and when it does not fit it is made shorter, then
//! turned about the point where it joins the pass, towards the side the tool
//! is on, and at last left out.
//!
//! Two checks, a lead has to pass both:
//! - [`Room`], seen from above: the region the tool centre may be in, or a
//!   distance to the curves that are cut. Every point is checked: the
//!   distance to a region changes by no more than the way along the lead,
//!   so a step as long as the room there is cannot jump over anything. A
//!   lead starts on the right side of the curves, so it cannot get behind
//!   one without coming too near to it.
//! - [`Model`], from above: drops of the tool on the whole part, for the
//!   types that take only curves or walls and do not know what else stands
//!   near them.
//!
//! The room holds the whole lead, within [`ALLOW`]. The model holds it as
//! far as it holds the pass where the lead joins it: a trace or a chamfer
//! cuts into the part on purpose.

use crate::blind::{BlindFaces, QueryError};
use crate::cutter::Cutter;
use crate::link::{Turn, lead_in_path, lead_out_path, tool_normal};
use crate::path2::{Path2, seg_tangent};
use crate::region::{Inside, Region2, Seg2};
use crate::surface::{FaceSets, SurfaceQuery};
use crate::toolpath::StrategyInput;
use fluut_geom::{Point2, Vec2};
use fluut_model::resolve::{Lead, LeadKind, LinkingGroup, control_lead_min};
use fluut_model::tools::ToolShape;

/// How far a lead may go in, as a part of the machining tolerance.
pub const ALLOW: f64 = 0.5;
/// The sizes tried, as parts of the lead as set.
const SIZES: [f64; 3] = [1.0, 0.5, 0.25];
/// The turns tried, degrees.
const TURNS: [f64; 4] = [0.0, 30.0, 60.0, 90.0];

/// Spacing of drops along a lead for a round tool of radius `r`. Between two
/// of them the tool can go past a corner by step² / 8r sideways at most: a
/// quarter of the tolerance.
pub fn drop_spacing(r: f64, tol: f64) -> f64 {
    (2.0 * r * tol).sqrt().max(0.01)
}

/// Whether the settings ask for any lead.
pub fn wanted(l: &LinkingGroup) -> bool {
    l.lead_in.kind != LeadKind::None || l.lead_out.kind != LeadKind::None
}

/// A tab of a contour, seen from above: `half[0]` to each side of `at` along
/// the pass and `half[1]` across it. A tool of radius `r` keeps off it.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Tab {
    pub at: Point2,
    /// Unit direction of the pass there.
    pub along: Vec2,
    pub half: [f64; 2],
    pub r: f64,
}

impl Tab {
    /// How far a tool at `q` is in the tab; less than 0 off it.
    fn inside(&self, q: Point2) -> f64 {
        let v = q - self.at;
        let (x, y) = (
            v.dot(self.along).abs() - self.half[0],
            v.perp_dot(self.along).abs() - self.half[1],
        );
        let away = Vec2::new(x.max(0.0), y.max(0.0)).length();
        self.r - away
    }
}

/// Where the tool centre may go on a lead, seen from above.
#[derive(Copy, Clone, Debug)]
pub enum Room<'a> {
    /// Anywhere the [`Model`] lets it.
    Free,
    /// In a region.
    Within(&'a Region2),
    /// At least `by` from every curve.
    Off { curves: &'a [Path2], by: f64 },
}

impl Room<'_> {
    /// How far the tool centre at `q` is outside the room; less than 0
    /// inside. It changes by at most the distance moved.
    fn outside(&self, q: Point2) -> f64 {
        match self {
            Room::Free => f64::NEG_INFINITY,
            Room::Within(r) => {
                let d = r.boundary_distance(q);
                if r.contains(q) == Inside::Out { d } else { -d }
            }
            Room::Off { curves, by } => curves
                .iter()
                .map(|c| by - c.closest(q).1)
                .fold(f64::NEG_INFINITY, f64::max),
        }
    }
}

/// The part under the tool, for leads.
#[derive(Debug)]
pub struct Model<'a> {
    q: SurfaceQuery<'a>,
    /// The tool as a stack of discs `(height above the tip, disc)`; the
    /// first is the cutter of `q`.
    discs: Vec<(f64, Cutter)>,
    /// Spacing of the drops along a lead.
    step: f64,
}

impl<'a> Model<'a> {
    /// The part for the leads of a toolpath that leaves `stl` on walls, or
    /// `None` when it has no leads. The tool is taken half of [`ALLOW`]
    /// narrower: a pass along a wall touches it.
    pub fn of(
        input: &StrategyInput<'a>,
        linking: &LinkingGroup,
        stl: f64,
        tol: f64,
    ) -> Result<Option<Self>, BlindFaces> {
        if !wanted(linking) {
            return Ok(None);
        }
        if let Some(b) = BlindFaces::lost(input.geometry) {
            return Err(b);
        }
        let tool = input.tool;
        let r = (tool.radius() + stl - 0.5 * ALLOW * tol).max(0.01);
        let cone = tool
            .cone_height()
            .filter(|h| matches!(tool.shape, ToolShape::V | ToolShape::Taper) && *h > 0.0);
        let mut discs = Vec::new();
        match cone {
            None => {
                let c = tool.corner_radius().clamp(0.0, r.max(0.0));
                discs.extend(Cutter::new(2.0 * r, c).map(|c| (0.0, c)));
            }
            Some(h) => {
                // Each disc as wide as the cone is at the next one, so the
                // stack holds the cone.
                let n = (h / 0.25).ceil().clamp(4.0, 40.0) as usize;
                let rt = tool.tip_radius();
                for k in 0..=n {
                    let wide = ((k + 1) as f64 / n as f64).min(1.0);
                    let w = rt + (r - rt) * wide;
                    discs.extend(Cutter::flat(2.0 * w).map(|c| (h * k as f64 / n as f64, c)));
                }
            }
        }
        // The tip of a cone is too narrow to go by the radius.
        let step = if cone.is_some() {
            0.05f64.max(5.0 * tol)
        } else {
            drop_spacing(r, tol)
        };
        let Some(&(_, first)) = discs.first() else {
            return Ok(None);
        };
        match SurfaceQuery::new(input.geometry, &FaceSets::default(), first, 0.0) {
            Ok(q) => Ok(Some(Model { q, discs, step })),
            Err(QueryError::Cutter) => Ok(None),
            Err(QueryError::Blind(b)) => Err(b),
        }
    }

    /// How far the tool with its tip at `z` is below where it would rest on
    /// the part at `q`; at least 0.
    fn depth(&self, q: Point2, z: f64) -> f64 {
        self.discs
            .iter()
            .filter_map(|(h, c)| {
                let top = self.q.top_with(c, q.x(), q.y(), z + h)?;
                Some(top - z - h)
            })
            .fold(0.0, f64::max)
    }
}

/// Where a lead joins its pass, and what is round it.
#[derive(Copy, Clone, Debug)]
pub struct Joint<'a> {
    pub path: &'a Path2,
    pub side: Turn,
    pub z: f64,
    pub room: Room<'a>,
    /// Where the material is gone already, for a lead that should not cut:
    /// it goes no further out than the pass where it joins it.
    pub cleared: Option<&'a Region2>,
    /// The tabs left at `z`.
    pub tabs: &'a [Tab],
    pub model: Option<&'a Model<'a>>,
    /// The tool radius when the control offsets the path (`control`
    /// compensation), so that `path` is not the way of the tool centre.
    pub offset_by: Option<f64>,
    pub tol: f64,
}

/// A lead that fits, or none.
#[derive(Clone, Debug, Default)]
pub struct Fitted {
    pub path: Option<Path2>,
    /// It is not as set: shorter, turned or left out.
    pub changed: bool,
}

impl Joint<'_> {
    /// The lead into (`into`) or out of the pass that fits, as near as may
    /// be to `lead`: shorter ones first, since they stay tangent.
    pub fn fit(&self, lead: &Lead, into: bool) -> Fitted {
        let make = |l: &Lead| {
            if into {
                lead_in_path(self.path, self.side, l)
            } else {
                lead_out_path(self.path, self.side, l)
            }
        };
        if make(lead).is_none() {
            return Fitted::default();
        }
        for deg in TURNS {
            for size in SIZES {
                let Some(path) = make(&self.sized(lead, size)) else {
                    continue;
                };
                let path = self.turned(&path, deg, into);
                if self.fits(&path, into) {
                    return Fitted {
                        path: Some(path),
                        changed: deg != 0.0 || size != 1.0,
                    };
                }
            }
        }
        Fitted {
            path: None,
            changed: true,
        }
    }

    /// The lead `path` as it is, or none.
    pub fn fit_as_is(&self, path: Path2, into: bool) -> Fitted {
        let fits = self.fits(&path, into);
        Fitted {
            path: fits.then_some(path),
            changed: !fits,
        }
    }

    /// `lead` at a part of its size. Where the control offsets the path, an
    /// arc stays wider than the tool and the straight part, on which the
    /// control moves the tool aside, keeps its length.
    fn sized(&self, lead: &Lead, size: f64) -> Lead {
        match self.offset_by {
            None => Lead {
                radius: lead.radius * size,
                length: lead.length * size,
                ..*lead
            },
            Some(r) => Lead {
                radius: (lead.radius * size).max(lead.radius.min(control_lead_min(r))),
                ..*lead
            },
        }
    }

    /// `path` turned by `deg` about the joint, so that its far end goes to
    /// the side the tool is on.
    fn turned(&self, path: &Path2, deg: f64, into: bool) -> Path2 {
        if deg == 0.0 {
            return path.clone();
        }
        let o = if into { path.end() } else { path.start() };
        let sign = if (self.side == Turn::Left) == into {
            -1.0
        } else {
            1.0
        };
        let (s, c) = libm::sincos(sign * deg.to_radians());
        let turn = |p: Point2| {
            // The joint stays the very point of the pass.
            if p == o {
                return o;
            }
            let v = p - o;
            o + Vec2::new(v.x() * c - v.y() * s, v.x() * s + v.y() * c)
        };
        Path2::open(
            path.segs
                .iter()
                .map(|g| Seg2 {
                    a: turn(g.a),
                    b: turn(g.b),
                    bulge: g.bulge,
                })
                .collect(),
        )
    }

    /// The way of the tool centre along lead `path`, from its far end to the
    /// pass.
    fn way(&self, path: &Path2, into: bool) -> Path2 {
        let (path, side) = if into {
            (path.clone(), self.side)
        } else {
            (path.reversed(), self.side.other())
        };
        let Some(r) = self.offset_by else {
            return path;
        };
        // The control moves the tool aside along the first straight part, so
        // the tool stands on the path itself where the lead begins. An arc
        // on its own is taken to be reached by a straight move. The way out
        // is beside the path to its end: G40 comes after the lead-out, and
        // the tool goes back onto the path from there, on the retract or
        // above it.
        let aside = |s: &Seg2, t: f64| s.point_at(t) + tool_normal(seg_tangent(s, t), side) * r;
        let mut segs = Vec::new();
        let mut at = path.start();
        let mut to = |b: Point2, bulge: f64| {
            if at.distance(b) > 1e-9 {
                segs.push(Seg2 { a: at, b, bulge });
                at = b;
            }
        };
        for (i, s) in path.segs.iter().enumerate() {
            if i > 0 || !into || !s.is_line() {
                to(aside(s, 0.0), 0.0);
            }
            to(aside(s, 1.0), s.bulge);
        }
        Path2::open(segs)
    }

    /// Whether the tool may go along lead `path`.
    fn fits(&self, path: &Path2, into: bool) -> bool {
        let way = self.way(path, into);
        let allow = ALLOW * self.tol;
        if way.is_empty() {
            return false;
        }
        let room = |q: Point2| {
            self.tabs
                .iter()
                .map(|t| t.inside(q))
                .fold(self.room.outside(q), f64::max)
        };
        let cleared = |q: Point2| {
            self.cleared
                .map_or(f64::NEG_INFINITY, |r| Room::Within(r).outside(q))
        };
        holds(&way, allow, 0.0, room)
            && holds(&way, allow, cleared(way.end()).max(0.0), cleared)
            && self.off_model(&way, allow)
    }

    fn off_model(&self, way: &Path2, allow: f64) -> bool {
        let Some(m) = self.model else {
            return true;
        };
        let most = m.depth(way.end(), self.z) + allow;
        let len = way.length();
        let n = (len / m.step).ceil().max(1.0) as usize;
        (0..n).all(|k| m.depth(way.at(len * k as f64 / n as f64).0, self.z) <= most)
    }
}

/// Whether `outside`, which changes by at most the distance moved, is at
/// most `most + allow` on the whole of `way`.
fn holds(way: &Path2, allow: f64, most: f64, outside: impl Fn(Point2) -> f64) -> bool {
    let len = way.length();
    let mut s = 0.0;
    loop {
        let room = most + allow - outside(way.at(s).0);
        if room < 0.0 {
            return false;
        }
        if s >= len {
            return true;
        }
        s = (s + room.max(0.125 * allow)).min(len);
    }
}
