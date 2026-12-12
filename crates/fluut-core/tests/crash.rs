// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panic hook writes a report file, ending with the last lines of the
//! log and with the home folder masked, except for panics that a region
//! retry catches. The hook is process-wide, so this file has a single test.

use fluut_core::crash;
use std::path::PathBuf;

#[test]
fn a_panic_leaves_a_masked_report_with_the_log_tail_unless_a_region_retry_catches_it() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("crash-hook");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let dir = root.join("crashes");
    let log = root.join("fluutcam.log");
    let home = std::env::home_dir().map(|h| h.to_string_lossy().into_owned());
    let sep = std::path::MAIN_SEPARATOR;
    let opened = match &home {
        Some(h) => format!("opened {h}{sep}part.fluut"),
        None => "opened part.fluut".to_owned(),
    };
    std::fs::write(
        &log,
        format!("an early line\n{opened}\nthe line before the panic\n"),
    )
    .unwrap();
    crash::install_in("fluut-test", dir.clone(), Some(log));

    // A panic caught inside a region operation (and retried there) is not a
    // crash: no report.
    let quiet = fluut_cam::region::catch_quiet(|| panic!("caught by a region retry"));
    assert!(quiet.is_err());
    assert!(
        crash::pending(&dir).is_empty(),
        "{:?}",
        crash::pending(&dir)
    );

    let message = format!(
        "cannot read {}{sep}secret.fluut",
        home.as_deref().unwrap_or("")
    );
    let caught = std::panic::catch_unwind(|| panic!("{message}"));
    assert!(caught.is_err());

    let reports = crash::pending(&dir);
    assert_eq!(reports.len(), 1, "{reports:?}");
    let text = std::fs::read_to_string(&reports[0]).unwrap();
    assert!(text.contains("Application: fluut-test"), "{text}");
    assert!(text.contains("crash.rs:"), "location of the panic: {text}");
    assert!(text.contains("Backtrace:\n"), "{text}");
    if let Some(h) = &home {
        assert!(
            !text.contains(h.as_str()),
            "the home folder is masked: {text}"
        );
        assert!(
            text.contains(&format!("Panic: cannot read ~{sep}secret.fluut\n")),
            "{text}"
        );
    }
    let masked = opened.replace(home.as_deref().unwrap_or("\u{0}"), "~");
    assert!(
        text.ends_with(&format!(
            "Last log lines (from fluutcam.log, at most {}):\nan early line\n{masked}\nthe line before the panic\n",
            crash::LOG_TAIL_LINES
        )),
        "{text}"
    );
    std::fs::remove_dir_all(&root).unwrap();
}
