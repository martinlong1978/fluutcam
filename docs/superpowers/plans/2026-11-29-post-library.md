# Built-in hobby controller posts: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship complete built-in posts for the main hobby controllers, on a post engine that lets
each post declare its capabilities and makes up for the ones it lacks.

**Architecture:** Phase 1 is research: a capability table cited to public documentation. Phases
2 to 4 (engine, posts, interpreter checks) are designed against that table, so they are planned
here at issue level only; each gets its own detailed plan once phase 1 has landed.

**Tech Stack:** Rust workspace, `fluut-post` (post engine and built-in posts in TOML,
`fluut.post/1`), GitHub Actions CI.

**Spec:** `docs/superpowers/specs/2026-11-29-post-library-design.md`

**Issues:** tracking #34; phase 1 #35; phase 3 families #36 to #40.

## Global Constraints

- Sources are the controllers' public documentation only. No content from other products' posts,
  and none from the local Vectric post corpus.
- Posts use `fluut.post/1` with `extends` and `mixins`; built-in layers change only as new versions.
- All fallbacks happen in the post engine; toolpaths stay machine-independent.
- Default on a controller with no M6: one file per tool. The pause style is an option.
- Out of scope: laser, plasma, drag knife, 3D printing, industrial dialects, probing beyond a tool
  length re-probe, spline output.
- Public issue and commit text holds no local paths or personal details.
- Every code change passes the six checks in `AGENTS.md`.

## Review Focus

- **Same controller name, different behaviour by version** (grbl 0.9 and 1.1, RepRapFirmware 2
  and 3, Mach4 releases): every table cell names the version it applies to. Pinned in Task 1.
- **Behaviour that depends on a controller setting** (grblHAL's tool change mode setting,
  RepRapFirmware's tool change macros, Mach3's M6 settings): recorded as "depends on setting X",
  never as a plain yes or no; these become post options. Pinned in Task 1.
- **Documentation that is silent:** the cell says "not documented", never a guess. Pinned in Task 1.
- **Inch machines:** the table records units words and number formats, so inch output is designed
  in, not added later. Pinned in Task 1.
- **Extra axes:** the table records how many axes each controller supports and whether A can be
  rotary, since stock grbl 1.1 has three axes only. Pinned in Task 1.

---

## Phase 1: the capability table (one issue, one agent)

### Task 1: Table structure and rules

**Files:**
- Create: `docs/design/D18-controller-capabilities.md`
- Modify: `docs/design/README.md` (add D18 to the index)

- [ ] **Step 1:** Write the header: purpose, the controller list and the version each column covers
  (LinuxCNC 2.9, PathPilot, grbl 1.1, grblHAL, FluidNC, Mach3, Mach4, UCCNC, RepRapFirmware 3,
  Marlin 2, Masso, Centroid Acorn and CNC12, PlanetCNC), and the cell rules: each cell is
  `yes` / `no` / `partial` / `depends on <setting>` / `not documented`, plus a source number.
- [ ] **Step 2:** Write one row per capability in the design's table, split finer where controllers
  differ: arcs per plane, arc centre forms, helixes, each canned cycle kind (G81, G82, G83, G73,
  G84, G85, G86, G89), cutter compensation, tool change (M6 behaviour), tool length offset (G43 H,
  G43.1, G49), work offsets available, G53, G28 and G30, spindle words and directions, spindle
  speed range, coolant M7 M8 M9 and air, dwell units, feed limits, inverse time G93, axis count and
  rotary axes, path control G61 G64, program form (`%`, O-number, N numbers, max line length,
  comment styles, characters allowed), units G20 G21, optional stop M1, program end M2 M30.
- [ ] **Step 3:** Add a numbered sources list at the end (public URLs to the controllers' own
  documentation).
- [ ] **Step 4:** Commit: "Add the controller capability table skeleton (#35)".

### Task 2: Fill the table, family by family

**Files:**
- Modify: `docs/design/D18-controller-capabilities.md`

- [ ] **Step 1:** Fill the LinuxCNC and PathPilot columns, with sources. Commit.
- [ ] **Step 2:** Fill grbl 1.1, grblHAL and FluidNC. Commit.
- [ ] **Step 3:** Fill Mach3, Mach4 and UCCNC. Commit.
- [ ] **Step 4:** Fill RepRapFirmware 3 and Marlin 2. Commit.
- [ ] **Step 5:** Fill Masso, Centroid and PlanetCNC. Commit.
- [ ] **Step 6:** Check: every cell is filled under the Task 1 rules and every `yes`, `no`, `partial` or
  `depends on` cell has a source number. Output that means it passed: no empty cells and no cell
  without a source except `not documented`.

### Task 3: Engine gap list and the tree check

**Files:**
- Modify: `docs/design/D18-controller-capabilities.md`

- [ ] **Step 1:** Add a section "Engine support": for each capability row, what `fluut-post` does
  today (read `crates/fluut-post/src/post.rs` and `emit.rs`), what it needs, and the fallback from
  the design (emulate, refuse, drop with a warning).
- [ ] **Step 2:** Add a section "Layer tree check": confirm or change each parent in the design's
  tree from the table (for example whether UCCNC sits better under Mach3 or Mach4), and list the
  post options each controller needs.
- [ ] **Step 3:** Add a section "Interpreters for CI": for LinuxCNC `rs274`, the grbl simulator
  and the grblHAL simulator (and any other free one found), whether it builds and runs headless on
  a GitHub Linux runner, and the build steps.
- [ ] **Step 4:** Commit: "Add the engine gap list and tree check to D18 (#35)".

Phase 1 ends when the maintainer has read D18. Then the orchestrator files the phase 2 issues from
the engine gap list and writes the phase 2 plan.

---

## Phase 2: the engine (issues filed from D18's gap list)

Filed on 2026-11-30 from D18's "Gap list for phase 2" and the decisions recorded in the design
("Decisions after the capability table"). Order of work:

1. #78 Capability declarations, fallbacks, grouped warnings, no-op overrides and post options.
   Everything else builds on it, so it runs alone.
2. #79 Safe program end and program start, and #81 tool length offset method (small).
3. #80 Tool change style as a machine setting (one file per tool, pauses, M6), with park, home
   and G53.
4. #87 Dialect check that blocks posting. It starts after #78 and is kept in step with the
   declarations that later issues add.
5. #82 work offsets, #83 dwell, spindle, coolant, feed and stops, #84 program text form, #85 arc
   forms, helix planes and path control.
6. #86 canned cycle variants and #88 untested label, rotary B and C, axis lists and the inch
   mixin.

Issues that both change `post.rs` and `emit.rs` do not run at the same time. Each issue gets its
own plan when it starts, written by the agent that takes it, against D18's Engine support table.

## Phase 3: the posts (one issue per family, filed with phase 1)

1. #36 LinuxCNC (deepened), PathPilot and PlanetCNC (under LinuxCNC, per D18).
2. #37 grbl 1.1 (deepened), grblHAL and FluidNC.
3. #38 Mach3, Mach4 and UCCNC (UCCNC at the root, per D18).
4. #39 RepRapFirmware 3 and Marlin 2.
5. #40 Masso and Centroid (built; the last family).

LinuxCNC, PathPilot and the grbl family get maintainer UAT; the others ship with the "untested"
label (#88) until a run is confirmed.

Each issue: the posts and any mixins, golden tests on the reference toolpath suite for every
declared capability and fallback, a dialect check from the declared capabilities, the wiki page
for its controllers, and UAT cases. Each family's detailed plan is written when phase 2 lands.

## Phase 4: interpreter checks in CI

A CI job that runs the posted reference suite through each free interpreter named in D18, added
with the first family that can use it (LinuxCNC).
