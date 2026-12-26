// SPDX-License-Identifier: MIT OR Apache-2.0

//! The looks of curves ([`CurveLook`]) and colours, for both readers.

use fluut_topo::CurveLook;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Longest name kept in a look, in characters. Names repeat with every curve
/// and every copy of a block, so a long one in a small file would fill the
/// memory.
const MAX_NAME: usize = 200;

/// `s` as a name in a look: without the space round it, and not too long.
/// `None` when nothing is left.
pub(crate) fn name(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.chars().take(MAX_NAME).collect())
}

/// `inner` in the group `outer`, joined with `/`.
pub(crate) fn nested(outer: Option<&str>, inner: &str) -> Option<String> {
    match (outer, name(inner)) {
        (Some(o), Some(i)) => name(&format!("{o}/{i}")),
        (o, i) => i.or(o.map(str::to_owned)),
    }
}

type Key = ([Option<String>; 4], bool, bool, Option<u64>);

/// The looks so far: equal ones are one.
#[derive(Default)]
pub(crate) struct Looks(BTreeMap<Key, Arc<CurveLook>>);

impl Looks {
    pub(crate) fn share(&mut self, l: CurveLook) -> Arc<CurveLook> {
        let names = [&l.layer, &l.group, &l.name, &l.color].map(Clone::clone);
        let key = (names, l.hidden, l.fill, l.stroke.map(f64::to_bits));
        self.0.entry(key).or_insert_with(|| Arc::new(l)).clone()
    }
}

/// `#rrggbb` of three channels.
pub(crate) fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The colour of a DXF colour number from 1 to 255. The first nine and the
/// greys at the end are fixed; those between go round the circle of hues in 24
/// steps, each in five brightnesses, full and half saturated.
pub(crate) fn dxf_colour(n: u8) -> [u8; 3] {
    match n {
        0 | 7 => [255; 3],
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        8 => [128; 3],
        9 => [192; 3],
        250.. => [51, 91, 132, 173, 214, 255].map(|v| [v; 3])[usize::from(n - 250)],
        _ => {
            let hue = f64::from(n / 10 - 1) / 4.0;
            let level = [255.0, 165.0, 127.0, 76.0, 38.0][usize::from(n % 10 / 2)];
            let pale = if n % 2 == 1 { 0.5 } else { 0.0 };
            // The strength of a channel whose own hue is `at`.
            let channel = |at: f64| {
                let away = (hue - at).rem_euclid(6.0);
                let away = away.min(6.0 - away);
                let full = (2.0 - away).clamp(0.0, 1.0);
                (level * (full + (1.0 - full) * pale)) as u8
            };
            [channel(0.0), channel(2.0), channel(4.0)]
        }
    }
}

/// A colour of CSS: `#rgb`, `#rrggbb`, `rgb(…)`, or a name. The first is
/// `None` for one that cannot be seen (`transparent`, no opacity).
pub(crate) fn css_colour(s: &str) -> Option<Option<[u8; 3]>> {
    let s = s.trim().to_ascii_lowercase();
    if s == "transparent" {
        return Some(None);
    }
    if let Some(h) = s.strip_prefix('#') {
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let digit = |i: usize| u8::from_str_radix(&h[i..=i], 16).unwrap_or(0) * 17;
        let two = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
        return match h.len() {
            3 => Some(Some([digit(0), digit(1), digit(2)])),
            4 => Some((digit(3) > 0).then(|| [digit(0), digit(1), digit(2)])),
            6 => Some(Some([two(0), two(2), two(4)])),
            8 => Some((two(6) > 0).then(|| [two(0), two(2), two(4)])),
            _ => None,
        };
    }
    let args = s.strip_prefix("rgba").or_else(|| s.strip_prefix("rgb"));
    if let Some(a) = args.and_then(|a| a.trim().strip_prefix('(')?.strip_suffix(')')) {
        let v: Vec<&str> = a.split([',', ' ', '/']).filter(|x| !x.is_empty()).collect();
        let num = |x: &str, whole: f64| {
            let (x, k) = x.strip_suffix('%').map_or((x, 1.0), |p| (p, whole / 100.0));
            x.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(|v| v * k)
        };
        if !(3..=4).contains(&v.len()) {
            return None;
        }
        let mut c = [0; 3];
        for (c, x) in c.iter_mut().zip(&v) {
            *c = num(x, 255.0)?.clamp(0.0, 255.0).round() as u8;
        }
        let alpha = v.get(3).map_or(Some(1.0), |a| num(a, 1.0))?;
        return Some((alpha > 0.0).then_some(c));
    }
    let at = NAMES.binary_search_by(|(n, _)| (*n).cmp(s.as_str())).ok()?;
    let c = NAMES[at].1.to_be_bytes();
    Some(Some([c[1], c[2], c[3]]))
}

/// The colour names of CSS, in order.
#[rustfmt::skip]
const NAMES: [(&str, u32); 148] = [
    ("aliceblue", 0xf0f8ff), ("antiquewhite", 0xfaebd7), ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4), ("azure", 0xf0ffff), ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4), ("black", 0x000000), ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff), ("blueviolet", 0x8a2be2), ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887), ("cadetblue", 0x5f9ea0), ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e), ("coral", 0xff7f50), ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc), ("crimson", 0xdc143c), ("cyan", 0x00ffff),
    ("darkblue", 0x00008b), ("darkcyan", 0x008b8b), ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9), ("darkgreen", 0x006400), ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b), ("darkmagenta", 0x8b008b), ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00), ("darkorchid", 0x9932cc), ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a), ("darkseagreen", 0x8fbc8f), ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f), ("darkslategrey", 0x2f4f4f), ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3), ("deeppink", 0xff1493), ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969), ("dimgrey", 0x696969), ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222), ("floralwhite", 0xfffaf0), ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff), ("gainsboro", 0xdcdcdc), ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700), ("goldenrod", 0xdaa520), ("gray", 0x808080),
    ("green", 0x008000), ("greenyellow", 0xadff2f), ("grey", 0x808080),
    ("honeydew", 0xf0fff0), ("hotpink", 0xff69b4), ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082), ("ivory", 0xfffff0), ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa), ("lavenderblush", 0xfff0f5), ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd), ("lightblue", 0xadd8e6), ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff), ("lightgoldenrodyellow", 0xfafad2), ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90), ("lightgrey", 0xd3d3d3), ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a), ("lightseagreen", 0x20b2aa), ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899), ("lightslategrey", 0x778899), ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0), ("lime", 0x00ff00), ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6), ("magenta", 0xff00ff), ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa), ("mediumblue", 0x0000cd), ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db), ("mediumseagreen", 0x3cb371), ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a), ("mediumturquoise", 0x48d1cc), ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970), ("mintcream", 0xf5fffa), ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5), ("navajowhite", 0xffdead), ("navy", 0x000080),
    ("oldlace", 0xfdf5e6), ("olive", 0x808000), ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500), ("orangered", 0xff4500), ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa), ("palegreen", 0x98fb98), ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093), ("papayawhip", 0xffefd5), ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f), ("pink", 0xffc0cb), ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6), ("purple", 0x800080), ("rebeccapurple", 0x663399),
    ("red", 0xff0000), ("rosybrown", 0xbc8f8f), ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513), ("salmon", 0xfa8072), ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57), ("seashell", 0xfff5ee), ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0), ("skyblue", 0x87ceeb), ("slateblue", 0x6a5acd),
    ("slategray", 0x708090), ("slategrey", 0x708090), ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f), ("steelblue", 0x4682b4), ("tan", 0xd2b48c),
    ("teal", 0x008080), ("thistle", 0xd8bfd8), ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0), ("violet", 0xee82ee), ("wheat", 0xf5deb3),
    ("white", 0xffffff), ("whitesmoke", 0xf5f5f5), ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read() {
        assert!(NAMES.is_sorted_by(|a, b| a.0 < b.0));
        for (s, want) in [
            ("#0a0", Some([0, 170, 0])),
            (" #12AbfF ", Some([0x12, 0xab, 0xff])),
            ("#0a00", None),
            ("rgb(1, 2,300)", Some([1, 2, 255])),
            ("rgb(100% 0% 40% / 20%)", Some([255, 0, 102])),
            ("rgba(1,2,3,0)", None),
            ("Navy", Some([0, 0, 128])),
            ("transparent", None),
        ] {
            assert_eq!(css_colour(s), Some(want), "{s}");
        }
        for s in [
            "",
            "#12",
            "#ggg",
            "#é1",
            "rgb(1,2)",
            "rgb(1,2,nan)",
            "blurple",
        ] {
            assert_eq!(css_colour(s), None, "{s}");
        }
        for (n, want) in [
            (10, [255, 0, 0]),
            (11, [255, 127, 127]),
            (12, [165, 0, 0]),
            (20, [255, 63, 0]),
            (30, [255, 127, 0]),
            (50, [255, 255, 0]),
            (90, [0, 255, 0]),
            (170, [0, 0, 255]),
            (249, [38, 19, 23]),
            (250, [51; 3]),
            (255, [255; 3]),
        ] {
            assert_eq!(dxf_colour(n), want, "{n}");
        }
    }
}
