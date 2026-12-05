# 1. Get to know the interface

Vista Forge looks like the landscape studios of the 90s: silver palettes, glossy buttons and a
wireframe on paper. This tutorial is a tour. You won't make anything yet; by the end you'll know
where everything lives and how to look at your scene.

## The studio

Start Vista Forge. It opens on its synthwave sunset scene, drawn as a wireframe.

![The studio, with its parts numbered](images/01-studio.webp)

| | Part | What it's for |
|---|---|---|
| 1 | **Menu bar** | File, Edit, Objects, Sky&Fog, Camera, Animation, Render and Help |
| 2 | **Palette band** | three palettes, **Create**, **Edit** and **Sky & Fog**: click a title to switch |
| 3 | **Document toolbar** | the **View** switch and **Plop**, the output size, **Render** and **Save image...**; the ▴ folds it away (Ctrl+T) |
| 4 | **Control palette** | the nano preview, views, the camera controls, the render ball and the hint line |
| 5 | **Document** | your scene, as a wireframe, a rendered picture, or both |
| 6 | **Display strip** | paper, depth cue, wireframe shadows, detail, zoom and pan |
| 7 | **Select strip** | pick objects by type; the arrows step through them |

> **Tip:** hover over anything. The hint line at the bottom of the Control palette and a tooltip
> both say what it does.

## Selecting objects

Click an object in the document to select it. It turns red and shows its controls:

![A selected object: red, with handles and the buttons beside it](images/01-selected.webp)

* the **red handles** stretch and squash it (corners: all sides; edges: one side);
* the little buttons beside it: **M** opens its material, **A** its attributes (exact place,
  turn, size), **R** shows the rotation rings, **↓** drops it onto whatever is below.

Drag the object itself to move it across the ground; hold **Shift** to move it up and down.
**Shift+click** adds objects to the selection, **Esc** lets go of it, **Ctrl+Z** undoes.

## The three palettes

**Create** adds things: planes, terrains, rocks, solids, flat shapes and lights. New objects
appear in front of the camera, standing on the ground.

**Edit** changes the selection: stretch, rotate and reposition by dragging across a tile, snap
to the ground or the world's centre, and change one shape into another.

![The Edit palette](images/01-edit.webp)

**Sky & Fog** sets the sky: ready-made skies, the sun, clouds, haze and fog. Drag across a
tile to change it; the nano preview shows the result straight away.

![The Sky & Fog palette](images/01-skyfog.webp)

## Moving the camera

The camera controls are in the Control palette, under the nano preview:

* the **trackball** (the big blue ball with arrows): drag to turn the camera;
* the **crosses**: slide the camera across the ground (XZ), sideways and up / down (XY), or
  forward / back (YZ);
* the small balls beside the trackball: **banking** tilts the horizon, **field of view** zooms
  the lens;
* the **view picker** (the small scene picture with an arrow): look through the **Camera**,
  the free **Director's** view, or straight from the **Top**, **Front**, **Side**...

The Top view is handy for laying things out:

![The Top view](images/01-top.webp)

> **Tip:** the pills beside the nano preview remember views. Click an empty one to store the
> view, a filled one to go back to it.

## Rendering

Click the big silver **render ball** (or **Render** above the document). The picture builds up
in blocks and sharpens, then gets a second pass on its edges.

![The opening scene, rendered](images/01-rendered.webp)

The **View** switch above the document, three small spheres, chooses what you see:
**Wireframe** (the wire sphere), **Rendered** (the solid one), or **Wireframe + Render** (the
solid one with its wires on top). **Save image...** keeps the picture as a PNG or JPEG, at the size set
by **Output** (from 640 × 400 up to 8K).

## What's next

You know your way around. In [tutorial 2](02-first-render.md) you build a scene of your own
from nothing.
