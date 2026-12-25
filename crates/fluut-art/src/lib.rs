// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork that is made from settings, not read from a drawing (design D19).
//! For now: text.
//!
//! - [`Font`] reads a TrueType or OpenType font, or one of the single-line
//!   fonts of FluutCAM ([`linefont`]), from bytes.
//! - [`system`] finds the fonts of the computer.
//! - [`layout`] places the letters and gives a [`KeptText`], the form that a
//!   project keeps (D19 §3.5). [`KeptText::curves`] turns that form alone into
//!   lines and arcs, so that a text is cut the same without its font.
//!
//! Font files come from strangers: every bad input gives an error value.
//! Nothing here holds words for the user; errors and messages carry a code
//! and data, and the window writes the sentence.
//!
//! Lengths are mm unless a name says otherwise. The kept form is in parts of
//! the capital height.

mod along;
mod error;
mod fit;
mod font;
mod kept;
mod layout;
pub mod linefont;
mod outline;
pub mod path;
pub mod system;
mod wire;

pub use along::{Along, Side};
pub use error::{ArtError, Message, Severity};
pub use font::{FaceInfo, Font, FontError, faces, file_hash};
pub use kept::{ArtCurve, CurveOptions, FontRef, KeptGlyph, KeptLetter, KeptText, TextCurves};
pub use layout::{Align, Fit, FitBy, Laid, Settings, layout, text_curves};
pub use wire::wire_body;

/// The largest font file that is read.
pub const MAX_FONT_BYTES: usize = 64 * 1024 * 1024;
/// The most characters in a text, and letters in a kept text.
pub const MAX_LETTERS: usize = 10_000;
/// The most points in one letter (and the most lines and arcs fitted to it).
pub const MAX_LETTER_POINTS: usize = 100_000;
/// The smallest tolerance for lines and arcs (mm).
pub const MIN_TOLERANCE: f64 = 1e-5;
