# 13. Advanced rendering options

[Tutorial 7](07-rendering-quality.md) covered the classic quality settings. Vista Forge also
has a second way to light a scene, **path tracing**, plus tools that let you see a picture
early and clean the grain out of it: **progressive rendering**, **adaptive sampling** and
**denoising**. They are in the **Render** menu (**Lighting** and **Progressive & Denoise**) and all together
in **Render > Render Settings...**: off by default, and saved with the scene.

![The Render Settings window](images/13-options.webp)

## 1. See it early: progressive rendering

Tick **Progressive**. The picture now renders in passes: the whole of it appears after the
first pass, rough and grainy, and each pass refines it. The status line shows "Pass 3 of 9".
When it looks good enough, click the ■ button that appears next to **Cancel** above the
document while the render runs (**Stop when good enough**, also in the Render menu), and the
picture stays as it is.

The number of passes, shown next to the check box, is the rays per pixel times the share of
global illumination. It takes about as long in all as a normal render, but you see the result
early. With 1 ray per pixel and no global illumination there is only one pass, so it is most
useful with global illumination or several rays per pixel.

**Adaptive sampling** (with Progressive, or with path tracing) stops sending passes to pixels
whose colour has stopped changing after four passes. The time then goes to edges, soft
shadows and shadowed corners, where the picture is still grainy. It is often a third faster or
more, and very slightly less exact.

## 2. Path tracing

Under **Global illumination**, choose **Path traced** instead of **Classic**. Each sample
follows one path of light from the camera, bouncing as each material decides: diffuse, glossy,
mirror or glass.

![Classic global illumination with soft shadows (left) and path traced (right)](images/13-path.webp)

* Light bounces any number of times, not just two, so deep shadows and corners fill in
  naturally.
* Glossy surfaces reflect the things around them, and glass and mirrors carry bounced light.
* Soft shadows (from the sun's disc and the lights' sizes), depth of field and smooth edges all
  come from the same samples. **Anti-aliasing**, **Soft shadows** and **Rays per pixel** are
  therefore greyed out.
* **Caustics** still work: the bright spot under a glass ball, light rippling on a pool floor.
  A path from the camera can't find that focused light by itself, so it comes from the same
  light map as in a classic render (tutorial 7). Caustics make a path-traced render slower,
  roughly twice as long in a scene full of glass.
* It always renders progressively, one pass per sample, so **Stop when good enough** (the ■
  button) works here too.

Its settings:

| Setting | What it does |
|---|---|
| **Samples per pixel** (64) | Twice the samples take twice as long and leave a bit less than half the grain |
| **Max bounces** (8) | The most surfaces a path meets. Rooms lit through a window and glass need more |
| **Ambient** (0) | The classic flat ambient light. 0 is the true picture; a little keeps a scene's classic look in deep shadow |
| **Time limit (min)** | Stop after this many minutes, keeping the passes done so far (0 = when all the samples are in) |

Lights, the sun and materials work in the same units as the classic renderer, so a scene keeps
its look. Closed rooms come out brighter, though, because their light keeps bouncing between
the walls where the classic method stops after two. Turn the lights down or lower **Max
bounces**. Smoke, clouds and fire are still lit the classic way.

## 3. Denoise

Path tracing at a few samples is grainy. **Denoise** cleans the grain out of the finished
picture, so 16 or 32 samples per pixel come out smooth in a fraction of the time of hundreds:

![Path traced at 16 samples: as rendered (left) and denoised (right)](images/13-denoise.webp)

The denoiser smooths the light falling on each surface, guided by what the camera sees at each
pixel: the surface's colour, which way it faces and how far away it is. Edges and textures
therefore stay sharp. Only differences in brightness about as big as the grain itself are
blended, so shadow edges stay. Mirrors, glass, smoke and clouds are left as they are, because
what shows in them is sharp detail from elsewhere. Denoise works with classic global
illumination too, and with none.

* **Strength** (0.5): higher takes out more grain, but can soften real detail in the light,
  such as soft shadow edges and bumps.
* **Keep the noisy picture too**: **Save image** also saves the picture as it was before
  denoising, with "-noisy" added to its name, so you can compare.

## 4. Animations

All of this works for animations too:

* With path tracing, every frame takes all its samples (the time limit is left out). Each pixel
  uses the same random numbers in every frame, so the grain stays put where nothing moves
  instead of crawling from frame to frame.
* With motion blur, the moments share the samples out between them: 8 moments of a 64-sample
  frame take 8 samples each. A blurred frame therefore takes about as long as a sharp one.
* **Denoise** runs on each finished frame, once, after the moments of a blurred frame are put
  together.

## Recipes

| You want | Settings |
|---|---|
| A quick look while you work | Global illumination Off, Progressive on, small picture |
| A final still with soft, natural light | Path traced, 64 to 256 samples, Adaptive sampling, Denoise 0.5 |
| A big wallpaper overnight | Path traced, 256 samples or more, Time limit as a safety net, Denoise, **File > Save Image and Set as Wallpaper** chosen during the render |
| A smooth animation | Path traced, 32 to 64 samples, Denoise; check one frame with **Plop** first |

## What's next

You've reached the end of the tutorials. The [user manual](../../MANUAL.md) describes every
button in full.
