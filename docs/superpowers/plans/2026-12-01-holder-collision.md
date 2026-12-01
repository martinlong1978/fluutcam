# Holder and shank collision avoidance while calculating: implementation plan

**Goal:** Every calculated toolpath avoids the non-cutting parts of the tool (the flute above its
flute length, a shank wider than the cutter, the holder) against the model, not only the cutting
part (issue #46, spec 04 §4.14, D07 §6, D08 §4.4 and §8.2). Today only Simulate reports holder and
shank touches.

**Architecture:** One framework step after every toolpath type, in `fluut_cam::calculate`, so 2-D,
3-D, indexed and rotary types all get it without changes to the strategies.

1. **Tool assembly, shared.** `fluut-model` gets `Tool::assembly()`: flute length, a shank wider
   than the cutter, and the holder (radius, bottom at the overall length, top). Simulate
   (`fluut_core::sim::assembly`) builds its probes from it, so calculation and simulation use one
   model. The tool's overall length, shank diameter and holder join the result's cache key.
2. **Check parts.** The flute-and-shank part: radius `max(R − ε, shank radius)` from
   `max(flute length, profile height)` up. The holder: its radius from the overall length up.
   Each is a vertical cylinder about the tool axis, so it is checked with the existing drop query
   of a flat cutter of its diameter (D07 §6: `drop(part) > tip + bottom` means a collision).
3. **Where the model is not material.** Where the tip is inside the model (a 2-D toolpath cutting a
   feature the model does not have), a 1 µm pin drop above the tip shows it, and that place is not
   checked (Known-Limits).
4. **Speed.** A bound first: the highest primitive box within the part's radius along a move
   (`SurfaceQuery::link_bound`), halved until it clears or the piece is shorter than half the part
   radius; only then drops, at most half a part radius apart, and bisection of each change to
   1 µm. Passes are checked in parallel. No holder, flute length or wider shank: no work at all.
5. **Rotary Setups.** Positions are checked in the machine frame at their A: the bodies are turned
   by A (`radial::turn_x`) and the same vertical drops run there. Turned queries are built lazily on
   a grid of A, the part widened and lowered by the most a grid step moves the model at its largest
   radius (about 0.05 mm). A bound from the faces' radii and X ranges skips most moves without any
   turned query.
6. **Trim and link.** Cut, lead and ramp passes keep their clear pieces (arcs and helices that are
   cut become lines within the tolerance). A link or retract that collides is dropped. Wherever
   the output jumps, a safe link goes up to the toolpath's own top (its clearance), across, and
   plunges down; for a rotary toolpath the same at the clearance radius, A turning on the rapid.
7. **Report.** One warning `cam.collision.trimmed` per part kind (holder; flute or shank): the
   number of zones, the length of cutting moves removed, the first place, and the minimum
   stick-out (holder) or flute length (flute, shank) that would clear every zone.
8. **Progress and Cancel.** When the check runs, the type's progress fills 90 % of the bar and
   the check the rest; the check looks for a cancel at every pass and every sample batch.

**Tests first** (`crates/fluut-cam/tests/holder.rs`): a 30 mm deep pocket with a short stick-out
(trimmed, warning, minimum stick-out about 30 mm, no move with the holder below the top within
reach of it, toolpath still continuous and ending at clearance); the same with a long stick-out
(result unchanged, bitwise); the rotary test shaft with a holder over the larger diameter (trimmed,
warning); progress and cancel through the step. Unit tests for the interval search and the stream.

**Docs:** D07 §6 and D08 §4.4 "as built", D15 diagnostics table row, `advice.toml`, generated
Diagnostics page, Known-Limits, Tools, Calculate-and-Simulate, Toolpath-Types, UAT-TP cases.

**Timing (measured 2026-12-01, release build, best of 3, per toolpath, one machine).** Baseline:
the sample projects with the flute lengths removed (no check at all).

- *Tools as shipped* (flute lengths, no holders): the check is skipped by the model-top bound in
  every sample toolpath; differences are within noise (for example dome contour 42.4 → 43.6 ms,
  rough3d optimised-load 3-D 1612 → 1674 ms run to run, pocket 3-D 196.5 → 193.5 ms).
- *A short holder on every tool* (overall length 8 mm, Ø30): 2-D pocket and contour +1 to +20 ms
  (block contour 68.1 → 70.9 ms, flipside pocket 32.4 → 50.3 ms), 3-D finishing +3 to +22 ms
  (dome contour 42.4 → 56.8, horizontal 29.7 → 51.7, steep and shallow 53.4 → 70.4 ms), rotary
  along X 14.2 → 16.5 ms; holes, engrave and the toolpaths that clear their bound unchanged.
- *A long 3-D toolpath:* parallel finishing over the dome at 0.1 mm stepover and 0.005 mm
  tolerance (54 m of cutting moves): 118-139 ms without the check; 248-254 ms with the short
  holder, which trims 802 places; 212 ms with an 14 mm stick-out (778 places).
