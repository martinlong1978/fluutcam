// SPDX-License-Identifier: MIT OR Apache-2.0

//! The outlines `horizontal` and `contour` go by (#155): walls whose outlines
//! cross at any angle, in gaps a little less and a little more than the tool's
//! width, and round blocks that stand on a flat. How far the tool is in the
//! part, and what it left uncut, is measured on the polygons the parts are
//! made of.

mod support;

use fluut_cam::Generated;
use fluut_cam::cutter::synth::Lcg;
use fluut_cam::follow::setup;
use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_cam::waterline::{Contour, End, Waterline};
use fluut_geom::Point3;
use fluut_path::Motion;
use support::cam::{Stock, codes, run, tool, tp, try_run_with, wire};
use support::finish;
use support::prisms::{Prism, Prisms};

/// The machining tolerance, the most a tool may go into the part.
const TOL: f64 = 0.01;

fn plate() -> Prism {
    Prism::block([30.0, 22.5], 60.0, 45.0, 0.0, 4.0)
}

/// The contours of a 6 mm flat tool at the top of the plate.
fn contours(part: &Prisms) -> Vec<Contour> {
    let g = part.geometry();
    let t = finish::tp("contour", "f6", "[passes]\nstep_down = 6\n");
    let tl = finish::tool("f6");
    let input = finish::input(&g, &t, &tl);
    let mut st = setup(&input, "contour").unwrap();
    let region = st.region(&input, 3.0 + TOL).unwrap();
    Waterline::new(&st.q, &region, TOL, 1.5, 1.5, None).level(4.0)
}

/// All contours of `part` close, `n` of them, and none is in the part.
fn assert_closed(name: &str, part: &Prisms, n: usize) {
    let cs = contours(part);
    let ends: Vec<_> = cs.iter().map(|c| (c.closed, c.stops())).collect();
    assert!(cs.iter().all(|c| c.closed), "{name}: {ends:?}");
    assert_eq!(cs.len(), n, "{name}");
    for w in cs.iter().flat_map(|c| c.pts.windows(2)) {
        for k in 0..=20 {
            let p = w[0].p + (w[1].p - w[0].p) * (f64::from(k) / 20.0);
            let deep = part.depth(Point3::new(p.x(), p.y(), 4.0), 3.0, 0.0);
            assert!(deep <= 0.5 * TOL, "{name}: {deep} at {p:?}");
        }
    }
}

#[test]
fn outlines_turn_back_between_two_blocks() {
    // Two blocks side by side: the ways round them cross in a cusp in front
    // of the gap and behind it, the sharper the nearer the gap is to the
    // tool's width.
    for gap in [0.5, 3.0, 5.0, 5.9, 5.99, 5.999, 5.9999, 6.0001, 6.001, 6.1] {
        for deg in [0.0, 17.0, 45.0] {
            let (s, c) = libm::sincos(f64::to_radians(deg));
            let d = 12.0 + gap;
            let part = Prisms(vec![
                plate(),
                Prism::block([15.0, 15.0], 12.0, 14.0, deg, 12.0),
                Prism::block([15.0 + d * c, 15.0 + d * s], 12.0, 10.0, deg, 12.0),
            ]);
            let n = if gap < 6.0 { 1 } else { 2 };
            assert_closed(&format!("gap {gap} at {deg}°"), &part, n);
        }
    }
}

#[test]
fn outlines_turn_at_any_corner() {
    // Two walls that meet at an angle.
    for deg in [150.0, 120.0, 95.0, 90.0, 85.0, 60.0, 45.0, 20.0, 5.0f64] {
        let (s, c) = libm::sincos(deg.to_radians());
        let (a, b) = ([15.0, 10.0], [15.0 + 30.0 * c, 10.0 + 30.0 * s]);
        let part = Prisms(vec![
            plate(),
            Prism::new(&[[15.0, 5.0], [45.0, 5.0], [45.0, 10.0], a], 12.0),
            Prism::new(
                &[
                    a,
                    b,
                    [b[0] - 4.0 * s, b[1] + 4.0 * c],
                    [a[0] - 4.0 * s, a[1] + 4.0 * c],
                ],
                12.0,
            ),
        ]);
        assert_closed(&format!("{deg}°"), &part, 1);
    }
}

#[test]
fn outlines_do_not_step_over_a_corner_beside_a_straight_wall() {
    // The corner of a turned block near a long wall: the way along the wall
    // is shut over a short length only.
    for short in [
        0.5, 0.2, 0.1, 0.07, 0.05, 0.03, 0.02, 0.012, 0.006, -0.001, -0.1f64,
    ] {
        for k in 0..8 {
            let at = 30.0 + 0.19 * f64::from(k);
            let half = 5.0 * std::f64::consts::SQRT_2;
            let part = Prisms(vec![
                plate(),
                Prism::block([30.0, 7.5], 50.0, 5.0, 0.0, 12.0),
                Prism::block([at, 16.0 - short + half], 10.0, 10.0, 45.0, 12.0),
            ]);
            let n = if short > 0.0 { 1 } else { 2 };
            assert_closed(&format!("{short} short at {at}"), &part, n);
        }
    }
}

#[test]
fn an_outline_that_stops_is_not_closed() {
    let part = Prisms(vec![
        plate(),
        block([10.0, 10.0], [20.0, 20.0], 12.0),
        block([35.0, 25.0], [50.0, 35.0], 12.0),
    ]);
    let g = part.geometry();
    let t = finish::tp("contour", "f6", "[passes]\nstep_down = 6\n");
    let tl = finish::tool("f6");
    let input = finish::input(&g, &t, &tl);
    let mut st = setup(&input, "contour").unwrap();
    let region = st.region(&input, 3.0 + TOL).unwrap();
    let wl = Waterline::new(&st.q, &region, TOL, 1.5, 1.5, None);
    let mut cs = wl.level(4.0);
    assert_eq!(cs.len(), 2);
    let whole = wl.reach(&cs, 4.0);
    assert!(whole.broken.is_empty());
    assert_eq!(whole.broken_in(&whole.region, TOL), None);
    assert_eq!(wl.material_in(&whole.region, 4.0), None);
    // The check that does not go by the outlines sees a block that no
    // outline goes round.
    let one = wl.reach(&cs[1..], 4.0);
    assert!(wl.material_in(&one.region, 4.0).is_some());

    // A part of one is missing: the area it goes through is known to be
    // wrong, and where.
    let n = cs[0].pts.len();
    cs[0].pts.truncate(2 * n / 3);
    cs[0].closed = false;
    cs[0].ends = (End::Lost, End::Lost);
    let stops = cs[0].stops();
    let part_of = wl.reach(&cs, 4.0);
    assert_eq!(part_of.broken.len(), 1);
    assert_eq!(part_of.broken_in(&part_of.region, TOL), Some(stops[0]));
    assert_eq!(part_of.places().collect::<Vec<_>>(), stops[..1]);

    // Ends that do not pair up on the edge of the region: nothing is known,
    // and there is a place to name.
    cs[0].ends = (End::Region, End::Region);
    let twice = [cs[0].clone(), cs[0].clone()];
    let none = wl.reach(&twice, 4.0);
    assert!(none.region.is_empty());
    assert_eq!(none.places().count(), 2);
}

/// A block from its lowest to its highest corner, up to `top`.
fn block(lo: [f64; 2], hi: [f64; 2], top: f64) -> Prism {
    Prism::new(&[lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]], top)
}

/// The deepest that a toolpath of a 6 mm flat tool on `part` goes into it.
fn deepest(part: &Prisms, kind: &str, geo: &str, passes: &str) -> f64 {
    let mut g = part.geometry();
    let (a, b) = ([5.0, 5.0, 25.0], [30.0, 25.0, 25.0]);
    g.bodies
        .extend(wire(&[a, [b[0], a[1], a[2]], b, [a[0], b[1], a[2]], a]).bodies);
    let t = tp(
        kind,
        "f6",
        &format!(
            "[geometry]\n{geo}[passes]\n{passes}[linking]\nretract = \"stay_down\"\n\
             lead_in = {{ kind = \"none\" }}\nlead_out = {{ kind = \"none\" }}\n"
        ),
    );
    let r = run(&g, &t, Stock::new([0.0, 0.0, 0.0], [60.0, 45.0, 20.0]));
    assert!(!r.result.passes().is_empty());
    assert_eq!(codes(&r), Vec::<String>::new());
    part.deepest(&r, 3.0, 0.0).0
}

#[test]
fn horizontal_goes_round_three_blocks_with_narrow_gaps() {
    // The outline round all three has a cusp in front of each gap. In the
    // pieces between them, closed by chords, most of a block was missing.
    let part = Prisms(vec![
        plate(),
        block([10.0, 10.0], [28.0, 22.0], 12.0),
        block([33.0, 10.0], [50.0, 22.0], 12.0),
        block([16.0, 27.0], [44.0, 38.0], 12.0),
    ]);
    for pattern in ["offset", "raster"] {
        let passes = format!("stepover = 3\npattern = \"{pattern}\"\n");
        let deep = deepest(&part, "horizontal", "", &passes);
        assert!(deep <= TOL, "{pattern}: {deep}");
    }
}

#[test]
fn horizontal_beside_a_slot_as_wide_as_the_tool() {
    // To a micron, one trace can go through and another turn back.
    for more in [0.0, 1e-7, 3e-7, 1e-6, 1.07e-6, 3e-6, 1e-5, 1e-4] {
        for gap in [6.0 - more, 6.0 + more] {
            let part = Prisms(vec![
                plate(),
                block([25.8, 6.0], [31.8, 15.0], 12.0),
                block([28.4, 15.0 + gap], [45.4, 30.0], 12.0),
            ]);
            for geo in [
                "",
                "boundary = { curves = [{ body = \"b-w\" }], tool_containment = \"centre\" }\n",
            ] {
                let deep = deepest(&part, "horizontal", geo, "stepover = 3\n");
                assert!(deep <= TOL, "{gap}: {deep}");
            }
        }
    }
}

#[test]
fn horizontal_keeps_off_a_block_across_the_boundary() {
    // The corner of the boundary is in the block: the outline comes in over
    // one side of the boundary and leaves over the next.
    let part = Prisms(vec![plate(), block([20.0, 15.0], [40.0, 35.0], 12.0)]);
    let geo = "boundary = { curves = [{ body = \"b-w\" }], tool_containment = \"centre\" }\n";
    let deep = deepest(&part, "horizontal", geo, "stepover = 3\n");
    assert!(deep <= TOL, "{deep}");
}

#[test]
fn contour_links_do_not_cut_across_a_corner() {
    // The level at the top of the lower block has a pass round the higher
    // one only. The way there from the level above starts and ends on its
    // outline, with the corner of the block between.
    let part = Prisms(vec![
        plate(),
        block([1.0, 2.0], [19.0, 19.0], 11.0),
        block([17.5, 12.0], [26.5, 26.0], 15.5),
    ]);
    let deep = deepest(&part, "contour", "", "step_down = 6\n");
    assert!(deep <= TOL, "{deep}");
}

/// A random triangle or block with its middle on the plate.
fn random_prism(rng: &mut Lcg) -> Prism {
    let mut u = |a: f64, b: f64| a + (b - a) * rng.uniform();
    let (x, y, top) = (u(4.0, 56.0), u(4.0, 41.0), u(6.0, 20.0));
    if u(0.0, 1.0) < 0.6 {
        let deg = if u(0.0, 1.0) < 0.3 { 0.0 } else { u(0.0, 90.0) };
        return Prism::block([x, y], u(2.0, 22.0), u(2.0, 22.0), deg, top);
    }
    // A corner of 8° to 90°.
    let (at, open) = (u(0.0, 360.0), u(8.0, 90.0));
    let mut leg = |deg: f64| {
        let ((s, c), l) = (libm::sincos(deg.to_radians()), u(5.0, 25.0));
        [x + l * c, y + l * s]
    };
    Prism::new(&[[x, y], leg(at), leg(at + open)], top)
}

/// Blocks and wedges at any angle on a plate, some of them a tool's width
/// apart to within 1 mm, down to a micron.
fn random_part(rng: &mut Lcg, d: f64) -> Prisms {
    let mut v = vec![plate()];
    for _ in 0..2 + (3.0 * rng.uniform()) as usize {
        let p = random_prism(rng);
        if rng.uniform() < 0.4 {
            // A twin beyond the first side.
            let ([a, b], l) = ([p.outline[0], p.outline[1]], 3.0 + 12.0 * rng.uniform());
            let gap = d
                + (if rng.uniform() < 0.5 { -1.0 } else { 1.0 })
                    * libm::pow(10.0, -6.0 * rng.uniform());
            let side = libm::hypot(b[0] - a[0], b[1] - a[1]);
            let u = [(b[0] - a[0]) / side, (b[1] - a[1]) / side];
            let at =
                |s: f64, out: f64| [a[0] + s * u[0] + out * u[1], a[1] + s * u[1] - out * u[0]];
            let s0 = side * rng.uniform() - l;
            let s1 = s0 + 2.0 + (l + side) * rng.uniform();
            v.push(Prism::new(
                &[at(s0, gap + l), at(s1, gap + l), at(s1, gap), at(s0, gap)],
                p.top,
            ));
        }
        v.push(p);
    }
    Prisms(v)
}

/// How far the place `p` is from the cuts of `r` at `z`.
struct Cuts(Vec<(Point3, Point3)>);

impl Cuts {
    fn at(r: &Generated, z: f64) -> Cuts {
        Cuts(
            r.result
                .segments()
                .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
                .flat_map(|s| fluut_path::linearize(s, 1e-3))
                .map(|l| (l.start().unwrap().xyz, l.end().unwrap().xyz))
                .filter(|(a, b)| (a.z() - z).abs() < 1e-6 && (b.z() - z).abs() < 1e-6)
                .collect(),
        )
    }

    fn distance(&self, p: [f64; 2]) -> f64 {
        (self.0.iter())
            .map(|(a, b)| {
                let (dx, dy) = (b.x() - a.x(), b.y() - a.y());
                let (px, py) = (p[0] - a.x(), p[1] - a.y());
                let l2 = dx * dx + dy * dy;
                let t = if l2 > 0.0 {
                    ((px * dx + py * dy) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                libm::hypot(px - t * dx, py - t * dy)
            })
            .fold(f64::INFINITY, f64::min)
    }
}

/// Whether the place about `p` where `free` holds is less than `gap` wide in
/// Y: it can lie between two seed lines, and is then left uncut (a known
/// limit, on the safe side).
fn between_seeds(p: [f64; 2], gap: f64, free: impl Fn([f64; 2]) -> bool) -> bool {
    let at = |i: i32, j: i32| [p[0] + 0.05 * f64::from(i), p[1] + 0.05 * f64::from(j)];
    let mut seen = std::collections::BTreeSet::from([(0, 0)]);
    let mut open = vec![(0, 0)];
    let (mut lo, mut hi) = (0, 0);
    while let Some((i, j)) = open.pop() {
        (lo, hi) = (lo.min(j), hi.max(j));
        if 0.05 * f64::from(hi - lo) > gap {
            return false;
        }
        for (a, b) in [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)] {
            if free(at(a, b)) && seen.insert((a, b)) {
                open.push((a, b));
            }
        }
    }
    true
}

/// `horizontal` and `contour` on random parts, with and without a boundary:
/// no move is in the part, no outline is lost, and what the tool can reach is
/// cut. `OUTLINE_CASES` sets the number of parts.
#[test]
fn random_blocks_and_wedges() {
    let env = |k: &str, d: usize| std::env::var(k).map_or(d, |n| n.parse().unwrap());
    let (cases, only) = (env("OUTLINE_CASES", 12), env("OUTLINE_ONLY", usize::MAX));
    let mut bad = Vec::new();
    let mut lost = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    let mut made = 0;
    for case in 0..cases {
        if only != usize::MAX && case != only {
            continue;
        }
        let mut rng = Lcg(155 + 1000 * case as u64);
        rng.uniform();
        let tl = ["f6", "f6", "f3", "r6", "b6"][case % 5];
        let t0 = tool(tl);
        let (r, corner) = (t0.radius(), t0.corner_radius());
        let part = random_part(&mut rng, 2.0 * r);
        let mut g: SetupGeometry = part.geometry();
        // A boundary across the walls, in a third of the parts.
        let edge = (case % 3 == 2).then(|| {
            let (x, y) = (2.0 + 25.0 * rng.uniform(), 2.0 + 18.0 * rng.uniform());
            [
                x,
                y,
                x + 12.0 + 18.0 * rng.uniform(),
                y + 10.0 + 12.0 * rng.uniform(),
            ]
        });
        let mut geo = String::new();
        if let Some([x0, y0, x1, y1]) = edge {
            let z = 25.0;
            g.bodies.extend(
                wire(&[
                    [x0, y0, z],
                    [x1, y0, z],
                    [x1, y1, z],
                    [x0, y1, z],
                    [x0, y0, z],
                ])
                .bodies,
            );
            geo += "boundary = { curves = [{ body = \"b-w\" }], tool_containment = \"centre\" }\n";
        }
        let within = |p: [f64; 2], m: f64| {
            edge.is_none_or(|[x0, y0, x1, y1]| {
                p[0] > x0 + m && p[0] < x1 - m && p[1] > y0 + m && p[1] < y1 - m
            })
        };
        let stock = Stock::new([0.0, 0.0, 0.0], [60.0, 45.0, 20.0]);
        for (kind, passes) in [
            ("horizontal", "stepover = 2\n".to_string()),
            (
                "horizontal",
                "stepover = 2\npattern = \"raster\"\npass_angle_deg = 30\n".into(),
            ),
            ("contour", "step_down = 6\n".into()),
        ] {
            let retract = ["full", "minimum", "stay_down"][(3.0 * rng.uniform()) as usize];
            let flat = if rng.uniform() < 0.3 && kind == "horizontal" {
                format!("drive_faces = [{{ face = \"{}\" }}]\n", face_id("b-0", 1))
            } else {
                String::new()
            };
            let t = tp(
                kind,
                tl,
                &format!(
                    "[geometry]\n{geo}{flat}[passes]\n{passes}[linking]\nretract = \"{retract}\"\n\
                     lead_in = {{ kind = \"none\" }}\nlead_out = {{ kind = \"none\" }}\n"
                ),
            );
            let name = format!("case {case} {kind} {tl} {retract} {passes:?} {edge:?}");
            let res = match try_run_with(&g, &t, stock, None) {
                Ok(res) => res,
                Err(e) => {
                    refused.push(format!("{name}: refused, {e:?}"));
                    continue;
                }
            };
            made += 1;
            let (deep, at) = part.deepest(&res, r, corner);
            if deep > TOL + 1e-9 {
                bad.push(format!("{name}: {deep:.4} in the part at {at:?}"));
            }
            // A gap within 0.1 µm of the tool's width is neither open nor
            // shut: a contour may stop there, and says so.
            let slot = kind == "contour" && part.slot(2.0 * r, 1e-4);
            if !slot && codes(&res).iter().any(|c| c.ends_with(".outline_lost")) {
                lost.push(format!("{name}: lost, {:?}", res.diagnostics));
            }
            // What the tool can reach.
            let cuts = Cuts::at(&res, 4.0);
            let free =
                |p: [f64; 2], m: f64| part.depth(Point3::new(p[0], p[1], 4.0), r + m, corner) < 0.0;
            if kind == "horizontal" {
                let mut left = None;
                for i in 0..120 {
                    for j in 0..90 {
                        let p = [0.25 + 0.5 * f64::from(i), 0.25 + 0.5 * f64::from(j)];
                        let on = -part.0[0].distance(p[0], p[1]) > r + 0.05;
                        if on
                            && within(p, 0.05)
                            && free(p, 0.05)
                            && cuts.distance(p) > r
                            && !between_seeds(p, 0.5 * r, |q| within(q, 0.0) && free(q, 0.0))
                        {
                            left = Some(p);
                        }
                    }
                }
                if let Some(p) = left {
                    bad.push(format!("{name}: the flat is not cut at {p:?}"));
                }
            } else if corner == 0.0 {
                let ps = part.0[1..].iter().flat_map(|b| b.round(r + 1e-3, 0.5));
                let seen = |&p: &[f64; 2]| {
                    free(p, -1e-4)
                        && within(p, 0.05)
                        && !between_seeds(p, 0.5 * r, |q| {
                            within(q, 0.0) && free(q, if q == p { -1e-4 } else { 0.0 })
                        })
                };
                let far = (ps.filter(seen))
                    .map(|p| (cuts.distance(p), p))
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((d, p)) = far.filter(|x| x.0 > 0.05) {
                    bad.push(format!("{name}: the wall is not cut at {p:?}, {d}"));
                }
            }
        }
    }
    // A lost outline is the cause of what is not cut: both are told.
    bad.extend(lost);
    assert!(bad.is_empty(), "{} bad:\n{}", bad.len(), bad.join("\n"));
    // A region calculation that fails makes no toolpath (Known limits); it
    // must stay rare.
    let failed = refused.iter().all(|e| e.contains("cam.region."));
    assert!(
        failed && 200 * refused.len() <= made + 200,
        "{} refused:\n{}",
        refused.len(),
        refused.join("\n")
    );
    eprintln!("{made} toolpaths, {} refused", refused.len());
}
