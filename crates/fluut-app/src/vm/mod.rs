// SPDX-License-Identifier: MIT OR Apache-2.0

//! View models (D13 §1): what the widgets show, derived from a
//! [`Snapshot`](crate::session::Snapshot), the running job and the UI state.
//! They know nothing of `egui`, so they are tested without a window.

pub mod artwork;
pub mod bodies;
pub mod built_in;
pub mod crash;
pub mod entry;
pub mod fit;
pub mod form_history;
pub mod guide;
pub mod handles;
pub mod height_pick;
pub mod inlay;
pub mod inspector;
pub mod library_posts;
pub mod library_tools;
pub mod link;
pub mod machines;
pub mod measure;
pub mod palette;
pub mod paths;
pub mod pick;
pub mod playback;
pub mod post_import;
pub mod post_warnings;
pub mod ribbon;
pub mod section;
pub mod setup;
pub mod shortcuts;
pub mod status;
pub mod templates;
pub mod timeline;
pub mod tool_import;
pub mod tool_libs;
pub mod tool_list;
pub mod tree;
pub mod unsaved;
pub mod view2d;
pub mod visible;

use fluut_model::project::{Half, half_id, half_of, plan_id};

/// What is selected in the browser or the viewport.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Selection {
    #[default]
    None,
    Setup(String),
    Toolpath(String),
    /// A half of a V inlay, on its Sheet or on none (D19 §4.6).
    Half {
        inlay: String,
        half: Half,
    },
    /// A face picked in the viewport, by id (`f-<stem>.<i>`).
    Face {
        setup: String,
        face: String,
    },
    /// A body of the model, from the Browser's Model list (#61).
    Body(String),
    /// An edge picked in the viewport, by id (`e-<stem>.<i>`) (#72).
    Edge {
        setup: String,
        edge: String,
    },
    /// Artwork, on a Sheet or on none (D19 §5.1). It holds artwork only.
    Artwork(artwork::select::ArtworkSel),
    /// The model as a whole, from the Browser.
    Model,
    /// A tool library the project refers to, by its place in the list.
    ToolLibrary(usize),
}

impl Selection {
    /// The row of the toolpath `id`: for a part of a toolpath with several
    /// tools that toolpath, and for one of an inlay the half that it cuts.
    pub fn of_toolpath(id: &str) -> Selection {
        match half_of(id) {
            Some((inlay, half)) => Selection::half(inlay, half),
            None => Selection::Toolpath(plan_id(id).to_owned()),
        }
    }

    pub fn half(inlay: &str, half: Half) -> Selection {
        Selection::Half {
            inlay: inlay.to_owned(),
            half,
        }
    }

    /// The id of the selected row of a list of toolpaths: that of a toolpath,
    /// or [`half_id`].
    pub fn row_id(&self) -> Option<String> {
        match self {
            Selection::Toolpath(id) => Some(id.clone()),
            Selection::Half { inlay, half } => Some(half_id(inlay, *half)),
            _ => None,
        }
    }
}

/// How the viewport shows the model, besides the camera (D13 §2
/// `DisplayOptions`): which bodies and toolpaths are hidden, Measure and
/// Section view. None of it is saved in the project or changes machining (#61).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Display {
    /// Ids of the bodies the viewport does not draw.
    pub hidden: std::collections::BTreeSet<String>,
    /// **Show toolpaths** is switched off (#247).
    pub paths_off: bool,
    /// The toolpaths and halves of inlays whose eye is shut, by the id of
    /// their row ([`Selection::row_id`]).
    pub hidden_paths: std::collections::BTreeSet<String>,
    /// Measure, while it is on.
    pub measure: Option<measure::MeasureState>,
    /// Section view, while it is on.
    pub section: Option<section::SectionState>,
    /// **Show on the model**: the toolpath and the row whose height is drawn
    /// (#242).
    pub height: Option<(String, height_pick::HeightRow)>,
}

/// Formats a number for display: no trailing zeros, at most 4 decimals, the
/// decimal separator of the UI locale.
pub fn fmt_num(v: f64) -> String {
    fluut_i18n::format_number(v, 4, &crate::text::locale())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_drop_trailing_zeros() {
        assert_eq!(fmt_num(6.0), "6");
        assert_eq!(fmt_num(0.25), "0.25");
        assert_eq!(fmt_num(1.0 / 3.0), "0.3333");
        assert_eq!(fmt_num(-0.00001), "0");
    }

    #[test]
    fn numbers_use_the_locale_separator() {
        use crate::text::{locale, set_locale};
        let before = locale();
        set_locale(fluut_i18n::Locale::parse("de").unwrap());
        let s = fmt_num(0.25);
        set_locale(before);
        assert_eq!(s, "0,25");
    }
}
