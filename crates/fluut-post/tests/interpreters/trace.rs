// SPDX-License-Identifier: MIT OR Apache-2.0

//! What an interpreter says a program does, in one form for all of them: the
//! way of the tool in program coordinates (mm and degrees), with the state it
//! moves in. Read from the canonical calls LinuxCNC's `rs274` prints, and
//! from the lines the harnesses beside this file write for Grbl and grblHAL.

use std::f64::consts::{PI, TAU};

/// X, Y, Z in mm and A in degrees.
pub type Pos = [f64; 4];

/// How fast a cut goes.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Feed {
    /// mm/min along the way.
    PerMin(f64),
    /// The whole line takes this long (inverse time).
    Minutes(f64),
}

/// What is on while the tool moves.
#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub struct State {
    pub rpm: f64,
    /// 1 clockwise (M3), -1 counterclockwise (M4), 0 stopped.
    pub spindle: i8,
    pub flood: bool,
    pub mist: bool,
    /// 1 is G54.
    pub offset: u32,
    /// The tool the controller holds; 0 where the program names none.
    pub tool: u32,
    /// The tool length offset in force, mm.
    pub tlo: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// A move through `path` (its first point is where it starts).
    Move {
        path: Vec<Pos>,
        feed: Option<Feed>,
        state: State,
    },
    /// A tap that the controller ties to the spindle: down to `bottom` and
    /// back.
    RigidTap {
        from: Pos,
        bottom: Pos,
        state: State,
    },
    Dwell(f64),
    /// M0, or M1 where `optional`.
    Stop {
        optional: bool,
        state: State,
    },
    End {
        state: State,
    },
}

/// Degrees between the points an arc is read as.
const ARC_STEP: f64 = 0.25;

/// A number of points that follows an arc of `sweep` radians closely.
pub fn arc_steps(sweep: f64) -> usize {
    ((sweep.abs() * 180.0 / PI / ARC_STEP).ceil() as usize).max(8)
}

fn numbers(args: &str) -> Vec<f64> {
    args.split([',', ' '])
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

struct Canon {
    events: Vec<Event>,
    state: State,
    pos: Pos,
    /// mm per program unit.
    unit: f64,
    plane: [usize; 3],
    rate: f64,
    inverse: bool,
    origin: [f64; 4],
    speed: f64,
    direction: i8,
}

impl Canon {
    fn point(&self, v: &[f64]) -> Pos {
        [v[0] * self.unit, v[1] * self.unit, v[2] * self.unit, v[3]]
    }

    fn state(&self) -> State {
        State {
            rpm: self.speed,
            spindle: self.direction,
            ..self.state
        }
    }

    /// The feed of a move to the end of `path`: in inverse time, `rs274`
    /// gives the rate that makes the line take 1/F minutes, along X, Y and Z
    /// where one of them moves, else in degrees of A.
    fn feed(&self, path: &[Pos]) -> Feed {
        if !self.inverse {
            return Feed::PerMin(self.rate * self.unit);
        }
        let mut linear = 0.0;
        for w in path.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
            linear += (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() / self.unit;
        }
        let length = if linear > 1e-6 {
            linear
        } else {
            (path[path.len() - 1][3] - path[0][3]).abs()
        };
        Feed::Minutes(length / self.rate)
    }

    fn move_to(&mut self, path: Vec<Pos>, cut: bool) {
        let feed = cut.then(|| self.feed(&path));
        self.pos = path[path.len() - 1];
        let state = self.state();
        self.events.push(Event::Move { path, feed, state });
    }

    /// `ARC_FEED(end1, end2, centre1, centre2, turns, end3, a, b, c)`, in the
    /// axes of the plane selected.
    fn arc(&mut self, v: &[f64]) {
        let u = self.unit;
        let [i, j, k] = self.plane;
        let start = self.pos;
        let (c1, c2) = (v[2] * u, v[3] * u);
        let (e1, e2, e3) = (v[0] * u, v[1] * u, v[5] * u);
        let turns = v[4];
        let a0 = libm::atan2(start[j] - c2, start[i] - c1);
        let a1 = libm::atan2(e2 - c2, e1 - c1);
        let mut sweep = a1 - a0;
        if turns > 0.0 {
            while sweep <= 1e-9 {
                sweep += TAU;
            }
            sweep += (turns - 1.0) * TAU;
        } else {
            while sweep >= -1e-9 {
                sweep -= TAU;
            }
            sweep += (turns + 1.0) * TAU;
        }
        let r0 = libm::sqrt((start[i] - c1) * (start[i] - c1) + (start[j] - c2) * (start[j] - c2));
        let r1 = libm::sqrt((e1 - c1) * (e1 - c1) + (e2 - c2) * (e2 - c2));
        let n = arc_steps(sweep);
        let mut path = vec![start];
        for s in 1..=n {
            let f = s as f64 / n as f64;
            let ang = a0 + sweep * f;
            let r = r0 + (r1 - r0) * f;
            let mut p = start;
            p[i] = c1 + r * libm::cos(ang);
            p[j] = c2 + r * libm::sin(ang);
            p[k] = start[k] + (e3 - start[k]) * f;
            path.push(p);
        }
        path[n][i] = e1;
        path[n][j] = e2;
        path[n][k] = e3;
        self.move_to(path, true);
    }
}

/// The canonical calls `rs274 -g` printed. A line that is none of them is an
/// error message of the interpreter, and so is an output with no program end.
pub fn parse_rs274(text: &str) -> Result<Vec<Event>, String> {
    let mut c = Canon {
        events: Vec::new(),
        state: State {
            offset: 1,
            ..State::default()
        },
        pos: [0.0; 4],
        unit: 1.0,
        plane: [0, 1, 2],
        rate: 0.0,
        inverse: false,
        origin: [0.0; 4],
        speed: 0.0,
        direction: 0,
    };
    let mut ended = false;
    let mut first_offset = true;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line == "executing" {
            continue;
        }
        let call = line
            .split_once(' ')
            .filter(|(n, _)| n.parse::<u64>().is_ok())
            .and_then(|(_, rest)| rest.trim_start().split_once(' '))
            .and_then(|(_, rest)| rest.trim().strip_suffix(')'))
            .and_then(|rest| rest.split_once('('));
        let Some((name, args)) = call else {
            return Err(format!("the interpreter says: {line}\n{}", tail(text)));
        };
        let v = numbers(args);
        match name {
            "USE_LENGTH_UNITS" => {
                let unit = if args.contains("INCHES") { 25.4 } else { 1.0 };
                c.unit = unit;
            }
            "SELECT_PLANE" => {
                c.plane = match args {
                    "CANON_PLANE_XY" => [0, 1, 2],
                    "CANON_PLANE_XZ" => [2, 0, 1],
                    "CANON_PLANE_YZ" => [1, 2, 0],
                    _ => return Err(format!("unknown plane {args}")),
                };
            }
            "SET_G5X_OFFSET" => {
                // Program coordinates move when the offset changes.
                let new = c.point(&v[1..5]);
                if !first_offset {
                    for (p, (o, n)) in c.pos.iter_mut().zip(c.origin.iter().zip(new)) {
                        *p += o - n;
                    }
                } else {
                    // Machine zero in program coordinates.
                    for (p, n) in c.pos.iter_mut().zip(new) {
                        *p = -n;
                    }
                    first_offset = false;
                }
                c.origin = new;
                c.state.offset = v[0] as u32;
            }
            "USE_TOOL_LENGTH_OFFSET" => {
                let z = v[2] * c.unit;
                c.pos[2] += c.state.tlo - z;
                c.state.tlo = z;
            }
            "CHANGE_TOOL" => c.state.tool = v[0] as u32,
            "SET_SPINDLE_SPEED" => c.speed = v[1],
            "START_SPINDLE_CLOCKWISE" => c.direction = 1,
            "START_SPINDLE_COUNTERCLOCKWISE" => c.direction = -1,
            "STOP_SPINDLE_TURNING" => c.direction = 0,
            "FLOOD_ON" => c.state.flood = true,
            "FLOOD_OFF" => c.state.flood = false,
            "MIST_ON" => c.state.mist = true,
            "MIST_OFF" => c.state.mist = false,
            "SET_FEED_RATE" => c.rate = v[0],
            // `SET_FEED_MODE(spindle, mode)`: what inverse time does is told
            // by the comment the interpreter adds.
            "COMMENT" if args.contains("interpreter: feed mode set to inverse time") => {
                c.inverse = true;
            }
            "COMMENT" if args.contains("interpreter: feed mode set to units per") => {
                c.inverse = false;
            }
            "STRAIGHT_TRAVERSE" => {
                let to = c.point(&v);
                c.move_to(vec![c.pos, to], false);
            }
            "STRAIGHT_FEED" => {
                let to = c.point(&v);
                c.move_to(vec![c.pos, to], true);
            }
            "ARC_FEED" => c.arc(&v),
            "RIGID_TAP" => {
                let mut bottom = c.pos;
                let at = [v[v.len() - 3], v[v.len() - 2], v[v.len() - 1]];
                for k in 0..3 {
                    bottom[k] = at[k] * c.unit;
                }
                let (from, state) = (c.pos, c.state());
                c.events.push(Event::RigidTap {
                    from,
                    bottom,
                    state,
                });
            }
            "DWELL" => c.events.push(Event::Dwell(v[0])),
            "PROGRAM_STOP" => c.events.push(Event::Stop {
                optional: false,
                state: c.state(),
            }),
            "OPTIONAL_PROGRAM_STOP" => c.events.push(Event::Stop {
                optional: true,
                state: c.state(),
            }),
            "PROGRAM_END" => {
                ended = true;
                c.events.push(Event::End { state: c.state() });
            }
            _ => {}
        }
    }
    if !ended {
        return Err(format!(
            "the interpreter did not reach the end of the program\n{}",
            tail(text)
        ));
    }
    Ok(c.events)
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

/// The lines of a Grbl harness (see `grbl_harness.c`):
/// `M r|f|i x y z a feed spindle rpm flood mist offset tool`, `D seconds`,
/// `P spindle flood mist` (a program pause), `E` (program end) and `X code`.
/// Other lines are what the controller itself answers.
pub fn parse_harness(text: &str) -> Result<Vec<Event>, String> {
    let mut events = Vec::new();
    let mut pos: Option<Pos> = None;
    let mut state = State {
        offset: 1,
        ..State::default()
    };
    let mut ended = false;
    for line in text.lines() {
        let Some(line) = line.strip_prefix("@ ") else {
            continue;
        };
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        match kind {
            "M" => {
                let (move_kind, rest) = rest.split_once(' ').ok_or("short move")?;
                let v = numbers(rest);
                if v.len() != 11 {
                    return Err(format!("move line: {line}"));
                }
                let to = [v[0], v[1], v[2], v[3]];
                let feed = match move_kind {
                    "r" => None,
                    "f" => Some(Feed::PerMin(v[4])),
                    "i" => Some(Feed::Minutes(1.0 / v[4])),
                    _ => return Err(format!("move line: {line}")),
                };
                state = State {
                    spindle: v[5] as i8,
                    rpm: v[6],
                    flood: v[7] != 0.0,
                    mist: v[8] != 0.0,
                    offset: v[9] as u32,
                    tool: v[10] as u32,
                    tlo: 0.0,
                };
                events.push(Event::Move {
                    path: vec![pos.unwrap_or(to), to],
                    feed,
                    state,
                });
                pos = Some(to);
            }
            "D" => events.push(Event::Dwell(numbers(rest).first().copied().unwrap_or(0.0))),
            "P" => {
                let v = numbers(rest);
                events.push(Event::Stop {
                    optional: v.get(3).is_some_and(|o| *o != 0.0),
                    state: State {
                        spindle: v[0] as i8,
                        flood: v[1] != 0.0,
                        mist: v[2] != 0.0,
                        ..state
                    },
                });
            }
            "E" => {
                ended = true;
                let v = numbers(rest);
                events.push(Event::End {
                    state: State {
                        spindle: v[0] as i8,
                        flood: v[1] != 0.0,
                        mist: v[2] != 0.0,
                        ..state
                    },
                });
            }
            "X" => {
                return Err(format!(
                    "the controller refuses a line: {line}\n{}",
                    tail(text)
                ));
            }
            _ => return Err(format!("unknown harness line: {line}")),
        }
    }
    if !ended {
        return Err(format!(
            "the controller did not reach the end of the program\n{}",
            tail(text)
        ));
    }
    Ok(events)
}
