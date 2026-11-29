//! The GPU renderer: the same ray tracer as the CPU one (shade.rs, geometry.rs, sky.rs and
//! the textures), run as a compute shader through wgpu. It draws into the same framebuffer
//! with the same passes: a quick coarse pass, the full pass, then anti-aliasing of the edges.
//!
//! Features it does not have yet send the render to the CPU; `unsupported` says which. The
//! caustics photons are sent on the CPU (caustics.rs); the GPU gathers them.

mod layout;
mod pack;
#[cfg(test)]
mod scenes;

use super::render::{lens_grid, needs_antialias, pack_pixel, unpack_pixel, Framebuffer, RenderSettings, Sampling, AA_OFFSETS, AA_THRESHOLD};
use super::scene::Scene;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

/// Why a scene renders on the CPU instead: the first feature the GPU renderer lacks. Every
/// feature is on the GPU now; a new one goes here until it is.
pub fn unsupported(_scene: &Scene, _s: &RenderSettings) -> Option<&'static str> {
    None
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    module: wgpu::ShaderModule,
    /// Pipelines built so far, by the features they include (see FEATURES).
    pipelines: Mutex<std::collections::HashMap<u32, wgpu::ComputePipeline>>,
    limits: wgpu::Limits,
    /// The first error the device reported, if any.
    error: Arc<Mutex<Option<String>>>,
}

/// One GPU render at a time.
static BUSY: Mutex<()> = Mutex::new(());

/// The GPU's name, or why there is none (waits while the renderer is being prepared).
#[cfg(test)]
pub fn describe() -> Result<String, String> {
    gpu().map(|g| g.name.clone())
}

/// The GPU's name or why there is none, or None while the renderer is still being prepared.
pub fn status() -> Option<Result<String, String>> {
    NAMED.get().map(|r| r.as_ref().map(|g| g.name.clone()).map_err(|e| e.clone()))
}

/// Prepare the GPU renderer in the background (building it can take half a minute the first
/// time; the GPU's driver keeps it for next time).
pub fn warm_up() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            if let Ok(g) = gpu() {
                let _ = pipeline(g, 0);
            }
        });
    });
}

struct Named {
    gpu: Gpu,
    name: String,
}

impl std::ops::Deref for Named {
    type Target = Gpu;
    fn deref(&self) -> &Gpu {
        &self.gpu
    }
}

static NAMED: OnceLock<Result<Named, String>> = OnceLock::new();

fn gpu() -> Result<&'static Named, String> {
    NAMED.get_or_init(init).as_ref().map_err(|e| e.clone())
}

fn init() -> Result<Named, String> {
    // WGPU_BACKEND (vulkan, dx12, metal) can pick the graphics interface
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    // a separate graphics card before one built into the processor; Vulkan and Metal before
    // DirectX 12, whose driver builds the renderer anew at every start
    let score = |i: &wgpu::AdapterInfo| {
        let kind = match i.device_type {
            wgpu::DeviceType::DiscreteGpu => 30,
            wgpu::DeviceType::IntegratedGpu => 20,
            wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other => 10,
            wgpu::DeviceType::Cpu => return None,
        };
        let api = match i.backend {
            wgpu::Backend::Vulkan | wgpu::Backend::Metal => 2,
            wgpu::Backend::Dx12 => 1,
            _ => return None,
        };
        Some(kind + api)
    };
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()))
        .into_iter()
        .filter_map(|a| score(&a.get_info()).map(|s| (s, a)))
        .max_by_key(|(s, _)| *s)
        .map(|(_, a)| a)
        .ok_or_else(|| "no suitable GPU found".to_string())?;
    let info = adapter.get_info();
    let limits = adapter.limits();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("Vista Forge renderer"), required_limits: limits.clone(), ..Default::default() })).map_err(|e| format!("the GPU could not be opened ({e})"))?;
    let error = Arc::new(Mutex::new(None));
    let e2 = error.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        let mut slot = e2.lock().unwrap_or_else(|p| p.into_inner());
        slot.get_or_insert_with(|| e.to_string());
    }));
    let e3 = error.clone();
    device.set_device_lost_callback(move |_, msg| {
        let mut slot = e3.lock().unwrap_or_else(|p| p.into_inner());
        slot.get_or_insert_with(|| format!("the GPU stopped responding ({msg})"));
    });
    let source = format!("{}\n{}", layout::wgsl(), include_str!("trace.wgsl"));
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("trace.wgsl"), source: wgpu::ShaderSource::Wgsl(source.into()) });
    if let Some(e) = pollster::block_on(scope.pop()) {
        return Err(format!("the GPU renderer could not be built: {e}"));
    }
    Ok(Named { gpu: Gpu { device, queue, module, pipelines: Mutex::new(Default::default()), limits, error }, name: format!("{} ({:?})", info.name, info.backend) })
}

/// The shader's optional features, by bit: a scene's pipeline includes only those it uses,
/// which keeps the program light for the GPU (pack::features says which a scene needs).
pub(super) const FEATURES: [&str; 8] = ["HAS_BRYCE", "HAS_VOLUMES", "HAS_BEAMS", "HAS_PHOTONS", "HAS_BLOBS", "HAS_WAVES", "HAS_PARTICLES", "HAS_DISPERSION"];

/// The pipeline with these features, built the first time it is needed (the GPU's driver
/// keeps what it builds, so later starts are quick).
fn pipeline(g: &Gpu, flags: u32) -> Result<wgpu::ComputePipeline, String> {
    let mut cache = g.pipelines.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(p) = cache.get(&flags) {
        return Ok(p.clone());
    }
    let constants: Vec<(&str, f64)> = FEATURES.iter().enumerate().map(|(k, n)| (*n, if flags & (1 << k) != 0 { 1.0 } else { 0.0 })).collect();
    let scope = g.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let p = g.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("trace"),
        layout: None,
        module: &g.module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
        cache: None,
    });
    if let Some(e) = pollster::block_on(scope.pop()) {
        return Err(format!("the GPU renderer could not be built: {e}"));
    }
    cache.insert(flags, p.clone());
    Ok(p)
}

/// The per-dispatch settings, as the shader's `Params`.
#[derive(Clone, Copy, Default)]
struct Params {
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    rw: u32,
    step: u32,
    start: u32,
    count: u32,
    mode: u32,
    kind: u32,
    grid: u32,
    samples: u32,
    lens_k: u32,
    seed: u32,
    /// Items (camera rays) per pixel.
    per: u32,
    /// 0: start the rays, 1: carry on with the ones saved last time.
    phase: u32,
}

impl Params {
    fn bytes(&self) -> Vec<u8> {
        let a = [self.width, self.height, self.x0, self.y0, self.rw, self.step, self.start, self.count, self.mode, self.kind, self.grid, self.samples, self.lens_k, self.seed, self.per, self.phase];
        a.iter().flat_map(|v| v.to_le_bytes()).collect()
    }
}

/// Most items one dispatch handles, and the time one should take: short enough that the
/// system never thinks the GPU has hung, long enough to keep it busy.
const MAX_BATCH: u32 = 1 << 16;
/// Words of saved work per ray between dispatches (the shader's STATE_STRIDE: 8 + 14 x 17).
const STATE_WORDS: u64 = 8 + 14 * 17;
const TARGET_MS: f64 = 60.0;

/// Render `region` (or all) of the picture on the GPU into `fb`. Err says why it could not
/// (the caller renders on the CPU instead); the picture may then be partly drawn.
pub fn render_region(scene: &Scene, s: &RenderSettings, region: Option<(u32, u32, u32, u32)>, fb: &Framebuffer) -> Result<(), String> {
    // wgpu stops with a panic when the GPU is lost (the system resets a GPU it thinks has
    // hung): the render then goes to the CPU
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render_on_gpu(scene, s, region, fb))).unwrap_or_else(|_| Err("the GPU stopped responding; restart Vista Forge to use it again".into()))
}

fn render_on_gpu(scene: &Scene, s: &RenderSettings, region: Option<(u32, u32, u32, u32)>, fb: &Framebuffer) -> Result<(), String> {
    if let Some(why) = unsupported(scene, s) {
        return Err(format!("{why} on the GPU yet"));
    }
    let g = gpu()?;
    let _busy = BUSY.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(e) = g.error.lock().unwrap_or_else(|p| p.into_inner()).clone() {
        return Err(e);
    }
    let world = super::render::prepare(scene, s, fb);
    if fb.cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let flags = pack::features(&world);
    let words = pack::pack(&world, s.soft_shadows).words;
    drop(world);
    let pipeline = pipeline(g, flags)?;
    let bytes = words.len() as u64 * 4;
    if bytes > g.limits.max_storage_buffer_binding_size as u64 || bytes > g.limits.max_buffer_size {
        return Err(format!("the scene ({} MB) is too big for the GPU's memory", bytes >> 20));
    }
    let dev = &g.device;
    let scope = dev.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    use wgpu::util::DeviceExt;
    let data = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("scene"), contents: &words_bytes(&words), usage: wgpu::BufferUsages::STORAGE });
    drop(words);
    let params = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("params"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let out_size = MAX_BATCH as u64 * 16;
    let out = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("out"), size: out_size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let staging = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("staging"), size: out_size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let (w, h) = (s.width, s.height);
    let (x0, y0, x1, y1) = region.map_or((0, 0, w, h), |(a, b, c, d)| (a.min(w), b.min(h), c.min(w), d.min(h)));
    // the edge pixels for anti-aliasing are known only after the main pass; room for all
    let items = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("items"), size: ((x1 - x0).max(1) as u64 * (y1 - y0).max(1) as u64 * 4).max(4), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let state = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("state"), size: MAX_BATCH as u64 * STATE_WORDS * 4, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
    let remain = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("remain"), size: 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let remain_read = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("remain read"), size: 4, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    if let Some(e) = pollster::block_on(scope.pop()) {
        return Err(format!("the GPU ran out of memory ({e})"));
    }
    let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("trace"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: data.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: params.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: items.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: state.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: remain.as_entire_binding() },
        ],
    });
    let bufs = Bufs { bind, params, out, staging, remain, remain_read };
    let n = s.sampling.count();
    let (kind, grid) = match s.sampling {
        Sampling::One => (0, 1),
        Sampling::Six => (1, 1),
        Sampling::Grid(k) => (2, k),
        Sampling::Jittered(k) => (3, k),
    };
    let base = Params { width: w, height: h, kind, grid, lens_k: lens_grid(s.sampling), ..Default::default() };
    let dof = scene.camera.has_depth_of_field();
    // start small: a heavy scene must never keep the GPU busy long enough for the system to
    // think it has hung
    let mut batch: u32 = 256;
    let mut seed = 1u32;

    // Each GPU item traces one camera ray (a pixel's samples and lens points are separate
    // items, averaged here), so no item takes long even in the heaviest scenes; batches are
    // counted in rays and hold whole pixels.
    let lens_per = if dof { lens_grid(s.sampling).pow(2) } else { 1 };

    // the coarse pass (one sample per 8 x 8 block) and then every pixel
    for step in [8u32, 1] {
        if fb.cancel.load(Ordering::Relaxed) {
            break;
        }
        fb.stage.store(step, Ordering::Relaxed);
        let (cx0, cy0) = (x0.div_ceil(step) * step, y0.div_ceil(step) * step);
        if cx0 >= x1 || cy0 >= y1 {
            continue;
        }
        let rw = (x1 - cx0).div_ceil(step);
        let rh = (y1 - cy0).div_ceil(step);
        let total = rw * rh;
        let samples = if step == 1 { n } else { 1 };
        let per = samples * lens_per;
        let mut start = 0;
        while start < total {
            if fb.cancel.load(Ordering::Relaxed) {
                break;
            }
            let pixels = (batch / per).max(1).min(total - start);
            seed = seed.wrapping_add(1);
            let p = Params { x0: cx0, y0: cy0, rw, step, start: start * per, count: pixels * per, mode: 0, samples, seed, per, ..base };
            let t = std::time::Instant::now();
            let (res, longest) = run(g, &pipeline, &bufs, &p)?;
            batch = next_batch(batch, pixels * per, longest);
            for (i, rays) in res.chunks_exact(4 * per as usize).enumerate() {
                let pix = start + i as u32;
                let (x, y) = (cx0 + (pix % rw) * step, cy0 + (pix / rw) * step);
                let mut c = super::math::Vec3::ZERO;
                for r in rays.chunks_exact(4) {
                    c += super::math::v3(r[0] as f64, r[1] as f64, r[2] as f64);
                }
                let v = pack_pixel(c / per as f64, rays[3] as u8);
                for by in y..(y + step).min(y1) {
                    for bx in x..(x + step).min(x1) {
                        fb.pixels[(by * w + bx) as usize].store(v, Ordering::Relaxed);
                    }
                }
            }
            fb.rays.fetch_add(pixels as u64 * per as u64, Ordering::Relaxed);
            if step == 1 {
                fb.progress.fetch_add(pixels as u64, Ordering::Relaxed);
            }
            start += pixels;
        }
    }

    if s.antialias && !fb.cancel.load(Ordering::Relaxed) {
        fb.stage.store(0, Ordering::Relaxed);
        let snap: Vec<u32> = fb.pixels.iter().map(|p| p.load(Ordering::Relaxed)).collect();
        let at = |x: u32, y: u32| snap[(y * w + x) as usize];
        let mut list = Vec::new();
        for y in y0..y1.min(h.saturating_sub(1)) {
            for x in x0..x1.min(w.saturating_sub(1)) {
                if needs_antialias(at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1), AA_THRESHOLD) {
                    list.push(x | (y << 16));
                }
            }
        }
        if !list.is_empty() {
            g.queue.write_buffer(&items, 0, &words_bytes(&list));
            let first_weight = if dof { (lens_grid(s.sampling).pow(2) * n) as f64 } else { 1.0 };
            let total = list.len() as u32;
            let per = AA_OFFSETS.len() as u32;
            let mut start = 0;
            while start < total {
                if fb.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let pixels = (batch / per).max(1).min(total - start);
                seed = seed.wrapping_add(1);
                let p = Params { start: start * per, count: pixels * per, mode: 1, samples: 1, seed, per, ..base };
                let t = std::time::Instant::now();
                let (res, longest) = run(g, &pipeline, &bufs, &p)?;
                batch = next_batch(batch, pixels * per, longest);
                for (i, rays) in res.chunks_exact(4 * per as usize).enumerate() {
                    let xy = list[(start + i as u32) as usize];
                    let (x, y) = (xy & 0xFFFF, xy >> 16);
                    let p0 = at(x, y);
                    let mut sum = unpack_pixel(p0) * first_weight;
                    for r in rays.chunks_exact(4) {
                        sum += super::math::v3(r[0] as f64, r[1] as f64, r[2] as f64);
                    }
                    fb.pixels[(y * w + x) as usize].store(pack_pixel(sum / (first_weight + per as f64), (p0 >> 24) as u8), Ordering::Relaxed);
                }
                fb.rays.fetch_add(pixels as u64 * per as u64, Ordering::Relaxed);
                start += pixels;
            }
        }
    }
    Ok(())
}

fn words_bytes(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The next batch size, aiming the longest single pass of the GPU at TARGET_MS (a batch
/// may take many passes in all: each takes its rays only a few hits further).
fn next_batch(batch: u32, count: u32, took: std::time::Duration) -> u32 {
    let ms = took.as_secs_f64() * 1000.0;
    if count < batch / 2 {
        return batch;
    }
    let k = (TARGET_MS / ms.max(0.5)).clamp(0.25, 2.0);
    ((batch as f64 * k) as u32).clamp(64, MAX_BATCH)
}

/// The buffers a render's dispatches use.
struct Bufs {
    bind: wgpu::BindGroup,
    params: wgpu::Buffer,
    out: wgpu::Buffer,
    staging: wgpu::Buffer,
    remain: wgpu::Buffer,
    remain_read: wgpu::Buffer,
}

/// Wait for the GPU and read a buffer it wrote.
fn read_back(g: &Gpu, buf: &wgpu::Buffer, size: u64) -> Result<Vec<u8>, String> {
    let slice = buf.slice(0..size);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = g.device.poll(wgpu::PollType::wait_indefinitely());
    if let Some(e) = g.error.lock().unwrap_or_else(|p| p.into_inner()).clone() {
        return Err(e);
    }
    match rx.recv() {
        Ok(Ok(())) => {}
        _ => return Err("the GPU's results could not be read".into()),
    }
    let v = slice.get_mapped_range().map_err(|e| format!("the GPU's results could not be read ({e})"))?.to_vec();
    buf.unmap();
    Ok(v)
}

/// Trace `p.count` rays and read back their results (RGB and id). Each dispatch takes each ray
/// only a few hits further and saves what is left, so no dispatch runs long however heavy
/// the scene; dispatches are repeated until every ray is done.
fn run(g: &Gpu, pipeline: &wgpu::ComputePipeline, b: &Bufs, p: &Params) -> Result<(Vec<f32>, std::time::Duration), String> {
    let mut longest = std::time::Duration::ZERO;
    let mut dispatch = |phase: u32, passes: u32| -> Result<u32, String> {
        let t = std::time::Instant::now();
        g.queue.write_buffer(&b.params, 0, &Params { phase, ..*p }.bytes());
        let mut enc = g.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("trace") });
        for _ in 0..passes {
            enc.clear_buffer(&b.remain, 0, None);
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("trace"), timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &b.bind, &[]);
            pass.dispatch_workgroups(p.count.div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&b.remain, 0, &b.remain_read, 0, 4);
        g.queue.submit(Some(enc.finish()));
        let r = read_back(g, &b.remain_read, 4)?;
        longest = longest.max(t.elapsed() / passes);
        Ok(u32::from_le_bytes([r[0], r[1], r[2], r[3]]))
    };
    let mut left = dispatch(0, 1)?;
    while left > 0 {
        left = dispatch(1, 4)?;
    }
    let size = p.count as u64 * 16;
    let mut enc = g.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("read") });
    enc.copy_buffer_to_buffer(&b.out, 0, &b.staging, 0, size);
    g.queue.submit(Some(enc.finish()));
    let v = read_back(g, &b.staging, size)?;
    Ok((v.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(), longest))
}

#[cfg(test)]
mod look {
    use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};

    /// Development aid: render the sample scenes on the CPU and the GPU (VF_SCENES picks them,
    /// comma separated), save both to VF_POST_OUT and print the times and how far apart they are.
    #[test]
    #[ignore]
    fn gpu_matches_cpu() {
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        let want = std::env::var("VF_SCENES").unwrap_or("synthwave,lake,desert,scifi".into());
        let num = |k: &str, d: u32| std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
        let (w, h) = (num("VF_W", 640), num("VF_H", 360));
        println!("GPU: {:?}", super::describe());
        // the first GPU render also builds the renderer: warm it up
        let warm = Framebuffer::new(8, 8);
        render(&crate::engine::presets::lake_scene(), RenderSettings { width: 8, height: 8, gpu: true, ..Default::default() }, &warm);
        for name in want.split(',') {
            let Some((scene, caustics)) = super::scenes::scene(name) else { continue };
            let mut pics = Vec::new();
            // VF_GPU_ONLY: the GPU picture only (no comparison)
            let only = std::env::var("VF_GPU_ONLY").is_ok();
            for gpu in [false, true] {
                if only && !gpu {
                    continue;
                }
                let fb = Framebuffer::new(w, h);
                let t = std::time::Instant::now();
                render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: num("VF_SOFT", 0), caustics, gpu }, &fb);
                let note = fb.note.lock().unwrap().clone();
                println!("{name} {}: {:.2}s {note}", if gpu { "GPU" } else { "CPU" }, t.elapsed().as_secs_f64());
                let rgba = fb.to_rgba8();
                image::save_buffer(out.join(format!("{name}-{}.png", if gpu { "gpu" } else { "cpu" })), &rgba, w, h, image::ColorType::Rgba8).unwrap();
                pics.push(rgba);
            }
            if only {
                continue;
            }
            let diff: u64 = pics[0].iter().zip(&pics[1]).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as u64).sum();
            let off = pics[0].chunks(4).zip(pics[1].chunks(4)).filter(|(a, b)| (0..3).any(|k| (a[k] as i32 - b[k] as i32).abs() > 24)).count();
            println!("{name}: mean difference {:.2} levels, {:.2}% of pixels differ by more than 24", diff as f64 / (w * h * 3) as f64, 100.0 * off as f64 / (w * h) as f64);
        }
    }
}


#[cfg(test)]
mod support_tests {
    use crate::engine::render::RenderSettings;

    #[test]
    fn every_scene_goes_to_the_gpu() {
        use crate::engine::presets as p;
        let s = RenderSettings { gpu: true, caustics: 2, soft_shadows: 8, ..Default::default() };
        for scene in [p::synthwave_scene(), p::lake_scene(), p::desert_portal_scene(), p::scifi_scene(), crate::engine::showcase::chess_scene(), crate::engine::showcase::reef_scene()] {
            assert_eq!(super::unsupported(&scene, &s), None);
        }
    }
}
