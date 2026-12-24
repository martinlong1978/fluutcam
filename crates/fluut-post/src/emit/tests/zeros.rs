// SPDX-License-Identifier: MIT OR Apache-2.0

//! Z zero in each work offset, for each tool (#180). The posted text is read
//! as the operator and the controller follow it: which tool the Z zero of
//! each work offset is for, and where each move in work coordinates goes.

use super::*;
use std::collections::BTreeMap;

/// The tool changes where the operator sets Z zero for each tool.
const BY_HAND: [(&str, Style); 5] = [
    ("fluut/linuxcnc", Style::OneFilePerTool),
    ("fluut/linuxcnc", Style::Pause),
    ("fluut/grbl", Style::Pause),
    ("fluut/grblhal", Style::M6TouchOff),
    ("fluut/gcode", Style::M6TouchOff),
];

/// Setups by their work offset and the tools of their toolpaths.
fn setups(list: &[(&str, &[u32])], style: Style, homed: bool) -> PostJob {
    let mut j = job(Vec::new());
    j.machine.tool_change = style;
    j.machine.homed = homed;
    j.machine.reprobe_z = true;
    j.machine.z_top = Some(0.0);
    j.setups = list
        .iter()
        .enumerate()
        .map(|(i, (offset, tools))| SetupJob {
            name: format!("Setup {}", i + 1),
            work_offset: (*offset).to_owned(),
            approach: (i > 0 && list[i - 1].0 != *offset).then_some(Approach::Top),
            toolpaths: tools
                .iter()
                .map(|t| toolpath(&format!("Cut {t}"), *t, pocket()))
                .collect(),
            ..SetupJob::default()
        })
        .collect();
    j
}

/// The number after `key` in `l`.
fn number_after(l: &str, key: &str) -> Option<u32> {
    let rest = &l[l.find(key)? + key.len()..];
    let end = rest.find(|c: char| !c.is_ascii_digit());
    rest[..end.unwrap_or(rest.len())].parse().ok()
}

/// The faults of one file: heights in a work offset whose Z zero is that of
/// another tool, and prompts that name another place or tool.
fn faults(file: &str, style: Style, zeroed: &mut BTreeMap<String, u32>) -> Vec<String> {
    let mut bad = Vec::new();
    let mut tool = 0;
    let mut offset = String::new();
    let whole = file.replace(")\n(", " ");
    let before = whole
        .lines()
        .find_map(|l| Some(l.split_once("Before you start: ")?.1));
    if let Some(list) = before {
        let t = number_after(list, "Z zero for T").unwrap();
        for o in ["G54", "G55"].into_iter().filter(|o| list.contains(o)) {
            zeroed.insert(o.to_owned(), t);
        }
    }
    for l in file.lines() {
        let code = l.split('(').next().unwrap().trim();
        if let Some(t) = number_after(l, "Set Z zero for T") {
            if t != tool || !l.contains(&format!("in {offset}:")) {
                bad.push(format!("`{l}` with T{tool} in {offset}"));
            }
            zeroed.insert(offset.clone(), tool);
        } else if code.is_empty() {
            // The first tool: the operator loads and zeroes it at the start.
            let first = number_after(l, "(Tool T").or_else(|| number_after(l, ": T"));
            if let Some(t) = first.filter(|_| tool == 0) {
                tool = t;
            }
        } else if let Some(t) = number_after(l, "Change to T") {
            tool = t;
        } else if ["G54", "G55"].contains(&code) {
            if offset.is_empty() && before.is_none() && tool != 0 {
                zeroed.insert(code.to_owned(), tool);
            }
            offset = code.to_owned();
        } else if code.contains("M6") {
            tool = number_after(code, "T").unwrap();
            assert_eq!(style, Style::M6TouchOff);
            zeroed.insert(offset.clone(), tool);
        } else if code.contains("G10 L20 P0") {
            zeroed.insert(offset.clone(), tool);
        } else if code.contains('Z')
            && !code.contains("G53")
            && !code.contains("G91")
            && zeroed.get(&offset) != Some(&tool)
        {
            let of = zeroed.get(&offset);
            bad.push(format!("`{l}` with T{tool} in {offset}, zeroed for {of:?}"));
        }
        // The first tool of a pause is named after the work offset.
        if style == Style::Pause && tool != 0 && zeroed.is_empty() && !offset.is_empty() {
            zeroed.insert(offset.clone(), tool);
        }
    }
    bad
}

fn all_faults(out: &PostOutput, style: Style) -> Vec<String> {
    let mut zeroed = BTreeMap::new();
    let files = out.files.iter();
    files.flat_map(|f| faults(f, style, &mut zeroed)).collect()
}

/// Every order of two Setups, and of three where the machine is not homed,
/// with one or two tools, in two work offsets.
#[test]
fn every_height_is_in_an_offset_zeroed_for_the_tool() {
    let mut kinds: Vec<(&str, &[u32])> = Vec::new();
    for o in ["G54", "G55"] {
        for t in [&[1][..], &[2], &[1, 2], &[2, 1]] {
            kinds.push((o, t));
        }
    }
    for (id, style) in BY_HAND {
        let cp = builtin(id, "");
        for homed in [true, false] {
            for a in &kinds {
                for b in &kinds {
                    for c in std::iter::once(None).chain(kinds.iter().filter(|_| !homed).map(Some))
                    {
                        let list: Vec<_> = [Some(a), Some(b), c]
                            .into_iter()
                            .flatten()
                            .copied()
                            .collect();
                        let mut j = setups(&list, style, homed);
                        j.machine.park_at_end = true;
                        let out = post(&j, &cp).unwrap();
                        let bad = all_faults(&out, style);
                        assert!(
                            bad.is_empty(),
                            "{id} {style:?} homed {homed} {list:?}: {bad:#?}\n{}",
                            out.files.join("\n----\n")
                        );
                    }
                }
            }
        }
    }
}

/// The program of the issue: T2 cuts in `G54`, and then in `G55`.
const TWO: [(&str, &[u32]); 2] = [("G54", &[1, 2]), ("G55", &[2])];

/// The lines from the end of the first Setup to the first cut of the second.
fn way(j: &PostJob, id: &str) -> Vec<String> {
    let out = post(j, &builtin(id, "")).unwrap();
    let l = lines(&out);
    let at = l.iter().position(|l| *l == "(Setup 2)").unwrap();
    let end = l[at..].iter().position(|l| l.starts_with("G1")).unwrap();
    l[at - 2..at + end]
        .iter()
        .map(|l| (*l).to_owned())
        .collect()
}

#[test]
fn the_program_stops_for_z_zero_in_another_work_offset() {
    let j = setups(&TWO, Style::Pause, true);
    let zero = "M0 (Set Z zero for T2 in G55: flat 2)";
    assert_eq!(
        way(&j, "fluut/grbl"),
        [
            "M5",
            "G53 G0 Z0",
            "(Setup 2)",
            "G55",
            zero,
            "S12000 M3",
            "(Cut 2)",
            "G53 G0 Z0",
            "G0 X0 Y0",
            "G0 Z10",
            "G0 Z5"
        ]
    );
    // Not homed: up in the offset before, and up in the new one after the
    // stop only.
    let j = setups(&TWO, Style::Pause, false);
    assert_eq!(
        way(&j, "fluut/grbl"),
        [
            "M5",
            "G0 Z5",
            "(Setup 2)",
            "G55",
            zero,
            "S12000 M3",
            "(Cut 2)",
            "G0 Z10",
            "G0 X0 Y0",
            "G0 Z5"
        ]
    );
}

/// The plate lies at X and Y of the first work offset.
#[test]
fn the_touch_plate_is_for_the_first_work_offset() {
    let mut j = setups(
        &[("G54", &[1, 2]), ("G55", &[2, 1]), ("G54", &[1])],
        Style::Pause,
        true,
    );
    j.machine.touch_plate = Some(plate());
    let out = post(&j, &builtin("fluut/grbl", "")).unwrap();
    let mut offset = "";
    let mut asked = Vec::new();
    for l in lines(&out) {
        match l {
            "G54" | "G55" => offset = l,
            _ if l.contains("G38.2") => asked.push((offset, "probe")),
            _ if l.contains("Set Z zero") => asked.push((offset, "stop")),
            _ => {}
        }
    }
    let want = [
        ("G54", "probe"),
        ("G55", "stop"),
        ("G55", "stop"),
        ("G54", "probe"),
    ];
    assert_eq!(asked, want);
    let w = |w: &&PostWarning| w.kind == WarningKind::ProbesAsPrompts;
    let w = out.warnings.iter().find(w).unwrap();
    assert!(w.details()[0].contains("first work offset"), "{w:?}");
    assert!(all_faults(&out, Style::Pause).is_empty());
}

/// Each file says which work offsets need a zero for its tool, and a warning
/// names the tools that need more than one.
#[test]
fn a_file_of_one_tool_names_its_work_offsets() {
    let j = setups(&TWO, Style::OneFilePerTool, false);
    let out = post(&j, &builtin("fluut/gcode", "")).unwrap();
    let says = |k: usize, t: &str| out.files[k].contains(&format!("(Before you start: {t})\n"));
    assert!(says(0, "set Z zero for T1 in G54"), "{}", out.files[0]);
    assert!(
        says(1, "set Z zero for T2 in G54 and G55"),
        "{}",
        out.files[1]
    );
    let w = |w: &&PostWarning| w.kind == WarningKind::ZeroInEachOffset;
    let w: Vec<_> = out.warnings.iter().filter(w).collect();
    assert_eq!(w.len(), 1);
    let detail = &w[0].details()[0];
    assert!(detail.contains("Z zero for T2 in G54 and G55"), "{detail}");
    // One work offset: nothing to say.
    let j = setups(
        &[("G55", &[1, 2]), ("G55", &[2])],
        Style::OneFilePerTool,
        false,
    );
    let out = post(&j, &builtin("fluut/gcode", "")).unwrap();
    assert!(!out.files.concat().contains("Before you start"));
    assert!(
        out.warnings
            .iter()
            .all(|w| w.kind != WarningKind::ZeroInEachOffset)
    );
}

/// A stored length holds in every work offset: no stop, and no other line
/// than the work offset itself.
#[test]
fn a_stored_length_needs_no_new_zero() {
    for (id, style) in [
        ("fluut/linuxcnc", Style::M6ToolTable),
        ("fluut/linuxcnc", Style::M6TouchOff),
        ("fluut/linuxcnc", Style::Pause),
        ("fluut/masso", Style::M6ToolTable),
        ("fluut/reprap", Style::M6ToolTable),
    ] {
        for homed in [true, false] {
            let mut j = setups(&TWO, style, homed);
            j.machine.reprobe_z = false;
            let out = post(&j, &builtin(id, "")).unwrap();
            let f = &out.files[0];
            assert!(!f.contains("Z zero"), "{id} {style:?}\n{f}");
            let g55 = f.find("G55").unwrap();
            assert!(!f[g55..].contains("M0"), "{id} {style:?}\n{f}");
        }
    }
}

/// The part must not turn at a height that the program does not know.
#[test]
fn a_turn_waits_for_the_zero_of_the_new_offset() {
    let mut j = setups(&TWO, Style::Pause, false);
    for (s, a) in j.setups.iter_mut().zip([0.0, 90.0]) {
        s.kind = SetupKind::Indexed;
        s.index_a = Some(a);
        s.turn_z = Some(42.5);
    }
    let l = way(&j, "fluut/linuxcnc-4x");
    let at = |t: &str| {
        l.iter()
            .position(|l| l.starts_with(t))
            .unwrap_or_else(|| panic!("{t}: {l:#?}"))
    };
    assert!(at("G55") < at("M0 (Set Z zero"));
    assert!(at("M0 (Set Z zero") < at("G0 Z42.5"));
    assert_eq!(at("G0 Z42.5") + 1, at("G0 A90"), "{l:#?}");
}

/// A post whose program cannot ask for the zero is refused.
#[test]
fn a_post_that_cannot_ask_is_refused() {
    let j = setups(&TWO, Style::M6TouchOff, false);
    let e = post(
        &j,
        &builtin(
            "fluut/gcode",
            "[tool_change]\nstyles = ['m6_touch_off']\n[blocks.tool_probe]\nmode = 'remove'\n",
        ),
    )
    .unwrap_err();
    let e = e.to_string();
    assert!(
        e.contains("T2") && e.contains("G55") && e.contains("tool_probe"),
        "{e}"
    );
}

/// The prompt of the controller with dialogs names the work offset too.
#[test]
fn the_dialog_names_the_work_offset() {
    let j = setups(&TWO, Style::Pause, false);
    let out = post(&j, &builtin("fluut/reprap", "")).unwrap();
    for o in ["G54", "G55"] {
        let text = format!("Jog T2 down to Z zero of {o}, then press OK");
        assert_eq!(out.files[0].matches(&text).count(), 1, "{}", out.files[0]);
    }
}

/// Two Setups in G54, the zero of the second set again at a stop at the end
/// of the first or at the start of the second.
fn zero_again(at_end: bool, second: u32, style: Style) -> PostJob {
    let mut j = setups(&[("G54", &[1]), ("G54", &[second])], style, true);
    j.setups[1].new_zero = true;
    let stop = toolpath(
        "Stop",
        1,
        one_pass(vec![Segment::Marker {
            kind: MarkerKind::Stop,
        }]),
    );
    if at_end {
        j.setups[0].toolpaths.push(stop);
    } else {
        j.setups[1].toolpaths.insert(0, stop);
    }
    j
}

/// The stop where a work zero is set again says so, with the spindle off
/// (#194). Before a stop that begins the Setup, the tool goes up in the old
/// zero only.
#[test]
fn the_stop_for_a_new_zero_names_it() {
    let cp = builtin("fluut/linuxcnc", "");
    for at_end in [true, false] {
        let out = post(&zero_again(at_end, 1, Style::M6ToolTable), &cp).unwrap();
        let text = &out.files[0];
        let asks = "(Set the work zero of G54 for Setup 2)\nM0\n";
        let (before, after) = text.split_once(asks).expect(text);
        assert!(before.trim_end().ends_with("M5"), "{text}");
        assert_eq!(text.matches("Set the work zero").count(), 1, "{text}");
        assert!(after.contains("M3"), "{text}");
        if !at_end {
            assert!(before.contains("G53 G0 Z0\n"), "{text}");
        }
        // A stop for something else says nothing.
        let mut j = zero_again(at_end, 1, Style::M6ToolTable);
        j.setups[1].new_zero = false;
        let out = post(&j, &cp).unwrap();
        assert!(!out.files[0].contains("Set the work zero"));
    }
}

/// A post that cannot stop cannot write a program that needs a stop.
#[test]
fn a_new_zero_needs_a_post_that_stops() {
    let mut cp = builtin("fluut/linuxcnc", "");
    cp.blocks.remove("manual_nc");
    let e = post(&zero_again(true, 1, Style::M6ToolTable), &cp).unwrap_err();
    let e = e.to_string();
    assert!(e.contains("\"Setup 2\"") && e.contains("G54"), "{e}");
}

/// The touch plate has a place in the first zero of the program only.
#[test]
fn the_touch_plate_is_not_used_after_a_new_zero() {
    let cp = builtin("fluut/linuxcnc", "");
    for new_zero in [false, true] {
        let mut j = zero_again(true, 2, Style::Pause);
        j.setups[1].new_zero = new_zero;
        j.machine.touch_plate = Some(plate());
        let out = post(&j, &cp).unwrap();
        assert_eq!(
            out.files[0].contains("G38.2"),
            !new_zero,
            "{}",
            out.files[0]
        );
    }
}
