# The 2D view of a Sheet

A [Sheet](Setups-Stock-and-Zero#a-sheet) can be shown flat, straight from above, with X to the right and Y up. In this view you move, turn and size [artwork](Place-Artwork) with the mouse.

![The 2D view of a Sheet](images/artwork.png)

## 2D or 3D

The first Sheet that you select opens in the 2D view. After that the window keeps what you choose, until you close it. The other kinds of Setup always show in 3D.

These switch between the two:

- **2D** and **3D** at the bottom right of the viewport
- **2D view** (**D**) in the **Draw** stage, in the **Setup** stage while a Sheet is selected, in the menu of the viewport and in the menu **⋯** of the Sheet's inspector
- a drag of the view cube, a click on one of its other sides, or a drag with **Shift** and the middle button: these turn the view, so it goes to 3D

| Mouse in the 2D view | Result |
|---|---|
| Drag with the right or the middle button | Pan |
| Wheel | Zoom. The place under the pointer stays where it is |
| Double-click beside the artwork, or the house button | Show the whole sheet |
| Click, double-click | Select artwork, or one curve of it ([Select it](Place-Artwork#select-it)) |
| Drag from an empty place | Select with a box, see below |
| Drag artwork | Move it, see below |

**Measure**, **Section view** and picking work as in 3D. While one of them waits for a click, no artwork can be dragged.

## What it shows

- **The sheet** with its edge, and the fixtures.
- **Rulers** at the top and at the left, in the unit of the project. They count from the front left corner of the sheet, as the place of a clamp does, and not from the work zero. A mark in each follows the pointer.
- **A grid** that counts from the same corner. Its step follows the zoom: when you zoom in, it gets finer. **Grid** (**G**) shows or hides it.
- **The work zero**, with the words **Z0 top** or **Z0 table**. From above you cannot see which of the two it is, so read them.
- **Artwork**, and the toolpaths over it.
- **Artwork past the edge** of the sheet: the part outside has a hatch and a colour. The message `art.place.outside` says how far it is.

## Select with a box

Press the left button on an empty place and drag.

- **To the right**: takes the artwork that is fully inside the box. The box has a full line and says "Fully inside".
- **To the left**: takes all artwork that the box touches. The box has a dashed line and says "All that it touches".

With **Shift** the box adds to what is selected. Inside an artwork the box takes its curves in the same way.

## Move, turn and size

Selected artwork has a frame with handles.

![Artwork is dragged: the numbers at the pointer, and the sign of the place that it caught at](images/artwork-drag.png)

| Drag | Result | With **Shift** |
|---|---|---|
| A line of the artwork, or a place inside its frame | Moves it. Artwork that was not selected is selected first | Along X or along Y only |
| The round handle above the frame | Turns it about the middle of the frame | Steps of 15° |
| A corner | Sizes it. The opposite corner stays | Keeps the proportions |
| The middle of a side | Changes the width or the height. The opposite side stays | Keeps the proportions |

The pointer gives round numbers. How round they are depends on the zoom.

**Exact numbers.** While you hold the button, type a number. It goes into the field at the pointer that has the orange border, and takes a sum such as `120/2+5`. **Tab** goes to the next field, and **Shift+Tab** to the one before. A field without a typed number still follows the pointer. For a move and a turn the number is **by how much**; for a size it is the new width or height. Let go of the button or press **Enter** to finish.

**Esc** gives the drag up, and the artwork is where it was. If a typed text is not a number when you let go, nothing changes and a message says so.

The project changes when the drag ends, in one undo step. The toolpaths that use the artwork are then out of date. The inspector shows the new numbers: X, Y, Turn, Width and Height count from the anchor as before.

**Several artworks** have one frame. They move, turn and size as one, also in one undo step. When one of them lies at an angle that is not a quarter turn, the frame has handles at its corners only, and the proportions stay: a different width and height would skew the artwork.

You can drag while toolpaths are calculated. The artwork stays where you put it, and the project gets the new place as soon as the calculation lets it.

Hidden artwork has no handles and does not move with the rest. On the **Simulate** stage nothing can be moved.

## Snap

With **Snap** (**S**) a drag catches at places near it. A sign and a word show what it found:

| Word | What it is |
|---|---|
| **End**, **Middle**, **Centre** | Of a line, an arc or a circle of other artwork |
| **Crossing** | Where two curves of other artwork cross |
| **Edge of the sheet**, **Centre of the sheet** | |
| **In line** | A side or the middle of the frame is level with other artwork. A dashed line goes to it |
| **Grid** | A line of the grid, while the grid shows |

- **Ends, middles, centres and crossings** catch the place where you hold the artwork. So take hold of it close to the corner, or in the centre, that has to go somewhere. If no such place is near, the nearest corner of the frame counts.
- **The edge, the centre and the lines** catch the sides and the middle of the frame, in X and in Y apart.
- Hold **Alt** to let the drag go where the pointer is.
- A number that you type is never changed.
- Turning does not catch. Use **Shift** for steps of 15°.

## The plug of an inlay

The plug of an [inlay](Make-an-Inlay) is drawn on its Sheet as it will be cut: mirrored, and in the size of the pocket. You select, drag and turn it like artwork. It has no handles for its size.

## The commands

**2D view**, **Grid** and **Snap** are in the group **View** of the **Draw** stage, in the menu of the viewport (right-click beside the artwork) and in the [command palette](Keyboard-Shortcuts#command-palette). **Grid** and **Snap** are also beside the 2D and 3D switch. Their keys do nothing while you type in a field or while a pick waits.

## Next

- [Place artwork on a Sheet](Place-Artwork): bring drawings in, and type their place
- [Draw shapes on a Sheet](Draw-Shapes)
- [Make an inlay](Make-an-Inlay)
- [Known limits](Known-Limits)
