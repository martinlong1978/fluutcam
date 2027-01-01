// SPDX-License-Identifier: MIT OR Apache-2.0

//! Holes of `drill` and `bore` (D09 §2.8, §3.1, D15b §1.5–§1.6): from
//! cylindrical drive faces, full drive circles, or every cylinder whose
//! diameter passes the `hole_diameter` filter.
//!
//! A round face is a hole only if the faces of its cylinder go round by more
//! than half a turn (#184), and only if the tool gets to it from above: what
//! is over it, or stands in it, is part of the model (#173).

use crate::chain::chain_pieces;
use crate::cutter::Cutter;
use crate::cutter::trim::Trim;
use crate::drive::{curve_pieces, faces};
use crate::geometry::{BodyGeom, SetupGeometry, face_z_range};
use crate::leads::drop_spacing;
use crate::strategy::places;
use crate::surface::SurfaceQuery;
use fluut_geom::{Interval, Point2, Point3, Surface};
use fluut_model::resolve::GeometryGroup;
use fluut_model::{Diagnostic, Sel};
use fluut_topo::BrepBody;
use std::f64::consts::{PI, TAU};

/// Below this, a direction component counts as zero.
const ANGLE: f64 = 1e-9;

/// One cylinder (or a full drive circle) in W.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Cyl {
    pub centre: Point2,
    pub radius: f64,
    /// Z range of the face; for a circle, its Z.
    pub lo: f64,
    pub hi: f64,
    /// The material is inside the cylinder (a boss), not outside (a hole).
    pub boss: bool,
    /// The tip of a coaxial cone face whose top meets the bottom of the
    /// cylinder (a drilled hole bottom).
    pub cone_tip: Option<f64>,
    /// From a drive circle: the heights set its depth.
    pub circle: bool,
    /// From a circle of a drawing, not of the part: it may be drilled into
    /// solid material on purpose.
    pub drawn: bool,
}

/// How much more than half a turn the faces of a hole go round, radians.
const OVER_HALF: f64 = 0.01;

/// Cylinders of the selection, in selection order, with the half faces of
/// one cylinder merged. `kind` names the type in diagnostic codes. Faces
/// whose axis is not parallel to Z give `cam.<kind>.axis` (in `skipped`
/// for `drill`, an error for `bore`); curves that are not full circles give
/// `cam.<kind>.not_circle`, and a face that is a round corner, not a hole or a
/// boss, `cam.<kind>.corner`. The diameter range leaves corners out.
#[derive(Debug, Default)]
pub struct Found {
    pub cyls: Vec<Cyl>,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}

/// Whether the holes are picked by hand, and not by the diameter range.
pub fn by_hand(geo: &GeometryGroup) -> bool {
    !(geo.drive_faces.is_empty() && geo.drive_curves.is_empty())
}

pub fn find(
    g: &SetupGeometry,
    geo: &GeometryGroup,
    kind: &str,
    tol: f64,
    axis_is_error: bool,
) -> Result<Found, Diagnostic> {
    let mut out = Found::default();
    let axis = |id: &str| {
        let d = Diagnostic::warning(
            &format!("cam.{kind}.axis"),
            format!("the cylinder `{id}` is not parallel to the tool axis"),
        );
        if axis_is_error {
            Diagnostic::error(&d.code, d.message)
        } else {
            d
        }
    };
    let push = |c: Cyl, v: &mut Vec<Cyl>| {
        // The face may join two that were apart until now.
        let mut c = c;
        let mut at = None;
        let mut i = 0;
        while i < v.len() {
            if !same(&v[i], &c, tol) {
                i += 1;
                continue;
            }
            let o = v[i];
            c = Cyl {
                lo: o.lo.min(c.lo),
                hi: o.hi.max(c.hi),
                cone_tip: o.cone_tip.or(c.cone_tip),
                ..o
            };
            if at.is_none() {
                at = Some(i);
                i += 1;
            } else {
                v.remove(i);
            }
        }
        match at {
            Some(i) => v[i] = c,
            None => v.push(c),
        }
    };
    let chord = tol / 4.0;
    if !by_hand(geo) {
        if let Some((lo, hi)) = geo.hole_diameter {
            for b in &g.bodies {
                let BodyGeom::Brep(body) = &b.geom else {
                    continue;
                };
                // A face not parallel to Z is not a hole of this Setup.
                let rounds = rounds(body, chord);
                for r in &rounds {
                    let c = r.cyl;
                    let d = 2.0 * c.radius;
                    if !c.boss
                        && lo.is_none_or(|m| d >= m - 1e-12)
                        && hi.is_none_or(|m| d <= m + 1e-12)
                        && turn(&rounds, &c, tol) > PI + OVER_HALF
                    {
                        push(c, &mut out.cyls);
                    }
                }
            }
        }
        return Ok(out);
    }
    // The round faces of the body that the last pick was of.
    let mut known: Option<(*const BrepBody, Vec<Round>)> = None;
    let mut corners = Vec::new();
    for (body, f, id) in faces(
        g,
        &geo.drive_faces,
        &geo.excluded_faces,
        "geometry.drive_faces",
    )? {
        match cylinder(body, f, chord) {
            None => {
                return Err(Diagnostic::error(
                    "param.geometry.drive_faces.kind",
                    format!("face `{id}` is not cylindrical"),
                )
                .at("geometry.drive_faces"));
            }
            Some(None) => {
                let d = axis(&id);
                if axis_is_error {
                    out.errors.push(d);
                } else {
                    out.warnings.push(d);
                }
            }
            Some(Some(c)) => {
                if known.as_ref().is_none_or(|k| !std::ptr::eq(k.0, body)) {
                    known = Some((body, rounds(body, chord)));
                }
                let round = known.as_ref().map_or(TAU, |k| turn(&k.1, &c, tol));
                if round > PI + OVER_HALF {
                    push(c, &mut out.cyls);
                } else {
                    corners.push(Point3::new(c.centre.x(), c.centre.y(), c.hi));
                }
            }
        }
    }
    if !corners.is_empty() {
        out.errors.push(
            Diagnostic::error(
                &format!("cam.{kind}.corner"),
                format!(
                    "a picked round face goes round by half a turn or less, so it is a corner \
                     and not a hole: about {}",
                    places(&corners)
                ),
            )
            .at("geometry.drive_faces"),
        );
    }
    let join = g.tol_model().max(1e-5);
    let on_part = part_curves(g, &geo.drive_curves, chord)?;
    let pieces = curve_pieces(g, &geo.drive_curves, chord, "geometry.drive_curves")?;
    for ch in chain_pieces(pieces, join) {
        let arcs: Vec<_> = ch.path.segs.iter().map(|s| s.arc()).collect();
        let first = arcs.first().copied().flatten();
        let circle = ch.path.closed
            && first.is_some_and(|a0| {
                arcs.iter().all(|a| {
                    a.is_some_and(|a| {
                        a.centre.distance(a0.centre) <= tol && (a.radius - a0.radius).abs() <= tol
                    })
                })
            });
        match (circle, first) {
            (true, Some(a)) => out.cyls.push(Cyl {
                centre: a.centre,
                radius: a.radius,
                lo: ch.z.lo,
                hi: ch.z.hi,
                boss: false,
                cone_tip: None,
                circle: true,
                drawn: !on_part.iter().any(|(p, z)| {
                    ch.path.closest(*p).1 <= join && z.lo <= ch.z.hi && z.hi >= ch.z.lo
                }),
            }),
            _ => out.errors.push(Diagnostic::error(
                &format!("cam.{kind}.not_circle"),
                "a drive curve is not a full circle",
            )),
        }
    }
    Ok(out)
}

/// Whether two faces are of one hole or boss: the same cylinder, and no gap
/// between them.
fn same(a: &Cyl, b: &Cyl, tol: f64) -> bool {
    !a.circle
        && !b.circle
        && a.boss == b.boss
        && a.centre.distance(b.centre) <= tol
        && (a.radius - b.radius).abs() <= tol
        && a.lo <= b.hi + tol
        && b.lo <= a.hi + tol
}

/// A point of each selected curve that is of the part, not of a drawing, and
/// the curve's Z range.
fn part_curves(
    g: &SetupGeometry,
    sels: &[Sel],
    chord: f64,
) -> Result<Vec<(Point2, Interval)>, Diagnostic> {
    let of_part: Vec<Sel> = (sels.iter())
        .filter(|s| match s {
            Sel::Face(_) => true,
            Sel::Edge(id) => matches!(g.edge(id), Some(crate::geometry::EdgeRef::Brep(..))),
            Sel::Body(id) => g
                .body(id)
                .is_some_and(|b| matches!(b.geom, BodyGeom::Brep(_))),
            Sel::Vertex(_) | Sel::Artwork(_) => false,
        })
        .cloned()
        .collect();
    let pieces = curve_pieces(g, &of_part, chord, "geometry.drive_curves")?;
    Ok((pieces.iter())
        .filter_map(|p| Some((p.segs.first()?.point_at(0.5), p.z)))
        .collect())
}

/// A round face parallel to Z.
#[derive(Copy, Clone, Debug)]
struct Round {
    cyl: Cyl,
    /// Where it starts about the axis, seen from above, and how far it goes
    /// on counter-clockwise, radians.
    from: f64,
    sweep: f64,
}

/// Every cylindrical face of `b` whose axis is parallel to Z.
fn rounds(b: &BrepBody, chord: f64) -> Vec<Round> {
    (0..b.faces.len() as u32)
        .filter_map(|f| {
            let cyl = cylinder(b, f, chord)??;
            let s = &b.surfaces[b.faces[f as usize].surface as usize];
            let whole = Round {
                cyl,
                from: 0.0,
                sweep: TAU,
            };
            let Ok(trim) = Trim::build(b, f, chord.max(1e-4)) else {
                return Some(whole);
            };
            let u = trim.uv_box().u;
            let sweep = u.hi - u.lo;
            if sweep >= TAU {
                return Some(whole);
            }
            let at = |u: f64| {
                let p = s.eval(u, 0.0);
                (p.x() - cyl.centre.x(), p.y() - cyl.centre.y())
            };
            // `u` may run clockwise, seen from above.
            let (p, q) = (at(u.lo), at(u.lo + 0.1));
            let (x, y) = if p.0 * q.1 - p.1 * q.0 > 0.0 {
                p
            } else {
                at(u.hi)
            };
            Some(Round {
                cyl,
                from: libm::atan2(y, x),
                sweep,
            })
        })
        .collect()
}

/// How far the faces `all` of the cylinder that `c` is a face of go round
/// together, radians.
fn turn(all: &[Round], c: &Cyl, tol: f64) -> f64 {
    let mut whole = *c;
    let mut own: Vec<bool> = vec![false; all.len()];
    loop {
        let mut more = false;
        for (r, own) in all.iter().zip(&mut own) {
            if !*own && same(&whole, &r.cyl, tol) {
                whole.lo = whole.lo.min(r.cyl.lo);
                whole.hi = whole.hi.max(r.cyl.hi);
                *own = true;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    // The arcs in one turn from 0, cut where they pass it.
    let mut arcs: Vec<(f64, f64)> = Vec::new();
    for (r, _) in all.iter().zip(&own).filter(|(_, own)| **own) {
        let a = r.from.rem_euclid(TAU);
        let b = a + r.sweep;
        arcs.push((a, b.min(TAU)));
        if b > TAU {
            arcs.push((0.0, b - TAU));
        }
    }
    arcs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut sum, mut end) = (0.0, 0.0);
    for (a, b) in arcs {
        sum += (b - f64::max(a, end)).max(0.0);
        end = f64::max(end, b);
    }
    sum
}

/// The cylinder of face `f`: `None` if the face is not cylindrical,
/// `Some(None)` if its axis is not parallel to Z.
fn cylinder(b: &BrepBody, f: u32, chord: f64) -> Option<Option<Cyl>> {
    let face = &b.faces[f as usize];
    let Surface::Cylinder { frame, r } = &b.surfaces[face.surface as usize] else {
        return None;
    };
    let z = frame.z.get();
    if z.x().abs() > ANGLE || z.y().abs() > ANGLE {
        return Some(None);
    }
    let zr = face_z_range(b, f, chord);
    let centre = Point2::new(frame.origin.x(), frame.origin.y());
    // The surface normal points away from the axis; a face whose normal
    // points to the axis has its material outside: a hole.
    let boss = face.same_sense;
    let cone_tip = if boss {
        None
    } else {
        cone_below(b, centre, zr.lo, chord)
    };
    Some(Some(Cyl {
        centre,
        radius: *r,
        lo: zr.lo,
        hi: zr.hi,
        boss,
        cone_tip,
        circle: false,
        drawn: false,
    }))
}

/// The apex Z of a cone face on the axis through `c` whose top is at `z`.
fn cone_below(b: &BrepBody, c: Point2, z: f64, chord: f64) -> Option<f64> {
    let tol = b.tol_model.max(1e-6) * 10.0;
    for (i, face) in b.faces.iter().enumerate() {
        let Surface::Cone {
            frame,
            r,
            semi_angle,
        } = &b.surfaces[face.surface as usize]
        else {
            continue;
        };
        let ax = frame.z.get();
        if ax.x().abs() > ANGLE || ax.y().abs() > ANGLE {
            continue;
        }
        let o = frame.origin;
        if Point2::new(o.x(), o.y()).distance(c) > tol {
            continue;
        }
        let zr = face_z_range(b, i as u32, chord);
        if (zr.hi - z).abs() > tol {
            continue;
        }
        let t = libm::tan(*semi_angle);
        if t.abs() < ANGLE {
            continue;
        }
        // Apex at v = −r / tan α along the frame axis.
        return Some(o.z() - r / t * ax.z());
    }
    None
}

/// A hole for `drill`: a coaxial stack of cylinders (D15b §3.1).
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Stack {
    pub centre: Point2,
    pub top: f64,
    /// Bottom of the deepest cylinder at least the tool diameter wide.
    pub bottom: f64,
    pub diameter: f64,
    pub cone_tip: Option<f64>,
    pub circle: bool,
    /// [`Cyl::drawn`].
    pub drawn: bool,
}

/// What of the part a tool meets on its way down into a hole.
#[derive(Debug)]
pub struct Access<'a> {
    q: Option<SurfaceQuery<'a>>,
    tol: f64,
    /// How much narrower than the hole the tool is taken, so that the wall
    /// is not in its way.
    slack: f64,
}

impl<'a> Access<'a> {
    pub fn new(g: &'a SetupGeometry, tol: f64) -> Access<'a> {
        Access {
            q: Cutter::flat(1.0).and_then(|c| SurfaceQuery::of_seen(g, c)),
            tol,
            slack: (2.0 * tol).max(10.0 * g.tol_model()),
        }
    }

    /// The highest point of the part above `low` within `r` of `c`.
    pub fn above(&self, c: Point2, r: f64, low: f64) -> Option<Point3> {
        let flat = Cutter::flat(2.0 * (r - self.slack).max(0.25 * r))?;
        let floor = low + self.slack;
        let z = (self.q.as_ref()?).top_with(&flat, c.x(), c.y(), floor)?;
        (z > floor).then(|| Point3::new(c.x(), c.y(), z))
    }

    /// As [`Access::above`], under a tool of radius `r` that goes round `c`
    /// at the distance `round`; the point is the place of the tool.
    pub fn above_ring(&self, c: Point2, round: f64, r: f64, low: f64) -> Option<Point3> {
        let n = (TAU * round / drop_spacing(r, self.tol)).ceil().max(8.0) as usize;
        (0..n)
            .filter_map(|k| {
                let (s, t) = libm::sincos(TAU * k as f64 / n as f64);
                self.above(Point2::new(c.x() + round * t, c.y() + round * s), r, low)
            })
            .max_by(|a, b| a.z().total_cmp(&b.z()))
    }
}

/// The message for holes of `kind` that the tool cannot get into from above,
/// at the places `at` where the part is in its way: an error for those picked
/// by hand, and for those of the diameter range, which are left out, a
/// warning.
pub fn blocked(kind: &str, at: &[Point3], by_hand: bool) -> Diagnostic {
    let why = "closed or narrower above, or something stands in it";
    if by_hand {
        Diagnostic::error(
            &format!("cam.{kind}.blocked"),
            format!(
                "the part is in the way of the tool in a picked hole, at {}: the hole is {why}. \
                 Machine it from its open side, or leave it out",
                places(at)
            ),
        )
        .at("geometry")
    } else {
        Diagnostic::warning(
            &format!("cam.{kind}.left_out"),
            format!(
                "a hole of the diameter range is left out, since the part is in the way of the \
                 tool at {}: the hole is {why}",
                places(at)
            ),
        )
    }
}

/// Groups hole cylinders into coaxial stacks, in order of first
/// appearance. Bosses are left out.
pub fn stacks(cyls: &[Cyl], tool_diameter: f64, tol: f64) -> Vec<Stack> {
    grouped(cyls, tol)
        .iter()
        .map(|g| stack(g, tool_diameter, tol))
        .collect()
}

/// As [`stacks`], with the holes that the tool gets into from above, down to
/// `low` of each, and the places where the part is in its way. With `split`
/// the open upper part of a hole that is closed further down is kept.
pub fn open_stacks(
    cyls: &[Cyl],
    tool_diameter: f64,
    tol: f64,
    access: &Access,
    split: bool,
    low: impl Fn(&Stack) -> f64,
) -> (Vec<Stack>, Vec<Point3>) {
    let (mut open, mut closed) = (Vec::new(), Vec::new());
    for mut g in grouped(cyls, tol) {
        let mut told = false;
        loop {
            let s = stack(&g, tool_diameter, tol);
            let r = 0.5 * tool_diameter.min(s.diameter);
            let hit = if s.drawn {
                None
            } else {
                access.above(s.centre, r, low(&s))
            };
            let Some(p) = hit else {
                open.push(s);
                break;
            };
            if !told {
                closed.push(p);
                told = true;
            }
            let before = g.len();
            g.retain(|c| c.lo >= p.z() - tol);
            let fits = g.iter().any(|c| 2.0 * c.radius >= tool_diameter - tol);
            if !split || !fits || g.len() == before {
                break;
            }
        }
    }
    (open, closed)
}

fn grouped(cyls: &[Cyl], tol: f64) -> Vec<Vec<Cyl>> {
    let mut groups: Vec<Vec<Cyl>> = Vec::new();
    for c in cyls.iter().filter(|c| !c.boss) {
        match groups
            .iter_mut()
            .find(|g| !c.circle && !g[0].circle && g[0].centre.distance(c.centre) <= tol)
        {
            Some(g) => g.push(*c),
            None => groups.push(vec![*c]),
        }
    }
    groups
}

fn stack(g: &[Cyl], tool_diameter: f64, tol: f64) -> Stack {
    let top = g.iter().map(|c| c.hi).fold(f64::NEG_INFINITY, f64::max);
    let wide = g
        .iter()
        .filter(|c| 2.0 * c.radius >= tool_diameter - tol)
        .min_by(|a, b| a.lo.total_cmp(&b.lo));
    let deepest = g
        .iter()
        .min_by(|a, b| a.lo.total_cmp(&b.lo))
        .copied()
        .unwrap_or(g[0]);
    let c = wide.copied().unwrap_or(deepest);
    Stack {
        centre: g[0].centre,
        top,
        bottom: c.lo,
        diameter: 2.0 * c.radius,
        cone_tip: c.cone_tip,
        circle: c.circle,
        drawn: c.drawn,
    }
}

/// Visiting order: nearest neighbour from the point nearest `from`, then
/// 2-opt (D08 §8.1).
pub fn shortest_order(pts: &[Point2], from: Point2) -> Vec<usize> {
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    let mut left: Vec<usize> = (0..n).collect();
    let mut order = Vec::with_capacity(n);
    let mut cur = from;
    while !left.is_empty() {
        let (k, _) = left
            .iter()
            .enumerate()
            .min_by(|a, b| {
                pts[*a.1]
                    .distance(cur)
                    .total_cmp(&pts[*b.1].distance(cur))
                    .then(a.1.cmp(b.1))
            })
            .unwrap_or((0, &0));
        let i = left.remove(k);
        cur = pts[i];
        order.push(i);
    }
    // 2-opt on the open path from `from`.
    let d = |a: Point2, b: Point2| a.distance(b);
    let at = |o: &[usize], k: usize| if k == 0 { from } else { pts[o[k - 1]] };
    let mut improved = true;
    let mut rounds = 0;
    while improved && rounds < 100 {
        improved = false;
        rounds += 1;
        for i in 1..n {
            for j in i + 1..=n {
                // Reverse order[i-1 .. j-1]: edges (i-1, i) and (j-1, j).
                let a = at(&order, i - 1);
                let b = pts[order[i - 1]];
                let c = pts[order[j - 1]];
                let before = d(a, b) + if j < n { d(c, pts[order[j]]) } else { 0.0 };
                let after = d(a, c) + if j < n { d(b, pts[order[j]]) } else { 0.0 };
                if after < before - 1e-9 {
                    order[i - 1..j].reverse();
                    improved = true;
                }
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::synth::Builder;
    use fluut_geom::{Frame, Interval, Point3, UvBox, Vec3};

    #[test]
    fn cone_tip_below_a_hole() {
        // A 118° drill point: semi-angle 59°, radius 2.5 at Z 7.
        let f = Frame::new(
            Point3::new(10.0, 5.0, 7.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
        )
        .unwrap();
        let semi = 59f64.to_radians();
        let depth = 2.5 / libm::tan(semi);
        let mut b = Builder::new("c");
        b.patch(
            Surface::cone(f, 2.5, semi).unwrap(),
            UvBox::new(
                Interval {
                    lo: 0.0,
                    hi: std::f64::consts::TAU,
                },
                Interval {
                    lo: -depth,
                    hi: 0.0,
                },
            ),
        );
        let body = b.build();
        let tip = cone_below(&body, Point2::new(10.0, 5.0), 7.0, 0.01).unwrap();
        assert!((tip - (7.0 - depth)).abs() < 1e-9, "{tip}");
        assert!(cone_below(&body, Point2::new(11.0, 5.0), 7.0, 0.01).is_none());
        assert!(cone_below(&body, Point2::new(10.0, 5.0), 8.0, 0.01).is_none());
    }

    #[test]
    fn counterbore_stack_takes_the_deepest_wide_cylinder() {
        let c = |r: f64, lo: f64, hi: f64| Cyl {
            centre: Point2::new(1.0, 1.0),
            radius: r,
            lo,
            hi,
            boss: false,
            cone_tip: None,
            circle: false,
            drawn: false,
        };
        // Ø10 counterbore over a Ø5 hole, and a Ø3 pilot below.
        let cyls = [c(5.0, 12.0, 15.0), c(2.5, 4.0, 12.0), c(1.5, 0.0, 4.0)];
        let s = stacks(&cyls, 5.0, 1e-6);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].top, s[0].bottom, s[0].diameter), (15.0, 4.0, 5.0));
        let s = stacks(&cyls, 8.0, 1e-6);
        assert_eq!((s[0].bottom, s[0].diameter), (12.0, 10.0));
    }

    #[test]
    fn two_opt_untangles_a_crossing() {
        let pts = [
            Point2::new(0.0, 0.0),
            Point2::new(10.0, 10.0),
            Point2::new(10.0, 0.0),
            Point2::new(0.0, 10.0),
        ];
        let o = shortest_order(&pts, Point2::new(-1.0, 0.0));
        let len: f64 = std::iter::once(Point2::new(-1.0, 0.0))
            .chain(o.iter().map(|&i| pts[i]))
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum();
        assert!((len - 31.0).abs() < 1e-9, "{o:?} {len}");
        assert_eq!(o[0], 0);
    }
}
