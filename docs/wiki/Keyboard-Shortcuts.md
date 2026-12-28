# Keyboard shortcuts

On macOS, use **Cmd** where this page says **Ctrl**. These are the keys FluutCAM starts with; you can [change them](#changing-the-shortcuts).

## Project

| Keys | Same as the ribbon button |
|---|---|
| **Ctrl+N** | New project |
| **Ctrl+O** | Open |
| **Ctrl+S** | Save |
| **Ctrl+Shift+S** | Save as |
| **Ctrl+I** | Import model |
| **Ctrl+Z** | Undo |
| **Ctrl+Y** or **Ctrl+Shift+Z** | Redo |
| **Ctrl+A** | Select all artwork (on a Sheet). In a text field it selects the text |
| **M** | Mirror the selected artwork |
| **D** | 2D view: a Sheet flat from above, or in 3D |
| **G** | Grid of the 2D view |
| **S** | Snap in the 2D view |
| **R**, **C**, **L** | Draw a rectangle, a circle, or lines and arcs on a Sheet ([Draw shapes](Draw-Shapes)) |

- The shortcuts that open a file dialog do nothing while a dialog is already open.
- **M**, **D**, **G**, **S**, **R**, **C** and **L** do nothing while you type, rename, pick or drag artwork.
- Save, Save as and Import need an open project.
- While you type in a text box, the keys the box needs are left to it: **Ctrl+Z** and **Ctrl+Y** undo and redo the typing, not the project. The same holds for any key without **Ctrl**, and for **Ctrl+A** and the arrow, **Home**, **End**, **Backspace** and **Del** chords.
- While the Machines window or the Tools window is open, **Ctrl+Z** and **Ctrl+Y** undo and redo the changes in its form, not the project ([Machines and posts](Machines-and-Posts), [Tools](Tools#the-tools-window)).
- A shortcut does nothing when its button is greyed out.

## Changing the shortcuts

**Keyboard shortcuts** in the **Keyboard** group of the **Library** stage (or the command palette) opens a window that lists every command with its keys. Type in the box at the top to narrow the list by name or by key.

- **Change**, then press the new keys. **Esc** cancels. The command then has these keys only: a second default such as **Ctrl+Shift+Z** for Redo no longer applies.
- **Remove** leaves the command with no key.
- **Default** puts that command's own keys back. **Reset all to defaults** does so for every command.
- If another command has the keys, the window says which, and nothing changes until you choose. **Use it for …** moves the keys to your command, and the other one loses them.
- Some keys cannot be given away: copy, cut and paste; **Esc**, **Tab**, **Enter**, **Space** and the arrows without **Ctrl**; **Ctrl** with plus, minus or zero, which size the window; and **Ctrl+K**, which opens the command palette.
- A key without **Ctrl** does nothing while you type, rename or pick.

Your changes are kept in the settings file (see [Settings and updates](Settings-and-Updates)) and apply to every project. Tooltips and the palette show your keys.

## Command palette

![The command palette typed with "re"](images/command-palette.png)

**Ctrl+K** (**Cmd+K** on macOS), or the **Commands** button on the title bar, opens the command palette over the window. It lists every command of the ribbon, the context menus and the inspector, in the ribbon's order, each with its keys. Pressing **Ctrl+K** again closes it.

- Type to search. The search is not case sensitive and matches the start of a word, so `dup` finds **Duplicate** and `new set` finds **New Rotary Setup**. It also matches the name of the ribbon tab and group the command is in: `workpiece` lists **Stock** and **Work zero**, and `add par` finds the **Parallel** toolpath. The best match comes first; equal matches keep the ribbon's order.
- **Up** and **Down** move the highlighted row. **Enter**, or a click, runs it. **Esc**, or a click outside the palette, closes it, and the keys go back to where they were.
- A command that cannot run now is greyed out, with the same reason its ribbon button gives in its tooltip. **Enter** on it does nothing and the palette stays open.
- A command that acts on the selection acts on the selection at the moment you open the palette. It is the same command, with the same name, keys and undo step, as the ribbon button, so it does the same thing.
- The palette does not open over a question of the window, such as the unsaved-changes question. While it is open, the other shortcuts do nothing.
- **Base on…** is listed once for each Setup it can use: **Base on Setup 1**.

**Going to an object.** Type the name of a Setup, a toolpath, a fixture, a model, a body or a tool of a library, and the list also has **Go to …** rows, after the commands that match as well. Each says what it is and where: **Toolpath in Setup 1**. Two things that read the same are told apart, for example by their number in the list. Choosing one selects it, switches to its stage and scrolls the Browser to it: a Setup or fixture to **Setup**, a toolpath to **Toolpaths**, a model or body to **Model**. A fixture selects the Setup that lists it and points at its fixtures in the inspector. A tool opens the Tools window at that tool.

## Viewport

| Mouse | Result |
|---|---|
| Drag | Orbit |
| Right or middle drag | Pan |
| Wheel | Zoom |
| Click | Pick the face or toolpath under the pointer. In pick mode: add or remove the face or curve |
| Double-click | Zoom to fit. On artwork: go inside it and take one curve |
| **Shift** and click | On a Sheet: add artwork to the selection, or take it out |

On a Sheet in the [2D view](2D-View) the left button is for the artwork:

| Mouse or key | Result |
|---|---|
| Drag artwork, or a handle on its frame | Move, turn or size it. **Shift** keeps the direction or the proportions, or turns in steps of 15° |
| Drag from an empty place | Select with a box. **Shift** adds |
| **Shift** and drag with the middle button | Turn the view: it goes to 3D |
| Numbers during a drag | Set it exactly. **Tab** goes to the next number, **Enter** ends the drag, **Esc** gives it up |
| **Alt** during a drag | No snap |

The view cube in the top-right corner of the viewport turns the view to the standard directions with a click. See [Interface tour](Interface-Tour). The roll arrows under the cube and the standard views have no keyboard shortcuts yet.

## Browser and pick mode

| Key | Result |
|---|---|
| **F2** | Rename the selected Setup or toolpath (the ribbon's **Rename**) |
| **Del** | Delete the selected Setup or toolpath (the ribbon's **Delete**; undo brings it back) |
| **Esc** | In pick mode: leave it (inside an artwork: back to whole artwork first). With artwork selected: one level up, from curves to the artwork and from there to the Sheet. While renaming: cancel the rename. While Section view waits for a face: stop waiting. Otherwise, while Measure is on: end Measure |

F2 and Del do nothing while you type in a box, while you rename, or in pick mode. Click a row of the Browser first, so the selection is the one you mean.

## Menus and boxes

| Key | Result |
|---|---|
| **Esc** | Closes an open list |
| **Enter** | In a number box in the inspector: applies the value |

The title bar's unit badge has no shortcut. The **Ctrl+K** palette lists every command with its keys, and the **Keyboard shortcuts** window changes them. The ribbon buttons show their shortcut in their tooltips.
