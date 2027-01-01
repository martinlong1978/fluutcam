// SPDX-License-Identifier: MIT OR Apache-2.0

//! The inspector of a V inlay (#147): the same from both halves, since the
//! values are of the pair. What belongs to one half is in the group of that
//! half.

use super::*;
use crate::vm::setup::{OriginVm, RowVm, RowWidget, sheet};
use crate::vm::tool_list::VALUES;
use fluut_core::inlay::{as_vcarving, errors, fit, least_border, most_stepover};
use fluut_model::project::{Half, Inlay, half_id};

/// A row with what is under it.
#[derive(Clone, PartialEq, Debug)]
pub struct InlayRow {
    pub row: RowVm,
    /// It has a value of its own in place of a default.
    pub set: bool,
    /// The default, or what the value may be.
    pub note: Option<String>,
    pub diagnostics: Vec<DiagVm>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct InlayGroup {
    /// The message id of its heading, as [`super::super::setup::GroupVm`].
    pub id: &'static str,
    pub label: String,
    pub rows: Vec<InlayRow>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct InlayVm {
    pub inlay: String,
    /// The half that is selected.
    pub half: Half,
    pub title: String,
    pub subtitle: String,
    pub groups: Vec<InlayGroup>,
    pub tool: ToolChoiceVm,
    /// What the V tool has in place of its presets.
    pub values: Vec<InlayRow>,
    /// The tools that clear the floors; `None` without any.
    pub clearing: Option<ToolListVm>,
    /// Messages that name no value here.
    pub general: Vec<DiagVm>,
}

/// The group that has the depth: a new inlay needs one.
pub const DEPTHS: &str = "inlay-depths";

struct Rows<'a> {
    s: &'a Snapshot,
    i: &'a Inlay,
    errors: &'a [Diagnostic],
}

impl Rows<'_> {
    fn diagnostics(&self, key: &str) -> Vec<DiagVm> {
        // The place of the plug is one value in the messages.
        let key = key.trim_end_matches(".0").trim_end_matches(".1");
        let field = format!("inlay.{key}");
        let here = self
            .errors
            .iter()
            .filter(|d| d.field.as_ref() == Some(&field));
        here.map(DiagVm::of).collect()
    }

    fn row(&self, key: &str, label: &str, widget: RowWidget, value: String) -> InlayRow {
        let unit = match &widget {
            RowWidget::Number { unit } => *unit,
            _ => None,
        };
        // The two halves have the same rows.
        let of = key
            .trim_start_matches("pocket.")
            .trim_start_matches("plug.");
        let of = of.split('.').next().unwrap_or(of).replace('_', "-");
        InlayRow {
            row: RowVm {
                key: key.to_owned(),
                label: tr(label),
                help: help_text(&format!("help-inlay-{of}"), unit),
                widget,
                value,
                origin: OriginVm::default(),
                pick: None,
            },
            set: false,
            note: None,
            diagnostics: self.diagnostics(key),
        }
    }

    fn number(&self, key: &str, label: &str, v: Option<f64>, kind: FieldKind) -> InlayRow {
        let unit = self.s.project.units;
        let widget = RowWidget::Number {
            unit: display(kind, unit).0,
        };
        let text = v.map_or_else(String::new, |v| num_text(v, kind, unit));
        self.row(key, label, widget, text)
    }

    fn length(&self, key: &str, label: &str, v: Option<Num>) -> InlayRow {
        self.number(key, label, v.map(|v| v.v), FieldKind::Length)
    }

    /// A length that has a default.
    fn gap(&self, key: &str, label: &str, v: Num, default: Num) -> InlayRow {
        let text = num_with_unit(default.v, FieldKind::Length, self.s.project.units);
        InlayRow {
            set: v.v != default.v,
            note: (v.v != default.v).then(|| tr_args("inspector-default", &[("value", &text)])),
            ..self.length(key, label, Some(v))
        }
    }

    /// Something to read: no field of the project.
    fn read(&self, key: &str, label: &str, mm: f64) -> InlayRow {
        let text = num_with_unit(mm, FieldKind::Length, self.s.project.units);
        self.row(key, label, RowWidget::ReadOnly, text)
    }

    /// The Sheet of a half, and whether it is cut.
    fn half(&self, half: Half) -> Vec<InlayRow> {
        let p = &self.s.project;
        let spec = self.i.half(half);
        let now = spec.setup.as_deref();
        let is_sheet = |id: &str| {
            fluut_model::setup::resolve_setup(p, id).is_ok_and(|r| r.kind == SetupKind::Sheet)
        };
        let mut on: Vec<(String, String)> = (p.setups.iter())
            .filter(|x| is_sheet(&x.id) || now == Some(&x.id))
            .map(|x| (x.id.clone(), data(&x.name)))
            .collect();
        on.push((String::new(), tr("inlay-no-sheet")));
        let key = |k: &str| format!("{}.{k}", half.as_str());
        let mut sheet = self.row(
            &key("setup"),
            "inlay-sheet",
            RowWidget::Choice(on),
            now.unwrap_or_default().to_owned(),
        );
        if now.is_none() {
            let text = tr("inlay-half-missing");
            sheet.diagnostics.push(DiagVm {
                error: false,
                text,
                code: "inlay.half.missing".into(),
                places: Box::default(),
            });
        }
        let on = spec.enabled.to_string();
        vec![
            sheet,
            self.row(&key("enabled"), "inlay-enabled", RowWidget::Check, on),
        ]
    }

    /// Where the plug lies.
    fn place(&self) -> Vec<InlayRow> {
        let h = &self.i.plug;
        vec![
            self.row(
                "plug.anchor",
                "artwork-anchor",
                RowWidget::Places(sheet::places()),
                h.anchor.as_str().to_owned(),
            ),
            self.length("plug.at.0", "artwork-x", Some(h.at[0])),
            self.length("plug.at.1", "artwork-y", Some(h.at[1])),
            self.number(
                "plug.turn",
                "artwork-turn",
                Some(h.turn.v),
                FieldKind::Angle,
            ),
        ]
    }

    /// The artwork that the inlay can have: what lies on the Sheet of the
    /// pocket.
    fn artwork(&self) -> InlayRow {
        let p = &self.s.project;
        let on = self.i.pocket.setup.as_deref().and_then(|x| p.setup(x));
        let there = |id: &str| on.is_none_or(|x| x.placed(id).is_some());
        let mut all: Vec<(String, String)> = (p.artwork.iter())
            .filter(|a| there(&a.id) || a.id == self.i.artwork)
            .map(|a| (a.id.clone(), crate::vm::artwork::name_of(p, &a.id)))
            .collect();
        if !all.iter().any(|(id, _)| *id == self.i.artwork) {
            all.push((self.i.artwork.clone(), data(&self.i.artwork)));
        }
        let now = self.i.artwork.clone();
        self.row("artwork", "inlay-artwork", RowWidget::Choice(all), now)
    }
}

impl InlayVm {
    pub(super) fn new(s: &Snapshot, inlay: &str, half: Half) -> Option<InlayVm> {
        let i = s.project.inlay(inlay)?;
        let found = errors(&s.project, &s.tools, i);
        let rows = Rows {
            s,
            i,
            errors: &found,
        };
        let fit = fit(i, &s.tools);
        let unit = s.project.units;
        let length = |mm: f64| num_with_unit(mm, FieldKind::Length, unit);
        let new = Inlay::new("", "", "", "");

        let mut depths = vec![
            rows.length("pocket_depth", "inlay-pocket-depth", i.pocket_depth),
            rows.gap("glue_gap", "inlay-glue-gap", i.glue_gap, new.glue_gap),
            rows.gap(
                "surface_gap",
                "inlay-surface-gap",
                i.surface_gap,
                new.surface_gap,
            ),
        ];
        let mut border = rows.gap("border", "inlay-border", i.border, new.border);
        if let Some(f) = &fit {
            depths.push(rows.read("plug_depth", "inlay-plug-depth", f.plug_depth()));
            let wide = 2.0 * (f.pocket_depth * f.tan + f.tip);
            depths.push(rows.read("full_from", "inlay-full-from", wide));
            let least = length(least_border(i, f, &s.tools));
            border.note = Some(tr_args("inlay-border-least", &[("least", &least)]));
        }

        let tp = as_vcarving(i);
        let on = i.half(half).setup.as_deref().or(i.pocket.setup.as_deref());
        let resolved = on.and_then(|x| fluut_model::setup::resolve_setup(&s.project, x).ok());
        let material = resolved.and_then(|r| r.material);
        let cx = Cx {
            tp: &tp,
            tool: s.tools.get(&i.tool),
            material: material.as_deref(),
            unit,
            on_sheet: true,
            tied: None,
            heights: None,
            rotary: false,
        };
        let values = VALUES.iter().filter_map(|(key, path)| {
            let m = Params::meta(tp.kind(), path)?;
            let f = cx.field_of(
                (*path).to_owned(),
                m,
                tp.params.get(path),
                &format!("help-passes-tools-{key}"),
            );
            let unit = match f.widget {
                Widget::Number { unit } => unit,
                _ => None,
            };
            let mut out = rows.row(key, "", RowWidget::Number { unit }, f.value);
            (out.row.label, out.row.help) = (f.label, f.help);
            (out.set, out.note) = (f.set, Some(f.default_text));
            // The ridges have to stay under the gaps.
            if *key == "stepover"
                && let Some(most) = fit.as_ref().map(most_stepover)
            {
                // The V tool's own: not the roughing value.
                let preset = (cx.tool)
                    .and_then(|t| t.preset(cx.material))
                    .and_then(|p| p.stepover);
                if !f.set && preset.is_none_or(|p| p > most) {
                    out.row.value = num_text(most, FieldKind::Length, unit_of(s));
                }
                let most = length(most);
                out.note = Some(tr_args("inlay-stepover-most", &[("most", &most)]));
            }
            Some(out)
        });
        let values = values.collect();

        // The messages of both halves, each once: those of the values are on
        // their rows.
        let row = |h: Half| half_id(&i.id, h);
        let mut others: Vec<(Half, Diagnostic)> = Vec::new();
        for h in Half::ALL {
            for d in s.diagnostics(&row(h)) {
                let own = d.field.as_deref().is_some_and(|f| f.starts_with("inlay."));
                let known = others
                    .iter()
                    .any(|(_, o)| (&o.code, &o.message) == (&d.code, &d.message));
                if !own && !known && d.code != "inlay.half.missing" {
                    others.push((h, d.clone()));
                }
            }
        }
        let of_list: Vec<Diagnostic> = others.iter().map(|(_, d)| d.clone()).collect();
        let mut clearing = ToolListVm::new(&cx, s, parts(s, &row(half), None), &of_list);
        let mut general = Vec::new();
        for (h, d) in &others {
            if tools::others(&tp, std::slice::from_ref(d)).is_empty() {
                continue;
            }
            let mut d = DiagVm::of_tool(d, s);
            let half = crate::vm::tree::half_text(*h);
            d.text = tr_args("inlay-of-half", &[("half", &half), ("text", &d.text)]);
            general.push(d);
        }
        let wrong = rows.diagnostics("clear_tools");
        match &mut clearing {
            Some(l) => l.diagnostics.extend(wrong),
            None => general.extend(wrong),
        }

        let choice = tool_choice(&cx, &s.tools, &i.tool, &[]);
        let sheet = on
            .and_then(|x| s.project.setup(x))
            .map_or_else(|| tr("inlay-no-sheet"), |x| data(&x.name));
        let sheet = match &i.half(half).setup {
            Some(_) => sheet,
            None => tr("inlay-no-sheet"),
        };
        let group = |id: &'static str, rows| InlayGroup {
            id,
            label: tr(id),
            rows,
        };
        let mut plug = rows.half(Half::Plug);
        plug.extend(rows.place());
        plug.push(border);
        Some(InlayVm {
            inlay: i.id.clone(),
            half,
            title: data(i.title()),
            subtitle: tr_args(
                "inlay-subtitle",
                &[
                    ("half", &crate::vm::tree::half_text(half)),
                    ("sheet", &sheet),
                ],
            ),
            groups: vec![
                group("inlay-shape", vec![rows.artwork()]),
                group(DEPTHS, depths),
                group("inlay-of-pocket", rows.half(Half::Pocket)),
                group("inlay-of-plug", plug),
            ],
            tool: ToolChoiceVm {
                diagnostics: rows.diagnostics("tool"),
                ..choice
            },
            values,
            clearing,
            general,
        })
    }

    /// The row with key `key`.
    pub fn row(&self, key: &str) -> Option<&InlayRow> {
        let all = self.groups.iter().flat_map(|g| &g.rows);
        all.chain(&self.values).find(|r| r.row.key == key)
    }
}

fn unit_of(s: &Snapshot) -> DisplayUnit {
    s.project.units
}
