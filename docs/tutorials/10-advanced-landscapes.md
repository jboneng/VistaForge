# 10. Advanced landscape generation

[Tutorial 5](05-landscapes.md) built a mountain lake from the classic terrain styles. This one
goes further: an alpine massif washed by rain, a terrain that knows where its ridges, rivers
and sheltered hollows are, and a landscape material that paints rock, scree, grass and snow
where each belongs.

![The finished massif in the Alpine landscape material](images/10-result.webp)

## 1. An alpine massif

Add a **Terrain** from the Create palette, make it big in **Object Attributes** (about 600 ×
140 × 600: the sizes are metres), and open the Terrain Editor (**E** beside it).

![The Terrain Editor, showing where water flows](images/10-terrain.webp)

Under **Elevation**, two styles are made for big mountains:

* **Alpine**: one big massif of sharp ridges and arêtes, like the Alps.
* **Mountain range**: a chain of sharp peaks running from side to side, for a backdrop. Stretch
  it wide in Object Attributes and push it far back.

**Falloff** decides how the next **Fractal** drops toward the sides of the terrain:

| Falloff | Gives |
|---|---|
| Round | one mountain, highest in the middle |
| Edges only | full height right across, with a soft drop near the sides |
| None | land that runs to the edges, for laying terrains side by side |
| Automatic | Round for the classic styles, Edges only for Alpine and Mountain range |

Then let it rain. **Water erosion** sends raindrops downhill: they carve gullies where they
speed up and leave soil in the valley floors where they slow down. **Rain** sets how much falls
per click. Click two or three times, or raise Rain, for deeper valleys.

## 2. Read the land: shape maps

**Show**, above the height map, switches the map to what the land's shape says about each
point. These maps are worked out from the heights, and they follow every change you make:
generating, eroding, painting or importing.

| Map | Bright where |
|---|---|
| Ridges and hollows | the land stands above its surroundings: crests and ridges (gullies are dark) |
| Water flow | rain would run: streams and rivers. Hollows with no way out fill up as lakes and spill over |
| Wetness | water collects and stays: valley floors, lakes, gentle slopes below a big catchment |
| Open sky | the point sees most of the sky; narrow valleys and the feet of cliffs are dark |

The picture above shows **Water flow**: the river network the rain carved. You don't paint
with these maps directly. The landscape material in the next step uses them to decide where
each kind of ground goes.

## 3. Paint it in layers

**Colour by altitude** (tutorial 5) colours a terrain by height alone: grass low, rock higher,
snow on top. Real mountains don't work that way. Snow lies on gentle ground and in shade, scree
gathers in gullies, grass grows where it's flat and wet. A **landscape material** places each
layer by rules like these.

![Colour by altitude (left) and the Alpine landscape material (right)](images/10-layers.webp)

Select the terrain, open the Materials Composer, and click **Make a landscape...** next to
**Landscape**. The **Landscape Lab** opens with a starting stack:

![The Landscape Lab](images/10-landscape.webp)

The list on the left is the stack, top layer first: a layer covers the ones below it where its
rules say. Tick a layer to show or hide it, use ▲ and ▼ to move it, and **Add**, **Copy** and
**Delete** to change the stack. The small picture is the terrain at its real size under your
scene's sky.

For the selected layer:

* **Surface**: a texture, its **Size** in metres, a **Tint**, **Bump**, **Shine** and
  **Reflection** (wet rock, ice), and **Large-scale variation**.
* **Where it lies**: tick the rules you want. The layer covers the ground where all of them
  agree. Each rule has a range (**from**, **to**) and a **soft** edge.

| Rule | Values |
|---|---|
| Altitude | 0 the terrain's lowest point, 1 its highest |
| Slope | 0° flat to 90° a sheer wall |
| Facing | toward the sun, away from it (shaded slopes), or a compass direction |
| Ridges and hollows | -1 a deep gully, 0 plain ground, 1 a sharp ridge |
| Water flow | 0 where no water runs, 1 the main river |
| Wetness | 0 dry, 1 where water collects |
| Open sky | 0 enclosed, 1 open to the sky |

* **Edges**: **Breakup** moves the layer's edges with a noise (its **wiggle size** in metres),
  so the snow line is ragged rather than a smooth band. **Pattern decides edge** lets a layer
  show first on the high spots of its own pattern: snow fills the cracks, grass pokes through
  thin sand.

A few rules to try on the Alpine stack:

* Snow on the tops, but lower down on shaded slopes: one snow layer with Altitude 0.7 to 1,
  and a second with Altitude 0.45 to 1 and Facing away from the sun.
* Scree only in the gullies: Ridges and hollows -1 to -0.2, Slope up to 40°.
* Grass on wet, gentle ground: Slope 0° to 25°, Wetness 0.3 to 1.

Press the green tick to keep the changes, or the red cross to undo them.

## 4. Start from a preset

**Presets...** in the Landscape Lab replaces the stack with a ready-made landscape. The same
presets are at the end of the Composer's built-in materials, named "... landscape": Alpine,
Highlands, Desert canyon, Volcanic, Arctic, Autumn hills and Vaporwave.

![Highlands, Desert canyon, Volcanic and Arctic on the same massif](images/10-presets.webp)

They are sized for terrains a few hundred metres across. On a much smaller or larger terrain,
change each layer's **Size**. A layer's **Glow** makes it give off its own light, like the
volcano's lava and the Vaporwave streams.

## 5. Textures that hold up on big terrains

A pattern that looks right on a ball can fall apart on a mountain. Three settings in a
texture's mapping fix that. Landscape layers have the first and the third switched on already.

* **Mapping: World, from three sides** lays the pattern flat from above, from the front and from
  the side, and blends them by which way the surface faces. "World top" lays the pattern from
  above only, so on steep walls it smears into long streaks:

  ![World top (left) smears down the cliffs; from three sides (right) stays sharp](images/10-mapping.webp)

* **Large-scale variation** shifts the colour lighter or darker, warmer or cooler, in broad
  patches across the land, so a big terrain doesn't look like one pattern repeated. **patches**
  sets their size in metres.
* **Smooth out detail too fine to see** smooths pattern detail smaller than a pixel to its
  average, so distant slopes stay calm instead of flickering, especially in big pictures and
  animations.

Two more helpers sit under each texture's **Scale**:

* **Features about ... to ...** gives the size of the pattern's finest detail and its largest
  blobs in metres, so you can tell whether it will read as pebbles or continents.
* **Fit to object** picks the scale that gives about four of the largest features across the
  selected object.

The texture shapes made for landscapes are **Ridges**, **Billows**, **Warped fractal**,
**Cracks**, **Strata**, **Pebbles** and **Streaks**. The textures **Cracked mud**, **Canyon
strata**, **Scree**, **Lava flow** and **Weathered cliff** show them off, sized in metres.

## What's next

Cover the ground with rocks and grass in [tutorial 11](11-rocks-grass-scatter.md), or put a
sea of clouds round the peaks in [tutorial 12](12-advanced-skies.md).
