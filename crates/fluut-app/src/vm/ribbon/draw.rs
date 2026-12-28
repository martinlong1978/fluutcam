// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Draw stage (D19 §5.3): the commands for the artwork on a Sheet, when
//! each can run, and why not.

use super::{Command, GroupId, RibbonVm, Selection, Tool};
use fluut_model::project::SetupKind;

/// The commands that this stage brings, each once.
pub(super) const COMMANDS: [Command; 15] = [
    Command::PlaceArtwork,
    Command::CentreArtwork,
    Command::TurnArtwork,
    Command::MirrorArtwork,
    Command::SelectArtwork,
    Command::FlatView,
    Command::Grid,
    Command::Snap,
    Command::Draw(Tool::Rectangle),
    Command::Draw(Tool::Circle),
    Command::Draw(Tool::Line),
    Command::Draw(Tool::Ellipse),
    Command::Draw(Tool::Polygon),
    Command::Draw(Tool::Star),
    Command::Draw(Tool::Slot),
];

/// The buttons that are small on the Draw stage: with all its groups large
/// it would not fit a window 1280 points wide.
pub(super) fn compact(c: Command) -> bool {
    use Command as C;
    matches!(
        c,
        C::Draw(_)
            | C::CentreArtwork
            | C::TurnArtwork
            | C::MirrorArtwork
            | C::Rename
            | C::Duplicate
            | C::MoveUp
            | C::MoveDown
            | C::Delete
    )
}

/// The groups of the stage.
pub(super) fn groups() -> Vec<(GroupId, Vec<Command>)> {
    use Command as C;
    vec![
        (GroupId::Place, vec![C::PlaceArtwork, C::Reimport]),
        (GroupId::Shapes, Tool::ALL.map(C::Draw).to_vec()),
        (
            GroupId::Arrange,
            vec![C::CentreArtwork, C::TurnArtwork, C::MirrorArtwork],
        ),
        (GroupId::Select, vec![C::SelectArtwork]),
        (GroupId::View, vec![C::FlatView, C::Grid, C::Snap]),
        (
            GroupId::Selected,
            vec![
                C::Rename,
                C::Duplicate,
                C::ToggleBody,
                C::MoveUp,
                C::MoveDown,
                C::Delete,
            ],
        ),
    ]
}

impl RibbonVm {
    /// The current Setup is a Sheet: only there is a place for artwork.
    pub(super) fn on_sheet(&self) -> bool {
        self.setup_kind == Some(SetupKind::Sheet)
    }

    /// The viewport shows the Sheet flat.
    pub(super) fn is_flat(&self) -> bool {
        self.on_sheet() && self.view2d.flat
    }

    /// Whether `c`, one of [`COMMANDS`], can run now. An import waits
    /// for a job; the others are edits or change the selection, so a job does
    /// not stop them.
    pub(super) fn draw_enabled(&self, c: Command) -> bool {
        self.open
            && match c {
                Command::PlaceArtwork => self.on_sheet() && !self.busy,
                Command::FlatView => self.on_sheet(),
                // The pointer needs the sheet to draw on.
                Command::Draw(_) => self.on_sheet() && self.sheet_sized,
                Command::Grid | Command::Snap => self.is_flat(),
                Command::SelectArtwork => self.on_sheet() && !self.shown_artwork.is_empty(),
                Command::CentreArtwork if self.not_centred.is_some() => false,
                _ => !self.artwork.is_empty(),
            }
    }

    /// Why `c`, a command that acts on artwork, cannot run for the artwork
    /// that is selected; `None` when that is not the reason.
    pub(super) fn why_not_artwork(&self, c: Command) -> Option<&'static str> {
        use Command as C;
        if matches!(
            c,
            C::SelectArtwork | C::PlaceArtwork | C::FlatView | C::Grid | C::Snap | C::Draw(_)
        ) {
            if !self.on_sheet() {
                return Some("why-not-a-sheet");
            }
            if matches!(c, C::Draw(_)) {
                return (!self.sheet_sized).then_some("why-draw-size");
            }
            if matches!(c, C::Grid | C::Snap) {
                return Some("why-not-flat");
            }
            return (c == C::SelectArtwork).then_some("why-sheet-shows-none");
        }
        let Selection::Artwork(a) = &self.selection else {
            return COMMANDS.contains(&c).then_some("why-no-artwork");
        };
        let one = matches!(c, C::Rename | C::MoveUp | C::MoveDown);
        let twice = c == C::Duplicate;
        let on_all =
            one || twice || COMMANDS.contains(&c) || matches!(c, C::Delete | C::ToggleBody);
        if on_all && a.is_inside() {
            return Some("why-inside-artwork");
        }
        if one && a.one().is_none() {
            return Some("why-several-artworks");
        }
        if on_all && a.sheet.is_none() {
            return Some("why-artwork-nowhere");
        }
        if c == C::CentreArtwork && self.not_centred.is_some() {
            return self.not_centred;
        }
        (c == C::CalculateSelected && self.selected_toolpaths.is_empty())
            .then_some("why-artwork-not-cut")
    }
}
