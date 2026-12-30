// SPDX-License-Identifier: MIT OR Apache-2.0

//! The jobs that run apart from the worker (#266): calculate, simulate, fit
//! and post.
//!
//! Each runs on a copy of the project ([`fluut_core::Session::apart`]), on a
//! thread of its own and in a thread pool of its own, and tells the worker
//! what it worked out. So the worker stays free to edit and save, and a job
//! that does not stop can be left behind: it owns nothing that the window or
//! a later job needs.

// The error of a step is how the job ends, made once a job at most.
#![allow(clippy::result_large_err)]

use super::{FitOf, FitResult, Frame, JobMonitor, Report, fit_of};
use crate::jobs::{CalcTargets, JobCx, Outcome, PostRequest, Program, Request};
use crate::text::tr;
use fluut_core::fluut_sim::Player;
use fluut_core::session::apart::{Apart, Gains};
use fluut_core::{JobState, NodeId, PostOptions, SimResult, SimSettings, SimState, Targets};
use fluut_model::Diagnostic;
use fluut_model::library::DefKind;
use fluut_model::project::plan_id;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

/// The news of the jobs, both ends of its channel.
pub(super) type NewsChannel = (Sender<(JobCx, News)>, Receiver<(JobCx, News)>);

/// What a job is to do.
pub(super) enum Work {
    Calculate(CalcTargets),
    Simulate(String, SimSettings),
    Fit(String, SimSettings),
    /// The post, resolved, and the request.
    Post(String, PostRequest, SimSettings),
}

/// What a job tells the worker while it runs, and at its end.
pub(super) enum News {
    /// A toolpath starts.
    Step(String),
    /// More results, with the reports of the toolpath just calculated.
    Gained(Gains, Vec<Report>),
    /// Every toolpath is calculated.
    Calculated,
    Done(End),
}

/// How a job ends; the worker finishes what is left of it.
pub(super) enum End {
    Outcome(Outcome),
    Simulated {
        findings: usize,
        setup: String,
        /// The stock at the end, ready to show.
        stock: Box<Stock>,
    },
    Fitted {
        inlay: String,
        of: Box<FitOf>,
        fit: FitResult,
    },
    /// A program; it is written to `output` if there is one.
    Posted {
        program: Box<Program>,
        output: Option<std::path::PathBuf>,
    },
}

/// The stock of a Setup at the end of its simulation, ready to show.
pub(super) struct Stock {
    pub result: Arc<SimResult>,
    pub player: Player,
    pub frame: Frame,
}

/// The stock at the end (#32), with progress and cancel. `None` when it is
/// cancelled: there is no player then, and the next scrub builds one.
pub(super) fn final_stock(setup: &str, r: &Arc<SimResult>, cx: &JobCx) -> Option<Stock> {
    let sim = &r.sim;
    let player = Player::with_monitor(sim, sim.chords.len(), &JobMonitor(cx)).ok()?;
    let at = sim.tool_at(sim.duration()).map(|(_, p)| p);
    let frame = Frame {
        setup: setup.to_owned(),
        t: f64::INFINITY,
        blocks: Some(player.mesh().blocks().to_vec()),
        rebuilt: player.mesh().blocks().len(),
        tool: at.map(|p| p.tip.as_vec3().to_array()),
        tool_machine: at.map(|p| p.machine_tip().as_vec3().to_array()),
        requests: 0,
    };
    Some(Stock {
        result: r.clone(),
        player,
        frame,
    })
}

/// The way from a job to the worker.
pub(super) struct Tell {
    /// The job as the window knows it.
    pub cx: JobCx,
    pub news: Sender<(JobCx, News)>,
    /// The worker waits for requests: this one says there is news.
    pub wake: Sender<Request>,
}

impl Tell {
    fn send(&self, news: News) {
        // The worker may be gone: the window closed.
        let _ = self.news.send((self.cx.clone(), news));
        let _ = self.wake.send(Request::JobNews);
    }
}

/// Keeps every thread of a job's pool, as a toolpath that never looks for a
/// cancel does.
#[cfg(test)]
pub(super) type Stick = Arc<std::sync::Mutex<std::sync::mpsc::Receiver<bool>>>;

/// The threads a job calculates on: its own, so a job that was left behind
/// keeps none that the next one needs.
pub(super) fn pool() -> Option<Arc<rayon::ThreadPool>> {
    rayon::ThreadPoolBuilder::new()
        .thread_name(|i| format!("fluut-calc-{i}"))
        .stack_size(8 << 20)
        .build()
        .inspect_err(|e| log::warn!("no thread pool for the job: {e}"))
        .ok()
        .map(Arc::new)
}

struct Job {
    apart: Apart,
    /// The progress and cancel the job looks at.
    cx: JobCx,
    tell: Tell,
}

/// Starts `work` on `apart`. Its end comes as [`News::Done`], after a panic
/// too.
pub(super) fn start(
    apart: Apart,
    work: Work,
    tell: Tell,
    pool: Option<Arc<rayon::ThreadPool>>,
    #[cfg(test)] stick: Option<Stick>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("fluut-job".into())
        .spawn(move || {
            let cx = tell.cx.clone();
            let news = tell.news.clone();
            let wake = tell.wake.clone();
            let run = move || {
                #[allow(unused_mut)]
                let mut job = Job {
                    apart,
                    cx: tell.cx.clone(),
                    tell,
                };
                #[cfg(test)]
                if let Some(s) = stick {
                    job.stuck(&s);
                }
                let end = job.run(work);
                job.tell.send(News::Done(end));
            };
            let done = catch_unwind(AssertUnwindSafe(|| match &pool {
                Some(p) => p.install(run),
                None => run(),
            }));
            if done.is_err() {
                // The crash report has the details.
                let d = Diagnostic::error("app.job.panicked", tr("job-panicked"));
                let end = End::Outcome(Outcome::Failed(vec![d]));
                Tell { cx, news, wake }.send(News::Done(end));
            }
        })
        .map(drop)
}

impl Job {
    #[cfg(test)]
    fn stuck(&mut self, s: &Stick) {
        let waits = |_: rayon::BroadcastContext<'_>| s.lock().is_ok_and(|r| r.recv() == Ok(true));
        let panics = rayon::broadcast(waits).contains(&true);
        // It never looked: what it is asked does not reach it.
        self.cx.cancel = crate::jobs::CancelToken::default();
        assert!(!panics, "a job made to panic");
    }

    fn run(&mut self, work: Work) -> End {
        let end = match work {
            Work::Calculate(targets) => self
                .calculate(&targets, 0)
                .map(|count| End::Outcome(Outcome::Calculated { count })),
            Work::Simulate(setup, settings) => self.simulate(setup, &settings),
            Work::Fit(inlay, settings) => self.fit(inlay, &settings),
            Work::Post(post, req, settings) => self.post(post, req, &settings),
        };
        end.unwrap_or_else(End::Outcome)
    }

    /// Sends what is new in the copy.
    fn gained(&mut self, reports: Vec<Report>) {
        let gains = self.apart.gains();
        self.tell.send(News::Gained(gains, reports));
    }

    /// Calculates the targets one toolpath at a time, in project order: one
    /// step of the job's progress each, moving within the step as the
    /// calculation reports, then `extra` steps for the caller. Cancel
    /// stops the calculation where it is. Returns how many toolpaths of the
    /// project are done.
    fn calculate(&mut self, targets: &CalcTargets, extra: u64) -> Result<usize, Outcome> {
        // One with a list of tools is calculated as its parts, a step each.
        let divided = self.apart.session.divided();
        let ids: Vec<String> = (divided.project().setups.iter())
            .flat_map(|s| s.toolpaths.iter())
            .filter(|t| match targets {
                CalcTargets::All => true,
                CalcTargets::Toolpaths(ids) => ids.iter().any(|x| divided.is_of(&t.id, x)),
            })
            .map(|t| t.id.clone())
            .collect();
        drop(divided);
        self.cx.progress.set_total(ids.len() as u64 + extra);
        // The toolpaths of the project, and whether all of each is done.
        let mut done: BTreeMap<String, bool> = BTreeMap::new();
        for id in ids {
            if self.cx.cancel.is_cancelled() {
                return Err(Outcome::Cancelled);
            }
            self.tell.send(News::Step(id.clone()));
            let session = &mut self.apart.session;
            let hash = session
                .graph()
                .hash(&NodeId::Result(id.clone()))
                .unwrap_or_default()
                .to_owned();
            // Earlier toolpaths that this one needs (in-process stock) come
            // back too; they were reported in their own step.
            let reports = session
                .calculate_monitored(&Targets::Toolpaths(vec![id.clone()]), &JobMonitor(&self.cx));
            if reports.iter().any(|r| r.state == JobState::Cancelled) {
                self.gained(Vec::new());
                return Err(Outcome::Cancelled);
            }
            let mut own = Vec::new();
            for report in reports.into_iter().filter(|r| r.toolpath == id) {
                let ok = matches!(report.state, JobState::Done { .. });
                *done.entry(plan_id(&id).to_owned()).or_insert(true) &= ok;
                own.push(Report {
                    hash: hash.clone(),
                    report,
                });
            }
            self.cx.progress.advance();
            self.gained(own);
        }
        self.tell.send(News::Calculated);
        Ok(done.values().filter(|ok| **ok).count())
    }

    /// Calculates what is stale in the Setup, simulates it and makes the
    /// final stock, each step with progress and cancel: the toolpaths, the
    /// simulation (its cut and verification), then the stock's mesh.
    fn simulate(&mut self, setup: String, settings: &SimSettings) -> Result<End, Outcome> {
        let session = &self.apart.session;
        let Some(s) = session.project.setup(&setup) else {
            return Err(Outcome::Failed(vec![Diagnostic::error(
                "app.setup.missing",
                format!("no Setup `{setup}`"),
            )]));
        };
        let divided = session.divided();
        let all = divided.project().setup(&s.id).unwrap_or(s);
        let ids = all.toolpaths.iter().map(|t| t.id.clone()).collect();
        drop(divided);
        self.calculate(&CalcTargets::Toolpaths(ids), 2)?;
        if self.cx.cancel.is_cancelled() {
            return Err(Outcome::Cancelled);
        }
        let monitor = JobMonitor(&self.cx);
        let done = self.apart.session.simulate(&setup, settings, &monitor);
        self.cx.progress.advance();
        self.gained(Vec::new());
        let r = match done {
            Ok(r) => r,
            Err(_) if self.cx.cancel.is_cancelled() => return Err(Outcome::Cancelled),
            Err(d) => return Err(Outcome::Failed(d)),
        };
        let Some(stock) = final_stock(&setup, &r, &self.cx) else {
            return Err(Outcome::Cancelled);
        };
        Ok(End::Simulated {
            findings: r.sim.findings.len() + r.notes.len(),
            setup,
            stock: Box::new(stock),
        })
    }

    /// Puts the halves of `inlay` together, with progress and cancel. What is
    /// wrong with them is a result too: the window shows it.
    fn fit(&mut self, inlay: String, settings: &SimSettings) -> Result<End, Outcome> {
        self.cx.progress.set_total(1);
        let session = &self.apart.session;
        let fit = session.inlay_fit(&inlay, settings, &JobMonitor(&self.cx));
        if self.cx.cancel.is_cancelled() {
            return Err(Outcome::Cancelled);
        }
        let sim = |id: &str| session.simulation(id, settings);
        let i = session.project.inlay(&inlay);
        let Some(of) = i.and_then(|i| fit_of(i, sim)) else {
            return Err(Outcome::Failed(fit.err().unwrap_or_default()));
        };
        Ok(End::Fitted {
            inlay,
            of: Box::new(of),
            fit: fit.map(Arc::new),
        })
    }

    /// Calculates what is stale (with progress and cancel), then posts.
    fn post(
        &mut self,
        post: String,
        req: PostRequest,
        settings: &SimSettings,
    ) -> Result<End, Outcome> {
        self.calculate(&CalcTargets::All, 0)?;
        let opts = PostOptions {
            date: req.date.clone(),
            time: req.time.clone(),
            notes: String::new(),
        };
        let session = &mut self.apart.session;
        // Built-in posts, then the project's `posts/` (D06 section 4.1).
        let store = session.library.mem_store(DefKind::Post);
        let (output, reports) = session
            .post(&post, &store, &opts)
            .map_err(Outcome::Failed)?;
        let mut unchecked = session.simulation_checks(settings);
        unchecked.retain(|c| !matches!(c.state, SimState::Done { errors: 0, .. }));
        Ok(End::Posted {
            program: Box::new(Program {
                // The worker knows the post's extension.
                extension: String::new(),
                named: req.post.is_some(),
                made_with: session.definitions_key(&post),
                post,
                files: output.files,
                warnings: output.warnings,
                unchecked,
                risks: fluut_core::machine_risks(&reports),
                project: session.project.clone(),
            }),
            output: req.output,
        })
    }
}
