/* SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Runs a program through the line reader and the G-code parser of Grbl 1.1 on
 * this computer, and writes every move Grbl hands to its planner. Grbl itself
 * is not part of this repository: build.sh takes it at a pinned commit, in CI
 * only, and links it with this file, which stands in for the planner, the
 * stored settings and the hardware. Nothing that is built is distributed.
 *
 * The program is read from the standard input. Lines that start with "@ " are
 * the trace (see trace.rs).
 */
#include <stdio.h>
#include <stdlib.h>

#include "grbl.h"

/* What main.c, settings.c, stepper.c and system.c define. */
system_t sys;
int32_t sys_position[N_AXIS];
int32_t sys_probe_position[N_AXIS];
volatile uint8_t sys_probe_state;
volatile uint8_t sys_rt_exec_state;
volatile uint8_t sys_rt_exec_alarm;
volatile uint8_t sys_rt_exec_motion_override;
volatile uint8_t sys_rt_exec_accessory_override;
settings_t settings;

/* The stored positions: six work offsets, then G28 and G30. */
static float coords[SETTING_INDEX_NCOORD + 1][N_AXIS];

static int spindle_dir(uint8_t cond)
{
  if (cond & PL_COND_FLAG_SPINDLE_CW) return 1;
  if (cond & PL_COND_FLAG_SPINDLE_CCW) return -1;
  return 0;
}

uint8_t plan_buffer_line(float *target, plan_line_data_t *pl)
{
  char kind = (pl->condition & PL_COND_FLAG_RAPID_MOTION) ? 'r'
            : (pl->condition & PL_COND_FLAG_INVERSE_TIME) ? 'i' : 'f';
  uint8_t cs = gc_state.modal.coord_select;
  printf("@ M %c %.6f %.6f %.6f 0 %.6f %d %.3f %d %d %d %d\n", kind,
         (double)(target[0] - gc_state.coord_system[0]),
         (double)(target[1] - gc_state.coord_system[1]),
         (double)(target[2] - gc_state.coord_system[2]),
         (double)pl->feed_rate, spindle_dir(pl->condition), (double)pl->spindle_speed,
         (pl->condition & PL_COND_FLAG_COOLANT_FLOOD) != 0,
         (pl->condition & PL_COND_FLAG_COOLANT_MIST) != 0,
         cs + 1, gc_state.tool);
  return PLAN_OK;
}

void __wrap_mc_dwell(float seconds)
{
  printf("@ D %.6f\n", (double)seconds);
}

/* A stop (M0) asks for a feed hold. */
void system_set_exec_state_flag(uint8_t mask)
{
  if (mask & EXEC_FEED_HOLD) {
    printf("@ P %d %d %d\n", spindle_dir(gc_state.modal.spindle),
           (gc_state.modal.coolant & PL_COND_FLAG_COOLANT_FLOOD) != 0,
           (gc_state.modal.coolant & PL_COND_FLAG_COOLANT_MIST) != 0);
  }
}

void report_feedback_message(uint8_t message)
{
  if (message == MESSAGE_PROGRAM_END) {
    printf("@ E %d %d %d\n", spindle_dir(gc_state.modal.spindle),
           (gc_state.modal.coolant & PL_COND_FLAG_COOLANT_FLOOD) != 0,
           (gc_state.modal.coolant & PL_COND_FLAG_COOLANT_MIST) != 0);
  }
}

void report_status_message(uint8_t status)
{
  if (status != STATUS_OK) {
    printf("@ X %d\n", status);
    exit(0);
  }
}

uint8_t serial_read(void)
{
  int c = getchar();
  if (c == EOF) {
    sys.abort = true;
    return SERIAL_NO_DATA;
  }
  return (uint8_t)c;
}

uint8_t settings_read_coord_data(uint8_t select, float *data)
{
  memcpy(data, coords[select], sizeof(coords[select]));
  return true;
}

void settings_write_coord_data(uint8_t select, float *data)
{
  memcpy(coords[select], data, sizeof(coords[select]));
}

int main(void)
{
  settings.arc_tolerance = 0.002f;
  sys.f_override = DEFAULT_FEED_OVERRIDE;
  sys.r_override = DEFAULT_RAPID_OVERRIDE;
  sys.spindle_speed_ovr = DEFAULT_SPINDLE_SPEED_OVERRIDE;
  gc_init();
  protocol_main_loop();
  return 0;
}
