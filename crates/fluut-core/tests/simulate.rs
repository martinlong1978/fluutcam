// SPDX-License-Identifier: MIT OR Apache-2.0

//! Simulation through the session (D11) on the `block` reference project.

use fluut_core::fluut_sim::{Check, Monitor, Part, TurnedPart, quarter};
use fluut_core::{NodeId, Session, SimSettings, Targets};
use fluut_model::params::{HeightSpec, Num, PValue};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn block() -> Session {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects/block/block.fluut");
    Session::open(&p, &[]).unwrap()
}

fn set(s: &mut Session, tp: &str, path: &str, v: PValue) {
    s.project
        .toolpath_mut(tp)
        .unwrap()
        .params
        .set(path, Some(v))
        .unwrap();
}

fn coarse() -> SimSettings {
    SimSettings {
        error: 0.25,
        ..SimSettings::default()
    }
}

#[test]
fn simulation_node_follows_results_feeds_and_tools() {
    let mut s = block();
    let sim = NodeId::Simulation("s1".into());
    let g0 = s.graph();
    assert!(g0.hash(&sim).is_some());
    // Not a simulation input: the project name.
    s.project.name = "Other".into();
    assert!(!s.graph().changed(&g0).contains(&sim));
    // A result input, a feed and the tool all are.
    set(
        &mut s,
        "t1",
        "passes.stepover",
        PValue::Num(Num::float(2.0)),
    );
    let g1 = s.graph();
    assert!(g1.changed(&g0).contains(&sim));
    set(
        &mut s,
        "t2",
        "tool_params.feed.cut",
        PValue::Num(Num::int(1500)),
    );
    let g2 = s.graph();
    assert_eq!(
        g2.changed(&g1),
        [NodeId::Post("t2".into()), sim.clone()],
        "a feed changes the timeline only"
    );
    s.project.toolpath_mut("t1").unwrap().enabled = Some(false);
    assert!(s.graph().changed(&g2).contains(&sim));
}

#[test]
fn simulate_block_finds_no_errors_and_caches() {
    let mut s = block();
    let st = coarse();
    let err = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap_err();
    assert_eq!(err[0].code, "sim.result.missing");
    s.calculate(&Targets::All);
    let r = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    // The pockets leave stock on the walls: no gouge. The floor raster
    // (t2) used to rapid down to 2 mm above its floor next to the walls,
    // through the 0.2 mm that t1 left on them; it now feeds below the stock
    // top.
    assert!(r.sim.findings.is_empty(), "{:?}", r.sim.findings);
    let rest = r.sim.rest.unwrap();
    assert!(rest.on_part > 0.0 && rest.max >= 0.1, "{rest:?}");
    // The timeline is the sum of the toolpaths' estimates.
    let total: f64 = ["t1", "t2", "t3"]
        .iter()
        .map(|t| s.time_estimate(t).unwrap())
        .sum();
    assert!((r.sim.duration() - total).abs() < 1e-6 * total);
    assert_eq!(r.sim.toolpaths.len(), 3);
    // Cached until an input changes.
    let again = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    assert!(Arc::ptr_eq(&r, &again));
    assert!(s.simulation("s1", &SimSettings::default()).is_none());
    set(
        &mut s,
        "t2",
        "tool_params.feed.cut",
        PValue::Num(Num::int(1500)),
    );
    assert!(s.simulation("s1", &st).is_none());
}

#[test]
fn deliberate_gouge_is_found_on_its_toolpath() {
    let mut s = block();
    // The raster floor pass runs 0.5 mm below the pocket floor.
    set(
        &mut s,
        "t2",
        "heights.bottom",
        PValue::Height(HeightSpec::new("selection", -0.5)),
    );
    let rep = s.calculate(&Targets::All);
    assert!(
        rep.iter().all(|r| r.stats.is_some()),
        "{:?}",
        rep.iter().map(|r| &r.diagnostics).collect::<Vec<_>>()
    );
    let r = s
        .simulate("s1", &coarse(), &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let g: Vec<_> = r
        .sim
        .findings
        .iter()
        .filter(|f| f.check == Check::Gouge)
        .collect();
    assert!(!g.is_empty());
    assert!(g.iter().all(|f| r.sim.toolpaths[f.toolpath].id == "t2"));
    assert!(g.iter().all(|f| (f.depth - 0.5).abs() < 0.05), "{g:?}");
    let d = r
        .diagnostics
        .iter()
        .find(|d| d.code == "sim.gouge")
        .unwrap();
    assert_eq!(d.toolpath.as_deref(), Some("t2"));
    assert!(d.is_error());
    // Many gouges of one toolpath are one diagnostic, with their count
    // and the first places (#32).
    assert!(g.len() > fluut_core::sim::GROUP_PLACES, "{}", g.len());
    let all: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.code == "sim.gouge")
        .collect();
    assert_eq!(all.len(), 1, "{all:?}");
    let more = g.len() - fluut_core::sim::GROUP_PLACES;
    assert!(
        d.message.starts_with("gouges the part by up to 0.")
            && d.message
                .contains(&format!(" mm: {} places: segment ", g.len()))
            && d.message.ends_with(&format!("; and {more} more")),
        "{}",
        d.message
    );
    assert_eq!(
        d.message.matches("segment ").count(),
        fluut_core::sim::GROUP_PLACES
    );
}

fn shaft_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/shaft")
}

/// The `shaft` reference project with `extra` appended, in a folder of its
/// own.
fn shaft_with(name: &str, extra: &str) -> Session {
    shaft_edited(name, |t| t + extra)
}

/// The `shaft` reference project with its file text changed by `edit`, in
/// a folder of its own.
fn shaft_edited(name: &str, edit: impl FnOnce(String) -> String) -> Session {
    let src = shaft_dir();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["tools", "machines", "posts"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
        for e in std::fs::read_dir(src.join(sub)).unwrap() {
            let e = e.unwrap();
            std::fs::copy(e.path(), dir.join(sub).join(e.file_name())).unwrap();
        }
    }
    std::fs::copy(src.join("shaft.step"), dir.join("shaft.step")).unwrap();
    let text = edit(std::fs::read_to_string(src.join("shaft.fluut")).unwrap());
    std::fs::write(dir.join("shaft.fluut"), text).unwrap();
    Session::open(&dir.join("shaft.fluut"), &[]).unwrap()
}

#[test]
fn a_rotary_setup_simulates_round_its_axis() {
    let mut s = Session::open(&shaft_dir().join("shaft.fluut"), &[]).unwrap();
    s.calculate(&Targets::All);
    // The `manual_nc` stop has no tool: it is skipped, not missing.
    let r = s
        .simulate("s1", &coarse(), &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let sim = &r.sim;
    assert_eq!(sim.toolpaths.len(), 4);
    // The stock is the Setup's cylinder of radius 17 on X.
    assert!(matches!(
        sim.stock,
        fluut_core::fluut_sim::Stock::Cylinder { radius, .. } if radius == 17.0
    ));
    // Roughing leaves 0.3 mm and the finishes follow the part: no gouge,
    // no holder or rapid finding.
    assert!(
        sim.findings.iter().all(|f| f.check == Check::FluteLength),
        "{:?}",
        r.diagnostics
    );
    let rest = sim.rest.unwrap();
    assert!(rest.on_part > 0.0, "{rest:?}");
    assert!(sim.radial.is_some() && sim.part.is_none() && sim.has_part());
    // Material came off all round, and none is left beyond the stock.
    let v0 = sim.stock_initial().volumes()[2];
    let v1 = sim.stock_final().volumes()[2];
    assert!(v1 < 0.8 * v0, "{v0} {v1}");
    let (reach, _) = sim.stock_final().reach().unwrap();
    assert!(reach <= 17.0 + sim.res, "{reach}");
    // The tool plays back in the stock frame: the tips go all round the
    // axis, inside the clearance cylinder.
    let mut quarters = [false; 4];
    for c in &sim.chords {
        let p = c.sweep.p1.tip;
        let r = (p.y * p.y + p.z * p.z).sqrt();
        assert!(r <= 25.0 + 1e-6, "{p:?}");
        if r > 5.0 {
            let k = if p.z >= p.y.abs() {
                0
            } else if p.y >= p.z.abs() {
                1
            } else if -p.z >= p.y.abs() {
                2
            } else {
                3
            };
            quarters[k] = true;
        }
    }
    assert_eq!(quarters, [true; 4]);
}

#[test]
fn the_turned_part_turns_as_the_stock_turns() {
    // The `block` part lies off the X axis of its frame, so a quarter turn
    // one way or the other puts it in different places.
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects/block/block.fluut");
    let s = Session::open(&p, &[]).unwrap();
    let r = fluut_model::setup::resolve_setup(&s.project, "s1").unwrap();
    let f = fluut_core::SetupFrame::new(&r, s.store.bodies().cloned().collect()).unwrap();
    let turning = fluut_core::sim::TurningPart::new(&f.geometry).unwrap();
    let parts: Vec<_> = (0..4)
        .map(|k| turning.turned(k as f64 * std::f64::consts::FRAC_PI_2))
        .collect();
    let b = f.model;
    // A point just under the part's top, turned with it, is under the top
    // of the turned part. (A point on a flat top lies in a plane the
    // turned view sees edge on, so the test point is a little inside.)
    let fits = |part: &dyn Part, q: glam::DVec3| part.top(q.x, q.y).is_some_and(|h| h >= q.z);
    let (mut inside, mut wrong) = (0, 0);
    for i in 1..20 {
        for j in 1..20 {
            // Off the model's seams and symmetry lines.
            let x = b.min.x() + (b.max.x() - b.min.x()) * (f64::from(i) + 0.137) / 20.0;
            let y = b.min.y() + (b.max.y() - b.min.y()) * (f64::from(j) + 0.291) / 20.0;
            let Some(t) = parts[0].top(x, y) else {
                continue;
            };
            let p0 = glam::DVec3::new(x, y, t - 0.05);
            // Inside the part, not under its bottom: the half turn sees the
            // bottom from above.
            if !fits(parts[2].as_ref(), quarter(p0, 2)) {
                continue;
            }
            inside += 1;
            for k in [1, 3] {
                assert!(fits(parts[k].as_ref(), quarter(p0, k)), "{k}: {p0:?}");
            }
            wrong += usize::from(fits(parts[1].as_ref(), quarter(p0, 3)));
        }
    }
    assert!(inside > 100, "{inside}");
    // The other way round does not fit: the test tells them apart.
    assert!(wrong * 2 < inside, "{wrong} of {inside}");
}

/// A clamp that turns with A (#45): under the part at A = 0, so a tool
/// that only checked A = 0 would pass over it; a full turn of the roughing
/// brings it up under the tool.
#[test]
fn a_rotary_turn_brings_a_clamp_to_the_tool() {
    // The Setup `s1` with one clamp from `min` to `max`.
    let with_clamp = |name: &str, min: [f64; 3], max: [f64; 3]| {
        shaft_edited(name, |t| {
            let line = "clearance   = { kind = \"cylinder\", radius = 25 }\n";
            t.replace(
                line,
                &format!(
                    "{line}fixtures    = [{{ kind = \"clamp\", min = {min:?}, max = {max:?} }}]\n"
                ),
            )
        })
    };
    let mut s = with_clamp("sim-rotary-clamp", [10.0, -3.0, -22.0], [12.0, 3.0, -20.0]);
    s.calculate(&Targets::All);
    let r = s
        .simulate("s1", &coarse(), &fluut_core::fluut_sim::Quiet)
        .unwrap();
    let d = r
        .diagnostics
        .iter()
        .find(|d| d.code == "sim.fixture")
        .unwrap_or_else(|| panic!("{:?}", r.diagnostics));
    assert_eq!(d.toolpath.as_deref(), Some("t1"), "{d:?}");
    assert!(d.message.contains("clamp"), "{}", d.message);
    // Beyond the tool's reach along X, it is clear.
    let mut s = with_clamp(
        "sim-rotary-clamp-clear",
        [-20.0, -3.0, -22.0],
        [-15.0, 3.0, -20.0],
    );
    s.calculate(&Targets::All);
    let r = s
        .simulate("s1", &coarse(), &fluut_core::fluut_sim::Quiet)
        .unwrap();
    assert!(
        r.diagnostics.iter().all(|d| d.code != "sim.fixture"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn an_indexed_setup_after_a_rotary_one_starts_from_its_result() {
    let mut s = shaft_with(
        "sim-after-rotary",
        "\n[[setup]]\nid          = \"s2\"\nname        = \"Flats\"\nkind        = \"indexed\"\nbased_on    = \"s1\"\nindex_angle = { mode = \"absolute\", value = 90 }\nstock       = { kind = \"from_previous\" }\n",
    );
    let g0 = s.graph();
    assert!(
        g0.nodes[&NodeId::Simulation("s2".into())]
            .deps
            .contains(&NodeId::Simulation("s1".into()))
    );
    s.calculate(&Targets::All);
    let st = coarse();
    let quiet = fluut_core::fluut_sim::Quiet;
    let r2 = s.simulate("s2", &st, &quiet).unwrap();
    let r1 = s
        .simulation("s1", &st)
        .expect("the rotary parent was simulated first");
    assert!(
        r2.diagnostics.iter().all(|d| d.code != "sim.stock.full"),
        "{:?}",
        r2.diagnostics
    );
    // Turned a quarter into the indexed Setup's frame.
    assert_eq!(
        r2.sim.stock_initial().hash(),
        r1.sim.stock_final().turned_quarter().hash()
    );
}

struct Cancel(AtomicBool);

impl Monitor for Cancel {
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[test]
fn cancelled_simulation_is_not_kept() {
    let mut s = block();
    s.calculate(&Targets::All);
    let err = s
        .simulate("s1", &coarse(), &Cancel(AtomicBool::new(true)))
        .unwrap_err();
    assert_eq!(err[0].code, "sim.cancelled");
    assert!(s.simulation("s1", &coarse()).is_none());
}

#[test]
fn a_child_setup_is_simulated_from_its_parent_stock() {
    // `block` with a second Setup that carries the stock on: its
    // simulation starts from the stock its parent's left, and goes stale
    // with it.
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/block");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sim-child");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    std::fs::copy(src.join("block.step"), dir.join("block.step")).unwrap();
    std::fs::copy(src.join("tools/shop.toml"), dir.join("tools/shop.toml")).unwrap();
    let text = std::fs::read_to_string(src.join("block.fluut")).unwrap()
        + "\n[[setup]]\nid       = \"s2\"\nname     = \"After\"\nbased_on = \"s1\"\nstock    = { kind = \"from_previous\" }\n";
    std::fs::write(dir.join("block.fluut"), text).unwrap();
    let mut s = Session::open(&dir.join("block.fluut"), &[]).unwrap();
    let g0 = s.graph();
    let child = NodeId::Simulation("s2".into());
    assert!(
        g0.nodes[&child]
            .deps
            .contains(&NodeId::Simulation("s1".into()))
    );
    s.calculate(&Targets::All);
    let st = coarse();
    let quiet = fluut_core::fluut_sim::Quiet;
    let r2 = s.simulate("s2", &st, &quiet).unwrap();
    let r1 = s
        .simulation("s1", &st)
        .expect("the parent was simulated first");
    assert_eq!(r2.sim.stock_initial().hash(), r1.sim.stock_final().hash());
    assert!(r2.diagnostics.iter().all(|d| d.code != "sim.stock.full"));
    set(
        &mut s,
        "t1",
        "passes.stepover",
        PValue::Num(Num::float(2.0)),
    );
    assert!(s.graph().changed(&g0).contains(&child));
}

/// The reference project `name` with `from` in its STEP file changed to `with`,
/// in the folder `to`.
fn edited(name: &str, to: &str, (from, with): (&str, &str)) -> Session {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(name);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(to);
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["tools", "machines", "posts"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
        for e in std::fs::read_dir(src.join(sub)).into_iter().flatten() {
            let e = e.unwrap();
            std::fs::copy(e.path(), dir.join(sub).join(e.file_name())).unwrap();
        }
    }
    let project = format!("{name}.fluut");
    std::fs::copy(src.join(&project), dir.join(&project)).unwrap();
    let step = format!("{name}.step");
    let text = std::fs::read_to_string(src.join(&step)).unwrap();
    assert!(text.contains(from), "{step}: {from}");
    std::fs::write(dir.join(&step), text.replace(from, with)).unwrap();
    Session::open(&dir.join(project), &[]).unwrap()
}

/// The errors that say the simulation cannot see a face.
fn blind(r: &fluut_core::SimResult) -> Vec<&fluut_core::SimNote> {
    let of = |n: &&fluut_core::SimNote| n.diagnostic.code == "sim.part.face_unusable";
    let notes: Vec<_> = r.notes.iter().filter(of).collect();
    for n in &notes {
        assert!(n.diagnostic.is_error());
        assert!(r.diagnostics.contains(&n.diagnostic));
    }
    notes
}

/// The simulation compares the stock with the faces of the part. Where it
/// cannot see one it says so with an error: it was clean before, whatever the
/// tools cut there (#165).
#[test]
fn a_face_the_simulation_cannot_see_is_an_error() {
    let quiet = &fluut_core::fluut_sim::Quiet;
    let mut s = block();
    s.calculate(&Targets::All);
    assert!(blind(&s.simulate("s1", &coarse(), quiet).unwrap()).is_empty());

    // One edge of an outside wall is gone from the model.
    let open = ("(#48,#56,#62,#63)", "(#48,#56,#62)");
    let mut s = edited("block", "sim-blind", open);
    // The pockets leave that wall out; the toolpath along it stops.
    for t in ["t1", "t2"] {
        let wall = fluut_model::params::Sel::Face("f-494.1".into());
        set(
            &mut s,
            t,
            "geometry.excluded_faces",
            PValue::Selection(vec![wall]),
        );
    }
    let rep = s.calculate(&Targets::All);
    assert_eq!(rep.iter().filter(|r| r.stats.is_none()).count(), 1);
    for r in rep {
        let e: Vec<_> = r.diagnostics.iter().filter(|d| d.is_error()).collect();
        assert_eq!(e.len(), usize::from(r.stats.is_none()), "{e:?}");
        for e in e {
            assert_eq!(e.code, "cam.geometry.face_open");
            assert!(e.message.contains("`f-494.1`"), "{}", e.message);
            s.project.toolpath_mut(&r.toolpath).unwrap().enabled = Some(false);
        }
    }
    let r = s.simulate("s1", &coarse(), quiet).unwrap();
    let n = blind(&r);
    assert_eq!(n.len(), 1, "{:?}", r.diagnostics);
    let m = &n[0].diagnostic.message;
    assert!(m.contains("face `f-494.1` at ("), "{m}");
    assert!(n[0].place.is_some());
}

/// The same for a part that turns under the tool.
#[test]
fn a_turned_face_the_simulation_cannot_see_is_an_error() {
    let quiet = &fluut_core::fluut_sim::Quiet;
    // One edge of a side of the square part of the shaft is gone.
    let open = ("(#98,#106,#114,#120)", "(#98,#106,#114)");
    let mut s = edited("shaft", "sim-blind-turned", open);
    let rep = s.calculate(&Targets::All);
    let stopped = rep.iter().filter(|r| r.stats.is_none()).count();
    assert_eq!(stopped, 4, "{rep:?}");
    for t in ["t1", "t2", "t3", "t4"] {
        s.project.toolpath_mut(t).unwrap().enabled = Some(false);
    }
    let r = s.simulate("s1", &coarse(), quiet).unwrap();
    let n = blind(&r);
    assert_eq!(n.len(), 1, "{:?}", r.diagnostics);
    assert!(n[0].diagnostic.message.contains("face `f-354.3` at ("));
}
