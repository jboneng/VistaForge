//! Picture maps for materials: colour, bump, normal, specular, reflection, transparency,
//! glow and environment maps read from image files (PNG, JPEG, WebP, TIFF, BMP, TGA, GIF,
//! QOI, Radiance HDR and OpenEXR), plus a few pictures made in code ("builtin:" names).
//!
//! Pictures are loaded once and shared by every render through a cache keyed by path.

use super::math::{v3, Vec3};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// File extensions the picture maps accept.
pub const IMAGE_EXTENSIONS: [&str; 13] = ["png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp", "tga", "gif", "qoi", "hdr", "exr", "ppm"];

/// Pictures made in code, usable without any file.
pub const BUILTIN: [(&str, &str); 6] = [
    ("builtin:neon-grid", "Neon grid (magenta)"),
    ("builtin:neon-grid-cyan", "Neon grid (cyan)"),
    ("builtin:sunset-gradient", "Sunset gradient"),
    ("builtin:checker", "Checkerboard"),
    ("builtin:scanlines", "Scanlines"),
    ("builtin:bricks", "Bricks (bump)"),
];

/// Pictures made for lights to shine through (gels): blinds, windows, leaves and more.
pub const GELS: [(&str, &str); 6] = [
    ("builtin:gel-blinds", "Venetian blinds"),
    ("builtin:gel-window", "Window panes"),
    ("builtin:gel-leaves", "Leaves (dappled)"),
    ("builtin:gel-stained-glass", "Stained glass"),
    ("builtin:gel-ripples", "Water ripples"),
    ("builtin:gel-stars", "Stars"),
];

/// A repeatable random number for a cell (0..1).
fn hash01(a: u32, b: u32) -> f64 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ 0x27D4_EB2F;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFF_FFFF) as f64 / 0x100_0000 as f64
}

/// Distance between two points of a picture that repeats (so the gel tiles without seams).
fn wrap_dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    let dx = (a.0 - b.0).abs();
    let dy = (a.1 - b.1).abs();
    dx.min(1.0 - dx).hypot(dy.min(1.0 - dy))
}

enum Pixels {
    /// 8-bit pictures, RGBA, values as stored (sRGB-encoded, which is what the renderer shows).
    Ldr(Vec<u8>),
    /// High dynamic range pictures (HDR, EXR, 16/32-bit), RGBA, values can exceed 1.
    Hdr(Vec<f32>),
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    px: Pixels,
}

impl Picture {
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.rem_euclid(self.width as i64) as usize;
        let y = y.rem_euclid(self.height as i64) as usize;
        let i = (y * self.width as usize + x) * 4;
        match &self.px {
            Pixels::Ldr(p) => {
                let c = &p[i..i + 4];
                [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
            }
            Pixels::Hdr(p) => [p[i], p[i + 1], p[i + 2], p[i + 3]],
        }
    }

    /// Bilinear sample, repeating. `v` grows upward (v = 0 is the bottom row).
    pub fn sample(&self, u: f64, v: f64) -> [f32; 4] {
        let x = u * self.width as f64 - 0.5;
        let y = (1.0 - v) * self.height as f64 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let a = self.texel(x0, y0);
        let b = self.texel(x0 + 1, y0);
        let c = self.texel(x0, y0 + 1);
        let d = self.texel(x0 + 1, y0 + 1);
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bot = c[k] + (d[k] - c[k]) * fx;
            top + (bot - top) * fy
        })
    }

    /// Picture for the user interface (8-bit RGBA, at most `max` pixels on a side).
    pub fn thumbnail(&self, max: u32) -> (u32, u32, Vec<u8>) {
        let s = (self.width.max(self.height) as f64 / max as f64).max(1.0);
        let w = ((self.width as f64 / s) as u32).max(1);
        let h = ((self.height as f64 / s) as u32).max(1);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let c = self.texel((x as f64 * s) as i64, (y as f64 * s) as i64);
                for k in 0..4 {
                    out.push((c[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                }
            }
        }
        (w, h, out)
    }
}

/// One cache entry: filled once, by the first thread that asks for the picture.
type Entry = Arc<OnceLock<Option<Arc<Picture>>>>;
type Cache = Mutex<HashMap<String, Entry>>;
static CACHE: OnceLock<Cache> = OnceLock::new();

/// The picture at `path` (a file or a "builtin:" name), loaded on first use.
///
/// The render threads all ask for a new picture at the same moment; only the first one
/// reads the file and the others wait for it. (Each reading it on its own took several
/// times the picture's memory per thread, and big 8K pictures crashed the program.)
pub fn picture(path: &str) -> Option<Arc<Picture>> {
    let cache = CACHE.get_or_init(Default::default);
    let entry: Entry = {
        let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
        c.entry(path.to_string()).or_default().clone()
    };
    entry.get_or_init(|| load(path).map(Arc::new)).clone()
}

/// Counts the pictures that left the cache (reloaded, or old frames of a moving picture let
/// go): the threads' own lists below start again whenever it moves.
static LEFT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The pictures one thread looked up last: (path, frame of a GIF or NO_FRAME, picture).
struct Near {
    left: u64,
    list: Vec<(String, usize, Arc<Picture>)>,
}

const NO_FRAME: usize = usize::MAX;

thread_local! {
    /// A render reads its pictures millions of times, from every thread: each thread keeps
    /// the ones it used in a list of its own, so reading one takes no lock and counts no
    /// reference.
    static NEAR: std::cell::RefCell<Near> = const { std::cell::RefCell::new(Near { left: 0, list: Vec::new() }) };
}

/// Use the picture `path` (frame `frame` of it, for a GIF) through this thread's own list;
/// `find` gets it from the shared cache the first time. `f` must not look up pictures.
fn near<R>(path: &str, frame: usize, find: impl FnOnce() -> Option<Arc<Picture>>, f: impl FnOnce(&Picture) -> R) -> Option<R> {
    NEAR.with(|n| {
        let mut n = n.borrow_mut();
        // read before looking in the cache: a picture leaving meanwhile empties the list next time
        let left = LEFT.load(std::sync::atomic::Ordering::Acquire);
        if n.left != left || n.list.len() > 64 {
            n.list.clear();
            n.left = left;
        }
        let k = match n.list.iter().position(|e| e.1 == frame && e.0 == path) {
            Some(k) => k,
            None => {
                n.list.push((path.to_string(), frame, find()?));
                n.list.len() - 1
            }
        };
        Some(f(&n.list[k].2))
    })
}

/// Use the picture at `path` without taking it out of the cache: what a render does for
/// every sample (see `picture`).
pub fn with_picture<R>(path: &str, f: impl FnOnce(&Picture) -> R) -> Option<R> {
    near(path, NO_FRAME, || picture(path), f)
}

/// How many frames of moving pictures stay loaded at once; older ones are let go (and read
/// again if needed), so a long clip never fills the memory.
const CLIP_FRAMES_KEPT: usize = 96;

/// The frames of moving pictures loaded now, oldest first.
static CLIP_ORDER: OnceLock<Mutex<std::collections::VecDeque<String>>> = OnceLock::new();

/// A frame of a moving picture: a file or "gif:<k>:<path>". Loaded like any picture, but only
/// the most recently loaded frames are kept.
pub fn clip_picture(key: &str) -> Option<Arc<Picture>> {
    // a frame of an animated GIF: its frames are decoded once and kept with the GIF
    if let Some(rest) = key.strip_prefix("gif:") {
        let (k, file) = rest.split_once(':')?;
        return gif_frames(file)?.get(k.parse::<usize>().ok()?).cloned();
    }
    let cache = CACHE.get_or_init(Default::default);
    let (entry, new) = {
        let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
        let new = !c.contains_key(key);
        (c.entry(key.to_string()).or_default().clone(), new)
    };
    if new {
        let order = CLIP_ORDER.get_or_init(Default::default);
        let mut o = order.lock().unwrap_or_else(|e| e.into_inner());
        o.push_back(key.to_string());
        while o.len() > CLIP_FRAMES_KEPT {
            if let Some(old) = o.pop_front() {
                // pictures still in use by a render stay alive until it lets go of them
                cache.lock().unwrap_or_else(|e| e.into_inner()).remove(&old);
                LEFT.fetch_add(1, std::sync::atomic::Ordering::Release);
            }
        }
    }
    entry.get_or_init(|| load(key).map(Arc::new)).clone()
}

/// The decoded frames of animated GIFs, by path (read once each).
static GIFS: OnceLock<Mutex<HashMap<String, Arc<Vec<Arc<Picture>>>>>> = OnceLock::new();

fn gif_frames(path: &str) -> Option<Arc<Vec<Arc<Picture>>>> {
    let gifs = GIFS.get_or_init(Default::default);
    if let Some(f) = gifs.lock().ok()?.get(path) {
        return Some(f.clone());
    }
    use image::AnimationDecoder;
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let frames = image::codecs::gif::GifDecoder::new(file).ok()?.into_frames().collect_frames().ok()?;
    let pics: Vec<Arc<Picture>> = frames
        .into_iter()
        .map(|f| {
            let b = f.into_buffer();
            Arc::new(Picture { width: b.width(), height: b.height(), px: Pixels::Ldr(b.into_raw()) })
        })
        .collect();
    let pics = Arc::new(pics);
    gifs.lock().ok()?.insert(path.to_string(), pics.clone());
    Some(pics)
}

/// An animated GIF's frame count and frames a second (from its first frame's delay); None for
/// a GIF of one frame or a file that isn't a GIF.
pub fn gif_info(path: &str) -> Option<(u32, f64)> {
    use image::AnimationDecoder;
    if !path.to_ascii_lowercase().ends_with(".gif") {
        return None;
    }
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let frames = image::codecs::gif::GifDecoder::new(file).ok()?.into_frames();
    let mut n = 0u32;
    let mut first_ms = None;
    for f in frames {
        let f = f.ok()?;
        if first_ms.is_none() {
            let (num, den) = f.delay().numer_denom_ms();
            first_ms = Some(num as f64 / den.max(1) as f64);
        }
        n += 1;
    }
    let ms = first_ms.unwrap_or(100.0);
    (n > 1).then(|| (n, if ms > 0.0 { (1000.0 / ms).clamp(1.0, 60.0) } else { 10.0 }))
}

/// The numbered picture sequence a file belongs to: `shot_0001.png` and its siblings
/// `shot_0002.png`... in the same folder, in number order. None unless there are at least two.
pub fn sequence_of(path: &str) -> Option<Vec<String>> {
    let p = std::path::Path::new(path);
    let dir = p.parent()?;
    let ext = p.extension()?.to_string_lossy().to_ascii_lowercase();
    let stem = p.file_stem()?.to_string_lossy().into_owned();
    let digits = stem.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let prefix = &stem[..stem.len() - digits];
    let mut found: Vec<(u64, String)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let q = e.path();
            if q.extension()?.to_string_lossy().to_ascii_lowercase() != ext {
                return None;
            }
            let s = q.file_stem()?.to_string_lossy().into_owned();
            let num = s.strip_prefix(prefix)?;
            if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some((num.parse().ok()?, q.to_string_lossy().into_owned()))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    (found.len() >= 2).then(|| found.into_iter().map(|f| f.1).collect())
}

/// Forget a cached picture so the next use reads the file again.
pub fn reload(path: &str) {
    if let Some(c) = CACHE.get() {
        if let Ok(mut c) = c.lock() {
            c.remove(path);
            LEFT.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
    }
}

/// Why a picture can't be used, or None when it loads.
pub fn check(path: &str) -> Option<String> {
    if path.starts_with("builtin:") {
        return builtin(path.trim_start_matches("builtin:")).is_none().then(|| format!("unknown built-in picture {path}"));
    }
    match image::ImageReader::open(path).and_then(|r| r.with_guessed_format()) {
        Err(e) => Some(format!("can't open {path}: {e}")),
        Ok(r) => r.decode().err().map(|e| format!("can't read {path}: {e}")),
    }
}

fn load(path: &str) -> Option<Picture> {
    if let Some(name) = path.strip_prefix("builtin:") {
        return builtin(name);
    }
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let (width, height) = (img.width(), img.height());
    if width == 0 || height == 0 {
        return None;
    }
    use image::DynamicImage as D;
    let px = match img {
        D::ImageRgb32F(_) | D::ImageRgba32F(_) | D::ImageRgb16(_) | D::ImageRgba16(_) | D::ImageLuma16(_) | D::ImageLumaA16(_) => {
            Pixels::Hdr(img.into_rgba32f().into_raw())
        }
        other => Pixels::Ldr(other.into_rgba8().into_raw()),
    };
    Some(Picture { width, height, px })
}

fn make(w: u32, h: u32, f: impl Fn(f64, f64) -> [f32; 4]) -> Picture {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = f((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64);
            px.extend((0..4).map(|k| (c[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
        }
    }
    Picture { width: w, height: h, px: Pixels::Ldr(px) }
}

/// Glowing lines on black, one grid cell per picture, soft falloff around each line.
fn neon_grid(c: [f32; 3]) -> Picture {
    make(256, 256, move |u, v| {
        let d = (u.min(1.0 - u)).min(v.min(1.0 - v)) * 256.0;
        let core = (-(d * d) / 3.0).exp();
        let glow = (-d / 9.0).exp() * 0.45;
        let k = (core + glow).min(1.0) as f32;
        let white = core as f32 * 0.55;
        [k * c[0] + white, k * c[1] + white, k * c[2] + white, 1.0]
    })
}

fn builtin(name: &str) -> Option<Picture> {
    Some(match name {
        // glowing magenta lines on black, one cell per picture, soft falloff around each line
        "neon-grid" => neon_grid([1.0, 0.16, 0.86]),
        "neon-grid-cyan" => neon_grid([0.1, 0.85, 1.0]),
        // yellow at the top through orange to hot pink at the bottom
        "sunset-gradient" => make(8, 256, |_, v| {
            let stops = [(0.0, v3(1.0, 0.93, 0.35)), (0.45, v3(1.0, 0.55, 0.2)), (0.75, v3(1.0, 0.22, 0.45)), (1.0, v3(0.85, 0.1, 0.65))];
            let mut c = stops[0].1;
            for w in stops.windows(2) {
                if v >= w[0].0 && v <= w[1].0 {
                    c = w[0].1.lerp(w[1].1, (v - w[0].0) / (w[1].0 - w[0].0));
                }
            }
            [c.x as f32, c.y as f32, c.z as f32, 1.0]
        }),
        "checker" => make(256, 256, |u, v| {
            let k = if ((u * 8.0) as i32 + (v * 8.0) as i32) % 2 == 0 { 0.9 } else { 0.15 };
            [k, k, k, 1.0]
        }),
        "scanlines" => make(4, 64, |_, v| {
            let k = if ((v * 32.0) as i32) % 2 == 0 { 1.0 } else { 0.0 };
            [k, k, k, 1.0]
        }),
        // height map: raised bricks with dark mortar lines
        // gels: what a light shines through (white lets the light through, black stops it)
        "gel-blinds" => make(8, 256, |_, v| {
            let f = (v * 10.0).fract();
            let k = (((f - 0.62).abs() - 0.18) * 30.0).clamp(0.0, 1.0) as f32;
            [k, k, k, 1.0]
        }),
        "gel-window" => make(256, 256, |u, v| {
            // two by three panes, with a frame
            let bar = |x: f64, n: f64| {
                let f = (x * n).fract();
                f.min(1.0 - f) * 2.0 / n
            };
            let d = bar(u, 2.0).min(bar(v, 3.0));
            let k = ((d - 0.018) * 400.0).clamp(0.0, 1.0) as f32;
            [k, k, k, 1.0]
        }),
        "gel-leaves" => {
            let leaves: Vec<((f64, f64), f64)> = (0..260).map(|k| ((hash01(k, 1), hash01(k, 2)), 0.02 + 0.05 * hash01(k, 3))).collect();
            make(256, 256, move |u, v| {
                let covered: f64 = leaves.iter().map(|&(c, r)| ((r - wrap_dist((u, v), c)) * 120.0).clamp(0.0, 1.0)).fold(0.0, f64::max);
                let k = (1.0 - covered * 0.94) as f32;
                [k * 0.97, k, k * 0.86, 1.0]
            })
        }
        "gel-stained-glass" => {
            let cells: Vec<(f64, f64)> = (0..36).map(|k| (hash01(k, 11), hash01(k, 12))).collect();
            let colours: [[f32; 3]; 6] = [[0.95, 0.15, 0.12], [0.15, 0.35, 0.95], [0.98, 0.8, 0.15], [0.15, 0.75, 0.3], [0.6, 0.2, 0.85], [0.95, 0.5, 0.1]];
            make(256, 256, move |u, v| {
                let mut d: Vec<(f64, usize)> = cells.iter().enumerate().map(|(k, &c)| (wrap_dist((u, v), c), k)).collect();
                d.sort_by(|a, b| a.0.total_cmp(&b.0));
                // dark lead between the panes
                let lead = ((d[1].0 - d[0].0) * 90.0 - 0.6).clamp(0.0, 1.0) as f32;
                let c = colours[d[0].1 % colours.len()];
                [c[0] * lead, c[1] * lead, c[2] * lead, 1.0]
            })
        }
        "gel-ripples" => make(256, 256, |u, v| {
            // bright wavering lines, like sunlight through a rippled water surface
            let t = std::f64::consts::TAU;
            let w = (u * t * 3.0 + (v * t * 2.0).sin() * 0.9).sin() + (v * t * 4.0 + (u * t * 3.0).sin() * 0.8).sin() + ((u + v) * t * 2.0 + (u * t).cos()).sin();
            let k = (0.35 + 0.65 * (1.0 - (w / 3.0).abs()).powi(6)) as f32;
            [k * 0.9, k, k, 1.0]
        }),
        "gel-stars" => make(256, 256, |u, v| {
            // a dark sheet with five-pointed stars cut out
            let mut k: f64 = 0.0;
            for i in 0..3 {
                for j in 0..3 {
                    let c = ((i as f64 + 0.5) / 3.0, (j as f64 + 0.5) / 3.0);
                    let (dx, dy) = (u - c.0, v - c.1);
                    let a = dy.atan2(dx) + std::f64::consts::FRAC_PI_2;
                    let r = dx.hypot(dy);
                    let spike = 0.5 + 0.5 * (a * 5.0).cos();
                    let edge = 0.06 + 0.07 * spike.powf(3.0);
                    k = k.max(((edge - r) * 200.0).clamp(0.0, 1.0));
                }
            }
            let k = (0.04 + 0.96 * k) as f32;
            [k, k, k, 1.0]
        }),
        // a clownfish's skin: orange with three white bands edged in black, along v
        "clownfish" => make(16, 256, |_, v| {
            let bands = [0.3, 0.56, 0.8];
            let d = bands.iter().map(|b| (v - b).abs()).fold(1.0, f64::min);
            if d < 0.045 {
                [0.97, 0.97, 0.95, 1.0]
            } else if d < 0.065 {
                [0.05, 0.04, 0.04, 1.0]
            } else {
                [1.0, 0.42, 0.05, 1.0]
            }
        }),
        // a shark's skin round its body: white belly (u near 0), slate grey back (u near 0.5)
        "shark-skin" => make(256, 16, |u, _| {
            let c = (u * std::f64::consts::TAU).cos();
            let k = ((c + 0.1) * 4.0).clamp(0.0, 1.0);
            let back = v3(0.34, 0.4, 0.47);
            let belly = v3(0.92, 0.93, 0.9);
            let col = back.lerp(belly, k) * (1.0 - 0.15 * (-c).max(0.0));
            [col.x as f32, col.y as f32, col.z as f32, 1.0]
        }),
        "bricks" => make(256, 256, |u, v| {
            let row = (v * 8.0).floor();
            let uu = u * 4.0 + if row as i32 % 2 == 0 { 0.0 } else { 0.5 };
            let fu = uu - uu.floor();
            let fv = v * 8.0 - row;
            let edge = (fu.min(1.0 - fu) * 4.0).min(fv.min(1.0 - fv) * 2.0);
            let k = (edge * 12.0).clamp(0.0, 1.0) as f32;
            [k, k, k, 1.0]
        }),
        _ => return None,
    })
}

/// How a material's pictures are laid onto a surface.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Projection {
    /// A model's own texture coordinates, otherwise the best fit for the shape.
    Auto,
    /// Flat, seen from above.
    Top,
    /// Flat, seen from the front.
    Front,
    /// Flat, seen from the side.
    Side,
    /// Flat from whichever side faces most (six sides).
    Box,
    Spherical,
    Cylindrical,
    /// Flat from above in world units, ignoring the object (good for floors).
    WorldTop,
}

impl Projection {
    pub const ALL: [Projection; 8] = [
        Projection::Auto,
        Projection::Top,
        Projection::Front,
        Projection::Side,
        Projection::Box,
        Projection::Spherical,
        Projection::Cylindrical,
        Projection::WorldTop,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Projection::Auto => "Automatic",
            Projection::Top => "Flat, from the object's top",
            Projection::Front => "Flat, from the object's front",
            Projection::Side => "Flat, from the object's side",
            Projection::Box => "Box (six sides)",
            Projection::Spherical => "Spherical",
            Projection::Cylindrical => "Cylindrical",
            Projection::WorldTop => "World, from above",
        }
    }
    /// What the projection does, for its tooltip.
    pub fn tip(self) -> &'static str {
        match self {
            Projection::Auto => "A model's own picture coordinates, or the best fit for the shape: wrapped round a ball, round a tube, onto each face of a box, flat onto a disc or square from its top, and laid out in metres on an endless plane.",
            Projection::Top => "Laid flat onto the object straight down its own up axis. It turns with the object: on a disc or square turned to face the camera, this is the one that shows the picture.",
            Projection::Front => "Laid flat onto the object straight along its own front axis, turning with the object. Not the camera's front: on a flat disc or square it paints only stripes.",
            Projection::Side => "Laid flat onto the object straight along its own side axis, turning with the object. On a flat disc or square it paints only stripes.",
            Projection::Box => "Flat onto each face from whichever of the object's six sides it faces most.",
            Projection::Spherical => "Wrapped round the object like a map round a globe.",
            Projection::Cylindrical => "Wrapped round the object's up axis like a label round a can.",
            Projection::WorldTop => "Laid out from above in the scene's metres, ignoring the object: floors and ground that should line up across objects.",
        }
    }

    /// A warning when this projection lies edge-on to a shape that is flat in its own top
    /// view (discs, squares, terrains, planes): the picture then only paints stripes.
    pub fn edge_on(self, flat_shape: bool) -> Option<&'static str> {
        match self {
            Projection::Front | Projection::Side if flat_shape => Some("This shape is flat seen from its own top, so a flat projection from its front or side only paints stripes. Use Automatic or \"Flat, from the object's top\": they turn with the object, so they still work when the shape is turned to face the camera."),
            _ => None,
        }
    }
}

/// What a moving picture does after its last frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ClipEnd {
    /// Starts again from the first frame.
    #[default]
    Loop,
    /// Stays on the last frame.
    Hold,
    /// Plays backwards to the first, then forwards again.
    PingPong,
}

impl ClipEnd {
    pub const ALL: [ClipEnd; 3] = [ClipEnd::Loop, ClipEnd::Hold, ClipEnd::PingPong];
    pub fn label(self) -> &'static str {
        match self {
            ClipEnd::Loop => "Loop",
            ClipEnd::Hold => "Hold the last frame",
            ClipEnd::PingPong => "Back and forth",
        }
    }
}

/// A moving picture: the frames of an animated GIF, a numbered picture sequence or a video
/// (made into a sequence by ffmpeg), played at a speed from a start time.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Clip {
    /// An animated GIF whose frames are played (then `count` is how many it has).
    pub gif: Option<String>,
    pub count: u32,
    /// Otherwise the picture files, in order.
    pub frames: Vec<String>,
    /// Frames a second.
    pub fps: f64,
    /// The moment of the animation the first frame shows, in seconds.
    pub start: f64,
    pub end: ClipEnd,
    /// The moment shown (set for each picture, never saved).
    #[serde(skip)]
    pub time: f64,
}

impl Default for Clip {
    fn default() -> Self {
        Clip { gif: None, count: 0, frames: Vec::new(), fps: 24.0, start: 0.0, end: ClipEnd::Loop, time: 0.0 }
    }
}

impl Clip {
    pub fn len(&self) -> usize {
        if self.gif.is_some() { self.count as usize } else { self.frames.len() }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Which frame shows at time `t`.
    pub fn frame_index(&self, t: f64) -> usize {
        let n = self.len();
        if n <= 1 {
            return 0;
        }
        let f = ((t - self.start) * self.fps.max(0.01)).floor();
        let f = if f < 0.0 { 0 } else { f as usize };
        match self.end {
            ClipEnd::Loop => f % n,
            ClipEnd::Hold => f.min(n - 1),
            ClipEnd::PingPong => {
                let p = f % (2 * n - 2);
                if p < n { p } else { 2 * n - 2 - p }
            }
        }
    }

    /// The picture key of frame `k` (a file, or a frame inside the GIF).
    pub fn frame_key(&self, k: usize) -> Option<String> {
        match &self.gif {
            Some(g) => (k < self.count as usize).then(|| format!("gif:{k}:{g}")),
            None => self.frames.get(k).cloned(),
        }
    }

    /// The picture showing now.
    #[cfg(test)]
    pub fn current(&self) -> Option<Arc<Picture>> {
        clip_picture(&self.frame_key(self.frame_index(self.time))?)
    }

    /// Use the picture showing now, as `with_picture` does a still one.
    pub fn with_current<R>(&self, f: impl FnOnce(&Picture) -> R) -> Option<R> {
        let k = self.frame_index(self.time);
        match &self.gif {
            Some(g) if k < self.count as usize => near(g, k, || clip_picture(&self.frame_key(k)?), f),
            Some(_) => None,
            None => {
                let file = self.frames.get(k)?;
                near(file, NO_FRAME, || clip_picture(file), f)
            }
        }
    }

    /// The clip's files (the GIF, or every frame), to copy or move them.
    pub fn files_mut(&mut self) -> Vec<&mut String> {
        match &mut self.gif {
            Some(g) => vec![g],
            None => self.frames.iter_mut().collect(),
        }
    }
}

/// One picture in one channel.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct MapSlot {
    /// File path, or a "builtin:" name.
    pub path: String,
    /// How strongly the picture acts, 0..1 (bump and normal maps: height scale).
    pub strength: f64,
    /// Use the picture's negative (white becomes black).
    pub invert: bool,
    /// A moving picture played in place of the still one.
    pub clip: Option<Clip>,
}

impl Default for MapSlot {
    fn default() -> Self {
        MapSlot { path: String::new(), strength: 1.0, invert: false, clip: None }
    }
}

impl MapSlot {
    pub fn new(path: &str) -> MapSlot {
        MapSlot { path: path.to_string(), ..Default::default() }
    }
    /// RGBA at (u, v), inverted if asked.
    pub fn rgba(&self, u: f64, v: f64) -> Option<[f32; 4]> {
        let mut c = match &self.clip {
            Some(c) if !c.is_empty() => c.with_current(|p| p.sample(u, v))?,
            _ => with_picture(&self.path, |p| p.sample(u, v))?,
        };
        if self.invert {
            for k in c.iter_mut().take(3) {
                *k = 1.0 - k.clamp(0.0, 1.0);
            }
        }
        Some(c)
    }
    pub fn color(&self, u: f64, v: f64) -> Option<Vec3> {
        self.rgba(u, v).map(|c| v3(c[0] as f64, c[1] as f64, c[2] as f64))
    }
    /// Brightness 0..1 at (u, v).
    pub fn value(&self, u: f64, v: f64) -> Option<f64> {
        self.color(u, v).map(|c| c.luminance())
    }
    pub fn file_name(&self) -> String {
        if let Some((_, label)) = BUILTIN.iter().find(|(p, _)| *p == self.path) {
            return label.to_string();
        }
        std::path::Path::new(&self.path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| self.path.clone())
    }
}

/// The channels a picture can drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapKind {
    Color,
    Bump,
    Normal,
    Specular,
    Reflection,
    Transparency,
    Glow,
    Environment,
}

impl MapKind {
    pub const ALL: [MapKind; 8] = [
        MapKind::Color,
        MapKind::Bump,
        MapKind::Normal,
        MapKind::Specular,
        MapKind::Reflection,
        MapKind::Transparency,
        MapKind::Glow,
        MapKind::Environment,
    ];
    pub fn label(self) -> &'static str {
        match self {
            MapKind::Color => "Colour map",
            MapKind::Bump => "Bump map",
            MapKind::Normal => "Normal map",
            MapKind::Specular => "Specular map",
            MapKind::Reflection => "Reflection map",
            MapKind::Transparency => "Transparency map",
            MapKind::Glow => "Glow map",
            MapKind::Environment => "Environment map",
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            MapKind::Color => "The picture paints the surface colour. Its alpha channel cuts holes (leaves, fences, decals).",
            MapKind::Bump => "Black is low, white is high: the surface looks embossed. Strength sets the height.",
            MapKind::Normal => "A tangent-space normal map (the purple-blue pictures game models come with).",
            MapKind::Specular => "White areas shine, black areas stay matte. Strength blends with the Specularity slider.",
            MapKind::Reflection => "White areas mirror, black areas don't. Strength blends with the Reflection slider.",
            MapKind::Transparency => "White areas are see-through, black areas solid.",
            MapKind::Glow => "The picture shines by itself, even in the dark (neon, screens, lava).",
            MapKind::Environment => "A panorama (2:1 picture, HDR or EXR works best) that reflections show instead of the sky.",
        }
    }
}

/// The pictures of a material and how they are laid on.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Maps {
    pub projection: Projection,
    /// Repeats across the surface (u, v).
    pub tile: (f64, f64),
    pub offset: (f64, f64),
    /// Turn of the pictures, in degrees (round their middle).
    pub rotation: f64,
    pub color: Option<MapSlot>,
    pub bump: Option<MapSlot>,
    pub normal: Option<MapSlot>,
    pub specular: Option<MapSlot>,
    pub reflection: Option<MapSlot>,
    pub transparency: Option<MapSlot>,
    pub glow: Option<MapSlot>,
    pub environment: Option<MapSlot>,
}

impl Default for Maps {
    fn default() -> Self {
        Maps {
            projection: Projection::Auto,
            tile: (1.0, 1.0),
            offset: (0.0, 0.0),
            rotation: 0.0,
            color: None,
            bump: None,
            normal: None,
            specular: None,
            reflection: None,
            transparency: None,
            glow: None,
            environment: None,
        }
    }
}

/// Shape family, for the automatic projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeFamily {
    Round,
    Tube,
    Boxy,
    Flat,
    Infinite,
}

impl Maps {
    pub fn slot(&self, k: MapKind) -> &Option<MapSlot> {
        match k {
            MapKind::Color => &self.color,
            MapKind::Bump => &self.bump,
            MapKind::Normal => &self.normal,
            MapKind::Specular => &self.specular,
            MapKind::Reflection => &self.reflection,
            MapKind::Transparency => &self.transparency,
            MapKind::Glow => &self.glow,
            MapKind::Environment => &self.environment,
        }
    }
    pub fn slot_mut(&mut self, k: MapKind) -> &mut Option<MapSlot> {
        match k {
            MapKind::Color => &mut self.color,
            MapKind::Bump => &mut self.bump,
            MapKind::Normal => &mut self.normal,
            MapKind::Specular => &mut self.specular,
            MapKind::Reflection => &mut self.reflection,
            MapKind::Transparency => &mut self.transparency,
            MapKind::Glow => &mut self.glow,
            MapKind::Environment => &mut self.environment,
        }
    }
    /// Any picture that changes the surface itself (everything except the environment).
    pub fn any_surface(&self) -> bool {
        MapKind::ALL.iter().any(|&k| k != MapKind::Environment && self.slot(k).is_some())
    }
    pub fn count(&self) -> usize {
        MapKind::ALL.iter().filter(|&&k| self.slot(k).is_some()).count()
    }

    /// Texture coordinates of a point. `p` is the local point fitted into -1..1, `n` the
    /// local normal, `model_uv` a model's own coordinates and `world` the world point.
    pub fn uv(&self, family: ShapeFamily, p: Vec3, n: Vec3, model_uv: Option<(f64, f64)>, world: Vec3) -> (f64, f64) {
        let tau = std::f64::consts::TAU;
        let proj = match self.projection {
            Projection::Auto => {
                if let Some(uv) = model_uv {
                    return self.place(uv, false);
                }
                match family {
                    ShapeFamily::Round => Projection::Spherical,
                    ShapeFamily::Tube => Projection::Cylindrical,
                    ShapeFamily::Boxy => Projection::Box,
                    ShapeFamily::Flat => Projection::Top,
                    ShapeFamily::Infinite => Projection::WorldTop,
                }
            }
            other => other,
        };
        let half = |x: f64| (x + 1.0) * 0.5;
        let uv = match proj {
            Projection::Top | Projection::Auto => (half(p.x), half(p.z)),
            Projection::Front => (half(p.x), half(p.y)),
            Projection::Side => (half(-p.z), half(p.y)),
            Projection::Box => {
                let a = n.abs();
                if a.y >= a.x && a.y >= a.z {
                    (half(p.x), half(if n.y > 0.0 { p.z } else { -p.z }))
                } else if a.x >= a.z {
                    (half(if n.x > 0.0 { p.z } else { -p.z }), half(p.y))
                } else {
                    (half(if n.z > 0.0 { -p.x } else { p.x }), half(p.y))
                }
            }
            Projection::Spherical => {
                let l = p.length().max(1e-12);
                (p.x.atan2(-p.z) / tau + 0.5, (p.y / l).clamp(-1.0, 1.0).asin() / std::f64::consts::PI + 0.5)
            }
            Projection::Cylindrical => (p.x.atan2(-p.z) / tau + 0.5, half(p.y)),
            Projection::WorldTop => (world.x / 20.0, world.z / 20.0),
        };
        self.place(uv, proj == Projection::WorldTop)
    }

    /// Turn, repeat and shift coordinates. Pictures turn round their middle, or round the
    /// world's centre for a picture laid out in world units.
    fn place(&self, (u, v): (f64, f64), world: bool) -> (f64, f64) {
        let (u, v) = if self.rotation != 0.0 {
            let c = if world { 0.0 } else { 0.5 };
            let (s, k) = self.rotation.to_radians().sin_cos();
            let (du, dv) = (u - c, v - c);
            (c + k * du - s * dv, c + s * du + k * dv)
        } else {
            (u, v)
        };
        (u * self.tile.0 + self.offset.0, v * self.tile.1 + self.offset.1)
    }
}

/// Colour of an equirectangular environment picture in direction `d` (y up).
pub fn environment(slot: &MapSlot, d: Vec3) -> Option<Vec3> {
    let u = d.x.atan2(d.z) / std::f64::consts::TAU + 0.5;
    let v = d.y.clamp(-1.0, 1.0).asin() / std::f64::consts::PI + 0.5;
    slot.color(u, v).map(|c| c * slot.strength)
}

#[cfg(test)]
mod clip_tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vf-clip-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(path: &std::path::Path, rgb: [u8; 3]) {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
        img.save(path).unwrap();
    }

    #[test]
    fn frames_follow_the_clock() {
        let clip = |end| Clip { frames: (0..4).map(|k| format!("f{k}")).collect(), fps: 2.0, start: 1.0, end, ..Default::default() };
        let at = |c: &Clip, t: f64| c.frame_index(t);
        let l = clip(ClipEnd::Loop);
        assert_eq!([at(&l, 0.0), at(&l, 1.0), at(&l, 1.5), at(&l, 2.9), at(&l, 3.0)], [0, 0, 1, 3, 0], "before the start: the first frame; then 2 a second, round again");
        let h = clip(ClipEnd::Hold);
        assert_eq!(at(&h, 10.0), 3);
        let p = clip(ClipEnd::PingPong);
        let seen: Vec<usize> = (0..8).map(|k| at(&p, 1.0 + k as f64 * 0.5)).collect();
        assert_eq!(seen, vec![0, 1, 2, 3, 2, 1, 0, 1]);
    }

    #[test]
    fn a_numbered_sequence_is_found_in_order() {
        let d = temp_dir("seq");
        for k in [3, 1, 2, 10] {
            png(&d.join(format!("shot_{k:04}.png")), [k as u8, 0, 0]);
        }
        png(&d.join("other.png"), [0, 0, 0]);
        png(&d.join("shot_0005.jpg.png.bak.png"), [0, 0, 0]);
        let seq = sequence_of(&d.join("shot_0002.png").to_string_lossy()).unwrap();
        let names: Vec<String> = seq.iter().map(|p| std::path::Path::new(p).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["shot_0001.png", "shot_0002.png", "shot_0003.png", "shot_0010.png"]);
        assert!(sequence_of(&d.join("other.png").to_string_lossy()).is_none(), "no number, no sequence");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_animated_gif_plays_its_frames() {
        use image::codecs::gif::GifEncoder;
        let d = temp_dir("gif");
        let path = d.join("blink.gif");
        {
            let f = std::fs::File::create(&path).unwrap();
            let mut enc = GifEncoder::new(f);
            for c in [[255u8, 0, 0], [0, 255, 0], [0, 0, 255]] {
                let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([c[0], c[1], c[2], 255]));
                enc.encode_frame(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(100, 1))).unwrap();
            }
        }
        let p = path.to_string_lossy().into_owned();
        let (count, fps) = gif_info(&p).unwrap();
        assert_eq!(count, 3);
        assert!((fps - 10.0).abs() < 0.5);
        let mut clip = Clip { gif: Some(p.clone()), count, fps, ..Default::default() };
        let mut reds = Vec::new();
        for t in [0.0, 0.1, 0.2] {
            clip.time = t;
            let c = clip.current().unwrap().sample(0.5, 0.5);
            reds.push((c[0], c[1], c[2]));
        }
        assert!(reds[0].0 > 0.9 && reds[1].1 > 0.9 && reds[2].2 > 0.9, "red, green, blue: {reds:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_latest_clip_frames_stay_loaded() {
        let d = temp_dir("evict");
        let keys: Vec<String> = (0..CLIP_FRAMES_KEPT + 24)
            .map(|k| {
                let f = d.join(format!("e_{k:04}.png"));
                png(&f, [k as u8, 0, 0]);
                f.to_string_lossy().into_owned()
            })
            .collect();
        for k in &keys {
            assert!(clip_picture(k).is_some());
        }
        let cache = CACHE.get().unwrap().lock().unwrap();
        let loaded = keys.iter().filter(|k| cache.contains_key(*k)).count();
        assert!(loaded <= CLIP_FRAMES_KEPT, "{loaded} frames still loaded");
        assert!(cache.contains_key(keys.last().unwrap()), "the newest stays");
        drop(cache);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn flat_shapes_warn_only_for_edge_on_projections() {
        assert!(Projection::Front.edge_on(true).is_some());
        assert!(Projection::Side.edge_on(true).is_some());
        for p in [Projection::Auto, Projection::Top, Projection::Box, Projection::Spherical, Projection::Cylindrical, Projection::WorldTop] {
            assert!(p.edge_on(true).is_none(), "{p:?}");
        }
        assert!(Projection::Front.edge_on(false).is_none());
        assert!(!Projection::Front.tip().is_empty());
    }
}
