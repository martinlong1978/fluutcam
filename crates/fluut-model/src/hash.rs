// SPDX-License-Identifier: MIT OR Apache-2.0

//! Canonical inputs of the result and post hashes (D01 §4, D15 §1.8).
//!
//! The `ToolpathResult` node hashes its R inputs only: R fields, the tool
//! geometry, the R values of the tool preset and the Setup. P fields (feeds,
//! speed, names) go into the `PostOutput` node, so editing them keeps the
//! result.

use crate::params::Class;
use crate::project::{Project, Toolpath, write};
use crate::setup::ResolvedSetup;
use crate::tools::Tool;
use sha2::{Digest, Sha256};
use std::fmt::Write;

/// `sha256:<hex>` of `text`.
pub fn sha256_hex(text: &[u8]) -> String {
    let mut s = String::from("sha256:");
    for b in Sha256::digest(text) {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn opt(v: Option<f64>) -> String {
    v.map_or("-".into(), |x| format!("{x:?}"))
}

/// The tool fields that change a toolpath result: geometry and the R
/// values of the preset for `material`.
pub fn tool_r_text(tool: Option<&Tool>, material: Option<&str>) -> String {
    let Some(t) = tool else {
        return "tool = missing\n".into();
    };
    let p = t.preset(material);
    format!(
        "tool.shape = {:?}\ntool.diameter = {:?}\ntool.corner_radius = {:?}\n\
         tool.flute_length = {}\ntool.centre_cutting = {}\n\
         tool.half_angle_deg = {}\ntool.tip_diameter = {}\n\
         tool.point_angle_deg = {}\ntool.pitch = {}\n\
         preset.stepover = {}\n{}preset.step_down = {}\npreset.optimal_load = {}\n\
         tool.parts = {:?}\n",
        t.shape,
        t.diameter,
        // Of a V tool it only decides whether the tool may be used.
        t.corner_radius.unwrap_or(t.corner_radius()),
        opt(t.flute_length),
        t.centre_cutting,
        opt(t.half_angle_deg),
        opt(t.tip_diameter),
        opt(t.point_angle_deg),
        opt(t.pitch),
        opt(p.and_then(|p| p.stepover)),
        // Only when there is one, so that other results keep their hashes.
        p.and_then(|p| p.stepover_rough)
            .map_or_else(String::new, |v| format!("preset.stepover_rough = {v:?}\n")),
        opt(p.and_then(|p| p.step_down)),
        opt(p.and_then(|p| p.optimal_load)),
        // Holder, overall length and a wider shank: calculation avoids them
        // (spec 04 §4.14).
        t.parts(),
    )
}

/// The tool fields used only at post time.
pub fn tool_p_text(tool: Option<&Tool>, material: Option<&str>) -> String {
    let Some(t) = tool else {
        return "tool = missing\n".into();
    };
    let p = t.preset(material);
    format!(
        "tool.number = {}\ntool.name = {:?}\npreset.rpm = {}\npreset.feed = {}\npreset.plunge = {}\n",
        t.number,
        t.name,
        opt(p.and_then(|p| p.rpm)),
        opt(p.and_then(|p| p.feed)),
        opt(p.and_then(|p| p.plunge)),
    )
}

/// R inputs of a toolpath result, apart from the Setup and geometry.
pub fn toolpath_r_text(tp: &Toolpath, tool: Option<&Tool>, material: Option<&str>) -> String {
    format!(
        "type = {}\ntool = {}\n{}{}",
        tp.kind(),
        tp.tool_ref(),
        tool_r_text(tool, material),
        tp.params.class_text(Class::R)
    )
}

/// P inputs of a toolpath's post output.
pub fn toolpath_p_text(tp: &Toolpath, tool: Option<&Tool>, material: Option<&str>) -> String {
    format!(
        "name = {:?}\nenabled = {}\n{}{}",
        tp.name,
        tp.is_enabled(),
        tool_p_text(tool, material),
        tp.params.class_text(Class::P)
    )
}

/// Every resolved Setup field (all class R), without its toolpaths. The
/// resolved form makes a parent edit change every child's hash.
pub fn setup_text(r: &ResolvedSetup) -> String {
    let mut s = r.to_setup();
    // The name is display only (class N).
    s.name.clear();
    // The machine is the project's (#95): it changes the Setup's hash.
    let mut p = Project::new("", &r.machine);
    p.setups.push(std::sync::Arc::new(s));
    write(&p)
}
