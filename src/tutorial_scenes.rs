//! The scenes behind the tutorials in docs/tutorials: the screenshots (`--screenshot out.png
//! --open tut-...`) and the result pictures (`cargo test --release tutorial_renders --
//! --ignored`, with VF_SHOTS set to an output folder) are made from these, so every picture
//! shows just what its tutorial describes. Only Vista Forge's own example model is used.

use crate::engine::animation::{self as anim, Key};
use crate::engine::image_map::{Clip, MapSlot, Maps, Projection};
use crate::engine::loops::{Loop, Motion};
use crate::engine::math::{v3, Mat3, Vec3};
use crate::engine::path::{Facing, Follow, MotionPath};
use crate::engine::presets::{self, material};
use crate::engine::scene::{Boolean, Material, Object, Scene, Shape};
use crate::engine::terrain::{HeightField, TerrainStyle};
use crate::engine::track::{self, Prop, SkyProp};

/// The retro TV that ships with Vista Forge, in examples/retro-tv.
pub fn retro_tv(size: f64) -> Option<Object> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/retro-tv/retro_tv.obj");
    let mut o = crate::engine::obj::import_any(&p, size, false).ok()?.object;
    o.name = "Retro TV".into();
    Some(o)
}

fn sky(name: &str) -> crate::engine::sky::Sky {
    presets::sky_library().into_iter().find(|(n, _)| *n == name).map(|(_, s)| s).unwrap_or_default()
}

fn look(s: &mut Scene, from: Vec3, at: Vec3, fov: f64) {
    s.camera.position = from;
    s.camera.look_at(at);
    s.camera.fov = fov;
}

// ---------- 2. your first render ----------

/// The first-render scene after `step` steps:
/// 1 an empty scene (ground and sky); 2 a cube, a cylinder and a sphere; 3 the cylinder cut
/// through the cube (a boolean); 4 materials; 5 the retro TV on top; 6 lights.
pub fn first_render(step: u32) -> Scene {
    let mut s = presets::lake_scene();
    s.objects.retain(|o| o.name == "Ground");
    s.sky = sky("Clear afternoon");
    s.sky.cumulus.enabled = true;
    s.sky.cover = 0.3;
    look(&mut s, v3(-19.0, 11.0, -27.0), v3(0.0, 5.0, 0.0), 50.0);
    if step < 2 {
        return s;
    }
    let mut plinth = presets::create_object("Cube", 0);
    plinth.name = "Plinth".into();
    plinth.transform.position = v3(0.0, 3.0, 0.0);
    plinth.transform.scale = v3(9.0, 6.0, 9.0);
    let mut cut = presets::create_object("Cylinder", 0);
    cut.name = "Tunnel".into();
    cut.transform.position = v3(0.0, 2.6, 0.0);
    cut.transform.rotation = v3(0.0, 0.0, 90.0);
    cut.transform.scale = v3(3.6, 12.0, 3.6);
    let mut ball = presets::create_object("Sphere", 0);
    ball.name = "Ball".into();
    ball.transform.position = v3(9.0, 2.0, -6.0);
    s.objects.extend([plinth, cut, ball]);
    if step >= 3 {
        for o in &mut s.objects {
            match o.name.as_str() {
                "Plinth" => (o.boolean, o.group) = (Boolean::Positive, 1),
                "Tunnel" => (o.boolean, o.group) = (Boolean::Negative, 1),
                _ => {}
            }
        }
    }
    if step >= 4 {
        for o in &mut s.objects {
            match o.name.as_str() {
                "Plinth" => o.material = material("Marble"),
                "Ball" => o.material = material("Chrome"),
                "Ground" => {
                    o.material = Material {
                        diffuse_color: v3(0.8, 0.8, 0.82),
                        ambient_color: v3(0.8, 0.8, 0.82),
                        specular: 0.4,
                        reflection: 0.15,
                        maps: Maps { projection: Projection::WorldTop, tile: (0.6, 0.6), color: Some(MapSlot::new("builtin:checker")), ..Maps::default() },
                        ..Material::default()
                    }
                }
                _ => {}
            }
        }
    }
    if step >= 5 {
        if let Some(mut tv) = retro_tv(6.0) {
            // standing on the plinth, turned toward the camera
            tv.transform.position.y += 6.0;
            tv.transform.rotation.y = 25.0;
            s.objects.push(tv);
        }
    }
    if step >= 6 {
        let mut spot = presets::create_object("Spotlight", 0);
        spot.name = "Spotlight".into();
        spot.transform.position = v3(-10.0, 18.0, -12.0);
        spot.transform.rotation = Mat3::aim_deg(v3(0.0, 8.0, 0.0) - spot.transform.position);
        if let Some(l) = &mut spot.light {
            l.intensity = 1.3;
            l.range = 60.0;
            l.size = 2.0;
            l.color = v3(1.0, 0.92, 0.8);
        }
        let mut fill = presets::create_object("Radial Light", 0);
        fill.name = "Fill light".into();
        fill.transform.position = v3(12.0, 9.0, -10.0);
        if let Some(l) = &mut fill.light {
            l.intensity = 0.6;
            l.range = 40.0;
            l.color = v3(0.6, 0.75, 1.0);
        }
        s.objects.extend([spot, fill]);
    }
    s
}

// ---------- 3. basic animation ----------

/// The first-render scene, animated over 5 seconds: the ball rolls round the plinth on a
/// circle path, the camera slowly moves in.
pub fn animation() -> Scene {
    let mut s = first_render(6);
    let a = &mut s.animation;
    a.length = 5.0;
    a.fps = 24.0;
    let mut circle = MotionPath::preset("Circle", v3(0.0, 2.0, 0.0), 11.0).expect("circle");
    circle.id = 1;
    circle.name = "Ball orbit".into();
    a.paths = vec![circle];
    let now = s.animation.clone();
    if let Some(i) = s.objects.iter().position(|o| o.name == "Ball") {
        anim::attach_object(&now, &mut s.objects[i], Follow { path: 1, start: 0.0, end: 5.0, facing: Facing::Turn, ease: false, look_at: None, speed: None });
    }
    let pose = |p: Vec3| {
        let mut c = s.camera.clone();
        c.position = p;
        c.look_at(v3(0.0, 5.0, 0.0));
        anim::CameraPose::of(&c)
    };
    let (k0, k1) = (pose(v3(-19.0, 11.0, -27.0)), pose(v3(-12.0, 8.0, -19.0)));
    s.animation.camera = vec![Key { time: 0.0, value: k0, linear: false }, Key { time: 5.0, value: k1, linear: false }];
    anim::apply_keys(&mut s, 0.0);
    s
}

// ---------- 4. animating looks, loops, evolving patterns and moving pictures ----------

/// A small animated GIF made for the tutorial (a bar sweeping across a screen), written to
/// the temporary folder.
pub fn billboard_gif() -> Option<String> {
    use image::codecs::gif::GifEncoder;
    let dir = std::env::temp_dir().join("vista-forge-tutorial");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("scanner.gif");
    if !path.exists() {
        let f = std::fs::File::create(&path).ok()?;
        let mut enc = GifEncoder::new(f);
        let (w, h, n) = (64u32, 40u32, 12u32);
        for k in 0..n {
            let img = image::RgbaImage::from_fn(w, h, |x, y| {
                let bar = (x as i32 - (k * w / n) as i32).abs() < 6;
                let line = y % 4 == 0;
                match (bar, line) {
                    (true, _) => image::Rgba([60, 240, 255, 255]),
                    (false, true) => image::Rgba([60, 20, 90, 255]),
                    _ => image::Rgba([25, 5, 45, 255]),
                }
            });
            enc.encode_frame(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(80, 1))).ok()?;
        }
    }
    Some(path.to_string_lossy().into_owned())
}

/// The opening synthwave scene, made to loop over 4 seconds without keys on anything solid:
/// the neon ring's glow pulses, the floor's lines roll toward the horizon, a smoke plume
/// churns, a screen plays a GIF and the horizon breathes.
pub fn looks() -> Scene {
    let mut s = presets::default_scene();
    s.animation.length = 4.0;
    s.animation.fps = 24.0;
    let length = s.animation.length;
    let find = |s: &Scene, n: &str| s.objects.iter().position(|o| o.name == n);
    // the ring's glow pulses twice
    if let Some(i) = find(&s, "Neon ring") {
        let now = Prop::Glow.read(&s.objects[i]).unwrap();
        let l = Loop { motion: Motion::Pulse, channels: vec![0], amount: 0.6, other: vec![], cycles: 2, phase: 0.0 };
        *track::keys_mut(&mut s.objects[i], Prop::Glow) = l.keys(length, &[], &now);
    }
    // the floor's lines roll one repeat toward the horizon
    if let Some(i) = find(&s, "Neon grid") {
        let now = Prop::MapOffset.read(&s.objects[i]).unwrap();
        let l = Loop { motion: Motion::Steady, channels: vec![1], amount: -1.0, other: vec![], cycles: 1, phase: 0.0 };
        *track::keys_mut(&mut s.objects[i], Prop::MapOffset) = l.keys(length, &[], &now);
    }
    // the chrome sphere sways a little, so its reflections move
    if let Some(i) = find(&s, "Chrome sphere") {
        let now = s.objects[i].transform.clone();
        let l = Loop { motion: Motion::Sway, channels: vec![1], amount: 0.6, other: vec![], cycles: 1, phase: 0.0 };
        s.objects[i].keys = l.keys(length, &[], &now);
    }
    // a plume of pale pink steam that churns by itself
    if let Some((mut v, _)) = crate::engine::volume::Volume::preset("Steam") {
        let colour = v3(1.0, 0.75, 0.9);
        v.density *= 1.6;
        v.evolve.churn = 0.75;
        v.evolve.looped = true;
        let m = Material { diffuse_color: colour, ambient_color: colour, volume: Some(v), ..Material::default() };
        s.objects.push(Object::new("Smoke", Shape::Sphere).at(v3(23.0, 7.0, 24.0)).scaled(v3(11.0, 16.0, 11.0)).with_material(m));
    }
    // a screen playing a GIF
    if let Some(gif) = billboard_gif() {
        let (count, fps) = crate::engine::image_map::gif_info(&gif).unwrap_or((12, 12.5));
        let slot = MapSlot { strength: 1.4, clip: Some(Clip { gif: Some(gif.clone()), count, fps, ..Default::default() }), ..MapSlot::new(&gif) };
        let m = Material { diffuse: 0.2, ambient: 0.0, cast_shadows: false, maps: Maps { projection: Projection::Front, glow: Some(slot.clone()), color: Some(slot), ..Maps::default() }, ..Material::default() };
        s.objects.push(Object::new("Screen", Shape::Cube).at(v3(-21.0, 15.0, 30.0)).rotated(v3(0.0, 25.0, 0.0)).scaled(v3(13.0, 8.1, 0.3)).with_material(m));
    }
    // the horizon breathes between pink and violet
    let now = SkyProp::HorizonColor.read(&s.sky);
    let l = Loop { motion: Motion::Blend, channels: vec![0, 1, 2], amount: 0.0, other: vec![0.6, 0.2, 0.9], cycles: 1, phase: 0.0 };
    *track::sky_keys_mut(&mut s.animation.sky, SkyProp::HorizonColor) = l.keys(length, &[], &now);
    anim::apply_keys(&mut s, 0.0);
    s
}

// ---------- 5. landscapes ----------

/// A mountain lake at golden hour: a terrain range, an island with scattered pines, gently
/// waving water, clouds and haze.
pub fn landscape() -> Scene {
    let mut objects = Vec::new();
    let mut water = presets::create_object("Water Plane", 0);
    water.name = "Lake".into();
    water.transform.position.y = 0.0;
    water.waves = crate::engine::waves::Waves::preset("Breeze");
    objects.push(water);
    let mut range = HeightField::generate(160, TerrainStyle::Mountains, 21);
    range.use_gradient = true;
    objects.push(Object::new("Mountains", Shape::Terrain(Box::new(range))).at(v3(0.0, -2.0, 330.0)).scaled(v3(700.0, 75.0, 260.0)).with_material(material("Alpine")));
    let isle = HeightField::generate(128, TerrainStyle::Island, 7);
    objects.push(Object::new("Island", Shape::Terrain(Box::new(isle))).at(v3(4.0, -1.5, 30.0)).scaled(v3(46.0, 9.0, 38.0)).with_material(material("Grass & dirt")));
    let pine = crate::engine::tree::new_object(crate::engine::tree::Tree::preset(crate::engine::tree::TreeKind::Pine), 6.0);
    objects.push(Object { name: "Pine".into(), ..pine }.at(v3(4.0, 5.0, 30.0)));
    let mut s = Scene { camera: Default::default(), sky: sky("Clear afternoon"), objects, max_depth: 5, animation: Default::default() };
    s.sky.cumulus.enabled = true;
    s.sky.cover = 0.4;
    // the sun behind the camera lights the mountains and pines
    s.sky.sun_azimuth = 200.0;
    s.sky.sun_elevation = 28.0;
    s.sky.haze = 0.1;
    // pines scattered over the island's lower slopes
    let (pine, island) = (s.objects.len() - 1, 2);
    let settings = crate::engine::scatter::ScatterSettings { count: 60, seed: 4, altitude: (0.15, 0.7), max_slope: 30.0, spacing: 2.0, ..Default::default() };
    if let Ok(out) = crate::engine::scatter::scatter(&s, &[pine], island, &settings) {
        s.objects.extend(out.copies);
    }
    s.objects[pine].hidden = true;
    look(&mut s, v3(-8.0, 8.0, -40.0), v3(4.0, 10.0, 60.0), 55.0);
    s
}

// ---------- 6. materials in depth ----------

/// A row of spheres in different materials, and a smoke and a fire volume, on a checker floor.
pub fn material_samples() -> Scene {
    let mut s = first_render(1);
    s.objects.retain(|o| o.name == "Ground");
    s.objects[0].material = Material {
        diffuse_color: v3(0.55, 0.55, 0.6),
        ambient_color: v3(0.55, 0.55, 0.6),
        maps: Maps { projection: Projection::WorldTop, tile: (0.8, 0.8), color: Some(MapSlot::new("builtin:checker")), ..Maps::default() },
        ..Material::default()
    };
    let names = ["Chrome", "Gold", "Clear glass", "Crystal", "Soap bubble", "Oil slick", "Marble", "Polished wood"];
    for (k, n) in names.into_iter().enumerate() {
        let x = (k as f64 - 3.5) * 5.0;
        let mut m = material(n);
        if n == "Crystal" {
            m.dispersion = 0.12;
        }
        s.objects.push(Object::new(n, Shape::Sphere).at(v3(x, 2.0, 0.0)).scaled(Vec3::splat(4.0)).with_material(m));
    }
    for (k, n) in ["Smoke", "Fire"].into_iter().enumerate() {
        if let Some((v, colour)) = crate::engine::volume::Volume::preset(n) {
            let m = Material { diffuse_color: colour, ambient_color: colour, volume: Some(v), ..Material::default() };
            s.objects.push(Object::new(n, Shape::Sphere).at(v3(-6.0 + k as f64 * 12.0, 4.0, 9.0)).scaled(v3(6.0, 8.0, 6.0)).with_material(m));
        }
    }
    s.sky = sky("Clear afternoon");
    look(&mut s, v3(0.0, 11.0, -36.0), v3(0.0, 3.0, 3.0), 55.0);
    s
}

// ---------- 7. rendering quality ----------

/// A small room with a red and a green wall and white things in it: global illumination
/// shows as colour bled onto the white.
pub fn colour_bleed_room() -> Scene {
    let matte = |c: Vec3| Material { diffuse_color: c, ambient_color: c, diffuse: 0.85, ambient: 0.15, specular: 0.0, ..Material::default() };
    let white = v3(0.85, 0.85, 0.82);
    let mut objects = vec![
        Object::new("Floor", Shape::Cube).at(v3(0.0, -0.5, 0.0)).scaled(v3(20.0, 1.0, 20.0)).with_material(matte(white)),
        Object::new("Back", Shape::Cube).at(v3(0.0, 7.0, 10.5)).scaled(v3(20.0, 16.0, 1.0)).with_material(matte(white)),
        Object::new("Red wall", Shape::Cube).at(v3(-10.5, 7.0, 0.0)).scaled(v3(1.0, 16.0, 22.0)).with_material(matte(v3(0.8, 0.1, 0.08))),
        Object::new("Green wall", Shape::Cube).at(v3(10.5, 7.0, 0.0)).scaled(v3(1.0, 16.0, 22.0)).with_material(matte(v3(0.1, 0.6, 0.15))),
        Object::new("Block", Shape::Cube).at(v3(-3.5, 3.0, 3.0)).rotated(v3(0.0, 25.0, 0.0)).scaled(v3(5.0, 6.0, 5.0)).with_material(matte(white)),
        Object::new("Ball", Shape::Sphere).at(v3(4.0, 2.5, -1.0)).scaled(Vec3::splat(5.0)).with_material(matte(white)),
    ];
    let mut lamp = presets::create_object("Radial Light", 0);
    lamp.transform.position = v3(0.0, 13.0, -2.0);
    if let Some(l) = &mut lamp.light {
        l.intensity = 1.2;
        l.range = 40.0;
        l.size = 2.0;
    }
    objects.push(lamp);
    let mut s = Scene { camera: Default::default(), sky: sky("Flat backdrop"), objects, max_depth: 5, animation: Default::default() };
    s.sky.ambient_intensity = 0.15;
    look(&mut s, v3(0.0, 7.0, -22.0), v3(0.0, 5.0, 2.0), 50.0);
    s
}

/// A glass ball and a crystal cone under a spotlight: caustics focus the light under them.
pub fn caustics_table() -> Scene {
    let mut s = material_samples();
    s.objects.retain(|o| o.name == "Ground");
    s.objects.push(Object::new("Glass ball", Shape::Sphere).at(v3(-3.0, 2.5, 0.0)).scaled(Vec3::splat(5.0)).with_material(material("Clear glass")));
    s.objects.push(Object::new("Crystal cone", Shape::Cone).at(v3(4.0, 2.5, 1.0)).scaled(v3(4.0, 5.0, 4.0)).with_material(Material { dispersion: 0.1, ..material("Crystal") }));
    let mut spot = presets::create_object("Spotlight", 0);
    spot.transform.position = v3(-6.0, 16.0, -6.0);
    spot.transform.rotation = Mat3::aim_deg(v3(0.0, 0.0, 1.0) - spot.transform.position);
    if let Some(l) = &mut spot.light {
        l.intensity = 1.6;
        l.range = 60.0;
    }
    s.objects.push(spot);
    s.sky = sky("Night with stars");
    s.sky.ambient_intensity = 0.25;
    look(&mut s, v3(0.0, 9.0, -16.0), v3(0.5, 1.5, 0.5), 50.0);
    s
}

// ---------- 10. advanced landscape generation ----------

/// An alpine massif, washed by rain: about 600 m across and 170 m high.
pub fn alpine_massif() -> Object {
    let mut hf = HeightField::generate(256, TerrainStyle::Alpine, 11);
    hf.erode_water(2.0, 3);
    Object::new("Massif", Shape::Terrain(Box::new(hf))).scaled(v3(600.0, 140.0, 600.0))
}

/// The massif on plain ground under a clear morning sky, in the library material `mat`, or
/// coloured by altitude when None.
pub fn alpine(mat: Option<&str>) -> Scene {
    let mut t = alpine_massif();
    match mat {
        Some(m) => t.material = material(m),
        None => {
            if let Shape::Terrain(hf) = &mut t.shape {
                hf.use_gradient = true;
            }
        }
    }
    let mut ground = presets::create_object("Ground Plane", 0);
    ground.name = "Ground".into();
    ground.transform.position.y = 0.5;
    let mut s = Scene { camera: Default::default(), sky: sky("Clear afternoon"), objects: vec![ground, t], max_depth: 5, animation: Default::default() };
    s.sky.sun_azimuth = 140.0;
    s.sky.sun_elevation = 24.0;
    s.sky.haze = 0.12;
    s.sky.cumulus.enabled = true;
    s.sky.cover = 0.3;
    look(&mut s, v3(-170.0, 170.0, -470.0), v3(0.0, 55.0, 0.0), 48.0);
    s
}

/// A close look at a steep wall of the massif in the flat Cracked mud pattern, mapped from
/// above only ("World top") or from three sides.
#[cfg(test)]
pub fn cliff_mapping(mapping: crate::engine::texture::Mapping) -> Scene {
    let mut s = alpine(None);
    let mut t = presets::texture("Cracked mud");
    t.mapping = mapping;
    t.scale = 30.0;
    s.objects[1].material = Material { texture: Some(t), tex_diffuse: true, tex_ambient: true, diffuse: 0.85, ambient: 0.25, specular: 0.05, ..Material::default() };
    look(&mut s, v3(-60.0, 95.0, -200.0), v3(-10.0, 75.0, -40.0), 35.0);
    s
}

// ---------- 11. rocks, grass and painted scatter ----------

/// A rolling meadow before a mountain range: grass, wildflowers along a painted band, and
/// boulders, each kept as one object of copies.
pub fn meadow() -> Scene {
    use crate::engine::grass::{self, Grass, GrassKind};
    use crate::engine::rock::{self, Rock, RockKind};
    use crate::engine::scatter::{scatter_instanced, Mask, ScatterSettings};
    let hills = HeightField::generate_with(160, TerrainStyle::Hills, 5, crate::engine::terrain::Falloff::None);
    let hills = Object::new("Meadow", Shape::Terrain(Box::new(hills))).scaled(v3(90.0, 7.0, 90.0)).with_material(material("Grass & dirt"));
    let mut range = HeightField::generate(200, TerrainStyle::Range, 8);
    range.use_gradient = true;
    let range = Object::new("Range", Shape::Terrain(Box::new(range))).at(v3(0.0, -2.0, 1000.0)).scaled(v3(3000.0, 200.0, 700.0));
    let tuft = Object { name: "Grass tuft".into(), ..grass::new_object(Grass::preset(GrassKind::Meadow), 0.55) }.at(v3(0.0, 8.0, -60.0));
    let flowers = Object { name: "Wildflowers".into(), ..grass::new_object(Grass::preset(GrassKind::Wildflowers), 0.6) }.at(v3(2.0, 8.0, -60.0));
    let stone = Object { name: "Boulder".into(), ..rock::new_object(Rock::preset(RockKind::Boulder), 1.6) }.at(v3(4.0, 8.0, -60.0));
    let mut ground = presets::create_object("Ground Plane", 0);
    ground.name = "Ground".into();
    ground.transform.position.y = 0.3;
    let mut s = Scene { camera: Default::default(), sky: sky("Clear afternoon"), objects: vec![hills, range, tuft, flowers, stone, ground], max_depth: 5, animation: Default::default() };
    s.sky.sun_azimuth = 150.0;
    s.sky.sun_elevation = 35.0;
    s.sky.haze = 0.15;
    s.sky.cumulus.enabled = true;
    s.sky.cover = 0.35;
    // wildflowers only along a band painted across the meadow
    let mut band = Mask::new((-45.0, -45.0), (45.0, 45.0));
    for k in 0..60 {
        let x = -45.0 + k as f64 * 1.5;
        band.paint(x, -12.0 + 9.0 * (x / 18.0).sin(), 9.0, 0.8, false);
    }
    let layers = [
        (2, ScatterSettings { count: 60_000, seed: 2, scale_min: 0.7, scale_max: 1.4, max_slope: 45.0, sway: 0.6, ..Default::default() }),
        (3, ScatterSettings { count: 15_000, seed: 3, scale_min: 0.8, scale_max: 1.2, max_slope: 45.0, sway: 0.6, mask: Some(band), ..Default::default() }),
        (4, ScatterSettings { count: 70, seed: 4, scale_min: 0.6, scale_max: 2.2, max_slope: 40.0, sink: 0.25, ..Default::default() }),
    ];
    for (src, settings) in layers {
        if let Ok(out) = scatter_instanced(&s, src, 0, &settings) {
            s.objects.push(out.object);
        }
        s.objects[src].hidden = true;
    }
    look(&mut s, v3(-6.0, 6.5, -44.0), v3(2.0, 5.5, 10.0), 55.0);
    s
}

// ---------- 12. advanced skies ----------

/// A dark mountain range against a low sun drawn in `style`: a big retro sun for the
/// Solid and Gradient styles.
pub fn sun_over_range(style: crate::engine::sky::SunStyle) -> Scene {
    let range = HeightField::generate(200, TerrainStyle::Range, 3);
    let dark = Material { diffuse_color: v3(0.12, 0.06, 0.18), ambient_color: v3(0.12, 0.06, 0.18), diffuse: 0.6, ambient: 0.3, ..Material::default() };
    let range = Object::new("Range", Shape::Terrain(Box::new(range))).at(v3(0.0, -2.0, 600.0)).scaled(v3(1800.0, 160.0, 300.0)).with_material(dark);
    let mut sea = presets::create_object("Water Plane", 0);
    sea.name = "Sea".into();
    sea.transform.position.y = 0.0;
    let mut s = Scene { camera: Default::default(), sky: sky("Golden sunset"), objects: vec![sea, range], max_depth: 5, animation: Default::default() };
    s.sky.sun_azimuth = 0.0;
    s.sky.sun_elevation = 7.0;
    s.sky.dome_color = v3(0.16, 0.05, 0.3);
    s.sky.horizon_color = v3(0.95, 0.35, 0.5);
    s.sky.haze = 0.08;
    s.sky.stratus.enabled = false;
    s.sky.cumulus.enabled = false;
    s.sky.sun_style = style;
    if style != crate::engine::sky::SunStyle::Bright {
        s.sky.disc_size = 12.0;
        s.sky.sun_disc_color = v3(1.0, 0.92, 0.3);
        s.sky.sun_disc_color_b = v3(1.0, 0.2, 0.55);
        s.sky.sun_edge = 0.05;
    }
    look(&mut s, v3(0.0, 12.0, -60.0), v3(0.0, 75.0, 600.0), 55.0);
    s
}

/// The massif at dawn, its valleys filled by a sea of clouds.
pub fn sea_of_clouds() -> Scene {
    let mut s = alpine(Some("Alpine landscape"));
    s.sky = sky("Above the clouds");
    s.sky.cloud_sea.height = 70.0;
    s.sky.cloud_sea.billow_size = 60.0;
    s.sky.cloud_sea.billow_height = 12.0;
    look(&mut s, v3(-170.0, 180.0, -470.0), v3(0.0, 95.0, 0.0), 48.0);
    s
}

// ---------- 13. advanced rendering options ----------

/// The material spheres in the open, without the smoke and fire: chrome and gold reflect the
/// floor and each other, glass bends the light.
pub fn path_spheres() -> Scene {
    let mut s = material_samples();
    s.objects.retain(|o| o.name != "Smoke" && o.name != "Fire");
    s.sky.sun_elevation = 35.0;
    look(&mut s, v3(-4.0, 7.0, -22.0), v3(0.0, 2.0, 2.0), 50.0);
    s
}

/// The camera keys of `animation()` with the ball moving: one moment, for motion blur.
#[cfg(test)]
pub fn moving_ball_at(t: f64) -> Scene {
    anim::scene_at(&animation(), t)
}

#[cfg(test)]
mod tutorial_renders {
    //! The tutorials' result pictures (`cargo test --release tutorial_renders -- --ignored
    //! --nocapture`, VF_SHOTS = output folder).
    use super::*;
    use crate::engine::render::{Framebuffer, RenderSettings, Sampling};

    fn out() -> std::path::PathBuf {
        let p = std::path::PathBuf::from(std::env::var("VF_SHOTS").expect("VF_SHOTS"));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn render_with(s: &Scene, name: &str, (w, h): (u32, u32), settings: RenderSettings) {
        let fb = Framebuffer::new(w, h);
        let t = std::time::Instant::now();
        crate::engine::render::render(s, RenderSettings { width: w, height: h, ..settings }, &fb);
        image::save_buffer(out().join(name), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
        println!("{name}: {:.1} s", t.elapsed().as_secs_f64());
    }

    fn good() -> RenderSettings {
        RenderSettings { sampling: Sampling::Jittered(2), antialias: true, ..Default::default() }
    }

    fn gif(s: &Scene, name: &str, (w, h): (u32, u32)) {
        use image::codecs::gif::{GifEncoder, Repeat};
        let frames = s.animation.frames();
        let f = std::fs::File::create(out().join(name)).unwrap();
        let mut enc = GifEncoder::new_with_speed(f, 10);
        enc.set_repeat(Repeat::Infinite).unwrap();
        let delay = image::Delay::from_numer_denom_ms(1000, s.animation.fps.round() as u32);
        for k in 0..frames {
            let at = anim::scene_at(s, k as f64 / s.animation.fps);
            let fb = Framebuffer::new(w, h);
            crate::engine::render::render(&at, RenderSettings { width: w, height: h, ..Default::default() }, &fb);
            let img = image::RgbaImage::from_raw(w, h, fb.to_rgba8()).unwrap();
            enc.encode_frame(image::Frame::from_parts(img, 0, 0, delay)).unwrap();
        }
        println!("{name}: {frames} frames");
    }

    #[test]
    #[ignore]
    fn tutorial_renders() {
        let wide = (1280, 720);
        render_with(&first_render(6), "02-result.png", wide, good());
        gif(&animation(), "03-result.gif", (480, 270));
        gif(&looks(), "04-result.gif", (480, 300));
        render_with(&landscape(), "05-result.png", wide, good());
        render_with(&material_samples(), "06-materials.png", wide, good());
        // 7: side-by-side pairs, off then on
        let half = (640, 400);
        let samples = material_samples();
        render_with(&samples, "07-aa-off.png", half, RenderSettings { antialias: false, ..Default::default() });
        render_with(&samples, "07-aa-on.png", half, good());
        // soft shadows: the room lit by one big lamp, so its shadows have edges to soften
        let mut lit = colour_bleed_room();
        for o in &mut lit.objects {
            if let Some(l) = &mut o.light {
                l.size = 6.0;
            }
        }
        render_with(&lit, "07-shadows-hard.png", half, good());
        render_with(&lit, "07-shadows-soft.png", half, RenderSettings { soft_shadows: 24, ..good() });
        let room = colour_bleed_room();
        render_with(&room, "07-gi-off.png", half, good());
        render_with(&room, "07-gi-on.png", half, RenderSettings { gi: 2, ..good() });
        let table = caustics_table();
        render_with(&table, "07-caustics-off.png", half, good());
        render_with(&table, "07-caustics-on.png", half, RenderSettings { caustics: 2, ..good() });
        // depth of field: down the row of spheres, focused on the third
        let mut row = material_samples();
        look(&mut row, v3(-30.0, 3.5, -9.0), v3(0.0, 2.0, 0.0), 40.0);
        render_with(&row, "07-dof-off.png", half, good());
        row.camera.aperture = 1.0;
        row.camera.focus_distance = (row.camera.position - v3(-7.5, 2.0, 0.0)).length();
        render_with(&row, "07-dof-on.png", half, RenderSettings { sampling: Sampling::Jittered(9), ..good() });
        let make = |t: f64| moving_ball_at(t);
        let fb = Framebuffer::new(half.0, half.1);
        crate::engine::render::render(&make(1.2), RenderSettings { width: half.0, height: half.1, ..good() }, &fb);
        image::save_buffer(out().join("07-blur-off.png"), &fb.to_rgba8(), half.0, half.1, image::ColorType::Rgba8).unwrap();
        let fb = Framebuffer::new(half.0, half.1);
        anim::render_blurred(&make, 1.2, 0.5, 16, RenderSettings { width: half.0, height: half.1, ..good() }, &fb);
        image::save_buffer(out().join("07-blur-on.png"), &fb.to_rgba8(), half.0, half.1, image::ColorType::Rgba8).unwrap();
    }

    /// Tutorials 10 to 13 (VF_ONLY = a part of the names to render only those).
    #[test]
    #[ignore]
    fn advanced_renders() {
        use crate::engine::render::PathSettings;
        use crate::engine::sky::SunStyle;
        use crate::engine::texture::Mapping;
        let only = std::env::var("VF_ONLY").unwrap_or_default();
        let want = |name: &str| only.is_empty() || name.contains(&only);
        let (wide, half) = ((1280, 720), (640, 400));
        let go = |s: &dyn Fn() -> Scene, name: &str, size: (u32, u32), settings: RenderSettings| {
            if want(name) {
                render_with(&s(), name, size, settings);
            }
        };
        go(&|| alpine(Some("Alpine landscape")), "10-result.png", wide, good());
        go(&|| alpine(None), "10-gradient.png", half, good());
        go(&|| alpine(Some("Alpine landscape")), "10-layers.png", half, good());
        for p in ["Highlands", "Desert canyon", "Volcanic", "Arctic"] {
            let file = format!("10-preset-{}.png", p.to_lowercase().replace(' ', "-"));
            go(&|| alpine(Some(&format!("{p} landscape"))), &file, (640, 360), good());
        }
        go(&|| cliff_mapping(Mapping::WorldTop), "10-mapping-top.png", half, good());
        go(&|| cliff_mapping(Mapping::Triplanar), "10-mapping-three.png", half, good());
        go(&meadow, "11-result.png", wide, good());
        go(&|| sun_over_range(SunStyle::Bright), "12-sun-bright.png", half, good());
        go(&|| sun_over_range(SunStyle::Gradient), "12-sun-gradient.png", half, good());
        go(&sea_of_clouds, "12-cloudsea.png", wide, good());
        go(&path_spheres, "13-classic.png", half, RenderSettings { gi: 2, soft_shadows: 16, ..good() });
        let path = |samples| Some(PathSettings { samples, ..Default::default() });
        go(&path_spheres, "13-path.png", half, RenderSettings { path: path(256), denoise: 0.5, ..good() });
        if want("13-denoised.png") {
            // one render gives both: the picture before denoising is kept beside it
            let (w, h) = half;
            let fb = Framebuffer::new(w, h);
            crate::engine::render::render(&path_spheres(), RenderSettings { width: w, height: h, path: path(16), denoise: 0.5, keep_noisy: true, ..good() }, &fb);
            image::save_buffer(out().join("13-denoised.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
            image::save_buffer(out().join("13-noisy.png"), &fb.noisy_rgba8().unwrap(), w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}
