// SPDX-License-Identifier: MIT OR Apache-2.0

//! Errors and messages: a stable code and the data for it (D19 §7.2).

use crate::font::FontError;
use fluut_cam::region::RegionFailure;

/// Why there are no curves.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ArtError {
    #[error(transparent)]
    Font(#[from] FontError),
    #[error("the text has more than {max} characters", max = crate::MAX_LETTERS)]
    TooManyLetters(usize),
    #[error("letter {letter} of line {line} ({text:?}) has too many points")]
    LetterTooComplex {
        line: u32,
        letter: u32,
        text: String,
    },
    #[error("the text has too many points")]
    TooComplex,
    /// A setting that is not finite or out of range.
    #[error("the value of {0} cannot be used")]
    BadValue(&'static str),
    /// A kept text that is not valid (it comes from a project file).
    #[error("the kept text is not valid: {0}")]
    BadKept(&'static str),
    #[error("the curve for the text has no length")]
    NoPath,
    #[error(
        "the outline of letter {letter} of line {line} ({text:?}) could not be united: {failure}"
    )]
    Union {
        line: u32,
        letter: u32,
        text: String,
        failure: RegionFailure,
    },
}

impl ArtError {
    /// The diagnostic code.
    pub fn code(&self) -> &'static str {
        match self {
            ArtError::Font(e) => e.code(),
            ArtError::TooManyLetters(_) => "art.text.too_long",
            ArtError::LetterTooComplex { .. } => "art.text.letter_complex",
            ArtError::TooComplex => "art.text.complex",
            ArtError::BadValue(_) => "art.text.value",
            ArtError::BadKept(_) => "art.text.kept",
            ArtError::NoPath => "art.text.along.empty",
            ArtError::Union { .. } => "art.text.union",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

/// Something that the user is told. The curves are still made.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The font has no sign for `ch`; a box stands in its place.
    MissingGlyph { ch: char, font: String },
    /// `count` letters lie past an end of an open curve, on its tangent.
    PastEnd { count: usize },
    /// `count` pairs of letters run into each other in a bend.
    Crowded { count: usize },
    /// The letter spacing cannot make the text as narrow as the box.
    FitWidth { width: f64, wanted: f64 },
    /// The text is higher than the box.
    FitHeight { height: f64, wanted: f64 },
}

impl Message {
    pub fn code(&self) -> &'static str {
        match self {
            Message::MissingGlyph { .. } => "art.font.glyph",
            Message::PastEnd { .. } => "art.text.along.past_end",
            Message::Crowded { .. } => "art.text.along.crowded",
            Message::FitWidth { .. } => "art.text.fit.width",
            Message::FitHeight { .. } => "art.text.fit.height",
        }
    }

    pub fn severity(&self) -> Severity {
        match self {
            Message::MissingGlyph { .. } => Severity::Error,
            _ => Severity::Warning,
        }
    }
}
