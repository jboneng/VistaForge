//! Bryce procedural texture recipes (C3dTexture records, in .brt texture libraries and inside
//! .mat material libraries) translated into our procedural textures.
//!
//! A recipe is 1,588 bytes. At 0x08 the texture's name; at 0x1f8 how many components it uses
//! (1 to 3); at 0x200 / 0x204 how they are blended. The components A, B and C are blocks of
//! 0x110 bytes from 0x248:
//!
//! | offset | meaning |
//! |---|---|
//! | +0x00 | what the component drives: 1 alpha, 2 colour, 4 bump (bits) |
//! | +0x08 | mode word: bits 0-1 axes, bits 2-7 basis, then octaves (mod 10) and mode (/ 10) |
//! | +0x0c, +0x10 | orientation angles (degrees) |
//! | +0x14..+0x1c | frequency x, y, z (percent) |
//! | +0x20 | phase noise kind (low byte); +0x24 its amplitude; +0x30.. its frequency |
//! | +0x44, +0x48 | filter slope and offset (floats); +0x4c filter kind |
//! | +0x54..+0x5c | three colours, 0x00RRGGBB |
//!
//! Bryce has a long list of noise kinds; each is turned into the nearest of ours (the table
//! in [`basis_for`]), so textures keep their colours, scale and character but are not exact.

use super::math::{v3, Vec3};
use super::noise::{Basis, Combiner};
use super::texture::{Blend, BryceFilter, Component, Mapping, Output, Phase, Texture};

/// What a texture drives in a material.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Drives {
    pub color: bool,
    pub bump: bool,
}

pub const RECIPE_SIZE: usize = 1588;

/// How one recipe is read: Mac-saved records are big-endian.
struct Rec<'a> {
    b: &'a [u8],
    big: bool,
}

impl Rec<'_> {
    fn u32(&self, o: usize) -> u32 {
        self.b.get(o..o + 4).map_or(0, |s| {
            let a = [s[0], s[1], s[2], s[3]];
            if self.big { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) }
        })
    }
    fn i32(&self, o: usize) -> i32 {
        self.u32(o) as i32
    }
    fn f32(&self, o: usize) -> f64 {
        let v = f32::from_bits(self.u32(o)) as f64;
        if v.is_finite() { v } else { 0.0 }
    }
    fn f64(&self, o: usize) -> f64 {
        let v = self.b.get(o..o + 8).map_or(0.0, |s| {
            let a: [u8; 8] = s.try_into().unwrap();
            if self.big { f64::from_be_bytes(a) } else { f64::from_le_bytes(a) }
        });
        if v.is_finite() { v } else { 0.0 }
    }
    fn colour(&self, o: usize) -> Vec3 {
        let c = self.u32(o);
        v3(((c >> 16) & 255) as f64, ((c >> 8) & 255) as f64, (c & 255) as f64) / 255.0
    }
}

/// Our noise shape for a Bryce basis (bits 2..7 of the mode word): Bryce's own shapes.
pub fn basis_for(basis: u32) -> Basis {
    match basis {
        0 => Basis::Constant,
        1 => Basis::Waves,
        2 => Basis::Checker,
        3 => Basis::Tiles,
        5 => Basis::Linear,
        6 | 26 => Basis::Smooth,
        9 => Basis::Fractal,
        n => Basis::Bryce(n.min(255) as u8),
    }
}

/// Octave modes (the mode word's octave byte / 10).
fn combiner_for(mode: u32) -> Combiner {
    match mode {
        1 => Combiner::Soft,
        2 => Combiner::Gentle,
        3 => Combiner::Max,
        4 => Combiner::Ridged,
        5 => Combiner::Rotated,
        6 => Combiner::Min,
        7 => Combiner::Product,
        8 => Combiner::Edge,
        9 => Combiner::AxesMax,
        10 => Combiner::AxesMin,
        11 => Combiner::Swirl,
        12 => Combiner::Peaks,
        _ => Combiner::Standard,
    }
}

/// Bryce's component blend modes. None = keep the first component only (modes 0 and 1).
fn blend_for(code: i32) -> Option<Blend> {
    Some(match code {
        0 | 1 => return None,
        2 => Blend::Average,
        3 => Blend::Multiply,
        4 => Blend::Max,
        5 => Blend::Min,
        6 => Blend::Add,
        7 => Blend::Subtract,
        8 => Blend::ByA,
        9 => Blend::ByB,
        10 | 13 => Blend::Slope,
        11 | 12 => Blend::Altitude,
        14 => Blend::Random,
        15 | 16 => Blend::Steep,
        17 => Blend::Overlay,
        18 => Blend::Difference,
        _ => Blend::Average,
    })
}

/// Bryce's object space spans one unit across an object; ours (grows-with-object) ten.
const OBJECT_SPACE: f64 = 0.1;

/// Read a recipe. `name` is used when the record has none.
pub fn translate(b: &[u8], name: &str) -> Option<(Texture, Drives)> {
    if b.len() < RECIPE_SIZE {
        return None;
    }
    // the record starts with a version word of 1 in its own byte order
    let big = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) == 1;
    let r = Rec { b, big };
    let count = r.i32(0x1f8).clamp(1, 3) as usize;
    let mask = r.u32(0x1fc);
    let mut drives = Drives::default();
    let mut components = Vec::new();
    // only the components that colour make the colour (bump-only ones keep Bryce's default
    // black / cyan / yellow); a texture with none that colour uses them all
    let colouring = (0..count).filter(|k| r.u32(0x248 + k * 0x110) & 2 != 0).count();
    let matrix = |o: usize, k: f64| -> [f64; 9] { std::array::from_fn(|i| r.f64(o + 8 * i) * k) };
    let mode_word = |w: u32| ((w >> 2) & 63, ((w & 3) as u8 + 1).min(3), (w >> 8) % 10, (w >> 8) / 10);
    let filter = |o: usize| BryceFilter { kind: r.i32(o).clamp(0, 255) as u8, steps: r.i32(o + 4), a: r.f32(o + 8), b: r.f32(o + 12) };
    for k in 0..count {
        let o = 0x248 + k * 0x110;
        // bits: 1 alpha, 2 colour, 4 bump
        let out = r.u32(o);
        drives.color |= out & 2 != 0 || out == 0;
        drives.bump |= out & 4 != 0;
        if colouring > 0 && out & 2 == 0 {
            continue;
        }
        let (basis, dim, octaves, mode) = mode_word(r.u32(o + 8));
        // the phase: its own mode word, transform and amount
        let (pb, pdim, poct, pmode) = mode_word(r.u32(o + 0x20));
        let amount = r.i32(o + 0x24) as f64 * 0.1;
        let phase = (pb != 0 && amount != 0.0).then(|| Phase { matrix: matrix(o + 0xb8, 1.0), basis: basis_for(pb), dim: pdim, octaves: poct, combiner: combiner_for(pmode), amount });
        // colour mode 0 is the first colour alone; the others run a three-colour ramp
        let (c1, c2, c3) = (r.colour(o + 0x54), r.colour(o + 0x58), r.colour(o + 0x5c));
        let flat = r.i32(o + 0x4c) == 0;
        components.push(Component {
            basis: basis_for(basis),
            dim,
            octaves,
            combiner: combiner_for(mode),
            color_a: c1,
            color_mid: Some(if flat { c1 } else { c2 }),
            color_b: if flat { c1 } else { c3 },
            matrix: Some(matrix(o + 0x60, OBJECT_SPACE)),
            filter: Some(filter(o + 0x3c)),
            phase,
            ..Component::default()
        });
    }
    let blend = match blend_for(r.i32(0x200)) {
        Some(b) => b,
        None => {
            components.truncate(1);
            Blend::Average
        }
    };
    // the output step: a last filter (output modes 1, 3, 5) and the texture's own colours,
    // which replace the colour (modes 1, 5) or tint it a quarter of the way
    let out_mode = r.i32(0x610);
    let tex_mode = r.i32(0x234);
    let mix = match out_mode {
        1 | 5 => 1.0,
        2..=4 => 0.0,
        // with no component that colours, the texture's own ramp over the combined value is
        // the colour (woods, clouds: their components only make the pattern)
        _ if tex_mode != 0 && colouring == 0 => 1.0,
        _ if tex_mode != 0 => 0.25,
        _ => 0.0,
    };
    let mut texture = Texture::new(name, components, blend, Mapping::Stretch, 1.0);
    if mask & 2 != 0 && mix >= 1.0 {
        drives.color = true;
    }
    if mask & 2 != 0 && (mix > 0.0 || out_mode & 1 != 0) {
        texture.output = Some(Output { filter: (out_mode & 1 != 0).then(|| filter(0x224)), colours: [r.colour(0x23c), r.colour(0x240), r.colour(0x244)], flat: tex_mode == 0, mix });
    }
    Some((texture, drives))
}

/// How a material lays the texture on its object, kept in the texture's own record beside
/// the recipe (each material has its own copy): the mapping mode at 0x10c (Bryce's menu: 0
/// object space, 1 world space, 2 and 3 parametric, 4 world top, 5 spherical, 6 cylindrical,
/// 7 reflection map, 8 random, 9 object top, 10 object front), the scale along x, y and z at
/// 0x114 (how many times the pattern repeats: larger is finer) and a turn as a quaternion
/// (x, y, z, w) at 0x144. Texture libraries leave these empty; then nothing changes.
pub fn place(t: &mut Texture, b: &[u8]) {
    if b.len() < RECIPE_SIZE {
        return;
    }
    let big = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) == 1;
    let r = Rec { b, big };
    let s = [r.f64(0x114), r.f64(0x11c), r.f64(0x124)];
    let q = [r.f64(0x144), r.f64(0x14c), r.f64(0x154), r.f64(0x15c)];
    let norm = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    let mode = r.u32(0x10c);
    if mode > 10 || s.iter().any(|x| x.abs() < 1e-4 || x.abs() > 1e3) || !(0.9..1.1).contains(&norm) {
        return;
    }
    // world space: one Bryce unit of the pattern is two of the scene's own units (a
    // primitive at its first size shows the same pattern in object and in world space)
    (t.mapping, t.scale) = match mode {
        1 => (Mapping::World, WORLD_SPACE),
        4 => (Mapping::WorldTop, WORLD_SPACE),
        5 => (Mapping::Spherical, t.scale),
        6 => (Mapping::Cylindrical, t.scale),
        8 => (Mapping::Random, t.scale),
        _ => (Mapping::Stretch, t.scale),
    };
    // the turn, then the scale, come before each component's own transform
    let [x, y, z, w] = q.map(|v| v / norm);
    let rot = [
        1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w),
        2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w),
        2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y),
    ];
    let first: [f64; 9] = std::array::from_fn(|i| rot[i] * s[i % 3]);
    let then = |m: &[f64; 9]| -> [f64; 9] { std::array::from_fn(|i| (0..3).map(|k| m[(i / 3) * 3 + k] * first[k * 3 + i % 3]).sum()) };
    for c in &mut t.components {
        if let Some(m) = &mut c.matrix {
            *m = then(m);
        }
    }
}

/// Scene units to a world-space texture's units (see `place`).
const WORLD_SPACE: f64 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// A recipe with one or two components, in either byte order.
    fn recipe(big: bool, comps: &[(u32, u32, [u32; 3], u32)]) -> Vec<u8> {
        let mut b = vec![0u8; RECIPE_SIZE];
        let put = |b: &mut Vec<u8>, o: usize, v: u32| b[o..o + 4].copy_from_slice(&if big { v.to_be_bytes() } else { v.to_le_bytes() });
        put(&mut b, 4, 1);
        put(&mut b, 0x1f8, comps.len() as u32);
        put(&mut b, 0x23c, 0x00ff_0000);
        for (k, &(out, code, colours, octaves)) in comps.iter().enumerate() {
            let o = 0x248 + k * 0x110;
            put(&mut b, o, out);
            // mode word: 3D, the basis, and the octaves in the next byte
            put(&mut b, o + 8, (octaves << 8) | (code << 2) | 2);
            // the transform: 200 on the diagonal
            for i in [0usize, 4, 8] {
                let d = if big { 200f64.to_be_bytes() } else { 200f64.to_le_bytes() };
                b[o + 0x60 + 8 * i..o + 0x68 + 8 * i].copy_from_slice(&d);
            }
            // colour mode: a ramp
            put(&mut b, o + 0x4c, 4);
            for a in 0..3 {
                put(&mut b, o + 0x14 + 4 * a, 200);
                put(&mut b, o + 0x54 + 4 * a, colours[a]);
            }
        }
        b
    }

    #[test]
    fn a_recipe_becomes_our_texture_in_either_byte_order() {
        for big in [false, true] {
            let b = recipe(big, &[(2, 1, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff], 3)]);
            let (t, drives) = translate(&b, "test").unwrap();
            assert_eq!(drives, Drives { color: true, bump: false });
            let c = &t.components[0];
            assert_eq!((c.basis, c.dim), (Basis::Waves, 3));
            assert_eq!(c.octaves, 3);
            let m = c.matrix.unwrap();
            assert!((m[0] - 200.0 * OBJECT_SPACE).abs() < 1e-9 && m[1] == 0.0 && (m[8] - 200.0 * OBJECT_SPACE).abs() < 1e-9);
            assert_eq!((c.color_a, c.color_mid, c.color_b), (v3(1.0, 0.0, 0.0), Some(v3(0.0, 1.0, 0.0)), v3(0.0, 0.0, 1.0)));
            assert_eq!(t.mapping, Mapping::Stretch);
        }
    }

    #[test]
    fn bump_only_parts_stay_out_of_the_colour() {
        // A colours; B only bumps, with Bryce default black / cyan / yellow
        let b = recipe(true, &[(2, 0, [0x0080_6040, 0x0080_6040, 0x0080_6040], 4), (4, 6, [0, 0x0000_ffff, 0x00ff_ff00], 4)]);
        let (t, drives) = translate(&b, "rock").unwrap();
        assert_eq!(drives, Drives { color: true, bump: true });
        assert_eq!(t.components.len(), 1);
        // a texture that only bumps keeps its parts (its colours are not used)
        let b = recipe(false, &[(4, 6, [0, 0x0000_ffff, 0x00ff_ff00], 4)]);
        let (t, drives) = translate(&b, "bumps").unwrap();
        assert_eq!(drives, Drives { color: false, bump: true });
        assert_eq!(t.components.len(), 1);
        assert!(translate(&b[..100], "short").is_none());
    }
}

#[cfg(test)]
mod compare {
    use super::*;
    use crate::engine::texture::TexContext;

    /// Our version of a texture as a flat 96 x 96 swatch covering `w` units.
    pub fn swatch(t: &Texture, w: f64) -> image::RgbImage {
        image::RgbImage::from_fn(96, 96, |x, y| {
            let p = v3((x as f64 + 0.5) / 96.0 * w, (95.5 - y as f64) / 96.0 * w, 0.0);
            let c = t.eval(p, TexContext { altitude: 1.0 - y as f64 / 95.0, slope: 0.3, footprint: 0.0 }).color;
            image::Rgb([c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8))
        })
    }

    fn blur12(img: &image::RgbImage) -> Vec<[f64; 3]> {
        let mut out = vec![[0.0; 3]; 144];
        for (x, y, p) in img.enumerate_pixels() {
            let k = (y as usize / 8) * 12 + x as usize / 8;
            for c in 0..3 {
                out[k][c] += p.0[c] as f64 / (64.0 * 255.0);
            }
        }
        out
    }

    /// Mean colour difference of two swatches blurred to 12 x 12 (0 = the same).
    pub fn score(a: &image::RgbImage, b: &image::RgbImage) -> f64 {
        let (a, b) = (blur12(a), blur12(b));
        a.iter().zip(&b).map(|(p, q)| (0..3).map(|c| (p[c] - q[c]).abs()).sum::<f64>() / 3.0).sum::<f64>() / 144.0
    }

    /// Development aid: for one-component textures, which colour source matches the swatch:
    /// the component's three colours or the texture's (0x23c), each either way round.
    #[test]
    #[ignore]
    fn colour_source() {
        let dir = std::path::PathBuf::from(std::env::var("VF_BRT_OUT").unwrap());
        let list = std::fs::read_to_string(dir.join("list.tsv")).unwrap();
        for line in list.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 3 || f[2] != "true" {
                continue;
            }
            let b = std::fs::read(dir.join(format!("{}.bin", f[0]))).unwrap();
            let big = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) == 1;
            let r = Rec { b: &b, big };
            if r.i32(0x1f8) != 1 {
                continue;
            }
            let theirs = image::open(dir.join(format!("{}.png", f[0]))).unwrap().to_rgb8();
            let Some((t, _)) = translate(&b, f[1]) else { continue };
            let o = 0x248;
            let sets = [("comp", [r.colour(o + 0x54), r.colour(o + 0x58), r.colour(o + 0x5c)]), ("glob", [r.colour(0x23c), r.colour(0x240), r.colour(0x244)])];
            let mut res = Vec::new();
            for (name, c) in sets {
                for rev in [false, true] {
                    let mut t2 = t.clone();
                    let cc = &mut t2.components[0];
                    let (a, z) = if rev { (c[2], c[0]) } else { (c[0], c[2]) };
                    cc.color_a = a;
                    cc.color_mid = Some(c[1]);
                    cc.color_b = z;
                    res.push((score(&theirs, &swatch(&t2, 20.0)), format!("{name}{}", if rev { "-rev" } else { "" })));
                }
            }
            res.sort_by(|a, b| a.0.total_cmp(&b.0));
            println!("{:14} {:22} best {:9} {:.3} (next {} {:.3}) | m{} +04 {} +50 {} code {:x} oct {} x {} fl {} g{} | t50 {:x} 5ec {} 5f0 {}",
                f[0], f[1], res[0].1, res[0].0, res[1].1, res[1].0, r.i32(o), r.i32(o + 4), r.i32(o + 0x50), r.u32(o + 8), r.i32(o + 0x3c), r.i32(o + 0x40), r.i32(o + 0x4c), r.i32(0x1fc), r.u32(0x238), r.i32(0x5ec), r.i32(0x5f0));
        }
    }

    /// Development aid: VF_RECIPE (a C3dTexture record from --import-dump) -> our version
    /// as swatches VF_RECIPE.w<window>.png, and the translated components.
    #[test]
    #[ignore]
    fn swatch_of() {
        let p = std::env::var("VF_RECIPE").unwrap();
        let b = std::fs::read(&p).unwrap();
        let (t, d) = translate(&b, "x").unwrap();
        println!("drives {d:?} blend {:?} output {:?}", t.blend, t.output);
        for c in &t.components {
            println!("  {:?} dim{} oct{} {:?} a {:.2?} mid {:.2?} b {:.2?} filter {:?} phase {}", c.basis, c.dim, c.octaves, c.combiner, c.color_a, c.color_mid, c.color_b, c.filter, c.phase.is_some());
        }
        for w in [1.0, 4.0, 20.0] {
            swatch(&t, w).save(format!("{p}.w{w}.png")).unwrap();
        }
    }

    /// Development aid: VF_BRT_OUT (from recipe_dump) -> every texture's score, worst first,
    /// with the recipe settings that decide where its colour comes from.
    #[test]
    #[ignore]
    fn worst_swatches() {
        let dir = std::path::PathBuf::from(std::env::var("VF_BRT_OUT").unwrap());
        let w: f64 = std::env::var("VF_W").ok().and_then(|s| s.parse().ok()).unwrap_or(4.0);
        let list = std::fs::read_to_string(dir.join("list.tsv")).unwrap();
        let mut rows = Vec::new();
        for line in list.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 3 || f[2] != "true" {
                continue;
            }
            let b = std::fs::read(dir.join(format!("{}.bin", f[0]))).unwrap();
            let theirs = image::open(dir.join(format!("{}.png", f[0]))).unwrap().to_rgb8();
            let Some((t, _)) = translate(&b, f[1]) else { continue };
            let big = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) == 1;
            let r = Rec { b: &b, big };
            let n = r.i32(0x1f8).clamp(1, 3) as usize;
            let outs: Vec<String> = (0..n).map(|k| format!("{}/{}", r.u32(0x248 + k * 0x110), r.i32(0x248 + k * 0x110 + 0x4c))).collect();
            let mean = |img: &image::RgbImage| {
                let mut s = [0.0; 3];
                for p in img.pixels() {
                    for c in 0..3 {
                        s[c] += p.0[c] as f64;
                    }
                }
                s.map(|v| (v / (96.0 * 96.0)) as u8)
            };
            let ours = swatch(&t, w);
            rows.push((score(&theirs, &ours), format!("{:16} {:24} n{} mask {} blend {:2} tex {} out {} comps {:14} glob {:06x} {:06x} {:06x} theirs {:?} ours {:?}", f[0], f[1], n, r.u32(0x1fc), r.i32(0x200), r.i32(0x234), r.i32(0x610), outs.join(" "), r.u32(0x23c), r.u32(0x240), r.u32(0x244), mean(&theirs), mean(&ours))));
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let total: f64 = rows.iter().map(|r| r.0).sum();
        println!("mean score {:.4} over {}", total / rows.len() as f64, rows.len());
        for (s, line) in rows {
            println!("{s:.3} {line}");
        }
    }

    /// Development aid: VF_BRT_OUT (from recipe_dump) -> compare_<lib>.png pairs (Bryce left,
    /// ours right) and the mean score; VF_W sets the window (texture units across a swatch).
    #[test]
    #[ignore]
    fn compare_swatches() {
        let dir = std::path::PathBuf::from(std::env::var("VF_BRT_OUT").unwrap());
        let w: f64 = std::env::var("VF_W").ok().and_then(|s| s.parse().ok()).unwrap_or(4.0);
        let lib = std::env::var("VF_LIB").unwrap_or_else(|_| "Basic".into());
        let list = std::fs::read_to_string(dir.join("list.tsv")).unwrap();
        let mut pairs = Vec::new();
        let (mut total, mut n) = (0.0, 0);
        for line in list.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 3 || f[2] != "true" {
                continue;
            }
            let b = std::fs::read(dir.join(format!("{}.bin", f[0]))).unwrap();
            let theirs = image::open(dir.join(format!("{}.png", f[0]))).unwrap().to_rgb8();
            let Some((t, _)) = translate(&b, f[1]) else { continue };
            let ours = swatch(&t, w);
            total += score(&theirs, &ours);
            n += 1;
            if f[0].starts_with(&format!("{lib}-")) {
                pairs.push((theirs, ours));
            }
        }
        println!("window {w}: mean score {:.4} over {n} textures", total / n as f64);
        let cols = 4u32;
        let rows = (pairs.len() as u32).div_ceil(cols);
        let mut sheet = image::RgbImage::from_pixel(cols * 200, rows.max(1) * 100, image::Rgb([40, 40, 40]));
        for (k, (a, b)) in pairs.iter().enumerate() {
            let (x, y) = ((k as u32 % cols) * 200, (k as u32 / cols) * 100);
            image::imageops::overlay(&mut sheet, a, x as i64 + 2, y as i64 + 2);
            image::imageops::overlay(&mut sheet, b, x as i64 + 100, y as i64 + 2);
        }
        sheet.save(dir.join(format!("compare_{lib}.png"))).unwrap();
    }
}

#[cfg(test)]
mod material_look {
    use crate::engine::math::{v3, Vec3};
    use crate::engine::scene::{Object, Shape};

    /// Development aid: VF_MAT=Rocks&Stones.mat -> VF_POST_OUT/mats_<lib>.png, the first 12
    /// materials on balls (3 rows of 4) in the lake scene's light.
    #[test]
    #[ignore]
    fn materials_on_balls() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let f = std::env::var("VF_MAT").unwrap();
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        let p = crate::library::library_dir().join("originals").join("Presets").join(&f);
        let (mats, notes) = crate::engine::bryce_file::read_material_library(&p).unwrap();
        for n in notes {
            println!("note: {n}");
        }
        let mut s = crate::engine::presets::lake_scene();
        s.objects.retain(|o| matches!(o.shape, Shape::Plane));
        s.camera.position = v3(0.0, 9.0, -36.0);
        s.camera.look_at(v3(0.0, 8.0, 0.0));
        s.camera.fov = 50.0;
        for (k, (name, m)) in mats.iter().take(12).enumerate() {
            let (col, row) = ((k % 4) as f64, (k / 4) as f64);
            println!("{k}: {name} texture {}", m.texture.is_some());
            if std::env::var("VF_SHOW").is_ok_and(|v| v.split(',').any(|x| x == k.to_string())) {
                for c in &m.texture.as_ref().unwrap().components {
                    println!("   {:?} dim{} oct{} {:?} f{:.2},{:.2},{:.2} warp{:.2} lin{:?} {:.2?} {:.2?} {:.2?}", c.basis, c.dim, c.octaves, c.combiner, c.frequency.x, c.frequency.y, c.frequency.z, c.warp, c.linear, c.color_a, c.color_mid, c.color_b);
                }
                println!("   blend {:?} tex_d {} tex_a {} tex_b {} bump {}", m.texture.as_ref().unwrap().blend, m.tex_diffuse, m.tex_ambient, m.tex_bump, m.bump);
            }
            s.objects.push(Object::new(name, Shape::Sphere).at(v3((col - 1.5) * 9.0, 16.0 - row * 7.5, 0.0)).scaled(Vec3::splat(7.0)).with_material(m.clone()));
        }
        let (w, h) = (800, 520);
        let fb = Framebuffer::new(w, h);
        render(&s, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        let lib: String = f.chars().filter(|c| c.is_alphanumeric()).collect();
        image::save_buffer(dir.join(format!("mats_{lib}.png")), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}

#[cfg(test)]
mod library_check {
    use super::*;

    /// With a Bryce library imported: every stored .brt texture translates; VF_POST_OUT gets
    /// tex_<lib>.png with the first 12 on balls.
    #[test]
    #[ignore]
    fn stored_textures_translate() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::scene::{Material, Object, Shape};
        let dir = crate::library::library_dir().join("originals").join("Presets");
        let out = std::env::var("VF_POST_OUT").ok().map(std::path::PathBuf::from);
        let (mut ok, mut all) = (0, 0);
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "brt") {
                continue;
            }
            let Ok(t) = crate::engine::bryce_file::read_textures(&p) else { continue };
            all += t.len();
            ok += t.iter().filter(|x| x.texture.is_some()).count();
            if let (Some(out), false) = (&out, t.is_empty()) {
                let mut s = crate::engine::presets::lake_scene();
                s.objects.retain(|o| matches!(o.shape, Shape::Plane));
                s.camera.position = v3(0.0, 9.0, -36.0);
                s.camera.look_at(v3(0.0, 8.0, 0.0));
                s.camera.fov = 50.0;
                for (k, x) in t.iter().take(12).enumerate() {
                    let Some((tex, d)) = &x.texture else { continue };
                    let mut m = Material::default();
                    crate::library::apply_texture(&mut m, &crate::library::LibTexture { texture: tex.clone(), drives: *d });
                    let (col, row) = ((k % 4) as f64, (k / 4) as f64);
                    s.objects.push(Object::new(&x.name, Shape::Sphere).at(v3((col - 1.5) * 9.0, 16.0 - row * 7.5, 0.0)).scaled(Vec3::splat(7.0)).with_material(m));
                }
                let fb = Framebuffer::new(800, 520);
                render(&s, RenderSettings { width: 800, height: 520, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
                let lib = p.file_stem().unwrap().to_string_lossy().into_owned();
                image::save_buffer(out.join(format!("tex_{lib}.png")), &fb.to_rgba8(), 800, 520, image::ColorType::Rgba8).unwrap();
            }
        }
        println!("{ok} of {all} textures translated");
        assert_eq!(ok, all);
    }
}
