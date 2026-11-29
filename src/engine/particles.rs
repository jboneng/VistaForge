//! Particle emitters, in the manner of the Spray and Snow systems of mid-90s 3D programs: an
//! object holds many small particles (rain, snow, sparks, embers, dust motes, bubbles),
//! frozen at one moment. Fast particles are drawn as streaks along their motion, slow ones as
//! round drops. Each emitter keeps its particles in a bounding-volume tree, cached, so a
//! hundred thousand of them still render quickly.
//!
//! Two ways of emitting:
//! * **Fill**: particles spread through the emitter object, all moving one way (rain, snow,
//!   dust, bubbles).
//! * **Fountain**: particles leave the emitter's centre in a cone and arc under gravity, each
//!   caught at a random point of its flight (sparks, embers, water fountains).

use super::math::{v3, Mat3, Ray, Rng, Vec3};
use super::scene::{Object, Shape};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Emit {
    Fill,
    Fountain,
}

/// The particle settings of an emitter object. Lengths are in world units.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Particles {
    pub emit: Emit,
    pub count: u32,
    /// Diameter of a particle.
    pub size: f64,
    /// How much sizes differ, 0..1.
    pub size_var: f64,
    /// Direction of motion: heading (degrees around the vertical, 0 = +z) and pitch
    /// (degrees above the horizontal; -90 = straight down).
    pub heading: f64,
    pub pitch: f64,
    /// How far the directions scatter around that, 0..1.
    pub spread: f64,
    /// Length of the streaks fast particles leave (motion blur); 0 = round drops.
    pub streak: f64,
    /// Fountain: launch speed, gravity and how long particles fly.
    pub launch: f64,
    pub gravity: f64,
    pub lifetime: f64,
    /// How much brightness and tint differ from particle to particle, 0..1.
    pub color_var: f64,
    /// Colour each particle from hot white-yellow to dark red (sparks, embers).
    pub fire_colors: bool,
    pub seed: u32,
}

impl Default for Particles {
    fn default() -> Self {
        Particles::preset("Rain").map(|(p, _)| p).unwrap_or(Particles {
            emit: Emit::Fill,
            count: 3000,
            size: 0.06,
            size_var: 0.3,
            heading: 0.0,
            pitch: -80.0,
            spread: 0.03,
            streak: 1.2,
            launch: 10.0,
            gravity: 9.8,
            lifetime: 1.5,
            color_var: 0.2,
            fire_colors: false,
            seed: 1,
        })
    }
}

/// Ready-made emitters.
pub const PRESETS: [&str; 7] = ["Rain", "Snow", "Sparks", "Embers", "Dust motes", "Bubbles", "Fountain"];

/// The look a preset suits: colour, glow, transparency, refraction, shine.
pub struct Look {
    pub color: Vec3,
    /// How much the particles are lit from all around (snow reads white from every side).
    pub ambient: f64,
    pub glow: f64,
    pub transparency: f64,
    pub refraction: f64,
    pub specular: f64,
}

impl Particles {
    pub fn preset(name: &str) -> Option<(Particles, Look)> {
        let base = Particles {
            emit: Emit::Fill,
            count: 3000,
            size: 0.06,
            size_var: 0.3,
            heading: 0.0,
            pitch: -90.0,
            spread: 0.0,
            streak: 0.0,
            launch: 10.0,
            gravity: 9.8,
            lifetime: 1.5,
            color_var: 0.2,
            fire_colors: false,
            seed: 1,
        };
        let look = |color: Vec3, ambient: f64, glow: f64, transparency: f64, refraction: f64, specular: f64| Look { color, ambient, glow, transparency, refraction, specular };
        Some(match name {
            "Rain" => (Particles { count: 6000, size: 0.025, pitch: -80.0, spread: 0.03, streak: 1.8, color_var: 0.25, ..base }, look(v3(0.86, 0.9, 0.97), 0.8, 0.12, 0.65, 1.0, 0.8)),
            "Snow" => (Particles { count: 5000, size: 0.1, size_var: 0.5, pitch: -90.0, spread: 0.15, streak: 0.0, color_var: 0.1, ..base }, look(v3(0.97, 0.97, 1.0), 1.0, 0.35, 0.0, 1.0, 0.1)),
            "Sparks" => (Particles { emit: Emit::Fountain, count: 600, size: 0.06, size_var: 0.4, pitch: 70.0, spread: 0.45, streak: 0.5, launch: 9.0, gravity: 9.8, lifetime: 1.4, color_var: 0.5, fire_colors: true, ..base }, look(v3(1.0, 1.0, 1.0), 0.3, 2.2, 0.0, 1.0, 0.0)),
            "Embers" => (Particles { emit: Emit::Fountain, count: 250, size: 0.09, size_var: 0.6, pitch: 85.0, spread: 0.3, streak: 0.12, launch: 3.0, gravity: -0.6, lifetime: 4.0, color_var: 0.6, fire_colors: true, ..base }, look(v3(1.0, 1.0, 1.0), 0.3, 1.6, 0.0, 1.0, 0.0)),
            "Dust motes" => (Particles { count: 1500, size: 0.04, size_var: 0.7, pitch: -20.0, spread: 1.0, streak: 0.0, color_var: 0.3, ..base }, look(v3(0.95, 0.88, 0.7), 0.9, 0.25, 0.3, 1.0, 0.0)),
            "Bubbles" => (Particles { count: 600, size: 0.25, size_var: 0.8, pitch: 90.0, spread: 0.1, streak: 0.0, color_var: 0.0, ..base }, look(v3(0.9, 0.95, 1.0), 0.3, 0.0, 0.85, 1.33, 1.0)),
            "Fountain" => (Particles { emit: Emit::Fountain, count: 3000, size: 0.08, size_var: 0.4, pitch: 80.0, spread: 0.12, streak: 0.6, launch: 11.0, gravity: 9.8, lifetime: 2.2, color_var: 0.15, ..base }, look(v3(0.8, 0.88, 0.95), 0.6, 0.0, 0.5, 1.33, 1.0)),
            _ => return None,
        })
    }

    /// A material in the look of a preset, for the emitter object.
    pub fn material(look: &Look) -> super::scene::Material {
        super::scene::Material {
            diffuse_color: look.color,
            ambient_color: look.color,
            ambient: look.ambient,
            glow_color: Vec3::ONE,
            glow: look.glow,
            transparency: look.transparency,
            transparent_color: look.color,
            refraction: look.refraction,
            specular: look.specular,
            specular_exponent: 80.0,
            // thousands of tiny shadows only add noise
            cast_shadows: false,
            ..super::scene::Material::default()
        }
    }

    /// The unit direction of motion (heading and pitch).
    pub fn direction(&self) -> Vec3 {
        let (h, p) = (self.heading.to_radians(), self.pitch.to_radians());
        v3(h.sin() * p.cos(), p.sin(), h.cos() * p.cos())
    }
}

/// One particle: a capsule from `a` to `b` (a sphere when they meet) with radius `r`.
#[derive(Clone, Copy, Debug)]
struct Grain {
    a: Vec3,
    b: Vec3,
    r: f64,
    tint: Vec3,
}

impl Grain {
    fn bounds(&self) -> (Vec3, Vec3) {
        let r = Vec3::splat(self.r);
        (self.a.min(self.b) - r, self.a.max(self.b) + r)
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    /// Leaf: first grain and count; inner: right child index (left follows the node), count 0.
    first: u32,
    count: u32,
}

/// An emitter's particles, ready to trace.
pub struct ParticleField {
    grains: Vec<Grain>,
    nodes: Vec<Node>,
}

/// A particle hit: ray parameter, outward normal and the particle's tint.
pub struct GrainHit {
    pub t: f64,
    pub normal: Vec3,
    pub tint: Vec3,
}

/// A random direction within `spread` (0 = exactly `d`, 1 = anywhere on the half sphere).
fn scatter(d: Vec3, spread: f64, rng: &mut Rng) -> Vec3 {
    if spread <= 0.0 {
        return d;
    }
    let (t, b) = d.any_orthonormal();
    let ang = rng.next_f64() * std::f64::consts::TAU;
    // cosine of the cone half-angle: 1 (none) down to 0 (90 degrees)
    let cmin = 1.0 - spread.clamp(0.0, 1.0);
    let c = cmin + (1.0 - cmin) * rng.next_f64();
    let s = (1.0 - c * c).max(0.0).sqrt();
    (d * c + t * (ang.cos() * s) + b * (ang.sin() * s)).normalized()
}

/// A random point inside the emitter's canonical shape.
fn inside(shape: &Shape, rng: &mut Rng) -> Vec3 {
    let mut r = || rng.next_f64() * 2.0 - 1.0;
    for _ in 0..64 {
        let q = v3(r(), r(), r());
        let ok = match shape {
            Shape::Sphere => q.length_sq() <= 1.0,
            Shape::Cylinder => q.x * q.x + q.z * q.z <= 1.0,
            Shape::Cone => q.x.hypot(q.z) <= (1.0 - q.y) * 0.5,
            Shape::Disc => return v3(q.x, 0.0, q.z) * if q.x * q.x + q.z * q.z <= 1.0 { 1.0 } else { 0.7 },
            Shape::Square => return v3(q.x, 0.0, q.z),
            Shape::Cube => return q * 0.5,
            _ => true,
        };
        if ok {
            return q;
        }
    }
    Vec3::ZERO
}

impl ParticleField {
    /// Place the particles of `p` in the emitter `obj`, whose shape maps to the world by `m`
    /// (canonical to world, as the renderer prepares it) and `pos`.
    pub fn build(p: &Particles, obj: &Object, m: &Mat3, pos: Vec3) -> ParticleField {
        let mut rng = Rng::new(p.seed as u64 * 0x9E37_79B9 + 7);
        let n = p.count.min(500_000) as usize;
        let dir = p.direction();
        let mut grains = Vec::with_capacity(n);
        for _ in 0..n {
            let size = (p.size * (1.0 + p.size_var.clamp(0.0, 1.0) * (rng.next_f64() * 2.0 - 1.0))).max(1e-4);
            let shade = 1.0 - p.color_var.clamp(0.0, 1.0) * rng.next_f64();
            let (centre, motion, age) = match p.emit {
                Emit::Fill => {
                    let at = pos + m.mul_vec(inside(&obj.shape, &mut rng));
                    (at, scatter(dir, p.spread, &mut rng), rng.next_f64())
                }
                Emit::Fountain => {
                    let v0 = scatter(dir, p.spread, &mut rng) * p.launch;
                    let age_s = rng.next_f64() * p.lifetime.max(0.01);
                    let g = v3(0.0, -p.gravity, 0.0);
                    let at = pos + v0 * age_s + g * (0.5 * age_s * age_s);
                    let v = v0 + g * age_s;
                    let speed = v.length() / p.launch.abs().max(1e-6);
                    (at, v.normalized() * speed, age_s / p.lifetime.max(0.01))
                }
            };
            // fountain particles shrink as they age
            let r = size * 0.5 * if p.emit == Emit::Fountain { 1.0 - 0.6 * age } else { 1.0 };
            let tail = motion * p.streak;
            let tint = if p.fire_colors {
                // hot when young, cooling as they fly
                let heat = (1.0 - age * 0.8) * (0.6 + 0.4 * shade);
                super::volume::fire_color(heat.clamp(0.0, 1.0) * 0.85 + 0.15)
            } else {
                Vec3::splat(shade)
            };
            grains.push(Grain { a: centre - tail * 0.5, b: centre + tail * 0.5, r: r.max(1e-4), tint });
        }
        let mut f = ParticleField { grains, nodes: Vec::new() };
        if !f.grains.is_empty() {
            let len = f.grains.len();
            f.build_node(0, len);
        }
        f
    }

    fn build_node(&mut self, start: usize, end: usize) -> usize {
        let (mut lo, mut hi) = (Vec3::splat(f64::INFINITY), Vec3::splat(f64::NEG_INFINITY));
        for g in &self.grains[start..end] {
            let (a, b) = g.bounds();
            lo = lo.min(a);
            hi = hi.max(b);
        }
        let me = self.nodes.len();
        self.nodes.push(Node { lo, hi, first: start as u32, count: (end - start) as u32 });
        if end - start <= 4 {
            return me;
        }
        // split at the median along the longest side
        let ext = hi - lo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
        let key = |g: &Grain| {
            let c = (g.a + g.b) * 0.5;
            [c.x, c.y, c.z][axis]
        };
        let mid = (start + end) / 2;
        self.grains[start..end].select_nth_unstable_by(mid - start, |x, y| key(x).total_cmp(&key(y)));
        self.build_node(start, mid);
        let right = self.build_node(mid, end);
        self.nodes[me].first = right as u32;
        self.nodes[me].count = 0;
        me
    }

    /// For the GPU renderer: each particle (end a, end b, radius, tint) and the search tree
    /// (box, then a leaf's first particle and count, or an inner node's right child and 0).
    #[allow(clippy::type_complexity)]
    pub fn gpu(&self) -> (Vec<(Vec3, Vec3, f64, Vec3)>, Vec<(Vec3, Vec3, u32, u32)>) {
        (self.grains.iter().map(|g| (g.a, g.b, g.r, g.tint)).collect(), self.nodes.iter().map(|n| (n.lo, n.hi, n.first, n.count)).collect())
    }

    /// The world box around all the particles.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.nodes.first().map(|n| (n.lo, n.hi))
    }

    /// The nearest particle along `ray` in (tmin, tmax).
    pub fn intersect(&self, ray: &Ray, tmin: f64, tmax: f64) -> Option<GrainHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = v3(1.0 / ray.dir.x, 1.0 / ray.dir.y, 1.0 / ray.dir.z);
        let mut best: Option<(f64, usize)> = None;
        let mut tm = tmax;
        let mut stack = [0usize; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let k = stack[sp];
            let n = &self.nodes[k];
            if !slab(ray.origin, inv, n.lo, n.hi, tmin, tm) {
                continue;
            }
            if n.count > 0 {
                for i in n.first as usize..(n.first + n.count) as usize {
                    if let Some(t) = capsule(ray, &self.grains[i], tmin, tm) {
                        tm = t;
                        best = Some((t, i));
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = n.first as usize;
                stack[sp + 1] = k + 1;
                sp += 2;
            }
        }
        let (t, i) = best?;
        let g = &self.grains[i];
        let p = ray.at(t);
        let ba = g.b - g.a;
        let h = if ba.length_sq() > 1e-18 { ((p - g.a).dot(ba) / ba.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        let normal = (p - (g.a + ba * h)).normalized();
        Some(GrainHit { t, normal, tint: g.tint })
    }
}

fn slab(o: Vec3, inv: Vec3, lo: Vec3, hi: Vec3, tmin: f64, tmax: f64) -> bool {
    let (mut t0, mut t1) = (tmin, tmax);
    for (oi, ii, l, h) in [(o.x, inv.x, lo.x, hi.x), (o.y, inv.y, lo.y, hi.y), (o.z, inv.z, lo.z, hi.z)] {
        let (a, b) = ((l - oi) * ii, (h - oi) * ii);
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        t0 = t0.max(a);
        t1 = t1.min(b);
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// Where `ray` (unit direction) first meets a capsule, in (tmin, tmax).
fn capsule(ray: &Ray, g: &Grain, tmin: f64, tmax: f64) -> Option<f64> {
    let (ro, rd) = (ray.origin, ray.dir);
    let sphere = |c: Vec3| -> Option<f64> {
        let oc = ro - c;
        let b = oc.dot(rd);
        let h = b * b - (oc.length_sq() - g.r * g.r);
        if h < 0.0 {
            return None;
        }
        let t = -b - h.sqrt();
        (t > tmin && t < tmax).then_some(t)
    };
    let ba = g.b - g.a;
    let baba = ba.length_sq();
    if baba < 1e-18 {
        return sphere(g.a);
    }
    let oa = ro - g.a;
    let bard = ba.dot(rd);
    let baoa = ba.dot(oa);
    let rdoa = rd.dot(oa);
    let oaoa = oa.length_sq();
    let a = baba - bard * bard;
    let b = baba * rdoa - baoa * bard;
    let c = baba * oaoa - baoa * baoa - g.r * g.r * baba;
    let h = b * b - a * c;
    if h < 0.0 {
        return None;
    }
    if a.abs() > 1e-18 {
        let t = (-b - h.sqrt()) / a;
        let y = baoa + t * bard;
        if y > 0.0 && y < baba {
            return (t > tmin && t < tmax).then_some(t);
        }
    }
    // the round ends
    match (sphere(g.a), sphere(g.b)) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

type Cache = Mutex<HashMap<u64, Arc<ParticleField>>>;
static CACHE: OnceLock<Cache> = OnceLock::new();

/// The particles of emitter `obj`, built once for each combination of settings, shape and
/// placement and then reused (the wireframe and picking build their world every frame).
pub fn field(p: &Particles, obj: &Object, m: &Mat3, pos: Vec3) -> Arc<ParticleField> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(&(p, &obj.transform, obj.shape.label())).unwrap_or_default().hash(&mut h);
    let key = h.finish();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(f) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return f;
    }
    let f = Arc::new(ParticleField::build(p, obj, m, pos));
    if let Ok(mut c) = cache.lock() {
        if c.len() > 24 {
            c.clear();
        }
        c.insert(key, f.clone());
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_hit_the_nearest_particle() {
        let mut o = Object::new("Rain", Shape::Cube);
        o.transform.scale = Vec3::splat(10.0);
        let p = Particles { count: 2000, ..Particles::preset("Rain").unwrap().0 };
        let f = ParticleField::build(&p, &o, &Mat3::scale(Vec3::splat(10.0)), Vec3::ZERO);
        let (lo, hi) = f.bounds().unwrap();
        assert!(lo.x >= -5.5 && hi.x <= 5.5, "particles stay inside the box: {lo:?} {hi:?}");
        // brute force agrees with the tree
        let mut rng = Rng::new(3);
        for _ in 0..200 {
            let ray = Ray::new(v3(rng.next_f64() * 8.0 - 4.0, rng.next_f64() * 8.0 - 4.0, -20.0), v3(0.0, 0.0, 1.0));
            let tree = f.intersect(&ray, 1e-6, f64::INFINITY).map(|h| h.t);
            let brute = f.grains.iter().filter_map(|g| capsule(&ray, g, 1e-6, f64::INFINITY)).fold(None, |m: Option<f64>, t| Some(m.map_or(t, |m| m.min(t))));
            assert_eq!(tree.map(|t| (t * 1e6).round()), brute.map(|t| (t * 1e6).round()));
        }
    }

    #[test]
    fn capsule_hits_its_side_and_ends() {
        let g = Grain { a: v3(0.0, -1.0, 0.0), b: v3(0.0, 1.0, 0.0), r: 0.5, tint: Vec3::ONE };
        let side = capsule(&Ray::new(v3(-5.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)), &g, 0.0, 100.0).unwrap();
        assert!((side - 4.5).abs() < 1e-9);
        let top = capsule(&Ray::new(v3(0.0, 5.0, 0.0), v3(0.0, -1.0, 0.0)), &g, 0.0, 100.0).unwrap();
        assert!((top - 3.5).abs() < 1e-9);
        assert!(capsule(&Ray::new(v3(-5.0, 3.0, 0.0), v3(1.0, 0.0, 0.0)), &g, 0.0, 100.0).is_none());
    }

    #[test]
    fn fountain_particles_arc_down_under_gravity() {
        let o = Object::new("Sparks", Shape::Sphere);
        let p = Particles { count: 500, spread: 0.0, pitch: 90.0, launch: 10.0, gravity: 9.8, lifetime: 2.0, ..Particles::preset("Sparks").unwrap().0 };
        let f = ParticleField::build(&p, &o, &Mat3::scale(Vec3::ONE), Vec3::ZERO);
        // straight up at 10 with gravity 9.8 tops out near 10^2 / (2 * 9.8) = 5.1
        let top = f.grains.iter().map(|g| (g.a.y + g.b.y) * 0.5).fold(f64::MIN, f64::max);
        assert!(top < 5.3 && top > 4.5, "highest particle at {top}");
    }
}
