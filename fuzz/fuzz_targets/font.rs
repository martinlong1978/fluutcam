// SPDX-License-Identifier: MIT OR Apache-2.0

//! Any bytes as a font file: its faces, the layout of a short text and the
//! curves of that. Errors are fine; a panic or a hang is not.

#![no_main]

use fluut_art::{CurveOptions, Font, Settings, faces, text_curves};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = faces(data);
    let Ok(font) = Font::from_bytes(data.to_vec(), 0) else {
        return;
    };
    let settings = Settings {
        text: "Hg é fi AV 8&\nאב Ω".into(),
        size: 10.0,
        ..Settings::default()
    };
    let options = CurveOptions {
        tolerance: 0.05,
        along: None,
    };
    let _ = text_curves(&font, &settings, &options);
});
