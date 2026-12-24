// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fixtures over a whole program (#158): what each arrangement says,
//! and the way of the tool in the posted program.

use super::*;
use crate::{JobReport, JobState, PostOptions, SimSettings, Targets};
use fluut_geom::{Aabb3, Point3};
use fluut_model::Severity;
use fluut_sim::Stock;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let to = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

/// The sample project `name`, its text changed by `edit`, calculated.
fn project(name: &str, edit: impl Fn(String) -> String) -> (Session, Vec<JobReport>) {
    project_on(false, name, edit)
}

/// As [`project`], on its own machine, which is `homed` or not (#172).
fn project_on(
    homed: bool,
    name: &str,
    edit: impl Fn(String) -> String,
) -> (Session, Vec<JobReport>) {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(name);
    static COPIES: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "fluut-table-{}-{}-{name}",
        std::process::id(),
        COPIES.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&src, &dir);
    let file = dir.join(format!("{name}.fluut"));
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, edit(text)).unwrap();
    if homed {
        for m in std::fs::read_dir(dir.join("machines")).unwrap().flatten() {
            let text = std::fs::read_to_string(m.path()).unwrap();
            let text = text.replacen("[spindle]", "homed = true\n[spindle]", 1);
            std::fs::write(m.path(), text).unwrap();
        }
    }
    let mut s = Session::open(&file, &[]).unwrap();
    let reports = s.calculate(&Targets::All);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.state, JobState::Done { .. })),
        "{reports:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    (s, reports)
}

/// A manual NC item `id` of the kind `stop`.
fn stop(id: &str) -> String {
    format!(
        "\n  [[setup.toolpath]]\n  id   = \"{id}\"\n  name = \"Stop\"\n  type = \"manual_nc\"\n\n    \
         [setup.toolpath.passes]\n    kind = \"stop\"\n\n"
    )
}

/// How `flipside` is changed: the fixtures of its two Setups (the second
/// takes over those of the first when it has none of its own) and the stops
/// at the end of the first and at the start of the second.
#[derive(Clone, Copy, Default)]
struct Flip<'a> {
    first: &'a str,
    second: Option<&'a str>,
    end: bool,
    start: bool,
}

impl Flip<'_> {
    fn open(self) -> (Session, Vec<JobReport>) {
        project("flipside", |t| {
            let (one, two) = t.split_at(t.find("[[setup]]\nid          = \"s2\"").unwrap());
            let mut one = one.replacen(
                "index_angle",
                &format!("fixtures = [{}]\nindex_angle", self.first),
                1,
            );
            if self.end {
                one += &stop("m1");
            }
            let mut two = two.to_owned();
            if let Some(f) = self.second {
                two = two.replacen("index_angle", &format!("fixtures = [{f}]\nindex_angle"), 1);
            }
            if self.start {
                let at = two.find("  [[setup.toolpath]]").unwrap();
                two.insert_str(at, &stop("m2"));
            }
            one + &two
        })
    }

    /// The findings of the calculation, of the simulation of both Setups
    /// and of the post, each as `setup code severity` or `toolpath code
    /// severity`, those about the table's fixtures only.
    fn found(self) -> [Vec<String>; 3] {
        let (mut s, reports) = self.open();
        [
            table_codes(&of_reports(&reports)),
            table_codes(&simulated(&mut s, &["s1", "s2"])),
            table_codes(&posted(&mut s, "shop/linuxcnc-4x").1),
        ]
    }
}

fn of_reports(r: &[JobReport]) -> Vec<Diagnostic> {
    r.iter().flat_map(|r| r.diagnostics.clone()).collect()
}

fn simulated(s: &mut Session, setups: &[&str]) -> Vec<Diagnostic> {
    let st = SimSettings {
        error: 0.25,
        ..Default::default()
    };
    let mut out = Vec::new();
    for id in setups {
        let r = s.simulate(id, &st, &fluut_sim::Quiet).unwrap();
        out.extend(r.diagnostics.iter().cloned());
    }
    out
}

/// The posted program, unless errors stop it, and the messages.
fn posted(s: &mut Session, post: &str) -> (Option<String>, Vec<Diagnostic>) {
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-01-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    match s.post(post, &store, &opts) {
        Ok((out, reports)) => (Some(out.files.concat()), of_reports(&reports)),
        Err(e) => (None, e),
    }
}

fn table_codes(d: &[Diagnostic]) -> Vec<String> {
    d.iter()
        .filter(|d| d.code.starts_with("setup.fixtures."))
        .map(|d| {
            let how = if d.severity == Severity::Error {
                "error"
            } else {
                "warning"
            };
            let code = d.code.trim_start_matches("setup.fixtures.");
            format!("{} {code} {how}", d.toolpath.as_deref().unwrap_or("-"))
        })
        .collect()
}

/// A block of wood under the stock (its underside is at Z -8 in the first
/// Setup), which the stock's corners sweep.
const UNDER: &str = "{ kind = \"clamp\", min = [20, -10, -20], max = [40, 10, -8], turns = false }";
/// A vise that is closed on the stock's sides.
const VISE: &str = "{ kind = \"vise\", opens = \"Y\", width = 50, height = 25, thickness = 10, \
                    depth = 10, turns = false }";
/// A post near the stock that touches nothing until the stock turns.
const NEAR: &str = "{ kind = \"clamp\", min = [20, -5, -28], max = [40, 5, -20], turns = false }";
/// One that nothing reaches.
const FAR: &str = "{ kind = \"clamp\", min = [20, 32, -28], max = [40, 50, 5], turns = false }";

const NONE: [&[&str]; 3] = [&[], &[], &[]];

#[test]
fn a_vise_at_a_fixed_angle_is_silent_and_one_that_the_stock_turns_in_is_not() {
    // In one program the block turns over between the jaws: nobody opens
    // them. Every step of the way says so, and the post stops.
    let both = |held| Flip {
        first: held,
        ..Default::default()
    };
    let [calc, sim, post] = both(UNDER).found();
    assert_eq!(calc, ["t3 turn warning"]);
    assert_eq!(sim, ["t3 turn warning"]);
    assert_eq!(post, ["t3 turn error"]);
    // The stock is not symmetrical: the vise holds it 1 mm lower then.
    let [calc, sim, post] = both(VISE).found();
    assert_eq!(calc, ["t3 change warning", "t3 turn warning"]);
    assert_eq!(sim, ["t3 turn warning"]);
    assert_eq!(post, ["t3 turn error"]);
    for held in [VISE, UNDER] {
        // With a stop to open the vise and one to close it all is well.
        let all = both(held);
        let stops = Flip {
            end: true,
            start: true,
            ..all
        };
        assert_eq!(stops.found(), NONE, "{held}");
        // One of the two is not enough.
        for one in [Flip { end: true, ..all }, Flip { start: true, ..all }] {
            let [calc, _, post] = one.found();
            assert_eq!(calc, ["t3 turn warning"], "{held}");
            assert_eq!(post, ["t3 turn error"], "{held}");
        }
    }
}

#[test]
fn a_fixture_that_holds_nothing_is_an_error_in_the_simulation_too() {
    let near = Flip {
        first: NEAR,
        ..Default::default()
    };
    let [calc, sim, post] = near.found();
    // The first Setup turns from an angle nobody knows.
    assert_eq!(calc, ["t1 turn warning", "t3 turn warning"]);
    assert_eq!(sim, ["t1 turn warning", "t3 turn error"]);
    assert_eq!(post, ["t3 turn error"]);
    let far = Flip {
        first: FAR,
        ..Default::default()
    };
    assert_eq!(far.found(), NONE);
}

#[test]
fn a_fixture_of_the_second_setup_is_there_during_its_turn() {
    // It is put on after the turn: only with a stop at the Setup's start.
    let new = Flip {
        first: "",
        second: Some(UNDER),
        ..Default::default()
    };
    let [calc, _, post] = new.found();
    assert_eq!(calc, ["t3 change warning", "t3 turn warning"]);
    assert_eq!(post, ["t3 turn error"]);
    assert_eq!(Flip { start: true, ..new }.found(), NONE);
    // One of the first Setup alone goes at a stop at its end.
    let old = Flip {
        first: UNDER,
        second: Some(""),
        ..Default::default()
    };
    let [calc, _, post] = old.found();
    assert!(calc.contains(&"t3 turn warning".to_owned()), "{calc:?}");
    assert!(post.contains(&"t3 turn error".to_owned()), "{post:?}");
    assert_eq!(Flip { end: true, ..old }.found(), NONE);
}

#[test]
fn the_message_names_the_place_the_angle_and_what_to_do() {
    let (_, r) = Flip {
        first: VISE,
        ..Default::default()
    }
    .open();
    let d = of_reports(&r);
    let d = d.iter().find(|d| d.code == "setup.fixtures.turn").unwrap();
    for part in [
        "the vise on the table",
        "the stock meets it at A 0.0",
        "from A 0 to A 180",
        "at the end of the Setup before, and one after it",
    ] {
        assert!(d.message.contains(part), "{part}: {}", d.message);
    }
}

/// A round bar turns in jaws that touch it and not in one that reaches into
/// it, by the moves of a rotary Setup.
#[test]
fn a_rotary_setup_is_checked_over_all_of_its_moves() {
    let run = |fixtures: &str| {
        let (mut s, r) = project("shaft", |t| {
            t.replacen(
                "clearance   =",
                &format!("fixtures = [{fixtures}]\nclearance   ="),
                1,
            )
        });
        [
            table_codes(&of_reports(&r)),
            table_codes(&simulated(&mut s, &["s1"])),
            table_codes(&posted(&mut s, "shop/linuxcnc-4x").1),
        ]
    };
    let steady = |z: f64| {
        format!("{{ kind = \"clamp\", min = [30, -10, -40], max = [40, 10, {z}], turns = false }}")
    };
    assert_eq!(run(&steady(-17.0)), NONE);
    let [calc, sim, post] = run(&steady(-16.5));
    assert_eq!(calc, ["t1 turn warning"]);
    assert_eq!(sim, ["t1 turn error"]);
    assert_eq!(post, ["t1 turn error"]);
    // A chuck against a still fixture beside it.
    let chuck = "{ kind = \"chuck\", diameter = 80, length = 20 }";
    let beside = "{ kind = \"clamp\", min = [-15, 35, -10], max = [-5, 45, 0], turns = false }";
    let [_, sim, _] = run(&format!("{chuck}, {beside}"));
    assert_eq!(sim, ["t1 turn error"]);
}

/// Two 3-axis Setups on the part of `holes`, each with its fixtures: the
/// second drills what the first bored round. `between` is what the first
/// Setup ends with, `more` goes into the second.
fn two_flat(first: &str, second: &str, between: &str, more: &str) -> (Session, Vec<JobReport>) {
    two_flat_on(false, first, second, between, more)
}

/// As [`two_flat`], on a machine that is `homed` or not.
fn two_flat_on(
    homed: bool,
    first: &str,
    second: &str,
    between: &str,
    more: &str,
) -> (Session, Vec<JobReport>) {
    project_on(homed, "holes", |t| {
        let drill = t.find("  [[setup.toolpath]]\n  id   = \"t2\"").unwrap();
        let kind = "kind     = \"three_axis\"\n";
        assert!(t.contains(kind));
        let one = t[..drill].replacen(kind, &format!("{kind}fixtures = [{first}]\n"), 1);
        format!(
            "{one}{between}[[setup]]\nid = \"s2\"\nname = \"Second\"\nbased_on = \"s1\"\n\
             fixtures = [{second}]\n{more}\n{}",
            &t[drill..]
        )
    })
}

/// The rapids of `program` from the last move of the first Setup to the
/// first cut of the second, read from its text alone: the ends of each, in
/// work coordinates, and the radius of the tool, of `radii` the first for T1
/// and the second for any other. A move in machine coordinates goes to Z `TOP`.
fn between_setups(program: &str, second: &str, radii: [f64; 2]) -> Vec<Way> {
    const TOP: f64 = 500.0;
    let mut at = [f64::NAN; 3];
    let mut out = Vec::new();
    let mut inside = false;
    let (mut mode, mut radius) = (0, f64::NAN);
    for line in program.lines() {
        if line.starts_with('(') {
            inside |= line == format!("({second})");
            continue;
        }
        let mut to = at;
        let machine = line.contains("G53");
        let (mut cycle, mut moves) = (false, false);
        for w in line.split_whitespace() {
            let (letter, rest) = w.split_at(1);
            let Ok(v) = rest.parse::<f64>() else { continue };
            match letter {
                "G" if v < 4.0 => mode = v as i32,
                "T" => radius = radii[usize::from(v != 1.0)],
                "G" if (81.0..90.0).contains(&v) => cycle = true,
                "X" => (to[0], moves) = (v, true),
                "Y" => (to[1], moves) = (v, true),
                "Z" if machine => (to[2], moves) = (TOP, true),
                "Z" => (to[2], moves) = (v, true),
                _ => {}
            }
        }
        if cycle {
            // It ends where it began in Z.
            to[2] = at[2];
        }
        if inside && moves {
            out.push((at, to, radius));
            if mode != 0 || cycle {
                return out;
            }
        }
        at = to;
    }
    panic!("no cut after ({second}):\n{program}");
}

/// Whether a tool of `radius` that goes from `a` to `b` is in the box at
/// any of many places on the way.
fn meets_box(a: [f64; 3], b: [f64; 3], radius: f64, min: [f64; 3], max: [f64; 3]) -> bool {
    let long = (0..3).map(|i| (b[i] - a[i]).abs()).fold(0.0, f64::max);
    let n = (long / 0.05).ceil() as usize + 1;
    (0..=n).any(|k| {
        let p: [f64; 3] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k as f64 / n as f64);
        let d = |i: usize| (min[i] - p[i]).max(p[i] - max[i]).max(0.0);
        p[2] < max[2] - 1e-6 && libm::hypot(d(0), d(1)) < radius - 1e-6
    })
}

fn rnd(seed: &mut u64, lo: f64, hi: f64) -> f64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    let v = lo + (hi - lo) * ((*seed >> 33) as f64 / (1u64 << 31) as f64);
    (v * 1000.0).round() / 1000.0
}

type AB = ([f64; 3], [f64; 3]);
type Way = ([f64; 3], [f64; 3], f64);

fn clamps(boxes: &[AB]) -> String {
    let one = |(a, b): &AB| format!("{{ kind = \"clamp\", min = {a:?}, max = {b:?} }}");
    boxes.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// `n` random clamps with X and Y corners from `lo` to `hi`, their tops from
/// `top.0` to `top.1`.
fn some(seed: &mut u64, n: usize, lo: [f64; 2], hi: [f64; 2], top: (f64, f64)) -> Vec<AB> {
    (0..n)
        .map(|_| {
            let c = [rnd(seed, lo[0], hi[0]), rnd(seed, lo[1], hi[1])];
            let d = [rnd(seed, 3.0, 25.0), rnd(seed, 3.0, 25.0)];
            let t = rnd(seed, top.0, top.1);
            ([c[0], c[1], -40.0], [c[0] + d[0], c[1] + d[1], t])
        })
        .collect()
}

/// How many of the clamps `ways` meets, after a check that it only meets
/// those that the tool ends the first Setup in or starts the second in. No
/// way there is clear of these, and there is a message about each.
fn only_where_told(ways: &[Way], first: &[AB], second: &[AB], codes: &[String], id: &str) -> u32 {
    let mut told = 0;
    for (i, (min, max)) in first.iter().chain(second).enumerate() {
        let under = |p: [f64; 3], r: f64| {
            let up = [p[0], p[1], p[2] + 1e-3];
            meets_box(p, up, r, *min, *max)
        };
        let (from, to) = (ways[0], ways[ways.len() - 1]);
        if under(from.0, from.2) || under(to.0, to.2) {
            let what = if i < first.len() { "left" } else { "change" };
            let code = format!("{id} {what} warning");
            assert!(codes.contains(&code), "{i}: {codes:?}");
            told += 1;
        } else {
            let met = ways
                .iter()
                .find(|(a, b, r)| meets_box(*a, *b, *r, *min, *max));
            assert_eq!(met, None, "{min:?} {max:?}\n{ways:?}");
        }
    }
    told
}

#[test]
fn the_way_to_the_next_setup_goes_over_the_fixtures_of_both() {
    // Without fixtures the way is straight and low.
    let (mut s, _) = two_flat("", "", "", "");
    let plain = posted(&mut s, "fluut/linuxcnc").0.unwrap();
    let plain = between_setups(&plain, "Second", [6.0, 2.5]);
    let mut seed = 158;
    let (mut in_the_way, mut told) = (0, 0);
    for case in 0..40 {
        let mut some = |n| some(&mut seed, n, [-30.0, -30.0], [90.0, 60.0], (-5.0, 60.0));
        let (first, second) = (some(2), some(1 + case % 2));
        let (mut s, _) = two_flat(&clamps(&first), &clamps(&second), "", "");
        let (program, messages) = posted(&mut s, "fluut/linuxcnc");
        let program = program.unwrap_or_else(|| panic!("{case}: {messages:?}"));
        let ways = between_setups(&program, "Second", [6.0, 2.5]);
        told += only_where_told(&ways, &first, &second, &table_codes(&messages), "t2");
        in_the_way += first
            .iter()
            .chain(&second)
            .filter(|(min, max)| {
                plain
                    .iter()
                    .any(|(a, b, r)| meets_box(*a, *b, *r, *min, *max))
            })
            .count();
    }
    assert!(in_the_way >= 15 && told >= 1, "{in_the_way} {told}");
}

/// The same from one indexed Setup to the next, with stops to change the
/// fixtures by hand.
#[test]
fn the_way_past_a_turn_goes_over_the_fixtures_of_both() {
    let mut seed = 21;
    let mut high = 0;
    for _ in 0..12 {
        let mut some = |n| some(&mut seed, n, [-20.0, -60.0], [90.0, 40.0], (-20.0, 70.0));
        let (first, second) = (some(2), some(2));
        let still = |b: &[AB]| clamps(b).replace(" }", ", turns = false }");
        let (one, two) = (still(&first), still(&second));
        let (mut s, _) = Flip {
            first: &one,
            second: Some(&two),
            end: true,
            start: true,
        }
        .open();
        let (program, messages) = posted(&mut s, "shop/linuxcnc-4x");
        let program = program.unwrap_or_else(|| panic!("{messages:?}"));
        let ways = between_setups(&program, "Bottom", [3.0, 3.0]);
        // The operator puts the clamps on where the tool is not.
        let free = |b: &&AB| {
            let (from, to) = (ways[0].0, ways[ways.len() - 1].0);
            [from, to].iter().all(|p| {
                let up = [p[0], p[1], p[2] + 1e-3];
                !meets_box(*p, up, 3.0, b.0, b.1)
            })
        };
        let free = |b: &[AB]| b.iter().filter(free).copied().collect::<Vec<_>>();
        only_where_told(&ways, &free(&first), &free(&second), &[], "t3");
        high += u32::from(first.iter().chain(&second).any(|b| b.1[2] > 20.0));
    }
    assert!(high >= 6, "{high}");
}

/// With another work offset no height of the one Setup is known in the
/// other: the tool goes to the top of the machine's travel, across, down.
/// So it does where no Setup has fixtures (#195).
#[test]
fn another_work_offset_is_reached_from_the_top_of_the_machine() {
    let post = "[{ kind = \"clamp\", min = [20, 10, -5], max = [30, 40, 30] }]";
    let post = &post[1..post.len() - 1];
    let g55 = "work_offset = \"G55\"\n";
    // From the end of the first Setup on: the moves with their work offset.
    let way = |homed, first: &str| -> (Vec<String>, String) {
        let (mut s, _) = two_flat_on(homed, first, "", "", g55);
        let program = posted(&mut s, "fluut/linuxcnc").0.unwrap();
        let lines: Vec<&str> = program.lines().collect();
        let at = lines.iter().position(|l| *l == "G55").unwrap();
        let way = lines[at - 2..]
            .iter()
            .filter(|l| l.starts_with("G0") || l.contains("G53") || **l == "G55")
            .take(5)
            .map(|l| (*l).to_owned())
            .collect();
        (way, program)
    };
    let (rapids, program) = way(true, post);
    assert_eq!(
        rapids,
        ["G53 G0 Z0", "G55", "G53 G0 Z0", "G0 X15 Y15", "G0 Z10"],
        "{program}"
    );
    // Not homed (#172): the highest safe Z of the program, above the clamp,
    // before the offset changes, and again after the tool change.
    let (rapids, program) = way(false, post);
    assert_eq!(
        rapids[..4],
        ["G0 Z31", "G55", "G0 Z31", "G0 X15 Y15"],
        "{program}"
    );
    assert!(!program.contains("G53"), "{program}");
    // The same with no fixtures (#195): what lies between is not known.
    let (rapids, program) = way(true, "");
    assert_eq!(
        rapids,
        ["G53 G0 Z0", "G55", "G53 G0 Z0", "G0 X15 Y15", "G0 Z10"],
        "{program}"
    );
    let (rapids, program) = way(false, "");
    assert_eq!(
        rapids[..4],
        ["G0 Z10", "G55", "G0 Z10", "G0 X15 Y15"],
        "{program}"
    );
}

#[test]
fn a_change_of_fixtures_without_a_stop_is_told() {
    let clamp = |x: f64| {
        format!(
            "{{ kind = \"clamp\", min = [{x}, -30, -5], max = [{}, -10, 5] }}",
            x + 9.0
        )
    };
    let (a, b) = (clamp(0.0), clamp(30.0));
    let codes = |r: &[JobReport]| table_codes(&of_reports(r));
    let (mut s, r) = two_flat(&a, &b, "", "");
    assert_eq!(codes(&r), ["t2 change warning"]);
    assert_eq!(
        table_codes(&posted(&mut s, "fluut/linuxcnc").1),
        ["t2 change warning"]
    );
    assert_eq!(table_codes(&simulated(&mut s, &["s2"])), [""; 0]);
    // The same fixtures, or a stop to change them.
    assert_eq!(codes(&two_flat(&a, &a, "", "").1), [""; 0]);
    assert_eq!(codes(&two_flat(&a, &b, &stop("m1"), "").1), [""; 0]);
    // An optional stop may be off.
    let maybe = stop("m1").replace("\"stop\"", "\"optional_stop\"");
    assert_eq!(
        codes(&two_flat(&a, &b, &maybe, "").1),
        ["t2 change warning"]
    );
}

/// What an earlier toolpath has cut away is not sure to be met.
#[test]
fn material_that_may_be_gone_is_no_sure_hit() {
    let (s, _) = Flip {
        first: FAR,
        ..Default::default()
    }
    .open();
    let t = s.table(&|_| true).unwrap();
    let second = t.stages[1].as_ref().unwrap();
    // The first pocket goes from X 15 to 40, Y -12 to 12, down to Z 2.
    assert!(!t.uncut(second, &[0], (20.0, 35.0), (0.0, 8.9)));
    assert!(t.uncut(second, &[0], (20.0, 35.0), (0.0, 1.0)));
    assert!(t.uncut(second, &[0], (20.0, 35.0), (25.0, 8.9)));
    assert!(t.uncut(second, &[0], (10.0, 35.0), (0.0, 8.9)));
}

/// The stock of the simulation meets what a bar of its size meets.
#[test]
fn the_simulated_stock_is_met_where_it_is() {
    let b = Aabb3 {
        min: Point3::new(0.0, -20.0, -10.0),
        max: Point3::new(50.0, 20.0, 10.0),
    };
    let d = TriDexel::new(
        &Stock::Box {
            min: b.min,
            max: b.max,
        },
        0.5,
    );
    let bar = Turning::bar(&b);
    let still: Still = [(10.0, 30.0), (-5.0, 5.0), (-30.0, -15.0)];
    let turn = [((0.0, 180.0), true)];
    let want = bar.meets(&still, turn[0].0).unwrap();
    let got = material(&d, &still, &turn, 0.0, 0.0).unwrap();
    assert!(got.a >= want.a - 1e-6 && got.a < 180.0, "{want:?} {got:?}");
    // As it lies at 90 degrees, a turn on from there is a turn from 0.
    let on = [((90.0, 270.0), true)];
    let later = material(&d, &still, &on, 90.0, 0.0).unwrap();
    assert!((later.a - got.a - 90.0).abs() < 1e-6, "{later:?}");
    let low: Still = [(10.0, 30.0), (-5.0, 5.0), (-30.0, -22.5)];
    assert_eq!(material(&d, &low, &turn, 0.0, 0.25), None);
    let beside: Still = [(50.0, 60.0), still[1], still[2]];
    assert_eq!(material(&d, &beside, &turn, 0.0, 0.0), None);
}

#[test]
fn a_toolpath_that_runs_into_a_fixture_left_on_the_table_is_told() {
    // The clamp stands on the hole at (15, 15), beside the bore.
    let clamp = "{ kind = \"clamp\", min = [10, 10, -5], max = [20, 20, 5] }";
    let (mut s, r) = two_flat(clamp, "", "", "");
    let d = of_reports(&r);
    assert!(
        table_codes(&d).contains(&"t2 left warning".to_owned()),
        "{d:?}"
    );
    let left = d.iter().find(|d| d.code == "setup.fixtures.left").unwrap();
    assert!(left.message.contains("a fixture of Setup `s1`"), "{left:?}");
    assert_eq!(
        table_codes(&simulated(&mut s, &["s2"])),
        ["t2 left warning"]
    );
    let (_, r) = two_flat(clamp, "", &stop("m1"), "");
    assert_eq!(table_codes(&of_reports(&r)), [""; 0]);
}

/// A simulation is out of date when a fixture of a Setup before changes.
#[test]
fn a_simulation_follows_the_fixtures_of_the_setups_before() {
    let clamp = "{ kind = \"clamp\", min = [10, 10, -5], max = [20, 20, 5] }";
    let (mut s, _) = two_flat(clamp, "", "", "");
    let st = SimSettings {
        error: 0.25,
        ..Default::default()
    };
    s.simulate("s2", &st, &fluut_sim::Quiet).unwrap();
    assert!(s.simulation("s2", &st).is_some());
    Arc::make_mut(&mut s.project.setups[0]).fixtures = Some(Vec::new());
    assert!(s.simulation("s2", &st).is_none());
}

#[test]
fn an_axis_turns_the_short_way_only_where_it_takes_the_nearest_angle() {
    assert_eq!(turns(0.0, 270.0, false), [((0.0, 270.0), true)]);
    assert_eq!(turns(0.0, 270.0, true), [((0.0, -90.0), true)]);
    assert_eq!(turns(7200.0, 0.0, true), []);
    assert_eq!(turns(7200.0, 0.0, false), [((7200.0, 0.0), true)]);
    // Half a turn may go either way.
    let half = [((0.0, 180.0), true), ((0.0, -180.0), false)];
    assert_eq!(turns(0.0, 180.0, true), half);
    assert_eq!(turns(0.0, 180.0, false), half[..1]);
}
