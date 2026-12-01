# 6. Materials in depth

A material decides how a surface looks: its colour, how it shines, reflects, lets light through
and glows. This tutorial goes through the Materials Composer, then the materials that make
renders sing: metals, glass, crystal, soap films, textures, picture maps and soft masses such
as smoke and fire.

![Chrome, gold, clear glass, crystal, soap bubble, oil slick, marble and wood, with smoke and fire behind](images/06-materials.webp)

## 1. The Materials Composer

Select an object and click **M** beside it (or **Objects > Edit Materials...**):

![The Materials Composer](images/06-composer.webp)

* **left**: a preview ball, and ready-made materials: **Built-in**, your own (**Mine**) and,
  once you have imported them, your Bryce materials. Click one to use it;
* **right**: every value, with a **◆** to animate it (see [tutorial 4](04-animating-looks.md)).

| Value | What it does |
|---|---|
| Diffuse / Ambient colour | the colour in light, and in shade |
| Specular colour, Specularity, Specular halo | the shine: its colour, strength and size (small halo = glossy) |
| Metallicity | a metal tints its reflections with its own colour (gold, copper) |
| Transparency, Transparent colour | how much light passes through, and its tint |
| Reflection | how much it mirrors; with **Fresnel**, more at grazing angles |
| Refraction | how much light bends through it: 1.33 water, 1.5 glass, 2.4 diamond |
| Dispersion | crystal splits white light into rainbows |
| Iridescence, Film | a thin film: soap bubbles, oil, beetle shells. Film sets the colours |
| Bump height | how strongly a texture or bump map embosses the surface |
| Glow, Glow colour | the surface shines by itself (neon, lava, screens) |

The **A** column ties a value to the texture (below): with it ticked, the texture drives that
value across the surface.

## 2. Glass, crystal and films

For clear things, raise **Transparency**, set **Refraction** (1.5 for glass) and a little
**Reflection** with **Fresnel** on. Add **Dispersion** to make crystal throw rainbows. The
**Crystal**, **Clear glass**, **Diamond** and **Water** presets are good starting points.

![Crystal: transparent, refracting and dispersive](images/06-glass.webp)

**Soap bubble** and **Oil slick** use **Iridescence**: the colours shift as the surface turns
away from you. Thin films give pale golds and blues, thicker ones repeating rainbows.

## 3. Procedural textures

Under the values, **Texture** adds a pattern made from noise: granite, marble, wood rings, sand
dunes, rock strata, water ripples, a psychedelic swirl and more. Choose its **Mapping** (how it
wraps), **Blend** (how its parts combine) and **Scale**. **Deep edit** opens each part: the noise
type, its octaves and mode, and its colours. A texture can **Evolve** over time (see tutorial 4).

## 4. Picture maps

**Picture maps** let a picture drive a channel: colour, bump, normal, specular, reflection,
transparency, glow, or the environment the surface reflects.

![Picture maps: bump, glow, environment and a cut-out](../screenshots/picture-maps.png)

Click **Load picture...** or pick a **Built-in** one, then set the **Projection** (how it wraps),
**Repeat**, **Shift** and **Turn**. A transparent PNG as a colour map cuts holes (leaves,
fences). Animated GIFs, picture sequences and videos play (see tutorial 4).

## 5. Volumes: smoke, clouds and fire

Switch on **Volume** and the object becomes a soft mass that light passes into: pick **Smoke**,
**Cloud puff**, **Steam**, **Mist**, **Dust** or **Fire**, then set its density, edge, wisps and
size. Fire glows by itself, white-hot at the core through orange to red.

![The Fire material: a soft, glowing mass (its Volume settings are further down the Composer)](images/06-volume.webp)

Volumes take their colour from the Diffuse colour and render more slowly than surfaces. Fire
doesn't light its surroundings: put a light inside it for that.

## 6. Keep your materials

Type a **Name** and click **Save** in the Composer to keep a material in **Mine** (My Materials), ready for any scene. Bryce
materials join the list once you import your Bryce library ([tutorial 8](08-bryce.md)).

## What's next

Make the most of your materials with [tutorial 7](07-rendering-quality.md): reflections, soft
shadows, bounced light and caustics.
