//! The moon in the sky: drawn where the sun would be when the sky's `moon` is on, as a ball
//! lit to its phase, with its real face.
//!
//! The face is NASA's Lunar Reconnaissance Orbiter colour map from the CGI Moon Kit
//! (`assets/moon/lroc_color_poles_1k.jpg`, credit: NASA's Scientific Visualization Studio,
//! public domain). It is a longitude / latitude map centred on longitude 0, so the middle of
//! the picture is the side of the moon that always faces the earth.

use super::math::{v3, Vec3};
use std::sync::OnceLock;

/// The moon's face: brightness and colour per pixel (linear), the near side averaging 0.7.
struct Face {
    w: usize,
    h: usize,
    rgb: Vec<[f32; 3]>,
}

fn face() -> &'static Face {
    static FACE: OnceLock<Face> = OnceLock::new();
    FACE.get_or_init(|| {
        let bytes = include_bytes!("../../assets/moon/lroc_color_poles_1k.jpg");
        match image::load_from_memory(bytes) {
            Ok(img) => {
                let img = img.to_rgb8();
                let (w, h) = (img.width() as usize, img.height() as usize);
                let mut rgb: Vec<[f32; 3]> = img.pixels().map(|p| p.0.map(|c| (c as f32 / 255.0).powf(2.2))).collect();
                // the near side averages 0.7, so its bright highlands stay below white
                let mut sum = 0.0f64;
                let mut n = 0usize;
                for y in h / 4..3 * h / 4 {
                    for x in w / 4..3 * w / 4 {
                        let p = rgb[y * w + x];
                        sum += (p[0] + p[1] + p[2]) as f64 / 3.0;
                        n += 1;
                    }
                }
                let k = if sum > 0.0 { (0.7 * n as f64 / sum) as f32 } else { 1.0 };
                for p in &mut rgb {
                    *p = p.map(|c| c * k);
                }
                Face { w, h, rgb }
            }
            Err(_) => Face { w: 1, h: 1, rgb: vec![[1.0; 3]] },
        }
    })
}

/// The face at longitude `lon` and latitude `lat` (radians), smoothly between pixels.
fn face_at(lon: f64, lat: f64) -> Vec3 {
    let f = face();
    let x = ((lon / std::f64::consts::TAU + 0.5) * f.w as f64 - 0.5).rem_euclid(f.w as f64);
    let y = ((0.5 - lat / std::f64::consts::PI) * f.h as f64 - 0.5).clamp(0.0, (f.h - 1) as f64);
    let (x0, y0) = (x.floor() as usize % f.w, y.floor() as usize);
    let (x1, y1) = ((x0 + 1) % f.w, (y0 + 1).min(f.h - 1));
    let (fx, fy) = ((x - x.floor()) as f32, (y - y.floor()) as f32);
    let p = |x: usize, y: usize| f.rgb[y * f.w + x];
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let c = mix(mix(p(x0, y0), p(x1, y0), fx), mix(p(x0, y1), p(x1, y1), fx), fy);
    v3(c[0] as f64, c[1] as f64, c[2] as f64)
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How the moon looks: its phase (degrees: 0 full, 90 half, 180 new; past 180 the other side
/// is lit), the tilt of its lit side (degrees: 0 lit from the right, turning anticlockwise),
/// how bright its dark side is (earthshine, 0..1) and how soft the line between light and dark
/// is (0 sharp .. 1 very soft).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub phase: f64,
    pub tilt: f64,
    pub earthshine: f64,
    pub softness: f64,
}

/// The moon seen along direction `d` (unit), the moon standing toward `m` (unit) with an
/// angular radius of `radius` radians. Returns its light (before the moon's colour) and how
/// much of the sky behind it it covers (0 outside, 1 on it, between at its rim); None when
/// `d` misses it.
pub fn sample(d: Vec3, m: Vec3, radius: f64, look: &Look) -> Option<(Vec3, f64)> {
    let c = d.dot(m);
    if c <= 0.0 || c < radius.cos() {
        return None;
    }
    // the moon's own frame: up as near the sky's up as can be, right, and toward the viewer
    let mut up = Vec3::Y - m * m.y;
    if up.length() < 1e-6 {
        up = Vec3::Z - m * m.z;
    }
    let up = up.normalized();
    let right = up.cross(m).normalized();
    let q = d - m * c;
    let s = radius.sin().max(1e-9);
    let (u, v) = (q.dot(right) / s, q.dot(up) / s);
    let r2 = u * u + v * v;
    if r2 >= 1.0 {
        return None;
    }
    let z = (1.0 - r2).sqrt();
    // where the sun lights the ball from
    let (ph, ti) = (look.phase.to_radians(), look.tilt.to_radians());
    let l = v3(ph.sin() * ti.cos(), ph.sin() * ti.sin(), ph.cos());
    let ndl = u * l.x + v * l.y + z * l.z;
    let w = 0.015 + 0.5 * look.softness.clamp(0.0, 1.0);
    // the moon's dust looks evenly lit almost to its edge
    let lit = smoothstep(-w, w, ndl) * (0.8 + 0.2 * ndl.max(0.0));
    let shine = lit + look.earthshine.clamp(0.0, 1.0) * 0.12;
    let albedo = face_at(u.atan2(z), v.clamp(-1.0, 1.0).asin());
    // a soft rim, a little inside the edge
    let cover = 1.0 - smoothstep(0.94, 1.0, r2.sqrt());
    Some((albedo * shine, cover))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(phase: f64) -> Look {
        Look { phase, tilt: 0.0, earthshine: 0.0, softness: 0.0 }
    }

    /// The moon's light along the line across its middle, left to right.
    fn across(l: &Look) -> Vec<f64> {
        let m = Vec3::Z;
        let r = 0.05f64;
        (-9..=9)
            .map(|k| {
                let a = r * k as f64 / 10.0;
                let d = v3(a.sin(), 0.0, a.cos());
                sample(d, m, r, l).map_or(0.0, |(c, _)| c.x)
            })
            .collect()
    }

    #[test]
    fn the_face_averages_about_0_7() {
        let mut sum = 0.0;
        for i in 0..100 {
            sum += face_at((i as f64 / 100.0 - 0.5) * 3.0, 0.0).x;
        }
        assert!((0.4..1.0).contains(&(sum / 100.0)), "{}", sum / 100.0);
    }

    #[test]
    fn phases_light_the_right_side() {
        let full = across(&look(0.0));
        assert!(full.iter().all(|&x| x > 0.1), "full moon lit everywhere: {full:?}");
        // a half moon lit from the right: the right half bright, the left dark
        let half = across(&look(90.0));
        assert!(half[0] < 0.01 && half[18] > 0.1, "{half:?}");
        // past new moon the other side is lit
        let other = across(&look(270.0));
        assert!(other[0] > 0.1 && other[18] < 0.01, "{other:?}");
        // a new moon is dark but for the earthshine
        let new = across(&Look { earthshine: 1.0, ..look(180.0) });
        assert!(new.iter().all(|&x| x < 0.15 && x > 0.0), "{new:?}");
    }

    #[test]
    fn tilt_turns_the_lit_side() {
        // a half moon tilted a quarter turn is lit from above
        let l = Look { tilt: 90.0, ..look(90.0) };
        let m = Vec3::Z;
        let r = 0.05f64;
        let at = |a: f64| sample(v3(0.0, a.sin(), a.cos()).normalized(), m, r, &l).map_or(0.0, |(c, _)| c.x);
        assert!(at(0.04) > 0.1 && at(-0.04) < 0.01);
    }

    /// Close-ups of the moon in a night sky at several phases and tilts, into the folder named
    /// by VF_MOON_OUT (development aid: `cargo test --release moon_closeups -- --ignored`).
    #[test]
    #[ignore]
    fn moon_closeups() {
        use crate::engine::{presets, render};
        let Ok(dir) = std::env::var("VF_MOON_OUT") else { return };
        let mut scene = presets::default_scene();
        scene.objects.clear();
        scene.sky = crate::engine::sky::Sky::default();
        let sky = &mut scene.sky;
        sky.moon = true;
        sky.glow_exponent = 60.0;
        sky.sun_elevation = 30.0;
        sky.sun_color = v3(0.8, 0.85, 1.0);
        sky.sun_intensity = 0.8;
        sky.sun_disc_color = v3(0.95, 0.95, 1.0);
        sky.sun_halo_color = v3(0.5, 0.55, 0.7);
        sky.dome_color = v3(0.02, 0.03, 0.08);
        sky.horizon_color = v3(0.08, 0.1, 0.2);
        sky.cumulus.enabled = false;
        sky.stars = true;
        sky.haze = 0.0;
        let sun = sky.sun_dir();
        scene.camera.position = Vec3::ZERO;
        scene.camera.look_at(sun * 100.0);
        scene.camera.fov = 5.0;
        for (phase, tilt, soft) in [(0.0, 0.0, 0.1), (60.0, 20.0, 0.1), (100.0, 0.0, 0.1), (140.0, -30.0, 0.1), (220.0, -29.0, 0.0), (300.0, 12.0, 0.4)] {
            let mut s = scene.clone();
            s.sky.moon_phase = phase;
            s.sky.moon_tilt = tilt;
            s.sky.moon_softness = soft;
            s.sky.moon_earthshine = 0.5;
            let (w, h) = (240, 240);
            let fb = render::Framebuffer::new(w, h);
            render::render(&s, render::RenderSettings { width: w, height: h, ..Default::default() }, &fb);
            let _ = image::save_buffer(format!("{dir}/moon-{phase:03}.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8);
        }
    }

    /// Preset scenes made moonlit, with the moon turned into view, into VF_MOON_OUT
    /// (development aid: `cargo test --release moonlit_presets -- --ignored`).
    #[test]
    #[ignore]
    fn moonlit_presets() {
        use crate::engine::{presets, render};
        let Ok(dir) = std::env::var("VF_MOON_OUT") else { return };
        for (name, mut scene) in [("lake", presets::lake_scene()), ("synthwave", presets::synthwave_scene()), ("desert", presets::desert_portal_scene())] {
            for (k, moonlit) in [false, true].into_iter().enumerate() {
                let mut s = scene.clone();
                if moonlit {
                    s.sky.make_moonlit();
                    s.sky.moon_phase = 40.0;
                    // the moon low ahead of the camera, so it is in the picture
                    let f = s.camera.forward();
                    s.sky.sun_azimuth = f.x.atan2(f.z).to_degrees().rem_euclid(360.0) + 12.0;
                    s.sky.sun_elevation = 14.0;
                }
                let (w, h) = (480, 300);
                let fb = render::Framebuffer::new(w, h);
                render::render(&s, render::RenderSettings { width: w, height: h, ..Default::default() }, &fb);
                let _ = image::save_buffer(format!("{dir}/{name}-{k}.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8);
            }
            scene.objects.clear();
        }
    }

    #[test]
    fn misses_and_rim() {
        assert!(sample(v3(0.0, 0.0, -1.0), Vec3::Z, 0.05, &look(0.0)).is_none());
        assert!(sample(v3(0.06f64.sin(), 0.0, 0.06f64.cos()), Vec3::Z, 0.05, &look(0.0)).is_none());
        let (_, cover) = sample(Vec3::Z, Vec3::Z, 0.05, &look(0.0)).unwrap();
        assert_eq!(cover, 1.0);
    }
}
