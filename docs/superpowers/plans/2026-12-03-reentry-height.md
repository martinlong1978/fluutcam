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
