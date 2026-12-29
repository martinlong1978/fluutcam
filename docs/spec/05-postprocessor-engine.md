# 05 — Post-Processor Engine

## 5.1 Concept

Many CAM products use flat, declarative post-processor templates, one self-contained file per
machine. Most of their content is repeated from file to file, because G-code is largely the
same across controllers.

FluutCAM keeps the declarative approach and adds three things:

1. **Layering.** A post extends a parent and may add mixins. Broad definitions (RS-274 G-code,
   then a controller dialect) are refined by more specific ones (vendor, machine, user). §5.2.
2. **Vectric-style templates.** Blocks named by toolpath event, with lines containing
   `[PLACEHOLDER]` variables, and per-word formatting as in Vectric `VAR` definitions. The
   placeholder names follow Vectric's, so imported Vectric posts convert directly (§5.10.1).
3. **Typed segments.** The engine receives lines, arcs, helices, rotary sweeps and splines
   (03 §3.4), and declares per post which of these the controller accepts. §5.5.

Posts stay declarative. There are no loops and no general scripting. Conditional lines use a
small expression language (§5.4.3). This keeps posts safe to share and easy to diff.
Procedural posts from other products run only through the sandboxed host in §5.10.3.

## 5.2 Layering and resolution

### 5.2.1 Layer tree

```
fluut/gcode                       RS-274/NGC core: words, modal groups, G0/G1/G2/G3, G17-19
├─ fluut/fanuc                    Fanuc dialect: O-number, %, G43 H, M6 Tn, G28 home
│  ├─ fluut/haas                  Haas specifics
│  └─ …
├─ fluut/linuxcnc                 G64 blending, G93, O-codes off, T M6 G43
├─ fluut/grbl                     no tool change, limited words, $-settings, laser M4
│  └─ vendor/openbuilds-blackbox
├─ fluut/reprap                   RepRapFirmware 3 on a Duet board; T macros, M291 prompts (#39)
│  └─ fluut/reprap-4x
├─ fluut/marlin                   Marlin 2; one file per tool, build options off by default (#39)
├─ fluut/mach3                    also Mach4, UCCNC
├─ fluut/masso                    Masso G3; each mode on its own line (#40)
│  └─ fluut/masso-4x
├─ fluut/centroid                 Centroid CNC12: Acorn, Hickory, Oak (#40)
│  └─ fluut/centroid-4x
└─ …

mixins (feature fragments, combinable):
  fluut/mixin/inch                programs in inches: G20, four decimals (#88)
  fluut/mixin/rotary-a            a rotary axis named A: its words, rotary block, index turn, G93 feed
  fluut/mixin/rotary-b, -c        the same for an axis the controller names B or C (#88)
  fluut/mixin/atc                 automatic tool change sequence
  fluut/mixin/no-arcs             linearize all arcs
  fluut/mixin/coolant-m7-m8
  fluut/mixin/laser
```

Users normally extend the built-in layers. They can also change them: each is a file in the folder
`built-in` of the user folder (D06 §4.1a, #226). An update never replaces a changed file, a program
made with one says so (§5.9), and a file with an error stops what uses it. A built-in layer change
ships as a new version.

### 5.2.2 Merge rules

Resolution order (each later step wins):

```
resolve(post):
    base   = post.extends ? resolve(post.extends) : empty
    for m in post.mixins: base = merge(base, resolve(m))
    result = merge(base, post.own_layer)
    if posting for a machine: result = apply(result, machine.post_overrides)   // 02 §2.3
    validate(result)                                                          // §5.2.5
```

| Item kind | Merge |
|---|---|
| Scalar (`output.extension`, `words.X.decimals`, …) | child replaces |
| Table (`words.X`, `arcs`, `rotary`) | deep merge by key |
| Block (`blocks.header`, …) | `mode = "replace"` (default), `"append"`, `"prepend"`, `"remove"`, `"noop"`, or `"patch"` |
| Block line with `id` (`mode = "patch"`) | child may `replace_line`, `remove_line`, or insert `before`/`after` that id |
| Other arrays | child replaces |

Line ids allow precise overrides without copying a whole block:

```toml
# parent (fluut/fanuc)
[blocks.header]
lines = [
  { id = "pct",   line = "%" },
  { id = "units", line = "[UNITS]" },
  { id = "safe",  line = "G17 G40 G49 G80 G90" },
]

# child
[blocks.header]
mode = "patch"
replace_line = { safe = "G17 G40 G49 G80 G90 G94" }
after        = { units = ["G54"] }
```

`"remove"` leaves the block unset: the engine behaves as if the post had no such block and falls
back (§5.5). `"noop"` declares that the block writes nothing: the block counts as set, and the
engine does not fall back. A block whose output moves the machine or changes the cut (motion and
`first_*` blocks, the `cycle_<kind>` blocks, `cycle_point`, `cutter_comp_*`, `rotary_index`, `manual_nc`)
cannot be a no-op.

Rules:
- Missing parent or mixin: error. Never fall back silently.
- Cycle in `extends`: error. Maximum depth 16.
- Two mixins setting the same key: the later mixin wins, and the resolver reports the conflict
  as a warning.

### 5.2.3 Machine post overrides

A machine (02 §2.3) MAY override resolved post keys by path (`"words.F.decimals" = 0`). This keeps
small machine-specific differences out of the post tree.

### 5.2.4 Lessons from Vectric `POST_BASE`

Vectric supported post inheritance with `POST_BASE` and removed it after V11.0 because it
"caused problems" (Vectric migration guide; no detailed reason given). Failure modes such a
feature invites, and the rules that address them:

| Failure mode | Rule |
|---|---|
| Editing a base silently changes every child's output | `extends` names a major version (`@1`; versions are `major.minor`, only a major bump may change output). A built-in layer changes only with a new FluutCAM or by the user's own hand, which the program's header then says. Each posted program records the exact resolved layer versions (§5.9). When a base changes, dependent posts are flagged "changed since last verified". |
| Base file missing or renamed on another PC | Missing parent is an error (§5.2.2). Projects store the resolved post snapshot, so a project still posts identically on a machine without the library. |
| Nobody can tell where a line came from | `explain` view: for every block line and word setting, show the layer that supplied it. |
| Need to share one file | `flatten` export: writes a standalone post with no `extends`. |

### 5.2.5 Validation

The resolved post MUST be checked for: undefined placeholders, blocks required by enabled
capabilities (e.g. `arc_cw` when `arcs.enabled`), a `program_end` block (lines or a no-op: every
post declares how its program ends, #79), a `[dialect]` section (§5.5.3, #87), inconsistent
limits (e.g. a `centre_mode` whose `max_sweep_deg` is 0, or above 180 for `r`), arc and helix
blocks without the centre words of their planes and form (#85), and unknown keys. Errors block
posting. Warnings are shown.

## 5.3 Words

Equivalent of Vectric `VAR NAME = [VO|WO|CS|VF|MX]`:

```toml
[words.X]
placeholder = "X"          # [X] in templates                    (Vectric VO)
when        = "changed"    # always | changed                     (Vectric WO)
prefix      = "X"          #                                      (Vectric CS)
decimals    = 3            #                                      (Vectric VF)
scale       = 1.0          #                                      (Vectric MX)
sign        = "negative"   # negative | always
trailing_zeros = false
leading_zero   = true      # "0.5" vs ".5"
pad_width   = 0
```

Global number settings: `output.decimal_char`, `output.line_ending`
(Vectric `LINE_ENDING`), `output.substitute` (replacements in every output line),
`output.substitute_values` (replacements only in user text put into a line: tool, toolpath,
Setup and machine names, the file notes, a manual NC comment, the date and time; Vectric
`SUBSTITUTE`).

The program text form (#84, D18 gap 7): `output.characters` (`ascii`, printable ASCII, by default;
or `unicode`) is what the controller reads. User text is mapped into it after
`substitute_values`, from a built-in table (a letter with a mark becomes the letter, typographic
punctuation its plain form, a line break or tab a space), with a warning; a character with no
replacement stops the post. `comments.styles` lists the comment forms the controller reads
(`parentheses`, `semicolon` to the end of the line, `colon_line` for a line that starts with
`:`, `apostrophe`), the engine's own comments in the first; `comments.nesting` says whether
parentheses nest, and where they do not, a parenthesis in user text inside a comment in
parentheses is written as a square bracket, with a warning. `output.max_line_length` (0 for no
limit) is the longest line: a longer comment is shortened or left out, with a warning, the
engine's own comment lines are wrapped, and a line of codes that is still too long stops the
post. `line_numbering.maximum` is the controller's highest line number: numbering starts again
after it, with a warning.

### 5.3.1 Modal state

The engine tracks modal groups (motion, plane, distance mode, feed mode, units, cutter
compensation, tool length offset). A word or G-code marked `modal = true` is emitted only when
its group changes. This generalizes Vectric's `FIRST_*` block pairs.

## 5.4 Blocks

### 5.4.1 Events

| Block | Fired when | Vectric equivalent |
|---|---|---|
| `program_start` | first lines of every file, after `%` and the program number, before the provenance comments (#79) | — |
| `header` | program start | `HEADER` |
| `footer` | program end, before `program_end` | `FOOTER` |
| `program_end` | the controller's end code, last before the closing `%`; required, may be a no-op (#79) | — |
| `tool_change` | tool differs from previous, with an M6 tool change style (#80) | `TOOLCHANGE` |
| `tool_length` | after the tool change, and after the header of each later file of a split program, when the controller applies the stored length (§5.6; `tool_length.method = "g43_h"`, #81) | — |
| `tool_pause` | the stop that names the next tool, with the "pause" style, after the engine's safe retract and park (#80); not a no-op | — |
| `tool_probe` | the Z re-probe after `tool_pause` as a stop, when the machine asks for it or the post has no length offset (#80); not a no-op | — |
| `tool_probe_cycle` | the Z re-probe as a probing cycle to the machine's touch plate, in place of `tool_probe`, where the post sets `probe.g38_2` (#80); `[PROBE_X]`, `[PROBE_Y]`, `[PROBE_DEPTH]`, `[PROBE_FEED]`, `[PLATE_THICKNESS]`; not a no-op | — |
| `path_control` | after `header` in each file, where the option `path_control` asks for an exact stop or a blend the controller has (#85); `[EXACT_STOP]`, `[BLEND_TOLERANCE]`, `state.path_control`, `state.blend_tolerance` | — |
| `setup_start` | each Setup | — |
| `rotary_index` | indexed Setup start: move rotary axis to the index angle, after the turn retract (§5.6) | — |
| `rotary_clamp` / `rotary_unclamp` | once the axis has turned / before it turns (§5.6, #69); `[CLAMP_CODE]`, `[UNCLAMP_CODE]`: the machine's codes, which are written as lines of their own where the block is unset; not a no-op | — |
| `setup_end` | each Setup | — |
| `toolpath_start` | each Toolpath | `NEW_SEGMENT` |
| `toolpath_end` | each Toolpath | — |
| `spindle_on` / `spindle_off` | spindle state change | `SPINDLE_ON` |
| `coolant_on` / `coolant_off` | coolant state change | — |
| `rapid` | rapid move | `RAPID_MOVE`, `INITIAL_RAPID_MOVE` |
| `feed` | linear cutting move | `FEED_MOVE`, `FIRST_FEED_MOVE` |
| `plunge` | linear move with downward tool-axis component | `PLUNGE_MOVE`, `FIRST_PLUNGE_MOVE` |
| `retract` | retract move | `RETRACT_MOVE` |
| `arc_cw` / `arc_ccw` | ArcSegment | `CW_ARC_MOVE`, `CCW_ARC_MOVE` (+ `FIRST_`) |
| `helix_cw` / `helix_ccw` | HelixSegment | `CW_HELICAL_ARC_MOVE`, … |
| `rotary` | RotarySegment | (wrapped `FEED_MOVE` with `[A]`) |
| `spline` | SplineSegment | — |
| `feed_change` | feed value changes | `FEED_RATE_CHANGE` |
| `dwell` | dwell | `DWELL_MOVE` |
| `cutter_comp_left` / `cutter_comp_right` / `cutter_comp_off` | start / end of a pass with control or wear compensation (G41/G42/G40) | `CUTTER_COMP_LEFT/RIGHT/OFF` |
| `cycle_drill` / `cycle_spot` / `cycle_peck` / `cycle_chip_break` / `cycle_tap` / `cycle_ream` / `cycle_bore` | first hole of a run of one kind (each hole, for a kind in `cycles.every_hole`): the canned cycle in the controller's words (§5.5.4, #86); not a no-op | — |
| `cycle_point` | each further hole position | — |
| `cycle_end` | after the last hole (G80) | — |
| `manual_nc` | `manual_nc` toolpath: stop, optional stop, comment, dwell, pass-through. With `spindle.restart_after_stop`, `spindle_on` and the start delay come again after a stop or optional stop, before the next move, dwell or passed-through code; not where the spindle is switched off first (#38 to #40) | — |
| `comment` | setup/toolpath/tool comments | — |

`first_*` variants (e.g. `first_feed`) MAY be defined. They fire for the first move of a type
after a different motion, and again when the feed changes (so a post that writes F only in its
`first_*` blocks, as many Vectric posts do, never runs on at a stale feed). Most posts do not need
them, because modal tracking (§5.3.1) handles the common case.

### 5.4.2 Placeholders

Placeholder names follow Vectric so imported posts keep working: `[X] [Y] [Z] [A] [B]`,
`[I] [J]` (the centre as `arcs.centre_mode` says: incremental or absolute; no value with `r`),
`[IA] [JA]` (absolute centre in any form), `[F] [FP] [FC]`, `[S]`, `[T]`,
`[TP]`, `[N]`, `[TOOLNAME]`, `[TDIA]`, `[SAFEZ]`, `[XH] [YH] [ZH]`, `[XMIN] … [ZMAX]`,
`[DATE] [TIME]`, `[TOOLPATH_NAME]`, `[FILE_NOTES]`, `[FI]` (inverse time), `[Radius]`.

Additions: `[K]`, `[KA]` (third arc centre word for XZ/YZ arcs), `[R]` (only with `centre_mode = "r"`), `[PLANE]` (G17/G18/G19),
`[MACHINE_NAME]`, `[SETUP_NAME]`, `[WORK_OFFSET]`, `[INDEX_A]`, `[INDEX_B]`, `[INDEX_C]` (the index angle, for the letter of the machine's axis only; another one is left out with its letter), `[CLAMP_CODE]`, `[UNCLAMP_CODE]`, `[UNITS]` (G21 or G20, by `output.units`), `[POST_ID]`, `[FLUUT_VERSION]`,
`[LBRACKET]`, `[RBRACKET]` (literal `[` and `]`).

Values as in Vectric:

- `header` sees the values of the program's first Setup and first toolpath that moves (tool,
  spindle speed, feeds, names), so a post can set up the first tool there.
- `[N]` is the program's line number: it starts at `line_numbering.start`, advances by
  `increment` on each line that contains `[N]`, and restarts after `maximum`. It does not count as
  a word when a line of suppressed words is dropped (D10 §3.1). It is independent of
  `line_numbering.enabled`, which numbers every line by itself.
- `[XH] [YH] [ZH]` are X0, Y0 and the highest safe Z of the program's toolpaths, never the work
  zero, so a rapid to the home position stays clear.

### 5.4.3 Conditional lines

```toml
[blocks.tool_change]
lines = [
  "M5",
  { when = "machine.tool_changer == 'atc'",    line = "T[T] M6" },
  { when = "machine.tool_changer == 'manual'", line = "M0 (Change to [TOOLNAME])" },
  "G43 H[T]",
]
```

**[DECIDED — OQ-14]** A small own expression language, parsed in Rust. No assignment, loops,
user functions, or access outside the context paths below.

```ebnf
expr     = or ;
or       = and , { "||" , and } ;
and      = not , { "&&" , not } ;
not      = [ "!" ] , cmp ;
cmp      = sum , [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) , sum ] ;
sum      = term , { ( "+" | "-" ) , term } ;
term     = unary , { ( "*" | "/" ) , unary } ;
unary    = [ "-" ] , atom ;
atom     = number | string | "true" | "false" | path | call | "(" , expr , ")" ;
path     = ident , { "." , ident } ;           (* roots: tool machine setup toolpath state;
                                                  machine.tool_change is the style id, #80;
                                                  machine.homed is a boolean, #172 *)
call     = ( "abs" | "round" | "min" | "max" ) , "(" , expr , { "," , expr } , ")" ;
string   = "'" , { char - "'" } , "'" ;
```

Types: number (`f64`), string, boolean. Comparing different types is a validation error at post
load (§5.2.5), as is an unknown path. Evaluation cannot fail at run time.

## 5.5 Capabilities and limits

```toml
[arcs]
enabled        = true
planes         = ["XY", "XZ", "YZ"]        # or ["ANY"]; others are linearized
centre_mode    = "ijk_incremental"         # ijk_incremental | ijk_absolute | r (#85); the
                                           # option arc_form decides where the post has it
min_radius     = 0.05                      # Vectric MIN_ARC_RADIUS
max_radius     = 5000                      # Vectric MAX_ARC_RADIUS
# the largest sweep of one line per centre form; 0: the controller does not read the form
max_sweep_deg  = { ijk_incremental = 360, ijk_absolute = 0, r = 180 }    # r at most 180
radius_tolerance = 0.002                   # controller's start/end radius check (§5.8)

[helix]
enabled = true
planes  = ["XY"]

[path_control]                             # #85: exact stop and blending between moves
codes     = ["G61", "G61.1", "G64"]        # the ones the controller has
tolerance = "program"                      # the unit of G64 P: program | inch | none

[rotary]
enabled            = true
max_angle_per_line = 90                    # Vectric MAXIMUM_ROTATION
linear_with_rotary = true                  # X/Z interpolated in the same line

[spline]
enabled = false                            # not in v1 (OQ-07)

[cycles]                                   # #86; the kinds are declared by their cycle_<kind> blocks
every_hole = []                            # kinds whose block is written at every hole
tap_feed   = "per_minute"                  # F of a tap: per_minute (G94) | per_revolution (G95)

[tool_length]                              # #81
method = "g43_h"                           # g43_h | g43_1 | none; default g43_h
touch_off_g43     = false                  # m6_touch_off: G43 applies a touch off (#80)
m6_applies_length = false                  # m6_tool_table without G43: M6 applies it (Masso)

[tool_change]                              # #80: the machine's style must be one of these
styles  = ["one_file_per_tool", "pause", "m6_touch_off", "m6_tool_table"]
                                           # undeclared: ["one_file_per_tool"]
m6_note = ""                               # shown beside the machine setting with an M6 style

[machine_moves]                            # #80
g53 = true                                 # G53 G0 in machine coordinates
needs_z_top = false                        # G53 only where the machine gives its Z travel top:
                                           # machine Z zero can be the table; else the retract
                                           # is in work coordinates, with a warning (#39)
g53_alone = false                          # G53 is a rapid by itself: no G0 beside it (#40)

[park]                                     # #80, D18 "Park and home"
g28      = "stored"                        # stored | homing | none
g30      = "stored"                        # stored | none
method   = "g30"                           # g28 | g30 | g53 | none: how a pause, and
                                           # the program end of a machine that parks, park
position = [0, 0]                          # g53: machine X and Y, mm

[probe]                                    # #80
g38_2 = false                              # G38.2 and setting the work Z: tool_probe_cycle

[work_offsets]                             # #82: a Setup's offset must be one of these
codes    = ["G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3"]
                                           # undeclared: ["G54"]
numbered = [{ prefix = "G54.1 P", first = 1, last = 500 }]
                                           # prefix + whole number; the prefix's last word
                                           # is the number's letter, listed in dialect.words

[program]
percent = false                            # `%` first and last in every file (#79)

[options.o_number]                         # only where the controller reads a program number
type = "number"                            # whole, >= 0; 0 writes no O line; [words.O] formats it
default = 0
help = "Program number, written as O<n> at the start of the program."

[output]
max_file_size = 0                          # 0 = no split; Vectric TAPE_SPLITTING
max_segment_length = 0                     # Vectric MAXIMUM_LENGTH
max_line_length = 256                      # #84: characters a line; 0 = no limit (grbl 80)
characters = "ascii"                       # #84: ascii | unicode

[comments]                                 # #84: the forms the controller reads
styles  = ["parentheses"]                  # parentheses | semicolon | colon_line | apostrophe
nesting = false                            # parentheses in parentheses

[line_numbering]
maximum = 99999                            # #84: the controller's highest N (grbl 9999999)
```

A segment type or geometry the post cannot accept is linearized to the segment's own machining
tolerance. Output therefore stays valid for every controller.

### 5.5.1 Fallbacks and warnings

Each capability has one fallback: **emulate** (equivalent moves), **refuse** (posting stops with a
message naming the Setup, the toolpath and what is missing) or **drop** (left out with a
warning). Every fallback that changes what the machine does is a warning. Warnings are grouped
per kind after posting ("arcs written as lines: 214 moves in 3 toolpaths"), with one detail line
per Setup, toolpath and reason. Today: arcs and helixes the post cannot write become lines with a
warning; sweeps are split, canned cycles expanded and index turns made with a rapid without a
warning (the same motion); tapping, controller compensation and rotary moves are refused; dwells
and manual NC items without a block are dropped with a warning. The capability table and the
phase 2 additions are in D18.

Every move written differently from the toolpath is a warning (#91): splines as lines; arcs and
helixes as lines when in a tilted plane, rapid, failing the radius check after rounding or too
short for the decimals.

A native canned cycle goes from hole to hole in a straight line at the plane it returns to
(§5.5.4). It is used for that move only where the toolpath makes the same move; where the toolpath
goes at another height or round something, the cycle ends, the toolpath's links are written as they are and the cycle starts
again (#99). The posted program never moves lower than the toolpath. An indexed Setup turned to
an angle other than a whole number of turns is refused, naming the Setup, by a post without
the machine's rotary axis (#100, #88); a Setup at 0 degrees posts with any post.

A longer arc than `max_sweep_deg` is split into equal parts without a warning. An arc in the R form
is split further until every part, solved as a controller does from the rounded ends and R, is
within the toolpath's tolerance; where parts of 5 degrees are not, posting stops with the
capability `arc_form`. An exact stop or a blend that `path_control.codes` does not cover is dropped
with a warning, and so is a blend tolerance where `path_control.tolerance = "none"`; one warning
for the program, however many files it has (#85).

### 5.5.2 Post options

```toml
[options.spindle_start_delay]
type    = "number"        # number | text | choice | bool
default = 0
min     = 0               # number only, optional
max     = 60
unit    = "s"             # number only, optional
label   = "Spindle start delay"   # optional, else the option's name
help    = "How long to wait after the spindle starts."
# choices = [...]         # choice only
# choice_labels = { ... } # choice only, optional: a name for each choice
# value = 2               # set by a child, a mixin or a machine
```

The value in use is `value`, else `default`. A child post or mixin may set `value` or change
`default`; a machine sets `"options.NAME.value"` in `post_overrides` (§5.2.3). Templates read
`[option.NAME]` in a line (a `unit` of `mm` or `mm/min` is converted to the program's unit, any
other is written as given; a `bool` option is a compile error there) and `option.NAME` in a
condition, always in the declared unit. Missing type, default or help, a value of the wrong type, out of
range or not among the choices are validation errors (§5.2.5). A value for an option no layer
declares is a warning and is ignored. `label`, `choice_labels` and `help` change no output:
the Machines window builds its form from them (02 §2.3) and shows them as plain text, never as
markup. They are one line each, except `help`. A `unit` of `mm` or `mm/min` is shown and typed in
the project's unit, while the value stays in the declared one; another unit is shown as it is.
Settings-dependent controller behaviour (for example Mach3's
dwell unit) is an option with the controller's documented default.

The engine reads six options itself, where the post declares them: `o_number` (#79),
`spindle_start_delay` (#83), `arc_form` (a choice of centre forms, which decides
`arcs.centre_mode`), `cycle_return` (#86, §5.5.4), `path_control` (a choice of `none`, `exact_stop` and `blend`) and
`blend_tolerance` (mm, converted to the controller's unit) (#85).

### 5.5.3 Dialect (#87)

Every post declares what its controller accepts that no other key covers; posting reads each
output line against it. Lines with anything else stop the post: no file is written, and the
error (`EmitError::Dialect`) holds every such line, grouped by reason in the order each reason
first happened, each line with its Setup, toolpath, file and line number and text; ten lines
are kept per reason (`DIALECT_LINES_LISTED`) and the rest counted. The session gives one
`post.dialect` diagnostic per reason, its summary first and a line per detail. A refusal
(§5.2.5, `Fallback::Refuse`) stops the emitter, so it is reported alone, before any line.

```toml
[dialect]
g_codes       = ["G0", "G1", "G4", "G17", "G90", "G94"]
m_codes       = ["M0", "M3", "M5", "M30"]
axes          = ["X", "Y", "Z"]            # the axes the controller moves (#88)
words         = ["I", "J", "F", "S", "T", "P", "N"]  # letters besides G, M and the axes
integer_words = ["N", "T"]                 # a decimal is refused
max_digits    = 0                          # most digits in one number; 0 = no limit
max_angle     = 0                          # largest A, B or C either way, degrees; 0 = no limit
# tool_numbers = [1, 100]                  # the first and last T of the spindle's tools, where the
                                           # others mean something else (Masso, #40); unset = no limit
percent       = false                      # a `%` line the post's own blocks write
one_code_per_line = false                  # a second G or M code in a line is refused (#39)
quoted_strings    = false                  # a word's value can be text in double quotes (#39)
message_codes     = []                     # M codes whose line holds a message after them (#39)
```

- `one_code_per_line`: for a controller that reads one code in each line and takes the rest as its
  parameters (Marlin). `G53` before G0 or G1 is still one.
- `quoted_strings`: `P"text"` is one word. A double quote inside is written twice, and user text
  in the quotes gets that, and a single quote twice, from the engine (RepRapFirmware's `M291`).
- `message_codes`: codes such as Marlin's `M0 text`. The text runs to the end of the line or to a
  comment. A capital letter of the post's words or axes with a number after it is refused there,
  since the controller could read it as a word (`M0 Mount HSS6` holds `S6`). Each code must also be
  in `m_codes`.

The codes another declaration covers are accepted only where it declares them, and are not
listed in `[dialect]` (`dialect::governed`): G2 and G3 (`arcs.enabled` or `helix.enabled`), the
cycle codes (the `cycle_<kind>` blocks that write them), G98 and G99 (`options.cycle_return`), G95
(`cycles.tap_feed`), G41 and G42 (the cutter compensation blocks), G43
and G43.1 (`tool_length.method`), G53 (`machine_moves.g53`), G28 and G30 (`park`), G38.2
(`probe.g38_2`), G61, G61.1 and G64 (`path_control.codes`), G93 (`feed.rotary_method`), M6
(a style of `tool_change.styles` with M6, and a `tool_change` block that writes it), G54 to G59.3 and
G54.1 (`work_offsets`), G20 and G21 (`output.units`), O (the
`o_number` option) and `%` (`program.percent`). A line is read as the controller would: comments
in the post's comment form are skipped; the rest must be words (a letter, optional blanks, a
number). G28 with bare axis letters is accepted where `park.g28 = "homing"`. An imported post
declares the codes and letters its own lines write (§5.10.1).

A layer changes its parent's lists without copying them: `add_<list>` and `remove_<list>`
for `g_codes`, `m_codes`, `axes`, `words` and `integer_words` (the `PostMerger` merges `[dialect]`
layer by layer). A layer's own keys replace the parent's values first, then its removals
and its additions apply. Codes compare by value (`G00` is `G0`); an added code already listed
is kept once. Removing a code the list does not have, naming a code in both keys, or an
`add_`/`remove_` key for another list is a merge error. Machine post overrides take the same
keys (`"dialect.add_g_codes" = [...]`), applied after the post's layers.

**Units (#88).** The program's unit is `output.units`. Its word is `[UNITS]`, which the root's
header writes; a post does not list G20 or G21. The check accepts only the post's own one, so a
template line or a pass-through item that sets the other unit stops the post, as every later move
would be 25.4 times too large or too small. An inch post without a unit word in its blocks loads
with a warning. A value without a word format of its own has 3 decimals in mm and 4 in inches.

**Axes (#88).** `axes` is the post's axis list: X, Y and Z always, and the rotary axes it writes, of
A, B and C. Axis letters are not listed in `words`. A listed rotary axis must be turned by the
blocks, else the post is invalid: with `rotary.enabled` the `rapid` and `rotary` blocks (and their
`first_*` variants) write its word, and `rotary_index`, where it is set, its `[INDEX_A]`,
`[INDEX_B]` or `[INDEX_C]`; without `rotary.enabled` a `rotary_index` block is needed.
`rotary.enabled` needs a rotary axis in the list. An imported post lists the axes its lines write,
and these are not errors for it: a Setup it cannot turn is refused.

### 5.5.4 Canned cycles (#86)

```toml
[blocks.cycle_peck]
lines = ["[CYCLE_RETURN] G83 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] Q[CYCLE_Q] [F]"]
```

A post declares a cycle by giving its `cycle_<kind>` block lines, in the controller's own words.
Any other kind is expanded into rapids, feeds and dwells, and so is one whose active lines do not
write `[CYCLE_Z]`, or have no word for the dwell the toolpath asks for. Tapping is never expanded:
it is refused, naming the Setup and the toolpath.

- **Placeholders.** `[CYCLE_X]` and `[CYCLE_Y]` (the hole, always written, where `[X]` and `[Y]`
  leave out what does not change; #40), `[CYCLE_Z]`, `[CYCLE_R]`, `[CYCLE_Q]` (the peck; for a tap a whole number
  above the depth from the R plane, so that it is one pass), `[CYCLE_P]` and `[CYCLE_P_MS]` (0 for no dwell), `[CYCLE_GAP]` (the back-off between
  pecks: `chip_break_retract`, or 0.5 mm for a peck, and at most half the peck), `[CYCLE_F]`,
  `[CYCLE_PITCH]` and `[CYCLE_RETURN]` (G98 or G99). Conditions read `cycle.kind` and
  `cycle.dwell` (s).
- **Validation.** Each line with `[CYCLE_Z]` also writes `[CYCLE_R]` and `[CYCLE_RETURN]` (not for
  a kind in `cycles.every_hole`), `[CYCLE_Q]` for a peck or a chip break, and the feed or
  `[CYCLE_PITCH]` for a tap. G93, G94, G95, G98 and G99 are not allowed as text in these blocks:
  the engine writes the feed mode and counts on the return plane. `cycle_point` is required unless
  every kind is in `every_hole`, and `cycle_end` always.
- **Return plane.** The option `cycle_return` is a choice of `r_plane` (G99, the default) and
  `initial` (G98); its choices are what the controller has. A post that declares no cycle does not
  have the option, whichever layer declares it: loading drops it, and reports a value set for it
  as for an undeclared option (#115). The heights between holes are the
  toolpath's in both, and the same as in expanded moves. With G98 the engine leaves the last rapid
  down to the R plane to the cycle, so that the cycle starts, and returns to, the height of the
  links; links at another height end the cycle.
- **`cycles.every_hole`.** Kinds whose block is written at every hole, for a code that does not
  stay in effect (G33.1). The tool is at the R plane over the hole first, and the links are written
  as moves.
- **Tapping.** The feed is the spindle speed as the program writes it (clamped to
  `spindle.min_rpm` and `max_rpm`, rounded as the S word) times the pitch. `cycles.tap_feed =
  "per_revolution"` writes the pitch as F instead, between G95 and G94 lines of the engine. F and
  the pitch get the decimals that keep the tap within 0.005 mm of its thread over the hole's
  depth. Posting refuses a tap with no pitch or speed, on a spindle the program does not switch,
  or with a feed above `feed.max` (it is not clamped). A dwell its lines cannot write is dropped
  with the warning "dwells left out".

## 5.6 Emission algorithm

```
post = resolve(project.post or machine.post)                  // 02 §2.1; one named for the run wins
       with machine overrides                                 // §5.2
validate(post)                                                // §5.2.5
emit % (program.percent), O<n> (option o_number > 0), block program_start, provenance
emit block header
for setup in setups:                                          // machining order (03 §3.9)
    if post.work_offsets has no setup.work_offset: refuse      // #82, names the Setup
    if setup.approach == top or setup.work_offset is not that of the Setup before:
        if the tool has moved:
            safe retract (G53 Z to the top of the travel)     // #158, #195
    emit block setup_start                                    // work offset in the post's form
    z = max(setup.turn_z if setup.kind in (indexed, rotary),  // turn clearance (03 §3.9.5)
            setup.approach.over)                              // over the fixtures of both Setups, #158
    if z and the tool has moved and it is not at the top:
        emit block rapid with only [Z] = z
    if setup.kind == indexed and the place of the tool is unknown:
        rise to z or higher                                   // see "First moves" below, #170
    if setup.kind == indexed:
        emit block rotary_unclamp
        emit block rotary_index                               // [INDEX_A] = resolved angle (03 §3.9.5), machine's sign
        emit block rotary_clamp
    for tp in setup.toolpaths:
        if tp.tool != prev_tool:
            if style not in post.tool_change.styles: refuse        // #80
            emit spindle and coolant off
            match style:                                              // #80
                m6_touch_off | m6_tool_table: emit block tool_change
                one_file_per_tool: if prev_tool: park at end, footer, program_end, new
                                   file (frame, provenance, tool comments), header,
                                   setup_start, turn retract and index of the Setup
                pause: if prev_tool: retract and park, block tool_pause, then if
                       re-probing: block tool_probe_cycle with the machine's touch
                       plate where the post has probe.g38_2 (else block tool_probe,
                       with a warning), or block tool_probe; else a comment naming
                       the tool
            if length_at_change == offset: emit block tool_length
        emit block toolpath_start
        if tp is the first of the Setup that moves and setup.approach:
            emit rapid to X Y (and A) of its start with no Z   // then down
        if the place of the tool is unknown: rise, then rapid to X Y (and A) with no Z, then down
        // rotary_unclamp and rotary_clamp around the turns of tp: see "Clamp" below
        for pass in tp.result.passes:
            for seg in pass.segments:
                if not post.accepts(seg): seg_list = linearize(seg, seg.tolerance)
                else:                     seg_list = split(seg, post limits)   // sweep, angle, length
                for s in seg_list:
                    event = classify(s)          // rapid | feed | plunge | retract | arc_* | helix_* | rotary | spline | cycle_*
                    if feed changed and post has feed_change: emit block feed_change
                    emit block event             // placeholders formatted per §5.3, §5.8
        emit block toolpath_end
    emit block setup_end
emit spindle and coolant off; park at end
emit block footer
emit block program_end, then % (program.percent)
split file if output.max_file_size exceeded                   // each file: the whole frame, next O number
```

**Tool numbers (#167).** A tool change is written where the tool's number differs from the one in the
spindle. So different tools of a program with one number are refused before a line is written, with an
error that names both tools and a toolpath of each (`cam.tool.number_shared`); a calculation and the
window give it as a warning on those toolpaths. Two definitions that differ in cutting data only are
one tool.

**No number is no tool (#196).** A tool with the number 0, or with none, is refused in the same way for
every tool change style, with an error that names it (`cam.tool.number_missing`): `T0` is an empty
spindle on some controllers, and `H0` is no length.

**Tool change style (#80).** The machine's `tool_changer.style` (02 §2.3, default
`one_file_per_tool`) chooses how tools change; the post lists the styles its controller can do
in `tool_change.styles`, and a style it does not list is refused at the first tool. With no
machine the style is the post's first of `m6_tool_table`, `m6_touch_off`, `pause`, else
`one_file_per_tool` (the session takes the changer as automatic). The tool's length
(`length_at_change`):

| Style | Length written |
|---|---|
| `one_file_per_tool` | none: the operator zeroes each tool |
| `pause` | none when re-probing (`reprobe_z`, always where the method is `none`); else `tool_length` with `g43_h` |
| `m6_touch_off` | `tool_length` only with `touch_off_g43` |
| `m6_tool_table` | `tool_length` with `g43_h`; none with `m6_applies_length` |

An M6 style needs the `tool_change` block, `pause` the `tool_pause` and `tool_probe` blocks, and
`m6_tool_table` a tool table (`g43_h`) or `m6_applies_length`; a post that lists `m6_tool_table`
without either does not offer it, with a definition warning. Each file of one file per tool
starts, after the provenance comments, with `(Tool k of n: T<t> <name>)` and `(Follows T<t>:
<name>)`, `(First tool)` or, for a file split for size, `(Same tool as the file before)`. Each
later file of a split program, for size or for a tool, repeats the Setup's `setup_start` (its work
offset) after the header. Each file stands on its own: it restates every modal word that its moves
need, so the first cut of a file writes its `F` (also when the file before ended at the same
feed), and the first moves write their motion code, the plane and every axis word again, whatever
`when` the words have. A file that ends for size first rises with a rapid to the toolpath's
clearance height (the Z of its first start position, or the present Z if that is higher), so the
spindle stops with the tool clear of the stock. The next file, after its spindle and coolant
start, rapids to X, Y and the rotary angle of the pass's start at that height, then down to the
start, before the pass's first move, which can be a feed move; a move that would repeat the
position is not written. `machine.tool_change` in conditions is the style id.

"Retract and park" is `G53 G0 Z` to the top of a homed machine's Z travel (else a rapid to `[ZH]`
with the warning "safe retracts in work coordinates"), then the park by `park.method` (none
with the warning "parks left out"). A machine with `park.at_end` (02 §2.3) retracts and parks
before the `footer` of each program: the last file, and each file of one file per tool, not a
file split for size. A touch plate re-probe on a post without `probe.g38_2` is the
`tool_probe` stop with the warning "touch plate re-probes written as stops".

**First moves (#170).** The place of the tool is unknown at the start of each file, after a tool
change of any style, and after a stop, an optional stop or a typed code. The next move is then a
rise along Z alone: `G53` Z to the top of the travel on a homed machine whose post has it, else a
rapid with only `[Z]`, to the highest of the start of the toolpath, `setup.approach.over`, and
`setup.turn_z` where the axis turns. The start of a toolpath is above every fixture of its Setup.
Then come X, Y and the rotary angle with no Z, and then Z. The first turn of a program waits for
the rise. Where an `M6` style loads the first tool and the machine is not homed, no height in work
coordinates is known before the tool change, so the turn comes after it; only a manual NC item at
the start of the Setup makes the axis turn without a rise, with the warning `turns_before_rise`,
which tells the operator to raise the tool before the program starts (#206).

**Machine coordinates (#172).** On a machine that is not homed the engine writes no `G53`, `G28`
or `G30`: retracts go to `[ZH]`, parks are left out and the touch plate re-probe is the stop, each
with its warning. A line of a block or a typed code with one of these codes is refused like a line
that breaks the dialect. On a homed machine a program with one of them has the warning
`machine_coordinates`, and each file with one has a comment after its provenance.

**Another work offset (#195).** The way to a Setup whose work offset is not that of the Setup before
is always up, across and down, whatever fixtures there are: the safe retract in the old offset, the
new offset, the turn of an indexed Setup, a rapid with no `[Z]`, and then Z. Without `G53` (a post
without it, a machine that is not homed, or one with no Z travel for a post that needs it) the
retract goes to `[ZH]` in the old offset, with the warning `retracts_in_work_coordinates`; a turn
then rises to `setup.turn_z` or `[ZH]`, whichever is higher. A Setup of manual NC items only does
not move the tool, so without `G53` there is no second retract after it.

**One zero for each work offset (#194).** When a Setup has the work offset of an earlier Setup of
the program but its work zero is at another place on the part (more than 0.01 mm in X, Y or Z of
the model; on a rotary axis only X counts), the program needs a Manual NC stop between the last cut
in that offset and the Setup's first cut. Without one, posting stops (`setup.zero.shared_offset`);
a part held another way has `setup.part.turned` in its place. Two Sheets with one work offset need
the stop with any zeros, since they are two pieces of material (`setup.sheet.change`, #232). At that stop the engine writes
`coolant_off`, `spindle_off` and a comment that names the offset and the Setup before the
`manual_nc` block, and a post without that block cannot write the program. A Setup that begins with
such a stop goes to the safe retract first, since its own heights are not known yet.

**Z zero in each work offset (#180).** Where the operator sets Z zero for each tool (a pause that
applies no stored length, `M6` with a touch off that the controller does not keep in its tool
table), the engine notes for which tool each work offset was zeroed. Before a Setup whose offset has
no zero for the tool in the spindle, it stops the spindle and coolant and retracts in the offset
before. In the new offset it writes no height in work coordinates until the tool is zeroed there:
by the tool change, or by `tool_probe` when the tool stays. A post without that block is refused.
The touch plate is used in the program's first work offset only. With one file per tool, a comment
at the top of each file lists the offsets that need a zero for its tool.

**Files of a program (#182).** Each file of a program of several files has the comment
`File 2 of 3` after its provenance.

**Before the program is written (#174).** Posting is not stopped by a missing or bad simulation. The
window says which Setups that move the tool are not simulated, are out of date, or have errors in
their simulation (`Session::simulation_checks`), and lists the warnings of `machine_risks`: the
tool may meet a fixture or go below the stock, a face was left out, or the travel may end or is not known. The user
goes there, posts anyway or cancels. `fluut post` prints the warnings and a note that it does not
simulate. The warnings that need the results of all toolpaths come after the last one is calculated.

Setups that share a machine are posted into one program, in machining order. Setups on
different machines produce separate programs. The user MAY also post a single Setup or a single
Toolpath.

Linearization and splitting happen in the post engine. The toolpath stays exact and
machine-independent, so switching posts never needs recalculation.

**Turn retract.** A turns at the start of an indexed Setup (`rotary_index`) and on the first move
of a rotary Setup. Before either, the engine fires `rapid` with only `[Z]` set to the Setup's turn
height (03 §3.9.5), in the new Setup's work offset, whose zero lies on the rotary axis. The
program's first turn rises as "First moves" says. A post that wants a machine-coordinate retract as well can add it
to `rotary_index`.

A rotary post without a `rotary_index` block indexes with a `rapid` of the rotary axes alone (as
the turn retract fires `rapid` with only `[Z]`), so an indexed Setup is never cut at the old angle.

**Direction (#69).** Toolpaths and index angles turn the part right-handed about the axis (03
§3.9.3). With `axis.rotary.direction = "left_hand"` the engine writes every A value with the other
sign: the A word of each move, `[INDEX_A]` and `setup.index_a`. One function (`Emitter::a_word`)
does it. Nothing else changes, so the drawings and the simulation hold for both. The axis's
`limits_deg` are checked against A as it is written.

**The axis's letter (#88).** The path's rotary angle is the turn about the machine's rotary axis
parallel to X, and the program writes it with that axis's name in the machine file, A, B or C: the
word of each move and the index angle. A Setup that turns the axis (a rotary one, or an indexed one
at an angle other than a whole number of turns) is refused, naming the Setup, the axis and the post,
when the post does not have it. A rotary or indexed Setup on a machine whose only rotary axes lie
along Y, or whose axis has a name that is no such letter, is refused as
`setup.machine.rotary_axis`. Neither the machine file nor the toolpaths can describe an axis
along Z, or a second rotary axis. A toolpath that moves a second one is refused.

**Clamp (#69).** The codes are `axis.rotary.clamp` and `unclamp` (02 §2.3), through the blocks
`rotary_clamp` and `rotary_unclamp` where the post sets them, and go through the dialect check
like every line. The axis is clamped except where it has to turn:

- an index: `rotary_unclamp`, the turn, `rotary_clamp`, after the turn retract;
- a toolpath in which A turns at a feed: `rotary_unclamp` before its first move, `rotary_clamp`
  after its last, and neither in between;
- any other toolpath: `rotary_unclamp` before each rapid that turns A (several in a row count as
  one), `rotary_clamp` before the next move that does not. A canned cycle ends before the turn.

So the axis is clamped at every tool change, pause, park and file end. Each file is a program of
its own: the clamp's state is unknown at its start, so the first turn in it unclamps first, and a
later file of an indexed Setup (one file per tool, or a split for size) makes the turn retract
and the index again after its `setup_start`.

## 5.7 Rotary feed

How a controller reads F (the rule the engine follows, #116):

- In G93, F is one over the minutes the line takes, whatever moves. Every line that cuts needs F.
- In G94, F is units per minute along X, Y and Z where one of them moves. The rotary axis starts
  and stops with them, so its turn does not count in F. Where the rotary axis moves alone, F is
  degrees per minute.

So F in degrees per minute is right only on a line that turns and moves nothing else. On a line that
also moves X, Y or Z by a little, the axis would turn at its highest speed while the tool cuts.

| `feed.rotary_method` | Output | F | A cut that turns and moves at once |
|---|---|---|---|
| `inverse_time` (the default) | `G93`, F = 1/min (also `[FI]`) | 1 / t | Written like any other |
| `degrees` | `G94`, F in deg/min | angle / t | Refused: the message names the toolpath and says to set `inverse_time` |
| `linear_only` (imported posts) | `G94`, F as given | the toolpath's feed in the program's unit | Refused or warned about, see below |

**The time of a line.** t = L / feed, where L is the way of the tool tip on the part while it turns,
between the positions as they are written. With one radius r and no other move, L = r × angle (in
radians), so `degrees` gives F = feed / r × (180/π). With a move along X it is the helix. Where the
radius changes over the line, each moment counts at its own radius. A tip on the axis has no way: it
turns as many degrees per minute as the feed has mm. A cut that is shorter than the post's decimals
is not written, and the next line makes its way too. A rotary cut without a feed above 0 is refused.

**Digits.** F gets more decimals than `words.F` where it needs them to be within 0.1 % of its value,
so a slow cut is never written with F0. A large F, for a tiny move, is written in full. The scale of
`words.F` does not apply in inverse time. Ordinary moves keep the decimals of the word.

**Feed mode.** The engine writes `G93` before the first rotary cut and `G94` before anything that is
not a rotary move: an ordinary cut or rapid, a canned cycle, a manual NC item, the end of the toolpath
and the end of a file that is split. So tool changes and the program's end are in G94, and each file
writes its own `G93`. A rapid that turns the axis may stay in G93; it has no F. Where a post with
`inverse_time` has no `G94` in its header, the engine writes one after the header of each file. The
dialect check (§5.5.3) accepts G93 and G94 for such a post. Each line of its `rotary` and
`first_rotary` blocks that moves an axis must write `[F]` or `[FI]`, else the post is invalid.

**`linear_only`.** The engine works out by the rule above how long the controller takes for each
rotary cut. A toolpath with a cut that would run more than 2 times faster than it means is refused.
One with a cut that would run more than 1 % faster gives the warning "rotary cuts faster than the
toolpath". Both name the toolpath, the fastest turn asked for and the turn meant, in rev/min, and
`feed.rotary_method = "inverse_time"` as the fix. A cut that would run too slowly is not reported.

## 5.8 Number formatting and arc consistency

The post engine is the only place toolpath coordinates are rounded (01 §1.2a).

1. Each coordinate word is rounded from the exact `f64` value of that segment endpoint. It is
   never derived from a previously rounded value, so rounding error does not accumulate.
2. Incremental distance mode (G91): deltas are computed between the *rounded* absolute positions,
   so the controller's running position equals the rounded absolute position at every line.
3. Arc centres: after rounding start S′ and end E′, the centre is moved to the point C′ on the
   perpendicular bisector of S′E′ nearest the exact centre C, then rounded. If
   `| |C′−S′| − |C′−E′| | > arcs.radius_tolerance` after rounding, with C′ where the written I, J and K
   put it (#39), the arc is emitted with one more decimal place if allowed, else linearized. This prevents controller errors of the kind
   "radius to end of arc differs from radius to start".
4. `R` mode: R is computed from S′, E′ and C′, not from the exact radius. The radius check of rule
   3 does not apply: the controller works out its own centre, and §5.5.1 says how the arc is split
   to keep that centre within the tolerance.

## 5.9 Provenance and safety

Every output file starts with a comment block (in the post's comment syntax) recording:
FluutCAM version, project name, resolved post id, each layer id and version, and a hash of
the resolved post. For each built-in post, mixin or machine that the user changed and the program is
made with, one more line: `Changed built-in post: fluut/grbl`. When this FluutCAM has a newer
original of one, posting also warns (`newer_originals`), because the original may correct an error.

Risk: verbatim command lines in user-editable posts
can inject arbitrary machine commands. Rules:

- Built-in layers are embedded in the program. A file of one that the user changed is found by its
  hash and named in the program's header.
- When a user or imported layer has changed since the project was last posted, the user sees
  a diff of the resolved post before posting.
- Imported posts are marked `origin = "imported"` until the user has reviewed them.

## 5.10 Importing definitions from other products

Every import produces a native definition plus an **import report**: mapped keys, unsupported
features (by name), approximations made, and verification result.

### 5.10.1 Vectric `.pp`

Declarative. Full static conversion. Built (2026-11-11): `fluut_post_import::vectric`,
`fluut posts import`; mapping details, value-format reading and codes in D10 §6.1.

| Vectric | Native |
|---|---|
| `POST_NAME`, `FILE_EXTENSION`, `UNITS` | `name`, `output.extension`, `output.units`; no or unknown `UNITS` is refused |
| `LINE_ENDING`, `SUBSTITUTE` | `output.line_ending`, `output.substitute_values` |
| `LINE_NUMBER_START/INCREMENT/MAXIMUM` | `line_numbering.*`, used by `[N]` (§5.4.2) |
| `VAR NAME = [VO\|WO\|CS\|VF\|MX]` | `words.<VO>` (`when`, `prefix`, format → `decimals`/`sign`/`pad_width`/`trailing_zeros`, `scale`; CH-21) |
| `begin <BLOCK>` + quoted lines | `blocks.<event>` per §5.4.1 table; `+` comments dropped |
| `MIN_ARC_RADIUS`, `MAX_ARC_RADIUS` | `arcs.min_radius`, `arcs.max_radius` |
| `MAXIMUM_ROTATION` | `rotary.max_angle_per_line` |
| `INVERSE_TIME_MODE = YES` | refused: such posts write G93 from their own blocks, and the engine switches G93 itself |
| `ROTARY_WRAP_X/Y` | the rotary word written after the wrapped axis word, `feed.rotary_method = "linear_only"`, with a warning (FluutCAM machines true rotary, 04 §4.7) |
| `MAXIMUM_LENGTH` | `output.max_segment_length` |
| `TAPE_SPLITTING` | reported, not mapped (Vectric splits by line count, FluutCAM by bytes) |
| `POST_BASE` (legacy) | the base file is read and merged; the result is standalone |
| `SPINDLE_SPEED_RANGE` | refused (speed steps instead of a speed) |
| `DIRECT_OUTPUT`, `PRINT_DIRECT`, `LASER_SUPPORT`, `RAPID_PLUNGE_TO_STARTZ`, `JET_TOOL_*` blocks | reported unsupported |
| script sections | refused: nothing is run |
| the codes the lines write | `[dialect]` (§5.5.3): every G and M code and letter of the block lines. A line the post's check refuses whatever the values (text that is not words, a code whose number a value makes; `dialect::template_faults`, read with sample values) is a warning, `import.pp.dialect`, naming its `.pp` line; posting stops there |

**Rebasing.** After converting, the importer SHOULD find the closest built-in dialect and offer a
minimal layer that `extends` it and holds only the differences. The rebased post is accepted
only if it produces byte-identical output to the standalone conversion on the reference
toolpath suite (§5.11). Otherwise the standalone post is kept.

### 5.10.2 DeskProto `.ppr`, `.mch`, `.ctr`

**Not planned** (decided 2026-11-29). FluutCAM does not import DeskProto definitions.

### 5.10.3 Autodesk `.cps` (Fusion, HSMWorks, Inventor CAM)

These posts are JavaScript programs written against Autodesk's post API (event callbacks such as
`onOpen`, `onSection`, `onLinear`, `onCircular`, `onClose`, and helpers such as `createFormat`,
`createModal`, `writeBlock`). They cannot be converted statically in general.

**[DECIDED — OQ-13]** Not in v1. v1 imports declarative posts only (Vectric).
Fusion `.cps` support follows in a later release, using this approach:

1. **Hosted execution.** Run the `.cps` in a sandboxed pure-Rust JavaScript engine
   (`boa_engine`, 01 §1.8) with an emulation of the subset of the post API used by milling
   posts. FluutCAM toolpaths are fed in as API events. Sandbox: no file, network or process
   access; CPU-time and memory limits. Unsupported API calls stop posting with a named error.
2. **Capture and derive (optional).** Run the hosted post on the reference toolpath suite and try
   to infer an equivalent native declarative post. Accept it only if outputs are byte-identical.
   Otherwise keep the post hosted.

Fidelity target and API subset are to be decided after surveying a sample of public `.cps` posts.

### 5.10.4 Other procedural posts

SheetCAM (`.scpost`, Lua) and FreeCAD (Python) posts need a Lua or Python runtime. DC-03 limits
these to pure-Rust interpreters. **[DECIDED — OQ-13]** Not planned.

### 5.10.5 Tool libraries

Vectric `.vtdb` (SQLite tool database) and Fusion tool-library JSON convert to native tool
libraries (02 §2.4). SQLite reading needs a pure-Rust reader or a recorded FFI exception
(OQ-08, 01 §1.8.3).
Field mapping: [D16](../design/D16-tool-library-import.md) (Fusion built; Vectric `.vtdb` blocked on the table layout, which is not public). SQLite is read by a purpose-built read-only reader, not `rusqlite`, so no FFI exception is recorded.

## 5.11 Reference toolpath suite and testing

A fixed set of reference toolpaths (lines, arcs in each plane, helices, rotary sweeps, tool
changes, feed changes, edge cases such as zero-length and full-circle arcs) is maintained with
the post engine. It is used to:

- produce golden outputs for every built-in post (regression tests);
- verify rebasing and capture-and-derive (§5.10);
- show a preview when a user edits a post.

## 5.12 Decisions

| Id | Raised by | Decision |
|---|---|---|
| OQ-07 | DC-01 | No spline (G5.2/G6.2) output in v1; SplineSegments are linearized. Added when target controllers support it. |
| OQ-13 | DC-04 | v1: Vectric import only. Fusion `.cps` hosted execution later. SheetCAM, FreeCAD not planned. |
| OQ-14 | DC-04 | Own small expression grammar (§5.4.3) |
