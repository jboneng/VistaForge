//! Lattice value noise in the style of Bryce:
//! one 256-entry permutation table T serves as both hash and lattice values,
//! h1(x) = T[x&255] + (x>>8), h2 = T[(h1+y)&255] + (y>>8), h3 = h2 + z, value = T[h3&255]/255.
//! Plus the basis shapes and octave combiners of the noise editor.
//! The permutation table is our own:
//! ours is a fixed-seed shuffle (estimated).

use super::math::{v3, Vec3};
use std::sync::OnceLock;

fn table() -> &'static [u8; 256] {
    static T: OnceLock<[u8; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u8; 256];
        for (i, v) in t.iter_mut().enumerate() {
            *v = i as u8;
        }
        let mut seed: u32 = 0x2545_F491;
        for i in (1..256).rev() {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let j = ((seed >> 16) as usize) % (i + 1);
            t.swap(i, j);
        }
        t
    })
}

#[inline]
fn lattice(t: &[u8; 256], x: i64, y: i64, z: i64) -> f64 {
    let h1 = t[(x & 255) as usize] as i64 + (x >> 8);
    let h2 = t[((h1 + y) & 255) as usize] as i64 + (y >> 8);
    let h3 = h2 + z;
    t[(h3 & 255) as usize] as f64 * (1.0 / 255.0)
}

#[inline]
fn s_curve(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Value noise in [0,1]. `dim` 1, 2 or 3 axes; `smooth` picks the 3t^2-2t^3 blend
/// (smooth noise) instead of straight-line blending (linear noise).
pub fn value(p: Vec3, dim: u8, smooth: bool) -> f64 {
    let t = table();
    let fl = |c: f64| c.floor();
    let (xf, yf, zf) = (fl(p.x), fl(p.y), fl(p.z));
    let (xi, yi, zi) = (xf as i64, yf as i64, zf as i64);
    let w = |f: f64| if smooth { s_curve(f) } else { f };
    let (fx, fy, fz) = (w(p.x - xf), w(p.y - yf), w(p.z - zf));
    let l = |a: f64, b: f64, f: f64| a + (b - a) * f;
    match dim {
        1 => l(lattice(t, xi, 0, 0), lattice(t, xi + 1, 0, 0), fx),
        2 => {
            let a = l(lattice(t, xi, yi, 0), lattice(t, xi + 1, yi, 0), fx);
            let b = l(lattice(t, xi, yi + 1, 0), lattice(t, xi + 1, yi + 1, 0), fx);
            l(a, b, fy)
        }
        _ => {
            let c = |dx, dy, dz| lattice(t, xi + dx, yi + dy, zi + dz);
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
}

impl Basis {
    pub const ALL: [Basis; 14] = [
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
                lattice(table(), q.x as i64, q.y as i64, q.z as i64)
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
                            let j = v3(lattice(t, x, y, z), lattice(t, x + 37, y + 11, z + 5), if dim >= 3 { lattice(t, x + 5, y + 71, z + 23) } else { 0.0 });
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

/// Octave combiners. Each extra octave halves the point
/// (lower frequency) and grows the weight; results are weighted averages.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Combiner {
    /// mode 0: weight x2 per octave.
    Standard,
    /// mode 1: weight x1.8 per octave.
    Soft,
    /// mode 3: rotated, offset octaves, keep the maximum.
    Max,
    /// mode 6: rotated octaves, keep the minimum.
    Min,
    /// mode 7: rotated octaves multiplied.
    Product,
    /// mode 11: point swirled by the rotated fractal, then mode 1.
    Swirl,
}

impl Combiner {
    pub const ALL: [Combiner; 6] = [
        Combiner::Standard,
        Combiner::Soft,
        Combiner::Max,
        Combiner::Min,
        Combiner::Product,
        Combiner::Swirl,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Combiner::Standard => "Standard",
            Combiner::Soft => "Soft",
            Combiner::Max => "Maximum",
            Combiner::Min => "Minimum",
            Combiner::Product => "Product",
            Combiner::Swirl => "Swirl",
        }
    }
}

fn rot_z(p: Vec3, a: f64, offset: f64) -> Vec3 {
    let (s, c) = a.sin_cos();
    v3(c * p.x - s * p.y + offset, s * p.x + c * p.y + offset * 0.7, p.z + offset * 0.3)
}

/// Evaluate a basis with `octaves` (0..9) extra octaves combined by `mode`. Range [0,1].
pub fn octaves(basis: Basis, p: Vec3, dim: u8, octaves: u32, mode: Combiner) -> f64 {
    let octaves = octaves.min(9);
    match mode {
        Combiner::Standard | Combiner::Soft | Combiner::Swirl => {
            let grow = if mode == Combiner::Standard { 2.0 } else { 1.8 };
            let mut q = p;
            if mode == Combiner::Swirl {
                let a = std::f64::consts::TAU * rotated_fractal(p * 0.25);
                q = q + v3(a.cos(), a.sin(), 0.0) * 0.5;
            }
            let mut sum = basis.eval(q, dim);
            let mut wsum = 1.0;
            let mut w = 1.0;
            for _ in 0..octaves {
                q = q * 0.5;
                w *= grow;
                sum += basis.eval(q, dim) * w;
                wsum += w;
            }
            sum / wsum
        }
        Combiner::Max | Combiner::Min | Combiner::Product => {
            let mut acc = basis.eval(p, dim);
            let mut q = p;
            for i in 0..octaves {
                q = rot_z(q * 0.5, 1.047, 13.7 * (i + 1) as f64);
                let v = basis.eval(q, dim);
                acc = match mode {
                    Combiner::Max => acc.max(v),
                    Combiner::Min => acc.min(v),
                    _ => acc * (0.5 + v),
                };
            }
            acc.clamp(0.0, 1.0)
        }
    }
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
