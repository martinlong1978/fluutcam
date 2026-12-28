// SPDX-License-Identifier: MIT OR Apache-2.0

//! `Inlay` (spec 09 §9.4, D19 §3.9): a pocket and the plug that fits in it.

use super::setup::SetupH;
use super::toolpath::{calculate, diagnostics_of, state_of};
use super::{Res, Rt, State, fail};
use crate::value::{inline, to_dynamic, to_toml};
use fluut_model::edit::{Edit, InlayEdit, half_field_text, inlay_field_text};
use fluut_model::project::{HALF_KEYS, Half, INLAY_KEYS, Inlay, half_id};
use rhai::{Array, Dynamic, Engine, Map};

#[derive(Clone, Debug)]
pub struct InlayH {
    rt: Rt,
    generation: u64,
    id: String,
}

/// The keys whose numbers may be given with a unit, as `"1in"`.
const LENGTHS: [&str; 6] = [
    "pocket_depth",
    "glue_gap",
    "surface_gap",
    "border",
    "step_down",
    "stepover",
];

/// The file value of the setting `key` of an inlay or of its half.
pub(super) fn setting_value(key: &str, v: &Dynamic) -> Res<Option<toml::Value>> {
    let length = LENGTHS.contains(&key) || key == "at";
    to_toml(v, length).or_else(|e| fail(format!("`{key}`: {e}")))
}

/// What a half is given as: a map, or the Setup alone.
pub(super) fn half_map(v: &Dynamic) -> Dynamic {
    match v.clone().try_cast::<SetupH>() {
        Some(s) => {
            let mut m = Map::new();
            m.insert("setup".into(), s.id().to_owned().into());
            Dynamic::from_map(m)
        }
        None => v.clone(),
    }
}

/// The value of an inline TOML text.
fn value(text: Option<String>) -> Dynamic {
    let table: Option<toml::Table> = text.and_then(|t| toml::from_str(&format!("v = {t}")).ok());
    let v = table.and_then(|mut t| t.remove("v"));
    v.map_or(Dynamic::UNIT, |v| to_dynamic(&v))
}

impl InlayH {
    pub(crate) fn new(rt: Rt, generation: u64, id: &str) -> InlayH {
        InlayH {
            rt,
            generation,
            id: id.to_owned(),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut State, &Inlay) -> Res<T>) -> Res<T> {
        let mut g = self.rt.at(self.generation)?;
        let i = match g.session()?.project.inlay(&self.id) {
            Some(i) => i.clone(),
            None => return fail(format!("inlay `{}` is no longer in the project", self.id)),
        };
        f(&mut g, &i)
    }

    fn get(&mut self, key: &str) -> Res<Dynamic> {
        self.with(|_, i| Ok(value(inlay_field_text(i, key))))
    }

    fn set(&mut self, key: &str, v: &Dynamic) -> Res<()> {
        let v = setting_value(key, v)?.as_ref().map(inline);
        let edit = Edit::Inlay(InlayEdit::set(&self.id, key, v.as_deref()));
        self.with(|g, _| g.apply(edit))
    }

    fn half(&mut self, half: Half) -> Res<Map> {
        self.with(|_, i| {
            let mut m = Map::new();
            m.insert("enabled".into(), i.half(half).enabled.into());
            for k in HALF_KEYS.iter().filter(|k| **k != "enabled") {
                if let Some(t) = half_field_text(i, half, k) {
                    m.insert((*k).into(), value(Some(t)));
                }
            }
            Ok(m)
        })
    }

    /// Sets the keys that `m` has, one undo step; the others stay.
    fn set_half(&mut self, half: Half, m: &Map) -> Res<()> {
        // The Setup first: it puts the half at the end of its rows.
        let mut keys: Vec<&str> = m.keys().map(|k| k.as_str()).collect();
        keys.sort_by_key(|k| *k != "setup");
        let mut edits = Vec::new();
        for k in keys {
            let v = setting_value(k, &m[k])?.as_ref().map(inline);
            let e = InlayEdit::set_half(&self.id, half, k, v.as_deref());
            edits.push(Edit::Inlay(e));
        }
        let label = format!("Set the {} of {}", half.as_str(), self.id);
        self.with(|g, _| g.apply(Edit::Group { label, edits }))
    }
}

pub(super) fn register(e: &mut Engine) {
    e.register_type_with_name::<InlayH>("Inlay");
    e.register_get("id", |h: &mut InlayH| h.id.clone());
    // The only kind so far.
    e.register_get("kind", |h: &mut InlayH| h.with(|_, _| Ok("v")));
    for key in INLAY_KEYS {
        e.register_get(key, move |h: &mut InlayH| h.get(key));
        e.register_set(key, move |h: &mut InlayH, v: Dynamic| h.set(key, &v));
    }
    for half in Half::ALL {
        let key = half.as_str();
        e.register_get(key, move |h: &mut InlayH| h.half(half));
        e.register_set(key, move |h: &mut InlayH, m: Map| h.set_half(half, &m));
    }
    // Both halves, and each of them alone.
    e.register_fn("calculate", |h: &mut InlayH| -> Res<Map> {
        h.with(|_, _| Ok(()))?;
        match calculate(&h.rt, h.generation, &h.id)? {
            Some(m) => Ok(m),
            None => fail(format!("neither half of inlay `{}` is on a Sheet", h.id)),
        }
    });
    e.register_get("state", |h: &mut InlayH| -> Res<String> {
        h.with(|g, i| state_of(g, &i.id))
    });
    e.register_get("diagnostics", |h: &mut InlayH| -> Res<Array> {
        h.with(|g, i| {
            let mut out = Array::new();
            for half in Half::ALL {
                out.extend(diagnostics_of(g, &half_id(&i.id, half))?);
            }
            Ok(out)
        })
    });
    e.register_fn("remove", |h: &mut InlayH| -> Res<()> {
        let id = h.id.clone();
        h.with(|g, _| g.apply(Edit::Inlay(InlayEdit::Remove(id))))
    });
    e.register_fn("to_string", |h: &mut InlayH| format!("Inlay({})", h.id));
    e.register_fn("==", |a: &mut InlayH, b: InlayH| a.id == b.id);
}
