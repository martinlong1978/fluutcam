// SPDX-License-Identifier: MIT OR Apache-2.0

//! The ribbon (S 08 §8.3): stage tabs and their groups of commands. What
//! each stage holds, and what is enabled, comes from
//! [`RibbonVm`]; this file paints it and runs the commands.

use super::draw::taken_ids;
use super::{UiState, browser, group_frame, icons, project};
use crate::brand::{self, Palette, c};
use crate::change::Change;
use crate::dialogs::{DialogKind, Dialogs};
use crate::jobs::{CalcTargets, Edit, Jobs};
use crate::scene::PathFrame;
use crate::text::tr;
use crate::vm::Selection;
use crate::vm::artwork::edit::{self, Act};
use crate::vm::artwork::select::ArtworkSel;
use crate::vm::height_pick::{self, HeightRow};
use crate::vm::pick::PickMode;
use crate::vm::ribbon::{
    Command, CommandVm, GroupId, GroupVm, MenuAction, MenuItemVm, RibbonCx, RibbonVm, Stage, Target,
};
use crate::vm::setup::sheet;
use crate::vm::tool_list::ToolAct;
use crate::vm::{bodies, paths, section, tree};
use eframe::egui::containers::menu;
use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Layout, RichText, Sense, Stroke, Vec2,
};
use fluut_core::fluut_sim::Step;
use fluut_model::Group;
use fluut_model::project::{DisplayUnit, SetupKind};

/// Height of a small button; three of them stack beside a large one.
const ROW: f32 = 24.0;
const ROW_GAP: f32 = 2.0;
const LARGE_HEIGHT: f32 = 3.0 * ROW + 2.0 * ROW_GAP;
const LARGE_MIN_WIDTH: f32 = 60.0;
const LARGE_ICON: f32 = 24.0;
const SMALL_ICON: f32 = 16.0;
const LABEL_SIZE: f32 = 12.0;
const GROUP_LABEL_SIZE: f32 = 11.0;
const GROUP_LABEL_HEIGHT: f32 = 15.0;
/// Width of the post dropdown.
const POST_WIDTH: f32 = 230.0;
/// The width kept for the pinned groups until they have been measured.
const PINNED_WIDTH: f32 = 200.0;
/// The narrowest a menu of a command is.
const MENU_MIN_WIDTH: f32 = 120.0;
/// The arrow after a submenu's name in a context menu.
const SUBMENU_ARROW: &str = "›";
/// Room for the arrow of a button that opens a menu.
const MENU_ARROW: f32 = 12.0;

fn label_font() -> FontId {
    FontId::proportional(LABEL_SIZE)
}

/// The width a small button needs for its label, and its menu arrow.
fn small_width(ui: &egui::Ui, item: &CommandVm) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(item.label.clone(), label_font(), c(brand::INK));
    let arrow = if item.menu.is_some() { MENU_ARROW } else { 0.0 };
    SMALL_ICON + galley.size().x + 16.0 + arrow
}

/// The small down arrow at the right of a button that opens a menu.
fn menu_arrow(ui: &egui::Ui, rect: egui::Rect, colour: egui::Color32) {
    let o = egui::pos2(rect.right() - MENU_ARROW / 2.0 - 2.0, rect.center().y);
    let s = Stroke::new(1.5, colour);
    ui.painter()
        .line_segment([o + Vec2::new(-3.0, -1.5), o + Vec2::new(0.0, 1.5)], s);
    ui.painter()
        .line_segment([o + Vec2::new(0.0, 1.5), o + Vec2::new(3.0, -1.5)], s);
}

/// A command button: large with the icon over the label, small with the
/// icon before it. A command that is a menu has an arrow after its label.
fn button(ui: &mut egui::Ui, item: &CommandVm, width: f32, p: &Palette) -> egui::Response {
    let text = if item.enabled { p.text } else { p.weak_text };
    let galley = ui
        .painter()
        .layout_no_wrap(item.label.clone(), label_font(), c(text));
    let size = if item.large {
        Vec2::new((galley.size().x + 14.0).max(LARGE_MIN_WIDTH), LARGE_HEIGHT)
    } else {
        Vec2::new(width, ROW)
    };
    let sense = if item.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    r.widget_info(|| {
        let mut info =
            egui::WidgetInfo::labeled(egui::WidgetType::Button, item.enabled, &item.label);
        if item.command.is_toggle() {
            info.selected = Some(item.checked);
        }
        info
    });
    if ui.is_rect_visible(rect) {
        // A toggle that is on looks pressed.
        if item.checked {
            let fill = c(brand::CUTTER_ORANGE).gamma_multiply(0.25);
            let corner = CornerRadius::same(4);
            ui.painter().rect_filled(rect, corner, fill);
        }
        if item.enabled && (r.hovered() || r.has_focus()) {
            let fill = if r.is_pointer_button_down_on() {
                c(brand::CUTTER_ORANGE).gamma_multiply(0.35)
            } else {
                c(p.raised)
            };
            let stroke = Stroke::new(1.0, c(brand::CUTTER_ORANGE));
            let corner = CornerRadius::same(4);
            ui.painter()
                .rect(rect, corner, fill, stroke, egui::StrokeKind::Inside);
        }
        if item.large {
            let top = rect.center_top() + Vec2::new(0.0, 14.0);
            let icon = egui::Rect::from_min_size(
                top - Vec2::new(LARGE_ICON / 2.0, 0.0),
                Vec2::splat(LARGE_ICON),
            );
            icons::paint(ui, icon, item.icon, LARGE_ICON, item.enabled, p);
            let at =
                rect.center_bottom() - Vec2::new(galley.size().x / 2.0, galley.size().y + 12.0);
            ui.painter().galley(at.round(), galley, c(text));
        } else {
            let icon = egui::Rect::from_min_size(
                rect.left_center() + Vec2::new(5.0, -SMALL_ICON / 2.0),
                Vec2::splat(SMALL_ICON),
            );
            icons::paint(ui, icon, item.icon, SMALL_ICON, item.enabled, p);
            let at = rect.left_center() + Vec2::new(SMALL_ICON + 10.0, -galley.size().y / 2.0);
            ui.painter().galley(at.round(), galley, c(text));
            if item.menu.is_some() {
                menu_arrow(ui, rect, c(text));
            }
        }
    }
    r.on_hover_text(&item.tooltip)
}

/// The entries of a command's menu, as buttons; the one clicked, which
/// closes the menu. The ribbon, the Browser's context menu and the
/// inspector all list a menu with this.
pub(super) fn menu_items(ui: &mut egui::Ui, items: &[MenuItemVm]) -> Option<MenuAction> {
    let mut chosen = None;
    ui.set_min_width(MENU_MIN_WIDTH);
    for it in items {
        if let MenuAction::Submenu(sub) = &it.action {
            // A group of entries: the types of a gallery.
            ui.add_enabled_ui(it.enabled, |ui| {
                let b = egui::Button::new(&it.label).right_text(SUBMENU_ARROW);
                let (_, inner) =
                    menu::SubMenuButton::from_button(b).ui(ui, |ui| menu_items(ui, sub));
                if let Some(a) = inner.and_then(|x| x.inner) {
                    chosen = Some(a);
                }
            });
            continue;
        }
        let mut b = egui::Button::new(&it.label).selected(it.checked);
        if let Some(t) = &it.badge {
            b = b.right_text(RichText::new(t).small().color(c(brand::AMBER)));
        }
        if ui
            .add_enabled(it.enabled, b)
            .on_hover_text(&it.tooltip)
            .on_disabled_hover_text(&it.tooltip)
            .clicked()
        {
            chosen = Some(it.action.clone());
            ui.close();
        }
    }
    chosen
}

/// A command as a button of a context menu or a panel: its label and
/// keys, its tooltip, and why it is greyed out.
fn command_button(ui: &mut egui::Ui, item: &CommandVm) -> egui::Response {
    // The keys are in the tooltip: a menu entry with keys beside it would be
    // announced with them, and named differently from the ribbon button.
    // A toggle is a check box that shows whether it is on.
    let r = if item.command.is_toggle() {
        let mut on = item.checked;
        ui.add_enabled(item.enabled, egui::Checkbox::new(&mut on, &item.label))
    } else {
        ui.add_enabled(item.enabled, egui::Button::new(&item.label))
    };
    r.on_hover_text(&item.tooltip)
        .on_disabled_hover_text(&item.tooltip)
}

/// A context menu (#27): the commands of the object, in groups, each the
/// ribbon's own command: the same label, keys and enabled state, run by the
/// same code. The viewport adds the view commands. While `focus` is set, the
/// first command that can run asks for the keyboard; it clears `focus` once
/// it has it (#227).
pub(super) fn context_menu(
    ui: &mut egui::Ui,
    vm: &RibbonVm,
    target: Target,
    viewport: bool,
    focus: &mut bool,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
) {
    let (jobs, state, dialogs) = run_with;
    let mut chosen = None;
    let mut first = *focus;
    for (i, group) in vm.context_menu(target, viewport).iter().enumerate() {
        if i > 0 {
            ui.separator();
        }
        for item in group {
            let r = if item.menu.is_some() {
                let (action, r) = submenu(ui, item, &item.label);
                chosen = action.or(chosen.take());
                r
            } else {
                let r = command_button(ui, item);
                if r.clicked() {
                    chosen = Some(MenuAction::Run(item.command));
                }
                r
            };
            if first && item.enabled {
                first = false;
                if r.has_focus() {
                    *focus = false;
                } else {
                    r.request_focus();
                    ui.ctx().request_repaint();
                }
            }
        }
    }
    if let Some(a) = chosen {
        run_action(&a, vm, jobs, state, dialogs);
        ui.close();
    }
}

/// Commands of the selected object as buttons in a panel: those that the
/// inspector keeps in sight (#227).
pub(super) fn command_row(
    ui: &mut egui::Ui,
    vm: &RibbonVm,
    commands: &[Command],
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
) {
    let (jobs, state, dialogs) = run_with;
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        for c in commands.iter().filter(|c| vm.offered(**c)) {
            let item = vm.item(*c);
            if command_button(ui, &item).clicked() {
                chosen = Some(MenuAction::Run(item.command));
            }
        }
    });
    if let Some(a) = chosen {
        run_action(&a, vm, jobs, state, dialogs);
    }
}

/// A command that is a menu, as a submenu of a context menu or a menu
/// button in a panel, under `label`; the entry chosen, and its own button.
pub(super) fn submenu(
    ui: &mut egui::Ui,
    item: &CommandVm,
    label: &str,
) -> (Option<MenuAction>, egui::Response) {
    let items = item.menu.as_deref().unwrap_or_default();
    if !item.enabled {
        let r = ui
            .add_enabled(false, egui::Button::new(label))
            .on_disabled_hover_text(&item.tooltip);
        return (None, r);
    }
    let content = |ui: &mut egui::Ui| menu_items(ui, items);
    if menu::is_in_menu(ui) {
        // The UI font has no "⏵", egui's own arrow for a submenu.
        let b = egui::Button::new(label).right_text(SUBMENU_ARROW);
        let (r, inner) = menu::SubMenuButton::from_button(b).ui(ui, content);
        (inner.and_then(|x| x.inner), r)
    } else {
        let menu = ui.menu_button(label, content);
        (menu.inner.flatten(), menu.response)
    }
}

/// The ribbon's commands for `selection`, as a context menu or a panel
/// offers them for the object it shows.
pub(super) fn vm_for(jobs: &Jobs, state: &UiState, selection: &Selection) -> RibbonVm {
    RibbonVm::new(
        jobs,
        RibbonCx {
            stage: state.stage,
            selection,
            playback: &state.playback,
            path_frame: state.path_frame,
            view2d: state.view2d,
            display: &state.display,
            strip: state.timeline.strip,
            show_stock: state.show_stock,
            keys: &state.keys,
        },
    )
}

/// Runs a based-on command (#26), if it is enabled, without the dialogs
/// that other commands need: New Setup based on the current one of a kind,
/// Base on, Detach. `false` for any other.
pub(super) fn run_based_on(a: &MenuAction, vm: &RibbonVm, jobs: &mut Jobs) -> bool {
    let (command, parent) = match a {
        MenuAction::Run(c @ (Command::NewBasedOn(_) | Command::Detach)) => (*c, None),
        MenuAction::BaseOn(p) => (Command::BaseOn, Some(p.as_str())),
        MenuAction::Run(_) | MenuAction::UsePost(_) | MenuAction::Submenu(_) => return false,
    };
    let (Some(setup), Some(snap)) = (vm.setup.as_deref(), jobs.snapshot.clone()) else {
        return true;
    };
    if !vm.enabled(command) {
        return true;
    }
    match command {
        Command::NewBasedOn(kind) => jobs.add_setup(kind, Some(setup)),
        _ => match crate::change::setup_entry(&snap, setup, "based_on", parent.unwrap_or("")) {
            Ok(e) => jobs.edit(e),
            Err(why) => log::warn!("{why}"),
        },
    }
    true
}

/// Runs the entry chosen from a menu of the ribbon.
pub(super) fn run_action(
    a: &MenuAction,
    vm: &RibbonVm,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    if run_based_on(a, vm, jobs) {
        return;
    }
    match a {
        MenuAction::Run(c) => run(*c, vm, jobs, state, dialogs),
        MenuAction::UsePost(p) if vm.enabled(Command::ChoosePost) => {
            let e = fluut_model::edit::Edit::SetPost(p.clone());
            jobs.edit(Edit::Model(e));
        }
        _ => {}
    }
}

/// What a click on a command button asks for: the command, or for a menu
/// the entry chosen from the menu it opens below the button.
fn clicked(item: &CommandVm, r: &egui::Response) -> Option<MenuAction> {
    match &item.menu {
        None => r.clicked().then_some(MenuAction::Run(item.command)),
        Some(_) if !item.enabled => None,
        Some(items) => egui::Popup::menu(r)
            .show(|ui| menu_items(ui, items))
            .and_then(|x| x.inner),
    }
}

/// The commands of a group: large ones side by side, runs of small ones
/// stacked in columns of three, with one width per column.
fn commands(ui: &mut egui::Ui, g: &GroupVm, p: &Palette) -> Vec<MenuAction> {
    let mut chosen = Vec::new();
    let mut i = 0;
    while i < g.items.len() {
        if g.items[i].command == Command::ChoosePost {
            ui.add_space(6.0);
            chosen.extend(post_choice(ui, &g.items[i]));
            i += 1;
            continue;
        }
        if g.items[i].large {
            let r = button(ui, &g.items[i], 0.0, p);
            chosen.extend(clicked(&g.items[i], &r));
            i += 1;
            continue;
        }
        let run = g.items[i..].iter().take_while(|x| !x.large).count();
        for column in g.items[i..i + run].chunks(3) {
            let width = column
                .iter()
                .map(|x| small_width(ui, x))
                .fold(0.0, f32::max);
            ui.allocate_ui(Vec2::new(width, LARGE_HEIGHT), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = ROW_GAP;
                    for item in column {
                        let r = button(ui, item, width, p);
                        chosen.extend(clicked(item, &r));
                    }
                });
            });
        }
        i += run;
    }
    chosen
}

/// The post that Post writes with, as a list that shows the one in use and
/// whether it is the machine's (#69); the entry chosen.
fn post_choice(ui: &mut egui::Ui, item: &CommandVm) -> Option<MenuAction> {
    let items = item.menu.as_deref().unwrap_or_default();
    let used = items.iter().find(|i| i.checked);
    let badge = used.and_then(|i| i.badge.as_ref());
    let used = used.map_or_else(|| tr("post-none"), |i| i.label.clone());
    let mut chosen = None;
    ui.allocate_ui(Vec2::new(POST_WIDTH, LARGE_HEIGHT), |ui| {
        ui.vertical(|ui| {
            // The badge of the post in use stands above the list (#88).
            let above = Layout::bottom_up(Align::Min);
            ui.allocate_ui_with_layout(Vec2::new(POST_WIDTH, 27.0), above, |ui| {
                ui.set_min_height(27.0);
                if let Some(t) = badge {
                    ui.label(RichText::new(t).small().color(c(brand::AMBER)))
                        .on_hover_text(&item.tooltip);
                }
            });
            ui.add_enabled_ui(item.enabled, |ui| {
                egui::ComboBox::from_id_salt("post")
                    .selected_text(used)
                    .width(POST_WIDTH)
                    .show_ui(ui, |ui| chosen = menu_items(ui, items))
                    .response
                    .on_hover_text(&item.tooltip)
                    .on_disabled_hover_text(&item.tooltip);
            });
        });
    });
    chosen
}

/// Where the frame of a group was last drawn, for the layout test.
pub(super) fn group_rect_id(g: GroupId) -> egui::Id {
    egui::Id::new(("ribbon_group", g))
}

fn group(ui: &mut egui::Ui, g: &GroupVm, p: &Palette) -> Vec<MenuAction> {
    let mut clicked = Vec::new();
    let framed = group_frame(p).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let row = ui.horizontal(|ui| {
                ui.set_min_height(LARGE_HEIGHT);
                ui.spacing_mut().item_spacing.x = 2.0;
                clicked = commands(ui, g, p);
            });
            let galley = ui.painter().layout_no_wrap(
                g.label.clone(),
                FontId::proportional(GROUP_LABEL_SIZE),
                c(p.weak_text),
            );
            let width = row.response.rect.width().max(galley.size().x);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(width, GROUP_LABEL_HEIGHT), Sense::hover());
            ui.painter().text(
                rect.center_bottom(),
                Align2::CENTER_BOTTOM,
                &g.label,
                FontId::proportional(GROUP_LABEL_SIZE),
                c(p.weak_text),
            );
        });
    });
    ui.data_mut(|d| d.insert_temp(group_rect_id(g.id), framed.response.rect));
    clicked
}

/// The stage tabs: upper case, the current one underlined in the accent.
fn stage_tabs(ui: &mut egui::Ui, state: &mut UiState, p: &Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        // The underline shows the stage; no selection fill behind the text.
        ui.visuals_mut().selection.bg_fill = egui::Color32::TRANSPARENT;
        ui.visuals_mut().selection.stroke = Stroke::NONE;
        for s in Stage::ALL {
            let on = state.stage == s;
            let label = s.label().to_uppercase();
            let colour = if on { p.text } else { p.weak_text };
            let text = egui::RichText::new(label).size(13.0).color(c(colour));
            let r = ui.add(egui::Button::selectable(on, text).frame_when_inactive(false));
            if on {
                let y = r.rect.bottom() + 1.0;
                ui.painter().hline(
                    r.rect.x_range(),
                    y,
                    Stroke::new(2.0, c(brand::CUTTER_ORANGE)),
                );
            }
            if r.clicked() {
                state.stage = s;
            }
        }
    });
}

/// Runs a view command, if it is enabled: the ribbon, the viewport's context
/// menu, the view cube's arrows, the toolpath inspector and the timeline's
/// fold all come here.
/// The viewport starts a turn, or draws the other toolpath frame, on its
/// next frame.
pub(super) fn run_view(c: Command, vm: &RibbonVm, state: &mut UiState) {
    if !vm.enabled(c) {
        return;
    }
    if let Some(turn) = c.roll_turn() {
        state.view_roll += turn;
    }
    if c == Command::MachineAxes {
        state.path_frame = match state.path_frame {
            PathFrame::Part => PathFrame::Machine,
            PathFrame::Machine => PathFrame::Part,
        };
    }
    if c == Command::Timeline {
        state.timeline.strip.open = !state.timeline.strip.open;
    }
    if c == Command::ShowStock {
        toggle_stock(state);
    }
    if c == Command::ShowToolpaths {
        state.display.paths_off = !state.display.paths_off;
    }
    if c == Command::FlatView {
        state.view2d.choose(!state.view2d.flat);
    }
    if c == Command::Grid {
        state.view2d.grid = !state.view2d.grid;
    }
    if c == Command::Snap {
        state.view2d.snap = !state.view2d.snap;
    }
    if let Command::Draw(tool) = c {
        state.drawing = None;
        if state.view2d.draw == Some(tool) && state.view2d.flat {
            state.view2d.draw = None;
        } else {
            state.view2d.draw = Some(tool);
            // Drawing is in the flat view, and ends a pick.
            state.view2d.choose(true);
            state.pick = None;
            state.display.measure = None;
        }
    }
}

/// Switches **Show stock**. The stock shows on the Simulate stage only
/// (#214), so from another one the command opens that stage with the stock
/// on, and never switches it off unseen.
pub(super) fn toggle_stock(state: &mut UiState) {
    if state.stage == Stage::Simulate {
        state.show_stock = !state.show_stock;
    } else {
        state.show_stock = true;
        state.stage = Stage::Simulate;
    }
}

/// Runs a command of the model's display (#61), if it is enabled: showing
/// and hiding bodies, Measure and Section view. They change the view, never
/// the project.
pub(super) fn run_display(c: Command, vm: &RibbonVm, jobs: &Jobs, state: &mut UiState) {
    if !vm.enabled(c) {
        return;
    }
    let snap = jobs.snapshot.as_deref();
    let d = &mut state.display;
    match c {
        Command::ToggleBody => {
            if let (Some(t), Some(s)) = (vm.path(), snap) {
                paths::toggle(d, &paths::all(s), t);
            } else if let Some(b) = &vm.body {
                bodies::toggle(&mut d.hidden, b);
            }
        }
        Command::IsolateBody => {
            if let (Some(t), Some(s)) = (vm.path(), snap) {
                paths::isolate(d, &paths::all(s), t);
            } else if let (Some(b), Some(s)) = (&vm.body, snap) {
                bodies::isolate(&mut d.hidden, &bodies::all(s), b);
            }
        }
        Command::ShowAllBodies => {
            d.hidden.clear();
            d.hidden_paths.clear();
            d.paths_off = false;
        }
        Command::Measure => {
            if d.measure.take().is_none() {
                d.measure = Some(Default::default());
                // One tool on the model at a time.
                state.pick = None;
                if let Some(sec) = &mut d.section {
                    sec.picking = false;
                }
            }
        }
        Command::SectionView => {
            let was_off = d.section.take().is_none();
            if was_off {
                let scene = snap.and_then(|s| super::viewport::shown_scene(s, &state.selection));
                let bounds = scene.and_then(|s| section::model_bounds(&s));
                d.section = Some(section::SectionState::new(bounds.as_ref()));
            }
        }
        _ => {}
    }
}

/// Runs a command, if it is enabled. The guide runs its steps through here.
pub(super) fn run(
    c: Command,
    vm: &RibbonVm,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    if !vm.enabled(c) {
        return;
    }
    match c {
        Command::NewProject => {
            let units = jobs
                .snapshot
                .as_ref()
                .map_or(DisplayUnit::Mm, |s| s.project.units);
            project::ask(jobs, dialogs, DialogKind::New(units));
        }
        Command::Open => project::ask(jobs, dialogs, DialogKind::Open),
        // Read-only: another FluutCAM has the file, so Save asks where.
        Command::Save if jobs.snapshot.as_ref().is_some_and(|s| s.read_only) => {
            project::ask(jobs, dialogs, DialogKind::SaveAs);
        }
        Command::Save => jobs.save(),
        Command::SaveAs => project::ask(jobs, dialogs, DialogKind::SaveAs),
        Command::ImportModel => project::ask(jobs, dialogs, DialogKind::Import),
        Command::Reimport => jobs.reimport(),
        Command::Undo => jobs.undo(),
        Command::Redo => jobs.redo(),
        Command::NewSetup(kind) => {
            jobs.add_setup(kind, None);
            // It has no size until one is typed there.
            if kind == SetupKind::Sheet {
                state.inspector_focus = Some(sheet::GROUP);
            }
        }
        Command::NewSetupBasedOn => {
            if let (Some(id), Some(kind)) = (&vm.setup, vm.setup_kind) {
                jobs.add_setup(kind, Some(id));
            }
        }
        Command::NewBasedOn(_) | Command::Detach => {
            run_based_on(&MenuAction::Run(c), vm, jobs);
        }
        // Parameters live in the inspector: show the Setup, at that group.
        Command::Stock | Command::WorkZero => {
            if let Some(id) = &vm.setup {
                state.selection = Selection::Setup(id.clone());
                state.inspector_focus = Some(match (c, vm.setup_kind) {
                    (Command::WorkZero, _) => "setup-zero",
                    (_, Some(SetupKind::Sheet)) => sheet::GROUP,
                    _ => "setup-stock",
                });
            }
        }
        // The new fixture shows in the inspector, where its numbers are.
        Command::AddFixture(kind) => {
            if let (Some(id), Some(s)) = (&vm.setup, jobs.snapshot.clone()) {
                match crate::change::setup_entry(&s, id, "fixtures.add", kind.as_str()) {
                    Ok(e) => jobs.edit(e),
                    Err(why) => log::warn!("{why}"),
                }
                state.selection = Selection::Setup(id.clone());
                state.inspector_focus = Some("setup-fixtures");
            }
        }
        Command::AddToolpath(t) => {
            if let Some(setup) = &vm.setup {
                // From a picked face or edge, the toolpath holds it (#72).
                let pick = jobs
                    .snapshot
                    .as_deref()
                    .and_then(|s| crate::vm::pick::seed(s, t, &vm.selection));
                jobs.add_toolpath_with(setup, t, pick);
            }
        }
        Command::CalculateSelected => {
            jobs.calculate(CalcTargets::Toolpaths(vm.selected_toolpaths.clone()));
        }
        Command::Calculate => jobs.calculate(CalcTargets::All),
        Command::Simulate => {
            if let Some(s) = jobs.snapshot.clone()
                && let Some(id) = super::viewport::shown_setup(&s, &vm.selection)
            {
                jobs.simulate(&id);
                // Where the result shows (#214).
                state.stage = Stage::Simulate;
            }
        }
        Command::PlayPause | Command::StepBack | Command::StepForward => {
            let Some(s) = jobs.snapshot.clone() else {
                return;
            };
            let setup = super::viewport::shown_setup(&s, &state.selection);
            let Some(v) = setup.and_then(|id| s.sims.get(&id).cloned()) else {
                return;
            };
            let unit: Step = state.step;
            state.stage = Stage::Simulate;
            match c {
                Command::PlayPause => state.playback.toggle(v.duration),
                _ => state.playback.step(&v, unit, c == Command::StepForward),
            }
        }
        Command::Post => super::posting::start(jobs, state),
        Command::History => state.history_open = true,
        Command::Shortcuts => state.keys_window.open = true,
        Command::Cancel => jobs.cancel(),
        Command::ImportTools => super::tool_import::ask(jobs, state, dialogs),
        Command::AddToolLibrary => super::tool_libs::ask(jobs, dialogs),
        Command::RemoveToolLibrary => {
            if let Selection::ToolLibrary(i) = vm.selection {
                super::tool_libs::remove(jobs, state, i);
                state.selection = Selection::None;
            }
        }
        Command::ImportPost => super::post_import::ask(jobs, state, dialogs),
        Command::LibraryMachines => super::machines::edit_for(state, None),
        Command::LibraryTools => super::library_tools::open(state),
        Command::LibraryPosts => super::library_posts::open(state),
        Command::OpenDataFolder => {
            if let Some(dir) = &jobs.user_dir {
                state.data_folder.open(dir);
            }
        }
        Command::NewFromTemplate => super::templates::open_list(state, vm.setup.clone()),
        Command::SaveAsTemplate => super::templates::open_save(jobs, state, &vm.selection),
        Command::RollClockwise
        | Command::RollAnticlockwise
        | Command::MachineAxes
        | Command::ShowStock
        | Command::ShowToolpaths
        | Command::Timeline
        | Command::FlatView
        | Command::Grid
        | Command::Snap
        | Command::Draw(_) => {
            run_view(c, vm, state);
        }
        Command::PlaceArtwork => project::ask(jobs, dialogs, DialogKind::PlaceArtwork),
        Command::CentreArtwork => artwork_act(Act::Centre, vm, jobs, state),
        Command::TurnArtwork => artwork_act(Act::Turn, vm, jobs, state),
        Command::MirrorArtwork => artwork_act(Act::Mirror, vm, jobs, state),
        Command::SelectArtwork => {
            let all = vm.shown_artwork.iter().cloned().collect();
            state.selection = ArtworkSel::several(vm.setup.as_deref(), all).into();
        }
        Command::ToggleBody if !vm.artwork.is_empty() => {
            artwork_act(Act::Hide(vm.hides_artwork()), vm, jobs, state);
        }
        Command::ToggleBody
        | Command::IsolateBody
        | Command::ShowAllBodies
        | Command::Measure
        | Command::SectionView => run_display(c, vm, jobs, state),
        Command::Rename => {
            if let Some(s) = jobs.snapshot.clone() {
                browser::start_rename(&s, state, &vm.selection);
            }
        }
        Command::Delete if matches!(vm.selection, Selection::Artwork(_)) => {
            super::artwork::delete(jobs, state, &vm.selection);
        }
        Command::Delete if matches!(vm.selection, Selection::Half { .. }) => {
            super::inlay::delete(jobs, state, &vm.selection);
        }
        Command::Delete => {
            if let Some(e) = tree::delete_edit(&vm.selection) {
                jobs.edit(Edit::Model(e));
            }
        }
        Command::MoveUp | Command::MoveDown => {
            let s = jobs.snapshot.clone();
            if let Some(e) =
                s.and_then(|s| crate::change::step(&s, &vm.selection, c == Command::MoveUp))
            {
                jobs.edit(e);
            }
        }
        Command::Duplicate => match &vm.selection {
            Selection::Setup(id) => jobs.duplicate_setup(id),
            Selection::Toolpath(id) => jobs.duplicate_toolpath(id),
            Selection::Artwork(a) => {
                state.select_new = jobs.snapshot.as_ref().map(|s| taken_ids(s));
                jobs.edit(Edit::Change(Change::Duplicate {
                    sheet: a.sheet.clone(),
                    ids: vm.artwork.clone(),
                }));
            }
            Selection::Half { inlay, .. } => super::inlay::copy(jobs, state, inlay),
            _ => {}
        },
        Command::AddInlay => {
            if let Some(sheet) = &vm.setup {
                super::inlay::add(jobs, state, sheet);
            }
        }
        Command::ShowFit => {
            if let Selection::Half { inlay, .. } = &vm.selection {
                state.inlay.fit = Some(super::fit::FitWindow::new(inlay));
            }
        }
        Command::OtherHalf => {
            if let Selection::Half { inlay, half } = &vm.selection {
                let to = Selection::half(inlay, half.other());
                state.select(to.clone());
                state.reveal = Some((browser::Reveal::Row(to), browser::REVEAL_FRAMES));
            }
        }
        Command::ToggleEnabled => {
            let edit = vm
                .toolpath_on
                .and_then(|on| tree::enable_edit(&vm.selection, !on));
            if let Some(e) = edit {
                jobs.edit(Edit::Model(e));
            }
        }
        // The list is on the Tool tab.
        Command::AddTool | Command::OneTool => {
            let of = match &vm.selection {
                Selection::Half { inlay, .. } => Some(inlay.clone()),
                other => other.row_id(),
            };
            if let Some(id) = &of {
                let act = if c == Command::AddTool {
                    ToolAct::Add
                } else {
                    ToolAct::One
                };
                super::tools::act(jobs, state, id, act);
                state.inspector_tab = Group::ToolParams.index();
            }
        }
        Command::ConfirmPicks => {
            if let Selection::Setup(id) | Selection::Toolpath(id) = &vm.selection {
                jobs.edit(Edit::ConfirmPicks {
                    owner: id.clone(),
                    seen: vm.unproven.clone(),
                });
            }
        }
        Command::PickLower => {
            if let Selection::Toolpath(id) = &vm.selection {
                jobs.edit(crate::vm::pick::lower_edit(id, &vm.lower));
            }
        }
        Command::PickHeight => {
            let has = |r: &HeightRow| vm.enabled(Command::PickHeightOf(*r));
            let row = [state.last_height, HeightRow::Bottom];
            if let Some(row) = row.into_iter().find(has) {
                start_height_pick(row, vm, jobs, state);
            }
        }
        Command::PickHeightOf(row) => start_height_pick(row, vm, jobs, state),
        Command::UseHeightNumber(row) => {
            let number = vm.heights.as_ref().and_then(|h| h.number(row));
            if let (Selection::Toolpath(id), Some((z, top))) = (&vm.selection, number) {
                state
                    .entries
                    .remove(&format!("{id}/{}/offset", row.field()));
                jobs.edit(height_pick::number_only(id, row, z, top));
            }
        }
        Command::ShowHeight(row) => {
            if let Selection::Toolpath(id) = &vm.selection {
                let on = Some((id.clone(), row));
                state.display.height = if state.display.height == on { None } else { on };
            }
        }
        Command::ResetHeight(row) => {
            if let Selection::Toolpath(id) = &vm.selection {
                state
                    .entries
                    .remove(&format!("{id}/{}/offset", row.field()));
                jobs.edit(crate::vm::inspector::value_edit(id, row.field(), None));
            }
        }
        Command::EditMachine => {
            if let (Some(s), Some(_)) = (&jobs.snapshot, &vm.setup) {
                // The project's machine, which every Setup uses (#95).
                super::machines::edit_for(state, Some(&s.project.machine));
            }
        }
        Command::UpdateLinked => {
            if let Some(s) = jobs.snapshot.clone() {
                let sources = s.links.iter().map(|l| l.source.clone()).collect();
                jobs.update(sources, None);
            }
        }
        // Only the menu of its entries, which run the types.
        Command::NewSetupMenu | Command::AddToolpathMenu | Command::AddFixtureMenu => {}
        _ => {}
    }
}

/// Starts picking the height of `row` of the selected toolpath on the model.
/// It ends a pick that runs, and Measure.
fn start_height_pick(row: HeightRow, vm: &RibbonVm, jobs: &Jobs, state: &mut UiState) {
    let Selection::Toolpath(id) = &vm.selection else {
        return;
    };
    let Some((_, t)) = (jobs.snapshot.as_ref()).and_then(|s| s.project.toolpath(id)) else {
        return;
    };
    state.last_height = row;
    state.pick = Some(PickMode::for_height(t.kind(), id, row));
    state.display.measure = None;
    state.display.height = None;
    state.view2d.draw = None;
    state.selection = Selection::Toolpath(id.clone());
    // The tab with the row.
    let tab = fluut_model::Group::ALL
        .iter()
        .position(|g| g.key() == "heights");
    state.inspector_tab = tab.unwrap_or(state.inspector_tab);
}

/// Does `act` to the selected artwork.
fn artwork_act(act: Act, vm: &RibbonVm, jobs: &mut Jobs, state: &mut UiState) {
    let Some((s, sheet)) = jobs.snapshot.clone().zip(vm.setup.as_deref()) else {
        return;
    };
    let ids: Vec<&str> = vm.artwork.iter().map(String::as_str).collect();
    match edit::act(&s, sheet, &ids, act) {
        Ok(Some(e)) => jobs.edit(e),
        Ok(None) => {}
        Err(why) => state.entry_error = Some((String::new(), why)),
    }
}

/// The keys of every command (#112), even of disabled ones, so the keys
/// stay ours. A chord with more modifiers goes first: without them, a chord
/// also matches the key pressed with Shift or Alt.
fn shortcuts(
    ctx: &egui::Context,
    vm: &RibbonVm,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    let typing = ctx.egui_wants_keyboard_input();
    let mut keyed = Vec::new();
    for cmd in Command::all() {
        keyed.extend(state.keys.chords(cmd).into_iter().map(|k| (cmd, k)));
    }
    keyed.sort_by_key(|(_, k)| {
        std::cmp::Reverse(u8::from(k.command) + u8::from(k.alt) + u8::from(k.shift))
    });
    for (cmd, chord) in keyed {
        let Some(key) = egui::Key::from_name(&chord.key) else {
            continue;
        };
        // A text field keeps the keys it needs; a key without Ctrl also
        // waits while a name is typed or a pick is on. A new selection would
        // end the pick.
        let waits = !chord.command || cmd == Command::SelectArtwork;
        if (typing && chord.needed_by_text())
            || (waits && (state.renaming.is_some() || state.pick.is_some()))
        {
            continue;
        }
        let mut m = egui::Modifiers::NONE;
        if chord.command {
            m |= egui::Modifiers::COMMAND;
        }
        if chord.alt {
            m |= egui::Modifiers::ALT;
        }
        if chord.shift {
            m |= egui::Modifiers::SHIFT;
        }
        let pressed = egui::KeyboardShortcut::new(m, key);
        if !ctx.input_mut(|i| i.consume_shortcut(&pressed)) {
            continue;
        }
        // The Machines and Tools windows have their own undo while open.
        let undo = matches!(cmd, Command::Undo | Command::Redo);
        let redo = cmd == Command::Redo;
        if undo
            && (super::machines::undo_key(state, redo)
                || super::library_tools::undo_key(state, redo))
        {
            continue;
        }
        // Only the Simulate stage knows whether the playback can move.
        if matches!(
            cmd,
            Command::PlayPause | Command::StepBack | Command::StepForward
        ) {
            let simulate = vm_at(jobs, state, Stage::Simulate);
            run(cmd, &simulate, jobs, state, dialogs);
        } else {
            run(cmd, vm, jobs, state, dialogs);
        }
    }
}

/// The ribbon of `stage` for the selection, whatever stage shows.
fn vm_at(jobs: &Jobs, state: &UiState, stage: Stage) -> RibbonVm {
    RibbonVm::new(
        jobs,
        RibbonCx {
            stage,
            selection: &state.selection,
            playback: &state.playback,
            path_frame: state.path_frame,
            view2d: state.view2d,
            display: &state.display,
            strip: state.timeline.strip,
            show_stock: state.show_stock,
            keys: &state.keys,
        },
    )
}

pub fn show(ui: &mut egui::Ui, jobs: &mut Jobs, state: &mut UiState, dialogs: &mut Dialogs) {
    let vm = RibbonVm::new(
        jobs,
        RibbonCx {
            stage: state.stage,
            selection: &state.selection,
            playback: &state.playback,
            path_frame: state.path_frame,
            view2d: state.view2d,
            display: &state.display,
            strip: state.timeline.strip,
            show_stock: state.show_stock,
            keys: &state.keys,
        },
    );
    let p = Palette::get(state.dark);
    // The palette has the keys while it is open, and so has a question about
    // the project: a command run behind it could change what is being left.
    let asked = project::is_asked(jobs, state);
    if state.palette.is_none() && state.keys_window.recording.is_none() && !asked {
        shortcuts(ui.ctx(), &vm, jobs, state, dialogs);
    }
    stage_tabs(ui, state, p);
    ui.add_space(6.0);
    let mut clicked = Vec::new();
    // Undo, Redo and Cancel stay at the right end, in view; the other
    // groups scroll when the window is too narrow for them (#27).
    let pinned = |g: &&GroupVm| matches!(g.id, GroupId::Edit | GroupId::Job);
    let width_id = egui::Id::new("ribbon_pinned_width");
    let pinned_width = ui
        .data(|d| d.get_temp::<f32>(width_id))
        .unwrap_or(PINNED_WIDTH);
    // Top aligned: `horizontal` centres its children, and the pinned groups'
    // row, one button high at first, would start half-way down the scroll
    // area's and grow below the ribbon (#126).
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let room = (ui.available_width() - pinned_width - 6.0).max(120.0);
        egui::ScrollArea::horizontal()
            .id_salt("ribbon_groups")
            .max_width(room)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for g in vm.groups.iter().filter(|g| !pinned(g)) {
                        clicked.extend(group(ui, g, p));
                    }
                });
            });
        let right = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for g in vm.groups.iter().filter(pinned) {
                clicked.extend(group(ui, g, p));
            }
        });
        ui.data_mut(|d| d.insert_temp(width_id, right.response.rect.width()));
    });
    for a in clicked {
        run_action(&a, &vm, jobs, state, dialogs);
    }
}
