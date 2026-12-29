// SPDX-License-Identifier: MIT OR Apache-2.0

//! FluutCAM post-processor engine (spec 05, design D10).
//!
//! Posts are layered TOML definitions resolved by `fluut-model`; this crate
//! adds the block merger, the typed post, templates, expressions, number
//! formatting and the G-code emitter.

pub mod arcs;
pub mod builtin;
pub mod capability;
pub mod dialect;
pub mod emit;
pub mod expr;
pub mod format;
pub mod job;
pub mod merge;
pub mod options;
pub mod post;
pub mod reference;
pub mod template;
pub mod tested;
pub mod text;

pub use capability::{Capability, Fallback, PostWarning, Reason, WarningItem, WarningKind};
pub use emit::{
    DialectError, DialectGroup, DialectLine, EmitError, LineMapEntry, PostOutput, moves_tool, post,
};
pub use job::{
    Approach, ChangedDef, Coolant, Feeds, MachineInfo, PostJob, Provenance, RotaryLetter,
    RotaryOut, SetupJob, SetupKind, ToolInfo, ToolpathJob,
};
pub use merge::{POST_FORMAT, PostMerger, flatten, resolve_post};
pub use options::{OptionProblem, OptionType, OptionValue, PostOption};
pub use post::{LoadedPost, Post, PostError};
pub use template::{CompiledPost, TemplateError};
pub use tested::{Tested, TestedBy};
