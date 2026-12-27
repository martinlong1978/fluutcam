// SPDX-License-Identifier: MIT OR Apache-2.0

//! Machining times of toolpaths, many at once (#123).
//!
//! The window shows the time of every calculated toolpath after every edit.
//! One [`Graph`] serves them all: building one per toolpath cost far more
//! than the times themselves. The pass over a toolpath's segments is kept
//! with what it was made from, its result, feeds and the machine's
//! kinematics, and runs again only when one of them differs.

use crate::graph::{Graph, NodeId};
use crate::session::Session;
use crate::sim::{feeds, kinematics};
use fluut_model::setup::resolve_all;
use fluut_path::ToolpathResult;
use fluut_sim::time::{Feeds, Kinematics, estimate, rotary_ends, unwind_time};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

/// The rotary angle a toolpath starts at, and ends at.
type Ends = (Option<f64>, Option<f64>);

#[derive(Debug)]
struct Pass {
    result: Weak<ToolpathResult>,
    feeds: Feeds,
    kinematics: Kinematics,
    seconds: f64,
}

/// What was worked out from the segments of each toolpath's result, by
/// toolpath id. The results are held weakly: they say which result a value
/// is of, without keeping it.
#[derive(Debug, Default)]
pub(crate) struct TimeMemo {
    passes: BTreeMap<String, Pass>,
    ends: BTreeMap<String, (Weak<ToolpathResult>, Ends)>,
    /// Passes over segments made for a time.
    worked: usize,
}

/// Whether `kept` is the very result `now`: a weak pointer keeps its
/// address from being used again.
fn same(kept: &Weak<ToolpathResult>, now: &Arc<ToolpathResult>) -> bool {
    std::ptr::eq(kept.as_ptr(), Arc::as_ptr(now))
}

impl TimeMemo {
    fn seconds(&mut self, id: &str, result: &Arc<ToolpathResult>, f: Feeds, k: Kinematics) -> f64 {
        if let Some(p) = self.passes.get(id)
            && same(&p.result, result)
            && p.feeds == f
            && p.kinematics == k
        {
            return p.seconds;
        }
        self.worked += 1;
        let seconds = estimate(result.segments(), &f, &k);
        let pass = Pass {
            result: Arc::downgrade(result),
            feeds: f,
            kinematics: k,
            seconds,
        };
        self.passes.insert(id.to_owned(), pass);
        seconds
    }

    fn ends(&mut self, id: &str, result: &Arc<ToolpathResult>) -> Ends {
        if let Some((r, e)) = self.ends.get(id)
            && same(r, result)
        {
            return *e;
        }
        let e = rotary_ends(result.segments());
        self.ends.insert(id.to_owned(), (Arc::downgrade(result), e));
        e
    }
}

impl Session {
    /// Estimated machining time of a toolpath's current result, s (D11 §6),
    /// with its feeds and the project's machine, worked out from nothing.
    /// For more than one toolpath use [`Session::time_estimates`]. Of a plan
    /// it is the sum of its parts.
    pub fn time_estimate(&self, toolpath: &str) -> Option<f64> {
        let wanted = BTreeSet::from([toolpath]);
        self.times_of(&self.graph(), &wanted, &mut TimeMemo::default())
            .remove(toolpath)
    }

    /// [`Session::time_estimate`] of each of `toolpaths` that has one, by
    /// id, keeping what it works out for the next time. `graph` is
    /// [`Session::graph`] as the session is now.
    pub fn time_estimates(
        &mut self,
        graph: &Graph,
        toolpaths: &BTreeSet<&str>,
    ) -> BTreeMap<String, f64> {
        let mut memo = std::mem::take(&mut self.times);
        let times = self.times_of(graph, toolpaths, &mut memo);
        self.times = memo;
        times
    }

    /// How many toolpaths [`Session::time_estimates`] has been over the
    /// segments of, in all.
    pub fn times_worked_out(&self) -> usize {
        self.times.worked
    }

    fn times_of(
        &self,
        graph: &Graph,
        wanted: &BTreeSet<&str>,
        memo: &mut TimeMemo,
    ) -> BTreeMap<String, f64> {
        let mut times = BTreeMap::new();
        let Ok(machine) = self.project_machine() else {
            return times;
        };
        let k = kinematics(&machine);
        let current = |id: &str| {
            graph
                .hash(&NodeId::Result(id.to_owned()))
                .and_then(|h| self.result_for(h))
        };
        let divided = self.divided();
        let project = divided.project();
        for (s, rs) in project.setups.iter().zip(resolve_all(project)) {
            let Ok(rs) = rs else {
                continue;
            };
            for (at, t) in s.toolpaths.iter().enumerate() {
                let of = divided.part(&t.id).map(|p| p.plan.as_str());
                let of = of.filter(|p| wanted.contains(p));
                if of.is_none() && !wanted.contains(t.id.as_str()) {
                    continue;
                }
                let (Some(result), Some(tool)) = (current(&t.id), self.tools.get(t.tool_ref()))
                else {
                    continue;
                };
                let f = feeds(&t.params, tool, rs.material.as_deref());
                let mut seconds = memo.seconds(&t.id, &result, f, k);
                // An axis that goes back turns to the angle of the next
                // toolpath of the Setup before it starts (#120).
                if k.rotary_unwinds
                    && let Some(next) = s.toolpaths[at + 1..].iter().find(|x| x.is_enabled())
                    && let Some(r) = current(&next.id)
                {
                    let (_, end) = memo.ends(&t.id, &result);
                    let (start, _) = memo.ends(&next.id, &r);
                    seconds += unwind_time(end, start, &k);
                }
                times.insert(t.id.clone(), seconds);
            }
        }
        // A plan takes as long as its parts, and is known when they all are.
        for id in wanted {
            let parts = divided.parts_of(id);
            if parts.iter().any(|t| t.id == **id) {
                continue;
            }
            let each = parts.iter().map(|t| times.get(&t.id).copied());
            if let Some(sum) = each.sum::<Option<f64>>().filter(|_| !parts.is_empty()) {
                times.insert((*id).to_owned(), sum);
            }
        }
        times
    }
}

#[cfg(test)]
mod tests;
