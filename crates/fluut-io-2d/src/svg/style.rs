// SPDX-License-Identifier: MIT OR Apache-2.0

//! What an SVG draws of an element: the few properties that say whether a
//! curve can be seen, with what colour, filled or as a line.
//!
//! They come from attributes, from `style`, and from the rules of `<style>`
//! elements. Rules are read as far as drawing programs write them: a list of
//! selectors, each an element name, classes and an id (`path.cut#c1`). Any
//! other selector or `@` rule is not used and is said, since it could have
//! hidden a curve.

use crate::look::{css_colour, hex};
use crate::report::ImportReport;
use roxmltree::Node;
use std::collections::BTreeMap;

const PROPERTIES: [&str; 9] = [
    "color",
    "display",
    "visibility",
    "opacity",
    "fill",
    "fill-opacity",
    "stroke",
    "stroke-opacity",
    "stroke-width",
];

/// What a fill or a line is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Paint {
    None,
    Colour([u8; 3]),
    /// `currentColor`: that of the element which uses it.
    Current,
    /// A gradient or a pattern.
    Other,
}

/// The computed look of an element, for its children to inherit.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Style {
    color: [u8; 3],
    /// Not `display: none` and not fully transparent, with all round it.
    displayed: bool,
    visible: bool,
    fill: Paint,
    fill_seen: bool,
    stroke: Paint,
    stroke_seen: bool,
    width: f64,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            color: [0; 3],
            displayed: true,
            visible: true,
            fill: Paint::Colour([0; 3]),
            fill_seen: true,
            stroke: Paint::None,
            stroke_seen: true,
            width: 1.0,
        }
    }
}

impl Style {
    pub(super) fn fills(&self) -> bool {
        self.fill != Paint::None && self.fill_seen
    }

    /// The width of the line, if there is one to be seen.
    pub(super) fn line(&self) -> Option<f64> {
        let seen = self.stroke != Paint::None && self.stroke_seen && self.width > 0.0;
        seen.then_some(self.width)
    }

    /// Whether the element's shape is not to be seen.
    pub(super) fn hides_shape(&self) -> bool {
        self.hides_text() || !(self.fills() || self.line().is_some())
    }

    pub(super) fn hides_text(&self) -> bool {
        !(self.displayed && self.visible)
    }

    /// Of the line, or of the fill of a shape without one.
    pub(super) fn colour(&self) -> Option<String> {
        let paint = if self.line().is_some() {
            self.stroke
        } else {
            self.fill
        };
        match paint {
            Paint::Colour(c) => Some(hex(c)),
            Paint::Current => Some(hex(self.color)),
            Paint::None | Paint::Other => None,
        }
    }

    fn set(&mut self, property: &str, value: &str, parent: &Style) {
        let v = value.trim();
        let low = v.to_ascii_lowercase();
        let inherit = low == "inherit";
        let seen = || opacity(&low).map(|o| o > 0.0);
        match property {
            "color" if !inherit => {
                if let Some(Some(c)) = css_colour(v) {
                    self.color = c;
                }
            }
            "color" => self.color = parent.color,
            // Not inherited, but nothing inside can be seen either.
            "display" => self.displayed &= low != "none",
            "opacity" => self.displayed &= seen().unwrap_or(true),
            "visibility" => match &*low {
                "hidden" | "collapse" => self.visible = false,
                "visible" => self.visible = true,
                "inherit" => self.visible = parent.visible,
                _ => {}
            },
            "fill" if inherit => self.fill = parent.fill,
            "stroke" if inherit => self.stroke = parent.stroke,
            "fill" => self.fill = paint(v, &low).unwrap_or(self.fill),
            "stroke" => self.stroke = paint(v, &low).unwrap_or(self.stroke),
            "fill-opacity" if inherit => self.fill_seen = parent.fill_seen,
            "stroke-opacity" if inherit => self.stroke_seen = parent.stroke_seen,
            "fill-opacity" => self.fill_seen = seen().unwrap_or(self.fill_seen),
            "stroke-opacity" => self.stroke_seen = seen().unwrap_or(self.stroke_seen),
            "stroke-width" if inherit => self.width = parent.width,
            "stroke-width" => {
                let w = super::length_px(v).filter(|w| w.is_finite() && *w >= 0.0);
                self.width = w.unwrap_or(self.width);
            }
            _ => {}
        }
    }
}

fn opacity(low: &str) -> Option<f64> {
    let (n, k) = low.strip_suffix('%').map_or((low, 1.0), |n| (n, 0.01));
    n.parse::<f64>()
        .ok()
        .filter(|o| o.is_finite())
        .map(|o| o * k)
}

fn paint(v: &str, low: &str) -> Option<Paint> {
    Some(match low {
        "none" => Paint::None,
        "currentcolor" => Paint::Current,
        "context-fill" | "context-stroke" => Paint::Other,
        _ if low.starts_with("url(") => Paint::Other,
        _ => css_colour(v)?.map_or(Paint::None, Paint::Colour),
    })
}

/// `property: value` of the properties used here, and whether it is
/// `!important`.
type Declarations = Vec<(&'static str, String, bool)>;

fn declarations(text: &str) -> Declarations {
    (text.split(';'))
        .filter_map(|d| {
            let (k, v) = d.split_once(':')?;
            let k = k.trim();
            let k = PROPERTIES.iter().find(|p| p.eq_ignore_ascii_case(k))?;
            let (v, important) = match v.rsplit_once('!') {
                Some((v, i)) if i.trim().eq_ignore_ascii_case("important") => (v, true),
                _ => (v, false),
            };
            Some((*k, v.trim().to_owned(), important))
        })
        .collect()
}

/// `path.cut#c1`: every part must hold.
#[derive(Debug, Default)]
struct Selector {
    tag: Option<String>,
    classes: Vec<String>,
    id: Option<String>,
}

impl Selector {
    fn parse(s: &str) -> Option<Selector> {
        let ident = |s: &str| {
            let ok = |c: char| c.is_alphanumeric() || c == '-' || c == '_' || c == '\\';
            (!s.is_empty() && s.chars().all(ok)).then(|| s.replace('\\', ""))
        };
        let mut out = Selector::default();
        let end = s.find(['.', '#']).unwrap_or(s.len());
        let (tag, mut rest) = s.split_at(end);
        match tag {
            "" if rest.is_empty() => return None,
            "" | "*" => {}
            t => out.tag = Some(ident(t)?),
        }
        while !rest.is_empty() {
            let (mark, more) = rest.split_at(1);
            let end = more.find(['.', '#']).unwrap_or(more.len());
            let part = ident(&more[..end])?;
            match mark {
                "." => out.classes.push(part),
                _ if out.id.is_none() => out.id = Some(part),
                _ => return None,
            }
            rest = &more[end..];
        }
        Some(out)
    }

    fn weight(&self) -> [usize; 3] {
        [
            usize::from(self.id.is_some()),
            self.classes.len(),
            usize::from(self.tag.is_some()),
        ]
    }

    /// Where the rule is looked up: under the rarest of its parts.
    fn key(&self) -> String {
        match (&self.id, self.classes.first(), &self.tag) {
            (Some(i), ..) => format!("#{i}"),
            (None, Some(c), _) => format!(".{c}"),
            (None, None, Some(t)) => t.clone(),
            (None, None, None) => "*".into(),
        }
    }

    fn fits(&self, tag: &str, id: Option<&str>, classes: &[&str]) -> bool {
        self.tag.as_deref().is_none_or(|t| t == tag)
            && (self.id.is_none() || self.id.as_deref() == id)
            && self.classes.iter().all(|c| classes.contains(&c.as_str()))
    }
}

/// The rules of every `<style>` of a file.
#[derive(Debug, Default)]
pub(super) struct Sheet {
    /// By [`Selector::key`]: the selector and the index of its declarations.
    rules: BTreeMap<String, Vec<(Selector, usize)>>,
    bodies: Vec<Declarations>,
}

impl Sheet {
    pub(super) fn read(root: Node<'_, '_>, report: &mut ImportReport) -> Sheet {
        let mut out = Sheet::default();
        let styles = root
            .descendants()
            .filter(|n| n.tag_name().name() == "style");
        for n in styles {
            let text: String = (n.children().filter_map(|c| c.text())).collect();
            out.add(&without_comments(&text), report);
        }
        out
    }

    fn add(&mut self, mut text: &str, report: &mut ImportReport) {
        let mut skip = |what: &str| {
            let what: String = what.trim().chars().take(60).collect();
            report.warn(format!(
                "the style rule `{what}` is not used: compare what is hidden with the original"
            ));
        };
        loop {
            text = text.trim_start();
            let Some(open) = text.find(['{', ';']) else {
                return;
            };
            let head = text[..open].trim();
            if text.as_bytes()[open] == b';' {
                // `@charset` and `@import`; the last loads a file.
                if head.starts_with("@import") {
                    skip(head);
                }
                text = &text[open + 1..];
                continue;
            }
            // The matching brace: `@media` has rules inside.
            let mut depth = 0usize;
            let close = text[open..].find(|c| {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            let end = close.map_or(text.len(), |c| open + c);
            let body = &text[open + 1..end];
            text = text.get(end + 1..).unwrap_or("");
            if head.starts_with('@') {
                // A font does not hide anything.
                if !head.starts_with("@font-face") {
                    skip(head);
                }
                continue;
            }
            let body = declarations(body);
            if body.is_empty() {
                continue;
            }
            self.bodies.push(body);
            for s in head.split(',').map(str::trim) {
                match Selector::parse(s) {
                    Some(sel) => {
                        let at = self.rules.entry(sel.key()).or_default();
                        at.push((sel, self.bodies.len() - 1));
                    }
                    None => skip(s),
                }
            }
        }
    }

    /// The style of `n` inside an element with the style `parent`, and how
    /// many rules were looked at for it.
    pub(super) fn of(&self, n: Node<'_, '_>, parent: &Style) -> (Style, usize) {
        let mut out = parent.clone();
        for p in PROPERTIES {
            if let Some(v) = n.attribute(p) {
                out.set(p, v, parent);
            }
        }
        let tag = n.tag_name().name();
        let id = n.attribute("id");
        let classes: Vec<&str> = n
            .attribute("class")
            .map_or_else(Vec::new, |c| c.split_whitespace().collect());
        let mut looked = 0;
        // By weight, then by order in the file; `style` after all rules.
        let mut found: Vec<([usize; 3], usize)> = Vec::new();
        if !self.rules.is_empty() {
            let mut keys = vec!["*".to_owned(), tag.to_owned()];
            keys.extend(id.map(|i| format!("#{i}")));
            keys.extend(classes.iter().map(|c| format!(".{c}")));
            keys.sort();
            keys.dedup();
            for (s, body) in keys.iter().filter_map(|k| self.rules.get(k)).flatten() {
                looked += 1 + s.classes.len();
                if s.fits(tag, id, &classes) {
                    found.push((s.weight(), *body));
                }
            }
            found.sort_unstable();
        }
        let own = n.attribute("style").map(declarations).unwrap_or_default();
        let bodies = || {
            let rules = found.iter().map(|(_, b)| &self.bodies[*b]);
            rules.chain(std::iter::once(&own)).flatten()
        };
        // `display: none` of a weak rule must not outlast a stronger one, so
        // the last word on each property is found first.
        let mut last: BTreeMap<&str, &str> = BTreeMap::new();
        for wanted in [false, true] {
            for (k, v, _) in bodies().filter(|d| d.2 == wanted) {
                last.insert(k, v);
            }
        }
        if last.contains_key("display") || last.contains_key("opacity") {
            out.displayed = parent.displayed;
            for p in ["display", "opacity"] {
                if let Some(v) = n.attribute(p).filter(|_| !last.contains_key(p)) {
                    out.set(p, v, parent);
                }
            }
        }
        for (k, v) in last {
            out.set(k, v, parent);
        }
        (out, looked)
    }
}

fn without_comments(text: &str) -> String {
    // Old files hide their rules in an XML comment mark.
    let text = text.replace("<!--", " ").replace("-->", " ");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        out.push(' ');
        rest = rest[i + 2..].find("*/").map_or("", |j| &rest[i + 4 + j..]);
    }
    out.push_str(rest);
    out
}
