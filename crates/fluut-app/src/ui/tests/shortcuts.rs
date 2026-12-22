// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Keyboard shortcuts and Undo history windows, and going to an object
//! from the command palette (#112).

use super::editing::{choose, enter, newer};
use super::*;
use crate::vm::ribbon::{Command, Stage};
use crate::vm::shortcuts::Chord;

const CTRL: egui::Modifiers = egui::Modifiers::COMMAND;

fn block() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    settle(&mut h);
    h
}

/// The first widget labelled `label`. A button with text at its right end
/// has a space after its label.
fn labelled<'a>(h: &'a Harness<'static, State>, label: &'a str) -> Option<egui_kittest::Node<'a>> {
    let wanted = move |n: &egui_kittest::kittest::AccessKitNode<'_>| {
        n.label().is_some_and(|l| l.trim_end() == label)
    };
    h.query_all(egui_kittest::kittest::By::new().predicate(wanted))
        .next()
}

/// Clicks the button `label` once it takes input.
fn click(h: &mut Harness<'static, State>, label: &str) {
    at_rest(h, label, |h| labelled(h, label).map(place));
    labelled(h, label).unwrap().click();
    sync(h);
}

fn press(h: &mut Harness<'static, State>, modifiers: egui::Modifiers, key: egui::Key) {
    h.key_press_modifiers(modifiers, key);
    sync(h);
}

/// Opens the shortcuts window from the Library stage, narrowed to `filter`.
fn keys_window(h: &mut Harness<'static, State>, filter: &str) {
    if !app(h).ui.keys_window.open {
        stage(h, "LIBRARY");
        click(h, "Keyboard shortcuts");
    }
    enter(h, "Search commands or keys", filter);
}

fn chords(h: &mut Harness<'static, State>, c: Command) -> Vec<String> {
    let keys = app(h).ui.keys.chords(c);
    keys.iter().map(|k| k.text_for(false)).collect()
}

#[test]
fn a_new_key_runs_the_command_and_the_old_one_does_not() {
    let mut h = block();
    keys_window(&mut h, "stock");
    click(&mut h, "Change");
    assert_eq!(app(&mut h).ui.keys_window.recording, Some(Command::Stock));
    press(&mut h, CTRL, egui::Key::R);
    assert_eq!(chords(&mut h, Command::Stock), ["Ctrl+R"]);
    app(&mut h).ui.selection = Selection::None;
    stage(&mut h, "MODEL");
    press(&mut h, CTRL, egui::Key::R);
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    // One back to its default.
    keys_window(&mut h, "stock");
    click(&mut h, "Default");
    assert_eq!(chords(&mut h, Command::Stock), Vec::<String>::new());
}

#[test]
fn a_key_in_use_is_shown_and_refused_or_taken() {
    let mut h = block();
    keys_window(&mut h, "stock");
    click(&mut h, "Change");
    press(&mut h, CTRL, egui::Key::O);
    // Recording: Open did not run.
    assert!(!app(&mut h).dialogs.is_open());
    h.get_by_label_contains("is used by Open");
    click(&mut h, "Keep it as it is");
    assert_eq!(chords(&mut h, Command::Stock), Vec::<String>::new());
    click(&mut h, "Change");
    press(&mut h, CTRL, egui::Key::O);
    click(&mut h, "Use it for Stock");
    assert_eq!(chords(&mut h, Command::Stock), ["Ctrl+O"]);
    assert_eq!(chords(&mut h, Command::Open), Vec::<String>::new());
    click(&mut h, "Reset all to defaults");
    assert_eq!(chords(&mut h, Command::Open), ["Ctrl+O"]);
    assert!(!app(&mut h).ui.keys.any_changed());
}

#[test]
fn escape_stops_recording_and_reserved_keys_are_refused() {
    let mut h = block();
    keys_window(&mut h, "stock");
    click(&mut h, "Change");
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert_eq!(app(&mut h).ui.keys_window.recording, None);
    assert!(!app(&mut h).ui.keys.any_changed());
    click(&mut h, "Change");
    press(&mut h, CTRL, egui::Key::K);
    h.get_by_label_contains("open the command palette");
    assert!(app(&mut h).ui.palette.is_none());
    assert!(!app(&mut h).ui.keys.any_changed());
}

#[test]
fn a_plain_key_is_left_to_a_text_field() {
    let mut h = block();
    app(&mut h)
        .ui
        .keys
        .set(Command::Stock, Some(Chord::plain("Q")))
        .unwrap();
    app(&mut h).ui.selection = Selection::None;
    keys_window(&mut h, "x");
    at_rest(&mut h, "search", |h| {
        h.query_by_label("Search commands or keys").map(place)
    });
    h.get_by_label("Search commands or keys").focus();
    h.run_steps(2);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Q);
    assert_eq!(app(&mut h).ui.selection, Selection::None);
    app(&mut h).ui.keys_window.open = false;
    h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    sync(&mut h);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Q);
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
}

#[test]
fn changed_keys_are_kept_in_the_settings_file() {
    let dir = std::env::temp_dir().join(format!("fluut-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("settings.toml");
    let updates = |settings| {
        Updates::with(
            settings,
            Some(file.clone()),
            std::sync::Arc::new(|_| Err(fluut_core::update::UpdateError::NoKey)),
            crate::updates::now,
            std::sync::Arc::new(|| {}),
            false,
        )
    };
    let start = |settings: fluut_core::settings::Settings| {
        let kept = updates(settings);
        let mut kept = Some(kept);
        let mut h = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(
                move |ui, app: &mut State| {
                    app.get_or_insert_with(|| {
                        FluutApp::new(ui.ctx(), None, None, Instant::now())
                            .with_updates(kept.take().expect("built once"))
                    })
                    .frame(ui);
                },
                None,
            );
        h.step();
        h
    };
    let mut h = start(Default::default());
    app(&mut h)
        .ui
        .keys
        .set(Command::Stock, Some(Chord::ctrl("R")))
        .unwrap();
    h.step();
    let stored = fluut_core::settings::Settings::load_from(&file);
    assert_eq!(stored.shortcuts["setup.stock"], ["Ctrl+R"]);
    let mut again = start(stored);
    assert_eq!(chords(&mut again, Command::Stock), ["Ctrl+R"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Three steps: the toolpaths of `block` with three copies of the first.
fn three_steps(h: &mut Harness<'static, State>) -> usize {
    let count = snapshot(h).project.setups[0].toolpaths.len();
    for _ in 0..3 {
        app(h).ui.selection = Selection::Toolpath("t1".into());
        let r = snapshot(h).revision;
        app(h).jobs.duplicate_toolpath("t1");
        newer(h, r);
        settle(h);
    }
    assert_eq!(snapshot(h).undo_labels.len(), 3);
    count
}

#[test]
fn the_history_goes_back_and_forward_in_one_action() {
    let mut h = block();
    let count = three_steps(&mut h);
    let toolpaths = |h: &mut Harness<'static, State>| snapshot(h).project.setups[0].toolpaths.len();
    click(&mut h, "History");
    let r = snapshot(&mut h).revision;
    click(&mut h, "Start of the history");
    newer(&mut h, r);
    settle(&mut h);
    assert_eq!(toolpaths(&mut h), count);
    assert_eq!(snapshot(&mut h).redo_labels.len(), 3);
    let second = format!("2. {}", snapshot(&mut h).redo_labels[1]);
    let r = snapshot(&mut h).revision;
    click(&mut h, &second);
    newer(&mut h, r);
    settle(&mut h);
    assert_eq!(toolpaths(&mut h), count + 2);
    assert_eq!(snapshot(&mut h).undo_labels.len(), 2);
}

#[test]
fn the_history_waits_while_a_job_runs() {
    let mut h = block();
    three_steps(&mut h);
    click(&mut h, "History");
    app(&mut h).jobs.calculate(crate::jobs::CalcTargets::All);
    // The frame after the job started, before it can end.
    assert!(app(&mut h).jobs.is_busy());
    h.step();
    if app(&mut h).jobs.is_busy() {
        h.get_by_label_contains("A job is running");
        assert!(
            labelled(&h, "Start of the history")
                .unwrap()
                .accesskit_node()
                .is_disabled()
        );
        app(&mut h).jobs.travel(-3);
    }
    settle(&mut h);
    assert_eq!(snapshot(&mut h).undo_labels.len(), 3);
}

/// Opens the palette, types `query` and clicks the row `label`.
fn go_to(h: &mut Harness<'static, State>, query: &str, label: &str) {
    press(h, CTRL, egui::Key::K);
    h.event(egui::Event::Text(query.to_owned()));
    sync(h);
    click(h, label);
    settle(h);
}

#[test]
fn going_to_a_toolpath_selects_it_and_shows_its_stage_and_row() {
    let mut h = block();
    let name = snapshot(&mut h).project.setups[0].toolpaths[1].name.clone();
    let id = snapshot(&mut h).project.setups[0].toolpaths[1].id.clone();
    stage(&mut h, "MODEL");
    go_to(&mut h, &name, &format!("Go to {name}"));
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath(id));
    assert_eq!(app(&mut h).ui.stage, Stage::Toolpaths);
    assert!(h.query_all_by_label(&name).next().is_some());
}

#[test]
fn going_to_a_setup_shows_the_setup_stage() {
    let mut h = block();
    let name = snapshot(&mut h).project.setups[0].name.clone();
    app(&mut h).ui.selection = Selection::None;
    go_to(&mut h, &name, &format!("Go to {name}"));
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    assert_eq!(app(&mut h).ui.stage, Stage::Setup);
}

#[test]
fn going_to_a_tool_opens_the_tools_window_at_it() {
    let mut h = block();
    let tool = snapshot(&mut h).tool_entries[0].lib.tools[0].clone();
    go_to(&mut h, &tool.name, &format!("Go to {}", tool.name));
    assert_eq!(app(&mut h).ui.stage, Stage::Library);
    let w = &app(&mut h).ui.library_tools;
    assert!(w.open);
    let chosen = w.selected.as_ref().and_then(|s| s.tool.clone());
    assert_eq!(chosen, Some(tool.id));
}

#[test]
fn a_long_browser_scrolls_to_the_row() {
    let mut h = block();
    for _ in 0..45 {
        let r = snapshot(&mut h).revision;
        app(&mut h).jobs.duplicate_toolpath("t1");
        newer(&mut h, r);
        settle(&mut h);
    }
    // The last row of the first Setup is below the end of the Browser.
    let last = snapshot(&mut h).project.setups[0]
        .toolpaths
        .last()
        .unwrap()
        .clone();
    let shown = |h: &mut Harness<'static, State>| {
        h.query_all_by_label(&last.name)
            .any(|n| n.rect().bottom() < 880.0 && n.rect().top() > 100.0)
    };
    assert!(!shown(&mut h), "the row starts out of view");
    go_to(&mut h, &last.name, &format!("Go to {}", last.name));
    at_rest(&mut h, "the row", |h| {
        h.query_all_by_label(&last.name).next().map(place)
    });
    assert!(shown(&mut h));
}

#[test]
fn going_to_a_fixture_points_at_its_setups_fixtures() {
    let mut h = harness();
    h.step();
    open(&mut h, project("flipside"));
    settle(&mut h);
    stage(&mut h, "SETUP");
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    app(&mut h).ui.inspector_focus = Some("setup-fixtures");
    let r = snapshot(&mut h).revision;
    choose(&mut h, "Add", "Chuck");
    newer(&mut h, r);
    stage(&mut h, "MODEL");
    app(&mut h).ui.selection = Selection::None;
    app(&mut h).ui.inspector_focus = None;
    go_to(&mut h, "chuck 1", "Go to Chuck 1");
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    assert_eq!(app(&mut h).ui.stage, Stage::Setup);
    assert_eq!(app(&mut h).ui.inspector_focus, Some("setup-fixtures"));
}

#[test]
fn going_to_a_body_selects_it_in_the_model_stage() {
    let mut h = block();
    let body = snapshot(&mut h).project.geometry[0].bodies[0].clone();
    let name = body
        .name
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Body {}", body.id));
    stage(&mut h, "SETUP");
    go_to(&mut h, &name, &format!("Go to {name}"));
    assert_eq!(app(&mut h).ui.selection, Selection::Body(body.id));
    assert_eq!(app(&mut h).ui.stage, Stage::Model);
}
