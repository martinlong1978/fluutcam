/* SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Writes what grblHAL does with a program, as trace lines (see trace.rs).
 * grblHAL and its simulator are not part of this repository: build.sh takes
 * them at pinned commits, in CI only, builds the simulator's validator (the
 * whole grblHAL core with a driver that moves nothing) and links this file
 * into it, between the parser and the planner. Nothing that is built is
 * distributed.
 */
#include <stdio.h>

#include "driver.h"
#include "grbl/hal.h"
#include "grbl/gcode.h"
#include "grbl/nuts_bolts.h"
#include "grbl/planner.h"
#include "grbl/system.h"

bool __real_driver_init(void);

static void (*real_set_bits)(volatile uint_fast16_t *, uint_fast16_t);

static void state_words(int *dir, int *flood, int *mist)
{
  *dir = gc_state.spindle && gc_state.spindle->state.on ? (gc_state.spindle->state.ccw ? -1 : 1) : 0;
  *flood = gc_state.modal.coolant.flood;
  *mist = gc_state.modal.coolant.mist;
}

/* A stop (M0 or M1) asks for a feed hold: note it, and do not hold. */
static void set_bits(volatile uint_fast16_t *ptr, uint_fast16_t bits)
{
  if (ptr == (volatile uint_fast16_t *)&sys.rt_exec_state && (bits & (EXEC_FEED_HOLD | EXEC_TOOL_CHANGE))) {
    if (bits & EXEC_FEED_HOLD) {
      int dir, flood, mist;
      state_words(&dir, &flood, &mist);
      printf("@ P %d %d %d %d\n", dir, flood, mist,
             gc_state.modal.program_flow == ProgramFlow_OptionalStop);
    }
    bits &= ~(uint_fast16_t)(EXEC_FEED_HOLD | EXEC_TOOL_CHANGE);
  }
  real_set_bits(ptr, bits);
}

/* The validator has no tool changer: the core's answer for none. */
static atc_status_t no_atc(void)
{
  return ATC_None;
}

/* A serial port can hold back its input for a manual tool change; the
 * validator's cannot say so, and M6 would be refused. */
static bool suspend_read(bool suspend)
{
  return suspend;
}

/* Nothing in the validator listens for the new tool; the core calls it. */
static void tool_changed(tool_data_t *tool)
{
  (void)tool;
}

status_code_t __real_gc_execute_block(char *block);

status_code_t __wrap_gc_execute_block(char *block)
{
  if (!hal.stream.suspend_read)
    hal.stream.suspend_read = suspend_read;
  if (!grbl.on_tool_changed)
    grbl.on_tool_changed = tool_changed;
  status_code_t status = __real_gc_execute_block(block);
  /* The operator has changed the tool by hand and pressed cycle start. */
  gc_state.flags.tool_change = false;
  return status;
}

static void completed(program_flow_t flow, bool check_mode)
{
  int dir, flood, mist;
  state_words(&dir, &flood, &mist);
  printf("@ E %d %d %d\n", dir, flood, mist);
}

bool __wrap_driver_init(void)
{
  /* Keep the trace if the program dies. */
  setvbuf(stdout, NULL, _IOLBF, 0);
  bool ok = __real_driver_init();
  real_set_bits = hal.set_bits_atomic;
  hal.set_bits_atomic = set_bits;
  grbl.on_program_completed = completed;
  if (!hal.tool.atc_get_state)
    hal.tool.atc_get_state = no_atc;
  return ok;
}

bool __wrap_plan_buffer_line(float *target, plan_line_data_t *pl)
{
  /* The optional stop switch is on, so that M1 shows. */
  sys.flags.optional_stop_enable = On;
  char kind = pl->condition.rapid_motion ? 'r' : pl->condition.inverse_time ? 'i' : 'f';
  float p[4] = {0};
  for (uint_fast8_t i = 0; i < N_AXIS && i < 4; i++)
    p[i] = target[i] - gc_get_offset(i, false);
  printf("@ M %c %.6f %.6f %.6f %.6f %.6f %d %.3f %d %d %d %u\n", kind,
         (double)p[0], (double)p[1], (double)p[2], (double)p[3], (double)pl->feed_rate,
         pl->spindle.state.on ? (pl->spindle.state.ccw ? -1 : 1) : 0, (double)pl->spindle.rpm,
         pl->condition.coolant.flood, pl->condition.coolant.mist,
         (int)gc_state.modal.g5x_offset.id + 1,
         gc_state.tool ? (unsigned)gc_state.tool->tool_id : 0u);
  return true;
}

/* Every dwell, of G4 and of a canned cycle, ends here. */
void __wrap_delay_sec(float seconds, delaymode_t mode)
{
  if (mode == DelayMode_Dwell)
    printf("@ D %.6f\n", (double)seconds);
}
