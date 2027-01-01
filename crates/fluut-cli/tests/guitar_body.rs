// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `guitar-body` project, a large real part (#237): every toolpath in it
//! calculates with every level, and the simulation finds no gouge, no
//! collision and no rapid in stock in any Setup, but for a graze ([`GRAZE`]). A
//! toolpath that is added to the project is checked without a change here. The
//! 3D pocket is calculated once more for the whole body, for the way it goes
//! between its cuts (#245). A floor with lower ground beside it is cut with open
//! edges, with and without the lower faces picked (#238).
//!
//! Run it with
//! `cargo test --release -p fluut-cli --test guitar_body -- --ignored --nocapture`.

use fluut_core::fluut_sim::{Check, Quiet};
use fluut_core::{JobReport, JobState, Session, SimSettings, Targets};
use fluut_path::{Motion, Segment, ToolpathResult};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How far a rapid may go into the stock at the side of the cutter, mm. A
/// link that lands beside a wall at rapid does not see what is left on it when that is
/// thinner than this (`collision.rs`, the bridges), and Simulate reports it (#244).
/// The 3D pocket leaves its walls a few micrometres thicker than the 2D
/// pockets after it.
const GRAZE: f64 = 0.02;

/// Each test uses all of the computer and some measure times: one at a time.
static ONE: Mutex<()> = Mutex::new(());

fn alone() -> std::sync::MutexGuard<'static, ()> {
    // One that failed must not fail the others.
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// How far `p` is from the tool axis on the straight move `s`, seen from
/// above; 0 for any other move, which no graze is allowed.
fn from_axis(s: &Segment, [px, py]: [f64; 2]) -> f64 {
    let Segment::Line { a, b, .. } = s else {
        return 0.0;
    };
    if a.a.is_some() || a.b.is_some() {
        return 0.0;
    }
    let (ax, ay) = (a.xyz.x(), a.xyz.y());
    let (dx, dy) = (b.xyz.x() - ax, b.xyz.y() - ay);
    let long = dx * dx + dy * dy;
    let t = if long > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (px - ax - dx * t, py - ay - dy * t);
    (x * x + y * y).sqrt()
}

/// How far the level cuts of each depth go: the lowest X and Y and the highest,
/// from the top level down.
fn levels(r: &ToolpathResult) -> Vec<[f64; 4]> {
    let mut found: Vec<(f64, [f64; 4])> = Vec::new();
    for s in r.segments() {
        let (Some(a), Some(b)) = (s.start(), s.end()) else {
            continue;
        };
        if s.motion().is_none_or(|m| m.motion != Motion::Cut) || a.xyz.z() != b.xyz.z() {
            continue;
        }
        let z = a.xyz.z();
        let k = found.iter().position(|l| (l.0 - z).abs() < 1e-6);
        let k = k.unwrap_or_else(|| {
            found.push((z, [f64::MAX, f64::MAX, f64::MIN, f64::MIN]));
            found.len() - 1
        });
        let l = &mut found[k].1;
        for p in [a.xyz, b.xyz] {
            *l = [
                l[0].min(p.x()),
                l[1].min(p.y()),
                l[2].max(p.x()),
                l[3].max(p.y()),
            ];
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|l| l.1).collect()
}

/// The lengths of the pieces of cutting between other moves, longest first.
fn longest(r: &ToolpathResult) -> Vec<f64> {
    let mut out = vec![0.0];
    for s in r.segments() {
        if s.motion().is_some_and(|m| m.motion == Motion::Cut) {
            *out.last_mut().unwrap() += s.length();
        } else if out.last() != Some(&0.0) {
            out.push(0.0);
        }
    }
    out.sort_by(|a, b| b.total_cmp(a));
    out
}

#[test]
#[ignore = "takes many minutes: run with --release"]
fn every_toolpath_calculates_and_simulates_clean() {
    let _alone = alone();
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/guitar-body/guitar-body.fluut");
    let mut s = Session::open(&file, &[]).unwrap();
    let setups: Vec<(String, usize)> = s
        .project
        .setups
        .iter()
        .map(|x| (x.id.clone(), x.toolpaths.len()))
        .collect();
    let mut bad = Vec::new();
    let reports = s.calculate(&Targets::All);
    let rough = reports.iter().find(|r| r.toolpath == "t5").unwrap();
    let rough = rough.stats.as_ref().unwrap();
    // The faces it is for cover some 1 % of the stock (#241).
    if !(20e3..150e3).contains(&rough.cut_length) || rough.rapid_length > 4e3 {
        bad.push(format!(
            "t5: cut {} mm, rapid {} mm",
            rough.cut_length, rough.rapid_length
        ));
    }
    for r in &reports {
        let cut = r.stats.as_ref().map_or(0.0, |t| t.cut_length);
        println!("{} {:?}: cut {cut:.0} mm", r.toolpath, r.state);
        if !matches!(r.state, JobState::Done { .. }) || cut < 1.0 {
            bad.push(format!("{}: {:?}, cut {cut} mm", r.toolpath, r.state));
        }
        // The chambers are 43 mm deep and the flutes 22 mm: the shank only
        // touches their walls, which are cut at every level (#248).
        if matches!(&*r.toolpath, "t3" | "t4") {
            let walls = levels(&s.result(&r.toolpath).unwrap());
            println!("  {} levels, {:.3?}", walls.len(), walls[0]);
            let left = (r.diagnostics.iter()).any(|d| d.code == "cam.collision.trimmed");
            let same = |w: &[f64; 4]| (0..4).all(|i| (w[i] - walls[0][i]).abs() < 0.02);
            if left || walls.len() < 5 || !walls.iter().all(same) {
                bad.push(format!("{}: a step on the walls: {walls:?}", r.toolpath));
            }
        }
        // Long closed rings on the rounded edges, not thousands of pieces
        // over the box round them (#268).
        if r.toolpath == "t8" {
            let t = r.stats.as_ref().unwrap();
            println!("  rapid {:.0} mm", t.rapid_length);
            let long = longest(&s.result("t8").unwrap());
            println!("  {} pieces, the longest {:.0?}", long.len(), &long[..20]);
            if !(70e3..100e3).contains(&cut) || t.rapid_length > 20e3 || long[15] < 1000.0 {
                bad.push("t8: the rings are in pieces".into());
            }
        }
        // Warnings are expected: the contour goes down in a slot of its own
        // that is deeper than the flutes, for example.
        for d in &r.diagnostics {
            println!("  {}: {}", d.code, d.message);
            // A level that is left out is only a warning.
            if d.is_error() || d.code.ends_with(".section.open") {
                bad.push(format!("{}: {}: {}", r.toolpath, d.code, d.message));
            }
        }
    }
    let toolpaths: usize = setups.iter().map(|x| x.1).sum();
    assert!(toolpaths > 0 && reports.len() == toolpaths);
    for (id, _) in &setups {
        let r = s.simulate(id, &SimSettings::default(), &Quiet).unwrap();
        for d in &r.diagnostics {
            println!("{id}: {}: {}", d.code, d.message);
            // Calculation left out what goes in deeper than the flutes, and
            // touching a wall is no finding (#248).
            if d.code == "sim.flute_length" {
                bad.push(format!("{id}: {}: {}", d.code, d.message));
            }
            // Faces that are not checked, or findings that are not listed,
            // could hide something.
            let hides = matches!(&*d.code, "sim.face.unchecked" | "sim.findings.dropped");
            if hides || d.is_error() && d.code != "sim.rapid_in_stock" {
                bad.push(format!("{id}: {}: {}", d.code, d.message));
            }
        }
        for f in &r.sim.findings {
            if f.check == Check::RapidInStock {
                let clip = &r.sim.toolpaths[f.toolpath];
                let path = s.result(&clip.id).unwrap();
                let seg = path.segments().nth(f.segment).unwrap();
                let deep = clip.tool.tool.radius - from_axis(seg, [f.position.x, f.position.y]);
                println!(
                    "{id}: {}, segment {}: rapid {deep:.4} mm into the stock (#244 up to {GRAZE})",
                    clip.id, f.segment
                );
                if deep > GRAZE {
                    bad.push(format!(
                        "{id}: {}: a rapid {deep} mm into the stock at {:?}",
                        clip.id, f.position
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Cancels when the bar gets to `at` of its length, or at the time `by`.
struct CancelAt {
    at: f64,
    by: Option<Instant>,
    /// When it did, and when the bar last moved with the longest time that
    /// it stood still.
    since: Mutex<Option<Instant>>,
    moved: Mutex<(Instant, Duration)>,
}

impl CancelAt {
    fn new(at: f64, by: Option<Duration>) -> CancelAt {
        CancelAt {
            at,
            by: by.map(|d| Instant::now() + d),
            since: Mutex::new(None),
            moved: Mutex::new((Instant::now(), Duration::ZERO)),
        }
    }
}

impl fluut_cam::Monitor for CancelAt {
    fn cancelled(&self) -> bool {
        let mut since = self.since.lock().unwrap();
        if since.is_none() && self.by.is_some_and(|t| Instant::now() >= t) {
            *since = self.by;
        }
        since.is_some()
    }

    fn progress(&self, done: u64, total: u64) {
        let mut moved = self.moved.lock().unwrap();
        *moved = (Instant::now(), moved.1.max(moved.0.elapsed()));
        if done as f64 >= self.at * total as f64 {
            self.since.lock().unwrap().get_or_insert_with(Instant::now);
        }
    }
}

/// The contour of the rounded edges did not finish in 25 minutes, and a
/// cancel did nothing for most of them (#265). It cuts the rounded edges only,
/// each level in one or a few pieces, and stops within a second anywhere.
#[test]
#[ignore = "takes minutes: run with --release"]
fn the_contour_of_the_rounded_edges_ends_and_stops() {
    let _alone = alone();
    // On threads of its own, as every job of the window has them: a thread that
    // waits for a piece of this takes on work of the tests beside it, and is
    // not back before that is done.
    let pool = rayon::ThreadPoolBuilder::new().build().unwrap();
    // 165 m, when it cut the wall under the rounded edges too.
    pool.install(|| ends_and_stops("t7", &["t6", "t5", "t1", "t2", "t3", "t4"], 25e3..40e3));
}

/// The same for the scallop of these edges, which was 923 m long (#268).
#[test]
#[ignore = "takes minutes: run with --release"]
fn the_scallop_of_the_rounded_edges_ends_and_stops() {
    let _alone = alone();
    let pool = rayon::ThreadPoolBuilder::new().build().unwrap();
    let before = ["t6", "t5", "t1", "t2", "t3", "t4", "t7"];
    pool.install(|| ends_and_stops("t8", &before, 70e3..100e3));
}

/// Cancels the toolpath `id` in many places, then lets it end; those `before`
/// it are calculated for the stock they leave. Its length is in `cut`.
fn ends_and_stops(id: &str, before: &[&str], cut: std::ops::Range<f64>) {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/guitar-body/guitar-body.fluut");
    let mut s = Session::open(&file, &[]).unwrap();
    // Not again each time.
    let list = before.iter().map(|t| t.to_string()).collect();
    let r = s.calculate(&Targets::Toolpaths(list));
    let done = |r: &JobReport| matches!(r.state, JobState::Done { .. });
    assert!(r.len() == before.len() && r.iter().all(done));
    let only = Targets::Toolpaths(vec![id.into()]);
    let mut bad = Vec::new();
    // The first seconds go on the stock, with the bar at its start.
    let early = [100, 500, 1000, 2000, 3000, 4000].map(|t| (2.0, Some(Duration::from_millis(t))));
    let on_the_bar = (1..10).map(|n| (f64::from(n) / 10.0, None));
    for (at, by) in early.into_iter().chain(on_the_bar).chain([(0.95, None)]) {
        let m = CancelAt::new(at, by);
        let began = Instant::now();
        let r = s.calculate_monitored(&only, &m);
        let late = m.since.lock().unwrap().unwrap().elapsed();
        println!(
            "cancelled at {:.2}, after {:?}: stopped after {late:?}",
            m.at,
            began.elapsed()
        );
        let last = &r[r.len() - 1];
        let stopped = last.toolpath == id && matches!(last.state, JobState::Cancelled);
        if !stopped || late > Duration::from_secs(1) {
            bad.push(format!("{}: {:?} after {late:?}", m.at, last.state));
        }
    }
    let m = CancelAt::new(2.0, None);
    let began = Instant::now();
    let r = s.calculate_monitored(&only, &m);
    let took = began.elapsed();
    let still = m.moved.lock().unwrap().1;
    let stats = r[r.len() - 1].stats.as_ref().unwrap();
    println!(
        "{took:?}, the bar stood still for {still:?}, cut {:.0} mm, rapid {:.0} mm",
        stats.cut_length, stats.rapid_length
    );
    assert!(cut.contains(&stats.cut_length));
    assert!(took < Duration::from_secs(300), "{took:?}");
    assert!(still < Duration::from_secs(20), "{still:?}");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The 3D pocket without a limit to faces clears round the whole body, in
/// many rooms and round many islands: 5.3 km of cuts at the stepover of 0.6 mm that the
/// ball took then, 2 km at its roughing stepover (#246). Ring after ring over all of them
/// took 1718 m of rapid moves in 8285 links; one room after the other takes
/// 50 m (#245).
#[test]
#[ignore = "takes minutes: run with --release"]
fn the_whole_body_is_roughed_one_place_after_the_other() {
    let _alone = alone();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/guitar-body");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("guitar_whole_body");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(from.join("guitar-body.step"), dir.join("guitar-body.step")).unwrap();
    let text = std::fs::read_to_string(from.join("guitar-body.fluut")).unwrap();
    let (before, after) = text.split_once("    drive_faces = ").unwrap();
    let (faces, after) = after.split_once('\n').unwrap();
    assert!(before.ends_with("\"fluut/starter#ball-6\"\n\n    [setup.toolpath.geometry]\n"));
    assert!(faces.contains("f-12019.67"));
    let file = dir.join("guitar-body.fluut");
    std::fs::write(
        &file,
        format!("{before}    drive_faces = [{{ body = \"b-12019\" }}]\n{after}"),
    )
    .unwrap();
    let mut s = Session::open(&file, &[]).unwrap();
    let r = s.calculate(&Targets::Toolpaths(vec!["t5".into()]));
    // The face before it is calculated too, for the stock it leaves.
    let r = r.iter().find(|r| r.toolpath == "t5").unwrap();
    let stats = r.stats.as_ref().unwrap();
    println!(
        "cut {:.0} mm, rapid {:.0} mm",
        stats.cut_length, stats.rapid_length
    );
    assert!(stats.cut_length > 1.8e6, "{} mm", stats.cut_length);
    assert!(stats.rapid_length < 60e3, "{} mm", stats.rapid_length);
}

/// The project with only the toolpaths `toolpaths`, written in `name`.
fn only(name: &str, toolpaths: &str) -> Session {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/guitar-body");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(from.join("guitar-body.step"), dir.join("guitar-body.step")).unwrap();
    let text = std::fs::read_to_string(from.join("guitar-body.fluut")).unwrap();
    let (before, _) = text.split_once("  [[setup.toolpath]]\n").unwrap();
    let file = dir.join("guitar-body.fluut");
    std::fs::write(&file, format!("{before}{toolpaths}")).unwrap();
    Session::open(&file, &[]).unwrap()
}

/// What stands over the height `z` after a simulation: how many square
/// millimetres of the floor there the tool of radius `r` can reach, and the
/// same for the lower ground in the rectangle `channel`.
fn stands(sim: &fluut_core::fluut_sim::Simulation, z: f64, r: f64, channel: [f64; 4]) -> [f64; 2] {
    let (d, part) = (sim.stock_final(), sim.part.as_ref().unwrap());
    let grid = &d.grids[2];
    let (nu, nv) = (grid.nu as i64, grid.nv as i64);
    let top = |i: i64, j: i64| f64::from(part.top[(j * nu + i) as usize]);
    let stock = |i: i64, j: i64| {
        let ray = grid.ray(i as usize, j as usize).last();
        ray.map_or(f64::MIN, |s| d.origin.z + f64::from(s.hi))
    };
    let round = |r: f64| -> Vec<(i64, i64)> {
        let n = (r / d.res).ceil() as i64;
        let all = (-n..=n).flat_map(|i| (-n..=n).map(move |j| (i, j)));
        all.filter(|(i, j)| ((i * i + j * j) as f64) * d.res * d.res <= r * r)
            .collect()
    };
    let on = |(i, j): (i64, i64)| (0..nu).contains(&i) && (0..nv).contains(&j);
    // The tool keeps a ray's width off what is higher, and cuts as much less.
    let (wide, narrow) = (round(r + d.res), round(r - d.res));
    let free = |i: i64, j: i64| {
        let mut all = wide.iter().map(|(a, b)| (i + a, j + b)).filter(|p| on(*p));
        all.all(|(a, b)| top(a, b).is_nan() || top(a, b) < z + 0.02)
    };
    let mut out = [0.0; 2];
    for (i, j) in (0..nu).flat_map(|i| (0..nv).map(move |j| (i, j))) {
        let (p, s) = (top(i, j), stock(i, j));
        if p.is_nan() || p > z + 0.02 || s <= z + 0.02 {
            continue;
        }
        let floor = p > z - 0.02;
        let (x, y) = (d.origin.x + i as f64 * d.res, d.origin.y + j as f64 * d.res);
        let inside = |[x0, y0, x1, y1]: [f64; 4]| x > x0 && x < x1 && y > y0 && y < y1;
        if !floor && !inside(channel) {
            continue;
        }
        if narrow
            .iter()
            .any(|(a, b)| on((i + a, j + b)) && free(i + a, j + b))
        {
            out[usize::from(!floor)] += d.res * d.res;
        }
    }
    out
}

/// The flat floor with a round channel that runs out into it (#238): the tool
/// goes past the edge at the channel and leaves nothing of the floor that it
/// can reach. Over the channel it leaves a rib with the floor alone, and
/// nothing with the faces of the channel.
#[test]
#[ignore = "takes minutes: run with --release"]
fn a_floor_with_a_channel_is_cut_clean() {
    let _alone = alone();
    const FLOOR: &str = "{ face = \"f-12019.67\" }";
    const CHANNEL: &str = ", { face = \"f-12019.26\" }, { face = \"f-12019.27\" }";
    const NECK: &str = "{ face = \"f-12019.93\" }";
    let mut bad = Vec::new();
    for (k, (kind, faces, more)) in [
        ("pocket_2d", FLOOR.to_owned(), ""),
        ("pocket_2d", FLOOR.to_owned(), "open_edges = false"),
        ("pocket_2d", format!("{FLOOR}{CHANNEL}"), ""),
        ("optimised_load_2d", FLOOR.to_owned(), ""),
        ("optimised_load_2d", format!("{FLOOR}{CHANNEL}"), ""),
        ("pocket_2d", NECK.to_owned(), ""),
    ]
    .into_iter()
    .enumerate()
    {
        let what = format!("{kind} [{faces}] {more}");
        let mut s = only(
            &format!("guitar_channel_{k}"),
            &format!(
                "  [[setup.toolpath]]\n  id   = \"t1\"\n  name = \"Pocket\"\n  type = \"{kind}\"\n  \
                 tool = \"fluut/starter#flat-6\"\n\n    [setup.toolpath.geometry]\n    \
                 drive_faces = [{faces}]\n    {more}\n"
            ),
        );
        let began = Instant::now();
        let r = s.calculate(&Targets::All);
        println!("{what}: {:?} in {:?}", r[0].state, began.elapsed());
        for d in &r[0].diagnostics {
            println!("  {}: {} {:?}", d.code, d.message, d.marks.faces);
        }
        if !matches!(r[0].state, JobState::Done { .. }) {
            bad.push(format!("{what}: {:?}", r[0].state));
            continue;
        }
        let rib = (r[0].diagnostics.iter()).find(|d| d.code == "cam.geometry.rib_left");
        let low = (s.result("t1").unwrap().segments())
            .filter_map(|s| s.end())
            .fold(f64::MAX, |z, p| z.min(p.xyz.z()));
        let sim = s.simulate("s1", &SimSettings::default(), &Quiet).unwrap();
        for f in &sim.sim.findings {
            bad.push(format!(
                "{what}: {:?} {} at {:?}",
                f.check, f.depth, f.position
            ));
        }
        let [floor, channel] = stands(&sim.sim, low, 3.0, [190.0, 145.0, 217.0, 193.0]);
        println!(
            "  lowest Z {low:.3}, {floor:.1} mm2 of the floor and {channel:.1} of the channel stand"
        );
        let named = rib.map(|d| d.marks.faces.join(" "));
        let want = (kind == "pocket_2d" && more.is_empty() && faces == FLOOR)
            .then(|| "f-12019.26 f-12019.27".to_owned());
        if kind == "pocket_2d" && named != want {
            bad.push(format!("{what}: a rib over {named:?}, not {want:?}"));
        }
        // With closed edges a strip stays beside the channel, 54 mm2 of it.
        // Between the channel and the wall 2D optimised load has no room to
        // turn for all of it.
        let most = match (kind, faces == FLOOR) {
            _ if !more.is_empty() => 60.0,
            ("optimised_load_2d", true) => 45.0,
            _ => 1.0,
        };
        if floor > most || (!more.is_empty() && floor < 50.0) {
            bad.push(format!("{what}: {floor} mm2 of the floor is left"));
        }
        if faces.contains(CHANNEL) && channel > 1.0 {
            bad.push(format!("{what}: {channel} mm2 of the channel is left"));
        }
        let z = if faces == NECK { -21.0 } else { -20.0 };
        if (low - z).abs() > 1e-3 {
            bad.push(format!("{what}: the lowest cut is at Z {low}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
