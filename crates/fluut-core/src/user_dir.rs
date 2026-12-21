// SPDX-License-Identifier: MIT OR Apache-2.0

//! The user folder (D06 §4.1): machines, posts, tools and templates that every
//! project of this user can use. It is FluutCAM's data folder
//! ([`crate::crash::data_dir_from`], which has the per-platform rules and the
//! `FLUUT_DATA_DIR` override): `%LOCALAPPDATA%\FluutCAM` on Windows,
//! `~/Library/Application Support/FluutCAM` on macOS, `$XDG_DATA_HOME/fluutcam`
//! or `~/.local/share/fluutcam` elsewhere.
//!
//! The window and the command line call [`user_dir`] once at start and hand
//! the folder on in [`crate::OpenOptions::user_dir`]; tests hand a folder of
//! their own and never call it.

use std::path::PathBuf;

/// The user folder of this computer and user. It may not exist yet.
pub fn user_dir() -> Option<PathBuf> {
    crate::crash::data_dir_from(std::env::consts::OS, |k| std::env::var_os(k))
}
