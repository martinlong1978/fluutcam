// SPDX-License-Identifier: MIT OR Apache-2.0

//! Progress and cancel of a toolpath calculation (#33).
//!
//! A strategy reports `done` of `total` steps of its long loops through
//! [`StrategyInput::step`](crate::StrategyInput::step), which also checks
//! for cancel. A cancelled calculation unwinds with the payload
//! [`Cancelled`] from wherever it was, a `rayon` worker too, and
//! [`calculate`](crate::calculate) turns it into
//! [`CamError::Cancelled`](crate::CamError::Cancelled). `resume_unwind`
//! runs no panic hook: a cancel writes no crash report.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};

/// What a calculation reports to, and asks whether to stop.
pub trait Monitor: Sync {
    fn cancelled(&self) -> bool {
        false
    }

    /// `done` of `total` steps of the calculation.
    fn progress(&self, _done: u64, _total: u64) {}
}

impl fmt::Debug for dyn Monitor + '_ {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Monitor")
    }
}

/// A monitor that never cancels and shows nothing.
#[derive(Copy, Clone, Debug, Default)]
pub struct Quiet;

impl Monitor for Quiet {}

/// The payload of a cancelled calculation.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Cancelled;

/// Reports `done` of `total` to `m`, then stops the calculation if `m`
/// says so.
pub fn step(m: Option<&dyn Monitor>, done: u64, total: u64) {
    let Some(m) = m else {
        return;
    };
    m.progress(done.min(total), total);
    check(Some(m));
}

/// Stops the calculation (unwinding with [`Cancelled`]) if `m` says so.
pub fn check(m: Option<&dyn Monitor>) {
    if m.is_some_and(|m| m.cancelled()) {
        std::panic::resume_unwind(Box::new(Cancelled));
    }
}

/// A count of steps done, shared by parallel work, with the total. What the
/// monitor sees never falls, whatever order the threads finish in.
#[derive(Debug)]
pub struct Steps<'a> {
    m: Option<&'a dyn Monitor>,
    done: AtomicU64,
    total: AtomicU64,
    /// The last count reported; held while reporting, so that reports come
    /// in order.
    shown: Mutex<u64>,
}

impl<'a> Steps<'a> {
    /// `total` steps, after `done` already done.
    pub fn new(m: Option<&'a dyn Monitor>, done: u64, total: u64) -> Steps<'a> {
        let s = Steps {
            m,
            done: done.into(),
            total: total.into(),
            shown: Mutex::new(done),
        };
        step(m, done, total);
        s
    }

    /// One more step done.
    pub fn tick(&self) {
        self.add(1);
    }

    /// `n` more steps done.
    pub fn add(&self, n: u64) {
        self.add_quietly(n);
        self.check();
    }

    /// `n` more steps done, reported without looking for a cancel (for a
    /// caller that has just looked).
    pub fn add_quietly(&self, n: u64) {
        self.done.fetch_add(n, Relaxed);
        let Some(m) = self.m else {
            return;
        };
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        // Counted under the lock: the last thread here reports every step.
        let d = self.done().min(self.total());
        if d > *shown {
            *shown = d;
            m.progress(d, self.total());
        }
    }

    /// The total, which work found along the way may raise.
    pub fn total(&self) -> u64 {
        self.total.load(Relaxed)
    }

    /// `n` more steps to do than planned (levels a refinement adds).
    pub fn grow(&self, n: u64) {
        self.total.fetch_add(n, Relaxed);
    }

    /// Steps done so far.
    pub fn done(&self) -> u64 {
        self.done.load(Relaxed)
    }

    /// Stops if cancelled, without a step.
    pub fn check(&self) {
        check(self.m);
    }
}

/// A fixed number of the steps of a [`Steps`], filled by work counted in
/// its own finer units, or whose amount is only estimated. It reports (and
/// looks for a cancel) only when the work reaches a new step, so counting
/// often is cheap.
#[derive(Debug)]
pub struct Share<'a> {
    steps: &'a Steps<'a>,
    size: u64,
    work: u64,
    done: AtomicU64,
}

impl<'a> Share<'a> {
    /// `size` of the steps of `steps`, for `work` units of work.
    pub fn new(steps: &'a Steps<'a>, size: u64, work: u64) -> Share<'a> {
        Share {
            steps,
            size,
            work: work.max(1),
            done: 0.into(),
        }
    }

    /// `n` more units done. Units beyond the planned work count for nothing.
    pub fn add(&self, n: u64) {
        let before = self.done.fetch_add(n, Relaxed);
        self.report(before, before + n);
    }

    /// At least `n` units done in all.
    pub fn reach(&self, n: u64) {
        let before = self.done.fetch_max(n, Relaxed);
        self.report(before, before.max(n));
    }

    /// All the work done: the rest of the share's steps.
    pub fn finish(&self) {
        self.reach(self.work);
    }

    fn report(&self, before: u64, after: u64) {
        let steps = |n: u64| {
            let n = u128::from(n.min(self.work));
            (n * u128::from(self.size) / u128::from(self.work)) as u64
        };
        let n = steps(after) - steps(before);
        if n > 0 {
            self.steps.add(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;

    #[derive(Default)]
    struct Log(Mutex<Vec<(u64, u64)>>);

    impl Monitor for Log {
        fn progress(&self, done: u64, total: u64) {
            self.0.lock().unwrap().push((done, total));
        }
    }

    /// Reports from many threads rise one by one and end at the total.
    #[test]
    fn reports_never_fall() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .unwrap();
        let log = Log::default();
        let steps = Steps::new(Some(&log), 0, 5000);
        pool.install(|| (0..5000).into_par_iter().for_each(|_| steps.tick()));
        let seen = log.0.into_inner().unwrap();
        assert!(seen.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!((seen[0], seen[seen.len() - 1]), ((0, 5000), (5000, 5000)));
    }

    #[test]
    fn a_share_fills_exactly_its_steps() {
        for (size, work) in [(10, 3), (10, 1000), (7, 7), (5, 0)] {
            let log = Log::default();
            let steps = Steps::new(Some(&log), 0, size + 1);
            let share = Share::new(&steps, size, work);
            (0..work).into_par_iter().for_each(|_| share.add(1));
            // More work than planned counts for nothing.
            share.add(100);
            assert_eq!(steps.done(), size, "{size} {work}");
            share.finish();
            assert_eq!(steps.done(), size, "{size} {work}");
        }
        // Less work than planned: the end fills it.
        let steps = Steps::new(None, 0, 10);
        let share = Share::new(&steps, 10, 1000);
        share.reach(500);
        share.reach(300);
        assert_eq!(steps.done(), 5);
        share.finish();
        assert_eq!(steps.done(), 10);
    }
}
