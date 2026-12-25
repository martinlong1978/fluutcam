// SPDX-License-Identifier: MIT OR Apache-2.0

//! The kept form of a text (D19 §3.5).

use crate::fit::fit_contour;
use crate::layout::MAX_SIZE;
use crate::outline::{fill, region_box, unite};
use crate::path::{Contour, bounds, parse_path, place};
use crate::{
    Align, Along, ArtError, MAX_LETTER_POINTS, MAX_LETTERS, MIN_TOLERANCE, Message, along,
};
use fluut_cam::path2::Path2;
use fluut_cam::{Loop2, Region2};
use fluut_geom::{Point2, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Which font the letters were made with. The file itself is never kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontRef {
    pub family: String,
    pub style: String,
    pub hash: String,
}

/// One outline, kept once however often it is used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptGlyph {
    /// Number in the font.
    pub glyph: u32,
    /// The characters it stands for where it was first used.
    pub text: String,
    /// Width, in parts of the capital height.
    pub advance: f64,
    /// Outline or strokes, in parts of the capital height.
    pub path: String,
}

/// Glyph number, line, and the position of its origin in parts of the capital
/// height.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KeptLetter(pub u32, pub u32, pub f64, pub f64);

/// Everything that is needed to make the curves of a text without its font.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptText {
    pub font: FontRef,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single_line: bool,
    /// Height of a capital letter (mm), after fitting.
    pub size: f64,
    pub align: Align,
    #[serde(rename = "glyph", default, skip_serializing_if = "Vec::is_empty")]
    pub glyphs: Vec<KeptGlyph>,
    /// Line by line, each in reading order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub letters: Vec<KeptLetter>,
}

/// One curve of a text.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtCurve {
    pub path: Path2,
    pub line: u32,
    /// Number of the letter in its line, in reading order, spaces left out.
    /// United letters have the number of the first of them.
    pub letter: u32,
    pub contour: u32,
    /// A stroke of a single-line font. It is never a border of an area.
    pub single_line: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextCurves {
    pub curves: Vec<ArtCurve>,
    pub messages: Vec<Message>,
}

/// How curves are made from a kept text.
#[derive(Debug, Clone, Copy)]
pub struct CurveOptions<'a> {
    /// Largest distance of the lines and arcs from the curves of the font (mm).
    pub tolerance: f64,
    pub along: Option<&'a Along>,
}

/// The most points of all letters of a text together.
pub(crate) const MAX_TEXT_POINTS: usize = 4_000_000;
/// The largest position or width, in capital heights.
pub(crate) const MAX_POSITION: f64 = 1e7;
/// The largest coordinate in an outline, in capital heights.
pub(crate) const MAX_OUTLINE: f64 = 1e4;

/// A glyph fitted at the size of the text, at its own origin.
enum Shape {
    /// Outlines, united.
    Area(Region2),
    Strokes(Vec<Path2>),
}

/// A letter at its place.
struct Letter<'a> {
    glyph: usize,
    line: u32,
    number: u32,
    text: &'a str,
}

impl KeptText {
    /// The curves of the text, from the kept form alone.
    pub fn curves(&self, options: &CurveOptions<'_>) -> Result<TextCurves, ArtError> {
        let tolerance = options.tolerance;
        if !(tolerance.is_finite() && tolerance >= MIN_TOLERANCE) {
            return Err(ArtError::BadValue("tolerance"));
        }
        let outlines = self.read()?;

        let index: BTreeMap<u32, usize> = self
            .glyphs
            .iter()
            .enumerate()
            .map(|(i, g)| (g.glyph, i))
            .collect();
        let mut number = (u32::MAX, 0u32);
        let mut letters = Vec::with_capacity(self.letters.len());
        for l in &self.letters {
            let glyph = *index
                .get(&l.0)
                .ok_or(ArtError::BadKept("a letter has no glyph"))?;
            number = if number.0 == l.1 {
                (l.1, number.1 + 1)
            } else {
                (l.1, 0)
            };
            letters.push(Letter {
                glyph,
                line: l.1,
                number: number.1,
                text: &self.glyphs[glyph].text,
            });
        }

        let mut messages = Vec::new();
        let size = self.size;
        // Where each letter stands: its x axis and its origin.
        let placements: Vec<(Vec2, Point2)> = match options.along {
            None => self
                .letters
                .iter()
                .map(|l| (Vec2::new(1.0, 0.0), Point2::new(l.2 * size, l.3 * size)))
                .collect(),
            Some(along) => {
                let items: Vec<along::Item> = self
                    .letters
                    .iter()
                    .zip(&letters)
                    .map(|(k, l)| along::Item {
                        line: k.1,
                        x: k.2 * size,
                        y: k.3 * size,
                        advance: self.glyphs[l.glyph].advance * size,
                        ink: bounds(&outlines[l.glyph]).map_or([0.0; 4], |b| b.map(|v| v * size)),
                    })
                    .collect();
                along::place(along, self.align, &items, &mut messages)?
            }
        };

        let mut shapes: Vec<Option<Shape>> = Vec::new();
        shapes.resize_with(self.glyphs.len(), || None);
        let mut curves = Vec::new();
        let mut areas = Vec::with_capacity(letters.len());
        let mut points = 0;
        for (l, &(u, at)) in letters.iter().zip(&placements) {
            if shapes[l.glyph].is_none() {
                shapes[l.glyph] = Some(self.shape(l, &outlines[l.glyph], tolerance)?);
            }
            let moved = |p: Point2| place(p, u, at);
            match shapes[l.glyph].as_ref() {
                Some(Shape::Area(region)) => {
                    let mut region = region.clone();
                    for v in region.loops.iter_mut().flat_map(|l| &mut l.verts) {
                        v.p = moved(v.p);
                    }
                    points += region.loops.iter().map(|l| l.verts.len()).sum::<usize>();
                    areas.push(region);
                }
                Some(Shape::Strokes(strokes)) => {
                    for (contour, stroke) in strokes.iter().enumerate() {
                        let mut path = stroke.clone();
                        for s in &mut path.segs {
                            (s.a, s.b) = (moved(s.a), moved(s.b));
                        }
                        points += path.segs.len();
                        curves.push(ArtCurve {
                            path,
                            line: l.line,
                            letter: l.number,
                            contour: contour as u32,
                            single_line: true,
                        });
                    }
                }
                None => {}
            }
            if points > MAX_TEXT_POINTS {
                return Err(ArtError::TooComplex);
            }
        }
        if !self.single_line {
            let united = unite(areas).map_err(|(i, failure)| {
                let l = &letters[i];
                ArtError::Union {
                    line: l.line,
                    letter: l.number,
                    text: l.text.to_owned(),
                    failure,
                }
            })?;
            for (first, region) in united {
                let l = &letters[first];
                // In an order that does not depend on the booleans.
                let mut loops: Vec<([f64; 4], Loop2)> = region
                    .loops
                    .into_iter()
                    .map(|l| {
                        let r = Region2 { loops: vec![l] };
                        let b = region_box(&r);
                        (b, r.loops.into_iter().next().unwrap_or_default())
                    })
                    .collect();
                loops.sort_by(|a, b| {
                    a.0.iter()
                        .zip(&b.0)
                        .map(|(a, b)| a.total_cmp(b))
                        .find(|o| o.is_ne())
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                curves.extend(loops.iter().enumerate().map(|(contour, (_, lp))| ArtCurve {
                    path: Path2::from_loop(lp),
                    line: l.line,
                    letter: l.number,
                    contour: contour as u32,
                    single_line: false,
                }));
            }
        }
        curves.sort_by_key(|c| (c.line, c.letter, c.contour));
        Ok(TextCurves { curves, messages })
    }

    /// The outlines of the glyphs, after a check of the whole kept form: it
    /// comes from a project file.
    fn read(&self) -> Result<Vec<Vec<Contour>>, ArtError> {
        let finite = |v: f64| v.is_finite() && v.abs() <= MAX_POSITION;
        if !(self.size.is_finite() && self.size > 0.0 && self.size <= MAX_SIZE) {
            return Err(ArtError::BadKept("the size"));
        }
        if self.letters.len() > MAX_LETTERS || self.glyphs.len() > MAX_LETTERS {
            return Err(ArtError::BadKept("too many letters"));
        }
        if !self.letters.iter().all(|l| finite(l.2) && finite(l.3)) {
            return Err(ArtError::BadKept("a position"));
        }
        let mut numbers = BTreeSet::new();
        let mut points = 0;
        self.glyphs
            .iter()
            .map(|g| {
                if !numbers.insert(g.glyph) {
                    return Err(ArtError::BadKept("a glyph is there twice"));
                }
                if !finite(g.advance) {
                    return Err(ArtError::BadKept("a width"));
                }
                let c = parse_path(&g.path, MAX_LETTER_POINTS)
                    .map_err(|_| ArtError::BadKept("an outline"))?;
                if bounds(&c).is_some_and(|b| b.iter().any(|v| v.abs() > MAX_OUTLINE)) {
                    return Err(ArtError::BadKept("an outline is too large"));
                }
                points += c.iter().map(Contour::points).sum::<usize>();
                if points > MAX_TEXT_POINTS {
                    return Err(ArtError::TooComplex);
                }
                Ok(c)
            })
            .collect()
    }

    fn shape(
        &self,
        letter: &Letter<'_>,
        outline: &[Contour],
        tolerance: f64,
    ) -> Result<Shape, ArtError> {
        let size = self.size;
        let scaled = |p: Point2| Point2::new(p.x() * size, p.y() * size);
        let mut left = MAX_LETTER_POINTS;
        let mut fitted = Vec::with_capacity(outline.len());
        for c in outline {
            let segs = fit_contour(&c.map(scaled), tolerance, left).ok_or_else(|| {
                ArtError::LetterTooComplex {
                    line: letter.line,
                    letter: letter.number,
                    text: letter.text.to_owned(),
                }
            })?;
            left -= segs.len();
            fitted.push(segs);
        }
        if self.single_line {
            return Ok(Shape::Strokes(
                fitted
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .map(Path2::open)
                    .collect(),
            ));
        }
        fill(fitted)
            .map(Shape::Area)
            .map_err(|failure| ArtError::Union {
                line: letter.line,
                letter: letter.number,
                text: letter.text.to_owned(),
                failure,
            })
    }
}
