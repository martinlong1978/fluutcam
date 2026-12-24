// SPDX-License-Identifier: MIT OR Apache-2.0

//! The simulation shows on the Simulate stage only (#214): every other
//! stage shows the model with the toolpaths. What works the playback opens
//! that stage, and **Show stock** is a command like any other.

use super::*;
use crate::ui::viewport::SimShown;
use crate::vm::ribbon::{Command, Stage};
use crate::vm::shortcuts::Chord;
use egui::accesskit::Role;

const OTHERS: [&str; 5] = ["MODEL", "SETUP", "TOOLPATHS", "POST", "LIBRARY"];

fn shown(h: &mut Harness<'static, State>) -> SimShown {
    app(h).view.sim
}

fn on(h: &mut Harness<'static, State>) -> Stage {
    app(h).ui.stage
}

/// Waits for the stock of the playhead.
fn stock_arrives(h: &mut Harness<'static, State>) {
    wait_for(h, "the stock at the playhead", |h| {
        let a = app(h);
        a.ui.playback.wanted(false).is_none()
            && a.jobs.scrubbing == 0
            && a.jobs.frame.as_ref().is_some_and(|f| f.blocks.is_some())
    });
    h.run_steps(2);
}

/// The block, with its simulation but on the Toolpaths stage.
fn left_simulate() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    stage(&mut h, "SIMULATE");
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    stock_arrives(&mut h);
    stage(&mut h, "TOOLPATHS");
    h
}

fn simulation_tab(h: &mut Harness<'static, State>) {
    let a = app(h);
    let tab = a.dock.find_tab(&Tab::Simulation).expect("a Simulation tab");
    let _ = a.dock.set_active_tab(tab);
    h.set_size(egui::vec2(1440.0, 1400.0));
    h.run_steps(3);
}

/// `act` from the Toolpaths stage opens the Simulate stage with the stock.
fn opens_simulate(
    h: &mut Harness<'static, State>,
    what: &str,
    act: impl FnOnce(&mut Harness<'static, State>),
) {
    stage(h, "TOOLPATHS");
    assert!(!shown(h).stock, "{what}");
    act(h);
    h.run_steps(3);
    assert_eq!(on(h), Stage::Simulate, "{what}");
    settle(h);
    stock_arrives(h);
    assert!(shown(h).stock, "{what}");
    app(h).ui.playback.playing = false;
}

#[test]
fn the_simulation_shows_on_the_simulate_stage_only() {
    let mut h = left_simulate();
    app(&mut h).ui.focus = Some([1.0, 2.0, 3.0]);
    for st in OTHERS {
        stage(&mut h, st);
        assert_eq!(shown(&mut h), SimShown::default(), "{st}");
    }
    stage(&mut h, "SIMULATE");
    let s = shown(&mut h);
    assert!(s.stock && s.tool.is_some(), "{s:?}");
    assert_eq!(s.finding, Some([1.0, 2.0, 3.0]));
}

#[test]
fn going_back_shows_the_same_place_and_calculates_nothing() {
    let mut h = left_simulate();
    stage(&mut h, "SIMULATE");
    let v = snapshot(&mut h).sims["s1"].duration;
    app(&mut h).ui.playback.seek(v / 2.0, v);
    h.run_steps(2);
    stock_arrives(&mut h);
    let before = shown(&mut h);
    let finished = app(&mut h).jobs.finished;
    stage(&mut h, "TOOLPATHS");
    h.run_steps(5);
    stage(&mut h, "SIMULATE");
    let a = app(&mut h);
    assert_eq!(a.ui.playback.t, v / 2.0);
    assert_eq!((a.jobs.finished, a.jobs.scrubbing), (finished, 0));
    assert_eq!(shown(&mut h), before);

    // A playback that runs waits where it was left.
    app(&mut h).ui.playback.toggle(v);
    h.run_steps(2);
    stage(&mut h, "TOOLPATHS");
    let t = app(&mut h).ui.playback.t;
    h.run_steps(10);
    let pb = &app(&mut h).ui.playback;
    assert!(!pb.playing);
    assert_eq!(pb.t, t);
}

#[test]
fn the_controls_of_the_simulation_tab_open_simulate() {
    let mut h = left_simulate();
    simulation_tab(&mut h);
    // The playback is at the end, so Back first; Play runs to the end again.
    for label in ["Back", "Forward", "Play"] {
        opens_simulate(&mut h, label, |h| {
            h.get_by_role_and_label(Role::Button, label).click();
        });
    }
    let top = h
        .get_by_role_and_label(Role::Button, "Play")
        .rect()
        .bottom();
    let bottom = h.get_by_label("Findings").rect().top();
    opens_simulate(&mut h, "a clip", |h| {
        h.get_all_by_role_and_label(Role::Button, "Pocket floor raster")
            .find(|n| n.rect().top() >= top && n.rect().bottom() <= bottom)
            .expect("the clip of the Simulation tab")
            .click();
    });
    opens_simulate(&mut h, "the slider", |h| {
        let r = h
            .get_all_by_role(Role::Slider)
            .find(|n| n.rect().top() >= top && n.rect().bottom() <= bottom)
            .expect("the slider of the Simulation tab")
            .rect();
        let at = egui::pos2(r.left() + r.width() * 0.3, r.center().y);
        h.hover_at(at);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
    });
}

#[test]
fn the_keys_of_the_playback_open_simulate() {
    let mut h = left_simulate();
    for (c, key) in [
        (Command::StepBack, egui::Key::F6),
        (Command::StepForward, egui::Key::F8),
        (Command::PlayPause, egui::Key::F7),
    ] {
        let chord = Chord::plain(key.name());
        app(&mut h).ui.keys.set(c, Some(chord)).unwrap();
        opens_simulate(&mut h, c.id(), |h| h.key_press(key));
    }
}

#[test]
fn dragging_on_the_timeline_opens_simulate() {
    let mut h = left_simulate();
    opens_simulate(&mut h, "the timeline", |h| {
        let r = h.get_by_label("Timeline position").rect();
        let at = |f: f32| egui::pos2(r.left() + r.width() * f, r.center().y);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.hover_at(at(0.8));
        h.event(button(at(0.8), true));
        h.run_steps(2);
        h.hover_at(at(0.4));
        h.run_steps(2);
        h.event(button(at(0.4), false));
    });
}

#[test]
fn a_click_on_a_finding_opens_simulate() {
    let zero = "zero        = { x = \"stock_left\" }";
    let clamp = format!(
        "{zero}\nfixtures = [{{ kind = \"clamp\", min = [26, 3, 0], max = [27, 4, 8.7] }}]"
    );
    let mut h = super::findings::simulated("flipside", "leave_finding", &[(zero, &clamp)]);
    stock_arrives(&mut h);
    opens_simulate(&mut h, "a finding", |h| {
        h.get_by_label_contains("the tool meets the clamp").click();
    });
    assert!(shown(&mut h).finding.is_some());
}

#[test]
fn simulating_from_another_stage_opens_simulate() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    // The inspector's button, then the viewport's menu.
    h.get_by_label("Pocket floor raster").click();
    h.run_steps(2);
    stage(&mut h, "TOOLPATHS");
    h.get_all_by_role_and_label(Role::Button, "Simulate")
        .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .expect("the inspector's")
        .click();
    h.run_steps(2);
    assert_eq!(on(&mut h), Stage::Simulate);
    settle(&mut h);
    stock_arrives(&mut h);
    assert!(shown(&mut h).stock);
    stage(&mut h, "MODEL");
    viewport_menu(&mut h);
    h.get_all_by_role_and_label(Role::Button, "Simulate")
        .last()
        .expect("the viewport menu's")
        .click();
    h.run_steps(2);
    assert_eq!(on(&mut h), Stage::Simulate);
}

fn viewport_menu(h: &mut Harness<'static, State>) {
    let at = h.get_by_label("3-D viewport").rect().center();
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(3);
}

fn menu_show_stock(h: &mut Harness<'static, State>) {
    viewport_menu(h);
    h.get_all_by_role_and_label(Role::CheckBox, "Show stock")
        .last()
        .expect("the viewport menu's")
        .click();
    h.run_steps(3);
}

#[test]
fn show_stock_is_one_command_in_every_place() {
    let mut h = left_simulate();
    stage(&mut h, "SIMULATE");
    // The ribbon.
    h.get_by_role_and_label(Role::Button, "Show stock").click();
    h.run_steps(3);
    assert!(!app(&mut h).ui.show_stock && !shown(&mut h).stock);
    assert_eq!(shown(&mut h).tool, None);
    // The viewport's menu.
    menu_show_stock(&mut h);
    assert!(app(&mut h).ui.show_stock && shown(&mut h).stock);
    // The command palette.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("show stock".into()));
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(!app(&mut h).ui.show_stock);
    // A key of the user's.
    let c = Command::ShowStock;
    app(&mut h)
        .ui
        .keys
        .set(c, Some(Chord::plain("F9")))
        .unwrap();
    h.key_press(egui::Key::F9);
    h.run_steps(3);
    assert!(app(&mut h).ui.show_stock);
    // The check box of the Simulation tab is the same switch.
    simulation_tab(&mut h);
    h.get_by_role_and_label(Role::CheckBox, "Show stock")
        .click();
    h.run_steps(3);
    assert!(!app(&mut h).ui.show_stock && !shown(&mut h).stock);
}

/// On another stage the stock is not shown, so the command shows it: it
/// opens the Simulate stage and never switches the stock off unseen.
#[test]
fn show_stock_from_another_stage_shows_the_stock() {
    let mut h = left_simulate();
    for _ in 0..2 {
        opens_simulate(&mut h, "the viewport menu", menu_show_stock);
        assert!(app(&mut h).ui.show_stock);
    }
    app(&mut h).ui.show_stock = false;
    opens_simulate(&mut h, "switched off before", menu_show_stock);
}

#[test]
fn show_stock_waits_for_a_simulation() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    stage(&mut h, "SIMULATE");
    let b = h.get_by_role_and_label(Role::Button, "Show stock");
    assert!(b.accesskit_node().is_disabled());
}
