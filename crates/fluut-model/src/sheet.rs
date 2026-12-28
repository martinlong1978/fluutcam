// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is special about toolpaths on a Sheet (D19 §2, §3.2, §4.1): a flat
//! drawing says nothing about depth, and there is no model whose heights a
//! toolpath could use.

use crate::params::{HeightSpec, PValue, Params, ToolpathTypeId};
use crate::project::{SetupKind, Toolpath};

/// Height references that mean nothing on a Sheet. The first two need a
/// model. The work zero is no place on the sheet: a new zero may change the
/// numbers of a program, and never what it cuts (D19 decision 9).
pub const HEIGHT_REFS_NOT_ON_A_SHEET: [&str; 3] = ["model_top", "model_bottom", "work_zero"];

/// The field that says how deep a toolpath cuts. On a Sheet it has no
/// default (D19 decision 12). `None`: the type has no such field, or does
/// not run on a Sheet.
pub fn depth_field(p: &Params) -> Option<&'static str> {
    use ToolpathTypeId as T;
    match p.kind() {
        T::Contour2d | T::Pocket2d | T::OptimisedLoad2d | T::Face | T::Bore | T::Drill => {
            Some("heights.bottom")
        }
        T::Trace => match p.get("passes.depth_mode") {
            Some(PValue::Enum(m)) if m == "curve" => Some("passes.curve_depth"),
            _ => Some("heights.bottom"),
        },
        // Shapes have the one, lines one of the others. Without a word about
        // lines there are shapes.
        T::Engrave => {
            let all = matches!(p.get("passes.lines"), Some(PValue::Enum(m)) if m == "all");
            let line = ["passes.line_width", "passes.line_depth"];
            match line.into_iter().find(|f| p.is_set(f)) {
                Some(f) if all || !p.is_set("passes.max_depth") => Some(f),
                None if all => Some("passes.line_depth"),
                _ => Some("passes.max_depth"),
            }
        }
        // The width of the chamfer and the angle of the tool give the depth.
        T::Chamfer2d => Some("passes.chamfer_width"),
        T::ManualNc => None,
        T::Parallel
        | T::Contour
        | T::Horizontal
        | T::Spiral
        | T::Scallop
        | T::SteepAndShallow
        | T::OptimisedLoad3d
        | T::Pocket3d
        | T::RotaryRough
        | T::RotaryAlongX
        | T::RotaryAroundA
        | T::RotarySpiral => None,
    }
}

/// The depth field of `p` when it has no value.
pub fn missing_depth(p: &Params) -> Option<&'static str> {
    depth_field(p).filter(|f| !p.is_set(f))
}

/// What a new toolpath gets in a Setup of `kind`. On a Sheet a new contour
/// cuts the part out, down to the underside of the sheet; it is the only type
/// whose depth is known (D19 decision 12). It also takes its sides from how
/// the curves lie in each other (`side = "auto"`, D19 §4.4). A depth or a
/// side that `t` has already stays.
pub fn new_toolpath(t: &mut Toolpath, kind: SetupKind) {
    if kind != SetupKind::Sheet || t.kind() != ToolpathTypeId::Contour2d {
        return;
    }
    let through = PValue::Height(HeightSpec::new("stock_bottom", 0.0));
    let auto = PValue::Enum("auto".into());
    for (key, value) in [("heights.bottom", through), ("passes.side", auto)] {
        if !t.params.is_set(key) {
            let set = t.params.set(key, Some(value));
            debug_assert!(set.is_ok(), "{set:?}");
        }
    }
}
