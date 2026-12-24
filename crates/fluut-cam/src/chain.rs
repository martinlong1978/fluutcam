// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drive chains: selected curves projected along the tool axis onto the XY
//! plane of W and joined end to end (D15 §2.3.1).

use crate::copies::{NEAR, Use, distinct, same_way};
use crate::drive::nest;
use crate::path2::{Path2, seg_closest, seg_reversed};
use crate::region::{Inside, Loop2, Region2, Seg2};
use crate::strategy::places;
use cavalier_contours::polyline::{PlineSegIntr, PlineVertex, pline_seg_intr};
use fluut_geom::{Curve3, FitSeg, Interval, Point2, Point3, UnitVec3, fit_points};
use fluut_model::Diagnostic;
use std::f64::consts::PI;

/// One projected curve: segments in XY and the Z range of the 3-D curve.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub segs: Vec<Seg2>,
    pub z: Interval,
}

/// Curves joined end to end.
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub path: Path2,
    /// Z range of the source curves (the `selection` height reference).
    pub z: Interval,
}

fn xy(p: Point3) -> Point2 {
    Point2::new(p.x(), p.y())
}

/// Projects `c` over `range` onto XY. Lines stay lines; circles about the
/// Z axis become arcs; anything else is fitted with lines and arcs within
/// `tol`.
pub fn project_curve(c: &Curve3, range: Interval, tol: f64) -> Piece {
    let pts = c.tessellate(range, tol.max(1e-4));
    let z = pts.iter().fold(
        Interval {
            lo: f64::INFINITY,
            hi: f64::NEG_INFINITY,
        },
        |acc, (_, p)| Interval {
            lo: acc.lo.min(p.z()),
            hi: acc.hi.max(p.z()),
        },
    );
    let mut segs = Vec::new();
    match c {
        Curve3::Line { .. } => segs.push(Seg2 {
            a: xy(c.eval(range.lo)),
            b: xy(c.eval(range.hi)),
            bulge: 0.0,
        }),
        Curve3::Circle { frame, .. } if frame.z.get().z().abs() > 1.0 - 1e-12 => {
            let sign = frame.z.get().z().signum();
            let span = range.hi - range.lo;
            let n = ((span / PI) - 1e-12).ceil().max(1.0) as usize;
            let mut prev = xy(c.eval(range.lo));
            for k in 1..=n {
                let t = if k == n {
                    range.hi
                } else {
                    range.lo + span * k as f64 / n as f64
                };
                let p = xy(c.eval(t));
                segs.push(Seg2 {
                    a: prev,
                    b: p,
                    bulge: libm::tan(sign * span / n as f64 / 4.0),
                });
                prev = p;
            }
        }
        _ => {
            let flat: Vec<Point3> = pts
                .iter()
                .map(|(_, p)| Point3::new(p.x(), p.y(), 0.0))
                .collect();
            segs = fitted_piece(&flat, tol);
        }
    }
    segs.retain(|s| s.a.distance(s.b) > 1e-12);
    Piece { segs, z }
}

/// Lines and arcs within `tol` of the line through `flat`, points at Z 0,
/// joined end to end.
pub(crate) fn fitted_piece(flat: &[Point3], tol: f64) -> Vec<Seg2> {
    let mut segs = Vec::new();
    for f in fit_points(flat, tol) {
        segs.push(match f {
            FitSeg::Line { a, b } => Seg2 {
                a: xy(a),
                b: xy(b),
                bulge: 0.0,
            },
            FitSeg::Arc {
                a,
                b,
                normal,
                sweep,
                ..
            } => Seg2 {
                a: xy(a),
                b: xy(b),
                bulge: libm::tan(normal.get().z().signum() * sweep / 4.0),
            },
        });
    }
    for i in 1..segs.len() {
        segs[i].a = segs[i - 1].b;
    }
    segs
}

fn reversed(segs: &[Seg2]) -> Vec<Seg2> {
    segs.iter().rev().map(seg_reversed).collect()
}

/// Joins pieces whose ends meet within `tol`, in selection order: each
/// chain grows at its end, then at its start, by the piece with the nearest
/// end. Joints are snapped so the
/// chain is continuous bitwise; a chain whose ends meet is closed.
///
/// A drawing may have a piece twice. A chain does not go back along a copy of
/// the piece it ends with, so that an outline of which every line is there
/// twice gives the outline twice and not many lines forth and back.
pub fn chain_pieces(pieces: Vec<Piece>, tol: f64) -> Vec<Chain> {
    chain(pieces, tol, true)
}

/// [`chain_pieces`] for the edges of a body, which has none twice: two in
/// the same place are the two sides of something thin.
pub(crate) fn chain_loops(pieces: Vec<Piece>, tol: f64) -> Vec<Chain> {
    chain(pieces, tol, false)
}

fn chain(pieces: Vec<Piece>, tol: f64, copies: bool) -> Vec<Chain> {
    let mut pieces: Vec<Option<Piece>> = pieces
        .into_iter()
        .filter(|p| !p.segs.is_empty())
        .map(Some)
        .collect();
    let mut out = Vec::new();
    for i in 0..pieces.len() {
        let Some(first) = pieces[i].take() else {
            continue;
        };
        let mut segs = first.segs;
        let mut z = first.z;
        // The pieces at the start and at the end of the chain.
        let mut outer = [segs.clone(), segs.clone()];
        loop {
            let end = segs[segs.len() - 1].b;
            let start = segs[0].a;
            // The nearest piece end within `tol` of the chain's end or start;
            // the chain closes instead when its own ends are nearer. Taking
            // the first end within `tol` instead can pass over a piece
            // shorter than `tol` and leave it over (#43).
            let close = if segs.len() > 1 {
                end.distance(start)
            } else {
                f64::INFINITY
            };
            let Some((k, reverse, at_end)) =
                nearest(&pieces, end, start, tol, close, &|k, at_end| {
                    copies
                        && pieces[k]
                            .as_ref()
                            .is_some_and(|p| same_way(&outer[usize::from(at_end)], &p.segs, tol))
                })
            else {
                break;
            };
            let Some(p) = pieces[k].take() else {
                break;
            };
            z = Interval {
                lo: z.lo.min(p.z.lo),
                hi: z.hi.max(p.z.hi),
            };
            let mut s = if reverse { reversed(&p.segs) } else { p.segs };
            outer[usize::from(at_end)].clone_from(&s);
            if at_end {
                s[0].a = end;
                segs.extend(s);
            } else {
                let n = s.len();
                s[n - 1].b = start;
                s.extend(segs);
                segs = s;
            }
        }
        let n = segs.len();
        let closed = segs[n - 1].b.distance(segs[0].a) <= tol && (n > 1 || segs[0].bulge != 0.0);
        if closed {
            segs[n - 1].b = segs[0].a;
        }
        out.push(Chain {
            path: Path2 { segs, closed },
            z,
        });
    }
    out
}

/// The piece end nearest to a chain's `end` or `start`, within `tol` and
/// nearer than `close` (the gap between the chain's own ends): the piece's
/// index, whether it is to be reversed, and
/// whether it goes on at the chain's end. A piece goes on at the end from
/// its start, at the start up to its end. Ends closer than [`SAME`] count
/// as equally near, so that the first found wins as it did before nearest
/// ends were sought. Pieces that are a `copy` of the one they would go on
/// from are passed over.
fn nearest(
    pieces: &[Option<Piece>],
    end: Point2,
    start: Point2,
    tol: f64,
    close: f64,
    copy: &dyn Fn(usize, bool) -> bool,
) -> Option<(usize, bool, bool)> {
    let mut best: Option<(usize, bool, bool, f64)> = None;
    for (k, slot) in pieces.iter().enumerate() {
        let Some(p) = slot else { continue };
        let (ps, pe) = (p.segs[0].a, p.segs[p.segs.len() - 1].b);
        for (d, reverse, at_end) in [
            (ps.distance(end), false, true),
            (pe.distance(end), true, true),
            (pe.distance(start), false, false),
            (ps.distance(start), true, false),
        ] {
            if d <= tol
                && d < close - SAME
                && best.is_none_or(|(.., bd)| d < bd - SAME)
                && !copy(k, at_end)
            {
                best = Some((k, reverse, at_end, d));
            }
        }
        if best.is_some_and(|(.., bd)| bd <= SAME) {
            break;
        }
    }
    best.map(|(k, reverse, at_end, _)| (k, reverse, at_end))
}

/// Piece ends this close are the same point for [`nearest`], mm.
const SAME: f64 = 1e-9;

impl Chain {
    /// The end of the chain, at the top of its curves: where one that should
    /// close does not.
    pub fn stop(&self) -> Point3 {
        let p = self.path.end();
        Point3::new(p.x(), p.y(), self.z.hi)
    }

    /// The chain as a loop, counter-clockwise. Closed chains only.
    pub fn ccw_loop(&self) -> Loop2 {
        let l = self.path.to_loop();
        if l.is_ccw() { l } else { l.reversed() }
    }

    /// Whether the chain is closed but not wider than `tol` on average, and
    /// not just small.
    fn is_flat(&self, tol: f64) -> bool {
        let length = self.path.length();
        self.path.closed
            && length > 20.0 * tol
            && 2.0 * self.path.to_loop().area().abs() <= tol * length
    }

    /// Whether two non-adjacent segments meet.
    pub fn self_intersects(&self) -> bool {
        let s = &self.path.segs;
        let n = s.len();
        let v = |p: Point2, b: f64| PlineVertex::new(p.x(), p.y(), b);
        for i in 0..n {
            for j in i + 1..n {
                let adjacent = j == i + 1 || (self.path.closed && i == 0 && j == n - 1);
                let r = pline_seg_intr(
                    v(s[i].a, s[i].bulge),
                    v(s[i].b, 0.0),
                    v(s[j].a, s[j].bulge),
                    v(s[j].b, 0.0),
                    1e-9,
                );
                let meets = match r {
                    PlineSegIntr::NoIntersect => false,
                    PlineSegIntr::TangentIntersect { point: p }
                    | PlineSegIntr::OneIntersect { point: p } => {
                        !adjacent || !is_shared(&s[i], &s[j], Point2::new(p.x, p.y))
                    }
                    PlineSegIntr::TwoIntersects { point1, point2 } => {
                        !adjacent
                            || !is_shared(&s[i], &s[j], Point2::new(point1.x, point1.y))
                            || !is_shared(&s[i], &s[j], Point2::new(point2.x, point2.y))
                    }
                    _ => true,
                };
                if meets {
                    return true;
                }
            }
        }
        false
    }
}

/// An error when closed chains cross each other, with the places (#159). Then
/// it is not clear which side of them is the shape. Loops that are apart, one
/// inside the other, or touch are fine, and so are those that cross by less
/// than `tol`: curves are followed within it.
///
/// So are two that are nearly the same, but no copies of each other
/// ([`crate::copies`]), and a closed chain that only goes forth and back along itself, as lines
/// that are there twice can: it has no inside.
pub fn crossing(chains: &[Chain], tol: f64) -> Option<Diagnostic> {
    let flat: Vec<Point3> = (chains.iter())
        .filter(|c| c.is_flat(tol))
        .map(Chain::stop)
        .collect();
    if !flat.is_empty() {
        return Some(Diagnostic::error(
            "cam.geometry.chain_self_intersects",
            format!(
                "a chain intersects itself: it only goes forth and back, so it has no inside, \
                 about {}. Curves that are there twice can do this",
                places(&flat)
            ),
        ));
    }
    let loops: Vec<(&Chain, Region2)> = (chains.iter())
        .filter(|c| c.path.closed)
        .map(|c| {
            let loops = vec![c.ccw_loop()];
            (c, Region2 { loops })
        })
        .collect();
    let mut at = Vec::new();
    for (i, (a, ra)) in loops.iter().enumerate() {
        for (b, rb) in &loops[..i] {
            let ((a0, a1), (b0, b1)) = (ra.bbox(), rb.bbox());
            if a0.x() > b1.x() || b0.x() > a1.x() || a0.y() > b1.y() || b0.y() > a1.y() {
                continue;
            }
            if let Some(p) = cross_at(&a.path, &b.path, rb, tol) {
                at.push(Point3::new(p.x(), p.y(), a.z.hi));
            }
        }
    }
    if at.is_empty() {
        let d = distinct(chains.to_vec(), tol, Use::Nest);
        if d.near.is_empty() {
            return touching(&d.chains, tol);
        }
        // Counted as one inside the other they would turn an island in them
        // into a part of the pocket (#207).
        return Some(Diagnostic::error(
            "cam.geometry.chains_near",
            format!(
                "two closed curves are nearly the same, no more than {NEAR} mm apart, so it \
                 is not clear what is inside: about {}. Delete one of the two in the drawing, \
                 or pick only one",
                places(&d.near)
            ),
        ));
    }
    Some(Diagnostic::error(
        "cam.geometry.chains_cross",
        format!(
            "two closed curves cross each other, so it is not clear what is inside: about {}",
            places(&at)
        ),
    ))
}

/// An error if an island touches the outline around it or another island. The
/// offsets of such a region can leave the island out, so the tool would cut it
/// (#162). Outlines beside each other may touch.
fn touching(chains: &[Chain], tol: f64) -> Option<Diagnostic> {
    let closed: Vec<(&Chain, Loop2)> = (chains.iter())
        .filter(|c| c.path.closed)
        .map(|c| (c, c.ccw_loop()))
        .collect();
    let mut at = Vec::new();
    let mut islands: Option<Vec<bool>> = None;
    for (i, (a, _)) in closed.iter().enumerate() {
        for (j, (b, _)) in closed[..i].iter().enumerate() {
            let Some(p) = touch_at(&a.path, &b.path, tol) else {
                continue;
            };
            let islands = islands.get_or_insert_with(|| {
                let r = nest(closed.iter().map(|(_, l)| l.clone()).collect());
                r.loops.iter().map(|l| !l.is_ccw()).collect()
            });
            if islands[i] || islands[j] {
                at.push(Point3::new(p.x(), p.y(), a.z.hi));
            }
        }
    }
    (!at.is_empty()).then(|| {
        Diagnostic::error(
            "cam.geometry.chains_touch",
            format!(
                "an island touches the outline around it or another island: about {}. The tool \
                 could cut it away. Draw the two as one closed curve, or move them apart",
                places(&at)
            ),
        )
    })
}

/// Where paths `a` and `b` are no more than `tol` apart.
fn touch_at(a: &Path2, b: &Path2, tol: f64) -> Option<Point2> {
    let near = |s: &Seg2, t: &Seg2| {
        // An arc of half a turn or less stands off its chord by no more than
        // half of it, a longer one by its bulge times that.
        let size = |s: &Seg2| 0.5 * s.a.distance(s.b) * (1.0 + s.bulge.abs());
        let mid = |s: &Seg2| s.a + (s.b - s.a) * 0.5;
        if mid(s).distance(mid(t)) > size(s) + size(t) + tol {
            return None;
        }
        // From a point to the closest one of the other and back, until it
        // stays. Several starts, as arcs can come close in two places.
        (0..=8).find_map(|k| {
            let mut p = s.point_at(f64::from(k) / 8.0);
            for _ in 0..64 {
                let q = t.point_at(seg_closest(t, p));
                if p.distance(q) <= tol {
                    return Some(p);
                }
                let next = s.point_at(seg_closest(s, q));
                if next.distance(p) < 1e-9 {
                    break;
                }
                p = next;
            }
            None
        })
    };
    (a.segs.iter()).find_map(|s| b.segs.iter().find_map(|t| near(s, t)))
}

/// Where loop `a` goes from one side of loop `b`, which bounds `inside`, to
/// the other, further than `tol` from it on both.
fn cross_at(a: &Path2, b: &Path2, inside: &Region2, tol: f64) -> Option<Point2> {
    let v = |p: Point2, b: f64| PlineVertex::new(p.x(), p.y(), b);
    // Where the loops meet, as lengths along `a`.
    let mut hits = vec![0.0];
    let mut from = 0.0;
    for s in &a.segs {
        for t in &b.segs {
            let mut hit = |x: f64, y: f64| {
                let one = Path2::open(vec![*s]);
                hits.push(from + one.closest(Point2::new(x, y)).0);
            };
            match pline_seg_intr(
                v(s.a, s.bulge),
                v(s.b, 0.0),
                v(t.a, t.bulge),
                v(t.b, 0.0),
                1e-9,
            ) {
                PlineSegIntr::NoIntersect => {}
                PlineSegIntr::TangentIntersect { point } | PlineSegIntr::OneIntersect { point } => {
                    hit(point.x, point.y);
                }
                PlineSegIntr::TwoIntersects { point1, point2 }
                | PlineSegIntr::OverlappingLines { point1, point2 }
                | PlineSegIntr::OverlappingArcs { point1, point2 } => {
                    hit(point1.x, point1.y);
                    hit(point2.x, point2.y);
                }
            }
        }
        from += s.length();
    }
    hits.push(from);
    hits.sort_by(f64::total_cmp);
    // Between two of them `a` stays on one side.
    let mut before: Option<bool> = None;
    for w in hits.windows(2) {
        let side = [0.25, 0.5, 0.75].iter().find_map(|k| {
            let p = a.at(w[0] + (w[1] - w[0]) * k).0;
            (inside.boundary_distance(p) > tol).then(|| inside.contains(p) == Inside::In)
        });
        let Some(side) = side else { continue };
        if before.is_some_and(|b| b != side) {
            return Some(a.at(w[0]).0);
        }
        before = Some(side);
    }
    None
}

/// Whether `p` is the joint of adjacent segments `a` and `b`.
fn is_shared(a: &Seg2, b: &Seg2, p: Point2) -> bool {
    let near = |q: Point2| q.distance(p) <= 1e-7;
    (near(a.b) && near(b.a)) || (near(a.a) && near(b.b))
}

/// Tool axis of W.
pub const Z: UnitVec3 = UnitVec3::Z;

#[cfg(test)]
mod tests {
    use super::*;
    use fluut_geom::{Frame, Vec3};

    fn line(a: [f64; 3], b: [f64; 3]) -> (Curve3, Interval) {
        let pa = Point3::new(a[0], a[1], a[2]);
        let pb = Point3::new(b[0], b[1], b[2]);
        let d = pb - pa;
        let c = Curve3::line(pa, UnitVec3::new(d).unwrap());
        (
            c,
            Interval {
                lo: 0.0,
                hi: d.length(),
            },
        )
    }

    fn pieces(cs: &[(Curve3, Interval)]) -> Vec<Piece> {
        cs.iter()
            .map(|(c, r)| project_curve(c, *r, 0.001))
            .collect()
    }

    #[test]
    fn out_of_order_and_reversed_curves_close() {
        let cs = [
            line([0.0, 0.0, 5.0], [10.0, 0.0, 5.0]),
            line([0.0, 10.0, 5.0], [10.0, 10.0, 5.0]),
            line([0.0, 0.0, 5.0], [0.0, 10.0, 5.0]),
            line([10.0, 0.0, 5.0], [10.0, 10.0, 5.0]),
        ];
        let ch = chain_pieces(pieces(&cs), 1e-6);
        assert_eq!(ch.len(), 1);
        assert!(ch[0].path.closed);
        assert_eq!(ch[0].path.segs.len(), 4);
        assert_eq!(ch[0].z, Interval { lo: 5.0, hi: 5.0 });
        assert!((ch[0].ccw_loop().area() - 100.0).abs() < 1e-12);
        assert!(!ch[0].self_intersects());
    }

    #[test]
    fn short_piece_joins_its_nearest_neighbours() {
        // A sliver face leaves a piece shorter than the join distance
        // between two long ones (#43). The long piece before it ends within
        // the join distance of both its start and the next long piece: the
        // nearest end is taken, so the short piece is not left over.
        let cs = [
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.008, 0.0, 0.0], [10.008, 10.0, 0.0]),
            line([10.0, 0.0, 0.0], [10.008, 0.0, 0.0]),
            line([10.008, 10.0, 0.0], [0.0, 10.0, 0.0]),
            line([0.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
        ];
        // Started from any piece: one started after the short piece must
        // not close over it.
        for k in 0..cs.len() {
            let mut ps = pieces(&cs);
            ps.rotate_left(k);
            let ch = chain_pieces(ps, 0.01);
            assert_eq!(ch.len(), 1, "start {k}: {ch:?}");
            assert!(ch[0].path.closed);
            assert_eq!(ch[0].path.segs.len(), 5);
        }
    }

    #[test]
    fn open_chain_and_gap() {
        let cs = [
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [10.0, 10.0, -2.0]),
            line([20.0, 0.0, 0.0], [30.0, 0.0, 0.0]),
        ];
        let ch = chain_pieces(pieces(&cs), 1e-6);
        assert_eq!(ch.len(), 2);
        assert!(!ch[0].path.closed);
        assert_eq!(ch[0].z, Interval { lo: -2.0, hi: 0.0 });
    }

    #[test]
    fn circles_about_z_become_arcs() {
        let f = Frame::new(
            Point3::new(1.0, 2.0, 3.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, 0.0),
        )
        .unwrap();
        let c = Curve3::circle(f, 4.0).unwrap();
        let p = project_curve(
            &c,
            Interval {
                lo: 0.0,
                hi: std::f64::consts::TAU,
            },
            0.001,
        );
        assert_eq!(p.segs.len(), 2);
        let ch = chain_pieces(vec![p], 1e-6);
        assert!(ch[0].path.closed);
        // Clockwise seen from +Z: the frame's axis points down.
        assert!(ch[0].path.to_loop().area() < 0.0);
        assert!((ch[0].ccw_loop().area() - 16.0 * PI).abs() < 1e-9);
    }

    fn closed(r: Region2) -> Chain {
        Chain {
            path: Path2::from_loop(&r.loops[0]),
            z: Interval { lo: 0.0, hi: 0.0 },
        }
    }

    #[test]
    fn loops_that_cross_are_told_from_those_that_touch() {
        let rect = |x0, y0, x1, y1| closed(Region2::rect(x0, y0, x1, y1));
        let circle = |x, y, r| closed(Region2::circle(x, y, r));
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let found = |b: Chain| {
            let both = [
                crossing(&[a.clone(), b.clone()], 0.005),
                crossing(&[b, a.clone()], 0.005),
            ];
            let code = both.map(|d| d.map(|d| d.code));
            assert_eq!(code[0], code[1]);
            code[0]
                .as_deref()
                .map(|c| c.replace("cam.geometry.chains_", ""))
        };
        for (what, b, want) in [
            ("over a side", rect(5.0, 5.0, 15.0, 15.0), Some("cross")),
            ("along two sides", rect(5.0, 0.0, 15.0, 10.0), Some("cross")),
            ("right across", rect(4.0, -5.0, 6.0, 15.0), Some("cross")),
            ("a circle", circle(10.0, 5.0, 3.0), Some("cross")),
            ("over a corner", circle(10.0, 10.0, 3.0), Some("cross")),
            ("apart", rect(20.0, 0.0, 30.0, 10.0), None),
            ("inside", rect(2.0, 2.0, 8.0, 8.0), None),
            ("a side in common", rect(10.0, 0.0, 20.0, 10.0), None),
            (
                "inside, along sides",
                rect(0.0, 0.0, 5.0, 10.0),
                Some("touch"),
            ),
            ("touches from inside", circle(5.0, 5.0, 5.0), Some("touch")),
            ("touches from outside", circle(15.0, 5.0, 5.0), None),
            ("twice the same", a.clone(), None),
            ("within the tolerance", rect(9.999, 2.0, 20.0, 8.0), None),
        ] {
            assert_eq!(found(b).as_deref(), want, "{what}");
        }
        let d = crossing(&[a.clone(), rect(5.0, 5.0, 15.0, 15.0)], 0.005).unwrap();
        assert!(
            d.message.contains("(10.000, 5.000") || d.message.contains("(5.000, 10.000"),
            "{}",
            d.message
        );
    }

    #[test]
    fn figure_eight_self_intersects() {
        let cs = [
            line([0.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
            line([10.0, 10.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
            line([0.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
        ];
        let ch = chain_pieces(pieces(&cs), 1e-6);
        assert!(ch[0].path.closed);
        assert!(ch[0].self_intersects());
    }
}
