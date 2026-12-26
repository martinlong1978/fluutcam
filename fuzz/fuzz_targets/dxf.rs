// SPDX-License-Identifier: MIT OR Apache-2.0

//! Any bytes into the DXF reader, with small limits so that runs are not
//! spent on legitimately large drawings.

#![no_main]

use fluut_io_2d::{Limits, Options, read_dxf};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let opts = Options {
        scale: Some(1.0),
        limits: Limits {
            max_curves: 10_000,
            max_items: 10_000,
            max_points: 10_000,
            ..Limits::default()
        },
        ..Options::default()
    };
    if let Ok(r) = read_dxf(data, &opts) {
        // Every curve has its look, and the report counts them.
        let mut hidden = 0;
        for w in &r.wires {
            assert_eq!(w.looks.len(), w.curves.len());
            hidden += w.looks.iter().filter(|l| l.hidden).count();
        }
        assert_eq!(hidden, r.report.hidden as usize);
        assert!(r.report.texts.len() <= r.report.text_count as usize);
    }
});
