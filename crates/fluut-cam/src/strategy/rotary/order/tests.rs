// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

const XS: [f64; 4] = [0.0, 2.0, 4.0, 6.0];

/// The cuts `(from, span)` at each of [`XS`].
fn everywhere(of: &[(f64, f64)]) -> Vec<Cut> {
    (0..XS.len())
        .flat_map(|xi| of.iter().map(move |&(from, span)| Cut { xi, from, span }))
        .collect()
}

fn made(
    cuts: &[Cut],
    sense: Option<f64>,
    winds: bool,
    allowed: &dyn Fn(f64, f64) -> bool,
) -> Vec<Made> {
    let rules = Rules {
        xs: &XS,
        radius: 10.0,
        width: 6.0,
        sense,
        winds,
        allowed,
    };
    let out = order(cuts, &rules, (0.0, 0.0));
    // Every cut once, over its own angles.
    let mut seen: Vec<usize> = out.iter().map(|m| m.cut).collect();
    seen.sort_unstable();
    assert_eq!(seen, (0..cuts.len()).collect::<Vec<_>>());
    for m in &out {
        let c = &cuts[m.cut];
        let lo = m.a0.min(m.a1);
        assert_eq!((lo - c.from).rem_euclid(360.0), 0.0, "{m:?} of {c:?}");
        assert_eq!((m.a1 - m.a0).abs(), c.span);
        if let Some(s) = sense {
            assert!((m.a1 - m.a0) * s > 0.0, "{m:?}");
        }
    }
    out
}

fn window(lo: f64, hi: f64) -> bool {
    lo >= -360.0 && hi <= 360.0
}

/// How far A turns between the cuts, degrees.
fn turned(m: &[Made]) -> f64 {
    m.windows(2).map(|w| (w[1].a0 - w[0].a1).abs()).sum()
}

#[test]
fn zigzag_finishes_one_side_before_the_other() {
    let cuts = everywhere(&[(10.0, 160.0), (190.0, 160.0)]);
    let m = made(&cuts, None, false, &window);
    let sides: Vec<bool> = m.iter().map(|m| cuts[m.cut].from > 180.0).collect();
    assert_eq!(
        sides.windows(2).filter(|w| w[0] != w[1]).count(),
        1,
        "{m:?}"
    );
    // On one side the tool does not turn; between them it goes the 20
    // degrees over the part.
    assert_eq!(turned(&m), 20.0, "{m:?}");
}

#[test]
fn a_whole_turn_goes_on_where_the_last_one_ended() {
    let cuts = everywhere(&[(0.0, 360.0)]);
    let m = made(&cuts, None, false, &window);
    assert_eq!(turned(&m), 0.0);
    assert!(m.iter().all(|m| window(m.a0.min(m.a1), m.a0.max(m.a1))));
    // One sense all the time: on an axis that may wind up it just goes on.
    let m = made(&cuts, Some(1.0), true, &window);
    assert_eq!(turned(&m), 0.0);
    assert_eq!(m[3].a1, 4.0 * 360.0);
    let m = made(&cuts, Some(-1.0), true, &window);
    assert_eq!((turned(&m), m[3].a1), (0.0, -4.0 * 360.0));
}

/// With one sense and no room to wind up, A goes back between the cuts.
#[test]
fn an_axis_that_may_not_wind_up_stays_in_its_window() {
    let cuts = everywhere(&[(10.0, 160.0), (350.0, 15.0)]);
    for sense in [None, Some(1.0), Some(-1.0)] {
        let m = made(&cuts, sense, false, &window);
        assert!(
            m.iter().all(|m| window(m.a0.min(m.a1), m.a0.max(m.a1))),
            "{m:?}"
        );
    }
    let limits = |lo: f64, hi: f64| lo >= 0.0 && hi <= 400.0;
    let m = made(&cuts, None, false, &limits);
    assert!(
        m.iter().all(|m| limits(m.a0.min(m.a1), m.a0.max(m.a1))),
        "{m:?}"
    );
}

/// Where the limits allow nothing, a cut stays where it is, for the limits
/// to be reported.
#[test]
fn a_cut_out_of_the_limits_is_not_moved() {
    let cuts = everywhere(&[(100.0, 200.0)]);
    for (sense, a0) in [(None, 100.0), (Some(1.0), 100.0), (Some(-1.0), 300.0)] {
        let m = made(&cuts, sense, false, &|_, _| false);
        assert!(m.iter().all(|m| m.a0 == a0), "{m:?}");
    }
}

/// The uncut material stays at the higher X, so that climb stays climb.
#[test]
fn with_one_sense_neighbours_are_cut_from_the_lowest_x() {
    let mut cuts = everywhere(&[(10.0, 100.0), (150.0, 100.0), (300.0, 100.0)]);
    cuts.retain(|c| c.xi != 2 || c.from != 150.0);
    for sense in [1.0, -1.0] {
        let m = made(&cuts, Some(sense), true, &window);
        for (i, a) in m.iter().enumerate() {
            for b in &m[i + 1..] {
                let (a, b) = (&cuts[a.cut], &cuts[b.cut]);
                let near = XS[a.xi] - XS[b.xi] < 6.0;
                assert!(!(a.xi > b.xi && near && meet(a, b)), "{a:?} before {b:?}");
            }
        }
    }
}

#[test]
fn cuts_meet_across_the_seam() {
    let c = |from, span| Cut { xi: 0, from, span };
    assert!(meet(&c(350.0, 20.0), &c(5.0, 10.0)));
    assert!(meet(&c(5.0, 10.0), &c(350.0, 20.0)));
    assert!(meet(&c(0.0, 360.0), &c(200.0, 1.0)));
    assert!(!meet(&c(350.0, 5.0), &c(5.0, 10.0)));
}
