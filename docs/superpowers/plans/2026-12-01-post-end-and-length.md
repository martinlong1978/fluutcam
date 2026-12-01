# Safe program end and start, tool length offset method: implementation plan

**Goal:** Every post declares how its program ends and how its controller takes a tool length
(issues #79 and #81, phase 2 of #34). Builds on the capability framework of #78
(`docs/superpowers/plans/2026-11-30-post-capabilities.md`).

**Spec:** `docs/superpowers/specs/2026-11-29-post-library-design.md` ("Tool change default",
"Decisions after the capability table"), `docs/design/D18-controller-capabilities.md` (Engine
support: "Program end", "Percent, O number", "Tool length offset"; gap list items 1 and 3).

## Global constraints

- Built-in posts write the same G-code as before. Their files change, so the provenance lines
  (`Layers:` with the new minor versions, `Post hash:`) change in every golden file; nothing else
  does, except the deliberate fix below.
- The six checks of `AGENTS.md` pass; wiki and UAT cases in the same change.

## #79: program end, program start, `%` and the O number

```toml
[program]
percent = false          # true: `%` is the first and the last line of every file

[blocks.program_start]   # optional: first lines of every file, before the provenance comments
lines = []

[blocks.program_end]     # required: the controller's end code, last before the closing `%`
lines = [{ id = "end", line = "M30" }]
# mode = "noop"          # the controller needs no end code (Centroid: M30 does nothing)

[options.o_number]       # only in posts whose controller reads a program number
type    = "number"
default = 0              # 0: no O line
min     = 0
help    = "Program number, written as O<n> at the start of the program; 0 writes none."
```

- `program_end` joins `REQUIRED_BLOCKS`. A no-op counts as set; unset (absent, or emptied by
  `mode = "remove"`) is a validation error, so posting is refused with a message that says how
  to declare it. The root post moves `M30` from `footer` to `program_end` (same output).
- Order of every file: `%`, `O<n>`, `program_start`, provenance comments, `header`, …, `footer`,
  `program_end`, `%`. The `%` and O lines never get a line number. Each file of a split program
  (`output.max_file_size`) is a whole program with the same frame; file k (from 0) gets the
  program number n + k, since two programs in a controller's memory cannot share a number.
- `o_number` is an engine option: when a post declares it, it must be a whole number >= 0. The O
  word uses `[words.O]` when the post has one (for `pad_width`), else `O` and the number.
  Posts whose controller reads O words as subroutines (the root, LinuxCNC, grbl) do not declare
  it, so the line is stripped there.
- Registry: `Capability::ProgramEnd` (declared by `blocks.program_end`, refuse) and
  `Capability::ProgramForm` (`program.percent`, `options.o_number`, `blocks.program_start`;
  emulate: added where declared, none otherwise).
- The Vectric importer writes `[blocks.program_end] mode = "noop"`, because the imported footer
  carries the source's own end code. A post imported before this change (`origin =
  "imported"`) with no `program_end` gets an implicit no-op end and a "post definition" warning
  to import it again (the maintainer's decision); a hand-written post without one is refused.
- Built-in posts move to version 1.1 (`fluut/gcode`, `fluut/linuxcnc`, `fluut/grbl`).

## #81: tool length offset method

```toml
[tool_length]
method = "g43_h"         # g43_h | g43_1 | none; default g43_h (RS-274/NGC)

[blocks.tool_length]     # written after `tool_change` when the stored length is applied
lines = ["G43 H[T]"]
```

- Root: `method = "g43_h"`, no `tool_length` block (today's output, no length code).
  LinuxCNC: its literal `G43 H[T]` patch of `tool_change` becomes the `tool_length` block (same
  output). grbl: `method = "g43_1"` (no `tool_length` block; FluutCAM never writes G43.1 from its
  tool library).
- Validation: `tool_length` with lines is an error for `g43_1` and `none` (Masso would skip such a
  line silently). A no-op `tool_length` is allowed (a post that puts G43 on the M6 line).
- Engine hook for #80: `Emitter::length_at_change() -> LengthAtChange { Offset, Operator,
  Missing }`. Today it follows the method alone: `g43_h` → `Offset` (the block is written when
  set), `g43_1` → `Operator`, `none` → `Missing`. #80 derives it from the tool change style:
  G43 H only with "M6, automatic with a tool table"; with "semi-automatic with touch off" only
  where the controller needs G43 to apply the touch off; Masso (`none`, automatic) is trusted.
- `Missing` with a second tool: refused (`Capability::ToolLength`, fallback refuse), naming the
  Setup and toolpath of the change: it needs one file per tool or a pause with a Z re-probe,
  which #80 adds. One tool is fine.
- Deliberate fix: a split file starts with a header that cancels the length offset (`G49` in the
  root header) while the tool stays loaded, so the engine writes `tool_length` again after the
  header of every later file when the length is an offset.

## Tasks

1. Plan (this file). Commit.
2. #79, test first: post validation (`program_end` required, no-op allowed, removed refused,
   `o_number` type), emitter order and line numbers, split files, `%` and O; goldens per end form
   (M30 root, M2 child, no-op, `%` with O number); importer output. Implement, bless the goldens,
   check the diffs are only provenance lines, wiki (Machines-and-Posts, Post-G-code,
   Import-Posts), spec 05, UAT cases. Six checks. Commit (`#79`).
3. #81, test first: validation per method, LinuxCNC output unchanged, `none` refusal with two
   tools, one tool fine, `g43_1` writes nothing, split file re-applies the offset. Implement,
   wiki, spec 05, UAT. Six checks. Commit (`#81`).
4. Merge `origin/main`, rerun all six checks, report.
