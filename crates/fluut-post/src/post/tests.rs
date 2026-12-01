// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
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
    has("[cycles]\nenabled=true", "`cycle_point`");
    has("[arcs]\ncentre_mode='r'", "max_sweep_deg <= 180");
    has("[arcs]\nmax_sweep_deg=0", "(0, 360]");
    has("[arcs]\nmin_radius=10.0\nmax_radius=1.0", "min_radius");
    has("[output]\ndecimal_char=''", "decimal_char");
    has("[line_numbering]\nincrement=0", "increment");
    has("[words.X]\ndecimals=12", "words.X.decimals");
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
        Err(PostError::Invalid(e)) => assert_eq!(e.len(), 3, "rapid, feed, program_end: {e:?}"),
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
        "cutter_comp_left",
        "rotary_index",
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
         [blocks.footer]\nlines = ['M30']"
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
