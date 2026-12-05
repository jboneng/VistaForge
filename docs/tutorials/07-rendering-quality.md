# 7. Rendering quality

Every quality setting trades time for beauty. This tutorial shows what each one does, side by
side, so you can choose what's worth the wait. You find them in the **Render** menu, grouped
under **Quality**, **Lighting**, **Progressive & Denoise**, **Motion Blur** and **Glow & Flare**,
or all at once in **Render > Render Settings...**. They are saved with the scene. Each pair below is **off** on the left and **on** on the right.

## Picture size

The **Output** button above the document opens **Document Setup**: the size and shape of the
picture, from small previews to 4K and 8K, in 16:9, 16:10, 21:9, cinema, phone and square
shapes. Render time grows with the number of pixels: 4K takes about four times as long as
1080p.

![Document Setup](images/07-docsetup.webp)

## Anti-aliasing and rays per pixel

**Anti-aliasing** smooths jagged edges: after the first pass, Vista Forge sends extra rays where
neighbouring pixels differ. **Rays per pixel** sends several rays through every pixel from the
start, which also smooths textures and reflections. Leave anti-aliasing on; raise rays per pixel
for the final picture.

![Anti-aliasing off and on (enlarged)](images/07-aa.webp)

## Soft shadows

Real lights have a size, so their shadows have soft edges. **Soft shadows** sends several shadow
rays across each light (and the sun); the **Light size** in a light's settings sets how soft.

![Hard and soft shadows](images/07-shadows.webp)

## Global illumination

Without it, shadows are filled with a flat ambient light. **Global illumination** lets light
bounce between surfaces: a red wall tints the floor beside it, corners darken, shadows fill with
light from the sky and the sunlit ground. **Low**, **Medium** or **High**: higher is smoother and
slower (Low several times a plain render, High tens of times).

![Global illumination off and on: the red and green walls bleed onto the white](images/07-gi.webp)

## Caustics

Glass, water and mirrors focus light into bright patterns: the spot under a glass ball, the
dancing light on a pool's floor. **Caustics** traces light from the lamps through them.
Without caustics, glass simply lets straight light through into its shadow; with them, the
light arrives focused.

![Caustics off and on: light focused under the glass ball](images/07-caustics.webp)

## Depth of field

A real lens is sharp at one distance only. In **Camera > Camera Settings**, set a **Focus
distance** (or **Focus on selected object**) and a **Blur**: nearer and farther things soften.
It takes many rays per pixel, so it's several times slower.

![Depth of field off and on: sharp only at the third ball](images/07-dof.webp)

## Motion blur

Things that move smear along their way while the shutter is open. **Motion blur** averages 4, 8
or 16 moments per picture; **Shutter** is how long it stays open (0.5 is the classic film camera,
1 smears the most). It works for stills at the moment the timeline shows, and for animations.

![Motion blur off and on: the rolling ball smears](images/07-blur.webp)

## Working fast

* **Plop render**: click **Plop** above the document and drag a rectangle; only that part
  renders, with all the settings on. Perfect for checking caustics or depth of field before the
  full render.
* Render small while you work (640 × 400), large at the end.
* Turn the slow settings on last: global illumination, caustics, depth of field and motion blur
  multiply each other's time.
