# D13b: Command reach audit (#27)

Status: audit as found, with the gaps marked "filled" once the change in §5 closed them. Follow-ups are marked FOLLOW-UP.

Users look for a function in different places: the ribbon, the right-click menu of the thing they want to change, or the inspector of the selected thing. The rule (AGENTS.md, issue #27) is:

- Every command that acts on a selected object is on that object's context menu, in the Browser and, where the object can be right-clicked there, in the viewport.
- Every command is in the ribbon.
- The inspector offers the commands that change the selected object, in one menu, **⋯** ("More commands") at the right end of the line with its name. It is the object's context menu (#227).
- All three call one shared command: the same label, enabled state, undo step and shortcut text.

This page lists every command and where it can be reached. `Y` means reachable; a dash means not offered; gap, filled (§5) marks a place the rule says should offer it.

## 1. The objects

| Object | How it is selected | Browser row | Viewport right-click | Inspector |
|---|---|---|---|---|
| Model | Not selectable | "Model" header, one label per body, linked-model panel | No: a click on a face selects the face | None (empty) |
| Body | Click its row in the Browser (#61) | A row under Model, with an eye that hides or shows it | A face's menu acts on its body | Body inspector: file, kind, faces, Setups; Hide, Isolate, Show all |
| Face pick | Click a face in the viewport | None | Click selects; right-click does not pick | Shows the Setup it belongs to |
| Edge pick | Edges are drawn, not selectable | None | Click on an edge selects the Setup | None |
| Setup | Click a Browser row; click empty space in the viewport | Row | Right-click on empty space opens the viewport menu | Setup editor |
| Toolpath | Click a Browser row; click its line in the viewport | Row | Line can be clicked; right-click opens the viewport menu | Toolpath editor |
| Tool | Tool combo in the toolpath inspector; tool libraries list | Row under "Tool libraries" | No | Tool combo |
| Post | Post combo in the Post stage of the ribbon | None | No | None |
| Machine | Machines window | None | No | Machine combo in the Setup editor |
| Fixture | Not selectable (#56): a row block of its Setup's inspector | - | - | The Fixtures group of the Setup |
| Viewport background | Right-click empty space | - | Menu | - |
| Built-in definition | Row in the Machines, Posts or Tools window (#226) | None | No | The pane of the window |

## 2. Commands, as audited

Columns: **Ribbon** is the stage that has the button; **Menu** is the Browser or viewport context menu; **Inspector** is the inspector of the selected object; **Keys** are the shortcut.

### 2.1 Project and model

| Command | Object | Ribbon | Menu | Inspector | Keys | Gaps |
|---|---|---|---|---|---|---|
| New project | Project | Model / File | - | - | Ctrl+N | none: acts on no selection |
| Open | Project | Model / File | - | - | Ctrl+O | none |
| Save | Project | Model / File | - | - | Ctrl+S | none |
| Save as | Project | Model / File | - | - | Ctrl+Shift+S | none |
| Import model | Model | Model / Import | - | - | Ctrl+I | gap, filled (§5) Model menu |
| Re-import model | Model | Model / Import | - | - | - | gap, filled (§5) Model menu |
| Update linked model | Model | - (status bar notice and the Model panel only) | - | - | - | gap, filled (§5) ribbon, Model menu |
| Confirm picks | Setup, toolpath | Model / Import | Setup, toolpath | while there are picks to confirm | - | none (#178) |
| Pick lower faces | toolpath | Toolpaths / Selected | toolpath | while a message of the toolpath names lower faces that are not picked | - | none (#238) |
| Pick height (each height row) | toolpath | Toolpaths / Selected | toolpath; inspector ⋯ of the row | rotary Setup, Setup, no model; not shown on a Sheet | H | none (#242) |
| Use the number only, Show on the model, Reset height | toolpath | in the list of Pick height | toolpath; inspector ⋯ of the row | not tied, no height known, default already | - | none (#242) |
| Undo, Redo | Project | Every stage / Edit | - | - | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | none |
| Units badge | Project | - (title bar) | - | - | - | not a selection command |

### 2.2 Setup

| Command | Object | Ribbon | Menu | Inspector | Keys | Gaps |
|---|---|---|---|---|---|---|
| New Setup (3-axis, rotary, indexed) | Project | Setup / New Setup | - | - | - | none: adds a Setup anywhere |
| New Setup based on this (kind) | Setup | Setup / New Setup | Browser | Y | - | none (#26) |
| Base on…, Detach from parent | Setup | Setup / Based on | Browser | Based on row; Detach not offered | - | gap, filled (§5) inspector Detach (the Based on row is a different control) |
| Stock, Work zero | Setup | Setup / Workpiece | - | The rows themselves | - | gap, filled (§5) Setup menu |
| Add fixture (chuck, tailstock, clamp, vise) | Setup | Setup / Workpiece | Browser, viewport | Y, and the group's Add list | - | none (#129) |
| Edit machine… | Setup | Library / Machines (opens at no Setup) | Browser | Machine combo only | - | gap, filled (§5) ribbon Setup stage and inspector |
| Rename | Setup | - | Browser | - | F2, double-click | gap, filled (§5) ribbon, inspector |
| Move up, Move down | Setup | - | Browser | - | drag | gap, filled (§5) ribbon, inspector |
| Delete | Setup | - | Browser | - | Del | gap, filled (§5) ribbon, inspector |
| Duplicate | Setup | Setup and Toolpaths / Selected | Browser | Y | - | none (#72) |
| Add toolpath (22 types) | Setup | Toolpaths / galleries | - | - | - | gap, filled (§5) Setup menu, viewport menu, inspector |
| Calculate selected | Setup | Toolpaths / Calculate | - | - | - | gap, filled (§5) menus, inspector |
| Simulate | Setup | Simulate | - | - | - | gap, filled (§5) menus, inspector |
| Pick on the model (several rows) | Setup | - | - | Pick, Done, Clear | Esc ends | field editing, not a command |
| Use inherited value | Setup | - | - | Row link | - | field editing, not a command |

### 2.3 Toolpath

| Command | Object | Ribbon | Menu | Inspector | Keys | Gaps |
|---|---|---|---|---|---|---|
| Rename | Toolpath | - | Browser | - | F2, double-click | gap, filled (§5) ribbon, inspector, viewport |
| Move up, Move down | Toolpath | - | Browser | - | drag | gap, filled (§5) ribbon, inspector, viewport |
| Duplicate | Toolpath | - | Browser | - | - | gap, filled (§5) ribbon, inspector, viewport |
| Disable, Enable | Toolpath | - | Browser | - | - | gap, filled (§5) ribbon, inspector, viewport |
| Delete | Toolpath | - | Browser | - | Del | gap, filled (§5) ribbon, inspector, viewport |
| Calculate selected | Toolpath | Toolpaths / Calculate | - | - | - | gap, filled (§5) menus, inspector |
| Simulate | Toolpath | Simulate | - | - | - | gap, filled (§5) menus, inspector |
| Calculate all | Project | Toolpaths / Calculate | - | - | - | acts on no selection |
| Post | Project | Post | - | - | - | acts on no selection |
| Cancel | Job | Every stage / Job; status bar | - | - | - | none |
| Pick again (broken pick) | Toolpath | - | - | Banner | - | field editing; for a height it runs Pick height |
| Pick, Clear, Remove, Add loop, Reset | Toolpath | - | - | Fields | - | field editing, not a command |

### 2.4 Face and edge picks

| Command | Object | Ribbon | Menu | Inspector | Keys | Gaps |
|---|---|---|---|---|---|---|
| Add toolpath from the picked face | Face | - | - | - | - | **FOLLOW-UP**: a new feature (seed a toolpath's selection from a face); not wiring |
| Commands of its Setup (Add toolpath, Calculate, Simulate, Stock, Work zero) | Face | Y | - | Setup editor | - | gap, filled (§5) viewport menu: right-click does not pick, and offers only Roll |
| Edge pick | Edge | - | - | - | - | **FOLLOW-UP**: edges cannot be selected on their own |

### 2.5 Simulation

| Command | Object | Ribbon | Menu | Inspector | Keys | Gaps |
|---|---|---|---|---|---|---|
| Play or pause, Step back, Step forward | Setup's simulation | Simulate / Playback | - | Simulation tab buttons | - | acts on the shown simulation, not on a selection; no gap |
| Step unit, stock colour, Show stock, scrubber, clips, findings | Simulation | - | - | Simulation tab | - | view settings of the tab |

### 2.6 Library, tools, posts, machines

| Command | Object | Ribbon | Menu | Inspector | Keys | Gaps |
|---|---|---|---|---|---|---|
| Import tools | Tool library | Library | - | - | - | none |
| Add tool library | Tool library | Library | Button in the list | - | - | none |
| Remove tool library | Tool library | - | - | - | - | gap, filled (§5) a button on the row only; **FOLLOW-UP**: tool libraries are not selectable, so no menu |
| Library: Tools, Posts | Library | Library, greyed out | - | - | - | not built yet |
| Library: Machines | Machine | Library | Setup menu: Edit machine… | - | - | see Setup |
| Import post | Post | Library | - | - | - | none |
| Post choice | Post | Post (combo) | - | - | - | **FOLLOW-UP**: posts are not selectable objects |
| Machines window: Make a copy, New from, Save, Undo, Redo, Close, Add axis, Remove axis | Machine | - | - | - | Ctrl+Z, Ctrl+Y in the window | a window of its own with its own form |

### 2.7 View

| Command | Object | Ribbon | Menu | Inspector | Keys | Gaps |
|---|---|---|---|---|---|---|
| Roll clockwise, anticlockwise | Viewport | Not in the ribbon: glyphs under the view cube, always drawn (view navigation, exempt) | Viewport | - | - | none |
| View cube: faces, edges, corners, Home | Viewport | - | - | - | double-click fits | view navigation, not commands |
| Orbit, pan, zoom, fit | Viewport | - | - | - | mouse | view navigation |

### 2.8 Window and dialogs

| Item | Where | Notes |
|---|---|---|
| Guide, Settings, About, Theme | Title bar | window level, no object |
| Units prompt (new project) | Dialog | answers a New project |
| Save, Don't save, Cancel | Dialog | keys S, D, C, Esc |
| Update offer (linked file) | Dialog | Update, New project, Cancel |
| Update report | Window | Show, Close |
| Import tools, Import posts | Windows | Use, Close |
| Update the app | Settings, status bar | window level |
| File dialogs | Native | Open, Save as, Import, Post output, Add tool library, Import post |

## 3. Main gaps

1. The Browser's Rename, Move, Duplicate, Enable or Disable and Delete exist only in the Browser menu (and F2, Del). They are not in the ribbon or the inspector.
2. The ribbon's Add toolpath, Calculate selected, Simulate, Stock and Work zero are not on the Setup or toolpath menus.
3. The viewport menu has only the two roll commands. Right-click does not select what is under the pointer, so it cannot offer commands for a face or toolpath.
4. The inspector has no command buttons at all, apart from New Setup based on this.
5. The model has no menu, and Update linked model is not in the ribbon.
6. Several commands do not tell the user why they are greyed out.

## 4. Follow-ups that are features, not wiring

- Add a toolpath from a picked face, and selecting edges on their own.
- Tool libraries, tools and posts as selectable objects with their own menus and inspectors.
- Fixtures: not selectable objects yet (#56).
- A Library stage that lists Tools and Posts (greyed out in the ribbon today).

## 5. What changed

- **One command list.** `Command` gained `Rename`, `MoveUp`, `MoveDown`, `Duplicate`, `ToggleEnabled` (its label turns into Enable), `Delete`, `EditMachine`, `UpdateLinked` and `AddToolpathMenu`. `Command::targets()` says which objects (`Target`: model, Setup, toolpath, face, background) it acts on.
- **Ribbon.** A **Selected** group (Setup and Toolpaths stages), **Edit machine…** (Setup stage) and **Update linked model** (Model stage). F2 and Del are now keys of the commands (`Command::plain_key`), so their tooltips show them.
- **Context menus.** `RibbonVm::context_menu(target, viewport)` builds the groups for the Browser (Setup, toolpath, Model and bodies) and the viewport (face, toolpath, background). Both call `ui::ribbon::context_menu`, which runs the entries through `ribbon::run_action`, the ribbon's own code. Right-click selects the row; in the viewport it picks the face or toolpath under the pointer. Add toolpath is a submenu of galleries.
- **Inspector.** **⋯** at the right end of the line with the name of every object opens the menu of `RibbonVm::context_menu(Target::of(selection), false)`, the same list, groups, shortcuts and greyed commands as the Browser's context menu (#227; before that, a row of buttons with a list of its own). **Confirm picks** stays a button under the messages while there is something to confirm, **Pick lower faces** (`Command::PickLower`, #238) in the same place while a message names faces that it can pick, and **Add tool** under the picker of the tool on the **Tool** tab. Opened with a key, the menu takes the keyboard.
- **Greyed out.** `RibbonVm::why_not` gives the reason, which ends the tooltip of the ribbon button, the menu entry and the inspector button.
- **View navigation is exempt from the ribbon.** The roll glyphs under the view cube (always drawn), the cube and Home are navigation, not ribbon commands. Roll stays on the viewport menu and runs through `ribbon::run_view`. The test that every selection command is on its menu skips them when checking the ribbon.
- **Edit machine… in the inspector (#80).** The machine's tool change style is a field of the Machines window. The Setup inspector shows the style of its machine (an info row, **Tool change**) and has **Edit machine…** in its menu, so the setting is reached from the ribbon (Library: Machines, Setup stage: Edit machine…), the Setup's context menu and the inspector, all through `Command::EditMachine`.
- **Duplicate Setup (#72).** `Command::Duplicate` (`selection.duplicate`) acts on a Setup as well as a toolpath. `Session::duplicate_setup` adds a copy with new ids after the original, with the same `based_on`; Setups based on the original stay with it.
- **Model tools (#61).** Bodies are selectable (`Selection::Body`, `Target::Body`): a Browser row with an eye, a context menu and an inspector. `Command::ToggleBody` (Hide body, or Show body for a hidden one), `IsolateBody` and `ShowAllBodies` act on the selected body or the body of the selected face; they are in the **Visibility** group of the Model, Toolpaths and Simulate stages, on the body's and the face's menus (Show all also on the Model's and the viewport background's), in the body's inspector, and the eye runs `ToggleBody` too. `Measure` and `SectionView` are view toggles in the **Inspect** group and on the viewport's menu of every object, like Machine axes; they act on no object, so no inspector offers them. All five change `UiState::display` (D13 `DisplayOptions`) only: no edit, no undo step. The same three commands act on a selected toolpath or half of an inlay (#247), on its menus and by the eye of its row, and `ShowToolpaths` switches every drawn path, in the Simulate stage's **Show** group, on the viewport's menu and in the palette.
- **Tests.** `every_command_acting_on_a_selection_is_on_its_context_menu` (vm) checks every command against the menu of every target, that every menu entry is in the ribbon. `ui::tests::inspector_menu` compares the inspector's menu with the context menu for each kind of object.

Left as follow-ups (features, not wiring): add a toolpath from a picked face; selectable edges; tools, posts and tool libraries as selectable objects; the model as a selectable object with an inspector; fixtures (no such object); Move up and down and Detach in the inspector.

## 6. Follow-ups closed (#72)

- **Add from a pick.** `vm::pick::seed` names the field of the new toolpath that takes the selected face or edge, by what the type machines (floors, walls, holes, curves or any face); `Session::add_toolpath_with` puts it there in the same undo step.
- **Edges.** `Selection::Edge` and `Target::Edge`: a click or right-click on an edge selects it. It has the commands of a face.
- **Model.** `Selection::Model`: the Browser's Model row selects it, and it has an inspector.
- **Tool libraries.** `Selection::ToolLibrary` and `Target::ToolLibrary`, with `Command::RemoveToolLibrary`. Tools and posts are selected in their own windows, whose rows now have menus with the buttons of their panes.
- **Move up, Move down, Detach** are in the inspector: they change the object.
- **Add fixture (#129).** `Command::AddFixtureMenu` is a menu of the `Command::AddFixture(kind)` the
  Setup can have (a 3-axis Setup has clamps and vises only), in the Setup stage's Workpiece group, on
  the menus of the Setup, a face, an edge and the background, and in the Setup's inspector; the
  palette and the keyboard shortcuts list the kinds. It is the same edit as the **Add** list of the
  Fixtures group, `fixtures.add` through `Change::Setup`, and shows that group. Workpiece is a column
  of small buttons now, so that the stage is no wider.
- **Tools of a pocket (#144).** `Command::AddTool` (**Add tool**) and `Command::OneTool` (**Use one tool**)
  act on a selected toolpath of a type that can have a list of tools. They are in the Toolpaths stage's
  **Selected** group, on the menu of the toolpath and of its rows for the tools, in the inspector and in
  the palette, all through `Change::Tools`. For other types they are greyed out with the reason. Move,
  remove, choose and the four values of a tool are fields of the list in the inspector, not commands.
- **Inlays (#147).** `Selection::Half` and `Target::Inlay`: a half of an inlay is a row of its Sheet, with
  the commands of a toolpath that it can have. `Command::AddInlay` (**V inlay**) acts on artwork: beside
  Engrave in the Toolpaths stage, on the menus of the artwork and in the Add toolpath menu of a Sheet, in
  the inspector's menu of the artwork and in the palette. `Command::OtherHalf` (**Other half**) and
  `Command::ShowFit` (**Show fit**) act on a half: the **Selected** group of the Toolpaths stage and the
  Simulate stage, the menu of the row and of the plug's outline, and the inspector's menu. They are also buttons under the
  name in the inspector (D19 §5.2). All are greyed
  out with a reason when nothing fits. The palette lists each half as an object. What the question before
  a deletion offers (both halves, or only take one off its Sheet) are answers, not commands; the Sheet of
  a half is a field of the inspector.
- **Open application data (#228).** `Command::OpenDataFolder` (**Open application data**) acts on no object: the Library stage, the palette and the Settings window, beside the folder's path.
- **Still open:** fixtures as objects (select, drag, a menu of their own), which waits for #56.

## Definitions that FluutCAM ships (#226)

The Machines, Posts and Tools windows are dialogs, not in the Browser, so their commands are in the pane of the selected definition and on the menu of its row, from one list (`vm::built_in::commands`). The ribbon has no button for them, since they act on a row of a window.

| Command | Pane | Row menu | Difference view |
|---|---|---|---|
| Show differences | Y | Y | - |
| Take the new original (newer original only) | Y | Y | Y |
| Keep mine (newer original only) | Y | Y | Y |
| Reset to original | Y | Y | Y |
| Show in folder (every definition that is a file) | Y | Y | Y |

