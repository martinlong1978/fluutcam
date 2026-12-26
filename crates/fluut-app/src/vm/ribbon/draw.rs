// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Draw stage (D19 §5.3): the commands for the artwork on a Sheet, when
//! each can run, and why not.

use super::{Command, GroupId, RibbonVm, Selection};
use fluut_model::project::SetupKind;

/// The commands that this stage brings, each once.
pub(super) const COMMANDS: [Command; 4] = [
    Command::CentreArtwork,
    Command::TurnArtwork,
    Command::MirrorArtwork,
    Command::SelectArtwork,
];

/// The groups of the stage.
pub(super) fn groups() -> Vec<(GroupId, Vec<Command>)> {
    use Command as C;
    vec![
        (GroupId::Place, vec![C::Reimport]),
        (
            GroupId::Arrange,
            vec![C::CentreArtwork, C::TurnArtwork, C::MirrorArtwork],
        ),
        (GroupId::Select, vec![C::SelectArtwork]),
        (
            GroupId::Selected,
            vec![C::Rename, C::ToggleBody, C::MoveUp, C::MoveDown, C::Delete],
        ),
    ]
}

impl RibbonVm {
    /// The current Setup is a Sheet: only there is a place for artwork.
    pub(super) fn on_sheet(&self) -> bool {
        self.setup_kind == Some(SetupKind::Sheet)
    }

    /// Whether `c`, one of [`COMMANDS`], can run now. They are edits or
    /// change the selection, so a job does not stop them.
    pub(super) fn draw_enabled(&self, c: Command) -> bool {
        self.open
            && match c {
                Command::SelectArtwork => self.on_sheet() && !self.shown_artwork.is_empty(),
                _ => !self.artwork.is_empty(),
            }
    }

    /// Why `c`, a command that acts on artwork, cannot run for the artwork
    /// that is selected; `None` when that is not the reason.
    pub(super) fn why_not_artwork(&self, c: Command) -> Option<&'static str> {
        use Command as C;
        if c == C::SelectArtwork {
            return Some(if self.on_sheet() {
                "why-sheet-shows-none"
            } else {
                "why-not-a-sheet"
            });
        }
        let Selection::Artwork(a) = &self.selection else {
            return COMMANDS.contains(&c).then_some("why-no-artwork");
        };
        let one = matches!(c, C::Rename | C::MoveUp | C::MoveDown);
        let on_all = one || COMMANDS.contains(&c) || matches!(c, C::Delete | C::ToggleBody);
        if on_all && a.is_inside() {
            return Some("why-inside-artwork");
        }
        if one && a.one().is_none() {
            return Some("why-several-artworks");
        }
        if on_all && a.sheet.is_none() {
            return Some("why-artwork-nowhere");
        }
        (c == C::CalculateSelected && self.selected_toolpaths.is_empty())
            .then_some("why-artwork-not-cut")
    }
}
