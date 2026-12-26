// SPDX-License-Identifier: MIT OR Apache-2.0

//! Moving, turning and sizing artwork in the 2D view (#138).

use super::artwork::{change, placed, sheet_with, whole};
use super::view2d::{at, button_at, drag};
use super::*;
use crate::plane::P2;
use crate::vm::artwork::drag::Grip;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};

const NONE: Modifiers = Modifiers::NONE;

/// The sample Sheet with `ids` selected, where a drag catches at nothing.
fn loose(name: &str, ids: &[&str]) -> Harness<'static, State> {
    let mut h = sheet_with(name, ids);
    app(&mut h).ui.view2d.snap = false;
    h.run_steps(3);
    h
}

/// Presses the left button at `from` and moves the pointer to `to`, without
/// letting go.
fn pull(h: &mut Harness<'static, State>, m: Modifiers, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.step();
    button_at(h, from, PointerButton::Primary, true, m);
    for k in 1..=4 {
        let q = from + (to - from) * (k as f32 / 4.0);
        h.event_modifiers(Event::PointerMoved(q), m);
        h.step();
    }
}

fn let_go(h: &mut Harness<'static, State>, m: Modifiers, q: Pos2) {
    button_at(h, q, PointerButton::Primary, false, m);
    h.step();
}

/// Lets go and waits for the edit.
fn drop_it(h: &mut Harness<'static, State>, m: Modifiers, q: Pos2) {
    change(h, "the drag", |h| let_go(h, m, q));
    h.run_steps(2);
}

/// Where the handle `g` is on the screen.
fn handle(h: &mut Harness<'static, State>, g: Grip) -> Pos2 {
    h.run_steps(2);
    let marks = &app(h).view.arrange.marks;
    marks
        .iter()
        .find(|m| m.0 == g)
        .unwrap_or_else(|| panic!("no {g:?}: {marks:?}"))
        .1
}

/// The middle of the artwork `id` in the scene, where the view shows it now.
fn middle(h: &mut Harness<'static, State>, id: &str) -> P2 {
    let s = snapshot(h);
    let scene = &s.scenes["s1"];
    let maps = app(h).view.arrange.maps(&s, "s1", scene);
    let k = scene.plane.pieces.iter().position(|p| p.artwork == id);
    let k = k.unwrap();
    let b = scene.plane.pieces[k].bounds();
    maps[k].apply([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn artwork_is_moved_with_the_pointer() {
    let mut h = loose("art-drag-move", &[]);
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    // On the lower side of the sign, which is not selected.
    let (from, to) = (at(&mut h, [5.0, -15.0]), at(&mut h, [17.0, -9.0]));
    pull(&mut h, NONE, from, to);
    assert_eq!(app(&mut h).ui.selection, whole(&["a2"]), "it is taken");
    // The view shows it there, and the project has not changed.
    let m = middle(&mut h, "a2");
    assert!(near(m[0], 12.0, 0.6) && near(m[1], 6.0, 0.6), "{m:?}");
    assert_eq!(snapshot(&mut h).revision, r);
    h.get_by_label("X by");
    h.get_by_label("Y by");
    drop_it(&mut h, NONE, to);
    let p = placed(&mut h, "a2");
    assert!(
        near(p.at[0].v, 12.0, 0.6) && near(p.at[1].v, 6.0, 0.6),
        "{p:?}"
    );
    // Round numbers, which the inspector shows.
    let tenth = p.at[0].v * 10.0;
    assert!(near(tenth, tenth.round(), 1e-6), "{p:?}");
    let x = crate::vm::fmt_num(p.at[0].v);
    assert!(h.query_all_by_value(&x).count() > 0, "{x}");
    let now = middle(&mut h, "a2");
    assert!(near(now[0], p.at[0].v, 1e-3) && near(now[1], p.at[1].v, 1e-3));
    // One step to undo.
    change(&mut h, "Undo", |h| {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z)
    });
    let p = placed(&mut h, "a2");
    assert_eq!([p.at[0].v, p.at[1].v], [0.0, 0.0]);
}

#[test]
fn a_typed_number_sets_a_drag_exactly() {
    let mut h = loose("art-drag-typed", &["a2"]);
    h.run_steps(3);
    let (from, to) = (at(&mut h, [0.0, -5.0]), at(&mut h, [8.0, 3.0]));
    // In the frame of what is selected, away from any line.
    pull(&mut h, NONE, from, to);
    for t in ["1", "2", ".", "5"] {
        h.event(Event::Text(t.into()));
    }
    h.step();
    h.key_press(Key::Tab);
    h.step();
    // The letters of the commands do nothing meanwhile.
    h.key_press(Key::D);
    h.event(Event::Text("-3".into()));
    h.run_steps(2);
    assert!(app(&mut h).view.camera.flat);
    let m = middle(&mut h, "a2");
    assert!(near(m[0], 12.5, 1e-6) && near(m[1], -3.0, 1e-6), "{m:?}");
    // Enter ends it, with the button still down.
    change(&mut h, "Enter", |h| h.key_press(Key::Enter));
    let_go(&mut h, NONE, to);
    h.run_steps(2);
    let p = placed(&mut h, "a2");
    assert_eq!([p.at[0].v, p.at[1].v], [12.5, -3.0]);
    assert_eq!(app(&mut h).ui.selection, whole(&["a2"]));
}

#[test]
fn esc_gives_a_drag_up() {
    let mut h = loose("art-drag-esc", &["a2"]);
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    let (from, to) = (at(&mut h, [0.0, -5.0]), at(&mut h, [20.0, 3.0]));
    pull(&mut h, NONE, from, to);
    assert!(near(middle(&mut h, "a2")[0], 20.0, 0.6));
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(middle(&mut h, "a2"), [0.0, 0.0]);
    assert_eq!(app(&mut h).ui.selection, whole(&["a2"]), "only the drag");
    let_go(&mut h, NONE, to);
    h.run_steps(5);
    assert_eq!(snapshot(&mut h).revision, r);
    // A text that is no number changes nothing either, and says so.
    pull(&mut h, NONE, from, to);
    h.event(Event::Text("4x".into()));
    h.step();
    let_go(&mut h, NONE, to);
    h.run_steps(5);
    assert_eq!(snapshot(&mut h).revision, r);
    let why = app(&mut h).ui.entry_error.clone().unwrap().1;
    assert!(why.starts_with("4x is not a number"), "{why}");
}

#[test]
fn a_handle_turns_and_shift_gives_steps() {
    let mut h = loose("art-drag-turn", &["a2"]);
    let from = handle(&mut h, Grip::Turn);
    let centre = at(&mut h, [0.0, 0.0]);
    // From above it to the left: a quarter turn, less a little.
    let to = centre + vec2(-80.0, -9.0);
    pull(&mut h, Modifiers::SHIFT, from, to);
    drop_it(&mut h, Modifiers::SHIFT, to);
    let p = placed(&mut h, "a2");
    assert_eq!(p.turn.v, 90.0);
    let m = middle(&mut h, "a2");
    assert!(
        near(m[0], 0.0, 0.01) && near(m[1], 0.0, 0.01),
        "it turned on the spot"
    );
    // A typed turn adds to it.
    let from = handle(&mut h, Grip::Turn);
    pull(&mut h, NONE, from, from + vec2(0.0, 40.0));
    h.event(Event::Text("-30".into()));
    h.step();
    drop_it(&mut h, NONE, from + vec2(0.0, 40.0));
    assert_eq!(placed(&mut h, "a2").turn.v, 60.0);
}

#[test]
fn corners_and_sides_size_the_artwork() {
    let mut h = loose("art-drag-size", &["a2"]);
    // The sign is 40 × 30. Its right side goes out by 10.
    let from = handle(&mut h, Grip::Size([1, 0]));
    let mm = |h: &mut Harness<'static, State>, x: f32| at(h, [x, 0.0]).x - at(h, [0.0, 0.0]).x;
    let to = from + vec2(mm(&mut h, 10.0), 0.0);
    pull(&mut h, NONE, from, to);
    // One is the row of the inspector.
    assert_eq!(h.query_all_by_label("Width").count(), 2);
    assert!(h.query_by_label("X by").is_none());
    drop_it(&mut h, NONE, to);
    let p = placed(&mut h, "a2");
    assert!(near(p.scale[0].v, 1.25, 0.01), "{p:?}");
    assert_eq!(p.scale[1].v, 1.0);
    // The other side stays.
    let s = snapshot(&mut h);
    let l = s.lying["s1"].iter().find(|l| l.artwork == "a2").unwrap();
    assert!(near(l.bounds.unwrap()[0], 40.0, 1e-3));
    // A corner with Shift keeps the proportions, and the typed width counts.
    let from = handle(&mut h, Grip::Size([-1, -1]));
    let to = from + vec2(-30.0, 11.0);
    pull(&mut h, Modifiers::SHIFT, from, to);
    h.event(Event::Text("100".into()));
    h.step();
    drop_it(&mut h, Modifiers::SHIFT, to);
    let q = placed(&mut h, "a2");
    assert!(near(q.scale[0].v, 2.5, 1e-9), "{q:?}");
    assert!(near(q.scale[1].v, 2.5 / p.scale[0].v, 1e-9), "{q:?}");
    // A click on a handle is no click beside the artwork.
    let q = handle(&mut h, Grip::Size([-1, -1]));
    button_at(&mut h, q, PointerButton::Primary, true, NONE);
    button_at(&mut h, q, PointerButton::Primary, false, NONE);
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, whole(&["a2"]));
}

#[test]
fn several_artworks_go_as_one() {
    let mut h = loose("art-drag-several", &["a2", "a3"]);
    let (from, to) = (at(&mut h, [0.0, -5.0]), at(&mut h, [0.0, -12.0]));
    pull(&mut h, NONE, from, to);
    h.event(Event::Text("0".into()));
    h.key_press(Key::Tab);
    h.event(Event::Text("-8".into()));
    h.step();
    drop_it(&mut h, NONE, to);
    for id in ["a2", "a3"] {
        let p = placed(&mut h, id);
        assert_eq!([p.at[0].v, p.at[1].v], [0.0, -8.0], "{id}");
    }
    // All of them back with one step.
    change(&mut h, "Undo", |h| {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z)
    });
    for id in ["a2", "a3"] {
        assert_eq!(placed(&mut h, id).at[1].v, 0.0, "{id}");
    }
}

/// While the worker calculates, a drag shows its result at once, the next one
/// starts from there, and the worker makes both when it comes to them (#131).
#[test]
fn a_drag_goes_on_while_a_job_runs() {
    let mut h = loose("art-drag-job", &["a2"]);
    h.run_steps(3);
    let hold = app(&mut h).jobs.hold();
    let r = snapshot(&mut h).revision;
    for k in 1..=2 {
        let y = -5.0 + 4.0 * (k - 1) as f32;
        let (from, to) = (at(&mut h, [0.0, y]), at(&mut h, [3.0, y + 4.0]));
        pull(&mut h, NONE, from, to);
        for t in ["6", "\t", "4"] {
            if t == "\t" {
                h.key_press(Key::Tab);
            } else {
                h.event(Event::Text(t.into()));
            }
            h.step();
        }
        let_go(&mut h, NONE, to);
        h.run_steps(3);
        let m = middle(&mut h, "a2");
        let k = f64::from(k);
        assert!(
            near(m[0], 6.0 * k, 1e-6) && near(m[1], 4.0 * k, 1e-6),
            "{m:?}"
        );
        assert_eq!(snapshot(&mut h).revision, r, "the worker waits");
    }
    drop(hold);
    super::editing::newer_from(&mut h, r, "both drags");
    h.run_steps(3);
    let p = placed(&mut h, "a2");
    assert_eq!([p.at[0].v, p.at[1].v], [12.0, 8.0]);
    let m = middle(&mut h, "a2");
    assert!(near(m[0], 12.0, 1e-3) && near(m[1], 8.0, 1e-3), "{m:?}");
}

/// Handles are for whole artwork in the 2D view, with no tool that waits.
#[test]
fn the_handles_are_there_only_when_they_work() {
    let mut h = loose("art-drag-none", &["a2"]);
    h.run_steps(3);
    let some = |h: &mut Harness<'static, State>| {
        h.run_steps(2);
        !app(h).view.arrange.marks.is_empty()
    };
    assert!(some(&mut h));
    h.key_press(Key::D);
    assert!(!some(&mut h), "in 3D");
    h.key_press(Key::D);
    assert!(some(&mut h));
    app(&mut h).ui.display.measure = Some(Default::default());
    assert!(!some(&mut h), "while Measure waits");
    // A drag does nothing then.
    let r = snapshot(&mut h).revision;
    let from = at(&mut h, [0.0, -5.0]);
    drag(&mut h, PointerButton::Primary, NONE, from, vec2(50.0, 0.0));
    h.run_steps(3);
    assert_eq!(snapshot(&mut h).revision, r);
    app(&mut h).ui.display.measure = None;
    app(&mut h).ui.stage = crate::vm::ribbon::Stage::Simulate;
    assert!(!some(&mut h), "over a simulation");
    // On a line of the sign.
    let from = at(&mut h, [5.0, -15.0]);
    drag(&mut h, PointerButton::Primary, NONE, from, vec2(50.0, 0.0));
    h.run_steps(3);
    assert_eq!(snapshot(&mut h).revision, r);
    app(&mut h).ui.stage = crate::vm::ribbon::Stage::Draw;
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    assert!(!some(&mut h));
}

/// A drag catches at the edge of the sheet, says so, and lets go with Alt.
#[test]
fn a_drag_catches_and_alt_lets_go() {
    let mut h = sheet_with("art-drag-snap", &["a2"]);
    app(&mut h).ui.view2d.grid = false;
    h.run_steps(3);
    // The sign is 40 wide in the middle of 120: 40 to the left it is at the
    // edge. The pointer stops a little before.
    let from = at(&mut h, [0.0, -5.0]);
    let to = at(&mut h, [-39.0, -5.0]);
    pull(&mut h, NONE, from, to);
    assert_eq!(middle(&mut h, "a2")[0], -40.0);
    h.get_by_label("X by");
    // Alt while the drag runs.
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    h.step();
    let m = middle(&mut h, "a2");
    assert!(near(m[0], -39.0, 0.3) && m[0] != -40.0, "{m:?}");
    h.event(Event::ModifiersChanged(NONE));
    h.step();
    assert_eq!(middle(&mut h, "a2")[0], -40.0);
    drop_it(&mut h, NONE, to);
    assert_eq!(placed(&mut h, "a2").at[0].v, -40.0);

    // The command switches it off.
    h.key_press(Key::S);
    h.run_steps(2);
    assert!(!app(&mut h).ui.view2d.snap);
    let from = at(&mut h, [-40.0, -5.0]);
    let to = at(&mut h, [-1.0, -5.0]);
    pull(&mut h, NONE, from, to);
    let m = middle(&mut h, "a2");
    assert!(near(m[0], -1.0, 0.3) && m[0] != 0.0, "{m:?}");
    h.key_press(Key::Escape);
    let_go(&mut h, NONE, to);
}
