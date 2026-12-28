# D13 — UI Architecture (`fluut-app`)

Implements: [S 08], OQ-09 (`egui`), OQ-20 (timeline v1). Depends on:
`fluut-core`, `fluut-script`, `fluut-i18n`, `wgpu`, `egui`, `egui_dock`, `accesskit`, `nucleo`
(fuzzy search).

The toolkit is `egui` (OQ-09, decided 2026-11-01 after spike S4). Everything except the widget
layer (§6) stays toolkit-independent.

## 1. Layers

```
┌──────────────────────────────────────────────────────────────┐
│ Widget layer (toolkit-specific): ribbon, browser, inspector, │
│ timeline, palette, dialogs, toasts                          │
├──────────────────────────────────────────────────────────────┤
│ View models (toolkit-independent): BrowserVM, InspectorVM,   │
│ RibbonVM, TimelineVM, StatusVM — derived from state           │
├──────────────────────────────────────────────────────────────┤
│ App state: Session (fluut-core) + UiState + CommandRegistry  │
├──────────────────────────────────────────────────────────────┤
│ Viewport renderer (wgpu): scene, overlays, picking           │
└──────────────────────────────────────────────────────────────┘
```

Data flow is one-directional:

```
input event ──► Command (by id) ──► handler ──► Edit(s) via Session::apply  or  UiState change
                                                    │
SessionEvent (doc changed, job progress, result) ◄──┘
        │
        ▼
view models recomputed (memoised by document revision) ──► widgets redraw
```

Widgets never mutate the document directly. This gives one path for validation, undo, journal
and invalidation (D06 §6), and makes every UI action scriptable and testable without a window.

## 2. App state

```rust
pub struct App {
    session: Session,                     // D01 §5
    ui: UiState,
    commands: CommandRegistry,
    renderer: ViewportRenderer,
}

pub struct UiState {
    pub stage: Stage,                     // Model | Setup | Toolpaths | Simulate | Post | Library (S 08 §8.3)
    pub selection: Selection,             // setups, toolpaths, bodies, faces, edges, handles
    pub hover: Option<Pickable>,
    pub interaction: Interaction,         // idle | dragging handle | picking faces for a field | …
    pub panels: PanelLayout,              // per stage; persisted in settings
    pub camera: Camera,
    pub display: DisplayOptions,          // toolpath colouring mode, visibility, section view
    pub timeline: Timeline,               // folded or not, playhead without a simulation, layout cache (§7)
    pub notifications: Vec<Notification>,
}
```

## 3. Commands

```rust
pub struct CommandDef {
    pub id: &'static str,                 // "toolpath.add.parallel", "setup.new_based_on"
    pub label: MessageId, pub icon: IconId,
    pub shortcut: Option<KeyChord>,
    pub stages: &'static [Stage],         // where it appears in the ribbon
    pub enabled: fn(&App) -> bool,
    pub run: fn(&mut App, CommandArgs) -> Result<, UiError>,
}
```

- The ribbon is data: an embedded TOML file lists tabs → groups → command ids [S 08 §8.3]. For
  now the table is in code (`RibbonVm::layout`); it moves to TOML when commands become editable.
  Toolpath galleries are generated from the strategy registry (D09 §1), filtered by the
  selected Setup's kind.
- The command palette searches command labels, toolpath types and object names with `nucleo`
  [S 08 §8.8].
- Shortcuts are editable and stored in settings.
- Scripts in the library appear as commands (`script.<name>`).

## 4. Inspector

Generated from field metadata (D06 §3.3):

| Field kind | Widget |
|---|---|
| Length, Angle, Percent | numeric field: unit suffix, expression entry, drag-to-scrub label [S 08 §8.5] |
| Enum | segmented control (≤ 4 options) or dropdown |
| Bool | toggle |
| FaceSet | selection chips + "pick in viewport" button (enters `Interaction::PickFaces`) |
| Curve | chip + pick |
| Height | reference dropdown + offset field |
| DefRef (tool, machine) | searchable picker with preview |

- Inherited Setup fields show a dimmed value, an "inherited from …" chip and a reset button,
  from `FieldOrigins` (D06 §2).
- Validation diagnostics appear under their field (D08 §1 `validate`).
- Edits are applied on each change; scrubbing coalesces into one undo step (D06 §6.2).
- Numeric entry parses expressions and units in `fluut-i18n`; `tool.diameter` and similar
  references are evaluated at entry time and stored as numbers (not live formulas) in v1.

## 5. Viewport renderer (`wgpu`)

### 5.1 Scene layers

| Layer | Source | GPU representation |
|---|---|---|
| Bodies | display tessellation (D03 §7) | indexed triangles, per-face id buffer |
| Edges | edge polylines | line list (screen-space width via quads) |
| Stock (static) | Setup stock spec | translucent mesh |
| Simulation stock | tri-dexel mesh tiles (D11 §4) | per-tile meshes, deviation colour map |
| Toolpaths | `ToolpathResult` segments | polylines in GPU buffers; arcs tessellated at screen-space tolerance; per-vertex attributes: motion, feed, segment type, toolpath id |
| Overlays | handles, gizmos, work zero triad, rotary dial, tab markers, pass preview | separate pass, depth-aware with x-ray option |

Toolpath colouring modes [S 08 §8.9] are a shader uniform; switching mode does not rebuild
buffers.

A rotary Setup's toolpath is drawn in the part's frame by default (#44): each tool position
`xyz, A` is turned to `R_x(−A)·xyz` (D11 §3), and moves that turn A are split so each chord
stands off the true path by at most the bodies' display chord (1/1000 of their size; the mesh of a part that is small in a large assembly is coarser, #231). Its
machine-space polylines (`xyz` alone) are built too, and the **Machine axes** view toggle
uploads those instead. Picking and the selected toolpath's tint use whichever buffers are
uploaded, so they agree with the drawing. Indexed and three-axis toolpaths are in W already and
have one drawing. Simulate playback of a rotary Setup (#45) places the tool with the same
functions (`AxisPos::part_tip`, `part_points` in `fluut-path`): in the part frame the tool runs
along the drawn path over a fixed part; in machine axes the tool stays on the `xyz` lines and
the part turns by A.

### 5.2 Picking

An ID render target (u32 per pixel: layer + object id) is rendered on demand at the cursor
(1×1 or small region), giving face, edge, toolpath segment or handle under the cursor without
CPU ray casting. Exact 3-D points (for snapping work zero to arc centres, etc.) are then
computed on the exact geometry (D03 §4.2 `ray`).

### 5.3 Handles and gizmos

Each handle is an object with `hit_test`, `drag(start, current) -> Edit`, and `render`:

| Handle | Edit produced |
|---|---|
| Stock face handle | `SetSetupField(stock margins)` |
| Work zero triad | `SetSetupField(zero)` with snapping to stock points, vertices, arc centres |
| Rotary dial | `SetSetupField(index_angle)`; snaps 5° (Shift 1°, Alt free) and the quarters; face normals not yet |
| Tab marker | `SetToolpathParam(tabs)` |
| Lead-in handle | `SetToolpathParam(entry point)` |
| Boundary vertex / offset | `SetToolpathParam(boundary)` |

Drags send edits continuously (coalesced into one undo step) so dependent toolpaths go stale and
the pass preview updates live [S 08 §8.4].

### 5.4 Performance targets

| Case | Target |
|---|---|
| Frame time, 2 M toolpath segments + 50 k-face model | ≤ 16 ms on a mid-range GPU |
| Upload of a new 1 M-segment result | ≤ 200 ms, off the UI thread (buffer built on job thread) |
| Pick latency | ≤ 1 frame |
| Cold start to interactive | ≤ 2 s |

Measured on a Radeon Pro W5700 (Vulkan, Windows 11, release build; [GPU frame times](../plan/2026-11-11-gpu-frame-times.md)): the renderer alone at 1280 × 800 with 2 M toolpath segments on a 31 k-triangle model takes 1.0 ms p50 / 1.2 ms p95; a 1 M-segment result takes 28 ms to build (on the worker) and 21 ms to upload; a pick takes 1.3 ms; startup to the second frame is about 0.5 s with vsync. The 50 k-face case is not measured (the reference models have 8–31 k triangles).

## 6. Widget layer (`egui`)

`egui` with `egui_dock`, through `eframe` on `wgpu` (OQ-09; [S4 report](../plan/spikes/s4-ui-toolkit.md)).

| Component | How |
|---|---|
| Ribbon with galleries | custom painted widgets |
| Docking, floating and multi-window panels | `egui_dock` |
| `wgpu` viewport and overlays | `egui_wgpu` paint callback; overlays drawn by `egui` on top |
| View cube (orientation, #20) | `egui` painter over the viewport's top-right corner (`ui::view_cube`); regions, hit test and views are pure functions in `viewport::cube`. Axes are those of the Setup's work frame W: Top +Z, Front the -Y side (looking toward +Y), Right +X |
| Timeline | custom painted |
| Accessibility | AccessKit, through `egui` |
| Theming | style tokens in `egui::Style`, using the brand colours (`assets/README.md`) |
| Fonts | `default_fonts` off; one bundled OFL-1.1 UI font family, chosen in M5 [S 08 §8.9], and Hack (MIT and Bitstream Vera licences) for monospace text such as the crash report (#67) |

- `egui` rebuilds the UI from state every frame, so the widget layer reads view models directly;
  there is no property-sync layer.
- The UI repaints only on input, job progress or animation; idle CPU stays near zero (S4 §2).
- Before M5: measure frame times on a real GPU on Windows, macOS and Linux against §5. S4 ran on
  a software rasteriser only.
- Known gap: bidirectional text. Tracked for right-to-left translations.

### 6.1 Branding

The window icon, the About dialog and the start page use the logos and icons in `assets/` (see
`assets/README.md`), following the system light or dark theme with the light and dark logo
variants.

## 7. Timeline (v1, OQ-20)

The strip above the status bar (#59). `vm::timeline` has no `egui` in it; `ui::timeline` paints it.

- **`Program`**: the Setups as groups and every toolpath as a clip in machining order, with start
  and end in its Setup's time, markers (tool change, index move, clamp, unclamp) and totals. It is
  built once per snapshot. The times are those of the Setup's simulation when there is a current
  one, else `Snapshot::times` (D11 §6), which the simulation also plays: there is no second
  estimate. A clip's status is the Browser's `RowStatus`.
- **`Layout`**: the place of each clip, worked out once per width. Widths follow the time, with a
  smallest width; a clip with no time has a fixed one. When the smallest widths do not fit, the
  strip scrolls. Hit testing, the clips in view and the playhead's place are binary searches, so a
  frame touches only the clips in view. There is no zoom.
- **One playhead**: in a simulated Setup it is `Playback`, which the Simulation tab and the ribbon
  also move. Otherwise it is where the last scrub put it, or the start of the selection.
- **Scrubbing** (`Scrub::to`): moves the simulation of a simulated Setup, and asks the worker for
  the stock at that time (D11 §4). On the Simulate stage the selection stays, or goes to the Setup
  scrubbed into. On other stages, and with no simulation, it selects the toolpath under the
  playhead. It never starts a job.
- Clicks and context menus are the Browser row's (#27). **Timeline** (`view.timeline`) folds the
  strip to one line; the choice is in the settings (`[timeline] folded`). Below 700 points of
  window height the strip is one line whatever the choice.
- Clamp markers show when the machine's rotary axis has a `clamp` code. Reordering by dragging
  clips is not in v1.

## 8. Background work display

Session job events update `StatusVM`: browser icons, progress rings, stale markers, diagnostic
markers in the viewport (location from `Diagnostic.location`), toasts on completion
[S 08 §8.6]. Every job is cancellable from its icon (`CancelToken`).

## 9. Localization and units

All strings via `fluut-i18n` (Fluent). Numbers formatted with the user locale; files and G-code
are locale-independent [S 08 §8.10a]. A pseudo-locale (accented, 30 % longer strings) is used in
tests to catch truncation and hard-coded text.

## 10. Tests

- View-model tests without a window: command → edit → view model output.
- Screenshot tests (headless wgpu) for the viewport layers on reference projects, compared with
  tolerance.
- Accessibility tree checks: every control has a role and label.
- Input automation for core flows (import → setup → toolpath → calculate → post) via the
  command layer.

## 11. Challenges

- CH-23 Live pass preview cost while dragging (deferred).
