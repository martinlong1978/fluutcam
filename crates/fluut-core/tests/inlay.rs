// SPDX-License-Identifier: MIT OR Apache-2.0

//! V inlays (#147, D19 §4.6): the two halves that the programs cut, put
//! together from the G-code alone.
//!
//! **The measure** knows nothing of the calculation. It takes the drawing as
//! it was written, works out by itself where it lies on each Sheet, and looks
//! how deep the tools of a program go at a point of the pocket and at the
//! same point of the plug, which lies turned over in it. The face of the plug
//! is `pocket_depth − glue_gap` below the surface of the pocket sheet.

#[path = "audit_program/gcode.rs"]
#[allow(dead_code)]
mod gcode;
#[path = "../../fluut-cam/tests/support/mod.rs"]
#[allow(unused_imports)]
mod support;

use fluut_core::fluut_sim::Quiet;
use fluut_core::inlay::has_shape;
use fluut_core::ops::PlugSheet;
use fluut_core::{JobReport, JobState, PostOptions, Session, SimSettings, Targets};
use fluut_model::Diagnostic;
use fluut_model::edit::{ArtworkEdit, Edit, InlayEdit};
use fluut_model::params::{Num, PValue, ToolpathTypeId};
use fluut_model::project::{Half, HalfSpec, Inlay, Row, Toolpath, rows};
use fluut_model::setup::resolve_setup;
use std::fmt::Write as _;
use std::path::Path;
use support::parts::Rng;

/// Id, number, diameter, stepover, step down.
const MILLS: [(&str, u32, f64, f64, f64); 3] = [
    ("f6", 1, 6.0, 2.4, 3.0),
    ("f3", 2, 3.0, 1.2, 1.5),
    ("f1", 3, 1.0, 0.4, 0.5),
];

/// Id, number, half angle, tip diameter, diameter.
const VEES: [(&str, u32, f64, f64, f64); 6] = [
    ("v20t", 4, 10.0, 0.2, 6.0),
    ("v30", 5, 15.0, 0.1, 12.0),
    ("v60", 6, 30.0, 0.0, 16.0),
    ("v60t", 7, 30.0, 0.5, 16.0),
    ("v90", 8, 45.0, 0.0, 20.0),
    ("v90t", 9, 45.0, 1.0, 20.0),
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
    for (id, n, half, tip, d) in VEES {
        write!(
            s,
            "[[tool]]\nid = \"{id}\"\nname = \"{id} V\"\nnumber = {n}\nshape = \"v\"\n\
             diameter = {d:?}\nhalf_angle_deg = {half:?}\ntip_diameter = {tip:?}\n\
             flute_length = 30\n[[tool.preset]]\nmaterial = \"MDF\"\nrpm = 16000\nfeed = 1200\n\
             plunge = 500\n"
        )
        .unwrap();
    }
    s + "[[tool]]\nid = \"round\"\nname = \"Round V\"\nnumber = 10\nshape = \"v\"\ndiameter = 16\n\
         half_angle_deg = 30\ncorner_radius = 0.5\nflute_length = 30\n[[tool.preset]]\n\
         material = \"MDF\"\nrpm = 16000\nfeed = 1200\nplunge = 500\n"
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

/// The least and the greatest X and Y.
fn bounds(d: impl Iterator<Item = [f64; 2]>) -> [[f64; 2]; 2] {
    let mut b = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
    for p in d {
        for k in 0..2 {
            b[0][k] = b[0][k].min(p[k]);
            b[1][k] = b[1][k].max(p[k]);
        }
    }
    b
}

/// The anchors that are used here, as parts of a box.
const ANCHORS: [(&str, [f64; 2]); 4] = [
    ("front_left", [0.0, 0.0]),
    ("centre", [0.5, 0.5]),
    ("back_right", [1.0, 1.0]),
    ("left", [0.0, 0.5]),
];

/// Where a drawing lies on a sheet.
#[derive(Copy, Clone, Debug)]
struct Put {
    anchor: usize,
    at: [f64; 2],
    turn: f64,
    scale: f64,
    mirror: bool,
}

impl Put {
    fn at(x: f64, y: f64) -> Put {
        Put {
            anchor: 0,
            at: [x, y],
            turn: 0.0,
            scale: 1.0,
            mirror: false,
        }
    }

    /// The map from the drawing to the sheet, which has this size: X and Y
    /// of the images of (1, 0), (0, 1), and of the origin.
    fn map(&self, d: &Drawing, sheet: [f64; 2]) -> [[f64; 2]; 3] {
        let (s, c) = libm::sincos(self.turn.to_radians());
        let k = self.scale;
        let f = if self.mirror { -k } else { k };
        let (x, y) = ([c * f, s * f], [-s * k, c * k]);
        let on = |p: &[f64; 2]| [p[0] * x[0] + p[1] * y[0], p[0] * x[1] + p[1] * y[1]];
        let b = bounds(d.iter().flatten().map(on));
        let a = ANCHORS[self.anchor].1;
        let o = std::array::from_fn(|k| {
            a[k] * sheet[k] + self.at[k] - (b[0][k] + a[k] * (b[1][k] - b[0][k]))
        });
        [x, y, o]
    }
}

fn apply(m: &[[f64; 2]; 3], p: [f64; 2]) -> [f64; 2] {
    std::array::from_fn(|k| p[0] * m[0][k] + p[1] * m[1][k] + m[2][k])
}

/// The point that `m` maps to `q`.
fn back(m: &[[f64; 2]; 3], q: [f64; 2]) -> [f64; 2] {
    let v = [q[0] - m[2][0], q[1] - m[2][1]];
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    [
        (v[0] * m[1][1] - v[1] * m[1][0]) / det,
        (m[0][0] * v[1] - m[0][1] * v[0]) / det,
    ]
}

/// An inlay as the project gets it.
#[derive(Clone, Debug)]
struct Case {
    d: Drawing,
    vee: usize,
    mills: Vec<&'static str>,
    deep: f64,
    glue: f64,
    gap: f64,
    border: f64,
    pocket: Put,
    plug: Put,
    /// Both halves are on the first Sheet.
    one: bool,
    /// Sizes of the sheets, X, Y, Z.
    sheets: [[f64; 3]; 2],
    /// Their zeros: an anchor, and whether Z 0 is the table.
    zeros: [(usize, bool); 2],
    /// More keys of the inlay; after an `@` one that is changed or left out.
    more: String,
}

const SHEET: [f64; 3] = [240.0, 160.0, 12.0];

impl Case {
    fn new(d: Drawing, vee: &str, deep: f64) -> Case {
        Case {
            d,
            vee: VEES.iter().position(|v| v.0 == vee).unwrap(),
            mills: Vec::new(),
            deep,
            glue: 0.5,
            gap: 1.0,
            border: 10.0,
            pocket: Put::at(40.0, 40.0),
            plug: Put::at(40.0, 40.0),
            one: false,
            sheets: [SHEET; 2],
            zeros: [(0, false); 2],
            more: String::new(),
        }
    }

    fn tan(&self) -> f64 {
        libm::tan(VEES[self.vee].2.to_radians())
    }

    fn tip(&self) -> f64 {
        0.5 * VEES[self.vee].3
    }

    fn text(&self) -> String {
        let v = VEES[self.vee].0;
        let mut s = format!(
            "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
             machine = \"fluut/generic-3axis-router@1\"\n[[geometry]]\nid = \"g1\"\n\
             path = \"d.dxf\"\nkind = \"dxf\"\nunit = \"mm\"\n[[artwork]]\nid = \"a1\"\n\
             name = \"Star\"\nkind = \"file\"\nsource = \"g1\"\n[[inlay]]\nid = \"i1\"\n\
             name = \"Star\"\nkind = \"v\"\nartwork = \"a1\"\ntool = \"shop#{v}\"\n\
             pocket_depth = {:?}\nglue_gap = {:?}\nsurface_gap = {:?}\nborder = {:?}\n",
            self.deep, self.glue, self.gap, self.border
        );
        let l: Vec<String> = self.mills.iter().map(|m| format!("\"shop#{m}\"")).collect();
        let p = self.plug;
        write!(
            s,
            "clear_tools = [{}]\n{}pocket = {{ setup = \"s1\" }}\n\
             plug = {{ setup = \"{}\", anchor = \"{}\", at = [{:?}, {:?}], turn = {:?}{} }}\n",
            l.join(", "),
            if self.more.starts_with('@') {
                ""
            } else {
                &self.more
            },
            if self.one { "s1" } else { "s2" },
            ANCHORS[p.anchor].0,
            p.at[0],
            p.at[1],
            p.turn,
            if self.one {
                ", after = \"i1~pocket\""
            } else {
                ""
            },
        )
        .unwrap();
        for (k, ([w, l, t], (at, table))) in self.sheets.into_iter().zip(self.zeros).enumerate() {
            write!(
                s,
                "[[setup]]\nid = \"s{0}\"\nname = \"Sheet {0}\"\nmaterial = \"MDF\"\n\
                 kind = \"sheet\"\nsheet = {{ width = {w:?}, length = {l:?}, thickness = {t:?} }}\n\
                 zero = {{ method = \"sheet\", at = \"{1}\", z = \"{2}\" }}\n",
                k + 1,
                ANCHORS[at].0,
                if table { "table" } else { "top" }
            )
            .unwrap();
            if k == 0 {
                let p = self.pocket;
                write!(
                    s,
                    "[[setup.artwork]]\nartwork = \"a1\"\nanchor = \"{}\"\nat = [{:?}, {:?}]\n\
                     turn = {:?}\nscale = [{4:?}, {4:?}]\nmirror = {5}\n",
                    ANCHORS[p.anchor].0, p.at[0], p.at[1], p.turn, p.scale, p.mirror,
                )
                .unwrap();
            }
        }
        let Some(x) = self.more.strip_prefix('@') else {
            return s;
        };
        if x == "placed" {
            let (a, b) = (
                s.find("[[setup.artwork]]").unwrap(),
                s.find("id = \"s2\"").unwrap(),
            );
            let b = s[..b].rfind("[[setup]]").unwrap();
            s.replace_range(a..b, "");
            return s;
        }
        let key = format!("{} = ", x.split(' ').next().unwrap());
        let a = s.find("[[inlay]]").unwrap();
        let a = a + s[a..].find(&format!("\n{key}")).unwrap() + 1;
        let b = a + s[a..].find('\n').unwrap();
        s.replace_range(a..b, if x.contains('=') { x } else { "" });
        s
    }

    fn open(&self, name: &str) -> Session {
        // Two runs of this test at a time must not share a folder.
        let dir = format!("inlay-{name}-{}", std::process::id());
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        std::fs::write(dir.join("tools/shop.toml"), library()).unwrap();
        std::fs::write(dir.join("d.dxf"), dxf(&self.d)).unwrap();
        let text = self.text();
        std::fs::write(dir.join("p.fluut"), &text).unwrap();
        let s =
            Session::open(&dir.join("p.fluut"), &[]).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        s
    }

    /// The zero of the program of sheet `k` from its front left corner, on
    /// top.
    fn zero(&self, k: usize) -> [f64; 3] {
        let ([w, l, t], (at, table)) = (self.sheets[k], self.zeros[k]);
        let a = ANCHORS[at].1;
        [a[0] * w, a[1] * l, if table { -t } else { 0.0 }]
    }
}

fn post(s: &mut Session, setup: Option<&str>) -> Result<String, Vec<Diagnostic>> {
    let o = PostOptions {
        date: "2026-12-28".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let store = fluut_post::builtin::builtin_store();
    let only: Option<Vec<String>> = setup.map(|s| vec![s.to_owned()]);
    s.post_setups("fluut/linuxcnc", &store, &o, only.as_deref())
        .map(|(o, _)| o.files.concat())
}

fn done(r: &[JobReport]) {
    for r in r {
        assert!(matches!(r.state, JobState::Done { .. }), "{r:#?}");
    }
}

fn ids(r: &[JobReport]) -> Vec<&str> {
    r.iter().map(|r| r.toolpath.as_str()).collect()
}

const CHANGE: &str = "setup.sheet.change";

/// The messages, without that a floor is too narrow to ramp into, and that
/// one program for both Sheets has to stop between them.
fn codes(r: &[JobReport]) -> Vec<(&str, &str)> {
    r.iter()
        .flat_map(|r| {
            let d = r.diagnostics.iter();
            d.filter(|d| !["cam.linking.ramp_fallback", CHANGE].contains(&d.code.as_str()))
                .map(|d| (r.toolpath.as_str(), d.code.as_str()))
        })
        .collect()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The letters "AT", `k` times as large.
fn letters(k: f64) -> Drawing {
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
    let put = |p: &[f64; 2]| [r2(k * p[0]), r2(k * p[1])];
    l.iter().map(|l| l.iter().map(put).collect()).collect()
}

/// One or two shapes beside each other, some with an island: stars and
/// polygons with corners of every angle.
fn random_drawing(rng: &mut Rng) -> Drawing {
    let n = 1 + rng.pick(2);
    let w = 60.0 / n as f64;
    let mut d = Drawing::new();
    for i in 0..n {
        let c = [w * (i as f64 + 0.5), 30.0];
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
        let least = rng.of(&[0.35, 0.7]);
        d.push(ring(rng, least * most, most, k));
        if most > 9.0 && least > 0.5 && rng.chance(0.6) {
            let k = 3 + rng.pick(3);
            d.push(ring(rng, 1.0, 0.3 * most, k));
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

/// A straight move of the tip, on the sheet.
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
            .filter(|[a, b]| !(a[2].is_nan() || a[0].is_nan() || a[2].min(b[2]) > 0.0))
            .collect()
    };
    out.iter().map(|(n, t)| (*n, lines(t))).collect()
}

/// How low a tool cuts at `q`, not above `most`: a flat end of radius `rt`,
/// and above it a cone that is `tan` wider for each mm.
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

/// How deep the tools of a program are at `q`, below the top of the sheet.
fn depth(tools: &[(u32, Vec<Line>)], q: [f64; 2]) -> f64 {
    let mut z = 0.0;
    for (n, lines) in tools {
        z = match VEES.iter().find(|v| v.1 == *n) {
            Some(v) => cut_at(lines, q, 0.5 * v.3, libm::tan(v.2.to_radians()), z),
            None => {
                let m = MILLS.iter().find(|m| m.1 == *n).unwrap();
                // Upright walls.
                cut_at(lines, q, 0.5 * m.2 - 1e-3, 1e-9, z)
            }
        };
    }
    -z
}

/// Inlays in a run without a variable.
const CASES: u64 = 6;

/// What was measured on the programs of inlays, to be printed. All in mm.
#[derive(Default, Debug)]
struct Measured {
    /// The most that the plug is in the wall of the pocket, seen from above.
    into_wall: f64,
    /// The most that it is in the floor of the pocket, or its sheet in the
    /// other: seen from the side.
    into_floor: f64,
    /// The deepest gap between two walls of a pointed tool.
    open: f64,
    /// The deepest gap of a flat tip, as a part of 2·Rt/tan α.
    loose: f64,
    /// How far the glue gap and the gap between the sheets are from what was
    /// typed: least, and for a pointed tool most.
    glue: [f64; 2],
    sheets: [f64; 2],
    points: usize,
    /// The cases that were not calculated.
    refused: Vec<u64>,
}

/// Points of the pocket's sheet all over the shape and round it, and more
/// about its edges and corners.
fn points(d: &Drawing, more: f64) -> Vec<[f64; 2]> {
    let b = bounds(d.iter().flatten().copied());
    let mut out = Vec::new();
    for i in 0..=44 {
        for j in 0..=44 {
            let at = |k: usize, i: i32| {
                b[0][k] - more + (b[1][k] - b[0][k] + 2.0 * more) * f64::from(i) / 44.0
            };
            out.push([at(0, i), at(1, j)]);
        }
    }
    for l in d {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let len = libm::hypot(e[0], e[1]);
            for t in [0.02, 0.2, 0.37, 0.5, 0.63, 0.8, 0.98] {
                for off in [-1.7, -0.5, -0.1, -0.02, 0.02, 0.1, 0.3, 0.7, 1.4, 2.6] {
                    out.push([
                        a[0] + t * e[0] - off * e[1] / len,
                        a[1] + t * e[1] + off * e[0] / len,
                    ]);
                }
            }
            for r in [0.03, 0.15, 0.4, 0.8, 1.5, 3.0] {
                for k in 0..10 {
                    let (s, c) = libm::sincos(std::f64::consts::TAU * f64::from(k) / 10.0 + r);
                    out.push([a[0] + r * c, a[1] + r * s]);
                }
            }
        }
    }
    out
}

/// The two halves as their programs cut them.
struct Pair {
    hole: Vec<(u32, Vec<Line>)>,
    plug: Vec<(u32, Vec<Line>)>,
    to_pocket: [[f64; 2]; 3],
    to_plug: [[f64; 2]; 3],
    /// The drawing on the pocket's sheet.
    lying: Drawing,
    face: f64,
}

impl Pair {
    fn new(c: &Case, programs: [&str; 2]) -> Pair {
        let on = usize::from(!c.one);
        let sheet = |k: usize| [c.sheets[k][0], c.sheets[k][1]];
        let to_pocket = c.pocket.map(&c.d, sheet(0));
        let turned = Put {
            scale: c.pocket.scale,
            mirror: !c.pocket.mirror,
            ..c.plug
        };
        Pair {
            hole: tools_of(programs[0], c.zero(0)),
            plug: tools_of(programs[1], c.zero(on)),
            to_pocket,
            to_plug: turned.map(&c.d, sheet(on)),
            lying: (c.d.iter())
                .map(|l| l.iter().map(|p| apply(&to_pocket, *p)).collect())
                .collect(),
            face: c.deep - c.glue,
        }
    }

    /// At `q` of the pocket's sheet: where that is on the plug's, how deep the
    /// hole is, how much is cut off the plug, and the gap between them.
    fn at(&self, q: [f64; 2]) -> ([f64; 2], f64, f64, f64) {
        let at = apply(&self.to_plug, back(&self.to_pocket, q));
        let down = depth(&self.hole, q);
        let off = depth(&self.plug, at);
        // The underside of the plug, below the surface of the pocket's sheet.
        (at, down, off, down - (self.face - off))
    }
}

/// Puts the two halves together and asserts that they fit.
fn measure(c: &Case, programs: [&str; 2], what: &str, m: &mut Measured) {
    let (tan, rt) = (c.tan(), c.tip());
    let pair = Pair::new(c, programs);
    let (face, lying) = (pair.face, &pair.lying);
    for q in points(lying, c.border.min(4.0)) {
        let (near, inside) = place(lying, q);
        if !inside && near > c.border - 0.01 {
            continue;
        }
        let (at, down, off, gap) = pair.at(q);
        let say = || {
            format!(
                "{what}\n{q:?} of the pocket, {at:?} of the plug, {near} {}: the hole is {down}, \
                 {off} is cut off the plug, gap {gap}",
                if inside { "inside" } else { "outside" }
            )
        };
        m.points += 1;
        // Two level places, or walls.
        let level = off < 1e-4 || down < 1e-4 || down > c.deep - 0.3;
        if level {
            m.into_floor = m.into_floor.max(-gap);
        }
        m.into_wall = m.into_wall.max(-gap * tan);
        assert!(gap * tan >= -0.012, "{}", say());
        assert!(
            !level || off >= 1e-4 || down < 1e-4 || gap >= -0.012,
            "{}",
            say()
        );
        let most = if inside { c.glue } else { c.gap };
        let slack = 0.02 / tan + 0.003;
        if rt == 0.0 {
            // Nothing but the two gaps that were typed.
            assert!(gap <= most + slack, "{}", say());
            if inside && near < face * tan - 0.02 {
                m.open = m.open.max(gap);
                assert!(gap <= slack, "{}", say());
            }
        } else {
            let limit = 2.0 * rt / tan;
            m.loose = m.loose.max((gap - most) / limit);
            assert!(gap <= limit.max(most) + slack, "{}", say());
        }
        let add = |x: &mut [f64; 2], v: f64| {
            *x = [x[0].min(v), if rt == 0.0 { x[1].max(v) } else { x[1] }];
        };
        if inside && near > c.deep * tan + rt + 0.02 {
            add(&mut m.glue, gap - c.glue);
        }
        if !inside && near > c.gap * tan + rt + 0.02 {
            add(&mut m.sheets, gap - c.gap);
        }
    }
}

/// A random inlay with all that can be chosen.
fn random_case(rng: &mut Rng, k: u64) -> Case {
    let d = if k.is_multiple_of(3) {
        letters(rng.of(&[1.0, 1.5]))
    } else {
        random_drawing(rng)
    };
    let vee = rng.pick(VEES.len());
    let mut c = Case::new(d, VEES[vee].0, r2(rng.at(1.2, 5.5)));
    c.glue = r2(rng.at(0.05, 0.35 * c.deep));
    c.gap = r2(rng.at(0.05, 1.5));
    c.mills = if rng.chance(0.5) {
        let l = ["f6", "f3", "f1"].into_iter();
        l.filter(|_| rng.chance(0.6)).collect()
    } else {
        Vec::new()
    };
    let widest = (c.mills.iter())
        .map(|m| MILLS.iter().find(|x| x.0 == *m).unwrap().2)
        .fold(2.0 * c.tip(), f64::max);
    c.border = r2(c.gap * c.tan() + widest + rng.at(0.5, 4.0));
    c.one = rng.chance(0.4);
    c.sheets[0][0] = 260.0;
    c.pocket = Put {
        anchor: 0,
        at: [r2(rng.at(10.0, 14.0)), r2(rng.at(20.0, 30.0))],
        turn: rng.of(&[0.0, 90.0, 30.0, -17.5]),
        scale: rng.of(&[1.0, 1.0, 0.8, 1.2]),
        mirror: rng.chance(0.3),
    };
    c.plug = Put {
        anchor: 2,
        at: [r2(rng.at(-30.0, -25.0)), r2(rng.at(-30.0, -25.0))],
        turn: rng.of(&[0.0, 90.0, 180.0, 45.0, 11.0]),
        ..Put::at(0.0, 0.0)
    };
    c.zeros = std::array::from_fn(|_| (rng.pick(ANCHORS.len()), rng.chance(0.5)));
    if c.one {
        c.zeros[1] = c.zeros[0];
    }
    if rng.chance(0.3) {
        c.more = "step_down = 1.3\n".into();
    }
    c
}

/// The halves of random inlays, put together from their programs.
///
/// `INLAY_CASES` runs more of them, from the case `INLAY_FIRST` on. A long
/// run goes on after a case that the region booleans refuse, with an error on
/// the toolpath and no program, and prints its number.
#[test]
fn the_halves_fit_as_the_programs_cut_them() {
    let cases: u64 = std::env::var("INLAY_CASES").map_or(CASES, |v| v.parse().unwrap());
    let first: u64 = std::env::var("INLAY_FIRST").map_or(0, |v| v.parse().unwrap());
    let mut m = Measured::default();
    for k in first..first + cases {
        let c = random_case(&mut Rng::new(14700 + k), k);
        let what = format!("case {k} {c:?}");
        let mut s = c.open("fit");
        let r = s.calculate(&Targets::All);
        let refused = |r: &JobReport| {
            let mut d = r.diagnostics.iter();
            failed(r) && d.any(|d| d.code == "cam.region.boolean_failed")
        };
        if cases > CASES && r.iter().any(refused) {
            assert!(post(&mut s, None).is_err(), "{what}");
            m.refused.push(k);
            continue;
        }
        for r in &r {
            assert!(matches!(r.state, JobState::Done { .. }), "{what}\n{r:#?}");
        }
        let n = c.mills.len();
        assert_eq!(r.len(), 2 * (n + 1) + usize::from(c.tip() > 0.0), "{what}");
        let (a, b) = if c.one {
            let g = post(&mut s, None).unwrap();
            (g.clone(), g)
        } else {
            let of = |s: &mut Session, id| post(s, Some(id)).unwrap();
            (of(&mut s, "s1"), of(&mut s, "s2"))
        };
        measure(&c, [&a, &b], &what, &mut m);
    }
    println!("{m:.4?}");
}

/// A square of 30 mm with a hole, and mills for its floors.
fn simple() -> Case {
    let mut c = Case::new(
        vec![rect(0.0, 0.0, 30.0, 30.0), rect(12.0, 12.0, 6.0, 6.0)],
        "v60t",
        5.0,
    );
    c.mills = vec!["f6", "f3"];
    c
}

fn failed(r: &JobReport) -> bool {
    matches!(r.state, JobState::Failed)
}

#[test]
fn each_half_becomes_the_toolpaths_of_its_tools() {
    let mut s = simple().open("parts");
    let r = s.calculate(&Targets::All);
    done(&r);
    let want = [
        "i1~pocket~1",
        "i1~pocket~2",
        "i1~pocket~3",
        "i1~plug~1",
        "i1~plug~2",
        "i1~plug~3",
        "i1~plug~4",
    ];
    assert_eq!(ids(&r), want);
    assert_eq!(codes(&r), []);
    // Who names the inlay means both halves, and who names one that one.
    let of = |s: &mut Session, id: &str| {
        let r = s.calculate(&Targets::Toolpaths(vec![id.into()]));
        ids(&r).into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let mut fresh = simple().open("parts-named");
    assert_eq!(of(&mut fresh, "i1~plug"), &want[3..]);
    assert_eq!(of(&mut fresh, "i1"), &want[..]);
    assert!(!fresh.is_stale("i1"));
    // Every toolpath says which half of which inlay it is.
    let d = s.divided();
    let name = |id: &str| d.project().toolpath(id).unwrap().1.name.clone();
    assert_eq!(name("i1~pocket~1"), "Star, pocket, 6 mm flat");
    assert_eq!(name("i1~pocket~3"), "Star, pocket, v60t V");
    assert_eq!(name("i1~plug~4"), "Star, plug, v60t V, ridges");
}

/// What is wrong with an inlay stops both halves, and no program is written.
#[test]
fn an_error_stops_both_halves() {
    type Change = fn(&mut Case);
    let table: [(&str, Change); 19] = [
        ("inlay.glue_gap.range", |c| c.glue = 5.0),
        ("inlay.glue_gap.range", |c| c.glue = -0.1),
        ("inlay.surface_gap.range", |c| c.gap = -0.1),
        ("inlay.pocket_depth.range", |c| c.deep = 0.0),
        ("inlay.border.range", |c| c.border = 0.0),
        ("inlay.border.small", |c| c.border = 6.5),
        ("inlay.sheet.thin", |c| c.sheets[0][2] = 5.0),
        ("inlay.sheet.thin", |c| c.sheets[1][2] = 5.5),
        ("inlay.tool.cone", |c| {
            c.deep = 14.0;
            c.sheets = [[240.0, 160.0, 30.0]; 2];
        }),
        ("inlay.gap.small", |c| {
            c.vee = 2;
            c.glue = 0.0;
        }),
        ("inlay.stepover.ridges", |c| {
            c.more = "stepover = 2.0\n".into()
        }),
        ("inlay.tool.missing", |c| {
            c.more = "@tool = \"shop#gone\"".into()
        }),
        ("inlay.tool.missing", |c| c.more = "@tool = \"\"".into()),
        ("inlay.tool.shape", |c| {
            c.more = "@tool = \"shop#f6\"".into()
        }),
        ("param.engrave.tip_shape", |c| {
            c.more = "@tool = \"shop#round\"".into()
        }),
        ("inlay.clear_tools.shape", |c| c.mills = vec!["f6", "v90"]),
        ("inlay.clear_tools.missing", |c| c.mills = vec!["gone"]),
        ("inlay.pocket_depth.missing", |c| {
            c.more = "@pocket_depth".into()
        }),
        ("inlay.artwork.unplaced", |c| c.more = "@placed".into()),
    ];
    for (k, (code, change)) in table.into_iter().enumerate() {
        let mut c = simple();
        change(&mut c);
        let mut s = c.open(&format!("error-{k}"));
        let r = s.calculate(&Targets::All);
        assert_eq!(ids(&r), ["i1~pocket~1", "i1~plug~1"], "{code}");
        for r in &r {
            assert!(failed(r), "{code} {r:#?}");
            assert!(
                r.diagnostics.iter().any(|d| d.is_error() && d.code == code),
                "{code} {r:#?}"
            );
        }
        for setup in [None, Some("s1"), Some("s2")] {
            assert!(post(&mut s, setup).is_err(), "{code} {setup:?}");
        }
    }
}

#[test]
fn halves_that_would_cut_into_each_other_stop() {
    // The plug is 30 mm wide, its floor 10 mm more and its wall a little.
    for (x, y, ok) in [
        (40.0, 40.0, false),
        (75.0, 40.0, false),
        (80.0, 40.0, false),
        (120.0, 40.0, true),
        // Beside a corner, where only the boxes meet.
        (80.5, 81.0, true),
    ] {
        let mut c = simple();
        c.one = true;
        c.plug = Put::at(x, y);
        let mut s = c.open(&format!("meet-{x}-{y}"));
        let r = s.calculate(&Targets::All);
        assert_eq!(r.len(), 7);
        if ok {
            done(&r);
            continue;
        }
        for r in &r {
            assert!(failed(r), "{x} {y} {r:#?}");
            let d = &r.diagnostics[0];
            assert_eq!(d.code, "inlay.overlap");
            assert!(!d.marks.places.is_empty());
        }
        assert!(post(&mut s, None).is_err());
        // One half that is off does not cut into the other.
        let off = InlayEdit::set_half("i1", Half::Plug, "enabled", Some("false"));
        s.apply(Edit::Inlay(off)).unwrap();
        let r = s.calculate(&Targets::All);
        assert!(
            r[..3]
                .iter()
                .all(|r| matches!(r.state, JobState::Done { .. }))
        );
    }
}

#[test]
fn a_half_on_no_sheet_is_never_left_out_in_silence() {
    for (gone, left) in [(Half::Plug, "i1~pocket~1"), (Half::Pocket, "i1~plug~1")] {
        let mut s = simple().open(&format!("missing-{}", gone.as_str()));
        let e = InlayEdit::set_half("i1", gone, "setup", None);
        s.apply(Edit::Inlay(e)).unwrap();
        let r = s.calculate(&Targets::All);
        done(&r);
        assert_eq!(codes(&r), [(left, "inlay.half.missing")]);
    }
}

/// Which halves go out of date with a change.
#[test]
fn both_halves_go_out_of_date_together() {
    let set = |k: &str, v: &str| Edit::Inlay(InlayEdit::set("i1", k, Some(v)));
    let half = |h, k: &str, v: &str| Edit::Inlay(InlayEdit::set_half("i1", h, k, Some(v)));
    let placed = |k: &str, v: &str| {
        Edit::Artwork(ArtworkEdit::SetPlace {
            setup: "s1".into(),
            artwork: "a1".into(),
            key: k.into(),
            value: Some(v.into()),
        })
    };
    // The change, and whether the pocket and the plug have to be made again.
    let table = [
        (set("tool", "\"shop#v60\""), [true, true]),
        (set("pocket_depth", "4"), [true, true]),
        (set("glue_gap", "0.4"), [true, true]),
        (set("surface_gap", "0.8"), [true, true]),
        (set("border", "12"), [true, true]),
        (set("clear_tools", "[\"shop#f3\"]"), [true, true]),
        (set("step_down", "1"), [true, true]),
        (placed("scale", "[1.1, 1.1]"), [true, true]),
        (placed("mirror", "true"), [true, true]),
        (placed("turn", "30"), [true, false]),
        (placed("at", "[50, 40]"), [true, false]),
        (half(Half::Plug, "at", "[50, 40]"), [false, true]),
        (half(Half::Plug, "turn", "90"), [false, true]),
        (half(Half::Plug, "anchor", "\"centre\""), [false, true]),
        (set("name", "\"Other\""), [false, false]),
    ];
    for (k, (e, want)) in table.into_iter().enumerate() {
        let mut s = simple().open(&format!("stale-{k}"));
        done(&s.calculate(&Targets::All));
        assert!(!s.is_stale("i1"));
        let what = format!("{e:?}");
        s.apply(e).unwrap();
        let is = [s.is_stale("i1~pocket"), s.is_stale("i1~plug")];
        assert_eq!(is, want, "{what}");
    }
}

/// The halves are in the program at the place of their rows, and two Sheets
/// give both of them.
#[test]
fn a_program_has_both_halves() {
    let mut s = simple().open("program");
    // The second Sheet has nothing but the plug, which is in no toolpath of
    // the project: only of the divided one.
    assert!(s.project.setups[1].toolpaths.is_empty());
    // One program for both would cut the plug into the sheet of the pocket.
    let change = |r: &[JobReport]| -> Vec<String> {
        let has = |r: &&JobReport| r.diagnostics.iter().any(|d| d.code == CHANGE);
        r.iter().filter(has).map(|r| r.toolpath.clone()).collect()
    };
    let r = s.calculate(&Targets::All);
    done(&r);
    assert_eq!(change(&r), ["i1~plug~1"]);
    let e = post(&mut s, None).unwrap_err();
    assert_eq!((e.len(), e[0].code.as_str()), (1, CHANGE));
    // With a work offset of its own the second sheet can lie ready.
    s.apply(Edit::set_setup_field("s2", "work_offset", Some("\"G55\"")))
        .unwrap();
    assert!(post(&mut s, None).unwrap().contains("G55"));
    s.undo().unwrap();
    // A stop to change it, before the first toolpath of the second Sheet.
    let mut stop = Toolpath::new("t1", "Change the sheet", ToolpathTypeId::ManualNc, "");
    let kind = Some(PValue::Enum("stop".into()));
    stop.params.set("passes.kind", kind).unwrap();
    s.apply(Edit::add_toolpath("s2", None, &stop)).unwrap();
    // As the last row of the Sheet it comes too late.
    let to = |to| {
        Edit::Inlay(InlayEdit::MoveRow {
            setup: "s2".into(),
            row: "t1".into(),
            to,
        })
    };
    s.apply(to(1)).unwrap();
    assert!(post(&mut s, None).is_err());
    s.apply(to(0)).unwrap();
    assert!(change(&s.calculate(&Targets::All)).is_empty());
    let all = post(&mut s, None).unwrap();
    let stop = all.find("\nM0").unwrap();
    assert!(all.find("(Star, pocket, v60t V)").unwrap() < stop);
    assert!(stop < all.find("(Star, plug, 6 mm flat)").unwrap());
    let tools: Vec<u32> = tools_of(&all, [0.0; 3]).iter().map(|t| t.0).collect();
    // Two mills and the V tool on each Sheet; the ridges need no new tool.
    assert_eq!(tools, [1, 2, 7, 1, 2, 7]);
    let one = post(&mut s, Some("s2")).unwrap();
    assert_eq!(tools_of(&one, [0.0; 3]).len(), 3);
    // A half that is switched off is in no program.
    let off = InlayEdit::set_half("i1", Half::Plug, "enabled", Some("false"));
    s.apply(Edit::Inlay(off)).unwrap();
    let r = s.calculate(&Targets::All);
    assert!(
        r[4..].iter().all(|r| r.state == JobState::Skipped),
        "{r:#?}"
    );
}

/// Both halves simulated, on their one or two Sheets.
fn simulate(s: &mut Session, c: &Case, settings: &SimSettings) {
    for setup in if c.one { &["s1"][..] } else { &["s1", "s2"] } {
        s.simulate(setup, settings, &Quiet).unwrap();
    }
}

/// "Show fit" is what the programs cut, as well as the simulation can tell.
#[test]
fn the_simulated_halves_together_are_as_the_programs_cut_them() {
    let settings = SimSettings {
        error: 0.1,
        ..SimSettings::default()
    };
    for (k, (vee, one)) in [("v60t", false), ("v90", true)].into_iter().enumerate() {
        let mut c = Case::new(letters(1.0), vee, 3.0);
        c.one = one;
        c.mills = vec!["f3"];
        c.border = 6.0;
        c.sheets = [[130.0, 60.0, 9.0]; 2];
        c.pocket = Put {
            turn: 12.5,
            ..Put::at(12.0, 12.0)
        };
        c.plug = Put::at(if one { 75.0 } else { 20.0 }, 15.0);
        let mut s = c.open(&format!("show-{k}"));
        let stale = |s: &Session| {
            let e = s.inlay_fit("i1", &settings, &Quiet).unwrap_err();
            assert_eq!(e[0].code, "inlay.fit.stale", "{e:?}");
        };
        stale(&s);
        done(&s.calculate(&Targets::All));
        stale(&s);
        simulate(&mut s, &c, &settings);
        let f = s.inlay_fit("i1", &settings, &Quiet).unwrap();
        println!(
            "{vee}: error {}, overlap {}, wall gap {}, glue {:?}, surface {:?}",
            f.error, f.overlap, f.wall_gap, f.glue_gap, f.surface_gap
        );
        let g = |s: &mut Session, id| post(s, Some(id)).unwrap();
        let programs = [g(&mut s, "s1"), g(&mut s, if one { "s1" } else { "s2" })];
        let pair = Pair::new(&c, [&programs[0], &programs[1]]);
        assert!(f.fits(), "{} at {:?}", f.overlap, f.overlap_at);
        // The letters are 4 mm wide: too narrow for a floor 3 mm deep under a
        // V of 90 degrees.
        let near =
            |x: Option<[f64; 2]>, v: f64| x.is_none_or(|[a, b]| a > v - 0.15 && b < v + 0.03);
        assert_eq!(f.glue_gap.is_some(), vee == "v60t");
        assert!(near(f.glue_gap, c.glue) && near(f.surface_gap, c.gap));
        assert!(f.surface_gap.is_some());
        assert!(f.wall_gap <= 2.0 * c.tip() + f.error, "{}", f.wall_gap);
        let mut n = 0;
        for q in points(&pair.lying, 4.0) {
            let (near, inside) = place(&pair.lying, q);
            if !inside && near > c.border - 0.6 {
                continue;
            }
            let Some(shown) = f.at(q) else {
                panic!("nothing at {q:?}")
            };
            let (.., gap) = pair.at(q);
            // To the nearest place, and between the rays there.
            let most = 2.0 * f.error / f.tan + 0.03;
            assert!((shown - gap).abs() < most, "{vee} {q:?}: {shown} and {gap}");
            n += 1;
        }
        assert!(n > 1000);
        // Any change of a half makes it stale.
        let e = InlayEdit::set("i1", "glue_gap", Some("0.6"));
        s.apply(Edit::Inlay(e)).unwrap();
        stale(&s);
    }
}

/// Shapes that are too narrow are named with their places.
#[test]
fn details_that_are_too_narrow_are_named() {
    let bar = |w: f64| vec![rect(0.0, 0.0, 30.0, 20.0), rect(40.0, 0.0, w, 20.0)];
    let of = |d: Drawing, name: &str| {
        let mut s = Case::new(d, "v60t", 3.0).open(name);
        let r = s.calculate(&Targets::All);
        let c = codes(&r).into_iter();
        let c: Vec<String> = c.map(|(t, c)| format!("{t} {c}")).collect();
        let places: Vec<[f64; 3]> = r
            .iter()
            .flat_map(|r| r.diagnostics.iter())
            .flat_map(|d| d.marks.places.iter().copied())
            .collect();
        (c, places, r)
    };
    // 0.5 mm wide is the tip; 0.4 cannot be cut.
    let (c, at, r) = of(bar(0.4), "narrow-lost");
    done(&r);
    assert_eq!(
        c,
        [
            "i1~pocket~1 inlay.detail.lost",
            "i1~plug~1 inlay.detail.lost"
        ]
    );
    // At the right end of the pocket, and so at the left end of the plug.
    let x = [at[0][0], at.last().unwrap()[0]];
    assert!(
        (x[0] - 80.2).abs() < 0.3 && (x[1] - 40.2).abs() < 0.3,
        "{at:?}"
    );
    // A floor needs 2 · (0.25 + 3 · 0.577) = 3.96 mm, a face 2.89 mm.
    let (c, ..) = of(bar(3.5), "narrow-shallow");
    assert_eq!(c, ["i1~pocket~1 inlay.detail.shallow"]);
    let (c, ..) = of(bar(2.0), "narrow-sharp");
    assert_eq!(
        c,
        [
            "i1~pocket~1 inlay.detail.shallow",
            "i1~plug~1 inlay.detail.sharp"
        ]
    );
    let (c, ..) = of(bar(5.0), "narrow-none");
    assert!(c.is_empty(), "{c:?}");
    // Two shapes 0.4 mm from each other.
    let two = vec![rect(0.0, 0.0, 20.0, 20.0), rect(20.4, 0.0, 20.0, 20.0)];
    let (c, ..) = of(two, "narrow-joined");
    assert_eq!(
        c,
        [
            "i1~pocket~1 inlay.detail.joined",
            "i1~plug~1 inlay.detail.joined"
        ]
    );
    // Nothing is left of it.
    let (_, _, r) = of(vec![rect(0.0, 0.0, 0.4, 20.0)], "narrow-all");
    let v: Vec<_> = r.iter().filter(|r| !r.toolpath.ends_with("~2")).collect();
    assert!(
        v.iter()
            .all(|r| failed(r) && r.diagnostics[0].code == "inlay.detail.none"),
        "{r:#?}"
    );
}

#[test]
fn a_message_names_the_inlay_the_half_and_the_tool() {
    let s = simple().open("place");
    let d = |id: &str| Diagnostic::warning("x", "m").on(id);
    for p in [&s.project, s.divided().project()] {
        let at = |id: &str| d(id).place(p).unwrap();
        assert_eq!(
            at("i1~pocket~2"),
            "Setup \"Sheet 1\", inlay \"Star\", pocket, tool \"f3\""
        );
        assert_eq!(
            at("i1~plug~4"),
            "Setup \"Sheet 2\", inlay \"Star\", plug, tool \"v60t\""
        );
        assert_eq!(at("i1~plug"), "Setup \"Sheet 2\", inlay \"Star\", plug");
    }
}

#[test]
fn an_inlay_is_added_with_a_free_id_and_undone_in_one_step() {
    let mut s = simple().open("add");
    let before = s.project.clone();
    let mut new = Inlay::new("i1", "Second", "a1", "shop#v60");
    new.pocket = HalfSpec::on(Some("s1"));
    new.plug = HalfSpec::on(Some("s2"));
    assert_eq!(s.add_inlay(new.clone()).unwrap(), "i2");
    let i = s.project.inlay("i2").unwrap();
    assert_eq!(i.pocket.after.as_deref(), Some("i1~pocket"));
    assert_eq!(i.plug.after.as_deref(), Some("i1~plug"));
    // Without a depth nothing of it is cut, and nothing is guessed.
    let r = s.calculate(&Targets::Toolpaths(vec!["i2".into()]));
    assert_eq!(codes(&r)[0], ("i2~pocket~1", "inlay.pocket_depth.missing"));
    s.undo().unwrap();
    assert!(s.project == before);
    type Change = fn(&mut Inlay);
    let wrong: [(&str, Change); 5] = [
        ("inlay.artwork.missing", |i| i.artwork = "a9".into()),
        ("setup.missing", |i| i.plug = HalfSpec::on(Some("s9"))),
        ("inlay.glue_gap.range", |i| i.glue_gap = Num::float(-1.0)),
        ("inlay.border.range", |i| i.border = Num::float(0.0)),
        ("inlay.pocket_depth.range", |i| {
            i.pocket_depth = Some(Num::float(0.0))
        }),
    ];
    for (code, change) in wrong {
        let mut i = new.clone();
        change(&mut i);
        assert_eq!(s.add_inlay(i).unwrap_err().code, code);
        assert!(s.project == before);
    }
}

/// What the window makes from selected artwork: a V tool from the loaded
/// libraries, the plug on the other Sheet or on a new one, and one step to
/// undo for all of it.
#[test]
fn inlays_are_made_of_artwork_on_a_sheet() {
    let c = simple();
    let mut s = c.open("made");
    let before = s.project.clone();
    let ids = s
        .make_inlays("s1", &["a1".into()], &PlugSheet::On("s2".into()))
        .unwrap();
    assert_eq!(ids, ["i2"]);
    let i = s.project.inlay("i2").unwrap().clone();
    assert_eq!(
        (&i.artwork, &i.name),
        (&"a1".into(), &s.project.artwork("a1").unwrap().name)
    );
    assert_eq!(i.pocket.setup.as_deref(), Some("s1"));
    assert_eq!(i.plug.setup.as_deref(), Some("s2"));
    assert_eq!(i.pocket_depth, None);
    let v = s.tools.get(&i.tool).unwrap();
    assert!(v.v_angle().is_some());
    s.undo().unwrap();
    assert_eq!(s.project, before);

    s.make_inlays("s1", &["a1".into()], &PlugSheet::New("Wood".into()))
        .unwrap();
    let new = s.project.setups.last().unwrap();
    assert_eq!((new.name.as_str(), new.artwork.len()), ("Wood", 0));
    let sheet = |id: &str| resolve_setup(&s.project, id).unwrap();
    assert_eq!(sheet(&new.id).sheet, sheet("s1").sheet);
    assert_eq!(sheet(&new.id).material, sheet("s1").material);
    let i = s.project.inlays.last().unwrap();
    assert_eq!(i.plug.setup.as_ref(), Some(&new.id));
    s.undo().unwrap();
    assert_eq!(s.project, before);

    let code = |s: &mut Session, sheet: &str, a: &str, on: &str| {
        let made = s.make_inlays(sheet, &[a.into()], &PlugSheet::On(on.into()));
        made.unwrap_err().code
    };
    assert_eq!(code(&mut s, "s1", "a9", "s2"), "inlay.artwork.unplaced");
    assert_eq!(code(&mut s, "s9", "a1", "s2"), "setup.missing");
    assert_eq!(code(&mut s, "s1", "a1", "s9"), "setup.missing");
    assert_eq!(s.project, before);
}

#[test]
fn a_copy_of_an_inlay_has_both_halves_after_the_first() {
    let c = simple();
    let mut s = c.open("copied");
    let before = s.project.clone();
    let id = s.duplicate_inlay("i1", "Two").unwrap();
    assert_eq!(id, "i2");
    for on in ["s1", "s2"] {
        let rows: Vec<String> = rows(&s.project, on).iter().map(Row::id).collect();
        let k = rows.iter().position(|r| r.starts_with("i1~")).unwrap();
        assert!(rows[k + 1].starts_with("i2~"), "{rows:?}");
    }
    let (a, b) = (
        s.project.inlay("i1").unwrap(),
        s.project.inlay("i2").unwrap(),
    );
    assert_eq!((b.name.as_str(), b.pocket_depth), ("Two", a.pocket_depth));
    s.undo().unwrap();
    assert_eq!(s.project, before);
    assert_eq!(
        s.duplicate_inlay("i9", "").unwrap_err().code,
        "inlay.missing"
    );
}

/// The plug lies mirrored on its Sheet before anything is calculated.
#[test]
fn the_outline_of_a_plug_is_on_its_sheet() {
    let s = simple().open("outline");
    let r = resolve_setup(&s.project, "s2").unwrap();
    let divided = s.divided();
    let ids: Vec<String> = (s.drawn_on(&divided, &r).iter())
        .map(|l| l.artwork.clone())
        .collect();
    assert_eq!(ids, ["i1~plug"]);
    assert!(s.artwork_on(&r).is_empty());
    let r = resolve_setup(&s.project, "s1").unwrap();
    let pocket = s.artwork_on(&r);
    assert!(has_shape(&pocket[0]));
}

/// How long Show fit takes with 200 letters (#147). Run it with `--release`:
/// `cargo test --release -p fluut-core --test inlay many -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn many_letters_are_put_together() {
    let two = letters(1.5);
    let [lo, hi] = bounds(two.iter().flatten().copied());
    let by = [hi[0] - lo[0] + 8.0, hi[1] - lo[1] + 8.0];
    let mut d = Drawing::new();
    for k in 0..100_u32 {
        let (i, j) = (f64::from(k % 10) * by[0], f64::from(k / 10) * by[1]);
        d.extend(
            two.iter()
                .map(|c| c.iter().map(|p| [p[0] + i, p[1] + j]).collect()),
        );
    }
    let mut c = Case::new(d, "v60", 3.0);
    c.mills = vec!["f3"];
    c.border = 6.0;
    let (w, l) = (by[0] * 10.0 + 60.0, by[1] * 10.0 + 60.0);
    c.sheets = [[w, l, 9.0]; 2];
    c.pocket = Put::at(20.0, 20.0);
    c.plug = Put::at(20.0, 20.0);
    let settings = SimSettings::default();
    let mut s = c.open("many");
    let mut last = std::time::Instant::now();
    let mut say = |what: &str| {
        println!("{what}: {:.2} s", last.elapsed().as_secs_f64());
        last = std::time::Instant::now();
    };
    done(&s.calculate(&Targets::All));
    say("calculated");
    simulate(&mut s, &c, &settings);
    say("simulated");
    let f = s.inlay_fit("i1", &settings, &Quiet).unwrap();
    say("fit");
    println!("sheet {w} x {l}, {:?} places, step {}", f.size, f.step);
    assert!(f.fits());
}
