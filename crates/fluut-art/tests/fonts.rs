// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading fonts, and input that is broken.

mod common;

use common::*;
use fluut_art::{Font, FontError, MAX_FONT_BYTES, faces, layout};

fn h_font() -> Spec {
    Spec::new(vec![glyph('H', 600, vec![cw(50, 0, 550, 600)])])
}

#[test]
fn reads_names_and_hash() {
    let f = noto();
    assert_eq!(f.info().family, "Noto Sans");
    assert_eq!(f.info().style, "Regular");
    assert!(!f.info().bold && !f.info().italic && !f.info().single_line);
    assert!(f.hash().starts_with("sha256:"));
    assert_eq!(f.hash().len(), 7 + 64);
    assert_eq!(f.cap_height(), 714.0);
    let hack = Font::from_bytes(HACK.to_vec(), 0).unwrap();
    assert_eq!(hack.info().family, "Hack");
    assert_ne!(hack.hash(), f.hash());
}

#[test]
fn bold_and_italic() {
    let mut s = h_font();
    (s.bold, s.italic, s.style) = (true, true, "Bold Italic".into());
    let f = s.font();
    assert!(f.info().bold && f.info().italic);
    assert_eq!(f.info().style, "Bold Italic");
}

#[test]
fn reads_a_collection() {
    let mut second = h_font();
    second.family = "Test Serif".into();
    let bytes = collection(&[h_font(), second]);
    let all = faces(&bytes).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].family, "Test Serif");
    assert_eq!(all[1].index, 1);
    let f = Font::from_bytes(bytes.clone(), 1).unwrap();
    assert_eq!(f.info().family, "Test Serif");
    assert_eq!(curves(&f, &set("H", 10.0)).len(), 1);
    assert_eq!(
        Font::from_bytes(bytes, 2).unwrap_err(),
        FontError::NoFace(2)
    );
    assert_eq!(
        Font::from_bytes(h_font().build(), 1).unwrap_err(),
        FontError::NoFace(1)
    );
}

#[test]
fn capital_height_without_the_value() {
    let mut s = h_font();
    s.cap_height = None;
    assert_eq!(s.font().cap_height(), 600.0, "height of H");
    s.glyphs[1].ch = Some('x');
    assert_eq!(s.font().cap_height(), 700.0, "0.7 of the em");
    s.glyphs[1].ch = Some('I');
    assert_eq!(s.font().cap_height(), 600.0, "another flat capital");
}

#[test]
fn not_a_font() {
    for bytes in [vec![], vec![0; 4], b"<svg/>".to_vec(), vec![0xFF; 4096]] {
        assert!(Font::from_bytes(bytes, 0).is_err());
    }
    let big = vec![0; MAX_FONT_BYTES + 1];
    assert!(matches!(
        Font::from_bytes(big, 0),
        Err(FontError::TooLarge(_))
    ));
}

/// Reads, and lays out if it reads. Only a panic fails.
fn try_all(bytes: Vec<u8>) {
    let _ = faces(&bytes);
    if let Ok(f) = Font::from_bytes(bytes, 0)
        && let Ok(laid) = layout(&f, &set("H Ag é fi AV", 10.0))
    {
        let _ = laid.kept.curves(&FINE);
    }
}

#[test]
fn every_cut_off_length() {
    let small = h_font().build();
    for n in 0..small.len() {
        try_all(small[..n].to_vec());
    }
    let ttc = collection(&[h_font(), h_font()]);
    for n in (0..ttc.len()).step_by(3) {
        try_all(ttc[..n].to_vec());
    }
    // A real font: each table boundary and many places between them.
    for n in (0..NOTO.len()).step_by(997).chain(0..600) {
        try_all(NOTO[..n].to_vec());
    }
}

#[test]
fn damaged_bytes() {
    let small = h_font().build();
    for i in 0..small.len() {
        for v in [0, 1, 0x7F, 0xFF] {
            let mut b = small.clone();
            b[i] = v;
            try_all(b);
        }
    }
}

#[test]
fn composite_glyphs_that_multiply() {
    // Each glyph is eight of the one before: 4 · 8^6 points.
    let mut s = Spec::new(vec![glyph('a', 500, vec![cw(0, 0, 10, 10)])]);
    for level in 2..=7u16 {
        s.glyphs.push(Glyph {
            ch: (level == 7).then_some('b'),
            advance: 500,
            contours: Vec::new(),
            parts: (0..8).map(|i| (level - 1, i * 20, 0)).collect(),
            raw: Vec::new(),
        });
    }
    let f = s.font();
    assert_eq!(
        layout(&f, &set("b", 10.0)).unwrap_err().code(),
        "art.font.glyph_complex"
    );
    // A composite of itself.
    s.glyphs[1].parts = vec![(1, 0, 0)];
    assert!(layout(&s.font(), &set("a", 10.0)).is_err());
}

#[test]
fn outlines_of_an_opentype_font_with_cubics() {
    // A circle of radius 300 about (300, 300), as four cubics.
    let cs = charstring(&[
        (&[600, 300], 21),
        (&[0, 166, -134, 134, -166, 0], 8),
        (&[-166, 0, -134, -134, 0, -166], 8),
        (&[0, -166, 134, -134, 166, 0], 8),
        (&[166, 0, 134, 134, 0, 166], 8),
        (&[], 14),
    ]);
    let s = Spec::new(vec![glyph('O', 650, Vec::new())]);
    let f = Font::from_bytes(s.build_cff(&[cs]), 0).unwrap();
    let c = curves(&f, &set("O", 70.0));
    assert_eq!(c.len(), 1);
    let (outer, holes, area) = shape(&c);
    assert_eq!((outer, holes), (1, 0));
    // 300 units are 30 mm.
    assert!((area - std::f64::consts::PI * 900.0).abs() < 3.0, "{area}");
}

/// Found by the fuzz target: a glyph without points but with data after the
/// (empty) list of contours makes the reader index past its end.
#[test]
fn a_glyph_without_points_but_with_data() {
    let mut hollow = glyph('a', 500, Vec::new());
    // No contours, a box, no instructions, and three bytes more.
    hollow.raw = vec![0, 0, 0, 0, 0, 0, 0, 100, 0, 100, 0, 0, 1, 2, 3, 0];
    let mut whole = glyph('b', 500, Vec::new());
    whole.parts = vec![(1, 0, 0)];
    let f = Spec::new(vec![hollow, whole]).font();
    let laid = layout(&f, &set("a", 10.0)).unwrap();
    assert_eq!(laid.messages[0].code(), "art.font.glyph");
    let e = layout(&f, &set("b", 10.0)).unwrap_err();
    assert!(!e.to_string().contains("the reader stopped"), "{e}");
}
