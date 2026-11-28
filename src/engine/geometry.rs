//! Ray / object intersection. Every shape is hit in its canonical local space and the
//! result moved back to world space (point by the world matrix, normal by its inverse
//! transpose). See MECHANICS.md "Shapes".

use super::math::{v3, Mat3, Ray, Vec3};
use super::scene::{Boolean, Object, Scene, Shape};
use super::mesh::TriHit;
use super::terrain;

/// Parallel-ray cut-off for flat faces.
const PARALLEL_EPS: f64 = 1e-6;
/// Plane parallel test.
const PLANE_EPS: f64 = 1e-4;

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f64,
    pub point: Vec3,
    /// World geometric normal (unit, outward from the solid).
    pub normal: Vec3,
    /// Canonical local hit point.
    pub local: Vec3,
    pub object: usize,
    /// 0..1 height inside the object's box (terrain: local height).
    pub altitude: f64,
    /// Canonical local normal (for picture projections).
    pub local_normal: Vec3,
    /// A model's own texture coordinates.
    pub uv: Option<(f64, f64)>,
    /// World direction in which a model's u coordinate grows (zero if unknown).
    pub tangent: Vec3,
    /// Material part of a model.
    pub part: usize,
    /// A model's vertex colour.
    pub vertex_color: Option<Vec3>,
}

/// A hit in canonical local space.
#[derive(Clone, Copy, Debug)]
pub struct LocalHit {
    pub t: f64,
    pub normal: Vec3,
    /// Triangle of a model.
    pub tri: Option<TriHit>,
}

/// Size of the canonical shape's box along each axis; used so that an object's
/// scale is its world size (sphere radius 1 -> extent 2, cube [-0.5,0.5] -> 1).
pub fn canonical_extent(shape: &Shape) -> Vec3 {
    match shape {
        Shape::Cube => Vec3::ONE,
        Shape::Terrain(_) => Vec3::ONE,
        _ => Vec3::splat(2.0),
    }
}

// ---------- canonical primitives ----------

/// Unit sphere, geometric solution.
fn sphere(o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<LocalHit> {
    let (t0, t1) = sphere_interval(o, d)?;
    let t = if t0 > tmin && t0 < tmax {
        t0
    } else if t1 > tmin && t1 < tmax {
        t1
    } else {
        return None;
    };
    Some(LocalHit { t, normal: o + d * t, tri: None })
}

fn sphere_interval(o: Vec3, d: Vec3) -> Option<(f64, f64)> {
    let dl = d.length();
    if dl < 1e-300 {
        return None;
    }
    let dn = d / dl;
    let l = -o;
    let b = l.dot(dn);
    let disc = 1.0 - (l.length_sq() - b * b);
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    Some(((b - s) / dl, (b + s) / dl))
}

/// A convex solid as the intersection of half-spaces n.p <= d.
fn convex_interval(planes: &[(Vec3, f64)], o: Vec3, d: Vec3) -> Option<(f64, Vec3, f64, Vec3)> {
    let mut t0 = f64::NEG_INFINITY;
    let mut t1 = f64::INFINITY;
    let mut n0 = Vec3::Y;
    let mut n1 = Vec3::Y;
    for &(n, dist) in planes {
        let nd = n.dot(d);
        let no = n.dot(o) - dist;
        if nd.abs() < PARALLEL_EPS {
            if no > 0.0 {
                return None;
            }
            continue;
        }
        let t = -no / nd;
        if nd < 0.0 {
            if t > t0 {
                t0 = t;
                n0 = n;
            }
        } else if t < t1 {
            t1 = t;
            n1 = n;
        }
        if t0 > t1 {
            return None;
        }
    }
    Some((t0, n0, t1, n1))
}

const CUBE_PLANES: [(Vec3, f64); 6] = [
    (v3(1.0, 0.0, 0.0), 0.5),
    (v3(-1.0, 0.0, 0.0), 0.5),
    (v3(0.0, 1.0, 0.0), 0.5),
    (v3(0.0, -1.0, 0.0), 0.5),
    (v3(0.0, 0.0, 1.0), 0.5),
    (v3(0.0, 0.0, -1.0), 0.5),
];

/// Square pyramid: base [-1,1]^2 at y = -1, apex (0,1,0): 2|x| + y <= 1, 2|z| + y <= 1, y >= -1.
fn pyramid_planes() -> [(Vec3, f64); 5] {
    let k = 1.0 / 5f64.sqrt();
    [
        (v3(2.0 * k, k, 0.0), k),
        (v3(-2.0 * k, k, 0.0), k),
        (v3(0.0, k, 2.0 * k), k),
        (v3(0.0, k, -2.0 * k), k),
        (v3(0.0, -1.0, 0.0), 1.0),
    ]
}

/// Quadratic roots: |a| < 1e-10 or disc <= 0 gives none; roots sorted.
fn solve_quadratic(a: f64, b: f64, c: f64) -> Option<(f64, f64)> {
    if a.abs() < 1e-10 {
        return None;
    }
    let disc = b * b - 4.0 * a * c;
    if disc <= 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let q = if b < 0.0 { -0.5 * (b - s) } else { -0.5 * (b + s) };
    let (r0, r1) = (q / a, c / q);
    Some(if r0 < r1 { (r0, r1) } else { (r1, r0) })
}

/// Cylinder radius 1 around Y, y in [-1, 1] with caps. Returns the solid interval.
fn cylinder_interval(o: Vec3, d: Vec3) -> Option<(f64, Vec3, f64, Vec3)> {
    let mut t0 = f64::NEG_INFINITY;
    let mut t1 = f64::INFINITY;
    let mut n0 = Vec3::Y;
    let mut n1 = Vec3::Y;
    // slab in y
    if d.y.abs() < 1e-5 {
        if o.y.abs() > 1.0 {
            return None;
        }
    } else {
        let ta = (-1.0 - o.y) / d.y;
        let tb = (1.0 - o.y) / d.y;
        let (ta, na, tb, nb) = if ta < tb { (ta, -Vec3::Y, tb, Vec3::Y) } else { (tb, Vec3::Y, ta, -Vec3::Y) };
        t0 = ta;
        n0 = na;
        t1 = tb;
        n1 = nb;
    }
    // infinite cylinder
    let a = d.x * d.x + d.z * d.z;
    let b = 2.0 * (o.x * d.x + o.z * d.z);
    let c = o.x * o.x + o.z * o.z - 1.0;
    if a.abs() < 1e-10 {
        if c > 0.0 {
            return None;
        }
    } else {
        let (ra, rb) = solve_quadratic(a, b, c)?;
        if ra > t0 {
            t0 = ra;
            let p = o + d * ra;
            n0 = v3(p.x, 0.0, p.z);
        }
        if rb < t1 {
            t1 = rb;
            let p = o + d * rb;
            n1 = v3(p.x, 0.0, p.z);
        }
    }
    if t0 > t1 {
        None
    } else {
        Some((t0, n0, t1, n1))
    }
}

/// Cone: base radius 1 at y = -1, apex at y = 1 (x^2 + z^2 = ((1 - y)/2)^2), base cap.
fn cone_interval(o: Vec3, d: Vec3) -> Option<(f64, Vec3, f64, Vec3)> {
    let mut t0 = f64::NEG_INFINITY;
    let mut t1 = f64::INFINITY;
    let mut n0 = Vec3::Y;
    let mut n1 = Vec3::Y;
    if d.y.abs() < 1e-5 {
        if o.y.abs() > 1.0 {
            return None;
        }
    } else {
        let ta = (-1.0 - o.y) / d.y;
        let tb = (1.0 - o.y) / d.y;
        let (ta, na, tb, nb) = if ta < tb { (ta, -Vec3::Y, tb, Vec3::Y) } else { (tb, Vec3::Y, ta, -Vec3::Y) };
        t0 = ta;
        n0 = na;
        t1 = tb;
        n1 = nb;
    }
    // x^2 + z^2 - (1 - y)^2 / 4 = 0, keeping the lower nappe (y <= 1)
    let ky = 0.25;
    let a = d.x * d.x + d.z * d.z - ky * d.y * d.y;
    let b = 2.0 * (o.x * d.x + o.z * d.z) + 2.0 * ky * (1.0 - o.y) * d.y;
    let c = o.x * o.x + o.z * o.z - ky * (1.0 - o.y) * (1.0 - o.y);
    let normal_at = |t: f64| {
        let p = o + d * t;
        v3(p.x, 0.25 * (1.0 - p.y), p.z)
    };
    let inside = |t: f64| (o.y + d.y * t) <= 1.0;
    if a.abs() < 1e-10 {
        if b.abs() < 1e-12 {
            if c > 0.0 {
                return None;
            }
        } else {
            let t = -c / b;
            if b > 0.0 {
                // entering is before t? c decreasing means inside after
                if t < t1 {
                    t1 = t;
                    n1 = normal_at(t);
                }
            } else if t > t0 {
                t0 = t;
                n0 = normal_at(t);
            }
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc <= 0.0 {
            if c > 0.0 {
                return None;
            }
        } else {
            let s = disc.sqrt();
            let (ra, rb) = {
                let r0 = (-b - s) / (2.0 * a);
                let r1 = (-b + s) / (2.0 * a);
                if r0 < r1 {
                    (r0, r1)
                } else {
                    (r1, r0)
                }
            };
            if a > 0.0 {
                // inside between the roots
                if ra > t0 {
                    t0 = ra;
                    n0 = normal_at(ra);
                }
                if rb < t1 {
                    t1 = rb;
                    n1 = normal_at(rb);
                }
            } else {
                // inside outside the roots: keep the part on the real (lower) nappe
                let ia = inside(ra - 1e-9);
                if ia && ra > t0 && ra < t1 {
                    // the ray leaves at ra
                    t1 = ra;
                    n1 = normal_at(ra);
                } else if rb > t0 && rb < t1 {
                    t0 = rb;
                    n0 = normal_at(rb);
                }
            }
        }
    }
    if t0 > t1 {
        None
    } else {
        Some((t0, n0, t1, n1))
    }
}

/// Torus in the XZ plane with outer radius 1: major R = 1 - r, tube radius r.
/// Hit by sphere tracing the exact distance function inside its bounding box
///.
fn torus(o: Vec3, d: Vec3, minor: f64, tmin: f64, tmax: f64) -> Option<LocalHit> {
    let r = minor.clamp(0.01, 0.5);
    let big_r = 1.0 - r;
    let box_planes = [
        (v3(1.0, 0.0, 0.0), 1.0),
        (v3(-1.0, 0.0, 0.0), 1.0),
        (v3(0.0, 1.0, 0.0), r),
        (v3(0.0, -1.0, 0.0), r),
        (v3(0.0, 0.0, 1.0), 1.0),
        (v3(0.0, 0.0, -1.0), 1.0),
    ];
    let (b0, _, b1, _) = convex_interval(&box_planes, o, d)?;
    let dl = d.length();
    let dn = d / dl;
    let mut s = b0.max(tmin) * dl;
    let s_end = b1.min(tmax) * dl;
    if s > s_end {
        return None;
    }
    let sdf = |p: Vec3| {
        let q = (p.x * p.x + p.z * p.z).sqrt() - big_r;
        (q * q + p.y * p.y).sqrt() - r
    };
    // start just inside the box; if we begin inside the tube, step until outside first
    let mut inside = sdf(o + dn * s) < 0.0;
    for _ in 0..256 {
        let p = o + dn * s;
        let dist = sdf(p);
        let dd = if inside { -dist } else { dist };
        if dd < 1e-6 * (1.0 + s) {
            if inside {
                // exiting surface
                let t = s / dl;
                if t > tmin && t < tmax {
                    return Some(LocalHit { t, normal: torus_normal(p, big_r), tri: None });
                }
                inside = false;
                s += 1e-4;
                continue;
            }
            let t = s / dl;
            if t > tmin && t < tmax {
                return Some(LocalHit { t, normal: torus_normal(p, big_r), tri: None });
            }
            inside = true;
            s += 1e-4;
            continue;
        }
        s += dd.max(1e-6);
        if s > s_end {
            return None;
        }
    }
    None
}

fn torus_normal(p: Vec3, big_r: f64) -> Vec3 {
    let rho = (p.x * p.x + p.z * p.z).sqrt().max(1e-12);
    let k = (rho - big_r) / rho;
    v3(p.x * k, p.y, p.z * k)
}

fn flat(o: Vec3, d: Vec3, tmin: f64, tmax: f64, inside: impl Fn(f64, f64) -> bool) -> Option<LocalHit> {
    if d.y.abs() < PLANE_EPS * d.length().max(1e-300) {
        return None;
    }
    let t = -o.y / d.y;
    if t <= tmin || t >= tmax {
        return None;
    }
    let p = o + d * t;
    if !inside(p.x, p.z) {
        return None;
    }
    Some(LocalHit { t, normal: Vec3::Y, tri: None })
}

fn first_of(iv: Option<(f64, Vec3, f64, Vec3)>, tmin: f64, tmax: f64) -> Option<LocalHit> {
    let (t0, n0, t1, n1) = iv?;
    if t0 > tmin && t0 < tmax {
        Some(LocalHit { t: t0, normal: n0, tri: None })
    } else if t1 > tmin && t1 < tmax {
        Some(LocalHit { t: t1, normal: n1, tri: None })
    } else {
        None
    }
}

/// Entry/exit interval of a closed convex shape (used for booleans). None for open or non-convex shapes.
pub fn solid_interval(shape: &Shape, o: Vec3, d: Vec3) -> Option<(f64, Vec3, f64, Vec3)> {
    match shape {
        Shape::Sphere => {
            let (a, b) = sphere_interval(o, d)?;
            Some((a, o + d * a, b, o + d * b))
        }
        Shape::Cube => convex_interval(&CUBE_PLANES, o, d),
        Shape::Pyramid => convex_interval(&pyramid_planes(), o, d),
        Shape::Cylinder => cylinder_interval(o, d),
        Shape::Cone => cone_interval(o, d),
        _ => None,
    }
}

pub fn local_hit(shape: &Shape, o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<LocalHit> {
    match shape {
        Shape::Sphere => sphere(o, d, tmin, tmax),
        Shape::Cube => first_of(convex_interval(&CUBE_PLANES, o, d), tmin, tmax),
        Shape::Pyramid => first_of(convex_interval(&pyramid_planes(), o, d), tmin, tmax),
        Shape::Cylinder => first_of(cylinder_interval(o, d), tmin, tmax),
        Shape::Cone => first_of(cone_interval(o, d), tmin, tmax),
        Shape::Torus { minor } => torus(o, d, *minor, tmin, tmax),
        Shape::Disc => flat(o, d, tmin, tmax, |x, z| x * x + z * z <= 1.0),
        Shape::Square => flat(o, d, tmin, tmax, |x, z| x.abs() <= 1.0 && z.abs() <= 1.0),
        Shape::Plane => flat(o, d, tmin, tmax, |_, _| true),
        Shape::Terrain(hf) => terrain::intersect(hf, o, d, tmin, tmax),
        Shape::Mesh(m) => m.intersect(o, d, tmin, tmax).map(|(t, normal, tri)| LocalHit { t, normal, tri: Some(tri) }),
    }
}

// ---------- prepared world ----------

#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn hit(&self, r: &Ray, tmin: f64, tmax: f64) -> bool {
        let mut t0 = tmin;
        let mut t1 = tmax;
        for a in 0..3 {
            let inv = 1.0 / r.dir[a];
            let mut ta = (self.min[a] - r.origin[a]) * inv;
            let mut tb = (self.max[a] - r.origin[a]) * inv;
            if inv < 0.0 {
                std::mem::swap(&mut ta, &mut tb);
            }
            if ta.is_nan() || tb.is_nan() {
                continue;
            }
            t0 = t0.max(ta);
            t1 = t1.min(tb);
            if t1 < t0 {
                return false;
            }
        }
        true
    }
}

pub struct Prepared {
    pub index: usize,
    /// local -> world linear part (includes the canonical-extent normalisation)
    pub m: Mat3,
    pub inv: Mat3,
    /// inverse transpose, for normals
    pub nm: Mat3,
    pub pos: Vec3,
    pub aabb: Option<Aabb>,
    pub boolean: Boolean,
    pub group: u32,
    /// The waves of a water plane, ready to evaluate.
    pub waves: Option<super::waves::WaveField>,
    /// The particles of an emitter, ready to trace.
    pub particles: Option<std::sync::Arc<super::particles::ParticleField>>,
}

pub struct World<'a> {
    pub scene: &'a Scene,
    pub objs: Vec<Prepared>,
    /// The angle one pixel of the picture spans (radians): how finely wavy water is traced.
    pub pixel: f64,
    /// For each object: negatives of its boolean group (indices into objs).
    negatives: Vec<Vec<usize>>,
}

impl<'a> World<'a> {
    pub fn new(scene: &'a Scene) -> World<'a> {
        let mut objs = Vec::new();
        for (i, o) in scene.objects.iter().enumerate() {
            if o.hidden {
                continue;
            }
            // light objects are not drawn as surfaces
            if o.light.is_some() {
                continue;
            }
            let ext = canonical_extent(&o.shape);
            let norm = Mat3::scale(v3(1.0 / ext.x, 1.0 / ext.y, 1.0 / ext.z));
            let m = o.transform.matrix() * norm;
            let inv = m.inverse();
            let nm = inv.transpose();
            let aabb = world_aabb(o, &m);
            objs.push(Prepared {
                index: i,
                m,
                inv,
                nm,
                pos: o.transform.position,
                aabb,
                boolean: o.boolean,
                group: o.group,
                waves: o.waves.as_ref().filter(|_| matches!(o.shape, Shape::Plane)).map(|w| w.field()),
                particles: o.particles.as_ref().map(|ps| super::particles::field(ps, o, &m, o.transform.position)),
            });
        }
        let negatives = objs
            .iter()
            .map(|p| {
                if p.boolean == Boolean::Neutral || p.boolean == Boolean::Negative || p.group == 0 {
                    return Vec::new();
                }
                objs.iter()
                    .enumerate()
                    .filter(|(_, q)| q.group == p.group && q.boolean == Boolean::Negative)
                    .map(|(k, _)| k)
                    .collect()
            })
            .collect();
        World { scene, objs, negatives, pixel: 0.001 }
    }

    pub fn object(&self, hit: &Hit) -> &Object {
        &self.scene.objects[hit.object]
    }

    /// The material at a hit (a model's part material when it has several).
    pub fn material(&self, hit: &Hit) -> &super::scene::Material {
        self.scene.objects[hit.object].part_material(hit.part)
    }

    /// Prepared placement of a scene object (None when it is hidden or a light).
    pub fn prepared(&self, object: usize) -> Option<&Prepared> {
        self.objs.iter().find(|p| p.index == object)
    }

    fn to_local(&self, p: &Prepared, r: &Ray) -> (Vec3, Vec3) {
        (p.inv.mul_vec(r.origin - p.pos), p.inv.mul_vec(r.dir))
    }

    fn finish(&self, p: &Prepared, r: &Ray, lo: Vec3, ld: Vec3, lh: LocalHit) -> Hit {
        let local = lo + ld * lh.t;
        let shape = &self.scene.objects[p.index].shape;
        let mut local_normal = lh.normal;
        let (mut uv, mut tangent, mut part, mut vertex_color) = (None, Vec3::ZERO, 0, None);
        if let (Shape::Mesh(m), Some(tri)) = (shape, lh.tri) {
            let s = m.surface(tri, lh.normal);
            local_normal = s.normal;
            uv = s.uv;
            tangent = p.m.mul_vec(s.tangent);
            part = s.part as usize;
            vertex_color = s.color;
        }
        let normal = p.nm.mul_vec(local_normal).normalized();
        let altitude = match shape {
            Shape::Terrain(_) => local.y.abs().clamp(0.0, 1.0),
            Shape::Plane | Shape::Disc | Shape::Square => 0.0,
            Shape::Cube => (local.y + 0.5).clamp(0.0, 1.0),
            _ => ((local.y + 1.0) * 0.5).clamp(0.0, 1.0),
        };
        Hit {
            t: lh.t,
            point: r.at(lh.t),
            normal,
            local,
            object: p.index,
            altitude,
            local_normal,
            uv,
            tangent,
            part,
            vertex_color,
        }
    }

    /// Nearest hit of one prepared object, honouring boolean cuts.
    fn hit_object(&self, k: usize, r: &Ray, tmin: f64, tmax: f64) -> Option<Hit> {
        let p = &self.objs[k];
        if p.boolean == Boolean::Negative {
            return None;
        }
        // a particle emitter is drawn as its particles (which may fly outside its shape)
        if let Some(pf) = &p.particles {
            let g = pf.intersect(r, tmin, tmax)?;
            let point = r.at(g.t);
            return Some(Hit {
                t: g.t,
                point,
                normal: g.normal,
                local: p.inv.mul_vec(point - p.pos),
                object: p.index,
                altitude: 0.5,
                local_normal: g.normal,
                uv: None,
                tangent: Vec3::ZERO,
                part: 0,
                vertex_color: Some(g.tint),
            });
        }
        // a water plane with waves: traced in world space, resting at the plane's height
        if let Some(wf) = &p.waves {
            let (t, n) = wf.intersect(r, p.pos.y, tmin, tmax, self.pixel)?;
            let (lo, ld) = self.to_local(p, r);
            // the local normal that the object's matrix turns back into n
            let ln = p.m.transpose().mul_vec(n);
            return Some(self.finish(p, r, lo, ld, LocalHit { t, normal: ln, tri: None }));
        }
        if let Some(b) = &p.aabb {
            if !b.hit(r, tmin, tmax) {
                return None;
            }
        }
        let shape = &self.scene.objects[p.index].shape;
        let (lo, ld) = self.to_local(p, r);
        let negs = &self.negatives[k];
        let wants_csg = !negs.is_empty() || p.boolean == Boolean::Intersect;
        if !wants_csg {
            let lh = local_hit(shape, lo, ld, tmin, tmax)?;
            return Some(self.finish(p, r, lo, ld, lh));
        }
        // CSG: solid interval of this object, intersected with the other intersect
        // objects of its group, minus every negative of the group.
        let (mut a, mut na, mut b, mut nb) = match solid_interval(shape, lo, ld) {
            Some(iv) => iv,
            None => {
                let lh = local_hit(shape, lo, ld, tmin, tmax)?;
                return Some(self.finish(p, r, lo, ld, lh));
            }
        };
        // normals to world
        let wn = |q: &Prepared, n: Vec3| q.nm.mul_vec(n).normalized();
        let mut wna = wn(p, na);
        let mut wnb = wn(p, nb);
        if p.boolean == Boolean::Intersect {
            for (j, q) in self.objs.iter().enumerate() {
                if j == k || q.group != p.group || q.boolean != Boolean::Intersect {
                    continue;
                }
                let qs = &self.scene.objects[q.index].shape;
                let (qo, qd) = self.to_local(q, r);
                match solid_interval(qs, qo, qd) {
                    Some((c, nc, d, nd)) => {
                        if c > a {
                            a = c;
                            wna = wn(q, nc);
                        }
                        if d < b {
                            b = d;
                            wnb = wn(q, nd);
                        }
                    }
                    None => return None,
                }
                if a > b {
                    return None;
                }
            }
        }
        na = Vec3::ZERO;
        nb = Vec3::ZERO;
        let _ = (na, nb);
        // spans: list of (start, start normal, end, end normal)
        let mut spans: Vec<(f64, Vec3, f64, Vec3)> = vec![(a, wna, b, wnb)];
        for &j in negs {
            let q = &self.objs[j];
            let qs = &self.scene.objects[q.index].shape;
            let (qo, qd) = self.to_local(q, r);
            let Some((c, nc, d, nd)) = solid_interval(qs, qo, qd) else { continue };
            let (wc, wd) = (-wn(q, nc), -wn(q, nd));
            let mut next = Vec::new();
            for (s, ns, e, ne) in spans {
                if d <= s || c >= e {
                    next.push((s, ns, e, ne));
                    continue;
                }
                if c > s {
                    next.push((s, ns, c, wc));
                }
                if d < e {
                    next.push((d, wd, e, ne));
                }
            }
            spans = next;
            if spans.is_empty() {
                return None;
            }
        }
        let mut best: Option<(f64, Vec3)> = None;
        for (s, ns, e, ne) in spans {
            for (t, n) in [(s, ns), (e, ne)] {
                if t > tmin && t < tmax && best.map_or(true, |(bt, _)| t < bt) {
                    best = Some((t, n));
                }
            }
        }
        let (t, n) = best?;
        let mut h = self.finish(p, r, lo, ld, LocalHit { t, normal: Vec3::Y, tri: None });
        h.normal = n;
        Some(h)
    }

    /// Closest hit along the ray in (tmin, tmax).
    pub fn nearest(&self, r: &Ray, tmin: f64, tmax: f64) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let mut tm = tmax;
        for k in 0..self.objs.len() {
            if let Some(h) = self.hit_object(k, r, tmin, tm) {
                tm = h.t;
                best = Some(h);
            }
        }
        best
    }

    /// Every surface the ray crosses in (tmin, tmax), nearest first (for shadow rays).
    pub fn all_hits(&self, r: &Ray, tmin: f64, tmax: f64, out: &mut Vec<Hit>) {
        out.clear();
        let mut t = tmin;
        // walk from surface to surface; bounded to avoid runaway on degenerate scenes
        for _ in 0..100 {
            match self.nearest(r, t, tmax) {
                Some(h) => {
                    t = h.t + 1e-4;
                    out.push(h);
                }
                None => break,
            }
        }
    }

    /// Nearest hit of one scene object only (None when it is hidden, a light or missed).
    pub fn hit_only(&self, object: usize, r: &Ray, tmin: f64, tmax: f64) -> Option<Hit> {
        let k = self.objs.iter().position(|p| p.index == object)?;
        self.hit_object(k, r, tmin, tmax)
    }

    /// Like `nearest`, but scene objects for which `skip(index)` is true are left out.
    pub fn nearest_except(&self, r: &Ray, tmin: f64, tmax: f64, skip: &dyn Fn(usize) -> bool) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let mut tm = tmax;
        for k in 0..self.objs.len() {
            if skip(self.objs[k].index) {
                continue;
            }
            if let Some(h) = self.hit_object(k, r, tmin, tm) {
                tm = h.t;
                best = Some(h);
            }
        }
        best
    }
}

/// How far scene object `object` must move up (positive) or down (negative) to rest on the
/// first surface below it: the ground, terrain, water or another object. Objects in `ignore`
/// are not landed on. Also lifts an object out of whatever it sinks into. None when the
/// object has no bounded size (an infinite plane, a light) or nothing is below it.
///
/// Vertical rays through a grid of columns across the object's footprint find, in each
/// column, the object's lowest point and the first other surface below the object's top.
pub fn landing_offset(world: &World, object: usize, ignore: &[usize]) -> Option<f64> {
    const N: usize = 64;
    let b = world.prepared(object)?.aabb?;
    let size = b.max - b.min;
    let pad = size.y.max(size.x).max(size.z).max(1e-6) * 0.01;
    let skip = |i: usize| i == object || ignore.contains(&i);
    let mut best: Option<f64> = None;
    for a in 0..N {
        for c in 0..N {
            // column centres, inset half a cell from the box sides
            let x = b.min.x + size.x * (a as f64 + 0.5) / N as f64;
            let z = b.min.z + size.z * (c as f64 + 0.5) / N as f64;
            let up = Ray::new(v3(x, b.min.y - pad, z), Vec3::Y);
            let Some(bottom) = world.hit_only(object, &up, 0.0, size.y + 2.0 * pad) else { continue };
            let down = Ray::new(v3(x, b.max.y + pad, z), -Vec3::Y);
            let Some(below) = world.nearest_except(&down, 0.0, f64::INFINITY, &skip) else { continue };
            let dy = below.point.y - bottom.point.y;
            best = Some(best.map_or(dy, |m: f64| m.max(dy)));
        }
    }
    best
}

fn world_aabb(o: &Object, m: &Mat3) -> Option<Aabb> {
    if o.shape.is_infinite() {
        return None;
    }
    let (lo, hi) = match &o.shape {
        Shape::Cube => (Vec3::splat(-0.5), Vec3::splat(0.5)),
        Shape::Terrain(hf) if hf.symmetric => (v3(-0.5, -1.01, -0.5), v3(0.5, 1.01, 0.5)),
        Shape::Terrain(_) => (v3(-0.5, -0.01, -0.5), v3(0.5, 1.01, 0.5)),
        Shape::Torus { minor } => {
            let r = minor.clamp(0.01, 0.5);
            (v3(-1.0, -r, -1.0), v3(1.0, r, 1.0))
        }
        Shape::Disc | Shape::Square => (v3(-1.0, -1e-3, -1.0), v3(1.0, 1e-3, 1.0)),
        _ => (Vec3::splat(-1.0), Vec3::splat(1.0)),
    };
    let mut mn = Vec3::splat(f64::INFINITY);
    let mut mx = Vec3::splat(f64::NEG_INFINITY);
    for i in 0..8 {
        let c = v3(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let w = m.mul_vec(c) + o.transform.position;
        mn = mn.min(w);
        mx = mx.max(w);
    }
    let pad = Vec3::splat(1e-6);
    Some(Aabb { min: mn - pad, max: mx + pad })
}

#[cfg(test)]
mod torus_tests {
    use super::*;

    fn brute(o: Vec3, d: Vec3, r: f64) -> Option<f64> {
        let big = 1.0 - r;
        let sdf = |p: Vec3| {
            let q = (p.x * p.x + p.z * p.z).sqrt() - big;
            (q * q + p.y * p.y).sqrt() - r
        };
        let dl = d.length();
        let mut prev = sdf(o);
        let n = 200_000;
        let tmax = 40.0 / dl;
        for i in 1..=n {
            let t = tmax * i as f64 / n as f64;
            let v = sdf(o + d * t);
            if (v < 0.0) != (prev < 0.0) {
                return Some(t);
            }
            prev = v;
        }
        None
    }

    #[test]
    fn torus_matches_brute_force() {
        let mut rng = crate::engine::math::Rng::new(5);
        let r = 0.12;
        let mut bad = 0;
        for k in 0..400 {
            let o = v3(rng.next_f64() * 6.0 - 3.0, rng.next_f64() * 6.0 - 3.0, rng.next_f64() * 6.0 - 3.0);
            let target = v3(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 0.3 - 0.15, rng.next_f64() * 2.0 - 1.0);
            let d = (target - o) * (0.3 + rng.next_f64());
            let a = torus(o, d, r, 1e-9, f64::INFINITY).map(|h| h.t);
            let b = brute(o, d, r);
            let same = match (a, b) {
                (Some(x), Some(y)) => (x - y).abs() < 1e-3 * (1.0 + y),
                (None, None) => true,
                _ => false,
            };
            if !same {
                bad += 1;
                if bad < 10 {
                    eprintln!("case {k}: o {:?} d {:?} got {:?} want {:?}", o, d, a, b);
                }
            }
        }
        assert_eq!(bad, 0);
    }
}

#[cfg(test)]
mod landing_tests {
    use super::*;
    use crate::engine::camera::Camera;
    use crate::engine::sky::Sky;

    fn scene(objects: Vec<Object>) -> Scene {
        Scene { camera: Camera::default(), sky: Sky::default(), objects, max_depth: 2 }
    }

    fn ground(y: f64) -> Object {
        Object::new("Ground", Shape::Plane).at(v3(0.0, y, 0.0))
    }

    /// Bottom of object `i` after landing it.
    fn landed_bottom(s: &Scene, i: usize) -> Option<f64> {
        let w = World::new(s);
        let dy = landing_offset(&w, i, &[])?;
        Some(w.prepared(i)?.aabb?.min.y + dy)
    }

    #[test]
    fn cube_drops_onto_the_ground() {
        let s = scene(vec![ground(0.0), Object::new("Box", Shape::Cube).at(v3(0.3, 5.0, -0.2)).scaled(Vec3::splat(2.0))]);
        let b = landed_bottom(&s, 1).unwrap();
        assert!(b.abs() < 1e-3, "bottom at {b}");
    }

    #[test]
    fn sphere_lands_on_a_cube() {
        // cube 2 high on the ground: top at y = 2
        let s = scene(vec![
            ground(0.0),
            Object::new("Box", Shape::Cube).at(v3(0.0, 1.0, 0.0)).scaled(Vec3::splat(2.0)),
            Object::new("Ball", Shape::Sphere).at(v3(0.0, 8.0, 0.0)).scaled(Vec3::splat(1.0)),
        ]);
        let b = landed_bottom(&s, 2).unwrap();
        assert!((b - 2.0).abs() < 1e-3, "bottom at {b}");
    }

    #[test]
    fn sunk_cube_is_lifted_out() {
        let s = scene(vec![ground(0.0), Object::new("Box", Shape::Cube).at(v3(0.0, 0.0, 0.0)).scaled(Vec3::splat(2.0))]);
        let b = landed_bottom(&s, 1).unwrap();
        assert!(b.abs() < 1e-3, "bottom at {b}");
    }

    #[test]
    fn lowered_ground_is_honoured() {
        let s = scene(vec![ground(-2.0), Object::new("Box", Shape::Cube).at(v3(0.0, 3.0, 0.0))]);
        let b = landed_bottom(&s, 1).unwrap();
        assert!((b + 2.0).abs() < 1e-3, "bottom at {b}");
    }

    #[test]
    fn nothing_below() {
        let s = scene(vec![Object::new("Box", Shape::Cube).at(v3(0.0, 3.0, 0.0))]);
        let w = World::new(&s);
        assert!(landing_offset(&w, 0, &[]).is_none());
    }

    #[test]
    fn ignored_objects_are_not_landed_on() {
        let s = scene(vec![
            ground(0.0),
            Object::new("Box", Shape::Cube).at(v3(0.0, 1.0, 0.0)).scaled(Vec3::splat(2.0)),
            Object::new("Ball", Shape::Sphere).at(v3(0.0, 8.0, 0.0)),
        ]);
        let w = World::new(&s);
        let dy = landing_offset(&w, 2, &[1]).unwrap();
        let b = w.prepared(2).unwrap().aabb.unwrap().min.y + dy;
        assert!(b.abs() < 1e-3, "bottom at {b}");
    }
}
