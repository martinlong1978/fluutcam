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
