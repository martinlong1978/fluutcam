// SPDX-License-Identifier: MIT OR Apache-2.0

//! Placing letters, the kept form, fitting.

mod common;

use common::*;
use fluut_art::{
    Align, ArtError, Fit, FitBy, KeptText, MAX_LETTERS, Message, Settings, layout, text_curves,
};

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not {b}");
}

/// Two letters, 500 wide in 600, and a space.
fn blocks() -> Spec {
    Spec::new(vec![
        glyph('a', 600, vec![cw(0, 0, 500, 700)]),
        glyph('b', 600, vec![cw(0, 0, 500, 350)]),
        glyph(' ', 300, Vec::new()),
    ])
}

#[test]
fn size_is_the_height_of_a_capital() {
    let c = curves(&noto(), &set("H", 40.0));
    let b = ink(&c);
    near(b.1, 0.0, 1e-9);
    near(b.3, 40.0, 1e-6);
}

#[test]
fn alignment_and_lines() {
    let f = blocks().font();
    let mut s = set("aa\na", 70.0);
    for (align, first, second) in [
        (Align::Left, 0.0, 0.0),
        (Align::Centre, -60.0, -30.0),
        (Align::Right, -120.0, -60.0),
    ] {
        s.align = align;
        let c = curves(&f, &s);
        let line = |n: u32| {
            ink(&c
                .iter()
                .filter(|c| c.line == n)
                .cloned()
                .collect::<Vec<_>>())
        };
        near(line(0).0, first, 1e-6);
        near(line(1).0, second, 1e-6);
        // The line height of the font: (800 + 200 + 200) / 700 capitals.
        near(line(0).1, 0.0, 1e-6);
        near(line(1).1, -120.0, 1e-4);
    }
    s.line_spacing = 2.0;
    near(ink(&curves(&f, &s)).1, -240.0, 1e-4);
}

#[test]
fn letter_spacing_and_spaces() {
    let f = blocks().font();
    let mut s = set("a a", 70.0);
    near(ink(&curves(&f, &s)).2, 90.0 + 50.0, 1e-6);
    s.letter_spacing = 5.0;
    near(ink(&curves(&f, &s)).2, 90.0 + 50.0 + 10.0, 1e-6);
    // Trailing spaces do not move a centred line.
    s.align = Align::Centre;
    s.text = "aa   ".into();
    let b = ink(&curves(&f, &s));
    near(b.0, -(60.0 + 60.0 + 5.0) / 2.0, 1e-6);
}

#[test]
fn nothing_to_cut() {
    let f = blocks().font();
    for text in ["", " ", "   \n  \n", "\n", "\t"] {
        let laid = layout(&f, &set(text, 10.0)).unwrap();
        assert!(laid.kept.letters.is_empty(), "{text:?}");
        assert!(laid.messages.is_empty(), "{text:?}: {:?}", laid.messages);
        assert!(laid.kept.curves(&FINE).unwrap().curves.is_empty());
    }
}

#[test]
fn kerning_from_the_kern_table() {
    let mut spec = blocks();
    spec.kern = vec![(1, 2, -50)];
    let f = spec.font();
    let mut s = set("ab", 70.0);
    near(ink(&curves(&f, &s)).2, 55.0 + 50.0, 1e-6);
    s.kerning = false;
    near(ink(&curves(&f, &s)).2, 60.0 + 50.0, 1e-6);
}

#[test]
fn kerning_of_a_real_font() {
    let f = noto();
    let mut s = set("AVATo", 40.0);
    let on = ink(&curves(&f, &s)).2;
    s.kerning = false;
    assert!(ink(&curves(&f, &s)).2 > on + 2.0);
}

#[test]
fn ligatures() {
    let f = noto();
    let letters = |s: &Settings| layout(&f, s).unwrap().kept.letters.len();
    let mut s = set("ffi", 20.0);
    let joined = letters(&s);
    assert!(joined < 3, "{joined}");
    let glyph = &layout(&f, &s).unwrap().kept.glyphs[0];
    assert_eq!(glyph.text, &"ffi"[..glyph.text.len()]);
    assert!(glyph.text.len() > 1);
    // Letters that are spaced apart are not joined.
    s.letter_spacing = 2.0;
    assert_eq!(letters(&s), 3);
}

/// Hebrew alef, bet and gimel of rising height, and Latin a.
fn hebrew() -> Spec {
    Spec::new(vec![
        glyph('a', 600, vec![cw(0, 0, 500, 100)]),
        glyph('\u{5D0}', 600, vec![cw(0, 0, 500, 200)]),
        glyph('\u{5D1}', 600, vec![cw(0, 0, 500, 300)]),
        glyph('\u{5D2}', 600, vec![cw(0, 0, 500, 400)]),
        glyph(' ', 600, Vec::new()),
    ])
}

/// Heights (mm at size 70) of the letters from left to right.
fn heights(text: &str) -> Vec<u32> {
    let c = curves(&hebrew().font(), &set(text, 70.0));
    let mut b: Vec<_> = c.iter().map(|c| ink(std::slice::from_ref(c))).collect();
    b.sort_by(|a, b| a.0.total_cmp(&b.0));
    b.iter().map(|b| b.3.round() as u32).collect()
}

#[test]
fn right_to_left() {
    assert_eq!(heights("\u{5D0}\u{5D1}\u{5D2}"), [40, 30, 20]);
    assert_eq!(heights("a \u{5D0}\u{5D1} a"), [10, 30, 20, 10]);
    assert_eq!(heights("\u{5D0} aa"), [10, 10, 20]);
    // The letters keep their numbers in reading order.
    let c = curves(&hebrew().font(), &set("\u{5D0}\u{5D1}", 70.0));
    let first = c.iter().find(|c| c.letter == 0).unwrap();
    near(ink(std::slice::from_ref(first)).3, 20.0, 1e-6);
}

#[test]
fn scripts_that_are_not_latin() {
    let f = noto();
    for text in ["Ωμέγα", "Привет"] {
        let laid = layout(&f, &set(text, 20.0)).unwrap();
        assert!(laid.messages.is_empty());
        assert_eq!(laid.kept.letters.len(), text.chars().count());
        assert!(!laid.kept.curves(&FINE).unwrap().curves.is_empty());
    }
}

#[test]
fn a_letter_that_the_font_lacks() {
    for f in [noto(), blocks().font()] {
        let laid = layout(&f, &set("a\u{4E00}\u{4E00}", 70.0)).unwrap();
        assert_eq!(laid.messages.len(), 1, "once for each character");
        assert!(matches!(
            laid.messages[0],
            Message::MissingGlyph { ch: '\u{4E00}', .. }
        ));
        assert_eq!(laid.messages[0].code(), "art.font.glyph");
        let c = laid.kept.curves(&FINE).unwrap().curves;
        let boxes = c.iter().filter(|c| c.letter > 0).count();
        assert!(boxes >= 2, "a sign stands for the letter");
    }
    // A glyph that is there but empty is not silent either.
    let f = Spec::new(vec![glyph('e', 600, Vec::new())]).font();
    let laid = layout(&f, &set("e", 70.0)).unwrap();
    assert_eq!(laid.messages.len(), 1);
    assert!(!laid.kept.letters.is_empty());
}

#[test]
fn limits_and_values() {
    let f = blocks().font();
    let long = "a".repeat(MAX_LETTERS + 1);
    assert!(matches!(
        layout(&f, &set(&long, 10.0)),
        Err(ArtError::TooManyLetters(_))
    ));
    assert!(layout(&f, &set(&long[1..], 10.0)).is_ok());
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e9] {
        assert!(layout(&f, &set("a", bad)).is_err());
        let mut s = set("a", 10.0);
        s.fit = Some(Fit {
            width: bad,
            height: 10.0,
            by: FitBy::Size,
        });
        assert!(layout(&f, &s).is_err());
        let kept = layout(&f, &set("a", 10.0)).unwrap().kept;
        let o = fluut_art::CurveOptions {
            tolerance: bad.min(1e-9),
            along: None,
        };
        assert!(kept.curves(&o).is_err());
    }
    let mut s = set("a", 10.0);
    s.letter_spacing = f64::NAN;
    assert!(layout(&f, &s).is_err());
    s.letter_spacing = 0.0;
    s.line_spacing = f64::INFINITY;
    assert!(layout(&f, &s).is_err());
}

#[test]
fn fit_by_size() {
    let f = blocks().font();
    let mut s = set("aa", 10.0);
    s.fit = Some(Fit {
        width: 220.0,
        height: 500.0,
        by: FitBy::Size,
    });
    let laid = layout(&f, &s).unwrap();
    near(laid.kept.size, 140.0, 1e-6);
    near(ink(&laid.kept.curves(&FINE).unwrap().curves).2, 220.0, 1e-5);
    s.fit = Some(Fit {
        width: 220.0,
        height: 35.0,
        by: FitBy::Size,
    });
    near(layout(&f, &s).unwrap().kept.size, 35.0, 1e-6);
}

#[test]
fn fit_by_spacing() {
    let f = blocks().font();
    let mut s = set("aaa\naa", 70.0);
    s.align = Align::Centre;
    for width in [200.0, 160.0] {
        s.fit = Some(Fit {
            width,
            height: 500.0,
            by: FitBy::Spacing,
        });
        let laid = layout(&f, &s).unwrap();
        assert!(laid.messages.is_empty(), "{:?}", laid.messages);
        near(laid.kept.size, 70.0, 1e-9);
        let b = ink(&laid.kept.curves(&FINE).unwrap().curves);
        near(b.2 - b.0, width, 1e-4);
    }
    // One letter has no space between letters to change.
    s.text = "a".into();
    let laid = layout(&f, &s).unwrap();
    assert_eq!(laid.messages[0].code(), "art.text.fit.width");
    s.text = "aaa".into();
    s.fit = Some(Fit {
        width: 200.0,
        height: 20.0,
        by: FitBy::Spacing,
    });
    let laid = layout(&f, &s).unwrap();
    assert_eq!(laid.messages[0].code(), "art.text.fit.height");
}

#[test]
fn kept_form_gives_the_same_curves_without_the_font() {
    let mut s = set("Workshop\nÅçé fi 8& Ωж", 25.0);
    s.align = Align::Centre;
    s.letter_spacing = -0.3;
    let (direct, text) = {
        let f = noto();
        let direct = text_curves(&f, &s, &FINE).unwrap();
        let kept = layout(&f, &s).unwrap().kept;
        (direct, toml::to_string(&kept).unwrap())
    };
    let kept: KeptText = toml::from_str(&text).unwrap();
    assert_eq!(kept.curves(&FINE).unwrap(), direct);
    assert_eq!(toml::to_string(&kept).unwrap(), text);
    assert_eq!(kept.font.family, "Noto Sans");
    // Each outline once.
    let mut seen: Vec<u32> = kept.glyphs.iter().map(|g| g.glyph).collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), kept.glyphs.len());
    assert!(kept.glyphs.len() < kept.letters.len());
}

#[test]
fn the_same_result_on_two_runs() {
    let mut s = set("Twice the same, AVATAR!\nffi é", 12.0);
    s.letter_spacing = -1.0;
    let f = noto();
    let a = text_curves(&f, &s, &FINE).unwrap();
    let b = text_curves(&noto(), &s, &FINE).unwrap();
    assert_eq!(a, b);
    assert_eq!(layout(&f, &s).unwrap(), layout(&f, &s).unwrap());
}

#[test]
fn a_damaged_kept_text() {
    let kept = layout(&blocks().font(), &set("ab", 10.0)).unwrap().kept;
    let bad = |f: &dyn Fn(&mut KeptText)| {
        let mut k = kept.clone();
        f(&mut k);
        assert_eq!(k.curves(&FINE).unwrap_err().code(), "art.text.kept");
    };
    bad(&|k| k.glyphs[0].path = "M 0 0 L".into());
    bad(&|k| k.glyphs[0].path = "M 0 0 L nan 1".into());
    bad(&|k| k.letters[0].0 = 999);
    bad(&|k| k.letters[0].2 = f64::NAN);
    bad(&|k| k.glyphs[0].advance = f64::INFINITY);
    bad(&|k| k.size = -1.0);
    bad(&|k| k.letters = vec![k.letters[0]; MAX_LETTERS + 1]);
    bad(&|k| k.glyphs.push(k.glyphs[0].clone()));
}

#[test]
fn huge_values_end_with_an_error_or_a_coarse_result() {
    let kept = layout(&noto(), &set("o", 10.0)).unwrap().kept;
    // Outlines far beyond any letter.
    let mut k = kept.clone();
    k.glyphs[0].path = "M 0 0 C 1000000000 0 0 1000000000 1 1 Z".into();
    assert_eq!(k.curves(&FINE).unwrap_err().code(), "art.text.kept");
    // The largest that is allowed, at the finest tolerance, ends soon.
    let mut k = kept.clone();
    k.size = 1e5;
    k.glyphs[0].path = "M 0 0 C 10000 0 0 10000 1 1 Z".into();
    let o = fluut_art::CurveOptions {
        tolerance: fluut_art::MIN_TOLERANCE,
        along: None,
    };
    let out = k.curves(&o).unwrap();
    assert!(out.curves.iter().map(|c| c.path.segs.len()).sum::<usize>() < 100_000);
    // Spacing that puts letters out of all reason.
    let mut s = set("oooo", 1e-4);
    s.letter_spacing = 1e5;
    assert!(layout(&noto(), &s).is_err());
}

#[test]
fn a_single_line_font_with_absurd_units() {
    for cap in ["1e-300", "0.0000001", "1e7"] {
        let text = format!("font X\ncap {cap}\nline 16\nglyph I 2\npath M 0 0 L 0 1000000\n");
        assert!(
            fluut_art::Font::from_bytes(text.into_bytes(), 0).is_err(),
            "{cap}"
        );
    }
}
