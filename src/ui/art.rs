//! Procedural interface art: panel grain, document "papers", and palette icons and
//! thumbnails rendered with our own engine (Bryce's icons are small renders too).

use crate::engine::camera::Camera;
use crate::engine::math::{v3, Vec3};
use crate::engine::noise;
use crate::engine::presets;
use crate::engine::render::{self, Framebuffer, RenderSettings, Sampling};
use crate::engine::scene::{Material, Object, Scene, Shape};
use crate::engine::sky::Sky;
use eframe::egui::{Color32, ColorImage};
use std::sync::Arc;

fn c8(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0) as u8
}

/// Charcoal grain for the palette backgrounds.
pub fn grain(size: usize, base: f64, amount: f64) -> ColorImage {
    let mut px = Vec::with_capacity(size * size);
    for j in 0..size {
        for i in 0..size {
            let p = v3(i as f64 * 0.9, j as f64 * 0.9, 1.7);
            let n = noise::value(p, 2, false) * 0.6 + noise::value(p * 0.12, 2, true) * 0.4;
            let streak = noise::value(v3(i as f64 * 0.05, j as f64 * 1.3, 4.2), 2, true);
            let v = base + (n - 0.5) * amount + (streak - 0.5) * amount * 0.5;
            let g = c8(v);
            px.push(Color32::from_rgb(g, g, c8(v + 0.008)));
        }
    }
    ColorImage::new([size, size], px)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paper {
    Paper,
    StreakPaper,
    Gray,
    Black,
    Grid,
    LegalPad,
    White,
    PaperGrid,
    Grain,
}

impl Paper {
    pub const ALL: [Paper; 9] = [
        Paper::Paper,
        Paper::StreakPaper,
        Paper::Gray,
        Paper::Black,
        Paper::Grid,
        Paper::LegalPad,
        Paper::White,
        Paper::PaperGrid,
        Paper::Grain,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Paper::Paper => "Paper",
            Paper::StreakPaper => "Streak Paper",
            Paper::Gray => "Gray",
            Paper::Black => "Black",
            Paper::Grid => "Grid",
            Paper::LegalPad => "Legal Pad",
            Paper::White => "White",
            Paper::PaperGrid => "Paper Grid",
            Paper::Grain => "Grain",
        }
    }
    /// Is the paper dark (so wireframes should be drawn light)?
    pub fn dark(self) -> bool {
        matches!(self, Paper::Black | Paper::Grid | Paper::Grain)
    }
    pub fn image(self) -> ColorImage {
        let s = 256usize;
        let mut px = Vec::with_capacity(s * s);
        for j in 0..s {
            for i in 0..s {
                let (x, y) = (i as f64, j as f64);
                let fib = noise::value(v3(x * 0.7, y * 0.7, 3.0), 2, false);
                let blot = noise::value(v3(x * 0.04, y * 0.04, 9.0), 2, true);
                let col: Vec3 = match self {
                    Paper::Paper => v3(0.86, 0.86, 0.87) + Vec3::splat((fib - 0.5) * 0.07 + (blot - 0.5) * 0.05),
                    Paper::StreakPaper => {
                        let st = noise::value(v3(x * 0.02, y * 0.9, 5.0), 2, true);
                        v3(0.76, 0.75, 0.72) + Vec3::splat((st - 0.5) * 0.12 + (fib - 0.5) * 0.04)
                    }
                    Paper::Gray => v3(0.52, 0.52, 0.53),
                    Paper::Black => v3(0.04, 0.04, 0.05),
                    Paper::Grid => {
                        let line = (i % 32 == 0 || j % 32 == 0) as u8 as f64;
                        v3(0.09, 0.1, 0.12) + v3(0.08, 0.12, 0.16) * line
                    }
                    Paper::LegalPad => {
                        let line = (j % 24 == 0) as u8 as f64;
                        let margin = (i == 40 || i == 43) as u8 as f64;
                        v3(0.98, 0.95, 0.62) * (1.0 - line * 0.25) - v3(0.0, 0.25, 0.5) * line * 0.0 + v3(0.0, 0.0, 0.25) * line
                            - v3(0.0, 0.5, 0.5) * margin * 0.6
                    }
                    Paper::White => v3(0.97, 0.97, 0.96),
                    Paper::PaperGrid => {
                        let line = (i % 16 == 0 || j % 16 == 0) as u8 as f64;
                        v3(0.82, 0.8, 0.75) + Vec3::splat((fib - 0.5) * 0.04) - v3(0.2, 0.12, 0.0) * line
                    }
                    Paper::Grain => v3(0.2, 0.2, 0.21) + Vec3::splat((fib - 0.5) * 0.12 + (blot - 0.5) * 0.08),
                };
                px.push(Color32::from_rgb(c8(col.x), c8(col.y), c8(col.z)));
            }
        }
        ColorImage::new([s, s], px)
    }
}

fn to_image(fb: &Framebuffer) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([fb.width as usize, fb.height as usize], &fb.to_rgba8())
}

/// Render a scene now (small pictures only).
pub fn render_now(scene: &Scene, w: u32, h: u32) -> ColorImage {
    let fb = Framebuffer::new(w, h);
    render::render(scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
    to_image(&fb)
}

/// Start a small render in the background.
pub fn render_async(scene: Scene, w: u32, h: u32, aa: bool) -> Arc<Framebuffer> {
    render::spawn(Arc::new(scene), RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: aa, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() })
}

/// The picture for the screen, box-filtered down to at most `max_w` pixels wide.
pub fn display_image(fb: &Framebuffer, max_w: u32) -> ColorImage {
    if fb.width <= max_w {
        return to_image(fb);
    }
    let step = fb.width.div_ceil(max_w) as usize;
    let (w, h) = (fb.width as usize / step, fb.height as usize / step);
    let fw = fb.width as usize;
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
            for dy in 0..step {
                for dx in 0..step {
                    let v = fb.pixels[(y * step + dy) * fw + x * step + dx].load(std::sync::atomic::Ordering::Relaxed);
                    r += (v >> 16) & 255;
                    g += (v >> 8) & 255;
                    b += v & 255;
                }
            }
            let n = (step * step) as u32;
            px.push(Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8));
        }
    }
    ColorImage::new([w.max(1), h.max(1)], px)
}

#[allow(dead_code)]
pub fn image_of(fb: &Framebuffer) -> ColorImage {
    to_image(fb)
}

/// Picture with the sky made transparent (object id 255 in the alpha byte), for icons.
fn cutout(fb: &Framebuffer) -> ColorImage {
    let mut px = Vec::with_capacity(fb.pixels.len());
    for p in &fb.pixels {
        let v = p.load(std::sync::atomic::Ordering::Relaxed);
        let a = if (v >> 24) == 255 { 0 } else { 255 };
        px.push(Color32::from_rgba_unmultiplied((v >> 16) as u8, (v >> 8) as u8, v as u8, a));
    }
    ColorImage::new([fb.width as usize, fb.height as usize], px)
}

fn render_cutout(scene: &Scene, w: u32, h: u32) -> ColorImage {
    let fb = Framebuffer::new(w, h);
    render::render(scene, RenderSettings { width: w, height: h, sampling: Sampling::Grid(2), antialias: false, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
    cutout(&fb)
}

fn icon_sky() -> Sky {
    Sky {
        atmosphere: false,
        flat_color: v3(0.9, 0.9, 0.92),
        sun_azimuth: 215.0,
        sun_elevation: 48.0,
        sun_intensity: 1.15,
        ambient_intensity: 0.75,
        ambient_color: v3(0.6, 0.6, 0.65),
        shadow_intensity: 0.0,
        cloud_shadows: false,
        haze: 0.0,
        sky_light: false,
        ..Sky::default()
    }
}

/// Glossy plastic in the palette's blue (or the lights' yellow).
fn glossy(c: Vec3) -> Material {
    Material {
        diffuse_color: c,
        ambient_color: c,
        diffuse: 0.85,
        ambient: 0.45,
        specular: 0.9,
        specular_exponent: 45.0,
        reflection: 0.12,
        ..Material::default()
    }
}

pub const ICON_BLUE: Vec3 = v3(0.1, 0.2, 0.85);

/// The view-control picture: a little tray with a terrain and blue primitives.
pub fn view_tray(w: u32, h: u32) -> ColorImage {
    let tray = Object::new("tray", Shape::Cube).at(v3(0.0, -0.3, 0.0)).scaled(v3(10.0, 0.6, 10.0)).with_material(glossy(v3(0.82, 0.82, 0.86)));
    let mut hf = crate::engine::terrain::HeightField::generate(48, crate::engine::terrain::TerrainStyle::Ridges, 9);
    hf.gradient = crate::engine::terrain::bake_gradient(&[(0.0, v3(0.55, 0.55, 0.58)), (1.0, v3(0.97, 0.97, 0.99))]);
    let terrain = Object::new("t", Shape::Terrain(Box::new(hf))).scaled(v3(6.0, 4.5, 6.0));
    let cube = Object::new("c", Shape::Cube).at(v3(-3.8, 0.7, -3.8)).scaled(Vec3::splat(1.4)).with_material(glossy(ICON_BLUE));
    let ball = Object::new("s", Shape::Sphere).at(v3(3.8, 0.7, -3.8)).scaled(Vec3::splat(1.4)).with_material(glossy(ICON_BLUE));
    let cone = Object::new("k", Shape::Cone).at(v3(-3.8, 0.8, 3.8)).scaled(Vec3::splat(1.4)).with_material(glossy(ICON_BLUE));
    let mut cam = Camera::default();
    cam.fov = 38.0;
    cam.position = v3(0.0, 13.0, -17.0);
    cam.look_at(v3(0.0, 0.5, 0.0));
    let scene = Scene { camera: cam, sky: icon_sky(), objects: vec![tray, terrain, cube, ball, cone], max_depth: 2, animation: Default::default() };
    render_cutout(&scene, w, h)
}

/// The six Sky & Fog thumbnails: sky mode, shadows, fog, haze, cloud height, cloud cover.
pub fn sky_thumb_scene(sky: &Sky, which: usize) -> Scene {
    let mut objects = vec![Object::new("Ground", Shape::Plane).with_material(Material {
        diffuse_color: v3(0.55, 0.5, 0.4),
        ambient_color: v3(0.55, 0.5, 0.4),
        ..Material::default()
    })];
    let mut cam = Camera::default();
    cam.fov = 70.0;
    match which {
        1 => {
            objects.push(Object::new("Ball", Shape::Sphere).at(v3(0.0, 2.0, 0.0)).scaled(Vec3::splat(4.0)).with_material(glossy(v3(0.78, 0.76, 0.72))));
            cam.position = v3(0.0, 9.0, -9.0);
            cam.look_at(v3(0.0, 0.5, 1.0));
        }
        2 | 3 => {
            let mut hf = crate::engine::terrain::HeightField::generate(48, crate::engine::terrain::TerrainStyle::Mountains, 4);
            hf.use_gradient = true;
            objects.push(Object::new("Hills", Shape::Terrain(Box::new(hf))).at(v3(0.0, 0.0, if which == 2 { 40.0 } else { 260.0 })).scaled(if which == 2 { v3(80.0, 10.0, 40.0) } else { v3(500.0, 70.0, 200.0) }));
            cam.position = v3(0.0, 2.5, -10.0);
            cam.look_at(v3(0.0, 3.0, 40.0));
        }
        4 => {
            cam.position = v3(0.0, 2.0, 0.0);
            cam.rotation = v3(-22.0, 0.0, 0.0);
        }
        5 => {
            cam.position = v3(0.0, 2.0, 0.0);
            cam.rotation = v3(-55.0, 0.0, 0.0);
        }
        _ => {
            cam.position = v3(0.0, 3.0, -10.0);
            cam.rotation = v3(-12.0, sky.sun_azimuth + 180.0, 0.0);
        }
    }
    Scene { camera: cam, sky: sky.clone(), objects, max_depth: 2, animation: Default::default() }
}

/// Scene for the material preview ball.
pub fn material_scene(m: &Material) -> Scene {
    let mut floor = Object::new("Floor", Shape::Plane).at(v3(0.0, -1.0, 0.0));
    floor.material = Material {
        texture: Some(crate::engine::texture::Texture::new(
            "Checks",
            vec![crate::engine::texture::Component {
                basis: crate::engine::noise::Basis::Waves,
                dim: 2,
                octaves: 0,
                frequency: Vec3::splat(std::f64::consts::PI),
                low: 0.24,
                high: 0.26,
                color_a: v3(0.85, 0.85, 0.85),
                color_b: v3(0.3, 0.3, 0.32),
                ..Default::default()
            }],
            crate::engine::texture::Blend::Average,
            crate::engine::texture::Mapping::WorldTop,
            1.0,
        )),
        tex_diffuse: true,
        tex_ambient: true,
        ..Material::default()
    };
    let ball = Object::new("Ball", Shape::Sphere).scaled(Vec3::splat(2.0)).with_material(m.clone());
    preview_with(floor, ball)
}

/// The material preview on `shape` instead of a ball, in the shape's own axes (so pictures lie
/// as they will on the object). Flat shapes are tipped up toward the camera; an endless plane
/// shows on the ball.
pub fn material_scene_on(m: &Material, shape: &Shape) -> Scene {
    let mut scene = material_scene(m);
    let o = match shape {
        Shape::Plane => return scene,
        Shape::Disc | Shape::Square => Object::new("Shape", shape.clone()).rotated(v3(-65.0, 0.0, 0.0)).scaled(Vec3::splat(1.6)),
        Shape::Terrain(_) => Object::new("Shape", shape.clone()).at(v3(0.0, -1.0, 0.0)).scaled(v3(3.0, 1.4, 3.0)),
        Shape::Cube => Object::new("Shape", shape.clone()).rotated(v3(0.0, 30.0, 0.0)).scaled(Vec3::splat(1.5)),
        _ => Object::new("Shape", shape.clone()).scaled(Vec3::splat(2.0)),
    };
    scene.objects[1] = o.with_material(m.clone());
    scene
}

fn preview_with(floor: Object, ball: Object) -> Scene {
    let mut cam = Camera::default();
    cam.fov = 45.0;
    cam.position = v3(0.0, 1.2, -4.6);
    cam.look_at(v3(0.0, -0.1, 0.0));
    let sky = Sky { haze: 0.1, ..Sky::default() };
    Scene { camera: cam, sky, objects: vec![floor, ball], max_depth: 4, animation: Default::default() }
}

/// Scene for the water editor's preview: the water plane at height 0 under the scene's own
/// sky, seen from just above the waves, looking across the wind toward the horizon.
pub fn water_scene(o: &Object, sky: &Sky) -> Scene {
    let mut w = o.clone();
    w.transform.position = Vec3::ZERO;
    w.transform.rotation = Vec3::ZERO;
    let (height, dir) = w.waves.as_ref().map_or((0.0, 0.0), |v| (v.height, v.direction));
    let mut cam = Camera::default();
    cam.fov = 60.0;
    // just above the crests, so the nearer swells break the horizon
    cam.position = v3(0.0, height * 0.55 + 0.4, 0.0);
    let look = (dir + 60.0).to_radians();
    cam.look_at(cam.position + v3(look.sin(), -0.06, look.cos()));
    let sky = Sky { cloud_shadows: false, ..sky.clone() };
    Scene { camera: cam, sky, objects: vec![w], max_depth: 3, animation: Default::default() }
}

/// Scene for the particle editor's preview: the emitter alone over a plain floor, under the
/// scene's own sky, framed on where its particles actually are.
pub fn particles_scene(o: &Object, sky: &Sky) -> Scene {
    let floor = Object::new("Floor", Shape::Plane).at(v3(0.0, o.transform.position.y.min(0.0) - 0.01, 0.0)).with_material(Material {
        diffuse_color: v3(0.35, 0.36, 0.4),
        ambient_color: v3(0.35, 0.36, 0.4),
        ..Material::default()
    });
    let mut s = Scene { camera: Camera::default(), sky: Sky { cloud_shadows: false, ..sky.clone() }, objects: vec![floor, o.clone()], max_depth: 3, animation: Default::default() };
    let world = crate::engine::geometry::World::new(&s);
    let bounds = world.prepared(1).and_then(|p| p.particles.as_ref().and_then(|f| f.bounds()).or(p.aabb.map(|b| (b.min, b.max))));
    drop(world);
    let (lo, hi) = bounds.unwrap_or((o.transform.position - Vec3::ONE, o.transform.position + Vec3::ONE));
    let centre = (lo + hi) * 0.5;
    let size = (hi - lo).length().max(0.5);
    s.camera.fov = 50.0;
    s.camera.position = centre + v3(0.0, size * 0.1, -size * 0.72);
    s.camera.look_at(centre);
    s
}

/// Scene for the Tree Lab's preview: the tree alone on a grassy floor under the scene's
/// sky, seen whole from a little below its middle height.
pub fn tree_scene(o: &Object, sky: &Sky) -> Scene {
    let mut t = o.clone();
    t.transform.rotation = Vec3::ZERO;
    t.transform.position = v3(0.0, t.transform.scale.y * 0.5, 0.0);
    let floor = Object::new("Floor", Shape::Plane).with_material(Material { diffuse_color: v3(0.36, 0.44, 0.27), ambient_color: v3(0.36, 0.44, 0.27), ..Material::default() });
    let size = t.transform.scale.x.max(t.transform.scale.y).max(t.transform.scale.z).max(0.1);
    let mut cam = Camera::default();
    cam.fov = 45.0;
    cam.position = v3(0.0, t.transform.scale.y * 0.4, -size * 1.45);
    cam.look_at(v3(0.0, t.transform.scale.y * 0.5, 0.0));
    Scene { camera: cam, sky: Sky { cloud_shadows: false, ..sky.clone() }, objects: vec![floor, t], max_depth: 2, animation: Default::default() }
}

/// Scene for a shape lab's preview: the object alone on a pale floor, seen from the front
/// and a little above, lit from the upper left; `turn` walks the camera round it and `tilt`
/// raises it (degrees).
pub fn shape_scene(o: &Object, turn: f64, tilt: f64) -> Scene {
    let mut t = o.clone();
    t.transform.rotation = Vec3::ZERO;
    t.transform.position = v3(0.0, t.transform.scale.y * 0.5, 0.0);
    let floor = Object::new("Floor", Shape::Plane).with_material(Material { diffuse_color: v3(0.78, 0.78, 0.8), ambient_color: v3(0.78, 0.78, 0.8), reflection: 0.1, ..Material::default() });
    let size = t.transform.scale.x.max(t.transform.scale.y).max(t.transform.scale.z).max(0.1);
    let mut cam = Camera::default();
    cam.fov = 40.0;
    let centre = v3(0.0, t.transform.scale.y * 0.5, 0.0);
    // the starting view, about 15 degrees round and 16 up, then turned and raised from there
    let (yaw, pitch) = ((-9.5 + turn).to_radians(), (15.5 + tilt).to_radians());
    let dist = size * 2.25;
    cam.position = centre + v3(dist * pitch.cos() * yaw.sin(), dist * pitch.sin(), -dist * pitch.cos() * yaw.cos());
    cam.look_at(centre);
    let sky = Sky { sun_azimuth: 220.0, sun_elevation: 45.0, cloud_shadows: false, haze: 0.0, ..Sky::default() };
    Scene { camera: cam, sky, objects: vec![floor, t], max_depth: 3, animation: Default::default() }
}

/// Scene for the terrain editor's 3D preview.
pub fn terrain_scene(o: &Object) -> Scene {
    let mut t = o.clone();
    t.transform.position = Vec3::ZERO;
    t.transform.rotation = Vec3::ZERO;
    t.transform.scale = v3(20.0, 20.0 * (o.transform.scale.y / o.transform.scale.x.max(1e-6)).clamp(0.05, 2.0), 20.0);
    let mut cam = Camera::default();
    cam.fov = 45.0;
    cam.position = v3(0.0, 22.0, -30.0);
    cam.look_at(v3(0.0, 2.0, 0.0));
    let sky = Sky { haze: 0.05, cloud_shadows: false, ..Sky::default() };
    Scene { camera: cam, sky, objects: vec![t], max_depth: 2, animation: Default::default() }
}

/// The Landscape Lab's preview: the object at its real size (texture sizes are in metres) and
/// unturned, seen from above and to the side, under the scene's own sky (rules that follow the
/// sun see the real sun), with less haze, no fog and no cloud shadows.
pub fn landscape_scene(o: &Object, sky: &Sky) -> Scene {
    let mut t = o.clone();
    t.transform.position = Vec3::ZERO;
    t.transform.rotation = Vec3::ZERO;
    let s = t.transform.scale;
    let across = s.x.max(s.z).max(1e-3);
    let mut cam = Camera::default();
    cam.fov = 45.0;
    cam.position = v3(-0.25 * across, s.y * 0.6 + 0.55 * across, -0.95 * across);
    cam.look_at(v3(0.0, s.y * 0.3, 0.0));
    let mut sky = sky.clone();
    sky.haze = sky.haze.min(0.1);
    sky.fog_amount = 0.0;
    sky.cloud_shadows = false;
    Scene { camera: cam, sky, objects: vec![t], max_depth: 2, animation: Default::default() }
}

/// The mountain every landscape material's thumbnail is shown on, so they compare: built
/// once (eroded, with its shape maps) and shared.
fn thumb_mountain() -> &'static Object {
    static MOUNTAIN: std::sync::OnceLock<Object> = std::sync::OnceLock::new();
    MOUNTAIN.get_or_init(|| {
        let mut hf = crate::engine::terrain::HeightField::generate(192, crate::engine::terrain::TerrainStyle::Mountains, 5);
        hf.erode_water(1.0, 3);
        let _ = hf.maps();
        Object::new("Mountain", Shape::Terrain(Box::new(hf))).scaled(v3(400.0, 110.0, 400.0))
    })
}

/// A landscape material's thumbnail scene: the shared mountain wearing it.
pub fn landscape_thumb_scene(m: &Material) -> Scene {
    let mut o = thumb_mountain().clone();
    o.material = m.clone();
    let sky = Sky { sun_elevation: 35.0, ..Sky::default() };
    landscape_scene(&o, &sky)
}

// ---------- Create palette icons: studio look ----------

/// The studio the icons are lit in: a soft grey-blue dome for reflections (never seen: the
/// background is cut away), a key light from the upper left and soft self-shadows.
fn studio_sky() -> Sky {
    let mut s = Sky {
        atmosphere: true,
        mode: crate::engine::sky::SkyMode::Custom,
        dome_color: v3(0.42, 0.52, 0.72),
        horizon_color: v3(0.96, 0.96, 0.98),
        horizon_spread: 1.6,
        sun_azimuth: 205.0,
        sun_elevation: 45.0,
        sun_intensity: 1.05,
        sun_color: v3(1.0, 0.98, 0.94),
        sun_visible: false,
        glow_exponent: 400.0,
        ambient_color: v3(0.62, 0.66, 0.76),
        ambient_intensity: 0.6,
        shadow_intensity: 0.4,
        sky_light: true,
        cloud_shadows: false,
        haze: 0.0,
        fog_amount: 0.0,
        ..Sky::default()
    };
    s.cumulus.enabled = false;
    s.stratus.enabled = false;
    s
}

/// Glazed porcelain: a clean colour with a soft highlight and a reflective sheen at the edges.
fn porcelain(c: Vec3) -> Material {
    Material {
        diffuse_color: c,
        ambient_color: c,
        diffuse: 0.88,
        ambient: 0.32,
        specular: 0.75,
        specular_exponent: 70.0,
        reflection: 0.06,
        fresnel: true,
        ..Material::default()
    }
}

pub const STUDIO_BLUE: Vec3 = v3(0.2, 0.44, 0.98);
pub const STUDIO_GOLD: Vec3 = v3(1.0, 0.74, 0.16);

/// The object an icon shows for a Create kind: shapes in blue porcelain, lights as glowing
/// gold shapes, planes and terrains as small slabs of their own material.
fn icon_object(kind: &str) -> Object {
    let mut o = presets::create_object(kind, 0);
    o.transform.position = Vec3::ZERO;
    if let Some(l) = &o.light {
        o.shape = match l.kind {
            crate::engine::scene::LightKind::Spot { .. } => Shape::Cone,
            crate::engine::scene::LightKind::Square | crate::engine::scene::LightKind::Pyramid { .. } => Shape::Pyramid,
            crate::engine::scene::LightKind::Parallel => Shape::Cylinder,
            _ => Shape::Sphere,
        };
        o.light = None;
        o.material = Material { glow_color: v3(1.0, 0.8, 0.35), glow: 0.35, ..porcelain(STUDIO_GOLD) };
        if matches!(o.shape, Shape::Cylinder) {
            o.transform.scale = v3(4.0, 1.6, 4.0);
        }
        return o;
    }
    if matches!(o.shape, Shape::Plane) {
        let mut m = o.material.clone();
        match kind {
            "Cloud Plane" => {
                // white puffs on a sky-blue tile
                use crate::engine::texture::{Blend, Component, Mapping, Texture};
                let puffs = Component { basis: crate::engine::noise::Basis::Smooth, octaves: 3, color_a: v3(0.36, 0.56, 0.9), color_b: v3(0.97, 0.97, 1.0), low: 0.35, high: 0.75, ..Component::default() };
                m = presets::material("Plain white");
                m.texture = Some(Texture::new("Icon clouds", vec![puffs], Blend::Average, Mapping::WorldTop, 0.9));
                m.tex_diffuse = true;
                m.tex_ambient = true;
                m.ambient = 0.3;
                m.diffuse = 0.7;
            }
            "Water Plane" => {
                m.transparency = 0.0;
                m.diffuse_color = v3(0.12, 0.38, 0.75);
                m.ambient_color = v3(0.12, 0.38, 0.75);
                m.diffuse = 0.75;
                m.ambient = 0.35;
                m.reflection = 0.35;
                m.fresnel = true;
                m.specular = 0.8;
                m.specular_exponent = 120.0;
            }
            _ => {}
        }
        // its texture made small enough to show on a little tile
        if let Some(t) = m.texture.as_mut() {
            t.scale = t.scale.min(if kind == "Ground Plane" { 0.6 } else { 2.5 });
        }
        // a thick tile, so the plane reads as a slab of its material
        return Object::new("tile", Shape::Cube).scaled(v3(5.0, 0.7, 5.0)).with_material(m);
    }
    match &mut o.shape {
        Shape::Terrain(hf) => {
            if kind == "Symmetrical Lattice" {
                hf.use_gradient = false;
                o.material = porcelain(STUDIO_BLUE);
            } else if kind == "Terrain" {
                hf.gradient = crate::engine::terrain::bake_gradient(&[(0.0, v3(0.36, 0.4, 0.3)), (0.45, v3(0.52, 0.5, 0.44)), (0.75, v3(0.78, 0.77, 0.75)), (1.0, v3(0.98, 0.98, 1.0))]);
            }
        }
        _ => {
            // stones keep their rock; everything else is porcelain
            if kind != "Stone" {
                o.material = porcelain(STUDIO_BLUE);
            }
        }
    }
    o
}

/// A camera looking at `o` from the upper left front, placed and panned so the object fills
/// the same share of every icon.
fn framed_camera(o: &Object, aspect: f64) -> Camera {
    let scene = Scene { camera: Camera::default(), sky: Sky::default(), objects: vec![o.clone()], max_depth: 1, animation: Default::default() };
    let world = crate::engine::geometry::World::new(&scene);
    let b = world.prepared(0).and_then(|p| p.aabb);
    let (lo, hi) = b.map_or((Vec3::splat(-1.0), Vec3::ONE), |b| (b.min, b.max));
    let centre = (lo + hi) * 0.5;
    let corners: Vec<Vec3> = (0..8).map(|i| v3(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })).collect();
    let mut cam = Camera::default();
    cam.fov = 30.0;
    let dir = v3(0.62, 0.58, -1.0).normalized();
    let mut dist = (hi - lo).length().max(0.1) * 2.0;
    // a few rounds: move in or out until the object spans the target share, then centre it
    for _ in 0..4 {
        cam.pan = (0.0, 0.0);
        cam.position = centre + dir * dist;
        cam.look_at(centre);
        let (mut ul, mut uh, mut vl, mut vh) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for c in &corners {
            if let Some((u, v)) = cam.project(*c, aspect) {
                ul = ul.min(u);
                uh = uh.max(u);
                vl = vl.min(v);
                vh = vh.max(v);
            }
        }
        if !ul.is_finite() {
            break;
        }
        let fill = ((uh - ul) / 0.9).max((vh - vl) / 0.84);
        cam.pan = (-(ul + uh) * 0.5, -(vl + vh) * 0.5);
        dist *= fill;
    }
    // then by the outline itself, from a quick small render (a box is bigger than a ball)
    let (mw, mh) = (96u32, (96.0 / aspect).round().max(8.0) as u32);
    for _ in 0..3 {
        let fb = Framebuffer::new(mw, mh);
        let probe = Scene { camera: cam.clone(), sky: Sky { atmosphere: false, ..Sky::default() }, objects: vec![o.clone()], max_depth: 1, animation: Default::default() };
        render::render(&probe, RenderSettings { width: mw, height: mh, sampling: Sampling::One, antialias: false, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        let (mut xl, mut xh, mut yl, mut yh) = (u32::MAX, 0, u32::MAX, 0);
        for y in 0..mh {
            for x in 0..mw {
                if fb.get(x, y) >> 24 != 255 {
                    xl = xl.min(x);
                    xh = xh.max(x);
                    yl = yl.min(y);
                    yh = yh.max(y);
                }
            }
        }
        if xl > xh {
            break;
        }
        // picture coordinates of the outline, as the camera sees them without its pan
        let (u0, u1) = (xl as f64 / mw as f64 - 0.5, (xh + 1) as f64 / mw as f64 - 0.5);
        let (v0, v1) = (0.5 - (yh + 1) as f64 / mh as f64, 0.5 - yl as f64 / mh as f64);
        let fill = ((u1 - u0) / 0.9).max((v1 - v0) / 0.84);
        cam.pan = (cam.pan.0 - (u0 + u1) * 0.5, cam.pan.1 - (v0 + v1) * 0.5);
        // closer or farther; the pan shrinks or grows with the picture
        cam.position = centre + (cam.position - centre) * fill;
        cam.pan = (cam.pan.0 / fill, cam.pan.1 / fill);
    }
    cam
}

/// A Create-palette icon: the object in a little studio, on a transparent background with a
/// soft shadow.
pub fn create_icon(kind: &str, w: u32, h: u32) -> Option<ColorImage> {
    const SS: u32 = 3;
    let o = icon_object(kind);
    let (rw, rh) = (w * SS, h * SS);
    let cam = framed_camera(&o, rw as f64 / rh as f64);
    // a cool rim light from behind, for a bright edge against the shelf
    let behind = Vec3::ZERO - (cam.position - Vec3::ZERO) * 1.4 + v3(0.0, 18.0, 0.0);
    let mut rim = Object::new("rim", Shape::Sphere).at(behind);
    rim.light = Some(crate::engine::scene::Light { kind: crate::engine::scene::LightKind::Point, color: v3(0.85, 0.9, 1.0), intensity: 0.55, falloff: 0, range: 10.0, edge: 0.0, cast_shadows: false, visible: false, beam: 0.0, size: 1.0, gel: None });
    let scene = Scene { camera: cam, sky: studio_sky(), objects: vec![o, rim], max_depth: 3, animation: Default::default() };
    let fb = Framebuffer::new(rw, rh);
    render::render(&scene, RenderSettings { width: rw, height: rh, sampling: Sampling::Grid(2), antialias: true, soft_shadows: 4, caustics: 0, gi: 0, ..Default::default() }, &fb);
    // down to size, averaging colour by coverage, so the cut-out edge is smooth
    let mut rgba = vec![[0f32; 4]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let v = fb.get(x * SS + sx, y * SS + sy);
                    if (v >> 24) == 255 {
                        continue;
                    }
                    acc[0] += ((v >> 16) & 255) as f32;
                    acc[1] += ((v >> 8) & 255) as f32;
                    acc[2] += (v & 255) as f32;
                    acc[3] += 1.0;
                }
            }
            rgba[(y * w + x) as usize] = acc;
        }
    }
    let n = (SS * SS) as f32;
    let (wi, hi) = (w as i32, h as i32);
    // keep only the main shape: the biggest patch of covered pixels (a grazing ray can leave
    // a speck beside an edge)
    {
        let mut label = vec![0u32; (w * h) as usize];
        let mut sizes = vec![0usize];
        for start in 0..(w * h) as usize {
            if rgba[start][3] <= 0.0 || label[start] != 0 {
                continue;
            }
            let id = sizes.len() as u32;
            let mut stack = vec![start];
            label[start] = id;
            let mut count = 0;
            while let Some(i) = stack.pop() {
                count += 1;
                let (x, y) = ((i as i32) % wi, (i as i32) / wi);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && nx < wi && ny < hi {
                        let j = (ny * wi + nx) as usize;
                        if rgba[j][3] > 0.0 && label[j] == 0 {
                            label[j] = id;
                            stack.push(j);
                        }
                    }
                }
            }
            sizes.push(count);
        }
        let biggest = sizes.iter().enumerate().skip(1).max_by_key(|(_, s)| **s).map_or(0, |(k, _)| k as u32);
        let big = sizes.get(biggest as usize).copied().unwrap_or(0);
        for (i, a) in rgba.iter_mut().enumerate() {
            // small patches go; sizeable separate parts of one shape stay
            if label[i] != 0 && label[i] != biggest && sizes[label[i] as usize] * 20 < big {
                *a = [0.0; 4];
            }
        }
    }
    // a soft shadow: the coverage blurred, moved down a little, under the object
    let cover: Vec<f32> = rgba.iter().map(|a| a[3] / n).collect();
    let blur = |src: &[f32], r: i32, horiz: bool| -> Vec<f32> {
        let mut out = vec![0f32; src.len()];
        for y in 0..hi {
            for x in 0..wi {
                let mut s = 0.0;
                for k in -r..=r {
                    let (xx, yy) = if horiz { (x + k, y) } else { (x, y + k) };
                    if xx >= 0 && yy >= 0 && xx < wi && yy < hi {
                        s += src[(yy * wi + xx) as usize];
                    }
                }
                out[(y * wi + x) as usize] = s / (2 * r + 1) as f32;
            }
        }
        out
    };
    let r = (wi / 26).max(1);
    let soft = blur(&blur(&blur(&blur(&cover, r, true), r, false), r, true), r, false);
    let (dx, dy) = ((wi / 40).max(1), (hi / 18).max(1));
    let mut px = Vec::with_capacity((w * h) as usize);
    for y in 0..hi {
        for x in 0..wi {
            let a = rgba[(y * wi + x) as usize];
            let c = a[3] / n;
            let (sx, sy) = (x - dx, y - dy);
            let sh = if sx >= 0 && sy >= 0 { soft[(sy * wi + sx) as usize] * 0.38 } else { 0.0 };
            // the object over its shadow
            let alpha = c + sh * (1.0 - c);
            let col = if a[3] > 0.0 { [a[0] / a[3], a[1] / a[3], a[2] / a[3]] } else { [0.0; 3] };
            let mix = |k: usize| if alpha > 0.0 { (col[k] * c + 12.0 * sh * (1.0 - c)) / alpha } else { 0.0 };
            px.push(Color32::from_rgba_unmultiplied(mix(0) as u8, mix(1) as u8, mix(2) as u8, (alpha * 255.0).round() as u8));
        }
    }
    Some(ColorImage::new([w as usize, h as usize], px))
}

#[cfg(test)]
mod icon_sheet {
    /// Development aid: the Create icons on the palette's shelf grey, saved to
    /// VF_POST_OUT/icons.png (and eleven of them enlarged to icons-zoom.png).
    #[test]
    #[ignore]
    fn icon_sheet() {
        use crate::engine::presets::CREATE_KINDS;
        let (w, h) = (80u32, 72u32);
        let cols = CREATE_KINDS.len() as u32;
        let sheet_w = cols * w;
        let mut out = vec![[214u8, 216, 222, 255]; (sheet_w * h * 2) as usize];
        let t = std::time::Instant::now();
        for (k, kind) in CREATE_KINDS.iter().enumerate() {
            for (row, img) in [super::create_icon(kind, w, h)].into_iter().enumerate() {
                let Some(img) = img else { continue };
                for y in 0..h {
                    for x in 0..w {
                        let [r, g, b, a] = img.pixels[(y * w + x) as usize].to_srgba_unmultiplied();
                        let o = &mut out[((row as u32 * h + y) * sheet_w + k as u32 * w + x) as usize];
                        let af = a as f32 / 255.0;
                        for (c, v) in [r, g, b].into_iter().enumerate() {
                            o[c] = (v as f32 * af + o[c] as f32 * (1.0 - af)) as u8;
                        }
                    }
                }
            }
        }
        println!("{} icons in {:.1}s", CREATE_KINDS.len() * 2, t.elapsed().as_secs_f64());
        let flat: Vec<u8> = out.into_iter().flatten().collect();
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(dir.join("icons.png"), &flat, sheet_w, h * 2, image::ColorType::Rgba8).unwrap();
        // eleven of them from VF_FROM (0), twice the size, both rows
        let from: u32 = std::env::var("VF_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let (cw, ch) = (11 * w, h * 2);
        let mut zoom = Vec::with_capacity((cw * ch * 16) as usize);
        for y in 0..ch * 2 {
            for x in 0..cw * 2 {
                let i = ((y / 2) * sheet_w + from * w + x / 2) as usize * 4;
                zoom.extend_from_slice(&flat[i..i + 4]);
            }
        }
        image::save_buffer(dir.join("icons-zoom.png"), &zoom, cw * 2, ch * 2, image::ColorType::Rgba8).unwrap();
    }
}
