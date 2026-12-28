// SPDX-License-Identifier: MIT OR Apache-2.0

//! Single-line fonts: letters as strokes, for engraving along one line.
//!
//! The file is text, one statement a line. A line that starts with `#` is a
//! comment. Y points up and the baseline is at 0.
//!
//! ```text
//! font Name of the family
//! style Regular
//! cap 10                  height of a capital letter, in the units used
//! xheight 7               height of a small letter
//! line 17                 distance of two baselines
//! glyph A 8               a character (or U+0041) and its width
//! path M 0 0 L 3.5 10     strokes of the glyph above (see `path`)
//! mark acute              an accent, drawn about x = 0 for a small letter
//! path M -0.6 8 L 0.8 10
//! compose Á A acute       a glyph made of one before and an accent
//! ```
//!
//! An accent that lies above the small letters is raised by the height of a
//! taller base. A letter narrower than its accent is made wider, with 0.05 of
//! the capital height on each side. The marks `grave`, `acute`, `circumflex`, `tilde`,
//! `diaeresis`, `ring`, `cedilla`, `caron` and `macron` are also found when
//! the text has the combining character after the letter.

use crate::MAX_LETTER_POINTS;
use crate::path::{Contour, bounds, parse_path};
use std::collections::BTreeMap;

/// The id and the text of the single-line font that FluutCAM brings.
pub const BUILTIN_FONT: (&str, &str) = (
    "fluut/fluutcam-line",
    include_str!("../fonts/fluutcam-line.linefont"),
);

/// The smallest capital height, x-height and line distance.
const MIN_UNITS: f64 = 1e-3;
/// The most glyphs and marks in a file.
const MAX_GLYPHS: usize = 20_000;
/// The most points in all glyphs together.
const MAX_FILE_POINTS: usize = 2_000_000;

/// What is wrong in a single-line font file, and where.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {what}")]
pub struct LineFontError {
    /// Line number, from 1.
    pub line: usize,
    pub what: String,
}

#[derive(Debug, Clone)]
pub(crate) struct LineGlyph {
    pub(crate) advance: f64,
    pub(crate) strokes: Vec<Contour>,
}

/// A single-line font.
#[derive(Debug, Clone)]
pub struct LineFont {
    pub family: String,
    pub style: String,
    pub(crate) cap: f64,
    pub(crate) line: f64,
    pub(crate) glyphs: Vec<LineGlyph>,
    index: BTreeMap<char, usize>,
    /// Letter and combining character to the letter with that accent.
    combined: BTreeMap<(char, char), char>,
}

impl LineFont {
    /// Number of the glyph for `c`.
    pub(crate) fn glyph(&self, c: char) -> Option<usize> {
        self.index.get(&c).copied()
    }

    /// The character for `base` followed by `mark`, if the font has it.
    pub(crate) fn combine(&self, base: char, mark: char) -> Option<char> {
        self.combined.get(&(base, mark)).copied()
    }
}

/// The combining character of a mark name.
fn combining(name: &str) -> Option<char> {
    Some(match name {
        "grave" => '\u{300}',
        "acute" => '\u{301}',
        "circumflex" => '\u{302}',
        "tilde" => '\u{303}',
        "macron" => '\u{304}',
        "diaeresis" => '\u{308}',
        "ring" => '\u{30A}',
        "caron" => '\u{30C}',
        "cedilla" => '\u{327}',
        _ => return None,
    })
}

/// Whether the bytes are meant to be a single-line font: the first statement
/// is one of its words.
pub(crate) fn looks_like(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    head.split(|&b| b == b'\n')
        .map(|l| l.trim_ascii())
        .find(|l| !l.is_empty() && !l.starts_with(b"#"))
        .is_some_and(|l| l.starts_with(b"font ") || l.starts_with(b"cap "))
}

fn character(s: &str) -> Option<char> {
    if let Some(hex) = s.strip_prefix("U+").filter(|h| !h.is_empty()) {
        return char::from_u32(u32::from_str_radix(hex, 16).ok()?);
    }
    let mut it = s.chars();
    let c = it.next()?;
    it.next().is_none().then_some(c)
}

fn length(s: &str) -> Option<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1e6)
}

/// Where the `path` lines go.
enum Target {
    None,
    Glyph(usize),
    Mark(String),
}

/// Reads a single-line font.
pub fn parse(bytes: &[u8]) -> Result<LineFont, LineFontError> {
    let err = |line: usize, what: &str| LineFontError {
        line,
        what: what.to_owned(),
    };
    if bytes.len() > crate::MAX_FONT_BYTES {
        return Err(err(1, "the file is too large"));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| {
        let line = bytes[..e.valid_up_to()]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            + 1;
        err(line, "not UTF-8 text")
    })?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut font = LineFont {
        family: String::new(),
        style: "Regular".into(),
        cap: 0.0,
        line: 0.0,
        glyphs: Vec::new(),
        index: BTreeMap::new(),
        combined: BTreeMap::new(),
    };
    let mut xheight = None;
    let mut marks: BTreeMap<String, Vec<Contour>> = BTreeMap::new();
    let mut target = Target::None;
    let mut points = 0;
    let mut last = 1;
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        last = n;
        let s = raw.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let (word, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
        let rest = rest.trim();
        let args: Vec<&str> = rest.split_ascii_whitespace().take(8).collect();
        if font.glyphs.len() + marks.len() > MAX_GLYPHS {
            return Err(err(n, "too many glyphs"));
        }
        match word {
            "font" | "style" => {
                let name: String = rest.chars().filter(|c| !c.is_control()).take(200).collect();
                if name.is_empty() {
                    return Err(err(n, "a name is missing"));
                }
                if word == "font" {
                    font.family = name;
                } else {
                    font.style = name;
                }
            }
            "cap" | "xheight" | "line" => {
                let v = match args[..] {
                    [v] => length(v).filter(|&v| v >= MIN_UNITS),
                    _ => None,
                }
                .ok_or_else(|| err(n, "a number of 0.001 or more is expected"))?;
                match word {
                    "cap" => font.cap = v,
                    "line" => font.line = v,
                    _ => xheight = Some(v),
                }
            }
            "glyph" => {
                let [c, advance] = args[..] else {
                    return Err(err(n, "a character and a width are expected"));
                };
                let c = character(c).ok_or_else(|| err(n, "not one character"))?;
                let advance = length(advance).ok_or_else(|| err(n, "the width is not a number"))?;
                if font.index.insert(c, font.glyphs.len()).is_some() {
                    return Err(err(n, "this character was there before"));
                }
                target = Target::Glyph(font.glyphs.len());
                font.glyphs.push(LineGlyph {
                    advance,
                    strokes: Vec::new(),
                });
            }
            "mark" => {
                let [name] = args[..] else {
                    return Err(err(n, "one name is expected"));
                };
                if marks.insert(name.to_owned(), Vec::new()).is_some() {
                    return Err(err(n, "this mark was there before"));
                }
                target = Target::Mark(name.to_owned());
            }
            "path" => {
                let strokes =
                    parse_path(rest, MAX_LETTER_POINTS).map_err(|e| err(n, &e.to_string()))?;
                points += strokes.iter().map(Contour::points).sum::<usize>();
                let to = match &target {
                    Target::Glyph(g) => &mut font.glyphs[*g].strokes,
                    Target::Mark(m) => marks.entry(m.clone()).or_default(),
                    Target::None => return Err(err(n, "no glyph or mark is above")),
                };
                to.extend(strokes);
                let here: usize = to.iter().map(Contour::points).sum();
                if here > MAX_LETTER_POINTS || points > MAX_FILE_POINTS {
                    return Err(err(n, "too many points"));
                }
            }
            "compose" => {
                target = Target::None;
                let [c, base, mark] = args[..] else {
                    return Err(err(n, "a character, its base and a mark are expected"));
                };
                let (Some(c), Some(base)) = (character(c), character(base)) else {
                    return Err(err(n, "not one character"));
                };
                let g = font
                    .glyph(base)
                    .ok_or_else(|| err(n, "the base is not a glyph above"))?;
                let accent = marks
                    .get(mark)
                    .ok_or_else(|| err(n, "the mark is not above"))?;
                let xheight = xheight.unwrap_or(0.7 * font.cap);
                let glyph = compose(&font.glyphs[g], accent, xheight, 0.05 * font.cap);
                points += glyph.strokes.iter().map(Contour::points).sum::<usize>();
                if points > MAX_FILE_POINTS {
                    return Err(err(n, "too many points"));
                }
                if font.index.insert(c, font.glyphs.len()).is_some() {
                    return Err(err(n, "this character was there before"));
                }
                font.glyphs.push(glyph);
                if let Some(m) = combining(mark) {
                    font.combined.insert((base, m), c);
                    // Accents are put on the i without its dot, and the text
                    // has the i with it.
                    if base == 'ı' {
                        font.combined.insert(('i', m), c);
                    }
                }
            }
            _ => return Err(err(n, "not a statement of a font")),
        }
    }
    if font.family.is_empty() {
        return Err(err(last, "the line `font <name>` is missing"));
    }
    if font.cap <= 0.0 || font.line <= 0.0 {
        return Err(err(last, "`cap` and `line` are needed"));
    }
    Ok(font)
}

fn compose(base: &LineGlyph, mark: &[Contour], xheight: f64, side: f64) -> LineGlyph {
    let own = bounds(&base.strokes);
    let centre = own.map_or(base.advance / 2.0, |b| (b[0] + b[2]) / 2.0);
    let above = bounds(mark).is_some_and(|m| m[1] >= xheight);
    let raise = match own {
        Some(b) if above => (b[3] - xheight).max(0.0),
        _ => 0.0,
    };
    let mut strokes = base.strokes.clone();
    strokes.extend(
        mark.iter()
            .map(|c| c.map(|p| fluut_geom::Point2::new(p.x() + centre, p.y() + raise))),
    );
    // An accent that is wider than the letter gets room of its own.
    let mut advance = base.advance;
    if let Some(all) = bounds(&strokes) {
        let shift = (side - all[0]).max(0.0);
        if shift > 0.0 {
            strokes = strokes
                .iter()
                .map(|c| c.map(|p| fluut_geom::Point2::new(p.x() + shift, p.y())))
                .collect();
        }
        advance = (advance + shift).max(all[2] + shift + side);
    }
    LineGlyph { advance, strokes }
}
