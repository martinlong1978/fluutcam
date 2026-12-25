// SPDX-License-Identifier: MIT OR Apache-2.0

//! Setups based on others (#26): which earlier Setups a Setup can be based
//! on, which kinds a Setup based on another can have, and the edit that
//! bases a Setup on another or detaches it. The ribbon, the Browser's
//! context menu and the Based on row of the inspector all use these.

use super::NO_FIELD;
use crate::session::Snapshot;
use crate::text::{data, diagnostic, tr_args};
use fluut_model::edit::{Edit, setup_field_text};
use fluut_model::project::{Setup, SetupKind};
use fluut_model::setup::{FieldOrigin, INHERITED_FIELDS, resolve_all, resolve_setup};

/// The kinds of Setup that the window can make. It cannot make a Sheet yet
/// (#136).
pub const MADE_HERE: [SetupKind; 3] = [
    SetupKind::ThreeAxis,
    SetupKind::Rotary,
    SetupKind::Indexed,
];

/// Whether what a Setup holds carries over between the two kinds: the
/// classes are 3-axis, rotary with indexed, and Sheet.
fn same_class(a: SetupKind, b: SetupKind) -> bool {
    let sheet = |k| k == SetupKind::Sheet;
    a.is_rotary() == b.is_rotary() && sheet(a) == sheet(b)
}

/// The kinds a Setup based on one of kind `parent` can have, of those the
/// window can make: the orientation and the work zero carry over only
/// between kinds of the same class.
pub fn child_kinds(parent: SetupKind) -> Vec<SetupKind> {
    MADE_HERE
        .into_iter()
        .filter(|k| same_class(*k, parent))
        .collect()
}

/// `(id, name)` of each Setup that Setup `setup` can be based on: the
/// earlier ones (a parent comes first in machining order) whose kind is of
/// the same class.
pub fn parents(s: &Snapshot, setup: &str) -> Vec<(String, String)> {
    let Some(at) = s.project.setup_index(setup) else {
        return Vec::new();
    };
    let all = resolve_all(&s.project);
    let Some(Ok(me)) = all.get(at) else {
        return Vec::new();
    };
    s.project.setups[..at]
        .iter()
        .zip(&all)
        .filter(|(_, r)| {
            r.as_ref()
                .is_ok_and(|r| same_class(r.kind, me.kind))
        })
        .map(|(p, _)| (p.id.clone(), data(&p.name)))
        .collect()
}

/// The edit that bases Setup `setup` on `parent`, or on no Setup (`None`),
/// as one undo step. What the Setup resolves to stays the same:
///
/// - Based on a parent, each value equal to the parent's is cleared, so it
///   is inherited, and each other value is written into the Setup.
/// - Detached, every inherited value is written into the Setup. Stock that
///   is the material the parent left becomes that stock.
///
/// # Errors
///
/// The Setup does not resolve, or `parent` is not one of [`parents`].
pub fn base_on_edit(s: &Snapshot, setup: &str, parent: Option<&str>) -> Result<Edit, String> {
    let r = resolve_setup(&s.project, setup).map_err(|d| diagnostic(&d))?;
    let stored = s.project.setup(setup).ok_or(NO_FIELD)?;
    let set = |field: &str, v: Option<String>| Edit::set_setup_field(setup, field, v.as_deref());
    let mut edits = Vec::new();
    let label = match parent {
        Some(pid) => {
            if !parents(s, setup).iter().any(|(id, _)| id == pid) {
                let name = s.project.setup(pid).map_or(pid, |p| p.name.as_str());
                return Err(tr_args("setup-base-on-refused", &[("setup", &data(name))]));
            }
            let p = resolve_setup(&s.project, pid).map_err(|d| diagnostic(&d))?;
            // Stock is compared as it is given, not as the stock carried
            // from the previous Setup: "the material left" stays so.
            let mut mine = r.to_setup();
            mine.stock.clone_from(&r.stock);
            let mut theirs = p.to_setup();
            theirs.stock.clone_from(&p.stock);
            // An empty list of fixtures is the Setup's own: none.
            mine.fixtures = Some(r.fixtures.clone());
            theirs.fixtures = Some(p.fixtures.clone());
            for field in INHERITED_FIELDS {
                let own = setup_field_text(&mine, field);
                let want = (own != setup_field_text(&theirs, field))
                    .then_some(own)
                    .flatten();
                if want != setup_field_text(stored, field) {
                    edits.push(set(field, want));
                }
            }
            let mut b = Setup::new(setup, "");
            b.based_on = Some(pid.to_owned());
            edits.push(set("based_on", setup_field_text(&b, "based_on")));
            format!("Base {setup} on {pid}")
        }
        None => {
            let mine = r.to_setup();
            for field in INHERITED_FIELDS {
                let inherited = matches!(r.origin(field), FieldOrigin::Inherited(_));
                let carried = field == "stock" && r.stock != mine.stock;
                if inherited || carried {
                    edits.push(set(field, setup_field_text(&mine, field)));
                }
            }
            edits.push(set("based_on", None));
            format!("Detach {setup}")
        }
    };
    Ok(Edit::Group { label, edits })
}

#[cfg(test)]
mod tests;
