//! Triangle meshes (imported OBJ models and built-in models such as the palm trees).
//!
//! A mesh is stored in the same canonical space as the other shapes: every axis is fitted
//! into -1..1, and the object's transform gives it its real size. Normals are kept in that
//! space too. Rays are tested against a bounding volume hierarchy built the first time the
//! mesh is hit.

use super::math::{v3, Vec3};
use std::sync::OnceLock;

/// No normal / no texture coordinate for this corner.
pub const NONE: u32 = u32::MAX;

/// One triangle: position, normal and texture-coordinate indices for its three corners,
/// and the material part it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "[u32; 10]", into = "[u32; 10]")]
pub struct Tri {
    pub v: [u32; 3],
    pub n: [u32; 3],
    pub t: [u32; 3],
    pub part: u32,
}

impl From<[u32; 10]> for Tri {
    fn from(a: [u32; 10]) -> Tri {
        Tri { v: [a[0], a[1], a[2]], n: [a[3], a[4], a[5]], t: [a[6], a[7], a[8]], part: a[9] }
    }
}

impl From<Tri> for [u32; 10] {
    fn from(t: Tri) -> [u32; 10] {
        [t.v[0], t.v[1], t.v[2], t.n[0], t.n[1], t.n[2], t.t[0], t.t[1], t.t[2], t.part]
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    min: [f32; 3],
    max: [f32; 3],
    /// Leaf: first entry in `order`. Interior: index of the right child (left is next).
    start: u32,
    /// Leaf: triangle count. Interior: 0.
    count: u32,
}

#[derive(Clone, Debug, Default)]
struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Mesh {
    /// Positions in canonical space (-1..1 on every axis).
    pub positions: Vec<[f32; 3]>,
    #[serde(default)]
    pub normals: Vec<[f32; 3]>,
    #[serde(default)]
    pub uvs: Vec<[f32; 2]>,
    /// Optional colour per position (OBJ "v x y z r g b").
    #[serde(default)]
    pub colors: Vec<[f32; 3]>,
    pub tris: Vec<Tri>,
    /// Names of the material parts (OBJ usemtl names).
    #[serde(default)]
    pub part_names: Vec<String>,
    #[serde(skip)]
    bvh: OnceLock<Bvh>,
    /// Wireframe edges, most prominent first (built on first use).
    #[serde(skip)]
    wire: OnceLock<Vec<WireEdge>>,
}

/// One edge of the wireframe: its two positions and how sharp the surface folds there
/// (degrees between the faces; 180 for an open edge).
#[derive(Clone, Copy, Debug)]
struct WireEdge {
    a: u32,
    b: u32,
    angle: f32,
}

impl std::fmt::Debug for Mesh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mesh({} vertices, {} triangles, {} parts)", self.positions.len(), self.tris.len(), self.part_names.len())
    }
}

/// What a ray hit on a mesh: triangle and barycentric weights of corners 1 and 2.
#[derive(Clone, Copy, Debug)]
pub struct TriHit {
    pub tri: u32,
    pub b1: f64,
    pub b2: f64,
}

/// Surface details at a mesh hit, all in canonical space.
pub struct MeshSurface {
    pub normal: Vec3,
    pub uv: Option<(f64, f64)>,
    /// Direction in which u grows (zero when the mesh has no texture coordinates).
    pub tangent: Vec3,
    pub color: Option<Vec3>,
    pub part: u32,
}

fn p3(a: [f32; 3]) -> Vec3 {
    v3(a[0] as f64, a[1] as f64, a[2] as f64)
}

impl Mesh {
    pub fn new(positions: Vec<[f32; 3]>, normals: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, colors: Vec<[f32; 3]>, tris: Vec<Tri>, part_names: Vec<String>) -> Mesh {
        Mesh { positions, normals, uvs, colors, tris, part_names, bvh: OnceLock::new(), wire: OnceLock::new() }
    }

    /// Fit raw positions into the canonical -1..1 box. Returns the model's size along each
    /// axis (never zero) so the object's scale can keep the model's proportions.
    pub fn normalise(&mut self) -> Vec3 {
        if self.positions.is_empty() {
            return Vec3::ONE;
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        let biggest = (0..3).map(|a| hi[a] - lo[a]).fold(0.0f32, f32::max).max(1e-9);
        let size: [f32; 3] = std::array::from_fn(|a| (hi[a] - lo[a]).max(biggest * 1e-3));
        let centre: [f32; 3] = std::array::from_fn(|a| (hi[a] + lo[a]) * 0.5);
        for p in &mut self.positions {
            for a in 0..3 {
                p[a] = (p[a] - centre[a]) / (size[a] * 0.5);
            }
        }
        // normals follow the inverse scale
        for n in &mut self.normals {
            let m = [n[0] * size[0], n[1] * size[1], n[2] * size[2]];
            let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt().max(1e-12);
            *n = [m[0] / l, m[1] / l, m[2] / l];
        }
        self.bvh = OnceLock::new();
        self.wire = OnceLock::new();
        v3(size[0] as f64, size[1] as f64, size[2] as f64)
    }

    pub fn part_count(&self) -> usize {
        self.part_names.len().max(1)
    }

    fn corners(&self, t: &Tri) -> (Vec3, Vec3, Vec3) {
        (p3(self.positions[t.v[0] as usize]), p3(self.positions[t.v[1] as usize]), p3(self.positions[t.v[2] as usize]))
    }

    fn tri_bounds(&self, t: &Tri) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for &i in &t.v {
            let p = self.positions[i as usize];
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        (lo, hi)
    }

    fn build(&self) -> Bvh {
        let n = self.tris.len();
        let mut order: Vec<u32> = (0..n as u32).collect();
        let cent: Vec<[f32; 3]> = self
            .tris
            .iter()
            .map(|t| {
                let (lo, hi) = self.tri_bounds(t);
                std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5)
            })
            .collect();
        let mut nodes = Vec::with_capacity(2 * n / 3 + 1);
        self.build_node(&mut nodes, &mut order, &cent, 0, n);
        Bvh { nodes, order }
    }

    fn build_node(&self, nodes: &mut Vec<Node>, order: &mut [u32], cent: &[[f32; 3]], start: usize, end: usize) -> usize {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut clo = [f32::INFINITY; 3];
        let mut chi = [f32::NEG_INFINITY; 3];
        for &k in &order[start..end] {
            let (a, b) = self.tri_bounds(&self.tris[k as usize]);
            for ax in 0..3 {
                lo[ax] = lo[ax].min(a[ax]);
                hi[ax] = hi[ax].max(b[ax]);
                clo[ax] = clo[ax].min(cent[k as usize][ax]);
                chi[ax] = chi[ax].max(cent[k as usize][ax]);
            }
        }
        let me = nodes.len();
        nodes.push(Node { min: lo, max: hi, start: start as u32, count: (end - start) as u32 });
        if end - start <= 4 {
            return me;
        }
        let axis = (0..3).max_by(|&a, &b| (chi[a] - clo[a]).total_cmp(&(chi[b] - clo[b]))).unwrap_or(0);
        if chi[axis] - clo[axis] <= 0.0 {
            return me;
        }
        let mid = (start + end) / 2;
        order[start..end].select_nth_unstable_by(mid - start, |&a, &b| cent[a as usize][axis].total_cmp(&cent[b as usize][axis]));
        self.build_node(nodes, order, cent, start, mid);
        let right = self.build_node(nodes, order, cent, mid, end);
        nodes[me].start = right as u32;
        nodes[me].count = 0;
        me
    }

    /// Nearest triangle hit in (tmin, tmax): ray parameter, geometric normal, triangle.
    /// The search tree for the GPU renderer: nodes as (min, max, start, count), where an inner
    /// node's start is its right child and its left child follows it, and the triangle order.
    pub fn tree(&self) -> (Vec<([f32; 3], [f32; 3], u32, u32)>, Vec<u32>) {
        let b = self.bvh.get_or_init(|| self.build());
        (b.nodes.iter().map(|n| (n.min, n.max, n.start, n.count)).collect(), b.order.clone())
    }

    pub fn intersect(&self, o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<(f64, Vec3, TriHit)> {
        if self.tris.is_empty() {
            return None;
        }
        let bvh = self.bvh.get_or_init(|| self.build());
        let inv = v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut best: Option<(f64, Vec3, TriHit)> = None;
        let mut tm = tmax;
        let mut stack = [0usize; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let idx = stack[sp];
            let node = &bvh.nodes[idx];
            if !slab(node, o, inv, tmin, tm) {
                continue;
            }
            if node.count > 0 {
                for &k in &bvh.order[node.start as usize..(node.start + node.count) as usize] {
                    let tri = &self.tris[k as usize];
                    let (a, b, c) = self.corners(tri);
                    if let Some((t, b1, b2)) = moller(o, d, a, b, c, tmin, tm) {
                        tm = t;
                        best = Some((t, (b - a).cross(c - a), TriHit { tri: k, b1, b2 }));
                    }
                }
            } else if sp + 2 <= stack.len() {
                // right child, then the left child (which directly follows its parent)
                stack[sp] = node.start as usize;
                stack[sp + 1] = idx + 1;
                sp += 2;
            }
        }
        best
    }

    /// Smooth normal, texture coordinate, tangent and colour at a hit.
    pub fn surface(&self, h: TriHit, geometric: Vec3) -> MeshSurface {
        let t = &self.tris[h.tri as usize];
        let w = [1.0 - h.b1 - h.b2, h.b1, h.b2];
        let mut normal = geometric;
        if t.n.iter().all(|&i| i != NONE && (i as usize) < self.normals.len()) {
            let mut n = Vec3::ZERO;
            for k in 0..3 {
                n += p3(self.normals[t.n[k] as usize]) * w[k];
            }
            if n.length_sq() > 1e-20 {
                // keep the smooth normal on the same side as the face
                normal = if n.dot(geometric) < 0.0 { -n } else { n };
            }
        }
        let mut uv = None;
        let mut tangent = Vec3::ZERO;
        if t.t.iter().all(|&i| i != NONE && (i as usize) < self.uvs.len()) {
            let q: [[f32; 2]; 3] = std::array::from_fn(|k| self.uvs[t.t[k] as usize]);
            let u = (0..3).map(|k| q[k][0] as f64 * w[k]).sum::<f64>();
            let v = (0..3).map(|k| q[k][1] as f64 * w[k]).sum::<f64>();
            uv = Some((u, v));
            let (a, b, c) = self.corners(t);
            let (e1, e2) = (b - a, c - a);
            let (du1, dv1) = ((q[1][0] - q[0][0]) as f64, (q[1][1] - q[0][1]) as f64);
            let (du2, dv2) = ((q[2][0] - q[0][0]) as f64, (q[2][1] - q[0][1]) as f64);
            let det = du1 * dv2 - du2 * dv1;
            if det.abs() > 1e-20 {
                tangent = (e1 * dv2 - e2 * dv1) / det;
            }
        }
        let color = if self.colors.len() == self.positions.len() && !self.colors.is_empty() {
            let mut c = Vec3::ZERO;
            for k in 0..3 {
                c += p3(self.colors[t.v[k] as usize]) * w[k];
            }
            Some(c)
        } else {
            None
        };
        MeshSurface { normal, uv, tangent, color, part: t.part }
    }

    /// Every edge with the angle the surface folds by there, sharpest first.
    fn build_wire(&self) -> Vec<WireEdge> {
        use std::collections::HashMap;
        // edge (low, high position index) -> normals of the faces that share it
        let mut faces: HashMap<(u32, u32), (Vec3, Option<Vec3>, u8)> = HashMap::with_capacity(self.tris.len() * 2);
        for t in &self.tris {
            let (p, q, r) = self.corners(t);
            let n = (q - p).cross(r - p);
            if n.length_sq() < 1e-30 {
                continue;
            }
            let n = n.normalized();
            for (i, j) in [(t.v[0], t.v[1]), (t.v[1], t.v[2]), (t.v[2], t.v[0])] {
                if i == j {
                    continue;
                }
                let key = if i < j { (i, j) } else { (j, i) };
                faces
                    .entry(key)
                    .and_modify(|e| {
                        if e.1.is_none() {
                            e.1 = Some(n);
                        }
                        e.2 = e.2.saturating_add(1);
                    })
                    .or_insert((n, None, 1));
            }
        }
        let mut out: Vec<WireEdge> = faces
            .into_iter()
            .map(|((a, b), (n1, n2, count))| {
                let angle = match n2 {
                    // an open edge, or one where more than two faces meet: always an outline
                    _ if count != 2 => 180.0,
                    Some(n2) => n1.dot(n2).abs().clamp(-1.0, 1.0).acos().to_degrees() as f32,
                    None => 180.0,
                };
                WireEdge { a, b, angle }
            })
            .collect();
        out.sort_by(|x, y| y.angle.total_cmp(&x.angle));
        out
    }

    /// Lines for the wireframe view: open edges, creases and panel lines, sharpest first, at
    /// most `max` of them. Gentle folds (under 8 degrees) are left out so smooth surfaces stay
    /// clean.
    pub fn wire_edges(&self, max: usize) -> Vec<(Vec3, Vec3)> {
        let edges = self.wire.get_or_init(|| self.build_wire());
        edges
            .iter()
            .take(max)
            .take_while(|e| e.angle >= 8.0)
            .map(|e| (p3(self.positions[e.a as usize]), p3(self.positions[e.b as usize])))
            .collect()
    }
}

fn slab(n: &Node, o: Vec3, inv: Vec3, tmin: f64, tmax: f64) -> bool {
    let mut t0 = tmin;
    let mut t1 = tmax;
    for a in 0..3 {
        let mut ta = (n.min[a] as f64 - o[a]) * inv[a];
        let mut tb = (n.max[a] as f64 - o[a]) * inv[a];
        if ta.is_nan() || tb.is_nan() {
            continue;
        }
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb * (1.0 + 1e-9) + 1e-12);
        if t1 < t0 {
            return false;
        }
    }
    true
}

/// Ray / triangle test (Moller-Trumbore), both sides.
fn moller(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3, tmin: f64, tmax: f64) -> Option<(f64, f64, f64)> {
    let e1 = b - a;
    let e2 = c - a;
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-14 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    if t > tmin && t < tmax {
        Some((t, u, v))
    } else {
        None
    }
}
