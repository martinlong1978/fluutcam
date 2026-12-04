# Re-enter trimmed gaps at the lowest safe height: implementation plan

**Goal:** Where the holder and shank check (#46, #47) leaves cutting moves out, the tool crosses
the gap only as high as the whole tool needs, instead of at the toolpath's top (issue #92). On a
dense finishing toolpath with a short holder the lifts to the clearance height more than doubled
the estimated machining time.

**Where.** `collision.rs`, in the `Builder` that joins the kept moves after the check. Today each
gap becomes: retract to the top, rapid across, rapid down to the type's highest plunge start, and
plunge. Now the retract and the rapid go to a **bridge height** `h` instead of the top:

- `h` is the lowest tip height from which every part of the tool clears the model and the stock
  along the straight move across the gap, plus the toolpath's safety distance
  (`linking.safety_distance`), and never below either end of the gap.
- If `h` is not below the top, the top is used, as today.
- The rapid down to the type's plunge start happens only when `h` is above it; otherwise the tool
  plunges from `h`.

**The tool for a bridge.** The parts the check uses (the cutter above its flute length or a wider
shank, the holder), each a cylinder from its bottom up, plus the cutter itself:

- against the model, the cutter's own shape (flat, ball, bull; others as a flat cylinder of the
  tool's diameter), 0.02 mm narrower like the flute part, so a wall the cut only touches does
  not count;
- against the stock, a cylinder of the tool's radius from the tip up.

**The model, planar Setups.** For each part, the highest drop of a cutter of the part's shape
along the move, less the part's bottom. Branch and bound over the move: the primitive-box bound
(`bound_within`) prunes pieces that cannot raise the answer; pieces no longer than 0.2 mm are
answered by one drop of the part widened by half the piece (the union of the part over the piece),
so the answer is never below the true one.

**The stock, planar Setups.** The stock the check starts from, lowered by every move the result
keeps before the bridge: the builder carves its passes into its own copy of the top map just
before each bridge. The highest stock within each part's radius along the move (`top_along`, with
the in-process layers) less the part's bottom.

**Rotary Setups.** The same in the part frame, with radius for height: A turns during the move
across, so every angle counts. The model's largest radius near the move's X range from the
primitive boxes (the existing per-X bins), and the stock map's largest radius there
(`radius_near`). The bridge is at that radius plus the safety distance, A turning on the way;
the clearance radius stays the fallback.

**Why the moves are clear.** The retract and the descent are vertical: a part that clears at one
height clears higher up (as today). The move across is at `h`, above every part's need along it,
for the model (a conservative bound) and the stock as it is at that moment.

**Tests first.**

- `fluut-cam/tests/holder.rs`: the deep pocket with the short holder, model only and with the
  stock above: some bridges below the top, every bridge move clear of the pocket's analytic shape
  (holder and cutter) and of the stock still uncut, fewer rapid and plunge millimetres than at the
  top; the rotary shaft with the short holder: bridges below the clearance radius, clear of the
  shaft's radii. The existing holder tests keep their safety assertions.
- `fluut-core/tests`: the `dome` sample with a short holder and a dense parallel finishing
  toolpath: a shorter estimated machining time than the bridges at the top gave (measured before
  the change), and Simulate finds no holder, shank, rapid-in-stock or gouge finding.

**Docs.** Calculate-and-Simulate (the holder and shank section), Known-Limits, D08 §8.2 as built,
UAT cases whose cut lengths change.

**Timing.** The sample projects and the dense dome parallel (0.1 mm stepover, 0.005 mm tolerance)
with a short holder, calculation time and estimated machining time before and after.

**As built (2026-12-03).** As planned, with these refinements:

- The drops along a bridge are at most 0.2 mm apart and each part is widened from ρ to
  √(ρ² + 0.2²) (a ball or bull by its corner), which covers every position between two drops;
  widening by half a piece lifted every bridge that starts beside a wall over the wall.
- The model's share of every bridge is worked out in parallel before the builder runs (the gaps
  are found the way the builder finds them); the stock's share in order.
- After the move across, the tool rapids down to the safety distance above the highest model and
  stock within its radius at the re-entry point, then plunges (it plunged from the type's highest
  plunge start before). It goes no higher than that plunge start, though, where the type itself
  rapids lower: rotary types rapid down to the stock's radius and feed from there. Without that
  limit, `Square finish` in UAT-TP-48 step 1 (against the uncut Ø34 cylinder) got 1 s longer
  although its rapids were shorter: 12 of its bridges plunged from radius 18 instead of 17, 12 mm
  more at the 500 mm/min plunge feed (+1.44 s), against 0.33 s saved on the rapids at 15 m/min
  (estimate 37.26 s before #92, 38.38 s, now 36.99 s).
- The in-process layers are sampled 0.04 mm apart for bridges (`layers_top_along_within`); their
  usual reach of a quarter radius past the tool lifted bridges beside walls.
- Rotary: the model's largest radius near the move comes from the primitives' own X ranges, not
  the 512 X bins of the check, whose width reached past a shoulder the cutter only touches.
- The session test asks Simulate for no gouge and no rapid in the stock anywhere, and no finding
  on a move across a gap. Simulate does report holder touches where trimmed cuts end on a flat
  level with the stock's top: the check lets the holder come within 1 µm of the stock there (its
  `EPS`), Simulate counts any touch. That was so before this change and is not about the bridges.

**Timing (release build, best of 3, whole `fluut calc` per project, one machine).** The sample
projects as shipped (no holders) are unchanged within noise (for example dome 171 → 166 ms,
rough3d 1937 → 1858 ms, plate2d 404 → 402 ms, shaft 130 → 130 ms). With a short holder on every
tool (UAT-TP-43 and 45): dome 246 → 271 ms, shaft 479 → 511 ms.

**The dense dome.** Parallel finishing over the `dome` sample after its waterline and flats, 0.1 mm
stepover, 0.005 mm tolerance, the 6 mm ball 8 mm out of a Ø30 holder (3096 places trimmed):

| | estimated machining time | `fluut calc` for the project |
|---|---|---|
| no holder | 21:38 | 0.24 s |
| holder, gaps crossed at the clearance height | 53:59 | 0.99 s |
| holder, gaps crossed at the lowest safe height | 19:26 | 1.29 s |

At 0.5 mm stepover (the session test): 10:54 → 3:57 (4:24 without the holder). With the short
holder on every tool of the `dome` sample, Flats 0:20 → 0:17, Spiral dome 0:21 → 0:19, Steep and
shallow 0:21 → 0:16.
