# 4. Animating looks, loops and moving pictures

Animation isn't only movement. In this tutorial the synthwave opening scene becomes a four-second
loop that repeats without a seam, ready to use as an animated wallpaper: the neon ring pulses,
the floor's lines roll toward the horizon, smoke churns, a screen plays a picture and the
horizon breathes.

![The finished loop](images/04-result.webp)

You'll use keys on material values, the ◆ buttons, the timeline's property rows, **Make Loop**,
evolving smoke and a moving picture map. Start from **File > Sample Scenes > Opening Scene
(Synthwave)**, open the timeline and set its length to **4 s**.

## 1. Key a value with ◆

Every value in the Materials Composer, a light's settings and Edit Sky&Fog can change over
time, each on its own **track**. Select the **neon ring** and open its material (**M**):

![The ◆ buttons in the Materials Composer](images/04-diamonds.webp)

The **◆** beside a value keys it at the current moment:

* **outlined grey**: not animated; click to key it here;
* **outlined gold**: animated, no key at this moment;
* **filled gold**: a key right here; click to remove it.

So to make the glow pulse: at 0 s click ◆ beside **Glow**; go to 1 s, raise the Glow (Auto-key
makes the key for you); go to 2 s and set it back. Colours key the same way and blend through
their red, green and blue, so magenta to cyan passes through violet.

## 2. See the tracks on the timeline

Click **▸ Selected** on the timeline. It opens into a row for **Place** (move, turn, size) and a
row for each animated value of the selection:

![The Selected row opened into one row per animated value](images/04-rows.webp)

Each row's keys can be moved, deleted or made straight-line on their own.

## 3. Make Loop

Keying a seamless loop by hand is fiddly: the end must match the start exactly, and smooth keys
slow to a stop at the first and last key, which shows as a hitch every time the loop restarts.
**Animation > Make Loop...** (or **Loop...** on the timeline) does it for you:

![Make Loop](images/04-loop.webp)

Pick what to loop and how:

| Loop | Motions |
|---|---|
| **Place** | *Drift* in a slow figure of eight, or *Sway* back and forth along x, y or z |
| **Turn** | *Sway* round an axis, or *on and on* by whole turns |
| **Size** | *Pulse* bigger and smaller |
| **Any value** | *Pulse* or *Sway*; *Blend* a colour to another and back; scroll a picture's **Shift** or spin its **Turn** by whole steps |

Then set how far, how many **Cycles** fit in the animation, where in the cycle it **Starts**,
and **Stagger** for several objects so they don't move in step. Make Loop writes many close,
straight-line keys, so nothing ever pauses.

For this scene:

* the **neon ring**: Glow, *Pulse*, 60 %, 2 cycles;
* the **neon grid** floor: Picture shift, *On and on*, **-1** repeat along **up**: its lines
  roll one square toward the horizon and land exactly where they began;
* the **chrome sphere**: Place, *Sway* along y, 0.6 units.

## 4. Smoke that churns by itself

Add a **Sphere**, stretch it tall, and in its material switch on **Volume** and pick **Smoke**.
Then open **Evolve** in the Volume section:

![The Evolve panel, here on a marble texture; a volume's Evolve is the same](images/04-evolve.webp)

* **Churn**: how fast the pattern turns into something else, about this many new patterns a
  second. Each part changes at its own moment, so it rolls instead of fading;
* **Loop**: fits the churn into whole cycles over the animation, so the end leads seamlessly
  into the start;
* **Flow**: drifts the pattern (rising smoke: up in y). A drift never comes back, so Flow is
  only there with Loop off.

Procedural textures have the same **Evolve** panel: lava, plasma, rippling marble.

## 5. A picture that plays

A picture map can play an animated GIF, a numbered picture sequence or a video. Add a thin
**Cube** as a screen, open its material, and under **Picture maps** load a GIF as both the
**Colour map** and the **Glow map**. A GIF plays straight away:

![A picture map playing an animated GIF](images/04-clip.webp)

Under the picture you set its speed (**fps**), the moment it starts (**from**), and what happens
after the last frame: **Loop**, **Hold the last frame** or **Back and forth**. A **video** (MP4,
MOV, WebM...) is turned into pictures by ffmpeg, if installed; a numbered sequence plays with
**▶ Play the picture sequence**.

## 6. The sky over time

Edit Sky&Fog has a ◆ beside each sky value too: the dome, horizon and sun colours, cloud cover,
haze, fog and the ambient light. The timeline's **Sky** row opens into a row per animated sky
value:

![Edit Sky&Fog with keyed sky colours, and the Sky rows](images/04-sky.webp)

Here the **Horizon** is looped with Make Loop's *Blend*, so it breathes between pink and violet.
A day can turn to dusk the same way: key the sun lower and the dome darker.

## 7. Render the loop

Render it with **Render Animation...** as in [tutorial 3](03-basic-animation.md). Vista Forge
renders the frames from 0 up to one frame before the end, so the frame that would repeat the
first is left out: played on repeat, the video loops without a seam.

## What's next

Build a whole landscape in [tutorial 5](05-landscapes.md).
