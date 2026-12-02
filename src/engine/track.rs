//! Tracks: animation keys for one property each (a material's glow, a light's colour...).
//!
//! An object's place, turn and size keep their own keys (`Object::keys`). Everything else that
//! can change over time is a `Track`: the property it drives and its keys. Each property has
//! its own track, so keying one leaves the others free to edit. Tracks use the same curves as
//! every other key (smooth through the keys, or straight lines at an even speed).

use super::animation::{sample, Channels, Key};
use super::scene::Object;
use serde::{Deserialize, Serialize};

/// The numbers a property holds (one for a value, two for a picture offset, three for a colour).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Values(pub Vec<f64>);

impl Channels for Values {
    fn read(&self) -> Vec<f64> {
        self.0.clone()
    }
    fn write(&mut self, v: &[f64]) {
        self.0 = v.to_vec();
    }
    fn angles() -> &'static [usize] {
        // turns of a picture map may go round and round on purpose
        &[]
    }
}

/// A property of an object that can be animated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Prop {
    // material colours
    DiffuseColor,
    AmbientColor,
    SpecularColor,
    TransparentColor,
    GlowColor,
    // material values
    Diffusion,
    Ambience,
    Specularity,
    SpecularHalo,
    Metallicity,
    Transparency,
    Reflection,
    Refraction,
    Dispersion,
    Iridescence,
    Film,
    Bump,
    Glow,
    // picture maps
    MapGlow,
    MapOffset,
    MapTile,
    MapRotation,
    // lights
    LightColor,
    LightIntensity,
    LightRange,
    LightEdge,
    LightSize,
    LightBeam,
    // volume colour (after the lights: older scenes keep their numbering)
    VolumeColor,
    // the overall size of the first and second procedural textures (larger is coarser)
    TextureScale,
    TextureBScale,
}

impl Prop {
    pub const ALL: [Prop; 31] = [
        Prop::DiffuseColor,
        Prop::AmbientColor,
        Prop::SpecularColor,
        Prop::TransparentColor,
        Prop::GlowColor,
        Prop::Diffusion,
        Prop::Ambience,
        Prop::Specularity,
        Prop::SpecularHalo,
        Prop::Metallicity,
        Prop::Transparency,
        Prop::Reflection,
        Prop::Refraction,
        Prop::Dispersion,
        Prop::Iridescence,
        Prop::Film,
        Prop::Bump,
        Prop::Glow,
        Prop::MapGlow,
        Prop::MapOffset,
        Prop::MapTile,
        Prop::MapRotation,
        Prop::LightColor,
        Prop::LightIntensity,
        Prop::LightRange,
        Prop::LightEdge,
        Prop::LightSize,
        Prop::LightBeam,
        Prop::VolumeColor,
        Prop::TextureScale,
        Prop::TextureBScale,
    ];

    /// The name shown on the timeline.
    pub fn label(self) -> &'static str {
        match self {
            Prop::DiffuseColor => "Diffuse colour",
            Prop::AmbientColor => "Ambient colour",
            Prop::SpecularColor => "Specular colour",
            Prop::TransparentColor => "Transparent colour",
            Prop::GlowColor => "Glow colour",
            Prop::Diffusion => "Diffusion",
            Prop::Ambience => "Ambience",
            Prop::Specularity => "Specularity",
            Prop::SpecularHalo => "Specular halo",
            Prop::Metallicity => "Metallicity",
            Prop::Transparency => "Transparency",
            Prop::Reflection => "Reflection",
            Prop::Refraction => "Refraction",
            Prop::Dispersion => "Dispersion",
            Prop::Iridescence => "Iridescence",
            Prop::Film => "Film",
            Prop::Bump => "Bump",
            Prop::Glow => "Glow",
            Prop::MapGlow => "Glow picture",
            Prop::MapOffset => "Picture shift",
            Prop::MapTile => "Picture repeat",
            Prop::MapRotation => "Picture turn",
            Prop::LightColor => "Light colour",
            Prop::LightIntensity => "Light intensity",
            Prop::LightRange => "Light reach",
            Prop::LightEdge => "Light edge",
            Prop::LightSize => "Light size",
            Prop::LightBeam => "Light beam",
            Prop::VolumeColor => "Volume colour",
            Prop::TextureScale => "Texture size",
            Prop::TextureBScale => "Second texture size",
        }
    }

    /// The property's value on `o`, or None when `o` has no such thing (a light property of
    /// an object that is not a light, the glow picture of a material without one).
    pub fn read(self, o: &Object) -> Option<Values> {
        let m = &o.material;
        let c = |v: super::math::Vec3| Some(Values(vec![v.x, v.y, v.z]));
        let one = |x: f64| Some(Values(vec![x]));
        let l = o.light.as_ref();
        match self {
            Prop::DiffuseColor => c(m.diffuse_color),
            Prop::AmbientColor => c(m.ambient_color),
            Prop::SpecularColor => c(m.specular_color),
            Prop::TransparentColor => c(m.transparent_color),
            Prop::GlowColor => c(m.glow_color),
            Prop::Diffusion => one(m.diffuse),
            Prop::Ambience => one(m.ambient),
            Prop::Specularity => one(m.specular),
            Prop::SpecularHalo => one(m.specular_exponent),
            Prop::Metallicity => one(m.metallic),
            Prop::Transparency => one(m.transparency),
            Prop::Reflection => one(m.reflection),
            Prop::Refraction => one(m.refraction),
            Prop::Dispersion => one(m.dispersion),
            Prop::Iridescence => one(m.iridescence),
            Prop::Film => one(m.film),
            Prop::Bump => one(m.bump),
            Prop::Glow => one(m.glow),
            Prop::MapGlow => m.maps.glow.as_ref().map(|g| Values(vec![g.strength])),
            Prop::MapOffset => Some(Values(vec![m.maps.offset.0, m.maps.offset.1])),
            Prop::MapTile => Some(Values(vec![m.maps.tile.0, m.maps.tile.1])),
            Prop::MapRotation => one(m.maps.rotation),
            Prop::LightColor => l.and_then(|l| c(l.color)),
            Prop::LightIntensity => l.and_then(|l| one(l.intensity)),
            Prop::LightRange => l.and_then(|l| one(l.range)),
            Prop::LightEdge => l.and_then(|l| one(l.edge)),
            Prop::LightSize => l.and_then(|l| one(l.size)),
            Prop::LightBeam => l.and_then(|l| one(l.beam)),
            Prop::VolumeColor => c(m.volume_color),
            Prop::TextureScale => m.texture.as_ref().and_then(|t| one(t.scale)),
            Prop::TextureBScale => m.texture_b.as_ref().and_then(|t| one(t.scale)),
        }
    }

    /// Put a value into `o` (kept inside the range the property allows).
    pub fn write(self, o: &mut Object, v: &Values) {
        let x = |k: usize| v.0.get(k).copied().unwrap_or(0.0);
        let col = || super::math::v3(x(0).max(0.0), x(1).max(0.0), x(2).max(0.0));
        let unit = || x(0).clamp(0.0, 1.0);
        let pos = || x(0).max(0.0);
        let m = &mut o.material;
        match self {
            Prop::DiffuseColor => m.diffuse_color = col(),
            Prop::AmbientColor => m.ambient_color = col(),
            Prop::SpecularColor => m.specular_color = col(),
            Prop::TransparentColor => m.transparent_color = col(),
            Prop::GlowColor => m.glow_color = col(),
            Prop::VolumeColor => m.volume_color = col(),
            Prop::TextureScale => {
                if let Some(t) = &mut m.texture {
                    t.scale = x(0).max(1e-4);
                }
            }
            Prop::TextureBScale => {
                if let Some(t) = &mut m.texture_b {
                    t.scale = x(0).max(1e-4);
                }
            }
            Prop::Diffusion => m.diffuse = unit(),
            Prop::Ambience => m.ambient = unit(),
            Prop::Specularity => m.specular = unit(),
            Prop::SpecularHalo => m.specular_exponent = x(0).max(1.0),
            Prop::Metallicity => m.metallic = unit(),
            Prop::Transparency => m.transparency = unit(),
            Prop::Reflection => m.reflection = unit(),
            Prop::Refraction => m.refraction = x(0).clamp(1.0, 3.0),
            Prop::Dispersion => m.dispersion = pos(),
            Prop::Iridescence => m.iridescence = unit(),
            Prop::Film => m.film = x(0).max(1.0),
            Prop::Bump => m.bump = x(0),
            Prop::Glow => m.glow = pos(),
            Prop::MapGlow => {
                if let Some(g) = &mut m.maps.glow {
                    g.strength = pos();
                }
            }
            Prop::MapOffset => m.maps.offset = (x(0), x(1)),
            Prop::MapTile => m.maps.tile = (x(0).max(0.01), x(1).max(0.01)),
            Prop::MapRotation => m.maps.rotation = x(0),
            _ => {
                if let Some(l) = &mut o.light {
                    match self {
                        Prop::LightColor => l.color = col(),
                        Prop::LightIntensity => l.intensity = pos(),
                        Prop::LightRange => l.range = x(0).max(0.01),
                        Prop::LightEdge => l.edge = pos(),
                        Prop::LightSize => l.size = pos(),
                        Prop::LightBeam => l.beam = pos(),
                        _ => {}
                    }
                }
            }
        }
    }
}

/// One property's keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub prop: Prop,
    pub keys: Vec<Key<Values>>,
}

/// The keys of `o`'s track for `prop`, if it has one.
pub fn keys_of(o: &Object, prop: Prop) -> Option<&Vec<Key<Values>>> {
    o.tracks.iter().find(|t| t.prop == prop).map(|t| &t.keys)
}

/// The keys of `o`'s track for `prop`, made when there is none yet.
pub fn keys_mut(o: &mut Object, prop: Prop) -> &mut Vec<Key<Values>> {
    if let Some(k) = o.tracks.iter().position(|t| t.prop == prop) {
        return &mut o.tracks[k].keys;
    }
    o.tracks.push(Track { prop, keys: Vec::new() });
    &mut o.tracks.last_mut().expect("just pushed").keys
}

/// Drop tracks that have lost all their keys.
pub fn tidy(o: &mut Object) {
    o.tracks.retain(|t| !t.keys.is_empty());
}

/// Set every tracked property of `o` to its value at time `t`.
pub fn apply(o: &mut Object, t: f64) {
    for k in 0..o.tracks.len() {
        if let Some(v) = sample(&o.tracks[k].keys, t) {
            let prop = o.tracks[k].prop;
            prop.write(o, &v);
        }
    }
}

/// Scenes saved before tracks kept glow, glow picture strength and picture offset in one
/// set of keys: turn those into a track each (only the ones that change).
pub fn upgrade(o: &mut Object) {
    if o.material_keys.is_empty() {
        return;
    }
    let old = std::mem::take(&mut o.material_keys);
    let parts: [(Prop, fn(&super::animation::MaterialPose) -> Vec<f64>); 3] = [
        (Prop::Glow, |p| vec![p.glow]),
        (Prop::MapGlow, |p| vec![p.map_glow]),
        (Prop::MapOffset, |p| vec![p.offset.0, p.offset.1]),
    ];
    for (prop, get) in parts {
        let first = get(&old[0].value);
        if old.iter().all(|k| get(&k.value) == first) {
            continue;
        }
        let keys = old.iter().map(|k| Key { time: k.time, value: Values(get(&k.value)), linear: k.linear }).collect();
        o.tracks.retain(|t| t.prop != prop);
        o.tracks.push(Track { prop, keys });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::animation::{set_key, MaterialPose};
    use crate::engine::image_map::{MapSlot, Maps};
    use crate::engine::math::v3;
    use crate::engine::scene::{Light, LightKind, Material, Shape};

    fn glowing() -> Object {
        Object::new("o", Shape::Sphere).with_material(Material {
            glow: 0.5,
            maps: Maps { glow: Some(MapSlot { strength: 1.0, ..MapSlot::new("builtin:neon-grid") }), ..Maps::default() },
            ..Material::default()
        })
    }

    #[test]
    fn every_property_reads_back_what_it_writes() {
        let mut o = glowing();
        o.light = Some(Light { kind: LightKind::Point, color: v3(1.0, 1.0, 1.0), intensity: 1.0, falloff: 1, range: 10.0, edge: 1.0, cast_shadows: true, visible: false, beam: 0.0, gel: None, size: 1.0 });
        let texture = || crate::engine::texture::Texture::new("t", Vec::new(), crate::engine::texture::Blend::Average, crate::engine::texture::Mapping::Stretch, 1.0);
        o.material.texture = Some(texture());
        o.material.texture_b = Some(texture());
        for (k, p) in Prop::ALL.into_iter().enumerate() {
            let before = p.read(&o).expect("readable");
            // a value inside every property's range
            let v = Values(before.0.iter().map(|_| 0.25 + k as f64 * 0.01 + if p == Prop::Refraction || p == Prop::SpecularHalo || p == Prop::Film { 1.0 } else { 0.0 }).collect());
            p.write(&mut o, &v);
            assert_eq!(p.read(&o).unwrap(), v, "{p:?}");
        }
    }

    #[test]
    fn light_properties_need_a_light() {
        let o = glowing();
        assert!(Prop::LightIntensity.read(&o).is_none());
        let mut plain = Object::new("p", Shape::Cube);
        plain.material.maps.glow = None;
        assert!(Prop::MapGlow.read(&plain).is_none());
    }

    #[test]
    fn tracks_drive_their_own_property_only() {
        let mut o = glowing();
        set_key(keys_mut(&mut o, Prop::Glow), 0.0, Values(vec![0.5]));
        set_key(keys_mut(&mut o, Prop::Glow), 2.0, Values(vec![1.5]));
        o.material.reflection = 0.7;
        apply(&mut o, 1.0);
        assert!((o.material.glow - 1.0).abs() < 1e-9);
        assert_eq!(o.material.reflection, 0.7, "an untracked value is left alone");
    }

    #[test]
    fn colours_blend_through_their_channels() {
        let mut o = glowing();
        set_key(keys_mut(&mut o, Prop::GlowColor), 0.0, Values(vec![1.0, 0.0, 1.0]));
        set_key(keys_mut(&mut o, Prop::GlowColor), 1.0, Values(vec![0.0, 1.0, 1.0]));
        for k in &mut o.tracks[0].keys {
            k.linear = true;
        }
        apply(&mut o, 0.5);
        assert!((o.material.glow_color - v3(0.5, 0.5, 1.0)).length() < 1e-9);
    }

    #[test]
    fn old_material_keys_become_tracks_of_what_changed() {
        let mut o = glowing();
        let at = |glow: f64, v: f64| MaterialPose { glow, map_glow: 1.0, offset: (0.0, v) };
        set_key(&mut o.material_keys, 0.0, at(0.5, 0.0));
        set_key(&mut o.material_keys, 2.0, at(1.5, -1.0));
        upgrade(&mut o);
        assert!(o.material_keys.is_empty());
        let props: Vec<Prop> = o.tracks.iter().map(|t| t.prop).collect();
        assert_eq!(props, vec![Prop::Glow, Prop::MapOffset], "the unchanging glow picture strength gets no track");
        apply(&mut o, 1.0);
        assert!((o.material.glow - 1.0).abs() < 1e-9);
    }

    #[test]
    fn tracks_survive_saving() {
        let mut o = glowing();
        set_key(keys_mut(&mut o, Prop::MapRotation), 0.0, Values(vec![0.0]));
        set_key(keys_mut(&mut o, Prop::MapRotation), 4.0, Values(vec![720.0]));
        let back: Object = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert_eq!(back.tracks, o.tracks);
        // turns are not cut short: 720° stays two whole turns
        assert_eq!(back.tracks[0].keys[1].value.0[0], 720.0);
        let plain = serde_json::to_string(&Object::new("x", Shape::Sphere)).unwrap();
        assert!(!plain.contains("tracks") && !plain.contains("material_keys"));
    }
}

// ---------- the sky ----------

/// A property of the sky that can be animated (the sun's place has its own keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SkyProp {
    SunColor,
    SunIntensity,
    SunHaloColor,
    SunDiscColor,
    GlowTightness,
    DiscSize,
    DomeColor,
    HorizonColor,
    BackgroundColor,
    HorizonGlow,
    CloudCover,
    CloudFrequency,
    CloudAmplitude,
    Turbulence,
    StratusColor,
    Haze,
    HazeColor,
    HazeDistance,
    FogAmount,
    FogHeight,
    FogColor,
    AmbientColor,
    Ambient,
    ShadowIntensity,
    MoonPhase,
    MoonTilt,
    MoonEarthshine,
    MoonSoftness,
}

impl SkyProp {
    pub const ALL: [SkyProp; 28] = [
        SkyProp::SunColor,
        SkyProp::SunIntensity,
        SkyProp::SunHaloColor,
        SkyProp::SunDiscColor,
        SkyProp::GlowTightness,
        SkyProp::DiscSize,
        SkyProp::DomeColor,
        SkyProp::HorizonColor,
        SkyProp::BackgroundColor,
        SkyProp::HorizonGlow,
        SkyProp::CloudCover,
        SkyProp::CloudFrequency,
        SkyProp::CloudAmplitude,
        SkyProp::Turbulence,
        SkyProp::StratusColor,
        SkyProp::Haze,
        SkyProp::HazeColor,
        SkyProp::HazeDistance,
        SkyProp::FogAmount,
        SkyProp::FogHeight,
        SkyProp::FogColor,
        SkyProp::AmbientColor,
        SkyProp::Ambient,
        SkyProp::ShadowIntensity,
        SkyProp::MoonPhase,
        SkyProp::MoonTilt,
        SkyProp::MoonEarthshine,
        SkyProp::MoonSoftness,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SkyProp::SunColor => "Sun colour",
            SkyProp::SunIntensity => "Sun intensity",
            SkyProp::SunHaloColor => "Solar halo colour",
            SkyProp::SunDiscColor => "Sun disc colour",
            SkyProp::GlowTightness => "Glow tightness",
            SkyProp::DiscSize => "Disc size",
            SkyProp::DomeColor => "Sky dome",
            SkyProp::HorizonColor => "Horizon",
            SkyProp::BackgroundColor => "Background",
            SkyProp::HorizonGlow => "Horizon glow",
            SkyProp::CloudCover => "Cloud cover",
            SkyProp::CloudFrequency => "Cloud frequency",
            SkyProp::CloudAmplitude => "Cloud amplitude",
            SkyProp::Turbulence => "Turbulence",
            SkyProp::StratusColor => "Stratus colour",
            SkyProp::Haze => "Haze",
            SkyProp::HazeColor => "Haze colour",
            SkyProp::HazeDistance => "Haze distance",
            SkyProp::FogAmount => "Fog",
            SkyProp::FogHeight => "Fog height",
            SkyProp::FogColor => "Fog colour",
            SkyProp::AmbientColor => "Ambient colour",
            SkyProp::Ambient => "Ambient",
            SkyProp::ShadowIntensity => "Shadow strength",
            SkyProp::MoonPhase => "Moon phase",
            SkyProp::MoonTilt => "Moon tilt",
            SkyProp::MoonEarthshine => "Moon dark side",
            SkyProp::MoonSoftness => "Moon edge softness",
        }
    }

    pub fn read(self, s: &super::sky::Sky) -> Values {
        let c = |v: super::math::Vec3| Values(vec![v.x, v.y, v.z]);
        let one = |x: f64| Values(vec![x]);
        match self {
            SkyProp::SunColor => c(s.sun_color),
            SkyProp::SunIntensity => one(s.sun_intensity),
            SkyProp::SunHaloColor => c(s.sun_halo_color),
            SkyProp::SunDiscColor => c(s.sun_disc_color),
            SkyProp::GlowTightness => one(s.glow_exponent),
            SkyProp::DiscSize => one(s.disc_size),
            SkyProp::DomeColor => c(s.dome_color),
            SkyProp::HorizonColor => c(s.horizon_color),
            SkyProp::BackgroundColor => c(s.flat_color),
            SkyProp::HorizonGlow => one(s.horizon_spread),
            SkyProp::CloudCover => one(s.cover),
            SkyProp::CloudFrequency => one(s.frequency),
            SkyProp::CloudAmplitude => one(s.amplitude),
            SkyProp::Turbulence => one(s.turbulence),
            SkyProp::StratusColor => c(s.stratus.color),
            SkyProp::Haze => one(s.haze),
            SkyProp::HazeColor => c(s.haze_color),
            SkyProp::HazeDistance => one(s.haze_scale),
            SkyProp::FogAmount => one(s.fog_amount),
            SkyProp::FogHeight => one(s.fog_height),
            SkyProp::FogColor => c(s.fog_color),
            SkyProp::AmbientColor => c(s.ambient_color),
            SkyProp::Ambient => one(s.ambient_intensity),
            SkyProp::ShadowIntensity => one(s.shadow_intensity),
            SkyProp::MoonPhase => one(s.moon_phase),
            SkyProp::MoonTilt => one(s.moon_tilt),
            SkyProp::MoonEarthshine => one(s.moon_earthshine),
            SkyProp::MoonSoftness => one(s.moon_softness),
        }
    }

    pub fn write(self, s: &mut super::sky::Sky, v: &Values) {
        let x = |k: usize| v.0.get(k).copied().unwrap_or(0.0);
        let col = || super::math::v3(x(0).max(0.0), x(1).max(0.0), x(2).max(0.0));
        let pos = || x(0).max(0.0);
        match self {
            SkyProp::SunColor => s.sun_color = col(),
            SkyProp::SunIntensity => s.sun_intensity = pos(),
            SkyProp::SunHaloColor => s.sun_halo_color = col(),
            SkyProp::SunDiscColor => s.sun_disc_color = col(),
            SkyProp::GlowTightness => s.glow_exponent = x(0).max(1.0),
            SkyProp::DiscSize => s.disc_size = x(0).max(0.01),
            SkyProp::DomeColor => s.dome_color = col(),
            SkyProp::HorizonColor => s.horizon_color = col(),
            SkyProp::BackgroundColor => s.flat_color = col(),
            SkyProp::HorizonGlow => s.horizon_spread = x(0).max(0.01),
            // (below zero and above one are thinner and thicker than the sliders go: skies
            // brought in from other programs use them)
            SkyProp::CloudCover => s.cover = x(0).clamp(-10.0, 10.0),
            SkyProp::CloudFrequency => s.frequency = x(0).max(1e-4),
            SkyProp::CloudAmplitude => s.amplitude = x(0),
            SkyProp::Turbulence => s.turbulence = x(0).clamp(0.0, 1.0),
            SkyProp::StratusColor => s.stratus.color = col(),
            SkyProp::Haze => s.haze = pos(),
            SkyProp::HazeColor => s.haze_color = col(),
            SkyProp::HazeDistance => s.haze_scale = x(0).max(1.0),
            SkyProp::FogAmount => s.fog_amount = pos(),
            SkyProp::FogHeight => s.fog_height = x(0),
            SkyProp::FogColor => s.fog_color = col(),
            SkyProp::AmbientColor => s.ambient_color = col(),
            SkyProp::Ambient => s.ambient_intensity = pos(),
            SkyProp::ShadowIntensity => s.shadow_intensity = x(0).clamp(0.0, 1.0),
            SkyProp::MoonPhase => s.moon_phase = x(0),
            SkyProp::MoonTilt => s.moon_tilt = x(0),
            SkyProp::MoonEarthshine => s.moon_earthshine = x(0).clamp(0.0, 1.0),
            SkyProp::MoonSoftness => s.moon_softness = x(0).clamp(0.0, 1.0),
        }
    }
}

/// One sky property's keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkyTrack {
    pub prop: SkyProp,
    pub keys: Vec<Key<Values>>,
}

/// The keys of the sky's track for `prop`, if it has one.
pub fn sky_keys_of(tracks: &[SkyTrack], prop: SkyProp) -> Option<&Vec<Key<Values>>> {
    tracks.iter().find(|t| t.prop == prop).map(|t| &t.keys)
}

/// The keys of the sky's track for `prop`, made when there is none yet.
pub fn sky_keys_mut(tracks: &mut Vec<SkyTrack>, prop: SkyProp) -> &mut Vec<Key<Values>> {
    if let Some(k) = tracks.iter().position(|t| t.prop == prop) {
        return &mut tracks[k].keys;
    }
    tracks.push(SkyTrack { prop, keys: Vec::new() });
    &mut tracks.last_mut().expect("just pushed").keys
}

/// Set every tracked sky property to its value at time `t`.
pub fn apply_sky(tracks: &[SkyTrack], sky: &mut super::sky::Sky, t: f64) {
    for tr in tracks {
        if let Some(v) = sample(&tr.keys, t) {
            tr.prop.write(sky, &v);
        }
    }
}

#[cfg(test)]
mod sky_tests {
    use super::*;
    use crate::engine::animation::set_key;
    use crate::engine::sky::Sky;

    #[test]
    fn every_sky_property_reads_back_what_it_writes() {
        let mut s = Sky::default();
        for (k, p) in SkyProp::ALL.into_iter().enumerate() {
            let before = p.read(&s);
            let lift = if matches!(p, SkyProp::GlowTightness | SkyProp::HazeDistance) { 2.0 } else { 0.0 };
            let v = Values(before.0.iter().map(|_| 0.3 + k as f64 * 0.01 + lift).collect());
            p.write(&mut s, &v);
            assert_eq!(p.read(&s), v, "{p:?}");
        }
    }

    #[test]
    fn a_dusk_fades_in() {
        let mut tracks = Vec::new();
        set_key(sky_keys_mut(&mut tracks, SkyProp::DomeColor), 0.0, Values(vec![0.3, 0.5, 0.9]));
        set_key(sky_keys_mut(&mut tracks, SkyProp::DomeColor), 4.0, Values(vec![0.1, 0.0, 0.3]));
        tracks[0].keys[0].linear = true;
        let mut s = Sky::default();
        let haze = s.haze;
        apply_sky(&tracks, &mut s, 2.0);
        assert!((s.dome_color - crate::engine::math::v3(0.2, 0.25, 0.6)).length() < 1e-9);
        assert_eq!(s.haze, haze, "untracked values stay");
    }
}
