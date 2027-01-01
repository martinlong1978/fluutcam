// SPDX-License-Identifier: MIT OR Apache-2.0

//! Floors with lower ground beside them (#238): the tool goes past an open
//! edge as far as it takes to cut the floor clean, and no farther, and never
//! into the part.
//!
//! The random parts are upright prisms, so where the tool may be is a distance
//! to polygons. The measure is a grid of points and knows nothing of the
//! program but the path.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{SetupBody, SetupGeometry};
use fluut_geom::Point3;
use fluut_model::Diagnostic;
use fluut_path::{Motion, linearize};
use support::audit::{Columns, Shape, engaged};
use support::cam::*;
use support::over::{Grid, H};
use support::parts::Rng;
use support::prisms::{Prism, Prisms};
use support::step;

const KINDS: [&str; 2] = ["pocket_2d", "optimised_load_2d"];
const R: f64 = 3.0;
/// The top face of each prism.
const TOP: usize = 1;
const LOAD: f64 = 1.5;
const CLOSED: &str = "open_edges = false\n";

fn faces(ids: &[String]) -> String {
    let all: Vec<String> = ids
        .iter()
        .map(|i| format!("{{ face = \"{i}\" }}"))
        .collect();
    format!("[geometry]\ndrive_faces = [{}]\n", all.join(", "))
}

fn tops(of: &[usize]) -> String {
    let all: Vec<String> = of.iter().map(|i| format!("f-{i}.{TOP}")).collect();
    faces(&all)
}

fn passes(kind: &str, step: f64) -> String {
    match kind {
        "pocket_2d" => format!("[passes]\nstep_down = {step}\n"),
        "horizontal" => "[passes]\nstepover = 2.0\n".to_owned(),
        _ => format!("[passes]\nstep_down = {step}\noptimal_load = {LOAD}\n"),
    }
}

/// The message with `code`, if `r` has one.
fn told<'a>(r: &'a Generated, code: &str) -> Option<&'a Diagnostic> {
    r.diagnostics.iter().find(|d| d.code == code)
}

const RIB: &str = "cam.geometry.rib_left";

/// The levels of a pocket from `top` down over floors at the heights `floors`,
/// each with the floor of its step.
fn levels(top: f64, floors: &[f64], step: f64) -> Vec<(f64, f64)> {
    let mut zs = floors.to_vec();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup();
    let mut from = top;
    let mut out = Vec::new();
    for z in zs {
        let n = ((from - z) / step - 1e-9).ceil().max(1.0);
        out.extend((1..=n as usize).map(|k| (from + (z - from) * k as f64 / n, z)));
        from = z;
    }
    out
}

/// What [`check`] has measured.
#[derive(Debug, Default, Clone, Copy)]
struct Seen {
    /// How far the centre went out of the floors, and into the part.
    out: f64,
    into: f64,
    /// The deepest stock that one move met; of many parts, in steps down.
    met: f64,
}

/// Checks the whole path of `res` over the floors `picked` of `part`.
fn check(
    name: &str,
    part: &Prisms,
    picked: &[usize],
    stock: &Stock,
    step: f64,
    res: &Generated,
) -> Seen {
    let (into, at) = part.deepest(res, R, 0.0);
    assert!(into < 0.02, "{name}: {into} mm into the part at {at:?}");
    let heights: Vec<f64> = picked.iter().map(|&i| part.0[i].top).collect();
    let zs = levels(stock.max[2], &heights, step);
    let grid = Grid::new(stock, part, picked, R);
    // How far out the tool has to go for each place at a level or a lower one.
    let mut out: Vec<Option<f64>> = vec![None; grid.out.len()];
    let mut need = Vec::new();
    for &(z, floor) in zs.iter().rev() {
        for (o, n) in out.iter_mut().zip(grid.needed(part, floor, 0.0, 0.0)) {
            // Where no centre of the grid fits, one between them may.
            let n = n.unwrap_or(R);
            *o = Some(o.map_or(n, |o: f64| o.max(n)));
        }
        need.push((z, out.clone()));
    }
    let shape = Shape::of(&tool("f6"));
    let mut left = Columns::block(stock.min, stock.max, 0.4);
    let mut seen = Seen {
        out: f64::NEG_INFINITY,
        into,
        met: 0.0,
    };
    for s in res.result.segments() {
        let Some(m) = s.motion().map(|m| m.motion) else {
            continue;
        };
        for l in linearize(s, 1e-3) {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            let (deep, c) = left.sweep(&shape, a, b);
            let most = if m == Motion::Rapid {
                0.02
            } else {
                step + 0.02
            };
            assert!(
                deep <= most,
                "{name}: {m:?} to {b:?} goes {deep} mm deep into the stock at {c:?}"
            );
            seen.met = seen.met.max(deep);
            if b.z() >= stock.max[2] {
                continue;
            }
            let z = a.z().min(b.z());
            let Some((_, need)) = need.iter().rev().find(|n| n.0 <= z + 1e-6) else {
                panic!("{name}: a move at Z {z}, below every level");
            };
            let n = (a.distance(b) / H).ceil().max(1.0) as usize;
            for k in 0..=n {
                let p: Point3 = a.lerp(b, k as f64 / n as f64);
                let p = [p.x(), p.y()];
                let own =
                    (grid.near(p, 0.75 * H).map(|k| grid.out[k])).fold(f64::INFINITY, f64::min);
                seen.out = seen.out.max(own);
                // Over the floors with all of the tool, or not farther out than
                // some place in its reach asks for. The steps outwards are a
                // quarter of the radius.
                let by = own - 0.25 * R - 1.5 * H;
                assert!(
                    by <= -R
                        || grid
                            .near(p, 1.125 * R + H)
                            .any(|q| need[q].is_some_and(|n| n >= by)),
                    "{name}: the centre is {own} mm out of the floors at {p:?}, Z {z}, for nothing"
                );
            }
        }
    }
    // What the tool can reach over a floor is gone down to it. The optimised
    // load may leave some, and then says so.
    if !cleared(res) {
        return seen;
    }
    for &i in picked {
        let floor = part.0[i].top;
        let can = grid.needed(part, floor, 0.1, 0.3);
        for (c, top) in left.top.iter().enumerate() {
            let p = left.at(c);
            let over = part.0[i].distance(p[0], p[1]) < -0.05
                && (part.0.iter()).all(|q| q.top <= floor || q.distance(p[0], p[1]) > 0.0);
            if over && grid.near(p, 0.75 * H).all(|q| can[q].is_some()) {
                assert!(
                    *top <= floor + 1e-6,
                    "{name}: Z {top} is left at {p:?} over the floor at Z {floor}"
                );
            }
        }
    }
    // A rib that is named stands there, over nothing that is picked.
    if let Some(d) = told(res, RIB) {
        assert!(
            !d.marks.places.is_empty() && !d.marks.faces.is_empty(),
            "{name}: {d:?}"
        );
        let wide = d
            .message
            .split("up to ")
            .nth(1)
            .and_then(|m| m.split(' ').next());
        let wide: f64 = wide.expect("a width").parse().expect("a number");
        for (i, p) in d.marks.places.iter().enumerate() {
            let c = left.nearest([p[0], p[1]]).expect("a place in the stock");
            // The columns are 0.4 mm apart, and the largest place is the first.
            assert!(
                left.top[c] > p[2] + 0.05 || i > 0 || wide < 0.8,
                "{name}: nothing stands at {p:?}: {}",
                d.message
            );
            assert!(
                picked
                    .iter()
                    .all(|&i| part.0[i].distance(p[0], p[1]) > -0.01),
                "{name}: the rib at {p:?} is over a floor"
            );
        }
        for f in &d.marks.faces {
            let of = |i: &usize| *f == format!("f-{i}.{TOP}");
            assert!(!picked.iter().any(of), "{name}: {f} is picked already");
        }
    }
    seen
}

/// How much of the `picked` floors `r` leaves uncut, mm².
fn over_floors(part: &Prisms, picked: &[usize], stock: &Stock, r: &Generated) -> f64 {
    let left = after_cuts(&Columns::block(stock.min, stock.max, 0.4), r, "f6");
    let stands = (left.top.iter().enumerate()).filter(|(c, top)| {
        let [x, y] = left.at(*c);
        picked.iter().any(|&i| {
            let floor = part.0[i].top;
            let hidden = |q: &Prism| q.top > floor && q.distance(x, y) < 0.0;
            part.0[i].distance(x, y) < 0.0 && !part.0.iter().any(hidden) && **top > floor + 0.01
        })
    });
    0.16 * stands.count() as f64
}

/// Floors in the cells of a grid, with channels between them, cells that are
/// lower or missing, walls in others, and islands.
fn random(rng: &mut Rng) -> (Prisms, Vec<usize>, Stock) {
    let mut all = Vec::new();
    let mut picked = Vec::new();
    // Without a base there is nothing under the channels.
    if rng.chance(0.8) {
        all.push(Prism::block(
            [30.0, 24.0],
            60.0,
            48.0,
            0.0,
            1.0 + rng.at(0.0, 3.0),
        ));
    }
    let deg = if rng.chance(0.5) {
        0.0
    } else {
        rng.at(0.0, 45.0)
    };
    let (s, c) = libm::sincos(f64::to_radians(deg));
    let (nx, ny) = (1 + rng.pick(3), 1 + rng.pick(2));
    let (w, d) = (44.0 / nx as f64, 34.0 / ny as f64);
    for i in 0..nx * ny {
        let (x, y) = (
            w * ((i % nx) as f64 - 0.5 * (nx - 1) as f64),
            d * ((i / nx) as f64 - 0.5 * (ny - 1) as f64),
        );
        // A channel to the next one, or a little over it.
        let gap = if rng.chance(0.6) {
            rng.at(0.5, 9.0)
        } else {
            -0.5
        };
        let (low, wall) = (rng.chance(0.15), rng.chance(0.15));
        let top = if low {
            5.0
        } else if wall {
            12.0
        } else {
            8.0
        };
        if rng.chance(0.1) {
            continue;
        }
        if !wall && (!low || rng.chance(0.6)) {
            picked.push(all.len());
        }
        let at = [30.0 + x * c - y * s, 24.0 + x * s + y * c];
        all.push(Prism::block(at, w - gap, d - gap, deg, top));
    }
    for _ in 0..rng.pick(4) {
        let at = [rng.at(8.0, 52.0), rng.at(8.0, 40.0)];
        let (w, d) = (rng.at(1.0, 12.0), rng.at(1.0, 12.0));
        all.push(Prism::block(at, w, d, rng.at(0.0, 90.0), rng.at(8.5, 13.0)));
    }
    let more = rng.at(0.0, 8.0);
    let stock = Stock::new([-more, -more, 0.0], [60.0 + more, 48.0 + more, 14.0]);
    (Prisms(all), picked, stock)
}

fn random_floors(kind: &str, seed: u64, cases: usize) {
    let mut rng = Rng::new(seed);
    let (mut done, mut past, mut ribs, mut more) = (0, 0, 0, 0.0_f64);
    let mut worst = Seen::default();
    let most = std::env::var("FLUUT_CASES")
        .ok()
        .and_then(|n| n.parse().ok());
    for case in 0..most.unwrap_or(cases) {
        let (part, picked, stock) = random(&mut rng);
        let step = rng.at(2.0, 5.0);
        if picked.is_empty() {
            continue;
        }
        let t = tp(
            kind,
            "f6",
            &format!("{}{}", tops(&picked), passes(kind, step)),
        );
        let name = format!("{kind} {case} {picked:?} step {step}");
        let r = run(&part.geometry(), &t, stock);
        let seen = check(&name, &part, &picked, &stock, step, &r);
        assert!(told(&r, "cam.model.cut_into").is_none(), "{name}");
        if !cleared(&r) {
            // It may leave what it cannot cut at the load. A 2D pocket cuts
            // all that the tool reaches.
            let t = tp(
                "pocket_2d",
                "f6",
                &format!("{}{}", tops(&picked), passes("pocket_2d", step)),
            );
            let all = run(&part.geometry(), &t, stock);
            let left = |r: &Generated| over_floors(&part, &picked, &stock, r);
            let (now, before) = (left(&r), left(&all));
            println!("{name}: {now:.0} mm2 is left of the floors, {before:.0} by a 2D pocket");
            more = more.max(now - before);
        }
        done += 1;
        past += usize::from(seen.out > -R + 0.5);
        ribs += usize::from(told(&r, RIB).is_some());
        worst.out = worst.out.max(seen.out);
        worst.into = worst.into.max(seen.into);
        worst.met = worst.met.max(seen.met / step);
    }
    println!("{kind}: {done} cases, {past} past an open edge, {ribs} with a rib, {worst:?}");
    assert!(more < 80.0, "{more} mm2 more than a 2D pocket leaves");
    assert!(past > done / 4 && ribs > 0, "{past} and {ribs} of {done}");
}

#[test]
fn pocket_2d_on_random_floors() {
    random_floors("pocket_2d", 238, 40);
}

#[test]
fn optimised_load_2d_on_random_floors() {
    random_floors("optimised_load_2d", 2382, 24);
}

/// The path of a result, to compare two of them.
fn path(r: &Generated) -> String {
    format!("{:?}", r.result)
}

/// What stands of the stock `from` after `r` with the tool `t`.
fn after_cuts(from: &Columns, r: &Generated, t: &str) -> Columns {
    let shape = Shape::of(&tool(t));
    let mut left = from.clone();
    for s in r.result.segments().filter(|s| s.motion().is_some()) {
        for l in linearize(s, 1e-3) {
            left.sweep(&shape, l.start().unwrap().xyz, l.end().unwrap().xyz);
        }
    }
    left
}

/// The highest stock in the rectangle.
fn highest(left: &Columns, x: [f64; 2], y: [f64; 2]) -> f64 {
    (left.top.iter().enumerate())
        .filter(|(k, _)| {
            let [a, b] = left.at(*k);
            a > x[0] && a < x[1] && b > y[0] && b < y[1]
        })
        .fold(f64::NEG_INFINITY, |h, (_, t)| h.max(*t))
}

/// Whether the optimised load left nothing that it could not cut at its load.
fn cleared(r: &Generated) -> bool {
    !codes(r).iter().any(|c| c.ends_with(".incomplete"))
}

/// How far along `axis` the centre of the tool goes in the cuts.
fn span(r: &Generated, axis: usize) -> (f64, f64) {
    let at = |p: Point3| [p.x(), p.y()][axis];
    cuts(r)
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), s| {
            let (p, q) = (at(start(s)), at(end(s)));
            (a.min(p).min(q), b.max(p).max(q))
        })
}

/// A floor of 40 x 30 mm at Z 8 with a wall at its far side, a channel 10 mm
/// wide through it, which leaves a strip 2 mm wide beside the wall.
///
/// Prism 1 is the large floor, 2 the strip, 3 the wall, 0 the ground at Z 3.
fn strip() -> (Prisms, Stock) {
    let part = Prisms(vec![
        Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 3.0),
        Prism::block([20.0, 7.0], 40.0, 14.0, 0.0, 8.0),
        Prism::block([20.0, 25.5], 40.0, 3.0, 0.0, 8.0),
        Prism::block([20.0, 28.0], 40.0, 4.0, 0.0, 14.0),
    ]);
    (part, Stock::new([0.0; 3], [40.0, 30.0, 14.0]))
}

/// The case of the issue: with closed edges the strip between a channel and a
/// wall is too narrow for the tool. The channel itself leaves a rib, and
/// its floor can be picked.
#[test]
fn a_strip_beside_a_channel_is_cut() {
    let (part, stock) = strip();
    let g = part.geometry();
    for kind in KINDS {
        let t = |geometry: &str| {
            let picks = tops(&[1, 2]);
            tp(
                kind,
                "f6",
                &format!("{picks}{geometry}{}", passes(kind, 3.0)),
            )
        };
        let r = run(&g, &t(""), stock);
        check(kind, &part, &[1, 2], &stock, 3.0, &r);
        let d = told(&r, RIB).expect("a rib in the channel");
        assert_eq!(d.marks.faces, ["f-0.1"], "{kind}");
        let y = d.marks.places[0][1];
        assert!(y > 14.0 && y < 20.0, "{kind}: {}", d.message);
        let unreachable = format!("cam.{kind}.region.unreachable");
        assert!(told(&r, &unreachable).is_none(), "{kind}: {:?}", codes(&r));

        let closed = run(&g, &t(CLOSED), stock);
        assert!(told(&closed, &unreachable).is_some(), "{kind}");
        assert!(told(&closed, RIB).is_none(), "{kind}");
        let (_, far) = span(&closed, 1);
        assert!(far < 14.0 - R + 0.01, "{kind}: {far}");
    }
}

/// A channel between two parts of a floor that runs out into a large, deep
/// chamber: the rib in the channel ends over the chamber, and the chamber is
/// not offered for picking, as all of it would be cleared.
#[test]
fn a_large_neighbour_is_not_offered() {
    let part = Prisms(vec![
        Prism::block([40.0, 25.0], 80.0, 50.0, 0.0, 2.0),
        Prism::block([17.5, 70.0], 35.0, 40.0, 0.0, 8.0),
        Prism::block([40.0, 70.0], 10.0, 40.0, 0.0, 5.0),
        Prism::block([62.5, 70.0], 35.0, 40.0, 0.0, 8.0),
    ]);
    let stock = Stock::new([0.0; 3], [80.0, 90.0, 12.0]);
    let t = tp(
        "pocket_2d",
        "f6",
        &format!("{}{}", tops(&[1, 3]), passes("pocket_2d", 2.0)),
    );
    let r = run(&part.geometry(), &t, stock);
    let d = told(&r, RIB).expect("a rib in the channel");
    assert_eq!(d.marks.faces, [format!("f-2.{TOP}")], "{}", d.message);
}

/// Walls all round: the setting changes nothing, to the last digit.
#[test]
fn a_closed_pocket_stays_as_it_was() {
    let g = load(&step::pocket_block([0.0; 3]));
    let id = &g.bodies[0].id[2..];
    let stock = Stock::new([0.0; 3], [80.0, 60.0, 20.0]);
    for kind in KINDS.into_iter().chain(["horizontal"]) {
        let floor = floor_at(&g, 12.0);
        assert!(floor.contains(id));
        let t = |geometry: &str| {
            let picks = faces(std::slice::from_ref(&floor));
            tp(
                kind,
                "f6",
                &format!("{picks}{geometry}{}", passes(kind, 3.0)),
            )
        };
        let (open, closed) = (run(&g, &t(""), stock), run(&g, &t(CLOSED), stock));
        assert_eq!(path(&open), path(&closed), "{kind}");
        assert_eq!(codes(&open), codes(&closed), "{kind}");
    }
}

/// The id of the only level face of body 0 that faces up at the height `z`.
fn floor_at(g: &SetupGeometry, z: f64) -> String {
    let found = level_at(g, z);
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

fn level_at(g: &SetupGeometry, z: f64) -> Vec<String> {
    let fluut_cam::geometry::BodyGeom::Brep(b) = &g.bodies[0].geom else {
        panic!("no solid");
    };
    (b.pick_faces())
        .filter(|p| {
            let r = fluut_cam::geometry::face_z_range(b, p.faces[0], 0.01);
            (r.lo - z).abs() < 0.01 && (r.hi - z).abs() < 0.01
        })
        .map(|p| fluut_cam::geometry::face_id(&g.bodies[0].id, p.id))
        .collect()
}

/// A round channel that ends in a quarter of a ball, in the top of a block: the
/// floor alone leaves a rib over it, and with the faces of the channel it is
/// milled over at the height of the floor, and not below it.
#[test]
fn a_round_channel_is_milled_over_when_it_is_picked() {
    const DEEP: f64 = 8.0;
    let g = load(&step::grooved(DEEP, 0.0));
    let id = |f: u32| fluut_cam::geometry::face_id(&g.bodies[0].id, f);
    let (groove, ball, top) = (id(0), id(1), id(3));
    let stock = Stock::new([0.0; 3], [60.0, 40.0, 26.0]).model(0.0, 20.0);
    let block = Columns::block(stock.min, stock.max, 0.25);
    for kind in KINDS.into_iter().chain(["horizontal"]) {
        let t = |ids: &[&String], tool: &str| {
            let ids: Vec<String> = ids.iter().map(|i| (*i).clone()).collect();
            tp(kind, tool, &format!("{}{}", faces(&ids), passes(kind, 3.0)))
        };
        let whole = fluut_cam::stock::LayeredStock::planar(&stock.aabb());
        let alone = run_rest(&g, &t(&[&top], "f6"), stock, &whole);
        let d = told(&alone, RIB).unwrap_or_else(|| panic!("{kind}: {:?}", codes(&alone)));
        let mut named = d.marks.faces.clone();
        named.sort();
        assert!(
            named.contains(&groove) && named.len() <= 2,
            "{kind}: {named:?}"
        );
        let left = after_cuts(&block, &alone, "f6");
        // Past the edge no farther than the tool radius, and here not at all.
        assert!(highest(&left, [30.0, 60.0], [16.0, 24.0]) > 25.0, "{kind}");
        assert!(highest(&left, [0.3, 59.7], [0.3, 11.6]) < 20.01, "{kind}");
        assert!(highest(&left, [0.3, 11.6], [0.3, 39.7]) < 20.01, "{kind}");

        // With a rounded corner the optimised load leaves a post in the hole it
        // begins with, as it does between closed edges.
        let others = ["b6", "r6"]
            .into_iter()
            .filter(|_| kind != "optimised_load_2d");
        for tool in ["f6"].into_iter().chain(others) {
            let r = run_rest(&g, &t(&[&top, &groove, &ball], tool), stock, &whole);
            assert!(told(&r, RIB).is_none(), "{kind} {tool}");
            let lowest = cut_levels(&r).last().copied().unwrap();
            assert!((lowest - 20.0).abs() < 1e-9, "{kind} {tool}: {lowest}");
            let left = after_cuts(&block, &r, tool);
            // A ball tool leaves ridges between its passes.
            let ridge = if tool == "b6" { 0.5 } else { 0.01 };
            let high = highest(&left, [0.0, 60.0], [0.0, 40.0]);
            assert!(high < 20.0 + ridge, "{kind} {tool}: {high}");
        }
    }
}

/// The channel was cleared before: nothing is left that a message could name.
#[test]
fn a_channel_that_is_empty_has_no_rib() {
    let (part, stock) = strip();
    let g = part.geometry();
    let whole = fluut_cam::stock::LayeredStock::planar(&stock.aabb());
    let slot = tp(
        "pocket_2d",
        "f6",
        &format!("{}{}", tops(&[1, 2, 0]), passes("pocket_2d", 3.0)),
    );
    let empty = after(&whole, &run(&g, &slot, stock), "f6");
    for kind in KINDS.into_iter().chain(["horizontal"]) {
        let t = tp(
            kind,
            "f6",
            &format!("{}{}", tops(&[1, 2]), passes(kind, 3.0)),
        );
        assert!(
            told(&run_rest(&g, &t, stock, &whole), RIB).is_some(),
            "{kind}"
        );
        assert!(
            told(&run_rest(&g, &t, stock, &empty), RIB).is_none(),
            "{kind}"
        );
    }
}

/// Nothing stands above a floor at the top of the stock.
#[test]
fn a_floor_at_the_top_of_the_stock_has_no_rib() {
    let (part, _) = strip();
    let stock = Stock::new([0.0; 3], [40.0, 30.0, 8.0]);
    for kind in KINDS {
        let t = tp(
            kind,
            "f6",
            &format!("{}{}", tops(&[1, 2]), passes(kind, 3.0)),
        );
        let r = fluut_cam::calculate(&input_of(&part.geometry(), &t, &tool("f6"), stock, None));
        if let Ok(r) = r {
            assert!(told(&r, RIB).is_none(), "{kind}: {:?}", r.diagnostics);
        }
    }
}

/// What is wrong with the picks is said with the names of the faces.
#[test]
fn faces_that_cannot_be_milled_over_are_refused() {
    let (part, stock) = strip();
    let g = part.geometry();
    let side = |i: usize, z: f64| -> String {
        // An upright face of prism `i` on its side towards lower Y.
        let fluut_cam::geometry::BodyGeom::Brep(b) = &g.bodies[i].geom else {
            unreachable!()
        };
        let f = (0..b.faces.len() as u32).find(|f| {
            let bb = b.face_box(*f, 0.01);
            bb.max.y() - bb.min.y() < 1e-9 && bb.max.z() == z && bb.min.y() > 1.0
        });
        fluut_cam::geometry::face_id(&g.bodies[i].id, f.expect("a side"))
    };
    let floor = "f-1.1".to_owned();
    for kind in KINDS {
        let errors = |ids: &[String], more: &str| {
            let t = tp(
                kind,
                "f6",
                &format!("{}{more}{}", faces(ids), passes(kind, 3.0)),
            );
            let tool = tool("f6");
            let e = fluut_cam::calculate(&input_of(&g, &t, &tool, stock, None));
            e.expect_err("refused").diagnostics()
        };
        // The wall stands on the strip and reaches above it.
        let wall = side(3, 14.0);
        let e = errors(&["f-2.1".to_owned(), wall.clone()], "");
        assert_eq!(
            e[0].code, "param.geometry.drive_faces.above_floor",
            "{kind}"
        );
        assert!(
            e[0].message.contains(&wall) && e[0].message.contains("14.000"),
            "{kind}"
        );
        // The side of the strip does not touch the other floor.
        let other = side(2, 8.0);
        let e = errors(&[floor.clone(), other.clone()], "");
        assert_eq!(e[0].code, "param.geometry.drive_faces.apart", "{kind}");
        assert!(e[0].message.contains(&other), "{kind}");
        // Without a floor, and with closed edges, no such face has a place.
        for (ids, more) in [
            (vec![other.clone()], ""),
            (vec!["f-2.1".to_owned(), other.clone()], CLOSED),
        ] {
            let e = errors(&ids, more);
            assert_eq!(e[0].code, "param.geometry.drive_faces.kind", "{kind}");
        }
        // Beside its own floor it adds nothing.
        let ids = ["f-2.1".to_owned(), other.clone()];
        let t = |ids: &[String]| tp(kind, "f6", &format!("{}{}", faces(ids), passes(kind, 3.0)));
        let (one, two) = (run(&g, &t(&ids[..1]), stock), run(&g, &t(&ids), stock));
        assert_eq!(path(&one), path(&two), "{kind}");
    }
}

/// Nothing at all is beside the part: a floor narrower than the tool is cut.
#[test]
fn the_outside_of_the_part_is_an_open_edge() {
    let part = Prisms(vec![
        Prism::block([20.0, 10.0], 40.0, 4.0, 0.0, 8.0),
        Prism::block([2.0, 10.0], 4.0, 4.0, 0.0, 12.0),
    ]);
    let stock = Stock::new([-10.0, -5.0, 0.0], [50.0, 25.0, 12.0]);
    for kind in KINDS {
        let t = tp(kind, "f6", &format!("{}{}", tops(&[0]), passes(kind, 3.0)));
        let r = run(&part.geometry(), &t, stock);
        check(kind, &part, &[0], &stock, 3.0, &r);
        let left = after_cuts(&Columns::block(stock.min, stock.max, 0.25), &r, "f6");
        assert!(highest(&left, [4.2, 40.0], [8.0, 12.0]) < 8.01, "{kind}");
    }
}

/// The walls of a boss begin a little above the floor, as they do in files
/// with coarse edges. The section just above the floor does not show it.
#[test]
fn a_gap_under_a_wall_is_no_way_through_it() {
    use step::{Profile, Writer};
    for gap in [0.004, 0.03, 0.08] {
        let outer = Profile::rect(0.0, 0.0, 40.0, 30.0);
        let boss = Profile::rect(26.0, 10.0, 34.0, 20.0);
        let mut w = Writer::new([0.0; 3]);
        w.walls(&outer, 0.0, 10.0, true);
        w.cap(&outer, &[], 0.0, false);
        w.cap(&outer, std::slice::from_ref(&boss), 10.0, true);
        w.walls(&boss, 10.0 + gap, 16.0, true);
        w.cap(&boss, &[], 16.0, true);
        let g = load(&w.finish("gap"));
        let part = Prisms(vec![
            Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 10.0),
            Prism::block([30.0, 15.0], 8.0, 10.0, 0.0, 16.0),
        ]);
        let stock = Stock::new([-4.0, -4.0, 0.0], [44.0, 34.0, 16.0]);
        for kind in KINDS {
            let t = tp(
                kind,
                "f6",
                &format!("{}{}", faces(&[floor_at(&g, 10.0)]), passes(kind, 3.0)),
            );
            let r = run(&g, &t, stock);
            check(&format!("{kind}, gap {gap}"), &part, &[0], &stock, 3.0, &r);
        }
    }
}

/// A wall that hangs over the floor keeps the tool off, and so does a bridge
/// that is high above it.
#[test]
fn what_hangs_over_the_floor_is_a_wall() {
    let floor = Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 8.0);
    let bar = Prism::block([30.0, 15.0], 6.0, 40.0, 20.0, 3.0);
    let up = |p: &Prism| -> SetupBody {
        let g = SetupGeometry {
            bodies: vec![p.body("b-1")],
        };
        let by = fluut_geom::Affine::translation(fluut_geom::Vec3::new(0.0, 0.0, 12.0));
        SetupGeometry::transformed(&g.bodies, &by)
            .unwrap()
            .bodies
            .remove(0)
    };
    let g = SetupGeometry {
        bodies: vec![floor.body("b-0"), up(&bar)],
    };
    let part = Prisms(vec![floor, Prism { top: 15.0, ..bar }]);
    let stock = Stock::new([0.0; 3], [40.0, 30.0, 16.0]);
    for kind in KINDS {
        let t = tp(kind, "f6", &format!("{}{}", tops(&[0]), passes(kind, 3.0)));
        check(kind, &part, &[0], &stock, 3.0, &run(&g, &t, stock));
    }
}

/// A floor that is cut deeper than it lies: its edge is open where the ground
/// beside it is below the bottom, and a wall where the part is higher, also
/// beside a level face that is not picked.
#[test]
fn a_floor_cut_below_itself_keeps_its_neighbours() {
    let part = Prisms(vec![
        // Picked, at Z 8 and cut to Z 6; a strip at its side is 4 mm wide.
        Prism::block([20.0, 10.0], 40.0, 4.0, 0.0, 8.0),
        // At the same height and not picked.
        Prism::block([20.0, 20.0], 40.0, 16.0, 0.0, 8.0),
        Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 2.0),
    ]);
    let stock = Stock::new([0.0; 3], [40.0, 30.0, 11.0]);
    // What is to stay is a part of its own.
    let stays = Prisms(vec![part.0[1].clone(), part.0[2].clone()]);
    for kind in KINDS {
        let t = tp(
            kind,
            "f6",
            &format!(
                "{}[heights]\nbottom = {{ ref = \"selection\", offset = -2 }}\n{}",
                tops(&[0]),
                passes(kind, 3.0)
            ),
        );
        let r = run(&part.geometry(), &t, stock);
        let (deep, at) = stays.deepest(&r, R, 0.0);
        assert!(deep < 0.03, "{kind}: {deep} at {at:?}");
        let left = after_cuts(&Columns::block(stock.min, stock.max, 0.25), &r, "f6");
        assert!(cleared(&r) || kind != "pocket_2d");
        assert!(
            !cleared(&r) || highest(&left, [0.3, 39.7], [8.1, 11.9]) < 6.01,
            "{kind}"
        );
        // The tool is wider than the strip by 2 mm, and goes that far past it.
        assert!(highest(&left, [0.3, 39.7], [0.0, 5.7]) > 10.9, "{kind}");
    }
}

/// With an allowance on the wall the last pass goes along the wall only, and
/// without a pass along the wall the open edges are still cut clean.
#[test]
fn the_pass_along_the_wall_is_for_walls() {
    let part = Prisms(vec![
        Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 8.0),
        Prism::block([20.0, 28.0], 40.0, 4.0, 0.0, 14.0),
    ]);
    let g = part.geometry();
    let stock = Stock::new([0.0; 3], [40.0, 30.0, 14.0]);
    let block = Columns::block(stock.min, stock.max, 0.25);
    let wall = 26.0 - R;
    let cut = |more: &str| {
        let t = format!("{}[passes]\nstep_down = 6.0\n{more}", tops(&[0]));
        run(&g, &tp("pocket_2d", "f6", &t), stock)
    };
    let along = |r: &Generated| -> (f64, f64) {
        let on = |s: &&&fluut_path::Segment| {
            (start(s).y() - wall).abs() < 0.03 && (end(s).y() - wall).abs() < 0.03
        };
        let c = cuts(r);
        let last = c
            .iter()
            .rev()
            .take_while(|s| on(s))
            .map(|s| s.length())
            .sum();
        (last, c.iter().filter(on).map(|s| s.length()).sum())
    };
    let r = cut("wall_allowance = 0.5\n");
    check("allowance", &part, &[0], &stock, 6.0, &r);
    let (last, all) = along(&r);
    assert!(last > 30.0 && (last - all).abs() < 1e-9, "{last} of {all}");
    let r = cut("wall_allowance = 0.5\nwall_pass = \"none\"\n");
    assert_eq!(along(&r).1, 0.0);
    let left = after_cuts(&block, &r, "f6");
    assert!(highest(&left, [0.2, 39.8], [0.2, 25.3]) < 8.01);
    let r = cut("wall_pass = \"none\"\npattern = \"raster\"\npass_angle_deg = 90.0\n");
    let left = after_cuts(&block, &r, "f6");
    assert!(highest(&left, [0.2, 39.8], [0.2, 20.0]) < 8.01);
}

/// Stock to leave is left on walls and not along open edges.
#[test]
fn stock_to_leave_stays_on_walls_only() {
    let (part, stock) = strip();
    let g = part.geometry();
    for kind in KINDS {
        let more = "stock_to_leave = 0.4\nstock_to_leave_axial = 0.0\n";
        let t = format!("{}{}{more}", tops(&[1, 2]), passes(kind, 3.0));
        let r = run(&g, &tp(kind, "f6", &t), stock);
        let block = Columns::block(stock.min, stock.max, 0.2);
        let left = after_cuts(&block, &r, "f6");
        assert!(highest(&left, [0.2, 39.8], [0.2, 13.9]) < 8.01, "{kind}");
        // The strip is as wide as the tool: too narrow for the load.
        assert_eq!(cleared(&r), kind == "pocket_2d");
        assert!(
            !cleared(&r) || highest(&left, [0.2, 39.8], [24.1, 25.5]) < 8.01,
            "{kind}"
        );
        assert!(highest(&left, [0.2, 39.8], [25.7, 25.95]) > 13.0, "{kind}");
    }
}

/// Of two tools the second finds what the first leaves beside an island, also
/// past an open edge, and the message about what is left knows the open edges.
#[test]
fn several_tools_share_an_open_pocket() {
    use fluut_cam::strategy::{Reach, pocket_left};
    let part = Prisms(vec![
        Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 8.0),
        // 4 mm from the edge: too near for the first tool.
        Prism::block([20.0, 9.0], 20.0, 10.0, 0.0, 14.0),
        Prism::block([20.0, 28.0], 40.0, 4.0, 0.0, 14.0),
    ]);
    let g = part.geometry();
    let stock = Stock::new([-6.0, -6.0, 0.0], [46.0, 30.0, 14.0]);
    let whole = fluut_cam::stock::LayeredStock::planar(&stock.aabb());
    for kind in KINDS {
        let big = tp(kind, "f20", &format!("{}{}", tops(&[0]), passes(kind, 3.0)));
        let a = run_rest(&g, &big, stock, &whole);
        let between = after(&whole, &a, "f20");
        let picks = tops(&[0]);
        let t = format!("{picks}rest_from = \"previous\"\n{}", passes(kind, 3.0));
        let small = tp(kind, "f3", &t);
        let b = run_rest(&g, &small, stock, &between);
        let block = Columns::block(stock.min, stock.max, 0.25);
        let left = after_cuts(&after_cuts(&block, &a, "f20"), &b, "f3");
        for c in 0..left.top.len() {
            let [x, y] = left.at(c);
            let corner = |x0: f64| (x - x0).abs() < 1.0 && y > 25.0;
            let free = x > 0.1 && x < 39.9 && y > 0.1 && y < 25.9;
            if free && part.0[1].distance(x, y) > 0.1 && !corner(0.0) && !corner(40.0) {
                assert!(left.top[c] < 8.01, "{kind}: {} at {x}, {y}", left.top[c]);
            }
        }
        assert!(part.deepest(&b, 1.5, 0.0).0 < 0.02, "{kind}");
        // The second tool cuts rests and not all again.
        let length = |r: &Generated| cuts(r).iter().map(|s| s.length()).sum::<f64>();
        let all = run(
            &g,
            &tp(kind, "f3", &format!("{picks}{}", passes(kind, 3.0))),
            stock,
        );
        assert!(length(&b) < 0.7 * length(&all), "{kind}");
    }
    // Nothing is left: the corners by the wall are open to the side.
    let t = tp(
        "pocket_2d",
        "f3",
        &format!("{}{}", tops(&[0]), passes("pocket_2d", 3.0)),
    );
    let f3 = tool("f3");
    let input = input_of(&g, &t, &f3, stock, None);
    let of = |r: &[f64]| -> Vec<Reach> {
        r.iter()
            .map(|r| Reach {
                radius: *r,
                leave: 0.0,
            })
            .collect()
    };
    assert_eq!(pocket_left(&input, &of(&[10.0, 1.5])), []);
}

/// Picked curves are walls, whatever the part does beside them.
#[test]
fn picked_curves_stay_closed() {
    // The edge round the top face: everything beside it is lower.
    let part = Prisms(vec![Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 8.0)]);
    let mut g = part.geometry();
    let ring = [
        [10.0, 8.0],
        [30.0, 8.0],
        [30.0, 30.0],
        [10.0, 30.0],
        [10.0, 8.0],
    ];
    let ring: Vec<[f64; 3]> = ring.iter().map(|p| [p[0], p[1], 8.0]).collect();
    g.bodies.extend(wire(&ring).bodies);
    let stock = Stock::new([-5.0, -5.0, 0.0], [45.0, 35.0, 12.0]);
    for kind in KINDS {
        let t = |more: &str| {
            let picks = "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n";
            tp(kind, "f6", &format!("{picks}{more}{}", passes(kind, 3.0)))
        };
        let (open, closed) = (run(&g, &t(""), stock), run(&g, &t(CLOSED), stock));
        assert_eq!(path(&open), path(&closed), "{kind}");
        let (lo, hi) = span(&open, 1);
        assert!(
            lo > 8.0 + R - 0.01 && hi < 30.0 - R + 0.01,
            "{kind}: {lo} {hi}"
        );
    }
}

/// A curve beside a floor: the curve is a wall where no floor is, and the other
/// edges of the floor are open.
#[test]
fn a_curve_beside_a_floor_is_a_wall() {
    let part = Prisms(vec![
        Prism::block([20.0, 15.0], 40.0, 4.0, 0.0, 8.0),
        Prism::block([20.0, 15.0], 40.0, 30.0, 0.0, 2.0),
    ]);
    let mut g = part.geometry();
    // From the far edge of the floor over the lower ground.
    let ring = [
        [5.0, 17.0],
        [35.0, 17.0],
        [35.0, 28.0],
        [5.0, 28.0],
        [5.0, 17.0],
    ];
    let ring: Vec<[f64; 3]> = ring.iter().map(|p| [p[0], p[1], 8.0]).collect();
    g.bodies.extend(wire(&ring).bodies);
    let stock = Stock::new([0.0; 3], [40.0, 30.0, 12.0]);
    for kind in KINDS {
        let picks = "[geometry]\ndrive_faces = [{ face = \"f-0.1\" }]\ndrive_curves = [{ body = \"b-w\" }]\n";
        let t = tp(kind, "f6", &format!("{picks}{}", passes(kind, 4.0)));
        let r = run(&g, &t, stock);
        let (_, hi) = span(&r, 1);
        assert!(hi < 28.0 - R + 0.01, "{kind}: {hi}");
        let left = after_cuts(&Columns::block(stock.min, stock.max, 0.25), &r, "f6");
        // The ends of the floor are too narrow for the load.
        assert!(cleared(&r) || kind != "pocket_2d");
        let ends = if cleared(&r) { 0.2 } else { 9.0 };
        let floor = highest(&left, [ends, 40.0 - ends], [13.1, 16.9]);
        assert!(floor < 8.01, "{kind}: {floor}");
        assert!(highest(&left, [6.5, 33.5], [17.1, 26.5]) < 8.01, "{kind}");
        // Outside the curves no more than the floor asks for.
        assert!(highest(&left, [10.0, 30.0], [28.1, 30.0]) > 11.9, "{kind}");
    }
}

/// The load is held past an open edge, where stock stands too.
#[test]
fn the_load_is_held_past_an_open_edge() {
    let (part, stock) = strip();
    let kind = "optimised_load_2d";
    let t = format!("{}{}", tops(&[1, 2]), passes(kind, 3.0));
    let r = run(&part.geometry(), &tp(kind, "f6", &t), stock);
    let mut left = Columns::block(stock.min, stock.max, 0.25);
    let all = engaged(&r, &Shape::of(&tool("f6")), &mut left);
    // A quarter of the tool is 60 degrees of its rim. A sharp corner has more
    // for a moment, and the hole where the tool goes down is no cut at the load.
    // It is a circle with the radius of the tool, or a place to plunge.
    let holes: Vec<Point3> = (r.result.segments())
        .filter(|s| s.motion().is_some() && end(s).z() < start(s).z() - 1e-6)
        .map(end)
        .collect();
    let (mut len, mut worst) = (0.0, 0.0);
    for (deg, tip, d) in &all {
        let far = |h: &Point3| libm::hypot(tip[0] - h.x(), tip[1] - h.y()) > 2.0 * R + 0.2;
        let far = holes.iter().all(far);
        len = if *deg > 85.0 && far { len + d } else { 0.0 };
        worst = f64::max(worst, len);
    }
    assert!(worst < 0.7, "{worst} mm with more than the load");
    assert!(all.iter().map(|a| a.2).sum::<f64>() > 100.0);
}

/// The same part turned on its side and back again by its Setup.
#[test]
fn a_turned_part_is_cut_alike() {
    let (part, stock) = strip();
    let turn =
        glam::DQuat::from_axis_angle(glam::DVec3::new(0.6, 0.64, 0.48), f64::to_radians(37.0));
    let by = fluut_geom::Vec3::new(7.0, -3.0, 5.0);
    let there = fluut_geom::Rigid::from_rotation_translation(turn, by);
    let moved = |bodies: &[SetupBody], r: &fluut_geom::Rigid| {
        SetupGeometry::transformed(bodies, &fluut_geom::Affine::from_rigid(r)).unwrap()
    };
    let back = moved(&part.geometry().bodies, &there);
    let back = moved(&back.bodies, &there.inverse());
    for kind in KINDS.into_iter().chain(["horizontal"]) {
        let t = tp(
            kind,
            "f6",
            &format!("{}{}", tops(&[1, 2]), passes(kind, 3.0)),
        );
        let r = run(&back, &t, stock);
        if kind == "horizontal" {
            let (_, far) = span(&r, 1);
            assert!(part.deepest(&r, R, 0.0).0 < 0.02 && far > 22.9, "{far}");
        } else {
            check(kind, &part, &[1, 2], &stock, 3.0, &r);
        }
        assert!(told(&r, "cam.geometry.edges_closed").is_none(), "{kind}");
        // Twice the same.
        assert_eq!(path(&r), path(&run(&back, &t, stock)), "{kind}");
    }
}

/// Horizontal goes past the edges of a flat in the same way, and leaves the
/// rest to the other toolpaths.
#[test]
fn horizontal_cuts_flats_clean_past_open_edges() {
    let mut rng = Rng::new(2383);
    let (mut past, mut done) = (0, 0);
    for case in 0..30 {
        let (part, picked, stock) = random(&mut rng);
        // One height, as nothing is above a flat when this type cuts it.
        let picked: Vec<usize> = (picked.into_iter())
            .filter(|i| part.0[*i].top == 8.0)
            .collect();
        if picked.is_empty() {
            continue;
        }
        let t = tp(
            "horizontal",
            "f6",
            &format!("{}{}", tops(&picked), passes("horizontal", 0.0)),
        );
        let name = format!("horizontal {case} {picked:?}");
        let r = run(&part.geometry(), &t, stock);
        let seen = check(&name, &part, &picked, &stock, 20.0, &r);
        done += 1;
        past += usize::from(seen.out > -R + 0.5);
    }
    println!("horizontal: {done} cases, {past} past an open edge");
    assert!(past > done / 4);
}
