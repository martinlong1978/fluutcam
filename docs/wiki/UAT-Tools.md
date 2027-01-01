# UAT: Import tools

Tests of **Import tools…** in the window (UAT-TLS-09 to 14) and of `fluut tools import` (UAT-TLS-01 to 08). Part of the [user acceptance tests](UAT). Test files: you make them from the text below (they are hand-written, not from any product). Work in an empty folder with `fluut` on the path. The window tests use `shop.json` too, and the `block` reference project. See [Import tools](Import-Tools).

**File to make, `shop.json`:**

```json
{
  "version": 22,
  "data": [
    { "type": "flat end mill", "description": "6 mm flat", "unit": "millimeters",
      "geometry": { "DC": 6, "OAL": 60, "LCF": 22, "SFDM": 6, "NOF": 2 },
      "post-process": { "number": 1 },
      "holder": { "segments": [ { "height": 40, "lower-diameter": 20, "upper-diameter": 30 } ] },
      "start-values": { "presets": [ { "name": "MDF", "n": 18000, "v_f": 2000, "v_f_plunge": 600, "stepover": 2.4, "stepdown": 3 } ] } },
    { "type": "ball end mill", "description": "1/4 in ball", "unit": "inches",
      "geometry": { "DC": 0.25, "OAL": 2.5 }, "post-process": { "number": 2 } },
    { "type": "dovetail mill", "description": "Dovetail", "unit": "millimeters", "geometry": { "DC": 10 } }
  ]
}
```

---

### UAT-TLS-01 Import a library

- **Steps:**
  1. Run `fluut tools import shop.json -o shop.tools.toml`. Check the exit status.
- **Expected:** A warning `import.tool.unsupported_type` for tool 3 "Dovetail" and a warning `import.fields.dropped`. The last line says `2 of 3 tools imported as library fusion/shop (1 skipped)`. Exit status 0. The file `shop.tools.toml` exists.
- [ ] Pass

### UAT-TLS-02 What the file holds

- **Preconditions:** UAT-TLS-01 done.
- **Steps:**
  1. Open `shop.tools.toml` in a text editor.
- **Expected:** `id = "fusion/shop"`. A tool `t1-6-mm-flat` with `diameter = 6.0`, `overall_length = 60.0`, `holder = { diameter = 30.0, length = 40.0 }` and a preset `MDF` with `rpm = 18000.0`, `feed = 2000.0`. A tool `t2-1-4-in-ball` with `diameter = 6.35` and `overall_length = 63.5`. No dovetail.
- [ ] Pass

### UAT-TLS-03 Use it in a calculation

- **Preconditions:** UAT-TLS-01 done; a copy of the `block` project.
- **Steps:**
  1. Run `fluut calc block.fluut --tools shop.tools.toml`.
- **Expected:** The same result as without the extra file (the project does not use the new library). No error about the tools file. Exit status 0.
- [ ] Pass

### UAT-TLS-04 Do not overwrite

- **Preconditions:** UAT-TLS-01 done.
- **Steps:**
  1. Run the same command again.
  2. Run it with `--force` added.
- **Expected:** Step 1: error `import.output.exists`, exit status 1, the file is unchanged. Step 2: the file is replaced, exit status 0.
- [ ] Pass

### UAT-TLS-05 Library id and name

- **Steps:**
  1. Run `fluut tools import shop.json -o other.toml --id shop/fusion --name "Shop tools"`.
  2. Run it with `--id "Bad Id"`.
- **Expected:** Step 1: the file says `id = "shop/fusion"` and `name = "Shop tools"`. Step 2: error `import.library.bad_id`, exit status 1, nothing written.
- [ ] Pass

### UAT-TLS-06 A file that is not a tool library

- **Steps:**
  1. Make `bad.json` containing `{ nope`. Run `fluut tools import bad.json -o bad.toml`.
  2. Make `empty.json` containing `{ "hello": 1 }` and import it.
- **Expected:** Both: an error `import.file.invalid`, exit status 1, no output file.
- [ ] Pass

### UAT-TLS-07 Other file types and missing files

- **Steps:**
  1. Make a text file `tools.vtdb` and import it.
  2. Import `missing.json`.
- **Expected:** Step 1: error `import.format.unsupported`, exit status 1. Step 2: error `import.file.unreadable`, exit status 1.
- [ ] Pass

### UAT-TLS-08 Bad command lines

- **Steps:**
  1. Run `fluut tools import shop.json` (no `-o`).
  2. Run `fluut tools export`.
  3. Run `fluut --help`.
- **Expected:** Steps 1 and 2: a message and the usage lines, exit status 2. Step 3: the usage includes the `fluut tools import` line.
- [ ] Pass

---

## In the window

### UAT-TLS-09 Import with the dialogs

- **Preconditions:** `shop.json` made; the window open, with no project.
- **Steps:**
  1. Open the **Library** tab. Check that no field for typing a path is on the ribbon.
  2. Click **Import tools…**. In the first dialog choose `shop.json`.
  3. In the second dialog check the offered name, and save as `shop-gui.toml`.
- **Expected:** Step 1: **Import tools…** is enabled (Tools, Machines and Posts are greyed out). Step 3: the name offered is `shop.toml`. Then a window **Import tools** says `Wrote 2 of 3 tools to` the path, `Library id: fusion/shop`, `Tools read: 3`, `Tools written: 2`, `Tools skipped: 1`, and a count of source keys not used. The warnings include `import.tool.unsupported_type` for tool 3 "Dovetail". It says to open a project to use the library. The file exists and has the same text as in UAT-TLS-02.
- [ ] Pass

### UAT-TLS-10 Cancel

- **Steps:**
  1. Click **Import tools…** and cancel the first dialog.
  2. Click it again, choose `shop.json`, and cancel the second dialog.
- **Expected:** After each, no window opens, nothing is written, and **Import tools…** can be used again.
- [ ] Pass

### UAT-TLS-11 Overwrite

- **Preconditions:** UAT-TLS-09 done.
- **Steps:**
  1. Import `shop.json` again and choose `shop-gui.toml` in the second dialog.
  2. If the system dialog asks to replace the file, answer **No**, then choose a new name instead.
  3. Repeat step 1 and answer **Yes** to replacing.
- **Expected:** The system dialog asks before replacing. With **Yes**, the file is replaced and the result window shows the counts again. A file is never replaced without that question.
- [ ] Pass

### UAT-TLS-12 A Vectric file and a bad file

- **Steps:**
  1. Make a text file `tools.vtdb`. Click **Import tools…** and choose it.
  2. Make `bad.json` containing `{ nope`. Import it and choose `bad.toml` in the second dialog.
- **Expected:** Step 1: no second dialog; the window says `Nothing was imported.` with the error `import.format.unsupported`. Step 2: `Nothing was imported.` with an error `import.file.invalid`, and no `bad.toml`.
- [ ] Pass

### UAT-TLS-13 Use the library from the project's tools folder

- **Preconditions:** a copy of the `block` project, open.
- **Steps:**
  1. Import `shop.json`. The second dialog should start in the project's `tools` folder; save as `shop.toml` there.
  2. In the result window click **Use in this project**.
  3. Select a toolpath, open the inspector's Tool tab and open the tool dropdown.
- **Expected:** Step 1: the result window says the library is in the project's tools folder. Step 2: the window says "This project now uses the library." The project is not reloaded and no `*` appears in the title bar. Step 3: the dropdown lists the tools of `fusion/shop` (`t1-6-mm-flat`, `t2-1-4-in-ball`).
- [ ] Pass

### UAT-TLS-14 Use a library from another folder

- **Preconditions:** a copy of the `block` project, open and saved. A folder `shared` beside the project's folder.
- **Steps:**
  1. Import `shop.json` and save the library as `shared/shop.toml`.
  2. In the result window click **Use in this project**.
  3. Look at the browser, under **Tool libraries**, and at the title bar.
  4. Open the tool dropdown of a toolpath.
  5. Press **Ctrl+Z**.
- **Expected:** Step 2: "This project now uses the library." Step 3: the list shows `shop.toml`; the title bar shows `*`. Step 4: the dropdown lists the tools of `fusion/shop`. Step 5: the library leaves the list and the dropdown, and the `*` goes away.
- [ ] Pass

### UAT-TLS-15 Add and remove a tool library

- **Preconditions:** UAT-TLS-14 done, then undone (the project has no references). The library file `shared/shop.toml` still exists.
- **Steps:**
  1. On the Library tab click **Add tool library…**. Choose `shared/shop.toml`.
  2. Click **Add tool library…** again and choose the same file.
  3. Click **Remove** beside the library in the browser.
  4. Press **Ctrl+Z**.
- **Expected:** Step 1: the file dialog starts in the project's folder; the library is listed and loaded. Step 2: the list does not change; a note says the project already lists that library. Step 3: the library leaves the list and the dropdown. Step 4: it comes back. Every change is one undo step. There is no text box for a path anywhere.
- [ ] Pass

### UAT-TLS-16 A library with no project

- **Steps:**
  1. Start FluutCAM with no project. Click **Import tools…** and import `shop.json`.
- **Expected:** The result window says to open a project to use the library, and has no **Use in this project** button. **Add tool library…** on the Library tab is greyed out.
- [ ] Pass

### UAT-TLS-17 The command line uses the project's libraries

- **Preconditions:** the `block` project copied to a folder, its library `tools/shop.toml` moved to a sibling folder `shared/shop.toml`, and the line `tool_libraries = ["../shared/shop.toml"]` added after `units` in `block.fluut` (also change the first line to `format = "fluut.project/1.1"`).
- **Steps:**
  1. Run `fluut calc block.fluut`.
  2. Change the line to `["../shared/gone.toml"]` and run `fluut calc block.fluut` again.
  3. Restore the line and run `fluut calc block.fluut --tools extra.toml`, where `extra.toml` is a library with the id `shop` and a different tool.
- **Expected:** Step 1: three toolpaths calculated. Step 2: a warning `project.tools.missing` naming `gone.toml`, and the toolpaths report that the tool `shop#flat-6` is missing. Step 3: the library from `--tools` replaces the referenced one, so the toolpaths lose their tool as in step 2.
- [ ] Pass

---

## The Tools window

Tests of **Tools** on the Library tab (UAT-TLS-18 to 25). Work on a copy of `flipside` (its `tools/shop.toml` is the library `shop`, "Test shop", with the tool "6 mm flat"). Start FluutCAM with the environment variable `FLUUT_DATA_DIR` set to an empty folder, `userdata`, so the user folder is `userdata`. See [Tools](Tools#the-tools-window).

### UAT-TLS-18 The libraries by layer

- **Preconditions:** `flipside.fluut` open. In `userdata/tools` a file `mine.toml` holding a library with the id `shop` and the name "The user's shop" (copy `tools/shop.toml` and change the name).
- **Steps:**
  1. Click **Tools** on the Library tab.
  2. Read the list.
- **Expected:** The window "Tools" lists "Starter tools" (`fluut/starter@1 · Built-in`), "The user's shop" (`shop@1 · User folder`) and "Test shop" (`shop@1 · Project`), each with its tools below and a line such as "Flat, 6 mm, T1". Only "The user's shop", whose id and version the project's library has too, says "Replaced: a tool library with the same id…", and its tools are marked replaced.
- [ ] Pass

### UAT-TLS-19 A built-in library is changed and copied

- **Preconditions:** UAT-TLS-18 done.
- **Steps:**
  1. Click "Starter tools", then its tool "6 mm ball end mill".
  2. Look at **Diameter**, **Save** and **Delete tool**.
  3. Click "Starter tools" again and click **Make a copy**.
- **Expected:** Step 1: the details say "File: built-in/tools/starter.tools.toml" and that a copy is the better way. Step 2: the fields can be typed in; **Delete tool** is enabled. Step 3: the note says "Made user/starter-copy in tools/starter-copy.toml."; the project's `tools` folder has `starter-copy.toml`; "Copy of Starter tools" (`user/starter-copy@1 · Project`) is in the list and selected, with **Add tool**. **Make a copy in the user folder** puts the copy in `userdata/tools` instead.
- [ ] Pass

### UAT-TLS-20 Edit and save a tool

- **Preconditions:** UAT-TLS-18 done. Add a comment line to `tools/shop.toml` first.
- **Steps:**
  1. Click "Test shop", then "6 mm flat".
  2. Change **Tool name** to `6 mm router bit` and **Diameter** to `6.35`, and the **Cutting feed** of MDF to `2400`.
  3. Click **Save**.
  4. Open a toolpath that uses `shop#flat-6` and look at its Tool list.
  5. Open `tools/shop.toml` in a text editor.
- **Expected:** Step 3: "Saved shop.toml."; **Save** is greyed out again; the project is not marked as changed. Step 4: the tool list shows "6 mm router bit" with the new diameter at once. Step 5: the comment you added is still there, the tool has the new name, diameter and feed, and the other keys are as they were.
- [ ] Pass

### UAT-TLS-21 A wrong entry, undo and closing

- **Preconditions:** UAT-TLS-20 done, "Test shop" selected.
- **Steps:**
  1. Select the tool and type `wide` in **Diameter**. Look at the field and **Save**.
  2. Make **Diameter** `9`. Press **Ctrl+Z**, then **Ctrl+Y**. Look at the project's **Undo** on the Model tab.
  3. Click **Close**.
  4. Click **Keep editing**, then **Close** and **Discard changes**.
- **Expected:** Step 1: the error "Enter a number of zero or more." is in red under the field and **Save** does nothing (the file is unchanged). Step 2: the keys step the form back to `6` and forward to `9`; the project's Undo is not changed. Step 3: the window says "This tool has changes that are not saved." with **Discard changes** and **Keep editing**. Step 4: the window stays, then closes without saving.
- [ ] Pass

### UAT-TLS-22 Add and delete a tool

- **Preconditions:** `flipside.fluut` open, the Tools window open.
- **Steps:**
  1. Click "Test shop" (the library, not a tool) and click **Add tool**.
  2. Look at the form, and at the Tool list of a toolpath.
  3. Click **Delete tool**, then **Keep**. Click **Delete tool** again and **Delete**.
- **Expected:** Step 1: "Added the tool new-tool."; the new tool "New tool" (a 6 mm flat, T2) is selected with its form. Step 2: the tool is in the toolpath's list. Step 3: the first time the question "Delete the tool new-tool from its library?" is closed by **Keep** and nothing is deleted; the second time the tool is gone from the file and the list, "Deleted the tool new-tool.", and the library is shown again. **Add tool** and **Delete tool** are not offered for a built-in library.
- [ ] Pass

### UAT-TLS-23 A library in the user folder

- **Preconditions:** UAT-TLS-18 done (the user folder has `mine.toml`).
- **Steps:**
  1. Click "Test shop" and click **Copy to the user folder**.
  2. Look at the list and at `userdata/tools`.
  3. Select the copy's tool and change its name. **Save**.
  4. Click **Copy to the project** on the copy.
- **Expected:** Step 1: "Made user/shop-copy in" and the path in `userdata/tools`. Step 2: "Copy of Test shop" (`user/shop-copy@1 · User folder`) is in the list, selected; the file `shop-copy.toml` is in `userdata/tools`. Step 3: the file in the user folder is changed in place, and a toolpath's Tool list shows the new name at once. Step 4: the project's `tools` folder gains `shop-copy-copy.toml` (`user/shop-copy-copy@1 · Project`).
- [ ] Pass

### UAT-TLS-24 No user folder

- **Preconditions:** A computer where FluutCAM cannot find a user folder (the environment variables `FLUUT_DATA_DIR`, `LOCALAPPDATA` and `HOME` all unset).
- **Steps:**
  1. Open a project and the Tools window. Click "Starter tools".
- **Expected:** **Make a copy** works; **Make a copy in the user folder** and **Copy a library to the user folder…** are greyed out.
- [ ] Pass

### UAT-TLS-25 The window with the keyboard

- **Preconditions:** `flipside.fluut` open.
- **Steps:**
  1. Click **Tools** on the Library tab. Without the mouse, press **Tab** until a tool is selected in the list (**Space** chooses it), then **Tab** through the form to **Close**.
  2. Press **Enter** on **Close**.
- **Expected:** Every list entry, field, list and button takes the keyboard focus in turn, and the focused one is outlined. **Enter** on **Close** closes the window.
- [ ] Pass

### UAT-TLS-26 A tool library's menu, and the Tools window's menus

- **Preconditions:** A project with a tool library added (UAT-PRJ-19).
- **Steps:**
  1. In the Browser click the library's name, then right-click it and choose **Remove tool library**. Undo.
  2. Open **Tools** on the Library tab. Right-click an editable library, then one of its tools. Right-click a built-in library.
- **Expected:** In step 1 the inspector shows the library, and its menu **⋯** has **Remove tool library**, **Add tool library…** and **Tools**; the library goes, in one undo step. In step 2 the menus have the pane's copy buttons, **Add tool** and **Delete tool**, which asks first; the built-in library offers only copies.
- [ ] Pass

### UAT-TLS-27 A tool that changed in its file is not saved over

- **Preconditions:** A project with a tool library in its `tools/` folder.
- **Steps:**
  1. Open **Tools** on the Library tab and select a tool of that library.
  2. Open the library file in a text editor, give the same tool another diameter, and save the file.
  3. In the window change the tool's name and click **Save**. Look at the file.
  4. Click **Load the new values**. Change the name again and click **Save**.
- **Expected:** Step 3 says "Not saved: this tool has changed in its file", and the file is as you left it in step 2. After step 4 the form has the diameter of step 2, and the file has that diameter and the new name.
- [ ] Pass

### UAT-TLS-28 Tools of a built-in library: change, reset, repair

- **Preconditions:** A project open, the Tools window open.
- **Steps:**
  1. Change the name of "6 mm flat end mill" in "Starter tools" and **Save**. Click the library, **Add tool**, then delete the new tool.
  2. Right-click the library and click **Reset to original**, then **Reset**.
  3. Type `[` on a line of its own at the end of `built-in/tools/starter.tools.toml`, save and wait a few seconds. Select the row `fluut/starter` and click **Reset to original**, then **Reset**.
- **Expected:** Step 1: the library says **Changed**, and the file keeps its comments. Step 2: the old name is back and the mark is gone. Step 3: the row says **Error** with the line; after the reset the tools are back.
- [ ] Pass

### UAT-TLS-29 The roughing stepover in the Tools window

- **Preconditions:** A project open with a library in its `tools` folder that has a ball end mill with cutting data, and the Tools window open.
- **Steps:**
  1. Select the ball end mill. Type `1.8` in **Roughing stepover** and click **Save**. Look at the library file.
  2. Type `abc` in the field.
  3. Clear the field and click **Save**. Look at the file.
- **Expected:** Step 1: the field is marked in mm, and the file has `stepover_rough = 1.8` in the preset. Step 2: an error shows under the field and **Save** is refused. Step 3: the key is gone from the file, and **Stepover** is as it was.
- [ ] Pass
