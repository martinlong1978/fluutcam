// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whole posted programs against fixtures, part and stock that are known by
//! construction (#166). A project with random fixtures, tools and toolpaths
//! is calculated and posted, the G-code is read back, and the cutter, the
//! shank and the holder are followed along every move of it. The measure
//! uses nothing of the program but its G-code and its warnings.
//!
//! `AUDIT_CASES`, `AUDIT_SEED` and `AUDIT_ONLY` as in the `audit` test of
//! `fluut-cam`. `AUDIT_SHOW=1` prints the project and the program.

#[path = "audit_program/gcode.rs"]
mod gcode;
#[path = "audit_program/project.rs"]
mod project;
#[path = "audit_program/solid.rs"]
mod solid;
#[path = "../../fluut-cam/tests/support/mod.rs"]
mod support;

use fluut_geom::Point3;
use gcode::{Kind, Move, read};
use project::{Job, Tl};
use rayon::prelude::*;
use solid::Fix;
use std::collections::BTreeMap;
use support::audit::{Around, Columns, Shape};
use support::parts::Rng;

fn var(n: &str) -> Option<u64> {
    std::env::var(n).ok().map(|v| v.parse().unwrap())
}

/// A contact that counts, mm: posted numbers are rounded to 0.001.
const TOUCH: f64 = 0.01;

/// The longest step along a move, mm.
const STEP: f64 = 0.1;

#[derive(Default)]
struct Found {
    programs: usize,
    toolpaths: usize,
    contacts: usize,
    refused: BTreeMap<String, usize>,
    told: BTreeMap<String, usize>,
    bad: Vec<(f64, String)>,
}

impl Found {
    fn add(&mut self, o: Found) {
        self.programs += o.programs;
        self.toolpaths += o.toolpaths;
        self.contacts += o.contacts;
        for (k, n) in o.refused {
            *self.refused.entry(k).or_default() += n;
        }
        for (k, n) in o.told {
            *self.told.entry(k).or_default() += n;
        }
        self.bad.extend(o.bad);
    }

    fn end(mut self, name: &str) {
        self.bad.sort_by(|a, b| b.0.total_cmp(&a.0));
        eprintln!(
            "{name}: {} programs, {} toolpaths, {} with a contact, {} faults; refused {:?}; told {:?}",
            self.programs,
            self.toolpaths,
            self.contacts,
            self.bad.len(),
            self.refused,
            self.told
        );
        let list: Vec<&str> = self.bad.iter().take(25).map(|b| b.1.as_str()).collect();
        assert!(list.is_empty(), "{name}:\n{}", list.join("\n"));
    }
}

/// The deepest contact of one toolpath, or of its moves over a fixture.
#[derive(Clone, Debug, Default)]
struct Worst {
    deep: f64,
    text: String,
}

impl Worst {
    fn see(&mut self, deep: f64, text: impl FnOnce() -> String) {
        if deep > self.deep.max(TOUCH) {
            *self = Worst { deep, text: text() };
        }
    }
}

/// The parts of a tool: name, radius, from and to above the tip.
fn parts(t: &Tl) -> Vec<(&'static str, f64, f64, f64)> {
    vec![
        ("cutter", 0.5 * t.d, 0.0, t.flute),
        ("shank", 0.5 * t.shank, t.flute, t.length),
        ("holder", 0.5 * t.holder.0, t.length, t.length + t.holder.1),
    ]
}

fn steps(m: &Move) -> usize {
    let d = [0, 1, 2].map(|i| m.b[i] - m.a[i]);
    let far = libm::hypot(m.a[1], m.a[2]).max(libm::hypot(m.b[1], m.b[2])) + 20.0;
    let way = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        + ((m.b[3] - m.a[3]).to_radians() * far).abs();
    (way / STEP).ceil().max(1.0) as usize
}

/// Every contact of the tool with a fixture must be told, and the moves
/// between cuts may have none.
fn against_fixtures(job: &Job, moves: &[Move], told: &[Vec<String>], f: &mut Found) {
    let mut any: Vec<Worst> = vec![Worst::default(); job.paths.len()];
    let mut away: Vec<Worst> = vec![Worst::default(); job.paths.len()];
    let mut last = 0;
    for m in moves {
        let Some(k) = m.path else { continue };
        let setup = job.paths[k].setup;
        // The way to the next Setup goes over the fixtures of both.
        let before = &job.setups[job.paths[last].setup];
        if m.kind != Kind::Rapid {
            last = k;
        }
        let tool = &job.tools[job.paths[k].tool];
        let mut fixtures: Vec<&Fix> = job.setups[setup].fixtures.iter().collect();
        if job.paths[last].setup != setup {
            fixtures.extend(&before.fixtures);
        }
        for (part, r, from, to) in parts(tool) {
            for fx in &fixtures {
                if !fx.near(m, r, from) {
                    continue;
                }
                let n = steps(m);
                for i in 0..=n {
                    let p = m.at(i as f64 / n as f64);
                    let deep = fx.depth(p, r, from, to);
                    let text = || {
                        format!(
                            "{deep:.3} of the {part} in the {} at {p:.3?}, {:?} `{}` (line {})",
                            fx.kind, m.kind, m.text, m.line
                        )
                    };
                    any[k].see(deep, text);
                    let level = m.a[0] != m.b[0] || m.a[1] != m.b[1] || m.a[3] != m.b[3];
                    if m.kind == Kind::Rapid && level {
                        away[k].see(deep, text);
                    }
                }
            }
        }
    }
    for (k, p) in job.paths.iter().enumerate() {
        let head = format!("case {} T{k} {}", job.case, p.what);
        if any[k].deep > 0.0 {
            f.contacts += 1;
            if !told[k]
                .iter()
                .any(|c| c == "cam.fixture.cut" || c == "setup.fixtures.left")
            {
                f.bad.push((
                    any[k].deep,
                    format!("NOT TOLD {}: {head}; told {:?}", any[k].text, told[k]),
                ));
            }
        }
        if away[k].deep > 0.0 {
            f.bad
                .push((away[k].deep, format!("RAPID {}: {head}", away[k].text)));
        }
    }
}

/// The cutter of `t`.
fn shape(t: &Tl) -> Shape {
    let cone = |half: f64| {
        let (s, c) = libm::sincos(half.to_radians());
        Some((0.0, s, c))
    };
    Shape {
        r: 0.5 * t.d,
        corner: t.corner,
        cone: match t.shape {
            "v" => cone(45.0),
            "drill" => cone(59.0),
            _ => None,
        },
        low: 0.0,
    }
}

fn point(p: [f64; 4]) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}

/// What the holder and the shank may be in by the tolerance, mm.
const NEAR: f64 = 0.05;

/// The faults of each toolpath, the worst of each `label`.
#[derive(Default)]
struct ByLabel(BTreeMap<(usize, &'static str), Worst>);

impl ByLabel {
    fn see(&mut self, k: usize, label: &'static str, deep: f64, m: &Move, p: [f64; 4]) {
        if deep <= 0.0 {
            return;
        }
        self.0.entry((k, label)).or_default().see(deep, || {
            format!(
                "{deep:.3} at {p:.3?}, {:?} `{}` (line {})",
                m.kind, m.text, m.line
            )
        });
    }

    fn end(self, job: &Job, told: &[Vec<String>], f: &mut Found) {
        for ((k, label), w) in self.0 {
            f.bad.push((
                w.deep,
                format!(
                    "{label} {}: case {} T{k} {}; told {:?}",
                    w.text, job.case, job.paths[k].what, told[k]
                ),
            ));
        }
    }
}

/// The shank and the holder against the part and what is left of the stock,
/// and the cutter against that on rapid moves.
fn against_work(job: &Job, moves: &[Move], told: &[Vec<String>], f: &mut Found) {
    let part = job.part.as_ref().unwrap();
    let mut left = Columns::block(job.stock.0, job.stock.1, 0.47);
    let mut bad = ByLabel::default();
    for m in moves {
        let Some(k) = m.path else { continue };
        let tool = &job.tools[job.paths[k].tool];
        let cut = shape(tool);
        let n = steps(m).div_ceil(2);
        for i in 0..n {
            let (p, q) = (m.at(i as f64 / n as f64), m.at((i + 1) as f64 / n as f64));
            let (x, y, z) = (
                q[0] - job.shift[0],
                q[1] - job.shift[1],
                q[2] - job.shift[2],
            );
            // Where the tip is in the part the part is not checked.
            let inside = part.depth(x, y, 0.0, z + 1e-3) >= 0.0 && z < part.height(x, y) - 1e-3;
            for (name, r, from, _) in &parts(tool)[1..] {
                let at = q[2] + from;
                let (on_part, on_stock) = if *name == "shank" {
                    ("SHANK IN PART", "SHANK IN STOCK")
                } else {
                    ("HOLDER IN PART", "HOLDER IN STOCK")
                };
                if !inside {
                    let deep = part.depth(x, y, *r, z + from);
                    bad.see(k, on_part, deep - NEAR, m, q);
                }
                if at < job.stock.1[2] - NEAR {
                    let (c, mut top) = (point(q), f64::NEG_INFINITY);
                    left.near(c, c, *r, |i| {
                        if left.top[i] > top {
                            let e = left.at(i);
                            if libm::hypot(e[0] - q[0], e[1] - q[1]) < r - NEAR {
                                top = left.top[i];
                            }
                        }
                    });
                    bad.see(k, on_stock, top - at - NEAR, m, q);
                }
            }
            let (deep, _) = left.sweep(&cut, point(p), point(q));
            if m.kind == Kind::Rapid {
                bad.see(k, "RAPID IN STOCK", deep - 0.02, m, q);
            }
        }
    }
    bad.end(job, told, f);
}

/// As [`against_work`], in a rotary Setup.
fn against_turned_work(job: &Job, moves: &[Move], told: &[Vec<String>], f: &mut Found) {
    turned(job, moves, told, f, true);
}

/// The part alone, which is quick.
fn against_turned_part(job: &Job, moves: &[Move], told: &[Vec<String>], f: &mut Found) {
    turned(job, moves, told, f, false);
}

fn turned(job: &Job, moves: &[Move], told: &[Vec<String>], f: &mut Found, stock: bool) {
    let part = Around::new(&job.points);
    let round = if stock { job.stock.1[1] } else { 0.9 };
    let mut left = Around::stock((0.0, job.stock.1[0]), round, 0.8);
    let mut bad = ByLabel::default();
    for m in moves {
        let Some(k) = m.path else { continue };
        let tool = &job.tools[job.paths[k].tool];
        let cut = shape(tool);
        let n = steps(m).div_ceil(3);
        for i in 0..=n {
            let q = m.at(i as f64 / n as f64);
            for (name, r, from, _) in &parts(tool)[1..] {
                let body = Shape {
                    r: r - NEAR,
                    corner: 0.0,
                    cone: None,
                    low: 0.0,
                };
                let at = [q[0], q[1], q[2] + from + NEAR];
                let labels = if *name == "shank" {
                    ["SHANK IN PART", "SHANK IN STOCK"]
                } else {
                    ["HOLDER IN PART", "HOLDER IN STOCK"]
                };
                let both = [&part, &left].into_iter().zip(labels);
                for (points, label) in both.take(1 + usize::from(stock)) {
                    if let Some((deep, _)) = points.deepest(&body, at, q[3], 0.0) {
                        bad.see(k, label, deep, m, q);
                    }
                }
            }
            if !stock {
                continue;
            }
            let at = [q[0], q[1], q[2]];
            if m.kind == Kind::Rapid
                && let Some((deep, _)) = left.deepest(&cut, at, q[3], 0.02)
            {
                bad.see(k, "RAPID IN STOCK", deep, m, q);
            }
            left.take(&cut, at, q[3]);
        }
    }
    bad.end(job, told, f);
}

fn run_all(
    name: &str,
    seed: u64,
    of: impl Fn(&mut Rng, u64) -> Job + Sync,
    check: impl Fn(&Job, &[Move], &[Vec<String>], &mut Found) + Sync,
) {
    let cases = var("AUDIT_CASES").unwrap_or(1);
    let seed = var("AUDIT_SEED").unwrap_or(seed);
    let only = std::env::var("AUDIT_ONLY").unwrap_or_default();
    let show = std::env::var("AUDIT_SHOW").is_ok();
    let all: Vec<Found> = (seed..seed + cases)
        .into_par_iter()
        .map(|case| {
            let mut rng = Rng::new(case);
            let mut job = of(&mut rng, case);
            job.paths.retain(|p| p.what.contains(&only));
            let mut f = Found::default();
            let start = std::time::Instant::now();
            let Some((program, told)) = job.program(name, &mut f.refused) else {
                return f;
            };
            if show {
                eprintln!("{}\n{program}", job.text(None));
            }
            f.programs = 1;
            f.toolpaths = job.paths.len();
            for c in told.iter().flatten() {
                *f.told.entry(c.clone()).or_default() += 1;
            }
            let moves = read(&program, |k| {
                let p = &job.paths[k];
                if p.aside {
                    0.5 * job.tools[p.tool].d
                } else {
                    0.0
                }
            });
            let made = start.elapsed();
            check(&job, &moves, &told, &mut f);
            f.bad.iter().for_each(|b| eprintln!("FAULT {}", b.1));
            if start.elapsed().as_secs() > 60 {
                let kinds: Vec<_> = job.paths.iter().map(|p| p.kind).collect();
                eprintln!(
                    "SLOW case {case}: {made:?} of {:?}, {kinds:?}",
                    start.elapsed()
                );
            }
            f
        })
        .collect();
    let mut f = Found::default();
    for x in all {
        f.add(x);
    }
    f.end(name);
}

#[test]
fn fixtures_of_three_axis_setups() {
    run_all("clamps and vises", 5, project::three_axis, against_fixtures);
}

#[test]
fn fixtures_of_indexed_setups() {
    run_all("indexed", 1, project::indexed, against_fixtures);
}

#[test]
fn fixtures_of_rotary_setups() {
    run_all("rotary", 4, project::rotary, against_fixtures);
}

#[test]
fn holder_and_shank_in_three_axis_setups() {
    run_all("work", 5, project::work, against_work);
}

#[test]
fn holder_and_shank_in_rotary_setups() {
    run_all("turned work", 4, project::turned_work, against_turned_work);
}

/// The faults of one job, worst first, and what its toolpaths were told.
fn faults(
    mut job: Job,
    name: &str,
    check: impl Fn(&Job, &[Move], &[Vec<String>], &mut Found),
) -> (Vec<(f64, String)>, Vec<Vec<String>>) {
    let mut f = Found::default();
    let (program, told) = job.program(name, &mut f.refused).expect("a program");
    if std::env::var("AUDIT_SHOW").is_ok() {
        eprintln!("{}\n{program}", job.text(None));
    }
    check(&job, &read(&program, |_| 0.0), &told, &mut f);
    f.bad.sort_by(|a, b| b.0.total_cmp(&a.0));
    (f.bad, told)
}

/// The measure itself: with G41 the tool is its radius of 4 mm to the left of
/// a line along X 0, so it reaches to X -8, 1 mm into a clamp that ends at
/// X -7. The path alone, or G42, is clear of the clamp.
#[test]
fn a_tool_beside_its_path_is_seen_in_a_clamp() {
    let mut job = project::drilled(40.0);
    job.setups[0].fixtures.push(Fix {
        kind: "clamp",
        body: solid::Body::Block {
            min: [-20.0, 10.0, -5.0],
            max: [-7.0, 30.0, 2.0],
            turns: false,
        },
    });
    let program = |comp: &str| {
        format!(
            "T1 M6\n(T0 beside)\nG0 Z10\nG0 X-10 Y-20\nG1 Z-2 F100\n{comp} G1 X0 Y-10\n\
             G1 Y50\nG40 G1 X-10 Y60\nG0 Z10\n"
        )
    };
    let deep = |comp: &str, told: &str| {
        let mut f = Found::default();
        let moves = read(&program(comp), |_| 4.0);
        against_fixtures(&job, &moves, &[vec![told.to_owned()]], &mut f);
        (f.contacts, f.bad.first().map(|b| (100.0 * b.0).round()))
    };
    assert_eq!(deep("G41", ""), (1, Some(100.0)));
    assert_eq!(deep("G41", "cam.fixture.cut"), (1, None));
    assert_eq!(deep("G42", ""), (0, None));
    assert_eq!(deep("", ""), (0, None));
}

/// 20 mm deep with 12 mm out of the holder.
#[test]
fn a_short_drill_does_not_push_its_holder_into_the_part() {
    let (bad, told) = faults(project::drilled(12.0), "drilled", against_work);
    if std::env::var("AUDIT_SHOW").is_ok() {
        eprintln!(
            "{told:?} {:?}",
            project::drilled(12.0).findings("drilled-sim")
        );
    }
    assert!(bad.is_empty(), "{bad:?}, told {told:?}");
}

/// A round neck of 3.8 mm beside an arm that reaches out 45 mm, as on a
/// crankshaft. The finishing pass goes round the neck at x 21 and more, clear
/// of the arm, which ends at x 15; the holder does not clear it: its underside
/// is lower than the end of the arm, and it reaches back over the arm.
#[test]
fn a_holder_does_not_run_into_an_arm_between_two_places() {
    let all = var("AUDIT_CASES").is_some();
    let cases = [
        (20.0, 45.0, 33.0),
        (20.0, 45.0, 40.0),
        (20.0, 45.0, 30.0),
        (10.0, 22.5, 39.5),
        (12.0, 45.0, 33.0),
        (12.0, 22.5, 39.5),
    ];
    let mut worst = Vec::new();
    for (d, turn, length) in cases.into_iter().take(if all { 9 } else { 1 }) {
        let tool = Tl {
            shape: "flat",
            d,
            corner: 0.0,
            flute: length,
            shank: d,
            length,
            holder: (40.0, 40.0),
        };
        let job = || {
            let passes = ("rotary_around_a", "stepover_x = 4\n");
            project::crank(1.9, [2.0, 45.0, turn], passes, tool.clone())
        };
        let (bad, told) = faults(job(), "crank", against_turned_part);
        if all {
            eprintln!("{d} {turn} {length}: {:?} {told:?}", bad.first());
            if var("AUDIT_SIM").is_some() {
                eprintln!("{:?}", job().findings("crank"));
            }
        }
        worst.extend(bad);
    }
    assert!(worst.is_empty(), "{worst:?}");
}

/// The rough of the parts of #217, as posted and as Simulate sees it: with a
/// tool that is long enough, with a holder that is close to the stock, and
/// beside a chuck that is higher than the stock. Nothing is met between the
/// cuts, though the tool does not lift to the retract radius for each.
#[test]
fn a_rough_goes_low_between_its_cuts_and_meets_nothing() {
    let all = [
        ("round", "zigzag", 40.0, None),
        ("flats", "climb", 11.0, Some(40.0)),
        ("square", "zigzag", 7.0, Some(50.0)),
        ("arm", "climb", 40.0, None),
        ("flats", "zigzag", 40.0, None),
        ("square", "conventional", 40.0, Some(29.0)),
        ("arm", "zigzag", 17.0, Some(60.0)),
    ];
    // The last ones with `AUDIT_CASES` only.
    let all = &all[..if var("AUDIT_CASES").is_some() { 7 } else { 4 }];
    let bad: Vec<String> = (all.par_iter().enumerate())
        .flat_map_iter(|(i, &(name, dir, length, chuck))| {
            // The cuts themselves keep off the chuck.
            let from = match chuck {
                None => 0.0,
                Some(_) if length > 20.0 => 3.5,
                Some(_) => 12.5,
            };
            let groups = format!(
                "\n[geometry]\nx_start = {{ ref = \"model_left\", offset = {from} }}\n\
                 [heights]\nbottom = {{ ref = \"model_bottom\", offset = 4 }}\n\
                 [passes]\ndirection = \"{dir}\"\nradial_step_down = 2\nstepover_x = 2.4\n"
            );
            let job = || project::links(&project::lengths(name), &groups, length, chuck, i as u64);
            let what = format!("{name} {dir} {length} {chuck:?}");
            let (mut bad, _) = faults(job(), "links", |j, m, t, f| {
                against_fixtures(j, m, t, f);
                against_turned_work(j, m, t, f);
                let low = m.iter().filter(|m| {
                    m.kind == Kind::Rapid
                        && (m.a[0] != m.b[0] || m.a[3] != m.b[3])
                        && m.a[2].max(m.b[2]) < j.stock.1[2] + 5.0 - 1e-6
                });
                let low = low.count();
                eprintln!("{what}: {low} low rapids");
                assert!(low > 0, "{what}");
            });
            let found = job().findings("links-sim");
            eprintln!("{what}: {found:?}");
            bad.extend(
                (found.into_iter())
                    .filter(|t| !t.starts_with("sim.flute"))
                    .map(|t| (0.0, t)),
            );
            bad.into_iter().map(move |b| format!("{what}: {}", b.1))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
