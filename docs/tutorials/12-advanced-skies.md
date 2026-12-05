# 12. Advanced skies and wallpapers

The sky sets the mood of a picture. This tutorial covers two newer sky features, styled suns
and a sea of clouds, then how to turn a render into a desktop or phone wallpaper.

![Peaks rising out of a sea of clouds at dawn](images/12-cloudsea.webp)

## 1. Sun styles

Open **Sky&Fog > Edit Sky&Fog...**. Under **Show sun disc**, **Sun style** sets how the disc is
drawn:

![Edit Sky&Fog with a gradient sun](images/12-sun.webp)

* **Bright**: the classic sun. Its light is added to the sky, so it glows white at its heart
  whatever its colour.
* **Solid colour**: the disc in the **Sun disc** colour exactly, untouched by haze. Use it for a
  big orange sunset sun.
* **Gradient**: the Sun disc colour at its top, fading to the **Sun disc bottom colour** at its
  bottom. Use it for the retro yellow-to-pink sun.

![The classic Bright sun (left) and a big Gradient sun (right)](images/12-suns.webp)

Solid and Gradient discs have a **Disc edge softness** setting, and clouds still pass in front
of them. **Disc size** goes up to 15 for really big suns. For the picture on the right:
**Disc size** 12, a yellow top, a pink bottom, a low sun (7°) straight ahead, and little haze,
so the mountains stand out against the disc.

Scenes from before version 0.10 keep the Bright sun.

> **A sun or moon as an object.** For a giant moon placed far off as a sphere, or a glowing
> sign on the horizon, tick **No haze or fog** in its material. The surface then keeps its own
> colour however far away it is, instead of fading into the haze.

## 2. A sea of clouds

**Sea of clouds** (in Edit Sky&Fog, under Clouds) fills the valleys with a layer of thick cloud
with a billowing top. Put the camera above it: the peaks rise out of the clouds and the land
below them disappears.

![The sea of clouds settings](images/12-cloudsea-settings.webp)

* **Top height**: where the layer starts, in metres. Set it a little under the height of the
  peaks you want to show.
* **Depth**: how far down it reaches.
* **Billow size** and **Billow height**: the size and height of the puffs. Make them bigger for
  big landscapes. Here, on a massif 140 m high, the top is at 70 m with billows 60 m across
  and 12 m high.
* **Softness**: how far you see into the cloud. Low gives a crisp, solid top; high gives wispy
  edges.
* **Sunlit tops** and **Shade** colour the cloud. The sun lights the sides of the billows that
  face it, and its colour tints them at dawn and dusk.

The **Above the clouds** sky preset starts you off: a dawn sky with a sea of clouds lying on
the ground. Raise its Top height to sink hills and low objects into it.

## 3. Wallpapers

The **Output** button above the document opens **Document Setup**, which has sizes for
wallpapers:

* **Desktop**: 1080p, 1440p, 4K and 8K, ultrawide (21:9), and super ultrawide or two screens
  side by side (32:9: 3840 × 1080, 5120 × 1440, 7680 × 2160).
* **Phone**: 1080 × 2400, 1179 × 2556, 1290 × 2796 and 1440 × 3200.

The camera's field of view is measured across the picture. A very wide picture therefore keeps
the view from side to side and shows less above and below, and a tall phone picture shows much
more above and below. Raise the field of view for 32:9 pictures, or lower it for phones, to
keep your framing.

Two more ways to save the render:

* **Beside scene**, above the document next to **Save image...**: saves the picture next to the
  scene file, named with the scene and the size, for example `Valley-3840x2160.png` beside
  `Valley.vfscene`. Save the scene first. It is also **File > Save Image Beside Scene**.
* **File > Save Image and Set as Wallpaper**: saves it beside the scene (or in Pictures/Vista
  Forge when the scene is not saved yet) and makes it your desktop wallpaper, on Windows, macOS
  and the common Linux desktops.
 Pressed while a render is still running, they save as soon as it
finishes, so you can start a big render and walk away.

## What's next

Make the render itself better: [tutorial 13](13-advanced-rendering.md) covers path tracing,
denoising and progressive rendering.
