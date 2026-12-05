//! Image driver: progressive block refinement, per-pixel sampling modes and the
//! edge-driven anti-aliasing pass. See MECHANICS.md "Rendering".

use super::geometry::World;
use super::math::{Rng, Vec3};
use super::scene::Scene;
use super::shade;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

/// How many rays each pixel gets in the main pass.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Sampling {
    /// One ray through the pixel corner (mode 0).
    One,
    /// Fixed 6-point pattern on thirds/quarters of the pixel.
    Six,
    /// N x N regular grid.
    Grid(u32),
    /// N x N grid with each sample jittered inside its cell.
    Jittered(u32),
}

impl Sampling {
    pub fn count(self) -> u32 {
        match self {
            Sampling::One => 1,
            Sampling::Six => 6,
            Sampling::Grid(n) | Sampling::Jittered(n) => n * n,
        }
    }
    pub fn label(self) -> String {
        match self {
            Sampling::One => "1 ray".into(),
            Sampling::Six => "6 rays (pattern)".into(),
            Sampling::Grid(n) => format!("{} rays (grid {n}x{n})", n * n),
            Sampling::Jittered(n) => format!("{} rays (jittered {n}x{n})", n * n),
        }
    }
    /// Offset (in pixels, 0..1) of sample `i`.
    pub fn offset(self, i: u32, rng: &mut Rng) -> (f64, f64) {
        match self {
            Sampling::One => (0.0, 0.0),
            Sampling::Six => SIX_PATTERN[(i as usize) % 6],
            Sampling::Grid(n) => {
                let cell = 1.0 / n as f64;
                (((i % n) as f64 + 0.5) * cell, ((i / n) as f64 + 0.5) * cell)
            }
            Sampling::Jittered(n) => {
                let cell = 1.0 / n as f64;
                (
                    ((i % n) as f64 + rng.next_f64()) * cell,
                    ((i / n) as f64 + rng.next_f64()) * cell,
                )
            }
        }
    }
}

/// The fixed six-sample pattern: x in thirds, y in quarters.
pub const SIX_PATTERN: [(f64, f64); 6] = [
    (1.0 / 3.0, 0.25),
    (2.0 / 3.0, 0.25),
    (0.25, 0.5),
    (0.75, 0.5),
    (1.0 / 3.0, 0.75),
    (2.0 / 3.0, 0.75),
];

/// Extra sub-pixel positions used by the anti-aliasing pass.
pub const AA_OFFSETS: [(f64, f64); 7] = [
    (0.5, 0.0),
    (0.25, 0.25),
    (0.75, 0.25),
    (0.0, 0.5),
    (0.5, 0.5),
    (0.25, 0.75),
    (0.75, 0.75),
];

/// Per-channel difference (0..255) above which a pixel is re-sampled.
pub const AA_THRESHOLD: i32 = 20;
/// First block size of the progressive pass.
pub const FIRST_BLOCK: u32 = 16;

#[derive(Clone, Copy, Debug)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    pub sampling: Sampling,
    pub antialias: bool,
    /// Soft shadows: shadow rays per light spread over its size (0 = hard shadows).
    pub soft_shadows: u32,
    /// Caustics: 0 = off, 1..3 = low, medium, high (photon budgets in caustics::BUDGETS).
    pub caustics: u32,
    /// Global illumination: 0 = off, 1..3 = low, medium, high (see `GI_LEVELS`).
    pub gi: u32,
}

/// Global illumination levels: (rays gathered at each surface seen, light bounces).
pub const GI_LEVELS: [(u32, u32); 4] = [(0, 0), (16, 1), (49, 2), (144, 2)];
/// Names of the global illumination levels.
pub const GI_NAMES: [&str; 4] = ["Off", "Low", "Medium", "High"];

impl Default for RenderSettings {
    fn default() -> Self {
        RenderSettings {
            width: 480,
            height: 320,
            sampling: Sampling::One,
            antialias: true,
            soft_shadows: 0,
            caustics: 0,
            gi: 0,
        }
    }
}

/// Shared picture the render thread writes and the UI reads.
pub struct Framebuffer {
    pub width: u32,
    pub height: u32,
    /// 0xAARRGGBB where AA is the object id of the primary hit (255 = sky).
    pub pixels: Vec<AtomicU32>,
    pub stage: AtomicU32,
    pub progress: AtomicU64,
    pub rays: AtomicU64,
    pub cancel: AtomicBool,
    pub finished: AtomicBool,
    pub millis: AtomicU64,
}

impl Framebuffer {
    pub fn new(width: u32, height: u32) -> Framebuffer {
        let n = (width * height) as usize;
        Framebuffer {
            width,
            height,
            pixels: (0..n).map(|_| AtomicU32::new(0)).collect(),
            stage: AtomicU32::new(0),
            progress: AtomicU64::new(0),
            rays: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            millis: AtomicU64::new(0),
        }
    }
    pub fn get(&self, x: u32, y: u32) -> u32 {
        self.pixels[(y * self.width + x) as usize].load(Ordering::Relaxed)
    }
    fn set(&self, x: u32, y: u32, v: u32) {
        self.pixels[(y * self.width + x) as usize].store(v, Ordering::Relaxed);
    }
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for p in &self.pixels {
            let v = p.load(Ordering::Relaxed);
            out.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
        }
        out
    }
}

fn pack(c: Vec3, id: u8) -> u32 {
    let c = c.clamp01();
    let r = (c.x * 255.0 + 0.5) as u32;
    let g = (c.y * 255.0 + 0.5) as u32;
    let b = (c.z * 255.0 + 0.5) as u32;
    ((id as u32) << 24) | (r << 16) | (g << 8) | b
}

/// Lens positions per pixel sample with depth of field: together with the pixel samples,
/// about 16 rays per pixel, in a k x k grid over the lens.
pub fn lens_grid(sampling: Sampling) -> u32 {
    match sampling.count() {
        1 => 4,
        2..=5 => 2,
        _ => 1,
    }
}

/// One sample of a pixel. With depth of field it averages `lens_k` x `lens_k` rays from a
/// jittered grid of points across the lens (the anti-aliasing pass asks for 1: its seven
/// extra rays per pixel each take their own random point on the lens).
/// One sample of the picture at (px, py); `rays` counts the camera rays it took (added to
/// the picture's count a row at a time: every thread adding each ray to one shared number
/// slows them all down).
fn trace_pixel(world: &World, rays: &mut u64, s: &RenderSettings, px: f64, py: f64, rng: &mut Rng, lens_k: u32) -> (Vec3, u8) {
    let u = px / s.width as f64 - 0.5;
    let v = -(py / s.height as f64 - 0.5);
    let aspect = s.width as f64 / s.height as f64;
    let cam = &world.scene.camera;
    if !cam.has_depth_of_field() {
        let ray = cam.ray_aimed(&world.aim, u, v, aspect, None);
        *rays += 1;
        let hit = shade::trace_camera_ray(world, ray, rng);
        return (hit.color.clamp01(), hit.object_id);
    }
    let k = lens_k.max(1);
    let mut sum = Vec3::ZERO;
    let mut id = 255u8;
    for j in 0..k * k {
        let lens = (((j % k) as f64 + rng.next_f64()) / k as f64, ((j / k) as f64 + rng.next_f64()) / k as f64);
        let ray = cam.ray_aimed(&world.aim, u, v, aspect, Some(lens));
        *rays += 1;
        let hit = shade::trace_camera_ray(world, ray, rng);
        sum += hit.color.clamp01();
        if j == 0 {
            id = hit.object_id;
        }
    }
    (sum / (k * k) as f64, id)
}

/// Render the whole picture into `fb`. Runs on the caller's thread (use a worker thread from the UI).
pub fn render(scene: &Scene, s: RenderSettings, fb: &Framebuffer) {
    render_region(scene, s, None, fb)
}

/// Render only the pixels in `region` (x0, y0, x1, y1; the ends excluded) of the picture `s`
/// describes, or all of it for None. The rest of `fb` is left as it is (a quick look at a
/// part of the picture, like Bryce's plop render).
pub fn render_region(scene: &Scene, s: RenderSettings, region: Option<(u32, u32, u32, u32)>, fb: &Framebuffer) {
    let start = std::time::Instant::now();
    let mut world = World::new(scene);
    // how wide one pixel is, for tracing wavy water no finer than the picture shows
    world.pixel = match scene.camera.projection {
        super::camera::Projection::Panorama => std::f64::consts::TAU / s.width.max(1) as f64,
        _ => (scene.camera.fov.clamp(1.0, 360.0).to_radians() / s.width.max(1) as f64 / scene.camera.zoom.0.max(1e-3)).max(1e-6),
    };
    world.soft_shadows = s.soft_shadows;
    (world.gi_rays, world.gi_bounces) = GI_LEVELS[(s.gi as usize).min(3)];
    if s.caustics > 0 {
        let budget = super::caustics::BUDGETS[(s.caustics as usize).min(3)];
        world.photons = super::caustics::build(&world, budget, &fb.cancel).map(Arc::new);
    }
    let scene = &world;
    let w = s.width;
    let h = s.height;
    let (x0, y0, x1, y1) = region.map_or((0, 0, w, h), |(a, b, c, d)| (a.min(w), b.min(h), c.min(w), d.min(h)));
    let n = s.sampling.count();
    // Progressive pass: one sample per block, block sizes 16, 8, 4, 2, 1; each later
    // pass skips the pixels an earlier pass already computed.
    let mut block = FIRST_BLOCK;
    let mut first = true;
    let total = (w as u64) * (h as u64);
    while block >= 1 {
        fb.stage.store(block, Ordering::Relaxed);
        let prev = block * 2;
        (y0..y1).into_par_iter().filter(|y| y % block == 0).for_each(|y| {
            if fb.cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut rng = Rng::new((y as u64) << 20 | block as u64);
            let (mut rays, mut done) = (0u64, 0u64);
            // the first block column at or after the region's left side
            let mut x = x0.div_ceil(block) * block;
            while x < x1 {
                let done_before = !first && x % prev == 0 && y % prev == 0;
                if !done_before {
                    let mut sum = Vec3::ZERO;
                    let mut id = 255u8;
                    let samples = if block == 1 { n } else { 1 };
                    for i in 0..samples {
                        let (jx, jy) = if samples == 1 && n == 1 { (0.0, 0.0) } else { s.sampling.offset(i, &mut rng) };
                        let (c, oid) = trace_pixel(scene, &mut rays, &s, x as f64 + jx, y as f64 + jy, &mut rng, lens_grid(s.sampling));
                        sum += c;
                        if i == 0 {
                            id = oid;
                        }
                    }
                    let v = pack(sum / samples as f64, id);
                    // Fill the block so the coarse preview covers the picture.
                    for by in y..(y + block).min(y1) {
                        for bx in x..(x + block).min(x1) {
                            fb.set(bx, by, v);
                        }
                    }
                    if block == 1 {
                        done += 1;
                    }
                }
                x += block;
            }
            fb.rays.fetch_add(rays, Ordering::Relaxed);
            fb.progress.fetch_add(done, Ordering::Relaxed);
        });
        if fb.cancel.load(Ordering::Relaxed) {
            break;
        }
        first = false;
        if block == 1 {
            break;
        }
        block /= 2;
    }
    let _ = total;

    if s.antialias && !fb.cancel.load(Ordering::Relaxed) {
        fb.stage.store(0, Ordering::Relaxed);
        // Snapshot so the edge test reads first-pass colours only.
        let snap: Vec<u32> = fb.pixels.iter().map(|p| p.load(Ordering::Relaxed)).collect();
        let at = |x: u32, y: u32| snap[(y * w + x) as usize];
        // with depth of field a pixel already holds many lens rays and each extra ray one:
        // weigh them by how many rays they stand for, or the single rays make the blur grainy
        let first_weight = if scene.scene.camera.has_depth_of_field() { (lens_grid(s.sampling).pow(2) * n) as f64 } else { 1.0 };
        (y0..y1.min(h.saturating_sub(1))).into_par_iter().for_each(|y| {
            if fb.cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut rng = Rng::new(0xA11A5 ^ y as u64);
            let mut rays = 0u64;
            for x in x0..x1.min(w.saturating_sub(1)) {
                let p = at(x, y);
                if !needs_antialias(p, at(x + 1, y), at(x, y + 1), at(x + 1, y + 1), AA_THRESHOLD) {
                    continue;
                }
                let mut sum = unpack(p) * first_weight;
                for (ox, oy) in AA_OFFSETS {
                    let (c, _) = trace_pixel(scene, &mut rays, &s, x as f64 + ox, y as f64 + oy, &mut rng, 1);
                    sum += c;
                }
                fb.set(x, y, pack(sum / (first_weight + AA_OFFSETS.len() as f64), (p >> 24) as u8));
            }
            fb.rays.fetch_add(rays, Ordering::Relaxed);
        });
    }
    // halos and flares belong to the whole picture, so a plop render of one part skips them
    if region.is_none() && !fb.cancel.load(Ordering::Relaxed) {
        super::post::apply(scene, fb);
    }
    fb.millis.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
    fb.finished.store(true, Ordering::Relaxed);
}

fn unpack(p: u32) -> Vec3 {
    Vec3 {
        x: ((p >> 16) & 255) as f64 / 255.0,
        y: ((p >> 8) & 255) as f64 / 255.0,
        z: (p & 255) as f64 / 255.0,
    }
}

/// Edge test: any channel of the pixel differing from its right, lower or
/// diagonal neighbour by more than `t`, any pair of those neighbours differing, or a
/// different object id, means the pixel needs more rays.
pub fn needs_antialias(p: u32, right: u32, below: u32, diag: u32, t: i32) -> bool {
    let ch = |v: u32, s: u32| ((v >> s) & 255) as i32;
    for s in [16u32, 0, 8] {
        let a = ch(p, s);
        if (a - ch(below, s)).abs() > t || (a - ch(right, s)).abs() > t || (a - ch(diag, s)).abs() > t {
            return true;
        }
    }
    for s in [16u32, 8, 0] {
        if (ch(right, s) - ch(diag, s)).abs() > t {
            return true;
        }
    }
    let id = p >> 24;
    id != below >> 24 || id != right >> 24 || id != diag >> 24
}

/// Start a render on a background thread.
pub fn spawn(scene: Arc<Scene>, s: RenderSettings) -> Arc<Framebuffer> {
    let fb = Arc::new(Framebuffer::new(s.width, s.height));
    let fb2 = fb.clone();
    std::thread::spawn(move || render(&scene, s, &fb2));
    fb
}

/// Start rendering just `region` of the picture on a background thread.
pub fn spawn_region(scene: Arc<Scene>, s: RenderSettings, region: (u32, u32, u32, u32)) -> Arc<Framebuffer> {
    let fb = Arc::new(Framebuffer::new(s.width, s.height));
    let fb2 = fb.clone();
    std::thread::spawn(move || render_region(&scene, s, Some(region), &fb2));
    fb
}

#[cfg(test)]
mod region_tests {
    use super::*;

    #[test]
    fn a_region_render_matches_the_full_render_inside_it() {
        let scene = super::super::presets::lake_scene();
        let s = RenderSettings { width: 96, height: 60, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0 };
        let full = Framebuffer::new(96, 60);
        render(&scene, s, &full);
        // a region that doesn't start on a block boundary
        let region = (13, 7, 61, 45);
        let part = Framebuffer::new(96, 60);
        render_region(&scene, s, Some(region), &part);
        for y in 0..60 {
            for x in 0..96 {
                let inside = x >= region.0 && x < region.2 && y >= region.1 && y < region.3;
                let (a, b) = (full.pixels[(y * 96 + x) as usize].load(Ordering::Relaxed), part.pixels[(y * 96 + x) as usize].load(Ordering::Relaxed));
                if inside {
                    // anti-aliasing at the region's edge sees untouched neighbours, so compare
                    // the inner part exactly and allow the border to differ
                    let border = x == region.2 - 1 || y == region.3 - 1;
                    if !border {
                        assert_eq!(a & 0xFFFFFF, b & 0xFFFFFF, "pixel {x},{y}");
                    }
                } else {
                    assert_eq!(b, 0, "pixel {x},{y} outside the region was drawn");
                }
            }
        }
    }
}

#[cfg(test)]
mod soft_shadow_look {
    use super::*;

    /// Development aid: `VF_POST_OUT=dir cargo test soft_shadow_look -- --ignored --nocapture`
    /// renders sample scenes with hard and soft shadows and prints the times.
    #[test]
    #[ignore]
    fn soft_shadow_look() {
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let scenes = [("lake", super::super::presets::lake_scene()), ("portal", super::super::presets::desert_portal_scene()), ("citadel", super::super::presets::scifi_scene())];
        for (name, scene) in &scenes {
            for n in [0u32, 8, 16] {
                let (w, h) = (640, 400);
                let fb = Framebuffer::new(w, h);
                let t = std::time::Instant::now();
                render(scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: n, caustics: 0, gi: 0 }, &fb);
                println!("{name} soft {n:>2}: {:.2} s", t.elapsed().as_secs_f64());
                image::save_buffer(dir.join(format!("soft_{name}_{n}.png")), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod soft_shadow_floor {
    use super::*;
    use crate::engine::math::{v3, Vec3};
    use crate::engine::scene::{Material, Object, Shape};

    /// Development aid: shadows on a light floor, by a low sun and (at night) a radial light.
    #[test]
    #[ignore]
    fn soft_shadow_floor() {
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let mut s = crate::engine::presets::lake_scene();
        let white = Material { diffuse_color: v3(0.85, 0.85, 0.82), ambient_color: v3(0.85, 0.85, 0.82), ..Material::default() };
        s.objects = vec![
            Object::new("Floor", Shape::Plane).with_material(white.clone()),
            Object::new("Ball", Shape::Sphere).at(v3(-6.0, 3.0, 0.0)).scaled(Vec3::splat(6.0)).with_material(white.clone()),
            Object::new("Pillar", Shape::Cylinder).at(v3(4.0, 5.0, 2.0)).scaled(v3(2.0, 10.0, 2.0)).with_material(white.clone()),
            Object::new("Box", Shape::Cube).at(v3(1.0, 1.5, -6.0)).scaled(Vec3::splat(3.0)).with_material(white),
        ];
        s.sky.sun_elevation = 30.0;
        s.sky.sun_azimuth = 120.0;
        s.camera.position = v3(0.0, 14.0, -30.0);
        s.camera.look_at(v3(0.0, 2.0, 0.0));
        let mut night = s.clone();
        night.sky.sun_intensity = 0.0;
        night.sky.sun_visible = false;
        night.sky.ambient_intensity = 0.15;
        let mut lamp = crate::engine::presets::create_object("Radial Light", 0);
        lamp.transform.position = v3(-2.0, 14.0, -4.0);
        if let Some(l) = lamp.light.as_mut() {
            l.size = 4.0;
            l.intensity = 1.6;
            l.range = 20.0;
        }
        night.objects.push(lamp);
        for (name, scene) in [("sun", &s), ("lamp", &night)] {
            for n in [0u32, 16] {
                let (w, h) = (640, 400);
                let fb = Framebuffer::new(w, h);
                let t = std::time::Instant::now();
                render(scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: n, caustics: 0, gi: 0 }, &fb);
                println!("{name} soft {n:>2}: {:.2} s", t.elapsed().as_secs_f64());
                image::save_buffer(dir.join(format!("softfloor_{name}_{n}.png")), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod haze_tests {
    use super::*;
    use crate::engine::camera::Camera;
    use crate::engine::math::v3;
    use crate::engine::scene::{Material, Object, Scene, Shape};
    use crate::engine::sky::Sky;

    /// The middle pixel of a far glowing ball seen through thick haze and fog, as (r, g, b).
    fn far_glow(no_haze: bool) -> (u32, u32, u32) {
        let ball = Object::new("Far sun", Shape::Sphere).at(v3(0.0, 20.0, 3000.0)).scaled(Vec3::splat(400.0)).with_material(Material {
            diffuse: 0.0,
            ambient: 0.0,
            glow_color: v3(1.0, 0.2, 0.5),
            glow: 1.0,
            no_haze,
            ..Material::default()
        });
        let sky = Sky { haze: 0.8, haze_color: v3(0.3, 0.8, 0.3), fog_amount: 1.0, fog_height: 200.0, fog_color: v3(0.3, 0.8, 0.3), ..Sky::default() };
        let mut camera = Camera::default();
        camera.position = v3(0.0, 20.0, 0.0);
        camera.look_at(v3(0.0, 20.0, 3000.0));
        let scene = Scene { camera, sky, objects: vec![ball], max_depth: 2, animation: Default::default() };
        let fb = Framebuffer::new(32, 32);
        render(&scene, RenderSettings { width: 32, height: 32, sampling: Sampling::One, antialias: false, soft_shadows: 0, caustics: 0, gi: 0 }, &fb);
        let p = fb.get(16, 16);
        ((p >> 16) & 255, (p >> 8) & 255, p & 255)
    }

    #[test]
    fn a_no_haze_surface_keeps_its_own_colour_far_away() {
        let (r, g, b) = far_glow(true);
        assert_eq!((r, g, b), (255, 51, 128));
        // without the switch, the haze and fog turn it toward their green
        let (r, g, _) = far_glow(false);
        assert!(g > r, "hazed: ({r}, {g})");
    }
}
