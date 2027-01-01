// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits that wait behind a busy worker, written down at once (#154).
//!
//! The worker writes an edit to the project's journal when it makes it. Until
//! then only its request queue holds the edit, so a crash during long work on
//! the worker (an import, an update) would lose it. The [`Keeper`] writes each edit to the journal
//! when the user makes it, on a thread of its own: the window waits for no
//! disk. It works out what the edit is on a copy of the window's snapshot
//! that has the earlier ones, as the worker does later on the project itself.

use super::Edit;
use crate::session::Snapshot;
use fluut_model::edit::Edit as ModelEdit;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Edit `n`, made in a window that shows `seen`.
struct Made {
    seen: Arc<Snapshot>,
    n: u64,
    edit: Edit,
}

#[derive(Debug)]
pub struct Keeper {
    tx: Sender<Made>,
}

impl Keeper {
    /// `None` when the thread cannot start: the journal then has an edit
    /// only once it is made.
    pub fn start() -> Option<Keeper> {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("fluut-journal".into())
            .spawn(move || run(&rx))
            .inspect_err(|e| log::warn!("edits that wait are not in the journal: {e}"))
            .ok()?;
        Some(Keeper { tx })
    }

    pub fn keep(&self, seen: &Arc<Snapshot>, n: u64, edit: &Edit) {
        let _ = self.tx.send(Made {
            seen: seen.clone(),
            n,
            edit: edit.clone(),
        });
    }
}

fn run(rx: &Receiver<Made>) {
    // The project the window showed last, with the edits since.
    let mut ahead: Option<(Arc<Snapshot>, Snapshot)> = None;
    let mut since: Vec<(u64, Edit)> = Vec::new();
    while let Ok(Made { seen, n, edit }) = rx.recv() {
        let Some(journal) = seen.waiting.clone() else {
            continue;
        };
        let (was, mut now) = match ahead.take() {
            Some(a) if Arc::ptr_eq(&a.0, &seen) => a,
            old => {
                let same = |j: &fluut_model::journal::Waiting| j.is_same(&journal);
                if !old.is_some_and(|(s, _)| s.waiting.as_ref().is_some_and(same)) {
                    since.clear();
                }
                since.retain(|(n, _)| *n > seen.edits);
                let mut now = (*seen).clone();
                for (_, e) in &since {
                    make(&mut now, e);
                }
                (seen, now)
            }
        };
        if let Some(e) = make(&mut now, &edit)
            && let Err(e) = journal.add(n, &e)
        {
            log::warn!("an edit that waits is not in the journal: {e}");
        }
        since.push((n, edit));
        ahead = Some((was, now));
    }
}

/// Makes `e` in `now`; the edit it is there, if it is one.
fn make(now: &mut Snapshot, e: &Edit) -> Option<ModelEdit> {
    let e = match e {
        Edit::Change(c) => c.edit(now).ok().flatten()?,
        e => e.clone(),
    };
    let e = match e {
        Edit::Model(e) => e,
        Edit::SetParam {
            toolpath,
            path,
            value,
        } => {
            let text = value.as_ref().map(fluut_model::PValue::to_toml);
            ModelEdit::set_toolpath_field(&toolpath, &path, text.as_deref())
        }
        Edit::RemoveArtwork(ids) => {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            fluut_core::artwork::import::remove_edit(&now.project, &ids).ok()?
        }
        Edit::MakeInlays {
            sheet,
            artworks,
            plugs,
        } => {
            let p = &now.project;
            let taken = p.ids().map(str::to_owned).collect();
            fluut_core::ops::inlays_edit(p, &now.tools, taken, &sheet, &artworks, &plugs)
                .ok()?
                .0
        }
        Edit::CopyInlay { inlay, name } => {
            let taken = now.project.ids().map(str::to_owned).collect();
            fluut_core::ops::copy_inlay_edit(&now.project, &taken, &inlay, &name)
                .ok()?
                .0
        }
        // Without the name and the fingerprint, which the model gives: after
        // a crash the pick is named again from the model.
        Edit::PickHeight {
            toolpath,
            field,
            sel,
        } => {
            let h = fluut_model::params::HeightSpec::tied(sel, 0.0);
            let text = fluut_model::params::height_toml(&h, None);
            ModelEdit::set_toolpath_field(&toolpath, &field, Some(&text))
        }
        // Not known here: the worker finds the picks to confirm in the
        // model. After a crash the user is asked to confirm them again.
        Edit::ConfirmPicks { .. } => return None,
        Edit::ReloadToolLibraries | Edit::ReloadDefinitions | Edit::Change(_) => return None,
    };
    now.project = fluut_model::edit::apply(&now.project, &e).ok()?.0;
    Some(e)
}
