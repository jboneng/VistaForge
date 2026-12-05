//! Landscape materials: a stack of layers painted from the bottom up, each covering the land
//! where its rules say (altitude, slope, which way the slope faces, ridges and hollows, water
//! flow, wetness, open sky), with edges broken up by noise and, optionally, decided by the
//! layer's own bumps (snow fills the cracks in the rock first).
//!
//! The rules that need a terrain's shape maps (see terrain_maps) see other objects as plain
//! open ground: neither ridge nor hollow, no water running, fairly dry, open to the sky.

use super::math::{smoothstep, v3, Vec3};
use super::noise;
use super::terrain_maps::TerrainData;
use super::texture::{Mapping, TexContext, Texture};

/// A band of values a rule covers, with soft edges. `low` above the range's bottom or `high`
/// below its top cut the band; at the ends of the range the band stays open.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Band {
    pub on: bool,
    pub low: f64,
    pub high: f64,
    /// How wide each edge's fade is, in the rule's own units.
    pub soft: f64,
}

impl Default for Band {
    fn default() -> Self {
        Band { on: false, low: 0.0, high: 1.0, soft: 0.05 }
    }
}

impl Band {
    pub fn new(low: f64, high: f64, soft: f64) -> Band {
        Band { on: true, low, high, soft }
    }

    /// Coverage 0..1 of value `x` in a rule whose values run `min`..`max`.
    pub fn cover(&self, x: f64, min: f64, max: f64) -> f64 {
        if !self.on {
            return 1.0;
        }
        let s = self.soft.max(1e-6);
        let lo = if self.low <= min { 1.0 } else { smoothstep(self.low - s, self.low + s, x) };
        let hi = if self.high >= max { 1.0 } else { 1.0 - smoothstep(self.high - s, self.high + s, x) };
        lo * hi
    }
}

/// Which way a layer's slopes face.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Toward {
    /// A compass direction in degrees (0 = +Z, clockwise seen from above, as the sun's).
    Direction(f64),
    /// Facing the sun: sunlit slopes.
    Sun,
    /// Facing away from the sun: shaded slopes.
    AwayFromSun,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Facing {
    pub on: bool,
    pub toward: Toward,
    /// How far either side of that direction the layer still covers fully, in degrees; it
    /// fades out over as much again.
    pub spread: f64,
}

impl Default for Facing {
    fn default() -> Self {
        Facing { on: false, toward: Toward::AwayFromSun, spread: 60.0 }
    }
}

/// Everything that decides where a layer lies.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Height within the object, 0 its lowest point and 1 its highest.
    pub altitude: Band,
    /// Steepness in degrees: 0 flat, 90 a sheer wall.
    pub slope: Band,
    pub facing: Facing,
    /// Ridges and hollows, -1 (deep hollow) to 1 (sharp ridge). Terrains only.
    pub curvature: Band,
    /// Water flow, 0 (none) to 1 (the main river). Terrains only.
    pub flow: Band,
    /// Wetness, 0 to 1. Terrains only.
    pub wetness: Band,
    /// Open sky, 0 (enclosed) to 1 (open). Terrains only.
    pub open_sky: Band,
    /// How much a noise shifts the edges, so they are ragged instead of smooth bands.
    pub breakup: f64,
    /// The size of that noise's wiggles, in metres.
    pub breakup_size: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            altitude: Band::default(),
            slope: Band { low: 0.0, high: 90.0, soft: 5.0, ..Band::default() },
            facing: Facing::default(),
            curvature: Band { low: -1.0, high: 1.0, soft: 0.1, ..Band::default() },
            flow: Band { soft: 0.1, ..Band::default() },
            wetness: Band { soft: 0.1, ..Band::default() },
            open_sky: Band { soft: 0.1, ..Band::default() },
            breakup: 0.3,
            breakup_size: 8.0,
        }
    }
}

/// One layer: what it looks like, and where it lies.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    pub enabled: bool,
    /// The surface: a texture's colours and pattern, multiplied by `tint`.
    pub texture: Texture,
    pub tint: Vec3,
    /// Bump height of the texture's pattern (as a material's bump).
    pub bump: f64,
    /// Shine and mirror of this layer (wet rock, ice); 0 = none.
    pub specular: f64,
    pub reflection: f64,
    /// Light the layer gives off by itself, as a share of its colour (lava, neon); 0 = none.
    pub glow: f64,
    /// How much the layer covers where all its rules agree, 0..1.
    pub opacity: f64,
    pub rules: Rules,
    /// How much the layer's own pattern decides its edges, 0..1: high spots of the pattern
    /// show first, so snow fills cracks and grass shows through thin sand.
    pub height_blend: f64,
}

impl Default for Layer {
    fn default() -> Self {
        let mut texture = super::presets::texture("Granite");
        texture.mapping = Mapping::Triplanar;
        texture.fade_detail = true;
        texture.scale = 2.0;
        Layer {
            name: "Layer".into(),
            enabled: true,
            texture,
            tint: Vec3::ONE,
            bump: 0.0,
            specular: 0.0,
            reflection: 0.0,
            glow: 0.0,
            opacity: 1.0,
            rules: Rules::default(),
            height_blend: 0.0,
        }
    }
}

impl Layer {
    /// A layer showing library texture `name`, set up for landscapes (three-sided mapping,
    /// fine detail fading out with distance), at `scale`.
    pub fn with_texture(name: &str, texture: &str, scale: f64) -> Layer {
        let mut t = super::presets::texture(texture);
        t.mapping = Mapping::Triplanar;
        t.fade_detail = true;
        t.scale = scale;
        Layer { name: name.into(), texture: t, ..Layer::default() }
    }
}

/// A landscape material: layers from the bottom up.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Landscape {
    pub layers: Vec<Layer>,
}

/// What a layer's rules see at a point.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub world: Vec3,
    pub local: Vec3,
    pub size: Vec3,
    /// World normal (unit).
    pub normal: Vec3,
    /// Height within the object, 0..1.
    pub altitude: f64,
    /// The terrain's shape maps here, or None for other objects.
    pub data: Option<TerrainData>,
    /// The sun's compass direction, in degrees.
    pub sun_azimuth: f64,
    /// How wide a pixel is here, in world units.
    pub pixel: f64,
}

/// The landscape's result at a point.
#[derive(Clone, Copy, Debug)]
pub struct Painted {
    pub color: Vec3,
    pub specular: f64,
    pub reflection: f64,
    /// Bump: how far to tip the normal (already scaled), to subtract from it.
    pub tilt: Vec3,
    /// Light given off by glowing layers.
    pub glow: Vec3,
}

/// The smallest angle between two compass directions, in degrees (0..180).
fn angle_between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

impl Rules {
    /// Coverage 0..1 at a place, with `shift` (-1..1, from the breakup noise) moving each
    /// band's edges.
    pub fn cover(&self, at: &Place, shift: f64) -> f64 {
        let n = at.normal;
        let slope = n.y.clamp(-1.0, 1.0).acos().to_degrees();
        let mut c = self.altitude.cover(at.altitude + shift * 0.08, 0.0, 1.0);
        if c <= 0.0 {
            return 0.0;
        }
        c *= self.slope.cover(slope + shift * 12.0, 0.0, 90.0);
        if c <= 0.0 {
            return 0.0;
        }
        if self.facing.on {
            let horizontal = n.x.hypot(n.z);
            // flat ground faces nowhere: the rule lets go as the ground levels off
            let facing = n.x.atan2(n.z).to_degrees();
            let want = match self.facing.toward {
                Toward::Direction(d) => d,
                Toward::Sun => at.sun_azimuth,
                Toward::AwayFromSun => at.sun_azimuth + 180.0,
            };
            let off = angle_between(facing, want) + shift * 25.0;
            let spread = self.facing.spread.max(1.0);
            let f = 1.0 - smoothstep(spread, spread * 2.0, off);
            let steep = smoothstep(0.05, 0.3, horizontal);
            c *= f * steep + (1.0 - steep);
        }
        // other objects have no shape maps: they count as plain open ground, flat and dry
        let d = at.data.unwrap_or(TerrainData { curvature: 0.0, flow: 0.0, wetness: 0.3, occlusion: 1.0 });
        {
            c *= self.curvature.cover(d.curvature + shift * 0.25, -1.0, 1.0);
            c *= self.flow.cover(d.flow + shift * 0.15, 0.0, 1.0);
            c *= self.wetness.cover(d.wetness + shift * 0.15, 0.0, 1.0);
            c *= self.open_sky.cover(d.occlusion + shift * 0.15, 0.0, 1.0);
        }
        c.clamp(0.0, 1.0)
    }
}

/// The breakup noise, about -1..1, slow at `size` metres with finer wiggles on top.
fn breakup(p: Vec3, size: f64, salt: f64) -> f64 {
    let q = p * (1.0 / size.max(0.01)) + v3(salt * 17.3, salt * 5.1, salt * 11.9);
    let v = noise::smooth3(q) * 0.6 + noise::smooth3(q * 2.7) * 0.3 + noise::smooth3(q * 7.1) * 0.1;
    ((v - 0.5) * 3.0).clamp(-1.0, 1.0)
}

/// Push coverage `c` toward 0 or 1 by the layer's pattern value `v`: where the pattern is
/// high the layer shows first. Coverage 0 and 1 stay as they are.
fn height_blended(c: f64, v: f64, amount: f64) -> f64 {
    if amount <= 0.0 || c <= 0.0 || c >= 1.0 {
        return c;
    }
    let pushed = (c + (v - 0.5) * amount * 4.0 * c * (1.0 - c) * 2.0).clamp(0.0, 1.0);
    // sharpen the edge more the more the pattern decides it
    let k = amount * 0.45;
    smoothstep(k, 1.0 - k, pushed)
}

impl Landscape {
    /// A starting landscape: weathered rock everywhere, scree down the gullies, grass on the
    /// gentle lower ground, and snow on the gentle tops.
    pub fn starter() -> Landscape {
        let mut rock = Layer::with_texture("Rock", "Weathered cliff", 4.0);
        rock.bump = 0.3;
        rock.texture.macro_amount = 0.6;
        rock.texture.macro_size = 120.0;
        let mut scree = Layer::with_texture("Scree", "Scree", 1.0);
        scree.tint = v3(1.05, 0.95, 0.85);
        scree.rules.flow = Band::new(0.35, 1.0, 0.1);
        scree.rules.slope = Band::new(0.0, 50.0, 6.0);
        let mut grass = Layer::with_texture("Grass", "Meadow grass", 1.0);
        grass.texture.macro_amount = 0.8;
        grass.texture.macro_size = 80.0;
        grass.rules.slope = Band::new(0.0, 30.0, 6.0);
        grass.rules.altitude = Band::new(0.0, 0.55, 0.08);
        let mut snow = Layer::with_texture("Snow", "Snow", 3.0);
        snow.rules.altitude = Band::new(0.6, 1.0, 0.06);
        snow.rules.slope = Band::new(0.0, 42.0, 6.0);
        snow.height_blend = 0.5;
        Landscape { layers: vec![rock, scree, grass, snow] }
    }

    /// The landscape presets, each a full stack that works on any terrain (sizes in metres,
    /// for terrains a few hundred metres across).
    pub fn presets() -> Vec<(&'static str, Landscape)> {
        let l = Layer::with_texture;
        vec![
            ("Alpine", {
                let mut rock = l("Rock", "Weathered cliff", 4.0);
                rock.bump = 0.3;
                rock.texture.macro_amount = 0.6;
                rock.texture.macro_size = 120.0;
                let mut scree = l("Scree in the gullies", "Scree", 1.0);
                scree.tint = v3(1.05, 1.0, 0.95);
                scree.rules.flow = Band::new(0.3, 1.0, 0.1);
                scree.rules.slope = Band::new(0.0, 50.0, 6.0);
                let mut grass = l("Alpine grass", "Meadow grass", 1.0);
                grass.tint = v3(0.95, 1.05, 0.85);
                grass.texture.macro_amount = 0.8;
                grass.texture.macro_size = 80.0;
                grass.rules.slope = Band::new(0.0, 30.0, 6.0);
                grass.rules.altitude = Band::new(0.0, 0.5, 0.08);
                let mut shaded = l("Snow on shaded slopes", "Snow", 3.0);
                shaded.rules.altitude = Band::new(0.42, 1.0, 0.06);
                shaded.rules.slope = Band::new(0.0, 48.0, 6.0);
                shaded.rules.facing = Facing { on: true, toward: Toward::AwayFromSun, spread: 70.0 };
                shaded.height_blend = 0.5;
                let mut snow = l("Snow", "Snow", 3.0);
                snow.rules.altitude = Band::new(0.62, 1.0, 0.06);
                snow.rules.slope = Band::new(0.0, 42.0, 6.0);
                snow.height_blend = 0.5;
                Landscape { layers: vec![rock, scree, grass, shaded, snow] }
            }),
            ("Highlands", {
                let mut rock = l("Grey rock", "Granite", 3.0);
                rock.tint = v3(0.78, 0.8, 0.84);
                rock.bump = 0.3;
                let mut heather = l("Heather", "Meadow grass", 1.2);
                heather.tint = v3(1.5, 0.65, 2.2);
                heather.texture.macro_amount = 1.0;
                heather.texture.macro_size = 60.0;
                heather.rules.slope = Band::new(0.0, 46.0, 6.0);
                heather.rules.curvature = Band::new(-1.0, 0.45, 0.1);
                let mut grass = l("Rough grass", "Meadow grass", 1.0);
                grass.tint = v3(1.15, 1.05, 0.7);
                grass.rules.slope = Band::new(0.0, 25.0, 5.0);
                grass.rules.altitude = Band::new(0.0, 0.35, 0.08);
                let mut peat = l("Peat in the hollows", "Grass & dirt", 1.0);
                peat.tint = v3(0.45, 0.35, 0.28);
                peat.rules.wetness = Band::new(0.6, 1.0, 0.1);
                peat.rules.slope = Band::new(0.0, 20.0, 5.0);
                peat.specular = 0.2;
                Landscape { layers: vec![rock, heather, grass, peat] }
            }),
            ("Desert canyon", {
                let mut walls = l("Canyon walls", "Canyon strata", 2.0);
                walls.bump = 0.25;
                walls.texture.macro_amount = 0.5;
                let mut sand = l("Sand", "Sand dunes", 2.0);
                sand.rules.slope = Band::new(0.0, 28.0, 5.0);
                sand.texture.macro_amount = 0.6;
                sand.texture.macro_size = 100.0;
                let mut mud = l("Cracked mud on the flats", "Cracked mud", 1.0);
                mud.rules.slope = Band::new(0.0, 8.0, 3.0);
                mud.rules.wetness = Band::new(0.55, 1.0, 0.1);
                mud.bump = 0.3;
                let mut hollows = l("Sand in the hollows", "Sand dunes", 2.0);
                hollows.tint = v3(1.08, 1.0, 0.9);
                hollows.rules.curvature = Band::new(-1.0, -0.35, 0.1);
                hollows.rules.slope = Band::new(0.0, 40.0, 6.0);
                Landscape { layers: vec![walls, sand, mud, hollows] }
            }),
            ("Volcanic", {
                let mut basalt = l("Basalt", "Cracked mud", 3.0);
                basalt.tint = v3(0.35, 0.33, 0.33);
                basalt.bump = 0.4;
                let mut ash = l("Ash", "Snow", 2.0);
                ash.tint = v3(0.42, 0.4, 0.4);
                ash.rules.slope = Band::new(0.0, 30.0, 6.0);
                ash.texture.macro_amount = 0.7;
                let mut lava = l("Lava in the flow lines", "Lava flow", 1.0);
                lava.rules.flow = Band::new(0.55, 1.0, 0.08);
                lava.glow = 1.2;
                lava.rules.breakup = 0.1;
                Landscape { layers: vec![basalt, ash, lava] }
            }),
            ("Arctic", {
                let mut ice = l("Blue ice on the cliffs", "Weathered cliff", 3.0);
                ice.tint = v3(0.55, 0.88, 1.65);
                ice.specular = 0.6;
                ice.reflection = 0.15;
                let mut snow = l("Snow", "Snow", 3.0);
                snow.rules.slope = Band::new(0.0, 40.0, 6.0);
                snow.height_blend = 0.4;
                let mut scoured = l("Wind-scoured ridges", "Snow", 1.5);
                scoured.tint = v3(0.82, 0.92, 1.05);
                scoured.specular = 0.5;
                scoured.rules.curvature = Band::new(0.35, 1.0, 0.1);
                let mut drifts = l("Drifts in the hollows", "Snow", 5.0);
                drifts.tint = v3(1.03, 1.03, 1.03);
                drifts.rules.curvature = Band::new(-1.0, -0.25, 0.1);
                Landscape { layers: vec![ice, snow, scoured, drifts] }
            }),
            ("Autumn hills", {
                let mut rock = l("Rock", "Granite", 3.0);
                rock.tint = v3(1.05, 0.85, 0.65);
                let mut grass = l("Grass", "Meadow grass", 1.0);
                grass.tint = v3(1.25, 1.1, 0.6);
                grass.rules.slope = Band::new(0.0, 44.0, 6.0);
                grass.texture.macro_amount = 0.7;
                let mut bracken = l("Bracken", "Meadow grass", 1.3);
                bracken.tint = v3(1.9, 0.9, 0.45);
                bracken.rules.slope = Band::new(5.0, 44.0, 5.0);
                bracken.rules.facing = Facing { on: true, toward: Toward::Sun, spread: 80.0 };
                bracken.rules.breakup = 0.6;
                bracken.rules.breakup_size = 25.0;
                let mut field = l("Valley floor", "Grass & dirt", 1.5);
                field.rules.wetness = Band::new(0.65, 1.0, 0.1);
                field.rules.slope = Band::new(0.0, 12.0, 4.0);
                Landscape { layers: vec![rock, grass, bracken, field] }
            }),
            ("Vaporwave", {
                let mut rock = l("Violet rock", "Weathered cliff", 4.0);
                rock.tint = v3(0.75, 0.35, 1.25);
                let mut mid = l("Magenta slopes", "Meadow grass", 1.5);
                mid.tint = v3(2.6, 0.5, 2.0);
                mid.rules.slope = Band::new(0.0, 40.0, 6.0);
                mid.rules.altitude = Band::new(0.0, 0.6, 0.08);
                mid.glow = 0.15;
                let mut cyan = l("Cyan snow", "Snow", 3.0);
                cyan.tint = v3(0.45, 1.05, 1.15);
                cyan.rules.altitude = Band::new(0.58, 1.0, 0.06);
                cyan.rules.slope = Band::new(0.0, 45.0, 6.0);
                cyan.glow = 0.25;
                cyan.height_blend = 0.5;
                let mut lines = l("Neon streams", "Snow", 1.0);
                lines.tint = v3(1.0, 0.35, 0.9);
                lines.rules.flow = Band::new(0.6, 1.0, 0.06);
                lines.glow = 1.0;
                lines.rules.breakup = 0.0;
                Landscape { layers: vec![rock, mid, cyan, lines] }
            }),
        ]
    }

    /// Paint the layers over `base` at a place.
    pub fn paint(&self, at: &Place, base: Vec3, base_specular: f64, base_reflection: f64) -> Painted {
        let mut out = Painted { color: base, specular: base_specular, reflection: base_reflection, tilt: Vec3::ZERO, glow: Vec3::ZERO };
        let ctx = TexContext { altitude: at.altitude, slope: 1.0 - at.normal.y.abs(), footprint: 0.0 };
        // coverage from the rules alone (cheap), then only the layers from the topmost one
        // that hides everything under it are painted (height blending keeps full cover full)
        let mut cover = [0.0f64; 16];
        let n = self.layers.len().min(cover.len());
        let mut from = 0;
        for k in (0..n).rev() {
            let layer = &self.layers[k];
            if !layer.enabled || layer.opacity <= 0.0 {
                continue;
            }
            let r = &layer.rules;
            let shift = if r.breakup > 0.0 { breakup(at.world, r.breakup_size, k as f64) * r.breakup } else { 0.0 };
            cover[k] = r.cover(at, shift) * layer.opacity.clamp(0.0, 1.0);
            if cover[k] >= 1.0 {
                from = k;
                break;
            }
        }
        for (k, layer) in self.layers.iter().enumerate().take(n).skip(from) {
            let mut c = cover[k];
            if c <= 0.0 {
                continue;
            }
            let ts = layer.texture.sample(at.world, at.local, at.size, at.normal, ctx, at.pixel);
            c = height_blended(c, ts.value, layer.height_blend);
            if c <= 0.0 {
                continue;
            }
            out.color = out.color.lerp(ts.color.mul_elem(layer.tint), c);
            out.specular += (layer.specular - out.specular) * c;
            out.reflection += (layer.reflection - out.reflection) * c;
            // a covering layer hides the glow under it too
            out.glow = out.glow * (1.0 - c) + ts.color.mul_elem(layer.tint) * (layer.glow * c);
            // what lies under a covering layer loses its bumps
            out.tilt = out.tilt * (1.0 - c);
            if layer.bump != 0.0 {
                let e = 0.01 * layer.texture.scale.max(1e-6);
                let probe = |d: Vec3| layer.texture.sample(at.world + d, at.local + d * (1.0 / at.size.max_comp().max(1e-9)), at.size, at.normal, ctx, at.pixel).value;
                let g = v3(probe(Vec3::X * e) - ts.value, probe(Vec3::Y * e) - ts.value, probe(Vec3::Z * e) - ts.value);
                let oct = layer.texture.components.first().map_or(4, |c| c.octaves) as f64;
                let g = g / (0.5 / (oct + 1.0) + g.length_sq()).sqrt();
                out.tilt = out.tilt + g * (layer.bump * super::shade::BUMP_K * c);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(normal: Vec3, altitude: f64, data: Option<TerrainData>) -> Place {
        Place { world: v3(3.0, 1.0, 2.0), local: Vec3::ZERO, size: Vec3::ONE, normal: normal.normalized(), altitude, data, sun_azimuth: 90.0, pixel: 0.0 }
    }

    #[test]
    fn bands_cover_inside_and_fade_at_their_edges() {
        let b = Band::new(0.4, 0.6, 0.05);
        assert_eq!(b.cover(0.5, 0.0, 1.0), 1.0);
        assert_eq!(b.cover(0.2, 0.0, 1.0), 0.0);
        assert_eq!(b.cover(0.8, 0.0, 1.0), 0.0);
        assert!((b.cover(0.4, 0.0, 1.0) - 0.5).abs() < 1e-9);
        // open at the ends of the range: a top band covers the very top
        assert_eq!(Band::new(0.7, 1.0, 0.05).cover(1.0, 0.0, 1.0), 1.0);
        assert_eq!(Band::default().cover(-5.0, 0.0, 1.0), 1.0, "off covers everywhere");
    }

    #[test]
    fn slope_and_altitude_rules_on_a_cone() {
        // gentle low ground, a steep wall, a gentle top
        let mut r = Rules { breakup: 0.0, ..Rules::default() };
        r.slope = Band::new(0.0, 30.0, 3.0);
        assert_eq!(r.cover(&place(Vec3::Y, 0.1, None), 0.0), 1.0);
        assert_eq!(r.cover(&place(v3(1.0, 0.3, 0.0), 0.5, None), 0.0), 0.0, "a wall");
        r.altitude = Band::new(0.7, 1.0, 0.03);
        assert_eq!(r.cover(&place(Vec3::Y, 0.1, None), 0.0), 0.0, "below the line");
        assert_eq!(r.cover(&place(Vec3::Y, 0.9, None), 0.0), 1.0, "above it");
    }

    #[test]
    fn facing_rules_follow_the_sun() {
        let mut r = Rules { breakup: 0.0, ..Rules::default() };
        r.facing = Facing { on: true, toward: Toward::AwayFromSun, spread: 45.0 };
        // the sun is at 90 degrees (+X): a slope facing -X is shaded, one facing +X sunlit
        let shaded = r.cover(&place(v3(-1.0, 1.0, 0.0), 0.5, None), 0.0);
        let sunny = r.cover(&place(v3(1.0, 1.0, 0.0), 0.5, None), 0.0);
        assert_eq!(shaded, 1.0);
        assert_eq!(sunny, 0.0);
        r.facing.toward = Toward::Direction(0.0);
        assert_eq!(r.cover(&place(v3(0.0, 1.0, 1.0), 0.5, None), 0.0), 1.0, "facing +Z");
    }

    #[test]
    fn shape_rules_apply_on_terrains_only() {
        let mut r = Rules { breakup: 0.0, ..Rules::default() };
        r.curvature = Band::new(0.3, 1.0, 0.05);
        let ridge = TerrainData { curvature: 0.8, flow: 0.0, wetness: 0.2, occlusion: 1.0 };
        let hollow = TerrainData { curvature: -0.6, flow: 0.7, wetness: 0.9, occlusion: 0.6 };
        assert_eq!(r.cover(&place(Vec3::Y, 0.5, Some(ridge)), 0.0), 1.0);
        assert_eq!(r.cover(&place(Vec3::Y, 0.5, Some(hollow)), 0.0), 0.0);
        assert_eq!(r.cover(&place(Vec3::Y, 0.5, None), 0.0), 0.0, "a rock with no shape maps is no ridge");
        r.curvature = Band::new(-0.2, 0.2, 0.05);
        assert_eq!(r.cover(&place(Vec3::Y, 0.5, None), 0.0), 1.0, "but plain ground");
        r.curvature = Band::default();
        r.flow = Band::new(0.5, 1.0, 0.05);
        assert_eq!(r.cover(&place(Vec3::Y, 0.5, Some(hollow)), 0.0), 1.0);
        assert_eq!(r.cover(&place(Vec3::Y, 0.5, Some(ridge)), 0.0), 0.0);
    }

    #[test]
    fn breakup_moves_the_edges_and_height_blend_keeps_full_cover() {
        let mut r = Rules::default();
        r.altitude = Band::new(0.5, 1.0, 0.02);
        r.breakup = 1.0;
        // right on the line, the noise decides: some points in, some out
        let covers: Vec<f64> = (0..60)
            .map(|k| {
                let mut p = place(Vec3::Y, 0.5, None);
                p.world = v3(k as f64 * 3.1, 0.0, k as f64 * 1.7);
                r.cover(&p, breakup(p.world, r.breakup_size, 0.0))
            })
            .collect();
        assert!(covers.iter().any(|c| *c > 0.9) && covers.iter().any(|c| *c < 0.1));
        assert_eq!(height_blended(1.0, 0.1, 1.0), 1.0);
        assert_eq!(height_blended(0.0, 0.9, 1.0), 0.0);
        // half covered: high spots of the pattern show, low spots don't
        assert!(height_blended(0.5, 0.9, 1.0) > 0.9 && height_blended(0.5, 0.1, 1.0) < 0.1);
    }

    #[test]
    fn a_landscape_material_saves_and_loads() {
        let m = crate::engine::scene::Material { landscape: Some(Landscape::starter()), ..Default::default() };
        let json = serde_json::to_string(&m).unwrap();
        let back: crate::engine::scene::Material = serde_json::from_str(&json).unwrap();
        let (a, b) = (m.landscape.unwrap(), back.landscape.unwrap());
        assert_eq!(a.layers.len(), b.layers.len());
        assert_eq!(a.layers[3].rules, b.layers[3].rules);
        assert_eq!(a.layers[1].texture.name, b.layers[1].texture.name);
        // a plain material writes nothing about landscapes, and reads back without one
        let plain = serde_json::to_string(&crate::engine::scene::Material::default()).unwrap();
        assert!(!plain.contains("landscape"));
        let p: crate::engine::scene::Material = serde_json::from_str(&plain).unwrap();
        assert!(p.landscape.is_none());
    }

    #[test]
    fn every_preset_paints_its_own_look_on_a_terrain() {
        let mut hf = crate::engine::terrain::HeightField::generate(96, crate::engine::terrain::TerrainStyle::Mountains, 5);
        hf.erode_water(1.0, 3);
        let maps = hf.maps();
        // a few places: a low gentle spot, a steep wall, a high gentle top, a stream bed
        let spots = [(Vec3::Y, 0.15, 0.3, 0.3), (v3(1.0, 0.3, 0.2), 0.45, 0.6, 0.4), (Vec3::Y, 0.9, 0.5, 0.5), (v3(0.1, 1.0, 0.0), 0.3, 0.7, 0.8)];
        let mut looks = Vec::new();
        for (name, ls) in Landscape::presets() {
            assert!(!ls.layers.is_empty(), "{name}");
            let mut sum = Vec3::ZERO;
            for (n, alt, u, v) in spots {
                let mut at = place(n, alt, Some(maps.at(u, v)));
                at.world = v3(u * 400.0, alt * 100.0, v * 400.0);
                let p = ls.paint(&at, Vec3::ZERO, 0.0, 0.0);
                assert!(p.color.x.is_finite() && p.color.max_comp() > 0.02, "{name} paints nothing at {alt}");
                sum = sum + p.color;
            }
            looks.push((name, sum));
        }
        // no two presets look alike
        for (i, (a, ca)) in looks.iter().enumerate() {
            for (b, cb) in looks.iter().skip(i + 1) {
                assert!((*ca - *cb).length() > 0.1, "{a} and {b} look the same");
            }
        }
        // the presets are in the material library, as landscapes
        let lib = crate::engine::presets::material_library();
        assert_eq!(lib.iter().filter(|(_, m)| m.landscape.is_some()).count(), 7);
    }

    #[test]
    fn a_glowing_layer_glows_only_where_it_lies() {
        let mut lava = Layer::with_texture("Lava", "Lava flow", 1.0);
        lava.glow = 1.0;
        lava.rules.breakup = 0.0;
        lava.rules.flow = Band::new(0.5, 1.0, 0.05);
        let ls = Landscape { layers: vec![lava] };
        let river = TerrainData { curvature: -0.5, flow: 0.9, wetness: 0.9, occlusion: 0.8 };
        let slope = TerrainData { flow: 0.1, ..river };
        assert!(ls.paint(&place(Vec3::Y, 0.3, Some(river)), Vec3::ZERO, 0.0, 0.0).glow.max_comp() > 0.0);
        assert_eq!(ls.paint(&place(Vec3::Y, 0.3, Some(slope)), Vec3::ZERO, 0.0, 0.0).glow, Vec3::ZERO);
    }

    #[test]
    fn layers_paint_bottom_up() {
        let mut ls = Landscape::starter();
        for l in &mut ls.layers {
            l.rules.breakup = 0.0;
            l.texture.components.truncate(1);
            l.texture.components[0].octaves = 0;
        }
        let low_flat = ls.paint(&place(Vec3::Y, 0.1, None), Vec3::ZERO, 0.0, 0.0).color;
        let wall = ls.paint(&place(v3(1.0, 0.2, 0.0), 0.4, None), Vec3::ZERO, 0.0, 0.0).color;
        let top = ls.paint(&place(Vec3::Y, 0.95, None), Vec3::ZERO, 0.0, 0.0).color;
        assert!(low_flat.y > low_flat.x && low_flat.y > low_flat.z, "grass is green: {low_flat:?}");
        assert!((wall.x - wall.y).abs() < 0.15, "rock is grey: {wall:?}");
        assert!(top.x > 0.6 && top.z >= top.x * 0.95, "snow is white: {top:?}");
    }
}
