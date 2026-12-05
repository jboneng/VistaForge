//! Our own scene file: plain JSON (extension .vfscene), readable and editable by hand.
//!
//! ```json
//! { "format": "vista-forge-scene", "version": 1, "app": "Vista Forge 0.1.0",
//!   "document": { "width": 1920, "height": 1080, "sampling": "One", "antialias": true },
//!   "scene": { "camera": {...}, "sky": {...}, "objects": [...], "max_depth": 6 } }
//! ```
//! Colours and positions are [x, y, z] arrays; terrains carry their height grid in "h"
//! (n x n values 0..1, row by row) and a 256-entry colour gradient.

use super::render::Sampling;
use super::scene::Scene;
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "vista-forge-scene";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "vfscene";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    pub width: u32,
    pub height: u32,
    pub sampling: Sampling,
    pub antialias: bool,
    /// Soft shadows: shadow rays per light (0 = off).
    #[serde(default)]
    pub soft_shadows: u32,
    /// Caustics: 0 off, 1..3 low, medium, high.
    #[serde(default)]
    pub caustics: u32,
    /// Global illumination: 0 off, 1..3 low, medium, high.
    #[serde(default)]
    pub gi: u32,
    /// Path traced global illumination instead of the classic kind, and its settings.
    #[serde(default)]
    pub path_traced: bool,
    #[serde(default)]
    pub path: crate::engine::render::PathSettings,
    /// Denoise finished pictures, how hard (0..1), and keep the picture before it too.
    #[serde(default)]
    pub denoise: bool,
    #[serde(default = "half")]
    pub denoise_strength: f64,
    #[serde(default)]
    pub keep_noisy: bool,
    /// Progressive rendering: in passes, shown as each one finishes; and with it, adaptive
    /// sampling (pixels that have settled get no more passes).
    #[serde(default)]
    pub progressive: bool,
    #[serde(default)]
    pub adaptive: bool,
    /// Motion blur: moments averaged per picture (0 = off), and how long the shutter stays
    /// open, as a share of a frame.
    #[serde(default)]
    pub motion_blur: u32,
    #[serde(default = "half")]
    pub shutter: f64,
}

fn half() -> f64 {
    0.5
}

impl Default for Document {
    fn default() -> Self {
        Document {
            width: 640,
            height: 400,
            sampling: Sampling::One,
            antialias: true,
            soft_shadows: 0,
            caustics: 0,
            gi: 0,
            path_traced: false,
            path: Default::default(),
            denoise: false,
            denoise_strength: 0.5,
            keep_noisy: false,
            progressive: false,
            adaptive: false,
            motion_blur: 0,
            shutter: 0.5,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SceneFile {
    format: String,
    version: u32,
    #[serde(default)]
    app: String,
    #[serde(default)]
    document: Document,
    scene: Scene,
}

pub fn save(path: &std::path::Path, scene: &Scene, document: &Document) -> Result<(), String> {
    let file = SceneFile {
        format: FORMAT.into(),
        version: VERSION,
        app: format!("Vista Forge {}", env!("CARGO_PKG_VERSION")),
        document: document.clone(),
        scene: scene.clone(),
    };
    // write to a temporary file first so a failed save never destroys the old file
    let tmp = path.with_extension("vfscene.tmp");
    let out = std::fs::File::create(&tmp).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
    let mut out = std::io::BufWriter::new(out);
    // laid out for reading, unless the scene holds models (trees, text, imported meshes): their
    // numbers one per line would make the file several times bigger
    let models = scene.objects.iter().any(|o| matches!(o.shape, super::scene::Shape::Mesh(_)));
    let written = if models { serde_json::to_writer(&mut out, &file) } else { serde_json::to_writer_pretty(&mut out, &file) };
    written.map_err(|e| format!("could not write the scene: {e}"))?;
    std::io::Write::flush(&mut out).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
    drop(out);
    std::fs::rename(&tmp, path).map_err(|e| format!("could not replace {}: {e}", path.display()))
}

pub fn load(path: &std::path::Path) -> Result<(Scene, Document), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let file: SceneFile = serde_json::from_str(&text).map_err(|e| format!("{} is not a valid scene file: {e}", path.display()))?;
    if file.format != FORMAT {
        return Err(format!("{} is not a Vista Forge scene (format \"{}\")", path.display(), file.format));
    }
    if file.version > VERSION {
        return Err(format!("{} was written by a newer version (scene format {})", path.display(), file.version));
    }
    let mut scene = file.scene;
    scene.after_load();
    let mut doc = file.document;
    doc.width = doc.width.clamp(16, 8192);
    doc.height = doc.height.clamp(16, 8192);
    Ok((scene, doc))
}
