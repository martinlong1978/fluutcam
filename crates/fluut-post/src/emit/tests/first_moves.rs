// SPDX-License-Identifier: MIT OR Apache-2.0

//! The first move of a tool that may be anywhere (#170), on a machine that is
//! homed and on one that is not (#172). The posted text is read as a
//! controller reads it, with the tool on the stock, right beside a clamp.

use super::*;

/// Machine Z0 is this high above the work zero, mm.
const TOP: f64 = 120.0;
/// Every toolpath starts at this height, above the clamps.
const START: f64 = 10.0;

/// A clamp from X20 to X40, Y-20 to Y20, up to Z8.
fn in_clamp(p: [f64; 3]) -> bool {
    p[0] > 20.0 && p[0] < 40.0 && p[1] > -20.0 && p[1] < 20.0 && p[2] < 8.0
}

/// Runs `text` with the tool at `from`, and puts it back there after every
/// tool change and stop, as an operator may. The faults of the way: a move
/// through the clamp, and a first move that is not along Z alone.
fn faults(text: &str, from: [f64; 3]) -> Vec<String> {
    let mut at = from;
    let mut lost = true;
    let mut incremental = false;
    let mut bad = Vec::new();
    for l in text.lines().filter(|l| !l.starts_with('(')) {
        let code = l.split('(').next().unwrap();
        let words: Vec<(&str, f64)> = code
            .split_whitespace()
            .filter_map(|w| Some((&w[..1], w[1..].parse().ok()?)))
            .collect();
        let has = |c: &str, v: f64| words.contains(&(c, v));
        incremental = (incremental || has("G", 91.0)) && !has("G", 90.0);
        if has("G", 28.0) || has("G", 30.0) || has("G", 10.0) {
            continue;
        }
        if has("M", 0.0) || has("M", 1.0) || has("M", 6.0) {
            (at, lost) = (from, true);
            continue;
        }
        let mut to = at;
        let mut moves = false;
        for (c, v) in &words {
            let Some(k) = ["X", "Y", "Z"].iter().position(|x| x == c) else {
                continue;
            };
            moves = true;
            to[k] = if has("G", 53.0) && k == 2 {
                TOP + v
            } else if incremental {
                at[k] + v
            } else {
                *v
            };
        }
        if !moves {
            continue;
        }
        if lost && (to[0], to[1]) != (at[0], at[1]) {
            bad.push(format!("`{l}` goes across first"));
        }
        lost = false;
        let hits = (0..=200).any(|i| {
            let t = f64::from(i) / 200.0;
            in_clamp(std::array::from_fn(|k| at[k] + (to[k] - at[k]) * t))
        });
        if hits {
            bad.push(format!("`{l}` goes through the clamp"));
        }
        at = to;
    }
    bad
}

/// Two tools, a stop between two toolpaths of the second, and each toolpath
/// at the other side of the clamp from where the tool is left.
fn beside_a_clamp(style: Style, homed: bool) -> PostJob {
    let stop = one_pass(vec![Segment::Marker {
        kind: MarkerKind::Stop,
    }]);
    let mut j = job(vec![
        toolpath("A", 1, pocket()),
        toolpath("B", 2, pocket()),
        toolpath("Stop", 2, stop),
        toolpath("C", 2, pocket()),
    ]);
    j.machine.tool_change = style;
    j.machine.homed = homed;
    j.machine.z_top = Some(0.0);
    j
}

#[test]
fn the_tool_goes_up_before_it_goes_across() {
    // On the stock beside the clamp, and high above everything.
    for from in [[45.0, 0.0, 0.5], [45.0, 0.0, 90.0]] {
        for (id, styles) in [
            (
                "fluut/linuxcnc",
                &[
                    Style::M6ToolTable,
                    Style::M6TouchOff,
                    Style::Pause,
                    Style::OneFilePerTool,
                ][..],
            ),
            ("fluut/grbl", &[Style::Pause, Style::OneFilePerTool][..]),
            // No G53: always in work coordinates.
            ("fluut/reprap", &[Style::Pause, Style::OneFilePerTool][..]),
        ] {
            for &style in styles {
                for homed in [true, false] {
                    let j = beside_a_clamp(style, homed);
                    let out = post(&j, &builtin(id, "")).unwrap();
                    for f in &out.files {
                        let bad = faults(f, from);
                        assert!(
                            bad.is_empty(),
                            "{id}, {style:?}, homed {homed}, from {from:?}: {bad:#?}\n{f}"
                        );
                    }
                }
            }
        }
    }
}

/// The check above finds the fault of the programs before #170.
#[test]
fn the_check_finds_a_first_move_on_a_slope() {
    let bad = faults("G0 X0 Y0 Z10\nG0 Z5\n", [45.0, 0.0, 0.5]);
    assert_eq!(
        bad,
        [
            "`G0 X0 Y0 Z10` goes across first",
            "`G0 X0 Y0 Z10` goes through the clamp"
        ]
    );
}

/// A homed machine goes to its top, across there and down; the others go
/// along Z to the height the toolpath starts at, across, and on. A tool that
/// stands higher than that comes straight down to it.
#[test]
fn the_first_moves_of_a_toolpath() {
    let way = |homed| {
        let j = beside_a_clamp(Style::OneFilePerTool, homed);
        let out = post(&j, &builtin("fluut/grbl", "")).unwrap();
        from_line(&lines(&out), "(A)", 5)[1..]
            .iter()
            .map(|l| (*l).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(way(true), ["G53 G0 Z0", "G0 X0 Y0", "G0 Z10", "G0 Z5"]);
    assert_eq!(
        way(false),
        ["G0 Z10", "G0 X0 Y0", "G0 Z5", "G1 Z-1 F300"],
        "start {START}"
    );
}

/// The turn to the index angle at the start of a program waits for the rise,
/// and the rise for the tool where its length is known only after `M6`.
#[test]
fn the_first_turn_waits_for_the_rise() {
    let run = |style, homed| {
        let mut j = beside_a_clamp(style, homed);
        j.setups[0].kind = SetupKind::Indexed;
        j.setups[0].index_a = Some(90.0);
        j.setups[0].turn_z = Some(42.5);
        let out = post(&j, &builtin("fluut/linuxcnc-4x", "")).unwrap();
        let l = lines(&out);
        let i = l.iter().position(|x| *x == "G0 A90").unwrap();
        let m6 = l.iter().position(|x| *x == "T1 M6");
        (l[i - 1].to_owned(), m6.is_some_and(|m| m < i))
    };
    let top = "G53 G0 Z0".to_owned();
    let over = "G0 Z42.5".to_owned();
    assert_eq!(run(Style::M6ToolTable, true), (top.clone(), false));
    assert_eq!(run(Style::M6ToolTable, false), (over.clone(), true));
    assert_eq!(run(Style::Pause, true), (top, false));
    assert_eq!(run(Style::Pause, false), (over, false));
}

/// Where a stop comes before the first tool of an indexed Setup, a program
/// that cannot raise the tool says that you must do it (#206).
#[test]
fn a_turn_before_a_stop_says_to_raise_the_tool() {
    let told = |style, homed, stop: Option<bool>| {
        let mut j = beside_a_clamp(style, homed);
        j.setups[0].kind = SetupKind::Indexed;
        j.setups[0].index_a = Some(90.0);
        j.setups[0].turn_z = Some(42.5);
        if let Some(first) = stop {
            let mut t = j.setups[0].toolpaths[2].clone();
            t.result = one_pass(vec![Segment::Marker {
                kind: MarkerKind::Stop,
            }]);
            let at = if first { 0 } else { 1 };
            j.setups[0].toolpaths.insert(at, t);
        }
        let out = post(&j, &builtin("fluut/linuxcnc-4x", "")).unwrap();
        let mut found = out.warnings.iter();
        found.any(|w| w.kind.id() == "turns_before_rise")
    };
    for style in [Style::M6ToolTable, Style::Pause] {
        for homed in [true, false] {
            for stop in [None, Some(false), Some(true)] {
                let want = style == Style::M6ToolTable && !homed && stop == Some(true);
                let got = told(style, homed, stop);
                assert_eq!(got, want, "{style:?}, homed {homed}, stop first {stop:?}");
            }
        }
    }
}

/// A program for a machine that is not homed has no move in machine
/// coordinates, whatever writes it; the others say so at the top (#172).
#[test]
fn machine_coordinates_need_a_homed_machine() {
    let codes = |f: &str| {
        f.lines()
            .filter(|l| !l.starts_with('('))
            .filter(|l| ["G53", "G28", "G30"].iter().any(|c| l.contains(c)))
            .count()
    };
    for (id, _) in crate::builtin::BUILTIN_POSTS {
        for style in Style::ALL {
            for homed in [true, false] {
                let mut j = beside_a_clamp(style, homed);
                j.machine.park_at_end = true;
                j.machine.touch_plate = Some(plate());
                let next = SetupJob {
                    approach: Some(Approach::Top),
                    ..j.setups[0].clone()
                };
                j.setups.push(next);
                let Ok(cp) = std::panic::catch_unwind(|| builtin(id, "")) else {
                    continue; // a mixin
                };
                let Ok(out) = post(&j, &cp) else {
                    continue; // a style the post has not
                };
                let told = out
                    .warnings
                    .iter()
                    .any(|w| w.kind == WarningKind::MachineCoordinates);
                let any = out.files.iter().any(|f| codes(f) > 0);
                assert_eq!(told, any, "{id} {style:?}: {:?}", out.warnings);
                assert!(homed || !any, "{id} {style:?}:\n{}", out.files[0]);
                for f in &out.files {
                    let top = f.replace(")\n(", " ").replace("\n; ", " ");
                    assert_eq!(
                        top.contains("home the machine before you run this"),
                        codes(f) > 0,
                        "{id} {style:?}:\n{f}"
                    );
                }
            }
        }
    }
}

/// A typed code or a block of a post of one's own that moves in machine
/// coordinates stops the posting where the machine is not homed.
#[test]
fn a_typed_machine_move_is_refused_where_the_machine_is_not_homed() {
    for typed in ["G53 G0 Z0", "g28", "G91 G30 Z0 (up)", "N5G0G53Z0"] {
        let mut j = beside_a_clamp(Style::Pause, false);
        j.setups[0].toolpaths[2].result = one_pass(vec![Segment::Marker {
            kind: MarkerKind::PassThrough(typed.into()),
        }]);
        let e = post(&j, &builtin("fluut/gcode", "")).unwrap_err();
        let d = dialect_error(&e);
        assert!(
            d.groups[0].why.contains("the machine is not homed"),
            "{typed}: {}",
            d.groups[0].why
        );
        j.machine.homed = true;
        let out = post(&j, &builtin("fluut/gcode", "")).unwrap();
        assert!(out.files[0].contains("home the machine before you run this"));
    }
    // A comment is no move.
    let mut j = beside_a_clamp(Style::Pause, false);
    j.setups[0].toolpaths[2].result = one_pass(vec![Segment::Marker {
        kind: MarkerKind::PassThrough("M5 (then G53 by hand) ; or G28".into()),
    }]);
    post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
}

/// The lines of the map are those of the text, below the comment at the top.
#[test]
fn the_line_map_counts_the_comment_at_the_top() {
    let out = post(
        &beside_a_clamp(Style::OneFilePerTool, true),
        &builtin("fluut/grbl", ""),
    )
    .unwrap();
    assert!(out.line_map.iter().any(|e| e.file == 1));
    for e in &out.line_map {
        let l = out.files[e.file].lines().nth(e.line).unwrap();
        assert!(l.starts_with('G'), "{l}");
    }
}

/// Without the top of the machine, the way to a touch plate is not safe with
/// a new tool: the operator sets Z zero.
#[test]
fn a_touch_plate_needs_a_homed_machine() {
    let mut j = beside_a_clamp(Style::Pause, false);
    j.machine.touch_plate = Some(plate());
    let out = post(&j, &builtin("fluut/grbl", "")).unwrap();
    let f = &out.files[0];
    assert!(!f.contains("G38.2") && f.contains("Set Z zero"), "{f}");
    let w = |w: &&PostWarning| w.kind == WarningKind::ProbesAsPrompts;
    let w = out.warnings.iter().find(w).unwrap();
    assert!(w.details()[0].contains("not set as homed"), "{w:?}");
}

/// Each file of a program says which one it is; a single file does not
/// (#182). The files of a long program count too.
#[test]
fn each_file_says_which_one_it_is() {
    let j = beside_a_clamp(Style::OneFilePerTool, true);
    let split = "[output]\nmax_file_size = 100\n";
    for (style, extra) in [(Style::OneFilePerTool, ""), (Style::Pause, split)] {
        let mut j = j.clone();
        j.machine.tool_change = style;
        let out = post(&j, &builtin("fluut/grbl", extra)).unwrap();
        let n = out.files.len();
        assert!(n > 1);
        for (k, f) in out.files.iter().enumerate() {
            let text = format!("(File {} of {n})\n", k + 1);
            assert_eq!(f.matches("(File ").count(), 1, "{f}");
            assert!(f.contains(&text), "{f}");
        }
    }
    let mut j = j;
    j.machine.tool_change = Style::Pause;
    let out = post(&j, &builtin("fluut/grbl", "")).unwrap();
    assert!(!out.files[0].contains("(File "));
}

/// The moves of the ways to another work offset that are not straight up,
/// across or straight down, in this order. The tool rises before the offset
/// changes, unless a stop or a tool change came last; after one of those it
/// rises first.
fn slopes(text: &str) -> Vec<String> {
    #[derive(PartialEq, Clone, Copy, Debug)]
    enum At {
        Cut,
        Up,
        Across,
    }
    let mut at = At::Up;
    let mut offset = "";
    let mut bad = Vec::new();
    let mut lost = true;
    for l in text.lines().filter(|l| !l.starts_with('(')) {
        let code = l.split('(').next().unwrap().trim();
        if ["G54", "G55"].contains(&code) {
            if !offset.is_empty() && offset != code && at != At::Up && !lost {
                bad.push(format!("`{l}` with the tool down"));
            }
            offset = code;
            continue;
        }
        let word = |c: &str| code.split_whitespace().any(|w| w.starts_with(c));
        if ["M0", "M6"]
            .iter()
            .any(|m| code.split_whitespace().any(|w| w == *m))
        {
            (at, lost) = (At::Cut, true);
            continue;
        }
        let (across, z) = (word("X") || word("Y") || word("A"), word("Z"));
        if !across && !z {
            continue;
        }
        let rapid = code.starts_with("G0") || code.contains("G53") || code.contains("G43");
        match at {
            _ if lost && across => bad.push(format!("`{l}` goes across first")),
            At::Up | At::Across if across && z => bad.push(format!("`{l}` is a slope")),
            _ => {}
        }
        lost = false;
        at = match (across, at) {
            (false, At::Cut | At::Up) if rapid => At::Up,
            (true, At::Up) => At::Across,
            _ => At::Cut,
        };
    }
    bad
}

/// Another work offset is reached up, across and down, also where no Setup
/// has fixtures (#195): FluutCAM does not know how far apart the zeros are,
/// nor what lies between.
#[test]
fn the_way_to_another_work_offset_is_never_a_slope() {
    let mut seen = 0;
    for id in [
        "fluut/linuxcnc",
        "fluut/grbl",
        "fluut/grblhal",
        "fluut/gcode",
    ] {
        for style in Style::ALL {
            for homed in [true, false] {
                for second in [1, 2] {
                    let mut far = toolpath("B", second, pocket());
                    far.safe_z = START;
                    let mut j = job(vec![toolpath("A", 1, pocket())]);
                    j.machine.tool_change = style;
                    j.machine.homed = homed;
                    j.machine.z_top = Some(0.0);
                    j.setups.push(SetupJob {
                        name: "Other".into(),
                        work_offset: "G55".into(),
                        approach: None,
                        toolpaths: vec![far],
                        ..SetupJob::default()
                    });
                    let Ok(out) = post(&j, &builtin(id, "")) else {
                        continue; // a style the post has not
                    };
                    let what = format!("{id} {style:?} homed {homed} T{second}");
                    for f in &out.files {
                        let bad = slopes(f);
                        assert!(bad.is_empty(), "{what}: {bad:?}\n{f}");
                    }
                    let told = out
                        .warnings
                        .iter()
                        .any(|w| w.kind == WarningKind::RetractsInWorkCoordinates);
                    assert_eq!(told, !homed, "{what}: {:?}", out.warnings);
                    seen += 1;
                    // The same offset again needs no retract.
                    j.setups[1].work_offset = "G54".into();
                    let f = post(&j, &builtin(id, "")).unwrap().files.concat();
                    let after = f.split("G54").nth(2).unwrap();
                    assert!(second == 2 || !after.contains("G53"), "{what}:\n{f}");
                }
            }
        }
    }
    assert!(seen >= 40, "{seen}");
}

/// An indexed Setup turns the part after the rise and before the way across,
/// at the higher of its turn height and the height of the rise.
#[test]
fn a_turn_in_another_work_offset_comes_after_the_rise() {
    for homed in [true, false] {
        let mut j = job(vec![toolpath("A", 1, pocket())]);
        j.machine.tool_change = Style::M6ToolTable;
        j.machine.homed = homed;
        j.machine.z_top = Some(0.0);
        j.machine.has_rotary = true;
        j.setups[0].toolpaths[0].safe_z = 40.0;
        j.setups.push(SetupJob {
            kind: SetupKind::Indexed,
            work_offset: "G55".into(),
            index_a: Some(90.0),
            turn_z: Some(30.0),
            toolpaths: vec![toolpath("B", 1, pocket())],
            ..SetupJob::default()
        });
        let f = &post(&j, &builtin("fluut/linuxcnc-4x", "")).unwrap().files[0];
        let bad = slopes(f);
        assert!(bad.is_empty(), "{bad:?}\n{f}");
        assert!(!f.contains("Z30"), "no way down before the turn:\n{f}");
    }
}

/// After a Setup that only says something the tool is still up. Its Z in the
/// offset of that Setup is not known, so it does not move there.
#[test]
fn a_setup_without_moves_needs_no_second_rise() {
    let note = one_pass(vec![Segment::Marker {
        kind: MarkerKind::Comment("Look".into()),
    }]);
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    j.machine.tool_change = Style::M6ToolTable;
    j.machine.homed = false;
    for (offset, tp) in [("G55", note), ("G56", pocket())] {
        j.setups.push(SetupJob {
            work_offset: offset.into(),
            toolpaths: vec![toolpath("B", 1, tp)],
            ..SetupJob::default()
        });
    }
    let f = &post(&j, &builtin("fluut/linuxcnc", "")).unwrap().files[0];
    let between = f.split("G55").nth(1).unwrap().split("G56").next().unwrap();
    assert!(!between.contains("G0"), "{f}");
    let after = f.split("G56").nth(1).unwrap();
    let first = after.lines().find(|l| l.starts_with("G0")).unwrap();
    assert!(!first.contains('Z') && first.contains('X'), "{f}");
}
