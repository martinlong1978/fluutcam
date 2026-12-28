# SPDX-License-Identifier: MIT OR Apache-2.0
# Post warnings (issues #78, #91, #83, #84): what fluut-post reports after posting
# when it wrote something differently from the toolpath, or left it out.
# One row per kind: `post-warning-<kind>` is its label, `-one` and `-many`
# count what it counts. The status bar counts the kinds, not the moves.

post-warning-summary = { $label }: { $amount }
post-warning-summary-one-toolpath = { $label }: { $amount } in 1 toolpath
post-warning-summary-toolpaths = { $label }: { $amount } in { $toolpaths } toolpaths
post-warning-at-toolpath = Setup "{ $setup }", toolpath "{ $toolpath }": { $amount }; { $reason }
post-warning-at-program = In the program: { $amount }; { $reason }

post-warning-post_definition = post definition
post-warning-post_definition-one = 1 warning
post-warning-post_definition-many = { $count } warnings
post-warning-arcs_as_lines = arcs written as lines
post-warning-arcs_as_lines-one = 1 move
post-warning-arcs_as_lines-many = { $count } moves
post-warning-helixes_as_lines = helixes written as lines
post-warning-helixes_as_lines-one = 1 move
post-warning-helixes_as_lines-many = { $count } moves
post-warning-splines_as_lines = splines written as lines
post-warning-splines_as_lines-one = 1 move
post-warning-splines_as_lines-many = { $count } moves
post-warning-rotary_cuts_faster = rotary cuts faster than the toolpath
post-warning-rotary_cuts_faster-one = 1 cut
post-warning-rotary_cuts_faster-many = { $count } cuts
post-warning-rotary_speed_limited = rotary cuts slowed to the axis limit
post-warning-rotary_speed_limited-one = 1 line
post-warning-rotary_speed_limited-many = { $count } lines
post-warning-dwells_dropped = dwells left out
post-warning-dwells_dropped-one = 1 dwell
post-warning-dwells_dropped-many = { $count } dwells
post-warning-dwells_clamped = dwells clamped
post-warning-dwells_clamped-one = 1 dwell
post-warning-dwells_clamped-many = { $count } dwells
post-warning-manual_nc_dropped = manual NC items left out
post-warning-manual_nc_dropped-one = 1 item
post-warning-manual_nc_dropped-many = { $count } items
post-warning-optional_stops_as_stops = optional stops written as stops
post-warning-optional_stops_as_stops-one = 1 stop
post-warning-optional_stops_as_stops-many = { $count } stops
post-warning-optional_stops_dropped = optional stops left out
post-warning-optional_stops_dropped-one = 1 stop
post-warning-optional_stops_dropped-many = { $count } stops
post-warning-spindle_speeds_clamped = spindle speeds clamped
post-warning-spindle_speeds_clamped-one = 1 speed
post-warning-spindle_speeds_clamped-many = { $count } speeds
post-warning-spindle_codes_dropped = spindle starts and stops left out
post-warning-spindle_codes_dropped-one = 1 start or stop
post-warning-spindle_codes_dropped-many = { $count } starts and stops
post-warning-coolant_dropped = coolant left out
post-warning-coolant_dropped-one = 1 time
post-warning-coolant_dropped-many = { $count } times
post-warning-path_control_dropped = path control left out
post-warning-path_control_dropped-one = 1 time
post-warning-path_control_dropped-many = { $count } times
post-warning-blend_tolerance_dropped = blend tolerance left out
post-warning-blend_tolerance_dropped-one = 1 time
post-warning-blend_tolerance_dropped-many = { $count } times
post-warning-feeds_clamped = feeds clamped
post-warning-feeds_clamped-one = 1 move
post-warning-feeds_clamped-many = { $count } moves
post-warning-machine_coordinates = home the machine before you run this program
post-warning-machine_coordinates-one = 1 move in machine coordinates
post-warning-machine_coordinates-many = { $count } moves in machine coordinates
post-warning-turns_before_rise = raise the tool well above the part before you start this program
post-warning-turns_before_rise-one = 1 turn of the part
post-warning-turns_before_rise-many = { $count } turns of the part
post-warning-retracts_in_work_coordinates = safe retracts in work coordinates
post-warning-retracts_in_work_coordinates-one = 1 retract
post-warning-retracts_in_work_coordinates-many = { $count } retracts
post-warning-parks_dropped = parks left out
post-warning-parks_dropped-one = 1 park
post-warning-parks_dropped-many = { $count } parks
post-warning-probes_as_prompts = touch plate re-probes written as stops
post-warning-probes_as_prompts-one = 1 re-probe
post-warning-probes_as_prompts-many = { $count } re-probes
post-warning-zero_in_each_offset = Z zero needed in more than one work offset
post-warning-zero_in_each_offset-one = 1 file
post-warning-zero_in_each_offset-many = { $count } files
post-warning-newer_originals = changed built-in definitions with a newer original, which may correct an error
post-warning-newer_originals-one = 1 definition
post-warning-newer_originals-many = { $count } definitions
post-warning-comments_shortened = comments shortened
post-warning-comments_shortened-one = 1 comment
post-warning-comments_shortened-many = { $count } comments
post-warning-comments_dropped = comments left out
post-warning-comments_dropped-one = 1 comment
post-warning-comments_dropped-many = { $count } comments
post-warning-comment_text_reshaped = parentheses in comments written as brackets
post-warning-comment_text_reshaped-one = 1 name or note
post-warning-comment_text_reshaped-many = { $count } names and notes
post-warning-characters_replaced = characters replaced
post-warning-characters_replaced-one = 1 name or note
post-warning-characters_replaced-many = { $count } names and notes
post-warning-line_numbers_restarted = line numbers restarted
post-warning-line_numbers_restarted-one = 1 time
post-warning-line_numbers_restarted-many = { $count } times

# Why: the reason after each Setup and toolpath.
post-reason-newer-original = you changed the { $kind } `{ $id }`, and this FluutCAM has a newer original of it. The program is made with your file
post-reason-arc-tilted = the arc is in a tilted plane, which G2 and G3 cannot write
post-reason-helix-tilted = the helix is in a tilted plane, which G2 and G3 cannot write
post-reason-arc-rapid = it is a rapid move, and G2 and G3 move only at a feed
post-reason-arcs-off = the post writes no arcs (arcs.enabled = false)
post-reason-helixes-off = the post writes no helixes (helix.enabled = false)
post-reason-arcs-plane = the post writes no arcs in the { $plane } plane (arcs.planes)
post-reason-helixes-plane = the post writes no helixes in the { $plane } plane (helix.planes)
post-reason-arc-radius-small = the radius is below arcs.min_radius
post-reason-arc-radius-large = the radius is above arcs.max_radius
post-reason-arc-too-short = it is too short for the post's decimals
post-reason-arc-radius-check = rounded to the post's decimals, it fails the radius check (arcs.radius_tolerance)
post-reason-splines = FluutCAM writes no spline codes
post-reason-rotary-linear-only = the post writes the feed of a rotary cut as it is (feed.rotary_method = "linear_only"), and the controller does not count the turn in it: a cut turns the axis at { $asked } rev/min, where { $meant } rev/min is meant. Set feed.rotary_method = "inverse_time" in the post
post-reason-no-dwell-block = the post has no `dwell` block
post-reason-tap-no-dwell = the post's tapping cycle has no word for a dwell (blocks.cycle_tap)
post-reason-start-delay-no-dwell = the post has no `dwell` block, so the spindle start delay is left out
post-reason-dwell-min = the controller's shortest dwell is { $min } s (dwell.min), so the dwell is longer than asked
post-reason-dwell-max = the controller's longest dwell is { $max } s (dwell.max), so the dwell is shorter than asked
post-reason-no-manual-nc-block = the post has no `manual_nc` block
post-reason-optional-stop-as-stop = the controller has no optional stop, so the machine stops here every time (optional_stop.method = "stop")
post-reason-optional-stop-dropped = the controller has no optional stop, so the machine does not stop here (optional_stop.method = "drop")
post-reason-spindle-min = the controller's lowest spindle speed is { $min } rev/min (spindle.min_rpm)
post-reason-spindle-max = the controller's highest spindle speed is { $max } rev/min (spindle.max_rpm)
post-reason-spindle-not-controlled = the controller does not switch the spindle (spindle.controlled = false), and the post has no `spindle_prompt` block to ask you
post-reason-no-spindle-on-block = the post has no `spindle_on` block
post-reason-no-spindle-off-block = the post has no `spindle_off` block
post-reason-coolant-flood = the controller has no flood coolant (coolant.kinds)
post-reason-coolant-mist = the controller has no mist coolant (coolant.kinds)
post-reason-no-coolant-block = the post has no `coolant_on` block
post-reason-no-exact-stop = the controller has no exact stop (path_control.codes lists neither G61.1 nor G61), so the machine goes through corners as the controller is set
post-reason-no-blend = the controller has no blending (path_control.codes does not list G64), so the machine goes through corners as the controller is set
post-reason-no-path-control-block = the post has no `path_control` block
post-reason-no-blend-tolerance = the controller reads no blend tolerance (path_control.tolerance = "none"), so it blends as it is set, not within the { $tolerance } mm asked for
post-reason-feed-max = the controller's highest feed is { $max } mm/min (feed.max)
post-reason-probe-as-prompt = the machine has a touch plate, but the post has no probing cycle (probe.g38_2), so the re-probe is a stop that asks for Z zero
post-reason-zero-in-each-offset = set Z zero for T{ $tool } in { $offsets } before you start its file; the program does not ask for it
post-reason-probe-other-offset = the position of the touch plate is a place in the first work offset of the program, as it is set before the start, so in another work offset, or after a stop for a new work zero, the re-probe is a stop that asks for Z zero
post-reason-park-no-height = the tool has no Z zero in the new work offset, so the program knows no height to park at
post-reason-probe-not-homed = the machine has a touch plate, but it is not set as homed (Machines window), so the program cannot take the new tool above the clamps on its way to the plate, and the re-probe is a stop that asks for Z zero
post-reason-probe-no-top = the machine has a touch plate, but the program cannot go to the top of the Z travel (the post has no G53, or the machine does not give its Z travel), so the re-probe is a stop that asks for Z zero
post-reason-turn-before-rise = the part turns before a stop, and before the first tool is loaded; the machine is not set as homed (Machines window), so the program cannot raise the tool first
post-reason-machine-coordinates = G53, G28 and G30 go to the right place only on a homed machine
post-reason-retract-pause-not-homed = the machine is not set as homed (Machines window), so the retract before the tool change goes to the highest safe Z in work coordinates
post-reason-retract-setup-not-homed = the machine is not set as homed (Machines window), so the retract before a Setup with another work offset goes to the highest safe Z in work coordinates
post-reason-retract-end-not-homed = the machine is not set as homed (Machines window), so the retract at the end of the program goes to the highest safe Z in work coordinates
post-reason-park-pause-not-homed = the machine is not set as homed (Machines window), so the tool stops for the change where it is
post-reason-park-end-not-homed = the machine is not set as homed (Machines window), so the machine does not park at the end of the program
post-reason-retract-pause = the post has no G53, or the machine does not give its Z travel, so the retract before the tool change goes to the highest safe Z in work coordinates
post-reason-retract-setup = the post has no G53, or the machine does not give its Z travel, so the retract before a Setup with another work offset goes to the highest safe Z in work coordinates
post-reason-retract-end = the post has no G53, or the machine does not give its Z travel, so the retract at the end of the program goes to the highest safe Z in work coordinates
post-reason-park-pause = the post has no park position (park.method = "none"), so the tool stops for the change where it is
post-reason-park-end = the post has no park position (park.method = "none"), so the machine does not park at the end of the program
post-reason-line-length = the line is longer than the { $max } characters the controller reads (output.max_line_length)
post-reason-comment-nesting = the controller does not nest comments (comments.nesting = false), so a parenthesis in the text would end the comment early
post-reason-comment-unpaired = a parenthesis in the text has no partner, so it would end the comment early
post-reason-characters = the controller reads only some characters (output.characters = "{ $characters }"), so the others are written with the nearest it reads
post-reason-line-number-max = the controller's highest line number is { $max } (line_numbering.maximum)
post-reason-rotary-speed-limited = near the rotary axis the feed would turn it faster than the machine's highest speed, { $limit } rev/min: each such line is given a longer time, so the cut takes longer than the toolpath's feed alone says
