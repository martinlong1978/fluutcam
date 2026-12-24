// SPDX-License-Identifier: MIT OR Apache-2.0

//! A reader of posted rotary programs that works out how long each cut
//! takes (#116). It knows nothing of the emitter: it reads the program's
//! text as the controller does, and measures the toolpath from its
//! positions alone.
//!
//! The controller's rule (LinuxCNC, "Feed Rate"):
//!
//! - G93: the move takes 1/F minutes, and F is on every cutting line;
//! - G94: F is units per minute along X, Y and Z where one of them moves,
//!   and the rotary axis starts and stops with it; where the rotary axis
//!   moves alone, F is degrees per minute.
//!
//! The tests of `fluut-cli` include this file too, for the sample projects.

#![allow(dead_code)]

use fluut_path::{AxisPos, ToolpathResult};
use fluut_post::{Feeds, PostOutput};
use std::sync::Arc;

/// A cutting line that turns the rotary axis, as the controller runs it.
#[derive(Clone, Debug)]
pub struct Cut {
    /// Index of the line in its file, and its text.
    pub line: usize,
    pub text: String,
    /// How long the controller takes, min.
    pub minutes: f64,
    /// How far the rotary axis turns, degrees.
    pub turn: f64,
    /// The way of the tool tip on the part, mm.
    pub tip: f64,
}

#[derive(Copy, Clone, PartialEq, Debug)]
enum Mode {
    PerMinute,
    Inverse,
}

/// The tool tip on the part: the machine position turned back by A.
fn on_part([x, y, z, a]: [f64; 4]) -> [f64; 3] {
    let (s, c) = sin_cos_of(a.to_radians());
    [x, y * c + z * s, z * c - y * s]
}

#[allow(clippy::disallowed_methods)]
fn sin_cos_of(v: f64) -> (f64, f64) {
    v.sin_cos()
}

/// The way of the tool tip on the part, with all axes moving together: the
/// sum of many short chords.
pub fn tip_way(p: [f64; 4], q: [f64; 4]) -> f64 {
    let n = ((q[3] - p[3]).abs() * 8.0).ceil().max(64.0) as usize;
    let at = |i: usize| {
        let f = i as f64 / n as f64;
        let mut v = [0.0; 4];
        for k in 0..4 {
            v[k] = p[k] + (q[k] - p[k]) * f;
        }
        on_part(v)
    };
    (0..n).map(|i| distance(at(i), at(i + 1))).sum()
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt()
}

/// `line` without its comments in parentheses.
fn code(line: &str) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Reads one file as a program of its own and returns the cuts that turn
/// the axis `letter`. Panics where the program is not safe to run: a cut
/// before the feed mode is set, a cut without its feed, a feed of 0, a line
/// in inverse time without F or without a move, a canned cycle, tool change
/// or program end in inverse time.
pub fn read(program: &str, letter: char) -> Vec<Cut> {
    scan(program, Some(letter), false).0
}

/// A line that cuts, as the controller runs it (#119).
#[derive(Clone, Debug)]
pub struct Cutting {
    /// Index of the line in its file, and its text.
    pub line: usize,
    pub text: String,
    /// The feed in effect on the line, as written: units per minute, or
    /// 1/min in G93.
    pub feed: f64,
    pub inverse: bool,
    /// Millimetres per program unit.
    pub unit: f64,
}

/// Reads one file as a program of its own and returns every line that cuts
/// (a G1, G2 or G3 move), with the feed in effect on it. Panics where the
/// file is not safe to run on its own: a cut without a feed, a move before
/// any G0 to G3, an arc before the plane is set, a cut with the spindle not
/// started, or a canned cycle without a feed. `letter`: the rotary axis,
/// if the post has one.
pub fn read_cuts(program: &str, letter: Option<char>) -> Vec<Cutting> {
    scan(program, letter, true).1
}

fn scan(program: &str, letter: Option<char>, strict: bool) -> (Vec<Cut>, Vec<Cutting>) {
    let mut mode: Option<Mode> = None;
    let mut unit = None;
    let mut motion = -1;
    let mut plane = false;
    let mut spindle = false;
    let mut cutting = Vec::new();
    // The feed in effect; none after a change of mode.
    let mut feed: Option<f64> = None;
    let mut at: [Option<f64>; 4] = [None; 4];
    let mut cuts = Vec::new();
    for (line, text) in program.lines().enumerate() {
        // UCCNC has no unit codes: its programs name the unit in a comment.
        if text.starts_with("(Unit G20:") {
            unit = Some(25.4);
        } else if text.starts_with("(Unit G21:") {
            unit = Some(1.0);
        }
        // Marlin's operator switches the spindle where M0 asks for it, and
        // the feed there is always in units per minute (#39).
        if text.starts_with("M0 Start the spindle: ") {
            spindle = true;
            mode = Some(Mode::PerMinute);
        }
        spindle &= text != "M0 Stop the spindle";
        let text = code(text);
        let fail = |why: &str| -> ! { panic!("line {}: `{text}`: {why}", line + 1) };
        let mut to = at;
        let (mut f, mut moves, mut other) = (None, false, false);
        for w in text.split_whitespace() {
            let (l, v) = w.split_at(1);
            let l = l.chars().next().unwrap();
            let Ok(v) = v.parse::<f64>() else { continue };
            match l {
                'G' if v == 93.0 || v == 94.0 => {
                    let new = if v == 93.0 {
                        Mode::Inverse
                    } else {
                        Mode::PerMinute
                    };
                    if mode != Some(new) {
                        feed = None;
                    }
                    mode = Some(new);
                }
                'G' if v == 17.0 || v == 18.0 || v == 19.0 => plane = true,
                'M' if v == 3.0 || v == 4.0 => spindle = true,
                'M' if v == 5.0 => spindle = false,
                'G' if v == 20.0 => unit = Some(25.4),
                'G' if v == 21.0 => unit = Some(1.0),
                'G' if (0.0..=3.0).contains(&v) => motion = v as i32,
                'G' if v == 4.0 || v == 10.0 || v == 43.0 || v == 53.0 => other = true,
                'G' if (73.0..=89.0).contains(&v) && v != 80.0 => {
                    if mode != Some(Mode::PerMinute) {
                        fail("a canned cycle outside G94");
                    }
                    motion = 81;
                }
                'G' if v == 80.0 => motion = 0,
                'M' if [2.0, 6.0, 30.0].contains(&v) && mode == Some(Mode::Inverse) => {
                    fail("a tool change or the program's end in G93");
                }
                'F' => f = Some(v),
                _ => {
                    let axis = match l {
                        'X' => 0,
                        'Y' => 1,
                        'Z' => 2,
                        _ if Some(l) == letter => 3,
                        _ => continue,
                    };
                    moves = true;
                    let u = if axis == 3 {
                        1.0
                    } else {
                        unit.unwrap_or_else(|| fail("a move before G20 or G21"))
                    };
                    to[axis] = Some(v * u);
                }
            }
        }
        if let Some(f) = f {
            if f <= 0.0 {
                fail("a feed of 0");
            }
            feed = Some(f);
        }
        if other {
            continue;
        }
        if !moves {
            if f.is_some() && mode == Some(Mode::Inverse) {
                fail("a feed in G93 without a move");
            }
            continue;
        }
        let from = std::mem::replace(&mut at, to);
        if strict && motion < 0 {
            fail("a move before G0, G1, G2 or G3");
        }
        if strict && motion == 81 && feed.is_none() {
            fail("a canned cycle without a feed");
        }
        if motion == 0 || motion == 81 {
            continue;
        }
        if strict && matches!(motion, 2 | 3) && !plane {
            fail("an arc before the plane is set");
        }
        if strict && !spindle {
            fail("a cut with the spindle not started");
        }
        let Some(mode) = mode else {
            fail("a cut before the feed mode is set")
        };
        if mode == Mode::Inverse && f.is_none() {
            fail("a cut in G93 without F");
        }
        if feed.is_none() {
            fail("a cut without a feed after a change of feed mode");
        }
        cutting.push(Cutting {
            line,
            text: text.clone(),
            feed: feed.unwrap(),
            inverse: mode == Mode::Inverse,
            unit: unit.unwrap_or(1.0),
        });
        let (Some(p), Some(q)) = (known(from), known(to)) else {
            continue;
        };
        if p[3] == q[3] {
            continue;
        }
        assert_eq!(motion, 1, "line {}: an arc that turns", line + 1);
        let feed = feed.unwrap();
        let linear = distance([p[0], p[1], p[2]], [q[0], q[1], q[2]]);
        let turn = (q[3] - p[3]).abs();
        let minutes = match mode {
            Mode::Inverse => 1.0 / feed,
            Mode::PerMinute if linear > 0.0 => linear / (feed * unit.unwrap()),
            Mode::PerMinute => turn / feed,
        };
        cuts.push(Cut {
            line,
            text: text.clone(),
            minutes,
            turn,
            tip: tip_way(p, q),
        });
    }
    (cuts, cutting)
}

fn known(p: [Option<f64>; 4]) -> Option<[f64; 4]> {
    Some([p[0]?, p[1]?, p[2]?, p[3].unwrap_or(0.0)])
}

/// The feeds and the result of a toolpath, in the place the line map names.
pub type Meant = (Feeds, Arc<ToolpathResult>);

/// What [`measure`] found in a program.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// Cuts that turn the axis.
    pub cuts: usize,
    /// The most a cut is faster, and slower, than the toolpath means.
    pub faster: f64,
    pub slower: f64,
    /// The fastest the axis is asked to turn, and what that cut means,
    /// rev/min.
    pub asked: f64,
    pub meant: f64,
    /// The cut that is the most too fast.
    pub worst: String,
}

/// Compares the time of every cut of `out` that turns the axis with the
/// time the toolpath means: the way of the tool tip on the part at the feed
/// of its segment. `toolpath(setup, toolpath)` gives what it means.
pub fn measure(
    name: &str,
    out: &PostOutput,
    letter: char,
    toolpath: &dyn Fn(usize, usize) -> Meant,
) -> Found {
    let mut found = Found::default();
    for (k, text) in out.files.iter().enumerate() {
        for cut in read(text, letter) {
            let e = out
                .line_map
                .iter()
                .find(|e| e.file == k && e.line == cut.line)
                .unwrap_or_else(|| panic!("{name}: `{}` is of no toolpath", cut.text));
            let (feeds, result) = toolpath(e.setup, e.toolpath);
            let seg = &result.passes()[e.pass].segments[e.segment];
            let feed = feeds.get(seg.motion().unwrap().feed).unwrap();
            let meant = cut.tip / feed;
            let faster = meant / cut.minutes;
            found.cuts += 1;
            if faster > found.faster {
                found.faster = faster;
                found.worst = format!("line {}: {}", cut.line + 1, cut.text);
            }
            found.slower = found.slower.max(1.0 / faster);
            let asked = cut.turn / 360.0 / cut.minutes;
            if asked > found.asked {
                found.asked = asked;
                found.meant = cut.turn / 360.0 / meant;
            }
        }
    }
    println!(
        "{name}: {} cuts turn; at most {:.4} times too fast and {:.4} times too slow; the axis is \
         asked for {:.1} rev/min where {:.1} is meant; {}",
        found.cuts, found.faster, found.slower, found.asked, found.meant, found.worst
    );
    found
}

/// The time every segment of `result` that turns takes by its own ends,
/// against the program's: the whole program cuts as long as the toolpaths
/// mean, so that no line is missing from the comparison of [`measure`].
pub fn total_minutes(parts: &[Meant]) -> f64 {
    let at = |p: &AxisPos| [p.xyz.x(), p.xyz.y(), p.xyz.z(), p.a.unwrap_or(0.0)];
    let mut t = 0.0;
    for (feeds, result) in parts {
        for s in result.segments() {
            let (Some(a), Some(b), Some(m)) = (s.start(), s.end(), s.motion()) else {
                continue;
            };
            if let Some(f) = feeds.get(m.feed)
                && a.a != b.a
            {
                t += tip_way(at(a), at(b)) / f;
            }
        }
    }
    t
}

/// Every cut takes the time its toolpath means within 1 %, so the axis
/// never turns more than 1 % faster than meant.
pub fn within_one_percent(name: &str, f: &Found) {
    assert!(f.cuts > 0, "{name}: no cut turns the axis");
    assert!(f.faster <= 1.01, "{name}: {f:?}");
    assert!(f.slower <= 1.01, "{name}: {f:?}");
}

/// A move of a file read on its own: whether it cuts (G1 to G3), where it
/// goes (X, Y, Z in program units, as the controller keeps them), whether the
/// spindle runs at that line and the text of the line (#119).
#[derive(Clone, Debug)]
pub struct Move {
    pub line: usize,
    pub cuts: bool,
    pub to: [Option<f64>; 3],
    pub spindle: bool,
    pub text: String,
}

/// Every G0 to G3 move of one file with its modal position. A move with no
/// G word uses the motion before it.
pub fn read_moves(program: &str) -> Vec<Move> {
    let (mut motion, mut at, mut spindle) = (-1, [None; 3], false);
    let mut out = Vec::new();
    for (line, text) in program.lines().enumerate() {
        let text = code(text);
        // The top of the machine is above every height of the part.
        if text.contains("G53") {
            at[2] = Some(f64::INFINITY);
            continue;
        }
        let mut moved = false;
        for w in text.split_whitespace() {
            let (l, v) = w.split_at(1);
            let Ok(v) = v.parse::<f64>() else { continue };
            match l {
                "G" if (0.0..=3.0).contains(&v) => motion = v as i32,
                "M" if v == 3.0 || v == 4.0 => spindle = true,
                "M" if v == 5.0 => spindle = false,
                "X" | "Y" | "Z" => {
                    at["XYZ".find(l).unwrap()] = Some(v);
                    moved = true;
                }
                _ => {}
            }
        }
        if moved && motion >= 0 {
            out.push(Move {
                line,
                cuts: motion > 0,
                to: at,
                spindle,
                text,
            });
        }
    }
    out
}
