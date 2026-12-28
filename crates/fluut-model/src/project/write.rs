// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writing the project file in canonical form (D06 §7.2): fixed key order,
//! `=` aligned within each table, absent (inherited or default) fields
//! omitted, numbers in the form they were read or entered.

use super::read::SETUP_KEYS;
use super::*;
use crate::params::Num;
use crate::params::value::quote;
use std::fmt::Write;
use toml::Value;

/// Lines of one table: `(key, value)` written with aligned `=`.
pub(super) struct Block(Vec<(String, String)>);

impl Block {
    pub(super) fn new() -> Block {
        Block(Vec::new())
    }

    pub(super) fn put(&mut self, k: &str, v: String) {
        self.0.push((k.to_owned(), v));
    }

    pub(super) fn opt(&mut self, k: &str, v: Option<String>) {
        if let Some(v) = v {
            self.put(k, v);
        }
    }

    pub(super) fn write(&self, out: &mut String, indent: &str) {
        let w = self.0.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
        for (k, v) in &self.0 {
            let _ = writeln!(out, "{indent}{k:<w$} = {v}");
        }
    }
}

fn num3(n: &[Num; 3]) -> String {
    format!(
        "[{}, {}, {}]",
        n[0].to_toml(),
        n[1].to_toml(),
        n[2].to_toml()
    )
}

/// `{ a = x, b = y }` from the parts that are present.
pub(super) fn inline(parts: &[(&str, Option<String>)]) -> String {
    let p: Vec<String> = parts
        .iter()
        .filter_map(|(k, v)| v.as_ref().map(|v| format!("{k} = {v}")))
        .collect();
    if p.is_empty() {
        "{}".to_owned()
    } else {
        format!("{{ {} }}", p.join(", "))
    }
}

fn pick(p: &AxisPick) -> String {
    match p {
        AxisPick::Axis(a) => quote(a.as_str()),
        AxisPick::Face(id) => format!("{{ face = {} }}", quote(id)),
        AxisPick::Edge(id) => format!("{{ edge = {} }}", quote(id)),
    }
}

/// A TOML value in inline form; for saved views, whose keys this build
/// does not interpret.
pub(crate) fn toml_value(v: &Value) -> String {
    match v {
        Value::String(s) => quote(s),
        Value::Integer(i) => i.to_string(),
        Value::Float(x) => format!("{x:?}"),
        Value::Boolean(b) => b.to_string(),
        Value::Datetime(d) => d.to_string(),
        Value::Array(a) => {
            let items: Vec<String> = a.iter().map(toml_value).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Table(t) => {
            let parts: Vec<String> = t
                .iter()
                .map(|(k, v)| format!("{} = {}", key(k), toml_value(v)))
                .collect();
            if parts.is_empty() {
                "{}".to_owned()
            } else {
                format!("{{ {} }}", parts.join(", "))
            }
        }
    }
}

/// A bare key when TOML allows one, else quoted.
fn key(k: &str) -> String {
    if !k.is_empty()
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        k.to_owned()
    } else {
        quote(k)
    }
}

/// The file value of Setup key `k`, or `None` when absent.
pub(crate) fn setup_value(s: &Setup, k: &str) -> Option<String> {
    match k {
        "id" => Some(quote(&s.id)),
        "name" => Some(quote(&s.name)),
        "based_on" => s.based_on.as_deref().map(quote),
        "kind" => s.kind.map(|k| quote(k.as_str())),
        "material" => s.material.as_deref().map(quote),
        "work_offset" => s.work_offset.as_deref().map(quote),
        "geometry" => s.geometry.as_ref().map(|g| {
            inline(&[
                (
                    "bodies",
                    g.bodies.as_ref().map(|ids| {
                        let ids: Vec<String> = ids.iter().map(|i| quote(i)).collect();
                        format!("[{}]", ids.join(", "))
                    }),
                ),
                ("scale", g.scale.as_ref().map(num3)),
                (
                    "mirror",
                    g.mirror.map(|m| format!("[{}, {}, {}]", m[0], m[1], m[2])),
                ),
            ])
        }),
        "orientation" => s.orientation.as_ref().map(|o| match o {
            Orientation::ThreeAxis { tool_axis, x_axis } => inline(&[
                ("tool_axis", Some(pick(tool_axis))),
                ("x_axis", Some(pick(x_axis))),
            ]),
            Orientation::Rotary {
                rotary_axis,
                a_zero_toward,
            } => inline(&[
                ("rotary_axis", Some(pick(rotary_axis))),
                ("a_zero_toward", a_zero_toward.as_ref().map(pick)),
            ]),
        }),
        "index_angle" => s.index_angle.as_ref().map(|a| {
            inline(&[
                ("mode", Some(quote(a.mode.as_str()))),
                ("value", Some(a.value.to_toml())),
            ])
        }),
        "stock" => s.stock.as_ref().map(|st| {
            let kind = Some(quote(st.kind()));
            match st {
                StockSpec::Block { margin, size } => inline(&[
                    ("kind", kind),
                    ("margin", margin.as_ref().map(num3)),
                    ("size", size.as_ref().map(num3)),
                ]),
                StockSpec::Cylinder { radius, length } => inline(&[
                    ("kind", kind),
                    ("radius", Some(radius.to_toml())),
                    ("length", Some(length.to_toml())),
                ]),
                StockSpec::Body { body } => inline(&[("kind", kind), ("body", Some(quote(body)))]),
                StockSpec::FromPrevious => inline(&[("kind", kind)]),
            }
        }),
        "zero" => s.zero.as_ref().map(|z| match z {
            ZeroSpec::StockTopCorner(c) => format!(
                "{{ method = \"stock_top_corner\", corner = {} }}",
                quote(c.as_str())
            ),
            ZeroSpec::StockBottomCorner(c) => format!(
                "{{ method = \"stock_bottom_corner\", corner = {} }}",
                quote(c.as_str())
            ),
            ZeroSpec::StockTopCentre => "{ method = \"stock_top_centre\" }".to_owned(),
            ZeroSpec::Point(at) => format!("{{ method = \"point\", at = {} }}", num3(at)),
            ZeroSpec::OnAxis { x } => format!(
                "{{ x = {} }}",
                match x {
                    AxisX::StockLeft => quote("stock_left"),
                    AxisX::StockRight => quote("stock_right"),
                    AxisX::At(n) => n.to_toml(),
                }
            ),
            ZeroSpec::Sheet { at, z } => format!(
                "{{ method = \"sheet\", at = {}, z = {} }}",
                quote(at.as_str()),
                quote(z.as_str())
            ),
        }),
        "sheet" => s.sheet.as_ref().map(|z| {
            inline(&[
                ("width", z.width.map(Num::to_toml)),
                ("length", z.length.map(Num::to_toml)),
                ("thickness", z.thickness.map(Num::to_toml)),
            ])
        }),
        "cut_through" => s.cut_through.map(Num::to_toml),
        "clearance" => s.clearance.as_ref().map(|c| match c {
            ClearanceSpec::Plane { offset } => inline(&[
                ("kind", Some(quote("plane"))),
                ("offset", offset.map(Num::to_toml)),
            ]),
            ClearanceSpec::Cylinder { radius } => inline(&[
                ("kind", Some(quote("cylinder"))),
                ("radius", Some(radius.to_toml())),
            ]),
        }),
        "fixtures" => s.fixtures.as_ref().map(|list| {
            // `turns` is written only for a fixture that does not turn.
            let stands = |turns: bool| (!turns).then(|| "false".to_owned());
            let items: Vec<String> = list
                .iter()
                .map(|f| match f {
                    Fixture::Chuck { diameter, length } => inline(&[
                        ("kind", Some(quote("chuck"))),
                        ("diameter", Some(diameter.to_toml())),
                        ("length", Some(length.to_toml())),
                    ]),
                    Fixture::Tailstock {
                        diameter,
                        length,
                        tip_diameter,
                    } => inline(&[
                        ("kind", Some(quote("tailstock"))),
                        ("diameter", Some(diameter.to_toml())),
                        ("length", Some(length.to_toml())),
                        ("tip_diameter", tip_diameter.map(Num::to_toml)),
                    ]),
                    Fixture::Clamp { min, max, turns } => inline(&[
                        ("kind", Some(quote("clamp"))),
                        ("min", Some(num3(min))),
                        ("max", Some(num3(max))),
                        ("turns", stands(*turns)),
                    ]),
                    Fixture::Vise {
                        opens,
                        width,
                        height,
                        thickness,
                        depth,
                        opening,
                        turns,
                    } => inline(&[
                        ("kind", Some(quote("vise"))),
                        ("opens", Some(quote(opens.as_str()))),
                        ("width", Some(width.to_toml())),
                        ("height", Some(height.to_toml())),
                        ("thickness", Some(thickness.to_toml())),
                        ("depth", Some(depth.to_toml())),
                        ("opening", opening.map(Num::to_toml)),
                        ("turns", stands(*turns)),
                    ]),
                })
                .collect();
            format!("[{}]", items.join(", "))
        }),
        _ => None,
    }
}

/// A linked model or a named pick (spec 02 §2.1, minor 2).
fn uses_minor_2(p: &Project) -> bool {
    p.geometry
        .iter()
        .any(|g| g.kind == SourceKind::Craftx || g.link.is_some())
        || p.setups
            .iter()
            .flat_map(|s| s.toolpaths.iter())
            .any(|t| t.params.has_pick_names())
}

/// Artwork, an inlay, a Sheet, or a key that only a Sheet has (D19 §3.1, minor 5).
fn uses_minor_5(p: &Project) -> bool {
    let sheet = p.setups.iter().any(|s| {
        s.kind == Some(SetupKind::Sheet)
            || !s.artwork.is_empty()
            || s.sheet.is_some()
            || s.cut_through.is_some()
            || matches!(s.zero, Some(ZeroSpec::Sheet { .. }))
    });
    sheet || !p.artwork.is_empty() || !p.inlays.is_empty()
}

/// The project file text.
pub fn write(p: &Project) -> String {
    let mut out = String::new();
    let mut b = Block::new();
    // A minor only when a key of that minor is used, so other files stay
    // as an older build wrote them (D06 §7.2.1).
    let version = if uses_minor_5(p) {
        format!("{PROJECT_MAJOR}.5")
    } else if !p.prints.is_empty() {
        format!("{PROJECT_MAJOR}.4")
    } else if p.post.is_some() {
        format!("{PROJECT_MAJOR}.3")
    } else if uses_minor_2(p) {
        format!("{PROJECT_MAJOR}.2")
    } else if p.tool_libraries.is_empty() {
        format!("{PROJECT_MAJOR}")
    } else {
        format!("{PROJECT_MAJOR}.1")
    };
    b.put("format", quote(&format!("{PROJECT_FORMAT}/{version}")));
    b.put("name", quote(&p.name));
    b.put("units", quote(p.units.as_str()));
    b.put("machine", quote(&p.machine));
    if let Some(post) = &p.post {
        b.put("post", quote(post));
    }
    if !p.tool_libraries.is_empty() {
        let items: Vec<String> = p.tool_libraries.iter().map(|s| quote(s)).collect();
        b.put("tool_libraries", format!("[{}]", items.join(", ")));
    }
    b.write(&mut out, "");
    for g in &p.geometry {
        source(&mut out, g);
    }
    for a in &p.artwork {
        write_artwork(&mut out, a);
    }
    for i in &p.inlays {
        write_inlay(&mut out, i);
    }
    for s in &p.setups {
        setup(&mut out, s);
    }
    for (k, x) in p.prints.iter() {
        out.push_str("\n[[pick]]\n");
        let mut b = Block::new();
        b.put("of", quote(&k.owner));
        b.put("field", quote(&k.field));
        b.put("id", quote(&k.id));
        b.put("kind", quote(&x.kind));
        b.opt("in", x.source.as_deref().map(quote));
        b.opt("name", x.name.as_deref().map(quote));
        let nums = |v: &[f64]| {
            let v: Vec<String> = v.iter().map(f64::to_string).collect();
            (!v.is_empty()).then(|| format!("[{}]", v.join(", ")))
        };
        b.opt("dir", nums(&x.dir));
        b.opt("at", nums(&x.at));
        b.write(&mut out, "");
    }
    for v in &p.views {
        out.push_str("\n[[view]]\n");
        let mut b = Block::new();
        for (k, x) in v {
            b.put(&key(k), toml_value(x));
        }
        b.write(&mut out, "");
    }
    out
}

pub(crate) fn source(out: &mut String, g: &GeometrySource) {
    out.push_str("\n[[geometry]]\n");
    let mut b = Block::new();
    b.put("id", quote(&g.id));
    b.put("path", quote(&g.path));
    b.put("kind", quote(g.kind.as_str()));
    b.opt("hash", g.hash.as_deref().map(quote));
    b.opt("unit", g.unit.as_deref().map(quote));
    if let Some(l) = &g.link {
        b.put("source_id", quote(&l.source_id));
        b.put("revision", quote(&l.revision));
    }
    b.write(out, "");
    for body in &g.bodies {
        out.push_str("\n  [[geometry.body]]\n");
        let mut b = Block::new();
        b.put("id", quote(&body.id));
        b.opt("name", body.name.as_deref().map(quote));
        b.write(out, "  ");
    }
}

pub(crate) fn setup(out: &mut String, s: &Setup) {
    out.push_str("\n[[setup]]\n");
    let mut b = Block::new();
    for k in SETUP_KEYS {
        b.opt(k, setup_value(s, k));
    }
    b.write(out, "");
    for x in &s.artwork {
        write_placed(out, x);
    }
    for t in &s.toolpaths {
        toolpath(out, t);
    }
}

pub(crate) fn toolpath(out: &mut String, t: &Toolpath) {
    out.push_str("\n  [[setup.toolpath]]\n");
    let mut b = Block::new();
    b.put("id", quote(&t.id));
    b.put("name", quote(&t.name));
    b.put("type", quote(t.kind().as_str()));
    b.opt("tool", (!t.tool.is_empty()).then(|| quote(&t.tool)));
    b.opt("enabled", t.enabled.map(|e| e.to_string()));
    b.opt("template", t.template.as_deref().map(quote));
    b.write(out, "  ");
    t.params.write(out, "    ");
}
