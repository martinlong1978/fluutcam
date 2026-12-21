# Keyboard shortcuts

On macOS, use **Cmd** where this page says **Ctrl**.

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

- The shortcuts that open a file dialog do nothing while a dialog is already open.
- Save, Save as and Import need an open project.
- While you type in a text box, **Ctrl+Z** and **Ctrl+Y** are left to the text box: they undo and redo the typing, not the project.
- While the Machines window or the Tools window is open, **Ctrl+Z** and **Ctrl+Y** undo and redo the changes in its form, not the project ([Machines and posts](Machines-and-Posts), [Tools](Tools#the-tools-window)).
- A shortcut does nothing when its button is greyed out.

## Command palette

![The command palette typed with "re"](images/command-palette.png)

**Ctrl+K** (**Cmd+K** on macOS), or the **Commands** button on the title bar, opens the command palette over the window. It lists every command of the ribbon, the context menus and the inspector, in the ribbon's order, each with its keys. Pressing **Ctrl+K** again closes it.

- Type to search. The search is not case sensitive and matches the start of a word, so `dup` finds **Duplicate** and `new set` finds **New Rotary Setup**. It also matches the name of the ribbon tab and group the command is in: `workpiece` lists **Stock** and **Work zero**, and `add par` finds the **Parallel** toolpath. The best match comes first; equal matches keep the ribbon's order.
- **Up** and **Down** move the highlighted row. **Enter**, or a click, runs it. **Esc**, or a click outside the palette, closes it, and the keys go back to where they were.
- A command that cannot run now is greyed out, with the same reason its ribbon button gives in its tooltip. **Enter** on it does nothing and the palette stays open.
- A command that acts on the selection acts on the selection at the moment you open the palette. It is the same command, with the same name, keys and undo step, as the ribbon button, so it does the same thing.
- The palette does not open over a question of the window, such as the unsaved-changes question. While it is open, the other shortcuts do nothing.
- **Base on…** is listed once for each Setup it can use: **Base on Setup 1**.

## Viewport

| Mouse | Result |
|---|---|
| Drag | Orbit |
| Right or middle drag | Pan |
| Wheel | Zoom |
| Click | Pick the face or toolpath under the pointer. In pick mode: add or remove the face or curve |
| Double-click | Zoom to fit |

The view cube in the top-right corner of the viewport turns the view to the standard directions with a click. See [Interface tour](Interface-Tour). The roll arrows under the cube and the standard views have no keyboard shortcuts yet.

## Browser and pick mode

| Key | Result |
|---|---|
| **F2** | Rename the selected Setup or toolpath (the ribbon's **Rename**) |
| **Del** | Delete the selected Setup or toolpath (the ribbon's **Delete**; undo brings it back) |
| **Esc** | In pick mode: leave it. While renaming: cancel the rename. While Section view waits for a face: stop waiting. Otherwise, while Measure is on: end Measure |

F2 and Del do nothing while you type in a box, while you rename, or in pick mode. Click a row of the Browser first, so the selection is the one you mean.

## Menus and boxes

| Key | Result |
|---|---|
| **Esc** | Closes an open list |
| **Enter** | In a number box in the inspector: applies the value |

The title bar's unit badge has no shortcut. The **Ctrl+K** palette lists every command with its keys. There are no other shortcuts yet, and you cannot change them. The ribbon buttons show their shortcut in their tooltips.
