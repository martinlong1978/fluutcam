// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opens a folder in the file manager or an address in the browser, with
//! the desktop's own opener: `explorer` on Windows, `open` on macOS,
//! `xdg-open` elsewhere (in the Flatpak it goes through the desktop
//! portal). Used by the crash report dialog (issue #67); it runs only when
//! the user presses a button.

use std::ffi::OsStr;
use std::io;
use std::process::Command;

/// The program that opens files, folders and addresses.
fn opener() -> &'static str {
    if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

/// Opens `target` (a folder or an `https` address) and does not wait.
pub fn open(target: &OsStr) -> io::Result<()> {
    let mut child = Command::new(opener()).arg(target).spawn()?;
    // Reap the opener when it ends, so it leaves no zombie on Unix.
    std::thread::spawn(move || child.wait());
    Ok(())
}
