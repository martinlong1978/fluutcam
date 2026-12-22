// SPDX-License-Identifier: MIT OR Apache-2.0

//! Golden output and declarations of the grblHAL and FluidNC posts (#37,
//! D18). Grbl's own are with the other first posts.

use super::{fallbacks, golden, golden_job, golden_styled, passes_its_dialect, reference};
use fluut_model::MemStore;
use fluut_model::machine::ToolChangeStyle as S;
use fluut_model::{DefRef, machine::ToolChangeStyle};
use fluut_post::builtin::builtin_store;
use fluut_post::post::{
    ArcPlane as P, CommentStyle as C, CoolantKind as K, LengthMethod, OptionalStopMethod as M,
};
use fluut_post::{Post, PostOutput, post, resolve_post};

const SIX: [&str; 6] = ["G54", "G55", "G56", "G57", "G58", "G59"];
const NINE: [&str; 9] = [
    "G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3",
];

fn load(store: &MemStore, id: &str) -> fluut_post::post::Post {
    let r = resolve_post(store, &DefRef::parse(id).unwrap(), None).unwrap();
    Post::load(&r).unwrap().post
}

#[test]
fn grblhal_family_declarations() {
    let s = builtin_store();
    for id in ["fluut/grblhal", "fluut/grblhal-4x"] {
        let p = load(&s, id);
        assert_eq!(p.work_offsets.codes, SIX, "{id}");
        assert_eq!(p.output.max_line_length, 256, "{id}");
        assert_eq!(p.line_numbering.maximum, 9_999_999, "{id}");
        assert_eq!(p.optional_stop.method, M::Native, "{id}");
        for c in ["drill", "spot", "peck", "chip_break", "point", "end"] {
            assert!(p.declares_block(&format!("cycle_{c}")), "{id}: {c}");
        }
        // In the parser but not in the wiki's list (D18), so not used.
        for c in ["ream", "bore", "tap"] {
            assert!(!p.declares_block(&format!("cycle_{c}")), "{id}: {c}");
        }
    }
    for id in ["fluut/fluidnc", "fluut/fluidnc-4x"] {
        let p = load(&s, id);
        assert_eq!(p.work_offsets.codes, NINE, "{id}");
        assert_eq!(p.output.max_line_length, 255, "{id}");
        assert_eq!(p.line_numbering.maximum, 99_999, "{id}");
        assert_eq!(p.optional_stop.method, M::Stop, "{id}");
        for c in ["drill", "spot", "peck", "chip_break", "ream", "bore", "tap"] {
            assert!(!p.declares_block(&format!("cycle_{c}")), "{id}: {c}");
        }
    }
    for (id, axes) in [
        ("fluut/grblhal", "XYZ"),
        ("fluut/grblhal-4x", "XYZA"),
        ("fluut/fluidnc", "XYZ"),
        ("fluut/fluidnc-4x", "XYZA"),
    ] {
        let p = load(&s, id);
        assert_eq!(p.axes().join(""), axes, "{id}");
        assert_eq!(
            p.tool_change.styles,
            [S::OneFilePerTool, S::Pause, S::M6TouchOff],
            "{id}"
        );
        assert!(!p.tool_change.m6_note.is_empty(), "{id}");
        // No stored tool length is assumed.
        assert_eq!(p.tool_length.method, LengthMethod::G431, "{id}");
        assert!(!p.tool_length.touch_off_g43, "{id}");
        assert_eq!(p.coolant.kinds, [K::Flood], "{id}");
        assert_eq!(p.helix.planes, [P::XY, P::XZ, P::YZ], "{id}");
        assert!(p.path_control.codes.is_empty(), "{id}");
        assert!(p.machine_moves.g53 && p.probe.g38_2, "{id}");
        assert_eq!(p.comments.styles, [C::Parentheses, C::Semicolon], "{id}");
        assert!(!p.comments.nesting, "{id}");
    }
}

fn reference_output(store: &MemStore, id: &str, style: ToolChangeStyle) -> PostOutput {
    let (cp, job) = reference(store, id, |j| j.machine.tool_change = style);
    let out = post(&job, &cp).unwrap_or_else(|e| panic!("{id}: {e}"));
    for f in &out.files {
        passes_its_dialect(id, &cp, f);
    }
    out
}

#[test]
fn grblhal() {
    golden("grblhal", &builtin_store(), "fluut/grblhal");
}

#[test]
fn grblhal_pause() {
    golden_styled("grblhal-pause", &builtin_store(), "fluut/grblhal", S::Pause);
}

#[test]
fn grblhal_4x() {
    golden("grblhal-4x", &builtin_store(), "fluut/grblhal-4x");
}

#[test]
fn fluidnc() {
    golden("fluidnc", &builtin_store(), "fluut/fluidnc");
}

#[test]
fn fluidnc_pause() {
    golden_styled("fluidnc-pause", &builtin_store(), "fluut/fluidnc", S::Pause);
}

#[test]
fn fluidnc_4x() {
    golden("fluidnc-4x", &builtin_store(), "fluut/fluidnc-4x");
}

/// With a touch off, each tool is changed with M6, and no stored length is
/// applied or cancelled.
#[test]
fn m6_touch_off_writes_no_length_code() {
    let s = builtin_store();
    for id in ["fluut/grblhal", "fluut/fluidnc"] {
        let out = reference_output(&s, id, S::M6TouchOff);
        let text = out.files.join("");
        assert!(text.contains(" M6\n"), "{id}");
        for code in ["G43", "G49"] {
            assert!(!text.contains(code), "{id}: {code}");
        }
    }
}

/// Canned cycles leave no cycle code on FluidNC: they are moves.
#[test]
fn fluidnc_cycles_are_moves() {
    let s = builtin_store();
    let out = reference_output(&s, "fluut/fluidnc", S::Pause);
    let text = out.files.join("");
    for code in ["G73", "G80", "G81", "G82", "G83", "G98", "G99"] {
        assert!(
            !text
                .lines()
                .flat_map(|l| l.split_whitespace())
                .any(|w| w == code),
            "{code}"
        );
    }
}

/// In inverse time and out of it again, grbl keeps no feed: the next cut in
/// G94 states its own (FluidNC and grblHAL refuse one without).
#[test]
fn a_cut_after_inverse_time_states_its_feed() {
    let s = builtin_store();
    for id in ["fluut/grblhal-4x", "fluut/fluidnc-4x"] {
        let out = reference_output(&s, id, S::Pause);
        let text = out.files.join("");
        assert!(text.contains("\nG93\n"), "{id}");
        let mut owed = false;
        let mut inverse = false;
        for l in text.lines() {
            let words: Vec<&str> = l.split_whitespace().collect();
            let has = |w: &str| words.contains(&w);
            if has("G93") {
                inverse = true;
            }
            if has("G94") {
                owed |= inverse;
                inverse = false;
            }
            let cuts = ["G1", "G2", "G3"].iter().any(|g| has(g));
            let cycle = ["G73", "G81", "G82", "G83"].iter().any(|g| has(g));
            if owed && (cuts || cycle) {
                assert!(words.iter().any(|w| w.starts_with('F')), "{id}: {l:?}");
                owed = false;
            }
        }
    }
}

/// What depends on the controller's build or settings is off, and a
/// machine or a post of one's own switches it on (the wiki gives the keys).
#[test]
fn grblhal_opt_ins() {
    let mut s = builtin_store();
    s.insert_toml(
        "id = 'test/hal'\nversion = '1.0'\nextends = 'fluut/grblhal@1'\n\
         [coolant]\nkinds = ['flood', 'mist']\n\
         [dialect]\nadd_m_codes = ['M7']\nadd_words = ['Q', 'H']\n\
         add_integer_words = ['H']\n\
         [work_offsets]\ncodes = ['G54', 'G55', 'G56', 'G57', 'G58', 'G59', 'G59.1']\n\
         [tool_length]\nmethod = 'g43_h'\n\
         [blocks.tool_length]\nlines = [{ id = 'length', line = 'G43 H[T]' }]\n\
         [tool_change]\nstyles = ['one_file_per_tool', 'pause', 'm6_touch_off', \
         'm6_tool_table']\n",
    )
    .unwrap();
    let (cp, job) = reference(&s, "test/hal", |j| {
        j.machine.tool_change = S::M6ToolTable;
    });
    let out = post(&job, &cp).unwrap();
    let text = out.files.join("");
    for f in &out.files {
        passes_its_dialect("test/hal", &cp, f);
    }
    assert!(text.contains("\nM7\n"), "{text}");
    // The stop stands between the change and the length.
    let lines: Vec<&str> = text.lines().collect();
    let m6 = lines.iter().position(|l| l.ends_with(" M6")).unwrap();
    assert!(lines[m6 + 1].starts_with(STOP), "{text}");
    assert!(lines[m6 + 2].starts_with("G43 H"), "{text}");
    assert!(
        !out.warnings
            .iter()
            .any(|w| fallbacks("fluut/grblhal").contains(&w.kind))
    );
}

const STOP: &str = "M0 (Check T";

/// A post over `parent` with "Stop after M6" switched off.
fn without_stop(parent: &str) -> MemStore {
    let mut s = builtin_store();
    s.insert_toml(&format!(
        "id = 'test/no-stop'\nversion = '1.0'\nextends = '{parent}@1'\n\
         [options.stop_after_m6]\nvalue = false\n"
    ))
    .unwrap();
    s
}

/// A controller that is not set up takes M6 and cuts on with the old tool:
/// by default each M6 is followed by a stop, with the spindle still off.
#[test]
fn each_m6_is_followed_by_a_stop_with_the_spindle_off() {
    let s = builtin_store();
    for id in [
        "fluut/grblhal",
        "fluut/grblhal-4x",
        "fluut/fluidnc",
        "fluut/fluidnc-4x",
    ] {
        let text = reference_output(&s, id, S::M6TouchOff).files.join("");
        let lines: Vec<&str> = text.lines().collect();
        let mut changes = 0;
        let mut spindle = false;
        for (i, l) in lines.iter().enumerate() {
            if l.ends_with(" M3") {
                spindle = true;
            } else if *l == "M5" {
                spindle = false;
            } else if l.ends_with(" M6") {
                changes += 1;
                assert!(!spindle, "{id}: {l}");
                assert!(lines[i + 1].starts_with(STOP), "{id}: {}", lines[i + 1]);
            }
        }
        assert!(changes > 1, "{id}");
        assert_eq!(text.matches(STOP).count(), changes, "{id}");
    }
}

/// The styles that write no M6 get no such stop.
#[test]
fn no_stop_after_m6_without_m6() {
    let s = builtin_store();
    for id in ["fluut/grblhal", "fluut/fluidnc"] {
        for style in [S::OneFilePerTool, S::Pause] {
            let text = reference_output(&s, id, style).files.join("");
            assert!(!text.contains(STOP) && !text.contains(" M6"), "{id}");
        }
    }
}

#[test]
fn grblhal_m6_without_the_stop() {
    let s = without_stop("fluut/grblhal");
    golden_job(
        "grblhal-m6-no-stop",
        &s,
        "test/no-stop",
        |j| j.machine.tool_change = S::M6TouchOff,
        &fallbacks("fluut/grblhal"),
    );
}

#[test]
fn fluidnc_m6_without_the_stop() {
    let s = without_stop("fluut/fluidnc");
    golden_job(
        "fluidnc-m6-no-stop",
        &s,
        "test/no-stop",
        |j| j.machine.tool_change = S::M6TouchOff,
        &fallbacks("fluut/fluidnc"),
    );
}
