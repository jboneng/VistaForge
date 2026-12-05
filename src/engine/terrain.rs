//! Height-field terrain.
//! Local space: x, z in [-0.5, 0.5], height y in [0, 1]. The grid is N x N samples;
//! heights are kept as 0..1 values.
//! A ray is clipped to the box and the height range, then walked cell by cell with a
//! 2D DDA - here over a coarse min/max block layer first, like the
//! a multi-level grid walk. Each cell is two triangles split along
//! the x+z diagonal; smooth normals blend the four corner normals.

use super::geometry::LocalHit;
use super::math::{v3, Vec3};
use super::noise;

pub const BLOCK: usize = 8;

/// Heights as compact text rows ("0.1234 0.2345 ..."), 32 values per string.
mod height_rows {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(h: &[f32], s: S) -> Result<S::Ok, S::Error> {
        let rows: Vec<String> = h
            .chunks(32)
            .map(|c| c.iter().map(|v| format!("{:.5}", v)).map(|t| t.trim_end_matches('0').trim_end_matches('.').to_string()).map(|t| if t.is_empty() { "0".into() } else { t }).collect::<Vec<_>>().join(" "))
            .collect();
        s.collect_seq(rows)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
        let rows = Vec::<String>::deserialize(d)?;
        let mut out = Vec::new();
        for r in rows {
            for t in r.split_whitespace() {
                out.push(t.parse::<f32>().map_err(serde::de::Error::custom)?);
            }
        }
        Ok(out)
    }
}

/// Colours as "#rrggbb" strings.
mod hex_colours {
    use super::super::math::{v3, Vec3};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(g: &[Vec3], s: S) -> Result<S::Ok, S::Error> {
        let to = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        s.collect_seq(g.iter().map(|c| format!("#{:02x}{:02x}{:02x}", to(c.x), to(c.y), to(c.z))))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec3>, D::Error> {
        let v = Vec::<String>::deserialize(d)?;
        v.iter()
            .map(|t| {
                let t = t.trim_start_matches('#');
                let p = |i: usize| u8::from_str_radix(t.get(i..i + 2).unwrap_or("00"), 16).map(|b| b as f64 / 255.0);
                Ok(v3(p(0).map_err(serde::de::Error::custom)?, p(2).map_err(serde::de::Error::custom)?, p(4).map_err(serde::de::Error::custom)?))
            })
            .collect()
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct HeightField {
    pub n: usize,
    /// Heights 0..1, row by row; saved as text rows of 32 values.
    #[serde(with = "height_rows")]
    pub h: Vec<f32>,
    /// Altitude colour gradient, 256 entries; saved as "#rrggbb" strings.
    #[serde(with = "hex_colours")]
    pub gradient: Vec<Vec3>,
    /// Use the gradient as the surface colour.
    pub use_gradient: bool,
    /// Shift of the gradient index (0..1).
    pub gradient_shift: f64,
    /// Smooth (blended) normals instead of flat triangles.
    pub smooth: bool,
    /// Coarse min/max per BLOCK x BLOCK cells (rebuilt after loading).
    #[serde(skip)]
    bmin: Vec<f32>,
    #[serde(skip)]
    bmax: Vec<f32>,
    #[serde(skip)]
    nb: usize,
    #[serde(skip)]
    pub hmin: f32,
    #[serde(skip)]
    pub hmax: f32,
    #[serde(default)]
    pub seed: u32,
    /// Symmetrical lattice: mirrored below the base.
    #[serde(default)]
    pub symmetric: bool,
    /// Clip level: the surface below this height is cut away, leaving holes (and, in a
    /// symmetrical lattice, a slit between its two halves).
    #[serde(default)]
    pub clip: f32,
    /// Ridges, water flow, wetness and open sky, worked out from the heights the first time
    /// they are needed (see terrain_maps); dropped by `rebuild` when the heights change.
    #[serde(skip)]
    maps: std::sync::OnceLock<std::sync::Arc<super::terrain_maps::TerrainMaps>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TerrainStyle {
    Mountains,
    Ridges,
    Hills,
    Canyon,
    Island,
    /// Sharp alpine ridges and arêtes around one big massif.
    Alpine,
    /// A chain of sharp peaks running across the terrain, for backdrop ranges.
    Range,
}

impl TerrainStyle {
    pub const ALL: [TerrainStyle; 7] = [
        TerrainStyle::Mountains,
        TerrainStyle::Alpine,
        TerrainStyle::Range,
        TerrainStyle::Ridges,
        TerrainStyle::Hills,
        TerrainStyle::Canyon,
        TerrainStyle::Island,
    ];
    pub fn label(self) -> &'static str {
        match self {
            TerrainStyle::Mountains => "Mountains",
            TerrainStyle::Ridges => "Ridged peaks",
            TerrainStyle::Hills => "Rolling hills",
            TerrainStyle::Canyon => "Mesa & canyon",
            TerrainStyle::Island => "Island",
            TerrainStyle::Alpine => "Alpine",
            TerrainStyle::Range => "Mountain range",
        }
    }
    /// The falloff the style has when Falloff is Automatic.
    pub fn natural_falloff(self) -> Falloff {
        match self {
            TerrainStyle::Alpine | TerrainStyle::Range => Falloff::Edges,
            _ => Falloff::Round,
        }
    }
}

/// How a generated terrain drops toward its sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Falloff {
    /// Whatever suits the style (Round for the classic styles, Edges for Alpine and Range).
    Automatic,
    /// Highest in the middle, dropping all round: one mountain or hill.
    Round,
    /// Full height everywhere except a soft drop near the four sides.
    Edges,
    /// No drop at all: the land runs to the edges (for tiling beside other terrains).
    None,
}

impl Falloff {
    pub const ALL: [Falloff; 4] = [Falloff::Automatic, Falloff::Round, Falloff::Edges, Falloff::None];
    pub fn label(self) -> &'static str {
        match self {
            Falloff::Automatic => "Automatic",
            Falloff::Round => "Round",
            Falloff::Edges => "Edges only",
            Falloff::None => "None",
        }
    }
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ridged multifractal with sharp arêtes at (`x`, `z`) in 0..1, `fx`/`fz` base frequencies
/// across the field: the core of the Alpine and Range styles.
fn alpine_ridges(x: f64, z: f64, fx: f64, fz: f64, s: f64) -> f64 {
    // a light domain warp so ridges wander
    let wx = (noise::smooth3(v3(x * 3.0, z * 3.0, s + 50.0)) - 0.5) * 0.12;
    let wz = (noise::smooth3(v3(x * 3.0, z * 3.0, s + 90.0)) - 0.5) * 0.12;
    let (px, pz) = ((x + wx) * fx, (z + wz) * fz);
    let (mut sum, mut amp, mut f, mut weight) = (0.0, 1.0, 1.0, 1.0f64);
    for o in 0..10 {
        let nv = noise::smooth3(v3(px * f, pz * f, s + o as f64 * 1.73)) * 2.0 - 1.0;
        let mut r = 1.0 - nv.abs();
        r = r * r * weight;
        weight = (r * 2.2).clamp(0.0, 1.0);
        sum += r * amp;
        amp *= 0.52;
        f *= 2.03;
    }
    // a broad mask raises a few big peaks above the rest
    let mask = noise::smooth3(v3(x * fx * 0.35, z * fz * 0.35, s + 200.0));
    sum * (0.25 + 0.75 * mask)
}

/// Gradient stops (position 0..1, colour) baked into 256 entries.
pub fn bake_gradient(stops: &[(f64, Vec3)]) -> Vec<Vec3> {
    (0..256)
        .map(|i| {
            let t = i as f64 / 255.0;
            let mut c = stops[0].1;
            for w in stops.windows(2) {
                let (a, ca) = w[0];
                let (b, cb) = w[1];
                if t >= a && t <= b {
                    c = ca.lerp(cb, if b > a { (t - a) / (b - a) } else { 0.0 });
                    break;
                }
                if t > b {
                    c = cb;
                }
            }
            c
        })
        .collect()
}

pub fn default_gradient() -> Vec<Vec3> {
    bake_gradient(&[
        (0.0, v3(0.36, 0.33, 0.22)),
        (0.12, v3(0.27, 0.36, 0.16)),
        (0.38, v3(0.33, 0.4, 0.2)),
        (0.55, v3(0.45, 0.4, 0.33)),
        (0.72, v3(0.55, 0.52, 0.5)),
        (0.84, v3(0.93, 0.94, 0.97)),
        (1.0, v3(1.0, 1.0, 1.0)),
    ])
}

impl HeightField {
    pub fn flat(n: usize) -> HeightField {
        let n = n.clamp(8, 1024);
        let mut hf = HeightField {
            n,
            h: vec![0.0; n * n],
            gradient: default_gradient(),
            use_gradient: true,
            gradient_shift: 0.0,
            smooth: true,
            bmin: Vec::new(),
            bmax: Vec::new(),
            nb: 0,
            hmin: 0.0,
            hmax: 0.0,
            seed: 1,
            symmetric: false,
            clip: 0.0,
            maps: Default::default(),
        };
        hf.rebuild();
        hf
    }

    pub fn generate(n: usize, style: TerrainStyle, seed: u32) -> HeightField {
        Self::generate_with(n, style, seed, Falloff::Automatic)
    }

    /// A new terrain in `style`, dropping toward its sides as `falloff` says.
    pub fn generate_with(n: usize, style: TerrainStyle, seed: u32, falloff: Falloff) -> HeightField {
        let falloff_kind = if falloff == Falloff::Automatic { style.natural_falloff() } else { falloff };
        let mut hf = HeightField::flat(n);
        hf.seed = seed;
        let s = seed as f64 * 7.31;
        let n = hf.n;
        for j in 0..n {
            for i in 0..n {
                let x = i as f64 / (n - 1) as f64;
                let z = j as f64 / (n - 1) as f64;
                let dx = x - 0.5;
                let dz = z - 0.5;
                let r = (dx * dx + dz * dz).sqrt() * 2.0;
                // the drop toward the sides: Round is the classic one (each style shapes it its
                // own way), Edges only a soft band along the four sides, None no drop
                let edges = smoothstep(0.0, 0.18, x) * smoothstep(0.0, 0.18, 1.0 - x) * smoothstep(0.0, 0.18, z) * smoothstep(0.0, 0.18, 1.0 - z);
                let (falloff, mask) = match falloff_kind {
                    Falloff::Edges => (edges, edges),
                    Falloff::None => (1.0, 1.0),
                    _ => ((1.0 - r * r).max(0.0), (1.0 - r.powf(1.6)).max(0.0)),
                };
                let base = noise::terrain_fbm(x * 4.0, z * 4.0, 7, 0.5, s);
                let v = match style {
                    TerrainStyle::Mountains => {
                        // domain-warped ridged multifractal over a soft mask
                        let wx = x + 0.25 * (noise::terrain_fbm(x * 2.0 + 5.2, z * 2.0, 4, 0.5, s) - 0.5);
                        let wz = z + 0.25 * (noise::terrain_fbm(x * 2.0, z * 2.0 + 8.4, 4, 0.5, s) - 0.5);
                        let mut sum = 0.0;
                        let mut amp = 0.6;
                        let mut f = 2.2;
                        let mut weight: f64 = 1.0;
                        for o in 0..8 {
                            let q = 1.0 - (noise::smooth3(v3(wx * f, wz * f, s + o as f64 * 3.1)) * 2.0 - 1.0).abs();
                            let sig = q * q * weight;
                            weight = (sig * 2.2).clamp(0.0, 1.0);
                            sum += sig * amp;
                            amp *= 0.52;
                            f *= 2.03;
                        }
                        (sum * 0.9 + base * 0.35 - 0.2).max(0.0) * mask.powf(0.6)
                    }
                    TerrainStyle::Ridges => {
                        let mut acc = 0.0;
                        let mut amp = 0.55;
                        let mut f = 2.5;
                        for o in 0..6 {
                            let q = 1.0 - (noise::smooth3(v3(x * f, z * f, s + o as f64)) * 2.0 - 1.0).abs();
                            acc += q * q * amp;
                            amp *= 0.5;
                            f *= 2.0;
                        }
                        (acc - 0.15).max(0.0) * falloff * 1.5
                    }
                    TerrainStyle::Hills => (noise::terrain_fbm(x * 2.5, z * 2.5, 5, 0.45, s) - 0.25).max(0.0) * falloff.sqrt() * 0.9,
                    TerrainStyle::Canyon => {
                        let b = noise::terrain_fbm(x * 3.0, z * 3.0, 6, 0.5, s);
                        let steps = (b * 5.0).floor() / 5.0 + ((b * 5.0).fract().powi(6)) / 5.0;
                        steps * falloff.sqrt()
                    }
                    TerrainStyle::Alpine => {
                        // one big massif: peaks are strongest toward the middle
                        let d = (dx * dx + dz * dz).sqrt();
                        let focus = 0.35 + 0.65 * (1.0 - smoothstep(0.0, 0.5, d));
                        (alpine_ridges(x, z, 3.0, 3.0, s) * focus).max(0.0).powf(1.35) * falloff
                    }
                    TerrainStyle::Range => {
                        // a chain of peaks along the middle, running from side to side
                        let band = (-((dz / 0.24).powi(2))).exp();
                        (alpine_ridges(x, z, 6.0, 6.0, s) * (0.3 + 0.7 * band)).max(0.0).powf(1.35) * falloff
                    }
                    TerrainStyle::Island => {
                        let isl = (1.0 - r).max(0.0).powf(1.5);
                        (base * 0.7 + isl * 0.6 - 0.35).max(0.0) * 1.3
                    }
                };
                hf.h[j * n + i] = v as f32;
            }
        }
        // a little thermal settling for the classic styles; the alpine ones keep their sharp
        // arêtes
        if !matches!(style, TerrainStyle::Alpine | TerrainStyle::Range) {
            hf.erode(2);
        }
        hf.normalize();
        hf
    }

    /// Check sizes and rebuild lookup tables after loading from a file.
    pub fn after_load(&mut self) {
        self.n = self.n.clamp(8, 4096);
        self.h.resize(self.n * self.n, 0.0);
        if self.gradient.len() != 256 {
            self.gradient = default_gradient();
        }
        self.rebuild();
    }

    pub fn get(&self, i: usize, j: usize) -> f64 {
        self.h[j.min(self.n - 1) * self.n + i.min(self.n - 1)] as f64
    }

    /// Stretch heights to fill 0..1.
    pub fn normalize(&mut self) {
        let mn = self.h.iter().cloned().fold(f32::INFINITY, f32::min);
        let mx = self.h.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let span = (mx - mn).max(1e-6);
        for v in &mut self.h {
            *v = (*v - mn) / span;
        }
        self.rebuild();
    }

    /// Box blur.
    pub fn smooth_heights(&mut self, passes: u32) {
        let n = self.n;
        for _ in 0..passes {
            let src = self.h.clone();
            for j in 0..n {
                for i in 0..n {
                    let mut s = 0.0;
                    let mut c = 0.0;
                    for dj in -1i64..=1 {
                        for di in -1i64..=1 {
                            let (x, y) = (i as i64 + di, j as i64 + dj);
                            if x >= 0 && y >= 0 && (x as usize) < n && (y as usize) < n {
                                s += src[y as usize * n + x as usize];
                                c += 1.0;
                            }
                        }
                    }
                    self.h[j * n + i] = s / c;
                }
            }
        }
        self.rebuild();
    }

    /// Simple thermal erosion: material slides from steep cells to lower neighbours.
    pub fn erode(&mut self, passes: u32) {
        let n = self.n;
        let talus = 1.2 / n as f32;
        for _ in 0..passes * 6 {
            let src = self.h.clone();
            for j in 1..n - 1 {
                for i in 1..n - 1 {
                    let h = src[j * n + i];
                    let mut lowest = h;
                    let mut li = (i, j);
                    for (di, dj) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                        let (x, y) = ((i as i64 + di) as usize, (j as i64 + dj) as usize);
                        let v = src[y * n + x];
                        if v < lowest {
                            lowest = v;
                            li = (x, y);
                        }
                    }
                    let d = h - lowest;
                    if d > talus {
                        let mv = (d - talus) * 0.25;
                        self.h[j * n + i] -= mv;
                        self.h[li.1 * n + li.0] += mv;
                    }
                }
            }
        }
        self.rebuild();
    }

    /// Water erosion: raindrops run downhill, picking up soil where they speed up and
    /// dropping it where they slow down or pool, which carves gullies and river valleys and
    /// fills the valley floors. `amount` 1 = one drop per two grid cells.
    pub fn erode_water(&mut self, amount: f64, seed: u32) {
        let n = self.n;
        if n < 8 {
            return;
        }
        // heights in grid-cell units, so slopes compare like on the real terrain (which is
        // roughly a third as tall as it is wide)
        let k = n as f32 * 0.3;
        let mut h: Vec<f32> = self.h.iter().map(|v| v * k).collect();
        // the brush that spreads erosion over nearby cells, so channels stay smooth
        let radius = ((n as f32 / 128.0) * 2.0).round().clamp(2.0, 6.0) as i64;
        let mut brush: Vec<(i64, i64, f32)> = Vec::new();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                if d <= radius as f32 {
                    brush.push((dx, dy, 1.0 - d / radius as f32));
                }
            }
        }
        let total: f32 = brush.iter().map(|b| b.2).sum();
        for b in &mut brush {
            b.2 /= total;
        }
        // height and slope at a point between grid cells (bilinear)
        let sample = |h: &[f32], x: f32, y: f32| -> (f32, f32, f32) {
            let (i, j) = (x as usize, y as usize);
            let (u, v) = (x - i as f32, y - j as f32);
            let at = |a: usize, b: usize| h[b * n + a];
            let (h00, h10, h01, h11) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
            let gx = (h10 - h00) * (1.0 - v) + (h11 - h01) * v;
            let gy = (h01 - h00) * (1.0 - u) + (h11 - h10) * u;
            (h00 * (1.0 - u) * (1.0 - v) + h10 * u * (1.0 - v) + h01 * (1.0 - u) * v + h11 * u * v, gx, gy)
        };
        // add soil around a cell with the brush (what the brush covers off the map is lost)
        let spread = |h: &mut [f32], i: usize, j: usize, amount: f32| {
            for &(bx, by, w) in &brush {
                let (a, b) = (i as i64 + bx, j as i64 + by);
                if a >= 0 && b >= 0 && a < n as i64 && b < n as i64 {
                    h[b as usize * n + a as usize] += amount * w;
                }
            }
        };
        const INERTIA: f32 = 0.05;
        const CAPACITY: f32 = 4.0;
        const MIN_CAPACITY: f32 = 0.01;
        const DEPOSIT: f32 = 0.3;
        const ERODE: f32 = 0.15;
        const EVAPORATE: f32 = 0.02;
        const GRAVITY: f32 = 4.0;
        const LIFETIME: usize = 40;
        let mut rng = super::math::Rng::new(seed as u64 * 2_654_435_761 + 99);
        let drops = ((n * n) as f64 * 0.5 * amount) as usize;
        let edge = (n - 2) as f32;
        for _ in 0..drops {
            let (mut x, mut y) = (rng.next_f64() as f32 * edge, rng.next_f64() as f32 * edge);
            let (mut dx, mut dy) = (0.0f32, 0.0f32);
            let (mut speed, mut water, mut soil) = (1.0f32, 1.0f32, 0.0f32);
            let mut ran_off = false;
            for _ in 0..LIFETIME {
                let (i, j) = (x as usize, y as usize);
                let (u, v) = (x - i as f32, y - j as f32);
                let (here, gx, gy) = sample(&h, x, y);
                // turn downhill, keeping some of the old heading
                dx = dx * INERTIA - gx * (1.0 - INERTIA);
                dy = dy * INERTIA - gy * (1.0 - INERTIA);
                let len = (dx * dx + dy * dy).sqrt();
                if len < 1e-6 {
                    break;
                }
                dx /= len;
                dy /= len;
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0.0 || ny < 0.0 || nx >= edge || ny >= edge {
                    ran_off = true;
                    break;
                }
                let drop_h = sample(&h, nx, ny).0 - here;
                let capacity = (-drop_h).max(MIN_CAPACITY) * speed * water * CAPACITY;
                if soil > capacity || drop_h > 0.0 {
                    // uphill or overloaded: leave soil at the four corners of this cell (enough
                    // to fill the dip when going uphill)
                    let amount = if drop_h > 0.0 { drop_h.min(soil) } else { (soil - capacity) * DEPOSIT };
                    soil -= amount;
                    if drop_h > 0.0 {
                        for (a, b, w) in [(i, j, (1.0 - u) * (1.0 - v)), (i + 1, j, u * (1.0 - v)), (i, j + 1, (1.0 - u) * v), (i + 1, j + 1, u * v)] {
                            h[b * n + a] += amount * w;
                        }
                    } else {
                        // settling silt spreads out, like the soil it was taken from
                        spread(&mut h, i, j, amount);
                    }
                } else {
                    // never dig deeper than the drop to the next point
                    let take = ((capacity - soil) * ERODE).min(-drop_h);
                    for &(bx, by, w) in &brush {
                        let (a, b) = (i as i64 + bx, j as i64 + by);
                        if a < 0 || b < 0 || a >= n as i64 || b >= n as i64 {
                            continue;
                        }
                        let cell = &mut h[b as usize * n + a as usize];
                        let got = (take * w).min(*cell);
                        *cell -= got;
                        soil += got;
                    }
                }
                speed = (speed * speed - drop_h * GRAVITY).max(0.0).sqrt();
                water *= 1.0 - EVAPORATE;
                x = nx;
                y = ny;
            }
            // a drop that dries up or stops in a hollow leaves what it carries there; only a
            // drop that runs off the edge takes its soil away
            if !ran_off && soil > 0.0 {
                spread(&mut h, x as usize, y as usize, soil);
            }
        }
        for (dst, v) in self.h.iter_mut().zip(&h) {
            *dst = (v / k).max(0.0);
        }
        self.rebuild();
    }

    /// Sharpen peaks (heights raised to a power).
    pub fn peaks(&mut self, power: f32) {
        for v in &mut self.h {
            *v = v.max(0.0).powf(power);
        }
        self.normalize();
    }

    pub fn invert(&mut self) {
        for v in &mut self.h {
            *v = 1.0 - *v;
        }
        self.rebuild();
    }

    /// Flatten the top: clip heights above `level`.
    pub fn plateau(&mut self, level: f32) {
        for v in &mut self.h {
            *v = v.min(level);
        }
        self.normalize();
    }

    /// Recompute the coarse min/max layer after editing heights.
    pub fn rebuild(&mut self) {
        self.maps = Default::default();
        let n = self.n;
        let cells = n - 1;
        let nb = cells.div_ceil(BLOCK);
        self.nb = nb;
        self.bmin = vec![f32::INFINITY; nb * nb];
        self.bmax = vec![f32::NEG_INFINITY; nb * nb];
        for bj in 0..nb {
            for bi in 0..nb {
                let (i0, j0) = (bi * BLOCK, bj * BLOCK);
                let (i1, j1) = (((bi + 1) * BLOCK).min(cells), ((bj + 1) * BLOCK).min(cells));
                let (mut mn, mut mx) = (f32::INFINITY, f32::NEG_INFINITY);
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        let v = self.h[j * n + i];
                        mn = mn.min(v);
                        mx = mx.max(v);
                    }
                }
                self.bmin[bj * nb + bi] = mn;
                self.bmax[bj * nb + bi] = mx;
            }
        }
        self.hmin = self.h.iter().cloned().fold(f32::INFINITY, f32::min);
        self.hmax = self.h.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    }

    /// The terrain's shape maps (ridges and hollows, water flow, wetness, open sky), built
    /// on first use and kept until the heights change.
    pub fn maps(&self) -> std::sync::Arc<super::terrain_maps::TerrainMaps> {
        if let Some(m) = self.maps.get() {
            return m.clone();
        }
        // built outside the lock: the build runs on the thread pool, and while a render thread
        // waits for it the pool may hand it another row that wants these same maps. Inside
        // `get_or_init` that row would wait for its own thread forever.
        let built = std::sync::Arc::new(super::terrain_maps::TerrainMaps::build(self.n, &self.h));
        self.maps.get_or_init(|| built).clone()
    }

    /// Gradient colour at local altitude 0..1 (index = altitude*255 + shift, wrapping, blended).
    pub fn gradient_color(&self, altitude: f64) -> Vec3 {
        let f = (altitude + self.gradient_shift) * 255.0;
        let i = f.floor();
        let fr = f - i;
        let a = self.gradient[(i as i64).rem_euclid(256) as usize];
        let b = self.gradient[((i as i64) + 1).rem_euclid(256) as usize];
        a.lerp(b, fr)
    }

    /// Smooth normal at grid position (gx, gz) in local-space units.
    fn smooth_normal(&self, gx: f64, gz: f64) -> Vec3 {
        let n = self.n;
        let s = (n - 1) as f64;
        let i = (gx.floor() as usize).min(n - 2);
        let j = (gz.floor() as usize).min(n - 2);
        let fx = (gx - i as f64).clamp(0.0, 1.0);
        let fz = (gz - j as f64).clamp(0.0, 1.0);
        let vn = |i: usize, j: usize| {
            let e = self.get((i + 1).min(n - 1), j);
            let w = self.get(i.saturating_sub(1), j);
            let so = self.get(i, (j + 1).min(n - 1));
            let no = self.get(i, j.saturating_sub(1));
            let wx = if i == 0 || i == n - 1 { 1.0 } else { 2.0 };
            let wz = if j == 0 || j == n - 1 { 1.0 } else { 2.0 };
            // central differences, converted from grid units to local units
            v3(-(e - w) / wx * s, 1.0, -(so - no) / wz * s)
        };
        let a = vn(i, j);
        let b = vn(i + 1, j);
        let c = vn(i, j + 1);
        let d = vn(i + 1, j + 1);
        (a * ((1.0 - fx) * (1.0 - fz)) + b * (fx * (1.0 - fz)) + c * ((1.0 - fx) * fz) + d * (fx * fz)).normalized()
    }
}

/// Intersect one cell (two triangles) in grid space. Returns (t, grid-space normal).
fn cell_hit(hf: &HeightField, i: usize, j: usize, o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<(f64, Vec3)> {
    let h00 = hf.get(i, j);
    let h10 = hf.get(i + 1, j);
    let h01 = hf.get(i, j + 1);
    let h11 = hf.get(i + 1, j + 1);
    let (x0, z0) = (i as f64, j as f64);
    let mut best: Option<(f64, Vec3)> = None;
    // T1: (x0,z0),(x0+1,z0),(x0,z0+1); T2: (x0+1,z0),(x0,z0+1),(x0+1,z0+1)
    let tris = [
        (v3(x0, h00, z0), v3(x0 + 1.0, h10, z0), v3(x0, h01, z0 + 1.0), true),
        (v3(x0 + 1.0, h10, z0), v3(x0, h01, z0 + 1.0), v3(x0 + 1.0, h11, z0 + 1.0), false),
    ];
    for (p0, p1, p2, first) in tris {
        let mut n = (p2 - p0).cross(p1 - p0);
        if n.y < 0.0 {
            n = -n;
        }
        let nd = n.dot(d);
        if nd.abs() < 1e-6 * n.length() * d.length() {
            continue;
        }
        let t = (n.dot(p0) - n.dot(o)) / nd;
        if t <= tmin || t >= tmax || best.is_some_and(|(bt, _)| t >= bt) {
            continue;
        }
        let p = o + d * t;
        let (fx, fz) = (p.x - x0, p.z - z0);
        let eps = 1e-9;
        let inside = if first {
            fx >= -eps && fz >= -eps && fx + fz <= 1.0 + eps
        } else {
            fx <= 1.0 + eps && fz <= 1.0 + eps && fx + fz >= 1.0 - eps
        };
        if inside {
            best = Some((t, n));
        }
    }
    best
}

/// 2D DDA over unit cells of a grid (cells 0..cells-1 on both axes), visiting cells in ray
/// order between t0 and t1. `visit` returns Some to stop.
fn dda<T>(
    o: Vec3,
    d: Vec3,
    t0: f64,
    t1: f64,
    cell: f64,
    cells: usize,
    mut visit: impl FnMut(usize, usize, f64, f64) -> Option<T>,
) -> Option<T> {
    let p = o + d * t0;
    let cmax = cells as i64 - 1;
    let mut i = ((p.x / cell).floor() as i64).clamp(0, cmax);
    let mut j = ((p.z / cell).floor() as i64).clamp(0, cmax);
    let step_i: i64 = if d.x > 0.0 { 1 } else { -1 };
    let step_j: i64 = if d.z > 0.0 { 1 } else { -1 };
    let never = 1e300;
    let (mut tnx, dtx) = if d.x.abs() < 1e-300 {
        (never, never)
    } else {
        let nb = if d.x > 0.0 { (i + 1) as f64 * cell } else { i as f64 * cell };
        ((nb - o.x) / d.x, cell / d.x.abs())
    };
    let (mut tnz, dtz) = if d.z.abs() < 1e-300 {
        (never, never)
    } else {
        let nb = if d.z > 0.0 { (j + 1) as f64 * cell } else { j as f64 * cell };
        ((nb - o.z) / d.z, cell / d.z.abs())
    };
    let mut t = t0;
    loop {
        let tn = tnx.min(tnz).min(t1);
        if let Some(r) = visit(i as usize, j as usize, t, tn) {
            return Some(r);
        }
        if tn >= t1 * 0.999_999_9 && tn >= t1 {
            return None;
        }
        if tnx < tnz {
            i += step_i;
            t = tnx;
            tnx += dtx;
        } else {
            j += step_j;
            t = tnz;
            tnz += dtz;
        }
        if i < 0 || j < 0 || i > cmax || j > cmax || t > t1 {
            return None;
        }
    }
}

/// Height field hit; a symmetrical lattice (symh, flag at obj+0xB38) is the same surface
/// mirrored below its base with its normal's y negated.
pub fn intersect(hf: &HeightField, lo: Vec3, ld: Vec3, tmin: f64, tmax: f64) -> Option<LocalHit> {
    let top = intersect_clipped(hf, lo, ld, tmin, tmax);
    if !hf.symmetric {
        return top;
    }
    let tm = top.map_or(tmax, |h| h.t);
    let bottom = intersect_clipped(hf, v3(lo.x, -lo.y, lo.z), v3(ld.x, -ld.y, ld.z), tmin, tm)
        .map(|h| LocalHit { t: h.t, normal: v3(h.normal.x, -h.normal.y, h.normal.z), tri: None });
    bottom.or(top)
}

/// The surface with everything below the clip level cut away: a hit down there is passed by
/// and the search goes on behind it.
fn intersect_clipped(hf: &HeightField, lo: Vec3, ld: Vec3, tmin: f64, tmax: f64) -> Option<LocalHit> {
    if hf.clip <= 0.0 {
        return intersect_half(hf, lo, ld, tmin, tmax);
    }
    let mut from = tmin;
    for _ in 0..256 {
        let h = intersect_half(hf, lo, ld, from, tmax)?;
        if lo.y + ld.y * h.t >= hf.clip as f64 {
            return Some(h);
        }
        from = h.t + 1e-7 * (1.0 + h.t.abs());
    }
    None
}

fn intersect_half(hf: &HeightField, lo: Vec3, ld: Vec3, tmin: f64, tmax: f64) -> Option<LocalHit> {
    let n = hf.n;
    let s = (n - 1) as f64;
    // to grid space: x,z -> 0..n-1, y stays
    let o = v3((lo.x + 0.5) * s, lo.y, (lo.z + 0.5) * s);
    let d = v3(ld.x * s, ld.y, ld.z * s);
    // clip to the box [0,s] x [hmin,hmax] x [0,s]
    let (mut t0, mut t1) = (tmin, tmax);
    let lo_b = [0.0, hf.hmin as f64 - 1e-6, 0.0];
    let hi_b = [s, hf.hmax as f64 + 1e-6, s];
    for a in 0..3 {
        let (oa, da) = (o[a], d[a]);
        if da.abs() < 1e-300 {
            if oa < lo_b[a] || oa > hi_b[a] {
                return None;
            }
            continue;
        }
        let mut ta = (lo_b[a] - oa) / da;
        let mut tb = (hi_b[a] - oa) / da;
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
        if t0 > t1 {
            return None;
        }
    }
    let cells = n - 1;
    let bcell = BLOCK as f64;
    let nb = hf.nb;
    let hit = dda(o, d, t0, t1, bcell, nb, |bi, bj, ta, tb| {
        // reject block by height range of the ray within it
        let ya = o.y + d.y * ta;
        let yb = o.y + d.y * tb;
        let (rmin, rmax) = if ya < yb { (ya, yb) } else { (yb, ya) };
        let k = bj * nb + bi;
        if (hf.bmin[k] as f64) > rmax + 1e-9 || (hf.bmax[k] as f64) < rmin - 1e-9 {
            return None;
        }
        // fine walk inside this block
        let i_lo = bi * BLOCK;
        let j_lo = bj * BLOCK;
        let bc = BLOCK.min(cells - i_lo).max(1);
        let bc2 = BLOCK.min(cells - j_lo).max(1);
        let span = bc.max(bc2);
        let oo = o - v3(i_lo as f64, 0.0, j_lo as f64);
        dda(oo, d, ta, tb, 1.0, span, |ci, cj, ca, cb| {
            let (i, j) = (i_lo + ci, j_lo + cj);
            if i >= cells || j >= cells {
                return None;
            }
            let ya = o.y + d.y * ca;
            let yb = o.y + d.y * cb;
            let (rmin, rmax) = if ya < yb { (ya, yb) } else { (yb, ya) };
            let cmin = hf.get(i, j).min(hf.get(i + 1, j)).min(hf.get(i, j + 1)).min(hf.get(i + 1, j + 1));
            let cmax = hf.get(i, j).max(hf.get(i + 1, j)).max(hf.get(i, j + 1)).max(hf.get(i + 1, j + 1));
            if cmin > rmax + 1e-9 || cmax < rmin - 1e-9 {
                return None;
            }
            cell_hit(hf, i, j, o, d, tmin.max(ca - 1e-9), tmax.min(cb + 1e-9))
        })
    });
    let (t, gn) = hit?;
    let normal = if hf.smooth {
        let p = o + d * t;
        hf.smooth_normal(p.x, p.z)
    } else {
        // grid-space normal -> local: inverse transpose of diag(s, 1, s)
        v3(gn.x * s, gn.y, gn.z * s)
    };
    Some(LocalHit { t, normal, tri: None })
}

#[cfg(test)]
mod erosion_tests {
    use super::*;

    #[test]
    fn water_erosion_moves_soil_without_losing_much() {
        let mut hf = HeightField::generate(128, TerrainStyle::Mountains, 7);
        let before: f64 = hf.h.iter().map(|&v| v as f64).sum();
        let old = hf.h.clone();
        hf.erode_water(1.0, 3);
        assert!(hf.h.iter().all(|v| v.is_finite() && *v >= 0.0));
        let after: f64 = hf.h.iter().map(|&v| v as f64).sum();
        // soil is moved, not made; drops that run off the edge take theirs with them
        assert!((after - before).abs() / before < 0.1, "before {before} after {after}");
        let moved: f64 = hf.h.iter().zip(&old).map(|(a, b)| (a - b).abs() as f64).sum();
        assert!(moved / before > 0.005, "erosion barely changed anything ({moved})");
    }

    /// Development aid: `VF_POST_OUT=dir cargo test erosion_look -- --ignored` saves
    /// hill-shaded height maps before and after.
    #[test]
    #[ignore]
    fn erosion_look() {
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let save = |hf: &HeightField, name: &str| {
            let n = hf.n;
            let mut px = Vec::with_capacity(n * n * 3);
            for j in 0..n {
                for i in 0..n {
                    let (gx, gy) = (hf.get(i + 1, j) - hf.get(i.saturating_sub(1), j), hf.get(i, j + 1) - hf.get(i, j.saturating_sub(1)));
                    let shade = (0.6 + (gx - gy) * n as f64 * 0.12).clamp(0.0, 1.0);
                    let c = hf.gradient_color(hf.get(i, j)) * shade;
                    px.extend([c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
                }
            }
            image::save_buffer(dir.join(name), &px, n as u32, n as u32, image::ColorType::Rgb8).unwrap();
        };
        let mut hf = HeightField::generate(256, TerrainStyle::Mountains, 11);
        save(&hf, "erosion_before.png");
        let t = std::time::Instant::now();
        hf.erode_water(1.0, 5);
        println!("erosion of 256 x 256: {:.2} s", t.elapsed().as_secs_f64());
        save(&hf, "erosion_after.png");
    }
}

#[cfg(test)]
mod clip_tests {
    use super::*;

    #[test]
    fn the_surface_below_the_clip_level_is_cut_away() {
        // a cone in the middle of a flat field
        let mut hf = HeightField::flat(33);
        let n = hf.n;
        for j in 0..n {
            for i in 0..n {
                let (x, z) = (i as f32 / (n - 1) as f32 - 0.5, j as f32 / (n - 1) as f32 - 0.5);
                hf.h[j * n + i] = (1.0 - 4.0 * (x * x + z * z).sqrt()).max(0.0);
            }
        }
        hf.rebuild();
        let down = |hf: &HeightField, x: f64, z: f64| intersect(hf, v3(x, 2.0, z), v3(0.0, -1.0, 0.0), 0.0, 10.0);
        assert!(down(&hf, 0.01, 0.01).is_some() && down(&hf, 0.4, 0.4).is_some());
        hf.clip = 0.2;
        // the cone stays, the flat field around it is gone
        assert!(down(&hf, 0.01, 0.01).is_some());
        assert!(down(&hf, 0.4, 0.4).is_none());
        // a ray skimming over where the field was still reaches the cone behind it
        let side = intersect(&hf, v3(-0.49, 0.5, 0.01), v3(1.0, -0.35, 0.0).normalized(), 0.0, 10.0);
        assert!(side.is_some_and(|h| 0.5 - 0.35 / (1.0f64 + 0.35 * 0.35).sqrt() * h.t >= 0.2));
        // a symmetrical lattice shows the same cone from below
        hf.symmetric = true;
        assert!(intersect(&hf, v3(0.01, -2.0, 0.01), v3(0.0, 1.0, 0.0), 0.0, 10.0).is_some());
        assert!(intersect(&hf, v3(0.4, -2.0, 0.4), v3(0.0, 1.0, 0.0), 0.0, 10.0).is_none());
    }
}

#[cfg(test)]
mod style_tests {
    use super::*;

    const CLASSIC: [TerrainStyle; 5] = [TerrainStyle::Mountains, TerrainStyle::Ridges, TerrainStyle::Hills, TerrainStyle::Canyon, TerrainStyle::Island];

    /// Average height of the outermost ring of cells and of the middle ninth.
    fn rim_and_middle(hf: &HeightField) -> (f64, f64) {
        let n = hf.n;
        let (mut rim, mut rc, mut mid, mut mc) = (0.0, 0, 0.0, 0);
        for j in 0..n {
            for i in 0..n {
                let v = hf.get(i, j);
                if i == 0 || j == 0 || i == n - 1 || j == n - 1 {
                    rim += v;
                    rc += 1;
                } else if (n / 3..2 * n / 3).contains(&i) && (n / 3..2 * n / 3).contains(&j) {
                    mid += v;
                    mc += 1;
                }
            }
        }
        (rim / rc as f64, mid / mc as f64)
    }

    #[test]
    fn classic_styles_keep_their_shape_when_falloff_is_automatic_or_round() {
        for st in CLASSIC {
            let a = HeightField::generate(64, st, 7);
            let b = HeightField::generate_with(64, st, 7, Falloff::Round);
            assert_eq!(a.h, b.h, "{st:?}");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_alpine_terrain() {
        for st in [TerrainStyle::Alpine, TerrainStyle::Range] {
            let a = HeightField::generate(96, st, 11);
            assert_eq!(a.h, HeightField::generate(96, st, 11).h);
            assert_ne!(a.h, HeightField::generate(96, st, 12).h);
            assert!(a.h.iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn alpine_styles_drop_only_at_the_edges() {
        for st in [TerrainStyle::Alpine, TerrainStyle::Range] {
            let hf = HeightField::generate(128, st, 5);
            let (rim, mid) = rim_and_middle(&hf);
            assert!(rim < 0.01, "{st:?} rim {rim}");
            assert!(mid > 0.15, "{st:?} middle {mid}");
        }
        // with no falloff the land runs on to the edges
        let open = HeightField::generate_with(128, TerrainStyle::Range, 5, Falloff::None);
        assert!(rim_and_middle(&open).0 > 0.05);
    }

    #[test]
    fn edges_only_keeps_a_classic_style_high_off_centre() {
        // round falloff empties the corners; edges-only keeps land there
        let corner = |hf: &HeightField| {
            let n = hf.n;
            let mut s = 0.0;
            for j in n * 18 / 100..n * 26 / 100 {
                for i in n * 18 / 100..n * 26 / 100 {
                    s += hf.get(i, j);
                }
            }
            s
        };
        let round = HeightField::generate_with(128, TerrainStyle::Ridges, 3, Falloff::Round);
        let edges = HeightField::generate_with(128, TerrainStyle::Ridges, 3, Falloff::Edges);
        assert!(corner(&edges) > corner(&round) * 1.5, "{} vs {}", corner(&edges), corner(&round));
    }
}
