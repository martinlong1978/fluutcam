// SPDX-License-Identifier: MIT OR Apache-2.0

//! The FluutCAM session (design D01 §4–§5): the model store, Setup frames,
//! the invalidation graph, and calculation and post jobs.
//!
//! Jobs run in one process, one after another. Results are cached in
//! memory and, when enabled, in the disk sidecar (D06 §7.5).

pub mod artwork;
pub mod build_info;
pub mod builtins;
pub mod cache;
pub mod crash;
pub mod entities;
pub mod fixture;
pub mod frame;
pub mod graph;
mod heights;
pub mod inlay;
mod linked;
pub mod lock;
pub mod names;
pub mod ops;
pub mod plan;
pub mod prints;
pub mod reimport;
pub mod session;
pub mod settings;
pub mod sheet;
pub mod sim;
pub mod store;
mod times;
mod unproven;
pub mod update;
pub mod user_dir;
pub mod watch;

pub use fluut_sim;
pub use heights::{TiedHeights, tied_rows};

pub use frame::SetupFrame;
pub use graph::{Graph, NodeId};
pub use linked::BrokenPick;
pub use plan::Divided;
pub use session::{
    Contact, InlayFit, JobReport, JobState, OpenOptions, PostInUse, PostOptions, SectionPoint,
    Session, SetupCheck, SimState, Targets, builtin_library, leftover_files, machine_risks,
    post_files,
};
pub use sim::{SimNote, SimResult, SimSettings};
pub use store::{LinkInfo, LoadedSource, ModelStore};
pub use unproven::UnprovenPicks;

/// Version of the calculation code, part of every result hash (D01 §4).
pub const ALGORITHM_VERSION: &str = concat!("fluut-cam ", env!("CARGO_PKG_VERSION"), " m3");
