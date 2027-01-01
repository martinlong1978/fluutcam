// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parameter validation (D15 §1.7, §2–§5). One function per rule group;
//! every code has a passing and a failing test. Rules that need geometry
//! (chains, closed regions, face kinds) run at calculation start in
//! `fluut-cam` and keep the `cam.` prefix, except where D15 gives them a
//! `param.` code.

use crate::diag::Diagnostic;
use crate::params::{Group, PValue, Params, ToolpathTypeId};
use crate::project::{SetupKind, TOOL_LIST, Toolpath};
use crate::resolve::{
    Compensation, LeadKind, Lines, Pattern, RampKind, ResolvedHeights, ResolvedParams, Side,
    TabMode, WallPass, control_lead_min, resolve, takes_rough_stepover,
};
use crate::sheet;
use crate::tools::{Tool, ToolShape, ToolStore};

/// Machine limits used by the machine rules (spec 02 §2.3).
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct MachineLimits {
    pub rpm: (f64, f64),
    pub max_cut_feed: f64,
}

/// What the resolved post can do (D10).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct PostCaps {
    pub cutter_comp: bool,
    pub coolant: bool,
    /// Helices are posted as helices (else linearized).
    pub helix: bool,
    /// Canned cycles the post emits natively (D10 §5).
    pub cycles: CycleSet,
}

/// A set of canned cycle names: `drill`, `spot`, `peck`, `chip_break`,
/// `tap`, `ream`, `bore` (spec 05 §5.5).
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct CycleSet(u8);

impl CycleSet {
    pub const NAMES: [&'static str; 7] =
        ["drill", "spot", "peck", "chip_break", "tap", "ream", "bore"];

    /// The set of the known names in `names`; others are ignored.
    pub fn of(names: &[&str]) -> CycleSet {
        let mut bits = 0;
        for (i, n) in CycleSet::NAMES.iter().enumerate() {
            if names.contains(n) {
                bits |= 1 << i;
            }
        }
        CycleSet(bits)
    }

    pub fn contains(self, name: &str) -> bool {
        CycleSet::NAMES
            .iter()
            .position(|n| *n == name)
            .is_some_and(|i| self.0 & (1 << i) != 0)
    }
}

/// Inputs beyond the parameters. Rules whose input is `None` are skipped.
#[derive(Copy, Clone, Debug)]
pub struct ValidateCx<'a> {
    pub tool: Option<&'a Tool>,
    /// Why there is no tool, where its library has an error.
    pub tool_problem: Option<&'a str>,
    pub material: Option<&'a str>,
    pub setup_kind: SetupKind,
    pub heights: Option<&'a ResolvedHeights>,
    pub stock_bottom: Option<f64>,
    pub machine: Option<&'a MachineLimits>,
    pub post: Option<&'a PostCaps>,
}

impl<'a> ValidateCx<'a> {
    pub fn new(tool: Option<&'a Tool>) -> ValidateCx<'a> {
        ValidateCx {
            tool,
            tool_problem: None,
            material: None,
            setup_kind: SetupKind::ThreeAxis,
            heights: None,
            stock_bottom: None,
            machine: None,
            post: None,
        }
    }

    /// The tool `r` of `tools`, or why its library cannot be used.
    pub fn of(tools: &'a ToolStore, r: &str) -> ValidateCx<'a> {
        ValidateCx {
            tool_problem: tools.problem(r),
            ..ValidateCx::new(tools.get(r))
        }
    }
}

/// The settings of a toolpath that belong to one tool. With a list, each
/// tool has its own from its preset or its entry.
fn of_one_tool(p: &Params) -> Vec<String> {
    let mut out = Vec::new();
    let mut of = |g: Group, keys: &[&str]| {
        let set = p.group(g).iter().filter(|(k, _)| keys.contains(k));
        out.extend(set.map(|(k, _)| format!("{}.{k}", g.key())));
    };
    of(Group::ToolParams, &["spindle_rpm", "feed"]);
    of(Group::Passes, &["stepover", "step_down"]);
    out
}

/// What is wrong with the list of tools of `tp` as a whole. Without an error
/// it can be divided into a toolpath for each tool (D19 §4.2), which are
/// validated one by one. Empty for a toolpath without a list.
pub fn tool_list(tp: &Toolpath) -> Vec<Diagnostic> {
    let Some(list) = tp.tool_list() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if tp.kind() == ToolpathTypeId::Engrave {
        // The list is beside the tool, and the settings are those of the
        // tool. `engrave` below has the rules.
        return out;
    }
    if list.is_empty() {
        let d = Diagnostic::error("param.tools.empty", "the list of tools is empty");
        out.push(d.at(TOOL_LIST));
    }
    if !tp.tool.is_empty() {
        out.push(
            Diagnostic::error(
                "param.tools.single",
                "the toolpath has a tool and a list of tools: keep one of them",
            )
            .at("tool"),
        );
    }
    for field in of_one_tool(&tp.params) {
        out.push(
            Diagnostic::error(
                "param.tools.value",
                format!(
                    "`{field}` is for one tool, and the toolpath has a list of tools: take it \
                     out, and set it for each tool in the list"
                ),
            )
            .at(&field),
        );
    }
    tag(out, tp)
}

/// Validates one toolpath. The diagnostics carry the toolpath id. Of one
/// with a list of tools in the place of its tool, only the list
/// ([`tool_list`]): the rest is validated in its parts.
pub fn validate(tp: &Toolpath, cx: &ValidateCx) -> Vec<Diagnostic> {
    if tp.tool_list().is_some() && tp.kind() != ToolpathTypeId::Engrave {
        return tool_list(tp);
    }
    let mut out = Vec::new();
    if tp.kind() == ToolpathTypeId::ManualNc {
        manual_nc(tp, &mut out);
        return tag(out, tp);
    }
    let Some(tool) = cx.tool else {
        out.push(
            Diagnostic::error(
                "param.tool.missing",
                if tp.tool.is_empty() {
                    "the toolpath has no tool".to_owned()
                } else if let Some(why) = cx.tool_problem {
                    format!(
                        "the library of the tool `{}` cannot be used: {why}",
                        tp.tool
                    )
                } else {
                    format!("tool `{}` is not in any loaded tool library", tp.tool)
                },
            )
            .at("tool"),
        );
        return tag(out, tp);
    };
    if tool.diameter.is_nan() || tool.diameter <= 0.0 {
        out.push(
            Diagnostic::error("param.tool.diameter", "the tool diameter must be above 0")
                .at("tool"),
        );
        return tag(out, tp);
    }
    let r = resolve(&tp.params, tool, cx.material);
    let mut v = V {
        out: &mut out,
        p: &tp.params,
        r: &r,
        tool,
        cx,
    };
    v.item();
    v.tool_group();
    v.geometry();
    v.heights();
    v.passes();
    v.linking();
    match tp.kind() {
        ToolpathTypeId::Contour2d => v.contour(),
        ToolpathTypeId::Pocket2d => v.pocket(),
        ToolpathTypeId::Parallel => v.parallel(),
        ToolpathTypeId::Face => v.face(),
        ToolpathTypeId::Trace => v.trace(),
        ToolpathTypeId::Chamfer2d => v.chamfer(),
        ToolpathTypeId::Bore => v.bore(),
        ToolpathTypeId::Drill => v.drill(),
        ToolpathTypeId::OptimisedLoad2d => v.optimised_load_2d(),
        ToolpathTypeId::Engrave => v.engrave(),
        ToolpathTypeId::Contour => v.contour3d(),
        ToolpathTypeId::Horizontal => v.horizontal(),
        ToolpathTypeId::Spiral => v.spiral(),
        ToolpathTypeId::Scallop => v.scallop(),
        ToolpathTypeId::SteepAndShallow => v.steep_and_shallow(),
        ToolpathTypeId::OptimisedLoad3d => v.optimised_load_3d(),
        ToolpathTypeId::Pocket3d => {}
        ToolpathTypeId::RotaryRough => v.rotary_rough(),
        ToolpathTypeId::RotaryAlongX => v.rotary_along_x(),
        ToolpathTypeId::RotaryAroundA => v.rotary_around_a(),
        ToolpathTypeId::RotarySpiral => v.rotary_spiral(),
        ToolpathTypeId::ManualNc => {}
    }
    tag(out, tp)
}

/// `manual_nc` has no tool and no geometry (D15b §7). The post rule
/// `param.manual_nc.post` is checked at post time.
fn manual_nc(tp: &Toolpath, out: &mut Vec<Diagnostic>) {
    let kind = match tp.params.get("passes.kind") {
        Some(PValue::Enum(s)) => s.as_str(),
        _ => "optional_stop",
    };
    let text = match tp.params.get("passes.text") {
        Some(PValue::Enum(t)) => Some(t.as_str()),
        _ => None,
    };
    if matches!(kind, "comment" | "pass_through") && text.is_none_or(str::is_empty) {
        out.push(
            Diagnostic::error(
                "param.manual_nc.text.required",
                format!("a `{kind}` item needs a text"),
            )
            .at("passes.text"),
        );
    }
    if kind == "dwell" && text.is_some() {
        out.push(
            Diagnostic::warning(
                "param.manual_nc.text.unused",
                "the text of a dwell is ignored",
            )
            .at("passes.text"),
        );
    }
    let dwell = tp
        .params
        .get("passes.dwell_s")
        .and_then(PValue::num)
        .unwrap_or(1.0);
    if dwell <= 0.0 {
        out.push(
            Diagnostic::error(
                "param.manual_nc.dwell.range",
                format!("dwell {dwell} s must be above 0"),
            )
            .at("passes.dwell_s"),
        );
    }
}

fn tag(out: Vec<Diagnostic>, tp: &Toolpath) -> Vec<Diagnostic> {
    out.into_iter().map(|d| d.on(&tp.id)).collect()
}

/// A calculated length for a message.
fn short(v: f64) -> f64 {
    (v * 1e3).round() / 1e3
}

struct V<'a, 'b> {
    out: &'b mut Vec<Diagnostic>,
    p: &'a Params,
    r: &'a ResolvedParams,
    tool: &'a Tool,
    cx: &'a ValidateCx<'a>,
}

impl V<'_, '_> {
    fn e(&mut self, code: &str, field: &str, msg: String) {
        self.out.push(Diagnostic::error(code, msg).at(field));
    }

    fn w(&mut self, code: &str, field: &str, msg: String) {
        self.out.push(Diagnostic::warning(code, msg).at(field));
    }

    fn ty(&self) -> &'static str {
        self.r.kind.as_str()
    }

    /// Generic range rule `param.<scope>.<key>.range` for fields D15 gives a
    /// range but no code of its own.
    fn range(&mut self, scope: &str, field: &str, ok: bool, what: &str) {
        if !ok {
            let sub = field.split_once('.').map_or(field, |(_, k)| k);
            self.e(
                &format!("param.{scope}.{sub}.range"),
                field,
                format!("`{field}` must be {what}"),
            );
        }
    }

    fn required(&mut self, field: &str, v: Option<f64>) {
        if v.is_none() {
            self.e(
                "param.required",
                field,
                format!(
                    "`{field}` has no value and the tool has no preset for the Setup's material"
                ),
            );
        }
    }

    fn item(&mut self) {
        let kind = self.cx.setup_kind;
        let ty = self.r.kind;
        if let Some(why) = ty.not_in(kind) {
            if kind == SetupKind::Sheet {
                self.e(
                    "param.type.sheet",
                    "type",
                    format!("{ty} {why}. It does not run on a Sheet"),
                );
            } else {
                self.e(
                    "param.type.setup_kind",
                    "type",
                    format!("{ty} runs in {why} only"),
                );
            }
        } else if kind == SetupKind::Sheet {
            self.on_a_sheet();
        }
    }

    /// A drawing has no depth and no model (D19 §3.2, decision 12).
    fn on_a_sheet(&mut self) {
        if let Some(field) = sheet::missing_depth(self.p) {
            self.e(
                "param.sheet.depth",
                field,
                format!("give a depth in `{field}`: a drawing has none"),
            );
        }
        let wrong: Vec<(&str, String)> = (self.r.heights.rows().into_iter())
            .filter_map(|(field, h)| Some((field, h.named()?.to_owned())))
            // A default that the user has to replace is said above.
            .filter(|(field, r)| {
                sheet::HEIGHT_REFS_NOT_ON_A_SHEET.contains(&r.as_str()) && self.p.is_set(field)
            })
            .collect();
        for (field, r) in wrong {
            let why = if r == "work_zero" {
                "a new work zero must not change what is cut"
            } else {
                "a Sheet has no model"
            };
            self.e(
                "param.heights.reference.sheet",
                field,
                format!(
                    "`{r}` cannot be used on a Sheet: {why}. Use `stock_top` or `stock_bottom`, \
                     the top and the underside of the sheet"
                ),
            );
        }
        for (field, _) in self.r.heights.tied() {
            self.e(
                "param.heights.reference.sheet",
                field,
                "a height on a Sheet cannot be tied to a face, an edge or a corner: a Sheet has \
                 no model. Use `stock_top` or `stock_bottom`, the top and the underside of the \
                 sheet"
                    .into(),
            );
        }
    }

    fn tool_group(&mut self) {
        let t = &self.r.tool;
        self.required("tool_params.spindle_rpm", t.spindle_rpm);
        self.required("tool_params.feed.cut", t.feed.cut);
        self.required("tool_params.feed.plunge", t.feed.plunge);
        let feeds = [
            ("cut", t.feed.cut),
            ("plunge", t.feed.plunge),
            ("ramp", t.feed.ramp),
            ("lead_in", t.feed.lead_in),
            ("lead_out", t.feed.lead_out),
            ("transition", t.feed.transition),
        ];
        if let Some(rpm) = t.spindle_rpm {
            self.range(
                "tool_params",
                "tool_params.spindle_rpm",
                rpm > 0.0,
                "above 0",
            );
        }
        for (k, f) in feeds {
            if let Some(f) = f {
                self.range(
                    "tool_params",
                    &format!("tool_params.feed.{k}"),
                    f > 0.0,
                    "above 0",
                );
            }
        }
        if let Some(m) = self.cx.machine {
            if let Some(rpm) = t.spindle_rpm
                && (rpm < m.rpm.0 || rpm > m.rpm.1)
            {
                self.w(
                    "param.tool_params.spindle_rpm.machine_range",
                    "tool_params.spindle_rpm",
                    format!(
                        "spindle speed {rpm} is outside the machine's range {} to {}",
                        m.rpm.0, m.rpm.1
                    ),
                );
            }
            for (k, f) in feeds {
                if let Some(f) = f
                    && f > m.max_cut_feed
                {
                    self.w(
                        "param.tool_params.feed.machine_max",
                        &format!("tool_params.feed.{k}"),
                        format!("feed {f} is above the machine's maximum {}", m.max_cut_feed),
                    );
                }
            }
        }
        if let Some(post) = self.cx.post
            && t.coolant != crate::resolve::Coolant::Off
            && !post.coolant
        {
            self.w(
                "param.tool_params.coolant.unsupported",
                "tool_params.coolant",
                "the post has no coolant_on block, so coolant is not switched on".into(),
            );
        }
    }

    fn geometry(&mut self) {
        let g = &self.r.geometry;
        let two_d = matches!(
            self.r.kind,
            ToolpathTypeId::Contour2d
                | ToolpathTypeId::Pocket2d
                | ToolpathTypeId::OptimisedLoad2d
                | ToolpathTypeId::Engrave
                | ToolpathTypeId::Trace
                | ToolpathTypeId::Chamfer2d
                | ToolpathTypeId::Bore
                | ToolpathTypeId::Drill
        );
        // A hole filter selects holes by itself (D15b §1.5).
        if two_d
            && g.drive_curves.is_empty()
            && g.drive_faces.is_empty()
            && g.hole_diameter.is_none()
        {
            self.e(
                "param.geometry.drive.empty",
                "geometry.drive_curves",
                "select drive curves or drive faces".into(),
            );
        }
        let sets: [(&str, &[crate::params::Sel]); 3] = [
            ("drive_faces", &g.drive_faces),
            ("check_faces", g.check_faces.as_deref().unwrap_or(&[])),
            ("excluded_faces", &g.excluded_faces),
        ];
        'outer: for i in 0..3 {
            for j in i + 1..3 {
                if let Some(s) = sets[i].1.iter().find(|s| sets[j].1.contains(s)) {
                    self.e(
                        "param.geometry.overlap",
                        &format!("geometry.{}", sets[j].0),
                        format!("`{}` is in both {} and {}", s.id(), sets[i].0, sets[j].0),
                    );
                    break 'outer;
                }
            }
        }
        if let Some((lo, hi)) = g.hole_diameter {
            let ok = lo.is_none_or(|v| v >= 0.0)
                && hi.is_none_or(|v| v >= 0.0)
                && !matches!((lo, hi), (Some(a), Some(b)) if a > b);
            self.range("geometry", "geometry.hole_diameter", ok, "0 ≤ min ≤ max");
        }
    }

    fn heights(&mut self) {
        let h = &self.r.heights;
        let g = &self.r.geometry;
        if h.uses_selection()
            && g.drive_curves.is_empty()
            && g.drive_faces.is_empty()
            && g.hole_diameter.is_none()
        {
            self.e(
                "param.heights.reference.empty",
                "heights",
                "a height refers to the selection, but the drive selection is empty".into(),
            );
        }
        if self.cx.setup_kind == SetupKind::Rotary {
            for (field, _) in self.r.heights.tied() {
                self.e(
                    "param.heights.pick.rotary",
                    field,
                    "a height in a rotary Setup is a radius from the rotary axis, and cannot be \
                     tied to a face, an edge or a corner. Choose another reference"
                        .into(),
                );
            }
        }
        let Some(z) = self.cx.heights.copied() else {
            return;
        };
        let on_sheet = self.cx.setup_kind == SetupKind::Sheet;
        if on_sheet && sheet::missing_depth(self.p).is_some() {
            // The bottom is a default that says nothing: a second error on
            // it would only hide the first.
            return;
        }
        // In `trace` curve mode the heights do not set the cut depth.
        let curve_mode = self
            .r
            .trace()
            .is_some_and(|t| t.depth_mode == crate::resolve::DepthMode::Curve);
        // Types without `bottom` check clearance ≥ retract ≥ feed ≥ top only.
        let has_bottom = Params::meta(self.r.kind, "heights.bottom").is_some();
        let top_ok = if !has_bottom {
            true
        } else if self.r.kind.follows_surface() || curve_mode {
            z.top >= z.bottom
        } else {
            z.top > z.bottom
        };
        if !(z.clearance >= z.retract && z.retract >= z.feed && z.feed >= z.top && top_ok) {
            self.e(
                "param.heights.order",
                "heights",
                format!(
                    "heights must satisfy clearance ≥ retract ≥ feed ≥ top {} bottom \
                     (now {} / {} / {} / {} / {})",
                    if self.r.kind.follows_surface() {
                        "≥"
                    } else {
                        ">"
                    },
                    z.clearance,
                    z.retract,
                    z.feed,
                    z.top,
                    z.bottom
                ),
            );
        }
        if self.cx.setup_kind == SetupKind::Rotary {
            // Heights are radii (D15b §1.3).
            if has_bottom && z.bottom < 0.0 {
                self.w(
                    "param.heights.below_axis",
                    "heights.bottom",
                    format!(
                        "bottom radius {} is below the rotary axis and is taken as 0",
                        z.bottom
                    ),
                );
            }
        } else if let Some(sb) = self.cx.stock_bottom
            // A Sheet has its own limit, on the finished path (D19 decision 11).
            && !on_sheet
            && has_bottom
            && z.bottom < sb
        {
            self.w(
                "param.heights.below_stock",
                "heights.bottom",
                format!(
                    "bottom {} is below the stock bottom {sb}: the tool cuts the fixture",
                    z.bottom
                ),
            );
        }
    }

    fn passes(&mut self) {
        let p = &self.r.passes;
        let tol = p.machining_tolerance;
        if tol < 1e-4 {
            self.e(
                "param.passes.machining_tolerance.min",
                "passes.machining_tolerance",
                format!("machining tolerance {tol} is below 0.0001 mm"),
            );
        } else if tol > 0.1 {
            self.w(
                "param.passes.machining_tolerance.coarse",
                "passes.machining_tolerance",
                format!("machining tolerance {tol} mm is coarse"),
            );
        }
        if let Some(m) = p.max_segment_length {
            if m <= 0.0 {
                self.range("passes", "passes.max_segment_length", false, "above 0");
            } else if m < 10.0 * tol {
                self.w(
                    "param.passes.max_segment_length.short",
                    "passes.max_segment_length",
                    format!("segments capped at {m} mm make very long output"),
                );
            }
        }
        let stl = p.stock_to_leave;
        // 3-D finishing and rotary types offset along the surface normal
        // (D15b §1.7).
        let two_d = !self.r.kind.follows_surface() && !self.r.kind.is_rotary();
        let (bad, bound) = if two_d {
            (stl <= -self.tool.radius(), "−R")
        } else {
            let r = self.tool.corner_radius();
            (
                if r > 0.0 { stl <= -r } else { stl < 0.0 },
                "−r (corner radius)",
            )
        };
        if bad {
            self.e(
                "param.passes.stock_to_leave.range",
                "passes.stock_to_leave",
                format!("stock to leave {stl} is at or below {bound} for this tool"),
            );
        } else if stl < 0.0 {
            self.w(
                "param.passes.stock_to_leave.negative",
                "passes.stock_to_leave",
                format!("stock to leave {stl} is negative: the cut goes past the model"),
            );
        }
        if self.p.get("passes.stock_to_leave_axial").is_some() || two_d {
            self.range(
                "passes",
                "passes.stock_to_leave_axial",
                p.stock_to_leave_axial >= 0.0,
                "0 or more",
            );
        }
        if let Some(s) = self.r.stepover() {
            let d = self.tool.diameter;
            if s <= 0.0 {
                self.range("passes", "passes.stepover", false, "above 0");
            } else if s > d {
                self.e(
                    "param.passes.stepover.max",
                    "passes.stepover",
                    format!("stepover {s} is more than the tool diameter {d}"),
                );
            } else if matches!(self.tool.shape, ToolShape::Flat | ToolShape::Bull)
                && s > d - 2.0 * self.tool.corner_radius()
            {
                self.w(
                    "param.passes.stepover.flat_width",
                    "passes.stepover",
                    format!(
                        "stepover {s} is wider than the flat of the tool: the floor keeps cusps"
                    ),
                );
            }
        }
        self.fine_for_roughing();
        if let Some(sd) = self.r.step_down() {
            if sd <= 0.0 {
                self.range("passes", "passes.step_down", false, "above 0");
            } else if let Some(fl) = self.tool.flute_length
                && sd > fl
            {
                self.w(
                    "param.passes.step_down.flute",
                    "passes.step_down",
                    format!("step-down {sd} is more than the flute length {fl}"),
                );
            }
        }
    }

    fn linking(&mut self) {
        let l = self.r.linking.clone();
        self.range(
            "linking",
            "linking.safety_distance",
            l.safety_distance >= 0.0,
            "0 or more",
        );
        for (k, lead) in [("lead_in", l.lead_in), ("lead_out", l.lead_out)] {
            if lead.kind == LeadKind::Arc && lead.radius <= 0.0 {
                self.e(
                    "param.linking.lead.radius",
                    &format!("linking.{k}.radius"),
                    format!("the arc {k} needs a radius above 0"),
                );
            }
            if lead.kind != LeadKind::None {
                self.range(
                    "linking",
                    &format!("linking.{k}.length"),
                    lead.length >= 0.0,
                    "0 or more",
                );
            }
        }
        let uses_ramp = Params::meta(self.r.kind, "linking.ramp").is_some();
        if uses_ramp {
            let a = l.ramp.angle_deg;
            if l.ramp.kind != RampKind::Plunge && !(a > 0.0 && a <= 90.0) {
                self.e(
                    "param.linking.ramp.angle",
                    "linking.ramp.angle_deg",
                    format!("ramp angle {a}° is outside (0, 90]"),
                );
            }
            if l.ramp.kind == RampKind::Helix {
                self.range(
                    "linking",
                    "linking.ramp.radius",
                    l.ramp.radius > 0.0,
                    "above 0",
                );
            }
            if l.ramp.kind == RampKind::Plunge && !self.tool.centre_cutting {
                self.w(
                    "param.linking.ramp.plunge_tool",
                    "linking.ramp.kind",
                    "the tool is not centre cutting and should not plunge".into(),
                );
            }
        }
    }

    /// With `control` compensation the program is the edge itself, and the
    /// control moves the tool aside on the straight part of the lead-in. So
    /// both leads must be long enough for that; without them the tool goes
    /// down, or up, on the edge (#156).
    fn control_leads(&mut self) {
        let r = self.tool.radius();
        let min = control_lead_min(r);
        let l = self.r.linking.clone();
        let mut leads = vec![("lead_in", "lead-in", l.lead_in)];
        // Left empty, the lead-out is the lead-in.
        if self.p.is_set("linking.lead_out") {
            leads.push(("lead_out", "lead-out", l.lead_out));
        }
        for (key, name, lead) in leads {
            let [at_kind, at_radius, at_length] =
                ["kind", "radius", "length"].map(|f| format!("linking.{key}.{f}"));
            if lead.kind == LeadKind::None {
                self.e(
                    "param.contour_2d.compensation.lead",
                    &at_kind,
                    format!(
                        "there is no {name}: with `control` compensation the tool would go {} \
                         on the edge and cut into the part by its radius; set the {name} to \
                         `arc` with a radius and a length of at least {min} mm, or the \
                         compensation to `computer`",
                        if key == "lead_in" { "down" } else { "up" }
                    ),
                );
                continue;
            }
            if lead.kind == LeadKind::Arc && lead.radius > 0.0 && lead.radius < min - 1e-9 {
                self.e(
                    "param.contour_2d.compensation.lead",
                    &at_radius,
                    format!(
                        "the radius of the {name} ({}) must be at least {min} mm with `control` \
                         compensation, more than the tool radius {r}: a control cannot take the \
                         tool round the inside of a smaller arc",
                        lead.radius
                    ),
                );
            }
            if lead.length < min - 1e-9 {
                self.e(
                    "param.contour_2d.compensation.lead",
                    &at_length,
                    format!(
                        "the straight part of the {name} ({}) must be at least {min} mm with \
                         `control` compensation, more than the tool radius {r}: the control \
                         moves the tool to the side of the path on it, and not on an arc",
                        lead.length
                    ),
                );
            } else if let Some(max) = self.r.passes.max_segment_length.filter(|m| *m > 0.0)
                && lead.length / (lead.length / max).ceil() < min - 1e-9
            {
                self.e(
                    "param.contour_2d.compensation.lead",
                    "passes.max_segment_length",
                    format!(
                        "the longest move ({max}) cuts the straight part of the {name} into \
                         pieces shorter than {min} mm, and with `control` compensation the \
                         control needs a first move longer than the tool radius"
                    ),
                );
            }
        }
    }

    fn contour(&mut self) {
        let Some(c) = self.r.contour().cloned() else {
            return;
        };
        let d = self.tool.diameter;
        if self.p.is_set("passes.step_down") && self.p.is_set("passes.depth_count") {
            self.e(
                "param.contour_2d.depths.both",
                "passes.depth_count",
                "set either step_down or depth_count, not both".into(),
            );
        }
        if c.depth_count.is_none() {
            self.required("passes.step_down", c.step_down);
        }
        if let Some(n) = c.depth_count {
            self.range("contour_2d", "passes.depth_count", n >= 1, "1 or more");
        }
        if let (Some(z), Some(fl)) = (self.cx.heights, self.tool.flute_length)
            && z.top - z.bottom > fl
        {
            self.w(
                "param.contour_2d.depth.flute",
                "heights.bottom",
                format!(
                    "the cut depth {} is more than the flute length {fl}",
                    z.top - z.bottom
                ),
            );
        }
        if c.compensation != Compensation::Computer {
            if c.side == Some(Side::On) {
                self.e(
                    "param.contour_2d.compensation.on",
                    "passes.compensation",
                    "controller compensation needs a side other than `on`".into(),
                );
            }
            if let Some(post) = self.cx.post
                && !post.cutter_comp
            {
                self.e(
                    "param.contour_2d.compensation.post",
                    "passes.compensation",
                    "the post has no cutter_comp blocks".into(),
                );
            }
        }
        if c.compensation == Compensation::Control {
            self.control_leads();
        }
        if c.compensation == Compensation::Wear {
            let li = self.r.linking.lead_in;
            let straight = if li.kind == LeadKind::None {
                0.0
            } else {
                li.length
            };
            if straight < self.tool.radius() {
                self.w(
                    "param.contour_2d.compensation.wear_lead",
                    "linking.lead_in.length",
                    format!(
                        "the straight part of the lead-in ({straight}) is shorter than the tool \
                         radius; most controls need a linear move to start compensation"
                    ),
                );
            }
        }
        self.range(
            "contour_2d",
            "passes.finishing_pass_count",
            (0..=10).contains(&c.finishing_pass_count),
            "0 to 10",
        );
        self.range(
            "contour_2d",
            "passes.spring_pass_count",
            (0..=5).contains(&c.spring_pass_count),
            "0 to 5",
        );
        if c.finishing_pass_count > 0 {
            if c.finishing_stepover > d {
                self.e(
                    "param.contour_2d.finishing_stepover.max",
                    "passes.finishing_stepover",
                    format!(
                        "finishing stepover {} is more than the tool diameter {d}",
                        c.finishing_stepover
                    ),
                );
            }
            self.range(
                "contour_2d",
                "passes.finishing_stepover",
                c.finishing_stepover > 0.0,
                "above 0",
            );
        }
        self.range(
            "contour_2d",
            "passes.last_pass_allowance",
            (0.0..=d).contains(&c.last_pass_allowance),
            "0 to the tool diameter",
        );
        let cut_depth = self.cx.heights.map(|z| z.top - z.bottom);
        self.range(
            "contour_2d",
            "passes.skin",
            c.skin >= 0.0 && cut_depth.is_none_or(|h| c.skin < h),
            "0 or more, and less than the cut depth",
        );
        let t = &c.tabs;
        if t.mode != TabMode::Off && c.skin > 0.0 {
            self.e(
                "param.contour_2d.tabs.skin",
                "passes.skin",
                "use tabs or a skin, not both".into(),
            );
        }
        if t.mode != TabMode::Off {
            // A tab is measured from the underside of the stock where the
            // cut goes past it.
            let stock_cut = self.cx.heights.map(|z| {
                let under = self.cx.stock_bottom;
                z.top - under.map_or(z.bottom, |u| z.bottom.max(u))
            });
            if let Some(cut) = stock_cut
                && t.height > cut
            {
                self.e(
                    "param.contour_2d.tabs.height",
                    "passes.tabs.height",
                    format!("tab height {} is more than the cut depth {cut}", t.height),
                );
            }
            self.range(
                "contour_2d",
                "passes.tabs.height",
                t.height > 0.0,
                "above 0",
            );
            self.range("contour_2d", "passes.tabs.width", t.width > 0.0, "above 0");
            self.range(
                "contour_2d",
                "passes.tabs.ramp_angle_deg",
                t.ramp_angle_deg > 0.0 && t.ramp_angle_deg <= 90.0,
                "in (0, 90]",
            );
            match t.mode {
                TabMode::Count => {
                    self.range("contour_2d", "passes.tabs.count", t.count >= 1, "1 or more");
                }
                TabMode::Distance => self.range(
                    "contour_2d",
                    "passes.tabs.distance",
                    t.distance > t.width,
                    "more than the tab width",
                ),
                TabMode::Points if t.points.is_empty() => self.e(
                    "param.contour_2d.tabs.points.empty",
                    "passes.tabs.points",
                    "tab mode `points` needs at least one point".into(),
                ),
                _ => {}
            }
        }
    }

    /// Says that a roughing or clearing toolpath with a ball or bull nose
    /// tool takes a stepover that is meant for finishing (#246): the
    /// preset's general one, below 15 % of the diameter. Roughing steps are
    /// 30 to 50 % of it and finishing steps 5 to 10 %. A typed value is what
    /// the user wants, and a larger one is never taken for them.
    fn fine_for_roughing(&mut self) {
        let (kind, shape) = (self.r.kind, self.tool.shape);
        let path = match kind {
            ToolpathTypeId::RotaryRough => "passes.stepover_x",
            _ => "passes.stepover",
        };
        if !matches!(shape, ToolShape::Ball | ToolShape::Bull)
            || !takes_rough_stepover(kind, shape)
            || self.p.is_set(path)
        {
            return;
        }
        let Some((material, preset)) = self
            .cx
            .material
            .and_then(|m| Some((m, self.tool.preset(Some(m))?)))
        else {
            return;
        };
        let d = self.tool.diameter;
        if preset.stepover_rough.is_none()
            && let Some(s) = preset.stepover
            && s > 0.0
            && s < 0.15 * d
        {
            let percent = (100.0 * s / d).round();
            self.w(
                "param.passes.stepover.fine_for_roughing",
                path,
                format!(
                    "stepover {s} mm is the general stepover of the tool's preset for \
                     {material}, {percent} % of the {d} mm tool: fine for roughing, and slow. \
                     The preset can hold a roughing stepover (`stepover_rough`)"
                ),
            );
        }
    }

    fn pocket(&mut self) {
        let Some(p) = self.r.pocket().cloned() else {
            return;
        };
        self.required("passes.stepover", p.stepover);
        self.required("passes.step_down", p.step_down);
        let (wa, r) = (p.wall_allowance, self.tool.radius());
        if !(0.0..=r).contains(&wa) {
            self.e(
                "param.pocket_2d.wall_allowance.range",
                "passes.wall_allowance",
                format!(
                    "wall allowance {wa} must be from 0 to the radius of the tool, {r}: the pass \
                     along the wall does not take more"
                ),
            );
        }
        if p.wall_pass == Some(WallPass::None) && p.pattern == Pattern::Offset && wa == 0.0 {
            self.e(
                "param.pocket_2d.wall_pass.offset",
                "passes.wall_pass",
                "the offset pattern cuts along the wall: use `raster` or give an allowance".into(),
            );
        }
        if !matches!(self.tool.shape, ToolShape::Flat | ToolShape::Bull) {
            self.w(
                "param.pocket_2d.tool_shape",
                "tool",
                "the tool is not flat or bull nosed: the floor will be scalloped".into(),
            );
        }
    }

    fn face(&mut self) {
        let Some(f) = self.r.face().cloned() else {
            return;
        };
        self.required("passes.stepover", f.stepover);
        self.required("passes.step_down", f.step_down);
        let r = self.tool.radius();
        if f.overlap < 0.0 {
            self.range("face", "passes.overlap", false, "0 or more");
        } else if f.overlap < r {
            self.w(
                "param.face.overlap.short",
                "passes.overlap",
                format!(
                    "overlap {} is less than the tool radius {r}: the tool does not clear the \
                     stock edge at the pass ends",
                    f.overlap
                ),
            );
        }
        if let Some(fs) = f.final_step_down {
            let over = f.step_down.is_some_and(|sd| fs > sd);
            if fs <= 0.0 || over {
                self.e(
                    "param.face.final_step_down.range",
                    "passes.final_step_down",
                    format!("final step-down {fs} must be above 0 and at most the step-down"),
                );
            }
        }
        if !matches!(self.tool.shape, ToolShape::Flat | ToolShape::Bull) {
            self.w(
                "param.face.tool_shape",
                "tool",
                "the tool is not flat or bull nosed: the face will be scalloped".into(),
            );
        }
    }

    /// The V tool of `engrave` and `chamfer_2d`: half-angle and tip radius,
    /// or `param.<type>.tool_shape` (D15b §1.9).
    fn v_tool(&mut self) -> Option<(f64, f64)> {
        let a = self.tool.v_angle();
        if a.is_none() {
            self.e(
                &format!("param.{}.tool_shape", self.ty()),
                "tool",
                format!(
                    "{} needs a V tool (shape v or taper with a half_angle_deg)",
                    self.ty()
                ),
            );
        }
        let (a, rt) = (a?, self.tool.tip_radius());
        // The strategies take the tip as flat. A rounded one is wider than
        // the cone with this flat at every depth, and would cut the walls.
        if let Some(b) = self.tool.corner_radius.filter(|b| *b > 0.0) {
            let (sin, cos) = libm::sincos(a);
            // The corner touches the cone at the width rt + b · cos α and the
            // height b · (1 − sin α). From there the side goes down to this
            // width at the end of the tool.
            let flat = 2.0 * (rt + b * (1.0 - sin) / cos);
            self.e(
                &format!("param.{}.tip_shape", self.ty()),
                "tool",
                format!(
                    "the tip of the tool is round (corner radius {b} mm), and {} needs a sharp or \
                     a flat one. Its walls are those of a tool with a flat tip of {flat:.3} mm: \
                     set that as the tip diameter and take the corner radius out. The walls are \
                     then right, and only the very bottom stays round",
                    self.ty(),
                ),
            );
            return None;
        }
        Some((a, rt))
    }

    fn engrave(&mut self) {
        let Some(e) = self.r.engrave().cloned() else {
            return;
        };
        self.engrave_lines(&e);
        self.engrave_areas(&e);
        let Some((alpha, rt)) = self.v_tool() else {
            return;
        };
        // With lines alone the largest depth of shapes says nothing.
        let shapes = e.line_depth.is_none() || self.p.is_set("passes.max_depth");
        if e.lines == Lines::Open
            && shapes
            && let Some(md) = e.max_depth
        {
            self.range("engrave", "passes.max_depth", md > 0.0, "above 0");
            self.cone_depth(
                [
                    "param.engrave.max_depth.cone",
                    "param.engrave.max_depth.flute",
                ],
                "passes.max_depth",
                format!("max depth {} is too much for the tool", short(md)),
                md,
            );
            let wide = 2.0 * (rt + md * libm::tan(alpha));
            if md > 0.0 && e.clear_flat && e.stepover > wide {
                self.e(
                    "param.engrave.stepover.max",
                    "passes.stepover",
                    format!(
                        "stepover {} is more than the V tool cuts at max depth, {}: strips would \
                         stay between the passes",
                        short(e.stepover),
                        short(wide)
                    ),
                );
            }
        }
        let Some(d) = e.line_depth else {
            return;
        };
        if let Some(PValue::Num(w)) = self.p.get("passes.line_width") {
            if d <= 0.0 {
                self.e(
                    "param.engrave.line_width.tip",
                    "passes.line_width",
                    format!(
                        "a line {} mm wide is not wider than the tip of the tool, {} mm: it \
                         would not be cut",
                        w.v,
                        2.0 * rt
                    ),
                );
            } else {
                self.cone_depth(
                    [
                        "param.engrave.line_width.cone",
                        "param.engrave.line_width.flute",
                    ],
                    "passes.line_width",
                    format!(
                        "the depth for this width, {}, is too much for the tool",
                        short(d)
                    ),
                    d,
                );
            }
        } else {
            self.range("engrave", "passes.line_depth", d > 0.0, "above 0");
            self.cone_depth(
                [
                    "param.engrave.line_depth.cone",
                    "param.engrave.line_depth.flute",
                ],
                "passes.line_depth",
                format!("line depth {} is too much for the tool", short(d)),
                d,
            );
        }
    }

    /// How deep the cone of a V tool can go: the depth `d` from the setting
    /// `field`, against the height of the cone and the length of the flutes.
    fn cone_depth(&mut self, codes: [&str; 2], field: &str, what: String, d: f64) {
        if let Some(cone) = self.tool.cone_height()
            && d > cone + 1e-9
        {
            let cone = short(cone);
            let m = format!("{what}: its cone is {cone} high, and the shank would cut the walls");
            self.e(codes[0], field, m);
        }
        if let Some(fl) = self.tool.flute_length
            && d > fl
        {
            self.w(codes[1], field, format!("{what}: its flutes are {fl} long"));
        }
    }

    /// The curves that `engrave` follows as lines.
    fn engrave_lines(&mut self, e: &crate::resolve::Engrave) {
        let both = ["passes.line_depth", "passes.line_width"].map(|f| self.p.is_set(f));
        if both == [true, true] {
            self.e(
                "param.engrave.line.both",
                "passes.line_width",
                "a line has a depth or a width: the one gives the other. Take one out".into(),
            );
        }
        // On a Sheet the missing depth has a message already.
        if e.lines == Lines::All && e.line_depth.is_none() && self.cx.setup_kind != SetupKind::Sheet
        {
            self.e(
                "param.engrave.line_depth.missing",
                "passes.line_depth",
                "every curve is followed as a line: give the depth or the width of the lines"
                    .into(),
            );
        }
        let flat = self.p.get("passes.flat_tools");
        let flat = matches!(flat, Some(PValue::Tables(l)) if !l.is_empty());
        if e.lines == Lines::All && (flat || self.r.geometry.border.is_some()) {
            self.w(
                "param.engrave.lines.unused",
                "passes.lines",
                "every curve is followed as a line: the border and the tools for the flat areas \
                 are not used"
                    .into(),
            );
        }
    }

    /// The region and the flat areas of `engrave`.
    fn engrave_areas(&mut self, e: &crate::resolve::Engrave) {
        self.range("engrave", "passes.stepover", e.stepover > 0.0, "above 0");
        let Some(b) = self.r.geometry.border.clone() else {
            return;
        };
        match (b.curves.is_empty(), b.distance) {
            (false, Some(_)) => self.e(
                "param.engrave.border.both",
                "geometry.border.distance",
                "the border is a distance or curves: take one of them out".into(),
            ),
            (true, None) => self.e(
                "param.engrave.border.empty",
                "geometry.border.curves",
                "the border has no curves: pick them, or give a distance".into(),
            ),
            (_, Some(d)) => {
                self.range("engrave", "geometry.border.distance", d > 0.0, "above 0");
            }
            (false, None) => {}
        }
    }

    fn chamfer(&mut self) {
        let Some(c) = self.r.chamfer().cloned() else {
            return;
        };
        self.range(
            "chamfer_2d",
            "passes.chamfer_width",
            c.chamfer_width > 0.0,
            "above 0",
        );
        self.range(
            "chamfer_2d",
            "passes.tip_offset",
            c.tip_offset >= 0.0,
            "0 or more",
        );
        let Some((alpha, rt)) = self.v_tool() else {
            return;
        };
        let (d, o) = c.depth_and_offset(alpha, rt);
        let r = self.tool.radius();
        if o + c.chamfer_width > r {
            self.e(
                "param.chamfer_2d.width.tool",
                "passes.chamfer_width",
                format!(
                    "the chamfer needs {} mm of cone from the tool axis, more than the tool \
                     radius {r}",
                    o + c.chamfer_width
                ),
            );
        }
        if let Some(fl) = self.tool.flute_length
            && d > fl
        {
            self.w(
                "param.chamfer_2d.depth.flute",
                "passes.chamfer_width",
                format!("the tip depth {d} is more than the flute length {fl}"),
            );
        }
    }

    fn bore(&mut self) {
        let Some(b) = self.r.bore().cloned() else {
            return;
        };
        let d = self.tool.diameter;
        self.range("bore", "passes.pitch", b.pitch > 0.0, "above 0");
        if b.finishing_pass {
            if b.finishing_stepover > d {
                self.e(
                    "param.bore.finishing_stepover.max",
                    "passes.finishing_stepover",
                    format!(
                        "finishing stepover {} is more than the tool diameter {d}",
                        b.finishing_stepover
                    ),
                );
            }
            self.range(
                "bore",
                "passes.finishing_stepover",
                b.finishing_stepover > 0.0,
                "above 0",
            );
        }
        if let Some(post) = self.cx.post
            && !post.helix
        {
            self.w(
                "param.bore.helix.post",
                "passes.pitch",
                "the post has no helix support: the helices are posted as lines".into(),
            );
        }
    }

    fn drill(&mut self) {
        use crate::resolve::DrillCycle;
        let Some(dr) = self.r.drill().cloned() else {
            return;
        };
        let t = self.tool;
        if t.shape != ToolShape::Drill {
            let extra = if t.shape == ToolShape::Flat && !t.centre_cutting {
                ", and it is not centre cutting"
            } else {
                ""
            };
            self.w(
                "param.drill.tool_shape",
                "tool",
                format!("the tool is not a drill{extra}"),
            );
        }
        let tap = dr.cycle == DrillCycle::Tap;
        if tap && dr.pitch.is_none() {
            self.e(
                "param.drill.pitch.required",
                "passes.pitch",
                "a tap cycle needs a pitch on the toolpath or on the tool".into(),
            );
        }
        if let (Some(PValue::Num(n)), Some(tp)) = (self.p.get("passes.pitch"), t.pitch)
            && n.v != tp
        {
            self.w(
                "param.drill.pitch.override",
                "passes.pitch",
                format!("the pitch {} differs from the tool's pitch {tp}", n.v),
            );
        }
        if let Some(p) = dr.pitch {
            self.range("drill", "passes.pitch", p > 0.0, "above 0");
        }
        if let Some(post) = self.cx.post {
            let name = dr.cycle.post_name();
            if tap && !post.cycles.contains(name) {
                self.e(
                    "param.drill.tap.post",
                    "passes.cycle",
                    "the post cannot emit a tap cycle, and taps cannot be expanded".into(),
                );
            } else if !tap && !post.cycles.contains(name) {
                self.w(
                    "param.drill.cycle.expanded",
                    "passes.cycle",
                    format!("the post has no `{name}` cycle: it is expanded into moves"),
                );
            }
        }
        if matches!(dr.cycle, DrillCycle::Peck | DrillCycle::ChipBreak) {
            self.range("drill", "passes.peck_depth", dr.peck_depth > 0.0, "above 0");
            if let Some(fl) = t.flute_length
                && dr.peck_depth > fl
            {
                self.w(
                    "param.drill.peck_depth.deep",
                    "passes.peck_depth",
                    format!(
                        "peck depth {} is more than the flute length {fl}",
                        dr.peck_depth
                    ),
                );
            }
        }
        if dr.cycle == DrillCycle::ChipBreak {
            self.range(
                "drill",
                "passes.chip_break_retract",
                dr.chip_break_retract > 0.0,
                "above 0",
            );
        }
        self.range("drill", "passes.dwell_s", dr.dwell_s >= 0.0, "0 or more");
    }

    fn optimised_load_2d(&mut self) {
        let Some(a) = self.r.optimised_load_2d().cloned() else {
            return;
        };
        self.required("passes.step_down", a.step_down);
        self.engagement(a.optimal_load, a.min_cutting_radius);
    }

    fn optimised_load_3d(&mut self) {
        let Some(a) = self.r.optimised_load_3d().cloned() else {
            return;
        };
        self.required("passes.step_down", a.step_down);
        self.engagement(a.optimal_load, a.min_cutting_radius);
        if let (Some(f), Some(sd)) = (a.fine_step_down, a.step_down)
            && !(f > 0.0 && f < sd)
        {
            self.e(
                "param.optimised_load_3d.fine_step_down.range",
                "passes.fine_step_down",
                format!("fine step-down {f} must be above 0 and below the step-down {sd}"),
            );
        }
    }

    fn rotary_rough(&mut self) {
        let Some(t) = self.r.rotary_rough().cloned() else {
            return;
        };
        self.required("passes.radial_step_down", t.radial_step_down);
        self.required("passes.stepover_x", t.stepover_x);
    }

    /// The stepover / scallop height pair of rotary finishing types
    /// (D15b §1.8, §6). `step_key` is the type's stepover field.
    fn scallop_pair(&mut self, step_key: &str, step: Option<f64>, scallop: Option<f64>) {
        let ty = self.ty();
        let r = self.tool.corner_radius();
        if self.p.is_set(&format!("passes.{step_key}")) && self.p.is_set("passes.scallop_height") {
            self.e(
                &format!("param.{ty}.stepover_and_scallop"),
                "passes.scallop_height",
                format!("set either {step_key} or scallop_height, not both"),
            );
        }
        match scallop {
            None => self.required(&format!("passes.{step_key}"), step),
            Some(h) => {
                if r <= 0.0 {
                    self.e(
                        &format!("param.{ty}.scallop.radius"),
                        "passes.scallop_height",
                        "scallop height needs a tool with a corner radius".into(),
                    );
                } else if !(h > 0.0 && h < r) {
                    self.e(
                        &format!("param.{ty}.scallop.range"),
                        "passes.scallop_height",
                        format!(
                            "scallop height {h} must be above 0 and below the corner radius {r}"
                        ),
                    );
                }
            }
        }
    }

    fn rotary_along_x(&mut self) {
        let Some(t) = self.r.rotary_along_x().cloned() else {
            return;
        };
        // The default comes from the preset stepover (D15b §6.2).
        let preset = self.tool.preset(self.cx.material).and_then(|p| p.stepover);
        let step = t.stepover_deg.or(preset);
        self.scallop_pair("stepover_deg", step, t.scallop_height);
        let (a0, a1) = (t.a_start_deg, t.a_end_deg);
        if a1 <= a0 || a1 - a0 > 360.0 {
            self.e(
                "param.rotary_along_x.a_range",
                "passes.a_end_deg",
                format!("the A range {a0}° to {a1}° must be increasing and at most 360°"),
            );
        }
        if let (Some(deg), Some(z)) = (t.stepover_deg, self.cx.heights) {
            let d = self.tool.diameter;
            let s = z.top * deg.to_radians();
            if s > d {
                self.e(
                    "param.passes.stepover.max",
                    "passes.stepover_deg",
                    format!(
                        "stepover {deg}° is {s:.3} mm at the top radius {}, more than the tool \
                         diameter {d}",
                        z.top
                    ),
                );
            }
        }
    }

    fn rotary_around_a(&mut self) {
        let Some(t) = self.r.rotary_around_a().cloned() else {
            return;
        };
        self.scallop_pair("stepover_x", t.stepover_x, t.scallop_height);
    }

    fn rotary_spiral(&mut self) {
        let Some(t) = self.r.rotary_spiral().cloned() else {
            return;
        };
        self.scallop_pair("advance", t.advance, t.scallop_height);
    }

    /// Load and smoothing rules of the optimised-load types (D15b §2.2, §4.1).
    fn engagement(&mut self, load: f64, min_radius: f64) {
        let ty = self.ty();
        let d = self.tool.diameter;
        if load <= 0.0 || load > 0.5 * d {
            self.e(
                &format!("param.{ty}.optimal_load.range"),
                "passes.optimal_load",
                format!("optimal load {load} must be above 0 and at most half the tool diameter"),
            );
        } else if load > 0.3 * d {
            self.w(
                &format!("param.{ty}.optimal_load.high"),
                "passes.optimal_load",
                format!("optimal load {load} is more than 30 % of the tool diameter"),
            );
        }
        if min_radius < 0.0 {
            self.range(ty, "passes.min_cutting_radius", false, "0 or more");
        } else if min_radius > self.tool.radius() {
            self.w(
                &format!("param.{ty}.min_cutting_radius.large"),
                "passes.min_cutting_radius",
                format!(
                    "min cutting radius {min_radius} is more than the tool radius: narrow parts \
                     may be left uncut"
                ),
            );
        }
    }

    fn trace(&mut self) {
        let Some(t) = self.r.trace().cloned() else {
            return;
        };
        if self.p.is_set("passes.step_down") && self.p.is_set("passes.depth_count") {
            self.e(
                "param.trace.depths.both",
                "passes.depth_count",
                "set either step_down or depth_count, not both".into(),
            );
        }
        let curve = t.depth_mode == crate::resolve::DepthMode::Curve;
        if t.depth_count.is_none() && (!curve || t.curve_depth > 0.0) {
            self.required("passes.step_down", t.step_down);
        }
        if let Some(n) = t.depth_count {
            self.range("trace", "passes.depth_count", n >= 1, "1 or more");
        }
        self.range(
            "trace",
            "passes.curve_depth",
            t.curve_depth >= 0.0,
            "0 or more",
        );
        if !curve && self.p.is_set("passes.curve_depth") {
            self.w(
                "param.trace.curve_depth.unused",
                "passes.curve_depth",
                "curve_depth is ignored with depth_mode = \"heights\"".into(),
            );
        }
    }

    fn parallel(&mut self) {
        let Some(p) = self.r.parallel().cloned() else {
            return;
        };
        let r = self.tool.corner_radius();
        if self.p.is_set("passes.stepover") && self.p.is_set("passes.scallop_height") {
            self.e(
                "param.parallel.stepover_and_scallop",
                "passes.scallop_height",
                "set either stepover or scallop_height, not both".into(),
            );
        }
        match p.scallop_height {
            None => self.required("passes.stepover", p.stepover),
            Some(h) => {
                if r <= 0.0 {
                    self.e(
                        "param.parallel.scallop.radius",
                        "passes.scallop_height",
                        "scallop height needs a tool with a corner radius".into(),
                    );
                } else if !(h > 0.0 && h < r) {
                    self.e(
                        "param.parallel.scallop.range",
                        "passes.scallop_height",
                        format!(
                            "scallop height {h} must be above 0 and below the corner radius {r}"
                        ),
                    );
                }
            }
        }
        let (lo, hi) = (p.min_slope_deg, p.max_slope_deg);
        if !(0.0..=90.0).contains(&lo) || !(0.0..=90.0).contains(&hi) {
            self.e(
                "param.parallel.slope.range",
                "passes.min_slope_deg",
                "slope limits must lie in [0, 90]".into(),
            );
        } else if lo >= hi {
            self.e(
                "param.parallel.slope.order",
                "passes.min_slope_deg",
                format!("min slope {lo}° must be below max slope {hi}°"),
            );
        }
    }
    /// `stepover` and `scallop_height` both set locally (D15 §5.2).
    fn stepover_and_scallop(&mut self, code: &str, stepover: &str, scallop: &str) {
        if self.p.is_set(stepover) && self.p.is_set(scallop) {
            self.e(
                code,
                scallop,
                "set either stepover or scallop_height, not both".into(),
            );
        }
    }

    /// A scallop height needs a corner radius r and must be in (0, r).
    fn scallop_height(&mut self, scope: &str, field: &str, h: Option<f64>) {
        let Some(h) = h else { return };
        let r = self.tool.corner_radius();
        if r <= 0.0 {
            self.e(
                &format!("param.{scope}.scallop.radius"),
                field,
                "scallop height needs a tool with a corner radius".into(),
            );
        } else if !(h > 0.0 && h < r) {
            self.e(
                &format!("param.{scope}.scallop.range"),
                field,
                format!("scallop height {h} must be above 0 and below the corner radius {r}"),
            );
        }
    }

    /// Slope limits in [0, 90], min below max (D15 §5.2).
    fn slope_limits(&mut self, scope: &str, lo: f64, hi: f64) {
        if !(0.0..=90.0).contains(&lo) || !(0.0..=90.0).contains(&hi) {
            self.e(
                &format!("param.{scope}.slope.range"),
                "passes.min_slope_deg",
                "slope limits must lie in [0, 90]".into(),
            );
        } else if lo >= hi {
            self.e(
                &format!("param.{scope}.slope.order"),
                "passes.min_slope_deg",
                format!("min slope {lo}° must be below max slope {hi}°"),
            );
        }
    }

    fn contour3d(&mut self) {
        let Some(c) = self.r.contour3d().cloned() else {
            return;
        };
        self.scallop_height("contour", "passes.scallop_height", c.scallop_height);
        self.slope_limits("contour", c.min_slope_deg, c.max_slope_deg);
    }

    fn horizontal(&mut self) {
        let Some(h) = self.r.horizontal().cloned() else {
            return;
        };
        self.required("passes.stepover", h.stepover);
        if !matches!(self.tool.shape, ToolShape::Flat | ToolShape::Bull) {
            self.w(
                "param.horizontal.tool_shape",
                "tool",
                "the tool is not flat or bull nosed: the flats will be scalloped".into(),
            );
        }
    }

    fn spiral(&mut self) {
        let Some(sp) = self.r.spiral().cloned() else {
            return;
        };
        self.stepover_and_scallop(
            "param.spiral.stepover_and_scallop",
            "passes.stepover",
            "passes.scallop_height",
        );
        match sp.scallop_height {
            None => self.required("passes.stepover", sp.stepover),
            h => self.scallop_height("spiral", "passes.scallop_height", h),
        }
    }

    fn scallop(&mut self) {
        let Some(sc) = self.r.scallop().cloned() else {
            return;
        };
        self.stepover_and_scallop(
            "param.scallop.stepover_and_scallop",
            "passes.stepover",
            "passes.scallop_height",
        );
        match sc.scallop_height {
            None => self.required("passes.stepover", sc.stepover),
            h => self.scallop_height("scallop", "passes.scallop_height", h),
        }
        self.slope_limits("scallop", sc.min_slope_deg, sc.max_slope_deg);
    }

    fn steep_and_shallow(&mut self) {
        let Some(ss) = self.r.steep_and_shallow().cloned() else {
            return;
        };
        let t = ss.threshold_deg;
        if !(t > 0.0 && t < 90.0) {
            self.e(
                "param.steep_and_shallow.threshold.range",
                "passes.threshold_deg",
                format!("threshold {t}° is outside (0, 90)"),
            );
        }
        self.range(
            "steep_and_shallow",
            "passes.overlap",
            ss.overlap >= 0.0,
            "0 or more",
        );
        self.range(
            "steep_and_shallow",
            "passes.steep.step_down",
            ss.steep.step_down > 0.0,
            "above 0",
        );
        if let Some(fl) = self.tool.flute_length
            && ss.steep.step_down > fl
        {
            self.w(
                "param.passes.step_down.flute",
                "passes.steep.step_down",
                format!(
                    "step-down {} is more than the flute length {fl}",
                    ss.steep.step_down
                ),
            );
        }
        self.stepover_and_scallop(
            "param.steep_and_shallow.shallow.stepover_and_scallop",
            "passes.shallow.stepover",
            "passes.shallow.scallop_height",
        );
        let scope = "steep_and_shallow";
        self.scallop_height(
            scope,
            "passes.steep.scallop_height",
            ss.steep.scallop_height,
        );
        match ss.shallow.scallop_height {
            None => self.required("passes.shallow.stepover", ss.shallow.stepover),
            h => self.scallop_height(scope, "passes.shallow.scallop_height", h),
        }
        if ss.shallow.pattern == crate::resolve::ShallowPattern::Scallop
            && ss.shallow.direction == crate::resolve::ParallelDirection::Zigzag
        {
            self.e(
                "param.steep_and_shallow.shallow.direction",
                "passes.shallow.direction",
                "a scallop pattern cuts climb or conventional, not zigzag".into(),
            );
        }
    }
}
