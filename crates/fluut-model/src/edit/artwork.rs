// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits of artwork and of its places on Sheets (D19 §3.3).

use super::{Changed, EditError, R, e, fragment, insert, setup_at, value};
use crate::params::value::quote;
use crate::project::{
    ARTWORK_KEYS, Artwork, Cx, LoadError, PLACED_KEYS, Placed, Project, write_artwork, write_placed,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// One change to artwork. Values are in file syntax, as in [`super::Edit`].
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum ArtworkEdit {
    /// An `[[artwork]]` table.
    Add { at: Option<u32>, text: String },
    /// `value` is an inline TOML value; `None` for what an absent key means.
    Set {
        artwork: String,
        key: String,
        value: Option<String>,
    },
    /// Takes the artwork off every Sheet, and out of the project. Toolpaths
    /// that pick it stay as they are, and have an error.
    Remove(String),
    /// A `[[setup.artwork]]` table.
    Place {
        setup: String,
        at: Option<u32>,
        text: String,
    },
    SetPlace {
        setup: String,
        artwork: String,
        key: String,
        value: Option<String>,
    },
    /// To another position in the drawing order.
    MovePlace {
        setup: String,
        artwork: String,
        to: u32,
    },
    /// Takes the artwork off one Sheet.
    Unplace { setup: String, artwork: String },
}

impl ArtworkEdit {
    pub fn add(at: Option<usize>, a: &Artwork) -> ArtworkEdit {
        let mut text = String::new();
        write_artwork(&mut text, a);
        ArtworkEdit::Add {
            at: at.map(|a| a as u32),
            text,
        }
    }

    pub fn place(setup: &str, at: Option<usize>, p: &Placed) -> ArtworkEdit {
        let mut text = String::new();
        write_placed(&mut text, p);
        ArtworkEdit::Place {
            setup: setup.to_owned(),
            at: at.map(|a| a as u32),
            text,
        }
    }

    pub(super) fn label(&self) -> String {
        match self {
            ArtworkEdit::Add { .. } => "Add artwork".into(),
            ArtworkEdit::Set { artwork, key, .. } => format!("Set {key} of {artwork}"),
            ArtworkEdit::Remove(id) => format!("Remove {id}"),
            ArtworkEdit::Place { .. } => "Place artwork".into(),
            ArtworkEdit::SetPlace { artwork, key, .. } => format!("Set {key} of {artwork}"),
            ArtworkEdit::MovePlace { artwork, .. } => format!("Move {artwork}"),
            ArtworkEdit::Unplace { artwork, .. } => format!("Take {artwork} off the Sheet"),
        }
    }

    /// `(target, key)`, as [`super::Edit::coalesce_key`].
    pub(super) fn coalesce_key(&self) -> Option<(String, &str)> {
        match self {
            ArtworkEdit::Set { artwork, key, .. } => Some((artwork.clone(), key)),
            // Two Sheets with one artwork are two targets.
            ArtworkEdit::SetPlace {
                setup,
                artwork,
                key,
                ..
            } => Some((format!("{setup}/{artwork}"), key)),
            _ => None,
        }
    }
}

fn wrong(x: LoadError) -> EditError {
    EditError(x.0)
}

/// The index of the Setup, and of `artwork` on it.
fn place_at(p: &Project, setup: &str, artwork: &str) -> R<(usize, usize)> {
    let i = setup_at(p, setup)?;
    let on = p.setups[i].artwork.iter();
    match on.enumerate().find(|(_, x)| x.artwork == artwork) {
        Some((k, _)) => Ok((i, k)),
        None => e(format!(
            "artwork `{artwork}` is not on this Sheet, `{setup}`"
        )),
    }
}

fn known(p: &Project, artwork: &str) -> R<usize> {
    p.artwork
        .iter()
        .position(|a| a.id == artwork)
        .ok_or_else(|| EditError(format!("artwork `{artwork}` is not in the project")))
}

pub(super) fn apply(p: &mut Project, edit: &ArtworkEdit, ch: &mut Changed) -> R<()> {
    match edit {
        ArtworkEdit::Add { at, text } => {
            let mut f = fragment(text)?;
            if f.artwork.len() != 1
                || !f.setups.is_empty()
                || !f.geometry.is_empty()
                || !f.inlays.is_empty()
            {
                return e("expected one [[artwork]] table");
            }
            let a = f.artwork.remove(0);
            ch.insert(a.id.clone());
            insert(&mut p.artwork, *at, a)?;
        }
        ArtworkEdit::Set {
            artwork,
            key,
            value: v,
        } => {
            if !ARTWORK_KEYS.contains(&key.as_str()) {
                return e(format!("`{key}` of an artwork cannot be changed"));
            }
            let i = known(p, artwork)?;
            let v = v.as_deref().map(value).transpose()?;
            Cx::new(&mut Vec::new())
                .artwork_key(&mut p.artwork[i], key, v.as_ref())
                .map_err(wrong)?;
            ch.insert(artwork.clone());
        }
        ArtworkEdit::Remove(id) => {
            let i = known(p, id)?;
            p.artwork.remove(i);
            for s in &mut p.setups {
                if s.placed(id).is_some() {
                    Arc::make_mut(s).artwork.retain(|x| x.artwork != *id);
                    ch.insert(s.id.clone());
                }
            }
            ch.insert(id.clone());
        }
        ArtworkEdit::Place { setup, at, text } => {
            let f = fragment(&format!("[[setup]]\nid = {}\n{text}", quote(setup)))?;
            let [s] = &f.setups[..] else {
                return e("no Setup");
            };
            let ([x], true) = (&s.artwork[..], s.toolpaths.is_empty()) else {
                return e("expected one [[setup.artwork]] table");
            };
            known(p, &x.artwork)?;
            let i = setup_at(p, setup)?;
            ch.insert(setup.clone());
            insert(&mut Arc::make_mut(&mut p.setups[i]).artwork, *at, x.clone())?;
        }
        ArtworkEdit::SetPlace {
            setup,
            artwork,
            key,
            value: v,
        } => {
            if !PLACED_KEYS.contains(&key.as_str()) {
                return e(format!("`{key}` of a place cannot be changed"));
            }
            let (i, k) = place_at(p, setup, artwork)?;
            let v = v.as_deref().map(value).transpose()?;
            Cx::new(&mut Vec::new())
                .placed_key(
                    &mut Arc::make_mut(&mut p.setups[i]).artwork[k],
                    key,
                    v.as_ref(),
                )
                .map_err(wrong)?;
            ch.insert(setup.clone());
        }
        ArtworkEdit::MovePlace { setup, artwork, to } => {
            let (i, k) = place_at(p, setup, artwork)?;
            let on = &mut Arc::make_mut(&mut p.setups[i]).artwork;
            let x = on.remove(k);
            insert(on, Some(*to), x)?;
            ch.insert(setup.clone());
        }
        ArtworkEdit::Unplace { setup, artwork } => {
            let (i, k) = place_at(p, setup, artwork)?;
            Arc::make_mut(&mut p.setups[i]).artwork.remove(k);
            ch.insert(setup.clone());
        }
    }
    Ok(())
}
