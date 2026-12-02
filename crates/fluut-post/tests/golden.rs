// SPDX-License-Identifier: MIT OR Apache-2.0

//! Golden output of the built-in posts for the reference suite (spec 05
//! §5.11, D10 §9). Run with `FLUUT_BLESS=1` to rewrite the files after a
//! deliberate change, then review the diff by eye.

use fluut_model::machine::ToolChangeStyle;
use fluut_model::{DefRef, MemStore};
use fluut_post::builtin::builtin_store;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{CompiledPost, Post, Provenance, post, resolve_post};
use std::path::PathBuf;

const ROTARY_LEAF: &str = "id = 'test/linuxcnc-rotary-a'\nversion = '1.0'\n\
    extends = 'fluut/linuxcnc@1'\nmixins = ['fluut/mixin/rotary-a@1']";

fn golden(name: &str, store: &MemStore, id: &str) {
    golden_styled(name, store, id, None);
}

/// As [`golden`], with the machine's tool change style (#80). A program of
/// several files is compared file by file, as `name.1.nc`, `name.2.nc`, ….
fn golden_styled(name: &str, store: &MemStore, id: &str, style: Option<ToolChangeStyle>) {
    let r = resolve_post(store, &DefRef::parse(id).unwrap(), None).unwrap();
    let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
    let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, id));
    job.machine.tool_change = style;
    let out = post(&job, &cp).unwrap();
    assert!(out.warnings.is_empty(), "{name}: {:?}", out.warnings);
    if out.files.len() == 1 {
        compare(&format!("{name}.nc"), &out.files[0]);
    } else {
        for (k, text) in out.files.iter().enumerate() {
            compare(&format!("{name}.{}.nc", k + 1), text);
        }
    }
}

fn compare(file: &str, text: &str) {
    let name = file;
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "golden", file]
        .iter()
        .collect();
    if std::env::var_os("FLUUT_BLESS").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("{} missing: run with FLUUT_BLESS=1", path.display()));
    if text != want {
        let line = text
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "{name}: output differs from {} at line {}:\n  got:  {:?}\n  want: {:?}",
            path.display(),
            line + 1,
            text.lines().nth(line),
            want.lines().nth(line)
        );
    }
}

/// A test post over `fluut/gcode` with `body`, for the program end forms
/// (#79). The controllers' own posts come with #36 to #40.
fn leaf(id: &str, body: &str) -> MemStore {
    let mut s = builtin_store();
    s.insert_toml(&format!(
        "id = '{id}'\nversion = '1.0'\nextends = 'fluut/gcode@1'\n{body}"
    ))
    .unwrap();
    s
}

#[test]
fn gcode() {
    golden("gcode", &builtin_store(), "fluut/gcode");
}

#[test]
fn grbl() {
    golden("grbl", &builtin_store(), "fluut/grbl");
}

#[test]
fn linuxcnc() {
    golden("linuxcnc", &builtin_store(), "fluut/linuxcnc");
}

#[test]
fn linuxcnc_rotary_a() {
    let mut s = builtin_store();
    s.insert_toml(ROTARY_LEAF).unwrap();
    golden("linuxcnc-rotary-a", &s, "test/linuxcnc-rotary-a");
}

/// RepRapFirmware-like: M30 deletes a file there, so the end is M2.
#[test]
fn end_m2() {
    let s = leaf("test/end-m2", "[blocks.program_end]\nlines = ['M2']");
    golden("end-m2", &s, "test/end-m2");
}

/// Centroid-like: M30 does nothing and M2 restarts, so the end is a no-op.
#[test]
fn end_noop() {
    let s = leaf("test/end-noop", "[blocks.program_end]\nmode = 'noop'");
    golden("end-noop", &s, "test/end-noop");
}

/// Tape form: `%` lines, a program number and a start block.
#[test]
fn end_tape_o_number() {
    let s = leaf(
        "test/tape",
        r#"
[program]
percent = true
[words.O]
prefix = "O"
decimals = 0
pad_width = 4
[options.o_number]
type = "number"
default = 0
min = 0
help = "Program number."
value = 1001
[blocks.program_start]
lines = ["(PROGRAM [option.o_number])"]
"#,
    );
    golden("end-tape", &s, "test/tape");
}

/// A post that leaves the end unset is refused.
#[test]
fn end_unset_is_refused() {
    let s = leaf("test/end-unset", "[blocks.program_end]\nmode = 'remove'");
    let r = resolve_post(&s, &DefRef::parse("test/end-unset").unwrap(), None).unwrap();
    let e = Post::load(&r).unwrap_err().to_string();
    assert!(e.contains("`program_end` is required"), "{e}");
}

/// Masso-, Marlin- or RepRapFirmware-like: no tool length offset. The
/// reference program has two tools, so it is refused at the second (#81).
#[test]
fn length_none_refuses_the_second_tool() {
    let s = leaf(
        "test/length-none",
        "[tool_length]\nmethod = 'none'\n\
         [tool_change]\nstyles = ['one_file_per_tool', 'pause']",
    );
    let r = resolve_post(&s, &DefRef::parse("test/length-none").unwrap(), None).unwrap();
    let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
    let job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, "x"));
    let e = post(&job, &cp).unwrap_err().to_string();
    assert!(
        e.contains("cannot post: the post has no tool length offset"),
        "{e}"
    );
}

/// The built-in posts declare their method; LinuxCNC writes `G43 H` from its
/// `tool_length` block, as it did from its tool change before.
#[test]
fn builtin_length_methods() {
    use fluut_post::post::LengthMethod;
    let s = builtin_store();
    for (id, want, block) in [
        ("fluut/gcode", LengthMethod::G43H, false),
        ("fluut/linuxcnc", LengthMethod::G43H, true),
        ("fluut/linuxcnc-4x", LengthMethod::G43H, true),
        ("fluut/grbl", LengthMethod::G431, false),
    ] {
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let p = Post::load(&r).unwrap().post;
        assert_eq!(p.tool_length.method, want, "{id}");
        assert_eq!(p.declares_block("tool_length"), block, "{id}");
    }
}

/// One file per tool (#80): the reference program has three tool runs, so
/// three files, each starting with its tool and the tool it follows.
#[test]
fn gcode_one_file_per_tool() {
    golden_styled(
        "gcode-file-per-tool",
        &builtin_store(),
        "fluut/gcode",
        Some(ToolChangeStyle::OneFilePerTool),
    );
}

/// One file with pauses (#80): retract with G53, park at G30, the stop and
/// the Z re-probe prompt.
#[test]
fn gcode_pause() {
    golden_styled(
        "gcode-pause",
        &builtin_store(),
        "fluut/gcode",
        Some(ToolChangeStyle::Pause),
    );
}

#[test]
fn grbl_pause() {
    golden_styled(
        "grbl-pause",
        &builtin_store(),
        "fluut/grbl",
        Some(ToolChangeStyle::Pause),
    );
}

/// "M6, automatic with a tool table" is what LinuxCNC has always written:
/// the same file as a machine with no style.
#[test]
fn linuxcnc_m6_tool_table_is_the_output_before_the_setting() {
    golden_styled(
        "linuxcnc",
        &builtin_store(),
        "fluut/linuxcnc",
        Some(ToolChangeStyle::M6ToolTable),
    );
}

/// The choices each built-in post offers (#80, from D18).
#[test]
fn builtin_tool_change_styles() {
    use ToolChangeStyle as S;
    let s = builtin_store();
    for (id, want, note) in [
        ("fluut/gcode", &S::ALL[..], false),
        ("fluut/linuxcnc", &S::ALL[..], true),
        ("fluut/linuxcnc-4x", &S::ALL[..], true),
        ("fluut/grbl", &[S::OneFilePerTool, S::Pause][..], false),
    ] {
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let p = Post::load(&r).unwrap().post;
        assert_eq!(p.tool_change.styles, want, "{id}");
        assert_eq!(!p.tool_change.m6_note.is_empty(), note, "{id}");
        assert!(p.machine_moves.g53, "{id}");
    }
}
