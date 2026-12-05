# 11. Rocks, grass and painted scatter

A landscape comes alive close up: stones half sunk in the turf, grass bending in the wind, a
drift of wildflowers. In this tutorial you make rocks and grass tufts, spread tens of thousands
of them over a meadow, paint where the flowers go, and set the grass swaying.

![The finished meadow: 60,000 grass tufts, 15,000 wildflowers and 70 boulders](images/11-result.webp)

## 1. Make a rock

**Objects > Add > Rock...** puts a rock on the ground in front of the camera and opens the **Rock
Lab**:

![The Rock Lab](images/11-rock.webp)

Pick a kind: a rounded **Boulder**, a wide, thin **Slab**, a smooth **Pebble**, or sharp, broken
**Scree**. Then shape it:

* **Roughness**: how bumpy and ridged the surface is.
* **Flat base**: how much of the underside is cut flat, so it sits on the ground.
* **Sharp edges**: flat broken faces with crisp edges. At 0 the rock stays rounded.

**New stone** makes another stone of the same kind. **Material** offers three made for rocks:
**Granite** (speckled grey), **Sandstone** (warm, with fine layers) and **Mossy** (grey stone with
moss on its upper faces). Scale the rock to size it. To change it later, select it and use
**Objects > Edit Rock...**

## 2. Make a grass tuft

**Objects > Add > Grass...** puts a tuft of grass in front of the camera and opens the **Grass
Lab**:

![The Grass Lab with wildflowers](images/11-grass.webp)

Pick a kind (**Meadow grass**, **Short grass**, **Dry grass** or **Wildflowers**), then shape the
blades: how many, how far they **lean out**, how much they **bend** over, their **width**, how
**uneven** their heights are, their **colour**, and how much **lighter** their tips are.
Wildflowers put flower heads on a share of the blades, in a colour of their own. **New tuft**
grows the same kind differently.

Make two tufts for this meadow: one of meadow grass and one of wildflowers.

## 3. Scatter thousands, as one object

One tuft is tiny; a meadow needs many thousands. Select the grass tuft and choose **Objects >
Scatter on Terrain...**, as for the trees in [tutorial 5](05-landscapes.md), and tick **As one
object**:

* The copies are kept as a single object that shares the tuft's model, so there can be up to
  500,000 of them, and 100,000 tufts still render in seconds.
* The copy moves, scales and takes a material as one object. The wireframe shows a box round it
  and a small cross for each copy (or some of them, when there are very many).
* A saved scene keeps the scatter's settings rather than every copy, so the file stays small.

Do the same for the boulder, with fewer copies and more **Sink into ground**, so they sit half buried.
With **Varied rocks** on (the default), a rock from the Rock Lab comes out as up to 24
different stones of the same kind, so no two neighbours look alike.

Here: 60,000 tufts of meadow grass, 70 boulders sized 0.6 to 2.2 times the original, on slopes
up to 40°. Hide the originals afterwards.

## 4. Paint where the copies go

The altitude and slope settings put copies where the land suits them. To put them exactly
where *you* want, paint. Under **Brush** in the Scatter window, choose **Paint** and drag over
the surface in the document window:

![Painting where the wildflowers grow: the painted band shows green](images/11-paint.webp)

* A ring under the pointer shows the brush, and the painted ground turns green.
* Copies go only where you paint, and more of them where the paint is thicker.
* **Brush size** is a share of the area's width. **Strength** is how much one dab adds, so low
  strengths build up thin patches at the edges.
* **Erase** takes paint away. **Clear** forgets the painting, and copies go everywhere again.
  Esc or **Off** puts the brush down.

Paint before pressing **Scatter** to scatter only there. Here a winding band of wildflowers
crosses the meadow.

To change a scatter kept as one object later, select it with the Scatter window open. The
window shows "Editing" and that scatter's own settings and painting. Each brush stroke places
its copies again at once, and Ctrl+Z takes back one stroke at a time. After changing other
settings, press **Update**.

## 5. Grass that sways

**Sway in the wind** in the Scatter window sets how far the copies bend in the scene's wind.
Grass starts at 0.6; rocks, trees and other models start at 0, which keeps them still. The wind
itself is set in **Animation > Settings**: its strength and the direction it blows toward.

Each tuft leans downwind from where it stands, more in the gusts that sweep across the field.
Open the timeline and press play to watch the meadow move. The same wind makes the clouds
drift.

## Keeping it fast

* A picture packed with blades costs more than a sparse one, mostly in anti-aliasing, because
  every blade has edges. Render small while you work.
* Grass in the far distance is wasted: the eye reads it as texture. Scatter densely only near
  the camera, by painting, and let the ground's material do the rest.
* Copies are placed on the surface only, even under other objects, so the same settings always
  give the same meadow.

## What's next

Give the scene a dramatic sky in [tutorial 12](12-advanced-skies.md).
