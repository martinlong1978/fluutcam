// SPDX-License-Identifier: MIT OR Apache-2.0

//! The program timeline in the window (#59): clips, the menus, scrubbing,
//! and the strip's fold.

use super::editing::{click_menu, newer};
use super::*;
use crate::vm::playback::clock;
use egui::accesskit::Role;

fn with(name: &str) -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project(name));
    h.run_steps(2);
    h
}

/// The clip of a toolpath: its label also says its state.
fn clip<'a>(h: &'a Harness<'static, State>, name: &str) -> egui_kittest::Node<'a> {
    h.get_all_by_label_contains(" on the timeline: ")
        .find(|n| {
            let label = n.accesskit_node().label().unwrap_or_default();
            label.starts_with(name)
        })
        .unwrap_or_else(|| panic!("no clip {name}"))
}

fn slider<'a>(h: &'a Harness<'static, State>) -> egui_kittest::Node<'a> {
    h.get_by_label("Timeline position")
}

/// Presses at `x` points from the left of the strip's slider, drags to
/// `to` and lets go.
fn scrub(h: &mut Harness<'static, State>, x: f32, to: f32) {
    let r = slider(h).rect();
    let at = |x: f32| egui::pos2(r.left() + x, r.center().y);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.hover_at(at(x));
    h.event(button(at(x), true));
    h.run_steps(2);
    h.hover_at(at(to));
    h.run_steps(2);
    h.event(button(at(to), false));
    h.run_steps(2);
}

fn viewport_height(h: &Harness<'static, State>) -> f32 {
    h.get_by_label("3-D viewport").rect().height()
}

#[test]
fn there_is_no_strip_without_a_project() {
    let mut h = harness();
    h.run_steps(2);
    assert!(h.query_by_label("Timeline position").is_none());
}

#[test]
fn a_click_on_a_clip_selects_its_toolpath_and_on_a_setup_the_setup() {
    let mut h = with("block");
    clip(&h, "Pocket floor raster").click();
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t2".into()));
    h.get_by_label_contains("Setup on the timeline: Top")
        .click();
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
}

/// A right click selects the toolpath and opens the Browser's menu; its
/// Disable changes the clip, which then says so in the Browser's words.
#[test]
fn a_right_click_opens_the_menu_of_the_browser_row() {
    let mut h = with("block");
    clip(&h, "Pocket floor raster").click_secondary();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t2".into()));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    let row = menu_of(&mut h, |h| {
        // The inspector has the name too, at the right.
        h.get_all_by_label("Pocket floor raster")
            .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .unwrap()
            .click_secondary();
    });
    let of_clip = menu_of(&mut h, |h| {
        clip(h, "Pocket floor raster").click_secondary();
    });
    assert!(of_clip.iter().any(|l| l == "Duplicate"), "{of_clip:?}");
    assert_eq!(row, of_clip);
    clip(&h, "Pocket floor raster").click_secondary();
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Disable");
    newer(&mut h, r);
    h.run_steps(2);
    h.get_by_label("Pocket floor raster on the timeline: Disabled");
    // So does a Setup's.
    let on_strip = "Setup on the timeline: Top";
    h.get_by_label_contains(on_strip).click();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    let menu = menu_of(&mut h, |h| {
        h.get_by_label_contains(on_strip).click_secondary();
    });
    assert!(menu.iter().any(|l| l == "Detach from parent"), "{menu:?}");
}

/// The entries of the menu that `open` opens: the buttons there are more
/// of. Closes it again.
fn menu_of(
    h: &mut Harness<'static, State>,
    open: impl Fn(&mut Harness<'static, State>),
) -> Vec<String> {
    let buttons = |h: &Harness<'static, State>| -> Vec<String> {
        h.query_all_by_role(Role::Button)
            .filter_map(|n| n.accesskit_node().label())
            .collect()
    };
    let before = buttons(h);
    open(h);
    h.run_steps(3);
    let mut menu = buttons(h);
    for b in before {
        if let Some(i) = menu.iter().position(|m| *m == b) {
            menu.remove(i);
        }
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    menu
}

#[test]
fn a_clip_says_its_state_as_it_is_calculated_and_edited() {
    let mut h = with("block");
    h.get_by_label("Pocket floor raster on the timeline: Not calculated");
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    h.get_by_label("Pocket floor raster on the timeline: Calculated");
    h.get_by_label("Cut out on the timeline: Calculated with warnings");
    let r = snapshot(&mut h).revision;
    app(&mut h).edit(Edit::SetParam {
        toolpath: "t2".into(),
        path: "passes.stepover".into(),
        value: Some(fluut_model::PValue::Num(fluut_model::Num::float(1.5))),
    });
    newer(&mut h, r);
    h.run_steps(2);
    h.get_by_label("Pocket floor raster on the timeline: Inputs changed: recalculate");
}

/// Scrubbing on the Toolpaths stage highlights; nothing is simulated and
/// no job starts.
#[test]
fn scrubbing_without_a_simulation_selects_and_starts_nothing() {
    let mut h = with("block");
    for st in ["TOOLPATHS", "SIMULATE"] {
        stage(&mut h, st);
        let finished = app(&mut h).jobs.finished;
        let w = slider(&h).rect().width();
        scrub(&mut h, 3.0, w - 3.0);
        let a = app(&mut h);
        assert_eq!(a.ui.selection, Selection::Toolpath("t3".into()), "{st}");
        assert!(!a.jobs.is_busy());
        assert_eq!((a.jobs.finished, a.jobs.scrubbing), (finished, 0));
        let w = slider(&h).rect().width();
        scrub(&mut h, w - 3.0, 3.0);
        assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t1".into()));
    }
}

/// On the Simulate stage the strip moves the simulation, and the ribbon's
/// and the Simulation tab's controls move the strip's playhead.
#[test]
fn the_strip_and_the_playback_controls_have_one_playhead() {
    let mut h = with("block");
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    stage(&mut h, "SIMULATE");
    let end = app(&mut h).ui.playback.t;
    let total = clock(end);
    h.get_by_label(&format!("{total} / {total}"));
    let w = slider(&h).rect().width();
    scrub(&mut h, w * 0.9, w * 0.5);
    let t = app(&mut h).ui.playback.t;
    assert!(t > 0.0 && t < end, "{t} of {end}");
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    h.get_by_label(&format!("{} / {total}", clock(t)));
    // The stock of that time is shown.
    wait_for(&mut h, "the stock at the playhead", |h| {
        app(h).jobs.frame.as_ref().is_some_and(|f| f.t == t)
    });
    // Back to the start with the step buttons, by toolpath.
    app(&mut h).ui.step = Step::Toolpath;
    for _ in 0..4 {
        let back = h.get_by_label("Step back");
        if !back.accesskit_node().is_disabled() {
            back.click();
            h.run_steps(2);
        }
    }
    assert_eq!(app(&mut h).ui.playback.t, 0.0);
    h.get_by_label(&format!("0:00 / {total}"));
}

/// Going over to another simulated Setup shows that Setup's stock, not
/// the one shown before.
#[test]
fn scrubbing_into_another_setup_shows_its_stock() {
    let mut h = with("flipside");
    for id in ["s1", "s2"] {
        app(&mut h).jobs.simulate(id);
        settle(&mut h);
    }
    stage(&mut h, "SIMULATE");
    let w = slider(&h).rect().width();
    for (x, id) in [(w - 4.0, "s2"), (4.0, "s1"), (w - 4.0, "s2")] {
        scrub(&mut h, x, x);
        let a = app(&mut h);
        assert_eq!(a.ui.playback.setup.as_deref(), Some(id));
        let t = a.ui.playback.t;
        wait_for(&mut h, "the stock of the Setup", |h| {
            let f = app(h).jobs.frame.clone();
            f.is_some_and(|f| f.setup == id && f.t == t)
        });
    }
    // Selecting the other Setup in the Browser asks for its stock too.
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    wait_for(&mut h, "the stock of the Setup selected", |h| {
        app(h).jobs.frame.as_ref().is_some_and(|f| f.setup == "s1")
    });
}

/// The fold: the strip's own arrow, the ribbon and the palette's command
/// are one switch, and the viewport gets the room.
#[test]
fn the_strip_folds_to_one_line() {
    let mut h = with("block");
    stage(&mut h, "SIMULATE");
    let before = viewport_height(&h);
    h.get_by_role_and_label(Role::Button, "Timeline").click();
    h.run_steps(3);
    assert!(h.query_by_label("Timeline position").is_none());
    assert!(viewport_height(&h) > before + 20.0);
    // The totals stay.
    h.get_by_label("No time yet");
    h.get_by_label("Show the timeline").click();
    h.run_steps(3);
    slider(&h);
    h.get_by_label("Fold the timeline to one line").click();
    h.run_steps(3);
    assert!(h.query_by_label("Timeline position").is_none());
    assert!(!app(&mut h).ui.timeline.strip.open);
}

/// In a low window the strip is one line whatever was chosen, and the
/// choice comes back with the height.
#[test]
fn a_low_window_keeps_its_viewport() {
    let mut h = with("block");
    for (size, full) in [
        ((1440.0, 900.0), true),
        ((1280.0, 880.0), true),
        ((1024.0, 600.0), false),
        ((800.0, 480.0), false),
        ((1280.0, 720.0), true),
    ] {
        h.set_size(egui::vec2(size.0, size.1));
        h.run_steps(4);
        let shown = h.query_by_label("Timeline position").is_some();
        assert_eq!(shown, full, "{size:?}");
        assert!(app(&mut h).ui.timeline.strip.open);
        let height = viewport_height(&h);
        // One line of text in a low window; else the viewport keeps more
        // than twice the strip.
        let strip = app(&mut h).ui.timeline.height;
        if full {
            assert!(height > 2.0 * strip, "{size:?}: {height} {strip}");
        } else {
            assert!(strip <= 28.0, "{size:?}: {strip}");
        }
    }
}

/// The program is built once for a snapshot, not once a frame.
#[test]
fn frames_do_not_build_the_program_again() {
    let mut h = with("block");
    h.run_steps(2);
    let built = app(&mut h).ui.timeline.built;
    assert!(built > 0);
    let w = slider(&h).rect().width();
    scrub(&mut h, 3.0, w - 3.0);
    h.run_steps(10);
    assert_eq!(app(&mut h).ui.timeline.built, built);
}

/// The fold is kept for the next start, as the Getting started card is.
#[test]
fn the_fold_is_kept_between_runs() {
    use crate::updates::{Updates, now};
    use fluut_core::settings::Settings;
    let dir = temp("fold");
    let file = dir.join("settings.toml");
    let path = file.clone();
    let window = move || {
        let path = path.clone();
        Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(
                move |ui, app: &mut State| {
                    app.get_or_insert_with(|| {
                        FluutApp::new(ui.ctx(), None, None, Instant::now()).with_updates(
                            Updates::with(
                                Settings::load_from(&path),
                                Some(path.clone()),
                                std::sync::Arc::new(|_| unreachable!("no check")),
                                now,
                                std::sync::Arc::new(|| {}),
                                false,
                            ),
                        )
                    })
                    .frame(ui);
                },
                None,
            )
    };
    let mut h = window();
    h.step();
    assert!(app(&mut h).ui.timeline.strip.open);
    app(&mut h).ui.timeline.strip.open = false;
    h.run_steps(2);
    assert!(Settings::load_from(&file).timeline.folded);
    let mut h = window();
    h.step();
    assert!(!app(&mut h).ui.timeline.strip.open);
}
