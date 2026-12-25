// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random strings at random sizes.

mod common;

use common::*;
use fluut_art::{CurveOptions, Font, text_curves};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 96,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn never_panics_and_closed_curves_are_closed(
        text in "[ -~À-ſΑ-ωА-я\u{5D0}-\u{5EA}\n\t\u{300}-\u{308}]{0,24}",
        size in 0.5f64..300.0,
        spacing in -0.3f64..0.3,
        line in any::<bool>(),
    ) {
        let font = if line { Font::builtin_line() } else { noto() };
        let mut s = set(&text, size);
        s.letter_spacing = spacing * size;
        let o = CurveOptions { tolerance: 0.01, along: None };
        let out = text_curves(&font, &s, &o);
        prop_assert!(out.is_ok(), "{:?}", out.err());
        for c in out.unwrap().curves {
            prop_assert_eq!(c.single_line, line);
            if !line {
                assert_closed(&c);
            } else {
                prop_assert!(!c.path.closed);
            }
        }
    }
}
