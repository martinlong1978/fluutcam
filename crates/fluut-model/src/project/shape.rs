// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings of shapes (D19 §3.3, #139), and which of them are possible.
//! The curves are made in `fluut-core`.

use super::{ArtworkKind, Num};

/// The largest size of a shape, mm. A sheet is far smaller.
pub const MAX_SIZE: f64 = 1e6;
/// The most sides of a polygon and points of a star.
pub const MAX_POINTS: u32 = 200;
/// The largest number of pieces of one plain curve.
const MAX_PIECES: usize = 100_000;

/// What the corners of a rectangle are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CornerStyle {
    #[default]
    Square,
    Round,
    Chamfer,
    /// A quarter circle round the corner is cut away.
    CutIn,
}

impl CornerStyle {
    pub const ALL: [CornerStyle; 4] = [
        CornerStyle::Square,
        CornerStyle::Round,
        CornerStyle::Chamfer,
        CornerStyle::CutIn,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            CornerStyle::Square => "square",
            CornerStyle::Round => "round",
            CornerStyle::Chamfer => "chamfer",
            CornerStyle::CutIn => "cut_in",
        }
    }
}

/// The corners of a rectangle. `radius` is the radius of the quarter circle,
/// or the length that a chamfer takes off each side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Corners {
    pub style: CornerStyle,
    pub radius: Num,
}

impl Corners {
    pub const SQUARE: Corners = Corners {
        style: CornerStyle::Square,
        radius: Num { v: 0.0, int: true },
    };
}

/// One plain curve: a line, a run of lines and arcs, or one that is closed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ShapeCurve {
    /// `c1`, `c2`, …: a pick names it.
    pub id: String,
    pub layer: Option<String>,
    pub color: Option<String>,
    /// `M x y`, then `L x y` and `A x y degrees`, and `Z` to close (D19
    /// §3.3).
    pub path: String,
}

/// One line or arc of a path, mm and degrees.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PathPiece {
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// The angle that an arc turns by, counter-clockwise positive. `None` for
    /// a line.
    pub sweep: Option<f64>,
}

/// The lines and arcs of a path string.
pub fn pieces(path: &str) -> Result<Vec<PathPiece>, String> {
    let mut words = path.split_ascii_whitespace();
    let mut out = Vec::new();
    let mut start = None;
    let mut at = [0.0; 2];
    let mut closed = false;
    while let Some(op) = words.next() {
        let mut number = || {
            words
                .next()
                .and_then(|w| w.parse::<f64>().ok())
                .filter(|v| v.is_finite() && v.abs() <= MAX_SIZE)
                .ok_or_else(|| "a number is missing or cannot be used".to_owned())
        };
        if closed {
            return Err("nothing may follow Z".into());
        }
        if op == "M" {
            if start.is_some() {
                return Err("a curve has only one M".into());
            }
            at = [number()?, number()?];
            start = Some(at);
            continue;
        }
        let Some(start) = start else {
            return Err("the path does not begin with M".into());
        };
        let (to, sweep) = match op {
            "L" => ([number()?, number()?], None),
            "A" => {
                let to = [number()?, number()?];
                let a = number()?;
                if a == 0.0 || a.abs() >= 360.0 {
                    return Err("an arc turns by less than 360 degrees, not by 0".into());
                }
                (to, Some(a))
            }
            "Z" => {
                closed = true;
                if at == start {
                    continue;
                }
                (start, None)
            }
            _ => return Err(format!("`{op}` is not M, L, A or Z")),
        };
        if to == at {
            return Err("a line or arc ends where it starts".into());
        }
        if out.len() >= MAX_PIECES {
            return Err("the path is too long".into());
        }
        out.push(PathPiece {
            from: at,
            to,
            sweep,
        });
        at = to;
    }
    if out.is_empty() {
        return Err("the path has no line and no arc".into());
    }
    Ok(out)
}

fn size(what: &str, n: Num) -> Result<f64, String> {
    if n.v > 0.0 && n.v <= MAX_SIZE {
        Ok(n.v)
    } else {
        Err(format!(
            "art.shape.size: the {what} must be more than 0 and at most {MAX_SIZE} mm"
        ))
    }
}

fn count(n: u32) -> Result<(), String> {
    if (3..=MAX_POINTS).contains(&n) {
        Ok(())
    } else {
        Err(format!(
            "art.shape.points: the number must be from 3 to {MAX_POINTS}"
        ))
    }
}

impl ArtworkKind {
    /// An artwork of kind `name` before its settings are read.
    pub(super) fn blank(name: &str) -> ArtworkKind {
        let n = Num::int(0);
        match name {
            "rectangle" => ArtworkKind::Rectangle {
                size: [n; 2],
                corner: Corners::SQUARE,
            },
            "circle" => ArtworkKind::Circle { diameter: n },
            "ellipse" => ArtworkKind::Ellipse { size: [n; 2] },
            "polygon" => ArtworkKind::Polygon {
                sides: 0,
                diameter: n,
            },
            "star" => ArtworkKind::Star {
                points: 0,
                diameter: n,
                inner: n,
            },
            "slot" => ArtworkKind::Slot {
                length: n,
                width: n,
            },
            "curves" => ArtworkKind::Curves {
                from: None,
                curves: Vec::new(),
            },
            _ => ArtworkKind::File {
                source: String::new(),
                layers: None,
            },
        }
    }

    /// Whether the settings describe a shape that can be drawn. The message
    /// begins with its code.
    pub fn check(&self) -> Result<(), String> {
        match self {
            ArtworkKind::File { .. } => Ok(()),
            ArtworkKind::Rectangle { size: s, corner } => {
                let w = size("width", s[0])?;
                let h = size("height", s[1])?;
                let r = corner.radius.v;
                if corner.style == CornerStyle::Square {
                    return if (0.0..=MAX_SIZE).contains(&r) {
                        Ok(())
                    } else {
                        Err("art.shape.corner: the corner radius cannot be below 0".into())
                    };
                }
                let short = w.min(h);
                if r <= 0.0 {
                    Err("art.shape.corner: the corner radius must be more than 0".into())
                } else if 2.0 * r > short
                    || (corner.style == CornerStyle::CutIn && 2.0 * r >= short)
                {
                    Err(format!(
                        "art.shape.corner: a corner radius of {r} mm is too large for a side of \
                         {short} mm"
                    ))
                } else {
                    Ok(())
                }
            }
            ArtworkKind::Circle { diameter } => size("diameter", *diameter).map(drop),
            ArtworkKind::Ellipse { size: s } => {
                size("width", s[0])?;
                size("height", s[1]).map(drop)
            }
            ArtworkKind::Polygon { sides, diameter } => {
                count(*sides)?;
                size("diameter", *diameter).map(drop)
            }
            ArtworkKind::Star {
                points,
                diameter,
                inner,
            } => {
                count(*points)?;
                let outer = size("diameter", *diameter)?;
                if size("inner diameter", *inner)? < outer {
                    Ok(())
                } else {
                    Err(
                        "art.shape.inner: the inner diameter must be less than the outer \
                         diameter"
                            .into(),
                    )
                }
            }
            ArtworkKind::Slot { length, width } => {
                let l = size("length", *length)?;
                if size("width", *width)? <= l {
                    Ok(())
                } else {
                    Err("art.shape.slot: a slot cannot be shorter than its width".into())
                }
            }
            ArtworkKind::Curves { curves, .. } => {
                for (i, c) in curves.iter().enumerate() {
                    let ok = !c.id.is_empty()
                        && (c.id.chars())
                            .all(|x| x.is_ascii_alphanumeric() || x == '-' || x == '_');
                    if !ok || curves[..i].iter().any(|o| o.id == c.id) {
                        return Err(format!(
                            "art.shape.path: `{}` cannot be the id of a curve here: each curve \
                             needs its own, of letters, digits, - and _",
                            c.id
                        ));
                    }
                    pieces(&c.path)
                        .map_err(|e| format!("art.shape.path: curve `{}`: {e}", c.id))?;
                }
                if curves.is_empty() {
                    return Err("art.shape.path: there is no curve".into());
                }
                Ok(())
            }
        }
    }
}
