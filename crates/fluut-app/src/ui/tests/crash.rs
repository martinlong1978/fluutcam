// SPDX-License-Identifier: MIT OR Apache-2.0

//! The crash report dialog after a restart (issue #67): a report the user
//! has not seen opens it at start; Copy, Open folder and Send act through
//! the clipboard and the desktop opener; Dismiss marks the report shown.

use super::*;
use fluut_core::crash::native::NativeCrash;
use fluut_core::crash::{Crash, LogTail, format_report, write_report_for};
use std::cell::RefCell;
use std::ffi::OsStr;

thread_local! {
    /// What the window asked the desktop to open.
    static OPENED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn record_open(target: &OsStr) -> std::io::Result<()> {
    OPENED.with(|o| o.borrow_mut().push(target.to_string_lossy().into_owned()));
    Ok(())
}

fn opened() -> Vec<String> {
    OPENED.with(|o| o.borrow().clone())
}

/// A crash folder with one stack-overflow report whose log tail names a
/// private path.
fn crashed(name: &str) -> (PathBuf, PathBuf) {
    let d = temp(name).join("crashes");
    let text = format_report(
        "fluutcam",
        1,
        &Crash::Native(NativeCrash {
            kind: "stack overflow",
            status: "Windows exception code 0xC00000FD".into(),
        }),
        Some(&LogTail {
            file: "fluutcam.log".into(),
            lines: "opened /home/someone/private-part.fluut\n".into(),
        }),
    );
    let report = write_report_for(&d, 1, 2, &text).unwrap();
    (d, report)
}

/// The window at its start, with the crash folder `dir`.
fn started(dir: PathBuf) -> Harness<'static, State> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            move |ui, app: &mut State| {
                app.get_or_insert_with(|| {
                    let mut a = FluutApp::new(ui.ctx(), None, None, Instant::now())
                        .with_crash_reports(&dir);
                    a.ui.open_external = record_open;
                    a
                })
                .frame(ui);
            },
            None,
        );
    h.run_steps(3);
    h
}

/// The text of the report box.
fn report_box(h: &Harness<'static, State>) -> Option<String> {
    h.query_all(egui_kittest::kittest::by().predicate(|n| {
        n.value()
            .is_some_and(|v| v.starts_with("FluutCAM crash report"))
    }))
    .next()
    .and_then(|n| n.value())
}

fn copied(h: &Harness<'static, State>) -> Option<String> {
    h.output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
}

#[test]
fn an_unshown_report_opens_the_dialog_at_start() {
    let (dir, report) = crashed("crash-dialog-open");
    let h = started(dir.clone());
    h.get_by_label("FluutCAM stopped unexpectedly");
    h.get_by_label_contains("the FluutCAM window stopped suddenly: stack overflow");
    h.get_by_label_contains("open the project again");
    let text = report_box(&h).expect("the report text");
    assert_eq!(text, std::fs::read_to_string(&report).unwrap());
    for b in ["Copy report", "Open folder", "Send…", "Dismiss"] {
        h.get_by_label(b);
    }
    // Shown, but not yet marked as shown.
    assert_eq!(fluut_core::crash::pending(&dir), [report]);
}

#[test]
fn dismiss_marks_the_report_shown_so_it_does_not_come_back() {
    let (dir, report) = crashed("crash-dialog-dismiss");
    let mut h = started(dir.clone());
    h.get_by_label("Dismiss").click();
    h.run_steps(2);
    assert!(h.query_by_label("FluutCAM stopped unexpectedly").is_none());
    assert!(fluut_core::crash::pending(&dir).is_empty());
    assert!(
        report.with_extension("seen.txt").is_file(),
        "the file stays"
    );
    // The next start shows nothing.
    let h = started(dir);
    assert!(h.query_by_label("FluutCAM stopped unexpectedly").is_none());
}

#[test]
fn escape_dismisses_too() {
    let (dir, _) = crashed("crash-dialog-esc");
    let mut h = started(dir.clone());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label("FluutCAM stopped unexpectedly").is_none());
    assert!(fluut_core::crash::pending(&dir).is_empty());
}

#[test]
fn copy_puts_the_whole_report_on_the_clipboard() {
    let (dir, report) = crashed("crash-dialog-copy");
    let mut h = started(dir);
    h.get_by_label("Copy report").click();
    h.step();
    assert_eq!(copied(&h), Some(std::fs::read_to_string(&report).unwrap()));
    h.run_steps(2);
    h.get_by_label("The report is on the clipboard.");
}

#[test]
fn open_folder_opens_the_crash_folder() {
    let (dir, _) = crashed("crash-dialog-folder");
    let mut h = started(dir.clone());
    h.get_by_label("Open folder").click();
    h.run_steps(2);
    assert_eq!(opened(), [dir.to_string_lossy().into_owned()]);
    // Still open: the user has not dismissed it.
    h.get_by_label("FluutCAM stopped unexpectedly");
}

#[test]
fn send_copies_the_report_and_opens_an_issue_without_it_in_the_address() {
    let (dir, report) = crashed("crash-dialog-send");
    let mut h = started(dir.clone());
    h.get_by_label("Send…").click();
    h.step();
    let text = std::fs::read_to_string(&report).unwrap();
    assert_eq!(copied(&h), Some(text.clone()));
    h.run_steps(2);
    let urls = opened();
    assert_eq!(urls.len(), 1, "{urls:?}");
    let url = &urls[0];
    assert!(
        url.starts_with("https://github.com/martinlong1978/fluutcam/issues/new?"),
        "{url}"
    );
    assert!(url.contains("stack%20overflow"), "{url}");
    assert!(!url.contains("private-part"), "{url}");
    assert!(!url.contains("someone"), "{url}");
    h.get_by_label("The report is on the clipboard, and the new issue opens in your browser.");
    // Sending does not dismiss.
    assert_eq!(fluut_core::crash::pending(&dir).len(), 1);
}

#[test]
fn no_report_no_dialog() {
    let d = temp("crash-dialog-none").join("crashes");
    let h = started(d);
    assert!(h.query_by_label("FluutCAM stopped unexpectedly").is_none());
}
