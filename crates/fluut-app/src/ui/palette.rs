// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command palette (S 08 §8.8, #60): `Ctrl+K` opens a search box over a
//! list of every command. The rows come from [`PaletteVm`], which reads the
//! ribbon's own view models, and a row runs through the same code as the
//! ribbon button.

use super::browser::{REVEAL_FRAMES, Reveal};
use super::{UiState, ribbon};
use crate::brand::{Palette, c};
use crate::dialogs::Dialogs;
use crate::jobs::Jobs;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::palette::{Action, Goto, PaletteState, PaletteVm, shortcut};
use crate::vm::ribbon::RibbonCx;
use crate::vm::ribbon::Stage;
use eframe::egui;

/// The width of the palette.
const WIDTH: f32 = 560.0;
/// The tallest the list is before it scrolls.
const LIST_HEIGHT: f32 = 340.0;
/// The width of a row's button: its name and keys.
const ROW_WIDTH: f32 = 300.0;

/// The palette while it shows.
#[derive(Debug)]
pub struct Open {
    pub state: PaletteState,
    /// What had the keyboard focus when it opened, to give it back.
    back: Option<egui::Id>,
    /// The row moved by a key: scroll it into view.
    moved: bool,
}

fn search_id() -> egui::Id {
    egui::Id::new("palette_search")
}

/// Opens the palette, or closes it; it never opens over a modal dialog.
pub fn toggle(ctx: &egui::Context, state: &mut UiState, modal: bool) {
    if state.palette.is_some() {
        close(ctx, state);
    } else if !modal {
        state.palette = Some(Open {
            state: PaletteState::default(),
            back: ctx.memory(|m| m.focused()),
            moved: false,
        });
    }
}

fn close(ctx: &egui::Context, state: &mut UiState) {
    let Some(open) = state.palette.take() else {
        return;
    };
    // Egui drops a focus asked for in the frame of the Esc that closes the
    // palette: the next frame gives it back.
    ctx.memory_mut(|m| m.surrender_focus(search_id()));
    state.focus_back = open.back.map(|id| (id, 3));
    ctx.request_repaint();
}

/// One frame: the key that opens and closes it, and while it is open its
/// keys and the window. `modal` is a modal dialog showing.
pub fn frame(
    ctx: &egui::Context,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
    modal: bool,
) {
    // Not in the frame of the Esc: egui takes the focus away then. It is
    // asked for again until it holds, for at most a few frames.
    if let Some((id, tries)) = state.focus_back {
        let held = ctx.memory(|m| m.focused()) == Some(id);
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if held || tries == 0 {
            state.focus_back = None;
        } else if !escape {
            ctx.memory_mut(|m| m.request_focus(id));
            state.focus_back = Some((id, tries - 1));
            ctx.request_repaint();
        }
    }
    let chord = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::K);
    debug_assert_eq!(shortcut().key, "K");
    if ctx.input_mut(|i| i.consume_shortcut(&chord)) {
        toggle(ctx, state, modal);
    }
    if modal {
        close(ctx, state);
    }
    let Some(mut open) = state.palette.take() else {
        return;
    };
    let cx = RibbonCx {
        stage: state.stage,
        selection: &state.selection,
        playback: &state.playback,
        path_frame: state.path_frame,
        view2d: state.view2d,
        display: &state.display,
        strip: state.timeline.strip,
        show_stock: state.show_stock,
        keys: &state.keys,
    };
    let vm = PaletteVm::new(jobs, cx, &open.state.query);
    let len = vm.entries.len();
    open.state.clamp(len);
    let none = egui::Modifiers::NONE;
    let (down, up, enter) = ctx.input_mut(|i| {
        (
            i.consume_key(none, egui::Key::ArrowDown),
            i.consume_key(none, egui::Key::ArrowUp),
            i.consume_key(none, egui::Key::Enter),
        )
    });
    if down || up {
        open.state.step(if down { 1 } else { -1 }, len);
        open.moved = true;
    }
    let mut chosen = enter.then_some(open.state.selected);
    let p = Palette::get(state.dark);
    let modal_response = egui::Modal::new(egui::Id::new("PaletteModal"))
        .area(
            egui::Modal::default_area(egui::Id::new("PaletteModal"))
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 80.0)),
        )
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.heading(tr("palette-title"));
            let edit = egui::TextEdit::singleline(&mut open.state.query)
                .id(search_id())
                .hint_text(tr("palette-search"))
                .desired_width(f32::INFINITY);
            let r = ui.add(edit);
            if r.changed() {
                open.state.selected = 0;
            }
            if !r.has_focus() {
                r.request_focus();
            }
            ui.add_space(4.0);
            if vm.entries.is_empty() {
                ui.weak(tr("palette-none"));
            }
            egui::ScrollArea::vertical()
                .max_height(LIST_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (i, e) in vm.entries.iter().enumerate() {
                        ui.horizontal(|ui| {
                            // The right text, even empty, keeps the label at
                            // the left: egui centres a lone label.
                            let keys = e.keys.as_deref().unwrap_or_default();
                            let b = egui::Button::new(&e.label)
                                .selected(i == open.state.selected)
                                .min_size(egui::vec2(ROW_WIDTH, 0.0))
                                .right_text(egui::RichText::new(keys).color(c(p.weak_text)));
                            let resp = ui.add_enabled(e.enabled || e.checked, b);
                            if i == open.state.selected && open.moved {
                                resp.scroll_to_me(None);
                            }
                            if resp.clicked() && e.enabled {
                                chosen = Some(i);
                            }
                            let note = match (&e.reason, e.enabled) {
                                (Some(why), false) => why.clone(),
                                _ => e.place.clone(),
                            };
                            ui.label(egui::RichText::new(note).color(c(p.weak_text)));
                        });
                    }
                });
            ui.add_space(2.0);
            ui.weak(tr("palette-hint"));
        });
    open.moved = false;
    let closing = modal_response.should_close();
    if let Some(e) = chosen.and_then(|i| vm.entries.get(i)).filter(|e| e.enabled) {
        // The ribbon of the stage the row was read from runs it.
        match &e.action {
            Action::Run(a) => ribbon::run_action(a, vm.vm(e.stage), jobs, state, dialogs),
            Action::GoTo(g) => goto(g, state),
        }
        state.palette = Some(open);
        close(ctx, state);
    } else if closing {
        state.palette = Some(open);
        close(ctx, state);
    } else {
        state.palette = Some(open);
    }
}

/// Selects the object, shows the stage it belongs to and brings it into
/// view (#112).
fn goto(to: &Goto, state: &mut UiState) {
    let (stage, selection) = match to {
        Goto::Setup(id) => (Stage::Setup, Some(Selection::Setup(id.clone()))),
        Goto::Toolpath(id) => (Stage::Toolpaths, Some(Selection::Toolpath(id.clone()))),
        Goto::Body(id) => (Stage::Model, Some(Selection::Body(id.clone()))),
        Goto::Model => (Stage::Model, None),
        Goto::Fixture(setup) => {
            state.inspector_focus = Some("setup-fixtures");
            (Stage::Setup, Some(Selection::Setup(setup.clone())))
        }
        Goto::Tool { library, tool } => {
            state.library_tools.show();
            state.library_tools.select(library, Some(tool));
            (Stage::Library, None)
        }
    };
    state.stage = stage;
    let reveal = match (to, selection) {
        (_, Some(s)) => {
            state.selection = s.clone();
            Some(Reveal::Row(s))
        }
        (Goto::Model, None) => Some(Reveal::Model),
        _ => None,
    };
    state.reveal = reveal.map(|r| (r, REVEAL_FRAMES));
}

/// The hover text of the title bar button: the name and the keys.
pub fn tooltip() -> String {
    tr_args("title-commands-tooltip", &[("keys", &shortcut().text())])
}
