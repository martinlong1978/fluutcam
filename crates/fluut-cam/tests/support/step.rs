// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small STEP writer for test parts: prismatic solids with planar and
//! cylindrical faces (spec 02 §2.6). Shared by the `fluut-cam` and
//! `fluut-cli` tests; the CLI test projects are generated with it.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fmt::Write;

/// A profile edge from one point to the next.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Line,
    /// Arc about `centre`, counter-clockwise seen from +Z when `ccw`.
    Arc {
        centre: [f64; 2],
        ccw: bool,
    },
    /// Arc about `centre`, counter-clockwise about the unit `axis`.
    Arc3 {
        centre: [f64; 3],
        axis: [f64; 3],
    },
}

/// A closed profile: edge `i` runs from `pts[i]` to `pts[i + 1]`.
#[derive(Clone, Debug)]
pub struct Profile {
    pub pts: Vec<[f64; 2]>,
    pub kinds: Vec<Kind>,
}

impl Profile {
    pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
        Profile {
            pts: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
            kinds: vec![Kind::Line; 4],
        }
    }

    /// Counter-clockwise rectangle with corners rounded to radius `r`.
    pub fn rounded_rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Profile {
        let arc = |cx, cy| Kind::Arc {
            centre: [cx, cy],
            ccw: true,
        };
        Profile {
            pts: vec![
                [x0 + r, y0],
                [x1 - r, y0],
                [x1, y0 + r],
                [x1, y1 - r],
                [x1 - r, y1],
                [x0 + r, y1],
                [x0, y1 - r],
                [x0, y0 + r],
            ],
            kinds: vec![
                Kind::Line,
                arc(x1 - r, y0 + r),
                Kind::Line,
                arc(x1 - r, y1 - r),
                Kind::Line,
                arc(x0 + r, y1 - r),
                Kind::Line,
                arc(x0 + r, y0 + r),
            ],
        }
    }
}

/// Start, end and [`tags`] of an edge.
type EdgeKey = ([u64; 3], [u64; 3], [u64; 4]);

pub struct Writer {
    text: String,
    next: u64,
    shift: [f64; 3],
    verts: BTreeMap<[u64; 3], u64>,
    edges: BTreeMap<EdgeKey, u64>,
    faces: Vec<u64>,
}

fn key(p: [f64; 3]) -> [u64; 3] {
    p.map(|x| (x + 0.0).to_bits())
}

/// What tells edges with the same ends apart (two half circles), and the
/// same for the edge run backwards.
fn tags(k: Kind) -> ([u64; 4], [u64; 4]) {
    let b = |x: f64| (x + 0.0).to_bits();
    match k {
        Kind::Line => ([0; 4], [0; 4]),
        Kind::Arc { centre, ccw } => {
            let t = |c: bool| [b(centre[0]), b(centre[1]), 0, 1 + u64::from(c)];
            (t(ccw), t(!ccw))
        }
        Kind::Arc3 { centre, .. } => {
            let t = [b(centre[0]), b(centre[1]), b(centre[2]), 3];
            (t, t)
        }
    }
}

impl Writer {
    /// Every point is moved by `shift` (for the translation test).
    pub fn new(shift: [f64; 3]) -> Writer {
        Writer {
            text: String::new(),
            next: 0,
            shift,
            verts: BTreeMap::new(),
            edges: BTreeMap::new(),
            faces: Vec::new(),
        }
    }

    fn add(&mut self, body: &str) -> u64 {
        self.next += 1;
        let _ = writeln!(self.text, "#{}={body};", self.next);
        self.next
    }

    fn point(&mut self, p: [f64; 3]) -> u64 {
        let s = self.shift;
        self.add(&format!(
            "CARTESIAN_POINT('',({:?},{:?},{:?}))",
            p[0] + s[0],
            p[1] + s[1],
            p[2] + s[2]
        ))
    }

    fn dir(&mut self, d: [f64; 3]) -> u64 {
        self.add(&format!("DIRECTION('',({:?},{:?},{:?}))", d[0], d[1], d[2]))
    }

    fn placement(&mut self, o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> u64 {
        let (o, z, x) = (self.point(o), self.dir(z), self.dir(x));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"))
    }

    fn vertex(&mut self, p: [f64; 3]) -> u64 {
        if let Some(&v) = self.verts.get(&key(p)) {
            return v;
        }
        let pt = self.point(p);
        let v = self.add(&format!("VERTEX_POINT('',#{pt})"));
        self.verts.insert(key(p), v);
        v
    }

    /// An oriented edge from `a` to `b`; an edge already made from `b` to
    /// `a` is reused reversed.
    fn oriented(&mut self, a: [f64; 3], b: [f64; 3], kind: Kind) -> u64 {
        let (tag, back) = tags(kind);
        if let Some(&e) = self.edges.get(&(key(b), key(a), back)) {
            return self.add(&format!("ORIENTED_EDGE('',*,*,#{e},.F.)"));
        }
        let (va, vb) = (self.vertex(a), self.vertex(b));
        let e = match kind {
            Kind::Line => {
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                let p = self.point(a);
                let dd = self.dir(d.map(|x| x / len));
                let v = self.add(&format!("VECTOR('',#{dd},{len:?})"));
                let l = self.add(&format!("LINE('',#{p},#{v})"));
                self.add(&format!("EDGE_CURVE('',#{va},#{vb},#{l},.T.)"))
            }
            Kind::Arc { centre, ccw } => {
                let c = [centre[0], centre[1], a[2]];
                let r = ((a[0] - c[0]).powi(2) + (a[1] - c[1]).powi(2)).sqrt();
                let x = [(a[0] - c[0]) / r, (a[1] - c[1]) / r, 0.0];
                let z = if ccw {
                    [0.0, 0.0, 1.0]
                } else {
                    [0.0, 0.0, -1.0]
                };
                let ax = self.placement(c, z, x);
                let ci = self.add(&format!("CIRCLE('',#{ax},{r:?})"));
                self.add(&format!("EDGE_CURVE('',#{va},#{vb},#{ci},.T.)"))
            }
            Kind::Arc3 { centre: c, axis } => {
                let d = [a[0] - c[0], a[1] - c[1], a[2] - c[2]];
                let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                let ax = self.placement(c, axis, d.map(|x| x / r));
                let ci = self.add(&format!("CIRCLE('',#{ax},{r:?})"));
                self.add(&format!("EDGE_CURVE('',#{va},#{vb},#{ci},.T.)"))
            }
        };
        self.edges.insert((key(a), key(b), tag), e);
        self.add(&format!("ORIENTED_EDGE('',*,*,#{e},.T.)"))
    }

    fn bound(&mut self, edges: &[([f64; 3], [f64; 3], Kind)], outer: bool) -> u64 {
        let oes: Vec<String> = edges
            .iter()
            .map(|&(a, b, k)| format!("#{}", self.oriented(a, b, k)))
            .collect();
        let lp = self.add(&format!("EDGE_LOOP('',({}))", oes.join(",")));
        let kw = if outer {
            "FACE_OUTER_BOUND"
        } else {
            "FACE_BOUND"
        };
        self.add(&format!("{kw}('',#{lp},.T.)"))
    }

    fn face(&mut self, bounds: &[u64], surface: u64, same: bool) {
        let list: Vec<String> = bounds.iter().map(|b| format!("#{b}")).collect();
        let f = self.add(&format!(
            "ADVANCED_FACE('',({}),#{surface},.{}.)",
            list.join(","),
            if same { "T" } else { "F" }
        ));
        self.faces.push(f);
    }

    /// Side faces of `prof` from `z0` to `z1`; `outward` for a boss, inward
    /// for a pocket wall.
    pub fn walls(&mut self, prof: &Profile, z0: f64, z1: f64, outward: bool) {
        let n = prof.pts.len();
        for i in 0..n {
            let (p, q) = (prof.pts[i], prof.pts[(i + 1) % n]);
            let (p0, q0, q1, p1) = (
                [p[0], p[1], z0],
                [q[0], q[1], z0],
                [q[0], q[1], z1],
                [p[0], p[1], z1],
            );
            let k = prof.kinds[i];
            let rev = match k {
                Kind::Line | Kind::Arc3 { .. } => Kind::Line,
                Kind::Arc { centre, ccw } => Kind::Arc { centre, ccw: !ccw },
            };
            let b = self.bound(
                &[
                    (p0, q0, k),
                    (q0, q1, Kind::Line),
                    (q1, p1, rev),
                    (p1, p0, Kind::Line),
                ],
                true,
            );
            let surface = match k {
                Kind::Line => {
                    let d = [q[0] - p[0], q[1] - p[1]];
                    let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
                    let right = [d[1] / l, -d[0] / l, 0.0];
                    let nrm = if outward { right } else { right.map(|x| -x) };
                    let pl = self.placement(p0, nrm, [d[0] / l, d[1] / l, 0.0]);
                    self.add(&format!("PLANE('',#{pl})"))
                }
                Kind::Arc3 { .. } => panic!("walls take planar profiles"),
                Kind::Arc { centre, .. } => {
                    let r = ((p[0] - centre[0]).powi(2) + (p[1] - centre[1]).powi(2)).sqrt();
                    let ax = self.placement(
                        [centre[0], centre[1], z0],
                        [0.0, 0.0, 1.0],
                        [1.0, 0.0, 0.0],
                    );
                    self.add(&format!("CYLINDRICAL_SURFACE('',#{ax},{r:?})"))
                }
            };
            let same = match k {
                Kind::Line | Kind::Arc3 { .. } => true,
                Kind::Arc { ccw, .. } => ccw == outward,
            };
            self.face(&[b], surface, same);
        }
    }

    /// The two half-cone faces of a frustum about the Z axis through
    /// `centre`, from radius `r0` at `z0` to `r1 < r0` at `z1`, facing out.
    /// The halves meet at y = centre's y, like the halves of
    /// [`Profile::circle`].
    pub fn frustum(&mut self, centre: [f64; 2], r0: f64, z0: f64, r1: f64, z1: f64) {
        let [cx, cy] = centre;
        let (ccw, cw) = (
            Kind::Arc { centre, ccw: true },
            Kind::Arc { centre, ccw: false },
        );
        let at = |r: f64, z: f64| [[cx + r, cy, z], [cx - r, cy, z]];
        let (lo, hi) = (at(r0, z0), at(r1, z1));
        // tan of the semi-angle; the apex side is +Z, so the cone's axis
        // runs down from z1, where its radius is r1.
        let tan = (r0 - r1) / (z1 - z0);
        assert!((tan - 1.0).abs() < 1e-12, "the test frustum is at 45°");
        for i in 0..2 {
            let j = 1 - i;
            let b = self.bound(
                &[
                    (lo[i], lo[j], ccw),
                    (lo[j], hi[j], Kind::Line),
                    (hi[j], hi[i], cw),
                    (hi[i], lo[i], Kind::Line),
                ],
                true,
            );
            let ax = self.placement([cx, cy, z1], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
            let s = self.add(&format!(
                "CONICAL_SURFACE('',#{ax},{r1:?},{:?})",
                std::f64::consts::FRAC_PI_4
            ));
            self.face(&[b], s, true);
        }
    }

    /// The two half-cone faces of the end of a drilled hole about the Z axis
    /// through `centre`, from radius `r1` at `z1` down to `r0 < r1` at `z0`,
    /// facing the axis, at 45°.
    pub fn cone_end(&mut self, centre: [f64; 2], r0: f64, z0: f64, r1: f64, z1: f64) {
        let [cx, cy] = centre;
        let (ccw, cw) = (
            Kind::Arc { centre, ccw: true },
            Kind::Arc { centre, ccw: false },
        );
        let at = |r: f64, z: f64| [[cx + r, cy, z], [cx - r, cy, z]];
        let (lo, hi) = (at(r0, z0), at(r1, z1));
        assert!((r1 - r0 - (z1 - z0)).abs() < 1e-12, "the cone is at 45°");
        for i in 0..2 {
            let j = 1 - i;
            let b = self.bound(
                &[
                    (lo[i], lo[j], ccw),
                    (lo[j], hi[j], Kind::Line),
                    (hi[j], hi[i], cw),
                    (hi[i], lo[i], Kind::Line),
                ],
                true,
            );
            let ax = self.placement([cx, cy, z0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let s = self.add(&format!(
                "CONICAL_SURFACE('',#{ax},{r0:?},{:?})",
                std::f64::consts::FRAC_PI_4
            ));
            self.face(&[b], s, false);
        }
    }

    /// A horizontal face at `z` bounded by `outer` and `holes`, facing up or
    /// down.
    pub fn cap(&mut self, outer: &Profile, holes: &[Profile], z: f64, up: bool) {
        let edges = |p: &Profile| -> Vec<([f64; 3], [f64; 3], Kind)> {
            let n = p.pts.len();
            (0..n)
                .map(|i| {
                    let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
                    ([a[0], a[1], z], [b[0], b[1], z], p.kinds[i])
                })
                .collect()
        };
        let mut bounds = vec![self.bound(&edges(outer), true)];
        for h in holes {
            bounds.push(self.bound(&edges(h), false));
        }
        let o = [outer.pts[0][0], outer.pts[0][1], z];
        let nrm = if up {
            [0.0, 0.0, 1.0]
        } else {
            [0.0, 0.0, -1.0]
        };
        let pl = self.placement(o, nrm, [1.0, 0.0, 0.0]);
        let s = self.add(&format!("PLANE('',#{pl})"));
        self.face(&bounds, s, true);
    }

    /// A planar face with normal `n` bounded by `edges` (counter-clockwise
    /// seen from the side `n` points to).
    pub fn plane_face(&mut self, edges: &[([f64; 3], [f64; 3], Kind)], n: [f64; 3], x: [f64; 3]) {
        let b = self.bound(edges, true);
        let pl = self.placement(edges[0].0, n, x);
        let s = self.add(&format!("PLANE('',#{pl})"));
        self.face(&[b], s, true);
    }

    /// A cylindrical face of radius `r` about the line through `o` along
    /// `axis`, facing away from the axis, bounded by `edges`.
    pub fn cylinder_face(
        &mut self,
        edges: &[([f64; 3], [f64; 3], Kind)],
        o: [f64; 3],
        axis: [f64; 3],
        x: [f64; 3],
        r: f64,
    ) {
        let b = self.bound(edges, true);
        let ax = self.placement(o, axis, x);
        let s = self.add(&format!("CYLINDRICAL_SURFACE('',#{ax},{r:?})"));
        self.face(&[b], s, true);
    }

    /// As [`Writer::cylinder_face`], facing the axis: a groove.
    pub fn groove_face(
        &mut self,
        edges: &[([f64; 3], [f64; 3], Kind)],
        o: [f64; 3],
        axis: [f64; 3],
        x: [f64; 3],
        r: f64,
    ) {
        let b = self.bound(edges, true);
        let ax = self.placement(o, axis, x);
        let s = self.add(&format!("CYLINDRICAL_SURFACE('',#{ax},{r:?})"));
        self.face(&[b], s, false);
    }

    /// A spherical face of radius `r` about `centre`, facing away from it,
    /// bounded by `edges` (counter-clockwise seen from outside).
    pub fn sphere_face(&mut self, edges: &[([f64; 3], [f64; 3], Kind)], centre: [f64; 3], r: f64) {
        let b = self.bound(edges, true);
        let ax = self.placement(centre, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let s = self.add(&format!("SPHERICAL_SURFACE('',#{ax},{r:?})"));
        self.face(&[b], s, true);
    }

    /// As [`Writer::sphere_face`], facing the centre.
    pub fn hollow_face(&mut self, edges: &[([f64; 3], [f64; 3], Kind)], centre: [f64; 3], r: f64) {
        let b = self.bound(edges, true);
        let ax = self.placement(centre, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let s = self.add(&format!("SPHERICAL_SURFACE('',#{ax},{r:?})"));
        self.face(&[b], s, false);
    }

    /// Leaves the last face added out of the solid, opening its shell.
    pub fn drop_last_face(&mut self) {
        self.faces.pop();
    }

    /// The file: one solid of every face added.
    pub fn finish(mut self, name: &str) -> String {
        let list: Vec<String> = self.faces.iter().map(|f| format!("#{f}")).collect();
        let shell = self.add(&format!("CLOSED_SHELL('',({}))", list.join(",")));
        let body = self.add(&format!("MANIFOLD_SOLID_BREP('{name}',#{shell})"));
        // The ids of the units, past those of a big part.
        let n = if self.next > 9000 { 900_000 } else { 9000 };
        let [n1, n2, n3, n4, n5] = [n + 1, n + 2, n + 3, n + 4, n + 5];
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('FluutCAM test part'),'2;1');\n\
             FILE_NAME('{name}.step','',(''),(''),'','','');\n\
             FILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));\nENDSEC;\nDATA;\n{}\
             #{n1}=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{body}),#{n2});\n\
             #{n2}=(GEOMETRIC_REPRESENTATION_CONTEXT(3) \
             GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{n5})) \
             GLOBAL_UNIT_ASSIGNED_CONTEXT((#{n3},#{n4})) REPRESENTATION_CONTEXT('',''));\n\
             #{n3}=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));\n\
             #{n4}=(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.));\n\
             #{n5}=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{n3},'','');\n\
             ENDSEC;\nEND-ISO-10303-21;\n",
            self.text
        )
    }
}

/// A 40 × 30 × 10 boss with 5 mm corner radii, its lower left corner at
/// the origin.
pub fn boss(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let p = Profile::rounded_rect(0.0, 0.0, 40.0, 30.0, 5.0);
    w.walls(&p, 0.0, 10.0, true);
    w.cap(&p, &[], 0.0, false);
    w.cap(&p, &[], 10.0, true);
    w.finish("boss")
}

/// An 80 × 60 × 20 block with a 60 × 40 pocket 8 mm deep (floor at Z 12)
/// and a 10 × 10 island in the middle.
pub fn pocket_block(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let outer = Profile::rect(0.0, 0.0, 80.0, 60.0);
    let pocket = Profile::rect(10.0, 10.0, 70.0, 50.0);
    let island = Profile::rect(35.0, 25.0, 45.0, 35.0);
    w.walls(&outer, 0.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&pocket), 20.0, true);
    w.walls(&pocket, 12.0, 20.0, false);
    w.cap(&pocket, std::slice::from_ref(&island), 12.0, true);
    w.walls(&island, 12.0, 20.0, true);
    w.cap(&island, &[], 20.0, true);
    w.finish("pocket_block")
}

/// A 60 × 60 × 40 block with a 30 × 30 pocket 30 mm deep (floor at Z 10),
/// its lower left corner at the origin: deep enough for the holder of a
/// short tool to reach the top (#46).
pub fn deep_pocket(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let outer = Profile::rect(0.0, 0.0, 60.0, 60.0);
    let pocket = Profile::rect(15.0, 15.0, 45.0, 45.0);
    w.walls(&outer, 0.0, 40.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&pocket), 40.0, true);
    w.walls(&pocket, 10.0, 40.0, false);
    w.cap(&pocket, &[], 10.0, true);
    w.finish("deep_pocket")
}

/// A block of 60 x 40 x 20 mm with a round groove along X in its top, of radius
/// `r` (up to 19) about the line at Y 20, Z 20. It begins at X 20 with a quarter
/// of a ball and runs out at X 60. Faces 0 and 1 are the groove and its round
/// end. The ball lies `up` too high, as it can by a little in a file from a
/// modeller: a plane at the lowest line then meets the groove only.
pub fn grooved(r: f64, up: f64) -> String {
    let mut w = Writer::new([0.0; 3]);
    let l = Kind::Line;
    let arc = |x: f64, way: f64| Kind::Arc3 {
        centre: [x, 20.0, 20.0],
        axis: [way, 0.0, 0.0],
    };
    let rim = |ccw: bool| Kind::Arc {
        centre: [20.0, 20.0],
        ccw,
    };
    let (y0, y1) = (20.0 - r, 20.0 + r);
    let at = |x: f64, y: f64, z: f64| [x, y, z];
    let (a0, a1) = (at(20.0, y0, 20.0), at(60.0, y0, 20.0));
    let (b0, b1) = (at(20.0, y1, 20.0), at(60.0, y1, 20.0));
    // Round each end from the near side, under the axis, to the far side.
    w.groove_face(
        &[
            (a0, a1, l),
            (a1, b1, arc(60.0, 1.0)),
            (b1, b0, l),
            (b0, a0, arc(20.0, -1.0)),
        ],
        [0.0, 20.0, 20.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        r,
    );
    w.hollow_face(
        &[(a0, b0, arc(20.0, 1.0)), (b0, a0, rim(true))],
        [20.0, 20.0, 20.0 + up],
        r,
    );
    w.cap(&Profile::rect(0.0, 0.0, 60.0, 40.0), &[], 0.0, false);
    let top = Profile {
        pts: vec![
            [0.0, 0.0],
            [60.0, 0.0],
            [60.0, y0],
            [20.0, y0],
            [20.0, y1],
            [60.0, y1],
            [60.0, 40.0],
            [0.0, 40.0],
        ],
        kinds: vec![l, l, l, rim(false), l, l, l, l],
    };
    w.cap(&top, &[], 20.0, true);
    let sides = [
        ([0.0, 0.0], [60.0, 0.0], [0.0, -1.0]),
        ([60.0, 40.0], [0.0, 40.0], [0.0, 1.0]),
        ([0.0, 40.0], [0.0, 0.0], [-1.0, 0.0]),
    ];
    for ([px, py], [qx, qy], [nx, ny]) in sides {
        let (p, q) = (at(px, py, 0.0), at(qx, qy, 0.0));
        let (r, s) = (at(qx, qy, 20.0), at(px, py, 20.0));
        w.plane_face(
            &[(p, q, l), (q, r, l), (r, s, l), (s, p, l)],
            [nx, ny, 0.0],
            [-ny, nx, 0.0],
        );
    }
    let (c, d) = (at(60.0, 0.0, 0.0), at(60.0, 40.0, 0.0));
    let (e, f) = (at(60.0, 40.0, 20.0), at(60.0, 0.0, 20.0));
    w.plane_face(
        &[
            (c, d, l),
            (d, e, l),
            (e, b1, l),
            (b1, a1, arc(60.0, -1.0)),
            (a1, f, l),
            (f, c, l),
        ],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    w.finish("grooved")
}

/// Radius of the [`ridge`] top.
pub const RIDGE_RADIUS: f64 = 40.0;

/// Z of the [`ridge`] cylinder axis: the top meets the 10 mm walls at
/// y = 0 and y = 40.
pub fn ridge_axis_z() -> f64 {
    10.0 - (RIDGE_RADIUS * RIDGE_RADIUS - 400.0).sqrt()
}

/// A 60 × 40 block, 10 mm high at its long sides, whose top is a convex
/// cylinder of radius 40 along X: a ridge 5.36 mm high at y = 20. Faces:
/// bottom, two sides, two ends, and the cylinder.
pub fn ridge(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let zc = ridge_axis_z();
    let (a, b, c, d) = (
        [0.0, 0.0, 10.0],
        [60.0, 0.0, 10.0],
        [60.0, 40.0, 10.0],
        [0.0, 40.0, 10.0],
    );
    let arc = |x: f64| Kind::Arc3 {
        centre: [x, 20.0, zc],
        axis: [1.0, 0.0, 0.0],
    };
    w.cap(&Profile::rect(0.0, 0.0, 60.0, 40.0), &[], 0.0, false);
    let l = Kind::Line;
    w.plane_face(
        &[
            ([0.0, 0.0, 0.0], [60.0, 0.0, 0.0], l),
            ([60.0, 0.0, 0.0], b, l),
            (b, a, l),
            (a, [0.0, 0.0, 0.0], l),
        ],
        [0.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
    );
    w.plane_face(
        &[
            ([60.0, 40.0, 0.0], [0.0, 40.0, 0.0], l),
            ([0.0, 40.0, 0.0], d, l),
            (d, c, l),
            (c, [60.0, 40.0, 0.0], l),
        ],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
    );
    w.plane_face(
        &[
            ([60.0, 0.0, 0.0], [60.0, 40.0, 0.0], l),
            ([60.0, 40.0, 0.0], c, l),
            (c, b, arc(60.0)),
            (b, [60.0, 0.0, 0.0], l),
        ],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    w.plane_face(
        &[
            ([0.0, 40.0, 0.0], [0.0, 0.0, 0.0], l),
            ([0.0, 0.0, 0.0], a, l),
            (
                a,
                d,
                Kind::Arc3 {
                    centre: [0.0, 20.0, zc],
                    axis: [-1.0, 0.0, 0.0],
                },
            ),
            (d, [0.0, 40.0, 0.0], l),
        ],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
    );
    w.cylinder_face(
        &[(a, b, l), (b, c, arc(60.0)), (c, d, l), (d, a, arc(0.0))],
        [0.0, 20.0, zc],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        RIDGE_RADIUS,
    );
    w.finish("ridge")
}

impl Profile {
    /// A full circle as two counter-clockwise half arcs, starting at
    /// `(cx + r, cy)`.
    pub fn circle(cx: f64, cy: f64, r: f64) -> Profile {
        let arc = Kind::Arc {
            centre: [cx, cy],
            ccw: true,
        };
        Profile {
            pts: vec![[cx + r, cy], [cx - r, cy]],
            kinds: vec![arc, arc],
        }
    }
}

/// A 100 × 70 × 20 plate with a 50 × 40 pocket (corner radius 6, floor at
/// Z 12) around a Ø12 island at (40, 35). Faces: 0–3 outer walls, 4
/// bottom, 5 top, 6–13 pocket walls, 14 pocket floor, 15–16 island walls,
/// 17 island top.
pub fn plate(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let outer = Profile::rect(0.0, 0.0, 100.0, 70.0);
    let pocket = Profile::rounded_rect(15.0, 15.0, 65.0, 55.0, 6.0);
    let island = Profile::circle(40.0, 35.0, 6.0);
    w.walls(&outer, 0.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&pocket), 20.0, true);
    w.walls(&pocket, 12.0, 20.0, false);
    w.cap(&pocket, std::slice::from_ref(&island), 12.0, true);
    w.walls(&island, 12.0, 20.0, true);
    w.cap(&island, &[], 20.0, true);
    w.finish("plate")
}

/// An 80 × 50 × 15 block with holes. Faces: 0–3 outer walls, 4 bottom, 5
/// top; then, two faces per cylinder:
/// - 6–7: Ø5 through hole at (15, 15);
/// - 8–9: Ø5 through hole at (15, 35);
/// - 10–11: Ø10 counterbore at (40, 25), Z 12–15, 12 its floor (a ring),
///   13–14: Ø5 through hole below it;
/// - 15–16: Ø22 blind hole at (62, 25), Z 7–15, 17 its floor.
pub fn holes(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let outer = Profile::rect(0.0, 0.0, 80.0, 50.0);
    let a = Profile::circle(15.0, 15.0, 2.5);
    let b = Profile::circle(15.0, 35.0, 2.5);
    let cb = Profile::circle(40.0, 25.0, 5.0);
    let cs = Profile::circle(40.0, 25.0, 2.5);
    let blind = Profile::circle(62.0, 25.0, 11.0);
    w.walls(&outer, 0.0, 15.0, true);
    w.cap(&outer, &[a.clone(), b.clone(), cs.clone()], 0.0, false);
    w.cap(
        &outer,
        &[a.clone(), b.clone(), cb.clone(), blind.clone()],
        15.0,
        true,
    );
    w.walls(&a, 0.0, 15.0, false);
    w.walls(&b, 0.0, 15.0, false);
    w.walls(&cb, 12.0, 15.0, false);
    w.cap(&cb, std::slice::from_ref(&cs), 12.0, true);
    w.walls(&cs, 0.0, 12.0, false);
    w.walls(&blind, 7.0, 15.0, false);
    w.cap(&blind, &[], 7.0, true);
    w.finish("holes")
}

/// Centre (XY) and radius of the [`dome`] boss.
pub const DOME_CENTRE: [f64; 2] = [40.0, 30.0];
pub const DOME_RADIUS: f64 = 12.0;
/// Z of the top of the [`dome`] boss's cylinder (the hemisphere's centre).
pub const DOME_SHOULDER: f64 = 16.0;

/// An 80 × 60 × 10 block with a round boss of radius 12 at (40, 30): a
/// vertical cylinder from Z 10 to 16 under a hemisphere, top at Z 28.
/// Faces: bottom, four sides, the top with a hole, two half cylinders and
/// the hemisphere.
pub fn dome(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let outer = Profile::rect(0.0, 0.0, 80.0, 60.0);
    let [cx, cy] = DOME_CENTRE;
    let r = DOME_RADIUS;
    let arc = Kind::Arc {
        centre: [cx, cy],
        ccw: true,
    };
    let circle = Profile {
        pts: vec![[cx - r, cy], [cx + r, cy]],
        kinds: vec![arc; 2],
    };
    w.walls(&outer, 0.0, 10.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&circle), 10.0, true);
    w.walls(&circle, 10.0, DOME_SHOULDER, true);
    let (a, b) = ([cx - r, cy, DOME_SHOULDER], [cx + r, cy, DOME_SHOULDER]);
    w.sphere_face(&[(a, b, arc), (b, a, arc)], [cx, cy, DOME_SHOULDER], r);
    w.finish("dome")
}

/// A Ø18 cylinder along Z from Z 0 to 10 under a 45° frustum to Ø14 at
/// Z 12: a turned part whose sections parallel to its axis just inside the
/// Ø18 rim cut the frustum in a short hyperbola arc (#43). Faces: 0–1 the
/// cylinder, 2–3 the frustum, 4 the Z 0 end, 5 the Z 12 end.
pub fn cone_shaft(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let big = Profile::circle(0.0, 0.0, 9.0);
    let small = Profile::circle(0.0, 0.0, 7.0);
    w.walls(&big, 0.0, 10.0, true);
    w.frustum([0.0, 0.0], 9.0, 10.0, 7.0, 12.0);
    w.cap(&big, &[], 0.0, false);
    w.cap(&small, &[], 12.0, true);
    w.finish("cone_shaft")
}

/// A 10 × 10 × 10 block whose top vertex at (10, 0, 10) is moved out by
/// `skew` along X, so that the edge from (10, 0, 0) leaves the X 10 face by
/// up to `skew`, as edges written by CAD systems leave their faces by more
/// than the model tolerance (#43). Faces: bottom, top, front (Y 0), right
/// (X 10), back (Y 10), left (X 0).
pub fn skewed_block(skew: f64) -> String {
    let mut w = Writer::new([0.0; 3]);
    let l = Kind::Line;
    let (a, b, c, d) = (
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    );
    let (e, f, g, h) = (
        [0.0, 0.0, 10.0],
        [10.0 + skew, 0.0, 10.0],
        [10.0, 10.0, 10.0],
        [0.0, 10.0, 10.0],
    );
    let lp = |p: &[[f64; 3]]| -> Vec<([f64; 3], [f64; 3], Kind)> {
        (0..p.len())
            .map(|i| (p[i], p[(i + 1) % p.len()], l))
            .collect()
    };
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let neg = |v: [f64; 3]| v.map(|t| -t);
    w.plane_face(&lp(&[a, d, c, b]), neg(z), x);
    w.plane_face(&lp(&[e, f, g, h]), z, x);
    w.plane_face(&lp(&[a, b, f, e]), neg(y), x);
    // The X 10 face's plane goes through b, c and g, not f.
    w.plane_face(&lp(&[b, c, g, f]), x, y);
    w.plane_face(&lp(&[c, d, h, g]), y, x);
    w.plane_face(&lp(&[d, a, e, h]), neg(x), y);
    w.finish("skewed_block")
}

/// An 80 × 60 × 10 block under a 40 × 30 boss from Z 10 to 20 at
/// (20…60, 15…45), with the boss's wall at X 20 left out: sections through
/// the boss do not close, sections through the block do (#43).
pub fn open_boss() -> String {
    let mut w = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, 80.0, 60.0);
    let boss = Profile::rect(20.0, 15.0, 60.0, 45.0);
    w.walls(&outer, 0.0, 10.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&boss), 10.0, true);
    w.cap(&boss, &[], 20.0, true);
    // The rectangle's last side runs from (20, 45) to (20, 15).
    w.walls(&boss, 10.0, 20.0, true);
    w.drop_last_face();
    w.finish("open_boss")
}

/// A shaft along Z for rotary Setups: Ø30 from Z 0 to 30, a 20 × 20 square
/// from 30 to 55, Ø16 from 55 to 80, all on the Z axis. Faces: 0–1 the
/// Ø30 cylinder, 2 the Z 0 end, 3–6 the square's sides, 7 the step at
/// Z 30, 8–9 the Ø16 cylinder, 10 the step at Z 55, 11 the Z 80 end.
pub fn shaft(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let big = Profile::circle(0.0, 0.0, 15.0);
    let square = Profile::rect(-10.0, -10.0, 10.0, 10.0);
    let small = Profile::circle(0.0, 0.0, 8.0);
    w.walls(&big, 0.0, 30.0, true);
    w.cap(&big, &[], 0.0, false);
    w.walls(&square, 30.0, 55.0, true);
    w.cap(&big, std::slice::from_ref(&square), 30.0, true);
    w.walls(&small, 55.0, 80.0, true);
    w.cap(&square, std::slice::from_ref(&small), 55.0, true);
    w.cap(&small, &[], 80.0, true);
    w.finish("shaft")
}

/// A bar with a fin for rotary Setups, as two solids: Ø16 along Z from Z 0
/// to 80, and a plate 3 thick from Z 30 to 50 that stands out to X 30.
pub fn finned_bar() -> [String; 2] {
    let mut w = Writer::new([0.0; 3]);
    let bar = Profile::circle(0.0, 0.0, 8.0);
    w.walls(&bar, 0.0, 80.0, true);
    w.cap(&bar, &[], 0.0, false);
    w.cap(&bar, &[], 80.0, true);
    let bar = w.finish("bar");
    let mut w = Writer::new([0.0; 3]);
    let fin = Profile::rect(0.0, -1.5, 30.0, 1.5);
    w.walls(&fin, 30.0, 50.0, true);
    w.cap(&fin, &[], 30.0, false);
    w.cap(&fin, &[], 50.0, true);
    [bar, w.finish("fin")]
}

/// An 80 × 50 × 16 plate on the X axis (x 0…80, y −25…25, z −8…8) for
/// two-sided indexed Setups: a 25 × 24 pocket in the top (corner radius 4,
/// floor at z 2), a 21 × 16 pocket in the bottom (corner radius 4, floor at
/// z −4) and a 25 × 20 through window (corner radius 4) at x 45…70.
/// Faces: 0–3 outer walls, 4 bottom, 5 top, 6–13 top pocket walls, 14 its
/// floor, 15–22 bottom pocket walls, 23 its floor, 24–31 window walls.
pub fn two_sided(shift: [f64; 3]) -> String {
    let mut w = Writer::new(shift);
    let outer = Profile::rect(0.0, -25.0, 80.0, 25.0);
    let top = Profile::rounded_rect(10.0, -12.0, 35.0, 12.0, 4.0);
    let bottom = Profile::rounded_rect(12.0, -8.0, 33.0, 8.0, 4.0);
    let window = Profile::rounded_rect(45.0, -10.0, 70.0, 10.0, 4.0);
    w.walls(&outer, -8.0, 8.0, true);
    w.cap(&outer, &[bottom.clone(), window.clone()], -8.0, false);
    w.cap(&outer, &[top.clone(), window.clone()], 8.0, true);
    w.walls(&top, 2.0, 8.0, false);
    w.cap(&top, &[], 2.0, true);
    w.walls(&bottom, -8.0, -4.0, false);
    w.cap(&bottom, &[], -4.0, false);
    w.walls(&window, -8.0, 8.0, false);
    w.finish("two_sided")
}

/// An `a` × `b` × `h` block whose vertical edges and top edges are rounded
/// to radius `f`. Faces: 0–7 the upright ones (flat and rounded by turns,
/// from the front), 8 bottom, 9 top, 10–13 the rounded top edges from the
/// front counter-clockwise, 14–17 the ball corners from the one at the end
/// of the front edge.
pub fn cushion(shift: [f64; 3], [a, b, h]: [f64; 3], f: f64) -> String {
    let mut w = Writer::new(shift);
    let z = h - f;
    let round = Profile::rounded_rect(0.0, 0.0, a, b, f);
    w.walls(&round, 0.0, z, true);
    w.cap(&round, &[], 0.0, false);
    w.cap(&Profile::rect(f, f, a - f, b - f), &[], h, true);
    // The corners of the top, from the front left counter-clockwise, each
    // with the two ends of the upright rounding at it.
    let top = [[f, f], [a - f, f], [a - f, b - f], [f, b - f]];
    let out = [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]];
    let along = |i: usize| [-out[i % 4][1], out[i % 4][0]];
    let up = |p: [f64; 2]| [p[0], p[1], h];
    let side = |p: [f64; 2], i: usize| [p[0] + f * out[i % 4][0], p[1] + f * out[i % 4][1], z];
    let axis = |p: [f64; 2]| [p[0], p[1], z];
    for i in 0..4 {
        let (p, q) = (top[i], top[(i + 1) % 4]);
        let t = [along(i)[0], along(i)[1], 0.0];
        let arc = |p: [f64; 2], back: bool| Kind::Arc3 {
            centre: axis(p),
            axis: if back { t } else { t.map(|x| -x) },
        };
        w.cylinder_face(
            &[
                (side(p, i), side(q, i), Kind::Line),
                (side(q, i), up(q), arc(q, false)),
                (up(q), up(p), Kind::Line),
                (up(p), side(p, i), arc(p, true)),
            ],
            axis(p),
            t,
            [0.0, 0.0, 1.0],
            f,
        );
    }
    for i in 0..4 {
        // Between the rounded edges `i` and `i + 1`.
        let q = top[(i + 1) % 4];
        let (t, u) = (along(i), along(i + 1));
        w.sphere_face(
            &[
                (
                    side(q, i),
                    side(q, i + 1),
                    Kind::Arc {
                        centre: q,
                        ccw: true,
                    },
                ),
                (
                    side(q, i + 1),
                    up(q),
                    Kind::Arc3 {
                        centre: axis(q),
                        axis: [-u[0], -u[1], 0.0],
                    },
                ),
                (
                    up(q),
                    side(q, i),
                    Kind::Arc3 {
                        centre: axis(q),
                        axis: [t[0], t[1], 0.0],
                    },
                ),
            ],
            axis(q),
            f,
        );
    }
    w.finish("cushion")
}
