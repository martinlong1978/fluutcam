// SPDX-License-Identifier: MIT OR Apache-2.0

//! `fluutcam [project.fluut] [file.craftx | --open file.craftx]`: the
//! FluutCAM desktop application. A `.craftx` file is a linked model; it
//! opens in a new project (`fluut_app::launch`).
//!
//! `FLUUT_BENCH=<frames>` and `FLUUT_STARTUP=1` measure frame time and
//! startup (see `fluut_app::bench`); `FLUUT_BENCH_SIM=1` simulates the first
//! Setup and `FLUUT_NO_VSYNC=1` presents without vsync for those runs.
//!
//! Release builds on Windows are GUI programs, so starting the window opens
//! no console. Their stdout and stderr reach a terminal only when
//! redirected, so bench runs there pipe the output (`| cat`, `> file`).
//! The log also goes to `logs/fluutcam.log` in the user data folder; see
//! `fluut_app::logging` (`RUST_LOG` sets the detail).
//!
//! The window runs in a child process: the process started first only
//! waits for it, and writes a crash report when it ends with a crash that
//! is not a panic (`fluut_core::crash::native`, issue #67).
//! `FLUUT_CRASH_WATCH=0` runs the window without it; `FLUUT_TEST_CRASH`
//! (`panic`, `abort`, `stack-overflow`) crashes the window on purpose just
//! after the start, to try the crash report.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use fluut_app::updates::Updates;
use fluut_app::{FluutApp, brand, text};
use fluut_core::crash::native::{self, Watch};
use std::path::PathBuf;
use std::time::Instant;

fn main() -> eframe::Result {
    let t0 = Instant::now();
    let unwatched = match native::watch_self("fluutcam", fluut_app::logging::log_file()) {
        Watch::Ended(code) => std::process::exit(code),
        Watch::Run(why) => why,
    };
    let log = fluut_app::logging::init();
    log::info!(
        "FluutCAM {} on {} {}",
        fluut_core::build_info::version_string(),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if let Some(why) = unwatched {
        log::warn!("{why}");
    }
    let crashes = crash_reports(log);
    if let Some(kind) = native::test_crash_asked() {
        log::warn!("crashing on purpose ({}={kind})", native::TEST_CRASH_ENV);
        native::crash_now(&kind);
    }
    let launch = fluut_app::launch::parse(std::env::args_os().skip(1));
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(text::tr("app-title"))
            .with_app_id("fluutcam")
            .with_inner_size([1440.0, 900.0])
            .with_icon(brand::icon_data()),
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = fluut_app::gpu::backends();
    }
    if fluut_app::bench::no_vsync() {
        options.wgpu_options.surface.present_mode = wgpu::PresentMode::AutoNoVsync;
    }
    eframe::run_native(
        "fluutcam",
        options,
        Box::new(move |cc| {
            match &cc.wgpu_render_state {
                Some(rs) => log::info!(
                    "{}",
                    fluut_app::logging::adapter_line(&rs.adapter.get_info())
                ),
                None => log::warn!("no graphics adapter: the viewport is off"),
            }
            let wake = cc.egui_ctx.clone();
            let updates = Updates::load(move || wake.request_repaint());
            let mut app = FluutApp::new_with(
                &cc.egui_ctx,
                cc.wgpu_render_state.clone(),
                launch.project,
                t0,
                true,
                fluut_core::user_dir::user_dir(),
            );
            if let Some(f) = launch.linked {
                app = app.open_linked(f);
            }
            if let Some(dir) = &crashes {
                app = app.with_crash_reports(dir);
            }
            if let Some(rs) = &cc.wgpu_render_state {
                app.ui.gpu_errors.watch(&rs.device);
            }
            Ok(Box::new(app.with_updates(updates)))
        }),
    )
    .inspect_err(|e| log::error!("the window stopped: {e}"))
}

/// Installs the crash-report hook, whose reports end with the last lines
/// of `log`, and returns the crash folder. Reports from an earlier crash
/// show in the window's crash report dialog (D14 §6, #67); the log only
/// counts them. Nothing is sent anywhere.
fn crash_reports(log: Option<PathBuf>) -> Option<PathBuf> {
    let dir = fluut_core::crash::install("fluutcam", log)?;
    let n = fluut_core::crash::pending(&dir).len();
    if n > 0 {
        log::warn!("the last run crashed: {n} crash report(s) not shown yet");
    }
    Some(dir)
}
