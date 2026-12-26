// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lines of a drawing by the place where they are, so that a look at one
//! place does not go through all of them.

use super::{Box2, P2};

/// A line that a curve is drawn with.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Seg {
    pub a: P2,
    pub b: P2,
    /// Its curve, by the pick index of the scene.
    pub curve: u32,
}

impl Seg {
    /// The square of the distance from `p`.
    pub fn far2(&self, p: P2) -> f64 {
        let (d, q) = (sub(self.b, self.a), sub(p, self.a));
        let len2 = d[0] * d[0] + d[1] * d[1];
        let t = if len2 > 0.0 {
            ((q[0] * d[0] + q[1] * d[1]) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let e = [q[0] - t * d[0], q[1] - t * d[1]];
        e[0] * e[0] + e[1] * e[1]
    }

    /// Whether some of it is in the box `b`.
    pub fn touches(&self, b: Box2) -> bool {
        // The part of the line that is between the sides of the box.
        let d = sub(self.b, self.a);
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        for i in 0..2 {
            let (from, to) = (b[i] - self.a[i], b[i + 2] - self.a[i]);
            if d[i] == 0.0 {
                if from > 0.0 || to < 0.0 {
                    return false;
                }
            } else {
                let (s, t) = (from / d[i], to / d[i]);
                lo = lo.max(s.min(t));
                hi = hi.min(s.max(t));
            }
        }
        lo <= hi
    }

    /// Where it crosses `o`; `None` for lines that do not, or that lie along
    /// each other.
    pub fn crossing(&self, o: &Seg) -> Option<P2> {
        let (d, e, w) = (sub(self.b, self.a), sub(o.b, o.a), sub(o.a, self.a));
        let cross = |a: P2, b: P2| a[0] * b[1] - a[1] * b[0];
        let det = cross(d, e);
        let sizes = (d[0] * d[0] + d[1] * d[1]) * (e[0] * e[0] + e[1] * e[1]);
        if det * det <= 1e-12 * sizes {
            return None;
        }
        let (s, t) = (cross(w, e) / det, cross(w, d) / det);
        let on = -1e-9..=1.0 + 1e-9;
        (on.contains(&s) && on.contains(&t)).then(|| [self.a[0] + s * d[0], self.a[1] + s * d[1]])
    }
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

/// Square cells over all lines, with the lines that go through each.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Cells {
    segs: Vec<Seg>,
    origin: P2,
    /// Of a cell, mm.
    side: f64,
    count: [usize; 2],
    /// Where the lines of each cell start in `lines`, and the end of the last.
    starts: Vec<u32>,
    lines: Vec<u32>,
}

impl Cells {
    /// No more cells than this in X or Y.
    const MOST: f64 = 512.0;

    pub fn new(segs: Vec<Seg>) -> Cells {
        let b = super::box_of(&segs.iter().flat_map(|s| [s.a, s.b]).collect::<Vec<_>>());
        if segs.is_empty() {
            return Cells::default();
        }
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        // About one line to a cell.
        let side = (w * h / segs.len() as f64).sqrt();
        let side = side.max(w.max(h) / Cells::MOST).max(1e-6);
        let count = [w, h].map(|x| (x / side) as usize + 1);
        let mut out = Cells {
            segs,
            origin: [b[0], b[1]],
            side,
            count,
            starts: Vec::new(),
            lines: Vec::new(),
        };
        // Counted first, then put in, so that the cells are one list.
        let mut starts = vec![0u32; count[0] * count[1] + 1];
        for s in &out.segs {
            out.through(s, |cell| starts[cell + 1] += 1);
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        let mut lines = vec![0u32; starts[starts.len() - 1] as usize];
        for (i, s) in out.segs.iter().enumerate() {
            out.through(s, |cell| {
                lines[next[cell] as usize] = i as u32;
                next[cell] += 1;
            });
        }
        (out.starts, out.lines) = (starts, lines);
        out
    }

    /// The column or row of the place `v` on `axis`, kept on the cells.
    fn index(&self, v: f64, axis: usize) -> usize {
        let i = ((v - self.origin[axis]) / self.side).max(0.0) as usize;
        i.min(self.count[axis] - 1)
    }

    /// Every cell that `s` goes through, row by row.
    fn through(&self, s: &Seg, mut put: impl FnMut(usize)) {
        let (lo, hi) = if s.a[1] <= s.b[1] {
            (s.a, s.b)
        } else {
            (s.b, s.a)
        };
        let (first, last) = (self.index(lo[1], 1), self.index(hi[1], 1));
        for row in first..=last {
            let y = |r: usize| self.origin[1] + r as f64 * self.side;
            let at = |y: f64| {
                let t = (y.clamp(lo[1], hi[1]) - lo[1]) / (hi[1] - lo[1]);
                lo[0] + t * (hi[0] - lo[0])
            };
            let (x0, x1) = if first == last {
                (lo[0], hi[0])
            } else {
                (at(y(row)), at(y(row + 1)))
            };
            // A little wider: a line on the border of two cells is in both.
            let more = self.side * 1e-6;
            let (x0, x1) = (x0.min(x1) - more, x0.max(x1) + more);
            for column in self.index(x0, 0)..=self.index(x1, 0) {
                put(row * self.count[0] + column);
            }
        }
    }

    pub fn segs(&self) -> &[Seg] {
        &self.segs
    }

    fn of(&self, column: usize, row: usize) -> &[u32] {
        let i = row * self.count[0] + column;
        &self.lines[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    /// The curve nearest to `p`, no further than `reach`, and how far it is.
    /// Of two at one distance it is the one drawn last, which is on top.
    /// Curves that `skip` names do not count.
    pub fn nearest(&self, p: P2, reach: f64, skip: impl Fn(u32) -> bool) -> Option<(u32, f64)> {
        if self.segs.is_empty() {
            return None;
        }
        // Cells in rings round the place, until no nearer one can come.
        let own = [0, 1].map(|i| ((p[i] - self.origin[i]) / self.side).floor() as i64);
        let last = [0, 1].map(|i| self.count[i] as i64 - 1);
        let mut best: Option<(f64, u32)> = None;
        for ring in 0i64.. {
            let safe = (ring - 1).max(0) as f64 * self.side;
            if safe > reach || best.is_some_and(|b| safe * safe > b.0) {
                break;
            }
            let rows = (own[1] - ring).max(0)..=(own[1] + ring).min(last[1]);
            for row in rows {
                let edge = (row - own[1]).abs() == ring;
                let step = if edge || ring == 0 { 1 } else { 2 * ring };
                let mut column = own[0] - ring;
                while column <= own[0] + ring {
                    if (0..=last[0]).contains(&column) {
                        for i in self.of(column as usize, row as usize) {
                            let s = &self.segs[*i as usize];
                            let far = s.far2(p);
                            let better =
                                best.is_none_or(|b| far < b.0 || (far == b.0 && s.curve > b.1));
                            if far <= reach * reach && better && !skip(s.curve) {
                                best = Some((far, s.curve));
                            }
                        }
                    }
                    column += step;
                }
            }
        }
        best.map(|(far, curve)| (curve, far.sqrt()))
    }

    /// The lines in the cells that the box `b` touches, each once.
    pub fn near(&self, b: Box2) -> Vec<u32> {
        let mut out = Vec::new();
        if self.segs.is_empty() || !(b[0] <= b[2] && b[1] <= b[3]) {
            return out;
        }
        for row in self.index(b[1], 1)..=self.index(b[3], 1) {
            for column in self.index(b[0], 0)..=self.index(b[2], 0) {
                out.extend_from_slice(self.of(column, row));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Knuth's generator: the same cases on every machine.
    pub(crate) struct Rng(pub u64);

    impl Rng {
        /// From 0 to 1.
        pub fn part(&mut self) -> f64 {
            self.0 = (self.0)
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) % 1_000_001) as f64 / 1e6
        }
    }

    fn some(rng: &mut Rng, n: u32) -> Vec<Seg> {
        let one = |curve| {
            let a = [rng.part() * 300.0 - 50.0, rng.part() * 120.0];
            // Most are short, some go right across.
            let far = if curve % 9 == 0 { 250.0 } else { 6.0 };
            let b = [
                a[0] + far * (rng.part() - 0.5),
                a[1] + far * (rng.part() - 0.5),
            ];
            Seg { a, b, curve }
        };
        (0..n).map(one).collect()
    }

    #[test]
    fn the_nearest_line_is_the_one_of_a_look_at_all() {
        let mut rng = Rng(9);
        for n in [1, 2, 40, 900] {
            let segs = some(&mut rng, n);
            let cells = Cells::new(segs.clone());
            for _ in 0..400 {
                let p = [rng.part() * 500.0 - 150.0, rng.part() * 300.0 - 90.0];
                let reach = rng.part() * 40.0;
                let odd = |c: u32| c % 7 == 3;
                let want = (segs.iter())
                    .filter(|s| !odd(s.curve) && s.far2(p) <= reach * reach)
                    .min_by(|a, b| a.far2(p).total_cmp(&b.far2(p)));
                let got = cells.nearest(p, reach, odd);
                assert_eq!(got.map(|g| g.0), want.map(|w| w.curve), "{n} {p:?}");
            }
        }
        assert_eq!(Cells::default().nearest([0.0; 2], 1e9, |_| false), None);
    }

    #[test]
    fn a_box_finds_every_line_that_touches_it() {
        let mut rng = Rng(5);
        let segs = some(&mut rng, 700);
        let cells = Cells::new(segs.clone());
        for _ in 0..200 {
            let a = [rng.part() * 300.0 - 60.0, rng.part() * 140.0 - 10.0];
            let b = [
                a[0],
                a[1],
                a[0] + rng.part() * 50.0,
                a[1] + rng.part() * 9.0,
            ];
            let near = cells.near(b);
            for (i, s) in segs.iter().enumerate() {
                if s.touches(b) {
                    assert!(near.contains(&(i as u32)), "{s:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_line_touches_a_box_or_not() {
        let s = |a, b| Seg { a, b, curve: 0 };
        let b = [0.0, 0.0, 10.0, 5.0];
        assert!(s([-5.0, 2.0], [15.0, 2.0]).touches(b), "right through");
        assert!(s([1.0, 1.0], [2.0, 2.0]).touches(b), "inside");
        assert!(s([-1.0, 4.0], [2.0, 7.0]).touches(b), "over a corner");
        assert!(!s([-3.0, 4.0], [2.0, 9.0]).touches(b), "past a corner");
        assert!(!s([11.0, 0.0], [11.0, 5.0]).touches(b));
        assert!(s([10.0, -1.0], [10.0, 0.0]).touches(b), "the corner itself");
    }

    #[test]
    fn lines_cross_or_not() {
        let s = |a, b| Seg { a, b, curve: 0 };
        let x = s([0.0, 0.0], [10.0, 10.0]).crossing(&s([0.0, 10.0], [10.0, 0.0]));
        assert_eq!(x, Some([5.0, 5.0]));
        let far = s([0.0, 0.0], [1.0, 1.0]);
        assert_eq!(far.crossing(&s([0.0, 10.0], [10.0, 0.0])), None);
        assert_eq!(far.crossing(&s([0.0, 1.0], [1.0, 2.0])), None, "in line");
    }
}
