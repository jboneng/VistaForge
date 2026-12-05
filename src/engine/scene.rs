//! Scene description: camera, sky, objects, materials and lights. See MECHANICS.md.

use super::camera::Camera;
use super::image_map::Maps;
use super::mesh::Mesh;
use std::sync::Arc;
use super::math::{v3, Mat3, Vec3};
use super::sky::Sky;
use super::terrain::HeightField;
use super::texture::Texture;

/// Primitive shapes, all defined in a local unit space (radius / half-size 1),
/// then placed by the object's transform.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum Shape {
    Sphere,
    Cube,
    /// Cylinder along local Y, radius 1, from y = -1 to 1.
    Cylinder,
    /// Cone along local Y, base radius 1 at y = -1, apex at y = 1.
    Cone,
    /// Square pyramid, base 2x2 at y = -1, apex at y = 1.
    Pyramid,
    /// Torus in local XZ plane; `minor` is the tube radius relative to the major radius 1.
    Torus { minor: f64 },
    /// Flat disc in local XZ, radius 1.
    Disc,
    /// Flat square in local XZ, half-size 1.
    Square,
    /// Infinite horizontal plane at local y = 0 (ground, water or cloud plane).
    Plane,
    /// Height-field terrain over local x,z in -1..1, height 0..1 in local y.
    Terrain(Box<HeightField>),
    /// Triangle model (imported OBJ or built-in), fitted into -1..1 on every axis.
    Mesh(Arc<Mesh>),
    /// Metaballs: soft parts that melt together, fitted into -1..1 on every axis.
    Blob(Box<super::blob::Blob>),
    /// Many copies of shared models (a scatter kept as one object), fitted into -1..1 on
    /// every axis.
    Instances(Arc<super::instances::Instances>),
}

impl Shape {
    pub fn label(&self) -> &'static str {
        match self {
            Shape::Sphere => "Sphere",
            Shape::Cube => "Cube",
            Shape::Cylinder => "Cylinder",
            Shape::Cone => "Cone",
            Shape::Pyramid => "Pyramid",
            Shape::Torus { .. } => "Torus",
            Shape::Disc => "Disc",
            Shape::Square => "Square",
            Shape::Plane => "Plane",
            Shape::Terrain(_) => "Terrain",
            Shape::Mesh(_) => "Model",
            Shape::Blob(_) => "Metaballs",
            Shape::Instances(_) => "Scattered copies",
        }
    }
    pub fn is_infinite(&self) -> bool {
        matches!(self, Shape::Plane)
    }
}

/// How an object takes part in boolean combinations.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Boolean {
    Neutral,
    /// Solid that other negative objects can cut.
    Positive,
    /// Removes volume from positive objects of the same group; never drawn itself.
    Negative,
    /// Only the overlap with other intersecting objects of the group is kept.
    Intersect,
}

/// The amounts of a material that follow its texture: each one ticked is its setting times
/// the texture's value at the point (a rock that mirrors only along its veins).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TexAmounts {
    pub diffuse: bool,
    pub ambient: bool,
    pub specular: bool,
    pub metallic: bool,
    pub transparency: bool,
    pub reflection: bool,
    /// The texture cuts the surface out: solid where its value is high, gone where it is
    /// low (a cage, a net, lace), whatever the transparency setting.
    pub cut_out: bool,
}


/// What a texture drives in a material: the diffuse and ambient colours, the bumps, and the
/// amounts that follow its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TexUse {
    pub diffuse: bool,
    pub ambient: bool,
    pub bump: bool,
    pub amounts: TexAmounts,
}

/// Material channels. Colours are 0..1, values 0..1 unless noted.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Material {
    pub diffuse_color: Vec3,
    pub ambient_color: Vec3,
    pub specular_color: Vec3,
    pub transparent_color: Vec3,
    pub volume_color: Vec3,
    pub diffuse: f64,
    pub ambient: f64,
    pub specular: f64,
    /// Highlight sharpness, larger = tighter highlight.
    pub specular_exponent: f64,
    /// 0 = highlight takes the light's colour, 1 = highlight takes the surface colour.
    pub metallic: f64,
    pub transparency: f64,
    pub reflection: f64,
    /// Index of refraction, 1 = no bending.
    pub refraction: f64,
    /// How much the bending differs between colours, splitting white light into a rainbow
    /// (prisms, crystal, diamonds). 0 = none.
    pub dispersion: f64,
    /// A thin film on the surface (soap bubbles, oil on water, beetle shells, CDs): colours
    /// that shift with the angle it is seen from. 0 = none.
    pub iridescence: f64,
    /// Thickness of that film in nanometres: thinner gives pale golds and blues, thicker
    /// gives repeating rainbows.
    pub film: f64,
    /// Bump height scale.
    pub bump: f64,
    /// Optional procedural texture that drives colour / bump.
    pub texture: Option<Texture>,
    /// Texture drives the diffuse colour.
    pub tex_diffuse: bool,
    /// Texture drives bump.
    pub tex_bump: bool,
    /// Texture drives the ambient colour.
    pub tex_ambient: bool,
    /// The amounts the texture's value scales.
    pub tex_amounts: TexAmounts,
    /// A second procedural texture, laid over the first: bumps from one pattern on colours
    /// from another. Where both drive a colour the second one shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture_b: Option<Texture>,
    /// What the second texture drives.
    pub tex_b: TexUse,
    /// Receives shadows.
    pub receive_shadows: bool,
    pub cast_shadows: bool,
    /// Light the surface gives off by itself, independent of any lamp (neon, screens).
    pub glow_color: Vec3,
    pub glow: f64,
    /// Pictures that drive colour, bump, normals, shine, reflection, transparency and glow.
    pub maps: Maps,
    /// Reflection grows toward 1 at grazing angles, like polished floors, water and glass
    /// (`reflection` is the amount seen straight on); the surface's own colour gives way to it.
    pub fresnel: bool,
    /// Seen through no haze or fog: the surface keeps its own colour however far away it is
    /// (backdrop suns and moons, far signs). Off for ordinary surfaces.
    pub no_haze: bool,
    /// A soft mass instead of a surface (smoke, clouds, fire); None = an ordinary surface.
    pub volume: Option<super::volume::Volume>,
    /// A landscape material: layers placed by altitude, slope, facing and the land's shape,
    /// painted over everything above (None = an ordinary material).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landscape: Option<super::landscape::Landscape>,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            diffuse_color: v3(0.75, 0.75, 0.75),
            ambient_color: v3(0.75, 0.75, 0.75),
            specular_color: v3(1.0, 1.0, 1.0),
            transparent_color: v3(1.0, 1.0, 1.0),
            volume_color: v3(1.0, 1.0, 1.0),
            diffuse: 0.8,
            ambient: 0.25,
            specular: 0.0,
            specular_exponent: 20.0,
            metallic: 0.0,
            transparency: 0.0,
            reflection: 0.0,
            refraction: 1.0,
            dispersion: 0.0,
            iridescence: 0.0,
            film: 420.0,
            bump: 0.0,
            texture: None,
            tex_diffuse: false,
            tex_bump: false,
            tex_ambient: false,
            tex_amounts: TexAmounts::default(),
            texture_b: None,
            tex_b: TexUse::default(),
            receive_shadows: true,
            cast_shadows: true,
            glow_color: v3(1.0, 1.0, 1.0),
            glow: 0.0,
            maps: Maps::default(),
            fresnel: false,
            no_haze: false,
            volume: None,
            landscape: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LightKind {
    /// Radial point light.
    Point,
    /// Cone spotlight pointing down local -Y, with soft edge.
    Spot { angle_deg: f64 },
    /// Square spotlight pointing down local -Y: a pyramid of light that spreads from the
    /// lamp, `angle_deg` from its axis to the middle of each side.
    Pyramid { angle_deg: f64 },
    /// Light shining down local -Y through a square.
    Square,
    /// Parallel light down local -Y in a cylinder.
    Parallel,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Light {
    pub kind: LightKind,
    pub color: Vec3,
    pub intensity: f64,
    /// Fall-off: 0 = none, 1 = linear, 2 = inverse square.
    pub falloff: u8,
    /// Reference distance: at this distance a falling-off light gives its full intensity.
    pub range: f64,
    /// Edge softness of spot / square / parallel beams: 0 = hard edge, 1 = linear, more = softer.
    pub edge: f64,
    pub cast_shadows: bool,
    /// Draw the light as a glowing ball in the picture.
    pub visible: bool,
    /// Volume light: the air in the light's beam glows, so the beam itself shows, with the
    /// shadows of objects cutting through it. 0 = off.
    #[serde(default)]
    pub beam: f64,
    /// How big the light is (world units across): with soft shadows on, a bigger light gives
    /// softer shadow edges. Square and parallel lights use it as a slight spread.
    #[serde(default = "one")]
    pub size: f64,
    /// A picture the light shines through (a gel): blinds, leaves, stained glass.
    #[serde(default)]
    pub gel: Option<Gel>,
}

/// A picture in front of a spot, square or parallel light: its colours tint the light and its
/// dark parts block it, on surfaces and in the light's beam.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Gel {
    /// Picture file, or a "builtin:" gel.
    pub path: String,
    /// Size of the picture across the light (1 = once across; smaller repeats it).
    pub size: f64,
    /// Turn of the picture round the light's axis (degrees).
    pub turn: f64,
}

impl Default for Gel {
    fn default() -> Self {
        Gel { path: "builtin:gel-blinds".into(), size: 1.0, turn: 0.0 }
    }
}

fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Transform {
    /// Position in the world.
    pub position: Vec3,
    /// Rotation, degrees about X, Y, Z.
    pub rotation: Vec3,
    /// Size (scale of the unit primitive).
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            position: Vec3::ZERO,
            rotation: Vec3::ZERO,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    /// Local -> world linear part (rotation * scale).
    pub fn matrix(&self) -> Mat3 {
        Mat3::euler_deg(self.rotation) * Mat3::scale(self.scale)
    }

    /// The factors to multiply `scale` by (along the object's own axes) so the object grows by
    /// `f` along the world's x, y and z. Exact when the object's axes line up with the world's
    /// (any quarter turns); for other angles each own axis takes the stretch of the world
    /// directions it points along, as a turned object can't be sheared.
    pub fn local_factors(&self, f: Vec3) -> Vec3 {
        let r = Mat3::euler_deg(self.rotation);
        let along = |k: usize| {
            let d = v3(r.m[0][k], r.m[1][k], r.m[2][k]);
            ((d.x * f.x).powi(2) + (d.y * f.y).powi(2) + (d.z * f.z).powi(2)).sqrt()
        };
        v3(along(0), along(1), along(2))
    }
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Object {
    pub name: String,
    pub shape: Shape,
    pub transform: Transform,
    pub material: Material,
    #[serde(default = "neutral")]
    pub boolean: Boolean,
    /// Objects with the same non-zero group take part in the same boolean.
    #[serde(default)]
    pub group: u32,
    /// Objects with the same non-zero assembly were put together with Group Objects: they
    /// select, move, turn and size as one object. Separate from the boolean `group`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub assembly: u32,
    /// Light emitted by this object, if it is a light.
    #[serde(default)]
    pub light: Option<Light>,
    #[serde(default)]
    pub hidden: bool,
    /// Materials of a model's parts (one per OBJ material); empty for single-material objects.
    #[serde(default)]
    pub parts: Vec<Material>,
    /// Waves on a water plane (only planes use them); None = a flat surface.
    #[serde(default)]
    pub waves: Option<super::waves::Waves>,
    /// Particles this object emits (it is then drawn as its particles, not as a shape).
    #[serde(default)]
    pub particles: Option<super::particles::Particles>,
    /// 3D text this object was made from (its shape is the text's mesh), kept so the text
    /// can be edited.
    #[serde(default)]
    pub text: Option<super::text3d::Text3d>,
    /// The Tree Lab settings this object was grown from (its shape is the tree's mesh).
    #[serde(default)]
    pub tree: Option<super::tree::Tree>,
    /// The rock settings this object was made from (its shape is the rock's mesh).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rock: Option<super::rock::Rock>,
    /// The grass settings this tuft was made from (its shape is the tuft's mesh).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grass: Option<super::grass::Grass>,
    /// The lathe settings this object was spun from (its shape is the lathe's mesh).
    #[serde(default)]
    pub lathe: Option<super::lathe::Lathe>,
    /// The sweep settings this object was made from (its shape is the sweep's mesh).
    #[serde(default)]
    pub sweep: Option<super::lathe::Sweep>,
    /// Animation keys: where the object is, how it is turned and sized, at moments in time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<super::animation::Key<Transform>>,
    /// Animation of its look and light, one track per property (glow, colours, picture maps,
    /// a light's intensity...).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<super::track::Track>,
    /// Keys of glow, glow picture strength and picture offset together, as scenes kept them
    /// before tracks: read from old files, turned into tracks on loading, never written.
    #[serde(default, skip_serializing)]
    pub material_keys: Vec<super::animation::Key<super::animation::MaterialPose>>,
    /// The motion path the object rides (its keys then hold its offset from the path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<super::path::Follow>,
}

impl Object {
    pub fn new(name: &str, shape: Shape) -> Object {
        Object {
            name: name.to_string(),
            shape,
            transform: Transform::default(),
            material: Material::default(),
            boolean: Boolean::Neutral,
            group: 0,
            assembly: 0,
            light: None,
            hidden: false,
            parts: Vec::new(),
            waves: None,
            particles: None,
            text: None,
            tree: None,
            rock: None,
            grass: None,
            lathe: None,
            sweep: None,
            keys: Vec::new(),
            tracks: Vec::new(),
            material_keys: Vec::new(),
            follow: None,
        }
    }
    pub fn at(mut self, p: Vec3) -> Self {
        self.transform.position = p;
        self
    }
    pub fn scaled(mut self, s: Vec3) -> Self {
        self.transform.scale = s;
        self
    }
    pub fn rotated(mut self, r: Vec3) -> Self {
        self.transform.rotation = r;
        self
    }
    pub fn with_material(mut self, m: Material) -> Self {
        self.material = m;
        self
    }
    /// Move the object, and its animation with it.
    pub fn move_by(&mut self, d: Vec3) {
        self.transform.position = self.transform.position + d;
        for k in &mut self.keys {
            k.value.position = k.value.position + d;
        }
    }
    /// Material of one part of a model (the object's own material otherwise).
    pub fn part_material(&self, part: usize) -> &Material {
        self.parts.get(part).unwrap_or(&self.material)
    }
}

fn neutral() -> Boolean {
    Boolean::Neutral
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    pub camera: Camera,
    pub sky: Sky,
    pub objects: Vec<Object>,
    /// Maximum recursion depth for reflection / refraction rays.
    pub max_depth: u32,
    /// Camera and sun keys and the animation settings.
    #[serde(default)]
    pub animation: super::animation::Animation,
}

impl Scene {
    /// Rebuild what is derived after loading a scene file (terrain lookup tables), and bring
    /// animation saved the old way up to date.
    pub fn after_load(&mut self) {
        for o in &mut self.objects {
            if let Shape::Terrain(hf) = &mut o.shape {
                hf.after_load();
            }
            super::track::upgrade(o);
        }
        // scatters kept as one object are saved as their recipe: place their copies again
        super::scatter::restore(self);
    }

    pub fn lights(&self) -> impl Iterator<Item = (usize, &Object, &Light)> {
        self.objects
            .iter()
            .enumerate()
            .filter_map(|(i, o)| o.light.as_ref().filter(|_| !o.hidden).map(|l| (i, o, l)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn local_factors_unturned_are_the_world_factors() {
        let t = Transform::default();
        assert!(close(t.local_factors(v3(2.0, 3.0, 4.0)), v3(2.0, 3.0, 4.0)));
    }

    #[test]
    fn local_factors_follow_a_quarter_turn() {
        // a quarter turn about y lays the object's x along the world's z and back
        let t = Transform { rotation: v3(0.0, 90.0, 0.0), ..Transform::default() };
        assert!(close(t.local_factors(v3(2.0, 3.0, 4.0)), v3(4.0, 3.0, 2.0)));
    }

    #[test]
    fn local_factors_keep_uniform_growth_uniform() {
        let t = Transform { rotation: v3(23.0, 41.0, -67.0), ..Transform::default() };
        assert!(close(t.local_factors(Vec3::splat(1.5)), Vec3::splat(1.5)));
    }
}
