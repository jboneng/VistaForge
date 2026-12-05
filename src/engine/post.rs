//! Effects laid over the finished picture, the way 90s renderers did them: glow halos, where
//! bright parts of the picture bleed a soft halo into their surroundings, and lens flares,
//! the glow, streak and string of coloured rings a bright light throws across a camera lens.

use super::geometry::World;
use super::math::Ray;
use std::sync::atomic::Ordering;

/// How bright a pixel must be before it starts to bleed a halo (0..1).
const HALO_START: f32 = 0.88;

/// Add the sky's glow halos and lens flares to the finished picture in `fb`.
pub fn apply(world: &World, fb: &super::render::Framebuffer) {
    let sky = &world.scene.sky;
    if sky.halo <= 0.0 && sky.flare <= 0.0 {
        return;
    }
    let (w, h) = (fb.width as usize, fb.height as usize);
    if w < 2 || h < 2 {
        return;
    }
    let raw: Vec<u32> = fb
        .pixels
        .iter()
        .map(|p| p.load(Ordering::Relaxed))
        .collect();
    let mut img: Vec<[f32; 3]> = raw
        .iter()
        .map(|&p| {
            [
                ((p >> 16) & 255) as f32 / 255.0,
                ((p >> 8) & 255) as f32 / 255.0,
                (p & 255) as f32 / 255.0,
            ]
        })
        .collect();
    if sky.halo > 0.0 {
        halos(
            &mut img,
            w,
            h,
            sky.halo as f32,
            (sky.halo_size * w as f64).max(1.0) as usize,
        );
    }
    if sky.flare > 0.0 {
        flares(world, &mut img, w, h, sky.flare as f32, sky.flare_lights);
    }
    for (k, c) in img.iter().enumerate() {
        let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        fb.pixels[k].store(
            (raw[k] & 0xFF00_0000) | (b(c[0]) << 16) | (b(c[1]) << 8) | b(c[2]),
            Ordering::Relaxed,
        );
    }
}

/// Spread the bright parts of the picture into a soft halo (three box blurs, close to a
/// Gaussian) and add it back.
fn halos(img: &mut [[f32; 3]], w: usize, h: usize, strength: f32, radius: usize) {
    let mut glow: Vec<[f32; 3]> = img
        .iter()
        .map(|c| {
            let m = c[0].max(c[1]).max(c[2]);
            let k = ((m - HALO_START) / (1.0 - HALO_START))
                .clamp(0.0, 1.0)
                .powi(2);
            [c[0] * k, c[1] * k, c[2] * k]
        })
        .collect();
    let r = (radius / 2).max(1);
    for _ in 0..3 {
        box_blur(&mut glow, w, h, r, true);
        box_blur(&mut glow, w, h, r, false);
    }
    for (c, g) in img.iter_mut().zip(&glow) {
        for k in 0..3 {
            // "screen": light only fills the room left below white, so a bright sky stays itself
            c[k] += (g[k] * strength * 1.5).min(1.0) * (1.0 - c[k]).max(0.0);
        }
    }
}

/// A running-sum box blur of radius `r`, along rows (`across`) or columns.
fn box_blur(img: &mut [[f32; 3]], w: usize, h: usize, r: usize, across: bool) {
    let (lines, len) = if across { (h, w) } else { (w, h) };
    let at = |line: usize, i: usize| if across { line * w + i } else { i * w + line };
    let mut line_buf = vec![[0.0f32; 3]; len];
    let norm = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        for (i, c) in line_buf.iter_mut().enumerate() {
            *c = img[at(line, i)];
        }
        let mut sum = [0.0f32; 3];
        // edges repeat the outermost pixel
        let get = |i: isize| line_buf[i.clamp(0, len as isize - 1) as usize];
        for i in -(r as isize)..=(r as isize) {
            let c = get(i);
            for k in 0..3 {
                sum[k] += c[k];
            }
        }
        for i in 0..len {
            img[at(line, i)] = [sum[0] * norm, sum[1] * norm, sum[2] * norm];
            let (add, sub) = (
                get(i as isize + r as isize + 1),
                get(i as isize - r as isize),
            );
            for k in 0..3 {
                sum[k] += add[k] - sub[k];
            }
        }
    }
}

/// One light the camera sees: where it is in the picture (pixels), its colour and brightness.
struct Source {
    x: f32,
    y: f32,
    color: [f32; 3],
    strength: f32,
}

/// The sun (and lights) that are in the picture and not hidden behind anything.
fn sources(world: &World, w: usize, h: usize, flare: f32, lights: bool) -> Vec<Source> {
    let scene = world.scene;
    let cam = &scene.camera;
    let aspect = w as f64 / h as f64;
    let to_px = |(u, v): (f64, f64)| ((u + 0.5) as f32 * w as f32, (0.5 - v) as f32 * h as f32);
    let in_view = |x: f32, y: f32| {
        x >= -(w as f32) * 0.1
            && x <= w as f32 * 1.1
            && y >= -(h as f32) * 0.1
            && y <= h as f32 * 1.1
    };
    let mut out = Vec::new();
    let sky = &scene.sky;
    if sky.sun_visible && sky.sun_elevation > -2.0 {
        let d = sky.sun_dir();
        if let Some(p) = cam.project(cam.position + d * 1e7, aspect) {
            let (x, y) = to_px(p);
            if in_view(x, y)
                && world
                    .nearest(&Ray::new(cam.position, d), 1e-4, f64::INFINITY)
                    .is_none()
            {
                let c = sky.sun_disc_color;
                // a sun low in the sky is dimmer
                let fade = ((sky.sun_elevation + 2.0) / 8.0).clamp(0.2, 1.0) as f32;
                out.push(Source {
                    x,
                    y,
                    color: [c.x as f32, c.y as f32, c.z as f32],
                    strength: flare * fade * sky.sun_intensity.min(1.5) as f32,
                });
            }
        }
    }
    if lights {
        for (_, o, l) in scene.lights() {
            let p = o.transform.position;
            let Some(sp) = cam.project(p, aspect) else {
                continue;
            };
            let (x, y) = to_px(sp);
            let to = p - cam.position;
            let dist = to.length();
            if !in_view(x, y)
                || dist < 1e-6
                || world
                    .nearest(&Ray::new(cam.position, to / dist), 1e-4, dist - 1e-3)
                    .is_some()
            {
                continue;
            }
            let c = l.color;
            out.push(Source {
                x,
                y,
                color: [c.x as f32, c.y as f32, c.z as f32],
                strength: flare * 0.35 * (l.intensity as f32).min(2.0),
            });
        }
    }
    out
}

/// The flare a light throws across the lens: a glow around it, a horizontal streak, and a
/// string of rings and discs along the line from the light through the picture's centre.
fn flares(world: &World, img: &mut [[f32; 3]], w: usize, h: usize, flare: f32, lights: bool) {
    let size = w.max(h) as f32;
    for s in sources(world, w, h, flare, lights) {
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let (ax, ay) = (cx - s.x, cy - s.y);
        let tint = |c: [f32; 3], k: [f32; 3]| [c[0] * k[0], c[1] * k[1], c[2] * k[2]];
        // glow around the light
        spot(
            img,
            w,
            h,
            s.x,
            s.y,
            size * 0.16,
            tint(s.color, [1.0, 0.9, 0.75]),
            s.strength * 0.6,
            Shape::Glow,
        );
        // a thin horizontal streak through it
        streak(
            img,
            w,
            h,
            s.x,
            s.y,
            size * 0.45,
            tint(s.color, [1.0, 0.95, 0.9]),
            s.strength * 0.5,
        );
        // the ghosts: discs and rings along the axis through the centre
        let ghosts: [(f32, f32, [f32; 3], f32, Shape); 7] = [
            (0.35, 0.025, [0.6, 0.9, 1.0], 0.35, Shape::Disc),
            (0.6, 0.05, [0.5, 1.0, 0.6], 0.22, Shape::Disc),
            (0.85, 0.012, [1.0, 1.0, 0.8], 0.45, Shape::Disc),
            (1.25, 0.035, [1.0, 0.6, 0.3], 0.25, Shape::Disc),
            (1.5, 0.09, [0.8, 0.5, 1.0], 0.3, Shape::Ring),
            (1.8, 0.03, [0.4, 0.7, 1.0], 0.3, Shape::Disc),
            (2.1, 0.14, [1.0, 0.75, 0.45], 0.18, Shape::Ring),
        ];
        for (t, r, c, k, shape) in ghosts {
            spot(
                img,
                w,
                h,
                s.x + ax * t,
                s.y + ay * t,
                size * r,
                tint(s.color, c),
                s.strength * k,
                shape,
            );
        }
    }
}

#[derive(Clone, Copy)]
enum Shape {
    Glow,
    Disc,
    Ring,
}

#[allow(clippy::too_many_arguments)]
fn spot(
    img: &mut [[f32; 3]],
    w: usize,
    h: usize,
    x: f32,
    y: f32,
    r: f32,
    c: [f32; 3],
    k: f32,
    shape: Shape,
) {
    if r < 0.5 || k <= 0.0 {
        return;
    }
    let reach = match shape {
        Shape::Glow => r,
        Shape::Disc => r * 1.15,
        Shape::Ring => r * 1.3,
    };
    let (x0, x1) = (
        ((x - reach).floor().max(0.0)) as usize,
        ((x + reach).ceil().min(w as f32 - 1.0)).max(0.0) as usize,
    );
    let (y0, y1) = (
        ((y - reach).floor().max(0.0)) as usize,
        ((y + reach).ceil().min(h as f32 - 1.0)).max(0.0) as usize,
    );
    if x - reach > w as f32 || y - reach > h as f32 || x + reach < 0.0 || y + reach < 0.0 {
        return;
    }
    for py in y0..=y1 {
        for px in x0..=x1 {
            let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt() / r;
            let a = match shape {
                // bright in the middle, fading smoothly to nothing at the edge
                Shape::Glow => (1.0 - d).max(0.0).powi(3),
                // flat, with a soft rim
                Shape::Disc => (1.0 - ((d - 0.85) / 0.25).clamp(0.0, 1.0)) * 0.7,
                // a thin bright circle
                Shape::Ring => (-((d - 1.0) / 0.08).powi(2)).exp(),
            };
            if a > 0.0 {
                let p = &mut img[py * w + px];
                for i in 0..3 {
                    p[i] += (c[i] * a * k).min(1.0) * (1.0 - p[i]).max(0.0);
                }
            }
        }
    }
}

fn streak(
    img: &mut [[f32; 3]],
    w: usize,
    h: usize,
    x: f32,
    y: f32,
    half: f32,
    c: [f32; 3],
    k: f32,
) {
    let thick = (h as f32 * 0.004).max(1.0);
    let (x0, x1) = (
        ((x - half).max(0.0)) as usize,
        ((x + half).min(w as f32 - 1.0)).max(0.0) as usize,
    );
    let (y0, y1) = (
        ((y - thick * 4.0).max(0.0)) as usize,
        ((y + thick * 4.0).min(h as f32 - 1.0)).max(0.0) as usize,
    );
    if x + half < 0.0 || x - half > w as f32 || y1 < y0 {
        return;
    }
    for py in y0..=y1 {
        let dy = (py as f32 + 0.5 - y) / thick;
        let across = (-dy * dy).exp();
        for px in x0..=x1 {
            let along = (1.0 - ((px as f32 + 0.5 - x).abs() / half))
                .max(0.0)
                .powi(2);
            let a = across * along;
            let p = &mut img[py * w + px];
            for i in 0..3 {
                p[i] += (c[i] * a * k).min(1.0) * (1.0 - p[i]).max(0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_the_total_and_spreads_it() {
        let (w, h) = (21, 21);
        let mut img = vec![[0.0f32; 3]; w * h];
        img[10 * w + 10] = [1.0, 1.0, 1.0];
        box_blur(&mut img, w, h, 2, true);
        box_blur(&mut img, w, h, 2, false);
        let total: f32 = img.iter().map(|c| c[0]).sum();
        assert!((total - 1.0).abs() < 1e-4);
        assert!(img[10 * w + 12][0] > 0.0 && img[10 * w + 13][0] == 0.0);
    }

    /// Development aid: `VF_POST_OUT=dir cargo test post::tests::look -- --ignored` saves
    /// renders with halos and flares to look at.
    #[test]
    #[ignore]
    fn look_beams() {
        use crate::engine::math::{v3, Vec3};
        use crate::engine::presets::create_object;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        // a dark night over the lake, with a spotlight and a radial light, each over a ball
        let mut s = crate::engine::presets::lake_scene();
        s.objects.retain(|o| matches!(o.shape, crate::engine::scene::Shape::Plane));
        s.sky.atmosphere = false;
        s.sky.flat_color = v3(0.02, 0.03, 0.06);
        s.sky.sun_intensity = 0.05;
        s.sky.sun_visible = false;
        s.sky.ambient_intensity = 0.1;
        let cam = s.camera.position;
        let f = s.camera.forward();
        let fwd = v3(f.x, 0.0, f.z).normalized();
        let right = Vec3::Y.cross(fwd).normalized();
        for (i, (kind, dx)) in [("Spotlight", -9.0), ("Radial Light", 9.0)].into_iter().enumerate() {
            let at = cam + fwd * 45.0 + right * dx;
            let mut l = create_object(kind, i);
            l.transform.position = v3(at.x, cam.y + 12.0, at.z);
            if let Some(light) = l.light.as_mut() {
                light.beam = 1.0;
                light.color = if i == 0 { v3(0.6, 0.9, 1.0) } else { v3(1.0, 0.7, 0.4) };
                light.intensity = 2.0;
            }
            s.objects.push(l);
            let mut ball = create_object("Sphere", 0);
            ball.transform.position = v3(at.x, cam.y + 5.0, at.z);
            ball.transform.scale = Vec3::splat(2.5);
            s.objects.push(ball);
        }
        let (w, h) = (640, 400);
        let fb = Framebuffer::new(w, h);
        let t = std::time::Instant::now();
        render(&s, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        println!("beams: {:.2} s", t.elapsed().as_secs_f64());
        image::save_buffer(dir.join("beams.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }

    #[test]
    #[ignore]
    fn look() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let dir =
            std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let mut scenes = vec![
            ("lake", crate::engine::presets::lake_scene()),
            ("synthwave", crate::engine::presets::default_scene()),
            ("citadel", crate::engine::presets::scifi_scene()),
        ];
        for (_, s) in scenes.iter_mut().take(1) {
            // turn towards the sun, keeping it off-centre so the flare's rings spread out
            let d = s.sky.sun_dir();
            let side = d.cross(crate::engine::math::Vec3::Y).normalized();
            s.sky.sun_elevation = s.sky.sun_elevation.clamp(6.0, 18.0);
            let d = s.sky.sun_dir();
            s.camera.look_at(
                s.camera.position + d * 100.0 + side * 12.0 - crate::engine::math::Vec3::Y * 4.0,
            );
        }
        for (name, s) in &mut scenes {
            for on in [false, true] {
                s.sky.halo = if on { 0.8 } else { 0.0 };
                s.sky.flare = if on { 1.0 } else { 0.0 };
                s.sky.flare_lights = true;
                let (w, h) = (640, 400);
                let fb = Framebuffer::new(w, h);
                render(
                    s,
                    RenderSettings {
                        width: w,
                        height: h,
                        sampling: Sampling::One,
                        antialias: true,
                        soft_shadows: 0,
                        caustics: 0,
                        gi: 0,
                        ..Default::default()
                    },
                    &fb,
                );
                image::save_buffer(
                    dir.join(format!("{name}{}.png", if on { "" } else { "_plain" })),
                    &fb.to_rgba8(),
                    w,
                    h,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn halos_only_come_from_bright_parts() {
        let (w, h) = (40, 40);
        let mut dim = vec![[0.5f32; 3]; w * h];
        halos(&mut dim, w, h, 1.0, 6);
        assert!(
            dim.iter().all(|c| (c[0] - 0.5).abs() < 1e-6),
            "a dull picture gets no halo"
        );
        let mut lit = vec![[0.0f32; 3]; w * h];
        lit[20 * w + 20] = [1.0, 1.0, 1.0];
        halos(&mut lit, w, h, 1.0, 6);
        assert!(lit[20 * w + 23][0] > 0.0, "a bright point glows around");
    }
}
