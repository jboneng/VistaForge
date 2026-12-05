# How Vista Forge works

A developer's tour of the engine and the studio. Values used by the renderer are listed in
`mechanics.json`; values marked **estimated** there are our own best choices.

## 1. Rendering (src/engine/render.rs)

* **Progressive passes.** The picture starts as one ray per 16×16 block, then 8, 4, 2 and 1
  pixel, skipping pixels an earlier pass already traced, so a rough image appears at once.
* **Sampling modes.** One ray per pixel, a fixed six-point pattern (x ∈ {1/3, 2/3, 1/4, 3/4},
  y ∈ {1/4, 1/2, 3/4}), or an N×N grid (optionally jittered).
* **Anti-aliasing pass.** A pixel is traced again when any colour channel differs from its right,
  lower or diagonal neighbour by more than 20 (of 255), or when a different object is seen there.
  It gets 7 extra rays; the 8 samples are averaged.
* Colours are clamped to 0..1 and written as 8-bit values. Rendering runs on every CPU core
  (rayon), one row at a time.
* **Plop render.** `render_region` traces only a rectangle of the picture (passes and
  anti-aliasing clipped to it); the rest of the frame stays empty.
* **Effects (src/engine/post.rs)**, applied to the finished 8-bit picture, never to a plop:
  * Glow halos: each pixel's brightness above 0.88 (of 1), squared, is blurred by three
    box blurs per axis (close to a Gaussian) of radius halo size × width / 2, then blended back
    as a "screen" (c += g·(1 − c)), so an already bright sky barely changes.
  * Lens flare: the sun (and, if chosen, each light) is projected into the picture; if a ray
    from the camera toward it hits nothing, it adds a radial glow, a horizontal streak and seven
    discs and rings at 0.35 … 2.1 times the way from the source to the picture's centre, each
    tinted, also blended as a screen. Lights flare at 0.35 of the sun's strength.

## 2. Camera (src/engine/camera.rs)

Perspective, orthographic and 360° panorama projections. Rotation is pitch / yaw / bank in
degrees; the horizontal field of view defaults to 60°. A 2D pan and zoom of the image plane
moves the picture without moving the camera (used by the document window's zoom and pan tools).

## 3. Rays (src/engine/shade.rs)

* Secondary and shadow rays start 1e-4 off the surface.
* A reflection or refraction ray is only traced while its weight is above 0.001.
* Shadow rays pass through transparent objects (tinted by their transparent colour) for up to
  100 surfaces, and through cut-out holes in picture-mapped materials.
* A shadow ray first asks only whether anything is in the way: it stops at the first
  opaque, shadow-casting hit, and walks surface by surface only when it meets see-through
  objects or volumes.
* Objects with a bounding box sit in a search tree (median split on the longest side, up
  to 3 per leaf), built with the scene for each render; infinite planes, wavy water and
  particle emitters are tested by every ray. Only the nearest hit has its surface details
  (normal, texture coordinates, model part) worked out. Two hits at exactly the same
  distance go to the object listed first.
* A ray leaving wavy water upward more steeply than any wave can rise (the sum of every wave
  train's steepest slope) can't meet it again and stops at once.
* The depth limit for reflections and refractions is a scene setting (6 by default).

## 4. Shapes (src/engine/geometry.rs, terrain.rs, mesh.rs)

Every shape lives in a canonical local space; an object's transform (position, rotation in
degrees, size) places it. Rays are moved into local space, intersected, and the hit is moved back
(point by the world matrix, normal by its inverse transpose).

| Shape | Canonical form |
|---|---|
| Sphere | radius 1 |
| Cube | −0.5..0.5 on every axis |
| Cylinder | radius 1 about Y, y from −1 to 1, with caps |
| Cone | base radius 1 at y = −1, apex at y = 1 |
| Pyramid | square base −1..1 at y = −1, apex at (0, 1, 0) |
| Torus | ring in the XZ plane, outer radius 1, tube radius `minor` (sphere-traced) |
| Disc / Square | flat patches at y = 0, radius / half-size 1 |
| Plane | infinite, y = 0 (ground, water, cloud planes) |
| Terrain | N×N height grid; a 2D grid walk over a coarse min/max layer, two triangles per cell, smooth normals blended from the four corners |
| Model | triangle mesh fitted into −1..1 on every axis, tested through a bounding volume hierarchy built on first use |
| Metaballs | parts whose fields add up; the surface where the sum reaches the threshold (see Metaballs) |

### Booleans

Objects carry a boolean mode (neutral, positive, negative, intersect) and a group number.
Within a group, the solid span of each positive object along a ray is intersected with every
intersecting object and has every negative object's span removed; negative objects are never
drawn. This works on spheres, cubes, cylinders, cones and pyramids (closed convex solids).
The Objects > Boolean menu sets these up: **Subtract** (the active object is cut by the
others), **Intersect**, **Union**, plus the individual modes and Group (Ctrl+G) / Ungroup
(Ctrl+Shift+G). The opening scene's striped sun is a cylinder cut by six negative slats.

## 5. Shading (src/engine/shade.rs)

Order: nearest hit → material at the hit (procedural texture, picture maps, model part and
vertex colour) → direct light, ambient, sky light and glow → reflection → transmission and
refraction → haze and fog.

* **Lights.** The sun is a parallel light; point, spot, square and parallel lamps fall off with
  distance (none, linear or inverse square, measured from |L − P| + 1).
* **Shadow softness.** k = 1 − shadow intensity; light reaching a point is I·T + k·(I − I·T).
* **Diffuse** = colour · N·L · diffuse. **Specular** uses the mirror vector, (R·V)^exponent.
  Metallic highlights take on the surface colour.
* **Ambient** = scene ambient colour × surface ambient colour × ambience. Up-facing surfaces also
  receive light from the dome: sky colour · (diffuse + ambient) · 0.5 · N.y.
* **Glow** = glow colour × glow amount, plus any glow picture: light the surface gives off by
  itself.
* **Reflection** follows the mirror direction, tinted by the surface colour for metals. With **Fresnel** on, the amount rises toward 1 at grazing angles (Schlick: R = R0 + (1 − R0)(1 − cos)^5, R0 = the Reflection value) and the surface's own shading is scaled by 1 − R, so reflections keep their colour. A material
  with an environment picture shows that picture where reflections would see the sky.
* **Refraction** uses the index of refraction (air 1.0) and Snell's law; total internal
  reflection continues straight. Inside a transparent object, colour tints with distance:
  tint = Tc + (1 − Tc)(1 − min(1, 0.03·t²)).
* **Procedural bump**: N' = normalize(N − k·g), k = bump × 20, g the texture gradient.

### Picture maps (src/engine/image_map.rs)

A material can hold up to eight pictures, each with a strength and an invert switch:

| Map | Effect |
|---|---|
| Colour | paints diffuse and ambient colour; its alpha channel cuts holes |
| Bump | grey heights (black low, white high) tilt the normal |
| Normal | tangent-space normal map (the purple-blue pictures game models use) |
| Specular | white shines, black is matte |
| Reflection | white mirrors, black doesn't |
| Transparency | white is see-through (a cut-out) |
| Glow | the picture shines by itself |
| Environment | equirectangular panorama shown in reflections instead of the sky |

Pictures are read with the `image` crate: PNG, JPEG, WebP, TIFF, BMP, TGA, GIF, QOI, PPM,
Radiance HDR and OpenEXR (16- and 32-bit pictures keep values above 1). They are loaded once
and shared by every render. Built-in pictures made in code (`builtin:` names): neon grids,
sunset gradient, checkerboard, scanlines and a brick height map.

Projections: Automatic (a model's own coordinates, else spherical for spheres, cylindrical for
tubes, box for cubes, pyramids and models without coordinates, flat-from-above for flat shapes
and world-from-above for infinite planes), flat from above / front / side, box, spherical,
cylindrical, and world from above (20 units per repeat). Repeat and shift move the picture.
Bump and normal maps use a surface frame from the model's texture coordinates, or the direction
in which the projection's coordinates grow.

Pictures picked in the studio are copied into `<data>/Vista Forge/Pictures`, named by their
content, so scenes keep working if the original files move.

### Soft shadows

With soft shadows on (n = 4, 8 or 16 rays per light), a shadow ray aims at a point spread over
the light instead of its centre: for radial lights and spotlights a disc of the light's size
facing the point; for the sun a cone of the sun disc's angular radius (size × 1.22°); for
square and parallel lights a cone of atan(size × 0.02). Points are stratified (equal-area rings,
golden-angle turns, a random start). The first four rays decide: if they agree to within 1e-6
(fully lit or fully shadowed) the rest are skipped, so only penumbra points pay for all n. The
transmissions are averaged. Off, a single ray goes to the light's centre as before.

### Gels

A spot, square or parallel light may carry a gel picture. In `light_sample` the lit point is put
in the light's frame (q = Rᵀ(p − position)); for a spotlight u, v = q.x, q.z / (−q.y · tan
angle), so the cone's edge is at ±1; for square and parallel lights u, v = q.x, q.z over half
the light's scale. They are turned by the gel's turn, divided by twice its size, and the
picture is sampled at 0.5 + u, 0.5 + v (repeating). The light's colour is multiplied by the
picture's colour, mixed toward white by its alpha. Beams sample lights through the same
function, so they take the gel's colours too.

### Volume beams

A light with **beam** above 0 makes the air glow along camera rays. The ray is clipped to a
ball around the light (reach = range × 12, 8 or 4 for no, linear or squared fall-off), then to
the beam's shape: a ray-cone test for spotlights, a box below the light in its own space for
square and parallel lights. That stretch, up to the first surface, is sampled in 48 jittered
steps; each step adds the light reaching it (cone or footprint edge as for surfaces, fall-off
(range / (d + range))² for falling-off lights, a shadow ray if the light casts shadows). The sum
is scaled by step length × beam × 0.3 / range. Only camera rays see beams.

### Dispersion

A material's dispersion D splits white light into 7 bands, red to violet, with RGB weights
that each sum to 1 over the bands. Band b bends with IOR n + D · (b/3 − 1)/2 (red least). A ray
that enters a dispersive closed object without a band yet is traced once per band (weight ×
the band's RGB weights, colour summed back the same way); from then on the ray keeps its band,
which every later refraction (and the medium the ray is in) uses. Non-dispersive glass is traced
as before.

### Caustics (src/engine/caustics.rs)

With caustics on (photon budgets 250k / 1M / 4M), a photon map is built before the passes.
Targets are objects that bend (transparency > 0.05, IOR > 1, not a volume) or mirror
(reflection ≥ 0.45, or metallic ≥ 0.5 with reflection ≥ 0.25): a bounding ball for bounded
ones, a 70-unit disc round the camera's view for endless water. Photons per (light, target)
pair go by the target's area. Sun photons start on a disc across the sun's rays covering the
target, power = sun light × disc area / n. Lamp photons leave in a cone that covers the
target, power = the lamp's colour that way (cone, gel) × solid angle / n, scaled where they land
by d² × fall-off(d) for distance d travelled. Photons follow the shading code: at each surface,
by chance in proportion to Fresnel reflection and transmission, they mirror (tinted by metal)
or refract (dispersive surfaces pick one band per photon, power × 7 × its weights; media tint
them); any other surface ends the path. Wherever a photon lands on a diffuse surface after at
least one bend or mirror, it is kept (position, direction, power), in a hash grid of cells as
wide as the widest gather circle (4 × the radius that would hold 48 photons of evenly spread
light). Shading adds diffuse colour × diffusion × Σ power · (1 − d/r) / (π r²/3) over the nearest
48 photons that arrived on the visible side and lie near the surface's plane; r is the 48th
distance (the widest circle when fewer). With caustics on, shadow rays stop at refracting
closed objects (IOR > 1): that light arrives through the photons.

### Denoising (src/engine/denoise.rs)

After the passes (and the edge pass), before halos and flares, when Denoise is on. One extra
ray through each pixel's middle finds the guides: the first surface's colour (diffuse colour,
going to white by max(reflection, transparency)), its normal facing the camera, its distance,
and its "clear" share (that max; 1 for volumes). The picture is divided by the colour (at least
0.02 a channel) to get the light on each surface, and each pixel's noise is the spread
(standard deviation) of that light's brightness over the 3 x 3 neighbours on the same surface
(normal within ~25°, depth within twice the local depth step, colour within 0.063). Then five
rounds of a 5 x 5 à-trous filter (B3 spline 1/16, 1/4, 3/8, 1/4, 1/16; taps 1, 2, 4, 8, 16
pixels apart), each neighbour weighted by (n·n')^64, exp(−|Δdepth| / (2 × depth step × reach +
0.001 depth)), exp(−|Δcolour|² / 0.004) and exp(−|Δbrightness| / ((0.5 + 5 × strength) × the
larger noise of the two + 0.001)). The sky isn't touched or blended in. At the end the colour is
multiplied back and mixed with the original by the clear share. With Keep the noisy picture
too, the picture before is kept in `Framebuffer::noisy`.

### Path tracing (src/engine/shade/path.rs)

The second global illumination method. A sample follows one path: at each surface met it adds
the direct light (`direct_light` with no ambient or sky fill, as Classic lights it; one shadow
ray to a random point of the sun's disc or the lamp's size), the glow, and Ambient × the
classic flat ambient. It then goes on along one lobe picked at random in proportion to the
largest channel of what each passes on: diffuse = diffuse colour × diffusion × (1 −
transparency) (cosine-weighted), glossy = specular colour × specular × 2/(n+1) (the energy of
an unnormalised Phong highlight of exponent n, sampled round the mirror direction with
pdf ∝ cosⁿ), mirror = reflection (Schlick Fresnel when on, metal and thin-film tints) and glass
= transparent colour × transparency (refracted as Classic does, with the medium tracked). The
throughput is multiplied by the lobe's colour / the chance of picking it, so Bryce amounts
adding up past 1 count in full as they do in Classic. Fresnel scales the direct light and the
non-mirror lobes by 1 − reflection. The air between surfaces (fog, haze) and media are applied
as light × a + b, a and b found by sending black and white through `apply_atmosphere` /
`through_medium`. A ray that escapes sees the sky, × GI_SKY (0.45, capped at 1) once the path
has bounced diffusely or glossily, as in the classic gather; a mirror's environment picture
stands in for the sky. Volumes are marched as Classic does (`march_volume`) and the path
carries on behind them. Russian roulette after 3 bounces (keep chance = the throughput's largest
channel, at most 0.95). Samples are capped at 8 per channel against fireflies. Each sample is
one pass of the progressive render (`pixel_rng`, so the picture doesn't depend on threads),
at a random point of the pixel (the first at its centre) and of the lens. With caustics on,
the photon map is built as for Classic and its irradiance (× diffuse colour × diffusion) is
added to the direct light at each surface until the path first bounces diffusely or glossily,
so where the camera sees directly or through mirrors and glass; shadow rays stop at refracting
closed objects as in Classic, so that light is not counted twice.

## 6. Sky & atmosphere (src/engine/sky.rs)

* Dome gradient: t = min(1, K·(1 − |d.y|)²), blending zenith to horizon colour.
* Sun glow ((1 + cos)/2)^P toward the halo colour; sun disc of radius size·1.22° with a soft
  edge; 22° and 46° halo rings; the sky is brighter toward the sun (× 0.7 … 1.2).
* Two flat cloud layers (cumulus, stratus) of fractal value noise with cover, amplitude,
  frequency, wind offset and turbulence; cloud shadows on the ground.
* Haze: per-channel exponential extinction toward the haze colour; height fog averaged along the
  ray; rainbow bands at 42° and 51°; stars at night.

## 7. Procedural textures (src/engine/noise.rs, texture.rs)

Lattice value noise (smooth and linear), a rotated four-octave fractal, and noise shapes
(waves, tiles, cells, veins). Up to three components, each with octaves, an octave combiner,
orientation, frequency, phase warp, a filter and a colour ramp, merged by one of 14 blend modes
(average, multiply, max, min, add, subtract, overlay, difference, by A, by B, by altitude, by
slope, random, hard edge). Mappings: object space, world, world top, spherical, cylindrical,
random.

## 8. Models (src/engine/obj.rs, mesh.rs)

File > Import 3D Model (OBJ)..., or drop `.obj` files on the window.

* OBJ: `v` (with optional `r g b` vertex colours), `vt`, `vn`, polygons of any size (fanned
  into triangles), negative indices, `usemtl` parts, `mtllib`.
* MTL: `Kd`, `Ks`, `Ns`, `d` / `Tr`, `Tf`, `Ni`, `Ke`, `Pm`, `illum` (3 and up adds
  reflection), and the pictures `map_Kd`, `map_Ks`, `map_bump` / `bump` (with `-bm`),
  `norm`, `map_d`, `map_Ke` and `refl`.
* Each `usemtl` becomes a model part with its own material, chosen in the Materials Composer.
* Backdrops: objects (`o` / `g`) are measured; working from the largest down, an object whose
  largest side is over 6× (3× when its name says floor, cylinder, backdrop, studio...) that of
  everything else, and which surrounds it seen from above, is left out (File > Import 3D Model,
  Keep Everything... keeps it). Only positions the remaining triangles use count toward the size.
* Missing material file: the `mtllib` name, then `<model>.mtl`, then the only `.mtl` in the
  folder are tried. Parts without a material are guessed from their names (glass, lights,
  chrome / wheels, rubber / black, paint, interior, wood). In an object that mixes wheel-named
  and unnamed materials, the part with the largest mean distance from the hub (measured across
  the axle, the object's thinnest side) becomes tyre rubber and the rest the metal rim.
* The model is fitted into a box whose largest side is 10 units and set on the ground in front
  of the camera; its pictures are copied into the Pictures folder.

### 3D text (src/engine/text3d.rs)

Glyph outlines come from `ttf-parser` (built-in fonts from egui, or any .ttf / .otf), with
curves flattened in 8 steps. The biggest contour's winding marks outlines; contours wound the
other way are holes, each joined to the smallest outline around it by a bridge from its
rightmost point (as earcut does), and the result is ear-clipped. Front faces sit at −depth/2
(facing the camera's default view, −Z), backs at +depth/2, and each contour edge becomes a
side quad. Faces are material part 0, sides part 1. The text settings are kept on the object
and the mesh is rebuilt when they change, keeping the letter height.

### Metaballs (src/engine/blob.rs)

Each part has a centre, radii and a turn; with u = A(p − c) in the part's unit space (A the
inverse of rotation × radii), its field is s(1 − |u|²)² for |u| < 1. The surface is where the
sum reaches the threshold. Along a ray |u|² is quadratic in t, so each part's term is a
quartic; the ray is cut where it enters and leaves each part's reach, and in each stretch the
active parts' quartics are summed (in s = t − start, for precision). Its first root above the
start is found by splitting the stretch at the derivative's roots (found the same way,
recursively, down to a line) and bisecting with Newton steps wherever the sign changes. The
normal is −∇field (analytic). The object's box is the surface's box (found once by rays from all
six sides, 3% larger), so blobs stand on the ground; canonical space is that box fitted to −1..1.

Metaball objects set to melt (the placeable metaball, or the Metaball Lab option) whose
reaches touch in the world are traced as one shape: their parts are carried into world space
(the object's matrix and the blob's box), touching groups are found by their reach boxes, and
each group gets one extra traced entry (threshold: the members' average) standing in for its
members. A hit on it goes to the member that gives most of the field there (its material, and
its own local point for pictures), with up to four members' shares kept: their diffuse,
ambient and specular colours, specularity, reflection and transparency blend by them.

### Lathe and sweep (src/engine/lathe.rs)

A lathe spins a (radius, height) profile, a sweep moves a closed outline along a path; both are
triangle grids whose normals average the faces around each point. Smooth profiles and outlines
pass through Catmull-Rom curves (8 or 6 steps per stretch, one step where the curve is straight).
A point given twice in a row stays a corner: the zero-width strip between the copies adds no
faces, so the normals on each side stay apart. Ends off the axis get flat caps (outlines are
cut into triangles by ear clipping). Sweep frames are carried along the path by parallel
transport, with twist and taper growing linearly; a full arc closes into a ring. Faces are
turned outward by the sign of the enclosed volume. The mesh is fitted into −1..1 like models.

### Water erosion (src/engine/terrain.rs)

Droplet erosion on a copy of the heights scaled to grid units (height × n × 0.3). n²/2 drops
start at random cells; each lives up to 40 steps, moving one cell per step downhill (inertia
0.05) on the bilinear surface. Capacity = max(drop, 0.01) × speed × water × 4. An overloaded
drop deposits 30% of the excess; a drop going uphill fills the dip it climbs out of; otherwise
it erodes min((capacity − load) × 0.15, drop) through a round brush of radius 2–6 cells
(weights falling to 0 at the rim). Deposits use the same brush, so no speckle. Speed² grows
by drop × 4; water evaporates 2% per step. A drop that dies or stops leaves its load there;
one that runs off the edge takes it away.

### Scatter (src/engine/scatter.rs)

Random points in the surface's box (for an infinite plane, a square of the chosen area around
the first original) are tested with a ray straight down; a point counts only when the first
hit is the surface itself, its altitude (share of the box height) is in the band, the normal
is within the slope limit, and no copy is closer than the spacing. Up to count × 40 + 100
points are tried. A copy is the original cloned (meshes are shared, not copied), scaled by a
random factor, turned to a random heading and set so its box bottom, less the sink share of
its height, meets the hit point. Copies leave any boolean group.

### Trees (src/engine/tree.rs)

Each branch is a tube (9, 6 or 4 sides by level, smooth normals carried along the bend so
rings don't twist) of 8 (trunk) or 5 segments. Each step adds a random wander (crookedness)
and a pull up or down (bend); radius tapers to 0.3 (trunk), 0.45 (branches) or 0.25 (twigs).
Children spiral round their parent at the golden angle, at the spread angle (±20%), length
parent × reach × (1 − 0.35 s) where s is where they start along the parent; conifer whorls
shorten toward the top (cone) instead. Twigs carry leaves: diamonds folded along the middle,
(10 + 60 × length) × amount per twig, at most 60,000; needles for conifers, long hanging
leaves for willows. Each leaf's vertex colour (0.82–1.12) multiplies the leaf material.
Palms reuse the sample scenes' palm model. Mesh parts: 0 bark, 1 leaves.

### Bryce textures (src/engine/bryce_texture.rs, bryce_noise.rs, noise.rs, texture.rs)

Recipes are C3dTexture records (1,588 bytes; big-endian when the word at 0x04 reads 1 that
way) in .brt texture libraries and inside .mat material libraries. From 0x1f8: the number of
components (1–3), the output mask (1 alpha, 2 colour, 4 bump), the A/B blend at 0x200 and the
(AB)/C blend at 0x204; a texture-wide filter at 0x224 and colour block at 0x234 (mode, then
three colours at 0x23c..0x244); the output mode at 0x610. Components A, B, C are 0x110-byte
blocks from 0x248:

| offset | meaning |
|---|---|
| +0x00 | what it drives: bits 1 alpha, 2 colour, 4 bump |
| +0x04 | bump on |
| +0x08 | mode word: bits 0–1 axes (1D, 2D, 3D), bits 2–7 shape, then octaves (byte mod 10) and octave mode (byte / 10) |
| +0x20, +0x24 | phase mode word and amount (× 0.1) |
| +0x3c..+0x48 | filter: kind, steps, slope, offset |
| +0x4c | colour mode (0 the first colour alone, otherwise a three-colour ramp) |
| +0x54..+0x5c | three colours (0x00RRGGBB): value 0, 0.5, 1 |
| +0x60..+0xa8 | the component's 3×3 transform (frequency and turn), nine doubles by rows |
| +0xb8..+0xf8 | the phase's 3×3 transform |

The point is the component transform × object space (a tenth of our grows-with-object space).
The phase pushes x, y and z by its noise at the point (then at the point's coordinates rotated
to y, z, x and z, x, y) times the amount. Lattice noise uses Bryce's own 256-entry table. The
shapes, octave modes and filters follow Bryce:

* Shapes (bryce_noise.rs): 0 flat 0.5; 1 sine waves; 2 checker (π cells); 3 triangle tiling;
  4 cells; 5 / 6 / 26 linear and smooth value noise; 7 strata; 8 vortices stirring the
  fractal; 9 the rotated fractal; 10 twisted turned noises; 11 two spot grids; 12 bubbles; 14,
  16 ridge lines; 15 folded veins; 17 ripples around six fixed centres; 18 a 1D noise of two
  noises; 19 triangle waves; 20 sharpened two-scale noise; 21 cracks from sparse spike lines;
  22 noises warping noises; 23 pebbles; 24 a randomly subdivided grid; 25 distance from the
  origin. Shapes 8, 14, 16, 18, 21 and 23 are close matches rather than exact ones.
* Octave modes: 0 / 1 / 2 halving averages with weight ×2, ×1.8, ×1.5; 3 turned, offset,
  largest; 4 ridged; 5 turned, shrunk ×0.65; 6 smallest; 7 product; 8 edges; 9 / 10 the shape
  with swapped axes, largest / smallest; 11 swirl; 12 peaks.
* Filters: 0 none; 1 steps; 2 rounded sawtooth; 3 sine; 4 folded; 5 power; 6 Gaussian;
  7 straight line; 8 snow line (altitude, slope); 9–11 scaled by slope or altitude; 12 / 13
  smoothed lines, 13 fading with slope.
* Blends: 0/1 keep A, 2 average, 3 multiply, 4 max, 5 min, 6 add, 7 subtract, 8 by A, 9 by B,
  10/13 slope, 11/12 altitude, 14 random, 15/16 hard edge, 17 overlay, 18 difference.
* Output: the texture-wide filter runs when the output mode is odd; output modes 1 and 5 take
  the texture's own colours, otherwise a set colour mode at 0x234 moves the colour a quarter of
  the way to them.

Only colour-driving components make the colour; bump-only ones (which keep Bryce's default
black / cyan / yellow) are left out. Bryce's swatches show about 0.4 of an object's width.

Materials: a colour channel at 0x110 + 0x38·k and a value channel at 0x220 + 0x28·k (+8) name
up to three textures as [tag "brtx"][uid] pairs; the diffuse and ambient colours and the bump
value pick which channels the (first) texture drives; bump = channel value × 0.5 (0.05–0.5).
The .brt swatches ("rle2", four 96 × 96 run-length planes) are used only to compare (the
ignored tests in bryce_texture.rs).

### My Objects (src/library.rs)

Saved to `<data>/Vista Forge/Objects/<name>.vfobj` (JSON list of objects, pictures copied into
the Pictures folder) and `<name>.png` (a 128×96 render). The objects are moved so the middle
of their footprint is at the origin and their lowest point at 0; adding places them in front of
the camera like a preset.

### glTF (src/engine/gltf.rs)

Reads `.gltf` (JSON, with `.bin` files or base64 `data:` buffers) and `.glb` (JSON and binary
chunks). The default scene's nodes are walked with their matrix or translation / rotation /
scale; positions go through the node's world matrix and normals through its inverse
transpose. Accessors: float, normalised and plain 8/16-bit, 32-bit; byteStride honoured;
sparse accessors and Draco / meshopt compression are refused with a message. Triangles, strips
and fans are read (points and lines skipped). Like OBJ, z changes sign and triangle order is
reversed (also reversed for mirroring node transforms); texture v becomes 1 − v. One part per
glTF material. Material: diffuse = base colour; specular 0.1 + 0.6·(1 − roughness)²;
exponent 5 + 250·(1 − roughness)³; reflection 0.85·metal·(1 − roughness)²; metal colours the
highlight. A metal / roughness picture (roughness in green, metal in blue, times the factors)
becomes a shine picture and a reflection picture from the same formulas point by point; the
rest of the material uses its average metal and roughness. KHR_materials_transmission / ior give transparency and refraction; emissive
(× KHR_materials_emissive_strength) gives glow, or the glow picture's strength. Embedded
pictures are written to a temporary folder, then copied into Pictures like any model's.

## 9. Studio layout (src/ui.rs, src/ui/*)

Create / Edit / Sky&Fog palettes across the top, the Control palette (nano preview, view and
camera controls, render ball) on the left, the Display strip (paper, depth cue, wireframe
options, zoom, pan) on the right, the Select strip along the bottom, and the document window in
the middle showing wireframe, render, or both. Editor windows: Materials Composer, Terrain
Editor, Object Attributes, Edit Sky & Fog, Object List, Document Setup, Preset Library. Every
control explains itself in the hint line and as a tooltip. All artwork is drawn in code or
rendered by our own engine.

## 10. Scene files (src/engine/scene_file.rs)

JSON with the extension `.vfscene`: `format` = "vista-forge-scene", `version`, `app`,
`document` (width, height, sampling, antialias) and `scene` (camera, sky, objects,
max_depth). Objects hold name, shape, transform, material (with procedural texture, glow and
picture maps), boolean mode and group, light, hidden flag and model parts. Models are stored in
the file (positions, normals, texture coordinates, colours and triangles). Missing fields take
their defaults, so older files still open; saving writes a temporary file first.

Bryce 3D `.br3` scenes, Bryce 2 `.brc` scenes and `.obp` object presets can be opened too
(src/engine/bryce_file.rs); they are converted and saved in our format.

* Terrains: the grid size is at 0x2e0 and the heights start at 0x384. `_elr` at 0x2e8 marks
  run-length heights (big-endian count, value pairs). Otherwise the grid is either 16-bit
  heights (the byte order that gives the smoother surface wins) or pairs of a flag byte (ff,
  or 00 for no height) and an 8-bit height.
* Pictures: a material channel naming a `pctx` (picture texture) record gets that picture.
  The picture texture keeps its mapping at 0x10c (2: the object's own coordinates; 9 and 10: a
  picture seen from above, used for foliage on squashed spheres) and the picture's uid at
  0x1f8. The picture's size is in the record beside it (width at 12, height at 20); its data
  is `rle2` run-length coded from 0x40 into four planes: mask, red, green minus red and blue
  minus green (signed bytes, the sums kept in 0..=255). It is written as a PNG with the mask
  as alpha, which cuts the surface out. A picture named only by the transparency channel
  becomes a transparency map of the mask (silhouettes). Uids after the tags are in either
  byte order. The library import and File > Open copy the pictures into the Pictures folder.

## 11. Bryce 3D asset library (src/library.rs)

File > Import Bryce 3D Folder... reads a Bryce 3D installation you own and builds a private
library in `<data>/Vista Forge/Library`: copies of the asset files, converted object presets,
materials, skies and scenes as JSON, thumbnails rendered by our engine, and an index. Nothing
from Bryce ships with Vista Forge; the library is made on your own computer from your own copy.

`<data>` is `%APPDATA%` on Windows, `~/Library/Application Support` on macOS and
`~/.local/share` elsewhere. Saved materials live in `<data>/Vista Forge/Materials`.

## 12. Animation (src/engine/animation.rs, track.rs, path.rs)

A scene is animated by **keys**: a value at a moment. Between two keys the value follows a
cubic Hermite curve whose slope at each key points from its neighbour before to its neighbour
after (Catmull-Rom for uneven spacing), easing at the first and last key; a key marked
*linear* goes to the next in a straight line at an even speed instead. Every keyable thing is
a list of numbers (`Channels`), so one sampler serves them all; angles in object turns are
moved by whole turns when keyed so a turn takes the short way round.

* **Objects** keep their place, turn and size in `Object::keys`. An object riding a motion
  path keeps its offset from the path there (`path.rs`).
* **Tracks** (`track.rs`) hold everything else an object can animate, one property each: a
  material colour or value, the glow picture's strength, the picture maps' repeat, shift and
  turn, a light's colour, intensity, reach, edge, size and beam. A track is a `Prop` and its
  keys of `Values`; `Prop::read` and `Prop::write` move the numbers in and out of the object,
  keeping each inside its range. Because each property has its own track, keying one leaves
  the others editable. Scenes saved before tracks kept glow, glow picture and shift keys
  together (`material_keys`); `Scene::after_load` turns those into tracks.
* **The camera and the sun** keep their keys in `Animation`.
* **The sky** keeps a track per sky value (`SkyTrack`, in `Animation::sky`): colours, sun
  colour and intensity, clouds, haze, fog, ambient light.
* **Time itself** drifts the clouds with the wind, rolls the waves, evolves procedural
  patterns and plays moving pictures (`apply_time`); these need no keys and are never stored.

**Evolving patterns** (`noise.rs`, `Evolve`). Every noise in the engine draws its random
numbers from `lattice()`, one per point of a 3D grid. While an evolving texture or volume is
evaluated, a thread-local fourth coordinate `w` is set; `lattice()` then glides each grid
point between successive random values along `w` (an S-curve between whole steps), each point
with its own phase so the pattern never fades as a whole. Churn sets how fast `w` grows; with
Loop, `w` runs a whole number of steps `P` over the animation and the step index wraps modulo
`P`, so the last frame leads into the first exactly. Flow shifts the sampling point instead;
it can't loop, so a looped pattern does not flow. Purely geometric bases (waves, tiles, rings)
have no lattice and only flow.

**Moving pictures** (`image_map.rs`, `Clip`). A map slot can carry a clip: an animated GIF
(decoded once, its frames kept with it) or a list of frame files (a numbered sequence, or a
video ffmpeg turned into one in `Pictures/clips`). `apply_time` gives each clip the moment; the
frame shown follows its speed, start and end (loop, hold, back and forth). Clip frames go
through the picture cache, but only the latest 96 stay loaded; older ones are dropped and read
again if wanted.

`scene_at(t)` clones the scene, applies the keys and tracks (`apply_keys`) and then time
(`apply_time`). Render Animation renders frames 0 to length × fps − 1, so the frame at the
very end, which would repeat the first in a loop, is left out.
