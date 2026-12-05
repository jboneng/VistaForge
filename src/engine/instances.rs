//! Instances: one object standing for many copies of a few shared models (a meadow of grass
//! tufts, a field of stones). Each copy keeps only its placement; a tree of boxes over the
//! copies finds the few a ray can meet, and the ray is then traced in that copy's model.
//! Memory and render time grow with the copies' placements, not with their triangles.
//!
//! The object's own space is the box round all the copies (-1..1 on every axis, like any
//! model), so moving or scaling the object moves or scales the whole field. A saved scene
//! keeps the scatter that made the copies (`Recipe`), not the copies, and they are placed
//! again when the scene is opened.

use super::math::{v3, Mat3, Vec3};
use super::mesh::{Mesh, MeshSurface, TriHit};
use std::sync::{Arc, OnceLock};

/// One copy: which model, and the map from the model's space into the object's.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub mesh: u32,
    m: [f32; 9],
    inv: [f32; 9],
    off: [f32; 3],
}

/// A copy as it stands in the world: model, position, rotation (degrees) and size, as an
/// object with that model as its shape would have them.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub mesh: u32,
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
}

/// How the copies were made, so they can be made again: the scatter's settings, the surface
/// (by place in the scene and by name, in case objects moved), the box the copies were
/// fitted into, and each model's size as an object.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Recipe {
    pub settings: super::scatter::ScatterSettings,
    pub onto: usize,
    pub onto_name: String,
    pub centre: Vec3,
    pub size: Vec3,
    /// The original's place before it was scattered (copies on the ground spread round it).
    pub origin: Vec3,
    /// The original's rotation and size.
    pub rotation: Vec3,
    pub scale: Vec3,
    /// Each model's size as an object (before the size range), and whether each copy picks
    /// one at random (varied rocks).
    pub models: Vec<Vec3>,
    #[serde(default)]
    pub varied: bool,
    /// The rock settings of each model, for varied rocks (empty otherwise).
    #[serde(default)]
    pub rocks: Vec<super::rock::Rock>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Instances {
    pub meshes: Vec<Arc<Mesh>>,
    pub recipe: Option<Recipe>,
    /// Rebuilt from the recipe when a scene is opened.
    #[serde(skip)]
    pub items: Vec<Item>,
    #[serde(skip)]
    bvh: OnceLock<Bvh>,
}

impl std::fmt::Debug for Instances {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Instances({} models, {} copies)", self.meshes.len(), self.items.len())
    }
}

impl Clone for Instances {
    fn clone(&self) -> Self {
        Instances { meshes: self.meshes.clone(), recipe: self.recipe.clone(), items: self.items.clone(), bvh: OnceLock::new() }
    }
}

impl PartialEq for Instances {
    fn eq(&self, other: &Self) -> bool {
        self.meshes.len() == other.meshes.len() && self.meshes.iter().zip(&other.meshes).all(|(a, b)| Arc::ptr_eq(a, b)) && self.recipe == other.recipe && self.items.len() == other.items.len()
    }
}

fn to9(m: &Mat3) -> [f32; 9] {
    std::array::from_fn(|k| m.m[k / 3][k % 3] as f32)
}

fn mul9(m: &[f32; 9], v: Vec3) -> Vec3 {
    let f = |k: usize| m[k] as f64;
    v3(f(0) * v.x + f(1) * v.y + f(2) * v.z, f(3) * v.x + f(4) * v.y + f(5) * v.z, f(6) * v.x + f(7) * v.y + f(8) * v.z)
}

/// The transpose of `m` times `v` (normals go through the inverse's transpose).
fn mul9t(m: &[f32; 9], v: Vec3) -> Vec3 {
    let f = |k: usize| m[k] as f64;
    v3(f(0) * v.x + f(3) * v.y + f(6) * v.z, f(1) * v.x + f(4) * v.y + f(7) * v.z, f(2) * v.x + f(5) * v.y + f(8) * v.z)
}

impl Instances {
    /// Copies of `meshes` at `placements`, fitted into the box (`centre`, `size`): the object
    /// standing for them sits at `centre` with scale `size`.
    pub fn new(meshes: Vec<Arc<Mesh>>, placements: &[Placement], centre: Vec3, size: Vec3, recipe: Option<Recipe>) -> Instances {
        let fit = v3(2.0 / size.x.max(1e-9), 2.0 / size.y.max(1e-9), 2.0 / size.z.max(1e-9));
        let items = placements
            .iter()
            .map(|p| {
                // the model's -1..1 box is its scale across, like any object
                let m = Mat3::scale(fit) * Mat3::euler_deg(p.rotation) * Mat3::scale(p.scale * 0.5);
                let off = (p.position - centre).mul_elem(fit);
                Item { mesh: p.mesh, m: to9(&m), inv: to9(&m.inverse()), off: [off.x as f32, off.y as f32, off.z as f32] }
            })
            .collect();
        Instances { meshes, recipe, items, bvh: OnceLock::new() }
    }

    /// The copies bent over (by the wind): each copy's points move sideways by `lean(root)`
    /// times their height above its root, in the field's space, the root staying put.
    /// `lean`'s y is how much the copy's height changes (-0.1 = a tenth lower), so a leaning
    /// blade keeps its length.
    pub fn swayed(&self, lean: impl Fn(Vec3) -> Vec3) -> Instances {
        let items = self
            .items
            .iter()
            .map(|it| {
                let m = Mat3 { m: std::array::from_fn(|r| std::array::from_fn(|c| it.m[r * 3 + c] as f64)) };
                let off = v3(it.off[0] as f64, it.off[1] as f64, it.off[2] as f64);
                // the model's bottom (-1 in its own space) is where the copy stands
                let up = m.mul_vec(Vec3::Y);
                let s = lean(off - up);
                let shear = Mat3 { m: [[1.0, s.x, 0.0], [0.0, 1.0 + s.y, 0.0], [0.0, s.z, 1.0]] };
                let m = shear * m;
                let off = off + s * up.y;
                Item { mesh: it.mesh, m: to9(&m), inv: to9(&m.inverse()), off: [off.x as f32, off.y as f32, off.z as f32] }
            })
            .collect();
        Instances { meshes: self.meshes.clone(), recipe: self.recipe.clone(), items, bvh: OnceLock::new() }
    }

    /// The box round `placements` (centre and size): where the object goes.
    pub fn bounds(placements: &[Placement]) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f64::INFINITY);
        let mut hi = Vec3::splat(f64::NEG_INFINITY);
        for p in placements {
            let m = Mat3::euler_deg(p.rotation) * Mat3::scale(p.scale * 0.5);
            let h = v3(m.m[0].iter().map(|x| x.abs()).sum(), m.m[1].iter().map(|x| x.abs()).sum(), m.m[2].iter().map(|x| x.abs()).sum());
            lo = lo.min(p.position - h);
            hi = hi.max(p.position + h);
        }
        if placements.is_empty() {
            return (Vec3::ZERO, Vec3::ONE);
        }
        ((lo + hi) * 0.5, (hi - lo).max(Vec3::splat(1e-3)))
    }

    /// Where each copy stands, in the object's own space (-1..1), for the wireframe.
    pub fn centres(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.items.iter().map(|it| v3(it.off[0] as f64, it.off[1] as f64, it.off[2] as f64))
    }

    /// Where a point of copy `k`'s model (in its -1..1 space) is, in the object's space.
    #[cfg(test)]
    pub fn point_of(&self, k: usize, q: Vec3) -> Vec3 {
        let it = &self.items[k];
        mul9(&it.m, q) + v3(it.off[0] as f64, it.off[1] as f64, it.off[2] as f64)
    }

    /// A copy's box in the object's space: centre and half size.
    fn item_box(it: &Item) -> (Vec3, Vec3) {
        let a = |k: usize| it.m[k].abs() as f64;
        (v3(it.off[0] as f64, it.off[1] as f64, it.off[2] as f64), v3(a(0) + a(1) + a(2), a(3) + a(4) + a(5), a(6) + a(7) + a(8)))
    }

    fn bvh(&self) -> &Bvh {
        self.bvh.get_or_init(|| Bvh::build(&self.items))
    }

    /// Nearest hit in the object's space: distance, normal and (copy, triangle).
    pub fn intersect(&self, o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<(f64, Vec3, TriHit)> {
        if self.items.is_empty() {
            return None;
        }
        let bvh = self.bvh();
        let inv = v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut best: Option<(f64, Vec3, TriHit)> = None;
        let mut tm = tmax;
        // boxes still to look into, each with the distance at which the ray enters it; the
        // nearer child first, so a hit found there rules out most of the farther one
        let Some(enter) = slab(o, inv, bvh.nodes[0].lo, bvh.nodes[0].hi, tmin, tm) else { return None };
        let mut stack = [(0u32, 0.0f64); 64];
        stack[0] = (0, enter);
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let (idx, enter) = stack[sp];
            if enter > tm {
                continue;
            }
            let n = &bvh.nodes[idx as usize];
            if n.count > 0 {
                for &k in &bvh.order[n.first as usize..(n.first + n.count) as usize] {
                    let it = &self.items[k as usize];
                    let off = v3(it.off[0] as f64, it.off[1] as f64, it.off[2] as f64);
                    let (lo, ld) = (mul9(&it.inv, o - off), mul9(&it.inv, d));
                    // the same t: the copy's space is an affine map of the object's
                    if let Some((t, n, mut h)) = self.meshes[it.mesh as usize].intersect(lo, ld, tmin, tm) {
                        if t < tm {
                            tm = t;
                            h.inst = k;
                            best = Some((t, mul9t(&it.inv, n), h));
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                let (left, right) = (idx + 1, n.first);
                let l = slab(o, inv, bvh.nodes[left as usize].lo, bvh.nodes[left as usize].hi, tmin, tm);
                let r = slab(o, inv, bvh.nodes[right as usize].lo, bvh.nodes[right as usize].hi, tmin, tm);
                match (l, r) {
                    (Some(tl), Some(tr)) => {
                        let (near, far) = if tr < tl { ((right, tr), (left, tl)) } else { ((left, tl), (right, tr)) };
                        stack[sp] = far;
                        stack[sp + 1] = near;
                        sp += 2;
                    }
                    (Some(tl), None) => {
                        stack[sp] = (left, tl);
                        sp += 1;
                    }
                    (None, Some(tr)) => {
                        stack[sp] = (right, tr);
                        sp += 1;
                    }
                    (None, None) => {}
                }
            }
        }
        best
    }

    /// Normal, texture coordinate, tangent, colour and part at a hit, in the object's space.
    pub fn surface(&self, h: TriHit, geometric: Vec3) -> MeshSurface {
        let it = &self.items[h.inst as usize];
        let mesh = &self.meshes[it.mesh as usize];
        // back into the model's space for its own smooth normal, then out again
        let mut s = mesh.surface(h, mul9t(&it.m, geometric));
        s.normal = mul9t(&it.inv, s.normal);
        s.tangent = mul9(&it.m, s.tangent);
        s
    }

    /// Triangles in all the copies together (what the copies would cost as separate objects).
    pub fn triangles(&self) -> usize {
        self.items.iter().map(|it| self.meshes[it.mesh as usize].tris.len()).sum()
    }
}

/// Where the ray enters the box, if it meets it within (tmin, tmax).
fn slab(o: Vec3, inv: Vec3, lo: [f32; 3], hi: [f32; 3], tmin: f64, tmax: f64) -> Option<f64> {
    let (mut t0, mut t1) = (tmin, tmax);
    for a in 0..3 {
        let (ta, tb) = ((lo[a] as f64 - o[a]) * inv[a], (hi[a] as f64 - o[a]) * inv[a]);
        let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
        if ta.is_nan() || tb.is_nan() {
            continue;
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
        if t1 < t0 {
            return None;
        }
    }
    Some(t0)
}

struct Node {
    lo: [f32; 3],
    hi: [f32; 3],
    /// Leaf: first copy in `order` and how many; inner: the right child (count 0).
    first: u32,
    count: u32,
}

struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

impl Bvh {
    fn build(items: &[Item]) -> Bvh {
        let boxes: Vec<(Vec3, Vec3)> = items.iter().map(Instances::item_box).collect();
        let mut order: Vec<u32> = (0..items.len() as u32).collect();
        let mut nodes = Vec::with_capacity(items.len() / 2 + 1);
        Bvh::node(&mut nodes, &mut order, &boxes, 0, items.len());
        Bvh { nodes, order }
    }

    fn node(nodes: &mut Vec<Node>, order: &mut [u32], boxes: &[(Vec3, Vec3)], start: usize, end: usize) -> usize {
        let mut lo = Vec3::splat(f64::INFINITY);
        let mut hi = Vec3::splat(f64::NEG_INFINITY);
        let mut clo = Vec3::splat(f64::INFINITY);
        let mut chi = Vec3::splat(f64::NEG_INFINITY);
        for &k in &order[start..end] {
            let (c, h) = boxes[k as usize];
            lo = lo.min(c - h);
            hi = hi.max(c + h);
            clo = clo.min(c);
            chi = chi.max(c);
        }
        let f = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
        // a little slack so rounding to f32 never cuts a copy's box short
        let pad = (hi - lo).length() * 1e-5 + 1e-6;
        let me = nodes.len();
        nodes.push(Node { lo: f(lo - Vec3::splat(pad)), hi: f(hi + Vec3::splat(pad)), first: start as u32, count: (end - start) as u32 });
        if end - start <= 4 {
            return me;
        }
        let ext = chi - clo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
        let mid = (start + end) / 2;
        order[start..end].select_nth_unstable_by(mid - start, |a, b| boxes[*a as usize].0[axis].total_cmp(&boxes[*b as usize].0[axis]));
        Bvh::node(nodes, order, boxes, start, mid);
        let right = Bvh::node(nodes, order, boxes, mid, end);
        nodes[me].first = right as u32;
        nodes[me].count = 0;
        me
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::geometry::World;
    use crate::engine::math::Ray;
    use crate::engine::scene::{Object, Shape};

    fn placements() -> Vec<Placement> {
        let mut out = Vec::new();
        for i in 0..20 {
            for j in 0..20 {
                out.push(Placement { mesh: 0, position: v3(i as f64 * 3.0, 0.5 + (i * j % 3) as f64 * 0.2, j as f64 * 3.0), rotation: v3(0.0, (i * 37 + j * 11) as f64, 0.0), scale: v3(1.0, 1.0 + (j % 2) as f64, 1.5) });
            }
        }
        out
    }

    #[test]
    fn copies_are_hit_exactly_where_separate_objects_would_be() {
        let rock = crate::engine::rock::new_object(crate::engine::rock::Rock::default(), 1.0);
        let Shape::Mesh(mesh) = rock.shape.clone() else { panic!() };
        let ps = placements();
        let (centre, size) = Instances::bounds(&ps);
        let inst = Instances::new(vec![mesh.clone()], &ps, centre, size, None);
        let mut field = Object::new("Field", Shape::Instances(Arc::new(inst)));
        field.transform.position = centre;
        field.transform.scale = size;
        let mut separate = crate::engine::presets::lake_scene();
        separate.objects.clear();
        let mut one = separate.clone();
        one.objects.push(field);
        for p in &ps {
            let mut o = Object::new("Rock", Shape::Mesh(mesh.clone()));
            o.transform.position = p.position;
            o.transform.rotation = p.rotation;
            o.transform.scale = p.scale;
            separate.objects.push(o);
        }
        let (a, b): (World, World) = (World::new(&one), World::new(&separate));
        let mut hits = 0;
        for k in 0..400 {
            let x = (k % 20) as f64 * 3.0 + 0.37 * ((k * 7) % 5) as f64 - 0.7;
            let z = (k / 20) as f64 * 3.0 + 0.29 * ((k * 3) % 7) as f64 - 0.8;
            let r = Ray::new(v3(x - 4.0, 6.0, z - 5.0), v3(0.4, -0.65, 0.5).normalized());
            let (ha, hb) = (a.nearest(&r, 1e-6, f64::INFINITY), b.nearest(&r, 1e-6, f64::INFINITY));
            assert_eq!(ha.is_some(), hb.is_some(), "ray {k}");
            if let (Some(ha), Some(hb)) = (ha, hb) {
                hits += 1;
                assert!((ha.t - hb.t).abs() < 1e-6 * ha.t.max(1.0), "ray {k}: {} vs {}", ha.t, hb.t);
                assert!(ha.normal.dot(hb.normal) > 0.999, "ray {k}: normals {:?} {:?}", ha.normal, hb.normal);
            }
        }
        assert!(hits > 100, "only {hits} rays met a rock");
    }
}
