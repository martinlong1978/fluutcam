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

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use fluut_app::updates::Updates;
use fluut_app::{FluutApp, brand, text};
use std::time::Instant;

fn main() -> eframe::Result {
    let t0 = Instant::now();
    fluut_app::logging::init();
    log::info!(
        "FluutCAM {} on {} {}",
        fluut_core::build_info::version_string(),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    crash_reports();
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
            );
            if let Some(f) = launch.linked {
                app = app.open_linked(f);
            }
            Ok(Box::new(app.with_updates(updates)))
        }),
    )
    .inspect_err(|e| log::error!("the window stopped: {e}"))
}

/// Installs the crash-report hook and notes reports from an earlier crash
/// on stderr (D14 §6). Nothing is sent anywhere. A dialog that offers the
/// report in the window waits for the translated texts.
fn crash_reports() {
    let Some(dir) = fluut_core::crash::install("fluutcam") else {
        return;
    };
    let _ = fluut_core::crash::offer_to_show(
        &dir,
        false,
        &mut std::io::empty(),
        &mut std::io::stderr(),
    );
}
