// SPDX-License-Identifier: MIT OR Apache-2.0

//! **Open application data** (#228): opens the folder in use in the file
//! manager, makes it first when it is not there, and shows its path when no
//! file manager can be started.

use crate::text::tr;
use eframe::egui;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

/// What opening a folder says, once it is known.
type Result = Receiver<io::Result<()>>;

/// How a folder is opened; a test gives one of its own.
#[derive(Clone)]
pub struct Opener(Arc<dyn Fn(&Path) -> Result + Send + Sync>);

impl std::fmt::Debug for Opener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Opener")
    }
}

impl Opener {
    pub fn new(open: impl Fn(&Path) -> Result + Send + Sync + 'static) -> Opener {
        Opener(Arc::new(open))
    }
}

impl Default for Opener {
    /// The desktop's own file manager. In a test of this crate it opens
    /// nothing, so that no test shows a window.
    fn default() -> Opener {
        #[cfg(not(test))]
        let open = crate::desktop::open_folder;
        #[cfg(test)]
        let open = |_: &Path| std::sync::mpsc::channel().1;
        Opener::new(open)
    }
}

/// The folder being opened, and the one that could not be.
#[derive(Default)]
pub struct DataFolder {
    pub opener: Opener,
    waiting: Option<(PathBuf, Result)>,
    failed: Option<PathBuf>,
}

impl std::fmt::Debug for DataFolder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataFolder")
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

impl DataFolder {
    /// Makes `dir` if it is not there and opens it.
    pub fn open(&mut self, dir: &Path) {
        // The file manager takes a whole path; `FLUUT_DATA_DIR` may not be.
        let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_owned());
        self.failed = None;
        self.waiting = None;
        match std::fs::create_dir_all(&dir) {
            Ok(()) => {
                let answer = (self.opener.0)(&dir);
                self.waiting = Some((dir, answer));
            }
            Err(e) => {
                log::warn!("cannot make {}: {e}", dir.display());
                self.failed = Some(dir);
            }
        }
    }

    /// Takes the answer of the opener, and shows the path of a folder that
    /// could not be opened.
    pub fn show(&mut self, ctx: &egui::Context) {
        if let Some((dir, answer)) = &self.waiting {
            match answer.try_recv() {
                Ok(Ok(())) | Err(TryRecvError::Disconnected) => self.waiting = None,
                Ok(Err(e)) => {
                    log::warn!("cannot open {}: {e}", dir.display());
                    self.failed = Some(dir.clone());
                    self.waiting = None;
                }
                // The file manager is still starting.
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(250)),
            }
        }
        let Some(dir) = &self.failed else {
            return;
        };
        let path = dir.display().to_string();
        let mut close = false;
        egui::Window::new(tr("data-folder-title"))
            .id(egui::Id::new("data_folder"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(tr("data-folder-failed"));
                ui.add(egui::Label::new(&path).wrap().selectable(true));
                ui.horizontal(|ui| {
                    if ui.button(tr("data-folder-copy")).clicked() {
                        ui.ctx().copy_text(path.clone());
                    }
                    close = ui.button(tr("data-folder-close")).clicked();
                });
            });
        if close {
            self.failed = None;
        }
    }
}
