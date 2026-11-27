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
across a lake, a mirror ball on a marble pedestal and puffy clouds. **Desert Portal**, in the
same menu, sets the sun inside a gold ring standing in an oasis, and **Neon Citadel** raises a
glowing science-fiction citadel from an alien sea under a ringed planet.

![The boolean slats of the sun, in wireframe](docs/screenshots/boolean-sun.png)

### Drop in your own dream car

Import an OBJ model, put it on the grid and hit render. This 1920 × 1080 picture is the opening
scene with an imported Testarossa model: red paint, glass, rubber and chrome rims guessed from
the model's part names, mirrored in the glossy floor with the sunset behind it.

![An imported sports car on the neon grid at sunset, rendered at 1920 x 1080](docs/screenshots/testarossa-sunset.png)

## What it can do

**Rendering**
* A recursive ray tracer: reflections, refraction with real indices, transparent shadows,
  metals, adjustable shadow strength, sky light, haze, height fog, rainbows, halo rings and stars.
* Progressive block rendering and edge-detecting anti-aliasing.
* Perspective, orthographic and 360° panorama cameras.
* Modern output sizes and aspect ratios (HD, 4K, ultrawide, phone portrait, square and more).

**Building scenes**
* Spheres, cubes, cylinders, cones, pyramids, tori, discs, squares, infinite planes,
  terrains, stones and symmetrical lattices, plus radial, spot, square and parallel lights.
* **Booleans**: subtract, intersect and union solids (Objects > Boolean, Ctrl+G).
* **OBJ models** with their MTL colours, shininess, transparency, glow and pictures, vertex
  colours and several materials per model.
* Terrain editor with styles, brushes and altitude colour gradients.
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
  own computer. Old `.br3` scenes open too. Nothing from that program ever ships with Vista Forge.

**Files**
* Scenes are readable JSON (`.vfscene`), models included.
* Everything you pick (pictures, materials) is copied into Vista Forge's own data folder, so
  scenes keep working when the originals move.

## Getting started

You need [Rust](https://rustup.rs) (stable).

```sh
cargo run --release
```

Then click the big render ball on the left. That's it. You're in 1997 now.

The [user manual](MANUAL.md) explains every palette, editor and shortcut.

### Handy command-line options

| Option | What it does |
|---|---|
| `--render out.png [WxH]` | render the opening scene without opening a window |
| `--open file.vfscene` | open a scene at start-up |
| `--obj-test model.obj out.png` | import a model into the opening scene and render it |
| `--screenshot out.png` | open, draw for a moment, save a picture of the window and quit |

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
artwork, pictures, models and scenes in this repository were made for Vista Forge, except the
sports car in `docs/screenshots/testarossa-sunset.png`, a third-party model (not included here)
rendered in Vista Forge. Ferrari and Testarossa are trademarks of their respective owner.

*Now go render something with a chrome sphere in it. You know you want to.*
