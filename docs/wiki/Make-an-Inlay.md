# Make an inlay

A **V inlay** is a shape in one material that fits into a sheet of another. A V tool cuts a pocket with sloped walls into the first sheet, and a plug with the same slope from the second. The plug is turned over, glued into the pocket, and what stands out is taken off. Sharp corners stay sharp, because both halves are cut with the same V tool.

You give one artwork and one set of numbers. FluutCAM calculates both halves from them and keeps them in step: when you change the drawing, a depth or the V tool, both are out of date.

## In the window

![A V inlay in the window: a row for each half in the Browser, the plug on its Sheet, and the values of the pair](images/inlay-plug.png)

1. **Draw or import the shape**: [Draw shapes](Draw-Shapes) or [Place artwork](Place-Artwork). Put it on the Sheet that gets the pocket, where the pocket has to be. Each line must end where it starts.
2. **Add a second Sheet** for the plug (**New Sheet**, under **Setup**), with the size and thickness of the other material. It needs no artwork. You can leave this out: step 3 offers a new Sheet like the one of the pocket.
3. **Make the inlay.** Select the artwork and choose **V inlay**: it is in the ribbon under **Toolpaths**, beside **Engrave**, in the menu of the artwork, and in the command palette. With one other Sheet in the project the inlay is made at once. Otherwise a window opens. It says what is missing, follows what you select, and asks which Sheet the plug is cut from. Each selected artwork becomes an inlay, and **Undo** takes all of it back in one step, a new Sheet too.
4. **Type the depth of the pocket** in the inspector. It is the only value that you must give. The others are in [The numbers](#the-numbers).
5. **Put the plug in its place.** It is drawn on its Sheet, mirrored, before anything is calculated. In the [2D view](2D-View) click it and drag it, or turn it with its handle. The inspector has the same values as numbers, under **The plug only**. The plug always has the size of the pocket, so it has no handles for a size.
6. **Calculate, then look at the fit**: [Show fit](#show-fit) simulates both halves and puts them together.

### The two halves

Each half is a row on its own Sheet: **Star: Pocket** and **Star: Plug**, with their own icons. When you select one, the other is marked too, and **Other half** in its menu goes there.

- The inspector shows **the same values** from both halves. What belongs to one half only (its Sheet, whether it is in the program, the place of the plug) is under **The pocket only** and **The plug only**.
- **Move** a row to set when the half is cut: up and down, or by dragging it. Drag it to another Sheet to cut it there.
- **Rename** gives the inlay another name, so both rows get it. **Duplicate** copies the pair. **Disable** leaves one half out of the program.
- **Delete** asks what you mean: both halves, or only take this one off its Sheet. A half on no Sheet is in the Browser under **Model**. Choose a Sheet for it in the inspector.
- When you delete artwork that an inlay has its shape from, FluutCAM names the inlay and asks first.

### Show fit

![Show fit: the joint cut through, with the pocket, the plug, the glue gap and the numbers](images/inlay-fit.png)

**Show fit** is under **Simulate** in the ribbon and in the menu of each half. **Simulate both halves** does what is still to do. For a large drawing it takes a moment to put the halves together: the window shows how far it is, and **Cancel** stops it. Then the window shows the plug in the pocket, as they will be glued:

- **The joint cut through**: the pocket below, the plug above it, and the glue gap between them. The dashed line is the surface of the sheet with the pocket. What overlaps is red. Depths are drawn larger than widths; the picture says by how much. Point at a place to read the gap there.
- **The joint from above** shows where the cut is. Click or drag there, or use the slider. **Cut along X** and **Cut along Y** turn the cut.
- **The smallest and the largest gap**: over the floor (the glue gap), between the two sheets, and at the walls. A number below 0 is an overlap. The simulation has an error of its own, which stands below: only an overlap larger than that counts.

When you change a value, a tool or the drawing, the window says that the fit is out of date until you simulate again. It never shows a fit for old values.

## The numbers

![Cross-section of a V inlay](images/v-inlay.svg)

| In the inspector | Key | Meaning |
|---|---|---|
| **Pocket depth** | `pocket_depth` | How deep the pocket is. There is no usual value, so you must give it. It must be less than the thickness of the sheet |
| **Glue gap** | `glue_gap` | The space between the floor of the pocket and the face of the plug, for the glue. 0.5 mm if you leave it out |
| **Surface gap** | `surface_gap` | The space that stays between the two sheets when they are glued together, so that you can saw them apart. 1 mm if you leave it out |
| **Cleared border** | `border` | How far the sheet is cleared round the plug. 10 mm if you leave it out |
| **Tools of both halves** | `tool` | The V tool. One for both halves |
| **Tools of both halves** | `clear_tools` | End mills that clear the floors, the largest first. Without one the V tool does it, which takes longer |

The plug is cut `pocket_depth` − `glue_gap` + `surface_gap` deep: 5.5 mm for a pocket of 5 mm with the usual gaps.

**How tight it fits.** There is no value for the fit. Walls with a slope always meet: a plug that is a little too large only stands a little higher, and takes that from the glue gap. A work zero that is 0.2 mm too high or too low does the same. So `glue_gap` is what you have in hand for all errors. Take more of it if you are not sure of your zero.

**A V tool with a flat tip** cannot cut a sharp inside corner. FluutCAM rounds the inside corners in both halves by the radius of the tip, and takes the ridges off the plug that would not fit. What is narrower than the tip is in neither half. The messages name these places.

## From the program to the finished inlay

1. **Check the fit** with [Show fit](#show-fit), or on the command line. `fluut sim inlay.fluut` lists the toolpaths of both halves, simulates both Sheets, and puts the two results together as they will be glued:

   ```
   i1 "Star": the halves fit; glue gap 0.41 to 0.50 mm; between the sheets 0.95 to 1.00 mm; widest gap in a wall 0.11 mm; the simulation is exact to 0.20 mm
   ```

   If the halves do not fit, it says where, and the command ends with status 1. Read the warnings too: they name shapes that are too narrow.
2. **Post.** Make a program for each sheet, or one with a stop:
   - A script makes a program for one Sheet: `p.post(lid, "lid.ngc", …)`.
   - The window and `fluut post` make one program for all Setups. For that, put a [Manual NC](Toolpath-manual-nc) toolpath of the kind **Stop** at the start of the second Sheet, above the plug. Without the stop the program would cut the plug into the sheet that has the pocket, so posting stops with `setup.sheet.change`.
3. **Cut both sheets.** Set the work zero on the top of each sheet with care: an error of the height goes into the glue gap.
4. **Cut the plug out of its sheet**, through the floor that was cleared round it. Nothing of the sheet outside the border may stay on: it is as high as the plug, and would lie on the sheet with the pocket before the plug is in.
5. **Glue.** Put glue on the walls and the floor of the pocket. Turn the plug over, press it in, and clamp it. The two sheets do not touch: the surface gap stays between them.
6. **Take off what stands out** when the glue is dry: saw along the surface gap, then plane or sand, or use a **Face** toolpath.

## In the project file

The window writes this into the project, and you can edit it there while the project is closed:

```toml
[[inlay]]
id           = "i1"
name         = "Star"
kind         = "v"
artwork      = "a1"
tool         = "fluut/starter#vbit-60"
pocket_depth = 5
glue_gap     = 0.5
surface_gap  = 1
border       = 10
clear_tools  = ["fluut/starter#flat-6"]
pocket       = { setup = "s1" }
plug         = { setup = "s2", after = "t1", anchor = "centre", at = [0, 0], turn = 0 }
```

`anchor`, `at` and `turn` put the plug on its sheet as they do for [artwork](Setups-Stock-and-Zero#artwork-on-a-sheet). `after` names the toolpath that a half comes after.

## With a script

This script makes a star inlay in a project that has a machine, and writes a program for each sheet. It is also the project `inlay` of the [test projects](UAT).

```
// A star for a lid, and the plug that fits in it.
let p = fluut.project;
let lid = p.add_setup(#{
    name: "Lid", kind: "sheet", material: "MDF",
    sheet: #{ width: 120, length: 100, thickness: 9 },
});
let contrast = p.add_setup(#{
    name: "Contrast", kind: "sheet", material: "MDF",
    sheet: #{ width: 100, length: 100, thickness: 9 },
});
let star = p.add_artwork(#{ name: "Star", kind: "star", points: 5, diameter: 60, inner: 30 });
// The pocket is where the artwork lies on its sheet. The plug has a place of
// its own.
lid.place(star, #{ anchor: "centre", at: [0, 0] });
let inlay = p.add_inlay(#{
    name: "Star", artwork: star, tool: "fluut/starter#vbit-60",
    pocket_depth: 5, glue_gap: 0.5, surface_gap: 1, border: 10,
    clear_tools: ["fluut/starter#flat-6"],
    pocket: lid,
    plug: #{ setup: contrast.id, anchor: "centre", at: [0, 0] },
});
let report = inlay.calculate();
print(`${inlay.name}: ${report.state}`);
for d in report.diagnostics { print(d.message); }
// A program for each sheet.
p.post(lid, "lid.ngc", #{ post: "fluut/linuxcnc" });
p.post(contrast, "contrast.ngc", #{ post: "fluut/linuxcnc" });
p.save();
```

Run it with `fluut run inlay.rhai lid.fluut -- lid.ngc contrast.ngc`. See [Scripting](Scripting#inlays) for all that an inlay has.

## Both halves on one Sheet

`pocket` and `plug` can name the same Setup. The plug needs its border free round it. If the two would cut into each other you get the error `inlay.overlap`, with the place.

## The order

The toolpaths of a half are cut where its row is on the Sheet. A new inlay comes after the toolpaths that are there. If you face the sheet, the **Face** toolpath has to be above the half. In the file, `after` names the toolpath before the half; without it the half is the first.

## When something is wrong

An error in the inlay stops **both** halves, so that you never cut one that has no partner. A half that is on no Sheet gives the warning `inlay.half.missing`. All messages are on the page [Diagnostics](Diagnostics#inlays-inlay).

## Limits

- The V tool must have the shape `v` in the tool library, with its angle, and a point or a flat tip. A tapered ball mill or a V tool with a round tip is refused.
- Only inlays with sloped walls. `kind = "straight"` is refused.
- The fit is calculated for a tool that has exactly the angle and the tip that the library says. Cut a small test piece in scrap first, and correct the tool if the plug stands too high.

## Next

[Post G-code](Post-G-code)
