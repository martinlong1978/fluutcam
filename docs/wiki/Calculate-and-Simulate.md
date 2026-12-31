# Calculate and simulate

**Calculating** works out the tool paths from your settings. **Simulating** cuts a virtual piece of stock with those paths, so you can see the result and catch mistakes before you cut real material.

## Calculate

Click **Calculate all** in the ribbon (the **Toolpaths** stage). **Calculate selected** calculates only the selected toolpath. FluutCAM calculates every toolpath that is not up to date, in machining order, on a background thread, so the window stays usable.

While it runs:

- the status bar shows a progress bar and "Calculating Parallel 1 (1 of 3)"; the bar moves while each toolpath calculates, not only between toolpaths;
- each toolpath's Browser icon shows a ring that fills;
- **Calculate all** and **Open** are greyed out, and **Cancel** is available;
- you can go on changing the project, and **Save** and **Save as** work.

When it ends the status bar says "Calculated 3 toolpaths". Each toolpath gets an icon:

| Icon | Meaning |
|---|---|
| Green filled circle | Calculated |
| Amber triangle outline | Calculated, with warnings: select it and read the messages |
| Red filled triangle | Could not be calculated: the toolpath is skipped, and the Messages tab says why |

The calculated paths are drawn over the model in the viewport. The selected toolpath is bright orange. Rapid moves, cutting moves, ramps and leads are drawn in different colours. A toolpath that is out of date keeps its old passes, drawn faded towards the background: they show where it went before the change, and are never posted or simulated.

![A calculated toolpath](images/calculated.png)

### Rotary toolpaths

On a rotary machine the tool moves in X and Z while the A axis turns the part. FluutCAM draws a rotary Setup's toolpath where it goes on the part: every move is turned back by its A angle about the rotary axis, so the path wraps round the model where it cuts. A turn of A is drawn as an arc round the axis, smooth to about a thousandth of the model's size, as the faces are. Rapids, links, plunges and leads are drawn the same way, in their own colours. Clicking the path selects the toolpath, and the selected one is bright orange, as for any toolpath.

![A rotary toolpath wrapped round the part](images/rotary-project.png)

To see the machine's own X and Z travel instead, turn on **Machine axes**: in the ribbon's **Show** group (Toolpaths and Simulate stages), in the menu **⋯** of the toolpath's inspector, on the toolpath's context menu in the Browser, or on the viewport's context menu. The path is then drawn as the machine moves, so a turn of A is only a point and the path looks like a row of lines above the part. Turn it off to go back.

![The same toolpath in machine axes](images/rotary-machine-axes.png)

The choice is for the window only: it is not saved in the project and changes no toolpath. It shows only for rotary Setups.

An indexed Setup's toolpaths are drawn on its model turned to the index angle, as before; they have no **Machine axes** choice.

A toolpath that is up to date is not calculated again. Changing a setting that alters the path marks the toolpath out of date (see [Add a toolpath](Add-a-Toolpath)). A toolpath that uses the stock left by earlier toolpaths (rest roughing, and links over the stock) is also out of date when one of those earlier toolpaths changes, and in a Setup with stock "from previous" when the parent Setup or its toolpaths change, for example the parent's index angle ([The stock it carries on](Setups-Stock-and-Zero#the-stock-it-carries-on)).

### Warnings and errors

A **warning** does not stop the calculation. The path is made, and you should check what the message says. An **error** stops that toolpath, and it has no path until you fix the cause. The messages are in the **Messages** tab, and next to the setting they are about in the inspector. A warning you can safely ignore, such as "bottom is below the stock bottom: the tool cuts the fixture" when you cut through to a spoilboard on purpose, stays until you change the setting.

![Messages after a calculation](images/messages.png)

[Diagnostics](Diagnostics) lists every message and what to do.

### The holder and the shank

Only the cutting part of a tool may touch the model or the stock. While it calculates, FluutCAM checks every move of every toolpath against the rest of the tool as the tool library describes it:

- the **holder**, from the tool's overall length (its stick-out) up, as a cylinder of the holder's diameter;
- a **shank** wider than the cutter, from the flute length up;
- the **cutter above its flute length**, which may touch a wall of the stock but not go into it (see below).

A shank as wide as the cutter touches every wall that the cutter has made. That is no collision: a pocket deeper than the flutes is cut to its walls at every level, as long as the **Step-down** is not more than the flutes. No step is left on the walls. Moves are left out only where the shank would go into the stock:

- a step deeper than the flutes, or a deep first cut into full stock;
- a wall that leans in further down, so that a lower level goes under the stock that an upper level left;
- stock that an earlier toolpath left on the wall (its **Stock to leave**, or a corner that a wider tool could not reach);
- a shank wider than the cutter: it goes into the walls, so it is kept clear of them.

The check covers the whole way of a move, not only its ends: it looks closer where the clearance is small, also while A turns the part under the holder.

A **Drill** toolpath is checked at the bottom of each hole. A hole that the holder or a wide shank does not allow is left out whole, with the warning `cam.collision.trimmed`; it is never drilled less deep. A hole that is only deeper than the flutes is drilled, with the warning `cam.drill.depth.flute`.

Each is checked against the model and against the stock: the stock block, cylinder or carried-on stock of the Setup, less what every earlier toolpath of the Setup cut (roughing, 2-D, finishing and rotary toolpaths alike) and what the toolpath's own earlier passes cut. Where the stock is above the model, a holder that clears the model can still meet the stock; once an earlier toolpath, or the toolpath's own upper levels, have cut that stock away, the holder can go down past it.

Where one of these would touch the model or the stock, the cutting moves there are left out. To get past the gap the tool lifts only as high as it needs: the lowest height from which the whole tool (the cutter, the part above its flutes, the shank and the holder) clears the model and the stock all the way across, plus the toolpath's **Safety distance**. It moves straight across at that height, comes down at the rapid rate to the safety distance above the material where the path is clear again (or only as far as the toolpath's own entries come down, where they stop closer to the material), and plunges back in. The stock counted is the stock as it is at that moment, after the toolpath's own earlier passes. Where no lower height clears, the tool goes up to the toolpath's clearance height, as before. In a rotary Setup the same happens at a radius, and A turns on the way across: the tool goes out only as far as the model and the stock reach under it near the gap, at the angles A turns through. A feature that stays on the far side of the part does not lift it, nor does one that leans out beside the tool and that the cutter, the shank and the holder all pass by. (A move that turns A by half a turn or more goes out as far as the stock reaches at any angle.) A link that would touch them is replaced in the same way.

On a dense finishing toolpath with many gaps this saves a lot of time: a parallel finish over the `dome` sample at 0.1 mm stepover with a holder 8 mm out had an estimated time of 54 minutes when every gap went up to the clearance height, and 19½ minutes now.

The toolpath then has a warning, `cam.collision.trimmed`, one per part, with what it would touch or go into (the model, the stock, or both), the places left out, and the stick-out or flute length that would clear them all, for example:

> the holder would touch the model and the stock in 44 places: 2053.2 mm of cutting moves were left out and linked round above the part, the first at (40.484, 22.526, -9.000); a stick-out (overall length) of at least 27.0 mm would clear it

For the cutter above its flutes and for a wide shank the warning says that material is left, and which flute length would cut it all:

> the tool above its flute length would go into the stock in 108 places: 1997.7 mm of cutting moves were left out and linked round above the part, the first at (61.374, 26.600, -3.950); material is left there because the flutes are too short: a flute length of at least 4.0 mm would clear it

When a quarter of the cutting or more is left out, a warning `cam.collision.mostly_left_out` comes first and says how much, why, and what to do, for example:

> 53 % of the cutting is left out, because the tool above its flute length would go into stock that is still there: clear the stock there first with a roughing toolpath, or use a tool with a flute length of at least 19.0 mm

This is common when a finishing toolpath along deep edges is the first toolpath of a Setup: the stock beside the edges still stands at its full height. When there are more than 1000 such gaps, the tool goes across every one of them at the top, to keep the calculation short.

The inspector of the toolpath shows the warning above its settings, and the amber triangle beside the toolpath in the Browser says the same when the pointer is on it.

Material is left where moves were left out. To cut it, use a tool that sticks out at least as far as the warning says (set its `overall_length`), or one with longer flutes, or reach that area from another Setup. A tool with enough stick-out gives exactly the same toolpath as one with no holder.

The check needs the tool's sizes: without an `overall_length` and a `holder` there is no holder to check, and without a `flute_length` there is no flute or shank check, and without a `shank_diameter` the shank counts as wide as the cutter. A warning names each such tool once, after **Calculate** and in the findings of **Simulate**, unless the size cannot matter ([Tools](Tools#what-a-tool-says)). **Simulate** checks the holder and shank against the stock as it is cut.

A touch is not a collision. Calculation and **Simulate** use the same tolerance, 0.001 mm: the holder, the shank or the cutter above its flutes may be level with the stock, or reach into it by no more than that. So where a trimmed cut ends with the holder level with the stock top, Simulate reports nothing. Anything deeper is reported.

For the cutter above its flutes, which is as wide as the cut, the tolerance to the side is 0.02 mm. That is for the rounding of the path from one level to the next. It does not add up over the levels: what the shank only touched is still there for the next level.

See [Known limits](Known-Limits) for what else it does not do.

### Cancel

Click **Cancel** (in the ribbon or the status bar) to stop. Every toolpath type stops part way through, within a moment, also while the stock that the toolpaths before it leave is worked out: the rotary types, the 3-D roughing types, the 3-D finishing types (Parallel, Contour, Scallop, Spiral, Steep and shallow, Horizontal) and the 2-D types, and the holder and shank check after each of them. The progress bar moves while each of them calculates: level by level, pass by pass, or along the passes for Parallel, Scallop and Spiral, whose passes can be very long. It never steps back, also when a scallop height adds levels to a Contour or Steep and shallow toolpath on the way. When the check runs, it fills the last tenth of the bar. The next toolpath does not start. The status bar says "Cancelled". Toolpaths that finished keep their paths; the one that was stopped and the rest stay not calculated.

**Cancel** always gives the window back. If the work has not stopped about 2 seconds after you click it, FluutCAM drops it: the status bar says "The job did not stop: it is dropped, with its result. You can go on working", and you can edit, save, calculate again, post and close as usual. Nothing that the dropped work makes later goes into the project, the kept toolpaths or a program. The same holds for **Simulate**, **Show fit** and **Post**. The dropped work can still use the processor and memory until you close FluutCAM: if the computer stays slow, save and start FluutCAM again. A job that does not stop is a fault; please report it, with the project.

## Simulate

Select a Setup, or a toolpath in it, and click **Simulate**. FluutCAM simulates that Setup: it starts from the Setup's stock and cuts it with the Setup's calculated toolpaths in order, using the real tool shape. Toolpaths of the Setup that are not up to date are calculated first. While it runs, one progress bar moves through each step: the toolpaths it calculates, the cut, the check against the model, and the stock shown at the end. **Cancel** stops it at any of these steps within a moment. When it ends the status bar says "Simulated: 0 findings", with the number of problems it found.

Then open the **Simulation** tab beside **Messages**.

The simulation is shown while the **Simulate** stage of the ribbon is open: the simulated stock, the tool, the colours of the stock and the mark of a finding. On every other stage the viewport shows the model with the toolpaths, so you can go on working on them. Go back to **Simulate** to see the simulation again, at the place where you left the playback; nothing is calculated again. A playback that was running waits there.

**Simulate** opens that stage from wherever you start it. So do **Play**, the steps, dragging along the slider or the timeline, and a click on a finding.

![The Simulation tab](images/simulated.png)

| Control | What it does |
|---|---|
| **Play** / **Pause** | Plays the cut at a steady speed |
| Slider | Drag to any moment of the program; the coloured bar under it shows which toolpath runs when |
| **Back**, **Forward** | Step one move, one pass or one toolpath, as chosen by **Step by** |
| **Step by**: Move, Pass, Toolpath | How far Back and Forward go |
| **Show stock** | Show the simulated stock instead of the model's faces. It is also in the ribbon's **Show** group (Simulate stage), on the viewport's context menu and in the command palette, and you can give it a key ([Keyboard shortcuts](Keyboard-Shortcuts)). From another stage it opens **Simulate** with the stock shown |
| **Colour**: Plain, Rest material, By toolpath | How the stock is coloured |

The [timeline](Interface-Tour#timeline) along the bottom of the window has the same playhead. Drag along its line to go to any moment of any Setup you have simulated; the Simulate stage opens, and dragging into another simulated Setup shows that one. A Setup that is not simulated yet is not simulated by dragging: click **Simulate** first.

The line of text says the resolution of the simulation ("Rays 0.2 mm") and the **rest**: how much material is left on the part above its surface, in mm³, and the largest amount in mm.

With **Colour: Rest material** the stock shows how close each place is to the model, with a legend: above tolerance (material left to cut), within tolerance, gouge (cut into the part), no part below, and not cut. **By toolpath** gives each toolpath its own colour, so you can see what cut what.

### Hide the toolpaths

The toolpaths are drawn over the stock. To look at the milled stock with no line over it, click **Show toolpaths** in the ribbon's **Show** group, beside **Show stock**. It hides every drawn path: rapids, cuts, ramps and leads. The stock, the tool of the playback, the stock outline, the work zero and the fixtures stay. Click it again to draw them. The switch is also on the viewport's context menu on every stage and in the command palette, and you can give it a key. It stays as you set it when you change the stage.

To hide single toolpaths, click the eye in front of a toolpath in the Browser, on any stage. The row's name is then greyed out, its eye is struck through and the inspector says that it is hidden. With the toolpath selected, **Hide toolpath** (**Show toolpath** when it is hidden), **Isolate** and **Show all** are also in the ribbon's **Visibility** group (on the Model, Toolpaths and Simulate stages), on the row's context menu and in the inspector's **⋯** menu. **Isolate** draws that toolpath alone. **Show all** shows every hidden toolpath and body, and switches **Show toolpaths** on.

While **Show toolpaths** is off, every eye is struck through. A click on one shows that toolpath alone: the switch comes on and the other eyes stay shut.

This changes the view only. A hidden toolpath is still calculated, simulated and posted, and hiding it is not an undo step and marks nothing out of date. It is not saved in the project. A hidden toolpath cannot be picked in the viewport. A click on a finding still goes to its place.

### Findings

Under the controls the **Findings** list names problems the simulation found. Click one to look at it in the viewport. When one toolpath has more than three findings of the same kind, they are one row with their number and the first segments, for example "Cuts above the flute length: Parallel 1, 213 places (segments 12, 40, 51, …)"; clicking it shows the first. The kinds are:

| Finding | Meaning |
|---|---|
| Gouge | The tool cuts into the part by the stated depth |
| Rapid through stock | A fast, non-cutting move goes through material |
| Holder touches the stock | The tool holder reaches into the material by more than 0.001 mm |
| Shank touches the stock | The part of the tool above the flutes reaches into the material by more than 0.001 mm |
| Cuts above the flute length | The cutter above its flutes goes into the stock, by more than 0.02 mm to the side: the cut is deeper than the flutes. Only touching a wall that the tool has cut is no finding |
| The tool meets the clamp, vise, chuck or tailstock | A move takes the tool, its shank or its holder into a fixture. These come first in the list |
| The part turns into the clamp or vise on the table | On a turn of A the stock, the part, a chuck or a fixture that turns meets a fixture that stands on the table ([Fixtures](Setups-Stock-and-Zero#fixtures)). An error when it happens in any case; a warning when it depends on something, which the message names |
| A fixture on the table reaches into the stock | The fixture is more than 0.1 mm inside the stock as it lies in the Setup |
| The tool meets a fixture of an earlier Setup | The earlier Setup is in the same program, and there is no stop to take the fixture off |

The simulation's other errors and warnings are in the list too, for example faces of the part that were not checked. Each names its Setup, and its toolpath when it belongs to one. One that has no place in the viewport cannot be clicked. The number in the status bar ("Simulated: 3 findings") counts everything in the list, every place of a grouped row included.

A tool with no holder, no flute length or no shank diameter is in the list once as a warning, because the simulation did not check that part of it.

"No findings" means none of these happened. It does not mean the program is safe: the simulation does not know your machine's limits, and it knows only the fixtures you gave the Setup. Add your vise and clamps in the **Fixtures** group of the Setup (see [Fixtures](Setups-Stock-and-Zero#fixtures)). Simulate then checks the cutter, the shank and the holder against them, over the whole length of every move, arcs, helices and drilling included ("The tool meets the clamp at ..."). The place named is where they first meet.

### Rotary Setups

A rotary Setup simulates like any other: select it and click **Simulate**. The stock is the Setup's cylinder, and every move turns it by its A angle, as the machine does.

- **Playback goes round the part.** The model and the stock stay still and the tool travels round them, on the toolpath as it is drawn wrapped round the part. A turn of A moves the tool round the stock.
- **Machine axes** moves the tool marker onto the machine-axes drawing of the path, so you can follow the X and Z travel. The stock does not turn with A in that view; turn **Machine axes** off to see the tool on the stock again.
- **Findings and rest** are checked all round the part, at every angle: a gouge or rest is measured along the radius, out from the rotary axis, and places in the Findings list are given on the part as it lies at A = 0. A slot or a flat between the top and a side is checked as well as one on top. Then every face of the model is checked for itself, whichever way it faces, so a gouge or rest beside the walls of a deep, narrow slot is found too. **Colour: Rest material** colours the stock by how far it is from the part along the radius.
- **Faces that were not checked are named.** When a face cannot be checked, the Findings list has a warning with the faces and the reason (`sim.face.unchecked` in [`fluut sim`](Command-Line)): no tool can reach them at any angle of A, they are outside the stock, they are too small or too thin, or their shape cannot be read.
- **The next Setup carries on.** A Setup based on the rotary one with stock "from previous", for example an indexed Setup for flats, starts from the stock the rotary Setup left, turned to its index angle.
- The chuck, tailstock and clamps of the Setup turn with A: a clamp that comes round under the tool during a turn is found.

### Setups that carry on

A Setup with stock "from previous" starts from the stock the Setup before it left, at any index angle. FluutCAM simulates the earlier Setup first when it has no simulation yet. So the rest, the gouges and the rapids of the new Setup are checked against the material that is really there.

- **A multiple of 90° on:** the simulated stock itself is turned. Nothing changes in it.
- **Any other angle:** the cuts of all the earlier Setups are made again in the turned stock, before the Setup's own cuts. The start stock is as exact as any simulation, and it holds at most 0.0004 mm more than the true cut, never less. It takes extra time, about two to three times as long as the earlier Setups took to simulate. The progress bar shows it and **Cancel** stops it.

### Limits

- The simulation is an approximation at the resolution it shows. Details smaller than that, such as very thin walls, can look different from the real cut.
- With the compensation `control` of a **2D contour** the machine moves the tool to the side of the path. The simulation has the tool there too, for the tool radius in the project. If you enter another radius at the machine, the cut is different, and the simulation does not show it.
- A simulation can take from a second to a minute for big programs. **Cancel** stops it, also while the final stock is drawn.

## Next

[Post G-code](Post-G-code)
