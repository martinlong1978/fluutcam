// SPDX-License-Identifier: MIT OR Apache-2.0

//! `Artwork` (spec 09 §9.4): drawings that Sheets place and toolpaths pick.

use super::project::by_name;
use super::{Res, Rt, State, fail};
use crate::value::{inline, to_toml};
use fluut_core::artwork::{Box2, curves};
use fluut_model::Num;
use fluut_model::edit::{ArtworkEdit, Edit};
use fluut_model::project::{Artwork, ArtworkKind, ShapeCurve};
use rhai::{Array, Dynamic, Engine, FLOAT, INT, Map};

#[derive(Clone, Debug)]
pub struct ArtworkH {
    rt: Rt,
    generation: u64,
    pub(crate) id: String,
}

/// The keys whose numbers may be given with a unit, as `"1in"`.
pub(super) const LENGTHS: [&str; 6] = ["size", "corner", "diameter", "inner", "length", "width"];

/// The file value of the setting `key` of an artwork.
pub(super) fn setting_value(key: &str, v: &Dynamic) -> Res<Option<toml::Value>> {
    to_toml(v, LENGTHS.contains(&key)).or_else(|e| fail(format!("`{key}`: {e}")))
}

/// The artwork that `x` names: itself, or its id or name.
pub(super) fn artwork_id(g: &State, x: &Dynamic) -> Res<String> {
    if let Some(a) = x.clone().try_cast::<ArtworkH>() {
        return Ok(a.id);
    }
    let Ok(key) = x.clone().into_string() else {
        return fail("name the artwork by its id, its name or the object itself");
    };
    let p = &g.session()?.project;
    by_name("artwork", &key, p.artwork.iter(), |a| &a.id, |a| &a.name).map(|a| a.id.clone())
}

fn or_unit(s: Option<String>) -> Dynamic {
    s.map_or(Dynamic::UNIT, Into::into)
}

impl ArtworkH {
    pub(crate) fn new(rt: Rt, generation: u64, id: &str) -> ArtworkH {
        ArtworkH {
            rt,
            generation,
            id: id.to_owned(),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut State, &Artwork) -> Res<T>) -> Res<T> {
        let mut g = self.rt.at(self.generation)?;
        let a = match g.session()?.project.artwork(&self.id) {
            Some(a) => a.clone(),
            None => {
                return fail(format!("artwork `{}` is no longer in the project", self.id));
            }
        };
        f(&mut g, &a)
    }

    /// A setting of a shape; an error when this kind has none of this name.
    fn setting(&mut self, key: &str) -> Res<Dynamic> {
        use ArtworkKind as K;
        self.with(|_, a| {
            let num = |n: &Num| -> Dynamic {
                if n.int {
                    (n.v as INT).into()
                } else {
                    (n.v as FLOAT).into()
                }
            };
            let pair = |p: &[Num; 2]| -> Dynamic {
                let p: Array = p.iter().map(&num).collect();
                p.into()
            };
            Ok(match (key, &a.kind) {
                ("size", K::Rectangle { size, .. } | K::Ellipse { size }) => pair(size),
                ("corner", K::Rectangle { corner, .. }) => {
                    let mut m = Map::new();
                    m.insert("style".into(), corner.style.as_str().into());
                    m.insert("radius".into(), num(&corner.radius));
                    Dynamic::from_map(m)
                }
                (
                    "diameter",
                    K::Circle { diameter } | K::Polygon { diameter, .. } | K::Star { diameter, .. },
                ) => num(diameter),
                ("sides", K::Polygon { sides, .. }) => INT::from(*sides).into(),
                ("points", K::Star { points, .. }) => INT::from(*points).into(),
                ("inner", K::Star { inner, .. }) => num(inner),
                ("length", K::Slot { length, .. }) => num(length),
                ("width", K::Slot { width, .. }) => num(width),
                ("curve", K::Curves { curves, .. }) => {
                    let one = |c: &ShapeCurve| {
                        let mut m = Map::new();
                        m.insert("id".into(), c.id.clone().into());
                        m.insert("layer".into(), or_unit(c.layer.clone()));
                        m.insert("color".into(), or_unit(c.color.clone()));
                        m.insert("path".into(), c.path.clone().into());
                        Dynamic::from_map(m)
                    };
                    let all: Array = curves.iter().map(one).collect();
                    all.into()
                }
                _ => return fail(format!("a {} has no `{key}`", a.kind.as_str())),
            })
        })
    }

    fn set(&mut self, key: &str, v: &Dynamic) -> Res<()> {
        let value = setting_value(key, v)?;
        let edit = Edit::Artwork(ArtworkEdit::Set {
            artwork: self.id.clone(),
            key: key.to_owned(),
            value: value.as_ref().map(inline),
        });
        self.with(|g, _| g.apply(edit))
    }

    /// Every curve, in the coordinates of the drawing.
    fn curves(&mut self) -> Res<Array> {
        self.with(|g, a| {
            let s = g.session()?;
            let Some(curves) = curves(&s.project, &s.store, &a.id) else {
                return fail(format!("the drawing of artwork `{}` is not loaded", a.id));
            };
            let num = |x: Option<f64>| x.map_or(Dynamic::UNIT, |x| (x as FLOAT).into());
            let mut out = Array::new();
            for c in curves {
                let mut pick = Map::new();
                pick.insert("artwork".into(), a.id.clone().into());
                pick.insert("curve".into(), c.id.clone().into());
                let mut m = Map::new();
                m.insert("id".into(), c.id.into());
                m.insert("pick".into(), Dynamic::from_map(pick));
                m.insert("layer".into(), or_unit(c.look.layer));
                m.insert("group".into(), or_unit(c.look.group));
                m.insert("name".into(), or_unit(c.look.name));
                m.insert("color".into(), or_unit(c.look.color));
                m.insert("hidden".into(), c.look.hidden.into());
                m.insert("fill".into(), c.look.fill.into());
                m.insert("stroke".into(), num(c.look.stroke));
                m.insert("kind".into(), c.kind.into());
                m.insert("radius".into(), num(c.radius));
                m.insert("bounds".into(), c.bounds.map_or(Dynamic::UNIT, box_map));
                out.push(Dynamic::from_map(m));
            }
            Ok(out)
        })
    }
}

fn box_map(b: Box2) -> Dynamic {
    let point = |x: f64, y: f64| -> Dynamic {
        let p: Array = vec![(x as FLOAT).into(), (y as FLOAT).into()];
        p.into()
    };
    let mut m = Map::new();
    m.insert("min".into(), point(b[0], b[1]));
    m.insert("max".into(), point(b[2], b[3]));
    Dynamic::from_map(m)
}

pub(super) fn register(e: &mut Engine) {
    e.register_type_with_name::<ArtworkH>("Artwork");
    e.register_get("id", |h: &mut ArtworkH| h.id.clone());
    e.register_get("name", |h: &mut ArtworkH| h.with(|_, a| Ok(a.name.clone())));
    e.register_set("name", |h: &mut ArtworkH, v: Dynamic| h.set("name", &v));
    e.register_get("kind", |h: &mut ArtworkH| {
        h.with(|_, a| Ok(a.kind.as_str().to_owned()))
    });
    e.register_get("source", |h: &mut ArtworkH| {
        h.with(|_, a| Ok(or_unit(a.source().map(str::to_owned))))
    });
    e.register_get("layers", |h: &mut ArtworkH| -> Res<Dynamic> {
        h.with(|_, a| {
            let ArtworkKind::File { layers, .. } = &a.kind else {
                return Ok(Dynamic::UNIT);
            };
            Ok(layers.as_ref().map_or(Dynamic::UNIT, |l| {
                let l: Array = l.iter().map(|x| x.clone().into()).collect();
                l.into()
            }))
        })
    });
    e.register_set("layers", |h: &mut ArtworkH, v: Dynamic| h.set("layers", &v));
    macro_rules! settings {
        ($($key:literal)*) => {$(
            e.register_get($key, |h: &mut ArtworkH| h.setting($key));
            e.register_set($key, |h: &mut ArtworkH, v: Dynamic| h.set($key, &v));
        )*};
    }
    settings!("size" "corner" "diameter" "sides" "points" "inner" "length" "width" "curve");
    e.register_fn("curves", ArtworkH::curves);
    e.register_fn("remove", |h: &mut ArtworkH| -> Res<()> {
        let id = h.id.clone();
        h.with(|g, _| g.apply(Edit::Artwork(ArtworkEdit::Remove(id))))
    });
    e.register_fn("to_string", |h: &mut ArtworkH| format!("Artwork({})", h.id));
    e.register_fn("==", |a: &mut ArtworkH, b: ArtworkH| a.id == b.id);
}
