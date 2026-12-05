//! Caustics: the bright, focused patterns light makes after passing through glass or water or
//! bouncing off a mirror (the dancing light on a pool floor, the bright spot under a glass ball,
//! rainbows from a prism). Before the picture is traced, light is sent from the sun and each
//! lamp toward the objects that bend or mirror it; where it then lands on an ordinary surface,
//! it is kept as a photon. While shading, the photons near a point add the light they carry.
//! See MECHANICS.md "Caustics".

use super::geometry::World;
use super::math::{v3, Ray, Rng, Vec3};
use super::scene::Shape;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// Light carried to a surface after at least one bend or mirror.
#[derive(Clone, Copy, Debug)]
pub struct Photon {
    pub pos: [f32; 3],
    /// Direction the light was travelling.
    pub dir: [f32; 3],
    pub power: [f32; 3],
}

/// The photons, sorted into cells as wide as the widest gather circle for quick lookup.
pub struct PhotonMap {
    photons: Vec<Photon>,
    cells: HashMap<(i32, i32, i32), (u32, u32)>,
    radius: f64,
}

/// Photon budgets for the render option: off, low, medium, high.
pub const BUDGETS: [usize; 4] = [0, 250_000, 1_000_000, 4_000_000];
pub const LEVELS: [&str; 4] = ["Off", "Low", "Medium", "High"];

/// Something that bends or mirrors light: where to aim photons (a ball round it).
struct Target {
    centre: Vec3,
    radius: f64,
}

/// What sends light: the sun (a direction) or a lamp (an object index).
#[derive(Clone, Copy)]
enum Source {
    Sun,
    Lamp(usize),
}

fn cell_of(p: Vec3, size: f64) -> (i32, i32, i32) {
    ((p.x / size).floor() as i32, (p.y / size).floor() as i32, (p.z / size).floor() as i32)
}

impl PhotonMap {
    fn new(mut photons: Vec<Photon>, radius: f64) -> PhotonMap {
        let p3 = |p: &Photon| v3(p.pos[0] as f64, p.pos[1] as f64, p.pos[2] as f64);
        photons.sort_by_key(|p| cell_of(p3(p), radius));
        let mut cells = HashMap::new();
        let mut i = 0;
        while i < photons.len() {
            let key = cell_of(p3(&photons[i]), radius);
            let start = i;
            while i < photons.len() && cell_of(p3(&photons[i]), radius) == key {
                i += 1;
            }
            cells.insert(key, (start as u32, (i - start) as u32));
        }
        PhotonMap { photons, cells, radius }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.photons.len()
    }

    /// Light per unit area the photons bring to point `p` on a surface facing `n`: the nearest
    /// few dozen photons, from a circle that shrinks where light is focused (crisp patterns)
    /// and grows where it is thin (no speckles), weighted by a cone filter.
    pub fn irradiance(&self, p: Vec3, n: Vec3) -> Vec3 {
        // path tracing looks up every sample, so the list of near photons is kept per thread
        // rather than made anew each time
        thread_local! {
            static NEAR: std::cell::RefCell<Vec<(f64, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        NEAR.with_borrow_mut(|near| {
            near.clear();
            self.irradiance_with(p, n, near)
        })
    }

    fn irradiance_with(&self, p: Vec3, n: Vec3, near: &mut Vec<(f64, u32)>) -> Vec3 {
        const K: usize = 48;
        let reach = self.radius;
        let (cx, cy, cz) = cell_of(p, reach);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(&(start, count)) = self.cells.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                    for i in start..start + count {
                        let ph = &self.photons[i as usize];
                        let d = v3(ph.pos[0] as f64, ph.pos[1] as f64, ph.pos[2] as f64) - p;
                        let d2 = d.length_sq();
                        if d2 >= reach * reach {
                            continue;
                        }
                        // only light that arrived on this side of the surface, close to its plane
                        let dir = v3(ph.dir[0] as f64, ph.dir[1] as f64, ph.dir[2] as f64);
                        if dir.dot(n) >= 0.0 || d.dot(n).abs() > reach * 0.1 {
                            continue;
                        }
                        near.push((d2, i));
                    }
                }
            }
        }
        if near.is_empty() {
            return Vec3::ZERO;
        }
        let r = if near.len() > K {
            near.select_nth_unstable_by(K - 1, |a, b| a.0.total_cmp(&b.0));
            near.truncate(K);
            near[K - 1].0.sqrt().max(reach * 0.02)
        } else {
            reach
        };
        let mut sum = Vec3::ZERO;
        for &(d2, i) in near.iter() {
            let w = 1.0 - d2.sqrt() / r;
            if w > 0.0 {
                let ph = &self.photons[i as usize];
                sum += v3(ph.power[0] as f64, ph.power[1] as f64, ph.power[2] as f64) * w;
            }
        }
        // the cone filter's normalisation: its volume is a third of the cylinder's
        sum / (std::f64::consts::PI * r * r / 3.0)
    }
}

/// What bends or mirrors light in the scene, as places to aim photons at.
fn targets(world: &World) -> Vec<Target> {
    let mut out = Vec::new();
    let cam = &world.scene.camera;
    for prep in &world.objs {
        let o = &world.scene.objects[prep.index];
        if o.light.is_some() || o.particles.is_some() {
            continue;
        }
        let m = &o.material;
        let bends = m.transparency > 0.05 && m.refraction > 1.001 && m.volume.is_none();
        let mirrors = m.reflection >= 0.45 || (m.metallic >= 0.5 && m.reflection >= 0.25);
        if !(bends || mirrors) {
            continue;
        }
        match (&o.shape, prep.aabb) {
            (Shape::Plane, _) if bends => {
                // endless water: a patch round where the camera looks
                let up = prep.m.mul_vec(Vec3::Y).normalized();
                let f = cam.forward();
                let at = cam.position + v3(f.x, 0.0, f.z) * 25.0;
                let on = at - up * (at - prep.pos).dot(up);
                out.push(Target { centre: on, radius: 70.0 });
            }
            (_, Some(b)) => {
                let c = (b.min + b.max) * 0.5;
                out.push(Target { centre: c, radius: ((b.max - b.min) * 0.5).length().max(1e-3) });
            }
            _ => {}
        }
    }
    out
}

/// Send photons and keep where they land. `budget` photons in all (split over the light
/// sources and targets); None when nothing in the scene makes caustics, or it was cancelled.
pub fn build(world: &World, budget: usize, cancel: &AtomicBool) -> Option<PhotonMap> {
    if budget == 0 {
        return None;
    }
    let targets = targets(world);
    if targets.is_empty() {
        return None;
    }
    let sky = &world.scene.sky;
    let mut sources = Vec::new();
    if sky.sun_light().max_comp() > 1e-4 {
        sources.push(Source::Sun);
    }
    for (i, _, l) in world.scene.lights() {
        if l.intensity.abs() > 1e-4 {
            sources.push(Source::Lamp(i));
        }
    }
    if sources.is_empty() {
        return None;
    }
    let pairs: Vec<(Source, usize)> = sources.iter().flat_map(|&s| (0..targets.len()).map(move |t| (s, t))).collect();
    // shares by how much area each target offers
    let weight = |t: &Target| t.radius * t.radius;
    let total_w: f64 = pairs.iter().map(|(_, t)| weight(&targets[*t])).sum::<f64>().max(1e-12);
    let mut photons: Vec<Photon> = Vec::new();
    let mut lit_area = 0.0;
    for (k, &(src, ti)) in pairs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let t = &targets[ti];
        let n = ((budget as f64) * weight(t) / total_w).round().max(1000.0) as usize;
        lit_area += std::f64::consts::PI * t.radius * t.radius;
        let chunk = 4096;
        let found: Vec<Photon> = (0..n.div_ceil(chunk))
            .into_par_iter()
            .flat_map_iter(|c| {
                let mut rng = Rng::new(0x5EED ^ ((k as u64) << 32) ^ c as u64);
                let mut out = Vec::new();
                if cancel.load(Ordering::Relaxed) {
                    return out.into_iter();
                }
                for _ in 0..chunk.min(n - c * chunk) {
                    if let Some((ray, power, dist0, lamp)) = emit(world, src, t, n, &mut rng) {
                        super::shade::photon_path(world, ray, power, dist0, lamp, &mut rng, &mut out);
                    }
                }
                out.into_iter()
            })
            .collect();
        photons.extend(found);
    }
    if photons.is_empty() || cancel.load(Ordering::Relaxed) {
        return None;
    }
    // the widest gather circle: a few dozen photons where light is spread thinner than it
    // arrived (the nearest-photon search narrows it where light is focused)
    let radius = ((lit_area / budget as f64) * 48.0 / std::f64::consts::PI).sqrt().clamp(0.02, 5.0) * 4.0;
    Some(PhotonMap::new(photons, radius))
}

/// One photon from `src` aimed at `t`: its ray, power (share of the light), the distance it has
/// already come, and the lamp it came from (for fall-off).
fn emit(world: &World, src: Source, t: &Target, n: usize, rng: &mut Rng) -> Option<(Ray, Vec3, f64, Option<usize>)> {
    let disc = |rng: &mut Rng| {
        let r = rng.next_f64().sqrt();
        let a = rng.next_f64() * std::f64::consts::TAU;
        (r * a.cos(), r * a.sin())
    };
    match src {
        Source::Sun => {
            let sky = &world.scene.sky;
            let d = sky.sun_dir();
            let (u, w) = d.any_orthonormal();
            let (x, y) = disc(rng);
            let p = t.centre + (u * x + w * y) * t.radius;
            let from = p + d * (t.radius * 2.0 + 200.0);
            // light per unit area across the sun's rays, times the disc's area, shared out
            let area = std::f64::consts::PI * t.radius * t.radius;
            Some((Ray::new(from, -d), sky.sun_light() * (area / n as f64), 0.0, None))
        }
        Source::Lamp(i) => {
            let obj = &world.scene.objects[i];
            let light = obj.light.as_ref()?;
            let pos = obj.transform.position;
            let to = t.centre - pos;
            let dist = to.length();
            let axis = to / dist.max(1e-9);
            // directions within the cone that just covers the target (all round if inside it)
            let cos_max = if dist > t.radius { (1.0 - (t.radius / dist).powi(2)).sqrt() } else { -1.0 };
            let z = 1.0 - rng.next_f64() * (1.0 - cos_max);
            let a = rng.next_f64() * std::f64::consts::TAU;
            let s = (1.0 - z * z).max(0.0).sqrt();
            let (u, w) = axis.any_orthonormal();
            let dir = (axis * z + (u * a.cos() + w * a.sin()) * s).normalized();
            // the lamp's colour this way (spot cone, gel), without fall-off
            let probe = super::shade::light_colour_toward(obj, light, pos + dir);
            if probe.max_comp() < 1e-6 {
                return None;
            }
            let solid = std::f64::consts::TAU * (1.0 - cos_max);
            Some((Ray::new(pos, dir), probe * (solid / n as f64), 0.0, Some(i)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::presets::material;
    use crate::engine::scene::{Object, Scene};

    fn glass_ball_scene() -> Scene {
        // a glass ball (radius 1) high enough that the sun focuses just above the floor
        let objects = vec![
            Object::new("Floor", Shape::Plane).with_material(material("Plain white")),
            Object::new("Ball", Shape::Sphere).at(v3(0.0, 1.6, 0.0)).scaled(Vec3::splat(2.0)).with_material(material("Clear glass")),
        ];
        let sky = crate::engine::sky::Sky { sun_elevation: 90.0, ..crate::engine::sky::Sky::default() };
        Scene { camera: crate::engine::camera::Camera::default(), sky, objects, max_depth: 6, animation: Default::default() }
    }

    #[test]
    fn a_glass_ball_focuses_sunlight() {
        let scene = glass_ball_scene();
        let world = World::new(&scene);
        let pm = build(&world, 200_000, &AtomicBool::new(false)).expect("photons");
        assert!(pm.len() > 1000);
        let open = scene.sky.sun_light().max_comp();
        let focus = pm.irradiance(v3(0.0, 0.0, 0.0), Vec3::Y).max_comp();
        assert!(focus > open * 3.0, "focus {focus} open sun {open}");
        // far from the ball no photons land
        assert!(pm.irradiance(v3(5.0, 0.0, 5.0), Vec3::Y).max_comp() < 1e-9);
    }

    /// Development aid: glass, crystal and chrome in sunlight with caustics, saved to VF_POST_OUT.
    #[test]
    #[ignore]
    fn look_caustics() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let mut objects = vec![Object::new("Floor", Shape::Plane).with_material(material("Plain white"))];
        objects.push(Object::new("Glass", Shape::Sphere).at(v3(-3.5, 1.5, 0.0)).scaled(Vec3::splat(3.0)).with_material(material("Clear glass")));
        objects.push(Object::new("Crystal", Shape::Sphere).at(v3(0.5, 1.5, 0.0)).scaled(Vec3::splat(3.0)).with_material(material("Crystal")));
        objects.push(Object::new("Ring", Shape::Torus { minor: 0.12 }).at(v3(4.5, 0.25, 0.0)).scaled(v3(3.5, 0.5, 3.5)).with_material(material("Chrome")));
        let sky = crate::engine::sky::Sky { sun_elevation: 40.0, sun_azimuth: 200.0, ..crate::engine::sky::Sky::default() };
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 6.0, -10.0);
        camera.look_at(v3(0.5, 0.5, 1.0));
        if std::env::var("VF_TOP").is_ok() {
            camera.position = v3(0.5, 16.0, -1.0);
            camera.look_at(v3(0.5, 0.0, 1.5));
        }
        let scene = Scene { camera, sky, objects, max_depth: 8, animation: Default::default() };
        let (w, h) = (720, 400);
        let level: u32 = std::env::var("VF_CAUSTICS").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
        let fb = Framebuffer::new(w, h);
        let t = std::time::Instant::now();
        // VF_PATH = samples per pixel: path traced instead of classic
        let path = std::env::var("VF_PATH").ok().and_then(|s| s.parse().ok()).map(|samples| crate::engine::render::PathSettings { samples, ..Default::default() });
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: level, gi: 0, path, ..Default::default() }, &fb);
        println!("render {:.1}s", t.elapsed().as_secs_f64());
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        let name = if path.is_some() { format!("caustics-path-{level}.png") } else { format!("caustics-{level}.png") };
        image::save_buffer(out.join(name), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
