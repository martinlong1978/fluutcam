// SPDX-License-Identifier: MIT OR Apache-2.0

//! Path strings (D19 §3.3): `M x y` moves, `L x y` is a line, `A x y angle`
//! an arc to (x, y) that turns by `angle` degrees (positive
//! counter-clockwise), `Q` and `C` are quadratic and cubic curves with their
//! control points before the end point, and `Z` closes. Numbers are written
//! so that they read back exactly.

use fluut_cam::Seg2;
use fluut_geom::{Point2, Vec2};
use std::f64::consts::PI;
use std::fmt::Write as _;

/// The largest number that a path may hold.
const MAX_NUMBER: f64 = 1e9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cmd {
    Line(Point2),
    /// End point and the angle turned, in degrees.
    Arc(Point2, f64),
    Quad(Point2, Point2),
    Cubic(Point2, Point2, Point2),
}

impl Cmd {
    pub fn end(&self) -> Point2 {
        match *self {
            Cmd::Line(p) | Cmd::Arc(p, _) | Cmd::Quad(_, p) | Cmd::Cubic(_, _, p) => p,
        }
    }

    /// The same with `f` applied to every point. `f` must be a similarity
    /// without mirroring when there are arcs.
    pub fn map(&self, f: impl Fn(Point2) -> Point2) -> Cmd {
        match *self {
            Cmd::Line(p) => Cmd::Line(f(p)),
            Cmd::Arc(p, a) => Cmd::Arc(f(p), a),
            Cmd::Quad(c, p) => Cmd::Quad(f(c), f(p)),
            Cmd::Cubic(a, b, p) => Cmd::Cubic(f(a), f(b), f(p)),
        }
    }

    /// Number of points.
    pub fn points(&self) -> usize {
        match self {
            Cmd::Line(_) | Cmd::Arc(..) => 1,
            Cmd::Quad(..) => 2,
            Cmd::Cubic(..) => 3,
        }
    }
}

/// One stroke or outline.
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub start: Point2,
    pub cmds: Vec<Cmd>,
    pub closed: bool,
}

impl Contour {
    pub fn new(start: Point2) -> Contour {
        Contour {
            start,
            cmds: Vec::new(),
            closed: false,
        }
    }

    pub fn end(&self) -> Point2 {
        self.cmds.last().map_or(self.start, Cmd::end)
    }

    pub fn map(&self, f: impl Fn(Point2) -> Point2 + Copy) -> Contour {
        Contour {
            start: f(self.start),
            cmds: self.cmds.iter().map(|c| c.map(f)).collect(),
            closed: self.closed,
        }
    }

    pub fn points(&self) -> usize {
        1 + self.cmds.iter().map(Cmd::points).sum::<usize>()
    }
}

/// The line or arc from `a` to `b` that turns by `degrees`.
pub fn segment(a: Point2, b: Point2, degrees: f64) -> Seg2 {
    Seg2 {
        a,
        b,
        bulge: libm::tan(degrees * (PI / 720.0)),
    }
}

/// `(min x, min y, max x, max y)` of the curves themselves (not of their
/// control points); `None` when there are none.
pub fn bounds(contours: &[Contour]) -> Option<[f64; 4]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |p: Point2| {
        b = [
            b[0].min(p.x()),
            b[1].min(p.y()),
            b[2].max(p.x()),
            b[3].max(p.y()),
        ];
    };
    for c in contours {
        add(c.start);
        let mut at = c.start;
        for cmd in &c.cmds {
            add(cmd.end());
            match *cmd {
                Cmd::Line(_) => {}
                Cmd::Arc(to, deg) => {
                    if let Some(g) = segment(at, to, deg).arc() {
                        for k in 0..4 {
                            let a = f64::from(k) * (PI / 2.0);
                            if g.contains_angle(a) {
                                add(g.point(a));
                            }
                        }
                    }
                }
                Cmd::Quad(c1, p) => {
                    let pts = [at, c1, p];
                    for t in crate::fit::extrema(&pts) {
                        add(crate::fit::eval(&pts, t));
                    }
                }
                Cmd::Cubic(c1, c2, p) => {
                    let pts = [at, c1, c2, p];
                    for t in crate::fit::extrema(&pts) {
                        add(crate::fit::eval(&pts, t));
                    }
                }
            }
            at = cmd.end();
        }
    }
    (b[0] <= b[2]).then_some(b)
}

/// Writes contours as a path string.
pub fn write_path(contours: &[Contour]) -> String {
    let mut s = String::new();
    let mut put = |op: char, v: &[f64]| {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push(op);
        for x in v {
            // −0 is written as 0.
            let _ = write!(s, " {}", x + 0.0);
        }
    };
    for c in contours {
        put('M', &[c.start.x(), c.start.y()]);
        for cmd in &c.cmds {
            match *cmd {
                Cmd::Line(p) => put('L', &[p.x(), p.y()]),
                Cmd::Arc(p, a) => put('A', &[p.x(), p.y(), a]),
                Cmd::Quad(a, p) => put('Q', &[a.x(), a.y(), p.x(), p.y()]),
                Cmd::Cubic(a, b, p) => put('C', &[a.x(), a.y(), b.x(), b.y(), p.x(), p.y()]),
            }
        }
        if c.closed {
            put('Z', &[]);
        }
    }
    s
}

/// What is wrong in a path string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("a command is expected")]
    Command,
    #[error("a number is missing or cannot be used")]
    Number,
    #[error("the path does not begin with M")]
    NoStart,
    #[error("an arc needs two different points and an angle between -360 and 360, not 0")]
    Arc,
    #[error("the path has too many points")]
    TooLong,
}

/// Reads a path string with at most `max_points` points.
pub fn parse_path(s: &str, max_points: usize) -> Result<Vec<Contour>, PathError> {
    let mut words = s.split_ascii_whitespace();
    let mut out: Vec<Contour> = Vec::new();
    let mut open = false;
    let mut points = 0;
    while let Some(op) = words.next() {
        let mut number = || -> Result<f64, PathError> {
            words
                .next()
                .and_then(|w| w.parse::<f64>().ok())
                .filter(|v| v.is_finite() && v.abs() <= MAX_NUMBER)
                .ok_or(PathError::Number)
        };
        let mut pt = |n: &mut dyn FnMut() -> Result<f64, PathError>| {
            points += 1;
            if points > max_points {
                return Err(PathError::TooLong);
            }
            Ok(Point2::new(n()?, n()?))
        };
        if op == "M" {
            out.push(Contour::new(pt(&mut number)?));
            open = true;
            continue;
        }
        let c = match out.last_mut() {
            Some(c) if open => c,
            _ => return Err(PathError::NoStart),
        };
        let cmd = match op {
            "L" => Cmd::Line(pt(&mut number)?),
            "A" => {
                let p = pt(&mut number)?;
                let a = number()?;
                if a == 0.0 || a.abs() >= 360.0 || p.distance(c.end()) == 0.0 {
                    return Err(PathError::Arc);
                }
                Cmd::Arc(p, a)
            }
            "Q" => Cmd::Quad(pt(&mut number)?, pt(&mut number)?),
            "C" => Cmd::Cubic(pt(&mut number)?, pt(&mut number)?, pt(&mut number)?),
            "Z" => {
                c.closed = true;
                open = false;
                continue;
            }
            _ => return Err(PathError::Command),
        };
        c.cmds.push(cmd);
    }
    Ok(out)
}

/// `p` turned by the unit vector `u` (its image of the x axis) and moved to
/// `at`.
pub(crate) fn place(p: Point2, u: Vec2, at: Point2) -> Point2 {
    Point2::new(
        at.x() + u.x() * p.x() - u.y() * p.y(),
        at.y() + u.y() * p.x() + u.x() * p.y(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_exactly() {
        let s =
            "M 0.1 0 L 40 0 A 45 5 90 Q 50 10 45 30 C 1 2 3 4 0.3333333333333333 6 Z M 1 1 L 2 2";
        let c = parse_path(s, 100).unwrap();
        assert_eq!(c.len(), 2);
        assert!(c[0].closed && !c[1].closed);
        assert_eq!(write_path(&c), s);
    }

    #[test]
    fn refuses_bad_text() {
        for (s, e) in [
            ("L 0 0", PathError::NoStart),
            ("M 0 0 Z L 1 1", PathError::NoStart),
            ("M 0", PathError::Number),
            ("M 0 0 L inf 1", PathError::Number),
            ("M 0 0 X 1", PathError::Command),
            ("M 0 0 A 0 0 90", PathError::Arc),
            ("M 0 0 A 1 1 360", PathError::Arc),
            ("M 0 0 L 1 1 L 2 2", PathError::TooLong),
        ] {
            assert_eq!(parse_path(s, 2).unwrap_err(), e, "{s}");
        }
    }

    #[test]
    fn bounds_of_the_curves() {
        let c = parse_path("M 1 0 A -1 0 180 C -1 -4 1 -4 1 0", 10).unwrap();
        let b = bounds(&c).unwrap();
        for (got, want) in b.iter().zip([-1.0, -3.0, 1.0, 1.0]) {
            assert!((got - want).abs() < 1e-12, "{b:?}");
        }
    }
}
