# SPDX-License-Identifier: MIT OR Apache-2.0
# What each toolpath setting does, in plain English: the (i) beside a
# setting in the inspector, and the generated type pages of the wiki
# (`cargo xtask wiki-reference`). An id is `help-<group>-<key>` for all
# types, or `help-<type>-<group>-<key>` for one type, which wins; the dots
# of a setting path are dashes. Add the text for a new setting here; a
# test fails for a setting that has none.

# Tool group
help-tool_params-spindle_rpm = How fast the spindle turns. Left empty, it comes from the tool's cutting data for the Setup's material.
help-tool_params-feed-cut = How fast the tool moves while it cuts.
help-tool_params-feed-plunge = How fast the tool moves straight down into the material.
help-tool_params-feed-ramp = Feed while the tool ramps into the material. Left empty, it is the cut feed.
help-tool_params-feed-lead_in = Feed on the lead-in move. Left empty, it is the cut feed.
help-tool_params-feed-lead_out = Feed on the lead-out move. Left empty, it is the lead-in feed.
help-tool_params-feed-transition = Feed on the short moves that link one pass to the next while the tool stays down. Left empty, it is the cut feed.
help-tool_params-coolant = Coolant to switch on for this toolpath. A post that cannot switch this kind on (Grbl has no mist) leaves it out, with a warning.

# Geometry group
help-geometry-drive_faces = The faces this toolpath machines. 3-D types machine every face of the Setup's bodies when this is empty; 2-D types need something selected. In the app, click Pick, then click faces on the model.
help-pocket_3d-geometry-drive_faces = The faces to clear the stock over, as seen from above. The tool goes from Top down to the lowest of them, and beyond their outline only where it must to reach all of them. Upright walls and undersides add nothing. Leave it empty, or pick a whole body, to clear the stock over the whole model. In the app, click Pick, then click faces on the model.
help-optimised_load_3d-geometry-drive_faces = The faces to clear the stock over, as seen from above. The tool goes from Top down to the lowest of them, and beyond their outline only where it must to reach all of them. Upright walls and undersides add nothing. Leave it empty, or pick a whole body, to clear the stock over the whole model. In the app, click Pick, then click faces on the model.
help-pocket_2d-geometry-drive_faces = The flat floors to clear, each to its own depth. With Open edges on you can also pick lower faces of any form that touch a floor, such as a round channel in it: they are milled over at the depth of the floor, and nothing below it is cut. In the app, click Pick, then click faces on the model.
help-optimised_load_2d-geometry-drive_faces = The flat floors to clear, each to its own depth. With Open edges on you can also pick lower faces of any form that touch a floor, such as a round channel in it: they are milled over at the depth of the floor, and nothing below it is cut. In the app, click Pick, then click faces on the model.
help-horizontal-geometry-drive_faces = The flat faces to finish, each at its own height. Left empty, every flat face of the Setup's bodies. With Open edges on you can also pick lower faces of any form that touch a flat, such as a round channel in it: they are milled over at the height of the flat. In the app, click Pick, then click faces on the model.
help-drill-geometry-drive_faces = The round (cylindrical) holes to drill. In the app, click Pick, then click the hole walls on the model: only cylinders can be picked here. Or leave it empty and set a hole diameter range.
help-bore-geometry-drive_faces = The round (cylindrical) holes or bosses to bore. In the app, click Pick, then click the cylinder walls on the model: only cylinders can be picked here.
help-geometry-drive_curves = The curves this toolpath follows or fills. 2-D types need curves or faces. In the app, click Pick, then click edges, wire curves or flat faces on the model. After an edge, the inspector offers its closed loop as one button.
help-geometry-check_faces = Faces the tool must not cut into. Left empty, every face that is not a drive face or an excluded face.
help-geometry-excluded_faces = Faces to leave out: the tool is allowed to cut into them.
help-geometry-open_edges = Lets the tool go past the edge of a picked floor where the model beside it is lower than the floor, as far as it must to cut the floor clean. Other faces that lie below a floor and touch it can then be picked too: they are milled over at the depth of the floor. Switched off, every edge of a floor is a wall.
help-geometry-boundary-curves = Closed curves that limit where the toolpath may work. Pick them on the model like drive curves.
help-geometry-boundary-side = Whether the toolpath works inside or outside the boundary.
help-geometry-boundary-tool_containment = Where the tool stays relative to the boundary: its edge inside, its centre on the line, or its edge outside.
help-geometry-rest_from = `previous` starts from the material left after the earlier toolpaths in the Setup (rest machining). `off` starts from the full stock.
help-geometry-hole_diameter-min = Smallest hole diameter to pick up automatically.
help-geometry-hole_diameter-max = Largest hole diameter to pick up automatically. With both set and nothing selected, the toolpath takes every hole of that size that is open from above. Rounded corners of pockets are not holes.
help-geometry-x_start = Where along the rotary axis the toolpath starts.
help-geometry-x_end = Where along the rotary axis the toolpath ends. It must be beyond the start.

# Heights group (a height is a reference plus an offset)
help-heights-clearance = The height the tool rises to for the longest moves, above everything including clamps. If it is not above the material, the tool goes over the material instead, and a warning says so. In the app, choose the reference from the list and type the offset; it may be negative.
help-heights-retract = The height the tool rises to between cuts. It must not be below the feed height. Where it is below the material on the way, the tool goes over the material instead, and a warning says so.
help-heights-feed = The height where the tool changes from rapid to cutting feed on its way down. It is measured from the top height. Only this height may use the reference "Top height".
help-heights-top = The top of the material this toolpath cuts. The first cut starts here.
help-engrave-heights-top = Where the carving starts: the shapes have their size at this height. For a carving in the floor of a pocket, give the depth of that floor. An earlier toolpath must have cleared the material above; a warning says so if there is some left. With the reference `selection` the edges of each picked loop or line must be at one height; for one that steps or slopes, choose another reference, such as Model top, and give the offset.
help-pocket_2d-heights-top = Where the pocket starts. For a pocket inside another one, give the depth of the floor of that one. An earlier toolpath must have cleared the material above; a warning says so if there is some left.
help-pocket_3d-heights-bottom = The bottom of the cut: the lowest point the tool reaches. Unless you set it, this is the lowest point of the faces you picked (the reference `selection`), or the bottom of the model when no faces, or a whole body, are picked.
help-optimised_load_3d-heights-bottom = The bottom of the cut: the lowest point the tool reaches. Unless you set it, this is the lowest point of the faces you picked (the reference `selection`), or the bottom of the model when no faces, or a whole body, are picked.
help-heights-bottom = The bottom of the cut: the lowest point the tool reaches. In the 2-D and hole types the reference `selection` takes each floor, curve or hole you pick down to its own height; any other reference is for all of them. The edges of one picked loop must then be at one height: for a loop that steps or slopes, as round the end of a channel, the toolpath is not calculated until you choose another reference, such as Model top, and give the offset.

# Linking group
help-linking-retract = How the tool moves between passes: `full` always lifts to the retract height (in rotary toolpaths to the clearance height), `minimum` lifts only as far as needed, `stay_down` keeps the tool in the material when the straight move is clear.
help-linking-safety_distance = How far above the highest point on the way the tool lifts when it retracts the minimum amount. In rotary toolpaths it is also how far above the material that is left the rapid down ends and the plunge starts.
help-linking-transitions = Whether the short moves between passes go straight or are smoothed.
help-linking-lead_in-kind = How the tool eases into the cut: not at all, along a quarter circle, or along a straight line.
help-linking-lead_in-radius = Radius of an arc lead-in. Left empty, half the tool diameter.
help-linking-lead_in-length = Length of the straight part of the lead-in.
help-linking-lead_out-kind = How the tool eases out of the cut. Left empty, the same as the lead-in.
help-linking-lead_out-radius = Radius of an arc lead-out.
help-linking-lead_out-length = Length of the straight part of the lead-out.
help-linking-ramp-kind = How the tool enters the material: straight down (`plunge`), along a zigzag, along a helix, or along the profile. If the chosen ramp does not fit, FluutCAM falls back to a smaller one and warns.
help-linking-ramp-angle_deg = The angle the tool descends at when it ramps.
help-linking-ramp-radius = Radius of a helical ramp. Left empty, half the tool diameter.
help-linking-order = `by_level` finishes each depth level over the whole part before going deeper. `by_area` finishes one area through all levels before the next.

# Passes group: common
help-passes-machining_tolerance = How far the calculated path may stray from the ideal path. A smaller number gives a smoother path and a longer program.
help-passes-max_segment_length = Longest straight move in the path. Left empty, there is no limit.
help-passes-output_arcs = Write arcs as arc moves (G2 and G3) where the path has them. Off writes only straight moves.
help-passes-pass_layout = `even` spaces the passes equally, so no gap is bigger than asked for. `fixed_from_edge` starts at the edge and leaves what is left over at the end.
help-passes-stock_to_leave = Material left on the walls for a later finishing pass. A negative value cuts past the model, which is useful for inlays.
help-passes-stock_to_leave_axial = Material left on floors. Left empty, the same as the wall value.
help-passes-step_down = How deep each level cuts.
help-passes-depth_count = Cut this many equal levels instead of using a step-down. Set one or the other.
help-passes-stepover = How far the tool moves sideways between neighbouring passes.
help-passes-direction = Which way the tool travels. `climb` has the material on the right of the tool as it moves (with a clockwise spindle), `conventional` the opposite. `zigzag` alternates direction on every pass, and `any`, `selection` and `reversed` follow the curves as selected.
help-passes-pass_angle_deg = The angle of straight passes, in degrees from the X axis.
help-passes-scallop_height = Choose the stepover so the ridges between passes are no higher than this. It needs a tool with a rounded tip. Set this or a stepover, not both.
help-passes-min_slope_deg = Only machine surfaces at least this steep, in degrees from flat.
help-passes-max_slope_deg = Only machine surfaces at most this steep, in degrees from flat.

# Passes group: contour and chamfer
help-passes-side = Which side of the curve the tool cuts on: `inside` or `outside` for closed curves, `left` or `right` for open ones, or `on` to put the tool centre on the curve. A 2D contour also has `auto`: outside each outline and inside its holes, by how the closed curves lie in each other. A new contour on a Sheet has it. A 2D chamfer has `auto` as well, and closed curves take it when no side is set: the tool goes where the part is not, outside a raised shape and inside a hole, also when only one edge is picked. Without a part, as on a Sheet, it goes by how the curves lie in each other. A 2D contour always cuts the curves that lie inside another one before it.
help-passes-compensation = `computer` puts the tool radius into the path. `control` leaves it to the machine's cutter compensation (G41, G42), so the post must support it, and the lead-in and lead-out need an arc and a straight part that are both longer than the tool radius, and the tool must fit beside the whole edge. The checks and the simulation have the tool beside the edge, for the radius in the project. `wear` does both, so the operator can adjust for wear.
help-passes-finishing_pass_count = How many light finishing passes to run after the main cut.
help-passes-finishing_stepover = Distance between finishing passes. Left empty, a tenth of the tool diameter.
help-passes-finish_every_level = Run the finishing passes at every level, not only at the last one.
help-passes-spring_pass_count = How many times to repeat the last pass unchanged, to take out the spring of the tool.
help-passes-start_points = Where the closed curves start: one point for each curve that should start at a place of its own, taken by the curve nearest to it. A curve without one starts nearest the end of the cut before it.
help-passes-last_pass_allowance = What the other passes leave on the wall for a last pass, which then cuts it at full depth. 0 for no allowance.
help-passes-last_pass_direction = Which way the last pass travels. Left empty, as the other passes.
help-passes-skin = A thin layer left at the bottom, above the underside of the sheet, so that a part stays held without tabs. 0 for none.
help-passes-skin_cut_off = The last pass cuts the skin off. Off, the skin stays and you break the parts out by hand.
help-passes-tabs-mode = Leave small bridges of material (tabs) so a cut-out part does not move: `off`, a `count` of them, one every `distance`, or at chosen `points`.
help-passes-tabs-count = Number of tabs on each curve, spread evenly and moved off corners and small arcs by the tool radius and half the tab width. A curve with less room gets fewer.
help-passes-tabs-distance = Distance between tabs along the curve.
help-passes-tabs-points = Positions of the tabs, as `x y z` in the model, separated by `;`. Each tab goes to the curve nearest to it and stays there when a size changes.
help-passes-tabs-width = Width of each tab. Left empty, the tool diameter.
help-passes-tabs-height = How thick the material left in each tab is. It is measured from the bottom of the cut, or from the underside of the stock where the cut goes past it.
help-passes-tabs-ramp_angle_deg = The angle the path rises over a tab at.
help-passes-chamfer_width = The width of the chamfer across its face.
help-passes-tip_offset = How far the tip of the V tool stays clear of the corner, so it does not touch the wall.

# Passes group: pockets, facing, optimised load
help-passes-pattern = How the tool covers the area: `offset` follows the outline inward or outward, `raster` runs straight passes, `parallel` and `scallop` are the 3-D patterns.
help-passes-offset_order = For an offset pattern, whether to start in the middle (`inside_out`) or at the outline (`outside_in`). Where the area divides into several places, this is the order in each of them: one place is cleared before the tool goes to the next.
help-passes-tools = Several tools for one pocket, in the order in which they cut. The first one takes the pocket, and each next one cuts what is left, so put the larger ones first. Spindle speed, feed, step down and stepover come from the cutting data of each tool, unless a value is given for the tool in the list. A toolpath has either one tool or this list.
help-passes-tools-tool = The tool of this entry.
help-passes-tools-spindle_rpm = Spindle speed of this tool, in place of the one in its cutting data.
help-passes-tools-feed = Cut feed of this tool, in place of the one in its cutting data.
help-passes-tools-step_down = Step down of this tool, in place of the one in its cutting data.
help-passes-tools-stepover = Stepover of this tool, in place of the one in its cutting data.
help-passes-pocket_order = Which pocket of a level comes next: the one picked next (`selection`), or the ones that make the way between them short (`shortest`).
help-passes-wall_allowance = What the other passes leave on the wall for the pass along it, which goes down level by level like them. With a list of tools, all but the last tool leave it too. 0 for no allowance.
help-passes-wall_pass = When the tool goes along the wall on each level: `first`, `last`, or not at all (`none`). Left empty, it is where the pattern and the offset order put it, and last with a wall allowance. With `none` the wall allowance stays on the wall, and a warning says so.
help-passes-overlap = How far the passes run past the edge of the area, so the tool clears it completely.
help-passes-final_step_down = A smaller last step, to leave a better floor.
help-passes-fine_step_down = A smaller step-down used where the surface is nearly flat. Left empty, it is off.
help-passes-optimal_load = How much of the tool is in the cut sideways at any moment, as a distance. Optimised load keeps this steady so the tool is not overloaded.
help-passes-min_cutting_radius = Smallest radius the path may turn on. Smaller turns are rounded off. Where that would hold the tool in more material than the load, it turns more sharply.
help-passes-flat_detection = Find flat areas of the model and cut them at their exact height. With picked faces, only the flat ones among them.
help-passes-region_order = Whether to machine the steep parts or the shallow parts first.
help-passes-threshold_deg = The slope that separates steep from shallow, in degrees from flat.
help-passes-steep-step_down = Step-down used on the steep parts.
help-passes-steep-scallop_height = Scallop height used on the steep parts.
help-passes-steep-direction = Cut direction on the steep parts.
help-passes-shallow-pattern = Pattern used on the shallow parts.
help-passes-shallow-stepover = Stepover used on the shallow parts.
help-passes-shallow-scallop_height = Scallop height used on the shallow parts.
help-passes-shallow-pass_angle_deg = Pass angle used on the shallow parts.
help-passes-shallow-direction = Cut direction on the shallow parts.

# Passes group: engraving, tracing, bores, drilling
help-passes-max_depth = The deepest the V tool may go. Left empty, the height of the tool's cone.
help-engrave-passes-max_depth = How deep the carving goes, from the start depth. Where a shape is so wide that the V tool would go deeper, it gets a flat area at this depth. Left empty, the height of the tool's cone. On a Sheet it must be given.
help-engrave-passes-step_down = How deep each level of the V tool cuts. The tools for the flat areas have their own.
help-passes-corner_sharpening = Moves up into the sharp corners, so that they come out sharp. Off, each corner is as round as the tool is wide at that depth.
help-passes-flat_tools = End mills that clear the flat areas before the V tool, in the order in which they cut: put the larger ones first. They stay clear of the sloping walls, and the V tool cuts the walls and what is left at their foot. Spindle speed, feed, step down and stepover come from the cutting data of each tool, unless a value is given for the tool in the list. Without a list the V tool clears the flat areas itself.
help-passes-flat_tools-tool = The tool of this entry.
help-passes-flat_tools-spindle_rpm = Spindle speed of this tool, in place of the one in its cutting data.
help-passes-flat_tools-feed = Cut feed of this tool, in place of the one in its cutting data.
help-passes-flat_tools-step_down = Step down of this tool, in place of the one in its cutting data.
help-passes-flat_tools-stepover = Stepover of this tool, in place of the one in its cutting data.
help-passes-clear_flat = The V tool clears what the tools before it left on the flat areas. Off, that stays, and a message shows where.
help-engrave-passes-stepover = How far apart the passes are with which the V tool clears a flat area. It leaves a ridge between two passes, which is lower with a smaller stepover. Left empty, the ridges between straight passes are at most 0.1 mm high.
help-passes-lines = Which curves are cut as one line along the curve, and not as a shape: only the open ones, or all of them. Text in a single-line font needs `all` where its letters are closed, like an O.
help-passes-line_depth = How deep the lines are cut. Give this or the line width.
help-passes-line_width = How wide the lines are at the surface. The tool goes as deep as that takes. Give this or the line depth.
help-geometry-border = Raises the shapes: what lies between them and a border round them is cut, and the shapes stay.
help-geometry-border-curves = Closed curves that go round all the shapes. Give these or a border distance.
help-geometry-border-distance = How far the cut goes outward from the shapes. Give this or border curves.
help-passes-depth_mode = `heights` cuts at the depth set in Heights. `curve` follows the depth of the curve itself.
help-passes-curve_depth = With the depth following the curve, how deep to cut below it.
help-passes-side_offset = Move the path sideways off the curve by this distance.
help-passes-feature = Whether the circle is a `hole` to cut inside or a `boss` to cut around.
help-passes-pitch = For a bore, the distance the helix drops per turn. For tapping, the thread pitch.
help-passes-finishing_pass = Add one light pass at the final size.
help-passes-bottom_circle = Cut a full circle at the bottom of the hole.
help-passes-cycle = The drilling cycle: plain `drill`, `spot`, `dwell` at the bottom, `peck` (retract after each peck), `chip_break` (small retract), `tap`, `ream` or `bore`. If the post has no such cycle, FluutCAM writes the moves out instead.
help-passes-peck_depth = How deep each peck goes before the drill retracts.
help-passes-chip_break_retract = How far the drill backs off to break the chip.
help-passes-dwell_s = Seconds to wait at the bottom of the hole, or for a dwell.
help-passes-depth_to = Whether the depth is measured to the `tip` of the drill or to where the `full_diameter` is reached.
help-passes-to_cone_tip = For a hole with a cone-shaped bottom, drill to the tip of the cone.
help-passes-retract_mode = Whether to return to the retract height (`retract`) or the feed height (`feed`) between holes.
help-passes-hole_order = Drill the holes in the shortest route (`shortest`) or in the order selected.

# Passes group: rotary
help-passes-radial_step_down = How deep each level cuts, measured in toward the axis.
help-passes-stepover_x = How far the tool moves along the axis between passes.
help-passes-stepover_deg = How far around the axis the tool moves between passes, in degrees.
help-passes-a_start_deg = The rotary angle where the toolpath starts, in degrees.
help-passes-a_end_deg = The rotary angle where the toolpath ends. Left empty, one full turn from the start.
help-passes-advance = How far the tool moves along the axis for each turn of the spiral.
help-passes-start = Whether the spiral starts at the start or the end of the range.
help-passes-ring_link = How the tool moves to the next ring: in a `step` at the end of the turn, or along a `helical` path.
help-passes-rotation = Spiral direction seen from above: `ccw` is counter-clockwise, `cw` clockwise.
help-passes-machine_corners = Run the spiral out into the corners so they are cut too.
help-passes-centre = The centre of the spiral. Left empty, the centre of the area.
help-passes-cut_direction = Whether the cut is a climb or a conventional cut.
help-passes-continuous = Join the rings into one continuous path where possible.

# Passes group: manual NC
help-passes-kind = What to insert in the program: a `stop`, an `optional_stop`, a `comment`, a `dwell`, or `pass_through` text written as it is.
help-passes-text = The text for a comment or pass-through. `pass_through` text is written unchecked: you are responsible for it.

# One or two plain sentences per toolpath type, shown at the top of its page.
# Roughing removes the bulk of the material quickly and leaves some behind;
# finishing cuts to the final size.

# Artwork on a Sheet
help-artwork-drawn = Width and height of the curves that the file shows, before the size below is applied.
help-artwork-anchor = The place on the sheet that X and Y are measured from. The same place of the artwork lies there: at the back right corner, its back right corner.
help-artwork-at = The distance from the anchor. X goes to the right, Y to the back. At 0 the artwork lies at the anchor.
help-artwork-turn = Counter-clockwise, about the anchor of the artwork.
help-artwork-size = The size before it is turned. A new size stays when the file is imported again: the artwork is made larger or smaller by a factor.
help-artwork-keep = On: a new width changes the height by the same factor, and a new height the width.
help-artwork-mirror = Left and right are exchanged, as you see it on the sheet. For a part that is cut from the back.
help-artwork-room = Width and height of the place that it takes on the sheet, turned as it lies.
help-shape-size-0 = The width of the shape, from left to right before it is turned.
help-shape-size-1 = The height of the shape, from front to back before it is turned.
help-shape-corner-style = Square, a quarter circle, a straight cut, or a quarter circle that goes into the rectangle.
help-shape-corner-radius = The radius of a round or cut-in corner, or what a chamfer takes off each side.
help-shape-diameter = The diameter of the circle. For a polygon and a star it goes through the corners.
help-shape-sides = How many sides the polygon has, 3 or more. A toolpath that picks one side asks again after a change.
help-shape-points = How many points the star has, 3 or more. A toolpath that picks one side asks again after a change.
help-shape-inner = The diameter of the circle through the inner corners.
help-shape-length = The length from end to end.
help-shape-width = The width of the slot, which is also the diameter of its round ends.

# V inlays (#147).
help-inlay-artwork = What the inlay has the shape of. All that lies on the Sheet of the pocket can be chosen.
help-inlay-pocket-depth = From the surface of the sheet to the floor of the pocket. Narrow parts are less deep: the V tool goes down until it touches both sides.
help-inlay-glue-gap = What stays free for the glue between the face of the plug and the floor of the pocket. The walls touch.
help-inlay-surface-gap = What stays free between the two sheets when they are glued. The sheet of the plug is cut off there afterwards.
help-inlay-border = How far round the plug its sheet is cleared. The tools go round the plug there.
help-inlay-plug-depth = From the surface of the sheet of the plug to the floor round it: the depth of the pocket, less the glue gap, and the gap between the sheets.
help-inlay-full-from = Parts of the shape that are narrower than this get no floor: the V tool does not reach the full depth there.
help-inlay-setup = The Sheet that this half is cut from.
help-inlay-enabled = Off: this half is not calculated and not in the program. The other half is not changed.
help-inlay-anchor = The place on the sheet that X and Y are measured from. The same place of the plug lies there.
help-inlay-at = The distance from the anchor. X goes to the right, Y to the back.
help-inlay-turn = Counter-clockwise, about the anchor of the plug. Turn it so that the grain of both sheets runs the way you want.
help-inlay-spindle-rpm = The speed of the V tool in both halves.
help-inlay-feed = The feed of the V tool in both halves.
help-inlay-step-down = How deep the V tool cuts in one pass.
help-inlay-stepover = Between the passes of the V tool on a floor.
