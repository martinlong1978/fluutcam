## This is a beta for testing

This is a beta. Check every program in the simulation and with a dry run above the part before you cut. Keep a hand on the stop.

<!-- clear:summary -->
<!-- /clear -->

## Safety

<!-- clear:safety -->
<!-- /clear -->
- **Do not run a program made with 0.2.0-beta.5 or older** of the kinds named in the [notes of 0.2.0-beta.6](https://github.com/martinlong1978/fluutcam/blob/main/docs/releases/0.2.0-beta.6.md). They are 3D pocket, 3D optimised load, and 2D toolpaths on edges that step or slope.

## What changed since 0.2.0-beta.8

<!-- clear:changes -->
**Posts**

- `fluut/linuxcnc-4x` is no longer marked **untested**: it has cut rotary, 3-axis and sheet parts on a router with LinuxCNC 2.8 (#286). All other built-in posts keep the mark.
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

- Each beta is built from a commit whose test suite passed on Linux and Windows. This build itself was not run on a machine.
- The post `fluut/linuxcnc-4x` has cut rotary, 3-axis and sheet parts on a router with LinuxCNC 2.8. No other built-in post has a confirmed run on a machine.
<!-- clear:tested -->
<!-- /clear -->

## Report a problem

Open a [GitHub issue](https://github.com/martinlong1978/fluutcam/issues). Attach the project file and the program, but only if you may share them. To help, see [Contributing](https://github.com/martinlong1978/fluutcam/blob/main/CONTRIBUTING.md).
