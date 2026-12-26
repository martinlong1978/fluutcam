// SPDX-License-Identifier: MIT OR Apache-2.0

//! Working on artwork with the left button in the 2D view (D19 §5.1).

use super::UiState;
use super::flat::Flat;
use crate::brand::{self, c};
use crate::plane::{Box2, Map2, P2};
use crate::scene::SetupScene;
use crate::text::tr;
use crate::vm::artwork::select::{Swept, swept};
use eframe::egui::{self, Align2, Event, Key, PointerButton, Rect, Shape, Stroke, Vec2};

/// What the left button is doing.
#[derive(Clone, PartialEq, Debug)]
enum Running {
    /// Draws a box from the one place to the other.
    Box { from: P2, to: P2 },
}

/// The state of it.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Arrange {
    running: Option<Running>,
}

/// What the view shows.
pub(super) struct Shown<'a> {
    pub flat: &'a Flat,
    pub scene: &'a SetupScene,
    pub setup: &'a str,
}

/// The keys of a drag, before anything else of the window sees them: while one
/// runs, no key is for another.
pub(super) fn keys(ctx: &egui::Context, a: &mut Arrange) {
    if a.running.is_none() {
        return;
    }
    let mut events = Vec::new();
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            let ours = matches!(
                e,
                Event::Key { pressed: true, .. }
                    | Event::Text(_)
                    | Event::Copy
                    | Event::Cut
                    | Event::Paste(_)
            );
            if ours {
                events.push(e.clone());
            }
            !ours
        });
    });
    for e in events {
        if let Event::Key {
            key: Key::Escape, ..
        } = e
        {
            a.running = None;
        }
    }
}

/// The left button on the view. `maps` are where each artwork is now.
pub(super) fn run(
    ui: &egui::Ui,
    resp: &egui::Response,
    state: &mut UiState,
    a: &mut Arrange,
    on: &Shown<'_>,
    maps: &[Map2],
) {
    let (origin, now, shift, down) = ui.input(|i| {
        (
            i.pointer.press_origin(),
            i.pointer.latest_pos(),
            i.modifiers.shift,
            i.pointer.primary_down(),
        )
    });
    if resp.drag_started_by(PointerButton::Primary)
        && let Some(from) = origin
    {
        let from = on.flat.mm(from);
        a.running = Some(Running::Box { from, to: from });
    }
    if let Some(Running::Box { to, .. }) = &mut a.running
        && let Some(q) = now
    {
        *to = on.flat.mm(q);
    }
    if a.running.is_none() || down {
        return;
    }
    if let Some(Running::Box { from, to }) = a.running.take() {
        let by = Swept {
            area: area(from, to),
            touches: to[0] < from[0],
            add: shift,
        };
        state.selection = swept(&state.selection, on.setup, (on.scene, maps), &by);
    }
}

fn area(a: P2, b: P2) -> Box2 {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}

/// What of it is over the picture.
pub(super) fn draw(painter: &egui::Painter, a: &Arrange, on: &Shown<'_>) {
    match &a.running {
        Some(Running::Box { from, to }) => {
            let r = Rect::from_two_pos(on.flat.px(*from), on.flat.px(*to));
            let touches = to[0] < from[0];
            let (colour, word) = if touches {
                (c(brand::GREEN), "box-touches")
            } else {
                (c(brand::BLUE), "box-inside")
            };
            painter.rect_filled(r, 0.0, colour.gamma_multiply(0.12));
            let stroke = Stroke::new(1.5, colour);
            let round = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            // Dashes for the one that touches: the colour is not the only
            // sign.
            if touches {
                painter.extend(Shape::dashed_line(&round, stroke, 6.0, 4.0));
            } else {
                painter.add(Shape::line(round.to_vec(), stroke));
            }
            let font = egui::FontId::proportional(12.0);
            let at = r.left_top() - Vec2::new(0.0, 4.0);
            painter.text(at, Align2::LEFT_BOTTOM, tr(word), font, colour);
        }
        None => {}
    }
}
