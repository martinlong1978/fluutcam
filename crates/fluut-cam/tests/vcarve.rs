// SPDX-License-Identifier: MIT OR Apache-2.0

//! `engrave` with cleared flat areas, a border, a start depth and lines
//! (#146, D19 §4.5). What a tool cuts is measured on the finished path, with
//! the shape of the tool, and compared with the drawing.

mod support;

use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_cam::stock::LayeredStock;
use fluut_cam::strategy::FlatOf;
use fluut_cam::{Generated, StrategyInput, calculate};
use fluut_geom::{Curve3, Interval, Point2, Point3, UnitVec3};
use fluut_model::project::{SetupKind, Toolpath};
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_model::{Diagnostic, Severity};
use fluut_path::Segment;
use support::cam::*;
use support::parts::Rng;

const TOP: f64 = 20.0;

/// Closed or open lines of points.
type Drawing = Vec<(Vec<[f64; 2]>, bool)>;

fn closed(l: &[Vec<[f64; 2]>]) -> Drawing {
    l.iter().map(|l| (l.clone(), true)).collect()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// A wire body of the lines at a height.
fn wire_body(id: &str, d: &Drawing, z: f64) -> SetupBody {
    let mut curves = Vec::new();
    for (l, closed) in d {
        let n = if *closed { l.len() } else { l.len() - 1 };
        for i in 0..n {
            let at = |p: [f64; 2]| Point3::new(p[0], p[1], z);
            let (a, b) = (at(l[i]), at(l[(i + 1) % l.len()]));
            curves.push(fluut_topo::WireCurve {
                curve: Curve3::line(a, UnitVec3::new(b - a).unwrap()),
                range: Interval {
                    lo: 0.0,
                    hi: a.distance(b),
                },
            });
        }
    }
    SetupBody {
        id: id.into(),
        geom: BodyGeom::Wire(fluut_topo::WireBody {
            lost: Vec::new(),
            looks: Vec::new(),
            numbers: Vec::new(),
            name: id.into(),
            tol_model: 1e-6,
            curves,
        }),
    }
}

/// `d` as the body `b-w`, and `border` as `b-b`.
fn drawn(d: &Drawing, border: &Drawing) -> SetupGeometry {
    let mut bodies = vec![wire_body("b-w", d, TOP)];
    if !border.is_empty() {
        bodies.push(wire_body("b-b", border, TOP));
    }
    SetupGeometry { bodies }
}

fn stock() -> Stock {
    Stock::new([-60.0, -60.0, 0.0], [160.0, 160.0, TOP])
}

fn v(angle: f64, tip: f64) -> Tool {
    let src = format!(
        "format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"v\"\nshape = \"v\"\n\
         diameter = 20\nhalf_angle_deg = {}\ntip_diameter = {tip}\nflute_length = 40\n\
         [[tool.preset]]\nmaterial = \"MDF\"\nrpm = 18000\nfeed = 1500\nplunge = 500\n",
        0.5 * angle
    );
    ToolLibrary::parse(&src).unwrap().0.tools.remove(0)
}

fn path(geometry: &str, more: &str) -> Toolpath {
    let g = format!("[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n{geometry}");
    tp("engrave", "v", &format!("{g}{more}"))
}

fn result(
    g: &SetupGeometry,
    t: &Toolpath,
    tool: &Tool,
    before: Option<&LayeredStock>,
) -> Result<Generated, Vec<Diagnostic>> {
    calculate(&input_of(g, t, tool, stock(), before)).map_err(|e| e.diagnostics())
}

fn made(g: &SetupGeometry, t: &Toolpath, tool: &Tool, before: Option<&LayeredStock>) -> Generated {
    result(g, t, tool, before).unwrap_or_else(|e| panic!("{e:?}"))
}

fn error(g: &SetupGeometry, t: &Toolpath, tool: &Tool) -> Vec<String> {
    let e = result(g, t, tool, None).expect_err("an error");
    let e = e.into_iter().filter(Diagnostic::is_error);
    e.map(|d| d.code).collect()
}

/// The straight moves of the tip that can cut, arcs in short pieces.
fn tips(r: &Generated) -> Vec<[[f64; 3]; 2]> {
    let xyz = |p: Point3| [p.x(), p.y(), p.z()];
    let mut out = Vec::new();
    for s in r.result.segments() {
        if s.motion()
            .is_none_or(|m| m.motion == fluut_path::Motion::Rapid)
        {
            continue;
        }
        match s {
            Segment::Line { .. } => out.push([xyz(start(s)), xyz(end(s))]),
            _ => {
                for l in fluut_path::linearize(s, 1e-4) {
                    out.push([xyz(start(&l)), xyz(end(&l))]);
                }
            }
        }
    }
    out
}

/// How low a V tool cuts at `q`: the least height of its cone over it.
fn cut_at(tips: &[[[f64; 3]; 2]], q: [f64; 2], rt: f64, tan: f64) -> f64 {
    let mut low = f64::INFINITY;
    for [a, b] in tips {
        let at = |t: f64| {
            let p: [f64; 3] = std::array::from_fn(|k| a[k] + t * (b[k] - a[k]));
            let far = libm::hypot(p[0] - q[0], p[1] - q[1]);
            p[2] + (far - rt).max(0.0) / tan
        };
        // No lower than this anywhere on the move.
        let mid = libm::hypot(0.5 * (a[0] + b[0]) - q[0], 0.5 * (a[1] + b[1]) - q[1]);
        let half = 0.5 * libm::hypot(a[0] - b[0], a[1] - b[1]);
        if a[2].min(b[2]) + (mid - half - rt).max(0.0) / tan >= low.min(TOP) {
            continue;
        }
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

/// The distance to the nearest line, and whether the point is in the shape:
/// inside an odd number of closed lines.
fn place(d: &Drawing, q: [f64; 2]) -> (f64, bool) {
    let (mut near, mut odd) = (f64::INFINITY, false);
    for (l, _) in d {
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

/// What a V-carving must leave, at points all over the drawing and close to
/// its lines: outside of the shape nothing is cut, inside it no point is
/// lower than its wall or the floor, and none is higher than the wall and the
/// ridges allow. Returns the highest ridge found on the floor.
///
/// In a sharp corner a flat tip leaves what it cannot reach, so walls are
/// looked at from above for a pointed one only.
fn carved(d: &Drawing, tips: &[[[f64; 3]; 2]], rt: f64, tan: f64, deep: f64, what: &str) -> f64 {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut points: Vec<[f64; 2]> = Vec::new();
    for (l, _) in d {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            for k in 0..2 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(a[k]);
            }
            let e = [b[0] - a[0], b[1] - a[1]];
            let len = libm::hypot(e[0], e[1]);
            let n = [-e[1] / len, e[0] / len];
            for t in [0.02, 0.21, 0.5, 0.83, 0.98] {
                for off in [-0.5, -0.03, 0.03, 0.2, 0.7] {
                    points.push([a[0] + t * e[0] + off * n[0], a[1] + t * e[1] + off * n[1]]);
                }
            }
        }
    }
    let n = 29;
    for i in 0..=n {
        for j in 0..=n {
            points.push([
                lo[0] - 1.0 + (hi[0] - lo[0] + 2.0) * f64::from(i) / f64::from(n),
                lo[1] - 1.0 + (hi[1] - lo[1] + 2.0) * f64::from(j) / f64::from(n),
            ]);
        }
    }
    let mut ridge: f64 = 0.0;
    for q in points {
        let (near, inside) = place(d, q);
        let z = cut_at(tips, q, rt, tan);
        // The curves are followed within the tolerance.
        let slack = 0.012 / tan + 0.002;
        if !inside {
            assert!(
                z >= TOP - slack,
                "{what}\n{q:?}, {near} outside, is cut to {z}"
            );
            continue;
        }
        let wall = TOP - (near / tan).min(deep);
        assert!(
            z >= wall - slack,
            "{what}\n{q:?}, {near} inside, is cut to {z}, not {wall}"
        );
        // A flat tip does not reach into the corners of the floor.
        if near / tan >= deep {
            if near < deep * tan + rt {
                continue;
            }
            ridge = ridge.max(z - wall);
        } else if rt == 0.0 {
            // On the wall.
            assert!(
                z <= wall + slack,
                "{what}\n{q:?}, {near} inside, is left at {z}, not {wall}"
            );
        }
    }
    ridge
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A star of random corners, sometimes with an island.
fn random_shape(rng: &mut Rng) -> Vec<Vec<[f64; 2]>> {
    let ring = |rng: &mut Rng, lo: f64, hi: f64, n: usize| -> Vec<[f64; 2]> {
        let turn = rng.at(0.0, 1.0);
        (0..n)
            .map(|j| {
                let a = std::f64::consts::TAU * (j as f64 + turn) / n as f64;
                let r = rng.at(lo, hi);
                let (s, c) = libm::sincos(a);
                [r2(r * c), r2(r * s)]
            })
            .collect()
    };
    let size = rng.at(3.0, 16.0);
    let n = 3 + rng.pick(7);
    let n = if rng.chance(0.3) { 5 } else { n };
    let mut out = vec![ring(rng, 0.55 * size, size, n.max(4))];
    if size > 9.0 && rng.chance(0.5) {
        let n = 3 + rng.pick(3);
        out.push(ring(rng, 0.7, 0.2 * size, n));
    }
    out
}

/// The letters "AT": sharp corners, narrow strokes and a hole.
fn letters() -> Vec<Vec<[f64; 2]>> {
    vec![
        vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [5.6, 5.0],
            [12.4, 5.0],
            [14.0, 0.0],
            [18.0, 0.0],
            [11.0, 22.0],
            [7.0, 22.0],
        ],
        vec![[6.8, 8.5], [11.2, 8.5], [9.0, 15.5]],
        vec![
            [27.0, 0.0],
            [31.5, 0.0],
            [31.5, 18.0],
            [39.0, 18.0],
            [39.0, 22.0],
            [19.5, 22.0],
            [19.5, 18.0],
            [27.0, 18.0],
        ],
    ]
}

/// The edge at the surface is the drawing, sharp corners included; nothing is
/// deeper than the largest depth; and the V tool alone leaves a floor with
/// ridges of the height that the settings say, s being the stepover: at most
/// (s/2 − Rt) / tan α between straight passes, and less than (s − Rt) / tan α
/// where they turn a sharp corner.
#[test]
fn a_carving_agrees_with_its_drawing() {
    let mut floors = 0;
    let mut ratio = Vec::new();
    for case in 0..60 {
        let mut rng = Rng::new(146 + case);
        let d = if case < 6 {
            letters()
        } else {
            random_shape(&mut rng)
        };
        let d = closed(&d);
        let angle: f64 = rng.of(&[30.0, 60.0, 90.0, 120.0]);
        let rt = if rng.chance(0.6) { 0.0 } else { 0.25 };
        let deep = r2(rng.at(0.4, 4.0));
        let step = rng.of(&["", "step_down = 0.7\n"]);
        let stepover = rng.of(&["", "stepover = 0.6\n"]);
        let what = format!("case {case}: {angle}° {rt} deep {deep} {step}{stepover}{d:?}");
        let tan = libm::tan((0.5 * angle).to_radians());
        let passes = format!("[passes]\nmax_depth = {deep}\n{step}{stepover}");
        let t = path("", &passes);
        let tool = v(angle, 2.0 * rt);
        let r = made(&drawn(&d, &Vec::new()), &t, &tool, None);
        assert!(codes(&r).is_empty(), "{what}\n{:?}", r.diagnostics);
        let tips = tips(&r);
        let high = carved(&d, &tips, rt, tan, deep, &what);
        let s = match stepover {
            "" => 1.7 * rt + 0.2 * tan,
            _ => 0.6,
        };
        let (ridge, corner) = ((0.5 * s - rt) / tan, (s - rt) / tan);
        assert!(
            high <= corner + 0.02,
            "{what}\nridges of {high}, not {ridge}"
        );
        if rt == 0.0 && high > 0.0 {
            ratio.push(high / ridge);
        }
        floors += usize::from(high > 0.0);
    }
    assert!(floors > 25, "{floors}");
    ratio.sort_by(f64::total_cmp);
    println!("ridges against the settings: {ratio:.2?}");
    assert!(ratio[ratio.len() / 2] < 1.2, "{ratio:?}");
}

/// With `clear_flat = false` the flat area stays, and the message says where.
#[test]
fn a_flat_area_that_is_left_is_told_with_its_places() {
    let d = closed(&[rect(0.0, 0.0, 30.0, 20.0), rect(50.0, 0.0, 2.0, 30.0)]);
    let g = drawn(&d, &Vec::new());
    let t = path("", "[passes]\nmax_depth = 3\nclear_flat = false\n");
    let r = made(&g, &t, &v(90.0, 0.0), None);
    assert_eq!(codes(&r), ["cam.engrave.flat_area"]);
    let at = &r.diagnostics[0].marks.places;
    assert_eq!(at.len(), 1, "{at:?}");
    assert!((at[0][0] - 15.0).abs() < 12.0 && (at[0][1] - 10.0).abs() < 7.0);
    assert!((at[0][2] - (TOP - 3.0)).abs() < 1e-9);
    // The V tool goes round it, as before.
    let q = cut_at(&tips(&r), [15.0, 10.0], 0.0, 1.0);
    assert!(q > TOP - 1e-6, "{q}");
    // Where the V tool clears it there is nothing to say.
    let t = path("", "[passes]\nmax_depth = 3\n");
    assert!(codes(&made(&g, &t, &v(90.0, 0.0), None)).is_empty());
}

/// With `rest_from` the V tool clears only what a tool before it left, and
/// all of that: here an end mill that fits in one of two places.
#[test]
fn the_v_tool_clears_what_is_left() {
    let wide = rect(0.0, 0.0, 40.0, 30.0);
    // The floor of the slot is 4 mm wide: too narrow for the end mill.
    let slot = rect(60.0, 0.0, 10.0, 30.0);
    let d = closed(&[wide, slot]);
    let g = drawn(&d, &Vec::new());
    let deep = 3.0;
    let cleared = tp(
        "pocket_2d",
        "f6",
        "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n[heights]\n\
         bottom = { ref = \"stock_top\", offset = -3 }\n[passes]\nstock_to_leave = 3\n\
         stock_to_leave_axial = 0\n",
    );
    let mill = run(&g, &cleared, stock());
    let whole = LayeredStock::planar(&stock().aabb());
    let left = after(&whole, &mill, "f6");
    let tool = v(90.0, 0.0);
    let run = |rest: &str, st: &LayeredStock| {
        let t = path(rest, "[passes]\nmax_depth = 3\nstepover = 0.5\n");
        made(&g, &t, &tool, Some(st))
    };
    let all = run("", &left);
    let rest = run("rest_from = \"previous\"\n", &left);
    let length = |r: &Generated| -> f64 {
        let t = tips(r);
        t.iter()
            .map(|[a, b]| libm::hypot(a[0] - b[0], a[1] - b[1]))
            .sum()
    };
    assert!(
        length(&rest) < 0.5 * length(&all),
        "{} {}",
        length(&rest),
        length(&all)
    );
    // Both tools together leave the floor clean, corners included.
    let v_tips = tips(&rest);
    let mill_tips = tips(&mill);
    for (x0, y0, w, h) in [(0.0, 0.0, 40.0, 30.0), (60.0, 0.0, 10.0, 30.0)] {
        for i in 0..=40 {
            for j in 0..=40 {
                let q = [
                    x0 + 3.0 + (w - 6.0) * f64::from(i) / 40.0,
                    y0 + 3.0 + (h - 6.0) * f64::from(j) / 40.0,
                ];
                let by_v = cut_at(&v_tips, q, 0.0, 1.0);
                // A flat end: nearer than its radius it is at the height of
                // the tip.
                let by_mill = cut_at(&mill_tips, q, 2.999, 1e-9);
                let z = by_v.min(by_mill);
                assert!(z >= TOP - deep - 1e-6, "{q:?}: {z}");
                assert!(z <= TOP - deep + 0.26, "{q:?}: {z}");
            }
        }
    }
    // Nothing before it: it clears everything.
    let none = run("rest_from = \"previous\"\n", &whole);
    assert!((length(&none) - length(&all)).abs() < 1e-6);
}

/// The toolpath of an end mill that clears the flat areas of `v`.
fn clearing(v: &Toolpath, tool: &Tool, mill: &str) -> Toolpath {
    let (deep, foot) = fluut_cam::strategy::flat_depth(v, tool).unwrap();
    let mut t = tp(
        "pocket_2d",
        mill,
        &format!(
            "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n[heights]\n\
             bottom = {{ ref = \"stock_top\", offset = {:?} }}\n[passes]\n\
             stock_to_leave = {foot:?}\nstock_to_leave_axial = 0\n",
            -deep
        ),
    );
    t.id = "t~1".into();
    t
}

fn cleared(
    g: &SetupGeometry,
    t: &Toolpath,
    mill: &Tool,
    of: (&Toolpath, &Tool),
    before: Option<&LayeredStock>,
) -> Result<Generated, Vec<Diagnostic>> {
    let (toolpath, tool) = of;
    let input = StrategyInput {
        flat_of: Some(FlatOf { toolpath, tool }),
        inlay: None,
        ..input_of(g, t, mill, stock(), before)
    };
    calculate(&input).map_err(|e| e.diagnostics())
}

/// An end mill never comes nearer to the edge than the foot of the wall,
/// also on its way down, and the floor is that of the V tool.
#[test]
fn an_end_mill_keeps_off_the_walls_of_the_flat_area() {
    let mut cut = 0;
    for case in 0..40 {
        let mut rng = Rng::new(9146 + case);
        let d = closed(&random_shape(&mut rng));
        let angle: f64 = rng.of(&[30.0, 60.0, 90.0]);
        let deep = r2(rng.at(0.4, 3.0));
        let mill = rng.of(&["f3", "f6"]);
        let what = format!("case {case}: {angle}° deep {deep} {mill} {d:?}");
        let tan = libm::tan((0.5 * angle).to_radians());
        let v_tool = v(angle, 0.2);
        let v_path = path("", &format!("[passes]\nmax_depth = {deep}\n"));
        let g = drawn(&d, &Vec::new());
        let end = tool(mill);
        let r = cleared(
            &g,
            &clearing(&v_path, &v_tool, mill),
            &end,
            (&v_path, &v_tool),
            None,
        );
        let r = r.unwrap_or_else(|e| panic!("{what}\n{e:?}"));
        for [a, b] in tips(&r) {
            for k in 0..=8 {
                let t = f64::from(k) / 8.0;
                let p: [f64; 3] = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
                assert!(p[2] >= TOP - deep - 1e-9, "{what}\n{p:?}");
                if p[2] >= TOP {
                    continue;
                }
                let (near, inside) = place(&d, [p[0], p[1]]);
                let free = near - end.radius();
                assert!(
                    inside && free >= deep * tan - 0.012,
                    "{what}\n{p:?}: {free}"
                );
                cut += 1;
            }
        }
    }
    assert!(cut > 1000, "{cut}");
}

/// What the end mill clears is the region of the V tool, with its border, and
/// its errors are those of the V tool.
#[test]
fn an_end_mill_clears_inside_the_border() {
    let d = closed(&[rect(0.0, 0.0, 10.0, 10.0)]);
    let g = drawn(&d, &closed(&[rect(-20.0, -20.0, 50.0, 50.0)]));
    let tool_v = v(90.0, 0.0);
    let t = path(
        "border = { curves = [{ body = \"b-b\" }] }\n",
        "[passes]\nmax_depth = 2\n",
    );
    let c = clearing(&t, &tool_v, "f6");
    let r = cleared(&g, &c, &tool("f6"), (&t, &tool_v), None).unwrap();
    assert!(codes(&r).is_empty(), "{:?}", r.diagnostics);
    let at = tips(&r);
    let z = |x: f64, y: f64| cut_at(&at, [x, y], 2.999, 1e-9);
    assert!((z(-10.0, 5.0) - (TOP - 2.0)).abs() < 1e-6);
    assert!(z(5.0, 5.0) > TOP);
    // An open border: the same message as from the V tool, on this toolpath.
    let open = vec![(vec![[-5.0, -5.0], [15.0, -5.0], [15.0, 15.0]], false)];
    let e = cleared(&drawn(&d, &open), &c, &tool("f6"), (&t, &tool_v), None).unwrap_err();
    assert_eq!(e[0].code, "cam.engrave.border.open");
    assert_eq!(e[0].toolpath.as_deref(), Some("t~1"));
    // Up to the edge of the shape it would cut the walls away.
    let mut near = c.clone();
    near.params.set("passes.stock_to_leave", None).unwrap();
    let e = cleared(&g, &near, &tool("f6"), (&t, &tool_v), None);
    assert_eq!(e.unwrap_err()[0].severity, Severity::Error);
}

/// Raised letters: the border less the shape is carved, and the letters stay.
#[test]
fn a_border_carves_round_the_shape() {
    let tool = v(60.0, 0.0);
    let tan = libm::tan(30f64.to_radians());
    let frame = rect(-8.0, -8.0, 60.0, 38.0);
    let both: Vec<Vec<[f64; 2]>> = std::iter::once(frame.clone()).chain(letters()).collect();
    let g = drawn(&closed(&letters()), &closed(&[frame]));
    let passes = "[passes]\nmax_depth = 1.5\nstepover = 0.4\n";
    let t = path("border = { curves = [{ body = \"b-b\" }] }\n", passes);
    let r = made(&g, &t, &tool, None);
    assert!(codes(&r).is_empty(), "{:?}", r.diagnostics);
    let by_curves = tips(&r);
    carved(&closed(&both), &by_curves, 0.0, tan, 1.5, "curves");
    // The same as the frame drawn as an outline round the letters.
    let hand = made(
        &drawn(&closed(&both), &Vec::new()),
        &path("", passes),
        &tool,
        None,
    );
    assert_eq!(by_curves, tips(&hand));
    // By a distance: nothing is cut further away than it.
    let t = path("border = { distance = 5 }\n", passes);
    let r = made(&g, &t, &tool, None);
    let tips = tips(&r);
    let d = closed(&letters());
    for i in 0..=60 {
        for j in 0..=40 {
            let q = [-9.0 + f64::from(i), -9.0 + f64::from(j)];
            let (near, inside) = place(&d, q);
            let z = cut_at(&tips, q, 0.0, tan);
            if inside || near > 5.0 {
                assert!(z >= TOP - 0.03, "{q:?}, {near}: {z}");
            } else {
                let wall = |by: f64| TOP - (by / tan).min(1.5);
                assert!(z >= wall(near) - 0.03, "{q:?}, {near}: {z}");
                // The outer edge is no nearer than this.
                let high = wall(near.min(5.0 - near)) + 0.4;
                assert!(z <= high, "{q:?}, {near}: {z}, not {high}");
            }
        }
    }
}

#[test]
fn a_border_that_does_not_go_round_the_shape_is_refused() {
    let tool = v(60.0, 0.0);
    let t = path(
        "border = { curves = [{ body = \"b-b\" }] }\n",
        "[passes]\nmax_depth = 1\n",
    );
    let shape = closed(&[rect(0.0, 0.0, 10.0, 10.0)]);
    for (border, code) in [
        // Beside it, inside it, across it, and the same.
        (
            closed(&[rect(30.0, 0.0, 10.0, 10.0)]),
            "cam.engrave.border.outside",
        ),
        (
            closed(&[rect(2.0, 2.0, 3.0, 3.0)]),
            "cam.engrave.border.outside",
        ),
        (
            closed(&[rect(5.0, 5.0, 20.0, 20.0)]),
            "cam.geometry.chains_cross",
        ),
        (
            closed(&[rect(0.0, 0.0, 10.0, 10.0)]),
            "cam.engrave.border.outside",
        ),
        (
            vec![(vec![[-5.0, -5.0], [15.0, -5.0], [15.0, 15.0]], false)],
            "cam.engrave.border.open",
        ),
    ] {
        assert_eq!(
            error(&drawn(&shape, &border), &t, &tool),
            [code],
            "{border:?}"
        );
    }
}

/// An open curve is one line, at the depth or the width that is given.
#[test]
fn open_curves_are_lines() {
    let line = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 15.0]];
    let d = vec![(line, false)];
    let g = drawn(&d, &Vec::new());
    let tool = v(60.0, 0.4);
    let tan = libm::tan(30f64.to_radians());
    for (passes, deep) in [
        ("line_depth = 0.8\n", 0.8),
        ("line_width = 1.6\n", 0.6 / tan),
        ("line_width = 1.6\nstep_down = 0.4\n", 0.6 / tan),
    ] {
        let r = made(&g, &path("", &format!("[passes]\n{passes}")), &tool, None);
        assert!(codes(&r).is_empty(), "{passes}: {:?}", r.diagnostics);
        let t = tips(&r);
        let low = t
            .iter()
            .flatten()
            .map(|p| p[2])
            .fold(f64::INFINITY, f64::min);
        assert!((low - (TOP - deep)).abs() < 1e-9, "{passes}: {low}");
        // Its width at the surface, on both sides.
        let half = 0.2 + deep * tan;
        for x in [1.0, 9.0, 18.0] {
            for side in [-1.0, 1.0] {
                let z = |by: f64| cut_at(&t, [x, side * (half + by)], 0.2, tan);
                assert!(z(-0.01) < TOP && z(0.01) >= TOP, "{passes}");
            }
        }
    }
    // Without either it is an error, as an open outline is.
    assert_eq!(
        error(&g, &path("", ""), &tool),
        ["cam.pocket_2d.region.open"]
    );
}

/// Closed curves are shapes and open ones lines, in one toolpath, each with
/// its own depth. With `lines = "all"` a closed curve is a line too.
#[test]
fn closed_curves_are_shapes_unless_all_are_lines() {
    let mut d = closed(&[rect(0.0, 0.0, 20.0, 20.0)]);
    // Through the square and past it: lines may cross everything.
    d.push((vec![[-10.0, 10.0], [30.0, 10.0]], false));
    d.push((vec![[25.0, -5.0], [25.0, 25.0]], false));
    let g = drawn(&d, &Vec::new());
    let tool = v(90.0, 0.0);
    let run = |more: &str| {
        let p = format!("[passes]\nmax_depth = 3\nline_depth = 0.5\n{more}");
        let r = made(&g, &path("", &p), &tool, None);
        assert!(codes(&r).is_empty(), "{:?}", r.diagnostics);
        tips(&r)
    };
    let t = run("");
    let z = |t: &[[[f64; 3]; 2]], x: f64, y: f64| cut_at(t, [x, y], 0.0, 1.0);
    assert!((z(&t, 10.0, 5.0) - (TOP - 3.0)).abs() < 0.11);
    assert!((z(&t, -5.0, 10.0) - (TOP - 0.5)).abs() < 1e-6);
    assert!((z(&t, 25.0, 3.0) - (TOP - 0.5)).abs() < 1e-6);
    let t = run("lines = \"all\"\n");
    assert!(z(&t, 10.0, 5.0) >= TOP);
    assert!((z(&t, 0.0, 5.0) - (TOP - 0.5)).abs() < 1e-6);
    assert!((z(&t, 10.0, 20.0) - (TOP - 0.5)).abs() < 1e-6);
    // A step down does not repeat what is at its depth.
    let passes = |t: &[[[f64; 3]; 2]]| {
        let at = |p: &[f64; 3]| (p[0] + 5.0).abs() < 1e-9 || (p[1] - 10.0).abs() < 1e-9;
        let on = t.iter().filter(|[a, b]| at(a) && at(b) && a[0] != b[0]);
        on.filter(|[a, b]| a[0].min(b[0]) < -9.0).count()
    };
    assert_eq!(passes(&run("step_down = 0.5\n")), 1);
}

/// An outline with a small gap is meant to be closed. As a line it would be
/// a groove along the edge and not the shape.
#[test]
fn an_outline_with_a_gap_is_told() {
    let tool = v(90.0, 0.0);
    let gap = |g: f64| {
        let l = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0], [0.0, g]];
        let g = drawn(&vec![(l, false)], &Vec::new());
        codes(&made(
            &g,
            &path("", "[passes]\nline_depth = 0.5\n"),
            &tool,
            None,
        ))
    };
    assert_eq!(gap(0.5), ["cam.engrave.nearly_closed"]);
    assert!(gap(6.0).is_empty());
}

/// The surface moves down and the walls keep their angle.
#[test]
fn a_start_depth_moves_the_carving_down() {
    let d = closed(&letters());
    let g = drawn(&d, &Vec::new());
    let tool = v(60.0, 0.0);
    let of = |heights: &str| {
        let t = path(
            "",
            &format!("[heights]\n{heights}[passes]\nmax_depth = 1.5\n"),
        );
        tips(&made(&g, &t, &tool, None))
    };
    // The moves that cut, without the ways down to them.
    let low = |t: Vec<[[f64; 3]; 2]>, top: f64| -> Vec<[[f64; 3]; 2]> {
        t.into_iter()
            .filter(|[a, b]| a[2].max(b[2]) <= top + 1e-9)
            .collect()
    };
    let (a, b) = (
        low(of(""), TOP),
        low(
            of("top = { ref = \"stock_top\", offset = -2 }\n"),
            TOP - 2.0,
        ),
    );
    assert!(a.len() > 20);
    assert_eq!(a.len(), b.len());
    for (p, q) in a.iter().flatten().zip(b.iter().flatten()) {
        for k in 0..3 {
            let by = if k == 2 { 2.0 } else { 0.0 };
            assert!((p[k] - q[k] - by).abs() < 1e-9, "{p:?} {q:?}");
        }
    }
}

/// Material above the start depth is cut by the cone, which gets wider
/// upwards: also a pocket with upright walls right on the edge is too small.
#[test]
fn material_above_the_start_depth_is_told() {
    let d = closed(&[rect(0.0, 0.0, 30.0, 20.0)]);
    let g = drawn(&d, &Vec::new());
    let tool = v(60.0, 0.0);
    let whole = LayeredStock::planar(&stock().aabb());
    let pocket = |leave: f64| {
        let t = tp(
            "pocket_2d",
            "f3",
            &format!(
                "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n[heights]\n\
                 bottom = {{ ref = \"stock_top\", offset = -2 }}\n[passes]\n\
                 stock_to_leave = {leave}\nstock_to_leave_axial = 0\n"
            ),
        );
        after(&whole, &run(&g, &t, stock()), "f3")
    };
    let told = |st: &LayeredStock, more: &str| {
        let h = "[heights]\ntop = { ref = \"stock_top\", offset = -2 }\n";
        let t = path("", &format!("{h}[passes]\nmax_depth = 1\n{more}"));
        codes(&made(&g, &t, &tool, Some(st)))
    };
    let code = "cam.engrave.start_not_cleared";
    assert_eq!(told(&whole, ""), [code]);
    assert_eq!(told(&pocket(0.0), ""), [code]);
    // 2 · tan 30° is 1.155: with that room there is nothing in the way.
    assert!(told(&pocket(-1.25), "").is_empty());
    // At the top of the stock there is never anything above.
    let t = path("", "[passes]\nmax_depth = 1\n");
    assert!(codes(&made(&g, &t, &tool, Some(&whole))).is_empty());
    // For lines too.
    let l = drawn(&vec![(vec![[5.0, 5.0], [25.0, 5.0]], false)], &Vec::new());
    let h = "[heights]\ntop = { ref = \"stock_top\", offset = -2 }\n[passes]\nline_depth = 1\n";
    let told = |st| codes(&made(&l, &path("", h), &tool, Some(st)));
    assert_eq!(told(&whole), [code]);
    assert!(told(&pocket(0.0)).is_empty());
}

/// Very narrow strokes and shapes that never come to the largest depth have
/// no floor, whatever tools there are for it.
#[test]
fn narrow_shapes_have_no_floor() {
    let d = closed(&[rect(0.0, 0.0, 40.0, 0.3), rect(0.0, 5.0, 40.0, 3.0)]);
    let tool = v(60.0, 0.0);
    let tan = libm::tan(30f64.to_radians());
    let r = made(
        &drawn(&d, &Vec::new()),
        &path("", "[passes]\nmax_depth = 6\n"),
        &tool,
        None,
    );
    assert!(codes(&r).is_empty());
    let t = tips(&r);
    let low = t
        .iter()
        .flatten()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min);
    assert!((low - (TOP - 1.5 / tan)).abs() < 1e-9, "{low}");
    carved(&d, &t, 0.0, tan, 6.0, "narrow");
}

/// Off a Sheet nothing else stops a cut below the stock.
#[test]
fn a_carving_below_the_stock_is_told() {
    let d = closed(&[rect(0.0, 0.0, 30.0, 20.0)]);
    let g = drawn(&d, &Vec::new());
    let tool = v(60.0, 0.0);
    let s = Stock::new([-60.0, -60.0, TOP - 4.0], [160.0, 160.0, TOP]);
    let told = |deep: f64, kind| {
        let t = path("", &format!("[passes]\nmax_depth = {deep}\n"));
        let input = StrategyInput {
            setup_kind: kind,
            ..input_of(&g, &t, &tool, s, None)
        };
        codes(&calculate(&input).unwrap_or_else(|e| panic!("{e:?}")))
    };
    assert!(told(4.0, SetupKind::ThreeAxis).is_empty());
    assert_eq!(told(4.1, SetupKind::ThreeAxis), ["cam.engrave.below_stock"]);
    assert_eq!(told(4.1, SetupKind::Indexed), ["cam.engrave.below_stock"]);
    // On a Sheet the finished path is looked at by the session.
    assert!(told(4.1, SetupKind::Sheet).is_empty());
}

/// Copies of a curve count once: a shape stays a shape, and a line is not cut
/// twice.
#[test]
fn curves_that_are_there_twice_count_once() {
    let tool = v(90.0, 0.0);
    let line = (vec![[0.0, 0.0], [20.0, 0.0]], false);
    let g = |d: Drawing| drawn(&d, &Vec::new());
    let t = path("", "[passes]\nline_depth = 0.5\n");
    let two = made(&g(vec![line.clone(), line.clone()]), &t, &tool, None);
    assert_eq!(codes(&two), ["cam.geometry.chains_double"]);
    let one = made(&g(vec![line]), &t, &tool, None);
    assert_eq!(tips(&two), tips(&one));
    let square = (rect(0.0, 0.0, 9.0, 9.0), true);
    let t = path("", "[passes]\nlines = \"all\"\nline_depth = 0.5\n");
    let two = made(&g(vec![square.clone(), square.clone()]), &t, &tool, None);
    assert_eq!(codes(&two), ["cam.geometry.chains_double"]);
    assert_eq!(tips(&two), tips(&made(&g(vec![square]), &t, &tool, None)));
}

/// Without a middle height for two shapes of one region there is no wall.
#[test]
fn shapes_in_a_border_lie_at_one_height() {
    let g = SetupGeometry {
        bodies: vec![
            wire_body("b-w", &closed(&[rect(0.0, 0.0, 9.0, 9.0)]), TOP),
            wire_body("b-x", &closed(&[rect(20.0, 0.0, 9.0, 9.0)]), TOP - 2.0),
        ],
    };
    let t = |border: &str| {
        tp(
            "engrave",
            "v",
            &format!(
                "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}, {{ body = \"b-x\" }}]\n{border}\
                 [heights]\ntop = {{ ref = \"selection\", offset = 0 }}\n[passes]\nmax_depth = 1\n"
            ),
        )
    };
    let tool = v(90.0, 0.0);
    assert!(result(&g, &t(""), &tool, None).is_ok());
    let e = error(&g, &t("border = { distance = 3 }\n"), &tool);
    assert_eq!(e, ["cam.engrave.border.heights"]);
}

/// Distances of points from one another, so that a change of the helper is
/// seen.
#[test]
fn the_helpers_measure_right() {
    let tips = [[[0.0, 0.0, TOP - 2.0], [10.0, 0.0, TOP - 2.0]]];
    assert!((cut_at(&tips, [5.0, 1.0], 0.0, 1.0) - (TOP - 1.0)).abs() < 1e-9);
    assert!((cut_at(&tips, [5.0, 1.0], 0.5, 1.0) - (TOP - 1.5)).abs() < 1e-9);
    let (near, inside) = place(&closed(&[rect(0.0, 0.0, 10.0, 10.0)]), [2.0, 5.0]);
    assert!(inside && (near - 2.0).abs() < 1e-12);
    let _ = Point2::new(0.0, 0.0);
}
