// SPDX-License-Identifier: MIT OR Apache-2.0

//! Progress and cancel inside the toolpath types (#33, #41, #42): 3-D
//! roughing, the waterline types, the types that sample the surface and the
//! 2-D types report progress through their long loops and stop at the first
//! check after a cancel.
//!
//! The tests count what happens rather than time it, so a slow runner
//! cannot fail them: the number of checks a calculation makes says how
//! often it looks for a cancel, and the checks made after the cancel say
//! how much work went on. A wall-clock bound is a generous backstop.

mod support;

use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_cam::{CamError, Generated, Monitor, StrategyInput, calculate};
use fluut_geom::{Affine, Surface};
use fluut_model::project::{SetupKind, Toolpath};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use support::cam::{Stock, load, tool, tp};
use support::{finish, step};

/// Counts the checks, cancels after the first `after` and records the
/// progress.
struct Gauge {
    after: u64,
    checks: AtomicU64,
    /// Checks answered "cancelled".
    stopped: AtomicU64,
    first_stop: Mutex<Option<Instant>>,
    progress: Mutex<Vec<(u64, u64)>>,
}

impl Gauge {
    fn new(after: u64) -> Gauge {
        Gauge {
            after,
            checks: 0.into(),
            stopped: 0.into(),
            first_stop: Mutex::new(None),
            progress: Mutex::new(Vec::new()),
        }
    }

    fn checks(&self) -> u64 {
        self.checks.load(Relaxed)
    }

    fn reports(&self) -> Vec<(u64, u64)> {
        self.progress.lock().unwrap().clone()
    }
}

impl Monitor for Gauge {
    fn cancelled(&self) -> bool {
        let n = self.checks.fetch_add(1, Relaxed) + 1;
        if n <= self.after {
            return false;
        }
        self.stopped.fetch_add(1, Relaxed);
        self.first_stop
            .lock()
            .unwrap()
            .get_or_insert_with(Instant::now);
        true
    }

    fn progress(&self, done: u64, total: u64) {
        assert!(done <= total, "{done} of {total}");
        self.progress.lock().unwrap().push((done, total));
    }
}

type Run<'a> = dyn Fn(Option<&dyn Monitor>) -> Result<Generated, CamError> + 'a;

/// A [`Run`] that a pool of threads can take.
type SyncRun<'a> = dyn Fn(Option<&dyn Monitor>) -> Result<Generated, CamError> + Sync + 'a;

/// Runs `go` quietly, with a monitor that never cancels, and with ones that
/// cancel half way through its checks and at the first.
fn check_family(name: &str, min_checks: u64, go: &Run) {
    check_family_with(name, min_checks, 3, go);
}

/// As [`check_family`], for a calculation whose progress takes only
/// `min_steps` different values.
fn check_family_with(name: &str, min_checks: u64, min_steps: usize, go: &Run) {
    let plain = go(None).unwrap_or_else(|e| panic!("{name}: {e}"));
    let full = Gauge::new(u64::MAX);
    let watched = go(Some(&full)).unwrap_or_else(|e| panic!("{name}: {e}"));
    // A monitor changes nothing in the result.
    assert_eq!(
        watched.result.segments().collect::<Vec<_>>(),
        plain.result.segments().collect::<Vec<_>>(),
        "{name}"
    );
    // The calculation looks for a cancel often...
    let n = full.checks();
    assert!(n >= min_checks, "{name}: only {n} checks");
    // ...and reports progress that rises inside it, never past its total.
    let reports = full.reports();
    let mut seen: Vec<u64> = reports.iter().map(|r| r.0).collect();
    seen.dedup();
    assert!(seen.len() >= min_steps, "{name}: progress {reports:?}");
    assert!(reports.iter().all(|r| r.0 <= r.1), "{name}: {reports:?}");
    let top = seen.iter().copied().max().unwrap();
    assert!(top > 0, "{name}");
    // Cancelled half way: it stops, with little work after the cancel.
    let half = Gauge::new(n / 2);
    match go(Some(&half)) {
        Err(CamError::Cancelled) => {}
        other => panic!("{name}: {:?}", other.map(|_| ())),
    }
    // Each piece of parallel work that is left starts, and stops at its first
    // check: how many that are depends on how the threads share the work.
    // (They do not stop as a whole, as `panic_fuse` would make them: a failed
    // offset unwinds the same way, and its place must not change from run to
    // run.) It is a small part of all checks.
    let few = (n / 200).max(64);
    let after = half.stopped.load(Relaxed);
    assert!(
        (1..=few).contains(&after),
        "{name}: {after} checks after the cancel, of {n}"
    );
    assert!(
        half.checks() <= n / 2 + few,
        "{name}: ran on after the cancel"
    );
    let late = half.first_stop.lock().unwrap().unwrap().elapsed();
    assert!(
        late < Duration::from_secs(20),
        "{name}: stopped after {late:?}"
    );
    // It stopped part way: progress was reported, and did not reach its end.
    let last = half.reports().last().copied().unwrap();
    assert!(last.0 <= top, "{name}: {last:?}");
    // Cancelled at the first check: nothing is left half done.
    match go(Some(&Gauge::new(0))) {
        Err(CamError::Cancelled) => {}
        other => panic!("{name}: {:?}", other.map(|_| ())),
    }
}

/// Runs `go` on pools of one and of many threads: the bar rises from 0 to
/// its end without ever stepping back or changing its total inside the
/// type, takes at least `min_steps` different values, and never jumps by
/// more than `max_jump` of its length.
fn check_bar(name: &str, min_steps: usize, max_jump: f64, go: &SyncRun) {
    for threads in [1, 8] {
        let name = format!("{name}, {threads} threads");
        let full = Gauge::new(u64::MAX);
        let r = pool(threads).install(|| go(Some(&full)));
        assert!(r.is_ok(), "{name}: {:?}", r.err());
        let bar = bar(&name, &full.reports());
        let mut seen = bar.clone();
        seen.dedup();
        assert!(seen.len() >= min_steps, "{name}: {} steps", seen.len());
        assert_eq!((bar[0], bar[bar.len() - 1]), (0.0, 1.0), "{name}");
        let jump = seen.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(jump <= max_jump, "{name}: a jump of {jump:.3}");
    }
}

/// On one and on many threads, a cancel half way through the checks of `go`
/// stops it with the bar well before its end.
fn check_stops_early(name: &str, go: &SyncRun) {
    for threads in [1, 8] {
        let name = format!("{name}, {threads} threads");
        let full = Gauge::new(u64::MAX);
        assert!(pool(threads).install(|| go(Some(&full))).is_ok(), "{name}");
        let half = Gauge::new(full.checks() / 2);
        let r = pool(threads).install(|| go(Some(&half)));
        assert!(matches!(r, Err(CamError::Cancelled)), "{name}");
        let bar = bar(&name, &half.reports());
        assert!(bar[bar.len() - 1] < 0.9, "{name}: ran to the end");
    }
}

fn pool(threads: usize) -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap()
}

/// The reports as fractions, checked never to fall. The type and the check
/// after it (the last tenth) count in units of their own, so the total may
/// change once, there.
fn bar(name: &str, reports: &[(u64, u64)]) -> Vec<f64> {
    let mut totals: Vec<u64> = reports.iter().map(|r| r.1).collect();
    totals.dedup();
    assert!(totals.len() <= 2, "{name}: the total changes: {totals:?}");
    let bar: Vec<f64> = reports.iter().map(|r| r.0 as f64 / r.1 as f64).collect();
    if let Some(w) = bar.windows(2).find(|w| w[1] < w[0]) {
        panic!("{name}: the bar falls from {} to {}", w[0], w[1]);
    }
    if totals.len() == 2 {
        let at = reports.iter().position(|r| r.1 == totals[1]).unwrap();
        assert!(
            bar[at - 1] >= 0.899,
            "{name}: the type ends at {}",
            bar[at - 1]
        );
    }
    bar
}

/// A calculation with the harness of `support::cam` (a stock box).
fn with_stock<'a>(
    g: &'a SetupGeometry,
    t: &'a Toolpath,
    s: Stock,
) -> impl Fn(Option<&dyn Monitor>) -> Result<Generated, CamError> + 'a {
    move |m| {
        let tl = tool(t.tool.split('#').nth(1).unwrap());
        let input = StrategyInput {
            toolpath: t,
            geometry: g,
            tool: &tl,
            material: Some("MDF"),
            setup_kind: SetupKind::ThreeAxis,
            env: s.env(),
            stock: Some(s.aabb()),
            to_work: Affine::identity(),
            machine: None,
            post: None,
            in_process: None,
            flat_of: None,
            inlay: None,
            rotary: None,
            monitor: m,
        };
        calculate(&input)
    }
}

/// A calculation with the harness of `support::finish` (no stock).
fn on_model<'a>(
    g: &'a SetupGeometry,
    t: &'a Toolpath,
) -> impl Fn(Option<&dyn Monitor>) -> Result<Generated, CamError> + 'a {
    move |m| {
        let tl = finish::tool(finish::tool_of(t));
        let mut input = finish::input(g, t, &tl);
        input.monitor = m;
        calculate(&input)
    }
}

#[test]
fn rough3d_reports_and_cancels_inside_its_levels() {
    let block = load(&step::pocket_block([0.0; 3]));
    let block_stock = Stock::new([0.0, 0.0, 0.0], [80.0, 60.0, 20.0]);
    let pocket = tp("pocket_3d", "f6", "[passes]\nstep_down = 2\n");
    check_family("pocket_3d", 8, &with_stock(&block, &pocket, block_stock));
    let ol = tp(
        "optimised_load_3d",
        "f6",
        "[passes]\noptimal_load = 1.5\nstep_down = 4\n",
    );
    check_family(
        "optimised_load_3d",
        8,
        &with_stock(&block, &ol, block_stock),
    );
}

#[test]
fn sampler_types_report_and_cancel_inside_their_passes() {
    let g = finish::dome();
    for (kind, passes) in [
        (
            "parallel",
            "stepover = 2\n[linking]\nretract = \"stay_down\"",
        ),
        ("scallop", "stepover = 2"),
        (
            "scallop",
            "stepover = 2\ndirection = \"inside_out\"\ncontinuous = true",
        ),
        ("spiral", "stepover = 2\ndirection = \"inside_out\""),
        (
            "spiral",
            "stepover = 2\ndirection = \"outside_in\"\nmachine_corners = true",
        ),
    ] {
        let t = finish::tp(kind, "b6", &format!("[passes]\n{passes}\n"));
        let name = format!("{kind} {passes}");
        check_family_with(&name, 50, 20, &on_model(&g, &t));
        // No part of the calculation is one long step.
        check_bar(&name, 20, 0.2, &on_model(&g, &t));
        check_stops_early(&name, &on_model(&g, &t));
    }
}

/// The total is known from the start, also where levels are added on the way
/// (a scallop height) or counted late (`trace`): the bar never steps back.
#[test]
fn the_total_is_fixed() {
    let g = finish::dome();
    for (kind, passes) in [
        ("contour", "step_down = 4\nscallop_height = 0.05"),
        (
            "steep_and_shallow",
            "threshold_deg = 30\nsteep = { step_down = 4, scallop_height = 0.05 }\n\
             shallow = { stepover = 3 }",
        ),
        (
            "steep_and_shallow",
            "threshold_deg = 30\nsteep = { step_down = 4 }\n\
             shallow = { pattern = \"scallop\", stepover = 2 }",
        ),
    ] {
        let t = finish::tp(kind, "b6", &format!("[passes]\n{passes}\n"));
        check_bar(kind, 20, 0.5, &on_model(&g, &t));
    }
    let rect = support::cam::wire(&[
        [0.0, 0.0, 20.0],
        [40.0, 0.0, 20.0],
        [40.0, 30.0, 20.0],
        [0.0, 0.0, 20.0],
    ]);
    let trace = tp(
        "trace",
        "v90",
        "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n\
         [heights]\nbottom = { ref = \"stock_top\", offset = -8 }\n[passes]\nstep_down = 1\n",
    );
    let stock = Stock::new([-20.0, -20.0, 0.0], [60.0, 60.0, 20.0]);
    check_bar("trace", 8, 0.2, &with_stock(&rect, &trace, stock));
}

#[test]
fn waterline_types_report_and_cancel_inside_their_levels() {
    let g = finish::dome();
    let contour = finish::tp("contour", "b6", "[passes]\nstep_down = 2\n");
    check_family("contour", 20, &on_model(&g, &contour));
    let horizontal = finish::tp("horizontal", "f6", "[passes]\nstepover = 3\n");
    check_family("horizontal", 10, &on_model(&g, &horizontal));
    let sns = finish::tp(
        "steep_and_shallow",
        "b6",
        "[passes]\nthreshold_deg = 30\nsteep = { step_down = 2 }\nshallow = { stepover = 1.5 }\n",
    );
    check_family("steep_and_shallow", 20, &on_model(&g, &sns));
    let rings = finish::tp(
        "steep_and_shallow",
        "b6",
        "[passes]\nthreshold_deg = 30\nsteep = { step_down = 2 }\n\
         shallow = { pattern = \"scallop\", stepover = 1.5 }\n",
    );
    check_family("steep_and_shallow scallop", 20, &on_model(&g, &rings));
}

/// Counts the checks made at each step of the progress.
#[derive(Default)]
struct Stages {
    done: AtomicU64,
    total: AtomicU64,
    checks: Mutex<std::collections::BTreeMap<u64, u64>>,
}

impl Monitor for Stages {
    fn cancelled(&self) -> bool {
        let mut checks = self.checks.lock().unwrap();
        *checks.entry(self.done.load(Relaxed)).or_default() += 1;
        false
    }

    fn progress(&self, done: u64, total: u64) {
        // The type takes nine tenths of the bar. What comes after it has a
        // total of its own.
        let first = self.total.compare_exchange(0, total / 10, Relaxed, Relaxed);
        if first.is_ok() || first == Err(total / 10) {
            self.done.store(done / 9, Relaxed);
        }
    }
}

/// A contour that is cut on some of the walls only: every stage of it takes
/// steps, looks for a cancel, and stops in its middle. Finding where the
/// cuts start and end did none of it, and on a large part it took most of
/// the time: Cancel did nothing for minutes (#265).
#[test]
fn every_stage_of_a_contour_stops() {
    let g = finish::dome();
    // The upper half ball and one half of the boss under it.
    let mut drive = finish::faces_where(&g, |s| matches!(s, Surface::Sphere { .. }));
    let sides = finish::faces_where(&g, |s| matches!(s, Surface::Cylinder { .. }));
    drive.push(sides[0].clone());
    let drive: Vec<String> = (drive.iter())
        .map(|f| format!("{{ face = \"{f}\" }}"))
        .collect();
    let drive = drive.join(", ");
    for (kind, passes) in [
        ("contour", "step_down = 2"),
        (
            "steep_and_shallow",
            "threshold_deg = 30\nsteep = { step_down = 2 }\nshallow = { stepover = 3 }",
        ),
    ] {
        let t = finish::tp(
            kind,
            "b6",
            &format!(
                "[geometry]\ndrive_faces = [{drive}]\n\
                 [heights]\nbottom = {{ ref = \"work_zero\", offset = 0 }}\n\
                 [passes]\n{passes}\n"
            ),
        );
        let go = on_model(&g, &t);
        // One thread: the same checks in the same order each time.
        let one = pool(1);
        let seen = Stages::default();
        assert!(one.install(|| go(Some(&seen))).is_ok());
        let checks = seen.checks.into_inner().unwrap();
        // From 28 down to 0 mm by 2.
        let levels = 14;
        let link = fluut_cam::follow::LINK_STEPS;
        let lines = seen.total.load(Relaxed) - link - 3 * levels;
        let mut from = 0;
        for (stage, steps) in [
            ("seed lines", lines),
            ("levels", levels),
            ("pockets", levels),
            ("starts and ends", levels),
            ("linking", link),
        ] {
            let count = |r: std::ops::Range<u64>| checks.range(r).map(|c| c.1).sum::<u64>();
            let (before, here) = (count(0..from), count(from..from + steps));
            assert!(here > steps, "{kind}, {stage}: {here} checks");
            let half = Gauge::new(before + here / 2);
            let r = one.install(|| go(Some(&half)));
            assert!(matches!(r, Err(CamError::Cancelled)), "{kind}, {stage}");
            let at = half.reports().last().unwrap().0 / 9;
            assert!(
                (from..from + steps).contains(&at),
                "{kind}, {stage}: stopped at {at} of {from} to {}",
                from + steps
            );
            assert!(half.stopped.load(Relaxed) <= 64, "{kind}, {stage}");
            from += steps;
        }
    }
}

#[test]
fn two_d_types_report_and_cancel_inside_their_loops() {
    let plate = load(&step::plate([0.0; 3]));
    let plate_stock = Stock::new([-5.0, -5.0, 0.0], [105.0, 75.0, 20.0]);
    let floor = format!(
        "[geometry]\ndrive_faces = [{{ face = \"{}\" }}]\n",
        face_id(&plate.bodies[0].id, 14)
    );
    for (kind, passes) in [
        ("optimised_load_2d", "optimal_load = 1.5\nstep_down = 4\n"),
        ("pocket_2d", "stepover = 1.5\nstep_down = 4\n"),
    ] {
        let t = tp(kind, "f6", &format!("{floor}[passes]\n{passes}"));
        check_family(kind, 6, &with_stock(&plate, &t, plate_stock));
    }
    let boss = load(&step::boss([0.0; 3]));
    let face = tp("face", "f20", "[passes]\nstep_down = 0.8\n");
    let face_stock = Stock::new([-5.0, -5.0, 0.0], [45.0, 35.0, 12.0]).model(0.0, 10.0);
    check_family("face", 5, &with_stock(&boss, &face, face_stock));
    let holes = load(&step::holes([0.0; 3]));
    let hole_stock = Stock::new([0.0, 0.0, 0.0], [80.0, 50.0, 15.0]);
    let drill = tp(
        "drill",
        "d5",
        "[geometry]\nhole_diameter = { min = 4.9, max = 5.1 }\n",
    );
    check_family("drill", 3, &with_stock(&holes, &drill, hole_stock));
    let bore = tp(
        "bore",
        "f6",
        "[geometry]\nhole_diameter = { min = 21.9, max = 22.1 }\n",
    );
    check_family_with("bore", 2, 2, &with_stock(&holes, &bore, hole_stock));
    let rect = support::cam::wire(&[
        [0.0, 0.0, 20.0],
        [40.0, 0.0, 20.0],
        [40.0, 30.0, 20.0],
        [0.0, 30.0, 20.0],
        [0.0, 0.0, 20.0],
    ]);
    let wire_stock = Stock::new([-20.0, -20.0, 0.0], [60.0, 60.0, 20.0]);
    let w = "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n";
    let contour = tp(
        "contour_2d",
        "f6",
        &format!(
            "{w}[heights]\nbottom = {{ ref = \"work_zero\", offset = 0 }}\n[passes]\nstep_down = 2\n"
        ),
    );
    check_family("contour_2d", 6, &with_stock(&rect, &contour, wire_stock));
    let trace = tp(
        "trace",
        "v90",
        &format!("{w}[heights]\nbottom = {{ ref = \"stock_top\", offset = -8 }}\n"),
    );
    check_family("trace", 4, &with_stock(&rect, &trace, wire_stock));
    let engrave = tp("engrave", "v90", w);
    check_family("engrave", 4, &with_stock(&rect, &engrave, wire_stock));
}

/// `chamfer_2d` needs a V tool and the walls whose top edges it follows.
#[test]
fn chamfer_2d_reports_and_cancels_inside_its_loops() {
    let holes = load(&step::holes([0.0; 3]));
    let stock = Stock::new([0.0, 0.0, 0.0], [80.0, 50.0, 15.0]);
    // The counterbore.
    let id = |f| face_id(&holes.bodies[0].id, f);
    let t = tp(
        "chamfer_2d",
        "v90",
        &format!(
            "[geometry]\ndrive_faces = [{{ face = \"{}\" }}, {{ face = \"{}\" }}]\n\
             [passes]\nside = \"inside\"\nchamfer_width = 1.5\ntip_offset = 0.3\n",
            id(10),
            id(11)
        ),
    );
    check_family("chamfer_2d", 4, &with_stock(&holes, &t, stock));
    check_stops_early("chamfer_2d", &with_stock(&holes, &t, stock));
    // The boss's walls, a longer path.
    let boss = load(&step::boss([0.0; 3]));
    let walls: Vec<String> = (0..8)
        .map(|f| format!("{{ face = \"{}\" }}", face_id(&boss.bodies[0].id, f)))
        .collect();
    let t = tp(
        "chamfer_2d",
        "v90",
        &format!(
            "[geometry]\ndrive_faces = [{}]\n[passes]\nchamfer_width = 1.5\n",
            walls.join(", ")
        ),
    );
    let stock = Stock::new([-5.0, -5.0, 0.0], [45.0, 35.0, 10.0]);
    check_family("chamfer_2d boss", 4, &with_stock(&boss, &t, stock));
    check_stops_early("chamfer_2d boss", &with_stock(&boss, &t, stock));
}
