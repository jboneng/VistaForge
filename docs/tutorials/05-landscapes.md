# 5. Landscapes

Vista Forge is a landscape studio at heart. In this tutorial you build a mountain lake: a range
of mountains, an island covered in pines, rippling water, clouds and haze.

![The finished landscape](images/05-result.webp)

## 1. Water

Start with **File > New Scene** and add a **Water Plane** from the Create palette: a plane that
reaches to the horizon, made of the Water material. Select it and choose **Objects > Edit
Water...** (or click **W** beside it):

![The Water Editor](images/05-water.webp)

Pick a **Sea state** (Flat, Calm, Breeze, Choppy, Long swell, Rough sea, Storm), then shape the waves: their height and
length, **Ripples** on top, and **Foam** on the crests. **New pattern** shuffles them. With the
timeline open the waves roll on by themselves.

## 2. Mountains and an island

Add a **Terrain** from the Create palette, twice: one far away and very wide for the mountains,
one low in the water for the island. Select a terrain and click **E** beside it (or **Objects >
Edit Terrain...**):

![The Terrain Editor](images/05-terrain.webp)

* pick a **style** (Mountains, Ridges, Hills, Canyon, Island) and a size, then reshape it with
  **Fractal**, **Smooth**, **Erode**, **Water erosion**, **Sharpen**, **Plateau** or **Invert**;
* paint on the terrain's map with the **Brush**: drag to raise it, right-drag to lower it;
* **Colour by altitude** colours it with height: grass low, rock higher, snow on top. Pick **Alpine**,
  **Desert**, **Volcanic**, **Greens** or **Grey**, or set your own colours;
* **Smooth shading** rounds off the facets.

Stretch the mountains wide and push them far back, and sink the island's edges into the water.

## 3. Scatter trees

Make one tree: **Objects > Add > Tree...** opens the Tree Lab (oak, pine, birch, willow, bush,
dead tree, palm). Make a pine. Then, with the pine selected, choose **Objects > Scatter on
Terrain...**:

![Scatter on Terrain](images/05-scatter.webp)

Click **Use selection** for what to scatter, pick the island to scatter it on, set how many,
how big, how far apart, and which heights and slopes they may grow on (here: the lower, gentler
slopes), and click **Scatter**. **Scatter again** with **New pattern** tries another
arrangement. Hide the original tree afterwards.

The wireframe shows the whole scene laid out:

![The scene in wireframe](images/05-wire.webp)

## 4. Sky, clouds and haze

The sky makes a landscape. Click the **Sky & Fog** palette title for quick changes, or **Sky&Fog
> Edit Sky&Fog...** for everything:

![Edit Sky&Fog](images/05-sky.webp)

* the **sun**: height and direction, colour and intensity. A sun behind the camera lights the
  mountains; a low sun ahead gives silhouettes and a golden glow;
* the **sky colours**: dome and horizon;
* **clouds**: cumulus and stratus, their amount, size and colour. With the timeline open, they
  drift with the wind set in the timeline's Settings;
* **haze** and **fog** soften the distance; a little haze makes the mountains feel far away.

## 5. Render

Frame the view with the camera controls, then render. A landscape with many trees and waves
takes longer than a few shapes; the **Plop** button above the document renders just a
rectangle you drag, for a quick look at one part.

## What's next

Give everything richer surfaces in [tutorial 6](06-materials.md).
