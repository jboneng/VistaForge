//! The noise shapes of Bryce's texture editor (its basis list, numbers 1-26), so that Bryce
//! textures come out the same, on the same lattice table. `dim` is 1, 2 or 3 axes.
//!
//! Each returns a value in 0..1 (a few can exceed 1 briefly; the filter clamps).

use super::math::{v3, Vec3};
use super::noise::{rotated_fractal, value, T};

const PI: f64 = std::f64::consts::PI;
const TAU: f64 = std::f64::consts::TAU;

/// The fixed centres the ripple shape spreads rings from (Bryce's octave offsets).
const CENTRES: [[f64; 3]; 6] = [[-210.0, -207.0, 234.0], [150.0, 310.0, -107.0], [-320.0, 197.0, 326.0], [-70.0, -128.0, 38.0], [-270.0, 453.0, -154.0], [104.0, -300.0, -433.0]];

fn t(i: i64) -> i64 {
    T[(i & 255) as usize] as i64
}

/// 1D lattice value (0..255) at an integer cell.
fn cell1(u: i64) -> f64 {
    t(t(u) + (u >> 8)) as f64
}

/// Smooth 1D lattice noise, 0..255.
fn n1(c: f64) -> f64 {
    let u = c.floor();
    let f = c - u;
    let s = f * f * (3.0 - 2.0 * f);
    let (a, b) = (cell1(u as i64), cell1(u as i64 + 1));
    a + (b - a) * s
}

fn smooth(p: Vec3, dim: u8) -> f64 {
    value(p, dim, true)
}

fn s_curve(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

/// Basis 4: the lattice value of the cell (pi wide) the point is in, un-blended.
pub fn cells(p: Vec3, dim: u8) -> f64 {
    let k = 1.0 / PI;
    let (x, y, z) = ((p.x * k).floor() as i64, (p.y * k).floor() as i64, (p.z * k).floor() as i64);
    let v = match dim {
        1 => t(t(x) + (x >> 8)),
        2 => t(t(x) - y + (x >> 8)),
        _ => t(t(t(x) + (x >> 8) + y) - z + (y >> 8)),
    };
    v as f64 / 255.0
}

/// A triangle wave of period 2 pi: 0 at multiples of 2 pi, 1 halfway.
fn tri(c: f64) -> f64 {
    let m = c.rem_euclid(TAU);
    let v = m / PI;
    if m > PI {
        2.0 - v
    } else {
        v
    }
}

/// Ridges where a 1D noise along any of the given directions runs low: 1 - exp(-v^2).
fn ridges(dirs: &[f64]) -> f64 {
    let m = dirs.iter().map(|&c| n1(c)).fold(f64::INFINITY, f64::min);
    let v = m * (3.0 / 255.0);
    1.0 - (-v * v).exp()
}

/// Twist: move `a` by a smooth 2D noise of (a, b), then `b` by another sampled 205.55 /
/// 125.37 away, both at frequency `f` and strength `amp`.
pub fn twist(a: &mut f64, b: &mut f64, f: f64, amp: f64) {
    *a += amp * value(v3(*a * f, *b * f, 0.0), 2, true);
    *b += amp * value(v3((*a + 205.55) * f, (*b + 125.37) * f, 0.0), 2, true);
}

fn fold(f: f64) -> f64 {
    let f = f.rem_euclid(1.0);
    if f > 0.5 {
        1.0 - f
    } else {
        f
    }
}

/// One jittered point per cell `size` wide; e^(-9.5 d / (size/2)) of the distance to the point
/// in the cell the sample is in.
fn spot_grid(p: Vec3, d: u8, size: i64) -> f64 {
    let (half, quarter) = (size / 2, size / 4);
    let cell = |c: f64| (c / size as f64).floor() as i64;
    let local = |c: f64| c.rem_euclid(size as f64);
    let (ix, iy, iz) = (cell(p.x), cell(p.y), cell(p.z));
    let dist = match d {
        1 => (local(p.x) - (t(t(ix) + (ix >> 8)) % half + quarter) as f64).abs(),
        2 => {
            let h = t(t(ix) + (ix >> 8) + iy);
            let (cx, cy) = (h % half + quarter, t(h + 1) % half + quarter);
            (local(p.x) - cx as f64).hypot(local(p.y) - cy as f64)
        }
        _ => {
            let h = t(t(t(ix) + (ix >> 8) + iy) + (iy >> 8) + iz);
            let k = t(iz + 1 + h);
            let (cx, cy, cz) = (h % half + quarter, k % half + quarter, t(k + 1) % half + quarter);
            v3(local(p.x) - cx as f64, local(p.y) - cy as f64, local(p.z) - cz as f64).length()
        }
    };
    (-(9.5 / half as f64) * dist).exp()
}

/// Randomly subdivided grid: the distance to the nearest cell edge (0..0.5); a cell whose
/// hash is over 128 splits in four, up to three times.
fn split_grid(p: Vec3, d: u8, depth: u32) -> f64 {
    let (ix, iy, iz) = (p.x.floor() as i64, p.y.floor() as i64, p.z.floor() as i64);
    let h = match d {
        1 => t(t(ix) + (ix >> 8)),
        2 => t(t(ix) + (ix >> 8) + iy),
        _ => t(t(t(ix) + (ix >> 8) + iy) + (iy >> 8) + iz),
    };
    if h > 128 && depth < 3 {
        return split_grid(p * 2.0, d, depth + 1);
    }
    match d {
        1 => fold(p.x),
        2 => fold(p.x).min(fold(p.y)),
        _ => fold(p.x).min(fold(p.y)).min(fold(p.z)),
    }
}

/// A point swirled twice by smooth-noise angles (the warp under pebbles).
fn pebble_warp(p: Vec3) -> Vec3 {
    let a = value(p * 0.125, 3, true) * TAU;
    let q = v3(p.x + a.cos(), p.y - a.sin(), p.z);
    let b = value(q * 0.06, 3, true) * TAU;
    v3(q.x + b.cos(), q.y - b.sin(), p.z)
}

/// Domes on alternate cells, each with its own height.
fn domes(p: Vec3, d: u8) -> f64 {
    let s = t(t((p.x * 0.5).floor() as i64) + ((p.y * 0.5).floor() as i64)) as f64 / 256.0;
    let q = p - Vec3::splat(s);
    let (ix, iy, iz) = (q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64);
    let odd = |i: i64| i & 1 != 0;
    let (r2, h) = match d {
        1 => {
            if odd(ix) {
                return 0.0;
            }
            (fold(q.x + 0.5).powi(2), t(t(ix) + (ix >> 8)))
        }
        2 => {
            if odd(ix) || odd(iy) {
                return 0.0;
            }
            (fold(q.x + 0.5).powi(2) + fold(q.y + 0.5).powi(2), t(t(ix) + (ix >> 8) + iy))
        }
        _ => {
            if odd(ix) || odd(iy) || odd(iz) {
                return 0.0;
            }
            (fold(q.x + 0.5).powi(2) + fold(q.y + 0.5).powi(2) + fold(q.z + 0.5).powi(2), t(t(t(ix) + (ix >> 8) + iy) + (iy >> 8) + iz))
        }
    };
    let r2 = r2 * 4.0;
    if r2 >= 1.0 {
        return 0.0;
    }
    let mut v = (1.0 - r2).sqrt();
    if v < 0.5 {
        v *= v + 0.5;
    }
    v * (0.5 + h as f64 / 512.0)
}

/// Vortices: on grids of several sizes, each cell turns the points near its hashed centre.
fn vortex_shift(x: f64, y: f64) -> (f64, f64) {
    let (mut dx, mut dy) = (0.0, 0.0);
    for (size, strength) in [(80i64, 8.0), (170, 6.0), (280, 7.0), (120, -9.0), (320, 12.0)] {
        let (half, quarter) = (size / 2, size / 4);
        let (ix, iy) = ((x / size as f64).floor() as i64, (y / size as f64).floor() as i64);
        let (fx, fy) = (x.rem_euclid(size as f64), y.rem_euclid(size as f64));
        let h = t(t(ix) + (ix >> 8) + iy);
        let (cx, cy) = (h % half + quarter, t(h + 1) % half + quarter);
        let reach = (((half - cx).pow(2) + (half - cy).pow(2)) as f64).sqrt().floor();
        let (ox, oy) = (fx - cx as f64, fy - cy as f64);
        let dist = ox.hypot(oy);
        if reach > 0.0 && dist <= reach {
            let a = ((reach - dist) / reach).powi(4) * strength;
            let (s, c) = a.sin_cos();
            dx += c * ox - s * oy - ox;
            dy += oy * c + s * ox - oy;
        }
    }
    (dx, dy)
}

/// A spiky 1D lattice: only every `k`th cell has a value (0..255), smoothly blended.
fn sparse(c: f64, k: i64) -> f64 {
    let u = c.floor() as i64;
    let f = c - u as f64;
    let at = |i: i64| if i.rem_euclid(k) == 0 { cell1(i) } else { 0.0 };
    let (a, b) = (at(u), at(u + 1));
    a + (b - a) * s_curve(f)
}

/// Bryce's basis `n` at `p`, or None where we use our nearest shape instead.
pub fn basis(n: u32, p: Vec3, dim: u8) -> Option<f64> {
    let d = dim.clamp(1, 3);
    Some(match n {
        // strata: a triangle wave across bands pushed about by 1D noise
        7 => {
            let k = 8.0 / 255.0;
            match d {
                1 => tri(p.x + n1(p.x) * k),
                2 => tri(p.x + p.y + (n1(p.x) + n1(p.y)) * k),
                _ => tri(p.x + p.y + p.z + (n1(p.x) + n1(p.y) + n1(p.z)) * k),
            }
        }
        // the fractal of a point stirred by vortices
        8 => {
            let (dx, dy) = vortex_shift(p.x, p.y);
            let mut q = v3(p.x + dx, p.y + dy, p.z);
            if d == 3 {
                // and a slower turn in the x / z plane
                let a = p.x.hypot(p.z) * 0.2 + 2.0;
                let (s, c) = a.sin_cos();
                q.x += (c * p.x - s * p.z) * 0.2;
                q.z += (p.z * c + s * p.x) * 0.2;
            }
            rotated_fractal(q)
        }
        // two twisted, turned smooth noises
        10 => {
            let (mut a, mut b) = (0.5 * p.x + 0.866_025 * p.y, 0.5 * p.y - 0.866_025 * p.x);
            twist(&mut a, &mut b, 1.2, 2.0);
            let n1v = smooth(v3(a, b, p.z), d) * (1.0 / 3.0);
            let (mut a2, mut b2) = (-0.176_75 * p.x - 0.176_75 * p.y, 0.176_75 * p.x - 0.176_75 * p.y);
            twist(&mut b2, &mut a2, 1.2, 3.0);
            n1v + smooth(v3(a2, b2, p.z * 0.25), d) * (2.0 / 3.0)
        }
        // two offset spot grids
        11 => {
            let q = p * 2.5;
            (spot_grid(q, d, 20) + spot_grid(q + v3(210.31, -210.35, 210.37), d, 20)).min(1.0)
        }
        13 => cells(p, d),
        // cracks: sparse spike lines along noise-warped coordinates
        21 => {
            let h = p * 0.5;
            let s0 = smooth(v3(h.x, h.z, h.y), 2);
            let q = h * 0.2;
            let w10 = s0 + smooth(v3(q.z, q.x, q.y), 3) * 8.0;
            let w18 = s0 + smooth(v3(q.x, q.z, q.y + 12.7), 3) * 7.0;
            let mut m = sparse(w10 + h.y + 2.5, 8);
            if d >= 2 {
                m = m.max(sparse(h.x + w18, 4));
            }
            if d == 3 {
                m = m.max(sparse(h.z + w10, 4));
            }
            let r = (255.0 - m) * 0.015_686_274_51;
            let v = 1.0 - (-r * r).exp() - smooth(p, 3) * 0.2;
            (v - sparse(h.y + w18, 4) / 255.0 * smooth(v3(p.x, p.z, p.y) * 0.75, 3)).max(0.0)
        }
        // pebbles: domes swirled, the highest of several offset samples
        23 => {
            let mut v = domes(pebble_warp(p), d).max(domes(pebble_warp(p + v3(9.0, 120.0, 332.0)), d));
            if d == 3 {
                v = v.max(domes(pebble_warp(p + v3(822.5, 821.5, 441.0)), d)).max(domes(pebble_warp(p + v3(321.5, 555.5, 842.5)), d));
            }
            v
        }
        // a randomly subdivided grid
        24 => 2.0 * split_grid(v3(0.5 + 0.25 * p.x, 0.5 + 0.25 * p.y, 0.875 + 0.25 * p.z), d, 1),
        4 => cells(p, d),
        // bubbles: sines whose scale doubles inside cells that pass 0.1, 0.6, 0.9
        12 => {
            let mut q = (p + Vec3::ONE) * 0.5;
            if cells(q, d) > 0.1 {
                q = q * 2.0;
                if cells(q, d) > 0.6 {
                    q = q * 2.0;
                    if cells(q, d) > 0.9 {
                        q = q * 2.0;
                    }
                }
            }
            match d {
                1 => q.x.sin().abs(),
                2 => (q.x.sin() * q.y.sin()).abs(),
                _ => (q.x.sin() * q.y.sin() * q.z.sin()).abs(),
            }
        }
        // ridges along one direction (or the lower of two)
        14 => match d {
            1 => ridges(&[p.x]),
            2 => ridges(&[p.x, p.y]),
            _ => ridges(&[p.x, p.y, p.z]),
        },
        // two scales of smooth noise folded into veins
        15 => {
            let s = smooth(p * 0.25, d);
            let v = (smooth(p, d) * 0.4 + s * 1.5 - 0.5).clamp(0.0, 1.0);
            let v = s_curve(s_curve(v));
            let v = ((s_curve(v) - 0.5) * 2.3).abs().clamp(0.0, 1.0);
            s_curve(s_curve(v))
        }
        // ridges along directions 60 degrees apart
        16 => match d {
            1 => ridges(&[p.x]),
            2 => ridges(&[p.x, 0.5 * p.x - 0.866_025 * p.y]),
            _ => ridges(&[p.x, 0.5 * p.x - 0.866_025 * p.y, 0.5 * p.z + 0.866_025 * p.y]),
        },
        // ripples: rings around six far centres, each finer and fainter
        17 => {
            let (mut sum, mut w, mut f) = (0.0, 0.2, 0.7);
            for c in CENTRES {
                let r = match d {
                    1 => (p.x - c[0]).abs(),
                    2 => (p.x - c[0]).hypot(p.y - c[1]),
                    _ => (p - v3(c[0], c[1], c[2])).length(),
                };
                sum += ((r * f).sin() + 1.0) * w;
                f *= 1.0 / 0.7;
                w *= 0.7;
            }
            sum.min(1.0)
        }
        // a 1D noise run along two turned smooth noises
        18 => {
            let a = smooth(p, d);
            let b = smooth(v3(-0.25 * p.x + 0.433_018 * p.y, -0.25 * p.y - 0.433_018 * p.x, p.z), d);
            (n1((a + b) * 16.0) / 255.0).clamp(0.0, 1.0)
        }
        // triangle waves multiplied across the axes
        19 => match d {
            1 => tri(p.x),
            2 => tri(p.x) * tri(p.y),
            _ => tri(p.x) * tri(p.y) * tri(p.z),
        },
        // two scales of smooth noise, sharpened three times
        20 => {
            let v = (smooth(p * 0.25, d) * 1.5 + smooth(p, d) * 0.5 - 0.5).clamp(0.0, 1.0);
            s_curve(s_curve(s_curve(v)))
        }
        // smooth noises warping each other
        22 => match d {
            1 => {
                let a = smooth(p, 1);
                let b = smooth(v3(77.33 + p.x * 1.2, p.y, p.z), 1);
                let m = smooth(v3(177.66 + p.x * 0.075, p.y, p.z), 1);
                (b - a) * m + a
            }
            _ => {
                let q = v3(0.5 * p.x + 0.866_025 * p.y, -0.866_025 * p.x + 0.5 * p.y, p.z) * 0.0333;
                let k = (smooth(q, d) + 1.0) * 0.5;
                let s = (smooth(q + Vec3::splat(123.15), d) + 2.0) * 0.5;
                let a = smooth(p * s, d);
                let b = smooth(v3(0.5 * p.x - 0.866_025 * p.y, 0.866_025 * p.x + 0.5 * p.y, p.z) * k, d);
                let m = smooth(v3(0.866_025 * p.y + 0.5 * p.x, 0.5 * p.x - 0.866_025 * p.y, p.z) * 0.33, d);
                (b - a) * m + a
            }
        },
        // distance from the origin, up to 1
        25 => match d {
            1 => p.x.abs(),
            2 => p.x.hypot(p.y),
            _ => p.length(),
        }
        .min(1.0),
        9 => rotated_fractal(p),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_stay_in_range() {
        let mut rng = crate::engine::math::Rng::new(3);
        for n in 1..=26 {
            for d in 1..=3 {
                for _ in 0..200 {
                    let p = v3(rng.next_f64() * 60.0 - 30.0, rng.next_f64() * 60.0 - 30.0, rng.next_f64() * 60.0 - 30.0);
                    if let Some(v) = basis(n, p, d) {
                        assert!(v.is_finite() && (-1e-9..=1.0 + 1e-9).contains(&v), "basis {n} dim {d}: {v}");
                    }
                }
            }
        }
    }
}
