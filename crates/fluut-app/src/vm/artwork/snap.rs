// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a drag in the 2D view catches at (D19 §5.1): places of other artwork,
//! the sheet and the grid.
//!
//! The place that the user holds goes to ends, middles, centres and crossings.
//! The sides and the middle of the box round what is dragged go in line with
//! the sheet and with other artwork, and last of all with the grid.

use crate::plane::{Box2, Map2, P2, Plane, Spot, box_of};

/// What was found.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    End,
    Middle,
    Centre,
    Crossing,
    SheetEdge,
    SheetCentre,
    InLine,
    Grid,
}

impl Kind {
    /// The message with its word.
    pub fn label(self) -> &'static str {
        match self {
            Kind::End => "snap-end",
            Kind::Middle => "snap-middle",
            Kind::Centre => "snap-centre",
            Kind::Crossing => "snap-crossing",
            Kind::SheetEdge => "snap-sheet-edge",
            Kind::SheetCentre => "snap-sheet-centre",
            Kind::InLine => "snap-in-line",
            Kind::Grid => "snap-grid",
        }
    }
}

/// A place that a drag has caught at.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Found {
    pub at: P2,
    pub kind: Kind,
    /// For what is in line: the line, from the other to what is dragged.
    pub line: Option<[P2; 2]>,
}

/// All that a drag can catch at.
#[derive(Debug)]
pub struct Catcher<'a> {
    plane: &'a Plane,
    /// Where each artwork is now; `None` for what is dragged.
    pieces: &'a [Option<Map2>],
    /// The box round each artwork that is not dragged.
    boxes: Vec<Box2>,
    sheet: Box2,
    /// The step of the grid, while it shows.
    grid: Option<f64>,
    /// How near is near enough, mm.
    reach: f64,
}

/// Two places closer than this are one, mm.
const SAME: f64 = 1e-6;
/// Lines that are looked at for crossings, at most.
const MOST_LINES: usize = 80;
/// The grid catches from less far: it is everywhere.
const GRID_REACH: f64 = 0.5;

impl<'a> Catcher<'a> {
    /// `None` without a sheet.
    pub fn new(
        plane: &'a Plane,
        pieces: &'a [Option<Map2>],
        grid: Option<f64>,
        reach: f64,
    ) -> Option<Catcher<'a>> {
        let boxes = (plane.pieces.iter().zip(pieces))
            .filter_map(|(p, m)| {
                let m = m.as_ref()?;
                Some(box_of(
                    &p.hull.iter().map(|q| m.apply(*q)).collect::<Vec<_>>(),
                ))
            })
            .collect();
        Some(Catcher {
            plane,
            pieces,
            boxes,
            sheet: plane.sheet?,
            grid,
            reach,
        })
    }

    /// The place nearest to `p` that a point catches at.
    pub fn point(&self, p: P2) -> Option<Found> {
        let mut best: Option<(f64, Found)> = None;
        let mut offer = |at: P2, kind: Kind| {
            let d = [at[0] - p[0], at[1] - p[1]];
            let far = (d[0] * d[0] + d[1] * d[1]).sqrt();
            let better =
                best.is_none_or(|(b, f)| far < b - SAME || (far < b + SAME && kind < f.kind));
            if far <= self.reach && better {
                let line = None;
                best = Some((far, Found { at, kind, line }));
            }
        };
        for (at, spot, curve) in &self.plane.spots {
            let k = self.plane.piece_at(*curve);
            if let Some(Some(m)) = k.and_then(|k| self.pieces.get(k)) {
                let kind = match spot {
                    Spot::End => Kind::End,
                    Spot::Middle => Kind::Middle,
                    Spot::Centre => Kind::Centre,
                };
                offer(m.apply(*at), kind);
            }
        }
        let [x0, y0, x1, y1] = self.sheet;
        let (x, y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        offer([x, y], Kind::SheetCentre);
        for at in [
            [x0, y0],
            [x1, y0],
            [x1, y1],
            [x0, y1],
            [x, y0],
            [x1, y],
            [x, y1],
            [x0, y],
        ] {
            offer(at, Kind::SheetEdge);
        }
        // Crossings of what lies still, near the place.
        let r = self.reach;
        let near = [p[0] - r, p[1] - r, p[0] + r, p[1] + r];
        let segs = self.plane.cells.segs();
        let lines: Vec<_> = (self.plane.cells.near(near).into_iter())
            .map(|i| segs[i as usize])
            .filter(|s| {
                let k = self.plane.piece_at(s.curve);
                let still = k.and_then(|k| self.pieces.get(k)).copied().flatten();
                still == Some(Map2::default()) && s.touches(near)
            })
            .take(MOST_LINES)
            .collect();
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                if a.curve != b.curve
                    && let Some(at) = a.crossing(b)
                {
                    offer(at, Kind::Crossing);
                }
            }
        }
        best.map(|b| b.1)
    }

    /// How far the box `b` must go along `axis` to be in line with something,
    /// and what that is.
    pub fn along(&self, axis: usize, b: Box2) -> Option<(f64, Found)> {
        let (lo, hi) = (b[axis], b[axis + 2]);
        let own = [(lo, false), ((lo + hi) / 2.0, true), (hi, false)];
        self.in_line(axis, &own, b).or_else(|| {
            let (d, to) = self.on_grid(axis, lo)?;
            let mut at = [b[0], b[1]];
            at[1 - axis] = (b[1 - axis] + b[3 - axis]) / 2.0;
            at[axis] = to;
            Some((d, found(at, Kind::Grid)))
        })
    }

    /// The same for one place `p`, which is on a side of what is dragged.
    pub fn side(&self, axis: usize, p: P2) -> Option<(f64, Found)> {
        let b = [p[0], p[1], p[0], p[1]];
        self.in_line(axis, &[(p[axis], false)], b).or_else(|| {
            let (d, to) = self.on_grid(axis, p[axis])?;
            let mut at = p;
            at[axis] = to;
            Some((d, found(at, Kind::Grid)))
        })
    }

    fn on_grid(&self, axis: usize, v: f64) -> Option<(f64, f64)> {
        let step = self.grid?;
        let zero = self.sheet[axis];
        let to = zero + ((v - zero) / step).round() * step;
        ((to - v).abs() <= self.reach * GRID_REACH).then_some((to - v, to))
    }

    /// `own` are places along `axis`, and whether each is a middle: a middle
    /// goes in line with middles, a side with sides. `b` is the box round what
    /// is dragged.
    fn in_line(&self, axis: usize, own: &[(f64, bool)], b: Box2) -> Option<(f64, Found)> {
        let mut best: Option<(f64, f64, Kind, Box2)> = None;
        let sheet = [(self.sheet, true)];
        let others = self.boxes.iter().map(|x| (*x, false));
        for (o, of_sheet) in sheet.into_iter().chain(others) {
            let (lo, hi) = (o[axis], o[axis + 2]);
            for (to, middle) in [(lo, false), ((lo + hi) / 2.0, true), (hi, false)] {
                for (v, _) in own.iter().filter(|x| x.1 == middle) {
                    let d = to - v;
                    let kind = match (of_sheet, middle) {
                        (true, true) => Kind::SheetCentre,
                        (true, false) => Kind::SheetEdge,
                        (false, _) => Kind::InLine,
                    };
                    // The sheet is first, so it wins where both are.
                    let better = best.is_none_or(|x| d.abs() < x.0.abs() - SAME);
                    if d.abs() <= self.reach && better {
                        best = Some((d, to, kind, o));
                    }
                }
            }
        }
        let (d, to, kind, o) = best?;
        // From the one end of both to the other.
        let k = 1 - axis;
        let ends = [b[k].min(o[k]), b[k + 2].max(o[k + 2])];
        let line = ends.map(|v| {
            let mut p = [to; 2];
            p[k] = v;
            p
        });
        let mut at = [to; 2];
        at[k] = (b[k] + b[k + 2]) / 2.0;
        let line = (kind == Kind::InLine).then_some(line);
        Some((d, Found { at, kind, line }))
    }
}

fn found(at: P2, kind: Kind) -> Found {
    Found {
        at,
        kind,
        line: None,
    }
}

#[cfg(test)]
mod tests;
