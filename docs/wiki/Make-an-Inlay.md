# Make an inlay

A **V inlay** is a shape in one material that fits into a sheet of another. A V tool cuts a pocket with sloped walls into the first sheet, and a plug with the same slope from the second. The plug is turned over, glued into the pocket, and what stands out is taken off. Sharp corners stay sharp, because both halves are cut with the same V tool.

You give one artwork and one set of numbers. FluutCAM calculates both halves from them and keeps them in step: when you change the drawing, a depth or the V tool, both are out of date.

> **What works now.** You make an inlay in the project file or with a [script](Scripting#inlays), and calculate, simulate and post it from the [command line](Command-Line). The window opens, calculates, simulates, posts and saves a project with an inlay and does not change the inlay, but it does not show it yet: there is no row in the Browser, no place to change its values and no picture of the plug before it is calculated. Do not look for a command for it in the ribbon.

## The numbers

![Cross-section of a V inlay](images/v-inlay.svg)

| Key | Meaning |
|---|---|
| `pocket_depth` | How deep the pocket is. There is no usual value, so you must give it. It must be less than the thickness of the sheet |
| `glue_gap` | The space between the floor of the pocket and the face of the plug, for the glue. 0.5 mm if you leave it out |
| `surface_gap` | The space that stays between the two sheets when they are glued together, so that you can saw them apart. 1 mm if you leave it out |
| `border` | How far the sheet is cleared round the plug. 10 mm if you leave it out |
| `tool` | The V tool. One for both halves |
| `clear_tools` | End mills that clear the floors, the largest first. Without one the V tool does it, which takes longer |

The plug is cut `pocket_depth` − `glue_gap` + `surface_gap` deep: 5.5 mm for a pocket of 5 mm with the usual gaps.

**How tight it fits.** There is no value for the fit. Walls with a slope always meet: a plug that is a little too large only stands a little higher, and takes that from the glue gap. A work zero that is 0.2 mm too high or too low does the same. So `glue_gap` is what you have in hand for all errors. Take more of it if you are not sure of your zero.

**A V tool with a flat tip** cannot cut a sharp inside corner. FluutCAM rounds the inside corners in both halves by the radius of the tip, and takes the ridges off the plug that would not fit. What is narrower than the tip is in neither half. The messages name these places.

## From a drawing to the finished inlay

1. **Draw or import the shape** in the window: [Draw shapes](Draw-Shapes) or [Place artwork](Place-Artwork). Put it on the Sheet that gets the pocket, where the pocket has to be.
2. **Add a second Sheet** for the plug, with the size and thickness of the other material. It needs no artwork.
3. **Save and close the project**, and add the inlay to the file with a text editor. The ids of the artwork, the Sheets and the tools are in the same file:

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
   plug         = { setup = "s2", anchor = "centre", at = [0, 0], turn = 0 }
   ```

   `anchor`, `at` and `turn` put the plug on its sheet as they do for [artwork](Setups-Stock-and-Zero#artwork-on-a-sheet). FluutCAM mirrors it for you. Or let a script do steps 1 to 3 (below).
4. **Calculate and simulate.** `fluut sim inlay.fluut` lists the toolpaths of both halves, simulates both Sheets, and puts the two results together as they will be glued:

   ```
   i1 "Star": the halves fit; glue gap 0.41 to 0.50 mm; between the sheets 0.95 to 1.00 mm; widest gap in a wall 0.11 mm; the simulation is exact to 0.20 mm
   ```

   If the halves do not fit, it says where, and the command ends with status 1. Read the warnings too: they name shapes that are too narrow.
5. **Post.** Make a program for each sheet, or one with a stop:
   - A script makes a program for one Sheet: `p.post(lid, "lid.ngc", …)`.
   - The window and `fluut post` make one program for all Setups. For that, put a [Manual NC](Toolpath-manual-nc) toolpath of the kind **Stop** at the start of the second Sheet, and write `after = "t1"` with its id into `plug`, so that the plug comes after it. Without the stop the program would cut the plug into the sheet that has the pocket, so posting stops with `setup.sheet.change`.
6. **Cut both sheets.** Set the work zero on the top of each sheet with care: an error of the height goes into the glue gap.
7. **Cut the plug out of its sheet**, through the floor that was cleared round it. Nothing of the sheet outside the border may stay on: it is as high as the plug, and would lie on the sheet with the pocket before the plug is in.
8. **Glue.** Put glue on the walls and the floor of the pocket. Turn the plug over, press it in, and clamp it. The two sheets do not touch: the surface gap stays between them.
9. **Take off what stands out** when the glue is dry: saw along the surface gap, then plane or sand, or use a **Face** toolpath.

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

The toolpaths of a half come at the start of its Sheet, or after the toolpath that `after` names. Face the sheet first, and write `after` with the id of the Face toolpath.

## When something is wrong

An error in the inlay stops **both** halves, so that you never cut one that has no partner. A half that is on no Sheet gives the warning `inlay.half.missing`. All messages are on the page [Diagnostics](Diagnostics#inlays-inlay).

## Limits

- The V tool must have the shape `v` in the tool library, with its angle, and a point or a flat tip. A tapered ball mill or a V tool with a round tip is refused.
- Only inlays with sloped walls. `kind = "straight"` is refused.
- The fit is calculated for a tool that has exactly the angle and the tip that the library says. Cut a small test piece in scrap first, and correct the tool if the plug stands too high.

## Next

[Post G-code](Post-G-code)
