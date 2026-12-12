// SPDX-License-Identifier: MIT OR Apache-2.0

//! The crash report dialog after a restart (issue #67); the state is
//! [`crate::vm::crash::CrashDialog`]. A startup dialog, not a command: it
//! has no ribbon button or menu entry (command reach, #27, is for commands
//! on objects).

use super::UiState;
use crate::text::{tr, tr_args};
use eframe::egui;

enum Action {
    Copy,
    OpenFolder,
    Send,
    Dismiss,
}

pub fn show(ctx: &egui::Context, state: &mut UiState) {
    let Some(s) = state.crash.shown().cloned() else {
        return;
    };
    let program = match s.app.as_str() {
        "fluutcam" => tr("crash-program-window"),
        "fluut" => tr("crash-program-cli"),
        other => other.to_owned(),
    };
    let what = if s.is_panic() {
        tr_args("crash-what-panic", &[("program", &program)])
    } else {
        tr_args(
            "crash-what-native",
            &[("program", &program), ("kind", &s.kind)],
        )
    };
    let mut action = None;
    egui::Modal::new(egui::Id::new("CrashModal")).show(ctx, |ui| {
        ui.set_max_width(680.0);
        ui.heading(tr("crash-title"));
        ui.label(what);
        ui.label(tr("crash-recover"));
        ui.add_space(6.0);
        ui.label(tr("crash-report-intro"));
        // The report in a framed box, in the monospace font.
        egui::Frame::new()
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .fill(ui.visuals().extreme_bg_color)
            .corner_radius(4.0)
            .inner_margin(6.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .id_salt("crash_report_text")
                    .show(ui, |ui| {
                        // Read-only, but the text can be selected and copied.
                        let mut text = s.text.as_str();
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .font(egui::TextStyle::Monospace)
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY),
                        );
                    });
            });
        if s.earlier > 0 {
            ui.label(tr_args(
                "crash-earlier",
                &[("count", &s.earlier.to_string())],
            ));
        }
        ui.add_space(6.0);
        ui.weak(tr("crash-send-note"));
        ui.horizontal(|ui| {
            if ui.button(tr("crash-copy")).clicked() {
                action = Some(Action::Copy);
            }
            if ui.button(tr("crash-open-folder")).clicked() {
                action = Some(Action::OpenFolder);
            }
            if ui.button(tr("crash-send")).clicked() {
                action = Some(Action::Send);
            }
            if ui.button(tr("crash-dismiss")).clicked() {
                action = Some(Action::Dismiss);
            }
        });
        if let Some(n) = &state.crash.note {
            ui.label(n);
        }
        ui.weak(tr("crash-keys"));
    });
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        action = Some(Action::Dismiss);
    }
    let open = state.open_external;
    let opened = |r: std::io::Result<()>| match r {
        Ok(()) => None,
        Err(e) => Some(tr_args("crash-open-failed", &[("error", &e.to_string())])),
    };
    match action {
        None => {}
        Some(Action::Copy) => {
            ctx.copy_text(s.text.clone());
            state.crash.note = Some(tr("crash-copied"));
        }
        Some(Action::OpenFolder) => {
            if let Some(dir) = state.crash.folder() {
                state.crash.note = opened(open(dir.as_os_str()));
            }
        }
        Some(Action::Send) => {
            // The report goes to the clipboard, never into the address.
            ctx.copy_text(s.text.clone());
            let url = s.issue_url();
            state.crash.note = Some(opened(open(url.as_ref())).unwrap_or_else(|| tr("crash-sent")));
        }
        Some(Action::Dismiss) => {
            if let Err(e) = state.crash.dismiss() {
                log::warn!("crash report not marked as shown: {e}");
            }
        }
    }
}
