// SPDX-License-Identifier: MIT OR Apache-2.0

//! The machine's rotary axis in the program (#69): the sign of the A words
//! and the clamp codes. [`check`] reads each program as the machine would
//! and fails on an A move while the axis is, or may be, clamped.

use super::*;
use crate::job::{RotaryLetter, RotaryOut};

/// A child of the base post with A words and rotary moves.
const ROT: &str = "[dialect]\nadd_axes = ['A']\n[rotary]\nenabled = true\n[words.A]\nprefix = 'A'\nwhen = 'changed'\n\
    [blocks.rapid]\nlines = ['G0 [X] [Y] [Z] [A]']\n\
    [blocks.feed]\nlines = ['G1 [X] [Y] [Z] [A] F[F]']\n\
    [blocks.rotary]\nlines = ['G1 [X] [Y] [Z] [A] F[F]']\n\
    [blocks.rotary_index]\nlines = ['G0 A[INDEX_A]']";

fn codes() -> RotaryOut {
    RotaryOut {
        letter: RotaryLetter::A,
        reversed: false,
        clamp: Some("M10".into()),
        unclamp: Some("M11".into()),
    }
}

fn seg(a: AxisPos, b: AxisPos, motion: Motion, feed: FeedRef) -> Segment {
    let m = MotionInfo::new(motion, feed, 0.01);
    if a.a != b.a && motion == Motion::Cut {
        return Segment::Rotary {
            a,
            b,
            radius: 10.0,
            m,
        };
    }
    Segment::Line { a, b, m }
}

/// Moves through `to`, each with its motion.
fn path(start: AxisPos, to: &[(Motion, FeedRef, AxisPos)]) -> Vec<Segment> {
    let mut at = start;
    to.iter()
        .map(|&(m, f, b)| {
            let s = seg(at, b, m, f);
            at = b;
            s
        })
        .collect()
}

/// Cuts while A turns: from A 30, two turns at depth, then up.
fn around() -> Arc<ToolpathResult> {
    use {FeedRef as F, Motion as M};
    one_pass(path(
        ax(0.0, 0.0, 20.0, Some(30.0)),
        &[
            (M::Plunge, F::Plunge, ax(0.0, 0.0, 10.0, Some(30.0))),
            (M::Cut, F::Cut, ax(5.0, 0.0, 10.0, Some(30.0))),
            (M::Cut, F::Cut, ax(5.0, 0.0, 10.0, Some(750.0))),
            (M::Cut, F::Cut, ax(0.0, 0.0, 10.0, Some(750.0))),
            (M::Retract, F::Rapid, ax(0.0, 0.0, 20.0, Some(750.0))),
        ],
    ))
}

/// Cuts along X with A still, and turns only on rapids: 0, 90 and 180.
fn along() -> Arc<ToolpathResult> {
    use {FeedRef as F, Motion as M};
    let mut to = Vec::new();
    for (i, a) in [0.0, 90.0, 180.0].into_iter().enumerate() {
        if i > 0 {
            to.push((M::Rapid, F::Rapid, ax(0.0, 0.0, 20.0, Some(a))));
        }
        to.push((M::Plunge, F::Plunge, ax(0.0, 0.0, 10.0, Some(a))));
        to.push((M::Cut, F::Cut, ax(50.0, 0.0, 10.0, Some(a))));
        to.push((M::Retract, F::Rapid, ax(50.0, 0.0, 20.0, Some(a))));
        to.push((M::Rapid, F::Rapid, ax(0.0, 0.0, 20.0, Some(a))));
    }
    one_pass(path(ax(0.0, 0.0, 20.0, Some(0.0)), &to))
}

fn setup(kind: SetupKind, index_a: Option<f64>, tps: Vec<ToolpathJob>) -> SetupJob {
    SetupJob {
        name: "Turned".into(),
        kind,
        index_a,
        turn_z: Some(42.5),
        toolpaths: tps,
        ..SetupJob::default()
    }
}

fn rot_job(setups: Vec<SetupJob>, rotary: RotaryOut) -> PostJob {
    let mut j = job(Vec::new());
    j.machine.has_rotary = true;
    j.machine.rotary = rotary;
    j.setups = setups;
    j
}

/// The value of the word `key` in `line`, outside comments.
fn word(line: &str, key: char) -> Option<f64> {
    if line.starts_with('(') {
        return None;
    }
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(key)?.parse().ok())
}

/// Reads each file as a program run on its own: whether the axis is
/// clamped is not known at its start, and it may turn only once let go.
/// Each file ends clamped.
fn check(out: &PostOutput) {
    for f in &out.files {
        let (mut free, mut at) = (None, None);
        for l in f.lines() {
            match l {
                "M10" => free = Some(false),
                "M11" => free = Some(true),
                _ => {}
            }
            if let Some(a) = word(l, 'A')
                && at != Some(a)
            {
                assert_eq!(free, Some(true), "A turns while clamped at `{l}`:\n{f}");
                at = Some(a);
            }
        }
        if at.is_some() {
            assert_eq!(free, Some(false), "ends unclamped:\n{f}");
        }
    }
}

fn run(j: &PostJob, extra: &[&str]) -> PostOutput {
    let mut layers = vec![ROT];
    layers.extend(extra);
    post(j, &compiled_stack(&layers)).unwrap()
}

/// The clamp codes, index turns and every line with an A word, in order.
fn turns(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| ["M10", "M11"].contains(l) || word(l, 'A').is_some())
        .collect()
}

#[test]
fn an_index_is_unclamp_turn_clamp() {
    let tp = || vec![toolpath("A", 1, pocket())];
    let j = rot_job(
        vec![
            setup(SetupKind::Indexed, Some(0.0), tp()),
            setup(SetupKind::Indexed, Some(90.0), tp()),
        ],
        codes(),
    );
    // The clamp's state is not known at the program start: let go first.
    let want = ["M11", "G0 A0", "M10", "M11", "G0 A90", "M10"];
    let out = run(&j, &[]);
    check(&out);
    assert_eq!(turns(&out.files[0]), want);
    // The tool rises before the axis is let go.
    let l = lines(&out);
    let i = l.iter().position(|x| *x == "G0 A90").unwrap();
    assert_eq!(l[i - 2..=i + 1], ["G0 Z42.5", "M11", "G0 A90", "M10"]);
    // A post with no index block turns with a rapid: the same codes.
    let out = run(&j, &["[blocks.rotary_index]\nmode = 'remove'"]);
    check(&out);
    assert_eq!(turns(&out.files[0]), want);
}

#[test]
fn a_machine_without_a_clamp_gets_no_codes() {
    let j = rot_job(
        vec![
            setup(
                SetupKind::Indexed,
                Some(90.0),
                vec![toolpath("A", 1, pocket())],
            ),
            setup(SetupKind::Rotary, None, vec![toolpath("B", 1, along())]),
        ],
        RotaryOut::default(),
    );
    let out = run(&j, &[]);
    assert!(!out.files[0].contains("M1"), "{}", out.files[0]);
}

#[test]
fn a_three_axis_setup_leaves_the_clamp_alone() {
    let mut s = setup(SetupKind::ThreeAxis, None, vec![toolpath("A", 1, pocket())]);
    s.turn_z = None;
    let out = run(&rot_job(vec![s], codes()), &[]);
    assert!(!out.files[0].contains("M1"), "{}", out.files[0]);
}

#[test]
fn the_axis_stays_free_for_a_whole_toolpath_that_cuts_while_it_turns() {
    let j = rot_job(
        vec![setup(
            SetupKind::Rotary,
            None,
            vec![toolpath("A", 1, around())],
        )],
        codes(),
    );
    let out = run(&j, &[]);
    check(&out);
    let l = lines(&out);
    let at = |s: &str| {
        let v: Vec<usize> = (0..l.len()).filter(|&i| l[i] == s).collect();
        assert_eq!(v.len(), 1, "{s}: {l:?}");
        v[0]
    };
    // Let go before the first move, held after the last.
    let moves: Vec<usize> = (0..l.len())
        .filter(|&i| {
            l[i].starts_with('G') && word(l[i], 'Z').is_some() || word(l[i], 'A').is_some()
        })
        .collect();
    assert!(at("M11") < moves[0], "{l:?}");
    assert!(at("M10") > *moves.last().unwrap(), "{l:?}");
}

#[test]
fn a_toolpath_that_turns_between_its_cuts_is_clamped_for_each_cut() {
    let j = rot_job(
        vec![setup(
            SetupKind::Rotary,
            None,
            vec![toolpath("A", 1, along())],
        )],
        codes(),
    );
    let out = run(&j, &[]);
    check(&out);
    let mut free = true;
    let mut pairs = 0;
    for l in lines(&out) {
        match l {
            "M10" => free = false,
            "M11" => {
                free = true;
                pairs += 1;
            }
            _ if l.starts_with("G1") => assert!(!free, "cuts unclamped: {l}"),
            _ => {}
        }
    }
    // The rapid to the start at A 0, then 90 and 180.
    assert_eq!(pairs, 3, "{}", out.files[0]);
}

/// A link between holes that turns the part ends the canned cycle before
/// the axis is let go.
#[test]
fn a_turn_between_holes_ends_the_cycle_first() {
    let m = MotionInfo::new(Motion::Plunge, FeedRef::Plunge, 0.01);
    let cycle = CycleParams {
        kind: CycleKind::Drill,
        top_z: 0.0,
        depth_z: -5.0,
        retract_z: 12.0,
        peck: None,
        dwell_s: None,
    };
    let hole = |a| Segment::Cycle {
        at: ax(0.0, 0.0, 12.0, Some(a)),
        cycle,
        m,
    };
    let r = one_pass(vec![
        hole(0.0),
        seg(
            ax(0.0, 0.0, 12.0, Some(0.0)),
            ax(0.0, 0.0, 12.0, Some(90.0)),
            Motion::Rapid,
            FeedRef::Rapid,
        ),
        hole(90.0),
    ]);
    let j = rot_job(
        vec![setup(SetupKind::Rotary, None, vec![toolpath("A", 1, r)])],
        codes(),
    );
    let drill = DRILL.replace("[X] [Y] Z", "[X] [Y] [A] Z");
    let out = run(&j, &[&drill]);
    check(&out);
    let l = lines(&out);
    let i = l.iter().position(|x| x.contains("A90")).unwrap();
    assert_eq!(l[i - 2..i], ["G80", "M11"], "{l:?}");
    assert_eq!(l[i + 1], "M10", "{l:?}");
}

#[test]
fn tools_change_with_the_axis_clamped() {
    let j = |style| {
        let mut j = rot_job(
            vec![setup(
                SetupKind::Rotary,
                None,
                vec![toolpath("A", 1, around()), toolpath("B", 2, around())],
            )],
            codes(),
        );
        j.machine.tool_change = style;
        j
    };
    let out = run(&j(Style::M6ToolTable), &[]);
    check(&out);
    let codes = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| ["M10", "M11", "T1 M6", "T2 M6"].contains(l) || l.starts_with("G53"))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        codes(&out.files[0]),
        ["T1 M6", "M11", "M10", "T2 M6", "M11", "M10"]
    );
    // A pause retracts and parks first: the axis is held already.
    let pause = "[tool_change]\nstyles = ['pause']\n[blocks.tool_pause]\nlines = ['M0']\n\
        [blocks.tool_probe]\nlines = ['M0 (Z)']\n[machine_moves]\ng53 = true\n\
        [park]\nmethod = 'g53'\nposition = [0, 0]";
    let mut p = j(Style::Pause);
    p.machine.park_at_end = true;
    p.machine.z_top = Some(0.0);
    let out = run(&p, &[pause]);
    check(&out);
    let g53 = ["G53 G0 Z0", "G53 G0 X0 Y0"];
    let want = [["M11", "M10"], g53, ["M11", "M10"], g53].concat();
    assert_eq!(codes(&out.files[0]), want);
}

/// Each file of one file per tool is run on its own: it lets the axis go,
/// turns the part to its Setup's angle again and clamps it, above the part.
#[test]
fn each_file_of_one_file_per_tool_turns_and_clamps_the_axis_itself() {
    for (kind, index, r) in [
        (SetupKind::Indexed, Some(90.0), pocket()),
        (SetupKind::Rotary, None, around()),
        (SetupKind::Rotary, None, along()),
    ] {
        let mut j = rot_job(
            vec![setup(
                kind,
                index,
                vec![toolpath("A", 1, r.clone()), toolpath("B", 2, r)],
            )],
            codes(),
        );
        j.machine.tool_change = Style::OneFilePerTool;
        let out = run(&j, &[]);
        assert_eq!(out.files.len(), 2);
        check(&out);
        let second: Vec<&str> = out.files[1].lines().collect();
        let i = second.iter().position(|l| *l == "M11").unwrap();
        assert!(second[..i].contains(&"G0 Z42.5"), "{second:?}");
        if kind == SetupKind::Indexed {
            assert_eq!(turns(&out.files[1]), ["M11", "G0 A90", "M10"]);
        }
    }
}

/// A file split for its size, in the middle of a toolpath, ends clamped;
/// the next file lets the axis go again.
#[test]
fn a_file_split_for_size_ends_clamped() {
    for (kind, index, r) in [
        (SetupKind::Indexed, Some(90.0), pocket()),
        (SetupKind::Rotary, None, around()),
        (SetupKind::Rotary, None, along()),
    ] {
        let mut all = Vec::new();
        for i in 0..6 {
            if i > 0 {
                let a = *r.segments().last().unwrap().end().unwrap();
                let b = *r.segments().next().unwrap().start().unwrap();
                all.push(Pass::new(
                    PassKind::Link,
                    vec![Segment::Line {
                        a,
                        b,
                        m: MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01),
                    }],
                ));
            }
            all.push(r.passes()[0].clone());
        }
        let r = Arc::new(ToolpathResult::new(all).unwrap());
        let j = rot_job(vec![setup(kind, index, vec![toolpath("A", 1, r)])], codes());
        let out = run(&j, &["[output]\nmax_file_size = 150"]);
        assert!(out.files.len() > 1);
        check(&out);
        for f in &out.files {
            assert!(f.contains("M11\n") && f.contains("M10\n"), "{f}");
            if kind == SetupKind::Indexed {
                assert!(f.contains("G0 A90\n"), "{f}");
            }
        }
    }
}

#[test]
fn a_left_hand_axis_gets_every_a_word_with_the_other_sign() {
    let j = |reversed| {
        let tp = |r| vec![toolpath("A", 1, r)];
        rot_job(
            vec![
                setup(SetupKind::Indexed, Some(90.0), tp(pocket())),
                setup(SetupKind::Rotary, None, tp(around())),
                setup(SetupKind::Rotary, None, tp(along())),
                setup(SetupKind::Indexed, Some(0.0), tp(pocket())),
            ],
            RotaryOut {
                reversed,
                ..codes()
            },
        )
    };
    let swap = |l: &str| -> String {
        l.split(' ')
            .map(|w| match w.strip_prefix('A') {
                Some("0") => "A0".to_owned(),
                Some(v) if v.parse::<f64>().is_ok() => match v.strip_prefix('-') {
                    Some(p) => format!("A{p}"),
                    None => format!("A-{v}"),
                },
                _ => w.to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    for extra in [
        &[][..],
        // An index with a rapid, in place of the block.
        &["[blocks.rotary_index]\nmode = 'remove'"][..],
        &["[feed]\nrotary_method = 'inverse_time'"][..],
    ] {
        let (right, left) = (run(&j(false), extra), run(&j(true), extra));
        check(&right);
        check(&left);
        // Nothing else changes: not X, Y, Z, the feed or the clamp.
        let want: Vec<String> = lines(&right).into_iter().map(swap).collect();
        assert_eq!(lines(&left), want);
        assert!(left.files[0].contains("G0 A-90"), "{}", left.files[0]);
        assert!(left.files[0].contains("A-750"), "{}", left.files[0]);
        assert_eq!(right.line_map, left.line_map);
    }
    // A condition on the index angle sees the value that is written.
    let cond =
        "[blocks.setup_start]\nlines = [{ when = 'setup.index_a < 0', line = '(turned back)' }]";
    assert!(!run(&j(false), &[cond]).files[0].contains("(turned back)"));
    assert!(run(&j(true), &[cond]).files[0].contains("(turned back)"));
}

#[test]
fn a_post_may_write_the_codes_its_own_way() {
    let j = rot_job(
        vec![setup(
            SetupKind::Indexed,
            Some(90.0),
            vec![toolpath("A", 1, pocket())],
        )],
        codes(),
    );
    let own = "[blocks.rotary_clamp]\nlines = ['[CLAMP_CODE] (hold)', 'G4 P1']\n\
        [blocks.rotary_unclamp]\nlines = ['[UNCLAMP_CODE] (free)']";
    let out = run(&j, &[own]);
    let l = lines(&out);
    let i = l.iter().position(|x| *x == "G0 A90").unwrap();
    assert_eq!(
        l[i - 1..i + 3],
        ["M11 (free)", "G0 A90", "M10 (hold)", "G4 P1"]
    );
}

/// The codes go through the dialect check like every other line (#87).
#[test]
fn a_clamp_code_the_controller_lacks_is_refused() {
    let j = rot_job(
        vec![setup(
            SetupKind::Indexed,
            Some(90.0),
            vec![toolpath("A", 1, pocket())],
        )],
        codes(),
    );
    let c = compiled_stack(&[ROT, "[dialect]\nremove_m_codes = ['M10', 'M11']"]);
    let Err(EmitError::Dialect(d)) = post(&j, &c) else {
        panic!("posted");
    };
    let text = d.to_string();
    assert!(text.contains("M10") && text.contains("M11"), "{text}");
    assert!(text.contains("Turned"), "names the Setup: {text}");
}

// --- the axis's letter, and posts without the axis (#88) -------------------

/// `fluut/linuxcnc` with the rotary mixins of `letters`.
fn with_mixins(letters: &str, extra: &str) -> Result<CompiledPost, crate::PostError> {
    let mut s = crate::builtin::builtin_store();
    let mixins: Vec<String> = letters
        .chars()
        .map(|l| format!("'fluut/mixin/rotary-{l}@1'"))
        .collect();
    s.insert_toml(&format!(
        "id = 'test/m'\nversion = '1.0'\nextends = 'fluut/linuxcnc@1'\nmixins = [{}]\n{extra}",
        mixins.join(", ")
    ))
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("test/m").unwrap(), None).unwrap();
    Ok(CompiledPost::compile(Post::load(&r)?).unwrap())
}

/// An indexed Setup at 90 and a rotary one, on a machine whose axis is
/// named `letter`. The last toolpath starts at the angle the one before it
/// ends at, after a tool change: the angle is written again.
fn turned(letter: RotaryLetter) -> PostJob {
    let still = one_pass(path(
        ax(0.0, 0.0, 20.0, Some(750.0)),
        &[(Motion::Cut, FeedRef::Cut, ax(5.0, 0.0, 10.0, Some(750.0)))],
    ));
    let turns = vec![toolpath("T", 1, around()), toolpath("S", 2, still)];
    let mut j = rot_job(
        vec![
            setup(
                SetupKind::Indexed,
                Some(90.0),
                vec![toolpath("T", 1, pocket())],
            ),
            setup(SetupKind::Rotary, None, turns),
        ],
        RotaryOut {
            letter,
            reversed: true,
            ..RotaryOut::default()
        },
    );
    j.provenance.post_id = "test/m".into();
    j
}

fn refusal(r: Result<PostOutput, EmitError>) -> String {
    let e = r.unwrap_err();
    assert!(
        matches!(
            &e,
            EmitError::Refused {
                capability: Capability::Rotary,
                ..
            }
        ),
        "{e:?}"
    );
    e.to_string()
}

/// Each rotary mixin writes the program of `rotary-a` with its own letter:
/// the moves, the index, and the other sign of a left-hand axis.
#[test]
fn the_angles_are_written_with_the_letter_of_the_machines_axis() {
    let text = |m: &str, l| {
        post(&turned(l), &with_mixins(m, "").unwrap())
            .unwrap()
            .files[0]
            .clone()
    };
    let a = text("a", RotaryLetter::A);
    assert!(a.contains("\nG0 A-90\n") && a.contains(" A-750"), "{a}");
    for (m, l) in [("b", RotaryLetter::B), ("c", RotaryLetter::C)] {
        let big = l.as_str();
        let g = text(m, l);
        assert!(!g.lines().any(|x| word(x, 'A').is_some()), "{g}");
        let back: String = g
            .lines()
            .map(|x| {
                let x = if x.starts_with('(') {
                    x.to_owned()
                } else {
                    x.replace(big, "A")
                };
                x + "\n"
            })
            .collect();
        assert_eq!(back, a, "{m}");
    }
}

/// A post without the axis of the machine refuses a Setup that turns it,
/// and names the axis and the post.
#[test]
fn a_setup_is_refused_on_a_post_without_the_axis() {
    let plain = with_mixins("", "").unwrap();
    assert_eq!(
        refusal(post(&turned(RotaryLetter::A), &plain)),
        "Setup \"Turned\": cannot post: the Setup is turned to A90, and the post test/m has \
         no A axis (its axes: X, Y, Z); choose a post with a rotary A axis"
    );
    let mut j = turned(RotaryLetter::A);
    j.setups.remove(0);
    assert_eq!(
        refusal(post(&j, &plain)),
        "Setup \"Turned\": cannot post: the Setup turns the A axis as it cuts, and the post \
         test/m has no A axis (its axes: X, Y, Z); choose a post with a rotary A axis"
    );
    // The post has a rotary axis, but not the machine's.
    let a = with_mixins("a", "").unwrap();
    assert_eq!(
        refusal(post(&turned(RotaryLetter::B), &a)),
        "Setup \"Turned\": cannot post: the Setup is turned to B90, and the post test/m has \
         no B axis (its axes: X, Y, Z, A); choose a post with a rotary B axis"
    );
    // A Setup at 0 degrees turns nothing: it posts, and moves no axis.
    let mut j = turned(RotaryLetter::B);
    j.setups.truncate(1);
    j.setups[0].index_a = Some(360.0);
    let g = post(&j, &a).unwrap().files[0].clone();
    assert!(!g.lines().any(|l| word(l, 'A').is_some()), "{g}");
}

/// No block writes a second rotary axis, so its moves are refused.
#[test]
fn a_second_rotary_axis_is_refused() {
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let p = |x, b| AxisPos {
        xyz: Point3::new(x, 0.0, 5.0),
        a: Some(0.0),
        b: Some(b),
    };
    let r = one_pass(vec![Segment::Line {
        a: p(0.0, 0.0),
        b: p(1.0, 10.0),
        m,
    }]);
    let mut j = turned(RotaryLetter::A);
    j.setups.remove(0);
    j.setups[0].toolpaths = vec![toolpath("T", 1, r)];
    let e = refusal(post(&j, &with_mixins("a", "").unwrap()));
    assert!(e.contains("a second rotary axis"), "{e}");
}

/// A rotary axis in the list must be in the blocks that turn it: the axis
/// would stand still where the toolpath turns it.
#[test]
fn a_listed_rotary_axis_must_be_written() {
    let err = |letters: &str, extra: &str| with_mixins(letters, extra).unwrap_err().to_string();
    let e = err("", "[dialect]\nadd_axes = ['A']");
    assert!(
        e.contains("dialect.axes lists the rotary axis A, but nothing turns it"),
        "{e}"
    );
    let e = err("a", "[blocks.rapid]\nlines = ['G0 [X] [Y] [Z]']");
    assert!(e.contains("blocks.rapid does not write [A]"), "{e}");
    let e = err("a", "[blocks.first_rotary]\nlines = ['G1 [X] [F]']");
    assert!(e.contains("blocks.first_rotary does not write [A]"), "{e}");
    let e = err("a", "[dialect]\nremove_axes = ['A']");
    assert!(e.contains("rotary.enabled needs a rotary axis"), "{e}");
    // The second mixin's lines replace the first's.
    let e = err("ab", "");
    assert!(
        e.contains("lists the rotary axis A, but blocks.rapid does not write [A]"),
        "{e}"
    );
    // A post that writes both letters itself has both axes.
    let both = "[blocks.rapid]\nlines = ['G0 [X] [Y] [Z] [A] [B]']\n\
                [blocks.feed]\nlines = ['G1 [X] [Y] [Z] [A] [B] [F]']\n\
                [blocks.rotary]\nlines = ['G1 [X] [Y] [Z] [A] [B] [F]']\n\
                [blocks.rotary_index]\nlines = ['G0 A[INDEX_A] B[INDEX_B]']";
    let c = with_mixins("ab", both).unwrap();
    for (l, index) in [(RotaryLetter::A, "G0 A-90"), (RotaryLetter::B, "G0 B-90")] {
        let g = post(&turned(l), &c).unwrap().files[0].clone();
        assert!(g.lines().any(|x| x == index), "{g}");
    }
}

/// F in degrees per minute has no unit to convert, but a controller reads
/// it as inches per minute where a linear axis moves too: such a cut is
/// refused in an inch program, unless it is in inverse time (#88).
#[test]
fn an_inch_program_does_not_turn_and_move_in_degrees_per_minute() {
    let inch = "[output]\nunits = 'inch'\n[feed]\nrotary_method = ";
    let mut j = turned(RotaryLetter::A);
    j.setups.remove(0);
    let helix = one_pass(path(
        ax(0.0, 0.0, 10.0, Some(30.0)),
        &[(Motion::Cut, FeedRef::Cut, ax(5.0, 0.0, 10.0, Some(120.0)))],
    ));
    j.setups[0].toolpaths = vec![toolpath("T", 1, helix)];
    let degrees = with_mixins("a", &format!("{inch}'degrees'")).unwrap();
    let e = refusal(post(&j, &degrees));
    assert!(
        e.contains("toolpath \"T\"") && e.contains("needs feed.rotary_method = \"inverse_time\""),
        "{e}"
    );
    let inverse = with_mixins("a", &format!("{inch}'inverse_time'")).unwrap();
    let g = post(&j, &inverse).unwrap().files[0].clone();
    assert!(g.contains("\nG20\n") && g.contains("\nG93\n"), "{g}");
    // Turning alone is in degrees per minute, whatever the unit.
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let spin = one_pass(vec![Segment::Rotary {
        a: ax(0.0, 0.0, 20.0, Some(0.0)),
        b: ax(0.0, 0.0, 20.0, Some(90.0)),
        radius: 20.0,
        m,
    }]);
    j.setups[0].toolpaths = vec![toolpath("T", 1, spin)];
    let f = |g: &str| g.lines().find_map(|l| word(l, 'F'));
    let mm = with_mixins("a", "").unwrap();
    let a = f(&post(&j, &mm).unwrap().files[0]).unwrap();
    let b = f(&post(&j, &degrees).unwrap().files[0]).unwrap();
    assert!((a - b).abs() < 0.1, "{a} {b}");
}
