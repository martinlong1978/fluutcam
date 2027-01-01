// SPDX-License-Identifier: MIT OR Apache-2.0

//! Picks that a changed model file may have given another meaning (#178):
//! the session keeps a fingerprint of each pick ([`crate::prints`]), follows
//! the picks it can prove, and calculates nothing with the others.

use crate::artwork::{shape, split};
use crate::names;
use crate::prints::{Finder, body_of, is_same, is_same_height, print_of};
use crate::session::Session;
use crate::store::body_list;
use fluut_model::Diagnostic;
use fluut_model::edit::{Edit, EditError};
use fluut_model::picks::{PickKey, PickMove, PickPrint, picks, setup_picks};
use fluut_model::project::{ArtworkKind, Project, StockSpec};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(crate) const CHANGED: &str = "model.geometry.changed";

/// Picks of one field that nobody can prove to be what was picked.
#[derive(Clone, PartialEq, Debug)]
pub struct UnprovenPicks {
    /// The toolpath or Setup that holds them, and its name.
    pub owner: String,
    pub owner_name: String,
    /// The owner is a Setup.
    pub setup: bool,
    /// `geometry.drive_curves`, `orientation`, …
    pub field: String,
    pub ids: Vec<String>,
    /// Every one is in the model, so that the user can look at them and
    /// confirm them.
    pub exist: bool,
    /// The model file, as the project names it.
    pub file: String,
    /// For a height: the Z of what it was tied to, and the Z of what has the
    /// number now. [`Session::say_heights`] gives them.
    pub was: Option<f64>,
    pub now: Option<f64>,
}

impl UnprovenPicks {
    fn owner_text(&self) -> String {
        let what = if self.setup { "Setup" } else { "toolpath" };
        format!("{what} `{}` ({})", self.owner, self.owner_name)
    }

    /// The error `model.pick.unproven`, for the toolpath `on` that needs
    /// these picks, if any.
    pub fn diagnostic(&self, on: Option<&str>) -> Diagnostic {
        let list = body_list(&self.ids);
        let list = list.split_once(' ').map_or("", |x| x.1);
        let picks = if self.ids.len() == 1 { "pick" } else { "picks" };
        let how = if self.exist {
            "pick again, or look at the picks and use Confirm picks"
        } else {
            "pick again"
        };
        let mut d = Diagnostic::error(
            "model.pick.unproven",
            format!(
                "{}: the {picks} {list} of {} can mean something else now, because {} has \
                 changed; nothing is calculated with them: {how}",
                self.owner_text(),
                self.field,
                self.file
            ),
        )
        .at(&self.field);
        if let [id] = &self.ids[..]
            && self.field.starts_with("heights.")
        {
            d.message = self.height_message(id);
        }
        match on {
            Some(t) => d.on(t),
            None => d,
        }
    }

    fn height_message(&self, id: &str) -> String {
        let (row, what) = (crate::heights::row(&self.field), names::what(id));
        let heights = match (self.was, self.now) {
            (Some(a), Some(b)) => {
                format!("It was tied at Z {a:.3}, and what is `{id}` now is at Z {b:.3}. ")
            }
            (Some(a), None) => format!("It was tied at Z {a:.3}. "),
            (None, Some(b)) => format!("What is `{id}` now is at Z {b:.3}. "),
            (None, None) => String::new(),
        };
        let how = if self.exist {
            "choose the height again, or look at it and use Confirm picks"
        } else {
            "choose the height again"
        };
        format!(
            "{}: {row} is tied to the {what} `{id}`, which can be something else now, because {} \
             has changed. {heights}Nothing is calculated with it: {how}",
            self.owner_text(),
            self.file
        )
    }
}

impl Session {
    /// The fingerprint of `id` in the loaded model, kept for the next time.
    pub(crate) fn print_now(&self, id: &str) -> Option<PickPrint> {
        if let Some((a, curve)) = split(id)
            && let Some(a) = self.project.artwork(a)
            && a.source().is_none()
        {
            return shape_print(&a.kind, curve);
        }
        let (sid, src, id) = match split(id) {
            Some((a, curve)) => {
                let sid = self.project.artwork(a)?.source()?;
                (sid, self.store.source(sid)?, curve)
            }
            None => {
                let body = body_of(id)?;
                let mut sources = self.store.sources();
                let (sid, src) = sources.find(|(_, s)| s.bodies.iter().any(|b| b.id == body))?;
                (sid, src, id)
            }
        };
        let unit = self.project.source(sid).and_then(|g| g.unit.clone());
        let key = (src.hash.clone(), unit, id.to_owned());
        if let Ok(memo) = self.print_memo.lock()
            && let Some(p) = memo.get(&key)
        {
            return p.clone();
        }
        let p = print_of(&src.bodies, id).map(|p| PickPrint {
            source: Some(sid.to_owned()),
            ..p
        });
        // Without a hash two versions of a source look the same.
        if !key.0.is_empty()
            && let Ok(mut memo) = self.print_memo.lock()
        {
            memo.insert(key, p.clone());
        }
        p
    }

    /// The source of pick `k`: the one it was made in, or else the one that
    /// the project says holds it, or the one that holds it now. For a curve
    /// of artwork, the drawing that the artwork shows.
    pub(crate) fn source_of(&self, k: &PickKey) -> Option<&str> {
        if let Some((a, _)) = split(&k.id) {
            return self.project.artwork(a).and_then(|a| a.source());
        }
        let made = self.project.prints.get(k).and_then(|p| p.source.as_ref());
        if let Some(g) = made.and_then(|s| self.project.source(s)) {
            return Some(&g.id);
        }
        let body = body_of(&k.id)?;
        let listed = self.project.geometry.iter();
        let mut listed = listed.filter(|g| g.bodies.iter().any(|b| b.id == body));
        listed
            .next()
            .map(|g| g.id.as_str())
            .or_else(|| self.loaded_in(&body))
    }

    /// The source whose loaded bodies have `body`: the one a calculation
    /// takes.
    fn loaded_in(&self, body: &str) -> Option<&str> {
        let mut sources = self.store.sources();
        let has = sources.find(|(_, s)| s.bodies.iter().any(|b| b.id == body));
        has.map(|(id, _)| id)
    }

    /// Whether the loaded file of source `id` is the one the project's picks
    /// were made on.
    pub(crate) fn is_known_file(&self, id: &str) -> bool {
        let hash = self.project.source(id).and_then(|g| g.hash.as_ref());
        let loaded = self.store.source(id);
        hash.is_none_or(|h| loaded.is_none_or(|l| l.hash == *h))
    }

    /// Whether pick `k` still means what was picked, as far as can be told.
    /// A named pick is held by its name ([`Session::broken_picks`]).
    pub(crate) fn pick_holds(&self, k: &PickKey) -> bool {
        let stored = self.project.toolpath(&k.owner);
        let stored = stored.and_then(|(_, t)| t.params.pick_name(&k.id));
        if let Some(n) = stored
            && self.name_holds(k, n).is_some()
        {
            return true;
        }
        // A shape has no file: what was picked is its side, or for plain
        // curves the line at that place.
        if let Some((a, _)) = split(&k.id)
            && (self.project.artwork(a)).is_some_and(|a| a.source().is_none())
        {
            return self.project.prints.get(k).is_none_or(|p| {
                self.print_now(&k.id)
                    .is_some_and(|n| crate::prints::fits(p, &n))
            });
        }
        // All of an artwork follows every change, and so has no body here.
        let id = split(&k.id).map_or(k.id.as_str(), |x| x.1);
        let (Some(body), Some(source)) = (body_of(id), self.source_of(k)) else {
            // No source ever had it: the calculation says so.
            return true;
        };
        if self.store.source(source).is_none() {
            // Its file cannot be read, which is an error of its own.
            return true;
        }
        match self.project.prints.get(k) {
            // The artwork shows another drawing since.
            Some(p) if split(&k.id).is_some() && p.source.as_deref() != Some(source) => false,
            Some(p) if k.is_height() => is_same_height(self.source_bodies(source), &k.id, p),
            Some(p) if p.name.is_some() && !k.id.starts_with("b-") => {
                is_same(self.store.bodies(), &k.id, p)
            }
            Some(p) => self
                .print_now(&k.id)
                .is_some_and(|n| crate::prints::fits(p, &n)),
            None => self.is_known_file(source) && self.loaded_in(&body).is_none_or(|l| l == source),
        }
    }

    /// Whether pick `k` still points at what has the name `name`; `None` when
    /// names say nothing of it. The name of a height must be beyond doubt.
    pub(crate) fn name_holds(&self, k: &PickKey, name: &str) -> Option<bool> {
        if k.is_height() {
            names::height_holds(self.store.bodies().collect::<Vec<_>>(), &k.id, name)
        } else {
            names::pick_holds(self.store.bodies(), &k.id, name)
        }
    }

    fn source_bodies(&self, source: &str) -> &[fluut_cam::geometry::SetupBody] {
        self.store.source(source).map_or(&[], |s| &s.bodies)
    }

    /// Whether pick `k` is unproven or its name is gone.
    pub(crate) fn is_doubtful(&self, k: &PickKey) -> bool {
        let stored = self.project.toolpath(&k.owner);
        let name = stored.and_then(|(_, t)| t.params.pick_name(&k.id));
        !self.pick_holds(k) || name.is_some_and(|n| self.name_holds(k, n) == Some(false))
    }

    /// `keys` that nobody can prove, by owner and field.
    fn unproven_of(&self, keys: &[PickKey]) -> Vec<UnprovenPicks> {
        let mut out: Vec<UnprovenPicks> = Vec::new();
        for k in keys.iter().filter(|k| !self.pick_holds(k)) {
            let exists = self.print_now(&k.id).is_some();
            if let Some(u) = (out.iter_mut()).find(|u| u.owner == k.owner && u.field == k.field) {
                if !u.ids.contains(&k.id) {
                    u.ids.push(k.id.clone());
                }
                u.exist &= exists;
                continue;
            }
            let setup = self.project.setup(&k.owner);
            let tp = self.project.toolpath(&k.owner).map(|(_, t)| &t.name);
            let source = self.source_of(k).and_then(|s| self.project.source(s));
            let shape = split(&k.id).and_then(|(a, _)| self.project.artwork(a));
            let shape = shape.filter(|a| a.source().is_none());
            let file = source.map(|g| g.path.clone());
            out.push(UnprovenPicks {
                owner: k.owner.clone(),
                owner_name: setup.map(|s| &s.name).or(tp).cloned().unwrap_or_default(),
                setup: setup.is_some(),
                field: k.field.clone(),
                ids: vec![k.id.clone()],
                exist: exists,
                file: shape
                    .map(crate::artwork::title)
                    .or(file)
                    .unwrap_or_else(|| "the model file".into()),
                was: None,
                now: None,
            });
        }
        out
    }

    /// The unproven picks that toolpath or Setup `owner` holds itself.
    pub fn own_unproven_picks(&self, owner: &str) -> Vec<UnprovenPicks> {
        let keys: Vec<PickKey> = match (self.project.setup(owner), self.project.toolpath(owner)) {
            (Some(s), _) => (setup_picks(s).into_iter())
                .map(|(field, id)| key(owner, field, id))
                .collect(),
            (None, Some((_, t))) => fluut_model::picks::params_picks(owner, &t.params),
            _ => Vec::new(),
        };
        self.unproven_of(&keys)
    }

    /// The unproven picks that Setup `id` works with: its own, and those it
    /// takes from the Setups it is based on.
    pub fn setup_unproven_picks(&self, id: &str) -> Vec<UnprovenPicks> {
        let mut keys = Vec::new();
        let mut want = vec!["geometry", "orientation", "stock"];
        let mut at = self.project.setup(id);
        // A chain cannot be longer than the project.
        for _ in 0..self.project.setups.len() {
            let Some(s) = at else { break };
            let own = setup_picks(s).into_iter();
            keys.extend(
                own.filter(|(f, _)| want.contains(f))
                    .map(|(f, id)| key(&s.id, f, id)),
            );
            want.retain(|f| match *f {
                "geometry" => s.geometry.as_ref().is_none_or(|g| g.bodies.is_none()),
                "orientation" => s.orientation.is_none(),
                // The parent's stock is what this one starts from.
                _ => matches!(s.stock, None | Some(StockSpec::FromPrevious)),
            });
            if s.stock == Some(StockSpec::FromPrevious) {
                // What is left of the parent's stock lies as the parent does.
                want = vec!["geometry", "orientation", "stock"];
            }
            at = (s.based_on.as_deref()).and_then(|p| self.project.setup(p));
        }
        self.unproven_of(&keys)
    }

    /// Everything unproven that toolpath `id` is calculated with: its own
    /// picks and its Setup's.
    pub fn unproven_picks(&self, id: &str) -> Vec<UnprovenPicks> {
        let Some((s, _)) = self.project.toolpath(id) else {
            return Vec::new();
        };
        let mut out = self.setup_unproven_picks(&s.id);
        out.extend(self.own_unproven_picks(id));
        out
    }

    /// Everything unproven that a simulation of Setup `id` stands on.
    pub(crate) fn simulated_unproven_picks(&self, id: &str) -> Vec<UnprovenPicks> {
        let mut out = self.setup_unproven_picks(id);
        let tps = self
            .project
            .setup(id)
            .into_iter()
            .flat_map(|s| &s.toolpaths);
        for t in tps.filter(|t| t.is_enabled()) {
            out.extend(self.own_unproven_picks(&t.id));
        }
        out
    }

    /// Takes the picks of toolpath or Setup `owner` as they are now: the
    /// user has looked at them (#178). One undo step. An error when there is
    /// nothing to confirm, or a pick is not in the model.
    pub fn confirm_picks(&mut self, owner: &str) -> Result<(), EditError> {
        let found = self.own_unproven_picks(owner);
        if found.is_empty() {
            return Err(EditError(format!("`{owner}` has no picks to confirm")));
        }
        let mut prints = Vec::new();
        for u in &found {
            for id in &u.ids {
                let Some(p) = self.print_now(id) else {
                    return Err(EditError(format!(
                        "{}: `{id}` of {} is not in {}: pick again",
                        u.owner_text(),
                        u.field,
                        u.file
                    )));
                };
                prints.push((key(owner, &u.field, id), p));
            }
        }
        self.apply_as_is(Edit::SetPrints(prints)).map(|_| ())
    }

    /// `edit` with the fingerprints of the picks it makes, as one undo step.
    /// A copy of an unproven pick is as unproven as the pick; only a field
    /// that is set is a pick of the user.
    pub(crate) fn with_prints(&self, edit: Edit) -> Edit {
        if !matches!(
            edit,
            Edit::SetToolpathField { .. }
                | Edit::SetSetupField { .. }
                | Edit::AddToolpath { .. }
                | Edit::AddSetup { .. }
                | Edit::DuplicateAs { .. }
                | Edit::Group { .. }
        ) {
            return edit;
        }
        let Ok((p, _)) = fluut_model::edit::apply(&self.project, &edit) else {
            return edit;
        };
        let after = picks(&p);
        if after.is_empty() {
            return edit;
        }
        let before: BTreeSet<PickKey> = picks(&self.project).into_iter().collect();
        let made = sets_one_field(&edit);
        let mut prints = Vec::new();
        for k in after {
            if before.contains(&k) || p.prints.contains_key(&k) {
                continue;
            }
            let doubt = (before.iter())
                .filter(|b| !made && b.id == k.id)
                .find(|b| self.is_doubtful(b));
            let print = match doubt {
                Some(b) => {
                    Some((self.project.prints.get(b).cloned()).unwrap_or_else(PickPrint::unknown))
                }
                None => self.print_now(&k.id),
            };
            prints.extend(print.map(|x| (k, x)));
        }
        if prints.is_empty() {
            return edit;
        }
        let label = edit.label();
        Edit::Group {
            label,
            edits: vec![edit, Edit::SetPrints(prints)],
        }
    }

    /// The project as its file gets it: every pick that is known to be right
    /// has its fingerprint.
    pub(crate) fn project_for_file(&self) -> Project {
        let mut p = self.project.clone();
        let missing: Vec<(PickKey, PickPrint)> = picks(&p)
            .into_iter()
            .filter(|k| !p.prints.contains_key(k) && self.pick_holds(k))
            .filter_map(|k| self.print_now(&k.id).map(|x| (k, x)))
            .collect();
        if !missing.is_empty() {
            Arc::make_mut(&mut p.prints).extend(missing);
        }
        p
    }

    /// At opening: gives every pick that is known to be right its
    /// fingerprint, as if the file had it. The file is not changed by that.
    pub(crate) fn add_missing_prints(&mut self) {
        let p = self.project_for_file();
        if p != self.project {
            self.project = p.clone();
            self.saved = p.clone();
            self.doc_restart(p);
        }
    }

    /// After opening: moves each pick to what its fingerprint finds in a
    /// file that has changed, as one edit. Gives a warning for each toolpath
    /// and Setup whose picks moved.
    pub(crate) fn follow_changed_files(&mut self) -> Vec<Diagnostic> {
        let mut finders: BTreeMap<String, Finder<'_>> = BTreeMap::new();
        let mut moves: Vec<PickMove> = Vec::new();
        for k in picks(&self.project) {
            let Some(p) = self.project.prints.get(&k) else {
                continue;
            };
            if self.pick_holds(&k) {
                continue;
            }
            let Some(source) = self.source_of(&k) else {
                continue;
            };
            let Some(src) = self.store.source(source) else {
                continue;
            };
            let f = (finders.entry(source.to_owned())).or_insert_with(|| Finder::new(&src.bodies));
            let (on, id) = split(&k.id).map_or((None, k.id.as_str()), |(a, id)| (Some(a), id));
            let found = if k.is_height() {
                f.find_height(id, p)
            } else {
                f.find(id, p)
            };
            if let Some(to) = found.filter(|to| to != id) {
                let to = put_back(on, to);
                moves.push(PickMove { pick: k, to });
            }
        }
        drop(finders);
        let mut by_owner: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for m in &moves {
            let text = format!("`{}` is `{}` now", m.pick.id, m.to);
            by_owner.entry(&m.pick.owner).or_default().push(text);
        }
        let mut out = Vec::new();
        for (owner, moved) in by_owner {
            let setup = self.project.setup(owner);
            let tp = self.project.toolpath(owner);
            let (what, name) = match (setup, tp) {
                (Some(s), _) => ("Setup", s.name.as_str()),
                (_, Some((_, t))) => ("toolpath", t.name.as_str()),
                _ => continue,
            };
            let more = match moved.len().saturating_sub(3) {
                0 => String::new(),
                n => format!(", and {n} more"),
            };
            let shown = moved[..moved.len().min(3)].join(", ");
            let d = Diagnostic::warning(
                "model.pick.moved",
                format!(
                    "{what} `{owner}` ({name}): the model file has changed, and the picks follow \
                     what was picked: {shown}{more}"
                ),
            );
            out.push(if setup.is_none() { d.on(owner) } else { d });
        }
        if !moves.is_empty() {
            let edit = Edit::Group {
                label: "Follow the changed model file".into(),
                edits: vec![Edit::MovePicks(moves)],
            };
            if let Err(e) = self.apply_as_is(edit) {
                // The picks stay unproven, which is safe.
                log::warn!("cannot move the picks: {e}");
                return Vec::new();
            }
        }
        out
    }

    /// The message about a file that changed names the toolpaths and Setups
    /// to look at, as they are now.
    pub(crate) fn name_changed_files(&mut self) {
        if !self.warnings.iter().any(|d| d.code == CHANGED) {
            return;
        }
        let mut warnings = std::mem::take(&mut self.warnings);
        for g in &self.project.geometry {
            let head = format!("geometry `{}`:", g.id);
            let mine = |d: &&mut Diagnostic| d.code == CHANGED && d.message.starts_with(&head);
            let Some(d) = warnings.iter_mut().find(mine) else {
                continue;
            };
            let all = picks(&self.project);
            let of: Vec<PickKey> = (all.into_iter())
                .filter(|k| self.source_of(k) == Some(g.id.as_str()))
                .collect();
            let mut owners: Vec<String> = Vec::new();
            for u in self.unproven_of(&of) {
                let t = u.owner_text();
                if !owners.contains(&t) {
                    owners.push(t);
                }
            }
            let picks = if owners.is_empty() {
                String::new()
            } else {
                format!(
                    "; picks that cannot be proven to be the same are in {}: pick again, or look \
                     at them and use Confirm picks",
                    owners.join(", ")
                )
            };
            d.message = format!("{head} {} changed since it was imported{picks}", g.path);
        }
        self.warnings = warnings;
    }
}

/// The fingerprint of the curve `id` of a shape. A side of a shape is held by
/// what it is, so that it stays picked when the sizes change; a plain curve by
/// where it is, as a curve of a drawing.
fn shape_print(kind: &ArtworkKind, id: &str) -> Option<PickPrint> {
    let bodies = shape::bodies(kind);
    let now = print_of(&bodies, id)?;
    let number = id.rsplit_once('.').and_then(|(_, n)| n.parse().ok())?;
    Some(match shape::role(kind, number) {
        None => now,
        Some(role) => PickPrint {
            kind: match kind {
                ArtworkKind::Ellipse { .. } => "ellipse".into(),
                _ => now.kind,
            },
            source: None,
            name: Some(role),
            dir: Vec::new(),
            at: Vec::new(),
        },
    })
}

/// The id of what is `id` in a drawing, on the artwork `on`.
pub(crate) fn put_back(on: Option<&str>, id: String) -> String {
    match on {
        Some(a) => format!("{a}/{id}"),
        None => id,
    }
}

fn key(owner: &str, field: &str, id: &str) -> PickKey {
    PickKey {
        owner: owner.to_owned(),
        field: field.to_owned(),
        id: id.to_owned(),
    }
}

/// Whether `edit` sets one field, with the names of its picks at most.
pub(crate) fn sets_one_field(edit: &Edit) -> bool {
    match edit {
        Edit::SetToolpathField { .. } | Edit::SetSetupField { .. } => true,
        Edit::Group { edits, .. } => match &edits[..] {
            [Edit::SetToolpathField { toolpath, key, .. }, rest @ ..] => rest.iter().all(|e| {
                matches!(e, Edit::SetToolpathField { toolpath: t, key: k, .. }
                        if t == toolpath && k == key)
            }),
            _ => false,
        },
        _ => false,
    }
}
