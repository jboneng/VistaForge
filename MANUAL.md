# Vista Forge user manual

Welcome! This manual walks you through everything Vista Forge can do, from your first render
to booleans, picture maps and imported models. You never need to type code. For guided,
step-by-step walkthroughs with pictures, see the [tutorials](docs/tutorials/README.md).

* [1. A quick first render](#1-a-quick-first-render)
* [2. The studio at a glance](#2-the-studio-at-a-glance)
* [3. Looking around: camera and views](#3-looking-around-camera-and-views)
* [4. Adding objects](#4-adding-objects)
* [5. Selecting, moving, stretching, deleting](#5-selecting-moving-stretching-deleting)
* [6. Booleans: cutting and combining shapes](#6-booleans-cutting-and-combining-shapes)
* [7. Materials](#7-materials)
* [8. Picture maps](#8-picture-maps)
* [9. Importing 3D models (OBJ, glTF and STL)](#9-importing-3d-models-obj-gltf-and-stl)
* [10. Terrains and water](#10-terrains-and-water)
* [11. Sky & Fog](#11-sky--fog)
* [12. Rendering and saving pictures](#12-rendering-and-saving-pictures)
* [13. Animation](#13-animation)
* [14. Scene files](#14-scene-files)
* [15. Your Bryce 3D library](#15-your-bryce-3d-library)
* [16. Keyboard shortcuts](#16-keyboard-shortcuts)
* [17. Where Vista Forge keeps things](#17-where-vista-forge-keeps-things)
* [18. Troubleshooting](#18-troubleshooting)

---

## 1. A quick first render

1. Start Vista Forge. The opening scene, a synthwave sunset, appears as a wireframe on paper.
2. Click the **render ball** (the big silver ball at the bottom of the left palette).
3. Watch the picture build up in blocks and sharpen. That's it: you've made your first render.
4. Click **Save image...** above the picture to keep it as a PNG.

Hover over any button: the hint line in the left palette and a tooltip tell you what it does.

## 2. The studio at a glance

![The studio](docs/screenshots/studio-rendered.png)

| Area | What it holds |
|---|---|
| **Menu bar** (top) | File, Edit, Objects, Sky&Fog, Render, Help |
| **Palette band** (below the menus) | three palettes: **Create**, **Edit** and **Sky & Fog**. Click a title to switch |
| **Control palette** (left) | nano preview, view memories, view picker, camera controls, render ball, hint line |
| **Document window** (middle) | your scene, as a wireframe, a render, or both |
| **Display strip** (right) | interface size, background paper, depth cue, wireframe shadows, underground lines, wireframe detail, zoom, pan, display mode |
| **Select strip** (bottom) | pick objects by type; arrows step to the previous / next object |

Above the document window is its toolbar:

* the **View** switch, three small spheres: a wire one (Wireframe), a solid one (Rendered)
  and a solid one with its wires on top (Wireframe + Render);
* **Plop** beside them (crop marks round a small square), and **Clear plop** while a plop
  render is shown;
* the **Output** size;
* **Render** (**Cancel** while a render runs). During a progressive or path-traced render a ■
  button appears beside it: **Stop when good enough**;
* **Save image...** and **Beside scene**.

Opening and saving scenes, the Preset Library and Set as Wallpaper are in the **File** menu.
In a narrow window the toolbar wraps onto a second line. The small ▴ at
its start (or **Ctrl+T**) folds it away to give the picture more room, leaving only a
**Toolbar** button to bring it back; Vista Forge remembers the choice.

## 3. Looking around: camera and views

* **Camera trackball** (the big blue ball with arrows): drag to turn the camera around.
* **Camera crosses**: the XZ cross slides the camera across the ground, the XY cross moves it
  sideways and up / down, the YZ cross moves it forward / back and up / down.
* **Banking** and **Field of view** (the small balls on either side of the render ball): drag
  to tilt the horizon or zoom the lens.
* **Select Views** (the little scene picture with the arrow): look through the Camera, the
  Director's view, or from the Top, Bottom, Left, Right, Front or Back.
* **View memory pills** (beside the nano preview): click an empty pill to store the current
  view, click a filled one to go back to it, right-click to clear it.
* **Zoom In / Zoom Out / Pan** on the Display strip enlarge or slide the picture without moving
  the camera.

### Camera Settings

**Camera > Camera Settings...** opens a window for the camera that renders the picture (it
switches the document to Camera View). Everything in it takes exact numbers: click a field
to type, or drag it.

| Part | What it sets |
|---|---|
| Position and angles | where the camera stands; tilt (positive looks down), heading and bank. **Aim at selected object** turns the camera to the selection, **Level horizon** sets the bank to 0 |
| Lens | **Perspective** (a normal lens), **Fisheye**, **360 Panorama** or **Orthographic** (no perspective). The Camera menu switches lens directly too |
| Focal length / Field of view | for the normal lens, kept in step: the focal length is that of a full-frame (35 mm) camera. The buttons pick common lenses from 14 mm (very wide) to 400 mm (long telephoto) |
| Fisheye field of view | the angle across the picture's width: 180° sees half the world, 360° all around |
| Depth of field | only the **Focus distance** is sharp; nearer and farther things blur. **Blur** sets how wide the lens opens (in scene units); **Subtle / Medium / Strong** pick an opening that suits the focus distance, and **Focus on selected object** focuses on the selection. The same opening is shown as a real lens's f-number, taking one unit as one metre |
| 2D projection | pans or stretches the finished picture without moving the camera |

The green tick keeps the changes, the red cross puts the camera back as it was.

Depth of field takes about 16 rays per pixel (whatever **Rays per pixel** is set to, up to
16), so renders with it are several times slower.

The camera works the same in wireframe and rendered views; a rendered view refreshes as you
move.

## 4. Adding objects

Click any icon in the **Create** palette. New objects appear in front of the camera, sitting on
the ground.

* **Planes**: water, cloud and ground planes stretch to the horizon.
* **Terrains, stones, symmetrical lattices**: generated landscapes and rocks.
* **Solids**: sphere, ellipsoid, torus, tuboid, cylinder, cube, brickoid, pyramid, cone, and
  squashed / stretched versions of them.
* **Flat shapes**: horizontal and vertical discs and squares.
* **Lights**: radial (a bulb), spotlight, square spotlight and parallel light. In Light
  Attributes a light can also be made a **Pyramid**: a square spotlight whose beam spreads
  from the lamp, where the square spotlight's stays the same width.

**Placing lights.** A new light appears above the spot the camera looks at, and spotlights
and parallel lights start out shining on that spot. In the document, a light is drawn as a
small sun with a dashed line down to the surface below it, which shows how high it hangs.
Click the sun to select the light and drag it to move it (hold **Shift** to move it up and
down). To aim a spotlight, square spotlight or parallel light, click the **T** button beside
it, then click where it should shine; **Esc** cancels. The **A** button opens its colour,
strength, reach, falloff and shadow settings.

**Volume beams.** In a light's settings (the **A** button), **Volume beam** makes the air in
the light glow, the classic 90s volume light: a spotlight shows its cone, a radial light a
glowing ball of light, and objects in the beam cut dark shafts of shadow through it. Beams
show best against a dark sky. They add render time, more so with several beam lights.
Bryce 3D lights set to show their volume come in with a beam.

**Light size.** Also in a light's settings: how big the light is. It only matters with soft
shadows on (Render options): bigger lights cast softer shadow edges.

**Gels.** A spotlight, square spotlight or parallel light can shine through a picture, the way
stage lights do: in its settings, under **Gel**, pick **Venetian blinds**, **Window panes**,
**Leaves (dappled)**, **Stained glass**, **Water ripples** or **Stars**, or **Picture...** for
any picture of your own. The picture's colours tint the light and its dark parts block it, on
whatever the light falls on and in its volume beam, so a beam through stained glass shows
coloured shafts. **Gel size** repeats the picture across the light (smaller = more repeats) and
**Gel turn** turns it. Radial lights shine every way and take no gel.

To bring in your own 3D model, see [section 9](#9-importing-3d-models-obj-gltf-and-stl).

### Particles: rain, snow, sparks and more

**Objects > Add > Particles** adds a particle emitter in front of the camera: **Rain**, **Snow**,
**Sparks**, **Embers**, **Dust motes**, **Bubbles** or **Fountain**. The particles are frozen
at one moment, the way 90s programs did it: fast ones are drawn as streaks along their motion,
slow ones as round drops.

There are two kinds of emitter:

* **Fill the object** (rain, snow, dust, bubbles): the particles spread through the emitter,
  a box, ball or cylinder you move and stretch like any object. In the wireframe you see the
  box; in the render, the particles.
* **Fountain** (sparks, embers, fountains): particles leave the emitter's centre and arc
  under gravity. Negative gravity makes them float up, like embers.

The **Particle Editor** (click **Edit**, the **P** button beside an emitter, or Objects > Edit
Particles...) sets the count, size, direction (heading and pitch), spread, streak length,
launch speed, gravity and flight time, colour variation and **Fire colours** (hot white-yellow
cooling to red, for sparks and embers), with a preview. The particles take their look from
the emitter's material: colour and glow are in the editor, everything else in the Materials
Composer. A hundred thousand particles still render quickly.

### Trees: the Tree Lab

**Objects > Add > Tree...** grows a tree in front of the camera and opens the **Tree Lab**. Pick
a kind (broadleaf oak, conifer pine, birch, weeping willow, bush, dead tree or palm), then shape
it: how many levels of branches, branches per branch, their angle and length, whether they bend
up or droop, how crooked they grow, trunk thickness, the amount and size of the leaves, and the
bark and leaf colours. **New shape** grows the same kind of tree differently. The preview shows
the tree on its own.

Bark and leaves are two material parts (each leaf gets a slightly different shade). Scale the
tree to size it; to change it later, select it and click **Edit** or use Objects > Edit
Tree... Trees and [scatter](#scatter-on-terrain) go well together: grow one tree, then scatter
it over a terrain.

### Rocks: the Rock Lab

**Objects > Add > Rock...** puts a rock on the ground in front of the camera and opens the
**Rock Lab**. Pick a kind: a rounded **boulder**, a wide thin **slab**, a smooth **pebble**, or
sharp broken **scree**. Then shape it:

* **Roughness**: how bumpy and ridged the surface is.
* **Flat base**: how much of the underside is cut flat, so it sits on the ground.
* **Sharp edges**: flat broken faces with crisp edges; at 0 the rock stays rounded.

**New stone** makes another stone of the same kind. **Material** offers three made for rocks:
**Granite** (speckled grey), **Sandstone** (warm, with fine layers) and **Mossy** (grey stone
with moss on its upper faces). They are also among the Materials Composer's built-in
materials, as "Granite rock", "Sandstone rock" and "Mossy rock".

Scale the rock to size it; to change it later, select it and click **Edit** or use Objects >
Edit Rock... To cover a hillside with stones, [scatter](#scatter-on-terrain) a rock with
**Varied rocks** on: each copy is then a different stone of the same kind.

### Grass: the Grass Lab

**Objects > Add > Grass...** puts a tuft of grass in front of the camera and opens the **Grass
Lab**. Pick a kind (**meadow grass**, **short grass**, **dry grass** or **wildflowers**), then
shape the blades: how many, how far they **lean out**, how much they **bend** over, their
**width**, how **uneven** their heights are, their **colour** and how much **lighter** their
tips are. Wildflowers put flower heads on a **share of the blades**, in a colour of their own.
**New tuft** grows the same kind differently. Blades and flowers are two material parts.

One tuft is small; a meadow is many thousands. [Scatter](#scatter-on-terrain) the tuft with
**As one object** on: 100,000 tufts or more then take little memory and render in seconds. A
picture packed with blades costs more than a sparse one, mostly in anti-aliasing, as every
blade has edges.

### My Objects

**Objects > Add > My Objects...** keeps the things you make for use in other scenes. Select one or
more objects, type a name and click **Save**: they are stored with their materials and
pictures, and a thumbnail. Click a saved object to add it in front of the camera; right-click
it to rename or delete it. Saved objects live in the Objects folder of Vista Forge's data
folder (see [section 17](#17-where-vista-forge-keeps-things)).

### Object files (.vfobj)

To keep objects anywhere, or give them to someone else, select one or more and choose
**File > Save Selected Objects (.vfobj)...**. Any kind of object can be saved: primitives,
terrains, metaballs, lathe and sweep objects, 3D text, trees, lights and imported OBJ, glTF and STL
models, with their materials, procedural textures and boolean groups. The file is
self-contained: the pictures the materials and light gels use, and the font of 3D text, are
stored inside it, so it works on another computer even without the original files.

**File > Add Objects from File (.vfobj)...**, or dropping a `.vfobj` file on the window, adds
the objects standing on the ground in front of the camera, side by side as they were saved, and
selects them. Their pictures and fonts are copied into Vista Forge's own Pictures and Fonts
folders. My Objects uses the same files, so a saved object can be copied out of the Objects
folder and added anywhere.

An object file is JSON: a header (`"format": "vista-forge-object"`, a version and a name), the
objects as a scene file stores them, and the files they use (each with its original path and
its bytes in base64).

### 3D text

**Objects > Add > 3D Text...** stands solid letters on the ground in front of the camera and
opens the **3D Text** window. Type the text (Enter starts a new line), pick a font, and set
the depth and letter spacing; the letters update as you type. The fonts are two built-in ones
plus the bold display fonts your computer has (Arial Black, Impact and others), and **File...**
takes any TrueType or OpenType font file.

New text has chrome letter faces and gold sides. The faces and sides are two material parts,
so each can have its own material in the Materials Composer. Move, rotate and scale the text
like any object; to change the words later, select it and click **Edit** or use
Objects > Edit Text...

### Metaballs

**Objects > Add > Metaball** places a single soft ball. Place a few and move them close
together: where they come near each other they melt into one smooth shape, and where they
meet their colours blend. Move one away and it pulls free again. Each ball keeps its own
material, so a red, a yellow and a blue ball melt through orange and green.

**Objects > Add > Metaballs...** makes one object of several soft parts, the classic 90s chrome
blob, and opens the **Metaball Lab**:

* the **Front**, **Side** and **Top** views show every part as a shaded outline of how far it
  reaches. Click inside a part to choose it (it turns red) and drag it to move it; the views
  hold still while you drag. Dents are blue. **Position** sets its place exactly;
* **Start from** a preset: **Classic blob**, **Molecule**, **Peanut**, **Drip**, **Snowman**,
  **Brain coral**;
* **Size** grows or shrinks the chosen part; **Width**, **Height** and **Depth** stretch it
  (stretched parts make bodies, fins and drips); **Turn** tips, spins and leans it;
* **Strength**: how strongly the part pulls the surface out. Tick **Dent** and it pushes the
  other parts in instead;
* **Blend**: lower melts the parts together into one smooth shape, higher keeps them as
  separate balls;
* **Melts into nearby metaballs in the scene**: the object melts into other metaballs with this
  on, like the single balls (which have it on already);
* **Add part** adds a part beside the chosen one; **Remove part** takes it away.
* **drag the preview** to turn the object round and see it from higher or lower;
  double-click it to go back to the starting view (the Lathe and Sweep Labs' previews turn the
  same way).

The surface is exact, not made of triangles, so chrome and glass blobs stay perfectly smooth.
New metaballs are chrome; the Materials Composer sets any look. To change one later, select it
and click **Edit** or use Objects > Edit Metaballs...

### Lathe and sweep objects

**Objects > Add > Lathe...** spins a profile round an upright axis: vases, goblets, bowls,
columns, bottles and chess pieces. The **Lathe Lab** has a large editor with the axis in blue
and the profile to its right (the other half drawn faintly, so you see the whole silhouette):

* **click** empty space to add a point (it joins the nearest stretch of the line); **drag** a
  point to move it; **right-click** a point, or **Remove point**, to take it away;
* click a point to choose it (it turns red), then type its exact place, or tick
  **Sharp corner** for a crisp edge there (drawn as a square) instead of a smooth curve;
* **Snap to grid** keeps points on the grid; **Fit view** zooms to show the whole profile;
* **Start from Empty** to draw your own from nothing, or from a preset: Vase, Goblet, Bowl,
  Column, Bottle, Pawn, Rook, Bishop, Queen, King.

**Smooth curve** rounds the profile off through its points; **Smoothness round** sets how
smooth it is around the axis; **Spun round** less than 360° leaves a slice open.

**Objects > Add > Sweep...** sweeps a flat outline along a path. In the **Sweep Lab** edit the
outline the same way, or start from Circle, Square, Star, Gear, Heart, Cross or Knight (a chess
knight's head). The path is **Straight** (an extrusion), **Arc / ring**, **Spring** or **Wave**,
with its own sizes. **Twist** turns the outline along the way, **Size at the end** tapers it
(horns, tusks, tentacles), and **Close the ends** caps it.

Both are models with smooth shading, so picture maps and textures wrap them; to change one
later, select it and click **Edit** or use Objects > Edit Lathe... (or Edit Sweep...)

## 5. Selecting, moving, stretching, deleting

| To | Do this |
|---|---|
| Select an object | click it in the document window, or use the Select strip |
| Add or remove an object from the selection | **Shift+click** it |
| Select an object and everything touching it | **Ctrl+click** it (ground, water and sky are left out) |
| Move | drag the selected object |
| Stretch or squash | drag one of its **red handles** |
| Rotate | press **R** (or click the **R** button beside the selected object) to show the **rotation rings**: red turns around x, green around y, blue around z. Drag a ring to turn the selection; hold **Shift** for 15° steps. Everything selected, objects and groups alike, turns together around the middle of the selection. A ring seen edge on turns with a left / right drag. **R** or **Esc** hides the rings. You can still drag the **R** button left / right to spin (Shift tilts, Ctrl rolls), **Alt+drag** the object itself, use the Edit palette's Rotate X / Y / Z tools, or type exact angles in Object Attributes |
| Resize, rotate, reposition along one axis | use the **Edit** palette tools (drag on them) |
| Put it on the ground | Objects > Arrange > Land Object (or Snap To Ground in the Edit palette, or the **↓** button beside the object): drops it straight down onto whatever is below, whether ground, terrain, water or another object, and lifts it out if it sinks into something. Several selected objects land lowest first, so a stack lands on itself |
| Put it where another object stands | Objects > Arrange > Alignment > **Match Position**, then click the other object: the selection moves so the centre of its bottom (the middle of the underside of its bounding box) sits on the centre of that object's bottom. Several selected objects move together, keeping their layout. **Esc** cancels |
| Make it the same size as another object | Objects > Arrange > Alignment > **Match Size...**, then click the other object. In the window, tick **Width (x)**, **Height (y)** and / or **Depth (z)**: the selection is resized so those sides of its bounding box match the other object's, and the sides you leave unticked grow or shrink in proportion (by the average of the ticked changes). The window shows the result as you tick; **OK** keeps it, **Cancel** puts things back. The centre of the bottom stays where it was |
| Turn it like another object | Objects > Arrange > Alignment > **Match Rotation**, then click the other object: each selected object (or group, turning as one) faces the way that object does. **Match All** matches rotation, size and position at once |
| Stand it on another object | Objects > Arrange > Alignment > **Place On Top**, then click the other object: the selection stands centred on top of it |
| Line objects up | Objects > Arrange > Alignment > **Align...** opens a window: for x choose Left, Centre or Right, for y Bottom, Centre or Top, for z Front, Centre or Back (or Leave). **To an object...** then lines each selected object (or group) up with the object you click; **To the active object** lines the other selected objects up with the one that has the handles |
| Space objects evenly | Objects > Arrange > Alignment > **Distribute...**: choose x, y or z and either equal steps between centres or equal gaps between objects, then **Distribute**. Needs three or more; the first and last stay put |
| Put it on a spot on a surface | Objects > Arrange > Alignment > **Place On Surface**, then click any spot on a terrain, object or the ground: the selection stands there. **Place On Surface, Tilted** also leans it with the slope |
| Snap to a grid | Objects > Arrange > Alignment > **Snap To Grid** and a grid size: the centre of each object's bottom goes to the nearest grid point. **Snap Rotation To 15°** rounds angles (a group turns about the vertical) |
| Make rows, rings and spirals of copies | Objects > Arrange > Alignment > **Replicate...**: how many copies, and how far each moves, turns and grows from the one before. Tick **Turn around the original's centre** for rings, and with an upward move, spiral stairs. Groups stay groups; animation keys and paths are not copied |
| Make things look less regular | Objects > Arrange > Alignment > **Randomize...**: the most each selected object (or group) may move, turn and change size either way, then **Randomize**. Each click rolls again; Ctrl+Z undoes |
| Mirror it | Objects > Arrange > Alignment > **Mirror** > left to right, upside down or front to back: the selection becomes its true mirror image, in place (its size along its own x shows as negative in Object Attributes) |
| Make several objects act as one | select them and choose Objects > **Group Objects** (**Ctrl+G**). Clicking any of them then selects the whole group, and it moves, turns, stretches, lands and copies as one object; the red handles go round the whole group. Shift+click adds or removes the whole group. Objects > **Ungroup Objects** (**Ctrl+Shift+G**) splits it again. Groups are saved with the scene |
| Copy and paste | **Ctrl+C** copies every selected object, **Ctrl+X** cuts them, **Ctrl+V** pastes them back as a new selection, a step to the side (each further paste lands a step further). Boolean groups stay together. Also in the Edit menu, with **Duplicate** |
| Undo a mistake | **Ctrl+Z** (Edit > Undo); **Ctrl+Y** redoes. A whole drag undoes in one step |
| Delete | press **Delete** (or Backspace), or Edit > Delete |
| Deselect | press **Esc** |

**Object Attributes** (Objects menu, or the Edit palette) shows the exact position, rotation
and size, the boolean mode and group, and whether the object is hidden.

## 6. Booleans: cutting and combining shapes

Booleans let you carve one shape with another: a window in a wall, a bite out of an apple,
a lens from two spheres. The opening scene's striped sun is a glowing disc with six slats cut
out of it.

**The quick way**

1. Click the object you want to keep (the one that gets cut).
2. **Shift+click** the object(s) that do the cutting.
3. Choose **Objects > Boolean** and one of:
   * **Subtract**: cuts the other selected objects out of the first one.
   * **Intersect**: keeps only the space all selected objects share.
   * **Union**: joins them into one solid group (later cuts affect all of them).
4. Render to see the result. In the wireframe, cutting (negative) objects are drawn in
   **orange** and intersecting objects in **green**.

**By hand**

Every object has a boolean mode and a group number:

| Mode | Meaning |
|---|---|
| Neutral | an ordinary object (the default) |
| Positive | a solid that the negative objects of its group cut |
| Negative | invisible; removes its volume from the positive objects of its group |
| Intersect | only the overlap with the other intersecting objects of its group stays |

Set them in **Objects > Boolean** (Make Positive / Negative / Intersecting) or in Object
Attributes. **Boolean Group** puts the selected objects in a new boolean group; **Remove
Boolean** makes them ordinary again. (Ctrl+G is **Group Objects**, which makes objects act as
one; it has nothing to do with booleans.)

Booleans work on **spheres, cubes, cylinders, cones and pyramids**. Tori, terrains, flat shapes
and imported models can't be cut; Vista Forge tells you if your selection contains one.

## 7. Materials

Select an object and click the **Materials** button in the Edit palette (or Objects > Edit
Materials...). The **Materials Composer** opens:

![The Materials Composer](docs/screenshots/materials-composer.png)

**Left side**: a live preview ball, and three tabs of ready-made materials:

* **Built-in**: our own metals, glass, stone, wood, plastics and more.
* **Bryce 3D**: materials from your own Bryce 3D folder, after you import it
  ([section 15](#15-your-bryce-3d-library)).
* **Mine**: materials you saved. Type a name and press **Save** to add the current one;
  right-click a saved ball to delete it.

Clicking a ready-made material puts it on every selected object.

**Right side**: the channels.

| Channel | What it does |
|---|---|
| Diffuse colour / Diffusion | the surface colour and how strongly light scatters off it |
| Ambient colour / Ambience | how the surface looks in shadow |
| Specular colour / Specularity / Specular Halo | highlights: their colour, strength and tightness |
| Transparent colour / Transparency | see-through glass and water, tinted |
| Glow colour / Glow | light the surface gives off by itself, even in the dark (neon!) |
| Metallicity | highlights and reflections take on the surface colour |
| Reflection | mirror strength |
| Refraction | how much glass bends light (1.0 = not at all, 1.5 = glass, 2.4 = diamond) |
| Dispersion | how much the bending differs between colours, so white light splits into a rainbow: colour fringes through crystal, fire in a diamond, rainbows from a prism (with caustics on). The **Crystal** and **Diamond** materials have it |
| Iridescence | a thin film on the surface, like a soap bubble, oil on water, a beetle's shell or a CD: colours that shift as the surface turns away from you, strongest at the edges. **Film (nm)** is the film's thickness: thin films give pale golds and blues, thicker ones repeating rainbows. The **Soap bubble** and **Oil slick** materials have it |
| Bump Height | the strength of procedural texture bumps |
| Fresnel | reflections grow stronger at grazing angles, like polished floors, water and glass; the Reflection slider is the amount seen straight on |
| Casts / Receives shadows | switch shadows off for this material |
| No haze or fog | the surface keeps its own colour however far away it is: the sky's haze and fog don't fade it. For a big sun or moon placed far off as an object, or a glowing sign on the horizon |

**Texture**: pick a procedural texture (granite, strata, marble, clouds and more). The round
buttons in the **A** column decide which channels the texture drives: the diffuse and ambient
colours take the texture's colours, the bumps follow its pattern, and Diffusion, Ambience,
Specularity, Metallicity, Transparency and Reflection become their setting times the
texture's value at each point (a rock that mirrors only along its veins). **Texture cuts
out** makes the surface solid where the texture's value is high and gone where it is low: a
cage, a net, lace. **Second texture** lays another pattern over the first, with its own
buttons in the **B** column: bumps from one pattern on colours from another. Open **Deep edit
component** to change its noise, octaves, frequency, turbulence, contrast, filter and colours;
up to three components can be blended.

Under each texture's **Scale**, **Features about ... to ...** gives the size of its finest
detail and of its largest blobs in the scene's metres, so you can tell whether a pattern will
show up as pebbles or as continents. More octaves add larger blobs. **Fit to object** picks
the scale that gives about four of the largest features across the selected object. For
mappings that wrap the object (spherical, cylindrical), the size follows the object's shape,
so no size is shown.


**Shapes for landscapes.** Besides the classic noises, a component can use these shapes:

| Shape | Looks like |
|---|---|
| Ridges | sharp crests; with octaves, jagged mountain rock |
| Billows | soft rounded lumps |
| Warped fractal | swirled, flowing patterns: sediment, lava, marbled rock |
| Cracks | plates parted by thin dark cracks: dry mud, crazed rock, basalt columns |
| Strata | layered rock in bands of different shades along the up axis; turn the component to tilt the layers |
| Pebbles | small rounded stones of mixed sizes and shades: scree and gravel |
| Streaks | long stains running up and down, for weathered cliffs |

Strata and Streaks follow the world's up axis, so use them with World or Object space
mapping. The textures **Cracked mud**, **Canyon strata**, **Scree**, **Lava flow** and
**Weathered cliff** show them off, sized in metres so they look the same on any terrain.

**Textures on landscapes.** Three settings help textures on big terrains:

* **Mapping: World, from three sides** lays the pattern flat from above, from the front and
  from the side, and blends them by which way the surface faces. Flat patterns then stay
  sharp on cliffs instead of smearing down them ("World top" smears on steep walls). Flat
  ground uses only the view from above, so it costs no more there.
* **Large-scale variation** shifts the colour lighter or darker and warmer or cooler in broad
  patches across the land, so a big terrain doesn't look repeated. **patches** sets their
  size in metres.
* **Smooth out detail too fine to see** smooths pattern detail smaller than a pixel to its
  average, so distant slopes stay calm instead of flickering in big pictures and animations.

Imported models with several materials show a **Model part** menu at the top: pick the part
you want to edit (for example the screen of a TV).

Press the green tick to keep your changes, or the red cross to undo them.

### Landscape materials

A landscape material paints layers of rock, soil, grass and snow over a terrain, each where
it belongs. In the Composer, click **Make a landscape...** (or **Edit layers...**) next to
**Landscape**. The **Landscape Lab** opens with a starting stack: weathered rock everywhere,
scree down the gullies, grass on the gentle lower ground and snow on the gentle tops.

The list on the left is the stack, top layer first: a layer covers the ones under it where
its rules say. Tick a layer to show or hide it, use ▲ and ▼ to move it, and **Add**, **Copy**
and **Delete** to change the stack. **Start over** brings back the starting stack; **No
landscape** goes back to the plain material. The small picture is the object at its real
size under your scene's sky.

For the selected layer:

* **Surface**: a texture from the library, its **Size**, a **Tint** that multiplies its
  colours, **Bump**, **Shine** and **Reflection** (wet rock, ice), and **Large-scale
  variation**. Layer textures use the three-sided mapping and smooth out detail too fine to
  see, so cliffs don't smear and distant slopes don't flicker.
* **Where it lies**: tick the rules you want; a layer covers where all of them agree.

| Rule | Values |
|---|---|
| Altitude | height within the object: 0 its lowest point, 1 its highest |
| Slope | 0° flat to 90° a sheer wall |
| Facing | toward the sun, away from it (shaded slopes), or a compass direction, with a spread |
| Ridges and hollows | -1 a deep gully, 0 plain ground, 1 a sharp ridge |
| Water flow | 0 where no water runs, 1 the main river |
| Wetness | 0 dry, 1 where water collects |
| Open sky | 0 enclosed, 1 open to the sky |

Each rule has a range (**from**, **to**) and a **soft** edge. The last four come from the
terrain's shape maps (see Terrain Editor > Show); on other objects they see plain, dry, open
ground, so a landscape material also works on rocks and other shapes.

* **Edges**: **Breakup** moves the edges with a noise (its **wiggle size** in metres), so the
  snow line and the edge of the grass are ragged rather than smooth bands. **Pattern decides
  edge** lets the layer show first on the high spots of its own pattern: snow fills the
  cracks, grass pokes through thin sand.

Press the green tick to keep the changes, or the red cross to undo them. Two smooth
textures, **Snow** and **Meadow grass**, are in the library for layers.

**Landscape presets.** **Presets...** in the Landscape Lab replaces the stack with a
ready-made landscape that works on any terrain; they are also at the end of the Composer's
Built-in materials (shown on a mountain), named "... landscape":

| Preset | Layers |
|---|---|
| Alpine | weathered rock, scree in the gullies, alpine grass low down, snow on the tops and on shaded slopes lower down |
| Highlands | grey rock, heather, rough grass on the lower slopes, dark peat in the wet hollows |
| Desert canyon | striped canyon walls, sand on the gentler ground and in the hollows, cracked mud on the wet flats |
| Volcanic | black cracked basalt, grey ash on gentle slopes, glowing lava in the main flow lines |
| Arctic | blue ice on the cliffs, snow, wind-scoured ridges, deep drifts in the hollows |
| Autumn hills | warm rock, yellowing grass, orange bracken on the sunny slopes, green valley floors |
| Vaporwave | violet rock, glowing magenta slopes, cyan "snow", neon streams |

Sizes are in metres for terrains a few hundred metres across; on a much smaller or larger
terrain, change each layer's **Size**. A layer's **Glow** makes it give off light by itself,
like the lava and the neon streams.

### Volumes: smoke, clouds and fire

Open **Volume** at the bottom of the Composer and tick **A soft mass instead of a surface**.
The object stops being a hard shell: rays pass into it and gather colour and light inside,
so it becomes a puff of smoke, a cloud, steam, mist, a dust cloud or a flame. Start from a
preset (**Smoke**, **Cloud puff**, **Steam**, **Mist**, **Dust**, **Fire**; they are also
among the Built-in balls), then adjust:

| Setting | What it does |
|---|---|
| Density | how thick the mass is, whatever the object's size |
| Edge softness | how far in from the surface the mass thins out (0 = a hard edge) |
| Wisps / Wisp size / Detail | how much a noise pattern breaks the mass into wisps, how big they are compared with the object, and how fine |
| Stretch upward | longer wisps, for rising plumes and flames |
| Shaded by the sun | darker on the side away from the sun |
| Fire / brightness | the mass glows by itself, white-yellow at its core, through orange, to red |
| New pattern | another arrangement of the wisps |

The mass takes its colour from **Diffuse colour**. Volumes work on spheres, cubes, cylinders,
cones and pyramids, and they look the same at any size, so a small puff and a big cloud bank
can share a preset. Stretching the object stretches the wisps: a tall cylinder makes a column
of smoke, an upside-down cone a widening plume. Fire glows but doesn't light what's around
it; put a light inside it for that. Volumes dim and shadow whatever is behind them, and they
render more slowly than surfaces.

## 8. Picture maps

Below the texture, **Picture maps** lets a picture drive a channel. Click **Load picture...**
next to a map, or choose one of the **Built-in** pictures (neon grids, sunset gradient,
checkerboard, scanlines, bricks).

| Map | What the picture does |
|---|---|
| Colour map | paints the surface. Transparent parts of a PNG cut holes (leaves, fences, decals) |
| Bump map | black is low, white is high: the surface looks embossed |
| Normal map | the purple-blue "normal" pictures that come with game models |
| Specular map | white shines, black stays matte |
| Reflection map | white mirrors, black doesn't |
| Transparency map | white is see-through, black solid |
| Glow map | the picture shines by itself (screens, neon signs, city lights) |
| Environment map | a 2:1 panorama, ideally HDR or EXR, that reflections show instead of the sky |

For each map: the small picture opens a different file, **Strength** sets how much it acts,
**Invert** swaps black and white, and **✕** removes it.

**Projection** decides how pictures wrap around the object:

| Projection | Best for |
|---|---|
| Automatic | models use their own texture coordinates; other shapes get the best fit |
| Flat, from the object's top / front / side | decals and floors seen from one direction |
| Box (six sides) | cubes and buildings |
| Spherical | planets and balls |
| Cylindrical | cans, columns, tree trunks |
| World, from above | infinite floors; one repeat every 20 units |

The flat projections follow the object's own axes, not the camera's, so they turn with the
object. A disc or square is flat seen from its own top: even when you turn it to face the
camera, use Automatic or "Flat, from the object's top". From its front or side the picture
lies edge-on and only paints stripes, and the editor warns you in orange. Point at any
projection for a short description.

To check a material on the object it is meant for, tick **On this object's shape** above the
material library: the preview then shows the material on that shape (discs and squares tipped
up toward you) instead of on the ball.

**Repeat** tiles the picture across and up; **Shift** slides it; **Turn** turns it round its
middle. All three can be animated (see Animation).

Supported picture files: PNG, JPEG, WebP, TIFF, BMP, TGA, GIF, QOI, PPM, Radiance HDR and
OpenEXR. Every picture you pick is copied into Vista Forge's own Pictures folder, so your scene
keeps working if you move or delete the original.

**Moving pictures.** A map can play, so a TV screen shows a programme, a neon sign flickers or
a window looks out on moving clouds. Each moment of the animation shows its frame.

* **An animated GIF** plays as soon as you load it.
* **A numbered picture sequence** (`shot_0001.png`, `shot_0002.png`...): load any one of
  them, then click **▶ Play the picture sequence**.
* **A video** (MP4, MOV, WebM, MKV, AVI): load it like a picture. Vista Forge has ffmpeg turn
  it into pictures at the animation's frame rate and at most 1920 wide, kept in a folder of
  their own in the Pictures folder. Without ffmpeg installed, it tells you how to get it.

Under a playing picture, set its speed (**fps**), the moment it starts (**from**), and what
happens after the last frame: **Loop**, **Hold the last frame** or **Back and forth**. **■**
stops it and shows the still picture. Only the most recent frames are kept in memory, so long
clips don't fill it.

![Bump, glow, environment and cut-out maps](docs/screenshots/picture-maps.png)

## 9. Importing 3D models (OBJ, glTF and STL)

Choose **File > Import 3D Model (OBJ, glTF, STL)...**, or simply drop `.obj`, `.gltf`, `.glb`
or `.stl` files onto the window.

* The model appears in front of the camera, standing on the ground; its largest side is 10
  units. Stretch, rotate and move it like any other object.
* Its **MTL** materials come along: colours, shininess, transparency, glow, refraction and the
  pictures for colour, specular, bump, normal, transparency, glow and reflection. Keep the
  `.mtl` file and the pictures next to the `.obj` (or where the `.mtl` says they are).
* **Vertex colours** (OBJ lines `v x y z r g b`) are shown too.
* **Studio backdrops are left out.** Many downloaded models come with the floor, sweep or
  drum they were shown on. When one object is far bigger than the rest of the model and
  surrounds it, Vista Forge leaves it out and says so in the Import notes. Use **File > Import
  3D Model, Keep Everything...** to bring it in anyway.
* **No material file?** If the `.mtl` file is missing, each part gets a material guessed from
  its name: glass, chrome and wheels, rubber and black trim, car paint, interior, lights and
  wood. In a wheel, the outer part becomes tyre rubber and the inner part the metal rim. Adjust
  them in the Materials Composer.
* **glTF models** (`.glb`, or `.gltf` with its `.bin` and picture files beside it) come in
  with every mesh placed as in the file, and their materials: colour and colour picture,
  metal and roughness (as shine and reflection, including metal / roughness pictures, so
  chrome parts gleam while paint and leather stay matte), normal maps, glow and glowing
  pictures, and see-through glass. Pictures packed inside the file are kept in the Pictures folder. Models
  with skins or morph targets come in their rest pose; meshes compressed with Draco or meshopt
  can't be read (export again without mesh compression). Picture offsets are not used yet;
  the Import notes say so when a model has them.
* **STL models** (`.stl`, the files of 3D printing and 3D scans, binary or text) stand on the
  ground the way they sit on the print bed. STL files keep no smoothing, so Vista Forge
  smooths gentle curves and keeps edges sharper than about 40° crisp: a scanned statue looks
  smooth and a printed part keeps its hard edges. They come in as grey plastic (or a material
  guessed from the file's name); the triangle colours some printing programs write come along
  as parts, and so do the named solids of a text file. The message after importing gives the
  model's size in the file, usually millimetres. Models of up to 10 million triangles can be
  imported.
* From Blender or another 3D program, export as glTF (`.glb`) or as Wavefront OBJ with
  "Write materials" ticked so the `.mtl` file comes along.
* Each material of the model becomes a **part** you can edit separately in the Materials
  Composer.
* If something couldn't be carried over (a missing picture, an unknown statement), an
  **Import notes** window lists it.

Models are saved inside your scene file, so a scene with models opens anywhere. Booleans can't
cut models.

Try the example in `examples/retro-tv/`: a retro TV with a glowing test-pattern screen, a bumpy
speaker grille and colour knobs.

![The example retro TV model](docs/screenshots/retro-tv.png)

## 10. Terrains and water

Select a terrain and click **Edit** in the Edit palette (or Objects > Edit Terrain...). The
Terrain Editor lets you generate new landscapes (mountains, alpine, mountain range, ridges, hills,
canyon, island), pick the grid resolution, paint with a brush (drag to raise, right-drag to lower),
and choose the altitude colour gradient.

**Alpine** makes one big massif of sharp ridges and arêtes, like the Alps. **Mountain range**
makes a chain of sharp peaks running from side to side, for a backdrop: stretch the terrain wide
in Object Attributes. **Falloff** decides how the next **Fractal** drops toward the sides:

- **Round**: one mountain, highest in the middle.
- **Edges only**: full height right across, with a soft drop near the sides.
- **None**: the land runs to the edges, for laying terrains side by side.
- **Automatic**: Round for the classic styles, Edges only for Alpine and Mountain range.

Island always stays an island.

**Erosion.** **Erode** lets loose soil slide off the steepest slopes, softening the terrain.
**Water erosion** sends rain down the mountains: the water carves gullies and river valleys
and leaves the soil it carries in the valley floors. **Rain** sets how much falls per click.
Each click runs more rain, so click a few times, or raise Rain, for deeper valleys.

**Shape maps.** **Show** above the height map switches it to what the land's shape says about
each point, worked out from the heights:

| Map | Bright where |
|---|---|
| Ridges and hollows | the land stands above its surroundings: crests and ridges (hollows and gullies are dark) |
| Water flow | rain would run: the streams and rivers. Hollows with no way out fill up as lakes and spill over |
| Wetness | water collects and stays: valley floors, lakes and gentle slopes below a big catchment |
| Open sky | the point sees most of the sky; narrow valleys and the feet of cliffs are dark |

The maps follow every change to the terrain, whether it was generated, eroded, painted or
imported. Landscape materials will use them to place rock, soil, grass and snow.

### Scatter on terrain

**Objects > Scatter on Terrain...** spreads copies of the selected object over a terrain,
the ground or any other object: a forest, rocks on a slope, flowers in a meadow. With several
objects selected, each copy is one of them at random. Choose the surface under **onto**, then:

* **Copies**, and the **smallest** and **largest size** (as a factor of the original).
* **As one object** (for one model at a time: a tree, rock, grass tuft or imported model):
  the copies are kept as a single object that shares the model, so there can be up to
  500,000 of them. It moves, scales and takes a material as one object; the wireframe shows a
  box round it and a small cross for each copy (some of them, when there are very many).
  Copies are placed on the surface wherever it is, even under other objects, so the same
  settings always give the same copies; a saved scene keeps the settings rather than every
  copy, and places them again when it is opened (on the surface as it is then).
* **Turn each copy at random**, so they don't all face the same way.
* **Varied rocks** (on by default): a rock made in the [Rock Lab](#rocks-the-rock-lab) comes
  out as up to 24 different stones of the same kind and width, shared among the copies,
  instead of one stone copied.
* **Lowest** and **highest altitude**: only between these heights of the surface (0 its lowest
  point, 1 its highest). Pines up high and oaks lower down, for example.
* **Steepest slope**: nothing on cliffs steeper than this.
* **Spacing**: keep copies at least this far apart.
* **Sink into ground**: push each copy a little into the surface, so it doesn't float on a
  slope.
* **Sway in the wind** (for copies kept as one object): how far the copies bend in the
  scene's wind, set in Animation > Settings. Each copy leans downwind from where it stands,
  more in the gusts that sweep across the field with the wind, and an animation shows them
  moving. Grass starts at 0.6; rocks, trees and other models start at 0, which keeps them still.
* **Area**: for the ground, which goes on forever, how wide a square around the original to
  cover.

**Scatter** adds the copies; **Scatter again** replaces the copies just added with a new
pattern. Copies stand upright, only where the surface is the first thing below (not under
other objects). Ctrl+Z takes a scatter back. Each copy is an ordinary object afterwards,
except for copies kept as one object.

**Painting where copies go.** Under **Brush**, choose **Paint** and drag over the surface in the
document window. A ring under the pointer shows the brush, and the painted ground turns
green. Copies then go only where you paint, and more of them where the paint is thicker. The
altitude and slope settings still apply. **Erase** takes paint away. **Brush size** is a share
of the area's width. **Strength** is how much one dab paints, so low strengths build up thin
patches. **Clear** forgets the painting, and copies go everywhere again. Esc or **Off** puts the
brush down. Paint before pressing **Scatter** to scatter only there.

**Editing a scatter kept as one object.** Select it with the Scatter window open. The window
shows "Editing" and the layer's own settings and painting. Each brush stroke places its copies
again at once, and Ctrl+Z takes back one stroke at a time. After changing other settings,
press **Update** to place the copies again. The painting is saved with the scene.

### Waves on water

Select a water plane and click **Edit** in the Edit palette, the **W** button beside it, or
Objects > Edit Water.... The Water Editor gives the plane real waves: they rise and fall, stand
up against the horizon, cast shadows and can swallow objects floating in them. The preview
shows the sea from just above the waves, under the scene's own sky.

**Sea state** picks a ready-made sea: **Flat** (no waves), **Calm**, **Breeze**, **Choppy**,
**Long swell**, **Rough sea** or **Storm**. Then adjust:

| Setting | What it does |
|---|---|
| Wave height | height of the biggest waves, trough to crest, in scene units |
| Wavelength | distance from crest to crest of the biggest waves |
| Wind direction | which way the waves travel (0 = away from the default camera) |
| Spread | 0: waves march in line with the wind; 1: they cross from many directions |
| Choppiness | 0: round, rolling waves; 1: sharp crests with wide, flat troughs |
| Detail | how many wave trains, from the biggest swell down to short wind waves |
| Ripples | fine ripples that change the sparkle, not the shape |
| Foam / Foam colour | white foam on the crests, from a little on the highest to whitecaps everywhere |
| Moment | moves every wave along, as if a little time had passed |
| New pattern | another arrangement of the same kind of sea |

The water's colour, clearness and shine stay in the Materials Composer. Rough water takes
several times longer to render than a flat surface.

Big waves dip well below the water's resting height. If a ground or sea-floor plane lies
above the deepest troughs, it shows through them as patches of ground; the Water Editor warns
about this and **Lower it** moves the plane down out of reach.

## 11. Sky & Fog

Click the **Sky & Fog** palette title. From left to right: the sky mode (Soft, Darker, Custom,
Atmosphere Off), shadow strength, fog height and amount, haze, cloud height and cover, colour
swatches (ambient, fog, haze, sky dome, cumulus, sun), the **sun control** (drag the ball to
move the sun), randomize, and six **sky memory dots** (click an empty dot to store the sky,
a filled one to recall it, right-click to clear).

**Sky&Fog > Edit Sky&Fog...** opens every setting at once: sun colour, size and glow, halo
rings, both cloud layers, haze, fog, rainbow, stars and sky light, and **Mirror the sky below
the horizon** (where no ground is in the way, the sky below the horizon is the picture of the
sky above it, as in Bryce; scenes opened from Bryce files have it on).

**Sun style** (in Edit Sky&Fog, under Show sun disc) sets how the disc is drawn:

- **Bright**: the classic sun. Its light is added to the sky, so it glows white at its heart
  whatever its colour.
- **Solid colour**: the disc in the Sun disc colour exactly, untouched by haze. For a big
  orange sunset sun.
- **Gradient**: the Sun disc colour at its top, fading to the **Sun disc bottom colour** at its
  bottom. For the retro yellow-to-pink sun.

Solid and Gradient discs have a **Disc edge softness** setting, and clouds still pass in front
of them. **Disc size** goes up to 15 for really big suns. Scenes from before 0.10 keep the
Bright sun.

**Sea of clouds** (in Edit Sky&Fog, under Clouds) fills the valleys with a layer of thick cloud
with a billowing top. Put the camera above it and the peaks rise out of the clouds while the
land below them is hidden. Settings:

- **Top height** sets where the layer starts.
- **Depth** sets how far down it reaches.
- **Billow size** and **Billow height** shape the puffs.
- **Softness** sets how far you see into the cloud: low for a crisp, solid top, high for wispy
  edges.
- **Sunlit tops** and **Shade** colour the cloud. The sun lights the sides of the billows that
  face it, and the sun's colour tints them at dawn and dusk.

The **Above the clouds** sky preset is a dawn sky with a sea of clouds lying on the ground.

**Moon instead of the sun** (in Edit Sky&Fog) draws the sun as the moon, with its real face (NASA's
Lunar Reconnaissance Orbiter map). **Moon phase** lights it: 0 full, 90 half, 180 new, and past
180 the other side is lit. **Moon tilt** turns the lit side, **Moon dark side** sets how faintly
the unlit part shows (earthshine), and **Moon edge softness** how gradually light turns to dark.
The moon lights the scene with the sun's colour and intensity. Switching it on asks whether to
**Make it moonlit**: pale blue, dim light, a dark blue sky, night-coloured haze, fog and clouds,
and stars (shown whatever the moon's height). **Keep my settings** changes nothing else, and Undo
takes the moonlight back. Phase, tilt, dark side and softness can be animated.
Bryce scenes with the moon on at night open with it.

The Sky&Fog menu also has
ready-made skies (golden sunset, stormy, misty morning, night with stars and more).

## 12. Rendering and saving pictures

* **Render ball** (or the Render button): renders the scene. Click again to start over;
  **Cancel** stops.
* **View** (the three spheres above the document): *Wireframe* shows lines only, *Rendered* shows the picture, *Wireframe + Render*
  shows both.
* **Output** (or **Document Setup** in the Render menu): pick a resolution and aspect ratio.
  Choices include HD, Full HD, QHD, 4K, 5K and 8K (16:9), laptop screens (16:10), ultrawide
  (21:9), super ultrawide and two screens side by side (32:9: 3840×1080, 5120×1440, 7680×2160),
  cinema scope and flat, classic 4:3, photography 3:2, square and portrait social posts,
  vertical phone video (9:16), phone wallpapers (1080×2400, 1179×2556, 1290×2796, 1440×3200)
  and 360° panoramas (2:1). You can also type your own size.
  The camera's field of view is measured across the picture, so a very wide picture keeps the
  view from side to side and shows less above and below, and a tall phone picture shows much
  more above and below. Raise the field of view for 32:9 pictures, or lower it for phones, to
  keep the framing.
* **Render options**: the Render menu groups them into **Quality** (rays per pixel,
  anti-aliasing, soft shadows, caustics, textures, ray depth), **Lighting** (global
  illumination), **Progressive & Denoise**, **Motion Blur** and **Glow & Flare** (the effects).
  **Render > Render Settings...** shows them all at once in a window, and the small ▾ by the
  render ball shows them all too:
  * **Soft shadows**: off by default (crisp shadows, the classic look). With 4, 8 or 16 rays,
    shadow edges blur with the size of the light: a big lamp or a big sun gives soft edges that
    widen away from the object, while shadows stay sharp where things touch. The sun's size is
    the sun size in Sky & Fog; each light has a **Light size** in its settings. More rays give
    smoother edges and take longer: shadows through water or glass cost most. The setting is
    saved with the scene.
  * **Caustics**: off by default. **Low**, **Medium** or **High** send light from the sun and
    each lamp through glass and water and off mirrors before the picture is traced, and show
    where it lands: the bright spot under a glass ball, the rippling light on a pool or sea
    floor, rainbows from crystal. Higher settings send more light, for smoother and finer
    patterns, and take longer to start. With caustics on, glass and water no longer let
    straight light through into their shadows; the light arrives focused instead. The setting
    is saved with the scene.
  * **Global illumination**: **Off** (the default), **Classic** or **Path traced**.
    * **Classic**, with **Quality** Low, Medium or High, lets light bounce between surfaces
      instead of filling the shadows with a flat ambient light: a red wall tints the floor
      beside it, corners and creases darken, shadows fill with light from the sky and the
      sunlit ground. It is much slower (Low several times, High tens of times a plain render)
      and a little grainy at Low; higher settings are smoother. A little of the flat ambient
      light stays, so nothing goes pitch black.
    * **Path traced** follows one path of light per sample from the camera, bouncing as each
      material decides: diffuse, glossy, mirror or glass. Light bounces any number of times,
      glossy surfaces reflect the things around them, and soft shadows (from the sun's disc and
      the lights' sizes), depth of field and smooth edges all come from the same samples, so
      Anti-aliasing, Soft shadows and Rays per pixel are greyed out. **Caustics** work with it:
      a path from the camera can't find light focused by glass or thrown by mirrors, so it takes
      that light from the same photons the classic renderer uses. It always renders
      in passes, one per sample: the first pass shows a grainy picture at once, and each pass
      makes it smoother. Click **Stop when good enough** (the ■ button) to keep it as it is.
      * **Samples per pixel** (64): twice the samples take twice as long and leave a bit less
        than half the grain.
      * **Max bounces** (8): the most surfaces a path meets. Rooms lit through a window and
        glass need more.
      * **Ambient** (0): the classic flat ambient light. Paths find the bounced light for real,
        so 0 is the true picture; a little keeps a scene's classic look in deep shadow.
      * **Time limit**: stop after this many minutes, keeping the passes done so far (0 = when
        all the samples are in).

      Lights, the sun and materials work in the same units as the classic renderer, so a scene
      keeps its look. Rooms and other closed spaces come out brighter, because their light keeps
      bouncing between the walls where the classic method stops after two: turn the lights down or lower
      Max bounces. Volumes (clouds, smoke, fire) are lit the classic way for now.

    The setting is saved with the scene.
  * **Progressive**: off by default. The picture renders in passes: the whole of it appears
    after the first pass, rough and grainy, and each pass after that refines it. The status
    line shows "Pass 3 of 9". When it looks good enough, click the ■ button next to
    **Cancel** above the document (**Stop when good enough**; it shows only while such a render
    runs, and is also in the Render menu): the picture stays as it is, with its halos
    and flares added. A finished progressive render looks the same as a normal one (the grain
    falls differently, but there is as much of it); it takes about as long in all, but you see
    it early. The number of passes, shown next to the check box, is the **rays per pixel**
    times the share of global illumination: Low comes in 2 passes, Medium in 3, High in 9.
    With 1 ray per pixel and no global illumination there is only one pass, so it is
    most useful with global illumination or with several rays per pixel.
    * **Adaptive sampling** (with Progressive): after four passes, pixels whose colour has
      stopped changing get no more passes, so the time goes to edges, soft shadows and
      global illumination, where the picture is still grainy. It is often a third faster or
      more, and very slightly less exact.

    Both settings are saved with the scene.
  * **Denoise**: off by default. Cleans the grain out of the finished picture, with any kind of
    global illumination or none: path tracing at 16 or 32 samples per pixel comes out smooth
    in a fraction of the time of hundreds. The light falling on each surface is smoothed,
    guided by what the camera sees at each pixel (the surface's colour, which way it faces
    and how far it is), so edges and textures stay sharp; only differences in brightness about
    as big as the grain itself are blended, so the edges of shadows stay. Mirrors, glass and
    volumes are left as they are, since what shows in them is sharp detail from elsewhere.
    It adds a moment at the end of the render.
    * **Strength** (0.5): higher takes out more grain, but can soften real detail in the
      light, such as soft shadow edges and bumps.
    * **Keep the noisy picture too**: **Save image** also saves the picture as it was before
      denoising, with "-noisy" added to its name, to compare.

    The settings are saved with the scene.
  * **Motion blur**: off by default. With 4, 8 or 16, things that move (with keys, on motion
    paths, the camera itself) smear along their way while the shutter is open: each picture
    is that many moments averaged, so it takes that many times as long. **Shutter** is how long
    it stays open, as a share of a frame: 0.5 is the classic film camera, 1 smears the most.
    It works for still renders at the moment the timeline shows and for Render Animation.
    The setting is saved with the scene.
  * **Glow halos**: the brightest parts of the picture (glowing objects, the sun, bright
    highlights) bleed a soft glow around them. **Halo size** sets how far it spreads.
  * **Lens flare**: when the sun is in the picture and not hidden behind anything, it throws a
    glow, a streak and a string of coloured rings across the lens. **Flares from lights too**
    does the same for lights in view.

  The effects are saved with the scene and are added once the render finishes.
* **Plop render**: click **Plop** (the crop-marks button next to the View switch), then drag a rectangle over the
  document. Just that part renders, over the wireframe, for a quick look at a detail. To remove
  it, click the ✕ in its corner, **Clear plop** in the toolbar, or press **Esc**; changing the
  scene removes it too. While drawing the rectangle, **Esc** cancels.
* **Save image...** saves the finished render as a PNG or JPEG at the output size.
* **Beside scene** saves it next to the scene file, named with the scene and the size, for
  example `Valley-3840x2160.png` beside `Valley.vfscene`. Save the scene first.
* **File > Save Image and Set as Wallpaper** saves it beside the scene (or in Pictures/Vista
  Forge when the scene is not saved yet) and makes it the desktop wallpaper. On Linux it uses
  the desktop's own tool: KDE Plasma, GNOME and its relatives, Cinnamon, MATE, Xfce, or `feh`
  for plain window managers. Windows and macOS are supported too.
  All three are in the File menu; the first two are also above the document. Pressed while a render is running, they save as soon
  as it finishes.

## 13. Animation

Vista Forge can animate the camera, the sun and any object, and render the result as a run of
pictures, an animated GIF and a video.

**The timeline.** Choose **Animation > Timeline**. A strip opens under the document (it is
hidden otherwise, and opens by itself for a scene that has keys):

* the **play** buttons: start, one frame back, play / pause, one frame on, end. Playback runs
  in the wireframe, in real time;
* the **ruler**: click or drag on it to go to a moment. The red line is the moment shown;
* three rows of **keys**: **Selected** (the keys of the selected objects), **Camera** and
  **Sun**;
* the frame and time, the **Key** menu, **Auto-key**, **Settings** and **Render Animation...**;
* **⧉ Detach** moves the timeline into a window of its own (see below);
* ✖ hides the strip again. The keys stay.

**The timeline in its own window.** **⧉ Detach** on the strip, or **Animation > Timeline in
its own window**, opens the timeline in a separate window you can move to another monitor and
make as big as you like. **Reattach**, unticking the menu item, or closing the window puts it
back under the document. Vista Forge remembers whether it was detached and where the window
was. The window has more than the strip:

* **Every animated thing at once.** The list on the left has a row for each object with keys,
  the camera and the sky, whatever is selected. ▸ opens a row into one row per animated
  value (its place, turn and size, its glow, a colour...). Clicking a row selects its object;
  **Find** filters the list by name; **Selected** shows only the selected objects.
* **Zoom and scroll.** Ctrl+wheel zooms in and out of time around the mouse (the wheel alone
  does it over the ruler); Shift+wheel scrolls along it; the middle button drags the view.
  **Fit** (or F, or double-clicking the ruler) shows the whole animation again. The ruler can
  count in seconds, frames or time code (minutes:seconds:frames).
* **Work range.** Press **I** and **O** to mark where a part of the animation starts and ends
  (or right-click the ruler); drag the blue bar's ends to adjust it. Playback then runs and
  loops inside it, and Render Animation offers just those frames. ✖ beside it clears it.
* **Dope sheet: many keys at once.** Click a key to pick it; Shift or Ctrl adds more; drag on
  an empty part to pick every key inside the box; Ctrl+A picks all. Drag any picked key to
  move them all by whole frames. **Delete** removes them, **Ctrl+C** and **Ctrl+V** copy them
  and paste them at the red line with the same spacing (keys from one object paste onto the
  object whose row you clicked last), and the right-click menu sets smooth or straight
  movement for all of them. A key on an object's own row stands for every value keyed there.
* **Curves.** Each number a key holds (a position's x, y and z, a turn, a colour's red, green
  and blue, the field of view...) is drawn as a curve over time, exactly as it plays. Open
  rows in the list to see their curves and tick the numbers to show. Drag a key up or down
  to change its value, sideways to move it in time; Shift keeps to one direction. The wheel
  zooms the values, and the status line shows the picked key's exact value to type in.

Everything you do in the window is undone with Ctrl+Z like any other change.

**Making an animation.**

1. Open the timeline. Leave **Auto-key** on.
2. Drag the red line to a later moment, say 3 seconds.
3. Move, turn or size an object, move the camera with the trackball or crosses (in the Camera
   view), or move the sun in Sky & Fog. A key appears at that moment. The first time
   something changes away from the start, it also gets a key at the start with how it was,
   so it moves from there to here.
4. Go to another moment and change things again. Press **Space** to play.

Changes at the very start of something with no keys stay ordinary changes, so editing a scene
with the timeline open does not make keys by accident. Without Auto-key, use the **Key**
menu (or **K**: the selected objects, or the camera when nothing is selected) to record where
things are now.

**Animating looks and lights.** Every value in the Materials Composer can change over time:
the colours, Diffusion, Specularity, Transparency, Reflection, Refraction, Iridescence and
Film, Glow and the rest, the **strength of the glow picture**, and how the picture maps sit
(**Repeat**, **Shift** and **Turn**). So can a light's colour, intensity, reach, edge, size
and beam (in Object Attributes), and the sky: the sun's colour, intensity, halo and disc, the
dome, horizon and background colours, the horizon glow, clouds (cover, frequency, amplitude,
turbulence, stratus colour), haze, fog, ambient light and shadow strength (in Edit Sky&Fog,
or through Auto-key from the Sky & Fog palette). Day can turn to dusk. Each value has its
own **track**: keying one leaves the others free to change.

* With the timeline open and Auto-key on, change a value at a later moment and it gets a key
  there (and one at the start with how it was), just like a move.
* The **◆** beside each value keys it at the current moment; click it again to remove that
  key. It is filled when the value has a key at this moment and outlined in gold when the
  value is animated.
* Click **▸ Selected** on the timeline to open it into a row for the selected objects'
  **Place** (move, turn, size) and one for each animated value; the **Sky** row (once called
  Sun) opens too, into **Sun position** and a row per animated sky value. Each row's keys can
  be moved, deleted or made straight-line on their own; the Selected and Sky rows work on all
  of theirs at once.
* Colours blend through their red, green and blue, so magenta to cyan passes through violet.
* A halo can pulse by keying its Glow up and down; a neon floor can roll its lines toward
  the horizon by keying its Shift. A Shift of a whole 1.0 brings a picture back exactly to
  where it started, so key it from 0 at the start to -1 at the end (with straight-line keys)
  for a seamless loop. A Turn of 360° does the same for spinning pictures.
* **K** keys the selected objects' place and every value already animated. A model with
  several materials keys its place only: the ◆ buttons show for single-material objects.

**Make Loop.** For an animation that repeats without a seam (a looping video or an animated
wallpaper), **Animation > Make Loop...** (or **Loop...** on the timeline) writes the keys for
you. Choose what to loop for the selected objects:

* **Place**: *Drift* in a slow figure of eight, or *Sway* back and forth along x, y or z.
* **Turn**: *Sway* round x, y or z, or turn *on and on* by whole turns per cycle.
* **Size**: *Pulse* bigger and smaller.
* **Any value** the objects have: *Pulse* or *Sway* it; *Blend* a colour to another colour
  and back; scroll a picture's **Shift** or spin its **Turn** on and on by whole steps.

Then set how far, how many **Cycles** fit in the animation (whole numbers, so it always ends
where it began), where in the cycle it **Starts**, and whether to **Stagger** several objects
so they don't move in step. **Make Loop** lays the loop onto any keys already there, so loops
stack (a bubble can drift and sway). Its keys are many, close together and straight-line, so
the motion never pauses, not even where the animation starts again; Loop playback turns on.
**Remove its keys** takes that target's keys off the selection again.

**Evolving textures and volumes.** A procedural texture or a volume (smoke, cloud, fire) can
change by itself as the animation plays, with no keys. Open **Evolve** under the texture in
the Materials Composer, or in the Volume section:

* **Churn** is how fast the pattern turns into something else: about that many new patterns a
  second. Each part of it changes at its own moment, so the pattern boils and rolls rather
  than fading in and out all at once. Slow values (under 0.5) look calm: lava, plasma, smoke.
* **Loop** (on at first) fits the churn into whole cycles over the animation, so the last
  frame leads seamlessly back into the first.
* **Flow** drifts the pattern along x, y and z each second: smoke rising, lava sliding. A
  drift never comes back on itself, so Flow is only available with Loop off.
* The noise in a pattern churns; plain geometric patterns (waves, tiles, rings) don't, but
  they can flow.

**Keys.** Between keys things move along a smooth curve that eases in at the first key and
out at the last. Click a key to go to it, drag it to move it in time, and right-click it to
make the stretch to the next key a **straight line at an even speed** (the key shows as a
square), or to delete it. **Key > Delete ... key here** removes keys at the current moment.
A selected object with keys shows its path in the wireframe, and in views other than the
Camera view the camera's path shows in blue. Turns go the short way round: a turn from 350°
to 10° is 20°, not 340°.

**Motion paths: the Path Lab.** For smooth journeys, draw a path and put things on it:
choose **Animation > Path Lab...** (or **Paths...** on the timeline).

* **Making a path.** **New** starts an empty path; **Shape** makes a ready-made one (a
  straight line, a circle, a figure eight, a spiral, a wave or a fly-over) round the selected
  object, or on the ground ahead of the camera.
* **Paths in the document.** While the timeline or the Path Lab is open, every path is drawn
  in the wireframe in its own colour, with arrows showing the way riders travel, its name by
  its start and a ring at its end. Its points show as white dots (curve points) and squares
  (corners): drag one to move it across the ground, or hold **Shift** to move it up and down
  (in the front and side views it moves across the view). Riders follow at once. Clicking a
  point chooses it in the Path Lab.
* **Moving a whole path in the document.** Drag a path by its line to move all of it, across
  the ground or, with **Shift**, up and down. A path clicked in the document (or open in the
  Path Lab) shows a move handle at its middle: drag the red, green or blue arrow to move the
  path along x, y or z only, or the white square in the middle to move it freely. A click on
  empty space hides the handle again.
* **Colours.** Each path gets its own colour; click the colour swatch by its name in the
  Path Lab to choose another, and **Auto** to go back. Rides on the timeline show in their
  path's colour.
* **The views.** The **Top**, **Front** and **Right side** views show the path, the scene's
  objects (grey dots, riders in orange, the selection in red) and the camera (blue, with its
  line of sight); the fourth view shows the paths through the camera. Drag empty space to
  look elsewhere, scroll to zoom, **Fit views** to frame the path again.
* **Points.** Double-click empty space to add a point after the chosen one (at the height or
  depth of its neighbour; set it in another view). Drag points to move them. A **curve** point
  (round) bends the path smoothly through it; a **corner** point (square) joins straight lines.
  Double-click a point to switch. The chosen point of a curve shows its two handles: drag
  them to shape the bend. **Auto handle** gives the shape back to the neighbouring points.
  Right-click a point to add a point after it or delete it. The chosen point can also be typed
  in exactly.
* **The whole path**: move its middle, turn it, make it smaller or bigger, **Reverse** it,
  **Closed loop** joins the end to the start, **All curves** / **All corners**.
* **Riding.** Select objects in the scene and click **Put selected on path**, or click **Put
  camera on path**. Each rider has:
  * **Starts at frame**: the frame it leaves the start of the path. Before, it waits there;
    after the ride, it waits at the end.
  * How long the ride takes: **Ends at frame** (it reaches the end at that frame, however long
    the path is), or **Speed** in world units per second (reshaping or stretching the path
    then changes when it arrives, not how fast it goes; the lab shows the frame it arrives).
    It travels at an even speed along the path, or, with **Ease**, starts slowly and slows
    down at the end (the speed is then the average).
  * **Facing**: **Keep its own turn**, **Turn with the path** (cars, boats) or **Turn and tilt
    with the path** (planes, fish, a flying camera).
  * The camera can **Look at** an object while it flies, instead of where it is going.
  * **Off path** takes it off the path, where it is at its keys.

  A ride shows as a green bar on the timeline.
* **Riding and keys together.** A rider still has keys: they turn and size it as usual, and
  moving it at a moment makes it leave the path by that much there (its keys hold its offset
  from the path, and its turn relative to the way the path runs). So a plane can fly the
  path and roll at frame 60, or a fish can swim the path and grow.
* Deleting a path leaves its riders where they are. Objects saved to a .vfobj file or to My
  Objects are saved off their path.

**wind** that makes the clouds drift and scattered grass sway (and the direction it blows toward), and **Waves roll
**wind** that makes the clouds drift (and the direction it blows toward), and **Waves roll
on**: waves on water planes travel, each at the speed real sea waves of its length do. These
need no keys. A still render shows the clouds and waves as they are at the moment the
timeline shows. **Delete all keys** clears every key.

**Rendering.** **Render Animation...** (in the timeline or the Animation menu) renders the
frames at the output size and quality of Document Setup, from the camera, whatever view the
document shows:

* **Frames**: which ones (all of them to start with).
* **Folder** and **frame names**: frames are saved as `frame_0000.png`, `frame_0001.png` and so
  on, in `Pictures\Vista Forge Animations\<scene name>` unless you choose another folder.
* **Animated GIF**: made as the frames come, at most the width you set (GIFs of big pictures
  get very large).
* **MP4 video**: made from the frames at the end, if **ffmpeg** is installed (from
  ffmpeg.org). Without it, the frames can be turned into a video with any video editor.
* **Keep frames already in the folder**: frames already rendered are not rendered again, so a
  stopped animation carries on where it stopped.

The window shows each frame as it renders, how far it has got and about how long is left;
**Stop** stops it. It keeps rendering if you close the window, and the timeline shows how far
it is. Frames use the render options, motion blur and global illumination included, and take as long as a still render each: a 10 second animation at 24 frames per
second is 240 renders, so try it small first (Document Setup, 50%) and leave the full size to

With **Path traced** global illumination, every frame takes all its samples (the time limit
is left out) and each pixel uses the same random numbers in every frame, so the grain stays
put where nothing moves instead of crawling from frame to frame. With motion blur, the moments
share the samples out between them (8 moments of a 64-sample frame take 8 samples each), so a
blurred frame takes about as long as a sharp one. **Denoise** runs on each finished frame (once,
after the moments of a blurred frame are put together).
render overnight.

Keys and animation settings are saved in the scene file. Copied, pasted and saved objects
keep their keys, moved along with them.

## 14. Scene files

* **File > Save Scene** (Ctrl+S) and **Save Scene As...** (Ctrl+Shift+S) write a `.vfscene`
  file. It is plain JSON, so it is easy to back up, compare or share.
* **File > Open Scene...** (Ctrl+O), or drop a scene file onto the window.
* **File > Open Recent** lists the last ten scenes you opened or saved (hover for where each
  one is). Scenes that are no longer there are greyed out; **Remove Missing Scenes** and
  **Clear List** tidy the list.
* Vista Forge **reopens the last scene** you opened or saved when it starts. If that file has
  gone or no longer opens, you get the synthwave opening scene instead, with a note saying why.
* **New Scene** starts with just the ground. **File > Sample Scenes** opens the built-in
  scenes: **Opening Scene (Synthwave)**, **Classic Lake Scene**, **Desert Portal** (the
  sun setting through a gold ring standing in an oasis), **Neon Citadel** (a glowing
  science-fiction citadel on an alien sea under a ringed planet), **Chrome Chess** (a chrome
  and crystal chess set under a spotlight through blinds), **Coral Reef** (corals, fish and
  sharks under a rippling sea) and **Dawn above the Spires** (alpine spires rising out of a sea
  of clouds, seen from grassy hills). Chrome Chess and Coral Reef are made to show off
  caustics: turn them on in Render options. The Spires look their best path traced with
  Denoise.
* Bryce 3D scenes (`.br3`), Bryce 2 scenes (`.brc`) and Bryce object presets (`.obp`) open
  too, from Windows and Macintosh alike. Objects (with the objects linked to them), groups and
  booleans, terrains and symmetrical lattices with their clip level, imported triangle meshes,
  materials with their procedural textures and pictures, light colours, and the picture size
  come along. The camera frames the picture Bryce framed, with its field of view, 2D zoom and
  pan. The sky keeps its mode, colours, haze, fog, both cloud layers, stars and sun; a night
  scene is lit by a pale sun standing where Bryce's moon stood. Textures lie on their objects
  as in Bryce (object or world space, their scale and turn), and a material that cuts its
  surface out by a texture (a cage, a net) does so here.
* Bryce animation comes along too: objects that move, turn or change size, everything linked
  under them, objects and cameras riding motion paths, lights and cameras that follow an
  object, and the camera's own moves and zooms. Vista Forge's objects stand on their own, so
  the motion of a whole chain of linked parts is written into each part's own keys, ten to
  the second; the animation's length is that of the original, at 15 pictures a second.
  The sun's path and a sky whose colours, haze, fog or clouds change come along as sun keys
  and sky tracks. Materials that change over time keep the look they were saved with.
* Lights keep their colour and reach; spotlights their spread, the softness of their edge
  and their gel (a picture, or a texture drawn into one); square spotlights come over as
  pyramid spotlights. A light's colour and strength that change over time are tracks of
  ours, and a camera zoom that changes is folded into its field of view keys.
* Not imported yet: the moon's own picture, rainbows, and the third and fourth textures of a
  material that mixes more than two. An Import notes window says what was left behind, when
  anything was. Saving stores the scene in Vista Forge's own format.

## 15. Your Bryce 3D library

If you own Bryce 3D, Vista Forge can use its presets:

1. Choose **File > Import Bryce 3D Folder...** and pick the folder Bryce 3D is installed in.
2. Vista Forge copies the asset files and converts the object presets, materials and skies into
   its own library. This takes a few seconds.
3. Open **File > Preset Library...** to add objects and skies, or use the **Bryce 3D** tab in the Materials
   Composer.

**Bryce textures.** Bryce's procedural textures come over as Vista Forge procedural textures:
3D patterns that run through the object, with their colours, scale and bumps. Bryce materials
that use them (rocks, sandstone, marble, terrains, moss, lava and the rest) look like their
Bryce selves, and so do the materials of imported Bryce scenes. The **Textures** tab of the
Preset Library shows the textures from Bryce's texture libraries (spots, tiles, waves, marble,
fractals, rocks, clouds and more); select an object and click one to put it on. A texture
gives the object its colour, its bumps or both, as it did in Bryce, and the result can be
changed in the Materials Composer. A texture stretches with its object, as in Bryce.

Bryce has a long list of noise kinds; each is matched to the nearest of Vista Forge's, so
textures keep their colours, scale and character but are not exact copies. A material that
mixes several Bryce textures uses the first. If you imported your Bryce folder with an
earlier version, click **Rebuild from stored copies** to bring the textures in.

**Bryce pictures.** Materials that use a picture (the trees, the palms and other objects
made of flat panels or spheres with a picture of leaves on them) bring that picture with them,
with its see-through parts, so the trees look like trees. The pictures are saved in your
Pictures folder, so the objects keep them. Bryce terrains come over with their heights,
including the older 8-bit kind (Mt. Baldy, Sharpies and others). If your Bryce trees or
mountains show as flat squares or flat ground, click **Rebuild from stored copies**.

The library is private to your computer and stays usable even if you later delete the Bryce 3D
folder. Vista Forge itself contains nothing from Bryce 3D.

## 16. Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+Z | undo |
| Ctrl+Y or Ctrl+Shift+Z | redo |
| Ctrl+O | open a scene |
| Ctrl+S | save the scene |
| Ctrl+Shift+S | save the scene under a new name |
| Ctrl+C / Ctrl+X / Ctrl+V | copy / cut / paste the selected objects |
| Delete or Backspace | delete the selected objects |
| Esc | deselect |
| Ctrl+G | group the selected objects, so they act as one |
| Ctrl+Shift+G | ungroup the selected groups |
| Shift+click | add to or remove from the selection |
| Ctrl+click | select an object and everything touching it |
| Space | play / pause the animation (timeline open) |
| Left / Right arrow | one frame back / on (timeline open) |
| Home / End | the start / end of the animation (timeline open) |
| R | show / hide the rotation rings round the selection |
| K | key the selected objects, or the camera when nothing is selected (timeline open) |

(On a Mac, use Cmd instead of Ctrl.)

## 17. Where Vista Forge keeps things

Vista Forge's data folder is `%APPDATA%\Vista Forge` on Windows,
`~/Library/Application Support/Vista Forge` on macOS and `~/.local/share/Vista Forge` on Linux.

| Folder | Contents |
|---|---|
| `Library` | your imported Bryce 3D presets |
| `Pictures` | copies of every picture used by a material or model |
| `Materials` | materials you saved (`.vfmat`, JSON) |
| `Objects` | objects you saved to My Objects (`.vfobj`, JSON, with a `.png` thumbnail) |
| `Fonts` | fonts that came inside object files, for their 3D text |

## 18. Troubleshooting

* **A picture map shows a red "!"**: the picture file can't be read. Pick it again, or convert
  it to PNG.
* **My boolean does nothing**: check that the objects share a group (Object Attributes) and that
  the shapes are spheres, cubes, cylinders, cones or pyramids. Booleans only show in renders.
* **An imported model is grey**: its `.mtl` file wasn't found next to the `.obj`. The Import
  notes window says which file was missing.
* **The render is slow**: lower the output size or the sampling quality in Render options;
  reflections and glass take the longest.
