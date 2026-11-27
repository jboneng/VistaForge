//! Wavefront OBJ models with their MTL materials: positions, normals, texture coordinates,
//! vertex colours ("v x y z r g b"), polygons of any size, several materials per model,
//! and the MTL colours, shine, transparency, glow and picture maps (map_Kd, map_Ks,
//! map_bump / bump, norm, map_d, map_Ke, refl).

use super::image_map::MapSlot;
use super::math::{v3, Vec3};
use super::mesh::{Mesh, Tri, NONE};
use super::scene::{Material, Object, Shape};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Imported {
    pub object: Object,
    /// Things that could not be carried over exactly.
    pub notes: Vec<String>,
    /// Picture files the model refers to (absolute paths).
    pub pictures: Vec<String>,
}

fn floats(it: &mut std::str::SplitWhitespace) -> Vec<f32> {
    it.filter_map(|s| s.parse::<f32>().ok()).collect()
}

/// Resolve an OBJ index (1-based, negative = from the end) to 0-based.
fn index(s: &str, count: usize) -> Option<u32> {
    let i: i64 = s.parse().ok()?;
    let k = if i < 0 { count as i64 + i } else { i - 1 };
    (k >= 0 && (k as usize) < count).then_some(k as u32)
}

/// Read an OBJ file (and the MTL files it names) into one object, sized so its largest
/// side is `size` units and resting on y = 0.
pub fn import(path: &Path, size: f64) -> Result<Imported, String> {
    let text = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&text);
    let base = path.parent().unwrap_or(Path::new("."));
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut tris: Vec<Tri> = Vec::new();
    let mut part_names: Vec<String> = Vec::new();
    let mut part_ix: HashMap<String, u32> = HashMap::new();
    let mut current: u32 = 0;
    let mut libraries: Vec<PathBuf> = Vec::new();
    let mut notes = Vec::new();
    let mut skipped_lines = 0usize;
    let mut any_color = false;

    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let Some(key) = it.next() else { continue };
        match key {
            "v" => {
                let f = floats(&mut it);
                if f.len() >= 3 {
                    positions.push([f[0], f[1], f[2]]);
                    if f.len() >= 6 {
                        colors.push([f[3], f[4], f[5]]);
                        any_color = true;
                    } else {
                        colors.push([1.0, 1.0, 1.0]);
                    }
                }
            }
            "vn" => {
                let f = floats(&mut it);
                if f.len() >= 3 {
                    normals.push([f[0], f[1], f[2]]);
                }
            }
            "vt" => {
                let f = floats(&mut it);
                if !f.is_empty() {
                    uvs.push([f[0], *f.get(1).unwrap_or(&0.0)]);
                }
            }
            "f" => {
                let corners: Vec<(u32, u32, u32)> = it
                    .filter_map(|c| {
                        let mut p = c.split('/');
                        let v = index(p.next()?, positions.len())?;
                        let t = p.next().filter(|s| !s.is_empty()).and_then(|s| index(s, uvs.len())).unwrap_or(NONE);
                        let n = p.next().filter(|s| !s.is_empty()).and_then(|s| index(s, normals.len())).unwrap_or(NONE);
                        Some((v, t, n))
                    })
                    .collect();
                if corners.len() < 3 {
                    skipped_lines += 1;
                    continue;
                }
                if part_names.is_empty() {
                    part_names.push("default".into());
                    part_ix.insert("default".into(), 0);
                }
                // fan triangulation
                for k in 1..corners.len() - 1 {
                    let c = [corners[0], corners[k], corners[k + 1]];
                    tris.push(Tri {
                        v: [c[0].0, c[1].0, c[2].0],
                        t: [c[0].1, c[1].1, c[2].1],
                        n: [c[0].2, c[1].2, c[2].2],
                        part: current,
                    });
                }
            }
            "usemtl" => {
                let name = line[6..].trim().to_string();
                current = *part_ix.entry(name.clone()).or_insert_with(|| {
                    part_names.push(name);
                    (part_names.len() - 1) as u32
                });
            }
            "mtllib" => {
                for f in line[6..].trim().split_whitespace() {
                    libraries.push(base.join(f.replace('\\', "/")));
                }
                // a single library name may contain spaces
                let whole = base.join(line[6..].trim().replace('\\', "/"));
                if !libraries.contains(&whole) {
                    libraries.push(whole);
                }
            }
            "o" | "g" | "s" | "vp" | "l" | "p" | "cstype" | "deg" | "curv" | "surf" | "parm" | "end" | "usemap" | "maplib" | "shadow_obj" | "trace_obj" | "lod" | "bevel" | "c_interp" | "d_interp" => {}
            _ => skipped_lines += 1,
        }
    }
    if tris.is_empty() {
        return Err(format!("{} has no faces", path.display()));
    }
    if skipped_lines > 0 {
        notes.push(format!("{skipped_lines} lines were not understood and skipped"));
    }
    if !any_color {
        colors.clear();
    }

    // materials
    let mut mtl: HashMap<String, Material> = HashMap::new();
    let mut pictures = Vec::new();
    let mut found_library = false;
    for lib in &libraries {
        if let Ok(t) = std::fs::read(lib) {
            found_library = true;
            read_mtl(&String::from_utf8_lossy(&t), lib.parent().unwrap_or(base), &mut mtl, &mut pictures, &mut notes);
        }
    }
    if !libraries.is_empty() && !found_library {
        notes.push("the material file (.mtl) next to the model was not found; parts use plain grey".into());
    }
    for p in &pictures {
        if let Some(e) = super::image_map::check(p) {
            notes.push(e);
        }
    }

    let mut mesh = Mesh::new(positions, normals, uvs, colors, tris, part_names.clone());
    let extent = mesh.normalise();
    let scale = extent * (size / extent.max_comp().max(1e-12));
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Model".into());
    let mut parts: Vec<Material> = part_names
        .iter()
        .map(|n| {
            mtl.get(n).cloned().unwrap_or_else(|| {
                if n != "default" && !mtl.is_empty() {
                    notes.push(format!("material \"{n}\" is not in the material file"));
                }
                Material { diffuse_color: v3(0.8, 0.8, 0.8), ambient_color: v3(0.8, 0.8, 0.8), ..Material::default() }
            })
        })
        .collect();
    if any_color {
        // vertex colours multiply the material colour: keep it white unless a picture paints it
        for m in &mut parts {
            if m.maps.color.is_none() && (m.diffuse_color - v3(0.8, 0.8, 0.8)).length() < 1e-6 {
                m.diffuse_color = Vec3::ONE;
                m.ambient_color = Vec3::ONE;
            }
        }
    }
    let material = parts.first().cloned().unwrap_or_default();
    let mut object = Object::new(&name, Shape::Mesh(Arc::new(mesh))).at(v3(0.0, scale.y * 0.5, 0.0)).scaled(scale).with_material(material);
    if parts.len() > 1 {
        object.parts = parts;
    }
    Ok(Imported { object, notes, pictures })
}

/// Split a map statement into its options and the picture's file name (which may contain spaces).
fn map_args(rest: &str) -> (HashMap<String, Vec<String>>, String) {
    let counts: &[(&str, usize)] = &[
        ("-bm", 1),
        ("-boost", 1),
        ("-mm", 2),
        ("-o", 3),
        ("-s", 3),
        ("-t", 3),
        ("-texres", 1),
        ("-clamp", 1),
        ("-blendu", 1),
        ("-blendv", 1),
        ("-imfchan", 1),
        ("-cc", 1),
        ("-type", 1),
    ];
    let toks: Vec<&str> = rest.split_whitespace().collect();
    let mut opts = HashMap::new();
    let mut i = 0;
    while i < toks.len() {
        if let Some((name, n)) = counts.iter().find(|(o, _)| *o == toks[i]) {
            // -o, -s and -t take 1 to 3 numbers
            let mut vals = Vec::new();
            let mut j = i + 1;
            while j < toks.len() && vals.len() < *n && (toks[j].parse::<f64>().is_ok() || *n == 1) {
                vals.push(toks[j].to_string());
                j += 1;
            }
            opts.insert(name.to_string(), vals);
            i = j;
        } else {
            break;
        }
    }
    (opts, toks[i.min(toks.len())..].join(" "))
}

fn rgb(it: &[&str]) -> Option<Vec3> {
    let f: Vec<f64> = it.iter().filter_map(|s| s.parse().ok()).collect();
    match f.len() {
        0 => None,
        1 | 2 => Some(Vec3::splat(f[0])),
        _ => Some(v3(f[0], f[1], f[2])),
    }
}

fn read_mtl(text: &str, base: &Path, out: &mut HashMap<String, Material>, pictures: &mut Vec<String>, notes: &mut Vec<String>) {
    let mut name: Option<String> = None;
    let mut m = Material::default();
    let mut ks = 0.0;
    let mut illum = 2;
    let finish = |name: &Option<String>, m: &mut Material, ks: f64, illum: i32, out: &mut HashMap<String, Material>| {
        if let Some(n) = name {
            let mut mm = m.clone();
            if illum >= 3 && ks > 0.0 {
                mm.reflection = (ks * 0.6).min(1.0);
            }
            if mm.transparency > 0.0 && mm.refraction <= 1.0 {
                mm.refraction = 1.0;
            }
            // with a glow picture, Ke only sets how bright the picture shines
            if let Some(g) = mm.maps.glow.as_mut() {
                if mm.glow > 0.0 {
                    g.strength = mm.glow;
                }
                mm.glow = 0.0;
            }
            out.insert(n.clone(), mm);
        }
    };
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let args: Vec<&str> = rest.split_whitespace().collect();
        let mut picture = |slot: &mut Option<MapSlot>, strength_opt: &str| {
            let (opts, file) = map_args(rest);
            if file.is_empty() {
                return;
            }
            let p = base.join(file.replace('\\', "/"));
            let p = std::fs::canonicalize(&p).unwrap_or(p);
            let mut s = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
            if !p.exists() {
                // try the file name next to the material file
                if let Some(f) = Path::new(&file.replace('\\', "/")).file_name() {
                    let q = base.join(f);
                    if q.exists() {
                        s = q.to_string_lossy().into_owned();
                    }
                }
            }
            let mut slot_v = MapSlot::new(&s);
            if let Some(v) = opts.get(strength_opt).and_then(|v| v.first()).and_then(|v| v.parse::<f64>().ok()) {
                slot_v.strength = v;
            }
            pictures.push(s);
            *slot = Some(slot_v);
        };
        match key {
            "newmtl" => {
                finish(&name, &mut m, ks, illum, out);
                name = Some(rest.to_string());
                m = Material { specular: 0.0, ..Material::default() };
                ks = 0.0;
                illum = 2;
            }
            "Kd" => {
                if let Some(c) = rgb(&args) {
                    m.diffuse_color = c;
                    m.ambient_color = c;
                }
            }
            "Ks" => {
                if let Some(c) = rgb(&args) {
                    ks = c.max_comp();
                    m.specular = ks.min(1.0);
                    m.specular_color = if ks > 0.0 { c / ks } else { Vec3::ONE };
                }
            }
            "Ns" => {
                if let Some(v) = args.first().and_then(|s| s.parse::<f64>().ok()) {
                    m.specular_exponent = v.clamp(1.0, 300.0);
                }
            }
            "d" => {
                if let Some(v) = args.last().and_then(|s| s.parse::<f64>().ok()) {
                    m.transparency = (1.0 - v).clamp(0.0, 1.0);
                }
            }
            "Tr" => {
                if let Some(v) = args.first().and_then(|s| s.parse::<f64>().ok()) {
                    m.transparency = v.clamp(0.0, 1.0);
                }
            }
            "Tf" => {
                if let Some(c) = rgb(&args) {
                    m.transparent_color = c;
                }
            }
            "Ni" => {
                if let Some(v) = args.first().and_then(|s| s.parse::<f64>().ok()) {
                    m.refraction = v.clamp(1.0, 3.0);
                }
            }
            "Ke" => {
                if let Some(c) = rgb(&args) {
                    if c.max_comp() > 0.0 {
                        m.glow = c.max_comp().min(4.0);
                        m.glow_color = c / c.max_comp();
                    }
                }
            }
            "Pm" => {
                if let Some(v) = args.first().and_then(|s| s.parse::<f64>().ok()) {
                    m.metallic = v.clamp(0.0, 1.0);
                    if v > 0.5 {
                        m.reflection = m.reflection.max(0.5 * v);
                    }
                }
            }
            "illum" => {
                illum = args.first().and_then(|s| s.parse().ok()).unwrap_or(2);
            }
            "map_Kd" => picture(&mut m.maps.color, ""),
            "map_Ks" | "map_Ns" => picture(&mut m.maps.specular, ""),
            "map_bump" | "map_Bump" | "bump" => {
                picture(&mut m.maps.bump, "-bm");
                if m.bump == 0.0 {
                    m.bump = 0.3;
                }
            }
            "norm" | "map_Kn" | "map_normal" => picture(&mut m.maps.normal, "-bm"),
            "map_d" | "map_Tr" => {
                picture(&mut m.maps.transparency, "");
                // MTL map_d is opacity: white = solid
                if key == "map_d" {
                    if let Some(s) = &mut m.maps.transparency {
                        s.invert = true;
                    }
                }
            }
            "map_Ke" => {
                picture(&mut m.maps.glow, "");
            }
            "refl" | "map_refl" => picture(&mut m.maps.environment, ""),
            "map_Ka" | "map_Pr" | "map_Pm" | "map_Ps" | "Pr" | "Ps" | "Pc" | "Pcr" | "aniso" | "anisor" | "Ka" | "Ke2" | "sharpness" | "map_aat" | "decal" | "disp" => {}
            other => notes.push(format!("material statement \"{other}\" ignored")),
        }
    }
    finish(&name, &mut m, ks, illum, out);
    notes.sort();
    notes.dedup();
}
