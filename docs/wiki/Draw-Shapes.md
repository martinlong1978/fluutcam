# Draw shapes on a Sheet

On a [Sheet](Setups-Stock-and-Zero#a-sheet) you can draw rectangles, circles, ellipses, polygons, stars, slots and lines with arcs. A shape is artwork, like a [drawing that you bring in](Place-Artwork): you place it, turn it and pick it for a toolpath in the same way.

![The Circle tool with the typed size](images/draw-shapes.png)

The Sheet must have its width and length. The tools are in the group **Shapes** of the **Draw** stage, in the menu of the viewport (right-click beside the artwork) and in the [command palette](Keyboard-Shortcuts#command-palette). A tool always draws in the [2D view](2D-View).

## Draw by dragging

| Tool | Key | Drag |
|---|---|---|
| **Rectangle** | **R** | From one corner to the other |
| **Circle** | **C** | From the centre out |
| **Ellipse** | | From one corner of its box to the other |
| **Polygon** | | From the centre out. It has six sides to begin with |
| **Star** | | From the centre out. It has five points to begin with |
| **Slot** | | From the centre of one round end to the centre of the other |

The pointer catches at the places that a [drag of artwork](2D-View#snap) catches at. Hold **Alt** to draw where the pointer is. Nothing changes in the project until you let go. Each shape is one undo step, and it is selected afterwards.

The tool stays on for the next shape. **Esc**, **End tool** or its command ends it.

## Draw with typed sizes

Click once, without a drag. A small window opens with the sizes, and the shape shows with its middle at the point you clicked. Type the sizes and press **Enter** or **Create**. **Cancel** or **Esc** gives them up.

A size takes a sum such as `3*25+10`. The sum is calculated once: the project keeps the number.

## Lines and arcs

Choose **Line and arc** (**L**) and click each point.

- **Enter**, a double-click or **Finish** ends the path open.
- A click on the first point, or **Close**, closes it.
- **Backspace** takes the last point back.
- **A** changes between line and arc. For an arc, click a point that the arc goes through, and then its end.
- **Esc** gives the path up. A second **Esc** ends the tool.

Only a closed path can be a pocket or a part that is cut out. An open one can be engraved or followed.

## Change a shape

Select the shape. The group **Settings** of the inspector has its sizes, and each change shows at once.

| Shape | Settings |
|---|---|
| Rectangle | Width, height, corners (square, round, chamfer or cut in) and the size of the corners |
| Circle | Diameter |
| Ellipse | Width, height |
| Polygon | Sides, diameter of the circle through its corners |
| Star | Points, outer and inner diameter |
| Slot | Length from end to end, width |

A size that cannot be cut, such as a corner that is larger than half a side, is refused with a message, and the shape stays as it was.

If you size a shape with the handles of the 2D view, it gets a factor on top of its settings. The group **Place** then shows **Width** and **Height**. A circle with different factors is cut as an ellipse of short moves.

**Duplicate** makes a second shape with the same settings, a little to the front and the right.

## Shapes and toolpaths

A circle, a rounded corner and the end of a slot stay true arcs in the program.

A change of a size makes the toolpaths that cut the shape out of date. A toolpath that picks one side of a shape keeps that side when you change sizes. If you change the number of sides or points, or the style of the corners, the toolpath has an error and asks you to **Confirm picks** or to pick again. It never takes another side by itself.

## Next

- [Toolpath types](Toolpath-Types)
- [Scripting](Scripting): make the same shapes from a script
