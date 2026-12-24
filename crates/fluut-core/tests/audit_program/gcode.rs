// SPDX-License-Identifier: MIT OR Apache-2.0

//! The moves of a posted program, read by the rules of RS-274/NGC for the
//! codes that the LinuxCNC post writes.

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Rapid,
    Feed,
}

/// A straight move of X, Y, Z and A; an arc is many of them.
#[derive(Clone, Debug)]
pub struct Move {
    pub a: [f64; 4],
    pub b: [f64; 4],
    pub kind: Kind,
    /// The toolpath, by the last comment `(T<n> ...)`.
    pub path: Option<usize>,
    pub line: usize,
    pub text: String,
}

impl Move {
    pub fn at(&self, t: f64) -> [f64; 4] {
        std::array::from_fn(|i| self.a[i] + (self.b[i] - self.a[i]) * t)
    }
}

/// How far a chord may be from its arc, mm.
const CHORD: f64 = 1e-3;

/// The moves `run` made with the tool `r` to the left (`side` 1) or right
/// (-1) of them. Only places where the tool is no nearer to any part of the
/// run at that height are sure, whatever the control does in a corner; each
/// is a move of no length.
fn aside(run: &[Move], r: f64, side: f64, out: &mut Vec<Move>) {
    let across = |m: &Move| [m.b[0] - m.a[0], m.b[1] - m.a[1]];
    let mut last = None;
    for m in run {
        let d = across(m);
        let l = libm::hypot(d[0], d[1]);
        if l > 1e-9 {
            last = Some([-d[1] / l * side * r, d[0] / l * side * r]);
        }
        let Some(n) = last else { continue };
        let way = l.max((m.b[2] - m.a[2]).abs());
        let k = (way / 0.2).ceil().max(1.0) as usize;
        for i in 0..=k {
            let mut p = m.at(i as f64 / k as f64);
            let z = p[2];
            p[0] += n[0];
            p[1] += n[1];
            let sure = run.iter().all(|o| {
                let e = across(o);
                let q = [p[0] - o.a[0], p[1] - o.a[1]];
                let ll = e[0] * e[0] + e[1] * e[1];
                if ll < 1e-18 || o.a[2].min(o.b[2]) > z + 0.01 || o.a[2].max(o.b[2]) < z - 0.01 {
                    return true;
                }
                let t = ((q[0] * e[0] + q[1] * e[1]) / ll).clamp(0.0, 1.0);
                libm::hypot(q[0] - t * e[0], q[1] - t * e[1]) >= r - 2e-3
            });
            if sure {
                out.push(Move {
                    a: p,
                    b: p,
                    ..m.clone()
                });
            }
        }
    }
}

/// Reads `program`. `radius` is how far from the path of a toolpath the
/// control moves the tool while G41 or G42 is on.
pub fn read(program: &str, radius: impl Fn(usize) -> f64) -> Vec<Move> {
    let mut run: Vec<Move> = Vec::new();
    let mut side = 0.0;
    let mut out: Vec<Move> = Vec::new();
    // Nothing is known of where the tool is before its first moves.
    let mut at = [f64::NAN, f64::NAN, f64::NAN, 0.0];
    let (mut g, mut plane, mut path) = (0u32, 17u32, None);
    let (mut high, mut cycle_r, mut cycle_z, mut from) = (false, 0.0, 0.0, 0.0);
    for (n, line) in program.lines().enumerate() {
        if let Some(c) = line.strip_prefix("(T")
            && let Some((k, _)) = c.split_once(' ')
            && let Ok(k) = k.parse::<usize>()
        {
            path = Some(k);
        }
        let mut words: Vec<(char, f64)> = Vec::new();
        let mut code = String::new();
        let mut depth = 0;
        for c in line.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0 => code.push(c),
                _ => {}
            }
        }
        for w in code.split_whitespace() {
            let (l, v) = w.split_at(1);
            if let Ok(v) = v.parse::<f64>() {
                words.push((l.chars().next().unwrap(), v));
            }
        }
        let word = |l: char| words.iter().find(|w| w.0 == l).map(|w| w.1);
        let was = g;
        for v in words.iter().filter(|w| w.0 == 'G').map(|w| w.1) {
            match v as u32 {
                c @ (0..=3 | 73 | 81..=89) => g = c,
                80 => g = 80,
                c @ 17..=19 => plane = c,
                98 => high = true,
                99 => high = false,
                53 | 28 | 30 => panic!("machine coordinates: {line}"),
                41 => side = 1.0,
                42 => side = -1.0,
                40 => {
                    if !run.is_empty() {
                        // The way in is not sure: the tool is not yet beside.
                        aside(&run[1..], radius(path.unwrap()), side, &mut out);
                        run.clear();
                    }
                    side = 0.0;
                }
                _ => {}
            }
        }
        if word('M') == Some(6.0) {
            at = [f64::NAN, f64::NAN, f64::NAN, at[3]];
        }
        let to = [word('X'), word('Y'), word('Z'), word('A')];
        if to.iter().all(Option::is_none) {
            continue;
        }
        let mut push = |out: &mut Vec<Move>, a: &mut [f64; 4], b: [f64; 4], kind| {
            // From an unknown place the tool must go up or down first.
            let known = |i: usize| !a[i].is_nan();
            assert!(
                known(2) || (a[0].is_nan() && b[0].is_nan() && b[1].is_nan()),
                "line {}: `{line}` goes across from an unknown height",
                n + 1
            );
            if (0..3).all(known) {
                let beside = side != 0.0 && path.is_some_and(|k| radius(k) > 0.0);
                let to = if beside { &mut run } else { out };
                to.push(Move {
                    a: *a,
                    b,
                    kind,
                    path,
                    line: n + 1,
                    text: line.to_owned(),
                });
            }
            *a = b;
        };
        let mut b = at;
        if g >= 73 {
            assert!(g != 80, "a move after G80: {line}");
            // A cycle: across at the higher of the R plane and where the
            // tool is, down to it, down to Z, and up again.
            if was < 73 || was == 80 {
                from = at[2];
            }
            cycle_r = word('R').unwrap_or(cycle_r);
            cycle_z = word('Z').unwrap_or(cycle_z);
            let r: f64 = cycle_r;
            if at[2] < r {
                b[2] = r;
                push(&mut out, &mut at, b, Kind::Rapid);
            }
            b = at;
            b[0] = to[0].unwrap_or(at[0]);
            b[1] = to[1].unwrap_or(at[1]);
            push(&mut out, &mut at, b, Kind::Rapid);
            b[2] = r;
            push(&mut out, &mut at, b, Kind::Rapid);
            b[2] = cycle_z;
            push(&mut out, &mut at, b, Kind::Feed);
            b[2] = if high { from.max(r) } else { r };
            push(&mut out, &mut at, b, Kind::Rapid);
            continue;
        }
        for i in 0..4 {
            b[i] = to[i].unwrap_or(at[i]);
        }
        match g {
            0 => push(&mut out, &mut at, b, Kind::Rapid),
            1 => push(&mut out, &mut at, b, Kind::Feed),
            _ => {
                // The two axes of the arc in the order that G3 turns.
                let (u, v, w) = match plane {
                    17 => (0, 1, 2),
                    18 => (2, 0, 1),
                    _ => (1, 2, 0),
                };
                let off = [word('I'), word('J'), word('K')].map(|x| x.unwrap_or(0.0));
                let c = [at[u] + off[u], at[v] + off[v]];
                let (p, q) = ([at[u] - c[0], at[v] - c[1]], [b[u] - c[0], b[v] - c[1]]);
                let r = libm::hypot(p[0], p[1]);
                let mut sweep = libm::atan2(p[0] * q[1] - p[1] * q[0], p[0] * q[0] + p[1] * q[1]);
                let same = at[u] == b[u] && at[v] == b[v];
                if g == 3 && (sweep <= 0.0 || same) {
                    sweep += std::f64::consts::TAU;
                } else if g == 2 && (sweep >= 0.0 || same) {
                    sweep -= std::f64::consts::TAU;
                }
                let step = 2.0 * libm::acos((1.0 - CHORD / r).clamp(0.0, 1.0));
                let k = (sweep.abs() / step).ceil().max(1.0) as usize;
                let (start, end) = (at, b);
                for i in 1..=k {
                    let t = i as f64 / k as f64;
                    let mut m = end;
                    if i < k {
                        let (s, co) = libm::sincos(sweep * t);
                        m[u] = c[0] + p[0] * co - p[1] * s;
                        m[v] = c[1] + p[0] * s + p[1] * co;
                        m[w] = start[w] + (end[w] - start[w]) * t;
                        m[3] = start[3] + (end[3] - start[3]) * t;
                    }
                    push(&mut out, &mut at, m, Kind::Feed);
                }
            }
        }
    }
    out
}
