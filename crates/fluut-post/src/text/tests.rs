// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::post::{Characters, CommentStyle as S, Comments};

fn comments(styles: &[S], nesting: bool) -> Comments {
    Comments {
        styles: styles.to_vec(),
        nesting,
    }
}

#[test]
fn user_text_is_names_notes_comments_and_dates() {
    for name in [
        "TOOLNAME",
        "TOOLPATH_NAME",
        "SETUP_NAME",
        "MACHINE_NAME",
        "FILE_NOTES",
        "COMMENT",
        "DATE",
        "TIME",
    ] {
        assert!(USER_TEXT.contains(&name), "{name}");
    }
    // Values the engine makes are not user text.
    for name in ["WORK_OFFSET", "POST_ID", "FLUUT_VERSION", "LBRACKET"] {
        assert!(!USER_TEXT.contains(&name), "{name}");
    }
}

#[test]
fn characters_are_mapped_into_ascii() {
    let m = |s: &str| map_chars(s, Characters::Ascii);
    assert_eq!(m("6 mm flat"), ("6 mm flat".to_owned(), false));
    assert_eq!(m("Fräser Ø6"), ("Fraser O6".to_owned(), true));
    assert_eq!(m("Façade – 45°"), ("Facade - 45deg".to_owned(), true));
    assert_eq!(m("“Top” ½"), ("\"Top\" 1/2".to_owned(), true));
    assert_eq!(m("Straße Œuvre"), ("Strasse OEuvre".to_owned(), true));
    // Line breaks and tabs in a note are blanks: a name never ends a line.
    assert_eq!(m("line 1\nline\t2"), ("line 1 line 2".to_owned(), true));
    assert_eq!(m("a\u{a0}b"), ("a b".to_owned(), true));
    // A character with no replacement is kept, for the dialect check to
    // refuse with its name.
    assert_eq!(m("工具"), ("工具".to_owned(), false));
    assert_eq!(m("a\u{7}b"), ("a\u{7}b".to_owned(), false));
}

#[test]
fn unicode_keeps_letters_and_blanks_controls() {
    let m = |s: &str| map_chars(s, Characters::Unicode);
    assert_eq!(m("Fräser 工具"), ("Fräser 工具".to_owned(), false));
    assert_eq!(m("a\nb"), ("a b".to_owned(), true));
}

#[test]
fn every_replacement_is_ascii_and_has_no_parenthesis() {
    for (c, r) in REPLACEMENTS {
        assert!(!c.is_ascii(), "{c}");
        assert!(!r.is_empty(), "{c}");
        assert!(r.chars().all(|x| Characters::Ascii.allows(x)), "{c} -> {r}");
        assert!(!r.contains(['(', ')']), "{c} -> {r}");
    }
    let mut cs: Vec<char> = REPLACEMENTS.iter().map(|(c, _)| *c).collect();
    let n = cs.len();
    cs.sort_unstable();
    cs.dedup();
    assert_eq!(cs.len(), n, "a character is listed twice");
}

#[test]
fn the_context_of_a_value_follows_the_comments_before_it() {
    assert_eq!(context_after("G0 X1 ", false), Context::Code);
    assert_eq!(
        context_after("M0 (Change to T2: ", false),
        Context::Parentheses
    );
    assert_eq!(context_after("(a) G0 ", false), Context::Code);
    assert_eq!(context_after("G0 ;", false), Context::ToEnd);
    assert_eq!(context_after("':", false), Context::ToEnd);
    assert_eq!(context_after(":", false), Context::ToEnd);
    assert_eq!(context_after("G0 :", false), Context::Code);
    // Nested: the comment ends only at the matching parenthesis.
    assert_eq!(context_after("(a (b) ", true), Context::Parentheses);
    assert_eq!(context_after("(a (b) ", false), Context::Code);
}

#[test]
fn parentheses_in_a_comment_become_brackets_without_nesting() {
    assert_eq!(
        in_parentheses("Pocket (rough)", false),
        ("Pocket [rough]".to_owned(), true)
    );
    assert_eq!(
        in_parentheses("Pocket", false),
        ("Pocket".to_owned(), false)
    );
    // With nesting, pairs stay and a lone one is a bracket.
    assert_eq!(
        in_parentheses("a (b) c)", true),
        ("a (b) c]".to_owned(), true)
    );
    assert_eq!(in_parentheses("(a (b)", true), ("[a (b)".to_owned(), true));
    assert_eq!(in_parentheses("(a)", true), ("(a)".to_owned(), false));
}

#[test]
fn a_line_that_fits_is_kept() {
    let c = comments(&[S::Parentheses], false);
    let f = fit("G0 X1 (move)", 12, &c);
    assert_eq!(f.text.as_deref(), Some("G0 X1 (move)"));
    assert_eq!((f.shortened, f.dropped), (0, 0));
    let f = fit("G0 X1 (move)", 0, &c);
    assert_eq!(f.text.as_deref(), Some("G0 X1 (move)"));
}

#[test]
fn a_long_comment_is_shortened() {
    let c = comments(&[S::Parentheses, S::Semicolon], false);
    let f = fit("M0 (Change to T2: 5 mm drill)", 20, &c);
    assert_eq!(f.text.as_deref(), Some("M0 (Change to T2: 5)"));
    assert_eq!((f.shortened, f.dropped), (1, 0));
    // A trailing blank of the shortened text goes too.
    let f = fit("(Tool T1 of 3: flat)", 16, &c);
    assert_eq!(f.text.as_deref(), Some("(Tool T1 of 3:)"));
    let f = fit("G0 X1 ;a long comment", 12, &c);
    assert_eq!(f.text.as_deref(), Some("G0 X1 ;a lon"));
}

#[test]
fn a_comment_that_cannot_be_shortened_enough_is_left_out() {
    let c = comments(&[S::Parentheses], false);
    // The code alone fits, a comment with one character does not.
    let f = fit("G0 X10 Y20 (move)", 10, &c);
    assert_eq!(f.text.as_deref(), Some("G0 X10 Y20"));
    assert_eq!((f.shortened, f.dropped), (0, 1));
    // The last comment goes first, then the one before it is shortened.
    let f = fit("(first comment) G0 X1 (b)", 16, &c);
    assert_eq!(f.text.as_deref(), Some("(first co) G0 X1"));
    assert_eq!((f.shortened, f.dropped), (1, 1));
    // A line of comments alone is left out whole.
    let f = fit("(abc)(def)", 2, &c);
    assert_eq!(f.text, None);
    assert_eq!((f.shortened, f.dropped), (0, 2));
}

#[test]
fn a_line_of_codes_too_long_is_kept_for_the_check_to_refuse() {
    let c = comments(&[S::Parentheses], false);
    let line = "G1 X100.123 Y200.456 Z-3.25 F1200 (cut)";
    let f = fit(line, 20, &c);
    assert_eq!(f.text.as_deref(), Some(line));
    assert_eq!((f.shortened, f.dropped), (0, 0));
}

#[test]
fn only_declared_forms_are_comments_when_fitting() {
    // `;` is not a comment here: the line is codes, and is kept.
    let c = comments(&[S::Parentheses], false);
    let f = fit("G0 X1 ;a long comment", 12, &c);
    assert_eq!(f.text.as_deref(), Some("G0 X1 ;a long comment"));
    // A colon comment is a whole line.
    let c = comments(&[S::ColonLine], false);
    let f = fit(":a long comment", 6, &c);
    assert_eq!(f.text.as_deref(), Some(":a lon"));
}

#[test]
fn a_long_engine_comment_is_wrapped_at_blanks() {
    let body = "Post hash: sha256:4a0a4ab6cad9fe0011027700f71338856981aca88b3ac1b2b7d14bbe3c11be9f";
    let w = wrap(body, S::Parentheses, 80);
    assert_eq!(
        w,
        [
            "(Post hash:)",
            "(sha256:4a0a4ab6cad9fe0011027700f71338856981aca88b3ac1b2b7d14bbe3c11be9f)",
        ]
    );
    assert_eq!(wrap(body, S::Parentheses, 0), [format!("({body})")]);
    assert_eq!(wrap("a b c", S::Semicolon, 4), [";a b", ";c"]);
    // A word longer than a line is split.
    assert_eq!(
        wrap("abcdefg", S::Parentheses, 5),
        ["(abc)", "(def)", "(g)"]
    );
    // No room for a character: one line, which the fit leaves out.
    assert_eq!(wrap("abc", S::Parentheses, 2), ["(abc)"]);
}

/// Text in double quotes outside a comment (#39), where a quote and an
/// apostrophe are written twice.
#[test]
fn a_value_in_quotes_doubles_its_quotes() {
    assert_eq!(context_after("M291 P\"T2: ", false), Context::Quoted);
    assert_eq!(context_after("M291 P\"a\" R", false), Context::Code);
    assert_eq!(context_after("M291 P\"a \"\" (;' ", false), Context::Quoted);
    assert_eq!(context_after("(1/4\" ", false), Context::Parentheses);
    assert_eq!(in_quotes("1/4\" 'V'"), "1/4\"\" ''V''");
    // A semicolon in the text does not start a comment.
    let c = comments(&[S::Semicolon], false);
    let l = "M291 P\"a;b\" S3 ;note";
    assert_eq!(fit(l, 16, &c).text.as_deref(), Some("M291 P\"a;b\" S3"));
}
