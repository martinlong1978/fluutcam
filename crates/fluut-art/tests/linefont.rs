// SPDX-License-Identifier: MIT OR Apache-2.0

//! The single-line font of FluutCAM and the reader of its format.

mod common;

use common::*;
use fluut_art::linefont::parse;
use fluut_art::{Font, layout};

const REQUIRED: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789\
!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~\
¡¿«»‹›‘’‚“”„–—…•·°±×÷€£¥¢§¶©®™µ¼½¾²³¹ªº¬¦¤¨´¸¯\
ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõöøùúûüýþÿ\
ŒœŠšŽžŸı";

#[test]
fn has_the_signs_of_western_europe() {
    let f = Font::builtin_line();
    assert!(f.info().single_line);
    assert_eq!(f.info().family, "FluutCAM Line");
    let missing: String = REQUIRED
        .chars()
        .filter(|c| {
            !layout(&f, &set(&c.to_string(), 10.0))
                .unwrap()
                .messages
                .is_empty()
        })
        .collect();
    assert_eq!(missing, "");
    for c in REQUIRED.chars() {
        assert!(!curves(&f, &set(&c.to_string(), 10.0)).is_empty(), "{c}");
    }
}

#[test]
fn strokes_are_open_and_not_united() {
    let f = Font::builtin_line();
    let c = curves(&f, &set("TOX8", 10.0));
    assert!(c.iter().all(|c| c.single_line && !c.path.closed));
    // Strokes that cross stay as they are.
    assert_eq!(curves(&f, &set("X", 10.0)).len(), 2);
    let kept = layout(&f, &set("X", 10.0)).unwrap().kept;
    assert!(kept.single_line);
    assert_eq!(
        kept.curves(&FINE).unwrap().curves,
        curves(&f, &set("X", 10.0))
    );
}

#[test]
fn heights_are_alike() {
    let f = Font::builtin_line();
    for (text, low, high) in [
        ("ABCDEFGHIJKLMNPRSTUVWXYZ", 0.0, 10.0),
        ("O", 0.0, 10.0),
        ("acemnorsuvwxz", 0.0, 7.0),
        ("bdhkl", 0.0, 10.0),
        ("gpqy", -3.0, 7.0),
        ("0123456789", 0.0, 10.0),
    ] {
        for ch in text.chars() {
            let b = ink(&curves(&f, &set(&ch.to_string(), 10.0)));
            assert!(
                (b.1 - low).abs() < 0.05 && (b.3 - high).abs() < 0.05,
                "{ch}: {b:?}"
            );
        }
    }
}

#[test]
fn accents() {
    let f = Font::builtin_line();
    let n = |t: &str| curves(&f, &set(t, 10.0)).len();
    assert_eq!(n("é"), n("e") + 1);
    assert_eq!(n("É"), n("E") + 1);
    assert_eq!(n("ë"), n("e") + 2);
    // A capital has its accent higher than a small letter.
    let top = |t: &str| ink(&curves(&f, &set(t, 10.0))).3;
    assert!(top("É") > top("é") + 2.0);
    // Letter and combining mark give the same as the letter with accent.
    for (a, b) in [
        ("é", "e\u{301}"),
        ("Ç", "C\u{327}"),
        ("ñ", "n\u{303}"),
        ("í", "i\u{301}"),
    ] {
        assert_eq!(curves(&f, &set(a, 10.0)), curves(&f, &set(b, 10.0)), "{a}");
    }
}

#[test]
fn a_sign_that_is_not_there() {
    let f = Font::builtin_line();
    let laid = layout(&f, &set("\u{4E00}", 10.0)).unwrap();
    assert_eq!(laid.messages.len(), 1);
    assert!(!laid.kept.curves(&FINE).unwrap().curves.is_empty());
}

const SMALL: &str = "# a comment\nfont Small\nstyle Regular\ncap 10\nxheight 7\nline 16\n\n\
glyph I 2\npath M 0 0 L 0 10\nglyph U+0020 4\nmark acute\npath M -1 8 L 1 9\ncompose Í I acute\n";

#[test]
fn reads_a_file() {
    let f = parse(SMALL.as_bytes()).unwrap();
    assert_eq!(f.family, "Small");
    let font = Font::from_bytes(SMALL.replace('\n', "\r\n").into_bytes(), 0).unwrap();
    assert_eq!(
        font.hash(),
        Font::from_bytes(SMALL.into(), 0).unwrap().hash()
    );
    assert_eq!(curves(&font, &set("I Í", 10.0)).len(), 3);
}

#[test]
fn errors_name_the_line() {
    let base = "font E\ncap 10\nxheight 7\nline 16\n";
    for (more, line) in [
        ("nonsense 1", 5),
        ("path M 0 0 L 1 1", 5),
        ("glyph I", 5),
        ("glyph II 2", 5),
        ("glyph U+D800 2", 5),
        ("glyph I x", 5),
        ("glyph I 2\npath M 0 0 L 1", 6),
        ("glyph I 2\npath L 0 0", 6),
        ("glyph I 2\npath M 0 0 A 0 0 90", 6),
        ("glyph I 2\npath M 0 0 A 1 0 360", 6),
        ("glyph I 2\n\nglyph I 2", 7),
        ("compose Í I acute", 5),
        ("cap 0", 5),
        ("line -1", 5),
    ] {
        let e = parse(format!("{base}{more}\n").as_bytes()).unwrap_err();
        assert_eq!(e.line, line, "{more}: {e}");
    }
    assert_eq!(parse(b"cap 10\nline 16\n").unwrap_err().line, 2, "no name");
    assert!(parse(&[0xFF, 0xFE]).is_err());
    assert!(parse(b"").is_err());
}

#[test]
fn accents_wider_than_their_letter_stay_clear_of_the_neighbours() {
    let f = Font::builtin_line();
    for text in ["ÎÎ", "ÏÏ", "îî", "ïï", "ÌÍ", "lïl"] {
        let c = curves(&f, &set(text, 10.0));
        let letter = |n: u32| {
            ink(&c
                .iter()
                .filter(|c| c.letter == n)
                .cloned()
                .collect::<Vec<_>>())
        };
        for n in 1..text.chars().count() as u32 {
            let gap = letter(n).0 - letter(n - 1).2;
            assert!(gap > 0.5, "{text}: {gap}");
        }
    }
    // A letter that is wider than its accent keeps its width.
    let x = |t: &str| ink(&curves(&f, &set(t, 10.0))).2;
    assert_eq!(x("ée"), x("ee"));
}

#[test]
fn what_cannot_be_seen_draws_no_box() {
    let f = Font::builtin_line();
    let plain = curves(&f, &set("ab", 10.0));
    let zero_width = layout(&f, &set("a\u{200B}\u{FEFF}b", 10.0)).unwrap();
    assert!(zero_width.messages.is_empty());
    assert_eq!(zero_width.kept.curves(&FINE).unwrap().curves, plain);
    // A wide space that the font lacks is room, not a box.
    let spaced = layout(&f, &set("a\u{2003}b", 10.0)).unwrap();
    assert!(spaced.messages.is_empty());
    let c = spaced.kept.curves(&FINE).unwrap().curves;
    assert_eq!(c.len(), plain.len());
    assert!(ink(&c).2 > ink(&plain).2 + 3.0);
}
