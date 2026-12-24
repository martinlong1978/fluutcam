// SPDX-License-Identifier: MIT OR Apache-2.0

//! Golden output of the built-in posts for the reference suite (spec 05
//! §5.11, D10 §9). Run with `FLUUT_BLESS=1` to rewrite the files after a
//! deliberate change, then review the diff by eye.

use fluut_geom::Point3;
use fluut_model::machine::{ToolChangeStyle, TouchPlate};
use fluut_model::{DefRef, MemStore};
use fluut_path::{
    AxisPos, CycleKind, CycleParams, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment,
    ToolpathResult,
};
use fluut_post::builtin::{BUILTIN_POSTS, builtin_store};
use fluut_post::dialect::Checker;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{
    CompiledPost, EmitError, MachineInfo, Post, PostJob, PostOutput, PostWarning, Provenance,
    RotaryLetter, RotaryOut, WarningKind, post, resolve_post,
};
use std::path::PathBuf;
use std::sync::Arc;

/// The grblHAL and FluidNC posts (#37).
#[path = "families/grbl.rs"]
mod grbl_family;

/// The Mach3, Mach4 and UCCNC posts (#38).
#[path = "families/mach.rs"]
mod mach_family;

/// The Masso and Centroid posts (#40).
#[path = "families/masso.rs"]
mod masso_family;

const ROTARY_LEAF: &str = "id = 'test/linuxcnc-rotary-a'\nversion = '1.0'\n\
    extends = 'fluut/linuxcnc@1'\nmixins = ['fluut/mixin/rotary-a@1']";

/// The reference program on the reference machine: M6 where the post has
/// it, else a pause (#80).
fn golden(name: &str, store: &MemStore, id: &str) {
    golden_machine(name, store, id, |_| {});
}

/// As [`golden`], with the machine's tool change style (#80).
fn golden_styled(name: &str, store: &MemStore, id: &str, style: ToolChangeStyle) {
    golden_machine(name, store, id, |m| m.tool_change = style);
}

/// As [`golden`], with the machine set by `set`. A program of several
/// files is compared file by file, as `name.1.nc`, `name.2.nc`, ….
fn golden_machine(name: &str, store: &MemStore, id: &str, set: impl Fn(&mut MachineInfo)) {
    golden_job(name, store, id, |j| set(&mut j.machine), &fallbacks(id));
}

/// The post `id` compiled from `store`, and the reference program for it,
/// changed by `edit`.
fn reference(store: &MemStore, id: &str, edit: impl Fn(&mut PostJob)) -> (CompiledPost, PostJob) {
    let r = resolve_post(store, &DefRef::parse(id).unwrap(), None).unwrap();
    let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
    let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, id));
    edit(&mut job);
    (cp, job)
}

/// Gives the first toolpath's tool this name, wherever the program uses it.
fn rename_tool(job: &mut PostJob, name: &str) {
    let number = job.setups[0].toolpaths[0].tool.number;
    for tp in job.setups.iter_mut().flat_map(|s| &mut s.toolpaths) {
        if tp.tool.number == number {
            tp.tool.name = name.into();
        }
    }
}

/// The kinds of the warnings but `MachineCoordinates`, which a program has
/// when, and only when, it moves in machine coordinates (#172).
fn warned(out: &PostOutput) -> Vec<WarningKind> {
    let codes = ["G53", "G28", "G30"];
    let moves = |l: &str| {
        let l = l.split([';', '(']).next().unwrap_or_default();
        l.split_whitespace().any(|w| codes.contains(&w))
    };
    // A short line wraps the comment.
    let told = |f: &String| {
        let f = f.replace(")\n(", " ");
        f.contains("home the machine before you run this")
    };
    for f in &out.files {
        assert_eq!(f.lines().any(moves), told(f), "{f}");
    }
    let kinds: Vec<WarningKind> = out.warnings.iter().map(|w| w.kind).collect();
    let homed = kinds.contains(&WarningKind::MachineCoordinates);
    assert_eq!(homed, out.files.iter().any(told), "{kinds:?}");
    kinds
        .into_iter()
        .filter(|k| *k != WarningKind::MachineCoordinates)
        .collect()
}

/// As [`golden`], with the reference program changed by `edit`, and the
/// warnings it must give.
fn golden_job(
    name: &str,
    store: &MemStore,
    id: &str,
    edit: impl Fn(&mut PostJob),
    want: &[WarningKind],
) -> PostOutput {
    let (cp, job) = reference(store, id, edit);
    let out = post(&job, &cp).unwrap_or_else(|e| panic!("{name}: {e}"));
    let kinds = warned(&out);
    assert_eq!(kinds, want, "{name}: {:?}", out.warnings);
    for text in &out.files {
        passes_its_dialect(name, &cp, text);
    }
    if out.files.len() == 1 {
        compare(&format!("{name}.nc"), &out.files[0]);
    } else {
        for (k, text) in out.files.iter().enumerate() {
            compare(&format!("{name}.{}.nc", k + 1), text);
        }
    }
    out
}

/// The warnings each post gives on the reference program: none, except the
/// grbl family, which has no mist coolant by default, grbl and FluidNC,
/// which ignore M1, and UCCNC, whose M1 always stops (#83). RepRapFirmware
/// has no coolant codes, and its M1 ends the job (#39). Masso's arcs and
/// helixes are in the XY plane only (#40).
fn fallbacks(id: &str) -> Vec<WarningKind> {
    let mist = WarningKind::CoolantDropped;
    let stops = WarningKind::OptionalStopsAsStops;
    // The reference machine gives no Z travel, and the 4-axis program has
    // three work offsets (#195).
    let no_top = WarningKind::RetractsInWorkCoordinates;
    match id {
        "fluut/grbl" | "fluut/fluidnc" | "fluut/fluidnc-4x" | "fluut/reprap" => {
            vec![mist, stops]
        }
        "fluut/reprap-4x" => vec![mist, stops, no_top],
        "fluut/masso-4x" => vec![WarningKind::ArcsAsLines, no_top],
        "fluut/centroid-4x" => vec![no_top],
        "fluut/grblhal" | "fluut/grblhal-4x" => vec![mist],
        "fluut/uccnc" | "fluut/uccnc-4x" => vec![stops],
        "fluut/masso" => vec![WarningKind::ArcsAsLines],
        _ => Vec::new(),
    }
}

/// Every line of `text` passes the post's own dialect check (#87). Posting
/// checks each line already; this reads the program as it is written.
fn passes_its_dialect(name: &str, cp: &CompiledPost, text: &str) {
    let check = Checker::new(&cp.post);
    for (i, l) in text.lines().enumerate() {
        if let Err(f) = check.line(l) {
            panic!("{name}: line {}: {l:?}: {f:?}", i + 1);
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
/// reference program has two tools: the reference machine pauses, and the
/// pause always re-probes Z (#80, #81).
#[test]
fn length_none_re_probes_at_each_pause() {
    let s = leaf(
        "test/length-none",
        "[tool_length]\nmethod = 'none'\n\
         [tool_change]\nstyles = ['one_file_per_tool', 'pause']",
    );
    let r = resolve_post(&s, &DefRef::parse("test/length-none").unwrap(), None).unwrap();
    let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
    let job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, "x"));
    let out = post(&job, &cp).unwrap();
    assert_eq!(out.files.len(), 1);
    assert!(
        out.files[0].contains("M0 (Set Z zero for T"),
        "{:?}",
        out.files
    );
    assert!(!out.files[0].contains("G43"));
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
        ("fluut/pathpilot", LengthMethod::G43H, true),
        ("fluut/pathpilot-4x", LengthMethod::G43H, true),
        ("fluut/planetcnc", LengthMethod::G43H, true),
        ("fluut/reprap", LengthMethod::None, false),
        ("fluut/reprap-4x", LengthMethod::None, false),
        ("fluut/marlin", LengthMethod::None, false),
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
        ToolChangeStyle::OneFilePerTool,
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
        ToolChangeStyle::Pause,
    );
}

#[test]
fn grbl_pause() {
    golden_styled(
        "grbl-pause",
        &builtin_store(),
        "fluut/grbl",
        ToolChangeStyle::Pause,
    );
}

/// "M6, automatic with a tool table" is the reference machine's style on
/// LinuxCNC: the same file.
#[test]
fn linuxcnc_m6_tool_table_is_the_reference_machine() {
    golden_styled(
        "linuxcnc",
        &builtin_store(),
        "fluut/linuxcnc",
        ToolChangeStyle::M6ToolTable,
    );
}

/// A pause that re-probes Z with a touch plate (#80): G38.2 down to the
/// plate, the work Z set from its thickness with G10 L20, then up.
#[test]
fn linuxcnc_touch_plate() {
    golden_machine(
        "linuxcnc-touch-plate",
        &builtin_store(),
        "fluut/linuxcnc",
        |m| {
            m.tool_change = ToolChangeStyle::Pause;
            m.z_top = Some(0.0);
            m.touch_plate = Some(TouchPlate {
                position: [-20.0, -20.0],
                thickness: 12.7,
                probe_feed: 60.0,
                max_depth: 50.0,
            });
        },
    );
}

/// A rotary axis with a clamp on a digital output that turns the part
/// left-handed (#69): every A word has the other sign, and the clamp is let
/// go before each turn.
#[test]
fn linuxcnc_4x_clamped_left_hand() {
    golden_machine(
        "linuxcnc-4x-clamped-left-hand",
        &builtin_store(),
        "fluut/linuxcnc-4x",
        |m| {
            m.rotary = RotaryOut {
                letter: RotaryLetter::A,
                reversed: true,
                clamp: Some("M64 P0".into()),
                unclamp: Some("M65 P0".into()),
                max_rpm: None,
                continuous: false,
                unwind: false,
            };
        },
    );
}

/// Park at the end of the program (#80), with the post's park method.
#[test]
fn linuxcnc_park_at_end() {
    golden_machine(
        "linuxcnc-park-at-end",
        &builtin_store(),
        "fluut/linuxcnc",
        |m| {
            m.tool_change = ToolChangeStyle::M6ToolTable;
            m.z_top = Some(0.0);
            m.park_at_end = true;
        },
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
        ("fluut/pathpilot", &S::ALL[..], true),
        ("fluut/pathpilot-4x", &S::ALL[..], true),
        ("fluut/planetcnc", &S::ALL[..], true),
        (
            "fluut/reprap",
            &[S::OneFilePerTool, S::Pause, S::M6ToolTable][..],
            true,
        ),
        (
            "fluut/reprap-4x",
            &[S::OneFilePerTool, S::Pause, S::M6ToolTable][..],
            true,
        ),
        // M0 can be ignored there, so no pause (#39).
        ("fluut/marlin", &[S::OneFilePerTool][..], false),
    ] {
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let p = Post::load(&r).unwrap().post;
        assert_eq!(p.tool_change.styles, want, "{id}");
        assert_eq!(!p.tool_change.m6_note.is_empty(), note, "{id}");
        // G53 is a build option of Marlin.
        assert_eq!(p.machine_moves.g53, id != "fluut/marlin", "{id}");
        // Machine Z zero can be the table on a Duet machine.
        let table = id.starts_with("fluut/reprap");
        assert_eq!(p.machine_moves.needs_z_top, table, "{id}");
        // A probing cycle for a touch plate: LinuxCNC and grbl have G38.2
        // and G10 L20 P0; the root does not assume them, and PathPilot and
        // PlanetCNC do not document the P0 (#36).
        let probes = id.starts_with("fluut/linuxcnc") || id == "fluut/grbl";
        assert_eq!(p.probe.g38_2, probes, "{id}");
    }
}

/// Every built-in post posts the reference program within its own dialect
/// (#87), with each tool change style it offers.
#[test]
fn every_builtin_posts_within_its_dialect() {
    let s = builtin_store();
    for (id, _) in BUILTIN_POSTS {
        if id.contains("/mixin/") {
            continue;
        }
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
        for style in cp.post.tool_change.styles.clone() {
            let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, id));
            job.machine.tool_change = style;
            let out = post(&job, &cp).unwrap_or_else(|e| panic!("{id}, {style:?}: {e}"));
            for text in &out.files {
                passes_its_dialect(id, &cp, text);
            }
        }
    }
}

/// What each built-in post declares of its controller's codes (#83, D18):
/// grbl has flood coolant only (M7 is a build option, off by default), and
/// accepts M1 but ignores it, so an optional stop is a stop there.
#[test]
fn builtin_controller_codes() {
    use fluut_post::post::{CoolantKind as C, OptionalStopMethod as M};
    let s = builtin_store();
    for (id, kinds, stop) in [
        ("fluut/gcode", &[C::Flood, C::Mist][..], M::Native),
        ("fluut/linuxcnc", &[C::Flood, C::Mist][..], M::Native),
        ("fluut/linuxcnc-4x", &[C::Flood, C::Mist][..], M::Native),
        ("fluut/grbl", &[C::Flood][..], M::Stop),
        ("fluut/pathpilot", &[C::Flood, C::Mist][..], M::Native),
        ("fluut/pathpilot-4x", &[C::Flood, C::Mist][..], M::Native),
        ("fluut/planetcnc", &[C::Flood, C::Mist][..], M::Native),
        ("fluut/reprap", &[][..], M::Stop),
        ("fluut/reprap-4x", &[][..], M::Stop),
        ("fluut/marlin", &[][..], M::Stop),
    ] {
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let p = Post::load(&r).unwrap().post;
        assert_eq!(p.coolant.kinds, kinds, "{id}");
        assert_eq!(p.optional_stop.method, stop, "{id}");
        assert!(p.spindle.controlled, "{id}");
        assert_eq!(p.dwell.max, 0.0, "{id}");
        assert!(p.options.contains_key("spindle_start_delay"), "{id}");
        assert_eq!(
            p.dialect
                .as_ref()
                .unwrap()
                .m_codes
                .contains(&"M7".to_owned()),
            kinds.contains(&C::Mist),
            "{id}"
        );
    }
}

// The program text form (#84): one golden program per rule.

/// A comment longer than the controller's line is shortened, with a
/// warning; FluutCAM's own comments (the post hash) are wrapped onto more
/// lines instead. The reference program's longest line of codes is 31
/// characters.
#[test]
fn text_long_comment() {
    let s = leaf("test/line-32", "[output]\nmax_line_length = 32");
    let out = golden_job(
        "text-long-comment",
        &s,
        "test/line-32",
        |j| j.machine.tool_change = ToolChangeStyle::Pause,
        &[WarningKind::CommentsShortened],
    );
    assert!(out.files[0].lines().all(|l| l.chars().count() <= 32));
    let short = |w: &&PostWarning| w.kind == WarningKind::CommentsShortened;
    assert_eq!(
        out.warnings.iter().find(short).unwrap().summary(),
        "comments shortened: 2 comments in 2 toolpaths"
    );
}

/// A line of codes that cannot fit stops the post: nothing is written, and
/// every such line is listed.
#[test]
fn text_long_motion_line_is_refused() {
    let s = leaf("test/line-24", "[output]\nmax_line_length = 24");
    let (cp, job) = reference(&s, "test/line-24", |_| {});
    let e = post(&job, &cp).unwrap_err();
    let EmitError::Dialect(d) = &e else {
        panic!("{e:?}");
    };
    assert_eq!(d.groups.len(), 1, "{e}");
    let g = &d.groups[0];
    assert_eq!(
        g.why,
        "a line is longer than the 24 characters the controller reads \
         (output.max_line_length), with its comments shortened or left out"
    );
    assert_eq!(g.lines[0].text, "G17 G3 X0.001 Y9.913 I5 J0.014");
    assert_eq!(g.lines[0].setup.as_deref(), Some("Top"));
    assert_eq!(g.lines[0].toolpath.as_deref(), Some("Profile"));
}

/// Comments after a semicolon only (Marlin-like): FluutCAM writes its own
/// comments that way, and the post's lines do too. Parentheses in a name
/// are plain text there.
#[test]
fn text_semicolon_comments() {
    let s = leaf(
        "test/semicolon",
        r#"
[comments]
styles = ["semicolon"]
[blocks.setup_start]
lines = [";[SETUP_NAME]", "[WORK_OFFSET]"]
[blocks.tool_change]
lines = [{ id = "comment", line = ";[TOOLNAME]" }, { id = "change", line = "T[T] M6" }]
[blocks.toolpath_start]
lines = [";[TOOLPATH_NAME]"]
[blocks.manual_nc]
mode = "patch"
replace_line = { comment = ";[COMMENT]" }
"#,
    );
    golden_job(
        "text-semicolon",
        &s,
        "test/semicolon",
        |j| j.setups[0].toolpaths[0].name = "Profile (finish)".into(),
        &[],
    );
}

/// Centroid-like: a colon starts a comment line shown on screen, and a
/// semicolon an internal comment; no parentheses. Line numbers are on, and
/// a colon line has none, so the colon stays first.
#[test]
fn text_colon_line_comments() {
    let s = leaf(
        "test/colon",
        r#"
[comments]
styles = ["colon_line", "semicolon"]
[line_numbering]
enabled = true
[blocks.setup_start]
lines = [":[SETUP_NAME]", "[WORK_OFFSET]"]
[blocks.tool_change]
lines = [{ id = "comment", line = ":[TOOLNAME]" }, { id = "change", line = "T[T] M6 ;change" }]
[blocks.toolpath_start]
lines = [":[TOOLPATH_NAME]"]
[blocks.manual_nc]
mode = "patch"
replace_line = { comment = ":[COMMENT]" }
"#,
    );
    golden_job("text-colon", &s, "test/colon", |_| {}, &[]);
}

/// Names with characters the controller does not read are written with
/// the nearest ASCII, and a parenthesis in a name inside a comment as a
/// bracket, each with a warning.
#[test]
fn text_characters_replaced() {
    let out = golden_job(
        "text-characters",
        &builtin_store(),
        "fluut/gcode",
        |j| {
            let tp = &mut j.setups[0].toolpaths[0];
            tp.name = "Kontur außen (Schlichten)".into();
            rename_tool(j, "Fräser Ø6 – 2 Schneiden");
        },
        &[
            WarningKind::CharactersReplaced,
            WarningKind::CommentTextReshaped,
        ],
    );
    let text = &out.files[0];
    assert!(text.contains("(Fraser O6 - 2 Schneiden)"), "{text}");
    assert!(text.contains("(Kontur aussen [Schlichten])"), "{text}");
}

/// A character with no replacement stops the post, naming it.
#[test]
fn text_character_with_no_replacement_is_refused() {
    let (cp, job) = reference(&builtin_store(), "fluut/gcode", |j| {
        j.setups[0].toolpaths[0].name = "輪郭".into();
    });
    let e = post(&job, &cp).unwrap_err().to_string();
    assert!(
        e.starts_with("cannot post: the character `輪` is not one the controller reads"),
        "{e}"
    );
    assert!(e.contains("toolpath \"輪郭\": line "), "{e}");
}

/// Line numbers start again after the controller's highest, with a
/// warning.
#[test]
fn text_line_numbers_restart() {
    let s = leaf(
        "test/numbers",
        "[line_numbering]\nenabled = true\nstart = 10\nincrement = 10\nmaximum = 300",
    );
    let out = golden_job(
        "text-line-numbers",
        &s,
        "test/numbers",
        |_| {},
        &[WarningKind::LineNumbersRestarted],
    );
    assert!(out.files[0].contains("\nN300 "));
    assert!(!out.files[0].contains("\nN310 "));
}

/// The text form each built-in post declares (D18).
#[test]
fn builtin_text_forms() {
    use fluut_post::post::{Characters, CommentStyle as C};
    let s = builtin_store();
    for (id, max, styles, numbers) in [
        ("fluut/gcode", 256, &[C::Parentheses][..], 99_999),
        (
            "fluut/linuxcnc",
            256,
            &[C::Parentheses, C::Semicolon][..],
            99_999,
        ),
        (
            "fluut/linuxcnc-4x",
            256,
            &[C::Parentheses, C::Semicolon][..],
            99_999,
        ),
        (
            "fluut/grbl",
            80,
            &[C::Parentheses, C::Semicolon][..],
            9_999_999,
        ),
        (
            "fluut/pathpilot",
            256,
            &[C::Parentheses, C::Semicolon][..],
            99_999_999,
        ),
        ("fluut/planetcnc", 80, &[C::Parentheses][..], 99_999),
        ("fluut/reprap", 255, &[C::Semicolon][..], 99_999),
        ("fluut/marlin", 95, &[C::Semicolon][..], 99_999),
    ] {
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let p = Post::load(&r).unwrap().post;
        assert_eq!(p.output.max_line_length, max, "{id}");
        assert_eq!(p.output.characters, Characters::Ascii, "{id}");
        assert_eq!(p.comments.styles, styles, "{id}");
        assert!(!p.comments.nesting, "{id}");
        assert_eq!(p.line_numbering.maximum, numbers, "{id}");
        // The bracket swap for names is the comment form's now (#87).
        assert!(p.output.substitute_values.is_empty(), "{id}");
    }
}

// Arc forms, helix planes and path control (#85): one golden program per
// controller behaviour, on hand-written posts. The controllers' own posts
// come with #36 to #40.

/// Masso-like: R only up to 90 degrees. Each longer arc and helix is split,
/// with no warning, since the path is the same.
#[test]
fn arcs_r_up_to_90_degrees() {
    let s = leaf(
        "test/arcs-r90",
        "[arcs]\ncentre_mode = 'r'\nmax_sweep_deg = { r = 90 }",
    );
    let out = golden_job("arcs-r90", &s, "test/arcs-r90", |_| {}, &[]);
    for l in out.files[0]
        .lines()
        .filter(|l| l.contains("G2 ") || l.contains("G3 "))
    {
        assert!(l.contains(" R") && !l.contains(" I"), "{l}");
    }
}

/// Mach3-like: whether I and J are absolute is a setting of the controller,
/// so the post offers it as an option, and says so in the header.
#[test]
fn arcs_ijk_absolute_by_an_option() {
    let s = leaf(
        "test/arcs-absolute",
        r#"
[arcs]
max_sweep_deg = { ijk_absolute = 360 }
[options.arc_form]
type = "choice"
choices = ["ijk_incremental", "ijk_absolute", "r"]
default = "ijk_incremental"
help = "As the IJ mode is set on the controller."
value = "ijk_absolute"
[blocks.header]
mode = "append"
lines = [
  { when = "option.arc_form == 'ijk_absolute'", line = "G90.1" },
  { when = "option.arc_form == 'ijk_incremental'", line = "G91.1" },
]
[dialect]
add_g_codes = ["G90.1", "G91.1"]
"#,
    );
    let out = golden_job("arcs-ijk-absolute", &s, "test/arcs-absolute", |_| {}, &[]);
    assert!(out.files[0].contains("\nG90.1\n"));
}

/// A quarter helix of radius 10 and rise 3 about each axis, as a toolpath
/// after the reference program's.
fn add_helixes(job: &mut PostJob) {
    use fluut_geom::{Point3, UnitVec3, Vec3};
    use fluut_path::{
        AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult,
    };
    let at = |v: Vec3| AxisPos::xyz(Point3::new(v.x(), v.y(), v.z()));
    let mut segs: Vec<Segment> = Vec::new();
    for (normal, start) in [
        ([0.0, 0.0, 1.0], [10.0, 0.0, 0.0]),
        ([0.0, 1.0, 0.0], [10.0, 0.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
    ] {
        let normal = UnitVec3::new(Vec3::new(normal[0], normal[1], normal[2])).unwrap();
        let r = Vec3::new(start[0], start[1], start[2]);
        let a = at(r);
        if let Some(from) = segs.last().and_then(Segment::end).copied() {
            segs.push(Segment::Line {
                a: from,
                b: a,
                m: MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01),
            });
        }
        segs.push(Segment::Helix {
            a,
            b: at(normal.get().cross(r) + normal.get() * 3.0),
            centre: Point3::new(0.0, 0.0, 0.0),
            normal,
            sweep: std::f64::consts::FRAC_PI_2,
            m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01),
        });
    }
    let tps = &mut job.setups[0].toolpaths;
    let mut tp = tps[0].clone();
    tp.name = "Helixes".into();
    tp.result =
        std::sync::Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap());
    tps.push(tp);
}

/// LinuxCNC and grbl cut helixes in all three planes (D18); the root only
/// in XY, so there the other two are lines, with a warning.
#[test]
fn helixes_in_each_plane() {
    let s = builtin_store();
    let out = golden_job("helix-planes", &s, "fluut/linuxcnc", add_helixes, &[]);
    let l: Vec<&str> = out.files[0].lines().collect();
    let i = l.iter().position(|x| *x == "(Helixes)").unwrap();
    let helixes: Vec<&&str> = l[i..]
        .iter()
        .filter(|x| x.contains("G3 "))
        .take(3)
        .collect();
    assert!(helixes[1].starts_with("G18 G3 ") && helixes[1].contains(" K"));
    assert!(helixes[2].starts_with("G19 G3 ") && helixes[2].contains(" J"));
    let out = golden_job(
        "helix-xy-only",
        &s,
        "fluut/gcode",
        add_helixes,
        &[WarningKind::HelixesAsLines],
    );
    let helixes = |w: &&PostWarning| w.kind == WarningKind::HelixesAsLines;
    assert_eq!(
        out.warnings.iter().find(helixes).unwrap().summary(),
        "helixes written as lines: 2 moves in 1 toolpath"
    );
}

/// The path control a machine chooses: exact stop, and a blend with its
/// tolerance in inches, in a program in mm (PathPilot-like).
#[test]
fn path_control_exact_stop_and_blend_in_inches() {
    let s = leaf(
        "test/exact-stop",
        "[options.path_control]\nvalue = 'exact_stop'",
    );
    let out = golden_job("path-exact-stop", &s, "test/exact-stop", |_| {}, &[]);
    assert!(out.files[0].contains("\nG61.1\n"));
    let s = leaf(
        "test/blend-inch",
        "[path_control]\ntolerance = 'inch'\n[options.path_control]\nvalue = 'blend'\n\
         [options.blend_tolerance]\nvalue = 0.05",
    );
    let out = golden_job("path-blend-inch", &s, "test/blend-inch", |_| {}, &[]);
    assert!(out.files[0].contains("\nG64 P0.001969\n"));
}

/// The arc forms, helix planes and path control each built-in post
/// declares (#85, D18).
#[test]
fn builtin_arc_forms_and_path_control() {
    use fluut_post::post::{ArcPlane as P, BlendTolerance as T, CentreMode as M};
    let s = builtin_store();
    let all = &["G61", "G61.1", "G64"][..];
    let planes = &[P::XY, P::XZ, P::YZ][..];
    for (id, helix, codes, tolerance) in [
        ("fluut/gcode", &[P::XY][..], all, T::Program),
        ("fluut/linuxcnc", planes, all, T::Program),
        ("fluut/linuxcnc-4x", planes, all, T::Program),
        ("fluut/grbl", planes, &[][..], T::None),
        ("fluut/pathpilot", planes, all, T::Inch),
        ("fluut/planetcnc", planes, &["G61", "G64"][..], T::Program),
        ("fluut/reprap", planes, &[][..], T::None),
        ("fluut/marlin", &[P::XY][..], &[][..], T::None),
    ] {
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let p = Post::load(&r).unwrap().post;
        assert_eq!(p.arcs.centre_mode, M::IjkIncremental, "{id}");
        // Arcs are a build option of Marlin (#39).
        let arcs = id != "fluut/marlin";
        assert_eq!((p.arcs.enabled, p.helix.enabled), (arcs, arcs), "{id}");
        let limits = M::ALL.map(|m| p.arcs.max_sweep_deg.of(m));
        assert_eq!(limits, [360.0, 0.0, 180.0], "{id}");
        assert_eq!(p.helix.planes, helix, "{id}");
        assert_eq!(p.path_control.codes, codes, "{id}");
        assert_eq!(p.path_control.tolerance, tolerance, "{id}");
        for o in ["path_control", "blend_tolerance"] {
            assert!(p.options.contains_key(o), "{id}");
        }
    }
}

/// The reference program with its first Setup's toolpaths replaced by the
/// tapping of three holes, with the links at their R plane and higher, then
/// a short cut that must state its feed again (#86).
fn tapping(job: &mut PostJob) {
    let down = MotionInfo::new(Motion::Plunge, FeedRef::Plunge, 0.01);
    let rapid = MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01);
    let at = |x: f64, z: f64| AxisPos::xyz(Point3::new(x, 0.0, z));
    let tap = CycleParams {
        kind: CycleKind::Tap,
        top_z: 0.0,
        depth_z: -12.0,
        retract_z: 3.0,
        peck: None,
        dwell_s: None,
    };
    let mut segs = Vec::new();
    let mut cur = at(50.0, 25.0);
    for (x, z) in [
        (50.0, 3.0),
        (60.0, 3.0),
        (60.0, 10.0),
        (70.0, 10.0),
        (70.0, 3.0),
    ] {
        let b = at(x, z);
        segs.push(Segment::Line {
            a: cur,
            b,
            m: rapid,
        });
        cur = b;
        if z == 3.0 {
            segs.push(Segment::Cycle {
                at: b,
                cycle: tap,
                m: down,
            });
        }
    }
    segs.push(Segment::Line {
        a: cur,
        b: at(70.0, 25.0),
        m: rapid,
    });
    let tps = &mut job.setups[0].toolpaths;
    let cut = tps.remove(0);
    let mut t = tps.remove(0);
    t.name = "Tap M6".into();
    t.tool.name = "M6 tap".into();
    t.tool.diameter = 6.0;
    t.spindle_rpm = 450.0;
    t.tap_pitch = Some(1.0);
    t.result = Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).expect("joined"));
    *tps = vec![t, cut];
}

/// ZMIN counts the depth of the cycles (#200).
#[test]
fn zmin_counts_the_holes() {
    let s = leaf(
        "test/zmin",
        "[blocks.header]\nlines = ['(Z from [ZMIN] to [ZMAX])']\n\
         [blocks.cycle_tap]\nlines = ['[CYCLE_RETURN] G84 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] [F]']",
    );
    let (cp, mut job) = reference(&s, "test/zmin", tapping);
    job.setups.truncate(1);
    // The taps alone: 12 mm deep, from 25.
    job.setups[0].toolpaths.truncate(1);
    let out = post(&job, &cp).unwrap();
    let text = &out.files[0];
    let line = text.lines().find(|l| l.contains("Z from")).unwrap();
    assert!(line.contains("-12") && line.contains("25"), "{line}");
}

/// LinuxCNC's two ways to tap (#86, D18): G84 for a floating holder, the
/// default, and G33.1 in step with the spindle.
#[test]
fn linuxcnc_taps() {
    let s = builtin_store();
    golden_job("linuxcnc-tap", &s, "fluut/linuxcnc", tapping, &[]);
    let mut s = builtin_store();
    s.insert_toml(
        "id = 'test/rigid'\nversion = '1.0'\nextends = 'fluut/linuxcnc@1'\n\
         [options.tapping]\nvalue = 'rigid'",
    )
    .unwrap();
    golden_job("linuxcnc-tap-rigid", &s, "test/rigid", tapping, &[]);
}

/// Mach4-like: rigid tapping is G84.2, here with the feed per revolution
/// (G95), which its guide advises where the spindle has feedback. UCCNC-like:
/// G84 with the pitch as K, the whole depth as Q and no F.
#[test]
fn tapping_words() {
    let s = leaf(
        "test/tap-per-rev",
        "[cycles]\ntap_feed = 'per_revolution'\n[blocks.cycle_tap]\nlines = \
         ['[CYCLE_RETURN] G84.2 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] P[CYCLE_P] [F]']",
    );
    golden_job("tap-per-revolution", &s, "test/tap-per-rev", tapping, &[]);
    let s = leaf(
        "test/tap-pitch",
        "[blocks.cycle_tap]\nlines = ['[CYCLE_RETURN] G84 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] \
         K[CYCLE_PITCH] Q[CYCLE_Q]']",
    );
    golden_job("tap-pitch-word", &s, "test/tap-pitch", tapping, &[]);
}

/// The built-in posts tap only where D18 says how the controller does.
#[test]
fn a_tap_is_refused_where_the_post_has_no_tapping_cycle() {
    let s = builtin_store();
    for id in [
        "fluut/gcode",
        "fluut/grbl",
        "fluut/uccnc",
        "fluut/reprap",
        "fluut/marlin",
        "fluut/masso",
    ] {
        let (cp, job) = reference(&s, id, tapping);
        let e = post(&job, &cp).unwrap_err().to_string();
        assert_eq!(
            e,
            "Setup \"Top\", toolpath \"Tap M6\": cannot post: tapping needs a post with a \
             native tap cycle",
            "{id}"
        );
    }
}

/// Masso-like (D18): G73, G81, G82 with P in milliseconds and G83 alone; the
/// ream and the bore are expanded. Centroid-like: no G86, so its bore is G89.
#[test]
fn cycle_words_of_other_controllers() {
    let s = leaf(
        "test/masso-cycles",
        "[blocks.cycle_spot]\nlines = ['[CYCLE_RETURN] G82 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] \
         P[CYCLE_P_MS] [F]']\n[blocks.cycle_ream]\nmode = 'remove'\n\
         [blocks.cycle_bore]\nmode = 'remove'",
    );
    let (cp, job) = reference(&s, "test/masso-cycles", |_| {});
    let text = post(&job, &cp).unwrap().files.concat();
    assert!(text.contains("G82 Z-6 R2 P500\n"), "{text}");
    assert!(!text.contains("G85") && !text.contains("G86"), "{text}");
    assert!(text.contains("G0 X110 Y0 Z2\nG1 Z-6\nG1 Z2\n"), "{text}");
    let check = Checker::new(&cp.post);
    assert!(check.line("G86 X0").is_err());
    let s = leaf(
        "test/centroid-cycles",
        "[blocks.cycle_bore]\nlines = ['[CYCLE_RETURN] G89 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] \
         P[CYCLE_P] [F]']",
    );
    let (cp, job) = reference(&s, "test/centroid-cycles", |_| {});
    let text = post(&job, &cp).unwrap().files.concat();
    assert!(text.contains("G99 G89 Z-6 R2 P0\n"), "{text}");
    assert!(Checker::new(&cp.post).line("G86 X0").is_err());
}

/// The whole reference program with the cycles returning to the height they
/// started from (G98).
#[test]
fn cycles_return_to_the_initial_height() {
    let s = leaf("test/g98", "[options.cycle_return]\nvalue = 'initial'");
    golden("cycles-g98", &s, "test/g98");
}

/// The axes of the built-in posts (#88, D18): three, and the rotary axis of
/// the 4-axis post. Grbl 1.1 moves X, Y and Z only.
#[test]
fn builtin_axes() {
    let s = builtin_store();
    let axes = |id: &str| {
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        Post::load(&r).unwrap().post.axes().join("")
    };
    assert_eq!(axes("fluut/gcode"), "XYZ");
    assert_eq!(axes("fluut/grbl"), "XYZ");
    assert_eq!(axes("fluut/linuxcnc"), "XYZ");
    assert_eq!(axes("fluut/linuxcnc-4x"), "XYZA");
    assert_eq!(axes("fluut/pathpilot"), "XYZ");
    assert_eq!(axes("fluut/pathpilot-4x"), "XYZA");
    assert_eq!(axes("fluut/planetcnc"), "XYZ");
    assert_eq!(axes("fluut/reprap"), "XYZ");
    assert_eq!(axes("fluut/reprap-4x"), "XYZA");
    assert_eq!(axes("fluut/marlin"), "XYZ");
}

/// The rotary mixins B and C on a machine whose axis has that name (#88).
#[test]
fn linuxcnc_rotary_b_and_c() {
    for (name, letter) in [("b", RotaryLetter::B), ("c", RotaryLetter::C)] {
        let mut s = builtin_store();
        let id = format!("test/linuxcnc-rotary-{name}");
        s.insert_toml(&format!(
            "id = '{id}'\nversion = '1.0'\nextends = 'fluut/linuxcnc@1'\n\
             mixins = ['fluut/mixin/rotary-{name}@1']"
        ))
        .unwrap();
        let file = format!("linuxcnc-rotary-{name}");
        golden_machine(&file, &s, &id, |m| m.rotary.letter = letter);
    }
}

/// Posts with the inch mixin (#88): the header sets G20, and the words have
/// the decimals an inch needs. Every word is the one of the program in mm,
/// in inches. Marlin's inches are a build option (`golden_reprap_marlin.rs`).
#[test]
fn inch_programs() {
    for parent in [
        "linuxcnc",
        "grbl",
        "linuxcnc-4x",
        "grblhal",
        "grblhal-4x",
        "fluidnc",
        "fluidnc-4x",
        "pathpilot",
        "pathpilot-4x",
        "planetcnc",
        "mach3",
        "mach3-4x",
        "mach4",
        "mach4-4x",
        "reprap",
        "reprap-4x",
        "masso",
        "masso-4x",
        "centroid",
        "centroid-4x",
    ] {
        let mut s = builtin_store();
        let id = format!("test/{parent}-inch");
        s.insert_toml(&format!(
            "id = '{id}'\nversion = '1.0'\nextends = 'fluut/{parent}@1'\n\
             mixins = ['fluut/mixin/inch@1']"
        ))
        .unwrap();
        let base = format!("fluut/{parent}");
        let want = fallbacks(&base);
        let inch = golden_job(&format!("{parent}-inch"), &s, &id, |_| {}, &want);
        let (cp, job) = reference(&s, &base, |_| {});
        let mm = post(&job, &cp).unwrap();
        let (a, b) = (&mm.files[0], &inch.files[0]);
        assert!(a.contains("\nG21\n") && !a.contains("G20"), "{a}");
        assert!(b.contains("\nG20\n") && !b.contains("G21"), "{b}");
        let (a, b) = (positions(a, 1.0), positions(b, 25.4));
        assert_eq!(a.len(), b.len(), "{parent}");
        for (p, q) in a.iter().zip(&b) {
            for (x, y) in p.iter().zip(q) {
                assert!((x - y).abs() < 0.002, "{parent}: {p:?} and {q:?}");
            }
        }
    }
}

/// Where each motion line of a program ends, in mm: X, Y and Z, each 0
/// until it is written.
fn positions(text: &str, scale: f64) -> Vec<[f64; 3]> {
    let mut at = [0.0; 3];
    let mut out = Vec::new();
    for l in text.lines() {
        if !["G0 ", "G1 ", "G2 ", "G3 "]
            .iter()
            .any(|g| l.starts_with(g))
        {
            continue;
        }
        for w in l.split_whitespace() {
            if let Some(k) = "XYZ".find(&w[..1]) {
                at[k] = w[1..].parse::<f64>().unwrap() * scale;
            }
        }
        out.push(at);
    }
    assert!(!out.is_empty());
    out
}

/// "M6, automatic with a tool table", and a pause with no re-probe, mean
/// that the stored length is applied after each change (#130). RS-274/NGC
/// applies it with `G43 H`, not with M6: without it `rs274` cut with no tool
/// length offset at all.
#[test]
fn gcode_applies_the_tool_table_after_each_change() {
    for (style, change) in [
        (ToolChangeStyle::M6ToolTable, " M6"),
        (ToolChangeStyle::Pause, "M0 (Change to T"),
    ] {
        let (cp, mut job) = reference(&builtin_store(), "fluut/gcode", |_| {});
        job.machine.tool_change = style;
        job.machine.reprobe_z = false;
        let text = post(&job, &cp).unwrap().files.remove(0);
        let lines: Vec<&str> = text.lines().collect();
        let changes: Vec<&[&str]> = lines.windows(2).filter(|w| w[0].contains(change)).collect();
        assert!(changes.len() >= 2, "{text}");
        for w in changes {
            let tool: String = w[0]
                .split_once('T')
                .unwrap()
                .1
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            assert_eq!(w[1], format!("G43 H{tool}"), "{text}");
        }
    }
}
