// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small fonts built from bytes, and the fonts that the repository already
//! carries for the window (OFL-1.1 and Bitstream Vera).

#![allow(dead_code)]

use fluut_art::{ArtCurve, CurveOptions, Font, Settings};

pub const NOTO: &[u8] = include_bytes!("../../../fluut-app/assets/fonts/NotoSans-Regular.ttf");
pub const HACK: &[u8] = include_bytes!("../../../fluut-app/assets/fonts/Hack-Regular.ttf");

pub fn noto() -> Font {
    Font::from_bytes(NOTO.to_vec(), 0).unwrap()
}

/// A point of a `glyf` contour: x, y, on the curve.
pub type Pt = (i16, i16, bool);

/// A rectangle, clockwise: the direction of an outer contour in TrueType.
pub fn cw(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<Pt> {
    vec![
        (x0, y0, true),
        (x0, y1, true),
        (x1, y1, true),
        (x1, y0, true),
    ]
}

/// The same, counter-clockwise: a hole.
pub fn ccw(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<Pt> {
    let mut v = cw(x0, y0, x1, y1);
    v.reverse();
    v
}

#[derive(Clone, Default)]
pub struct Glyph {
    pub ch: Option<char>,
    pub advance: u16,
    pub contours: Vec<Vec<Pt>>,
    /// Composite: glyph number, dx, dy.
    pub parts: Vec<(u16, i16, i16)>,
    /// The `glyf` data as it stands, for what cannot be built otherwise.
    pub raw: Vec<u8>,
}

pub fn glyph(ch: char, advance: u16, contours: Vec<Vec<Pt>>) -> Glyph {
    Glyph {
        ch: Some(ch),
        advance,
        contours,
        parts: Vec::new(),
        raw: Vec::new(),
    }
}

#[derive(Clone)]
pub struct Spec {
    pub family: String,
    pub style: String,
    pub cap_height: Option<i16>,
    pub bold: bool,
    pub italic: bool,
    /// Glyph 0 (the sign for "no glyph") comes first.
    pub glyphs: Vec<Glyph>,
    pub kern: Vec<(u16, u16, i16)>,
}

impl Spec {
    /// Units per em 1000, capital height 700, an empty glyph 0.
    pub fn new(glyphs: Vec<Glyph>) -> Spec {
        let mut all = vec![Glyph {
            advance: 500,
            ..Glyph::default()
        }];
        all.extend(glyphs);
        Spec {
            family: "Test Sans".into(),
            style: "Regular".into(),
            cap_height: Some(700),
            bold: false,
            italic: false,
            glyphs: all,
            kern: Vec::new(),
        }
    }

    pub fn font(&self) -> Font {
        Font::from_bytes(self.build(), 0).unwrap()
    }

    pub fn build(&self) -> Vec<u8> {
        sfnt(0x0001_0000, self.tables(), 0)
    }

    fn common(&self) -> Vec<([u8; 4], Vec<u8>)> {
        let n = self.glyphs.len() as u16;
        let mut head = Vec::new();
        u32s(&mut head, &[0x0001_0000, 0, 0, 0x5F0F_3CF5]);
        u16s(&mut head, &[0, 1000]);
        head.extend([0; 16]);
        u16s(&mut head, &[0, 0, 1000, 1000]);
        let mac = u16::from(self.bold) | (u16::from(self.italic) << 1);
        u16s(&mut head, &[mac, 8, 2, 1, 0]);

        let mut hhea = Vec::new();
        u32s(&mut hhea, &[0x0001_0000]);
        u16s(&mut hhea, &[800, (-200i16) as u16, 200]);
        u16s(&mut hhea, &[1000, 0, 0, 1000, 1, 0, 0, 0, 0, 0, 0, 0, n]);

        let mut hmtx = Vec::new();
        for g in &self.glyphs {
            u16s(&mut hmtx, &[g.advance, bbox(g)[0] as u16]);
        }

        let mapped: Vec<(u16, u16)> = {
            let mut v: Vec<(u16, u16)> = self
                .glyphs
                .iter()
                .enumerate()
                .filter_map(|(i, g)| Some((g.ch? as u32 as u16, i as u16)))
                .collect();
            v.sort_unstable();
            v.push((0xFFFF, 0));
            v
        };
        let segs = mapped.len() as u16;
        let mut sub = Vec::new();
        u16s(&mut sub, &[4, 16 + segs * 8, 0, segs * 2, 0, 0, 0]);
        for &(c, _) in &mapped {
            u16s(&mut sub, &[c]);
        }
        u16s(&mut sub, &[0]);
        for &(c, _) in &mapped {
            u16s(&mut sub, &[c]);
        }
        for &(c, g) in &mapped {
            u16s(&mut sub, &[g.wrapping_sub(c)]);
        }
        for _ in &mapped {
            u16s(&mut sub, &[0]);
        }
        let mut cmap = Vec::new();
        u16s(&mut cmap, &[0, 1, 3, 1]);
        u32s(&mut cmap, &[12]);
        cmap.extend(sub);

        let strings = [(1u16, &self.family), (2, &self.style)];
        let mut name = Vec::new();
        u16s(&mut name, &[0, 2, 6 + 2 * 12]);
        let mut data = Vec::new();
        for (id, s) in strings {
            let bytes: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
            u16s(
                &mut name,
                &[3, 1, 0x409, id, bytes.len() as u16, data.len() as u16],
            );
            data.extend(bytes);
        }
        name.extend(data);

        let mut os2 = vec![0u8; if self.cap_height.is_some() { 96 } else { 86 }];
        let put =
            |t: &mut Vec<u8>, at: usize, v: u16| t[at..at + 2].copy_from_slice(&v.to_be_bytes());
        put(&mut os2, 0, if self.cap_height.is_some() { 4 } else { 1 });
        put(&mut os2, 4, if self.bold { 700 } else { 400 });
        put(&mut os2, 6, 5);
        let sel = u16::from(self.italic) | (u16::from(self.bold) << 5);
        put(&mut os2, 62, if sel == 0 { 1 << 6 } else { sel });
        if let Some(cap) = self.cap_height {
            put(&mut os2, 88, cap as u16);
        }

        let mut tables = vec![
            (*b"OS/2", os2),
            (*b"cmap", cmap),
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"hmtx", hmtx),
            (*b"name", name),
        ];
        if !self.kern.is_empty() {
            let mut pairs = self.kern.clone();
            pairs.sort_unstable();
            let n = pairs.len() as u16;
            let mut kern = Vec::new();
            u16s(&mut kern, &[0, 1, 0, 14 + 6 * n, 1, n, 6, 0, 0]);
            for (a, b, v) in pairs {
                u16s(&mut kern, &[a, b, v as u16]);
            }
            tables.push((*b"kern", kern));
        }
        tables
    }

    fn tables(&self) -> Vec<([u8; 4], Vec<u8>)> {
        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        for g in &self.glyphs {
            u32s(&mut loca, &[glyf.len() as u32]);
            if !g.raw.is_empty() {
                glyf.extend(&g.raw);
            } else if !g.parts.is_empty() {
                u16s(&mut glyf, &[0xFFFF, 0, 0, 1000, 1000]);
                for (i, &(part, dx, dy)) in g.parts.iter().enumerate() {
                    let more = if i + 1 < g.parts.len() { 0x20 } else { 0 };
                    u16s(&mut glyf, &[3 | more, part, dx as u16, dy as u16]);
                }
            } else if !g.contours.is_empty() {
                let b = bbox(g);
                u16s(&mut glyf, &[g.contours.len() as u16]);
                u16s(&mut glyf, &b.map(|v| v as u16));
                let mut end = 0u16;
                for c in &g.contours {
                    end += c.len() as u16;
                    u16s(&mut glyf, &[end - 1]);
                }
                u16s(&mut glyf, &[0]);
                let pts: Vec<Pt> = g.contours.concat();
                glyf.extend(pts.iter().map(|p| u8::from(p.2)));
                for axis in [0, 1] {
                    let mut last = 0i16;
                    for p in &pts {
                        let v = if axis == 0 { p.0 } else { p.1 };
                        u16s(&mut glyf, &[v.wrapping_sub(last) as u16]);
                        last = v;
                    }
                }
            }
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
        }
        u32s(&mut loca, &[glyf.len() as u32]);
        let mut maxp = vec![0u8; 32];
        maxp[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&(self.glyphs.len() as u16).to_be_bytes());
        let mut t = self.common();
        t.extend([(*b"glyf", glyf), (*b"loca", loca), (*b"maxp", maxp)]);
        t
    }

    /// An OpenType font with CFF outlines: every glyph but 0 has the
    /// `charstring` given for it (Type 2).
    pub fn build_cff(&self, charstrings: &[Vec<u8>]) -> Vec<u8> {
        let mut all = vec![vec![14u8]];
        all.extend(charstrings.iter().cloned());
        assert_eq!(all.len(), self.glyphs.len());
        let mut cff = vec![1, 0, 4, 4];
        cff.extend(index(&[b"T".to_vec()]));
        let dict = |at: u32| {
            let mut d = vec![29];
            d.extend(at.to_be_bytes());
            d.push(17);
            d
        };
        // Top DICT, String and Global Subr INDEX have a fixed length.
        let at = cff.len() + index(&[dict(0)]).len() + 4;
        cff.extend(index(&[dict(at as u32)]));
        cff.extend([0, 0, 0, 0]);
        cff.extend(index(&all));
        let mut maxp = Vec::new();
        u32s(&mut maxp, &[0x0000_5000]);
        u16s(&mut maxp, &[self.glyphs.len() as u16]);
        let mut t = self.common();
        t.extend([(*b"CFF ", cff), (*b"maxp", maxp)]);
        sfnt(u32::from_be_bytes(*b"OTTO"), t, 0)
    }
}

/// A Type 2 charstring from numbers and operators.
pub fn charstring(ops: &[(&[i16], u8)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (args, op) in ops {
        for a in *args {
            out.push(28);
            out.extend(a.to_be_bytes());
        }
        out.push(*op);
    }
    out
}

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = (items.len() as u16).to_be_bytes().to_vec();
    out.push(4);
    let mut at = 1u32;
    out.extend(at.to_be_bytes());
    for i in items {
        at += i.len() as u32;
        out.extend(at.to_be_bytes());
    }
    out.extend(items.concat());
    out
}

/// A collection of the given fonts.
pub fn collection(specs: &[Spec]) -> Vec<u8> {
    let head = 12 + 4 * specs.len();
    let mut offsets = Vec::new();
    let mut body = Vec::new();
    for s in specs {
        let at = head + body.len();
        offsets.push(at as u32);
        body.extend(sfnt(0x0001_0000, s.tables(), at));
    }
    let mut out = b"ttcf".to_vec();
    u32s(&mut out, &[0x0001_0000, specs.len() as u32]);
    u32s(&mut out, &offsets);
    out.extend(body);
    out
}

fn sfnt(version: u32, mut tables: Vec<([u8; 4], Vec<u8>)>, base: usize) -> Vec<u8> {
    tables.sort();
    let n = tables.len();
    let mut out = Vec::new();
    u32s(&mut out, &[version]);
    u16s(&mut out, &[n as u16, 0, 0, 0]);
    let mut at = base + 12 + 16 * n;
    for (tag, data) in &tables {
        out.extend(tag);
        u32s(&mut out, &[0, at as u32, data.len() as u32]);
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    out
}

fn bbox(g: &Glyph) -> [i16; 4] {
    let pts: Vec<Pt> = g.contours.concat();
    let min = |f: fn(&Pt) -> i16| pts.iter().map(f).min().unwrap_or(0);
    let max = |f: fn(&Pt) -> i16| pts.iter().map(f).max().unwrap_or(0);
    [min(|p| p.0), min(|p| p.1), max(|p| p.0), max(|p| p.1)]
}

fn u16s(out: &mut Vec<u8>, v: &[u16]) {
    for x in v {
        out.extend(x.to_be_bytes());
    }
}

fn u32s(out: &mut Vec<u8>, v: &[u32]) {
    for x in v {
        out.extend(x.to_be_bytes());
    }
}

/// Settings with a text and a size.
pub fn set(text: &str, size: f64) -> Settings {
    Settings {
        text: text.into(),
        size,
        ..Settings::default()
    }
}

pub const FINE: CurveOptions<'static> = CurveOptions {
    tolerance: 0.001,
    along: None,
};

pub fn curves(font: &Font, s: &Settings) -> Vec<ArtCurve> {
    fluut_art::text_curves(font, s, &FINE).unwrap().curves
}

/// `(min x, min y, max x, max y)` of the curves, from dense samples.
pub fn ink(c: &[ArtCurve]) -> (f64, f64, f64, f64) {
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for s in c.iter().flat_map(|c| &c.path.segs) {
        for i in 0..=64 {
            let p = s.point_at(f64::from(i) / 64.0);
            b = (
                b.0.min(p.x()),
                b.1.min(p.y()),
                b.2.max(p.x()),
                b.3.max(p.y()),
            );
        }
    }
    b
}

/// Numbers of outer loops and holes, and the filled area.
pub fn shape(c: &[ArtCurve]) -> (usize, usize, f64) {
    let areas: Vec<f64> = c
        .iter()
        .map(|c| {
            assert_closed(c);
            c.path.to_loop().area()
        })
        .collect();
    (
        areas.iter().filter(|a| **a > 0.0).count(),
        areas.iter().filter(|a| **a < 0.0).count(),
        areas.iter().sum(),
    )
}

pub fn assert_closed(c: &ArtCurve) {
    assert!(c.path.closed, "open curve");
    let n = c.path.segs.len();
    for i in 0..n {
        let (a, b) = (c.path.segs[i].b, c.path.segs[(i + 1) % n].a);
        assert!(a.distance(b) < 1e-9, "gap {} at {i} of {n}", a.distance(b));
    }
}
