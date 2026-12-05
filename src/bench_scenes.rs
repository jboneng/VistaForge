//! What `--bench` renders: the sample scenes, the showcase and tutorial scenes, and a set of
//! cases that between them go through every part of the renderer (each sampling and quality
//! setting, every kind of shape, booleans, metaballs, volumes, pictures, gels, beams, depth of
//! field, an animation frame, motion blur). Speed work is checked against these: a change
//! must leave every pixel of every case as it was.

use crate::engine::animation as anim;
use crate::engine::blob::{self, Blob};
use crate::engine::math::{v3, Mat3, Vec3};
use crate::engine::presets::{self, create_object, material, material_library};
use crate::engine::render::{RenderSettings, Sampling};
use crate::engine::scene::{Boolean, Gel, LightKind, Material, Object, Scene, Shape};
use crate::engine::showcase;
use crate::tutorial_scenes as tut;

/// One picture of the bench.
pub struct Case {
    pub name: &'static str,
    pub scene: Scene,
    pub size: (u32, u32),
    pub settings: RenderSettings,
    /// Motion blur: (shutter in seconds, moments); the scene is then the animation itself.
    pub blur: Option<(f64, u32)>,
    /// Slow cases are timed once, the others three times (keeping the fastest).
    pub slow: bool,
}

fn plain() -> RenderSettings {
    RenderSettings { sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }
}

/// Every kind of solid, cut and joined: booleans with several negatives, an intersection of
/// three, metaballs alone and melted together, bumpy procedural materials, and a spot, a
/// square (with a gel) and a parallel light, one of them with a visible beam.
pub fn stress_scene() -> Scene {
    let mut s = tut::material_samples();
    s.objects.retain(|o| o.name == "Ground");
    // the first seven: the bumpy materials there were when the bench was made (more would
    // change its pictures)
    let bumpy: Vec<Material> = material_library().into_iter().filter(|(_, m)| m.tex_bump && m.texture.is_some()).map(|(_, m)| m).take(7).collect();
    let mat = |k: usize| if bumpy.is_empty() { material("Marble") } else { bumpy[k % bumpy.len()].clone() };
    // a row of every plain solid, in bumpy materials
    for (k, kind) in ["Sphere", "Cube", "Cylinder", "Cone", "Pyramid", "Torus"].into_iter().enumerate() {
        let mut o = create_object(kind, 0);
        o.transform.position = v3((k as f64 - 2.5) * 6.0, o.transform.position.y, 10.0);
        o.transform.rotation = v3(0.0, 20.0 * k as f64, 0.0);
        o.material = mat(k);
        s.objects.push(o);
    }
    // a block with a ball, a cylinder and a cone cut out of it
    let mut block = Object::new("Block", Shape::Cube).at(v3(-9.0, 3.0, 0.0)).scaled(v3(7.0, 6.0, 7.0)).with_material(material("Polished wood"));
    block.boolean = Boolean::Positive;
    block.group = 1;
    s.objects.push(block);
    let cuts = [(Shape::Sphere, v3(-9.0, 6.0, -1.5), Vec3::splat(5.0)), (Shape::Cylinder, v3(-7.0, 3.0, 0.0), v3(2.0, 9.0, 2.0)), (Shape::Cone, v3(-11.5, 3.0, -3.0), v3(3.0, 4.0, 3.0))];
    for (shape, at, size) in cuts {
        let mut o = Object::new("Cut", shape).at(at).scaled(size).with_material(material("Gold"));
        o.boolean = Boolean::Negative;
        o.group = 1;
        s.objects.push(o);
    }
    // the overlap of a ball, a cube and a cylinder
    for (k, (shape, size)) in [(Shape::Sphere, Vec3::splat(6.4)), (Shape::Cube, Vec3::splat(5.0)), (Shape::Cylinder, v3(4.4, 8.0, 4.4))].into_iter().enumerate() {
        let mut o = Object::new("Overlap", shape).at(v3(0.0, 3.2, -1.0)).rotated(v3(0.0, 30.0 * k as f64, 0.0)).scaled(size).with_material(material("Chrome"));
        o.boolean = Boolean::Intersect;
        o.group = 2;
        s.objects.push(o);
    }
    // metaballs: one alone in glass, two melting into each other
    if let Some(b) = Blob::preset("Molecule") {
        s.objects.push(blob::new_object(b, 5.0).at(v3(9.0, 2.6, -1.0)).with_material(material("Clear glass")));
    }
    for (k, name) in ["Classic blob", "Peanut"].into_iter().enumerate() {
        if let Some(mut b) = Blob::preset(name) {
            b.melt = true;
            s.objects.push(blob::new_object(b, 4.0).at(v3(14.0 + 2.6 * k as f64, 2.2, 3.0)).with_material(mat(k + 1)));
        }
    }
    // three lamps: a spot with a visible beam, a square one through blinds, a parallel one
    let lamp = |k: usize, from: Vec3, to: Vec3| {
        let mut o = create_object("Spotlight", k);
        o.transform.position = from;
        o.transform.rotation = Mat3::aim_deg(to - from);
        if let Some(l) = &mut o.light {
            l.range = 60.0;
        }
        o
    };
    let mut spot = lamp(0, v3(-12.0, 18.0, -10.0), v3(-6.0, 0.0, 2.0));
    if let Some(l) = &mut spot.light {
        l.beam = 0.6;
        l.size = 3.0;
    }
    let mut square = lamp(1, v3(8.0, 16.0, -8.0), v3(6.0, 0.0, 2.0));
    if let Some(l) = &mut square.light {
        l.kind = LightKind::Square;
        l.gel = Some(Gel::default());
        l.size = 2.0;
    }
    let mut parallel = lamp(2, v3(0.0, 20.0, 6.0), v3(0.0, 0.0, 8.0));
    if let Some(l) = &mut parallel.light {
        l.kind = LightKind::Parallel;
        l.color = v3(0.6, 0.8, 1.0);
    }
    s.objects.extend([spot, square, parallel]);
    s.camera.position = v3(2.0, 13.0, -30.0);
    s.camera.look_at(v3(1.0, 2.5, 3.0));
    s
}

/// The materials row seen through an open lens.
fn lens_scene() -> Scene {
    let mut s = tut::material_samples();
    s.camera.aperture = 0.6;
    s.camera.focus_distance = 36.0;
    s
}

/// The room of the colour-bleed tutorial under one big lamp: wide soft shadows.
fn soft_room() -> Scene {
    let mut s = tut::colour_bleed_room();
    for o in &mut s.objects {
        if let Some(l) = &mut o.light {
            l.size = 6.0;
        }
    }
    s
}

pub fn cases() -> Vec<Case> {
    let full = (640, 400);
    let half = (320, 200);
    let small = (240, 150);
    let case = |name, scene, size, settings, slow| Case { name, scene, size, settings, blur: None, slow };
    vec![
        // the four sample scenes, as the bench always had them
        case("synthwave", presets::default_scene(), full, plain(), false),
        case("lake", presets::lake_scene(), full, plain(), false),
        case("desert-portal", presets::desert_portal_scene(), full, plain(), false),
        case("neon-citadel", presets::scifi_scene(), full, plain(), false),
        // showcases and tutorials
        case("chess", showcase::chess_scene(), half, plain(), true),
        case("reef", showcase::reef_scene(), half, plain(), true),
        case("first-render", tut::first_render(6), full, plain(), false),
        case("landscape", tut::landscape(), full, plain(), false),
        case("materials", tut::material_samples(), full, plain(), false),
        case("stress", stress_scene(), full, plain(), false),
        // a moment of an animation: moving pictures, a churning volume, keyed looks
        case("looks-frame", anim::scene_at(&tut::looks(), 1.3), half, plain(), false),
        // samplings
        case("materials-grid3", tut::material_samples(), half, RenderSettings { sampling: Sampling::Grid(3), ..plain() }, true),
        case("stress-jitter3", stress_scene(), half, RenderSettings { sampling: Sampling::Jittered(3), ..plain() }, true),
        case("landscape-six", tut::landscape(), half, RenderSettings { sampling: Sampling::Six, antialias: false, ..plain() }, true),
        // depth of field, with one sample and with several
        case("lens-one", lens_scene(), half, plain(), true),
        case("lens-grid2", lens_scene(), half, RenderSettings { sampling: Sampling::Grid(2), ..plain() }, true),
        // soft shadows, global illumination, caustics
        case("room-soft8", soft_room(), half, RenderSettings { soft_shadows: 8, ..plain() }, true),
        case("stress-soft8", stress_scene(), half, RenderSettings { soft_shadows: 8, ..plain() }, true),
        case("room-gi", tut::colour_bleed_room(), half, RenderSettings { gi: 1, ..plain() }, true),
        case("materials-gi", tut::material_samples(), small, RenderSettings { gi: 1, soft_shadows: 4, ..plain() }, true),
        case("table-caustics", tut::caustics_table(), half, RenderSettings { caustics: 1, ..plain() }, true),
        case("reef-caustics", showcase::reef_scene(), small, RenderSettings { caustics: 1, ..plain() }, true),
        // motion blur over the animation tutorial's moving ball
        Case { name: "ball-blur4", scene: tut::animation(), size: half, settings: plain(), blur: Some((0.2, 4)), slow: true },
    ]
}
