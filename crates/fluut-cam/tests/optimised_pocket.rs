// SPDX-License-Identifier: MIT OR Apache-2.0

//! The load of the optimised-load types along their whole path, in closed
//! and open pockets and in what an earlier tool left (#202). It is measured
//! on the stock, not taken from the path search.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::SetupGeometry;
use fluut_cam::stock::LayeredStock;
use fluut_path::Motion;
use support::audit::{Columns, Shape, engaged, loads};
use support::cam::*;
use support::step::{Kind, Profile, Writer};

/// The floor of the pockets, and the levels of a step of 3 mm.
const FLOOR: f64 = 14.0;
const STEP: f64 = 3.0;
/// Settings with a load of 1.5 mm for a tool of 6 mm, which is a quarter of
/// its width: 60 degrees of its rim.
const LOAD: &str = "[passes]\nstep_down = 3.0\noptimal_load = 1.5\n";
const REST: &str = "[geometry]\nrest_from = \"previous\"\n";

/// A block of 60 x 50 x 20 mm with a pocket.
fn block(pocket: &Profile) -> SetupGeometry {
    let outer = Profile::rect(0.0, 0.0, 60.0, 50.0);
    let mut w = Writer::new([0.0; 3]);
    w.walls(&outer, 0.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(pocket), 20.0, true);
    w.walls(pocket, FLOOR, 20.0, false);
    w.cap(pocket, &[], FLOOR, true);
    done(w)
}

fn done(w: Writer) -> SetupGeometry {
    let mut g = load(&w.finish("pocket"));
    g.bodies[0].id = "b-1".into();
    g
}

fn closed() -> Profile {
    Profile::rect(10.0, 10.0, 38.0, 30.0)
}

fn stock() -> Stock {
    Stock::new([0.0; 3], [60.0, 50.0, 20.0]).model(0.0, 20.0)
}

fn whole() -> LayeredStock {
    LayeredStock::planar(&stock().aabb())
}

fn ramp(kind: &str) -> String {
    format!("[linking]\nramp = {{ kind = \"{kind}\", angle_deg = 3.0, radius = 2.0 }}\n")
}

/// The path as the machine runs it, on the stock that the toolpaths
/// `before` left.
struct Run<'a> {
    what: String,
    r: &'a Generated,
    /// The stock before and after.
    from: Columns,
    left: Columns,
}

impl<'a> Run<'a> {
    fn new(what: &str, r: &'a Generated, before: &[(&Generated, &str)]) -> Run<'a> {
        let s = stock();
        let mut from = Columns::block(s.min, s.max, 0.25);
        for (b, t) in before {
            loads(b, &Shape::of(&tool(t)), &mut from, STEP);
        }
        Run {
            what: format!("{what}, told {:?}", codes(r)),
            r,
            left: from.clone(),
            from,
        }
    }

    /// Nowhere more than the load, a turn in a sharp corner aside, and
    /// nowhere more than a step at once. `into`: the tool goes down into the
    /// material first and opens its hole there, where the load is not held.
    fn at_the_load(mut self, into: bool) -> Self {
        let shape = Shape::of(&tool("f6"));
        let all = engaged(self.r, &shape, &mut self.left);
        assert!(!all.is_empty(), "{}: nothing cut", self.what);
        let hole = all[0].1;
        let far = |p: &[f64; 3]| !into || libm::hypot(p[0] - hole[0], p[1] - hole[1]) > 4.2;
        // The longest way at more than 85 degrees, and the most on it.
        let (mut len, mut worst) = (0.0, (0.0, 0.0, [0.0; 3]));
        for (deg, tip, d) in all {
            len = if deg > 85.0 && far(&tip) {
                len + d
            } else {
                0.0
            };
            if len > worst.0 {
                worst = (len, deg, tip);
            }
        }
        assert!(
            worst.0 < 0.7,
            "{}: length, degrees, tip {worst:.2?}",
            self.what
        );
        self.by_steps()
    }

    fn by_steps(self) -> Self {
        let shape = Shape::of(&tool("f6"));
        for (w, _) in loads(self.r, &shape, &mut self.from.clone(), STEP) {
            assert!(w.deep < STEP + 0.05, "{}: {w:?}", self.what);
        }
        self
    }

    /// Nothing stands in the middle of `area`.
    fn cleared(self, area: [f64; 4]) -> Self {
        for k in 0..self.left.top.len() {
            let c = self.left.at(k);
            if (area[0]..area[2]).contains(&c[0]) && (area[1]..area[3]).contains(&c[1]) {
                let top = self.left.top[k];
                assert!(top < FLOOR + 0.05, "{}: {top} at {c:?}", self.what);
            }
        }
        self
    }

    /// The largest part of the tool that goes straight down into the stock.
    /// The final contour starts at the wall, on what the passes left there,
    /// which is a small part.
    fn plunged(&self) -> f64 {
        loads(self.r, &Shape::of(&tool("f6")), &mut self.from.clone(), 0.3)
            .into_iter()
            .filter(|(w, _)| w.motion == Motion::Plunge)
            .fold(0.0, |m, (_, share)| f64::max(m, share))
    }
}

fn incomplete(r: &Generated) -> Option<String> {
    let d = r.diagnostics.iter();
    d.filter(|d| d.code.ends_with(".incomplete"))
        .map(|d| d.message.clone())
        .next()
}

#[test]
fn a_closed_pocket_is_cut_at_the_load_asked_for() {
    let g = block(&closed());
    let floor = "[geometry]\ndrive_faces = [{ face = \"f-1.10\" }]\n";
    for (kind, geo) in [
        ("optimised_load_3d", String::new()),
        ("optimised_load_2d", floor.to_owned()),
        (
            "optimised_load_2d",
            format!("{floor}rest_from = \"previous\"\n"),
        ),
    ] {
        for kind_of_ramp in ["helix", "plunge"] {
            let t = tp(kind, "f6", &format!("{geo}{LOAD}{}", ramp(kind_of_ramp)));
            let r = run_rest(&g, &t, stock(), &whole());
            let run = Run::new(&format!("{geo}{kind} {kind_of_ramp}"), &r, &[])
                .at_the_load(true)
                .cleared([11.5, 11.5, 36.5, 28.5]);
            assert_eq!(incomplete(&r), None);
            // The ramp chosen, and nothing else, goes down into the material.
            let deep = run.plunged();
            assert_eq!(
                deep > 0.05,
                kind_of_ramp == "plunge",
                "{}: {deep}",
                run.what
            );
        }
    }
}

/// The block with the pocket open to the right.
fn notched() -> SetupGeometry {
    let notch = Profile::rect(20.0, 10.0, 60.0, 30.0);
    let lines = |pts: &[[f64; 2]]| Profile {
        pts: pts.to_vec(),
        kinds: vec![Kind::Line; pts.len()],
    };
    let u = lines(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 10.0],
        [20.0, 10.0],
        [20.0, 30.0],
        [60.0, 30.0],
        [60.0, 50.0],
        [0.0, 50.0],
    ]);
    let below = lines(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 10.0],
        [60.0, 30.0],
        [60.0, 50.0],
        [0.0, 50.0],
    ]);
    let mut w = Writer::new([0.0; 3]);
    w.walls(&below, 0.0, FLOOR, true);
    w.cap(&below, &[], 0.0, false);
    w.walls(&u, FLOOR, 20.0, true);
    w.cap(&notch, &[], FLOOR, true);
    w.cap(&u, &[], 20.0, true);
    done(w)
}

#[test]
fn a_pocket_open_on_one_side_is_entered_from_there() {
    let g = notched();
    let t = tp(
        "optimised_load_3d",
        "f6",
        &format!("{LOAD}{}", ramp("plunge")),
    );
    let r = run_rest(&g, &t, stock(), &whole());
    let run = Run::new("open", &r, &[])
        .at_the_load(false)
        .cleared([21.5, 11.5, 59.0, 28.5]);
    assert!(run.plunged() < 0.25, "{}", run.plunged());
    assert_eq!(incomplete(&r), None);
}

#[test]
fn a_strip_beside_the_stock_narrower_than_the_tool_is_no_way_in() {
    // The region goes 4 mm past the edge of the stock; the tool is 6 mm wide,
    // so it would go down on the edge.
    let w = wire(&[
        [32.0, 10.0, FLOOR],
        [64.0, 10.0, FLOOR],
        [64.0, 30.0, FLOOR],
        [32.0, 30.0, FLOOR],
        [32.0, 10.0, FLOOR],
    ]);
    let t = tp(
        "optimised_load_2d",
        "f6",
        &format!(
            "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n{LOAD}{}",
            ramp("helix")
        ),
    );
    let r = run(&w, &t, stock());
    let run = Run::new("strip", &r, &[])
        .at_the_load(true)
        .cleared([33.5, 11.5, 59.0, 28.5]);
    assert!(run.plunged() < 0.25, "{}", run.plunged());
}

#[test]
fn rests_are_cut_at_the_load_from_what_is_cleared() {
    let g = block(&Profile::rect(10.0, 10.0, 48.0, 40.0));
    // A tool of 20 mm leaves the corners, and with stock to leave a skin
    // wider than the load on the walls.
    for skin in [0.0, 2.0] {
        let first = tp(
            "pocket_3d",
            "f20",
            &format!(
                "[passes]\nstep_down = 3.0\nstock_to_leave = {skin}\n\
                 stock_to_leave_axial = 0.0\n"
            ),
        );
        let before = run(&g, &first, stock());
        let st = after(&whole(), &before, "f20");
        for kind in ["helix", "plunge"] {
            let t = tp(
                "optimised_load_3d",
                "f6",
                &format!("{REST}{LOAD}{}", ramp(kind)),
            );
            let r = run_rest(&g, &t, stock(), &st);
            let run = Run::new(
                &format!("rest, skin {skin}, {kind}"),
                &r,
                &[(&before, "f20")],
            )
            .at_the_load(false)
            .cleared([11.5, 11.5, 46.5, 38.5]);
            assert!(run.plunged() < 0.25, "{}: {}", run.what, run.plunged());
            assert_eq!(incomplete(&r), None);
        }
    }
}

#[test]
fn what_the_search_cannot_reach_is_left_and_named() {
    // A channel of 6.4 mm, too narrow for a tool of 6 mm to turn in, and a
    // path radius that does not fit in the pocket, where the load comes first.
    let channel = Profile::rect(10.0, 10.0, 38.0, 16.4);
    for (what, pocket, more) in [
        ("channel", channel, ""),
        ("turns", closed(), "min_cutting_radius = 40\n"),
    ] {
        let g = block(&pocket);
        for kind in ["optimised_load_3d", "optimised_load_2d"] {
            let geo = match kind {
                "optimised_load_3d" => "",
                _ => "[geometry]\ndrive_faces = [{ face = \"f-1.10\" }]\n",
            };
            let t = tp(kind, "f6", &format!("{geo}{LOAD}{more}{}", ramp("helix")));
            let r = run(&g, &t, stock());
            let run = Run::new(&format!("{what}, {kind}"), &r, &[]).at_the_load(true);
            let stands = run.left.top.iter().enumerate().any(|(k, top)| {
                let c = run.left.at(k);
                *top > FLOOR + 0.5 && (11.5..36.5).contains(&c[0]) && (11.5..14.9).contains(&c[1])
            });
            let told = incomplete(&r);
            assert_eq!(stands, told.is_some(), "{}: {told:?}", run.what);
            assert_eq!(what == "channel", stands, "{}", run.what);
        }
    }
}
