// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fonts from bytes: TrueType and OpenType (also collections), read with
//! `skrifa`, and the single-line fonts of [`crate::linefont`].
//!
//! A variable font is read at its default instance.

use crate::linefont::{LineFont, LineFontError};
use crate::path::{Cmd, Contour, bounds};
use crate::{MAX_FONT_BYTES, MAX_LETTER_POINTS};
use fluut_cam::region::catch_quiet;
use fluut_geom::Point2;
use sha2::{Digest, Sha256};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::tables::glyf::Glyph;
use skrifa::raw::{FileRef, TableProvider};
use skrifa::string::StringId;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::fmt::Write as _;
use std::sync::Arc;

/// Why a font cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FontError {
    #[error("the font file is {0} bytes; the limit is {max}", max = crate::MAX_FONT_BYTES)]
    TooLarge(u64),
    #[error("not a TrueType or OpenType font")]
    NotAFont,
    #[error("the font is damaged ({0})")]
    Broken(String),
    #[error("the font has no outlines")]
    NoOutlines,
    #[error("the font has no name")]
    NoName,
    #[error("the file has no font number {0}")]
    NoFace(u32),
    #[error("a letter has more than {} points", crate::MAX_LETTER_POINTS)]
    GlyphTooComplex,
    #[error(transparent)]
    Line(#[from] LineFontError),
    #[error("the file cannot be read: {0}")]
    Io(String),
}

impl FontError {
    pub fn code(&self) -> &'static str {
        match self {
            FontError::TooLarge(_) => "art.font.too_large",
            FontError::NotAFont => "art.font.unknown_format",
            FontError::Broken(_) => "art.font.broken",
            FontError::NoOutlines => "art.font.no_outlines",
            FontError::NoName => "art.font.no_name",
            FontError::NoFace(_) => "art.font.no_face",
            FontError::GlyphTooComplex => "art.font.glyph_complex",
            FontError::Line(_) => "art.font.line_file",
            FontError::Io(_) => "art.font.io",
        }
    }
}

/// What a font calls itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceInfo {
    /// Number of the face in the file (collections have several).
    pub index: u32,
    pub family: String,
    pub style: String,
    pub bold: bool,
    pub italic: bool,
    /// Strokes, not outlines: its text gives open curves.
    pub single_line: bool,
}

/// A font that text can be laid out with.
#[derive(Debug, Clone)]
pub struct Font {
    info: FaceInfo,
    hash: String,
    kind: Kind,
}

#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Outline(Arc<Outline>),
    Line(Arc<LineFont>),
}

/// A TrueType or OpenType face. Lengths in font units.
#[derive(Debug)]
pub(crate) struct Outline {
    data: Vec<u8>,
    index: u32,
    pub(crate) cap_height: f64,
    pub(crate) line_height: f64,
}

/// Runs a parser of a font. The parsers are written not to panic; if one does
/// all the same, the font is damaged and the program goes on.
pub(crate) fn guarded<T>(f: impl FnOnce() -> Result<T, FontError>) -> Result<T, FontError> {
    catch_quiet(f).unwrap_or_else(|_| Err(FontError::Broken("the reader stopped".into())))
}

fn broken(e: impl std::fmt::Display) -> FontError {
    FontError::Broken(e.to_string())
}

fn is_outline_file(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0, 1, 0, 0] | b"OTTO" | b"ttcf" | b"true")
    )
}

fn check_size(bytes: &[u8]) -> Result<(), FontError> {
    if bytes.len() > MAX_FONT_BYTES {
        return Err(FontError::TooLarge(bytes.len() as u64));
    }
    Ok(())
}

fn face_count(bytes: &[u8]) -> Result<u32, FontError> {
    if !is_outline_file(bytes) {
        return Err(FontError::NotAFont);
    }
    Ok(match FileRef::new(bytes).map_err(broken)? {
        FileRef::Font(_) => 1,
        FileRef::Collection(c) => c.len(),
    })
}

fn face(bytes: &[u8], index: u32) -> Result<(FontRef<'_>, FaceInfo), FontError> {
    let font = FontRef::from_index(bytes, index).map_err(broken)?;
    font.head().map_err(broken)?;
    font.maxp().map_err(broken)?;
    font.hmtx().map_err(broken)?;
    font.cmap().map_err(broken)?;
    if font.outline_glyphs().format().is_none() {
        return Err(FontError::NoOutlines);
    }
    let name = |ids: [StringId; 2]| {
        ids.into_iter().find_map(|id| {
            let s: String = font
                .localized_strings(id)
                .english_or_first()?
                .chars()
                .filter(|c| !c.is_control())
                .take(200)
                .collect();
            (!s.trim().is_empty()).then(|| s.trim().to_owned())
        })
    };
    let family = name([StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME])
        .ok_or(FontError::NoName)?;
    let style = name([
        StringId::TYPOGRAPHIC_SUBFAMILY_NAME,
        StringId::SUBFAMILY_NAME,
    ])
    .unwrap_or_else(|| "Regular".into());
    let a = font.attributes();
    let info = FaceInfo {
        index,
        family,
        style,
        bold: a.weight.value() >= 600.0,
        italic: a.style != skrifa::attribute::Style::Normal,
        single_line: false,
    };
    Ok((font, info))
}

/// The faces of a file. Faces that cannot be read are left out; the error of
/// the first is returned when there is no other.
pub fn faces(bytes: &[u8]) -> Result<Vec<FaceInfo>, FontError> {
    check_size(bytes)?;
    if !is_outline_file(bytes) {
        return Ok(vec![Font::from_bytes(bytes.to_vec(), 0)?.info]);
    }
    guarded(|| {
        // A collection cannot say that it has more faces than could be in it.
        let n = face_count(bytes)?.min(1000);
        let mut out = Vec::new();
        let mut first = None;
        for i in 0..n {
            match face(bytes, i) {
                Ok((_, info)) => out.push(info),
                Err(e) => first = first.or(Some(e)),
            }
        }
        match first {
            Some(e) if out.is_empty() => Err(e),
            _ if out.is_empty() => Err(FontError::NotAFont),
            _ => Ok(out),
        }
    })
}

/// `sha256:` and the hash in hex.
pub fn file_hash(bytes: &[u8]) -> String {
    let mut s = String::from("sha256:");
    for b in Sha256::digest(bytes) {
        let _ = write!(s, "{b:02x}");
    }
    s
}

impl Font {
    /// Reads face `index` of a font file: TrueType, OpenType, a collection or
    /// a single-line font.
    pub fn from_bytes(bytes: Vec<u8>, index: u32) -> Result<Font, FontError> {
        check_size(&bytes)?;
        if !is_outline_file(&bytes) {
            if !crate::linefont::looks_like(&bytes) {
                return Err(FontError::NotAFont);
            }
            if index != 0 {
                return Err(FontError::NoFace(index));
            }
            let line = crate::linefont::parse(&bytes)?;
            // Line ends do not change the font.
            let unix: Vec<u8> = bytes.iter().copied().filter(|&b| b != b'\r').collect();
            return Ok(Font::from_line(line, file_hash(&unix)));
        }
        guarded(|| {
            if index >= face_count(&bytes)? {
                return Err(FontError::NoFace(index));
            }
            let (font, info) = face(&bytes, index)?;
            let m = font.metrics(Size::unscaled(), LocationRef::default());
            let upem = f64::from(m.units_per_em);
            if upem <= 0.0 {
                return Err(broken("no units per em"));
            }
            let cap_height = cap_height(&font, m.cap_height.map(f64::from), upem);
            let line = f64::from(m.ascent) - f64::from(m.descent) + f64::from(m.leading);
            let line_height = if line > 0.0 && line < 10.0 * upem {
                line
            } else {
                1.2 * upem
            };
            let hash = file_hash(&bytes);
            Ok(Font {
                info,
                hash,
                kind: Kind::Outline(Arc::new(Outline {
                    data: bytes,
                    index,
                    cap_height,
                    line_height,
                })),
            })
        })
    }

    fn from_line(line: LineFont, hash: String) -> Font {
        Font {
            info: FaceInfo {
                index: 0,
                family: line.family.clone(),
                style: line.style.clone(),
                bold: false,
                italic: false,
                single_line: true,
            },
            hash,
            kind: Kind::Line(Arc::new(line)),
        }
    }

    /// The single-line font that FluutCAM brings.
    pub fn builtin_line() -> Font {
        let text = crate::linefont::BUILTIN_FONT.1.replace('\r', "");
        let line = crate::linefont::parse(text.as_bytes()).expect("the built-in font reads");
        Font::from_line(line, file_hash(text.as_bytes()))
    }

    pub fn info(&self) -> &FaceInfo {
        &self.info
    }

    /// `sha256:` and the hash of the file.
    pub fn hash(&self) -> &str {
        &self.hash
    }

    pub(crate) fn kind(&self) -> &Kind {
        &self.kind
    }

    /// Height of a capital letter in font units: what `size` of a text means.
    ///
    /// It is the capital height that the font states (`sCapHeight` of its
    /// `OS/2` table) when that lies between 0.2 and 1.5 of the em. Else it is
    /// the top of the outline of the first of H, I, E, T, X that the font
    /// has, and else 0.7 of the em.
    pub fn cap_height(&self) -> f64 {
        match &self.kind {
            Kind::Outline(o) => o.cap_height,
            Kind::Line(l) => l.cap,
        }
    }
}

fn cap_height(font: &FontRef<'_>, stated: Option<f64>, upem: f64) -> f64 {
    if let Some(c) = stated.filter(|&c| c >= 0.2 * upem && c <= 1.5 * upem) {
        return c;
    }
    let charmap = font.charmap();
    ['H', 'I', 'E', 'T', 'X']
        .into_iter()
        .find_map(|c| {
            let outline = draw(font, charmap.map(c)?.to_u32()).ok()?;
            let top = bounds(&outline)?[3];
            (top >= 0.2 * upem && top <= 1.5 * upem).then_some(top)
        })
        .unwrap_or(0.7 * upem)
}

impl Outline {
    pub(crate) fn font(&self) -> Result<FontRef<'_>, FontError> {
        FontRef::from_index(&self.data, self.index).map_err(broken)
    }
}

/// Points of a `glyf` glyph with all its parts. A composite of composites
/// can name more points than there is memory for, so they are counted before
/// the glyph is loaded.
fn count_points(
    font: &FontRef<'_>,
    glyph: u32,
    depth: usize,
    known: &mut std::collections::BTreeMap<u32, usize>,
) -> Result<usize, FontError> {
    if let Some(&n) = known.get(&glyph) {
        return Ok(n);
    }
    let (Ok(loca), Ok(glyf)) = (font.loca(None), font.glyf()) else {
        // Not a `glyf` font: the outline is there for skrifa to read.
        return Ok(1);
    };
    let n = match loca.get_glyf(GlyphId::new(glyph), &glyf).map_err(broken)? {
        None => 0,
        // `read-fonts` 0.41 indexes past the end when such a glyph has data
        // after its contours (found by the fuzz target), so it is not loaded.
        Some(Glyph::Simple(s)) if s.num_points() == 0 => {
            if depth > 0 {
                return Err(broken("a part of a letter has no points"));
            }
            0
        }
        Some(Glyph::Simple(s)) => s.num_points(),
        Some(Glyph::Composite(c)) => {
            if depth >= 16 {
                return Err(FontError::GlyphTooComplex);
            }
            let mut sum = 0usize;
            // Each part counts as a point, so that empty parts are bounded too.
            for part in c.components() {
                let id = part.glyph.to_u32();
                sum += 1 + count_points(font, id, depth + 1, known)?;
                if sum > MAX_LETTER_POINTS {
                    return Err(FontError::GlyphTooComplex);
                }
            }
            sum
        }
    };
    if n > MAX_LETTER_POINTS {
        return Err(FontError::GlyphTooComplex);
    }
    known.insert(glyph, n);
    Ok(n)
}

#[derive(Default)]
struct Pen {
    contours: Vec<Contour>,
    points: usize,
}

impl Pen {
    fn push(&mut self, cmd: Cmd) {
        self.points += cmd.points();
        if self.points <= MAX_LETTER_POINTS
            && let Some(c) = self.contours.last_mut()
        {
            c.cmds.push(cmd);
        }
    }
}

fn point(x: f32, y: f32) -> Point2 {
    Point2::new(f64::from(x), f64::from(y))
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.points += 1;
        if self.points <= MAX_LETTER_POINTS {
            let mut c = Contour::new(point(x, y));
            c.closed = true;
            self.contours.push(c);
        }
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.push(Cmd::Line(point(x, y)));
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.push(Cmd::Quad(point(cx0, cy0), point(x, y)));
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.push(Cmd::Cubic(point(cx0, cy0), point(cx1, cy1), point(x, y)));
    }
    fn close(&mut self) {}
}

/// The outline of a glyph in font units.
pub(crate) fn draw(font: &FontRef<'_>, glyph: u32) -> Result<Vec<Contour>, FontError> {
    if count_points(font, glyph, 0, &mut Default::default())? == 0 {
        return Ok(Vec::new());
    }
    let Some(outline) = font.outline_glyphs().get(GlyphId::new(glyph)) else {
        return Ok(Vec::new());
    };
    let mut pen = Pen::default();
    let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
    outline.draw(settings, &mut pen).map_err(broken)?;
    if pen.points > MAX_LETTER_POINTS {
        return Err(FontError::GlyphTooComplex);
    }
    Ok(pen.contours)
}
