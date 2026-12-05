//! Data about the shape of a terrain, for landscape materials: where its ridges and hollows
//! are, where water would gather and run, how wet the ground would be, and how hidden each
//! point is from the open sky.
//!
//! Everything is worked out from the heights alone, so it is the same however the terrain
//! was made (generated, eroded, painted, imported) and needs nothing saved: the maps are built
//! the first time they are asked for and dropped whenever the heights change.
//!
//! Heights are treated as if the terrain were 0.3 times as tall as it is wide (the proportion
//! the erosion uses too), so the maps do not depend on how the object is scaled.

use rayon::prelude::*;

/// How tall a terrain is taken to be, relative to its width.
const RELIEF: f32 = 0.3;
/// The occlusion map is worked out at most this many cells across, then smoothly sampled.
const OCCLUSION_GRID: usize = 256;

/// The maps of one height field, all `n` x `n` like its heights (except `occlusion`).
#[derive(Debug)]
pub struct TerrainMaps {
    n: usize,
    /// Ridges positive, hollows negative, about -1..1.
    curvature: Vec<f32>,
    /// How much of the land drains through each point, 0 (a peak) to 1 (the main river).
    flow: Vec<f32>,
    /// Topographic wetness: lots of water arriving and a gentle slope to lose it, 0..1.
    wetness: Vec<f32>,
    /// How much of the sky each point sees past the surrounding land, 1 open, 0 enclosed.
    occlusion: Vec<f32>,
    on: usize,
}

/// The maps at one point of the terrain.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TerrainData {
    pub curvature: f64,
    pub flow: f64,
    pub wetness: f64,
    pub occlusion: f64,
}

/// Which map, for showing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Map {
    Curvature,
    Flow,
    Wetness,
    Occlusion,
}

impl Map {
    pub const ALL: [Map; 4] = [Map::Curvature, Map::Flow, Map::Wetness, Map::Occlusion];
    pub fn label(self) -> &'static str {
        match self {
            Map::Curvature => "Ridges and hollows",
            Map::Flow => "Water flow",
            Map::Wetness => "Wetness",
            Map::Occlusion => "Open sky",
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            Map::Curvature => "Light on ridges and crests, dark in hollows and gullies",
            Map::Flow => "How much rain would run through each point: bright lines are the streams and rivers",
            Map::Wetness => "Where water collects and stays: valley floors and gentle slopes below a big catchment",
            Map::Occlusion => "How much of the sky each point sees: dark in narrow valleys and at the foot of cliffs",
        }
    }
}

impl TerrainMaps {
    /// Build every map from heights `h` (0..1, row by row, `n` x `n`).
    pub fn build(n: usize, h: &[f32]) -> TerrainMaps {
        let cell = 1.0 / (n - 1).max(1) as f32;
        // heights in the same units as the grid spacing
        let z: Vec<f32> = h.iter().map(|v| v * RELIEF).collect();
        let curvature = curvature(n, &z);
        let (flow_raw, flow, lake) = flow(n, &z, cell);
        let wetness = wetness(n, &z, &flow_raw, &lake, cell);
        let (on, occlusion) = occlusion(n, &z);
        TerrainMaps { n, curvature, flow, wetness, occlusion, on }
    }

    /// The maps at local position (`u`, `v`) across the terrain, each 0..1 (-0.5..0.5 in the
    /// object's local x and z, plus a half). Smoothly blended between grid points.
    pub fn at(&self, u: f64, v: f64) -> TerrainData {
        TerrainData {
            curvature: bilinear(&self.curvature, self.n, u, v),
            flow: bilinear(&self.flow, self.n, u, v),
            wetness: bilinear(&self.wetness, self.n, u, v),
            occlusion: bilinear(&self.occlusion, self.on, u, v),
        }
    }

    /// One map as greys, `n` x `n` (curvature: mid-grey is flat).
    pub fn picture(&self, map: Map, size: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(size * size);
        for j in 0..size {
            for i in 0..size {
                let (u, v) = ((i as f64 + 0.5) / size as f64, (j as f64 + 0.5) / size as f64);
                let d = self.at(u, v);
                let g = match map {
                    Map::Curvature => d.curvature * 0.5 + 0.5,
                    Map::Flow => d.flow,
                    Map::Wetness => d.wetness,
                    Map::Occlusion => d.occlusion,
                };
                out.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
        out
    }
}

fn bilinear(m: &[f32], n: usize, u: f64, v: f64) -> f64 {
    let s = (n - 1) as f64;
    let x = (u * s).clamp(0.0, s);
    let y = (v * s).clamp(0.0, s);
    let (i, j) = ((x as usize).min(n.saturating_sub(2)), (y as usize).min(n.saturating_sub(2)));
    let (fx, fy) = (x - i as f64, y - j as f64);
    let at = |a: usize, b: usize| m[b.min(n - 1) * n + a.min(n - 1)] as f64;
    let top = at(i, j) * (1.0 - fx) + at(i + 1, j) * fx;
    let bot = at(i, j + 1) * (1.0 - fx) + at(i + 1, j + 1) * fx;
    top * (1.0 - fy) + bot * fy
}

/// Box blur of radius `r` cells, done along rows then columns (edges clamped).
fn blur(n: usize, src: &[f32], r: usize) -> Vec<f32> {
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0.0; n * n];
        out.par_chunks_mut(n).enumerate().for_each(|(line, row)| {
            let get = |k: i64| {
                let k = k.clamp(0, n as i64 - 1) as usize;
                if horizontal { src[line * n + k] } else { src[k * n + line] }
            };
            let w = (2 * r + 1) as f32;
            let mut sum: f32 = (-(r as i64)..=r as i64).map(get).sum();
            for (k, o) in row.iter_mut().enumerate() {
                *o = sum / w;
                sum += get(k as i64 + r as i64 + 1) - get(k as i64 - r as i64);
            }
        });
        if horizontal {
            out
        } else {
            // the columns were written as rows: turn them back
            let mut t = vec![0.0; n * n];
            for j in 0..n {
                for i in 0..n {
                    t[j * n + i] = out[i * n + j];
                }
            }
            t
        }
    };
    pass(&pass(src, true), false)
}

/// Ridges and hollows: how far each point stands above (ridge) or below (hollow) the land
/// around it, at a fine and a broad scale, scaled so typical features reach about ±0.7.
fn curvature(n: usize, z: &[f32]) -> Vec<f32> {
    let fine = (n / 128).max(1);
    let broad = (n / 32).max(2);
    let a = blur(n, z, fine);
    let b = blur(n, z, broad);
    let raw: Vec<f32> = (0..n * n).map(|k| (z[k] - a[k]) * 0.5 + (z[k] - b[k]) * 0.5).collect();
    let spread = (raw.iter().map(|v| v * v).sum::<f32>() / raw.len() as f32).sqrt().max(1e-9);
    raw.iter().map(|v| (v / (spread * 1.5)).tanh()).collect()
}

/// Flow accumulation: every cell gets one unit of rain, and passes everything it holds to
/// its lower neighbours in proportion to how steeply they lie (multiple-direction flow, so
/// streams spread on open slopes and gather in gullies). Returns the raw cell counts and the
/// map scaled to 0..1 on a log scale, and which cells are lakes (filled hollows).
fn flow(n: usize, z: &[f32], cell: f32) -> (Vec<f32>, Vec<f32>, Vec<bool>) {
    // water fills pits and lakes and spills over, so streams carry on to the edge
    let original = z;
    let z = &fill_pits(n, z, cell);
    let mut order: Vec<usize> = (0..n * n).collect();
    order.sort_unstable_by(|&a, &b| z[b].total_cmp(&z[a]));
    let mut acc = vec![1.0f32; n * n];
    const NB: [(i64, i64, f32); 8] = [(1, 0, 1.0), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0), (1, 1, 1.414_213_5), (-1, 1, 1.414_213_5), (1, -1, 1.414_213_5), (-1, -1, 1.414_213_5)];
    for &k in &order {
        let (i, j) = ((k % n) as i64, (k / n) as i64);
        let mut weights = [0.0f32; 8];
        let mut total = 0.0;
        for (w, &(dx, dy, dist)) in weights.iter_mut().zip(NB.iter()) {
            let (a, b) = (i + dx, j + dy);
            if a < 0 || b < 0 || a >= n as i64 || b >= n as i64 {
                continue;
            }
            let drop = (z[k] - z[b as usize * n + a as usize]) / (dist * cell);
            if drop > 0.0 {
                // a power above 1 favours the steepest way down, so channels stay narrow
                *w = drop.powf(1.5) * dist.recip();
                total += *w;
            }
        }
        if total <= 0.0 {
            continue; // only the edge, where the water leaves the terrain
        }
        let here = acc[k];
        for (w, &(dx, dy, _)) in weights.iter().zip(NB.iter()) {
            if *w > 0.0 {
                let o = (j + dy) as usize * n + (i + dx) as usize;
                acc[o] += here * w / total;
            }
        }
    }
    // on a log scale (rivers carry thousands of times what a slope does), from the 70th
    // percentile up, so open slopes stay dark and the streams stand out
    let logs: Vec<f32> = acc.iter().map(|a| a.ln()).collect();
    let mut sorted = logs.clone();
    sorted.sort_unstable_by(|a, b| a.total_cmp(b));
    let lo = sorted[sorted.len() * 7 / 10];
    let span = (sorted[sorted.len() - 1] - lo).max(1e-6);
    // a filled lake is still water, not a channel across it
    let lake: Vec<bool> = (0..n * n).map(|k| z[k] - original[k] > cell).collect();
    let scaled = (0..n * n).map(|k| if lake[k] { 0.0 } else { ((logs[k] - lo) / span).clamp(0.0, 1.0) }).collect();
    (acc, scaled, lake)
}

/// Raise every pit and closed hollow to the level where water would spill out of it, plus a
/// tiny slope across the filled flat toward the spill point, so every cell drains to the edge
/// (priority flood from the edges inward).
fn fill_pits(n: usize, z: &[f32], cell: f32) -> Vec<f32> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    #[derive(PartialEq)]
    struct Key(f32);
    impl Eq for Key {}
    impl PartialOrd for Key {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Key {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&o.0)
        }
    }
    let step = cell * 1e-3;
    let mut out = z.to_vec();
    let mut done = vec![false; n * n];
    let mut heap = BinaryHeap::new();
    for k in 0..n * n {
        let (i, j) = (k % n, k / n);
        if i == 0 || j == 0 || i == n - 1 || j == n - 1 {
            done[k] = true;
            heap.push(Reverse((Key(out[k]), k)));
        }
    }
    while let Some(Reverse((Key(level), k))) = heap.pop() {
        let (i, j) = ((k % n) as i64, (k / n) as i64);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)] {
            let (a, b) = (i + dx, j + dy);
            if a < 0 || b < 0 || a >= n as i64 || b >= n as i64 {
                continue;
            }
            let o = b as usize * n + a as usize;
            if done[o] {
                continue;
            }
            done[o] = true;
            out[o] = out[o].max(level + step);
            heap.push(Reverse((Key(out[o]), o)));
        }
    }
    out
}

/// Topographic wetness index ln(catchment / slope), scaled to 0..1 between the driest and
/// wettest few percent of the terrain.
fn wetness(n: usize, z: &[f32], acc: &[f32], lake: &[bool], cell: f32) -> Vec<f32> {
    let raw: Vec<f32> = (0..n * n)
        .map(|k| {
            let (i, j) = (k % n, k / n);
            let at = |a: usize, b: usize| z[b * n + a];
            let gx = (at((i + 1).min(n - 1), j) - at(i.saturating_sub(1), j)) / (cell * 2.0);
            let gy = (at(i, (j + 1).min(n - 1)) - at(i, j.saturating_sub(1))) / (cell * 2.0);
            let slope = (gx * gx + gy * gy).sqrt().max(0.01);
            (acc[k] / slope).ln()
        })
        .collect();
    let mut sorted = raw.clone();
    sorted.sort_unstable_by(|a, b| a.total_cmp(b));
    let lo = sorted[sorted.len() / 50];
    let hi = sorted[sorted.len() - 1 - sorted.len() / 50];
    let span = (hi - lo).max(1e-6);
    let w: Vec<f32> = raw.iter().zip(lake).map(|(v, &l)| if l { 1.0 } else { ((v - lo) / span).clamp(0.0, 1.0) }).collect();
    // a touch of blur: wet ground is a patch, not a line of single cells
    blur(n, &w, (n / 256).max(1))
}

/// Open sky: in 16 directions, the highest angle the land rises to within a tenth of the
/// terrain's width; the sky seen is what is left above those horizons.
fn occlusion(n: usize, z: &[f32]) -> (usize, Vec<f32>) {
    let on = n.min(OCCLUSION_GRID);
    // heights on the smaller grid (nearest sample is enough at this scale)
    let zs: Vec<f32> = (0..on * on)
        .map(|k| {
            let (i, j) = (k % on, k / on);
            let (a, b) = (i * (n - 1) / (on - 1).max(1), j * (n - 1) / (on - 1).max(1));
            z[b * n + a]
        })
        .collect();
    let cell = 1.0 / (on - 1).max(1) as f32;
    let reach = (on / 10).max(4) as i64;
    const DIRS: usize = 16;
    let dirs: Vec<(f32, f32)> = (0..DIRS).map(|d| {
        let a = d as f32 / DIRS as f32 * std::f32::consts::TAU;
        (a.cos(), a.sin())
    }).collect();
    let occ = (0..on * on)
        .into_par_iter()
        .map(|k| {
            let (i, j) = ((k % on) as f32, (k / on) as f32);
            let here = zs[k];
            let mut seen = 0.0;
            for &(dx, dy) in &dirs {
                let mut best = 0.0f32; // tangent of the horizon's angle
                for s in 1..=reach {
                    let (x, y) = (i + dx * s as f32, j + dy * s as f32);
                    if x < 0.0 || y < 0.0 || x > (on - 1) as f32 || y > (on - 1) as f32 {
                        break; // the open land beyond the edge hides nothing
                    }
                    let other = zs[y.round() as usize * on + x.round() as usize];
                    best = best.max((other - here) / (s as f32 * cell));
                }
                // sky seen above this horizon, as a share of the quarter circle from horizon to zenith
                seen += 1.0 - best.atan() / std::f32::consts::FRAC_PI_2;
            }
            seen / DIRS as f32
        })
        .collect();
    (on, occ)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(n: usize, f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        (0..n * n).map(|k| f((k % n) as f32 / (n - 1) as f32, (k / n) as f32 / (n - 1) as f32)).collect()
    }

    #[test]
    fn a_cone_is_a_ridge_and_a_bowl_a_hollow() {
        let n = 65;
        let cone = TerrainMaps::build(n, &field(n, |x, y| (1.0 - ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() * 2.0).max(0.0)));
        assert!(cone.at(0.5, 0.5).curvature > 0.3, "{:?}", cone.at(0.5, 0.5));
        let bowl = TerrainMaps::build(n, &field(n, |x, y| (((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() * 2.0).min(1.0)));
        assert!(bowl.at(0.5, 0.5).curvature < -0.3, "{:?}", bowl.at(0.5, 0.5));
        // a plain ramp is neither
        let ramp = TerrainMaps::build(n, &field(n, |x, _| x));
        assert!(ramp.at(0.5, 0.5).curvature.abs() < 0.05, "{:?}", ramp.at(0.5, 0.5));
    }

    #[test]
    fn water_gathers_in_a_valley_and_the_floor_is_wet() {
        // a V-shaped valley along y, tipping down toward y = 1
        let n = 65;
        let v = TerrainMaps::build(n, &field(n, |x, y| (x - 0.5).abs() + (1.0 - y) * 0.3));
        let floor = v.at(0.5, 0.9);
        let side = v.at(0.15, 0.9);
        assert!(floor.flow > side.flow + 0.3, "floor {floor:?} side {side:?}");
        // more water arrives further down the valley
        assert!(v.at(0.5, 0.9).flow > v.at(0.5, 0.2).flow);
        assert!(floor.wetness > side.wetness, "floor {floor:?} side {side:?}");
    }

    #[test]
    fn maps_are_kept_until_the_heights_change() {
        let mut hf = crate::engine::terrain::HeightField::generate(64, crate::engine::terrain::TerrainStyle::Hills, 2);
        let a = hf.maps();
        assert!(std::sync::Arc::ptr_eq(&a, &hf.maps()), "built once");
        hf.smooth_heights(1);
        assert!(!std::sync::Arc::ptr_eq(&a, &hf.maps()), "rebuilt after an edit");
        // a copy of the terrain shares nothing it should not
        let b = hf.clone();
        assert_eq!(b.maps().at(0.3, 0.6), hf.maps().at(0.3, 0.6));
    }

    #[test]
    fn a_deep_pit_sees_less_sky_than_open_ground() {
        let n = 65;
        let pit = TerrainMaps::build(n, &field(n, |x, y| if ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() < 0.05 { 0.0 } else { 1.0 }));
        assert!(pit.at(0.5, 0.5).occlusion < 0.6, "{:?}", pit.at(0.5, 0.5));
        assert!(pit.at(0.1, 0.1).occlusion > 0.95, "{:?}", pit.at(0.1, 0.1));
        let flat = TerrainMaps::build(n, &vec![0.4; n * n]);
        assert!((flat.at(0.3, 0.7).occlusion - 1.0).abs() < 1e-6);
        assert!(flat.at(0.3, 0.7).curvature.abs() < 1e-6);
    }
}
