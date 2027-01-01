// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rotary toolpath types against shafts that are known by construction,
//! along the whole path (#166). See [`support::audit`] for the measure.
//!
//! `AUDIT_CASES`, `AUDIT_SEED` and `AUDIT_ONLY` as in `audit.rs`.

mod support;

use fluut_cam::{Generated, RotaryAxisInfo, RotaryInfo, StrategyInput, calculate};
use fluut_geom::Affine;
use fluut_model::project::SetupKind;
use fluut_model::resolve::HeightEnv;
use fluut_model::tools::{Tool, ToolLibrary};
use rayon::prelude::*;
use std::collections::BTreeMap;
use support::audit::{Around, Report, Shape, follow_turned};
use support::cam::{codes, tp};
use support::parts::{Known, Rng, bar, lying, shaft_of, turned_body};
use support::turned::To;

fn var(n: &str) -> Option<u64> {
    std::env::var(n).ok().map(|v| v.parse().unwrap())
}

fn made(text: &str) -> Tool {
    let lib = format!(
        "format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"t\"\n{text}\n\
         [[tool.preset]]\nmaterial = \"MDF\"\nrpm = 10000\nfeed = 1000\nplunge = 300\n\
         stepover = 1\nstep_down = 3\n"
    );
    ToolLibrary::parse(&lib).unwrap().0.tools.remove(0)
}

fn tool_of(rng: &mut Rng, lo: f64, hi: f64) -> (Tool, String) {
    let shape = rng.of(&["flat", "ball", "bull", "ball"]);
    let d = rng.size(lo, hi);
    let own = if shape == "bull" {
        format!("\ncorner_radius = {:.3}", rng.at(0.05, 0.48) * d)
    } else {
        String::new()
    };
    let text = format!("shape = \"{shape}\"\ndiameter = {d}{own}\nflute_length = 80");
    (made(&text), text.replace('\n', "; "))
}

/// A shaft in its stock.
struct Job<'a> {
    k: &'a Known,
    part: Around,
    x: (f64, f64),
    stock_x: (f64, f64),
    stock_r: f64,
    env: HeightEnv,
}

impl Job<'_> {
    fn new(k: &Known, more: f64, bottom: f64) -> Job<'_> {
        let (lo, hi) = k.bounds();
        let far = (k.points.iter())
            .map(|p| libm::hypot(p[1], p[2]))
            .fold(0.0, f64::max);
        let stock_r = far + more;
        Job {
            k,
            part: Around::new(&k.points),
            x: (lo[0], hi[0]),
            stock_x: (lo[0] - 8.0, hi[0] + 8.0),
            stock_r,
            env: HeightEnv {
                setup_clearance: stock_r + 5.0,
                stock_top: stock_r,
                stock_bottom: 0.0,
                model_top: far,
                model_bottom: bottom,
                selection: None,
                picked: Default::default(),
            },
        }
    }

    fn run(&self, kind: &str, t: &Tool, groups: &str) -> Result<Generated, Vec<String>> {
        let input = StrategyInput {
            toolpath: &tp(kind, "t", groups),
            geometry: &self.k.geometry,
            tool: t,
            material: Some("MDF"),
            setup_kind: SetupKind::Rotary,
            env: self.env.clone(),
            stock: None,
            to_work: Affine::identity(),
            machine: None,
            post: None,
            in_process: None,
            flat_of: None,
            inlay: None,
            rotary: Some(RotaryInfo {
                stock_radius: self.stock_r,
                stock_x: self.stock_x,
                model_x: self.x,
                machine_axis: Some(RotaryAxisInfo {
                    continuous: true,
                    unwind: false,
                    reversed: false,
                    limits_deg: None,
                }),
            }),
            monitor: None,
        };
        let run = std::panic::AssertUnwindSafe(|| calculate(&input));
        match std::panic::catch_unwind(run) {
            Ok(r) => r.map_err(|e| e.diagnostics().into_iter().map(|d| d.code).collect()),
            Err(_) => Err(vec!["a panic".into()]),
        }
    }

    /// `rapids`: against the stock too, on points `rapids` mm apart.
    fn judge(&self, r: &Generated, t: &Tool, leave: f64, tol: f64, rapids: Option<f64>) -> Report {
        let s = Shape::of(t);
        let mut stock = rapids.map(|h| Around::stock(self.stock_x, self.stock_r, h));
        let keep = s.grown(leave);
        follow_turned(r, &s, &keep, &self.part, tol, stock.as_mut())
    }
}

/// Random settings of a type, the stock to leave and the tolerance.
fn settings(rng: &mut Rng, kind: &str, d: f64, corner: f64) -> (String, f64, f64) {
    let tol = rng.of(&[0.01, 0.01, 0.02, 0.05]);
    let leave = rng.of(&[0.0, 0.0, 0.3]);
    let step = rng.at(0.1, 0.9) * d;
    let own = match kind {
        "rotary_rough" => format!(
            "radial_step_down = {:.3}\nstepover_x = {step:.3}\ndirection = \"{}\"\n",
            rng.at(0.5, 6.0),
            rng.of(&["zigzag", "climb", "conventional"])
        ),
        "rotary_along_x" => format!(
            "stepover_deg = {:.3}\ndirection = \"{}\"\n",
            rng.at(3.0, 20.0),
            rng.of(&["zigzag", "climb", "conventional"])
        ),
        "rotary_around_a" => {
            let s = if corner > 0.0 && rng.chance(0.3) {
                format!("scallop_height = {:.4}", rng.at(0.01, 0.3) * corner)
            } else {
                format!("stepover_x = {step:.3}")
            };
            format!(
                "{s}\ndirection = \"{}\"\nring_link = \"{}\"\n",
                rng.of(&["zigzag", "climb", "conventional"]),
                rng.of(&["step", "helical"])
            )
        }
        _ => format!(
            "advance = {step:.3}\ndirection = \"{}\"\n",
            rng.of(&["climb", "conventional"])
        ),
    };
    let ramp = if kind == "rotary_rough" && rng.chance(0.5) {
        format!(
            "ramp = {{ kind = \"helix\", angle_deg = {:.1} }}\n",
            rng.at(1.0, 30.0)
        )
    } else {
        String::new()
    };
    let text = format!(
        "[passes]\nmachining_tolerance = {tol}\nstock_to_leave = {leave}\n{own}\
         [linking]\nretract = \"{}\"\nsafety_distance = {}\n{ramp}",
        rng.of(&["full", "minimum", "minimum", "stay_down"]),
        // Not 0: the stock here is taken away at places some way apart,
        // which leaves up to 0.1 mm more than there is.
        rng.of(&["0.2", "0.5", "1"])
    );
    (text, leave, tol)
}

/// What was said and refused on one shaft, and the faults by depth.
type Case = (Vec<String>, Vec<(f64, String)>);

fn run_all(kind: &str, cases: u64, rapids: Option<f64>) {
    let cases = var("AUDIT_CASES").unwrap_or(cases);
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let only = std::env::var("AUDIT_ONLY").unwrap_or_default();
    let all: Vec<Case> = (seed..seed + cases)
        .into_par_iter()
        .map(|case| {
            let mut rng = Rng::new(case);
            let k = bar(&mut rng, 5, 0.25);
            let more = rng.of(&[0.0, 1.0, 4.0]);
            let bottom = rng.of(&[0.0, 1.0, 3.0]);
            let job = Job::new(&k, more, bottom);
            let (mut told, mut bad) = (Vec::new(), Vec::new());
            for _ in 0..2 {
                let (t, what) = tool_of(&mut rng, 0.8, 12.0);
                let corner = Shape::of(&t).corner;
                let (groups, leave, tol) = settings(&mut rng, kind, t.diameter, corner);
                let head = format!(
                    "case {case}, {}, bottom {bottom}: {kind} {what} {}",
                    k.name,
                    groups.replace('\n', "; ")
                );
                if !head.contains(&only) {
                    continue;
                }
                let r = match job.run(kind, &t, &groups) {
                    Ok(r) => r,
                    Err(e) => {
                        if e[0] == "a panic" {
                            bad.push((999.0, format!("a panic: {head}")));
                        }
                        told.push(format!("refused {}", e.join(",")));
                        continue;
                    }
                };
                told.push("toolpaths".into());
                told.extend(codes(&r));
                let rep = job.judge(&r, &t, leave, tol + 2e-3, rapids);
                for (w, of) in (rep.part.iter().map(|w| (w, "part")))
                    .chain(rep.rapid.iter().map(|w| (w, "stock")))
                {
                    // The points of the stock are far apart, so even a touch
                    // would show as a real depth.
                    let line = format!(
                        "{:.4} in the {of} on a {:?}, tip (X, A, R) {:.3?}, at {:.3?}: {head}; told {:?}",
                        w.deep,
                        w.motion,
                        w.tip,
                        w.at,
                        codes(&r)
                    );
                    eprintln!("FAULT {line}");
                    bad.push((w.deep, line));
                }
            }
            (told, bad)
        })
        .collect();
    let mut told = BTreeMap::<String, usize>::new();
    let mut bad = Vec::new();
    for (t, b) in all {
        for t in t {
            *told.entry(t).or_default() += 1;
        }
        bad.extend(b);
    }
    bad.sort_by(|a, b| b.0.total_cmp(&a.0));
    eprintln!("{kind}: {} faults; {told:?}", bad.len());
    let list: Vec<&str> = bad.iter().take(20).map(|b| b.1.as_str()).collect();
    assert!(list.is_empty(), "{kind}:\n{}", list.join("\n"));
}

#[test]
fn rotary_rough_on_bars() {
    run_all("rotary_rough", 1, Some(0.9));
}

#[test]
fn rotary_along_x_on_bars() {
    run_all("rotary_along_x", 2, Some(0.9));
}

#[test]
fn rotary_around_a_on_bars() {
    run_all("rotary_around_a", 2, Some(0.9));
}

#[test]
fn rotary_spiral_on_bars() {
    run_all("rotary_spiral", 2, None);
}

/// The exact drop at random places of whole paths, not at places that the
/// type looked at: no part of the tool deeper than the tolerance meets the
/// part. How often a cut is well above the drop is printed only.
#[test]
fn between_the_places_looked_at_the_drop_holds() {
    use fluut_cam::cutter::Cutter;
    use fluut_cam::geometry::SetupGeometry;
    use fluut_cam::radial::turn_x;
    use fluut_cam::surface::{FaceSets, SurfaceQuery};
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let cases = var("AUDIT_CASES").unwrap_or(2);
    let kinds = [
        "rotary_rough",
        "rotary_along_x",
        "rotary_around_a",
        "rotary_spiral",
    ];
    // Per type: places on cuts, and those more than twice the tolerance above.
    type Seen = (Vec<String>, [(usize, usize); 4]);
    let all: Vec<Seen> = (seed..seed + cases)
        .into_par_iter()
        .map(|case| {
            let mut rng = Rng::new(case);
            let k = bar(&mut rng, 5, 1.0);
            let job = Job::new(&k, 1.0, 0.0);
            let (mut bad, mut seen) = (Vec::new(), [(0, 0); 4]);
            for (kind, seen) in kinds.iter().zip(&mut seen) {
                let (t, what) = tool_of(&mut rng, 0.8, 12.0);
                let s = Shape::of(&t);
                let (groups, leave, tol) = settings(&mut rng, kind, t.diameter, s.corner);
                let Ok(r) = job.run(kind, &t, &groups) else {
                    continue;
                };
                // The tool with the stock to leave, without its outside.
                let less = tol + 1e-6;
                let core = s.grown(leave - less);
                let core = Cutter::new(2.0 * core.r, core.corner.max(0.0)).unwrap();
                let tool = Cutter::new(t.diameter, s.corner).unwrap();
                let cuts: Vec<_> = (r.result.segments())
                    .filter(|g| {
                        g.motion()
                            .is_some_and(|m| m.feed != fluut_path::FeedRef::Rapid)
                    })
                    .collect();
                if cuts.is_empty() {
                    continue;
                }
                for _ in 0..150 {
                    let g = cuts[rng.pick(cuts.len())];
                    let (p, q) = (g.start().unwrap(), g.end().unwrap());
                    let f = rng.at(0.0, 1.0);
                    let at = p.xyz.lerp(q.xyz, f);
                    let (a, b) = (p.a.unwrap(), q.a.unwrap());
                    let a = a + (b - a) * f;
                    let turned =
                        SetupGeometry::transformed(&k.geometry.bodies, &turn_x(a.to_radians()));
                    let turned = turned.unwrap();
                    let sq = SurfaceQuery::new(&turned, &FaceSets::default(), tool, leave).unwrap();
                    let tip = at.z() - leave + less;
                    let top = sq.top_with(&core, at.x(), 0.0, f64::NEG_INFINITY);
                    if top.is_some_and(|z| z > tip) {
                        bad.push(format!(
                            "{:.4} too low at (X, A, R) {:.3} {a:.3} {:.3}, {:?}: case {case}, \
                             {}: {kind} {what} {}",
                            top.unwrap() - tip,
                            at.x(),
                            at.z(),
                            g.motion().unwrap().motion,
                            k.name,
                            groups.replace('\n', "; ")
                        ));
                    }
                    let drop = sq.drop(at.x(), 0.0).map_or(0.0, |h| h.tip.max(0.0));
                    if g.motion().unwrap().motion == fluut_path::Motion::Cut {
                        seen.0 += 1;
                        seen.1 += usize::from(at.z() > drop + 2.0 * tol);
                    }
                }
            }
            (bad, seen)
        })
        .collect();
    for (i, kind) in kinds.iter().enumerate() {
        let n = |f: fn((usize, usize)) -> usize| all.iter().map(|a| f(a.1[i])).sum::<usize>();
        eprintln!("{kind}: {} places, {} well above", n(|s| s.0), n(|s| s.1));
    }
    let bad: Vec<_> = all.into_iter().flat_map(|a| a.0).collect();
    assert!(bad.is_empty(), "{}:\n{}", bad.len(), bad.join("\n"));
}

/// The deepest cut of the toolpaths `of` into the shaft `k`.
fn deepest(k: &Known, t: &str, of: &[(&str, String)]) -> f64 {
    let job = Job::new(k, 1.0, 0.0);
    let t = made(t);
    let mut worst = 0.0f64;
    for (kind, groups) in of {
        let r = job.run(kind, &t, groups).unwrap();
        let rep = job.judge(&r, &t, 0.0, 0.0, None);
        eprintln!("{kind} told {:?}: {:?}", codes(&r), rep.deepest());
        worst = worst.max(rep.deepest().map_or(0.0, |w| w.deep));
    }
    worst
}

/// The two types that turn as they cut, at tolerance `tol`, passes `step` mm apart.
fn finish(tol: f64, step: f64) -> [(&'static str, String); 2] {
    let head = format!("[passes]\nmachining_tolerance = {tol}\n");
    [
        ("rotary_around_a", format!("{head}stepover_x = {step}\n")),
        ("rotary_spiral", format!("{head}advance = {step}\n")),
    ]
}

const BALL_1: &str = "shape = \"ball\"\ndiameter = 1\nflute_length = 80";

#[test]
fn the_edges_of_a_square_bar_are_kept() {
    let mut all = Vec::new();
    for half in [9.0, 9.5, 10.0, 10.5, 11.0] {
        let ring = [[-half, -half], [half, -half], [half, half], [-half, half]];
        let k = shaft_of(&[(&ring, 1.0)], 0.5);
        all.push((half, deepest(&k, BALL_1, &finish(0.01, 0.4))));
    }
    assert!(all.iter().all(|a| a.1 < 0.012), "{all:?}");
}

/// The edge of the fin that is down at A = 0 is halfway between two of the
/// angles that are looked at when their number is odd.
#[test]
fn a_thin_fin_is_kept_at_every_angle() {
    let mut all = Vec::new();
    for (d, half, tol) in [
        (1.0, 15.0, 0.01),
        (1.0, 40.0, 0.01),
        (0.5, 40.0, 0.01),
        (3.0, 40.0, 0.01),
        (1.0, 15.0, 0.05),
        (2.0, 40.0, 0.05),
        (3.0, 40.0, 0.05),
    ] {
        let ring = [[-half, -0.2], [half, -0.2], [half, 0.2], [-half, 0.2]];
        let k = shaft_of(&[(&ring, 1.0)], 0.5);
        let t = format!("shape = \"ball\"\ndiameter = {d}\nflute_length = 80");
        let deep = deepest(&k, &t, &finish(tol, 0.5 * d));
        all.push((d, half, tol, deep));
    }
    assert!(all.iter().all(|a| a.3 < a.2 + 2e-3), "{all:?}");
}

/// The place of the wall between the steps along X decides what is seen.
#[test]
fn along_x_keeps_off_the_edge_of_a_wider_length() {
    let small = [[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
    let wide = [[-12.6, -1.1], [1.6, -12.6], [1.6, 12.6]];
    let mut all = Vec::new();
    for i in 0..10 {
        let at = 14.0 + 0.25 * f64::from(i);
        let k = shaft_of(&[(&small, at), (&wide, 2.0)], 0.5);
        let t = "shape = \"flat\"\ndiameter = 10\nflute_length = 80";
        let own = "[passes]\nmachining_tolerance = 0.01\nstepover_deg = 4.5\n";
        all.push((at, deepest(&k, t, &[("rotary_along_x", own.into())])));
    }
    assert!(all.iter().all(|a| a.1 < 0.012), "{all:?}");
}

/// The move from ring to ring goes over a sharp collar between them.
#[test]
fn the_way_to_the_next_ring_keeps_off_a_sharp_collar() {
    let mut all = Vec::new();
    for at in [3.0, 4.0, 5.0, 6.0, 7.0] {
        let steps = [
            To::Line(5.0, 0.0),
            To::Line(5.0, at - 0.2),
            To::Line(10.0, at),
            To::Line(5.0, at + 0.2),
            To::Line(5.0, 20.0),
            To::Line(0.0, 20.0),
        ];
        let k = lying(&turned_body([0.0; 2], 0.0, &steps, 0.5));
        let t = "shape = \"ball\"\ndiameter = 12\nflute_length = 80";
        let own = "[passes]\nmachining_tolerance = 0.01\nstepover_x = 10\n";
        all.push((at, deepest(&k, t, &[("rotary_around_a", own.into())])));
    }
    assert!(all.iter().all(|a| a.1 < 0.012), "{all:?}");
}

/// The height of a tool on a plain round bar along X, turned to many angles.
#[test]
fn a_tool_on_a_round_bar_is_never_too_low() {
    use fluut_cam::cutter::Cutter;
    use fluut_cam::radial::{Radial, Turned};
    use fluut_cam::surface::FaceSets;
    let mut bad = Vec::new();
    let mut n = 0;
    for r in [3.0, 4.5, 4.500527004971344, 10.0] {
        let steps = [To::Line(r, 0.0), To::Line(r, 20.0), To::Line(0.0, 20.0)];
        let k = lying(&turned_body([0.0; 2], 0.0, &steps, 1.0));
        let turned = Turned::grid(&k.geometry, 3600).unwrap();
        for (d, corner) in [(7.0, 3.5), (6.0, 0.0), (1.0, 0.5), (8.0, 1.0)] {
            let c = Cutter::new(d, corner).unwrap();
            let q = Radial::new(&turned, &FaceSets::default(), c, 0.0).unwrap();
            for i in 0..3600 {
                n += 1;
                let h = q.drop(i, 10.0).unwrap_or(f64::NEG_INFINITY);
                if (h - r).abs() > 1e-6 {
                    bad.push(format!(
                        "r {r} tool {d}/{corner} at {} deg: {h}",
                        0.1 * i as f64
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {n}:\n{}", bad.len(), bad.join("\n"));
}

/// Whole toolpaths on plain round bars.
#[test]
fn round_bars_of_many_sizes_are_kept() {
    let n = var("AUDIT_CASES").unwrap_or(40);
    let bad: Vec<String> = (0..n)
        .into_par_iter()
        .flat_map_iter(|i| {
            let r = 3.0 + 0.25 * i as f64;
            let steps = [To::Line(r, 0.0), To::Line(r, 30.0), To::Line(0.0, 30.0)];
            let k = lying(&turned_body([0.0; 2], 0.0, &steps, 1.0));
            let job = Job::new(&k, 1.0, 0.0);
            let t = made("shape = \"ball\"\ndiameter = 6\nflute_length = 80");
            let mut bad = Vec::new();
            for tol in [0.01, 0.02, 0.05] {
                for deg in [1.0, 5.0, 7.5] {
                    let g = format!("[passes]\nmachining_tolerance = {tol}\nstepover_deg = {deg}\n");
                    let mut of = finish(tol, 2.0).to_vec();
                    of.push(("rotary_along_x", g));
                    if deg > 1.0 {
                        of.drain(..2);
                    }
                    for (kind, groups) in of {
                        let res = job.run(kind, &t, &groups).unwrap();
                        let low = (res.result.segments())
                            .filter_map(|s| Some(s.end()?.xyz.z()))
                            .fold(f64::INFINITY, f64::min);
                        if low < r - 0.1 {
                            bad.push(format!(
                                "radius {r}, {kind}, tolerance {tol}, {deg} deg: tip at radius {low:.3}, {:?}",
                                codes(&res)
                            ));
                        }
                    }
                }
            }
            bad
        })
        .collect();
    assert!(bad.is_empty(), "{}:\n{}", bad.len(), bad.join("\n"));
}
