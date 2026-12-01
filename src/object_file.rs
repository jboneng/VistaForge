//! Object files (.vfobj): one or more objects saved to reuse in other scenes. Plain JSON,
//! self-contained: the pictures the objects' materials and light gels use, and the font of
//! 3D text, travel inside the file, so it works on another computer too.
//!
//! ```json
//! { "format": "vista-forge-object", "version": 1, "app": "Vista Forge 0.6.0",
//!   "name": "Lamp post",
//!   "objects": [ { "name": "...", "shape": ..., "transform": ..., "material": ... }, ... ],
//!   "files": [ { "path": "C:\\textures\\rust.png", "name": "rust.png", "data": "<base64>" } ] }
//! ```
//!
//! Objects are any kind the scene holds: primitives, terrains, metaballs, lathe and sweep
//! objects, 3D text, trees and imported models (their triangles are in the file), with their
//! materials, procedural textures and picture maps. They are stored standing on the ground at
//! the origin (the middle of their footprint at x = z = 0, their lowest point at y = 0), so
//! adding them puts them in front of the camera. Boolean groups keep their numbers in the
//! file and get new ones when added. Files saved before the header existed (a bare list of
//! objects) still open.

use crate::engine::scene::{Material, Object, Shape};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const FORMAT: &str = "vista-forge-object";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "vfobj";

#[derive(Serialize, Deserialize)]
struct ObjectFile {
    format: String,
    version: u32,
    #[serde(default)]
    app: String,
    #[serde(default)]
    name: String,
    objects: Vec<Object>,
    /// Pictures and fonts the objects use, by the path the objects name them with.
    #[serde(default)]
    files: Vec<Embedded>,
}

#[derive(Serialize, Deserialize)]
struct Embedded {
    path: String,
    name: String,
    /// The file's bytes, base64.
    data: String,
}

/// Every outside file an object refers to: picture maps, light gels and a text's font.
fn paths_mut(o: &mut Object) -> Vec<&mut String> {
    let mut out: Vec<&mut String> = Vec::new();
    let mats: Vec<&mut Material> = std::iter::once(&mut o.material).chain(o.parts.iter_mut()).collect();
    for m in mats {
        let maps = &mut m.maps;
        for slot in [&mut maps.color, &mut maps.bump, &mut maps.normal, &mut maps.specular, &mut maps.reflection, &mut maps.transparency, &mut maps.glow, &mut maps.environment].into_iter().flatten() {
            out.push(&mut slot.path);
            // the frames of a moving picture travel with the object too
            if let Some(c) = &mut slot.clip {
                out.extend(c.files_mut());
            }
        }
    }
    if let Some(g) = o.light.as_mut().and_then(|l| l.gel.as_mut()) {
        out.push(&mut g.path);
    }
    if let Some(t) = o.text.as_mut() {
        out.push(&mut t.font);
    }
    out
}

/// Whether a path names a file on disk (not a built-in picture or font).
fn is_file(p: &str) -> bool {
    !p.is_empty() && !p.starts_with("builtin:") && p != crate::engine::text3d::BUILTIN_SANS && p != crate::engine::text3d::BUILTIN_MONO
}

/// Save objects to `path`, standing at the origin, with the files they use inside. Returns
/// the files that could not be read (the objects are saved anyway, without them).
pub fn save(path: &Path, name: &str, objs: &[Object]) -> Result<Vec<String>, String> {
    if objs.is_empty() {
        return Err("Select the objects to save first".into());
    }
    let mut objs: Vec<Object> = objs.to_vec();
    crate::library::stand_at_origin(&mut objs);
    let mut files: Vec<Embedded> = Vec::new();
    let mut missing = Vec::new();
    for o in &mut objs {
        for p in paths_mut(o) {
            if !is_file(p) || files.iter().any(|f| f.path == *p) || missing.contains(p) {
                continue;
            }
            match std::fs::read(&*p) {
                Ok(bytes) => {
                    let name = Path::new(&*p).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
                    files.push(Embedded { path: p.clone(), name, data: base64_encode(&bytes) });
                }
                Err(_) => missing.push(p.clone()),
            }
        }
    }
    let file = ObjectFile { format: FORMAT.into(), version: VERSION, app: format!("Vista Forge {}", env!("CARGO_PKG_VERSION")), name: name.into(), objects: objs, files };
    // models make long lists of numbers: those files are written compactly
    let models = file.objects.iter().any(|o| matches!(o.shape, Shape::Mesh(_) | Shape::Terrain(_)));
    let text = if models { serde_json::to_string(&file) } else { serde_json::to_string_pretty(&file) }.map_err(|e| e.to_string())?;
    // a failed save never destroys the old file
    let tmp = path.with_extension("vfobj.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("can't write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("can't replace {}: {e}", path.display()))?;
    Ok(missing)
}

/// Read an object file: its name and objects, standing at the origin. The pictures and fonts
/// inside are kept in Vista Forge's own folders (once per content) and the objects point there.
pub fn load(path: &Path) -> Result<(String, Vec<Object>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let (name, mut objs, files) = if text.trim_start().starts_with('[') {
        // saved before the header existed: a bare list, its pictures already on this computer
        let objs: Vec<Object> = serde_json::from_str(&text).map_err(|e| format!("{} is damaged: {e}", path.display()))?;
        (stem, objs, Vec::new())
    } else {
        let f: ObjectFile = serde_json::from_str(&text).map_err(|e| format!("{} is not a valid object file: {e}", path.display()))?;
        if f.format != FORMAT {
            return Err(format!("{} is not a Vista Forge object file (format \"{}\")", path.display(), f.format));
        }
        if f.version > VERSION {
            return Err(format!("{} was written by a newer version of Vista Forge (object format {})", path.display(), f.version));
        }
        (if f.name.trim().is_empty() { stem } else { f.name }, f.objects, f.files)
    };
    let mut moved: HashMap<String, String> = HashMap::new();
    for f in &files {
        let bytes = base64_decode(&f.data).ok_or_else(|| format!("{} is damaged: the file {} inside can't be read", path.display(), f.name))?;
        let font = f.name.to_ascii_lowercase().ends_with(".ttf") || f.name.to_ascii_lowercase().ends_with(".otf");
        let kept = crate::library::keep_bytes(if font { "Fonts" } else { "Pictures" }, &f.name, &bytes)?;
        moved.insert(f.path.clone(), kept);
    }
    for o in &mut objs {
        for p in paths_mut(o) {
            if let Some(n) = moved.get(p.as_str()) {
                *p = n.clone();
            }
        }
        if let Shape::Terrain(hf) = &mut o.shape {
            hf.after_load();
        }
        crate::engine::track::upgrade(o);
    }
    if objs.is_empty() {
        return Err(format!("{} holds no objects", path.display()));
    }
    Ok((name, objs))
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                out.push(B64[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut val = [255u8; 256];
    for (i, &c) in B64.iter().enumerate() {
        val[c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        let v = val[c as usize];
        if v == 255 {
            return None;
        }
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::math::{v3, Vec3};

    #[test]
    fn base64_round_trips() {
        for n in 0..10 {
            let bytes: Vec<u8> = (0..n * 7 + 1).map(|i| (i * 37 + n) as u8).collect();
            assert_eq!(base64_decode(&base64_encode(&bytes)).unwrap(), bytes);
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
    }

    #[test]
    fn objects_travel_with_their_pictures() {
        let dir = std::env::temp_dir().join(format!("vf-objfile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a picture of our own, then remove it after saving: the file must still bring it
        let pic = dir.join("stripes.png");
        image::save_buffer(&pic, &[255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 255, 255, 255, 255, 255], 2, 2, image::ColorType::Rgba8).unwrap();
        let mut ball = Object::new("Ball", Shape::Sphere).at(v3(30.0, 5.0, -4.0)).scaled(Vec3::splat(2.0));
        ball.material.maps.color = Some(crate::engine::image_map::MapSlot::new(&pic.to_string_lossy()));
        ball.material.texture = crate::engine::presets::material("Marble").texture;
        let blob = crate::engine::blob::new_object(crate::engine::blob::Blob::default(), 3.0).at(v3(34.0, 1.5, -4.0));
        let vase = crate::engine::lathe::new_lathe(crate::engine::lathe::Lathe::default(), 4.0).at(v3(26.0, 2.0, -4.0));
        let file = dir.join("set.vfobj");
        let missing = save(&file, "Set", &[ball, blob, vase]).unwrap();
        assert!(missing.is_empty());
        std::fs::remove_file(&pic).unwrap();
        let (name, back) = load(&file).unwrap();
        assert_eq!(name, "Set");
        assert_eq!(back.len(), 3);
        // the picture came out of the file, into a folder of ours, and reads back the same
        let p = &back[0].material.maps.color.as_ref().unwrap().path;
        assert_ne!(p, &pic.to_string_lossy());
        let img = image::open(p).unwrap().to_rgba8();
        assert_eq!(img.get_pixel(1, 0).0, [0, 0, 255, 255]);
        // the procedural texture, the metaballs and the lathe are all there
        assert!(back[0].material.texture.is_some());
        assert!(matches!(back[1].shape, Shape::Blob(_)));
        assert!(back[2].lathe.is_some() && matches!(back[2].shape, Shape::Mesh(_)));
        // standing on the ground at the origin, still side by side
        assert!((back[1].transform.position.x - back[2].transform.position.x - 8.0).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_object_files_still_open() {
        let dir = std::env::temp_dir().join(format!("vf-objfile-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Old one.vfobj");
        std::fs::write(&file, serde_json::to_string(&vec![Object::new("Cube", Shape::Cube)]).unwrap()).unwrap();
        let (name, objs) = load(&file).unwrap();
        assert_eq!((name.as_str(), objs.len()), ("Old one", 1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
