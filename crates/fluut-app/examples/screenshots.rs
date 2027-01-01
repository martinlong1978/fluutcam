// SPDX-License-Identifier: MIT OR Apache-2.0

//! The screenshots of the user documentation (the wiki in `docs/wiki/`),
//! rendered headless from the reference projects.
//!
//! ```text
//! cargo xtask screenshots              # or:
//! cargo run -p fluut-app --example screenshots -- [<out-dir>] [--list]
//! cargo xtask screenshots --check      # writes nothing; fails on drift
//! ```
//!
//! `--check` runs every shot and compares the picture with the committed one
//! in `docs/wiki/images/` byte for byte. It lists the pictures that differ (or
//! are missing) and exits with an error. Run it for a change to the UI: a
//! picture that drifts means the committed image is stale, or a shot is not
//! deterministic.
//!
//! The real window runs under `egui_kittest` with its `wgpu` snapshot
//! renderer, so the 3-D viewport is in the picture. The size, the theme (dark
//! unless a shot switches it), the clock and the work folder are fixed, and
//! every path on screen is relative, so the same build gives the same
//! pictures. Native file dialogs cannot run headless: the window gets scripted
//! dialogs that answer the path a shot gives, and the shots click the
//! ribbon's buttons as a user would. Where a button needs a face or curve
//! picked (not in the window yet) the shot calls the job method.
//!
//! The table [`SHOTS`] is the list of pictures. A shot runs in order on one
//! window, so a shot starts from what the one before left. Add a shot by
//! adding a row and a function; then run the tool and commit the images.
//!
//! The program prints the name of every file it writes. Optimising the PNGs
//! further is `cargo xtask screenshots`'s job.

use eframe::egui::{self, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
use fluut_app::FluutApp;
use fluut_app::dialogs::{DialogKind, Dialogs};
use fluut_app::jobs::{CalcTargets, Edit};
use fluut_app::scene::FaceGeom;
use fluut_app::ui::Tab;
use fluut_app::vm::Selection;
use fluut_app::vm::artwork::drag::Grip;
use fluut_app::vm::artwork::select::ArtworkSel;
use fluut_app::vm::height_pick::HeightRow;
use fluut_app::vm::measure::MeasurePick;
use fluut_app::vm::pick::{PickMode, SetupPick};
use fluut_app::vm::section::{SectionPlane, model_bounds};
use fluut_model::edit::{Edit as ModelEdit, InlayEdit};
use fluut_model::project::{DisplayUnit, Half};
use fluut_model::{Num, PValue, ToolpathTypeId};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, RgbaImage};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Window size in points; the pixel size is the same (scale 1).
const SIZE: (f32, f32) = (1280.0, 880.0);

type State = Option<FluutApp>;

struct Rig {
    h: Harness<'static, State>,
    /// The reference projects.
    samples: PathBuf,
}

/// One picture: its file name (without `.png`), what it shows, the part of
/// the window to keep (`x, y, width, height` in pixels; `None` keeps the
/// whole window) and the steps that bring the window to that state.
struct Shot {
    name: &'static str,
    shows: &'static str,
    crop: Option<(u32, u32, u32, u32)>,
    run: fn(&mut Rig),
}

/// The list of pictures, in the order they are taken.
const SHOTS: &[Shot] = &[
    Shot {
        name: "start",
        shows: "The window with no project open",
        crop: None,
        run: |_| {},
    },
    Shot {
        name: "ribbon-model",
        shows: "The Model stage of the ribbon before a project exists: only New project and Open are enabled",
        crop: Some((0, 0, 1280, 215)),
        run: |_| {},
    },
    Shot {
        name: "unit-prompt",
        shows: "New project asks for the machine and the unit after the file dialog",
        crop: Some((420, 360, 440, 170)),
        run: |r| {
            r.ask(DialogKind::New(DisplayUnit::Mm), "my-part");
            r.click("New project");
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "new-project",
        shows: "A new, empty project",
        crop: None,
        run: |r| {
            r.click("Millimetres");
            r.settle();
        },
    },
    Shot {
        name: "model-imported",
        shows: "A STEP file imported: the model is in the Browser and the viewport",
        crop: None,
        run: |r| {
            let step = r.samples.join("block/block.step");
            r.ask(DialogKind::Import, step);
            r.click("Import model");
            r.settle();
        },
    },
    Shot {
        name: "getting-started",
        shows: "The Getting started card: two steps ticked, the third to do next",
        crop: Some((0, 170, 380, 675)),
        run: |r| {
            r.app().ui.guide.open = true;
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "ribbon-setup",
        shows: "The Setup stage of the ribbon: the four kinds of Setup, based-on, stock and work zero",
        crop: Some((0, 0, 1280, 215)),
        run: |r| {
            r.app().ui.guide.open = false;
            r.click("SETUP");
        },
    },
    Shot {
        name: "setup-added",
        shows: "A 3-axis Setup added: the inspector lists its stock and work zero",
        crop: None,
        run: |r| {
            r.click("New 3-axis Setup");
            r.settle();
        },
    },
    Shot {
        name: "setup-handles",
        shows: "The handles of a selected Setup on the model: the work zero (a ring) and the block margins (orange squares)",
        crop: Some((265, 220, 675, 340)),
        run: |r| {
            r.app().ui.selection = Selection::Setup("s1".into());
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "setup-bodies-orientation",
        shows: "The Bodies and Orientation groups of the Setup inspector: a check box for each body, and a list and Pick for each direction",
        crop: Some((950, 190, 322, 578)),
        run: |r| r.h.run_steps(2),
    },
    Shot {
        name: "pick-direction",
        shows: "Picking the X axis of a Setup: the triad shows the axes of the model both ways (dashed is minus)",
        crop: Some((265, 220, 675, 340)),
        run: |r| {
            r.app().ui.pick = Some(PickMode::for_setup("s1", SetupPick::XAxis));
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "ribbon-toolpaths",
        shows: "The Toolpaths stage of the ribbon: the galleries of toolpath types and the calculate buttons",
        crop: Some((0, 0, 1280, 215)),
        run: |r| r.click("TOOLPATHS"),
    },
    Shot {
        name: "toolpath-added",
        shows: "A 3-D toolpath added, not calculated yet",
        crop: None,
        run: |r| {
            r.app().jobs.add_toolpath("s1", ToolpathTypeId::Parallel);
            r.settle();
        },
    },
    Shot {
        name: "calculated",
        shows: "The toolpath calculated and drawn on the model",
        crop: None,
        run: |r| {
            r.app().jobs.calculate(CalcTargets::All);
            r.settle();
        },
    },
    Shot {
        name: "simulated",
        shows: "The Simulation tab: the stock after the cut, with the playback controls",
        crop: None,
        run: |r| {
            r.app().jobs.simulate("s1");
            r.settle();
            r.click("SIMULATE");
            r.app().show_tab(Tab::Simulation);
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "posted",
        shows: "The Post stage with the post list, and the status bar naming the G-code file written",
        crop: None,
        run: |r| {
            r.app().show_tab(Tab::Messages);
            r.click("POST");
            r.ask(DialogKind::PostOutput, "my-part.nc");
            r.click("Post");
            r.settle();
            r.post_anyway();
        },
    },
    Shot {
        name: "saved",
        shows: "The project saved: no asterisk after the file name",
        crop: Some((0, 0, 640, 60)),
        run: |r| {
            r.click("MODEL");
            r.click("Save");
            r.settle();
        },
    },
    Shot {
        name: "setup-inspector",
        shows: "The inspector of a Setup: name, material, machine, work offset, stock, work zero and clearance, all editable",
        crop: None,
        run: |r| {
            r.app().ui.selection = Selection::Setup("s1".into());
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "toolpath-tool",
        shows: "A 2-D pocket on the Tool tab: the tool dropdown, with the starter tools listed",
        crop: None,
        run: |r| {
            r.open_sample("plate2d");
            r.app().jobs.add_toolpath("s1", ToolpathTypeId::Pocket2d);
            r.settle();
            r.app().ui.inspector_tab = 0;
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "toolpath-heights",
        shows: "The Heights tab: each height is a reference and an offset",
        crop: None,
        run: |r| {
            r.app().ui.inspector_tab = 2;
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "height-pick",
        shows: "A height tied to the floor of a pocket, with Show on the model: the line at the height, the tinted face and the Pick buttons of the Heights tab",
        crop: None,
        run: |r| {
            r.app().ui.inspector_tab = 2;
            r.h.run_steps(3);
            r.h.get_all_by_label("Pick")
                .last()
                .expect("a Pick button")
                .click();
            r.h.run_steps(3);
            // The floor of the pocket: the level face below the top.
            let snap = r.app().jobs.snapshot.clone().expect("a project is open");
            let source = &snap.pick_sources["s1"];
            let mut level: Vec<_> = (snap.scenes["s1"].faces.iter())
                .filter_map(|f| {
                    let sel = fluut_model::Sel::Face(f.clone());
                    source.height(&sel).ok().map(|z| (z, sel))
                })
                .collect();
            level.sort_by(|a, b| b.0.total_cmp(&a.0));
            let top = level[0].0;
            let (_, floor) = level.into_iter().find(|x| x.0 < top).expect("a floor");
            let mode = r.app().ui.pick.as_mut().expect("pick mode");
            let edit = mode.hit(&snap, &floor).expect("the floor is level");
            r.edit(edit);
            let tp = snap.project.setups[0].toolpaths.last().expect("the pocket");
            r.app().ui.pick = None;
            r.app().ui.display.height = Some((tp.id.clone(), HeightRow::Bottom));
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "pick-mode",
        shows: "Pick mode on the model: the banner, the picked faces tinted, and the selection list in the inspector",
        crop: None,
        run: |r| {
            // The height of the shot before is not part of this picture.
            r.app().ui.display.height = None;
            r.click("Undo");
            r.settle();
            r.app().ui.inspector_tab = 1;
            r.h.run_steps(3);
            r.h.get_all_by_label("Pick")
                .next()
                .expect("a Pick button")
                .click();
            r.h.run_steps(3);
            // Picks go in by id, as a click on the model would.
            for face in ["f-588.14", "f-588.0"] {
                let snap = r.app().jobs.snapshot.clone().expect("a project is open");
                let sel = fluut_model::Sel::Face(face.into());
                let edit = r
                    .app()
                    .ui
                    .pick
                    .as_mut()
                    .expect("pick mode")
                    .hit(&snap, &sel)
                    .expect("the pocket takes this face");
                // Wait for the new snapshot: the next pick adds to it.
                r.edit(edit);
            }
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "reference-project",
        shows: "A reference project calculated, with a toolpath selected and its Passes tab in the inspector",
        crop: None,
        run: |r| {
            // The pocket project has changes: save them, so Open does not ask.
            r.click("MODEL");
            r.click("Save");
            r.settle();
            r.open_sample("block");
            r.app().jobs.calculate(CalcTargets::All);
            r.settle();
            r.app().ui.selection = Selection::Toolpath("t2".into());
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "help-mark",
        shows: "The (i) beside a toolpath setting, clicked: its help stays open, with the unit",
        crop: Some((950, 190, 330, 360)),
        run: |r| {
            r.app().ui.inspector_tab = 3;
            r.h.run_steps(3);
            let mark =
                r.h.get_all_by_label("About this setting")
                    .find(|n| n.rect().left() > 950.0)
                    .expect("an (i) in the inspector");
            mark.click();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "messages",
        shows: "The Messages tab: warnings from a calculation",
        crop: None,
        run: |r| {
            r.app().ui.selection = Selection::Toolpath("t3".into());
            r.app().show_tab(Tab::Messages);
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "import-failed",
        shows: "An import that fails: the status bar says why and the project is unchanged",
        crop: None,
        run: |r| {
            std::fs::write("broken.step", "this is not a STEP file\n").expect("write broken.step");
            r.ask(DialogKind::Import, "broken.step");
            r.click("Import model");
            r.settle();
        },
    },
    Shot {
        name: "import-tools-result",
        shows: "Import tools: the result window with the counts, the warnings, and the offer to reload the project that holds the new library",
        crop: Some((350, 100, 580, 680)),
        run: |r| {
            // The library goes into the open project's tools folder.
            std::fs::create_dir_all("block/tools").expect("create tools folder");
            let fixture = r
                .samples
                .join("../../../fluut-post-import/tests/fixtures/fusion-sample.json");
            std::fs::copy(fixture, "shop-tools.json").expect("copy the Fusion sample");
            r.ask(DialogKind::ImportToolsSource, "shop-tools.json");
            r.ask(DialogKind::ImportToolsTarget, "block/tools/shop-tools.toml");
            r.click("LIBRARY");
            r.click("Import tools\u{2026}");
            for _ in 0..4000 {
                r.h.step();
                if !r.app().ui.tool_import.is_running() && !r.app().ui.tool_import.awaiting_target()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "import-post-result",
        shows: "Import post: the result window with the post id, the counts, a warning with its code, and the offer to use the post",
        crop: Some((350, 235, 580, 410)),
        run: |r| {
            r.app().ui.tool_import.close();
            r.h.run_steps(3);
            // The post goes into the open project's posts folder.
            std::fs::create_dir_all("block/posts").expect("create posts folder");
            let fixture = r
                .samples
                .join("../../../fluut-post-import/tests/fixtures/vectric/comma-inch.pp");
            std::fs::copy(fixture, "shop-post.pp").expect("copy the Vectric sample");
            r.ask(DialogKind::ImportPostSource, "shop-post.pp");
            r.ask(
                DialogKind::ImportPostTarget,
                "block/posts/shop-post.post.toml",
            );
            r.click("LIBRARY");
            r.click("Import post\u{2026}");
            for _ in 0..4000 {
                r.h.step();
                if !r.app().ui.post_import.is_running() && !r.app().ui.post_import.awaiting_target()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "rotary-project",
        shows: "A rotary Setup: a shaft turned about its axis, with a rotary finishing toolpath",
        crop: None,
        run: |r| {
            r.app().ui.post_import.close();
            r.open_sample("shaft");
            r.app().jobs.calculate(CalcTargets::All);
            r.settle();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "rotary-machine-axes",
        shows: "The same rotary toolpath with Machine axes on: drawn as the machine moves, in X and Z with A turning the part, as a row of lines above it",
        crop: None,
        run: |r| {
            r.app().ui.selection = Selection::Toolpath("t3".into());
            r.click("TOOLPATHS");
            r.h.get_by_role_and_label(egui::accesskit::Role::Button, "Machine axes")
                .click();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "rotary-orientation",
        shows: "The Orientation group of a rotary Setup: the model axis laid along the machine's A axis (parallel to X), and A = 0 toward",
        crop: Some((950, 170, 330, 598)),
        run: |r| {
            // Back to the default drawing after the shot before.
            r.app().ui.path_frame = fluut_app::scene::PathFrame::Part;
            r.click("SETUP");
            r.app().ui.selection = Selection::Setup("s1".into());
            r.app().ui.inspector_focus = Some("setup-orientation");
            r.h.run_steps(4);
            r.app().ui.inspector_focus = None;
            r.h.run_steps(2);
        },
    },
    Shot {
        name: "setup-fixtures",
        shows: "An indexed Setup with a chuck, a tailstock and a clamp: the Fixtures group of the inspector, the fixtures as wire frames, and the index angle dial (the ring with its orange pointer)",
        crop: None,
        run: |r| {
            r.open_sample("flipside");
            r.add_fixtures(&["chuck", "tailstock", "clamp"]);
            r.settle();
            r.click("SETUP");
            r.app().ui.selection = Selection::Setup("s1".into());
            r.app().ui.inspector_focus = Some("setup-fixtures");
            r.h.run_steps(4);
            // The viewport fits the Setup when it first shows it; then the
            // camera is set.
            r.app().view.camera.yaw = -0.9;
            r.app().view.camera.pitch = 0.5;
            r.app().view.camera.distance *= 1.4;
            r.h.run_steps(4);
            r.app().ui.inspector_focus = None;
            r.h.run_steps(2);
        },
    },
    Shot {
        name: "machines-window",
        shows: "The Machines window: the built-in machines and the project's own, the Setups that use each, and the form of the project's machine with its rotary axis",
        crop: None,
        run: |r| {
            r.click("LIBRARY");
            r.click("Machines");
            r.click("Router with rotary axis");
        },
    },
    Shot {
        name: "machines-copy",
        shows: "A copy of a built-in machine made with Make a copy: a new file in the project's machines folder that extends the built-in machine",
        crop: None,
        run: |r| {
            r.click("Generic 3-axis router");
            r.click("Make a copy");
            for _ in 0..4000 {
                r.h.step();
                let made = r.app().jobs.snapshot.as_ref().is_some_and(|s| {
                    s.machines
                        .iter()
                        .any(|m| m.reference == "user/generic-3axis-router-copy@1")
                });
                if made {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "machines-axes",
        shows: "The rotary axis of a machine in the Machines window: Turns without limit is off, so the limits are needed, and the errors show beside the fields",
        crop: Some((190, 120, 900, 620)),
        run: |r| {
            r.click("Router with rotary axis");
            // The form scrolls: bring the box into view, then tick it off.
            let boxed = egui::accesskit::Role::CheckBox;
            r.h.get_by_role_and_label(boxed, "Turns without limit")
                .scroll_to_me();
            r.h.run_steps(3);
            r.h.get_by_role_and_label(boxed, "Turns without limit")
                .click();
            r.h.run_steps(3);
            r.h.get_by_label("Add rotary axis").scroll_to_me();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "machines-tool-change",
        shows: "The tool change style of a machine: the choices its default post can write, here One file with pauses with a Z re-probe to the touch plate, and Park at program end",
        crop: Some((190, 120, 900, 620)),
        run: |r| {
            let combo = egui::accesskit::Role::ComboBox;
            r.h.get_by_role_and_label(combo, "Tool change")
                .scroll_to_me();
            r.h.run_steps(3);
            r.h.get_by_role_and_label(combo, "Tool change").click();
            r.h.run_steps(3);
            r.h.get_by_label("One file with pauses").click();
            r.h.run_steps(3);
            r.h.get_by_role_and_label(combo, "Re-probe with").click();
            r.h.run_steps(3);
            r.h.get_by_label("A probing cycle to the touch plate")
                .click();
            r.h.run_steps(3);
            if let Some(e) = r.app().ui.machines.editor.as_mut() {
                e.edit(fluut_app::vm::machines::Field::Plate(0), |f| {
                    f.plate = ["-20", "-20", "12.7", "60", "50"].map(String::from);
                    f.park_at_end = true;
                });
            }
            r.h.run_steps(3);
            r.h.get_by_role_and_label(combo, "Tool change")
                .scroll_to_me();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "machines-post-options",
        shows: "The Post options of a machine: one row for each option of its default post, with its default and range. The path control is set to Exact stop, the spindle start delay to 2.5 s, and a negative blend tolerance is refused",
        crop: Some((190, 120, 930, 620)),
        run: |r| {
            r.h.get_by_label("Post options").scroll_to_me();
            r.h.run_steps(3);
            let combo = egui::accesskit::Role::ComboBox;
            r.h.get_by_role_and_label(combo, "Path control").click();
            r.h.run_steps(3);
            r.h.get_by_label("Exact stop").click();
            r.h.run_steps(3);
            let posts = r.app().jobs.snapshot.as_ref().map(|s| s.posts.clone());
            if let (Some(posts), Some(e)) = (posts, r.app().ui.machines.editor.as_mut()) {
                for (label, text) in [
                    ("Path control: blend tolerance", "-1"),
                    ("Spindle start delay", "2.5"),
                ] {
                    let rows = e.options(&posts);
                    if let Some(i) = rows.iter().position(|o| o.label() == label) {
                        e.type_option(&posts, i, text);
                    }
                }
            }
            r.h.run_steps(3);
            r.h.get_by_label("Rotary axes").scroll_to_me();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "tools-window",
        shows: "The Tools window: the tool libraries by layer with their tools, and the fields of a built-in tool, which can be changed where it is or copied",
        crop: None,
        run: |r| {
            // Drop the Machines window of the shots before.
            r.app().ui.machines.close();
            r.app().ui.machines.discard();
            r.click("Tools");
            let ball = r.h.get_all_by_label("6 mm ball end mill").next();
            ball.expect("a built-in tool in the list").click();
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "posts-window",
        shows: "The Posts window: every post with its layer, version, axes and untested badge, and the details of the one chosen with the ways to copy it",
        crop: None,
        run: |r| {
            r.app().ui.library_tools.close();
            r.app().ui.library_tools.discard();
            r.click("Posts");
            let post = r.h.get_all_by_label("LinuxCNC, 4 axes").next();
            post.expect("a built-in post in the list").click();
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "templates-window",
        shows: "The list of templates: a Setup template and a toolpath template from the project, with their kind, id and layer, and the details of the one chosen",
        crop: None,
        run: |r| {
            r.app().ui.library_posts.close();
            std::fs::create_dir_all("block/templates").expect("create templates folder");
            std::fs::write(
                "block/templates/rough-pocket.template.toml",
                "format = \"fluut.template/1\"\nid = \"user/rough-pocket\"\nversion = \"1.0\"\n\
                 name = \"Rough pocket\"\nkind = \"toolpath\"\n\
                 [toolpath]\ntype = \"pocket_2d\"\n[toolpath.passes]\nstep_down = 3\nstock_to_leave = 0.3\n",
            )
            .expect("write the toolpath template");
            std::fs::write(
                "block/templates/top-job.template.toml",
                "format = \"fluut.template/1\"\nid = \"user/top-job\"\nversion = \"1.0\"\n\
                 name = \"Top job\"\nkind = \"setup\"\n\
                 [setup]\nkind = \"three_axis\"\nmaterial = \"MDF\"\n",
            )
            .expect("write the Setup template");
            r.app().jobs.edit(Edit::ReloadDefinitions);
            for _ in 0..2000 {
                r.h.step();
                let n = r
                    .app()
                    .jobs
                    .snapshot
                    .as_ref()
                    .map_or(0, |s| s.templates.len());
                if n == 2 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            r.click("SETUP");
            r.app().ui.templates.show(Some("s1".into()));
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "settings",
        shows: "Settings: the update check, which is off until you turn it on, and the folder of the application data with the button that opens it",
        crop: Some((400, 318, 480, 244)),
        run: |r| {
            // Drop the windows of the shots before.
            r.app().ui.library_posts.close();
            r.app().ui.templates.close();
            // Back to the stage the shots before the Machines window had.
            r.click("SETUP");
            // A made-up data folder, the same on every computer; no shot
            // reads or opens it.
            r.app().jobs.user_dir = Some("/home/you/.local/share/fluutcam".into());
            r.app().ui.show_settings = true;
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "light-theme",
        shows: "The light theme",
        crop: None,
        run: |r| {
            r.app().ui.show_settings = false;
            r.click("Light theme");
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "setup-inherited",
        shows: "A Setup based on another: each list shows \"From Top (…)\" muted, an inherited number is muted with \"from Top\", and the Setup's own index angle has \"Use Top's value\"",
        crop: Some((950, 190, 330, 578)),
        run: |r| {
            r.click("Dark theme");
            r.app().ui.selection = Selection::Setup("s2".into());
            r.app().ui.inspector_focus = Some("setup-general");
            r.h.run_steps(4);
            r.app().ui.inspector_focus = None;
            r.h.run_steps(2);
        },
    },
    Shot {
        name: "setup-context-menu",
        shows: "The context menu of a Setup based on another: New Setup based on this, Base on… and Detach from parent",
        crop: Some((0, 170, 420, 490)),
        run: |r| {
            r.h.get_all_by_label("Bottom")
                .next()
                .expect("the Browser row")
                .click_secondary();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "post-warnings",
        shows: "Post warnings after posting: one row per kind, the first opened to show the toolpaths where arcs were written as lines",
        crop: None,
        run: |r| {
            std::fs::create_dir_all("block/posts").expect("create posts folder");
            std::fs::write(
                "block/posts/no-arcs.post.toml",
                "format = 'fluut.post/1'
id = 'user/no-arcs'
version = '1.0'
                 extends = 'fluut/linuxcnc@1'
[arcs]
enabled = false
",
            )
            .expect("write the post");
            // The project before has changes: do not save them.
            r.click("MODEL");
            r.ask(DialogKind::Open, "block/block.fluut");
            r.click("Open");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
            }
            r.settle();
            let post = Some("user/no-arcs@1".to_owned());
            r.app().jobs.edit(fluut_app::jobs::Edit::Model(
                fluut_model::edit::Edit::SetPost(post),
            ));
            r.settle();
            r.click("POST");
            r.ask(DialogKind::PostOutput, "block-no-arcs.ngc");
            r.click("Post");
            r.settle();
            r.post_anyway();
            use egui_kittest::kittest::NodeT;
            let summary =
                r.h.query_all(egui_kittest::kittest::by().predicate(|n| {
                    n.label()
                        .is_some_and(|l| l.starts_with("arcs written as lines"))
                }))
                .next()
                .and_then(|n| n.accesskit_node().label())
                .expect("the summary row");
            r.click(&summary);
            r.h.run_steps(30);
        },
    },
    Shot {
        name: "crash-report",
        shows: "The crash report dialog at the start after a crash: what happened, the report, Copy report, Open folder, Send and Dismiss",
        crop: None,
        run: |r| {
            r.app().ui.post_warnings.close();
            std::fs::create_dir_all("crashes").expect("create crash folder");
            std::fs::write("crashes/crash-1795000000-4242.txt", CRASH_REPORT)
                .expect("write the report");
            r.app().ui.crash = fluut_app::vm::crash::CrashDialog::load(Path::new("crashes"));
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "measure",
        shows: "Measure: the top of the block and the floor of its pocket picked, the depth between them on the model and in the Measure panel, with a Copy button for each value",
        crop: None,
        run: |r| {
            r.app().ui.crash = Default::default();
            r.app().ui.post_warnings.close();
            // The block again, with no toolpaths drawn over it.
            r.click("MODEL");
            r.ask(DialogKind::Open, "block/block.fluut");
            r.click("Open");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
            }
            r.settle();
            r.app().ui.selection = Selection::Setup("s1".into());
            r.h.run_steps(3);
            r.h.get_by_role_and_label(egui::accesskit::Role::Button, "Measure")
                .click();
            r.h.run_steps(3);
            let snap = r.app().jobs.snapshot.clone().expect("a project is open");
            let scene = &snap.scenes["s1"];
            // The faces that face up: the lowest is the pocket floor; of the
            // highest, the widest is the top round the pocket.
            let size = |i: usize| {
                let r = scene.mesh.ranges[i];
                let xs = scene.mesh.positions[r[0] as usize..r[1] as usize].iter();
                let (lo, hi) =
                    xs.fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
                (hi - lo) as u32
            };
            let mut up: Vec<(f64, u32, u32)> = scene
                .face_geom
                .iter()
                .enumerate()
                .filter_map(|(i, g)| match g {
                    FaceGeom::Plane { point, normal } if normal[2] > 0.99 => {
                        Some((point[2], size(i), i as u32))
                    }
                    _ => None,
                })
                .collect();
            up.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let (floor, top) = (up[0].2, up[up.len() - 1].2);
            let m = r.app().ui.display.measure.as_mut().expect("Measure is on");
            m.picks = vec![MeasurePick::Face(top), MeasurePick::Face(floor)];
            r.app().view.camera.yaw = -0.7;
            r.app().view.camera.pitch = 0.6;
            r.app().view.camera.distance *= 1.25;
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "section-view",
        shows: "Section view: the block cut across X through its middle, the cut outlined and the inside of the block shown flat, with the Section view panel",
        crop: None,
        run: |r| {
            r.app().ui.display.measure = None;
            r.h.get_by_role_and_label(egui::accesskit::Role::Button, "Section view")
                .click();
            r.h.run_steps(3);
            let snap = r.app().jobs.snapshot.clone().expect("a project is open");
            let bounds = model_bounds(&snap.scenes["s1"]);
            let s = r
                .app()
                .ui
                .display
                .section
                .as_mut()
                .expect("Section view is on");
            s.set_plane(SectionPlane::X, bounds.as_ref());
            r.h.run_steps(3);
            r.app().view.camera.yaw = -0.5;
            r.app().view.camera.pitch = 0.5;
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "section-stock",
        shows: "Section view after Simulate: the simulated stock cut across X like the model, so the pockets show in profile, the inside of the stock flat grey; the toolpaths are drawn whole",
        crop: Some((265, 260, 680, 400)),
        run: |r| {
            // The whole height for the cut.
            r.app().ui.timeline.strip.open = false;
            r.app().jobs.calculate(CalcTargets::All);
            r.settle();
            r.app().jobs.simulate("s1");
            r.settle();
            // The stock shows on this stage only.
            r.click("SIMULATE");
            for _ in 0..4000 {
                r.h.step();
                if r.app().jobs.frame.is_some() && !r.app().jobs.is_busy() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            r.h.run_steps(4);
            // Look at the cut face, from the side the section takes away.
            r.app().view.camera.yaw = 0.35;
            r.app().view.camera.pitch = 0.35;
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "command-palette",
        shows: "The command palette (Ctrl+K) typed with \"re\": each command with its keys, one greyed out with the reason",
        crop: Some((330, 70, 620, 200)),
        run: |r| {
            r.app().ui.timeline.strip.open = true;
            r.click("POST");
            r.app().ui.post_warnings.close();
            r.app().ui.display = Default::default();
            r.app().ui.selection = Selection::Toolpath("t2".into());
            r.h.run_steps(3);
            r.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
            r.h.run_steps(3);
            r.h.event(egui::Event::Text("re".into()));
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "project-in-use",
        shows: "Opening a project that another FluutCAM has open: Open read-only or Cancel",
        crop: Some((330, 330, 620, 220)),
        run: |r| {
            r.h.key_press(egui::Key::Escape);
            r.h.run_steps(4);
            r.app().ui.post_warnings.close();
            // The question as the worker asks it, for a made-up owner, so
            // the picture shows no real user or computer.
            r.app().jobs.locked = Some(fluut_app::jobs::LockOffer {
                path: "block/block.fluut".into(),
                owner: fluut_core::lock::Owner {
                    app: "FluutCAM".into(),
                    user: "sam".into(),
                    host: "WORKSHOP-PC".into(),
                    pid: 4242,
                    // 2026-11-04 09:15 UTC.
                    since: 1_793_783_700,
                    token: String::new(),
                },
                can_take_over: false,
            });
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "timeline",
        shows: "The program timeline of a job of two indexed Setups: the totals, the Setups with their times, the toolpaths with the Browser's marks (the last one out of date), the index moves and tool changes below them, and the playhead in the second toolpath",
        crop: Some((0, 762, 1280, 118)),
        run: |r| {
            r.app().jobs.locked = None;
            r.h.run_steps(3);
            r.open_sample("flipside");
            r.edit(Edit::Model(ModelEdit::set_toolpath_field(
                "t3",
                "tool",
                Some("\"fluut/starter#flat-12\""),
            )));
            r.app().jobs.calculate(CalcTargets::All);
            r.settle();
            r.edit(Edit::SetParam {
                toolpath: "t4".into(),
                path: "passes.stepover".into(),
                value: Some(PValue::Num(Num::float(1.5))),
            });
            r.app().jobs.simulate("s1");
            r.settle();
            r.click("SIMULATE");
            r.app().ui.selection = Selection::Setup("s1".into());
            r.h.run_steps(3);
            let a = r.app();
            let snap = a.jobs.snapshot.clone().expect("a project is open");
            let clip = &snap.sims["s1"].clips[1];
            a.ui.playback.t = (clip.start + clip.end) / 2.0;
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "post-check",
        shows: "The question before posting: a Setup that is not simulated with a Simulate button, and a warning that the tool meets a clamp with a Show button",
        crop: None,
        run: |r| {
            r.app().jobs.locked = None;
            r.h.key_press(Key::Escape);
            r.h.run_steps(3);
            r.open_sample("holes");
            // The project before has changes: do not save them.
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            let clamp = "[{ kind = \"clamp\", min = [10, 10, -5], max = [20, 20, 3] }]";
            let clamp = fluut_model::edit::Edit::SetSetupField {
                setup: "s1".into(),
                key: "fixtures".into(),
                value: Some(clamp.into()),
            };
            r.app().jobs.edit(Edit::Model(clamp));
            r.settle();
            r.click("POST");
            r.click("Post");
            r.settle();
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "post-replace",
        shows: "Posting a program of two files to a folder that has one of them and a file of an earlier program: the files it will write, which it replaces, and which is left over",
        crop: Some((330, 270, 620, 320)),
        run: |r| {
            // The shot before left its question open.
            r.h.key_press(Key::Escape);
            r.settle();
            r.app().jobs.locked = None;
            r.h.run_steps(3);
            r.open_sample("holes");
            // The project before has changes: do not save them.
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            let file = "holes/machines/router.machine.toml";
            let machine = std::fs::read_to_string(file).expect("the project's machine");
            let style = "\n[tool_changer]\nstyle = \"one_file_per_tool\"\n";
            std::fs::write(file, machine + style).expect("write the machine");
            r.app().jobs.edit(Edit::ReloadDefinitions);
            std::fs::create_dir_all("holes/nc").expect("create the folder");
            for old in ["holes.nc", "holes.3.nc"] {
                std::fs::write(format!("holes/nc/{old}"), "").expect("write an old program");
            }
            r.h.run_steps(3);
            r.click("POST");
            r.ask(DialogKind::PostFolder { files: 2 }, "holes/nc");
            r.click("Post");
            r.settle();
            r.post_anyway();
        },
    },
    Shot {
        name: "setup-vise",
        shows: "A 3-axis Setup held in a vise: the Fixtures group of the inspector with the numbers of the vise, and its two jaws as wire frames against the stock",
        crop: None,
        run: |r| {
            // The shot before left a question open, on a project it changed.
            r.h.key_press(Key::Escape);
            r.settle();
            r.open_sample("block");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            r.add_fixtures(&["vise"]);
            r.settle();
            r.click("SETUP");
            r.app().ui.selection = Selection::Setup("s1".into());
            r.app().ui.inspector_focus = Some("setup-fixtures");
            r.h.run_steps(4);
            r.app().view.camera.distance *= 1.3;
            r.h.run_steps(4);
            r.app().ui.inspector_focus = None;
            r.h.run_steps(2);
        },
    },
    Shot {
        name: "artwork",
        shows: "Artwork on a Sheet in the 2D view, with its handles: the Draw stage, its row in the Browser, and its settings, its place and the toolpaths that use it in the inspector",
        crop: None,
        run: |r| {
            r.open_sample("sheet");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            r.click("DRAW");
            r.app().ui.selection = ArtworkSel::whole(Some("s1"), "a2").into();
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "artwork-drag",
        shows: "Artwork is dragged in the 2D view: the numbers at the pointer, and the sign and the word of the edge of the sheet that it caught at",
        crop: None,
        run: |r| {
            r.app().ui.selection = ArtworkSel::whole(Some("s1"), "a2").into();
            r.h.run_steps(4);
            // From inside the frame of the sign to the left edge.
            let from = r.handle(Grip::Size([-1, 0])) + egui::vec2(40.0, 25.0);
            let to = from - egui::vec2(138.0, 40.0);
            r.press(from, true);
            for k in 1..=4 {
                let q = from + (to - from) * (k as f32 / 4.0);
                r.h.event(egui::Event::PointerMoved(q));
                r.h.step();
            }
            r.h.run_steps(2);
        },
    },
    Shot {
        name: "draw-shapes",
        shows: "The Circle tool on a Sheet: the circle where the user clicked, and the window that takes its diameter before it is created",
        crop: None,
        run: |r| {
            // Esc has ended the drag of the picture before.
            r.press(egui::pos2(0.0, 0.0), false);
            r.open_sample("sheet");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            r.click("DRAW");
            r.app().ui.selection = Selection::Setup("s1".into());
            r.h.run_steps(4);
            r.h.key_press(Key::C);
            r.h.run_steps(4);
            let rect = r.h.get_by_label("3-D viewport").rect();
            let at = rect.center() + egui::vec2(120.0, -60.0);
            r.press(at, true);
            r.press(at, false);
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "sheet",
        shows: "A Sheet: its size, the depth into the table and the picture of nine places for the work zero in the inspector, and the drawing on the sheet with Z0 top at the zero mark",
        crop: None,
        run: |r| {
            // Esc ends the sizes and the tool of the picture before.
            r.h.key_press(Key::Escape);
            r.h.run_steps(2);
            r.h.key_press(Key::Escape);
            r.h.run_steps(2);
            r.click("SETUP");
            r.app().ui.selection = Selection::Setup("s1".into());
            r.app().ui.inspector_focus = Some("setup-sheet");
            r.app().ui.view2d.choose(false);
            r.h.run_steps(2);
            r.app().view.camera.yaw = -0.9;
            r.app().view.camera.pitch = 0.8;
            r.h.run_steps(4);
            r.app().ui.inspector_focus = None;
            r.h.run_steps(2);
        },
    },
    Shot {
        name: "place-artwork",
        shows: "Place artwork: the drawing in the middle of the sheet, to scale, and the size that each unit gives, before the project changes",
        crop: None,
        run: |r| {
            r.click("DRAW");
            r.app().ui.view2d.choose(true);
            std::fs::write("badge.dxf", badge()).expect("write the drawing");
            r.ask(DialogKind::PlaceArtwork, "badge.dxf");
            r.app().ui.selection = Selection::None;
            r.h.run_steps(2);
            r.click("Place artwork");
            r.settle();
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "sheet-new",
        shows: "A new Sheet: the viewport and the message name the sizes that are still to be typed",
        crop: None,
        run: |r| {
            r.click("SETUP");
            r.click("New Sheet");
            r.settle();
            r.h.run_steps(4);
        },
    },
    Shot {
        name: "pocket-tools",
        shows: "A pocket with two tools: the list in the inspector, a row for each tool in the Browser and a clip for each on the timeline",
        crop: None,
        run: |r| {
            r.open_sample("block");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            r.click("TOOLPATHS");
            r.app().ui.select(Selection::Toolpath("t1".into()));
            r.app().ui.inspector_tab = 0;
            r.h.run_steps(3);
            // The one in the inspector.
            r.h.get_all_by_label("Add tool").last().unwrap().click();
            r.settle();
            let list = "[{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\", stepover = 2.0 }]";
            let e = ModelEdit::set_toolpath_field("t1", "passes.tools", Some(list));
            r.edit(Edit::Model(e));
            r.app().jobs.calculate(CalcTargets::All);
            r.settle();
        },
    },
    Shot {
        name: "pocket-corners",
        shows: "The corners that no tool of a pocket reaches: a ring round each, and the message that goes to them",
        crop: Some((265, 220, 680, 490)),
        run: |r| {
            r.app().show_tab(Tab::Messages);
            r.h.run_steps(3);
            let at = r.h.query_all_by_label_contains("is left in 4 places");
            let first = at.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
            first.expect("the message in the tab").click();
            r.h.run_steps(3);
            r.app().view.camera.distance *= 0.7;
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "v-carve-tools",
        shows: "A V-carving with raised letters: the V tool and the end mill for its flat areas in the inspector, a row for each in the Browser and a clip for each on the timeline",
        crop: None,
        run: |r| {
            r.open_sample("vcarve");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            // Room for the border in the stock.
            let stock = "{ kind = \"block\", margin = [16, 16, 12] }";
            r.edit(Edit::Model(ModelEdit::set_setup_field(
                "s1",
                "stock",
                Some(stock),
            )));
            r.click("TOOLPATHS");
            r.app().ui.select(Selection::Toolpath("t1".into()));
            r.app().ui.inspector_tab = 0;
            r.h.run_steps(3);
            // The one in the inspector.
            r.h.get_all_by_label("Add tool").last().unwrap().click();
            r.settle();
            for (field, value) in [
                // The tool of the project has the number of the end mill.
                ("tool", "\"fluut/starter#vbit-60\""),
                ("geometry.border", "{ distance = 12 }"),
            ] {
                let e = ModelEdit::set_toolpath_field("t1", field, Some(value));
                r.edit(Edit::Model(e));
            }
            // The whole of the larger stock, wherever the camera was.
            r.click("Home view");
            r.h.run_steps(60);
            r.app().view.camera.yaw = -1.3;
            r.app().view.camera.pitch = 0.95;
            r.app().view.camera.distance *= 0.95;
            r.app().jobs.calculate(CalcTargets::All);
            r.settle();
            // From the top of the list.
            r.h.get_by_label_contains("Tools for the flat areas")
                .scroll_to_me();
            r.h.run_steps(20);
        },
    },
    Shot {
        name: "v-carve-raised",
        shows: "The simulation of the raised letters: the ground is flat, and the walls of the letters slope",
        crop: Some((265, 220, 680, 370)),
        run: |r| {
            r.app().jobs.simulate("s1");
            r.settle();
            r.click("SIMULATE");
            r.app().show_tab(Tab::Simulation);
            r.app().view.camera.distance *= 0.62;
            r.h.run_steps(3);
        },
    },
    Shot {
        name: "inlay-plug",
        shows: "A V inlay before anything is calculated: a row for each half in the Browser, the plug mirrored on its Sheet in the 2D view, and the values of the pair in the inspector",
        crop: None,
        run: |r| {
            r.open_sample("inlay");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            // A turn shows that the plug is mirrored.
            let turn = InlayEdit::set_half("i1", Half::Plug, "turn", Some("14"));
            r.edit(Edit::Model(ModelEdit::Inlay(turn)));
            r.click("TOOLPATHS");
            let plug = Selection::half("i1", Half::Plug);
            r.app().ui.select(plug);
            r.app().ui.inspector_tab = 0;
            r.h.run_steps(20);
        },
    },
    Shot {
        name: "inlay-fit",
        shows: "Show fit: the joint of a V inlay cut through, with the plug in the pocket, the glue gap under it and the gap between the sheets, and the gaps in numbers",
        crop: Some((300, 150, 680, 600)),
        run: |r| {
            r.click("SIMULATE");
            // The button of the ribbon.
            let buttons = r.h.query_all_by_label("Show fit");
            let first = buttons.min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
            first.expect("the command").click();
            r.h.run_steps(3);
            r.click("Simulate both halves");
            for _ in 0..3 {
                r.settle();
            }
            r.h.get_by_label("The joint cut through");
        },
    },
    Shot {
        name: "inspector-menu",
        shows: "The menu ⋯ at the right of the name in the inspector: the commands of the toolpath, as on its context menu in the Browser",
        crop: Some((830, 190, 450, 650)),
        run: |r| {
            r.open_sample("block");
            if r.h.query_by_label("Don't save").is_some() {
                r.click("Don't save");
                r.settle();
            }
            r.app().ui.selection = Selection::Toolpath("t2".into());
            r.h.run_steps(3);
            r.click("More commands");
        },
    },
    Shot {
        name: "built-in-differences",
        shows: "Show differences for a built-in machine that was changed: the lines of the original and of the file, with their numbers, and Reset to original",
        crop: None,
        run: |r| {
            if r.h.query_by_label("Dark theme").is_some() {
                r.click("Dark theme");
            }
            r.app().jobs.user_dir = Some("user".into());
            let file = "user/built-in/machines/generic-3axis-router.machine.toml";
            let text = std::fs::read_to_string(file).expect("the built-in machine");
            let text = text.replace("max_rapid = 15000", "max_rapid = 12000");
            std::fs::write(file, text).expect("change the built-in machine");
            r.app().jobs.edit(fluut_app::jobs::Edit::ReloadDefinitions);
            r.settle();
            r.click("LIBRARY");
            r.click("Machines");
            let row = r.h.get_all_by_label("Generic 3-axis router").last();
            row.expect("the machine in the list").click();
            r.h.run_steps(4);
            // The form keeps its scroll position from the shots before.
            r.h.get_by_label("Show differences").scroll_to_me();
            r.h.run_steps(5);
            r.click("Show differences");
            r.h.run_steps(5);
        },
    },
];

/// A small drawing, 50 × 30 in a unit that it does not name.
fn badge() -> String {
    let line = |a: [i32; 2], b: [i32; 2]| {
        let [ax, ay] = a;
        let [bx, by] = b;
        format!("0\nLINE\n8\n0\n10\n{ax}\n20\n{ay}\n11\n{bx}\n21\n{by}\n")
    };
    let circle = |x: i32, r: i32| format!("0\nCIRCLE\n8\n0\n10\n{x}\n20\n15\n40\n{r}\n");
    let corners = [[8, 0], [42, 0], [50, 15], [42, 30], [8, 30], [0, 15]];
    let sides = (0..6).map(|i| line(corners[i], corners[(i + 1) % 6]));
    let all: String = sides.collect();
    let holes = circle(25, 9) + &circle(8, 2) + &circle(42, 2);
    format!("0\nSECTION\n2\nENTITIES\n{all}{holes}0\nENDSEC\n0\nEOF\n")
}

/// The report in the crash report shot: fixed, so the picture does not
/// change with the version.
const CRASH_REPORT: &str = "FluutCAM crash report
This file stays on your computer. Nothing in it has been sent anywhere,
and it holds no project data.

Application: fluutcam
Version: 0.2.0
Operating system: windows x86_64
Time (Unix seconds): 1795000000
Crash: stack overflow
Exit status: Windows exception code 0xC00000FD

The program stopped without a Rust panic, so there is no backtrace.

Last log lines (from fluutcam.log, at most 60):
2026-11-04T11:58:02.114Z INFO  fluutcam: FluutCAM 0.2.0 on windows x86_64
2026-11-04T11:58:02.530Z INFO  fluutcam: graphics adapter: Example GPU (DiscreteGpu, Dx12 backend)
";

const DATE: &str = "2026-11-04";
const TIME: &str = "12:00:00";

fn clock() -> (String, String) {
    (DATE.into(), TIME.into())
}

impl Rig {
    fn app(&mut self) -> &mut FluutApp {
        self.h
            .state_mut()
            .as_mut()
            .expect("built on the first frame")
    }

    /// Steps the window until no job runs and no dialog waits; the worker has its own thread.
    /// Where a handle of the selected artwork is.
    fn handle(&mut self, g: Grip) -> egui::Pos2 {
        self.app().view.artwork_handle(g).expect("the handle")
    }

    /// Presses the left button, or lets it go.
    fn press(&mut self, pos: egui::Pos2, pressed: bool) {
        self.h.event(egui::Event::PointerMoved(pos));
        self.h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        self.h.step();
    }

    fn settle(&mut self) {
        for _ in 0..4000 {
            self.h.step();
            let a = self.app();
            if !a.jobs.is_busy() && !a.dialogs.is_open() {
                self.h.run_steps(3);
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("a job did not finish");
    }

    /// Adds a fixture of each of `kinds` to the first Setup.
    fn add_fixtures(&mut self, kinds: &[&str]) {
        for kind in kinds {
            let snap = self.app().jobs.snapshot.clone().expect("a project is open");
            let edit = fluut_app::vm::setup::setup_edit(&snap, "s1", "fixtures.add", kind)
                .expect("the fixture is added");
            self.edit(Edit::Model(edit));
        }
    }

    /// Makes an edit, and waits until the window has it.
    fn edit(&mut self, e: Edit) {
        let before = self.app().jobs.snapshot.clone().map(|s| s.revision);
        self.app().jobs.edit(e);
        for _ in 0..4000 {
            self.h.step();
            if self.app().jobs.snapshot.as_ref().map(|s| s.revision) != before {
                self.h.run_steps(3);
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("an edit did not arrive");
    }

    fn click(&mut self, label: &str) {
        self.h.get_by_label(label).click();
        self.h.run_steps(3);
    }

    /// Answers the question about the simulation with yes, if it is there.
    fn post_anyway(&mut self) {
        if self.h.query_by_label("Post anyway…").is_some() {
            self.click("Post anyway…");
            self.settle();
        }
    }

    /// The next dialog of `kind` answers `path`.
    fn ask(&mut self, kind: DialogKind, path: impl Into<PathBuf>) {
        let a = self.app();
        if !a.dialogs.is_scripted() {
            a.dialogs = Dialogs::scripted();
        }
        a.dialogs.answer(kind, path);
    }

    /// Opens a reference project from the work folder (a copy of it).
    fn open_sample(&mut self, name: &str) {
        let from = self.samples.join(name);
        copy_dir(&from, Path::new(name));
        let path: PathBuf = [name, &format!("{name}.fluut")].iter().collect();
        self.click("MODEL");
        self.ask(DialogKind::Open, path);
        self.click("Open");
        self.settle();
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create folder");
    for e in std::fs::read_dir(from).expect("read folder") {
        let e = e.expect("entry");
        let dest = to.join(e.file_name());
        if e.file_type().expect("type").is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).expect("copy file");
        }
    }
}

fn encode_png(img: &RgbaImage, crop: Option<(u32, u32, u32, u32)>) -> Vec<u8> {
    let view;
    let img = match crop {
        Some((x, y, w, h)) => {
            view = image::imageops::crop_imm(
                img,
                x,
                y,
                w.min(img.width() - x),
                h.min(img.height() - y),
            )
            .to_image();
            &view
        }
        None => img,
    };
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Best, FilterType::Adaptive)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgba8,
        )
        .expect("encode png");
    bytes
}

/// Lays out every percentage a job can show, in every text style, so that the
/// glyphs are in the font atlas in the same order each run. Which percentages
/// the window draws depends on how long its jobs take, and another order of
/// the atlas changes single pixels of other text.
fn lay_out_progress(ctx: &egui::Context) {
    let fonts: Vec<egui::FontId> = ctx.global_style().text_styles.values().cloned().collect();
    ctx.fonts_mut(|f| {
        for font in &fonts {
            for p in 0..=100 {
                for text in [format!("{p}%"), format!("Calculating {p} %")] {
                    f.layout_no_wrap(text, font.clone(), egui::Color32::WHITE);
                }
            }
        }
    });
}

fn main() {
    let mut out: Option<PathBuf> = None;
    let mut check = false;
    for a in std::env::args().skip(1) {
        if a == "--check" {
            check = true;
            continue;
        }
        if a == "--list" {
            println!("| File | Shows |\n|---|---|");
            for s in SHOTS {
                println!("| `{}.png` | {} |", s.name, s.shows);
            }
            return;
        }
        out = Some(PathBuf::from(a));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = std::path::absolute(out.unwrap_or_else(|| root.join("docs/wiki/images")))
        .expect("absolute out dir");
    if !check {
        std::fs::create_dir_all(&out).expect("create out dir");
    }
    let samples = std::path::absolute(root.join("crates/fluut-cli/tests/projects"))
        .expect("absolute samples dir");

    // A fresh work folder: every path on screen is relative to it.
    let work = std::env::temp_dir().join(format!("fluut-screenshots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("create work dir");
    std::env::set_current_dir(&work).expect("enter work dir");

    // The primary backends only: the OpenGL backend overflows its thread's
    // stack in debug builds on Windows. The adapter choice prefers a
    // software rasteriser, which keeps the pictures the same everywhere.
    let mut setup = default_wgpu_setup();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(c) = &mut setup {
        c.instance_descriptor.backends = eframe::egui_wgpu::wgpu::Backends::PRIMARY;
    }
    let render = create_render_state(setup, eframe::egui_wgpu::RendererOptions::PREDICTABLE);
    let shared = render.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(SIZE.0, SIZE.1))
        .with_pixels_per_point(1.0)
        .with_theme(egui::Theme::Dark)
        .renderer(WgpuTestRenderer::from_render_state(render))
        .build_ui_state(
            move |ui, app: &mut State| {
                app.get_or_insert_with(|| {
                    // A user folder in the work folder, never the real one.
                    let user = Some(PathBuf::from("user"));
                    let (render, t0) = (Some(shared.clone()), Instant::now());
                    let mut a = FluutApp::new_with(ui.ctx(), render, None, t0, false, user);
                    a.ui.clock = clock;
                    a
                })
                .frame(ui);
            },
            None,
        );
    let mut rig = Rig { h, samples };
    let mut drift: Vec<String> = Vec::new();
    rig.h.step();
    // The fonts that the window set in its first frame are there from the next.
    rig.h.step();
    lay_out_progress(&rig.h.ctx);
    for s in SHOTS {
        (s.run)(&mut rig);
        // No pointer in the picture.
        rig.h.input_mut().events.push(egui::Event::PointerGone);
        // The cursor of a text field stays on: how far its blinking is depends on
        // how long the jobs before it took.
        (rig.h.ctx).all_styles_mut(|s| s.visuals.text_cursor.blink = false);
        rig.h.run_steps(2);
        let img = rig.h.render().expect("render the window");
        let path = out.join(format!("{}.png", s.name));
        let bytes = encode_png(&img, s.crop);
        if check {
            // A missing file counts as drift as well.
            if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                drift.push(format!("{}.png", s.name));
            }
        } else {
            std::fs::write(&path, bytes).expect("write png");
            println!("{}", path.display());
        }
        rig.h.key_press(Key::Escape);
        rig.h.run_steps(3);
    }
    let _ = std::env::set_current_dir(&out);
    let _ = std::fs::remove_dir_all(&work);
    if check {
        if drift.is_empty() {
            println!(
                "screenshots: {} pictures match the committed ones",
                SHOTS.len()
            );
        } else {
            eprintln!(
                "screenshots: {} of {} pictures differ from the committed ones:",
                drift.len(),
                SHOTS.len()
            );
            for d in &drift {
                eprintln!("  {d}");
            }
            eprintln!("run `cargo xtask screenshots` and commit the new pictures");
            std::process::exit(1);
        }
    }
}
