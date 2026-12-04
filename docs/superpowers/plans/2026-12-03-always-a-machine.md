# Every project has a machine: implementation plan

**Goal (issue #95):** a project can no longer be without a machine. New projects get one from the
start, every Setup resolves to one, and the "no machine" paths (the post's `no_machine_style`, the
skipped speed, feed and travel checks, the changer taken as automatic) go.

## Decisions

- **The project names a machine.** A new top-level key `machine = "id@major"` in the project
  file, required and not empty. A project without it, or with an empty one, is not read: the
  error names the key and the fix (`add machine = "fluut/generic-3axis-router@1" after units`).
  No migration: FluutCAM has no outside users yet, so the sample projects and fixtures are
  updated instead.
- **One machine per project** (maintainer, rework). A Setup has no `machine` field: every Setup
  uses the project's. A `machine` key in a Setup is an unknown key (a load warning), with no
  migration. `ResolvedSetup::machine` is the project's machine, kept there so the Setup's hash
  changes with it.
- **An unknown machine is an error when the project is opened.** `Session::open_with` fails with
  `project.machine.unknown` naming the reference and the fix (add the file to `machines/`, or
  name a machine FluutCAM has). This replaces the warning `setup.machine.missing`, after which
  the project was posted as with no machine. An edit that names a machine the library does not
  have is refused. The wiki-reference generator knows the `project.` prefix.
- **Default machine:** `fluut/generic-3axis-router@1` (`fluut_core::MACHINE_THREE_AXIS`).
- **Rotary and indexed Setups need a project machine with a rotary axis.** Nothing is picked
  for them. `Session::apply` refuses any edit that would leave a new rotary or indexed Setup on a
  machine without one (add, kind change, based_on, move, group), so the ribbon, the context
  menu, the inspector and scripts all meet it; `add_setup` refuses first with
  `setup.add.machine`. Changing the project machine to one without a rotary axis while such
  Setups exist is refused too, naming the Setups. A file read with such a Setup still opens.
- **Window:** the New project prompt (after the native file dialog) asks for the unit and the
  machine: a list of the built-in machines and those in the chosen folder, the generic 3-axis
  router first selected. The title bar has a **Project machine** list beside the unit badge
  (a project setting like the unit; in the ribbon it pushed the selection group under the pinned
  groups at 1440 px). The Setup inspector has no
  **Machine** row. The Machines window's "Used by" says "The project".
- **Command line and scripts:** `fluut` has no command that makes a project; scripts do:
  `fluut.new_project(units)` uses the default machine, `fluut.new_project(units, machine)` names
  one; `project.machine` reads and sets it.
- **Post engine:** `MachineInfo::tool_change` is a `ToolChangeStyle`, not an `Option`;
  `no_machine_style` is removed. The reference suite's "Reference machine" chooses its own style
  for the post under test (`SuiteOptions::tool_change`), so post goldens are unchanged.
- **CAM:** `RotaryInfo::machine_axis` becomes `Option<RotaryAxisInfo>` (`None`: the machine has
  no rotary axis, which is an error for rotary types). `sim::kinematics` takes a `&Machine`.

## Samples and goldens

- Every sample project names a machine at the top. `flipside` and `shaft` move
  `shop/router-4x@1` from their Setups to the project.
- The LinuxCNC goldens stay byte for byte: the generic router's style is `m6_tool_table`, which
  is what the no-machine path wrote.
- `block` and `holes` are also posted with Grbl, which cannot write `m6_tool_table`: those two
  goldens are posted from a copy of the project on a Grbl machine (generic router, style
  `pause`). Their output is unchanged.

## Steps (test first)

1. fluut-model: project `machine` key (read, write, round trip, errors); Setup resolution falls
   back to the project's machine; `Edit::SetMachine`; fixtures.
2. fluut-post: style not optional; remove `no_machine_style`; reference suite style.
3. fluut-cam and fluut-core: `machine_axis`, `kinematics`, open errors, edits that name unknown
   machines, `new_project(path, units, machine)`, `add_setup` without a local machine, no
   `MachineInfo` without a machine; fixtures.
4. fluut-script: `new_project(units, machine)`, `project.machine`.
5. fluut-app: New project prompt with the machine list, title bar Project machine list, no
   Setup machine row; fixtures; screenshots.
6. Samples, CLI goldens, wiki (Machines and posts, Your first project, Known limits, Diagnostics,
   Scripting, Command line), UAT cases, spec 02/03 notes.
