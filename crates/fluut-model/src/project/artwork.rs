// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork and where it lies on a Sheet (D19 §3.3): the settings, and how
//! the project file has them. The curves are made in `fluut-core`.

use super::read::{LoadError, R, err};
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
}

impl ArtworkKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ArtworkKind::File { .. } => "file",
        }
    }
}

/// The names of the kinds.
const KINDS: [&str; 1] = ["file"];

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

    /// The geometry source that it draws.
    pub fn source(&self) -> &str {
        match &self.kind {
            ArtworkKind::File { source, .. } => source,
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
pub(crate) const ARTWORK_KEYS: [&str; 3] = ["name", "source", "layers"];

/// The keys of a place that can change, in file order after `artwork`.
pub(crate) const PLACED_KEYS: [&str; 7] = [
    "anchor", "at", "turn", "scale", "mirror", "locked", "hidden",
];

pub(super) fn pair(n: &[Num; 2]) -> String {
    format!("[{}, {}]", n[0].to_toml(), n[1].to_toml())
}

/// The file value of `k`, or `None` when absent.
pub(crate) fn artwork_value(a: &Artwork, k: &str) -> Option<String> {
    let ArtworkKind::File { source, layers } = &a.kind;
    match k {
        "name" => Some(quote(&a.name)),
        "source" => Some(quote(source)),
        "layers" => layers.as_ref().map(|l| {
            let l: Vec<String> = l.iter().map(|x| quote(x)).collect();
            format!("[{}]", l.join(", "))
        }),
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
    b.opt("name", artwork_value(a, "name"));
    b.put("kind", quote(a.kind.as_str()));
    for k in &ARTWORK_KEYS[1..] {
        b.opt(k, artwork_value(a, k));
    }
    b.write(out, "");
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
        self.unknown(t, &["id", "name", "kind", "source", "layers"]);
        let kind = self.req_str(t, "kind")?;
        self.one_of("kind", &kind, &KINDS)?;
        self.req_str(t, "source")?;
        let mut a = Artwork::file(&self.req_str(t, "id")?, "", "");
        for k in ARTWORK_KEYS {
            if let Some(v) = t.get(k) {
                self.artwork_key(&mut a, k, Some(v))?;
            }
        }
        Ok(a)
    }

    /// Sets one of [`ARTWORK_KEYS`] from its file value; `None` for what an
    /// absent one means.
    pub(crate) fn artwork_key(&mut self, a: &mut Artwork, k: &str, v: Option<&Value>) -> R<()> {
        let ArtworkKind::File { source, layers } = &mut a.kind;
        match (k, v) {
            ("name", None) => a.name.clear(),
            ("name", Some(v)) => a.name = self.str_of(k, v)?,
            ("source", Some(v)) => *source = self.str_of(k, v)?,
            ("layers", None) => *layers = None,
            ("layers", Some(v)) => {
                let list = self.strs_of(k, v)?;
                if list.is_empty() {
                    return err(format!(
                        "`{}` names no layer: leave it out for all of them",
                        self.key(k)
                    ));
                }
                *layers = Some(list);
            }
            _ => return err(format!("`{}` cannot be changed so", self.key(k))),
        }
        Ok(())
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
