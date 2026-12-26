// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a control does with a 2D contour that leaves the offset to it
//! (`control` compensation, #156). The posted program is read back and run
//! through a small model of G41, G42 and G40 with one block of look-ahead:
//! the tool never comes nearer to the curve than its radius. A setting for
//! which the control could not do that is refused.

use fluut_core::fluut_sim::Quiet;
use fluut_core::{PostOptions, Session, SimSettings, Targets};
use fluut_post::builtin::builtin_store;
use std::path::{Path, PathBuf};

/// The tool radius.
const R: f64 = 3.0;
/// Stock beside the curve; the work zero is a corner of the stock's top.
const MARGIN: f64 = 30.0;

type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn along(a: P, d: P, s: f64) -> P {
    [a[0] + d[0] * s, a[1] + d[1] * s]
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn len(a: P) -> f64 {
    libm::hypot(a[0], a[1])
}

fn unit(a: P) -> P {
    [a[0] / len(a), a[1] / len(a)]
}

/// A line, or an arc with its centre and signed sweep.
#[derive(Copy, Clone, Debug)]
struct Seg {
    a: P,
    b: P,
    arc: Option<(P, f64)>,
}

impl Seg {
    fn at(&self, t: f64) -> P {
        match self.arc {
            None => along(self.a, sub(self.b, self.a), t),
            Some((c, sweep)) => {
                let v = sub(self.a, c);
                let (s, k) = libm::sincos(sweep * t);
                [c[0] + v[0] * k - v[1] * s, c[1] + v[0] * s + v[1] * k]
            }
        }
    }

    fn tangent(&self, t: f64) -> P {
        match self.arc {
            None => unit(sub(self.b, self.a)),
            Some((c, sweep)) => {
                let v = unit(sub(self.at(t), c));
                let s = sweep.signum();
                [-v[1] * s, v[0] * s]
            }
        }
    }

    fn length(&self) -> f64 {
        match self.arc {
            None => len(sub(self.b, self.a)),
            Some((c, sweep)) => len(sub(self.a, c)) * sweep.abs(),
        }
    }

    /// The point `r` to the left (`side` 1) or right (-1) of `at(t)`.
    fn aside(&self, t: f64, side: f64) -> P {
        let d = self.tangent(t);
        along(self.at(t), [-d[1] * side, d[0] * side], R)
    }
}

/// Distance from `p` to a curve of segments.
fn distance(curve: &[Seg], p: P) -> f64 {
    let one = |s: &Seg| match s.arc {
        None => {
            let d = sub(s.b, s.a);
            let t = (dot(sub(p, s.a), d) / dot(d, d)).clamp(0.0, 1.0);
            len(sub(p, s.at(t)))
        }
        Some((c, sweep)) => {
            let v = sub(p, c);
            let from = sub(s.a, c);
            let mut turn = libm::atan2(cross(from, v), dot(from, v)) * sweep.signum();
            if turn < 0.0 {
                turn += std::f64::consts::TAU;
            }
            if turn <= sweep.abs() {
                (len(v) - len(from)).abs()
            } else {
                len(sub(p, s.a)).min(len(sub(p, s.b)))
            }
        }
    };
    curve.iter().map(one).fold(f64::INFINITY, f64::min)
}

// --- the program ------------------------------------------------------------

#[derive(Copy, Clone, Debug)]
struct Block {
    /// The modal motion code.
    g: u32,
    seg: Seg,
    z: [f64; 2],
    /// It has X or Y words.
    xy: bool,
    /// 1 for G41, -1 for G42, 0 for G40.
    side: f64,
    /// The modal motion code where the compensation last changed.
    g_at_switch: u32,
}

/// The motion blocks of a program with X, Y, Z absolute and I, J from the
/// start of the arc.
fn blocks(program: &str) -> Vec<Block> {
    let (mut g, mut side, mut g_at_switch) = (0, 0.0, 0);
    let mut at = [f64::NAN; 3];
    let mut out = Vec::new();
    for line in program.lines() {
        let mut code = String::new();
        let mut depth = 0;
        for c in line.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0 => code.push(c),
                _ => {}
            }
        }
        let words: Vec<(char, f64)> = code
            .split_whitespace()
            .filter_map(|w| Some((w.chars().next()?, w.get(1..)?.parse().ok()?)))
            .collect();
        let codes: Vec<f64> = words.iter().filter(|w| w.0 == 'G').map(|w| w.1).collect();
        if codes
            .iter()
            .any(|c| [28.0, 30.0, 53.0, 10.0, 92.0].contains(c))
        {
            at = [f64::NAN; 3];
            continue;
        }
        for c in codes {
            match c as u32 {
                m @ 0..=3 if c.fract() == 0.0 => g = m,
                40..=42 => {
                    side = [0.0, 1.0, -1.0][c as usize - 40];
                    g_at_switch = g;
                }
                _ => {}
            }
        }
        let word = |l: char| words.iter().find(|w| w.0 == l).map(|w| w.1);
        let to = ['X', 'Y', 'Z'].map(word);
        if to.iter().all(Option::is_none) && word('I').is_none() && word('J').is_none() {
            continue;
        }
        let from = at;
        for k in 0..3 {
            at[k] = to[k].unwrap_or(at[k]);
        }
        let (a, b) = ([from[0], from[1]], [at[0], at[1]]);
        let arc = (g >= 2).then(|| {
            let c = along(a, [word('I').unwrap_or(0.0), word('J').unwrap_or(0.0)], 1.0);
            let (u, v) = (sub(a, c), sub(b, c));
            let mut sweep = libm::atan2(cross(u, v), dot(u, v));
            let ccw = g == 3;
            if ccw && sweep <= 1e-9 {
                sweep += std::f64::consts::TAU;
            } else if !ccw && sweep >= -1e-9 {
                sweep -= std::f64::consts::TAU;
            }
            (c, sweep)
        });
        out.push(Block {
            g,
            seg: Seg { a, b, arc },
            z: [from[2], at[2]],
            xy: to[0].is_some() || to[1].is_some(),
            side,
            g_at_switch,
        });
    }
    out
}

// --- the control ------------------------------------------------------------

/// How a control goes back to the programmed point after G40, where the next
/// block has no X or Y.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Cancel {
    /// On the next block, whatever it moves: a retract goes up aslant.
    NextBlock,
    /// On the next block with X or Y: a retract goes straight up.
    NextMoveInPlane,
}

/// Where the tool goes: points every 0.05 mm at most. `Err` where a control
/// would stop.
fn run(blocks: &[Block], cancel: Cancel) -> Result<Vec<[f64; 3]>, String> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    let mut go = |s: &Seg, z: [f64; 2]| {
        let n = (s.length().max((z[1] - z[0]).abs()) / 0.05).ceil().max(1.0);
        for k in 0..=n as usize {
            let t = k as f64 / n;
            let p = s.at(t);
            out.push([p[0], p[1], z[0] + (z[1] - z[0]) * t]);
        }
    };
    let line = |a: P, b: P| Seg { a, b, arc: None };
    let mut tool = [f64::NAN; 2];
    let mut i = 0;
    while i < blocks.len() {
        let b = blocks[i];
        if b.seg.a[0].is_nan() || b.seg.a[1].is_nan() || b.z[0].is_nan() {
            // Not known where the tool comes from: it is far above.
            tool = b.seg.b;
            i += 1;
            continue;
        }
        if b.side == 0.0 {
            let moves = b.xy || b.g >= 2;
            let aside = len(sub(tool, b.seg.a)) > 1e-9;
            if aside && b.g_at_switch >= 2 {
                return Err("G40 where an arc is the modal move".into());
            }
            let to = if moves || cancel == Cancel::NextBlock {
                b.seg.b
            } else {
                tool
            };
            // The way back to the path is for the height, not for the depth
            // of the lead-out (#198).
            if len(sub(tool, to)) > 1e-9 && b.z[0].min(b.z[1]) < -1e-6 {
                return Err(format!("G40 in effect at Z {}", b.z[0]));
            }
            if b.g >= 2 {
                if aside {
                    return Err("an arc after G40".into());
                }
                go(&b.seg, b.z);
            } else {
                go(&line(tool, to), b.z);
            }
            tool = to;
            i += 1;
            continue;
        }
        // The blocks up to G40, each beside its programmed move.
        let n = blocks[i..].iter().take_while(|c| c.side == b.side).count();
        let part = &blocks[i..i + n];
        i += n;
        // The last of them can go straight up, where the tool is.
        let flat = |c: &Block| c.seg.length() < 1e-9 && c.z[1] > c.z[0];
        let up = part.iter().rev().take_while(|c| flat(c)).count();
        let (part, up) = part.split_at(n - up);
        if part.is_empty() {
            return Err("compensation starts on a move up".into());
        }
        if part[0].g != 1 {
            return Err("compensation starts on a rapid".into());
        }
        if b.g_at_switch >= 2 || b.g >= 2 {
            return Err("compensation starts on an arc".into());
        }
        if b.seg.length() <= R {
            return Err(format!("the first move is {} mm long", b.seg.length()));
        }
        let mut way: Vec<Seg> = Vec::new();
        for (k, c) in part.iter().enumerate() {
            if c.seg.length() < 1e-9 {
                return Err("a move without X or Y".into());
            }
            let arc = match c.seg.arc {
                None => None,
                Some((o, sweep)) => {
                    let inside = sweep.signum() == c.side;
                    if inside && len(sub(c.seg.a, o)) <= R {
                        return Err("an inside arc not wider than the tool".into());
                    }
                    Some((o, sweep))
                }
            };
            way.push(Seg {
                a: if k == 0 {
                    tool
                } else {
                    c.seg.aside(0.0, c.side)
                },
                b: c.seg.aside(1.0, c.side),
                arc,
            });
        }
        for k in 0..part.len() {
            // An outside corner is rounded, an inside one cut short.
            let mut corner = None;
            if k + 1 < part.len() {
                let (u, v) = (part[k].seg.tangent(1.0), part[k + 1].seg.tangent(0.0));
                let turn = libm::atan2(cross(u, v), dot(u, v));
                if turn * b.side > 0.02 {
                    if part[k].g >= 2 || part[k + 1].g >= 2 {
                        return Err("an inside corner beside an arc: not modelled".into());
                    }
                    let (p, q) = (way[k].b, way[k + 1].a);
                    let x = along(p, u, cross(sub(q, p), v) / cross(u, v));
                    way[k].b = x;
                    way[k + 1].a = x;
                } else {
                    let o = part[k].seg.b;
                    corner = Some(if turn.abs() > 0.02 {
                        Seg {
                            a: way[k].b,
                            b: way[k + 1].a,
                            arc: Some((o, turn)),
                        }
                    } else {
                        line(way[k].b, way[k + 1].a)
                    });
                }
            }
            let back = |t: f64| dot(way[k].tangent(t), part[k].seg.tangent(t)) <= 0.0;
            if way[k].length() > 1e-9 && way[k].arc.is_none() && k > 0 && back(0.5) {
                return Err(format!(
                    "a move shorter than its corners need: {:?}",
                    part[k].seg
                ));
            }
            go(&way[k], part[k].z);
            if let Some(c) = corner {
                go(&c, [part[k].z[1]; 2]);
            }
        }
        tool = way[way.len() - 1].b;
        for c in up {
            go(&line(tool, tool), c.z);
        }
    }
    Ok(out)
}

// --- the project ------------------------------------------------------------

/// A 40 × 30 rectangle with corners of 5 mm, and an open corner.
fn curve(closed: bool) -> Vec<Seg> {
    let line = |a: P, b: P| Seg { a, b, arc: None };
    if !closed {
        return vec![
            line([0.0, 0.0], [40.0, 0.0]),
            line([40.0, 0.0], [40.0, 30.0]),
        ];
    }
    let arc = |a: P, c: P, b: P| Seg {
        a,
        b,
        arc: Some((c, std::f64::consts::FRAC_PI_2)),
    };
    vec![
        line([5.0, 0.0], [35.0, 0.0]),
        arc([35.0, 0.0], [35.0, 5.0], [40.0, 5.0]),
        line([40.0, 5.0], [40.0, 25.0]),
        arc([40.0, 25.0], [35.0, 25.0], [35.0, 30.0]),
        line([35.0, 30.0], [5.0, 30.0]),
        arc([5.0, 30.0], [5.0, 25.0], [0.0, 25.0]),
        line([0.0, 25.0], [0.0, 5.0]),
        arc([0.0, 5.0], [5.0, 5.0], [5.0, 0.0]),
    ]
}

fn dxf(curve: &[Seg]) -> String {
    let mut s = String::from("0\nSECTION\n2\nENTITIES\n");
    for e in curve {
        match e.arc {
            None => {
                s += &format!(
                    "0\nLINE\n8\ncut\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n",
                    e.a[0], e.a[1], e.b[0], e.b[1]
                )
            }
            Some((c, sweep)) => {
                // An arc of a drawing goes counter-clockwise.
                let (a, b) = if sweep > 0.0 { (e.a, e.b) } else { (e.b, e.a) };
                let deg = |p: P| {
                    let v = sub(p, c);
                    libm::atan2(v[1], v[0]).to_degrees().rem_euclid(360.0)
                };
                s += &format!(
                    "0\nARC\n8\ncut\n10\n{}\n20\n{}\n40\n{}\n50\n{}\n51\n{}\n",
                    c[0],
                    c[1],
                    len(sub(e.a, c)),
                    deg(a),
                    deg(b)
                );
            }
        }
    }
    s + "0\nENDSEC\n0\nEOF\n"
}

/// A 2D contour along [`curve`] at two depths, 3 and 6 mm, with `control`
/// compensation, and with `passes` and `linking` added to its tables.
fn session(name: &str, closed: bool, passes: &str, linking: &str) -> Session {
    session_on(name, &curve(closed), passes, linking)
}

/// As [`session`], along `curve`.
fn session_on(name: &str, curve: &[Seg], passes: &str, linking: &str) -> Session {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("control")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    std::fs::write(dir.join("c.dxf"), dxf(curve)).unwrap();
    std::fs::write(
        dir.join("tools/shop.toml"),
        "format = \"fluut.tools/1\"\nid = \"shop\"\n[[tool]]\nid = \"flat-6\"\n\
         name = \"6 mm flat\"\nnumber = 1\nshape = \"flat\"\ndiameter = 6\n\
         flute_length = 25\n[[tool.preset]]\nmaterial = \"MDF\"\nrpm = 18000\n\
         feed = 2000\nplunge = 600\nstepover = 2.4\nstep_down = 3\n",
    )
    .unwrap();
    let text = format!(
        "format = \"fluut.project/1\"\nname = \"Control\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n\
         [[geometry]]\nid = \"g1\"\npath = \"c.dxf\"\nkind = \"dxf\"\nunit = \"mm\"\n\
         [[setup]]\nid = \"s1\"\nname = \"Top\"\nkind = \"three_axis\"\nmaterial = \"MDF\"\n\
         stock = {{ kind = \"block\", margin = [{MARGIN}, {MARGIN}, 10] }}\n\
         zero = {{ method = \"stock_top_corner\", corner = \"front_left\" }}\n\
         [[setup.toolpath]]\nid = \"t1\"\nname = \"Edge\"\ntype = \"contour_2d\"\n\
         tool = \"shop#flat-6\"\n\
         [setup.toolpath.geometry]\ndrive_curves = [{{ body = \"b-g1.1\" }}]\n\
         [setup.toolpath.heights]\nbottom = {{ ref = \"stock_top\", offset = -6 }}\n\
         [setup.toolpath.passes]\ncompensation = \"control\"\n{passes}\n\
         [setup.toolpath.linking]\n{linking}\n"
    );
    std::fs::write(dir.join("p.fluut"), text).unwrap();
    let s = Session::open(&dir.join("p.fluut"), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s
}

/// The program, or the codes of the errors.
fn program(s: &mut Session) -> Result<String, Vec<String>> {
    let r = s.calculate(&Targets::All);
    let errors: Vec<String> = r[0]
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.code.clone())
        .collect();
    if !errors.is_empty() {
        return Err(errors);
    }
    let opts = PostOptions {
        date: "2026-12-23".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (out, _) = s
        .post("fluut/linuxcnc", &builtin_store(), &opts)
        .unwrap_or_else(|e| panic!("{e:?}"));
    Ok(out.files.concat())
}

/// What is wrong with a program on the two kinds of control: they stop, the
/// tool goes nearer to the curve than its radius, or a part of the curve is
/// not cut to the full depth (looked at where `whole`: no tabs, and no inside
/// corner that the tool does not reach).
fn faults(program: &str, closed: bool, whole: bool) -> Vec<String> {
    faults_on(program, &curve(closed), whole)
}

fn faults_on(program: &str, curve: &[Seg], whole: bool) -> Vec<String> {
    let c: Vec<Seg> = curve
        .iter()
        .map(|s| {
            let by = |p: P| [p[0] + MARGIN, p[1] + MARGIN];
            Seg {
                a: by(s.a),
                b: by(s.b),
                arc: s.arc.map(|(o, w)| (by(o), w)),
            }
        })
        .collect();
    let b = blocks(program);
    assert!(b.iter().any(|b| b.side != 0.0), "no G41 or G42:\n{program}");
    let mut out = Vec::new();
    for cancel in [Cancel::NextBlock, Cancel::NextMoveInPlane] {
        let way = match run(&b, cancel) {
            Ok(w) => w,
            Err(e) => {
                out.push(format!("{cancel:?}: the control stops: {e}"));
                continue;
            }
        };
        let low = way.iter().filter(|p| p[2] < -1e-6);
        let near = low
            .map(|p| (distance(&c, [p[0], p[1]]), p))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        if near.0 < R - 0.011 {
            let deep = R - near.0;
            out.push(format!(
                "{cancel:?}: {deep:.3} mm into the part at {:?}",
                near.1
            ));
        }
        let deep: Vec<P> = way
            .iter()
            .filter(|p| p[2] < -6.0 + 1e-6)
            .map(|p| [p[0], p[1]])
            .collect();
        let mut edge = c.iter().flat_map(|s| {
            let n = (s.length() / 0.5).ceil();
            (0..=n as usize).map(move |k| s.at(k as f64 / n))
        });
        if whole && let Some(p) = edge.find(|p| !deep.iter().any(|q| len(sub(*p, *q)) < R + 0.02)) {
            out.push(format!("{cancel:?}: not cut at {p:?}"));
        }
    }
    out
}

/// Sides and directions, for a closed curve and for an open one.
fn sides() -> Vec<(bool, String)> {
    let mut v = Vec::new();
    for (closed, side) in [
        (true, "outside"),
        (true, "inside"),
        (false, "left"),
        (false, "right"),
    ] {
        for dir in ["climb", "conventional"] {
            v.push((
                closed,
                format!("side = \"{side}\"\ndirection = \"{dir}\"\n"),
            ));
        }
    }
    v
}

fn both(lead: &str) -> String {
    format!("lead_in = {lead}\nlead_out = {lead}\n")
}

/// Leads with an arc and a straight part that are longer than the tool
/// radius are what a control needs.
#[test]
fn a_control_keeps_the_tool_beside_the_curve() {
    let mut bad = Vec::new();
    for (i, (closed, side)) in sides().into_iter().enumerate() {
        for (j, more) in [
            "",
            "finishing_pass_count = 1\nfinishing_stepover = 0.5\nspring_pass_count = 1\n",
            "tabs = { mode = \"points\", points = [POINTS], width = 4, height = 2 }\n",
        ]
        .into_iter()
        .enumerate()
        {
            for (k, lead) in [
                "{ kind = \"arc\", radius = 3.01, length = 3.01 }",
                "{ kind = \"arc\", radius = 4, length = 5 }",
            ]
            .into_iter()
            .enumerate()
            {
                // Away from the start and the ends.
                let at = if closed {
                    "[20, 30, 0], [0, 15, 0]"
                } else {
                    "[20, 0, 0], [40, 15, 0]"
                };
                let more = more.replace("POINTS", at);
                let start = if closed {
                    "start_points = [[20, 0, 0]]\n"
                } else {
                    ""
                };
                let name = format!("good-{i}-{j}-{k}");
                let mut s = session(&name, closed, &format!("{side}{start}{more}"), &both(lead));
                match program(&mut s) {
                    Err(e) => bad.push(format!("{side}{more}{lead}: refused: {e:?}")),
                    Ok(p) => {
                        let whole = !more.contains("tabs") && !side.contains("left");
                        for f in faults(&p, closed, whole) {
                            bad.push(format!("{side}{more}{lead}: {f}"));
                        }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} faults:\n{}", bad.len(), bad.join("\n"));
}

/// Whatever the leads, the ramp and the start: the program is safe, or there
/// is none.
#[test]
fn a_control_never_goes_down_on_the_edge() {
    let arc = "{ kind = \"arc\", radius = 4, length = 4 }";
    let links = [
        ("default leads", String::new()),
        ("no leads", both("{ kind = \"none\" }")),
        ("arc only", both("{ kind = \"arc\", radius = 5 }")),
        (
            "arc of the tool radius",
            both("{ kind = \"arc\", radius = 3, length = 4 }"),
        ),
        (
            "small arc",
            both("{ kind = \"arc\", radius = 1, length = 5 }"),
        ),
        (
            "short straight",
            both("{ kind = \"arc\", radius = 4, length = 2.9 }"),
        ),
        ("linear", both("{ kind = \"linear\" }")),
        ("long linear", both("{ kind = \"linear\", length = 10 }")),
        (
            "no lead-in",
            format!("lead_in = {{ kind = \"none\" }}\nlead_out = {arc}\n"),
        ),
        (
            "no lead-out",
            format!("lead_in = {arc}\nlead_out = {{ kind = \"none\" }}\n"),
        ),
        (
            "arc only out",
            format!("lead_in = {arc}\nlead_out = {{ kind = \"arc\", length = 0 }}\n"),
        ),
        (
            "ramp",
            format!(
                "{}ramp = {{ kind = \"profile\", angle_deg = 5 }}\n",
                both(arc)
            ),
        ),
        (
            "big leads",
            both("{ kind = \"arc\", radius = 9, length = 12 }"),
        ),
    ];
    let mut bad = Vec::new();
    let mut made = 0;
    for (i, (closed, side)) in sides().into_iter().enumerate() {
        for (j, (name, linking)) in links.iter().enumerate() {
            for (k, more) in [
                "",
                "start_points = [[38.5, 1.5, 0]]\n",
                "max_segment_length = 2\n",
                "output_arcs = false\n",
            ]
            .into_iter()
            .enumerate()
            {
                // Climb is enough for the rest: it takes a while.
                if k > 0 && i % 2 == 1 {
                    continue;
                }
                let dir = format!("any-{i}-{j}-{k}");
                let mut s = session(&dir, closed, &format!("{side}{more}"), linking);
                if let Ok(p) = program(&mut s) {
                    made += 1;
                    for f in faults(&p, closed, false) {
                        bad.push(format!("{name}, {side}{more}: {f}"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} faults:\n{}", bad.len(), bad.join("\n"));
    assert!(made >= 16, "only {made} programs");
}

// --- whether the tool fits (#181) --------------------------------------------

const FIT: &str = "cam.contour_2d.compensation.fit";
/// Leads that a control can use.
const LEADS: &str = "{ kind = \"arc\", radius = 3.01, length = 3.01 }";

/// The outline through `points`, counter-clockwise, each corner rounded to
/// the radius beside it (0: sharp).
fn outline(points: &[(P, f64)]) -> Vec<Seg> {
    let n = points.len();
    let mut out: Vec<Seg> = Vec::new();
    let mut ends = Vec::new();
    for k in 0..n {
        let (p, r) = points[k];
        let (u, v) = (
            unit(sub(p, points[(k + n - 1) % n].0)),
            unit(sub(points[(k + 1) % n].0, p)),
        );
        let turn = libm::atan2(cross(u, v), dot(u, v));
        let t = r * libm::tan(0.5 * turn.abs());
        let (a, b) = (along(p, u, -t), along(p, v, t));
        let s = turn.signum() * r;
        let c = [a[0] - u[1] * s, a[1] + u[0] * s];
        ends.push((a, b, (r > 0.0).then_some((c, turn))));
    }
    for k in 0..n {
        let (a, b, arc) = ends[k];
        if arc.is_some() {
            out.push(Seg { a, b, arc });
        }
        let to = ends[(k + 1) % n].0;
        if len(sub(to, b)) > 1e-9 {
            out.push(Seg {
                a: b,
                b: to,
                arc: None,
            });
        }
    }
    out
}

/// Two rooms of 30 × 30 mm with a neck of `width` between them, 20 mm long.
fn rooms(width: f64) -> Vec<Seg> {
    let (lo, hi) = (15.0 - 0.5 * width, 15.0 + 0.5 * width);
    let at = [
        [0.0, 0.0],
        [30.0, 0.0],
        [30.0, lo],
        [50.0, lo],
        [50.0, 0.0],
        [80.0, 0.0],
        [80.0, 30.0],
        [50.0, 30.0],
        [50.0, hi],
        [30.0, hi],
        [30.0, 30.0],
        [0.0, 30.0],
    ];
    outline(&at.map(|p| (p, 0.0)))
}

/// A room of 40 × 30 mm with corners of radius `r`.
fn room(r: f64) -> Vec<Seg> {
    outline(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]].map(|p| (p, r)))
}

/// The first error of the toolpath, or its program.
fn refused(s: &mut Session) -> Option<fluut_model::Diagnostic> {
    let r = s.calculate(&Targets::All);
    r[0].diagnostics.iter().find(|d| d.is_error()).cloned()
}

/// Where the tool does not fit beside the path the toolpath is refused, and
/// the message gives the place.
#[test]
fn a_contour_where_the_tool_does_not_fit_is_refused() {
    let inside = "side = \"inside\"\nstart_points = [[15, 0, 0]]\n";
    // (name, curve, passes, a box that the place is in)
    let cases = [
        ("neck", rooms(5.0), "", [[30.0, 12.5], [50.0, 17.5]]),
        ("neck-hair", rooms(5.95), "", [[30.0, 12.0], [50.0, 18.0]]),
        ("small-arc", room(2.0), "", [[38.0, 0.0], [40.0, 2.0]]),
        ("tool-arc", room(3.0), "", [[37.0, 0.0], [40.0, 3.0]]),
        (
            "cut-corner",
            outline(&[
                ([0.0, 0.0], 0.0),
                ([39.0, 0.0], 0.0),
                ([40.0, 1.0], 0.0),
                ([40.0, 30.0], 0.0),
                ([0.0, 30.0], 0.0),
            ]),
            "",
            [[39.0, 0.0], [40.0, 1.0]],
        ),
        (
            "step",
            outline(&[
                ([0.0, 0.0], 0.0),
                ([25.0, 0.0], 0.0),
                ([25.0, 1.0], 0.0),
                ([40.0, 1.0], 0.0),
                ([40.0, 30.0], 0.0),
                ([0.0, 30.0], 0.0),
            ]),
            "",
            [[25.0, 0.0], [25.0, 1.0]],
        ),
        // Moves shorter than an inside corner needs.
        (
            "short-moves",
            room(0.0),
            "max_segment_length = 3.1\n",
            [[37.0, 0.0], [40.0, 3.0]],
        ),
        (
            "tab-in-corner",
            room(0.0),
            "tabs = { mode = \"points\", points = [[36, 0, 0]], width = 4, height = 2 }\n",
            [[30.0, 0.0], [40.0, 5.0]],
        ),
    ];
    let mut bad = Vec::new();
    for (name, curve, more, [lo, hi]) in cases {
        let mut s = session_on(name, &curve, &format!("{inside}{more}"), &both(LEADS));
        let Some(d) = refused(&mut s) else {
            let p = program(&mut s).unwrap();
            bad.push(format!("{name}: made; {:?}", faults_on(&p, &curve, false)));
            continue;
        };
        if d.code != FIT {
            bad.push(format!("{name}: {d:?}"));
            continue;
        }
        let at = d.message.split_once("at (").expect(&d.message).1;
        let at: Vec<f64> = at
            .split_once(')')
            .unwrap()
            .0
            .split(',')
            .map(|x| x.trim().parse().unwrap())
            .collect();
        // The places are in the frame of the Setup, with its zero at the
        // corner of the stock.
        let p = [at[0] - MARGIN, at[1] - MARGIN];
        if (0..2).any(|k| p[k] < lo[k] - 0.01 || p[k] > hi[k] + 0.01) {
            bad.push(format!("{name}: at {p:?}: {}", d.message));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The same shapes with room for the tool are made, and the control keeps
/// the tool beside the curve.
#[test]
fn a_contour_where_the_tool_fits_is_made() {
    let inside = "side = \"inside\"\nstart_points = [[15, 0, 0]]\n";
    let outside = "side = \"outside\"\nstart_points = [[15, 0, 0]]\n";
    let corner = |c: f64| {
        outline(&[
            ([0.0, 0.0], 0.0),
            ([40.0 - c, 0.0], 0.0),
            ([40.0, c], 0.0),
            ([40.0, 30.0], 0.0),
            ([0.0, 30.0], 0.0),
        ])
    };
    let mut bad = Vec::new();
    for (name, curve, passes) in [
        ("wide-neck", rooms(6.5), inside),
        ("round-room", room(4.0), inside),
        ("sharp-room", room(0.0), inside),
        ("wide-corner", corner(8.0), inside),
        ("outside-small-arc", room(1.0), outside),
        ("outside-sharp", room(0.0), outside),
        ("outside-corner", corner(1.0), outside),
        (
            "outside-rooms",
            rooms(5.0),
            "side = \"outside\"\nstart_points = [[15, 0, 0]]\n",
        ),
    ] {
        for dir in ["climb", "conventional"] {
            let mut s = session_on(
                &format!("fits-{name}-{dir}"),
                &curve,
                &format!("{passes}direction = \"{dir}\"\n"),
                &both(LEADS),
            );
            match program(&mut s) {
                Err(e) => bad.push(format!("{name} {dir}: refused: {e:?}")),
                Ok(p) => {
                    for f in faults_on(&p, &curve, false) {
                        bad.push(format!("{name} {dir}: {f}"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Arcs that are posted as short lines: a lead just wider than the tool is
/// then too narrow for it.
#[test]
fn arcs_in_short_lines_leave_room_for_the_tool() {
    let passes = "side = \"inside\"\nstart_points = [[15, 0, 0]]\noutput_arcs = false\n";
    let curve = room(4.0);
    let mut s = session_on("in-lines-tight", &curve, passes, &both(LEADS));
    let d = refused(&mut s).expect("a control would stop on the lead");
    assert_eq!(d.code, FIT, "{d:?}");
    let wide = both("{ kind = \"arc\", radius = 3.5, length = 4 }");
    let mut s = session_on("in-lines-wide", &curve, passes, &wide);
    let p = program(&mut s).unwrap();
    assert!(!p.contains("G2") || !p.contains(" I"), "arcs");
    let f = faults_on(&p, &curve, false);
    assert!(f.is_empty(), "{f:?}");
}

/// A corner that is all but straight has an arc of 0.01 mm. The program
/// rounds its ends, and then it points another way.
#[test]
fn a_tiny_move_that_rounding_turns_is_refused() {
    let curve = outline(&[
        ([0.0, 0.0], 0.0),
        ([40.0, 0.0], 0.0),
        ([40.05, 15.0], 1.5),
        ([40.0, 30.0], 0.0),
        ([0.0, 30.0], 0.0),
    ]);
    for side in ["inside", "outside"] {
        let passes = format!("side = \"{side}\"\nstart_points = [[15, 0, 0]]\n");
        let mut s = session_on(&format!("tiny-{side}"), &curve, &passes, &both(LEADS));
        let d = refused(&mut s).expect("a control can stop there");
        assert_eq!(d.code, FIT, "{d:?}");
        assert!(d.message.contains("(70.0"), "{}", d.message);
    }
}

/// Random outlines: the control runs the program with the tool beside the
/// curve, or there is no program. Where `computer` compensation keeps the
/// whole outline, most are made.
#[test]
fn random_outlines_are_safe_or_refused() {
    let mut seed = 181_u64;
    let mut r = |lo: f64, hi: f64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        lo + (hi - lo) * ((seed >> 33) as f64 / (1_u64 << 31) as f64)
    };
    let (mut bad, mut made, mut fit) = (Vec::new(), 0, 0);
    for case in 0..120 {
        // A star about the middle, the first side level and long enough for
        // the leads.
        let n = 5 + (r(0.0, 5.0) as usize);
        let mut pts: Vec<(P, f64)> = vec![([-14.0, -20.0], 0.0), ([14.0, -20.0], 0.0)];
        for k in 0..n {
            let a = -0.7 + (k as f64 + r(0.2, 0.8)) / n as f64 * (std::f64::consts::PI + 1.4);
            let (s, c) = libm::sincos(a);
            let far = r(8.0, 30.0);
            let round = if r(0.0, 1.0) < 0.5 { 0.0 } else { r(0.5, 6.0) };
            pts.push(([c * far, s * far], round));
        }
        // A corner is only as round as its sides let it be.
        let m = pts.len();
        for k in 0..m {
            let (a, b, c) = (pts[(k + m - 1) % m].0, pts[k].0, pts[(k + 1) % m].0);
            let (u, v) = (unit(sub(b, a)), unit(sub(c, b)));
            let turn = libm::atan2(cross(u, v), dot(u, v)).abs();
            let most = 0.45 * len(sub(b, a)).min(len(sub(c, b)));
            if pts[k].1 * libm::tan(0.5 * turn) > most {
                pts[k].1 = 0.0;
            }
        }
        // The model of the work zero wants the outline at 0, 0.
        let curve = outline(&pts);
        let all = (curve.iter()).flat_map(|s| (0..=64).map(|k| s.at(f64::from(k) / 64.0)));
        let low = all.fold([f64::INFINITY; 2], |a, p| [a[0].min(p[0]), a[1].min(p[1])]);
        let pts: Vec<(P, f64)> = pts.iter().map(|(p, r)| (sub(*p, low), *r)).collect();
        let curve = outline(&pts);
        let start = [-low[0], -20.0 - low[1]];
        let side = if case % 2 == 0 { "inside" } else { "outside" };
        let dir = if case % 4 < 2 {
            "climb"
        } else {
            "conventional"
        };
        let arcs = case % 3 != 2;
        let passes = format!(
            "side = \"{side}\"\ndirection = \"{dir}\"\nstart_points = [[{}, {}, 0]]\n\
             output_arcs = {arcs}\n",
            start[0], start[1]
        );
        let leads = if arcs {
            both(LEADS)
        } else {
            both("{ kind = \"arc\", radius = 3.3, length = 3.3 }")
        };
        let mut s = session_on(&format!("random-{case}"), &curve, &passes, &leads);
        match program(&mut s) {
            Ok(p) => {
                made += 1;
                for f in faults_on(&p, &curve, false) {
                    // The model of the control does not know this case.
                    if !f.contains("not modelled") {
                        bad.push(format!("{case} {side}: {f}\n  {pts:?}"));
                    }
                }
            }
            Err(e) => {
                // The way of the tool is made for every path that fits.
                assert!(
                    e.iter().all(|c| c != "cam.internal.path"),
                    "{case}: {pts:?}"
                );
                fit += usize::from(e.iter().any(|c| c == FIT));
            }
        }
    }
    assert!(bad.is_empty(), "{} faults:\n{}", bad.len(), bad.join("\n"));
    assert!(made >= 15 && fit >= 10, "{made} made, {fit} do not fit");
}

/// The radius that is entered at the machine is not known here.
#[test]
fn the_toolpath_says_what_radius_the_machine_may_have() {
    let code = "cam.contour_2d.compensation.radius";
    for (kind, told) in [("control", true), ("wear", false), ("computer", false)] {
        let mut s = session("radius", true, "", &both(LEADS));
        let file = s.dir.join("p.fluut");
        let text = std::fs::read_to_string(&file).unwrap();
        let text = text.replace("\"control\"", &format!("\"{kind}\""));
        std::fs::write(&file, text).unwrap();
        s = Session::open(&file, &[]).unwrap();
        let r = s.calculate(&Targets::All);
        let d = &r[0].diagnostics;
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let found = d.iter().find(|d| d.code == code);
        assert_eq!(found.is_some(), told, "{kind}: {d:?}");
        if let Some(d) = found {
            assert!(d.message.contains("3 mm"), "{}", d.message);
            // Round a square corner in straight lines (#206).
            assert!(d.message.contains("1.26 mm farther out"), "{}", d.message);
        }
    }
}

/// The simulation has the tool where the control moves it (#197): a good part
/// has no gouge, and nothing is said of one.
#[test]
fn the_simulation_has_the_tool_beside_the_path() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/block");
    for kind in ["control", "computer"] {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("control-sim-{kind}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        for e in std::fs::read_dir(sample.join("tools")).unwrap() {
            let e = e.unwrap();
            std::fs::copy(e.path(), dir.join("tools").join(e.file_name())).unwrap();
        }
        std::fs::copy(sample.join("block.step"), dir.join("block.step")).unwrap();
        // The cut round the block, without tabs and ramps.
        let text = std::fs::read_to_string(sample.join("block.fluut")).unwrap();
        let (head, cut) = text.split_at(text.find("id   = \"t3\"").unwrap());
        let cut: Vec<&str> = cut
            .lines()
            .filter(|l| !l.trim_start().starts_with("tabs") && !l.trim_start().starts_with("ramp"))
            .collect();
        let cut = cut
            .join("\n")
            .replace(
                "step_down = 5.0",
                &format!("step_down = 5.0\n    compensation = \"{kind}\""),
            )
            .replace("radius = 4, length = 2", "radius = 4, length = 4");
        std::fs::write(dir.join("p.fluut"), format!("{head}{cut}\n")).unwrap();
        let mut s = Session::open(&dir.join("p.fluut"), &[]).unwrap();
        for r in s.calculate(&Targets::All) {
            let e: Vec<_> = r.diagnostics.iter().filter(|d| d.is_error()).collect();
            assert!(e.is_empty(), "{kind}: {e:?}");
        }
        let settings = SimSettings {
            error: 0.25,
            ..SimSettings::default()
        };
        let r = s.simulate("s1", &settings, &Quiet).unwrap();
        let on = |code: &str| {
            let is = |d: &&fluut_model::Diagnostic| {
                d.code == code && d.toolpath.as_deref() == Some("t3")
            };
            r.diagnostics.iter().find(is).cloned()
        };
        for code in ["sim.gouge", "sim.control", "sim.rapid_in_stock"] {
            assert_eq!(on(code), None, "{kind}");
        }
    }
}

/// The tool of a contour with `control` is beside the path, and the part
/// beside it still stands (#193). A small tool that goes down there next must
/// not count on the big tool having been there.
#[test]
fn a_later_toolpath_knows_that_the_part_beside_the_path_still_stands() {
    let mut deepest = Vec::new();
    // On the part, 1.2 mm inside the edge, and in the slot that is cut.
    let all = ["control", "computer"].map(|k| [(k, -1.2), (k, 3.0)]);
    for (kind, offset) in all.concat() {
        let name = format!("after-{kind}-{offset}");
        let passes = "side = \"outside\"\nstart_points = [[20, 0, 0]]\n";
        let s = session(&name, true, passes, &both(LEADS));
        let file = s.dir.join("p.fluut");
        let tools = s.dir.join("tools/shop.toml");
        drop(s);
        let text = std::fs::read_to_string(&tools).unwrap();
        let small = "[[tool]]\nid = \"flat-1\"\nname = \"1 mm flat\"\nnumber = 2\n\
                     shape = \"flat\"\ndiameter = 1\nflute_length = 8\n\
                     shank_diameter = 3\noverall_length = 40\n[[tool.preset]]\n\
                     material = \"MDF\"\nrpm = 18000\nfeed = 500\nplunge = 200\n\
                     stepover = 0.4\nstep_down = 6\n";
        std::fs::write(&tools, format!("{text}{small}")).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let next = format!(
            "[[setup.toolpath]]\nid = \"t2\"\nname = \"Groove\"\ntype = \"trace\"\n\
                    tool = \"shop#flat-1\"\n[setup.toolpath.geometry]\n\
                    drive_curves = [{{ body = \"b-g1.1\" }}]\n[setup.toolpath.heights]\n\
                    top = {{ ref = \"stock_top\", offset = -5 }}\n\
                    bottom = {{ ref = \"stock_top\", offset = -6 }}\n\
                    [setup.toolpath.passes]\nside_offset = {offset}\n"
        );
        let text = text.replace("\"control\"", &format!("\"{kind}\""));
        std::fs::write(&file, format!("{text}\n{next}")).unwrap();
        let mut s = Session::open(&file, &[]).unwrap();
        for r in s.calculate(&Targets::All) {
            let bad: Vec<_> = r.diagnostics.iter().filter(|d| d.is_error()).collect();
            assert!(bad.is_empty(), "{kind}: {bad:?}");
        }
        let r = s.result("t2").unwrap();
        let low = r
            .segments()
            .filter(|s| (s.motion()).is_some_and(|m| m.motion == fluut_path::Motion::Rapid))
            .filter_map(|s| s.end().map(|e| e.xyz.z()))
            .fold(f64::INFINITY, f64::min);
        deepest.push((kind, offset, low));
    }
    // The stock top is Z 0, and the part is as high as the stock.
    let right = |d: &&(&str, f64, f64)| (d.1 < 0.0) == (d.2 >= 0.0);
    let bad: Vec<_> = deepest.iter().filter(|d| !right(d)).collect();
    assert!(bad.is_empty(), "rapids go down to {bad:?}");
}

/// A session of [`curve`] with the compensation `kind`, its file changed by
/// `edit`, calculated.
fn changed(name: &str, kind: &str, edit: &dyn Fn(String) -> String) -> (Session, Vec<String>) {
    let passes = "side = \"outside\"\nstart_points = [[20, 0, 0]]\n";
    let s = session(&format!("{name}-{kind}"), true, passes, &both(LEADS));
    let file = s.dir.join("p.fluut");
    drop(s);
    let text = std::fs::read_to_string(&file).unwrap();
    let text = edit(text.replace("\"control\"", &format!("\"{kind}\"")));
    std::fs::write(&file, text).unwrap();
    let mut s = Session::open(&file, &[]).unwrap();
    let r = s.calculate(&Targets::All);
    let codes = r[0].diagnostics.iter().map(|d| d.code.clone()).collect();
    (s, codes)
}

/// Every post that writes G41 or G42 takes the tool up before the control
/// takes the offset back (#198): on the two kinds of control nothing goes
/// sideways at depth, also with low links between the passes.
#[test]
fn every_post_goes_up_before_it_ends_the_compensation() {
    use fluut_post::builtin::BUILTIN_POSTS;
    let mut with = Vec::new();
    for retract in ["full", "minimum", "stay_down"] {
        let passes = "side = \"outside\"\nstart_points = [[20, 0, 0]]\n";
        let linking = format!("{}retract = \"{retract}\"\n", both(LEADS));
        let mut s = session(&format!("posts-{retract}"), true, passes, &linking);
        program(&mut s).unwrap();
        for (id, _) in BUILTIN_POSTS {
            let opts = PostOptions {
                date: "2026-12-24".into(),
                time: "12:00:00".into(),
                notes: String::new(),
            };
            let Ok((out, _)) = s.post(id, &builtin_store(), &opts) else {
                continue;
            };
            let p = out.files.concat();
            if !p.contains("G41") && !p.contains("G42") {
                continue;
            }
            with.push(id);
            let bad = faults(&p, true, true);
            assert!(bad.is_empty(), "{id}, {retract}: {bad:?}\n{p}");
        }
    }
    with.sort_unstable();
    with.dedup();
    println!("{with:?}");
    assert!(with.len() >= 5, "{with:?}");
}

/// A clamp nearer to the edge than the tool is wide, and farther than its
/// radius, is in the way of the tool beside the path (#197).
#[test]
fn a_clamp_beside_the_path_is_found() {
    for kind in ["control", "computer"] {
        for (gap, met) in [(4.5, true), (6.5, false)] {
            let edit = |t: String| {
                let clamp = format!(
                    "kind = \"three_axis\"\nfixtures = [{{ kind = \"clamp\", \
                     min = [{}, 40, -10], max = [{}, 50, 2] }}]",
                    MARGIN - gap - 10.0,
                    MARGIN - gap
                );
                t.replace("kind = \"three_axis\"", &clamp)
            };
            let (mut s, codes) = changed(&format!("clamp-{gap}"), kind, &edit);
            let told = codes.iter().any(|c| c == "cam.fixture.cut");
            assert_eq!(told, met, "{kind}, {gap} mm: {codes:?}");
            let r = s.simulate("s1", &SimSettings::default(), &Quiet).unwrap();
            let told = r.diagnostics.iter().any(|d| d.code == "sim.fixture");
            assert_eq!(told, met, "{kind}, {gap} mm: {:?}", r.diagnostics);
        }
    }
}

/// The travel holds the tool beside the path, not only the path (#197): the
/// curve is 40 mm wide, and the way of the tool 46 mm.
#[test]
fn the_travel_counts_the_tool_radius() {
    for kind in ["control", "computer"] {
        for (travel, short) in [(43.0, true), (47.0, false)] {
            let name = format!("travel-{travel}");
            let machine = |t: String| t.replace("fluut/generic-3axis-router@1", "shop/m@1");
            let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join("control")
                .join(format!("{name}-{kind}"));
            let edit = |t: String| {
                std::fs::create_dir_all(dir.join("machines")).unwrap();
                let m = format!(
                    "format = \"fluut.machine/1\"\nid = \"shop/m\"\nversion = \"1.0\"\n\
                     name = \"Shop router\"\npost = \"fluut/linuxcnc@1\"\nhomed = true\n\
                     [travel]\nx = [0, {travel}]\n"
                );
                std::fs::write(dir.join("machines/m.machine.toml"), m).unwrap();
                machine(t)
            };
            let (mut s, _) = changed(&name, kind, &edit);
            let opts = PostOptions {
                date: "2026-12-24".into(),
                time: "12:00:00".into(),
                notes: String::new(),
            };
            let found = match s.post("fluut/linuxcnc", &builtin_store(), &opts) {
                Ok(_) => Vec::new(),
                Err(d) => d.into_iter().map(|d| d.code).collect(),
            };
            let told = found.iter().any(|c| c == "setup.travel.span");
            assert_eq!(told, short, "{kind}, {travel} mm: {found:?}");
        }
    }
}

/// The stock after `control` is the one after `computer` (#197), but for the
/// leads, which start from another path.
#[test]
fn the_simulated_stock_is_that_of_the_computer() {
    let left = ["control", "computer"].map(|kind| {
        let (mut s, _) = changed("stock", kind, &|t| t);
        let r = s.simulate("s1", &SimSettings::default(), &Quiet).unwrap();
        let d = r.sim.stock_final();
        let g = &d.grids[2];
        let mut out = Vec::new();
        for j in 0..g.nv {
            for i in 0..g.nu {
                let p = g.ray_origin(d, i, j);
                let lead = p.y < MARGIN && (p.x - MARGIN - 20.0).abs() < 14.0;
                let length: f32 = g.ray(i, j).iter().map(|s| s.hi - s.lo).sum();
                out.push(if lead { 0.0 } else { length });
            }
        }
        out
    });
    assert_eq!(left[0].len(), left[1].len());
    let other = left[0].iter().zip(&left[1]);
    let other = other.filter(|(a, b)| (**a - **b).abs() > 0.01).count();
    // Rays on the very edge of the cut may fall on either side.
    assert!(other * 1000 < left[0].len(), "{other} of {}", left[0].len());
}

/// The way that the checks and the simulation take is the one of the model of
/// the control above, which reads the program (#197).
#[test]
fn the_way_of_the_tool_is_that_of_the_control() {
    use fluut_cam::control::{Back, moved};
    use fluut_path::linearize;
    for (n, (closed, side)) in sides().into_iter().enumerate() {
        let start = if closed {
            "start_points = [[20, 0, 0]]\n"
        } else {
            ""
        };
        let name = format!("way-{n}");
        let mut s = session(&name, closed, &format!("{side}{start}"), &both(LEADS));
        let b = blocks(&program(&mut s).unwrap_or_else(|e| panic!("{side}: {e:?}")));
        let result = s.result("t1").unwrap();
        for (back, cancel) in [
            (Back::High, vec![Cancel::NextMoveInPlane]),
            (Back::Low, vec![Cancel::NextMoveInPlane, Cancel::NextBlock]),
        ] {
            let m = moved(&result, R, 0.01, back).unwrap();
            assert_eq!(m.of.len(), m.result.segments().count());
            assert_eq!(m.result.passes().len(), result.passes().len());
            assert!(m.of.is_sorted());
            let lines: Vec<[[f64; 3]; 2]> = (m.result.segments())
                .flat_map(|s| linearize(s, 0.002))
                .map(|l| [l.start(), l.end()].map(|p| p.unwrap().xyz))
                .map(|l| l.map(|p| [p.x(), p.y(), p.z()]))
                .collect();
            for cancel in cancel {
                let way = run(&b, cancel).unwrap();
                // The highest part of a line within reach: the tool there may
                // be as low, never lower (`Low`), or is as low (`High`).
                for q in way.iter().filter(|q| q[2] < -0.01) {
                    let near = |l: &&[[f64; 3]; 2]| {
                        let d: [f64; 3] = std::array::from_fn(|k| l[1][k] - l[0][k]);
                        let e: [f64; 3] = std::array::from_fn(|k| q[k] - l[0][k]);
                        let flat = d[0] * d[0] + d[1] * d[1];
                        let all = flat + d[2] * d[2];
                        let of = |t: f64| -> [f64; 3] {
                            std::array::from_fn(|k| e[k] - d[k] * t.clamp(0.0, 1.0))
                        };
                        if back == Back::High {
                            let o = of(dot3(e, d) / all);
                            return dot3(o, o) < 0.02 * 0.02;
                        }
                        let t = if flat > 0.0 {
                            (e[0] * d[0] + e[1] * d[1]) / flat
                        } else {
                            0.0
                        };
                        let o = of(t);
                        o[0] * o[0] + o[1] * o[1] < 0.02 * 0.02 && o[2] > -0.02
                    };
                    assert!(
                        lines.iter().find(near).is_some(),
                        "{side} {back:?} {cancel:?}: not at {q:?}"
                    );
                }
            }
        }
    }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
