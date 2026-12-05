//! Tree Lab: trees grown from a few settings. A trunk splits into branches, those into
//! smaller ones, level by level; the last twigs carry leaves. Bark and leaves are two
//! material parts. Each leaf gets a slight tint of its own (vertex colours multiply the
//! material's colour, which stays free to change).

use super::math::{v3, Rng, Vec3};
use super::mesh::{Mesh, Tri, NONE};
use super::scene::{Material, Object, Shape};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TreeKind {
    Oak,
    Pine,
    Birch,
    Willow,
    Bush,
    Dead,
    Palm,
}

impl TreeKind {
    pub const ALL: [TreeKind; 7] = [TreeKind::Oak, TreeKind::Pine, TreeKind::Birch, TreeKind::Willow, TreeKind::Bush, TreeKind::Dead, TreeKind::Palm];
    pub fn label(self) -> &'static str {
        match self {
            TreeKind::Oak => "Broadleaf (oak)",
            TreeKind::Pine => "Conifer (pine)",
            TreeKind::Birch => "Birch",
            TreeKind::Willow => "Weeping willow",
            TreeKind::Bush => "Bush",
            TreeKind::Dead => "Dead tree",
            TreeKind::Palm => "Palm",
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Tree {
    pub kind: TreeKind,
    pub seed: u32,
    /// Trunk thickness at the base, as a share of the tree's height.
    pub trunk: f64,
    /// How many times branches split (1 to 4).
    pub levels: u32,
    /// Branches growing from each branch.
    pub branches: u32,
    /// Angle between a branch and the one it grows from (degrees).
    pub spread: f64,
    /// Child branch length as a share of its parent's.
    pub reach: f64,
    /// Branches bend up (positive) or droop (negative).
    pub bend: f64,
    /// How crooked the branches grow (0 = straight).
    pub twist: f64,
    /// Leaves per twig, as a factor (0 = bare).
    pub leaves: f64,
    /// Leaf size, as a share of the tree's height.
    pub leaf_size: f64,
    pub bark_color: Vec3,
    pub leaf_color: Vec3,
}

impl Default for Tree {
    fn default() -> Self {
        Tree::preset(TreeKind::Oak)
    }
}

impl Tree {
    pub fn preset(kind: TreeKind) -> Tree {
        let base = Tree {
            kind,
            seed: 1,
            trunk: 0.035,
            levels: 3,
            branches: 5,
            spread: 45.0,
            reach: 0.6,
            bend: 0.15,
            twist: 0.3,
            leaves: 1.0,
            leaf_size: 0.045,
            bark_color: v3(0.32, 0.24, 0.17),
            leaf_color: v3(0.22, 0.42, 0.14),
        };
        match kind {
            TreeKind::Oak => Tree { branches: 6, spread: 55.0, reach: 0.72, leaves: 1.5, leaf_size: 0.05, ..base },
            TreeKind::Pine => Tree { trunk: 0.025, levels: 2, branches: 34, spread: 95.0, reach: 0.32, bend: -0.1, twist: 0.12, leaves: 1.2, leaf_size: 0.03, bark_color: v3(0.3, 0.2, 0.14), leaf_color: v3(0.1, 0.28, 0.14), ..base },
            TreeKind::Birch => Tree { trunk: 0.02, branches: 6, spread: 34.0, reach: 0.6, bend: 0.3, twist: 0.25, leaves: 1.6, leaf_size: 0.035, bark_color: v3(0.85, 0.83, 0.78), leaf_color: v3(0.4, 0.58, 0.2), ..base },
            TreeKind::Willow => Tree { trunk: 0.04, branches: 6, spread: 55.0, reach: 0.75, bend: -0.75, twist: 0.2, leaves: 1.6, leaf_size: 0.04, leaf_color: v3(0.38, 0.52, 0.2), ..base },
            TreeKind::Bush => Tree { trunk: 0.02, levels: 3, branches: 6, spread: 50.0, reach: 0.65, bend: 0.2, twist: 0.4, leaves: 1.3, leaf_size: 0.09, leaf_color: v3(0.2, 0.38, 0.13), ..base },
            TreeKind::Dead => Tree { trunk: 0.03, levels: 4, branches: 3, spread: 40.0, reach: 0.62, bend: 0.1, twist: 0.7, leaves: 0.0, bark_color: v3(0.36, 0.33, 0.3), ..base },
            TreeKind::Palm => Tree { trunk: 0.05, levels: 1, branches: 9, spread: 0.0, reach: 0.4, bend: 0.0, twist: 0.3, leaves: 1.0, leaf_size: 0.08, bark_color: v3(0.45, 0.36, 0.26), leaf_color: v3(0.25, 0.45, 0.15), ..base },
        }
    }

    fn bark(&self) -> Material {
        let c = self.bark_color;
        Material { diffuse_color: c, ambient_color: c, diffuse: 0.8, ambient: 0.25, specular: 0.05, specular_exponent: 10.0, ..Material::default() }
    }

    fn foliage(&self) -> Material {
        let c = self.leaf_color;
        Material { diffuse_color: c, ambient_color: c, diffuse: 0.85, ambient: 0.3, specular: 0.15, specular_exponent: 25.0, ..Material::default() }
    }
}

/// A new tree object `height` tall.
pub fn new_object(t: Tree, height: f64) -> Object {
    let (mesh, size) = build(&t);
    let mut o = Object::new(TreeKind::label(t.kind), Shape::Mesh(Arc::new(mesh)));
    o.transform.scale = size * height;
    o.material = t.bark();
    o.parts = vec![t.bark(), t.foliage()];
    o.tree = Some(t);
    o
}

/// Rebuild a tree object after its settings changed, keeping its height. The colours are
/// put into its two materials when they changed.
pub fn rebuild(o: &mut Object, t: Tree) {
    let (mesh, size) = build(&t);
    let unit = o.tree.as_ref().map_or(1.0, |old| o.transform.scale.y / build(old).1.y.max(1e-9));
    let old = o.tree.clone();
    o.shape = Shape::Mesh(Arc::new(mesh));
    o.transform.scale = size * unit;
    if o.parts.len() < 2 {
        o.parts = vec![t.bark(), t.foliage()];
    }
    if old.as_ref().is_none_or(|p| p.bark_color != t.bark_color) {
        o.parts[0].diffuse_color = t.bark_color;
        o.parts[0].ambient_color = t.bark_color;
        o.material.diffuse_color = t.bark_color;
        o.material.ambient_color = t.bark_color;
    }
    if old.as_ref().is_none_or(|p| p.leaf_color != t.leaf_color) {
        o.parts[1].diffuse_color = t.leaf_color;
        o.parts[1].ambient_color = t.leaf_color;
    }
    o.tree = Some(t);
}

/// Collects the tree's triangles.
struct Builder {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 3]>,
    tris: Vec<Tri>,
}

fn f3(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

/// Any unit vector at right angles to `d`.
fn perpendicular(d: Vec3) -> Vec3 {
    let a = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    d.cross(a).normalized()
}

/// Turn `v` about the unit axis `k` by `angle` (radians).
fn rotate(v: Vec3, k: Vec3, angle: f64) -> Vec3 {
    let (s, c) = angle.sin_cos();
    v * c + k.cross(v) * s + k * (k.dot(v) * (1.0 - c))
}

impl Builder {
    /// A tapered tube through `points` with radii `radii`, `sides` round, smooth-shaded.
    fn tube(&mut self, points: &[Vec3], radii: &[f64], sides: usize) {
        let base = self.pos.len();
        let mut side = perpendicular(points[1] - points[0]);
        for (k, (&p, &r)) in points.iter().zip(radii).enumerate() {
            let d = if k + 1 < points.len() { points[k + 1] - p } else { p - points[k - 1] }.normalized();
            // carry the ring's orientation along the bend so it doesn't twist
            side = (side - d * side.dot(d)).normalized();
            let up = d.cross(side);
            for j in 0..sides {
                let a = TAU * j as f64 / sides as f64;
                let n = side * a.cos() + up * a.sin();
                self.pos.push(f3(p + n * r));
                self.nor.push(f3(n));
                self.col.push([1.0; 3]);
            }
        }
        for k in 0..points.len() - 1 {
            for j in 0..sides {
                let (a, b) = (base + k * sides + j, base + k * sides + (j + 1) % sides);
                let (c, d) = (a + sides, b + sides);
                for v in [[a, c, b], [b, c, d]] {
                    let v = v.map(|i| i as u32);
                    self.tris.push(Tri { v, n: v, t: [NONE; 3], part: 0 });
                }
            }
        }
    }

    /// A leaf: a diamond along `dir`, folded a little along its middle, with its own tint.
    fn leaf(&mut self, at: Vec3, dir: Vec3, side: Vec3, length: f64, width: f64, tint: f32) {
        let fold = dir.cross(side).normalized() * (width * 0.25);
        let pts = [at, at + dir * (length * 0.35) + side * (width * 0.5) + fold, at + dir * length, at + dir * (length * 0.35) - side * (width * 0.5) + fold];
        let base = self.pos.len() as u32;
        for p in pts {
            self.pos.push(f3(p));
            self.nor.push([0.0, 1.0, 0.0]);
            self.col.push([tint, tint * (0.95 + 0.1 * (tint - 0.9)), tint]);
        }
        for v in [[0, 1, 2], [0, 2, 3]] {
            self.tris.push(Tri { v: v.map(|i| base + i), n: [NONE; 3], t: [NONE; 3], part: 1 });
        }
    }
}

struct Grow<'a> {
    t: &'a Tree,
    rng: Rng,
    b: Builder,
    /// Leaves made so far, to keep a huge setting from making millions.
    leaf_count: usize,
}

const MAX_LEAVES: usize = 60_000;

impl Grow<'_> {
    fn r(&mut self) -> f64 {
        self.rng.next_f64()
    }

    /// Grow one branch from `start` along `dir`; `level` 0 is the trunk.
    fn branch(&mut self, start: Vec3, dir: Vec3, length: f64, radius: f64, level: u32) {
        let t = self.t;
        let last = level >= t.levels;
        let segs = if level == 0 { 8 } else { 5 };
        let sides = match level {
            0 => 9,
            1 => 6,
            _ => 4,
        };
        // the path: each step leans toward up (or down) and wanders a little
        let mut pts = vec![start];
        let mut radii = vec![radius];
        let mut d = dir.normalized();
        // the trunk tapers well into the crown; branches less, twigs to a point
        let end_radius = radius * match (level, last) {
            (_, true) => 0.25,
            (0, _) => 0.3,
            _ => 0.45,
        };
        for k in 1..=segs {
            let wander = v3(self.r() - 0.5, self.r() - 0.5, self.r() - 0.5) * (t.twist * if level == 0 { 0.25 } else { 0.6 });
            let pull = if level == 0 { 0.0 } else { t.bend * 0.35 };
            d = (d + wander + Vec3::Y * pull).normalized();
            let p = pts[k - 1] + d * (length / segs as f64);
            pts.push(p);
            let s = k as f64 / segs as f64;
            radii.push(radius + (end_radius - radius) * s);
        }
        self.b.tube(&pts, &radii, sides);
        let at = |s: f64, pts: &[Vec3]| -> (Vec3, Vec3) {
            let x = s * segs as f64;
            let k = (x.floor() as usize).min(segs - 1);
            let f = x - k as f64;
            (pts[k] + (pts[k + 1] - pts[k]) * f, (pts[k + 1] - pts[k]).normalized())
        };
        if last {
            self.leaves_on(&pts, length, level);
            return;
        }
        // children, spiralling round the branch by the golden angle
        let n = if level == 0 { t.branches.max(1) } else { (t.branches.max(1) as f64 * 0.85).round().max(1.0) as u32 };
        let golden = PI * (3.0 - 5f64.sqrt());
        let mut roll = self.r() * TAU;
        let (from, to) = match (t.kind, level) {
            (TreeKind::Pine, 0) => (0.2, 0.97),
            (TreeKind::Bush, 0) => (0.05, 0.5),
            (_, 0) => (0.38, 0.95),
            _ => (0.25, 0.95),
        };
        for c in 0..n {
            let s = from + (to - from) * (c as f64 + 0.3 + 0.4 * self.r()) / n as f64;
            let (p, pd) = at(s, &pts);
            roll += golden + (self.r() - 0.5) * 0.4;
            let axis = rotate(perpendicular(pd), pd, roll);
            let spread = (t.spread * (0.8 + 0.4 * self.r())).to_radians();
            let cd = rotate(pd, axis, spread);
            // conifers: branches shorten toward the top, making the cone
            let shape = match (t.kind, level) {
                (TreeKind::Pine, 0) => (1.0 - s).powf(0.9) * 1.6,
                _ => 1.0 - 0.35 * s,
            };
            let cl = length * t.reach * shape * (0.8 + 0.4 * self.r());
            let cr = (radius + (end_radius - radius) * s) * 0.62;
            if cl > 1e-4 {
                self.branch(p, cd, cl, cr, level + 1);
            }
        }
        // a trunk or branch also keeps going past its last split, in leaves
        if level + 1 == t.levels && t.kind != TreeKind::Pine {
            self.leaves_on(&pts[segs / 2..], length * 0.5, level);
        }
    }

    /// Leaves along the outer part of a twig.
    fn leaves_on(&mut self, pts: &[Vec3], length: f64, level: u32) {
        let t = self.t;
        if t.leaves <= 0.0 || self.leaf_count >= MAX_LEAVES {
            return;
        }
        let count = ((10.0 + length * 60.0) * t.leaves).round() as usize;
        let segs = pts.len() - 1;
        let size = t.leaf_size;
        for _ in 0..count.min(MAX_LEAVES - self.leaf_count) {
            let s = 0.3 + 0.7 * self.r();
            let x = s * segs as f64;
            let k = (x.floor() as usize).min(segs - 1);
            let p = pts[k] + (pts[k + 1] - pts[k]) * (x - k as f64);
            let along = (pts[k + 1] - pts[k]).normalized();
            let out = rotate(perpendicular(along), along, self.r() * TAU);
            let (dir, len, wid) = match t.kind {
                // needles: thin, pointing out and forward
                TreeKind::Pine => ((out + along * 0.8).normalized(), size * 1.4, size * 0.22),
                // long thin leaves hanging down
                TreeKind::Willow => ((out * 0.3 - Vec3::Y + along * 0.2).normalized(), size * 2.2, size * 0.35),
                _ => ((out + along * 0.5 + v3(self.r() - 0.5, self.r() - 0.3, self.r() - 0.5)).normalized(), size, size * 0.7),
            };
            let side = rotate(perpendicular(dir), dir, self.r() * TAU);
            let tint = (0.82 + 0.3 * self.r()) as f32;
            let len = len * (0.8 + 0.4 * self.r());
            self.b.leaf(p, dir, side, len, wid, tint);
            self.leaf_count += 1;
        }
        let _ = level;
    }
}

/// Build the tree's mesh, fitted into the canonical box, and its size (height 1).
pub fn build(t: &Tree) -> (Mesh, Vec3) {
    if t.kind == TreeKind::Palm {
        return palm(t);
    }
    let t = &Tree { levels: t.levels.clamp(1, 4), ..t.clone() };
    let mut g = Grow { t, rng: Rng::new(t.seed as u64 * 9_176_281 + 7), b: Builder { pos: Vec::new(), nor: Vec::new(), col: Vec::new(), tris: Vec::new() }, leaf_count: 0 };
    let trunk_len = match t.kind {
        TreeKind::Pine => 1.0,
        TreeKind::Bush => 0.25,
        TreeKind::Willow => 0.55,
        _ => 0.6,
    };
    let lean = v3(g.r() - 0.5, 0.0, g.r() - 0.5) * (t.twist * 0.15);
    g.branch(Vec3::ZERO, (Vec3::Y + lean).normalized(), trunk_len, t.trunk.max(0.002), 0);
    let b = g.b;
    let mut mesh = Mesh::new(b.pos, b.nor, Vec::new(), b.col, b.tris, vec!["Bark".into(), "Leaves".into()]);
    let size = mesh.normalise();
    // height 1, keeping proportions
    (mesh, size / size.y.max(1e-9))
}

/// Palms come from the palm model the sample scenes use, coloured like the other trees.
fn palm(t: &Tree) -> (Mesh, Vec3) {
    let o = super::presets::palm_tree("Palm", t.seed, 1.0);
    let Shape::Mesh(m) = o.shape else { unreachable!() };
    let mut mesh = (*m).clone();
    mesh.part_names = vec!["Bark".into(), "Leaves".into()];
    let s = o.transform.scale;
    (mesh, s / s.y.max(1e-9))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_grows_bark_and_the_right_leaves() {
        for kind in TreeKind::ALL {
            let t = Tree::preset(kind);
            let (mesh, size) = build(&t);
            assert!((size.y - 1.0).abs() < 1e-9 && size.x > 0.05 && size.z > 0.05, "{kind:?} size {size:?}");
            let bark = mesh.tris.iter().filter(|t| t.part == 0).count();
            let leaves = mesh.tris.iter().filter(|t| t.part == 1).count();
            assert!(bark > 20, "{kind:?}: {bark} bark triangles");
            assert_eq!(leaves > 0, t.leaves > 0.0, "{kind:?}: {leaves} leaf triangles");
            assert!(mesh.tris.len() < 300_000, "{kind:?}: {} triangles", mesh.tris.len());
            assert!(mesh.positions.iter().flatten().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn the_same_seed_grows_the_same_tree() {
        let a = build(&Tree::preset(TreeKind::Oak)).0;
        let b = build(&Tree::preset(TreeKind::Oak)).0;
        let c = build(&Tree { seed: 2, ..Tree::preset(TreeKind::Oak) }).0;
        assert_eq!(a.positions, b.positions);
        assert_ne!(a.positions, c.positions);
    }

    /// Development aid: `VF_POST_OUT=dir cargo test tree::tests::look -- --ignored` renders
    /// every kind in a row.
    #[test]
    #[ignore]
    fn look() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let mut s = crate::engine::presets::lake_scene();
        s.objects.retain(|o| matches!(o.shape, Shape::Plane) && o.name.to_lowercase().contains("water"));
        let ground = Object::new("Ground", Shape::Plane).at(v3(0.0, 0.01, 0.0)).with_material(Material { diffuse_color: v3(0.35, 0.45, 0.25), ..Material::default() });
        s.objects.push(ground);
        let cam = s.camera.position;
        let f = s.camera.forward();
        let fwd = v3(f.x, 0.0, f.z).normalized();
        let right = Vec3::Y.cross(fwd).normalized();
        let t0 = std::time::Instant::now();
        for (k, kind) in TreeKind::ALL.into_iter().enumerate() {
            let mut o = new_object(Tree::preset(kind), if kind == TreeKind::Bush { 3.0 } else { 9.0 });
            let at = cam + fwd * 46.0 + right * ((k as f64 - 3.0) * 7.0);
            o.transform.position = v3(at.x, o.transform.scale.y * 0.5, at.z);
            s.objects.push(o);
        }
        println!("built in {:.2} s", t0.elapsed().as_secs_f64());
        s.camera.look_at(cam + fwd * 46.0 + v3(0.0, 3.5, 0.0) - v3(0.0, cam.y, 0.0));
        let (w, h) = (900, 400);
        let fb = Framebuffer::new(w, h);
        let t1 = std::time::Instant::now();
        render(&s, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        println!("rendered in {:.2} s", t1.elapsed().as_secs_f64());
        image::save_buffer(dir.join("trees.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
