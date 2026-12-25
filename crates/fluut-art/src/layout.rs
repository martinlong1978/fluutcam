// SPDX-License-Identifier: MIT OR Apache-2.0

//! Placing the letters.

use crate::font::{Kind, draw};
use crate::kept::{MAX_OUTLINE, MAX_POSITION, MAX_TEXT_POINTS};
use crate::linefont::LineFont;
use crate::path::{Contour, bounds, parse_path, write_path};
use crate::{
    ArtError, CurveOptions, Font, FontError, FontRef, KeptGlyph, KeptLetter, KeptText, MAX_LETTERS,
    Message, TextCurves,
};
use fluut_cam::region::catch_quiet;
use fluut_geom::Point2;
use harfrust::{Direction, Feature, ShapeOptions, UnicodeBuffer};
use serde::{Deserialize, Serialize};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use unicode_bidi::BidiInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Centre,
    Right,
}

/// What [`Fit`] changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitBy {
    /// The size: the largest at which the text is inside the box.
    #[default]
    Size,
    /// The letter spacing: the widest line gets the width of the box.
    Spacing,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub by: FitBy,
}

/// The settings of a text (D19 §3.5).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub text: String,
    /// Height of a capital letter (mm).
    pub size: f64,
    pub align: Align,
    /// Added between letters (mm).
    pub letter_spacing: f64,
    /// Distance of the lines, as a factor of the line height of the font.
    pub line_spacing: f64,
    pub kerning: bool,
    pub fit: Option<Fit>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            text: String::new(),
            size: 10.0,
            align: Align::Left,
            letter_spacing: 0.0,
            line_spacing: 1.0,
            kerning: true,
            fit: None,
        }
    }
}

/// A text that was laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct Laid {
    pub kept: KeptText,
    pub messages: Vec<Message>,
}

/// The largest size (mm) of a capital letter.
pub(crate) const MAX_SIZE: f64 = 1e5;
/// The largest side (mm) of a box to fit into.
const MAX_BOX: f64 = 1e6;
/// Numbers of the kept form are rounded to this part of a capital height, so
/// that they are written short and read back exactly.
const STEP: f64 = 1e9;

fn rounded(v: f64) -> f64 {
    (v * STEP).round() / STEP + 0.0
}

fn check(s: &Settings) -> Result<(), ArtError> {
    let in_range = |v: f64, max: f64| v.is_finite() && v > 0.0 && v <= max;
    if !in_range(s.size, MAX_SIZE) {
        return Err(ArtError::BadValue("size"));
    }
    if !(s.letter_spacing.is_finite() && s.letter_spacing.abs() <= MAX_SIZE) {
        return Err(ArtError::BadValue("letter_spacing"));
    }
    if !(s.line_spacing.is_finite() && s.line_spacing.abs() <= 100.0) {
        return Err(ArtError::BadValue("line_spacing"));
    }
    if s.fit
        .is_some_and(|f| !(in_range(f.width, MAX_BOX) && in_range(f.height, MAX_BOX)))
    {
        return Err(ArtError::BadValue("fit"));
    }
    Ok(())
}

/// A glyph as the shaper placed it. Lengths in parts of the capital height.
struct Shaped {
    glyph: u32,
    /// Byte of the line where its characters start.
    cluster: usize,
    advance: f64,
    dx: f64,
    dy: f64,
}

/// Turns characters into glyphs of one font.
enum Shaper<'a> {
    Outline {
        font: skrifa::FontRef<'a>,
        data: Box<harfrust::ShaperData>,
        cap: f64,
    },
    Line(&'a LineFont),
}

impl Shaper<'_> {
    /// The glyphs of a run of one direction, from left to right.
    fn run(&self, text: &str, rtl: bool, features: &[Feature]) -> Vec<Shaped> {
        match self {
            Shaper::Outline { font, data, cap } => {
                let mut buffer = UnicodeBuffer::new();
                for (i, c) in text.char_indices() {
                    buffer.add(c, i as u32);
                }
                buffer.set_direction(if rtl {
                    Direction::RightToLeft
                } else {
                    Direction::LeftToRight
                });
                buffer.guess_segment_properties();
                let shaper = data.shaper(font).build();
                let out = shaper.shape(buffer, ShapeOptions::new().features(features));
                out.glyph_infos()
                    .iter()
                    .zip(out.glyph_positions())
                    .map(|(g, p)| Shaped {
                        glyph: g.glyph_id,
                        cluster: g.cluster as usize,
                        advance: f64::from(p.x_advance) / cap,
                        dx: f64::from(p.x_offset) / cap,
                        dy: f64::from(p.y_offset) / cap,
                    })
                    .collect()
            }
            Shaper::Line(f) => {
                // A letter and a combining accent are one sign.
                let mut signs: Vec<(usize, char)> = Vec::new();
                for (i, c) in text.char_indices() {
                    match signs.last_mut() {
                        Some(last) if f.combine(last.1, c).is_some() => {
                            last.1 = f.combine(last.1, c).unwrap_or(c);
                        }
                        _ => signs.push((i, c)),
                    }
                }
                if rtl {
                    signs.reverse();
                }
                let missing = f.glyphs.len();
                signs
                    .into_iter()
                    .map(|(cluster, c)| {
                        let glyph = f.glyph(c).unwrap_or(missing);
                        Shaped {
                            glyph: glyph as u32,
                            cluster,
                            advance: f
                                .glyphs
                                .get(glyph)
                                .map_or(BOX_ADVANCE, |g| g.advance / f.cap),
                            dx: 0.0,
                            dy: 0.0,
                        }
                    })
                    .collect()
            }
        }
    }

    /// Outline or strokes of a glyph, in parts of the capital height.
    fn contours(&self, glyph: u32) -> Result<Vec<Contour>, FontError> {
        let (raw, cap) = match self {
            Shaper::Outline { font, cap, .. } => (draw(font, glyph)?, *cap),
            Shaper::Line(f) => match f.glyphs.get(glyph as usize) {
                Some(g) => (g.strokes.clone(), f.cap),
                None => return Ok(Vec::new()),
            },
        };
        // What a kept text may hold; far beyond any letter.
        if bounds(&raw).is_some_and(|b| b.iter().any(|v| (v / cap).abs() > MAX_OUTLINE)) {
            return Err(FontError::Broken("a letter is far too large".into()));
        }
        Ok(raw
            .iter()
            .map(|c| c.map(|p| Point2::new(rounded(p.x() / cap), rounded(p.y() / cap))))
            .filter(|c| !c.cmds.is_empty())
            .collect())
    }

    /// Whether the number stands for a character that the font lacks.
    fn is_missing(&self, glyph: u32) -> bool {
        match self {
            Shaper::Outline { .. } => glyph == 0,
            Shaper::Line(f) => glyph as usize >= f.glyphs.len(),
        }
    }
}

/// Width of the box that stands for a missing sign.
const BOX_ADVANCE: f64 = 0.66;

/// The box that stands for a missing sign.
fn missing_box(single_line: bool) -> Vec<Contour> {
    let path = if single_line {
        "M 0.08 0 L 0.58 0 L 0.58 1 L 0.08 1 Z M 0.08 0 L 0.58 1 M 0.08 1 L 0.58 0"
    } else {
        "M 0.08 0 L 0.08 1 L 0.58 1 L 0.58 0 Z M 0.15 0.07 L 0.51 0.07 L 0.51 0.93 L 0.15 0.93 Z"
    };
    parse_path(path, 100).expect("a valid path")
}

/// Whether a character should be seen on the wood.
fn visible(c: char) -> bool {
    !(c.is_whitespace()
        || c.is_control()
        || matches!(c,
            '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}'
            | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{E0000}'..='\u{E0FFF}'))
}

/// A placed glyph of a line, before letter spacing and alignment.
struct Placed {
    glyph: u32,
    cluster: usize,
    x: f64,
    y: f64,
    /// Number of its cluster from the left.
    step: usize,
}

struct Line {
    placed: Vec<Placed>,
    width: f64,
    /// Number of places between letters.
    gaps: usize,
}

impl Line {
    /// Where the line starts when `spacing` is added between letters.
    fn origin(&self, spacing: f64, align: Align) -> f64 {
        let width = self.width + self.gaps as f64 * spacing;
        match align {
            Align::Left => 0.0,
            Align::Centre => -width / 2.0,
            Align::Right => -width,
        }
    }

    fn x(&self, p: &Placed, spacing: f64, align: Align) -> f64 {
        self.origin(spacing, align) + p.x + p.step as f64 * spacing
    }
}

/// The box of the outlines of all lines.
fn ink(
    lines: &[Line],
    boxes: &BTreeMap<u32, [f64; 4]>,
    spacing: f64,
    align: Align,
) -> Option<[f64; 4]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for line in lines {
        for p in &line.placed {
            if let Some(g) = boxes.get(&p.glyph) {
                let x = line.x(p, spacing, align);
                b = [
                    b[0].min(x + g[0]),
                    b[1].min(p.y + g[1]),
                    b[2].max(x + g[2]),
                    b[3].max(p.y + g[3]),
                ];
            }
        }
    }
    (b[0] <= b[2]).then_some(b)
}

/// The added letter spacing with which the block is `target` wide, and
/// whether it could be found.
fn spacing_for(
    lines: &[Line],
    boxes: &BTreeMap<u32, [f64; 4]>,
    start: f64,
    align: Align,
    target: f64,
) -> (f64, bool) {
    let width = |s: f64| ink(lines, boxes, s, align).map_or(0.0, |b| b[2] - b[0]);
    if lines.iter().all(|l| l.gaps == 0) {
        return (start, (width(start) - target).abs() <= 1e-9 * target);
    }
    // No letter goes back past the start of the one before it.
    let narrowest = lines
        .iter()
        .flat_map(|l| l.placed.windows(2))
        .map(|w| (w[1].x - w[0].x).abs())
        .filter(|&d| d > 1e-9)
        .fold(f64::INFINITY, f64::min);
    let mut low = if narrowest.is_finite() {
        -narrowest
    } else {
        0.0
    };
    if width(low) > target {
        return (low, false);
    }
    let mut high = target.max(1.0);
    for _ in 0..40 {
        if width(high) >= target {
            break;
        }
        high *= 2.0;
    }
    for _ in 0..80 {
        let mid = 0.5 * (low + high);
        if width(mid) < target {
            low = mid;
        } else {
            high = mid;
        }
    }
    (low, (width(low) - target).abs() <= 1e-6 * target)
}

/// Places the letters of a text.
///
/// Lines are at `line_spacing` times the line height of the font (ascender,
/// descender and line gap). Each line is put left of, about or right of
/// x = 0 as `align` says, and the first has its baseline at y = 0. Ligatures
/// and kerning are those of the font; letters that are spaced apart (by
/// `letter_spacing` or to fit a box) are not joined by ligatures. A tab
/// counts as four spaces, and spaces at the end of a line do not count.
pub fn layout(font: &Font, settings: &Settings) -> Result<Laid, ArtError> {
    check(settings)?;
    let n = settings.text.chars().count();
    if n > MAX_LETTERS {
        return Err(ArtError::TooManyLetters(n));
    }
    // The font readers are written not to panic; if one does all the same,
    // the font is damaged and the program goes on.
    catch_quiet(|| place(font, settings))
        .unwrap_or_else(|_| Err(FontError::Broken("the reader stopped".into()).into()))
}

fn place(font: &Font, s: &Settings) -> Result<Laid, ArtError> {
    let (shaper, line_height) = match font.kind() {
        Kind::Outline(o) => {
            let f = o.font()?;
            let data = Box::new(harfrust::ShaperData::new(&f));
            (
                Shaper::Outline {
                    font: f,
                    data,
                    cap: o.cap_height,
                },
                o.line_height / o.cap_height,
            )
        }
        Kind::Line(l) => (Shaper::Line(l), l.line / l.cap),
    };
    let single_line = font.info().single_line;
    let spread = s.letter_spacing != 0.0 || s.fit.is_some_and(|f| f.by == FitBy::Spacing);
    let off = |tag: &[u8; 4]| Feature::new(harfrust::Tag::new(tag), 0, ..);
    let mut features = Vec::new();
    if !s.kerning {
        features.push(off(b"kern"));
    }
    if spread {
        features.extend([off(b"liga"), off(b"clig")]);
    }

    let mut contours: BTreeMap<u32, Vec<Contour>> = BTreeMap::new();
    let mut advances: BTreeMap<u32, f64> = BTreeMap::new();
    let mut texts: BTreeMap<u32, String> = BTreeMap::new();
    let mut missing: Vec<char> = Vec::new();
    let mut points = 0usize;
    let mut lines = Vec::new();
    for (line_no, raw) in s.text.split('\n').enumerate() {
        let text: String = raw
            .trim_end()
            .replace('\t', "    ")
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        let bidi = BidiInfo::new(&text, None);
        let mut shaped = Vec::new();
        for para in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(para, para.range.clone());
            for run in runs {
                let start = run.start;
                let rtl = levels[start].is_rtl();
                let mut part = shaper.run(&text[run], rtl, &features);
                for g in &mut part {
                    g.cluster += start;
                }
                shaped.extend(part);
            }
        }
        // Where the characters of each cluster end.
        let mut starts: Vec<usize> = shaped.iter().map(|g| g.cluster).collect();
        starts.sort_unstable();
        starts.dedup();
        let characters = |cluster: usize| {
            let end = starts
                .get(starts.partition_point(|&c| c <= cluster))
                .copied()
                .unwrap_or(text.len());
            text.get(cluster..end).unwrap_or("")
        };
        for g in &shaped {
            if let Entry::Vacant(e) = contours.entry(g.glyph) {
                e.insert(shaper.contours(g.glyph)?);
            }
        }
        // Clusters that would leave nothing on the wood, though they should.
        let inked: BTreeSet<usize> = shaped
            .iter()
            .filter(|g| !contours[&g.glyph].is_empty())
            .map(|g| g.cluster)
            .collect();
        let mut pen = 0.0;
        let mut step = 0;
        let mut placed = Vec::with_capacity(shaped.len());
        for (i, g) in shaped.iter().enumerate() {
            if i > 0 && shaped[i - 1].cluster != g.cluster {
                step += 1;
            }
            let chars = characters(g.cluster);
            let mut advance = g.advance;
            // A space or a sign without a picture that the font lacks: no
            // box, and only a space takes room.
            if shaper.is_missing(g.glyph) && !chars.chars().any(visible) {
                if chars.chars().any(char::is_whitespace) {
                    pen += advance;
                }
                continue;
            }
            let unknown = shaper.is_missing(g.glyph) && chars.chars().any(visible);
            let empty = !inked.contains(&g.cluster) && chars.chars().any(visible);
            if unknown || empty {
                if let Some(ch) = chars.chars().find(|&c| visible(c))
                    && !missing.contains(&ch)
                {
                    missing.push(ch);
                }
                let c = contours.entry(g.glyph).or_default();
                if c.is_empty() {
                    *c = missing_box(single_line);
                }
                if advance <= 0.0 || empty {
                    advance = advance.max(BOX_ADVANCE);
                }
            }
            points += contours[&g.glyph]
                .iter()
                .map(Contour::points)
                .sum::<usize>();
            if points > MAX_TEXT_POINTS {
                return Err(ArtError::TooComplex);
            }
            advances.entry(g.glyph).or_insert(advance);
            texts.entry(g.glyph).or_insert_with(|| chars.to_owned());
            placed.push(Placed {
                glyph: g.glyph,
                cluster: g.cluster,
                x: pen + g.dx,
                y: g.dy - line_no as f64 * s.line_spacing * line_height,
                step,
            });
            pen += advance;
        }
        // Spaces take room but are not letters.
        placed.retain(|p| !contours[&p.glyph].is_empty());
        lines.push(Line {
            placed,
            width: pen,
            gaps: step,
        });
    }

    let boxes: BTreeMap<u32, [f64; 4]> = contours
        .iter()
        .filter_map(|(&g, c)| Some((g, bounds(c)?)))
        .collect();
    let mut messages: Vec<Message> = missing
        .into_iter()
        .map(|ch| Message::MissingGlyph {
            ch,
            font: font.info().family.clone(),
        })
        .collect();
    let mut size = s.size;
    let mut spacing = s.letter_spacing / s.size;
    match s.fit {
        Some(fit) if fit.by == FitBy::Size => {
            if let Some(b) = ink(&lines, &boxes, spacing, s.align) {
                let k = (fit.width / (b[2] - b[0])).min(fit.height / (b[3] - b[1]));
                if k.is_finite() && k > 0.0 {
                    size = k.min(MAX_SIZE);
                }
            }
        }
        Some(fit) if ink(&lines, &boxes, spacing, s.align).is_some() => {
            let target = fit.width / size;
            let (found, fits) = spacing_for(&lines, &boxes, spacing, s.align, target);
            spacing = found;
            if let Some(b) = ink(&lines, &boxes, spacing, s.align) {
                if !fits {
                    messages.push(Message::FitWidth {
                        width: (b[2] - b[0]) * size,
                        wanted: fit.width,
                    });
                }
                let height = (b[3] - b[1]) * size;
                if height > fit.height * (1.0 + 1e-9) {
                    messages.push(Message::FitHeight {
                        height,
                        wanted: fit.height,
                    });
                }
            }
        }
        _ => {}
    }

    let mut letters = Vec::new();
    for (line_no, line) in lines.iter().enumerate() {
        // In reading order.
        let mut order: Vec<&Placed> = line.placed.iter().collect();
        order.sort_by_key(|p| p.cluster);
        letters.extend(order.into_iter().map(|p| {
            KeptLetter(
                p.glyph,
                line_no as u32,
                rounded(line.x(p, spacing, s.align)),
                rounded(p.y),
            )
        }));
    }
    if letters
        .iter()
        .any(|l| !(l.2.abs() <= MAX_POSITION && l.3.abs() <= MAX_POSITION))
    {
        return Err(ArtError::BadValue("letter_spacing"));
    }
    if letters.len() > MAX_LETTERS {
        return Err(ArtError::TooManyLetters(letters.len()));
    }
    let mut seen = BTreeSet::new();
    let glyphs = letters
        .iter()
        .filter(|l| seen.insert(l.0))
        .map(|l| KeptGlyph {
            glyph: l.0,
            text: texts.get(&l.0).cloned().unwrap_or_default(),
            advance: rounded(advances.get(&l.0).copied().unwrap_or(0.0)),
            path: write_path(&contours[&l.0]),
        })
        .collect();
    Ok(Laid {
        kept: KeptText {
            font: FontRef {
                family: font.info().family.clone(),
                style: font.info().style.clone(),
                hash: font.hash().to_owned(),
            },
            single_line,
            size,
            align: s.align,
            glyphs,
            letters,
        },
        messages,
    })
}

/// [`layout`] and then [`KeptText::curves`].
pub fn text_curves(
    font: &Font,
    settings: &Settings,
    options: &CurveOptions<'_>,
) -> Result<TextCurves, ArtError> {
    let laid = layout(font, settings)?;
    let mut out = laid.kept.curves(options)?;
    out.messages.splice(0..0, laid.messages);
    Ok(out)
}
