// SPDX-License-Identifier: MIT OR Apache-2.0

//! Simulation through the session (D11) on the `block` reference project.

use fluut_core::fluut_sim::{Check, Monitor};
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

#[test]
fn rotary_setups_are_refused_and_manual_nc_is_skipped() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects/shaft/shaft.fluut");
    let mut s = Session::open(&p, &[]).unwrap();
    s.calculate(&Targets::All);
    let err = s
        .simulate("s1", &coarse(), &fluut_core::fluut_sim::Quiet)
        .unwrap_err();
    // Not `sim.result.missing` for the `manual_nc` stop, which has no tool.
    assert_eq!(err[0].code, "sim.setup.rotary", "{err:?}");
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
