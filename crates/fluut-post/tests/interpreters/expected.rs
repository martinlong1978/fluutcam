// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a program must do, worked out from the job itself and not from
//! anything the emitter or the post says: the toolpath's way, feeds, spindle,
//! coolant, tool and work offset. The one thing added is controller cutter
//! compensation, which the controller, not FluutCAM, turns into a way.

use super::trace::{Pos, arc_steps};
use fluut_geom::Vec3;
use fluut_path::{AxisPos, CompSide, CycleKind, CycleParams, FeedRef, MarkerKind, Segment};
use fluut_post::{Coolant, PostJob};

/// The state a cut must be made in.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Want {
    pub rpm: f64,
    pub flood: bool,
    pub mist: bool,
    pub offset: u32,
    pub tool: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Item {
    /// The first cut after here is with another tool than the one before.
    ToolChange,
    /// A rapid of the toolpath, or the way to its start.
    Rapid {
        to: Pos,
    },
    /// A cut through `path`, at `feed` mm/min. `radius` is that of a rotary
    /// move: the way of a degree of A on the part.
    Cut {
        path: Vec<Pos>,
        feed: f64,
        radius: f64,
        want: Want,
    },
    Hole {
        at: Pos,
        cycle: CycleParams,
        feed: f64,
        want: Want,
    },
    Dwell(f64),
    Stop {
        optional: bool,
    },
}

/// How the program is expected to differ from the job.
#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub struct Options {
    /// Each tool has its own file.
    pub file_per_tool: bool,
    /// The controller switches mist coolant.
    pub mist: bool,
    /// The machine's positive A is the other way round.
    pub reversed: bool,
    /// The radius of the tool in the controller's table, for cutter
    /// compensation.
    pub comp_radius: f64,
}

fn offset_number(o: &str) -> u32 {
    match o {
        "G54" => 1,
        "G55" => 2,
        "G56" => 3,
        other => panic!("the reference job has no offset {other}"),
    }
}

fn pos(p: &AxisPos, a: f64, sign: f64) -> Pos {
    [p.xyz.x(), p.xyz.y(), p.xyz.z(), p.a.map_or(a, |v| sign * v)]
}

/// The way of the tool to the left or right of the lines through `points`,
/// which are turned on at the first point and off after the last: the end of
/// each line is where the offsets of it and the next one meet.
fn compensate(points: &[Pos], side: CompSide, radius: f64) -> Vec<Pos> {
    let turn = match side {
        CompSide::Left => 1.0,
        CompSide::Right => -1.0,
    };
    let lines: Vec<([f64; 2], [f64; 2])> = points
        .windows(2)
        .map(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
            let d = [d[0] / l, d[1] / l];
            let n = [-d[1] * turn * radius, d[0] * turn * radius];
            ([w[1][0] + n[0], w[1][1] + n[1]], d)
        })
        .collect();
    let mut out = vec![points[0]];
    for (i, (p, d)) in lines.iter().enumerate() {
        let mut to = points[i + 1];
        let meet = lines.get(i + 1).and_then(|(q, e)| {
            let cross = d[0] * e[1] - d[1] * e[0];
            (cross.abs() > 1e-9).then(|| {
                let t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / cross;
                [p[0] + d[0] * t, p[1] + d[1] * t]
            })
        });
        let end = meet.unwrap_or(*p);
        to[0] = end[0];
        to[1] = end[1];
        out.push(to);
    }
    out
}

/// The items of each file the program must be.
pub fn expected(job: &PostJob, o: Options) -> Vec<Vec<Item>> {
    let sign = if o.reversed { -1.0 } else { 1.0 };
    let mut files = vec![Vec::new()];
    let mut tool = None;
    let mut a = 0.0;
    for setup in &job.setups {
        if let Some(v) = setup.index_a {
            a = sign * v;
        }
        for tp in &setup.toolpaths {
            let Some(start) = tp.result.segments().find_map(Segment::start) else {
                continue;
            };
            if tool != Some(tp.tool.number) {
                if tool.is_some() {
                    if o.file_per_tool {
                        files.push(Vec::new());
                    } else {
                        files.last_mut().unwrap().push(Item::ToolChange);
                    }
                }
                tool = Some(tp.tool.number);
            }
            let items: &mut Vec<Item> = files.last_mut().unwrap();
            let want = Want {
                rpm: tp.spindle_rpm,
                flood: tp.coolant == Coolant::Flood,
                mist: o.mist && tp.coolant == Coolant::Mist,
                offset: offset_number(&setup.work_offset),
                tool: tp.tool.number,
            };
            let feed = |f: FeedRef| tp.feeds.get(f);
            let mut at = pos(start, a, sign);
            items.push(Item::Rapid { to: at });
            for pass in tp.result.passes() {
                if let Some(side) = pass.comp {
                    let mut points = vec![at];
                    let mut cut_feed = 0.0;
                    for seg in &pass.segments {
                        let Segment::Line { b, m, .. } = seg else {
                            panic!("compensated passes of the reference job are lines");
                        };
                        cut_feed = feed(m.feed).expect("a compensated cut");
                        points.push(pos(b, a, sign));
                    }
                    for w in compensate(&points, side, o.comp_radius).windows(2) {
                        items.push(Item::Cut {
                            path: w.to_vec(),
                            feed: cut_feed,
                            radius: 0.0,
                            want,
                        });
                        at = w[1];
                    }
                    continue;
                }
                for seg in &pass.segments {
                    match seg {
                        Segment::Line { a: from, b, m } => {
                            let to = pos(b, a, sign);
                            let from = pos(from, a, sign);
                            let up = from[..2] == to[..2] && to[2] > at[2];
                            if feed(m.feed).is_none() && up && at[..2] != to[..2] {
                                // The compensation ends: straight up beside
                                // the path, and only then across (#198).
                                let to = [at[0], at[1], to[2], to[3]];
                                items.push(Item::Rapid { to });
                            }
                            items.push(match feed(m.feed) {
                                None => Item::Rapid { to },
                                Some(f) => Item::Cut {
                                    path: vec![at, to],
                                    feed: f,
                                    radius: 0.0,
                                    want,
                                },
                            });
                            at = to;
                        }
                        Segment::Arc {
                            a: from,
                            centre,
                            normal,
                            sweep,
                            m,
                            b,
                        }
                        | Segment::Helix {
                            a: from,
                            centre,
                            normal,
                            sweep,
                            m,
                            b,
                        } => {
                            let n = normal.get();
                            let v = from.xyz - *centre;
                            let rise = (b.xyz - from.xyz).dot(n);
                            let steps = arc_steps(*sweep);
                            let path: Vec<Pos> = (0..=steps)
                                .map(|k| {
                                    let f = k as f64 / steps as f64;
                                    let (s, c) = (libm::sin(sweep * f), libm::cos(sweep * f));
                                    let along: Vec3 = n * (v.dot(n));
                                    let p = *centre
                                        + (v * c + n.cross(v) * s + along * (1.0 - c))
                                        + n * (rise * f);
                                    [p.x(), p.y(), p.z(), at[3]]
                                })
                                .collect();
                            at = path[steps];
                            items.push(Item::Cut {
                                path,
                                feed: feed(m.feed).expect("an arc is a cut"),
                                radius: 0.0,
                                want,
                            });
                        }
                        Segment::Rotary { b, radius, m, .. } => {
                            let to = pos(b, at[3], sign);
                            items.push(match feed(m.feed) {
                                None => Item::Rapid { to },
                                Some(f) => Item::Cut {
                                    path: vec![at, to],
                                    feed: f,
                                    radius: *radius,
                                    want,
                                },
                            });
                            at = to;
                        }
                        Segment::Cycle { cycle, m, .. } => {
                            let f = match (cycle.kind, tp.tap_pitch) {
                                (CycleKind::Tap, Some(p)) => p * tp.spindle_rpm,
                                _ => feed(m.feed).expect("a cycle cuts"),
                            };
                            items.push(Item::Hole {
                                at,
                                cycle: *cycle,
                                feed: f,
                                want,
                            });
                        }
                        Segment::Marker { kind } => match kind {
                            MarkerKind::Dwell(s) => items.push(Item::Dwell(*s)),
                            MarkerKind::Stop => items.push(Item::Stop { optional: false }),
                            MarkerKind::OptionalStop => items.push(Item::Stop { optional: true }),
                            _ => {}
                        },
                        other => panic!("the reference job has no {other:?}"),
                    }
                }
            }
        }
    }
    files
}
