// SPDX-License-Identifier: MIT OR Apache-2.0

//! On which side of a picked line the part is (D20 §6): asked of the part
//! itself, in a section just below the line. So one hole that is picked alone
//! has the same answer as in a hundred loops, which counting how the picked
//! loops lie in each other cannot give.
//!
//! The section is looked at close to the line, on both sides and all along:
//! the lines beside it are cut where they cross the outline of the section, and
//! each piece is then wholly in the part or wholly out of it. What is farther
//! off than [`BESIDE`] is not asked about, so a web thinner than the tool has
//! its sides too. Whether the tool has room there is for the gouge checks.

use crate::chain::Chain;
use crate::geometry::{BodyGeom, SetupGeometry};
use crate::monitor::Monitor;
use crate::path2::{Path2, left, seg_closest, unit};
use crate::region::{Inside, Seg2, contains_in, seg_distance};
use crate::section::Sectioner;
use cavalier_contours::polyline::{PlineSegIntr, PlineVertex, pline_seg_intr};
use fluut_geom::{Point2, Point3};
use fluut_model::resolve::Side;

/// How far below the line the section is, mm. Edges that should be level can
/// stand this much off it.
const BELOW: f64 = 0.01;
/// How far from the line the part is looked for, mm. A wall that leans by up
/// to some 78° from upright is within it at [`BELOW`].
const BESIDE: f64 = 0.05;
/// A model tolerance above this is not believed, mm.
const TOL_MOST: f64 = 0.05;
/// More heights to try, in [`BELOW`], where a section does not close.
const AGAIN: [f64; 4] = [1.0, 1.5, 2.0, 3.0];

/// The side of a line, in its own direction, that the part is on.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum PartSide {
    Left,
    Right,
}

impl PartSide {
    /// The side for a tool that keeps out of the part.
    pub fn away(self, path: &Path2) -> Side {
        if !path.closed {
            return match self {
                PartSide::Left => Side::Right,
                PartSide::Right => Side::Left,
            };
        }
        // The inside of a loop is on its left if it goes round to the left.
        if (self == PartSide::Left) == path.to_loop().is_ccw() {
            Side::Outside
        } else {
            Side::Inside
        }
    }
}

/// Why a line has no side.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Unclear {
    /// The part is on both sides: the foot of a wall, a line in a face, or the
    /// edge of a fillet.
    Both,
    /// There is no part below the line.
    Neither,
    /// The part changes from one side to the other.
    Changes,
    /// The line is too small to look beside it.
    Small,
    /// There is no section there.
    NoSection(String),
}

/// A part that can be asked on which side of a line it is.
#[derive(Debug)]
pub(crate) struct AskPart<'a> {
    sectioner: Result<Sectioner<'a>, String>,
    /// Outlines by the height of the line, in the order they were asked for.
    outlines: Vec<(f64, Result<Outline, String>)>,
    below: f64,
    beside: f64,
}

/// The outline of a section, each piece with its box.
type Outline = Vec<(Seg2, [f64; 4])>;

/// Lines at heights this close share a section, mm.
const SAME: f64 = 1e-6;
/// Slack of boxes, mm.
const SLACK: f64 = 1e-6;

/// The box of `s`: its lowest X and Y, and its highest.
fn box_of(s: &Seg2) -> [f64; 4] {
    let ((x0, x1), (y0, y1)) = (s.support_x(), s.support_y());
    [x0, y0, x1, y1]
}

fn apart(a: &[f64; 4], b: &[f64; 4], by: f64) -> bool {
    a[0] > b[2] + by || b[0] > a[2] + by || a[1] > b[3] + by || b[1] > a[3] + by
}

/// A piece of a line with the same answer all along.
struct Stretch {
    at: Point2,
    length: f64,
    left: bool,
    right: bool,
}

impl<'a> AskPart<'a> {
    /// The solids of `g`, or `None` if it has none: a drawing has no part.
    /// `tol` is how far the lines may stand off the edges they are of.
    pub fn new(
        g: &'a SetupGeometry,
        tol: f64,
        monitor: Option<&'a dyn Monitor>,
    ) -> Option<AskPart<'a>> {
        let solid = |b: &BodyGeom| matches!(b, BodyGeom::Brep(b) if !b.faces.is_empty());
        if !g.bodies.iter().any(|b| solid(&b.geom)) {
            return None;
        }
        let model = g.tol_model().min(TOL_MOST);
        Some(AskPart {
            sectioner: Sectioner::watched(g, tol.min(BELOW), monitor),
            outlines: Vec::new(),
            below: BELOW + model,
            beside: BESIDE.max(tol) + model,
        })
    }

    /// The outline of the part just below `z`.
    fn outline(&mut self, z: f64) -> Result<&Outline, Unclear> {
        let i = self.outlines.iter().position(|o| (o.0 - z).abs() <= SAME);
        let i = i.unwrap_or_else(|| {
            let found = self.sectioner.as_ref().map_err(Clone::clone).and_then(|s| {
                let mut first = None;
                for k in AGAIN {
                    match s.section(z - k * self.below) {
                        Ok(s) => return Ok(s.region.segs().map(|s| (s, box_of(&s))).collect()),
                        Err(e) => first = first.or(Some(e)),
                    }
                }
                Err(first.unwrap_or_default())
            });
            self.outlines.push((z, found));
            self.outlines.len() - 1
        });
        (self.outlines[i].1.as_ref()).map_err(|e| Unclear::NoSection(e.clone()))
    }

    /// The side of `chain`, a level line, that the part is on; or why there is
    /// none, and where.
    pub fn of(&mut self, chain: &Chain) -> Result<PartSide, (Unclear, Point3)> {
        let beside = self.beside;
        let at = |p: Point2| Point3::new(p.x(), p.y(), chain.z.hi);
        let outline = (self.outline(chain.z.lo)).map_err(|e| (e, at(chain.path.start())))?;
        let all = stretches(&chain.path, outline, beside);
        let longest = |f: &dyn Fn(&Stretch) -> bool| {
            (all.iter().filter(|s| f(s))).fold(None::<&Stretch>, |best, s| match best {
                Some(b) if b.length >= s.length => Some(b),
                _ => Some(s),
            })
        };
        if let Some(s) = longest(&|s| s.left == s.right) {
            let why = if s.left {
                Unclear::Both
            } else {
                Unclear::Neither
            };
            return Err((why, at(s.at)));
        }
        let length = |left: bool| -> f64 {
            let on = all.iter().filter(|s| s.left == left);
            on.map(|s| s.length).sum()
        };
        let (l, r) = (length(true), length(false));
        match (l > 0.0, r > 0.0) {
            (true, false) => Ok(PartSide::Left),
            (false, true) => Ok(PartSide::Right),
            (false, false) => Err((Unclear::Small, at(chain.path.start()))),
            (true, true) => {
                let less = longest(&|s| s.left == (l < r)).map_or(chain.path.start(), |s| s.at);
                Err((Unclear::Changes, at(less)))
            }
        }
    }
}

/// `s` moved to its left by `d`, to the right if that is below 0. `None` for an
/// arc that has no room on that side.
fn moved(s: &Seg2, d: f64) -> Option<Seg2> {
    match s.arc() {
        None => {
            let n = left(unit(s.b - s.a)) * d;
            Some(Seg2 {
                a: s.a + n,
                b: s.b + n,
                bulge: 0.0,
            })
        }
        Some(g) => {
            // The centre is on the left of an arc that turns left.
            let r = g.radius - d * g.sweep.signum();
            let k = r / g.radius;
            (r > SLACK).then(|| Seg2 {
                a: g.centre + (s.a - g.centre) * k,
                b: g.centre + (s.b - g.centre) * k,
                bulge: s.bulge,
            })
        }
    }
}

/// Where `s` meets `o`, as parameters of `s`.
fn meets(s: &Seg2, o: &Seg2, out: &mut Vec<f64>) {
    let v = |p: Point2, b: f64| PlineVertex::new(p.x(), p.y(), b);
    let found = pline_seg_intr(
        v(s.a, s.bulge),
        v(s.b, 0.0),
        v(o.a, o.bulge),
        v(o.b, 0.0),
        1e-9,
    );
    let mut add = |x: f64, y: f64| out.push(seg_closest(s, Point2::new(x, y)));
    match found {
        PlineSegIntr::NoIntersect => {}
        PlineSegIntr::TangentIntersect { point } | PlineSegIntr::OneIntersect { point } => {
            add(point.x, point.y);
        }
        PlineSegIntr::TwoIntersects { point1, point2 }
        | PlineSegIntr::OverlappingLines { point1, point2 }
        | PlineSegIntr::OverlappingArcs { point1, point2 } => {
            add(point1.x, point1.y);
            add(point2.x, point2.y);
        }
    }
}

/// `path` in pieces along which the part is in the same places `beside` it.
fn stretches(path: &Path2, outline: &Outline, beside: f64) -> Vec<Stretch> {
    let boxes: Vec<[f64; 4]> = path.segs.iter().map(box_of).collect();
    let mut out = Vec::new();
    for (i, s) in path.segs.iter().enumerate() {
        let (Some(l), Some(r)) = (moved(s, beside), moved(s, -beside)) else {
            continue;
        };
        let mut cuts = vec![0.0, 1.0];
        for side in [&l, &r] {
            let near = box_of(side);
            for (o, b) in outline {
                if !apart(&near, b, SLACK) {
                    meets(side, o, &mut cuts);
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        let length = s.length();
        for w in cuts.windows(2) {
            let (long, t) = ((w[1] - w[0]) * length, 0.5 * (w[0] + w[1]));
            // What is left between two crossings in the same place.
            if long < 0.2 * beside && w[1] - w[0] < 1.0 {
                continue;
            }
            let [p, q] = [l.point_at(t), r.point_at(t)];
            // In a corner a place beside this piece is nearer to the next one,
            // and may be on its other side.
            let other = path.segs.iter().zip(&boxes).enumerate().any(|(j, (o, b))| {
                j != i
                    && [p, q].iter().any(|p| {
                        !apart(&[p.x(), p.y(), p.x(), p.y()], b, beside)
                            && seg_distance(o, *p) < 0.9 * beside
                    })
            });
            if !other {
                out.push(Stretch {
                    at: s.point_at(t),
                    length: long,
                    left: is_in(outline, p),
                    right: is_in(outline, q),
                });
            }
        }
    }
    out
}

/// Whether the part is at `p`, its outline included.
fn is_in(outline: &Outline, p: Point2) -> bool {
    let (x, y) = (p.x(), p.y());
    // What the ray to +X does not meet makes no difference.
    let meets = move |b: &[f64; 4]| b[1] <= y + SLACK && b[3] >= y - SLACK && b[2] >= x - SLACK;
    let segs = (outline.iter()).filter(move |(_, b)| meets(b)).map(|o| o.0);
    contains_in(segs, p) != Inside::Out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::Region2;
    use fluut_geom::Interval;

    fn outline(r: &Region2) -> Outline {
        r.segs().map(|s| (s, box_of(&s))).collect()
    }

    fn ask(path: &Path2, part: &Region2) -> Result<PartSide, Unclear> {
        let mut a = AskPart {
            sectioner: Err(String::new()),
            outlines: vec![(0.0, Ok(outline(part)))],
            below: BELOW,
            beside: BESIDE,
        };
        let z = Interval { lo: 0.0, hi: 0.0 };
        let path = path.clone();
        a.of(&Chain { path, z }).map_err(|e| e.0)
    }

    fn ring(r: &Region2) -> Path2 {
        Path2::from_loop(&r.loops[0])
    }

    #[test]
    fn a_loop_has_the_side_away_from_the_part_in_both_directions() {
        let (square, round) = (
            Region2::rect(0.0, 0.0, 10.0, 8.0),
            Region2::circle(5.0, 4.0, 2.0),
        );
        let plate = Region2::rect(-20.0, -20.0, 30.0, 30.0);
        for shape in [&square, &round] {
            let hole = plate.clone().with_hole(shape);
            for path in [ring(shape), ring(shape).reversed()] {
                assert_eq!(ask(&path, shape).unwrap().away(&path), Side::Outside);
                assert_eq!(ask(&path, &hole).unwrap().away(&path), Side::Inside);
                assert_eq!(ask(&path, &plate), Err(Unclear::Both));
                assert_eq!(ask(&path, &Region2::empty()), Err(Unclear::Neither));
            }
        }
    }

    #[test]
    fn a_short_change_along_the_loop_is_seen() {
        // A rib 0.2 mm wide that meets the edge between two places that any
        // spacing of a millimetre would look at.
        let shape = Region2::rect(0.0, 0.0, 10.0, 8.0);
        let rib = Region2::rect(3.4, -5.0, 3.6, 1.0);
        assert_eq!(ask(&ring(&shape), &shape.union(&rib)), Err(Unclear::Both));
        let slot = shape.subtract(&Region2::rect(3.4, -5.0, 3.6, 1.0));
        assert_eq!(ask(&ring(&shape), &slot), Err(Unclear::Neither));
    }

    #[test]
    fn needles_and_corners_do_not_confuse_it() {
        for w in [0.2, 1.0, 4.0] {
            let needle = Region2::polygon(&[(0.0, 0.0), (20.0, -w), (20.0, w)]);
            let path = ring(&needle);
            assert_eq!(ask(&path, &needle).unwrap().away(&path), Side::Outside);
            let plate = Region2::rect(-20.0, -20.0, 30.0, 30.0).with_hole(&needle);
            assert_eq!(ask(&path, &plate).unwrap().away(&path), Side::Inside);
        }
    }

    #[test]
    fn a_part_on_one_side_first_and_then_on_the_other() {
        let line = Path2::open(vec![Seg2 {
            a: Point2::new(0.0, 0.0),
            b: Point2::new(10.0, 0.0),
            bulge: 0.0,
        }]);
        let up = Region2::rect(-1.0, 0.0, 6.0, 5.0);
        assert_eq!(
            ask(&line, &Region2::rect(-1.0, 0.0, 11.0, 5.0)),
            Ok(PartSide::Left)
        );
        assert_eq!(
            ask(&line, &Region2::rect(-1.0, -5.0, 11.0, 0.0)),
            Ok(PartSide::Right)
        );
        let both = up.union(&Region2::rect(6.0, -5.0, 11.0, 0.0));
        assert_eq!(ask(&line, &both), Err(Unclear::Changes));
        assert_eq!(PartSide::Left.away(&line), Side::Right);
        assert_eq!(PartSide::Right.away(&line), Side::Left);
    }
}
