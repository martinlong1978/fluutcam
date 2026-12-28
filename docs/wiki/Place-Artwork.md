# Place artwork on a Sheet

On a [Sheet](Setups-Stock-and-Zero#a-sheet) a DXF or SVG drawing is **artwork**, and so is a [shape that you draw](Draw-Shapes). This page shows how to bring one in, put it in its place and choose it for a toolpath. The **Draw** stage of the ribbon has the commands.

![Artwork on a Sheet in the Draw stage](images/artwork.png)

You need a project with a Sheet that has its size: see [Add a Sheet](Add-a-Setup#add-a-sheet).

## Bring a drawing in

1. Click the Sheet, or something on it. Open the **Draw** stage and click **Place artwork**. The command is also in the **Model** stage, in the menu of the Sheet and in the menu **⋯** of its inspector.
2. Choose the file in your system's file dialog.
3. A window shows the drawing in the middle of the sheet, to scale. Nothing in the project has changed yet.

   ![The size of a drawing before it is placed](images/place-artwork.png)

4. A DXF file does not say its unit for certain. Choose the one that gives the right size: the list has the width and height for each. If the file names a unit, that one is chosen and says "named in the file". An SVG file gives its own size, so there is no list.
5. Click **Place** or press **Enter**. The artwork lies in the middle of the Sheet and is selected. This is one undo step. **Cancel** or **Esc** leaves the project as it is.

The window tells you when the drawing is larger than the sheet, and when it is so small that the unit is most likely wrong. You can place it all the same.

If the project has more than one Sheet, choose the Sheet in the window.

**Import model** opens the same window for a drawing when the project has a Sheet.

## Select it

| Do this in the viewport | Result |
|---|---|
| Click a curve | The whole artwork is selected |
| Double-click a curve | You go inside the artwork, and this one curve is selected. The next click takes another curve of it |
| **Shift** and click | Adds an artwork to the selection, or takes it out again. Inside an artwork it does this with curves |
| **Esc** | One level up: from the curves to the whole artwork, and from there to the Sheet |
| Click beside everything | The Sheet is selected |
| In the [2D view](2D-View): drag from an empty place | A box selects: to the right what is fully inside, to the left all that it touches |

The name at the top left of the viewport says what is selected: "Sign, whole artwork", or "Sign, one curve" with the id of the curve.

In the Browser the Sheet has two lists, **Artwork** and **Toolpaths**. Click a row to select the artwork, and hold **Shift** to add more. If the file has layers or groups, they are under the artwork: a click selects the curves of that layer. **Select all artwork** (**Ctrl+A**) takes everything that the Sheet shows.

On the **Draw** stage a click never takes a toolpath, so a toolpath that lies on the artwork is not in the way. On the other stages it takes the toolpath.

## Put it in its place

In the [2D view](2D-View) you drag artwork to its place, turn it and size it with the handles on its frame, and type exact numbers during the drag.

Or type the place. Select the artwork. The inspector has the group **Place**:

- **Anchor**: a small picture with nine places. The place that you choose is the same on the sheet and on the artwork. With X and Y at 0 and the front left corner chosen, the artwork lies in the front left corner of the sheet. X and Y keep their numbers when you choose another anchor, so the artwork moves there.
- **X** and **Y**: how far the anchor of the artwork is from the anchor of the sheet.
- **Turn**: degrees, counter-clockwise.
- **Width** and **Height**: with **Keep proportions** on, one takes the other with it. The size is that of the artwork before it is turned.
- **Mirrored**: left and right exchanged.

Every number is one undo step, takes a sum such as `120/2+5`, and keeps its place when you change the size of the sheet.

These commands are in the **Draw** stage, in the menu of the artwork (right-click it in the viewport or the Browser) and in the menu **⋯** of the inspector:

- **Centre on sheet**. A single artwork gets the anchor in the middle, with X and Y at 0. It then stays in the middle when you change the size of the sheet.
- **Turn 90°**, counter-clockwise
- **Mirror** (**M**): left and right as you see them on the sheet, also when the artwork is turned

They work on all artwork that is selected, in one undo step. **Centre on sheet** moves several artworks together: the middle of all of them goes to the middle of the sheet, and they keep their places to each other. For that the Sheet must have its size, and one of them at least must have curves; if not, the command is grey and says why. **Turn 90°** and **Mirror** act on each artwork by itself, where it lies. To turn several as one, use the round handle in the [2D view](2D-View#move-turn-and-size).

## Order, hide, rename, delete

- **Move up** and **Move down**, or dragging the row, change the order of the list. The order has no effect on the toolpaths.
- The eye hides the artwork in the viewport. **A toolpath that uses hidden artwork still cuts it.** Then the eye has a line through it, and the row says "still cut".
- **Rename** (**F2**) changes the name in the project. The file keeps its name.
- **Delete** (**Del**) takes the artwork out of the project. If toolpaths use it, a window names them first. They stay in the project, with an error until you pick something else for them.
- **Re-import** reads the drawing files again. Artwork keeps its place.

**Used by** in the inspector lists the toolpaths that cut the artwork. Click one to go to it.

## Use it for a toolpath

The quick way: select the artwork, then **Add toolpath**. The new toolpath follows all that is selected.

For a toolpath that is there already:

1. Select it, open the **Geometry** tab and click **Pick**.
2. Click a curve to take the whole artwork, and click again to take it off. Double-click to go inside and take one curve; then each click adds or removes a curve. **Esc** goes back to whole artwork, and **Esc** again ends the pick.

The list in the inspector says in words what the toolpath takes: "Sign, whole artwork", or "Sign, one curve" and its id.

**Whole or one curve?** A whole artwork follows the file: when you import a new version with one more hole, the toolpath cuts it too. A single curve stays that curve.

## Next

- [The 2D view of a Sheet](2D-View): drag, turn and size artwork, select with a box, snap
- [Artwork on a Sheet](Setups-Stock-and-Zero#artwork-on-a-sheet): the same in the project file, and what goes out of date when artwork moves.
- [Add a toolpath](Add-a-Toolpath)
- [Import a drawing](Import-a-Model#import-a-drawing): what comes in from a file and what does not.
