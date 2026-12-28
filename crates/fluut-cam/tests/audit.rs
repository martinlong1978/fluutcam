// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every toolpath type against parts that are known by construction, along
//! the whole path (#166). See [`support::audit`] for the measure.
//!
//! `AUDIT_CASES=<n>` sets the number of parts of each test, `AUDIT_SEED=<n>`
//! the first of them, and `AUDIT_ONLY=<text>` runs only the toolpaths whose
//! description has that text. Without `AUDIT_CASES` each test does only a
//! toolpath or two, to stay quick in a debug build: a real search takes 40
//! parts or more and an optimised build.

mod support;

use fluut_cam::geometry::SetupGeometry;
use fluut_cam::stock::{LayeredStock, Sweep};
use fluut_cam::{Generated, StrategyInput, calculate};
use fluut_geom::Affine;
use fluut_model::params::PValue;
use fluut_model::project::{SetupKind, Toolpath};
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_path::Motion;
use rayon::prelude::*;
use std::collections::BTreeMap;
use support::audit::{Cloud, Columns, Report, Shape, follow, loads};
use support::cam::{Stock, codes, load, tool, tp};
use support::parts::{Known, Rng, Wall, bodies, mesh_blocks, plate, round, sign, terrain};
use support::step::{Profile, Writer};

fn var(n: &str) -> Option<u64> {
    std::env::var(n).ok().map(|v| v.parse().unwrap())
}

/// One toolpath to try on a part.
struct Try {
    what: String,
    tp: Toolpath,
    tool: Tool,
    /// What must stay clear of the part.
    keep: Shape,
    tol: f64,
    /// For a type that follows a picked shape: the points of that shape.
    /// Such a type may cut into another feature (#171), but then all its
    /// moves are only held against its own shape.
    own: Option<Vec<[f64; 3]>>,
}

fn calc(
    g: &SetupGeometry,
    t: &Try,
    s: Stock,
    in_process: Option<&LayeredStock>,
) -> Result<Generated, Vec<String>> {
    let input = StrategyInput {
        toolpath: &t.tp,
        geometry: g,
        tool: &t.tool,
        material: Some("MDF"),
        setup_kind: SetupKind::ThreeAxis,
        env: s.env(),
        stock: Some(s.aabb()),
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process,
        flat_of: None,
        inlay: None,
        rotary: None,
        monitor: None,
    };
    let run = std::panic::AssertUnwindSafe(|| calculate(&input));
    match std::panic::catch_unwind(run) {
        Ok(r) => r.map_err(|e| e.diagnostics().into_iter().map(|d| d.code).collect()),
        Err(_) => Err(vec![PANIC.into()]),
    }
}

const PANIC: &str = "a panic";

/// A tool of one of `shapes`, `lo` to `hi` in diameter, and its description.
fn random_tool(rng: &mut Rng, shapes: &[&str], lo: f64, hi: f64) -> (Tool, String) {
    let shape = rng.of(shapes);
    let d = rng.size(lo, hi);
    let own = match shape {
        "bull" => format!("corner_radius = {:.3}", rng.at(0.05, 0.48) * d),
        "v" | "taper" => format!(
            "half_angle_deg = {:.1}\ntip_diameter = {:.3}",
            if shape == "v" {
                rng.of(&[15.0, 30.0, 45.0, 60.0])
            } else {
                rng.at(2.0, 10.0)
            },
            rng.of(&[0.0, 0.1, 0.3]) * d
        ),
        _ => String::new(),
    };
    let text = format!("shape = \"{shape}\"\ndiameter = {d}\n{own}\nflute_length = 80");
    (made(&text), text.replace('\n', "; "))
}

/// The tool of the lines `text`.
fn made(text: &str) -> Tool {
    let lib = format!(
        "format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"t\"\n{text}\n\
         [[tool.preset]]\nmaterial = \"MDF\"\nrpm = 10000\nfeed = 1000\nplunge = 300\n\
         stepover = 1\nstep_down = 3\n"
    );
    ToolLibrary::parse(&lib).unwrap().0.tools.remove(0)
}

/// What a test found, by the kind of fault, worst first.
#[derive(Default)]
struct Found {
    paths: usize,
    refused: BTreeMap<String, usize>,
    told: BTreeMap<String, usize>,
    bad: Vec<(f64, String)>,
}

impl Found {
    fn add(&mut self, o: Found) {
        self.paths += o.paths;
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
            "{name}: {} toolpaths, {} faults; refused {:?}; told {:?}",
            self.paths,
            self.bad.len(),
            self.refused,
            self.told
        );
        let list: Vec<&str> = self.bad.iter().take(40).map(|b| b.1.as_str()).collect();
        assert!(list.is_empty(), "{name}:\n{}", list.join("\n"));
    }
}

/// Material that a rapid move may touch, mm: the columns are taken away in
/// steps.
const TOUCH: f64 = 0.02;

/// A cut into another feature that must be told, mm.
const UNTOLD: f64 = 0.05;

fn judge(part: &Cloud, stock: Stock, t: &Try, r: &Generated) -> Report {
    let s = Shape::of(&t.tool);
    let mut left = Columns::block(stock.min, stock.max, 0.31);
    let mut rep = follow(r, &s, &t.keep, part, t.tol, Some(&mut left));
    if t.own.is_some() && ["contour_2d", "bore"].iter().any(|k| t.what.starts_with(k)) {
        // What a type that follows a shape cuts of another one is told, and
        // nothing else is (#171). A chamfer cuts its own edge off as well.
        let told = codes(r).iter().any(|c| c == "cam.model.cut_into");
        // The tool itself, without the stock to leave round it.
        let real = follow(r, &s, &s, part, t.tol, None).part;
        let deep = real.iter().map(|w| w.deep).fold(0.0, f64::max);
        if !told && deep > UNTOLD {
            rep.part = real;
            return rep;
        }
        if told && deep == 0.0 {
            rep.false_alarm = true;
        }
    }
    if let Some(own) = &t.own
        && (rep.part.iter().any(|w| w.motion == Motion::Cut) || t.what.starts_with("drill"))
    {
        let own = Cloud::new(own);
        rep.part = follow(r, &s, &t.keep, &own, t.tol, None).part;
    }
    rep
}

/// The walls of a pocket or boss, and the floor beside it.
fn own_points(w: &Wall, lowest: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for p in round(&w.profile, 0.05) {
        out.extend([w.low, 0.5 * (w.low + lowest), lowest].map(|z| [p[0], p[1], z]));
    }
    out
}

fn check(k: &Known, cloud: &Cloud, stock: Stock, head: &str, t: &Try) -> Found {
    let mut f = Found::default();
    let r = match calc(&k.geometry, t, stock, None) {
        Ok(r) => r,
        Err(e) => {
            if e[0] == PANIC {
                f.bad.push((999.0, format!("a panic: {head}, {}", t.what)));
            }
            *f.refused.entry(e.join(",")).or_default() += 1;
            return f;
        }
    };
    f.paths = 1;
    let told = codes(&r);
    for c in &told {
        *f.told.entry(c.clone()).or_default() += 1;
    }
    let rep = judge(cloud, stock, t, &r);
    for w in &rep.part {
        f.bad.push((
            w.deep,
            format!(
                "{:.4} in the part on a {:?}, tip {:.3?}, at {:.3?}: {head}, {}; told {told:?}",
                w.deep, w.motion, w.tip, w.at, t.what
            ),
        ));
    }
    if rep.false_alarm {
        f.bad.push((
            0.0,
            format!("told of a cut that is not there: {head}, {}", t.what),
        ));
    }
    if let Some(w) = rep.rapid.filter(|w| w.deep > TOUCH) {
        f.bad.push((
            w.deep,
            format!(
                "{:.4} in the stock on a rapid {:?}, tip {:.3?}, at {:.3?}: {head}, {}; told {told:?}",
                w.deep, w.motion, w.tip, w.at, t.what
            ),
        ));
    }
    f
}

/// Runs `cases` parts, each with the toolpaths that `of` makes for it.
fn run_all(
    name: &str,
    cases: u64,
    part: impl Fn(&mut Rng) -> Known + Sync,
    of: impl Fn(&mut Rng, &Known, Stock) -> Vec<Try> + Sync,
) {
    // How many toolpaths of each part.
    let most = var("AUDIT_CASES").map_or(1, |_| usize::MAX);
    let cases = var("AUDIT_CASES").unwrap_or(cases);
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let only = std::env::var("AUDIT_ONLY").unwrap_or_default();
    let all: Vec<Found> = (seed..seed + cases)
        .into_par_iter()
        .map(|case| {
            let mut rng = Rng::new(case);
            let k = part(&mut rng);
            let cloud = k.cloud();
            let (lo, hi) = k.bounds();
            let more = rng.of(&[0.0, 1.0, 4.0]);
            let up = rng.of(&[0.0, 0.0, 1.5]);
            let stock = Stock::new(
                [lo[0] - more, lo[1] - more, lo[2]],
                [hi[0] + more, hi[1] + more, hi[2] + up],
            )
            .model(lo[2], hi[2]);
            let head = format!("case {case}, {}", k.name);
            if std::env::var("AUDIT_SHOW").is_ok() {
                for w in &k.walls {
                    eprintln!(
                        "{} {} {} {:?} {:?}",
                        w.pocket, w.low, w.high, w.round, w.profile
                    );
                }
            }
            let mut f = Found::default();
            for t in of(&mut rng, &k, stock).into_iter().take(most) {
                if !format!("{head} {}", t.what).contains(&only) {
                    continue;
                }
                let one = check(&k, &cloud, stock, &head, &t);
                // At once: a long run may be stopped.
                one.bad.iter().for_each(|b| eprintln!("FAULT {}", b.1));
                f.add(one);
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

fn lead(rng: &mut Rng, d: f64) -> String {
    match rng.pick(3) {
        0 => "{ kind = \"none\" }".into(),
        1 => format!(
            "{{ kind = \"arc\", radius = {:.3}, length = {:.3} }}",
            rng.at(0.1, 1.2) * d,
            rng.of(&[0.0, 0.5, 1.0]) * d
        ),
        _ => format!(
            "{{ kind = \"linear\", length = {:.3} }}",
            rng.at(0.1, 2.0) * d
        ),
    }
}

/// The linking group, with leads now and then and a ramp of `ramps`.
fn linking(rng: &mut Rng, d: f64, ramps: &[&str]) -> String {
    let mut s = format!(
        "[linking]\nretract = \"{}\"\nsafety_distance = {}\n",
        rng.of(&["full", "minimum", "stay_down"]),
        rng.of(&["1", "0.2", "3"])
    );
    if rng.chance(0.4) {
        let (i, o) = (lead(rng, d), lead(rng, d));
        s += &format!("lead_in = {i}\nlead_out = {o}\n");
    }
    if !ramps.is_empty() {
        s += &format!(
            "ramp = {{ kind = \"{}\", angle_deg = {:.2}, radius = {:.3} }}\n",
            rng.of(ramps),
            rng.of(&[1.0, 3.0, 10.0, 45.0]),
            rng.at(0.1, 1.5) * d
        );
    }
    s
}

fn rough(rng: &mut Rng, kind: &str) -> Try {
    let tl = if kind == "pocket_3d" {
        rng.of(&["f6", "f3", "b6", "r6", "b2", "f20", "b12"])
    } else {
        rng.of(&["f6", "f3", "f20", "r6"])
    };
    let t = tool(tl);
    let d = t.diameter;
    let side = rng.of(&[0.0, 0.0, 0.3, 1.0]);
    let down = if rng.chance(0.3) { 0.0 } else { side };
    let tol = rng.of(&[0.01, 0.01, 0.05]);
    let mut p = format!(
        "[passes]\nmachining_tolerance = {tol}\nstep_down = {:.3}\nstock_to_leave = {side}\n\
         stock_to_leave_axial = {down}\ndirection = \"{}\"\nflat_detection = {}\n",
        rng.size(1.5, 9.0),
        rng.of(&["climb", "conventional"]),
        rng.chance(0.7)
    );
    if kind == "pocket_3d" {
        p += &format!(
            "stepover = {:.3}\npattern = \"{}\"\npass_angle_deg = {:.1}\noffset_order = \"{}\"\n",
            rng.at(0.2, 0.9) * d,
            rng.of(&["offset", "raster"]),
            rng.of(&[0.0, 45.0, 90.0, 27.3]),
            rng.of(&["inside_out", "outside_in"]),
        );
    } else {
        p += &format!("optimal_load = {:.3}\n", rng.at(0.1, 0.45) * d);
        if rng.chance(0.4) {
            p += &format!("fine_step_down = {:.3}\n", rng.at(0.5, 1.4));
        }
    }
    let ramps: &[&str] = if kind == "pocket_3d" {
        &["plunge", "zigzag", "helix", "profile"]
    } else {
        &["plunge", "helix"]
    };
    let l = linking(rng, d, ramps);
    let order = rng.of(&["by_level", "by_area"]);
    let groups = format!("{p}{l}order = \"{order}\"\n");
    let keep = Shape::of(&t).by_levels(side, down);
    Try {
        what: format!("{kind} {tl} {}", groups.replace('\n', "; ")),
        tp: tp(kind, tl, &groups),
        tool: t,
        keep,
        tol: tol + 2e-3,
        own: None,
    }
}

#[test]
fn pocket_3d_on_plates() {
    run_all(
        "3D pocket on plates",
        1,
        |r| plate(r, 0.5),
        |r, _, _| (0..2).map(|_| rough(r, "pocket_3d")).collect(),
    );
}

#[test]
fn pocket_3d_on_terrain() {
    run_all(
        "3D pocket on terrain",
        1,
        |r| {
            let n = 10 + r.pick(20);
            terrain(r, n, 20, 1.5, 0.3)
        },
        |r, _, _| (0..2).map(|_| rough(r, "pocket_3d")).collect(),
    );
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn pocket_3d_on_mesh_blocks() {
    run_all(
        "3D pocket on a mesh of blocks",
        1,
        |r| mesh_blocks(r, 0.3),
        |r, _, _| (0..2).map(|_| rough(r, "pocket_3d")).collect(),
    );
}

/// Any part, turned any way: walls lean and hang over.
fn leaning(r: &mut Rng) -> Known {
    let k = match r.pick(3) {
        0 => plate(r, 0.25),
        1 => bodies(r, 0.25),
        _ => mesh_blocks(r, 0.3),
    };
    let axis = r.of(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, 0.8, 0.5]]);
    let deg = r.of(&[180.0, 90.0, 30.0, 45.0, 7.0, 113.7]);
    k.moved(axis, deg)
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn pocket_3d_on_leaning_parts() {
    run_all("3D pocket on leaning parts", 2, leaning, |r, _, _| {
        (0..2).map(|_| rough(r, "pocket_3d")).collect()
    });
}

fn optimised(r: &mut Rng) -> Vec<Try> {
    vec![rough(r, "optimised_load_3d")]
}

#[test]
fn optimised_load_3d_on_plates() {
    run_all(
        "3D optimised load on plates",
        1,
        |r| plate(r, 0.5),
        |r, _, _| optimised(r),
    );
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn optimised_load_3d_on_bodies() {
    run_all(
        "3D optimised load on bodies",
        1,
        |r| bodies(r, 0.25),
        |r, _, _| optimised(r),
    );
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn optimised_load_3d_on_leaning_parts() {
    run_all(
        "3D optimised load on leaning parts",
        1,
        leaning,
        |r, _, _| optimised(r),
    );
}

#[test]
fn pocket_3d_on_bodies() {
    run_all(
        "3D pocket on bodies",
        1,
        |r| bodies(r, 0.25),
        |r, _, _| (0..2).map(|_| rough(r, "pocket_3d")).collect(),
    );
}

/// Parameters of the 2-D types that clear an area.
fn clearing(rng: &mut Rng, kind: &str, geo: &str) -> Try {
    let shapes: &[&str] = if kind == "pocket_2d" {
        &["flat", "ball", "bull"]
    } else {
        &["flat", "bull"]
    };
    let (tool, about) = random_tool(rng, shapes, 0.8, 8.0);
    let d = tool.diameter;
    let side = rng.of(&[0.0, 0.0, 0.2, 0.7]);
    let down = rng.of(&[0.0, 0.1]);
    let mut p = format!(
        "[passes]\nstep_down = {:.3}\nstock_to_leave = {side}\nstock_to_leave_axial = {down}\n\
         direction = \"{}\"\n",
        rng.size(1.5, 9.0),
        rng.of(&["climb", "conventional"]),
    );
    if kind == "pocket_2d" {
        p += &format!(
            "stepover = {:.3}\npattern = \"{}\"\npass_angle_deg = {:.1}\noffset_order = \"{}\"\n",
            rng.at(0.2, 0.95) * d,
            rng.of(&["offset", "raster"]),
            rng.of(&[0.0, 45.0, 90.0, 27.3]),
            rng.of(&["inside_out", "outside_in"]),
        );
    } else {
        p += &format!("optimal_load = {:.3}\n", rng.at(0.1, 0.45) * d);
    }
    let ramps: &[&str] = if kind == "pocket_2d" {
        &["plunge", "zigzag", "helix", "profile"]
    } else {
        &["plunge", "helix"]
    };
    let l = linking(rng, d, ramps);
    let order = rng.of(&["by_level", "by_area"]);
    let groups = format!("[geometry]\n{geo}{p}{l}order = \"{order}\"\n");
    Try {
        what: format!("{kind} {about} {}", groups.replace('\n', "; ")),
        tp: tp(kind, "t", &groups),
        keep: Shape::of(&tool).by_levels(side, down),
        tool,
        tol: 0.012,
        own: None,
    }
}

fn floor(rng: &mut Rng, k: &Known) -> String {
    let f = &k.flats[rng.pick(k.flats.len())];
    format!("drive_faces = [{{ face = \"{}\" }}]\n", f.0)
}

#[test]
fn pocket_2d_on_plates() {
    run_all(
        "2D pocket",
        6,
        |r| plate(r, 0.5),
        |r, k, _| {
            (0..4)
                .map(|_| {
                    let f = floor(r, k);
                    clearing(r, "pocket_2d", &f)
                })
                .collect()
        },
    );
}

#[test]
fn optimised_load_2d_on_plates() {
    run_all(
        "2D optimised load",
        3,
        |r| plate(r, 0.5),
        |r, k, _| {
            (0..2)
                .map(|_| {
                    let f = floor(r, k);
                    clearing(r, "optimised_load_2d", &f)
                })
                .collect()
        },
    );
}

/// 2D contour round one boss, or the inside of one pocket.
fn contour_2d(rng: &mut Rng, k: &Known) -> Try {
    let w = &k.walls[rng.pick(k.walls.len())];
    let (tool, about) = random_tool(rng, &["flat", "ball", "bull"], 0.8, 8.0);
    let d = tool.diameter;
    let side = rng.of(&[0.0, 0.0, 0.2, 0.7]);
    let down = rng.of(&[0.0, 0.1]);
    let faces: Vec<String> = (w.faces.iter())
        .map(|f| format!("{{ face = \"{f}\" }}"))
        .collect();
    let mut p = format!(
        "[geometry]\ndrive_faces = [{}]\n[passes]\nside = \"{}\"\nstep_down = {:.3}\n\
         stock_to_leave = {side}\nstock_to_leave_axial = {down}\ndirection = \"{}\"\n\
         finishing_pass_count = {}\nfinishing_stepover = {:.3}\nfinish_every_level = {}\n\
         spring_pass_count = {}\n",
        faces.join(", "),
        if w.pocket { "inside" } else { "outside" },
        rng.size(1.5, 9.0),
        rng.of(&["climb", "conventional"]),
        rng.of(&[0, 0, 1, 2]),
        rng.at(0.05, 0.3) * d,
        rng.chance(0.5),
        rng.of(&[0, 0, 1])
    );
    if rng.chance(0.4) {
        p += &format!(
            "tabs = {{ mode = \"count\", count = {}, width = {:.2}, height = {:.2}, ramp_angle_deg = {:.1} }}\n",
            1 + rng.pick(5),
            rng.at(0.5, 8.0),
            rng.at(0.3, 4.0),
            rng.of(&[20.0, 45.0, 90.0])
        );
    }
    let l = linking(rng, d, &["plunge", "profile"]);
    let order = rng.of(&["by_level", "by_area"]);
    let groups = format!("{p}{l}order = \"{order}\"\n");
    Try {
        what: format!("contour_2d {about} {}", groups.replace('\n', "; ")),
        tp: tp("contour_2d", "t", &groups),
        keep: Shape::of(&tool).by_levels(side, down),
        tool,
        tol: 0.012,
        own: Some(own_points(w, w.high)),
    }
}

#[test]
fn contour_2d_on_plates() {
    run_all(
        "2D contour",
        6,
        |r| plate(r, 0.5),
        |r, k, _| (0..6).map(|_| contour_2d(r, k)).collect(),
    );
}

#[test]
fn bore_on_plates() {
    run_all(
        "Bore",
        6,
        |r| plate(r, 0.5),
        |r, k, _| {
            let round: Vec<_> = k.walls.iter().filter(|w| w.round.is_some()).collect();
            if round.is_empty() {
                return vec![];
            }
            (0..4)
                .map(|_| {
                    let w = round[r.pick(round.len())];
                    let faces: Vec<String> = (w.faces.iter())
                        .map(|f| format!("{{ face = \"{f}\" }}"))
                        .collect();
                    let hi = (1.6 * w.round.unwrap()).clamp(0.9, 8.0);
                    let (tool, about) = random_tool(r, &["flat", "ball", "bull"], 0.8, hi);
                    let d = tool.diameter;
                    let side = r.of(&[0.0, 0.0, 0.2]);
                    let l = linking(r, d, &[]);
                    let groups = format!(
                        "[geometry]\ndrive_faces = [{}]\n[passes]\npitch = {:.3}\n\
                         direction = \"{}\"\nfinishing_pass = {}\nbottom_circle = {}\n\
                         stock_to_leave = {side}\n{l}",
                        faces.join(", "),
                        r.at(0.1, 2.0),
                        r.of(&["climb", "conventional"]),
                        r.chance(0.5),
                        r.chance(0.5)
                    );
                    Try {
                        what: format!("bore {about} {}", groups.replace('\n', "; ")),
                        tp: tp("bore", "t", &groups),
                        keep: Shape::of(&tool).by_levels(side, side),
                        tool,
                        tol: 0.012,
                        own: Some(own_points(w, w.high)),
                    }
                })
                .collect()
        },
    );
}

#[test]
fn drill_on_plates() {
    run_all(
        "Drill",
        6,
        |r| plate(r, 0.5),
        |r, k, _| {
            let round_ones: Vec<_> = (k.walls.iter())
                .filter(|w| w.pocket && w.round.is_some())
                .collect();
            if round_ones.is_empty() {
                return vec![];
            }
            (0..4)
                .map(|_| {
                    let w = round_ones[r.pick(round_ones.len())];
                    let all = r.chance(0.5);
                    let geo = if all {
                        "hole_diameter = { min = 0.1, max = 100 }".to_string()
                    } else {
                        format!(
                            "drive_faces = [{{ face = \"{}\" }}, {{ face = \"{}\" }}]",
                            w.faces[0], w.faces[1]
                        )
                    };
                    let least = (round_ones.iter())
                        .map(|w| w.round.unwrap())
                        .fold(f64::INFINITY, f64::min);
                    let d = 2.0 * if all { least } else { w.round.unwrap() };
                    let text = format!("shape = \"drill\"\ndiameter = {d}\nflute_length = 80");
                    let tool = made(&text);
                    let cycle = r.of(&["drill", "peck", "chip_break", "ream", "dwell"]);
                    let groups = format!(
                        "[geometry]\n{geo}\n[passes]\ncycle = \"{cycle}\"\n\
                         retract_mode = \"{}\"\nhole_order = \"{}\"\n",
                        r.of(&["retract", "feed"]),
                        r.of(&["shortest", "selection"]),
                    );
                    Try {
                        what: format!("drill Ø{d} {}", groups.replace('\n', "; ")),
                        tp: tp("drill", "t", &groups),
                        keep: Shape::of(&tool),
                        tool,
                        tol: 0.012,
                        own: Some(if all {
                            round_ones
                                .iter()
                                .flat_map(|w| own_points(w, w.high))
                                .collect()
                        } else {
                            own_points(w, w.high)
                        }),
                    }
                })
                .collect()
        },
    );
}

#[test]
fn face_on_any_part() {
    run_all(
        "Face",
        6,
        |r| {
            if r.chance(0.5) {
                plate(r, 0.5)
            } else {
                leaning(r)
            }
        },
        |r, _, _| {
            (0..3)
                .map(|_| {
                    let (tool, about) = random_tool(r, &["flat", "bull"], 2.0, 20.0);
                    let l = linking(r, tool.diameter, &[]);
                    let down = r.of(&[0.0, 0.3]);
                    let groups = format!(
                        "[passes]\nstepover = {:.3}\ndirection = \"{}\"\npass_angle_deg = {:.1}\n\
                         step_down = {:.2}\nstock_to_leave_axial = {down}\n{l}",
                        r.at(0.3, 0.9) * tool.diameter,
                        r.of(&["zigzag", "climb", "conventional"]),
                        r.of(&[0.0, 90.0, 33.0]),
                        r.at(0.3, 2.0)
                    );
                    Try {
                        what: format!("face {about} {}", groups.replace('\n', "; ")),
                        tp: tp("face", "t", &groups),
                        keep: Shape::of(&tool).by_levels(0.0, down),
                        tool,
                        tol: 0.012,
                        own: None,
                    }
                })
                .collect()
        },
    );
}

/// One of the 3-D finishing types.
fn finishing(rng: &mut Rng, kind: &str) -> Try {
    let shapes: &[&str] = match kind {
        "horizontal" => &["flat", "ball", "bull"],
        _ => &["flat", "ball", "bull", "ball"],
    };
    let (tool, about) = random_tool(rng, shapes, 0.8, 12.0);
    let d = tool.diameter;
    let s = if tool.corner_radius() > 0.0 {
        rng.of(&[0.0, 0.0, 0.3])
    } else {
        0.0
    };
    let step = rng.at(1.0, 3.0);
    let two = |r: &mut Rng| r.of(&["climb", "conventional"]);
    let three = |r: &mut Rng| r.of(&["zigzag", "climb", "conventional"]);
    let angle = rng.of(&[0.0, 90.0, 37.0]);
    let slopes = if rng.chance(0.3) {
        let a = rng.at(0.0, 60.0);
        format!(
            "min_slope_deg = {a:.1}\nmax_slope_deg = {:.1}\n",
            rng.at(a + 5.0, 90.0)
        )
    } else {
        String::new()
    };
    let p = match kind {
        "parallel" => format!(
            "stepover = {step:.3}\npass_angle_deg = {angle}\ndirection = \"{}\"\n{slopes}",
            three(rng)
        ),
        "contour" => format!(
            "step_down = {step:.3}\ndirection = \"{}\"\n{slopes}",
            two(rng)
        ),
        "scallop" => format!(
            "stepover = {step:.3}\ndirection = \"{}\"\ncut_direction = \"{}\"\ncontinuous = {}\n",
            rng.of(&["outside_in", "inside_out"]),
            two(rng),
            rng.chance(0.4)
        ),
        "spiral" => format!(
            "stepover = {step:.3}\ndirection = \"{}\"\nrotation = \"{}\"\nmachine_corners = {}\n",
            rng.of(&["outside_in", "inside_out"]),
            rng.of(&["cw", "ccw"]),
            rng.chance(0.5)
        ),
        "steep_and_shallow" => format!(
            "threshold_deg = {:.1}\noverlap = {:.2}\nregion_order = \"{}\"\n\
             steep = {{ step_down = {step:.3}, direction = \"{}\" }}\n\
             shallow = {{ pattern = \"{}\", stepover = {:.3}, pass_angle_deg = {angle} }}\n",
            rng.at(20.0, 70.0),
            rng.at(0.0, 2.0),
            rng.of(&["steep_first", "shallow_first"]),
            two(rng),
            rng.of(&["parallel", "scallop"]),
            rng.at(1.0, 3.0)
        ),
        _ => format!(
            "stepover = {:.3}\npattern = \"{}\"\npass_angle_deg = {angle}\ndirection = \"{}\"\n",
            rng.at(0.2, 0.8) * d,
            rng.of(&["offset", "raster"]),
            two(rng)
        ),
    };
    let mut l = linking(rng, d, &[]);
    if rng.chance(0.4) {
        l += "transitions = \"smooth\"\n";
    }
    let groups = format!("[passes]\nstock_to_leave = {s}\n{p}{l}");
    let shape = Shape::of(&tool);
    Try {
        what: format!("{kind} {about} {}", groups.replace('\n', "; ")),
        tp: tp(kind, "t", &groups),
        keep: if kind == "horizontal" {
            shape.by_levels(s, s)
        } else {
            shape.grown(s)
        },
        tool,
        tol: 0.012,
        own: None,
    }
}

const FINISHING: [&str; 6] = [
    "parallel",
    "contour",
    "scallop",
    "spiral",
    "steep_and_shallow",
    "horizontal",
];

fn finish_on(name: &str, cases: u64, part: impl Fn(&mut Rng) -> Known + Sync) {
    run_all(name, cases, part, |r, _, _| {
        let mut all = FINISHING.map(|k| finishing(r, k));
        // Another type first in each test, for those that do only one.
        all.rotate_left(name.len() % FINISHING.len());
        all.into()
    });
}

#[test]
fn finishing_on_plates() {
    finish_on("finishing on plates", 1, |r| plate(r, 0.5));
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn finishing_on_bodies() {
    finish_on("finishing on bodies", 1, |r| bodies(r, 0.25));
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn finishing_on_leaning_parts() {
    finish_on("finishing on leaning parts", 1, leaning);
}

#[test]
fn finishing_on_mesh_blocks() {
    finish_on("finishing on a mesh of blocks", 1, |r| mesh_blocks(r, 0.3));
}

/// Several toolpaths after each other, each told what the ones before left,
/// as in a project. The columns say what is really left.
fn chain(name: &str, cases: u64, part: impl Fn(&mut Rng) -> Known + Sync) {
    let cases = var("AUDIT_CASES").unwrap_or(cases);
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let only = std::env::var("AUDIT_ONLY").unwrap_or_default();
    let all: Vec<Found> = (seed..seed + cases)
        .into_par_iter()
        .filter(|case| format!("case {case},").contains(&only))
        .map(|case| {
            let mut rng = Rng::new(case);
            let k = part(&mut rng);
            let cloud = k.cloud();
            let (lo, hi) = k.bounds();
            let more = rng.of(&[0.0, 1.0, 4.0]);
            let up = rng.of(&[0.0, 1.5]);
            let stock = Stock::new(
                [lo[0] - more, lo[1] - more, lo[2]],
                [hi[0] + more, hi[1] + more, hi[2] + up],
            )
            .model(lo[2], hi[2]);
            let mut left = Columns::block(stock.min, stock.max, 0.31);
            let mut known = LayeredStock::planar(&stock.aabb());
            let mut f = Found::default();
            let mut said = Vec::new();
            for n in 0..var("AUDIT_CASES").map_or(2, |_| 4) {
                let mut t = match rng.pick(if n == 0 { 4 } else { 9 }) {
                    0 | 1 => rough(&mut rng, "pocket_3d"),
                    2 if !k.flats.is_empty() => {
                        let geo = floor(&mut rng, &k);
                        clearing(&mut rng, "pocket_2d", &geo)
                    }
                    3 if !k.walls.is_empty() => contour_2d(&mut rng, &k),
                    _ => {
                        let kind = rng.of(&FINISHING);
                        finishing(&mut rng, kind)
                    }
                };
                if n > 0 && rng.chance(0.5) && t.what.starts_with("pocket") {
                    t.tp.params
                        .set("geometry.rest_from", Some(PValue::Enum("previous".into())))
                        .expect("rest");
                    t.what += "rest_from = previous";
                }
                said.push(t.what.clone());
                let r = match calc(&k.geometry, &t, stock, Some(&known)) {
                    Ok(r) => r,
                    Err(e) => {
                        *f.refused.entry(e.join(",")).or_default() += 1;
                        continue;
                    }
                };
                f.paths += 1;
                // Only the rapids: the part is the business of other tests.
                let s = Shape::of(&t.tool);
                let rep = follow(&r, &s, &s, &Cloud::new(&[[0.0; 3]]), 1e9, Some(&mut left));
                if let Some(w) = rep.rapid.filter(|w| w.deep > TOUCH) {
                    eprintln!("FAULT in case {case}, toolpath {n}: {w:?}");
                    f.bad.push((
                        w.deep,
                        format!(
                            "{:.4} in the stock on a rapid {:?}, tip {:.3?}, at {:.3?}: case {case}, \
                             {}, told {:?}, after\n   {}",
                            w.deep,
                            w.motion,
                            w.tip,
                            w.at,
                            k.name,
                            codes(&r),
                            said.join("\n   ")
                        ),
                    ));
                }
                known.apply(&r.result, Sweep::of(&t.tool), 0.01);
            }
            let _ = &cloud;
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
fn rapids_after_other_toolpaths_on_plates() {
    chain("rapids on plates", 1, |r| plate(r, 1.0));
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn rapids_after_other_toolpaths_on_bodies() {
    chain("rapids on bodies", 1, |r| bodies(r, 1.0));
}

fn number(groups: &str, key: &str) -> f64 {
    let at = groups.find(&format!(" {key} = ")).unwrap() + key.len() + 4;
    let end = groups[at..].find(';').unwrap();
    groups[at..at + end].parse().unwrap()
}

/// A clearing type never meets more of the stock at once than its step
/// down: not on a cut, a ramp, a lead or a link, also as rest roughing after
/// other toolpaths, and it goes straight down through stock only as far.
fn loads_of(name: &str, cases: u64, part: impl Fn(&mut Rng) -> Known + Sync) {
    let cases = var("AUDIT_CASES").unwrap_or(cases);
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let toolpaths = var("AUDIT_CASES").map_or(2, |_| 3);
    let seeds: Vec<u64> = (seed..seed + cases).collect();
    loads_in(name, &seeds, toolpaths, part);
}

fn loads_in(name: &str, seeds: &[u64], toolpaths: usize, part: impl Fn(&mut Rng) -> Known + Sync) {
    let all: Vec<Found> = seeds
        .par_iter()
        .map(|&case| {
            let mut rng = Rng::new(case);
            let k = part(&mut rng);
            let (lo, hi) = k.bounds();
            let more = rng.of(&[0.0, 1.0, 4.0]);
            let up = rng.of(&[0.0, 1.5]);
            let stock = Stock::new(
                [lo[0] - more, lo[1] - more, lo[2]],
                [hi[0] + more, hi[1] + more, hi[2] + up],
            )
            .model(lo[2], hi[2]);
            let mut left = Columns::block(stock.min, stock.max, 0.31);
            let mut known = LayeredStock::planar(&stock.aabb());
            let mut f = Found::default();
            let mut said = Vec::new();
            for n in 0..toolpaths {
                let kind = rng.of(&["pocket_3d", "pocket_3d", "optimised_load_3d"]);
                let mut t = match rng.pick(5) {
                    0 if !k.flats.is_empty() => {
                        let geo = floor(&mut rng, &k);
                        let kind = rng.of(&["pocket_2d", "optimised_load_2d"]);
                        clearing(&mut rng, kind, &geo)
                    }
                    _ => rough(&mut rng, kind),
                };
                if n > 0 && rng.chance(0.7) {
                    t.tp.params
                        .set("geometry.rest_from", Some(PValue::Enum("previous".into())))
                        .expect("rest");
                    t.what += "rest_from = previous";
                }
                said.push(t.what.clone());
                let r = match calc(&k.geometry, &t, stock, Some(&known)) {
                    Ok(r) => r,
                    Err(e) => {
                        *f.refused.entry(e.join(",")).or_default() += 1;
                        continue;
                    }
                };
                f.paths += 1;
                let told = codes(&r);
                for c in &told {
                    *f.told.entry(c.clone()).or_default() += 1;
                }
                let step = number(&t.what, "step_down");
                let most = step + 0.1;
                for (w, share) in loads(&r, &Shape::of(&t.tool), &mut left, most) {
                    if share > 0.1 {
                        let text = format!(
                            "{:.3} of stock at once under {share:.2} of the tool, step down {step}, on a {:?}, tip {:.3?}, at \
                             {:.3?}: case {case}, toolpath {n}, {}, told {told:?}, after\n   {}",
                            w.deep,
                            w.motion,
                            w.tip,
                            w.at,
                            k.name,
                            said.join("\n   ")
                        );
                        eprintln!("FAULT {text}");
                        f.bad.push((w.deep - step, text));
                    }
                }
                known.apply(&r.result, Sweep::of(&t.tool), 0.01);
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

/// A block with a closed pocket of 40 x 30 mm, 12 mm deep: the 3D and the 2D
/// optimised load clear it to its middle, whatever way the tool goes in, and
/// meet no more stock at once than their step down.
#[test]
fn optimised_load_clears_the_middle_of_a_closed_pocket() {
    let (outer, hole) = (
        Profile::rect(0.0, 0.0, 60.0, 50.0),
        Profile::rect(10.0, 10.0, 50.0, 40.0),
    );
    let mut w = Writer::new([0.0; 3]);
    w.walls(&outer, 0.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&hole), 20.0, true);
    w.walls(&hole, 8.0, 20.0, false);
    w.cap(&hole, &[], 8.0, true);
    let mut geometry = load(&w.finish("pocket"));
    geometry.bodies[0].id = "b-1".into();
    let stock = Stock::new([0.0; 3], [60.0, 50.0, 20.0]).model(0.0, 20.0);
    let mut bad = Vec::new();
    let whole = LayeredStock::planar(&stock.aabb());
    for (kind, rest) in [
        ("optimised_load_3d", false),
        ("optimised_load_2d", false),
        ("optimised_load_2d", true),
    ] {
        for ramp in ["helix", "plunge"] {
            for lead in ["none", "arc"] {
                let drive = match (kind, rest) {
                    ("optimised_load_3d", _) => "",
                    (_, false) => "[geometry]\ndrive_faces = [{ face = \"f-1.10\" }]\n",
                    _ => {
                        "[geometry]\ndrive_faces = [{ face = \"f-1.10\" }]\n\
                         rest_from = \"previous\"\n"
                    }
                };
                let groups = format!(
                    "{drive}[passes]\nstep_down = 3.0\noptimal_load = 1.5\n[linking]\n\
                     lead_in = {{ kind = \"{lead}\", radius = 2.0, length = 3.0 }}\n\
                     ramp = {{ kind = \"{ramp}\", angle_deg = 3.0, radius = 2.0 }}\n"
                );
                let t = Try {
                    what: format!("{kind} rest {rest}, {ramp}, lead {lead}"),
                    tp: tp(kind, "f6", &groups),
                    tool: tool("f6"),
                    keep: Shape::of(&tool("f6")),
                    own: None,
                    tol: 0.01,
                };
                let r = calc(&geometry, &t, stock, rest.then_some(&whole))
                    .unwrap_or_else(|e| panic!("{e:?}"));
                let mut left = Columns::block(stock.min, stock.max, 0.5);
                let met = loads(&r, &t.keep, &mut left, 3.1)
                    .into_iter()
                    .map(|(w, _)| w.deep)
                    .fold(0.0, f64::max);
                let (mut standing, mut all) = (0, 0);
                for k in 0..left.top.len() {
                    let c = left.at(k);
                    if (11.0..49.0).contains(&c[0]) && (11.0..39.0).contains(&c[1]) {
                        all += 1;
                        standing += i32::from(left.top[k] > 19.9);
                    }
                }
                let part = f64::from(standing) / f64::from(all);
                if part > 0.01 || met > 3.1 {
                    bad.push(format!(
                        "{}: {:.0} % of the pocket still stands, {met:.2} mm met at once, told {:?}",
                        t.what,
                        100.0 * part,
                        codes(&r)
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Leads of an optimised load that began in what the path had left (#202).
#[test]
fn leads_of_an_optimised_load_go_no_deeper_than_a_step() {
    loads_in("loads of two plates", &[106, 137], 3, |r| plate(r, 1.0));
}

#[test]
fn loads_on_plates() {
    loads_of("loads on plates", 1, |r| plate(r, 1.0));
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn loads_on_bodies() {
    loads_of("loads on bodies", 1, |r| bodies(r, 1.0));
}

#[test]
#[ignore = "slow in a debug build; for a search"]
fn loads_on_terrain() {
    loads_of("loads on terrain", 1, |r| {
        let n = 10 + r.pick(20);
        terrain(r, n, 20, 1.5, 0.3)
    });
}

#[test]
fn chamfer_2d_on_plates() {
    run_all(
        "2D chamfer",
        6,
        |r| plate(r, 0.5),
        |r, k, _| {
            (0..4)
                .map(|_| {
                    let w = &k.walls[r.pick(k.walls.len())];
                    let half = r.of(&[30.0f64, 45.0, 60.0]);
                    let d = r.of(&[6.0, 12.0]);
                    let tip = r.of(&[0.0, 0.2, 1.0]);
                    let text = format!(
                        "shape = \"v\"\ndiameter = {d}\nhalf_angle_deg = {half}\n\
                         tip_diameter = {tip}\nflute_length = 80"
                    );
                    let tool = made(&text);
                    let width = r.at(0.2, 1.5);
                    let down = width / libm::tan(half.to_radians());
                    let faces: Vec<String> = (w.faces.iter())
                        .map(|f| format!("{{ face = \"{f}\" }}"))
                        .collect();
                    let l = linking(r, d, &["plunge", "profile"]);
                    let groups = format!(
                        "[geometry]\ndrive_faces = [{}]\n[passes]\nchamfer_width = {width:.3}\n\
                         tip_offset = {:.2}\nside = \"{}\"\ndirection = \"{}\"\n{l}",
                        faces.join(", "),
                        r.of(&[0.0, 0.2, 0.5]),
                        if w.pocket { "inside" } else { "outside" },
                        r.of(&["climb", "conventional"]),
                    );
                    // The wall below the chamfer.
                    let low = w.high - down - 0.005;
                    let own = own_points(w, low);
                    let own = own.into_iter().filter(|p| p[2] <= low).collect();
                    Try {
                        what: format!("chamfer_2d {text} {}", groups.replace('\n', "; ")),
                        tp: tp("chamfer_2d", "t", &groups),
                        keep: Shape::of(&tool),
                        tool,
                        tol: 0.012,
                        own: Some(own),
                    }
                })
                .collect()
        },
    );
}

/// The curves of a [`sign`] as a selection.
fn curves(of: &[&Wall]) -> String {
    let list: Vec<String> = (of.iter())
        .map(|w| format!("{{ body = \"{}\" }}", w.faces[0]))
        .collect();
    format!("[geometry]\ndrive_curves = [{}]\n", list.join(", "))
}

#[test]
fn engrave_on_signs() {
    run_all(
        "Engrave",
        1,
        |r| sign(r, 0.5),
        |r, k, _| {
            (0..3)
                .map(|_| {
                    let half = r.of(&[10.0f64, 30.0, 45.0, 60.0]);
                    let tip = r.of(&[0.0, 0.0, 0.2, 0.8]);
                    let text = format!(
                        "shape = \"v\"\ndiameter = {}\nhalf_angle_deg = {half}\n\
                         tip_diameter = {tip}\nflute_length = 80",
                        r.of(&[3.0, 6.0, 20.0])
                    );
                    let tool = made(&text);
                    let tol = r.of(&[0.01, 0.05]);
                    let cone = 0.5 * (tool.diameter - tip) / libm::tan(half.to_radians());
                    let mut p = format!(
                        "{}[passes]\nmachining_tolerance = {tol}\nmax_depth = {:.3}\n\
                         corner_sharpening = {}\n",
                        curves(&k.walls.iter().collect::<Vec<_>>()),
                        (r.at(0.1, 0.99) * cone).min(9.0),
                        r.chance(0.5)
                    );
                    if r.chance(0.4) {
                        p += &format!("step_down = {:.3}\n", r.at(0.3, 3.0));
                    }
                    let l = format!(
                        "[linking]\nretract = \"{}\"\nsafety_distance = {}\n",
                        r.of(&["full", "minimum", "stay_down"]),
                        r.of(&["1", "0.2", "3"])
                    );
                    let groups = format!("{p}{l}");
                    Try {
                        what: format!("engrave {} {}", text, groups).replace('\n', "; "),
                        tp: tp("engrave", "t", &groups),
                        keep: Shape::of(&tool),
                        tool,
                        tol: tol + 2e-3,
                        own: None,
                    }
                })
                .collect()
        },
    );
}

/// Trace beside a closed curve, at least the tool's radius away from it.
/// Without leads: nothing tells them of the other curves of the drawing.
#[test]
fn trace_on_signs() {
    run_all(
        "Trace",
        4,
        |r| sign(r, 0.5),
        |r, k, stock| (0..5).map(|_| trace(r, k, stock, false)).collect(),
    );
}

/// The same with leads, where the curve is alone in the drawing (#187).
#[test]
fn trace_with_leads_on_signs() {
    run_all(
        "Trace with leads",
        60,
        |r| {
            let mut k = sign(r, 0.5);
            let w = k.walls.swap_remove(r.pick(k.walls.len()));
            (k.geometry.bodies).retain(|b| b.id == "b-1" || w.faces.contains(&b.id));
            k.points.truncate(2);
            (k.points).extend(round(&w.profile, 0.05).iter().map(|p| [p[0], p[1], w.high]));
            k.walls = vec![w];
            k
        },
        |r, k, stock| (0..5).map(|_| trace(r, k, stock, true)).collect(),
    );
}

fn trace(r: &mut Rng, k: &Known, stock: Stock, leads: bool) -> Try {
    let w = &k.walls[r.pick(k.walls.len())];
    let (tool, about) = random_tool(r, &["flat", "ball", "bull"], 0.4, 6.0);
    let d = tool.diameter;
    let off = (0.5 * d + r.of(&[0.0, 0.0, 0.5])) * r.of(&[1.0, -1.0]);
    let deep = r.at(0.3, 9.0);
    let l = linking(r, d, &["plunge", "profile"]);
    let l: Vec<&str> = l
        .lines()
        .filter(|l| leads || !l.starts_with("lead"))
        .collect();
    let l = l.join("\n");
    let groups = format!(
        "{}[heights]\nbottom = {{ ref = \"stock_top\", offset = {:.3} }}\n\
         [passes]\nside_offset = {off:.6}\nstep_down = {:.3}\n\
         direction = \"{}\"\n{l}",
        curves(&[w]),
        -deep - (stock.max[2] - w.high),
        r.size(1.5, 9.0),
        r.of(&["any", "selection", "reversed"])
    );
    let low = w.high - deep;
    Try {
        what: format!("trace {about} {}", groups.replace('\n', "; ")),
        tp: tp("trace", "t", &groups),
        keep: Shape::of(&tool),
        tool,
        tol: 0.012,
        own: Some(own_points(w, low)),
    }
}
