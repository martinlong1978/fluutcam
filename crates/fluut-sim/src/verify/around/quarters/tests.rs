// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn gouge(segment: usize, p: [f64; 3], depth: f64) -> Finding {
    Finding {
        check: Check::Gouge,
        toolpath: 0,
        segment,
        position: DVec3::from_array(p),
        depth,
    }
}

#[test]
fn a_gouge_both_checks_find_is_kept_once_with_the_larger_depth() {
    let radial = vec![
        gouge(1, [10.0, 0.0, 4.7], 0.30),
        gouge(1, [20.0, 3.3, 3.3], 0.25),
    ];
    let quarters = vec![
        // The first again, a ray away and on another segment, deeper.
        gouge(2, [10.2, 0.2, 4.7], 0.32),
        // The second again, shallower.
        gouge(3, [20.0, 3.4, 3.4], 0.20),
        // Beside a wall, where no line from the axis reaches.
        gouge(4, [10.0, 1.5, 4.7], 0.30),
    ];
    let m = merge(radial, quarters, 0.8);
    assert_eq!(m.len(), 3, "{m:?}");
    // Deepest first; each place once, with the larger depth and its
    // finding's segment.
    assert_eq!(m[0], gouge(2, [10.2, 0.2, 4.7], 0.32));
    assert_eq!(m[1], gouge(4, [10.0, 1.5, 4.7], 0.30));
    assert_eq!(m[2], gouge(1, [20.0, 3.3, 3.3], 0.25));
}
