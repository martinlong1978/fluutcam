// SPDX-License-Identifier: MIT OR Apache-2.0

//! **Show fit** (#147, D19 §7.1): the two simulated halves of an inlay as they
//! go together, cut through at a place that the user moves.

use super::UiState;
use crate::brand::{self, Palette, Rgb, c};
use crate::jobs::{JobKind, Jobs, Outcome};
use crate::text::{tr, tr_args};
use crate::vm::fit::{FitState, FitVm};
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke,
    TextureHandle, TextureOptions, Vec2,
};
use fluut_core::{Contact, InlayFit, SectionPoint};
use std::sync::Arc;

/// The size of the section, points.
const SECTION: Vec2 = Vec2::new(640.0, 230.0);
/// The largest size of the picture from above, points, and its pixels.
const MAP: Vec2 = Vec2::new(210.0, 170.0);
const MAP_PIXELS: f64 = 210.0;
/// How much wood shows above and below the joint, as a part of its depth.
const WOOD: f64 = 0.25;

/// What a fit is drawn with, worked out once: it can have millions of places.
#[derive(Clone)]
struct Drawn {
    of: Arc<InlayFit>,
    /// The joint from above.
    map: TextureHandle,
    /// The face of the plug's sheet that is highest and the deepest floor,
    /// mm below the surface.
    span: [f64; 2],
}

impl Drawn {
    fn new(ctx: &egui::Context, f: &Arc<InlayFit>) -> Drawn {
        let mut span = [0.0_f64, 0.1];
        for (floor, gap) in f.floors.iter().zip(&f.gaps).filter(|x| !x.1.is_nan()) {
            span[0] = span[0].min(f64::from(floor - gap));
            span[1] = span[1].max(f64::from(*floor));
        }
        let image = picture(f, span[1] as f32);
        Drawn {
            of: f.clone(),
            map: ctx.load_texture("inlay_fit_map", image, TextureOptions::LINEAR),
            span,
        }
    }
}

/// The window, while it is open.
#[derive(Clone)]
pub struct FitWindow {
    pub inlay: String,
    /// The section runs along X (0) or Y (1).
    pub along: usize,
    /// Where it is on the other axis, mm; `None` until there is something to
    /// show.
    pub across: Option<f64>,
    /// The Sheets that are still to be simulated.
    waiting: Vec<String>,
    /// The user stopped the job that puts the halves together: only the button
    /// starts another.
    stopped: bool,
    /// It has shown a fit: without a current one that is out of date.
    seen: bool,
    drawn: Option<Drawn>,
}

impl std::fmt::Debug for FitWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("FitWindow")
            .field("inlay", &self.inlay)
            .field("along", &self.along)
            .field("across", &self.across)
            .field("waiting", &self.waiting)
            .finish_non_exhaustive()
    }
}

impl FitWindow {
    pub fn new(inlay: &str) -> FitWindow {
        FitWindow {
            inlay: inlay.to_owned(),
            along: 0,
            across: None,
            waiting: Vec::new(),
            stopped: false,
            seen: false,
            drawn: None,
        }
    }
}

pub(super) fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    let Some(mut w) = state.inlay.fit.take() else {
        return;
    };
    let vm = (jobs.snapshot.as_deref()).and_then(|s| FitVm::new(s, &w.inlay, w.seen));
    // It closes with its inlay.
    let Some(vm) = vm else {
        return;
    };
    if !jobs.is_busy()
        && let Some(next) = w.waiting.pop()
    {
        jobs.simulate(&next);
    }
    let p = *Palette::get(state.dark);
    let mut open = true;
    egui::Window::new(&vm.title)
        .id(egui::Id::new("inlay_fit"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.set_width(SECTION.x);
            match &vm.state {
                FitState::Ready(f) => {
                    w.seen = true;
                    ready(ui, &mut w, &vm, f, &p);
                }
                FitState::Wrong(texts) => {
                    w.waiting.clear();
                    ui.label(tr("inlay-fit-wrong"));
                    for t in texts {
                        ui.label(RichText::new(format!("• {t}")).color(c(brand::RED)));
                    }
                }
                FitState::Waiting => waiting(ui, &mut w, jobs),
                FitState::Missing { text, sheets } => {
                    w.stopped = false;
                    ui.label(RichText::new(text).color(c(brand::AMBER)));
                    let busy = jobs.is_busy() || !w.waiting.is_empty();
                    let button = egui::Button::new(tr("inlay-fit-simulate"));
                    if ui.add_enabled(!busy, button).clicked() {
                        w.waiting = sheets.iter().rev().cloned().collect();
                        ctx.request_repaint();
                    }
                }
            }
        });
    if open {
        state.inlay.fit = Some(w);
    }
}

/// The halves are being put together, with **Cancel**.
fn waiting(ui: &mut egui::Ui, w: &mut FitWindow, jobs: &mut Jobs) {
    let mine = |kind: JobKind| kind == JobKind::Fit;
    if let Some(r) = jobs.running.as_ref().filter(|r| mine(r.kind)) {
        ui.label(tr("inlay-fit-working"));
        ui.add(egui::ProgressBar::new(r.cx.progress.fraction()));
        if ui.button(tr("inlay-fit-cancel")).clicked() {
            w.stopped = true;
            jobs.cancel();
        }
        return;
    }
    // Cancel in the status bar stops it too, and an error is not tried again.
    w.stopped |= matches!(&jobs.last, Some((k, o))
        if mine(*k) && matches!(o, Outcome::Cancelled | Outcome::Abandoned | Outcome::Failed(_)));
    ui.label(tr("inlay-fit-ready"));
    let button = egui::Button::new(tr("inlay-fit-compare"));
    let clicked = ui.add_enabled(!jobs.is_busy(), button).clicked();
    if (clicked || !w.stopped) && !jobs.is_busy() {
        w.stopped = false;
        jobs.fit(&w.inlay);
        ui.ctx().request_repaint();
    }
}

/// The fit that there is.
fn ready(ui: &mut egui::Ui, w: &mut FitWindow, vm: &FitVm, f: &Arc<InlayFit>, p: &Palette) {
    let d = match w.drawn.take() {
        Some(d) if Arc::ptr_eq(&d.of, f) => d,
        _ => Drawn::new(ui.ctx(), f),
    };
    let colour = if f.fits() { brand::GREEN } else { brand::RED };
    ui.label(RichText::new(&vm.verdict).strong().color(c(colour)));
    let start = |along: usize| {
        let [a, b] = f.range(1 - along);
        f.overlap_at
            .filter(|_| !f.fits())
            .map_or((a + b) / 2.0, |q| q[1 - along])
    };
    let [a, b] = f.range(1 - w.along);
    let mut across = w.across.unwrap_or_else(|| start(w.along)).clamp(a, b);
    let lines = f.section(w.along, across);
    let under = section(ui, f, &lines, w.along, d.span, p);
    ui.label(under.map_or_else(|| tr("inlay-fit-point"), |q| vm.at(f, w.along, &q)));
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        if let Some(to) = map(ui, &d.map, w.along, f, across, p) {
            across = to[1 - w.along].clamp(a, b);
        }
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                for (k, name) in ["inlay-fit-along-x", "inlay-fit-along-y"]
                    .into_iter()
                    .enumerate()
                {
                    if ui.radio(w.along == k, tr(name)).clicked() && w.along != k {
                        w.along = k;
                        across = start(k);
                    }
                }
            });
            let [a, b] = f.range(1 - w.along);
            let (unit, scale) = vm.length;
            let mut shown = across / scale;
            let name = tr(["inlay-fit-y", "inlay-fit-x"][w.along]);
            let slider = egui::Slider::new(&mut shown, a / scale..=b / scale)
                .max_decimals(if scale == 1.0 { 2 } else { 3 })
                .suffix(format!(" {}", unit.unwrap_or_default()))
                .text(name);
            if ui.add(slider).changed() {
                across = shown * scale;
            }
            ui.add_space(6.0);
            numbers(ui, vm, p);
        });
    });
    w.across = Some(across);
    w.drawn = Some(d);
}

/// The smallest and the largest gaps.
fn numbers(ui: &mut egui::Ui, vm: &FitVm, p: &Palette) {
    let weak = |t: &str| RichText::new(t).color(c(p.weak_text));
    egui::Grid::new("fit_numbers")
        .num_columns(3)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            ui.label("");
            ui.label(weak(&tr("inlay-fit-smallest")));
            ui.label(weak(&tr("inlay-fit-largest")));
            ui.end_row();
            for r in &vm.rows {
                ui.label(&r.label);
                ui.label(&r.smallest);
                ui.label(&r.largest);
                ui.end_row();
            }
        });
    ui.add(egui::Label::new(weak(&vm.exact).small()).wrap());
}

const POCKET: Rgb = brand::STOCK_GREY;
const PLUG: Rgb = brand::OI_ORANGE;

/// Draws the joint cut through, and gives the place under the pointer.
fn section(
    ui: &mut egui::Ui,
    f: &InlayFit,
    lines: &[Vec<SectionPoint>],
    along: usize,
    span: [f64; 2],
    p: &Palette,
) -> Option<SectionPoint> {
    let (rect, r) = ui.allocate_exact_size(SECTION, Sense::hover());
    let name = tr("inlay-fit-section");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, &name));
    let paint = ui.painter_at(rect);
    paint.rect_filled(rect, 4.0, c(p.base));
    let [x0, x1] = f.range(along);
    let [top, low] = span;
    let wood = WOOD * (low - top);
    let (top, low) = (top - wood, low + wood);
    // Room for the words.
    let area = rect.shrink2(Vec2::new(8.0, 18.0));
    let sx = f64::from(area.width()) / (x1 - x0).max(1e-6);
    // Depths are drawn larger, never smaller: they are what is to be seen.
    let sy = f64::from(area.height()) / (low - top);
    let at = |x: f64, z: f64| {
        Pos2::new(
            area.left() + ((x - x0) * sx) as f32,
            area.top() + ((z - top) * sy) as f32,
        )
    };
    let quad = |m: &mut Mesh, a: [Pos2; 2], b: [Pos2; 2], colour: Color32| {
        let n = m.vertices.len() as u32;
        for q in [a[0], a[1], b[0], b[1]] {
            m.colored_vertex(q, colour);
        }
        m.add_triangle(n, n + 1, n + 2);
        m.add_triangle(n + 1, n + 3, n + 2);
    };
    let mut mesh = Mesh::default();
    for l in lines {
        for s in l.windows(2) {
            let (a, b) = (s[0], s[1]);
            let mut fill = |za: [f64; 2], zb: [f64; 2], rgb: Rgb| {
                let ends = |x: f64, z: [f64; 2]| z.map(|z| at(x, z));
                quad(&mut mesh, ends(a.at, za), ends(b.at, zb), c(rgb));
            };
            fill([a.pocket, low], [b.pocket, low], POCKET);
            fill([top, a.plug], [top, b.plug], PLUG);
            if [a, b]
                .iter()
                .any(|q| f.contact(q.gap()) == Contact::Overlap)
            {
                fill([a.pocket, a.plug], [b.pocket, b.plug], brand::RED);
            }
        }
    }
    paint.add(Shape::mesh(mesh));
    // The edges, so that touching halves can be told apart in any light.
    let ink = Stroke::new(1.0, c(brand::INK));
    for l in lines {
        for depth in [|q: &SectionPoint| q.pocket, |q: &SectionPoint| q.plug] {
            let line = l.iter().map(|q| at(q.at, depth(q))).collect();
            paint.add(Shape::line(line, ink));
        }
    }
    let font = FontId::proportional(12.0);
    let level = at(x0, 0.0).y;
    let ends = [
        Pos2::new(area.left(), level),
        Pos2::new(area.right(), level),
    ];
    paint.extend(Shape::dashed_line(
        &ends,
        Stroke::new(1.0, c(brand::BLUE)),
        6.0,
        4.0,
    ));
    let word = |q: Pos2, a: Align2, id: &str, colour: Rgb| {
        paint.text(q, a, tr(id), font.clone(), c(colour));
    };
    word(
        rect.left_top() + Vec2::new(8.0, 2.0),
        Align2::LEFT_TOP,
        "inlay-half-plug",
        PLUG,
    );
    word(
        rect.left_bottom() + Vec2::new(8.0, -2.0),
        Align2::LEFT_BOTTOM,
        "inlay-half-pocket",
        POCKET,
    );
    word(
        rect.right_top() + Vec2::new(-8.0, 2.0),
        Align2::RIGHT_TOP,
        "inlay-fit-surface",
        brand::BLUE,
    );
    let larger = sy / sx;
    if larger > 1.05 {
        let text = tr_args("inlay-fit-larger", &[("times", &format!("{larger:.1}"))]);
        let q = rect.right_bottom() + Vec2::new(-8.0, -2.0);
        paint.text(q, Align2::RIGHT_BOTTOM, text, font, c(p.weak_text));
    }
    if lines.is_empty() {
        let q = rect.center();
        let text = tr("inlay-fit-nothing");
        paint.text(q, Align2::CENTER_CENTER, text, FontId::default(), c(p.text));
    }
    let q = r.hover_pos()?;
    let x = x0 + f64::from(q.x - area.left()) / sx;
    let far = |s: &&SectionPoint| (s.at - x).abs();
    let near = (lines.iter().flatten()).min_by(|a, b| far(a).total_cmp(&far(b)))?;
    if far(&near) > 2.0 * f.step {
        return None;
    }
    let from = at(near.at, near.plug.min(near.pocket));
    let to = at(near.at, near.pocket.max(near.plug));
    paint.vline(from.x, area.y_range(), Stroke::new(1.0, c(p.text)));
    paint.circle_filled(from, 3.0, c(p.text));
    paint.circle_filled(to, 3.0, c(p.text));
    Some(*near)
}

/// The joint from above with the line of the section. A click or a drag on it
/// gives the place, mm.
fn map(
    ui: &mut egui::Ui,
    image: &TextureHandle,
    along: usize,
    f: &InlayFit,
    across: f64,
    p: &Palette,
) -> Option<[f64; 2]> {
    let (xs, ys) = (f.range(0), f.range(1));
    let size = [xs[1] - xs[0], ys[1] - ys[0]].map(|v| v.max(1e-6));
    let scale = (f64::from(MAP.x) / size[0]).min(f64::from(MAP.y) / size[1]);
    let shown = Vec2::new((size[0] * scale) as f32, (size[1] * scale) as f32);
    let (rect, r) = ui.allocate_exact_size(shown, Sense::click_and_drag());
    let name = tr("inlay-fit-map");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, &name));
    let paint = ui.painter_at(rect);
    paint.rect_filled(rect, 0.0, c(p.base));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    paint.image(image.id(), rect, uv, Color32::WHITE);
    let px = |q: [f64; 2]| {
        Pos2::new(
            rect.left() + ((q[0] - xs[0]) * scale) as f32,
            rect.bottom() - ((q[1] - ys[0]) * scale) as f32,
        )
    };
    let line = Stroke::new(2.0, c(brand::CUTTER_ORANGE));
    if along == 0 {
        paint.hline(rect.x_range(), px([xs[0], across]).y, line);
    } else {
        paint.vline(px([across, ys[0]]).x, rect.y_range(), line);
    }
    if let Some(q) = f.overlap_at.filter(|_| !f.fits()) {
        paint.circle_stroke(px(q), 6.0, Stroke::new(2.0, c(brand::RED)));
    }
    let q = r.interact_pointer_pos()?;
    Some([
        xs[0] + f64::from(q.x - rect.left()) / scale,
        ys[0] + f64::from(rect.bottom() - q.y) / scale,
    ])
}

/// The pocket from above: darker where it is deeper, red where the halves
/// overlap. The deepest floor is `deepest`.
fn picture(f: &InlayFit, deepest: f32) -> ColorImage {
    let by = (f.size[0].max(f.size[1]) as f64 / MAP_PIXELS).max(1.0);
    let size = f.size.map(|n| ((n as f64 / by) as usize).max(1));
    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    // The picture begins at the back.
    for j in (0..size[1]).rev() {
        for i in 0..size[0] {
            let at = |k: usize, n: usize| ((k as f64 * by) as usize).min(n - 1);
            let n = at(j, f.size[1]) * f.size[0] + at(i, f.size[0]);
            let (floor, gap) = (f.floors[n], f.gaps[n]);
            pixels.push(if gap.is_nan() {
                Color32::TRANSPARENT
            } else if f.contact(f64::from(gap)) == Contact::Overlap {
                c(brand::RED)
            } else {
                c(POCKET).lerp_to_gamma(c(brand::INK), 0.75 * floor / deepest)
            });
        }
    }
    ColorImage::new(size, pixels)
}
