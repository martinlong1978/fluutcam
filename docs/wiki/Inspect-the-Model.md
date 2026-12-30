# Inspect the model

The Model stage of the ribbon has three tools for looking at the model before you machine it: **Visibility** (show and hide bodies), **Measure**, and **Section view**. All three change only what the viewport shows. They are not saved in the project, they are not undo steps, and they do not change any Setup, toolpath, simulation or G-code.

## Show and hide bodies

Each body under **Model** in the Browser has an eye in front of its name. Click the eye to hide the body in the viewport; click it again to show it. A hidden body's name is greyed out and its eye is struck through.

The same commands are in three other places. Each one acts on the selected body, or on the body of the selected face:

- the ribbon's **Visibility** group (Model, Toolpaths and Simulate stages): **Hide body** (it says **Show body** when the body is hidden), **Isolate** and **Show all**;
- the context menu of a body in the Browser, and of a face in the viewport (right-click it);
- the inspector of a body: click the body's name in the Browser.

**Isolate** shows the body alone and hides every other body. **Show all** shows everything that is hidden, bodies and [toolpaths](Calculate-and-Simulate#hide-the-toolpaths); it is also on the menu of the **Model** row and on the viewport's menu.

A hidden body is still part of its Setups. Its toolpaths still cut it, Calculate still uses it and Simulate still checks against it; you only stop seeing it. The inspector of a hidden body says so. A hidden body cannot be picked in the viewport, except while you pick the bodies of a Setup: then every body shows.

The bodies you hide stay hidden while the project is open. They are shown again when you open the project next time.

## Measure

Click **Measure** in the ribbon's **Inspect** group (or right-click the viewport and choose **Measure**). The button looks pressed while Measure is on. A banner at the top of the viewport says what to do, and the **Measure** panel opens at its top left.

![Measure: the depth of the pocket](images/measure.png)

Click up to two things on the model:

- a **point**: a click within a few pixels of a corner (vertex) or of the centre of a circle or arc takes that point. The pointer shows a blue ring on the point it would take;
- an **edge**: a straight edge, a circle or arc, or any other curve;
- a **face**: a flat face, a cylinder or a sphere.

The face or edge under the pointer lights up blue, and the picks are orange. A click on a pick takes it off again. A third click starts a new measurement.

What you get:

| Picks | Values |
|---|---|
| One point | Its X, Y and Z |
| One straight edge or curve | Its length |
| One circle, arc, cylinder or sphere | Its radius and diameter |
| Two points | The distance, and the X, Y and Z differences from the first to the second |
| A point and a flat face | The distance along the face's normal |
| A point and a straight edge | The distance square to the edge |
| A point and a circle or sphere | The distance to its centre |
| A point and a cylinder | The distance to its axis |
| Two flat faces | The angle between their normals; if they are parallel, also the distance between them |
| A flat face and an edge or a cylinder | The angle between them; if they are parallel, also the distance |
| A flat face and a circle | The distance from its centre to the face, and the angle between them |
| Two straight edges | The angle between them (if they meet at a corner, the angle of that corner); if they are parallel, also the distance between them |
| Two circles | The distance between their centres |
| A circle or point and a cylinder, or two cylinders | The distance to the axis, or between parallel axes, and the angle between axes |

Lengths are in the project's unit (the **mm** or **inch** badge); angles are in degrees. The viewport draws a line between the two picks with the first value on it. Coordinates are in the Setup's work frame, from its work zero, and include the Setup's scale. With no Setup they are in the model's own frame.

In the panel, **Copy** beside a value puts the number on the clipboard in the project unit, ready to paste into a field. **Copy all** copies every row with its name and unit. **Clear** takes the picks off. If the two picks have no measure (for example a free-form face), the panel says so.

Press **Esc**, click **Cancel** in the panel, or click **Measure** again to end it. Starting a **Pick** in the inspector also ends it.

## Section view

Click **Section view** in the ribbon's **Inspect** group (or on the viewport's menu). A plane cuts through the model, and the **Section view** panel opens.

![Section view across X](images/section-view.png)

- **Plane**: **X**, **Y** or **Z** cuts across that axis of the Setup's work frame, through the middle of the model. **Face…** waits for a click on a flat face, and then cuts along it. A click on a face that is not flat is refused; Esc stops waiting.
- **Offset**: drag the slider to move the plane along its normal, or click the number and type a value in the project unit. The slider spans the model; a typed value can go beyond it.
- **Flip**: keep the other side of the plane.
- **Close section** ends Section view; so does a second click on **Section view**.

The model is cut away on one side of the plane. Where the plane cuts the faces, the cut is outlined in amber, and the inside of the model seen through the cut is flat grey, so solid material reads as a solid section. Picking in the viewport goes through the part that is cut away, so you can measure inside the model.

After **Simulate**, the section cuts the simulated stock in the same way, with the same plane, offset and flip, so you can see inside pockets and slots in profile. The inside of the stock seen through the cut is flat grey too; the amber outline is drawn on the model's cut only.

![Section view of the simulated stock](images/section-stock.png)

The toolpaths, the stock box and the fixtures are drawn whole. The section is not saved and does not change any toolpath or simulation: Simulate's findings and the G-code are the same with or without it.

## Related

- [Interface tour](Interface-Tour): the Browser, the viewport and the inspector.
- [Import a model](Import-a-Model).
- UAT cases: [UAT: Model tools](UAT-Model).
