// SPDX-License-Identifier: MIT OR Apache-2.0

//! The canned cycles in the controller's own words (#86): the words of each
//! kind, the plane the cycle returns to, and the feed of a tap.

use super::*;

const END: &str = "[blocks.cycle_point]\nlines = ['[X] [Y]']\n[blocks.cycle_end]\nlines = ['G80']";

/// The option `cycle_return` set to `plane`.
fn returns_to(plane: &str) -> String {
    format!(
        "[options.cycle_return]\ntype = 'choice'\nchoices = ['r_plane', 'initial']\n\
         default = '{plane}'\nhelp = 'h'"
    )
}

/// `block` with the one line `line`.
fn words(block: &str, line: &str) -> String {
    format!("[blocks.{block}]\nlines = [\"{line}\"]")
}

/// A tapping toolpath of three holes, from Z2 down to Z-5.
fn tapping(rpm: f64, pitch: f64) -> ToolpathJob {
    ToolpathJob {
        spindle_rpm: rpm,
        tap_pitch: Some(pitch),
        ..toolpath("Taps", 1, holes(CycleKind::Tap, None))
    }
}

const TAP_WORDS: &str = "[CYCLE_RETURN] G84 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] F[F]";

fn tap_lines(extra: &[&str], tp: ToolpathJob) -> Vec<String> {
    let out = post(&job(vec![tp]), &compiled_stack(extra)).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    lines(&out).iter().map(|s| s.to_string()).collect()
}

fn refusal(extra: &[&str], tp: ToolpathJob) -> String {
    let e = post(&job(vec![tp]), &compiled_stack(extra)).unwrap_err();
    assert!(
        matches!(&e, EmitError::Refused { capability, .. } if *capability == Capability::Tapping),
        "{e:?}"
    );
    e.to_string()
}

/// The result with a dwell of `s` seconds in every cycle.
fn with_dwell(r: &ToolpathResult, s: f64) -> Arc<ToolpathResult> {
    let segs = r.passes()[0].segments.iter().cloned().map(|g| match g {
        Segment::Cycle { at, cycle, m } => Segment::Cycle {
            at,
            cycle: CycleParams {
                dwell_s: Some(s),
                ..cycle
            },
            m,
        },
        g => g,
    });
    one_pass(segs.collect())
}

#[test]
fn a_floating_tap_feeds_at_speed_times_pitch() {
    let tap = words("cycle_tap", TAP_WORDS);
    let l = tap_lines(&[END, &tap], tapping(500.0, 0.8));
    assert_eq!(
        &after(&l, "G0 Z2")[..5],
        ["G99 G84 Z-5 R2 F400", "X10", "X20", "G80", "G0 X20 Y0 Z10"]
    );
    assert!(!l.iter().any(|x| x.contains("G94") || x.contains("G95")));
}

/// The feed fits the speed the program writes: in the controller's range
/// and rounded as the S word is.
#[test]
fn a_tap_follows_the_speed_the_program_writes() {
    let tap = words("cycle_tap", TAP_WORDS);
    let out = post(
        &job(vec![tapping(500.0, 0.8)]),
        &compiled_stack(&[END, &tap, "[spindle]\nmax_rpm = 300"]),
    )
    .unwrap();
    assert_eq!(kinds(&out.warnings), [WarningKind::SpindleSpeedsClamped]);
    let l = lines(&out);
    assert!(l.contains(&"M3 S300"), "{l:?}");
    assert!(l.contains(&"G99 G84 Z-5 R2 F240"), "{l:?}");
    let l = tap_lines(&[END, &tap, "[words.S]\ndecimals = 0"], tapping(333.4, 1.0));
    assert!(l.contains(&"M3 S333".to_owned()), "{l:?}");
    assert!(l.contains(&"G99 G84 Z-5 R2 F333".to_owned()), "{l:?}");
}

/// F has no decimals in the test post: 437.5 mm/min as F438 would leave the
/// tap 0.008 mm off over 7 mm, so it gets the decimal it needs.
#[test]
fn a_tap_gets_the_decimals_its_thread_needs() {
    let tap = words("cycle_tap", TAP_WORDS);
    let l = tap_lines(&[END, &tap], tapping(350.0, 1.25));
    assert!(l.contains(&"G99 G84 Z-5 R2 F437.5".to_owned()), "{l:?}");
    // In inches a pitch of three decimals would be 1 % off.
    let k = words(
        "cycle_tap",
        "[CYCLE_RETURN] G84 Z[CYCLE_Z] R[CYCLE_R] P[CYCLE_PITCH]",
    );
    let l = tap_lines(
        &[
            END,
            &k,
            "[output]\nunits = 'inch'\n[blocks.header]\nlines = ['[UNITS] G90']",
        ],
        tapping(350.0, 1.25),
    );
    let t = l.iter().find(|x| x.contains("G84")).unwrap();
    let p: f64 = t.split('P').nth(1).unwrap().parse().unwrap();
    assert!((p * 25.4 / 1.25 - 1.0).abs() * 7.0 <= 0.005, "{t}");
}

/// A tap whose F is the pitch runs in G95, which the engine puts round it;
/// the next cut states its feed per minute again.
#[test]
fn a_tap_in_feed_per_revolution_is_in_g95_alone() {
    let tap = words(
        "cycle_tap",
        "[CYCLE_RETURN] G84.2 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] F[F]",
    );
    let per_rev = "[cycles]\ntap_feed = 'per_revolution'";
    let out = post(
        &job(vec![tapping(500.0, 0.8), toolpath("Pocket", 1, pocket())]),
        &compiled_stack(&[END, &tap, per_rev]),
    )
    .unwrap();
    let l: Vec<String> = lines(&out).iter().map(|s| s.to_string()).collect();
    assert_eq!(
        &after(&l, "G0 Z2")[..7],
        [
            "G95",
            "G99 G84.2 Z-5 R2 F0.8",
            "X10",
            "X20",
            "G80",
            "G94",
            "G0 X20 Y0 Z10"
        ]
    );
    assert_eq!(l.iter().filter(|x| *x == "G95").count(), 1, "{l:?}");
    assert!(l.contains(&"G1 Z-1 F300".to_owned()), "{l:?}");
}

/// A cut at the very feed of the last tap still states it: F meant the
/// pitch in between.
#[test]
fn the_feed_is_stated_again_after_a_tap() {
    let tap = words("cycle_tap", TAP_WORDS);
    let per_rev = "[cycles]\ntap_feed = 'per_revolution'";
    let mut cut = toolpath("Pocket", 1, pocket());
    cut.feeds.plunge = 1.0;
    let l = tap_lines(&[END, &tap, per_rev], tapping(500.0, 1.0));
    assert!(l.contains(&"G99 G84 Z-5 R2 F1".to_owned()), "{l:?}");
    let out = post(
        &job(vec![tapping(500.0, 1.0), cut]),
        &compiled_stack(&[END, &tap, per_rev]),
    )
    .unwrap();
    assert!(lines(&out).contains(&"G1 Z-1 F1"), "{:?}", lines(&out));
}

/// UCCNC's G84 takes the pitch as K and a peck depth that stays from an
/// earlier cycle, so a tap gives more than its whole depth.
#[test]
fn a_tap_with_a_pitch_word() {
    let tap = words(
        "cycle_tap",
        "[CYCLE_RETURN] G84 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] K[CYCLE_PITCH] Q[CYCLE_Q]",
    );
    let l = tap_lines(&[END, &tap], tapping(500.0, 0.8));
    assert_eq!(
        &after(&l, "G0 Z2")[..4],
        ["G99 G84 Z-5 R2 K0.8 Q8", "X10", "X20", "G80"]
    );
}

/// A code that is not a cycle (G33.1) is written at every hole, with the
/// toolpath's own links between them, in both return planes.
#[test]
fn a_tap_written_at_every_hole() {
    let tap = words("cycle_tap", "G33.1 Z[CYCLE_Z] K[CYCLE_PITCH]");
    for plane in ["r_plane", "initial"] {
        let l = tap_lines(
            &[
                END,
                &tap,
                "[cycles]\nevery_hole = ['tap']",
                &returns_to(plane),
            ],
            tapping(500.0, 0.8),
        );
        assert_eq!(
            &after(&l, "G0 Z2")[..9],
            [
                "G33.1 Z-5 K0.8",
                "G80",
                "G0 X10 Y0 Z2",
                "G33.1 Z-5 K0.8",
                "G80",
                "G0 X20 Y0 Z2",
                "G33.1 Z-5 K0.8",
                "G80",
                "G0 X20 Y0 Z10"
            ],
            "{plane}"
        );
    }
}

#[test]
fn a_tap_that_cannot_fit_its_thread_is_refused() {
    let tap = words("cycle_tap", TAP_WORDS);
    let at = "Setup \"Top\", toolpath \"Taps\": cannot post: ";
    // No tapping cycle in the post, or none that its options choose.
    let e = refusal(&[END], tapping(500.0, 0.8));
    assert_eq!(
        e,
        format!("{at}tapping needs a post with a native tap cycle")
    );
    let off = format!(
        "[options.tapping]\ntype = 'bool'\ndefault = false\nhelp = 'h'\n\
         [blocks.cycle_tap]\nlines = [{{when = 'option.tapping', line = '{TAP_WORDS}'}}]"
    );
    let e = refusal(&[END, &off], tapping(500.0, 0.8));
    assert!(e.contains("needs a post with a native tap cycle"), "{e}");
    // A feed above the controller's highest cannot be lowered.
    let e = refusal(&[END, &tap, "[feed]\nmax = 300"], tapping(500.0, 0.8));
    assert_eq!(
        e,
        format!(
            "{at}the tap needs a feed of 400 mm/min (500 rev/min at a pitch of 0.8 mm), above \
             the 300 mm/min the post allows (feed.max); choose a lower spindle speed"
        )
    );
    // No speed, no pitch, or a spindle the program does not switch.
    let e = refusal(&[END, &tap], tapping(0.0, 0.8));
    assert!(e.contains("needs a spindle speed"), "{e}");
    let none = ToolpathJob {
        tap_pitch: None,
        ..tapping(500.0, 0.8)
    };
    let e = refusal(&[END, &tap], none);
    assert!(e.contains("the tap has no pitch"), "{e}");
    let e = refusal(
        &[
            END,
            &tap,
            "[spindle]\ncontrolled = false\n[blocks.spindle_prompt]\nlines = ['M0']",
        ],
        tapping(500.0, 0.8),
    );
    assert!(e.contains("spindle that the program switches"), "{e}");
}

/// A tap cannot be expanded, so a dwell its cycle has no word for is left
/// out with a warning; where it has the word, it is written.
#[test]
fn a_tap_with_a_dwell() {
    let tp = |r| ToolpathJob {
        result: r,
        ..tapping(500.0, 0.8)
    };
    let r = with_dwell(&holes(CycleKind::Tap, None), 0.5);
    let tap = words("cycle_tap", TAP_WORDS);
    let out = post(&job(vec![tp(r.clone())]), &compiled_stack(&[END, &tap])).unwrap();
    assert_eq!(kinds(&out.warnings), [WarningKind::DwellsDropped]);
    let tap = words(
        "cycle_tap",
        "[CYCLE_RETURN] G84 Z[CYCLE_Z] R[CYCLE_R] P[CYCLE_P] F[F]",
    );
    let l = tap_lines(&[END, &tap], tp(r));
    assert!(l.contains(&"G99 G84 Z-5 R2 P0.5 F400".to_owned()), "{l:?}");
}

/// A dwell the cycle has no word for is not lost: the cycle is expanded.
#[test]
fn a_cycle_that_cannot_dwell_is_expanded() {
    let dwell = "[blocks.dwell]\nlines = ['G4 P[DWELL]']";
    let l = all_lines(
        &[DRILL, dwell],
        with_dwell(&holes(CycleKind::Drill, None), 0.5),
    );
    assert_eq!(
        &after(&l, "G0 Z2")[..3],
        ["G1 Z-5 F300", "G4 P0.5", "G0 Z2"]
    );
    assert!(!l.iter().any(|x| x.contains("G81")), "{l:?}");
    // A word for it that has no dwell to write is 0.
    let spot = words(
        "cycle_spot",
        "[CYCLE_RETURN] G82 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] P[CYCLE_P] F[F]",
    );
    let l = all_lines(&[END, &spot], holes(CycleKind::Spot, None));
    assert!(l.contains(&"G99 G82 Z-5 R2 P0 F300".to_owned()), "{l:?}");
}

/// `[CYCLE_X]` and `[CYCLE_Y]` always name the hole (#40): for a controller
/// whose manual does not say that a cycle drills where the tool stands. The
/// further holes keep to the words that change.
#[test]
fn a_cycle_can_always_name_its_first_hole() {
    let g81 = words(
        "cycle_drill",
        "[CYCLE_RETURN] G81 X[CYCLE_X] Y[CYCLE_Y] Z[CYCLE_Z] R[CYCLE_R] F[F]",
    );
    let l = all_lines(&[END, &g81], holes(CycleKind::Drill, None));
    let i = l.iter().position(|x| x.contains("G81")).unwrap();
    assert!(l[i].starts_with("G99 G81 X0 Y0 Z-5 R2 F300"), "{l:?}");
    assert!(
        l[i + 1].starts_with('X') && !l[i + 1].contains('Y'),
        "{l:?}"
    );
}

/// PlanetCNC's chip-break words: the first step, the peck, the clearance and
/// the distance it backs off, which is the toolpath's own, as in the moves
/// of an expanded cycle.
#[test]
fn a_chip_break_cycle_with_its_own_words() {
    let g73 = words(
        "cycle_chip_break",
        "[CYCLE_RETURN] G73 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] H[CYCLE_Q] Q[CYCLE_Q] E[CYCLE_GAP] \
         D[CYCLE_GAP] P[CYCLE_P] F[F]",
    );
    let tp = || ToolpathJob {
        chip_break_retract: Some(0.8),
        ..toolpath("A", 1, holes(CycleKind::ChipBreak, Some(2.0)))
    };
    let e =
        "[dialect]\naxes = ['X', 'Y', 'Z']\nwords = ['R', 'F', 'S', 'T', 'P', 'Q', 'H', 'D', 'E']";
    let l = tap_lines(&[END, &g73, e], tp());
    assert!(
        l.contains(&"G99 G73 Z-5 R2 H2 Q2 E0.8 D0.8 P0 F300".to_owned()),
        "{l:?}"
    );
    let l = tap_lines(&[], tp());
    assert_eq!(
        &after(&l, "G0 Z2")[..4],
        ["G1 Z-2 F300", "G0 Z-1.2", "G1 Z-4", "G0 Z-3.2"]
    );
}

// --- the return plane ------------------------------------------------------

/// A point of a program.
type P = [f64; 3];

/// The moves of `l` as a controller makes them, G81 with its return to the R
/// plane (G99) or to the height the cycle started from (G98) included.
fn run_program(l: &[String]) -> Vec<P> {
    // The height at the start is unknown, and the first move sets it (#170).
    let mut at: P = [0.0, 0.0, f64::NAN];
    let mut path = Vec::new();
    let (mut mode, mut initial, mut g98) = (0, 0.0, false);
    let (mut bottom, mut r) = (0.0, 0.0);
    for line in l.iter().filter(|l| !l.starts_with(['(', '%'])) {
        let mut to = at;
        let mut moves = false;
        for w in line.split_whitespace() {
            let v: f64 = w[1..].parse().unwrap();
            match (&w[..1], v) {
                ("G", 98.0) => g98 = true,
                ("G", 99.0) => g98 = false,
                ("G", 80.0) => mode = 0,
                ("G", 81.0) => {
                    // The initial height is the one before the series.
                    if mode != 81 {
                        initial = at[2];
                    }
                    mode = 81;
                    moves = true;
                }
                ("G", 0.0 | 1.0) => mode = v as i32,
                ("X", _) => (to[0], moves) = (v, true),
                ("Y", _) => (to[1], moves) = (v, true),
                ("Z", _) if mode == 81 => bottom = v,
                ("Z", _) => (to[2], moves) = (v, true),
                ("R", _) => r = v,
                _ => {}
            }
        }
        if !moves {
            continue;
        }
        if mode == 81 {
            let up = if g98 { f64::max(initial, r) } else { r };
            path.extend([
                [to[0], to[1], at[2]],
                [to[0], to[1], r],
                [to[0], to[1], bottom],
                [to[0], to[1], up],
            ]);
        } else {
            path.push(to);
        }
        at = *path.last().unwrap();
    }
    path
}

/// The moves across the part, each with its height, and the bottoms of the
/// holes, in order: what must not change with the return plane.
fn crossings(path: &[P]) -> Vec<(P, P)> {
    let mut out: Vec<(P, P)> = Vec::new();
    for w in path.windows(2) {
        let [a, b] = [w[0], w[1]];
        let hole = a[2] > 0.0 && b[2] < 0.0;
        if hole || a[0] != b[0] || a[1] != b[1] {
            out.push((if hole { [a[0], a[1], 0.0] } else { a }, b));
        }
    }
    out
}

/// Holes at X0, X10, X20 and X30 with the links `links` between them (each
/// the points after the hole, the last the R plane over the next), as the
/// drill toolpath builds them: a pass of links, then the cycle.
fn drilled(r: [f64; 4], links: [&[P]; 3]) -> Arc<ToolpathResult> {
    let rapid = MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01);
    let down = MotionInfo::new(Motion::Plunge, FeedRef::Plunge, 0.01);
    let mut passes = Vec::new();
    let mut cur = ax(0.0, 0.0, 20.0, None);
    for i in 0..4 {
        let x = i as f64 * 10.0;
        let to: &[P] = if i == 0 {
            &[[0.0, 0.0, 8.0], [0.0, 0.0, r[0]]]
        } else {
            links[i - 1]
        };
        let mut segs = Vec::new();
        for p in to {
            let b = ax(p[0], p[1], p[2], None);
            segs.push(Segment::Line {
                a: cur,
                b,
                m: rapid,
            });
            cur = b;
        }
        assert_eq!(cur, ax(x, 0.0, r[i], None), "hole {i}");
        passes.push(Pass::new(PassKind::Link, segs));
        let cycle = CycleParams {
            kind: CycleKind::Drill,
            top_z: 0.0,
            depth_z: -5.0,
            retract_z: r[i],
            peck: None,
            dwell_s: None,
        };
        passes.push(Pass::new(
            PassKind::Cut,
            vec![Segment::Cycle {
                at: cur,
                cycle,
                m: down,
            }],
        ));
    }
    let end = ax(30.0, 0.0, 20.0, None);
    passes.push(Pass::new(
        PassKind::Retract,
        vec![Segment::Line {
            a: cur,
            b: end,
            m: MotionInfo::new(Motion::Retract, FeedRef::Rapid, 0.01),
        }],
    ));
    Arc::new(ToolpathResult::new(passes).unwrap())
}

/// The program from the first move on.
fn program(extra: &[&str], r: &Arc<ToolpathResult>) -> Vec<String> {
    let l = all_lines(extra, r.clone());
    let l = after(&l, "(A)");
    let end = l.iter().position(|x| x == "M5").unwrap();
    l[..end].to_vec()
}

/// With G99, with G98 and expanded into moves, the tool goes between the
/// holes at the same heights: the toolpath's.
#[test]
fn both_return_planes_and_the_moves_cross_at_the_same_heights() {
    let up = |x: f64, z: f64, r: f64| vec![[x, 0.0, z], [x + 10.0, 0.0, z], [x + 10.0, 0.0, r]];
    let low = |x: f64| vec![[x + 10.0, 0.0, 2.0]];
    let same = [2.0; 4];
    let initial = returns_to("initial");
    for (name, r, links, g98, g99) in [
        // Retract mode: one G98 cycle, where G99 starts again at each hole.
        (
            "high",
            same,
            [up(0.0, 8.0, 2.0), up(10.0, 8.0, 2.0), up(20.0, 8.0, 2.0)],
            1,
            4,
        ),
        // Feed mode: one G99 cycle.
        ("low", same, [low(0.0), low(10.0), low(20.0)], 2, 1),
        (
            "mixed",
            same,
            [up(0.0, 8.0, 2.0), low(10.0), up(20.0, 12.0, 2.0)],
            3,
            3,
        ),
        // Round something, at the R plane and higher.
        (
            "round",
            same,
            [
                vec![[5.0, 5.0, 2.0], [10.0, 0.0, 2.0]],
                vec![
                    [10.0, 0.0, 8.0],
                    [15.0, 5.0, 8.0],
                    [20.0, 0.0, 8.0],
                    [20.0, 0.0, 2.0],
                ],
                up(20.0, 8.0, 2.0),
            ],
            3,
            4,
        ),
        // A hole that starts higher: its own cycle.
        (
            "planes",
            [2.0, 2.0, 5.0, 5.0],
            [up(0.0, 8.0, 2.0), up(10.0, 8.0, 5.0), up(20.0, 8.0, 5.0)],
            2,
            4,
        ),
        // Holes that start lower than the one before.
        (
            "steps down",
            [5.0, 5.0, 2.0, 2.0],
            [up(0.0, 8.0, 5.0), up(10.0, 8.0, 2.0), up(20.0, 8.0, 2.0)],
            2,
            4,
        ),
    ] {
        let path = drilled(r, [&links[0], &links[1], &links[2]]);
        let moves = program(&[], &path);
        let want = crossings(&run_program(&moves));
        assert!(!moves.iter().any(|l| l.contains("G81")));
        for (extra, cycles) in [(&[DRILL][..], g99), (&[DRILL, &initial][..], g98)] {
            let l = program(extra, &path);
            assert_eq!(crossings(&run_program(&l)), want, "{name}: {l:?}");
            let n = l.iter().filter(|x| x.contains("G81")).count();
            assert_eq!(n, cycles, "{name}: {l:?}");
        }
    }
}

/// G98 in full: the cycle starts at the height the links have, and makes the
/// descent and the links itself.
#[test]
fn a_g98_cycle_starts_at_the_height_of_the_links() {
    let up = |x: f64| [[x, 0.0, 8.0], [x + 10.0, 0.0, 8.0], [x + 10.0, 0.0, 2.0]];
    let path = drilled([2.0; 4], [&up(0.0), &up(10.0), &up(20.0)]);
    assert_eq!(
        program(&[DRILL, &returns_to("initial")], &path),
        [
            "G0 Z20",
            "G0 X0 Y0",
            "G0 Z8",
            "G98 G81 Z-5 R2 F300",
            "X10",
            "X20",
            "X30",
            "G80",
            "G0 X30 Y0 Z20"
        ]
    );
}

/// A cut that starts at the hole's R plane starts there, not at the height
/// a G98 cycle returned to.
#[test]
fn a_cut_after_a_g98_cycle_starts_at_the_r_plane() {
    let mut segs: Vec<Segment> = holes(CycleKind::Drill, None).passes()[0].segments.clone();
    segs.truncate(2);
    segs.push(Segment::Line {
        a: ax(0.0, 0.0, 2.0, None),
        b: ax(5.0, 0.0, 2.0, None),
        m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01),
    });
    let l = all_lines(&[DRILL, &returns_to("initial")], one_pass(segs));
    assert_eq!(
        &after(&l, "G0 X0 Y0")[..4],
        ["G98 G81 Z-5 R2 F300", "G80", "G0 X0 Y0 Z2", "G1 X5 F1000"]
    );
}

/// Where the tool is before a G98 cycle is not known (a block may have moved
/// it), it goes to the R plane first, and the cycle returns there.
#[test]
fn a_g98_cycle_after_a_block_starts_from_the_r_plane() {
    let mut segs: Vec<Segment> = holes(CycleKind::Drill, None).passes()[0].segments.clone();
    segs.insert(
        1,
        Segment::Marker {
            kind: MarkerKind::Stop,
        },
    );
    let nc = "[blocks.manual_nc]\nlines = ['M0']";
    let l = all_lines(&[DRILL, nc, &returns_to("initial")], one_pass(segs));
    let i = l.iter().position(|x| x == "M0").unwrap();
    assert_eq!(
        l[i + 1..i + 6],
        ["G0 Z10", "G0 X0 Y0", "G0 Z2", "G98 G81 Z-5 R2 F300", "X10"],
        "{l:?}"
    );
}

/// A controller that has G98 alone (PathPilot's documentation lists no G99)
/// offers that choice alone, and its dialect has no G99.
#[test]
fn a_controller_with_one_return_plane() {
    let only = "[options.cycle_return]\ntype = 'choice'\nchoices = ['initial']\n\
        default = 'initial'\nhelp = 'h'";
    let l = all_lines(&[DRILL, only], holes(CycleKind::Drill, None));
    assert!(l.iter().any(|x| x.starts_with("G98 G81")), "{l:?}");
    let check = crate::dialect::Checker::new(&compiled_stack(&[DRILL, only]).post);
    assert!(check.line("G98 G81 X0").is_ok());
    assert!(check.line("G99 G81 X0").is_err());
}
