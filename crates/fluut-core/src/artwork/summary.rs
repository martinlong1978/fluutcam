// SPDX-License-Identifier: MIT OR Apache-2.0

//! What lists and the inspector say of an artwork, whatever its place on a
//! Sheet.

use super::{Box2, bounds, drawing};
use crate::store::ModelStore;
use fluut_cam::geometry::{BodyGeom, SetupBody, edge_id};
use fluut_model::project::Project;
use fluut_topo::{CurveLook, WireCurve};

/// An artwork in short.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Summary {
    /// Width and height as it is drawn, mm: of the curves that the drawing
    /// shows, or of all when it shows none. `None` without a curve.
    pub size: Option<[f64; 2]>,
    /// The box of that size in the coordinates of the drawing.
    pub(super) room: Option<Box2>,
    /// How many curves the drawing shows, and how many it hides.
    pub shown: usize,
    pub hidden: usize,
    /// `#rrggbb`, when everything that it shows has this colour.
    pub colour: Option<String>,
    /// Its layers, or its outermost groups when it has no layers, in the
    /// order of the file. Empty when there are not two of them.
    pub parts: Vec<Part>,
}

/// A layer or a group of a drawing.
#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    /// `None` for the curves that are in no layer or group.
    pub name: Option<String>,
    /// `#rrggbb`, when all of it has this colour.
    pub colour: Option<String>,
    /// The ids of the curves that the drawing shows, as a pick has them.
    pub curves: Vec<String>,
}

/// Colours of several curves: one, or not one.
#[derive(Default)]
struct Colour(Option<Option<String>>);

impl Colour {
    fn add(&mut self, c: Option<&String>) {
        match &self.0 {
            None => self.0 = Some(c.cloned()),
            Some(x) if x.as_ref() == c => {}
            Some(_) => self.0 = Some(None),
        }
    }
}

type NameOf = fn(&CurveLook) -> Option<&str>;

fn parts(bodies: &[SetupBody], name: NameOf) -> Vec<Part> {
    let mut out: Vec<(Part, Colour)> = Vec::new();
    for (id, look) in shown(bodies) {
        let n = look.and_then(name);
        let at = out.iter().position(|(p, _)| p.name.as_deref() == n);
        let at = at.unwrap_or_else(|| {
            let part = Part {
                name: n.map(str::to_owned),
                colour: None,
                curves: Vec::new(),
            };
            out.push((part, Colour::default()));
            out.len() - 1
        });
        out[at].0.curves.push(id);
        out[at].1.add(look.and_then(|l| l.color.as_ref()));
    }
    out.into_iter()
        .map(|(p, c)| Part {
            colour: c.0.flatten(),
            ..p
        })
        .collect()
}

/// The curves that a drawing shows: their ids, and how they look.
fn shown(bodies: &[SetupBody]) -> impl Iterator<Item = (String, Option<&CurveLook>)> {
    bodies.iter().flat_map(|b| {
        let w = match &b.geom {
            BodyGeom::Wire(w) => Some(w),
            BodyGeom::Brep(_) => None,
        };
        w.into_iter().flat_map(move |w| {
            let on = (0..w.curves.len()).filter(|i| !w.is_hidden(*i));
            on.map(move |i| (edge_id(&b.id, w.number(i)), w.look(i)))
        })
    })
}

impl Summary {
    pub(super) fn of(bodies: &[SetupBody]) -> Summary {
        let (mut seen, mut hidden) = (Vec::<WireCurve>::new(), Vec::new());
        for b in bodies {
            let BodyGeom::Wire(w) = &b.geom else { continue };
            for (i, c) in w.curves.iter().enumerate() {
                if w.is_hidden(i) {
                    hidden.push(c.clone());
                } else {
                    seen.push(c.clone());
                }
            }
        }
        let round = if seen.is_empty() { &hidden } else { &seen };
        let mut colour = Colour::default();
        shown(bodies).for_each(|(_, l)| colour.add(l.and_then(|l| l.color.as_ref())));
        let named = |p: &[Part]| p.len() > 1;
        let mut list = parts(bodies, |l| l.layer.as_deref());
        if !named(&list) {
            // `outer/inner`: the outermost.
            list = parts(bodies, |l| {
                l.group.as_deref().and_then(|g| g.split('/').next())
            });
        }
        if !named(&list) {
            list.clear();
        }
        let room = bounds(round);
        Summary {
            size: room.map(|b| [b[2] - b[0], b[3] - b[1]]),
            room,
            shown: seen.len(),
            hidden: hidden.len(),
            colour: colour.0.flatten(),
            parts: list,
        }
    }
}

/// Artwork `id` in short. `None` when the project has no such artwork or its
/// file is not loaded.
pub fn summary(p: &Project, store: &ModelStore, id: &str) -> Option<Summary> {
    let a = p.artwork(id)?;
    Some(Summary::of(&drawing(a, p.source(a.source())?, store)?))
}
