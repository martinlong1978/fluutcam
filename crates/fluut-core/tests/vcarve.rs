// SPDX-License-Identifier: MIT OR Apache-2.0

//! V-carving with tools for its flat areas (#146, D19 §4.5): what the
//! program cuts, measured on its G-code, and that it is the program of the
//! same toolpaths made by hand.

#[path = "audit_program/gcode.rs"]
#[allow(dead_code)]
mod gcode;
#[path = "../../fluut-cam/tests/support/mod.rs"]
#[allow(unused_imports)]
mod support;

use fluut_core::ops::TemplateTarget;
use fluut_core::{JobReport, JobState, PostOptions, Session, SimSettings, Targets};
use fluut_model::edit::Edit;
use fluut_model::library::{DefKind, LayerKind};
use fluut_model::template::{Source, save_text};
use fluut_model::tools::ToolShape;
use fluut_model::{Diagnostic, Severity};
use std::fmt::Write as _;
use std::path::Path;
use support::parts::Rng;

/// Id, number, diameter, stepover, step down.
const MILLS: [(&str, u32, f64, f64, f64); 3] = [
    ("f6", 1, 6.0, 2.4, 3.0),
    ("f3", 2, 3.0, 1.2, 1.5),
    ("f1", 3, 1.0, 0.4, 0.5),
];

/// Id, number, half angle, tip diameter.
const VEES: [(&str, u32, f64, f64); 4] = [
    ("v30", 5, 15.0, 0.1),
    ("v60", 6, 30.0, 0.0),
    ("v90", 7, 45.0, 0.0),
    ("v90t", 8, 45.0, 0.6),
];

fn library() -> String {
    let mut s = String::from("format = \"fluut.tools/1\"\nid = \"shop\"\nname = \"Shop\"\n");
    for (id, n, d, so, sd) in MILLS {
        write!(
            s,
            "[[tool]]\nid = \"{id}\"\nname = \"{d} mm flat\"\nnumber = {n}\nshape = \"flat\"\n\
             diameter = {d:?}\nflute_length = 30\n[[tool.preset]]\nmaterial = \"MDF\"\n\
             rpm = 12000\nfeed = 1500\nplunge = 300\nstepover = {so:?}\nstep_down = {sd:?}\n"
        )
        .unwrap();
    }
    for (id, n, half, tip) in VEES {
        write!(
            s,
            "[[tool]]\nid = \"{id}\"\nname = \"{id} V\"\nnumber = {n}\nshape = \"v\"\n\
             diameter = 12\nhalf_angle_deg = {half:?}\ntip_diameter = {tip:?}\n\
             flute_length = 30\n[[tool.preset]]\nmaterial = \"MDF\"\nrpm = 16000\nfeed = 1200\n\
             plunge = 500\n"
        )
        .unwrap();
    }
    s + "[[tool]]\nid = \"round\"\nname = \"Round V\"\nnumber = 9\nshape = \"v\"\ndiameter = 12\n\
         half_angle_deg = 45\ncorner_radius = 0.5\nflute_length = 30\n[[tool.preset]]\n\
         material = \"MDF\"\nrpm = 16000\nfeed = 1200\nplunge = 500\n"
}

/// Which Setup the carving is in.
#[derive(Copy, Clone, PartialEq, Debug)]
enum In {
    Sheet,
    ThreeAxis,
    Indexed,
}

/// Closed curves; one inside another is an island.
type Drawing = Vec<Vec<[f64; 2]>>;

fn dxf(shapes: &Drawing, border: &Drawing, open: &Drawing) -> String {
    let mut s = String::from("0\nSECTION\n2\nENTITIES\n");
    for (layer, closed, d) in [("P", 1, shapes), ("B", 1, border), ("O", 0, open)] {
        for l in d {
            write!(
                s,
                "0\nLWPOLYLINE\n8\n{layer}\n90\n{}\n70\n{closed}\n",
                l.len()
            )
            .unwrap();
            for p in l {
                write!(s, "10\n{:?}\n20\n{:?}\n", p[0], p[1]).unwrap();
            }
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

/// The drawing of a project: shapes, a border round them and open lines.
#[derive(Clone, Default, Debug)]
struct Art {
    shapes: Drawing,
    border: Drawing,
    open: Drawing,
}

impl Art {
    fn of(shapes: Drawing) -> Art {
        Art {
            shapes,
            ..Art::default()
        }
    }
}

/// A project with `paths` on a Setup of this kind, on stock that is 10 mm
/// thick.
fn project(name: &str, kind: In, art: &Art, paths: &str) -> Session {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("v-carve-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    std::fs::write(dir.join("tools/shop.toml"), library()).unwrap();
    let text = dxf(&art.shapes, &art.border, &art.open);
    std::fs::write(dir.join("d.dxf"), text).unwrap();
    let mut artwork = String::new();
    let mut placed = String::new();
    for (id, layer, d) in [
        ("a1", "P", &art.shapes),
        ("a2", "B", &art.border),
        ("a3", "O", &art.open),
    ] {
        if d.is_empty() {
            continue;
        }
        let at = low(d);
        write!(
            artwork,
            "[[artwork]]\nid = \"{id}\"\nname = \"{layer}\"\nkind = \"file\"\nsource = \"g1\"\n\
             layers = [\"{layer}\"]\n"
        )
        .unwrap();
        write!(
            placed,
            "[[setup.artwork]]\nartwork = \"{id}\"\nanchor = \"front_left\"\nat = [{:?}, {:?}]\n",
            at[0], at[1]
        )
        .unwrap();
    }
    let (machine, artwork, setup) = match kind {
        In::Sheet => (
            "3axis",
            artwork,
            format!(
                "kind = \"sheet\"\nsheet = {{ width = 100, length = 80, thickness = 10 }}\n\
                 zero = {{ method = \"sheet\", at = \"front_left\", z = \"top\" }}\n{placed}"
            ),
        ),
        In::ThreeAxis => (
            "3axis",
            String::new(),
            "kind = \"three_axis\"\nstock = { kind = \"block\", margin = [5, 5, 10] }\n".into(),
        ),
        In::Indexed => (
            "4axis",
            String::new(),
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

fn toolpath(ty: &str, id: &str, kind: In, what: [&str; 4], heights: &str, passes: &str) -> String {
    let [name, tool, drive, geometry] = what;
    let drive = match kind {
        In::Sheet => drive,
        _ => "drive_curves = [{ body = \"b-g1.1\" }]",
    };
    format!(
        "\n[[setup.toolpath]]\nid = \"{id}\"\nname = \"{name}\"\ntype = \"{ty}\"\n\
         tool = \"shop#{tool}\"\n[setup.toolpath.geometry]\n{drive}\n{geometry}\
         [setup.toolpath.heights]\n{heights}[setup.toolpath.passes]\n{passes}"
    )
}

const SHAPES: &str = "drive_curves = [{ artwork = \"a1\" }]";

/// A V-carving with its tools.
#[derive(Clone, Debug)]
struct Carve {
    vee: &'static str,
    deep: f64,
    flat: Vec<&'static str>,
    /// More of its `passes`, which are about the V tool alone.
    more: String,
    /// Below the surface, on a Sheet.
    start: f64,
    border: &'static str,
}

impl Carve {
    fn new(vee: &'static str, deep: f64, flat: &[&'static str]) -> Carve {
        Carve {
            vee,
            deep,
            flat: flat.to_vec(),
            more: String::new(),
            start: 0.0,
            border: "",
        }
    }

    fn vee(&self) -> (f64, f64) {
        let v = VEES.iter().find(|v| v.0 == self.vee).unwrap();
        (libm::tan(v.2.to_radians()), 0.5 * v.3)
    }

    fn at(&self, kind: In, key: &str, below: f64) -> String {
        let r = match kind {
            In::Sheet => "stock_top",
            _ => "selection",
        };
        format!("{key} = {{ ref = \"{r}\", offset = {:?} }}\n", -below)
    }

    fn plan(&self, kind: In) -> String {
        let l: Vec<String> = (self.flat.iter())
            .map(|t| format!("{{ tool = \"shop#{t}\" }}"))
            .collect();
        toolpath(
            "engrave",
            "t1",
            kind,
            ["Sign", self.vee, SHAPES, self.border],
            &self.at(kind, "top", self.start),
            &format!(
                "max_depth = {:?}\nflat_tools = [{}]\n{}",
                self.deep,
                l.join(", "),
                self.more
            ),
        )
    }

    /// The same with one toolpath for each tool, as a user makes them. A
    /// pocket has no border: `pocket` is what it picks in the place of that.
    fn by_hand(&self, kind: In, pocket: &str) -> String {
        let mut s = String::new();
        let rest = |i: usize| match i {
            0 => "",
            _ => "rest_from = \"previous\"\n",
        };
        for (i, t) in self.flat.iter().enumerate() {
            let d = MILLS.iter().find(|m| m.0 == *t).unwrap().2;
            let h =
                self.at(kind, "top", self.start) + &self.at(kind, "bottom", self.start + self.deep);
            s += &toolpath(
                "pocket_2d",
                &format!("h{i}"),
                kind,
                [&format!("Sign, {d} mm flat"), t, pocket, rest(i)],
                &h,
                &format!(
                    "stock_to_leave = {:?}\nstock_to_leave_axial = 0\n{}",
                    self.deep * self.vee().0,
                    if self.more.contains("arcs") {
                        "output_arcs = false\n"
                    } else {
                        ""
                    }
                ),
            );
        }
        let g = format!("{}{}", self.border, rest(self.flat.len()));
        s + &toolpath(
            "engrave",
            "h9",
            kind,
            [&format!("Sign, {} V", self.vee), self.vee, SHAPES, &g],
            &self.at(kind, "top", self.start),
            &format!("max_depth = {:?}\n{}", self.deep, self.more),
        )
    }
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

fn ids(r: &[JobReport]) -> Vec<&str> {
    r.iter().map(|r| r.toolpath.as_str()).collect()
}

fn codes(r: &[JobReport]) -> Vec<(&str, &str)> {
    r.iter()
        .flat_map(|r| {
            let d = r.diagnostics.iter();
            d.map(|d| (r.toolpath.as_str(), d.code.as_str()))
        })
        .collect()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The letters "AT", `k` times as large, with the corner at `at`.
fn letters(at: [f64; 2], k: f64) -> Drawing {
    let l: [&[[f64; 2]]; 3] = [
        &[
            [0.0, 0.0],
            [4.0, 0.0],
            [5.6, 5.0],
            [12.4, 5.0],
            [14.0, 0.0],
            [18.0, 0.0],
            [11.0, 22.0],
            [7.0, 22.0],
        ],
        &[[6.8, 8.5], [11.2, 8.5], [9.0, 15.5]],
        &[
            [27.0, 0.0],
            [31.5, 0.0],
            [31.5, 18.0],
            [39.0, 18.0],
            [39.0, 22.0],
            [19.5, 22.0],
            [19.5, 18.0],
            [27.0, 18.0],
        ],
    ];
    let put = |p: &[f64; 2]| [r2(at[0] + k * p[0]), r2(at[1] + k * p[1])];
    l.iter().map(|l| l.iter().map(put).collect()).collect()
}

/// One or two shapes beside each other, some with an island.
fn random_drawing(rng: &mut Rng) -> Drawing {
    let n = 1 + rng.pick(2);
    let w = 80.0 / n as f64;
    let mut d = Drawing::new();
    for i in 0..n {
        let c = [10.0 + w * (i as f64 + 0.5), 40.0];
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
        let most = rng.at(4.0, 0.3 * w + 4.0);
        let k = 4 + rng.pick(5);
        d.push(ring(rng, 0.6 * most, most, k));
        if most > 9.0 && rng.chance(0.6) {
            let k = 3 + rng.pick(3);
            d.push(ring(rng, 1.0, 0.22 * most, k));
        }
    }
    d
}

/// The distance to the nearest curve, and whether the point is inside an odd
/// number of them.
fn place(d: &Drawing, q: [f64; 2]) -> (f64, bool) {
    let (mut near, mut odd) = (f64::INFINITY, false);
    for l in d {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let p = [q[0] - a[0], q[1] - a[1]];
            let t = ((p[0] * e[0] + p[1] * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
            near = near.min(libm::hypot(p[0] - t * e[0], p[1] - t * e[1]));
            if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + p[1] / e[1] * e[0] {
                odd = !odd;
            }
        }
    }
    (near, odd)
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

/// A straight move of the tip, in the drawing.
type Line = [[f64; 3]; 2];

/// The moves of each tool of `program` by its number, in the order of the
/// program.
fn tools_of(program: &str, zero: [f64; 3]) -> Vec<(u32, Vec<Line>)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    for l in program.lines() {
        let change = l
            .split_whitespace()
            .find_map(|w| w.strip_prefix('T').and_then(|n| n.parse::<u32>().ok()));
        if let Some(n) = change.filter(|_| !l.starts_with('(')) {
            out.push((n, String::new()));
        }
        if let Some((_, t)) = out.last_mut() {
            t.push_str(l);
            t.push('\n');
        }
    }
    let lines = |text: &str| -> Vec<Line> {
        let put = |p: [f64; 4]| -> [f64; 3] { std::array::from_fn(|k| p[k] + zero[k]) };
        (gcode::read(text, |_| 0.0).into_iter())
            .map(|m| [put(m.a), put(m.b)])
            .filter(|[a, b]| !(a[2].is_nan() || a[0].is_nan() || a[2].min(b[2]) > 1.0))
            .collect()
    };
    out.iter().map(|(n, t)| (*n, lines(t))).collect()
}

/// How low a tool cuts at `q`: a flat end of radius `rt`, and above it a cone
/// that is `tan` wider for each mm.
fn cut_at(tips: &[Line], q: [f64; 2], rt: f64, tan: f64, most: f64) -> f64 {
    let mut low = most;
    for [a, b] in tips {
        let far = |t: f64| {
            let p = [
                a[0] + t * (b[0] - a[0]) - q[0],
                a[1] + t * (b[1] - a[1]) - q[1],
            ];
            libm::hypot(p[0], p[1])
        };
        let half = 0.5 * libm::hypot(a[0] - b[0], a[1] - b[1]);
        if a[2].min(b[2]) + (far(0.5) - half - rt).max(0.0) / tan >= low {
            continue;
        }
        let at = |t: f64| a[2] + t * (b[2] - a[2]) + (far(t) - rt).max(0.0) / tan;
        // Convex along a straight move.
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..50 {
            let (l, h) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if at(l) < at(h) { hi = h } else { lo = l }
        }
        low = low.min(at(0.5 * (lo + hi))).min(at(0.0)).min(at(1.0));
    }
    low
}

/// What was measured on programs, to be printed.
#[derive(Default, Debug)]
struct Measured {
    /// The most that was cut outside of the shapes or past a wall, seen from
    /// above, mm.
    past: f64,
    /// The most below the floor, mm.
    below: f64,
    /// The least room between an end mill and the wall at any height, mm:
    /// less than 0 would be a cut into it.
    room: f64,
    /// The highest that is left on the floor, mm.
    ridge: f64,
    points: usize,
}

/// Measures the carving of `d` that a program makes, and asserts it.
fn measure(
    program: &str,
    kind: In,
    d: &Drawing,
    c: &Carve,
    what: &str,
    m: &mut Measured,
) -> Vec<u32> {
    let (tan, rt) = c.vee();
    let number = VEES.iter().find(|v| v.0 == c.vee).unwrap().1;
    let tools = tools_of(program, zero(kind, d));
    let radius = |n: u32| 0.5 * MILLS.iter().find(|t| t.1 == n).unwrap().2;
    let mut deepest: Vec<f64> = Vec::new();
    for (n, lines) in &tools {
        let z = lines.iter().flatten().map(|p| p[2]);
        let z = z.fold(f64::INFINITY, f64::min);
        assert!(z >= -c.deep - 1e-3, "{what}\ntool {n}: {z}");
        m.below = m.below.max(-c.deep - z);
        deepest.push(z);
        if *n == number {
            continue;
        }
        // One floor for all the tools.
        assert!((z + c.deep).abs() < 1e-3, "{what}\ntool {n}: {z}");
        for [a, b] in lines {
            let k = (libm::hypot(b[0] - a[0], b[1] - a[1]) / 0.2)
                .ceil()
                .max(1.0) as usize;
            for i in 0..=k {
                let t = i as f64 / k as f64;
                let p: [f64; 3] = std::array::from_fn(|j| a[j] + t * (b[j] - a[j]));
                if p[2] > -1e-6 {
                    continue;
                }
                let (near, inside) = place(d, [p[0], p[1]]);
                // The wall is nearer to the edge higher up; an end mill is as
                // wide there.
                let free = near - radius(*n);
                assert!(inside, "{what}\ntool {n} at {p:?}");
                let room = free - c.deep * tan;
                assert!(room >= -0.012, "{what}\ntool {n} at {p:?}: {room}");
                for up in 0..=4 {
                    let z = p[2] + (0.0 - p[2]) * f64::from(up) / 4.0;
                    assert!(free >= -z * tan - 0.012, "{what}\ntool {n} at {p:?}, {z}");
                }
                m.room = m.room.min(room);
            }
        }
    }
    // The surface that all of them leave, on points all over.
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in d.iter().flatten() {
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let lo = low(d);
    let mut points: Vec<[f64; 2]> = Vec::new();
    for i in 0..=40 {
        for j in 0..=40 {
            let at = |k: usize, i: i32| lo[k] - 1.0 + (hi[k] - lo[k] + 2.0) * f64::from(i) / 40.0;
            points.push([at(0, i), at(1, j)]);
        }
    }
    for l in d {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let len = libm::hypot(e[0], e[1]);
            for t in [0.02, 0.3, 0.5, 0.98] {
                for off in [-0.5, -0.03, 0.03, 0.4] {
                    points.push([
                        a[0] + t * e[0] - off * e[1] / len,
                        a[1] + t * e[1] + off * e[0] / len,
                    ]);
                }
            }
        }
    }
    let slack = 0.012 / tan + 0.003;
    for q in points {
        let (near, inside) = place(d, q);
        let mut z: f64 = 0.0;
        for (n, lines) in &tools {
            z = if *n == number {
                cut_at(lines, q, rt, tan, z)
            } else {
                // Upright walls.
                cut_at(lines, q, radius(*n) - 1e-3, 1e-9, z)
            };
        }
        let wall = if inside {
            -(near / tan).min(c.deep)
        } else {
            0.0
        };
        m.points += 1;
        m.past = m.past.max((wall - z) * tan);
        assert!(z >= wall - slack, "{what}\n{q:?}, {near}: {z}, not {wall}");
        if inside && near >= c.deep * tan + rt + 0.01 {
            m.ridge = m.ridge.max(z + c.deep);
            assert!(
                z <= -c.deep + 0.23,
                "{what}\n{q:?}, {near}: {z} on the floor"
            );
        } else if inside && rt == 0.0 {
            assert!(z <= wall + slack, "{what}\n{q:?}, {near}: {z}, not {wall}");
        }
    }
    tools.iter().map(|t| t.0).collect()
}

const POSTS: [&str; 5] = [
    "fluut/linuxcnc",
    "fluut/grbl",
    "fluut/gcode",
    "fluut/mach3",
    "fluut/centroid",
];

fn post_of(kind: In, p: &'static str) -> Option<&'static str> {
    Some(match (kind, p) {
        (In::Indexed, "fluut/linuxcnc") => "fluut/linuxcnc-4x",
        (In::Indexed, "fluut/gcode") => "fluut/grblhal-4x",
        (In::Indexed, "fluut/centroid") => "fluut/centroid-4x",
        (In::Indexed, _) => return None,
        (_, p) => p,
    })
}

#[test]
fn a_v_carving_gives_the_program_of_the_toolpaths_made_by_hand() {
    let cases = std::env::var("PLAN_CASES").map_or(18, |v| v.parse().unwrap());
    let mut m = Measured {
        room: f64::INFINITY,
        ..Measured::default()
    };
    let (mut several, mut posted, mut kinds) = (0, 0, [0; 3]);
    for case in 0..cases {
        let mut rng = Rng::new(1460 + case);
        let kind = [In::Sheet, In::ThreeAxis, In::Indexed][case as usize % 3];
        let d = if case % 6 < 2 {
            letters([10.0, 10.0], rng.of(&[1.0, 1.8]))
        } else {
            random_drawing(&mut rng)
        };
        let vee = rng.of(&["v30", "v60", "v90", "v90t"]);
        let flat: Vec<&str> = (["f6", "f3", "f1"].into_iter())
            .filter(|_| rng.chance(0.6))
            .collect();
        let flat = if flat.is_empty() { vec!["f3"] } else { flat };
        let mut c = Carve::new(vee, r2(rng.at(0.4, 2.5)), &flat);
        if rng.chance(0.4) {
            c.more += "step_down = 0.8\n";
        }
        if rng.chance(0.3) {
            c.more += "output_arcs = false\n";
        }
        let what = format!("case {case} {kind:?} {c:?}\n{d:?}");
        let art = Art::of(d.clone());
        let mut a = project(&format!("a{case}"), kind, &art, &c.plan(kind));
        let mut b = project(&format!("b{case}"), kind, &art, &c.by_hand(kind, SHAPES));
        let (ra, rb) = (a.calculate(&Targets::All), b.calculate(&Targets::All));
        assert_eq!(ra.len(), flat.len() + 1, "{what}");
        for (x, y) in ra.iter().zip(&rb) {
            assert_eq!(x.state, y.state, "{what}\n{x:#?}\n{y:#?}");
        }
        done(&ra);
        for p in POSTS.into_iter().filter_map(|p| post_of(kind, p)) {
            let (x, y) = match (post(&mut a, p), post(&mut b, p)) {
                (Ok(x), Ok(y)) => (x, y),
                // A control without tool changes: both ways.
                (Err(x), Err(y)) if !p.contains("linuxcnc") => {
                    let codes = |d: &[Diagnostic]| -> Vec<String> {
                        d.iter().map(|d| d.code.clone()).collect()
                    };
                    assert_eq!(codes(&x), codes(&y), "{what}");
                    continue;
                }
                (x, y) => panic!("{what}\n{p}\n{x:?}\n{y:?}"),
            };
            posted += 1;
            let same = x.lines().zip(y.lines()).find(|(x, y)| x != y);
            assert!(x == y, "{what}\n{p}\n{same:?}");
            if p.starts_with("fluut/linuxcnc") {
                let used = measure(&x, kind, &d, &c, &what, &mut m);
                // The V tool comes last, whatever the others found to do.
                let number = VEES.iter().find(|v| v.0 == vee).unwrap().1;
                assert_eq!(used.last(), Some(&number), "{what}");
                several += usize::from(used.len() > 1);
                kinds[kind as usize] += 1;
            }
        }
    }
    println!("{m:.4?}");
    assert!(several as u64 > cases / 3, "{several}");
    assert!(posted > 2 * cases, "{posted}");
    assert!(kinds.iter().all(|n| *n > 2), "{kinds:?}");
}

#[test]
fn raised_letters_have_a_flat_ground() {
    let shapes = letters([20.0, 20.0], 1.2);
    let frame = rect(10.0, 10.0, 75.0, 55.0);
    let both: Drawing = std::iter::once(frame.clone())
        .chain(shapes.clone())
        .collect();
    let art = Art {
        shapes,
        border: vec![frame],
        open: Vec::new(),
    };
    let mut c = Carve::new("v60", 1.5, &["f6", "f1"]);
    c.border = "border = { curves = [{ artwork = \"a2\" }] }\n";
    let what = "raised";
    let mut a = project("raised-a", In::Sheet, &art, &c.plan(In::Sheet));
    let hand = "drive_curves = [{ artwork = \"a2\" }, { artwork = \"a1\" }]";
    let mut b = project("raised-b", In::Sheet, &art, &c.by_hand(In::Sheet, hand));
    done(&a.calculate(&Targets::All));
    done(&b.calculate(&Targets::All));
    let x = post(&mut a, "fluut/linuxcnc").unwrap();
    assert_eq!(x, post(&mut b, "fluut/linuxcnc").unwrap());
    let mut m = Measured {
        room: f64::INFINITY,
        ..Measured::default()
    };
    let used = measure(&x, In::Sheet, &both, &c, what, &mut m);
    assert_eq!(used, [1, 3, 6]);
    println!("{m:.4?}");
}

/// A flat area that is too small for the clearing tool: the V tool still
/// clears it, and the program has no tool change for nothing.
#[test]
fn the_v_tool_clears_what_is_too_narrow_for_the_others() {
    let d = vec![rect(10.0, 10.0, 60.0, 8.0)];
    let c = Carve::new("v90", 2.0, &["f6"]);
    let art = Art::of(d.clone());
    let mut s = project("narrow", In::Sheet, &art, &c.plan(In::Sheet));
    let r = s.calculate(&Targets::All);
    done(&r);
    assert_eq!(ids(&r), ["t1~1", "t1~2"]);
    assert_eq!(codes(&r), []);
    let g = post(&mut s, "fluut/linuxcnc").unwrap();
    let mut m = Measured::default();
    assert_eq!(measure(&g, In::Sheet, &d, &c, "narrow", &mut m), [7]);
    // Unless it is told not to: then a message says where it stays.
    s.apply(Edit::set_toolpath_field(
        "t1",
        "passes.clear_flat",
        Some("false"),
    ))
    .unwrap();
    let r = s.calculate(&Targets::All);
    assert_eq!(codes(&r), [("t1~2", "cam.engrave.flat_area")]);
    assert!(!r[1].diagnostics[0].marks.places.is_empty());
    // What the end mill clears is no news, but it is round in the corners.
    let wide = Art::of(vec![rect(10.0, 10.0, 60.0, 40.0)]);
    let mut c = c;
    c.more = "clear_flat = false\n".into();
    let mut s = project("wide", In::Sheet, &wide, &c.plan(In::Sheet));
    let r = s.calculate(&Targets::All);
    done(&r);
    assert_eq!(codes(&r), [("t1~2", "cam.engrave.flat_area")]);
    let at = &r[1].diagnostics[0].marks.places;
    assert_eq!(at.len(), 4, "{at:?}");
    for p in at {
        let far = [
            (p[0] - 12.0).min(68.0 - p[0]),
            (p[1] - 12.0).min(48.0 - p[1]),
        ];
        assert!(far.iter().all(|f| *f > -1e-9 && *f < 1.5), "{at:?}");
        assert!((p[2] + 2.0).abs() < 1e-9);
    }
}

/// A clearing tool that fits nowhere leaves nothing in any program: no tool
/// change, no stop to change it by hand and no word about it, wherever it
/// stands in the list. The program is that without the tool.
#[test]
fn a_tool_that_fits_nowhere_is_not_in_the_program() {
    // The floor is 4 mm wide: 3 mm fits and 6 mm does not.
    let d = vec![rect(10.0, 10.0, 60.0, 8.0)];
    let art = Art::of(d);
    let program = |name: &str, flat: &[&'static str], p: &str| {
        let c = Carve::new("v90", 2.0, flat);
        let mut s = project(name, In::Sheet, &art, &c.plan(In::Sheet));
        done(&s.calculate(&Targets::All));
        post(&mut s, p).map_err(|d| -> Vec<String> { d.into_iter().map(|d| d.code).collect() })
    };
    let mut written = 0;
    for p in POSTS {
        for (flat, without) in [
            (vec!["f6"], vec![]),
            (vec!["f6", "f3"], vec!["f3"]),
            (vec!["f3", "f6"], vec!["f3"]),
        ] {
            let a = program("nowhere-a", &flat, p);
            let b = program("nowhere-b", &without, p);
            match (a, b) {
                (Ok(a), Ok(b)) => {
                    // The names of the toolpaths differ by the plan alone.
                    let plain = |g: &str| -> Vec<String> {
                        let l = g.lines().filter(|l| !l.contains("Sign"));
                        l.map(str::to_owned).collect()
                    };
                    assert_eq!(plain(&a), plain(&b), "{p} {flat:?}");
                    assert!(!a.contains("6 mm flat"), "{p} {flat:?}");
                    let t: Vec<u32> = tools_of(&a, [0.0; 3]).iter().map(|t| t.0).collect();
                    assert!(!t.contains(&1), "{p} {flat:?}: {t:?}");
                    written += 1;
                }
                (a, b) => assert_eq!(a, b, "{p} {flat:?}"),
            }
        }
    }
    assert!(written >= 10, "{written}");
}

/// What the simulation leaves is the same as after the toolpaths by hand, and
/// nothing is hit.
#[test]
fn the_simulation_agrees() {
    let art = Art::of(letters([10.0, 10.0], 1.8));
    let c = Carve::new("v60", 2.0, &["f3", "f1"]);
    let run = |name: &str, paths: &str| {
        let mut s = project(name, In::Sheet, &art, paths);
        done(&s.calculate(&Targets::All));
        let r = s.simulate("s1", &SimSettings::default(), &fluut_core::fluut_sim::Quiet);
        r.unwrap()
    };
    let a = run("sim-a", &c.plan(In::Sheet));
    let b = run("sim-b", &c.by_hand(In::Sheet, SHAPES));
    assert_eq!(a.sim.toolpaths.len(), 3);
    let left = |r: &fluut_core::SimResult| r.sim.stock_final().volumes();
    assert_eq!(left(&a), left(&b));
    assert!(left(&a)[0] < a.sim.stock_initial().volumes()[0] - 100.0);
    let wrong: Vec<&Diagnostic> = a.diagnostics.iter().filter(|d| d.is_error()).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Nothing of a carving gets into a program when its V tool is refused, or
/// when there is none.
#[test]
fn a_refused_v_tool_stops_the_other_tools_too() {
    let art = Art::of(vec![rect(10.0, 10.0, 60.0, 40.0)]);
    for (name, from, to, want) in [
        ("tip", "shop#v90", "shop#round", "param.engrave.tip_shape"),
        ("gone", "shop#v90", "shop#gone", "param.tool.missing"),
        (
            "flat-end",
            "shop#v90",
            "shop#f6",
            "param.engrave.tool_shape",
        ),
        (
            "cone",
            "max_depth = 2.0",
            "max_depth = 6.5",
            "param.engrave.max_depth.cone",
        ),
        (
            "zero",
            "max_depth = 2.0",
            "max_depth = 0",
            "param.engrave.max_depth.range",
        ),
    ] {
        let p = Carve::new("v90", 2.0, &["f6"]).plan(In::Sheet);
        assert!(p.contains(from));
        let mut s = project(name, In::Sheet, &art, &p.replace(from, to));
        let r = s.calculate(&Targets::All);
        for r in &r {
            assert_eq!(r.state, JobState::Failed, "{name}: {r:#?}");
        }
        assert!(
            codes(&r).iter().any(|c| c.1 == want),
            "{name}: {:?}",
            codes(&r)
        );
        let e = post(&mut s, "fluut/linuxcnc").unwrap_err();
        assert!(e.iter().any(|d| d.severity == Severity::Error));
    }
}

/// Lines have no flat areas: the other tools are not used, and that is told.
#[test]
fn lines_need_no_other_tools() {
    let art = Art {
        shapes: vec![rect(10.0, 10.0, 60.0, 40.0)],
        border: Vec::new(),
        open: vec![vec![[5.0, 5.0], [75.0, 5.0]]],
    };
    let mut c = Carve::new("v90", 2.0, &["f6"]);
    c.more = "lines = \"all\"\nline_depth = 0.5\n".into();
    let mut s = project("lines", In::Sheet, &art, &c.plan(In::Sheet));
    let r = s.calculate(&Targets::All);
    done(&r);
    assert_eq!(ids(&r), ["t1~1"]);
    assert_eq!(codes(&r), [("t1~1", "param.engrave.lines.unused")]);
    let g = post(&mut s, "fluut/linuxcnc").unwrap();
    let t = tools_of(&g, [0.0; 3]);
    assert_eq!(t.iter().map(|t| t.0).collect::<Vec<_>>(), [7]);
    let z = t[0].1.iter().flatten().map(|p| p[2]);
    assert_eq!(z.fold(f64::INFINITY, f64::min), -0.5);
    // A shape and a line together: only the shape has a floor.
    let both = SHAPES.replace("}]", "}, { artwork = \"a3\" }]");
    c.more = "line_depth = 0.5\n".into();
    let p = c.plan(In::Sheet).replace(SHAPES, &both);
    let mut s = project("both", In::Sheet, &art, &p);
    let r = s.calculate(&Targets::All);
    done(&r);
    assert_eq!(codes(&r), []);
    let g = post(&mut s, "fluut/linuxcnc").unwrap();
    let t = tools_of(&g, [0.0; 3]);
    assert_eq!(t.iter().map(|t| t.0).collect::<Vec<_>>(), [1, 7]);
    let on = |l: &&Line| l.iter().all(|p| (p[1] - 5.0).abs() < 1e-9 && p[2] <= 0.0);
    assert!(t[0].1.iter().filter(on).count() == 0);
    let line: Vec<&Line> = t[1].1.iter().filter(on).collect();
    assert!(!line.is_empty());
    assert!(line.iter().all(|l| l.iter().all(|p| p[2] >= -0.5)));
}

/// The start depth moves the whole carving down, and each tool that goes
/// through material above it says so.
#[test]
fn a_start_depth_is_that_of_all_the_tools() {
    let d = vec![rect(20.0, 20.0, 50.0, 40.0)];
    let art = Art::of(d.clone());
    let mut c = Carve::new("v60", 1.0, &["f6"]);
    c.start = 2.0;
    let mut s = project("start", In::Sheet, &art, &c.plan(In::Sheet));
    let r = s.calculate(&Targets::All);
    done(&r);
    let code = "cam.engrave.start_not_cleared";
    assert_eq!(codes(&r), [("t1~1", code), ("t1~2", code)]);
    let g = post(&mut s, "fluut/linuxcnc").unwrap();
    for (_, lines) in tools_of(&g, [0.0; 3]) {
        let z = lines.iter().flatten().map(|p| p[2]);
        assert_eq!(z.fold(f64::INFINITY, f64::min), -3.0);
    }
    // A larger pocket before it, also in its corners: nothing to say.
    let up = toolpath(
        "pocket_2d",
        "t0",
        In::Sheet,
        ["Up", "f6", SHAPES, ""],
        "bottom = { ref = \"stock_top\", offset = -2 }\n",
        "stock_to_leave = -1.8\nstock_to_leave_axial = 0\n",
    );
    let mut s = project("start-2", In::Sheet, &art, &(up + &c.plan(In::Sheet)));
    let r = s.calculate(&Targets::All);
    done(&r);
    let larger = ("t0", "param.passes.stock_to_leave.negative");
    assert_eq!(codes(&r), [larger]);
}

/// Edits, copies and templates keep the V tool and its list.
#[test]
fn a_carving_with_its_tools_is_copied_and_saved_as_a_template() {
    let art = Art::of(vec![rect(10.0, 10.0, 60.0, 40.0)]);
    let c = Carve::new("v90", 2.0, &["f6", "f3"]);
    let mut s = project("copies", In::Sheet, &art, &c.plan(In::Sheet));
    let r = s.calculate(&Targets::All);
    assert_eq!(ids(&r), ["t1~1", "t1~2", "t1~3"]);
    let r = s.calculate(&Targets::Toolpaths(vec!["t1".into()]));
    assert_eq!(ids(&r), ["t1~1", "t1~2", "t1~3"]);
    assert!(!s.is_stale("t1"));
    let copy = s.duplicate_toolpath("t1", "Copy").unwrap();
    let text = save_text(&s.project, Source::Toolpath("t1"), "user/sign", "Sign").unwrap();
    s.library
        .add(DefKind::Template, LayerKind::Project, "sign.toml", &text)
        .unwrap();
    let new = s
        .apply_template(
            "user/sign",
            TemplateTarget::Toolpath {
                setup: "s1",
                name: "New",
            },
        )
        .unwrap();
    for id in [copy, new] {
        let (_, tp) = s.project.toolpath(&id).unwrap();
        // A template leaves the choice of the V tool to who applies it.
        assert_eq!(s.tools.get(&tp.tool).unwrap().shape, ToolShape::V);
        assert_eq!(tp.tool_list().map(<[_]>::len), Some(2));
    }
    // A message on a part names the tool of that part.
    for (part, tool) in [("t1~1", "f6"), ("t1~2", "f3"), ("t1~3", "v90")] {
        let d = Diagnostic::warning("a.b", "m").on(part);
        let want = format!("Setup \"One\", toolpath \"Sign\", tool \"{tool}\"");
        assert_eq!(d.place(&s.project), Some(want));
    }
}

/// The parts have all settings of the toolpath that are not about one tool.
#[test]
fn the_clearing_tools_have_the_settings_of_the_toolpath() {
    let art = Art::of(vec![rect(10.0, 10.0, 60.0, 40.0)]);
    let c = Carve::new("v90", 2.0, &["f6"]);
    let mut s = project("settings", In::Sheet, &art, &c.plan(In::Sheet));
    for (k, v) in [
        ("heights.clearance", "{ ref = \"stock_top\", offset = 22 }"),
        ("heights.retract", "{ ref = \"stock_top\", offset = 7 }"),
        ("passes.machining_tolerance", "0.02"),
        ("passes.output_arcs", "false"),
        ("linking.safety_distance", "1.5"),
        ("tool_params.coolant", "\"mist\""),
        ("tool_params.feed", "{ cut = 111 }"),
        ("tool_params.spindle_rpm", "9999"),
        ("passes.step_down", "0.3"),
        ("passes.stepover", "0.7"),
    ] {
        s.apply(Edit::set_toolpath_field("t1", k, Some(v))).unwrap();
    }
    let d = s.divided();
    let parts = d.parts_of("t1");
    let (mill, v) = (parts[0], parts[1]);
    for k in [
        "heights.clearance",
        "heights.retract",
        "passes.machining_tolerance",
        "passes.output_arcs",
        "linking.safety_distance",
        "tool_params.coolant",
    ] {
        assert!(mill.params.is_set(k), "{k}");
        assert_eq!(mill.params.get(k), v.params.get(k), "{k}");
    }
    for k in [
        "tool_params.feed",
        "tool_params.spindle_rpm",
        "passes.step_down",
        "passes.stepover",
    ] {
        assert!(!mill.params.is_set(k), "{k}");
        assert!(v.params.is_set(k), "{k}");
    }
}
