//! Development aid: the scenes and renders behind the README's animation and metaball
//! pictures. Run with `cargo test readme_shots -- --ignored --nocapture`, with VF_SHOTS set to
//! an output folder and VF_CAMERA_MODEL / VF_TOTEM_MODEL to the two models' files (the
//! models are not part of Vista Forge). VF_FULL=1 renders the full-size pictures and the
//! animations; without it, small quick previews.

#![cfg(test)]

use crate::engine::animation::{self as anim, Key};
use crate::engine::blob::{self, Blob};
use crate::engine::math::{v3, Vec3};
use crate::engine::path::{Facing, Follow, MotionPath, PathPoint};
use crate::engine::presets;
use crate::engine::render::{Framebuffer, RenderSettings, Sampling};
use crate::engine::scene::{Light, LightKind, Material, Object, Scene, Shape};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn out() -> PathBuf {
    let p = PathBuf::from(std::env::var("VF_SHOTS").expect("VF_SHOTS"));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn full() -> bool {
    std::env::var("VF_FULL").is_ok()
}

fn model(var: &str, size: f64) -> Object {
    let p = std::env::var(var).unwrap_or_else(|_| panic!("{var}"));
    crate::engine::obj::import_any(std::path::Path::new(&p), size, false).expect("import").object
}

fn render(scene: &Scene, name: &str, (w, h): (u32, u32), sampling: Sampling, soft: u32, caustics: u32) {
    let (w, h) = if full() { (w, h) } else { (w / 3, h / 3) };
    let fb = Framebuffer::new(w, h);
    let t = std::time::Instant::now();
    crate::engine::render::render(scene, RenderSettings { width: w, height: h, sampling, antialias: true, soft_shadows: soft, caustics }, &fb);
    image::save_buffer(out().join(name), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    println!("{name}: {w} x {h} in {:.1} s", t.elapsed().as_secs_f64());
}

/// Render an animation to frames and a GIF in `out()/<name>/`.
fn render_gif(scene: &Scene, name: &str, (w, h): (u32, u32), gif_width: u32) {
    let (w, h) = if full() { (w, h) } else { (w / 2, h / 2) };
    let o = anim::Output {
        folder: out().join(name),
        name: name.into(),
        first: 0,
        last: scene.animation.frames() - 1,
        settings: RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0 },
        skip_existing: false,
        gif_width: gif_width.min(w),
        mp4: false,
    };
    let t = std::time::Instant::now();
    let p = anim::render_animation(scene.clone(), o, Arc::new(AtomicBool::new(false)));
    while !p.lock().unwrap().finished {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let g = p.lock().unwrap();
    println!("{name}: {} frames in {:.0} s {:?} {:?}", g.done, t.elapsed().as_secs_f64(), g.messages, g.outputs);
}

fn light(name: &str, at: Vec3, color: Vec3, intensity: f64, range: f64) -> Object {
    let mut o = Object::new(name, Shape::Sphere).at(at);
    o.light = Some(Light { kind: LightKind::Point, color, intensity, falloff: 2, range, edge: 1.0, cast_shadows: false, visible: false, beam: 0.0, size: 1.0, gel: None });
    o
}

/// A melting metaball of radius `r` at `at`.
fn ball(name: &str, at: Vec3, r: f64, m: Material) -> Object {
    let mut o = blob::new_object(Blob::ball(), r * 2.0);
    o.name = name.into();
    o.transform.position = at;
    o.material = m;
    o
}

// ---------- Tiki Cove: the animation showcase ----------

/// Height of the sand island at (x, z): a flattened dome.
fn island_y(x: f64, z: f64) -> f64 {
    let q = 1.0 - (x / 34.0).powi(2) - (z / 30.0).powi(2);
    -1.2 + 3.0 * q.max(0.0).sqrt()
}

pub fn tiki_cove() -> Scene {
    let mut objects = Vec::new();
    let mut water = presets::create_object("Water Plane", 0);
    water.transform.position.y = 0.0;
    water.waves = crate::engine::waves::Waves::preset("Breeze");
    objects.push(water);
    objects.push(Object::new("Island", Shape::Sphere).at(v3(0.0, -1.2, 0.0)).scaled(v3(34.0, 3.0, 30.0)).with_material(presets::material("Desert sand")));
    let mut totem = model("VF_TOTEM_MODEL", 12.0);
    totem.name = "Tiki totem".into();
    totem.transform.position = v3(0.0, island_y(0.0, 0.0) - 0.2 + 6.0, 0.0);
    totem.transform.rotation.y = 180.0;
    objects.push(totem);
    // palms round the island
    for (k, (x, z, h)) in [(-20.0, 10.0, 15.0), (-14.0, 18.0, 12.0), (19.0, 14.0, 16.0), (24.0, -4.0, 13.0), (-25.0, -8.0, 14.0)].into_iter().enumerate() {
        objects.push(presets::palm_tree(&format!("Palm {}", k + 1), k as u32 * 7 + 3, h).at(v3(x, island_y(x, z) - 0.3 + h * 0.5, z)).rotated(v3(0.0, k as f64 * 61.0, 0.0)));
    }
    // tiki torches round the totem: a pole, a glowing flame and its light
    for k in 0..4 {
        let a = (k as f64 + 0.5) * std::f64::consts::FRAC_PI_2;
        let (x, z) = (a.sin() * 7.5, a.cos() * 7.5);
        let g = island_y(x, z);
        objects.push(Object::new(&format!("Torch {}", k + 1), Shape::Cylinder).at(v3(x, g + 1.6, z)).scaled(v3(0.18, 1.8, 0.18)).with_material(presets::material("Polished wood")));
        let flame = Material { diffuse_color: v3(1.0, 0.55, 0.15), ambient_color: v3(1.0, 0.55, 0.15), glow_color: v3(1.0, 0.5, 0.12), glow: 2.2, cast_shadows: false, ..Material::default() };
        objects.push(Object::new(&format!("Flame {}", k + 1), Shape::Sphere).at(v3(x, g + 3.7, z)).scaled(v3(0.35, 0.6, 0.35)).with_material(flame));
        objects.push(light(&format!("Torch light {}", k + 1), v3(x, g + 4.4, z), v3(1.0, 0.55, 0.2), 0.5, 4.0));
    }
    let mut cam = model("VF_CAMERA_MODEL", 3.2);
    cam.name = "Retro camera".into();
    objects.push(cam);
    let mut sky = presets::sky_library().into_iter().find(|(n, _)| *n == "Golden sunset").map(|(_, s)| s).unwrap_or_default();
    sky.cumulus.enabled = true;
    sky.cover = 0.32;
    sky.sun_azimuth = 35.0;
    sky.sun_elevation = 7.0;
    sky.haze = sky.haze.min(0.12);
    sky.fog_amount = 0.0;
    let mut camera = crate::engine::camera::Camera::default();
    camera.fov = 50.0;
    camera.position = v3(-30.0, 8.0, -34.0);
    camera.look_at(v3(0.0, 7.0, 0.0));
    let mut s = Scene { camera, sky, objects, max_depth: 5, animation: Default::default() };

    // the animation: 6 seconds; the retro camera circles the totem filming it, bobbing and
    // rolling as it goes; the scene's camera flies past, keeping the totem in view
    let a = &mut s.animation;
    a.length = 6.0;
    a.fps = 24.0;
    a.wind = 8.0;
    a.wind_direction = 70.0;
    let mut orbit = MotionPath::preset("Circle", v3(0.0, 8.5, 0.0), 13.0).unwrap();
    orbit.id = 1;
    orbit.name = "Camera orbit".into();
    let fly = |x: f64, y: f64, z: f64| PathPoint::new(v3(x, y, z));
    let flyover = MotionPath { id: 2, name: "Fly-over".into(), points: vec![fly(-44.0, 7.0, -36.0), fly(-18.0, 13.0, -34.0), fly(10.0, 15.0, -32.0), fly(36.0, 8.0, -20.0)], closed: false, color: None };
    a.paths = vec![orbit, flyover];
    let anim_now = s.animation.clone();
    let i = s.objects.iter().position(|o| o.name == "Retro camera").unwrap();
    anim::attach_object(&anim_now, &mut s.objects[i], Follow { path: 1, start: 0.0, end: 6.0, facing: Facing::Turn, ease: false, look_at: None, speed: None });
    // its own keys: the lens turned in toward the totem, a bob and a roll on the way round
    let t = |x: f64, y: f64, z: f64, rz: f64| crate::engine::scene::Transform { position: v3(x, y, z), rotation: v3(0.0, -90.0, rz), scale: s.objects[i].transform.scale };
    s.objects[i].keys = vec![
        Key { time: 0.0, value: t(0.0, 0.0, 0.0, 0.0), linear: false },
        Key { time: 1.5, value: t(0.0, 2.2, 0.0, -12.0), linear: false },
        Key { time: 3.0, value: t(0.0, -1.0, 0.0, 18.0), linear: false },
        Key { time: 4.5, value: t(0.0, 2.0, 0.0, -10.0), linear: false },
        Key { time: 6.0, value: t(0.0, 0.0, 0.0, 0.0), linear: false },
    ];
    anim::attach_camera(&mut s, Follow { path: 2, start: 0.0, end: 6.0, facing: Facing::TurnTilt, ease: true, look_at: Some("Tiki totem".into()), speed: None });
    anim::apply_keys(&mut s, 0.0);
    s
}

#[test]
#[ignore]
fn readme_shots_cove() {
    let s = tiki_cove();
    crate::engine::scene_file::save(&out().join("tiki-cove.vfscene"), &s, &crate::engine::scene_file::Document { width: 1280, height: 720, ..Default::default() }).unwrap();
    let mid = anim::scene_at(&s, 2.2);
    render(&mid, "tiki-cove.png", (1920, 1080), Sampling::Grid(2), if full() { 8 } else { 0 }, 0);
    if std::env::var("VF_GIF").is_ok() {
        let mut g = s.clone();
        g.animation.fps = 15.0;
        render_gif(&g, "tiki-cove-anim", (640, 360), 480);
    }
}

// ---------- metaballs ----------

/// Liquid chrome melting over the synthwave grid, the striped sun behind.
pub fn liquid_chrome() -> Scene {
    let mut s = presets::default_scene();
    let centre = s.objects.iter().find(|o| o.name == "Chrome sphere").map_or(v3(0.0, 4.0, 0.0), |o| o.transform.position);
    s.objects.retain(|o| !matches!(o.name.as_str(), "Chrome sphere" | "Neon ring" | "Chrome pyramid"));
    let chrome = presets::material("Chrome");
    let c = v3(centre.x, 5.2, centre.z);
    for (k, (dx, dy, dz, r)) in [(0.0, 0.0, 0.0, 3.0), (3.4, 1.4, -0.8, 1.8), (-3.2, 2.0, 0.6, 1.6), (1.0, 4.0, 0.2, 1.3), (-1.8, -2.2, -1.0, 1.4), (4.8, -1.4, 0.8, 1.0), (-4.6, -0.4, -1.6, 0.9), (0.6, 6.0, -0.4, 0.6)].into_iter().enumerate() {
        s.objects.push(ball(&format!("Metaball {}", k + 1), c + v3(dx, dy, dz), r, chrome.clone()));
    }
    // two drops falling away
    s.objects.push(ball("Drop 1", c + v3(2.6, -4.3, -0.6), 0.6, chrome.clone()));
    s.objects.push(ball("Drop 2", c + v3(2.9, -5.8, -0.7), 0.4, chrome.clone()));
    s.camera.position = c + v3(-4.0, 1.0, -19.0);
    s.camera.fov = 48.0;
    s.camera.look_at(c + v3(0.0, 1.8, 0.0));
    s
}

/// Crystal and coloured glass metaballs melting on the classic lake scene's pedestal, the
/// mountains bent in them.
pub fn glass_metaballs() -> Scene {
    let mut s = presets::lake_scene();
    let top = s.objects.iter().find(|o| o.name == "Mirror ball").map_or(v3(5.0, 7.5, -6.0), |o| o.transform.position);
    s.objects.retain(|o| !matches!(o.name.as_str(), "Mirror ball" | "Glass torus"));
    let glass = |c: Vec3| Material { diffuse_color: c, ambient_color: c, transparent_color: c, diffuse: 0.08, ambient: 0.05, specular: 1.0, specular_exponent: 300.0, transparency: 0.9, reflection: 0.1, refraction: 1.5, dispersion: 0.025, fresnel: true, ..Material::default() };
    let parts = [
        (v3(0.0, 0.0, 0.0), 2.6, presets::material("Crystal")),
        (v3(2.6, 1.6, -0.4), 1.5, glass(v3(1.0, 0.45, 0.75))),
        (v3(-2.5, 1.1, 0.3), 1.6, glass(v3(0.45, 0.8, 1.0))),
        (v3(0.6, 3.4, 0.2), 1.3, glass(v3(0.95, 0.85, 0.35))),
        (v3(-1.2, 3.0, -1.0), 1.0, presets::material("Chrome")),
        (v3(3.6, -0.8, 0.6), 1.0, glass(v3(0.6, 1.0, 0.6))),
    ];
    let c = top + v3(0.0, -1.0, 0.0);
    for (k, (at, r, m)) in parts.into_iter().enumerate() {
        s.objects.push(ball(&format!("Glass metaball {}", k + 1), c + at, r, m));
    }
    s.camera.position = c + v3(-7.0, 1.8, -20.0);
    s.camera.fov = 46.0;
    s.camera.look_at(c + v3(0.0, 0.8, 0.0));
    s
}

/// Chrome metaballs circling each other, melting together and tearing apart, over the grid.
pub fn melting_dance() -> Scene {
    let mut s = presets::default_scene();
    let centre = s.objects.iter().find(|o| o.name == "Chrome sphere").map_or(v3(0.0, 4.0, 0.0), |o| o.transform.position);
    s.objects.retain(|o| !matches!(o.name.as_str(), "Chrome sphere" | "Neon ring" | "Chrome pyramid"));
    let c = v3(centre.x, 5.0, centre.z);
    let chrome = presets::material("Chrome");
    s.objects.push(ball("Heart", c, 2.2, chrome.clone()));
    s.animation.length = 4.0;
    s.animation.fps = 15.0;
    // two rings of riders, one each way round, meeting and parting in front of the heart
    let mut paths = Vec::new();
    for (id, tilt, reverse) in [(1u32, 0.0, false), (2, 25.0, true)] {
        let mut p = MotionPath::preset("Figure eight", c, 5.5).unwrap();
        p.id = id;
        if reverse {
            p.points.reverse();
        }
        // tilt the ring about the x axis through the centre
        let m = crate::engine::math::Mat3::rot_x(f64::to_radians(tilt));
        for q in &mut p.points {
            q.at = c + m.mul_vec(q.at - c);
        }
        paths.push(p);
    }
    s.animation.paths = paths;
    let a = s.animation.clone();
    for (k, (path, r)) in [(1u32, 1.5), (2, 1.3)].into_iter().enumerate() {
        let mut o = ball(&format!("Rider {}", k + 1), c, r, chrome.clone());
        anim::attach_object(&a, &mut o, Follow { path, start: 0.0, end: 4.0, facing: Facing::Keep, ease: false, look_at: None, speed: None });
        s.objects.push(o);
    }
    // a drop bobbing through the heart, keyed
    let mut drop = ball("Drop", c + v3(0.0, 5.5, 0.0), 0.9, chrome.clone());
    let tr = |y: f64| crate::engine::scene::Transform { position: c + v3(0.0, y, 0.0), ..drop.transform.clone() };
    drop.keys = vec![Key { time: 0.0, value: tr(5.4), linear: false }, Key { time: 2.0, value: tr(1.6), linear: false }, Key { time: 4.0, value: tr(5.4), linear: false }];
    s.objects.push(drop);
    s.camera.position = c + v3(-3.0, 3.0, -20.0);
    s.camera.fov = 50.0;
    s.camera.look_at(c + v3(0.0, 0.6, 0.0));
    anim::apply_keys(&mut s, 0.0);
    s
}

#[test]
#[ignore]
fn readme_shots_metaballs() {
    render(&liquid_chrome(), "liquid-chrome.png", (1920, 1080), Sampling::Grid(2), 0, 0);
    render(&glass_metaballs(), "glass-metaballs.png", (1920, 1080), Sampling::Grid(2), 0, if full() { 2 } else { 1 });
    let d = melting_dance();
    for t in [0.0, 0.5, 1.0, 1.5] {
        render(&anim::scene_at(&d, t), &format!("melting-dance-{t}.png"), (1280, 720), Sampling::One, 0, 0);
    }
    if std::env::var("VF_GIF").is_ok() {
        render_gif(&d, "metaballs-anim", (640, 360), 480);
    }
}
