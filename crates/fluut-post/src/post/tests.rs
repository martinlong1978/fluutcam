// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::post::{CycleName, CycleReturn};
use crate::resolve_post;
use fluut_model::{DefRef, MemStore};

const MIN: &str = r#"
id = "t"
version = "1.0"
[arcs]
enabled = false
[blocks.rapid]
lines = ["G0 [X][Y][Z]"]
[blocks.feed]
lines = ["G1 [X][Y][Z] F[F]"]
[blocks.program_end]
lines = ["M30"]
[dialect]
g_codes = ["G0", "G1"]
m_codes = ["M30"]
axes = ["X", "Y", "Z"]
words = ["F"]
"#;

fn load(extra: &str) -> Result<LoadedPost, PostError> {
    let mut s = MemStore::new();
    s.insert_toml(MIN).unwrap();
    s.insert_toml(&format!(
        "id = 'c'\nversion = '1.0'\nextends = 't'\n{extra}"
    ))
    .unwrap();
    Post::load(&resolve_post(&s, &DefRef::parse("c").unwrap(), None).unwrap())
}

fn errors(extra: &str) -> Vec<String> {
    match load(extra) {
        Err(PostError::Invalid(e)) => e,
        other => panic!("expected validation errors, got {other:?}"),
    }
}

#[test]
fn defaults_applied() {
    let p = load("[words.X]\nprefix = 'X'").unwrap().post;
    assert_eq!(p.output.extension, "nc");
    assert_eq!(p.output.line_ending, LineEnding::Lf);
    assert_eq!(p.arcs.radius_tolerance, 0.002);
    assert_eq!(p.arcs.planes.len(), 3);
    let x = &p.words["X"];
    assert_eq!((x.decimals, x.scale, x.leading_zero), (3, 1.0, true));
    assert_eq!(x.when, When::Always);
    assert_eq!(p.blocks["feed"].lines[0].line, "G1 [X][Y][Z] F[F]");
    assert!(p.blocks["feed"].lines[0].layer.is_some());
}

#[test]
fn enums_parse() {
    let p = load(
        "[output]\nline_ending='crlf'\nunits='inch'\n[feed]\nrotary_method='inverse_time'\n\
         [words.F]\nwhen='changed'\nsign='always'",
    )
    .unwrap()
    .post;
    assert_eq!(p.output.line_ending.as_str(), "\r\n");
    assert_eq!(p.output.units, Units::Inch);
    assert_eq!(p.feed.rotary_method, RotaryMethod::InverseTime);
    assert_eq!(p.words["F"].when, When::Changed);
    assert_eq!(p.words["F"].sign, Sign::Always);
    assert!(matches!(
        load("[output]\nline_ending='lfcr'"),
        Err(PostError::Read(_))
    ));
}

/// An inch program must say so, or it runs at the controller's unit (#88).
#[test]
fn an_inch_post_that_does_not_say_so_warns() {
    let w = |extra: &str| {
        load(&format!("[output]\nunits='inch'\n{extra}"))
            .unwrap()
            .warnings
    };
    let none = w("");
    assert!(
        none.len() == 1 && none[0].contains("no block writes G20 or [UNITS]"),
        "{none:?}"
    );
    assert!(w("[blocks.header]\nlines=['[UNITS] G90']").is_empty());
    assert!(w("[blocks.program_start]\nlines=['G20']").is_empty());
    // A comment does not set the unit.
    assert_eq!(w("[blocks.header]\nlines=['(G20)']").len(), 1);
}

#[test]
fn unknown_key_warns_with_path() {
    let w = load("[words.X]\ndecimal = 4").unwrap().warnings;
    assert_eq!(w, ["unknown key `words.X.decimal`"]);
}

#[test]
fn validation_errors() {
    let has = |extra: &str, needle: &str| {
        let e = errors(extra);
        assert!(e.iter().any(|m| m.contains(needle)), "{needle}: {e:?}");
    };
    has("[blocks.bogus]\nlines=[]", "unknown block `bogus`");
    has("[arcs]\nenabled=true", "`arc_cw`");
    has("[helix]\nenabled=true", "`helix_ccw`");
    has("[rotary]\nenabled=true", "`rotary`");
    has(
        "[blocks.cycle_drill]\nlines=['[CYCLE_RETURN] G81 Z[CYCLE_Z] R[CYCLE_R]']",
        "`cycle_point` is required (the cycle_ blocks)",
    );
    has(
        "[arcs]\ncentre_mode='r'\nmax_sweep_deg={r=200}",
        "arcs.max_sweep_deg.r must be 0 to 180",
    );
    has(
        "[arcs]\nmax_sweep_deg={ijk_incremental=361}",
        "arcs.max_sweep_deg.ijk_incremental must be 0 to 360",
    );
    has("[arcs]\nmin_radius=10.0\nmax_radius=1.0", "min_radius");
    has("[output]\ndecimal_char=''", "decimal_char");
    has("[line_numbering]\nincrement=0", "increment");
    has("[words.X]\ndecimals=12", "words.X.decimals");
}

/// A centre form needs a sweep limit: without one the post does not say
/// that the controller reads it (#85).
#[test]
fn a_centre_form_without_a_sweep_limit_is_refused() {
    for mode in ["r", "ijk_absolute"] {
        let e = errors(&format!("[arcs]\ncentre_mode = '{mode}'")).join("\n");
        assert!(
            e.contains(&format!(
                "arcs.centre_mode = \"{mode}\" needs a sweep limit: \
                 arcs.max_sweep_deg.{mode} is 0"
            )),
            "{e}"
        );
    }
}

/// An arc block without the centre words of a declared plane, or of the
/// form, would write arcs with no centre.
#[test]
fn arc_blocks_write_the_centre_words_of_their_planes_and_form() {
    let arcs = |planes: &str, more: &str, words: &str| {
        format!(
            "[arcs]\nenabled=true\nplanes=[{planes}]\n{more}\n\
             [blocks.arc_cw]\nlines=['G2 [X] [Y] [Z] {words}']\n\
             [blocks.arc_ccw]\nlines=['G3 [X] [Y] [Z] {words}']"
        )
    };
    assert!(load(&arcs("'XY'", "", "[I] [J]")).is_ok());
    assert!(load(&arcs("'XY'", "", "[IA] [JA]")).is_ok());
    let e = errors(&arcs("'XY', 'XZ'", "", "[I] [J]")).join("\n");
    assert!(
        e.contains("blocks.arc_cw does not write [K], which an arc in the XZ plane needs"),
        "{e}"
    );
    let r = "centre_mode='r'\nmax_sweep_deg={r=180}";
    assert!(load(&arcs("'XY'", r, "[R]")).is_ok());
    let e = errors(&arcs("'XY'", r, "[I] [J]")).join("\n");
    assert!(e.contains("blocks.arc_ccw does not write [R]"), "{e}");
}

/// The engine option `arc_form` names centre forms the post declares.
#[test]
fn the_arc_form_option_is_checked() {
    let opt = |ty: &str, choices: &str, default: &str| {
        format!(
            "[arcs]\nmax_sweep_deg={{r=90}}\n[options.arc_form]\ntype='{ty}'\n{choices}\n\
             default='{default}'\nhelp='x'"
        )
    };
    let p = load(&opt("choice", "choices=['ijk_incremental','r']", "r")).unwrap();
    assert_eq!(p.post.arcs.centre_mode, CentreMode::R);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let e = errors(&opt("text", "", "r")).join("\n");
    assert!(e.contains("options.arc_form must be a choice"), "{e}");
    let e = errors(&opt("choice", "choices=['r','ij']", "r")).join("\n");
    assert!(
        e.contains("options.arc_form: `ij` is not a centre form"),
        "{e}"
    );
    let e = errors(&opt("choice", "choices=['r','ijk_absolute']", "r")).join("\n");
    assert!(e.contains("arcs.max_sweep_deg.ijk_absolute is 0"), "{e}");
    // The option decides: a form the key asks for is not used, and said so.
    let both = opt(
        "choice",
        "choices=['ijk_incremental','r']",
        "ijk_incremental",
    )
    .replace("[arcs]", "[arcs]\ncentre_mode='r'");
    let p = load(&both).unwrap();
    assert_eq!(p.post.arcs.centre_mode, CentreMode::IjkIncremental);
    assert!(
        p.warnings[0].contains("options.arc_form"),
        "{:?}",
        p.warnings
    );
}

/// `[path_control]` and its two engine options (#85).
#[test]
fn path_control_is_checked() {
    let has = |extra: &str, needle: &str| {
        let e = errors(extra);
        assert!(e.iter().any(|m| m.contains(needle)), "{needle}: {e:?}");
    };
    has(
        "[path_control]\ncodes = ['G64', 'G62']",
        "path_control.codes: `G62` is not a path control code (G61, G61.1, G64)",
    );
    has(
        "[options.path_control]\ntype='choice'\nchoices=['none','fast']\n\
         default='none'\nhelp='x'",
        "options.path_control: `fast` is not a path control (none, exact_stop, blend)",
    );
    has(
        "[options.path_control]\ntype='text'\ndefault='none'\nhelp='x'",
        "options.path_control must be a choice",
    );
    has(
        "[options.blend_tolerance]\ntype='number'\ndefault=-1\nhelp='x'",
        "options.blend_tolerance must be >= 0, not -1",
    );
    has(
        "[options.blend_tolerance]\ntype='text'\ndefault='a'\nhelp='x'",
        "options.blend_tolerance must be a number",
    );
}

#[test]
fn first_and_comment_blocks_known() {
    assert!(
        load("[blocks.first_feed]\nlines=['G1']\n[blocks.comment]\nlines=['([TEXT])']").is_ok()
    );
    assert!(!errors("[blocks.first_header]\nlines=[]").is_empty());
}

#[test]
fn missing_motion_blocks() {
    let mut s = MemStore::new();
    s.insert_toml("id='e'\nversion='1.0'\n[arcs]\nenabled=false")
        .unwrap();
    let r = resolve_post(&s, &DefRef::parse("e").unwrap(), None).unwrap();
    match Post::load(&r) {
        Err(PostError::Invalid(e)) => {
            assert_eq!(e.len(), 4, "rapid, feed, program_end, dialect: {e:?}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn noop_and_unset_blocks() {
    let p = load("[blocks.dwell]\nmode='noop'\n[blocks.footer]\nlines=['M30']\n[blocks.footer2]\nmode='remove'")
        .err();
    assert!(p.is_some(), "footer2 is not a block");
    let p = load("[blocks.dwell]\nmode='noop'\n[blocks.footer]\nmode='remove'")
        .unwrap()
        .post;
    assert!(p.blocks["dwell"].noop);
    assert!(p.declares_block("dwell"));
    assert!(!p.declares_block("footer"), "removed is unset");
    assert!(!p.declares_block("header"), "absent is unset");
    assert!(p.declares_block("rapid"));
}

#[test]
fn noop_on_a_block_that_moves_the_machine_is_invalid() {
    for b in [
        "rapid",
        "plunge",
        "first_feed",
        "arc_cw",
        "cycle_point",
        "cycle_drill",
        "cycle_tap",
        "cutter_comp_left",
        "rotary_index",
        "rotary_clamp",
        "rotary_unclamp",
        "manual_nc",
    ] {
        let e = errors(&format!("[blocks.{b}]\nmode='noop'"));
        assert!(
            e.iter()
                .any(|m| m.contains(&format!("blocks.{b}")) && m.contains("no-op")),
            "{b}: {e:?}"
        );
    }
}

#[test]
fn a_required_block_emptied_by_remove_is_invalid() {
    let e = errors(
        "[arcs]\nenabled=true\n[blocks.arc_cw]\nmode='remove'\n[blocks.arc_ccw]\nlines=['G3']",
    );
    assert!(
        e.iter().any(|m| m.contains("`arc_cw` is required")),
        "{e:?}"
    );
}

#[test]
fn program_end_is_required_and_a_noop_declares_it() {
    let e = errors("[blocks.program_end]\nmode='remove'");
    assert!(
        e.iter()
            .any(|m| m.contains("`program_end` is required") && m.contains("mode = \"noop\"")),
        "{e:?}"
    );
    let p = load("[blocks.program_end]\nmode='noop'").unwrap().post;
    assert!(p.declares_block("program_end"));
    let p = load("[blocks.program_start]\nlines=['(start)']\n[program]\npercent=true")
        .unwrap()
        .post;
    assert!(p.program.percent);
    assert!(!load("").unwrap().post.program.percent, "off by default");
}

#[test]
fn o_number_is_a_whole_number() {
    let opt = |ty: &str, default: &str| {
        format!("[options.o_number]\ntype='{ty}'\ndefault={default}\nhelp='Program number.'")
    };
    let has = |extra: &str, needle: &str| {
        let e = errors(extra);
        assert!(e.iter().any(|m| m.contains(needle)), "{needle}: {e:?}");
    };
    has(&opt("text", "'O1'"), "options.o_number must be a number");
    has(
        &opt("number", "1.5"),
        "options.o_number must be a whole number",
    );
    has(
        &opt("number", "-2"),
        "options.o_number must be a whole number",
    );
    has(
        &format!("{}\nvalue=2.5", opt("number", "0")),
        "options.o_number must be a whole number",
    );
    assert!(load(&format!("{}\nvalue=1234", opt("number", "0"))).is_ok());
}

#[test]
fn tool_length_method_parses_and_a_length_code_needs_g43_h() {
    assert_eq!(
        load("").unwrap().post.tool_length.method,
        LengthMethod::G43H
    );
    for (m, want) in [
        ("g43_h", LengthMethod::G43H),
        ("g43_1", LengthMethod::G431),
        ("none", LengthMethod::None),
    ] {
        let p = load(&format!("[tool_length]\nmethod = '{m}'"))
            .unwrap()
            .post;
        assert_eq!(p.tool_length.method, want);
        assert_eq!(want.as_str(), m);
    }
    assert!(matches!(
        load("[tool_length]\nmethod = 'g43'"),
        Err(PostError::Read(_))
    ));
    let block = "[blocks.tool_length]\nlines = ['G43 H[T]']";
    assert!(load(&format!("[tool_length]\nmethod = 'g43_h'\n{block}")).is_ok());
    for m in ["none", "g43_1"] {
        let e = errors(&format!("[tool_length]\nmethod = '{m}'\n{block}"));
        assert!(
            e.iter()
                .any(|x| x.contains("blocks.tool_length writes a length code")
                    && x.contains(&format!("tool_length.method = \"{m}\""))),
            "{m}: {e:?}"
        );
    }
    // A post that writes G43 on its M6 line declares the block a no-op.
    let p = load("[tool_length]\nmethod = 'none'\n[blocks.tool_length]\nmode = 'noop'");
    assert!(p.is_ok(), "{p:?}");
}

/// A post that `MIN` would be without its end block, as a standalone file.
fn standalone(extra: &str) -> Result<LoadedPost, PostError> {
    let mut s = MemStore::new();
    s.insert_toml(&format!(
        "id = 'v'\nversion = '1.0'\n{extra}\n[arcs]\nenabled = false\n\
         [blocks.rapid]\nlines = ['G0 [X]']\n[blocks.feed]\nlines = ['G1 [X]']\n\
         [blocks.footer]\nlines = ['M30']\n\
         [dialect]\ng_codes = ['G0', 'G1']\nm_codes = ['M30']\naxes = ['X', 'Y', 'Z']"
    ))
    .unwrap();
    Post::load(&resolve_post(&s, &DefRef::parse("v").unwrap(), None).unwrap())
}

/// A post imported before #79 has no end block: its footer writes the end,
/// so the end is an implicit no-op, with a warning to import it again.
#[test]
fn an_imported_post_without_an_end_gets_a_noop_end_and_a_warning() {
    let l = standalone("origin = 'imported'").unwrap();
    assert!(l.post.blocks["program_end"].noop);
    assert!(l.post.declares_block("program_end"));
    assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);
    assert!(
        l.warnings[0].contains("import the post again"),
        "{:?}",
        l.warnings
    );
    // An imported post with its end block declared loads without a warning.
    let l = standalone("origin = 'imported'\n[blocks.program_end]\nmode = 'noop'").unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    // A hand-written post with no end is still refused.
    match standalone("") {
        Err(PostError::Invalid(e)) => {
            assert!(
                e.iter().any(|m| m.contains("`program_end` is required")),
                "{e:?}"
            )
        }
        other => panic!("{other:?}"),
    }
    match standalone("origin = 'reviewed'") {
        Err(PostError::Invalid(_)) => {}
        other => panic!("{other:?}"),
    }
}

/// The blocks a post that offers every style needs (#80).
const STYLE_BLOCKS: &str = "[blocks.tool_change]\nlines = ['T[T] M6']\n\
    [blocks.tool_pause]\nlines = ['M0']\n[blocks.tool_probe]\nlines = ['M0']\n";

#[test]
fn tool_change_styles_default_to_one_file_per_tool() {
    use fluut_model::machine::ToolChangeStyle as S;
    let p = load("").unwrap().post;
    assert_eq!(p.tool_change.styles, [S::OneFilePerTool]);
    assert!(p.tool_change.m6_note.is_empty());
    assert!(!p.machine_moves.g53);
    assert_eq!(p.park.method, ParkMethod::None);
    let p = load(&format!(
        "{STYLE_BLOCKS}[tool_change]\n\
         styles = ['one_file_per_tool', 'pause', 'm6_touch_off', 'm6_tool_table']\n\
         m6_note = 'Needs the M6 macro.'\n\
         [machine_moves]\ng53 = true\n\
         [park]\ng28 = 'homing'\ng30 = 'stored'\nmethod = 'g53'\nposition = [10, 20]"
    ))
    .unwrap()
    .post;
    assert_eq!(p.tool_change.styles, S::ALL);
    assert_eq!(p.tool_change.m6_note, "Needs the M6 macro.");
    assert_eq!(p.park.g28, G28Meaning::Homing);
    assert_eq!(p.park.g30, G30Meaning::Stored);
    assert_eq!(p.park.position, Some([10.0, 20.0]));
}

#[test]
fn each_style_needs_what_it_writes() {
    let has = |extra: &str, want: &str| {
        let e = errors(extra);
        assert!(e.iter().any(|x| x.contains(want)), "{want} in {e:?}");
    };
    has("[tool_change]\nstyles = []", "offers no tool change style");
    has(
        "[tool_change]\nstyles = ['m6_tool_table']",
        "blocks.tool_change",
    );
    has(
        "[tool_change]\nstyles = ['pause']\n[blocks.tool_pause]\nlines = ['M0']",
        "blocks.tool_probe",
    );
    // Without a tool table, M6 with a tool table is not offered: a post
    // that lists only it offers nothing.
    has(
        &format!(
            "{STYLE_BLOCKS}[tool_change]\nstyles = ['m6_tool_table']\n[tool_length]\nmethod = 'g43_1'"
        ),
        "offers no tool change style",
    );
    has(
        "[tool_length]\nmethod = 'g43_1'\ntouch_off_g43 = true",
        "touch_off_g43",
    );
    has(
        "[tool_length]\nm6_applies_length = true",
        "m6_applies_length",
    );
    has("[park]\nmethod = 'g28'", "park.method = \"g28\"");
    has(
        "[park]\nmethod = 'g30'\ng30 = 'none'",
        "park.method = \"g30\"",
    );
    has(
        "[park]\nmethod = 'g53'\nposition = [0, 0]",
        "machine_moves.g53",
    );
    has(
        "[machine_moves]\ng53 = true\n[park]\nmethod = 'g53'",
        "park.position",
    );
    // A probing cycle needs its lines.
    has(
        "[probe]\ng38_2 = true\n[blocks.tool_probe_cycle]\nmode = 'remove'",
        "probe.g38_2 is set, so blocks.tool_probe_cycle needs lines",
    );
    // A stop and a re-probe that write nothing would skip the change.
    for b in ["tool_pause", "tool_probe", "tool_probe_cycle"] {
        has(&format!("[blocks.{b}]\nmode = 'noop'"), "cannot be a no-op");
    }
    // Masso: no G43, but M6 applies the stored length.
    let ok = load(&format!(
        "{STYLE_BLOCKS}[tool_change]\nstyles = ['m6_tool_table']\n\
         [tool_length]\nmethod = 'none'\nm6_applies_length = true"
    ));
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn without_a_tool_table_m6_with_a_tool_table_is_not_offered() {
    use fluut_model::machine::ToolChangeStyle as S;
    for method in ["g43_1", "none"] {
        let l = load(&format!(
            "{STYLE_BLOCKS}[tool_change]\nstyles = ['one_file_per_tool', 'm6_tool_table']\n\
             [tool_length]\nmethod = '{method}'"
        ))
        .unwrap();
        assert_eq!(l.post.tool_change.styles, [S::OneFilePerTool], "{method}");
        assert!(
            l.warnings.iter().any(|w| w.contains("no tool table")),
            "{:?}",
            l.warnings
        );
    }
}

/// The offsets a post can write (#82): a post that declares none runs in
/// the controller's default, G54.
#[test]
fn work_offsets_default_to_g54() {
    let p = load("").unwrap().post;
    assert_eq!(p.work_offsets.list(), ["G54"]);
    assert_eq!(p.work_offsets.find("G54").as_deref(), Some("G54"));
    assert_eq!(p.work_offsets.find("G55"), None);
}

/// Named codes and numbered forms (D18): `G54.1 P`, `G59 P`, `E`.
#[test]
fn work_offsets_list_codes_and_numbered_forms() {
    let p = load(
        "[blocks.setup_start]\nlines = ['[WORK_OFFSET]']\n\
         [work_offsets]\ncodes = ['G54', 'G55']\n\
         numbered = [{ prefix = 'G54.1 P', first = 1, last = 3 }, { prefix = 'E', first = 1, last = 2 }]\n\
         [dialect]\nadd_words = ['P', 'E']",
    )
    .unwrap()
    .post;
    let w = &p.work_offsets;
    assert_eq!(
        w.list(),
        ["G54", "G55", "G54.1 P1", "G54.1 P2", "G54.1 P3", "E1", "E2"]
    );
    // A Setup's text is matched as words and written in the post's form.
    assert_eq!(w.find("g055").as_deref(), Some("G55"));
    assert_eq!(w.find(" G54.1P2 ").as_deref(), Some("G54.1 P2"));
    assert_eq!(w.find("G54.1 P02").as_deref(), Some("G54.1 P2"));
    assert_eq!(w.find("e2").as_deref(), Some("E2"));
    for no in [
        "G56",
        "G54.1 P4",
        "G54.1 P0",
        "G54.1",
        "E3",
        "G54.1 P1.5",
        "",
        "nonsense",
    ] {
        assert_eq!(w.find(no), None, "{no}");
    }
    assert_eq!(w.describe(), "G54, G55, G54.1 P1 to G54.1 P3, E1 to E2");
}

#[test]
fn work_offset_declarations_are_checked() {
    let has = |extra: &str, want: &str| {
        let e = errors(extra);
        assert!(e.iter().any(|x| x.contains(want)), "{want}: {e:?}");
    };
    has(
        "[work_offsets]\ncodes = []",
        "work_offsets offers no work offset",
    );
    has(
        "[blocks.setup_start]\nlines = ['[WORK_OFFSET]']\n[work_offsets]\ncodes = ['G54', 'X']",
        "work_offsets.codes: `X` is not a code",
    );
    has(
        "[blocks.setup_start]\nlines = ['[WORK_OFFSET]']\n\
         [work_offsets]\nnumbered = [{ prefix = 'G54.1 P1', first = 1, last = 9 }]",
        "must end with the letter of the number",
    );
    has(
        "[blocks.setup_start]\nlines = ['[WORK_OFFSET]']\n\
         [work_offsets]\nnumbered = [{ prefix = 'G54.1 P', first = 5, last = 4 }]",
        "first must be at least 1 and at most last",
    );
    has(
        "[blocks.setup_start]\nlines = ['[WORK_OFFSET]']\n\
         [work_offsets]\nnumbered = [{ prefix = 'G54.1 P', first = 1, last = 4000000000 }]",
        "at most 1000 offsets in one form",
    );
    // The letter of a numbered form is a word the dialect lists.
    has(
        "[blocks.setup_start]\nlines = ['[WORK_OFFSET]']\n\
         [work_offsets]\nnumbered = [{ prefix = 'E', first = 1, last = 18 }]",
        "work_offsets writes the word E, which dialect.words does not list",
    );
    // More than one offset, but no block writes the Setup's choice.
    has(
        "[work_offsets]\ncodes = ['G54', 'G55']",
        "no block writes [WORK_OFFSET]",
    );
}

#[test]
fn the_builtin_posts_declare_their_controllers_offsets() {
    let load_builtin = |id: &str| {
        let s = crate::builtin::builtin_store();
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        Post::load(&r).unwrap().post
    };
    let nine = [
        "G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3",
    ];
    for id in [
        "fluut/gcode",
        "fluut/linuxcnc",
        "fluut/linuxcnc-4x",
        "fluut/reprap",
        "fluut/reprap-4x",
    ] {
        assert_eq!(load_builtin(id).work_offsets.list(), nine, "{id}");
    }
    // Marlin's are a build option (#39): the zero in use is the only one.
    assert_eq!(load_builtin("fluut/marlin").work_offsets.list(), ["G54"]);
    // PathPilot and PlanetCNC have G54.1 P as well (#36, D18).
    for id in ["fluut/pathpilot", "fluut/pathpilot-4x", "fluut/planetcnc"] {
        let w = load_builtin(id).work_offsets;
        assert_eq!(w.codes, nine, "{id}");
        assert!(w.find("G54.1 P500").is_some(), "{id}");
        assert!(w.find("G54.1 P501").is_none(), "{id}");
    }
    // Mach3 has six and G59 P7 to P254, whose first six numbers are G54 to
    // G59 again; Mach4 G54.1 P1 to P248; UCCNC six alone (#38, D18).
    for id in ["fluut/mach3", "fluut/mach3-4x"] {
        let w = load_builtin(id).work_offsets;
        assert_eq!(w.codes, nine[..6], "{id}");
        for (offset, has) in [
            ("G59 P6", false),
            ("G59 P7", true),
            ("G59 P254", true),
            ("G59 P255", false),
            ("G54.1 P1", false),
        ] {
            assert_eq!(w.find(offset).is_some(), has, "{id}: {offset}");
        }
    }
    for id in ["fluut/mach4", "fluut/mach4-4x"] {
        let w = load_builtin(id).work_offsets;
        assert_eq!(w.codes, nine[..6], "{id}");
        for (offset, has) in [
            ("G54.1 P1", true),
            ("G54.1 P248", true),
            ("G54.1 P249", false),
            ("G59 P7", false),
        ] {
            assert_eq!(w.find(offset).is_some(), has, "{id}: {offset}");
        }
    }
    for id in ["fluut/uccnc", "fluut/uccnc-4x"] {
        assert_eq!(load_builtin(id).work_offsets.list(), nine[..6], "{id}");
    }
    // Masso G3 has G54.1 P1 to P100, and Centroid E1 to E18 (#40, D18).
    for (id, first, last, beyond) in [
        ("fluut/masso", "G54.1 P1", "G54.1 P100", "G54.1 P101"),
        ("fluut/masso-4x", "G54.1 P1", "G54.1 P100", "G54.1 P0"),
        ("fluut/centroid", "E1", "E18", "E19"),
        ("fluut/centroid-4x", "E1", "E18", "G54.1 P1"),
    ] {
        let w = load_builtin(id).work_offsets;
        assert_eq!(w.codes, nine[..6], "{id}");
        assert!(w.find(first).is_some() && w.find(last).is_some(), "{id}");
        assert!(w.find(beyond).is_none(), "{id}: {beyond}");
    }
    // Grbl 1.1 has six (D18).
    assert_eq!(load_builtin("fluut/grbl").work_offsets.list(), nine[..6]);
}

/// The controller's limits and codes (#83): what a post that declares
/// nothing gets, and what is wrong with a declaration.
#[test]
fn controller_limits_default_to_none_and_are_checked() {
    let p = load("").unwrap().post;
    assert_eq!(p.dwell, Dwell::default());
    assert!(p.spindle.controlled);
    assert_eq!(
        (p.spindle.min_rpm, p.spindle.max_rpm, p.feed.max),
        (0.0, 0.0, 0.0)
    );
    assert_eq!(p.coolant.kinds, [CoolantKind::Flood, CoolantKind::Mist]);
    assert_eq!(p.optional_stop.method, OptionalStopMethod::Native);
    let p = load(
        "[dwell]\nmin = 0.01\nmax = 327.67\n[spindle]\ncontrolled = false\nmax_rpm = 24000\n\
         [coolant]\nkinds = []\n[optional_stop]\nmethod = 'drop'\n[feed]\nmax = 5000",
    )
    .unwrap()
    .post;
    assert_eq!((p.dwell.min, p.dwell.max), (0.01, 327.67));
    assert!(!p.spindle.controlled);
    assert!(p.coolant.kinds.is_empty());
    assert_eq!(p.optional_stop.method, OptionalStopMethod::Drop);
    assert_eq!(p.feed.max, 5000.0);
    let e = errors("[dwell]\nmin = 2\nmax = 1\n[spindle]\nmin_rpm = -1\n[feed]\nmax = -5");
    for want in [
        "dwell.min must not be above dwell.max",
        "spindle.min_rpm must be 0 (no limit) or more",
        "feed.max must be 0 (no limit) or more",
    ] {
        assert!(e.iter().any(|x| x == want), "{want}: {e:?}");
    }
}

/// The prompt asks the operator only where the program cannot switch the
/// spindle, and it cannot be a no-op: the operator must be asked.
#[test]
fn the_spindle_prompt_is_for_a_spindle_the_program_cannot_switch() {
    let prompt = "[blocks.spindle_prompt]\nlines = ['M0']";
    let e = errors(prompt);
    assert!(
        e.iter().any(|x| x.contains("spindle.controlled = true")),
        "{e:?}"
    );
    assert!(load(&format!("{prompt}\n[spindle]\ncontrolled = false")).is_ok());
    let e = errors("[spindle]\ncontrolled = false\n[blocks.spindle_prompt]\nmode = 'noop'");
    assert!(
        e.iter()
            .any(|x| x.contains("spindle_prompt cannot be a no-op")),
        "{e:?}"
    );
}

#[test]
fn the_spindle_start_delay_is_seconds() {
    let opt = |v: &str| {
        format!(
            "[options.spindle_start_delay]\ntype = 'number'\ndefault = 0\nhelp = 'h'\nvalue = {v}"
        )
    };
    assert!(load(&opt("1.5")).is_ok());
    let e = errors(&opt("-1"));
    assert!(
        e.iter()
            .any(|x| x.contains("spindle_start_delay must be >= 0")),
        "{e:?}"
    );
    let e = errors("[options.spindle_start_delay]\ntype = 'text'\ndefault = 'x'\nhelp = 'h'");
    assert!(e.iter().any(|x| x.contains("must be a number")), "{e:?}");
}

/// The program text form (#84): at least one comment form, each once, and
/// line numbers that start within the controller's highest.
#[test]
fn text_form_declarations_are_checked() {
    let has = |extra: &str, needle: &str| {
        let e = errors(extra);
        assert!(e.iter().any(|m| m.contains(needle)), "{needle}: {e:?}");
    };
    let p = load("").unwrap().post;
    assert_eq!(p.comments.styles, [CommentStyle::Parentheses]);
    assert!(!p.comments.nesting);
    assert_eq!(p.output.characters, Characters::Ascii);
    assert_eq!(p.output.max_line_length, 0);
    assert_eq!(p.line_numbering.maximum, 99_999);
    let p = load(
        "[comments]\nstyles = ['colon_line', 'semicolon', 'apostrophe']\nnesting = true\n\
         [output]\ncharacters = 'unicode'\nmax_line_length = 80",
    )
    .unwrap()
    .post;
    assert_eq!(
        p.comments.styles,
        [
            CommentStyle::ColonLine,
            CommentStyle::Semicolon,
            CommentStyle::Apostrophe
        ]
    );
    assert_eq!(p.output.max_line_length, 80);
    has(
        "[comments]\nstyles = []",
        "comments.styles must list at least one",
    );
    has(
        "[comments]\nstyles = ['semicolon', 'semicolon']",
        "lists \"semicolon\" twice",
    );
    has(
        "[line_numbering]\nstart = 10\nmaximum = 9",
        "line_numbering.start must be <= line_numbering.maximum",
    );
    assert!(load("[comments]\nstyles = ['hash']").is_err());
}

/// A cycle block's line must give every word the hole depends on, and leave
/// to the engine the codes it counts on (#86).
#[test]
fn a_cycle_block_says_what_the_hole_needs() {
    const REST: &str = "[blocks.cycle_point]\nlines=['[X] [Y]']\n\
        [blocks.cycle_end]\nlines=['G80']\n[words.F]\nprefix='F'\n";
    let has = |block: &str, line: &str, needle: &str| {
        let e = errors(&format!("{REST}[blocks.{block}]\nlines=['{line}']"));
        assert!(e.iter().any(|m| m.contains(needle)), "{needle}: {e:?}");
    };
    has(
        "cycle_drill",
        "[CYCLE_RETURN] G81 R[CYCLE_R]",
        "blocks.cycle_drill does not write [CYCLE_Z]",
    );
    has(
        "cycle_drill",
        "[CYCLE_RETURN] G81 Z[CYCLE_Z]",
        "does not write [CYCLE_R]",
    );
    has(
        "cycle_drill",
        "G81 Z[CYCLE_Z] R[CYCLE_R]",
        "does not write [CYCLE_RETURN]",
    );
    has(
        "cycle_drill",
        "G99 G81 Z[CYCLE_Z] R[CYCLE_R]",
        "blocks.cycle_drill writes G99",
    );
    for kind in ["peck", "chip_break"] {
        has(
            &format!("cycle_{kind}"),
            "[CYCLE_RETURN] G83 Z[CYCLE_Z] R[CYCLE_R]",
            "does not write [CYCLE_Q]",
        );
    }
    has(
        "cycle_tap",
        "[CYCLE_RETURN] G84 Z[CYCLE_Z] R[CYCLE_R]",
        "does not write [CYCLE_PITCH] or [CYCLE_F] or [F]",
    );
    has(
        "cycle_tap",
        "[CYCLE_RETURN]G95G84 Z[CYCLE_Z] R[CYCLE_R] [F]",
        "blocks.cycle_tap writes G95",
    );
    // Written at every hole, a tap needs neither the R plane nor the return.
    let p = load(&format!(
        "{REST}[cycles]\nevery_hole=['tap']\n\
         [blocks.cycle_tap]\nlines=['G33.1 Z[CYCLE_Z] K[CYCLE_PITCH]']"
    ))
    .unwrap()
    .post;
    assert!(p.declares_cycle(CycleName::Tap));
    assert!(!p.declares_cycle(CycleName::Drill));
}

/// The option `cycle_return` chooses among G98 and G99; its choices are the
/// ones the controller has (#86).
#[test]
fn the_cycle_return_option_names_return_planes() {
    let cycle = "[blocks.cycle_drill]\nlines=['[CYCLE_RETURN] G81 Z[CYCLE_Z] R[CYCLE_R]']\n\
                 [blocks.cycle_point]\nlines=['[X] [Y]']\n[blocks.cycle_end]\nlines=['G80']\n";
    let o = |ty: &str| format!("{cycle}[options.cycle_return]\nhelp='h'\ndefault='initial'\n{ty}");
    let e = errors(&o("type='choice'\nchoices=['initial','top']")).join("\n");
    assert!(e.contains("`top` is not a return plane"), "{e}");
    let e = errors(&o("type='text'")).join("\n");
    assert!(e.contains("options.cycle_return must be a choice"), "{e}");
    let p = load(&o("type='choice'\nchoices=['initial']")).unwrap().post;
    assert_eq!(p.cycle_returns(), [CycleReturn::Initial]);
    assert_eq!(
        load("").unwrap().post.cycle_returns(),
        [CycleReturn::RPlane]
    );
}

/// A post with no cycle blocks does not have the option `cycle_return`
/// (#115): nothing would read it. A value set for it is reported.
#[test]
fn a_post_without_cycles_drops_the_cycle_return_option() {
    let o = "[options.cycle_return]\nhelp='h'\ndefault='initial'\ntype='choice'\n\
             choices=['initial']\n";
    let l = load(o).unwrap();
    assert!(l.post.options.is_empty());
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let l = load(&format!("{o}value='initial'")).unwrap();
    assert!(l.post.options.is_empty());
    assert_eq!(
        l.warnings,
        ["option `cycle_return` is set by c@1.0, but the post does not declare it; ignored"]
    );
    let has = |id: &str| {
        let s = crate::builtin::builtin_store();
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        Post::load(&r)
            .unwrap()
            .post
            .options
            .contains_key(CYCLE_RETURN)
    };
    assert!(!has("fluut/grbl"));
    assert!(has("fluut/gcode") && has("fluut/linuxcnc"));
}
