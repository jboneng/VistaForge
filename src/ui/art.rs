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
    render::render(scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gpu: false }, &fb);
    to_image(&fb)
}

/// Start a small render in the background.
pub fn render_async(scene: Scene, w: u32, h: u32, aa: bool) -> Arc<Framebuffer> {
    render::spawn(Arc::new(scene), RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: aa, soft_shadows: 0, caustics: 0, gpu: false })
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
    render::render(scene, RenderSettings { width: w, height: h, sampling: Sampling::Grid(2), antialias: false, soft_shadows: 0, caustics: 0, gpu: false }, &fb);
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
pub const ICON_YELLOW: Vec3 = v3(0.98, 0.8, 0.12);

/// Render a Create-palette icon of `kind` on a transparent background.
pub fn create_icon(kind: &str, w: u32, h: u32) -> Option<ColorImage> {
    let mut o = presets::create_object(kind, 0);
    let mut cam = Camera::default();
    o.transform.position = Vec3::ZERO;
    if let Some(l) = &o.light {
        // lights are shown as glossy yellow shapes
        o.shape = match l.kind {
            crate::engine::scene::LightKind::Spot { .. } => Shape::Cone,
            crate::engine::scene::LightKind::Square => Shape::Pyramid,
            crate::engine::scene::LightKind::Parallel => Shape::Cylinder,
            _ => Shape::Sphere,
        };
        o.light = None;
        o.material = glossy(ICON_YELLOW);
        if matches!(o.shape, Shape::Cylinder) {
            o.transform.scale = v3(4.0, 1.6, 4.0);
        }
    } else if matches!(o.shape, Shape::Plane) {
        // plane icons are tiles of their material, seen from above
        let m = o.material.clone();
        o = Object::new("tile", Shape::Square).scaled(v3(5.0, 1.0, 5.0)).with_material(m);
        if kind == "Cloud Plane" {
            o.material = presets::material("Plain white");
            o.material.texture = presets::create_object("Cloud Plane", 0).material.texture;
            o.material.tex_diffuse = true;
            o.material.tex_ambient = true;
            o.material.transparency = 0.0;
            o.material.ambient = 0.6;
        }
        if kind == "Water Plane" {
            o.material.transparency = 0.0;
            o.material.diffuse_color = v3(0.25, 0.45, 0.9);
            o.material.ambient_color = v3(0.25, 0.45, 0.9);
            o.material.diffuse = 0.8;
            o.material.ambient = 0.4;
            o.material.reflection = 0.2;
            o.material.bump = 0.4;
        }
        cam.fov = 40.0;
        cam.position = v3(0.0, 9.0, -6.5);
        cam.look_at(Vec3::ZERO);
        let scene = Scene { camera: cam, sky: icon_sky(), objects: vec![o], max_depth: 2 };
        return Some(render_cutout(&scene, w, h));
    } else if let Shape::Terrain(hf) = &mut o.shape {
        if kind == "Symmetrical Lattice" {
            hf.use_gradient = false;
            o.material = glossy(ICON_BLUE);
        } else if kind == "Terrain" {
            hf.gradient = crate::engine::terrain::bake_gradient(&[(0.0, v3(0.45, 0.45, 0.47)), (0.6, v3(0.7, 0.7, 0.72)), (1.0, v3(0.97, 0.97, 0.99))]);
        }
    } else {
        o.material = glossy(ICON_BLUE);
    }
    let s = o.transform.scale;
    let r = (s.x * s.x + s.y * s.y + s.z * s.z).sqrt() * 0.5;
    let centre = match o.shape {
        Shape::Terrain(ref hf) if !hf.symmetric => v3(0.0, s.y * 0.35, 0.0),
        _ => Vec3::ZERO,
    };
    cam.fov = 40.0;
    let dir = v3(0.55, 0.6, -1.0).normalized();
    cam.position = centre + dir * (r * 2.25);
    cam.look_at(centre);
    let scene = Scene { camera: cam, sky: icon_sky(), objects: vec![o], max_depth: 3 };
    Some(render_cutout(&scene, w, h))
}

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
    let scene = Scene { camera: cam, sky: icon_sky(), objects: vec![tray, terrain, cube, ball, cone], max_depth: 2 };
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
    Scene { camera: cam, sky: sky.clone(), objects, max_depth: 2 }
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
    let mut cam = Camera::default();
    cam.fov = 45.0;
    cam.position = v3(0.0, 1.2, -4.6);
    cam.look_at(v3(0.0, -0.1, 0.0));
    let sky = Sky { haze: 0.1, ..Sky::default() };
    Scene { camera: cam, sky, objects: vec![floor, ball], max_depth: 4 }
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
    Scene { camera: cam, sky, objects: vec![w], max_depth: 3 }
}

/// Scene for the particle editor's preview: the emitter alone over a plain floor, under the
/// scene's own sky, framed on where its particles actually are.
pub fn particles_scene(o: &Object, sky: &Sky) -> Scene {
    let floor = Object::new("Floor", Shape::Plane).at(v3(0.0, o.transform.position.y.min(0.0) - 0.01, 0.0)).with_material(Material {
        diffuse_color: v3(0.35, 0.36, 0.4),
        ambient_color: v3(0.35, 0.36, 0.4),
        ..Material::default()
    });
    let mut s = Scene { camera: Camera::default(), sky: Sky { cloud_shadows: false, ..sky.clone() }, objects: vec![floor, o.clone()], max_depth: 3 };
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
    Scene { camera: cam, sky: Sky { cloud_shadows: false, ..sky.clone() }, objects: vec![floor, t], max_depth: 2 }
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
    Scene { camera: cam, sky, objects: vec![floor, t], max_depth: 3 }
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
    Scene { camera: cam, sky, objects: vec![t], max_depth: 2 }
}
