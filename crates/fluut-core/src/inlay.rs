// SPDX-License-Identifier: MIT OR Apache-2.0

//! The toolpaths of an inlay (D19 §3.9, §4.6). [`crate::plan`] puts them in
//! the place of its halves, as those of a toolpath with several tools.
//!
//! **One object.** Everything that has to agree in the two halves comes from
//! one [`Inlay`]: the artwork, its size, the V tool and the depths. What is
//! wrong with one of them stops both halves ([`errors`]), also when only one
//! of them could not be cut: the correction changes the other one too.
//!
//! **Nothing is left out in silence.** A half that cannot be made is still a
//! toolpath of its Sheet, with the errors on it ([`Part::errors`]), so no
//! program is written without it. A half that is on no Sheet gives a warning
//! ([`missing`]).
//!
//! **The plug's artwork.** The plug is the artwork seen from below. In the
//! divided project it is an artwork of its own ([`plug_artwork`]): that of the
//! inlay, with the size that it has in the pocket, mirrored, at the place of
//! the plug. So everything that works with artwork on a Sheet works with it,
//! and a new place of one half leaves the other one as it is.

use crate::artwork::Lying;
use crate::plan::{Part, clearing, set, tool_name, tool_of, with_tool};
use fluut_cam::strategy::{Fit, InlayCut, Step, artwork_region};
use fluut_model::Diagnostic;
use fluut_model::params::{Num, PValue, ParamMap, Sel, ToolpathTypeId};
use fluut_model::project::{
    Artwork, FLAT_TOOLS, Half, Inlay, PART, Placed, Project, SetupKind, Toolpath, half_id,
};
use fluut_model::resolve::resolve;
use fluut_model::setup::resolve_setup;
use fluut_model::tools::{Tool, ToolShape, ToolStore};
use fluut_model::validate::{ValidateCx, validate};
use std::sync::Arc;

/// The id of the plug's artwork in a divided project. No artwork of a file
/// has a `~` in its id.
fn plug_artwork(inlay: &str) -> String {
    half_id(inlay, Half::Plug)
}

/// The artwork that the `half` of `i` picks.
pub(crate) fn artwork_of(i: &Inlay, half: Half) -> String {
    match half {
        Half::Pocket => i.artwork.clone(),
        Half::Plug => plug_artwork(&i.id),
    }
}

/// The artwork of the plug of `i` and its place. `None` while the plug is on
/// no Sheet, or the artwork is not in the project or not on the pocket's.
pub(crate) fn plug_on_sheet(p: &Project, i: &Inlay) -> Option<(Artwork, Placed)> {
    i.plug.setup.as_ref()?;
    let a = p.artwork(&i.artwork)?;
    let id = plug_artwork(&i.id);
    let size = match &i.pocket.setup {
        Some(s) => p.setup(s)?.placed(&i.artwork)?.clone(),
        None => Placed::new(&i.artwork),
    };
    let placed = Placed {
        artwork: id.clone(),
        anchor: i.plug.anchor,
        at: i.plug.at,
        turn: i.plug.turn,
        // The whole sheet is turned over.
        mirror: !size.mirror,
        ..size
    };
    Some((Artwork { id, ..a.clone() }, placed))
}

/// The numbers of `i` with its V tool, when both are there.
pub fn fit(i: &Inlay, tools: &ToolStore) -> Option<Fit> {
    let tool = tools.get(&i.tool)?;
    let tan = libm::tan(tool.v_angle()?);
    let fit = Fit {
        tan,
        tip: tool.tip_radius(),
        pocket_depth: i.pocket_depth?.v,
        glue_gap: i.glue_gap.v,
        surface_gap: i.surface_gap.v,
    };
    (tan > 0.0 && tan.is_finite()).then_some(fit)
}

/// How wide the floor round the plug has to be, from the artwork: the foot of
/// its wall, and the widest tool that clears it.
pub fn least_border(i: &Inlay, fit: &Fit, tools: &ToolStore) -> f64 {
    let mills = i.clear_tools.iter().filter_map(|e| tools.get(tool_of(e)));
    let widest = mills.map(Tool::radius).fold(fit.tip, f64::max);
    fit.surface_gap * fit.tan + 2.0 * widest
}

fn setup_key(half: Half) -> &'static str {
    match half {
        Half::Pocket => "pocket.setup",
        Half::Plug => "plug.setup",
    }
}

/// The least stepover of the V tool that is of any use, mm.
const LEAST_STEPOVER: f64 = 0.02;

/// The largest stepover of the V tool on a floor. Between its passes it
/// leaves ridges, at corners of the passes up to `(stepover − Rt) / tan α`
/// high. They must not be higher than the gap over that floor, or the plug
/// stands on them and does not get to its depth.
pub fn most_stepover(fit: &Fit) -> f64 {
    fit.tip + fit.glue_gap.min(fit.surface_gap) * fit.tan
}

/// What a field of a message starts with, before the key of `[[inlay]]`.
const FIELD: &str = "inlay";

fn err(code: &str, field: &str, m: impl Into<String>) -> Diagnostic {
    Diagnostic::error(code, m).at(&format!("{FIELD}.{field}"))
}

/// Length for a message: at most 3 digits after the point.
fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What keeps both halves of `i` from being cut, known without its curves.
/// Empty for an inlay that can be divided.
pub fn errors(p: &Project, tools: &ToolStore, i: &Inlay) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let name = i.title();
    let art = p.artwork(&i.artwork);
    if art.is_none() {
        out.push(err(
            "inlay.artwork.missing",
            "artwork",
            format!(
                "the artwork `{}` of \"{name}\" is not in the project",
                i.artwork
            ),
        ));
    }
    for half in Half::ALL {
        let Some(s) = &i.half(half).setup else {
            continue;
        };
        // A Setup with an error stops its own half by itself.
        let sheet = resolve_setup(p, s).is_ok_and(|r| r.kind == SetupKind::Sheet);
        if !sheet {
            out.push(err(
                "inlay.setup.kind",
                setup_key(half),
                format!(
                    "the {} of \"{name}\" is on Setup `{s}`, which is no Sheet",
                    half.as_str()
                ),
            ));
        } else if half == Half::Pocket
            && let Some(a) = art
            && p.setup(s).is_none_or(|s| s.placed(&i.artwork).is_none())
        {
            out.push(err(
                "inlay.artwork.unplaced",
                "pocket.setup",
                format!(
                    "{} is not on the Sheet of the pocket: place it there",
                    crate::artwork::title(a)
                ),
            ));
        }
    }
    let numbers = numbers(i);
    let sound = numbers.is_empty();
    out.extend(numbers);
    let tool = tools.get(&i.tool);
    match tool {
        None => out.push(err(
            "inlay.tool.missing",
            "tool",
            match i.tool.as_str() {
                "" => format!("\"{name}\" has no V tool"),
                t => format!("the V tool `{t}` of \"{name}\" is not in any loaded tool library"),
            },
        )),
        Some(t) if t.shape != ToolShape::V || t.v_angle().is_none() => {
            out.push(err(
                "inlay.tool.shape",
                "tool",
                format!(
                    "\"{name}\" needs a V tool with its angle, and `{}` is none",
                    t.id
                ),
            ));
        }
        Some(t) => {
            // Those of every V-carving, like a tip that is round.
            let tp = carve(i, "", i.artwork.clone(), None);
            let all = validate(&tp, &ValidateCx::new(Some(t)));
            let own = all
                .into_iter()
                .filter(|d| d.is_error() && d.field.as_deref() == Some("tool"));
            out.extend(own.map(|d| Diagnostic {
                toolpath: None,
                field: Some(format!("{FIELD}.tool")),
                ..d
            }));
        }
    }
    for e in &i.clear_tools {
        let id = tool_of(e);
        match tools.get(id) {
            None => out.push(err(
                "inlay.clear_tools.missing",
                "clear_tools",
                format!(
                    "the tool `{id}`, which clears the floors of \"{name}\", is not in any loaded \
                     tool library"
                ),
            )),
            Some(t) if !matches!(t.shape, ToolShape::Flat | ToolShape::Bull) => out.push(err(
                "inlay.clear_tools.shape",
                "clear_tools",
                format!(
                    "`{id}` cannot clear the floors of \"{name}\": they are flat, and need an end \
                     mill with a flat end"
                ),
            )),
            Some(_) => {}
        }
    }
    if let (true, Some(t), Some(f)) = (sound, tool, fit(i, tools)) {
        out.extend(sizes(p, tools, i, t, &f));
    }
    out
}

/// The numbers of `i` that no tool and no sheet makes right.
pub(crate) fn numbers(i: &Inlay) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    match i.pocket_depth {
        None => out.push(err(
            "inlay.pocket_depth.missing",
            "pocket_depth",
            format!("give the depth of the pocket of \"{}\"", i.title()),
        )),
        Some(d) if !(d.v > 0.0 && d.v.is_finite()) => out.push(err(
            "inlay.pocket_depth.range",
            "pocket_depth",
            format!("the depth of the pocket must be above 0, not {}", d.v),
        )),
        Some(d) if i.glue_gap.v >= d.v => out.push(err(
            "inlay.glue_gap.range",
            "glue_gap",
            format!(
                "the glue gap, {} mm, must be less than the depth of the pocket, {} mm: the plug \
                 would not reach into it",
                mm(i.glue_gap.v),
                mm(d.v)
            ),
        )),
        Some(_) => {}
    }
    if !(i.glue_gap.v >= 0.0 && i.glue_gap.v.is_finite()) {
        out.push(err(
            "inlay.glue_gap.range",
            "glue_gap",
            format!(
                "the glue gap must not be below 0, and it is {}",
                i.glue_gap.v
            ),
        ));
    }
    if !(i.surface_gap.v >= 0.0 && i.surface_gap.v.is_finite()) {
        out.push(err(
            "inlay.surface_gap.range",
            "surface_gap",
            format!(
                "the gap between the sheets must not be below 0, and it is {}",
                i.surface_gap.v
            ),
        ));
    }
    let b = i.border.v;
    if !(b > 0.0 && b.is_finite()) {
        out.push(err(
            "inlay.border.range",
            "border",
            format!("the border round the plug must be above 0, not {b}"),
        ));
    }
    let place = [i.plug.at[0], i.plug.at[1], i.plug.turn];
    if place.iter().any(|n| !n.v.is_finite()) {
        out.push(err(
            "inlay.plug.place",
            "plug.at",
            "the place of the plug is no number",
        ));
    }
    out
}

/// The depths of `i` against its V tool `t`, its sheets and its border.
fn sizes(p: &Project, tools: &ToolStore, i: &Inlay, t: &Tool, f: &Fit) -> Vec<Diagnostic> {
    // The cone up to the last bit of a depth that is typed to fit.
    const SLACK: f64 = 1e-9;
    let mut out = Vec::new();
    let name = i.title();
    let deep = |half: Half| match half {
        Half::Pocket => f.pocket_depth,
        Half::Plug => f.plug_depth(),
    };
    let most = deep(Half::Pocket).max(deep(Half::Plug));
    let which = if deep(Half::Plug) > deep(Half::Pocket) {
        Half::Plug
    } else {
        Half::Pocket
    };
    if let Some(h) = t.cone_height()
        && most > h + SLACK
    {
        out.push(err(
            "inlay.tool.cone",
            "pocket_depth",
            format!(
                "the {} of \"{name}\" is {} mm deep, and the cone of the V tool is {} mm high: \
                 the shank would cut the walls. Take a larger V tool, or a smaller depth",
                which.as_str(),
                mm(most),
                mm(h)
            ),
        ));
    }
    if let Some(l) = t.flute_length
        && most > l + SLACK
    {
        out.push(err(
            "inlay.tool.flute",
            "pocket_depth",
            format!(
                "the {} of \"{name}\" is {} mm deep, and the flutes of the V tool are {} mm long",
                which.as_str(),
                mm(most),
                mm(l)
            ),
        ));
    }
    for half in Half::ALL {
        let Some(s) = &i.half(half).setup else {
            continue;
        };
        let size = resolve_setup(p, s).ok().and_then(|r| r.sheet);
        let Some([_, _, thick]) = size.and_then(|s| s.mm()) else {
            continue;
        };
        if deep(half) >= thick {
            out.push(err(
                "inlay.sheet.thin",
                "pocket_depth",
                format!(
                    "the {} of \"{name}\" needs {} mm, and its sheet is {} mm thick: nothing \
                     would be left under it",
                    half.as_str(),
                    mm(deep(half)),
                    mm(thick)
                ),
            ));
        }
    }
    let step = most_stepover(f);
    if step < LEAST_STEPOVER {
        let least = (LEAST_STEPOVER - f.tip) / f.tan;
        let (key, what, v) = if f.glue_gap <= f.surface_gap {
            ("glue_gap", "the glue gap", f.glue_gap)
        } else {
            ("surface_gap", "the gap between the sheets", f.surface_gap)
        };
        out.push(err(
            "inlay.gap.small",
            key,
            format!(
                "{what} is {} mm. The point of the V tool leaves ridges on the floor, and the \
                 plug would stand on them: give a gap of {} mm or more, or take a V tool with a \
                 flat tip",
                mm(v),
                mm((least * 1000.0).ceil() / 1000.0)
            ),
        ));
    } else if let Some(typed) = i.stepover
        && typed.v > step + SLACK
    {
        out.push(err(
            "inlay.stepover.ridges",
            "stepover",
            format!(
                "with a stepover of {} mm the V tool leaves ridges on the floor that are higher \
                 than the gap over it, and the plug would stand on them. The most is {} mm",
                mm(typed.v),
                mm((step * 1000.0).floor() / 1000.0)
            ),
        ));
    }
    let need = least_border(i, f, tools);
    // A floor as narrow as the tool is no floor.
    if i.border.v <= need + SLACK {
        out.push(err(
            "inlay.border.small",
            "border",
            format!(
                "the border round the plug of \"{name}\" is {} mm, and it must be more than {} \
                 mm: that is where the widest tool goes round the plug",
                mm(i.border.v),
                mm(need)
            ),
        ));
    }
    out
}

/// Whether the artwork `lying` has a closed shape, which an inlay needs.
pub fn has_shape(lying: &Arc<Lying>) -> bool {
    let i = Inlay::new("", "", &lying.artwork, "");
    let tp = carve(&i, "", lying.artwork.clone(), None);
    let taken = crate::artwork::picked(std::slice::from_ref(lying), &tp).geometry;
    artwork_region(&taken, &tp.params, SHAPE_TOL).is_some()
}

/// How exactly [`has_shape`] looks, mm.
const SHAPE_TOL: f64 = 0.05;

/// The V-carving `id` of `artwork` for `i`, `deep` below the surface.
fn carve(i: &Inlay, id: &str, artwork: String, deep: Option<f64>) -> Toolpath {
    let mut tp = Toolpath::new(id, "", ToolpathTypeId::Engrave, &i.tool);
    let pick = PValue::Selection(vec![Sel::artwork(&artwork, None)]);
    set(&mut tp, "geometry.drive_curves", Some(pick));
    let num = |x| Some(PValue::Num(Num::float(x)));
    if let Some(d) = deep {
        set(&mut tp, "passes.max_depth", num(d));
    }
    for (path, v) in [
        ("tool_params.spindle_rpm", i.spindle_rpm),
        ("tool_params.feed.cut", i.feed),
        ("passes.step_down", i.step_down),
        ("passes.stepover", i.stepover),
    ] {
        if let Some(v) = v {
            set(&mut tp, path, Some(PValue::Num(v)));
        }
    }
    tp
}

/// The values of `i` as those of a V-carving with tools that clear its flat
/// areas, with the id of the inlay: what a window shows and edits them as.
pub fn as_vcarving(i: &Inlay) -> Toolpath {
    let mut tp = carve(i, &i.id, i.artwork.clone(), i.pocket_depth.map(|d| d.v));
    tp.name.clone_from(&i.name);
    if !i.clear_tools.is_empty() {
        let list = PValue::Tables(i.clear_tools.clone());
        set(&mut tp, FLAT_TOOLS, Some(list));
    }
    tp
}

/// The toolpaths of the `half` of `i`, in their order: the tools that clear
/// its floor, the V tool, and for a plug that is cut with a flat tip the ridge
/// pass. One toolpath with the errors when there are any.
pub(crate) fn parts(
    p: &Project,
    tools: &ToolStore,
    i: &Inlay,
    half: Half,
) -> Vec<(Toolpath, Part)> {
    let row = half_id(&i.id, half);
    let id = |n: usize| format!("{row}{PART}{n}");
    let name = |what: &str| format!("{}, {}, {what}", i.title(), half.as_str());
    let enabled = (!i.half(half).enabled).then_some(false);
    let v_name = tools.get(&i.tool).map_or("V tool", tool_name);
    let whole = |number: usize, of: usize| Part {
        plan: i.id.clone(),
        number,
        of,
        ..Part::default()
    };
    let mut found = errors(p, tools, i);
    let fit = match fit(i, tools) {
        Some(f) if found.is_empty() => f,
        _ => {
            if found.is_empty() {
                // Not expected: a half is never left out without a word.
                let m = format!("the V tool of \"{}\" cannot cut an inlay", i.title());
                found.push(err("inlay.tool.shape", "tool", m));
            }
            let mut tp = carve(i, &id(1), artwork_of(i, half), None);
            tp.name = name(v_name);
            tp.enabled = enabled;
            let part = Part {
                errors: found.into_iter().map(|d| d.on(&tp.id)).collect(),
                ..whole(1, 1)
            };
            return vec![(tp, part)];
        }
    };
    let cut = |step| InlayCut {
        fit,
        step,
        border: i.border.v,
        cleared: !i.clear_tools.is_empty(),
    };
    let (step, deep, foot) = match half {
        Half::Pocket => (Step::Pocket, fit.pocket_depth, fit.pocket_depth * fit.tan),
        Half::Plug => (Step::Plug, fit.plug_depth(), fit.surface_gap * fit.tan),
    };
    let ridge = half == Half::Plug && fit.tip > 0.0;
    let mills: &[ParamMap] = &i.clear_tools;
    let of = mills.len() + 1 + usize::from(ridge);
    let previous = || Some(PValue::Enum("previous".into()));

    let mut v = carve(i, &id(mills.len() + 1), artwork_of(i, half), Some(deep));
    if i.stepover.is_none()
        && let Some(tool) = tools.get(&i.tool)
    {
        let most = most_stepover(&fit);
        let usual = resolve(&v.params, tool, None).engrave().map(|e| e.stepover);
        if usual.is_none_or(|u| u > most) {
            let step = PValue::Num(Num::float(most));
            set(&mut v, "passes.stepover", Some(step));
        }
    }
    v.name = name(v_name);
    v.enabled = enabled;
    if !mills.is_empty() {
        set(&mut v, "geometry.rest_from", previous());
    }
    let mut base = clearing(&v, deep, foot);
    base.id = row.clone();
    base.name = format!("{}, {}", i.title(), half.as_str());
    let sizes: Vec<Option<f64>> = (mills.iter())
        .map(|e| tools.get(tool_of(e)).map(|x| x.diameter))
        .collect();
    let mut out = Vec::new();
    for (k, e) in mills.iter().enumerate() {
        let mut tp = with_tool(&base, e, k + 1, tools);
        set(&mut tp, "geometry.rest_from", previous().filter(|_| k > 0));
        let notes = crate::plan::order_note(&sizes, k, &format!("{FIELD}.clear_tools"), &tp.id);
        let part = Part {
            flat_of: Some(v.clone()),
            inlay: Some(cut(step)),
            notes: notes.into_iter().collect(),
            ..whole(k + 1, of)
        };
        out.push((tp, part));
    }
    let part = Part {
        inlay: Some(cut(step)),
        ..whole(mills.len() + 1, of)
    };
    out.push((v, part));
    if ridge {
        let face = Some(fit.face());
        let mut tp = carve(i, &id(of), artwork_of(i, half), face);
        tp.name = format!("{}, ridges", name(v_name));
        tp.enabled = enabled;
        // It has no floor.
        set(&mut tp, "passes.clear_flat", Some(PValue::Bool(false)));
        let part = Part {
            inlay: Some(cut(Step::Ridge)),
            ..whole(of, of)
        };
        out.push((tp, part));
    }
    out
}

/// The warnings about halves of `p` that are on no Sheet, each with the half
/// that is missing.
pub fn missing(p: &Project) -> Vec<(String, Diagnostic)> {
    let one = |i: &Inlay, half: Half| {
        let hint = match i.half(half.other()).setup {
            Some(_) => ": it takes a place on a Sheet",
            None => "",
        };
        let d = Diagnostic::warning(
            "inlay.half.missing",
            format!(
                "the {} of \"{}\" is on no Sheet, so nothing cuts it{hint}",
                half.as_str(),
                i.title()
            ),
        );
        (
            half_id(&i.id, half),
            d.at(&format!("{FIELD}.{}", setup_key(half))),
        )
    };
    (p.inlays.iter())
        .flat_map(|i| Half::ALL.map(|h| (i, h)))
        .filter(|(i, h)| i.half(*h).setup.is_none())
        .map(|(i, h)| one(i, h))
        .collect()
}
