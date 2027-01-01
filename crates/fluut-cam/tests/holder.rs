// SPDX-License-Identifier: MIT OR Apache-2.0

//! Holder and shank collision avoidance while calculating (#46, spec 04
//! §4.14): a deep pocket where a short stick-out puts the holder on the top
//! face (trimmed, reported, the minimum stick-out given), the same with
//! enough stick-out (unchanged), a shank wider than the cutter, the rotary
//! test shaft, progress and cancel through the check, and the stock: the
//! Setup's, the in-process stock of earlier toolpaths (finishing too), and
//! the toolpath's own earlier levels (#47). The gaps are crossed only as
//! high as the whole tool needs, clear of the model and the stock (#92).

mod support;

use fluut_cam::geometry::SetupGeometry;
use fluut_cam::{
    CamError, Generated, Monitor, RotaryAxisInfo, RotaryInfo, StrategyInput, calculate,
};
use fluut_geom::{Affine, Vec3};
use fluut_model::project::{SetupKind, Toolpath, read};
use fluut_model::resolve::HeightEnv;
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_path::{Motion, PassKind, Segment};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use support::cam::load;
use support::step;

/// Ball and flat cutters: no holder, a holder on a short stick-out, the
/// stick-out the short one needs, a long one; a shank wider than the
/// cutter above a short flute length.
fn tools() -> Vec<Tool> {
    let preset = "[[tool.preset]]\nmaterial = \"MDF\"\nrpm = 18000\nfeed = 2000\nplunge = 500\n\
                  stepover = 2\n";
    let holder = "holder = { diameter = 20, length = 40 }\n";
    let src = format!(
        "format = \"fluut.tools/1\"\nid = \"lib\"\n\
         [[tool]]\nid = \"plain\"\nshape = \"ball\"\ndiameter = 6\n{preset}\
         [[tool]]\nid = \"short\"\nshape = \"ball\"\ndiameter = 6\noverall_length = 20\n{holder}{preset}\
         [[tool]]\nid = \"enough\"\nshape = \"ball\"\ndiameter = 6\noverall_length = 30\n{holder}{preset}\
         [[tool]]\nid = \"long\"\nshape = \"ball\"\ndiameter = 6\noverall_length = 45\n{holder}{preset}\
         [[tool]]\nid = \"wide\"\nshape = \"ball\"\ndiameter = 6\nflute_length = 20\nshank_diameter = 8\n{preset}\
         [[tool]]\nid = \"f6\"\nshape = \"flat\"\ndiameter = 6\n{preset}\
         [[tool]]\nid = \"f6-short\"\nshape = \"flat\"\ndiameter = 6\noverall_length = 5\n{holder}{preset}\
         [[tool]]\nid = \"f6-long\"\nshape = \"flat\"\ndiameter = 6\noverall_length = 30\n{holder}{preset}\
         [[tool]]\nid = \"f6-9\"\nshape = \"flat\"\ndiameter = 6\noverall_length = 9\n{holder}{preset}\
         [[tool]]\nid = \"f6-20\"\nshape = \"flat\"\ndiameter = 6\noverall_length = 20\n{holder}{preset}\
         [[tool]]\nid = \"wide-holder\"\nshape = \"ball\"\ndiameter = 6\noverall_length = 5.5\n\
         holder = {{ diameter = 56, length = 40 }}\n{preset}\
         [[tool]]\nid = \"over-model\"\nshape = \"ball\"\ndiameter = 6\noverall_length = 35\n{holder}{preset}\
         [[tool]]\nid = \"over-stock\"\nshape = \"ball\"\ndiameter = 6\noverall_length = 40\n{holder}{preset}"
    );
    ToolLibrary::parse(&src).unwrap().0.tools
}

fn tool(id: &str) -> Tool {
    tools().into_iter().find(|t| t.id == id).unwrap()
}

fn tp(kind: &str, tool: &str, groups: &str) -> Toolpath {
    let src = format!(
        "format = \"fluut.project/1\"\nmachine = \"fluut/generic-3axis-router@1\"\n[[setup]]\nid = \"s\"\n[[setup.toolpath]]\n\
         id = \"t\"\ntype = \"{kind}\"\ntool = \"lib#{tool}\"\n{}",
        groups.replace('[', "[setup.toolpath.")
    );
    read(&src)
        .unwrap_or_else(|e| panic!("{e}\n{src}"))
        .project
        .setups[0]
        .toolpaths[0]
        .clone()
}

fn pocket() -> SetupGeometry {
    load(&step::deep_pocket([0.0; 3]))
}

fn env(g: &SetupGeometry) -> HeightEnv {
    let b = g.bounds(1e-3);
    HeightEnv {
        setup_clearance: b.max.z() + 20.0,
        stock_top: b.max.z() + 1.0,
        stock_bottom: b.min.z(),
        model_top: b.max.z(),
        model_bottom: b.min.z(),
        selection: None,
        picked: Default::default(),
    }
}

fn input<'a>(
    g: &'a SetupGeometry,
    t: &'a Toolpath,
    tl: &'a Tool,
    m: Option<&'a dyn Monitor>,
) -> StrategyInput<'a> {
    StrategyInput {
        toolpath: t,
        geometry: g,
        tool: tl,
        material: Some("MDF"),
        setup_kind: SetupKind::ThreeAxis,
        env: env(g),
        stock: None,
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: None,
        monitor: m,
    }
}

/// Parallel finishing over the pocket block with `tool`, without stock.
fn finish(tool_id: &str) -> Generated {
    finish_in(tool_id, None)
}

/// As [`finish`], in a Setup with the stock box `stock`.
fn finish_in(tool_id: &str, stock: Option<fluut_geom::Aabb3>) -> Generated {
    let g = pocket();
    let t = tp("parallel", tool_id, "");
    let tl = tool(tool_id);
    let i = StrategyInput {
        stock,
        ..input(&g, &t, &tl, None)
    };
    calculate(&i).unwrap_or_else(|e| panic!("{e}"))
}

fn trimmed(r: &Generated) -> Vec<&str> {
    r.diagnostics
        .iter()
        .filter(|d| d.code == "cam.collision.trimmed")
        .map(|d| d.message.as_str())
        .collect()
}

fn cuts(r: &Generated) -> Vec<&Segment> {
    r.result
        .segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
        .collect()
}

fn cut_ends(r: &Generated) -> Vec<fluut_path::AxisPos> {
    r.result
        .segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
        .flat_map(|s| [*s.start().unwrap(), *s.end().unwrap()])
        .collect()
}

/// Length of the cutting moves.
fn cut_length(r: &Generated) -> f64 {
    r.result
        .segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
        .map(Segment::length)
        .sum()
}

/// Distance in XY from a point inside the pocket to the top face round it.
fn to_top(x: f64, y: f64) -> f64 {
    (x - 15.0).min(45.0 - x).min(y - 15.0).min(45.0 - y)
}

#[test]
fn a_short_stick_out_is_trimmed_and_reported() {
    let plain = finish("plain");
    let r = finish("short");
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].starts_with("the holder would touch the model in "),
        "{}",
        w[0]
    );
    // The holder (Ø20 from 20 mm up) clears the top (Z 40) with a tip on
    // the floor (Z 10) at a stick-out of 30 mm.
    assert!(
        w[0].ends_with("a stick-out (overall length) of at least 30.0 mm would clear it"),
        "{}",
        w[0]
    );
    // No cutting move is left where the holder is below the top within its
    // radius of it (checked at the ends and the middles of the moves).
    let mut checked = 0;
    for s in r.result.segments() {
        if !s.motion().is_some_and(|m| m.motion != Motion::Rapid) {
            continue;
        }
        let (a, b) = (s.start().unwrap().xyz, s.end().unwrap().xyz);
        for p in [a, b, a.lerp(b, 0.5)] {
            let inside = p.x() > 15.0 && p.x() < 45.0 && p.y() > 15.0 && p.y() < 45.0;
            if inside && p.z() + 20.0 < 40.0 - 1e-3 {
                checked += 1;
                assert!(to_top(p.x(), p.y()) >= 10.0 - 2e-3, "{p:?} in {s:?}");
            }
        }
    }
    // The middle of the floor is still cut.
    assert!(checked > 0);
    assert!(cuts(&r).iter().any(|s| {
        let m = s.start().unwrap().xyz.lerp(s.end().unwrap().xyz, 0.5);
        (m.z() - 10.0).abs() < 1e-6 && to_top(m.x(), m.y()) > 11.0
    }));
    // Fewer cutting moves than without the holder, and it still starts and
    // ends at the top.
    assert!(cut_length(&r) < cut_length(&plain));
    let top = plain.result.stats().bounds.max.z();
    let segs: Vec<&Segment> = r.result.segments().collect();
    assert_eq!(segs.first().unwrap().start().unwrap().xyz.z(), top);
    assert_eq!(segs.last().unwrap().end().unwrap().xyz.z(), top);
    // Every gap is linked round: no plunge starts above the top.
    let plunges: Vec<&Segment> = segs
        .iter()
        .copied()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Plunge))
        .collect();
    assert!(plunges.iter().all(|s| s.start().unwrap().xyz.z() <= top));
    assert!(r.result.passes().iter().any(|p| p.kind == PassKind::Link));
}

#[test]
fn enough_stick_out_changes_nothing() {
    let plain = finish("plain");
    for id in ["enough", "long"] {
        let r = finish(id);
        assert!(trimmed(&r).is_empty(), "{id}: {:?}", r.diagnostics);
        assert_eq!(r.result, plain.result, "{id}");
    }
}

#[test]
fn a_wide_shank_above_a_short_flute_length_is_trimmed() {
    let r = finish("wide");
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].starts_with("the shank would touch the model"),
        "{}",
        w[0]
    );
    // The Ø8 shank from 20 mm up meets the top (Z 40) when the tip is below
    // Z 20 within 4 mm of the walls: on the floor, a flute length of 30 mm.
    assert!(
        w[0].ends_with("a flute length of at least 30.0 mm would clear it"),
        "{}",
        w[0]
    );
    for p in cut_ends(&r) {
        let (x, y, z) = (p.xyz.x(), p.xyz.y(), p.xyz.z());
        if x > 15.0 && x < 45.0 && y > 15.0 && y < 45.0 && z + 20.0 < 40.0 - 1e-3 {
            assert!(to_top(x, y) >= 4.0 - 2e-3, "{p:?}");
        }
    }
}

// ── Rotary ─────────────────────────────────────────────────────────────

/// The test shaft in W: Ø30 from X 0 to 30, a 20 × 20 square to 55, Ø16
/// to 80.
fn shaft() -> SetupGeometry {
    along_x(load(&step::shaft([0.0; 3])))
}

/// A part along Z turned to lie along X, its X side up.
fn along_x(g: SetupGeometry) -> SetupGeometry {
    let m = glam::DMat3::from_cols(
        glam::DVec3::new(0.0, 0.0, 1.0),
        glam::DVec3::new(0.0, -1.0, 0.0),
        glam::DVec3::new(1.0, 0.0, 0.0),
    );
    SetupGeometry::transformed(&g.bodies, &Affine::from_mat3_translation(m, Vec3::ZERO)).unwrap()
}

/// `rotary_along_x` on the shaft in a Setup with cylinder stock of
/// `stock` radius (none at 0).
fn rotary(tool_id: &str, stock: f64) -> Generated {
    rotary_of(
        tp("rotary_along_x", tool_id, "[passes]\nstepover_deg = 5\n"),
        tool_id,
        stock,
    )
}

fn rotary_of(t: Toolpath, tool_id: &str, stock: f64) -> Generated {
    let g = shaft();
    let tl = tool(tool_id);
    let input = StrategyInput {
        setup_kind: SetupKind::Rotary,
        env: HeightEnv {
            setup_clearance: 25.0,
            stock_top: 17.0,
            stock_bottom: 0.0,
            model_top: 15.0,
            model_bottom: 8.0,
            selection: None,
            picked: Default::default(),
        },
        rotary: Some(RotaryInfo {
            stock_radius: stock,
            stock_x: (-1.0, 81.0),
            model_x: (0.0, 80.0),
            machine_axis: Some(RotaryAxisInfo {
                continuous: true,
                unwind: false,
                reversed: false,
                limits_deg: None,
            }),
        }),
        ..input(&g, &t, &tl, None)
    };
    calculate(&input).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn rotary_holder_over_the_square_is_trimmed() {
    // No stock: the model alone.
    let rotary = |id: &str| rotary(id, 0.0);
    let plain = rotary("f6");
    // A long stick-out: nothing changes.
    let long = rotary("f6-long");
    assert!(trimmed(&long).is_empty(), "{:?}", long.diagnostics);
    assert_eq!(long.result, plain.result);
    // 5 mm out: on the Ø16 part (tip at radius 8) the holder's bottom is at
    // radius 13, below the square's corners (14.14) when a corner is within
    // about 23° of the top and the square is within the holder's 10 mm.
    let r = rotary("f6-short");
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].starts_with("the holder would touch the model"),
        "{}",
        w[0]
    );
    assert!(cut_length(&r) < cut_length(&plain));
    let near_square = |p: &fluut_path::AxisPos| {
        let x = p.xyz.x();
        (58.5..=63.5).contains(&x) && (p.xyz.z() - 8.0).abs() < 0.1
    };
    let corner_up = |p: &fluut_path::AxisPos| {
        let d = (p.a.unwrap().rem_euclid(90.0) - 45.0).abs();
        d < 22.5
    };
    let kept = cut_ends(&r);
    assert!(
        !kept.iter().any(|p| near_square(p) && corner_up(p)),
        "a cut with the holder on a corner of the square was kept"
    );
    // Where the corners are down, the cut along the Ø16 part is kept.
    assert!(cuts(&r).iter().any(|s| {
        let (a, b) = (s.start().unwrap(), s.end().unwrap());
        let (x0, x1) = (a.xyz.x().min(b.xyz.x()), a.xyz.x().max(b.xyz.x()));
        a.a == Some(0.0) && x0 <= 60.0 && x1 >= 63.0 && (a.xyz.z() - 8.0).abs() < 0.1
    }));
    // Past the holder's reach of the square everything is kept.
    let far = |r: &Generated| cut_ends(r).into_iter().filter(|p| p.xyz.x() > 66.0).count();
    assert_eq!(far(&r), far(&plain));
    // A rotary result still starts and ends at the clearance radius.
    let segs: Vec<&Segment> = r.result.segments().collect();
    let top = plain.result.stats().bounds.max.z();
    assert_eq!(segs.last().unwrap().end().unwrap().xyz.z(), top);
}

/// #201: the square's flats are up at 0°, 90°, 180° and 270°, where the
/// holder is 3.5 mm over them. Its corners come 0.64 mm higher than the
/// holder's underside between those angles, all round every ring.
#[test]
fn a_ring_is_checked_at_the_corners_of_the_square_beside_it() {
    let ring = |id: &str| {
        let groups = "[geometry]\nx_start = { ref = \"model_left\", offset = 59 }\n\
                      [passes]\nstepover_x = 4\n";
        rotary_of(tp("rotary_around_a", id, groups), id, 0.0)
    };
    let (r, plain) = (ring("wide-holder"), ring("plain"));
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].starts_with("the holder would touch the model"),
        "{}",
        w[0]
    );
    // A corner is over the underside (radius 13.5) up to 17.3° from the top,
    // so about 35° of every 90° are left out.
    let left = cut_length(&r) / cut_length(&plain);
    assert!((0.5..0.7).contains(&left), "{left}");
    for s in cuts(&r) {
        let (a, b) = (s.start().unwrap(), s.end().unwrap());
        for i in 0..=20 {
            let t = f64::from(i) / 20.0;
            let turn = a.a.unwrap() + (b.a.unwrap() - a.a.unwrap()) * t;
            let off = ((turn.rem_euclid(90.0) - 45.0).abs()).to_radians();
            let high = 200f64.sqrt() * libm::cos(off);
            assert!(high <= a.xyz.z().min(b.xyz.z()) + 5.5 + 0.02, "{turn}");
        }
    }
}

// ── Progress and cancel ────────────────────────────────────────────────

/// Records the progress; cancels once the check has reported progress
/// past the type's 90 % when `cancel` is set.
struct Gauge {
    cancel: bool,
    in_check: AtomicBool,
    seen: Mutex<Vec<(u64, u64)>>,
}

impl Monitor for Gauge {
    fn cancelled(&self) -> bool {
        self.cancel && self.in_check.load(Relaxed)
    }

    fn progress(&self, done: u64, total: u64) {
        assert!(done <= total, "{done} of {total}");
        if done * 10 > total * 9 {
            self.in_check.store(true, Relaxed);
        }
        self.seen.lock().unwrap().push((done, total));
    }
}

#[test]
fn the_check_reports_progress_and_stops_on_cancel() {
    let g = pocket();
    let t = tp("parallel", "short", "");
    let tl = tool("short");
    let plain = calculate(&input(&g, &t, &tl, None)).unwrap();
    let gauge = Gauge {
        cancel: false,
        in_check: AtomicBool::new(false),
        seen: Mutex::new(Vec::new()),
    };
    let r = calculate(&input(&g, &t, &tl, Some(&gauge))).unwrap();
    assert_eq!(r.result, plain.result);
    let seen = gauge.seen.lock().unwrap().clone();
    // The check fills the bar from 90 % (threads may report a step out of
    // order), and it ends full.
    let frac = |(d, t): (u64, u64)| if t == 0 { 0.0 } else { d as f64 / t as f64 };
    assert!(
        seen.iter().any(|&s| frac(s) > 0.9 && frac(s) < 1.0),
        "{seen:?}"
    );
    assert_eq!(frac(*seen.last().unwrap()), 1.0);
    // Cancelled inside the check, the calculation stops.
    let gauge = Gauge {
        cancel: true,
        in_check: AtomicBool::new(false),
        seen: Mutex::new(Vec::new()),
    };
    assert!(matches!(
        calculate(&input(&g, &t, &tl, Some(&gauge))),
        Err(CamError::Cancelled)
    ));
}

// ── Stock ──────────────────────────────────────────────────────────────

/// The pocket block's stock: 10 mm above the model's top (Z 40).
fn stock_above() -> Option<fluut_geom::Aabb3> {
    Some(fluut_geom::Aabb3 {
        min: fluut_geom::Point3::new(-2.0, -2.0, 0.0),
        max: fluut_geom::Point3::new(62.0, 62.0, 50.0),
    })
}

/// Whether `p` is a tip in the pocket.
fn in_pocket(p: &fluut_path::AxisPos) -> bool {
    let (x, y) = (p.xyz.x(), p.xyz.y());
    x > 15.0 && x < 45.0 && y > 15.0 && y < 45.0
}

#[test]
fn a_holder_that_clears_the_model_is_trimmed_at_the_stock() {
    // 35 mm out clears the model (30 mm needed on the floor at Z 10)...
    let free = finish("over-model");
    assert!(trimmed(&free).is_empty(), "{:?}", free.diagnostics);
    // ...but not the stock up to Z 50 that the passes ahead have not cut
    // yet: 40 mm needed, and those moves are left out (#47).
    let plain = finish_in("plain", stock_above());
    let r = finish_in("over-model", stock_above());
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].starts_with("the holder would touch the stock in "),
        "{}",
        w[0]
    );
    assert!(
        w[0].contains(" mm of cutting moves were left out and linked round above the part"),
        "{}",
        w[0]
    );
    assert!(
        w[0].ends_with("a stick-out (overall length) of at least 40.0 mm would clear it"),
        "{}",
        w[0]
    );
    assert!(cut_length(&r) < cut_length(&plain));
    // No cut is kept with the holder (from 35 mm up) below the uncut
    // stock's top in the pocket.
    for p in cut_ends(&r) {
        assert!(!(in_pocket(&p) && p.xyz.z() + 35.0 < 50.0 - 1e-3), "{p:?}");
    }
}

#[test]
fn a_place_that_meets_the_model_and_the_stock_is_trimmed() {
    // 20 mm out meets the model (30 mm needed) inside the stock up to Z 50.
    let model_only = finish("short");
    let r = finish_in("short", stock_above());
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].starts_with("the holder would touch the model and the stock in "),
        "{}",
        w[0]
    );
    assert!(
        w[0].ends_with("a stick-out (overall length) of at least 40.0 mm would clear it"),
        "{}",
        w[0]
    );
    // Trimmed at least where the model alone trims it.
    assert!(cut_length(&r) < cut_length(&model_only));
}

#[test]
fn enough_stick_out_clears_the_stock_unchanged() {
    let plain = finish_in("plain", stock_above());
    let r = finish_in("over-stock", stock_above());
    assert!(trimmed(&r).is_empty(), "{:?}", r.diagnostics);
    assert_eq!(r.result, plain.result);
}

#[test]
fn rotary_holder_against_the_cylinder_stock() {
    let plain = rotary("f6", 17.0);
    // 9 mm out: on the Ø16 part (tip at radius 8) the holder starts at the
    // stock's radius 17. Nothing changes.
    let enough = rotary("f6-9", 17.0);
    assert!(trimmed(&enough).is_empty(), "{:?}", enough.diagnostics);
    assert_eq!(enough.result, plain.result);
    // 5 mm out: it never clears the uncut Ø34 stock below radius 12, so
    // the cuts there go too, with 9.0 mm reported.
    let model_only = rotary("f6-short", 0.0);
    let r = rotary("f6-short", 17.0);
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].starts_with("the holder would touch the model and the stock"),
        "{}",
        w[0]
    );
    assert!(
        w[0].ends_with("a stick-out (overall length) of at least 9.0 mm would clear it"),
        "{}",
        w[0]
    );
    assert!(cut_length(&r) < cut_length(&model_only));
    // Past the square's reach, along the Ø16 part, nothing is left.
    let far = |r: &Generated| cut_ends(r).into_iter().filter(|p| p.xyz.x() > 66.0).count();
    assert!(far(&model_only) > 0);
    assert_eq!(far(&r), 0);
}

/// `rotary_along_x` on the shaft after `rotary_rough` with `f6` in the
/// same Setup: the in-process stock the rough left.
fn rotary_after_rough(tool_id: &str) -> Generated {
    use fluut_cam::stock::{LayeredStock, Profile};
    let g = shaft();
    let rough_t = tp(
        "rotary_rough",
        "f6",
        "[passes]\nstock_to_leave = 0.3\nradial_step_down = 3\n",
    );
    let rough_tool = tool("f6");
    let info = RotaryInfo {
        stock_radius: 17.0,
        stock_x: (-1.0, 81.0),
        model_x: (0.0, 80.0),
        machine_axis: Some(RotaryAxisInfo {
            continuous: true,
            unwind: false,
            reversed: false,
            limits_deg: None,
        }),
    };
    let env = HeightEnv {
        setup_clearance: 25.0,
        stock_top: 17.0,
        stock_bottom: 0.0,
        model_top: 15.0,
        model_bottom: 8.0,
        selection: None,
        picked: Default::default(),
    };
    let rough = calculate(&StrategyInput {
        setup_kind: SetupKind::Rotary,
        env: env.clone(),
        rotary: Some(info),
        ..input(&g, &rough_t, &rough_tool, None)
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let mut stock = LayeredStock::cylindrical(17.0, -1.0, 81.0);
    stock.carve(&rough.result, &Profile::of(&rough_tool));
    let t = tp("rotary_along_x", tool_id, "[passes]\nstepover_deg = 5\n");
    let tl = tool(tool_id);
    calculate(&StrategyInput {
        setup_kind: SetupKind::Rotary,
        env,
        rotary: Some(info),
        in_process: Some(&stock),
        ..input(&g, &t, &tl, None)
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_rotary_toolpath_sees_the_rough_before_it() {
    // After the rough the Ø16 part holds 0.3 mm of stock: the 5 mm
    // stick-out clears it there, so far more is cut than against the uncut
    // cylinder, and never more than against the model alone.
    let model_only = rotary("f6-short", 0.0);
    let uncut = rotary("f6-short", 17.0);
    let r = rotary_after_rough("f6-short");
    let (a, b, c) = (cut_length(&uncut), cut_length(&r), cut_length(&model_only));
    assert!(b > a + 100.0, "{a} {b} {c}");
    assert!(b <= c + 1e-6, "{a} {b} {c}");
    // Along the Ø16 part, more than the holder's radius from the rough's
    // leftovers beside the square (X 55 to 58), nothing more is left out
    // than against the model alone.
    let mid = |r: &Generated| -> f64 {
        cuts(r)
            .into_iter()
            .map(|s| {
                // The share of the move with X in 70 to 75.
                let (p, q) = (s.start().unwrap().xyz.x(), s.end().unwrap().xyz.x());
                let (lo, hi) = (p.min(q), p.max(q));
                if hi <= lo {
                    return if (70.0..=75.0).contains(&lo) {
                        s.length()
                    } else {
                        0.0
                    };
                }
                let inside = (hi.min(75.0) - lo.max(70.0)).max(0.0);
                s.length() * inside / (hi - lo)
            })
            .sum()
    };
    assert!(
        (mid(&r) - mid(&model_only)).abs() < 1e-6,
        "{} {}",
        mid(&r),
        mid(&model_only)
    );
    assert!(mid(&uncut) < mid(&model_only));
}

/// As [`finish`], with the in-process stock `s` (a toolpath that reads the
/// stock left by the earlier toolpaths of its Setup).
fn finish_after(tool_id: &str, s: &fluut_cam::stock::LayeredStock) -> Generated {
    let g = pocket();
    let t = tp("parallel", tool_id, "");
    let tl = tool(tool_id);
    let i = StrategyInput {
        stock: stock_above(),
        in_process: Some(s),
        ..input(&g, &t, &tl, None)
    };
    calculate(&i).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_in_process_stock_counts_what_earlier_toolpaths_cut() {
    use fluut_cam::Region2;
    use fluut_cam::stock::LayeredStock;
    // Uncut: the same as the stock box, 40 mm needed (trimmed).
    let uncut = LayeredStock::planar(&stock_above().unwrap());
    let r = finish_after("over-model", &uncut);
    let w = trimmed(&r);
    assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
    assert!(
        w[0].ends_with("a stick-out (overall length) of at least 40.0 mm would clear it"),
        "{}",
        w[0]
    );
    assert_eq!(r.result, finish_in("over-model", stock_above()).result);
    // Faced down to the model's top and the pocket cleared to its floor by
    // earlier toolpaths: 35 mm out now clears everything.
    let mut cut = uncut.clone();
    cut.remove_swept(40.0, &Region2::rect(-2.0, -2.0, 62.0, 62.0));
    cut.remove_swept(10.0, &Region2::rect(15.0, 15.0, 45.0, 45.0));
    let plain = finish_after("plain", &cut);
    let r = finish_after("over-model", &cut);
    assert!(trimmed(&r).is_empty(), "{:?}", r.diagnostics);
    assert_eq!(r.result, plain.result);
}

#[test]
fn a_finishing_toolpath_before_counts_too() {
    use fluut_cam::stock::{LayeredStock, Profile};
    // A first parallel finish with no holder cuts the stock above the
    // model; the second, with 35 mm out, then clears everything.
    let first = finish_in("plain", stock_above());
    let mut s = LayeredStock::planar(&stock_above().unwrap());
    s.carve(&first.result, &Profile::of(&tool("plain")));
    let r = finish_after("over-model", &s);
    assert!(trimmed(&r).is_empty(), "{:?}", r.diagnostics);
    assert_eq!(r.result.passes().len(), first.result.passes().len());
}

#[test]
fn a_toolpath_s_own_earlier_levels_count() {
    // 3-D pocket roughing in the block with the holder 20 mm out: on the
    // pocket floor (Z 10) the holder is 10 mm below the block's top, over
    // material the toolpath's own upper levels took out. The middle of the
    // floor is still cut; only the walls (the model) trim it.
    let g = pocket();
    let t = tp(
        "pocket_3d",
        "f6-20",
        "[passes]\nstep_down = 5\nstock_to_leave = 0.2\n",
    );
    let tl = tool("f6-20");
    let block = fluut_geom::Aabb3 {
        min: fluut_geom::Point3::new(0.0, 0.0, 0.0),
        max: fluut_geom::Point3::new(60.0, 60.0, 40.0),
    };
    let r = calculate(&StrategyInput {
        stock: Some(block),
        ..input(&g, &t, &tl, None)
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let floor = cut_ends(&r)
        .into_iter()
        .filter(|p| in_pocket(p) && p.xyz.z() < 11.0 && to_top(p.xyz.x(), p.xyz.y()) > 11.0)
        .count();
    assert!(floor > 0, "{:?}", r.diagnostics);
    for d in trimmed(&r) {
        assert!(!d.starts_with("the holder would touch the stock"), "{d}");
    }
}

// ── Bridges over the gaps (#92) ────────────────────────────────────────

/// The moves across the gaps: horizontal rapids of the link passes below
/// `below` (the type's own links stay above the material top), with their
/// index in `segments()`.
fn bridges(r: &Generated, below: f64) -> Vec<(usize, fluut_path::AxisPos, fluut_path::AxisPos)> {
    let mut out = Vec::new();
    let mut i = 0;
    for p in r.result.passes() {
        for s in &p.segments {
            if p.kind == PassKind::Link
                && s.motion().is_some_and(|m| m.motion == Motion::Rapid)
                && let (Some(a), Some(b)) = (s.start(), s.end())
                && a.xyz.z() == b.xyz.z()
                && a.xyz.z() < below
            {
                out.push((i, *a, *b));
            }
            i += 1;
        }
    }
    out
}

/// The highest point of the deep pocket within `r` of the XY segment
/// `a`–`b` (both inside the block): the top (Z 40) when it comes within
/// `r` of the pocket's edge, else the floor (Z 10). The distance to the
/// edge is concave inside the pocket, so its least is at an end.
fn pocket_top_near(a: &fluut_path::AxisPos, b: &fluut_path::AxisPos, r: f64) -> f64 {
    let d = |p: &fluut_path::AxisPos| {
        if in_pocket(p) {
            to_top(p.xyz.x(), p.xyz.y())
        } else {
            0.0
        }
    };
    if d(a).min(d(b)) < r { 40.0 } else { 10.0 }
}

/// The lowest tip of a ball of radius `rb` over the deep pocket along the
/// XY segment `a`–`b`: over the top or the edge where it comes within
/// `rb` of it, else on the floor.
fn ball_over_pocket(a: &fluut_path::AxisPos, b: &fluut_path::AxisPos, rb: f64) -> f64 {
    let d = |p: &fluut_path::AxisPos| {
        if in_pocket(p) {
            to_top(p.xyz.x(), p.xyz.y())
        } else {
            0.0
        }
    };
    let d = d(a).min(d(b));
    if d < rb {
        40.0 - rb + (rb * rb - d * d).sqrt()
    } else {
        10.0
    }
}

#[test]
fn gaps_are_bridged_only_as_high_as_the_tool_needs() {
    // The holder (Ø20 from 20 mm up) is trimmed near the walls; between
    // the pieces the tool now crosses at the height the holder and the
    // ball need over the pocket, not at the top (Z 60).
    let r = finish("short");
    let top = r.result.stats().bounds.max.z();
    let low = bridges(&r, 40.0);
    assert!(!low.is_empty(), "no bridge below the model's top");
    for (_, a, b) in &low {
        let z = a.xyz.z();
        assert!(
            pocket_top_near(a, b, 10.0) <= z + 20.0 + 1e-3,
            "holder: {a:?} {b:?}"
        );
        assert!(
            ball_over_pocket(a, b, 2.98) <= z + 1e-3,
            "cutter: {a:?} {b:?}"
        );
    }
    // Still up to the top only where nothing lower clears: the start and
    // end are unchanged, and no plunge starts above the top.
    let segs: Vec<&Segment> = r.result.segments().collect();
    assert_eq!(segs.first().unwrap().start().unwrap().xyz.z(), top);
    assert_eq!(segs.last().unwrap().end().unwrap().xyz.z(), top);
    // Up and down to the top for each of them would be far longer.
    let saved: f64 = low.iter().map(|(_, a, _)| 2.0 * (top - a.xyz.z())).sum();
    assert!(saved > 100.0, "{saved}");
}

/// Checks every bridge of `r` below `below` against the stock `map` as the
/// moves before it left it, for the cutter (radius `rc`) and the holder
/// (radius `rh` from `bottom` up); returns how many it checked.
fn bridges_clear_the_stock(
    r: &Generated,
    tool: &Tool,
    (mut map, layers): (
        fluut_cam::stock::TopMap,
        Option<&fluut_cam::stock::LayeredStock>,
    ),
    below: f64,
    (rc, rh, bottom): (f64, f64, f64),
) -> usize {
    use fluut_cam::stock::{MapKind, Profile};
    let profile = Profile::of(tool);
    let segs: Vec<&Segment> = r.result.segments().collect();
    let list = bridges(r, below);
    let mut done = 0;
    for &(i, a, b) in &list {
        map.carve(segs[done..i].iter().copied(), &profile);
        done = i;
        let z = a.xyz.z();
        for (rad, bot) in [(rc, 0.0), (rh, bottom)] {
            let t = if map.kind == MapKind::Cylindrical {
                // The stock under the part at 200 steps of the move, turned
                // by the A there.
                (0..=200)
                    .filter_map(|k| {
                        let t = f64::from(k) / 200.0;
                        let p = a.xyz.lerp(b.xyz, t);
                        let deg = a.a.unwrap() + t * (b.a.unwrap() - a.a.unwrap());
                        map.machine_top(p.x(), p.y(), rad - 1e-3, deg)
                    })
                    .reduce(f64::max)
            } else {
                let p = |q: &fluut_path::AxisPos| fluut_geom::Point2::new(q.xyz.x(), q.xyz.y());
                let m = map.top_along(p(&a), p(&b), rad - 1e-3);
                match layers {
                    Some(l) => m.and_then(|m| {
                        l.layers_top_along(p(&a), p(&b), rad - 1e-3)
                            .map(|t| t.min(m))
                    }),
                    None => m,
                }
            };
            if let Some(t) = t {
                assert!(t <= z + bot + 1e-3, "{a:?} {b:?}: stock {t} radius {rad}");
            }
        }
    }
    list.len()
}

#[test]
fn bridges_clear_the_stock_as_it_is_cut() {
    use fluut_cam::Region2;
    use fluut_cam::stock::{LayeredStock, TopMap};
    // 35 mm out clears the model but not the uncut stock up to Z 50: every
    // move across a gap is above what the passes before it left. (The
    // Setup's heights know of that stock, so the type's own links are above
    // it too.)
    let g = pocket();
    let t = tp("parallel", "over-model", "");
    let tl = tool("over-model");
    let b = stock_above().unwrap();
    let r = calculate(&StrategyInput {
        stock: Some(b),
        env: HeightEnv {
            setup_clearance: 70.0,
            stock_top: 50.0,
            ..env(&g)
        },
        ..input(&g, &t, &tl, None)
    })
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(trimmed(&r).len(), 1, "{:?}", r.diagnostics);
    let top = r.result.stats().bounds.max.z();
    let map = TopMap::planar(b.min.x(), b.min.y(), b.max.x(), b.max.y(), b.max.z());
    let n = bridges_clear_the_stock(&r, &tl, (map, None), top, (2.98, 10.0, 35.0));
    assert!(n > 0, "no move across below the top");
    for (_, a, b) in bridges(&r, top) {
        let z = a.xyz.z();
        assert!(pocket_top_near(&a, &b, 10.0) <= z + 35.0 + 1e-3);
        assert!(ball_over_pocket(&a, &b, 2.98) <= z + 1e-3);
    }
    // 20 mm out after earlier toolpaths faced the block to the model's top
    // and cleared the pocket: the model trims it, and the bridges in the
    // pocket stay below its top. That stock is the pocket's own shape, so
    // the pocket's heights check the bridges against it too.
    let mut cut = LayeredStock::planar(&b);
    cut.remove_swept(40.0, &Region2::rect(-2.0, -2.0, 62.0, 62.0));
    cut.remove_swept(10.0, &Region2::rect(15.0, 15.0, 45.0, 45.0));
    let r = finish_after("short", &cut);
    assert_eq!(trimmed(&r).len(), 1, "{:?}", r.diagnostics);
    let low = bridges(&r, 40.0);
    assert!(!low.is_empty(), "no bridge below the model's top");
    for (_, a, b) in low {
        let z = a.xyz.z();
        assert!(
            pocket_top_near(&a, &b, 10.0) <= z + 20.0 + 1e-3,
            "{a:?} {b:?}"
        );
        assert!(pocket_top_near(&a, &b, 2.98) <= z + 1e-3, "{a:?} {b:?}");
    }
}

/// The highest point of the test shaft in the machine frame that a part
/// of radius `rho` comes within reach of along X on the move from `a` to
/// `b`, at the A the move has there (sampled finely along the move): the
/// Ø30 and Ø16 parts at their radius, the square at the height of its
/// corner nearest the top, `10·(|cos A| + |sin A|)`. A point beside the
/// part counts as under it, as the bridges count it.
fn shaft_top_along(a: &fluut_path::AxisPos, b: &fluut_path::AxisPos, rho: f64) -> f64 {
    let n = 4000;
    let mut m = f64::NEG_INFINITY;
    for k in 0..=n {
        let t = k as f64 / n as f64;
        let x = a.xyz.x() + t * (b.xyz.x() - a.xyz.x());
        let deg = a.a.unwrap() + t * (b.a.unwrap() - a.a.unwrap());
        let (s, c) = libm::sincos(deg.to_radians());
        for (x0, x1, top) in [
            (0.0, 30.0, 15.0),
            (30.0, 55.0, 10.0 * (s.abs() + c.abs())),
            (55.0, 80.0, 8.0),
        ] {
            if x + rho >= x0 && x - rho <= x1 {
                m = m.max(top);
            }
        }
    }
    m
}

/// What the bridges counted before #97: the largest radius of the box of
/// each face and edge of the test shaft within `r` of X `x0` to `x1`, at
/// every angle: a round face's box reaches √2 times its radius.
fn shaft_box_radius_near(x0: f64, x1: f64, r: f64) -> f64 {
    let (lo, hi) = (x0.min(x1) - r, x0.max(x1) + r);
    let mut m = f64::NEG_INFINITY;
    for (a, b, rad) in [
        (0.0, 30.0, 450f64.sqrt()),
        (30.0, 55.0, 200f64.sqrt()),
        (55.0, 80.0, 128f64.sqrt()),
    ] {
        if hi >= a && lo <= b {
            m = m.max(rad);
        }
    }
    m
}

/// The move across the gap at `i` in `segs` (see [`bridges`]): the heights
/// of the gap's ends, where the tool goes up from and plunges back to.
fn gap_ends(segs: &[&Segment], i: usize) -> (f64, f64) {
    let up = segs[i].start().unwrap();
    let from = match segs[i - 1].motion() {
        Some(m) if m.motion == Motion::Retract && segs[i - 1].end().unwrap().same_bits(up) => {
            segs[i - 1].start().unwrap().xyz.z()
        }
        _ => up.xyz.z(),
    };
    let to = segs[i + 1..]
        .iter()
        .find(|s| s.motion().is_some_and(|m| m.motion != Motion::Rapid))
        .map_or(up.xyz.z(), |s| s.end().unwrap().xyz.z());
    (from, to)
}

#[test]
fn rotary_bridges_come_down_to_the_true_need() {
    // The 5 mm stick-out (Ø20 holder) over the shaft, model only. Every
    // move across a gap is the safety distance (1 mm) above what the
    // cutter (radius 3, less 0.02) and the holder (radius 10, from 5 mm up)
    // need along it at the A it turns through, within 0.05 mm, unless an
    // end of the gap is higher; never below it. Over the round parts that
    // is their true radius, not the √2 times as much their boxes reach.
    let r = rotary("f6-short", 0.0);
    let segs: Vec<&Segment> = r.result.segments().collect();
    let low = bridges(&r, 20.0);
    assert!(!low.is_empty(), "no bridge below the type's links");
    let mut lower = 0;
    for &(i, a, b) in &low {
        let z = a.xyz.z();
        let need = shaft_top_along(&a, &b, 2.98).max(shaft_top_along(&a, &b, 10.0) - 5.0);
        assert!(z >= need + 1.0 - 1e-9, "below the need {need}: {a:?} {b:?}");
        let (from, to) = gap_ends(&segs, i);
        assert!(
            z <= (need + 1.0).max(from).max(to) + 0.05,
            "above the need {need} (ends {from}, {to}): {a:?} {b:?}"
        );
        let (x0, x1) = (a.xyz.x(), b.xyz.x());
        let before = shaft_box_radius_near(x0, x1, 2.98)
            .max(shaft_box_radius_near(x0, x1, 10.0) - 5.0)
            + 1.0;
        assert!(z <= before + 1e-9, "{a:?} {b:?}");
        if z < before - 1.0 {
            lower += 1;
        }
    }
    assert!(lower * 2 > low.len(), "{lower} of {} lower", low.len());
}

#[test]
fn rotary_gaps_are_bridged_below_the_clearance_radius() {
    // The 5 mm stick-out over the Ø16 part: the tool goes out only as far
    // as the holder needs over the square's corners, A turning across.
    // The type's own links are at radius 22.
    let r = rotary("f6-short", 0.0);
    let low = bridges(&r, 20.0);
    assert!(!low.is_empty(), "no bridge below the type's links");
    for (_, a, b) in &low {
        let z = a.xyz.z();
        assert!(
            shaft_top_along(a, b, 10.0) <= z + 5.0 + 1e-3,
            "holder: {a:?} {b:?}"
        );
        assert!(
            shaft_top_along(a, b, 3.0) <= z + 1e-3,
            "cutter: {a:?} {b:?}"
        );
    }
    // Against the uncut Ø34 cylinder too, as the passes before each bridge
    // left it.
    let r = rotary("f6-short", 17.0);
    let map = fluut_cam::stock::TopMap::cylindrical(17.0, -1.0, 81.0);
    let n = bridges_clear_the_stock(&r, &tool("f6-short"), (map, None), 20.0, (2.98, 10.0, 5.0));
    assert!(n > 0, "no bridge below the type's links");
    for (_, a, b) in bridges(&r, 20.0) {
        let z = a.xyz.z();
        assert!(shaft_top_along(&a, &b, 10.0) <= z + 5.0 + 1e-3);
    }
}

/// The highest place a plunge starts.
fn highest_plunge(r: &Generated) -> f64 {
    r.result
        .segments()
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Plunge))
        .map(|s| s.start().unwrap().xyz.z())
        .fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn after_a_bridge_the_tool_plunges_no_higher_than_the_type_does() {
    // Against the uncut Ø34 cylinder the type rapids down to the stock's
    // radius and feeds from there; after a bridge the tool rapids down as
    // far, not only to the safety distance above the stock.
    let plain = rotary("f6", 17.0);
    let r = rotary("f6-short", 17.0);
    assert!(!trimmed(&r).is_empty());
    let (p, q) = (highest_plunge(&plain), highest_plunge(&r));
    assert!(q <= p + 1e-6, "{q} above {p}");
}

// ── Bridges beside a feature of a rotary part (#104) ───────────────────

/// The highest point of the finned bar under a part of radius `rho` on the
/// move from `a` to `b`: at 400 steps of it, the fin's cross-section (Y
/// ±1.5, Z 0 to 30) turned by the A there and cut to as far as the part
/// reaches along Y at the fin's distance along X, and the Ø16 bar. With
/// `beside`, the fin counts wherever it is along Y, as before #104.
fn finned_top_along(
    a: &fluut_path::AxisPos,
    b: &fluut_path::AxisPos,
    rho: f64,
    beside: bool,
) -> f64 {
    let mut m = 8.0f64;
    for k in 0..=400 {
        let t = f64::from(k) / 400.0;
        let p = a.xyz.lerp(b.xyz, t);
        let deg = a.a.unwrap() + t * (b.a.unwrap() - a.a.unwrap());
        let dx = (30.0 - p.x()).max(p.x() - 50.0).max(0.0);
        if dx > rho {
            continue;
        }
        let w = if beside {
            f64::INFINITY
        } else {
            (rho * rho - dx * dx).sqrt()
        };
        let (s, c) = libm::sincos(deg.to_radians());
        let turned = |(y, z): (f64, f64)| (y * c - z * s, y * s + z * c);
        let ring = [(-1.5, 0.0), (1.5, 0.0), (1.5, 30.0), (-1.5, 30.0)].map(turned);
        for i in 0..4 {
            let ((y0, z0), (y1, z1)) = (ring[i], ring[(i + 1) % 4]);
            for (y, z) in [(y0, z0), (y1, z1)] {
                if y.abs() <= w {
                    m = m.max(z);
                }
            }
            for e in [-w, w] {
                if (y0 - e) * (y1 - e) < 0.0 {
                    m = m.max(z0 + (e - y0) / (y1 - y0) * (z1 - z0));
                }
            }
        }
    }
    m
}

/// `rotary_along_x` with `tool_id` on the finned bar, every 5°, with the
/// in-process stock `s` or no stock.
fn finned(tool_id: &str, s: Option<&fluut_cam::stock::LayeredStock>) -> Generated {
    let mut g = SetupGeometry { bodies: Vec::new() };
    for (i, text) in step::finned_bar().iter().enumerate() {
        for mut b in along_x(load(text)).bodies {
            b.id = format!("{}-{i}", b.id);
            g.bodies.push(b);
        }
    }
    let t = tp("rotary_along_x", tool_id, "[passes]\nstepover_deg = 5\n");
    let tl = tool(tool_id);
    calculate(&StrategyInput {
        setup_kind: SetupKind::Rotary,
        env: HeightEnv {
            setup_clearance: 45.0,
            stock_top: 32.0,
            stock_bottom: 0.0,
            model_top: 30.0,
            model_bottom: 8.0,
            selection: None,
            picked: Default::default(),
        },
        rotary: Some(RotaryInfo {
            stock_radius: if s.is_some() { 32.0 } else { 0.0 },
            stock_x: (-1.0, 81.0),
            model_x: (0.0, 80.0),
            machine_axis: Some(RotaryAxisInfo {
                continuous: true,
                unwind: false,
                reversed: false,
                limits_deg: None,
            }),
        }),
        in_process: s,
        ..input(&g, &t, &tl, None)
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_rotary_bridge_beside_a_fin_stays_beside_it() {
    use fluut_cam::stock::{LayeredStock, Profile};
    // The holder (Ø20, 5 mm up) meets the fin where it leans over beside
    // the cutter, and the pieces of the pass before and after it are joined
    // by a move past the fin: it is only as high as the holder needs where
    // it reaches the fin, not as high as the fin's tip, which is beside it.
    let need = |a: &fluut_path::AxisPos, b: &fluut_path::AxisPos, beside: bool| {
        finned_top_along(a, b, 2.98, beside).max(finned_top_along(a, b, 10.0, beside) - 5.0)
    };
    // (The type's own links are at radius 37.)
    let check = |r: &Generated, exact: bool| -> f64 {
        assert!(!trimmed(r).is_empty());
        let segs: Vec<&Segment> = r.result.segments().collect();
        let mut most = 0.0f64;
        for (i, a, b) in bridges(r, 36.9) {
            let z = a.xyz.z();
            let true_need = need(&a, &b, false);
            assert!(
                z >= true_need + 1.0 - 1e-6,
                "below the need {true_need}: {a:?} {b:?}"
            );
            let (from, to) = gap_ends(&segs, i);
            let ends = (true_need + 1.0).max(from).max(to);
            // What the bridge was when the fin counted wherever it is in Y.
            let before = (need(&a, &b, true) + 1.0).max(from).max(to).min(45.0);
            if exact {
                assert!(z <= ends + 0.05, "above the need {ends}: {a:?} {b:?}");
                assert!(z <= before + 1e-9, "above {before}: {a:?} {b:?}");
            }
            most = most.max(before - z);
        }
        most
    };
    // The model alone.
    let r = finned("f6-short", None);
    let most = check(&r, true);
    assert!(most > 10.0, "{most} lower at most");
    // After the same toolpath with no holder: the stock it left has the fin
    // too, and is beside the tool as the fin is.
    let mut s = LayeredStock::cylindrical(32.0, -1.0, 81.0);
    s.carve(&finned("f6", None).result, &Profile::of(&tool("f6")));
    let r = finned("f6-short", Some(&s));
    let most = check(&r, false);
    assert!(most > 10.0, "{most} lower at most");
    let map = s.map().unwrap().clone();
    let n = bridges_clear_the_stock(&r, &tool("f6-short"), (map, None), 36.9, (2.98, 10.0, 5.0));
    assert!(n > 0);
}

/// With `control` compensation a pass cannot be cut up: after a gap the
/// control would put the tool down on the edge (#156).
#[test]
fn a_pass_that_the_control_offsets_is_not_cut_up() {
    let g = pocket();
    let floor = fluut_cam::geometry::face_id(&g.bodies[0].id, 10);
    let run = |tool_id: &str, comp: &str| {
        let t = support::finish::tp(
            "contour_2d",
            tool_id,
            &format!(
                "[geometry]\ndrive_curves = [{{ face = \"{floor}\" }}]\n\
                 [passes]\nside = \"inside\"\nstep_down = 40\ncompensation = \"{comp}\"\n\
                 start_points = [[30, 15, 0]]\n[linking]\n\
                 lead_in = {{ kind = \"arc\", radius = 4, length = 4 }}\n"
            ),
        );
        let tl = tool(tool_id);
        calculate(&input(&g, &t, &tl, None))
    };
    assert_eq!(trimmed(&run("f6-20", "computer").unwrap()).len(), 1);
    assert!(run("f6-long", "control").is_ok());
    let Err(CamError::Invalid(d)) = run("f6-20", "control") else {
        panic!("expected an error");
    };
    let errors: Vec<_> = d.iter().filter(|d| d.is_error()).collect();
    assert_eq!(errors.len(), 1, "{d:?}");
    assert_eq!(errors[0].code, "cam.collision.compensation");
    assert_eq!(errors[0].toolpath.as_deref(), Some("t"));
    assert!(d.iter().any(|d| d.code == "cam.collision.trimmed"));
}

/// The holder is beside the path with `control`, as the tool is (#197): it
/// meets a wall that it would clear with the tool on the path.
#[test]
fn a_holder_meets_a_wall_beside_a_path_that_the_control_offsets() {
    // An edge along X, and a tall block beside its middle; the holder has a
    // radius of 10 mm and the tool one of 3 mm.
    let run = |gap: f64, comp: &str| {
        let mut w = step::Writer::new([0.0; 3]);
        let p = step::Profile::rect(35.0, gap, 45.0, gap + 10.0);
        w.walls(&p, 0.0, 40.0, true);
        w.cap(&p, &[], 0.0, false);
        w.cap(&p, &[], 40.0, true);
        let mut g = load(&w.finish("wall"));
        let edge = fluut_topo::WireCurve {
            curve: fluut_geom::Curve3::line(
                fluut_geom::Point3::new(0.0, 0.0, 0.0),
                fluut_geom::UnitVec3::X,
            ),
            range: fluut_geom::Interval { lo: 0.0, hi: 80.0 },
        };
        g.bodies.push(fluut_cam::geometry::SetupBody {
            id: "b-w".into(),
            geom: fluut_cam::geometry::BodyGeom::Wire(fluut_topo::WireBody {
                lost: Vec::new(),
                looks: Vec::new(),
                numbers: Vec::new(),
                name: "w".into(),
                tol_model: 1e-6,
                curves: vec![edge],
            }),
        });
        let t = support::finish::tp(
            "contour_2d",
            "f6-20",
            &format!(
                "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n\
                 [heights]\ntop = {{ ref = \"model_bottom\", offset = 11 }}\n\
                 bottom = {{ ref = \"model_bottom\", offset = 10 }}\n\
                 [passes]\nside = \"left\"\nstep_down = 5\ncompensation = \"{comp}\"\n[linking]\n\
                 lead_in = {{ kind = \"arc\", radius = 4, length = 4 }}\n\
                 lead_out = {{ kind = \"arc\", radius = 4, length = 4 }}\n"
            ),
        );
        let tl = tool("f6-20");
        match calculate(&input(&g, &t, &tl, None)) {
            Ok(r) => !trimmed(&r).is_empty(),
            Err(CamError::Invalid(d)) => {
                let e: Vec<_> = d.iter().filter(|d| d.is_error()).collect();
                assert_eq!(e.len(), 1, "{e:?}");
                assert_eq!(e[0].code, "cam.collision.compensation");
                true
            }
            Err(e) => panic!("{e:?}"),
        }
    };
    for (gap, met) in [(9.0, true), (11.5, true), (14.0, false)] {
        for comp in ["computer", "control"] {
            assert_eq!(run(gap, comp), met, "{comp}, the wall at {gap} mm");
        }
    }
}
