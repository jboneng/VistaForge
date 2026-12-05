//! Rocks: a subdivided icosphere stretched to the kind's proportions, roughened by ridged
//! noise, chipped by random flat cuts (crisp edges), and flattened underneath so it sits on
//! the ground. Normals keep the edges sharp where two faces meet at a crease and smooth
//! elsewhere.

use super::math::{v3, Rng, Vec3};
use super::mesh::{Mesh, Tri, NONE};
use super::noise::smooth3;
use super::scene::{Material, Object, Shape};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RockKind {
    /// A big rounded lump.
    Boulder,
    /// Wide and thin, broken off a layer.
    Slab,
    /// Small, smooth and worn.
    Pebble,
    /// Sharp, broken chunks, as under a cliff.
    Scree,
}

impl RockKind {
    pub const ALL: [RockKind; 4] = [RockKind::Boulder, RockKind::Slab, RockKind::Pebble, RockKind::Scree];
    pub fn label(self) -> &'static str {
        match self {
            RockKind::Boulder => "Boulder",
            RockKind::Slab => "Slab",
            RockKind::Pebble => "Pebble",
            RockKind::Scree => "Scree",
        }
    }
    /// Width, height and depth before the noise and the cuts.
    fn proportions(self) -> Vec3 {
        match self {
            RockKind::Boulder => v3(1.0, 0.78, 0.9),
            RockKind::Slab => v3(1.35, 0.38, 1.0),
            RockKind::Pebble => v3(1.0, 0.55, 0.78),
            RockKind::Scree => v3(1.0, 0.7, 0.85),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Rock {
    pub kind: RockKind,
    pub seed: u32,
    /// How bumpy the surface is (0 = smooth).
    pub roughness: f64,
    /// How much of the underside is cut flat (0 = round all over).
    pub flatness: f64,
    /// How deep the flat cuts go: crisp facets and edges (0 = none).
    pub sharpness: f64,
}

impl Default for Rock {
    fn default() -> Self {
        Rock::preset(RockKind::Boulder)
    }
}

impl Rock {
    pub fn preset(kind: RockKind) -> Rock {
        match kind {
            RockKind::Boulder => Rock { kind, seed: 1, roughness: 0.45, flatness: 0.35, sharpness: 0.35 },
            RockKind::Slab => Rock { kind, seed: 1, roughness: 0.3, flatness: 0.5, sharpness: 0.6 },
            RockKind::Pebble => Rock { kind, seed: 1, roughness: 0.12, flatness: 0.25, sharpness: 0.0 },
            RockKind::Scree => Rock { kind, seed: 1, roughness: 0.35, flatness: 0.2, sharpness: 0.9 },
        }
    }

    /// The same rock with another seed: a different stone of the same kind.
    pub fn with_seed(&self, seed: u32) -> Rock {
        Rock { seed, ..self.clone() }
    }
}

/// A new rock object about `size` across, with the Granite rock material.
pub fn new_object(r: Rock, size: f64) -> Object {
    let (mesh, extent) = build(&r);
    let mut o = Object::new(r.kind.label(), Shape::Mesh(Arc::new(mesh)));
    o.transform.scale = extent * (size / extent.x.max(extent.z).max(1e-9));
    o.material = material("Granite rock");
    o.rock = Some(r);
    o
}

/// Rebuild a rock object after its settings changed, keeping its size across.
pub fn rebuild(o: &mut Object, r: Rock) {
    let (mesh, extent) = build(&r);
    let across = o.transform.scale.x.max(o.transform.scale.z);
    o.shape = Shape::Mesh(Arc::new(mesh));
    o.transform.scale = extent * (across / extent.x.max(extent.z).max(1e-9));
    o.rock = Some(r);
}

/// The rock materials, by name: "Granite rock", "Sandstone rock" and "Mossy rock".
pub fn material(name: &str) -> Material {
    super::presets::material(name)
}

/// The mesh, fitted into -1..1, and its size along each axis.
pub fn build(r: &Rock) -> (Mesh, Vec3) {
    let mut rng = Rng::new(r.seed as u64 * 7_919 + 104_729);
    let mut rand = || rng.next_f64();
    // pebbles are smooth and need fewer triangles; the others carry finer detail
    let level = if r.kind == RockKind::Pebble { 3 } else { 4 };
    let (dirs, faces) = icosphere(level);
    let prop = r.kind.proportions();
    // a slightly different shape per seed: proportions varied by up to 15%
    let prop = v3(prop.x * (0.85 + 0.3 * rand()), prop.y * (0.85 + 0.3 * rand()), prop.z * (0.85 + 0.3 * rand()));
    let offset = v3(rand() * 100.0, rand() * 100.0, rand() * 100.0);
    let rough = r.roughness.clamp(0.0, 1.0);
    // large lumps, then ridged detail
    let mut pos: Vec<Vec3> = dirs
        .iter()
        .map(|&d| {
            let q = d * 1.3 + offset;
            let lump = smooth3(q) - 0.5;
            let mut ridge = 0.0;
            let (mut f, mut a) = (3.0, 0.5);
            for _ in 0..4 {
                let n = 1.0 - (2.0 * smooth3(d * f + offset * 1.7) - 1.0).abs();
                ridge += a * n * n;
                f *= 2.1;
                a *= 0.5;
            }
            let k = 1.0 + rough * (0.55 * lump + 0.22 * (ridge - 0.45));
            v3(d.x * prop.x, d.y * prop.y, d.z * prop.z) * k
        })
        .collect();
    // chips: flat cuts through the rock at random angles; deeper with sharpness
    let sharp = r.sharpness.clamp(0.0, 1.0);
    if sharp > 0.0 {
        let cuts = 5 + (sharp * 9.0) as usize;
        for _ in 0..cuts {
            let n = loop {
                let v = v3(rand() * 2.0 - 1.0, rand() * 2.0 - 1.0, rand() * 2.0 - 1.0);
                let l = v.length();
                if l > 0.2 && l <= 1.0 {
                    break v / l;
                }
            };
            // how far out the cut lies, as a share of the rock's reach that way
            let reach = pos.iter().map(|p| p.dot(n)).fold(f64::NEG_INFINITY, f64::max);
            let plane = reach * (1.0 - sharp * (0.12 + 0.2 * rand()));
            for p in &mut pos {
                let over = p.dot(n) - plane;
                if over > 0.0 {
                    *p = *p - n * over;
                }
            }
        }
    }
    // the underside, cut flat (pebbles and boulders gently rounded into it)
    let flat = r.flatness.clamp(0.0, 1.0);
    if flat > 0.0 {
        let low = pos.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let high = pos.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        let base = low + (high - low) * flat * 0.45;
        for p in &mut pos {
            if p.y < base {
                p.y = base - (base - p.y) * 0.03;
            }
        }
    }
    let positions: Vec<[f32; 3]> = pos.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
    // normals per corner: averaged over the faces round the vertex that meet this face at
    // less than the crease angle, so cut edges stay crisp and the rest is smooth
    let face_n: Vec<Vec3> = faces
        .iter()
        .map(|f| {
            let (a, b, c) = (pos[f[0] as usize], pos[f[1] as usize], pos[f[2] as usize]);
            (b - a).cross(c - a).normalized()
        })
        .collect();
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); pos.len()];
    for (i, f) in faces.iter().enumerate() {
        for &v in f {
            around[v as usize].push(i);
        }
    }
    let crease = (35.0f64).to_radians().cos();
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(faces.len() * 3);
    let mut tris = Vec::with_capacity(faces.len());
    for (i, f) in faces.iter().enumerate() {
        let mut n_idx = [NONE; 3];
        for (k, &v) in f.iter().enumerate() {
            let mut n = Vec3::ZERO;
            for &j in &around[v as usize] {
                if face_n[j].dot(face_n[i]) >= crease {
                    n += face_n[j];
                }
            }
            let n = if n.length() > 1e-12 { n.normalized() } else { face_n[i] };
            n_idx[k] = normals.len() as u32;
            normals.push([n.x as f32, n.y as f32, n.z as f32]);
        }
        tris.push(Tri { v: *f, n: n_idx, t: [NONE; 3], part: 0 });
    }
    let mut mesh = Mesh::new(positions, normals, Vec::new(), Vec::new(), tris, Vec::new());
    let size = mesh.normalise();
    (mesh, size)
}

/// Unit directions of an icosphere subdivided `level` times, and its triangles (outward).
fn icosphere(level: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut v: Vec<Vec3> = [
        (-1.0, t, 0.0),
        (1.0, t, 0.0),
        (-1.0, -t, 0.0),
        (1.0, -t, 0.0),
        (0.0, -1.0, t),
        (0.0, 1.0, t),
        (0.0, -1.0, -t),
        (0.0, 1.0, -t),
        (t, 0.0, -1.0),
        (t, 0.0, 1.0),
        (-t, 0.0, -1.0),
        (-t, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| v3(x, y, z).normalized())
    .collect();
    let mut f: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..level {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut half = |a: u32, b: u32, v: &mut Vec<Vec3>| -> u32 {
            let key = (a.min(b), a.max(b));
            *mid.entry(key).or_insert_with(|| {
                v.push(((v[a as usize] + v[b as usize]) * 0.5).normalized());
                (v.len() - 1) as u32
            })
        };
        let mut next = Vec::with_capacity(f.len() * 4);
        for [a, b, c] in f {
            let ab = half(a, b, &mut v);
            let bc = half(b, c, &mut v);
            let ca = half(c, a, &mut v);
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        f = next;
    }
    (v, f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_builds_a_closed_rock_that_sits_flat() {
        for kind in RockKind::ALL {
            let (mesh, size) = build(&Rock::preset(kind));
            assert!(mesh.tris.len() >= 1280, "{kind:?}");
            assert!(size.x > 0.0 && size.y > 0.0 && size.z > 0.0);
            // closed: every edge is shared by exactly two triangles
            let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
            for t in &mesh.tris {
                for k in 0..3 {
                    let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
                    *edges.entry((a.min(b), a.max(b))).or_default() += 1;
                }
            }
            assert!(edges.values().all(|&n| n == 2), "{kind:?} has open edges");
            // flattened underneath: many vertices near the bottom of the box
            let bottom = mesh.positions.iter().filter(|p| p[1] < -0.95).count();
            assert!(bottom > mesh.positions.len() / 40, "{kind:?}: {bottom} vertices on the base");
        }
    }

    #[test]
    fn slabs_are_flatter_than_boulders_and_seeds_differ() {
        let (_, slab) = build(&Rock::preset(RockKind::Slab));
        let (_, boulder) = build(&Rock::preset(RockKind::Boulder));
        assert!(slab.y / slab.x.max(slab.z) < boulder.y / boulder.x.max(boulder.z));
        let (a, _) = build(&Rock::preset(RockKind::Boulder));
        let (b, _) = build(&Rock::preset(RockKind::Boulder).with_seed(2));
        assert_eq!(a.positions, build(&Rock::preset(RockKind::Boulder)).0.positions, "the same seed gives the same rock");
        assert_ne!(a.positions, b.positions);
    }
}
