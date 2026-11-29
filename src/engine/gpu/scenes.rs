//! Small scenes, one per feature, for checking the GPU renderer against the CPU one.

use crate::engine::camera::Camera;
use crate::engine::math::{v3, Mat3, Vec3};
use crate::engine::presets::material;
use crate::engine::scene::{Gel, Light, LightKind, Material, Object, Scene, Shape};
use crate::engine::sky::Sky;

fn camera(at: Vec3, target: Vec3) -> Camera {
    let mut c = Camera::default();
    c.position = at;
    c.look_at(target);
    c
}

fn floor() -> Object {
    Object::new("Floor", Shape::Plane).with_material(material("Plain white"))
}

/// The scene called `name` and its caustics level, or None.
pub fn scene(name: &str) -> Option<(Scene, u32)> {
    use crate::engine::presets as p;
    Some(match name {
        "synthwave" => (p::synthwave_scene(), 0),
        "lake" => (p::lake_scene(), 0),
        "desert" => (p::desert_portal_scene(), 0),
        "scifi" => (p::scifi_scene(), 0),
        "chess" => (crate::engine::showcase::chess_scene(), 0),
        "reef" => (crate::engine::showcase::reef_scene(), 0),
        "blobs" => {
            let mut objects = vec![floor()];
            for (k, (name, mat)) in [("Classic blob", "Chrome"), ("Molecule", "Gold"), ("Snowman", "Clear glass"), ("Brain coral", "Shiny plastic"), ("Drip", "Chrome")].into_iter().enumerate() {
                let mut o = crate::engine::blob::new_object(crate::engine::blob::Blob::preset(name).unwrap(), 3.0);
                o.material = material(mat);
                o.transform.position = v3(k as f64 * 3.6 - 7.2, o.transform.scale.y * 0.5, 4.0);
                objects.push(o);
            }
            // metaballs melting into each other, each its own colour
            let colours = [v3(0.9, 0.15, 0.1), v3(0.95, 0.75, 0.1), v3(0.15, 0.6, 0.95)];
            for (k, &(x, s)) in [(-2.0, 2.4), (-0.3, 2.0), (1.4, 2.2)].iter().enumerate() {
                let mut o = crate::engine::blob::new_object(crate::engine::blob::Blob::ball(), s);
                o.material = Material { diffuse_color: colours[k], ambient_color: colours[k], specular: 0.9, specular_exponent: 90.0, reflection: 0.2, ..Material::default() };
                o.transform.position = v3(x, 1.3, -1.5);
                objects.push(o);
            }
            (Scene { camera: camera(v3(0.0, 5.0, -13.0), v3(0.0, 1.4, 1.0)), sky: Sky::default(), objects, max_depth: 5 }, 0)
        }
        "volumes" => {
            let mut objects = vec![floor()];
            for (k, (name, shape)) in [("Smoke", Shape::Sphere), ("Cloud puff", Shape::Sphere), ("Fire", Shape::Cone), ("Dust", Shape::Cube)].into_iter().enumerate() {
                let (v, c) = crate::engine::volume::Volume::preset(name).unwrap();
                let m = Material { diffuse_color: c, ambient_color: c, volume: Some(v), glow: if name == "Fire" { 0.0 } else { 0.0 }, ..Material::default() };
                objects.push(Object::new(name, shape).at(v3(k as f64 * 4.0 - 6.0, 2.0, 0.0)).scaled(v3(3.0, 4.0, 3.0)).with_material(m));
            }
            objects.push(Object::new("Post", Shape::Cylinder).at(v3(-6.0, 1.5, 2.5)).scaled(v3(0.6, 3.0, 0.6)).with_material(material("Marble")));
            (Scene { camera: camera(v3(0.0, 4.0, -14.0), v3(0.0, 2.0, 0.0)), sky: Sky::default(), objects, max_depth: 4 }, 0)
        }
        "waves" => {
            let mut sea = Object::new("Sea", Shape::Plane).with_material(material("Water"));
            sea.waves = Some(crate::engine::waves::Waves::preset("Rough sea").unwrap());
            let rock = Object::new("Rock", Shape::Sphere).at(v3(4.0, 0.5, 30.0)).scaled(Vec3::splat(8.0)).with_material(material("Sandstone strata"));
            let sky = Sky { sun_elevation: 18.0, sun_azimuth: 190.0, ..Sky::default() };
            (Scene { camera: camera(v3(0.0, 6.0, -10.0), v3(0.0, 1.0, 30.0)), sky, objects: vec![sea, rock], max_depth: 4 }, 0)
        }
        "particles" => {
            let mut objects = vec![floor()];
            for (k, name) in ["Snow", "Sparks", "Bubbles"].into_iter().enumerate() {
                let (ps, look) = crate::engine::particles::Particles::preset(name).unwrap();
                let mut o = Object::new(name, Shape::Cube).at(v3(k as f64 * 6.0 - 6.0, 3.0, 0.0)).scaled(v3(4.0, 5.0, 4.0));
                o.material = crate::engine::particles::Particles::material(&look);
                o.particles = Some(ps);
                objects.push(o);
            }
            (Scene { camera: camera(v3(0.0, 4.0, -14.0), v3(0.0, 3.0, 0.0)), sky: Sky::default(), objects, max_depth: 4 }, 0)
        }
        "beams" => {
            let mut objects = vec![
                floor(),
                Object::new("Wall", Shape::Cube).at(v3(0.0, 6.0, 8.0)).scaled(v3(40.0, 12.0, 1.0)).with_material(material("Plain white")),
                Object::new("Ball", Shape::Sphere).at(v3(-3.0, 1.5, 3.0)).scaled(Vec3::splat(3.0)).with_material(material("Chrome")),
            ];
            let light = |kind, gel: &str, beam: f64| Light { kind, color: v3(1.0, 0.95, 0.85), intensity: 2.5, falloff: 1, range: 14.0, edge: 0.4, cast_shadows: true, visible: false, beam, size: 1.0, gel: Some(Gel { path: gel.into(), size: 1.0, turn: 0.0 }) };
            let mut s = Object::new("Spot", Shape::Sphere).at(v3(-9.0, 10.0, -4.0)).scaled(Vec3::splat(0.5));
            s.light = Some(light(LightKind::Spot { angle_deg: 22.0 }, "builtin:gel-blinds", 1.2));
            s.transform.rotation = Mat3::aim_deg(v3(-2.0, 5.0, 8.0) - v3(-9.0, 10.0, -4.0));
            objects.push(s);
            let mut q = Object::new("Window", Shape::Sphere).at(v3(5.0, 9.0, 0.0)).scaled(v3(6.0, 1.0, 6.0));
            q.light = Some(light(LightKind::Square, "builtin:gel-stained-glass", 0.6));
            q.transform.rotation = v3(-15.0, 0.0, 10.0);
            objects.push(q);
            let sky = Sky { sun_intensity: 0.15, ambient_intensity: 0.25, ..Sky::default() };
            (Scene { camera: camera(v3(0.0, 6.0, -18.0), v3(0.0, 3.0, 4.0)), sky, objects, max_depth: 3 }, 0)
        }
        "dispersion" => {
            let mut board = Object::new("Board", Shape::Cube).at(v3(0.0, 4.0, 6.0)).scaled(v3(24.0, 10.0, 0.5)).with_material(material("Plain white"));
            board.material.maps.color = Some(crate::engine::image_map::MapSlot::new("builtin:checker"));
            board.material.maps.tile = (4.0, 2.0);
            let mut objects = vec![floor(), board];
            for (k, m) in ["Clear glass", "Crystal", "Diamond"].into_iter().enumerate() {
                objects.push(Object::new(m, Shape::Sphere).at(v3(k as f64 * 4.5 - 4.5, 2.0, 0.0)).scaled(Vec3::splat(3.6)).with_material(material(m)));
            }
            (Scene { camera: camera(v3(0.0, 2.5, -9.0), v3(0.0, 2.2, 0.0)), sky: Sky::default(), objects, max_depth: 8 }, 0)
        }
        "caustics" => {
            let objects = vec![
                floor(),
                Object::new("Glass", Shape::Sphere).at(v3(-3.5, 1.5, 0.0)).scaled(Vec3::splat(3.0)).with_material(material("Clear glass")),
                Object::new("Crystal", Shape::Sphere).at(v3(0.5, 1.5, 0.0)).scaled(Vec3::splat(3.0)).with_material(material("Crystal")),
                Object::new("Ring", Shape::Torus { minor: 0.12 }).at(v3(4.5, 0.25, 0.0)).scaled(v3(3.5, 0.5, 3.5)).with_material(material("Chrome")),
            ];
            let sky = Sky { sun_elevation: 40.0, sun_azimuth: 200.0, ..Sky::default() };
            (Scene { camera: camera(v3(0.0, 6.0, -10.0), v3(0.5, 0.5, 1.0)), sky, objects, max_depth: 8 }, 1)
        }
        "bryce" => {
            // a sphere for each of Bryce's noise shapes
            use crate::engine::noise::Basis;
            use crate::engine::texture::{Blend, Component, Mapping, Texture};
            let mut objects = vec![floor()];
            for (k, n) in [4u8, 7, 8, 9, 10, 11, 12, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 13].into_iter().enumerate() {
                let c = Component { basis: Basis::Bryce(n), dim: 3, octaves: 2, frequency: Vec3::splat(2.0), color_a: v3(0.1, 0.2, 0.5), color_b: v3(1.0, 0.9, 0.6), ..Component::default() };
                let mut m = Material::default();
                m.texture = Some(Texture::new("Bryce", vec![c], Blend::Average, Mapping::Object, 1.0));
                m.tex_diffuse = true;
                m.tex_ambient = true;
                let (x, z) = ((k % 5) as f64 * 2.6 - 5.2, (k / 5) as f64 * 2.6);
                objects.push(Object::new("Ball", Shape::Sphere).at(v3(x, 1.1, z)).scaled(Vec3::splat(2.2)).with_material(m));
            }
            (Scene { camera: camera(v3(0.0, 7.0, -9.0), v3(0.0, 1.0, 3.5)), sky: Sky::default(), objects, max_depth: 3 }, 0)
        }
        _ => return None,
    })
}
