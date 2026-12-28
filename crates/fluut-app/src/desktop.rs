// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opens a folder in the file manager or an address in the browser, with
//! the desktop's own opener: `explorer` on Windows, `open` on macOS,
//! `xdg-open` elsewhere (in the Flatpak it goes through the desktop
//! portal). Used by the crash report dialog (#67), the Posts window and
//! **Open application data** (#228); it runs only when the user asks.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};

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

/// Opens the folder `dir` in the file manager and does not wait. The receiver
/// has an error when no file manager could be started.
pub fn open_folder(dir: &Path) -> Receiver<io::Result<()>> {
    let (tx, rx) = channel();
    let mut command = Command::new(opener());
    // Explorer reads `/` as the start of an option.
    #[cfg(windows)]
    command.arg(dir.to_string_lossy().replace('/', "\\"));
    #[cfg(not(windows))]
    command.arg(dir);
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let status = child.wait();
                // Explorer ends with 1 also when it opened the folder.
                let answer = match status {
                    Ok(s) if !s.success() && !cfg!(windows) => {
                        Err(io::Error::other(format!("{} ended with {s}", opener())))
                    }
                    other => other.map(drop),
                };
                let _ = tx.send(answer);
            });
        }
        Err(e) => {
            let _ = tx.send(Err(e));
        }
    }
    rx
}
