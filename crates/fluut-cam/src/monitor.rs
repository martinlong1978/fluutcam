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

/// A count of steps done, shared by parallel work, with the total.
#[derive(Debug)]
pub struct Steps<'a> {
    m: Option<&'a dyn Monitor>,
    done: std::sync::atomic::AtomicU64,
    total: std::sync::atomic::AtomicU64,
}

impl<'a> Steps<'a> {
    /// `total` steps, after `done` already done.
    pub fn new(m: Option<&'a dyn Monitor>, done: u64, total: u64) -> Steps<'a> {
        let s = Steps {
            m,
            done: done.into(),
            total: total.into(),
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
        let d = self.done.fetch_add(n, std::sync::atomic::Ordering::Relaxed) + n;
        step(self.m, d, self.total());
    }

    /// `n` more steps done, reported without looking for a cancel (for a
    /// caller that has just looked).
    pub fn add_quietly(&self, n: u64) {
        let d = self.done.fetch_add(n, std::sync::atomic::Ordering::Relaxed) + n;
        if let Some(m) = self.m {
            m.progress(d.min(self.total()), self.total());
        }
    }

    /// The total, which work found along the way may raise.
    pub fn total(&self) -> u64 {
        self.total.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// `n` more steps to do than planned (levels a refinement adds).
    pub fn grow(&self, n: u64) {
        self.total
            .fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    }

    /// Steps done so far.
    pub fn done(&self) -> u64 {
        self.done.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Stops if cancelled, without a step.
    pub fn check(&self) {
        check(self.m);
    }
}
