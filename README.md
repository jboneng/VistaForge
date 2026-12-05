<img src="assets/icon/vista-forge.png" alt="The Vista Forge icon: a chrome metaball blob over a neon grid, in front of a striped synthwave sun" width="128" align="right">

# Vista Forge

### Ray-traced landscapes, straight out of 1997. Rebuilt in Rust for 2026.

![A synthwave sunset rendered in Vista Forge](docs/screenshots/synthwave.png)

> *Insert disc 1. Wait for the install bar. Watch a chrome sphere float over an impossible
> sea while the hard drive grinds through the night.*

Remember when computers made you **wait** for beauty? When a single 640 × 480 picture of
mountains, mirrored spheres and a glowing sky took all night, and you left the PC on with the
monitor off so your parents wouldn't notice? When the interface itself looked like brushed
aluminium from a science-fiction film, and every button was a little glossy sculpture?

Vista Forge is a love letter to that era of desktop 3D: the silver palettes, the wireframes on
paper, the nano preview, the render ball, the "click once and go make a sandwich" ray tracer.
Except now the sandwich is optional. The renderer uses every core you have, so the scene above
renders in about a second and a half.

It is a brand-new program written from scratch in Rust, in the style of the classic landscape
studios of the 90s (Bryce most of all). It is not affiliated with any of them, and it ships
none of their files or artwork.

---

## The look you remember

![The studio, with the rendered opening scene](docs/screenshots/studio-rendered.png)

* **Silver palettes, glossy blue buttons.** Create, Edit and Sky & Fog across the top, the
  Control palette with its trackball, camera crosses and nano preview on the left, the Display
  strip on the right, Select along the bottom. All drawn in code; every icon is a tiny render
  made by our own engine.
* **Wireframes on paper.** Nine paper backgrounds, depth cue, wireframe shadows, and the
  "infinite" ground grid.
* **The render ball.** Click it and watch the picture sharpen from big blocks to fine pixels,
  then get a second pass of anti-aliasing on the edges, exactly the way it used to feel.
* **Memory dots.** Store views and skies in the little pills and dots, recall them with a click.

## The opening scene: maximum 1986

Vista Forge greets you with the most stereotypical synthwave render we could build: a striped
sun sinking behind neon-wired mountains, a glowing magenta grid running to the horizon, a chrome
sphere, a floating cyan ring and palm-tree silhouettes. Every part of it is a showcase:

| What you see | How it's made |
|---|---|
| The striped sun | a glowing cylinder with six **boolean** slats cut out of it |
| The neon grid floor | a dark, glossy plane with a built-in **glow picture map** |
| Wireframe mountains | terrains with cyan and magenta glow grids |
| Palm trees | a built-in triangle **model** with two material parts |
| The chrome sphere | reflection, metallic highlights and the sky glow |

Prefer the classic look? **File > Sample Scenes > Classic Lake Scene** brings back mountains
across a lake, a mirror ball on a marble pedestal and puffy clouds. The same menu has more:
**Desert Portal** sets the sun inside a gold ring standing in an oasis, **Neon Citadel** raises
a glowing science-fiction citadel from an alien sea under a ringed planet, **Chrome Chess** lines
up chrome and crystal pieces under a spotlight shining through blinds, **Coral Reef** dives
under a rippling sea among corals, fish and sharks, and **Dawn above the Spires** looks out from
grassy hills at alpine spires rising out of a sea of clouds.

![The boolean slats of the sun, in wireframe](docs/screenshots/boolean-sun.png)

### Drop in your own dream car

Import an OBJ model, put it on the grid and hit render. This 1920 × 1080 picture is the opening
scene with an imported Testarossa model: red paint, glass, rubber and chrome rims guessed from
the model's part names, mirrored in the glossy floor with the sunset behind it.

![An imported sports car on the neon grid at sunset, rendered at 1920 x 1080](docs/screenshots/testarossa-sunset.png)

## Lights, camera, animation

The other thing you used to leave running overnight: animations. Vista Forge animates the
camera, the sun and anything in the scene, and renders the result frame by frame.

![The retro camera circles the tiki totem while the scene's camera flies past](docs/screenshots/tiki-cove.gif)

* **A timeline that stays out of the way.** It hides until you open it (or open a scene that
  moves): play, scrub, and rows of keys for the selected objects, the camera and the sun.
* **Auto-key.** Go to a moment, move, turn or size something, and a key is recorded there.
  Between keys things glide along smooth curves, or straight lines at an even speed.
* **Motion paths.** The **Path Lab** draws paths of straight lines and Bézier curves in 3D.
  Put objects or the camera on a path, choose when the ride starts and ends (or how fast it
  goes), and whether the rider turns and tilts with the path. The camera can keep its eye on
  an object as it flies. Riders keep their own keys, so a plane can fly the path and roll on
  the way.
* **Paths you can grab.** Paths are drawn in the wireframe in their own colours, with arrows
  the way riders travel. Drag their points, or move a whole path along x, y or z by its handle.
* **Animate anything.** Every material value, picture map, light and sky colour can be keyed,
  each on its own track: a halo that pulses, a sign that blinks magenta to cyan, a day that
  turns to dusk. A ◆ beside each value keys it.
* **Make Loop** writes the keys for things that bob, sway, drift, pulse, spin or scroll and come
  back exactly where they started, for animations that repeat without a seam.
* **Time does the rest.** Clouds drift with the wind and waves roll on, each at the speed real
  sea waves of its length travel. Procedural textures and smoke or fire volumes churn and flow
  by themselves, looping seamlessly. Picture maps can play animated GIFs, picture sequences
  and videos.
* **Render Animation** writes numbered PNG frames, an animated GIF, and an MP4 video when
  ffmpeg is installed. Stopped renders carry on where they stopped, just in case your parents
  switch the PC off.

![The studio with the timeline open: the camera's orbit path with its move handle, the fly-over path in magenta, keys on the timeline](docs/screenshots/animation-studio.png)

![The Path Lab: top, front and side views of the orbit path, the rider's start, end and speed](docs/screenshots/path-lab.png)

![The cove at sunset, rendered at 1920 x 1080](docs/screenshots/tiki-cove.png)

## Metaballs, melted

No 90s ray tracer was complete without blobs. Vista Forge's metaballs are exact, smooth
surfaces, traced directly (no triangles), so chrome stays chrome all the way into the creases.
Shape a blob part by part in the **Metaball Lab**, or drop single metaballs into the scene and
watch them melt into each other as they come close. Animate them, and they tear apart again.

![Liquid chrome metaballs melting over the neon grid](docs/screenshots/liquid-chrome.png)

![Chrome metaballs riding figure-eight paths through each other](docs/screenshots/metaballs-melt.gif)

![Crystal and coloured glass metaballs melted together on the lake scene's pedestal, the mountains bent inside them](docs/screenshots/glass-metaballs.png)

## The gallery

The renders that took all night in 1997, each one built to show off something the engine can do.

### Crystal Chess: glass, gels and depth of field

![Clear and smoked crystal chess pieces on a glossy board, striped by light through blinds, the nearest pieces out of focus](docs/screenshots/crystal-chess.png)

Clear and smoked crystal pieces face off across a glossy board. Each piece **refracts** the
squares behind it and **reflects** its neighbours. A spotlight shines through a **blinds gel**
and lays warm stripes across the wooden table. **Depth of field** puts the focus on the clear
army and softly blurs the dark pieces in the foreground, like a real lens wide open.

### Sunlit Courtyard: global illumination

![Marble columns and a Roman bust in a courtyard with terracotta, saffron and turquoise walls, lit by bounced light](docs/screenshots/sunlit-courtyard.png)

A sunny courtyard with terracotta, saffron and turquoise walls, rendered with **global
illumination** on Medium. Sunlight bounces off the coloured walls, so the white marble
columns, the ring, the cube and the plinth pick up warm and cool tints from whichever wall they face.
The shadows fill with soft bounced light instead of a flat grey. The columns and the bust are
imported **glTF models**, with their own colour pictures and normal maps.

### Pearl Gallery: global illumination and iridescence

![An iridescent metaball sculpture floats in a white gallery among pearl spheres on Roman altars and plinths](docs/screenshots/pearl-gallery.png)

A slot in the roof lets one beam of sunlight onto a glossy gallery floor. With **global
illumination** on High, that beam lights the whole white room. Pearls on Roman altars and
plinths wear a pale **iridescent** film, shifting from pink to blue to gold towards their
edges. In the middle floats a melted **metaball** sculpture with a thick film, sweeping from
magenta to green as its curves turn away from you, mirrored in the polished floor.

### Neon Speedway: motion blur

![Three pods race round neon lanes under a striped synthwave sun, smeared by motion blur](docs/screenshots/neon-speedway.gif)

Three pods race round neon lanes under the striped sun while a glowing ring spins overhead.
Each frame averages 8 moments with the shutter open for the whole frame, so the pods smear
along their **motion paths**, and their reflections in the glossy grid smear with them.

### Bubble Garden: iridescence

![Soap bubbles drift over a mountain lake past an iridescent metaball beetle shell on a stone pedestal](docs/screenshots/bubble-garden.gif)

Soap bubbles drift over the lake, each one an **iridescent** thin film that swirls with
rainbow colours as it turns. On the pedestal sits a metaball beetle shell, its thicker film
shimmering green and violet like a real scarab. Mountains, water, stone and sky show how the
same effect reads on very different surfaces.

## What it can do

**Rendering**
* A recursive ray tracer: reflections, refraction with real indices, transparent shadows,
  metals, adjustable shadow strength, sky light, haze, height fog, rainbows, halo rings, stars
  and a moon with its real face, lit to any phase.
* **Caustics** (light focused by glass, water and mirrors), **glass dispersion** (rainbows from
  crystal and prisms), **soft shadows** from lights and the sun with a size.
* **Global illumination**: light bouncing between surfaces, colour bleeding and soft shading in
  corners, the 1996 holy grail (off by default; it takes its time, as it should).
* **Motion blur** for anything that moves, in stills and animations, and **iridescent** thin
  films: soap bubbles, oil slicks, beetle shells.
* **Depth of field**, focal lengths and f-numbers, and perspective, fisheye, orthographic and
  360° panorama cameras.
* **Light gels**: spotlights shining through blinds, leaves, stained glass or your own pictures,
  with visible light beams.
* **Volumes** (smoke, clouds, fire), **waves** on water, glow halos and lens flares.
* Progressive block rendering, edge-detecting anti-aliasing and the **Plop render** for a quick
  look at one part of the picture.
* Modern output sizes and aspect ratios (HD, 4K, ultrawide, phone portrait, square and more).

**Building scenes**
* Spheres, cubes, cylinders, cones, pyramids, tori, discs, squares, infinite planes,
  terrains, stones and symmetrical lattices, plus radial, spot, square and parallel lights.
* **Metaballs**, **lathe** and **sweep** objects (vases, chess pieces, springs, horns), a
  **Tree Lab**, **3D text** in any font and **particles** (rain, snow, sparks, fountains).
* **Booleans**: subtract, intersect and union solids (Objects > Boolean).
* **Groups** that act as one object (Ctrl+G), and alignment tools: match position, size and
  rotation, align, distribute, place on surfaces, snap to grid, replicate, randomize and
  mirror (Objects > Arrange > Alignment).
* **OBJ, glTF and STL models** (.obj, .gltf, .glb, .stl) with their materials and pictures, vertex
  colours and several materials per model.
* Terrain editor with styles, brushes and altitude colour gradients; **scatter** copies of
  anything over a terrain (forests, rocks, flowers); a water editor for waves and foam.
* **Animation**: keyframes, auto-key, motion paths and Render Animation (see above).
* Multi-select with Shift+click; Ctrl+click picks an object and everything touching it.
* Undo and redo for every change (Ctrl+Z, Ctrl+Y).

**Materials**
* The Materials Composer: diffuse, ambient, specular, transparency, reflection, refraction,
  metallicity, bump, a new **Glow** channel and **Fresnel** reflections for polished floors and water.
* Procedural textures with up to three noise components and fourteen blend modes.
* **Picture maps** in modern formats (PNG, JPEG, WebP, TIFF, QOI, HDR, OpenEXR and more):
  colour, bump, normal, specular, reflection, transparency (cut-outs), glow and environment
  maps.
* Save your own materials to **My Materials** and reuse them in any scene.

![Picture maps: bump, glow, environment and cut-out](docs/screenshots/picture-maps.png)

![An imported OBJ model with its own pictures](docs/screenshots/retro-tv.png)

![The Materials Composer with a model's parts and picture maps](docs/screenshots/materials-composer.png)

**Bring your old discs**
* Own an old copy of Bryce 3D? Point Vista Forge at its folder (File > Import Bryce 3D
  Folder...) and it builds a private library of your object presets, materials and skies on your
  own computer. Old `.br3` and `.brc` scenes and `.obp` object presets open too. Nothing from
  that program ever ships with Vista Forge.

**Files**
* Scenes are readable JSON (`.vfscene`), models, keys and paths included.
* Save selected objects as `.vfobj` files, materials, textures and pictures inside, to reuse
  in any scene or on another computer.
* Everything you pick (pictures, materials) is copied into Vista Forge's own data folder, so
  scenes keep working when the originals move.

## Getting started

You need [Rust](https://rustup.rs) (stable).

```sh
cargo run --release
```

Then click the big render ball on the left. That's it. You're in 1997 now.

New to Vista Forge? The [tutorials](docs/tutorials/README.md) take you step by step, with
pictures, from the interface and your first render to landscapes, materials, animation and
seamless loops. The [user manual](MANUAL.md) explains every palette, editor and shortcut.

### Handy command-line options

| Option | What it does |
|---|---|
| `--render out.png [WxH]` | render the opening scene without opening a window |
| `--open file.vfscene` | open a scene at start-up |
| `--obj-test model.obj out.png` | import a model into the opening scene and render it |
| `--screenshot out.png` | open, draw for a moment, save a picture of the window and quit |
| `--icon assets/icon` | render the program's icon with its own engine and write the PNG, `.ico` and `.icns` files |

## Under the hood

* Pure Rust: [eframe / egui](https://github.com/emilk/egui) for the interface,
  [rayon](https://github.com/rayon-rs/rayon) for rendering on every core,
  [image](https://github.com/image-rs/image) for pictures, [rfd](https://github.com/PolyMeilex/rfd)
  for file dialogs and [serde](https://serde.rs) for scene files.
* The engine (`src/engine`) has no interface code and can render on its own.
* [MECHANICS.md](MECHANICS.md) is a developer's tour of how the renderer, shading, sky,
  booleans, picture maps and models work.

## License

Vista Forge is free software, released under the
[GNU General Public License v3.0](LICENSE) or, at your option, any later version. You may use,
study, share and change it; if you share a changed version, it must stay under the same license
with its source code available.

## Credits and trademarks

Vista Forge is an independent project. Bryce is a trademark of its respective owner; it is
mentioned only to describe compatibility and the style that inspired this program. All code,
artwork, pictures, models and scenes in this repository were made for Vista Forge, except these
third-party models, rendered in Vista Forge for the screenshots and not included here:

* the sports car in `docs/screenshots/testarossa-sunset.png`. Ferrari and Testarossa are
  trademarks of their respective owner.
* the camera in the animation screenshots: "Canon AT-1 Retro Camera"
  (https://sketchfab.com/3d-models/canon-at-1-retro-camera-9de66868d0f240e985da00c9480bfc82) by
  AleixoAlonso (https://sketchfab.com/AleixoAlonso), licensed under CC-BY-4.0
  (http://creativecommons.org/licenses/by/4.0/). Canon is a trademark of its respective owner.
* the tiki totem in the animation screenshots.
* the Corinthian columns and the bust in `docs/screenshots/sunlit-courtyard.png`, and the
  Roman altars, plinths and pedestal in `docs/screenshots/pearl-gallery.png`: models from
  Sketchfab.

One third-party picture is included and built into the program: the moon's face,
`assets/moon/lroc_color_poles_1k.jpg`, the Lunar Reconnaissance Orbiter colour map from the
CGI Moon Kit (https://svs.gsfc.nasa.gov/4720), credit NASA's Scientific Visualization Studio.
It is in the public domain.

*Now go render something with a chrome sphere in it. You know you want to.*
