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

/// A Bryce procedural texture as stored in the library: the texture and what it drives.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LibTexture {
    pub texture: crate::engine::texture::Texture,
    pub drives: crate::engine::bryce_texture::Drives,
}

pub fn load_texture(id: &str) -> Result<LibTexture, String> {
    read_json(&format!("textures/{id}.json")).map_err(|_| "This texture isn't in the library yet: click \"Rebuild from stored copies\"".to_string())
}

/// Put a library texture on a material: it drives the colour and / or the bump, as in Bryce.
pub fn apply_texture(m: &mut Material, t: &LibTexture) {
    m.texture = Some(t.texture.clone());
    m.tex_diffuse = t.drives.color;
    m.tex_ambient = t.drives.color;
    m.tex_bump = t.drives.bump;
    if t.drives.bump && m.bump.abs() < 0.05 {
        m.bump = 0.3;
    }
    if t.drives.color {
        // the texture paints the surface; an old colour picture would cover it
        m.maps.color = None;
    }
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
    render::render(scene, render::RenderSettings { width: w, height: h, sampling: render::Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
    save_png(path, &fb);
}

fn thumb_sky() -> Sky {
    Sky { haze: 0.1, cloud_shadows: false, ..Sky::default() }
}

fn object_thumb(objs: &[Object], path: &Path) {
    object_view(objs, path, 128, 96);
}

fn object_view(objs: &[Object], path: &Path, w: u32, h: u32) {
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
    let scene = Scene { camera: cam, sky: thumb_sky(), objects, max_depth: 3, animation: Default::default() };
    render_thumb(&scene, w, h, path);
}

fn material_thumb(m: &Material, path: &Path) {
    let ball = Object::new("Ball", Shape::Sphere).at(v3(0.0, 1.0, 0.0)).scaled(Vec3::splat(2.0)).with_material(m.clone());
    let floor = Object::new("Floor", Shape::Plane).with_material(presets::material("Plain white"));
    let mut cam = Camera::default();
    cam.fov = 40.0;
    cam.position = v3(0.0, 2.2, -3.8);
    cam.look_at(v3(0.0, 0.9, 0.0));
    let scene = Scene { camera: cam, sky: thumb_sky(), objects: vec![floor, ball], max_depth: 4, animation: Default::default() };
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
    let scene = Scene { camera: cam, sky: sky.clone(), objects: vec![floor], max_depth: 2, animation: Default::default() };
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
                    for (i, mut p) in presets.into_iter().enumerate() {
                        let id = format!("{stem}-{i}");
                        set(format!("{source}: {}", p.name), k, total);
                        keep_object_pictures(&mut p.objects).into_iter().for_each(&mut note);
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
                    for (i, (name, mut m)) in mats.into_iter().enumerate() {
                        let id = format!("{stem}-{i}");
                        keep_material_pictures(&mut m).into_iter().for_each(&mut note);
                        write_json(&new.join("materials").join(format!("{id}.json")), &m)?;
                        let thumb = format!("thumbs/{id}.png");
                        material_thumb(&m, &new.join(&thumb));
                        index.assets.push(Asset { id, kind: AssetKind::Material, name, source: source.clone(), usable: true, thumb: Some(thumb) });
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
            "brt" => match bryce_file::read_textures(file) {
                Ok(textures) => {
                    if !textures.is_empty() {
                        note("Bryce's noise kinds are matched to the nearest of ours, so procedural textures keep their colours, scale and character but are not exact copies".into());
                    }
                    for (i, t) in textures.iter().enumerate() {
                        let id = format!("{stem}-{i}");
                        let (usable, thumb) = match &t.texture {
                            Some((tex, drives)) => {
                                let lt = LibTexture { texture: tex.clone(), drives: *drives };
                                write_json(&new.join("textures").join(format!("{id}.json")), &lt)?;
                                let thumb = format!("thumbs/{id}.png");
                                let mut m = Material::default();
                                apply_texture(&mut m, &lt);
                                material_thumb(&m, &new.join(&thumb));
                                (true, Some(thumb))
                            }
                            None => (false, None),
                        };
                        index.assets.push(Asset { id, kind: AssetKind::Texture, name: t.name.clone(), source: source.clone(), usable, thumb });
                    }
                }
                Err(e) => note(e),
            },
            _ => match bryce_file::import_scene(file) {
                // .br3 / .brc scenes become our scene files
                Ok((mut scene, notes)) => {
                    notes.into_iter().for_each(&mut note);
                    scene.after_load();
                    keep_object_pictures(&mut scene.objects).into_iter().for_each(&mut note);
                    let id = stem.clone();
                    let dest = new.join("scenes").join(format!("{id}.{}", scene_file::EXTENSION));
                    if let Some(p) = dest.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    let mut doc = scene_file::Document::default();
                    if let Some((w, h)) = bryce_file::document_size(file) {
                        (doc.width, doc.height) = (w, h);
                    }
                    scene_file::save(&dest, &scene, &doc)?;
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
    // already ours (in the folder, or in a clip's folder inside it)
    if src.starts_with(&dir) {
        return Ok(path.to_string());
    }
    let bytes = std::fs::read(src).map_err(|e| format!("can't read {path}: {e}"))?;
    let name = src.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "picture.png".into());
    keep_bytes("Pictures", &name, &bytes)
}

/// Video files a picture map can play (made into a picture sequence by ffmpeg).
pub const VIDEO_EXTENSIONS: [&str; 6] = ["mp4", "mov", "webm", "mkv", "avi", "m4v"];

/// Whether a path names a video file.
pub fn is_video(path: &str) -> bool {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).is_some_and(|e| VIDEO_EXTENSIONS.contains(&e.as_str()))
}

/// Make a video into a picture sequence, `fps` frames a second and at most 1920 wide, in a
/// folder of its own inside the pictures folder (made once per video and frame rate; used
/// again after that). Needs ffmpeg; the frame files, in order.
pub fn video_frames(path: &str, fps: f64) -> Result<Vec<String>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("can't read {path}: {e}"))?;
    let modified = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let key = fnv(format!("{path}|{}|{modified}|{fps}", meta.len()).as_bytes()) as u32;
    let stem: String = Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "video".into());
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
    let dir = pictures_dir().join("clips").join(format!("{stem}-{key:08x}"));
    let listed = |dir: &Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")).map(|p| p.to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        v.sort();
        v
    };
    let done = listed(&dir);
    if !done.is_empty() {
        return Ok(done);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let mut c = std::process::Command::new("ffmpeg");
    c.args(["-v", "error", "-y", "-i", path, "-vf", &format!("fps={fps},scale='min(1920,iw)':-2"), "-frames:v", "3600"])
        .arg(dir.join("frame_%05d.png"));
    crate::engine::animation::no_window(&mut c);
    match c.output() {
        Err(_) => {
            let _ = std::fs::remove_dir_all(&dir);
            Err("Playing a video needs ffmpeg, which isn't installed. Install it (on Windows: winget install Gyan.FFmpeg), restart Vista Forge and try again, or use an animated GIF or a numbered picture sequence".into())
        }
        Ok(o) if !o.status.success() => {
            let _ = std::fs::remove_dir_all(&dir);
            Err(format!("ffmpeg could not read {path}: {}", String::from_utf8_lossy(&o.stderr).trim()))
        }
        Ok(_) => {
            let frames = listed(&dir);
            if frames.is_empty() {
                Err(format!("{path} gave no pictures"))
            } else {
                Ok(frames)
            }
        }
    }
}

/// Store a file's bytes in one of Vista Forge's own folders ("Pictures", "Fonts"), once per
/// content, named after the file and its content, and return its path.
pub fn keep_bytes(folder: &str, name: &str, bytes: &[u8]) -> Result<String, String> {
    let src = Path::new(name);
    let dir = data_dir().join(folder);
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
    let ext = src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "png".into());
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let dest = dir.join(format!("{stem}-{:08x}.{ext}", fnv(bytes) as u32));
    if !dest.exists() {
        std::fs::write(&dest, bytes).map_err(|e| format!("can't write {}: {e}", dest.display()))?;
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
            // and every frame of a moving picture
            if let Some(c) = &mut slot.clip {
                for f in c.files_mut() {
                    match keep_picture(f) {
                        Ok(p) => *f = p,
                        Err(e) => errors.push(e),
                    }
                }
            }
        }
    }
    errors
}

/// The same for every material and part of some objects.
pub fn keep_object_pictures(objs: &mut [Object]) -> Vec<String> {
    let mut errors = Vec::new();
    for o in objs {
        errors.extend(keep_material_pictures(&mut o.material));
        for m in &mut o.parts {
            errors.extend(keep_material_pictures(m));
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

// ---------- My Objects: objects the person saved for reuse ----------

/// Objects the person saved: `<name>.vfobj` (the objects as JSON) with `<name>.png` beside it.
pub fn my_objects_dir() -> PathBuf {
    data_dir().join("Objects")
}

/// Saved objects: (name, file), by name.
pub fn list_my_objects() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(my_objects_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "vfobj"))
                .map(|p| (p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), p))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|(n, _)| n.to_lowercase());
    out
}

/// Whether a saved object of this name exists already.
pub fn my_object_exists(name: &str) -> bool {
    my_objects_dir().join(format!("{}.vfobj", safe_name(name))).exists()
}

/// Save objects to My Objects, with their pictures and a thumbnail. They are stored moved so
/// that the middle of their footprint is at the origin and their lowest point at height 0,
/// so adding them puts them on the ground in front of the camera.
pub fn save_my_objects(name: &str, objs: &[Object]) -> Result<PathBuf, String> {
    if objs.is_empty() {
        return Err("Select the objects to save first".into());
    }
    let dir = my_objects_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let file = dir.join(format!("{}.vfobj", safe_name(name)));
    crate::object_file::save(&file, name, objs)?;
    let mut standing = objs.to_vec();
    stand_at_origin(&mut standing);
    my_object_thumb(&standing, &file.with_extension("png"));
    Ok(file)
}

pub fn load_my_objects(p: &Path) -> Result<Vec<Object>, String> {
    crate::object_file::load(p).map(|(_, objs)| objs)
}

/// Move objects so that the middle of their footprint is at the origin and their lowest
/// point at height 0.
pub fn stand_at_origin(objs: &mut [Object]) {
    let (lo, hi) = bounds(objs);
    let shift = v3(-(lo.x + hi.x) * 0.5, -lo.y, -(lo.z + hi.z) * 0.5);
    for o in objs {
        o.move_by(shift);
    }
}

/// Rename a saved object (and its thumbnail). Returns the new file.
pub fn rename_my_object(p: &Path, name: &str) -> Result<PathBuf, String> {
    let to = my_objects_dir().join(format!("{}.vfobj", safe_name(name)));
    if to.exists() {
        return Err(format!("There is already a saved object called \"{}\"", safe_name(name)));
    }
    std::fs::rename(p, &to).map_err(|e| format!("can't rename: {e}"))?;
    let _ = std::fs::rename(p.with_extension("png"), to.with_extension("png"));
    Ok(to)
}

pub fn delete_my_object(p: &Path) -> Result<(), String> {
    std::fs::remove_file(p).map_err(|e| format!("can't delete {}: {e}", p.display()))?;
    let _ = std::fs::remove_file(p.with_extension("png"));
    Ok(())
}

/// The box around objects (infinite planes left out; a unit box when nothing is bounded).
fn bounds(objs: &[Object]) -> (Vec3, Vec3) {
    let scene = Scene { camera: Camera::default(), sky: Sky::default(), objects: objs.to_vec(), max_depth: 1, animation: Default::default() };
    let world = crate::engine::geometry::World::new(&scene);
    let mut lo = Vec3::splat(f64::INFINITY);
    let mut hi = Vec3::splat(f64::NEG_INFINITY);
    for i in 0..objs.len() {
        if let Some(b) = world.prepared(i).and_then(|p| p.aabb) {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
    }
    if lo.x.is_finite() {
        (lo, hi)
    } else {
        let c = objs[0].transform.position;
        (c - Vec3::ONE, c + Vec3::ONE)
    }
}

/// A thumbnail framing the objects (standing at the origin) on a light floor.
fn my_object_thumb(objs: &[Object], path: &Path) {
    let (lo, hi) = bounds(objs);
    let centre = (lo + hi) * 0.5;
    let size = (hi - lo).length().max(0.5);
    let mut objects = vec![Object::new("Ground", Shape::Plane).at(v3(0.0, lo.y.min(0.0) - 1e-3, 0.0)).with_material(Material {
        diffuse_color: v3(0.62, 0.6, 0.56),
        ambient_color: v3(0.62, 0.6, 0.56),
        ..Material::default()
    })];
    objects.extend(objs.iter().filter(|o| !o.shape.is_infinite()).cloned());
    let mut cam = Camera::default();
    cam.fov = 45.0;
    cam.position = centre + v3(size * 0.45, size * 0.4, -size * 0.85);
    cam.look_at(centre);
    let scene = Scene { camera: cam, sky: thumb_sky(), objects, max_depth: 3, animation: Default::default() };
    render_thumb(&scene, 128, 96, path);
}

#[cfg(test)]
mod my_objects_tests {
    use super::*;

    #[test]
    fn saved_objects_come_back_standing_at_the_origin() {
        let a = Object::new("A", Shape::Cube).at(v3(40.0, 7.0, -12.0)).scaled(Vec3::splat(2.0));
        let b = Object::new("B", Shape::Sphere).at(v3(44.0, 9.0, -12.0)).scaled(Vec3::splat(2.0));
        let (lo, hi) = bounds(&[a.clone(), b.clone()]);
        assert!((lo.y - 6.0).abs() < 1e-3 && (hi.x - 45.0).abs() < 1e-3);
        let dir = std::env::temp_dir().join(format!("vf-myobj-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // write and read the same way, in a scratch folder
        let file = dir.join("pair.vfobj");
        let shift = v3(-(lo.x + hi.x) * 0.5, -lo.y, -(lo.z + hi.z) * 0.5);
        let moved: Vec<Object> = [a, b].into_iter().map(|mut o| { o.transform.position = o.transform.position + shift; o }).collect();
        std::fs::write(&file, serde_json::to_string(&moved).unwrap()).unwrap();
        let back = load_my_objects(&file).unwrap();
        let (lo, hi) = bounds(&back);
        assert!(lo.y.abs() < 1e-3 && ((lo.x + hi.x) * 0.5).abs() < 1e-3 && ((lo.z + hi.z) * 0.5).abs() < 1e-3);
        my_object_thumb(&back, &dir.join("pair.png"));
        assert!(dir.join("pair.png").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod obp_thumbs {
    /// Development aid: thumbnails of the objects in VF_OBP, saved to VF_POST_OUT.
    #[test]
    #[ignore]
    fn obp_thumbs() {
        let p = super::library_dir().join("originals").join("Presets").join(std::env::var("VF_OBP").unwrap());
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        let (presets, notes) = crate::engine::bryce_file::read_object_library(&p).unwrap();
        println!("{notes:?}");
        let only = std::env::var("VF_ONLY").unwrap_or_default();
        for pr in presets {
            if !only.is_empty() && !only.split(',').any(|n| pr.name.contains(n)) {
                continue;
            }
            let safe: String = pr.name.chars().filter(|c| c.is_alphanumeric()).collect();
            super::object_thumb(&pr.objects, &out.join(format!("thumb_{safe}.png")));
            if std::env::var("VF_BIG").is_ok() {
                super::object_view(&pr.objects, &out.join(format!("big_{safe}.png")), 512, 384);
            }
        }
    }
}

// ---------- recent scenes ----------

/// How many scenes File > Open Recent lists.
const RECENT_MAX: usize = 10;

fn recent_file() -> PathBuf {
    data_dir().join("recent.json")
}

/// The scenes opened or saved lately, newest first (the first is the one to reopen at start).
pub fn recent_scenes() -> Vec<PathBuf> {
    std::fs::read_to_string(recent_file()).ok().and_then(|s| serde_json::from_str::<Vec<PathBuf>>(&s).ok()).unwrap_or_default()
}

fn write_recent(list: &[PathBuf]) {
    let f = recent_file();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(f, s);
    }
}

/// Put `path` at the top of the recent scenes.
pub fn remember_scene(path: &Path) {
    let path = std::fs::canonicalize(path).map(strip_verbatim).unwrap_or_else(|_| path.to_path_buf());
    let mut list = recent_scenes();
    list.retain(|p| p != &path);
    list.insert(0, path);
    list.truncate(RECENT_MAX);
    write_recent(&list);
}

/// Take `path` off the recent scenes (it is gone or no longer opens).
pub fn forget_scene(path: &Path) {
    let mut list = recent_scenes();
    list.retain(|p| p != path);
    write_recent(&list);
}

/// Empty the recent scenes.
pub fn clear_recent() {
    write_recent(&[]);
}

/// Windows' canonical paths start with \?\; keep the everyday form people recognise.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}
