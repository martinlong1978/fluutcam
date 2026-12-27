// SPDX-License-Identifier: MIT OR Apache-2.0

//! Plans (D19 §4.2, #144): a pocket with several tools is calculated,
//! simulated and posted as toolpaths with one tool each.

#[path = "audit_program/gcode.rs"]
#[allow(dead_code)]
mod gcode;
#[path = "../../fluut-cam/tests/support/mod.rs"]
#[allow(unused_imports)]
mod support;

use fluut_core::ops::TemplateTarget;
use fluut_core::{JobReport, JobState, PostOptions, Session, SimSettings, Targets};
use fluut_geom::Point2;
use fluut_model::edit::Edit;
use fluut_model::library::{DefKind, LayerKind};
use fluut_model::template::{Source, save_text};
use fluut_model::{Diagnostic, Severity};
use std::fmt::Write as _;
use std::path::Path;
use support::parts::Rng;

/// Name, number, diameter, stepover, step down.
const TOOLS: [(&str, u32, f64, f64, f64); 4] = [
    ("t12", 1, 12.0, 5.0, 4.0),
    ("t6", 2, 6.0, 2.4, 3.0),
    ("t3", 3, 3.0, 1.2, 1.5),
    ("t2", 4, 2.0, 0.8, 1.0),
];

fn library() -> String {
    let mut s = String::from("format = \"fluut.tools/1\"\nid = \"shop\"\nname = \"Shop\"\n");
    for (id, n, d, so, sd) in TOOLS {
        write!(
            s,
            "[[tool]]\nid = \"{id}\"\nname = \"{d} mm flat\"\nnumber = {n}\nshape = \"flat\"\n\
             diameter = {d:?}\nflute_length = 30\n[[tool.preset]]\nmaterial = \"MDF\"\n\
             rpm = {}\nfeed = {}\nplunge = 300\nstepover = {so:?}\nstep_down = {sd:?}\n",
            10000 + 1000 * n,
            2000 - 200 * n,
        )
        .unwrap();
    }
    s
}

fn diameter(tool: &str) -> f64 {
    TOOLS.iter().find(|t| t.0 == tool).unwrap().2
}

/// Which Setup the pockets are in.
#[derive(Copy, Clone, PartialEq, Debug)]
enum In {
    Sheet,
    ThreeAxis,
    Indexed,
}

/// Closed curves; one inside another is an island.
type Drawing = Vec<Vec<[f64; 2]>>;

fn dxf(d: &Drawing) -> String {
    let mut s = String::from("0\nSECTION\n2\nENTITIES\n");
    for l in d {
        write!(s, "0\nLWPOLYLINE\n8\nP\n90\n{}\n70\n1\n", l.len()).unwrap();
        for p in l {
            write!(s, "10\n{:?}\n20\n{:?}\n", p[0], p[1]).unwrap();
        }
    }
    s + "0\nENDSEC\n0\nEOF\n"
}

/// A corner of the drawing, for its place on a Sheet.
fn low(d: &Drawing) -> [f64; 2] {
    d.iter()
        .flatten()
        .fold([f64::INFINITY; 2], |m, p| [m[0].min(p[0]), m[1].min(p[1])])
}

const DEEP: f64 = 5.0;

/// A project with `paths` on a Setup of this kind, on stock 100 × 80 × 10.
fn project(name: &str, kind: In, d: &Drawing, paths: &str) -> Session {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("plans-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    std::fs::write(dir.join("tools/shop.toml"), library()).unwrap();
    std::fs::write(dir.join("d.dxf"), dxf(d)).unwrap();
    let at = low(d);
    let (machine, artwork, setup) = match kind {
        In::Sheet => (
            "3axis",
            "[[artwork]]\nid = \"a1\"\nname = \"A\"\nkind = \"file\"\nsource = \"g1\"\n",
            format!(
                "kind = \"sheet\"\nsheet = {{ width = 100, length = 80, thickness = 10 }}\n\
                 zero = {{ method = \"sheet\", at = \"front_left\", z = \"top\" }}\n\
                 [[setup.artwork]]\nartwork = \"a1\"\nanchor = \"front_left\"\nat = [{:?}, {:?}]\n",
                at[0], at[1]
            ),
        ),
        In::ThreeAxis => (
            "3axis",
            "",
            "kind = \"three_axis\"\nstock = { kind = \"block\", margin = [5, 5, 10] }\n".into(),
        ),
        In::Indexed => (
            "4axis",
            "",
            "kind = \"indexed\"\norientation = { rotary_axis = \"+X\" }\n\
             index_angle = { mode = \"absolute\", value = 0 }\n\
             stock = { kind = \"block\", margin = [5, 5, 10] }\n"
                .into(),
        ),
    };
    let text = format!(
        "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-{machine}-router@1\"\n[[geometry]]\nid = \"g1\"\n\
         path = \"d.dxf\"\nkind = \"dxf\"\nunit = \"mm\"\n{artwork}\n\
         [[setup]]\nid = \"s1\"\nname = \"One\"\nmaterial = \"MDF\"\n{setup}{paths}"
    );
    std::fs::write(dir.join("p.fluut"), &text).unwrap();
    let s = Session::open(&dir.join("p.fluut"), &[]).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s
}

fn drive(kind: In) -> &'static str {
    match kind {
        In::Sheet => "drive_curves = [{ artwork = \"a1\" }]",
        _ => "drive_curves = [{ body = \"b-g1.1\" }]",
    }
}

/// A pocket [`DEEP`] below the drawing or the top of the sheet.
fn path(id: &str, name: &str, kind: In, head: &str, geometry: &str, passes: &str) -> String {
    let (top, r) = match kind {
        In::Sheet => (0.0, "stock_top"),
        _ => (0.0, "selection"),
    };
    format!(
        "\n[[setup.toolpath]]\nid = \"{id}\"\nname = \"{name}\"\ntype = \"pocket_2d\"\n{head}\
         [setup.toolpath.geometry]\n{}\n{geometry}[setup.toolpath.heights]\n\
         top = {{ ref = \"{r}\", offset = {top:?} }}\n\
         bottom = {{ ref = \"{r}\", offset = {:?} }}\n[setup.toolpath.passes]\n{passes}",
        drive(kind),
        top - DEEP
    )
}

/// One tool of a list, with what replaces its preset.
#[derive(Clone, Debug)]
struct Entry {
    tool: &'static str,
    rpm: Option<f64>,
    feed: Option<f64>,
    step_down: Option<f64>,
    stepover: Option<f64>,
}

impl Entry {
    fn of(tool: &'static str) -> Entry {
        Entry {
            tool,
            rpm: None,
            feed: None,
            step_down: None,
            stepover: None,
        }
    }

    fn text(&self) -> String {
        let mut s = format!("{{ tool = \"shop#{}\"", self.tool);
        for (k, v) in [
            ("spindle_rpm", self.rpm),
            ("feed", self.feed),
            ("step_down", self.step_down),
            ("stepover", self.stepover),
        ] {
            if let Some(v) = v {
                write!(s, ", {k} = {v:?}").unwrap();
            }
        }
        s + " }"
    }
}

/// What the plan has besides its tools.
#[derive(Clone, Debug, Default)]
struct Wall {
    leave: f64,
    allowance: f64,
    pass: &'static str,
    more: String,
}

fn plan(kind: In, list: &[Entry], w: &Wall) -> String {
    let tools: Vec<String> = list.iter().map(Entry::text).collect();
    let mut p = format!(
        "tools = [{}]\nstock_to_leave = {:?}\n{}",
        tools.join(", "),
        w.leave,
        w.more
    );
    if w.allowance > 0.0 {
        writeln!(p, "wall_allowance = {:?}", w.allowance).unwrap();
    }
    if !w.pass.is_empty() {
        writeln!(p, "wall_pass = \"{}\"", w.pass).unwrap();
    }
    path("t1", "Pocket", kind, "", "", &p)
}

/// The same as [`plan`] with one toolpath for each tool, as a user makes
/// them.
fn by_hand(kind: In, list: &[Entry], w: &Wall) -> String {
    let mut s = String::new();
    for (i, e) in list.iter().enumerate() {
        let last = i + 1 == list.len();
        let mut p = w.more.clone();
        // Without an allowance no tool goes along the wall.
        if !last && w.pass == "none" && w.allowance == 0.0 {
            p += "wall_pass = \"none\"\n";
        }
        if last {
            writeln!(p, "stock_to_leave = {:?}", w.leave).unwrap();
            if w.allowance > 0.0 {
                writeln!(p, "wall_allowance = {:?}", w.allowance).unwrap();
            }
            if !w.pass.is_empty() {
                writeln!(p, "wall_pass = \"{}\"", w.pass).unwrap();
            }
        } else {
            writeln!(p, "stock_to_leave = {:?}", w.leave + w.allowance).unwrap();
            writeln!(p, "stock_to_leave_axial = {:?}", w.leave).unwrap();
        }
        if let Some(v) = e.step_down {
            writeln!(p, "step_down = {v:?}").unwrap();
        }
        if let Some(v) = e.stepover {
            writeln!(p, "stepover = {v:?}").unwrap();
        }
        if e.rpm.is_some() || e.feed.is_some() {
            p.push_str("[setup.toolpath.tool_params]\n");
            if let Some(v) = e.rpm {
                writeln!(p, "spindle_rpm = {v:?}").unwrap();
            }
            if let Some(v) = e.feed {
                writeln!(p, "feed = {{ cut = {v:?} }}").unwrap();
            }
        }
        let rest = if i > 0 {
            "rest_from = \"previous\"\n"
        } else {
            ""
        };
        s += &path(
            &format!("h{}", i + 1),
            &format!("Pocket, {} mm flat", diameter(e.tool)),
            kind,
            &format!("tool = \"shop#{}\"\n", e.tool),
            rest,
            &p,
        );
    }
    s
}

fn post(s: &mut Session, post: &str) -> Result<String, Vec<Diagnostic>> {
    let o = PostOptions {
        date: "2026-12-27".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let store = fluut_post::builtin::builtin_store();
    s.post(post, &store, &o).map(|(o, _)| o.files.concat())
}

fn done(r: &[JobReport]) {
    for r in r {
        assert!(matches!(r.state, JobState::Done { .. }), "{r:#?}");
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn simple() -> Drawing {
    vec![rect(10.0, 10.0, 60.0, 40.0), rect(35.0, 25.0, 10.0, 10.0)]
}

fn three() -> Vec<Entry> {
    ["t12", "t6", "t2"].map(Entry::of).to_vec()
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// One to three pockets beside each other, some with an island.
fn random_drawing(rng: &mut Rng) -> Drawing {
    let n = 1 + rng.pick(3);
    let w = 90.0 / n as f64;
    let mut d = Drawing::new();
    for i in 0..n {
        let c = [5.0 + w * (i as f64 + 0.5), 40.0];
        let ring = |rng: &mut Rng, lo: f64, hi: f64, k: usize| -> Vec<[f64; 2]> {
            let turn = rng.at(0.0, 1.0);
            (0..k)
                .map(|j| {
                    let a = std::f64::consts::TAU * (j as f64 + turn) / k as f64;
                    let r = rng.at(lo, hi);
                    let (s, k) = libm::sincos(a);
                    [r2(c[0] + r * k), r2(c[1] + r * s)]
                })
                .collect()
        };
        let most = 0.5 * w - 2.0;
        let k = 4 + rng.pick(5);
        d.push(ring(rng, 0.7 * most, most, k));
        if most > 14.0 && rng.chance(0.6) {
            let k = 3 + rng.pick(3);
            d.push(ring(rng, 1.5, 0.22 * most, k));
        }
    }
    d
}

fn random_list(rng: &mut Rng) -> Vec<Entry> {
    let mut list: Vec<Entry> = (["t12", "t6", "t3", "t2"].iter())
        .filter(|_| rng.chance(0.65))
        .map(|t| Entry::of(t))
        .collect();
    if list.is_empty() {
        list.push(Entry::of("t6"));
    }
    if rng.chance(0.1) {
        list.reverse();
    }
    for e in &mut list {
        let d = diameter(e.tool);
        if rng.chance(0.3) {
            e.rpm = Some(r2(rng.at(9000.0, 20000.0)));
        }
        if rng.chance(0.3) {
            e.feed = Some(r2(rng.at(300.0, 3000.0)));
        }
        if rng.chance(0.3) {
            e.step_down = Some(r2(rng.at(1.0, 5.0)));
        }
        if rng.chance(0.3) {
            e.stepover = Some(r2(rng.at(0.2 * d, 0.6 * d)));
        }
    }
    list
}

fn random_wall(rng: &mut Rng, list: &[Entry]) -> Wall {
    let last = diameter(list.last().unwrap().tool);
    let allowance = if rng.chance(0.5) {
        r2(rng.at(0.05, 0.4 * last))
    } else {
        0.0
    };
    let raster = rng.chance(0.4);
    let pass = match rng.pick(4) {
        0 => "",
        1 => "first",
        2 => "last",
        _ if raster || allowance > 0.0 => "none",
        _ => "",
    };
    let mut more = String::new();
    if raster {
        writeln!(more, "pattern = \"raster\"").unwrap();
        writeln!(more, "pass_angle_deg = {}", rng.pick(180)).unwrap();
    }
    if rng.chance(0.3) {
        more += "offset_order = \"outside_in\"\n";
    }
    if rng.chance(0.3) {
        more += "pocket_order = \"shortest\"\n";
    }
    if rng.chance(0.3) {
        more += "direction = \"conventional\"\n";
    }
    Wall {
        leave: if rng.chance(0.4) { 0.3 } else { 0.0 },
        allowance,
        pass,
        more,
    }
}

const POSTS: [&str; 5] = [
    "fluut/linuxcnc",
    "fluut/grbl",
    "fluut/gcode",
    "fluut/mach3",
    "fluut/centroid",
];

/// How far a point is from the nearest curve, and whether it is in the
/// pocket: inside an odd number of curves.
fn place(d: &Drawing, p: Point2) -> (f64, bool) {
    let mut near = f64::INFINITY;
    let mut odd = false;
    for l in d {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let q = [p.x() - a[0], p.y() - a[1]];
            let t = (q[0] * e[0] + q[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]);
            let t = t.clamp(0.0, 1.0);
            near = near.min(libm::hypot(q[0] - t * e[0], q[1] - t * e[1]));
            if (a[1] > p.y()) != (b[1] > p.y())
                && p.x() < a[0] + (p.y() - a[1]) / (b[1] - a[1]) * e[0]
            {
                odd = !odd;
            }
        }
    }
    (near, odd)
}

#[test]
fn a_plan_gives_the_program_of_the_toolpaths_made_by_hand() {
    let cases = std::env::var("PLAN_CASES").map_or(24, |v| v.parse().unwrap());
    let mut posted = 0;
    let mut measured = [0; 3];
    for case in 0..cases {
        let mut rng = Rng::new(1440 + case);
        let kind = rng.of(&[In::Sheet, In::ThreeAxis, In::Indexed]);
        let d = random_drawing(&mut rng);
        let list = random_list(&mut rng);
        let wall = random_wall(&mut rng, &list);
        let what = format!("case {case} {kind:?} {list:?} {wall:?}\n{d:?}");
        let mut a = project(&format!("a{case}"), kind, &d, &plan(kind, &list, &wall));
        let mut b = project(&format!("b{case}"), kind, &d, &by_hand(kind, &list, &wall));
        let (ra, rb) = (a.calculate(&Targets::All), b.calculate(&Targets::All));
        assert_eq!(ra.len(), list.len(), "{what}");
        for (x, y) in ra.iter().zip(&rb) {
            assert_eq!(x.state, y.state, "{what}\n{x:#?}\n{y:#?}");
        }
        // A tool that fits nowhere has no moves, and no program: both ways.
        for p in POSTS {
            let p = match (kind, p) {
                (In::Indexed, "fluut/linuxcnc") => "fluut/linuxcnc-4x",
                (In::Indexed, "fluut/gcode") => "fluut/grblhal-4x",
                (In::Indexed, "fluut/centroid") => "fluut/centroid-4x",
                (In::Indexed, _) => continue,
                (_, p) => p,
            };
            match (post(&mut a, p), post(&mut b, p)) {
                (Ok(x), Ok(y)) => {
                    let same = x.lines().zip(y.lines()).find(|(x, y)| x != y);
                    assert!(x == y, "{what}\n{p}\n{same:?}");
                    posted += 1;
                    if p.starts_with("fluut/linuxcnc") {
                        // A tool that finds nothing left is not in it.
                        let cuts = |r: &JobReport| r.stats.is_some_and(|s| s.cut_length > 0.0);
                        let used: Vec<bool> = ra.iter().map(cuts).collect();
                        inside(&x, kind, &d, (&list, &used), &wall, &what);
                        measured[kind as usize] += 1;
                    }
                }
                (Err(x), Err(y)) => {
                    let codes =
                        |d: &[Diagnostic]| d.iter().map(|d| d.code.clone()).collect::<Vec<_>>();
                    assert_eq!(codes(&x), codes(&y), "{what}");
                }
                (x, y) => panic!("{what}\n{p}\n{x:?}\n{y:?}"),
            }
        }
    }
    assert!(posted as u64 > 2 * cases, "{posted}");
    assert!(measured.iter().all(|n| *n > 2), "{measured:?}");
}

/// The zero of the program in the drawing, with the height of the drawing at
/// 0: worked out here from the Setup of [`project`], not asked of the program.
fn zero(kind: In, d: &Drawing) -> [f64; 3] {
    let at = low(d);
    match kind {
        In::Sheet => [0.0; 3],
        // The front left corner of the stock, on top.
        In::ThreeAxis => [at[0] - 5.0, at[1] - 5.0, 10.0],
        // The left end of the stock, on the rotary axis: X of the drawing.
        In::Indexed => [at[0] - 5.0, 0.0, 0.0],
    }
}

/// No tool of the program is nearer to a wall, or lower, than it may be, and
/// the tools come in the order of the list, one change for each. The deepest
/// move is on the floor.
fn inside(
    program: &str,
    kind: In,
    d: &Drawing,
    (list, used): (&[Entry], &[bool]),
    w: &Wall,
    what: &str,
) {
    let zero = zero(kind, d);
    let floor = -DEEP + w.leave;
    let mut deepest = f64::INFINITY;
    let mut at = 0;
    let mut text = String::new();
    let mut parts: Vec<(usize, String)> = Vec::new();
    for l in program.lines() {
        let change = l
            .split_whitespace()
            .find_map(|w| w.strip_prefix('T').and_then(|n| n.parse::<usize>().ok()));
        if let Some(n) = change.filter(|_| !l.starts_with('(')) {
            if at != 0 {
                parts.push((at, std::mem::take(&mut text)));
            }
            at = n;
        }
        text.push_str(l);
        text.push('\n');
    }
    parts.push((at, text));
    let numbers: Vec<usize> = parts.iter().map(|p| p.0).collect();
    let cutting: Vec<usize> = (0..list.len()).filter(|i| used[*i]).collect();
    let number = |i: &usize| TOOLS.iter().find(|t| t.0 == list[*i].tool).unwrap().1 as usize;
    let want: Vec<usize> = cutting.iter().map(number).collect();
    assert_eq!(numbers, want, "{what}");
    for (i, (_, text)) in cutting.into_iter().zip(&parts) {
        let leave = w.leave
            + if i + 1 < list.len() || w.pass == "none" {
                w.allowance
            } else {
                0.0
            };
        let need = 0.5 * diameter(list[i].tool) + leave;
        for m in gcode::read(text, |_| 0.0) {
            let low = m.a[2].min(m.b[2]) + zero[2];
            deepest = deepest.min(low);
            assert!(m.b[3].is_nan() || m.b[3] == 0.0, "{what}\n{}", m.text);
            assert!(low.is_nan() || low >= floor - 1e-3, "{what}\n{}", m.text);
            if low.is_nan() || low > -1e-6 {
                continue;
            }
            let l = libm::hypot(m.b[0] - m.a[0], m.b[1] - m.a[1]);
            let n = (l / 0.2).ceil().max(1.0) as usize;
            for k in 0..=n {
                let p = m.at(k as f64 / n as f64);
                let (near, within) = place(d, Point2::new(p[0] + zero[0], p[1] + zero[1]));
                assert!(
                    within && near >= need - 0.011,
                    "{what}\ntool {i} at {p:?}: {near} and not {need}\n{}",
                    m.text
                );
            }
        }
    }
    assert!((deepest - floor).abs() < 1e-3, "{what}\n{deepest}");
}

#[test]
fn three_tools_leave_the_same_as_three_toolpaths() {
    let wall = Wall {
        allowance: 0.3,
        ..Wall::default()
    };
    for kind in [In::Sheet, In::ThreeAxis, In::Indexed] {
        let run = |name: &str, paths: &str| {
            let mut s = project(name, kind, &simple(), paths);
            done(&s.calculate(&Targets::All));
            let r = s.simulate("s1", &SimSettings::default(), &fluut_core::fluut_sim::Quiet);
            r.unwrap()
        };
        let a = run("sim-a", &plan(kind, &three(), &wall));
        let b = run("sim-b", &by_hand(kind, &three(), &wall));
        assert_eq!(a.sim.toolpaths.len(), 3);
        let left = |r: &fluut_core::SimResult| r.sim.stock_final().volumes();
        assert_eq!(left(&a), left(&b));
        assert!(left(&a)[0] < a.sim.stock_initial().volumes()[0] - 5000.0);
        let codes = |r: &fluut_core::SimResult| -> Vec<String> {
            r.diagnostics.iter().map(|d| d.code.clone()).collect()
        };
        assert_eq!(codes(&a), codes(&b));
    }
}

fn code<'a>(r: &'a [JobReport], code: &str) -> Vec<(&'a str, &'a str)> {
    r.iter()
        .flat_map(|r| r.diagnostics.iter().map(move |d| (r, d)))
        .filter(|(_, d)| d.code == code)
        .map(|(r, d)| (r.toolpath.as_str(), d.message.as_str()))
        .collect()
}

#[test]
fn what_no_tool_reaches_is_said_once_for_all_the_tools() {
    let mut s = project(
        "left",
        In::Sheet,
        &simple(),
        &plan(In::Sheet, &three(), &Wall::default()),
    );
    let r = s.calculate(&Targets::All);
    let left = code(&r, "cam.pocket_2d.left");
    assert_eq!(left.len(), 1, "{r:#?}");
    assert_eq!(left[0].0, "t1~3");
    // The four corners of the pocket; those of the island are outside ones.
    assert!(
        left[0].1.contains("in 4 places: the smallest tool, 2 mm"),
        "{left:?}"
    );
    // The large tool does not fit between island and wall at one side. That
    // is no news when the next one does.
    assert_eq!(code(&r, "cam.pocket_2d.region.unreachable"), []);
    // The smallest tool first: the last one still says it for both.
    let list = [Entry::of("t2"), Entry::of("t6")];
    let mut s = project(
        "left-2",
        In::Sheet,
        &simple(),
        &plan(In::Sheet, &list, &Wall::default()),
    );
    let r = s.calculate(&Targets::All);
    let left = code(&r, "cam.pocket_2d.left");
    assert!(left[0].1.contains("the smallest tool, 2 mm"), "{left:?}");
    let order = code(&r, "param.tools.order");
    assert_eq!(order.len(), 1);
    assert_eq!(order[0].0, "t1~2");
    // It is there again when the result comes from the cache.
    let again = s.calculate(&Targets::All);
    assert_eq!(code(&again, "cam.pocket_2d.left").len(), 1);
    assert_eq!(code(&again, "param.tools.order").len(), 1);
}

#[test]
fn a_later_tool_says_what_is_above_a_place_that_only_it_reaches() {
    // A wide pocket, and a slot for the small tool alone.
    let d = vec![rect(0.0, 0.0, 30.0, 30.0), rect(40.0, 0.0, 40.0, 4.0)];
    let list = [Entry::of("t12"), Entry::of("t3")];
    // Another toolpath with the large tool clears down to the start depth.
    let up = path("t9", "Up", In::Sheet, "tool = \"shop#t12\"\n", "", "");
    let up = up.replace("offset = -5.0", "offset = -2.0");
    let low = plan(In::Sheet, &list, &Wall::default()).replace("offset = 0.0", "offset = -2.0");
    let said = |name: &str, paths: &str| -> Vec<String> {
        let r = project(name, In::Sheet, &d, paths).calculate(&Targets::All);
        let c = code(&r, "cam.pocket_2d.start_not_cleared");
        c.iter().map(|x| x.0.to_owned()).collect()
    };
    assert_eq!(said("above-1", &low), ["t1~1", "t1~2"]);
    assert_eq!(said("above-2", &(up + &low)), ["t1~2"]);
}

#[test]
fn a_toolpath_without_a_list_says_nothing_about_corners() {
    let one = path("t1", "P", In::Sheet, "tool = \"shop#t12\"\n", "", "");
    let mut s = project("one", In::Sheet, &simple(), &one);
    let r = s.calculate(&Targets::All);
    done(&r);
    assert_eq!(code(&r, "cam.pocket_2d.left"), []);
}

const TWO: &str = "stock_to_leave = 0.0\n";

/// The plan `t1`, a pocket by hand `t2` that cuts what is left, and the ids
/// that are calculated.
fn with_another(name: &str) -> Session {
    let more = path(
        "t2",
        "After",
        In::Sheet,
        "tool = \"shop#t2\"\n",
        "rest_from = \"previous\"\n",
        TWO,
    );
    let list = [Entry::of("t12"), Entry::of("t6")];
    let p = plan(In::Sheet, &list, &Wall::default()) + &more;
    project(name, In::Sheet, &simple(), &p)
}

fn ids(r: &[JobReport]) -> Vec<&str> {
    r.iter().map(|r| r.toolpath.as_str()).collect()
}

#[test]
fn edits_of_a_plan_reach_all_its_parts() {
    let mut s = with_another("edits");
    let r = s.calculate(&Targets::All);
    done(&r);
    assert_eq!(ids(&r), ["t1~1", "t1~2", "t2"]);
    assert!(!s.is_stale("t1") && !s.is_stale("t1~1"));
    // A plan by its id is its parts, and one part can be named.
    let r = s.calculate(&Targets::Toolpaths(vec!["t1".into()]));
    assert_eq!(ids(&r), ["t1~1", "t1~2"]);
    let r = s.calculate(&Targets::Toolpaths(vec!["t1~2".into()]));
    // It comes with what it needs the stock of.
    assert_eq!(ids(&r), ["t1~1", "t1~2"]);
    let r = s.calculate(&Targets::Toolpaths(vec!["t1~1".into()]));
    assert_eq!(ids(&r), ["t1~1"]);
    // Its time is that of its parts.
    let t = |s: &Session, id: &str| s.time_estimate(id).unwrap();
    assert!((t(&s, "t1") - t(&s, "t1~1") - t(&s, "t1~2")).abs() < 1e-9);

    // Off: no part is in the program, and what comes after is out of date.
    s.apply(Edit::set_toolpath_field("t1", "enabled", Some("false")))
        .unwrap();
    assert!(s.is_stale("t2"));
    let r = s.calculate(&Targets::All);
    assert_eq!(r[0].state, JobState::Skipped);
    assert_eq!(r[1].state, JobState::Skipped);
    let g = post(&mut s, "fluut/linuxcnc").unwrap();
    assert!(!g.contains("Pocket,"), "{g}");
    assert!(g.contains("After"));
    s.undo();
    assert!(!s.is_stale("t1") && !s.is_stale("t2"));

    // Moved behind the other: the parts stay together.
    s.apply(Edit::MoveToolpath {
        id: "t1".into(),
        setup: "s1".into(),
        to: 1,
    })
    .unwrap();
    let r = s.calculate(&Targets::All);
    assert_eq!(ids(&r), ["t2", "t1~1", "t1~2"]);
    s.undo();

    // A copy has the list and its own parts.
    let copy = s.duplicate_toolpath("t1", "Copy").unwrap();
    assert_eq!(copy, "t3");
    let r = s.calculate(&Targets::All);
    assert_eq!(ids(&r), ["t1~1", "t1~2", "t3~1", "t3~2", "t2"]);
    let setup = s.duplicate_setup("s1", "Two").unwrap();
    assert_eq!(s.project.setup(&setup).unwrap().toolpaths.len(), 3);
    assert!(
        s.project.setup(&setup).unwrap().toolpaths[0]
            .tool_list()
            .is_some()
    );
    s.undo();

    // Deleted: its parts go, and the id of a plan is not used again while
    // results of it are there.
    s.apply(Edit::RemoveToolpath("t3".into())).unwrap();
    assert_eq!(ids(&s.calculate(&Targets::All)), ["t1~1", "t1~2", "t2"]);
    let next = s.duplicate_toolpath("t1", "Again").unwrap();
    assert_eq!(next, "t4");
}

#[test]
fn a_child_setup_starts_from_what_the_plan_left() {
    let child = |parent: &str| {
        format!(
            "{parent}\n[[setup]]\nid = \"s2\"\nname = \"Two\"\nbased_on = \"s1\"\n\
             stock = {{ kind = \"from_previous\" }}\n{}",
            path(
                "t9",
                "Rest",
                In::ThreeAxis,
                "tool = \"shop#t2\"\n",
                "rest_from = \"previous\"\n",
                ""
            )
        )
    };
    let list = [Entry::of("t12"), Entry::of("t6")];
    let w = Wall::default();
    let open = |name: &str, p: String| {
        let mut s = project(name, In::ThreeAxis, &simple(), &child(&p));
        done(&s.calculate(&Targets::All));
        s
    };
    let mut a = open("child-a", plan(In::ThreeAxis, &list, &w));
    let b = open("child-b", by_hand(In::ThreeAxis, &list, &w));
    assert_eq!(a.result("t9").unwrap(), b.result("t9").unwrap());
    let one = format!("[{}]", Entry::of("t12").text());
    a.apply(Edit::set_toolpath_field("t1", "passes.tools", Some(&one)))
        .unwrap();
    assert!(a.is_stale("t9"));
}

#[test]
fn a_template_of_a_plan_makes_a_plan() {
    let mut s = with_another("template");
    let text = save_text(&s.project, Source::Toolpath("t1"), "user/plan", "Plan").unwrap();
    s.library
        .add(DefKind::Template, LayerKind::Project, "plan.toml", &text)
        .unwrap();
    let id = s
        .apply_template(
            "user/plan",
            TemplateTarget::Toolpath {
                setup: "s1",
                name: "New",
            },
        )
        .unwrap();
    let (_, tp) = s.project.toolpath(&id).unwrap();
    assert_eq!(tp.tool_list().map(<[_]>::len), Some(2));
    assert_eq!(tp.tool, "");
}

#[test]
fn a_plan_with_an_error_never_gets_into_a_program() {
    for (name, passes, want) in [
        ("empty", "tools = []\n", "param.tools.empty"),
        (
            "value",
            "tools = [{ tool = \"shop#t6\" }]\nstepover = 2.0\n",
            "param.tools.value",
        ),
    ] {
        let p = path("t1", "Pocket", In::Sheet, "", "", passes);
        let mut s = project(name, In::Sheet, &simple(), &p);
        let r = s.calculate(&Targets::All);
        assert_eq!(ids(&r), ["t1"]);
        assert_eq!(r[0].state, JobState::Failed);
        assert_eq!(code(&r, want).len(), 1, "{r:#?}");
        let e = post(&mut s, "fluut/linuxcnc").unwrap_err();
        assert!(e.iter().any(|d| d.severity == Severity::Error));
    }
    // A tool that is not in the library.
    let p = path(
        "t1",
        "Pocket",
        In::Sheet,
        "",
        "",
        "tools = [{ tool = \"shop#t6\" }, { tool = \"shop#gone\" }]\n",
    );
    let mut s = project("gone", In::Sheet, &simple(), &p);
    let r = s.calculate(&Targets::All);
    assert_eq!(ids(&r), ["t1~1", "t1~2"]);
    assert_eq!(r[1].state, JobState::Failed);
    assert!(post(&mut s, "fluut/linuxcnc").is_err());
    // One tool that is too large for its allowance stops the program too.
    let w = Wall {
        allowance: 2.0,
        ..Wall::default()
    };
    let list = [Entry::of("t12"), Entry::of("t2")];
    let mut s = project(
        "allowance",
        In::Sheet,
        &simple(),
        &plan(In::Sheet, &list, &w),
    );
    let r = s.calculate(&Targets::All);
    assert_eq!(code(&r, "param.pocket_2d.wall_allowance.range").len(), 1);
    assert!(post(&mut s, "fluut/linuxcnc").is_err());
}

#[test]
fn a_message_on_a_part_names_the_plan_and_the_tool() {
    let mut s = with_another("names");
    let r = s.calculate(&Targets::All);
    let d = r[1]
        .diagnostics
        .iter()
        .find(|d| d.code == "cam.pocket_2d.left");
    let place = d.unwrap().place(s.divided().project());
    assert_eq!(
        place.as_deref(),
        Some("Setup \"One\", toolpath \"Pocket, 6 mm flat\"")
    );
    let place = d.unwrap().place(&s.project);
    assert_eq!(
        place.as_deref(),
        Some("Setup \"One\", toolpath \"Pocket\", tool \"t6\"")
    );
}

/// Without the pass along the wall its layer stays by the user's wish, and
/// one message says how thick it is. The message about corners is for what
/// stays beside it: the same corners, moved in by the layer.
#[test]
fn a_layer_left_on_the_wall_is_not_in_the_size_of_what_is_left() {
    let left = |name: &str, d: &Drawing, w: &Wall| {
        let list = [Entry::of("t12"), Entry::of("t6")];
        let mut s = project(name, In::Sheet, d, &plan(In::Sheet, &list, w));
        let r = s.calculate(&Targets::All);
        let said = code(&r, "cam.pocket_2d.left").len();
        let size = code(&r, "cam.pocket_2d.left")
            .first()
            .map(|l| l.1.split(' ').next().unwrap().parse::<f64>().unwrap());
        assert_eq!(
            code(&r, "cam.pocket_2d.wall_left").len(),
            usize::from(w.pass == "none")
        );
        assert!(said < 2);
        size
    };
    let none = Wall {
        allowance: 0.5,
        pass: "none",
        ..Wall::default()
    };
    let square = vec![rect(10.0, 10.0, 60.0, 40.0)];
    let plain = left("layer-1", &square, &Wall::default()).unwrap();
    let layer = left("layer-2", &square, &none).unwrap();
    assert!((plain - layer).abs() < 0.05, "{plain} {layer}");
    // Round corners that both tools fit into, also beside the layer.
    let (s, k): (Vec<f64>, Vec<f64>) = (0..90)
        .map(|i| libm::sincos(std::f64::consts::TAU * i as f64 / 90.0))
        .unzip();
    let round = vec![
        (s.iter().zip(&k))
            .map(|(s, k)| [30.0 + 20.0 * k, 30.0 + 20.0 * s])
            .collect(),
    ];
    assert_eq!(left("layer-3", &round, &Wall::default()), None);
    assert_eq!(left("layer-4", &round, &none), None);
}

/// The size in the message about corners against the simulation, which knows
/// nothing of the drawing (D19 §12).
#[test]
fn the_size_of_what_is_left_is_that_of_the_simulation() {
    let shape = vec![[10.0, 10.0], [80.0, 10.0], [65.0, 60.0], [25.0, 60.0]];
    let list = [Entry::of("t12"), Entry::of("t6")];
    let p = plan(In::Sheet, &list, &Wall::default());
    let mut s = project("left-sim", In::Sheet, &vec![shape.clone()], &p);
    let r = s.calculate(&Targets::All);
    let left = code(&r, "cam.pocket_2d.left")[0].1;
    let told: f64 = left.split(' ').next().unwrap().parse().unwrap();
    let settings = SimSettings {
        error: 0.05,
        ..SimSettings::default()
    };
    let r = s.simulate("s1", &settings, &fluut_core::fluut_sim::Quiet);
    let v = r.unwrap().sim.stock_final().volumes();
    let pocket = 0.5 * (70.0 + 40.0) * 50.0;
    let found = v.map(|v| (v - (100.0 * 80.0 * 10.0 - pocket * DEEP)) / DEEP);
    println!("message {told} mm², simulation {found:.2?} mm²");
    assert!(
        found.iter().any(|f| (f - told).abs() < 0.05 * told),
        "{found:?} {told}"
    );
}
