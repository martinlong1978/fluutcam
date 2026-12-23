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
            env: self.env,
            stock: None,
            to_work: Affine::identity(),
            machine: None,
            post: None,
            in_process: None,
            rotary: Some(RotaryInfo {
                stock_radius: self.stock_r,
                stock_x: self.stock_x,
                model_x: self.x,
                machine_axis: Some(RotaryAxisInfo {
                    continuous: true,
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
         [linking]\nretract = \"{}\"\n{ramp}",
        rng.of(&["full", "minimum"])
    );
    (text, leave, tol)
}

fn run_all(kind: &str, cases: u64, rapids: Option<f64>) {
    let cases = var("AUDIT_CASES").unwrap_or(cases);
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let only = std::env::var("AUDIT_ONLY").unwrap_or_default();
    let all: Vec<(Vec<String>, Vec<(f64, String)>)> = (seed..seed + cases)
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
    run_all("rotary_rough", 2, Some(0.9));
}

#[test]
fn rotary_along_x_on_bars() {
    run_all("rotary_along_x", 2, None);
}

#[test]
fn rotary_around_a_on_bars() {
    run_all("rotary_around_a", 2, None);
}

#[test]
fn rotary_spiral_on_bars() {
    run_all("rotary_spiral", 2, None);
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
#[ignore = "#185"]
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
#[ignore = "#185"]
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
#[ignore = "#185"]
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
#[ignore = "#186"]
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
