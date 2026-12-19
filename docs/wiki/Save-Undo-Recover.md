# Save, undo and recover

## What a project is on disk

A project is a folder with a **project file** (`name.fluut`) in it. The file is plain text (TOML), so you can read it, edit it and keep it in version control. Beside it you find:

- the model files you imported, copied into the folder (see [Import a model](Import-a-Model));
- `name.fluut.bak`, the previous saved version, kept every time you save;
- optionally, folders with your own definitions: `tools/`, `machines/`, `posts/` and `templates/` (see [Machines and posts](Machines-and-Posts) and [Tools](Tools)).

Keep the folder together. To move or share a project, move or zip the whole folder. If the project refers to a tool library kept in another folder ([Tools](Tools)), that file is not in the project folder: take it along, or the library will be reported as missing.

## Save

**Save** in the Model stage of the ribbon (**Ctrl+S**) writes the project file. The title bar shows `*` after the name while there are changes you have not saved, and the star goes away when you save. If you undo back to the saved state, the star goes away too.

FluutCAM saves safely: it writes a new file first, keeps the old file as `name.fluut.bak`, and only then puts the new file in place. A power cut during a save leaves the old file or the new one, not half of each. Saving a project that has not changed gives exactly the same file.

**Save as** (**Ctrl+Shift+S**), which opens a file dialog, saves under a new name or in a new folder. When the folder is new, FluutCAM copies what the project needs next to it: the model files and the `tools/`, `machines/`, `posts/` and `templates/` folders. The new project opens just as the old one did. Tool libraries the project refers to in other folders are not copied; their paths are rewritten so that they still point to the same files.

A new project (**New project**, **Ctrl+N**) is saved at once, empty, so the file exists from the start.

![The saved project](images/saved.png)

## Unsaved changes

Closing the window, **New project** and **Open** (the ribbon, **Ctrl+N** and **Ctrl+O**) ask first when the project has unsaved changes (a `*` after its name in the title bar). The window names the project and offers three choices:

- **Save** saves the project, then goes on. If the project's file is gone, a **Save as** dialog opens first; cancelling it cancels the whole action. If the save fails, the status bar shows the error and the window stays open, with nothing lost.
- **Don't save** throws the changes away and goes on.
- **Cancel** stays where you are, with nothing changed.

**Save** is the default button, so **Enter** presses it. The keys **S**, **D** and **C** choose Save, Don't save and Cancel, and **Esc** cancels. This covers the close button, **Alt+F4** and a quit from the taskbar or the system. When a calculation, a post or a simulation is running, the window also says that closing stops it.

## Undo and redo

**Undo** (**Ctrl+Z**) and **Redo** (**Ctrl+Y**, or **Ctrl+Shift+Z**) are in the **Edit** group on every stage of the ribbon. They step back and forward through your changes. On macOS use Cmd in place of Ctrl. The status bar names the change: "Undid Add geometry".

Each of these is one undo step:

- importing a model;
- adding a Setup or a toolpath;
- changing a toolpath setting, or resetting it, including choosing a tool, a height reference or offset, and every pick, remove or clear of a selection;
- changing a Setup value in its inspector (name, material, machine, work offset, stock, work zero, clearance, index angle), or resetting it to inherited;
- renaming, deleting, moving, enabling, disabling or duplicating a Setup or toolpath in the Browser;
- changing the project unit with the unit badge.

Undo restores the project exactly, including the model files in it: an undone import leaves no body behind. Calculating, simulating and posting are not changes to the project, so they are not undo steps; an undone change simply makes the affected toolpaths out of date.

While you type in a number box, **Ctrl+Z** edits the text, not the project.

The undo history lives as long as the project is open. It is not saved with the project, and opening the project again starts a new history.

## Recover

FluutCAM keeps a journal of your changes while a project is open, so a crash or a power cut does not cost you the work since your last save. The journal is a file beside the project file, `name.fluut-autosave`, that FluutCAM writes after every change, including undo and redo. It is written to disk at least once a second. You never have to ask for it, and it adds no noticeable delay to an edit.

**After a crash.** When you open a project that has a journal with changes in it (with **Open**, or by starting FluutCAM with the project), FluutCAM does not open it at once. It asks **Recover unsaved changes?** and says how many changes it kept:

- **Recover** (the default button, or press **R**) opens the project with those changes put back. They are still **unsaved**: the title bar shows `*`, and closing asks the usual [question about unsaved changes](#unsaved-changes). Look the project over, then save it. Undo still works on the recovered changes.
- **Discard changes** (or press **D**) throws the changes away and opens the project as last saved.
- **Not now** (or press **Esc** or **N**) opens nothing and keeps the journal, so the question comes again next time. Nothing is lost by waiting. If another project is open, it stays open.

FluutCAM never deletes a journal that holds changes unless you choose **Discard changes**, close the window and choose **Don't save**, or open another project and choose **Don't save**.

**What clears the journal.** A save (**Save**, **Save as**) writes the project file and starts the journal over, empty. A clean close, with nothing to save or after **Save** or **Don't save**, removes it. **Save as** moves it to sit beside the new file. A project that has not been saved since it was created is saved empty when you create it, so its journal works from the first change.

The journal is tied to one version of the project file. If the file was changed outside FluutCAM after the crash (a newer save, an edit in a text editor), the old journal no longer fits it, and FluutCAM does not offer it.

**On the command line.** The journal also protects work done with `fluut run` and `fluut model update`. If a crash left changes for a project, those two commands stop with a message and do not touch the project. Use `fluut recover <project>` to apply the changes and save the project, or `fluut recover <project> --discard` to throw them away. See [Command line](Command-Line#recover-after-a-crash).

**If something else goes wrong.**

- If a save goes wrong, the previous version is in `name.fluut.bak`. Rename it to `name.fluut` to go back.
- Crash reports are written to a folder on your computer and sent nowhere: `%LOCALAPPDATA%\FluutCAM\crashes` on Windows, `~/Library/Application Support/FluutCAM/crashes` on macOS, `~/.local/share/fluutcam/crashes` on Linux. After a crash the window shows the report at its next start, before the recovery question. If you are willing to, send it with **Send…**, which opens a new GitHub issue in your browser and puts the report on the clipboard for you to read and paste. It holds the error, the version, your operating system and the last lines of the log, and no project data. See [Troubleshooting](Troubleshooting#crash-reports).
- The journal sits beside the project and holds only your changes to the project file, not the model files; those are already in the project folder. If you keep projects in version control, leave `*.fluut-autosave` out of it.

See [Known limits](Known-Limits).

## Next

[Setups, stock and work zero](Setups-Stock-and-Zero)
