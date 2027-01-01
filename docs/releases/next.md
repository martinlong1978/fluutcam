## This is a beta for testing

This is a beta. Check every program in the simulation and with a dry run above the part before you cut. Keep a hand on the stop.

<!-- clear:summary -->
The main change: floors with a channel, a hole or an open side are now cut to their edges.
<!-- /clear -->

## Safety

<!-- clear:safety -->
- **A 2D chamfer without a set side can cut on the other side than before.** On a part the tool goes where the part is not. On a Sheet, curves that lie in other curves are cut on their inside, and a warning names them. Calculate these toolpaths again and look at the simulation.
- **The tool can now go outside a picked floor.** It goes past the edge where the model beside it is lower. Check that no clamp stands close to the part there. **Open edges** in the **Geometry** group switches this off.
<!-- /clear -->
- **Do not run a program made with 0.2.0-beta.5 or older** of the kinds named in the [notes of 0.2.0-beta.6](https://github.com/martinlong1978/fluutcam/blob/main/docs/releases/0.2.0-beta.6.md). They are 3D pocket, 3D optimised load, and 2D toolpaths on edges that step or slope.

## What changed since 0.2.0-beta.7

<!-- clear:changes -->
**Pockets with open edges**

- **2D pocket**, **2D optimised load** and **Horizontal** go past the edge of a picked floor where the part beside it is lower, as far as they must to cut the floor clean. Before, every edge was a wall, and corners beside a channel stayed uncut ([2D pocket](https://github.com/martinlong1978/fluutcam/wiki/Toolpath-pocket-2d)).
- **Pick lower faces** adds lower faces beside a floor, such as a round channel in it. The tool mills over them at the depth of the floor and does not go down into them.
- Over a picked floor the tool keeps off parts of the model that hang over it. The floor under such a lip stays uncut, with no message. For a T-slot cutter, switch **Open edges** off.
- **Calculate these toolpaths again.** Their paths are different.

**2D chamfer finds the side by itself**

- The side of a **2D chamfer** has the new value `auto`, and closed loops take it when no side is set. The tool goes outside a raised shape and inside a hole or a pocket, for one loop or for a hundred in one toolpath ([2D chamfer](https://github.com/martinlong1978/fluutcam/wiki/Toolpath-chamfer-2d)). Before, the default was outside for all, and a picked hole was an error.
- Where the side is not clear, such as at the foot of a wall or at an edge that runs into a fillet, the toolpath stops with a message that names the loop and the place.
- A wall, a step or a neighbour that the side of the tool would cut into is now found. It is an error with `auto`, and a warning when you set the side. Before, a cut that was not wider than the chamfer was not reported.
- Open edges keep the side `right`.
- **Calculate your 2D chamfers again.**

**A roughing stepover for ball end mills**

- A tool preset can hold a second stepover, for roughing. **3D pocket** and the rotary roughing take it when nothing is typed. Before, they took the fine finishing stepover of a ball end mill, and roughing took several times as long without a word.
- The starter tool `ball-6` has 1.8 mm for roughing and keeps 0.6 mm for finishing. If you changed the starter tools, your file stays as it is: set the value yourself in the tool library ([Tools](https://github.com/martinlong1978/fluutcam/wiki/Tools)).
- A preset without the new value works as before. A warning then says that the stepover is fine for roughing. FluutCAM never takes a wider cut than your preset allows.

**Pick a height on the model**

- A height of a toolpath can be tied to a face, an edge or a corner. It follows the model, and a toolpath whose tied height is gone or no longer level stops with a message.
- **Pick** under each height of a toolpath takes the height from a level face, a level edge or a corner of the model. **H** does the same. Project files and scripts can tie heights too ([Add a toolpath](https://github.com/martinlong1978/fluutcam/wiki/Add-a-Toolpath#heights-tied-to-the-model)).

**Links to the project**

- **About FluutCAM** has links to GitHub, to our Discord and to the page where you can support the project. They open in your browser when you click them.

**Linux**

- A library for screen readers (`zbus`) has a security fix.
<!-- /clear -->

## Known faults

- **Horizontal** can cut nothing on a floor whose outline it loses. It says so with `cam.horizontal.outline_lost`.
- **2D optimised load** with a ball or bull nose end mill can leave a thin post in its entry circle.
- **Horizontal** and the floors of V-carvings jump between groups of rings, which takes extra time.
- While a model file is read (open, import, re-import, update), **Cancel** does nothing and **Save** waits. Save before you import.
- About 1 in 150 random inlays stops with `cam.region.boolean_failed`. Nothing is posted.
- **Contour** and **Scallop** on large free-form edges take time: about a minute each for the rounded edges of a guitar body.
- **Scallop** can leave out a strip of the faces that is much narrower than the stepover or than an eighth of the tool's radius.
- At curved floors, **3D pocket** and **3D optimised load** can leave up to one step down of material, with no message.

Read [Known limits](https://github.com/martinlong1978/fluutcam/wiki/Known-Limits) before you cut.

## What was tested, and what was not

- Each beta is built from a commit whose test suite passed on Linux and Windows. None of it was run on a machine by us.
<!-- clear:tested -->
- The side of a 2D chamfer was tested on random plates with raised shapes, pockets and holes. The side was the right one or an error each time, and the simulation found no gouge.
- Open edges were tested on random parts and on a guitar body. The simulation found no gouge and no collision.
<!-- /clear -->

## Report a problem

Open a [GitHub issue](https://github.com/martinlong1978/fluutcam/issues). Attach the project file and the program, but only if you may share them. To help, see [Contributing](https://github.com/martinlong1978/fluutcam/blob/main/CONTRIBUTING.md).
