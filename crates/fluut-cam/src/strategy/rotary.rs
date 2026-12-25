// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rotary types (D15b §6, D09 §5): `rotary_rough`, `rotary_along_x`,
//! `rotary_around_a` and `rotary_spiral`, in `rotary` Setups.
//!
//! Heights are radii (D15b §1.3); the region is [`x_start`, `x_end`] × A
//! (§1.4). CL points come from radial drops ([`crate::radial`]) on an angle
//! grid whose step keeps the chord within the tolerance at the top radius
//! (spec 04 §4.7.4). CL radii below `bottom` are raised to it. Between two
//! such places the path is shown to be free ([`crate::between`], D09 §5.5).

use crate::between::{Between, Fixed, Place, Reach, Way, lay, thin};
use crate::blind::QueryError;
use crate::collision::Ground;
use crate::cutter::Cutter;
use crate::drive::faces;
use crate::geometry::BodyGeom;
use crate::layout::{layout_even, layout_fixed, levels};
use crate::link::Raised;
use crate::monitor::Steps;
use crate::radial::{RLinks, RPos, Radial, RotOut, Turned, face_extent, grid_count};
use crate::region::{Inside, Region2};
use crate::stock::{LayeredStock, union_all, wrap};
use crate::surface::FaceSets;
use crate::toolpath::{
    CamError, Generated, Role, RotaryInfo, StrategyInput, ToolpathType, material_top, prepare, tag,
};
use fluut_geom::{Point2, Surface, Vec2};
use fluut_model::Diagnostic;
use fluut_model::params::{Sel, ToolpathTypeId};
use fluut_model::project::SetupKind;
use fluut_model::resolve::{
    CutDirection, ParallelDirection, PassLayout, RampKind, ResolvedHeights, ResolvedParams,
    RingLink, XEnv, resolve,
};
use fluut_path::{Pass, ToolpathResult};
use order::{Cut, Made, Rules, order};
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::f64::consts::TAU;

mod order;

/// The shares of the tolerance: how deep a chord may get into the part, how
/// far it may be off the drop at its middle, and how far the path may be off
/// the chords when points are left out. The first and the last together are
/// how deep the path may get; the last two, how much it may leave.
const SAFE: f64 = 0.75;
const OFF: f64 = 0.75;
const THIN: f64 = 0.25;
/// How far the way to the next ring may be above the drop, by the tolerance.
const LINK_OVER: f64 = 0.5;
/// How often a grid step of A ([`crate::radial::FINE`]) and a step along X
/// are halved.
const TURN_LEVELS: u32 = 6;
const X_LEVELS: u32 = 8;

#[derive(Debug)]
pub struct RotaryRough;
#[derive(Debug)]
pub struct RotaryAlongX;
#[derive(Debug)]
pub struct RotaryAroundA;
#[derive(Debug)]
pub struct RotarySpiral;

macro_rules! rotary_type {
    ($t:ident, $role:expr, $f:ident) => {
        impl ToolpathType for $t {
            fn id(&self) -> ToolpathTypeId {
                ToolpathTypeId::$t
            }

            fn role(&self) -> Role {
                $role
            }

            fn allowed_setups(&self) -> &'static [SetupKind] {
                &[SetupKind::Rotary]
            }

            fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
                let cx = Cx::new(input)?;
                let ground = Ground::new(input);
                let r = $f(&cx, ground.as_ref()).map(RotOut::finish);
                cx.done(r)
            }
        }
    };
}

rotary_type!(RotaryRough, Role::Rough, rough);
rotary_type!(RotaryAlongX, Role::Finish, along_x);
rotary_type!(RotaryAroundA, Role::Finish, around_a);
rotary_type!(RotarySpiral, Role::Finish, spiral);

/// What every rotary type resolves first.
struct Cx<'a> {
    input: &'a StrategyInput<'a>,
    p: ResolvedParams,
    h: ResolvedHeights,
    info: RotaryInfo,
    sets: FaceSets,
    tol: f64,
    /// The X range.
    x0: f64,
    x1: f64,
    diags: std::cell::RefCell<Vec<Diagnostic>>,
}

type Out<'w> = Result<RotOut<'w>, Vec<Diagnostic>>;

impl<'a> Cx<'a> {
    fn new(input: &'a StrategyInput<'a>) -> Result<Cx<'a>, CamError> {
        let tp = input.toolpath;
        let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
        let r0 = resolve(&tp.params, input.tool, input.material);
        let g = input.geometry;
        let geo = &r0.geometry;
        let tol = r0.passes.machining_tolerance.max(1e-4);
        let excluded = faces(g, &geo.excluded_faces, &[], "geometry.excluded_faces")
            .map_err(|d| fail(vec![d]))?;
        let all: Vec<Sel> = g
            .bodies
            .iter()
            .filter(|b| matches!(b.geom, BodyGeom::Brep(_)))
            .map(|b| Sel::Body(b.id.clone()))
            .collect();
        let drive = if geo.drive_faces.is_empty() {
            faces(g, &all, &geo.excluded_faces, "geometry.drive_faces")
        } else {
            faces(
                g,
                &geo.drive_faces,
                &geo.excluded_faces,
                "geometry.drive_faces",
            )
        }
        .map_err(|d| fail(vec![d]))?;
        let check = match &geo.check_faces {
            None => None,
            Some(c) => Some(
                faces(g, c, &geo.excluded_faces, "geometry.check_faces")
                    .map_err(|d| fail(vec![d]))?,
            ),
        };
        let ids = |v: &[(&fluut_topo::BrepBody, u32, String)]| -> BTreeSet<String> {
            v.iter().map(|x| x.2.clone()).collect()
        };
        let sets = FaceSets {
            drive: if geo.drive_faces.is_empty() {
                BTreeSet::new()
            } else {
                ids(&drive)
            },
            check: check.as_deref().map(ids),
            excluded: ids(&excluded),
        };
        // `selection`: radii and X extent of the drive faces (D15b §1.3).
        let mut sel: Option<(f64, f64)> = None;
        let mut xs: Option<(f64, f64)> = None;
        for (b, f, _) in &drive {
            if let Some((rlo, rhi, xlo, xhi)) = face_extent(b, *f, tol) {
                sel = Some(sel.map_or((rlo, rhi), |(a, c)| (a.min(rlo), c.max(rhi))));
                xs = Some(xs.map_or((xlo, xhi), |(a, c)| (a.min(xlo), c.max(xhi))));
            }
        }
        let prep = prepare(input, sel).map_err(|e| match e {
            CamError::Invalid(d) => fail(d),
            e => e,
        })?;
        let mut diags = prep.warnings;
        // Rapids between cuts stay over the material, those down to a cut
        // stop above it (#177).
        let (mut raised, safety) = (Raised::default(), prep.params.linking.safety_distance);
        let mut heights = prep.heights;
        let material = Some(material_top(input));
        heights.retract = raised.over(heights.retract, material, safety);
        raised.report(prep.heights.retract, "radius", &mut diags);
        heights.feed = Raised::default().over(heights.feed, material, safety);
        let Some(info) = input.rotary else {
            diags.push(Diagnostic::error(
                "cam.rotary.setup",
                "rotary types need the frame of a rotary Setup",
            ));
            return Err(fail(diags));
        };
        if info.machine_axis.is_none() {
            diags.push(
                Diagnostic::error(
                    "param.rotary.machine_axis",
                    "the Setup's machine has no rotary axis",
                )
                .at("type"),
            );
            return Err(fail(diags));
        }
        let env = XEnv {
            stock: info.stock_x,
            model: if geo.drive_faces.is_empty() {
                info.model_x
            } else {
                xs.unwrap_or(info.model_x)
            },
        };
        let (xa, xb) = prep
            .params
            .geometry
            .x_range
            .clone()
            .expect("rotary types have an X range");
        let (x0, x1) = (env.resolve(&xa), env.resolve(&xb));
        if x1 <= x0 {
            diags.push(
                Diagnostic::error(
                    "param.geometry.x_range.order",
                    format!("x_end {x1} must be beyond x_start {x0}"),
                )
                .at("geometry.x_end"),
            );
            return Err(fail(diags));
        }
        if x0 < info.stock_x.0 - 1e-9 || x1 > info.stock_x.1 + 1e-9 {
            diags.push(
                Diagnostic::warning(
                    "param.geometry.x_range.stock",
                    format!(
                        "the X range {x0} to {x1} goes beyond the stock ends {} and {}",
                        info.stock_x.0, info.stock_x.1
                    ),
                )
                .at("geometry.x_start"),
            );
        }
        let mut h = heights;
        h.bottom = h.bottom.max(0.0);
        Ok(Cx {
            input,
            p: prep.params,
            h,
            info,
            sets,
            tol,
            x0,
            x1,
            diags: std::cell::RefCell::new(diags),
        })
    }

    fn warn(&self, code: &str, msg: &str) {
        let mut d = self.diags.borrow_mut();
        if !d.iter().any(|x| x.code == code) {
            d.push(Diagnostic::warning(code, msg));
        }
    }

    fn cutter(&self) -> Result<Cutter, Vec<Diagnostic>> {
        let t = self.input.tool;
        Cutter::new(t.diameter, t.corner_radius()).ok_or_else(|| {
            vec![Diagnostic::error(
                "cam.rotary.tool",
                "the tool shape has no radial drop",
            )]
        })
    }

    /// The radial queries of `t`, one step of `steps` per angle.
    fn radial<'t>(&'t self, t: &'t Turned, steps: &Steps) -> Result<Radial<'t>, Vec<Diagnostic>> {
        let (cutter, stl) = (self.cutter()?, self.p.passes.stock_to_leave);
        Radial::with_steps(t, &self.sets, cutter, stl, Some(steps))
            .map(|q| q.with_base(self.input.geometry))
            .map_err(|e| {
                vec![match e {
                    QueryError::Cutter => Diagnostic::error(
                        "cam.rotary.tool",
                        "stock to leave is too negative for the tool",
                    ),
                    QueryError::Blind(b) => b.diagnostic(),
                }]
            })
    }

    /// The bodies turned to `angles`, one step of `steps` per angle.
    fn turned(&self, angles: Vec<f64>, steps: &Steps) -> Result<Turned, Vec<Diagnostic>> {
        Turned::with_steps(self.input.geometry, angles, Some(steps))
            .map_err(|m| vec![Diagnostic::error("cam.rotary.geometry", m)])
    }

    /// The passes, with moves between the cuts that go low over `ground`.
    fn out<'w>(&self, ground: Option<&'w Ground>) -> RotOut<'w> {
        RotOut::new(
            self.tol,
            RLinks {
                clearance: self.h.clearance,
                retract: self.h.retract,
                feed: self.h.feed,
                lift: self.p.linking.retract,
                safety: self.p.linking.safety_distance.max(0.0),
            },
        )
        .low_over(ground.and_then(Ground::over))
    }

    /// What shows that the tool is free between two places (#185).
    fn between(&self, q: &Radial, levels: u32) -> Between {
        Between::new(
            *q.query(0).cutter(),
            self.p.passes.stock_to_leave,
            self.h.bottom,
            SAFE * self.tol,
            OFF * self.tol,
            levels,
        )
    }

    /// Each span `(a, b)` as chords that keep to the tolerance
    /// ([`Between::ways`]). The spans are worked by the grid
    /// step they lie in, in parallel, one step of `steps` each: the queries
    /// at the fine angles of a grid step are built once for all its spans
    /// (on every turn of a spiral, every ring) and dropped after it (#33).
    /// `q` must be on the grid of `q.len()` equal angles from 0.
    fn refine_spans(&self, q: &Radial, spans: &[(Place, Place)], steps: &Steps) -> Vec<Vec<Way>> {
        let n = q.len();
        let mut by_step: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, (a, b)) in spans.iter().enumerate() {
            let mid = (0.5 * (a.a + b.a)).rem_euclid(360.0) / 360.0 * n as f64;
            by_step[(mid.floor() as usize).min(n - 1)].push(i);
        }
        let (between, reach) = (self.between(q, TURN_LEVELS), q.reach());
        let parts: Vec<Vec<(usize, Vec<Way>)>> = by_step
            .par_iter()
            .map(|ids| {
                let mut fine = q.fine(Some(steps));
                let part = ids
                    .iter()
                    .map(|&i| {
                        steps.check();
                        let (a, b) = spans[i];
                        let far = around(&reach, &between, a.x, b.x);
                        (i, between.ways(&mut fine, a, b, far))
                    })
                    .collect();
                steps.tick();
                part
            })
            .collect();
        let mut out = vec![Vec::new(); spans.len()];
        for (i, v) in parts.into_iter().flatten() {
            out[i] = v;
        }
        out
    }

    /// The path from `start` along the refined spans `parts`. With `ends`,
    /// the ends of the spans stay points of the path.
    fn path(&self, start: Place, parts: &[Vec<Way>], ends: bool) -> Vec<RPos> {
        let keep: Vec<bool> = parts
            .iter()
            .flat_map(|p| (1..=p.len()).map(move |i| ends && i == p.len()))
            .collect();
        let knots = lay(start, &parts.concat(), |i| keep[i]);
        thin(&knots, THIN * self.tol)
            .into_iter()
            .map(|p| RPos::new(p.x, p.r, p.a))
            .collect()
    }

    /// `param.rotary.limits` (and, for one-sense types, the unwind rule)
    /// for A from `lo` to `hi` degrees. The limits are the machine's, so
    /// they hold for A as the program writes it.
    fn check_limits(&self, lo: f64, hi: f64) -> Result<(), Vec<Diagnostic>> {
        let Some(axis) = self.info.machine_axis else {
            return Ok(());
        };
        // `0.0 - x`: 0, not -0, in the message.
        let (lo, hi) = if axis.reversed {
            (0.0 - hi, 0.0 - lo)
        } else {
            (lo, hi)
        };
        if axis.continuous {
            return Ok(());
        }
        if let Some((a, b)) = axis.limits_deg
            && (lo < a - 1e-9 || hi > b + 1e-9)
        {
            return Err(vec![
                Diagnostic::error(
                    "param.rotary.limits",
                    format!("A moves from {lo}° to {hi}°, beyond the axis limits {a}° to {b}°"),
                )
                .at("type"),
            ]);
        }
        Ok(())
    }

    fn layout(&self, a: f64, b: f64, s: f64) -> Vec<f64> {
        match self.p.passes.pass_layout {
            PassLayout::Even => layout_even(a, b, s),
            PassLayout::FixedFromEdge => layout_fixed(a, b, s),
        }
    }

    /// Stepover from a scallop height on a flat (D15b §6, OQ-05).
    fn scallop_step(&self, h: f64) -> f64 {
        let r = self.input.tool.corner_radius();
        2.0 * (h * (2.0 * r - h)).max(0.0).sqrt()
    }

    fn done(self, out: Result<Vec<Pass>, Vec<Diagnostic>>) -> Result<Generated, CamError> {
        let tp = self.input.toolpath;
        let mut diags = self.diags.into_inner();
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                diags.extend(e);
                return Err(CamError::Invalid(tag(diags, tp)));
            }
        };
        let result = ToolpathResult::new(out).map_err(CamError::Path)?;
        Ok(Generated {
            result,
            diagnostics: tag(diags, tp),
        })
    }
}

/// The radius of the part where the tool is on its way from `x0` to `x1`.
fn around(reach: &Reach, b: &Between, x0: f64, x1: f64) -> f64 {
    let r = b.radius() + (x1 - x0).abs();
    reach.within(x0.min(x1) - r, x0.max(x1) + r)
}

/// A turn's worth of samples at `x` on grid angles, in the sense `dir`
/// (+1 or −1), from grid angle `k0`: `(k, A in degrees from a0)`.
fn ring_angles(n: usize, k0: usize, dir: f64, a0: f64) -> Vec<(usize, f64)> {
    (0..=n)
        .map(|i| {
            let k = if dir > 0.0 {
                (k0 + i) % n
            } else {
                (k0 + n - i % n) % n
            };
            (k, a0 + dir * 360.0 * i as f64 / n as f64)
        })
        .collect()
}

fn around_a<'w>(cx: &Cx, ground: Option<&'w Ground>) -> Out<'w> {
    let t = cx.p.rotary_around_a().cloned().expect("rotary_around_a");
    let s = match (t.stepover_x, t.scallop_height) {
        (_, Some(h)) => cx.scallop_step(h),
        (Some(s), None) => s,
        (None, None) => return Err(Vec::new()),
    };
    let xs = cx.layout(cx.x0, cx.x1, s);
    let one_sense = t.direction != ParallelDirection::Zigzag;
    if one_sense
        && let Some(axis) = cx.info.machine_axis
        && !axis.continuous
    {
        return Err(vec![
            Diagnostic::error(
                "param.rotary_around_a.direction.unwind",
                "climb and conventional turn A the same way on every ring and need a \
                 continuous axis; use zigzag",
            )
            .at("passes.direction"),
        ]);
    }
    let n = grid_count(cx.h.top, cx.tol);
    // Steps: the turned bodies and their queries, the rings' samples, and
    // their refinement by grid step.
    let steps = cx.input.steps((3 * n + xs.len()) as u64);
    let turned = cx.turned((0..n).map(|k| TAU * k as f64 / n as f64).collect(), &steps)?;
    let q = cx.radial(&turned, &steps)?;
    let between = cx.between(&q, X_LEVELS);
    let r_tool = cx.input.tool.radius();
    // Every ring's samples first, then every ring refined at once: each
    // fine angle's query serves all the rings.
    // Per ring: its grid samples `(k, A)` and their CL points.
    type Ring = (Vec<(usize, f64)>, Vec<Place>);
    let mut rings: Vec<Ring> = Vec::with_capacity(xs.len());
    let (mut a_end, mut k_end) = (0.0, 0);
    for (i, &x) in xs.iter().enumerate() {
        let dir = match t.direction {
            ParallelDirection::Climb => 1.0,
            ParallelDirection::Conventional => -1.0,
            ParallelDirection::Zigzag => {
                if i % 2 == 0 {
                    1.0
                } else {
                    -1.0
                }
            }
        };
        let samples = ring_angles(n, k_end, dir, a_end);
        // Helical link: the X step spread over the last tool radius of arc.
        let blend = match (t.ring_link, xs.get(i + 1)) {
            (RingLink::Helical, Some(&nx)) => {
                let span = (r_tool / cx.h.top.max(r_tool)).min(1.0) * 360.0 / TAU;
                Some((nx, span))
            }
            _ => None,
        };
        let a0 = a_end;
        let pts: Vec<Place> = samples
            .par_iter()
            .map(|&(k, a)| {
                let left = 360.0 - (a - a0).abs();
                let xk = match blend {
                    Some((nx, span)) if left < span => x + (nx - x) * (1.0 - left / span),
                    _ => x,
                };
                between.on(q.query(k).drop(xk, 0.0), xk, a)
            })
            .collect();
        // Refinement keeps the ends of a ring.
        a_end = pts[pts.len() - 1].a;
        k_end = samples[samples.len() - 1].0;
        rings.push((samples, pts));
        steps.tick();
    }
    let spans: Vec<(Place, Place)> = rings
        .iter()
        .flat_map(|(_, p)| p.windows(2).map(|w| (w[0], w[1])))
        .collect();
    let refined = cx.refine_spans(&q, &spans, &steps);
    let mut refined = &refined[..];
    let mut out = cx.out(ground);
    let (mut a_lo, mut a_hi) = (0.0f64, 0.0f64);
    for (i, ((samples, ring), &x)) in rings.iter().zip(&xs).enumerate() {
        let (part, rest) = refined.split_at(ring.len() - 1);
        refined = rest;
        let pts = cx.path(ring[0], part, true);
        match out.cur() {
            Some(c) if i > 0 && t.ring_link == RingLink::Step => {
                // Stay down: up if the next ring starts higher, along X at
                // this A, then down (D15b §6.3).
                let k = samples[0].0;
                let way = between.along(q.query(k), c.x, x, LINK_OVER * cx.tol);
                let lift = way.max(c.r).max(pts[0].r);
                out.link_down(RPos { r: lift, ..c });
                out.link_down(RPos { x, r: lift, a: c.a });
                out.link_down(pts[0]);
            }
            Some(_) if i > 0 => out.link_down(pts[0]),
            _ => out.approach(pts[0]),
        }
        out.cut(&pts);
        let last = pts[pts.len() - 1];
        a_lo = a_lo.min(last.a).min(pts[0].a);
        a_hi = a_hi.max(last.a).max(pts[0].a);
    }
    if !one_sense {
        cx.check_limits(a_lo, a_hi)?;
    }
    Ok(out)
}

fn along_x<'w>(cx: &Cx, ground: Option<&'w Ground>) -> Out<'w> {
    let t = cx.p.rotary_along_x().cloned().expect("rotary_along_x");
    let r_max = cx.h.top.max(1e-6);
    let preset = cx
        .input
        .tool
        .preset(cx.input.material)
        .and_then(|p| p.stepover);
    let step_deg = match (t.stepover_deg, t.scallop_height) {
        (_, Some(h)) => (cx.scallop_step(h) / r_max).to_degrees(),
        (Some(d), None) => d,
        (None, None) => match preset {
            Some(s) => (s / r_max).to_degrees(),
            None => return Err(Vec::new()),
        },
    };
    let (a0, a1) = (t.a_start_deg, t.a_end_deg);
    let angles: Vec<f64> = if a1 - a0 >= 360.0 - 1e-9 {
        let n = (360.0 / step_deg - 1e-9).ceil().max(1.0) as usize;
        (0..n).map(|k| a0 + 360.0 * k as f64 / n as f64).collect()
    } else {
        cx.layout(a0, a1, step_deg)
    };
    cx.check_limits(
        angles.iter().copied().fold(f64::INFINITY, f64::min),
        angles.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    )?;
    // Steps: the turned bodies and their queries, then the lines.
    let steps = cx.input.steps(3 * angles.len() as u64);
    let turned = cx.turned(angles.iter().map(|a| a.to_radians()).collect(), &steps)?;
    let q = cx.radial(&turned, &steps)?;
    let mut out = cx.out(ground);
    let dx = (0.5 * cx.input.tool.radius()).max(10.0 * cx.tol);
    let between = cx.between(&q, X_LEVELS);
    for (i, &a) in angles.iter().enumerate() {
        let forward = match t.direction {
            ParallelDirection::Climb => true,
            ParallelDirection::Conventional => false,
            ParallelDirection::Zigzag => i % 2 == 0,
        };
        let mut pts = sample_line(cx, &between, &q, i, a, dx);
        steps.tick();
        if !forward {
            pts.reverse();
        }
        out.approach(pts[0]);
        out.cut(&pts);
    }
    Ok(out)
}

/// The path along X at grid angle `k` (A = `a`), from places `dx` apart.
fn sample_line(cx: &Cx, by: &Between, q: &Radial, k: usize, a: f64, dx: f64) -> Vec<RPos> {
    let n = ((cx.x1 - cx.x0) / dx).ceil().max(1.0) as usize;
    let q = q.query(k);
    let places: Vec<Place> = (0..=n)
        .map(|i| {
            let x = if i == n {
                cx.x1
            } else {
                cx.x0 + (cx.x1 - cx.x0) * i as f64 / n as f64
            };
            by.on(q.drop(x, 0.0), x, a)
        })
        .collect();
    let mut look = Fixed(q);
    // Without a turn the part's radius does not matter.
    let ways: Vec<Vec<Way>> = places
        .windows(2)
        .map(|w| by.ways(&mut look, w[0], w[1], 0.0))
        .collect();
    cx.path(places[0], &ways, false)
}

fn spiral<'w>(cx: &Cx, _: Option<&'w Ground>) -> Out<'w> {
    let t = cx.p.rotary_spiral().cloned().expect("rotary_spiral");
    let adv = match (t.advance, t.scallop_height) {
        (_, Some(h)) => cx.scallop_step(h),
        (Some(s), None) => s,
        (None, None) => return Err(Vec::new()),
    };
    let len = cx.x1 - cx.x0;
    let turns = (len / adv - 1e-9).ceil().max(1.0) as usize;
    let n = grid_count(cx.h.top, cx.tol);
    let dir = if t.direction == CutDirection::Climb {
        1.0
    } else {
        -1.0
    };
    let total = 360.0 * turns as f64;
    if dir > 0.0 {
        cx.check_limits(0.0, total)?;
    } else {
        cx.check_limits(-total, 0.0)?;
    }
    // Steps: the turned bodies and their queries, the samples turn by
    // turn, and their refinement by grid step.
    let steps = cx.input.steps((3 * n + turns) as u64);
    let turned = cx.turned((0..n).map(|k| TAU * k as f64 / n as f64).collect(), &steps)?;
    let q = cx.radial(&turned, &steps)?;
    let (xs, xe) = if t.from_end {
        (cx.x1, cx.x0)
    } else {
        (cx.x0, cx.x1)
    };
    let m = n * turns;
    let between = cx.between(&q, TURN_LEVELS);
    let sample = |i: usize| {
        let f = i as f64 / m as f64;
        let x = if i == m { xe } else { xs + (xe - xs) * f };
        let k = if dir > 0.0 { i % n } else { (n - i % n) % n };
        between.on(q.query(k).drop(x, 0.0), x, dir * total * f)
    };
    let mut pts: Vec<Place> = Vec::with_capacity(m + 1);
    for j in 0..turns {
        let last = if j + 1 == turns { m + 1 } else { (j + 1) * n };
        pts.par_extend((j * n..last).into_par_iter().map(sample));
        steps.tick();
    }
    let spans: Vec<(Place, Place)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
    let pts = cx.path(pts[0], &cx.refine_spans(&q, &spans, &steps), true);
    let mut out = cx.out(None);
    out.approach(pts[0]);
    out.cut(&pts);
    Ok(out)
}

fn rough<'w>(cx: &Cx, ground: Option<&'w Ground>) -> Out<'w> {
    let t = cx.p.rotary_rough().cloned().expect("rotary_rough");
    let (Some(step), Some(sx)) = (t.radial_step_down, t.stepover_x) else {
        return Err(Vec::new());
    };
    let stl = cx.p.passes.stock_to_leave;
    let top = cx.h.top;
    let bottom = cx.h.bottom;
    // Layers: even radii plus coaxial cylinders (D15b §6.1).
    let mut radii = levels(top, bottom, Some(step), None);
    for b in &cx.input.geometry.bodies {
        let BodyGeom::Brep(body) = &b.geom else {
            continue;
        };
        for f in &body.faces {
            if let Surface::Cylinder { frame, r } = &body.surfaces[f.surface as usize] {
                let ax = frame.z.get();
                let o = frame.origin;
                let coaxial = ax.x().abs() > 1.0 - 1e-9 && libm::hypot(o.y(), o.z()) < 1e-6;
                let rr = r + stl;
                if coaxial && f.same_sense && rr > bottom + 1e-9 && rr < top - 1e-9 {
                    radii.push(rr);
                }
            }
        }
    }
    radii.sort_by(|a, b| b.total_cmp(a));
    radii.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let xs = cx.layout(cx.x0, cx.x1, sx);
    let n = grid_count(cx.info.stock_radius.max(top), cx.tol);
    // Steps: the turned bodies and their queries, the drop table by X
    // position, and the layers.
    let steps = cx.input.steps((3 * n + xs.len() + radii.len()) as u64);
    let turned = cx.turned((0..n).map(|k| TAU * k as f64 / n as f64).collect(), &steps)?;
    let q = cx.radial(&turned, &steps)?;
    // Drops do not depend on the layer: one table per X position.
    let between = cx.between(&q, TURN_LEVELS);
    let step = 360.0 / n as f64;
    let table: Vec<Vec<Place>> = xs
        .par_iter()
        .map(|&x| {
            let at = |k| between.on(q.query(k).drop(x, 0.0), x, k as f64 * step);
            let row = (0..n).map(at).collect();
            steps.tick();
            row
        })
        .collect();
    // From each angle to the next, per X position: the radius from which
    // the tool may turn there. What it is between two layers is the same.
    let reach = q.reach();
    let matters = |lo: f64, hi: f64| radii.iter().any(|&r| r >= lo - 1e-9 && r < hi - 1e-9);
    let turns: Vec<Vec<f64>> = (0..n)
        .into_par_iter()
        .map(|k| {
            let mut fine = q.fine(Some(&steps));
            let row = table
                .iter()
                .map(|row| {
                    let (a, b) = (row[k], row[(k + 1) % n]);
                    let b = Place { a: a.a + step, ..b };
                    let far = around(&reach, &between, a.x, a.x);
                    between.level(&mut fine, a, b, far, &matters)
                })
                .collect();
            steps.tick();
            row
        })
        .collect();
    let mut stock = match (cx.p.geometry.rest_previous, cx.input.in_process) {
        (true, Some(s)) => s.clone(),
        _ => LayeredStock::cylindrical(cx.info.stock_radius, cx.info.stock_x.0, cx.info.stock_x.1),
    };
    let r_tool = cx.input.tool.radius();
    let w = (r_tool - cx.tol).max(0.0);
    let ramp = cx.p.linking.ramp;
    let mut out = cx.out(ground);
    // Zigzag never needs more than a turn to either side. With one sense A
    // winds up, where the axis lets it (as `rotary_around_a` does).
    let sense = match t.direction {
        ParallelDirection::Climb => Some(1.0),
        ParallelDirection::Conventional => Some(-1.0),
        ParallelDirection::Zigzag => None,
    };
    let axis = cx.info.machine_axis;
    let allowed = |lo: f64, hi: f64| match axis {
        Some(a) if !a.continuous && a.limits_deg.is_some() => cx.check_limits(lo, hi).is_ok(),
        _ => lo >= -360.0 && hi <= 360.0,
    };
    let mut prev_r = top;
    let mut a_lo = 0.0f64;
    let mut a_hi = 0.0f64;
    for &r in &radii {
        let material = stock.above(r);
        let mut cuts = Vec::new();
        let mut swept = Vec::new();
        for (xi, &x) in xs.iter().enumerate() {
            steps.check();
            let has = material_at(&material, x, w, n);
            let cut: Vec<bool> = (0..n)
                .map(|k| has[k] && table[xi][k].r <= r + 1e-9)
                .collect();
            let join: Vec<bool> = turns.iter().map(|t| t[xi] <= r + 1e-9).collect();
            for (k0, len) in runs(&cut, &join) {
                let from = k0 as f64 * step;
                let span = if len == n { 360.0 } else { len as f64 * step };
                if span <= 0.0 {
                    continue;
                }
                for (lo, hi) in wrap(from.to_radians(), (from + span).to_radians()) {
                    swept.push(Region2::rect(x - w, lo, x + w, hi));
                }
                cuts.push(Cut { xi, from, span });
            }
        }
        let rules = Rules {
            xs: &xs,
            radius: r,
            width: 2.0 * r_tool,
            sense,
            winds: sense.is_some() && axis.is_some_and(|a| a.continuous && !a.unwind),
            allowed: &allowed,
        };
        let at = out.cur().map_or((cx.x0, 0.0), |c| (c.x, c.a));
        for Made { cut, a0, a1 } in order(&cuts, &rules, at) {
            steps.check();
            let x = xs[cuts[cut].xi];
            let start = RPos::new(x, r, a0);
            // A helical ramp descends from the layer above while A turns
            // (D15b §6.1), when the sweep is long enough for it.
            let mut cut_from = start;
            let descent = prev_r - r;
            if ramp.kind == RampKind::Helix && descent > 1e-9 {
                let tan = libm::tan(ramp.angle_deg.to_radians().clamp(1e-3, 1.5));
                let turn = (descent / tan / r.max(1e-6)).to_degrees();
                if turn < cuts[cut].span {
                    out.approach(RPos { r: prev_r, ..start });
                    cut_from = RPos::new(x, r, a0 + (a1 - a0).signum() * turn);
                    out.ramp(cut_from);
                } else {
                    cx.warn(
                        "cam.linking.ramp_fallback",
                        "the helix does not fit in a sweep; the tool plunges there",
                    );
                    out.approach(start);
                }
            } else {
                out.approach(start);
            }
            out.cut(&[cut_from, RPos::new(x, r, a1)]);
            a_lo = a_lo.min(a0.min(a1));
            a_hi = a_hi.max(a0.max(a1));
        }
        stock.remove_swept(r, &union_all(swept));
        prev_r = r;
        steps.tick();
    }
    cx.check_limits(a_lo, a_hi)?;
    Ok(out)
}

/// For each grid angle, whether the stock strip [x − w, x + w] holds
/// material at that angle.
fn material_at(m: &Region2, x: f64, w: f64, n: usize) -> Vec<bool> {
    let mut has = vec![false; n];
    if m.is_empty() {
        return has;
    }
    for xs in [x - 0.9 * w, x, x + 0.9 * w] {
        for (t0, t1) in m.clip_line(Point2::new(xs, 0.0), Vec2::new(0.0, 1.0)) {
            for (k, h) in has.iter_mut().enumerate() {
                let th = TAU * k as f64 / n as f64;
                if th >= t0 - 1e-9 && th <= t1 + 1e-9 {
                    *h = true;
                }
            }
        }
    }
    // A point exactly on the seam counts on both sides.
    if m.contains(Point2::new(x, TAU)) != Inside::Out {
        has[0] = true;
    }
    has
}

/// Runs around the circle of angles in `v`, each joined to the next by
/// `join` (from its first angle to the one after): `(first index, steps)`. A
/// run that goes through index 0 is one run; a closed one has `n` steps.
fn runs(v: &[bool], join: &[bool]) -> Vec<(usize, usize)> {
    let n = v.len();
    let on = |k: usize| v[k % n] && v[(k + 1) % n] && join[k % n];
    let Some(gap) = (0..n).position(|k| !on(k)) else {
        return vec![(0, n)];
    };
    let mut out = Vec::new();
    let mut i = gap + 1;
    while i <= gap + n {
        let first = i;
        while on(i) {
            i += 1;
        }
        if v[first % n] {
            out.push((first % n, i - first));
        }
        i += 1;
    }
    out
}
