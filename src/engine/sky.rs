//! Sky dome, sun, clouds, haze, height fog and rainbow.
//! See MECHANICS.md "Sky & atmosphere" for the formulas and which values are estimated.

use super::math::{v3, Ray, Vec3};
use super::noise;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CloudLayer {
    pub enabled: bool,
    /// Height of the flat cloud layer (world y).
    pub height: f64,
    pub color: Vec3,
}

/// How the sun disc is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SunStyle {
    /// Light added to the sky: the classic disc, glowing white at its heart.
    Bright,
    /// One colour, shown as it is.
    Solid,
    /// The disc colour at its top fading to the second colour at its bottom.
    Gradient,
}

impl SunStyle {
    pub const ALL: [SunStyle; 3] = [SunStyle::Bright, SunStyle::Solid, SunStyle::Gradient];
    pub fn label(self) -> &'static str {
        match self {
            SunStyle::Bright => "Bright",
            SunStyle::Solid => "Solid colour",
            SunStyle::Gradient => "Gradient",
        }
    }
}

/// A sea of clouds: a layer of thick cloud with a billowing top, filling the valleys below
/// the peaks. Seen from above, its top is lit by the sun and it thickens to opaque a little
/// way in; anything below it is hidden.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CloudSea {
    pub enabled: bool,
    /// Height of the top (world y, where the billows start).
    pub height: f64,
    /// How deep the layer reaches below its top.
    pub depth: f64,
    /// How far you see into the cloud (world units): small = a crisp, solid top.
    pub visibility: f64,
    /// Width of the billows (world units).
    pub billow_size: f64,
    /// How high the billows rise above the top height.
    pub billow_height: f64,
    /// Colour of the sunlit tops, and of the shaded cloud deeper in and in the troughs.
    pub color_top: Vec3,
    pub color_shadow: Vec3,
}

impl Default for CloudSea {
    fn default() -> Self {
        CloudSea {
            enabled: false,
            height: 20.0,
            depth: 60.0,
            visibility: 12.0,
            billow_size: 60.0,
            billow_height: 14.0,
            color_top: v3(1.0, 0.97, 0.94),
            color_shadow: v3(0.55, 0.58, 0.72),
        }
    }
}

impl CloudSea {
    /// 0..1 billows at (x, z): puffy domes with creases between them.
    fn billow(&self, x: f64, z: f64) -> f64 {
        let s = 1.0 / self.billow_size.max(1e-3);
        let (mut sum, mut amp, mut f, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for o in 0..4 {
            let n = noise::smooth3(v3(x * s * f, z * s * f, 3.7 + o as f64 * 11.3));
            sum += (2.0 * n - 1.0).abs() * amp;
            norm += amp;
            amp *= 0.45;
            f *= 2.1;
        }
        sum / norm
    }

    /// Height of the billowing top at (x, z).
    fn top(&self, x: f64, z: f64) -> f64 {
        self.height + self.billow_height * self.billow(x, z)
    }
}
/// The sky mode menu (Soft Sky / Darker Sky / Custom Sky / Atmosphere Off). The colours of the
/// first two modes are derived by our own rule.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SkyMode {
    Soft,
    Darker,
    Custom,
    Off,
}

impl SkyMode {
    pub fn label(self) -> &'static str {
        match self {
            SkyMode::Soft => "Soft Sky",
            SkyMode::Darker => "Darker Sky",
            SkyMode::Custom => "Custom Sky",
            SkyMode::Off => "Atmosphere Off",
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sky {
    pub mode: SkyMode,
    /// Atmosphere shading on. Off = flat background colour.
    pub atmosphere: bool,
    /// Background when the atmosphere is off.
    pub flat_color: Vec3,
    /// Zenith colour.
    pub dome_color: Vec3,
    /// Horizon colour.
    pub horizon_color: Vec3,
    /// How far the horizon colour climbs up the dome (factor K).
    pub horizon_spread: f64,

    /// Sun position: azimuth (degrees, 0 = +Z, clockwise seen from above) and elevation (degrees).
    pub sun_azimuth: f64,
    pub sun_elevation: f64,
    /// Sun light colour and intensity used for lighting.
    pub sun_color: Vec3,
    pub sun_intensity: f64,
    /// Sun disc and halo colours.
    pub sun_disc_color: Vec3,
    pub sun_halo_color: Vec3,
    /// Exponent P of the glow ((1+cos)/2)^P.
    pub glow_exponent: f64,
    /// Sun disc size multiplier (disc radius = size * 1.22 degrees).
    pub disc_size: f64,
    pub sun_visible: bool,
    /// How the sun disc is drawn: Bright adds light (it glows white), Solid and Gradient show
    /// their colours as they are.
    pub sun_style: SunStyle,
    /// The Gradient disc's bottom colour (`sun_disc_color` is its top).
    pub sun_disc_color_b: Vec3,
    /// Softness of a Solid or Gradient disc's edge: 0 crisp, 1 very soft.
    pub sun_edge: f64,
    /// The sun is drawn as the moon: a ball with the moon's face, lit to its phase (the light
    /// it gives is the sun's colour and intensity, set pale and dim for a night scene).
    pub moon: bool,
    /// Moon phase in degrees: 0 full, 90 half, 180 new; past 180 the other side is lit.
    pub moon_phase: f64,
    /// Tilt of the moon's lit side in degrees (0 lit from the right, turning anticlockwise).
    pub moon_tilt: f64,
    /// Brightness of the moon's dark side (earthshine), 0..1.
    pub moon_earthshine: f64,
    /// Softness of the line between the moon's light and dark sides, 0 sharp .. 1 very soft.
    pub moon_softness: f64,
    /// 22/46 degree halo rings.
    pub rings: bool,
    pub ring_intensity: f64,
    pub ring_width: f64,

    /// Cloud layers.
    pub cumulus: CloudLayer,
    pub stratus: CloudLayer,
    /// Base cloud density.
    pub cover: f64,
    /// Cloud contrast.
    pub amplitude: f64,
    /// Cloud texture frequency (1 / world size of a cloud cell).
    pub frequency: f64,
    /// Wind offsets.
    pub cloud_offset: (f64, f64),
    /// Turbulence amount 0..1.
    pub turbulence: f64,
    pub cloud_shadows: bool,

    /// Haze amount and colour.
    pub haze: f64,
    pub haze_color: Vec3,
    /// Distance at which haze begins.
    pub haze_start: f64,
    /// World distance that one unit of haze optical depth spans.
    pub haze_scale: f64,

    /// Height fog: amount, height and colour.
    pub fog_amount: f64,
    pub fog_height: f64,
    pub fog_color: Vec3,

    /// Rainbow.
    pub rainbow: bool,
    pub rainbow_distance: f64,
    pub rainbow_visibility: f64,

    /// Ambient light colour and intensity.
    pub ambient_color: Vec3,
    pub ambient_intensity: f64,
    /// Shadow intensity: 1 = black shadows, 0 = no shadows.
    pub shadow_intensity: f64,
    /// Up-facing surfaces receive light from the dome.
    pub sky_light: bool,
    /// Night sky with stars.
    pub stars: bool,
    /// Glow halos: bright parts of the picture (glowing objects, the sun, highlights) bleed a
    /// soft halo around them. Strength 0 = off; size is a share of the picture width.
    pub halo: f64,
    pub halo_size: f64,
    /// Lens flare from the sun when it is in the picture (0 = off), and from lights too.
    pub flare: f64,
    pub flare_lights: bool,
    /// Below the horizon the sky is the mirror image of the sky above it (haze thinning away
    /// from the horizon again), as in Bryce. Off: everything below the horizon is full haze.
    pub mirror_below: bool,
    /// A sea of clouds below the camera: peaks rise out of it, the land below is hidden.
    pub cloud_sea: CloudSea,
}

impl Default for Sky {
    fn default() -> Self {
        Sky {
            mode: SkyMode::Custom,
            atmosphere: true,
            flat_color: v3(0.2, 0.3, 0.5),
            dome_color: v3(0.12, 0.3, 0.72),
            horizon_color: v3(0.7, 0.8, 0.93),
            horizon_spread: 1.3,
            sun_azimuth: 238.0,
            sun_elevation: 30.0,
            sun_color: v3(1.0, 0.96, 0.86),
            sun_intensity: 1.2,
            sun_disc_color: v3(1.0, 0.95, 0.75),
            sun_halo_color: v3(1.0, 0.93, 0.78),
            glow_exponent: 18.0,
            disc_size: 1.4,
            sun_visible: true,
            sun_style: SunStyle::Bright,
            sun_disc_color_b: v3(1.0, 0.2, 0.6),
            sun_edge: 0.1,
            moon: false,
            moon_phase: 30.0,
            moon_tilt: 20.0,
            moon_earthshine: 0.3,
            moon_softness: 0.1,
            rings: false,
            ring_intensity: 0.5,
            ring_width: 2.0,
            cumulus: CloudLayer { enabled: true, height: 110.0, color: v3(0.97, 0.97, 0.98) },
            stratus: CloudLayer { enabled: false, height: 260.0, color: v3(0.95, 0.93, 0.92) },
            cover: 0.3,
            amplitude: 2.6,
            frequency: 0.012,
            cloud_offset: (0.0, 0.0),
            turbulence: 0.35,
            cloud_shadows: true,
            haze: 0.35,
            haze_color: v3(0.78, 0.84, 0.94),
            haze_start: 0.0,
            haze_scale: 420.0,
            fog_amount: 0.0,
            fog_height: 4.0,
            fog_color: v3(0.85, 0.87, 0.9),
            rainbow: false,
            rainbow_distance: 300.0,
            rainbow_visibility: 0.6,
            ambient_color: v3(0.55, 0.6, 0.7),
            ambient_intensity: 0.45,
            shadow_intensity: 0.85,
            sky_light: true,
            stars: false,
            halo: 0.0,
            halo_size: 0.02,
            flare: 0.0,
            flare_lights: false,
            mirror_below: false,
            cloud_sea: CloudSea::default(),
        }
    }
}

/// HSL to RGB, h in 0..1.
pub fn hsl(h: f64, s: f64, l: f64) -> Vec3 {
    let h = h.rem_euclid(1.0);
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f64| {
        t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    v3(f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

impl Sky {
    /// Unit vector pointing toward the sun.
    pub fn sun_dir(&self) -> Vec3 {
        let az = self.sun_azimuth.to_radians();
        let el = self.sun_elevation.to_radians();
        v3(az.sin() * el.cos(), el.sin(), az.cos() * el.cos()).normalized()
    }

    /// A Solid or Gradient sun disc along `d` (`s` the sun direction, `c` their cosine): its
    /// colour there and how much of the pixel it covers, or None off the disc.
    fn styled_disc(&self, d: Vec3, s: Vec3, c: f64) -> Option<(Vec3, f64)> {
        let r = (self.disc_size * 1.22).to_radians();
        let ang = c.clamp(-1.0, 1.0).acos();
        // the soft edge straddles the rim; a hair of softness even at 0 keeps it smooth
        let w = r * self.sun_edge.clamp(0.0, 1.0).max(0.01) * 0.5;
        let cover = ((r + w - ang) / (2.0 * w)).clamp(0.0, 1.0);
        if cover <= 0.0 {
            return None;
        }
        let col = match self.sun_style {
            SunStyle::Gradient => {
                // height across the disc as seen in the sky: +1 at its top, -1 at its bottom
                let up = Vec3::Y - s * s.y;
                let up = if up.length_sq() > 1e-12 { up.normalized() } else { Vec3::Z };
                let v = ((d - s * c).dot(up) / r.sin()).clamp(-1.0, 1.0);
                self.sun_disc_color.lerp(self.sun_disc_color_b, (1.0 - v) * 0.5)
            }
            _ => self.sun_disc_color,
        };
        Some((col, cover))
    }

    /// Zenith and horizon colours for the current sky mode (Soft / Darker derive them from
    /// the custom colours and the sun height; estimated).
    pub fn dome_horizon(&self) -> (Vec3, Vec3) {
        let low = (1.0 - self.sun_elevation.clamp(0.0, 45.0) / 45.0).powi(2);
        let warm = v3(1.0, 0.72, 0.5);
        match self.mode {
            SkyMode::Custom | SkyMode::Off => (self.dome_color, self.horizon_color),
            SkyMode::Soft => (
                self.dome_color.lerp(Vec3::ONE, 0.3),
                self.horizon_color.lerp(Vec3::ONE, 0.25).lerp(warm, low * 0.5),
            ),
            SkyMode::Darker => (self.dome_color * 0.6, (self.horizon_color * 0.75).lerp(warm * 0.8, low * 0.5)),
        }
    }

    /// Turn the sky into a moonlit night: the moon where the sun was (raised to 25 degrees if
    /// it was low), pale blue moonlight, a dark blue sky and dome, dim blue haze and fog,
    /// grey-blue clouds, a faint ambient light and stars. The moon's own phase and look, the
    /// clouds' shape and the haze and fog amounts stay as they are.
    pub fn make_moonlit(&mut self) {
        self.moon = true;
        self.sun_visible = true;
        self.atmosphere = true;
        self.mode = SkyMode::Custom;
        if self.sun_elevation < 10.0 {
            self.sun_elevation = 25.0;
        }
        self.sun_color = v3(0.75, 0.82, 1.0);
        self.sun_intensity = 0.7;
        self.sun_disc_color = v3(0.95, 0.96, 1.0);
        self.sun_halo_color = v3(0.3, 0.36, 0.52);
        self.glow_exponent = 40.0;
        self.dome_color = v3(0.015, 0.025, 0.08);
        self.horizon_color = v3(0.09, 0.12, 0.24);
        self.haze_color = v3(0.1, 0.13, 0.22);
        self.fog_color = v3(0.12, 0.14, 0.22);
        self.cumulus.color = v3(0.42, 0.46, 0.56);
        self.stratus.color = v3(0.32, 0.36, 0.46);
        self.ambient_color = v3(0.3, 0.36, 0.55);
        self.ambient_intensity = 0.25;
        self.stars = true;
    }

    /// How the moon looks, when the sun is drawn as the moon.
    pub fn moon_look(&self) -> super::moon::Look {
        super::moon::Look { phase: self.moon_phase, tilt: self.moon_tilt, earthshine: self.moon_earthshine, softness: self.moon_softness }
    }

    /// Light the sun gives to a surface (colour * intensity), dimmed near the horizon.
    pub fn sun_light(&self) -> Vec3 {
        let el = self.sun_elevation;
        // estimated: the sun fades out over the last 6 degrees above / below the horizon
        let fade = ((el + 2.0) / 8.0).clamp(0.0, 1.0);
        self.sun_color * (self.sun_intensity * fade)
    }

    pub fn ambient(&self) -> Vec3 {
        self.ambient_color * self.ambient_intensity
    }

    /// Cloud density value 0..1 for a layer hit at world (x, z).
    fn cloud_density(&self, x: f64, z: f64, high: bool) -> f64 {
        let f = self.frequency * if high { 0.5 } else { 1.0 };
        let u = (x + self.cloud_offset.0) * f;
        let w = (z + self.cloud_offset.1) * f;
        // cloud texture: fractal value noise, 5 octaves
        let mut v = 0.0;
        let mut amp = 0.5;
        let mut fr = 1.0;
        for _ in 0..5 {
            v += noise::value3(v3(u * fr, w * fr, if high { 17.3 } else { 3.1 })) * amp;
            amp *= 0.5;
            fr *= 2.03;
        }
        v /= 0.96875;
        let mut d = if high {
            self.cover + (2.0 * v - 1.0) * self.amplitude
        } else {
            self.cover - (2.0 * v - 1.0) * self.amplitude * 0.5 * -1.0
        };
        if self.turbulence > 0.0 {
            // octave scale s = 1, 1/2, 1/4 ... down to 0.001, frequency 40 (cumulus) / 20 (stratus)
            let tf = if high { 20.0 } else { 40.0 };
            let mut s = 1.0;
            let mut sum = 0.0;
            while s > 0.001 {
                sum += noise::value3(v3(u * tf / s * 0.05, w * tf / s * 0.05, 7.7)) * s;
                s *= 0.5;
            }
            let t = (sum * 0.8 / 1.6 * 2.0 * 0.8).clamp(0.0, 1.0);
            d *= 1.0 - (1.0 - t) * self.turbulence;
        }
        d.clamp(0.0, 1.0)
    }

    /// Colour seen along a ray that escapes the scene.
    pub fn color(&self, ray: &Ray) -> Vec3 {
        if !self.atmosphere {
            return self.flat_color;
        }
        let d = ray.dir;
        let s = self.sun_dir();
        let c = s.dot(d);
        let half = (1.0 + c) * 0.5;

        // 1. dome -> horizon gradient
        let t = (self.horizon_spread * (1.0 - d.y.abs()).powi(2)).min(1.0);
        let (dome, horizon) = self.dome_horizon();
        let mut col = dome.lerp(horizon, t);

        // night: the dome darkens as the sun sets (estimated)
        let day = ((self.sun_elevation + 6.0) / 16.0).clamp(0.0, 1.0);
        col = col * (0.08 + 0.92 * day);

        // 2. sun glow
        if self.sun_visible || true {
            let g = (half.powf(self.glow_exponent) * self.sun_intensity * day).min(1.0);
            col = col.lerp(self.sun_halo_color, g);
        }

        // 3. halo rings at 22 and 46 degrees
        if self.rings {
            let ang = c.clamp(-1.0, 1.0).acos().to_degrees();
            for (centre, width, strength) in [(22.0, self.ring_width, 0.9), (46.0, self.ring_width * 1.6, 0.06)] {
                let dist = (ang - centre).abs();
                if dist < width {
                    let k = 1.0 - dist / width;
                    let hue = (ang - (centre - width)) / (2.0 * width);
                    let rc = hsl(hue * 0.8, 0.5, 0.5) * 0.95;
                    col = col.lerp(rc, (k * self.ring_intensity * strength * self.sun_intensity).min(1.0));
                }
            }
        }

        // 4. sun disc: radius = size * 1.22 degrees, soft edge out to 2 degrees; or the moon,
        // the same size, which hides the stars behind it
        let mut on_moon = false;
        let mut disc: Option<(Vec3, f64)> = None;
        if self.moon && self.sun_visible && s.y > -0.05 {
            let r = (self.disc_size * 1.22).to_radians();
            if let Some((light, cover)) = super::moon::sample(d, s, r, &self.moon_look()) {
                // the ball hides most of the sky behind it (the glow in front of it stays)
                let lit = light.mul_elem(self.sun_disc_color) * (0.5 + 0.3 * self.sun_intensity.min(1.5));
                col = col * (1.0 - 0.5 * cover) + lit * cover;
                on_moon = cover > 0.5;
            }
        } else if self.sun_visible && s.y > -0.05 && self.sun_style != SunStyle::Bright {
            disc = self.styled_disc(d, s, c);
        } else if self.sun_visible && s.y > -0.05 {
            let r = (self.disc_size * 1.22).to_radians();
            let ang = c.clamp(-1.0, 1.0).acos();
            if ang < r {
                col = col + self.sun_disc_color * self.sun_intensity + Vec3::splat(0.305);
            } else {
                let edge = r.max(2f64.to_radians());
                if ang < edge + r {
                    let f = (1.0 - (ang - r) / edge).clamp(0.0, 1.0).powi(3);
                    col = col + self.sun_disc_color * (self.sun_intensity * f);
                }
            }
        }

        // 5. brighter toward the sun: x0.7 opposite, x1.2 toward
        col = col * (0.7 + 0.5 * half);

        // clouds above the camera
        let mut cloud_amount = 0.0;
        if d.y > 1e-4 {
            for (layer, high) in [(&self.stratus, true), (&self.cumulus, false)] {
                if !layer.enabled || layer.height <= ray.origin.y {
                    continue;
                }
                let t = (layer.height - ray.origin.y) / d.y;
                let p = ray.at(t);
                let dens = self.cloud_density(p.x, p.z, high);
                if dens <= 0.0 {
                    continue;
                }
                let mut cc = if high {
                    // stratus: lit by the sun angle
                    let l = (half * half + 0.35).clamp(0.0, 1.0);
                    let lit = layer.color.lerp(self.sun_halo_color, (1.0 - dens) * half * half);
                    (lit * (0.75 + 0.25 * l)) * (1.0 - 0.15 * dens)
                } else {
                    // cumulus fades toward the horizon colour: (1-|y|)^4
                    let shade = 0.82 + 0.18 * half;
                    (layer.color * shade).lerp(self.horizon_color, (1.0 - d.y.abs()).powi(4))
                };
                cc = cc * (0.1 + 0.9 * day);
                col = col.lerp(cc, dens.min(1.0));
                cloud_amount += dens;
            }
        }

        // stars at night
        // (with the moon standing in the sun's place it is night however high it stands)
        if self.stars && (day < 1.0 || self.moon) && d.y > 0.0 && !on_moon {
            let night = if self.moon { (1.0 - day).max(0.8) } else { 1.0 - day };
            let n = night * (-10.0 * cloud_amount).exp();
            let q = d * 300.0;
            let cell = v3(q.x.floor(), q.y.floor(), q.z.floor());
            let h = noise::value3(cell * 1.37 + v3(0.5, 0.5, 0.5));
            if h > 0.985 {
                let b = (h - 0.985) / 0.015;
                col = col + Vec3::splat(b * n);
            }
        }

        // haze along the sky ray: distance capped at stratus height / (2 y); with the sky
        // mirrored, the same below the horizon
        let y = if self.mirror_below { d.y.abs() } else { d.y };
        let dist = if y > 1e-4 {
            (self.cumulus.height / (2.0 * y)).min(1e9)
        } else {
            1e9
        };
        // a solid or gradient sun disc keeps its own colours: drawn over the haze, under
        // clouds; the sea of clouds hides the sky below the horizon
        let col = match disc {
            Some((dc, cover)) => self.apply_haze(col, dist).lerp(dc, cover * (1.0 - cloud_amount.min(1.0))),
            None => self.apply_haze(col, dist),
        };
        self.with_cloud_sea(col, ray, f64::INFINITY)
    }

    /// Haze only (per-channel exponential extinction toward the haze colour).
    pub fn apply_haze(&self, col: Vec3, dist: f64) -> Vec3 {
        if self.haze <= 0.0 {
            return col;
        }
        let x = (dist - self.haze_start).min(1e9) / self.haze_scale;
        if x <= 0.0 {
            return col;
        }
        // extinction slightly stronger in blue, so distance turns blue-grey (estimated per-channel k)
        let k = v3(0.85, 0.95, 1.1) * (self.haze * 3.0);
        let h = v3(1.0 - (-k.x * x).exp(), 1.0 - (-k.y * x).exp(), 1.0 - (-k.z * x).exp());
        let day = ((self.sun_elevation + 6.0) / 16.0).clamp(0.05, 1.0);
        let hc = self.haze_color * day;
        v3(
            col.x + (hc.x - col.x) * h.x,
            col.y + (hc.y - col.y) * h.y,
            col.z + (hc.z - col.z) * h.z,
        )
    }


    /// `col` (already fogged and hazed for where the ray ends) seen through the sea of clouds,
    /// whose own colour is hazed for where the ray meets it.
    fn with_cloud_sea(&self, col: Vec3, ray: &Ray, dist: f64) -> Vec3 {
        match self.cloud_sea_along(ray, dist) {
            Some((cloud, cover, at)) => col.lerp(self.apply_haze(cloud, at), cover),
            None => col,
        }
    }

    /// The sea of clouds along `ray` up to distance `dist` (infinite for the sky): the cloud's
    /// own colour, how much it hides of what lies behind (0..1), and the distance at which the
    /// ray first meets it (for haze). None where the ray misses it.
    pub fn cloud_sea_along(&self, ray: &Ray, dist: f64) -> Option<(Vec3, f64, f64)> {
        let sea = &self.cloud_sea;
        if !sea.enabled || sea.depth <= 0.0 {
            return None;
        }
        let (o, d) = (ray.origin, ray.dir);
        let (ymin, ymax) = (sea.height - sea.depth, sea.height + sea.billow_height.max(0.0));
        // the stretch of the ray inside the layer's slab
        let (mut t0, mut t1) = if d.y.abs() < 1e-9 {
            if o.y < ymin || o.y > ymax {
                return None;
            }
            (0.0, f64::INFINITY)
        } else {
            let (a, b) = ((ymin - o.y) / d.y, (ymax - o.y) / d.y);
            (a.min(b), a.max(b))
        };
        t0 = t0.max(0.0);
        // the search step follows the slab alone, not where the ray ends, so neighbouring rays
        // that stop on different things find the same cloud top
        let span = (t1.min(20_000.0) - t0.max(0.0)).max(0.0);
        t1 = t1.min(dist);
        // very long grazing stretches end far away anyway: by then the cloud is all there is
        let far = 20_000.0;
        let open_end = t1 > far;
        t1 = t1.min(far);
        if t1 <= t0 {
            return None;
        }
        let vis = sea.visibility.max(0.05);
        let s = self.sun_dir();
        let day = ((self.sun_elevation + 6.0) / 16.0).clamp(0.0, 1.0);
        let tint = Vec3::ONE.lerp(self.sun_color, 0.5) * (0.25 + 0.75 * day);
        let lit_top = sea.color_top.mul_elem(tint);
        let shadow = sea.color_shadow * (0.35 + 0.65 * day);
        let inside = |p: Vec3| p.y < sea.top(p.x, p.z);
        let (mut trans, mut acc) = (1.0f64, Vec3::ZERO);
        // search for where the ray enters, then march a short way in; repeat if it comes out
        let coarse = (span / 160.0).max(sea.billow_size * 0.05).max(vis * 0.25);
        let mut t = t0;
        let mut entries = 0;
        let mut first: Option<f64> = None;
        while t < t1 && trans > 0.01 && entries < 3 {
            if !inside(ray.at(t)) {
                let next = (t + coarse).min(t1);
                if !inside(ray.at(next)) {
                    t = next;
                    if next >= t1 {
                        break;
                    }
                    continue;
                }
                // the top lies between t and next: narrow it down
                let (mut a, mut b) = (t, next);
                for _ in 0..8 {
                    let m = 0.5 * (a + b);
                    if inside(ray.at(m)) {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                t = b;
            }
            entries += 1;
            first.get_or_insert(t);
            // the top's slope at the entry, for sunlight on the billows
            let p = ray.at(t);
            let e = sea.billow_size * 0.02;
            let (hx, hz) = (sea.top(p.x + e, p.z) - sea.top(p.x - e, p.z), sea.top(p.x, p.z + e) - sea.top(p.x, p.z - e));
            let n = v3(-hx, 2.0 * e, -hz).normalized();
            // low sun: the faces of the billows that turn to it catch the light, the rest are
            // in their own shade
            let sun = (0.3 + 0.7 * s.y.max(0.0).sqrt() + 2.5 * (n.dot(s) - s.y.max(0.0))).clamp(0.0, 1.0);
            // march in: light fades with depth below the top
            let step = vis * 0.4;
            for _ in 0..24 {
                if t >= t1 || trans <= 0.01 {
                    break;
                }
                let dt = step.min(t1 - t);
                let q = ray.at(t + dt * 0.5);
                let below = sea.top(q.x, q.z) - q.y;
                if below > 0.0 {
                    let light = sun * (-below / (vis * 1.5)).exp();
                    let c = shadow.lerp(lit_top, light);
                    let a = 1.0 - (-dt / vis).exp();
                    acc += c * (a * trans);
                    trans *= 1.0 - a;
                } else if below < -sea.billow_height.max(vis) {
                    // well out of it again
                    t += dt;
                    break;
                }
                t += dt;
            }
        }
        // a ray still in the layer this far out stays in it for ever: lost in the cloud
        if open_end && trans > 0.01 {
            acc += shadow.lerp(lit_top, 0.5) * trans;
            trans = 0.0;
        }
        let cover = 1.0 - trans;
        if cover <= 1e-4 {
            return None;
        }
        Some((acc / cover, cover, first.unwrap_or(t0)))
    }
    /// Fog and haze for a hit at distance `dist` along `ray`.
    pub fn apply_atmosphere(&self, col: Vec3, ray: &Ray, dist: f64) -> Vec3 {
        if !self.atmosphere {
            return col;
        }
        let mut col = col;
        // height fog: density 1 - y/H, averaged between the ray start and the hit point
        if self.fog_amount > 0.0 && self.fog_height > 0.0 {
            let dens = |y: f64| (1.0 - y / self.fog_height).clamp(0.0, 1.0);
            let a = dens(ray.origin.y);
            let b = dens(ray.at(dist).y);
            let mid = dens(ray.at(dist * 0.5).y);
            let avg = (a + 4.0 * mid + b) / 6.0;
            let mut f = avg * dist.min(1e6) / 60.0;
            if self.fog_amount < 0.1 {
                f *= self.fog_amount * 10.0;
            } else {
                f *= self.fog_amount;
            }
            let f = (1.0 - (-f).exp()).min(1.0);
            let day = ((self.sun_elevation + 6.0) / 16.0).clamp(0.05, 1.0);
            col = col.lerp(self.fog_color * day, f);
        }
        if self.rainbow {
            col = self.apply_rainbow(col, ray, dist);
        }
        self.with_cloud_sea(self.apply_haze(col, dist), ray, dist)
    }

    /// Rainbow: a disc facing away from the sun at distance D; bands at D*tan42 and D*tan51.
    fn apply_rainbow(&self, col: Vec3, ray: &Ray, dist: f64) -> Vec3 {
        let s = self.sun_dir();
        if s.y <= 0.0 {
            return col;
        }
        let dd = self.rainbow_distance;
        let centre = ray.origin - s * dd;
        let denom = ray.dir.dot(-s);
        if denom.abs() < 1e-9 {
            return col;
        }
        let t = (centre - ray.origin).dot(-s) / denom;
        if t <= 0.0 || t > dist {
            return col;
        }
        let p = ray.at(t);
        if p.y < 0.0 {
            return col;
        }
        let r = (p - centre).length();
        let mut out = col;
        for (tanr, width, vis) in [(0.9004, 0.05, 1.0), (1.2349, 0.07, 1.0 / 3.0)] {
            let big_r = dd * tanr;
            let w = dd * width;
            let x = r - (big_r - w * 0.5);
            if x >= 0.0 && x <= w {
                let h = (1.0 - x / w) * 0.7;
                let bow = hsl(h, 0.7, 0.8);
                let strength = (1.0 - ((h - 0.35).abs() * 2.857)).clamp(0.0, 1.0) * self.rainbow_visibility * vis;
                out = out.lerp(bow, strength * 0.5);
            }
        }
        out
    }

    /// Light reaching the ground through the clouds along direction `dir` from point `p`.
    pub fn cloud_shadow(&self, p: Vec3, dir: Vec3) -> f64 {
        if !self.cloud_shadows || dir.y <= 1e-4 {
            return 1.0;
        }
        let mut k = 1.0;
        for (layer, high) in [(&self.cumulus, false), (&self.stratus, true)] {
            if !layer.enabled || layer.height <= p.y {
                continue;
            }
            let t = (layer.height - p.y) / dir.y;
            let q = p + dir * t;
            let d = self.cloud_density(q.x, q.z, high);
            k *= 1.0 - d * 0.85;
        }
        k
    }
}

#[cfg(test)]
mod sun_style_tests {
    use super::*;
    use crate::engine::math::Ray;

    fn sunset(style: SunStyle) -> Sky {
        let day = Sky::default();
        Sky {
            sun_style: style,
            sun_azimuth: 0.0,
            sun_elevation: 10.0,
            disc_size: 6.0,
            sun_edge: 0.0,
            sun_disc_color: v3(1.0, 0.9, 0.2),
            sun_disc_color_b: v3(1.0, 0.1, 0.6),
            haze: 0.8,
            cumulus: CloudLayer { enabled: false, ..day.cumulus.clone() },
            stratus: CloudLayer { enabled: false, ..day.stratus.clone() },
            ..day
        }
    }

    /// The sky colour `up` degrees above (or below) the sun's middle.
    fn at(sky: &Sky, up: f64) -> Vec3 {
        let el = (sky.sun_elevation + up).to_radians();
        sky.color(&Ray::new(Vec3::ZERO, v3(0.0, el.sin(), el.cos())))
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 0.03
    }

    #[test]
    fn old_scenes_keep_the_bright_sun() {
        let s: Sky = serde_json::from_str("{}").unwrap();
        assert_eq!(s.sun_style, SunStyle::Bright);
        // the bright disc still glows past its colour
        let c = at(&sunset(SunStyle::Bright), 0.0);
        assert!(c.x >= 0.99 && c.y > 0.99 && c.z > 0.5, "{c:?}");
    }

    #[test]
    fn a_solid_sun_shows_its_colour_through_haze() {
        let sky = sunset(SunStyle::Solid);
        assert!(close(at(&sky, 0.0), sky.sun_disc_color), "{:?}", at(&sky, 0.0));
        assert!(close(at(&sky, 5.0), sky.sun_disc_color));
        // off the disc it is sky again
        assert!(!close(at(&sky, 12.0), sky.sun_disc_color));
    }

    #[test]
    fn a_gradient_sun_runs_from_its_top_colour_to_its_bottom_colour() {
        let sky = sunset(SunStyle::Gradient);
        let r = sky.disc_size * 1.22;
        let top = at(&sky, r * 0.97);
        let bottom = at(&sky, -r * 0.97);
        let mid = at(&sky, 0.0);
        assert!(close(top, sky.sun_disc_color), "top {top:?}");
        assert!(close(bottom, sky.sun_disc_color_b), "bottom {bottom:?}");
        assert!(close(mid, sky.sun_disc_color.lerp(sky.sun_disc_color_b, 0.5)), "middle {mid:?}");
    }
}

#[cfg(test)]
mod cloud_sea_tests {
    use super::*;
    use crate::engine::math::Ray;

    fn sea_sky() -> Sky {
        let day = Sky::default();
        Sky {
            haze: 0.0,
            cumulus: CloudLayer { enabled: false, ..day.cumulus.clone() },
            stratus: CloudLayer { enabled: false, ..day.stratus.clone() },
            cloud_sea: CloudSea { enabled: true, height: 0.0, depth: 50.0, visibility: 5.0, billow_height: 4.0, ..Default::default() },
            ..day
        }
    }

    #[test]
    fn rays_above_the_top_are_untouched() {
        let sky = sea_sky();
        let up = Ray::new(v3(0.0, 10.0, 0.0), v3(0.0, 0.3, 1.0).normalized());
        assert!(sky.cloud_sea_along(&up, f64::INFINITY).is_none());
        let mut off = sea_sky();
        off.cloud_sea.enabled = false;
        let down = Ray::new(v3(0.0, 10.0, 0.0), v3(0.0, -0.5, 1.0).normalized());
        assert_eq!(off.color(&down), {
            let mut o = off.clone();
            o.cloud_sea = CloudSea { height: 1e6, ..o.cloud_sea.clone() };
            o.color(&down)
        });
    }

    #[test]
    fn the_cloud_thickens_with_depth_below_the_top() {
        let sky = sea_sky();
        let down = Ray::new(v3(0.0, 30.0, 0.0), v3(0.0, -1.0, 0.0));
        // a hit just under the top shows through, a deep one is hidden
        let shallow = sky.cloud_sea_along(&down, 30.0 - (sky.cloud_sea.top(0.0, 0.0) - 1.0)).map_or(0.0, |c| c.1);
        let deep = sky.cloud_sea_along(&down, 70.0).unwrap().1;
        assert!(shallow > 0.0 && shallow < 0.5, "shallow {shallow}");
        assert!(deep > 0.99, "deep {deep}");
        // the sky below the horizon is hidden altogether
        assert!(sky.cloud_sea_along(&down, f64::INFINITY).unwrap().1 > 0.99);
    }

    #[test]
    fn old_skies_have_no_sea_of_clouds() {
        let s: Sky = serde_json::from_str("{}").unwrap();
        assert!(!s.cloud_sea.enabled);
    }
}
