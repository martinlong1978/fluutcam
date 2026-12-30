// SPDX-License-Identifier: MIT OR Apache-2.0

//! A copy of a session for one long job (#266).
//!
//! A calculation, a simulation or a post runs on a copy, on a thread of its
//! own, so the session stays free to be edited and saved, and a job that does
//! not stop can be given up. The copy holds no lock, has no journal and writes
//! nothing to disk. What it works out comes back as [`Gains`], which the
//! session takes in; what a job that was given up works out is simply never
//! taken in.

use super::{Cached, Index, Session, put};
use crate::SimResult;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A session copy, and what it had when it was made.
#[derive(Debug)]
pub struct Apart {
    pub session: Session,
    results: BTreeSet<String>,
    last: Index,
    sims: BTreeMap<String, String>,
    calculated: usize,
}

/// What a copy worked out since it was made, or since it was last asked.
#[derive(Debug, Default)]
pub struct Gains {
    /// Results by their hash.
    results: Vec<(String, Cached)>,
    /// The result that is now the last one of a toolpath, by toolpath id.
    last: Vec<(String, String)>,
    /// Simulations by Setup id, with the key each was made for.
    sims: Vec<(String, String, Arc<SimResult>)>,
    calculated: usize,
}

impl Session {
    /// A copy to calculate, simulate or post on. It is made in a moment: the
    /// model and the results are shared, not copied.
    pub fn apart(&self) -> Apart {
        let mut s = Session::new(
            self.project.clone(),
            self.dir.clone(),
            self.store.apart(),
            self.library.clone(),
        );
        s.saved = self.saved.clone();
        s.tools = self.tools.clone();
        s.tool_refs = self.tool_refs.clone();
        s.extra_tool_files = self.extra_tool_files.clone();
        s.user_dir = self.user_dir.clone();
        s.built_in = self.built_in.clone();
        s.warnings = self.warnings.clone();
        s.path = self.path.clone();
        s.places = self.places.clone();
        s.next_job = self.next_job;
        s.cache = self.cache.clone();
        s.disk = self.disk.clone();
        // It reads the kept results and writes none.
        s.read_only = true;
        s.index = self.index.clone();
        s.last = self.last.clone();
        s.sims = self.sims.clone();
        s.calculated = self.calculated;
        Apart {
            results: s.cache.keys().cloned().collect(),
            last: s.index.clone(),
            sims: keys(&s),
            calculated: s.calculated,
            session: s,
        }
    }

    /// Takes in what a copy worked out. The project may have changed since the
    /// copy was made: a result is kept by the hash of what it was worked out
    /// from, so it counts only where that is still so, and is otherwise the
    /// last result of its toolpath, shown as out of date.
    pub fn take_in(&mut self, g: Gains) {
        for (hash, c) in g.results {
            if let Some(d) = self.disk.as_ref().filter(|_| !self.read_only)
                && !d.has(&hash)
            {
                put(d, &hash, &c.result, &c.diagnostics);
            }
            self.cache.entry(hash).or_insert(c);
        }
        let ids = self.toolpath_ids();
        let mut changed = false;
        for (id, hash) in g.last {
            if ids.contains(&id)
                && let Some(r) = self.cache.get(&hash).map(|c| c.result.clone())
            {
                changed |= self.set_last(&id, &hash, r);
            }
        }
        // What is current now comes before what the job saw.
        self.keep_last();
        if changed {
            self.write_index(&self.index);
        }
        for (setup, key, r) in g.sims {
            self.sims.insert(setup, (key, r));
        }
        self.calculated += g.calculated;
    }
}

fn keys(s: &Session) -> BTreeMap<String, String> {
    let all = s.sims.iter();
    all.map(|(setup, (key, _))| (setup.clone(), key.clone()))
        .collect()
}

impl Apart {
    /// What the copy has now that it did not have before.
    pub fn gains(&mut self) -> Gains {
        let s = &self.session;
        let mut g = Gains {
            calculated: s.calculated - self.calculated,
            ..Gains::default()
        };
        for (hash, c) in &s.cache {
            if self.results.insert(hash.clone()) {
                g.results.push((hash.clone(), c.clone()));
            }
        }
        for (id, hash) in &s.index {
            if self.last.get(id) != Some(hash) {
                g.last.push((id.clone(), hash.clone()));
                // A result that the copy had already may not be in the
                // session any more, so it goes along.
                if let Some(c) = s.cache.get(hash) {
                    g.results.push((hash.clone(), c.clone()));
                }
            }
        }
        for (setup, (key, r)) in &s.sims {
            if self.sims.get(setup) != Some(key) {
                g.sims.push((setup.clone(), key.clone(), r.clone()));
            }
        }
        self.last = s.index.clone();
        self.sims = keys(s);
        self.calculated = s.calculated;
        g
    }
}
