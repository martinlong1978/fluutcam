// SPDX-License-Identifier: MIT OR Apache-2.0

//! Curves as a wire body, as the model store holds drawings.

use crate::ArtCurve;
use fluut_geom::{Curve3, Frame, Interval, Point3, UnitVec3, Vec3};
use fluut_topo::{WireBody, WireCurve};
use std::f64::consts::TAU;

/// The curves of a text as one wire body named `text`, in the plane z = 0:
/// lines and circular arcs, in the order of the curves and along each.
pub fn wire_body(curves: &[ArtCurve], tol_model: f64) -> WireBody {
    let point = |p: fluut_geom::Point2| Point3::new(p.x(), p.y(), 0.0);
    let mut out = Vec::new();
    for s in curves.iter().flat_map(|c| &c.path.segs) {
        let curve = match s.arc() {
            None => UnitVec3::new(point(s.b) - point(s.a)).map(|dir| {
                let lo = 0.0;
                let hi = s.a.distance(s.b);
                (Curve3::line(point(s.a), dir), Interval { lo, hi })
            }),
            Some(g) => {
                // A circle runs counter-clockwise seen along its axis: for a
                // clockwise arc the axis points down.
                let turn = 1f64.copysign(g.sweep);
                Frame::new(
                    point(g.centre),
                    Vec3::new(0.0, 0.0, turn),
                    Vec3::new(1.0, 0.0, 0.0),
                )
                .and_then(|f| Curve3::circle(f, g.radius))
                .map(|c| {
                    let lo = (g.start * turn).rem_euclid(TAU);
                    (
                        c,
                        Interval {
                            lo,
                            hi: lo + g.sweep.abs(),
                        },
                    )
                })
            }
        };
        out.extend(curve.map(|(curve, range)| WireCurve { curve, range }));
    }
    WireBody {
        name: "text".into(),
        tol_model,
        curves: out,
        lost: Vec::new(),
        looks: Vec::new(),
        numbers: Vec::new(),
    }
}
