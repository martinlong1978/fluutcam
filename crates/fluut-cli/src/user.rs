// SPDX-License-Identifier: MIT OR Apache-2.0

//! The user folder of this run (D06 §4.1): machines, posts and tools shared
//! by every project. Unless `--user-dir <folder>` or `--user-dir none` says
//! otherwise, it is the platform's data folder for FluutCAM
//! ([`fluut_core::user_dir::user_dir`]; `FLUUT_DATA_DIR` names another).

use fluut_core::OpenOptions;
use fluut_core::builtins::Builtins;
use std::path::PathBuf;
use std::sync::{Once, OnceLock};

/// What `--user-dir` chose: a folder, or `None` for no user folder.
static CHOSEN: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Removes `--user-dir <value>` from `args` (before any `--`, which starts
/// the arguments of a script) and remembers it. A command's own parser then
/// never sees it, so the flag may stand anywhere.
pub fn take_flag(args: Vec<String>) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(args.len());
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--" => {
                out.push(a);
                out.extend(it.by_ref());
            }
            "--user-dir" => {
                let v = it.next().ok_or("--user-dir needs a value")?;
                let dir = (v != "none").then(|| PathBuf::from(v));
                let _ = CHOSEN.set(dir);
            }
            _ => out.push(a),
        }
    }
    Ok(out)
}

/// The user folder for this run.
pub fn current() -> Option<PathBuf> {
    CHOSEN
        .get()
        .cloned()
        .unwrap_or_else(fluut_core::user_dir::user_dir)
}

/// Options that open a project with this run's user folder. The first call
/// writes the definitions that FluutCAM ships into it (D06 §4.1a).
pub fn open_options() -> OpenOptions {
    static STARTED: Once = Once::new();
    let user_dir = current();
    if let Some(u) = &user_dir {
        STARTED.call_once(|| {
            let b = Builtins::in_user_dir(u);
            if let Some(e) = b.start().error {
                eprintln!(
                    "note: the built-in definitions cannot be written to {}: {e}",
                    b.folder().display()
                );
            }
        });
    }
    OpenOptions {
        user_dir,
        ..OpenOptions::default()
    }
}
