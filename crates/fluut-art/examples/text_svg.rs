// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes a text as an SVG picture into the target folder, so that a person
//! can look at the letters.
//!
//! ```text
//! cargo run -p fluut-art --example text_svg [-- <font file> [<text>]]
//! ```
//!
//! Without arguments, or with `line` as the font, it shows the single-line
//! font of FluutCAM with all its signs.

use fluut_art::{ArtCurve, CurveOptions, Font, Settings, system, text_curves};
use std::fmt::Write as _;
use std::path::PathBuf;

const ALPHABET: &str = "ABCDEFGHIJKLM\nNOPQRSTUVWXYZ\nabcdefghijklm\nnopqrstuvwxyz\n\
0123456789 ¹²³¼½¾\n!\"#$%&'()*+,-./:;\n<=>?@[\\]^_`{|}~\n¡¿«»‹›‘’‚“”„–—…\n\
•·°±×÷€£¥¢§¶©®™µ\nªº¬¦¤¨´¸¯ÆæŒœØøß\nÀÁÂÃÄÅÇÈÉÊËÌÍÎÏ\nÐÑÒÓÔÕÖÙÚÛÜÝŸŠŽÞ\n\
àáâãäåçèéêëìíîï\nðñòóôõöùúûüýÿšžþı\nTake a box, 12 × 8.";

fn svg(curves: &[ArtCurve]) -> String {
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for s in curves.iter().flat_map(|c| &c.path.segs) {
        for i in 0..=8 {
            let p = s.point_at(f64::from(i) / 8.0);
            b = (
                b.0.min(p.x()),
                b.1.min(p.y()),
                b.2.max(p.x()),
                b.3.max(p.y()),
            );
        }
    }
    let (w, h) = (b.2 - b.0 + 10.0, b.3 - b.1 + 10.0);
    // Y points up in a drawing and down in SVG.
    let at = |p: fluut_geom::Point2| (p.x() - b.0 + 5.0, b.3 - p.y() + 5.0);
    let mut d = String::new();
    for c in curves {
        let (x, y) = at(c.path.start());
        let _ = write!(d, "M{x:.3} {y:.3}");
        for s in &c.path.segs {
            let (x, y) = at(s.b);
            match s.arc() {
                None => {
                    let _ = write!(d, "L{x:.3} {y:.3}");
                }
                Some(g) => {
                    let large = i32::from(g.sweep.abs() > std::f64::consts::PI);
                    let sweep = i32::from(g.sweep < 0.0);
                    let r = g.radius;
                    let _ = write!(d, "A{r:.3} {r:.3} 0 {large} {sweep} {x:.3} {y:.3}");
                }
            }
        }
        if c.path.closed {
            d.push('Z');
        }
    }
    let line = curves.first().is_some_and(|c| c.single_line);
    let (fill, stroke) = if line {
        ("none", 0.6)
    } else {
        ("#d8c8a8", 0.15)
    };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" \
         viewBox=\"0 0 {w:.3} {h:.3}\">\n<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n\
         <path d=\"{d}\" fill=\"{fill}\" fill-rule=\"evenodd\" stroke=\"black\" \
         stroke-width=\"{stroke}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n</svg>\n",
        (w * 4.0).ceil(),
        (h * 4.0).ceil(),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let font = match args.next() {
        None => Font::builtin_line(),
        Some(a) if a == "line" => Font::builtin_line(),
        Some(path) => system::load(path.as_ref(), 0)?,
    };
    let settings = Settings {
        text: args.next().unwrap_or_else(|| ALPHABET.into()),
        size: 10.0,
        letter_spacing: if font.info().single_line { 1.0 } else { 0.0 },
        ..Settings::default()
    };
    let out = text_curves(
        &font,
        &settings,
        &CurveOptions {
            tolerance: 0.005,
            along: None,
        },
    )?;
    for m in &out.messages {
        eprintln!("{}: {m:?}", m.code());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&target)?;
    let file = target.join("text.svg");
    std::fs::write(&file, svg(&out.curves))?;
    println!("{}", file.display());
    Ok(())
}
