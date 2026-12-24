# Save, undo and recover

## What a project is on disk

A project is a folder with a **project file** (`name.fluut`) in it. The file is plain text (TOML), so you can read it, edit it and keep it in version control. Beside it you find:

- the model files you imported, copied into the folder (see [Import a model](Import-a-Model));
- `name.fluut.bak`, the previous saved version, kept every time you save;
- `name.fluut-cache`, a folder with the calculated toolpaths (see [Calculated toolpaths are kept](#calculated-toolpaths-are-kept));
- while the project is open, `name.fluut-autosave` ([Recover](#recover)) and `name.fluut.lock` ([A project open twice](#a-project-open-twice));
- optionally, folders with your own definitions: `tools/`, `machines/`, `posts/` and `templates/` (see [Machines and posts](Machines-and-Posts) and [Tools](Tools)).

Keep the folder together. To move or share a project, move or zip the whole folder. If the project refers to a tool library kept in another folder ([Tools](Tools)), that file is not in the project folder: take it along, or the library will be reported as missing.

## Save

**Save** in the Model stage of the ribbon (**Ctrl+S**) writes the project file. The title bar shows `*` after the name while there are changes you have not saved, also changes you make while a calculation runs, and the star goes away when you save. If you undo back to the saved state, the star goes away too.

FluutCAM saves safely: it writes a new file first, keeps the old file as `name.fluut.bak`, and only then puts the new file in place. A power cut during a save leaves the old file or the new one, not half of each. Saving a project that has not changed gives exactly the same file.

**Save as** (**Ctrl+Shift+S**), which opens a file dialog, saves under a new name or in a new folder. When the folder is new, FluutCAM copies what the project needs next to it: the model files and the `tools/`, `machines/`, `posts/` and `templates/` folders. The new project opens just as the old one did. Tool libraries the project refers to in other folders are not copied; their paths are rewritten so that they still point to the same files.

If you start a calculation, a simulation or a post while the **Save as** dialog is open, the file is written when that work has ended, with every change you made until then. A window says so. **Stop the work now** stops the work, so that the file is written at once; **Cancel** (or **Esc**) saves nothing and lets the work go on.

A new project (**New project**, **Ctrl+N**) is saved at once, empty, so the file exists from the start.

![The saved project](images/saved.png)

## Calculated toolpaths are kept

FluutCAM keeps every toolpath it calculates in the folder `name.fluut-cache` beside the project file. When you open the project again, the toolpaths whose settings, tools, model and machine have not changed since are there at once: drawn, with their times and messages, and marked done in the Browser. You do not have to calculate them again.

- A toolpath is written to the folder as soon as it is calculated, so a crash does not lose it. **Save** also writes any that are missing, such as after **Save as** to a new folder.
- A kept toolpath is only used when everything it was calculated from is the same: the project's settings for it and its Setup, the tool, the model files, the project's machine definition, and the FluutCAM build. Anything else, such as a project file edited in a text editor, a changed machine or a newer FluutCAM, means it has to be calculated again. An out-of-date toolpath is never shown as done.
- A toolpath whose kept result no longer fits the project opens as out of date: an amber ring with a dot in the Browser, and its old passes drawn faded, just as after an edit. The old passes are only there to look at. FluutCAM never posts or simulates them, never uses them as the stock for a later toolpath or Setup, and does not count their time. **Calculate all** replaces them. The results of another build of FluutCAM are not shown: those toolpaths open as **Not calculated**.
- The post you choose does not change a toolpath, so changing the post keeps them. The checks that depend on the post, and on the feeds and speeds, are made again every time.
- The folder looks after its size. On **Save**, it deletes the toolpaths the project no longer uses once they have not been used for 7 days, and the oldest of those as soon as they take more than 256 MB. The toolpaths the project uses now, and the last result of each toolpath that is out of date, are always kept.
- You can delete the folder at any time: you lose only the time it takes to calculate again. A damaged or unreadable file in it is ignored (the log says so) and the toolpath is calculated again; it never stops a project from opening. Leave `*.fluut-cache` out of version control.

## A project open twice

A project can be changed by one FluutCAM window at a time. While a window has a project open, FluutCAM keeps a lock file, `name.fluut.lock`, beside it, which says who has it open: the user, the computer, the process number and since when. This works for two windows on one computer, and for two people opening one project on a network share.

When you open a project that another window has open, FluutCAM does not open it at once. It asks **Project in use**, names who has it open, and offers the choices below. (If FluutCAM crashed the last time, its crash report shows first.)

- **Open read-only** (the default button, or press **O**) opens it so you can look at it, calculate and simulate. The title bar shows **(read-only)**. You can change it, but **Save** asks for a new file name (as **Save as**), so the other window's work is never overwritten. After you save it under a new name, that file is yours, as any project.
- **Cancel** (or press **Esc** or **C**) opens nothing.

![The Project in use question](images/project-in-use.png)

A read-only window uses the toolpaths the other window has calculated, writes nothing beside the project, and is not offered the other window's [unsaved changes](#recover): those belong to it.

**When the lock is left behind.** The lock is removed when you close the project or the window. If FluutCAM crashed, or the computer stopped, the lock file stays, but the computer releases the lock itself, so FluutCAM sees that nobody has the project open any more. The next window that opens the project takes the lock over without asking, and offers to recover any unsaved changes as usual.

On a network folder that cannot lock files, FluutCAM cannot check a lock taken on another computer. The question then says so and also offers **Take over** (press **T**). Choose it only when you are sure the project is closed on that computer.

If the project's folder cannot take the lock file at all (a read-only folder, say), the project opens read-only, and the Messages panel says why.

## Unsaved changes

Closing the window, **New project** and **Open** (the ribbon, **Ctrl+N** and **Ctrl+O**) ask first when the project has unsaved changes (a `*` after its name in the title bar). The window names the project and offers three choices:

- **Save** saves the project, then goes on. If the project's file is gone, a **Save as** dialog opens first; cancelling it cancels the whole action. If the save fails, the status bar shows the error and the window stays open, with nothing lost.
- **Don't save** throws the changes away and goes on.
- **Cancel** stays where you are, with nothing changed.

**Save** is the default button, so **Enter** presses it. The keys **S**, **D** and **C** choose Save, Don't save and Cancel, and **Esc** cancels. This covers the close button, **Alt+F4** and a quit from the taskbar or the system.

**While a calculation, a simulation or a post runs.** You can go on changing the project. The window shows most changes only when the work has ended, but they count as unsaved from the moment you make them, so the question always comes. It also says that work is running:

- **Save** and **Don't save** stop the work, so you never wait for a long calculation only to leave. The toolpaths that are done are kept. After **Save**, FluutCAM makes the changes that wait, saves them all, and then goes on. If the work needs a moment to stop, a window says so, and **Cancel** there (or **Esc**) stays in the project. The work is stopped by then; your changes are kept.
- **Cancel** lets the work go on.
- A change that waited can turn out to be impossible, such as a change to a toolpath that another change deleted. The question then comes back and says why, before anything is saved. **Save** saves the rest.

With nothing unsaved there is no question: **New project** and **Open** then stop the work and go on. While another project is being opened you cannot change the one you leave; the status bar says so.

## Undo and redo

**Undo** (**Ctrl+Z**) and **Redo** (**Ctrl+Y**, or **Ctrl+Shift+Z**) are in the **Edit** group on every stage of the ribbon. They step back and forward through your changes. On macOS use Cmd in place of Ctrl. The status bar names the change: "Undid Add geometry".

**History**, beside Undo and Redo, lists the steps by name, the oldest first, with the one you are at marked. Click a step to go back or forward to the state just after it, in one go; **Start of the history** undoes all of them. Steps you have undone are dimmed until you make a new change, which drops them. While a calculation or another job runs, the steps cannot be chosen, as Undo cannot, and the window says so.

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

FluutCAM keeps a journal of your changes while a project is open, so a crash or a power cut does not cost you the work since your last save. The journal is a file beside the project file, `name.fluut-autosave`, that FluutCAM writes after every change, including undo and redo. A change you make while a calculation runs is written at once too, although the window shows it only later. It is written to disk at least once a second. You never have to ask for it, and it adds no noticeable delay to an edit.

**After a crash.** When you open a project that has a journal with changes in it (with **Open**, or by starting FluutCAM with the project), FluutCAM does not open it at once. It asks **Recover unsaved changes?** and says how many changes it kept:

- **Recover** (the default button, or press **R**) opens the project with those changes put back. They are still **unsaved**: the title bar shows `*`, and closing asks the usual [question about unsaved changes](#unsaved-changes). Look the project over, then save it. Undo still works on the recovered changes.
- **Discard changes** (or press **D**) throws the changes away and opens the project as last saved.
- **Not now** (or press **Esc** or **N**) opens nothing and keeps the journal, so the question comes again next time. Nothing is lost by waiting. If another project is open, it stays open.

FluutCAM never deletes a journal that holds changes unless you choose **Discard changes**, close the window and choose **Don't save**, or open another project and choose **Don't save**.

**What clears the journal.** A save (**Save**, **Save as**) writes the project file and starts the journal over, empty. A clean close, with nothing to save or after **Save** or **Don't save**, removes it. **Save as** moves it to sit beside the new file. A project that has not been saved since it was created is saved empty when you create it, so its journal works from the first change.

The journal is tied to one version of the project file. If the file was changed outside FluutCAM after the crash (a newer save, an edit in a text editor), the old journal no longer fits it, and FluutCAM does not offer it.

**On the command line.** The journal also protects work done with `fluut run` and `fluut model update`. Those commands, and `fluut recover`, also refuse to start while a window has the project open; see [Command line](Command-Line#a-project-open-in-the-window). If a crash left changes for a project, those two commands stop with a message and do not touch the project. Use `fluut recover <project>` to apply the changes and save the project, or `fluut recover <project> --discard` to throw them away. See [Command line](Command-Line#recover-after-a-crash).

**If something else goes wrong.**

- If a save goes wrong, the previous version is in `name.fluut.bak`. Rename it to `name.fluut` to go back.
- Crash reports are written to a folder on your computer and sent nowhere: `%LOCALAPPDATA%\FluutCAM\crashes` on Windows, `~/Library/Application Support/FluutCAM/crashes` on macOS, `~/.local/share/fluutcam/crashes` on Linux. After a crash the window shows the report at its next start, before the recovery question. If you are willing to, send it with **Send…**, which opens a new GitHub issue in your browser and puts the report on the clipboard for you to read and paste. It holds the error, the version, your operating system and the last lines of the log, and no project data. See [Troubleshooting](Troubleshooting#crash-reports).
- The journal sits beside the project and holds only your changes to the project file, not the model files; those are already in the project folder. If you keep projects in version control, leave `*.fluut-autosave`, `*.fluut.lock` and `*.fluut-cache` out of it.

See [Known limits](Known-Limits).

## Next

[Setups, stock and work zero](Setups-Stock-and-Zero)
