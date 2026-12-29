// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork in the window (D19 §5.2): its rows in the Browser, its inspector,
//! and the edits of its place on a Sheet.

pub mod drag;
pub mod draw;
pub mod edit;
pub mod place;
pub mod select;
pub mod snap;

use super::inspector::{display, num_text};
use super::setup::{GroupVm, OriginVm, RowVm, RowWidget, sheet};
use crate::session::Snapshot;
use crate::text::{data, help_text, tr, tr_args};
use crate::vm::Selection;
use fluut_core::artwork::{Lying, User, users};
use fluut_model::FieldKind;
use fluut_model::Sel;
use fluut_model::project::{ArtworkKind, DisplayUnit, Half, Placed, Project};
use select::{ArtworkSel, What};
use std::sync::Arc;

/// The key of the check box that keeps the proportions while a size is typed.
/// It is a state of the window, not of the project: the window says what the
/// row shows.
pub const KEEP: &str = "keep";

/// An artwork in the Browser: on a Sheet, or on none, under the model.
#[derive(Clone, PartialEq, Debug)]
pub struct ArtworkRow {
    pub id: String,
    pub label: String,
    pub selected: bool,
    /// The view draws it.
    pub shown: bool,
    pub mirrored: bool,
    /// Of all that it shows.
    pub colour: Option<[u8; 3]>,
    /// What the eye does, and which toolpaths cut a hidden artwork.
    pub eye: String,
    /// It is hidden and a toolpath cuts it.
    pub cut_unseen: bool,
    pub parts: Vec<PartRow>,
}

/// A layer or a group of an artwork.
#[derive(Clone, PartialEq, Debug)]
pub struct PartRow {
    pub label: String,
    pub colour: Option<[u8; 3]>,
    /// The selection that a click on it makes: its curves.
    pub item: ArtworkSel,
    pub selected: bool,
}

/// `#rrggbb` as numbers.
fn rgb(colour: Option<&String>) -> Option<[u8; 3]> {
    let hex = colour?.strip_prefix('#').filter(|h| h.len() == 6)?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes();
    Some([r, g, b])
}

/// The name of artwork `id`; its id when it has none or is gone.
pub fn name_of(p: &Project, id: &str) -> String {
    let name = p
        .artwork(id)
        .map(|a| a.name.trim())
        .filter(|n| !n.is_empty());
    data(name.unwrap_or(id))
}

/// The names of the toolpaths that pick artwork `id`, once each.
fn cutters(p: &Project, id: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for u in users(p, id) {
        let name = data(match u {
            User::Toolpath(_, t) => &t.name,
            User::Inlay(i) => i.title(),
        });
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

fn row(s: &Snapshot, sheet: Option<&str>, id: &str, sel: &Selection) -> ArtworkRow {
    let place = sheet
        .and_then(|x| s.project.setup(x))
        .and_then(|x| x.placed(id));
    let shown = !place.is_some_and(|p| p.hidden);
    let sum = s.artwork.get(id);
    let cut = cutters(&s.project, id);
    let name = name_of(&s.project, id);
    let own = match sel {
        Selection::Artwork(a) if a.sheet.as_deref() == sheet => Some(a),
        _ => None,
    };
    let parts = sum.map_or(&[][..], |x| &x.parts).iter().map(|p| {
        let item = ArtworkSel::curves(sheet, id, p.curves.iter().cloned().collect());
        PartRow {
            label: p
                .name
                .as_ref()
                .map_or_else(|| tr("artwork-other-curves"), data),
            colour: rgb(p.colour.as_ref()),
            selected: own == Some(&item),
            item,
        }
    });
    let eye = match (shown, cut.is_empty()) {
        (true, _) => tr("artwork-hide-help"),
        (false, true) => tr("artwork-show-help"),
        (false, false) => tr_args("artwork-hidden-cut", &[("names", &cut.join(", "))]),
    };
    ArtworkRow {
        id: id.to_owned(),
        label: name,
        selected: own.is_some_and(|a| a.has(sheet, id)),
        shown,
        mirrored: place.is_some_and(|p| p.mirror),
        colour: sum.and_then(|x| rgb(x.colour.as_ref())),
        eye,
        cut_unseen: !shown && !cut.is_empty(),
        parts: parts.collect(),
    }
}

/// The artwork on Sheet `sheet`, in drawing order.
pub fn rows_on(s: &Snapshot, sheet: &str, sel: &Selection) -> Vec<ArtworkRow> {
    let on = s.project.setup(sheet).map_or(&[][..], |x| &x.artwork);
    on.iter()
        .map(|x| row(s, Some(sheet), &x.artwork, sel))
        .collect()
}

/// The artwork that lies on no Sheet.
pub fn rows_nowhere(s: &Snapshot, sel: &Selection) -> Vec<ArtworkRow> {
    let placed = |id: &str| s.project.setups.iter().any(|x| x.placed(id).is_some());
    let left = s.project.artwork.iter().filter(|a| !placed(&a.id));
    left.map(|a| row(s, None, &a.id, sel)).collect()
}

/// A toolpath or an inlay that cuts the artwork.
#[derive(Clone, PartialEq, Debug)]
pub struct UserVm {
    /// What a click on it selects.
    pub item: Selection,
    pub label: String,
}

/// The toolpaths that cut any of the artwork `ids`, once each: what they cut
/// of it, and on which Sheet they are. Then the inlays in its shape.
pub fn users_of(s: &Snapshot, ids: &[String]) -> Vec<UserVm> {
    let mut out: Vec<UserVm> = Vec::new();
    let all = s.project.setups.iter();
    for (st, t) in all.flat_map(|st| st.toolpaths.iter().map(move |t| (st, t))) {
        let picks = t.params.selections();
        let own = picks.iter().filter_map(|(_, x)| x.in_artwork());
        let own: Vec<_> = own.filter(|(a, _)| ids.iter().any(|id| id == a)).collect();
        if own.is_empty() {
            continue;
        }
        let whole = own.iter().any(|(_, c)| c.is_none());
        let what = match own.len() {
            _ if whole => tr("artwork-whole"),
            1 => tr("artwork-curve-of"),
            n => tr_args("artwork-curves-of", &[("count", &n.to_string())]),
        };
        let args = [
            ("toolpath", t.name.as_str()),
            ("sheet", st.name.as_str()),
            ("what", what.as_str()),
        ];
        out.push(UserVm {
            item: Selection::Toolpath(t.id.clone()),
            label: tr_args("artwork-user", &args),
        });
    }
    let inlays = s.project.inlays.iter().filter(|i| ids.contains(&i.artwork));
    for i in inlays {
        // The half that the user can see where the artwork lies comes first.
        let on = |h: &Half| i.half(*h).setup.is_some();
        let half = Half::ALL.into_iter().find(on).unwrap_or(Half::Pocket);
        out.push(UserVm {
            item: Selection::half(&i.id, half),
            label: tr_args("artwork-user-inlay", &[("name", &data(i.title()))]),
        });
    }
    out
}

/// The inspector of one artwork.
#[derive(Clone, PartialEq, Debug)]
pub struct ArtworkVm {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub groups: Vec<GroupVm>,
    pub users: Vec<UserVm>,
    /// What the user has to know of its place.
    pub notes: Vec<String>,
}

/// The inspector of several artworks: what they are. The commands act on all.
#[derive(Clone, PartialEq, Debug)]
pub struct ArtworksVm {
    pub title: String,
    pub names: Vec<String>,
}

/// The unit that a row of this kind shows.
fn unit_of(kind: FieldKind, unit: DisplayUnit) -> Option<&'static str> {
    display(kind, unit).0
}

fn plain(key: &str, label: String, widget: RowWidget, value: String) -> RowVm {
    let id = match key.strip_prefix("shape.") {
        Some(shape) => format!("help-shape-{}", shape.replace('.', "-")),
        None => format!("help-artwork-{}", key.split('.').next().unwrap_or(key)),
    };
    let unit = match &widget {
        RowWidget::Number { unit } => *unit,
        _ => None,
    };
    RowVm {
        key: key.to_owned(),
        label,
        help: help_text(&id, unit),
        widget,
        value,
        origin: OriginVm::default(),
        pick: None,
    }
}

/// `120 × 80 mm`.
pub fn size_text([w, h]: [f64; 2], unit: DisplayUnit) -> String {
    let n = |v| num_text(v, FieldKind::Length, unit);
    let sym = display(FieldKind::Length, unit).0.unwrap_or_default();
    format!("{} × {} {sym}", n(w), n(h))
}

fn settings(s: &Snapshot, id: &str) -> GroupVm {
    let unit = s.project.units;
    let mut rows = Vec::new();
    let mut read = |key: &str, label: &str, value: String| {
        rows.push(plain(key, tr(label), RowWidget::ReadOnly, value));
    };
    if let Some(a) = s.project.artwork(id) {
        let source = a.source().and_then(|id| s.project.source(id));
        if let Some(g) = source {
            read("file", "artwork-file", data(&g.path));
            // An SVG file says its size itself.
            if let Some(u) = &g.unit {
                read("unit", "artwork-unit", data(u));
            }
        }
        if let ArtworkKind::File {
            layers: Some(l), ..
        } = &a.kind
        {
            read("layers", "artwork-layers", data(l.join(", ")));
        }
    }
    let shape = s.project.artwork(id).map(|a| &a.kind);
    let settings = shape.map_or_else(Vec::new, |k| draw::setting_rows(k, unit));
    let parametric = !settings.is_empty();
    rows.extend(settings);
    let mut read = |key: &str, label: &str, value: String| {
        rows.push(plain(key, tr(label), RowWidget::ReadOnly, value));
    };
    if let Some(sum) = s.artwork.get(id)
        && !parametric
    {
        let size = sum
            .size
            .map_or_else(|| tr("artwork-empty"), |x| size_text(x, unit));
        read("drawn", "artwork-drawn", size);
        let (n, off) = (sum.shown.to_string(), sum.hidden.to_string());
        let args = [("count", n.as_str()), ("hidden", off.as_str())];
        let text = if sum.hidden > 0 {
            tr_args("artwork-curves-hidden", &args)
        } else {
            n.clone()
        };
        read("curves", "artwork-curves", text);
    }
    GroupVm {
        id: "artwork-settings",
        label: tr("artwork-settings"),
        rows,
    }
}

/// Where artwork `x` lies, and its size there.
fn place(s: &Snapshot, x: &Placed, lying: Option<&Lying>) -> GroupVm {
    let unit = s.project.units;
    let number = |key: &str, label: &str, v: Option<f64>, kind: FieldKind| {
        let widget = RowWidget::Number {
            unit: display(kind, unit).0,
        };
        let text = v.map_or_else(String::new, |v| num_text(v, kind, unit));
        plain(key, tr(label), widget, text)
    };
    let check =
        |key: &str, label: &str, on: bool| plain(key, tr(label), RowWidget::Check, on.to_string());
    let size = edit::size(s, x);
    let mut rows = vec![
        plain(
            "anchor",
            tr("artwork-anchor"),
            RowWidget::Places(sheet::places()),
            x.anchor.as_str().to_owned(),
        ),
        number("at.0", "artwork-x", Some(x.at[0].v), FieldKind::Length),
        number("at.1", "artwork-y", Some(x.at[1].v), FieldKind::Length),
        number("turn", "artwork-turn", Some(x.turn.v), FieldKind::Angle),
        number(
            "size.0",
            "artwork-width",
            size.map(|z| z[0]),
            FieldKind::Length,
        ),
        number(
            "size.1",
            "artwork-height",
            size.map(|z| z[1]),
            FieldKind::Length,
        ),
        check(KEEP, "artwork-keep", true),
        check("mirror", "artwork-mirror", x.mirror),
    ];
    // A shape has its sizes in its settings; factors on top of them show here.
    let shape = s.project.artwork(&x.artwork).is_some_and(|a| {
        !matches!(
            a.kind,
            ArtworkKind::File { .. } | ArtworkKind::Curves { .. }
        )
    });
    if shape && x.scale.iter().all(|f| f.v == 1.0) {
        rows.retain(|r| !r.key.starts_with("size.") && r.key != KEEP);
    }
    // Turned, it takes another room than its own width and height.
    if let Some(b) = lying.and_then(|l| l.bounds) {
        let room = size_text([b[2] - b[0], b[3] - b[1]], unit);
        rows.push(plain("room", tr("artwork-room"), RowWidget::ReadOnly, room));
    }
    GroupVm {
        id: "artwork-place",
        label: tr("artwork-place"),
        rows,
    }
}

/// How the curve or curves of the selection `sel` are called.
fn inside_text(sel: &ArtworkSel, name: &str) -> Option<String> {
    let What::Curves { curves, .. } = &sel.what else {
        return None;
    };
    Some(match curves.iter().next() {
        Some(c) if curves.len() == 1 => tr_args("artwork-one-curve", &[("name", name), ("id", c)]),
        _ => {
            let n = curves.len().to_string();
            tr_args("artwork-some-curves", &[("name", name), ("count", &n)])
        }
    })
}

impl ArtworkVm {
    pub fn new(s: &Snapshot, sel: &ArtworkSel) -> Option<ArtworkVm> {
        let id = sel.one()?;
        s.project.artwork(id)?;
        let name = name_of(&s.project, id);
        let setup = sel.sheet.as_deref().and_then(|x| s.project.setup(x));
        let place_of = setup.and_then(|x| x.placed(id));
        let on = setup.map(|x| data(&x.name));
        let subtitle = inside_text(sel, &name).unwrap_or_else(|| match &on {
            Some(sheet) => tr_args("artwork-on", &[("sheet", sheet)]),
            None => tr("artwork-nowhere"),
        });
        let mut groups = vec![settings(s, id)];
        let mut notes = Vec::new();
        if let (Some(st), Some(x)) = (setup, place_of) {
            let lying: Option<&Arc<Lying>> =
                (s.lying.get(&st.id)).and_then(|l| l.iter().find(|l| l.artwork == id));
            groups.push(place(s, x, lying.map(|l| &**l)));
            if lying.is_some_and(|l| l.bent_arcs) {
                notes.push(tr("artwork-bent-arcs"));
            }
        }
        let others: Vec<String> = (s.project.setups.iter())
            .filter(|x| Some(&x.id) != sel.sheet.as_ref() && x.placed(id).is_some())
            .map(|x| data(&x.name))
            .collect();
        if !others.is_empty() {
            notes.push(tr_args(
                "artwork-also-on",
                &[("sheets", &others.join(", "))],
            ));
        }
        let users = users(&s.project, id);
        if place_of.is_some_and(|x| x.hidden) {
            notes.push(tr(if users.is_empty() {
                "artwork-is-hidden"
            } else {
                "artwork-is-hidden-cut"
            }));
        }
        Some(ArtworkVm {
            id: id.to_owned(),
            title: name,
            subtitle,
            groups,
            users: users_of(s, &[id.to_owned()]),
            notes,
        })
    }

    /// The row with key `key`.
    pub fn row(&self, key: &str) -> Option<&RowVm> {
        self.groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.key == key)
    }
}

impl ArtworksVm {
    pub fn new(s: &Snapshot, sel: &ArtworkSel) -> ArtworksVm {
        let names: Vec<String> = sel
            .artworks()
            .iter()
            .map(|a| name_of(&s.project, a))
            .collect();
        let n = names.len().to_string();
        ArtworksVm {
            title: tr_args("artwork-several", &[("count", &n)]),
            names,
        }
    }
}

/// The selection `sel` in words, for the view.
pub fn selected_text(p: &Project, sel: &ArtworkSel) -> String {
    let Some(name) = sel.one().map(|a| name_of(p, a)) else {
        let n = sel.artworks().len().to_string();
        return tr_args("artwork-several", &[("count", &n)]);
    };
    let whole = || tr_args("artwork-pick-whole", &[("name", &name)]);
    inside_text(sel, &name).unwrap_or_else(whole)
}

/// What a toolpath picks, in words: all of an artwork, or one curve of it.
pub fn pick_text(p: &Project, sel: &Sel) -> String {
    match sel.in_artwork() {
        None => data(sel.id()),
        Some((a, None)) => tr_args("artwork-pick-whole", &[("name", &name_of(p, a))]),
        Some((a, Some(c))) => {
            let c = c.split_once('/').map_or(c, |(_, c)| c);
            tr_args("artwork-pick-curve", &[("name", &name_of(p, a)), ("id", c)])
        }
    }
}

#[cfg(test)]
mod tests;
