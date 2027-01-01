// SPDX-License-Identifier: MIT OR Apache-2.0

//! Toolpath framework: 2-D regions, cutter queries and strategies (design
//! D07–D09).

mod between;
pub mod blind;
pub mod chain;
pub mod collision;
pub mod control;
pub mod copies;
pub mod cutter;
pub mod drive;
pub mod floors;
pub mod follow;
pub mod geometry;
mod gouge;
pub mod holes;
pub mod layout;
pub mod leads;
pub mod level;
pub mod link;
pub mod monitor;
pub mod moves;
pub mod optimised_load;
pub mod overhang;
pub mod path2;
pub mod radial;
pub mod region;
mod rings;
pub mod scallop;
pub mod section;
mod skin;
pub mod spike;
pub mod stock;
pub mod strategy;
pub mod surface;
pub mod toolpath;
pub mod waterline;

pub use monitor::{Cancelled, Monitor, Quiet};
pub use region::{Inside, Loop2, Region2, Seg2, Vertex};
pub use toolpath::{
    CamError, Generated, Role, RotaryAxisInfo, RotaryInfo, StrategyInput, ToolpathType, calculate,
    find, registry,
};
