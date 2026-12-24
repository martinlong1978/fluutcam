// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

/// A line through the axis, gouged from 4.9 out to the part's 5.
const BELOW: f64 = 4.94;
const TOP: f64 = 4.9;

#[test]
fn a_cut_beyond_the_axis_is_named_only_when_no_other_is_found() {
    let mut m = Maker::NONE;
    assert_eq!(m.chord(), u32::MAX);
    // A wide tool on the far side.
    m.offer(0, &[(-11.0, -5.0)], BELOW, TOP);
    assert!(!m.done());
    assert_eq!(m.chord(), 0);
    // The one that took the material at the gouge.
    m.offer(1, &[(-11.0, -5.0), (4.9, 30.0)], BELOW, TOP);
    assert!(m.done());
    assert_eq!(m.chord(), 1);
}

#[test]
fn a_cut_down_to_the_stock_comes_after_one_below_the_part() {
    let mut m = Maker::NONE;
    m.offer(0, &[(BELOW + 0.5e-3, 30.0)], BELOW, BELOW);
    assert_eq!(m.chord(), 0);
    m.offer(1, &[(-11.0, -5.0)], BELOW, TOP);
    assert_eq!(m.chord(), 1);
}

#[test]
fn a_gouge_that_no_chord_is_found_for_still_has_a_name() {
    assert_eq!(maker(&[7, 8, 9], 1), Some(&8));
    assert_eq!(maker(&[7, 8, 9], Maker::NONE.chord()), Some(&9));
}
