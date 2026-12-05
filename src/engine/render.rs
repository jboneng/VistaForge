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
    /// Progressive: render in passes, each adding samples to every pixel, and show the
    /// picture after each one (see `render_progressive`).
    pub progressive: bool,
    /// With progressive rendering: pixels whose colour has settled get no more passes.
    pub adaptive: bool,
    /// Path traced global illumination instead of the classic kind (`gi` is then not used).
    pub path: Option<PathSettings>,
    /// Denoise the finished picture this hard (0 = not at all, 1 = the most), and keep the
    /// picture as it was before too (in `Framebuffer::noisy`).
    pub denoise: f64,
    pub keep_noisy: bool,
    /// Where this render's passes start in the sequence of random numbers each pixel uses (the
    /// moments of a motion-blurred path-traced frame each take their own share of it).
    pub pass_offset: u32,
}

/// Path tracing's settings (the second global illumination method; see shade/path.rs).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PathSettings {
    /// Samples per pixel: one path each, a pass each.
    pub samples: u32,
    /// The most surfaces a path meets.
    pub bounces: u32,
    /// How much of the flat ambient light to keep (paths find the light bounced round for
    /// real, so 0 is the true picture; a little brings back the classic look).
    pub ambient: f64,
    /// Stop after this many seconds (0 = when all the samples are in).
    pub time_limit: u32,
}

impl Default for PathSettings {
    fn default() -> Self {
        PathSettings { samples: 64, bounces: 8, ambient: 0.0, time_limit: 0 }
    }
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
            progressive: false,
            adaptive: false,
            path: None,
            denoise: 0.0,
            keep_noisy: false,
            pass_offset: 0,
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
    /// Progressive rendering: the pass being rendered (from 1) and how many there are.
    pub pass: AtomicU32,
    pub passes: AtomicU32,
    /// "Stop when good enough": end a progressive render now, keeping the picture as it is
    pub stop: AtomicBool,
    pub millis: AtomicU64,
    /// The picture before denoising, when it was asked to be kept.
    pub noisy: std::sync::Mutex<Option<Vec<u32>>>,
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
            noisy: std::sync::Mutex::new(None),
            pass: AtomicU32::new(0),
            passes: AtomicU32::new(0),
            stop: AtomicBool::new(false),
        }
    }
    pub fn get(&self, x: u32, y: u32) -> u32 {
        self.pixels[(y * self.width + x) as usize].load(Ordering::Relaxed)
    }
    fn set(&self, x: u32, y: u32, v: u32) {
        self.pixels[(y * self.width + x) as usize].store(v, Ordering::Relaxed);
    }
    /// The picture before denoising, as RGBA bytes, when it was kept.
    pub fn noisy_rgba8(&self) -> Option<Vec<u8>> {
        let noisy = self.noisy.lock().ok()?;
        Some(noisy.as_ref()?.iter().flat_map(|&v| [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]).collect())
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

/// A camera ray's colour, by the classic renderer or by path tracing.
fn camera_ray(world: &World, ray: super::math::Ray, rng: &mut Rng) -> shade::Sample {
    if world.path.is_some() {
        shade::trace_path(world, ray, rng)
    } else {
        shade::trace_camera_ray(world, ray, rng)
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
        let hit = camera_ray(world, ray, rng);
        return (settle(world, hit.color), hit.object_id);
    }
    let k = lens_k.max(1);
    let mut sum = Vec3::ZERO;
    let mut id = 255u8;
    for j in 0..k * k {
        let lens = (((j % k) as f64 + rng.next_f64()) / k as f64, ((j / k) as f64 + rng.next_f64()) / k as f64);
        let ray = cam.ray_aimed(&world.aim, u, v, aspect, Some(lens));
        *rays += 1;
        let hit = camera_ray(world, ray, rng);
        sum += settle(world, hit.color);
        if j == 0 {
            id = hit.object_id;
        }
    }
    (sum / (k * k) as f64, id)
}

/// A sample's colour as it goes into the pixel's average: 0..1 classically; path-traced
/// samples may be brighter (up to a cap), so a few bright paths still count in full.
fn settle(world: &World, c: Vec3) -> Vec3 {
    if world.path.is_some() {
        c
    } else {
        c.clamp01()
    }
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
    // path tracing finds soft shadows, bounced light and smooth edges with its own samples,
    // and always renders in passes; caustics it takes from the photons like the classic one
    let s = match s.path {
        Some(p) => {
            world.path = Some(p);
            (world.soft_shadows, world.gi_rays, world.gi_bounces) = (0, 0, 0);
            RenderSettings { progressive: true, antialias: false, gi: 0, ..s }
        }
        None => s,
    };
    if s.caustics > 0 {
        let budget = super::caustics::BUDGETS[(s.caustics as usize).min(3)];
        world.photons = super::caustics::build(&world, budget, &fb.cancel).map(Arc::new);
    }
    let w = s.width;
    let h = s.height;
    let rect = region.map_or((0, 0, w, h), |(a, b, c, d)| (a.min(w), b.min(h), c.min(w), d.min(h)));
    let stopped = if s.progressive {
        render_progressive(&mut world, &s, rect, fb)
    } else {
        render_blocks(&world, &s, rect, fb);
        false
    };
    if s.antialias && !stopped && !fb.cancel.load(Ordering::Relaxed) {
        // the extra rays at edges each gather all of the global illumination's rays
        world.gi_part = (0, 1);
        antialias(&world, &s, rect, fb);
    }
    if s.denoise > 0.0 && !fb.cancel.load(Ordering::Relaxed) {
        denoise_picture(&world, &s, rect, fb);
    }
    let scene = &world;
    // halos and flares belong to the whole picture, so a plop render of one part skips them
    if region.is_none() && !fb.cancel.load(Ordering::Relaxed) {
        super::post::apply(scene, fb);
    }
    fb.millis.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
    fb.finished.store(true, Ordering::Relaxed);
}

/// Denoise a finished picture of `scene` in `fb` with the settings' strength (for pictures put
/// together from several renders, such as the moments of a motion-blurred frame).
pub fn denoise_frame(scene: &Scene, s: &RenderSettings, fb: &Framebuffer) {
    if s.denoise > 0.0 && !fb.cancel.load(Ordering::Relaxed) {
        let world = World::new(scene);
        denoise_picture(&world, s, (0, 0, s.width.min(fb.width), s.height.min(fb.height)), fb);
    }
}

/// The denoiser over the finished picture (only the pixels of `rect` change), keeping the
/// picture as it was too when asked.
fn denoise_picture(world: &World, s: &RenderSettings, (x0, y0, x1, y1): (u32, u32, u32, u32), fb: &Framebuffer) {
    let before: Vec<u32> = fb.pixels.iter().map(|p| p.load(Ordering::Relaxed)).collect();
    let guides = super::denoise::Guides::trace(world, s.width, s.height);
    let mut colour: Vec<Vec3> = before.iter().map(|&p| unpack(p)).collect();
    super::denoise::denoise(&mut colour, &guides, s.denoise.clamp(0.0, 1.0));
    for y in y0..y1 {
        for x in x0..x1 {
            let k = (y * s.width + x) as usize;
            fb.set(x, y, pack(colour[k], (before[k] >> 24) as u8));
        }
    }
    if s.keep_noisy {
        *fb.noisy.lock().unwrap() = Some(before);
    }
}

/// The classic pass: one sample per block, block sizes 16, 8, 4, 2, 1 (each later pass
/// skipping the pixels an earlier one already computed), then all of a pixel's samples at once.
fn render_blocks(scene: &World, s: &RenderSettings, (x0, y0, x1, y1): (u32, u32, u32, u32), fb: &Framebuffer) {
    let n = s.sampling.count();
    let mut block = FIRST_BLOCK;
    let mut first = true;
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
                        let (c, oid) = trace_pixel(scene, &mut rays, s, x as f64 + jx, y as f64 + jy, &mut rng, lens_grid(s.sampling));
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
}

/// The anti-aliasing pass: seven more rays in each pixel that differs from its neighbours.
fn antialias(scene: &World, s: &RenderSettings, (x0, y0, x1, y1): (u32, u32, u32, u32), fb: &Framebuffer) {
    let (w, h) = (s.width, s.height);
    let n = s.sampling.count();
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
                let (c, _) = trace_pixel(scene, &mut rays, s, x as f64 + ox, y as f64 + oy, &mut rng, 1);
                sum += c;
            }
            fb.set(x, y, pack(sum / (first_weight + AA_OFFSETS.len() as f64), (p >> 24) as u8));
        }
        fb.rays.fetch_add(rays, Ordering::Relaxed);
    });
}

/// How many passes progressive rendering shares Classic global illumination's gathered rays
/// over, per level (about 8 to 16 rays a pass).
pub const GI_PASSES: [u32; 4] = [1, 2, 3, 9];
/// Adaptive sampling: a pixel has settled when the uncertainty of its brightness (the
/// standard error of the mean of its passes) is below this...
pub const SETTLED: f64 = 0.0025;
/// ...after at least this many passes.
pub const SETTLE_AFTER: u32 = 4;

/// How many passes a progressive render takes: each of the pixel's samples, times the shares
/// of the gathered rays.
pub fn progressive_passes(s: &RenderSettings) -> u32 {
    match s.path {
        Some(p) => p.samples.max(1),
        None => s.sampling.count() * GI_PASSES[(s.gi as usize).min(3)],
    }
}

/// One pixel's running total in a progressive render.
#[derive(Clone, Copy, Default)]
struct Acc {
    sum: Vec3,
    /// Brightness of each pass, summed, and summed squared (for adaptive sampling).
    lum: f64,
    lum2: f64,
    n: u32,
    id: u8,
    settled: bool,
}

impl Acc {
    fn add(&mut self, c: Vec3, id: u8) {
        if self.n == 0 {
            self.id = id;
        }
        let l = c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722;
        self.sum += c;
        self.lum += l;
        self.lum2 += l * l;
        self.n += 1;
    }
    fn packed(&self) -> u32 {
        pack(self.sum / self.n.max(1) as f64, self.id)
    }
    /// The standard error of the mean brightness.
    fn error(&self) -> f64 {
        let n = self.n.max(1) as f64;
        let mean = self.lum / n;
        ((self.lum2 / n - mean * mean).max(0.0) / n).sqrt()
    }
}

/// The order a progressive render takes a pixel's `count` samples in: a stride near the
/// golden ratio of `count` (sharing no factor with it), so the first few passes already
/// spread over the whole pixel instead of filling its grid row by row.
fn spread(i: u32, count: u32) -> u32 {
    if count <= 2 {
        return i % count.max(1);
    }
    let gcd = |mut a: u32, mut b: u32| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let golden = (count as f64 * 0.618).round() as u32;
    let stride = (0..count).flat_map(|d| [golden + d, golden.saturating_sub(d)]).find(|&s| s > 0 && gcd(s, count) == 1).unwrap_or(1);
    (i * stride) % count
}

/// The random numbers for pass `pass` of pixel (x, y): the same whatever order the passes
/// and the threads run in, so the finished picture doesn't depend on them.
fn pixel_rng(x: u32, y: u32, pass: u32) -> Rng {
    let mut z = (x as u64) | (y as u64) << 24 | (pass as u64) << 48;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    Rng::new(z ^ (z >> 31))
}

/// Progressive rendering: the picture in passes, each giving every pixel one more sample, kept
/// as running totals and shown as the average so far after each pass. Pass p takes the
/// pixel's sample p mod n (of the n the sampling setting asks for), gathering share p div n of
/// the global illumination's rays, so all the passes together take as many rays as the classic
/// render. The first pass fills the picture in blocks first, as the classic render does.
/// Returns true when the render was stopped early ("Stop when good enough").
fn render_progressive(world: &mut World, s: &RenderSettings, (x0, y0, x1, y1): (u32, u32, u32, u32), fb: &Framebuffer) -> bool {
    let w = s.width as usize;
    let n = s.sampling.count();
    let shares = GI_PASSES[(s.gi as usize).min(3)];
    let passes = progressive_passes(s);
    let start = std::time::Instant::now();
    let limit = s.path.map_or(0, |p| p.time_limit);
    fb.passes.store(passes, Ordering::Relaxed);
    let mut acc = vec![Acc::default(); w * s.height as usize];
    let halt = || fb.cancel.load(Ordering::Relaxed) || fb.stop.load(Ordering::Relaxed);
    // a path takes one random point of the pixel and of the lens each pass
    let lens_k = if s.path.is_some() { 1 } else { lens_grid(s.sampling) };
    let sample = |world: &World, rays: &mut u64, x: u32, y: u32, pass: u32| -> (Vec3, u8) {
        let mut rng = pixel_rng(x, y, pass + s.pass_offset);
        let (jx, jy) = if s.path.is_some() {
            if pass + s.pass_offset == 0 { (0.0, 0.0) } else { (rng.next_f64() - 0.5, rng.next_f64() - 0.5) }
        } else if n == 1 {
            (0.0, 0.0)
        } else {
            s.sampling.offset(spread(pass % n, n), &mut rng)
        };
        trace_pixel(world, rays, s, x as f64 + jx, y as f64 + jy, &mut rng, lens_k)
    };
    for pass in 0..passes {
        if halt() {
            break;
        }
        // path tracing's time limit: the passes done so far make the picture
        if limit > 0 && pass > 0 && start.elapsed().as_secs() >= limit as u64 {
            break;
        }
        world.gi_part = (pass / n, shares);
        let world = &*world;
        fb.pass.store(pass + 1, Ordering::Relaxed);
        fb.progress.store(0, Ordering::Relaxed);
        if pass == 0 {
            // blocks of 16, 8, 4, 2 and 1 pixels, so the first look covers the picture at once
            let mut block = FIRST_BLOCK;
            while block >= 1 && !halt() {
                fb.stage.store(block, Ordering::Relaxed);
                let prev = block * 2;
                let first = block == FIRST_BLOCK;
                acc.par_chunks_mut(w).enumerate().skip(y0 as usize).take((y1 - y0) as usize).filter(|(y, _)| *y as u32 % block == 0).for_each(|(y, row)| {
                    if halt() {
                        return;
                    }
                    let y = y as u32;
                    let (mut rays, mut done) = (0u64, 0u64);
                    let mut x = x0.div_ceil(block) * block;
                    while x < x1 {
                        if first || x % prev != 0 || y % prev != 0 {
                            let (c, id) = sample(world, &mut rays, x, y, 0);
                            let a = &mut row[x as usize];
                            a.add(c, id);
                            let v = a.packed();
                            for by in y..(y + block).min(y1) {
                                for bx in x..(x + block).min(x1) {
                                    fb.set(bx, by, v);
                                }
                            }
                        }
                        done += block as u64;
                        x += block;
                    }
                    fb.rays.fetch_add(rays, Ordering::Relaxed);
                    if block == 1 {
                        fb.progress.fetch_add(done, Ordering::Relaxed);
                    }
                });
                if block == 1 {
                    break;
                }
                block /= 2;
            }
            continue;
        }
        fb.stage.store(1, Ordering::Relaxed);
        let adaptive = s.adaptive && pass >= SETTLE_AFTER;
        acc.par_chunks_mut(w).enumerate().skip(y0 as usize).take((y1 - y0) as usize).for_each(|(y, row)| {
            if halt() {
                return;
            }
            let y = y as u32;
            let mut rays = 0u64;
            for x in x0..x1 {
                let a = &mut row[x as usize];
                if a.settled {
                    continue;
                }
                if adaptive && a.error() < SETTLED {
                    a.settled = true;
                    continue;
                }
                let (c, id) = sample(world, &mut rays, x, y, pass);
                a.add(c, id);
                fb.set(x, y, a.packed());
            }
            fb.rays.fetch_add(rays, Ordering::Relaxed);
            fb.progress.fetch_add((x1 - x0) as u64, Ordering::Relaxed);
        });
    }
    world.gi_part = (0, 1);
    fb.stop.load(Ordering::Relaxed) && !fb.cancel.load(Ordering::Relaxed)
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
mod progressive_tests {
    use super::*;

    fn pixels(fb: &Framebuffer) -> Vec<u32> {
        fb.pixels.iter().map(|p| p.load(Ordering::Relaxed) & 0xFFFFFF).collect()
    }

    fn run(scene: &Scene, s: RenderSettings) -> (Vec<u32>, u64) {
        let fb = Framebuffer::new(s.width, s.height);
        render(scene, s, &fb);
        (pixels(&fb), fb.rays.load(Ordering::Relaxed))
    }

    /// Mean difference per channel (0..255) between two pictures.
    fn difference(a: &[u32], b: &[u32]) -> f64 {
        let ch = |v: u32, s: u32| ((v >> s) & 255) as f64;
        let sum: f64 = a.iter().zip(b).map(|(&p, &q)| [0, 8, 16].iter().map(|&s| (ch(p, s) - ch(q, s)).abs()).sum::<f64>()).sum();
        sum / (a.len() * 3) as f64
    }

    #[test]
    fn passes_are_the_samples_times_the_shares_of_the_gathered_rays() {
        let s = |sampling, gi| progressive_passes(&RenderSettings { sampling, gi, ..Default::default() });
        assert_eq!(s(Sampling::One, 0), 1);
        assert_eq!(s(Sampling::Jittered(3), 0), 9);
        assert_eq!(s(Sampling::One, 3), 9);
        assert_eq!(s(Sampling::Grid(2), 2), 12);
    }

    #[test]
    fn with_one_pass_progressive_is_the_classic_picture() {
        let scene = super::super::presets::lake_scene();
        let s = RenderSettings { width: 96, height: 60, ..Default::default() };
        let (classic, _) = run(&scene, s);
        let (progressive, _) = run(&scene, RenderSettings { progressive: true, ..s });
        assert_eq!(classic, progressive);
    }

    #[test]
    fn progressive_global_illumination_matches_the_classic_render() {
        let scene = crate::tutorial_scenes::colour_bleed_room();
        let s = RenderSettings { width: 80, height: 60, gi: 2, antialias: false, ..Default::default() };
        let (classic, classic_rays) = run(&scene, s);
        let (a, rays) = run(&scene, RenderSettings { progressive: true, ..s });
        // the same picture, give or take the noise: both are estimates from the same number
        // of rays (the camera rays counted here; the gathered ones shared over 3 passes)
        let d = difference(&classic, &a);
        assert!(d < 3.0, "progressive differs from classic by {d:.2} per channel");
        assert_eq!(rays, classic_rays * 3);
        // and the same again, whatever order the threads ran in
        let (b, _) = run(&scene, RenderSettings { progressive: true, ..s });
        assert_eq!(a, b);
    }

    #[test]
    fn adaptive_sampling_skips_settled_pixels_and_keeps_the_picture() {
        let scene = super::super::presets::lake_scene();
        let s = RenderSettings { width: 96, height: 60, sampling: Sampling::Jittered(4), antialias: false, progressive: true, ..Default::default() };
        let (full, full_rays) = run(&scene, s);
        let (adaptive, rays) = run(&scene, RenderSettings { adaptive: true, ..s });
        assert!(rays < full_rays * 3 / 4, "adaptive took {rays} rays, all passes {full_rays}");
        let d = difference(&full, &adaptive);
        assert!(d < 1.0, "adaptive differs by {d:.2} per channel");
    }

    #[test]
    fn stopping_keeps_the_picture_so_far() {
        let scene = super::super::presets::lake_scene();
        let s = RenderSettings { width: 96, height: 60, sampling: Sampling::Jittered(3), progressive: true, ..Default::default() };
        let fb = Framebuffer::new(96, 60);
        fb.stop.store(true, Ordering::Relaxed);
        render(&scene, s, &fb);
        assert!(fb.finished.load(Ordering::Relaxed));
        // stopped before the first pass: nothing drawn, and no anti-aliasing pass either
        assert_eq!(fb.rays.load(Ordering::Relaxed), 0);
        assert_eq!(fb.pass.load(Ordering::Relaxed), 0);
    }
}
#[cfg(test)]
mod region_tests {
    use super::*;

    #[test]
    fn a_region_render_matches_the_full_render_inside_it() {
        let scene = super::super::presets::lake_scene();
        let s = RenderSettings { width: 96, height: 60, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() };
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
                render(scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: n, caustics: 0, gi: 0, ..Default::default() }, &fb);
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
                render(scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: n, caustics: 0, gi: 0, ..Default::default() }, &fb);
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
        render(&scene, RenderSettings { width: 32, height: 32, sampling: Sampling::One, antialias: false, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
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
