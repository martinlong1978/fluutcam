// SPDX-License-Identifier: MIT OR Apache-2.0

//! FluutCAM desktop application (design D13).
//!
//! Layers, bottom up (D13 §1):
//! - `session` and `jobs`: the `fluut-core` session on a worker thread, with
//!   job progress and cancel (D01 §3). Only `session` calls `fluut-core`.
//! - `scene`: display geometry of a Setup and its toolpaths.
//! - `vm`: view models, independent of the toolkit.
//! - `viewport`: the `wgpu` renderer and camera.
//! - `ui`: the `egui` widget layer.
//! - `text`, `brand`, `icons`: user-visible text, the brand and the ribbon
//!   icons.

pub mod bench;
pub mod brand;
pub mod change;
pub mod desktop;
pub mod dialogs;
pub mod gpu;
pub mod icons;
pub mod jobs;
pub mod launch;
pub mod logging;
pub mod plane;
pub mod posts;
pub mod scene;
pub mod session;
pub mod text;
pub mod ui;
pub mod updates;
pub mod viewport;
pub mod vm;

pub use ui::FluutApp;

// Test parts: the STEP writer and the craft exchange writer shared with
// the other crates' tests.
#[cfg(test)]
#[path = "../../fluut-io-craftx/tests/support/craftx.rs"]
pub(crate) mod craftx;
#[cfg(test)]
#[path = "../../fluut-cam/tests/support/step.rs"]
mod step;
