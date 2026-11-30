# Post capabilities, fallbacks, no-op overrides and post options: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the post engine one framework for what a post's controller can do, what the engine
does when it cannot (emulate, refuse, drop with a warning), warnings grouped per kind, explicit
no-op blocks, and typed post options (issue #78, phase 2 of #34).

**Architecture:** Declarations stay in the layered post file. Existing sections (`arcs`, `helix`,
`cycles`, `rotary`, blocks) are the declarations for the capabilities the engine has today; a new
registry in `fluut-post` (`capability.rs`) names every capability, its declaration keys and its one
fallback rule. The emitter records each fallback with the Setup and toolpath it happened in; at the
end the records are grouped per kind into `PostOutput.warnings`. A block can be `mode = "noop"`
(declared, writes nothing), which differs from `mode = "remove"` (unset). Options are
`[options.<name>]` tables with a type, a default, a help text and an optional `value`; templates read
them as `[option.<name>]` and `option.<name>`, the engine through `CompiledPost::option`.

**Tech Stack:** Rust, `fluut-post` (`post.rs`, `merge.rs`, `template.rs`, `expr.rs`, `emit.rs`),
`fluut-core` (session posting), `fluut-cli`, `fluut-app` (egui), `fluut-script`.

**Spec:** `docs/superpowers/specs/2026-11-29-post-library-design.md` ("The capability model",
"Post options", "Decisions after the capability table"), `docs/design/D18-controller-capabilities.md`
("Engine support", "Gap list for phase 2"), spec 05 §5.2 and §5.5.

## Global Constraints

- The toolpath stays machine-independent: every fallback happens in the post engine.
- Built-in posts and golden outputs keep producing the same G-code (golden `.nc` files unchanged).
- "Any fallback that changes what the machine does must be reported"; warnings are grouped per
  kind, for example "arcs written as lines: 214 moves in 3 toolpaths", with details on expand.
- "A child post or mixin can override any block with an explicit no-op, which is different from
  leaving it unset."
- Options: "named, typed, with a default and a help text"; machines and user posts override them
  through the existing layering (`extends`, mixins, machine `post_overrides`).
- No `HashMap` order in any output; no transcendental `f64` methods (D01 §6).
- Public text without local paths or personal details; the six checks of `AGENTS.md` pass.

## Design decisions

**Fallback rules.** `Fallback::{Emulate, Refuse, Drop}`. Each `Capability` has exactly one rule and
says whether its emulation changes the machine's work (then it warns). Today's capabilities:

| Capability | Declared by | Fallback | Warning kind |
|---|---|---|---|
| `arcs` | `arcs.enabled`, `arcs.planes`, `arcs.min_radius`, `arcs.max_radius` | Emulate (lines within the segment's tolerance) | `arcs_as_lines` |
| `arc_form` | `arcs.centre_mode`, `arcs.max_sweep_deg` | Emulate (split sweeps; exact) | none |
| `helix` | `helix.enabled`, `helix.planes` | Emulate (lines) | `helixes_as_lines` |
| `cycles` | `cycles.enabled`, `cycles.supported` | Emulate (moves and dwells; same motion) | none |
| `tapping` | `cycles.supported` has `tap` | Refuse | none |
| `cutter_comp` | `blocks.cutter_comp_*` | Refuse | none |
| `rotary` | `rotary.enabled` | Refuse | none |
| `rotary_index` | `blocks.rotary_index` | Emulate (rapid of A and B; same motion) | none |
| `dwell` | `blocks.dwell` | Drop | `dwells_dropped` |
| `manual_nc` | `blocks.manual_nc` | Drop | `manual_nc_dropped` |

An arc becomes lines with a warning only when the post cannot write it (disabled, plane not
declared, radius outside the limits). Arcs no controller can write as G2/G3 (tilted planes, rapid
arcs) and arc pieces that fail the radius check after rounding are engine precision measures, not
missing capabilities, and stay silent.

**Grouped warnings.** `PostOutput.warnings: Vec<PostWarning>`, with
`PostWarning { kind: WarningKind, summary: String, details: Vec<String> }` and `Display` = summary.
Summary: `"<label>: <n> <unit> in <t> toolpath(s)"`. Details: one line per (Setup, toolpath, reason)
in order of first occurrence: `Setup "Top", toolpath "Pocket": 120 moves; the post writes no arcs
in the XZ plane (arcs.planes)`. The post definition's own warnings (unknown keys, condition notes)
are one group of kind `post_definition` (fixes the duplicate they had in the session today).

**Refusals.** `EmitError::Refused { setup: String, toolpath: String, capability: Capability, what:
String }`, shown as `Setup "Top", toolpath "Pocket": cannot post: <what>`.

**No-op.** `[blocks.footer] mode = "noop"` merges to `{ lines = [], noop = true }`; `flatten` writes
`mode = "noop"` back. `Block::noop`, `Post::declares_block(name)` (lines or no-op). A no-op is not
allowed (validation error) on blocks that move the machine or change the cut: every motion and
`first_*` block, `cycle_start`, `cycle_point`, `cutter_comp_*`, `rotary_index`, `manual_nc`.
Required blocks (`rapid`, `feed`, and those an enabled capability needs) count as present only when
they have lines; a required block emptied by `mode = "remove"` is now an error (a deliberate fix:
today it passes and its moves are written as nothing). A no-op `dwell` drops dwells without a
warning; an unset one warns.

**Options.**

```toml
[options.spindle_start_delay]
type    = "number"          # number | text | choice | bool
default = 0
min     = 0                 # number only, optional
max     = 60
help    = "Seconds to wait after the spindle starts."
# value = 2                 # set by a child post, a mixin or a machine

[options.dwell_units]
type    = "choice"
choices = ["seconds", "milliseconds"]
default = "seconds"
help    = "The unit of G4 P, from the controller's settings."
```

Machine: `[post_overrides] "options.spindle_start_delay.value" = 2`. Effective value = `value`, else
`default`. Validation errors: missing type, default or help, a default or value of the wrong type,
a choice not in `choices`, a number outside `min`/`max`, a bad name (`[a-z][a-z0-9_]*`). A `value`
for an option no layer declares is a warning and is ignored. Templates: `[option.NAME]` in a line
(number in the default format, text and choice as written, never unit-converted; a `bool` option
in a line is a compile error) and `option.NAME` in `when` (typed: number, string, boolean). Engine:
`CompiledPost::option(name) -> Option<&OptionValue>`.

## Hooks for the later phase 2 issues

| Hook | Used by |
|---|---|
| `REQUIRED_BLOCKS` and `declares_block` (no-op counts as declared): a post that leaves the end unset is refused | #79 safe program end and start |
| `Capability` registry entry plus typed section; `Emitter::fall_back` / `EmitError::Refused` | #79 to #88, one entry each |
| `options` (`tool_change_style`, `one_file_per_tool`, `park_position`) read by the engine through `CompiledPost::option` | #80 tool change style, park and G53 |
| `Fallback::Refuse` with `Capability::ToolLength` pattern | #81 tool length offset method |
| `Refused` naming the Setup and toolpath | #82 work offsets |
| `WarningKind` for clamps and drops (spindle range, coolant kinds, feed max, stops); `dwell_units` option for Mach3 | #83 dwell, spindle, coolant, feed, stops |
| `Fallback::Emulate` with warning for reshaped comments and lines | #84 program text form |
| `arc_form` and `helix` entries; options for blend tolerance | #85 arc forms, helix planes, path control |
| `Capability::declared_by` keys as the source of the dialect rules | #87 dialect check |
| `cycles` entry, option for G98/G99 | #86 canned cycle variants |
| registry for axis lists, rotary B and C | #88 |

## Review Focus

- A machine sets an option the post does not declare (machine switched to another post): warn and
  ignore, never fail. Pinned in Task 2.
- A child post re-enables a block its parent made a no-op (`mode = "replace"` with lines): the no-op
  flag must go. Pinned in Task 1.
- A flattened post with a no-op block must load again identically. Pinned in Task 1.
- The same fallback in many toolpaths and Setups: one summary, one detail line per toolpath, in
  program order, stable across runs. Pinned in Task 3.
- An option value of the wrong type from a machine (`"options.x.value" = "two"` for a number):
  posting stops with a message naming the option. Pinned in Task 2.

---

### Task 1: No-op blocks

**Files:** Modify `crates/fluut-post/src/merge.rs`, `crates/fluut-post/src/post.rs`,
`crates/fluut-post/src/emit.rs`; tests in `merge/tests.rs`, `post/tests.rs`, `emit/tests.rs`.

**Interfaces:** Produces `Block { lines, noop: bool }`, `Post::declares_block(&str) -> bool`,
`post::NOOP_FORBIDDEN`, `post::REQUIRED_BLOCKS`.

- [ ] Tests: `noop_mode_is_declared_and_empty` (merged table `{lines=[], noop=true}`; `noop` with
  `lines` is an error); `replace_after_noop_clears_it`; `flatten_keeps_noop` (round trip);
  `noop_on_motion_block_is_invalid` (`rapid`, `first_feed`, `cutter_comp_left`, `manual_nc`);
  `removed_required_block_is_invalid` (`arcs.enabled` with `arc_cw` removed);
  `noop_dwell_drops_without_warning_unset_warns`.
- [ ] Implement, run `cargo test -p fluut-post`, commit.

### Task 2: Post options

**Files:** Create `crates/fluut-post/src/options.rs` (+ `options/tests.rs`); modify `post.rs`
(`options` field, validation, undeclared-value warning in `load`), `template.rs` (`Tok::Option`,
schema with `option.*`), `expr.rs` (nothing new: `Schema::with`), `emit.rs` (render `Tok::Option`).

**Interfaces:** Produces `OptionType::{Number, Text, Choice, Bool}`, `OptionValue::{Num(f64),
Text(String), Bool(bool)}`, `PostOption { ty, default, value, choices, min, max, help, label }`,
`PostOption::effective() -> OptionValue`, `CompiledPost::option(&str) -> Option<&OptionValue>`.

- [ ] Tests: declared option with default; child overrides `value`; machine override via
  `apply_overrides`; each validation error; undeclared value warning; `[option.x]` in a line;
  `option.x` in `when`; bool in a line is a compile error; unknown option is a compile error.
- [ ] Implement, test, commit.

### Task 3: Capabilities, fallbacks and grouped warnings

**Files:** Create `crates/fluut-post/src/capability.rs` (+ tests); modify `emit.rs` (record
fallbacks per toolpath, `Refused`, grouping in `finish`), `lib.rs`, `tests/golden.rs` (expected
warning kinds per built-in post), `fluut-core/src/session.rs` (no duplicate post warnings).

**Interfaces:** Produces `Capability`, `Fallback`, `WarningKind`, `PostWarning`,
`EmitError::Refused`.

- [ ] Tests: arcs disabled; arc plane not declared; radius outside limits; helix disabled and
  helix plane; dwell and manual NC dropped; grouping over two Setups and three toolpaths (summary
  and details text exactly); refusals name Setup and toolpath (cutter comp, tapping, rotary);
  registry consistency (every Drop has a warning kind; every kind maps to one capability); golden
  `.nc` files unchanged.
- [ ] Implement, test, commit.

### Task 4: Show the warnings: CLI, window, script

**Files:** `fluut-cli/src/main.rs` (summary then indented details), `fluut-app/src/jobs.rs`
(`Outcome::Posted { files, warnings }`), `fluut-app/src/session.rs`, `fluut-app/src/vm/status.rs`
(count in the status text), new `fluut-app/src/vm/post_warnings.rs` and
`fluut-app/src/ui/post_warnings.rs` (a window after posting: one collapsing row per kind with the
details, Close), the text catalogue, `fluut-script` (summaries).

- [ ] Tests: CLI prints the grouped warning; status text "with N warnings"; the window opens after
  a post with warnings, shows the summary, expands to the details, closes; no window without
  warnings.
- [ ] Implement, test, screenshots (`cargo xtask screenshots`), commit.

### Task 5: Documentation and UAT

**Files:** `docs/wiki/Machines-and-Posts.md` (what a post declares, the fallback table, no-op,
options), `docs/wiki/Post-G-code.md` (warnings after posting), `docs/wiki/UAT-Post.md` (new cases
after UAT-PST-16), `docs/wiki/UAT.md` (summary row), spec 05 §5.2.2 (`noop`) and §5.5 (fallbacks,
options), D10 (pointer to this framework).

- [ ] Write, run `cargo xtask wiki-reference --check`, commit.
- [ ] Merge `origin/main`, run all six checks, sum the test totals.
