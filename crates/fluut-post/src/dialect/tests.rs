// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::builtin::{BUILTIN_POSTS, builtin_store};
use crate::resolve_post;
use fluut_model::{DefRef, MemStore};

/// A post over the built-in `over` with `body`.
fn post_over(over: &str, body: &str) -> Post {
    let mut s = builtin_store();
    s.insert_toml(&format!(
        "id = 'test/p'\nversion = '1.0'\nextends = '{over}@1'\n{body}"
    ))
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("test/p").unwrap(), None).unwrap();
    Post::load(&r).unwrap().post
}

fn builtin(id: &str) -> Post {
    let r = resolve_post(&builtin_store(), &DefRef::parse(id).unwrap(), None).unwrap();
    Post::load(&r).unwrap().post
}

fn fault(post: &Post, line: &str) -> Fault {
    Checker::new(post)
        .line(line)
        .expect_err(&format!("{line:?} should be refused"))
}

fn ok(post: &Post, line: &str) {
    if let Err(f) = Checker::new(post).line(line) {
        panic!("{line:?}: {f:?}");
    }
}

#[test]
fn codes_are_normalised() {
    assert_eq!(normalise_code("G00").as_deref(), Some("G0"));
    assert_eq!(normalise_code("g01").as_deref(), Some("G1"));
    assert_eq!(normalise_code("G38.20").as_deref(), Some("G38.2"));
    assert_eq!(normalise_code("G59.1").as_deref(), Some("G59.1"));
    assert_eq!(normalise_code("M06").as_deref(), Some("M6"));
    assert_eq!(normalise_code("G1.0").as_deref(), Some("G1"));
    assert_eq!(normalise_code("G"), None);
    assert_eq!(normalise_code("G-1"), None);
    assert_eq!(normalise_code("GX"), None);
}

#[test]
fn the_root_accepts_its_own_lines() {
    let p = builtin("fluut/gcode");
    for l in [
        "G21",
        "G17 G40 G49 G80 G90 G94",
        "(Top)",
        "G54",
        "T1 M6",
        "G43 H1",
        "S18000 M3",
        "G0 X0 Y0 Z25",
        "G1 X-0.5 Y.5 Z-2 F300",
        "G18 G2 X28 Z-5 I3 K0",
        "G99 G83 X5 Y5 Z-6 R2 Q1.5 F200",
        "G4 P0.5",
        "G53 G0 Z0",
        "G91 G30 X0 Y0",
        "M0 (Change to T2: 3 mm ball)",
        "G0X1Y2",
        "g0 x1",
        "G00 G01",
        "M30",
        "",
    ] {
        ok(&p, l);
    }
}

#[test]
fn a_code_the_controller_lacks_is_refused_with_its_list() {
    let f = fault(&builtin("fluut/grbl"), "G59.1");
    assert_eq!(f.code, "G59.1");
    assert!(f.why.contains("does not accept G59.1"), "{}", f.why);
    assert!(f.why.contains("dialect.g_codes"), "{}", f.why);
    let f = fault(&builtin("fluut/gcode"), "M98 P100");
    assert_eq!(f.code, "M98");
    assert!(f.why.contains("dialect.m_codes"), "{}", f.why);
}

#[test]
fn a_code_another_declaration_covers_needs_that_declaration() {
    let grbl = builtin("fluut/grbl");
    // grbl has no canned cycles, no M6 and only G43.1.
    let f = fault(&grbl, "G99 G81 X0 Y0 Z-1 R1 F100");
    assert_eq!(f.code, "G99");
    assert!(f.why.contains("cycles.supported"), "{}", f.why);
    let f = fault(&grbl, "G81 X0");
    assert_eq!(f.code, "G81");
    let f = fault(&grbl, "T2 M6");
    assert_eq!(f.code, "M6");
    assert!(f.why.contains("tool_change.styles"), "{}", f.why);
    let f = fault(&grbl, "G43 H2");
    assert!(f.why.contains("tool_length.method"), "{}", f.why);
    ok(&grbl, "G43.1 Z1");
    // No cutter compensation blocks: no G41.
    let f = fault(&grbl, "G41 D1");
    assert!(f.why.contains("cutter_comp"), "{}", f.why);
    // A post that declares the feature accepts its code.
    let p = post_over("fluut/gcode", "[machine_moves]\ng53 = false");
    let f = fault(&p, "G53 G0 Z0");
    assert!(f.why.contains("machine_moves.g53"), "{}", f.why);
    let p = post_over("fluut/gcode", "[feed]\nrotary_method = 'inverse_time'");
    ok(&p, "G93 G1 X1 F10");
    let f = fault(&builtin("fluut/gcode"), "G93");
    assert!(f.why.contains("feed.rotary_method"), "{}", f.why);
}

#[test]
fn an_axis_word_needs_the_axis() {
    let f = fault(&builtin("fluut/gcode"), "G0 A90");
    assert_eq!(f.code, "A90");
    assert!(f.why.contains("rotary"), "{}", f.why);
    ok(&builtin("fluut/linuxcnc-4x"), "G0 A90");
    let f = fault(&builtin("fluut/linuxcnc-4x"), "G0 B90");
    assert_eq!(f.code, "B90");
    let f = fault(&builtin("fluut/gcode"), "G0 W1");
    assert!(f.why.contains("no W axis"), "{}", f.why);
    let f = fault(&builtin("fluut/grbl"), "G1 Q1");
    assert!(f.why.contains("word Q"), "{}", f.why);
}

#[test]
fn a_decimal_where_a_whole_number_is_needed_is_refused() {
    let p = builtin("fluut/gcode");
    let f = fault(&p, "T1.5 M6");
    assert_eq!(f.code, "T1.5");
    assert!(f.why.contains("whole number"), "{}", f.why);
    ok(&p, "T01 M6");
    let f = fault(&p, "N10.5 G0 X1");
    assert_eq!(f.code, "N10.5");
}

#[test]
fn a_word_with_too_many_digits_is_refused() {
    let p = post_over("fluut/gcode", "[dialect]\nmax_digits = 6");
    ok(&p, "G1 X123.456");
    let f = fault(&p, "G1 X1234.567");
    assert_eq!(f.code, "X1234.567");
    assert!(f.why.contains("at most 6"), "{}", f.why);
}

#[test]
fn what_is_not_a_word_is_refused() {
    let p = builtin("fluut/gcode");
    let f = fault(&p, "G0 [X]");
    assert_eq!(f.code, "[");
    let f = fault(&p, "G1 X");
    assert!(f.why.contains("has no number"), "{}", f.why);
    let f = fault(&p, "M0 (Change the tool");
    assert!(f.why.contains("not closed"), "{}", f.why);
    let f = fault(&p, "#1 = 5");
    assert_eq!(f.code, "#");
    let f = fault(&p, "G0 X1 2");
    assert!(f.why.contains("without a word letter"), "{}", f.why);
    let f = fault(&p, "G-1");
    assert!(f.why.contains("not a G code"), "{}", f.why);
    // The root has no `%` lines and no program number.
    let f = fault(&p, "%");
    assert!(f.why.contains("program.percent"), "{}", f.why);
    let f = fault(&p, "O1001");
    assert!(f.why.contains("o_number"), "{}", f.why);
}

#[test]
fn the_posts_own_forms_are_read() {
    let p = post_over(
        "fluut/gcode",
        "[output]\ncomment_start = ';'\ncomment_end = ''\ndecimal_char = ','",
    );
    ok(&p, "N0001;6 mm flat (anything [here]");
    ok(&p, "N0002G20 G90");
    ok(&p, "G0 X+0,5000 Y-0,25");
    let f = fault(&p, "(not a comment here)");
    assert_eq!(f.code, "(");
    let p = post_over(
        "fluut/gcode",
        "[program]\npercent = true\n[words.O]\nprefix = 'O'\ndecimals = 0\n\
         [options.o_number]\ntype = 'number'\ndefault = 0\nmin = 0\nhelp = 'Program number.'",
    );
    ok(&p, "%");
    ok(&p, "O1001");
    let f = fault(&p, "O1001.5");
    assert!(f.why.contains("whole number"), "{}", f.why);
    let p = post_over("fluut/gcode", "[dialect]\npercent = true");
    ok(&p, "%");
    let f = fault(&p, "% x");
    assert_eq!(f.code, "%");
}

#[test]
fn g28_homes_named_axes_where_g28_is_homing() {
    let p = post_over("fluut/gcode", "[park]\ng28 = 'homing'\nmethod = 'g28'");
    ok(&p, "G28 X Y");
    let f = fault(&p, "G0 X Y");
    assert!(f.why.contains("has no number"), "{}", f.why);
    let f = fault(&builtin("fluut/gcode"), "G28 X Y");
    assert!(f.why.contains("has no number"), "{}", f.why);
}

#[test]
fn a_declaration_is_read_as_codes_and_letters() {
    let d = Dialect {
        g_codes: vec!["G0".into(), "X1".into(), "G".into(), "M3".into()],
        m_codes: vec!["M3".into(), "M3.x".into()],
        words: vec!["X".into(), "XY".into(), "x".into(), "G".into()],
        integer_words: vec!["T".into(), "".into()],
        ..Dialect::default()
    };
    let e = declaration_errors(&d);
    for bad in [
        "`X1`",
        "`G` is not a code",
        "`M3` is not",
        "`M3.x`",
        "`XY`",
        "`x`",
        "`G` is not listed",
        "``",
    ] {
        assert!(e.iter().any(|x| x.contains(bad)), "{bad}: {e:?}");
    }
    assert_eq!(e.len(), 8, "{e:?}");
}

#[test]
fn every_post_declares_its_dialect() {
    let mut s = MemStore::new();
    s.insert_toml(
        "id = 'bare'\nversion = '1.0'\n[arcs]\nenabled = false\n\
         [blocks.rapid]\nlines = ['G0 [X]']\n[blocks.feed]\nlines = ['G1 [X]']\n\
         [blocks.program_end]\nlines = ['M30']",
    )
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("bare").unwrap(), None).unwrap();
    let e = Post::load(&r).unwrap_err().to_string();
    assert!(e.contains("section `dialect` is required"), "{e}");
}

/// Each governed code names a key its capability declares, so the check
/// stays in step with the declarations (`capability.rs`).
#[test]
fn every_governed_item_names_its_capabilitys_declaration() {
    let g = governed(&builtin("fluut/gcode"));
    assert!(!g.is_empty());
    for x in &g {
        assert!(
            x.capability.declared_by().contains(&x.by),
            "{} by {}: not a key of {}",
            x.item,
            x.by,
            x.capability
        );
    }
}

/// One declaration per code: a built-in post never lists in `[dialect]` a
/// code, letter or form that another declaration covers.
#[test]
fn builtin_dialects_leave_governed_codes_to_their_declarations() {
    let s = builtin_store();
    for (id, _) in BUILTIN_POSTS {
        if id.contains("/mixin/") {
            continue;
        }
        let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
        let p = Post::load(&r).unwrap().post;
        let d = p.dialect.clone().unwrap();
        let listed: Vec<Item> = d
            .g_codes
            .iter()
            .filter_map(|c| normalise_code(c).map(Item::G))
            .chain(
                d.m_codes
                    .iter()
                    .filter_map(|c| normalise_code(c).map(Item::M)),
            )
            .chain(
                d.words
                    .iter()
                    .filter_map(|w| w.chars().next().map(Item::Letter)),
            )
            .chain(d.percent.then_some(Item::Percent))
            .collect();
        for x in governed(&p) {
            assert!(
                !listed.contains(&x.item),
                "{id}: dialect lists {}, which {} declares",
                x.item,
                x.by
            );
        }
        assert!(declaration_errors(&d).is_empty(), "{id}");
    }
}

#[test]
fn a_posts_templates_give_its_dialect() {
    let mut s = MemStore::new();
    s.insert_toml(
        r#"id = "imp"
version = "1.0"
[words.X]
prefix = "X"
[words.SAFEZ]
prefix = "Z"
[words.F]
prefix = ""
[blocks.header]
lines = ["%", "(G99 is in a comment)", "G17 G21 G90 G00 [SAFEZ]", "T[T] M06", "G43 H[T]"]
[blocks.rapid]
lines = ["G0 [X]"]
[blocks.feed]
lines = ["G1 [X] F[F]"]
[blocks.dwell]
lines = ["G4 P[DWELL]"]
[blocks.footer]
lines = ["M05", "M30", "[COMMENT] [LBRACKET]"]
"#,
    )
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("imp").unwrap(), None).unwrap();
    let (p, _) = Post::read(&r).unwrap();
    let d = of_templates(&p);
    assert_eq!(d.g_codes, ["G0", "G1", "G4", "G17", "G21", "G43", "G90"]);
    assert_eq!(d.m_codes, ["M5", "M6", "M30"]);
    assert_eq!(d.words, ["F", "H", "P", "T", "X", "Z"]);
    assert!(d.integer_words.is_empty());
    assert!(d.percent);
    assert!(!d.free_text && !d.any_code);
    assert!(declaration_errors(&d).is_empty());
}

#[test]
fn blanks_may_stand_between_a_letter_and_its_number() {
    let p = builtin("fluut/gcode");
    ok(&p, "G43 H 1");
    ok(&p, "G 01 X 1.5");
    let f = fault(&p, "T 1.5");
    assert_eq!(f.code, "T 1.5");
}

/// A post whose lines write text that is not words (an imported one, say)
/// declares `free_text`: that text passes, the codes and letters that read
/// are still checked.
#[test]
fn free_text_passes_but_codes_are_still_checked() {
    let p = post_over("fluut/gcode", "[dialect]\nfree_text = true");
    ok(&p, ":1234");
    ok(&p, "SET ZSHIFT = ?");
    ok(&p, "(open comment");
    let f = fault(&p, "M98 PSTART");
    assert_eq!(f.code, "M98");
    let f = fault(&p, ":1234 G59.9");
    assert_eq!(f.code, "G59.9");
    let f = fault(&p, "G0 A1");
    assert_eq!(f.code, "A1");
}

#[test]
fn a_post_whose_lines_are_not_words_gets_free_text() {
    let mut s = MemStore::new();
    s.insert_toml(
        r#"id = "imp"
version = "1.0"
[words.D]
prefix = "D"
decimals = 2
[blocks.header]
lines = [":1234", "G43 H1 D[TDIA]"]
[blocks.rapid]
lines = ["G0 X[X]"]
[blocks.feed]
lines = ["G1 X[X]"]
"#,
    )
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("imp").unwrap(), None).unwrap();
    let d = of_templates(&Post::read(&r).unwrap().0);
    assert!(d.free_text);
    assert_eq!(d.g_codes, ["G0", "G1", "G43"]);
    assert!(!d.any_code);
}

/// A value that makes a code's number cannot be listed: any code passes,
/// the letters are still checked.
#[test]
fn codes_written_from_values_take_any_code() {
    let mut s = MemStore::new();
    s.insert_toml(
        r#"id = "imp"
version = "1.0"
[words.S]
prefix = "M"
decimals = 0
[blocks.header]
lines = ["G0[T]", "PROGRAM [X]"]
[blocks.spindle_on]
lines = ["[S]"]
[blocks.rapid]
lines = ["G0 X[X]"]
[blocks.feed]
lines = ["G1 X[X]"]
"#,
    )
    .unwrap();
    let r = resolve_post(&s, &DefRef::parse("imp").unwrap(), None).unwrap();
    let d = of_templates(&Post::read(&r).unwrap().0);
    assert!(d.any_code);
    let p = post_over("fluut/gcode", "[dialect]\nany_code = true");
    ok(&p, "M18000 G025");
    let f = fault(&p, "G0 A1");
    assert_eq!(f.code, "A1");
}

/// In free text, a letter run with a number at its end (`RPM18000`) is a
/// text word, not a code.
#[test]
fn free_text_words_are_not_codes() {
    let p = post_over("fluut/gcode", "[dialect]\nfree_text = true");
    ok(&p, "SPINDLE RPM18000");
    ok(&p, "VS20;ZM0,0,100;");
    let f = fault(&p, "SPINDLE M18000");
    assert_eq!(f.code, "M18000");
}
