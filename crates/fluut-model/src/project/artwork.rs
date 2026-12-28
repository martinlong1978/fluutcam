// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork and where it lies on a Sheet (D19 §3.3): the settings, and how
//! the project file has them. The curves are made in `fluut-core`.

use super::read::{LoadError, R, err};
use super::shape::{CornerStyle, Corners, MAX_POINTS, ShapeCurve};
use super::write::Block;
use super::*;
use crate::params::value::quote;
use toml::{Table, Value};

/// Something drawn, that Sheets place and toolpaths pick.
#[derive(Clone, PartialEq, Debug)]
pub struct Artwork {
    pub id: String,
    pub name: String,
    pub kind: ArtworkKind,
}

/// Where the curves of an artwork come from.
#[derive(Clone, PartialEq, Debug)]
pub enum ArtworkKind {
    /// The drawing `source`, a DXF or SVG file of the project.
    File {
        source: String,
        /// Only the curves on these layers; `None` for all.
        layers: Option<Vec<String>>,
    },
    /// Width and height, mm.
    Rectangle {
        size: [Num; 2],
        corner: Corners,
    },
    Circle {
        diameter: Num,
    },
    /// Width and height, mm.
    Ellipse {
        size: [Num; 2],
    },
    /// A regular polygon: the number of sides, and the diameter of the circle
    /// through its corners.
    Polygon {
        sides: u32,
        diameter: Num,
    },
    /// The diameters of the circles through the outer and the inner points.
    Star {
        points: u32,
        diameter: Num,
        inner: Num,
    },
    /// Length from end to end, and width; the ends are half circles.
    Slot {
        length: Num,
        width: Num,
    },
    /// Plain lines and arcs.
    Curves {
        /// For information: the artwork that they were made from.
        from: Option<String>,
        curves: Vec<ShapeCurve>,
    },
}

impl ArtworkKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ArtworkKind::File { .. } => "file",
            ArtworkKind::Rectangle { .. } => "rectangle",
            ArtworkKind::Circle { .. } => "circle",
            ArtworkKind::Ellipse { .. } => "ellipse",
            ArtworkKind::Polygon { .. } => "polygon",
            ArtworkKind::Star { .. } => "star",
            ArtworkKind::Slot { .. } => "slot",
            ArtworkKind::Curves { .. } => "curves",
        }
    }
}

/// The names of the kinds.
const KINDS: [&str; 8] = [
    "file",
    "rectangle",
    "circle",
    "ellipse",
    "polygon",
    "star",
    "slot",
    "curves",
];

/// The keys that an artwork of this kind has, besides `id`, `name` and
/// `kind`.
fn kind_keys(kind: &str) -> &'static [&'static str] {
    match kind {
        "file" => &["source", "layers"],
        "rectangle" => &["size", "corner"],
        "circle" => &["diameter"],
        "ellipse" => &["size"],
        "polygon" => &["sides", "diameter"],
        "star" => &["points", "diameter", "inner"],
        "slot" => &["length", "width"],
        _ => &["from", "curve"],
    }
}

impl Artwork {
    /// All of the drawing `source`.
    pub fn file(id: &str, name: &str, source: &str) -> Artwork {
        Artwork {
            id: id.to_owned(),
            name: name.to_owned(),
            kind: ArtworkKind::File {
                source: source.to_owned(),
                layers: None,
            },
        }
    }

    /// The geometry source that it draws. A shape has none.
    pub fn source(&self) -> Option<&str> {
        match &self.kind {
            ArtworkKind::File { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// An artwork on a Sheet. It is made larger, then mirrored, then turned; at
/// last it is moved so that its `anchor` lies at `at`.
#[derive(Clone, PartialEq, Debug)]
pub struct Placed {
    pub artwork: String,
    /// A place of the sheet, and the same place of the box round the artwork
    /// as it lies.
    pub anchor: SheetAt,
    /// From the place of the sheet to that of the artwork: X, Y, mm.
    pub at: [Num; 2],
    /// Degrees, counter-clockwise seen from above.
    pub turn: Num,
    /// Factors in X and Y of the artwork, above 0.
    pub scale: [Num; 2],
    /// Left and right are exchanged.
    pub mirror: bool,
    /// The window does not move it.
    pub locked: bool,
    /// The window does not draw it. It still cuts.
    pub hidden: bool,
}

impl Placed {
    /// In the middle of the sheet, as it is drawn.
    pub fn new(artwork: &str) -> Placed {
        Placed {
            artwork: artwork.to_owned(),
            anchor: SheetAt::Centre,
            at: [Num::int(0); 2],
            turn: Num::int(0),
            scale: [Num::int(1); 2],
            mirror: false,
            locked: false,
            hidden: false,
        }
    }
}

/// The keys of an artwork that can change, in file order after `id`.
pub(crate) const ARTWORK_KEYS: [&str; 13] = [
    "name", "source", "layers", "size", "corner", "sides", "points", "diameter", "inner", "length",
    "width", "from", "curve",
];

/// The keys of a place that can change, in file order after `artwork`.
pub(crate) const PLACED_KEYS: [&str; 7] = [
    "anchor", "at", "turn", "scale", "mirror", "locked", "hidden",
];

pub(super) fn pair(n: &[Num; 2]) -> String {
    format!("[{}, {}]", n[0].to_toml(), n[1].to_toml())
}

fn list(l: &[String]) -> String {
    let l: Vec<String> = l.iter().map(|x| quote(x)).collect();
    format!("[{}]", l.join(", "))
}

fn curve_keys(c: &ShapeCurve) -> [(&'static str, Option<String>); 4] {
    [
        ("id", Some(quote(&c.id))),
        ("layer", c.layer.as_deref().map(quote)),
        ("color", c.color.as_deref().map(quote)),
        ("path", Some(quote(&c.path))),
    ]
}

/// The file value of `k`, or `None` when absent.
/// The value of the key `k` of `a` as inline TOML; `None` when the key is not
/// written.
pub fn artwork_value(a: &Artwork, k: &str) -> Option<String> {
    use ArtworkKind as K;
    let num = |n: &Num| Some(n.to_toml());
    match (k, &a.kind) {
        ("name", _) => Some(quote(&a.name)),
        ("source", K::File { source, .. }) => Some(quote(source)),
        ("layers", K::File { layers, .. }) => layers.as_ref().map(|l| list(l)),
        ("size", K::Rectangle { size, .. } | K::Ellipse { size }) => Some(pair(size)),
        // A square corner keeps its radius, so that the style can go back.
        ("corner", K::Rectangle { corner, .. }) => (*corner != Corners::SQUARE).then(|| {
            format!(
                "{{ style = {}, radius = {} }}",
                quote(corner.style.as_str()),
                corner.radius.to_toml()
            )
        }),
        ("sides", K::Polygon { sides, .. }) => Some(sides.to_string()),
        ("points", K::Star { points, .. }) => Some(points.to_string()),
        (
            "diameter",
            K::Circle { diameter } | K::Polygon { diameter, .. } | K::Star { diameter, .. },
        ) => num(diameter),
        ("inner", K::Star { inner, .. }) => num(inner),
        ("length", K::Slot { length, .. }) => num(length),
        ("width", K::Slot { width, .. }) => num(width),
        ("from", K::Curves { from, .. }) => from.as_deref().map(quote),
        ("curve", K::Curves { curves, .. }) => {
            let one = |c: &ShapeCurve| {
                let keys = curve_keys(c).into_iter();
                let keys: Vec<String> = keys
                    .filter_map(|(k, v)| Some(format!("{k} = {}", v?)))
                    .collect();
                format!("{{ {} }}", keys.join(", "))
            };
            let all: Vec<String> = curves.iter().map(one).collect();
            Some(format!("[{}]", all.join(", ")))
        }
        _ => None,
    }
}

/// The file value of `k`, or `None` when it is what an absent one means.
pub(crate) fn placed_value(p: &Placed, k: &str) -> Option<String> {
    let set = |on: bool| on.then(|| "true".to_owned());
    match k {
        "anchor" => Some(quote(p.anchor.as_str())),
        "at" => Some(pair(&p.at)),
        "turn" => (p.turn != Num::int(0)).then(|| p.turn.to_toml()),
        "scale" => (p.scale != [Num::int(1); 2]).then(|| pair(&p.scale)),
        "mirror" => set(p.mirror),
        "locked" => set(p.locked),
        "hidden" => set(p.hidden),
        _ => None,
    }
}

pub(crate) fn write_artwork(out: &mut String, a: &Artwork) {
    out.push_str("\n[[artwork]]\n");
    let mut b = Block::new();
    b.put("id", quote(&a.id));
    b.opt(
        "name",
        artwork_value(a, "name").filter(|_| !a.name.is_empty()),
    );
    b.put("kind", quote(a.kind.as_str()));
    // The curves are tables of their own, after the keys.
    for k in kind_keys(a.kind.as_str()).iter().filter(|k| **k != "curve") {
        b.opt(k, artwork_value(a, k));
    }
    b.write(out, "");
    if let ArtworkKind::Curves { curves, .. } = &a.kind {
        for c in curves {
            out.push_str("\n  [[artwork.curve]]\n");
            let mut b = Block::new();
            for (k, v) in curve_keys(c) {
                b.opt(k, v);
            }
            b.write(out, "  ");
        }
    }
}

pub(crate) fn write_placed(out: &mut String, p: &Placed) {
    out.push_str("\n  [[setup.artwork]]\n");
    let mut b = Block::new();
    b.put("artwork", quote(&p.artwork));
    for k in PLACED_KEYS {
        b.opt(k, placed_value(p, k));
    }
    b.write(out, "  ");
}

impl Cx<'_> {
    pub(super) fn artwork(&mut self, t: &Table) -> R<Artwork> {
        let kind = self.req_str(t, "kind")?;
        self.one_of("kind", &kind, &KINDS)?;
        let keys = kind_keys(&kind);
        let known = |k: &&String| {
            ["id", "name", "kind"].contains(&k.as_str()) || keys.contains(&k.as_str())
        };
        if kind == "file" {
            let mut all = vec!["id", "name", "kind"];
            all.extend(keys);
            self.unknown(t, &all);
        } else if let Some(k) = t.keys().find(|k| !known(k)) {
            // A setting of a shape that is not read would cut another shape.
            return err(format!("`{}` is not known for a {kind}", self.key(k)));
        }
        let required: &[&str] = match kind.as_str() {
            "file" => &["source"],
            "rectangle" | "ellipse" => &["size"],
            "curves" => &["curve"],
            _ => keys,
        };
        if let Some(k) = required.iter().find(|k| !t.contains_key(**k)) {
            return err(format!("`{}` is missing", self.key(k)));
        }
        let mut a = Artwork {
            id: self.req_str(t, "id")?,
            name: String::new(),
            kind: ArtworkKind::blank(&kind),
        };
        for k in ["name"].iter().chain(keys) {
            if let Some(v) = t.get(*k) {
                self.set_key(&mut a, k, Some(v))?;
            }
        }
        self.checked(&a)?;
        Ok(a)
    }

    fn checked(&self, a: &Artwork) -> R<()> {
        a.kind.check().or_else(|e| {
            let name = if a.name.is_empty() { &a.id } else { &a.name };
            err(format!("{e} ({name})"))
        })
    }

    /// Sets one of [`ARTWORK_KEYS`] from its file value; `None` for what an
    /// absent one means. What is not possible afterwards is refused.
    pub(crate) fn artwork_key(&mut self, a: &mut Artwork, k: &str, v: Option<&Value>) -> R<()> {
        self.set_key(a, k, v)?;
        self.checked(a)
    }

    fn set_key(&mut self, a: &mut Artwork, k: &str, v: Option<&Value>) -> R<()> {
        use ArtworkKind as K;
        let kind = a.kind.as_str();
        if k != "name" && !kind_keys(kind).contains(&k) {
            return err(format!("a {kind} has no `{k}`"));
        }
        match (k, v, &mut a.kind) {
            ("name", None, _) => a.name.clear(),
            ("name", Some(v), _) => a.name = self.str_of(k, v)?,
            ("source", Some(v), K::File { source, .. }) => *source = self.str_of(k, v)?,
            ("layers", None, K::File { layers, .. }) => *layers = None,
            ("layers", Some(v), K::File { layers, .. }) => {
                let list = self.strs_of(k, v)?;
                if list.is_empty() {
                    return err(format!(
                        "`{}` names no layer: leave it out for all of them",
                        self.key(k)
                    ));
                }
                *layers = Some(list);
            }
            ("size", Some(v), K::Rectangle { size, .. } | K::Ellipse { size }) => {
                *size = self.num2(v, k)?;
            }
            ("corner", v, K::Rectangle { corner, .. }) => *corner = self.corners(v)?,
            ("sides", Some(v), K::Polygon { sides, .. }) => *sides = self.count(v, k)?,
            ("points", Some(v), K::Star { points, .. }) => *points = self.count(v, k)?,
            (
                "diameter",
                Some(v),
                K::Circle { diameter } | K::Polygon { diameter, .. } | K::Star { diameter, .. },
            ) => *diameter = self.num(v, k)?,
            ("inner", Some(v), K::Star { inner, .. }) => *inner = self.num(v, k)?,
            ("length", Some(v), K::Slot { length, .. }) => *length = self.num(v, k)?,
            ("width", Some(v), K::Slot { width, .. }) => *width = self.num(v, k)?,
            ("from", v, K::Curves { from, .. }) => {
                *from = v.map(|v| self.str_of(k, v)).transpose()?;
            }
            ("curve", Some(v), K::Curves { curves, .. }) => *curves = self.shape_curves(v)?,
            _ => return err(format!("`{}` cannot be changed so", self.key(k))),
        }
        Ok(())
    }

    /// A number of sides or points: a whole number.
    fn count(&self, v: &Value, k: &str) -> R<u32> {
        let n = self.num(v, k)?.v;
        if n.fract() != 0.0 || !(3.0..=f64::from(MAX_POINTS)).contains(&n) {
            return err(format!(
                "art.shape.points: `{}` must be a whole number from 3 to {MAX_POINTS}",
                self.key(k)
            ));
        }
        Ok(n as u32)
    }

    fn corners(&self, v: Option<&Value>) -> R<Corners> {
        let Some(v) = v else {
            return Ok(Corners::SQUARE);
        };
        let Some(t) = v.as_table() else {
            return err(format!(
                "`{}`: expected {{ style, radius }}",
                self.key("corner")
            ));
        };
        if let Some(k) = t.keys().find(|k| *k != "style" && *k != "radius") {
            return err(format!("`{}.{k}` is not known", self.key("corner")));
        }
        let style = match t.get("style") {
            Some(v) => {
                let s = self.str_of("corner.style", v)?;
                self.pick("corner.style", &s, &CornerStyle::ALL, CornerStyle::as_str)?
            }
            None => CornerStyle::Square,
        };
        let radius = match t.get("radius") {
            Some(v) => self.num(v, "corner.radius")?,
            None => Num::int(0),
        };
        Ok(Corners { style, radius })
    }

    fn shape_curves(&self, v: &Value) -> R<Vec<ShapeCurve>> {
        let bad = || err(format!("`{}`: expected tables", self.key("curve")));
        let Some(list) = v.as_array() else {
            return bad();
        };
        let mut out = Vec::new();
        for x in list {
            let Some(t) = x.as_table() else {
                return bad();
            };
            let known = ["id", "layer", "color", "path"];
            if let Some(k) = t.keys().find(|k| !known.contains(&k.as_str())) {
                return err(format!("`{}.{k}` is not known", self.key("curve")));
            }
            let get = |k: &str| t.get(k).map(|v| self.str_of(k, v)).transpose();
            out.push(ShapeCurve {
                id: get("id")?.unwrap_or_default(),
                layer: get("layer")?,
                color: get("color")?,
                path: get("path")?.unwrap_or_default(),
            });
        }
        Ok(out)
    }

    /// A `[[setup.artwork]]` table. A key that nobody knows is an error here:
    /// without it the artwork would lie, and be cut, in another place.
    pub(super) fn placed(&mut self, t: &Table) -> R<Placed> {
        let known = |k: &&String| *k != "artwork" && !PLACED_KEYS.contains(&k.as_str());
        if let Some(k) = t.keys().find(known) {
            return err(format!("`{}` is not known", self.key(k)));
        }
        let mut p = Placed::new(&self.req_str(t, "artwork")?);
        for k in PLACED_KEYS {
            match t.get(k) {
                Some(v) => self.placed_key(&mut p, k, Some(v))?,
                None if k == "anchor" || k == "at" => {
                    return err(format!("`{}` is missing", self.key(k)));
                }
                None => {}
            }
        }
        Ok(p)
    }

    /// Sets one of [`PLACED_KEYS`] from its file value; `None` for what an
    /// absent one means.
    pub(crate) fn placed_key(&mut self, p: &mut Placed, k: &str, v: Option<&Value>) -> R<()> {
        let flag = |v: Option<&Value>| v.map_or(Ok(false), |v| self.bool_of(k, v));
        match (k, v) {
            ("anchor", Some(v)) => {
                let s = self.str_of(k, v)?;
                p.anchor = self.pick(k, &s, &SheetAt::ALL, SheetAt::as_str)?;
            }
            ("at", Some(v)) => p.at = self.num2(v, k)?,
            ("turn", v) => p.turn = v.map_or(Ok(Num::int(0)), |v| self.num(v, k))?,
            ("scale", v) => {
                let s = v.map_or(Ok([Num::int(1); 2]), |v| self.num2(v, k))?;
                if s.iter().any(|n| n.v <= 0.0) {
                    return err(format!(
                        "`{}`: each factor must be more than 0",
                        self.key(k)
                    ));
                }
                p.scale = s;
            }
            ("mirror", v) => p.mirror = flag(v)?,
            ("locked", v) => p.locked = flag(v)?,
            ("hidden", v) => p.hidden = flag(v)?,
            _ => return err(format!("`{}` cannot be changed so", self.key(k))),
        }
        Ok(())
    }

    pub(super) fn num2(&self, v: &Value, k: &str) -> R<[Num; 2]> {
        match v.as_array().map(Vec::as_slice) {
            Some([x, y]) => Ok([self.num(x, k)?, self.num(y, k)?]),
            _ => err(format!("`{}`: expected [x, y]", self.key(k))),
        }
    }
}

/// Each Sheet has an artwork once: a pick names it, and would not say which
/// of two it means.
pub(crate) fn check_places(p: &Project) -> R<()> {
    for s in &p.setups {
        for (i, x) in s.artwork.iter().enumerate() {
            if s.artwork[..i].iter().any(|y| y.artwork == x.artwork) {
                return Err(LoadError(format!(
                    "artwork `{}` is twice on Setup `{}`",
                    x.artwork, s.id
                )));
            }
        }
    }
    Ok(())
}
