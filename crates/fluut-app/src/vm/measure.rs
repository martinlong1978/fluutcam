// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measure (S 08 §8.3, #61): distance, angle and radius between picks on
//! the model: points (vertices and circle centres), edges and faces.
//!
//! A measurement is a view tool: it changes no project. The picks are pick
//! indices of the scene the viewport shows, so they are cleared when that
//! scene changes. The values are in the scene's frame: a Setup's work frame
//! W (so coordinates are from its work zero), or the model frame when the
//! project has no Setup yet.

use super::fmt_num;
use super::inspector::display;
use crate::scene::{EdgeGeom, FaceGeom, SetupScene};
use crate::text::{tr, tr_args};
use fluut_model::FieldKind;
use fluut_model::project::DisplayUnit;

type V = [f64; 3];

/// Below this sine of the angle between two directions they count as
/// parallel (about 0.2 seconds of arc).
const PARALLEL_SIN: f64 = 1e-6;
/// Two line ends closer than this, mm, are one corner.
const SAME_POINT: f64 = 1e-6;

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V, k: f64) -> V {
    a.map(|v| v * k)
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: V) -> V {
    let l = len(a);
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

fn mid(a: V, b: V) -> V {
    scale(add(a, b), 0.5)
}

/// The angle between two directions, degrees in `[0, 180]`.
fn angle_deg(u: V, v: V) -> f64 {
    libm::atan2(len(cross(u, v)), dot(u, v)).to_degrees()
}

/// The angle between two lines with no sense, degrees in `[0, 90]`.
fn line_angle_deg(u: V, v: V) -> f64 {
    libm::atan2(len(cross(u, v)), dot(u, v).abs()).to_degrees()
}

/// Whether two directions are parallel (either sense).
fn parallel(u: V, v: V) -> bool {
    len(cross(unit(u), unit(v))) < PARALLEL_SIN
}

/// The foot of the perpendicular from `p` to the line through `a` along
/// unit `d`.
fn foot_on_line(p: V, a: V, d: V) -> V {
    add(a, scale(d, dot(sub(p, a), d)))
}

/// What a click picked for Measure: a point, or a face or edge by its pick
/// index in the scene.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum MeasurePick {
    Point(V),
    Face(u32),
    Edge(u32),
}

/// Measure, while it is on: in `UiState`. At most two picks; a third click
/// starts a new measurement.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MeasureState {
    pub picks: Vec<MeasurePick>,
    /// What is under the pointer.
    pub hover: Option<MeasurePick>,
    /// The scene the picks belong to (its address); another scene clears
    /// them.
    pub scene: usize,
}

impl MeasureState {
    /// Adds a pick. A click on a pick already made takes it off again.
    pub fn add(&mut self, p: MeasurePick) {
        if let Some(i) = self.picks.iter().position(|x| *x == p) {
            self.picks.remove(i);
            return;
        }
        if self.picks.len() >= 2 {
            self.picks.clear();
        }
        self.picks.push(p);
    }

    /// Clears the picks when the viewport shows another scene than the one
    /// they were made on.
    pub fn keep_scene(&mut self, scene: usize) {
        if self.scene != scene {
            self.picks.clear();
            self.hover = None;
            self.scene = scene;
        }
    }
}

/// A picked entity's exact shape, as Measure uses it. Faces and edges carry
/// an anchor point on them, where the drawn dimension line starts.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Shape {
    Point(V),
    /// `p` is on the plane, in the face; `n` the outward unit normal.
    Plane {
        p: V,
        n: V,
    },
    Line {
        a: V,
        b: V,
    },
    Circle {
        c: V,
        n: V,
        r: f64,
    },
    /// `o` is on the axis, beside the face.
    Cylinder {
        o: V,
        axis: V,
        r: f64,
    },
    Sphere {
        c: V,
        r: f64,
    },
    Curve {
        a: V,
        b: V,
        length: f64,
    },
    /// A face Measure has no shape for.
    Surface,
}

impl Shape {
    /// The order pairs are matched in.
    fn rank(&self) -> u8 {
        match self {
            Shape::Point(_) => 0,
            Shape::Plane { .. } => 1,
            Shape::Line { .. } => 2,
            Shape::Circle { .. } => 3,
            Shape::Cylinder { .. } => 4,
            Shape::Sphere { .. } => 5,
            Shape::Curve { .. } => 6,
            Shape::Surface => 7,
        }
    }
}

/// A point on face `i` near its middle: the drawn point nearest the middle
/// of its drawn points (a face with a hole has its middle off the face).
fn face_centre(scene: &SetupScene, i: u32) -> Option<V> {
    let [a, z] = *scene.mesh.ranges.get(i as usize)?;
    let pts = scene.mesh.positions.get(a as usize..z as usize)?;
    if pts.is_empty() {
        return None;
    }
    let sum = pts.iter().fold([0.0; 3], |s, p| add(s, p.map(f64::from)));
    let middle = scale(sum, 1.0 / pts.len() as f64);
    pts.iter()
        .map(|p| p.map(f64::from))
        .min_by(|p, q| len(sub(*p, middle)).total_cmp(&len(sub(*q, middle))))
}

/// The shape of a pick in `scene`; `None` when its index is not there.
pub fn shape(scene: &SetupScene, pick: MeasurePick) -> Option<Shape> {
    Some(match pick {
        MeasurePick::Point(p) => Shape::Point(p),
        MeasurePick::Face(i) => {
            let centre = face_centre(scene, i);
            match *scene.face_geom.get(i as usize)? {
                FaceGeom::Plane { point, normal } => {
                    let c = centre.unwrap_or(point);
                    let p = sub(c, scale(normal, dot(sub(c, point), normal)));
                    Shape::Plane { p, n: normal }
                }
                FaceGeom::Cylinder {
                    origin,
                    axis,
                    radius,
                } => Shape::Cylinder {
                    o: foot_on_line(centre.unwrap_or(origin), origin, axis),
                    axis,
                    r: radius,
                },
                FaceGeom::Sphere { centre, radius } => Shape::Sphere {
                    c: centre,
                    r: radius,
                },
                FaceGeom::Other => Shape::Surface,
            }
        }
        MeasurePick::Edge(i) => match *scene.edge_geom.get(i as usize)? {
            EdgeGeom::Line { a, b } => Shape::Line { a, b },
            EdgeGeom::Circle {
                centre,
                normal,
                radius,
                ..
            } => Shape::Circle {
                c: centre,
                n: normal,
                r: radius,
            },
            EdgeGeom::Curve { a, b, length } => Shape::Curve { a, b, length },
        },
    })
}

/// The Measure point of `scene` nearest `pointer` on the screen, within
/// `radius` (screen units), of a body not hidden and not cut away by a
/// section. `screen` gives a point's place on the screen, or `None` behind
/// the eye.
pub fn nearest_point(
    scene: &SetupScene,
    hidden_bodies: &[bool],
    section: Option<[f32; 4]>,
    screen: impl Fn(V) -> Option<[f32; 2]>,
    pointer: [f32; 2],
    radius: f32,
) -> Option<V> {
    scene
        .points
        .iter()
        .filter(|p| !hidden_bodies.get(p.body as usize).copied().unwrap_or(false))
        .filter(|p| section.is_none_or(|c| !super::section::cut_away(c, p.at.map(|v| v as f32))))
        .filter_map(|p| {
            let q = screen(p.at)?;
            let (dx, dy) = (q[0] - pointer[0], q[1] - pointer[1]);
            let d2 = dx * dx + dy * dy;
            (d2 <= radius * radius).then_some((d2, p.at))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

/// What a reading is.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Quantity {
    /// Straight distance between two points.
    Distance,
    /// Along a plane's normal.
    NormalDistance,
    /// Square to a straight edge.
    LineDistance,
    /// Square to an axis, or between two parallel axes.
    AxisDistance,
    /// To or between centres.
    CentreDistance,
    Dx,
    Dy,
    Dz,
    X,
    Y,
    Z,
    Angle,
    Radius,
    Diameter,
    Length,
}

impl Quantity {
    fn label_id(self) -> &'static str {
        match self {
            Quantity::Distance => "measure-distance",
            Quantity::NormalDistance => "measure-normal-distance",
            Quantity::LineDistance => "measure-line-distance",
            Quantity::AxisDistance => "measure-axis-distance",
            Quantity::CentreDistance => "measure-centre-distance",
            Quantity::Dx => "measure-dx",
            Quantity::Dy => "measure-dy",
            Quantity::Dz => "measure-dz",
            Quantity::X => "measure-x",
            Quantity::Y => "measure-y",
            Quantity::Z => "measure-z",
            Quantity::Angle => "measure-angle",
            Quantity::Radius => "measure-radius",
            Quantity::Diameter => "measure-diameter",
            Quantity::Length => "measure-length",
        }
    }

    pub fn is_angle(self) -> bool {
        self == Quantity::Angle
    }
}

/// One value: mm, or degrees for an angle.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Reading {
    pub what: Quantity,
    pub value: f64,
}

/// What the picks measure: the readings, and the line the viewport draws
/// for the first of them.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Outcome {
    pub readings: Vec<Reading>,
    pub line: Option<(V, V)>,
}

fn r(what: Quantity, value: f64) -> Reading {
    Reading { what, value }
}

/// The readings of one pick alone.
fn single(s: Shape) -> Outcome {
    use Quantity as Q;
    let readings = match s {
        Shape::Point(p) => vec![r(Q::X, p[0]), r(Q::Y, p[1]), r(Q::Z, p[2])],
        Shape::Line { a, b } => vec![r(Q::Length, len(sub(b, a)))],
        Shape::Curve { length, .. } => vec![r(Q::Length, length)],
        Shape::Circle { r: rad, .. }
        | Shape::Cylinder { r: rad, .. }
        | Shape::Sphere { r: rad, .. } => vec![r(Q::Radius, rad), r(Q::Diameter, 2.0 * rad)],
        Shape::Plane { .. } | Shape::Surface => Vec::new(),
    };
    Outcome {
        readings,
        line: None,
    }
}

/// The distance from `p` to a plane, with the line to its foot.
fn to_plane(p: V, q: V, n: V) -> (f64, (V, V)) {
    let d = dot(sub(p, q), n);
    (d.abs(), (p, sub(p, scale(n, d))))
}

/// The readings between two picks, in the order picked; `None` when the
/// pair has no measure.
fn pair(first: Shape, second: Shape) -> Option<Outcome> {
    use Quantity as Q;
    // Point to point keeps the order: the differences run from the first.
    if let (Shape::Point(p), Shape::Point(q)) = (first, second) {
        let d = sub(q, p);
        return Some(Outcome {
            readings: vec![
                r(Q::Distance, len(d)),
                r(Q::Dx, d[0]),
                r(Q::Dy, d[1]),
                r(Q::Dz, d[2]),
            ],
            line: Some((p, q)),
        });
    }
    let (a, b) = if first.rank() <= second.rank() {
        (first, second)
    } else {
        (second, first)
    };
    let out = |readings: Vec<Reading>, line: (V, V)| {
        Some(Outcome {
            readings,
            line: Some(line),
        })
    };
    match (a, b) {
        (Shape::Point(p), Shape::Plane { p: q, n }) => {
            let (d, line) = to_plane(p, q, n);
            out(vec![r(Q::NormalDistance, d)], line)
        }
        (Shape::Point(p), Shape::Line { a, b }) => {
            let f = foot_on_line(p, a, unit(sub(b, a)));
            out(vec![r(Q::LineDistance, len(sub(p, f)))], (p, f))
        }
        (Shape::Point(p), Shape::Circle { c, .. } | Shape::Sphere { c, .. }) => {
            out(vec![r(Q::CentreDistance, len(sub(p, c)))], (p, c))
        }
        (Shape::Point(p), Shape::Cylinder { o, axis, .. }) => {
            let f = foot_on_line(p, o, axis);
            out(vec![r(Q::AxisDistance, len(sub(p, f)))], (p, f))
        }
        (Shape::Plane { p: p1, n: n1 }, Shape::Plane { p: p2, n: n2 }) => {
            let mut v = vec![r(Q::Angle, angle_deg(n1, n2))];
            let (d, line) = to_plane(p2, p1, n1);
            if parallel(n1, n2) {
                v.insert(0, r(Q::NormalDistance, d));
            }
            out(v, line)
        }
        (Shape::Plane { p, n }, Shape::Line { a, b }) => {
            let dir = unit(sub(b, a));
            // The angle between a line and a plane: 0 when it lies along it.
            let angle = 90.0 - line_angle_deg(n, dir);
            let (d, line) = to_plane(mid(a, b), p, n);
            let mut v = vec![r(Q::Angle, angle)];
            if dot(n, dir).abs() < PARALLEL_SIN {
                v.insert(0, r(Q::NormalDistance, d));
            }
            out(v, line)
        }
        (Shape::Plane { p, n }, Shape::Circle { c, n: m, .. }) => {
            let (d, line) = to_plane(c, p, n);
            out(
                vec![r(Q::NormalDistance, d), r(Q::Angle, line_angle_deg(n, m))],
                line,
            )
        }
        (Shape::Plane { p, n }, Shape::Cylinder { o, axis, .. }) => {
            let angle = 90.0 - line_angle_deg(n, axis);
            let (d, line) = to_plane(o, p, n);
            let mut v = vec![r(Q::Angle, angle)];
            if dot(n, axis).abs() < PARALLEL_SIN {
                v.insert(0, r(Q::AxisDistance, d));
            }
            out(v, line)
        }
        (Shape::Plane { p, n }, Shape::Sphere { c, .. }) => {
            let (d, line) = to_plane(c, p, n);
            out(vec![r(Q::NormalDistance, d)], line)
        }
        (Shape::Line { a: a1, b: b1 }, Shape::Line { a: a2, b: b2 }) => {
            let (u, v) = (sub(b1, a1), sub(b2, a2));
            // Edges that meet at a corner: the angle of the corner.
            let corner = [(a1, b1), (b1, a1)].into_iter().find_map(|(c, far1)| {
                [(a2, b2), (b2, a2)]
                    .into_iter()
                    .find(|(c2, _)| len(sub(c, *c2)) < SAME_POINT)
                    .map(|(_, far2)| angle_deg(sub(far1, c), sub(far2, c)))
            });
            let angle = corner.unwrap_or_else(|| line_angle_deg(u, v));
            let f = foot_on_line(mid(a2, b2), a1, unit(u));
            let mut rs = vec![r(Q::Angle, angle)];
            if parallel(u, v) {
                rs.insert(0, r(Q::LineDistance, len(sub(mid(a2, b2), f))));
            }
            out(rs, (mid(a2, b2), f))
        }
        (Shape::Line { a, b }, Shape::Circle { c, .. }) => {
            let f = foot_on_line(c, a, unit(sub(b, a)));
            out(vec![r(Q::LineDistance, len(sub(c, f)))], (c, f))
        }
        (Shape::Line { a, b }, Shape::Cylinder { o, axis, .. }) => {
            let dir = unit(sub(b, a));
            let mut v = vec![r(Q::Angle, line_angle_deg(dir, axis))];
            let m = mid(a, b);
            let f = foot_on_line(m, o, axis);
            if parallel(dir, axis) {
                v.insert(0, r(Q::AxisDistance, len(sub(m, f))));
            }
            out(v, (m, f))
        }
        (Shape::Circle { c: c1, .. }, Shape::Circle { c: c2, .. })
        | (Shape::Circle { c: c1, .. }, Shape::Sphere { c: c2, .. })
        | (Shape::Sphere { c: c1, .. }, Shape::Sphere { c: c2, .. }) => {
            out(vec![r(Q::CentreDistance, len(sub(c2, c1)))], (c1, c2))
        }
        (Shape::Circle { c, .. }, Shape::Cylinder { o, axis, .. }) => {
            let f = foot_on_line(c, o, axis);
            out(vec![r(Q::AxisDistance, len(sub(c, f)))], (c, f))
        }
        (
            Shape::Cylinder {
                o: o1, axis: x1, ..
            },
            Shape::Cylinder {
                o: o2, axis: x2, ..
            },
        ) => {
            let f = foot_on_line(o2, o1, x1);
            let mut v = vec![r(Q::Angle, line_angle_deg(x1, x2))];
            if parallel(x1, x2) {
                v.insert(0, r(Q::AxisDistance, len(sub(o2, f))));
            }
            out(v, (o2, f))
        }
        _ => None,
    }
}

/// What `shapes` (one or two) measure; `None` for a pair with no measure.
pub fn measure(shapes: &[Shape]) -> Option<Outcome> {
    match shapes {
        [] => Some(Outcome::default()),
        [s] => Some(single(*s)),
        [a, b, ..] => pair(*a, *b),
    }
}

/// One row of the Measure panel.
#[derive(Clone, PartialEq, Debug)]
pub struct RowVm {
    pub label: String,
    /// The value with its unit.
    pub text: String,
    /// What Copy puts on the clipboard: the value alone, in the project
    /// unit, as a field takes it.
    pub copy: String,
}

/// The Measure panel and what the viewport draws for it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MeasureVm {
    /// What to do next, or why the picks have no measure.
    pub prompt: String,
    /// What each pick is.
    pub picked: Vec<String>,
    pub rows: Vec<RowVm>,
    /// The dimension line, in the scene's frame.
    pub line: Option<(V, V)>,
    /// What Copy all puts on the clipboard: one row per line.
    pub copy_all: String,
}

/// The value of a reading as text, and as text with its unit.
fn value_text(x: Reading, unit: DisplayUnit) -> (String, String) {
    if x.what.is_angle() {
        let v = fmt_num(x.value);
        return (v.clone(), format!("{v}°"));
    }
    let (sym, scale) = display(FieldKind::Length, unit);
    let v = fmt_num(x.value / scale);
    let with = match sym {
        Some(s) => format!("{v} {s}"),
        None => v.clone(),
    };
    (v, with)
}

fn pick_text(scene: &SetupScene, p: MeasurePick, unit: DisplayUnit) -> String {
    match p {
        MeasurePick::Point(at) => {
            let scale = display(FieldKind::Length, unit).1;
            let c = at.map(|v| fmt_num(v / scale));
            tr_args(
                "measure-pick-point",
                &[("x", &c[0]), ("y", &c[1]), ("z", &c[2])],
            )
        }
        MeasurePick::Face(i) => tr_args(
            "measure-pick-face",
            &[("id", scene.faces.get(i as usize).map_or("", String::as_str))],
        ),
        MeasurePick::Edge(i) => tr_args(
            "measure-pick-edge",
            &[(
                "id",
                scene.edge_ids.get(i as usize).map_or("", String::as_str),
            )],
        ),
    }
}

impl MeasureVm {
    /// The panel for the picks of `state` on `scene`, in the project's
    /// `unit`.
    pub fn new(scene: Option<&SetupScene>, state: &MeasureState, unit: DisplayUnit) -> MeasureVm {
        let Some(scene) = scene else {
            return MeasureVm {
                prompt: tr("measure-prompt-first"),
                ..MeasureVm::default()
            };
        };
        let shapes: Vec<Shape> = state
            .picks
            .iter()
            .filter_map(|p| shape(scene, *p))
            .collect();
        let picked = state
            .picks
            .iter()
            .map(|p| pick_text(scene, *p, unit))
            .collect();
        let outcome = measure(&shapes);
        let prompt = match (shapes.len(), &outcome) {
            (0, _) => "measure-prompt-first",
            (_, None) => "measure-unsupported",
            (1, _) => "measure-prompt-second",
            _ => "measure-prompt-again",
        };
        let outcome = outcome.unwrap_or_default();
        let rows: Vec<RowVm> = outcome
            .readings
            .iter()
            .map(|x| {
                let (copy, text) = value_text(*x, unit);
                RowVm {
                    label: tr(x.what.label_id()),
                    text,
                    copy,
                }
            })
            .collect();
        let copy_all = rows
            .iter()
            .map(|r| format!("{}: {}", r.label, r.text))
            .collect::<Vec<_>>()
            .join("\n");
        MeasureVm {
            prompt: tr(prompt),
            picked,
            rows,
            line: outcome.line,
            copy_all,
        }
    }

    /// The text beside the dimension line: the first reading.
    pub fn headline(&self) -> Option<&str> {
        self.rows.first().map(|r| r.text.as_str())
    }
}

#[cfg(test)]
mod tests;
