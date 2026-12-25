// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text along a curve.

use crate::{Align, ArtError, Message};
use fluut_cam::path2::{Path2, seg_tangent};
use fluut_geom::{Point2, Vec2};

/// Which side of the curve the letters stand on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Closed curve: outside it. Open curve: on the left of its direction
    /// (above a line that runs to the right).
    #[default]
    Outside,
    /// Closed curve: inside it. Open curve: on the other side, running
    /// against the direction of the curve.
    Inside,
}

/// A curve of lines and arcs that text follows.
#[derive(Debug, Clone, PartialEq)]
pub struct Along {
    pub path: Path2,
    pub side: Side,
    /// Distance along the curve (mm) by which the text is moved.
    pub start: f64,
}

/// A letter as it stands in the straight text (mm).
pub(crate) struct Item {
    pub(crate) line: u32,
    pub(crate) x: f64,
    pub(crate) y: f64,
    /// Width of the glyph; 0 for a mark that sits on the letter before it.
    pub(crate) advance: f64,
    /// Box of its outline at its own origin.
    pub(crate) ink: [f64; 4],
}

/// The corners of the box of a letter.
fn corners(ink: [f64; 4], u: Vec2, at: Point2) -> [Point2; 4] {
    [(0, 1), (2, 1), (2, 3), (0, 3)]
        .map(|(x, y)| crate::path::place(Point2::new(ink[x], ink[y]), u, at))
}

/// Whether two turned boxes overlap (by more than a rounding error): no edge
/// direction of either separates them.
fn overlap(a: &[Point2; 4], b: &[Point2; 4]) -> bool {
    [a, b].into_iter().all(|r| {
        [r[1] - r[0], r[3] - r[0]].into_iter().all(|axis| {
            let len = axis.length();
            if len == 0.0 {
                return false;
            }
            let axis = axis * (1.0 / len);
            let span = |r: &[Point2; 4]| {
                r.iter()
                    .map(|&p| (p - Point2::new(0.0, 0.0)).dot(axis))
                    .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
            };
            let (a, b) = (span(a), span(b));
            a.1 > b.0 + 1e-6 && b.1 > a.0 + 1e-6
        })
    })
}

/// Where each letter stands on the curve: the direction of its x axis, and
/// its origin.
///
/// The middle of the width of a letter is put on the curve, and the letter is
/// turned to the direction there; it is not bent. The x = 0 of the straight
/// text is at the start of the curve for left aligned text, at its middle for
/// centred and at its end for right aligned text (at the start in all cases
/// for a closed curve), plus `start`. A closed curve goes on round; letters
/// past an end of an open curve go on along its tangent there, with a
/// message. In a tight bend towards their side, letters run into each other;
/// they are then united, with a message.
pub(crate) fn place(
    along: &Along,
    align: Align,
    items: &[Item],
    messages: &mut Vec<Message>,
) -> Result<Vec<(Vec2, Point2)>, ArtError> {
    if !along.start.is_finite() {
        return Err(ArtError::BadValue("start"));
    }
    if along.path.is_empty() {
        return Err(ArtError::NoPath);
    }
    let closed = along.path.closed;
    let turn = if closed {
        // Outside a closed curve the text runs clockwise, inside it
        // counter-clockwise.
        along.path.to_loop().is_ccw() == (along.side == Side::Outside)
    } else {
        along.side == Side::Inside
    };
    let path = if turn {
        along.path.reversed()
    } else {
        along.path.clone()
    };
    // The length up to the end of each segment.
    let ends: Vec<f64> = path
        .segs
        .iter()
        .scan(0.0, |sum, s| {
            *sum += s.length();
            Some(*sum)
        })
        .collect();
    let length = ends.last().copied().unwrap_or(0.0);
    if !(length.is_finite() && length > 1e-9) {
        return Err(ArtError::NoPath);
    }
    let base = along.start
        + match align {
            _ if closed => 0.0,
            Align::Left => 0.0,
            Align::Centre => length / 2.0,
            Align::Right => length,
        };
    let at = |s: f64| {
        let i = ends.partition_point(|&e| e < s).min(ends.len() - 1);
        let seg = &path.segs[i];
        let len = seg.length();
        let t = if len > 0.0 {
            ((s - (ends[i] - len)) / len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (seg.point_at(t), seg_tangent(seg, t))
    };
    let mut past = 0;
    // The point of the curve for a letter, its direction there and the x of
    // the straight text that lies on that point.
    let mut frame = (Point2::new(0.0, 0.0), Vec2::new(1.0, 0.0), 0.0);
    let mut line = None;
    let out: Vec<(Vec2, Point2)> = items
        .iter()
        .map(|item| {
            // A mark stays with the letter that it sits on.
            if item.advance > 1e-9 || line != Some(item.line) {
                let middle = item.x + item.advance / 2.0;
                let mut s = base + middle;
                let (p, u) = if closed {
                    s = s.rem_euclid(length);
                    at(s)
                } else {
                    let (p, u) = at(s.clamp(0.0, length));
                    let beyond = s - s.clamp(0.0, length);
                    if beyond.abs() > 1e-9 {
                        past += 1;
                    }
                    (p + u * beyond, u)
                };
                frame = (p, u, middle);
                line = Some(item.line);
            }
            let (p, u, middle) = frame;
            let n = Vec2::new(-u.y(), u.x());
            (u, p + u * (item.x - middle) + n * item.y)
        })
        .collect();
    if past > 0 {
        messages.push(Message::PastEnd { count: past });
    }
    let straight = Vec2::new(1.0, 0.0);
    let mut crowded = 0;
    for i in 1..items.len() {
        let (a, b) = (&items[i - 1], &items[i]);
        if a.line != b.line || a.advance <= 1e-9 || b.advance <= 1e-9 {
            continue;
        }
        let flat = |i: &Item| corners(i.ink, straight, Point2::new(i.x, i.y));
        if overlap(
            &corners(a.ink, out[i - 1].0, out[i - 1].1),
            &corners(b.ink, out[i].0, out[i].1),
        ) && !overlap(&flat(a), &flat(b))
        {
            crowded += 1;
        }
    }
    if crowded > 0 {
        messages.push(Message::Crowded { count: crowded });
    }
    Ok(out)
}
