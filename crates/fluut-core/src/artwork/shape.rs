// SPDX-License-Identifier: MIT OR Apache-2.0

//! The curves of shapes (D19 §3.3, §3.6, #139): exact lines, circles and
//! ellipses.
//!
//! **Ids.** A shape has one body, `b-outline`, and each of its sides and
//! corners has a number of its own: `e-outline.3` is the same side whatever
//! the sizes are. A side that there is not (a corner of a square rectangle,
//! the straight part of a slot that is a circle) leaves its number free. A
//! plain curve `c1` is the body `b-c1`, and its pieces are numbered along it.
//!
//! All sizes are about the origin; the place on the sheet moves them
//! ([`super::Lying`]).

use crate::store::TOL_IMPORT;
use fluut_cam::geometry::{BodyGeom, SetupBody};
use fluut_geom::{Interval, Point3, Vec3};
use fluut_io_2d::conic;
use fluut_model::project::{ArtworkKind, CornerStyle, PathPiece, pieces};
use fluut_topo::{CurveLook, WireBody, WireCurve};
use std::f64::consts::TAU;
use std::sync::Arc;

/// The sine and cosine of `degrees`; exact at the quarters.
fn sin_cos(degrees: f64) -> (f64, f64) {
    let d = degrees.rem_euclid(360.0);
    if d == 0.0 {
        (0.0, 1.0)
    } else if d == 90.0 {
        (1.0, 0.0)
    } else if d == 180.0 {
        (0.0, -1.0)
    } else if d == 270.0 {
        (-1.0, 0.0)
    } else {
        libm::sincos(d.to_radians())
    }
}

fn at(p: [f64; 2]) -> Point3 {
    Point3::new(p[0], p[1], 0.0)
}

fn on_circle(centre: [f64; 2], r: f64, degrees: f64) -> [f64; 2] {
    let (s, c) = sin_cos(degrees);
    [centre[0] + r * c, centre[1] + r * s]
}

fn line(a: [f64; 2], b: [f64; 2]) -> Option<WireCurve> {
    // A side of no length is no side.
    if (b[0] - a[0]).abs() < 1e-9 && (b[1] - a[1]).abs() < 1e-9 {
        return None;
    }
    conic::line(at(a), at(b)).ok()
}

/// The arc round `centre` that starts at the angle `from` and turns by `sweep`
/// degrees, counter-clockwise when positive.
fn arc(centre: [f64; 2], r: f64, from: f64, sweep: f64) -> Option<WireCurve> {
    let (s, c) = sin_cos(from);
    let a = Vec3::new(r * c, r * s, 0.0);
    let turn = 1f64.copysign(sweep);
    let b = Vec3::new(-r * s * turn, r * c * turn, 0.0);
    let range = Interval {
        lo: 0.0,
        hi: sweep.abs().to_radians(),
    };
    conic::arc(at(centre), a, b, range).ok()
}

/// The number of a curve and the curve; `None` when it is not there.
type Numbered = Vec<(u32, Option<WireCurve>)>;

/// Counter-clockwise from the front side: the even numbers are the sides, the
/// odd ones the corners after them.
fn rectangle([w, h]: [f64; 2], style: CornerStyle, radius: f64) -> Numbered {
    let r = if style == CornerStyle::Square {
        0.0
    } else {
        radius
    };
    let (x, y) = (w / 2.0, h / 2.0);
    // Each corner, where its side comes in, and where the next one leaves.
    let corners = [
        ([x, -y], [x - r, -y], [x, -y + r]),
        ([x, y], [x, y - r], [x - r, y]),
        ([-x, y], [-x + r, y], [-x, y - r]),
        ([-x, -y], [-x, -y + r], [-x + r, -y]),
    ];
    let mut out = Numbered::new();
    for (i, &(corner, enter, leave)) in corners.iter().enumerate() {
        let before = corners[(i + 3) % 4].2;
        out.push((2 * i as u32, line(before, enter)));
        // The angle of `enter` seen from the middle of the round corner.
        let start = 270.0 + 90.0 * i as f64;
        let turn = match style {
            _ if r == 0.0 => None,
            CornerStyle::Square => None,
            CornerStyle::Chamfer => line(enter, leave),
            CornerStyle::Round => {
                let centre = [
                    enter[0] + leave[0] - corner[0],
                    enter[1] + leave[1] - corner[1],
                ];
                arc(centre, r, start, 90.0)
            }
            // Round the corner itself, the other way.
            CornerStyle::CutIn => arc(corner, r, start - 90.0, -90.0),
        };
        out.push((2 * i as u32 + 1, turn));
    }
    out
}

/// Sides `0..n` between the points `point(0..n)`.
fn ring(n: u32, point: impl Fn(u32) -> [f64; 2]) -> Numbered {
    (0..n)
        .map(|i| (i, line(point(i), point((i + 1) % n))))
        .collect()
}

fn slot(length: f64, width: f64) -> Numbered {
    let r = width / 2.0;
    let c = (length - width) / 2.0;
    vec![
        (0, line([-c, -r], [c, -r])),
        (1, arc([c, 0.0], r, 270.0, 180.0)),
        (2, line([c, r], [-c, r])),
        (3, arc([-c, 0.0], r, 90.0, 180.0)),
    ]
}

/// The curves of a shape with their numbers.
fn outline(kind: &ArtworkKind) -> Numbered {
    let origin = Point3::new(0.0, 0.0, 0.0);
    let ellipse = |a: f64, b: f64| {
        let range = Interval { lo: 0.0, hi: TAU };
        let c = conic::arc(
            origin,
            Vec3::new(a, 0.0, 0.0),
            Vec3::new(0.0, b, 0.0),
            range,
        );
        vec![(0, c.ok())]
    };
    match kind {
        ArtworkKind::Rectangle { size, corner } => {
            rectangle([size[0].v, size[1].v], corner.style, corner.radius.v)
        }
        ArtworkKind::Circle { diameter } => ellipse(diameter.v / 2.0, diameter.v / 2.0),
        ArtworkKind::Ellipse { size } => ellipse(size[0].v / 2.0, size[1].v / 2.0),
        // Side 0 is in front, and level.
        ArtworkKind::Polygon { sides, diameter } => {
            let step = 360.0 / f64::from(*sides);
            ring(*sides, |i| {
                let angle = 270.0 - step / 2.0 + step * f64::from(i);
                on_circle([0.0; 2], diameter.v / 2.0, angle)
            })
        }
        // The first point is at the back.
        ArtworkKind::Star {
            points,
            diameter,
            inner,
        } => {
            let step = 180.0 / f64::from(*points);
            ring(2 * points, |i| {
                let r = if i.is_multiple_of(2) {
                    diameter.v
                } else {
                    inner.v
                };
                on_circle([0.0; 2], r / 2.0, 90.0 + step * f64::from(i))
            })
        }
        ArtworkKind::Slot { length, width } => slot(length.v, width.v),
        ArtworkKind::File { .. } | ArtworkKind::Curves { .. } => Vec::new(),
    }
}

fn piece(p: &PathPiece) -> Option<WireCurve> {
    let Some(sweep) = p.sweep else {
        return line(p.from, p.to);
    };
    // The centre is on the line that halves the chord.
    let (dx, dy) = (p.to[0] - p.from[0], p.to[1] - p.from[1]);
    let (s, c) = sin_cos(sweep / 2.0);
    let k = c / s / 2.0;
    let centre = [
        (p.from[0] + p.to[0]) / 2.0 - dy * k,
        (p.from[1] + p.to[1]) / 2.0 + dx * k,
    ];
    let (ax, ay) = (p.from[0] - centre[0], p.from[1] - centre[1]);
    let r = (ax * ax + ay * ay).sqrt();
    arc(centre, r, libm::atan2(ay, ax).to_degrees(), sweep)
}

fn body(name: &str, curves: Numbered, look: Option<CurveLook>) -> SetupBody {
    let (numbers, curves): (Vec<u32>, Vec<WireCurve>) = (curves.into_iter())
        .filter_map(|(n, c)| Some((n, c?)))
        .unzip();
    let looks = look.map_or_else(Vec::new, |l| {
        let l = Arc::new(l);
        vec![l; curves.len()]
    });
    SetupBody {
        id: format!("b-{name}"),
        geom: BodyGeom::Wire(WireBody {
            name: name.to_owned(),
            tol_model: TOL_IMPORT,
            curves,
            lost: Vec::new(),
            looks,
            numbers,
        }),
    }
}

/// The bodies of a shape; none for a drawing.
pub(crate) fn bodies(kind: &ArtworkKind) -> Vec<SetupBody> {
    match kind {
        ArtworkKind::File { .. } => Vec::new(),
        ArtworkKind::Curves { curves, .. } => (curves.iter())
            .map(|c| {
                let all = pieces(&c.path).unwrap_or_default();
                let all = all.iter().enumerate();
                let all: Numbered = all.map(|(i, p)| (i as u32, piece(p))).collect();
                let look = (c.layer.is_some() || c.color.is_some()).then(|| CurveLook {
                    layer: c.layer.clone(),
                    color: c.color.clone(),
                    ..CurveLook::default()
                });
                body(&c.id, all, look)
            })
            .collect(),
        _ => vec![body("outline", outline(kind), None)],
    }
}

/// What the curve with the number `n` of a shape is, in words that do not
/// change with its sizes: the fingerprint of a pick of it. `None` for plain
/// curves and drawings, whose picks are held by their places.
pub(crate) fn role(kind: &ArtworkKind, n: u32) -> Option<String> {
    Some(match kind {
        ArtworkKind::File { .. } | ArtworkKind::Curves { .. } => return None,
        ArtworkKind::Rectangle { corner, .. } => {
            if n.is_multiple_of(2) {
                format!("rectangle, side {}", n / 2)
            } else {
                // A round corner is not a chamfered one.
                format!("rectangle, {} corner {}", corner.style.as_str(), n / 2)
            }
        }
        ArtworkKind::Circle { .. } => "circle".into(),
        ArtworkKind::Ellipse { .. } => "ellipse".into(),
        ArtworkKind::Polygon { sides, .. } => format!("polygon of {sides}, side {n}"),
        ArtworkKind::Star { points, .. } => format!("star of {points}, side {n}"),
        ArtworkKind::Slot { .. } => format!("slot, part {n}"),
    })
}
