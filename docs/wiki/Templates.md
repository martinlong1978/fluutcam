# Templates

A template is a Setup or a toolpath that you keep to use again. It holds the type and the settings, so a new job starts from what worked before. It never holds the faces and edges you picked on the model: you pick those again on the new part. A height that is [tied to the model](Add-a-Toolpath#heights-tied-to-the-model) gets its default in the template, and the message after saving names it.

There are two kinds:

- A **toolpath template** holds one toolpath: its type and its settings (passes, heights, linking, tool parameters and so on). It has no tool; a new toolpath takes the default tool of its type.
- A **Setup template** holds the settings of a Setup (kind, material, stock, work zero, clearance and so on) and its toolpaths in order, with their names and tools. It does not hold the Setup's name, the model bodies it uses with their scale and mirroring, the artwork of a Sheet, or which Setup it is based on.

## A Setup that is based on another one

A template cannot name another Setup, so **Save as template** writes what the Setup takes from the one it is based on as its own values: the kind, material, work offset, orientation, index angle, stock, sheet, depth into the table, work zero, clearance and fixtures, also through a chain of several Setups. A new Setup from the template has the same values and is based on nothing. Settings that no Setup of the chain sets are left out, so they stay at their defaults.

- An index angle that adds to the angle of the parent is saved as the whole angle.
- **From previous** stock is saved as the size of the stock it carries on. To carry the stock on again, base the new Setup on the one before it and choose **From previous**.
- A face or an edge picked for the orientation, and a body chosen as the stock, are saved by their names in the model. They fit only a project that has them.

A toolpath or Setup made from a template is an ordinary one. Changing or deleting the template later does not change it.

## Save a template

1. Select a Setup or a toolpath.
2. Click **Save as template** in the ribbon (Setup and Toolpaths stages), on its right-click menu or in the menu **⋯** of its inspector.
3. Type a name for the template and choose where to keep it:
   - **The project** keeps the file in the `templates` folder beside the project file, so it travels with the project.
   - **The user folder** keeps it for every project on this computer ([the user folder](Machines-and-Posts#the-user-folder-definitions-shared-by-all-projects)). This choice is greyed out when there is no user folder.
4. Click **Save template**. The window says which file it wrote. Click **Close**. The button is greyed out while a calculation or other work runs. The template holds every change you made before you clicked.

The file is named after the template (`templates/<name>.template.toml`). If a template with that name exists, a number is added: FluutCAM never overwrites one. Saving is not a change to the project, so it is not an undo step.

## Make a Setup or toolpath from a template

1. Click **New from template** in the ribbon (Setup and Toolpaths stages), on a right-click menu or in the menu **⋯** of the inspector.
2. The list shows every template the project can use, with its name, id and version, the kind (a Setup template, or a toolpath template and its type) and where it comes from: **Built-in**, **User folder** or **Project**. The details on the right give the file.
3. Choose one. Click **Make Setup** for a Setup template, or **Add toolpath** for a toolpath template.

A Setup is added at the end of the project. A toolpath is added at the end of the Setup that was selected or shown when you opened the list. The new Setup or toolpath is selected, and one **Undo** removes it, with the toolpaths of a new Setup.

If a rotary or indexed Setup template does not fit the project's machine (it has no rotary axis), the status bar says why and nothing is added.

## Where templates come from

A template of the project replaces one with the same id in the user folder, which replaces a built-in one: the list shows one row per id. A template can `extends` another and change only some of its settings; FluutCAM resolves that when you apply it. A file that does not load stays in the list with the reason, and cannot be applied.

A template is a text file (`*.template.toml`), so you can also write or change one by hand. A file you change outside FluutCAM is read when the project is opened. The folders are the ones in [the user folder](Machines-and-Posts#the-user-folder-definitions-shared-by-all-projects), and the format is in the specification (03, section 3.10.6). Scripts can apply templates too ([Scripting](Scripting)).

![The list of templates](images/templates-window.png)

## Next

- [Add a Setup](Add-a-Setup)
- [Add a toolpath](Add-a-Toolpath)
