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
    let f = fault(&builtin("fluut/grbl"), "G87 X1");
    assert_eq!(f.code, "G87");
    assert!(f.why.contains("does not accept G87"), "{}", f.why);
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
    assert!(f.why.contains("options.cycle_return"), "{}", f.why);
    let f = fault(&grbl, "G81 X0");
    assert_eq!(f.code, "G81");
    assert!(f.why.contains("blocks.cycle_drill"), "{}", f.why);
    // Tapping: LinuxCNC has G84 and G33.1, the root neither (#86).
    for c in ["G84", "G33.1"] {
        ok(&builtin("fluut/linuxcnc"), c);
        let f = fault(&builtin("fluut/gcode"), c);
        assert!(f.why.contains("blocks.cycle_tap"), "{}", f.why);
    }
    let f = fault(&builtin("fluut/linuxcnc"), "G95");
    assert!(f.why.contains("cycles.tap_feed"), "{}", f.why);
    // Nor path control: it reads G61 and does nothing with it (#85).
    for c in ["G61", "G61.1", "G64"] {
        let f = fault(&grbl, c);
        assert!(f.why.contains("path_control.codes"), "{}", f.why);
        ok(&builtin("fluut/linuxcnc"), c);
    }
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
    // Inverse time is for rotary moves, where the post writes them in it;
    // the engine then writes G94 too, listed or not (#116).
    ok(&builtin("fluut/linuxcnc-4x"), "G93 G1 X1 F10");
    for p in [
        builtin("fluut/gcode"),
        post_over("fluut/linuxcnc-4x", "[feed]\nrotary_method = 'degrees'"),
    ] {
        let f = fault(&p, "G93");
        assert!(f.why.contains("feed.rotary_method"), "{}", f.why);
    }
    let no_g94 = "[dialect]\nremove_g_codes = ['G94']";
    ok(&post_over("fluut/linuxcnc-4x", no_g94), "G94");
    fault(&post_over("fluut/linuxcnc", no_g94), "G94");
}

#[test]
fn an_axis_word_needs_the_axis() {
    let f = fault(&builtin("fluut/gcode"), "G0 A90");
    assert_eq!(f.code, "A90");
    assert!(
        f.why.contains("no A axis") && f.why.contains("dialect.axes"),
        "{}",
        f.why
    );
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
    assert!(f.why.contains("more than 6 digits"), "{}", f.why);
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
        "[comments]\nstyles = ['semicolon']\n[output]\ndecimal_char = ','",
    );
    ok(&p, "N0001;6 mm flat (anything [here]");
    ok(&p, "N0002G21 G90");
    ok(&p, "G0 X+0,5000 Y-0,25");
    let f = fault(&p, "(not a comment here)");
    assert_eq!(f.code, "(");
    assert!(f.why.contains("comments.styles"), "{}", f.why);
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
        axes: ["X", "Y", "U"].map(String::from).to_vec(),
        words: ["F", "FY", "f", "G", "A"].map(String::from).to_vec(),
        integer_words: vec!["T".into(), "".into()],
        ..Dialect::default()
    };
    let e = declaration_errors(&d);
    for bad in [
        "`X1`",
        "`G` is not a code",
        "`M3` is not",
        "`M3.x`",
        "`FY`",
        "`f`",
        "`G` is not listed",
        "``",
        "dialect.axes: `U` is not an axis",
        "dialect.axes does not list Z",
        "dialect.words: `A` is an axis: list it in dialect.axes",
    ] {
        assert!(e.iter().any(|x| x.contains(bad)), "{bad}: {e:?}");
    }
    assert_eq!(e.len(), 11, "{e:?}");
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
    assert_eq!(d.g_codes, ["G0", "G1", "G4", "G17", "G43", "G90"]);
    assert_eq!(d.m_codes, ["M5", "M6", "M30"]);
    // X, Y and Z are every program's axes; A, B and C those it writes.
    assert_eq!(d.axes, ["X", "Y", "Z"]);
    assert_eq!(d.words, ["F", "H", "P", "T"]);
    assert!(d.integer_words.is_empty());
    assert!(d.percent);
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

/// The imported-style post the template checks read.
fn imported(body: &str) -> Post {
    let mut s = MemStore::new();
    s.insert_toml(&format!("id = 'imp'\nversion = '1.0'\n{body}"))
        .unwrap();
    let r = resolve_post(&s, &DefRef::parse("imp").unwrap(), None).unwrap();
    let mut p = Post::read(&r).unwrap().0;
    p.dialect = Some(of_templates(&p));
    p
}

fn faults(p: &Post) -> Vec<(String, String, String)> {
    template_faults(p)
        .into_iter()
        .map(|f| (f.block, f.line, f.why))
        .collect()
}

/// Text that is not words is not taken into the dialect: the post's own
/// check refuses the line, and the template check says so before posting.
#[test]
fn a_line_that_is_not_words_is_a_template_fault() {
    let p = imported(
        r#"[words.D]
prefix = "D"
decimals = 2
[blocks.header]
lines = [":1234", "G43 H1 D[TDIA]"]
[blocks.rapid]
lines = ["G0 X[X]"]
[blocks.feed]
lines = ["G1 X[X]"]
"#,
    );
    let d = p.dialect.clone().unwrap();
    assert_eq!(d.g_codes, ["G0", "G1", "G43"]);
    assert_eq!(
        faults(&p),
        [(
            "header".to_owned(),
            ":1234".to_owned(),
            "the controller does not take comments on a line that starts with a colon: \
             comments.styles does not list \"colon_line\""
                .to_owned()
        )]
    );
    let f = fault(&p, ":1234");
    assert_eq!(f.code, ":");
}

/// A value that makes a code's number cannot be listed: the dialect leaves
/// it out and the template check names the line.
#[test]
fn codes_written_from_values_are_template_faults() {
    let p = imported(
        r#"[words.S]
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
    );
    let d = p.dialect.clone().unwrap();
    assert_eq!(d.g_codes, ["G0", "G1"]);
    assert!(d.m_codes.is_empty(), "{:?}", d.m_codes);
    let value = |letter: char| {
        format!(
            "a value makes the number of the {letter} code, so the post's dialect cannot list it"
        )
    };
    assert_eq!(
        faults(&p),
        [
            ("header".to_owned(), "G0[T]".to_owned(), value('G')),
            (
                "header".to_owned(),
                "PROGRAM [X]".to_owned(),
                "the word `P` has no number".to_owned()
            ),
            ("spindle_on".to_owned(), "[S]".to_owned(), value('M')),
        ]
    );
}

/// A letter run with a number at its end (`RPM18000`) is text: its last
/// letter is not taken as a code, and the line is a template fault.
#[test]
fn text_words_are_not_codes() {
    let p = imported(
        r#"[words.S]
prefix = ""
[blocks.spindle_on]
lines = ["SPINDLE RPM[S]"]
[blocks.rapid]
lines = ["G0 X[X]"]
[blocks.feed]
lines = ["G1 X[X]"]
"#,
    );
    assert!(p.dialect.clone().unwrap().m_codes.is_empty());
    assert_eq!(
        faults(&p),
        [(
            "spindle_on".to_owned(),
            "SPINDLE RPM[S]".to_owned(),
            "the word `S` has no number".to_owned()
        )]
    );
}

/// A post whose lines are all words has no template fault.
#[test]
fn a_post_of_words_has_no_template_fault() {
    let p = imported(
        r#"[blocks.header]
lines = ["%", "(G99 is in a comment)", "G17 G21 G90"]
[blocks.rapid]
lines = ["G0 X[X]"]
[blocks.feed]
lines = ["G1 X[X] F[F]"]
[blocks.footer]
lines = ["M30"]
"#,
    );
    assert!(faults(&p).is_empty(), "{:?}", faults(&p));
}

/// Work offsets are declared by `[work_offsets]` (#82): the dialect check
/// accepts the codes and the numbered forms the post offers, and no other.
#[test]
fn work_offsets_are_accepted_as_the_post_declares_them() {
    let grbl = builtin("fluut/grbl");
    ok(&grbl, "G59");
    let f = fault(&grbl, "G59.1");
    assert_eq!(f.code, "G59.1");
    assert!(
        f.why
            .contains("the post does not declare that work offset (work_offsets)"),
        "{}",
        f.why
    );
    let root = builtin("fluut/gcode");
    ok(&root, "G59.3");
    let f = fault(&root, "G54.1 P7");
    assert!(f.why.contains("work_offsets"), "{}", f.why);
    let p = post_over(
        "fluut/gcode",
        "[work_offsets]
numbered = [{ prefix = 'G54.1 P', first = 1, last = 500 }]",
    );
    ok(&p, "G54.1 P7");
    let p = post_over(
        "fluut/gcode",
        "[work_offsets]\nnumbered = [{ prefix = 'E', first = 1, last = 18 }]\n\
         [dialect]\nadd_words = ['E']",
    );
    ok(&p, "E3");
    let f = fault(&root, "E3");
    assert_eq!(f.code, "E3");
}

/// The comment forms a post declares are the ones the check skips (#84):
/// any other form is refused, so a post's own line cannot slip one past a
/// controller that would read it as codes.
#[test]
fn only_declared_comment_forms_are_comments() {
    let root = builtin("fluut/gcode");
    ok(&root, "G0 X1 (move)");
    let f = fault(&root, "G0 X1 ;move");
    assert_eq!(f.code, ";");
    assert!(
        f.why.contains("after a semicolon") && f.why.contains("\"semicolon\""),
        "{}",
        f.why
    );
    let f = fault(&root, ":Setup Top");
    assert!(f.why.contains("starts with a colon"), "{}", f.why);
    let f = fault(&root, "'note");
    assert!(f.why.contains("apostrophe"), "{}", f.why);
    // LinuxCNC and grbl read both forms.
    for id in ["fluut/linuxcnc", "fluut/grbl"] {
        let p = builtin(id);
        ok(&p, "G0 X1 (move)");
        ok(&p, "G0 X1 ;move (with brackets)");
    }
    // Centroid-like: a colon starts a comment line, and only there.
    let p = post_over(
        "fluut/gcode",
        "[comments]\nstyles = ['colon_line', 'semicolon']",
    );
    ok(&p, ":Setup Top");
    ok(&p, "  :indented");
    ok(&p, "G0 X1 ;move");
    let f = fault(&p, "G0 X1 :move");
    assert_eq!(f.code, ":");
    let f = fault(&p, "(Top)");
    assert!(f.why.contains("in parentheses"), "{}", f.why);
    let p = post_over("fluut/gcode", "[comments]\nstyles = ['apostrophe']");
    ok(&p, "G0 X1 'move");
}

#[test]
fn a_nested_comment_is_refused_where_the_controller_does_not_nest() {
    let p = builtin("fluut/gcode");
    let f = fault(&p, "(Pocket (rough))");
    assert!(f.why.contains("comments.nesting = false"), "{}", f.why);
    let f = fault(&p, "(open");
    assert!(f.why.contains("not closed"), "{}", f.why);
    let p = post_over("fluut/gcode", "[comments]\nnesting = true");
    ok(&p, "(Pocket (rough))");
    let f = fault(&p, "(Pocket (rough)");
    assert!(f.why.contains("not closed"), "{}", f.why);
}

/// Masso skips a whole line with a character it cannot read (#84, D18):
/// posting stops on any character outside the post's set, in a comment
/// too.
#[test]
fn a_character_the_controller_does_not_read_is_refused() {
    let p = builtin("fluut/gcode");
    assert_eq!(p.output.characters, crate::post::Characters::Ascii);
    let f = fault(&p, "(Fräser)");
    assert_eq!(f.code, "ä");
    assert!(
        f.why.contains("the character `ä`") && f.why.contains("output.characters = \"ascii\""),
        "{}",
        f.why
    );
    let f = fault(&p, "G0\tX1");
    assert!(f.why.contains("control character U+0009"), "{}", f.why);
    let p = post_over("fluut/gcode", "[output]\ncharacters = 'unicode'");
    ok(&p, "(Fräser 工具)");
    let f = fault(&p, "G0\tX1");
    assert!(f.why.contains("U+0009"), "{}", f.why);
}

#[test]
fn a_line_longer_than_the_controller_reads_is_refused() {
    let p = builtin("fluut/grbl");
    assert_eq!(p.output.max_line_length, 80);
    let long = format!("G1 X1 Y2 Z3 F100 ({})", "c".repeat(61));
    assert_eq!(long.chars().count(), 80);
    ok(&p, &long);
    let f = fault(&p, &format!("{long} "));
    assert!(
        f.why.contains("longer than the 80 characters") && f.why.contains("max_line_length"),
        "{}",
        f.why
    );
    // The root and LinuxCNC read 256 characters.
    for id in ["fluut/gcode", "fluut/linuxcnc"] {
        assert_eq!(builtin(id).output.max_line_length, 256, "{id}");
    }
}

/// A program sets the unit its numbers are in: the other unit word is
/// refused, as every move would be 25.4 times too large or too small (#88).
#[test]
fn only_the_posts_own_unit_word_is_accepted() {
    let mm = builtin("fluut/linuxcnc");
    ok(&mm, "G21");
    let f = fault(&mm, "G20");
    assert_eq!(
        f.why,
        "G20 sets the controller to inches, but the post writes mm (output.units): every move \
         would have the wrong size"
    );
    let inch = post_over("fluut/linuxcnc", "[output]\nunits = 'inch'");
    ok(&inch, "G20 G90");
    let f = fault(&inch, "G21");
    assert!(f.why.contains("G21 sets the controller to mm"), "{}", f.why);
    // Neither is listed: output.units is the one declaration.
    let mut d = mm.dialect.clone().unwrap();
    d.g_codes.push("G20".into());
    let e = declaration_errors(&d);
    assert!(
        e.len() == 1 && e[0].contains("`G20` is not listed: output.units"),
        "{e:?}"
    );
}

/// The tool numbers that are tools of the spindle (#40): on Masso, T0 is a
/// laser pointer and the numbers above 100 are other heads.
#[test]
fn a_tool_number_of_another_head_is_refused() {
    let p = post_over("fluut/gcode", "[dialect]\ntool_numbers = [1, 100]");
    ok(&p, "T1 M6");
    ok(&p, "T100 M6");
    ok(&p, "G43 H101");
    for (line, code) in [("T0 M6", "T0"), ("T101 M6", "T101")] {
        let f = fault(&p, line);
        assert_eq!(f.code, code);
        assert_eq!(
            f.why,
            "the controller's tools for the spindle are T1 to T100 \
             (dialect.tool_numbers): give the tool another number"
        );
    }
    ok(&builtin("fluut/gcode"), "T101 M6");
    let mut d = p.dialect.clone().unwrap();
    d.tool_numbers = Some([5, 4]);
    assert!(declaration_errors(&d)[0].contains("tool_numbers"));
}

/// `G28` with bare axis letters homes them (RepRapFirmware), C as well.
#[test]
fn homing_names_any_axis() {
    let p = post_over(
        "fluut/linuxcnc",
        "mixins = ['fluut/mixin/rotary-c@1']\n[park]\ng28 = 'homing'",
    );
    ok(&p, "G28 X Y C");
}

/// The largest angle the controller is known to read (#36): the same limit
/// either way, on the rotary words alone, and none by default.
#[test]
fn an_angle_beyond_the_known_ones_is_refused() {
    let p = builtin("fluut/pathpilot-4x");
    ok(&p, "G1 X400 A360 F1");
    ok(&p, "G0 A-360");
    for (line, code) in [("G1 X1 A360.001 F1", "A360.001"), ("G0 A-720", "A-720")] {
        let f = fault(&p, line);
        assert_eq!(f.code, code);
        assert_eq!(
            f.why,
            "A turns beyond 360 degrees, the most the controller is known to read \
             (dialect.max_angle)"
        );
    }
    ok(&builtin("fluut/linuxcnc-4x"), "G0 A31320");
    let mut d = p.dialect.clone().unwrap();
    d.max_angle = -1.0;
    assert!(declaration_errors(&d)[0].contains("max_angle"));
}

/// The codes the LinuxCNC family's posts accept and refuse (#36, D18).
#[test]
fn the_linuxcnc_family_accepts_what_each_controller_documents() {
    let linuxcnc = builtin("fluut/linuxcnc");
    let pathpilot = builtin("fluut/pathpilot");
    let planetcnc = builtin("fluut/planetcnc");
    for l in [
        "G30.1",
        "G91.1",
        "G38.3 Z-5 F100",
        "M64 P0",
        "M65 P0",
        "M50 P1",
    ] {
        ok(&linuxcnc, l);
        ok(&pathpilot, l);
    }
    ok(&linuxcnc, "M68 E0 Q1.5");
    fault(&pathpilot, "M68 Q1.5");
    ok(&pathpilot, "G54.1 P124");
    ok(&planetcnc, "G54.1 P124");
    fault(&linuxcnc, "G54.1 P124");
    // Not in LinuxCNC, and it would let go of a clamp too late.
    for l in ["G87 X1", "G88 X1", "G90.1", "M10", "M11", "M62 P0"] {
        fault(&linuxcnc, l);
        fault(&pathpilot, l);
    }
    // Other codes on PlanetCNC: M10 switches the motors, M11 the limits.
    for l in [
        "M10 P0",
        "M11 P0",
        "M62 P1 Q1",
        "M64 P0",
        "M65 P0",
        "M60",
        "G92.2",
    ] {
        fault(&planetcnc, l);
    }
    ok(&planetcnc, "G99 G83 X1 Z-5 R2 H1.5 Q1.5 D0.25");
    ok(&planetcnc, "G43 H2");
    fault(&planetcnc, "G0 X1 ;move");
    // Neither documents `%`.
    fault(&pathpilot, "%");
    fault(&planetcnc, "%");
}

/// The codes the posts for Mach3, Mach4 and UCCNC accept and refuse (#38,
/// D18).
#[test]
fn mach_and_uccnc_accept_what_each_controller_documents() {
    let mach3 = builtin("fluut/mach3");
    let mach4 = builtin("fluut/mach4");
    let uccnc = builtin("fluut/uccnc");
    for p in [&mach3, &mach4, &uccnc] {
        for l in [
            "G28 Z0",
            "G53 G0 Z0",
            "G61",
            "G64",
            "G43 H2",
            "G89 X1 Z-5 R2 P1 F100",
        ] {
            ok(p, l);
        }
        // Absolute arc centres would change every arc after them; G38.2 is
        // not there, nor G43.1, a clamp code or `%`.
        for l in [
            "G90.1",
            "G38.2 Z-5 F50",
            "G43.1 Z5",
            "M10",
            "M11",
            "%",
            "G59.1",
        ] {
            fault(p, l);
        }
        fault(p, "G0 X1 ;move");
    }
    ok(&mach3, "G91.1");
    ok(&mach3, "G59 P7");
    ok(&mach3, "G84 X1 Z-5 R2 F450");
    for l in ["M60", "G97", "G61.1", "G54.1 P1"] {
        fault(&mach3, l);
    }
    ok(&mach4, "G91.1");
    ok(&mach4, "G54.1 P248");
    ok(&mach4, "G97");
    for l in ["M60", "G61.1", "G86 X1 Z-5 R2 P1 F100", "M48"] {
        fault(&mach4, l);
    }
    // UCCNC has no unit codes and no code for the arc centres.
    ok(&uccnc, "G61.1");
    ok(&uccnc, "M60");
    for l in [
        "G91.1",
        "G30",
        "G84 X1 Z-5 R2 K1 Q9",
        "G54.1 P1",
        "G97",
        "G92.2",
    ] {
        fault(&uccnc, l);
    }
}

/// The codes the posts for Masso and Centroid accept and refuse (#40, D18).
#[test]
fn masso_and_centroid_accept_what_each_controller_documents() {
    let masso = builtin("fluut/masso");
    let centroid = builtin("fluut/centroid");
    for p in [&masso, &centroid] {
        for l in ["G28 Z0", "G53 X1 Y2", "G92 X0", "G83 X1 Y1 Z-5 R2 Q1 F100"] {
            ok(p, l);
        }
        for l in [
            "G90.1",
            "G91.1",
            "G38.2 Z-5 F50",
            "G43.1 Z5",
            "G86 X1 Z-5 R2 F9",
            "G61.1",
            "G59.1",
            "G97",
            "M48",
            "M60",
            "%",
        ] {
            fault(p, l);
        }
    }
    ok(&masso, "(a comment)");
    ok(&masso, "G54.1 P100");
    ok(&masso, "M30");
    ok(&masso, "M2");
    // Masso would skip each of these lines and go on with the next.
    for l in [
        ";a comment",
        "G43 H1",
        "G49",
        "G41 D1",
        "G41",
        "G61",
        "G64",
        "G85 X1 Z-5 R2 F9",
        "G84 X1 Z-5 R2 F9",
        "T101 M6",
        "T0 M6",
        "E1",
        "MSG Look",
        "M10",
        "M11",
    ] {
        fault(&masso, l);
    }
    ok(&centroid, ":a comment");
    ok(&centroid, "M10");
    ok(&centroid, "M11");
    ok(&centroid, "G0 X1 ;a comment");
    for l in [
        "G43 H1",
        "G49",
        "G41 D1",
        "G61",
        "G64",
        "E18",
        "T101 M6",
        "G85 X1 Y1 Z-5 R2 F9",
        "G89 X1 Y1 Z-5 R2 P1 F9",
        "G84 X1 Y1 Z-5 R2 Q1 F9",
    ] {
        ok(&centroid, l);
    }
    // M2 would start the program again, and M30 does nothing there.
    for l in [
        "M2",
        "M30",
        "(a comment)",
        "G0 X1 :a comment",
        "G54.1 P1",
        "E1.5",
    ] {
        fault(&centroid, l);
    }
}

/// Text in double quotes as the value of a word (#39): RepRapFirmware's
/// `M291 P"text"`. A quote in the text is written twice.
#[test]
fn text_in_quotes_is_a_value_where_the_post_declares_it() {
    let body = "[dialect]\nadd_m_codes = ['M291']\nremove_words = ['Q']\n";
    let p = post_over("fluut/gcode", &format!("{body}quoted_strings = true"));
    ok(&p, "M291 P\"Change to T2; (6 mm), M6\" R\"Tool\" S3");
    ok(&p, "M291 P\"1/4\"\" end mill\" S3");
    ok(&p, "M291 P\"\" S3");
    // The words after the text are read as ever.
    assert_eq!(fault(&p, "M291 P\"text\" Q1").code, "Q1");
    assert!(fault(&p, "M291 P\"text S3").why.contains("not closed"));
    // A quote in a name that is not written twice ends the text.
    fault(&p, "M291 P\"1/4\" end mill\" S3");
    assert_eq!(fault(&p, "M291 Q\"text\"").code, "Q\"text\"");
    fault(&p, "M\"3\"");
    fault(&p, "\"text\"");
    let p = post_over("fluut/gcode", body);
    fault(&p, "M291 P\"text\" S3");
}

/// Text after a code (#39): Marlin's `M0 Change to T2`. It looks there for
/// the words it knows too, so a message that holds one is refused: `S6`
/// would end the stop after six seconds.
#[test]
fn a_message_after_a_code_holds_no_word_of_the_controller() {
    let p = post_over(
        "fluut/gcode",
        "[comments]\nstyles = ['semicolon']\n[dialect]\nmessage_codes = ['M0']\n\
         remove_words = ['T']\nremove_integer_words = ['T']\n\
         [blocks.tool_change]\nmode = 'remove'\n[blocks.cutter_comp_left]\nmode = 'remove'\n\
         [blocks.cutter_comp_right]\nmode = 'remove'\n\
         [tool_change]\nstyles = ['one_file_per_tool']",
    );
    ok(&p, "M0");
    ok(&p, "M0 ;HSS6");
    ok(&p, "M0 S5");
    ok(&p, "M0 Change to T2");
    ok(&p, "M00 Change to T2 ;HSS6 (long)");
    for (line, word) in [
        ("M0 Mount HSS6", "S6"),
        ("M0 Mount HSS 6", "S 6"),
        ("M0 Clamp P500", "P500"),
    ] {
        let f = fault(&p, line);
        assert_eq!(f.code, word);
        assert!(f.why.contains("message"), "{}", f.why);
    }
    // Only after the codes listed, and only as the code's own text.
    fault(&p, "M1 Change to T2");
    fault(&p, "G0 X1 M0 text");
    fault(&p, "M0 S5 text");
    let mut d = p.dialect.clone().unwrap();
    d.message_codes = vec!["M117".into(), "Q".into()];
    let e = declaration_errors(&d);
    assert_eq!(e.len(), 2, "{e:?}");
    assert!(e[0].contains("`M117`") && e[1].contains("`Q`"), "{e:?}");
}

/// One code in each line (#39): Marlin runs the first and reads the rest as
/// its parameters. G53 before a move is the exception.
#[test]
fn a_second_code_in_a_line_is_refused_where_the_controller_reads_one() {
    let p = post_over("fluut/gcode", "[dialect]\none_code_per_line = true");
    ok(&p, "G1 X1 F100");
    ok(&p, "G53 G0 Z0");
    for l in ["G17 G2 X1 I1", "G90 G1 X1", "G0 X1 M5", "G53 G90 G0 Z0"] {
        assert!(fault(&p, l).why.contains("one code"), "{l}");
    }
    ok(&builtin("fluut/gcode"), "G90 G1 X1");
}

/// M6 is accepted where the post's tool change writes it (#39): on
/// RepRapFirmware the change is T alone, and M6 is a code it does not have.
#[test]
fn m6_is_accepted_only_where_the_tool_change_writes_it() {
    ok(&builtin("fluut/gcode"), "T1 M6");
    let p = post_over(
        "fluut/gcode",
        "[blocks.tool_change]\nlines = ['(M6: [TOOLNAME])', 'T[T]']",
    );
    ok(&p, "T1");
    fault(&p, "T1 M6");
}
