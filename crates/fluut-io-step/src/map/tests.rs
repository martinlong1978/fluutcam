// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::parse::parse;
use fluut_topo::check;
use std::fmt::Write;

/// Builds DATA-section text with sequential entity ids.
#[derive(Default)]
struct Step {
    text: String,
    next: u64,
}

impl Step {
    fn add(&mut self, body: &str) -> u64 {
        self.next += 1;
        let _ = writeln!(self.text, "#{}={body};", self.next);
        self.next
    }

    fn point(&mut self, p: [f64; 3]) -> u64 {
        self.add(&format!(
            "CARTESIAN_POINT('',({:?},{:?},{:?}))",
            p[0], p[1], p[2]
        ))
    }

    fn dir(&mut self, d: [f64; 3]) -> u64 {
        self.add(&format!("DIRECTION('',({:?},{:?},{:?}))", d[0], d[1], d[2]))
    }

    fn placement(&mut self, o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> u64 {
        let (o, z, x) = (self.point(o), self.dir(z), self.dir(x));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"))
    }

    fn file(&self, unit: &str) -> String {
        format!(
            "ISO-10303-21;HEADER;FILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));ENDSEC;DATA;\n{}\
             #9001=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{}),#9002);\n\
             #9002=(GEOMETRIC_REPRESENTATION_CONTEXT(3) \
             GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#9005)) \
             GLOBAL_UNIT_ASSIGNED_CONTEXT((#9003,#9004)) REPRESENTATION_CONTEXT('',''));\n\
             #9003={unit};\n\
             #9004=(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.));\n\
             #9005=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#9003,'','');\n\
             ENDSEC;END-ISO-10303-21;",
            self.text, self.next
        )
    }
}

const MM: &str = "(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))";

/// The unit cube with some edges running against their loops, so that
/// ORIENTED_EDGE and EDGE_CURVE senses both matter.
fn cube_step(size: f64) -> Step {
    let mut s = Step::default();
    let corner = |i: u32| {
        [
            (i & 1) as f64 * size,
            ((i >> 1) & 1) as f64 * size,
            ((i >> 2) & 1) as f64 * size,
        ]
    };
    let mut verts = Vec::new();
    for i in 0..8 {
        let p = s.point(corner(i));
        verts.push(s.add(&format!("VERTEX_POINT('',#{p})")));
    }
    let faces: [([u32; 4], [f64; 3]); 6] = [
        ([0, 2, 3, 1], [0.0, 0.0, -1.0]),
        ([4, 5, 7, 6], [0.0, 0.0, 1.0]),
        ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
        ([2, 6, 7, 3], [0.0, 1.0, 0.0]),
        ([0, 4, 6, 2], [-1.0, 0.0, 0.0]),
        ([1, 3, 7, 5], [1.0, 0.0, 0.0]),
    ];
    let mut edges: BTreeMap<(u32, u32), (u64, u32)> = BTreeMap::new();
    let mut face_ids = Vec::new();
    for (cyc, n) in &faces {
        let mut oes = Vec::new();
        for j in 0..4 {
            let (a, b) = (cyc[j], cyc[(j + 1) % 4]);
            let key = (a.min(b), a.max(b));
            let (ec, start) = *edges.entry(key).or_insert_with(|| {
                // Edge curves alternate between running with and against
                // their line; the line always runs low → high vertex.
                let (lo, hi) = (corner(key.0), corner(key.1));
                let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
                let p = s.point(lo);
                let dd = s.dir(d);
                let v = s.add(&format!("VECTOR('',#{dd},{size:?})"));
                let line = s.add(&format!("LINE('',#{p},#{v})"));
                let same = (key.0 + key.1) % 2 == 0;
                let (vs, ve) = if same { (key.0, key.1) } else { (key.1, key.0) };
                let id = s.add(&format!(
                    "EDGE_CURVE('',#{},#{},#{line},.{}.)",
                    verts[vs as usize],
                    verts[ve as usize],
                    if same { "T" } else { "F" }
                ));
                (id, vs)
            });
            let o = if start == a { "T" } else { "F" };
            oes.push(s.add(&format!("ORIENTED_EDGE('',*,*,#{ec},.{o}.)")));
        }
        let list = oes
            .iter()
            .map(|i| format!("#{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let lp = s.add(&format!("EDGE_LOOP('',({list}))"));
        let bound = s.add(&format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        let o = corner(cyc[0]);
        let x = {
            let b = corner(cyc[1]);
            [b[0] - o[0], b[1] - o[1], b[2] - o[2]]
        };
        let pl = s.placement(o, *n, x);
        let plane = s.add(&format!("PLANE('',#{pl})"));
        face_ids.push(s.add(&format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)")));
    }
    let list = face_ids
        .iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let shell = s.add(&format!("CLOSED_SHELL('',({list}))"));
    s.add(&format!("MANIFOLD_SOLID_BREP('cube',#{shell})"));
    s
}

fn map_one(src: &str) -> MappedBody {
    let m = parse(src.as_bytes()).unwrap();
    let mut bodies = map_bodies(&m);
    assert_eq!(bodies.len(), 1);
    bodies.pop().unwrap()
}

#[test]
fn cube_maps_and_is_valid() {
    let b = map_one(&cube_step(10.0).file(MM));
    assert_eq!(b.body.name, "cube");
    assert!(b.body.lost.is_empty(), "{:?}", b.body.lost);
    assert_eq!(
        (
            b.body.vertices.len(),
            b.body.edges.len(),
            b.body.faces.len()
        ),
        (8, 12, 6)
    );
    assert_eq!(check(&b.body, b.body.tol_model), vec![]);
    assert_eq!(b.units.uncertainty_mm, Some(1e-6));
}

#[test]
fn inch_cube_is_scaled() {
    let inch = "(CONVERSION_BASED_UNIT('INCH',#9006) LENGTH_UNIT() NAMED_UNIT(*));\n\
                #9006=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#9007);\n\
                #9007=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))";
    let b = map_one(&cube_step(1.0).file(inch));
    let far = b
        .body
        .vertices
        .iter()
        .map(|v| v.p.x() + v.p.y() + v.p.z())
        .fold(0.0, f64::max);
    assert!((far - 3.0 * 25.4).abs() < 1e-9, "{far}");
    assert_eq!(check(&b.body, 1e-6), vec![]);
}

#[test]
fn flipped_orientation_is_caught() {
    // Turning one ORIENTED_EDGE around breaks its loop and the manifold
    // rule, so the check sees the combined senses.
    let src = cube_step(10.0).file(MM);
    let at = src.find("ORIENTED_EDGE").unwrap();
    let end = at + src[at..].find(';').unwrap();
    let seg = &src[at..end];
    let new = if seg.contains(".T.") {
        seg.replace(".T.", ".F.")
    } else {
        seg.replace(".F.", ".T.")
    };
    let mut flipped = src.clone();
    flipped.replace_range(at..end, &new);
    let b = map_one(&flipped);
    assert!(!check(&b.body, 1e-6).is_empty());
}

const CTX2: &str = "(GEOMETRIC_REPRESENTATION_CONTEXT(2) PARAMETRIC_REPRESENTATION_CONTEXT() \
                    REPRESENTATION_CONTEXT('2D SPACE',''))";

impl Step {
    /// A 2-D `LINE` through `p` along `d`, as the curve of a `PCURVE` on `surf`.
    fn pcurve_line(&mut self, surf: u64, p: [f64; 2], d: [f64; 2], mag: f64) -> u64 {
        let pt = self.add(&format!("CARTESIAN_POINT('',({:?},{:?}))", p[0], p[1]));
        let dir = self.add(&format!("DIRECTION('',({:?},{:?}))", d[0], d[1]));
        let v = self.add(&format!("VECTOR('',#{dir},{mag:?})"));
        let l = self.add(&format!("LINE('',#{pt},#{v})"));
        let ctx = self.add(CTX2);
        let rep = self.add(&format!("DEFINITIONAL_REPRESENTATION('',(#{l}),#{ctx})"));
        self.add(&format!("PCURVE('',#{surf},#{rep})"))
    }
}

/// A closed cylinder with a seam. With `pcurves = Some(swapped)` the side
/// face's edges carry p-curves, the seam's two in either order.
fn cylinder_step(pcurves: Option<bool>) -> Step {
    let mut s = Step::default();
    let (r, h) = (5.0, 10.0);
    let tau = std::f64::consts::TAU;
    let ax0 = s.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let ax1 = s.placement([0.0, 0.0, h], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let cyl = s.add(&format!("CYLINDRICAL_SURFACE('',#{ax0},{r:?})"));
    let pa = s.point([r, 0.0, 0.0]);
    let pb = s.point([r, 0.0, h]);
    let va = s.add(&format!("VERTEX_POINT('',#{pa})"));
    let vb = s.add(&format!("VERTEX_POINT('',#{pb})"));
    let mut c0 = s.add(&format!("CIRCLE('',#{ax0},{r:?})"));
    let mut c1 = s.add(&format!("CIRCLE('',#{ax1},{r:?})"));
    let sp = s.point([r, 0.0, 0.0]);
    let sd = s.dir([0.0, 0.0, 1.0]);
    let sv = s.add(&format!("VECTOR('',#{sd},1.)"));
    let mut sl = s.add(&format!("LINE('',#{sp},#{sv})"));
    if let Some(swapped) = pcurves {
        let p0 = s.pcurve_line(cyl, [0.0, 0.0], [1.0, 0.0], 1.0);
        c0 = s.add(&format!("SURFACE_CURVE('',#{c0},(#{p0}),.CURVE_3D.)"));
        let p1 = s.pcurve_line(cyl, [0.0, h], [1.0, 0.0], 1.0);
        c1 = s.add(&format!("SURFACE_CURVE('',#{c1},(#{p1}),.CURVE_3D.)"));
        let mut a = s.pcurve_line(cyl, [0.0, 0.0], [0.0, 1.0], 1.0);
        let mut b = s.pcurve_line(cyl, [tau, 0.0], [0.0, 1.0], 1.0);
        if swapped {
            std::mem::swap(&mut a, &mut b);
        }
        sl = s.add(&format!("SEAM_CURVE('',#{sl},(#{a},#{b}),.CURVE_3D.)"));
    }
    let e0 = s.add(&format!("EDGE_CURVE('',#{va},#{va},#{c0},.T.)"));
    let e1 = s.add(&format!("EDGE_CURVE('',#{vb},#{vb},#{c1},.T.)"));
    let e2 = s.add(&format!("EDGE_CURVE('',#{va},#{vb},#{sl},.T.)"));
    let oe = |s: &mut Step, e: u64, o: bool| {
        s.add(&format!(
            "ORIENTED_EDGE('',*,*,#{e},.{}.)",
            if o { "T" } else { "F" }
        ))
    };
    let side = [
        oe(&mut s, e0, true),
        oe(&mut s, e2, true),
        oe(&mut s, e1, false),
        oe(&mut s, e2, false),
    ];
    let bottom = oe(&mut s, e0, false);
    let top = oe(&mut s, e1, true);
    let loop_of = |s: &mut Step, oes: &[u64]| {
        let l = oes
            .iter()
            .map(|i| format!("#{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let lp = s.add(&format!("EDGE_LOOP('',({l}))"));
        s.add(&format!("FACE_OUTER_BOUND('',#{lp},.T.)"))
    };
    let side_b = loop_of(&mut s, &side);
    let bottom_b = loop_of(&mut s, &[bottom]);
    let top_b = loop_of(&mut s, &[top]);
    let down = s.placement([0.0; 3], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
    let pl0 = s.add(&format!("PLANE('',#{down})"));
    let pl1 = s.add(&format!("PLANE('',#{ax1})"));
    let f0 = s.add(&format!("ADVANCED_FACE('',(#{side_b}),#{cyl},.T.)"));
    let f1 = s.add(&format!("ADVANCED_FACE('',(#{bottom_b}),#{pl0},.T.)"));
    let f2 = s.add(&format!("ADVANCED_FACE('',(#{top_b}),#{pl1},.T.)"));
    let sh = s.add(&format!("CLOSED_SHELL('',(#{f0},#{f1},#{f2}))"));
    s.add(&format!("MANIFOLD_SOLID_BREP('cyl',#{sh})"));
    s
}

/// Start and end (u, v) of coedge `c` in its direction of travel.
fn uv_ends(b: &BrepBody, c: u32) -> (fluut_geom::Point2, fluut_geom::Point2) {
    let ce = &b.coedges[c as usize];
    let r = b.edges[ce.edge as usize].range;
    let pc = b.pcurves[c as usize].as_ref().unwrap();
    let (p, q) = (pc.eval(r.lo), pc.eval(r.hi));
    if ce.forward { (p, q) } else { (q, p) }
}

/// The side face's loop closes in (u, v) and its seam coedges are one
/// period apart.
fn assert_side_loop(b: &BrepBody) {
    let side = &b.loops[b.faces[0].loops[0] as usize].coedges;
    for i in 0..4 {
        let (_, e) = uv_ends(b, side[i]);
        let (s, _) = uv_ends(b, side[(i + 1) % 4]);
        assert!(e.distance(s) < 1e-9, "joint {i}: {e:?} {s:?}");
    }
    let (a, _) = uv_ends(b, side[1]);
    let (c, _) = uv_ends(b, side[3]);
    assert!(((a.x() - c.x()).abs() - std::f64::consts::TAU).abs() < 1e-9);
}

#[test]
fn cylinder_with_seam() {
    let b = map_one(&cylinder_step(None).file(MM));
    assert_eq!(check(&b.body, 1e-6), vec![]);
    let circle = &b.body.edges[0];
    assert!((circle.range.length() - std::f64::consts::TAU).abs() < 1e-12);
    // No p-curves in the file: all projected, exactly.
    let st = &b.pcurves;
    assert_eq!(
        (st.coedges, st.given, st.exact, st.within_tol),
        (6, 0, 6, 6)
    );
    assert_side_loop(&b.body);
}

#[test]
fn file_pcurves_are_used_and_seams_follow_the_loop() {
    for swapped in [false, true] {
        let b = map_one(&cylinder_step(Some(swapped)).file(MM));
        let st = &b.pcurves;
        assert!(st.failures.is_empty(), "{:?}", st.failures);
        assert_eq!((st.given, st.exact, st.within_tol), (4, 2, 6), "{st:?}");
        assert_eq!(b.pcurves_rejected, 0);
        assert_side_loop(&b.body);
    }
}

/// A 10 mm square in the plane z = 0 whose edges carry p-curves, the first
/// with `pc0 = (point, direction, magnitude)`.
fn square_step(pc0: ([f64; 2], [f64; 2], f64)) -> Step {
    let mut s = Step::default();
    let ax = s.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let plane = s.add(&format!("PLANE('',#{ax})"));
    let c = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let vs: Vec<u64> = c
        .iter()
        .map(|p| {
            let pt = s.point([p[0], p[1], 0.0]);
            s.add(&format!("VERTEX_POINT('',#{pt})"))
        })
        .collect();
    let mut oes = Vec::new();
    for i in 0..4 {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        let d = [(b[0] - a[0]) / 10.0, (b[1] - a[1]) / 10.0];
        let pt = s.point([a[0], a[1], 0.0]);
        let dir = s.dir([d[0], d[1], 0.0]);
        let v = s.add(&format!("VECTOR('',#{dir},1.)"));
        let line = s.add(&format!("LINE('',#{pt},#{v})"));
        let pc = if i == 0 {
            s.pcurve_line(plane, pc0.0, pc0.1, pc0.2)
        } else {
            s.pcurve_line(plane, a, d, 1.0)
        };
        let sc = s.add(&format!("SURFACE_CURVE('',#{line},(#{pc}),.CURVE_3D.)"));
        let ec = s.add(&format!(
            "EDGE_CURVE('',#{},#{},#{sc},.T.)",
            vs[i],
            vs[(i + 1) % 4]
        ));
        oes.push(s.add(&format!("ORIENTED_EDGE('',*,*,#{ec},.T.)")));
    }
    let l = oes
        .iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let lp = s.add(&format!("EDGE_LOOP('',({l}))"));
    let bound = s.add(&format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
    let f = s.add(&format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"));
    let sh = s.add(&format!("OPEN_SHELL('',(#{f}))"));
    s.add(&format!("SHELL_BASED_SURFACE_MODEL('sq',(#{sh}))"));
    s
}

#[test]
fn file_pcurve_with_another_parameter_is_reparametrised() {
    // Magnitude 10: the p-curve's parameter is a tenth of the edge's.
    let b = map_one(&square_step(([0.0, 0.0], [1.0, 0.0], 10.0)).file(MM));
    assert_eq!((b.pcurves.given, b.pcurves.within_tol), (4, 4));
    assert_eq!(b.pcurves_rejected, 0);
    let pc = b.body.pcurves[0].as_ref().unwrap();
    assert!(pc.eval(7.0).distance(fluut_geom::Point2::new(7.0, 0.0)) < 1e-9);
}

#[test]
fn wrong_file_pcurve_is_replaced() {
    // The first p-curve is 1 mm off its edge.
    let b = map_one(&square_step(([0.0, 1.0], [1.0, 0.0], 1.0)).file(MM));
    assert_eq!(b.pcurves_rejected, 1);
    let st = &b.pcurves;
    assert_eq!((st.given, st.exact, st.within_tol), (3, 1, 4), "{st:?}");
    let pc = b.body.pcurves[0].as_ref().unwrap();
    assert!(pc.eval(3.0).distance(fluut_geom::Point2::new(3.0, 0.0)) < 1e-9);
}

#[test]
fn cube_pcurves_are_projected() {
    let b = map_one(&cube_step(10.0).file(MM));
    let st = &b.pcurves;
    assert_eq!((st.coedges, st.exact, st.within_tol), (24, 24, 24));
    assert!(st.max_dev < 1e-12);
}

#[test]
fn closed_bspline_edge_spans_the_curve() {
    let mut s = Step::default();
    let pts: Vec<u64> = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [0.0, 0.0],
    ]
    .iter()
    .map(|p| s.point([p[0], p[1], 0.0]))
    .collect();
    let list = pts
        .iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let c = s.add(&format!(
        "B_SPLINE_CURVE_WITH_KNOTS('',3,({list}),.UNSPECIFIED.,.T.,.F.,(4,1,4),(0.,0.5,1.),.UNSPECIFIED.)"
    ));
    let v = s.add(&format!("VERTEX_POINT('',#{})", pts[0]));
    let e = s.add(&format!("EDGE_CURVE('',#{v},#{v},#{c},.T.)"));
    let oe = s.add(&format!("ORIENTED_EDGE('',*,*,#{e},.T.)"));
    let lp = s.add(&format!("EDGE_LOOP('',(#{oe}))"));
    let fb = s.add(&format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
    let ax = s.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let pl = s.add(&format!("PLANE('',#{ax})"));
    let f = s.add(&format!("ADVANCED_FACE('',(#{fb}),#{pl},.T.)"));
    let sh = s.add(&format!("OPEN_SHELL('',(#{f}))"));
    s.add(&format!("SHELL_BASED_SURFACE_MODEL('',(#{sh}))"));
    let b = map_one(&s.file(MM));
    let r = b.body.edges[0].range;
    assert_eq!((r.lo, r.hi), (0.0, 1.0));
}

#[test]
fn unsupported_surface_skips_face() {
    let src = cube_step(10.0).file(MM);
    let i = src.find("PLANE('',").unwrap();
    let mut s = src.clone();
    s.replace_range(i..i + 5, "WEIRD");
    let b = map_one(&s);
    assert_eq!(b.body.faces.len(), 5);
    let [lost] = &b.body.lost[..] else {
        panic!("{:?}", b.body.lost)
    };
    assert_eq!(lost.kind, LostKind::Face);
    assert!(lost.why.contains("WEIRD"), "{lost:?}");
    // A corner of the face, which is the first one: z = 0.
    assert_eq!(lost.at.unwrap().z(), 0.0);
}

#[test]
fn closed_bspline_edge_spans_its_domain() {
    // A closed quadratic B-spline (a rounded square) as one edge of a
    // planar face, with one vertex where it closes.
    let mut s = Step::default();
    let ax = s.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let plane = s.add(&format!("PLANE('',#{ax})"));
    let pts = [
        [5.0, 0.0],
        [5.0, 5.0],
        [-5.0, 5.0],
        [-5.0, -5.0],
        [5.0, -5.0],
        [5.0, 0.0],
    ];
    let ids: Vec<String> = pts
        .iter()
        .map(|p| format!("#{}", s.point([p[0], p[1], 0.0])))
        .collect();
    let bs = s.add(&format!(
        "B_SPLINE_CURVE_WITH_KNOTS('',2,({}),.UNSPECIFIED.,.T.,.F.,(3,1,1,1,3),(0.,0.25,0.5,0.75,1.),.UNSPECIFIED.)",
        ids.join(",")
    ));
    let v = s.add(&format!("VERTEX_POINT('',{})", ids[0]));
    let ec = s.add(&format!("EDGE_CURVE('',#{v},#{v},#{bs},.T.)"));
    let oe = s.add(&format!("ORIENTED_EDGE('',*,*,#{ec},.T.)"));
    let lp = s.add(&format!("EDGE_LOOP('',(#{oe}))"));
    let bound = s.add(&format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
    let f = s.add(&format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"));
    let sh = s.add(&format!("OPEN_SHELL('',(#{f}))"));
    s.add(&format!("SHELL_BASED_SURFACE_MODEL('loop',(#{sh}))"));
    let b = map_one(&s.file(MM));
    let r = b.body.edges[0].range;
    assert_eq!((r.lo, r.hi), (0.0, 1.0));
    assert_eq!(b.pcurves.within_tol, 1, "{:?}", b.pcurves);
}

/// A sphere face bounded only by `FACE_BOUND`s: a small circle round the
/// pole (the outer loop) and a hole on the equator that is wider in 3-D,
/// listed first.
fn sphere_bounds_step() -> Step {
    let r = 10.0f64;
    let (lat, ang) = (80f64.to_radians(), 30f64.to_radians());
    let mut s = Step::default();
    let circle = |s: &mut Step, o: [f64; 3], z: [f64; 3], x: [f64; 3], rad: f64| {
        let pl = s.placement(o, z, x);
        let c = s.add(&format!("CIRCLE('',#{pl},{rad:?})"));
        let start = [o[0] + rad * x[0], o[1] + rad * x[1], o[2] + rad * x[2]];
        let p = s.point(start);
        let v = s.add(&format!("VERTEX_POINT('',#{p})"));
        let ec = s.add(&format!("EDGE_CURVE('',#{v},#{v},#{c},.T.)"));
        let oe = s.add(&format!("ORIENTED_EDGE('',*,*,#{ec},.F.)"));
        let lp = s.add(&format!("EDGE_LOOP('',(#{oe}))"));
        s.add(&format!("FACE_BOUND('',#{lp},.T.)"))
    };
    let hole = circle(
        &mut s,
        [r * libm::cos(ang), 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        r * libm::sin(ang),
    );
    let top = circle(
        &mut s,
        [0.0, 0.0, r * libm::sin(lat)],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        r * libm::cos(lat),
    );
    let pl = s.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let sph = s.add(&format!("SPHERICAL_SURFACE('',#{pl},{r:?})"));
    let f = s.add(&format!("ADVANCED_FACE('',(#{hole},#{top}),#{sph},.T.)"));
    let sh = s.add(&format!("OPEN_SHELL('',(#{f}))"));
    s.add(&format!("SHELL_BASED_SURFACE_MODEL('cap',(#{sh}))"));
    s
}

#[test]
fn face_bound_outer_loop_is_chosen_in_the_parameter_plane() {
    let s = sphere_bounds_step();
    let mb = map_one(&s.file(MM));
    let b = &mb.body;
    assert_eq!(b.faces.len(), 1);
    let flags: Vec<bool> = b.faces[0]
        .loops
        .iter()
        .map(|&l| b.loops[l as usize].outer)
        .collect();
    assert_eq!(flags, [false, true]);
    assert_eq!(mb.outer.faces, 1);
    assert_eq!(mb.outer.wraps, 1);
    let face_id = s.next - 2;
    let face = FaceRef {
        face: 0,
        id: face_id,
    };
    assert_eq!(
        mb.outer.changed,
        [OuterChange {
            face,
            widest: 0,
            chosen: 1
        }]
    );
    assert!(mb.pcurves.failures.is_empty(), "{:?}", mb.pcurves.failures);
}

#[test]
fn face_outer_bound_is_kept() {
    let mb = map_one(&cube_step(1.0).file(MM));
    assert_eq!(mb.outer, OuterStats::default());
}

/// Gives the `ADVANCED_FACE`s of `text`, in file order, the names `names`.
fn name_faces(text: &str, names: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = text;
    let mut k = 0;
    while let Some(i) = rest.find("ADVANCED_FACE('',") {
        out.push_str(&rest[..i]);
        out.push_str(&format!("ADVANCED_FACE('{}',", names[k]));
        k += 1;
        rest = &rest[i + "ADVANCED_FACE('',".len()..];
    }
    out.push_str(rest);
    out
}

#[test]
fn face_and_edge_names_are_kept() {
    let text = cube_step(10.0).file(MM);
    let text = name_faces(&text, &["F1:bottom", "F1:top", "", "side", "side", "F1:x"]);
    let text = text.replacen("EDGE_CURVE(''", "EDGE_CURVE('F1:bottom|F1:front'", 1);
    let b = map_one(&text);
    let n = &b.body.names;
    let name = |f: u32| n.face(f).map(|x| x.name.as_str());
    assert_eq!(name(0), Some("F1:bottom"));
    assert_eq!(name(1), Some("F1:top"));
    // Empty names stay absent; a name on two faces names neither.
    assert_eq!(name(2), None);
    assert_eq!((name(3), name(4)), (None, None));
    assert_eq!(b.repeated_names, ["side"]);
    assert_eq!(name(5), Some("F1:x"));
    assert!(n.face(5).unwrap().exact);
    assert_eq!(
        n.edge(0).map(|x| x.name.as_str()),
        Some("F1:bottom|F1:front")
    );
    assert!(n.edge(1).is_none());
    // STEP ids of every face and edge, by index.
    assert_eq!(b.face_ids.len(), 6);
    assert_eq!(b.edge_ids.len(), b.body.edges.len());
    assert!(b.face_ids.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn a_file_without_names_gives_an_empty_table() {
    let b = map_one(&cube_step(10.0).file(MM));
    assert!(b.body.names.is_empty());
    assert!(b.repeated_names.is_empty());
}

/// Bodies of a kind that is not read come as a note, so that the user learns
/// that they are missing (#189); copies and loose curves do not.
#[test]
fn bodies_that_are_not_read_are_noted() {
    let with = |lines: &[&str]| {
        let mut s = cube_step(10.0);
        let solid = s.next;
        for l in lines {
            s.add(&l.replace("@", &format!("#{solid}")));
        }
        map_bodies(&parse(s.file(MM).as_bytes()).unwrap())
    };
    let surface = "RECTANGULAR_TRIMMED_SURFACE('',#1,0.,1.,0.,1.,.T.,.T.)";
    let next = cube_step(10.0).next + 1;
    let (set, curves) = (
        format!("GEOMETRIC_SET('',(#{next}))"),
        "GEOMETRIC_SET('',(#1,#2))",
    );
    for (lines, lost) in [
        (&["CSG_SOLID('',#1)"][..], 1),
        (&["TESSELLATED_SHELL('',(#1),$)"], 1),
        (&["TESSELLATED_SHELL('',(#1),@)"], 0),
        (&[surface, set.as_str()], 1),
        (&[curves], 0),
    ] {
        let b = with(lines);
        assert_eq!(b.len(), 1 + lost, "{lines:?}");
        assert!(b[0].body.lost.is_empty());
        for b in &b[1..] {
            assert!(b.body.faces.is_empty());
            assert_eq!(b.body.lost.len(), 1);
            assert_eq!(b.body.lost[0].kind, LostKind::Body);
            assert_eq!(b.body.lost[0].number, b.id);
        }
    }
}

/// The cube of 10 mm as a part of an assembly (#190). `places` are the axis
/// placements of its uses, each as origin, Z and X; `own` is the one in the
/// part. `flip` writes each relation the other way round.
#[derive(Clone, Copy)]
struct Uses<'a> {
    own: [[f64; 3]; 3],
    places: &'a [[[f64; 3]; 3]],
    flip: bool,
    /// The assembly is in inches, and so are `places`.
    inch: bool,
    /// Whether each use says where it is.
    placed: bool,
}

const AT_ZERO: [[f64; 3]; 3] = [[0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];

fn assembly(u: Uses) -> String {
    let mut s = cube_step(10.0);
    let solid = s.next;
    let [o, z, x] = u.own;
    let own = s.placement(o, z, x);
    let places: Vec<u64> = (u.places.iter())
        .map(|&[o, z, x]| s.placement(o, z, x))
        .collect();
    let list: Vec<String> = places.iter().map(|p| format!("#{p}")).collect();
    let ctx = if u.inch { 9010 } else { 9002 };
    let part = s.add(&format!("SHAPE_REPRESENTATION('part',(#{own}),#9002)"));
    let whole = s.add(&format!(
        "SHAPE_REPRESENTATION('whole',({}),#{ctx})",
        list.join(",")
    ));
    s.add(&format!(
        "SHAPE_REPRESENTATION_RELATIONSHIP('','',#{part},#9001)"
    ));
    let mut product = |rep: u64| {
        let p = s.add("PRODUCT_DEFINITION('design','',$,$)");
        let d = s.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{p})"));
        s.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{d},#{rep})"));
        p
    };
    let (child, parent) = (product(part), product(whole));
    for &p in &places {
        let use_ = s.add(&format!(
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#{parent},#{child},$)"
        ));
        if !u.placed {
            continue;
        }
        let shape = s.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{use_})"));
        let ([a, b], [i, j]) = if u.flip {
            ([whole, part], [p, own])
        } else {
            ([part, whole], [own, p])
        };
        let t = s.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{i},#{j})"));
        let r = s.add(&format!(
            "(REPRESENTATION_RELATIONSHIP('','',#{a},#{b}) \
             REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{t}) \
             SHAPE_REPRESENTATION_RELATIONSHIP())"
        ));
        s.add(&format!(
            "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{r},#{shape})"
        ));
    }
    s.next = solid;
    s.text.push_str(
        "#9010=(GEOMETRIC_REPRESENTATION_CONTEXT(3) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#9011,#9004)) REPRESENTATION_CONTEXT('',''));\n\
         #9011=(CONVERSION_BASED_UNIT('INCH',#9012) LENGTH_UNIT() NAMED_UNIT(*));\n\
         #9012=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#9003);\n",
    );
    s.file(MM)
}

/// The parts of an assembly that have no shape in the file (#206). A part
/// with a shape, and an assembly of others, are not among them.
#[test]
fn parts_with_no_shape_are_named() {
    let clean = assembly(Uses {
        own: AT_ZERO,
        places: &[AT_ZERO],
        flip: false,
        inch: false,
        placed: true,
    });
    let missing = |text: &str| parts_elsewhere(&parse(text.as_bytes()).unwrap());
    assert_eq!(missing(&clean), Vec::<String>::new());
    // The product definition of the whole is the parent of every use.
    let at = clean.find("NEXT_ASSEMBLY_USAGE_OCCURRENCE").unwrap();
    let parent = clean[at..].split('#').nth(1).unwrap().trim_end_matches(',');
    let more = format!(
        "#9501=PRODUCT('b-1','Bolt','',());\n\
         #9502=PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#9501,.MADE.);\n\
         #9503=PRODUCT_DEFINITION('design','',#9502,$);\n\
         #9504=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#{parent},#9503,$);\n\
         #9505=NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#{parent},#9503,$);\n\
         #9511=PRODUCT('n-7','','',());\n\
         #9512=PRODUCT_DEFINITION_FORMATION('','',#9511);\n\
         #9513=PRODUCT_DEFINITION('design','',#9512,$);\n\
         #9514=PRODUCT_DEFINITION_SHAPE('','',#9513);\n\
         #9515=SHAPE_REPRESENTATION('',(#9519),#9002);\n\
         #9516=SHAPE_DEFINITION_REPRESENTATION(#9514,#9515);\n\
         #9517=CARTESIAN_POINT('',(0.,0.,0.));\n\
         #9519=AXIS2_PLACEMENT_3D('',#9517,$,$);\n\
         #9520=PRODUCT_DEFINITION('sub','',$,$);\n\
         #9521=NEXT_ASSEMBLY_USAGE_OCCURRENCE('3','','',#{parent},#9520,$);\n\
         #9522=NEXT_ASSEMBLY_USAGE_OCCURRENCE('4','','',#9520,#9513,$);\n"
    );
    let end = clean.rfind("ENDSEC").unwrap();
    let text = format!("{}{more}{}", &clean[..end], &clean[end..]);
    assert_eq!(missing(&text), ["Bolt", "n-7"]);
}

fn bounds(b: &BrepBody) -> [[f64; 3]; 2] {
    let of = |f: fn(f64, f64) -> f64, from: f64| {
        [0, 1, 2].map(|k| {
            let c = |p: Point3| [p.x(), p.y(), p.z()][k];
            b.vertices.iter().map(|v| c(v.p)).fold(from, f)
        })
    };
    [of(f64::min, f64::MAX), of(f64::max, f64::MIN)]
}

fn assert_bounds(b: &MappedBody, want: [[f64; 3]; 2]) {
    let got = bounds(&b.body);
    let far = (got.iter().flatten().zip(want.iter().flatten())).any(|(a, b)| (a - b).abs() > 1e-9);
    assert!(!far, "{got:?}, not {want:?}");
    assert!(b.body.lost.is_empty() && b.body.faces.len() == 6);
    assert_eq!(check(&b.body, b.body.tol_model), vec![]);
}

#[test]
fn a_part_that_is_used_twice_is_there_twice() {
    // The second is turned by 90° about Z, so it lies in negative X.
    let turned = [[50.0, 0.0, 5.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
    let places = [[[20.0, 0.0, 0.0], AT_ZERO[1], AT_ZERO[2]], turned];
    for flip in [false, true] {
        let text = assembly(Uses {
            own: AT_ZERO,
            places: &places,
            flip,
            inch: false,
            placed: true,
        });
        let b = map_bodies(&parse(text.as_bytes()).unwrap());
        assert_eq!(b.len(), 2, "{flip}");
        assert_ne!(b[0].id, b[1].id);
        assert_bounds(&b[0], [[20.0, 0.0, 0.0], [30.0, 10.0, 10.0]]);
        assert_bounds(&b[1], [[40.0, 0.0, 5.0], [50.0, 10.0, 15.0]]);
    }
}

/// The own axis of the part is not at its zero, and the assembly has another
/// unit.
#[test]
fn a_part_that_is_moved_and_turned_is_there() {
    let text = assembly(Uses {
        own: [[10.0, 10.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        // Its Z is the X of the assembly, and its X is the Y.
        places: &[[[1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]],
        flip: false,
        inch: true,
        placed: true,
    });
    let b = map_bodies(&parse(text.as_bytes()).unwrap());
    assert_eq!(b.len(), 1);
    assert_bounds(&b[0], [[25.4, -10.0, -10.0], [35.4, 0.0, 0.0]]);
}

/// Nothing says where the part is: it must not be taken to be at its own zero.
#[test]
fn a_part_without_a_place_is_refused() {
    let u = Uses {
        own: AT_ZERO,
        places: &[AT_ZERO],
        flip: false,
        inch: false,
        placed: false,
    };
    let refused = |text: &str, why: &str| {
        let b = map_bodies(&parse(text.as_bytes()).unwrap());
        assert_eq!(b.len(), 1);
        assert!(b[0].body.faces.is_empty(), "{why}");
        let l = &b[0].body.lost[0];
        assert_eq!((l.kind, l.number), (LostKind::Body, b[0].id));
        assert!(l.why.contains(why), "{}", l.why);
    };
    refused(&assembly(u), "does not say where");
    // An operator that is not read, and axes that are none.
    let good = assembly(Uses { placed: true, ..u });
    let other = good.replace("ITEM_DEFINED_TRANSFORMATION('',''", "OTHER_OPERATOR('',''");
    refused(&other, "OTHER_OPERATOR is not supported");
    let (from, to) = good
        .split_once("ITEM_DEFINED_TRANSFORMATION('','',#")
        .unwrap();
    let to = to.split_once(',').unwrap().1;
    let bad = format!("{from}ITEM_DEFINED_TRANSFORMATION('','',#1,{to}");
    refused(&bad, "expected AXIS2_PLACEMENT_3D");
}

/// Lines that put the part of [`cube_step`] into other spaces by mapping, each
/// `(space, in, x, y, z)`: the space is there once in the other, moved.
fn mapped(uses: &[(u64, u64, [f64; 3])]) -> String {
    let mut s = cube_step(10.0);
    let solid = s.next;
    let zero = s.placement(AT_ZERO[0], AT_ZERO[1], AT_ZERO[2]);
    let mut items: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for &(part, whole, o) in uses {
        let to = s.placement(o, AT_ZERO[1], AT_ZERO[2]);
        let map = s.add(&format!("REPRESENTATION_MAP(#{zero},#{part})"));
        let i = s.add(&format!("MAPPED_ITEM('',#{map},#{to})"));
        items.entry(whole).or_default().push(format!("#{i}"));
    }
    for (whole, items) in items {
        let line = format!(
            "#{whole}=SHAPE_REPRESENTATION('',({}),#9002);\n",
            items.join(",")
        );
        s.text.push_str(&line);
    }
    s.next = solid;
    s.file(MM)
}

#[test]
fn mapped_parts_of_nested_assemblies_are_there() {
    // The pair #9500 has the part twice, and #9600 has the pair twice.
    let text = mapped(&[
        (9001, 9500, [0.0; 3]),
        (9001, 9500, [20.0, 0.0, 0.0]),
        (9500, 9600, [0.0, 0.0, 0.0]),
        (9500, 9600, [0.0, 50.0, 1.0]),
    ]);
    let b = map_bodies(&parse(text.as_bytes()).unwrap());
    let mut at: Vec<[f64; 3]> = b.iter().map(|b| bounds(&b.body)[0]).collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let want = [
        [0.0; 3],
        [0.0, 50.0, 1.0],
        [20.0, 0.0, 0.0],
        [20.0, 50.0, 1.0],
    ];
    assert_eq!(at, want);
    let ids: BTreeSet<u64> = b.iter().map(|b| b.id).collect();
    assert_eq!(ids.len(), 4);
    let names: BTreeSet<&str> = b.iter().map(|b| b.body.name.as_str()).collect();
    assert_eq!(names.len(), 4);
}

#[test]
fn an_assembly_in_itself_and_one_with_too_many_parts_are_refused() {
    let circle = mapped(&[
        (9001, 9500, [1.0, 0.0, 0.0]),
        (9500, 9600, [1.0, 0.0, 0.0]),
        (9600, 9500, [1.0, 0.0, 0.0]),
    ]);
    // Each level has the one below twice.
    let mut uses = vec![(9001, 9500, [0.0; 3])];
    for k in 0..40 {
        for x in [0.0, 1.0] {
            let x = x * f64::from(1 << (k % 20));
            uses.push((9500 + k as u64, 9501 + k as u64, [x, k as f64, 0.0]));
        }
    }
    for text in [circle, mapped(&uses)] {
        let b = map_bodies(&parse(text.as_bytes()).unwrap());
        assert_eq!(b.len(), 1);
        assert!(b[0].body.faces.is_empty() && b[0].body.lost.len() == 1);
    }
}

/// The p-curves of the file count in the surface's own frame, which turns with
/// the part.
#[test]
fn a_turned_cylinder_keeps_its_own_curves() {
    let own = cylinder_step(Some(true));
    let mut s = cylinder_step(Some(true));
    let solid = s.next;
    let zero = s.placement(AT_ZERO[0], AT_ZERO[1], AT_ZERO[2]);
    let to = s.placement([5.0, 6.0, 7.0], [0.6, 0.0, 0.8], [0.0, 1.0, 0.0]);
    let map = s.add(&format!("REPRESENTATION_MAP(#{zero},#9001)"));
    let item = s.add(&format!("MAPPED_ITEM('',#{map},#{to})"));
    s.add(&format!("SHAPE_REPRESENTATION('',(#{item}),#9002)"));
    s.next = solid;
    let (a, b) = (map_one(&own.file(MM)), map_one(&s.file(MM)));
    assert_eq!(check(&b.body, b.body.tol_model), vec![]);
    // The same curves are taken from the file, and they are as near.
    let of = |b: &MappedBody| (b.pcurves.given, b.pcurves.exact, b.pcurves.within_tol);
    assert_eq!(of(&a), of(&b));
    assert!(b.pcurves.given > 0 && b.pcurves.max_dev < 1e-12);
    assert_eq!(a.pcurves_rejected, b.pcurves_rejected);
    let f = Frame::new(
        Point3::new(5.0, 6.0, 7.0),
        Vec3::new(0.6, 0.0, 0.8),
        Vec3::new(0.0, 1.0, 0.0),
    )
    .unwrap();
    for (p, q) in a.body.vertices.iter().zip(&b.body.vertices) {
        assert!(f.to_world(p.p).distance(q.p) < 1e-9);
    }
}
