//! The asset library: imports a Bryce 3D folder once and keeps everything in our own data
//! folder, so the assets stay usable even if the original folder is deleted.
//!
//! Layout of the library folder (`%APPDATA%\Vista Forge\Library` on Windows):
//! * `index.json`          - every asset with its kind, name, source library and thumbnail
//! * `originals/...`       - byte-for-byte copies of the original asset files (.obp .mat .bsk
//!                           .brt .br3 .brc), so the library can be rebuilt later as more of the
//!                           file format is supported
//! * `objects/<id>.json`   - object presets (our scene objects, JSON)
//! * `materials/<id>.json` - materials
//! * `skies/<id>.json`     - skies
//! * `scenes/<id>.vfscene` - original scenes converted to our scene format
//! * `thumbs/<id>.png`     - thumbnails rendered by our engine

use crate::engine::camera::Camera;
use crate::engine::math::{v3, Vec3};
use crate::engine::scene::{Material, Object, Scene, Shape};
use crate::engine::sky::Sky;
use crate::engine::{bryce_file, presets, render, scene_file};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum AssetKind {
    Object,
    Material,
    Sky,
    Texture,
    Scene,
}

impl AssetKind {
    pub fn label(self) -> &'static str {
        match self {
            AssetKind::Object => "Objects",
            AssetKind::Material => "Materials",
            AssetKind::Sky => "Skies",
            AssetKind::Texture => "Textures",
            AssetKind::Scene => "Scenes",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Asset {
    pub id: String,
    pub kind: AssetKind,
    pub name: String,
    /// The original library file it came from (e.g. "Metals.mat").
    pub source: String,
    /// False when the asset is stored but cannot be used yet (e.g. procedural textures).
    pub usable: bool,
    /// Thumbnail file relative to the library folder.
    #[serde(default)]
    pub thumb: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Index {
    pub version: u32,
    pub source_folder: String,
    pub imported_at: u64,
    pub assets: Vec<Asset>,
    /// Original files kept in `originals/` (relative paths).
    pub originals: Vec<String>,
    pub notes: Vec<String>,
}

/// Where the library lives.
pub fn library_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| {
            let h = PathBuf::from(h);
            if cfg!(target_os = "macos") { h.join("Library").join("Application Support") } else { h.join(".local").join("share") }
        }))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Vista Forge").join("Library")
}

pub fn load_index() -> Option<Index> {
    let text = std::fs::read_to_string(library_dir().join("index.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn read_json<T: for<'de> Deserialize<'de>>(rel: &str) -> Result<T, String> {
    let p = library_dir().join(rel);
    let text = std::fs::read_to_string(&p).map_err(|e| format!("could not read {}: {e}", p.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is damaged: {e}", p.display()))
}

pub fn load_objects(id: &str) -> Result<Vec<Object>, String> {
    let mut objs: Vec<Object> = read_json(&format!("objects/{id}.json"))?;
    for o in &mut objs {
        if let Shape::Terrain(hf) = &mut o.shape {
            hf.after_load();
        }
    }
    Ok(objs)
}

pub fn load_material(id: &str) -> Result<Material, String> {
    read_json(&format!("materials/{id}.json"))
}

pub fn load_sky(id: &str) -> Result<Sky, String> {
    read_json(&format!("skies/{id}.json"))
}

pub fn scene_path(id: &str) -> PathBuf {
    library_dir().join("scenes").join(format!("{id}.{}", scene_file::EXTENSION))
}

/// Progress of a running import, shared with the window.
#[derive(Default, Clone)]
pub struct Progress {
    pub stage: String,
    pub done: usize,
    pub total: usize,
    pub finished: bool,
    pub error: Option<String>,
    pub index: Option<Index>,
}

const EXTS: [&str; 6] = ["obp", "mat", "bsk", "brt", "br3", "brc"];

fn scan(dir: &Path, root: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 8 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            scan(&p, root, depth + 1, out);
        } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str())) {
            out.push(p);
        }
    }
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("could not create {}: {e}", p.display()))?;
    }
    let text = serde_json::to_string(v).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("could not write {}: {e}", path.display()))
}

fn save_png(path: &Path, fb: &render::Framebuffer) {
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = image::save_buffer(path, &fb.to_rgba8(), fb.width, fb.height, image::ColorType::Rgba8);
}

fn render_thumb(scene: &Scene, w: u32, h: u32, path: &Path) {
    let fb = render::Framebuffer::new(w, h);
    render::render(scene, render::RenderSettings { width: w, height: h, sampling: render::Sampling::One, antialias: true }, &fb);
    save_png(path, &fb);
}

fn thumb_sky() -> Sky {
    Sky { haze: 0.1, cloud_shadows: false, ..Sky::default() }
}

fn object_thumb(objs: &[Object], path: &Path) {
    let mut objects = vec![Object::new("Ground", Shape::Plane).with_material(Material {
        diffuse_color: v3(0.62, 0.6, 0.56),
        ambient_color: v3(0.62, 0.6, 0.56),
        ..Material::default()
    })];
    objects.extend(objs.iter().cloned());
    let mut cam = Camera::default();
    cam.fov = 45.0;
    cam.position = v3(9.0, 10.0, -14.0);
    cam.look_at(v3(0.0, 3.5, 0.0));
    let scene = Scene { camera: cam, sky: thumb_sky(), objects, max_depth: 3 };
    render_thumb(&scene, 128, 96, path);
}

fn material_thumb(m: &Material, path: &Path) {
    let ball = Object::new("Ball", Shape::Sphere).at(v3(0.0, 1.0, 0.0)).scaled(Vec3::splat(2.0)).with_material(m.clone());
    let floor = Object::new("Floor", Shape::Plane).with_material(presets::material("Plain white"));
    let mut cam = Camera::default();
    cam.fov = 40.0;
    cam.position = v3(0.0, 2.2, -3.8);
    cam.look_at(v3(0.0, 0.9, 0.0));
    let scene = Scene { camera: cam, sky: thumb_sky(), objects: vec![floor, ball], max_depth: 4 };
    render_thumb(&scene, 80, 80, path);
}

fn sky_thumb(sky: &Sky, path: &Path) {
    let floor = Object::new("Floor", Shape::Plane).with_material(Material {
        diffuse_color: v3(0.5, 0.48, 0.42),
        ambient_color: v3(0.5, 0.48, 0.42),
        ..Material::default()
    });
    let mut cam = Camera::default();
    cam.fov = 70.0;
    cam.position = v3(0.0, 2.0, 0.0);
    cam.rotation = v3(-14.0, sky.sun_azimuth + 180.0 - 30.0, 0.0);
    let scene = Scene { camera: cam, sky: sky.clone(), objects: vec![floor], max_depth: 2 };
    render_thumb(&scene, 128, 72, path);
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Import every asset under `folder` into a fresh library, then swap it in place of the old one.
fn run_import(folder: &Path, progress: &Arc<Mutex<Progress>>) -> Result<Index, String> {
    let set = |stage: String, done: usize, total: usize| {
        if let Ok(mut p) = progress.lock() {
            p.stage = stage;
            p.done = done;
            p.total = total;
        }
    };
    set("Looking for Bryce 3D files".into(), 0, 0);
    let mut files = Vec::new();
    scan(folder, folder, 0, &mut files);
    if files.is_empty() {
        return Err(format!("No Bryce 3D asset files (.obp, .mat, .bsk, .brt, .br3, .brc) were found in {}. Pick the Bryce 3D program folder (the one with the Presets folder).", folder.display()));
    }
    let lib = library_dir();
    let parent = lib.parent().ok_or("library folder has no parent")?.to_path_buf();
    std::fs::create_dir_all(&parent).map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    let new = parent.join("Library.new");
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new).map_err(|e| format!("could not create {}: {e}", new.display()))?;

    // 1. keep a copy of every original file
    let mut index = Index { version: 1, source_folder: folder.display().to_string(), imported_at: now(), ..Default::default() };
    let total = files.len();
    let mut kept = Vec::new();
    for (k, f) in files.iter().enumerate() {
        let rel = f.strip_prefix(folder).unwrap_or(f).to_path_buf();
        set(format!("Copying {}", rel.display()), k, total);
        let dest = new.join("originals").join(&rel);
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("could not create {}: {e}", p.display()))?;
        }
        std::fs::copy(f, &dest).map_err(|e| format!("could not copy {}: {e}", f.display()))?;
        index.originals.push(rel.to_string_lossy().replace('\\', "/"));
        kept.push((dest, rel));
    }

    // 2. convert what we can read, from the kept copies
    for (k, (file, rel)) in kept.iter().enumerate() {
        let source = rel.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let stem = slug(&rel.with_extension("").to_string_lossy());
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        set(format!("Converting {source}"), k, total);
        let mut note = |n: String| {
            let n = format!("{source}: {n}");
            if !index.notes.contains(&n) {
                index.notes.push(n);
            }
        };
        match ext.as_str() {
            "obp" => match bryce_file::read_object_library(file) {
                Ok((presets, notes)) => {
                    notes.into_iter().for_each(&mut note);
                    for (i, p) in presets.iter().enumerate() {
                        let id = format!("{stem}-{i}");
                        set(format!("{source}: {}", p.name), k, total);
                        write_json(&new.join("objects").join(format!("{id}.json")), &p.objects)?;
                        let thumb = format!("thumbs/{id}.png");
                        object_thumb(&p.objects, &new.join(&thumb));
                        index.assets.push(Asset { id, kind: AssetKind::Object, name: p.name.clone(), source: source.clone(), usable: true, thumb: Some(thumb) });
                    }
                }
                Err(e) => note(e),
            },
            "mat" => match bryce_file::read_material_library(file) {
                Ok((mats, notes)) => {
                    notes.into_iter().for_each(&mut note);
                    for (i, (name, m)) in mats.iter().enumerate() {
                        let id = format!("{stem}-{i}");
                        write_json(&new.join("materials").join(format!("{id}.json")), m)?;
                        let thumb = format!("thumbs/{id}.png");
                        material_thumb(m, &new.join(&thumb));
                        index.assets.push(Asset { id, kind: AssetKind::Material, name: name.clone(), source: source.clone(), usable: true, thumb: Some(thumb) });
                    }
                }
                Err(e) => note(e),
            },
            "bsk" => match bryce_file::read_sky_library(file) {
                Ok((skies, notes)) => {
                    notes.into_iter().for_each(&mut note);
                    for (i, (name, s)) in skies.iter().enumerate() {
                        let id = format!("{stem}-{i}");
                        write_json(&new.join("skies").join(format!("{id}.json")), s)?;
                        let thumb = format!("thumbs/{id}.png");
                        sky_thumb(s, &new.join(&thumb));
                        index.assets.push(Asset { id, kind: AssetKind::Sky, name: name.clone(), source: source.clone(), usable: true, thumb: Some(thumb) });
                    }
                }
                Err(e) => note(e),
            },
            "brt" => match bryce_file::read_texture_names(file) {
                Ok(names) => {
                    if !names.is_empty() {
                        note("procedural texture recipes are stored but not supported yet, so they cannot be applied".into());
                    }
                    for (i, name) in names.iter().enumerate() {
                        index.assets.push(Asset { id: format!("{stem}-{i}"), kind: AssetKind::Texture, name: name.clone(), source: source.clone(), usable: false, thumb: None });
                    }
                }
                Err(e) => note(e),
            },
            _ => match bryce_file::import_scene(file) {
                // .br3 / .brc scenes become our scene files
                Ok((mut scene, notes)) => {
                    notes.into_iter().for_each(&mut note);
                    scene.after_load();
                    let id = stem.clone();
                    let dest = new.join("scenes").join(format!("{id}.{}", scene_file::EXTENSION));
                    if let Some(p) = dest.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    scene_file::save(&dest, &scene, &scene_file::Document::default())?;
                    let thumb = format!("thumbs/{id}.png");
                    let mut small = scene.clone();
                    small.max_depth = 3;
                    render_thumb(&small, 128, 80, &new.join(&thumb));
                    index.assets.push(Asset { id, kind: AssetKind::Scene, name: rel.with_extension("").file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), source: source.clone(), usable: true, thumb: Some(thumb) });
                }
                Err(e) => note(e),
            },
        }
    }
    write_json(&new.join("index.json"), &index)?;

    // 3. swap the new library in
    set("Finishing".into(), total, total);
    let old = parent.join("Library.old");
    let _ = std::fs::remove_dir_all(&old);
    if lib.exists() {
        std::fs::rename(&lib, &old).map_err(|e| format!("could not replace the old library (is a file in it open?): {e}"))?;
    }
    if let Err(e) = std::fs::rename(&new, &lib) {
        let _ = std::fs::rename(&old, &lib);
        return Err(format!("could not install the new library: {e}"));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(index)
}

/// Start importing `folder` in the background. Pass the library's own `originals` folder to
/// rebuild the library from its stored copies.
pub fn spawn_import(folder: PathBuf) -> Arc<Mutex<Progress>> {
    let progress = Arc::new(Mutex::new(Progress { stage: "Starting".into(), ..Default::default() }));
    let p2 = progress.clone();
    let rebuilding = folder.starts_with(library_dir());
    let keep_source = if rebuilding { load_index().map(|i| i.source_folder) } else { None };
    std::thread::spawn(move || {
        // a copy of the originals folder is read from a temporary location so it can be replaced
        let source = if rebuilding {
            let tmp = std::env::temp_dir().join(format!("vista-forge-originals-{}", now()));
            let _ = copy_dir(&folder, &tmp);
            tmp
        } else {
            folder.clone()
        };
        let result = run_import(&source, &p2);
        if source != folder {
            let _ = std::fs::remove_dir_all(&source);
        }
        if let Ok(mut p) = p2.lock() {
            p.finished = true;
            match result {
                Ok(mut index) => {
                    if let Some(old) = keep_source {
                        // keep the original source folder name when rebuilding
                        index.source_folder = old;
                        let _ = write_json(&library_dir().join("index.json"), &index);
                    }
                    p.index = Some(index);
                }
                Err(e) => p.error = Some(e),
            }
        }
    });
    progress
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let p = e.path();
        let d = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &d)?;
        } else {
            std::fs::copy(&p, &d)?;
        }
    }
    Ok(())
}

/// Library size on disk (for the window), in bytes.
pub fn library_size() -> u64 {
    fn walk(p: &Path) -> u64 {
        std::fs::read_dir(p)
            .map(|rd| {
                rd.flatten()
                    .map(|e| {
                        let p = e.path();
                        if p.is_dir() { walk(&p) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    walk(&library_dir())
}

// ---------- the person's own pictures and materials ----------

/// Vista Forge's own data folder (the library, pictures and saved materials live in it).
pub fn data_dir() -> PathBuf {
    library_dir().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

/// Pictures used by materials are copied here, so scenes keep working when the
/// original files are moved or deleted.
pub fn pictures_dir() -> PathBuf {
    data_dir().join("Pictures")
}

/// Materials the person saved for reuse.
pub fn my_materials_dir() -> PathBuf {
    data_dir().join("Materials")
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Copy a picture into the pictures folder (once per content) and return the copy's path.
/// Built-in pictures and pictures already there are returned unchanged.
pub fn keep_picture(path: &str) -> Result<String, String> {
    if path.starts_with("builtin:") {
        return Ok(path.to_string());
    }
    let src = Path::new(path);
    let dir = pictures_dir();
    if src.parent().is_some_and(|p| p == dir) {
        return Ok(path.to_string());
    }
    let bytes = std::fs::read(src).map_err(|e| format!("can't read {path}: {e}"))?;
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "picture".into());
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
    let ext = src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "png".into());
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let dest = dir.join(format!("{stem}-{:08x}.{ext}", fnv(&bytes) as u32));
    if !dest.exists() {
        std::fs::write(&dest, &bytes).map_err(|e| format!("can't write {}: {e}", dest.display()))?;
    }
    Ok(dest.to_string_lossy().into_owned())
}

/// Copy every picture a material uses into the pictures folder and point the material at the copies.
pub fn keep_material_pictures(m: &mut Material) -> Vec<String> {
    let mut errors = Vec::new();
    for k in crate::engine::image_map::MapKind::ALL {
        if let Some(slot) = m.maps.slot_mut(k) {
            match keep_picture(&slot.path) {
                Ok(p) => slot.path = p,
                Err(e) => errors.push(e),
            }
        }
    }
    errors
}

fn safe_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).take(60).collect();
    if s.trim().is_empty() {
        "Material".into()
    } else {
        s.trim().to_string()
    }
}

/// Saved materials: (name, file).
pub fn list_my_materials() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(my_materials_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "vfmat"))
                .map(|p| (p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), p))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|(n, _)| n.to_lowercase());
    out
}

pub fn save_my_material(name: &str, m: &Material) -> Result<PathBuf, String> {
    let dir = my_materials_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let mut m = m.clone();
    let _ = keep_material_pictures(&mut m);
    let p = dir.join(format!("{}.vfmat", safe_name(name)));
    let text = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    std::fs::write(&p, text).map_err(|e| format!("can't write {}: {e}", p.display()))?;
    Ok(p)
}

pub fn load_my_material(p: &Path) -> Result<Material, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("can't read {}: {e}", p.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is damaged: {e}", p.display()))
}
