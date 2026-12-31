// SPDX-License-Identifier: MIT OR Apache-2.0

//! A shank as wide as the cutter may touch the stock, but not go into it
//! (#248): a wall that the same cutter made is no reason to leave a move out.
//!
//! The parts and the stock of the random tests are measured with upright
//! columns that hold every piece of material over a point. A move takes away
//! only what the flutes reach, so what is left higher up, beside the shank,
//! stays and is met. Nothing of the program is used but the path itself.

mod support;

use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_cam::stock::{LayeredStock, Profile as Cutting, Sweep};
use fluut_cam::{Generated, calculate};
use fluut_geom::Point3;
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_path::{Motion, Segment};
use rayon::prelude::*;
use support::audit::Shape;
use support::cam::{Stock, input_of, load, tp};
use support::parts::{Known, Rng, plate};
use support::step::{Profile, Writer};
use support::turned::{To, turned};

/// The tool of the lines `text`, with a flute length of `flutes` mm.
fn made(text: &str, flutes: Option<f64>) -> Tool {
    let own = flutes.map_or(String::new(), |f| format!("flute_length = {f}\n"));
    let lib = format!(
        "format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"t\"\n{text}\n{own}\
         [[tool.preset]]\nmaterial = \"MDF\"\nrpm = 10000\nfeed = 1000\nplunge = 300\n\
         stepover = 1\nstep_down = 3\n"
    );
    ToolLibrary::parse(&lib).unwrap().0.tools.remove(0)
}

fn flat6(flutes: Option<f64>) -> Tool {
    made("shape = \"flat\"\ndiameter = 6", flutes)
}

fn run(
    g: &SetupGeometry,
    kind: &str,
    groups: &str,
    tool: &Tool,
    s: Stock,
    before: Option<&LayeredStock>,
) -> Result<Generated, Vec<String>> {
    let t = tp(kind, "t", groups);
    calculate(&input_of(g, &t, tool, s, before))
        .map_err(|e| e.diagnostics().into_iter().map(|d| d.message).collect())
}

/// What the check left out, by its messages.
fn left_out(r: &Generated) -> Vec<&str> {
    (r.diagnostics.iter())
        .filter(|d| d.code == "cam.collision.trimmed")
        .map(|d| d.message.as_str())
        .collect()
}

// ── The measure ────────────────────────────────────────────────────────

/// The material over points in rows and columns: from, to, from the bottom up.
#[derive(Clone)]
struct Pillars {
    lo: [f64; 2],
    n: [usize; 2],
    step: f64,
    left: Vec<Vec<[f64; 2]>>,
}

impl Pillars {
    fn block(s: Stock, step: f64) -> Pillars {
        // Off the round numbers, so that no column is on a wall or a line.
        let lo = [s.min[0] + 0.0137, s.min[1] + 0.0171];
        let n = [0, 1].map(|i| ((s.max[i] - lo[i]) / step) as usize + 1);
        Pillars {
            lo,
            n,
            step,
            left: vec![vec![[s.min[2], s.max[2]]]; n[0] * n[1]],
        }
    }

    /// The material within `half` of `mid`, closer together.
    fn window(s: Stock, step: f64, mid: [f64; 2], half: f64) -> Pillars {
        let mut w = s;
        for (i, m) in mid.into_iter().enumerate() {
            w.min[i] = s.min[i].max(m - half);
            w.max[i] = s.max[i].min(m + half);
        }
        Pillars::block(w, step)
    }

    /// How deep the part of radius `r` above the flutes goes into the
    /// material on the straight move from `a` to `b`, and where. Then the
    /// flutes, `f` long, take away what they reach.
    fn go(&mut self, s: &Shape, r: f64, f: f64, a: Point3, b: Point3) -> (f64, [f64; 3]) {
        let mut worst = (0.0, [0.0; 3]);
        let d = b - a;
        let flat = d.x() * d.x() + d.y() * d.y();
        let wide = r.max(s.r);
        let mut span = [(0usize, 0usize); 2];
        for (i, (p, q)) in [(a.x(), b.x()), (a.y(), b.y())].into_iter().enumerate() {
            let lo = ((p.min(q) - wide - self.lo[i]) / self.step).ceil().max(0.0);
            let hi = ((p.max(q) + wide - self.lo[i]) / self.step).floor();
            if hi < lo || lo >= self.n[i] as f64 {
                return worst;
            }
            span[i] = (lo as usize, (hi as usize).min(self.n[i] - 1));
        }
        for j in span[1].0..=span[1].1 {
            for i in span[0].0..=span[0].1 {
                let c = [
                    self.lo[0] + i as f64 * self.step,
                    self.lo[1] + j as f64 * self.step,
                ];
                let left = &mut self.left[j * self.n[0] + i];
                let Some(top) = left.last().map(|m| m[1]) else {
                    continue;
                };
                if top <= a.z().min(b.z()) {
                    continue;
                }
                let t = if flat > 0.0 {
                    (((c[0] - a.x()) * d.x() + (c[1] - a.y()) * d.y()) / flat).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let p = a.lerp(b, t);
                let rho = libm::hypot(c[0] - p.x(), c[1] - p.y());
                let deep = r - rho;
                if deep > worst.0 && top > p.z() + f + ABOVE {
                    worst = (deep, [c[0], c[1], top]);
                }
                if rho < s.r {
                    // The tool goes at most 0.1 mm down in one of these moves.
                    let (from, to) = (p.z() + under(s, rho), p.z() + f);
                    if from < to {
                        let mut kept = Vec::with_capacity(left.len() + 1);
                        for m in left.iter() {
                            if m[0] < from {
                                kept.push([m[0], m[1].min(from)]);
                            }
                            // Less than this is rounding.
                            if m[1] > to + 1e-6 {
                                kept.push([m[0].max(to), m[1]]);
                            }
                        }
                        *left = kept;
                    }
                }
            }
        }
        worst
    }

    /// As [`Pillars::go`] along the whole of `r`: the deepest that the part of
    /// radius `wide` above the flutes of `tool` goes in.
    fn follow(&mut self, r: &Generated, tool: &Tool, f: f64) -> (f64, [f64; 3], [f64; 3]) {
        let s = Shape::of(tool);
        let f = f.max(tool.profile_height());
        let wide = tool.shank_diameter.map_or(s.r, |d| (0.5 * d).max(s.r));
        let mut worst = (0.0, [0.0; 3], [0.0; 3]);
        for seg in r.result.segments() {
            for l in fluut_path::linearize(seg, 5e-4) {
                let (Some(a), Some(b)) = (l.start(), l.end()) else {
                    continue;
                };
                let (a, b) = (a.xyz, b.xyz);
                // On a slope the place nearest to a column is not the one that
                // cuts it the deepest: short moves make little of that.
                let level = libm::hypot(a.x() - b.x(), a.y() - b.y());
                let down = if level > 0.0 { 0.02 } else { 0.1 };
                let n = ((a.z() - b.z()).abs() / down).ceil().max(1.0) as usize;
                for k in 0..n {
                    let at = |k: usize| a.lerp(b, k as f64 / n as f64);
                    let (deep, on) = self.go(&s, wide, f, at(k), at(k + 1));
                    if deep > worst.0 {
                        let p = at(k + 1);
                        worst = (deep, on, [p.x(), p.y(), p.z()]);
                    }
                }
            }
        }
        worst
    }
}

/// The height of the tool's lower side above its tip, `rho` from the axis.
fn under(s: &Shape, rho: f64) -> f64 {
    let e = (rho - (s.r - s.corner)).max(0.0);
    s.corner - (s.corner * s.corner - e * e).max(0.0).sqrt()
}

/// How far a shank as wide as the cutter may go into a wall and still only
/// touch it, mm: 0.02, and 0.006 for all that is rounded: thin fins between two
/// cuts, the chords of arcs, and what is between two places of a move.
const CONTACT: f64 = 0.026;
/// Material that is this little above the end of the flutes does not count, mm.
/// Beside the widest place of a ball a wall is so steep that a rounding of its
/// place is much more in height.
const ABOVE: f64 = 0.01;

// ── Contact ────────────────────────────────────────────────────────────

/// A block with a pocket of 40 × 30, corner radius 5, 43 deep, a tenth or two
/// off the round numbers. The block is `w` × `d`. Faces 6 to 13 are the
/// walls of the pocket, 14 is its floor.
fn deep(w: f64, d: f64) -> (SetupGeometry, Stock) {
    let mut p = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, w, d);
    let hole = Profile::rounded_rect(12.13, 11.37, 52.13, 41.37, 5.0);
    p.walls(&outer, 0.0, 45.0, true);
    p.cap(&outer, &[], 0.0, false);
    p.cap(&outer, std::slice::from_ref(&hole), 45.0, true);
    p.walls(&hole, 2.0, 45.0, false);
    p.cap(&hole, &[], 2.0, true);
    let g = load(&p.finish("deep"));
    (g, Stock::new([0.0; 3], [w, d, 45.0]))
}

/// The face `n` of the one body of `g`, counted from 0.
fn face(g: &SetupGeometry, n: u32) -> String {
    format!("{{ face = \"{}\" }}", face_id(&g.bodies[0].id, n))
}

/// The pocket of [`deep`] is 43 mm deep and the flutes are 22 mm long. The
/// shank touches the walls that the levels above have cut, and goes into
/// nothing: the path is the one of a tool with flutes all the way up.
#[test]
fn a_pocket_deeper_than_the_flutes_is_cut_to_its_walls() {
    for (w, d) in [(64.0, 53.0), (700.0, 400.0)] {
        let (g, s) = deep(w, d);
        let floor = face(&g, 14);
        let walls: Vec<String> = (6..14).map(|n| face(&g, n)).collect();
        let walls = walls.join(", ");
        let ways = [
            (
                "pocket_2d",
                format!(
                    "[geometry]\ndrive_faces = [{floor}]\n[passes]\nstep_down = 1.5\nstepover = 2.4\n"
                ),
            ),
            (
                "pocket_2d",
                format!(
                    "[geometry]\ndrive_faces = [{floor}]\n[passes]\nstep_down = 20\nstepover = 2.4\n\
                     pattern = \"raster\"\n[linking]\nlead_in = {{ kind = \"arc\", radius = 1.5, length = 0 }}\n\
                     lead_out = {{ kind = \"arc\", radius = 1.5, length = 0 }}\n\
                     ramp = {{ kind = \"helix\", angle_deg = 3, radius = 4 }}\n"
                ),
            ),
            (
                "pocket_3d",
                "[passes]\nstep_down = 4\nstepover = 2.4\n".into(),
            ),
            (
                "optimised_load_2d",
                format!(
                    "[geometry]\ndrive_faces = [{floor}]\n[passes]\nstep_down = 9\noptimal_load = 1.2\n"
                ),
            ),
            (
                "contour_2d",
                format!(
                    "[geometry]\ndrive_faces = [{walls}]\n[passes]\nside = \"inside\"\nstep_down = 3\n\
                     [linking]\nramp = {{ kind = \"profile\", angle_deg = 3, radius = 3 }}\n"
                ),
            ),
            (
                "contour_2d",
                format!(
                    "[geometry]\ndrive_faces = [{walls}]\n[passes]\nside = \"inside\"\nstep_down = 8\n"
                ),
            ),
        ];
        for (kind, groups) in &ways {
            let all = run(&g, kind, groups, &flat6(None), s, None)
                .unwrap_or_else(|e| panic!("{kind}: {e:?}"));
            let r = run(&g, kind, groups, &flat6(Some(22.0)), s, None).unwrap();
            assert!(all.result.stats().cut_length > 500.0, "{kind}");
            assert_eq!(all.result.stats().bounds.min.z(), 2.0, "{kind}");
            assert_eq!(left_out(&r), Vec::<&str>::new(), "{kind} in {w} × {d}");
            assert!(r.result == all.result, "{kind} in {w} × {d}");
        }
    }
}

// ── Entry ──────────────────────────────────────────────────────────────

/// Steps deeper than the flutes: the first level goes into full stock, in a
/// pocket and in a slot round a boss. Moves are left out, the shank enters
/// nothing on what is left, and the flute length in the message is enough.
#[test]
fn a_step_deeper_than_the_flutes_is_left_out() {
    let (g, s) = deep(64.0, 53.0);
    let floor = face(&g, 14);
    let sides = (0..4).map(|n| face(&g, n)).collect::<Vec<_>>().join(", ");
    let around = Stock::new([-9.0, -9.0, 0.0], [73.0, 62.0, 45.0]).model(0.0, 45.0);
    let ways = [
        (
            "pocket_2d",
            format!(
                "[geometry]\ndrive_faces = [{floor}]\n[passes]\nstep_down = 15\nstepover = 2.4\n"
            ),
            s,
        ),
        (
            "contour_2d",
            format!(
                "[geometry]\ndrive_faces = [{sides}]\n[passes]\nside = \"outside\"\nstep_down = 15\n"
            ),
            around,
        ),
    ];
    for (kind, groups, s) in &ways {
        let tool = flat6(Some(10.0));
        let r = run(&g, kind, groups, &tool, *s, None).unwrap();
        let m = left_out(&r);
        assert_eq!(m.len(), 1, "{kind}: {m:?}");
        let need = needed(m[0]);
        // One step, whatever the depth.
        assert!((14.0..=15.0).contains(&need), "{kind}: {}", m[0]);
        let deep = Pillars::block(*s, 0.2).follow(&r, &tool, 10.0);
        assert!(deep.0 <= CONTACT, "{kind}: {deep:?}");
        let r = run(&g, kind, groups, &flat6(Some(need)), *s, None).unwrap();
        assert_eq!(left_out(&r), Vec::<&str>::new(), "{kind}");
    }
}

/// The flutes reach only the tops of the rings of a part in full stock (#268):
/// much is left out, in thousands of places. That is the first message, with
/// the share of it, and the tool goes from piece to piece at the top, into
/// nothing. Where little is left out there is no such message.
#[test]
fn much_left_out_is_said_first() {
    let mut steps = vec![To::Line(36.0, 0.0), To::Line(36.0, 16.0)];
    for k in 0..5 {
        let r = 36.0 - 7.0 * f64::from(k);
        steps.extend([
            To::Line(r - 3.0, 16.0),
            To::Line(r - 3.0, 6.0),
            To::Line(r - 7.0, 6.0),
            To::Line(r - 7.0, 16.0),
        ]);
    }
    steps.push(To::Line(0.0, 16.0));
    let g = turned([40.0, 40.0], 0.0, &steps).geometry;
    let s = Stock::new([3.0, 3.0, 0.0], [77.0, 77.0, 19.0]).model(0.0, 16.0);
    let tool = |f: f64| made("shape = \"ball\"\ndiameter = 3", Some(f));
    let passes = "[passes]\nstepover = 0.35\n[linking]\nretract = \"stay_down\"\n";
    let cuts = |r: &Generated| -> f64 {
        (r.result.segments())
            .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
            .map(Segment::length)
            .sum()
    };
    let first = |r: &Generated| {
        r.diagnostics
            .first()
            .map(|d| (d.code.clone(), d.message.clone()))
    };
    let all = run(&g, "parallel", passes, &tool(20.0), s, None).unwrap();
    assert_eq!(first(&all), None);
    let r = run(&g, "parallel", passes, &tool(6.0), s, None).unwrap();
    let (code, text) = first(&r).unwrap();
    assert_eq!(code, "cam.collision.mostly_left_out");
    let share = 100.0 * (1.0 - cuts(&r) / cuts(&all));
    let said: f64 = text.split(' ').next().unwrap().parse().unwrap();
    assert!((said - share).abs() <= 1.0, "{share}: {text}");
    assert!(
        text.contains("would go into stock that is still there"),
        "{text}"
    );
    assert!(text.contains("roughing toolpath"), "{text}");
    assert!((18.9..=19.1).contains(&needed(&text)), "{text}");
    assert_eq!(left_out(&r).len(), 1);
    let pieces = (r.result.segments())
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Plunge))
        .count();
    assert!(pieces > 1000, "{pieces}");
    let deep = Pillars::block(s, 0.25).follow(&r, &tool(6.0), 6.0);
    assert!(deep.0 <= CONTACT, "{deep:?}");
    let top = r.result.stats().bounds.max.z();
    for s in r.result.segments() {
        let (a, b) = (s.start().unwrap().xyz, s.end().unwrap().xyz);
        if s.motion().is_some_and(|m| m.motion == Motion::Rapid) && a.z() == b.z() {
            assert!(a.z() == top, "{a:?} to {b:?} below {top}");
        }
    }
    // A little: only the message that says where.
    let r = run(&g, "parallel", passes, &tool(18.0), s, None).unwrap();
    assert!(!left_out(&r).is_empty());
    assert_eq!(first(&r).unwrap().0, "cam.collision.trimmed");
}

/// The flute length that a message asks for.
fn needed(m: &str) -> f64 {
    let at = m.split("a flute length of at least ").nth(1).unwrap();
    at.split(' ').next().unwrap().parse().unwrap()
}

/// Half a pocket was cut before with 0.3 mm left on its walls. The rest of it
/// cannot be cut to the true walls with flutes that end below that rim, and
/// it can to the walls that are there.
#[test]
fn stock_that_an_earlier_toolpath_left_is_not_entered() {
    let (g, s) = deep(64.0, 53.0);
    let floor = face(&g, 14);
    let of = |side: f64, top: f64, bottom: f64| {
        format!(
            "[geometry]\ndrive_faces = [{floor}]\n[heights]\n\
             top = {{ ref = \"stock_top\", offset = {top} }}\n\
             bottom = {{ ref = \"stock_top\", offset = {bottom} }}\n\
             [passes]\nstep_down = 4\nstepover = 2.4\nstock_to_leave = {side}\n"
        )
    };
    let tool = flat6(Some(8.0));
    let first = run(&g, "pocket_2d", &of(0.3, 0.0, -24.0), &tool, s, None).unwrap();
    assert_eq!(left_out(&first), Vec::<&str>::new());
    let mut stock = LayeredStock::planar(&s.aabb());
    stock.apply(&first.result, Sweep::of(&tool), 0.01);
    stock.carve(&first.result, &Cutting::of(&tool));
    let mut left = Pillars::block(s, 0.2);
    assert!(left.follow(&first, &tool, 8.0).0 <= CONTACT);
    for (side, entry) in [(0.3, false), (0.0, true)] {
        let r = run(
            &g,
            "pocket_2d",
            &of(side, -24.0, -43.0),
            &tool,
            s,
            Some(&stock),
        )
        .unwrap();
        assert_eq!(
            !left_out(&r).is_empty(),
            entry,
            "{side}: {:?}",
            left_out(&r)
        );
        let deep = left.clone().follow(&r, &tool, 8.0);
        assert!(deep.0 <= CONTACT, "{side}: {deep:?}");
    }
}

// ── Random parts ───────────────────────────────────────────────────────

fn var(n: &str) -> Option<u64> {
    std::env::var(n).ok().map(|v| v.parse().unwrap())
}

/// A clearing or contour toolpath with short flutes for the part `k`.
fn random(rng: &mut Rng, k: &Known) -> (String, String, String, f64) {
    let shape = rng.of(&["flat", "flat", "ball", "bull"]);
    let d = rng.size(1.5, 8.0);
    let corner = if shape == "bull" {
        format!("\ncorner_radius = {:.3}", rng.at(0.05, 0.48) * d)
    } else {
        String::new()
    };
    let text = format!("shape = \"{shape}\"\ndiameter = {d}{corner}");
    let flutes = rng.size(2.5, 12.0);
    // Mostly less than the flutes, now and then more.
    let step = (rng.at(0.2, 1.1) * flutes).clamp(1.0, 14.0);
    let l = format!(
        "[linking]\nretract = \"{}\"\nramp = {{ kind = \"{}\", angle_deg = {:.1}, radius = {:.2} }}\n",
        rng.of(&["full", "minimum", "stay_down"]),
        rng.of(&["plunge", "helix", "profile"]),
        rng.of(&[2.0, 5.0, 20.0]),
        rng.at(0.2, 1.2) * d
    );
    let side = rng.of(&[0.0, 0.0, 0.3]);
    let common = format!("step_down = {step:.3}\nstock_to_leave = {side}\n");
    let floor = &k.flats[rng.pick(k.flats.len())].0;
    let (kind, groups) = match rng.pick(6) {
        0 | 1 => (
            "pocket_2d",
            format!(
                "[geometry]\ndrive_faces = [{{ face = \"{floor}\" }}]\n[passes]\n{common}\
                 stepover = {:.3}\npattern = \"{}\"\n{l}",
                rng.at(0.2, 0.9) * d,
                rng.of(&["offset", "raster"])
            ),
        ),
        2 => (
            "optimised_load_2d",
            format!(
                "[geometry]\ndrive_faces = [{{ face = \"{floor}\" }}]\n[passes]\n{common}\
                 optimal_load = {:.3}\n",
                rng.at(0.1, 0.45) * d
            ),
        ),
        3 => (
            "pocket_3d",
            format!(
                "[passes]\n{common}stepover = {:.3}\n{l}",
                rng.at(0.2, 0.9) * d
            ),
        ),
        _ => {
            let w = &k.walls[rng.pick(k.walls.len())];
            let faces: Vec<String> = (w.faces.iter())
                .map(|f| format!("{{ face = \"{f}\" }}"))
                .collect();
            (
                "contour_2d",
                format!(
                    "[geometry]\ndrive_faces = [{}]\n[passes]\nside = \"{}\"\n{common}\
                     finishing_pass_count = {}\nfinishing_stepover = {:.3}\n",
                    faces.join(", "),
                    if w.pocket { "inside" } else { "outside" },
                    rng.of(&[0, 0, 1, 2]),
                    rng.at(0.05, 0.3) * d
                ),
            )
        }
    };
    (kind.into(), groups, text, flutes)
}

/// On random parts, by the measure of this file alone:
/// - the shank goes into the stock nowhere;
/// - a path on which it only touches is left as it is, and one on which it goes
///   in is not;
/// - with the flute length that the message asks for nothing is left out.
#[test]
fn random_parts_are_cut_without_entry_and_with_contact() {
    let cases = var("AUDIT_CASES").unwrap_or(12);
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let all: Vec<(usize, usize, usize, Vec<String>)> = (seed..seed + cases)
        .into_par_iter()
        .map(|case| {
            let mut rng = Rng::new(case);
            let k = plate(&mut rng, 1.0);
            let (lo, hi) = k.bounds();
            let more = rng.of(&[0.0, 1.0, 9.0]);
            let s = Stock::new(
                [lo[0] - more, lo[1] - more, lo[2]],
                [hi[0] + more, hi[1] + more, hi[2] + rng.of(&[0.0, 1.5])],
            )
            .model(lo[2], hi[2]);
            let (mut touched, mut entered) = (0, 0);
            let (mut fins, mut bad) = (Vec::new(), Vec::new());
            for n in 0..4 {
                let (kind, groups, text, flutes) = random(&mut rng, &k);
                let what = format!("case {case}.{n}: {kind} {groups} {text} flutes {flutes}")
                    .replace('\n', "; ");
                let bare = made(&text, None);
                let short = made(&text, Some(flutes));
                let Ok(all) = run(&k.geometry, &kind, &groups, &bare, s, None) else {
                    continue;
                };
                let r = run(&k.geometry, &kind, &groups, &short, s, None).unwrap();
                let block = Pillars::block(s, 0.2);
                // What the whole path would do, and what is left of it does.
                let whole = block.clone().follow(&all, &short, flutes);
                let real = block.clone().follow(&r, &short, flutes);
                if real.0 > CONTACT {
                    bad.push(format!("the shank goes in {real:?}: {what}"));
                }
                let m = left_out(&r);
                if whole.0 > 0.03 {
                    entered += 1;
                    // (A link is only lifted, and nothing is said.)
                    if r.result == all.result {
                        bad.push(format!("nothing done, {whole:?}: {what}"));
                    }
                }
                if whole.0 < 0.012 {
                    // Contact, or no contact.
                    let low = all.result.stats().bounds.min.z();
                    touched += usize::from(low + flutes < s.max[2] - 0.5);
                    // Only the cutter against the stock is asked about here: a
                    // toolpath of the walls alone may well go through a part.
                    let model = m.iter().any(|m| m.contains("the model"));
                    // A thin fin may stand between the columns: again with
                    // closer ones round the first place.
                    let fin = |m: &&str| {
                        let at = m.split("the first at (").nth(1).unwrap();
                        let at: Vec<f64> = (at.split(')').next().unwrap().split(", "))
                            .map(|v| v.parse().unwrap())
                            .collect();
                        let half = short.radius() + 0.5;
                        let mut near = Pillars::window(s, 0.01, [at[0], at[1]], half);
                        near.follow(&all, &short, flutes).0 > 0.012
                    };
                    if r.result != all.result && !model && !m.iter().any(fin) {
                        fins.push(format!("left out for contact, {whole:?} {m:?}: {what}"));
                    }
                }
                // (A move that is left out for the model is not asked what it
                // needs of the stock.)
                if let Some(m) = m.first().filter(|m| !m.contains("the model")) {
                    let long = made(&text, Some(needed(m)));
                    let r = run(&k.geometry, &kind, &groups, &long, s, None).unwrap();
                    if !left_out(&r).is_empty() {
                        bad.push(format!("{m} is not enough, {:?}: {what}", left_out(&r)));
                    }
                }
            }
            bad.iter().for_each(|b| eprintln!("FAULT {b}"));
            fins.iter().for_each(|b| eprintln!("FIN {b}"));
            (touched, entered, fins.len(), bad)
        })
        .collect();
    let touched: usize = all.iter().map(|x| x.0).sum();
    let entered: usize = all.iter().map(|x| x.1).sum();
    let fins: usize = all.iter().map(|x| x.2).sum();
    let bad: Vec<&String> = all.iter().flat_map(|x| &x.3).collect();
    eprintln!("{touched} only touch, {entered} go in, {fins} at fins");
    assert!(bad.is_empty(), "{bad:#?}");
    // Three to ten in ten thousand paths leave a fin a few thousandths thick
    // between two of their cuts. The check counts it, and no column is on it.
    assert!(fins * 200 <= touched, "{fins} of {touched}");
    // Both are met often enough.
    let few = (cases / 8) as usize;
    assert!(touched >= few && entered >= few);
}

/// Three toolpaths one after the other with tools of their own: the shank
/// goes into nothing that the ones before left.
#[test]
fn random_toolpaths_after_each_other_do_not_enter_what_is_left() {
    let cases = var("AUDIT_CASES").unwrap_or(12);
    let seed = var("AUDIT_SEED").unwrap_or(1);
    let all: Vec<(usize, Vec<String>)> = (seed..seed + cases)
        .into_par_iter()
        .map(|case| {
            let mut rng = Rng::new(case + 1_000_000);
            let k = plate(&mut rng, 1.0);
            let (lo, hi) = k.bounds();
            let s = Stock::new([lo[0] - 3.0, lo[1] - 3.0, lo[2]], [hi[0] + 3.0, hi[1] + 3.0, hi[2]])
                .model(lo[2], hi[2]);
            let mut stock = LayeredStock::planar(&s.aabb());
            let mut left = Pillars::block(s, 0.2);
            let (mut deeper, mut bad) = (0, Vec::new());
            for n in 0..3 {
                let (kind, groups, text, flutes) = random(&mut rng, &k);
                let tool = made(&text, Some(flutes));
                let Ok(r) = run(&k.geometry, &kind, &groups, &tool, s, Some(&stock)) else {
                    continue;
                };
                let deep = left.follow(&r, &tool, flutes);
                deeper += usize::from(r.result.stats().bounds.min.z() + flutes < s.max[2] - 0.5);
                // What the shank only touched of the walls of an earlier
                // toolpath counts as cut in the layers of the stock.
                if deep.0 > CONTACT + 0.02 {
                    bad.push(format!(
                        "case {case}.{n}: the shank goes in {deep:?}: {kind} {groups} {text} flutes {flutes}"
                    ));
                }
                stock.apply(&r.result, Sweep::of(&tool), 0.01);
                stock.carve(&r.result, &Cutting::of(&tool));
            }
            bad.iter().for_each(|b| eprintln!("FAULT {}", b.replace('\n', "; ")));
            (deeper, bad)
        })
        .collect();
    let deeper: usize = all.iter().map(|x| x.0).sum();
    let bad: Vec<&String> = all.iter().flat_map(|x| &x.1).collect();
    eprintln!("{deeper} deeper than the flutes");
    assert!(bad.is_empty(), "{bad:#?}");
    assert!(deeper as u64 > cases / 2);
}
