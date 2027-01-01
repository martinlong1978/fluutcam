// SPDX-License-Identifier: MIT OR Apache-2.0

//! The ribbon (S 08 §8.3): workflow stages, their groups of commands, and
//! when each command is enabled. The ribbon holds commands only, never
//! parameters.
//!
//! A command whose operation does not exist yet ([`Command::wired`] is
//! false, today the Library stage) shows, disabled, with a hover text
//! saying it is coming.

use super::height_pick::{HeightRow, HeightsVm};
use super::playback::{Playback, PlaybackVm, StockColour};
use super::setup::{FixtureKind, based_on};
use super::shortcuts::{Chord, Keymap};
use super::timeline::Strip;
use super::tree;
use super::view2d::View2d;
use super::{Display, Selection, bodies, paths};
use crate::jobs::Jobs;
use crate::posts::untested_note;
use crate::scene::PathFrame;
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::artwork::draw::Tool;
use crate::vm::artwork::edit::why_not_centre;
use fluut_core::artwork::{User, users};
use fluut_model::ToolpathTypeId;
use fluut_model::project::{Row, SetupKind, TOOL_LIST, Toolpath, half_id, rows, tool_list_field};

/// A workflow stage: one ribbon tab (D13 §2).
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    #[default]
    Model,
    Setup,
    /// The artwork on a Sheet (D19 §5.3).
    Draw,
    Toolpaths,
    Simulate,
    Post,
    Library,
}

impl Stage {
    pub const ALL: [Stage; 7] = [
        Stage::Model,
        Stage::Setup,
        Stage::Draw,
        Stage::Toolpaths,
        Stage::Simulate,
        Stage::Post,
        Stage::Library,
    ];

    pub fn label(self) -> String {
        tr(match self {
            Stage::Model => "ribbon-stage-model",
            Stage::Setup => "ribbon-stage-setup",
            Stage::Draw => "ribbon-stage-draw",
            Stage::Toolpaths => "ribbon-stage-toolpaths",
            Stage::Simulate => "ribbon-stage-simulate",
            Stage::Post => "ribbon-stage-post",
            Stage::Library => "ribbon-stage-library",
        })
    }
}

/// A toolpath gallery (04 §4.13). Multi-axis has no v1 types, so no gallery.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Category {
    TwoD,
    Holes,
    ThreeD,
    Rotary,
    Utility,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::TwoD,
        Category::Holes,
        Category::ThreeD,
        Category::Rotary,
        Category::Utility,
    ];

    /// The implemented types of the gallery, in catalogue order.
    pub fn types(self) -> &'static [ToolpathTypeId] {
        use ToolpathTypeId as T;
        match self {
            Category::TwoD => &[
                T::Face,
                T::OptimisedLoad2d,
                T::Pocket2d,
                T::Contour2d,
                T::Trace,
                T::Engrave,
                T::Chamfer2d,
                T::Bore,
            ],
            Category::Holes => &[T::Drill],
            Category::ThreeD => &[
                T::OptimisedLoad3d,
                T::Pocket3d,
                T::Parallel,
                T::Contour,
                T::Horizontal,
                T::Spiral,
                T::Scallop,
                T::SteepAndShallow,
            ],
            Category::Rotary => &[
                T::RotaryRough,
                T::RotaryAlongX,
                T::RotaryAroundA,
                T::RotarySpiral,
            ],
            Category::Utility => &[T::ManualNc],
        }
    }

    /// Whether Setups of `kind` may hold the types of this gallery
    /// (03 §3.9.2, 04 §4.13). The model decides it for each type; the types
    /// of one gallery go together.
    pub fn allowed_in(self, kind: SetupKind) -> bool {
        (self.types().iter()).any(|t| t.allowed_setups().contains(&kind))
    }

    fn label(self) -> String {
        tr(match self {
            Category::TwoD => "ribbon-gallery-2d",
            Category::Holes => "ribbon-gallery-holes",
            Category::ThreeD => "ribbon-gallery-3d",
            Category::Rotary => "ribbon-gallery-rotary",
            Category::Utility => "ribbon-gallery-utility",
        })
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Command {
    NewProject,
    Open,
    Save,
    SaveAs,
    ImportModel,
    Reimport,
    Undo,
    Redo,
    NewSetup(SetupKind),
    /// The menu of the kinds of a new Setup: what a context menu offers
    /// instead of the ribbon's group (#136).
    NewSetupMenu,
    /// The menu of the kinds a Setup based on the current one can have
    /// (#26). Run by itself, it makes one of the parent's kind.
    NewSetupBasedOn,
    /// A Setup of this kind, based on the current Setup.
    NewBasedOn(SetupKind),
    /// The menu of the Setups the current one can be based on.
    BaseOn,
    /// Copies the inherited values into the current Setup and bases it on
    /// no other.
    Detach,
    Stock,
    WorkZero,
    /// The menu of the fixtures the current Setup can have (#129).
    AddFixtureMenu,
    /// Add a fixture that fits the stock to the current Setup.
    AddFixture(FixtureKind),
    AddToolpath(ToolpathTypeId),
    CalculateSelected,
    Calculate,
    Simulate,
    StepBack,
    PlayPause,
    StepForward,
    Post,
    /// The list of posts the project's programs can be written with (#69).
    ChoosePost,
    Cancel,
    ImportTools,
    AddToolLibrary,
    ImportPost,
    LibraryTools,
    LibraryMachines,
    LibraryPosts,
    /// Open the data folder in the file manager (#228).
    OpenDataFolder,
    /// Turn the view 90° clockwise about the line of sight (#30).
    RollClockwise,
    /// Turn the view 90° anticlockwise about the line of sight (#30).
    RollAnticlockwise,
    /// Draw rotary toolpaths in machine space instead of wrapped round the
    /// part, or back (#44). A view option: it changes no project.
    MachineAxes,
    /// Show the simulated stock in place of the model's faces, or not
    /// (#214). A view option of the Simulate stage.
    ShowStock,
    /// Show or hide every drawn toolpath (#247).
    ShowToolpaths,
    /// Rename the selected Setup or toolpath (#27).
    Rename,
    MoveUp,
    MoveDown,
    /// Copy the selected Setup or toolpath to just after itself.
    Duplicate,
    /// Turn the selected toolpath off, or on again.
    ToggleEnabled,
    /// One more tool for the selected toolpath, which makes a list of its one
    /// tool (#144).
    AddTool,
    /// Back from a list of tools to the first of them.
    OneTool,
    /// Remove the selected Setup or toolpath.
    Delete,
    /// Makes a V inlay of the selected artwork (#147).
    AddInlay,
    /// From one half of an inlay to the other.
    OtherHalf,
    /// The two halves of an inlay as they go together.
    ShowFit,
    /// Open the Machines window at the machine of the selected Setup.
    EditMachine,
    /// Update the linked models from their files.
    UpdateLinked,
    /// Say that the picks of the selected Setup or toolpath are right as
    /// they are, after the model file changed (#178).
    ConfirmPicks,
    /// Pick the lower faces that a message of the selected toolpath names,
    /// beside its floors (#238).
    PickLower,
    /// Pick on the model the height of the row picked last, or Bottom
    /// (#242).
    PickHeight,
    /// The menu of the height commands.
    PickHeightMenu,
    /// Pick the height of one row on the model.
    PickHeightOf(HeightRow),
    /// Give one row the number it has now, with no tie to the model.
    UseHeightNumber(HeightRow),
    /// Draw the height of one row on the model; a toggle.
    ShowHeight(HeightRow),
    /// Give one row its default again.
    ResetHeight(HeightRow),
    /// The menu of the toolpath types the current Setup can hold: what a
    /// context menu offers instead of the galleries.
    AddToolpathMenu,
    /// Hide the selected body (or the body of the selected face), or show
    /// it again (#61). A view state: it changes no project.
    ToggleBody,
    /// Show the selected body alone.
    IsolateBody,
    /// Show every body again.
    ShowAllBodies,
    /// Measure between picks on the model; a toggle.
    Measure,
    /// A clipping plane through the model; a toggle.
    SectionView,
    /// Show the program timeline, or fold it to one line; a toggle (#59).
    Timeline,
    /// Open the Templates window to make a Setup or a toolpath from a
    /// template (#54).
    NewFromTemplate,
    /// Open the Templates window to save the selected Setup or toolpath as
    /// a template (#54).
    SaveAsTemplate,
    /// Take the selected tool library out of the project (#72).
    RemoveToolLibrary,
    /// The list of the undo steps (#112).
    History,
    /// The window that changes the keyboard shortcuts (#112).
    Shortcuts,
    /// Bring a drawing onto the current Sheet (#137).
    PlaceArtwork,
    /// Put the selected artwork in the middle of its Sheet (#137).
    CentreArtwork,
    /// Turn it a quarter counter-clockwise.
    TurnArtwork,
    /// Exchange its left and right.
    MirrorArtwork,
    /// Select all artwork that the current Sheet shows.
    SelectArtwork,
    /// Show the Sheet flat from above, or in 3D (#138).
    FlatView,
    /// Show the grid of the 2D view (#138).
    Grid,
    /// Let drags catch at places, at the sheet and at the grid (#138).
    Snap,
    /// Draw a shape on the current Sheet (#139).
    Draw(Tool),
}

/// The kind of object a context menu belongs to (#27).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Target {
    /// The model, in the Browser.
    Model,
    /// A body of the model, in the Browser (#61).
    Body,
    Setup,
    Toolpath,
    /// A half of an inlay.
    Inlay,
    /// A face picked in the viewport.
    Face,
    /// An edge picked in the viewport.
    Edge,
    /// A tool library of the project, in the Browser.
    ToolLibrary,
    /// Artwork on a Sheet, or on none (D19 §5.3).
    Artwork,
    /// The viewport where nothing is picked.
    Background,
}

impl Target {
    pub const ALL: [Target; 10] = [
        Target::Model,
        Target::Body,
        Target::Setup,
        Target::Toolpath,
        Target::Inlay,
        Target::Face,
        Target::Edge,
        Target::ToolLibrary,
        Target::Artwork,
        Target::Background,
    ];

    pub fn of(selection: &Selection) -> Target {
        match selection {
            Selection::None => Target::Background,
            Selection::Setup(_) => Target::Setup,
            Selection::Toolpath(_) => Target::Toolpath,
            Selection::Half { .. } => Target::Inlay,
            Selection::Face { .. } => Target::Face,
            Selection::Body(_) => Target::Body,
            Selection::Edge { .. } => Target::Edge,
            Selection::Model => Target::Model,
            Selection::ToolLibrary(_) => Target::ToolLibrary,
            Selection::Artwork(_) => Target::Artwork,
        }
    }
}

impl Command {
    /// Every command, each once.
    pub fn all() -> Vec<Command> {
        let mut v = vec![
            Command::NewProject,
            Command::Open,
            Command::Save,
            Command::SaveAs,
            Command::ImportModel,
            Command::Reimport,
            Command::Undo,
            Command::Redo,
        ];
        v.extend(SetupKind::ALL.map(Command::NewSetup));
        v.extend([Command::NewSetupMenu, Command::NewSetupBasedOn]);
        v.extend(SetupKind::ALL.map(Command::NewBasedOn));
        v.extend([
            Command::BaseOn,
            Command::Detach,
            Command::Stock,
            Command::WorkZero,
            Command::AddFixtureMenu,
        ]);
        v.extend(FixtureKind::ALL.map(Command::AddFixture));
        v.extend(ToolpathTypeId::ALL.map(Command::AddToolpath));
        v.extend([
            Command::CalculateSelected,
            Command::Calculate,
            Command::Simulate,
            Command::StepBack,
            Command::PlayPause,
            Command::StepForward,
            Command::Post,
            Command::ChoosePost,
            Command::Cancel,
            Command::ImportTools,
            Command::AddToolLibrary,
            Command::ImportPost,
            Command::LibraryTools,
            Command::LibraryMachines,
            Command::LibraryPosts,
            Command::OpenDataFolder,
            Command::RollClockwise,
            Command::RollAnticlockwise,
            Command::MachineAxes,
            Command::ShowStock,
            Command::ShowToolpaths,
            Command::Rename,
            Command::MoveUp,
            Command::MoveDown,
            Command::Duplicate,
            Command::ToggleEnabled,
            Command::AddTool,
            Command::OneTool,
            Command::Delete,
            Command::AddInlay,
            Command::OtherHalf,
            Command::ShowFit,
            Command::EditMachine,
            Command::UpdateLinked,
            Command::ConfirmPicks,
            Command::PickLower,
            Command::PickHeight,
            Command::PickHeightMenu,
            Command::AddToolpathMenu,
            Command::ToggleBody,
            Command::IsolateBody,
            Command::ShowAllBodies,
            Command::Measure,
            Command::SectionView,
            Command::Timeline,
            Command::NewFromTemplate,
            Command::SaveAsTemplate,
            Command::History,
            Command::Shortcuts,
            Command::RemoveToolLibrary,
        ]);
        v.extend(draw::COMMANDS);
        for r in HeightRow::ALL {
            v.extend([
                Command::PickHeightOf(r),
                Command::UseHeightNumber(r),
                Command::ShowHeight(r),
                Command::ResetHeight(r),
            ]);
        }
        v
    }

    /// A command that is on or off: shown pressed in the ribbon, as a check
    /// box in a menu or panel.
    pub fn is_toggle(self) -> bool {
        matches!(
            self,
            Command::MachineAxes
                | Command::ShowStock
                | Command::ShowToolpaths
                | Command::Measure
                | Command::SectionView
                | Command::Timeline
                | Command::ShowHeight(_)
                | Command::FlatView
                | Command::Grid
                | Command::Snap
                | Command::Draw(_)
        )
    }

    /// The objects whose context menu offers the command, because it acts
    /// on them (#27). The ribbon, the menus and the inspector share it.
    pub fn targets(self) -> &'static [Target] {
        use Target as T;
        match self {
            Command::ImportModel | Command::UpdateLinked => &[T::Model],
            Command::Reimport => &[T::Model, T::Artwork],
            Command::NewSetup(_) | Command::NewSetupMenu => &[T::Model, T::Background],
            Command::NewSetupBasedOn
            | Command::NewBasedOn(_)
            | Command::BaseOn
            | Command::Detach
            | Command::EditMachine => &[T::Setup],
            // The project's, shown with its machine.
            Command::ChoosePost => &[T::Setup, T::Background],
            Command::Stock
            | Command::WorkZero
            | Command::AddFixtureMenu
            | Command::AddFixture(_) => &[T::Setup, T::Face, T::Edge, T::Background],
            Command::Rename
            | Command::MoveUp
            | Command::MoveDown
            | Command::Delete
            | Command::Duplicate => &[T::Setup, T::Toolpath, T::Inlay, T::Artwork],
            Command::ConfirmPicks => &[T::Setup, T::Toolpath],
            Command::PickLower
            | Command::PickHeight
            | Command::PickHeightMenu
            | Command::PickHeightOf(_)
            | Command::UseHeightNumber(_)
            | Command::ShowHeight(_)
            | Command::ResetHeight(_) => &[T::Toolpath],
            Command::ToggleEnabled | Command::AddTool | Command::OneTool => {
                &[T::Toolpath, T::Inlay]
            }
            Command::OtherHalf | Command::ShowFit => &[T::Inlay],
            Command::AddInlay => &[T::Setup, T::Artwork, T::Background],
            Command::AddToolpath(_) | Command::AddToolpathMenu => {
                &[T::Setup, T::Face, T::Edge, T::Artwork, T::Background]
            }
            Command::CalculateSelected => &[
                T::Setup,
                T::Toolpath,
                T::Inlay,
                T::Face,
                T::Edge,
                T::Artwork,
            ],
            Command::Simulate => &[
                T::Setup,
                T::Toolpath,
                T::Inlay,
                T::Face,
                T::Edge,
                T::Artwork,
                T::Background,
            ],
            Command::RollClockwise | Command::RollAnticlockwise => &[T::Background],
            // The viewport's menu has it as a view command too.
            Command::MachineAxes => &[T::Toolpath],
            Command::ToggleBody => &[T::Body, T::Face, T::Edge, T::Artwork, T::Toolpath, T::Inlay],
            Command::IsolateBody => &[T::Body, T::Face, T::Edge, T::Toolpath, T::Inlay],
            Command::ShowAllBodies => &[
                T::Model,
                T::Body,
                T::Face,
                T::Edge,
                T::Toolpath,
                T::Inlay,
                T::Background,
            ],
            Command::NewFromTemplate => &[T::Setup, T::Toolpath, T::Face, T::Edge, T::Background],
            Command::SaveAsTemplate => &[T::Setup, T::Toolpath],
            Command::CentreArtwork | Command::TurnArtwork | Command::MirrorArtwork => &[T::Artwork],
            Command::PlaceArtwork | Command::SelectArtwork | Command::FlatView => {
                &[T::Setup, T::Background]
            }
            Command::Grid | Command::Snap | Command::Draw(_) => &[T::Background],
            Command::RemoveToolLibrary | Command::AddToolLibrary | Command::LibraryTools => {
                &[T::ToolLibrary]
            }
            _ => &[],
        }
    }

    /// The turn of the camera's roll this command asks for, radians:
    /// clockwise turns the model clockwise on the screen, which lowers the
    /// roll. `None` for the other commands.
    #[must_use]
    pub fn roll_turn(self) -> Option<f32> {
        match self {
            Command::RollClockwise => Some(-crate::viewport::camera::ROLL_STEP),
            Command::RollAnticlockwise => Some(crate::viewport::camera::ROLL_STEP),
            _ => None,
        }
    }

    /// Stable id, for scripts and tests (D13 §3).
    pub fn id(self) -> &'static str {
        use ToolpathTypeId as T;
        match self {
            Command::NewProject => "project.new",
            Command::Open => "project.open",
            Command::Save => "project.save",
            Command::SaveAs => "project.save_as",
            Command::ImportModel => "model.import",
            Command::Reimport => "model.reimport",
            Command::Undo => "edit.undo",
            Command::Redo => "edit.redo",
            Command::NewSetup(SetupKind::ThreeAxis) => "setup.new_3axis",
            Command::NewSetup(SetupKind::Rotary) => "setup.new_rotary",
            Command::NewSetup(SetupKind::Indexed) => "setup.new_indexed",
            Command::NewSetup(SetupKind::Sheet) => "setup.new_sheet",
            Command::NewSetupMenu => "setup.new_menu",
            Command::NewSetupBasedOn => "setup.new_based_on",
            Command::NewBasedOn(SetupKind::ThreeAxis) => "setup.new_based_on:three_axis",
            Command::NewBasedOn(SetupKind::Rotary) => "setup.new_based_on:rotary",
            Command::NewBasedOn(SetupKind::Indexed) => "setup.new_based_on:indexed",
            Command::NewBasedOn(SetupKind::Sheet) => "setup.new_based_on:sheet",
            Command::BaseOn => "setup.base_on",
            Command::Detach => "setup.detach",
            Command::Stock => "setup.stock",
            Command::WorkZero => "setup.work_zero",
            Command::AddFixtureMenu => "setup.add_fixture_menu",
            Command::AddFixture(k) => match k {
                FixtureKind::Chuck => "setup.add_fixture:chuck",
                FixtureKind::Tailstock => "setup.add_fixture:tailstock",
                FixtureKind::Clamp => "setup.add_fixture:clamp",
                FixtureKind::Vise => "setup.add_fixture:vise",
            },
            Command::AddToolpath(t) => match t {
                T::Contour2d => "toolpath.add:contour_2d",
                T::Pocket2d => "toolpath.add:pocket_2d",
                T::Parallel => "toolpath.add:parallel",
                T::Face => "toolpath.add:face",
                T::Trace => "toolpath.add:trace",
                T::Chamfer2d => "toolpath.add:chamfer_2d",
                T::Bore => "toolpath.add:bore",
                T::Drill => "toolpath.add:drill",
                T::OptimisedLoad2d => "toolpath.add:optimised_load_2d",
                T::Engrave => "toolpath.add:engrave",
                T::Contour => "toolpath.add:contour",
                T::Horizontal => "toolpath.add:horizontal",
                T::Spiral => "toolpath.add:spiral",
                T::Scallop => "toolpath.add:scallop",
                T::SteepAndShallow => "toolpath.add:steep_and_shallow",
                T::OptimisedLoad3d => "toolpath.add:optimised_load_3d",
                T::Pocket3d => "toolpath.add:pocket_3d",
                T::RotaryRough => "toolpath.add:rotary_rough",
                T::RotaryAlongX => "toolpath.add:rotary_along_x",
                T::RotaryAroundA => "toolpath.add:rotary_around_a",
                T::RotarySpiral => "toolpath.add:rotary_spiral",
                T::ManualNc => "toolpath.add:manual_nc",
            },
            Command::CalculateSelected => "toolpath.calculate_selected",
            Command::Calculate => "toolpath.calculate_all",
            Command::Simulate => "simulation.run",
            Command::StepBack => "simulation.step_back",
            Command::PlayPause => "simulation.play_pause",
            Command::StepForward => "simulation.step_forward",
            Command::Post => "post.all",
            Command::ChoosePost => "post.choose",
            Command::Cancel => "job.cancel",
            Command::ImportTools => "library.import_tools",
            Command::AddToolLibrary => "library.add_tool_library",
            Command::ImportPost => "library.import_post",
            Command::LibraryTools => "library.tools",
            Command::LibraryMachines => "library.machines",
            Command::LibraryPosts => "library.posts",
            Command::OpenDataFolder => "library.open_data",
            Command::RollClockwise => "view.roll_cw",
            Command::RollAnticlockwise => "view.roll_ccw",
            Command::MachineAxes => "view.machine_axes",
            Command::ShowStock => "view.show_stock",
            Command::ShowToolpaths => "view.show_toolpaths",
            Command::Rename => "selection.rename",
            Command::MoveUp => "selection.move_up",
            Command::MoveDown => "selection.move_down",
            Command::Duplicate => "selection.duplicate",
            Command::ToggleEnabled => "toolpath.toggle_enabled",
            Command::AddTool => "toolpath.add_tool",
            Command::OneTool => "toolpath.one_tool",
            Command::Delete => "selection.delete",
            Command::AddInlay => "toolpath.add_inlay",
            Command::OtherHalf => "inlay.other_half",
            Command::ShowFit => "inlay.show_fit",
            Command::EditMachine => "setup.edit_machine",
            Command::UpdateLinked => "model.update_linked",
            Command::ConfirmPicks => "selection.confirm_picks",
            Command::PickLower => "toolpath.pick_lower",
            Command::PickHeight => "toolpath.pick_height",
            Command::PickHeightMenu => "toolpath.pick_height_menu",
            Command::PickHeightOf(r) => match r {
                HeightRow::Bottom => "toolpath.pick_height:bottom",
                HeightRow::Top => "toolpath.pick_height:top",
                HeightRow::Feed => "toolpath.pick_height:feed",
                HeightRow::Retract => "toolpath.pick_height:retract",
                HeightRow::Clearance => "toolpath.pick_height:clearance",
            },
            Command::UseHeightNumber(r) => match r {
                HeightRow::Bottom => "toolpath.height_number:bottom",
                HeightRow::Top => "toolpath.height_number:top",
                HeightRow::Feed => "toolpath.height_number:feed",
                HeightRow::Retract => "toolpath.height_number:retract",
                HeightRow::Clearance => "toolpath.height_number:clearance",
            },
            Command::ShowHeight(r) => match r {
                HeightRow::Bottom => "toolpath.height_show:bottom",
                HeightRow::Top => "toolpath.height_show:top",
                HeightRow::Feed => "toolpath.height_show:feed",
                HeightRow::Retract => "toolpath.height_show:retract",
                HeightRow::Clearance => "toolpath.height_show:clearance",
            },
            Command::ResetHeight(r) => match r {
                HeightRow::Bottom => "toolpath.height_reset:bottom",
                HeightRow::Top => "toolpath.height_reset:top",
                HeightRow::Feed => "toolpath.height_reset:feed",
                HeightRow::Retract => "toolpath.height_reset:retract",
                HeightRow::Clearance => "toolpath.height_reset:clearance",
            },
            Command::AddToolpathMenu => "toolpath.add_menu",
            Command::ToggleBody => "model.toggle_body",
            Command::IsolateBody => "model.isolate_body",
            Command::ShowAllBodies => "model.show_all_bodies",
            Command::Measure => "view.measure",
            Command::SectionView => "view.section",
            Command::Timeline => "view.timeline",
            Command::NewFromTemplate => "template.new_from",
            Command::SaveAsTemplate => "template.save_as",
            Command::History => "edit.history",
            Command::RemoveToolLibrary => "library.remove_tool_library",
            Command::Shortcuts => "view.shortcuts",
            Command::PlaceArtwork => "artwork.place",
            Command::CentreArtwork => "artwork.centre",
            Command::TurnArtwork => "artwork.turn_90",
            Command::MirrorArtwork => "artwork.mirror",
            Command::SelectArtwork => "artwork.select_all",
            Command::FlatView => "view.flat",
            Command::Grid => "view.grid",
            Command::Snap => "view.snap",
            Command::Draw(t) => match t {
                Tool::Rectangle => "draw.rectangle",
                Tool::Circle => "draw.circle",
                Tool::Line => "draw.line",
                Tool::Ellipse => "draw.ellipse",
                Tool::Polygon => "draw.polygon",
                Tool::Star => "draw.star",
                Tool::Slot => "draw.slot",
            },
        }
    }

    /// The height row that a command is about, and the key of its label.
    fn of_row(self) -> Option<(&'static str, HeightRow)> {
        match self {
            Command::PickHeightOf(r) => Some(("ribbon-pick-height-of", r)),
            Command::UseHeightNumber(r) => Some(("ribbon-height-number-of", r)),
            Command::ShowHeight(r) => Some(("ribbon-height-show-of", r)),
            Command::ResetHeight(r) => Some(("ribbon-height-reset-of", r)),
            _ => None,
        }
    }

    pub fn label(self) -> String {
        if let Command::AddToolpath(t) = self {
            return tr(&format!("toolpath-type-{}", t.as_str()));
        }
        if let Command::AddFixture(k) = self {
            return tr(&format!("ribbon-add-{}", k.as_str()));
        }
        if let Some((id, row)) = self.of_row() {
            return tr_args(id, &[("height", &row.label())]);
        }
        tr(match self {
            Command::NewProject => "ribbon-new-project",
            Command::Open => "ribbon-open",
            Command::Save => "ribbon-save",
            Command::SaveAs => "ribbon-save-as",
            Command::ImportModel => "ribbon-import-model",
            Command::Reimport => "ribbon-reimport",
            Command::Undo => "ribbon-undo",
            Command::Redo => "ribbon-redo",
            Command::NewSetup(SetupKind::ThreeAxis) => "ribbon-new-setup-3axis",
            Command::NewSetup(SetupKind::Rotary) => "ribbon-new-setup-rotary",
            Command::NewSetup(SetupKind::Indexed) => "ribbon-new-setup-indexed",
            Command::NewSetup(SetupKind::Sheet) => "ribbon-new-setup-sheet",
            Command::NewSetupMenu => "ribbon-group-new-setup",
            Command::NewSetupBasedOn => "ribbon-new-setup-based-on",
            Command::NewBasedOn(SetupKind::ThreeAxis) => "ribbon-new-based-on-3axis",
            Command::NewBasedOn(SetupKind::Rotary) => "ribbon-new-based-on-rotary",
            Command::NewBasedOn(SetupKind::Indexed) => "ribbon-new-based-on-indexed",
            Command::NewBasedOn(SetupKind::Sheet) => "setup-kind-sheet",
            Command::BaseOn => "ribbon-base-on",
            Command::Detach => "ribbon-detach",
            Command::Stock => "ribbon-stock",
            Command::WorkZero => "ribbon-work-zero",
            Command::AddFixtureMenu => "ribbon-add-fixture",
            Command::CalculateSelected => "ribbon-calculate-selected",
            Command::Calculate => "ribbon-calculate-all",
            Command::Simulate => "ribbon-simulate",
            Command::StepBack => "ribbon-step-back",
            Command::PlayPause => "ribbon-play-pause",
            Command::StepForward => "ribbon-step-forward",
            Command::Post => "ribbon-post",
            Command::ChoosePost => "ribbon-choose-post",
            Command::Cancel => "ribbon-cancel",
            Command::ImportTools => "ribbon-import-tools",
            Command::AddToolLibrary => "ribbon-add-tool-library",
            Command::ImportPost => "ribbon-import-post",
            Command::LibraryTools => "ribbon-library-tools",
            Command::LibraryMachines => "ribbon-library-machines",
            Command::LibraryPosts => "ribbon-library-posts",
            Command::OpenDataFolder => "ribbon-open-data",
            Command::RollClockwise => "ribbon-roll-cw",
            Command::RollAnticlockwise => "ribbon-roll-ccw",
            Command::MachineAxes => "ribbon-machine-axes",
            Command::ShowStock => "ribbon-show-stock",
            Command::ShowToolpaths => "ribbon-show-toolpaths",
            Command::Rename => "ribbon-rename",
            Command::MoveUp => "ribbon-move-up",
            Command::MoveDown => "ribbon-move-down",
            Command::Duplicate => "ribbon-duplicate",
            Command::ToggleEnabled => "ribbon-disable",
            Command::AddTool => "ribbon-add-tool",
            Command::OneTool => "ribbon-one-tool",
            Command::Delete => "ribbon-delete",
            Command::AddInlay => "ribbon-v-inlay",
            Command::OtherHalf => "ribbon-other-half",
            Command::ShowFit => "ribbon-show-fit",
            Command::EditMachine => "ribbon-edit-machine",
            Command::UpdateLinked => "ribbon-update-linked",
            Command::ConfirmPicks => "ribbon-confirm-picks",
            Command::PickLower => "ribbon-pick-lower",
            Command::PickHeight => "ribbon-pick-height",
            Command::PickHeightMenu => "ribbon-pick-height-menu",
            Command::PickHeightOf(_)
            | Command::UseHeightNumber(_)
            | Command::ShowHeight(_)
            | Command::ResetHeight(_) => unreachable!("returned above"),
            Command::AddToolpathMenu => "ribbon-add-toolpath",
            Command::ToggleBody => "ribbon-hide-body",
            Command::IsolateBody => "ribbon-isolate-body",
            Command::ShowAllBodies => "ribbon-show-all-bodies",
            Command::Measure => "ribbon-measure",
            Command::SectionView => "ribbon-section-view",
            Command::Timeline => "ribbon-timeline",
            Command::NewFromTemplate => "ribbon-new-from-template",
            Command::SaveAsTemplate => "ribbon-save-as-template",
            Command::History => "ribbon-history",
            Command::RemoveToolLibrary => "ribbon-remove-tool-library",
            Command::Shortcuts => "ribbon-shortcuts",
            Command::PlaceArtwork => "ribbon-place-artwork",
            Command::CentreArtwork => "ribbon-centre-artwork",
            Command::TurnArtwork => "ribbon-turn-artwork",
            Command::MirrorArtwork => "ribbon-mirror-artwork",
            Command::SelectArtwork => "ribbon-select-artwork",
            Command::FlatView => "ribbon-flat-view",
            Command::Grid => "ribbon-grid",
            Command::Snap => "ribbon-snap",
            Command::Draw(t) => t.label(),
            Command::AddToolpath(_) | Command::AddFixture(_) => unreachable!("returned above"),
        })
    }

    /// Name of the icon: a file stem in `assets/icons/`.
    pub fn icon(self) -> &'static str {
        use ToolpathTypeId as T;
        match self {
            Command::NewProject => "new-project",
            Command::Open => "open",
            Command::Save => "save",
            Command::SaveAs => "save-as",
            Command::ImportModel => "import",
            Command::Reimport => "reimport",
            Command::Undo => "undo",
            Command::Redo => "redo",
            Command::NewSetup(SetupKind::ThreeAxis) | Command::NewSetupMenu => "new-setup-3axis",
            Command::NewSetup(SetupKind::Sheet) => "new-setup-sheet",
            Command::NewSetup(SetupKind::Rotary) => "new-setup-rotary",
            Command::NewSetup(SetupKind::Indexed) => "new-setup-indexed",
            Command::NewSetupBasedOn => "new-setup-based-on",
            Command::NewBasedOn(SetupKind::ThreeAxis) => "new-setup-3axis",
            Command::NewBasedOn(SetupKind::Sheet) => "new-setup-sheet",
            Command::NewBasedOn(SetupKind::Rotary) => "new-setup-rotary",
            Command::NewBasedOn(SetupKind::Indexed) => "new-setup-indexed",
            Command::BaseOn => "base-on",
            Command::Detach => "detach",
            Command::Stock => "stock",
            Command::WorkZero => "work-zero",
            Command::AddFixtureMenu | Command::AddFixture(_) => "add-fixture",
            Command::AddToolpath(t) => match t {
                T::Contour2d => "tp-contour-2d",
                T::Pocket2d => "tp-pocket-2d",
                T::Parallel => "tp-parallel",
                T::Face => "tp-face",
                T::Trace => "tp-trace",
                T::Chamfer2d => "tp-chamfer-2d",
                T::Bore => "tp-bore",
                T::Drill => "tp-drill",
                T::OptimisedLoad2d => "tp-optimised-load-2d",
                T::Engrave => "tp-engrave",
                T::Contour => "tp-contour",
                T::Horizontal => "tp-horizontal",
                T::Spiral => "tp-spiral",
                T::Scallop => "tp-scallop",
                T::SteepAndShallow => "tp-steep-and-shallow",
                T::OptimisedLoad3d => "tp-optimised-load-3d",
                T::Pocket3d => "tp-pocket-3d",
                T::RotaryRough => "tp-rotary-rough",
                T::RotaryAlongX => "tp-rotary-along-x",
                T::RotaryAroundA => "tp-rotary-around-a",
                T::RotarySpiral => "tp-rotary-spiral",
                T::ManualNc => "tp-manual-nc",
            },
            Command::CalculateSelected => "calculate-selected",
            Command::Calculate => "calculate",
            Command::Simulate => "simulate",
            Command::StepBack => "step-back",
            Command::PlayPause => "play",
            Command::StepForward => "step-forward",
            Command::Post => "post",
            Command::ChoosePost => "library-posts",
            Command::Cancel => "cancel",
            Command::ImportTools => "import-tools",
            Command::AddToolLibrary => "add-tool-library",
            Command::ImportPost => "import-post",
            Command::LibraryTools => "library-tools",
            Command::LibraryMachines => "library-machines",
            Command::LibraryPosts => "library-posts",
            Command::OpenDataFolder => "open",
            Command::RollClockwise => "roll-cw",
            Command::RollAnticlockwise => "roll-ccw",
            Command::MachineAxes => "machine-axes",
            Command::ShowStock => "show-stock",
            Command::ShowToolpaths => "show-toolpaths",
            Command::Rename => "rename",
            Command::MoveUp => "move-up",
            Command::MoveDown => "move-down",
            Command::Duplicate => "duplicate",
            Command::ToggleEnabled => "toggle-enabled",
            Command::AddTool => "add-tool",
            Command::OneTool => "one-tool",
            Command::Delete => "delete",
            Command::AddInlay => "tp-inlay",
            Command::OtherHalf => "other-half",
            Command::ShowFit => "fit-section",
            Command::EditMachine => "edit-machine",
            Command::UpdateLinked => "reload-model",
            Command::ConfirmPicks => "confirm-picks",
            Command::PickLower => "lower-faces",
            Command::PickHeight | Command::PickHeightMenu | Command::PickHeightOf(_) => "ruler",
            Command::UseHeightNumber(_) => "lower-faces",
            Command::ShowHeight(_) => "eye",
            Command::ResetHeight(_) => "undo",
            Command::AddToolpathMenu => "add-toolpath",
            Command::ToggleBody => "eye",
            Command::IsolateBody => "isolate",
            Command::ShowAllBodies => "eye-all",
            Command::Measure => "ruler",
            Command::SectionView => "clip-plane",
            Command::Timeline => "timeline",
            Command::NewFromTemplate => "template-new",
            Command::SaveAsTemplate => "template-save",
            Command::History => "history",
            Command::RemoveToolLibrary => "delete",
            Command::Shortcuts => "keyboard",
            Command::PlaceArtwork => "drawing-in",
            Command::CentreArtwork => "centre",
            Command::TurnArtwork => "turn-90",
            Command::MirrorArtwork => "mirror",
            Command::SelectArtwork => "select-all",
            Command::FlatView => "view-2d",
            Command::Grid => "grid",
            Command::Snap => "snap",
            Command::Draw(t) => t.label(),
        }
    }

    /// The keys the command has until the user changes them (#112).
    pub fn default_chords(self) -> Vec<Chord> {
        match self {
            Command::NewProject => vec![Chord::ctrl("N")],
            Command::Open => vec![Chord::ctrl("O")],
            Command::Save => vec![Chord::ctrl("S")],
            Command::SaveAs => vec![Chord::ctrl_shift("S")],
            Command::ImportModel => vec![Chord::ctrl("I")],
            Command::Undo => vec![Chord::ctrl("Z")],
            Command::Redo => vec![Chord::ctrl("Y"), Chord::ctrl_shift("Z")],
            Command::Rename => vec![Chord::plain("F2")],
            Command::PickHeight => vec![Chord::plain("H")],
            Command::Delete => vec![Chord::plain("Delete")],
            Command::MirrorArtwork => vec![Chord::plain("M")],
            Command::SelectArtwork => vec![Chord::ctrl("A")],
            Command::FlatView => vec![Chord::plain("D")],
            Command::Grid => vec![Chord::plain("G")],
            Command::Snap => vec![Chord::plain("S")],
            Command::Draw(Tool::Rectangle) => vec![Chord::plain("R")],
            Command::Draw(Tool::Circle) => vec![Chord::plain("C")],
            Command::Draw(Tool::Line) => vec![Chord::plain("L")],
            _ => Vec::new(),
        }
    }

    /// A command that is only a menu of other entries and does nothing by
    /// itself: New Setup (the kinds of Setup), Add toolpath (the toolpath
    /// types), Add fixture (the kinds of fixture), Base on (the Setups) and
    /// Post processor (the posts). A list of commands offers the entries.
    pub fn menu_only(self) -> bool {
        matches!(
            self,
            Command::NewSetupMenu
                | Command::AddToolpathMenu
                | Command::AddFixtureMenu
                | Command::BaseOn
                | Command::ChoosePost
                | Command::PickHeightMenu
        )
    }

    /// Shown as a large icon over its label; else a small icon beside it.
    pub fn large(self) -> bool {
        !matches!(
            self,
            Command::Save
                | Command::SaveAs
                | Command::Reimport
                | Command::ConfirmPicks
                | Command::PickLower
                | Command::PickHeight
                | Command::PickHeightMenu
                | Command::PickHeightOf(_)
                | Command::UseHeightNumber(_)
                | Command::ShowHeight(_)
                | Command::ResetHeight(_)
                | Command::Undo
                | Command::Redo
                | Command::History
                | Command::NewSetup(SetupKind::Rotary | SetupKind::Indexed)
                | Command::NewSetupBasedOn
                | Command::NewBasedOn(_)
                | Command::BaseOn
                | Command::Detach
                | Command::Stock
                | Command::WorkZero
                | Command::AddFixtureMenu
                | Command::AddFixture(_)
                | Command::AddToolpath(_)
                | Command::StepBack
                | Command::StepForward
                | Command::MachineAxes
                | Command::AddTool
                | Command::OneTool
                | Command::AddInlay
                | Command::OtherHalf
                | Command::ShowStock
                | Command::ShowToolpaths
                | Command::Timeline
                | Command::Grid
                | Command::Snap
                | Command::ToggleBody
                | Command::IsolateBody
                | Command::ShowAllBodies
                | Command::NewFromTemplate
                | Command::SaveAsTemplate
        )
    }
}

/// A group of the ribbon. `Output` also holds the post choice.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum GroupId {
    File,
    Import,
    NewSetup,
    BasedOn,
    Workpiece,
    Gallery(Category),
    Calculate,
    Simulation,
    Playback,
    Output,
    Library,
    /// The keyboard shortcuts (#112).
    Keyboard,
    /// How the toolpaths are drawn, and the timeline.
    Show,
    Edit,
    Job,
    /// What acts on the selected Setup or toolpath (#27).
    Selected,
    /// Hide, Isolate and Show all bodies (#61).
    Visibility,
    /// Make from and save as a template (#54).
    Templates,
    /// Measure and Section view (#61).
    Inspect,
    /// Bring artwork onto a Sheet (#137).
    Place,
    /// Where artwork lies on its Sheet.
    Arrange,
    Select,
    /// The tools that draw (#139).
    Shapes,
    /// How a Sheet is looked at (#138).
    View,
}

impl GroupId {
    fn label(self) -> String {
        if let GroupId::Gallery(c) = self {
            return c.label();
        }
        tr(match self {
            GroupId::File => "ribbon-group-file",
            GroupId::Import => "ribbon-group-import",
            GroupId::NewSetup => "ribbon-group-new-setup",
            GroupId::BasedOn => "ribbon-group-based-on",
            GroupId::Workpiece => "ribbon-group-workpiece",
            GroupId::Calculate => "ribbon-group-calculate",
            GroupId::Simulation => "ribbon-group-simulation",
            GroupId::Playback => "ribbon-group-playback",
            GroupId::Output => "ribbon-group-output",
            GroupId::Library => "ribbon-group-library",
            GroupId::Keyboard => "ribbon-group-keyboard",
            GroupId::Show => "ribbon-group-show",
            GroupId::Edit => "ribbon-group-edit",
            GroupId::Job => "ribbon-group-job",
            GroupId::Selected => "ribbon-group-selected",
            GroupId::Visibility => "ribbon-group-visibility",
            GroupId::Inspect => "ribbon-group-inspect",
            GroupId::Templates => "ribbon-group-templates",
            GroupId::Place => "ribbon-group-place",
            GroupId::Arrange => "ribbon-group-arrange",
            GroupId::Select => "ribbon-group-select",
            GroupId::Shapes => "ribbon-group-shapes",
            GroupId::View => "ribbon-group-view",
            GroupId::Gallery(_) => unreachable!("returned above"),
        })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct CommandVm {
    pub command: Command,
    pub label: String,
    /// Name, shortcut, and whether it is still to come.
    pub tooltip: String,
    pub icon: &'static str,
    pub large: bool,
    pub enabled: bool,
    /// A toggle that is on: shown pressed, or ticked in a menu.
    pub checked: bool,
    /// The entries a click lists, for a command that is a menu: the ribbon
    /// opens it below the button, a context menu as a submenu.
    pub menu: Option<Vec<MenuItemVm>>,
}

/// How the selected toolpath has its tools (#144).
#[derive(Copy, Clone, PartialEq, Debug)]
enum ToolsOf {
    /// Its type works with one tool.
    OnlyOne,
    /// It has none yet.
    None,
    /// It has one, and can have more.
    One,
    /// It has a list.
    List,
}

impl ToolsOf {
    fn new(t: &Toolpath) -> ToolsOf {
        let field = tool_list_field(t.kind());
        if field.is_none() {
            ToolsOf::OnlyOne
        } else if t.tool_list().is_some() {
            ToolsOf::List
        } else if t.tool.is_empty() && field == Some(TOOL_LIST) {
            ToolsOf::None
        } else {
            ToolsOf::One
        }
    }
}

/// What an entry of a command's menu does.
#[derive(Clone, PartialEq, Debug)]
pub enum MenuAction {
    Run(Command),
    /// Bases the current Setup on this one (#26).
    BaseOn(String),
    /// Writes the project's programs with this post, `id@major`; `None`
    /// for the machine's (#69).
    UsePost(Option<String>),
    /// A group of entries, opened as a submenu: the toolpath types of one
    /// gallery. It runs nothing itself.
    Submenu(Vec<MenuItemVm>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct MenuItemVm {
    pub label: String,
    pub tooltip: String,
    pub enabled: bool,
    /// Shown ticked: the current choice.
    pub checked: bool,
    /// A remark beside the label: a post no one has run (#88).
    pub badge: Option<String>,
    pub action: MenuAction,
}

#[derive(Clone, PartialEq, Debug)]
pub struct GroupVm {
    pub id: GroupId,
    pub label: String,
    pub items: Vec<CommandVm>,
}

/// What the ribbon depends on besides the jobs.
#[derive(Copy, Clone, Debug)]
pub struct RibbonCx<'a> {
    pub stage: Stage,
    pub selection: &'a Selection,
    pub playback: &'a Playback,
    /// How rotary toolpaths are drawn now.
    pub path_frame: PathFrame,
    /// The 2D view of a Sheet.
    pub view2d: View2d,
    /// Hidden bodies, Measure and Section view.
    pub display: &'a Display,
    /// Whether the program timeline shows.
    pub strip: Strip,
    /// Whether **Show stock** is on.
    pub show_stock: bool,
    /// The keys of the commands (#112).
    pub keys: &'a Keymap,
}

#[derive(Clone, PartialEq, Debug)]
pub struct RibbonVm {
    pub stage: Stage,
    /// The keys of the commands (#112).
    pub keys: Keymap,
    pub groups: Vec<GroupVm>,
    /// The resolved kind of the selected Setup, or of the first Setup.
    pub setup_kind: Option<SetupKind>,
    /// What Calculate selected calculates.
    pub selected_toolpaths: Vec<String>,
    /// The Setup the selection belongs to, else the first.
    pub setup: Option<String>,
    /// The name of [`RibbonVm::setup`], for tooltips.
    setup_name: Option<String>,
    /// The Setup [`RibbonVm::setup`] is based on.
    based_on: Option<String>,
    /// `(id, name)` of the Setups it can be based on.
    parents: Vec<(String, String)>,
    /// What the selection is, for the commands that act on a row.
    pub selection: Selection,
    /// The selected toolpath is on; `None` when none is selected.
    pub toolpath_on: Option<bool>,
    /// The tools of the selected toolpath; `None` when none is selected.
    tools: Option<ToolsOf>,
    /// Where the selected row stands in its list (index, length).
    place: Option<(usize, usize)>,
    can_move_up: bool,
    can_move_down: bool,
    can_delete: bool,
    /// The selection has one name.
    can_rename: bool,
    /// The selected artwork on the Sheet, all of each: what the commands for
    /// artwork act on. Empty while curves are selected.
    pub artwork: Vec<String>,
    /// Why **Centre on sheet** would do nothing to it.
    not_centred: Option<&'static str>,
    /// None of [`RibbonVm::artwork`] shows.
    artwork_hidden: bool,
    /// The artwork that the current Sheet shows.
    pub shown_artwork: Vec<String>,
    /// The current Sheet has its width and length.
    sheet_sized: bool,
    /// The project links models that Update can read again.
    has_links: bool,
    /// The unproven picks of the selected Setup or toolpath (#178).
    pub unproven: Vec<fluut_core::UnprovenPicks>,
    /// The faces that the messages of the selected toolpath offer to pick
    /// beside its floors (#238).
    pub lower: Vec<String>,
    /// The heights of the selected toolpath (#242).
    pub heights: Option<HeightsVm>,
    /// The row of it that is drawn on the model.
    pub shown_height: Option<HeightRow>,
    busy: bool,
    /// The running job keeps the worker, so Save waits for it too.
    keeps_worker: bool,
    open: bool,
    has_geometry: bool,
    can_undo: bool,
    can_redo: bool,
    can_play: bool,
    /// The data folder is known.
    has_data_dir: bool,
    can_back: bool,
    can_forward: bool,
    /// Rotary toolpaths are drawn in machine space.
    machine_axes: bool,
    /// The 2D view of a Sheet.
    view2d: View2d,
    /// **Show stock** is on.
    show_stock: bool,
    /// The current Setup has a simulation, so there is stock to show.
    simulated: bool,
    /// The body the selection stands for: a body, or a face's body.
    pub body: Option<String>,
    /// That body is hidden.
    body_hidden: bool,
    /// Some body or toolpath is hidden.
    any_hidden: bool,
    /// The row of the selected toolpath or half of an inlay.
    path: Option<String>,
    /// That one is hidden.
    path_hidden: bool,
    /// **Show toolpaths** is on.
    paths_on: bool,
    /// Some body other than [`RibbonVm::body`] is shown.
    others_shown: bool,
    measuring: bool,
    sectioning: bool,
    strip: Strip,
    /// What Post processor lists (#69).
    posts: Vec<PostEntry>,
}

/// An entry of the list of posts.
#[derive(Clone, PartialEq, Debug)]
struct PostEntry {
    label: String,
    /// `id@major`; `None` for the machine's.
    post: Option<String>,
    /// The post in use.
    used: bool,
    /// What its "untested" badge means; `None` for a tested post (#88).
    untested: Option<String>,
}

/// The posts a project can use: its machine's first, named as such, then
/// the others. A chosen post stays in the list when it is the machine's, or
/// one the library no longer has.
fn post_entries(s: &Snapshot) -> Vec<PostEntry> {
    let id = |r: &str| r.split('@').next().unwrap_or(r).to_owned();
    let chosen = s.project.post.as_deref().map(id);
    let machine = s.machine_post.as_deref().map(id);
    let mut out = Vec::new();
    if let Some(m) = &machine {
        out.push(PostEntry {
            label: tr_args("post-of-machine", &[("name", m)]),
            post: None,
            used: chosen.is_none(),
            untested: untested_note(&s.posts, m),
        });
    }
    let mut found = false;
    for p in &s.posts {
        let used = chosen.as_deref() == Some(p.id.as_str());
        found |= used;
        if used || machine.as_deref() != Some(p.id.as_str()) {
            out.push(PostEntry {
                label: p.id.clone(),
                post: Some(format!("{}@{}", p.id, p.major)),
                used,
                untested: untested_note(&s.posts, &p.id),
            });
        }
    }
    if let (Some(label), false) = (chosen, found) {
        out.push(PostEntry {
            label,
            post: s.project.post.clone(),
            used: true,
            untested: None,
        });
    }
    out
}

/// The Setup a selection belongs to, else the first (as the viewport shows).
pub(crate) fn current_setup(s: &Snapshot, selection: &Selection) -> Option<String> {
    let id = match selection {
        Selection::Setup(id)
        | Selection::Face { setup: id, .. }
        | Selection::Edge { setup: id, .. } => Some(id.clone()),
        Selection::Toolpath(t) => s.project.toolpath(t).map(|(st, _)| st.id.clone()),
        // One that is on no Sheet is shown where the other one lies.
        Selection::Half { inlay, half } => (s.project.inlay(inlay)).and_then(|i| {
            let on = |h| i.half(h).setup.clone();
            on(*half).or_else(|| on(half.other()))
        }),
        Selection::Artwork(a) => a.sheet.clone(),
        Selection::None | Selection::Body(_) | Selection::Model | Selection::ToolLibrary(_) => None,
    };
    id.or_else(|| s.project.setups.first().map(|st| st.id.clone()))
}

/// The toolpath selected, all those of the Setup selected, or those of the
/// Sheet that cut the artwork selected.
fn selected_toolpaths(s: &Snapshot, selection: &Selection) -> Vec<String> {
    match selection {
        Selection::None | Selection::Body(_) | Selection::Model | Selection::ToolLibrary(_) => {
            Vec::new()
        }
        Selection::Toolpath(t) => s
            .project
            .toolpath(t)
            .map_or_else(Vec::new, |(_, tp)| vec![tp.id.clone()]),
        Selection::Half { inlay, half } => {
            let id = half_id(inlay, *half);
            s.parts
                .contains_key(&id)
                .then_some(id)
                .into_iter()
                .collect()
        }
        Selection::Artwork(a) => {
            let Some(sheet) = a.sheet.as_deref() else {
                return Vec::new();
            };
            let artworks = a.artworks();
            let cut: Vec<User> = (artworks.iter())
                .flat_map(|id| users(&s.project, id))
                .collect();
            let all = rows(&s.project, sheet).into_iter();
            all.filter(|r| match r {
                Row::Toolpath(t) => {
                    let same = |u: &User| matches!(u, User::Toolpath(_, x) if x.id == t.id);
                    cut.iter().any(same)
                }
                Row::Half(i, _) => cut.contains(&User::Inlay(i)),
            })
            .map(|r| r.id())
            .collect()
        }
        Selection::Setup(id)
        | Selection::Face { setup: id, .. }
        | Selection::Edge { setup: id, .. } => s.ids_on(id),
    }
}

impl RibbonVm {
    pub fn new(jobs: &Jobs, cx: RibbonCx<'_>) -> RibbonVm {
        let mut vm = RibbonVm {
            stage: cx.stage,
            keys: cx.keys.clone(),
            groups: Vec::new(),
            setup_kind: None,
            selected_toolpaths: Vec::new(),
            setup: None,
            setup_name: None,
            based_on: None,
            parents: Vec::new(),
            selection: cx.selection.clone(),
            toolpath_on: None,
            tools: None,
            place: None,
            can_move_up: false,
            can_move_down: false,
            can_delete: false,
            can_rename: false,
            artwork: Vec::new(),
            artwork_hidden: false,
            shown_artwork: Vec::new(),
            not_centred: None,
            sheet_sized: false,
            has_links: false,
            unproven: Vec::new(),
            lower: Vec::new(),
            heights: None,
            shown_height: None,
            busy: jobs.is_busy(),
            keeps_worker: !jobs.can_save(),
            open: jobs.snapshot.is_some(),
            has_geometry: false,
            can_undo: false,
            can_redo: false,
            can_play: false,
            has_data_dir: jobs.user_dir.is_some(),
            can_back: false,
            can_forward: false,
            machine_axes: cx.path_frame == PathFrame::Machine,
            view2d: cx.view2d,
            show_stock: cx.show_stock,
            simulated: false,
            body: None,
            body_hidden: false,
            any_hidden: false,
            path: None,
            path_hidden: false,
            paths_on: !cx.display.paths_off,
            others_shown: false,
            measuring: cx.display.measure.is_some(),
            sectioning: cx.display.section.is_some(),
            strip: cx.strip,
            posts: Vec::new(),
        };
        if let Some(s) = &jobs.snapshot {
            let setup = current_setup(s, cx.selection);
            vm.setup = setup.clone();
            vm.has_geometry = !s.project.geometry.is_empty();
            vm.can_undo = s.can_undo;
            vm.can_redo = s.can_redo;
            vm.posts = post_entries(s);
            let resolved = setup
                .as_deref()
                .and_then(|id| fluut_model::setup::resolve_setup(&s.project, id).ok());
            vm.sheet_sized = (resolved.as_ref()).is_some_and(|r| {
                r.sheet
                    .as_ref()
                    .is_some_and(|x| x.width.is_some() && x.length.is_some())
            });
            vm.setup_kind = resolved.map(|r| r.kind);
            vm.selected_toolpaths = selected_toolpaths(s, cx.selection);
            vm.has_links = !s.links.is_empty();
            if let Selection::Setup(id) | Selection::Toolpath(id) = cx.selection {
                vm.unproven = s.unproven.get(id).cloned().unwrap_or_default();
            }
            if let Selection::Toolpath(id) = cx.selection {
                vm.lower = super::pick::lower_faces(s, id);
                vm.heights = HeightsVm::new(s, id);
                let shown = cx.display.height.as_ref().filter(|(t, _)| t == id);
                vm.shown_height = shown.map(|(_, r)| *r);
            }
            vm.place = tree::position(s, cx.selection);
            let hidden = &cx.display.hidden;
            let all = bodies::all(s);
            vm.any_hidden = all.iter().any(|b| hidden.contains(b));
            vm.body = bodies::of_selection(s, cx.selection);
            if let Some(b) = &vm.body {
                vm.body_hidden = hidden.contains(b);
                vm.others_shown = bodies::others_shown(hidden, &all, b);
            }
            let rows = paths::all(s);
            let d = cx.display;
            vm.any_hidden |= rows.iter().any(|id| !d.draws_row(id));
            vm.path = cx.selection.row_id().filter(|id| rows.contains(id));
            if let Some(id) = &vm.path {
                vm.path_hidden = !d.draws_row(id);
                vm.others_shown = paths::others_shown(d, &rows, id);
            }
            vm.can_move_up = tree::step_edit(s, cx.selection, true).is_some();
            vm.can_move_down = tree::step_edit(s, cx.selection, false).is_some();
            vm.can_delete = tree::can_delete(s, cx.selection);
            vm.can_rename = tree::name_of(s, cx.selection).is_some();
            if let Selection::Artwork(a) = cx.selection
                && let Some(st) = a.sheet.as_deref().and_then(|id| s.project.setup(id))
                && !a.is_inside()
            {
                let on = (st.artwork.iter()).filter(|x| a.artworks().contains(&&*x.artwork));
                let on: Vec<_> = on.collect();
                vm.artwork_hidden = on.iter().all(|x| x.hidden);
                vm.artwork = on.iter().map(|x| x.artwork.clone()).collect();
                vm.not_centred = why_not_centre(s, &st.id, &vm.artwork);
            }
            if let Selection::Half { inlay, half } = cx.selection
                && let Some(i) = s.project.inlay(inlay)
            {
                vm.toolpath_on = Some(i.half(*half).enabled);
                vm.tools = Some(if i.clear_tools.is_empty() {
                    ToolsOf::One
                } else {
                    ToolsOf::List
                });
            }
            if let Selection::Toolpath(id) = cx.selection {
                let t = s.project.toolpath(id).map(|(_, t)| t);
                vm.toolpath_on = t.map(Toolpath::is_enabled);
                vm.tools = t.map(ToolsOf::new);
            }
            if let Some(st) = setup.as_deref().and_then(|id| s.project.setup(id)) {
                vm.setup_name = Some(crate::text::data(&st.name));
                vm.based_on.clone_from(&st.based_on);
                vm.parents = based_on::parents(s, &st.id);
                let shown = st.artwork.iter().filter(|x| !x.hidden);
                vm.shown_artwork = shown.map(|x| x.artwork.clone()).collect();
            }
            vm.simulated = setup.as_deref().is_some_and(|id| s.sims.contains_key(id));
            // Only this stage shows them; the findings text is not free.
            if cx.stage == Stage::Simulate
                && let Some(v) = setup.as_deref().and_then(|id| s.sims.get(id))
            {
                let p = PlaybackVm::new(v, cx.playback, StockColour::Plain);
                vm.can_play = true;
                vm.can_back = p.can_back;
                vm.can_forward = p.can_forward;
            }
        }
        let groups = vm
            .layout()
            .into_iter()
            .map(|(id, commands)| GroupVm {
                id,
                label: id.label(),
                items: commands.into_iter().map(|c| vm.item(c)).collect(),
            })
            .collect();
        vm.groups = groups;
        vm
    }

    /// The row of the selected toolpath or half, which Hide and Isolate are
    /// for.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// The groups of the stage; Cancel ends every stage, so a running job
    /// can be stopped from anywhere.
    fn layout(&self) -> Vec<(GroupId, Vec<Command>)> {
        use Command as C;
        let mut groups = match self.stage {
            Stage::Model => vec![
                (
                    GroupId::File,
                    vec![C::NewProject, C::Open, C::Save, C::SaveAs],
                ),
                (
                    GroupId::Import,
                    vec![
                        C::ImportModel,
                        C::PlaceArtwork,
                        C::Reimport,
                        C::ConfirmPicks,
                        C::UpdateLinked,
                    ],
                ),
                (GroupId::Visibility, Self::visibility_group()),
                (GroupId::Inspect, vec![C::Measure, C::SectionView]),
            ],
            Stage::Setup => vec![
                (
                    GroupId::NewSetup,
                    vec![
                        // The two for every machine are large; those for a
                        // rotary axis stack beside them.
                        C::NewSetup(SetupKind::ThreeAxis),
                        C::NewSetup(SetupKind::Sheet),
                        C::NewSetup(SetupKind::Rotary),
                        C::NewSetup(SetupKind::Indexed),
                        C::NewSetupBasedOn,
                    ],
                ),
                (GroupId::BasedOn, vec![C::BaseOn, C::Detach]),
                (GroupId::Workpiece, self.workpiece_group()),
                (
                    GroupId::Templates,
                    vec![C::NewFromTemplate, C::SaveAsTemplate],
                ),
                (GroupId::Selected, Self::selected_group()),
            ],
            Stage::Draw => draw::groups(),
            Stage::Toolpaths => {
                let mut g: Vec<_> = Category::ALL
                    .into_iter()
                    .filter(|c| self.setup_kind.is_none_or(|k| c.allowed_in(k)))
                    .map(|c| (GroupId::Gallery(c), self.gallery(c)))
                    .collect();
                g.push((GroupId::Calculate, vec![C::CalculateSelected, C::Calculate]));
                g.extend(self.show_group());
                g.push((
                    GroupId::Templates,
                    vec![C::NewFromTemplate, C::SaveAsTemplate],
                ));
                let mut selected = Self::selected_group();
                selected.extend([C::AddTool, C::OneTool, C::PickLower]);
                // An inlay is made on a Sheet, and there is no other way there.
                // A Sheet has no model to pick heights on.
                if self.on_sheet() {
                    selected.push(C::OtherHalf);
                } else {
                    selected.push(C::PickHeightMenu);
                }
                g.push((GroupId::Selected, selected));
                g.push((GroupId::Visibility, Self::visibility_group()));
                g
            }
            Stage::Simulate => {
                let mut simulation = vec![C::Simulate];
                if self.on_sheet() {
                    simulation.push(C::ShowFit);
                }
                let mut g = vec![
                    (GroupId::Simulation, simulation),
                    (
                        GroupId::Playback,
                        vec![C::PlayPause, C::StepBack, C::StepForward],
                    ),
                ];
                // The timeline scrubs the simulation; the toolpaths' two
                // drawings only where there are two.
                let mut show = self.show_group().map_or_else(Vec::new, |(_, c)| c);
                show.extend([C::ShowStock, C::ShowToolpaths, C::Timeline]);
                g.push((GroupId::Show, show));
                g.push((GroupId::Visibility, Self::visibility_group()));
                g
            }
            Stage::Post => vec![(GroupId::Output, vec![C::Post, C::ChoosePost])],
            Stage::Library => vec![
                (
                    GroupId::Library,
                    vec![
                        C::ImportTools,
                        C::AddToolLibrary,
                        C::RemoveToolLibrary,
                        C::ImportPost,
                        C::LibraryTools,
                        C::LibraryMachines,
                        C::EditMachine,
                        C::LibraryPosts,
                        C::OpenDataFolder,
                    ],
                ),
                (GroupId::Keyboard, vec![C::Shortcuts]),
            ],
        };
        groups.push((GroupId::Edit, vec![C::Undo, C::Redo, C::History]));
        groups.push((GroupId::Job, vec![C::Cancel]));
        groups
    }

    /// The commands that add a toolpath of a gallery: **V inlay** is behind
    /// V-carving where it is offered.
    fn gallery(&self, c: Category) -> Vec<Command> {
        let mut out = Vec::new();
        for t in c.types() {
            out.push(Command::AddToolpath(*t));
            if *t == ToolpathTypeId::Engrave && self.offered(Command::AddInlay) {
                out.push(Command::AddInlay);
            }
        }
        out
    }

    /// How the toolpaths are drawn: only a rotary Setup's toolpaths have a
    /// choice, so the group shows for one (or, like the galleries, when
    /// there is no Setup).
    fn show_group(&self) -> Option<(GroupId, Vec<Command>)> {
        self.setup_kind
            .is_none_or(|k| k == SetupKind::Rotary)
            .then(|| (GroupId::Show, vec![Command::MachineAxes]))
    }

    /// Hide, Isolate and Show all: of bodies and of toolpaths.
    fn visibility_group() -> Vec<Command> {
        use Command as C;
        vec![C::ToggleBody, C::IsolateBody, C::ShowAllBodies]
    }

    /// What lies on the machine; for a Sheet also how it is looked at.
    fn workpiece_group(&self) -> Vec<Command> {
        let mut g = vec![Command::Stock, Command::WorkZero, Command::AddFixtureMenu];
        if self.on_sheet() {
            g.push(Command::FlatView);
        }
        g
    }

    /// The command as every place that offers it shows it: the ribbon, a
    /// context menu (#27).
    pub fn item(&self, c: Command) -> CommandVm {
        CommandVm {
            command: c,
            label: self.label(c),
            tooltip: self.tooltip(c),
            icon: c.icon(),
            large: c.large() && !(self.stage == Stage::Draw && draw::compact(c)),
            enabled: self.enabled(c),
            checked: self.checked(c),
            menu: self.menu(c),
        }
    }

    /// Whether toggle `c` is on.
    fn checked(&self, c: Command) -> bool {
        match c {
            Command::MachineAxes => self.machine_axes,
            // Whether the stock is shown: on this stage only (#214).
            Command::ShowStock => self.stage == Stage::Simulate && self.show_stock,
            Command::ShowToolpaths => self.paths_on,
            Command::ShowHeight(r) => self.shown_height == Some(r),
            Command::Measure => self.measuring,
            Command::SectionView => self.sectioning,
            Command::Timeline => self.strip.full(),
            Command::FlatView => self.is_flat(),
            Command::Grid => self.is_flat() && self.view2d.grid,
            Command::Snap => self.is_flat() && self.view2d.snap,
            Command::Draw(t) => self.is_flat() && self.view2d.draw == Some(t),
            _ => false,
        }
    }

    /// The label of `c` now: Disable turns into Enable for a toolpath that
    /// is off, Hide body into Show body for a hidden body.
    pub fn label(&self, c: Command) -> String {
        if c == Command::ToggleEnabled && self.toolpath_on == Some(false) {
            return tr("ribbon-enable");
        }
        if c == Command::ToggleBody && self.names_artwork() {
            return tr(if self.hides_artwork() {
                "ribbon-hide-artwork"
            } else {
                "ribbon-show-artwork"
            });
        }
        if c == Command::ToggleBody && self.path.is_some() {
            return tr(if self.path_hidden {
                "ribbon-show-toolpath"
            } else {
                "ribbon-hide-toolpath"
            });
        }
        if c == Command::ToggleBody && self.body_hidden {
            return tr("ribbon-show-body");
        }
        if let Some((id, row)) = c.of_row() {
            let kind = self.heights.as_ref().and_then(|h| h.kind);
            return tr_args(id, &[("height", &row.name(kind))]);
        }
        c.label()
    }

    /// Whether **Hide** is for artwork: on the Draw stage also before some is
    /// selected.
    fn names_artwork(&self) -> bool {
        match self.selection {
            Selection::Artwork(_) => true,
            Selection::Body(_) => false,
            _ => self.stage == Stage::Draw,
        }
    }

    /// Whether **Hide** hides the selected artwork: it shows what is hidden
    /// only when all of it is.
    pub fn hides_artwork(&self) -> bool {
        self.artwork.is_empty() || !self.artwork_hidden
    }

    /// The commands of the group of what acts on the selected Setup or
    /// toolpath.
    fn selected_group() -> Vec<Command> {
        use Command as C;
        vec![
            C::Rename,
            C::Duplicate,
            C::ToggleEnabled,
            C::MoveUp,
            C::MoveDown,
            C::Delete,
        ]
    }

    /// The hover text of `c`: its name and shortcut, whether it is still to
    /// come, why it is greyed out, and for the based-on commands what they
    /// do to which Setup.
    fn tooltip(&self, c: Command) -> String {
        let label = self.label(c);
        let mut tooltip = match self.keys.text(c) {
            Some(k) => tr_args("ribbon-tooltip-shortcut", &[("name", &label), ("keys", &k)]),
            None => label,
        };
        if let Some(setup) = &self.setup_name {
            let setup = ("setup", setup.as_str());
            match c {
                Command::NewBasedOn(k) => {
                    let kind = tr(&format!("setup-kind-{}", k.as_str()));
                    tooltip = tr_args("ribbon-new-based-on-tooltip", &[setup, ("kind", &kind)]);
                }
                Command::BaseOn => tooltip = tr_args("ribbon-base-on-tooltip", &[setup]),
                Command::Detach => tooltip = tr_args("ribbon-detach-tooltip", &[setup]),
                _ => {}
            }
        }
        if c == Command::MachineAxes {
            tooltip = tr("ribbon-machine-axes-tooltip");
        }
        if c == Command::ShowStock {
            tooltip = tr("ribbon-show-stock-tooltip");
        }
        if c == Command::ShowToolpaths {
            tooltip = tr("ribbon-show-toolpaths-tooltip");
        }
        if c == Command::Timeline {
            tooltip = tr("ribbon-timeline-tooltip");
        }
        let more = match c {
            Command::FlatView => Some("ribbon-flat-view-tooltip"),
            Command::Grid => Some("ribbon-grid-tooltip"),
            Command::Snap => Some("ribbon-snap-tooltip"),
            Command::Draw(Tool::Line) => Some("ribbon-draw-line-tooltip"),
            Command::Draw(_) => Some("ribbon-draw-tooltip"),
            Command::AddTool => Some("ribbon-add-tool-tooltip"),
            Command::OneTool => Some("ribbon-one-tool-tooltip"),
            Command::PickLower => Some("ribbon-pick-lower-tooltip"),
            Command::PickHeight => Some("ribbon-pick-height-tooltip"),
            Command::AddInlay => Some("ribbon-v-inlay-tooltip"),
            Command::OtherHalf => Some("ribbon-other-half-tooltip"),
            Command::ShowFit => Some("ribbon-show-fit-tooltip"),
            _ => None,
        };
        if let Some(id) = more {
            tooltip.push('\n');
            tooltip.push_str(&tr(id));
        }
        if c == Command::ChoosePost && self.open {
            let used = self.posts.iter().find(|p| p.used);
            tooltip.push('\n');
            tooltip.push_str(&tr(match used {
                Some(PostEntry { post: None, .. }) => "post-tooltip-machine",
                Some(_) => "post-tooltip-chosen",
                None => "post-tooltip-none",
            }));
            if let Some(note) = used.and_then(|p| p.untested.as_ref()) {
                tooltip.push('\n');
                tooltip.push_str(note);
            }
        }
        if let Some(why) = self.why_not(c) {
            tooltip.push('\n');
            tooltip.push_str(&why);
        }
        tooltip
    }

    /// Why `c` is greyed out, for its tooltip; `None` when it can run.
    pub fn why_not(&self, c: Command) -> Option<String> {
        if self.enabled(c) {
            return None;
        }
        let half = matches!(self.selection, Selection::Half { .. });
        let toolpath = half || matches!(self.selection, Selection::Toolpath(_));
        let row = toolpath || matches!(self.selection, Selection::Setup(_));
        let no_setup = self.setup.is_none();
        let artwork = self.open.then(|| self.why_not_artwork(c)).flatten();
        let specific = match c {
            _ if artwork.is_some() => artwork,
            Command::OpenDataFolder => Some("why-no-data-folder"),
            Command::NewProject | Command::Open | Command::ImportTools | Command::ImportPost
                if !self.open =>
            {
                None
            }
            _ if !self.open => Some("why-no-project"),
            Command::Cancel => Some("why-nothing-running"),
            Command::Undo if !self.can_undo => Some("why-nothing-to-undo"),
            Command::Redo if !self.can_redo => Some("why-nothing-to-redo"),
            Command::PlayPause | Command::StepBack | Command::StepForward if !self.can_play => {
                Some("why-no-simulation")
            }
            Command::ShowStock => Some("why-no-simulation"),
            Command::Rename
            | Command::Duplicate
            | Command::MoveUp
            | Command::MoveDown
            | Command::Delete
            | Command::SaveAsTemplate
                if !row =>
            {
                Some("why-no-row")
            }
            Command::ToggleEnabled | Command::AddTool | Command::OneTool if !toolpath => {
                Some("why-no-toolpath")
            }
            Command::AddTool if self.tools == Some(ToolsOf::None) => Some("why-no-tool"),
            Command::AddTool | Command::OneTool if self.tools == Some(ToolsOf::OnlyOne) => {
                Some("why-type-of-one-tool")
            }
            Command::OneTool => Some("why-one-tool"),
            Command::MoveUp if self.place.is_some_and(|(i, _)| i == 0) => Some("why-first"),
            Command::MoveDown if self.place.is_some_and(|(i, n)| i + 1 >= n) => Some("why-last"),
            Command::MoveUp | Command::MoveDown if !self.busy => Some("why-move-based-on"),
            Command::Delete if !self.can_delete => Some("why-delete-based-on"),
            Command::UpdateLinked if !self.has_links => Some("why-no-links"),
            Command::SaveAsTemplate if half => Some("why-template-inlay"),
            Command::OtherHalf | Command::ShowFit => Some("why-no-inlay"),
            Command::AddInlay if !self.on_sheet() => Some("why-not-a-sheet"),
            Command::MoveUp | Command::MoveDown if half && self.place.is_none() => {
                Some("why-half-nowhere")
            }
            Command::PickHeight
            | Command::PickHeightMenu
            | Command::PickHeightOf(_)
            | Command::UseHeightNumber(_)
            | Command::ShowHeight(_)
            | Command::ResetHeight(_)
                if !toolpath =>
            {
                Some("why-no-toolpath")
            }
            Command::PickHeight
            | Command::PickHeightMenu
            | Command::PickHeightOf(_)
            | Command::UseHeightNumber(_)
            | Command::ShowHeight(_)
            | Command::ResetHeight(_)
                if self.setup_kind == Some(SetupKind::Rotary) =>
            {
                Some("why-height-rotary")
            }
            Command::PickHeight | Command::PickHeightMenu | Command::PickHeightOf(_) => {
                Some("why-height-no-model")
            }
            Command::UseHeightNumber(_) => Some("why-height-not-tied"),
            Command::ShowHeight(_) => Some("why-height-no-z"),
            Command::ResetHeight(_) => Some("why-height-default"),
            Command::PickLower if !toolpath => Some("why-no-toolpath"),
            Command::PickLower => Some("why-no-lower"),
            Command::ConfirmPicks if !row => Some("why-no-row"),
            Command::ConfirmPicks if self.unproven.is_empty() => Some("why-no-unproven"),
            Command::ConfirmPicks if !self.can_confirm() => Some("why-picks-gone"),
            Command::Reimport if !self.has_geometry => Some("why-no-model"),
            Command::RemoveToolLibrary => Some("why-no-library"),
            Command::Detach if self.based_on.is_none() => Some("why-not-based-on"),
            Command::BaseOn if self.parents.is_empty() => Some("why-no-parents"),
            Command::AddFixture(k) if !no_setup && !self.takes(k) => Some("why-no-rotary-axis"),
            Command::MachineAxes => Some("why-not-rotary"),
            Command::RollClockwise | Command::RollAnticlockwise => Some("why-flat"),
            Command::Timeline => Some("timeline-low"),
            Command::Post if !self.has_post() => Some("why-no-post"),
            Command::ToggleBody | Command::IsolateBody
                if self.body.is_none() && self.path.is_none() =>
            {
                Some("why-no-body")
            }
            Command::IsolateBody if self.path.is_some() => Some("why-isolated-toolpath"),
            Command::IsolateBody => Some("why-isolated"),
            Command::ShowAllBodies => Some("why-none-hidden"),
            Command::CalculateSelected if self.selected_toolpaths.is_empty() => {
                Some("why-no-selected-toolpaths")
            }
            Command::NewSetupBasedOn
            | Command::NewBasedOn(_)
            | Command::Stock
            | Command::WorkZero
            | Command::EditMachine
            | Command::AddFixtureMenu
            | Command::AddFixture(_)
            | Command::AddToolpathMenu
            | Command::AddToolpath(_)
                if no_setup =>
            {
                Some("why-no-setup")
            }
            _ => None,
        };
        let idle = !matches!(
            c,
            Command::PlayPause
                | Command::StepBack
                | Command::StepForward
                | Command::RollClockwise
                | Command::RollAnticlockwise
                | Command::MachineAxes
                | Command::ShowStock
                | Command::ShowToolpaths
                | Command::LibraryMachines
                | Command::LibraryTools
                | Command::LibraryPosts
                | Command::OpenDataFolder
                | Command::EditMachine
                | Command::AddFixtureMenu
                | Command::AddFixture(_)
                | Command::Rename
                | Command::MoveUp
                | Command::MoveDown
                | Command::Delete
                | Command::ToggleEnabled
                | Command::AddTool
                | Command::OneTool
                | Command::OtherHalf
                | Command::ShowFit
                | Command::ToggleBody
                | Command::IsolateBody
                | Command::ShowAllBodies
                | Command::Measure
                | Command::SectionView
                | Command::RemoveToolLibrary
                | Command::PickHeight
                | Command::PickHeightMenu
                | Command::PickHeightOf(_)
                | Command::UseHeightNumber(_)
                | Command::ShowHeight(_)
                | Command::ResetHeight(_)
        ) && (c == Command::PlaceArtwork || !draw::COMMANDS.contains(&c))
            && (self.keeps_worker || !matches!(c, Command::Save | Command::SaveAs));
        let key = specific.or_else(|| (self.busy && idle).then_some("why-busy"))?;
        Some(tr(key))
    }

    /// The entries of a command that is a menu: the posts, the kinds a Setup based on
    /// the current one can have (every kind, none enabled, when there is no
    /// Setup), or the Setups it can be based on, its parent ticked.
    fn menu(&self, c: Command) -> Option<Vec<MenuItemVm>> {
        let entry = |c: Command| MenuItemVm {
            label: self.label(c),
            tooltip: self.tooltip(c),
            enabled: self.enabled(c),
            checked: false,
            badge: None,
            action: MenuAction::Run(c),
        };
        match c {
            Command::NewSetupMenu => Some(
                (SetupKind::ALL.into_iter())
                    .map(|k| entry(Command::NewSetup(k)))
                    .collect(),
            ),
            Command::NewSetupBasedOn => {
                let kinds = self
                    .setup_kind
                    .map_or_else(|| SetupKind::ALL.to_vec(), based_on::child_kinds);
                let kinds = kinds.into_iter().map(Command::NewBasedOn);
                Some(kinds.map(entry).collect())
            }
            Command::AddFixtureMenu => {
                let kinds = FixtureKind::ALL.into_iter().filter(|k| self.takes(*k));
                Some(kinds.map(Command::AddFixture).map(entry).collect())
            }
            Command::BaseOn => {
                let ready = self.open && !self.busy;
                let tooltip = self.tooltip(c);
                let item = |(id, name): &(String, String)| {
                    let checked = self.based_on.as_deref() == Some(id.as_str());
                    MenuItemVm {
                        label: name.clone(),
                        tooltip: tooltip.clone(),
                        enabled: ready && !checked,
                        checked,
                        badge: None,
                        action: MenuAction::BaseOn(id.clone()),
                    }
                };
                Some(self.parents.iter().map(item).collect())
            }
            Command::ChoosePost => {
                let ready = self.open && !self.busy;
                let item = |p: &PostEntry| MenuItemVm {
                    label: p.label.clone(),
                    tooltip: p.untested.clone().unwrap_or_default(),
                    enabled: ready && !p.used,
                    checked: p.used,
                    badge: p.untested.as_ref().map(|_| tr("post-untested")),
                    action: MenuAction::UsePost(p.post.clone()),
                };
                Some(self.posts.iter().map(item).collect())
            }
            Command::PickHeightMenu => Some(self.height_menu()),
            Command::AddToolpathMenu => {
                let kind = self.setup_kind;
                let ready = self.enabled(c);
                let groups = Category::ALL
                    .into_iter()
                    .filter(|g| kind.is_none_or(|k| g.allowed_in(k)))
                    .map(|g| {
                        let items = self.gallery(g).into_iter().map(entry).collect();
                        MenuItemVm {
                            label: g.label(),
                            tooltip: String::new(),
                            enabled: ready,
                            checked: false,
                            badge: None,
                            action: MenuAction::Submenu(items),
                        }
                    });
                Some(groups.collect())
            }
            _ => None,
        }
    }

    /// The commands of the stage, with those in its menus.
    pub fn all_commands(&self) -> Vec<Command> {
        let mut out = Vec::new();
        for c in self.commands() {
            out.push(c.command);
            menu_commands(c.menu.as_deref().unwrap_or_default(), &mut out);
        }
        out
    }

    /// The context menu of an object: groups of commands, the most used
    /// first. A command that cannot run now stays in, greyed out with its
    /// reason in the tooltip. The viewport adds the view commands (#27).
    pub fn context_menu(&self, target: Target, viewport: bool) -> Vec<Vec<CommandVm>> {
        use Command as C;
        let mut groups: Vec<Vec<Command>> = match target {
            Target::Model => vec![
                vec![C::ImportModel, C::Reimport, C::UpdateLinked],
                vec![C::NewSetupMenu],
                vec![C::ShowAllBodies],
            ],
            Target::Body => vec![
                vec![C::ToggleBody, C::IsolateBody, C::ShowAllBodies],
                vec![C::ImportModel, C::Reimport, C::UpdateLinked],
            ],
            Target::Setup => vec![
                vec![C::AddToolpathMenu, C::CalculateSelected, C::Simulate],
                vec![
                    C::Stock,
                    C::WorkZero,
                    C::AddFixtureMenu,
                    C::EditMachine,
                    C::ChoosePost,
                ],
                vec![C::NewSetupBasedOn, C::BaseOn, C::Detach],
                vec![C::NewFromTemplate, C::SaveAsTemplate],
                vec![C::PlaceArtwork, C::SelectArtwork, C::FlatView],
                vec![C::Rename, C::Duplicate, C::MoveUp, C::MoveDown],
                vec![C::ConfirmPicks],
                vec![C::Delete],
            ],
            Target::Toolpath => vec![
                vec![C::CalculateSelected, C::Simulate],
                vec![C::AddTool, C::OneTool],
                vec![C::NewFromTemplate, C::SaveAsTemplate],
                vec![C::Rename, C::Duplicate, C::ToggleEnabled],
                vec![C::MoveUp, C::MoveDown],
                vec![C::ToggleBody, C::IsolateBody, C::ShowAllBodies],
                vec![C::MachineAxes],
                vec![C::ConfirmPicks, C::PickLower, C::PickHeightMenu],
                vec![C::Delete],
            ],
            Target::Inlay => vec![
                vec![C::CalculateSelected, C::Simulate, C::ShowFit],
                vec![C::OtherHalf],
                vec![C::AddTool, C::OneTool],
                vec![C::Rename, C::Duplicate, C::ToggleEnabled],
                vec![C::ToggleBody, C::IsolateBody, C::ShowAllBodies],
                vec![C::MoveUp, C::MoveDown],
                vec![C::Delete],
            ],
            Target::Artwork => vec![
                vec![C::AddToolpathMenu, C::CalculateSelected, C::Simulate],
                vec![C::CentreArtwork, C::TurnArtwork, C::MirrorArtwork],
                vec![
                    C::ToggleBody,
                    C::Rename,
                    C::Duplicate,
                    C::MoveUp,
                    C::MoveDown,
                ],
                vec![C::Reimport],
                vec![C::Delete],
            ],
            Target::ToolLibrary => vec![
                vec![C::RemoveToolLibrary],
                vec![C::AddToolLibrary, C::LibraryTools],
            ],
            Target::Face | Target::Edge => vec![
                vec![C::AddToolpathMenu, C::CalculateSelected, C::Simulate],
                vec![C::Stock, C::WorkZero, C::AddFixtureMenu],
                vec![C::NewFromTemplate],
                vec![C::ToggleBody, C::IsolateBody, C::ShowAllBodies],
            ],
            Target::Background => vec![
                vec![
                    C::AddToolpathMenu,
                    C::Calculate,
                    C::Simulate,
                    C::Post,
                    C::ChoosePost,
                ],
                vec![C::Stock, C::WorkZero, C::AddFixtureMenu],
                vec![C::PlaceArtwork, C::SelectArtwork],
                Tool::ALL.map(C::Draw).to_vec(),
                vec![C::NewSetupMenu, C::NewFromTemplate],
                vec![C::ShowAllBodies],
            ],
        };
        if viewport {
            let mut view = vec![
                C::FlatView,
                C::Grid,
                C::Snap,
                C::RollClockwise,
                C::RollAnticlockwise,
                C::MachineAxes,
                C::ShowStock,
                C::ShowToolpaths,
                C::Measure,
                C::SectionView,
            ];
            // A toolpath's menu has the toggle already.
            groups.retain(|g| !(g.len() == 1 && g[0] == C::MachineAxes));
            // A Sheet's menu has the 2D view already.
            view.retain(|c| *c != C::FlatView || target != Target::Setup);
            groups.push(view);
        }
        groups
            .into_iter()
            .map(|g| {
                g.into_iter()
                    .filter(|c| self.offered(*c))
                    .map(|c| self.item(c))
                    .collect::<Vec<_>>()
            })
            .filter(|g| !g.is_empty())
            .collect()
    }

    /// Whether a menu or the inspector lists `c` for the current Setup:
    /// **Machine axes** only for a rotary Setup, whose toolpaths have two
    /// drawings (#44), and **Place artwork** and
    /// **Select all artwork** and what changes the 2D view only for a Sheet;
    /// **Add tool** and **Use one tool** only for a toolpath of a type that
    /// can have several; every other command always, greyed out when it cannot
    /// run.
    ///
    /// A toolpath type only for the Setups that can hold it, as the
    /// galleries show them.
    pub fn offered(&self, c: Command) -> bool {
        match c {
            Command::MachineAxes => self.setup_kind == Some(SetupKind::Rotary),
            Command::PlaceArtwork
            | Command::SelectArtwork
            | Command::FlatView
            | Command::Grid
            | Command::Snap
            | Command::Draw(_)
            | Command::AddInlay => self.on_sheet(),
            Command::AddFixture(k) => self.takes(k),
            Command::PickHeight | Command::PickHeightMenu => {
                !self.on_sheet() && self.heights.as_ref().is_none_or(|h| !h.rows.is_empty())
            }
            Command::PickHeightOf(r)
            | Command::UseHeightNumber(r)
            | Command::ShowHeight(r)
            | Command::ResetHeight(r) => {
                !self.on_sheet() && self.heights.as_ref().is_none_or(|h| h.rows.contains(&r))
            }
            // Only some types can have several tools.
            Command::AddTool | Command::OneTool => self.tools != Some(ToolsOf::OnlyOne),
            Command::AddToolpath(t) => self.setup_kind.is_none_or(|k| {
                Category::ALL
                    .into_iter()
                    .any(|g| g.allowed_in(k) && g.types().contains(&t))
            }),
            _ => true,
        }
    }

    /// Whether the user can look at every pick there is to confirm.
    fn can_confirm(&self) -> bool {
        !self.unproven.is_empty() && self.unproven.iter().all(|u| u.exist)
    }

    /// Whether the current Setup can have a fixture of this kind: a chuck
    /// and a tailstock need a rotary axis.
    fn takes(&self, k: FixtureKind) -> bool {
        self.setup_kind.is_none_or(|s| k.fits(s))
    }

    /// The commands of a context menu, with those in its submenus.
    pub fn context_commands(&self, target: Target, viewport: bool) -> Vec<Command> {
        let mut out = Vec::new();
        for item in self.context_menu(target, viewport).iter().flatten() {
            out.push(item.command);
            menu_commands(item.menu.as_deref().unwrap_or_default(), &mut out);
        }
        out
    }

    /// Whether `c` can run now, on whichever stage it lives.
    pub fn enabled(&self, c: Command) -> bool {
        let ready = self.open && !self.busy;
        match c {
            Command::NewProject | Command::Open | Command::ImportTools | Command::ImportPost => {
                !self.busy
            }
            // The list says so itself while a job runs.
            Command::History => self.open,
            Command::Shortcuts => true,
            Command::Save | Command::SaveAs => self.open && !self.keeps_worker,
            Command::ImportModel | Command::AddToolLibrary => ready,
            Command::Reimport => ready && self.has_geometry,
            Command::Undo => ready && self.can_undo,
            Command::Redo => ready && self.can_redo,
            Command::NewSetup(_) | Command::NewSetupMenu => ready,
            Command::NewSetupBasedOn => {
                ready && (self.setup_kind).is_some_and(|k| !based_on::child_kinds(k).is_empty())
            }
            Command::NewBasedOn(k) => {
                ready
                    && self
                        .setup_kind
                        .is_some_and(|p| based_on::child_kinds(p).contains(&k))
            }
            // Its menu shows the parent too, ticked.
            Command::BaseOn => ready && !self.parents.is_empty(),
            Command::Detach => ready && self.based_on.is_some(),
            Command::Stock | Command::WorkZero => ready && self.setup.is_some(),
            // Edits, not jobs: a row can be changed while one runs.
            Command::AddFixtureMenu => self.open && self.setup.is_some(),
            Command::AddFixture(k) => self.open && self.setup.is_some() && self.takes(k),
            Command::Rename => self.open && self.can_rename,
            Command::MoveUp => self.open && self.can_move_up,
            Command::MoveDown => self.open && self.can_move_down,
            Command::Delete => self.open && self.can_delete,
            Command::ToggleEnabled => self.open && self.toolpath_on.is_some(),
            Command::AddTool => {
                self.open && matches!(self.tools, Some(ToolsOf::One | ToolsOf::List))
            }
            Command::OneTool => self.open && self.tools == Some(ToolsOf::List),
            Command::Duplicate if matches!(self.selection, Selection::Artwork(_)) => {
                // An edit, not a job.
                self.open && !self.artwork.is_empty()
            }
            // An edit too.
            Command::Duplicate if matches!(self.selection, Selection::Half { .. }) => self.open,
            Command::OtherHalf | Command::ShowFit => {
                self.open && matches!(self.selection, Selection::Half { .. })
            }
            // An edit: its window says what is missing.
            Command::AddInlay => self.open && self.on_sheet(),
            Command::Duplicate => ready && self.is_row(),
            Command::EditMachine => self.open && self.setup.is_some(),
            Command::UpdateLinked => ready && self.has_links,
            Command::ConfirmPicks => ready && self.can_confirm(),
            // Edits and views, not jobs.
            Command::PickHeight | Command::PickHeightMenu => self.can_pick_height(),
            Command::PickHeightOf(r) => {
                self.can_pick_height() && self.heights.as_ref().is_some_and(|h| h.rows.contains(&r))
            }
            Command::UseHeightNumber(r) => {
                self.open && self.heights.as_ref().is_some_and(|h| h.number(r).is_some())
            }
            Command::ShowHeight(r) => {
                self.can_pick_height()
                    && self.heights.as_ref().is_some_and(|h| h.z.contains_key(&r))
            }
            Command::ResetHeight(r) => {
                self.open
                    && self.setup_kind != Some(SetupKind::Rotary)
                    && self.heights.as_ref().is_some_and(|h| h.set.contains(&r))
            }
            // An edit, not a job.
            Command::PickLower => self.open && !self.lower.is_empty(),
            // An edit, not a job.
            Command::RemoveToolLibrary => {
                self.open && matches!(self.selection, Selection::ToolLibrary(_))
            }
            Command::AddToolpathMenu => ready && self.setup.is_some(),
            Command::AddToolpath(_) => ready && self.setup.is_some(),
            Command::CalculateSelected => ready && !self.selected_toolpaths.is_empty(),
            Command::Post => ready && self.has_post(),
            Command::Calculate | Command::Simulate | Command::ChoosePost => ready,
            Command::PlayPause => self.can_play,
            Command::StepBack => self.can_back,
            Command::StepForward => self.can_forward,
            Command::Cancel => self.busy,
            // The camera is not the project's: a job does not stop it.
            // The flat view does not turn.
            Command::RollClockwise | Command::RollAnticlockwise => self.open && !self.is_flat(),
            // Only rotary toolpaths have two drawings; a job does not
            // stop the view either.
            Command::MachineAxes => self.open && self.setup_kind == Some(SetupKind::Rotary),
            // Nor does it stop looking at the stock of the last simulation.
            Command::ShowStock => self.open && self.simulated,
            // Looking needs no free worker; saving sends an edit.
            Command::LibraryMachines | Command::LibraryTools | Command::LibraryPosts => self.open,
            // It needs no project and no worker.
            Command::OpenDataFolder => self.has_data_dir,
            // View states: a job does not stop them.
            Command::ShowToolpaths => self.open,
            Command::ToggleBody => {
                self.open
                    && (self.body.is_some() || self.path.is_some() || !self.artwork.is_empty())
            }
            Command::IsolateBody => {
                self.open && (self.body.is_some() || self.path.is_some()) && self.others_shown
            }
            Command::ShowAllBodies => self.open && self.any_hidden,
            Command::Measure | Command::SectionView => self.open,
            // They open a window; the window's buttons start the job.
            Command::NewFromTemplate => self.open,
            Command::SaveAsTemplate => self.open && self.is_row(),
            Command::Timeline => self.open && !self.strip.low,
            Command::PlaceArtwork
            | Command::CentreArtwork
            | Command::TurnArtwork
            | Command::MirrorArtwork
            | Command::SelectArtwork
            | Command::FlatView
            | Command::Grid
            | Command::Snap
            | Command::Draw(_) => self.draw_enabled(c),
        }
    }

    /// A toolpath is selected whose heights can be picked on the model.
    fn can_pick_height(&self) -> bool {
        self.open && (self.heights.as_ref()).is_some_and(|h| h.pickable && !h.rows.is_empty())
    }

    /// The entries of **Pick height**: a row to pick, and for each of the
    /// other height commands a list of the rows.
    fn height_menu(&self) -> Vec<MenuItemVm> {
        let entry = |c: Command| {
            let item = self.item(c);
            MenuItemVm {
                label: item.label,
                tooltip: item.tooltip,
                enabled: item.enabled,
                checked: item.checked,
                badge: None,
                action: MenuAction::Run(c),
            }
        };
        let rows: Vec<HeightRow> = (HeightRow::ALL.into_iter())
            .filter(|r| self.offered(Command::PickHeightOf(*r)))
            .collect();
        let mut out = vec![entry(Command::PickHeight)];
        out.extend(rows.iter().map(|r| entry(Command::PickHeightOf(*r))));
        type OfRow = fn(HeightRow) -> Command;
        let of_rows: [(&str, OfRow); 3] = [
            ("ribbon-height-number", Command::UseHeightNumber),
            ("ribbon-height-show", Command::ShowHeight),
            ("ribbon-height-reset", Command::ResetHeight),
        ];
        out.extend(of_rows.map(|(id, command)| {
            let items: Vec<MenuItemVm> = rows.iter().map(|r| entry(command(*r))).collect();
            MenuItemVm {
                label: tr(id),
                tooltip: String::new(),
                enabled: items.iter().any(|i| i.enabled),
                checked: false,
                badge: None,
                action: MenuAction::Submenu(items),
            }
        }));
        out
    }

    /// A Setup or a toolpath is selected.
    fn is_row(&self) -> bool {
        self.place.is_some()
            && matches!(self.selection, Selection::Setup(_) | Selection::Toolpath(_))
    }

    /// A post is in use: the one chosen, or the machine's.
    fn has_post(&self) -> bool {
        self.posts.iter().any(|p| p.used)
    }

    /// The commands the stage shows, in order.
    pub fn commands(&self) -> impl Iterator<Item = &CommandVm> {
        self.groups.iter().flat_map(|g| &g.items)
    }

    /// The types in the galleries the stage shows.
    pub fn gallery_types(&self) -> Vec<ToolpathTypeId> {
        self.commands()
            .filter_map(|c| match c.command {
                Command::AddToolpath(t) => Some(t),
                _ => None,
            })
            .collect()
    }
}

/// The commands the entries of a menu run, those of its submenus too.
pub(super) fn menu_commands(items: &[MenuItemVm], out: &mut Vec<Command>) {
    for m in items {
        match &m.action {
            MenuAction::Run(x) => out.push(*x),
            MenuAction::Submenu(sub) => menu_commands(sub, out),
            MenuAction::BaseOn(_) | MenuAction::UsePost(_) => {}
        }
    }
}

mod draw;
#[cfg(test)]
mod tests;
