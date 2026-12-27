// SPDX-License-Identifier: MIT OR Apache-2.0

//! The M5 exit criterion: open, calculate and post a reference project from
//! the UI, and get the G-code `fluut post` writes.
//!
//! The reference projects and their golden G-code are the CLI's
//! (`crates/fluut-cli/tests/`); the CLI test checks that `fluut post` gives
//! exactly those files, with the same date and time as here.

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fluut_app::FluutApp;
use fluut_app::dialogs::{DialogKind, Dialogs};
use fluut_app::jobs::{CalcTargets, Jobs, Outcome, PostRequest};
use fluut_app::session::ToolpathStatus;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DATE: &str = "2026-11-01";
const TIME: &str = "12:00:00";

fn cli(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests")
        .join(p)
}

fn out_dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn same_as_golden(out: &Path, golden: &str) {
    let got = std::fs::read_to_string(out).unwrap();
    let want = std::fs::read_to_string(cli(&format!("golden/{golden}"))).unwrap();
    if got != want {
        let line = got
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "{golden} differs at line {}:\n  got:  {:?}\n  want: {:?}",
            line + 1,
            got.lines().nth(line),
            want.lines().nth(line)
        );
    }
}

/// Through the job layer: open, calculate all with progress, post.
fn through_jobs(project: &str, post: &str, golden: &str) {
    through_jobs_at(
        &cli(&format!("projects/{project}/{project}.fluut")),
        project,
        post,
        golden,
    );
}

/// A copy of the reference project on a Grbl router: the generic router
/// with one file with pauses, which Grbl can write (#80, #95).
fn on_grbl(project: &str) -> PathBuf {
    on_grbl_in(&format!("grbl-{project}"), project)
}

/// [`on_grbl`] in the folder `dir`, for a test that changes the project: the
/// tests run at the same time.
fn on_grbl_in(dir: &str, project: &str) -> PathBuf {
    let d = out_dir(dir);
    let from = cli(&format!("projects/{project}"));
    std::fs::create_dir_all(d.join("tools")).unwrap();
    std::fs::create_dir_all(d.join("machines")).unwrap();
    for f in [format!("{project}.step"), "tools/shop.toml".into()] {
        std::fs::copy(from.join(&f), d.join(&f)).unwrap();
    }
    std::fs::write(
        d.join("machines/grbl.machine.toml"),
        "format = 'fluut.machine/1'\nid = 'shop/grbl-router'\nversion = '1.0'\n\
         extends = 'fluut/generic-3axis-router@1'\npost = 'fluut/grbl@1'\n\
         homed = true\n[tool_changer]\nstyle = 'pause'\n",
    )
    .unwrap();
    let text = std::fs::read_to_string(from.join(format!("{project}.fluut")))
        .unwrap()
        .replacen(
            "machine = \"fluut/generic-3axis-router@1\"",
            "machine = \"shop/grbl-router@1\"",
            1,
        );
    let file = d.join(format!("{project}.fluut"));
    std::fs::write(&file, text).unwrap();
    file
}

fn through_jobs_at(file: &Path, project: &str, post: &str, golden: &str) {
    let mut j = Jobs::start(|| {});
    j.open(file.to_path_buf());
    assert!(matches!(j.wait(), Some(Outcome::Opened { .. })));

    j.calculate(CalcTargets::All);
    let progress = j.running.as_ref().unwrap().cx.progress.clone();
    match j.wait() {
        Some(Outcome::Calculated { .. }) => {}
        o => panic!("{project}: {o:?}"),
    }
    let (done, total) = progress.get();
    assert_eq!(done, total);
    let s = j.snapshot.clone().unwrap();
    for st in &s.project.setups {
        for t in &st.toolpaths {
            assert!(
                matches!(
                    s.status(&t.id),
                    ToolpathStatus::Done | ToolpathStatus::Warning
                ),
                "{project} {}: {:?}",
                t.id,
                s.status(&t.id)
            );
        }
    }

    let out = out_dir(&format!("jobs-{golden}")).join("out.nc");
    j.post(PostRequest {
        post: Some(post.into()),
        output: Some(out.clone()),
        date: DATE.into(),
        time: TIME.into(),
    });
    let Some(Outcome::Posted {
        files,
        removed,
        warnings,
    }) = j.wait()
    else {
        panic!("{project}: not posted");
    };
    assert_eq!(files, [out.as_path()]);
    assert!(removed.is_empty());
    // The Grbl router is homed, so its program uses machine coordinates.
    let kinds: Vec<_> = warnings.iter().map(|w| w.kind).collect();
    let homed = [fluut_post::WarningKind::MachineCoordinates];
    let want: &[_] = if post == "fluut/grbl" { &homed } else { &[] };
    assert_eq!(kinds, want, "{project}");
    same_as_golden(&out, golden);
}

#[test]
fn block_posts_like_the_cli() {
    through_jobs("block", "fluut/linuxcnc", "block-linuxcnc.ngc");
    through_jobs_at(&on_grbl("block"), "block", "fluut/grbl", "block-grbl.gcode");
}

#[test]
fn boss_posts_like_the_cli() {
    through_jobs("boss", "fluut/linuxcnc", "boss-linuxcnc.ngc");
}

#[test]
fn ridge_posts_like_the_cli() {
    through_jobs("ridge", "fluut/linuxcnc", "ridge-linuxcnc.ngc");
}

#[test]
fn plate_posts_like_the_cli() {
    through_jobs("plate", "fluut/linuxcnc", "plate-linuxcnc.ngc");
}

/// Post without calculating first: the post job calculates what is stale.
#[test]
fn post_calculates_what_is_stale() {
    let mut j = Jobs::start(|| {});
    j.open(cli("projects/boss/boss.fluut"));
    j.wait();
    let out = out_dir("stale").join("out.nc");
    j.post(PostRequest {
        post: Some("fluut/linuxcnc".into()),
        output: Some(out.clone()),
        date: DATE.into(),
        time: TIME.into(),
    });
    assert!(matches!(j.wait(), Some(Outcome::Posted { .. })));
    same_as_golden(&out, "boss-linuxcnc.ngc");
}

/// A pocket with a list of tools (#144): the window writes the program that
/// the session gives without it, also after it has calculated.
#[test]
fn a_pocket_with_two_tools_posts_like_the_session() {
    let file = on_grbl_in("block-two-tools", "block");
    let text = std::fs::read_to_string(&file).unwrap().replace('\r', "");
    let tool = "  tool = \"shop#flat-6\"\n";
    let steps = "    stepover             = 2.4\n    step_down            = 4.0\n";
    assert!(text.contains(tool) && text.contains(steps));
    let list = "    tools = [{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\" }]\n";
    let text = text.replacen(tool, "", 1).replacen(steps, list, 1);
    std::fs::write(&file, text).unwrap();
    let mut s = fluut_core::Session::open(&file, &[]).unwrap();
    let options = fluut_core::PostOptions {
        date: DATE.into(),
        time: TIME.into(),
        notes: String::new(),
    };
    let store = fluut_post::builtin::builtin_store();
    let (want, _) = s.post("fluut/linuxcnc", &store, &options).unwrap();
    s.close();
    for calculate in [false, true] {
        let mut j = Jobs::start(|| {});
        j.open(file.clone());
        j.wait();
        if calculate {
            j.calculate(CalcTargets::All);
            assert!(matches!(j.wait(), Some(Outcome::Calculated { .. })));
        }
        let out = out_dir(&format!("list-{calculate}")).join("out.nc");
        j.post(PostRequest {
            post: Some("fluut/linuxcnc".into()),
            output: Some(out.clone()),
            date: DATE.into(),
            time: TIME.into(),
        });
        assert!(matches!(j.wait(), Some(Outcome::Posted { .. })));
        let got = std::fs::read_to_string(&out).unwrap();
        assert!(got.contains("Pocket, 12 mm flat end mill"));
        assert_eq!(got, want.files.concat());
    }
}

type State = Option<FluutApp>;

fn app<'a>(h: &'a mut Harness<'static, State>) -> &'a mut FluutApp {
    h.state_mut().as_mut().expect("built on the first frame")
}

/// Steps the window until no job runs; the worker has its own thread.
fn settle(h: &mut Harness<'static, State>) {
    for _ in 0..4000 {
        h.step();
        if !app(h).jobs.is_busy() && !app(h).dialogs.is_open() {
            h.step();
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("job did not finish");
}

fn fixed_clock() -> (String, String) {
    (DATE.into(), TIME.into())
}

/// The same through the window: the ribbon's Open, Calculate all and Post
/// buttons, found by their accessible labels.
#[test]
fn window_opens_calculates_and_posts() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            |ui, app: &mut State| {
                app.get_or_insert_with(|| FluutApp::new(ui.ctx(), None, None, Instant::now()))
                    .frame(ui);
            },
            None,
        );
    h.step();
    let out = out_dir("window").join("block.ngc");
    {
        let a = app(&mut h);
        a.dialogs = Dialogs::scripted();
        a.dialogs
            .answer(DialogKind::Open, cli("projects/block/block.fluut"));
        a.ui.clock = fixed_clock;
    }
    h.get_by_label("Open").click();
    settle(&mut h);
    h.get_by_label("Opened block.fluut");

    h.get_by_label("TOOLPATHS").click();
    h.run_steps(2);
    h.get_by_label("Calculate all").click();
    // One frame handles the click, the next shows the running job.
    h.run_steps(2);
    // While it runs, Cancel (in the ribbon and the job strip) is enabled
    // and Calculate is not.
    if app(&mut h).jobs.is_busy() {
        let cancels: Vec<_> = h.get_all_by_label("Cancel").collect();
        assert_eq!(cancels.len(), 2);
        assert!(cancels.iter().all(|n| !n.accesskit_node().is_disabled()));
        assert!(
            h.get_by_label("Calculate all")
                .accesskit_node()
                .is_disabled()
        );
    }
    settle(&mut h);
    h.get_by_label("Calculated 3 toolpaths");
    h.get_by_label("Calculated with warnings");

    // The project's post instead of its machine's (#69).
    let post = fluut_model::edit::Edit::SetPost(Some("fluut/linuxcnc@1".into()));
    app(&mut h).jobs.edit(fluut_app::jobs::Edit::Model(post));
    // An edit is not a job: wait until the window shows it.
    for _ in 0..4000 {
        settle(&mut h);
        let snap = app(&mut h).jobs.snapshot.as_ref().unwrap();
        if snap.project.post.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    app(&mut h)
        .dialogs
        .answer(DialogKind::PostOutput, out.clone());
    h.get_by_label("POST").click();
    h.run_steps(2);
    h.get_by_label("Post").click();
    settle(&mut h);
    // No Setup is simulated: the window says so first (#174).
    h.get_by_label("Post anyway…").click();
    settle(&mut h);
    h.get_by_label(&format!("Wrote {}", out.display()));
    same_as_golden(&out, "block-linuxcnc.ngc");
}
