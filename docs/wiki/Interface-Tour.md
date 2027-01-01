# Interface tour

This page names every part of the FluutCAM window, so the other pages can say "the Browser" or "the status bar" and you know where to look.

![The FluutCAM window with a project open](images/reference-project.png)

## From top to bottom

**Title bar.** The FluutCAM name, then the name of the open project. A `*` after the name means the project has changes you have not saved. On the right:

- a grey **mm** or **inch** badge: the unit the project shows. Click it to switch the project between mm and inch. It changes what the window shows and what you type, and it is one undo step. Inside the project file every length is in millimetres.
- **Light theme** or **Dark theme**: switches between the two.
- **Settings**: see [Settings and updates](Settings-and-Updates).
- **Commands**: opens the [command palette](Keyboard-Shortcuts#command-palette), a searchable list of every command, which also goes to a Setup, toolpath or tool by name. **Ctrl+K** does the same.
- **Getting started**: opens or closes the [Getting started card](Getting-Started), a checklist for a first job. It shows at the first start.
- **About FluutCAM**: the version and licence, and links to FluutCAM on GitHub, to our Discord and to the page where you can support the project. A link opens in your browser; hover it to see the address.

**Ribbon.** The tabs under the title bar choose a stage of the work, from left to right: Model, Setup, Draw, Toolpaths, Simulate, Post and Library. Each stage shows groups of commands. Hover a button to see its name and its shortcut. A button that does not apply now is greyed out; for example Save is greyed out until a project is open.

![The Model stage of the ribbon with no project open](images/ribbon-model.png)

- **Model**: **New project**, **Open**, **Save**, **Save as**, **Import model**, **Place artwork**, **Re-import**, **Update linked model** and **Confirm picks** (after a [changed model file](Import-a-Model#when-a-model-file-has-changed)). Open, Save as and Import open your system's file dialog. The **Visibility** group has **Hide body** (or **Show body**), **Isolate** and **Show all**; with a toolpath selected they are for the [toolpath](Calculate-and-Simulate#hide-the-toolpaths), and the group is on the Toolpaths and Simulate stages too; the **Inspect** group has **Measure** and **Section view**. See [Inspect the model](Inspect-the-Model).
- **Setup**: **New 3-axis Setup**, **New Sheet**, **New Rotary Setup**, **New Indexed Setup** and **New Setup based on selected**, whose menu offers the kinds the selected Setup allows. The **Based on** group has **Base on…**, a menu of the earlier Setups the selected Setup can be based on, and **Detach from parent**. Then **Stock** and **Work zero**: they select the Setup and mark the matching row of the inspector, where you edit it. **Add fixture** adds a clamp or a vise, and to a rotary or indexed Setup also a chuck or a tailstock. The **Selected** group (**Rename**, **Duplicate**, **Disable** or **Enable**, **Move up**, **Move down**, **Delete**) acts on the selected Setup or toolpath; it is also on the Toolpaths stage. See [Add a Setup](Add-a-Setup).
- **Draw**: for the artwork on a [Sheet](Setups-Stock-and-Zero#a-sheet). **Place artwork** brings in a drawing. **Centre on sheet**, **Turn 90°** and **Mirror** change the place of the selected artwork, and **Select all artwork** selects it. The **View** group has **2D view**, which shows the Sheet flat from above or in 3D, and the **Grid** and **Snap** of [that view](2D-View). See [Place artwork on a Sheet](Place-Artwork).
- **Templates** (on the Setup and Toolpaths stages): **New from template** opens the list of templates, and **Save as template** saves the selected Setup or toolpath as one. See [Templates](Templates).
- **Toolpaths**: galleries of toolpath types (2D, Holes, 3D, Rotary, Utility) that suit the selected Setup's kind, then **Calculate selected** and **Calculate all**. For a rotary Setup the **Show** group has **Machine axes**, which draws its toolpaths as the machine moves instead of wrapped round the part ([Calculate and simulate](Calculate-and-Simulate#rotary-toolpaths)); the button looks pressed while it is on.
- **Simulate**: **Simulate** and the playback buttons (play or pause, step back, step forward). The **Show** group has **Show stock**, which shows the simulated stock or the model's own faces ([Calculate and simulate](Calculate-and-Simulate#simulate)), **Show toolpaths**, which hides or shows [every drawn path](Calculate-and-Simulate#hide-the-toolpaths), **Timeline**, which opens the [timeline](#timeline) or folds it to one line, and for a rotary Setup **Machine axes**.
- **Post**: **Post** and the list of posts, which starts at the machine's ([Which post is used](Post-G-code#which-post-is-used)).
- **Library**: **Import tools…** turns a Fusion tool library into a FluutCAM one ([Import tools](Import-Tools)). **Add tool library…** lets the open project use a tool library file from any folder ([Tools](Tools)). **Import post…** turns a Vectric post processor (`.pp`) into a FluutCAM post, which you can then choose in the Post stage ([Import posts](Import-Posts)). **Machines** opens the Machines window, and **Edit machine…** opens it at the selected Setup's machine; there you make and change the machines of the project ([Machines and posts](Machines-and-Posts)). **Tools** opens the Tools window, which lists the tool libraries and edits their tools ([Tools](Tools#the-tools-window)). **Posts** opens the Posts window, which lists the posts, copies, renames and deletes them and opens them in your text editor ([Machines and posts](Machines-and-Posts#the-posts-window)). **Open application data** opens [the folder with your settings, logs and your own definitions](Machines-and-Posts#the-user-folder-definitions-shared-by-all-projects) in your file manager.
- **Job**: **Cancel**, available while a job runs.

The **Edit** group (**Undo**, **Redo**, **History**) and **Job** stay at the right end on every stage. In a narrow window the other groups scroll sideways (Shift and the mouse wheel over the ribbon).

**Panels.** Below the ribbon the window has these panels. Drag the lines between them to resize.

| Panel | What it shows |
|---|---|
| **Browser** (left) | A tree of the project: each Setup with its toolpaths (each with an eye that shows or hides its path), then the **Model** with its bodies (each with an eye that shows or hides it), then the **Tool libraries** the project refers to (with **Remove** and **Add library…**). Click a Setup or a toolpath to select it. You can rename, reorder, disable, duplicate and delete rows (below). |
| **Viewport** (middle) | The 3-D view of the selected Setup: the model, the stock outline, the work zero and the calculated toolpaths. A Sheet can also show [flat from above](2D-View). |
| **Inspector** (right) | The details of the selection, and where you change toolpath settings. |
| **Messages** (below the viewport) | Warnings and errors from calculating, per toolpath. |
| **Simulation** (a tab beside Messages) | Playback of the cut. |

**Timeline.** The strip under the panels shows the whole program in machining order, with its time and length. See [Timeline](#timeline).

**Status bar.** The bottom line. It says what the program last did ("Calculated 3 toolpaths"), shows a progress bar and a **Cancel** button while a job runs, and turns red when a job fails. If you have asked for update checks, it also says when a newer version exists.

## Browser

The Browser lists each Setup, with its kind (for example `three_axis`) beside it, and under it the toolpaths in machining order. Each toolpath has an eye, which [hides or shows its path](Calculate-and-Simulate#hide-the-toolpaths), and a status icon. The shapes differ as well as the colours, so you can tell them apart without colour:

| Icon | Meaning |
|---|---|
| Hollow grey circle | Not calculated yet |
| Ring that fills | Calculating |
| Green filled circle | Calculated |
| Amber ring with a dot | Inputs changed since it was calculated: calculate again. The viewport shows its old passes faded |
| Amber triangle outline | Calculated, with warnings |
| Red filled triangle | Cannot be calculated: see Messages |
| Grey circle with a slash | Disabled |

Hover over a toolpath to see its type, tool and status.

**A toolpath with several tools** has a row for each tool under it, with the state and the time of that tool. Click one to see its path alone. The rows cannot be changed: their menu is that of the toolpath. See [A pocket with several tools](Add-a-Toolpath#a-pocket-with-several-tools).

**Artwork.** A Sheet has two lists: **Artwork** and **Toolpaths**. A row of artwork has an eye, a square in the colour of the drawing, its name, and the word "mirrored" when it is. Layers or groups of the file are under it. A line through the eye with "still cut" means that the artwork is hidden and a toolpath cuts it. Artwork that is on no Sheet is under **Model**. Hold **Shift** to select more than one. See [Place artwork on a Sheet](Place-Artwork).

**Rename.** Select a row and press **F2**, or double-click the row, or choose **Rename** from its context menu. Type the new name and press Enter. Esc cancels. Leaving the box also saves the name. An empty name is refused.

**Delete.** Select a row and press **Del**, or choose **Delete** from the context menu. Deleting a Setup deletes its toolpaths. If the model refuses, the status bar says why. Undo brings it back.

**Reorder.** Drag a row onto another row. A toolpath dropped on a toolpath takes its place. A toolpath dropped on a Setup goes to the end of that Setup, so this also moves it to another Setup. A Setup dropped on a Setup takes its place. Or right-click a row and choose **Move up** or **Move down**. Toolpaths run in the order listed, and a Setup cannot move above the Setup it is based on. If a move is not allowed, the status bar says "Not changed" and why.

**Disable and enable.** Right-click a toolpath and choose **Disable**. A disabled toolpath shows the grey slashed circle and the calculation skips it. The same menu item says **Enable** to turn it on again.

**Duplicate.** Right-click a toolpath or a Setup and choose **Duplicate**. The copy is named "<name> copy", goes right after the original and is selected. A Setup is copied with its settings and toolpaths: see [Add a Setup](Add-a-Setup#duplicate-a-setup).

**Picking a face or an edge.** Click a face or an edge in the viewport to select it. A toolpath you add while it is selected holds it already, if the type can use it ([Picking on the model](Add-a-Toolpath#picking-on-the-model)); if not (Drill from a flat face, for example) it is added without it. Click **Model** in the Browser to select the model: the inspector lists its files.

**Context menus.** Right-click a row to select it and open its menu; the menu lists the same commands as the ribbon, with the same names and keys. A command that does not apply now is greyed out, and its tooltip says why.

| Right-click | Commands |
|---|---|
| A Setup | **Add toolpath** (by gallery), **Calculate selected**, **Simulate**; **Stock**, **Work zero**, **Add fixture**, **Edit machine…**, **Post processor**; **New from template**, **Save as template**; **New Setup based on selected**, **Base on…**, **Detach from parent**; **Rename**, **Duplicate**, **Move up**, **Move down**; **Confirm picks**; **Delete** |
| A toolpath | **Calculate selected**, **Simulate**; **New from template**, **Save as template**; **Rename**, **Duplicate**, **Disable** or **Enable**, **Move up**, **Move down**; **Hide toolpath** (or **Show toolpath**), **Isolate**, **Show all**; **Confirm picks**, **Pick lower faces**; **Delete** |
| The Model | **Import model**, **Re-import**, **Update linked model**; **New Setup** (the four kinds); **Show all** |
| A face or an edge picked in the viewport | **Add toolpath** (by gallery), **Calculate selected**, **Simulate**; **Stock**, **Work zero**, **Add fixture**; **New from template**; **Hide body**, **Isolate**, **Show all** |
| A tool library | **Remove tool library**; **Add tool library…**, **Tools** |
| Artwork | **Add toolpath** (by gallery), **Calculate selected** (the toolpaths of the Sheet that cut it), **Simulate**; **Centre on sheet**, **Turn 90°**, **Mirror**; **Hide** or **Show**, **Rename**, **Move up**, **Move down**; **Re-import**; **Delete** |
| A body | **Hide body** (or **Show body**), **Isolate**, **Show all**; **Import model**, **Re-import**, **Update linked model** |

See [Add a Setup](Add-a-Setup#change-what-a-setup-is-based-on). In the inspector the same menu opens from **⋯** (**More commands**), at the right end of the line with the name of the object: a Setup, a toolpath, artwork, a picked face or edge, a body, the model or a tool library. It has the same commands, groups and keys as the menu in the Browser, and works with the keyboard: **Tab** to the button, **Enter**, the arrow keys, **Enter**. Three commands also stay in sight: **Confirm picks**, under the messages while there are picks to confirm, **Pick lower faces**, in the same place while a message of a toolpath names lower faces beside its floors ([2D pocket](Toolpath-pocket-2d)), and **Add tool**, under the list of tools on a toolpath's **Tool** tab. The last rows of a Setup's inspector show how its machine changes tools (**Tool change**); the Machines window sets that, the touch plate and **Park at program end**.

![The menu of the inspector](images/inspector-menu.png)

 Each command is one undo step. Commands that start a job (Duplicate, Calculate, Simulate) wait while a job runs; renaming, moving, disabling and deleting do not.

The **Model** lists the bodies of the imported files. A project with no Setup shows its model in the viewport, so you can see an import straight away. Click a body's name to select it: it lights up in the viewport, and the inspector shows its file, kind, id, number of faces and the Setups that use it, with **Hide body**, **Isolate** and **Show all**. Click the eye in front of a body to hide it in the viewport or show it again. A hidden body is still machined; see [Inspect the model](Inspect-the-Model). **Tool libraries** below it lists the tool library files the project refers to ([Tools](Tools)); a library that could not be loaded has a warning mark and says why.

## Viewport

| Action | Result |
|---|---|
| Drag | Orbit around the model. Drag sideways to turn it about the vertical, and up or down to turn it over the top and on round, so you can see its back; the model is then upside down, and sideways drags still follow the pointer |
| Right or middle drag | Pan |
| Mouse wheel | Zoom |
| Click | Pick the face or the toolpath under the pointer, and select it. In pick mode, add or remove the face or curve under the pointer |
| Double-click | Zoom to fit |
| On a Sheet: click, double-click, **Shift** and click | Select an artwork, one curve of it, or more ([Select it](Place-Artwork#select-it)) |
| On a Sheet in the [2D view](2D-View): drag | Move artwork, or select with a box. A drag with **Shift** and the middle button turns the view, and goes to 3D |
| Right-click | Pick the face or toolpath under the pointer and open its menu; on empty space, the menu of the viewport: **Add toolpath**, **Calculate all**, **Simulate**, **Post**, **Post processor**, **Stock**, **Work zero**, **Add fixture**, **Show all**, the two roll commands, **Show stock**, **Show toolpaths**, **Measure** and **Section view**. A face's menu also has **Hide body**, **Isolate** and **Show all** for its body |
| View cube (top-right corner) | Turn the view to look from a face, an edge or a corner; Home view; roll the view (see below) |

The small coloured arrows at one corner of the stock are the **work zero**: the red arrow is X, green is Y and blue is Z. The end of each arrow has its name, X, Y or Z, in the arrow's colour. The names stay the same size when you zoom. On a [Sheet](Setups-Stock-and-Zero#a-sheet) **Z0 top** or **Z0 table** beside it says where Z is zero. Toolpaths are drawn over the model. The selected toolpath is bright orange, and its name shows in the top-left corner of the viewport. A rotary Setup's toolpaths wrap round the model where they cut; the **Machine axes** check box on the viewport's context menu (right-click without dragging) draws them as the machine moves instead. The same command is in the ribbon's **Show** group, among the toolpath's inspector buttons and on its context menu in the Browser. It is offered only for a rotary Setup.

**View cube.** The cube in the top-right corner of the viewport shows the direction you look from. It turns when the view turns. Its faces are **Top**, **Bottom**, **Front**, **Back**, **Left** and **Right**. They are the sides of the work frame of the Setup that the viewport shows:

- **Top** is the +Z side. **Bottom** is the -Z side.
- **Front** is the -Y side: from the front you look toward +Y. **Back** is the +Y side.
- **Right** is the +X side. **Left** is the -X side.

The work zero arrows agree with the cube: from the front, the red X arrow points right and the blue Z arrow points up.

| Action on the cube | Result |
|---|---|
| Click the middle of a face | Look straight at that face |
| Click an edge (the band along the border of a face) | Look from between the two faces, at 45 degrees to each |
| Click a corner (the small square at the corner of a face) | Look from between the three faces (an isometric view) |
| Drag | Orbit, the same as a drag in the viewport, including over the top |
| Click the house button at the left of the cube | **Home view**: look from the front, right and top, and zoom to fit. This is the same as a double-click in the viewport |

The face, edge or corner under the pointer is orange, and its name shows in a tooltip. The view turns to the new direction in a short movement. The target point and the zoom stay the same; only Home changes them. From **Top**, the Front side is at the bottom of the screen. From **Bottom**, it is at the top. When you look straight at a face, you cannot see the faces beside it, but you can still click the bands along its border to look from an edge or a corner.

A click on the cube does not pick or select anything in the model, also in pick mode.

**Roll.** Two curved arrows are always under the cube: one turns anticlockwise, the other clockwise. Each turns the view by 90 degrees about the line of sight, with the same short movement as a click on the cube. The model stays where it is on the screen and only turns round. The viewport's context menu (right-click without dragging) has **Roll clockwise** and **Roll anticlockwise**, which do the same. The view cube, its roll arrows and the Home button are view controls, so they are not in the ribbon. The [2D view](2D-View) of a Sheet does not roll. Two quick clicks add up to a half turn.

The roll stays while you orbit, pan and zoom: after a roll, a drag to the right still moves the near side of the model to the right on the screen. The cube, the work zero arrows and picking all follow the roll. A click on a face, an edge or a corner of the cube **keeps the roll**: the view looks at that face squarely, with the roll you had. **Home view**, and a double-click in the viewport, clear the roll.

**Measure and Section view.** **Measure** measures distances, angles and radii between points, edges and faces you click; **Section view** cuts the model with a plane you can move. Both open a small panel at the top left of the viewport. Hidden bodies are not drawn and cannot be clicked. See [Inspect the model](Inspect-the-Model).

**Pick mode.** When you click **Pick** in a toolpath's Geometry tab, a banner at the top of the viewport says what you are picking ("Picking Drive faces: click to add or remove, Esc or Done to finish"). The face or curve under the pointer lights up, and the picked ones are tinted. Esc or **Done** leaves. See [Add a toolpath](Add-a-Toolpath).

**Body pick mode.** The **Pick** buttons in a Setup's inspector (Bodies, body stock, and the orientation) work the same way. For **Bodies** and body stock the viewport shows every body of the model, and a click on any face or curve toggles its whole body. The chosen bodies are tinted. The pointer lights up only the face or curve under it, not the whole body. For an orientation, a click on a flat face, a round face or an edge fills the value and ends the pick.

**Pick a direction on the arrows.** While you pick an orientation direction, the arrows at the work zero show the axes of the model, in both directions: a solid arrow for +X, +Y and +Z, and a dashed arrow for -X, -Y and -Z. Each has its name at its end. Click an arrow, or its name, to choose that direction. This is the same as choosing it in the list. The arrow under the pointer becomes thicker and shows the full name, for example "+Y of the model".

![Picking a direction on the arrows](images/pick-direction.png)

**Handles.** When a Setup is selected, the viewport draws drag handles on it: a ring for the work zero, orange squares for the margins or size of block stock and the radius and length of cylinder stock, and for an indexed Setup a ring round the rotary axis with a pointer for the index angle. Drag one and let go to change the Setup in one undo step. Handles hide in pick mode. See [Add a Setup](Add-a-Setup). Artwork on a Sheet has handles in the [2D view](2D-View#move-turn-and-size).

If the computer has no usable graphics device, the viewport says so and stays off. Everything else still works.

## Inspector

Select a **Setup** and the inspector shows **Based on** (the Setup it takes its values from, or None), its name, kind, material, machine, work offset, stock, work zero and clearance, then its toolpath count. You can edit all of these. Each group starts with a heading and a line across the panel. The **Bodies** and **Orientation** groups have **Pick** buttons for choosing on the model. A **Pick** button is on the same line as its list, to the right. A list that is too long for its box ends in "…"; hold the pointer on it to see all of it. In a Setup based on another, a list's first entry is "From Setup 1 (…)", the parent's value, and is shown muted while the value is inherited; an inherited number is muted with "from Setup 1" under it. A [Sheet](Add-a-Setup#add-a-sheet) has a group with its size in place of the stock, and a small picture for its work zero. See [Add a Setup](Add-a-Setup) and [Setups, stock and work zero](Setups-Stock-and-Zero).

**Help beside each setting.** Every setting in the inspector, and in the Settings window, has a small (i) after its name. Hold the pointer on it to read one or two sentences on what the setting does, with the unit it is in. Click it to keep the text open, for a touch screen or a longer text; the next click anywhere, or Esc, closes it. The texts of the toolpath settings are the same as on the [toolpath type pages](Toolpath-Types).

![The help of a setting, held open](images/help-mark.png)

![The inspector for a toolpath](images/calculated.png)

Select a **toolpath** and the inspector shows its name, its type, its Setup and its tool, then five tabs. A toolpath of a rotary Setup also has the **Machine axes** check box in the menu **⋯** at the right of its name (see the viewport, above).

| Tab | What is on it |
|---|---|
| **Tool** | Spindle speed, feeds and coolant |
| **Geometry** | Which faces or curves the toolpath works on |
| **Heights** | The clearance, retract, feed, top and bottom heights |
| **Passes** | How the tool covers the area: stepover, step-down, direction and so on |
| **Linking** | How the tool moves between passes: lead-ins, ramps, retracts |

Each setting shows its value. A setting you have not changed shows its default in small grey text underneath ("Default: 0.6 mm"). A setting you have changed has a **Reset to default** link.

To change a number, click its box and type. You can type an expression, such as `6/2`, `1/4in` or `tool.diameter*0.4`. Press Enter, or click elsewhere, to apply it. If the text is not a value, a red message says so and nothing changes. A choice (such as climb or conventional) is a row of buttons or a list. A yes-or-no setting is a check box.

The **Tool** tab starts with a **Tool** list. Heights are a list and an offset. Faces and curves have a **Pick** button, a count, **Clear**, and a list of the picked items, each with **Remove**. See [Add a toolpath](Add-a-Toolpath).

If a setting has a problem, the message appears right under it, in amber for a warning and red for an error.

## Messages and the Simulation tab

**Messages** lists the diagnostics of every toolpath in the project, and any warnings from opening the project: the kind (Warning or Error), the toolpath, and the text. Hover over a message to see its code. A message that is a link is about places on the part: click it to select the toolpath and go to the first place, and again for the next one. [Diagnostics](Diagnostics) explains each one.

![The Simulation tab](images/simulated.png)

**Simulation** is empty until you simulate a Setup. See [Calculate and simulate](Calculate-and-Simulate).

## Timeline

![The timeline of a job of two Setups](images/timeline.png)

The strip along the bottom of the window shows the whole program from left to right. It is there as soon as a project is open.

- **Setups** are the bars at the top, each with its name, its index angle if it has one, and its estimated time.
- **Toolpaths** are the clips under them, in machining order. A clip is as wide as the toolpath's estimated time, but never too narrow for its mark. The mark at its left is the same as in the [Browser](#browser), with the same meaning. A toolpath with several tools has a clip for each tool. A clip with no current result is an outline: amber when its inputs have changed, red when it cannot be calculated, grey when it is disabled or not calculated yet. Those have no time, so their width says nothing.
- The **line** under the clips has the playhead (the orange dot), a tick where each toolpath starts, and markers for what the machine does between toolpaths:

| Marker | Meaning |
|---|---|
| Diamond | Tool change |
| Ring with an A | Index move: the rotary axis turns to the Setup's angle |
| Filled square | The rotary axis is clamped (only for a machine with a **Clamp** code on its rotary axis) |
| Open square | The rotary axis is let go, for a rotary Setup after an indexed one |

- At the left are the time at the playhead and the time of the whole program, and the length of all its moves. A `+` after them means some toolpaths have no current result, so the real figure is larger. Hover to see cutting and rapid length apart, and how many toolpaths are missing. Disabled toolpaths do not count.

**Click** a Setup or a toolpath to select it. **Right-click** it for the same menu as in the Browser. Hover to see its full name, type, tool, state, time and length.

**Drag along the line** to move the playhead. In a Setup you have simulated, that moves the simulation and opens the Simulate stage: the strip, the slider of the Simulation tab and the playback buttons are one playhead ([Calculate and simulate](Calculate-and-Simulate#simulate)). In a Setup that is not simulated, it selects the toolpath under the playhead, so the viewport highlights it. Dragging never starts a calculation or a simulation.

When there are more toolpaths than fit, the strip scrolls sideways with the mouse wheel. It follows the playhead and the selection.

The arrow beside **Timeline**, or the **Timeline** command, folds the strip to one line with the totals. FluutCAM remembers your choice for the next start. In a window less than 700 points high the strip is always one line, to leave room for the viewport. To change the order of toolpaths, use the Browser.

## Next

[Your first project](Your-First-Project)
