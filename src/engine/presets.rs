//! Built-in material, sky and object presets plus the opening scene. All values here are
//! our own.

use super::camera::Camera;
use super::image_map::{MapSlot, Maps, Projection};
use super::mesh::{Mesh, Tri, NONE};
use std::sync::Arc;
use super::math::{v3, Vec3};
use super::noise::{Basis, Combiner};
use super::scene::{Light, LightKind, Material, Object, Scene, Shape};
use super::sky::{CloudLayer, Sky};
use super::terrain::{bake_gradient, HeightField, TerrainStyle};
use super::texture::{Blend, Component, Mapping, Texture};

fn comp(basis: Basis, octaves: u32, freq: f64, a: Vec3, b: Vec3) -> Component {
    Component {
        basis,
        octaves,
        frequency: Vec3::splat(freq),
        color_a: a,
        color_b: b,
        ..Default::default()
    }
}

pub fn texture_library() -> Vec<Texture> {
    vec![
        Texture::new(
            "Granite",
            vec![
                comp(Basis::Smooth, 3, 1.5, v3(0.45, 0.43, 0.41), v3(0.75, 0.72, 0.68)),
                comp(Basis::Cells, 0, 26.0, v3(0.3, 0.28, 0.27), v3(0.92, 0.9, 0.88)),
            ],
            Blend::Average,
            Mapping::Object,
            1.0,
        ),
        Texture::new(
            "Rock strata",
            vec![
                Component {
                    basis: Basis::Waves,
                    dim: 1,
                    octaves: 3,
                    frequency: v3(1.0, 9.0, 1.0),
                    warp: 0.6,
                    color_a: v3(0.42, 0.33, 0.25),
                    color_b: v3(0.72, 0.6, 0.47),
                    angle: (0.0, 90.0),
                    ..Default::default()
                },
                comp(Basis::Smooth, 5, 6.0, v3(0.3, 0.27, 0.24), v3(0.6, 0.56, 0.5)),
            ],
            Blend::Multiply,
            Mapping::World,
            6.0,
        ),
        Texture::new(
            "Sand dunes",
            vec![
                comp(Basis::Smooth, 3, 1.0, v3(0.72, 0.6, 0.42), v3(0.88, 0.78, 0.58)),
                comp(Basis::Linear, 2, 30.0, v3(0.6, 0.5, 0.35), v3(0.95, 0.88, 0.7)),
            ],
            Blend::Average,
            Mapping::WorldTop,
            8.0,
        ),
        Texture::new(
            "Grass & dirt",
            vec![
                comp(Basis::Fractal, 3, 1.0, v3(0.2, 0.3, 0.1), v3(0.38, 0.45, 0.2)),
                comp(Basis::Smooth, 5, 3.0, v3(0.33, 0.27, 0.18), v3(0.48, 0.4, 0.27)),
            ],
            Blend::Random,
            Mapping::WorldTop,
            10.0,
        ),
        Texture::new(
            "Alpine rock & snow",
            vec![
                comp(Basis::Smooth, 5, 3.0, v3(0.3, 0.29, 0.27), v3(0.55, 0.52, 0.48)),
                comp(Basis::Smooth, 2, 8.0, v3(0.88, 0.9, 0.95), v3(1.0, 1.0, 1.0)),
            ],
            Blend::Slope,
            Mapping::World,
            12.0,
        ),
        Texture::new(
            "Marble",
            vec![Component {
                basis: Basis::Waves,
                dim: 1,
                octaves: 0,
                frequency: v3(2.5, 1.0, 1.0),
                warp: 1.1,
                color_a: v3(0.97, 0.96, 0.94),
                color_b: v3(0.42, 0.45, 0.52),
                gain: 0.5,
                low: 0.55,
                high: 1.0,
                ..Default::default()
            }],
            Blend::Average,
            Mapping::Object,
            1.0,
        ),
        Texture::new(
            "Wood rings",
            vec![Component {
                basis: Basis::Waves,
                dim: 1,
                octaves: 0,
                frequency: v3(30.0, 1.0, 1.0),
                warp: 0.25,
                color_a: v3(0.55, 0.33, 0.16),
                color_b: v3(0.33, 0.18, 0.08),
                ..Default::default()
            }],
            Blend::Average,
            Mapping::Cylindrical,
            1.0,
        ),
        Texture::new(
            "Water ripples",
            vec![comp(Basis::Smooth, 3, 1.0, v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0))],
            Blend::Average,
            Mapping::World,
            1.5,
        ),
        Texture::new(
            "Veined stone",
            vec![
                comp(Basis::Veins, 2, 2.0, v3(0.25, 0.18, 0.14), v3(0.95, 0.9, 0.82)),
                comp(Basis::Smooth, 4, 3.0, v3(0.55, 0.5, 0.45), v3(0.8, 0.76, 0.7)),
            ],
            Blend::Multiply,
            Mapping::Object,
            1.0,
        ),
        Texture::new(
            "Psychedelic swirl",
            vec![
                Component {
                    basis: Basis::Waves,
                    dim: 2,
                    octaves: 2,
                    combiner: Combiner::Swirl,
                    frequency: Vec3::splat(4.0),
                    warp: 0.8,
                    color_a: v3(0.9, 0.1, 0.5),
                    color_b: v3(0.1, 0.8, 0.9),
                    ..Default::default()
                },
                comp(Basis::Tiles, 0, 6.0, v3(1.0, 0.85, 0.1), v3(0.2, 0.0, 0.5)),
            ],
            Blend::Overlay,
            Mapping::Object,
            1.0,
        ),
        // landscape textures in metres (World mapping): sizes hold however big the terrain is
        Texture::new(
            "Cracked mud",
            vec![
                comp(Basis::Cracks, 0, 6.0, v3(0.18, 0.13, 0.09), v3(0.62, 0.5, 0.36)),
                comp(Basis::Smooth, 3, 3.0, v3(0.5, 0.45, 0.38), v3(0.75, 0.68, 0.58)),
            ],
            Blend::Multiply,
            Mapping::World,
            1.0,
        ),
        Texture::new(
            "Canyon strata",
            vec![
                Component { color_mid: Some(v3(0.78, 0.45, 0.26)), ..comp(Basis::Strata, 0, 1.5, v3(0.45, 0.22, 0.12), v3(0.92, 0.75, 0.55)) },
                comp(Basis::Streaks, 0, 2.0, v3(0.6, 0.55, 0.5), v3(1.0, 1.0, 1.0)),
            ],
            Blend::Multiply,
            Mapping::World,
            1.0,
        ),
        Texture::new(
            "Scree",
            vec![
                comp(Basis::Pebbles, 0, 14.0, v3(0.12, 0.11, 0.1), v3(0.78, 0.75, 0.7)),
                comp(Basis::Smooth, 2, 4.0, v3(0.6, 0.58, 0.55), v3(0.9, 0.88, 0.85)),
            ],
            Blend::Multiply,
            Mapping::World,
            1.0,
        ),
        Texture::new(
            "Lava flow",
            vec![Component { color_mid: Some(v3(0.6, 0.08, 0.02)), ..comp(Basis::Warped, 0, 2.5, v3(0.04, 0.03, 0.03), v3(1.0, 0.6, 0.1)) }],
            Blend::Average,
            Mapping::World,
            1.0,
        ),
        Texture::new(
            "Weathered cliff",
            vec![
                comp(Basis::Ridges, 2, 1.2, v3(0.32, 0.3, 0.28), v3(0.66, 0.63, 0.58)),
                comp(Basis::Streaks, 0, 1.5, v3(0.55, 0.5, 0.45), v3(1.0, 1.0, 1.0)),
            ],
            Blend::Multiply,
            Mapping::World,
            1.0,
        ),
        Texture::new(
            "Snow",
            vec![
                comp(Basis::Billows, 3, 1.5, v3(0.82, 0.85, 0.9), v3(0.97, 0.98, 1.0)),
                comp(Basis::Smooth, 2, 8.0, v3(0.9, 0.92, 0.96), v3(1.0, 1.0, 1.0)),
            ],
            Blend::Multiply,
            Mapping::World,
            1.0,
        ),
        Texture::new(
            "Meadow grass",
            vec![
                Component { color_mid: Some(v3(0.3, 0.46, 0.17)), ..comp(Basis::Smooth, 3, 2.0, v3(0.2, 0.32, 0.12), v3(0.48, 0.58, 0.24)) },
                comp(Basis::Speckle, 0, 1.0, v3(0.85, 0.85, 0.8), v3(1.0, 1.0, 1.0)),
            ],
            Blend::Multiply,
            Mapping::World,
            1.0,
        ),
        Texture::new(
            "Granite rock",
            vec![
                comp(Basis::Spots, 0, 38.0, v3(0.86, 0.84, 0.82), v3(0.22, 0.21, 0.21)),
                comp(Basis::Smooth, 4, 3.0, v3(0.72, 0.7, 0.68), v3(0.98, 0.94, 0.92)),
            ],
            Blend::Multiply,
            Mapping::Object,
            1.0,
        ),
        Texture::new(
            "Sandstone rock",
            vec![
                Component {
                    basis: Basis::Waves,
                    dim: 1,
                    octaves: 3,
                    frequency: v3(1.0, 16.0, 1.0),
                    warp: 0.5,
                    color_a: v3(0.62, 0.42, 0.28),
                    color_b: v3(0.86, 0.7, 0.52),
                    angle: (0.0, 90.0),
                    ..Default::default()
                },
                comp(Basis::Smooth, 4, 4.0, v3(0.7, 0.66, 0.6), v3(1.0, 0.97, 0.92)),
            ],
            Blend::Multiply,
            Mapping::Object,
            1.0,
        ),
        Texture::new(
            "Mossy rock",
            vec![
                comp(Basis::Fractal, 4, 5.0, v3(0.16, 0.24, 0.08), v3(0.38, 0.46, 0.16)),
                comp(Basis::Smooth, 3, 2.0, v3(0.34, 0.33, 0.31), v3(0.6, 0.58, 0.54)),
            ],
            Blend::Slope,
            Mapping::Object,
            1.0,
        ),
    ]
}

pub fn texture(name: &str) -> Texture {
    texture_library().into_iter().find(|t| t.name == name).expect("texture preset")
}

pub fn material_library() -> Vec<(&'static str, Material)> {
    let base = Material::default();
    let mut lib = vec![
        ("Plain white", Material { diffuse_color: v3(0.85, 0.85, 0.85), ambient_color: v3(0.85, 0.85, 0.85), ..base.clone() }),
        (
            "Shiny plastic",
            Material {
                diffuse_color: v3(0.8, 0.15, 0.1),
                ambient_color: v3(0.8, 0.15, 0.1),
                specular: 0.9,
                specular_exponent: 60.0,
                ..base.clone()
            },
        ),
        (
            "Chrome",
            Material {
                diffuse_color: v3(0.6, 0.6, 0.62),
                ambient_color: v3(0.6, 0.6, 0.62),
                diffuse: 0.15,
                ambient: 0.05,
                specular: 1.0,
                specular_exponent: 120.0,
                metallic: 1.0,
                reflection: 0.85,
                ..base.clone()
            },
        ),
        (
            "Gold",
            Material {
                diffuse_color: v3(0.95, 0.72, 0.25),
                ambient_color: v3(0.95, 0.72, 0.25),
                diffuse: 0.35,
                ambient: 0.1,
                specular: 1.0,
                specular_exponent: 70.0,
                metallic: 1.0,
                reflection: 0.55,
                ..base.clone()
            },
        ),
        (
            "Clear glass",
            Material {
                diffuse_color: v3(0.9, 0.95, 1.0),
                ambient_color: v3(0.9, 0.95, 1.0),
                transparent_color: v3(0.92, 0.97, 1.0),
                diffuse: 0.05,
                ambient: 0.0,
                specular: 1.0,
                specular_exponent: 150.0,
                transparency: 0.9,
                reflection: 0.12,
                refraction: 1.5,
                ..base.clone()
            },
        ),
        (
            "Crystal",
            Material {
                diffuse_color: v3(0.95, 0.97, 1.0),
                ambient_color: v3(0.95, 0.97, 1.0),
                transparent_color: v3(0.97, 0.98, 1.0),
                diffuse: 0.03,
                ambient: 0.0,
                specular: 1.0,
                specular_exponent: 220.0,
                transparency: 0.94,
                reflection: 0.1,
                refraction: 1.6,
                dispersion: 0.06,
                fresnel: true,
                ..base.clone()
            },
        ),
        (
            "Soap bubble",
            Material {
                diffuse_color: v3(0.9, 0.9, 0.95),
                ambient_color: v3(0.9, 0.9, 0.95),
                transparent_color: v3(1.0, 1.0, 1.0),
                diffuse: 0.04,
                ambient: 0.0,
                specular: 1.0,
                specular_exponent: 250.0,
                transparency: 0.95,
                reflection: 0.05,
                refraction: 1.0,
                iridescence: 1.0,
                film: 480.0,
                fresnel: true,
                ..base.clone()
            },
        ),
        (
            "Oil slick",
            Material {
                diffuse_color: v3(0.08, 0.08, 0.1),
                ambient_color: v3(0.08, 0.08, 0.1),
                diffuse: 0.5,
                specular: 0.9,
                specular_exponent: 120.0,
                metallic: 0.3,
                reflection: 0.45,
                iridescence: 0.9,
                film: 650.0,
                fresnel: true,
                ..base.clone()
            },
        ),
        (
            "Diamond",
            Material {
                diffuse_color: v3(0.97, 0.98, 1.0),
                ambient_color: v3(0.97, 0.98, 1.0),
                transparent_color: v3(0.98, 0.99, 1.0),
                diffuse: 0.02,
                ambient: 0.0,
                specular: 1.0,
                specular_exponent: 300.0,
                transparency: 0.95,
                reflection: 0.17,
                refraction: 2.42,
                dispersion: 0.09,
                fresnel: true,
                ..base.clone()
            },
        ),
        (
            "Water",
            Material {
                diffuse_color: v3(0.1, 0.25, 0.3),
                ambient_color: v3(0.1, 0.25, 0.3),
                transparent_color: v3(0.25, 0.55, 0.6),
                diffuse: 0.12,
                ambient: 0.1,
                specular: 1.0,
                specular_exponent: 90.0,
                transparency: 0.55,
                reflection: 0.42,
                refraction: 1.33,
                bump: 0.08,
                tex_bump: true,
                texture: Some(texture("Water ripples")),
                ..base.clone()
            },
        ),
        (
            "Granite",
            Material {
                texture: Some(texture("Granite")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.05,
                specular: 0.2,
                specular_exponent: 30.0,
                ..base.clone()
            },
        ),
        (
            "Sandstone strata",
            Material {
                texture: Some(texture("Rock strata")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.12,
                ..base.clone()
            },
        ),
        (
            "Desert sand",
            Material {
                texture: Some(texture("Sand dunes")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.05,
                ..base.clone()
            },
        ),
        (
            "Grass & dirt",
            Material {
                texture: Some(texture("Grass & dirt")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.04,
                ..base.clone()
            },
        ),
        (
            "Alpine",
            Material {
                texture: Some(texture("Alpine rock & snow")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.06,
                ..base.clone()
            },
        ),
        (
            "Marble",
            Material {
                texture: Some(texture("Marble")),
                tex_diffuse: true,
                tex_ambient: true,
                specular: 0.6,
                specular_exponent: 50.0,
                reflection: 0.08,
                ..base.clone()
            },
        ),
        (
            "Polished wood",
            Material {
                texture: Some(texture("Wood rings")),
                tex_diffuse: true,
                tex_ambient: true,
                specular: 0.5,
                specular_exponent: 35.0,
                ..base.clone()
            },
        ),
        (
            "Veined stone",
            Material {
                texture: Some(texture("Veined stone")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.1,
                ..base.clone()
            },
        ),
        (
            "Psychedelic",
            Material {
                texture: Some(texture("Psychedelic swirl")),
                tex_diffuse: true,
                tex_ambient: true,
                specular: 0.7,
                specular_exponent: 40.0,
                ..base.clone()
            },
        ),
        (
            "Granite rock",
            Material {
                texture: Some(texture("Granite rock")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.05,
                specular: 0.2,
                specular_exponent: 30.0,
                ..base.clone()
            },
        ),
        (
            "Sandstone rock",
            Material {
                texture: Some(texture("Sandstone rock")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.1,
                specular: 0.05,
                specular_exponent: 10.0,
                ..base.clone()
            },
        ),
        (
            "Mossy rock",
            Material {
                texture: Some(texture("Mossy rock")),
                tex_diffuse: true,
                tex_ambient: true,
                tex_bump: true,
                bump: 0.08,
                specular: 0.08,
                specular_exponent: 15.0,
                ..base.clone()
            },
        ),
    ];
    // volumes: soft masses instead of surfaces (smoke, clouds, fire)
    for name in super::volume::PRESETS {
        if let Some((v, c)) = super::volume::Volume::preset(name) {
            lib.push((name, Material { diffuse_color: c, ambient_color: c, volume: Some(v), ..base.clone() }));
        }
    }
    // the landscape presets, as ready-made terrain materials
    const LANDSCAPE_NAMES: [&str; 7] = ["Alpine landscape", "Highlands landscape", "Desert canyon landscape", "Volcanic landscape", "Arctic landscape", "Autumn hills landscape", "Vaporwave landscape"];
    for (name, (_, ls)) in LANDSCAPE_NAMES.iter().zip(super::landscape::Landscape::presets()) {
        lib.push((name, Material { landscape: Some(ls), ..base.clone() }));
    }
    lib
}

pub fn material(name: &str) -> Material {
    material_library().into_iter().find(|(n, _)| *n == name).map(|(_, m)| m).unwrap_or_default()
}

pub fn sky_library() -> Vec<(&'static str, Sky)> {
    let day = Sky::default();
    vec![
        ("Clear afternoon", day.clone()),
        (
            "Golden sunset",
            Sky {
                sun_elevation: 6.0,
                sun_azimuth: 190.0,
                sun_color: v3(1.0, 0.62, 0.32),
                sun_disc_color: v3(1.0, 0.7, 0.35),
                sun_halo_color: v3(1.0, 0.55, 0.25),
                glow_exponent: 6.0,
                dome_color: v3(0.2, 0.25, 0.5),
                horizon_color: v3(0.98, 0.62, 0.38),
                horizon_spread: 3.0,
                haze: 0.5,
                haze_color: v3(0.9, 0.6, 0.45),
                cumulus: CloudLayer { color: v3(1.0, 0.7, 0.55), ..day.cumulus.clone() },
                ambient_color: v3(0.6, 0.45, 0.45),
                ..day.clone()
            },
        ),
        (
            "Stormy",
            Sky {
                sun_elevation: 30.0,
                sun_intensity: 0.6,
                dome_color: v3(0.3, 0.33, 0.38),
                horizon_color: v3(0.55, 0.57, 0.6),
                cover: 0.75,
                amplitude: 1.0,
                turbulence: 0.8,
                cumulus: CloudLayer { color: v3(0.55, 0.57, 0.6), ..day.cumulus.clone() },
                haze: 0.7,
                haze_color: v3(0.55, 0.57, 0.6),
                fog_amount: 0.4,
                fog_height: 3.0,
                fog_color: v3(0.6, 0.62, 0.65),
                shadow_intensity: 0.5,
                ..day.clone()
            },
        ),
        (
            "Misty morning",
            Sky {
                sun_elevation: 14.0,
                sun_azimuth: 120.0,
                sun_color: v3(1.0, 0.88, 0.75),
                dome_color: v3(0.45, 0.55, 0.72),
                horizon_color: v3(0.9, 0.88, 0.85),
                cover: 0.15,
                haze: 0.6,
                haze_color: v3(0.88, 0.88, 0.88),
                fog_amount: 0.9,
                fog_height: 5.0,
                fog_color: v3(0.92, 0.92, 0.92),
                ..day.clone()
            },
        ),
        (
            "Night with stars",
            Sky {
                sun_elevation: -20.0,
                stars: true,
                cover: 0.2,
                haze: 0.1,
                ambient_intensity: 0.12,
                ..day.clone()
            },
        ),
        (
            "Rainbow after rain",
            Sky {
                sun_elevation: 22.0,
                sun_azimuth: 0.0,
                rainbow: true,
                rainbow_visibility: 0.9,
                cover: 0.5,
                haze: 0.4,
                ..day.clone()
            },
        ),
        (
            "Halo sun",
            Sky {
                sun_elevation: 20.0,
                sun_azimuth: 180.0,
                rings: true,
                ring_intensity: 0.8,
                cumulus: CloudLayer { enabled: false, ..day.cumulus.clone() },
                stratus: CloudLayer { enabled: true, ..day.stratus.clone() },
                cover: 0.45,
                ..day.clone()
            },
        ),
        (
            // dawn above a sea of clouds lying on the ground: hills and low objects sink into
            // it, peaks rise out of it
            "Above the clouds",
            Sky {
                sun_azimuth: 30.0,
                sun_elevation: 5.0,
                sun_color: v3(1.0, 0.72, 0.5),
                sun_disc_color: v3(1.0, 0.8, 0.55),
                sun_halo_color: v3(1.0, 0.55, 0.4),
                glow_exponent: 30.0,
                dome_color: v3(0.08, 0.16, 0.45),
                horizon_color: v3(1.0, 0.62, 0.48),
                horizon_spread: 1.2,
                haze: 0.12,
                haze_color: v3(0.9, 0.7, 0.7),
                cumulus: CloudLayer { enabled: false, ..day.cumulus.clone() },
                stratus: CloudLayer { enabled: false, ..day.stratus.clone() },
                ambient_color: v3(0.6, 0.6, 0.8),
                cloud_sea: super::sky::CloudSea {
                    enabled: true,
                    height: -1.0,
                    billow_height: 5.0,
                    billow_size: 25.0,
                    visibility: 2.5,
                    color_top: v3(1.0, 0.9, 0.84),
                    color_shadow: v3(0.5, 0.52, 0.72),
                    ..Default::default()
                },
                ..day.clone()
            },
        ),
        (
            "Flat backdrop",
            Sky {
                atmosphere: false,
                ..day
            },
        ),
    ]
}

/// The Create palette, in Bryce's order: planes, terrains,
/// primitives with their squashed / stretched variants, 2D disks and faces, lights.
pub const CREATE_KINDS: [&str; 31] = [
    "Water Plane",
    "Cloud Plane",
    "Ground Plane",
    "Terrain",
    "Stone",
    "Symmetrical Lattice",
    "Sphere",
    "Ellipsoid",
    "Squashed Sphere",
    "Torus",
    "Tuboid",
    "Cylinder",
    "Squashed Cylinder",
    "Stretched Cylinder",
    "Cube",
    "Brickoid",
    "Stretched Cube",
    "Pyramid",
    "Squashed Pyramid",
    "Stretched Pyramid",
    "Cone",
    "Squashed Cone",
    "Stretched Cone",
    "2D Disk H",
    "2D Disk V",
    "2D Face H",
    "2D Face V",
    "Radial Light",
    "Spotlight",
    "Square Spotlight",
    "Parallel Light",
];

/// Objects of the Create palette, sized for the opening scene and resting on y = 0.
pub fn create_object(kind: &str, count: usize) -> Object {
    let n = |s: &str| format!("{s} {}", count + 1);
    let solid = |name: &str, shape: Shape, size: Vec3| Object::new(&n(name), shape).at(v3(0.0, size.y * 0.5, 0.0)).scaled(size);
    match kind {
        "Water Plane" => Object::new(&n("Water"), Shape::Plane).at(v3(0.0, 0.6, 0.0)).with_material(material("Water")),
        "Ground Plane" => Object::new(&n("Ground"), Shape::Plane).with_material(material("Grass & dirt")),
        "Cloud Plane" => {
            let mut m = Material {
                diffuse_color: v3(1.0, 1.0, 1.0),
                ambient_color: v3(1.0, 1.0, 1.0),
                transparent_color: v3(1.0, 1.0, 1.0),
                transparency: 0.6,
                ambient: 0.6,
                cast_shadows: false,
                receive_shadows: false,
                texture: Some(Texture::new(
                    "Cloud puffs",
                    vec![comp(Basis::Smooth, 4, 1.0, v3(0.7, 0.72, 0.78), v3(1.0, 1.0, 1.0))],
                    Blend::Average,
                    Mapping::WorldTop,
                    40.0,
                )),
                tex_diffuse: true,
                ..Material::default()
            };
            m.diffuse = 0.7;
            Object::new(&n("Cloud Plane"), Shape::Plane).at(v3(0.0, 60.0, 0.0)).with_material(m)
        }
        "Terrain" => Object::new(&n("Terrain"), Shape::Terrain(Box::new(HeightField::generate(128, TerrainStyle::Mountains, count as u32 + 3))))
            .scaled(v3(20.0, 6.0, 20.0)),
        "Stone" => {
            let mut hf = HeightField::generate(48, TerrainStyle::Hills, count as u32 + 11);
            hf.use_gradient = false;
            hf.symmetric = true;
            Object::new(&n("Stone"), Shape::Terrain(Box::new(hf)))
                .at(v3(0.0, 1.0, 0.0))
                .scaled(v3(4.0, 1.0, 4.0))
                .with_material(material("Granite"))
        }
        "Symmetrical Lattice" => {
            let mut hf = HeightField::generate(96, TerrainStyle::Ridges, count as u32 + 5);
            hf.symmetric = true;
            Object::new(&n("Lattice"), Shape::Terrain(Box::new(hf))).at(v3(0.0, 3.0, 0.0)).scaled(v3(10.0, 3.0, 10.0))
        }
        "Sphere" => solid("Sphere", Shape::Sphere, Vec3::splat(4.0)),
        "Ellipsoid" => solid("Ellipsoid", Shape::Sphere, v3(7.0, 4.0, 4.0)),
        "Squashed Sphere" => solid("Sphere", Shape::Sphere, v3(4.0, 1.8, 4.0)),
        "Torus" => solid("Torus", Shape::Torus { minor: 0.25 }, Vec3::splat(4.0)),
        "Tuboid" => solid("Torus", Shape::Torus { minor: 0.45 }, v3(4.0, 4.0, 4.0)),
        "Cylinder" => solid("Cylinder", Shape::Cylinder, Vec3::splat(4.0)),
        "Squashed Cylinder" => solid("Cylinder", Shape::Cylinder, v3(4.0, 1.4, 4.0)),
        "Stretched Cylinder" => solid("Cylinder", Shape::Cylinder, v3(2.0, 8.0, 2.0)),
        "Cube" => solid("Cube", Shape::Cube, Vec3::splat(4.0)),
        "Brickoid" => solid("Cube", Shape::Cube, v3(8.0, 2.5, 4.0)),
        "Stretched Cube" => solid("Cube", Shape::Cube, v3(2.0, 8.0, 2.0)),
        "Pyramid" => solid("Pyramid", Shape::Pyramid, Vec3::splat(4.0)),
        "Squashed Pyramid" => solid("Pyramid", Shape::Pyramid, v3(4.0, 1.8, 4.0)),
        "Stretched Pyramid" => solid("Pyramid", Shape::Pyramid, v3(2.5, 8.0, 2.5)),
        "Cone" => solid("Cone", Shape::Cone, Vec3::splat(4.0)),
        "Squashed Cone" => solid("Cone", Shape::Cone, v3(4.0, 1.8, 4.0)),
        "Stretched Cone" => solid("Cone", Shape::Cone, v3(2.5, 8.0, 2.5)),
        "2D Disk H" => Object::new(&n("2D Disk"), Shape::Disc).at(v3(0.0, 0.05, 0.0)).scaled(Vec3::splat(4.0)),
        "2D Disk V" => Object::new(&n("2D Disk"), Shape::Disc).at(v3(0.0, 2.0, 0.0)).rotated(v3(90.0, 0.0, 0.0)).scaled(Vec3::splat(4.0)),
        "2D Face H" => Object::new(&n("2D Face"), Shape::Square).at(v3(0.0, 0.05, 0.0)).scaled(Vec3::splat(4.0)),
        "2D Face V" => Object::new(&n("2D Face"), Shape::Square).at(v3(0.0, 2.0, 0.0)).rotated(v3(90.0, 0.0, 0.0)).scaled(Vec3::splat(4.0)),
        "Radial Light" | "Spotlight" | "Square Spotlight" | "Parallel Light" => {
            let kind_l = match kind {
                "Spotlight" => LightKind::Spot { angle_deg: 26.565 },
                "Square Spotlight" => LightKind::Square,
                "Parallel Light" => LightKind::Parallel,
                _ => LightKind::Point,
            };
            let mut o = Object::new(&n(kind), Shape::Sphere).at(v3(0.0, 8.0, -6.0)).scaled(Vec3::splat(4.0));
            o.light = Some(Light {
                kind: kind_l,
                color: v3(1.0, 0.95, 0.85),
                intensity: 1.0,
                falloff: if matches!(kind_l, LightKind::Point | LightKind::Spot { .. }) { 1 } else { 0 },
                range: 10.0,
                edge: 1.0,
                cast_shadows: true,
                visible: false,
                beam: 0.0,
                gel: None,
                size: 1.0,
            });
            o
        }
        "Model" => palm_tree(&n("Palm"), 3, 9.0),
        _ => solid("Sphere", Shape::Sphere, Vec3::splat(4.0)),
    }
}

/// A low-poly palm tree model: a curved, ringed trunk and drooping saw-edged fronds.
/// Two parts: trunk and fronds. Stands on y = 0 and is `height` units tall.
pub fn palm_tree(name: &str, seed: u32, height: f64) -> Object {
    let mut rng = super::math::Rng::new(seed as u64 * 7919 + 17);
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut tris: Vec<Tri> = Vec::new();
    let tri = |a: usize, b: usize, c: usize, part: u32| Tri { v: [a as u32, b as u32, c as u32], n: [NONE; 3], t: [NONE; 3], part };
    // trunk: a gently curved tube with bulging rings
    let segs = 14;
    let sides = 7;
    let lean = 0.9 + rng.next_f64() * 0.9;
    let dir = rng.next_f64() * std::f64::consts::TAU;
    let (lx, lz) = (dir.cos() * lean, dir.sin() * lean);
    let h = 7.0;
    let centre = |s: f64| v3(lx * s * s, h * s, lz * s * s);
    for i in 0..=segs {
        let s = i as f64 / segs as f64;
        let c = centre(s);
        let bulge = if i % 2 == 0 { 1.0 } else { 0.86 };
        let r = (0.38 - 0.16 * s) * bulge;
        for k in 0..sides {
            let a = std::f64::consts::TAU * k as f64 / sides as f64;
            pos.push([(c.x + a.cos() * r) as f32, c.y as f32, (c.z + a.sin() * r) as f32]);
        }
    }
    for i in 0..segs {
        for k in 0..sides {
            let a = i * sides + k;
            let b = i * sides + (k + 1) % sides;
            tris.push(tri(a, b, a + sides, 0));
            tris.push(tri(b, b + sides, a + sides, 0));
        }
    }
    // fronds
    let top = centre(1.0);
    let fronds = 9;
    for f in 0..fronds {
        let yaw = std::f64::consts::TAU * (f as f64 + rng.next_f64() * 0.4) / fronds as f64;
        let len = 3.4 + rng.next_f64() * 1.2;
        let lift = 0.5 + rng.next_f64() * 0.6;
        let (fx, fz) = (yaw.cos(), yaw.sin());
        let side = v3(-fz, 0.0, fx);
        let steps = 12;
        let base = pos.len();
        for i in 0..=steps {
            let s = i as f64 / steps as f64;
            let along = len * s;
            let y = lift * (s * 2.2).min(1.0) - 2.6 * s * s;
            let c = top + v3(fx * along, y, fz * along);
            let w = (s * std::f64::consts::PI).sin().powf(0.7) * if i % 2 == 0 { 0.55 } else { 0.22 };
            let mid = c + v3(0.0, 0.08, 0.0);
            pos.push([mid.x as f32, mid.y as f32, mid.z as f32]);
            let l = c + side * w - v3(0.0, w * 0.25, 0.0);
            let r = c - side * w - v3(0.0, w * 0.25, 0.0);
            pos.push([l.x as f32, l.y as f32, l.z as f32]);
            pos.push([r.x as f32, r.y as f32, r.z as f32]);
        }
        for i in 0..steps {
            let a = base + i * 3;
            let b = a + 3;
            tris.push(tri(a, a + 1, b + 1, 1));
            tris.push(tri(a, b + 1, b, 1));
            tris.push(tri(a, b, b + 2, 1));
            tris.push(tri(a, b + 2, a + 2, 1));
        }
    }
    let mut mesh = Mesh::new(pos, Vec::new(), Vec::new(), Vec::new(), tris, vec!["trunk".into(), "fronds".into()]);
    let ext = mesh.normalise();
    let scale = ext * (height / ext.y.max(1e-9));
    let silhouette = |c: Vec3| Material {
        diffuse_color: c,
        ambient_color: c,
        diffuse: 0.55,
        ambient: 0.15,
        specular: 0.15,
        specular_exponent: 30.0,
        ..Material::default()
    };
    let trunk = silhouette(v3(0.16, 0.08, 0.14));
    let leaves = silhouette(v3(0.08, 0.1, 0.12));
    let mut o = Object::new(name, Shape::Mesh(Arc::new(mesh))).at(v3(0.0, scale.y * 0.5, 0.0)).scaled(scale).with_material(trunk.clone());
    o.parts = vec![trunk, leaves];
    o
}

fn glow_map(path: &str, strength: f64, projection: Projection, tile: f64) -> Maps {
    Maps {
        projection,
        tile: (tile, tile),
        glow: Some(MapSlot { strength, ..MapSlot::new(path) }),
        ..Maps::default()
    }
}

/// The opening scene: an 80s synthwave sunset. A striped sun (a disc cut by boolean
/// slats) sinks behind neon-wired mountains; a glowing grid floor runs to the horizon
/// past chrome, a neon ring and palm silhouettes.
pub fn synthwave_scene() -> Scene {
    let mut objects = Vec::new();

    // the grid floor: dark and glossy, lit by its own neon lines
    objects.push(Object::new("Neon grid", Shape::Plane).with_material(Material {
        diffuse_color: v3(0.05, 0.0, 0.1),
        ambient_color: v3(0.05, 0.0, 0.1),
        diffuse: 0.6,
        ambient: 0.2,
        specular: 0.5,
        specular_exponent: 60.0,
        reflection: 0.3,
        fresnel: true,
        maps: glow_map("builtin:neon-grid", 1.5, Projection::WorldTop, 2.5),
        ..Material::default()
    }));

    // the sun, standing on the horizon; slats are negative boolean cubes
    let (sun_y, sun_z, sun_r) = (38.0, 340.0, 70.0);
    let mut sun = Object::new("Sun", Shape::Cylinder)
        .at(v3(0.0, sun_y, sun_z))
        .rotated(v3(-90.0, 0.0, 0.0))
        .scaled(v3(sun_r * 2.0, 4.0, sun_r * 2.0))
        .with_material(Material {
            diffuse: 0.0,
            ambient: 0.0,
            specular: 0.0,
            cast_shadows: false,
            receive_shadows: false,
            maps: Maps {
                projection: Projection::Top,
                glow: Some(MapSlot { strength: 1.15, ..MapSlot::new("builtin:sunset-gradient") }),
                ..Maps::default()
            },
            ..Material::default()
        });
    sun.boolean = super::scene::Boolean::Positive;
    sun.group = 1;
    objects.push(sun);
    for (k, (at, thick)) in [(0.0, 0.022), (0.12, 0.032), (0.23, 0.042), (0.34, 0.052), (0.45, 0.062), (0.56, 0.072)].into_iter().enumerate() {
        let mut slat = Object::new(&format!("Sun slat {}", k + 1), Shape::Cube)
            .at(v3(0.0, sun_y - sun_r * at, sun_z))
            .scaled(v3(sun_r * 2.4, sun_r * thick, 30.0));
        slat.boolean = super::scene::Boolean::Negative;
        slat.group = 1;
        objects.push(slat);
    }

    // neon-wired mountains on both sides of the sun
    for (name, x, z, seed, sx, grid) in [("Mountains west", -150.0, 210.0, 7u32, 230.0, "builtin:neon-grid-cyan"), ("Mountains east", 150.0, 230.0, 12, 240.0, "builtin:neon-grid")] {
        let mut hf = HeightField::generate(96, TerrainStyle::Mountains, seed);
        hf.use_gradient = false;
        objects.push(
            Object::new(name, Shape::Terrain(Box::new(hf)))
                .at(v3(x, -1.0, z))
                .scaled(v3(sx, 62.0, 150.0))
                .with_material(Material {
                    diffuse_color: v3(0.09, 0.02, 0.16),
                    ambient_color: v3(0.09, 0.02, 0.16),
                    diffuse: 0.7,
                    ambient: 0.3,
                    maps: glow_map(grid, 1.3, Projection::Top, 26.0),
                    ..Material::default()
                }),
        );
    }

    objects.push(
        Object::new("Chrome sphere", Shape::Sphere)
            .at(v3(-9.0, 5.0, 4.0))
            .scaled(Vec3::splat(10.0))
            .with_material(Material {
                diffuse_color: v3(0.75, 0.7, 0.9),
                ..material("Chrome")
            }),
    );
    objects.push(
        Object::new("Chrome pyramid", Shape::Pyramid)
            .at(v3(-27.0, 3.5, 42.0))
            .rotated(v3(0.0, 30.0, 0.0))
            .scaled(Vec3::splat(7.0))
            .with_material(material("Chrome")),
    );
    objects.push(
        Object::new("Neon ring", Shape::Torus { minor: 0.12 })
            .at(v3(13.0, 7.5, 16.0))
            .rotated(v3(-90.0, -25.0, 0.0))
            .scaled(Vec3::splat(15.0))
            .with_material(Material {
                diffuse_color: v3(0.1, 0.9, 1.0),
                ambient_color: v3(0.1, 0.9, 1.0),
                diffuse: 0.3,
                ambient: 0.0,
                specular: 1.0,
                specular_exponent: 80.0,
                glow_color: v3(0.15, 0.85, 1.0),
                glow: 1.1,
                cast_shadows: false,
                ..Material::default()
            }),
    );
    for (k, (x, z, h)) in [(-34.0, 26.0, 15.0), (-52.0, 70.0, 19.0), (36.0, 50.0, 16.0), (60.0, 96.0, 21.0)].into_iter().enumerate() {
        objects.push(palm_tree(&format!("Palm {}", k + 1), k as u32 * 3 + 1, h).at(v3(x, h * 0.5, z)));
    }

    // coloured rim lights
    let lamp = |name: &str, p: Vec3, c: Vec3| {
        let mut o = Object::new(name, Shape::Sphere).at(p).scaled(Vec3::splat(2.0));
        o.light = Some(Light {
            kind: LightKind::Point,
            color: c,
            intensity: 1.3,
            falloff: 1,
            range: 28.0,
            edge: 1.0,
            cast_shadows: true,
            visible: false,
            beam: 0.0,
            gel: None,
            size: 1.0,
        });
        o
    };
    objects.push(lamp("Magenta light", v3(-24.0, 14.0, -12.0), v3(1.0, 0.25, 0.8)));
    objects.push(lamp("Cyan light", v3(26.0, 10.0, -4.0), v3(0.2, 0.85, 1.0)));

    let day = Sky::default();
    let sky = Sky {
        dome_color: v3(0.07, 0.0, 0.2),
        horizon_color: v3(1.0, 0.24, 0.55),
        horizon_spread: 0.8,
        sun_azimuth: 0.0,
        sun_elevation: 4.5,
        sun_color: v3(1.0, 0.45, 0.62),
        sun_intensity: 0.8,
        sun_disc_color: v3(1.0, 0.6, 0.4),
        sun_halo_color: v3(1.0, 0.35, 0.55),
        glow_exponent: 24.0,
        sun_visible: false,
        cumulus: CloudLayer { enabled: false, ..day.cumulus.clone() },
        stratus: CloudLayer { enabled: false, ..day.stratus.clone() },
        haze: 0.12,
        haze_color: v3(0.95, 0.25, 0.6),
        ambient_color: v3(0.55, 0.3, 0.75),
        ambient_intensity: 0.4,
        shadow_intensity: 0.6,
        stars: true,
        ..day
    };

    let mut camera = Camera::default();
    camera.position = v3(0.0, 5.0, -38.0);
    camera.look_at(v3(0.0, 9.0, 60.0));
    Scene { camera, sky, objects, max_depth: 6, animation: Default::default() }
}

/// The opening scene.
pub fn default_scene() -> Scene {
    synthwave_scene()
}

/// The classic landscape: mountains across a lake, a mirror sphere, a stone pedestal and clouds.
pub fn lake_scene() -> Scene {
    let mut objects = Vec::new();

    objects.push(Object::new("Ground", Shape::Plane).at(v3(0.0, -2.0, 0.0)).with_material(material("Desert sand")));
    objects.push(Object::new("Lake", Shape::Plane).at(v3(0.0, 0.0, 0.0)).with_material(material("Water")));

    let mut range = HeightField::generate(160, TerrainStyle::Mountains, 7);
    range.gradient = bake_gradient(&[
        (0.0, v3(0.4, 0.36, 0.26)),
        (0.1, v3(0.25, 0.34, 0.15)),
        (0.35, v3(0.3, 0.37, 0.18)),
        (0.5, v3(0.42, 0.38, 0.32)),
        (0.68, v3(0.52, 0.5, 0.48)),
        (0.8, v3(0.92, 0.93, 0.96)),
        (1.0, v3(1.0, 1.0, 1.0)),
    ]);
    objects.push(
        Object::new("Mountains", Shape::Terrain(Box::new(range)))
            .at(v3(-6.0, -2.0, 95.0))
            .scaled(v3(150.0, 34.0, 80.0))
            .with_material(Material {
                ambient: 0.3,
                ..Material::default()
            }),
    );

    let mut isle = HeightField::generate(96, TerrainStyle::Island, 21);
    isle.use_gradient = false;
    objects.push(
        Object::new("Island", Shape::Terrain(Box::new(isle)))
            .at(v3(-14.0, -2.2, 8.0))
            .scaled(v3(22.0, 5.5, 18.0))
            .with_material(material("Sandstone strata")),
    );

    objects.push(
        Object::new("Pedestal", Shape::Cylinder)
            .at(v3(5.0, 1.5, -6.0))
            .scaled(v3(3.0, 7.0, 3.0))
            .with_material(material("Marble")),
    );
    objects.push(
        Object::new("Mirror ball", Shape::Sphere)
            .at(v3(5.0, 7.5, -6.0))
            .scaled(Vec3::splat(5.0))
            .with_material(material("Chrome")),
    );
    objects.push(
        Object::new("Glass torus", Shape::Torus { minor: 0.28 })
            .at(v3(-3.0, 1.4, -14.0))
            .rotated(v3(70.0, 20.0, 0.0))
            .scaled(Vec3::splat(4.5))
            .with_material(material("Clear glass")),
    );
    objects.push(
        Object::new("Stone pyramid", Shape::Pyramid)
            .at(v3(-12.0, 3.0, 5.0))
            .scaled(v3(6.0, 6.0, 6.0))
            .with_material(material("Veined stone")),
    );

    let mut camera = Camera::default();
    camera.position = v3(0.0, 5.5, -34.0);
    camera.look_at(v3(0.0, 6.0, 20.0));
    Scene {
        camera,
        sky: Sky::default(),
        objects,
        max_depth: 6,
        animation: Default::default(),
    }
}

/// Desert oasis at dusk: the sun sets inside a gold portal ring standing in a mirror-still
/// pond, between obsidian obelisks, sandstone canyons and palms.
pub fn desert_portal_scene() -> Scene {
    let mut objects = Vec::new();
    // desert floor
    objects.push(Object::new("Desert", Shape::Plane).with_material(material("Sand dunes")));
    // the oasis pond: a still mirror
    objects.push(
        Object::new("Oasis", Shape::Disc).at(v3(0.0, 0.05, 38.0)).scaled(v3(60.0, 1.0, 104.0)).with_material(Material {
            diffuse_color: v3(0.02, 0.05, 0.08),
            ambient_color: v3(0.02, 0.05, 0.08),
            diffuse: 0.2,
            ambient: 0.1,
            specular: 1.0,
            specular_exponent: 300.0,
            reflection: 0.85,
            fresnel: true,
            ..Material::default()
        }),
    );
    // the portal: a gold ring standing in the water, framing the setting sun
    objects.push(
        Object::new("Portal", Shape::Torus { minor: 0.07 })
            .at(v3(0.0, 10.4, 46.0))
            .rotated(v3(-90.0, 0.0, 0.0))
            .scaled(Vec3::splat(19.0))
            .with_material(material("Gold")),
    );
    objects.push(
        Object::new("Portal glow", Shape::Torus { minor: 0.012 })
            .at(v3(0.0, 10.4, 45.6))
            .rotated(v3(-90.0, 0.0, 0.0))
            .scaled(Vec3::splat(16.6))
            .with_material(Material {
                diffuse_color: v3(0.3, 0.9, 1.0),
                ambient_color: v3(0.3, 0.9, 1.0),
                diffuse: 0.2,
                glow_color: v3(0.35, 0.9, 1.0),
                glow: 1.6,
                cast_shadows: false,
                ..Material::default()
            }),
    );
    // canyon walls framing the view
    for (name, x, seed, sx) in [("Canyon west", -95.0, 4u32, 120.0), ("Canyon east", 100.0, 9, 130.0)] {
        let mut hf = HeightField::generate(128, TerrainStyle::Canyon, seed);
        hf.use_gradient = false;
        objects.push(Object::new(name, Shape::Terrain(Box::new(hf))).at(v3(x, -0.5, 120.0)).scaled(v3(sx, 46.0, 150.0)).with_material(material("Sandstone strata")));
    }
    // far mountains, dusky silhouettes on the horizon
    let mut far = HeightField::generate(160, TerrainStyle::Mountains, 31);
    far.gradient = bake_gradient(&[(0.0, v3(0.32, 0.18, 0.2)), (0.6, v3(0.45, 0.26, 0.3)), (1.0, v3(0.75, 0.55, 0.55))]);
    objects.push(Object::new("Far range", Shape::Terrain(Box::new(far))).at(v3(0.0, -1.0, 460.0)).scaled(v3(800.0, 26.0, 140.0)).with_material(Material { ambient: 0.35, ..Material::default() }));
    // obelisks lining the approach, polished black stone
    let obsidian = Material {
        diffuse_color: v3(0.03, 0.03, 0.04),
        ambient_color: v3(0.03, 0.03, 0.04),
        specular: 1.0,
        specular_exponent: 150.0,
        reflection: 0.35,
        fresnel: true,
        ..Material::default()
    };
    for (k, (x, z, h)) in [(-16.0, 18.0, 11.0), (16.0, 18.0, 11.0), (-22.0, 42.0, 15.0), (22.0, 42.0, 15.0)].into_iter().enumerate() {
        objects.push(Object::new(&format!("Obelisk {}", k + 1), Shape::Cube).at(v3(x, h * 0.5, z)).rotated(v3(0.0, 8.0 * if x < 0.0 { 1.0 } else { -1.0 }, 0.0)).scaled(v3(1.8, h, 1.8)).with_material(obsidian.clone()));
        objects.push(Object::new(&format!("Obelisk cap {}", k + 1), Shape::Pyramid).at(v3(x, h + 0.75, z)).rotated(v3(0.0, 8.0 * if x < 0.0 { 1.0 } else { -1.0 }, 0.0)).scaled(v3(1.8, 1.5, 1.8)).with_material(material("Gold")));
    }
    // floating spheres
    objects.push(Object::new("Chrome moon", Shape::Sphere).at(v3(-9.0, 15.0, 18.0)).scaled(Vec3::splat(5.0)).with_material(material("Chrome")));
    objects.push(Object::new("Glass orb", Shape::Sphere).at(v3(8.5, 4.5, 10.0)).scaled(Vec3::splat(4.0)).with_material(material("Clear glass")));
    // palms around the oasis
    for (k, (x, z, h)) in [(-30.0, 12.0, 16.0), (-38.0, 34.0, 20.0), (-26.0, 52.0, 14.0), (31.0, 16.0, 18.0), (40.0, 40.0, 21.0), (27.0, 58.0, 15.0), (-48.0, -2.0, 18.0), (50.0, 2.0, 17.0)].into_iter().enumerate() {
        objects.push(palm_tree(&format!("Palm {}", k + 1), k as u32 * 5 + 2, h).at(v3(x, h * 0.5, z)).rotated(v3(0.0, k as f64 * 47.0, 0.0)));
    }
    // warm lanterns at the obelisks' feet, a cool light under the portal
    let lamp = |name: &str, p: Vec3, c: Vec3, i: f64, r: f64| {
        let mut o = Object::new(name, Shape::Sphere).at(p).scaled(Vec3::splat(1.0));
        o.light = Some(Light { kind: LightKind::Point, color: c, intensity: i, falloff: 1, range: r, edge: 1.0, cast_shadows: true, visible: false, beam: 0.0, size: 1.0, gel: None });
        o
    };
    objects.push(lamp("Lantern west", v3(-17.0, 2.5, 6.0), v3(1.0, 0.6, 0.3), 1.2, 18.0));
    objects.push(lamp("Lantern east", v3(17.0, 2.5, 6.0), v3(1.0, 0.6, 0.3), 1.2, 18.0));
    objects.push(lamp("Portal light", v3(0.0, 3.0, 40.0), v3(0.35, 0.85, 1.0), 1.4, 26.0));

    let day = Sky::default();
    let sky = Sky {
        sun_azimuth: 0.0,
        sun_elevation: 4.6,
        sun_color: v3(1.0, 0.58, 0.3),
        sun_intensity: 1.0,
        sun_disc_color: v3(1.0, 0.75, 0.4),
        sun_halo_color: v3(1.0, 0.45, 0.3),
        glow_exponent: 45.0,
        sun_visible: true,
        dome_color: v3(0.03, 0.02, 0.16),
        horizon_color: v3(1.0, 0.42, 0.28),
        horizon_spread: 0.7,
        haze: 0.05,
        haze_color: v3(0.95, 0.55, 0.45),
        cumulus: CloudLayer { enabled: false, ..day.cumulus.clone() },
        stratus: CloudLayer { enabled: false, ..day.stratus.clone() },
        ambient_color: v3(0.55, 0.42, 0.55),
        ambient_intensity: 0.55,
        stars: true,
        ..day
    };
    let mut camera = Camera::default();
    camera.fov = 52.0;
    camera.position = v3(0.0, 4.2, -32.0);
    camera.look_at(v3(0.0, 9.5, 46.0));
    Scene { camera, sky, objects, max_depth: 6, animation: Default::default() }
}

/// Science fiction: a citadel of stacked, light-banded rings rises from a mirror-still alien
/// sea at dusk, under a ringed gas giant and a moon. A glass-domed garden platform, a neon
/// landing pad and hovering ships surround it; canyon walls fade into the ground mist.
/// Shows reflections, glass, glow and picture maps, booleans, terrain, fog and haze.
pub fn scifi_scene() -> Scene {
    let mut objects = Vec::new();
    let hull = Material {
        diffuse_color: v3(0.09, 0.085, 0.1),
        ambient_color: v3(0.09, 0.085, 0.1),
        diffuse: 0.8,
        ambient: 0.25,
        specular: 0.9,
        specular_exponent: 90.0,
        reflection: 0.22,
        fresnel: true,
        ..Material::default()
    };
    let glow = |c: Vec3, k: f64| Material {
        diffuse_color: c,
        ambient_color: c,
        diffuse: 0.2,
        ambient: 0.0,
        glow_color: c,
        glow: k,
        cast_shadows: false,
        ..Material::default()
    };
    let amber = v3(1.0, 0.62, 0.18);
    let ember = v3(1.0, 0.28, 0.08);
    let cyan = v3(0.2, 0.9, 1.0);
    let mut group = 0u32;

    // the sea: dark and mirror-still, with a faint glowing grid under the surface
    objects.push(Object::new("Sea", Shape::Plane).with_material(Material {
        diffuse_color: v3(0.04, 0.01, 0.08),
        ambient_color: v3(0.04, 0.01, 0.08),
        diffuse: 0.4,
        ambient: 0.2,
        specular: 1.0,
        specular_exponent: 250.0,
        reflection: 0.7,
        fresnel: true,
        maps: glow_map("builtin:neon-grid", 0.22, Projection::WorldTop, 1.2),
        ..Material::default()
    }));

    // the citadel: tiers of hull rings, each with a band of lit windows
    let (cx, cz) = (0.0, 120.0);
    objects.push(Object::new("Citadel foot", Shape::Cylinder).at(v3(cx, 2.0, cz)).scaled(v3(72.0, 4.0, 72.0)).with_material(hull.clone()));
    objects.push(Object::new("Citadel foot light", Shape::Torus { minor: 0.03 }).at(v3(cx, 4.1, cz)).scaled(Vec3::splat(70.0)).with_material(glow(ember, 1.4)));
    let mut y = 4.0;
    for k in 0..9 {
        let d = 50.0 - k as f64 * 3.6;
        let h = 4.6;
        objects.push(Object::new(&format!("Citadel tier {}", k + 1), Shape::Cylinder).at(v3(cx, y + h * 0.5, cz)).scaled(v3(d, h, d)).with_material(hull.clone()));
        objects.push(Object::new(&format!("Citadel windows {}", k + 1), Shape::Cylinder).at(v3(cx, y + h + 0.6, cz)).scaled(v3(d - 3.0, 1.2, d - 3.0)).with_material(glow(if k % 3 == 2 { ember } else { amber }, 0.9)));
        y += h + 1.2;
    }
    objects.push(Object::new("Citadel crown", Shape::Cone).at(v3(cx, y + 5.0, cz)).scaled(v3(16.0, 10.0, 16.0)).with_material(hull.clone()));
    objects.push(Object::new("Citadel spire", Shape::Cylinder).at(v3(cx, y + 16.0, cz)).scaled(v3(1.2, 16.0, 1.2)).with_material(material("Chrome")));
    objects.push(Object::new("Citadel beacon", Shape::Sphere).at(v3(cx, y + 24.5, cz)).scaled(Vec3::splat(2.2)).with_material(glow(v3(1.0, 0.15, 0.1), 2.5)));

    // satellite towers: stacked discs around a glowing core
    for (k, (x, z, levels)) in [(-95.0, 200.0, 5), (110.0, 230.0, 6), (-170.0, 330.0, 4), (190.0, 360.0, 5)].into_iter().enumerate() {
        objects.push(Object::new(&format!("Tower {} core", k + 1), Shape::Cylinder).at(v3(x, levels as f64 * 4.5, z)).scaled(v3(7.0, levels as f64 * 9.0, 7.0)).with_material(glow(ember, 0.8)));
        for l in 0..levels {
            let ly = 3.0 + l as f64 * 9.0;
            let d = if l % 2 == 0 { 26.0 } else { 18.0 };
            objects.push(Object::new(&format!("Tower {} disc {}", k + 1, l + 1), Shape::Sphere).at(v3(x, ly, z)).scaled(v3(d, 4.0, d)).with_material(hull.clone()));
        }
        objects.push(Object::new(&format!("Tower {} cap", k + 1), Shape::Cylinder).at(v3(x, levels as f64 * 9.0 + 1.5, z)).scaled(v3(22.0, 2.0, 22.0)).with_material(hull.clone()));
    }

    // garden platform: a glass dome (a sphere with its lower half cut away) over a lawn
    let (gx, gy, gz) = (-46.0, 14.0, 52.0);
    objects.push(Object::new("Garden pylon", Shape::Cylinder).at(v3(gx, gy * 0.5, gz)).scaled(v3(8.0, gy, 8.0)).with_material(hull.clone()));
    objects.push(Object::new("Garden deck", Shape::Cylinder).at(v3(gx, gy, gz)).scaled(v3(40.0, 2.4, 40.0)).with_material(hull.clone()));
    objects.push(Object::new("Garden deck light", Shape::Torus { minor: 0.035 }).at(v3(gx, gy, gz)).scaled(Vec3::splat(41.5)).with_material(glow(v3(1.0, 0.45, 0.1), 1.5)));
    objects.push(Object::new("Garden lawn", Shape::Disc).at(v3(gx, gy + 1.25, gz)).scaled(Vec3::splat(32.0)).with_material(material("Grass & dirt")));
    group += 1;
    let mut dome = Object::new("Garden dome", Shape::Sphere).at(v3(gx, gy + 1.2, gz)).scaled(Vec3::splat(33.0)).with_material(material("Clear glass"));
    dome.boolean = super::scene::Boolean::Positive;
    dome.group = group;
    objects.push(dome);
    let mut cut = Object::new("Garden dome cut", Shape::Cube).at(v3(gx, gy + 1.2 - 20.0, gz)).scaled(Vec3::splat(40.0));
    cut.boolean = super::scene::Boolean::Negative;
    cut.group = group;
    objects.push(cut);
    for (k, (dx, dz, h)) in [(-6.0, 3.0, 9.0), (5.0, -4.0, 11.0), (2.0, 8.0, 7.5)].into_iter().enumerate() {
        objects.push(palm_tree(&format!("Garden palm {}", k + 1), k as u32 + 11, h).at(v3(gx + dx, gy + 1.25 + h * 0.5, gz + dz)));
    }

    // landing pad with a glowing guidance grid, and its bridge to the citadel
    let (px, py, pz) = (40.0, 10.0, 34.0);
    objects.push(Object::new("Pad pylon", Shape::Cylinder).at(v3(px, py * 0.5, pz)).scaled(v3(7.0, py, 7.0)).with_material(hull.clone()));
    objects.push(Object::new("Landing pad", Shape::Cylinder).at(v3(px, py, pz)).scaled(v3(38.0, 1.6, 38.0)).with_material(hull.clone()));
    objects.push(
        Object::new("Pad markings", Shape::Disc).at(v3(px, py + 0.82, pz)).scaled(Vec3::splat(30.0)).with_material(Material {
            diffuse_color: v3(0.05, 0.06, 0.08),
            ambient_color: v3(0.05, 0.06, 0.08),
            specular: 0.8,
            specular_exponent: 60.0,
            reflection: 0.2,
            maps: glow_map("builtin:neon-grid-cyan", 0.9, Projection::Top, 3.0),
            ..Material::default()
        }),
    );
    objects.push(Object::new("Pad edge light", Shape::Torus { minor: 0.03 }).at(v3(px, py, pz)).scaled(Vec3::splat(39.0)).with_material(glow(v3(1.0, 0.4, 0.05), 1.6)));
    {
        // bridge from the pad toward the foot of the citadel
        let a = v3(px - 12.0, py, pz + 12.0);
        let b = v3(cx + 20.0, 5.0, cz - 28.0);
        let d = b - a;
        let len = d.length();
        let yaw = d.x.atan2(d.z).to_degrees();
        let pitch = -(d.y / len).asin().to_degrees();
        objects.push(Object::new("Bridge", Shape::Cube).at((a + b) * 0.5).rotated(v3(pitch, yaw, 0.0)).scaled(v3(4.0, 1.0, len)).with_material(hull.clone()));
        objects.push(Object::new("Bridge lights", Shape::Cube).at((a + b) * 0.5 + v3(0.0, 0.6, 0.0)).rotated(v3(pitch, yaw, 0.0)).scaled(v3(0.4, 0.3, len)).with_material(glow(cyan, 1.2)));
    }

    // ships: a hull, a glass canopy, two engine pods with glowing exhausts, a wing
    let ship = |objects: &mut Vec<Object>, name: &str, at: Vec3, yaw: f64, s: f64, exhaust: Vec3| {
        let r = super::math::Mat3::euler_deg(v3(0.0, yaw, 0.0));
        let p = |x: f64, y: f64, z: f64| at + r.mul_vec(v3(x, y, z) * s);
        objects.push(Object::new(&format!("{name} hull"), Shape::Sphere).at(p(0.0, 0.0, 0.0)).rotated(v3(0.0, yaw, 0.0)).scaled(v3(6.0, 2.4, 15.0) * s).with_material(hull.clone()));
        objects.push(
            Object::new(&format!("{name} canopy"), Shape::Sphere).at(p(0.0, 1.0, 3.0)).rotated(v3(0.0, yaw, 0.0)).scaled(v3(3.2, 1.8, 5.5) * s).with_material(Material {
                diffuse_color: v3(0.05, 0.1, 0.35),
                ambient_color: v3(0.05, 0.1, 0.35),
                specular: 1.0,
                specular_exponent: 200.0,
                reflection: 0.55,
                fresnel: true,
                ..Material::default()
            }),
        );
        objects.push(Object::new(&format!("{name} wing"), Shape::Cube).at(p(0.0, -0.2, -2.0)).rotated(v3(0.0, yaw, 0.0)).scaled(v3(17.0, 0.4, 4.0) * s).with_material(hull.clone()));
        for side in [-1.0, 1.0] {
            objects.push(Object::new(&format!("{name} engine"), Shape::Cylinder).at(p(side * 5.8, 0.0, -3.5)).rotated(v3(90.0, yaw, 0.0)).scaled(v3(2.2, 6.0, 2.2) * s).with_material(hull.clone()));
            objects.push(Object::new(&format!("{name} exhaust"), Shape::Disc).at(p(side * 5.8, 0.0, -6.55)).rotated(v3(90.0, yaw, 0.0)).scaled(Vec3::splat(1.9 * s)).with_material(glow(exhaust, 2.2)));
        }
    };
    ship(&mut objects, "Courier", v3(10.0, 36.0, -14.0), -112.0, 1.0, v3(0.3, 1.0, 0.45));
    ship(&mut objects, "Patrol", v3(-34.0, 40.0, 95.0), 64.0, 0.7, cyan);
    ship(&mut objects, "Freighter", v3(70.0, 33.0, 170.0), -100.0, 0.9, v3(1.0, 0.5, 0.15));

    // banded textures: rust-red cliff strata, and the gas giant's cloud belts
    let bands = |name: &str, freq: f64, warp: f64, a: Vec3, b: Vec3| {
        let c = Component { basis: Basis::Waves, dim: 1, octaves: 3, frequency: v3(1.0, freq, 1.0), warp, color_a: a, color_b: b, ..Default::default() };
        Texture::new(name, vec![c], Blend::Average, Mapping::Object, 1.0)
    };
    let banded = |t: Texture, ambient: f64| Material { texture: Some(t), tex_diffuse: true, tex_ambient: true, ambient, specular: 0.1, ..Material::default() };

    // canyon walls, fading into the mist
    for (name, x, seed, sx) in [("Canyon west", -260.0, 14u32, 260.0), ("Canyon east", 270.0, 23, 280.0)] {
        let mut hf = HeightField::generate(128, TerrainStyle::Canyon, seed);
        hf.use_gradient = false;
        let rock = bands("Rust strata", 14.0, 0.7, v3(0.22, 0.08, 0.05), v3(0.62, 0.3, 0.15));
        objects.push(Object::new(name, Shape::Terrain(Box::new(hf))).at(v3(x, -2.0, 330.0)).scaled(v3(sx, 120.0, 420.0)).with_material(banded(rock, 0.3)));
    }

    // a ringed gas giant (the ring is a flat cylinder with a boolean hole) and a moon
    let giant = v3(-250.0, 230.0, 900.0);
    let belts = bands("Cloud belts", 11.0, 0.9, v3(0.5, 0.26, 0.24), v3(0.98, 0.8, 0.6));
    objects.push(
        Object::new("Gas giant", Shape::Sphere).at(giant).rotated(v3(0.0, 0.0, 72.0)).scaled(Vec3::splat(320.0)).with_material(Material {
            cast_shadows: false,
            ..banded(belts, 0.45)
        }),
    );
    group += 1;
    let ring_tilt = v3(14.0, 0.0, -18.0);
    let mut ring = Object::new("Planet ring", Shape::Cylinder).at(giant).rotated(ring_tilt).scaled(v3(640.0, 0.6, 640.0)).with_material(Material {
        diffuse_color: v3(0.95, 0.82, 0.72),
        ambient_color: v3(0.95, 0.82, 0.72),
        ambient: 0.5,
        transparency: 0.45,
        transparent_color: v3(1.0, 0.9, 0.85),
        cast_shadows: false,
        ..Material::default()
    });
    ring.boolean = super::scene::Boolean::Positive;
    ring.group = group;
    objects.push(ring);
    let mut gap = Object::new("Planet ring gap", Shape::Cylinder).at(giant).rotated(ring_tilt).scaled(v3(410.0, 4.0, 410.0));
    gap.boolean = super::scene::Boolean::Negative;
    gap.group = group;
    objects.push(gap);
    objects.push(
        Object::new("Moon", Shape::Sphere).at(v3(230.0, 150.0, 700.0)).scaled(Vec3::splat(60.0)).with_material(Material {
            ambient: 0.3,
            cast_shadows: false,
            ..material("Granite")
        }),
    );

    // lights: the beacon, the pad, the garden, the engines of the courier
    let lamp = |name: &str, p: Vec3, c: Vec3, i: f64, r: f64| {
        let mut o = Object::new(name, Shape::Sphere).at(p).scaled(Vec3::splat(1.0));
        o.light = Some(Light { kind: LightKind::Point, color: c, intensity: i, falloff: 1, range: r, edge: 1.0, cast_shadows: false, visible: false, beam: 0.0, size: 1.0, gel: None });
        o
    };
    objects.push(lamp("Beacon light", v3(cx, y + 24.5, cz), v3(1.0, 0.2, 0.1), 1.5, 60.0));
    objects.push(lamp("Pad light", v3(px, py + 8.0, pz), cyan, 1.2, 30.0));
    objects.push(lamp("Garden light", v3(gx, gy + 12.0, gz), v3(1.0, 0.85, 0.6), 1.0, 26.0));
    objects.push(lamp("Engine light", v3(28.0, 24.0, -8.0), v3(0.3, 1.0, 0.45), 1.0, 18.0));

    let day = Sky::default();
    let sky = Sky {
        sun_azimuth: 145.0,
        sun_elevation: 16.0,
        sun_color: v3(1.0, 0.62, 0.45),
        sun_intensity: 1.0,
        sun_halo_color: v3(1.0, 0.3, 0.2),
        glow_exponent: 30.0,
        sun_visible: false,
        dome_color: v3(0.02, 0.005, 0.1),
        horizon_color: v3(1.0, 0.25, 0.18),
        horizon_spread: 0.45,
        cumulus: CloudLayer { enabled: false, ..day.cumulus.clone() },
        stratus: CloudLayer { enabled: false, ..day.stratus.clone() },
        haze: 0.05,
        haze_color: v3(0.55, 0.25, 0.6),
        fog_amount: 0.45,
        fog_height: 7.0,
        fog_color: v3(0.6, 0.45, 0.65),
        ambient_color: v3(0.5, 0.4, 0.7),
        ambient_intensity: 0.5,
        stars: true,
        ..day
    };
    let mut camera = Camera::default();
    camera.fov = 58.0;
    camera.position = v3(-4.0, 30.0, -62.0);
    camera.look_at(v3(4.0, 30.0, 120.0));
    Scene { camera, sky, objects, max_depth: 6, animation: Default::default() }
}
