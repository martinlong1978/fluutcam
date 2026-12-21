// SPDX-License-Identifier: MIT OR Apache-2.0

//! The time of every rotary cut of the sample projects, read back from the
//! program (#116), in mm and in inches. The reader is the one of
//! `fluut-post`'s tests.

#[path = "../../fluut-post/tests/rotary_time/mod.rs"]
mod rotary_time;

use fluut_core::{PostOptions, Session};
use fluut_model::resolve::resolve;
use fluut_model::setup::resolve_all;
use fluut_post::{Feeds, PostOutput};
use rotary_time::{Meant, measure, read, total_minutes, within_one_percent};
use std::path::Path;

fn open(project: &str) -> Session {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/projects")
        .join(project);
    Session::open(&p, &[]).unwrap()
}

/// `project` posted with a child of the post `base` that adds the mixins
/// `mixins`.
fn posted(s: &mut Session, base: &str, mixins: &str) -> PostOutput {
    let mut store = s.library.mem_store(fluut_model::library::DefKind::Post);
    store
        .insert_toml(&format!(
            "id = 'test/child'\nversion = '1.0'\nextends = '{base}@1'\nmixins = [{mixins}]"
        ))
        .unwrap();
    let opts = PostOptions {
        date: "2026-12-20".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    s.post("test/child", &store, &opts).unwrap().0
}

/// The feeds and results of the project's toolpaths, by Setup and toolpath
/// in the program.
fn meant(s: &Session) -> Vec<Vec<Meant>> {
    let setups = s.project.setups.iter().zip(resolve_all(&s.project));
    setups
        .map(|(setup, r)| {
            let material = r.unwrap().material.clone();
            let mut feeds = Feeds::default();
            let on = setup.toolpaths.iter().filter(|t| t.is_enabled());
            on.map(|t| {
                // A manual NC item has no tool, and cuts nothing.
                if let Some(tool) = s.tools.get(t.tool_ref()) {
                    let f = resolve(&t.params, tool, material.as_deref()).tool.feed;
                    feeds = Feeds {
                        cut: f.cut.unwrap(),
                        plunge: f.plunge.unwrap(),
                        ramp: f.ramp.unwrap(),
                        lead_in: f.lead_in.unwrap(),
                        lead_out: f.lead_out.unwrap(),
                        transition: f.transition.unwrap(),
                    };
                }
                (feeds, s.result(&t.id).unwrap())
            })
            .collect()
        })
        .collect()
}

#[test]
fn the_rotary_samples_cut_at_the_feed_they_mean() {
    let mut s = open("shaft/shaft.fluut");
    for base in ["shop/linuxcnc-4x", "fluut/linuxcnc-4x"] {
        for (unit, mixins) in [("mm", ""), ("inch", "'fluut/mixin/inch@1'")] {
            let out = posted(&mut s, base, mixins);
            let meant = meant(&s);
            let name = format!("shaft, {base}, {unit}");
            let found = measure(&name, &out, 'A', &|i, t| meant[i][t].clone());
            within_one_percent(&name, &found);
            let want = total_minutes(&meant.concat());
            let cuts = out.files.iter().flat_map(|f| read(f, 'A'));
            let got: f64 = cuts.map(|c| c.minutes).sum();
            assert!((got / want - 1.0).abs() < 0.01, "{name}: {got}, {want} min");
        }
    }
}

/// An indexed part turns the axis only on rapids: the reader finds no cut
/// that turns, and no cut without its feed mode and feed.
#[test]
fn the_indexed_sample_never_cuts_while_it_turns() {
    let mut s = open("flipside/flipside.fluut");
    for mixins in ["", "'fluut/mixin/inch@1'"] {
        let out = posted(&mut s, "shop/linuxcnc-4x", mixins);
        for f in &out.files {
            assert!(read(f, 'A').is_empty());
        }
    }
}

/// The sample shaft in a folder of its own, with `extra` lines after the
/// continuous flag of its rotary axis.
fn shaft_with(name: &str, extra: &str) -> Session {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/shaft");
    let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&to);
    copy_dir(&from, &to);
    let file = to.join("machines/router-4x.machine.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text.replace(
        "continuous  = true\n",
        &format!("continuous  = true\n{extra}\n"),
    );
    std::fs::write(&file, text).unwrap();
    Session::open(&to.join("shaft.fluut"), &[]).unwrap()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

/// The highest speed of the axis (#118): no cut of the sample shaft turns
/// the axis faster, and the time estimate grows by what the program does.
#[test]
fn the_axis_limit_holds_in_the_program_and_in_the_estimate() {
    let mut free = shaft_with("axis-free", "");
    let out = posted(&mut free, "shop/linuxcnc-4x", "");
    let rpm = |c: &rotary_time::Cut| c.turn / 360.0 / c.minutes;
    let fastest = out
        .files
        .iter()
        .flat_map(|f| read(f, 'A'))
        .map(|c| rpm(&c))
        .fold(0.0, f64::max);
    assert!(fastest > 1.0, "{fastest}");
    let limit = (fastest / 2.0).floor().max(1.0);
    let mut held = shaft_with("axis-held", &format!("max_rpm = {limit}"));
    let out_held = posted(&mut held, "shop/linuxcnc-4x", "");
    let cuts: Vec<_> = out_held.files.iter().flat_map(|f| read(f, 'A')).collect();
    assert!(cuts.iter().all(|c| rpm(c) <= limit), "limit {limit}");
    assert!(cuts.iter().any(|c| rpm(c) > limit * 0.99), "limit {limit}");
    assert!(
        out_held
            .warnings
            .iter()
            .any(|w| w.kind == fluut_post::WarningKind::RotarySpeedLimited)
    );
    // What the program adds to the time is what the estimate adds.
    let posted_extra: f64 = cuts.iter().map(|c| c.minutes).sum::<f64>()
        - out
            .files
            .iter()
            .flat_map(|f| read(f, 'A'))
            .map(|c| c.minutes)
            .sum::<f64>();
    let seconds = |s: &Session| -> f64 {
        let ids: Vec<String> = s
            .project
            .setups
            .iter()
            .flat_map(|x| x.toolpaths.iter().filter(|t| t.is_enabled()))
            .map(|t| t.id.clone())
            .collect();
        ids.iter().filter_map(|id| s.time_estimate(id)).sum()
    };
    let estimated_extra = (seconds(&held) - seconds(&free)) / 60.0;
    assert!(posted_extra > 0.0 && estimated_extra > 0.0);
    assert!(
        (estimated_extra / posted_extra - 1.0).abs() < 0.01,
        "{estimated_extra} and {posted_extra} min"
    );
}

/// After a toolpath that turns the axis, the time estimate counts the turn
/// back to the next toolpath only where the axis goes back (#120): the
/// machine says `unwind`, or the axis has limits.
#[test]
fn the_estimate_counts_the_turn_back_of_an_axis_that_unwinds() {
    let mut free = shaft_with("unwind-free", "");
    let mut wound = shaft_with("unwind-on", "unwind = true");
    // Posting calculates the toolpaths.
    posted(&mut free, "shop/linuxcnc-4x", "");
    posted(&mut wound, "shop/linuxcnc-4x", "");
    let seconds = |s: &Session| -> Vec<Option<f64>> {
        let setup = &s.project.setups[0];
        let on = setup.toolpaths.iter().filter(|t| t.is_enabled());
        on.map(|t| s.time_estimate(&t.id)).collect()
    };
    let (free_t, wound_t) = (seconds(&free), seconds(&wound));
    assert_eq!(free_t.len(), wound_t.len());
    // The turn back after each toolpath, from the results themselves, at the
    // default speed of 20 rev/min.
    let ends = |s: &Session| -> Vec<(Option<f64>, Option<f64>)> {
        let setup = &s.project.setups[0];
        let on = setup.toolpaths.iter().filter(|t| t.is_enabled());
        on.map(|t| {
            let a: Vec<f64> = s.result(&t.id).map_or_else(Vec::new, |r| {
                r.segments()
                    .flat_map(|g| [g.start(), g.end()])
                    .flatten()
                    .filter_map(|p| p.a)
                    .collect()
            });
            (a.first().copied(), a.last().copied())
        })
        .collect()
    };
    let e = ends(&wound);
    let mut total_back = 0.0;
    for (i, (f, w)) in free_t.iter().zip(&wound_t).enumerate() {
        let (Some(f), Some(w)) = (f, w) else { continue };
        let back = match (e[i].1, e.get(i + 1).and_then(|n| n.0)) {
            (Some(end), Some(start)) => (end - start).abs() / 360.0 / 20.0 * 60.0,
            _ => 0.0,
        };
        total_back += back;
        assert!(
            (w - f - back).abs() < 1e-6,
            "toolpath {i}: {f}, {w}, {back}"
        );
    }
    println!("turn back in the shaft: {total_back} s");
    assert!(total_back > 0.0, "the sample never turns back");
}
