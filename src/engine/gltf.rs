//! glTF 2.0 models (.gltf with its .bin and pictures, or a single .glb): every mesh in the
//! default scene, placed by its node transforms, with its materials (base colour, metal and
//! roughness, normal maps, glow, see-through glass) and pictures, merged into one object with
//! one part per material, like an OBJ model.

use super::image_map::MapSlot;
use super::math::{v3, Vec3};
use super::mesh::{Mesh, Tri, NONE};
use super::obj::Imported;
use super::scene::{Material, Object, Shape};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A 4x4 transform, column-major like glTF.
type M4 = [f64; 16];

const IDENTITY: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for row in 0..4 {
            r[c * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[c * 4 + k]).sum();
        }
    }
    r
}

fn point(m: &M4, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
}

/// Normals go through the inverse transpose of the upper 3x3.
fn normal_matrix(m: &M4) -> [[f64; 3]; 3] {
    let a = |r: usize, c: usize| m[c * 4 + r];
    let cof = |r: usize, c: usize| {
        let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
        let (c1, c2) = ((c + 1) % 3, (c + 2) % 3);
        a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1)
    };
    // the cofactor matrix is the inverse transpose times the determinant; only the
    // direction matters, but a mirrored transform flips the sign, so keep it positive
    let det: f64 = (0..3).map(|c| a(0, c) * cof(0, c)).sum();
    let s = if det < 0.0 { -1.0 } else { 1.0 };
    std::array::from_fn(|r| std::array::from_fn(|c| cof(r, c) * s))
}

fn node_matrix(n: &Value) -> M4 {
    if let Some(m) = n.get("matrix").and_then(Value::as_array) {
        if m.len() == 16 {
            return std::array::from_fn(|i| m[i].as_f64().unwrap_or(0.0));
        }
    }
    let arr = |k: &str, d: &[f64]| -> Vec<f64> { n.get(k).and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_else(|| d.to_vec()) };
    let t = arr("translation", &[0.0, 0.0, 0.0]);
    let q = arr("rotation", &[0.0, 0.0, 0.0, 1.0]);
    let s = arr("scale", &[1.0, 1.0, 1.0]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    [r[0] * s[0], r[1] * s[0], r[2] * s[0], 0.0, r[3] * s[1], r[4] * s[1], r[5] * s[1], 0.0, r[6] * s[2], r[7] * s[2], r[8] * s[2], 0.0, t[0], t[1], t[2], 1.0]
}

fn base64(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return Err("damaged embedded data".into()),
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct Doc {
    json: Value,
    buffers: Vec<Vec<u8>>,
    base: PathBuf,
}

impl Doc {
    fn arr(&self, k: &str) -> &[Value] {
        self.json.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }

    fn view(&self, i: usize) -> Result<(&[u8], usize), String> {
        let v = self.arr("bufferViews").get(i).ok_or("missing buffer view")?;
        let buf = self.buffers.get(v["buffer"].as_u64().unwrap_or(0) as usize).ok_or("missing buffer")?;
        let off = v["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = v["byteLength"].as_u64().unwrap_or(0) as usize;
        let stride = v["byteStride"].as_u64().unwrap_or(0) as usize;
        let data = buf.get(off..off + len).ok_or("a buffer view runs past its buffer")?;
        Ok((data, stride))
    }

    /// An accessor's values as floats, `n` per element (normalised integers become 0..1).
    fn floats(&self, i: usize) -> Result<(Vec<f32>, usize), String> {
        let a = self.arr("accessors").get(i).ok_or("missing accessor")?;
        let count = a["count"].as_u64().unwrap_or(0) as usize;
        let n = match a["type"].as_str().unwrap_or("") {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            t => return Err(format!("accessor type {t} not supported")),
        };
        let ct = a["componentType"].as_u64().unwrap_or(5126);
        let size = match ct {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("unknown component type".into()),
        };
        let normalized = a["normalized"].as_bool().unwrap_or(false);
        let mut out = vec![0.0f32; count * n];
        if let Some(bv) = a.get("bufferView").and_then(Value::as_u64) {
            let (data, stride) = self.view(bv as usize)?;
            let off = a["byteOffset"].as_u64().unwrap_or(0) as usize;
            let stride = if stride == 0 { size * n } else { stride };
            for e in 0..count {
                for k in 0..n {
                    let at = off + e * stride + k * size;
                    let b = data.get(at..at + size).ok_or("an accessor runs past its data")?;
                    out[e * n + k] = match ct {
                        5126 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                        5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
                        5123 => {
                            let v = u16::from_le_bytes([b[0], b[1]]) as f32;
                            if normalized { v / 65535.0 } else { v }
                        }
                        5122 => {
                            let v = i16::from_le_bytes([b[0], b[1]]) as f32;
                            if normalized { (v / 32767.0).max(-1.0) } else { v }
                        }
                        5121 => {
                            let v = b[0] as f32;
                            if normalized { v / 255.0 } else { v }
                        }
                        _ => {
                            let v = b[0] as i8 as f32;
                            if normalized { (v / 127.0).max(-1.0) } else { v }
                        }
                    };
                }
            }
        }
        if a.get("sparse").is_some() {
            return Err("sparse accessors are not supported".into());
        }
        Ok((out, n))
    }

    /// An index accessor read exactly (floats lose precision above 16 million).
    fn indices(&self, i: usize) -> Result<Vec<u32>, String> {
        let a = self.arr("accessors").get(i).ok_or("missing accessor")?;
        let count = a["count"].as_u64().unwrap_or(0) as usize;
        let ct = a["componentType"].as_u64().unwrap_or(5125);
        let size = match ct {
            5121 => 1,
            5123 => 2,
            5125 => 4,
            _ => return Err("indices must be whole numbers".into()),
        };
        let bv = a.get("bufferView").and_then(Value::as_u64).ok_or("indices without data")?;
        let (data, stride) = self.view(bv as usize)?;
        let off = a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = if stride == 0 { size } else { stride };
        (0..count)
            .map(|e| {
                let at = off + e * stride;
                let b = data.get(at..at + size).ok_or("indices run past their data")?;
                Ok(match size {
                    1 => b[0] as u32,
                    2 => u16::from_le_bytes([b[0], b[1]]) as u32,
                    _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                })
            })
            .collect()
    }

    /// The picture a texture uses, as a file: external pictures are used where they are,
    /// embedded ones are written next to the other pictures being imported.
    fn picture(&self, texture: usize, model: &str, out_dir: &Path, cache: &mut HashMap<usize, Option<String>>) -> Option<String> {
        let t = self.arr("textures").get(texture)?;
        let src = t.get("source").and_then(Value::as_u64).or_else(|| {
            // pictures only in an extension (WebP, KTX2): use the plain one when there is one
            t.get("extensions").and_then(|e| e.as_object()).and_then(|o| o.values().find_map(|v| v.get("source").and_then(Value::as_u64)))
        })? as usize;
        if let Some(p) = cache.get(&src) {
            return p.clone();
        }
        let img = self.arr("images").get(src)?;
        let mime = img["mimeType"].as_str().unwrap_or("");
        let ext = match mime {
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            "image/ktx2" => "ktx2",
            _ => "png",
        };
        let result = (|| -> Option<String> {
            if let Some(uri) = img["uri"].as_str() {
                if let Some(data) = uri.strip_prefix("data:") {
                    let (head, b64) = data.split_once(',')?;
                    let bytes = base64(b64).ok()?;
                    let ext = if head.contains("jpeg") { "jpg" } else if head.contains("webp") { "webp" } else { "png" };
                    return write_picture(out_dir, model, src, ext, &bytes);
                }
                let p = self.base.join(percent_decode(uri));
                return p.exists().then(|| p.to_string_lossy().into_owned());
            }
            let bv = img["bufferView"].as_u64()? as usize;
            let (data, _) = self.view(bv).ok()?;
            write_picture(out_dir, model, src, ext, data)
        })();
        cache.insert(src, result.clone());
        result
    }
}

fn write_picture(dir: &Path, model: &str, i: usize, ext: &str, bytes: &[u8]) -> Option<String> {
    std::fs::create_dir_all(dir).ok()?;
    let p = dir.join(format!("{model}-{i}.{ext}"));
    std::fs::write(&p, bytes).ok()?;
    Some(p.to_string_lossy().into_owned())
}

fn read(path: &Path) -> Result<Doc, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let (json, bin): (Value, Option<Vec<u8>>) = if bytes.starts_with(b"glTF") {
        // .glb: a 12-byte header, then a JSON chunk and an optional binary chunk
        let u32_at = |i: usize| bytes.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let mut at = 12;
        let (mut json, mut bin) = (None, None);
        while let (Some(len), Some(kind)) = (u32_at(at), u32_at(at + 4)) {
            let chunk = bytes.get(at + 8..at + 8 + len).ok_or("the .glb file is cut short")?;
            match kind {
                0x4E4F534A => json = Some(serde_json::from_slice(chunk).map_err(|e| format!("damaged glTF: {e}"))?),
                0x004E4942 => bin = Some(chunk.to_vec()),
                _ => {}
            }
            at += 8 + len;
        }
        (json.ok_or("the .glb file has no description")?, bin)
    } else {
        (serde_json::from_slice(&bytes).map_err(|e| format!("not a glTF file: {e}"))?, None)
    };
    if !json["asset"]["version"].as_str().unwrap_or("2.0").starts_with('2') {
        return Err("only glTF 2.0 files can be read (this one is an older version)".into());
    }
    for ext in json["extensionsRequired"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        match ext.as_str().unwrap_or("") {
            "KHR_draco_mesh_compression" | "EXT_meshopt_compression" => return Err("the model's meshes are compressed (Draco / meshopt), which can't be read yet: export it again without mesh compression".into()),
            _ => {}
        }
    }
    let mut buffers = Vec::new();
    for (i, b) in json["buffers"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().enumerate() {
        let data = match b["uri"].as_str() {
            None if i == 0 => bin.clone().ok_or("the model's data is missing")?,
            None => Vec::new(),
            Some(uri) => match uri.strip_prefix("data:") {
                Some(d) => base64(d.split_once(',').map_or("", |x| x.1))?,
                None => {
                    let p = base.join(percent_decode(uri));
                    std::fs::read(&p).map_err(|e| format!("can't read the model's data file {}: {e}", p.display()))?
                }
            },
        };
        buffers.push(data);
    }
    Ok(Doc { json, buffers, base })
}

/// How shiny and how mirror-like a surface of this metal and roughness is (both 0..1), and its
/// highlight size, as our materials take them.
fn shine(metal: f64, rough: f64) -> (f64, f64, f64) {
    let smooth = 1.0 - rough;
    let specular = (0.1 + 0.6 * smooth * smooth).min(1.0);
    let reflection = (metal * smooth * smooth * 0.85).max(if metal < 0.5 { 0.06 * smooth * smooth } else { 0.0 });
    (specular, reflection, (5.0 + 250.0 * smooth.powi(3)).clamp(2.0, 300.0))
}

/// Pictures for shine and reflection made from a metal / roughness picture (roughness in
/// green, metal in blue, each times its factor), beside it in `out_dir`; with the average
/// metal and roughness.
fn metal_rough_maps(path: &str, metal_f: f64, rough_f: f64, out_dir: &Path) -> Option<(String, String, f64, f64)> {
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let mut spec = image::GrayImage::new(w, h);
    let mut refl = image::GrayImage::new(w, h);
    let (mut sum_m, mut sum_r) = (0.0, 0.0);
    for (x, y, p) in img.enumerate_pixels() {
        let rough = (rough_f * p[1] as f64 / 255.0).clamp(0.0, 1.0);
        let metal = (metal_f * p[2] as f64 / 255.0).clamp(0.0, 1.0);
        let (sp, rf, _) = shine(metal, rough);
        spec.put_pixel(x, y, image::Luma([(sp * 255.0).round() as u8]));
        refl.put_pixel(x, y, image::Luma([(rf * 255.0).round() as u8]));
        sum_m += metal;
        sum_r += rough;
    }
    let n = (w as f64 * h as f64).max(1.0);
    std::fs::create_dir_all(out_dir).ok()?;
    let stem = Path::new(path).file_stem()?.to_string_lossy().into_owned();
    // the factors are part of the name, as one picture can serve materials with different ones
    let tag = format!("{:02}{:02}", (metal_f * 99.0).round() as u32, (rough_f * 99.0).round() as u32);
    let sp = out_dir.join(format!("{stem}-shine-{tag}.png"));
    let rp = out_dir.join(format!("{stem}-reflect-{tag}.png"));
    spec.save(&sp).ok()?;
    refl.save(&rp).ok()?;
    Some((sp.to_string_lossy().into_owned(), rp.to_string_lossy().into_owned(), sum_m / n, sum_r / n))
}

/// Turn a glTF (metal / roughness) material into ours.
fn material(doc: &Doc, m: &Value, model: &str, out_dir: &Path, pictures: &mut Vec<String>, notes: &mut Vec<String>, cache: &mut HashMap<usize, Option<String>>) -> Material {
    let pbr = &m["pbrMetallicRoughness"];
    let f = |v: &Value, d: f64| v.as_f64().unwrap_or(d);
    let base: Vec<f64> = pbr["baseColorFactor"].as_array().map(|a| a.iter().map(|x| f(x, 1.0)).collect()).unwrap_or_else(|| vec![1.0; 4]);
    let metal = f(&pbr["metallicFactor"], 1.0).clamp(0.0, 1.0);
    let rough = f(&pbr["roughnessFactor"], 1.0).clamp(0.0, 1.0);
    let colour = v3(base[0], base[1], base[2]);
    let material_from = |metal: f64, rough: f64| {
        let (specular, reflection, specular_exponent) = shine(metal, rough);
        Material {
            diffuse_color: colour,
            ambient_color: colour,
            // metal colours its reflection rather than scattering light
            diffuse: 0.8 * (1.0 - 0.6 * metal),
            specular,
            specular_exponent,
            specular_color: Vec3::ONE.lerp(colour, metal),
            metallic: metal,
            reflection,
            fresnel: metal < 0.5 && rough < 0.4,
            ..Material::default()
        }
    };
    let mut out = material_from(metal, rough);
    // notes about pictures, kept apart while the closure below holds them
    let mut tex_notes: Vec<String> = Vec::new();
    let mut tex = |key: &Value| -> Option<String> {
        let i = key.get("index").and_then(Value::as_u64)? as usize;
        if key.get("texCoord").and_then(Value::as_u64).unwrap_or(0) != 0 {
            tex_notes.push("a picture uses a second set of texture coordinates; the first is used".into());
        }
        if key.get("extensions").and_then(|e| e.get("KHR_texture_transform")).is_some() {
            tex_notes.push("picture offsets and scales (KHR_texture_transform) are not applied".into());
        }
        let p = doc.picture(i, model, out_dir, cache);
        match &p {
            Some(p) => pictures.push(p.clone()),
            None => tex_notes.push("a picture the model uses could not be found".into()),
        }
        p
    };
    if let Some(p) = tex(&pbr["baseColorTexture"]) {
        out.maps.color = Some(MapSlot::new(&p));
        // the picture is multiplied by the base colour in glTF; ours shows the picture, so
        // a tint is only noted
        if (colour - Vec3::ONE).length() > 0.05 {
            notes.push("a colour picture is tinted by the material colour in the model; the picture is shown untinted".into());
        }
    }
    if let Some(p) = tex(&m["normalTexture"]) {
        let mut s = MapSlot::new(&p);
        s.strength = f(&m["normalTexture"]["scale"], 1.0);
        out.maps.normal = Some(s);
    }
    // metal / roughness pictures: shine and reflection follow them point by point; the rest
    // of the material (how much colour scatters, the highlight size) takes their average
    let mut made = Vec::new();
    if let Some(p) = tex(&pbr["metallicRoughnessTexture"]) {
        match metal_rough_maps(&p, metal, rough, out_dir) {
            Some((sp, rp, avg_metal, avg_rough)) => {
                let maps = std::mem::take(&mut out.maps);
                out = material_from(avg_metal, avg_rough);
                out.maps = maps;
                out.maps.specular = Some(MapSlot::new(&sp));
                out.maps.reflection = Some(MapSlot::new(&rp));
                made = vec![sp, rp];
            }
            None => notes.push("a metal / roughness picture could not be read; the material's overall metal and roughness are used".into()),
        }
    }
    let alpha = base.get(3).copied().unwrap_or(1.0);
    match m["alphaMode"].as_str().unwrap_or("OPAQUE") {
        "BLEND" if alpha < 0.999 => out.transparency = (1.0 - alpha).clamp(0.0, 1.0),
        _ => {}
    }
    let e: Vec<f64> = m["emissiveFactor"].as_array().map(|a| a.iter().map(|x| f(x, 0.0)).collect()).unwrap_or_else(|| vec![0.0; 3]);
    let strength = f(&m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"], 1.0);
    let glow = v3(e[0], e[1], e[2]) * strength;
    if let Some(p) = tex(&m["emissiveTexture"]) {
        let mut s = MapSlot::new(&p);
        s.strength = glow.max_comp().clamp(0.0, 4.0);
        out.maps.glow = Some(s);
    } else if glow.max_comp() > 1e-4 {
        out.glow = glow.max_comp().min(4.0);
        out.glow_color = glow / glow.max_comp();
    }
    let ext = &m["extensions"];
    if let Some(t) = ext["KHR_materials_transmission"]["transmissionFactor"].as_f64() {
        if t > 0.0 {
            out.transparency = out.transparency.max(t.clamp(0.0, 1.0));
            out.transparent_color = colour;
            out.refraction = f(&ext["KHR_materials_ior"]["ior"], 1.5).clamp(1.0, 3.0);
            out.fresnel = true;
            out.reflection = out.reflection.max(0.08);
        }
    }
    notes.extend(tex_notes);
    pictures.extend(made);
    out
}

/// Read a glTF model into one object, sized so its largest side is `size` units and
/// resting on y = 0. Embedded pictures are written into `picture_dir`.
pub fn import(path: &Path, size: f64, picture_dir: &Path) -> Result<Imported, String> {
    let doc = read(path)?;
    let mut notes = Vec::new();
    let mut pictures = Vec::new();
    let model = path.file_stem().map(|s| s.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect::<String>()).unwrap_or_else(|| "model".into());
    // the nodes to draw: the default scene's, or every root node
    let nodes = doc.arr("nodes");
    let roots: Vec<usize> = {
        let scene = doc.json["scene"].as_u64().unwrap_or(0) as usize;
        match doc.arr("scenes").get(scene).and_then(|s| s["nodes"].as_array()) {
            Some(r) => r.iter().filter_map(Value::as_u64).map(|x| x as usize).collect(),
            None => {
                let mut child = vec![false; nodes.len()];
                for n in nodes {
                    for c in n["children"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                        if let Some(c) = c.as_u64() {
                            if let Some(x) = child.get_mut(c as usize) {
                                *x = true;
                            }
                        }
                    }
                }
                (0..nodes.len()).filter(|&i| !child[i]).collect()
            }
        }
    };
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 3]> = Vec::new();
    let mut tris: Vec<Tri> = Vec::new();
    let mut any_color = false;
    // glTF material index (None = the default material) -> our part
    let mut part_of: HashMap<Option<usize>, u32> = HashMap::new();
    let mut part_mat: Vec<Option<usize>> = Vec::new();
    let mut stack: Vec<(usize, M4, usize)> = roots.into_iter().map(|r| (r, IDENTITY, 0)).collect();
    let mut skipped_modes = 0;
    while let Some((ni, parent, depth)) = stack.pop() {
        let Some(node) = nodes.get(ni) else { continue };
        if depth > 64 {
            continue;
        }
        let world = mul(&parent, &node_matrix(node));
        for c in node["children"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(c) = c.as_u64() {
                stack.push((c as usize, world, depth + 1));
            }
        }
        let Some(mi) = node["mesh"].as_u64() else { continue };
        let Some(mesh) = doc.arr("meshes").get(mi as usize) else { continue };
        if node.get("skin").is_some() || mesh.get("weights").is_some() {
            notes.push("the model is posed in its rest position (skins and morph targets are not used)".into());
        }
        let nm = normal_matrix(&world);
        for prim in mesh["primitives"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let mode = prim["mode"].as_u64().unwrap_or(4);
            if !(4..=6).contains(&mode) {
                skipped_modes += 1;
                continue;
            }
            let attrs = &prim["attributes"];
            let Some(pa) = attrs["POSITION"].as_u64() else { continue };
            let (pos, _) = doc.floats(pa as usize)?;
            let count = pos.len() / 3;
            let base = positions.len() as u32;
            for k in 0..count {
                let p = point(&world, [pos[k * 3] as f64, pos[k * 3 + 1] as f64, pos[k * 3 + 2] as f64]);
                // glTF is right-handed with +z toward the viewer, like OBJ: z changes sign
                positions.push([p[0] as f32, p[1] as f32, -p[2] as f32]);
            }
            let has_n = match attrs["NORMAL"].as_u64() {
                Some(na) => {
                    let (n, _) = doc.floats(na as usize)?;
                    for k in 0..count {
                        let v = [n.get(k * 3).copied().unwrap_or(0.0) as f64, n.get(k * 3 + 1).copied().unwrap_or(1.0) as f64, n.get(k * 3 + 2).copied().unwrap_or(0.0) as f64];
                        let w: [f64; 3] = std::array::from_fn(|r| nm[r][0] * v[0] + nm[r][1] * v[1] + nm[r][2] * v[2]);
                        let l = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt().max(1e-12);
                        normals.push([(w[0] / l) as f32, (w[1] / l) as f32, (-w[2] / l) as f32]);
                    }
                    true
                }
                None => false,
            };
            let nbase = normals.len() as u32 - if has_n { count as u32 } else { 0 };
            let has_t = match attrs["TEXCOORD_0"].as_u64() {
                Some(ta) => {
                    let (t, _) = doc.floats(ta as usize)?;
                    for k in 0..count {
                        // glTF pictures start at the top; ours (like OBJ) at the bottom
                        uvs.push([t.get(k * 2).copied().unwrap_or(0.0), 1.0 - t.get(k * 2 + 1).copied().unwrap_or(0.0)]);
                    }
                    true
                }
                None => false,
            };
            let tbase = uvs.len() as u32 - if has_t { count as u32 } else { 0 };
            match attrs["COLOR_0"].as_u64() {
                Some(ca) => {
                    let (c, n) = doc.floats(ca as usize)?;
                    for k in 0..count {
                        colors.push([c[k * n], c[k * n + 1], c[k * n + 2]]);
                    }
                    any_color = true;
                }
                None => colors.extend(std::iter::repeat_n([1.0f32; 3], count)),
            }
            let idx: Vec<u32> = match prim["indices"].as_u64() {
                Some(ia) => doc.indices(ia as usize)?,
                None => (0..count as u32).collect(),
            };
            let tri_list: Vec<[u32; 3]> = match mode {
                4 => idx.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
                5 => (2..idx.len()).map(|i| if i % 2 == 0 { [idx[i - 2], idx[i - 1], idx[i]] } else { [idx[i - 1], idx[i - 2], idx[i]] }).collect(),
                _ => (2..idx.len()).map(|i| [idx[0], idx[i - 1], idx[i]]).collect(),
            };
            let mat = prim["material"].as_u64().map(|x| x as usize);
            let part = *part_of.entry(mat).or_insert_with(|| {
                part_mat.push(mat);
                part_mat.len() as u32 - 1
            });
            for [a, b, c] in tri_list {
                if a as usize >= count || b as usize >= count || c as usize >= count {
                    continue;
                }
                // a mirroring node transform turns faces inside out; flipping z does too
                let flip = {
                    let det = world[0] * (world[5] * world[10] - world[9] * world[6]) - world[4] * (world[1] * world[10] - world[9] * world[2]) + world[8] * (world[1] * world[6] - world[5] * world[2]);
                    det >= 0.0
                };
                let order = if flip { [a, c, b] } else { [a, b, c] };
                tris.push(Tri {
                    v: order.map(|i| base + i),
                    n: if has_n { order.map(|i| nbase + i) } else { [NONE; 3] },
                    t: if has_t { order.map(|i| tbase + i) } else { [NONE; 3] },
                    part,
                });
            }
        }
    }
    if tris.is_empty() {
        return Err("the model has no triangles to show".into());
    }
    if skipped_modes > 0 {
        notes.push(format!("{skipped_modes} part(s) made of points or lines were left out"));
    }
    let mats = doc.arr("materials");
    let mut cache = HashMap::new();
    let mut names = Vec::new();
    let mut parts: Vec<Material> = Vec::new();
    for (k, m) in part_mat.iter().enumerate() {
        match m.and_then(|i| mats.get(i)) {
            Some(v) => {
                names.push(v["name"].as_str().map(str::to_string).unwrap_or_else(|| format!("material {}", k + 1)));
                parts.push(material(&doc, v, &model, picture_dir, &mut pictures, &mut notes, &mut cache));
            }
            None => {
                names.push("default".into());
                parts.push(Material::default());
            }
        }
    }
    if any_color {
        for m in &mut parts {
            if m.maps.color.is_none() && (m.diffuse_color - Vec3::ONE).length() < 1e-6 {
                m.diffuse_color = Vec3::ONE;
            }
        }
    } else {
        colors.clear();
    }
    let mut mesh = Mesh::new(positions, normals, uvs, colors, tris, names);
    let extent = mesh.normalise();
    let scale = extent * (size / extent.max_comp().max(1e-12));
    let name = doc.arr("scenes").first().and_then(|s| s["name"].as_str()).filter(|n| !n.is_empty() && *n != "Scene").map(str::to_string).unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_else(|| "Model".into()));
    let material = parts.first().cloned().unwrap_or_default();
    let mut object = Object::new(&name, Shape::Mesh(Arc::new(mesh))).at(v3(0.0, scale.y * 0.5, 0.0)).scaled(scale).with_material(material);
    if parts.len() > 1 {
        object.parts = parts;
    }
    notes.sort();
    notes.dedup();
    pictures.sort();
    pictures.dedup();
    Ok(Imported { object, notes, pictures, about: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit quad facing +z in glTF (toward the viewer), as a .glb with one material, two
    /// nodes (one moved and turned), and an embedded 1x1 picture.
    fn glb() -> Vec<u8> {
        let mut bin: Vec<u8> = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]] {
            for v in p {
                bin.extend(v.to_le_bytes());
            }
        }
        for t in [[0.0f32, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]] {
            for v in t {
                bin.extend(v.to_le_bytes());
            }
        }
        for i in [0u16, 1, 2, 0, 2, 3] {
            bin.extend(i.to_le_bytes());
        }
        let png = {
            let mut out = Vec::new();
            image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255])).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
            out
        };
        let png_at = bin.len();
        bin.extend(&png);
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let json = serde_json::json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0, 1]}],
            "nodes": [{"mesh": 0}, {"mesh": 0, "translation": [3.0, 0.0, 0.0], "rotation": [0.0, 0.7071068, 0.0, 0.7071068]}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2, "material": 0}]}],
            "materials": [{"name": "Red paint", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0.0, "roughnessFactor": 0.3}}],
            "textures": [{"source": 0}],
            "images": [{"bufferView": 3, "mimeType": "image/png"}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2"},
                {"bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR"}
            ],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 48},
                {"buffer": 0, "byteOffset": 48, "byteLength": 32},
                {"buffer": 0, "byteOffset": 80, "byteLength": 12},
                {"buffer": 0, "byteOffset": png_at, "byteLength": png.len()}
            ],
            "buffers": [{"byteLength": bin.len()}]
        });
        let mut j = serde_json::to_vec(&json).unwrap();
        while j.len() % 4 != 0 {
            j.push(b' ');
        }
        let mut out = Vec::new();
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend(((12 + 8 + j.len() + 8 + bin.len()) as u32).to_le_bytes());
        out.extend((j.len() as u32).to_le_bytes());
        out.extend(0x4E4F534Au32.to_le_bytes());
        out.extend(&j);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004E4942u32.to_le_bytes());
        out.extend(&bin);
        out
    }

    #[test]
    fn a_glb_comes_in_with_nodes_materials_and_its_picture() {
        let dir = std::env::temp_dir().join(format!("vf-gltf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("quad.glb");
        std::fs::write(&file, glb()).unwrap();
        let imp = import(&file, 10.0, &dir).unwrap();
        let Shape::Mesh(m) = &imp.object.shape else { panic!() };
        assert_eq!(m.tris.len(), 4, "two nodes, two triangles each");
        assert_eq!(m.part_names, vec!["Red paint".to_string()]);
        let mat = &imp.object.material;
        let pic = mat.maps.color.as_ref().expect("the embedded picture is used");
        assert!(Path::new(&pic.path).exists());
        assert_eq!(imp.pictures.len(), 1);
        // texture v is turned over: the corner at glTF v = 1 has our v = 0
        assert!(m.uvs.contains(&[0.0, 0.0]) && m.uvs.contains(&[1.0, 1.0]));
        assert!((imp.object.transform.scale.max_comp() - 10.0).abs() < 1e-6);
        // faces keep their outside outside. The plain quad faces the viewer (+z in glTF, -z
        // here); the second node's quad is turned 90 degrees about y, so it faces +x in both,
        // and stands at the far right (x = 3 in glTF, the largest x).
        let p = |i: u32| {
            let q = m.positions[i as usize];
            v3(q[0] as f64, q[1] as f64, q[2] as f64)
        };
        let max_x = m.positions.iter().map(|q| q[0]).fold(f32::NEG_INFINITY, f32::max);
        for t in &m.tris {
            let n = (p(t.v[1]) - p(t.v[0])).cross(p(t.v[2]) - p(t.v[0])).normalized();
            let turned = t.v.iter().all(|&i| (m.positions[i as usize][0] - max_x).abs() < 1e-5);
            if turned {
                assert!(n.x > 0.99, "turned quad faces {n:?}");
            } else {
                assert!(n.z < -0.99, "plain quad faces {n:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn transforms_compose_and_normals_stay_unit() {
        let n = serde_json::json!({"translation": [1.0, 2.0, 3.0], "rotation": [0.0, 0.0, 0.7071068, 0.7071068], "scale": [2.0, 2.0, 2.0]});
        let m = node_matrix(&n);
        // turning 90 degrees about z sends x to y; then scale 2 and move
        let p = point(&m, [1.0, 0.0, 0.0]);
        assert!((p[0] - 1.0).abs() < 1e-6 && (p[1] - 4.0).abs() < 1e-6 && (p[2] - 3.0).abs() < 1e-6, "{p:?}");
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(percent_decode("my%20model.bin"), "my model.bin");
    }
}

#[cfg(test)]
mod look {
    /// Development aid: `VF_GLTF=model.glb VF_POST_OUT=dir cargo test gltf::look -- --ignored`
    /// renders a glTF model in the lake scene.
    #[test]
    #[ignore]
    fn look_gltf() {
        use crate::engine::math::v3;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let p = std::path::PathBuf::from(std::env::var("VF_GLTF").unwrap());
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let imp = super::import(&p, 10.0, &std::env::temp_dir().join("vista-forge-gltf")).unwrap();
        let mut s = crate::engine::presets::lake_scene();
        let cam = s.camera.position;
        let f = s.camera.forward();
        let fwd = v3(f.x, 0.0, f.z).normalized();
        let mut o = imp.object;
        let at = cam + fwd * 22.0;
        o.transform.position.x = at.x;
        o.transform.position.z = at.z;
        o.transform.position.y += 1.0;
        let target = o.transform.position;
        s.objects.push(o);
        s.camera.look_at(target);
        let (w, h) = (480, 300);
        let fb = Framebuffer::new(w, h);
        render(&s, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        image::save_buffer(dir.join(format!("lake_{name}.png")), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
