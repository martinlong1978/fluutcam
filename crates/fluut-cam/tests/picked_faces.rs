// SPDX-License-Identifier: MIT OR Apache-2.0

//! 3-D roughing over picked faces (#241): the stock over the faces goes, from
//! Top down, and nothing beside them but what the tool has to take to reach
//! them.
//!
//! The parts are upright prisms, so that where the tool may be at a height is
//! a distance to polygons, and what is over a face is inside one. The measure is
//! a grid of points over the stock and knows nothing of the program but the
//! path.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{SetupBody, SetupGeometry};
use fluut_geom::Point3;
use fluut_path::{Motion, linearize};
use support::audit::{Columns, Shape};
use support::cam::*;
use support::parts::Rng;
use support::prisms::{Prism, Prisms};
use support::step;

const KINDS: [&str; 2] = ["pocket_3d", "optimised_load_3d"];
const R: f64 = 3.0;
/// The top face of each prism.
const TOP: usize = 1;

fn picks(of: &[usize]) -> String {
    let one = |i: &usize| format!("{{ face = \"f-{i}.{TOP}\" }}");
    let all: Vec<String> = of.iter().map(one).collect();
    format!("[geometry]\ndrive_faces = [{}]\n", all.join(", "))
}

fn passes(kind: &str, step: f64) -> String {
    let load = if kind == "pocket_3d" {
        ""
    } else {
        "optimal_load = 1.5\n"
    };
    format!("[passes]\nstep_down = {step}\n{load}")
}

/// Points `H` apart, to say where the tool may go and what it reaches.
struct Grid {
    lo: [f64; 2],
    n: [usize; 2],
    /// How far each point is out of the picked faces, less than 0 over them.
    out: Vec<f64>,
}

const H: f64 = 0.5;

impl Grid {
    fn new(stock: &Stock, part: &Prisms, picked: &[usize]) -> Grid {
        let lo = [0, 1].map(|k| stock.min[k] - 2.0 * R + 0.013);
        let n = [0, 1].map(|k| ((stock.max[k] + 2.0 * R - lo[k]) / H) as usize + 1);
        let mut g = Grid {
            lo,
            n,
            out: Vec::new(),
        };
        let over: Vec<bool> = (0..n[0] * n[1])
            .map(|k| {
                let p = g.at(k);
                picked
                    .iter()
                    .any(|&i| part.0[i].distance(p[0], p[1]) <= 0.0)
            })
            .collect();
        // The nearest point of the other kind, half a step off the edge.
        let edge: Vec<usize> = (0..over.len())
            .filter(|&k| {
                let (i, j) = (k % n[0], k / n[0]);
                let mut beside = vec![];
                beside.extend((i > 0).then(|| k - 1));
                beside.extend((i + 1 < n[0]).then_some(k + 1));
                beside.extend((j > 0).then(|| k - n[0]));
                beside.extend((j + 1 < n[1]).then_some(k + n[0]));
                beside.into_iter().any(|b| over[b] != over[k])
            })
            .collect();
        g.out = (0..over.len())
            .map(|k| {
                let p = g.at(k);
                let far = (edge.iter().filter(|&&e| over[e] != over[k]))
                    .map(|&e| dist(p, g.at(e)))
                    .fold(f64::INFINITY, f64::min);
                if over[k] {
                    0.5 * H - far
                } else {
                    far - 0.5 * H
                }
            })
            .collect();
        g
    }

    fn at(&self, k: usize) -> [f64; 2] {
        [k % self.n[0], k / self.n[0]]
            .into_iter()
            .zip(self.lo)
            .map(|(i, lo)| lo + i as f64 * H)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    }

    /// The points within `r` of `p`.
    fn near(&self, p: [f64; 2], r: f64) -> impl Iterator<Item = usize> + '_ {
        let span = [0, 1].map(|k| {
            let a = ((p[k] - r - self.lo[k]) / H).ceil().max(0.0) as usize;
            let b = ((p[k] + r - self.lo[k]) / H).floor().max(-1.0) + 1.0;
            a..(b as usize).min(self.n[k])
        });
        let [x, y] = span;
        y.flat_map(move |j| x.clone().map(move |i| j * self.n[0] + i))
            .filter(move |&k| dist(self.at(k), p) <= r)
    }

    /// For each point over the faces, how far out of them the tool centre has
    /// to go to cut there at the height `z`; `None` where it cannot. The
    /// tool keeps `clear` more than its radius off the walls and reaches
    /// `short` less far than its radius.
    fn needed(&self, part: &Prisms, z: f64, clear: f64, short: f64) -> Vec<Option<f64>> {
        let mut best = vec![None::<f64>; self.out.len()];
        for k in 0..self.out.len() {
            let p = self.at(k);
            let blocked =
                (part.0.iter()).any(|b| b.top > z + 1e-3 && b.distance(p[0], p[1]) < R + clear);
            if blocked || self.out[k] > R {
                continue;
            }
            for q in self.near(p, R - short) {
                if self.out[q] < 0.0 {
                    best[q] = Some(best[q].map_or(self.out[k], |b| b.min(self.out[k])));
                }
            }
        }
        best
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

/// The heights a toolpath from `top` to `bottom` is cut at.
fn heights(top: f64, bottom: f64, step: f64, flats: &[f64]) -> Vec<f64> {
    let n = ((top - bottom) / step - 1e-9).ceil();
    let mut out: Vec<f64> = (1..=n as usize)
        .map(|k| top + (bottom - top) * k as f64 / n)
        .collect();
    out.extend(flats.iter().filter(|z| **z > bottom && **z < top));
    out.sort_by(|a, b| b.total_cmp(a));
    out
}

/// Checks the whole path of `res` over the `picked` faces of `part`, and says
/// how far the tool centre went out of them.
fn check(
    name: &str,
    part: &Prisms,
    picked: &[usize],
    stock: &Stock,
    step: f64,
    res: &Generated,
) -> f64 {
    let (deep, at) = part.deepest(res, R, 0.0);
    assert!(deep < 0.02, "{name}: {deep} mm into the part at {at:?}");
    let flats: Vec<f64> = picked.iter().map(|&i| part.0[i].top).collect();
    let bottom = flats.iter().copied().fold(f64::INFINITY, f64::min);
    let zs = heights(stock.max[2], bottom, step, &flats);
    let grid = Grid::new(stock, part, picked);
    // How far out the tool has to go for each place, at any height: a level
    // cuts what a lower one goes through.
    let mut out: Vec<Option<f64>> = vec![None; grid.out.len()];
    let mut need: Vec<(f64, Vec<Option<f64>>)> = Vec::new();
    for &z in zs.iter().rev() {
        for (o, n) in out.iter_mut().zip(grid.needed(part, z, 0.0, 0.0)) {
            // Where no centre of the grid fits, one between them may.
            let n = n.unwrap_or(R);
            *o = Some(o.map_or(n, |o: f64| o.max(n)));
        }
        need.push((z, out.clone()));
    }
    let shape = Shape::of(&tool("f6"));
    let mut left = Columns::block(stock.min, stock.max, 0.4);
    let mut farthest = f64::NEG_INFINITY;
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
                farthest = farthest.max(own);
                // Over the faces with all of the tool, or not farther out than
                // some place in its reach asks for. The steps outwards are a
                // quarter of the radius.
                let by = own - 0.25 * R - 1.5 * H;
                assert!(
                    by <= -R
                        || grid
                            .near(p, R + H)
                            .any(|q| need[q].is_some_and(|n| n >= by)),
                    "{name}: the centre is {own} mm out of the faces at {p:?}, Z {z}, for nothing"
                );
            }
        }
    }
    // What the tool can reach over the faces is gone. The optimised load may
    // leave some, and then says so.
    if codes(res).iter().any(|c| c.ends_with(".incomplete")) {
        return farthest;
    }
    let mut lowest = vec![f64::INFINITY; grid.out.len()];
    for &z in zs.iter().rev() {
        for (l, n) in lowest.iter_mut().zip(grid.needed(part, z, 0.1, 0.3)) {
            if n.is_some() {
                *l = l.min(z);
            }
        }
    }
    for (k, low) in lowest.iter().enumerate() {
        // The columns are not where the points are.
        let over = |c: usize| {
            let p = left.at(c);
            (picked.iter()).any(|&i| part.0[i].distance(p[0], p[1]) < -0.05)
        };
        if let Some(c) = left.nearest(grid.at(k))
            && over(c)
            && grid.near(left.at(c), 0.75 * H).all(|q| lowest[q] <= *low)
        {
            let top = left.top[c];
            assert!(
                top <= low + 1e-6,
                "{name}: Z {top} is left at {:?}, over a picked face, where the tool can go down \
                 to Z {low}",
                left.at(c)
            );
        }
    }
    farthest
}

/// A plate with blocks of several heights on it, some against each other.
fn random(rng: &mut Rng) -> (Prisms, Stock) {
    let base = Prism::block([30.0, 24.0], 60.0, 48.0, 0.0, 3.0 + rng.at(0.0, 2.0));
    let mut all = vec![base];
    for _ in 0..2 + rng.pick(4) {
        let c = [rng.at(4.0, 56.0), rng.at(4.0, 44.0)];
        let (w, d) = (rng.at(4.0, 30.0), rng.at(4.0, 24.0));
        let deg = if rng.chance(0.5) {
            0.0
        } else {
            rng.at(0.0, 90.0)
        };
        all.push(Prism::block(c, w, d, deg, rng.at(6.0, 15.0)));
    }
    let more = rng.at(0.0, 8.0);
    let stock = Stock::new([-more, -more, 0.0], [60.0 + more, 48.0 + more, 17.0]);
    (Prisms(all), stock)
}

fn random_parts(kind: &str, seed: u64, cases: usize) {
    let mut rng = Rng::new(seed);
    let (mut inside, mut beyond) = (0, 0);
    for case in 0..cases {
        let (part, stock) = random(&mut rng);
        let mut picked: Vec<usize> = (0..part.0.len()).filter(|_| rng.chance(0.4)).collect();
        if picked.is_empty() {
            picked.push(rng.pick(part.0.len()));
        }
        let step = rng.at(2.0, 5.0);
        let t = tp(
            kind,
            "f6",
            &format!("{}{}", picks(&picked), passes(kind, step)),
        );
        let name = format!("{kind} {case} {picked:?} step {step}");
        let r = run(&part.geometry(), &t, stock);
        let far = check(&name, &part, &picked, &stock, step, &r);
        if far > 0.5 {
            beyond += 1;
        } else {
            inside += 1;
        }
    }
    println!("{kind}: {inside} inside the faces, {beyond} beyond them");
    assert!(inside > cases / 10 && beyond > cases / 10);
}

#[test]
fn pocket_3d_over_random_faces() {
    random_parts("pocket_3d", 241, 30);
}

#[test]
fn optimised_load_3d_over_random_faces() {
    random_parts("optimised_load_3d", 242, 16);
}

fn cut_length(r: &Generated) -> f64 {
    cuts(r).iter().map(|s| s.length()).sum()
}

/// Two floors with walls round each and between them, 6 mm deep.
fn two_rooms() -> (SetupGeometry, Prisms, Stock) {
    let wall = |c: [f64; 2], w: f64, d: f64| Prism::block(c, w, d, 0.0, 10.0);
    let part = Prisms(vec![
        Prism::block([16.0, 15.0], 32.0, 30.0, 0.0, 4.0),
        Prism::block([48.0, 15.0], 32.0, 30.0, 0.0, 2.0),
        wall([32.0, 1.5], 64.0, 3.0),
        wall([32.0, 28.5], 64.0, 3.0),
        wall([1.5, 15.0], 3.0, 30.0),
        wall([32.0, 15.0], 4.0, 30.0),
        wall([62.5, 15.0], 3.0, 30.0),
    ]);
    let stock = Stock::new([0.0, 0.0, 0.0], [64.0, 30.0, 12.0]).model(0.0, 10.0);
    (part.geometry(), part, stock)
}

/// The levels go down to the lowest picked face, unless Bottom says
/// otherwise, and a face that is not picked asks for no level.
#[test]
fn the_levels_end_at_the_lowest_picked_face() {
    let (g, _, stock) = two_rooms();
    for kind in KINDS {
        let levels = |of: &[usize], heights: &str| {
            let t = tp(
                kind,
                "f6",
                &format!("{}{heights}{}", picks(of), passes(kind, 4.0)),
            );
            cut_levels(&run(&g, &t, stock))
        };
        assert_eq!(levels(&[0], ""), vec![8.0, 4.0], "{kind}");
        assert_eq!(levels(&[1], "").last(), Some(&2.0), "{kind}");
        assert_eq!(levels(&[0, 1], "").last(), Some(&2.0), "{kind}");
        let typed = "[heights]\nbottom = { ref = \"model_top\", offset = -2 }\n";
        assert_eq!(levels(&[1], typed), vec![8.0], "{kind}");
    }
}

/// Only the picked room is cut.
#[test]
fn the_room_beside_the_picked_one_is_left() {
    let (g, part, stock) = two_rooms();
    for kind in KINDS {
        let t = tp(kind, "f6", &format!("{}{}", picks(&[0]), passes(kind, 4.0)));
        let r = run(&g, &t, stock);
        // The walls stand on the floor, and the stock over their tops counts as
        // over the face.
        check(kind, &part, &[0], &stock, 4.0, &r);
        for s in cuts(&r) {
            assert!(end(s).x() < 32.0 - R + 0.05, "{kind}: {:?}", end(s));
        }
    }
}

/// A whole body among the picks, or no pick, is no limit.
#[test]
fn a_whole_body_is_no_limit() {
    let (g, _, stock) = two_rooms();
    for kind in KINDS {
        let bodies = "[geometry]\ndrive_faces = [{ body = \"b-0\" }, { face = \"f-1.1\" }]\n";
        let all = |geometry: &str| {
            let t = tp(kind, "f6", &format!("{geometry}{}", passes(kind, 4.0)));
            run(&g, &t, stock)
        };
        let (none, body) = (all(""), all(bodies));
        assert_eq!(cut_levels(&none), cut_levels(&body), "{kind}");
        assert!(
            (cut_length(&none) - cut_length(&body)).abs() < 1e-6,
            "{kind}"
        );
    }
}

/// Faces that nothing is over add no area, and alone they are an error, not
/// the whole stock.
#[test]
fn faces_without_an_area_from_above() {
    let (g, _, stock) = two_rooms();
    for kind in KINDS {
        let with = |faces: &str| {
            let geometry = format!("[geometry]\ndrive_faces = [{faces}]\n");
            tp(kind, "f6", &format!("{geometry}{}", passes(kind, 4.0)))
        };
        // The walls of a prism are its faces from 2 on, face 0 looks down.
        let (wall, under) = ("{ face = \"f-0.2\" }", "{ face = \"f-0.0\" }");
        for faces in [wall, under, &format!("{wall}, {under}")] {
            let e = run_err(&g, &with(faces), stock);
            let code = "param.geometry.drive_faces.not_from_above";
            assert_eq!(e, vec![code.to_owned()], "{kind} {faces}");
        }
        let floor = "{ face = \"f-0.1\" }";
        let alone = run(&g, &with(floor), stock);
        let both = run(&g, &with(&format!("{floor}, {wall}")), stock);
        let reach = |r: &Generated| {
            let x = cuts(r).iter().map(|s| end(s).x()).fold(0.0, f64::max);
            (x * 1e3).round()
        };
        assert_eq!(reach(&alone), reach(&both), "{kind}");
    }
}

/// A boundary limits it further, and the warning about what is left speaks of
/// the picked area only.
#[test]
fn a_boundary_and_the_message_about_what_is_left() {
    let (mut g, _, stock) = two_rooms();
    // A slot of 4 mm beside the second room, too narrow for the tool.
    let extra = Prisms(vec![Prism::block([55.0, 15.0], 2.0, 30.0, 0.0, 10.0)]).geometry();
    g.bodies.extend(extra.bodies.into_iter().map(|b| SetupBody {
        id: "b-7".into(),
        ..b
    }));
    let square = wire(&[
        [8.0, 8.0, 0.0],
        [20.0, 8.0, 0.0],
        [20.0, 20.0, 0.0],
        [8.0, 20.0, 0.0],
        [8.0, 8.0, 0.0],
    ]);
    g.bodies.extend(square.bodies);
    for kind in KINDS {
        let code = format!("cam.{kind}.region.unreachable");
        let told = |of: &[usize]| {
            let t = tp(kind, "f6", &format!("{}{}", picks(of), passes(kind, 4.0)));
            codes(&run(&g, &t, stock)).contains(&code)
        };
        assert!(!told(&[0]), "{kind}: the slot is not over the picked face");
        assert!(told(&[1]), "{kind}");
        let geometry = picks(&[0]) + "boundary = { curves = [{ body = \"b-w\" }] }\n";
        let r = run(
            &g,
            &tp(kind, "f6", &format!("{geometry}{}", passes(kind, 4.0))),
            stock,
        );
        assert!(!cuts(&r).is_empty());
        for s in cuts(&r) {
            let p = end(s);
            let inside = |v: f64| (8.0 + R - 0.02..=20.0 - R + 0.02).contains(&v);
            assert!(inside(p.x()) && inside(p.y()), "{kind}: {p:?}");
        }
    }
}

/// A round groove is cleared down to its lowest line, where the plane of the
/// last level only touches it. No tool has room there, so that is no fault of
/// the model, and no other levels are cut.
#[test]
fn the_lowest_line_of_a_groove_is_no_fault() {
    let stock = Stock::new([-5.0, -5.0, 0.0], [65.0, 45.0, 22.0]).model(0.0, 20.0);
    // The tolerance of the first is finer than the step at the end of the
    // groove, so no section closes at the lowest line or just above it.
    for (r, up, tol) in [
        (4.3, 7e-4, 1e-3),
        (6.35, 0.0, 0.01),
        (9.0, 0.0, 0.01),
        (16.0, 0.0, 0.01),
    ] {
        let g = load(&step::grooved(r, up));
        for (kind, tool) in KINDS.into_iter().flat_map(|k| [(k, "f6"), (k, "b6")]) {
            // The other type takes long at this in a build that is not optimised.
            if kind != KINDS[0] && (r != 6.35 || tool != "f6") {
                continue;
            }
            let body = &g.bodies[0].id;
            let faces = [0, 1].map(|f| fluut_cam::geometry::face_id(body, f));
            let pick = faces.map(|f| format!("{{ face = \"{f}\" }}")).join(", ");
            let pick = format!("[geometry]\ndrive_faces = [{pick}]\n");
            let fine = format!("machining_tolerance = {tol}\n");
            let t = tp(kind, tool, &format!("{pick}{}{fine}", passes(kind, 2.5)));
            let res = run(&g, &t, stock);
            let told = codes(&res);
            assert!(
                !told.iter().any(|c| c.ends_with(".section.open")),
                "{kind} {r}: {told:?}"
            );
            for z in cut_levels(&res) {
                let k = (22.0 - z) / ((2.0 + r) / ((2.0 + r) / 2.5).ceil());
                assert!((k - k.round()).abs() < 1e-6, "{kind} {r}: a level at Z {z}");
            }
            // The tool, a cylinder of its radius, stays in the groove at its
            // sides and at its round end.
            let mut lowest = f64::INFINITY;
            for s in cuts(&res) {
                for l in linearize(s, 1e-3) {
                    let p = end(&l);
                    lowest = lowest.min(p.z());
                    let off = libm::hypot((20.0 - p.x()).max(0.0), p.y() - 20.0) + R;
                    // At the height of its rim the tool is over the part.
                    let down = 20.0 - p.z();
                    if down < 1e-3 {
                        continue;
                    }
                    assert!(
                        libm::hypot(off, down) < r + 0.02,
                        "{kind} {r}: {p:?} is in the part"
                    );
                }
            }
            // The last level with room for the tool.
            let deep = (r * r - R * R).sqrt();
            assert!(lowest < 20.0 - deep + 2.5, "{kind} {r}: only to Z {lowest}");
        }
    }
}

/// Rest roughing over the same faces finds nothing more to cut, though the
/// stock beside them still stands.
#[test]
fn nothing_is_left_for_a_second_time() {
    let (g, _, stock) = two_rooms();
    for kind in KINDS {
        let text = |rest: &str| format!("{}{rest}{}", picks(&[0]), passes(kind, 4.0));
        let first = run(&g, &tp(kind, "f6", &text("")), stock);
        let full = fluut_cam::stock::LayeredStock::planar(&stock.aabb());
        let left = after(&full, &first, "f6");
        let again = tp(kind, "f6", &text("rest_from = \"previous\"\n"));
        let second = run_rest(&g, &again, stock, &left);
        let (a, b) = (cut_length(&first), cut_length(&second));
        assert!(b < 0.03 * a, "{kind}: {b} mm of {a} mm again");
    }
}

/// Stock to leave keeps its meaning beside and on the picked faces.
#[test]
fn stock_to_leave_over_picked_faces() {
    let (g, part, stock) = two_rooms();
    for kind in KINDS {
        let leave = "stock_to_leave = 0.5\nstock_to_leave_axial = 0.3\n";
        // The whole prisms are picked by their faces, so the walls are too.
        let faces: Vec<String> = [0, 2, 3, 4, 5]
            .iter()
            .flat_map(|b| (0..6).map(move |f| format!("{{ face = \"f-{b}.{f}\" }}")))
            .collect();
        let pick = format!("[geometry]\ndrive_faces = [{}]\n", faces.join(", "));
        let t = tp(kind, "f6", &format!("{pick}{}{leave}", passes(kind, 4.0)));
        let r = run(&g, &t, stock);
        let (deep, at) = part.deepest(&r, R + 0.5, 0.0);
        assert!(deep < 0.02, "{kind}: {deep} mm at {at:?}");
        let lowest = cut_levels(&r).last().copied().unwrap();
        assert!((lowest - 4.3).abs() < 1e-6, "{kind}: {lowest}");
    }
}
