// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether a tool cuts past an edge of its Sheet (D19 decision 13): artwork
//! may hang over the edge, and the tool follows all of it. There may be a
//! clamp or a stop there, so the user is told.

use fluut_cam::stock::Profile;
use fluut_geom::Point3;
use fluut_path::{Segment, ToolpathResult};

/// How round the way of an arc may be between two points that are looked at.
const ROUND: f64 = 1e-3;

/// How far the tool is out to the side at `depth` above its tip: 0 for the
/// tip of a V bit.
fn half_width(tool: &Profile, depth: f64) -> f64 {
    if tool.h(tool.radius) <= depth {
        return tool.radius;
    }
    // The height grows with the distance from the axis.
    let (mut lo, mut hi) = (0.0, tool.radius);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if tool.h(mid) <= depth {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// The box that the tool sweeps lower than the Z `top` along `r`: least X and
/// Y, greatest X and Y. `None` when it stays above.
pub(super) fn swept(r: &ToolpathResult, tool: &Profile, top: f64) -> Option<[f64; 4]> {
    let mut out: Option<[f64; 4]> = None;
    let mut add = |p: Point3| {
        let depth = top - p.z();
        if depth <= super::SLACK {
            return;
        }
        let w = half_width(tool, depth);
        let b = [p.x() - w, p.y() - w, p.x() + w, p.y() + w];
        out = Some(out.map_or(b, |o| {
            [
                o[0].min(b[0]),
                o[1].min(b[1]),
                o[2].max(b[2]),
                o[3].max(b[3]),
            ]
        }));
    };
    for seg in r.segments() {
        match seg {
            Segment::Line { a, b, .. } | Segment::Rotary { a, b, .. } => {
                let (a, b) = (a.xyz, b.xyz);
                // On a level move the ends are enough. On a sloping one the
                // tool is wider the deeper it is.
                let n = if (a.z() - b.z()).abs() < super::SLACK {
                    1
                } else {
                    16
                };
                (0..=n).for_each(|i| add(a + (b - a) * (f64::from(i) / f64::from(n))));
            }
            Segment::Arc {
                a,
                b,
                centre,
                normal,
                sweep,
                ..
            }
            | Segment::Helix {
                a,
                b,
                centre,
                normal,
                sweep,
                ..
            } => {
                let n = normal.get();
                let from = a.xyz - *centre;
                let up = from.dot(n);
                let rise = (b.xyz - *centre).dot(n) - up;
                let u = from - n * up;
                let v = n.cross(u);
                let radius = u.length();
                let step = 2.0 * libm::acos((1.0 - ROUND / radius.max(ROUND)).clamp(-1.0, 1.0));
                let k = (sweep.abs() / step.max(1e-3)).ceil().clamp(1.0, 1e4) as u32;
                for i in 0..=k {
                    let t = f64::from(i) / f64::from(k);
                    let (s, c) = (libm::sin(t * sweep), libm::cos(t * sweep));
                    add(*centre + n * (up + t * rise) + u * c + v * s);
                }
            }
            // A spline lies within the hull of its poles.
            Segment::Spline { curve, .. } => {
                curve.poles().iter().for_each(|p| add(*p));
            }
            Segment::Cycle { at, cycle, .. } => {
                add(Point3::new(at.xyz.x(), at.xyz.y(), cycle.depth_z));
            }
            Segment::Marker { .. } => {}
        }
    }
    out
}
