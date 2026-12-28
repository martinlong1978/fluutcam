// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Machines window: the list, a copy of a built-in machine, the form,
//! saving, undo and the way in from a Setup (spec 02 §2.3).

use super::editing::enter;
use super::*;
use egui::accesskit::Role;

/// A copy of `flipside` (a project machine used by both Setups) in a fresh
/// folder; returns its project file.
pub(super) fn flipside(name: &str) -> PathBuf {
    let from = project("flipside");
    let from = from.parent().unwrap();
    let to = std::env::temp_dir()
        .join("fluut-app-machines-ui")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&to);
    copy_dir(from, &to);
    to.join("flipside.fluut")
}

pub(super) fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// Steps until the snapshot satisfies `done` (edits run on the worker).
pub(super) fn until(
    h: &mut Harness<'static, State>,
    done: impl Fn(&crate::session::Snapshot) -> bool,
) {
    for _ in 0..2000 {
        h.step();
        if app(h).jobs.snapshot.as_deref().is_some_and(&done) {
            h.run_steps(3);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the snapshot did not change");
}

fn open_window(h: &mut Harness<'static, State>) {
    stage(h, "LIBRARY");
    h.get_by_label("Machines").click();
    h.run_steps(3);
    assert!(app(h).ui.machines.open);
}

pub(super) fn opened(name: &str) -> (Harness<'static, State>, PathBuf) {
    let file = flipside(name);
    let mut h = harness();
    h.step();
    open(&mut h, file.clone());
    (h, file.parent().unwrap().to_path_buf())
}

/// Makes a copy of the selected built-in machine and waits until the
/// window shows it.
fn copy_selected(h: &mut Harness<'static, State>) {
    h.get_by_label("Make a copy to edit").click();
    until(h, |s| {
        s.machines
            .iter()
            .any(|m| m.reference == "user/generic-3axis-router-copy@1")
    });
    h.run_steps(3);
}

#[test]
fn machines_is_enabled_with_a_project_and_lists_every_machine() {
    let (mut h, _) = opened("list");
    stage(&mut h, "LIBRARY");
    assert!(enabled(&h, "Machines"));
    assert!(enabled(&h, "Tools") && enabled(&h, "Posts"));
    open_window(&mut h);
    h.get_all_by_label("Generic 3-axis router").next().unwrap();
    h.get_by_label("Generic router with rotary axis");
    h.get_by_label("Router with rotary axis");
    // The project uses its machine; the built-ins are not used.
    h.get_by_label("Used by: The project");
    assert_eq!(h.query_all_by_label("Not used by the project").count(), 2);
    // The first is selected: a built-in machine is read-only.
    h.get_by_label("Built-in machines cannot be changed. Make a copy to change it.");
    assert!(
        h.get_by_role_and_label(Role::TextInput, "Max cutting feed")
            .accesskit_node()
            .is_disabled()
    );
    assert!(!enabled(&h, "Save"));
}

#[test]
fn a_copy_of_a_built_in_machine_is_edited_saved_and_offered_to_setups() {
    let (mut h, dir) = opened("copy");
    open_window(&mut h);
    copy_selected(&mut h);
    let file = dir.join("machines/generic-3axis-router-copy.machine.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("extends = \"fluut/generic-3axis-router@1\""),
        "{text}"
    );
    h.get_by_label_contains("Made user/generic-3axis-router-copy in machines/");
    h.get_by_label("Extends fluut/generic-3axis-router@1: an empty field takes its value.");
    enter(&mut h, "Machine name", "Shop router");
    enter(&mut h, "Max cutting feed", "8000");
    assert!(enabled(&h, "Save"));
    h.get_by_label("Save").click();
    until(&mut h, |s| {
        s.machines.iter().any(|m| m.name == "Shop router")
    });
    h.get_by_label("Saved machines/generic-3axis-router-copy.machine.toml.");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("max_cut = 8000"), "{text}");
    assert!(text.contains("name    = \"Shop router\""), "{text}");
    assert!(
        !text.contains("max_rapid"),
        "the parent's value stays with it: {text}"
    );
    assert!(!enabled(&h, "Save"));
    // Saving is not a change to the project.
    assert!(!snapshot(&mut h).dirty);
}

#[test]
fn a_wrong_entry_shows_its_error_and_is_not_saved() {
    let (mut h, dir) = opened("errors");
    open_window(&mut h);
    h.get_by_label("Router with rotary axis").click();
    h.run_steps(3);
    let file = dir.join("machines/router-4x.machine.toml");
    let before = std::fs::read_to_string(&file).unwrap();
    enter(&mut h, "Max cutting feed", "fast");
    h.get_by_label("Not a number.");
    h.get_by_label("Save").click();
    h.run_steps(3);
    h.get_by_label("Not saved: correct the fields marked in red.");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
}

#[test]
fn ctrl_z_steps_back_in_the_window_not_in_the_project() {
    let (mut h, _) = opened("undo");
    open_window(&mut h);
    h.get_by_label("Router with rotary axis").click();
    h.run_steps(3);
    enter(&mut h, "Max cutting feed", "9000");
    let rev = snapshot(&mut h).revision;
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    let e = app(&mut h).ui.machines.editor.clone().unwrap();
    assert_eq!(e.form.max_cut, "10000");
    assert!(e.can_redo());
    assert_eq!(snapshot(&mut h).revision, rev);
    h.get_by_label("Redo change").click();
    h.run_steps(2);
    assert_eq!(
        app(&mut h)
            .ui
            .machines
            .editor
            .as_ref()
            .unwrap()
            .form
            .max_cut,
        "9000"
    );
}

#[test]
fn closing_with_changes_asks_first() {
    let (mut h, _) = opened("close");
    open_window(&mut h);
    h.get_by_label("Router with rotary axis").click();
    h.run_steps(3);
    enter(&mut h, "Max cutting feed", "9000");
    h.get_by_label("Close").click();
    h.run_steps(3);
    h.get_by_label("This machine has changes that are not saved.");
    h.get_by_label("Keep editing").click();
    h.run_steps(2);
    assert!(app(&mut h).ui.machines.open);
    h.get_by_label("Close").click();
    h.run_steps(2);
    h.get_by_label("Discard changes").click();
    h.run_steps(3);
    assert!(!app(&mut h).ui.machines.open);
}

#[test]
fn edit_machine_on_a_setup_opens_its_machine() {
    let (mut h, _) = opened("from-setup");
    h.get_all_by_label("Bottom")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    // The menu's entry: the inspector of the Setup the right-click
    // selected has its commands in a menu of its own (#227).
    assert_eq!(h.get_all_by_label("Edit machine…").count(), 1);
    h.get_all_by_label("Edit machine…").last().unwrap().click();
    h.run_steps(4);
    let w = &app(&mut h).ui.machines;
    assert!(w.open);
    let e = w.editor.as_ref().unwrap();
    assert_eq!(e.form.id, "shop/router-4x");
    // Setups use it, so the id is locked.
    assert!(e.id_locked);
    h.get_by_label("The project uses this machine, so its id cannot change.");
}

#[test]
fn a_rotary_axis_is_added_with_its_fields() {
    let (mut h, dir) = opened("axis");
    open_window(&mut h);
    h.get_by_label("Router with rotary axis").click();
    h.run_steps(3);
    // The form scrolls: bring each control into view before clicking it.
    h.get_by_label("Add rotary axis").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Add rotary axis").click();
    h.run_steps(3);
    h.get_by_label("Axis B");
    // Y and Z of each axis; X is along it (#215).
    assert_eq!(
        h.query_all_by_role_and_label(Role::TextInput, "Centre")
            .count(),
        4
    );
    // An axis that turns without limit may ask to be turned back (#120).
    let unwind = |h: &Harness<'static, State>| {
        h.query_all_by_role_and_label(Role::CheckBox, "Unwind after a toolpath")
            .count()
    };
    assert_eq!(unwind(&h), 2);
    h.query_all_by_role_and_label(Role::CheckBox, "Turns without limit")
        .nth(1)
        .unwrap()
        .scroll_to_me();
    h.run_steps(3);
    h.query_all_by_role_and_label(Role::CheckBox, "Turns without limit")
        .nth(1)
        .unwrap()
        .click();
    h.run_steps(3);
    // A limited axis always goes back: no setting to ask for it.
    assert_eq!(unwind(&h), 1);
    // A limited axis needs its limits.
    assert!(h.query_all_by_label("Needed.").count() >= 1);
    assert_eq!(
        h.query_all_by_role_and_label(Role::TextInput, "Limits")
            .count(),
        2
    );
    {
        let w = &mut app(&mut h).ui.machines;
        let e = w.editor.as_mut().unwrap();
        e.edit(crate::vm::machines::Field::Axes, |f| {
            f.axes[1].limits = ["-90".into(), "90".into()];
            f.axes[1].parallel_to = "Y".into();
        });
    }
    h.run_steps(2);
    h.get_by_label("Save").click();
    h.run_steps(3);
    h.get_by_label("Saved machines/router-4x.machine.toml.");
    let text = std::fs::read_to_string(dir.join("machines/router-4x.machine.toml")).unwrap();
    assert_eq!(text.matches("[[axis.rotary]]").count(), 2, "{text}");
    assert_eq!(text.matches("centre").count(), 1, "{text}");
    assert!(text.contains("limits_deg = [-90, 90]"), "{text}");
    assert!(
        text.starts_with("# A router with a continuous A axis"),
        "{text}"
    );
}

/// Whether any toolpath has the diagnostic `code`.
fn has(s: &crate::session::Snapshot, code: &str) -> bool {
    s.diagnostics.values().flatten().any(|d| d.code == code)
}

#[test]
fn a_saved_machine_is_in_the_machine_list_and_its_limits_are_checked_at_once() {
    // `block` is on the generic router; its tool cuts at 2000 mm/min.
    let from = project("block");
    let to = std::env::temp_dir()
        .join("fluut-app-machines-ui")
        .join(format!("checks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&to);
    copy_dir(from.parent().unwrap(), &to);
    let mut h = harness();
    h.step();
    open(&mut h, to.join("block.fluut"));
    open_window(&mut h);
    copy_selected(&mut h);
    enter(&mut h, "Max cutting feed", "1500");
    h.get_by_label("Save").click();
    h.run_steps(3);
    // The Project machine list offers it; choose it as the title bar does.
    let s = snapshot(&mut h);
    let copy = "user/generic-3axis-router-copy@1";
    assert!(s.machines.iter().any(|m| m.reference == copy));
    let e = fluut_model::edit::Edit::SetMachine(copy.into());
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(e));
    until(&mut h, |s| has(s, "param.tool_params.feed.machine_max"));
    // A faster machine: the warning goes once it is saved.
    enter(&mut h, "Max cutting feed", "3000");
    h.get_by_label("Save").click();
    until(&mut h, |s| !has(s, "param.tool_params.feed.machine_max"));
}

#[test]
fn the_form_uses_the_shared_help_mark_for_every_field() {
    let (mut h, _) = opened("helpmarks");
    open_window(&mut h);
    copy_selected(&mut h);
    // The shared (i), not a text "(i)" with a tooltip (#24, #25).
    assert!(h.get_all_by_label("About this setting").count() >= 5);
    assert!(h.query_by_label("(i)").is_none());
    // The form comes last in the tree, after the inspector's marks, and the
    // post options last in the form: `back` counts from the end.
    let open_mark = |h: &mut Harness<'static, State>, back: usize| {
        let n = h.get_all_by_label("About this setting").count() - 1 - back;
        h.get_all_by_label("About this setting")
            .nth(n)
            .unwrap()
            .scroll_to_me();
        h.run_steps(3);
        h.get_all_by_label("About this setting")
            .nth(n)
            .unwrap()
            .click();
        h.input_mut().events.push(egui::Event::PointerGone);
        h.run_steps(3);
    };
    // A post option's help is the post's own text (#111).
    open_mark(&mut h, 0);
    h.get_by_label_contains("How long to wait after the spindle starts");
    let choices = crate::posts::choices();
    let post = choices.iter().find(|c| c.id == "fluut/gcode").unwrap();
    let options = post.options.len();
    open_mark(&mut h, options);
    h.get_by_label_contains("At the end of each program, Z goes up");
}

/// The choice the "Tool change" list shows.
fn style_shown(h: &Harness<'static, State>) -> Option<String> {
    h.get_by_role_and_label(Role::ComboBox, "Tool change")
        .value()
}

/// Opens the "Tool change" list.
fn open_styles(h: &mut Harness<'static, State>) {
    h.get_by_role_and_label(Role::ComboBox, "Tool change")
        .scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::ComboBox, "Tool change")
        .click();
    h.run_steps(3);
}

/// Opens the "Tool change" list and picks `option` (#80).
fn pick_style(h: &mut Harness<'static, State>, option: &str) {
    open_styles(h);
    h.get_by_label(option).click();
    h.run_steps(3);
}

#[test]
fn the_tool_change_style_offers_the_posts_choices_and_is_saved() {
    let (mut h, dir) = opened("style");
    open_window(&mut h);
    h.get_by_label("Router with rotary axis").click();
    h.run_steps(3);
    // The project's machine chooses M6 with the tool table.
    assert_eq!(
        style_shown(&h).as_deref(),
        Some("M6, automatic with a tool table")
    );
    // Its post extends LinuxCNC: all four choices.
    open_styles(&mut h);
    for o in [
        "One file per tool",
        "One file with pauses",
        "M6, semi-automatic with touch off",
        "M6, automatic with a tool table",
    ] {
        assert!(h.get_all_by_label(o).count() >= 1, "{o}");
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    pick_style(&mut h, "M6, semi-automatic with touch off");
    h.get_by_label_contains("LinuxCNC runs M6 only with a tool change set up");
    pick_style(&mut h, "One file with pauses");
    // The re-probe with the touch plate, and park at the end.
    h.get_by_role_and_label(Role::ComboBox, "Re-probe with")
        .click();
    h.run_steps(3);
    h.get_by_label("A probing cycle to the touch plate").click();
    h.run_steps(3);
    {
        let e = app(&mut h).ui.machines.editor.as_mut().unwrap();
        e.edit(crate::vm::machines::Field::Plate(0), |f| {
            f.plate[0] = "-20".into();
            f.plate[1] = "-20".into();
        });
    }
    h.run_steps(3);
    enter(&mut h, "Plate thickness", "12.7");
    enter(&mut h, "Probe feed", "60");
    enter(&mut h, "Max probe depth", "50");
    let park = h.get_by_role_and_label(Role::CheckBox, "Park at program end");
    assert!(!park.accesskit_node().is_disabled());
    park.click();
    h.run_steps(3);
    h.get_by_label("Save").click();
    h.run_steps(3);
    let text = std::fs::read_to_string(dir.join("machines/router-4x.machine.toml")).unwrap();
    for want in [
        "style = \"pause\"",
        "z_probe = \"touch_plate\"",
        "position = [-20, -20]",
        "thickness = 12.7",
        "probe_feed = 60",
        "max_depth = 50",
        "at_end = true",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    // Without the re-probe, the plate's rows go.
    let reprobe = h.get_by_role_and_label(Role::CheckBox, "Re-probe Z after each change");
    assert!(!reprobe.accesskit_node().is_disabled());
    reprobe.click();
    h.run_steps(3);
    assert!(h.query_by_label("Plate thickness").is_none());
    h.get_by_label("Save").click();
    h.run_steps(3);
    let text = std::fs::read_to_string(dir.join("machines/router-4x.machine.toml")).unwrap();
    assert!(text.contains("reprobe_z = false"), "{text}");
    // Undo in the window steps back through the choices.
    let e = app(&mut h).ui.machines.editor.clone().unwrap();
    assert!(e.can_undo());
}

#[test]
fn a_grbl_machine_offers_no_m6_choice() {
    let (mut h, _) = opened("style-grbl");
    open_window(&mut h);
    copy_selected(&mut h);
    {
        let w = &mut app(&mut h).ui.machines;
        let e = w.editor.as_mut().unwrap();
        e.edit(crate::vm::machines::Field::Post, |f| {
            f.post = "fluut/grbl@1".into()
        });
    }
    h.run_steps(3);
    // The copy keeps the built-in machine's M6, which Grbl cannot write.
    assert_eq!(
        style_shown(&h).as_deref(),
        Some("M6, automatic with a tool table")
    );
    h.get_by_label_contains("cannot write");
    // Its default post is marked: no one has reported a run (#88).
    h.get_by_label(
        "fluut/grbl has passed an interpreter in tests, not yet a machine: please report how \
         its programs run.",
    );
    open_styles(&mut h);
    h.get_by_label("One file per tool");
    h.get_by_label("One file with pauses");
    assert!(
        h.query_by_label("M6, semi-automatic with touch off")
            .is_none()
    );
}

/// Picks `option` in the list named `list` (#111).
fn pick(h: &mut Harness<'static, State>, list: &str, option: &str) {
    h.get_by_role_and_label(Role::ComboBox, list).scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::ComboBox, list).click();
    h.run_steps(3);
    h.get_by_label(option).click();
    h.run_steps(3);
}

fn set_post(h: &mut Harness<'static, State>, post: &str) {
    let e = app(h).ui.machines.editor.as_mut().unwrap();
    e.edit(crate::vm::machines::Field::Post, |f| f.post = post.into());
    h.run_steps(3);
}

#[test]
fn post_options_are_set_saved_and_set_back_in_the_window() {
    let (mut h, dir) = opened("options");
    open_window(&mut h);
    // A built-in machine shows them, read-only.
    h.get_by_label("Post options");
    let delay = h.get_by_role_and_label(Role::TextInput, "Spindle start delay");
    assert!(delay.accesskit_node().is_disabled());
    let path = h.get_by_role_and_label(Role::ComboBox, "Path control");
    assert!(path.accesskit_node().is_disabled());
    assert_eq!(
        path.value().as_deref(),
        Some("Default (As the controller is set)")
    );
    copy_selected(&mut h);
    set_post(&mut h, "fluut/linuxcnc@1");
    h.get_by_label("Default: 0.01. Allowed: 0 or more.");
    assert!(h.query_by_label("Use default").is_none());
    pick(&mut h, "Path control", "Exact stop");
    enter(&mut h, "Spindle start delay", "soon");
    h.get_by_label("Not a number.");
    enter(&mut h, "Spindle start delay", "2.5");
    h.get_by_label("Save").click();
    h.run_steps(3);
    let file = dir.join("machines/generic-3axis-router-copy.machine.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("\"options.path_control.value\" = \"exact_stop\""),
        "{text}"
    );
    assert!(
        text.contains("\"options.spindle_start_delay.value\" = 2.5"),
        "{text}"
    );
    // Back to the defaults.
    h.get_by_label("Use default").click();
    h.run_steps(3);
    pick(&mut h, "Path control", "Default (Blend)");
    h.get_by_label("Save").click();
    h.run_steps(3);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("post_overrides"), "{text}");
}

#[test]
fn the_window_names_the_options_a_new_post_drops() {
    let (mut h, dir) = opened("options-dropped");
    // A post of the project with an option of its own.
    std::fs::write(
        dir.join("posts/air.post.toml"),
        "format = 'fluut.post/1'\nid = 'shop/air'\nversion = '1.0'\nextends = 'fluut/grbl@1'\n\
         [options.air_seconds]\ntype = 'number'\ndefault = 2\nmin = 0\nmax = 60\nunit = 's'\n\
         label = 'Air build-up'\nhelp = 'Seconds to wait.'\n",
    )
    .unwrap();
    app(&mut h).jobs.edit(crate::jobs::Edit::ReloadDefinitions);
    until(&mut h, |s| s.posts.iter().any(|p| p.id == "shop/air"));
    open_window(&mut h);
    copy_selected(&mut h);
    set_post(&mut h, "shop/air@1");
    enter(&mut h, "Air build-up", "5");
    set_post(&mut h, "fluut/grbl@1");
    assert!(h.query_by_label("Air build-up").is_none());
    h.get_by_label_contains("Save takes their values out of the file: Air build-up (5 s).");
    set_post(&mut h, "");
    h.get_by_label("Choose a default post to see its options. Values in the file are kept.");
    set_post(&mut h, "shop/gone@1");
    h.get_by_label_contains("is not in the library, so its options cannot be shown");
}

/// The window with `user` as its user folder.
pub(super) fn opened_with_user(name: &str) -> (Harness<'static, State>, PathBuf, PathBuf) {
    let file = flipside(name);
    let user = file.parent().unwrap().join("user-folder");
    let folder = user.clone();
    let mut h =
        Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(
                move |ui, app: &mut State| {
                    app.get_or_insert_with(|| {
                        FluutApp::new(ui.ctx(), None, None, Instant::now())
                            .with_jobs(Jobs::start_in(|| {}, false, Some(folder.clone())))
                    })
                    .frame(ui);
                },
                None,
            );
    h.step();
    open(&mut h, file.clone());
    (h, file.parent().unwrap().to_path_buf(), user)
}

#[test]
fn a_machine_made_in_the_user_folder_is_listed_there_and_the_project_uses_it() {
    let (mut h, dir, user) = opened_with_user("user-copy");
    open_window(&mut h);
    // The first row is a built-in machine.
    h.get_by_label("Make a copy in the user folder").click();
    until(&mut h, |s| {
        s.machines
            .iter()
            .any(|m| m.reference == "user/generic-3axis-router-copy@1")
    });
    let file = user.join("machines/generic-3axis-router-copy.machine.toml");
    assert!(file.is_file());
    assert!(
        !dir.join("machines/generic-3axis-router-copy.machine.toml")
            .exists()
    );
    // The list says where it is from, and the form shows the file.
    h.get_by_label_contains("user/generic-3axis-router-copy@1 · User folder");
    h.get_by_label_contains("In the user folder: ");
    h.get_by_label_contains("Made user/generic-3axis-router-copy in ");
    // It is edited and saved in place, like a project machine.
    enter(&mut h, "Max cutting feed", "8000");
    h.get_by_label("Save").click();
    h.run_steps(5);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("max_cut   = 8000")
            || std::fs::read_to_string(&file)
                .unwrap()
                .contains("max_cut = 8000")
    );
    // Setups can use it: it is in the project's machine list.
    assert!(
        app(&mut h)
            .jobs
            .snapshot
            .as_ref()
            .unwrap()
            .machines
            .iter()
            .any(|m| m.reference == "user/generic-3axis-router-copy@1")
    );
}

#[test]
fn a_project_machine_is_copied_to_the_user_folder_and_back() {
    let (mut h, _, user) = opened_with_user("user-copy-project");
    open_window(&mut h);
    h.get_by_label("Router with rotary axis").click();
    h.run_steps(3);
    h.get_by_label("Copy to the user folder").click();
    until(&mut h, |s| {
        s.machines.iter().any(|m| {
            m.reference == "user/shop-copy@1"
                || m.reference.ends_with("-copy@1") && m.reference.starts_with("user/")
        })
    });
    assert_eq!(std::fs::read_dir(user.join("machines")).unwrap().count(), 1);
    // The copy in the user folder offers the way back.
    h.get_by_label("Copy to the project");
}

#[test]
fn without_a_user_folder_the_copy_buttons_are_disabled() {
    let (mut h, _) = opened("no-user");
    open_window(&mut h);
    assert!(!enabled(&h, "Make a copy in the user folder"));
    assert!(enabled(&h, "Make a copy to edit"));
}

/// The machine's file is changed while it is open (#154).
#[test]
fn a_machine_that_changed_in_its_file_is_loaded_again_and_not_overwritten() {
    let (mut h, dir) = opened("stale");
    open_window(&mut h);
    copy_selected(&mut h);
    let file = dir.join("machines/generic-3axis-router-copy.machine.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let newer = format!("{text}\n[feed]\nmax_cut = 3000\n");
    std::fs::write(&file, &newer).unwrap();
    enter(&mut h, "Machine name", "Late");
    h.get_by_label("Save").click();
    h.run_steps(3);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
    h.get_by_label_contains("Not saved: this machine, or the one it extends, has changed");
    h.get_by_label("Load the new values").click();
    h.run_steps(3);
    let e = app(&mut h).ui.machines.editor.as_ref().unwrap();
    assert!(!e.is_dirty());
    assert_eq!(e.form.max_cut, "3000");
    assert!(h.query_by_label("Load the new values").is_none());
    enter(&mut h, "Machine name", "Shop router");
    h.get_by_label("Save").click();
    until(&mut h, |s| {
        s.machines.iter().any(|m| m.name == "Shop router")
    });
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("max_cut = 3000"), "{text}");
}

/// The note beside a position that was not looked at again after the travel
/// changed (#215): shown in the window, and gone when the position is
/// cleared.
#[test]
fn a_new_travel_shows_a_note_at_the_position_of_the_axis() {
    use crate::vm::machines::{AxisField, Field};
    let (mut h, _) = opened("axis-note");
    open_window(&mut h);
    h.get_by_label("Router with rotary axis").click();
    h.run_steps(3);
    let notes = |h: &Harness<'static, State>| {
        h.query_all_by_label_contains("Check that the axis still stands")
            .count()
    };
    assert_eq!(notes(&h), 0);
    let mut edit = |f: Field, text: &str| {
        let e = app(&mut h).ui.machines.editor.as_mut().unwrap();
        e.edit(f, |form| *form.text_mut(f).unwrap() = text.to_owned());
        h.run_steps(3);
        notes(&h)
    };
    assert_eq!(edit(Field::Travel(2, 0), "-100"), 1);
    assert_eq!(edit(Field::Axis(0, AxisField::Centre(2)), ""), 0);
}
