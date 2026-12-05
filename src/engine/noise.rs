//! Lattice value noise in the style of Bryce:
//! one 256-entry permutation table T serves as both hash and lattice values,
//! h1(x) = T[x&255] + (x>>8), h2 = T[(h1+y)&255] + (y>>8), h3 = h2 + z, value = T[h3&255]/255.
//! Plus the basis shapes and octave combiners of the noise editor.
//! The table is Bryce's own, so lattice noise matches it value for value.

use super::math::{smoothstep as smoothstep_f, v3, Vec3};

/// The lattice table: a permutation of 0..255, used both as hash and as lattice values.
pub(crate) const T: [u8; 256] = [
    0x90, 0xf1, 0x51, 0x22, 0x7e, 0x4f, 0x08, 0xfe, 0xa4, 0x39, 0x82, 0x55, 0x60, 0x0b, 0x34, 0xf8, //
    0x17, 0x15, 0x72, 0x52, 0x36, 0xc5, 0xd3, 0xda, 0x58, 0xc2, 0x95, 0x0f, 0x88, 0x6b, 0x4a, 0x61, //
    0x48, 0x33, 0x80, 0x87, 0xf3, 0x1e, 0xbf, 0x56, 0xa1, 0x73, 0xd1, 0x13, 0x54, 0x45, 0xa8, 0x5e, //
    0x27, 0x35, 0x0c, 0x16, 0xc8, 0xc1, 0xa9, 0xcd, 0x7b, 0xb4, 0xd5, 0x41, 0x00, 0x18, 0x03, 0xcf, //
    0x76, 0x0d, 0x01, 0x8b, 0xc4, 0xeb, 0x8a, 0x3e, 0x1f, 0xc0, 0x32, 0x83, 0xbd, 0xe8, 0x06, 0xdb, //
    0x7d, 0x3f, 0x2c, 0x6f, 0x05, 0x79, 0xe5, 0xe4, 0x9d, 0x28, 0x6c, 0x1b, 0x29, 0x99, 0x5a, 0xae, //
    0x2e, 0x1c, 0xa3, 0x12, 0x6d, 0x98, 0xff, 0x84, 0x4e, 0x94, 0x10, 0xfd, 0x3d, 0x02, 0x40, 0xb7, //
    0x7f, 0x21, 0xc3, 0xac, 0xdd, 0x47, 0xe9, 0xd4, 0x92, 0xab, 0x7a, 0x9c, 0xcb, 0x64, 0xc9, 0x66, //
    0xd8, 0x8d, 0x14, 0x68, 0x69, 0xf7, 0x53, 0xb1, 0x89, 0x6e, 0x3b, 0xb0, 0x57, 0xe1, 0x8f, 0xad, //
    0xa7, 0x09, 0xbc, 0xe2, 0x62, 0xf2, 0x67, 0xfa, 0x1d, 0x30, 0x44, 0xbb, 0x5f, 0x5b, 0x37, 0x91, //
    0xca, 0x42, 0x19, 0x97, 0xba, 0x38, 0x63, 0xd6, 0x8c, 0x2f, 0x3c, 0x07, 0xc6, 0xd0, 0x3a, 0xed, //
    0x59, 0xec, 0xef, 0xe3, 0x4d, 0x4b, 0x43, 0xdc, 0x86, 0x5c, 0xb6, 0xb9, 0x65, 0x85, 0xaa, 0x9e, //
    0xb3, 0xb8, 0x6a, 0x0a, 0x4c, 0x11, 0x46, 0x0e, 0x96, 0x26, 0x2b, 0xde, 0xc7, 0xa2, 0xdf, 0x20, //
    0xe7, 0x77, 0xb5, 0xf4, 0xa0, 0xa6, 0xf0, 0x1a, 0xd9, 0xce, 0xfb, 0x31, 0xa5, 0x5d, 0x25, 0xbe, //
    0xd2, 0x70, 0x8e, 0xee, 0xcc, 0xea, 0x9b, 0x49, 0xfc, 0xaf, 0x9f, 0x50, 0x04, 0xe6, 0x78, 0x71, //
    0x23, 0x9a, 0x24, 0x2a, 0xf6, 0xd7, 0x81, 0xe0, 0x75, 0x2d, 0x93, 0xf5, 0x74, 0xf9, 0x7c, 0xb2, //
];

fn table() -> &'static [u8; 256] {
    &T
}

/// The time coordinate set for this thread (see `Evolve::with`): read once for a whole noise
/// value, not at each of its lattice points.
#[inline]
fn evolving() -> Option<(f64, u32)> {
    EVOLVING.with(|w| w.get())
}

#[inline]
fn lattice(t: &[u8; 256], ev: Option<(f64, u32)>, x: i64, y: i64, z: i64) -> f64 {
    let h1 = t[(x & 255) as usize] as i64 + (x >> 8);
    let h2 = t[((h1 + y) & 255) as usize] as i64 + (y >> 8);
    let h3 = h2 + z;
    match ev {
        None => t[(h3 & 255) as usize] as f64 * (1.0 / 255.0),
        Some((w, period)) => {
            // a fourth, time axis: each lattice point glides from one random value to the next
            // as w grows, at its own phase (so they never all change at once); with a period,
            // the values come round again after `period` steps, an exact loop
            let phase = t[((h3 + 77) & 255) as usize] as f64 * (1.0 / 255.0);
            let ww = w + phase;
            let k = ww.floor();
            let s = s_curve(ww - k);
            let layer = |k: i64| {
                let k = if period > 0 { k.rem_euclid(period as i64) } else { k };
                t[((h3 + k * 151 + 13) & 255) as usize] as f64 * (1.0 / 255.0)
            };
            let k = k as i64;
            let (a, b) = (layer(k), layer(k + 1));
            a + (b - a) * s
        }
    }
}

thread_local! {
    /// The time coordinate of the pattern being evaluated on this thread, and the period it
    /// loops with (0 = never). None outside an evolving pattern.
    static EVOLVING: std::cell::Cell<Option<(f64, u32)>> = const { std::cell::Cell::new(None) };
}

/// How a procedural pattern (a texture or a volume's wisps) changes over time, on its own:
/// it churns (every part of it slowly turns into something else) and flows (drifts along).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Evolve {
    /// How fast the pattern changes: about this many new patterns per second (0 = still).
    pub churn: f64,
    /// Drift of the pattern, in pattern units per second.
    pub flow: Vec3,
    /// Churn in whole cycles over the animation, so the last frame leads back into the first
    /// (a drift never comes back, so a looped pattern does not flow).
    pub looped: bool,
    /// The moment shown and the animation's length, set for each picture (never saved).
    #[serde(skip)]
    pub time: f64,
    #[serde(skip)]
    pub length: f64,
}

impl Default for Evolve {
    fn default() -> Self {
        Evolve { churn: 0.0, flow: Vec3::ZERO, looped: true, time: 0.0, length: 0.0 }
    }
}

impl Evolve {
    /// Whether the pattern changes over time at all.
    pub fn active(&self) -> bool {
        self.churn > 0.0 || (!self.looped && self.flow.length() > 0.0)
    }

    /// The time coordinate now and its period, or None without churn.
    fn coordinate(&self) -> Option<(f64, u32)> {
        if self.churn <= 0.0 {
            return None;
        }
        if self.looped && self.length > 0.0 {
            let period = (self.churn * self.length).round().max(1.0) as u32;
            Some((period as f64 * self.time / self.length, period))
        } else {
            Some((self.churn * self.time, 0))
        }
    }

    /// How far the pattern has drifted by now.
    pub fn shift(&self) -> Vec3 {
        if self.looped {
            Vec3::ZERO
        } else {
            self.flow * self.time
        }
    }

    /// Evaluate `f` with the pattern's noise at its current moment.
    pub fn with<R>(&self, f: impl FnOnce() -> R) -> R {
        let Some(c) = self.coordinate() else { return f() };
        let before = EVOLVING.with(|w| w.replace(Some(c)));
        let r = f();
        EVOLVING.with(|w| w.set(before));
        r
    }
}

#[inline]
fn s_curve(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Value noise in [0,1]. `dim` 1, 2 or 3 axes; `smooth` picks the 3t^2-2t^3 blend
/// (smooth noise) instead of straight-line blending (linear noise).
pub fn value(p: Vec3, dim: u8, smooth: bool) -> f64 {
    let t = table();
    let ev = evolving();
    let fl = |c: f64| c.floor();
    let (xf, yf, zf) = (fl(p.x), fl(p.y), fl(p.z));
    let (xi, yi, zi) = (xf as i64, yf as i64, zf as i64);
    let w = |f: f64| if smooth { s_curve(f) } else { f };
    let (fx, fy, fz) = (w(p.x - xf), w(p.y - yf), w(p.z - zf));
    let l = |a: f64, b: f64, f: f64| a + (b - a) * f;
    match dim {
        1 => l(lattice(t, ev, xi, 0, 0), lattice(t, ev, xi + 1, 0, 0), fx),
        2 => {
            let a = l(lattice(t, ev, xi, yi, 0), lattice(t, ev, xi + 1, yi, 0), fx);
            let b = l(lattice(t, ev, xi, yi + 1, 0), lattice(t, ev, xi + 1, yi + 1, 0), fx);
            l(a, b, fy)
        }
        _ => {
            let c = |dx, dy, dz| lattice(t, ev, xi + dx, yi + dy, zi + dz);
            let x00 = l(c(0, 0, 0), c(1, 0, 0), fx);
            let x10 = l(c(0, 1, 0), c(1, 1, 0), fx);
            let x01 = l(c(0, 0, 1), c(1, 0, 1), fx);
            let x11 = l(c(0, 1, 1), c(1, 1, 1), fx);
            l(l(x00, x10, fy), l(x01, x11, fy), fz)
        }
    }
}

/// Linear 3D value noise.
pub fn value3(p: Vec3) -> f64 {
    value(p, 3, false)
}

/// Smooth 3D value noise.
pub fn smooth3(p: Vec3) -> f64 {
    value(p, 3, true)
}

/// Rotated four-octave fractal: frequencies 2, 1, 0.5, 0.25, weights 1,2,4,8 /15,
/// octaves rotated 0, 60, 120 and 225 degrees around z. Range [0,1].
pub fn rotated_fractal(p: Vec3) -> f64 {
    let (x, y, z) = (p.x, p.y, p.z);
    let o1 = smooth3(v3(2.0 * x, 2.0 * y, 2.0 * z));
    let o2 = smooth3(v3(0.5 * x + 0.866 * y, 0.5 * y - 0.866 * x, z));
    let o3 = smooth3(v3(-0.25 * x + 0.433 * y, -0.25 * y - 0.433 * x, 0.5 * z));
    let o4 = smooth3(v3(-0.177 * x - 0.177 * y, 0.177 * x - 0.177 * y, 0.25 * z));
    (o1 + 2.0 * o2 + 4.0 * o3 + 8.0 * o4) / 15.0
}

/// Noise basis shapes.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Basis {
    /// 1: per-axis (1 - sin c) / 2 multiplied.
    Waves,
    /// 3: triangle / hex tiling from three axes at 0 and +-60 degrees.
    Tiles,
    /// 4: un-blended random cells at floor(c / pi).
    Cells,
    /// 5: linear value noise.
    Linear,
    /// 6: smooth value noise.
    Smooth,
    /// 9: rotated four-octave fractal.
    Fractal,
    /// 21: crack / vein ridges (estimated shape).
    Veins,
    /// Round blobs scattered at random: the nearest of the jittered points in nearby cells.
    Spots,
    /// Marble: bands of a sine wave bent by fractal noise.
    Marble,
    /// Rings around the origin: a sine of the distance.
    Rings,
    /// Alternating squares (cubes in 3D).
    Checker,
    /// Square tiles: bright faces with dark grout lines.
    Squares,
    /// 0: no noise, a flat 0.5.
    Constant,
    /// 2: fine blocky speckle: floor(c * 512) mod 3217 parity per axis, combined by XOR.
    Speckle,
    /// Sharp crests: one minus the distance from the middle of smooth noise, squared. With
    /// octaves, jagged mountain-rock ridges.
    Ridges,
    /// Soft rounded lumps: the distance from the middle of smooth noise.
    Billows,
    /// Fractal noise pushed around by two layers of itself: swirled, flowing sediment, lava
    /// and marbled rock.
    Warped,
    /// Plates parted by thin cracks (dark) along the borders of random cells: dry mud,
    /// crazed rock, basalt columns.
    Cracks,
    /// Layered rock: bands along the up axis, each its own shade, with fine layers inside and
    /// edges bent by noise. Turn the component to tilt the layers.
    Strata,
    /// Small rounded stones of mixed sizes, bright tops on dark ground: scree, gravel, pebbles.
    Pebbles,
    /// Long streaks running up and down: weathering stains and erosion marks on cliffs.
    Streaks,
    /// One of Bryce's own shapes, by its number in Bryce's list (see bryce_noise.rs);
    /// numbers without a shape of their own fall back to the smooth noise.
    Bryce(u8),
}

impl Basis {
    pub const ALL: [Basis; 21] = [
        Basis::Smooth,
        Basis::Linear,
        Basis::Fractal,
        Basis::Waves,
        Basis::Tiles,
        Basis::Cells,
        Basis::Veins,
        Basis::Spots,
        Basis::Marble,
        Basis::Rings,
        Basis::Checker,
        Basis::Squares,
        Basis::Constant,
        Basis::Speckle,
        Basis::Ridges,
        Basis::Billows,
        Basis::Warped,
        Basis::Cracks,
        Basis::Strata,
        Basis::Pebbles,
        Basis::Streaks,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Basis::Waves => "Waves",
            Basis::Tiles => "Tiles",
            Basis::Cells => "Cells",
            Basis::Linear => "Linear",
            Basis::Smooth => "Smooth",
            Basis::Fractal => "Fractal",
            Basis::Veins => "Veins",
            Basis::Spots => "Spots",
            Basis::Marble => "Marble",
            Basis::Rings => "Rings",
            Basis::Checker => "Checker",
            Basis::Squares => "Squares",
            Basis::Constant => "Flat",
            Basis::Speckle => "Speckle",
            Basis::Ridges => "Ridges",
            Basis::Billows => "Billows",
            Basis::Warped => "Warped fractal",
            Basis::Cracks => "Cracks",
            Basis::Strata => "Strata",
            Basis::Pebbles => "Pebbles",
            Basis::Streaks => "Streaks",
            Basis::Bryce(_) => "Bryce shape",
        }
    }
    pub fn eval(self, p: Vec3, dim: u8) -> f64 {
        match self {
            Basis::Waves => {
                let f = |c: f64| (1.0 - c.sin()) * 0.5;
                match dim {
                    1 => f(p.x),
                    2 => f(p.x) * f(p.y),
                    _ => f(p.x) * f(p.y) * f(p.z),
                }
            }
            Basis::Tiles => {
                let par = |c: f64| ((c / std::f64::consts::TAU).floor() as i64).rem_euclid(2);
                let a = par(p.x);
                let b = par(0.5 * p.x + 0.866 * p.y);
                let c = par(0.5 * p.x - 0.866 * p.y);
                if (a + b + c) % 2 == 1 {
                    1.0
                } else {
                    0.0
                }
            }
            Basis::Cells => {
                let k = 1.0 / std::f64::consts::PI;
                let q = v3((p.x * k).floor(), (p.y * k).floor(), if dim >= 3 { (p.z * k).floor() } else { 0.0 });
                lattice(table(), evolving(), q.x as i64, q.y as i64, q.z as i64)
            }
            Basis::Linear => value(p, dim, false),
            Basis::Smooth => value(p, dim, true),
            Basis::Fractal => rotated_fractal(p),
            Basis::Veins => {
                let m = value(p * 0.5, dim, true);
                let ridge = (-((2.0 * m - 1.0) * 9.0).powi(2)).exp();
                (1.0 - ridge - 0.15 * value(p * 4.0, dim, true)).clamp(0.0, 1.0)
            }
            Basis::Spots => {
                // one point per cell, jittered; the value falls from 1 at a point to 0 at
                // the edge of its spot (radius ~0.45 cell)
                let t = table();
                let ev = evolving();
                // cells pi wide, like the other cell-based shapes
                let p = p * (1.0 / std::f64::consts::PI);
                let q = if dim >= 3 { p } else { v3(p.x, p.y, 0.0) };
                let (cx, cy, cz) = (q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64);
                let mut best = f64::INFINITY;
                let zr = if dim >= 3 { -1..=1 } else { 0..=0 };
                for dz in zr {
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let (x, y, z) = (cx + dx, cy + dy, cz + dz);
                            let j = v3(lattice(t, ev, x, y, z), lattice(t, ev, x + 37, y + 11, z + 5), if dim >= 3 { lattice(t, ev, x + 5, y + 71, z + 23) } else { 0.0 });
                            let c = v3(x as f64, y as f64, z as f64) + j * 0.8 + Vec3::splat(0.1);
                            let c = if dim >= 3 { c } else { v3(c.x, c.y, 0.0) };
                            best = best.min((q - c).length());
                        }
                    }
                }
                (1.0 - best / 0.45).clamp(0.0, 1.0)
            }
            Basis::Marble => {
                let turb = rotated_fractal(p * 0.5) * 2.0 - 1.0;
                0.5 + 0.5 * (p.x + 4.0 * turb).sin()
            }
            Basis::Rings => {
                let r = if dim >= 3 { p.length() } else { p.x.hypot(p.y) };
                0.5 + 0.5 * r.sin()
            }
            Basis::Checker => {
                let k = 1.0 / std::f64::consts::PI;
                let s = (p.x * k).floor() as i64 + (p.y * k).floor() as i64 + if dim >= 3 { (p.z * k).floor() as i64 } else { 0 };
                (s.rem_euclid(2)) as f64
            }
            Basis::Constant => 0.5,
            Basis::Ridges => {
                let r = 1.0 - (2.0 * value(p, dim, true) - 1.0).abs();
                r * r
            }
            Basis::Billows => (2.0 * value(p, dim, true) - 1.0).abs().sqrt(),
            Basis::Warped => {
                // two rounds of pushing the point by fractal noise of itself
                let push = |q: Vec3, k: f64| {
                    v3(rotated_fractal(q * 0.5 + v3(1.7 + k, 9.2, 3.1)), rotated_fractal(q * 0.5 + v3(8.3, 2.8 + k, 6.4)), if dim >= 3 { rotated_fractal(q * 0.5 + v3(4.1, 5.5, 7.7 + k)) } else { 0.5 }) * 2.0
                        - v3(1.0, 1.0, if dim >= 3 { 1.0 } else { 0.0 })
                };
                let q = p + push(p, 0.0) * 2.0;
                let r = p + push(q, 13.0) * 2.0;
                // the fractal varies little around its middle: stretch it to fill 0..1
                ((rotated_fractal(r) - 0.5) * 3.0 + 0.5).clamp(0.0, 1.0)
            }
            Basis::Cracks => {
                let (f1, f2, _) = nearest_points(p, dim);
                // the gap between the nearest two points is zero on a border
                ((f2 - f1) / 0.1).clamp(0.0, 1.0).sqrt()
            }
            Basis::Strata => {
                let t = table();
                let ev = evolving();
                // layer edges bent by a slow noise across the layers
                let bend = (value(v3(p.x * 0.1, p.z * 0.1, 0.0), 2, true) - 0.5) * 0.7;
                let h = p.y / std::f64::consts::PI + bend;
                let band = h.floor() as i64;
                let f = h - band as f64;
                let tone = |b: i64| lattice(t, ev, b, 17, 3);
                // a soft step at the bottom of each band into the next one's shade
                let v = tone(band - 1) + (tone(band) - tone(band - 1)) * smoothstep_f(0.0, 0.12, f);
                // fine laminations inside the band
                let fine = value(v3(p.x * 0.3, p.y * 6.0, p.z * 0.3), 3, true);
                (v * 0.8 + fine * 0.2).clamp(0.0, 1.0)
            }
            Basis::Pebbles => {
                let t = table();
                let ev = evolving();
                let q = p * (1.0 / std::f64::consts::PI);
                let q = if dim >= 3 { q } else { v3(q.x, q.y, 0.0) };
                let (cx, cy, cz) = (q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64);
                let zr = if dim >= 3 { -1..=1 } else { 0..=0 };
                // the tallest stone dome over this point; each cell holds a stone of its own size
                let mut best: f64 = 0.0;
                for dz in zr {
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let (x, y, z) = (cx + dx, cy + dy, cz + dz);
                            let c = v3(x as f64, y as f64, z as f64)
                                + v3(lattice(t, ev, x, y, z), lattice(t, ev, x + 37, y + 11, z + 5), if dim >= 3 { lattice(t, ev, x + 5, y + 71, z + 23) } else { 0.0 }) * 0.4
                                + Vec3::splat(0.3);
                            let c = if dim >= 3 { c } else { v3(c.x, c.y, 0.0) };
                            let r = 0.5 + 0.35 * lattice(t, ev, x + 91, y + 3, z + 47);
                            let d = (q - c).length() / r;
                            if d < 1.0 {
                                best = best.max((1.0 - d * d).sqrt() * (0.4 + 0.6 * lattice(t, ev, x + 7, y + 59, z + 13)));
                            }
                        }
                    }
                }
                best
            }
            Basis::Streaks => {
                // smooth noise stretched 15 times along the up axis, sharpened
                let v = value(v3(p.x, p.y * (1.0 / 15.0), p.z), dim, true);
                smoothstep_f(0.2, 0.8, v)
            }
            Basis::Bryce(n) => super::bryce_noise::basis(n as u32, p, dim).unwrap_or_else(|| value(p, dim, true)),
            Basis::Speckle => {
                let par = |c: f64| ((c * 512.0).floor() as i64).rem_euclid(3217) & 1;
                let v = match dim {
                    1 => par(p.x),
                    2 => par(p.x) ^ par(p.y),
                    _ => par(p.x) ^ par(p.y) ^ par(p.z),
                };
                v as f64
            }
            Basis::Squares => {
                // distance to the nearest grout line, as a share of half a tile
                let k = 1.0 / std::f64::consts::PI;
                let edge = |c: f64| {
                    let f = (c * k).rem_euclid(1.0);
                    (f.min(1.0 - f) * 2.0).clamp(0.0, 1.0)
                };
                let e = edge(p.x).min(edge(p.y));
                (e / 0.15).clamp(0.0, 1.0)
            }
        }
    }
}

/// Random points, one per cell pi wide (jittered within it): the distances from `p` to the
/// nearest and the second nearest, in cells, and the nearest one's cell.
fn nearest_points(p: Vec3, dim: u8) -> (f64, f64, (i64, i64, i64)) {
    let t = table();
    let ev = evolving();
    let q = p * (1.0 / std::f64::consts::PI);
    let q = if dim >= 3 { q } else { v3(q.x, q.y, 0.0) };
    let (cx, cy, cz) = (q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64);
    let (mut f1, mut f2, mut cell) = (f64::INFINITY, f64::INFINITY, (0, 0, 0));
    let zr = if dim >= 3 { -1..=1 } else { 0..=0 };
    for dz in zr {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (x, y, z) = (cx + dx, cy + dy, cz + dz);
                let j = v3(lattice(t, ev, x, y, z), lattice(t, ev, x + 37, y + 11, z + 5), if dim >= 3 { lattice(t, ev, x + 5, y + 71, z + 23) } else { 0.0 });
                let c = v3(x as f64, y as f64, z as f64) + j * 0.7 + Vec3::splat(0.15);
                let c = if dim >= 3 { c } else { v3(c.x, c.y, 0.0) };
                let d = (q - c).length();
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                    cell = (x, y, z);
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    (f1, f2, cell)
}

/// Octave combiners (Bryce's noise modes). Each extra octave works on a lower-frequency
/// point; most take a weighted average whose weight grows per octave.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Combiner {
    /// mode 0: point halved, weight x2 per octave.
    Standard,
    /// mode 1: point halved, weight x1.8.
    Soft,
    /// mode 2: point halved, weight x1.5.
    Gentle,
    /// mode 3: rotated, offset octaves (x0.656 / 0.115, z x0.667), weight x1.5, keep the largest.
    Max,
    /// mode 4: ridged: each octave twice the frequency of the last, turned 20 degrees, scaled by
    /// the previous octave's value.
    Ridged,
    /// mode 5: rotated, offset octaves shrunk x0.65, weight x1.8.
    Rotated,
    /// mode 6: rotated, offset octaves shrunk x0.75, keep the smallest.
    Min,
    /// mode 7: rotated, offset octaves shrunk x0.6, multiplied.
    Product,
    /// mode 8: sharp edges: |f(p) - f(p + 0.15)| x (octaves + 8), octaves as mode 1.
    Edge,
    /// mode 9: the shape with its axes swapped and turned, keeping the largest; from three
    /// octaves on, averaged with the same at half scale.
    AxesMax,
    /// mode 10: as mode 9, keeping the smallest.
    AxesMin,
    /// mode 11: point swirled by a twisted noise (radius 12), then mode 1 from half scale.
    Swirl,
    /// mode 12: point x0.95 + 331.33 per octave, keep the largest.
    Peaks,
}

impl Combiner {
    pub const ALL: [Combiner; 13] = [
        Combiner::Standard,
        Combiner::Soft,
        Combiner::Gentle,
        Combiner::Max,
        Combiner::Ridged,
        Combiner::Rotated,
        Combiner::Min,
        Combiner::Product,
        Combiner::Edge,
        Combiner::AxesMax,
        Combiner::AxesMin,
        Combiner::Swirl,
        Combiner::Peaks,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Combiner::Standard => "Standard",
            Combiner::Soft => "Soft",
            Combiner::Gentle => "Gentle",
            Combiner::Max => "Maximum",
            Combiner::Ridged => "Ridged",
            Combiner::Rotated => "Rotated",
            Combiner::Min => "Minimum",
            Combiner::Product => "Product",
            Combiner::Edge => "Edges",
            Combiner::AxesMax => "Turned, largest",
            Combiner::AxesMin => "Turned, smallest",
            Combiner::Swirl => "Swirl",
            Combiner::Peaks => "Peaks",
        }
    }
}

/// The turn and offset Bryce's rotated octave modes apply, then a shrink.
fn turn(p: Vec3, shrink: f64) -> Vec3 {
    v3((425.0 + 0.984 * p.x - 0.173 * p.y) * shrink, (0.173 * p.x + 0.984 * p.y + 733.0) * shrink, (p.z + 523.0) * shrink)
}

/// Evaluate a basis with `octaves` (0..9) extra octaves combined by `mode`. Range [0,1].
pub fn octaves(basis: Basis, p: Vec3, dim: u8, octaves: u32, mode: Combiner) -> f64 {
    octaves_fading(basis, p, dim, octaves, mode, 0.0)
}

/// How far detail of about one unit is smoothed away when a pixel spans `footprint` units:
/// none below half a unit, all of it above one and a half.
fn fade(footprint: f64) -> f64 {
    if footprint <= 0.0 {
        0.0
    } else {
        smoothstep_f(0.5, 1.5, footprint)
    }
}

/// As `octaves`, with pattern detail finer than a pixel (`footprint`, in the pattern's own
/// units; 0 = never) smoothed toward its average. The halving modes fade octave by octave,
/// the finest first; the other modes fade as a whole once even their largest octave is too
/// fine to see.
pub fn octaves_fading(basis: Basis, p: Vec3, dim: u8, octaves: u32, mode: Combiner, footprint: f64) -> f64 {
    let v = octaves_inner(basis, p, dim, octaves, mode, footprint);
    if footprint > 0.0 && !matches!(mode, Combiner::Standard | Combiner::Soft | Combiner::Gentle | Combiner::Swirl) {
        let coarsest = footprint * 0.5f64.powi(octaves.min(9) as i32);
        return v + (0.5 - v) * fade(coarsest);
    }
    v
}

fn octaves_inner(basis: Basis, p: Vec3, dim: u8, octaves: u32, mode: Combiner, footprint: f64) -> f64 {
    let n = octaves.min(9);
    let f = |q: Vec3| basis.eval(q, dim);
    // the halving average shared by modes 0, 1, 2 (and the tail of 11); each octave is twice
    // as large as the last, so it spans half as many pixels-worth of the footprint
    let average = |mut q: Vec3, grow: f64| {
        let mut fp = footprint;
        let faded = |q: Vec3, fp: f64| {
            let k = fade(fp);
            if k >= 1.0 {
                0.5
            } else {
                let v = f(q);
                v + (0.5 - v) * k
            }
        };
        let mut sum = faded(q, fp);
        let (mut w, mut wsum) = (1.0, 1.0);
        for _ in 0..n {
            q = q * 0.5;
            fp *= 0.5;
            w *= grow;
            sum += faded(q, fp) * w;
            wsum += w;
        }
        sum / wsum
    };
    match mode {
        Combiner::Standard => average(p, 2.0),
        Combiner::Soft => average(p, 1.8),
        Combiner::Gentle => average(p, 1.5),
        Combiner::Max => {
            let mut v = f(p);
            if n == 0 {
                return v;
            }
            let (mut q, mut w) = (p, 1.0);
            for _ in 0..n {
                q = v3(425.0 + 0.656 * q.x - 0.115_333_333_33 * q.y, 0.656 * q.y + 0.115_333_333_33 * q.x + 733.0, 523.0 + 0.6666 * q.z);
                w *= 1.5;
                v = v.max(f(q) * w);
            }
            v / w
        }
        Combiner::Ridged => {
            if n == 0 {
                return f(p);
            }
            let s = 0.5f64.powi((n as i32 - 1).max(1));
            let mut q = p * s;
            let mut prev = f(q);
            let (mut sum, mut w, mut wsum) = (prev, 1.0, 1.0);
            for _ in 0..n {
                let (x, y) = (q.x * 0.9396 - q.y * 0.342, q.y * 0.9396 + q.x * 0.342);
                q = v3(2.0 * x, 2.0 * y, 2.0 * q.z);
                w *= 0.65;
                prev = (prev + 0.1) * f(q) * w;
                sum += prev;
                wsum += w;
            }
            sum / wsum
        }
        Combiner::Rotated => {
            let mut sum = f(p);
            let (mut q, mut w, mut wsum) = (p, 1.0, 1.0);
            for _ in 0..n {
                q = turn(q, 0.65);
                w *= 1.8;
                sum += f(q) * w;
                wsum += w;
            }
            sum / wsum
        }
        Combiner::Min => {
            let (mut v, mut q) = (f(p), p);
            for _ in 0..n {
                q = turn(q, 0.75);
                v = v.min(f(q));
            }
            v
        }
        Combiner::Product => {
            let (mut v, mut q) = (f(p), p);
            for _ in 0..n {
                q = turn(q, 0.6);
                v *= f(q);
            }
            v
        }
        Combiner::Edge => {
            let k = (n + 8) as f64;
            let edge = |q: Vec3| ((f(q) - f(q + Vec3::splat(0.15))) * k).abs().min(1.0);
            let mut sum = edge(p);
            if n == 0 {
                return sum;
            }
            let (mut q, mut w, mut wsum) = (p, 1.0, 1.0);
            for _ in 0..n {
                q = q * 0.5;
                w *= 1.8;
                sum += edge(q) * w;
                wsum += w;
            }
            sum / wsum
        }
        Combiner::AxesMax | Combiner::AxesMin => {
            let keep = |a: f64, b: f64| if mode == Combiner::AxesMax { a.max(b) } else { a.min(b) };
            let third = |q: Vec3| if dim == 1 { v3(-q.y, q.x, q.z) } else { v3(q.x, q.z, q.y) };
            let mut v = f(p);
            if n == 0 {
                return v;
            }
            v = keep(v, f(v3(-p.z, p.y, p.x)));
            if n == 1 {
                return v;
            }
            v = keep(v, f(third(p)));
            if n == 2 {
                return v;
            }
            let h = p * 0.5;
            let mut w = f(h);
            if n >= 4 {
                w = keep(w, f(v3(-h.z, h.y, h.x)));
            }
            if n >= 5 {
                w = keep(w, f(third(h)));
            }
            (v + w) * 0.5
        }
        Combiner::Swirl => {
            // an angle from two turned, twisted smooth noises of the quarter-scale point, then
            // the point moved 12 units that way and halved
            let a = p * 0.25;
            let (mut a1, mut b1) = (0.5 * a.x + 0.866_025 * a.y, -0.866_025 * a.x + 0.5 * a.y);
            super::bryce_noise::twist(&mut a1, &mut b1, 1.2, 2.0);
            let n1 = smooth3(v3(a1, b1, a.z));
            let (mut a2, mut b2) = (-0.176_75 * a.x - 0.176_75 * a.y, 0.176_75 * a.x - 0.176_75 * a.y);
            super::bryce_noise::twist(&mut b2, &mut a2, 1.2, 3.0);
            let n2 = smooth3(v3(a2, b2, a.z * 0.25));
            let ang = (n1 / 3.0 + n2 * 2.0 / 3.0) * std::f64::consts::TAU;
            average(v3((p.x + 12.0 * ang.cos()) * 0.5, (p.y + 12.0 * ang.sin()) * 0.5, p.z * 0.5), 1.8)
        }
        Combiner::Peaks => {
            let (mut v, mut q) = (f(p), p);
            for _ in 0..n {
                q = q * 0.95 + Vec3::splat(331.33);
                v = v.max(f(q));
            }
            v
        }
    }
}

fn rot_z(p: Vec3, a: f64, offset: f64) -> Vec3 {
    let (s, c) = a.sin_cos();
    v3(c * p.x - s * p.y + offset, s * p.x + c * p.y + offset * 0.7, p.z + offset * 0.3)
}

/// Fractal sum used by the terrain generator: octaves get higher in frequency, amplitude `gain`.
pub fn terrain_fbm(x: f64, z: f64, octaves: u32, gain: f64, seed: f64) -> f64 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        let n = smooth3(rot_z(v3(x * freq, z * freq, seed + i as f64 * 1.7), 0.6 * i as f64, 0.0));
        sum += n * amp;
        norm += amp;
        amp *= gain;
        freq *= 2.0;
    }
    sum / norm
}

#[cfg(test)]
mod evolve_tests {
    use super::*;

    fn points() -> Vec<Vec3> {
        (0..40).map(|k| v3(k as f64 * 0.37 - 3.1, (k * 7 % 13) as f64 * 0.61, (k * 5 % 11) as f64 * 0.83 - 2.0)).collect()
    }

    fn at(e: &Evolve, t: f64, p: Vec3) -> f64 {
        let e = Evolve { time: t, ..e.clone() };
        e.with(|| octaves(Basis::Fractal, p, 3, 3, Combiner::Standard))
    }

    fn churning(looped: bool) -> Evolve {
        Evolve { churn: 0.7, flow: Vec3::ZERO, looped, time: 0.0, length: 10.0 }
    }

    #[test]
    fn a_looped_pattern_ends_where_it_began() {
        let e = churning(true);
        for p in points() {
            assert!((at(&e, 0.0, p) - at(&e, 10.0, p)).abs() < 1e-9, "{p:?}");
        }
    }

    #[test]
    fn it_changes_in_between_and_smoothly() {
        for looped in [true, false] {
            let e = churning(looped);
            let moved: f64 = points().iter().map(|&p| (at(&e, 0.0, p) - at(&e, 5.0, p)).abs()).sum::<f64>() / 40.0;
            assert!(moved > 0.02, "the pattern changes ({moved})");
            // one frame at 24 fps changes it only a little
            let step: f64 = points().iter().map(|&p| (at(&e, 2.0, p) - at(&e, 2.0 + 1.0 / 24.0, p)).abs()).fold(0.0, f64::max);
            assert!(step < 0.05, "no jumps between frames ({step})");
        }
    }

    #[test]
    fn a_still_pattern_is_untouched() {
        let still = Evolve::default();
        assert!(!still.active());
        for p in points() {
            assert_eq!(still.with(|| smooth3(p)), smooth3(p));
        }
        // and nothing leaks out of an evolving one
        let e = Evolve { time: 3.0, ..churning(true) };
        let _ = e.with(|| smooth3(v3(1.0, 2.0, 3.0)));
        assert_eq!(EVOLVING.with(|w| w.get()), None);
    }

    #[test]
    fn flow_carries_the_pattern_along() {
        let e = Evolve { churn: 0.0, flow: v3(0.5, 0.0, 0.0), looped: false, time: 4.0, length: 10.0 };
        assert!(e.active());
        assert_eq!(e.shift(), v3(2.0, 0.0, 0.0));
        // a looped pattern can't drift (it would never come back)
        assert_eq!(Evolve { looped: true, ..e }.shift(), Vec3::ZERO);
    }
}

#[cfg(test)]
mod landscape_basis_tests {
    use super::*;

    fn grid(b: Basis, f: impl Fn(f64, f64) -> Vec3) -> Vec<f64> {
        let mut out = Vec::new();
        for j in 0..60 {
            for i in 0..60 {
                out.push(b.eval(f(i as f64 * 0.4, j as f64 * 0.4), 3));
            }
        }
        out
    }

    /// Mean absolute change between neighbours along x, and along y (the up axis).
    fn change(b: Basis) -> (f64, f64) {
        let (mut dx, mut dy) = (0.0, 0.0);
        for j in 0..60 {
            for i in 0..60 {
                let p = v3(i as f64 * 0.4 + 0.13, j as f64 * 0.4 + 0.29, 0.71);
                dx += (b.eval(p + v3(0.3, 0.0, 0.0), 3) - b.eval(p, 3)).abs();
                dy += (b.eval(p + v3(0.0, 0.3, 0.0), 3) - b.eval(p, 3)).abs();
            }
        }
        (dx, dy)
    }

    #[test]
    fn every_new_basis_stays_in_range_and_varies() {
        for b in [Basis::Ridges, Basis::Billows, Basis::Warped, Basis::Cracks, Basis::Strata, Basis::Pebbles, Basis::Streaks] {
            let v = grid(b, |x, y| v3(x, y, 0.5 * x - 0.3 * y));
            assert!(v.iter().all(|x| x.is_finite() && (0.0..=1.0).contains(x)), "{b:?} out of range");
            let (lo, hi) = v.iter().fold((1.0f64, 0.0f64), |(a, c), &x| (a.min(x), c.max(x)));
            assert!(hi - lo > 0.6, "{b:?} spans only {lo}..{hi}");
            assert!(Basis::ALL.contains(&b), "{b:?} missing from the list");
        }
    }

    #[test]
    fn cracks_are_thin_and_pebbles_leave_ground_between() {
        let c = grid(Basis::Cracks, |x, y| v3(x, y, 0.3));
        let dark = c.iter().filter(|v| **v < 0.3).count() as f64 / c.len() as f64;
        assert!(dark > 0.01 && dark < 0.15, "cracks cover {dark}");
        let p = grid(Basis::Pebbles, |x, y| v3(x, y, 0.3));
        let ground = p.iter().filter(|v| **v == 0.0).count() as f64 / p.len() as f64;
        assert!(ground > 0.1 && ground < 0.7, "bare ground {ground}");
    }

    #[test]
    fn strata_and_streaks_follow_the_up_axis() {
        // layers change going up, much less going across; streaks the other way round
        let (ax, ay) = change(Basis::Strata);
        assert!(ay > ax * 2.0, "strata across {ax} up {ay}");
        let (sx, sy) = change(Basis::Streaks);
        assert!(sx > sy * 4.0, "streaks across {sx} up {sy}");
    }
}
