//! Grass tufts: thin curved blades, each a narrow strip from a wide root to a point, leaning
//! out from the middle and bending over under its own weight. The root-to-tip colour change
//! is in the vertex colours, which multiply the material's colour, so the Materials Composer
//! still sets the grass's colour. Wildflowers add small flower heads as a second part.
//! A tuft is meant to be scattered by the thousand as one object of instances.

use super::math::{v3, Rng, Vec3};
use super::mesh::{Mesh, Tri, NONE};
use super::scene::{Material, Object, Shape};
use std::f64::consts::TAU;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GrassKind {
    Meadow,
    Lawn,
    Dry,
    Wildflowers,
}

impl GrassKind {
    pub const ALL: [GrassKind; 4] = [GrassKind::Meadow, GrassKind::Lawn, GrassKind::Dry, GrassKind::Wildflowers];
    pub fn label(self) -> &'static str {
        match self {
            GrassKind::Meadow => "Meadow grass",
            GrassKind::Lawn => "Short grass",
            GrassKind::Dry => "Dry grass",
            GrassKind::Wildflowers => "Wildflowers",
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Grass {
    pub kind: GrassKind,
    pub seed: u32,
    /// Blades in the tuft.
    pub blades: u32,
    /// How far the blades lean out from the middle (0 = straight up, 1 = flat out).
    pub spread: f64,
    /// How much the blades bend over towards their tips.
    pub bend: f64,
    /// Blade width at the root, as a share of the tuft's height.
    pub width: f64,
    /// How much the blades' heights differ (0 = all the same).
    pub ragged: f64,
    /// The blades' colour, and how much lighter and yellower they get towards the tips.
    pub color: Vec3,
    pub tips: f64,
    /// Flower heads, as a share of the blades (wildflowers), and their colour.
    pub flowers: f64,
    pub flower_color: Vec3,
}

impl Default for Grass {
    fn default() -> Self {
        Grass::preset(GrassKind::Meadow)
    }
}

impl Grass {
    pub fn preset(kind: GrassKind) -> Grass {
        let base = Grass { kind, seed: 1, blades: 40, spread: 0.35, bend: 0.4, width: 0.05, ragged: 0.4, color: v3(0.27, 0.45, 0.13), tips: 0.5, flowers: 0.0, flower_color: v3(0.95, 0.85, 0.2) };
        match kind {
            GrassKind::Meadow => base,
            GrassKind::Lawn => Grass { blades: 60, spread: 0.25, bend: 0.15, width: 0.09, ragged: 0.2, color: v3(0.2, 0.42, 0.12), tips: 0.3, ..base },
            GrassKind::Dry => Grass { blades: 30, spread: 0.45, bend: 0.6, width: 0.035, ragged: 0.5, color: v3(0.62, 0.52, 0.3), tips: 0.7, ..base },
            GrassKind::Wildflowers => Grass { blades: 34, flowers: 0.25, ..base },
        }
    }

    fn blade_material(&self) -> Material {
        let c = self.color;
        Material { diffuse_color: c, ambient_color: c, diffuse: 0.85, ambient: 0.3, specular: 0.12, specular_exponent: 12.0, ..Material::default() }
    }

    fn flower_material(&self) -> Material {
        let c = self.flower_color;
        Material { diffuse_color: c, ambient_color: c, diffuse: 0.9, ambient: 0.35, specular: 0.1, specular_exponent: 10.0, ..Material::default() }
    }
}

/// A new tuft of grass `height` tall.
pub fn new_object(g: Grass, height: f64) -> Object {
    let (mesh, size) = build(&g);
    let mut o = Object::new(g.kind.label(), Shape::Mesh(Arc::new(mesh)));
    o.transform.scale = size * (height / size.y.max(1e-9));
    o.material = g.blade_material();
    o.parts = vec![g.blade_material(), g.flower_material()];
    o.grass = Some(g);
    o
}

/// Rebuild a tuft after its settings changed, keeping its height. The colours are put into
/// its two materials when they changed.
pub fn rebuild(o: &mut Object, g: Grass) {
    let (mesh, size) = build(&g);
    let height = o.transform.scale.y;
    let old = o.grass.clone();
    o.shape = Shape::Mesh(Arc::new(mesh));
    o.transform.scale = size * (height / size.y.max(1e-9));
    if o.parts.len() < 2 {
        o.parts = vec![g.blade_material(), g.flower_material()];
    }
    if old.as_ref().is_none_or(|p| p.color != g.color) {
        for m in [&mut o.parts[0], &mut o.material] {
            m.diffuse_color = g.color;
            m.ambient_color = g.color;
        }
    }
    if old.as_ref().is_none_or(|p| p.flower_color != g.flower_color) {
        o.parts[1].diffuse_color = g.flower_color;
        o.parts[1].ambient_color = g.flower_color;
    }
    o.grass = Some(g);
}

/// Blade segments from root to tip.
const SEGMENTS: usize = 4;

/// The tuft's mesh, fitted into -1..1, and its size along each axis (height 1 before fitting).
pub fn build(g: &Grass) -> (Mesh, Vec3) {
    let mut rng = Rng::new(g.seed as u64 * 48_271 + 11);
    let mut r = || rng.next_f64();
    let (mut pos, mut col, mut tris): (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<Tri>) = (Vec::new(), Vec::new(), Vec::new());
    let blades = g.blades.clamp(1, 400);
    let spread = g.spread.clamp(0.0, 1.0);
    let tips = g.tips.clamp(0.0, 1.0);
    for b in 0..blades {
        // where the root sits (a small round patch) and which way the blade leans
        let (ra, rr) = (r() * TAU, r().sqrt() * 0.12);
        let root = v3(ra.cos() * rr, 0.0, ra.sin() * rr);
        let heading = if rr > 1e-6 { ra + (r() - 0.5) * 1.2 } else { r() * TAU };
        let out = v3(heading.cos(), 0.0, heading.sin());
        let len = 1.0 - g.ragged.clamp(0.0, 1.0) * r() * 0.6;
        let lean = spread * (0.4 + 0.6 * r()) * 1.1;
        let bend = g.bend.clamp(0.0, 1.0) * (0.5 + r());
        // the blade turns about its own length a little, so the tuft doesn't look combed
        let twist = (r() - 0.5) * 1.6;
        let width = g.width.clamp(0.005, 0.3) * (0.7 + 0.6 * r());
        let shade = 0.8 + 0.35 * r();
        let base = pos.len() as u32;
        let mut p = root;
        let mut prev_dir = (Vec3::Y * (1.0 - lean) + out * lean).normalized();
        for s in 0..=SEGMENTS {
            let t = s as f64 / SEGMENTS as f64;
            if s > 0 {
                // bending over more and more towards the tip
                let dir = (prev_dir + out * (bend * t * 0.9) - Vec3::Y * (bend * t * t * 0.5)).normalized();
                p += dir * (len / SEGMENTS as f64);
                prev_dir = dir;
            }
            let side_a = heading + std::f64::consts::FRAC_PI_2 + twist * t;
            let side = v3(side_a.cos(), 0.0, side_a.sin());
            let w = width * (1.0 - t).powf(0.8) * 0.5;
            // dark at the root, lighter and yellower at the tip
            let k = 0.55 + 0.45 * t;
            let c = v3(k + tips * t * 0.5, k + tips * t * 0.35, k) * shade;
            for q in [p - side * w, p + side * w] {
                pos.push([q.x as f32, q.y as f32, q.z as f32]);
                col.push([c.x as f32, c.y as f32, c.z as f32]);
            }
        }
        for s in 0..SEGMENTS as u32 {
            let (a, c) = (base + 2 * s, base + 2 * s + 2);
            tris.push(Tri { v: [a, c, a + 1], n: [NONE; 3], t: [NONE; 3], part: 0 });
            if s + 1 < SEGMENTS as u32 {
                tris.push(Tri { v: [a + 1, c, c + 1], n: [NONE; 3], t: [NONE; 3], part: 0 });
            }
        }
        // a flower head on some of the blades: five petals round the tip, facing up
        if g.flowers > 0.0 && (b as f64 + 0.5) / blades as f64 <= g.flowers.clamp(0.0, 1.0) {
            let centre = p + Vec3::Y * 0.01;
            let size = 0.06 + 0.03 * r();
            let first = pos.len() as u32;
            pos.push([centre.x as f32, centre.y as f32, centre.z as f32]);
            col.push([1.0, 0.95, 0.6]);
            let turn = r() * TAU;
            for k in 0..10 {
                let a = turn + TAU * k as f64 / 10.0;
                let rad = if k % 2 == 0 { size } else { size * 0.35 };
                let q = centre + v3(a.cos() * rad, 0.004 * (k % 2) as f64, a.sin() * rad);
                pos.push([q.x as f32, q.y as f32, q.z as f32]);
                col.push([1.0, 1.0, 1.0]);
            }
            for k in 0..10u32 {
                tris.push(Tri { v: [first, first + 1 + (k + 1) % 10, first + 1 + k], n: [NONE; 3], t: [NONE; 3], part: 1 });
            }
        }
    }
    let mut mesh = Mesh::new(pos, Vec::new(), Vec::new(), col, tris, vec!["Blades".into(), "Flowers".into()]);
    let size = mesh.normalise();
    (mesh, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_makes_a_tuft_spreading_out_from_its_roots() {
        for kind in GrassKind::ALL {
            let g = Grass::preset(kind);
            let (mesh, size) = build(&g);
            let blade_tris = SEGMENTS * 2 - 1;
            assert!(mesh.tris.len() >= g.blades as usize * blade_tris, "{kind:?}");
            assert!(size.y > 0.3 && size.x > 0.1, "{kind:?}: {size:?}");
            // roots near the middle of the bottom, tips spread round
            let low: Vec<_> = mesh.positions.iter().filter(|p| p[1] < -0.95).collect();
            assert!(!low.is_empty());
            let spread_low = low.iter().map(|p| p[0].abs().max(p[2].abs())).fold(0.0f32, f32::max);
            assert!(spread_low < 0.8, "{kind:?}: roots reach {spread_low}");
            let flowers = mesh.tris.iter().filter(|t| t.part == 1).count();
            assert_eq!(flowers > 0, kind == GrassKind::Wildflowers, "{kind:?}");
        }
    }
}
