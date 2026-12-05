# 8. Bryce scenes and presets

Vista Forge was made in the spirit of Bryce, the landscape studio of the 90s. If you have Bryce
files, you can open them, and build a library of your own Bryce objects, materials and skies.
Nothing from Bryce ships with Vista Forge: everything comes from your own copy.

## Opening Bryce scenes

Choose **File > Open Scene...** and pick a Bryce 3D scene (**.br3**), a Bryce 2 scene (**.brc**)
or a file of object presets (**.obp**). You can also drop the file onto the window.

Vista Forge reads the objects (primitives, terrains, booleans, imported meshes), their materials
and textures, the lights, the camera and the sky. What it can't carry over exactly is listed
in a notes window when the scene opens. An imported scene opens as a new, unsaved scene: **Save
Scene** keeps it as a Vista Forge `.vfscene` file.

## Building your preset library

Bryce comes with hundreds of preset objects, materials and skies. Vista Forge can turn them into
a library you can browse: click **Presets...** above the document (or **File > Preset
Library...**). The first time, the library is empty:

![The preset library before anything is imported](images/08-library.webp)

Click **Import Bryce 3D folder...** (or **File > Import Bryce 3D Folder...**) and pick the folder
Bryce 3D is installed in. Vista Forge copies the asset files and turns the object presets,
materials, skies and textures into its own library on your computer, with thumbnails rendered
by its own engine. It takes a few seconds.

Once it's built:

* **Objects** add to the scene in front of the camera, trees with their leaf pictures;
* **Materials** appear in the Materials Composer, under the **Bryce 3D** tab;
* **Skies** apply in one click;
* **Textures** go onto the selected object: Bryce's procedural textures become Vista Forge ones,
  with their colours, scale and bumps (close to Bryce's, not exact copies).

The library is private to your computer and keeps working even if you delete the Bryce folder
later. If Bryce objects ever show as flat squares, or textures are missing after an update,
**Rebuild from stored copies** in the library window rebuilds it.

## Your own objects

Whatever their origin, you can keep objects for later: select them and choose **Objects > Save
to My Objects...**. They're saved with their materials, textures and pictures, so they work in
any scene and on another computer. **Objects > Add > My Objects...** adds them back.
