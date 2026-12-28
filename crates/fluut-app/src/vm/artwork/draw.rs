// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drawing shapes and changing their settings (#139): the shape that a drag or
//! a path makes, its rows in the inspector, and the edits. Places count in mm
//! from the front left corner of the sheet.

use crate::plane::P2;
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::artwork::{plain, unit_of};
use crate::vm::entry::{EntryUnit, evaluate};
use crate::vm::setup::{RowVm, RowWidget};
use fluut_core::artwork::{import::free_artwork_id, shape_box};
use fluut_model::FieldKind;
use fluut_model::edit::{ArtworkEdit, Edit as ModelEdit};
use fluut_model::params::Num;
use fluut_model::project::{
    Artwork, ArtworkKind, CornerStyle, Corners, DisplayUnit, Placed, Project, ShapeCurve, SheetAt,
    artwork_value,
};
use fluut_model::setup::resolve_setup;

/// A tool that draws.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Tool {
    Rectangle,
    Circle,
    Line,
    Ellipse,
    Polygon,
    Star,
    Slot,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Rectangle,
        Tool::Circle,
        Tool::Line,
        Tool::Ellipse,
        Tool::Polygon,
        Tool::Star,
        Tool::Slot,
    ];

    /// The message id of its name, and of the name of what it draws.
    pub fn label(self) -> &'static str {
        match self {
            Tool::Rectangle => "draw-rectangle",
            Tool::Circle => "draw-circle",
            Tool::Line => "draw-line",
            Tool::Ellipse => "draw-ellipse",
            Tool::Polygon => "draw-polygon",
            Tool::Star => "draw-star",
            Tool::Slot => "draw-slot",
        }
    }
}

/// A shape and where it goes on the sheet.
#[derive(Clone, PartialEq, Debug)]
pub struct Drawn {
    pub kind: ArtworkKind,
    /// The middle of the shape.
    pub centre: P2,
    /// Degrees, counter-clockwise.
    pub turn: f64,
}

/// A step of the path of the line and arc tool.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Step {
    Line(P2),
    /// Through a point to the end.
    Arc(P2, P2),
}

impl Step {
    pub fn end(self) -> P2 {
        match self {
            Step::Line(p) | Step::Arc(_, p) => p,
        }
    }
}

/// Below this a drag makes nothing, mm.
const LEAST: f64 = 0.01;

/// `v` without the noise of the pointer's arithmetic.
fn tidy(v: f64) -> f64 {
    // Adding 0 turns -0 into 0.
    (v * 1e6).round() / 1e6 + 0.0
}

fn num(v: f64) -> Num {
    super::edit::num(tidy(v))
}

fn distance(a: P2, b: P2) -> f64 {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    (x * x + y * y).sqrt()
}

/// The shape that `tool` starts from: what a click without a drag offers to
/// type over. `None` for the line tool.
pub fn start_shape(tool: Tool, unit: DisplayUnit) -> Option<ArtworkKind> {
    let inch = unit == DisplayUnit::Inch;
    // Round sizes in the unit of the project.
    let v = |mm: f64, inches: f64| super::edit::num(if inch { inches * 25.4 } else { mm });
    Some(match tool {
        Tool::Rectangle => ArtworkKind::Rectangle {
            size: [v(100.0, 4.0), v(50.0, 2.0)],
            corner: Corners::SQUARE,
        },
        Tool::Circle => ArtworkKind::Circle {
            diameter: v(50.0, 2.0),
        },
        Tool::Ellipse => ArtworkKind::Ellipse {
            size: [v(80.0, 3.0), v(50.0, 2.0)],
        },
        Tool::Polygon => ArtworkKind::Polygon {
            sides: 6,
            diameter: v(60.0, 2.5),
        },
        Tool::Star => ArtworkKind::Star {
            points: 5,
            diameter: v(80.0, 3.0),
            inner: v(35.0, 1.25),
        },
        Tool::Slot => ArtworkKind::Slot {
            length: v(60.0, 2.5),
            width: v(10.0, 0.375),
        },
        Tool::Line => return None,
    })
}

/// The shape of a drag from `from` to `to`; `None` when it is too small. A
/// rectangle and an ellipse go from corner to corner, a circle, a polygon and
/// a star from the middle out, and a slot from the middle of one end to the
/// middle of the other.
pub fn dragged_shape(tool: Tool, from: P2, to: P2, unit: DisplayUnit) -> Option<Drawn> {
    let start = start_shape(tool, unit)?;
    let (w, h) = ((to[0] - from[0]).abs(), (to[1] - from[1]).abs());
    let mid = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
    let r = distance(from, to);
    let (mut centre, mut turn) = (mid, 0.0);
    let kind = match start {
        ArtworkKind::Rectangle { corner, .. } if w > LEAST && h > LEAST => ArtworkKind::Rectangle {
            size: [num(w), num(h)],
            corner,
        },
        ArtworkKind::Ellipse { .. } if w > LEAST && h > LEAST => ArtworkKind::Ellipse {
            size: [num(w), num(h)],
        },
        ArtworkKind::Circle { .. } if r > LEAST => {
            centre = from;
            ArtworkKind::Circle {
                diameter: num(2.0 * r),
            }
        }
        ArtworkKind::Polygon { sides, .. } if r > LEAST => {
            centre = from;
            ArtworkKind::Polygon {
                sides,
                diameter: num(2.0 * r),
            }
        }
        ArtworkKind::Star {
            points,
            diameter,
            inner,
        } if r > LEAST => {
            centre = from;
            ArtworkKind::Star {
                points,
                diameter: num(2.0 * r),
                inner: num(2.0 * r * inner.v / diameter.v),
            }
        }
        ArtworkKind::Slot { width, .. } if r > LEAST => {
            let angle = libm::atan2(to[1] - from[1], to[0] - from[0]).to_degrees();
            turn = tidy(angle.rem_euclid(360.0));
            ArtworkKind::Slot {
                length: num(r + width.v),
                width,
            }
        }
        _ => return None,
    };
    Some(Drawn { kind, centre, turn })
}

/// The centre of the circle through three points; `None` when they are on a
/// line.
fn circle(a: P2, b: P2, c: P2) -> Option<P2> {
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let (cx, cy) = (c[0] - a[0], c[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    if d.abs() <= 1e-6 * (distance(a, b) * distance(a, c)) {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    Some([
        a[0] + (cy * b2 - by * c2) / d,
        a[1] + (bx * c2 - cx * b2) / d,
    ])
}

/// The angle that the arc from `a` through `b` to `c` turns by, degrees.
pub fn sweep(a: P2, b: P2, c: P2) -> Option<f64> {
    let m = circle(a, b, c)?;
    let angle = |p: P2| libm::atan2(p[1] - m[1], p[0] - m[0]).to_degrees();
    let ahead = |p: P2| (angle(p) - angle(a)).rem_euclid(360.0);
    let (mid, end) = (ahead(b), ahead(c));
    let sweep = if mid <= end { end } else { end - 360.0 };
    (sweep.abs() > 1e-6 && sweep.abs() < 359.999).then_some(tidy(sweep))
}

/// The path of the steps from `from`, moved by `-by`.
fn path(from: P2, steps: &[Step], closed: bool, by: P2) -> Option<String> {
    let text = |p: P2| format!("{} {}", tidy(p[0] - by[0]), tidy(p[1] - by[1]));
    let mut out = format!("M {}", text(from));
    let mut at = from;
    for step in steps {
        let to = step.end();
        // A click twice at one place is one step.
        if text(at) == text(to) {
            continue;
        }
        match step {
            Step::Line(_) => out.push_str(&format!(" L {}", text(to))),
            Step::Arc(through, _) => match sweep(at, *through, to) {
                Some(a) => out.push_str(&format!(" A {} {a}", text(to))),
                None => out.push_str(&format!(" L {}", text(to))),
            },
        }
        at = to;
    }
    if at == from && out.split(' ').count() == 3 {
        return None;
    }
    if closed {
        out.push_str(" Z");
    }
    Some(out)
}

fn curves(path: String) -> ArtworkKind {
    ArtworkKind::Curves {
        from: None,
        curves: vec![ShapeCurve {
            id: "c1".into(),
            layer: None,
            color: None,
            path,
        }],
    }
}

/// The plain curve of the line and arc tool; `None` without a line or arc.
pub fn path_shape(from: P2, steps: &[Step], closed: bool) -> Option<Drawn> {
    let whole = curves(path(from, steps, closed, [0.0; 2])?);
    whole.check().ok()?;
    let b = shape_box(&whole)?;
    // Its curves are written about the middle of its box.
    let centre = [tidy((b[0] + b[2]) / 2.0), tidy((b[1] + b[3]) / 2.0)];
    let kind = curves(path(from, steps, closed, centre)?);
    kind.check().ok()?;
    Some(Drawn {
        kind,
        centre,
        turn: 0.0,
    })
}

/// Width and length of the sheet `id`, mm.
fn sheet_size(p: &Project, id: &str) -> Option<[f64; 2]> {
    let sheet = resolve_setup(p, id).ok()?.sheet?;
    Some([sheet.width?.v, sheet.length?.v])
}

/// The edit that adds `drawn` to `sheet` as one undo step.
///
/// # Errors
///
/// A message for the status line.
pub fn add_edit(s: &Snapshot, sheet: &str, drawn: &Drawn) -> Result<ModelEdit, String> {
    let gone = || tr("change-artwork-gone");
    s.project.setup(sheet).ok_or_else(gone)?;
    let size = sheet_size(&s.project, sheet).ok_or_else(|| tr("why-draw-size"))?;
    drawn.kind.check()?;
    let id = free_artwork_id(&s.project);
    // The anchor is the middle of its box, which is not the middle of a
    // triangle.
    let off = match shape_box(&drawn.kind) {
        Some(b) if drawn.turn == 0.0 => [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
        _ => [0.0; 2],
    };
    let mut x = Placed::new(&id);
    for i in 0..2 {
        x.at[i] = num(drawn.centre[i] + off[i] - size[i] / 2.0);
    }
    x.turn = num(drawn.turn);
    x.anchor = SheetAt::Centre;
    let what = match &drawn.kind {
        ArtworkKind::Rectangle { .. } => Tool::Rectangle,
        ArtworkKind::Circle { .. } => Tool::Circle,
        ArtworkKind::Ellipse { .. } => Tool::Ellipse,
        ArtworkKind::Polygon { .. } => Tool::Polygon,
        ArtworkKind::Star { .. } => Tool::Star,
        ArtworkKind::Slot { .. } => Tool::Slot,
        ArtworkKind::Curves { .. } | ArtworkKind::File { .. } => Tool::Line,
    };
    let number = id.trim_start_matches('a');
    let a = Artwork {
        name: format!("{} {number}", tr(what.label())),
        id,
        kind: drawn.kind.clone(),
    };
    Ok(ModelEdit::Group {
        label: "Draw a shape".into(),
        edits: vec![
            ModelEdit::Artwork(ArtworkEdit::add(None, &a)),
            ModelEdit::Artwork(ArtworkEdit::place(sheet, None, &x)),
        ],
    })
}

/// The edit that makes a second one of each of `ids`: the same settings, and
/// on `sheet` a little to the front and the right.
///
/// # Errors
///
/// A message for the status line.
pub fn duplicate_edit(
    s: &Snapshot,
    sheet: Option<&str>,
    ids: &[String],
) -> Result<ModelEdit, String> {
    let mut now = s.project.clone();
    let mut edits = Vec::new();
    for id in ids {
        let was = s
            .project
            .artwork(id)
            .ok_or_else(|| tr("change-artwork-gone"))?;
        let new = free_artwork_id(&now);
        let name = if was.name.is_empty() {
            String::new()
        } else {
            tr_args("artwork-copy-name", &[("name", &was.name)])
        };
        let a = Artwork {
            id: new.clone(),
            name,
            kind: was.kind.clone(),
        };
        let mut add = vec![ModelEdit::Artwork(ArtworkEdit::add(None, &a))];
        let placed = sheet.and_then(|sh| Some((sh, s.project.setup(sh)?.placed(id)?)));
        if let Some((sh, x)) = placed {
            let mut x = x.clone();
            x.artwork = new;
            x.at = [num(x.at[0].v + 10.0), num(x.at[1].v - 10.0)];
            add.push(ModelEdit::Artwork(ArtworkEdit::place(sh, None, &x)));
        }
        for e in add {
            now = fluut_model::edit::apply(&now, &e).map_err(|e| e.0)?.0;
            edits.push(e);
        }
    }
    Ok(ModelEdit::Group {
        label: "Duplicate artwork".into(),
        edits,
    })
}

/// The keys of the settings of a shape, and the message ids of their names.
fn keys(kind: &ArtworkKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        ArtworkKind::Rectangle { corner, .. } if corner.style == CornerStyle::Square => &[
            ("shape.size.0", "shape-width"),
            ("shape.size.1", "shape-height"),
            ("shape.corner.style", "shape-corner"),
        ],
        ArtworkKind::Rectangle { .. } => &[
            ("shape.size.0", "shape-width"),
            ("shape.size.1", "shape-height"),
            ("shape.corner.style", "shape-corner"),
            ("shape.corner.radius", "shape-radius"),
        ],
        ArtworkKind::Circle { .. } => &[("shape.diameter", "shape-diameter")],
        ArtworkKind::Ellipse { .. } => &[
            ("shape.size.0", "shape-width"),
            ("shape.size.1", "shape-height"),
        ],
        ArtworkKind::Polygon { .. } => &[
            ("shape.sides", "shape-sides"),
            ("shape.diameter", "shape-diameter"),
        ],
        ArtworkKind::Star { .. } => &[
            ("shape.points", "shape-points"),
            ("shape.diameter", "shape-diameter"),
            ("shape.inner", "shape-inner"),
        ],
        ArtworkKind::Slot { .. } => &[
            ("shape.length", "shape-length"),
            ("shape.width", "shape-slot-width"),
        ],
        ArtworkKind::Curves { .. } | ArtworkKind::File { .. } => &[],
    }
}

/// The rows of the settings of a shape; none for a drawing and plain curves.
pub fn setting_rows(kind: &ArtworkKind, unit: DisplayUnit) -> Vec<RowVm> {
    let length = |v: Num| {
        (
            RowWidget::Number {
                unit: unit_of(FieldKind::Length, unit),
            },
            crate::vm::inspector::num_text(v.v, FieldKind::Length, unit),
        )
    };
    let count = |n: u32| (RowWidget::Number { unit: None }, n.to_string());
    keys(kind)
        .iter()
        .filter_map(|&(key, label)| {
            let (widget, value) = match (key, kind) {
                ("shape.size.0", ArtworkKind::Rectangle { size, .. })
                | ("shape.size.0", ArtworkKind::Ellipse { size }) => length(size[0]),
                ("shape.size.1", ArtworkKind::Rectangle { size, .. })
                | ("shape.size.1", ArtworkKind::Ellipse { size }) => length(size[1]),
                ("shape.corner.style", ArtworkKind::Rectangle { corner, .. }) => {
                    let choices = CornerStyle::ALL.into_iter().map(|c| {
                        let id = format!("shape-corner-{}", c.as_str().replace('_', "-"));
                        (c.as_str().to_owned(), tr(&id))
                    });
                    (
                        RowWidget::Choice(choices.collect()),
                        corner.style.as_str().to_owned(),
                    )
                }
                ("shape.corner.radius", ArtworkKind::Rectangle { corner, .. }) => {
                    length(corner.radius)
                }
                ("shape.diameter", ArtworkKind::Circle { diameter })
                | ("shape.diameter", ArtworkKind::Polygon { diameter, .. })
                | ("shape.diameter", ArtworkKind::Star { diameter, .. }) => length(*diameter),
                ("shape.inner", ArtworkKind::Star { inner, .. }) => length(*inner),
                ("shape.length", ArtworkKind::Slot { length: v, .. })
                | ("shape.width", ArtworkKind::Slot { width: v, .. }) => length(*v),
                ("shape.sides", ArtworkKind::Polygon { sides, .. }) => count(*sides),
                ("shape.points", ArtworkKind::Star { points, .. }) => count(*points),
                _ => return None,
            };
            Some(plain(key, tr(label), widget, value))
        })
        .collect()
}

/// Puts the value `text` of the row `key` into the shape `kind`. A size is
/// calculated once, from an expression as in a toolpath.
///
/// # Errors
///
/// A message for display under the row. `kind` is not changed then.
pub fn set_setting(
    kind: &mut ArtworkKind,
    key: &str,
    text: &str,
    unit: DisplayUnit,
) -> Result<(), String> {
    let text = text.trim();
    let eval = |field: FieldKind| {
        evaluate(text, EntryUnit::of(field, unit), None).map_err(|e| {
            let text = format!("{text} ({e})");
            tr_args("inspector-invalid-entry", &[("text", &text)])
        })
    };
    let length = || eval(FieldKind::Length).map(num);
    let count = || {
        let v = eval(FieldKind::Count)?;
        if v.fract() != 0.0 || !(0.0..=1e6).contains(&v) {
            return Err(tr("shape-whole-number"));
        }
        Ok(v as u32)
    };
    let mut new = kind.clone();
    match (key, &mut new) {
        ("shape.size.0", ArtworkKind::Rectangle { size, .. } | ArtworkKind::Ellipse { size }) => {
            size[0] = length()?;
        }
        ("shape.size.1", ArtworkKind::Rectangle { size, .. } | ArtworkKind::Ellipse { size }) => {
            size[1] = length()?;
        }
        ("shape.corner.style", ArtworkKind::Rectangle { size, corner }) => {
            let style = CornerStyle::ALL.into_iter().find(|c| c.as_str() == text);
            corner.style = style.ok_or("no such corner")?;
            // A corner that is not square needs a radius to show.
            if corner.style != CornerStyle::Square && corner.radius.v == 0.0 {
                corner.radius = num((size[0].v.min(size[1].v) / 8.0 * 2.0).round() / 2.0);
            }
        }
        ("shape.corner.radius", ArtworkKind::Rectangle { corner, .. }) => {
            corner.radius = length()?;
        }
        (
            "shape.diameter",
            ArtworkKind::Circle { diameter }
            | ArtworkKind::Polygon { diameter, .. }
            | ArtworkKind::Star { diameter, .. },
        ) => *diameter = length()?,
        ("shape.inner", ArtworkKind::Star { inner, .. }) => *inner = length()?,
        ("shape.length", ArtworkKind::Slot { length: v, .. })
        | ("shape.width", ArtworkKind::Slot { width: v, .. }) => *v = length()?,
        ("shape.sides", ArtworkKind::Polygon { sides, .. }) => *sides = count()?,
        ("shape.points", ArtworkKind::Star { points, .. }) => *points = count()?,
        _ => return Err("no such field".to_owned()),
    }
    new.check()?;
    *kind = new;
    Ok(())
}

/// The edit that sets one row of the settings of the shape `id`.
///
/// # Errors
///
/// A message for display under the row.
pub fn setting_edit(
    s: &Snapshot,
    id: &str,
    key: &str,
    text: &str,
    unit: DisplayUnit,
) -> Result<Option<ModelEdit>, String> {
    let was = s
        .project
        .artwork(id)
        .ok_or_else(|| tr("change-artwork-gone"))?;
    let mut a = was.clone();
    set_setting(&mut a.kind, key, text, unit)?;
    let name = key.split('.').nth(1).unwrap_or_default();
    let value = artwork_value(&a, name);
    Ok((value != artwork_value(was, name)).then(|| {
        ModelEdit::Artwork(ArtworkEdit::Set {
            artwork: id.to_owned(),
            key: name.to_owned(),
            value,
        })
    }))
}

#[cfg(test)]
mod tests;
