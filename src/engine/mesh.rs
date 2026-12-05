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
    /// For each entry of `order`, the standing of its triangle among them all: of triangles
    /// hit at exactly the same distance the one with the lowest wins.
    rank: Vec<u32>,
    /// The leaf boxes of the tree as it was first built (see `first_tree`).
    first_leaves: Vec<Node>,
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
    /// The copy, for a hit on instances (0 otherwise).
    pub inst: u32,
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
        let bounds: Vec<([f32; 3], [f32; 3])> = self.tris.iter().map(|t| self.tri_bounds(t)).collect();
        let cent: Vec<[f32; 3]> = bounds.iter().map(|(lo, hi)| std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5)).collect();
        let (standing, first_leaves) = first_tree(&cent, &bounds);
        let mut order: Vec<u32> = (0..n as u32).collect();
        let mut nodes = Vec::with_capacity(2 * n / 3 + 1);
        build_node(&mut nodes, &mut order, &bounds, &cent, 0, n, 0);
        let rank = order.iter().map(|&k| standing[k as usize]).collect();
        Bvh { nodes, order, rank, first_leaves }
    }

    /// Nearest triangle hit in (tmin, tmax): ray parameter, geometric normal, triangle.
    /// Of triangles hit at exactly the same distance the one with the lowest rank wins,
    /// whichever way the tree is built or walked.
    pub fn intersect(&self, o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<(f64, Vec3, TriHit)> {
        if self.tris.is_empty() {
            return None;
        }
        let bvh = self.bvh.get_or_init(|| self.build());
        let inv = v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut best: Option<(f64, Vec3, TriHit)> = None;
        let mut best_rank = u32::MAX;
        let mut tm = tmax;
        let enter = slab_enter(&bvh.nodes[0], o, inv, tmin, beyond(tm))?;
        // boxes still to look into, each with the distance at which the ray enters it
        let mut stack = [(0u32, 0.0f64); 64];
        stack[0] = (0, enter);
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let (idx, enter) = stack[sp];
            // a hit nearer than this box was found since it went on the stack
            if beyond(tm) < enter {
                continue;
            }
            let node = &bvh.nodes[idx as usize];
            if node.count > 0 {
                let (s, e) = (node.start as usize, (node.start + node.count) as usize);
                for (&k, &rank) in bvh.order[s..e].iter().zip(&bvh.rank[s..e]) {
                    let (a, b, c) = self.corners(&self.tris[k as usize]);
                    // up to and including the best distance, so an equal one can take over
                    let limit = if best.is_none() { tm } else { just_above(tm) };
                    if let Some((t, b1, b2)) = moller(o, d, a, b, c, tmin, limit) {
                        if (t < tm || best.is_none() || rank < best_rank) && bvh.first_leaf_met(rank, o, inv, tmin, tmax) {
                            tm = t;
                            best_rank = rank;
                            best = Some((t, (b - a).cross(c - a), TriHit { inst: 0, tri: k, b1, b2 }));
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                // the left child directly follows its parent; the nearer one is looked into first
                let (left, right) = (idx + 1, node.start);
                let l = slab_enter(&bvh.nodes[left as usize], o, inv, tmin, beyond(tm));
                let r = slab_enter(&bvh.nodes[right as usize], o, inv, tmin, beyond(tm));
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

    /// `intersect` by trying every triangle: what the tree must agree with.
    #[cfg(test)]
    fn intersect_all(&self, o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<(f64, Vec3, TriHit)> {
        let bvh = self.bvh.get_or_init(|| self.build());
        let mut best: Option<(f64, Vec3, TriHit)> = None;
        let mut best_rank = u32::MAX;
        for (&k, &rank) in bvh.order.iter().zip(&bvh.rank) {
            let (a, b, c) = self.corners(&self.tris[k as usize]);
            if let Some((t, b1, b2)) = moller(o, d, a, b, c, tmin, tmax).filter(|_| bvh.first_leaf_met(rank, o, d_inv(d), tmin, tmax)) {
                if best.as_ref().is_none_or(|h| t < h.0 || (t == h.0 && rank < best_rank)) {
                    best_rank = rank;
                    best = Some((t, (b - a).cross(c - a), TriHit { inst: 0, tri: k, b1, b2 }));
                }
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

/// The tree as it was first built, by halving at the median: where each triangle stood in
/// it, and the boxes of its leaves (`start` is the standing of a leaf's first triangle;
/// they come in that order). Pictures made with that tree are kept as they were by these:
/// triangles hit at exactly the same distance are told apart by their standing, and a hit
/// counts only if the ray meets the box its triangle's leaf had (see `Bvh::first_leaves`).
fn first_tree(cent: &[[f32; 3]], bounds: &[([f32; 3], [f32; 3])]) -> (Vec<u32>, Vec<Node>) {
    fn halve(order: &mut [u32], at: usize, cent: &[[f32; 3]], bounds: &[([f32; 3], [f32; 3])], leaves: &mut Vec<Node>) {
        let mut clo = [f32::INFINITY; 3];
        let mut chi = [f32::NEG_INFINITY; 3];
        for &k in order.iter() {
            for ax in 0..3 {
                clo[ax] = clo[ax].min(cent[k as usize][ax]);
                chi[ax] = chi[ax].max(cent[k as usize][ax]);
            }
        }
        let axis = (0..3).max_by(|&a, &b| (chi[a] - clo[a]).total_cmp(&(chi[b] - clo[b]))).unwrap_or(0);
        if order.len() <= 4 || chi[axis] - clo[axis] <= 0.0 {
            let mut leaf = Node { min: [f32::INFINITY; 3], max: [f32::NEG_INFINITY; 3], start: at as u32, count: order.len() as u32 };
            for &k in order.iter() {
                for ax in 0..3 {
                    leaf.min[ax] = leaf.min[ax].min(bounds[k as usize].0[ax]);
                    leaf.max[ax] = leaf.max[ax].max(bounds[k as usize].1[ax]);
                }
            }
            leaves.push(leaf);
            return;
        }
        let mid = order.len() / 2;
        order.select_nth_unstable_by(mid, |&a, &b| cent[a as usize][axis].total_cmp(&cent[b as usize][axis]));
        let (left, right) = order.split_at_mut(mid);
        halve(left, at, cent, bounds, leaves);
        halve(right, at + mid, cent, bounds, leaves);
    }
    let mut order: Vec<u32> = (0..cent.len() as u32).collect();
    let mut leaves = Vec::new();
    halve(&mut order, 0, cent, bounds, &mut leaves);
    let mut standing = vec![0u32; cent.len()];
    for (at, &k) in order.iter().enumerate() {
        standing[k as usize] = at as u32;
    }
    (standing, leaves)
}

impl Bvh {
    /// Whether a hit on the triangle standing at `rank` counts: the ray has to meet, within
    /// (tmin, tmax), the box of the leaf the triangle had in the first tree. That box could
    /// turn a ray away that the triangle itself would let hit (by a rounding error, where the
    /// triangle lies in a face of the box and something else is met at the same distance: the
    /// flat underside of a model standing on a floor), and pictures were made that way.
    fn first_leaf_met(&self, rank: u32, o: Vec3, inv: Vec3, tmin: f64, tmax: f64) -> bool {
        let leaf = self.first_leaves.partition_point(|l| l.start <= rank).saturating_sub(1);
        self.first_leaves.get(leaf).is_none_or(|l| slab_enter(l, o, inv, tmin, tmax).is_some())
    }
}

/// Half the surface of a box (what the chance of a ray meeting it goes by).
fn half_area(lo: &[f32; 3], hi: &[f32; 3]) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|a| (hi[a] - lo[a]).max(0.0) as f64);
    d[0] * d[1] + d[1] * d[2] + d[2] * d[0]
}

/// How many slices each axis is cut into when looking for the best place to split.
const SLICES: usize = 16;
/// A leaf holds at most this many triangles (unless they can't be told apart by place).
const LEAF: usize = 4;
/// What looking into a box costs, in triangle tests.
const BOX_COST: f64 = 0.6;

/// Build the tree over `order[start..end]`: each box is split where the two halves are, by
/// their surfaces and counts, cheapest for a ray to search (the surface area heuristic).
fn build_node(nodes: &mut Vec<Node>, order: &mut [u32], bounds: &[([f32; 3], [f32; 3])], cent: &[[f32; 3]], start: usize, end: usize, depth: u32) -> usize {
    let grow = |lo: &mut [f32; 3], hi: &mut [f32; 3], b: &([f32; 3], [f32; 3])| {
        for ax in 0..3 {
            lo[ax] = lo[ax].min(b.0[ax]);
            hi[ax] = hi[ax].max(b.1[ax]);
        }
    };
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let mut clo = [f32::INFINITY; 3];
    let mut chi = [f32::NEG_INFINITY; 3];
    for &k in &order[start..end] {
        grow(&mut lo, &mut hi, &bounds[k as usize]);
        for ax in 0..3 {
            clo[ax] = clo[ax].min(cent[k as usize][ax]);
            chi[ax] = chi[ax].max(cent[k as usize][ax]);
        }
    }
    let me = nodes.len();
    let n = end - start;
    nodes.push(Node { min: lo, max: hi, start: start as u32, count: n as u32 });
    let widest = (0..3).max_by(|&a, &b| (chi[a] - clo[a]).total_cmp(&(chi[b] - clo[b]))).unwrap_or(0);
    if n <= 1 || chi[widest] - clo[widest] <= 0.0 {
        return me;
    }
    // the best of SLICES - 1 cuts on each axis
    let slice = |ax: usize, k: u32| (((cent[k as usize][ax] - clo[ax]) / (chi[ax] - clo[ax]) * SLICES as f32) as usize).min(SLICES - 1);
    let mut best: Option<(f64, usize, usize)> = None;
    // very deep trees (long thin slivers) fall back to halving, which always ends
    for ax in (0..3).filter(|_| depth < 24) {
        if chi[ax] - clo[ax] <= 0.0 {
            continue;
        }
        let mut count = [0usize; SLICES];
        let mut blo = [[f32::INFINITY; 3]; SLICES];
        let mut bhi = [[f32::NEG_INFINITY; 3]; SLICES];
        for &k in &order[start..end] {
            let s = slice(ax, k);
            count[s] += 1;
            grow(&mut blo[s], &mut bhi[s], &bounds[k as usize]);
        }
        // the cost of everything right of each cut, then sweep the cuts from the left
        let mut right = [0.0f64; SLICES];
        let (mut rlo, mut rhi, mut rn) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0usize);
        for s in (1..SLICES).rev() {
            if count[s] > 0 {
                grow(&mut rlo, &mut rhi, &(blo[s], bhi[s]));
                rn += count[s];
            }
            right[s] = if rn > 0 { half_area(&rlo, &rhi) * rn as f64 } else { f64::INFINITY };
        }
        let (mut llo, mut lhi, mut ln) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0usize);
        for s in 0..SLICES - 1 {
            if count[s] > 0 {
                grow(&mut llo, &mut lhi, &(blo[s], bhi[s]));
                ln += count[s];
            }
            if ln == 0 || ln == n {
                continue;
            }
            let cost = half_area(&llo, &lhi) * ln as f64 + right[s + 1];
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, ax, s));
            }
        }
    }
    let whole = half_area(&lo, &hi);
    let mid = match best {
        // few triangles that are cheaper to try one by one than to split
        Some((cost, _, _)) if n <= LEAF && BOX_COST * 2.0 * whole + cost >= n as f64 * whole => return me,
        Some((_, ax, s)) => {
            // those left of the cut first, keeping to the order they were in
            let part = &mut order[start..end];
            let mut left = 0;
            for i in 0..part.len() {
                if slice(ax, part[i]) <= s {
                    part.swap(left, i);
                    left += 1;
                }
            }
            start + left
        }
        None if n <= LEAF => return me,
        None => {
            let mid = (start + end) / 2;
            order[start..end].select_nth_unstable_by(mid - start, |&a, &b| cent[a as usize][widest].total_cmp(&cent[b as usize][widest]));
            mid
        }
    };
    build_node(nodes, order, bounds, cent, start, mid, depth + 1);
    let right = build_node(nodes, order, bounds, cent, mid, end, depth + 1);
    nodes[me].start = right as u32;
    nodes[me].count = 0;
    me
}

/// The distance at which a ray enters a box of the tree (at least `tmin`), or None when it
/// misses the box between `tmin` and `tmax`.
fn slab_enter(n: &Node, o: Vec3, inv: Vec3, tmin: f64, tmax: f64) -> Option<f64> {
    let mut t0 = tmin;
    let mut t1 = tmax;
    for (lo, hi, oa, ia) in [(n.min[0], n.max[0], o.x, inv.x), (n.min[1], n.max[1], o.y, inv.y), (n.min[2], n.max[2], o.z, inv.z)] {
        let ta = (lo as f64 - oa) * ia;
        let tb = (hi as f64 - oa) * ia;
        if ta.is_nan() || tb.is_nan() {
            continue;
        }
        let (ta, tb) = if ta > tb { (tb, ta) } else { (ta, tb) };
        t0 = t0.max(ta);
        t1 = t1.min(tb * (1.0 + 1e-9) + 1e-12);
        if t1 < t0 {
            return None;
        }
    }
    Some(t0)
}

#[cfg(test)]
fn d_inv(d: Vec3) -> Vec3 {
    v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z)
}

/// A little beyond the distance `t`: a triangle lying in a face of its box can be hit a
/// rounding error nearer than the box is entered, and the box must not be passed over for
/// that once a hit at that distance has been found.
fn beyond(t: f64) -> f64 {
    t * (1.0 + 1e-9) + 1e-12
}

/// The next distance above `t`: a limit that still lets a hit at exactly `t` through.
fn just_above(t: f64) -> f64 {
    if t > 0.0 {
        f64::from_bits(t.to_bits() + 1)
    } else {
        t + 1e-12
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::math::Rng;

    /// A grid of `n` x `n` squares, two triangles each, at heights from `height`.
    fn grid(n: u32, height: impl Fn(f32, f32) -> f32) -> Mesh {
        let mut positions = Vec::new();
        for z in 0..=n {
            for x in 0..=n {
                let (fx, fz) = (x as f32 / n as f32 * 2.0 - 1.0, z as f32 / n as f32 * 2.0 - 1.0);
                positions.push([fx, height(fx, fz), fz]);
            }
        }
        let mut tris = Vec::new();
        let at = |x: u32, z: u32| z * (n + 1) + x;
        for z in 0..n {
            for x in 0..n {
                let (a, b, c, d) = (at(x, z), at(x + 1, z), at(x + 1, z + 1), at(x, z + 1));
                tris.push(Tri { v: [a, b, c], n: [NONE; 3], t: [NONE; 3], part: 0 });
                tris.push(Tri { v: [a, c, d], n: [NONE; 3], t: [NONE; 3], part: 0 });
            }
        }
        Mesh::new(positions, Vec::new(), Vec::new(), Vec::new(), tris, Vec::new())
    }

    /// The same hit: distance, triangle and place in it, to the last bit.
    fn same(a: &Option<(f64, Vec3, TriHit)>, b: &Option<(f64, Vec3, TriHit)>) -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => a.0.to_bits() == b.0.to_bits() && a.2.tri == b.2.tri && a.2.b1.to_bits() == b.2.b1.to_bits() && a.2.b2.to_bits() == b.2.b2.to_bits(),
            _ => false,
        }
    }

    #[test]
    fn the_tree_finds_what_trying_every_triangle_finds() {
        // flat (every triangle in one plane, so rays through shared edges and corners tie),
        // bumpy, and one with every triangle twice (so every hit ties exactly)
        let flat = grid(24, |_, _| 0.0);
        let bumpy = grid(40, |x, z| 0.3 * (x * 7.0).sin() * (z * 5.0).cos());
        let mut twice = grid(16, |x, z| 0.2 * (x * 3.0).cos() + 0.1 * z);
        let copy = twice.tris.clone();
        twice.tris.extend(copy);
        let mut rng = Rng::new(77);
        let mut r = || rng.next_f64() * 2.0 - 1.0;
        let (mut hits, mut rays) = (0, 0);
        for m in [&flat, &bumpy, &twice] {
            for k in 0..60_000 {
                let o = v3(r() * 2.0, 0.4 + r().abs() * 2.0, r() * 2.0);
                // every third ray aims exactly at a corner of the grid, every fourth at the
                // middle of an edge: where two or more triangles are hit at one distance
                let aim = match k % 12 {
                    0 | 3 | 6 | 9 => p3(m.positions[(rng_index(k) % m.positions.len() as u64) as usize]),
                    4 | 8 => {
                        let t = &m.tris[(rng_index(k) % m.tris.len() as u64) as usize];
                        (p3(m.positions[t.v[0] as usize]) + p3(m.positions[t.v[1] as usize])) * 0.5
                    }
                    _ => v3(r(), r() * 0.3, r()),
                };
                let d = (aim - o).normalized();
                let (tmin, tmax) = if k % 5 == 0 { (1e-9, 2.5) } else { (1e-9, f64::INFINITY) };
                let fast = m.intersect(o, d, tmin, tmax);
                let plain = m.intersect_all(o, d, tmin, tmax);
                assert!(same(&fast, &plain), "ray {k}: {fast:?} but plainly {plain:?}");
                rays += 1;
                hits += plain.is_some() as u32;
            }
        }
        assert!(hits > rays / 3, "{hits} of {rays} rays hit");
    }

    fn rng_index(k: u64) -> u64 {
        k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20
    }
}
