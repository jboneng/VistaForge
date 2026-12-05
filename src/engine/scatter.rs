//! Scatter: copies of objects spread over a surface (trees on a terrain, rocks on a beach),
//! each turned and sized a little differently, only where the altitude and slope suit.

use super::geometry::World;
use super::math::{v3, Ray, Rng, Vec3};
use super::scene::{Object, Scene};

#[derive(Clone, Debug, PartialEq)]
pub struct ScatterSettings {
    pub count: usize,
    pub seed: u32,
    /// Size of each copy, as a factor of the original: from `scale_min` to `scale_max`.
    pub scale_min: f64,
    pub scale_max: f64,
    /// Turn each copy to a random heading.
    pub random_turn: bool,
    /// Only where the surface's height is in this band (0 = its lowest, 1 = its highest).
    pub altitude: (f64, f64),
    /// Only where the surface is no steeper than this (degrees).
    pub max_slope: f64,
    /// Keep copies at least this far apart (world units, 0 = no limit).
    pub spacing: f64,
    /// Push each copy into the ground by this share of its height, so it sits in the
    /// surface on a slope instead of touching it at one corner.
    pub sink: f64,
    /// For an endless surface (the ground): the side of the square around the first
    /// original to spread over.
    pub area: f64,
    /// Rocks made in the Rock Lab come out as different stones of the same kind (up to
    /// `VARIED_ROCKS` shapes shared among the copies), not one stone copied.
    pub varied: bool,
}

impl Default for ScatterSettings {
    fn default() -> Self {
        ScatterSettings { count: 40, seed: 1, scale_min: 0.7, scale_max: 1.3, random_turn: true, altitude: (0.0, 1.0), max_slope: 35.0, spacing: 0.0, sink: 0.05, area: 200.0, varied: true }
    }
}

/// How many different stones varied rocks share out among the copies.
pub const VARIED_ROCKS: u32 = 24;

/// The result of a scatter: the new copies, and how many spots were found.
pub struct Scattered {
    pub copies: Vec<Object>,
    /// Fewer than asked when the filters leave too little room.
    pub wanted: usize,
}

/// Spread copies of `sources` (picked in turn at random) over the object `onto`.
pub fn scatter(scene: &Scene, sources: &[usize], onto: usize, s: &ScatterSettings) -> Result<Scattered, String> {
    let sources: Vec<usize> = sources.iter().copied().filter(|&i| i != onto && i < scene.objects.len()).collect();
    if sources.is_empty() {
        return Err("Select the object(s) to scatter first (not the surface itself)".into());
    }
    let target = scene.objects.get(onto).ok_or("Choose a surface to scatter onto")?;
    let world = World::new(scene);
    // where to look: the surface's box, or a square around the first original on the ground
    let (lo, hi) = match world.prepared(onto).and_then(|p| p.aabb) {
        Some(b) => (b.min, b.max),
        None => {
            let c = scene.objects[sources[0]].transform.position;
            let h = s.area.max(1.0) * 0.5;
            (v3(c.x - h, target.transform.position.y - 1.0, c.z - h), v3(c.x + h, target.transform.position.y + 1.0, c.z + h))
        }
    };
    let height = (hi.y - lo.y).max(1e-9);
    // how far each original reaches below its own position (its bottom), and its height
    let shape_of: Vec<(f64, f64)> = sources
        .iter()
        .map(|&i| {
            let o = &scene.objects[i];
            world.prepared(i).and_then(|p| p.aabb).map_or((o.transform.scale.y * 0.5, o.transform.scale.y), |b| (o.transform.position.y - b.min.y, b.max.y - b.min.y))
        })
        .collect();
    // varied rocks: for each original made in the Rock Lab, other stones of its kind, sized
    // to the same width (built only when needed, shared among the copies)
    let variants: Vec<Vec<(super::rock::Rock, super::scene::Shape, Vec3)>> = sources
        .iter()
        .map(|&i| {
            let o = &scene.objects[i];
            match (&o.rock, s.varied) {
                (Some(r), true) => {
                    let across = o.transform.scale.x.max(o.transform.scale.z);
                    (0..VARIED_ROCKS.min(s.count as u32).max(1))
                        .map(|k| {
                            let r = r.with_seed(r.seed.wrapping_add(1 + k).wrapping_mul(2_654_435_761) % 1_000_000 + 1);
                            let (mesh, extent) = super::rock::build(&r);
                            let scale = extent * (across / extent.x.max(extent.z).max(1e-9));
                            (r, super::scene::Shape::Mesh(std::sync::Arc::new(mesh)), scale)
                        })
                        .collect()
                }
                _ => Vec::new(),
            }
        })
        .collect();
    let mut rng = Rng::new((s.seed as u64).wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407));
    let cos_max = s.max_slope.clamp(0.0, 90.0).to_radians().cos();
    let (a0, a1) = (s.altitude.0.min(s.altitude.1), s.altitude.0.max(s.altitude.1));
    let mut placed: Vec<Vec3> = Vec::new();
    let mut copies = Vec::new();
    let tries = s.count * 40 + 100;
    for _ in 0..tries {
        if copies.len() >= s.count {
            break;
        }
        let (x, z) = (lo.x + rng.next_f64() * (hi.x - lo.x), lo.z + rng.next_f64() * (hi.z - lo.z));
        let ray = Ray::new(v3(x, hi.y + 1.0 + height * 0.01, z), -Vec3::Y);
        // the first surface straight down must be the target: nothing scattered under
        // another object
        let Some(hit) = world.nearest(&ray, 0.0, f64::INFINITY) else { continue };
        if hit.object != onto {
            continue;
        }
        let alt = (hit.point.y - lo.y) / height;
        let up = if hit.normal.y < 0.0 { -hit.normal } else { hit.normal };
        if alt < a0 - 1e-9 || alt > a1 + 1e-9 || up.y < cos_max - 1e-9 {
            continue;
        }
        if s.spacing > 0.0 && placed.iter().any(|p| (p.x - x).hypot(p.z - z) < s.spacing) {
            continue;
        }
        let k = (rng.next_u32() as usize) % sources.len();
        let mut o = scene.objects[sources[k]].clone();
        let (mut below, mut tall) = shape_of[k];
        if !variants[k].is_empty() {
            let (r, shape, scale) = &variants[k][(rng.next_u32() as usize) % variants[k].len()];
            o.shape = shape.clone();
            o.rock = Some(r.clone());
            o.transform.scale = *scale;
            // an upright stone fitted into its box: its bottom is half its height down
            (below, tall) = (scale.y * 0.5, scale.y);
        }
        let f = s.scale_min + rng.next_f64() * (s.scale_max - s.scale_min).max(0.0);
        o.transform.scale = o.transform.scale * f.max(0.01);
        if s.random_turn {
            o.transform.rotation.y = rng.next_f64() * 360.0 - 180.0;
        }
        o.transform.position = v3(x, hit.point.y + (below - s.sink.clamp(0.0, 1.0) * tall) * f, z);
        o.name = format!("{} {}", scene.objects[sources[k]].name, copies.len() + 1);
        // copies stand on their own, even when the original is part of a boolean group
        o.group = 0;
        o.assembly = 0;
        o.boolean = super::scene::Boolean::Neutral;
        o.hidden = false;
        placed.push(o.transform.position);
        copies.push(o);
    }
    Ok(Scattered { copies, wanted: s.count })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::scene::Shape;
    use crate::engine::terrain::{HeightField, TerrainStyle};

    fn scene() -> Scene {
        let mut s = crate::engine::presets::lake_scene();
        s.objects.clear();
        let hf = HeightField::generate(96, TerrainStyle::Mountains, 3);
        s.objects.push(Object::new("Terrain", Shape::Terrain(Box::new(hf))).at(v3(0.0, 0.0, 0.0)).scaled(v3(100.0, 30.0, 100.0)));
        s.objects.push(Object::new("Rock", Shape::Sphere).at(v3(0.0, 50.0, 0.0)).scaled(Vec3::splat(2.0)));
        s
    }

    #[test]
    fn copies_stand_on_the_terrain_within_the_filters() {
        let sc = scene();
        let s = ScatterSettings { count: 60, altitude: (0.1, 0.5), max_slope: 30.0, sink: 0.0, ..ScatterSettings::default() };
        let out = scatter(&sc, &[1], 0, &s).unwrap();
        assert_eq!(out.copies.len(), 60);
        let world = World::new(&sc);
        let b = world.prepared(0).unwrap().aabb.unwrap();
        for o in &out.copies {
            let p = o.transform.position;
            let ground = world.nearest(&Ray::new(v3(p.x, 1e3, p.z), -Vec3::Y), 0.0, f64::INFINITY).unwrap();
            assert_eq!(ground.object, 0);
            // a sphere's bottom is half its scale below its centre
            let bottom = p.y - o.transform.scale.y * 0.5;
            assert!((bottom - ground.point.y).abs() < 1e-3 * o.transform.scale.y.max(1.0) + 0.05, "{} floats or sinks: bottom {bottom}, ground {}", o.name, ground.point.y);
            let alt = (ground.point.y - b.min.y) / (b.max.y - b.min.y);
            assert!((0.09..=0.51).contains(&alt), "altitude {alt}");
            assert!(ground.normal.y.abs() >= 30f64.to_radians().cos() - 1e-6);
        }
    }

    #[test]
    fn spacing_keeps_copies_apart_and_the_same_seed_repeats() {
        let sc = scene();
        let s = ScatterSettings { count: 30, spacing: 8.0, ..ScatterSettings::default() };
        let a = scatter(&sc, &[1], 0, &s).unwrap().copies;
        let b = scatter(&sc, &[1], 0, &s).unwrap().copies;
        for (i, o) in a.iter().enumerate() {
            assert_eq!(o.transform.position, b[i].transform.position);
            for q in &a[i + 1..] {
                let d = (o.transform.position.x - q.transform.position.x).hypot(o.transform.position.z - q.transform.position.z);
                assert!(d >= 8.0 - 1e-9);
            }
        }
    }

    #[test]
    fn varied_rocks_are_different_stones_standing_on_the_ground() {
        use crate::engine::rock::{new_object, Rock, RockKind};
        let mut sc = scene();
        sc.objects[1] = new_object(Rock::preset(RockKind::Boulder), 2.0).at(v3(0.0, 50.0, 0.0));
        let s = ScatterSettings { count: 40, sink: 0.0, ..ScatterSettings::default() };
        let out = scatter(&sc, &[1], 0, &s).unwrap().copies;
        assert_eq!(out.len(), 40);
        let seeds: std::collections::HashSet<u32> = out.iter().map(|o| o.rock.as_ref().unwrap().seed).collect();
        assert!(seeds.len() >= 10, "only {} different stones", seeds.len());
        let world = World::new(&sc);
        for o in &out {
            let p = o.transform.position;
            let ground = world.nearest(&Ray::new(v3(p.x, 1e3, p.z), -Vec3::Y), 0.0, f64::INFINITY).unwrap();
            let bottom = p.y - o.transform.scale.y * 0.5;
            assert!((bottom - ground.point.y).abs() < 0.05, "{} floats or sinks", o.name);
            // as wide as the original, give or take the size range
            let across = o.transform.scale.x.max(o.transform.scale.z);
            assert!((2.0 * 0.69..=2.0 * 1.31).contains(&across), "{across}");
        }
        // switched off, every copy is the original stone
        let same = scatter(&sc, &[1], 0, &ScatterSettings { varied: false, ..s }).unwrap().copies;
        assert!(same.iter().all(|o| o.rock == sc.objects[1].rock));
    }

    /// Development aid: `VF_POST_OUT=dir cargo test scatter_look -- --ignored` renders a
    /// water-eroded terrain with pines up high and oaks lower down.
    #[test]
    #[ignore]
    fn scatter_look() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::tree::{new_object, Tree, TreeKind};
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let mut sc = crate::engine::presets::lake_scene();
        sc.objects.retain(|o| matches!(o.shape, Shape::Plane));
        let mut hf = HeightField::generate(256, TerrainStyle::Mountains, 21);
        hf.erode_water(1.0, 4);
        hf.erode_water(1.0, 5);
        hf.normalize();
        let cam = sc.camera.position;
        let f = sc.camera.forward();
        let fwd = v3(f.x, 0.0, f.z).normalized();
        let c = cam + fwd * 130.0;
        let t = sc.objects.len();
        sc.objects.push(Object::new("Terrain", Shape::Terrain(Box::new(hf))).at(v3(c.x, -2.0, c.z)).scaled(v3(160.0, 45.0, 160.0)));
        let pine = sc.objects.len();
        sc.objects.push(new_object(Tree::preset(TreeKind::Pine), 6.0).at(v3(0.0, 200.0, 0.0)));
        let oak = sc.objects.len();
        sc.objects.push(new_object(Tree::preset(TreeKind::Oak), 5.0).at(v3(0.0, 220.0, 0.0)));
        let t0 = std::time::Instant::now();
        let pines = scatter(&sc, &[pine], t, &ScatterSettings { count: 500, altitude: (0.3, 0.75), max_slope: 40.0, seed: 3, ..ScatterSettings::default() }).unwrap();
        let oaks = scatter(&sc, &[oak], t, &ScatterSettings { count: 250, altitude: (0.08, 0.35), max_slope: 25.0, seed: 4, ..ScatterSettings::default() }).unwrap();
        println!("scattered {} + {} in {:.2} s", pines.copies.len(), oaks.copies.len(), t0.elapsed().as_secs_f64());
        sc.objects.truncate(pine);
        sc.objects.extend(pines.copies);
        sc.objects.extend(oaks.copies);
        sc.camera.position = cam + v3(0.0, 25.0, 0.0);
        sc.camera.look_at(c + v3(0.0, 10.0, 0.0));
        let (w, h) = (800, 450);
        let fb = Framebuffer::new(w, h);
        let t1 = std::time::Instant::now();
        render(&sc, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        println!("rendered in {:.2} s", t1.elapsed().as_secs_f64());
        image::save_buffer(dir.join("scatter.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
