//! The program's icon, rendered by its own engine: a chrome metaball blob hovering over the
//! opening scene's neon grid, in front of its striped synthwave sun. Chrome needs something
//! bright to mirror, and the grid and the sun give it that.
//! `vista-forge --icon assets/icon` renders it and writes every file the platforms use.

use crate::engine::blob::{self, Blob, BlobPart};
use crate::engine::math::v3;
use crate::engine::presets;
use crate::engine::scene::Scene;

pub fn icon_scene() -> Scene {
    let mut s = presets::default_scene();
    // the grid, the sun and its slats, and the two coloured lights stay
    s.objects.retain(|o| o.name == "Neon grid" || o.name == "Sun" || o.name.starts_with("Sun slat") || o.light.is_some());
    // the blob: a big ball with a smaller one melting off it up to the right and a little one
    // down to the left, joined by smooth necks, in chrome
    let b = Blob::new(vec![BlobPart::ball(v3(0.0, 0.0, 0.0), 1.0), BlobPart::ball(v3(0.82, 0.62, 0.0), 0.64), BlobPart::ball(v3(-0.8, -0.46, 0.1), 0.5)], 0.3);
    let mut blob = blob::new_object(b, 12.5).at(v3(-0.7, 6.8, -8.0));
    // a bright chrome that mirrors nearly all it sees (the library's chrome is darker)
    blob.material.diffuse_color = v3(0.95, 0.95, 0.97);
    blob.material.ambient_color = v3(0.95, 0.95, 0.97);
    blob.material.reflection = 0.95;
    s.objects.push(blob);
    // a brighter sky above and behind for the chrome to mirror
    s.sky.dome_color = v3(0.55, 0.12, 0.62);
    s.sky.horizon_spread = 1.4;
    s.camera.fov = 44.0;
    s.camera.position = v3(0.0, 6.0, -30.0);
    s.camera.look_at(v3(0.0, 12.0, 100.0));
    s
}

/// How much of a pixel at (x, y) of an n x n picture lies inside a rounded square inset by
/// `margin` with corner `radius` (both in pixels), from 4 x 4 samples.
fn coverage(x: u32, y: u32, n: f64, margin: f64, radius: f64) -> f64 {
    let (lo, hi) = (margin, n - margin);
    let mut inside = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            let px = x as f64 + (sx as f64 + 0.5) / 4.0;
            let py = y as f64 + (sy as f64 + 0.5) / 4.0;
            let cx = px.clamp(lo + radius, hi - radius);
            let cy = py.clamp(lo + radius, hi - radius);
            if px >= lo && px <= hi && py >= lo && py <= hi && (px - cx).hypot(py - cy) <= radius {
                inside += 1;
            }
        }
    }
    inside as f64 / 16.0
}

/// The picture cut to a rounded square tile on a clear background: inset by `margin` of the
/// width, corners rounded by `radius` of it, a thin light rim along the edge, and with
/// `shadow` a soft shadow below.
fn tile(art: &image::RgbaImage, margin: f64, radius: f64, shadow: bool) -> image::RgbaImage {
    let n = art.width();
    let nf = n as f64;
    let (m, r) = (margin * nf, radius * nf);
    // the art fills the tile; scaled to its size
    let inner = (nf - 2.0 * m).round().max(1.0) as u32;
    let art = image::imageops::resize(art, inner, inner, image::imageops::FilterType::Lanczos3);
    let mut out = image::RgbaImage::new(n, n);
    if shadow {
        // a soft shadow: the tile's shape, lowered, blurred and faint
        let mut s = image::GrayImage::new(n, n);
        let drop = (nf * 0.012).round() as u32;
        for y in 0..n {
            for x in 0..n {
                let c = coverage(x, y.saturating_sub(drop), nf, m, r);
                s.put_pixel(x, y, image::Luma([(c * 255.0) as u8]));
            }
        }
        let s = image::imageops::blur(&s, (nf * 0.012) as f32);
        for (x, y, p) in out.enumerate_pixels_mut() {
            *p = image::Rgba([0, 0, 0, (s.get_pixel(x, y)[0] as f64 * 0.45) as u8]);
        }
    }
    let rim = (nf * 0.006).max(1.0);
    for y in 0..n {
        for x in 0..n {
            let c = coverage(x, y, nf, m, r);
            if c <= 0.0 {
                continue;
            }
            let (ax, ay) = ((x as f64 - m).clamp(0.0, inner as f64 - 1.0) as u32, (y as f64 - m).clamp(0.0, inner as f64 - 1.0) as u32);
            let a = art.get_pixel(ax, ay).0;
            let mut col = [a[0] as f64, a[1] as f64, a[2] as f64];
            // a faint light rim just inside the edge, so the tile reads on dark backgrounds
            let inner_c = coverage(x, y, nf, m + rim, (r - rim).max(0.0));
            let edge = (c - inner_c).clamp(0.0, 1.0) * 0.35;
            for v in &mut col {
                *v += (255.0 - *v) * edge;
            }
            // laid over whatever lies below (the shadow), by how much of the pixel it covers
            let below = out.get_pixel(x, y).0;
            let ba = below[3] as f64 / 255.0;
            let oa = c + ba * (1.0 - c);
            let mix = |f: f64, b: u8| ((f * c + b as f64 * ba * (1.0 - c)) / oa.max(1e-9)).round().clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, image::Rgba([mix(col[0], below[0]), mix(col[1], below[1]), mix(col[2], below[2]), (oa * 255.0).round() as u8]));
        }
    }
    out
}

fn png(img: &image::RgbaImage) -> Vec<u8> {
    let mut b = Vec::new();
    image::DynamicImage::ImageRgba8(img.clone()).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).expect("png");
    b
}

fn sized(img: &image::RgbaImage, n: u32) -> image::RgbaImage {
    image::imageops::resize(img, n, n, image::imageops::FilterType::Lanczos3)
}

/// A picture as an icon bitmap: the header, the colours bottom row first (blue, green, red,
/// alpha) and an empty mask (the alpha says what is clear).
fn dib(img: &image::RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mask_row = (w as usize).div_ceil(32) * 4;
    let mut b = Vec::with_capacity(40 + (w * h * 4) as usize + mask_row * h as usize);
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    // the height counts the colours and the mask
    b.extend((2 * h as i32).to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend([0u8; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            b.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    b.extend(std::iter::repeat_n(0u8, mask_row * h as usize));
    b
}

/// A Windows icon holding each size: as a bitmap below 256, which every reader understands,
/// and as a PNG at 256.
fn ico(img: &image::RgbaImage, sizes: &[u32]) -> Vec<u8> {
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&n| if n >= 256 { png(&sized(img, n)) } else { dib(&sized(img, n)) }).collect();
    let mut b = Vec::new();
    b.extend([0u8, 0, 1, 0]);
    b.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len();
    for (&n, p) in sizes.iter().zip(&pngs) {
        let d = if n >= 256 { 0 } else { n as u8 };
        b.extend([d, d, 0, 0]);
        b.extend(1u16.to_le_bytes());
        b.extend(32u16.to_le_bytes());
        b.extend((p.len() as u32).to_le_bytes());
        b.extend((offset as u32).to_le_bytes());
        offset += p.len();
    }
    for p in &pngs {
        b.extend(p);
    }
    b
}

/// A macOS icon: each size as a PNG under its type.
fn icns(img: &image::RgbaImage) -> Vec<u8> {
    let entries = [("icp4", 16), ("icp5", 32), ("ic11", 32), ("ic12", 64), ("ic07", 128), ("ic13", 256), ("ic08", 256), ("ic14", 512), ("ic09", 512), ("ic10", 1024)];
    let mut body = Vec::new();
    for (kind, n) in entries {
        let p = png(&sized(img, n));
        body.extend(kind.as_bytes());
        body.extend(((p.len() + 8) as u32).to_be_bytes());
        body.extend(p);
    }
    let mut b = Vec::new();
    b.extend(b"icns");
    b.extend(((body.len() + 8) as u32).to_be_bytes());
    b.extend(body);
    b
}

/// Render the icon and write it in every form into `dir`: the picture itself, the tile at
/// each size, the Windows .ico and the macOS .icns. `samples` sets the grid of rays per
/// pixel (1 for a quick look).
pub fn write_icons(dir: &std::path::Path, size: u32, samples: u32) -> std::io::Result<()> {
    use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
    std::fs::create_dir_all(dir)?;
    let scene = icon_scene();
    let fb = Framebuffer::new(size, size);
    let sampling = if samples > 1 { Sampling::Grid(samples) } else { Sampling::One };
    let t = std::time::Instant::now();
    render(&scene, RenderSettings { width: size, height: size, sampling, antialias: true, soft_shadows: 8, caustics: 0, gi: 0, ..Default::default() }, &fb);
    println!("rendered {size} x {size} in {:.1} s", t.elapsed().as_secs_f64());
    let art = image::RgbaImage::from_raw(size, size, fb.to_rgba8()).expect("picture");
    let save = |name: &str, img: &image::RgbaImage| -> std::io::Result<()> {
        img.save(dir.join(name)).map_err(std::io::Error::other)?;
        println!("wrote {}", dir.join(name).display());
        Ok(())
    };
    save("icon-art.png", &art)?;
    // Windows and Linux: the tile fills nearly all of its square
    let app = tile(&art, 0.03, 0.2, false);
    save("vista-forge.png", &sized(&app, 512))?;
    save("vista-forge-256.png", &sized(&app, 256))?;
    std::fs::write(dir.join("vista-forge.ico"), ico(&app, &[16, 20, 24, 32, 40, 48, 64, 96, 128, 256]))?;
    println!("wrote {}", dir.join("vista-forge.ico").display());
    // macOS: Apple's grid, a tile of 824 in 1024 with a soft shadow
    let mac = tile(&sized(&art, 1024), 100.0 / 1024.0, 185.0 / 1024.0, true);
    std::fs::write(dir.join("vista-forge.icns"), icns(&mac))?;
    println!("wrote {}", dir.join("vista-forge.icns").display());
    // how it looks small, side by side
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let w: u32 = sizes.iter().sum::<u32>() + 8 * (sizes.len() as u32 + 1);
    let mut sheet = image::RgbaImage::from_pixel(w * 2, 256 + 16, image::Rgba([235, 235, 238, 255]));
    let mut x = 8;
    for (k, &n) in sizes.iter().enumerate() {
        let small = sized(&app, n);
        for half in 0..2u32 {
            let ox = x + half * w;
            if half == 1 {
                for yy in 0..(256 + 16) {
                    for xx in (ox - 8)..(ox + n + 8).min(w * 2) {
                        sheet.put_pixel(xx, yy, image::Rgba([30, 30, 34, 255]));
                    }
                }
            }
            image::imageops::overlay(&mut sheet, &small, ox as i64, (8 + 256 - n) as i64);
        }
        x += n + 8;
        let _ = k;
    }
    save("icon-sizes.png", &sheet)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> image::RgbaImage {
        image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([(x * 4) as u8, (y * 4) as u8, 128, 255]))
    }

    #[test]
    fn the_windows_icon_lists_each_size_where_its_picture_lies() {
        let b = ico(&picture(), &[16, 32, 256]);
        assert_eq!(&b[..6], &[0, 0, 1, 0, 3, 0]);
        for k in 0..3 {
            let e = 6 + 16 * k;
            let size = u32::from_le_bytes(b[e + 8..e + 12].try_into().unwrap()) as usize;
            let at = u32::from_le_bytes(b[e + 12..e + 16].try_into().unwrap()) as usize;
            assert!(at + size <= b.len());
            if k == 2 {
                assert_eq!(&b[at..at + 8], b"\x89PNG\r\n\x1a\n");
            } else {
                // a bitmap: its header, then colours and mask for a picture this size
                let n = [16usize, 32][k];
                assert_eq!(u32::from_le_bytes(b[at..at + 4].try_into().unwrap()), 40);
                assert_eq!(size, 40 + n * n * 4 + n.div_ceil(32) * 4 * n);
            }
        }
        // 256 is written as 0
        assert_eq!(b[6 + 32], 0);
    }

    #[test]
    fn the_macos_icon_entries_add_up_to_its_length() {
        let b = icns(&picture());
        assert_eq!(&b[..4], b"icns");
        assert_eq!(u32::from_be_bytes(b[4..8].try_into().unwrap()) as usize, b.len());
        let mut at = 8;
        let mut kinds = Vec::new();
        while at < b.len() {
            kinds.push(String::from_utf8_lossy(&b[at..at + 4]).into_owned());
            assert_eq!(&b[at + 8..at + 16], b"\x89PNG\r\n\x1a\n");
            at += u32::from_be_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        }
        assert_eq!(at, b.len());
        assert!(kinds.iter().any(|k| k == "ic10"));
    }

    #[test]
    fn the_tile_is_clear_outside_and_solid_inside() {
        let t = tile(&picture(), 0.1, 0.2, false);
        assert_eq!(t.get_pixel(0, 0)[3], 0);
        assert_eq!(t.get_pixel(32, 32)[3], 255);
        // the corner is rounded: just inside the square's corner is still clear
        assert_eq!(t.get_pixel(8, 8)[3], 0);
    }
}
