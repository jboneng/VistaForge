# 2. Your first render from scratch

In this tutorial you build this picture from an empty scene: a marble plinth with a tunnel cut
through it, a retro TV standing on top, a chrome ball, a checkered floor and two lights.

![The finished picture](images/02-result.webp)

Along the way you'll use basic shapes, a boolean cut, materials, an imported model, moving,
turning and aligning, lights and the camera. Allow about 20 minutes.

## 1. Start an empty scene

Choose **File > New Scene**. You get just the ground and a sky.

![A new scene: just the ground](images/02-new.webp)

## 2. Add shapes

In the **Create** palette, click the **cube**, the **cylinder** and the **sphere**. Each one
appears in front of the camera, standing on the ground.

Now shape them. Select an object and:

* **drag** it to move it across the ground (**Shift**+drag moves it up and down);
* drag a **red handle** to stretch it: a corner handle sizes all sides, an edge handle one;
* for exact numbers, click **A** beside it (Object Attributes) and type the position and size.

Make the cube a wide block for a plinth, about 9 wide, 6 high and 9 deep. Lay the cylinder on
its side (Object Attributes, turn **Z** 90°) and stretch it longer than the cube is wide, so it
runs right through the cube. Put the sphere on the ground beside them.

![A cube, a cylinder lying through it, and a sphere](images/02-shapes.webp)

> **Tip:** give objects names you'll recognise ("Plinth", "Tunnel", "Ball"): type them in the
> name field at the top of Object Attributes. **Objects > Object List...** lists them all.

## 3. Cut a tunnel with a boolean

A boolean cuts one shape out of another. Click the **cube** (the one to keep), **Shift+click**
the **cylinder**, then choose **Objects > Boolean > Subtract**.

In the wireframe the cutting shape turns orange. Render, and the cylinder is gone, leaving a
round tunnel through the plinth:

![Rendered: the cylinder is gone, leaving a tunnel through the plinth](images/02-boolean.webp)

Intersect keeps only the overlap, Union melts shapes into one solid. Booleans work on spheres,
cubes, cylinders, cones and pyramids.

## 4. Give things materials

Select the sphere and click **M** beside it (or **Objects > Edit Materials...**). The
**Materials Composer** opens:

![The Materials Composer with Chrome picked](images/02-material.webp)

On the left are ready-made materials: click **Chrome**. The ball in the preview turns to a
mirror. On the right you can change every value: colours, how shiny, how transparent, how
reflective, and more ([tutorial 6](06-materials.md) goes through them all). The green tick
keeps your changes.

Do the same for the plinth (**Marble**). For the floor, select the ground, give it a light grey
colour, and under **Picture maps** set the **Colour map** to the built-in **Checkerboard**.

## 5. Import a model

Choose **File > Import 3D Model (OBJ, glTF, STL)...** and open
`examples/retro-tv/retro_tv.obj` from the Vista Forge folder. The TV arrives with its own
materials and pictures, in front of the camera.

![The imported retro TV, selected](images/02-import.webp)

Vista Forge reads OBJ models with their MTL materials and glTF models (.gltf, .glb). Pictures
they use are copied into Vista Forge's own folder, so the scene keeps working if you move the
files.

## 6. Place it: alignment

Put the TV on the plinth exactly: select the TV, choose **Objects > Arrange > Alignment > Place On Top**
and click the plinth. The TV stands centred on top of it.

The Alignment menu has more tools like this: **Match Position**, **Size** and **Rotation**,
**Place On Surface**, **Distribute**, **Snap To Grid**, **Mirror**, **Replicate** and
**Randomize**. **Align...** opens a window that lines things up by their sides or centres:

![The Align window](images/02-align.webp)

## 7. Turn it

Press **R** (or click **R** beside the TV): three rings appear round it. Drag the **green**
ring to turn the TV round the vertical so its screen faces the camera a little more. Hold
**Shift** to turn in 15° steps. **R** or **Esc** hides the rings.

![The rotation rings](images/02-rings.webp)

> **Tip:** to treat several objects as one, select them and press **Ctrl+G** (Group Objects).
> Clicking any of them then selects the whole group.

## 8. Add lights

The sun lights the scene already. Add a **Spotlight** from the Create palette for a warm key
light. A light is drawn as a small sun with a dashed line down to the ground. Drag it up and
to the side, click **T** beside it and then click the TV: the spotlight now shines on it.

Click **A** beside the light for its settings: colour, intensity, reach, softness, size and a
visible beam.

![A spotlight's settings](images/02-light.webp)

Add a **Radial Light** on the other side with a cool blue colour and a lower intensity as a
fill light.

## 9. Frame it with the camera

Drag the **trackball** and the **crosses** in the Control palette until you like the view.
For exact framing, **Camera > Camera Settings...** sets the position, the lens (focal length
or field of view) and depth of field in numbers:

![Camera Settings](images/02-camera.webp)

## 10. Render and save

Set the size under **Output** (1280 × 720 is a good start), then click the **render ball**.

![Rendering in the studio](images/02-render.webp)

Click **Save image...** to keep the picture, and **File > Save Scene** to keep the scene. Well
done: that's a scene of your own, from nothing.

## What's next

Make it move in [tutorial 3](03-basic-animation.md).
