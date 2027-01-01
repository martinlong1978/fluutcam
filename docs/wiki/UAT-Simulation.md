# UAT: Simulation

Tests of simulating a calculated Setup, the playback controls, the colours, the findings and the timeline. Part of the [user acceptance tests](UAT). Test files: the `block`, `ridge`, `dome`, `flipside` and `shaft` projects. These tests need the 3-D viewport; if the viewport is off, run only UAT-SIM-08 and UAT-SIM-09.

---

### UAT-SIM-01 Simulate a calculated Setup

- **Preconditions:** `block` open and calculated (UAT-TP-17 or click **Calculate all**).
- **Steps:**
  1. Select the Setup "Top".
  2. In the **Simulate** stage click **Simulate**.
  3. Open the **Simulation** tab beside **Messages**.
- **Expected:** The status bar shows a progress bar while it runs, then "Simulated: N findings" (N may be 0). The Simulation tab shows the controls, a slider, and the text "Rays 0.2 mm" with the rest figures. The viewport shows the stock cut by the toolpaths.

![The Simulation tab](images/simulated.png)

- [ ] Pass

### UAT-SIM-02 Simulate before calculating

- **Preconditions:** `block` open, no toolpath calculated.
- **Steps:**
  1. Select "Top" and click **Simulate**.
- **Expected:** FluutCAM refuses with a message that the toolpaths must be calculated first. The status bar turns red and nothing is simulated. After **Calculate all** the same click works.
- [ ] Pass

### UAT-SIM-03 Play and pause

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. Click **Play**.
  2. Wait two seconds, then click **Pause**.
- **Expected:** While playing, the slider moves and the stock in the viewport is cut away as the tool moves. The tool is drawn. After **Pause** the picture and the slider stop.
- [ ] Pass

### UAT-SIM-04 The slider

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. Drag the slider to the middle, then to the end, then to the start.
- **Expected:** The stock shows the cut at each moment: untouched at the start, part cut in the middle, finished at the end. The coloured bar under the slider shows which toolpath runs at each point.
- [ ] Pass

### UAT-SIM-05 Step by move, pass and toolpath

- **Preconditions:** UAT-SIM-01 done, playback at the start.
- **Steps:**
  1. Set **Step by** to **Move**. Click **Forward** three times, then **Back** once.
  2. Set **Step by** to **Pass** and click **Forward**.
  3. Set **Step by** to **Toolpath** and click **Forward**.
- **Expected:** Each click moves the program one move, one pass or one toolpath. **Back** goes the other way. The slider follows.
- [ ] Pass

### UAT-SIM-06 Colour modes

- **Preconditions:** UAT-SIM-01 done, playback at the end.
- **Steps:**
  1. Set **Colour** to **Plain**, then **Rest material**, then **By toolpath**.
- **Expected:** Plain shows one colour. Rest material colours places by how close they are to the model, with a legend (above tolerance, within tolerance, gouge, no part below, not cut). By toolpath gives each toolpath its own colour.
- [ ] Pass

### UAT-SIM-07 Show stock off

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. Untick **Show stock**.
- **Expected:** The simulated stock is hidden and the model's own faces show. Tick it again to bring the stock back.
- [ ] Pass

### UAT-SIM-08 A rotary Setup simulates

- **Preconditions:** `shaft/shaft.fluut` open and calculated.
- **Steps:**
  1. Select the Setup "Turn" and click **Simulate**. Watch the progress bar.
  2. Open the Simulation tab when it ends.
- **Expected:** The bar moves through the cut and the check and does not stop at 100% for long. The status bar says "Simulated: N findings" (no gouge, holder or rapid findings on this project; flute length warnings are allowed). The stock shows as a turned shaft: the round and square sections and the small diameter are cut, with the roughing's 0.3 mm left where the finishes do not reach. The line of text gives the rays and the rest on the part.
- [ ] Pass

### UAT-SIM-09 Cancel a simulation

- **Preconditions:** `dome` open and calculated.
- **Steps:**
  1. Select its Setup and click **Simulate**.
  2. Click **Cancel** at once.
- **Expected:** If the simulation was still running, the status bar says "Cancelled" and the Simulation tab holds no result (or the previous one). If it had already finished, record that and repeat with a bigger part.
- [ ] Pass

### UAT-SIM-10 Findings

- **Preconditions:** A project whose simulation reports findings. If you have none, edit a copy of `block`: in the project file lower the depth of a toolpath below the stock, so the tool meets the table, then calculate and simulate.
- **Steps:**
  1. Simulate the Setup.
  2. Open the **Findings** list in the Simulation tab. Click one finding.
- **Expected:** The list names each finding with its kind (for example Gouge or Rapid through stock) and a depth or place. More than three findings of one kind on one toolpath are one row with their number (see UAT-SIM-16). Clicking one moves the view to it. The status bar number is the number of findings, a grouped row counting its places. If the project has no findings, the list says "No findings."
- [ ] Pass

### UAT-SIM-11 Simulate a Setup that was changed

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. Change a path-changing setting of a toolpath, and calculate again.
  2. Look at the Simulation tab.
- **Expected:** The simulation is dropped when the toolpaths of the Setup change: the Simulation tab says "Simulate the Setup to see its stock and findings." Before you calculate, the toolpath shows the out-of-date mark and **Simulate** is refused (calculate first). After calculating and clicking **Simulate** again the tab shows the new cut.
- [ ] Pass

### UAT-SIM-12 Two Setups

- **Preconditions:** `flipside` open and calculated.
- **Steps:**
  1. Select the first Setup and click **Simulate**. Note the result.
  2. Select the second Setup and click **Simulate**.
- **Expected:** Each simulation shows only that Setup's toolpaths. The second starts from the stock the first Setup left, since it is based on the first. The two results differ.
- [ ] Pass

### UAT-SIM-13 A toolpath that meets a fixture

- **Preconditions:** A copy of `flipside`, closed in FluutCAM. Add `fixtures = [{ kind = "clamp", min = [0, -30, -9], max = [90, 30, 9] }]` under the `zero` line of Setup `s1`. Open it and calculate all.
- **Steps:**
  1. Select Setup `s1` and click **Simulate**.
  2. Look at the **Findings** list in the Simulation tab. Click the first row.
- **Expected:** The first rows of the list are red and name the Setup and the toolpath: "Setup "Top", toolpath "Top pocket": the tool meets the clamp at ...", one for each toolpath of `s1` that meets the clamp. The status bar counts them with the other findings. The click moves the view to the place the row gives. With the clamp moved out of the way (`min = [300, -60, -5], max = [320, 60, 5]`) no row names the clamp.
- [ ] Pass

### UAT-SIM-14 A tool with a holder but no overall length

- **Preconditions:** A copy of `flipside` with `holder = { diameter = 20, length = 40 }` added to the tool `flat-6` in `tools/shop.toml`, and no `overall_length`. Calculate all.
- **Steps:**
  1. Look at the Messages tab, and then simulate Setup `s1`.
- **Expected:** One warning `cam.tool.length_missing` for the tool (not one per toolpath), saying that the holder cannot be placed without the overall length and is not checked. The simulation shows the same warning once. Add `overall_length = 60` and the warnings go.
- [ ] Pass

### UAT-SIM-15 An indexed Setup based on a rotary one: progress and Cancel

- **Preconditions:** A copy of `shaft`, closed in FluutCAM. At the end of `shaft.fluut` add an indexed Setup based on the rotary Setup "Turn", with one Parallel toolpath:

  ```toml
  [[setup]]
  id          = "s2"
  name        = "Side"
  based_on    = "s1"
  kind        = "indexed"
  index_angle = { mode = "absolute", value = 270 }
  stock       = { kind = "from_previous" }

    [[setup.toolpath]]
    id   = "t9"
    name = "Parallel side"
    type = "parallel"
    tool = "shop#ball-6"

      [setup.toolpath.passes]
      stepover = 1
  ```

  Open the copy.
- **Steps:**
  1. Select the Setup "Side" and click **Simulate**. Watch the progress bar.
  2. Change the stepover of "Parallel side" to 0.3 mm, click **Simulate** again, and click **Cancel** while the bar moves.
- **Expected:** In step 1 the bar fills from left to right while the toolpath calculates, the stock is cut and checked, and the final stock is drawn; it does not stop at 100% for a long time. The status bar then says "Simulated: N findings", and the stock shows in the viewport. In step 2 the status bar says "Cancelled" within about a second, whichever step was running, and the window stays responsive. If the simulation finished before you could click, record that and repeat with a stepover of 0.1 mm. The Setup "Turn" is simulated first, and "Side" starts from the stock it left: the turned shaft, not the full cylinder, and no `sim.stock.full` warning.
- [ ] Pass

### UAT-SIM-16 Many findings of one kind are one row

- **Preconditions:** A copy of `flipside`, closed in FluutCAM, with the `flute_length` of the tool `flat-6` in `tools/shop.toml` set to 2. Open it and calculate all.
- **Steps:**
  1. Simulate the first Setup and open the **Findings** list.
  2. Click the row "Cuts above the flute length".
- **Expected:** Each toolpath with more than three such findings has one row, "Cuts above the flute length: <toolpath>, N places (segments a, b, c, …)", not one row per segment. Clicking it moves the view to the first place. The status bar says "Simulated: M findings", the sum of the places. `fluut sim` on the same project prints one warning per toolpath, with the number of places and the first three.
- [ ] Pass

### UAT-SIM-17 Rotary playback goes round the part

- **Preconditions:** UAT-SIM-08 done, **Machine axes** off.
- **Steps:**
  1. Move the slider into "Rotary rough", then click **Play**.
  2. Step forward by **Move** a few times while a turn of A runs.
- **Expected:** The model and the stock stay still. The orange tool marker travels on the drawn toolpath, round the part, and the stock is cut behind it all round, not only on top. A full turn of A takes the marker once round the shaft.
- [ ] Pass

### UAT-SIM-18 Machine axes during a rotary simulation

- **Preconditions:** UAT-SIM-17 done, the slider part way through a toolpath.
- **Steps:**
  1. Turn on **Machine axes** (ribbon **Show** group, the menu **⋯** of the toolpath's inspector, or the viewport's context menu).
  2. Move the slider a little; then turn **Machine axes** off.
- **Expected:** With it on, the tool marker sits on the machine-axes drawing of the path (above the part, moving in X and Z only) and the stock does not turn. With it off, the marker is back on the wrapped path, on the stock. All three places show the same toggle state.
- [ ] Pass

### UAT-SIM-19 Rest colours of a rotary stock

- **Preconditions:** UAT-SIM-08 done, the slider at the end.
- **Steps:**
  1. Set **Colour** to **Rest material**. Orbit the view all round the shaft.
  2. Click any finding in the **Findings** list, if there is one.
- **Expected:** The colours are the same all round the shaft, not only on top: within tolerance on the finished large diameter, square and small diameter, with thin rings or stripes above tolerance where the ball leaves scallops between its passes; above tolerance where only the roughing passed (it leaves 0.3 mm); no gouge colour. The stock beyond the ends of the part has the "no part" colour. A finding, if any, moves the view to a place on the part's surface.
- [ ] Pass

### UAT-SIM-20 A clamp that comes round under the tool

- **Preconditions:** A copy of `shaft`, closed in FluutCAM. Add `fixtures = [{ kind = "clamp", min = [10, -3, -22], max = [12, 3, -20] }]` under the `clearance` line of Setup `s1`. Open it and calculate all.
- **Steps:**
  1. Simulate the Setup "Turn" and look at the **Findings** list. Click the row that names the clamp.
  2. Move the clamp out of reach (`min = [-20, -3, -22], max = [-15, 3, -20]`), open again, calculate and simulate.
- **Expected:** In step 1 the first row is "Setup "Turn", toolpath "Rotary rough": the tool meets the clamp at ...": the clamp is under the part at A = 0 and comes up under the tool during a turn. The click moves the view to a place under the part, near the clamp, and not to the top. In step 2 no row names the clamp.
- [ ] Pass

### UAT-SIM-21 Cancel a rotary simulation

- **Preconditions:** A copy of `shaft` with `advance = 0.2` for "Small diameter" and `stepover_x = 0.5` for "Large diameter". Open and calculate all.
- **Steps:**
  1. Simulate the Setup "Turn" and click **Cancel** while the bar moves.
  2. Simulate it again and let it finish.
- **Expected:** In step 1 the status bar says "Cancelled" within about a second and the window stays responsive. In step 2 the simulation runs to the end with the bar moving, and the stock shows.
- [ ] Pass

### UAT-SIM-22 Rest on a curved part

- **Preconditions:** `dome` open. Click **Calculate all**.
- **Steps:**
  1. Select the Setup "Top" and click **Simulate**.
  2. In the Simulation tab, set **Colour** to **Rest material** and look at the dome from above.
- **Expected:** Step 1: the rest on the part is about 300 mm³, and the largest is under 3 mm, not the dome's full height (about 28 mm). Step 2: the dome is within tolerance or a little above it where the passes leave scallops. No stripe of "no part below" or deep rest runs across the dome, for example along its centre line at X 45.
- [ ] Pass

### UAT-SIM-23 A gouge between the top and a side of a rotary part

- **Preconditions:** A copy of `shaft`, closed in FluutCAM. In `shaft.fluut`, under `stepover_deg = 10` of "Square finish", add `a_start_deg = 40`, `a_end_deg = 50` and `stock_to_leave = -0.3`. Open it and calculate all.
- **Steps:**
  1. Select the Setup "Turn", click **Simulate** and open the **Findings** list.
  2. Click the gouge row of "Square finish".
  3. Set **Colour** to **Rest material** and turn the view to look at the square section halfway between its top and its side.
- **Expected:** Step 1: an error `sim.gouge` on "Square finish", "gouges the part by up to" about 0.3 to 0.35 mm, at places whose Y and Z are about equal. Step 2: the view moves to a place on the square section about halfway round between the top and the side (A about 45°), not on the top or on a side. Step 3: a band in the gouge colour runs along the square section there; elsewhere the square section looks as in UAT-SIM-19.
- [ ] Pass

### UAT-SIM-24 The timeline shows the program

- **Preconditions:** `flipside` open, nothing calculated, the window at least 900 points high.
- **Steps:**
  1. Look at the strip along the bottom of the window.
  2. Click **Calculate all** and wait for it to end.
  3. Hover each toolpath on the strip, the round "A" markers on the line, and the totals at the left.
  4. Change **Stepover** of "Window, top half" in the inspector. Then disable "Top pocket" from its menu in the Browser.
  5. Switch to the light theme and back.
- **Expected:** Step 1: two Setups, "Top · A0°" and "Bottom · A180°", with two toolpaths each, in the Browser's order and with the same marks as there; the totals say "No time yet". Step 2: the marks turn as in the Browser, the clips get widths by their times, and the totals show a time and a length in mm. Step 3: tooltips with the full name, type, tool, state, time and length; "Index move to A180°"; and cutting and rapid length. Step 4: the changed toolpath is an amber outline with the Browser's amber ring, the toolpaths after it have the same marks as in the Browser, and the totals end in "+"; the disabled one has the slashed circle. Step 5: everything on the strip is readable in both themes, and no text runs out of its clip.
- [ ] Pass

### UAT-SIM-25 Select and open menus on the timeline

- **Preconditions:** `block` open.
- **Steps:**
  1. Click "Pocket floor raster" on the timeline.
  2. Right-click "Cut out" on the timeline, then right-click it in the Browser.
  3. On the timeline's menu of "Cut out" choose **Disable**, then press **Ctrl+Z**.
  4. Right-click the Setup bar "Top".
- **Expected:** Step 1 selects the toolpath in the Browser, the inspector and the viewport. Step 2: both menus have the same entries. Step 3: "Cut out" is disabled in both places, and one undo brings it back. Step 4: the Setup's menu, as in the Browser.
- [ ] Pass

### UAT-SIM-26 Scrub a simulation from the timeline

- **Preconditions:** `flipside` open and calculated. Both Setups simulated: select "Top" and click **Simulate**, then the same for "Bottom".
- **Steps:**
  1. On the **Simulate** stage, open the **Simulation** tab. Drag along the line of the timeline inside "Bottom".
  2. Drag on from "Bottom" into "Top".
  3. Move the slider of the Simulation tab, click **Step back**, then **Play**.
- **Expected:** Step 1: the stock and the tool in the viewport follow the drag, and the slider moves with the playhead. Step 2: the view changes to "Top" with its own stock, without a new simulation. Step 3: the playhead of the timeline moves with each of them. The time at the left of the strip counts from the start of the program, so in "Bottom" it is larger than the time in the Simulation tab by the time of "Top".
- [ ] Pass

### UAT-SIM-27 Scrub without a simulation

- **Preconditions:** `block` open and calculated, not simulated.
- **Steps:**
  1. On the **Toolpaths** stage, drag along the line of the timeline from one end to the other.
  2. Do the same on the **Simulate** stage.
- **Expected:** The toolpath under the playhead is selected as you go: bright in the viewport, and marked in the Browser and on the timeline. The status bar shows no job, and no stock appears.
- [ ] Pass

### UAT-SIM-28 Fold the timeline

- **Preconditions:** `block` open, a window that keeps settings between runs.
- **Steps:**
  1. Click the arrow beside **Timeline**. Then click the arrow again.
  2. On the **Simulate** stage click **Timeline** in the **Show** group.
  3. Press **Ctrl+K**, type `timeline` and press Enter. Do it once more.
  4. Close FluutCAM and start it again with a project.
  5. Open the timeline. Make the window very low (about 600 points), then high again.
- **Expected:** Steps 1 to 3: the strip changes between the whole strip and one line with the time and the length, and the viewport gets the room. The ribbon button is pressed while the whole strip shows. Step 4: it is still folded. Step 5: in the low window the strip is one line, its arrow and the command are greyed out, and the tooltip says the window is too low; with the height the strip comes back.
- [ ] Pass

### UAT-SIM-29 A long program on the timeline

- **Preconditions:** `block` open and calculated. Duplicate "Pocket floor raster" about 60 times (right-click, **Duplicate**) and click **Calculate all**.
- **Steps:**
  1. Turn the mouse wheel over the timeline.
  2. Select the last toolpath in the Browser.
  3. Hover some of the narrow clips. Drag along the line.
- **Expected:** Step 1: the strip scrolls sideways; every clip shows its mark. Step 2: the strip scrolls to the selected clip. Step 3: tooltips give the full names, and the window stays smooth while you drag.
- [ ] Pass

### UAT-SIM-30 A Setup at 45 degrees starts from the stock left

- **Preconditions:** UAT-SET-86 done: "Top" at 0° and a Setup based on it at 45°, both with a **3D pocket**, everything calculated.
- **Steps:**
  1. Select the Setup at 45° and click **Simulate**, without simulating "Top" first.
  2. Drag the slider to the start and look at the stock from all sides.
  3. Play the simulation. Then set **Colour** to **Rest material**.
  4. Change the index angle to `30`, calculate, and click **Simulate**. Click **Cancel** while the progress bar moves, then click **Simulate** again.
- **Expected:** Step 1: "Top" is simulated first, then the Setup at 45°. No message says that it starts from its full stock. Step 2: the stock has the shape "Top" left, with its pocket and its cut sides, turned by 45°; it is not a full block. Step 3: the tool cuts only what "Top" left, and the Findings list has no "Rapid through stock". Step 4: **Cancel** stops the simulation within about a second, and the second run finishes with the stock turned by 30°.
- [ ] Pass

### UAT-SIM-31 The middle of an arc meets a clamp

- **Preconditions:** A copy of `flipside`. Add `fixtures = [{ kind = "clamp", min = [26, 3, 0], max = [27, 4, 8.7] }]` under the `zero` line of Setup `s1`. Open it and calculate all.
- **Steps:**
  1. Simulate Setup `s1` and look at the **Findings** list and the status bar.
  2. Close the project, change the clamp to `min = [26, 23, 0], max = [27, 24, 8.7]`, open it and simulate again.
- **Expected:** Step 1: the list has the row "Setup "Top", toolpath "Top pocket": the tool meets the clamp at ...", which ends with "segment 2", and the status bar says "Simulated: 1 findings". Segment 2 is the first turn of the helix the tool goes in on. It starts and ends at Y -0.6, away from the clamp; only its middle meets it. Step 2: "No findings."
- [ ] Pass

### UAT-SIM-32 A gouge beside the wall of a deep slot

- **Preconditions:** A model of a round bar, Ø20 and 40 mm long, with a slot along its whole length, 4 mm wide, its floor 5 mm from the axis, halfway between the top and a side (45°). A rotary Setup on its axis with a stock of radius 10, a **Rotary roughing** or an engraving along the slot with an Ø4 flat tool to the floor, everything calculated.
- **Steps:**
  1. Simulate the Setup.
  2. Add a cut along the slot with an Ø0.8 flat tool, 1.5 mm to one side of the slot's middle and 0.3 mm below its floor. Calculate and simulate.
  3. Click the finding.
- **Expected:** Step 1: no gouge. Step 2: a gouge of about 0.3 mm on the new toolpath. Step 3: the view goes to the floor of the slot, beside its wall.
- [ ] Pass

### UAT-SIM-33 Faces that were not checked are named

- **Preconditions:** A copy of `shaft`, with `length = 50` instead of `length = 82` in the `stock` line of its Setup. Open it and calculate all.
- **Steps:**
  1. Simulate the Setup "Turn" and look at the **Findings** list. Click the row about the faces.
  2. Set the length back to `82`, calculate and simulate again.
- **Expected:** Step 1: the list has the warning "Setup "Turn": 2 of the part's 12 faces are not checked for gouges and rest; they are outside the stock: f-354.2, f-354.11". The click does nothing: the warning has no one place. Step 2: no such row.
- [ ] Pass

### UAT-SIM-36 The toolpaths go over a clamp between their cuts

- **Preconditions:** A copy of `holes`, closed in FluutCAM. Add `fixtures = [{ kind = "clamp", min = [5, 22, -5], max = [25, 28, 20] }]` under the `kind` line of its Setup. Open it and calculate all.
- **Steps:**
  1. Look at "Drill 5 mm" in the viewport from the side.
  2. Look at the warnings of the toolpaths.
  3. Simulate the Setup.
  4. Post it, and look at "Drill 5 mm" in the program.
  5. Change **Max Z** of the clamp to `5`, and calculate all.
- **Expected:** Step 1: between the first two holes the tool goes straight up, over the clamp and straight down. Step 2: every toolpath has a warning that the clearance height (Z 10) is not above the fixtures, whose top is at Z 20, and says the height it starts and ends at instead (`cam.fixture.clearance`). Step 3: no row names the clamp. Step 4: the drilling cycle ends with `G80` before the clamp, a `G0 Z` of 21 or more follows, and the cycle starts again at the next hole. Step 5: the warnings are gone.
- [ ] Pass

### UAT-SIM-37 A cut that runs into a vise

- **Preconditions:** A copy of `block` open. Add a vise to its Setup (UAT-SET-90) and calculate all.
- **Steps:**
  1. Look at the marks of the toolpaths in the Browser and at the Messages.
  2. Click **Simulate**, look at the **Findings** and click the row about the vise.
  3. Take the toolpath "Cut out" out with **Disable**, and simulate again.
- **Expected:** Step 1: "Cut out", which cuts round the part down to the bottom of the stock, has the warning "the tool meets the vise at …: only the moves between cuts go over a fixture" (`cam.fixture.cut`). The two pocket toolpaths have none. Step 2: the first row is an error that names "Cut out" and the vise; the click goes to the place. Step 3: no row names the vise.
- [ ] Pass

### UAT-SIM-38 The holder meets a tall clamp

- **Preconditions:** A copy of `block` open. In the Tools window give the 6 mm flat tool an overall length of 30 and a holder 40 wide and 30 long.
- **Steps:**
  1. Add a clamp to the Setup. Set its **Max Z** to `40`.
  2. Calculate all and simulate.
  3. Set **Max Z** to `0` and do the same.
- **Expected:** Step 2: the toolpaths that cut closer to the clamp than the holder is wide have the warning, and Simulate reports them, although the cutter itself does not touch the clamp. Step 3: "Cut out" is reported only if the cutter itself reaches the clamp.
- [ ] Pass

### UAT-SIM-40 The part turns into a stand on the table

- **Preconditions:** A copy of `flipside`, closed in FluutCAM. Add `fixtures = [{ kind = "clamp", min = [20, -5, -28], max = [40, 5, -20], turns = false }]` under the `zero` line of Setup `s1`. Open it and calculate all.
- **Steps:**
  1. Read the warnings of the first toolpath of each Setup.
  2. Simulate "Bottom", look at the **Findings** and click the row about the clamp.
  3. Simulate "Top" and look at the **Findings**.
  4. Set **Max Z** of the clamp to `-32`, and calculate and simulate again.
- **Expected:** Step 1: both have the warning "the part turns into the clamp on the table" (`setup.fixtures.turn`); the one in "Top" ends with "unless A is at 0 when the program starts". Step 2: the first row is an error with the angle and the place, and the click goes to the clamp. Step 3: the row is a warning. Step 4: no message names the clamp.
- [ ] Pass

### UAT-SIM-41 A rotary part against a clamp on the table

- **Preconditions:** A copy of `shaft`, closed in FluutCAM. Add `fixtures = [{ kind = "clamp", min = [30, -10, -40], max = [40, 10, -17], turns = false }]` above the `clearance` line of its Setup. The stock has a radius of 17.
- **Steps:**
  1. Open it, calculate all and simulate.
  2. Change **Max Z** of the clamp to `-16.5`, and calculate and simulate again.
  3. Post it.
- **Expected:** Step 1: no message about the clamp, which just touches the stock. Step 2: "Rotary rough" has the warning "the part turns into the clamp on the table", and the **Findings** list has it as an error. Step 3: the post stops with the same message.
- [ ] Pass

### UAT-SIM-42 A wide flat cutter round a shaft

- **Preconditions:** A copy of `shaft`, closed in FluutCAM. At the end of `tools/shop.toml` add a flat tool: a line `[[tool]]`, then `id = "flat-20"`, `name = "20 mm flat"`, `number = 3`, `shape = "flat"`, `diameter = 20.0` and `flute_length = 40`, then `[[tool.preset]]` with `material = "MDF"`, `rpm = 18000`, `feed = 2000`, `plunge = 600`, `stepover = 4` and `step_down = 3`, each on its own line. In `shaft.fluut` give "Large diameter" the tool `shop#flat-20`. Open it and calculate all.
- **Steps:**
  1. Simulate the Setup "Turn" and look at the **Findings** list.
  2. Set **Colour** to **Rest material** and look at the large diameter from all sides.
- **Expected:** Step 1: no gouge. Step 2: the large diameter has no gouge colour. A true gouge is still found: UAT-SIM-23.
- [ ] Pass

### UAT-SIM-43 Leaving Simulate shows the model again

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. Drag the slider of the Simulation tab to about the middle.
  2. Click the **Toolpaths** stage, then **Setup** and **Model**.
  3. Go back to **Simulate**.
- **Expected:** Step 2: each stage shows the model with the toolpaths: no simulated stock, no tool marker, no simulation colours. Step 3: the stock and the marker are back at the same place of the playback, at once, with no progress bar.
- [ ] Pass

### UAT-SIM-44 What opens Simulate

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. Open the **Toolpaths** stage. In the Simulation tab click **Back**.
  2. Open **Toolpaths** again and click **Play**. Then click **Toolpaths** while it runs, wait, and go back to **Simulate**.
  3. Open **Toolpaths** and drag along the line of the timeline.
  4. Open **Toolpaths**, right-click a toolpath in the Browser and click **Simulate**.
- **Expected:** Steps 1, 3 and 4 open the Simulate stage and show the result. Step 2: Play opens it too; the playback has not moved on while you were on Toolpaths, and it is paused.
- [ ] Pass

### UAT-SIM-45 A click on a finding opens Simulate

- **Preconditions:** A simulated Setup with a finding that has a place (UAT-SIM-31).
- **Steps:**
  1. Open the **Toolpaths** stage and click the finding in the Simulation tab.
- **Expected:** The Simulate stage opens, the view centres on the place and a red ring marks it. Back on **Toolpaths** there is no ring.
- [ ] Pass

### UAT-SIM-46 Show stock in the ribbon, the menu and the palette

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. On the **Simulate** stage click **Show stock** in the ribbon's **Show** group, then tick it on the viewport's context menu.
  2. Press Ctrl+K, type "show stock" and press Enter.
  3. On the **Library** stage open **Keyboard shortcuts**, give **Show stock** a free key, and press it on the **Simulate** stage.
  4. Open the **Toolpaths** stage and click **Show stock** on the viewport's context menu.
  5. Open `block` again without simulating and look at **Show stock** on the Simulate stage.
- **Expected:** Steps 1 to 3 switch the stock off and on, and the ribbon button, the menu and the check box of the Simulation tab always agree. Step 4: the Simulate stage opens with the stock shown. Step 5: the button is greyed out, and its tooltip says to simulate the Setup first.
- [ ] Pass

### UAT-SIM-47 A pocket with two tools

- **Preconditions:** The two projects of UAT-PST-128.
- **Steps:**
  1. Run `fluut sim` on both.
- **Expected:** The line of the Setup has the same number of toolpaths, the same time and the same rest in both. No gouge and no holder collision in "Pocket".
- [ ] Pass

### UAT-SIM-48 The flat ground of raised letters

- **Preconditions:** The project of UAT-TP-183 after step 2, calculated.
- **Steps:**
  1. Simulate. Look at the ground from the side, close to a wall and in a corner.
  2. Play back the end mill alone, then the V tool.
- **Expected:** Step 1: the tops of the letters are not cut and their edges are sharp. The ground is one level: you see no step between the part that the end mill cut and the part that the V tool cut, only fine ridges of about 0.1 mm, a little higher in the corners. No gouge and no hit is listed. Step 2: the end mill leaves a strip beside every wall, and the V tool takes it away.
- [ ] Pass

### UAT-SIM-50 The halves of an inlay together

- **Preconditions:** The folder `inlay` of the reference projects, copied to a work folder.
- **Steps:**
  1. Run `fluut sim inlay.fluut`.
  2. Run `fluut sim inlay.fluut --error 0.05`.
- **Expected:** Both exit with 0 and have a line `i1 "Star": the halves fit`. The glue gap is at most 0.50 mm, and the gap between the sheets at most 1.00 mm. Step 2: it says that the simulation is exact to 0.10 mm. The widest gap in a wall is smaller than in step 1.
- [ ] Pass

### UAT-SIM-51 An inlay cut from real material

- **Preconditions:** The programs of UAT-CLI-38 for your machine, a 60 degree V tool and a 6 mm end mill that match the tool library, and two sheets of 9 mm in different colours.
- **Steps:**
  1. Cut both sheets, with the work zero on the top of each.
  2. Cut the plug out of its sheet inside the cleared border. Turn it over and put it into the pocket without glue. Measure between the two sheets with a feeler gauge.
  3. Glue it, and saw off what stands out.
- **Expected:** Step 2: the plug goes in by hand and does not wobble. The gap between the sheets is 1 mm, more or less by the error of your work zeros. Step 3: no gap is seen round the star, and its points and inside corners are sharp.
- [ ] Pass

### UAT-SIM-52 The milled stock with no line over it

- **Preconditions:** UAT-SIM-01 done.
- **Steps:**
  1. On the **Simulate** stage click **Show toolpaths** in the ribbon's **Show** group.
  2. Play the simulation. Click a finding, if there is one.
  3. Open the **Model** and **Toolpaths** stages.
  4. Right-click the viewport without dragging and tick **Show toolpaths**.
  5. Press Ctrl+K, type "show toolpaths" and press Enter.
- **Expected:** Step 1: every drawn path is gone, and every eye of a toolpath in the Browser is struck through. The stock, the tool, the stock outline and the work zero stay. Step 2: the tool moves, and the view goes to the finding and marks it. Step 3: no paths are drawn there either. Steps 4 and 5 show and hide them again. No toolpath is out of date, and **Undo** is as it was.
- [ ] Pass

### UAT-SIM-53 One toolpath alone

- **Preconditions:** `block.fluut` open, calculated.
- **Steps:**
  1. Click the eye of **Cut out** in the Browser, then click where its path was in the viewport.
  2. Right-click **Pocket floor raster** and choose **Isolate**.
  3. Click **Show all** in the ribbon's **Visibility** group.
  4. Select **Pocket** and choose **Hide toolpath** from the inspector's **⋯** menu.
  5. Calculate all, simulate and post.
- **Expected:** Step 1: that path alone is gone, its row is greyed out and the click does not select it. Step 2: that path alone is drawn. Step 3: all are drawn. Step 4: the inspector says that the toolpath is hidden. Step 5: the simulation and the program hold the hidden toolpath too.
- [ ] Pass

### UAT-SIM-54 An eye while all toolpaths are off

- **Preconditions:** `block.fluut` open, calculated.
- **Steps:**
  1. Untick **Show toolpaths** on the viewport's context menu.
  2. Click the eye of **Pocket floor raster**.
  3. Close the project and open it again.
- **Expected:** Step 2: that toolpath is drawn alone, **Show toolpaths** is on again and the other eyes stay shut. Step 3: every toolpath is drawn.
- [ ] Pass

### UAT-SIM-55 The shank touches a wall

- **Preconditions:** The project of UAT-TP-237, calculated.
- **Steps:**
  1. Simulate it and look at the **Findings** list.
  2. Change `flute_length` in `tools/shop.toml` to 3, open the project again, calculate and simulate.
- **Expected:** Step 1: no finding "Cuts above the flute length" for "Pocket", although the shank runs along its walls. Step 2: "Pocket" has the warning `cam.collision.trimmed`, and the simulation has no such finding for it either, because the moves where the shank would go into the stock are left out.
- [ ] Pass

### UAT-SIM-56 A floor cut past an open edge

- **Preconditions:** UAT-TP-247 after step 1 (the floor alone), calculated.
- **Steps:**
  1. Simulate the Setup and look at the floor and the channel from above.
- **Expected:** The floor is clean up to the edge of the channel. Where the warning names a rib, the stock stands over the middle of the channel up to the height of the stock. The **Findings** list has no gouge and no collision.
- [ ] Pass

### UAT-SIM-57 A channel that is milled over

- **Preconditions:** UAT-TP-247 after step 2, calculated.
- **Steps:**
  1. Simulate the Setup and look at the floor and the channel from above.
- **Expected:** Nothing stands above the floor but in the corners of the walls, where the tool is too wide. The channel itself is filled with stock up to the height of the floor. The **Findings** list has no gouge.
- [ ] Pass
