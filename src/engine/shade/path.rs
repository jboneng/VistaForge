//! Path tracing: the second global illumination method, next to the classic final gather.
//!
//! Each sample follows one path from the camera. At every surface it meets, the light that
//! comes straight from the sun and the lamps is added (as the classic renderer lights it,
//! with one shadow ray spread over the light's size), and then one way on is picked at
//! random among what the material does (diffuse, glossy, mirror, glass), weighted by how much
//! each passes on. Averaged over many samples this gives light bouncing any number of times,
//! glossy reflections of other surfaces, soft shadows and depth of field from the same rays.
//!
//! The units follow the classic renderer's, so a path-traced picture keeps the scene's look:
//! a lamp of colour L lights a white surface facing it with L, and the sky lights things by
//! the same share the classic gather gives it.

use super::{band_ior, direct_light, is_closed, medium_at, surface, thin_film, through_medium, march_volume, tangents, hemisphere, Sample, GI_SKY, RAY_EPS};
use crate::engine::geometry::World;
use crate::engine::image_map;
use crate::engine::math::{Ray, Rng, Vec3};

/// The brightest a single sample may be (each channel): rare very bright paths ("fireflies")
/// would otherwise leave white specks that take thousands of samples to average away.
pub const SAMPLE_CAP: f64 = 8.0;
/// Bounces before Russian roulette may end a path that carries little light.
const ROULETTE_AFTER: u32 = 3;

/// What a ray's way through the air (or a medium) does to the light coming back along it:
/// `light * a + b`. Fog, haze and water mix towards a colour, so both parts are found by
/// sending black and white through.
fn affine(f: impl Fn(Vec3) -> Vec3) -> (Vec3, Vec3) {
    let b = f(Vec3::ZERO);
    (f(Vec3::ONE) - b, b)
}

/// The ways on a path can take from a surface, and how much each passes on.
enum Lobe {
    Diffuse,
    Glossy,
    Mirror,
    Glass,
}

/// One sample of the picture along `ray` from the camera, by path tracing.
pub fn trace_path(world: &World, ray: Ray, rng: &mut Rng) -> Sample {
    let p = world.path.unwrap_or_default();
    let sky = &world.scene.sky;
    let mut ray = ray;
    let mut medium = medium_at(world, ray.origin);
    let mut light = Vec3::ZERO;
    let mut through = Vec3::ONE;
    let mut id = 255u8;
    // whether the path has bounced diffusely or glossily yet (after that the sky lights as it
    // does in the classic gather), and the environment picture of the last mirror, if any
    let mut scattered = false;
    let mut env = None;
    // where along the ray to look from, and an object to leave out (a volume just passed)
    let (mut from, mut skip) = (0.0, None::<usize>);
    if world.beams {
        light += super::beams(world, &ray, rng);
    }
    for bounce in 0..p.bounces.max(1) {
        let found = match skip.take() {
            Some(o) => world.nearest_except(&ray, from, f64::INFINITY, &|i| i == o),
            None => world.nearest(&ray, from, f64::INFINITY),
        };
        let Some(hit) = found else {
            let c = match env.take() {
                Some(e) => image_map::environment(e, ray.dir).unwrap_or_else(|| sky.color(&ray)),
                None => sky.color(&ray),
            };
            let c = if scattered { v3min(c * GI_SKY, 1.0) } else { c };
            let c = match medium {
                Some(m) => through_medium(world, m, c, 1e9),
                None => c,
            };
            light += through.mul_elem(c);
            break;
        };
        if bounce == 0 {
            id = ((hit.object % 254) + 1) as u8;
        }
        let m = world.material(&hit);
        if let Some(vol) = m.volume.as_ref() {
            // light from the mass itself (lit as the classic renderer lights it, the air in
            // front of it included), then on behind it with what still shows through
            if let Some((c, trans, next, obj)) = march_volume(world, &ray, from, &hit, vol, medium, rng) {
                light += through.mul_elem(c);
                if trans <= 0.0 {
                    break;
                }
                through = through * trans;
                (from, skip) = (next, Some(obj));
                continue;
            }
        }
        // what lies between: fog and haze in the air, colour in glass and water
        let (a, b) = match medium {
            Some(m) => affine(|c| through_medium(world, m, c, hit.t)),
            None => affine(|c| sky.apply_atmosphere(c, &ray, hit.t)),
        };
        light += through.mul_elem(b);
        through = through.mul_elem(a);
        let mut s = surface(world, &hit);
        let view = -ray.dir;
        let outward = hit.normal;
        let ng = if outward.dot(view) < 0.0 { -outward } else { outward };
        if s.normal.dot(ng) < 0.0 {
            s.normal = -s.normal;
        }
        let n = s.normal;
        let reflect_amt = if s.fresnel && s.reflection > 0.0 {
            let c = view.dot(n).abs().clamp(0.0, 1.0);
            s.reflection + (1.0 - s.reflection) * (1.0 - c).powi(5)
        } else {
            s.reflection
        };
        let film = if m.iridescence > 0.0 {
            let swirl = 1.0 + 0.3 * (crate::engine::noise::value3(hit.point * 0.45) * 2.0 - 1.0);
            let t = thin_film(m.film * swirl, view.dot(n).abs());
            let k = m.iridescence.clamp(0.0, 1.0);
            s.spec_rgb = s.spec_rgb.mul_elem(Vec3::ONE.lerp(t, k));
            s.diffuse_rgb = s.diffuse_rgb.lerp(s.diffuse_rgb.mul_elem(t) * 1.4, k * 0.6);
            Vec3::ONE.lerp(t, k)
        } else {
            Vec3::ONE
        };
        // straight from the sun and the lamps, its glow, and the flat fill the Ambient
        // setting brings back
        let mut here = direct_light(world, &hit, &s, view, ng, rng, false);
        // caustics: light from the sun and lamps focused by glass and water or thrown by
        // mirrors. A path from the camera cannot find it (its shadow rays stop at bending
        // glass when there is a caustics map, and never bend towards the light), so it comes
        // from the photons, as in the classic renderer. Only where the camera sees it, straight
        // or through mirrors and glass, as there too: the light caustics bounce on is faint,
        // and looking it up at every bounce would make the render several times slower
        if let (Some(pm), false) = (&world.photons, scattered) {
            if s.diffuse > 0.0 {
                here += pm.irradiance(hit.point, ng).mul_elem(s.diffuse_rgb) * s.diffuse;
            }
        }
        if s.fresnel {
            here = here * (1.0 - reflect_amt);
        }
        here += s.emission + sky.ambient().mul_elem(s.ambient_rgb) * (s.ambient * p.ambient);
        light += through.mul_elem(here);

        // the ways on, and how much each passes on
        let opaque = 1.0 - s.transparency.clamp(0.0, 1.0);
        let keep = if s.fresnel { 1.0 - reflect_amt } else { 1.0 };
        let diffuse = s.diffuse_rgb * (s.diffuse.max(0.0) * opaque * keep);
        let exponent = s.exponent.max(1.0);
        let glossy = if s.specular > 0.0 {
            let c = if s.metallic > 0.0 { (Vec3::ONE - (Vec3::ONE - s.diffuse_rgb) * (n.dot(view).abs() * s.metallic)) * s.specular } else { Vec3::splat(s.specular) };
            // a Phong highlight of this exponent, as light reflected from all round
            s.spec_rgb.mul_elem(c) * (2.0 / (exponent + 1.0) * keep)
        } else {
            Vec3::ZERO
        };
        let tint = if s.metallic > 0.0 { Vec3::ONE.lerp(s.diffuse_rgb, s.metallic) } else { Vec3::ONE }.mul_elem(film);
        let mirror = tint * reflect_amt;
        let glass = s.transmit_rgb * s.transparency.max(0.0);
        let lobes = [(Lobe::Diffuse, diffuse), (Lobe::Glossy, glossy), (Lobe::Mirror, mirror), (Lobe::Glass, glass)];
        let weights: Vec<f64> = lobes.iter().map(|(_, w)| w.max_comp().max(0.0)).collect();
        let total: f64 = weights.iter().sum();
        if total < 1e-6 {
            break;
        }
        // (Bryce's amounts may add up to more than 1: as in the classic renderer, they all count)
        let mut pick = rng.next_f64() * total;
        let mut k = 0;
        while k < 3 && pick >= weights[k] {
            pick -= weights[k];
            k += 1;
        }
        let chance = weights[k] / total;
        through = through.mul_elem(lobes[k].1) / chance.max(1e-9);
        let dir = match lobes[k].0 {
            Lobe::Diffuse => {
                let (t, b) = tangents(n);
                scattered = true;
                hemisphere(n, t, b, rng.next_f64(), rng.next_f64())
            }
            Lobe::Glossy => {
                // around the mirror direction, as tight as the highlight
                let r = ray.dir.reflect(n).normalized();
                let (t, b) = tangents(r);
                let cos = rng.next_f64().powf(1.0 / (exponent + 1.0));
                let sin = (1.0 - cos * cos).max(0.0).sqrt();
                let phi = std::f64::consts::TAU * rng.next_f64();
                scattered = true;
                (t * (sin * phi.cos()) + b * (sin * phi.sin()) + r * cos).normalized()
            }
            Lobe::Mirror => {
                let mut r = ray.dir.reflect(n);
                if r.dot(ng) < 0.0 {
                    r = ray.dir.reflect(ng);
                }
                env = m.maps.environment.as_ref();
                r.normalized()
            }
            Lobe::Glass => {
                let closed = is_closed(&world.object(&hit).shape);
                let entering = ray.dir.dot(outward) < 0.0;
                let n_cur = match medium {
                    Some(mm) => band_ior(&world.scene.objects[mm].material, world.scene.objects[mm].material.refraction, None),
                    None => 1.0,
                };
                let (n_next, next) = if !closed {
                    (n_cur, medium)
                } else if entering {
                    (band_ior(m, s.ior, None), Some(hit.object))
                } else {
                    (1.0, None)
                };
                medium = next;
                let eta = n_cur / n_next;
                let d = if (eta - 1.0).abs() > 1e-9 { ray.dir.refract(n, eta).unwrap_or(ray.dir) } else { ray.dir };
                d.normalized()
            }
        };
        if !matches!(lobes[k].0, Lobe::Glass) && dir.dot(ng) <= 0.0 {
            break;
        }
        if !matches!(lobes[k].0, Lobe::Mirror) {
            env = None;
        }
        // Russian roulette: a path carrying little light ends now and then, the ones that go
        // on carrying more to make up for it
        if bounce >= ROULETTE_AFTER {
            let q = through.max_comp().min(0.95);
            if q <= 0.0 || rng.next_f64() >= q {
                break;
            }
            through = through / q;
        }
        ray = Ray::new(hit.point, dir);
        from = RAY_EPS;
    }
    let c = light;
    Sample { color: Vec3 { x: c.x.clamp(0.0, SAMPLE_CAP), y: c.y.clamp(0.0, SAMPLE_CAP), z: c.z.clamp(0.0, SAMPLE_CAP) }, object_id: id }
}

fn v3min(c: Vec3, m: f64) -> Vec3 {
    Vec3 { x: c.x.min(m), y: c.y.min(m), z: c.z.min(m) }
}

#[cfg(test)]
mod tests {
    use crate::engine::math::{v3, Vec3};
    use crate::engine::render::{render, Framebuffer, PathSettings, RenderSettings};
    use crate::engine::scene::{Material, Object, Scene, Shape};

    fn pixel(fb: &Framebuffer, x: u32, y: u32) -> Vec3 {
        let p = fb.get(x, y);
        v3(((p >> 16) & 255) as f64, ((p >> 8) & 255) as f64, (p & 255) as f64) / 255.0
    }

    fn mean(fb: &Framebuffer, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> Vec3 {
        let n = (xs.len() * ys.len()) as f64;
        let mut sum = Vec3::ZERO;
        for y in ys {
            for x in xs.clone() {
                sum += pixel(fb, x, y);
            }
        }
        sum / n
    }

    fn path(samples: u32) -> RenderSettings {
        RenderSettings { width: 48, height: 48, path: Some(PathSettings { samples, ..PathSettings::default() }), ..RenderSettings::default() }
    }

    #[test]
    fn a_ball_under_an_even_sky_takes_the_sky_light_its_colour_lets_through() {
        // the "white furnace": no sun, no lamps, no ambient, a sky the same everywhere
        let ball = Material { diffuse_color: Vec3::ONE, ambient_color: Vec3::ONE, diffuse: 0.8, ambient: 0.0, specular: 0.0, ..Material::default() };
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 0.0, -6.0);
        camera.look_at(Vec3::ZERO);
        let sky = crate::engine::sky::Sky { atmosphere: false, flat_color: Vec3::splat(0.5), sun_intensity: 0.0, ambient_intensity: 0.0, ..crate::engine::sky::Sky::default() };
        let s = Scene { camera, sky, objects: vec![Object::new("Ball", Shape::Sphere).scaled(Vec3::splat(4.0)).with_material(ball)], max_depth: 4, animation: Default::default() };
        let fb = Framebuffer::new(48, 48);
        render(&s, path(128), &fb);
        // every way off the ball sees the sky, which lights things by the classic gather's share
        let want = 0.8 * super::GI_SKY * 0.5;
        let got = mean(&fb, 20..28, 20..28);
        assert!((got.x - want).abs() < 0.03 * want.max(0.1) + 0.01, "ball {got:?}, want {want}");
        assert!((got.x - got.z).abs() < 0.01);
        // the sky round it shows as it is
        assert!((pixel(&fb, 1, 1).x - 0.5).abs() < 0.01);
        // the same samples whatever the threads do
        let again = Framebuffer::new(48, 48);
        render(&s, path(128), &again);
        assert!((0..48 * 48).all(|k| fb.pixels[k].load(std::sync::atomic::Ordering::Relaxed) == again.pixels[k].load(std::sync::atomic::Ordering::Relaxed)));
    }

    #[test]
    fn paths_carry_colour_from_wall_to_floor_and_fill_the_shadows() {
        let white = Material { diffuse_color: Vec3::splat(0.7), ambient_color: Vec3::splat(0.7), diffuse: 0.8, ambient: 0.2, ..Material::default() };
        let red = Material { diffuse_color: v3(0.9, 0.05, 0.05), ambient_color: v3(0.9, 0.05, 0.05), diffuse: 0.9, ambient: 0.2, ..Material::default() };
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 12.0, -0.01);
        camera.look_at(Vec3::ZERO);
        let sky = crate::engine::sky::Sky { sun_azimuth: 270.0, sun_elevation: 50.0, haze: 0.0, cloud_shadows: false, ..crate::engine::sky::Sky::default() };
        let objects = vec![Object::new("Floor", Shape::Plane).with_material(white), Object::new("Wall", Shape::Cube).at(v3(3.0, 4.0, 0.0)).scaled(v3(0.5, 4.0, 8.0)).with_material(red)];
        let s = Scene { camera, sky, objects, max_depth: 4, animation: Default::default() };
        let floor = |settings: RenderSettings| {
            let fb = Framebuffer::new(48, 48);
            render(&s, settings, &fb);
            mean(&fb, 29..32, 20..28)
        };
        let off = floor(RenderSettings { width: 48, height: 48, antialias: false, ..RenderSettings::default() });
        let on = floor(path(64));
        // the floor by the red wall turns redder than it is without bounced light
        assert!(on.x / on.y.max(1e-3) > off.x / off.y.max(1e-3) * 1.1, "off {off:?} path {on:?}");
    }

    #[test]
    fn path_tracing_shows_the_caustics_a_glass_ball_focuses() {
        // a glass ball (radius 1) high enough that the overhead sun focuses just above the floor,
        // seen from low down so the view of the spot passes under the ball
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 2.0, -8.0);
        camera.fov = 6.0;
        camera.look_at(Vec3::ZERO);
        let sky = crate::engine::sky::Sky { sun_elevation: 90.0, haze: 0.0, cloud_shadows: false, ..crate::engine::sky::Sky::default() };
        let objects = vec![
            Object::new("Floor", Shape::Plane).with_material(crate::engine::presets::material("Plain white")),
            Object::new("Ball", Shape::Sphere).at(v3(0.0, 1.6, 0.0)).scaled(Vec3::splat(2.0)).with_material(crate::engine::presets::material("Clear glass")),
        ];
        let s = Scene { camera, sky, objects, max_depth: 6, animation: Default::default() };
        // the ball's shadow seen close up: (its middle, its rim)
        let spot = |settings: RenderSettings| {
            let fb = Framebuffer::new(64, 64);
            render(&s, RenderSettings { width: 64, height: 64, ..settings }, &fb);
            (mean(&fb, 28..36, 30..34).y, mean(&fb, 28..36, 19..23).y)
        };
        let off = spot(path(32));
        let on = spot(RenderSettings { caustics: 1, ..path(32) });
        let classic = spot(RenderSettings { caustics: 1, antialias: false, ..RenderSettings::default() });
        // without caustics the glass only dims the sunlight a little, evenly; with them it is
        // gathered into a bright middle, leaving the rim dark, as in a classic render
        assert!(on.0 > off.0 + 0.05 && on.1 < off.1 * 0.7, "caustics off {off:?}, on {on:?}");
        assert!(on.0 > 0.9 && classic.0 > 0.9, "middles: path {on:?}, classic {classic:?}");
        assert!((on.1 - classic.1).abs() < 0.35 * classic.1.max(0.1), "rims: path {on:?}, classic {classic:?}");
    }
}
