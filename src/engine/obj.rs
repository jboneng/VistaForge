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
    /// A line about the model for the "Imported" message (an STL model's size in the file).
    pub about: Option<String>,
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

/// The model formats that can be imported (file extensions, lower case).
pub const MODEL_EXTENSIONS: [&str; 4] = ["obj", "gltf", "glb", "stl"];

/// Import a model of any supported kind, by its file extension: OBJ, STL, or glTF (.gltf /
/// .glb), whose embedded pictures are written into the temporary folder (the studio then
/// keeps copies in its Pictures folder, like any model's pictures).
pub fn import_any(path: &Path, size: f64, keep_backdrops: bool) -> Result<Imported, String> {
    match path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("gltf") | Some("glb") => super::gltf::import(path, size, &std::env::temp_dir().join("vista-forge-gltf")),
        Some("stl") => super::stl::import(path, size),
        _ => import(path, size, keep_backdrops),
    }
}

/// Read an OBJ file (and the MTL files it names) into one object, sized so its largest
/// side is `size` units and resting on y = 0. Unless `keep_backdrops` is set, a studio
/// backdrop exported along with the model (a floor, sweep or drum far bigger than everything
/// else and surrounding it) is left out.
pub fn import(path: &Path, size: f64, keep_backdrops: bool) -> Result<Imported, String> {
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
    // OBJ objects / groups, for finding backdrops
    let mut obj_names: Vec<String> = vec!["model".into()];
    let mut tri_obj: Vec<u32> = Vec::new();
    let mut cur_obj: u32 = 0;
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
                    // OBJ is right-handed (+z toward the viewer); the scene is left-handed
                    // (+z away from the camera), so z changes sign or the model is mirrored
                    positions.push([f[0], f[1], -f[2]]);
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
                    normals.push([f[0], f[1], -f[2]]);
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
                    // corners in reverse order: with z flipped, this keeps the faces' outsides outside
                    let c = [corners[0], corners[k + 1], corners[k]];
                    tris.push(Tri {
                        v: [c[0].0, c[1].0, c[2].0],
                        t: [c[0].1, c[1].1, c[2].1],
                        n: [c[0].2, c[1].2, c[2].2],
                        part: current,
                    });
                    tri_obj.push(cur_obj);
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
            "o" | "g" => {
                let name = line[1..].trim().to_string();
                obj_names.push(if name.is_empty() { format!("object {}", obj_names.len()) } else { name });
                cur_obj = (obj_names.len() - 1) as u32;
            }
            "s" | "vp" | "l" | "p" | "cstype" | "deg" | "curv" | "surf" | "parm" | "end" | "usemap" | "maplib" | "shadow_obj" | "trace_obj" | "lod" | "bevel" | "c_interp" | "d_interp" => {}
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
    if !keep_backdrops {
        let dropped = find_backdrops(&positions, &tris, &tri_obj, &obj_names);
        if !dropped.is_empty() {
            for &(o, ref what) in &dropped {
                notes.push(format!("left out \"{}\": {what}. Use File > Import 3D Model, Keep Everything... to bring it in too", obj_names[o]));
            }
            let gone: Vec<usize> = dropped.iter().map(|d| d.0).collect();
            let (kept, kept_obj): (Vec<Tri>, Vec<u32>) = tris.iter().zip(&tri_obj).filter(|(_, o)| !gone.contains(&(**o as usize))).map(|(t, o)| (*t, *o)).unzip();
            tris = kept;
            tri_obj = kept_obj;
        }
    }
    // keep only the positions the triangles use (the model's size is measured from them)
    let mut remap = vec![NONE; positions.len()];
    let mut used_pos = Vec::new();
    let mut used_col = Vec::new();
    for t in &mut tris {
        for v in &mut t.v {
            let i = *v as usize;
            if remap[i] == NONE {
                remap[i] = used_pos.len() as u32;
                used_pos.push(positions[i]);
                if !colors.is_empty() {
                    used_col.push(colors[i]);
                }
            }
            *v = remap[i];
        }
    }
    positions = used_pos;
    colors = used_col;

    // materials
    let mut mtl: HashMap<String, Material> = HashMap::new();
    let mut pictures = Vec::new();
    let mut found_library = false;
    // also look for a material file named like the model, or the only one in its folder
    let mut candidates = libraries.clone();
    candidates.push(path.with_extension("mtl"));
    if let Ok(rd) = std::fs::read_dir(base) {
        let mtls: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mtl"))).collect();
        if mtls.len() == 1 {
            candidates.push(mtls[0].clone());
        }
    }
    for lib in candidates.iter().filter(|p| p.is_file()) {
        if found_library {
            break;
        }
        if let Ok(t) = std::fs::read(lib) {
            found_library = true;
            read_mtl(&String::from_utf8_lossy(&t), lib.parent().unwrap_or(base), &mut mtl, &mut pictures, &mut notes);
        }
    }
    if !found_library && part_names.iter().any(|n| n != "default") {
        let want = libraries.last().and_then(|l| l.file_name()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "the .mtl file".into());
        notes.push(format!("the material file ({want}) is not next to the model, so each part got a material guessed from its name; change them in the Materials Composer"));
    }
    for p in &pictures {
        if let Some(e) = super::image_map::check(p) {
            notes.push(e);
        }
    }

    // unnamed materials ("Material.002") that share an object with a wheel material are tyres
    let generic = |n: &str| {
        let l = n.to_lowercase();
        l.starts_with("material") || l.starts_with("mat.") || l.starts_with("mat_") || l == "default" || l.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '_')
    };
    let mut objects_of: Vec<Vec<u32>> = vec![Vec::new(); part_names.len()];
    for (t, &o) in tris.iter().zip(&tri_obj) {
        let v = &mut objects_of[t.part as usize];
        if !v.contains(&o) {
            v.push(o);
        }
    }
    // wheels: in an object that uses a wheel / rim / tyre material, the part farthest from the
    // hub is the tyre (rubber) and the others are the rim (metal)
    let mut hint: Vec<String> = part_names.clone();
    let mut decided = vec![false; part_names.len()];
    let wheelish = |n: &str| ["wheel", "rim", "tire", "tyre"].iter().any(|w| n.to_lowercase().contains(w));
    for o in 0..obj_names.len() as u32 {
        let parts_here: Vec<usize> = (0..part_names.len()).filter(|&k| objects_of[k].contains(&o)).collect();
        if parts_here.len() < 2 || !parts_here.iter().any(|&k| wheelish(&part_names[k])) || !parts_here.iter().all(|&k| wheelish(&part_names[k]) || generic(&part_names[k])) {
            continue;
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for (t, _) in tris.iter().zip(&tri_obj).filter(|(_, &q)| q == o) {
            for &v in &t.v {
                let p = positions[v as usize];
                for x in 0..3 {
                    lo[x] = lo[x].min(p[x]);
                    hi[x] = hi[x].max(p[x]);
                }
            }
        }
        let axle = (0..3).min_by(|&x, &y| (hi[x] - lo[x]).total_cmp(&(hi[y] - lo[y]))).unwrap_or(0);
        let centre: [f32; 3] = std::array::from_fn(|x| (lo[x] + hi[x]) * 0.5);
        let radius = |k: usize| {
            let (mut sum, mut n) = (0.0f64, 0usize);
            for (t, _) in tris.iter().zip(&tri_obj).filter(|(t, &q)| q == o && t.part as usize == k) {
                for &v in &t.v {
                    let p = positions[v as usize];
                    let d2: f32 = (0..3).filter(|&x| x != axle).map(|x| (p[x] - centre[x]).powi(2)).sum();
                    sum += d2.sqrt() as f64;
                    n += 1;
                }
            }
            if n == 0 { 0.0 } else { sum / n as f64 }
        };
        let outer = parts_here.iter().copied().max_by(|&x, &y| radius(x).total_cmp(&radius(y))).unwrap_or(parts_here[0]);
        for &k in &parts_here {
            if !decided[k] {
                hint[k] = if k == outer { "tire".into() } else { "rim".into() };
                decided[k] = true;
            }
        }
    }
    let mut mesh = Mesh::new(positions, normals, uvs, colors, tris, part_names.clone());
    let extent = mesh.normalise();
    let scale = extent * (size / extent.max_comp().max(1e-12));
    let name = path.file_stem().map(|s| tidy_name(&s.to_string_lossy())).unwrap_or_else(|| "Model".into());
    let mut parts: Vec<Material> = part_names
        .iter()
        .zip(&hint)
        .map(|(n, h)| {
            mtl.get(n).cloned().unwrap_or_else(|| {
                if n != "default" && !mtl.is_empty() {
                    notes.push(format!("material \"{n}\" is not in the material file"));
                }
                guess_material(h)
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
    Ok(Imported { object, notes, pictures, about: None })
}

/// Objects that are a studio backdrop rather than part of the model: far bigger than all the
/// other objects together and surrounding them. Returns (object, description).
fn find_backdrops(positions: &[[f32; 3]], tris: &[Tri], tri_obj: &[u32], names: &[String]) -> Vec<(usize, String)> {
    let n = names.len();
    let mut lo = vec![[f32::INFINITY; 3]; n];
    let mut hi = vec![[f32::NEG_INFINITY; 3]; n];
    let mut count = vec![0usize; n];
    for (t, &o) in tris.iter().zip(tri_obj) {
        let o = o as usize;
        count[o] += 1;
        for &v in &t.v {
            let p = positions[v as usize];
            for a in 0..3 {
                lo[o][a] = lo[o][a].min(p[a]);
                hi[o][a] = hi[o][a].max(p[a]);
            }
        }
    }
    let ext = |o: usize| (0..3).map(|a| hi[o][a] - lo[o][a]).fold(0.0f32, f32::max);
    let mut order: Vec<usize> = (0..n).filter(|&o| count[o] > 0).collect();
    if order.len() < 2 {
        return Vec::new();
    }
    order.sort_by(|&a, &b| ext(b).total_cmp(&ext(a)));
    let mut dropped: Vec<(usize, String)> = Vec::new();
    for &o in &order {
        let others: Vec<usize> = order.iter().copied().filter(|&k| k != o && !dropped.iter().any(|d| d.0 == k)).collect();
        if others.is_empty() {
            break;
        }
        let mut olo = [f32::INFINITY; 3];
        let mut ohi = [f32::NEG_INFINITY; 3];
        for &k in &others {
            for a in 0..3 {
                olo[a] = olo[a].min(lo[k][a]);
                ohi[a] = ohi[a].max(hi[k][a]);
            }
        }
        let other_ext = (0..3).map(|a| ohi[a] - olo[a]).fold(0.0f32, f32::max);
        if other_ext <= 0.0 {
            continue;
        }
        let lname = names[o].to_lowercase();
        let backdrop_name = ["backdrop", "background", "studio", "cyc", "floor", "ground", "cylinder", "sky", "dome", "stage", "env", "sweep", "wall", "room"].iter().any(|w| lname.contains(w));
        let factor = if backdrop_name { 3.0 } else { 6.0 };
        // the rest of the model sits inside it (seen from above)
        let c = [(olo[0] + ohi[0]) * 0.5, (olo[2] + ohi[2]) * 0.5];
        let around = c[0] >= lo[o][0] && c[0] <= hi[o][0] && c[1] >= lo[o][2] && c[1] <= hi[o][2];
        if around && ext(o) > factor * other_ext {
            let size = |l: [f32; 3], h: [f32; 3]| format!("{:.1} x {:.1} x {:.1}", h[0] - l[0], h[1] - l[1], h[2] - l[2]);
            dropped.push((o, format!("a backdrop around the model ({} units, the model is {})", size(lo[o], hi[o]), size(olo, ohi))));
        } else {
            break;
        }
    }
    dropped
}

/// A readable object name from a file name: "uploads_files_2815401_Ferarri+Testarossa" becomes
/// "Ferarri Testarossa".
pub(crate) fn tidy_name(stem: &str) -> String {
    let words: Vec<&str> = stem.split(|c: char| c == '_' || c == '+' || c == '-' || c.is_whitespace()).filter(|w| !w.is_empty()).collect();
    // download sites put "uploads files <number>" in front
    let start = words.iter().position(|w| !matches!(w.to_lowercase().as_str(), "uploads" | "upload" | "files" | "file") && !w.chars().all(|c| c.is_ascii_digit())).unwrap_or(0);
    let name = words[start.min(words.len())..].join(" ");
    if name.is_empty() {
        stem.to_string()
    } else {
        name
    }
}

/// A material for a part whose material file is missing, guessed from the part's name.
pub fn guess_material(name: &str) -> Material {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    let plain = |c: Vec3, spec: f64, exp: f64| Material { diffuse_color: c, ambient_color: c, specular: spec, specular_exponent: exp, ..Material::default() };
    if has(&["glass", "window", "windshield", "windscreen", "lens", "clear", "transparent"]) {
        Material {
            diffuse_color: v3(0.08, 0.1, 0.12),
            ambient_color: v3(0.08, 0.1, 0.12),
            diffuse: 0.05,
            ambient: 0.05,
            specular: 1.0,
            specular_exponent: 200.0,
            transparency: 0.85,
            transparent_color: v3(0.85, 0.9, 0.95),
            refraction: 1.0,
            reflection: 0.12,
            fresnel: true,
            ..Material::default()
        }
    } else if has(&["light", "lamp", "emit", "glow", "neon", "led"]) {
        Material { glow_color: v3(1.0, 0.97, 0.9), glow: 1.0, ..plain(v3(1.0, 0.97, 0.9), 0.5, 60.0) }
    } else if has(&["chrome", "mirror", "silver", "steel", "metal", "alu", "rim", "wheel"]) {
        Material { metallic: 0.8, reflection: 0.45, diffuse: 0.4, ..plain(v3(0.62, 0.62, 0.66), 0.9, 120.0) }
    } else if has(&["tire", "tyre", "rubber", "black", "wiper", "trim", "grille", "grill"]) {
        plain(v3(0.035, 0.035, 0.04), 0.3, 25.0)
    } else if has(&["body", "paint", "car", "exterior", "shell", "hull"]) {
        Material { reflection: 0.2, fresnel: true, ..plain(v3(0.72, 0.03, 0.03), 0.9, 120.0) }
    } else if has(&["interior", "seat", "leather", "dash", "cabin"]) {
        plain(v3(0.26, 0.19, 0.15), 0.15, 15.0)
    } else if has(&["wood"]) {
        plain(v3(0.45, 0.28, 0.15), 0.2, 25.0)
    } else {
        plain(v3(0.8, 0.8, 0.8), 0.2, 30.0)
    }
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
