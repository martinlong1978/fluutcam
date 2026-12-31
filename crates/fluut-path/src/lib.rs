// SPDX-License-Identifier: MIT OR Apache-2.0

//! Toolpath result types shared by calculation, simulation, post-processing and
//! persistence (design D08 §2, D01 §1).
//!
//! A [`ToolpathResult`] is a sequence of [`Pass`]es in machining order; links
//! between passes are passes too. Segment endpoints are exact `f64` values and
//! consecutive segments share endpoints bitwise.

/// How far a part of the tool that does not cut (the holder, a shank, the
/// cutter above its flute length) may reach into the model or the stock and
/// still only touch it, mm. The collision check of calculation and the
/// checks of Simulate both allow this much, so Simulate does not report
/// what calculation accepted (#96).
pub const TOUCH: f64 = 1e-3;

/// How far the cutter above its flutes may go into the side of the stock and
/// still only touch it, mm. That part of the tool is as wide as the cutter, so
/// it touches every wall that the same cutter has made. Calculation and
/// Simulate both allow this much (#248).
pub const FLUTE_GAP: f64 = 0.02;

pub mod linearize;
pub mod pass;
pub mod segment;
pub mod wrap;

pub use linearize::linearize;
pub use pass::{CompSide, Pass, PassKind, PathError, PathStats, ToolpathResult};
pub use segment::{
    AxisPos, CycleKind, CycleParams, FeedRef, MarkerKind, Motion, MotionInfo, PersistId, Segment,
};
pub use wrap::{part_points, turn_pieces, turn_to_part, turned_length};
