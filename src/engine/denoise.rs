//! Denoising: an edge-aware à-trous wavelet filter (after SVGF), guided by what the camera sees
//! at each pixel: the first surface's colour, which way it faces and how far it is.
//!
//! The picture is first divided by the surface colour, so what gets smoothed is the light
//! falling on each surface and its textures stay sharp; then five rounds of a 5 x 5 blur, each
//! reaching twice as far (1, 2, 4, 8, 16 pixels), each weighing a neighbour down where it faces
//! another way, lies at another depth, has another colour or is lit very differently. At the end
//! the surface colours are put back.

use super::geometry::World;
use super::math::{Vec3, v3};
use rayon::prelude::*;

/// What the filter is guided by, per pixel.
pub struct Guides {
    pub width: usize,
    pub height: usize,
    /// The surface colour (white for mirrors, glass and the sky).
    pub albedo: Vec<Vec3>,
    /// The surface's normal, facing the camera (zero for the sky).
    pub normal: Vec<Vec3>,
    /// How much of the pixel is a mirror or glass (0..1): what shows there is sharp detail
    /// from elsewhere, so that much of it is left as it is.
    pub clear: Vec<f64>,
    /// Distance to the surface (infinite for the sky).
    pub depth: Vec<f64>,
}

impl Guides {
    /// One ray through the middle of each pixel of the picture the settings describe.
    pub fn trace(world: &World, width: u32, height: u32) -> Guides {
        let (w, h) = (width as usize, height as usize);
        let aspect = width as f64 / height as f64;
        let cam = &world.scene.camera;
        let rows: Vec<Vec<(Vec3, Vec3, f64, f64)>> = (0..h)
            .into_par_iter()
            .map(|y| {
                (0..w)
                    .map(|x| {
                        let u = x as f64 / width as f64 - 0.5;
                        let v = -(y as f64 / height as f64 - 0.5);
                        let ray = cam.ray_aimed(&world.aim, u, v, aspect, None);
                        super::shade::guide(world, &ray).unwrap_or((Vec3::ONE, Vec3::ZERO, f64::INFINITY, 0.0))
                    })
                    .collect()
            })
            .collect();
        let mut g = Guides { width: w, height: h, albedo: Vec::with_capacity(w * h), clear: Vec::with_capacity(w * h), normal: Vec::with_capacity(w * h), depth: Vec::with_capacity(w * h) };
        for (a, n, d, c) in rows.into_iter().flatten() {
            g.clear.push(c);
            g.albedo.push(a);
            g.normal.push(n);
            g.depth.push(d);
        }
        g
    }
}

/// The B3 spline the à-trous filter spreads by.
const KERNEL: [f64; 5] = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];
/// Rounds of the filter (the last reaches 16 pixels, so a 65-pixel-wide blur in all).
const ROUNDS: u32 = 5;
/// How sharply a turn in the surface stops the blur (cosine to this power).
const NORMAL_POWER: i32 = 64;

fn lum(c: Vec3) -> f64 {
    c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722
}

/// Smooth `color` (row by row, `g.width` wide) in place. `strength` 0..1: how many times a
/// pixel's own noise its neighbours may differ from it in brightness and still be blended
/// (0 leaves the picture as it is).
pub fn denoise(color: &mut [Vec3], g: &Guides, strength: f64) {
    let (w, h) = (g.width, g.height);
    if strength <= 0.0 || color.len() != w * h || w < 3 || h < 3 {
        return;
    }
    let sky = |k: usize| !g.depth[k].is_finite();
    // how fast the depth changes across one pixel here (so a slanting floor isn't cut up)
    let grad: Vec<f64> = (0..w * h)
        .map(|k| {
            if sky(k) {
                return 0.0;
            }
            let (x, y) = (k % w, k / w);
            let mut d = 0.0f64;
            for q in [(x + 1 < w).then(|| k + 1), (x > 0).then(|| k - 1), (y + 1 < h).then(|| k + w), (y > 0).then(|| k - w)].into_iter().flatten() {
                if !sky(q) {
                    d = d.max((g.depth[q] - g.depth[k]).abs());
                }
            }
            d
        })
        .collect();
    // the light on each surface: the picture over its colour
    let demod = |c: Vec3, a: Vec3| v3(c.x / a.x.max(0.02), c.y / a.y.max(0.02), c.z / a.z.max(0.02));
    let mut light: Vec<Vec3> = (0..w * h).map(|k| if sky(k) { color[k] } else { demod(color[k], g.albedo[k]) }).collect();
    // how noisy each pixel is: the spread of brightness among its neighbours on the same
    // surface (alike in facing, depth and colour); brightness differences of a few times that
    // are noise to blend away, bigger ones are real (a shadow's edge)
    let alike = |k: usize, q: usize| !sky(q) && g.normal[k].dot(g.normal[q]) > 0.9 && (g.depth[q] - g.depth[k]).abs() <= grad[k] * 2.0 + g.depth[k] * 1e-3 && (g.albedo[q] - g.albedo[k]).length_sq() < 0.004;
    let noise: Vec<f64> = (0..w * h)
        .into_par_iter()
        .map(|k| {
            if sky(k) {
                return 0.0;
            }
            let (x, y) = ((k % w) as i64, (k / w) as i64);
            let (mut s, mut s2, mut n) = (0.0, 0.0, 0.0);
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (qx, qy) = (x + dx, y + dy);
                    if qx < 0 || qy < 0 || qx >= w as i64 || qy >= h as i64 {
                        continue;
                    }
                    let q = qy as usize * w + qx as usize;
                    if q == k || alike(k, q) {
                        let l = lum(light[q]);
                        (s, s2, n) = (s + l, s2 + l * l, n + 1.0);
                    }
                }
            }
            let mean = s / n;
            (s2 / n - mean * mean).max(0.0).sqrt()
        })
        .collect();
    let spread = 0.5 + 5.0 * strength;
    let mut next = light.clone();
    for round in 0..ROUNDS {
        let step = 1usize << round;
        next.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let k = y * w + x;
                if sky(k) {
                    row[x] = light[k];
                    continue;
                }
                let (n, z, a, l) = (g.normal[k], g.depth[k], g.albedo[k], lum(light[k]));
                let (mut sum, mut total) = (Vec3::ZERO, 0.0);
                for (j, ky) in KERNEL.iter().enumerate() {
                    let qy = y as i64 + (j as i64 - 2) * step as i64;
                    if qy < 0 || qy >= h as i64 {
                        continue;
                    }
                    for (i, kx) in KERNEL.iter().enumerate() {
                        let qx = x as i64 + (i as i64 - 2) * step as i64;
                        if qx < 0 || qx >= w as i64 {
                            continue;
                        }
                        let q = qy as usize * w + qx as usize;
                        if sky(q) {
                            continue;
                        }
                        let mut weight = kx * ky;
                        if q != k {
                            let reach = ((i as f64 - 2.0).abs().max((j as f64 - 2.0).abs())) * step as f64;
                            let wn = n.dot(g.normal[q]).max(0.0).powi(NORMAL_POWER);
                            let wz = (-(g.depth[q] - z).abs() / (grad[k] * reach * 2.0 + z * 1e-3 + 1e-9)).exp();
                            let da = g.albedo[q] - a;
                            let wa = (-da.length_sq() / 0.004).exp();
                            let wl = (-(lum(light[q]) - l).abs() / (spread * noise[k].max(noise[q]) + 1e-3)).exp();
                            weight *= wn * wz * wa * wl;
                        }
                        sum += light[q] * weight;
                        total += weight;
                    }
                }
                row[x] = if total > 0.0 { sum / total } else { light[k] };
            }
        });
        std::mem::swap(&mut light, &mut next);
    }
    for k in 0..w * h {
        if !sky(k) {
            let smooth = light[k].mul_elem(v3(g.albedo[k].x.max(0.02), g.albedo[k].y.max(0.02), g.albedo[k].z.max(0.02)));
            color[k] = smooth.lerp(color[k], g.clear[k].clamp(0.0, 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::math::Rng;

    /// A floor in two colours meeting a wall: the guides, and a noisy picture of it.
    fn scene(w: usize, h: usize) -> (Guides, Vec<Vec3>, Vec<Vec3>) {
        let mut g = Guides { width: w, height: h, albedo: Vec::new(), clear: vec![0.0; w * h], normal: Vec::new(), depth: Vec::new() };
        let (mut clean, mut noisy) = (Vec::new(), Vec::new());
        let mut rng = Rng::new(7);
        for y in 0..h {
            for x in 0..w {
                let wall = x >= w / 2;
                let a = if y < h / 2 { v3(0.8, 0.2, 0.2) } else { v3(0.2, 0.2, 0.8) };
                let n = if wall { v3(-1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
                g.albedo.push(a);
                g.normal.push(n);
                g.depth.push(10.0 + if wall { 0.0 } else { y as f64 * 0.05 });
                let light = if wall { 0.4 } else { 0.9 };
                let c = a * light;
                clean.push(c);
                noisy.push(c * (1.0 + (rng.next_f64() - 0.5) * 0.6));
            }
        }
        (g, clean, noisy)
    }

    fn error(a: &[Vec3], b: &[Vec3]) -> f64 {
        a.iter().zip(b).map(|(p, q)| (*p - *q).length()).sum::<f64>() / a.len() as f64
    }

    #[test]
    fn noise_goes_and_the_edges_stay() {
        let (w, h) = (64, 48);
        let (g, clean, noisy) = scene(w, h);
        let mut out = noisy.clone();
        denoise(&mut out, &g, 0.5);
        let (before, after) = (error(&noisy, &clean), error(&out, &clean));
        assert!(after < before * 0.3, "error {before} -> {after}");
        // either side of the colour edge and of the wall's corner keeps its own colour
        for (k, other) in [(w / 4 + (h / 2 - 1) * w, w / 4 + (h / 2) * w), (w / 2 - 1 + 10 * w, w / 2 + 10 * w)] {
            assert!((out[k] - clean[k]).length() < 0.06 && (out[other] - clean[other]).length() < 0.06, "edge blurred at {k}");
        }
        // strength 0 changes nothing
        let mut same = noisy.clone();
        denoise(&mut same, &g, 0.0);
        assert_eq!(same, noisy);
    }
}
