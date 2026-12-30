// SPDX-License-Identifier: MIT OR Apache-2.0

//! Field metadata (D06 §3.3, D15 §1, §6).

use crate::project::SetupKind;
use std::fmt;

/// The five parameter groups of spec 03 §3.10.2, in file order.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Group {
    ToolParams,
    Geometry,
    Heights,
    Passes,
    Linking,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::ToolParams,
        Group::Geometry,
        Group::Heights,
        Group::Passes,
        Group::Linking,
    ];

    /// TOML key of the group table.
    pub fn key(self) -> &'static str {
        match self {
            Group::ToolParams => "tool_params",
            Group::Geometry => "geometry",
            Group::Heights => "heights",
            Group::Passes => "passes",
            Group::Linking => "linking",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_key(k: &str) -> Option<Group> {
        Group::ALL.into_iter().find(|g| g.key() == k)
    }
}

/// Invalidation class (D15 §1.8).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Class {
    /// Changes the toolpath result.
    R,
    /// Changes the post output only.
    P,
    /// Changes nothing computed.
    N,
}

/// Value kind of a field (D15 §1.3).
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum FieldKind {
    /// mm.
    Length,
    /// mm/min.
    Feed,
    /// rev/min.
    Speed,
    /// Degrees in the file.
    Angle,
    /// Seconds (D15b §1.1).
    Duration,
    Count,
    Bool,
    /// One of the listed snake_case strings.
    Enum(&'static [&'static str]),
    /// `{ ref, offset }` (D15 §2.4).
    Height,
    /// `{ ref, offset }` along X of W (D15b §1.4).
    XPos,
    /// A string (D15b §7).
    Text,
    /// Array of `{ body | face | edge = id }` (D15 §2.3.1).
    Selection,
    /// `[x, y, z]` in the model frame, mm.
    Point,
    /// Array of points.
    Points,
    /// Inline table with its own fields.
    Table(&'static [FieldMeta]),
    /// Array of inline tables with these fields: a list of tools (D19 §4.2).
    /// It is one value: its fields have no paths of their own.
    Tables(&'static [FieldMeta]),
}

/// A constant default.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum ConstVal {
    Num(f64),
    Bool(bool),
    Str(&'static str),
    /// `{ ref, offset }`.
    Height(&'static str, f64),
}

/// How a field gets its value when the key is absent (D15 §1.5).
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum DefaultRule {
    /// No value: the field is unset (e.g. `max_segment_length`).
    None,
    Const(ConstVal),
    /// The tool's cutting-data preset for the Setup's material.
    FromTool(&'static str),
    /// A formula over other resolved values; the text is for display.
    Computed(&'static str),
    /// `picked` when faces limit the toolpath
    /// ([`super::Params::limited_to_faces`]), else `whole` (#241).
    /// [`super::Params::default_of`] says which.
    ByFaces {
        whole: ConstVal,
        picked: ConstVal,
    },
}

/// One field of a parameter group.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct FieldMeta {
    pub key: &'static str,
    pub group: Group,
    pub kind: FieldKind,
    pub default: DefaultRule,
    pub class: Class,
    /// The inspector accepts an expression (D15 §1.6).
    pub expr: bool,
}

impl FieldMeta {
    /// The references a `Height` or `XPos` field may take.
    pub fn height_refs(&self) -> &'static [&'static str] {
        match self.kind {
            FieldKind::XPos => super::tables::X_REFS,
            _ if self.group == Group::Heights && self.key == "feed" => super::tables::FEED_REFS,
            _ => super::tables::HEIGHT_REFS,
        }
    }

    /// Fluent ids of the label and help (D15 §1.7).
    pub fn label_id(&self) -> String {
        format!("param-{}-label", self.key.replace('.', "-"))
    }

    pub fn help_id(&self) -> String {
        format!("param-{}-help", self.key.replace('.', "-"))
    }

    pub fn sub_fields(&self) -> &'static [FieldMeta] {
        match self.kind {
            FieldKind::Table(f) => f,
            _ => &[],
        }
    }

    /// The fields of each item of a list.
    pub fn item_fields(&self) -> &'static [FieldMeta] {
        match self.kind {
            FieldKind::Tables(f) => f,
            _ => &[],
        }
    }
}

/// Toolpath types with parameter definitions (D15 §3–§5, D15b §2–§3).
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ToolpathTypeId {
    Contour2d,
    Pocket2d,
    Parallel,
    Face,
    Trace,
    Chamfer2d,
    Bore,
    Drill,
    OptimisedLoad2d,
    Engrave,
    // 3-D finishing (D15b §5).
    Contour,
    Horizontal,
    Spiral,
    Scallop,
    SteepAndShallow,
    // 3-D roughing (D15b §4), rotary (D15b §6) and manual_nc (D15b §7).
    OptimisedLoad3d,
    Pocket3d,
    RotaryRough,
    RotaryAlongX,
    RotaryAroundA,
    RotarySpiral,
    ManualNc,
}

impl ToolpathTypeId {
    pub const ALL: [ToolpathTypeId; 22] = [
        ToolpathTypeId::Contour2d,
        ToolpathTypeId::Pocket2d,
        ToolpathTypeId::Parallel,
        ToolpathTypeId::Face,
        ToolpathTypeId::Trace,
        ToolpathTypeId::Chamfer2d,
        ToolpathTypeId::Bore,
        ToolpathTypeId::Drill,
        ToolpathTypeId::OptimisedLoad2d,
        ToolpathTypeId::Engrave,
        ToolpathTypeId::Contour,
        ToolpathTypeId::Horizontal,
        ToolpathTypeId::Spiral,
        ToolpathTypeId::Scallop,
        ToolpathTypeId::SteepAndShallow,
        ToolpathTypeId::OptimisedLoad3d,
        ToolpathTypeId::Pocket3d,
        ToolpathTypeId::RotaryRough,
        ToolpathTypeId::RotaryAlongX,
        ToolpathTypeId::RotaryAroundA,
        ToolpathTypeId::RotarySpiral,
        ToolpathTypeId::ManualNc,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ToolpathTypeId::Contour2d => "contour_2d",
            ToolpathTypeId::Pocket2d => "pocket_2d",
            ToolpathTypeId::Parallel => "parallel",
            ToolpathTypeId::Face => "face",
            ToolpathTypeId::Trace => "trace",
            ToolpathTypeId::Chamfer2d => "chamfer_2d",
            ToolpathTypeId::Bore => "bore",
            ToolpathTypeId::Drill => "drill",
            ToolpathTypeId::OptimisedLoad2d => "optimised_load_2d",
            ToolpathTypeId::Engrave => "engrave",
            ToolpathTypeId::Contour => "contour",
            ToolpathTypeId::Horizontal => "horizontal",
            ToolpathTypeId::Spiral => "spiral",
            ToolpathTypeId::Scallop => "scallop",
            ToolpathTypeId::SteepAndShallow => "steep_and_shallow",
            ToolpathTypeId::OptimisedLoad3d => "optimised_load_3d",
            ToolpathTypeId::Pocket3d => "pocket_3d",
            ToolpathTypeId::RotaryRough => "rotary_rough",
            ToolpathTypeId::RotaryAlongX => "rotary_along_x",
            ToolpathTypeId::RotaryAroundA => "rotary_around_a",
            ToolpathTypeId::RotarySpiral => "rotary_spiral",
            ToolpathTypeId::ManualNc => "manual_nc",
        }
    }

    pub fn parse(s: &str) -> Option<ToolpathTypeId> {
        ToolpathTypeId::ALL.into_iter().find(|t| t.as_str() == s)
    }

    /// Every field of the type, group by group, in canonical order.
    pub fn fields(self) -> &'static [FieldMeta] {
        match self {
            ToolpathTypeId::Contour2d => super::tables::CONTOUR_2D,
            ToolpathTypeId::Pocket2d => super::tables::POCKET_2D,
            ToolpathTypeId::Parallel => super::tables::PARALLEL,
            ToolpathTypeId::Face => super::tables::FACE,
            ToolpathTypeId::Trace => super::tables::TRACE,
            ToolpathTypeId::Chamfer2d => super::tables::CHAMFER_2D,
            ToolpathTypeId::Bore => super::tables::BORE,
            ToolpathTypeId::Drill => super::tables::DRILL,
            ToolpathTypeId::OptimisedLoad2d => super::tables::OPTIMISED_LOAD_2D,
            ToolpathTypeId::Engrave => super::tables::ENGRAVE,
            ToolpathTypeId::Contour => super::tables::CONTOUR,
            ToolpathTypeId::Horizontal => super::tables::HORIZONTAL,
            ToolpathTypeId::Spiral => super::tables::SPIRAL,
            ToolpathTypeId::Scallop => super::tables::SCALLOP,
            ToolpathTypeId::SteepAndShallow => super::tables::STEEP_AND_SHALLOW,
            ToolpathTypeId::OptimisedLoad3d => super::tables::OPTIMISED_LOAD_3D,
            ToolpathTypeId::Pocket3d => super::tables::POCKET_3D,
            ToolpathTypeId::RotaryRough => super::tables::ROTARY_ROUGH,
            ToolpathTypeId::RotaryAlongX => super::tables::ROTARY_ALONG_X,
            ToolpathTypeId::RotaryAroundA => super::tables::ROTARY_AROUND_A,
            ToolpathTypeId::RotarySpiral => super::tables::ROTARY_SPIRAL,
            ToolpathTypeId::ManualNc => super::tables::MANUAL_NC,
        }
    }

    /// 3-D types that follow the surface (D15 §5, D15b §5): stock to leave
    /// is a normal offset, `top` may equal `bottom`, and there are no
    /// ramps.
    pub fn follows_surface(self) -> bool {
        matches!(
            self,
            ToolpathTypeId::Parallel
                | ToolpathTypeId::Contour
                | ToolpathTypeId::Horizontal
                | ToolpathTypeId::Spiral
                | ToolpathTypeId::Scallop
                | ToolpathTypeId::SteepAndShallow
        )
    }

    /// The type's lifts and rapids down to an entry stop above the
    /// in-process stock left by the earlier toolpaths, not above the stock
    /// top (D08 §8.2). The 3-D finishing types do since 2026-11-03.
    pub fn links_over_stock(self) -> bool {
        self.follows_surface()
            || matches!(
                self,
                ToolpathTypeId::Contour2d
                    | ToolpathTypeId::Pocket2d
                    | ToolpathTypeId::Face
                    | ToolpathTypeId::Trace
                    | ToolpathTypeId::Chamfer2d
                    | ToolpathTypeId::Bore
                    | ToolpathTypeId::Drill
                    | ToolpathTypeId::OptimisedLoad2d
                    | ToolpathTypeId::Engrave
                    | ToolpathTypeId::OptimisedLoad3d
                    | ToolpathTypeId::Pocket3d
            )
    }

    /// The type takes the material it cuts out of the in-process stock for
    /// the toolpaths after it (D08 §7): every type that cuts, so all but
    /// `manual_nc` (#47).
    pub fn updates_stock(self) -> bool {
        self != ToolpathTypeId::ManualNc
    }

    /// The type also cuts its swept regions out of the stock's layers,
    /// which rest roughing reads level by level (D15 §1.9, D15b §1.10); the
    /// others lower the stock's top map only.
    pub fn updates_layers(self) -> bool {
        matches!(
            self,
            ToolpathTypeId::Contour2d
                | ToolpathTypeId::Pocket2d
                | ToolpathTypeId::Face
                | ToolpathTypeId::Trace
                | ToolpathTypeId::Chamfer2d
                | ToolpathTypeId::Bore
                | ToolpathTypeId::Drill
                | ToolpathTypeId::OptimisedLoad2d
                | ToolpathTypeId::Engrave
                | ToolpathTypeId::OptimisedLoad3d
                | ToolpathTypeId::Pocket3d
                | ToolpathTypeId::RotaryRough
        )
    }

    /// Rotary types run in `rotary` Setups only (D15b §1.2, §6).
    pub fn is_rotary(self) -> bool {
        matches!(
            self,
            ToolpathTypeId::RotaryRough
                | ToolpathTypeId::RotaryAlongX
                | ToolpathTypeId::RotaryAroundA
                | ToolpathTypeId::RotarySpiral
        )
    }

    /// The Setup kinds that offer the type (spec 03 §3.9.2, 04 §4.13, D19
    /// §4.1): rotary types in `rotary` Setups only, `manual_nc` everywhere,
    /// and in a Sheet the types that need no model. This is the one place
    /// that decides it; [`ToolpathTypeId::not_in`] gives the reason.
    pub fn allowed_setups(self) -> &'static [SetupKind] {
        use SetupKind as S;
        use ToolpathTypeId as T;
        match self {
            T::ManualNc => &S::ALL,
            T::RotaryRough | T::RotaryAlongX | T::RotaryAroundA | T::RotarySpiral => &[S::Rotary],
            T::Contour2d
            | T::Pocket2d
            | T::Face
            | T::Trace
            | T::Chamfer2d
            | T::Bore
            | T::Drill
            | T::OptimisedLoad2d
            | T::Engrave => &[S::ThreeAxis, S::Indexed, S::Sheet],
            T::Parallel
            | T::Contour
            | T::Horizontal
            | T::Spiral
            | T::Scallop
            | T::SteepAndShallow
            | T::OptimisedLoad3d
            | T::Pocket3d => &[S::ThreeAxis, S::Indexed],
        }
    }

    /// Why a Setup of `kind` does not offer the type; `None` when it does.
    /// On a Sheet the words follow the name of the type, and else "runs in".
    pub fn not_in(self, kind: SetupKind) -> Option<&'static str> {
        if self.allowed_setups().contains(&kind) {
            return None;
        }
        Some(match (kind, self.is_rotary()) {
            (SetupKind::Sheet, true) => "turns the part on a rotary axis",
            (SetupKind::Sheet, false) => "needs a 3D model",
            (_, true) => "rotary Setups",
            (_, false) => "three_axis and indexed Setups",
        })
    }

    /// The fields of one group.
    pub fn group_fields(self, g: Group) -> impl Iterator<Item = &'static FieldMeta> + Clone {
        self.fields().iter().filter(move |f| f.group == g)
    }
}

impl fmt::Display for ToolpathTypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
