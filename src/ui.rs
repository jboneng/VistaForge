//! The studio window, laid out like classic Bryce: Create / Edit / Sky&Fog palettes across
//! the top, the Control palette (nano preview, view control, trackball, camera crosses,
//! render ball, memory dots) on the left, the Display strip beside the document, the
//! Selection palette along the bottom, and a wireframe document window with object chiclets.

mod align;
mod art;
mod extras;
mod gizmo;
mod history;
mod labs;
mod landscape_lab;
mod make_loop;
mod path_lab;
mod shape_labs;
mod timeline;
mod timeline_rows;
mod timeline_view;
mod timeline_window;
mod tutorial_shots;
mod widgets;
mod wire;

use crate::engine::camera::{Camera, Projection};
use crate::engine::geometry::World;
use crate::engine::math::{v3, Vec3};
use crate::engine::presets;
use crate::engine::render::{Framebuffer, RenderSettings, Sampling};
use crate::engine::scene::{LightKind, Scene, Shape};
use crate::engine::sky::{Sky, SkyMode};
use art::Paper;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use widgets::*;

#[derive(Clone, Copy, PartialEq)]
enum Palette {
    Create,
    Edit,
    SkyFog,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum ViewKind {
    Camera,
    Director,
    Top,
    Bottom,
    Left,
    Right,
    Front,
    Back,
}

impl ViewKind {
    const ALL: [ViewKind; 8] = [
        ViewKind::Director,
        ViewKind::Camera,
        ViewKind::Top,
        ViewKind::Bottom,
        ViewKind::Left,
        ViewKind::Right,
        ViewKind::Front,
        ViewKind::Back,
    ];
    fn label(self) -> &'static str {
        match self {
            ViewKind::Camera => "Camera View",
            ViewKind::Director => "Director's View",
            ViewKind::Top => "Top View",
            ViewKind::Bottom => "Bottom View",
            ViewKind::Left => "Left View",
            ViewKind::Right => "Right View",
            ViewKind::Front => "Front View",
            ViewKind::Back => "Back View",
        }
    }
    fn ortho(self) -> bool {
        !matches!(self, ViewKind::Camera | ViewKind::Director)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ImageMode {
    Wireframe,
    Both,
    Render,
}

/// A small background render whose picture is copied to a texture as it arrives.
struct Job {
    fb: Arc<Framebuffer>,
    tex: Option<egui::TextureHandle>,
    done: bool,
    last: Option<std::time::Instant>,
}

impl Job {
    fn new(fb: Arc<Framebuffer>) -> Job {
        Job { fb, tex: None, done: false, last: None }
    }
    fn poll(&mut self, ctx: &egui::Context, name: &str) {
        if self.done {
            return;
        }
        let finished = self.fb.finished.load(Ordering::Relaxed);
        // big pictures (4K, 8K) are shown downscaled and refreshed a few times a second
        let big = (self.fb.width as u64) * (self.fb.height as u64) > 1_500_000;
        if big && !finished && self.last.is_some_and(|t| t.elapsed().as_millis() < 400) {
            return;
        }
        self.last = Some(std::time::Instant::now());
        let img = art::display_image(&self.fb, 2048);
        match &mut self.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => self.tex = Some(ctx.load_texture(name, img, egui::TextureOptions::LINEAR)),
        }
        self.done = finished;
    }
    fn cancel(&self) {
        self.fb.cancel.store(true, Ordering::Relaxed);
    }
    fn id(&self) -> Option<egui::TextureId> {
        self.tex.as_ref().map(|t| t.id())
    }
}

/// A resize handle being dragged: which local axes it scales (1 = x, 2 = y, 4 = z).
#[derive(Clone, Copy)]
struct HandleDrag {
    axes: u8,
    start_scale: Vec3,
    start_dist: f32,
    center: Pos2,
    dir: Vec2,
}

pub struct StudioApp {
    scene: Scene,
    /// The primary selection (handles, chiclets and labs work on it).
    selected: Option<usize>,
    /// Every selected object (contains the primary one).
    selection: Vec<usize>,
    mat_lib_tab: bool,
    /// Undo / redo steps.
    history: history::History,
    /// Objects copied with Ctrl+C / Ctrl+X, and how many times they have been pasted since.
    clipboard: Vec<crate::engine::scene::Object>,
    /// A note for the system clipboard after copying objects: with text on it, the window
    /// system turns the next Ctrl+V into a paste event (with none, it swallows the key).
    clipboard_note: Option<String>,
    pastes: u32,
    /// Materials Composer: the person's saved materials tab.
    mat_mine: bool,
    /// Materials Composer: which part of a model is edited.
    mat_part: usize,
    /// Name typed for "Save to My Materials".
    my_mat_name: String,
    /// Saved materials (name, file), read when the tab opens.
    my_mats: Option<Vec<(String, std::path::PathBuf)>>,
    mat_lib_filter: String,
    palette: Palette,
    view: ViewKind,
    director: Camera,
    ortho_center: Vec3,
    ortho_width: f64,
    view_mem: [Option<(ViewKind, Camera)>; 8],
    sky_mem: [Option<Sky>; 6],
    paper: Paper,
    image_mode: ImageMode,
    depth_cue: bool,
    wire_shadows: bool,
    show_underground: bool,
    wire_res: u8,
    interface_min: bool,
    /// The toolbar above the document (Open scene ... Set as wallpaper) folded away: Ctrl+T or
    /// its own small button shows and hides it, and it is remembered between runs.
    toolbar_hidden: bool,
    pan_tool: bool,
    doc_zoom: f64,
    doc_pan: (f64, f64),
    render_size: (u32, u32),
    sampling: Sampling,
    antialias: bool,
    textures_on: bool,
    nano_sky_only: bool,
    nano: Option<Job>,
    nano_dirty: bool,
    render: Option<Job>,
    /// Plop render: armed (the next drag draws its rectangle), the corner a drag started
    /// at, and the part rendered (picture coordinates 0..1, for this view and size).
    plop_armed: bool,
    plop_from: Option<Pos2>,
    plop: Option<(Job, Rect, ViewKind, (u32, u32))>,
    render_view: Option<(ViewKind, (u32, u32))>,
    wire_visible: bool,
    thumbs: Vec<Option<Job>>,
    thumbs_dirty: bool,
    icons: HashMap<&'static str, egui::TextureHandle>,
    grain_tex: Option<egui::TextureHandle>,
    tray_tex: Option<egui::TextureHandle>,
    paper_tex: Option<(Paper, egui::TextureHandle)>,
    hint: String,
    hint_next: Option<String>,
    dragging_object: bool,
    /// Alt+drag on an object spins it instead of moving it.
    rotating_object: bool,
    /// The selected light is being aimed: the next click in the document picks its target.
    aiming_light: bool,
    /// Objects > Arrange > Alignment: what the next click picks, the open tool window and its settings.
    tools: align::Tools,
    handle_drag: Option<HandleDrag>,
    /// A group being stretched by its red handles: its objects as they were when the drag
    /// started, and the middle of its box they grow from.
    group_drag: Vec<(usize, crate::engine::scene::Transform)>,
    group_pivot: Vec3,
    /// The rotation rings are shown round the selection (R), and the ring being dragged.
    rings_on: bool,
    ring_drag: Option<gizmo::RingDrag>,
    render_stale: bool,
    lab_docsetup: bool,
    /// The Render Settings window: every render setting at once.
    lab_render_settings: bool,
    /// The Camera Settings window, and the camera as it was when the window opened (Cancel).
    lab_camera: bool,
    camera_snapshot: Option<Camera>,
    lock_aspect: bool,
    render_selection: bool,
    live: Option<Job>,
    live_dirty: bool,
    pending_save: Option<PictureSave>,
    toast: Option<(String, std::time::Instant, Option<std::path::PathBuf>)>,
    scene_path: Option<std::path::PathBuf>,
    scene_name: String,
    scene_modified: bool,
    window_title: String,
    import_notes: Vec<String>,
    lab_notes: bool,
    lab_library: bool,
    lib_index: Option<crate::library::Index>,
    lib_progress: Option<std::sync::Arc<std::sync::Mutex<crate::library::Progress>>>,
    lib_tab: crate::library::AssetKind,
    lib_filter: String,
    lib_source: Option<String>,
    lib_thumbs: HashMap<String, egui::TextureHandle>,
    lib_size: Option<u64>,
    // labs
    lab_material: bool,
    lab_terrain: bool,
    /// The Landscape Lab: the selected layer, the landscape as it was when the lab opened (for
    /// Cancel), and its preview.
    lab_landscape: bool,
    landscape_layer: usize,
    landscape_snapshot: Option<Option<crate::engine::landscape::Landscape>>,
    landscape_preview: Option<Job>,
    landscape_preview_dirty: bool,
    /// The Water Editor, and its preview render.
    lab_water: bool,
    /// The Particle Editor.
    lab_particles: bool,
    /// The 3D Text editor, and the last problem building the text (a font it can't read).
    lab_text: bool,
    text_error: Option<String>,
    text_edit: Option<(usize, crate::engine::text3d::Text3d)>,
    /// The Scatter window: its settings, the surface chosen, the originals, and the copies the
    /// last scatter added (start, end of the object list) so "Scatter again" can replace them.
    lab_scatter: bool,
    /// Soft shadows: shadow rays per light (0 = hard shadows).
    soft_shadows: u32,
    /// Caustics level: 0 off, 1..3 low, medium, high.
    caustics: u32,
    /// Global illumination level: 0 off, 1..3 low, medium, high.
    gi: u32,
    /// Path traced global illumination instead of the classic kind, and its settings.
    gi_path: bool,
    path_settings: crate::engine::render::PathSettings,
    /// Denoise finished pictures, how hard, and keep the picture before it too.
    denoise: bool,
    denoise_strength: f64,
    keep_noisy: bool,
    /// Progressive rendering (in passes, shown as they finish), and adaptive sampling with it.
    progressive: bool,
    adaptive: bool,
    /// Motion blur: moments averaged per picture (0 = off), and the shutter's share of a frame.
    motion_blur: u32,
    shutter: f64,
    /// The My Objects window: the name typed for saving, the saved objects (read when the
    /// window opens or changes), their thumbnails, and a rename in progress.
    lab_my_objects: bool,
    my_obj_name: String,
    my_obj_list: Vec<(String, std::path::PathBuf)>,
    my_obj_thumbs: std::collections::HashMap<std::path::PathBuf, (std::time::SystemTime, egui::TextureHandle)>,
    my_obj_rename: Option<(std::path::PathBuf, String)>,
    /// The Tree Lab and its preview.
    lab_tree: bool,
    lab_rock: bool,
    lab_grass: bool,
    grass_preview: Option<Job>,
    grass_preview_dirty: bool,
    /// Scatter a model as one object of instances (many copies, little memory).
    scatter_as_one: bool,
    /// The scatter brush: 0 off, 1 paint, 2 erase; its size (a share of the area's width) and
    /// strength; the layer it paints on; and the stroke in progress (the last dab).
    scatter_brush: u8,
    scatter_brush_size: f64,
    scatter_brush_strength: f64,
    scatter_layer: Option<usize>,
    scatter_dab: Option<(f64, f64)>,
    /// Surface heights under the mask's cells, for drawing it (NaN = not looked up yet).
    scatter_heights: Option<((usize, (f64, f64), (f64, f64)), Vec<f32>)>,
    rock_preview: Option<Job>,
    rock_preview_dirty: bool,
    tree_preview: Option<Job>,
    tree_preview_dirty: bool,
    /// The Metaball, Lathe or Sweep Lab, its preview, and the part or point being edited.
    shape_lab: Option<shape_labs::ShapeLab>,
    shape_preview: Option<Job>,
    shape_preview_dirty: bool,
    shape_edit: shape_labs::ShapeEdit,
    scatter: crate::engine::scatter::ScatterSettings,
    scatter_onto: Option<usize>,
    scatter_sources: Vec<usize>,
    last_scatter: Option<(usize, usize)>,
    water_preview: Option<Job>,
    water_preview_dirty: bool,
    particle_preview: Option<Job>,
    particle_preview_dirty: bool,
    lab_attributes: bool,
    lab_sky: bool,
    /// Ask whether to make the sky moonlit (the moon has just been switched on).
    moon_offer: bool,
    lab_list: bool,
    lab_snapshot: Option<crate::engine::scene::Object>,
    mat_preview: Option<Job>,
    mat_preview_dirty: bool,
    /// The material preview shows the selected object's own shape instead of a ball.
    mat_preview_on_shape: bool,
    mat_thumbs: HashMap<String, egui::TextureHandle>,
    terrain_preview: Option<Job>,
    terrain_preview_dirty: bool,
    hf_tex: Option<((u64, Option<crate::engine::terrain_maps::Map>), egui::TextureHandle)>,
    hf_rev: u64,
    /// What the Terrain Editor's map shows: the heights, or one of the shape maps.
    terrain_show: Option<crate::engine::terrain_maps::Map>,
    terrain_style: crate::engine::terrain::TerrainStyle,
    terrain_falloff: crate::engine::terrain::Falloff,
    /// How much rain one Water erosion click lets fall (1 = one drop per two grid cells).
    terrain_rain: f64,
    terrain_res: usize,
    brush_size: f64,
    brush_strength: f64,
    created: usize,
    status: String,
    pub(super) screenshot: Option<String>,
    frames: u32,
    shot_sent: bool,
    shot_done: Arc<AtomicBool>,
    start: std::time::Instant,
    /// The timeline, playback, auto-key and the animation render.
    anim: timeline::AnimState,
}

impl StudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<String>, open: Option<String>) -> Self {
        style(&cc.egui_ctx);
        let scene = presets::default_scene();
        let mut director = scene.camera.clone();
        director.position = v3(-46.0, 30.0, -62.0);
        director.look_at(v3(0.0, 2.0, 10.0));
        let mut app = StudioApp {
            scene,
            selected: None,
            selection: Vec::new(),
            mat_lib_tab: false,
            history: history::History::default(),
            clipboard: Vec::new(),
            clipboard_note: None,
            pastes: 0,
            mat_mine: false,
            mat_part: 0,
            my_mat_name: String::new(),
            my_mats: None,
            mat_lib_filter: String::new(),
            palette: Palette::Create,
            view: ViewKind::Camera,
            director,
            ortho_center: v3(0.0, 0.0, 20.0),
            ortho_width: 180.0,
            view_mem: Default::default(),
            sky_mem: Default::default(),
            paper: Paper::Paper,
            image_mode: ImageMode::Wireframe,
            depth_cue: true,
            wire_shadows: true,
            show_underground: true,
            wire_res: 1,
            interface_min: false,
            toolbar_hidden: false,
            pan_tool: false,
            doc_zoom: 1.0,
            doc_pan: (0.0, 0.0),
            render_size: (640, 400),
            sampling: Sampling::One,
            antialias: true,
            textures_on: true,
            nano_sky_only: false,
            nano: None,
            nano_dirty: true,
            render: None,
            plop_armed: false,
            plop_from: None,
            plop: None,
            render_view: None,
            wire_visible: true,
            thumbs: (0..6).map(|_| None).collect(),
            thumbs_dirty: true,
            icons: HashMap::new(),
            grain_tex: None,
            tray_tex: None,
            paper_tex: None,
            hint: String::new(),
            hint_next: None,
            dragging_object: false,
            rotating_object: false,
            aiming_light: false,
            tools: align::Tools::default(),
            handle_drag: None,
            group_drag: Vec::new(),
            group_pivot: Vec3::ZERO,
            rings_on: false,
            ring_drag: None,
            render_stale: false,
            lab_docsetup: false,
            lab_render_settings: false,
            lab_camera: false,
            camera_snapshot: None,
            lock_aspect: true,
            render_selection: false,
            live: None,
            live_dirty: false,
            pending_save: None,
            toast: None,
            scene_path: None,
            scene_name: "Opening scene".into(),
            scene_modified: false,
            window_title: String::new(),
            import_notes: Vec::new(),
            lab_notes: false,
            lab_library: false,
            lib_index: crate::library::load_index(),
            lib_progress: None,
            lib_tab: crate::library::AssetKind::Object,
            lib_filter: String::new(),
            lib_source: None,
            lib_thumbs: HashMap::new(),
            lib_size: None,
            lab_material: false,
            lab_terrain: false,
            lab_landscape: false,
            landscape_layer: 0,
            landscape_snapshot: None,
            landscape_preview: None,
            landscape_preview_dirty: false,
            lab_water: false,
            lab_particles: false,
            lab_text: false,
            text_error: None,
            text_edit: None,
            lab_scatter: false,
            soft_shadows: 0,
            caustics: 0,
            gi: 0,
            gi_path: false,
            path_settings: Default::default(),
            denoise: false,
            denoise_strength: 0.5,
            keep_noisy: false,
            progressive: false,
            adaptive: false,
            motion_blur: 0,
            shutter: 0.5,
            lab_my_objects: false,
            my_obj_name: String::new(),
            my_obj_list: Vec::new(),
            my_obj_thumbs: Default::default(),
            my_obj_rename: None,
            lab_tree: false,
            lab_rock: false,
            lab_grass: false,
            grass_preview: None,
            grass_preview_dirty: false,
            scatter_as_one: true,
            scatter_brush: 0,
            scatter_brush_size: 0.06,
            scatter_brush_strength: 0.5,
            scatter_layer: None,
            scatter_dab: None,
            scatter_heights: None,
            rock_preview: None,
            rock_preview_dirty: false,
            tree_preview: None,
            tree_preview_dirty: false,
            shape_lab: None,
            shape_preview: None,
            shape_preview_dirty: false,
            shape_edit: Default::default(),
            scatter: Default::default(),
            scatter_onto: None,
            scatter_sources: Vec::new(),
            last_scatter: None,
            water_preview: None,
            water_preview_dirty: true,
            particle_preview: None,
            particle_preview_dirty: true,
            lab_attributes: false,
            lab_sky: false,
            moon_offer: false,
            lab_list: false,
            lab_snapshot: None,
            mat_preview: None,
            mat_preview_dirty: true,
            mat_preview_on_shape: false,
            mat_thumbs: HashMap::new(),
            terrain_preview: None,
            terrain_preview_dirty: true,
            hf_tex: None,
            hf_rev: 0,
            terrain_show: None,
            terrain_style: crate::engine::terrain::TerrainStyle::Mountains,
            terrain_falloff: crate::engine::terrain::Falloff::Automatic,
            terrain_rain: 1.0,
            terrain_res: 128,
            brush_size: 10.0,
            brush_strength: 0.5,
            created: 0,
            status: String::new(),
            screenshot,
            frames: 0,
            shot_sent: false,
            shot_done: Arc::new(AtomicBool::new(false)),
            start: std::time::Instant::now(),
            anim: Default::default(),
        };
        app.load_art(&cc.egui_ctx);
        // whether the timeline was detached last time, and where its window was (not in
        // screenshot mode, whose pictures should not depend on it)
        if app.screenshot.is_none() {
            let (detached, win) = timeline_window::WindowState::load();
            app.anim.detached = detached;
            app.anim.win = win;
            app.toolbar_hidden = load_interface().toolbar_hidden;
        }
        app.history.reset(&app.scene);
        // like Bryce, the document opens in wireframe; the nano preview shows the render
        let plain_start = open.is_none() && app.screenshot.is_none();
        app.open_state(open.as_deref());
        if plain_start {
            app.reopen_last_scene();
        }
        app
    }

    /// At start: open the scene opened or saved last, if it is still there and still opens;
    /// otherwise the opening scene stays.
    fn reopen_last_scene(&mut self) {
        let Some(path) = crate::library::recent_scenes().into_iter().next() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !path.is_file() {
            self.notify(format!("The last scene, {name}, is no longer there: showing the opening scene"), None);
            return;
        }
        match crate::engine::scene_file::load(&path) {
            Ok((scene, doc)) => self.loaded_native(scene, doc, &path, name),
            Err(e) => self.notify(format!("Could not open the last scene, {name} ({e}): showing the opening scene"), None),
        }
    }

    /// File > Open Recent.
    fn recent_menu(&mut self, ui: &mut egui::Ui) {
        let list = crate::library::recent_scenes();
        if list.is_empty() {
            ui.label(RichText::new("No scenes yet: they appear here once opened or saved").small().color(TEXT_DIM));
            return;
        }
        for path in &list {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string());
            let there = path.is_file();
            let r = ui.add_enabled(there, egui::Button::new(name)).on_hover_text(path.display().to_string()).on_disabled_hover_text(format!("No longer there: {}", path.display()));
            if r.clicked() {
                ui.close();
                if self.confirm_discard() {
                    self.open_path(path);
                }
            }
        }
        ui.separator();
        if list.iter().any(|p| !p.is_file()) && ui.button("Remove Missing Scenes").clicked() {
            for p in list.iter().filter(|p| !p.is_file()) {
                crate::library::forget_scene(p);
            }
        }
        if ui.button("Clear List").clicked() {
            crate::library::clear_recent();
            ui.close();
        }
    }

    /// Start with a palette, view or lab open (used for screenshots of each part).
    fn open_state(&mut self, open: Option<&str>) {
        let find = |s: &Self, name: &str| s.scene.objects.iter().position(|o| o.name == name);
        match open {
            Some("edit") => {
                self.palette = Palette::Edit;
                self.selected = find(self, "Chrome sphere");
            }
            Some("skyfog") => self.palette = Palette::SkyFog,
            Some("sky-tracks") => {
                // a dusk keyed on the sky: the dome and horizon darken over five seconds
                use crate::engine::animation::set_key;
                use crate::engine::track::{sky_keys_mut, SkyProp, Values};
                let a = &mut self.scene.animation;
                set_key(sky_keys_mut(&mut a.sky, SkyProp::DomeColor), 0.0, Values(vec![0.07, 0.0, 0.2]));
                set_key(sky_keys_mut(&mut a.sky, SkyProp::DomeColor), 5.0, Values(vec![0.0, 0.0, 0.02]));
                set_key(sky_keys_mut(&mut a.sky, SkyProp::HorizonColor), 0.0, Values(vec![1.0, 0.24, 0.55]));
                set_key(sky_keys_mut(&mut a.sky, SkyProp::HorizonColor), 5.0, Values(vec![0.3, 0.05, 0.3]));
                self.anim.shown = true;
                self.anim.expanded = true;
                self.set_time(2.5);
                self.lab_sky = true;
            }
            Some("loop") => {
                if let Some(i) = find(self, "Neon ring") {
                    self.selected = Some(i);
                    self.selection = vec![i];
                }
                self.open_make_loop();
            }
            Some("tracks") | Some("tracks-timeline") => {
                // a neon ring whose glow and glow colour are keyed, its rows open on the timeline
                use crate::engine::animation::set_key;
                use crate::engine::track::{keys_mut, Prop, Values};
                if let Some(i) = find(self, "Neon ring") {
                    let o = &mut self.scene.objects[i];
                    for (t, g, c) in [(0.0, 1.1, [0.15, 0.85, 1.0]), (2.5, 2.4, [1.0, 0.3, 0.85]), (5.0, 1.1, [0.15, 0.85, 1.0])] {
                        set_key(keys_mut(o, Prop::Glow), t, Values(vec![g]));
                        set_key(keys_mut(o, Prop::GlowColor), t, Values(c.to_vec()));
                    }
                    self.selected = Some(i);
                    self.selection = vec![i];
                    self.anim.shown = true;
                    self.anim.expanded = true;
                    self.set_time(2.5);
                    if open == Some("tracks") {
                        self.open_lab_material();
                    }
                }
            }
            Some("rings") => {
                self.selected = find(self, "Chrome sphere");
                self.rings_on = true;
            }
            Some("material") => {
                self.selected = find(self, "Chrome sphere");
                self.open_lab_material();
            }
            Some("terrain") => {
                self.selected = find(self, "Mountains west");
                self.open_lab_terrain();
            }
            Some("attributes") => {
                self.selected = find(self, "Neon ring");
                self.open_lab_attributes();
            }
            Some("sky") => self.lab_sky = true,
            Some("rendered") => {
                self.selected = find(self, "Mountains west");
                self.start_render(false);
            }
            Some("moved") => {
                // render, then move the camera in the rendered view: the live preview follows
                self.start_render(false);
                self.move_camera(-60.0, 10.0, 0.0);
                self.changed();
            }
            Some("toast") => {
                self.start_render(false);
                self.notify("Saved 640 x 400 image to C:\\Users\\you\\Pictures\\render.png".into(), Some(std::path::PathBuf::from("render.png")));
            }
            Some("timeline") => {
                // the chrome sphere flies across, the camera rises: keys at 0, 2.5 and 5 s
                use crate::engine::animation::{set_key, CameraPose};
                self.selected = find(self, "Chrome sphere");
                if let Some(i) = self.selected {
                    let mut t = self.scene.objects[i].transform.clone();
                    set_key(&mut self.scene.objects[i].keys, 0.0, t.clone());
                    t.position = t.position + v3(-10.0, 6.0, 4.0);
                    set_key(&mut self.scene.objects[i].keys, 2.5, t.clone());
                    t.position = t.position + v3(-8.0, -6.0, 6.0);
                    set_key(&mut self.scene.objects[i].keys, 5.0, t);
                }
                let mut c = self.scene.camera.clone();
                set_key(&mut self.scene.animation.camera, 0.0, CameraPose::of(&c));
                c.position.y += 8.0;
                set_key(&mut self.scene.animation.camera, 5.0, CameraPose::of(&c));
                self.anim.shown = true;
                self.set_time(1.25);
                if std::env::var("VF_ANIM_VIEW").is_ok() {
                    self.view = ViewKind::Director;
                }
                self.anim.window = std::env::var("VF_ANIM_WINDOW").is_ok();
            }
            Some("pathlab") => {
                // the chrome sphere circles on a path, the camera flies over
                use crate::engine::path::{Facing, Follow, MotionPath};
                self.selected = find(self, "Chrome sphere");
                if let Some(i) = self.selected {
                    let at = self.scene.objects[i].transform.position;
                    let mut p = MotionPath::preset("Circle", at, 14.0).unwrap();
                    p.id = 1;
                    let mut f = MotionPath::preset("Fly-over", v3(0.0, 2.0, 10.0), 40.0).unwrap();
                    f.id = 2;
                    self.scene.animation.paths = vec![p, f];
                    let a = self.scene.animation.clone();
                    crate::engine::animation::attach_object(&a, &mut self.scene.objects[i], Follow { path: 1, end: 5.0, speed: Some(12.0), ..Follow::default() });
                    crate::engine::animation::attach_camera(&mut self.scene, Follow { path: 2, end: 5.0, facing: Facing::TurnTilt, look_at: Some("Chrome sphere".into()), ..Follow::default() });
                }
                self.open_path_lab();
                self.set_time(1.5);
                if std::env::var("VF_ANIM_VIEW").is_ok() {
                    self.view = ViewKind::Director;
                    self.anim.lab.open = false;
                    self.anim.lab.picked = true;
                }
            }
            Some("metaball-lab") => self.add_blob(),
            Some("lathe-lab") => self.add_lathe(),
            Some("sweep-lab") => self.add_sweep(),
            Some("deleted") => {
                self.selected = find(self, "Chrome sphere");
                if let Some(i) = self.selected {
                    let name = self.scene.objects[i].name.clone();
                    self.delete_selected();
                    self.notify(format!("Deleted \"{name}\""), None);
                }
            }
            Some("ctrlselect") => {
                if let Some(h) = find(self, "Chrome sphere") {
                    let set = self.touching(h);
                    let names: Vec<String> = set.iter().map(|i| self.scene.objects[*i].name.clone()).collect();
                    self.selection = set;
                    self.selected = Some(h);
                    self.notify(format!("Ctrl+click selected: {}", names.join(", ")), None);
                }
            }
            Some("ctrlisland") => {
                if let Some(h) = find(self, "Mountains west") {
                    let set = self.touching(h);
                    let names: Vec<String> = set.iter().map(|i| self.scene.objects[*i].name.clone()).collect();
                    self.selection = set;
                    self.selected = Some(h);
                    self.notify(format!("Ctrl+click selected: {}", names.join(", ")), None);
                }
            }
            Some("shiftselect") => {
                self.selection = ["Chrome sphere", "Neon ring", "Chrome pyramid"].iter().filter_map(|n| find(self, n)).collect();
                self.selected = self.selection.last().copied();
            }
            Some("undotest") => {
                // delete two objects, undo both, redo one: the sphere stays, the ring is gone
                for name in ["Chrome sphere", "Neon ring"] {
                    self.selected = find(self, name);
                    self.delete_selected();
                    self.history_commit_now();
                }
                self.undo();
                self.undo();
                self.redo();
            }
            Some("rotate") => {
                // import the example TV, spin it 40 degrees and look at it from close by
                self.import_model(std::path::Path::new("examples/retro-tv/retro_tv.obj"));
                self.rotate_selected(1, 40.0);
                if let Some(i) = self.selected {
                    let p = self.scene.objects[i].transform.position;
                    self.scene.camera.position = p + v3(-6.0, 6.0, -16.0);
                    self.scene.camera.look_at(p);
                }
                self.lab_notes = false;
            }
            Some("tvmat") => {
                self.import_model(std::path::Path::new("examples/retro-tv/retro_tv.obj"));
                self.open_lab_material();
                self.mat_part = 2;
                self.mat_preview_dirty = true;
            }
            Some("sunselect") => {
                self.selection = self.scene.objects.iter().enumerate().filter(|(_, o)| o.name.starts_with("Sun")).map(|(i, _)| i).collect();
                self.selected = find(self, "Sun");
            }
            Some("matbryce") => {
                self.selected = find(self, "Chrome sphere");
                self.mat_lib_tab = true;
                self.open_lab_material();
            }
                        Some("library") => {
                self.lab_library = true;
                self.lib_size = Some(crate::library::library_size());
            }
            Some("library-materials") => {
                self.lab_library = true;
                self.lib_tab = crate::library::AssetKind::Material;
                self.lib_size = Some(crate::library::library_size());
            }
            Some("addpreset") => {
                let first = self.lib_index.as_ref().and_then(|ix| ix.assets.iter().find(|a| a.kind == crate::library::AssetKind::Object && a.source.starts_with("Mountains west")).cloned());
                if let Some(a) = first {
                    if let Ok(objs) = crate::library::load_objects(&a.id) {
                        self.add_preset_objects(objs, &a.name);
                    }
                }
                self.start_render(false);
            }
                        Some(p) if std::path::Path::new(p).is_file() => {
                self.open_path(std::path::Path::new(p));
                self.shot_setup();
            }
            Some("docsetup") => {
                self.render_size = (1920, 1080);
                self.lab_docsetup = true;
            }
            Some("wire") => {
                self.image_mode = ImageMode::Wireframe;
                self.selected = find(self, "Stone pyramid");
            }
            Some("top") => {
                self.view = ViewKind::Top;
                self.image_mode = ImageMode::Wireframe;
                self.selected = find(self, "Mirror ball");
            }
            Some(s) if s.starts_with("tut") && self.tutorial_state(s) => {}
            _ => {}
        }
    }

    /// For screenshots of an opened scene (a development aid): VF_SHOT lists what to show,
    /// joined by "|": director, eye=x,y,z and at=x,y,z (the director's camera), time=seconds,
    /// select=object name, pathlab, path=index, picked, render, both, window.
    fn shot_setup(&mut self) {
        let Ok(spec) = std::env::var("VF_SHOT") else { return };
        let vec = |t: &str| -> Option<Vec3> {
            let v: Vec<f64> = t.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (v.len() == 3).then(|| v3(v[0], v[1], v[2]))
        };
        for item in spec.split('|') {
            let (k, v) = item.split_once('=').unwrap_or((item, ""));
            match k {
                "director" => self.view = ViewKind::Director,
                "notoolbar" => self.toolbar_hidden = true,
                "eye" => {
                    if let Some(p) = vec(v) {
                        self.director.position = p;
                    }
                }
                "at" => {
                    if let Some(p) = vec(v) {
                        self.director.look_at(p);
                    }
                }
                "time" => {
                    if let Ok(t) = v.parse() {
                        self.set_time(t);
                    }
                }
                "select" => {
                    self.selected = self.scene.objects.iter().position(|o| o.name == v);
                    self.selection = self.selected.into_iter().collect();
                }
                "pathlab" => self.open_path_lab(),
                "path" => self.anim.lab.path = v.parse().unwrap_or(0),
                "picked" => self.anim.lab.picked = true,
                "render" => self.start_render(false),
                "both" => self.image_mode = ImageMode::Both,
                "window" => self.anim.window = true,
                _ => {}
            }
        }
        self.toast = None;
    }

    fn load_art(&mut self, ctx: &egui::Context) {
        self.grain_tex = Some(ctx.load_texture("grain", art::grain(128, 0.5, 0.5), egui::TextureOptions::LINEAR_REPEAT));
        self.tray_tex = Some(ctx.load_texture("tray", art::view_tray(220, 128), egui::TextureOptions::LINEAR));
        // the Create icons, rendered with our own engine, side by side
        use rayon::prelude::*;
        let kinds: Vec<&'static str> = presets::CREATE_KINDS.into_iter().chain(["Model"]).collect();
        let images: Vec<_> = kinds.par_iter().map(|kind| art::create_icon(kind, 80, 72)).collect();
        for (kind, img) in kinds.into_iter().zip(images) {
            if let Some(img) = img {
                self.icons.insert(kind, ctx.load_texture(format!("icon-{kind}"), img, egui::TextureOptions::LINEAR));
            }
        }
    }

    /// Show `text` in the Control palette's hint line and as a tooltip on the control.
    fn hint(&mut self, resp: &egui::Response, text: &str) {
        if resp.hovered() || resp.dragged() {
            self.hint_next = Some(text.to_string());
        }
        if !resp.dragged() {
            let _ = resp.clone().on_hover_text(text);
        }
    }

    /// Something in the scene changed: refresh previews and show the wireframe again.
    fn changed(&mut self) {
        self.scene_modified = true;
        self.history.pending = true;
        self.nano_dirty = true;
        self.wire_visible = true;
        self.mat_preview_dirty = true;
        if self.render.is_some() {
            self.render_stale = true;
            self.live_dirty = true;
        }
        // a plop render shows the scene as it was: let it go
        if let Some((j, ..)) = self.plop.take() {
            j.cancel();
        }
    }

    /// Remove the plop render from the document (stopping it if it is still rendering).
    fn clear_plop(&mut self) {
        if let Some((j, ..)) = self.plop.take() {
            j.cancel();
        }
    }

    /// Render just `part` of the picture (0..1 picture coordinates), at the output size.
    fn start_plop(&mut self, part: Rect) {
        if let Some((j, ..)) = self.plop.take() {
            j.cancel();
        }
        let (w, h) = self.render_size;
        let px = |f: f32, n: u32| ((f.clamp(0.0, 1.0) * n as f32).round() as u32).min(n);
        let region = (px(part.min.x, w), px(part.min.y, h), px(part.max.x, w), px(part.max.y, h));
        if region.2 <= region.0 + 1 || region.3 <= region.1 + 1 {
            return;
        }
        let settings = RenderSettings { width: w, height: h, sampling: self.sampling, antialias: self.antialias, soft_shadows: self.soft_shadows, caustics: self.caustics, gi: self.gi, progressive: self.progressive, adaptive: self.adaptive, path: self.gi_path.then_some(self.path_settings), denoise: if self.denoise { self.denoise_strength } else { 0.0 }, keep_noisy: self.denoise && self.keep_noisy, pass_offset: 0 };
        let fb = crate::engine::render::spawn_region(Arc::new(self.render_scene()), settings, region);
        self.plop = Some((Job::new(fb), part, self.view, self.render_size));
        self.status = format!("Plop render: {} x {} of the {w} x {h} picture", region.2 - region.0, region.3 - region.1);
    }

    fn sky_changed(&mut self) {
        self.changed();
        self.thumbs_dirty = true;
    }

    // ---------- cameras ----------

    /// Open the Camera Settings window, looking through the camera it edits.
    pub(super) fn open_camera_settings(&mut self) {
        if !self.lab_camera {
            self.camera_snapshot = Some(self.scene.camera.clone());
        }
        self.lab_camera = true;
        if self.view != ViewKind::Camera {
            self.view = ViewKind::Camera;
            self.changed();
        }
    }

    /// Switch the camera's lens (projection), with a fitting field of view.
    fn set_lens(&mut self, p: Projection) {
        let before = self.scene.camera.projection;
        if before != p {
            self.scene.camera.projection = p;
            lens_defaults(&mut self.scene.camera, before);
            self.changed();
        }
    }

    fn view_camera(&self) -> Camera {
        let mut c = match self.view {
            ViewKind::Camera => self.scene.camera.clone(),
            ViewKind::Director => self.director.clone(),
            v => {
                let mut c = Camera::default();
                c.projection = Projection::Orthographic;
                c.ortho_width = self.ortho_width;
                let far = 2000.0;
                let (off, rot) = match v {
                    ViewKind::Top => (v3(0.0, far, 0.0), v3(90.0, 0.0, 0.0)),
                    ViewKind::Bottom => (v3(0.0, -far, 0.0), v3(-90.0, 0.0, 0.0)),
                    ViewKind::Left => (v3(-far, 0.0, 0.0), v3(0.0, 90.0, 0.0)),
                    ViewKind::Right => (v3(far, 0.0, 0.0), v3(0.0, -90.0, 0.0)),
                    ViewKind::Back => (v3(0.0, 0.0, far), v3(0.0, 180.0, 0.0)),
                    _ => (v3(0.0, 0.0, -far), v3(0.0, 0.0, 0.0)),
                };
                c.position = self.ortho_center + off;
                c.rotation = rot;
                c
            }
        };
        c.zoom = (c.zoom.0 * self.doc_zoom, c.zoom.1 * self.doc_zoom);
        c.pan = (c.pan.0 + self.doc_pan.0, c.pan.1 + self.doc_pan.1);
        c
    }

    fn controlled_camera(&mut self) -> Option<&mut Camera> {
        match self.view {
            ViewKind::Camera => Some(&mut self.scene.camera),
            ViewKind::Director => Some(&mut self.director),
            _ => None,
        }
    }

    fn render_scene(&self) -> Scene {
        (self.scene_maker())(self.anim.time)
    }

    /// What renders the document's view of the scene at any moment: keyed things where they
    /// are then, drifting clouds and rolling waves, through the document's camera (for motion
    /// blur, which renders several moments).
    fn scene_maker(&self) -> impl Fn(f64) -> Scene + Send + Sync + 'static {
        let base = self.scene.clone();
        let through_scene_camera = self.view == ViewKind::Camera;
        let view_cam = self.view_camera();
        let (zoom, pan) = (self.doc_zoom, self.doc_pan);
        let ortho = self.view.ortho();
        let textures = self.textures_on;
        move |t| {
            let mut s = base.clone();
            crate::engine::animation::apply_keys(&mut s, t);
            if through_scene_camera {
                s.camera.zoom = (s.camera.zoom.0 * zoom, s.camera.zoom.1 * zoom);
                s.camera.pan = (s.camera.pan.0 + pan.0, s.camera.pan.1 + pan.1);
            } else {
                s.camera = view_cam.clone();
            }
            if ortho {
                // flat views sit 2000 units out; start haze where the scene begins
                s.sky.haze_start += 1800.0;
            }
            if !textures {
                for o in &mut s.objects {
                    o.material.texture = None;
                }
            }
            crate::engine::animation::apply_time(&mut s, t);
            s
        }
    }

    // ---------- rendering ----------

    fn start_render(&mut self, clear: bool) {
        self.anim_stop_playing();
        if let Some(j) = &self.render {
            j.cancel();
            if clear {
                self.render = None;
            }
        }
        let (w, h) = self.render_size;
        let settings = RenderSettings { width: w, height: h, sampling: self.sampling, antialias: self.antialias, soft_shadows: self.soft_shadows, caustics: self.caustics, gi: self.gi, progressive: self.progressive, adaptive: self.adaptive, path: self.gi_path.then_some(self.path_settings), denoise: if self.denoise { self.denoise_strength } else { 0.0 }, keep_noisy: self.denoise && self.keep_noisy, pass_offset: 0 };
        let fb = if self.motion_blur > 0 {
            // several moments over the open shutter, averaged
            let fb = Arc::new(Framebuffer::new(w, h));
            let (fb2, make) = (fb.clone(), self.scene_maker());
            let (t, open, n) = (self.anim.time, self.shutter / self.scene.animation.fps.max(1.0), self.motion_blur);
            std::thread::spawn(move || crate::engine::animation::render_blurred(&make, t, open, n, settings, &fb2));
            fb
        } else {
            crate::engine::render::spawn(Arc::new(self.render_scene()), settings)
        };
        // keep the old picture visible until the new one has its first pass
        let old = self.render.take();
        let mut job = Job::new(fb);
        if let Some(o) = old {
            job.tex = o.tex;
        }
        self.render = Some(job);
        if let Some(l) = self.live.take() {
            l.cancel();
        }
        self.live_dirty = false;
        self.render_view = Some((self.view, self.render_size));
        self.wire_visible = false;
        self.render_stale = false;
        self.render_selection = false;
        // rendering shows the clean picture; the view switch above the document brings wireframes back
        self.image_mode = ImageMode::Render;
        self.status = format!("Rendering {w} x {h}");
    }

    fn cancel_render(&mut self) {
        if let Some(j) = &self.render {
            j.cancel();
            self.status = "Render cancelled".into();
        }
    }

    /// A progressive render with more passes to come, which "Stop when good enough" can end.
    fn stoppable(&self) -> bool {
        self.render.as_ref().is_some_and(|j| {
            let fb = &j.fb;
            fb.passes.load(Ordering::Relaxed) > 1 && fb.pass.load(Ordering::Relaxed) >= 1 && fb.stage.load(Ordering::Relaxed) != 0 && !fb.stop.load(Ordering::Relaxed)
        })
    }

    /// End a progressive render now, keeping the picture it has (halos and flares are still
    /// added; the anti-aliasing pass is skipped).
    fn stop_render(&mut self) {
        if let Some(j) = &self.render {
            j.fb.stop.store(true, Ordering::Relaxed);
            self.status = "Stopping: keeping the picture as it is".into();
        }
    }

    fn rendering(&self) -> bool {
        self.render.as_ref().is_some_and(|j| !j.fb.finished.load(Ordering::Relaxed))
    }

    fn notify(&mut self, text: String, path: Option<std::path::PathBuf>) {
        self.status = text.clone();
        self.toast = Some((text, std::time::Instant::now(), path));
    }

    /// Save the rendered picture: through a "Save as" window (PNG or JPEG), beside the scene
    /// file, or beside the scene and as the desktop wallpaper. While a render is still running,
    /// the save happens as soon as it finishes.
    fn save_picture(&mut self, kind: PictureSave) {
        let Some(j) = &self.render else {
            self.notify("Nothing to save yet: press Render first.".into(), None);
            return;
        };
        if !j.fb.finished.load(Ordering::Relaxed) {
            self.pending_save = Some(kind);
            self.notify("The image will be saved as soon as the render finishes.".into(), None);
            return;
        }
        let fb = j.fb.clone();
        let pictures = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(|h| std::path::PathBuf::from(h).join("Pictures")).ok();
        let path = match kind {
            PictureSave::Ask => {
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Save rendered image")
                    .set_file_name(format!("render-{}x{}-{stamp}.png", fb.width, fb.height))
                    .add_filter("PNG image", &["png"])
                    .add_filter("JPEG image", &["jpg", "jpeg"]);
                if let Some(p) = pictures.filter(|p| p.is_dir()) {
                    dialog = dialog.set_directory(p);
                }
                let Some(mut path) = dialog.save_file() else {
                    self.notify("Save cancelled.".into(), None);
                    return;
                };
                if path.extension().is_none() {
                    path.set_extension("png");
                }
                path
            }
            PictureSave::Beside | PictureSave::Wallpaper => {
                let beside = picture_beside(self.scene_path.as_deref(), fb.width, fb.height);
                // a wallpaper of an unsaved scene goes to the Pictures folder instead
                let fallback = || (kind == PictureSave::Wallpaper).then(|| pictures.as_deref().map(|d| d.join("Vista Forge").join(picture_name(&self.scene_name, fb.width, fb.height)))).flatten();
                let Some(p) = beside.or_else(fallback) else {
                    self.notify("Save the scene first: the picture goes beside it.".into(), None);
                    return;
                };
                if let Some(dir) = p.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                p
            }
        };
        let jpeg = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
        let write = |path: &std::path::Path, rgba: &[u8]| {
            if jpeg {
                let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                image::save_buffer(path, &rgb, fb.width, fb.height, image::ColorType::Rgb8)
            } else {
                image::save_buffer(path, rgba, fb.width, fb.height, image::ColorType::Rgba8)
            }
        };
        let mut result = write(&path, &fb.to_rgba8());
        // the picture before denoising, beside it
        if let (Ok(()), Some(noisy)) = (&result, fb.noisy_rgba8()) {
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let ext = path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "png".into());
            result = write(&path.with_file_name(format!("{stem}-noisy.{ext}")), &noisy);
        }
        if let Err(e) = result {
            self.notify(format!("Could not save the image: {e}"), None);
            return;
        }
        if kind == PictureSave::Wallpaper {
            match crate::wallpaper::set(&path) {
                Ok(()) => self.notify(format!("Saved {} and set it as the wallpaper", path.display()), Some(path)),
                Err(e) => self.notify(format!("Saved {}, but could not set the wallpaper: {e}", path.display()), Some(path)),
            }
        } else {
            self.notify(format!("Saved {} x {} image to {}", fb.width, fb.height, path.display()), Some(path));
        }
    }

    fn poll_jobs(&mut self, ctx: &egui::Context) {
        if self.nano_dirty {
            self.nano_dirty = false;
            if let Some(j) = &self.nano {
                j.cancel();
            }
            let mut s = self.render_scene();
            if self.nano_sky_only {
                s.objects.retain(|o| matches!(o.shape, Shape::Plane));
            }
            let (w, h) = self.render_size;
            let nw = 150u32;
            let nh = ((nw as f64) * h as f64 / w as f64) as u32;
            self.nano = Some(Job::new(art::render_async(s, nw, nh.max(8), false)));
        }
        if let Some(j) = &mut self.nano {
            j.poll(ctx, "nano");
        }
        // live preview of changes while a rendered picture is on screen
        if self.live_dirty && self.image_mode != ImageMode::Wireframe {
            self.live_dirty = false;
            if let Some(j) = &self.live {
                j.cancel();
            }
            let (w, h) = self.render_size;
            let lw = w.min(720);
            let lh = ((lw as f64) * h as f64 / w as f64).round().max(8.0) as u32;
            let mut job = Job::new(art::render_async(self.render_scene(), lw, lh, false));
            // keep showing the previous preview until the new one has drawn something
            if let Some(old) = self.live.take() {
                job.tex = old.tex;
            }
            self.live = Some(job);
        }
        if let Some(j) = &mut self.live {
            j.poll(ctx, "live");
        }
        if self.thumbs_dirty && self.palette == Palette::SkyFog {
            self.thumbs_dirty = false;
            for (i, slot) in self.thumbs.iter_mut().enumerate() {
                if let Some(j) = slot {
                    j.cancel();
                }
                *slot = Some(Job::new(art::render_async(art::sky_thumb_scene(&self.scene.sky, i), 72, 52, false)));
            }
        }
        for (i, slot) in self.thumbs.iter_mut().enumerate() {
            if let Some(j) = slot {
                j.poll(ctx, &format!("thumb{i}"));
            }
        }
        if let Some(j) = &mut self.render {
            let was = j.done;
            j.poll(ctx, "render");
            if j.done && !was {
                let ms = j.fb.millis.load(Ordering::Relaxed);
                let rays = j.fb.rays.load(Ordering::Relaxed);
                if !j.fb.cancel.load(Ordering::Relaxed) {
                    self.status = format!("Rendered in {:.1} s, {:.2} rays per pixel", ms as f64 / 1000.0, rays as f64 / (j.fb.width * j.fb.height) as f64);
                    let (pass, passes) = (j.fb.pass.load(Ordering::Relaxed), j.fb.passes.load(Ordering::Relaxed));
                    if j.fb.stop.load(Ordering::Relaxed) && pass < passes {
                        self.status += &format!(" (stopped in pass {pass} of {passes})");
                    }
                }
            }
        }
        let finished = self.render.as_ref().is_some_and(|j| j.done);
        if let Some(kind) = self.pending_save.filter(|_| finished) {
            self.pending_save = None;
            self.save_picture(kind);
        }
    }
}

fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = Color32::from_rgb(200, 200, 204);
    v.window_fill = Color32::from_rgb(214, 214, 218);
    v.extreme_bg_color = Color32::from_rgb(236, 236, 240);
    v.faint_bg_color = Color32::from_rgb(206, 206, 210);
    v.selection.bg_fill = Color32::from_rgb(150, 170, 230);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(30, 60, 200));
    v.widgets.inactive.bg_fill = Color32::from_rgb(226, 226, 230);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(226, 226, 230);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(244, 244, 248);
    v.window_stroke = Stroke::new(1.0, Color32::from_gray(90));
    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.style_mut_of(egui::Theme::Light, |s| {
        s.spacing.item_spacing = Vec2::new(5.0, 4.0);
        s.spacing.slider_width = 130.0;
    });
}

/// "1920 x 1080 (16:9)"
pub(crate) fn size_label((w, h): (u32, u32)) -> String {
    fn gcd(a: u32, b: u32) -> u32 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let g = gcd(w, h).max(1);
    let (a, b) = (w / g, h / g);
    let ratio = if a <= 32 && b <= 32 { format!("{a}:{b}") } else { format!("{:.2}:1", w as f64 / h as f64) };
    format!("{w} x {h} ({ratio})")
}

pub(crate) fn to_c32(c: Vec3) -> Color32 {
    let c = c.clamp01();
    Color32::from_rgb((c.x * 255.0) as u8, (c.y * 255.0) as u8, (c.z * 255.0) as u8)
}

/// Painted glyph for lights in the Create and Selection palettes.
fn light_glyph(p: &egui::Painter, rect: Rect, kind: &str) {
    let c = rect.center();
    let r = rect.height() * 0.22;
    let col = Color32::from_rgb(255, 222, 140);
    for i in 0..10 {
        let f = i as f32 / 10.0;
        p.circle_filled(c, r * (2.0 - 1.6 * f), Color32::from_rgba_unmultiplied(255, 220, 140, (12.0 + 30.0 * f) as u8));
    }
    match kind {
        "Spotlight" => {
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(0.0, -r * 1.4), c + Vec2::new(r * 1.2, r * 1.2), c + Vec2::new(-r * 1.2, r * 1.2)], col, Stroke::NONE));
        }
        "Square Spotlight" => {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(r * 1.9)), 1.0, col);
        }
        "Parallel Light" => {
            p.add(egui::Shape::ellipse_filled(c, Vec2::new(r * 1.4, r * 0.6), col));
            for k in -1..=1 {
                let x = k as f32 * r * 0.8;
                p.line_segment([c + Vec2::new(x, r * 0.6), c + Vec2::new(x, r * 1.8)], Stroke::new(1.2, col));
            }
        }
        _ => {
            p.circle_filled(c, r, col);
        }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        self.hint_next = None;
        self.sync_selection();
        let grain = self.grain_tex.as_ref().map(|t| t.id());

        // ---------- menu bar ----------
        egui::Panel::top("menubar")
            .frame(egui::Frame::new().fill(Color32::from_rgb(196, 196, 200)).inner_margin(egui::Margin::symmetric(6, 1)))
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| self.menus(ui));
            });

        if !self.interface_min {
            // ---------- left: control palette (full height, like Bryce) ----------
            egui::Panel::left("control")
                .exact_size(150.0)
                .resizable(false)
                .frame(egui::Frame::new())
                .show(ui, |ui| {
                    let rect = ui.max_rect();
                    silver(ui.painter(), rect, grain);
                    egui::ScrollArea::vertical().id_salt("control_scroll").show(ui, |ui| self.control_palette(ui));
                });

            // ---------- right: display palette ----------
            egui::Panel::right("display")
                .exact_size(30.0)
                .resizable(false)
                .frame(egui::Frame::new())
                .show(ui, |ui| {
                    let rect = ui.max_rect();
                    silver(ui.painter(), rect, grain);
                    self.display_palette(ui);
                });

            // ---------- top: palette titles and the active palette ----------
            let band = match self.palette {
                Palette::Create => 84.0,
                Palette::Edit => 104.0,
                Palette::SkyFog => 124.0,
            };
            egui::Panel::top("palettes")
                .exact_size(band)
                .frame(egui::Frame::new())
                .show(ui, |ui| {
                    let rect = ui.max_rect();
                    silver(ui.painter(), rect, grain);
                    gradient(ui.painter(), Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + 26.0)), Color32::from_rgb(128, 128, 134), Color32::from_rgb(168, 168, 174));
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        for (p, name) in [(Palette::Create, "Create"), (Palette::Edit, "Edit"), (Palette::SkyFog, "Sky & Fog")] {
                            let r = title(ui, name, self.palette == p, 17.0);
                            if r.clicked() {
                                self.palette = p;
                            }
                            self.hint(&r, &format!("Flip to {name}"));
                            ui.add_space(6.0);
                        }
                    });
                    egui::ScrollArea::horizontal().id_salt("palette_scroll").show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            match self.palette {
                                Palette::Create => self.create_palette(ui),
                                Palette::Edit => self.edit_palette(ui),
                                Palette::SkyFog => self.skyfog_palette(ui),
                            }
                        });
                    });
                });

            // ---------- bottom: selection palette ----------
            egui::Panel::bottom("selection")
                .exact_size(38.0)
                .frame(egui::Frame::new())
                .show(ui, |ui| {
                    let rect = ui.max_rect();
                    silver(ui.painter(), rect, grain);
                    ui.horizontal_centered(|ui| self.selection_palette(ui));
                });
        }

        // ---------- timeline (only when asked for, or when the scene has keys) ----------
        if self.anim.shown && !self.anim.detached {
            egui::Panel::bottom("timeline")
                .exact_size(self.timeline_height())
                .frame(egui::Frame::new())
                .show(ui, |ui| {
                    let rect = ui.max_rect();
                    silver(ui.painter(), rect, grain);
                    self.timeline(ui);
                });
        }

        // ---------- document window ----------
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(150, 150, 156)).inner_margin(6))
            .show(ui, |ui| self.document(ui));

        self.file_shortcuts(&ctx);
        self.history_tick(&ctx);
        self.labs(&ctx);
        self.anim_tick(&ctx);
        self.notes_window(&ctx);
        if self.lab_library || self.lib_progress.is_some() {
            self.library_lab(&ctx);
        }
        self.poll_jobs(&ctx);
        self.hint = self.hint_next.take().unwrap_or_default();
        ctx.request_repaint();

        // ---------- screenshot mode ----------
        if let Some(path) = self.screenshot.clone() {
            let ready = !self.rendering() && self.nano.as_ref().is_some_and(|j| j.done);
            if !self.shot_sent && self.frames >= 120 && (ready || self.start.elapsed().as_secs() > 60) {
                self.shot_sent = true;
                let flag = self.shot_done.clone();
                ctx.request_screenshot(move |img| {
                    save_shot(&img, &path);
                    flag.store(true, Ordering::Relaxed);
                });
            }

            if self.shot_done.load(Ordering::Relaxed) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl StudioApp {
    fn menus(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("File", |ui| {
            if ui.button("New Scene").clicked() && self.confirm_discard() {
                let mut s = presets::lake_scene();
                s.objects.retain(|o| matches!(o.shape, Shape::Plane) && o.name == "Ground");
                self.replace_scene(s, None, "Untitled".into());
            }
            ui.menu_button("Sample Scenes", |ui| {
                if ui.button("Opening Scene (Synthwave)").clicked() && self.confirm_discard() {
                    self.replace_scene(presets::default_scene(), None, "Opening scene".into());
                }
                if ui.button("Classic Lake Scene").clicked() && self.confirm_discard() {
                    self.replace_scene(presets::lake_scene(), None, "Lake scene".into());
                }
                if ui.button("Desert Portal").on_hover_text("Sunset through a gold ring standing in an oasis").clicked() && self.confirm_discard() {
                    self.replace_scene(presets::desert_portal_scene(), None, "Desert Portal".into());
                }
                if ui.button("Neon Citadel").on_hover_text("Science fiction: a glowing citadel on an alien sea under a ringed planet").clicked() && self.confirm_discard() {
                    self.replace_scene(presets::scifi_scene(), None, "Neon Citadel".into());
                }
                if ui.button("Chrome Chess").on_hover_text("A chrome and crystal chess set on a polished board, under a spotlight through blinds. Turn caustics on to see light focused through the crystal").clicked() && self.confirm_discard() {
                    self.replace_scene(crate::engine::showcase::chess_scene(), None, "Chrome Chess".into());
                }
                if ui.button("Coral Reef").on_hover_text("Under a rippling sea: corals, fish and sharks, with god rays. Turn caustics on for the dancing light on the sand").clicked() && self.confirm_discard() {
                    self.replace_scene(crate::engine::showcase::reef_scene(), None, "Coral Reef".into());
                }
                if ui.button("Dawn above the Spires").on_hover_text("Alpine spires rising out of a sea of clouds at dawn, seen from grassy hills where the cloud pools in the hollows. The grass sways when played. For the finest picture, render with Path traced global illumination and Denoise").clicked() && self.confirm_discard() {
                    self.replace_scene(crate::engine::showcase::spires_scene(), None, "Dawn above the Spires".into());
                }
            });
            ui.separator();
            if ui.add(egui::Button::new("Open Scene...").shortcut_text("Ctrl+O")).clicked() {
                self.open_scene_dialog();
            }
            ui.menu_button("Open Recent", |ui| self.recent_menu(ui));
            if ui.add(egui::Button::new("Save Scene").shortcut_text("Ctrl+S")).clicked() {
                self.save_scene(false);
            }
            if ui.add(egui::Button::new("Save Scene As...").shortcut_text("Ctrl+Shift+S")).clicked() {
                self.save_scene(true);
            }
            ui.separator();
            if ui.button("Import 3D Model (OBJ, glTF, STL)...").on_hover_text("Add a Wavefront OBJ model with its MTL colours and pictures, or a glTF model (.gltf / .glb) with its materials and pictures, or an STL model (3D printing and scans). You can also drop model files on the window. A studio backdrop exported with an OBJ model is left out").clicked() {
                self.import_model_dialog(false);
            }
            if ui.button("Import 3D Model, Keep Everything...").on_hover_text("Import every object in the OBJ file, including a studio floor or backdrop").clicked() {
                self.import_model_dialog(true);
            }
            if ui.button("Add Objects from File (.vfobj)...").on_hover_text("Add objects saved with Save Selected Objects: with their materials, textures and pictures. You can also drop .vfobj files on the window").clicked() {
                self.import_objects_dialog();
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Save Selected Objects (.vfobj)...")).on_hover_text("Save the selected objects to a file, with their materials, textures and pictures inside, to add them to other scenes (any kind: metaballs, lathe and sweep objects, terrains, text, imported models)").on_disabled_hover_text("Select the objects to save first").clicked() {
                self.export_objects_dialog();
            }
            if ui.button("Import Bryce 3D Folder...").on_hover_text("Copy and convert all presets from a Bryce 3D installation into Vista Forge's own library").clicked() {
                self.import_bryce_folder();
            }
            if ui.button("Preset Library...").clicked() {
                self.lab_library = true;
                self.lib_size = Some(crate::library::library_size());
            }
            ui.separator();
            if ui.button("Save Image...").clicked() {
                self.save_picture(PictureSave::Ask);
            }
            if ui.add_enabled(self.scene_path.is_some(), egui::Button::new("Save Image Beside Scene")).on_disabled_hover_text("Save the scene first").clicked() {
                self.save_picture(PictureSave::Beside);
            }
            if ui.button("Save Image and Set as Wallpaper").clicked() {
                self.save_picture(PictureSave::Wallpaper);
            }
            ui.separator();
            if ui.button("Quit").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.menu_button("Edit", |ui| {
            if ui.add_enabled(self.history.can_undo(), egui::Button::new("Undo").shortcut_text("Ctrl+Z")).clicked() {
                self.undo();
            }
            if ui.add_enabled(self.history.can_redo(), egui::Button::new("Redo").shortcut_text("Ctrl+Y")).clicked() {
                self.redo();
            }
            ui.separator();
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Cut").shortcut_text("Ctrl+X")).on_hover_text("Copy the selected objects, then remove them").clicked() {
                self.cut_selected();
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Copy").shortcut_text("Ctrl+C")).on_hover_text("Copy every selected object").clicked() {
                self.copy_selected();
            }
            let paste_tip = if self.clipboard.is_empty() { "Copy objects first".to_string() } else { format!("Add {} again", count_label(self.clipboard.len(), &self.clipboard)) };
            if ui.add_enabled(!self.clipboard.is_empty(), egui::Button::new("Paste").shortcut_text("Ctrl+V")).on_hover_text(&paste_tip).on_disabled_hover_text(&paste_tip).clicked() {
                self.paste();
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Duplicate")).clicked() {
                self.duplicate();
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Delete").shortcut_text("Del")).clicked() {
                self.delete_selected();
            }
            if ui.button("Deselect").clicked() {
                self.selected = None;
            }
        });
        ui.menu_button("Objects", |ui| {
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Object Attributes...")).clicked() {
                self.open_lab_attributes();
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Edit Materials...")).clicked() {
                self.open_lab_material();
            }
            // one entry for the editor that made the selected object, named after its kind
            let editor: Option<(&str, fn(&mut Self))> = if self.selected_has_particles() {
                Some(("Edit Particles...", Self::open_lab_particles))
            } else if self.selected_has_tree() {
                Some(("Edit Tree...", Self::open_lab_tree))
            } else if self.selected_has_rock() {
                Some(("Edit Rock...", Self::open_lab_rock))
            } else if self.selected_has_grass() {
                Some(("Edit Grass...", Self::open_lab_grass))
            } else if self.selected_has_text() {
                Some(("Edit Text...", Self::open_lab_text))
            } else if self.selected_is_blob() {
                Some(("Edit Metaballs...", Self::open_lab_blob))
            } else if self.selected_has_lathe() {
                Some(("Edit Lathe...", Self::open_lab_profile))
            } else if self.selected_has_sweep() {
                Some(("Edit Sweep...", Self::open_lab_profile))
            } else if self.selected_is_terrain() {
                Some(("Edit Terrain...", Self::open_lab_terrain))
            } else if self.selected_is_plane() {
                Some(("Edit Water...", Self::open_lab_water))
            } else {
                None
            };
            let r = ui
                .add_enabled(editor.is_some(), egui::Button::new(editor.map_or("Edit Shape...", |e| e.0)))
                .on_hover_text("Open the editor the selected object was made in")
                .on_disabled_hover_text("Select a tree, rock, grass, 3D text, metaballs, lathe, sweep, terrain, water plane or particle emitter");
            if let (true, Some((_, open))) = (r.clicked(), editor) {
                open(self);
            }
            if ui.button("Object List...").clicked() {
                self.lab_list = true;
            }
            ui.separator();
            ui.menu_button("Add", |ui| {
                if ui.button("Tree...").on_hover_text("Grow a tree in the Tree Lab: oak, pine, birch, willow, bush, dead tree or palm").clicked() {
                    self.add_tree();
                    ui.close();
                }
                if ui.button("Rock...").on_hover_text("Make a rock in the Rock Lab: boulder, slab, pebble or scree").clicked() {
                    self.add_rock();
                    ui.close();
                }
                if ui.button("Grass...").on_hover_text("Make a tuft of grass in the Grass Lab: meadow, short, dry or wildflowers. Scatter it for a meadow").clicked() {
                    self.add_grass();
                    ui.close();
                }
                ui.separator();
                if ui.button("3D Text...").on_hover_text("Solid letters in any font, chrome-faced, in front of the camera").clicked() {
                    self.add_text();
                    ui.close();
                }
                if ui.button("Metaball").on_hover_text("One soft ball that melts into other metaballs it comes near: place a few and move them together").clicked() {
                    self.add_metaball();
                    ui.close();
                }
                if ui.button("Metaballs...").on_hover_text("Soft parts that melt into one another, shaped in the Metaball Lab").clicked() {
                    self.add_blob();
                    ui.close();
                }
                if ui.button("Lathe...").on_hover_text("A profile spun round an axis: vases, goblets, chess pieces").clicked() {
                    self.add_lathe();
                    ui.close();
                }
                if ui.button("Sweep...").on_hover_text("A shape swept along a path: extrusions, rings, springs, horns").clicked() {
                    self.add_sweep();
                    ui.close();
                }
                ui.menu_button("Particles", |ui| {
                    ui.label(RichText::new("Rain, snow, sparks and more, from a box or point in front of the camera").small().color(TEXT_DIM));
                    for name in crate::engine::particles::PRESETS {
                        if ui.button(name).clicked() {
                            self.add_particles(name);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui.button("3D Model (OBJ, glTF, STL)...").clicked() {
                    self.import_model_dialog(false);
                }
                if ui.button("My Objects...").on_hover_text("Your saved objects: save the selection, or add one you saved").clicked() {
                    self.open_my_objects();
                    ui.close();
                }
            });
            ui.separator();
            ui.menu_button("Arrange", |ui| {
                if ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("Land Object"))
                    .on_hover_text("Drop the selected objects straight down onto whatever is below them: the ground, terrain, water or another object. Sunk objects are lifted out")
                    .clicked()
                {
                    self.land_selected();
                }
                ui.menu_button("Alignment", |ui| self.alignment_menu(ui));
                ui.separator();
                if ui
                    .add_enabled(self.selected_all().len() >= 2, egui::Button::new("Group Objects").shortcut_text("Ctrl+G"))
                    .on_hover_text("The selected objects act as one: clicking any of them selects them all, and they move, turn and size together")
                    .on_disabled_hover_text("Select at least two objects (Shift+click adds to the selection)")
                    .clicked()
                {
                    self.group_objects();
                    ui.close();
                }
                let grouped = self.selected_all().iter().any(|&i| self.scene.objects[i].assembly != 0);
                if ui
                    .add_enabled(grouped, egui::Button::new("Ungroup Objects").shortcut_text("Ctrl+Shift+G"))
                    .on_hover_text("The selected groups fall apart into their objects again")
                    .on_disabled_hover_text("Select a group first")
                    .clicked()
                {
                    self.ungroup_objects();
                    ui.close();
                }
            });
            ui.menu_button("Boolean", |ui| self.boolean_menu(ui));
            if ui
                .add_enabled(self.selected.is_some(), egui::Button::new("Scatter on Terrain..."))
                .on_hover_text("Spread copies of the selected object(s) over a terrain or the ground: forests, rocks, flowers")
                .on_disabled_hover_text("Select the object(s) to scatter first")
                .clicked()
            {
                self.open_lab_scatter();
                ui.close();
            }
            ui.separator();
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Save to My Objects...")).on_disabled_hover_text("Select the objects to save first").clicked() {
                self.open_my_objects();
                ui.close();
            }
        });
        ui.menu_button("Sky&Fog", |ui| {
            if ui.button("Edit Sky&Fog...").clicked() {
                self.lab_sky = true;
            }
            ui.separator();
            for (name, sky) in presets::sky_library() {
                if ui.button(name).clicked() {
                    self.scene.sky = sky;
                    self.sky_changed();
                }
            }
        });
        ui.menu_button("Camera", |ui| {
            if ui.button("Camera Settings...").on_hover_text("Exact position and angles, lens, focal length, depth of field").clicked() {
                self.open_camera_settings();
                ui.close();
            }
            ui.separator();
            ui.label(RichText::new("Lens").color(TEXT_DIM));
            for p in [Projection::Perspective, Projection::Fisheye, Projection::Panorama, Projection::Orthographic] {
                if ui.radio(self.scene.camera.projection == p, p.label()).clicked() {
                    self.set_lens(p);
                }
            }
        });
        ui.menu_button("Animation", |ui| {
            if ui.checkbox(&mut self.anim.shown, "Timeline").on_hover_text("The timeline under the document: play, scrub and set keys").changed() {
                ui.close();
            }
            let mut detached = self.anim.detached;
            if ui.checkbox(&mut detached, "Timeline in its own window").on_hover_text("Detach the timeline into a window of its own, to put on another monitor; untick to put it back under the document").changed() {
                self.set_timeline_detached(detached);
                if detached {
                    self.anim.shown = true;
                }
                ui.close();
            }
            if ui.button("Path Lab...").on_hover_text("Draw paths in 3D for objects and the camera to follow").clicked() {
                self.open_path_lab();
                ui.close();
            }
            if ui
                .button("Make Loop...")
                .on_hover_text("Bob, sway, drift, pulse, spin or scroll the selected objects or any of their values, ending exactly where they started: a seamless loop")
                .clicked()
            {
                self.open_make_loop();
                ui.close();
            }
            if ui.button("Render Animation...").on_hover_text("Render the frames to PNG pictures, an animated GIF and an MP4 video").clicked() {
                self.anim.window = true;
                ui.close();
            }
            ui.separator();
            ui.label(RichText::new("With the timeline open, move to a time and move objects,\nthe camera or the sun: Auto-key records it there.").small().color(TEXT_DIM));
        });
        ui.menu_button("Render", |ui| {
            if ui.button("Render").clicked() {
                self.start_render(false);
            }
            if ui.button("Clear and Render").clicked() {
                self.start_render(true);
            }
            if ui.button("Cancel Render").clicked() {
                self.cancel_render();
            }
            if ui.add_enabled(self.stoppable(), egui::Button::new("Stop When Good Enough")).on_hover_text("End a progressive render now and keep the picture as it is").clicked() {
                self.stop_render();
            }
            ui.separator();
            if ui.button(format!("Document Setup ({})...", size_label(self.render_size))).on_hover_text("Output resolution and aspect ratio").clicked() {
                self.lab_docsetup = true;
                ui.close();
            }
            if ui.button("Camera Settings...").on_hover_text(format!("Lens: {}", self.scene.camera.projection.label())).clicked() {
                self.open_camera_settings();
                ui.close();
            }
            ui.separator();
            ui.menu_button("Quality", |ui| self.opt_quality(ui));
            ui.menu_button("Lighting", |ui| self.opt_lighting(ui));
            ui.menu_button("Progressive & Denoise", |ui| self.opt_passes(ui));
            ui.menu_button("Motion Blur", |ui| self.opt_motion(ui));
            ui.menu_button("Glow & Flare", |ui| self.opt_effects(ui));
            ui.separator();
            if ui.button("Render Settings...").on_hover_text("Every render setting in one window").clicked() {
                self.lab_render_settings = true;
                ui.close();
            }
        });
        ui.menu_button("Help", |ui| {
            ui.label("Vista Forge: a ray-traced landscape studio.");
            ui.label("Drag the trackball and the camera crosses to move the view,");
            ui.label("click the Render ball to render, click objects to select them.");
            ui.label("Booleans: select objects, then Objects > Boolean.");
            ui.label("The full user manual is MANUAL.md in the Vista Forge source folder.");
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(&self.status).color(TEXT_DIM).small());
        });
    }

    /// Every render setting at once, for the Render Settings window: output, lens and quality on the
    /// left; light, passes, motion blur and effects on the right.
    pub(super) fn render_options(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(340.0);
                ui.label(RichText::new(format!("Output: {}", size_label(self.render_size))).color(TEXT_DIM));
                if ui.button("Document Setup (resolution & aspect)...").clicked() {
                    self.lab_docsetup = true;
                    if egui::containers::menu::is_in_menu(ui) {
                        ui.close(); // the ▾ popup; in the window this would fold the window away
                    }
                }
                ui.label(RichText::new(format!("Lens: {}", self.scene.camera.projection.label())).color(TEXT_DIM));
                if ui.button("Camera Settings...").clicked() {
                    self.open_camera_settings();
                    if egui::containers::menu::is_in_menu(ui) {
                        ui.close(); // the ▾ popup; in the window this would fold the window away
                    }
                }
                ui.separator();
                self.opt_quality(ui);
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(340.0);
                self.opt_lighting(ui);
                ui.separator();
                self.opt_passes(ui);
                ui.separator();
                self.opt_motion(ui);
                ui.separator();
                self.opt_effects(ui);
            });
        });
    }

    /// Rays per pixel, anti-aliasing, soft shadows, caustics, textures and ray depth.
    fn opt_quality(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.gi_path, |ui| {
            ui.label(RichText::new("Rays per pixel").color(TEXT_DIM));
            for s in [Sampling::One, Sampling::Grid(2), Sampling::Six, Sampling::Grid(3), Sampling::Jittered(3), Sampling::Grid(4)] {
                if ui.radio(self.sampling == s, s.label()).clicked() {
                    self.sampling = s;
                }
            }
        })
        .response
        .on_disabled_hover_text("Path tracing takes its samples per pixel from its own setting, under Lighting");
        let path = self.gi_path;
        let paths_do_it = "Path traced global illumination makes this with its own samples";
        ui.add_enabled_ui(!path, |ui| {
            ui.checkbox(&mut self.antialias, "Anti-aliasing");
        })
        .response
        .on_disabled_hover_text(paths_do_it);
        // radio buttons, not a dropdown: a dropdown inside this menu would close the menu
        ui.add_enabled_ui(!path, |ui| {
            ui.label(RichText::new("Soft shadows").color(TEXT_DIM))
                .on_hover_text("Shadow edges blur with the size of the light or the sun (Sky & Fog sun size). More rays give smoother edges and take longer.");
            ui.horizontal(|ui| {
                for n in [0u32, 4, 8, 16] {
                    let label = if n == 0 { "Off".to_string() } else { format!("{n} rays") };
                    if ui.radio(self.soft_shadows == n, label).clicked() {
                        self.soft_shadows = n;
                    }
                }
            });
        })
        .response
        .on_disabled_hover_text(paths_do_it);
        // caustics work with both kinds of global illumination: path tracing cannot find them
        // itself, so it takes them from the same photons
        ui.label(RichText::new("Caustics").color(TEXT_DIM))
            .on_hover_text("Light focused by glass, water and mirrors: the bright spot under a glass ball, rippling light on a pool floor, rainbows from crystal. Higher settings send more light and take longer. Works with path tracing too.");
        ui.horizontal(|ui| {
            for (n, label) in crate::engine::caustics::LEVELS.iter().enumerate() {
                if ui.radio(self.caustics == n as u32, *label).clicked() {
                    self.caustics = n as u32;
                }
            }
        });
        if ui.checkbox(&mut self.textures_on, "Textures on").changed() {
            self.changed();
        }
        let mut d = self.scene.max_depth as f64;
        if ui.add(egui::Slider::new(&mut d, 1.0..=12.0).step_by(1.0).text("Ray depth")).changed() {
            self.scene.max_depth = d as u32;
            self.changed();
        }
    }

    /// Global illumination: off, classic or path traced, with their settings.
    fn opt_lighting(&mut self, ui: &mut egui::Ui) {
        let path = self.gi_path;
        ui.label(RichText::new("Global illumination").color(TEXT_DIM))
            .on_hover_text("Light bounces between surfaces: colour bleeds from one onto the next, corners and creases darken, shadows fill with light from the sky and the lit ground, instead of a flat ambient light. Much slower.");
        ui.horizontal(|ui| {
            if ui.radio(!path && self.gi == 0, "Off").clicked() {
                (self.gi, self.gi_path) = (0, false);
            }
            if ui.radio(!path && self.gi > 0, "Classic").on_hover_text("Rays gathered over the sky and the surfaces round each point the camera sees: the look of Bryce's renders, with up to two bounces").clicked() {
                (self.gi, self.gi_path) = (self.gi.max(2), false);
            }
            if ui.radio(path, "Path traced").on_hover_text("Each sample follows one path of light, bouncing as the materials decide: light bounces any number of times, glossy surfaces reflect their surroundings, and soft shadows, depth of field and smooth edges come from the same samples. Noisy at first; more samples make it smoother").clicked() {
                self.gi_path = true;
            }
        });
        if !self.gi_path && self.gi > 0 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Quality").color(TEXT_DIM));
                for (n, label) in crate::engine::render::GI_NAMES.iter().enumerate().skip(1) {
                    if ui.radio(self.gi == n as u32, *label).clicked() {
                        self.gi = n as u32;
                    }
                }
            });
        }
        if self.gi_path {
            let p = &mut self.path_settings;
            let mut samples = p.samples as f64;
            if ui.add(egui::Slider::new(&mut samples, 1.0..=4096.0).logarithmic(true).text("Samples per pixel")).on_hover_text("One path per sample, one pass each: twice the samples, a bit less than half the noise, twice the time").changed() {
                p.samples = samples.round() as u32;
            }
            let mut bounces = p.bounces as f64;
            if ui.add(egui::Slider::new(&mut bounces, 1.0..=32.0).step_by(1.0).fixed_decimals(0).text("Max bounces")).on_hover_text("The most surfaces a path meets. Rooms lit through a window and glass need more").changed() {
                p.bounces = bounces as u32;
            }
            ui.add(egui::Slider::new(&mut p.ambient, 0.0..=1.0).text("Ambient")).on_hover_text("The flat ambient light of the classic renderer. Paths find bounced light for real, so 0 is the true picture; a little keeps the scene's classic look in deep shadow");
            let mut minutes = p.time_limit as f64 / 60.0;
            if ui.add(egui::Slider::new(&mut minutes, 0.0..=120.0).text("Time limit (min)")).on_hover_text("Stop after this long, keeping the passes done so far (0 = when all the samples are in)").changed() {
                p.time_limit = (minutes * 60.0).round() as u32;
            }
        }
    }

    /// Progressive rendering, adaptive sampling and denoising.
    fn opt_passes(&mut self, ui: &mut egui::Ui) {
        let path = self.gi_path;
        let passes = crate::engine::render::progressive_passes(&RenderSettings { sampling: self.sampling, gi: self.gi, path: self.gi_path.then_some(self.path_settings), ..Default::default() });
        ui.add_enabled_ui(!path, |ui| {
            ui.checkbox(&mut self.progressive, format!("Progressive ({passes} pass{})", if passes == 1 { "" } else { "es" }))
                .on_hover_text("Render in passes: the whole picture appears after the first one, rough, and each pass refines it. Stop when it looks good enough. The passes are the rays per pixel above, and global illumination's rays shared out (Low in 2, Medium in 3, High in 9). With 1 ray per pixel and no global illumination there is only one pass.");
        })
        .response
        .on_disabled_hover_text("Path tracing always renders in passes, one per sample");
        ui.add_enabled_ui(self.progressive || path, |ui| {
            ui.checkbox(&mut self.adaptive, "Adaptive sampling")
                .on_hover_text("With Progressive: pixels whose colour has stopped changing get no more passes, so the time goes where the picture is still noisy (edges, soft shadows, global illumination). Faster, very slightly less exact.");
        });
        ui.checkbox(&mut self.denoise, "Denoise")
            .on_hover_text("Clean the grain out of the finished picture: the light on each surface is smoothed, guided by the surfaces' colours, directions and distances, so edges and textures stay sharp. Most useful with path tracing or global illumination at few samples. Mirrors, glass and volumes are left as they are.");
        if self.denoise {
            ui.add(egui::Slider::new(&mut self.denoise_strength, 0.05..=1.0).text("Strength"))
                .on_hover_text("How hard it smooths: higher takes out more grain, but can also soften real detail in the light (soft shadow edges, bumps)");
            ui.checkbox(&mut self.keep_noisy, "Keep the noisy picture too")
                .on_hover_text("Save image also saves the picture as it was before denoising, beside it with \"-noisy\" added to its name, to compare");
        }
    }

    fn opt_motion(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Motion blur").color(TEXT_DIM))
            .on_hover_text("Things that move (with keys, on paths, the camera) smear along their way while the shutter is open: each picture averages this many moments. Takes that many times as long.");
        ui.horizontal(|ui| {
            for n in [0u32, 4, 8, 16] {
                let label = if n == 0 { "Off".to_string() } else { format!("{n}") };
                if ui.radio(self.motion_blur == n, label).clicked() {
                    self.motion_blur = n;
                }
            }
        });
        if self.motion_blur > 0 {
            ui.add(egui::Slider::new(&mut self.shutter, 0.05..=1.0).text("Shutter (share of a frame)"))
                .on_hover_text("How long the shutter stays open: 0.5 is the classic film camera (180 degrees); 1 smears the most");
        }
    }

    /// Glow halos and lens flares, saved with the scene.
    fn opt_effects(&mut self, ui: &mut egui::Ui) {
        let sky = &mut self.scene.sky;
        let mut c = false;
        c |= ui.add(egui::Slider::new(&mut sky.halo, 0.0..=2.0).text("Glow halos")).on_hover_text("Bright parts of the picture bleed a soft glow around them").changed();
        c |= ui.add_enabled(sky.halo > 0.0, egui::Slider::new(&mut sky.halo_size, 0.005..=0.1).text("Halo size")).changed();
        c |= ui.add(egui::Slider::new(&mut sky.flare, 0.0..=2.0).text("Lens flare")).on_hover_text("The sun throws a glow, a streak and coloured rings across the lens").changed();
        c |= ui.add_enabled(sky.flare > 0.0, egui::Checkbox::new(&mut sky.flare_lights, "Flares from lights too")).changed();
        if c {
            self.changed();
        }
    }

    // ---------- Create palette ----------
    fn create_palette(&mut self, ui: &mut egui::Ui) {
        let groups: [&[&str]; 5] = [
            &presets::CREATE_KINDS[0..3],
            &presets::CREATE_KINDS[3..6],
            &presets::CREATE_KINDS[6..23],
            &presets::CREATE_KINDS[23..27],
            &presets::CREATE_KINDS[27..31],
        ];
        let icon = Vec2::new(40.0, 36.0);
        let width = presets::CREATE_KINDS.len() as f32 * (icon.x + 2.0) + 4.0 * 10.0 + 30.0;
        let top = ui.cursor().min;
        shelf(ui.painter(), Rect::from_min_size(Pos2::new(top.x - 6.0, top.y + 2.0), Vec2::new(width, 50.0)));
        ui.add_space(10.0);
        for (gi, g) in groups.iter().enumerate() {
            if gi > 0 {
                ui.add_space(10.0);
            }
            for kind in g.iter() {
                let tex = self.icons.get(kind).map(|t| t.id());
                let resp = icon_tile(ui, icon, tex, false, |p, r| light_glyph(p, r, kind));
                self.hint(&resp, kind);
                if resp.clicked() {
                    self.create(kind);
                }
            }
        }
    }

    fn create(&mut self, kind: &str) {
        let mut o = presets::create_object(kind, self.created);
        self.created += 1;
        if o.light.is_none() && !matches!(o.shape, Shape::Plane) {
            // new objects appear in front of the camera, like Bryce's plop
            let cam = self.view_camera();
            let f = cam.forward();
            let flat = v3(f.x, 0.0, f.z).normalized();
            let p = cam.position + flat * 22.0;
            if !self.view.ortho() {
                o.transform.position.x = p.x;
                o.transform.position.z = p.z;
            } else {
                o.transform.position.x = self.ortho_center.x;
                o.transform.position.z = self.ortho_center.z;
            }
        } else if let Some(l) = &o.light {
            // lights appear above and a little in front of the spot the camera looks at, in
            // view; spotlights and parallel lights shine on that spot
            let cam = self.view_camera();
            let f = cam.forward();
            // looking straight down (top view) there is no "in front": use +z
            let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
            let target = if self.view.ortho() { v3(self.ortho_center.x, 0.0, self.ortho_center.z) } else { v3(cam.position.x, 0.0, cam.position.z) + flat * 22.0 };
            let pos = target - flat * 6.0 + Vec3::Y * 10.0;
            o.transform.position = pos;
            if !matches!(l.kind, LightKind::Point) {
                o.transform.rotation = crate::engine::math::Mat3::aim_deg(target - pos);
            }
        }
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.changed();
    }

    // ---------- Edit palette ----------
    fn edit_palette(&mut self, ui: &mut egui::Ui) {
        let sel = self.selected.filter(|i| *i < self.scene.objects.len());
        let big = Vec2::new(52.0, 62.0);
        let r = icon_tile(ui, big, None, self.lab_material, |p, r| {
            for i in 0..10 {
                let f = i as f32 / 10.0;
                p.circle_filled(r.center() - Vec2::splat(6.0 * f) - Vec2::new(0.0, 6.0), 17.0 * (1.0 - 0.7 * f), Color32::from_rgb((90.0 + 150.0 * f) as u8, (60.0 + 100.0 * f) as u8, (110.0 + 90.0 * f) as u8));
            }
            p.text(r.center_bottom() - Vec2::new(0.0, 8.0), Align2::CENTER_CENTER, "Materials", FontId::proportional(10.0), TEXT);
        });
        self.hint(&r, "Edit Materials");
        if r.clicked() && sel.is_some() {
            self.open_lab_material();
        }
        let r = icon_tile(ui, big, None, self.lab_terrain || self.lab_attributes, |p, r| {
            let c = r.center() - Vec2::new(0.0, 6.0);
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-18.0, 12.0), c + Vec2::new(-6.0, -6.0), c + Vec2::new(2.0, 2.0), c + Vec2::new(9.0, -14.0), c + Vec2::new(18.0, 12.0)], Color32::from_rgb(150, 140, 120), Stroke::NONE));
            p.text(r.center_bottom() - Vec2::new(0.0, 8.0), Align2::CENTER_CENTER, "Edit Object", FontId::proportional(10.0), TEXT);
        });
        self.hint(&r, "Edit Object (terrain editor for terrains, water editor for water, attributes otherwise)");
        if r.clicked() && sel.is_some() {
            if self.selected_is_terrain() {
                self.open_lab_terrain();
            } else if self.selected_has_text() {
                self.open_lab_text();
            } else if self.selected_has_grass() {
                self.open_lab_grass();
            } else if self.selected_has_rock() {
                self.open_lab_rock();
            } else if self.selected_has_tree() {
                self.open_lab_tree();
            } else if self.selected_is_blob() {
                self.open_lab_blob();
            } else if self.selected_has_lathe() || self.selected_has_sweep() {
                self.open_lab_profile();
            } else if self.selected_has_particles() {
                self.open_lab_particles();
            } else if self.selected_is_water() {
                self.open_lab_water();
            } else {
                self.open_lab_attributes();
            }
        }
        ui.add_space(8.0);
        let Some(i) = sel else {
            ui.vertical(|ui| {
                ui.add_space(26.0);
                ui.label(RichText::new("Select an object to resize, rotate or reposition it.").color(TEXT_DIM));
            });
            return;
        };
        let mut changed = false;
        // resize / rotate / reposition: drag left-right on a tile
        ui.vertical(|ui| {
            ui.label(RichText::new("Stretch / Squash (drag)").color(TEXT_DIM).small());
            ui.horizontal(|ui| {
                for (axis, name) in [(3usize, "all"), (0, "x"), (1, "y"), (2, "z")] {
                    let resp = icon_tile(ui, Vec2::new(30.0, 30.0), None, false, |p, r| edit_glyph(p, r, "resize", axis));
                    self.hint(&resp, &format!("Stretch or squash {name}: drag right to stretch, left to squash"));
                    if resp.dragged() {
                        let f = (1.0 + resp.drag_delta().x as f64 * 0.01).max(0.05);
                        self.stretch_selected(axis, f);
                        changed = true;
                    }
                }
            });
        });
        ui.vertical(|ui| {
            ui.label(RichText::new("Rotate").color(TEXT_DIM).small());
            ui.horizontal(|ui| {
                for (axis, name) in [(0usize, "X"), (1, "Y"), (2, "Z")] {
                    let resp = icon_tile(ui, Vec2::new(30.0, 30.0), None, false, |p, r| edit_glyph(p, r, "rotate", axis));
                    self.hint(&resp, &format!("Rotate around {name} axis (drag)"));
                    if resp.dragged() {
                        let d = resp.drag_delta().x as f64 * 0.8;
                        self.rotate_selected(axis, d);
                        changed = true;
                    }
                }
            });
        });
        ui.vertical(|ui| {
            ui.label(RichText::new("Reposition").color(TEXT_DIM).small());
            ui.horizontal(|ui| {
                for (axis, name) in [(0usize, "X"), (1, "Y"), (2, "Z")] {
                    let resp = icon_tile(ui, Vec2::new(30.0, 30.0), None, false, |p, r| edit_glyph(p, r, "move", axis));
                    self.hint(&resp, &format!("Reposition along {name} (drag)"));
                    if resp.dragged() {
                        let d = resp.drag_delta().x as f64 * 0.1;
                        for j in self.selected_all() {
                            let pos = &mut self.scene.objects[j].transform.position;
                            match axis {
                                0 => pos.x += d,
                                1 => pos.y += d,
                                _ => pos.z += d,
                            }
                        }
                        changed = true;
                    }
                }
            });
        });
        ui.vertical(|ui| {
            ui.label(RichText::new("Align").color(TEXT_DIM).small());
            ui.horizontal(|ui| {
                let resp = icon_tile(ui, Vec2::new(30.0, 30.0), None, false, |p, r| edit_glyph(p, r, "ground", 1));
                self.hint(&resp, "Snap To Ground: drop onto whatever is below");
                if resp.clicked() {
                    self.land_selected();
                }
                let resp = icon_tile(ui, Vec2::new(30.0, 30.0), None, false, |p, r| edit_glyph(p, r, "center", 1));
                self.hint(&resp, "Snap To World Center");
                if resp.clicked() {
                    for j in self.selected_all() {
                        let pos = &mut self.scene.objects[j].transform.position;
                        pos.x = 0.0;
                        pos.z = 0.0;
                    }
                    changed = true;
                }
            });
        });
        ui.vertical(|ui| {
            ui.label(RichText::new("Convert").color(TEXT_DIM).small());
            ui.menu_button(("Convert Selection To", icon(ui, Icon::Caret)), |ui| {
                for (name, shape) in [
                    ("Sphere", Shape::Sphere),
                    ("Cube", Shape::Cube),
                    ("Cylinder", Shape::Cylinder),
                    ("Cone", Shape::Cone),
                    ("Pyramid", Shape::Pyramid),
                    ("Torus", Shape::Torus { minor: 0.25 }),
                    ("Disk", Shape::Disc),
                    ("Square", Shape::Square),
                ] {
                    if ui.button(name).clicked() {
                        self.scene.objects[i].shape = shape;
                        self.scene.objects[i].light = None;
                        changed = true;
                    }
                }
            });
            ui.label(RichText::new(&self.scene.objects[i].name).color(TEXT));
        });
        if changed {
            self.changed();
        }
    }

    // ---------- Sky & Fog palette ----------
    fn skyfog_palette(&mut self, ui: &mut egui::Ui) {
        let size = Vec2::new(66.0, 48.0);
        let mut changed = false;
        let tids: Vec<Option<egui::TextureId>> = (0..6).map(|i| self.thumbs[i].as_ref().and_then(|j| j.id())).collect();
        let sw = Vec2::new(66.0, 10.0);
        // 0: sky mode
        ui.vertical(|ui| {
            let (resp, _) = thumb(ui, size, tids[0], "Sky Mode", Some(self.scene.sky.mode.label().split(' ').next().unwrap_or("").to_string()));
            self.hint(&resp, "Sky Mode (click to change)");
            egui::Popup::menu(&resp).show(|ui| {
                for m in [SkyMode::Soft, SkyMode::Darker, SkyMode::Custom, SkyMode::Off] {
                    if ui.radio(self.scene.sky.mode == m, m.label()).clicked() {
                        self.scene.sky.mode = m;
                        self.scene.sky.atmosphere = m != SkyMode::Off;
                        changed = true;
                    }
                }
            });
            ui.spacing_mut().interact_size = sw;
            changed |= color_swatch(ui, &mut self.scene.sky.dome_color);
            ui.label(RichText::new("Sky Mode").color(TEXT_DIM).size(10.0));
        });
        // 1: shadows (+ ambient colour)
        let sky = &mut self.scene.sky;
        let mut hints: Vec<(egui::Response, String)> = Vec::new();
        ui.vertical(|ui| {
            let (resp, d) = thumb(ui, size, tids[1], "Shadows", Some(format!("{:.0}", sky.shadow_intensity * 100.0)));
            if d.x != 0.0 {
                sky.shadow_intensity = (sky.shadow_intensity + d.x as f64 * 0.005).clamp(0.0, 1.0);
                changed = true;
            }
            hints.push((resp, "Shadows (drag left / right); swatch: Ambient Color".into()));
            ui.spacing_mut().interact_size = sw;
            changed |= color_swatch(ui, &mut sky.ambient_color);
            ui.label(RichText::new("Shadows").color(TEXT_DIM).size(10.0));
        });
        ui.vertical(|ui| {
            let (resp, d) = thumb(ui, size, tids[2], "Fog", Some(format!("{:.0}/{:.0}", sky.fog_amount * 100.0, sky.fog_height)));
            if d != Vec2::ZERO {
                sky.fog_amount = (sky.fog_amount + d.x as f64 * 0.005).clamp(0.0, 1.0);
                sky.fog_height = (sky.fog_height - d.y as f64 * 0.15).clamp(0.1, 60.0);
                changed = true;
            }
            hints.push((resp, "Fog: drag left/right for thickness, up/down for height; swatch: Fog Color".into()));
            ui.spacing_mut().interact_size = sw;
            changed |= color_swatch(ui, &mut sky.fog_color);
            ui.label(RichText::new("Fog").color(TEXT_DIM).size(10.0));
        });
        ui.vertical(|ui| {
            let (resp, d) = thumb(ui, size, tids[3], "Haze", Some(format!("{:.0}", sky.haze * 50.0)));
            if d.x != 0.0 {
                sky.haze = (sky.haze + d.x as f64 * 0.01).clamp(0.0, 2.0);
                changed = true;
            }
            hints.push((resp, "Haze (drag); swatch: Haze Color".into()));
            ui.spacing_mut().interact_size = sw;
            changed |= color_swatch(ui, &mut sky.haze_color);
            ui.label(RichText::new("Haze").color(TEXT_DIM).size(10.0));
        });
        ui.vertical(|ui| {
            let (resp, d) = thumb(ui, size, tids[4], "Cloud Height", Some(format!("{:.0}", sky.cumulus.height)));
            if d.x != 0.0 {
                sky.cumulus.height = (sky.cumulus.height + d.x as f64 * 1.5).clamp(15.0, 600.0);
                sky.stratus.height = sky.cumulus.height * 2.4;
                changed = true;
            }
            hints.push((resp, "Cloud Height (drag); swatch: Sky Dome Color".into()));
            ui.spacing_mut().interact_size = sw;
            changed |= color_swatch(ui, &mut sky.horizon_color);
            ui.label(RichText::new("Cloud Height").color(TEXT_DIM).size(10.0));
        });
        ui.vertical(|ui| {
            let (resp, d) = thumb(ui, size, tids[5], "Cloud Cover", Some(format!("{:.0}", sky.cover * 100.0)));
            if d != Vec2::ZERO {
                sky.cover = (sky.cover + d.x as f64 * 0.004).clamp(0.0, 1.0);
                sky.amplitude = (sky.amplitude - d.y as f64 * 0.02).clamp(0.0, 4.0);
                changed = true;
            }
            hints.push((resp, "Cloud Cover: left/right for cover, up/down for contrast; swatch: Cumulus Color".into()));
            ui.spacing_mut().interact_size = sw;
            changed |= color_swatch(ui, &mut sky.cumulus.color);
            ui.label(RichText::new("Cloud Cover").color(TEXT_DIM).size(10.0));
        });
        // sun control
        ui.vertical(|ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(60.0, 48.0), Sense::click_and_drag());
            let p = ui.painter_at(rect.expand(1.0));
            well(&p, rect);
            let c = rect.center();
            let r = 21.0;
            for i in 0..10 {
                let f = i as f32 / 10.0;
                p.circle_filled(c - Vec2::splat(4.0 * f), r * (1.0 - 0.6 * f), to_c32(sky.dome_color.lerp(sky.horizon_color, f as f64 * 0.8)));
            }
            p.circle_stroke(c, r, Stroke::new(1.0, Color32::from_gray(15)));
            if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
                let d = (pos - c) / r;
                let len = d.length();
                sky.sun_elevation = if len <= 1.0 { 90.0 * (1.0 - len as f64) } else { -((len - 1.0) as f64 * 60.0).min(30.0) };
                sky.sun_azimuth = (d.x as f64).atan2(-(d.y as f64)).to_degrees().rem_euclid(360.0);
                changed = true;
            }
            let el = sky.sun_elevation.max(0.0);
            let az = sky.sun_azimuth.to_radians();
            let sp = c + Vec2::new(az.sin() as f32, -(az.cos() as f32)) * ((1.0 - el / 90.0) as f32 * r);
            p.circle_filled(sp, 4.0, to_c32(sky.sun_disc_color));
            if resp.hovered() || resp.dragged() {
                p.rect_stroke(rect, 2.0, Stroke::new(1.0, RIM), StrokeKind::Inside);
            }
            hints.push((resp, "Sun Control (drag the sun); swatch: Sun Color".into()));
            ui.spacing_mut().interact_size = Vec2::new(60.0, 10.0);
            changed |= color_swatch(ui, &mut sky.sun_color);
            ui.label(RichText::new("Sun").color(TEXT_DIM).size(10.0));
        });
        for (r, h) in hints {
            self.hint(&r, &h);
        }
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(6.0);
            let filled: Vec<bool> = self.sky_mem.iter().map(|s| s.is_some()).collect();
            let tips: Vec<String> = filled
                .iter()
                .enumerate()
                .map(|(i, f)| if *f { format!("Sky memory {}: click to use this sky, right-click to clear", i + 1) } else { format!("Sky memory {}: empty, click to store the current sky", i + 1) })
                .collect();
            if let Some((i, clear)) = dots(ui, &filled, 12.0, &tips) {
                if clear {
                    self.sky_mem[i] = None;
                } else if let Some(s) = &self.sky_mem[i] {
                    self.scene.sky = s.clone();
                    changed = true;
                } else {
                    self.sky_mem[i] = Some(self.scene.sky.clone());
                }
            }
            ui.label(RichText::new("Sky memory").color(TEXT_DIM).size(10.0));
            ui.horizontal(|ui| {
                let r = ui.button("Randomize");
                self.hint(&r, "Randomize the sky");
                if r.clicked() {
                    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1);
                    let mut rng = crate::engine::math::Rng::new(t as u64);
                    let s = &mut self.scene.sky;
                    s.sun_elevation = 5.0 + rng.next_f64() * 60.0;
                    s.sun_azimuth = rng.next_f64() * 360.0;
                    s.cover = rng.next_f64() * 0.8;
                    s.haze = rng.next_f64() * 0.9;
                    s.cloud_offset = (rng.next_f64() * 1000.0, rng.next_f64() * 1000.0);
                    s.fog_amount = if rng.next_f64() > 0.7 { rng.next_f64() * 0.6 } else { 0.0 };
                    changed = true;
                }
                if ui.button("Edit...").clicked() {
                    self.lab_sky = true;
                }
            });
            ui.menu_button(("Sky&Fog Presets", icon(ui, Icon::Caret)), |ui| {
                for (name, sky) in presets::sky_library() {
                    if ui.button(name).clicked() {
                        self.scene.sky = sky;
                        changed = true;
                    }
                }
            });
        });
        if changed {
            self.sky_changed();
        }
    }

    // ---------- Control palette ----------
    fn control_palette(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        // memory pills beside the nano preview
        let (w, h) = self.render_size;
        let ratio = w as f32 / h as f32;
        let (nano_w, nano_h) = if 118.0 / ratio > 96.0 { (96.0 * ratio, 96.0) } else { (118.0, 118.0 / ratio) };
        ui.horizontal_top(|ui| {
            ui.add_space(4.0);
            let filled: Vec<bool> = self.view_mem.iter().map(|m| m.is_some()).collect();
            let tips: Vec<String> = self
                .view_mem
                .iter()
                .enumerate()
                .map(|(i, m)| match m {
                    Some((v, _)) => format!("View memory {}: {} stored. Click to go back to it, right-click to clear", i + 1, v.label()),
                    None => format!("View memory {}: empty. Click to store the current view", i + 1),
                })
                .collect();
            if let Some((i, clear)) = pills(ui, &filled, true, &tips) {
                self.view_memory(i, clear);
            }
            ui.add_space(2.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(nano_w, nano_h), Sense::click());
            let p = ui.painter_at(rect.expand(2.0));
            well(&p, rect.expand(1.0));
            if let Some(t) = self.nano.as_ref().and_then(|j| j.id()) {
                p.image(t, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            if self.nano_sky_only {
                p.text(rect.left_top() + Vec2::new(4.0, 3.0), Align2::LEFT_TOP, "SKY ONLY", FontId::proportional(10.0), Color32::WHITE);
            }
            self.hint(&resp, "Nano Preview: what the viewport renders (right-click for options)");
            egui::Popup::context_menu(&resp).show(|ui| {
                if ui.checkbox(&mut self.nano_sky_only, "Show sky only").changed() {
                    self.nano_dirty = true;
                }
            });
        });
        // view control: a little tray picture; click cycles views, the triangle lists them
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(110.0, 64.0), Sense::click());
            let p = ui.painter_at(rect.expand(2.0));
            if let Some(t) = &self.tray_tex {
                p.image(t.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            if resp.hovered() {
                p.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
            }
            self.hint(&resp, &format!("{} (click for the next view)", self.view.label()));
            if resp.clicked() {
                let k = ViewKind::ALL.iter().position(|v| *v == self.view).unwrap_or(0);
                self.set_view(ViewKind::ALL[(k + 1) % ViewKind::ALL.len()]);
            }
            let (tr, tresp) = ui.allocate_exact_size(Vec2::new(12.0, 64.0), Sense::click());
            menu_triangle(ui.painter(), Pos2::new(tr.center().x, tr.bottom() - 8.0), 4.0, TEXT_DIM);
            self.hint(&tresp, "Select Views");
            egui::Popup::menu(&tresp).show(|ui| {
                for v in ViewKind::ALL {
                    if ui.radio(self.view == v, v.label()).clicked() {
                        self.set_view(v);
                    }
                }
            });
        });
        let mut cam_changed = false;
        // camera pads: XY and YZ side by side, XZ below between banking and field of view
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let (resp, d) = cross(ui, 52.0, "XY");
            self.hint(&resp, "XY Camera (sideways, up / down)");
            if d != Vec2::ZERO {
                cam_changed |= self.move_camera(d.x as f64, -d.y as f64, 0.0);
            }
            ui.add_space(4.0);
            let (resp, d) = cross(ui, 52.0, "YZ");
            self.hint(&resp, "YZ Camera (forward / back, up / down)");
            if d != Vec2::ZERO {
                cam_changed |= self.move_camera(0.0, -d.y as f64, d.x as f64);
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let (resp, d) = drag_glyph(ui, 20.0, "bank");
            self.hint(&resp, "Banking (drag)");
            if d.x != 0.0 {
                if let Some(cam) = self.controlled_camera() {
                    cam.rotation.z = (cam.rotation.z + d.x as f64 * 0.3).clamp(-90.0, 90.0);
                    cam_changed = true;
                }
            }
            ui.add_space(4.0);
            let (resp, d) = cross(ui, 46.0, "XZ");
            self.hint(&resp, "XZ Camera (across the ground)");
            if d != Vec2::ZERO {
                cam_changed |= self.move_camera(d.x as f64, 0.0, -d.y as f64);
            }
            ui.add_space(4.0);
            let (resp, d) = drag_glyph(ui, 20.0, "fov");
            self.hint(&resp, "Field of View (drag)");
            if d.x != 0.0 {
                if self.view.ortho() {
                    self.ortho_width = (self.ortho_width * (1.0 + d.x as f64 * 0.01)).clamp(5.0, 5000.0);
                    cam_changed = true;
                } else if let Some(cam) = self.controlled_camera() {
                    cam.fov = (cam.fov + d.x as f64 * 0.3).clamp(5.0, 150.0);
                    cam_changed = true;
                }
            }
        });
        // trackball
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            let (resp, d) = trackball(ui, 92.0, 0.0);
            self.hint(&resp, "Camera TrackBall");
            if d != Vec2::ZERO {
                if self.view.ortho() {
                    self.view = ViewKind::Director;
                }
                let pivot_d = self.orbit_distance();
                if let Some(cam) = self.controlled_camera() {
                    let pivot = cam.position + cam.forward() * pivot_d;
                    cam.rotation.y += d.x as f64 * 0.5;
                    cam.rotation.x = (cam.rotation.x + d.y as f64 * 0.4).clamp(-89.0, 89.0);
                    cam.position = pivot - cam.forward() * pivot_d;
                    cam_changed = true;
                }
            }
        });
        if cam_changed {
            self.changed();
        }
        // render controls: big silver ball with small balls beside it
        ui.add_space(4.0);
        let busy = self.rendering();
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let r = small_ball(ui, 18.0);
            self.hint(&r, "Clear & Render");
            if r.clicked() {
                self.start_render(true);
            }
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.add_space(14.0);
                let phase = self.start.elapsed().as_secs_f32();
                let resp = render_ball(ui, 54.0, busy, phase);
                self.hint(&resp, if busy { "Rendering... (click to cancel)" } else { "Render" });
                if resp.clicked() {
                    if busy {
                        self.cancel_render();
                    } else {
                        self.start_render(false);
                    }
                }
            });
            ui.add_space(2.0);
            let r = small_ball(ui, 18.0);
            self.hint(&r, if self.textures_on { "Textures On (click for off)" } else { "Textures Off (click for on)" });
            if r.clicked() {
                self.textures_on = !self.textures_on;
                self.changed();
            }
            let r = ui.menu_button(icon_in(Icon::Caret, ui.text_style_height(&egui::TextStyle::Button).round(), TEXT_DIM), |ui| self.render_options(ui)).response;
            self.hint(&r, "Render Options");
        });
        // multiplex text: hint, or the selection's name, polygons and time
        ui.add_space(6.0);
        let (line1, line2) = if !self.hint.is_empty() {
            (self.hint.clone(), String::new())
        } else if self.selection.len() > 1 {
            (format!("{} objects selected", self.selection.len()), self.selected.and_then(|i| self.scene.objects.get(i)).map(|o| o.name.clone()).unwrap_or_default())
        } else if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            let polys = match &o.shape {
                Shape::Terrain(hf) => format!("{} polygons", 2 * (hf.n - 1) * (hf.n - 1) * if hf.symmetric { 2 } else { 1 }),
                Shape::Plane | Shape::Disc | Shape::Square => "1 polygon".to_string(),
                Shape::Mesh(m) => format!("{} polygons", m.tris.len()),
                Shape::Instances(s) => format!("{} copies, {} polygons", s.items.len(), s.triangles()),
                s => format!("{} (exact surface)", s.label()),
            };
            (o.name.clone(), polys)
        } else if busy {
            let j = self.render.as_ref().unwrap();
            let st = j.fb.stage.load(Ordering::Relaxed);
            let done = j.fb.progress.load(Ordering::Relaxed) as f64 / (j.fb.width * j.fb.height) as f64;
            let (pass, passes) = (j.fb.pass.load(Ordering::Relaxed), j.fb.passes.load(Ordering::Relaxed));
            let line2 = if st == 0 {
                "Anti-aliasing".into()
            } else if passes > 1 {
                format!("Pass {pass} of {passes}, {:.0}%", done * 100.0)
            } else if st > 1 {
                format!("Pass {st}")
            } else {
                format!("{:.0}%", done * 100.0)
            };
            ("Rendering".to_string(), line2)
        } else {
            (self.view.label().to_string(), format!("{} objects", self.scene.objects.len()))
        };
        ui.vertical_centered(|ui| {
            ui.add(egui::Label::new(RichText::new(line1).color(TEXT).strong().size(13.0)).wrap());
            ui.label(RichText::new(line2).color(TEXT).size(12.0));
            // the animation clock: minutes, seconds and frame, like Bryce's time display
            let t = self.anim.time;
            let frame = self.scene.animation.frame_at(t + 1e-9) % self.scene.animation.fps.max(1.0) as u32;
            let clock = format!("{:02}:{:02}:{:02}.{:02}", (t / 3600.0) as u32, (t / 60.0) as u32 % 60, t as u32 % 60, frame);
            let r = ui.add(egui::Label::new(RichText::new(clock).color(TEXT_DIM).size(11.0)).sense(Sense::click()));
            if r.on_hover_text("Animation time (hours:minutes:seconds.frame). Click to show the timeline").clicked() {
                self.anim.shown = true;
            }
        });
    }

    fn view_memory(&mut self, i: usize, clear: bool) {
        if clear {
            self.view_mem[i] = None;
        } else if let Some((v, c)) = self.view_mem[i].clone() {
            self.view = v;
            match v {
                ViewKind::Camera => self.scene.camera = c,
                ViewKind::Director => self.director = c,
                _ => {}
            }
            self.changed();
        } else {
            let c = match self.view {
                ViewKind::Director => self.director.clone(),
                _ => self.scene.camera.clone(),
            };
            self.view_mem[i] = Some((self.view, c));
        }
    }

    fn orbit_distance(&self) -> f64 {
        let cam = self.view_camera();
        self.selected
            .and_then(|i| self.scene.objects.get(i))
            .map(|o| (o.transform.position - cam.position).length())
            .unwrap_or(30.0)
            .clamp(3.0, 400.0)
    }

    /// Move the controlled camera in its own frame: x right, y up, z forward (pixels of drag).
    fn move_camera(&mut self, dx: f64, dy: f64, dz: f64) -> bool {
        if self.view.ortho() {
            let cam = self.view_camera();
            let b = cam.basis();
            let k = self.ortho_width / 300.0;
            self.ortho_center = self.ortho_center - b.mul_vec(Vec3::X) * (dx * k) - b.mul_vec(Vec3::Y) * (dy * k);
            return true;
        }
        let Some(cam) = self.controlled_camera() else { return false };
        let k = 0.12 * (1.0 + cam.position.length() / 80.0);
        let f = cam.forward();
        let flat = v3(f.x, 0.0, f.z).normalized();
        let right = v3(flat.z, 0.0, -flat.x);
        cam.position = cam.position + right * (dx * k) + Vec3::Y * (dy * k) + flat * (dz * k * 2.0);
        true
    }

    fn set_view(&mut self, v: ViewKind) {
        self.view = v;
        self.doc_zoom = 1.0;
        self.doc_pan = (0.0, 0.0);
        self.changed();
    }

    // ---------- Display palette ----------
    fn display_palette(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let s = Vec2::new(26.0, 24.0);
            let items: [(&str, &str); 10] = [
                ("min", "Interface Max/Min"),
                ("paper", "Background Paper"),
                ("cue", "Depth Cue"),
                ("shadow", "Wireframe Shadows On/Off"),
                ("under", "Underground On/Off"),
                ("res", "Wireframe Resolution"),
                ("zin", "Zoom In"),
                ("zout", "Zoom Out"),
                ("pan", "Pan Tool"),
                ("mode", "Display Modes"),
            ];
            for (k, name) in items {
                let on = match k {
                    "cue" => self.depth_cue,
                    "shadow" => self.wire_shadows,
                    "under" => self.show_underground,
                    "pan" => self.pan_tool,
                    _ => false,
                };
                let resp = icon_tile(ui, s, None, on, |p, r| display_glyph(p, r, k));
                let label = match k {
                    "paper" => format!("{name}: {}", self.paper.label()),
                    "res" => format!("{name}: {}", ["Low", "Medium", "High"][self.wire_res as usize]),
                    "mode" => format!(
                        "{name}: {}",
                        match self.image_mode {
                            ImageMode::Wireframe => "Wireframe",
                            ImageMode::Both => "Wireframe over render",
                            ImageMode::Render => "Render only",
                        }
                    ),
                    _ => name.to_string(),
                };
                self.hint(&resp, &label);
                if resp.clicked() {
                    match k {
                        "min" => self.interface_min = true,
                        "paper" => {
                            let i = Paper::ALL.iter().position(|p| *p == self.paper).unwrap_or(0);
                            self.paper = Paper::ALL[(i + 1) % Paper::ALL.len()];
                        }
                        "cue" => self.depth_cue = !self.depth_cue,
                        "shadow" => self.wire_shadows = !self.wire_shadows,
                        "under" => self.show_underground = !self.show_underground,
                        "res" => self.wire_res = (self.wire_res + 1) % 3,
                        "zin" => {
                            self.doc_zoom *= 1.25;
                            self.changed();
                        }
                        "zout" => {
                            self.doc_zoom /= 1.25;
                            self.changed();
                        }
                        "pan" => self.pan_tool = !self.pan_tool,
                        _ => {
                            self.image_mode = match self.image_mode {
                                ImageMode::Wireframe => ImageMode::Both,
                                ImageMode::Both => ImageMode::Render,
                                ImageMode::Render => ImageMode::Wireframe,
                            };
                        }
                    }
                }
            }
        });
    }

    // ---------- Selection palette ----------
    fn selection_palette(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.label(RichText::new("Select").color(Color32::from_gray(60)).size(17.0));
        ui.add_space(6.0);
        let types: [(&str, &str); 17] = [
            ("Ground Plane", "Infinite Planes"),
            ("Terrain", "Terrains"),
            ("Stone", "Stones"),
            ("Symmetrical Lattice", "Symmetrical Lattices"),
            ("Sphere", "Spheres"),
            ("Torus", "Tori"),
            ("Cylinder", "Cylinders"),
            ("Cube", "Cubes"),
            ("Pyramid", "Pyramids"),
            ("Cone", "Cones"),
            ("2D Disk H", "Disks"),
            ("2D Face H", "Squares"),
            ("Model", "Models"),
            ("Radial Light", "Radial Lights"),
            ("Spotlight", "Spotlights"),
            ("Square Spotlight", "Square Spotlights"),
            ("Parallel Light", "Parallel Lights"),
        ];
        for (icon, name) in types {
            let members: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| object_type(&self.scene.objects[i]) == icon).collect();
            let tex = self.icons.get(icon).map(|t| t.id());
            let has = !members.is_empty();
            let resp = icon_tile(ui, Vec2::new(28.0, 24.0), tex, self.selected.is_some_and(|s| members.contains(&s)), |p, r| light_glyph(p, r, icon));
            if !has {
                ui.painter().rect_filled(resp.rect, 2.0, Color32::from_rgba_unmultiplied(205, 205, 210, 170));
            }
            self.hint(&resp, &format!("{name} ({})", members.len()));
            if resp.clicked() && has {
                let next = match self.selected.and_then(|s| members.iter().position(|m| *m == s)) {
                    Some(k) => members[(k + 1) % members.len()],
                    None => members[0],
                };
                self.selected = Some(next);
            }
        }
        ui.add_space(8.0);
        let n = self.scene.objects.len();
        let r = arrow_button(ui, true);
        self.hint(&r, "Previous Object");
        if r.clicked() && n > 0 {
            self.selected = Some(self.selected.map_or(n - 1, |s| (s + n - 1) % n));
        }
        let r = arrow_button(ui, false);
        self.hint(&r, "Next Object");
        if r.clicked() && n > 0 {
            self.selected = Some(self.selected.map_or(0, |s| (s + 1) % n));
        }
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            ui.label(RichText::new(&o.name).color(TEXT).size(13.0));
        }
    }

    // ---------- document window ----------
    /// How far a drag of `d` pixels moves something at `at`: across the ground (or the view, in
    /// the flat front and side views), or up and down with Shift.
    fn drag_vector(&self, cam: &Camera, rect: Rect, at: Vec3, d: Vec2, shift: bool) -> Vec3 {
        let b = cam.basis();
        let right = b.mul_vec(Vec3::X);
        let depth = cam.to_view(at).z.max(1.0);
        let k = if cam.projection == Projection::Orthographic {
            cam.ortho_width / rect.width() as f64 / self.doc_zoom
        } else {
            depth * (cam.fov.to_radians() * 0.5).tan() * 2.0 / rect.width() as f64 / self.doc_zoom
        };
        if shift || self.view.ortho() && matches!(self.view, ViewKind::Front | ViewKind::Back | ViewKind::Left | ViewKind::Right) {
            right * (d.x as f64 * k) + Vec3::Y * (-d.y as f64 * k)
        } else {
            let f = cam.forward();
            let flat = if self.view == ViewKind::Top || self.view == ViewKind::Bottom { b.mul_vec(Vec3::Y) } else { v3(f.x, 0.0, f.z).normalized() };
            let flat_r = v3(right.x, 0.0, right.z).normalized();
            flat_r * (d.x as f64 * k) + v3(flat.x, 0.0, flat.z).normalized() * (-d.y as f64 * k * 2.0)
        }
    }

    fn document(&mut self, ui: &mut egui::Ui) {
        // ---- document toolbar: view mode and output size ----
        // the picture is fitted to the panel's own width: a toolbar wider than the panel must
        // not push it aside
        let panel = ui.available_rect_before_wrap();
        // wraps onto a second line in a narrow window instead of running off the edge
        ui.horizontal_wrapped(|ui| {
            // the fold button: hides the toolbar, leaving only itself to bring it back
            let hidden = self.toolbar_hidden;
            let r = if hidden {
                ui.small_button((icon(ui, Icon::Caret), "Toolbar")).on_hover_text("Show the toolbar: open and save scenes, view, output size, render and save pictures (Ctrl+T)")
            } else {
                ui.add(egui::Button::new(icon(ui, Icon::CaretUp)).frame(false)).on_hover_text("Hide this toolbar to give the picture more room (Ctrl+T)")
            };
            if r.clicked() {
                self.toggle_toolbar();
            }
            if hidden {
                if self.interface_min && ui.button("Show palettes").clicked() {
                    self.interface_min = false;
                }
                return;
            }
            if self.interface_min && ui.button("Show palettes").clicked() {
                self.interface_min = false;
            }
            ui.separator();
            // the view: three icon buttons, with Plop beside them
            for (m, ic, tip) in [
                (ImageMode::Wireframe, Icon::ViewWire, "Wireframe: edit in wireframe only"),
                (ImageMode::Render, Icon::ViewRender, "Rendered: the rendered picture only, with no wireframes"),
                (ImageMode::Both, Icon::ViewBoth, "Wireframe + Render: wireframes drawn over the rendered picture"),
            ] {
                let r = ui.add(egui::Button::selectable(self.image_mode == m, icon(ui, ic))).on_hover_text(tip);
                if r.clicked() {
                    self.image_mode = m;
                }
                self.hint(&r, tip);
            }
            let plop_tip = "Plop render: drag a rectangle on the document to render just that part, a quick look before the full render";
            let r = ui.add(egui::Button::selectable(self.plop_armed, icon(ui, Icon::Plop))).on_hover_text(plop_tip);
            if r.clicked() {
                self.plop_armed = !self.plop_armed;
                self.plop_from = None;
            }
            self.hint(&r, plop_tip);
            if self.plop.is_some() && ui.button("Clear plop").on_hover_text("Remove the plop render from the document (Esc)").clicked() {
                self.clear_plop();
            }
            ui.separator();
            let r = ui.button((format!("Output: {}", size_label(self.render_size)), icon(ui, Icon::Caret)));
            self.hint(&r, "Document Setup: output resolution and aspect ratio");
            if r.clicked() {
                self.lab_docsetup = true;
            }
            ui.separator();
            let busy = self.rendering();
            // Render keeps its width whether a render is running or not, so the toolbar never
            // rewraps (and moves the picture) when a render starts or ends
            let widest = egui::WidgetText::from("Cancel").into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button).size().x;
            let r = ui.add(egui::Button::new(if busy { "Cancel" } else { "Render" }).min_size(Vec2::new(widest, 0.0)));
            if r.clicked() {
                if busy {
                    self.cancel_render();
                } else {
                    self.start_render(false);
                }
            }
            if busy && self.stoppable() {
                let tip = "Stop when good enough: end the progressive render now and keep the picture as it is";
                let r = ui.add(egui::Button::new(icon(ui, Icon::Stop))).on_hover_text(tip);
                self.hint(&r, tip);
                if r.clicked() {
                    self.stop_render();
                }
            }
            let pending = self.pending_save;
            let waiting = move |k: PictureSave| if pending == Some(k) { " (after render)" } else { "" };
            let has = self.render.is_some();
            if ui.add_enabled(has, egui::Button::new(format!("Save image...{}", waiting(PictureSave::Ask)))).on_hover_text("Save the rendered picture as PNG or JPEG").on_disabled_hover_text("Render first").clicked() {
                self.save_picture(PictureSave::Ask);
            }
            let beside_tip = match &self.scene_path {
                Some(p) => format!("Save the picture next to the scene file, named with its size: {}", picture_beside(Some(p), self.render_size.0, self.render_size.1).map(|q| q.display().to_string()).unwrap_or_default()),
                None => "Save the scene first: the picture goes beside it".into(),
            };
            if ui.add_enabled(has && self.scene_path.is_some(), egui::Button::new(format!("Beside scene{}", waiting(PictureSave::Beside)))).on_hover_text(beside_tip).on_disabled_hover_text("Render, and save the scene first").clicked() {
                self.save_picture(PictureSave::Beside);
            }
        });
        ui.add_space(4.0);

        let below = ui.available_rect_before_wrap();
        let avail = Rect::from_min_max(Pos2::new(panel.left(), below.top()), Pos2::new(panel.right(), below.bottom().max(below.top() + 1.0)));
        let (w, h) = self.render_size;
        let aspect = w as f64 / h as f64;
        let scale = (avail.width() / w as f32).min(avail.height() / h as f32);
        let rect = Rect::from_center_size(avail.center(), Vec2::new(w as f32, h as f32) * scale);
        let resp = ui.allocate_rect(avail, Sense::click_and_drag());
        let p = ui.painter_at(avail);
        // drop shadow + paper
        p.rect_filled(rect.translate(Vec2::new(4.0, 5.0)), 0.0, Color32::from_black_alpha(120));
        if self.paper_tex.as_ref().is_none_or(|(k, _)| *k != self.paper) {
            self.paper_tex = Some((self.paper, ui.ctx().load_texture("paper", self.paper.image(), egui::TextureOptions::LINEAR_REPEAT)));
        }
        if let Some((_, t)) = &self.paper_tex {
            let mut mesh = egui::Mesh::with_texture(t.id());
            mesh.add_rect_with_uv(rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(rect.width() / 256.0, rect.height() / 256.0)), Color32::WHITE);
            p.add(egui::Shape::mesh(mesh));
        }
        // rendered picture
        let has_render = self.render_view.is_some_and(|(v, s)| v == self.view && s == self.render_size) && self.render.as_ref().is_some_and(|j| j.tex.is_some());
        let show_render = self.image_mode != ImageMode::Wireframe && has_render;
        let live_tex = if self.render_stale { self.live.as_ref().and_then(|j| j.id()) } else { None };
        if show_render {
            if let Some(t) = live_tex.or_else(|| self.render.as_ref().and_then(|j| j.id())) {
                p.image(t, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        }
        // overlays (wireframes, guides, selection) are hidden in Rendered mode, except while dragging
        let interacting = self.dragging_object || self.handle_drag.is_some();
        let overlays = self.image_mode != ImageMode::Render || !has_render || interacting || self.render_selection;
        let cam = self.view_camera();
        let to_screen = |(u, v): (f64, f64)| Pos2::new(rect.left() + ((u + 0.5) as f32) * rect.width(), rect.top() + ((0.5 - v) as f32) * rect.height());
        let guides = !show_render;
        if guides && cam.projection == Projection::Perspective {
            let pg = ui.painter_at(rect);
            let c = rect.center();
            let guide = Stroke::new(1.0, Color32::from_rgba_unmultiplied(90, 90, 100, 60));
            for corner in [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()] {
                pg.line_segment([corner, c], guide);
            }
            pg.rect_stroke(Rect::from_center_size(c, Vec2::splat(44.0)), 0.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(70, 90, 220, 150)), StrokeKind::Middle);
            pg.line_segment([c - Vec2::splat(22.0), c + Vec2::splat(22.0)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(70, 90, 220, 90)));
            pg.line_segment([c + Vec2::new(-22.0, 22.0), c + Vec2::new(22.0, -22.0)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(70, 90, 220, 90)));
            let f = cam.forward();
            let flat = v3(f.x, 0.0, f.z).normalized();
            let side = v3(flat.z, 0.0, -flat.x);
            let far = 1.0e5;
            let a = cam.project(cam.position + (flat - side * 3.0) * far, aspect);
            let b = cam.project(cam.position + (flat + side * 3.0) * far, aspect);
            if let (Some(a), Some(b)) = (a, b) {
                pg.line_segment([to_screen(a), to_screen(b)], Stroke::new(1.2, Color32::from_rgb(60, 110, 230)));
            }
        }

        // wireframes
        let draw_all = self.image_mode != ImageMode::Render || !has_render || self.dragging_object;
        let dark = (self.paper.dark() && !show_render) || show_render;
        let base = if dark { Color32::from_rgb(225, 225, 220) } else { Color32::from_rgb(92, 92, 98) };
        let p_clip = ui.painter_at(rect);
        let near_far = (cam.position.length().max(10.0), 600.0);
        let sel_all = self.selected_all();
        // the surfaces below the lights (lights themselves are not surfaces)
        let light_world = World::new(&self.scene);
        for (i, o) in self.scene.objects.iter().enumerate() {
            let selected = sel_all.contains(&i);
            if o.hidden || !(draw_all || (selected && overlays)) {
                continue;
            }
            let col = if selected {
                SELECT_RED
            } else if o.light.is_some() {
                Color32::from_rgb(230, 190, 60)
            } else if o.boolean == crate::engine::scene::Boolean::Negative && o.group != 0 {
                Color32::from_rgb(225, 120, 40)
            } else if o.boolean == crate::engine::scene::Boolean::Intersect && o.group != 0 {
                Color32::from_rgb(60, 170, 90)
            } else {
                base
            };
            if let Some(l) = &o.light {
                // a dashed line down to the surface below shows how high the light hangs
                let lp = o.transform.position;
                let down = crate::engine::math::Ray::new(lp, -Vec3::Y);
                let foot = light_world.nearest(&down, 0.0, f64::INFINITY).map(|h| h.point).or_else(|| (lp.y > 0.0).then(|| v3(lp.x, 0.0, lp.z)));
                if let Some(foot) = foot {
                    if let Some((a, b, _)) = wire::project_segment(&cam, aspect, lp, foot) {
                        let (a, b) = (to_screen(a), to_screen(b));
                        let st = Stroke::new(1.0, col.gamma_multiply(0.8));
                        p_clip.extend(egui::Shape::dashed_line(&[a, b], st, 4.0, 3.0));
                        p_clip.line_segment([b - Vec2::new(5.0, 0.0), b + Vec2::new(5.0, 0.0)], st);
                        p_clip.line_segment([b - Vec2::new(0.0, 3.0), b + Vec2::new(0.0, 3.0)], st);
                    }
                }
                if let Some(c) = cam.project(o.transform.position, aspect) {
                    let c = to_screen(c);
                    p_clip.circle_stroke(c, 7.0, Stroke::new(1.5, col));
                    for k in 0..8 {
                        let a = k as f32 * std::f32::consts::TAU / 8.0;
                        p_clip.line_segment([c + Vec2::angled(a) * 9.0, c + Vec2::angled(a) * 13.0], Stroke::new(1.0, col));
                    }
                    if !matches!(l.kind, LightKind::Point) {
                        let rot = crate::engine::math::Mat3::euler_deg(o.transform.rotation);
                        let tip = o.transform.position + rot.mul_vec(-Vec3::Y) * 6.0;
                        if let Some(t) = cam.project(tip, aspect) {
                            p_clip.line_segment([c, to_screen(t)], Stroke::new(1.0, col));
                        }
                    }
                }
                continue;
            }
            let plane = matches!(o.shape, Shape::Plane);
            if plane && self.view.ortho() && !selected {
                continue;
            }
            let lines = wire::object_lines(o, self.wire_res, cam.position);
            for (a, b) in &lines {
                if !self.show_underground && a.y < -0.01 && b.y < -0.01 && !plane {
                    continue;
                }
                if let Some((pa, pb, z)) = wire::project_segment(&cam, aspect, *a, *b) {
                    let mut c = col;
                    if self.depth_cue && !selected {
                        let f = ((z - near_far.0) / near_far.1).clamp(0.0, 0.8) as f32;
                        c = c.gamma_multiply(1.0 - f);
                    }
                    if plane && !selected {
                        c = c.gamma_multiply(0.28);
                    }
                    p_clip.line_segment([to_screen(pa), to_screen(pb)], Stroke::new(if selected { 1.3 } else { 1.0 }, c));
                }
                if self.wire_shadows && !plane && !show_render && (a.y > 0.0 || b.y > 0.0) {
                    let ga = v3(a.x, 0.0, a.z);
                    let gb = v3(b.x, 0.0, b.z);
                    if let Some((pa, pb, _)) = wire::project_segment(&cam, aspect, ga, gb) {
                        p_clip.line_segment([to_screen(pa), to_screen(pb)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(90, 90, 95, 70)));
                    }
                }
            }
        }
        if overlays {
            self.motion_paths(&p_clip, &cam, aspect, rect);
        }
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_gray(10)), StrokeKind::Outside);
        // save / status notice at the bottom of the document
        let mut open_folder = None;
        let mut close_toast = false;
        if let Some((text, at, path)) = &self.toast {
            if at.elapsed().as_secs() < 12 {
                let r = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.bottom() - 40.0), Vec2::new((rect.width() - 20.0).min(760.0), 30.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
                child.painter().rect_filled(r, 6.0, Color32::from_black_alpha(185));
                child.add_space(10.0);
                child.add(egui::Label::new(RichText::new(text.as_str()).color(Color32::WHITE)).truncate());
                if let Some(pth) = path {
                    if child.button("Open folder").clicked() {
                        open_folder = Some(pth.clone());
                    }
                }
                if child.small_button(icon(&child, Icon::Close)).clicked() {
                    close_toast = true;
                }
            } else {
                close_toast = true;
            }
        }
        if close_toast {
            self.toast = None;
        }
        if let Some(pth) = open_folder {
            show_in_folder(&pth);
        }
        if show_render && self.render_stale && self.image_mode == ImageMode::Render {
            let r = Rect::from_min_size(rect.left_top() + Vec2::new(8.0, 8.0), Vec2::new(330.0, 20.0));
            p.rect_filled(r, 4.0, Color32::from_black_alpha(130));
            p.text(r.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, "Preview of your changes: press Render for full quality", FontId::proportional(12.0), Color32::WHITE);
        }

        // a plop render: its part of the picture, framed, over the wireframe
        let doc_rect = rect;
        let ctx = ui.ctx().clone();
        let mut close_plop = false;
        if let Some((job, part, view, size)) = self.plop.as_mut() {
            if *view == self.view && *size == self.render_size {
                job.poll(&ctx, "plop");
                let screen = Rect::from_min_max(doc_rect.lerp_inside(part.min.to_vec2()), doc_rect.lerp_inside(part.max.to_vec2()));
                let pp = ui.painter_at(doc_rect);
                if let Some(t) = job.id() {
                    pp.image(t, screen, *part, Color32::WHITE);
                }
                pp.rect_stroke(screen, 0.0, Stroke::new(1.0, Color32::from_rgb(70, 90, 220)), StrokeKind::Outside);
                // a close box at the frame's top right corner
                let x = Rect::from_min_size(Pos2::new(screen.right() - 16.0, screen.top()), Vec2::splat(16.0)).intersect(doc_rect);
                let r = ui.interact(x, ui.scope_id().with("plop_close"), Sense::click()).on_hover_text("Remove the plop render (Esc)");
                let fill = if r.hovered() { Color32::from_rgb(200, 60, 50) } else { Color32::from_rgb(70, 90, 220) };
                pp.rect_filled(x, 0.0, fill);
                let (a, b) = (x.shrink(4.0).left_top(), x.shrink(4.0).right_bottom());
                pp.line_segment([a, b], Stroke::new(1.5, Color32::WHITE));
                pp.line_segment([Pos2::new(a.x, b.y), Pos2::new(b.x, a.y)], Stroke::new(1.5, Color32::WHITE));
                close_plop = r.clicked();
            }
        }
        if close_plop {
            self.clear_plop();
        }

        // selection box, stretch / squash handles and chiclets
        let mut chiclet_hit = false;
        let mut handles: Vec<(Pos2, u8)> = Vec::new();
        let mut handle_center = Pos2::ZERO;
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if let Some(i) = self.selected.filter(|i| *i < self.scene.objects.len()).filter(|_| overlays) {
            let o = &self.scene.objects[i];
            let world = World::new(&self.scene);
            // a group gets one box, around all of it, and its handles size all of it
            let unit = self.unit_of(i);
            let grouped = unit.len() > 1;
            let aabb = if grouped { Self::units_box(&world, &unit) } else { world.objs.iter().find(|q| q.index == i).and_then(|q| q.aabb) };
            let pts: Vec<Pos2> = match aabb {
                Some(b) => (0..8)
                    .filter_map(|k| {
                        let c = v3(if k & 1 == 0 { b.min.x } else { b.max.x }, if k & 2 == 0 { b.min.y } else { b.max.y }, if k & 4 == 0 { b.min.z } else { b.max.z });
                        cam.project(c, aspect).map(to_screen)
                    })
                    .collect(),
                None => cam.project(o.transform.position, aspect).map(to_screen).into_iter().collect(),
            };
            if !pts.is_empty() {
                let mut bb = Rect::from_points(&pts);
                if bb.width() < 16.0 {
                    bb = bb.expand2(Vec2::new(8.0, 0.0));
                }
                if bb.height() < 16.0 {
                    bb = bb.expand2(Vec2::new(0.0, 8.0));
                }
                let bb = bb.intersect(rect.shrink(2.0));
                handle_center = bb.center();
                // which local axis runs most left-right on screen: x or z (a group's are the world's)
                let rot = crate::engine::math::Mat3::euler_deg(if grouped { Vec3::ZERO } else { o.transform.rotation });
                let pos = o.transform.position;
                let sx = |axis: Vec3| -> f32 {
                    match (cam.project(pos, aspect), cam.project(pos + rot.mul_vec(axis), aspect)) {
                        (Some(a), Some(b)) => ((b.0 - a.0).abs() / ((b.1 - a.1).abs() + 1e-9)) as f32,
                        _ => 0.0,
                    }
                };
                let side_axis = if sx(Vec3::X) >= sx(Vec3::Z) { 1u8 } else { 4u8 };
                let resizable = aabb.is_some() && (grouped || o.light.is_none());
                for (c, axes) in [
                    (bb.left_top(), 7u8),
                    (bb.right_top(), 7),
                    (bb.left_bottom(), 7),
                    (bb.right_bottom(), 7),
                    (bb.center_top(), 2),
                    (bb.center_bottom(), 2),
                    (bb.left_center(), side_axis),
                    (bb.right_center(), side_axis),
                ] {
                    let hot = resizable && pointer.is_some_and(|q| q.distance(c) < 8.0);
                    let s = if hot { 9.0 } else { 6.0 };
                    p_clip.rect_filled(Rect::from_center_size(c, Vec2::splat(s)), 0.0, if hot { Color32::WHITE } else { SELECT_RED });
                    p_clip.rect_stroke(Rect::from_center_size(c, Vec2::splat(s)), 0.0, Stroke::new(1.0, SELECT_RED), StrokeKind::Outside);
                    if resizable {
                        handles.push((c, axes));
                    }
                }
                // chiclets to the right of the box
                let mut x = (bb.right() + 8.0).min(rect.right() - 22.0);
                let y0 = bb.top().max(rect.top() + 4.0);
                let is_terrain = matches!(o.shape, Shape::Terrain(_));
                let items: Vec<(&str, &str)> = match &o.light {
                    // a light has no material or surface to land
                    Some(l) if !matches!(l.kind, LightKind::Point) => vec![("A", "Light and Object Attributes"), ("T", "Aim: then click where the light should shine"), ("R", ROTATE_TIP)],
                    Some(_) => vec![("A", "Light and Object Attributes")],
                    None if is_terrain => vec![("M", "Edit Material"), ("A", "Object Attributes"), ("E", "Edit Terrain"), ("R", ROTATE_TIP), ("↓", "Land Object")],
                    None if o.particles.is_some() => vec![("M", "Edit Material"), ("A", "Object Attributes"), ("P", "Edit Particles"), ("R", ROTATE_TIP)],
                    None if matches!(o.shape, Shape::Plane) => vec![("M", "Edit Material"), ("A", "Object Attributes"), ("W", "Edit Water (waves)")],
                    None => vec![("M", "Edit Material"), ("A", "Object Attributes"), ("R", ROTATE_TIP), ("↓", "Land Object")],
                };
                if x > rect.right() - 22.0 {
                    x = bb.left() - 26.0;
                }
                for (k, (lab, tip)) in items.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(x, y0 + k as f32 * 21.0), Vec2::new(18.0, 18.0));
                    let cr = chiclet(ui, r, lab);
                    self.hint(&cr, tip);
                    if cr.hovered() || cr.dragged() {
                        chiclet_hit = true;
                    }
                    if *lab == "R" {
                        if cr.hovered() || cr.dragged() {
                            ui.ctx().set_cursor_icon(if cr.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                        }
                        if cr.dragged() {
                            let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl || i.modifiers.command));
                            let axis = if shift { 0 } else if ctrl { 2 } else { 1 };
                            self.rotate_selected(axis, cr.drag_delta().x as f64 * 0.8);
                        }
                    }
                    if cr.clicked() {
                        chiclet_hit = true;
                        match *lab {
                            "M" => self.open_lab_material(),
                            "A" => self.open_lab_attributes(),
                            "E" => self.open_lab_terrain(),
                            "R" => self.toggle_rotate_rings(),
                            "W" => self.open_lab_water(),
                            "P" => self.open_lab_particles(),
                            "T" => {
                                self.aiming_light = true;
                                self.notify("Click where the light should shine (Esc cancels)".into(), None);
                            }
                            _ => self.land_selected(),
                        }
                    }
                }
            }
        }
        let over_handle = pointer.and_then(|q| handles.iter().find(|(c, _)| q.distance(*c) < 8.0).copied());
        if let Some((_, axes)) = over_handle.or(self.handle_drag.map(|h| (Pos2::ZERO, h.axes))) {
            ui.ctx().set_cursor_icon(match axes {
                2 => egui::CursorIcon::ResizeVertical,
                1 | 4 => egui::CursorIcon::ResizeHorizontal,
                _ => egui::CursorIcon::ResizeNwSe,
            });
            self.hint_next = Some(match axes {
                2 => "Drag to stretch or squash the height".into(),
                1 | 4 => "Drag to stretch or squash the width (Shift: all sides)".into(),
                _ => "Drag to scale all sides".into(),
            });
        }

        // the rotation rings come before handles, picking and dragging
        if overlays && !self.plop_armed && !(self.lab_scatter && self.scatter_brush > 0) && self.rotate_rings(ui, &resp, &cam, aspect, rect) {
            return;
        }

        // the scatter brush: dragging paints where copies go, nothing else
        if self.scatter_brush_view(ui, &resp, &cam, aspect, rect) {
            return;
        }

        // plop render armed: a drag draws the rectangle to render, nothing else
        if self.plop_armed {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            self.hint_next = Some("Drag a rectangle to render just that part. Esc cancels".into());
            let to_part = |q: Pos2| Pos2::new(((q.x - rect.left()) / rect.width()).clamp(0.0, 1.0), ((q.y - rect.top()) / rect.height()).clamp(0.0, 1.0));
            if resp.drag_started() {
                self.plop_from = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            }
            if let (Some(a), Some(b)) = (self.plop_from, resp.interact_pointer_pos()) {
                let r = Rect::from_two_pos(a, b).intersect(rect);
                ui.painter_at(rect).rect_stroke(r, 0.0, Stroke::new(1.5, Color32::from_rgb(70, 90, 220)), StrokeKind::Middle);
                if resp.drag_stopped() {
                    self.plop_from = None;
                    self.plop_armed = false;
                    self.start_plop(Rect::from_two_pos(to_part(a), to_part(b)));
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.plop_armed = false;
                self.plop_from = None;
            }
            return;
        }

        // picking, moving and resizing
        if chiclet_hit {
            return;
        }
        let pick = |s: &Self, pos: Pos2| -> Option<usize> {
            if !rect.contains(pos) {
                return None;
            }
            // lights are not surfaces the rays can hit: they are picked by their badge
            let mut light: Option<(f32, usize)> = None;
            for (i, o) in s.scene.objects.iter().enumerate() {
                if o.hidden || o.light.is_none() {
                    continue;
                }
                if let Some(c) = cam.project(o.transform.position, aspect) {
                    let d = to_screen(c).distance(pos);
                    if d < 14.0 && light.is_none_or(|b| d < b.0) {
                        light = Some((d, i));
                    }
                }
            }
            if let Some((_, i)) = light {
                return Some(i);
            }
            let u = ((pos.x - rect.left()) / rect.width()) as f64 - 0.5;
            let v = -(((pos.y - rect.top()) / rect.height()) as f64 - 0.5);
            let ray = cam.ray(u, v, aspect);
            let world = World::new(&s.scene);
            world.nearest(&ray, 0.0, f64::INFINITY).map(|h| h.object)
        };
        // the point in the scene under the pointer: the first surface, else the ground level
        let point_at = |s: &Self, pos: Pos2| -> Option<Vec3> {
            let u = ((pos.x - rect.left()) / rect.width()) as f64 - 0.5;
            let v = -(((pos.y - rect.top()) / rect.height()) as f64 - 0.5);
            let ray = cam.ray(u, v, aspect);
            let world = World::new(&s.scene);
            match world.nearest(&ray, 0.0, f64::INFINITY) {
                Some(h) => Some(h.point),
                None if ray.dir.y < -1e-9 => Some(ray.at(-ray.origin.y / ray.dir.y)),
                None => None,
            }
        };
        // aiming a light: the next click picks where it shines
        if self.aiming_light && !self.selected.and_then(|i| self.scene.objects.get(i)).and_then(|o| o.light.as_ref()).is_some_and(|l| !matches!(l.kind, LightKind::Point)) {
            self.aiming_light = false;
        }
        if self.aiming_light {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            self.hint_next = Some("Click where the light should shine. Esc cancels".into());
            if resp.clicked() {
                let target = resp.interact_pointer_pos().filter(|q| rect.contains(*q)).and_then(|q| point_at(self, q));
                if let (Some(t), Some(i)) = (target, self.selected.filter(|i| *i < self.scene.objects.len())) {
                    let pos = self.scene.objects[i].transform.position;
                    if (t - pos).length() > 1e-6 {
                        self.scene.objects[i].transform.rotation = crate::engine::math::Mat3::aim_deg(t - pos);
                        self.changed();
                    }
                }
                self.aiming_light = false;
            }
            return;
        }
        // Objects > Arrange > Alignment: the next click picks the other object, or a spot on a surface
        if self.selected.is_none() {
            self.tools.picking = None;
        }
        if let Some(want) = self.tools.picking {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            self.hint_next = Some(format!("{}. Esc cancels", want.prompt()));
            if resp.clicked() {
                let at = resp.interact_pointer_pos().filter(|q| rect.contains(*q));
                if let align::Pick::Surface(tilt) = want {
                    // the first surface under the pointer that is not the selection itself,
                    // else the ground level
                    let spot = at.and_then(|q| {
                        let u = ((q.x - rect.left()) / rect.width()) as f64 - 0.5;
                        let v = -(((q.y - rect.top()) / rect.height()) as f64 - 0.5);
                        let ray = cam.ray(u, v, aspect);
                        let moving = self.selected_all();
                        let world = World::new(&self.scene);
                        match world.nearest_except(&ray, 0.0, f64::INFINITY, &|i| moving.contains(&i)) {
                            Some(h) => Some((h.point, h.normal)),
                            None if ray.dir.y < -1e-9 => Some((ray.at(-ray.origin.y / ray.dir.y), Vec3::Y)),
                            None => None,
                        }
                    });
                    match spot {
                        Some((p, n)) => self.place_on_surface(p, n, tilt),
                        None => self.notify("Nothing there to stand on: click a surface or the ground".into(), None),
                    }
                } else if let Some(target) = at.and_then(|q| pick(self, q)) {
                    self.picked_target(want, target);
                }
                self.tools.picking = None;
            }
            return;
        }
        if resp.drag_started() {
            let press = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            if self.pan_tool {
                self.dragging_object = false;
            } else if let Some(g) = press.and_then(|q| self.path_grab_at(&cam, aspect, rect, q)) {
                // a path: a point reshapes it, its line or move handle moves all of it
                self.anim.lab.node_drag = Some(g);
                if self.anim.lab.path != g.path() {
                    self.anim.lab.point = None;
                }
                self.anim.lab.path = g.path();
                self.anim.lab.picked = true;
                if let path_lab::DocGrab::Node(_, i) = g {
                    self.anim.lab.point = Some(i);
                }
            } else if let (Some((hp, axes)), Some(i), Some(pos)) = (press.and_then(|q| handles.iter().find(|(c, _)| q.distance(*c) < 9.0).copied()), self.selected, press) {
                let dir = (hp - handle_center).normalized();
                let start_dist = (pos - handle_center).dot(dir).max(4.0);
                self.handle_drag = Some(HandleDrag { axes, start_scale: self.scene.objects[i].transform.scale, start_dist, center: handle_center, dir });
                // a group grows as one, from the middle of its box
                let unit = self.unit_of(i);
                self.group_drag.clear();
                if unit.len() > 1 {
                    let world = World::new(&self.scene);
                    if let Some(b) = Self::units_box(&world, &unit) {
                        self.group_pivot = (b.min + b.max) * 0.5;
                        self.group_drag = unit.iter().map(|&j| (j, self.scene.objects[j].transform.clone())).collect();
                    }
                }
            } else if let Some(pos) = press {
                let hit = pick(self, pos);
                if let Some(h) = hit.filter(|h| !matches!(self.scene.objects[*h].shape, Shape::Plane)) {
                    self.selected = Some(h);
                    if ui.input(|i| i.modifiers.alt) {
                        self.rotating_object = true;
                    } else {
                        self.dragging_object = true;
                    }
                    self.render_selection = true;
                }
            }
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            if let Some(g) = self.anim.lab.node_drag {
                let shift = ui.input(|i| i.modifiers.shift);
                self.drag_path(g, &cam, aspect, rect, d, shift);
            } else if let (Some(hd), Some(i), Some(pos)) = (self.handle_drag, self.selected, resp.interact_pointer_pos()) {
                let cur = (pos - hd.center).dot(hd.dir);
                let f = (cur / hd.start_dist).clamp(0.02, 50.0) as f64;
                let uniform = hd.axes == 7 || ui.input(|i| i.modifiers.shift);
                if !self.group_drag.is_empty() {
                    let pick = |bit: u8| if uniform || hd.axes & bit != 0 { f } else { 1.0 };
                    self.scale_group_drag(v3(pick(1), pick(2), pick(4)));
                    self.status = format!("Group size {:.0}%", f * 100.0);
                    self.changed();
                } else {
                // at least 0.01 either way: a mirrored object keeps its negative size
                let keep_sign = |v: f64| if v < 0.0 { v.min(-0.01) } else { v.max(0.01) };
                let s0 = hd.start_scale;
                let s = &mut self.scene.objects[i].transform.scale;
                if uniform {
                    *s = s0 * f;
                } else {
                    *s = s0;
                    if hd.axes & 1 != 0 {
                        s.x = keep_sign(s0.x * f);
                    }
                    if hd.axes & 2 != 0 {
                        s.y = keep_sign(s0.y * f);
                    }
                    if hd.axes & 4 != 0 {
                        s.z = keep_sign(s0.z * f);
                    }
                }
                let sc = *s;
                self.status = format!("Size {:.2} x {:.2} x {:.2}", sc.x, sc.y, sc.z);
                self.changed();
                }
            } else if self.rotating_object {
                // Alt+drag: left / right spins around the vertical axis, up / down tilts
                let axis_x = d.y.abs() > d.x.abs() * 1.5;
                if axis_x {
                    self.rotate_selected(0, d.y as f64 * 0.8);
                } else {
                    self.rotate_selected(1, d.x as f64 * 0.8);
                }
            } else if self.pan_tool {
                self.doc_pan.0 += (d.x / rect.width()) as f64 / self.doc_zoom;
                self.doc_pan.1 -= (d.y / rect.height()) as f64 / self.doc_zoom;
                self.changed();
            } else if self.dragging_object {
                if let Some(i) = self.selected {
                    let obj_pos = self.scene.objects[i].transform.position;
                    let shift = ui.input(|i| i.modifiers.shift);
                    let mv = self.drag_vector(&cam, rect, obj_pos, d, shift);
                    for j in self.selected_all() {
                        self.scene.objects[j].transform.position = self.scene.objects[j].transform.position + mv;
                    }
                    self.changed();
                }
            }
        }
        // a press that never became a drag (a plain click) ends here too: left set, the
        // outlines and handles would stay on the rendered picture as if still dragging
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            self.anim.lab.node_drag = None;
            self.dragging_object = false;
            self.rotating_object = false;
            self.handle_drag = None;
            self.group_drag.clear();
        }
        // a click on a path point chooses it (for the Path Lab), leaving the selection alone
        let node_click = resp.clicked().then(|| resp.interact_pointer_pos()).flatten().and_then(|q| self.path_grab_at(&cam, aspect, rect, q));
        if let Some(g) = node_click {
            if self.anim.lab.path != g.path() {
                self.anim.lab.point = None;
            }
            self.anim.lab.path = g.path();
            self.anim.lab.picked = true;
            if let path_lab::DocGrab::Node(_, i) = g {
                self.anim.lab.point = Some(i);
            }
        } else if resp.clicked() {
            // a click elsewhere lets go of the chosen path's move handle
            self.anim.lab.picked = false;
        }
        if resp.clicked() && node_click.is_none() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if rect.contains(pos) {
                    let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl || i.modifiers.command));
                    let hit = pick(self, pos);
                    if ctrl {
                        if let Some(h) = hit.filter(|h| !matches!(self.scene.objects[*h].shape, Shape::Plane)) {
                            let set = self.touching(h);
                            let n = set.len();
                            self.selection = set;
                            self.selected = Some(h);
                            let name = self.scene.objects[h].name.clone();
                            self.notify(format!("Selected {name} and {} object{} touching it", n - 1, if n == 2 { "" } else { "s" }), None);
                        }
                    } else if shift {
                        if let Some(h) = hit {
                            let all = self.selected_all();
                            if all.contains(&h) {
                                // a grouped object leaves the selection with its whole group
                                let unit = self.unit_of(h);
                                self.selection = all.into_iter().filter(|x| !unit.contains(x)).collect();
                                self.selected = self.selection.last().copied();
                            } else {
                                self.selection.push(h);
                                self.selected = Some(h);
                            }
                        }
                    } else {
                        self.selected = hit;
                        self.selection = hit.into_iter().collect();
                    }
                    // selecting in the rendered view shows only the outlines and handles
                    self.render_selection = !self.selection.is_empty();
                }
            }
        }
        if resp.hovered() {
            self.hint_next.get_or_insert_with(|| {
                if self.pan_tool {
                    "Pan: drag the picture".into()
                } else {
                    "Click: select. Shift+click: add / remove. Ctrl+click: object and all it touches. Drag to move, Alt+drag or the R button to rotate, red handles to stretch, Delete removes".into()
                }
            });
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.doc_zoom = (self.doc_zoom * (1.0 + scroll as f64 * 0.002)).clamp(0.1, 20.0);
                self.changed();
            }
        }
    }

    // ---------- object helpers ----------
    fn selected_is_terrain(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| matches!(o.shape, Shape::Terrain(_)))
    }

    /// The selection emits particles.
    pub(super) fn selected_has_particles(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.particles.is_some())
    }

    /// Add a particle emitter in front of the camera: a box the particles fill (rain, snow,
    /// dust, bubbles), starting a little ahead so none sit right at the lens, or a small ball
    /// on the ground that particles spray from (sparks, embers, fountains).
    fn add_particles(&mut self, preset: &str) {
        use crate::engine::particles::{Emit, Particles};
        let Some((p, look)) = Particles::preset(preset) else { return };
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
        let mut o = if p.emit == Emit::Fill {
            let ahead = cam.position + flat * 26.0;
            crate::engine::scene::Object::new(preset, Shape::Cube).at(v3(ahead.x, cam.position.y.max(2.0) + 4.0, ahead.z)).rotated(v3(0.0, flat.x.atan2(flat.z).to_degrees(), 0.0)).scaled(v3(50.0, 24.0, 40.0))
        } else {
            let ahead = cam.position + flat * 16.0;
            crate::engine::scene::Object::new(preset, Shape::Sphere).at(v3(ahead.x, 0.5, ahead.z)).scaled(Vec3::ONE)
        };
        o.material = Particles::material(&look);
        o.particles = Some(p);
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.selection = vec![self.scene.objects.len() - 1];
        self.changed();
        self.open_lab_particles();
    }

    pub(super) fn selected_has_text(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.text.is_some() && matches!(o.shape, Shape::Mesh(_)))
    }

    pub(super) fn selected_has_tree(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.tree.is_some() && matches!(o.shape, Shape::Mesh(_)))
    }

    pub(super) fn selected_has_grass(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.grass.is_some() && matches!(o.shape, Shape::Mesh(_)))
    }

    /// Add a tuft of grass on the ground in front of the camera, and open the Grass Lab.
    fn add_grass(&mut self) {
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
        let mut o = crate::engine::grass::new_object(crate::engine::grass::Grass::default(), 1.0);
        let ahead = cam.position + flat * 8.0;
        o.transform.position = v3(ahead.x, o.transform.scale.y * 0.5, ahead.z);
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.selection = vec![self.scene.objects.len() - 1];
        self.changed();
        self.open_lab_grass();
    }

    pub(super) fn selected_has_rock(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.rock.is_some() && matches!(o.shape, Shape::Mesh(_)))
    }

    /// Add a rock lying on the ground in front of the camera, and open the Rock Lab.
    fn add_rock(&mut self) {
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
        let mut o = crate::engine::rock::new_object(crate::engine::rock::Rock::default(), 3.0);
        let ahead = cam.position + flat * 20.0;
        o.transform.position = v3(ahead.x, o.transform.scale.y * 0.5, ahead.z);
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.selection = vec![self.scene.objects.len() - 1];
        self.changed();
        self.open_lab_rock();
    }

    /// Add a tree standing on the ground in front of the camera, and open the Tree Lab.
    fn add_tree(&mut self) {
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
        let mut o = crate::engine::tree::new_object(crate::engine::tree::Tree::default(), 9.0);
        let ahead = cam.position + flat * 30.0;
        o.transform.position = v3(ahead.x, o.transform.scale.y * 0.5, ahead.z);
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.selection = vec![self.scene.objects.len() - 1];
        self.changed();
        self.open_lab_tree();
    }

    /// Add 3D text standing on the ground in front of the camera, and open its editor.
    fn add_text(&mut self) {
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
        let mut o = match crate::engine::text3d::new_object(crate::engine::text3d::Text3d::default(), 6.0) {
            Ok(o) => o,
            Err(e) => {
                self.notify(e, None);
                return;
            }
        };
        let ahead = cam.position + flat * 30.0;
        // facing the camera, standing on the ground
        o.transform.position = v3(ahead.x, o.transform.scale.y * 0.5, ahead.z);
        o.transform.rotation = v3(0.0, flat.x.atan2(flat.z).to_degrees(), 0.0);
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.selection = vec![self.scene.objects.len() - 1];
        self.changed();
        self.open_lab_text();
    }

    /// The selection is an infinite plane (any plane can have waves).
    pub(super) fn selected_is_plane(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| matches!(o.shape, Shape::Plane))
    }

    /// The selection is a water plane: a plane with waves, a see-through or mirror-like
    /// surface, or a water name.
    fn selected_is_water(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| {
            let n = o.name.to_lowercase();
            matches!(o.shape, Shape::Plane)
                && (o.waves.is_some() || o.material.transparency > 0.0 || o.material.reflection > 0.2 || ["water", "sea", "lake", "ocean", "pond"].iter().any(|w| n.contains(w)))
        })
    }

    /// Every selected object, primary included.
    fn selected_all(&self) -> Vec<usize> {
        let n = self.scene.objects.len();
        let v: Vec<usize> = self.selection.iter().copied().filter(|i| *i < n).collect();
        let mut v = self.with_groups(v);
        if let Some(p) = self.selected.filter(|p| *p < n) {
            if !v.contains(&p) {
                v = vec![p];
            }
        } else {
            v.clear();
        }
        // a grouped object always brings its whole group
        self.with_groups(v)
    }

    /// Code that sets only `selected` (create, select palette, labs...) makes a single selection.
    fn sync_selection(&mut self) {
        self.selection = self.selected_all();
        if self.selected.is_some_and(|p| p >= self.scene.objects.len()) {
            self.selected = None;
        }
    }

    /// The clicked object and every object touching it (boxes overlapping, and for terrains the
    /// other object reaching the terrain surface). Ground / water planes and lights are left out.
    fn touching(&self, h: usize) -> Vec<usize> {
        let world = World::new(&self.scene);
        let prep = |i: usize| world.objs.iter().find(|q| q.index == i);
        let Some(a) = prep(h).and_then(|q| q.aabb) else { return vec![h] };
        let size = |b: &crate::engine::geometry::Aabb| (b.max - b.min).max_comp();
        // height of terrain `t` at world (x, z), if (x, z) lies over it
        let terrain_y = |t: usize, x: f64, z: f64| -> Option<f64> {
            let q = prep(t)?;
            let Shape::Terrain(hf) = &self.scene.objects[t].shape else { return None };
            if hf.symmetric {
                return None;
            }
            let l = q.inv.mul_vec(v3(x, 0.0, z) - q.pos);
            let (lx, lz) = (l.x + 0.5, l.z + 0.5);
            if !(0.0..=1.0).contains(&lx) || !(0.0..=1.0).contains(&lz) {
                return None;
            }
            let s = (hf.n - 1) as f64;
            let (gx, gz) = (lx * s, lz * s);
            let (i0, j0) = (gx.floor() as usize, gz.floor() as usize);
            let (fx, fz) = (gx - i0 as f64, gz - j0 as f64);
            let hgt = hf.get(i0, j0) * (1.0 - fx) * (1.0 - fz) + hf.get(i0 + 1, j0) * fx * (1.0 - fz) + hf.get(i0, j0 + 1) * (1.0 - fx) * fz + hf.get(i0 + 1, j0 + 1) * fx * fz;
            Some((q.m.mul_vec(v3(l.x, hgt, l.z)) + q.pos).y)
        };
        let mut out = vec![h];
        for (j, o) in self.scene.objects.iter().enumerate() {
            if j == h || o.hidden || o.light.is_some() || matches!(o.shape, Shape::Plane) {
                continue;
            }
            let Some(b) = prep(j).and_then(|q| q.aabb) else { continue };
            let tol = 0.02 * size(&a).min(size(&b)) + 0.05;
            let overlap = (0..3).all(|k| a.min[k] - tol <= b.max[k] && b.min[k] - tol <= a.max[k]);
            if !overlap {
                continue;
            }
            // a terrain's box is much bigger than its surface: require contact with the surface
            let ta = matches!(self.scene.objects[h].shape, Shape::Terrain(_));
            let tb = matches!(o.shape, Shape::Terrain(_));
            let contact = |t: usize, other: &crate::engine::geometry::Aabb| {
                let c = (other.min + other.max) * 0.5;
                let e = (other.max - other.min) * 0.4;
                let pts = [(c.x, c.z), (c.x - e.x, c.z - e.z), (c.x + e.x, c.z - e.z), (c.x - e.x, c.z + e.z), (c.x + e.x, c.z + e.z)];
                let ys: Vec<f64> = pts.iter().filter_map(|(x, z)| terrain_y(t, *x, *z)).collect();
                if ys.is_empty() {
                    // symmetric lattice or outside the grid: fall back to the box test
                    return true;
                }
                ys.iter().any(|y| other.min.y <= y + tol && other.max.y >= y - tol)
            };
            let touching = match (ta, tb) {
                (true, false) => contact(h, &b),
                (false, true) => contact(j, &a),
                _ => true,
            };
            if touching {
                out.push(j);
            }
        }
        out
    }

    /// Turn every selected object around one of its own axes (0 = X tilt, 1 = Y spin, 2 = Z roll).
    fn rotate_selected(&mut self, axis: usize, degrees: f64) {
        if degrees == 0.0 {
            return;
        }
        let wrap = |a: f64| {
            let r = (a + 180.0).rem_euclid(360.0) - 180.0;
            if r == -180.0 { 180.0 } else { r }
        };
        for unit in self.selected_units() {
            if unit.len() > 1 {
                // a group turns as one, around the middle of its box
                self.rotate_unit(&unit, axis, degrees);
                continue;
            }
            let r = &mut self.scene.objects[unit[0]].transform.rotation;
            match axis {
                0 => r.x = wrap(r.x + degrees),
                1 => r.y = wrap(r.y + degrees),
                _ => r.z = wrap(r.z + degrees),
            }
        }
        if let Some(i) = self.selected {
            let r = self.scene.objects[i].transform.rotation;
            self.status = format!("Rotation X {:.0}°  Y {:.0}°  Z {:.0}°", r.x, r.y, r.z);
        }
        self.changed();
    }

    fn duplicate(&mut self) {
        let all = self.selected_all();
        if all.is_empty() {
            return;
        }
        let base = self.scene.objects.iter().map(|o| o.group).max().unwrap_or(0);
        // copied groups (Group Objects) stay together too, apart from the originals
        let abase = self.scene.objects.iter().map(|o| o.assembly).max().unwrap_or(0);
        let shift = all.iter().map(|&i| self.scene.objects[i].transform.scale.x).fold(2.0, f64::max);
        let mut new_sel = Vec::new();
        for &i in &all {
            let mut o = self.scene.objects[i].clone();
            o.name = format!("{} copy", o.name);
            o.move_by(v3(shift, 0.0, 0.0));
            if o.group != 0 {
                o.group += base;
            }
            if o.assembly != 0 {
                o.assembly += abase;
            }
            self.scene.objects.push(o);
            new_sel.push(self.scene.objects.len() - 1);
        }
        self.selected = new_sel.last().copied();
        self.selection = new_sel;
        self.changed();
    }

    /// Copy every selected object to the clipboard (Ctrl+C).
    fn copy_selected(&mut self) {
        let all = self.selected_all();
        if all.is_empty() {
            return;
        }
        self.clipboard = all.iter().map(|&i| self.scene.objects[i].clone()).collect();
        self.pastes = 0;
        let n = self.clipboard.len();
        self.clipboard_note = Some(format!("Vista Forge: {}", count_label(n, &self.clipboard)));
        self.notify(format!("Copied {}", count_label(n, &self.clipboard)), None);
    }

    /// Copy the selection, then remove it (Ctrl+X).
    fn cut_selected(&mut self) {
        if self.selected_all().is_empty() {
            return;
        }
        self.copy_selected();
        self.close_object_labs();
        self.delete_selected();
        let n = self.clipboard.len();
        self.notify(format!("Cut {}", count_label(n, &self.clipboard)), None);
    }

    /// Add the clipboard's objects to the scene and select them (Ctrl+V). Each paste lands a
    /// step further to the side, so copies never hide exactly on top of each other; boolean
    /// groups stay together but get new numbers, apart from the originals.
    fn paste(&mut self) {
        if self.clipboard.is_empty() {
            return;
        }
        self.pastes += 1;
        // a step of the widest object; melting metaballs reach past their surface, so twice
        // that, or the copy would melt into the original
        let width = |o: &crate::engine::scene::Object| o.transform.scale.x.abs() * if matches!(&o.shape, Shape::Blob(b) if b.melt) { 2.0 } else { 1.0 };
        let step = self.clipboard.iter().map(width).fold(2.0, f64::max) * self.pastes as f64;
        let base = self.scene.objects.iter().map(|o| o.group).max().unwrap_or(0);
        // copied groups (Group Objects) stay together too, apart from the originals
        let abase = self.scene.objects.iter().map(|o| o.assembly).max().unwrap_or(0);
        let mut new_sel = Vec::new();
        for o in self.clipboard.clone() {
            let mut o = o;
            // planes stretch to the horizon: moving them sideways does nothing useful
            if !matches!(o.shape, Shape::Plane) {
                o.move_by(v3(step, 0.0, 0.0));
            }
            if o.group != 0 {
                o.group += base;
            }
            if o.assembly != 0 {
                o.assembly += abase;
            }
            self.scene.objects.push(o);
            new_sel.push(self.scene.objects.len() - 1);
        }
        self.selected = new_sel.last().copied();
        self.selection = new_sel;
        self.changed();
        let n = self.clipboard.len();
        self.notify(format!("Pasted {}", count_label(n, &self.clipboard)), None);
    }

    /// Close the editor windows that work on the selected object (it is about to go away).
    fn close_object_labs(&mut self) {
        self.lab_material = false;
        self.lab_terrain = false;
        self.lab_landscape = false;
        self.lab_water = false;
        self.lab_particles = false;
        self.lab_text = false;
        self.lab_tree = false;
        self.lab_rock = false;
        self.lab_grass = false;
        self.shape_lab = None;
        self.lab_attributes = false;
        self.lab_snapshot = None;
    }

    fn delete_selected(&mut self) {
        let mut all = self.selected_all();
        if all.is_empty() {
            return;
        }
        all.sort_unstable();
        for &i in all.iter().rev() {
            self.scene.objects.remove(i);
        }
        self.selected = None;
        self.selection.clear();
        self.changed();
    }

    // ---------- scene files ----------

    fn document_settings(&self) -> crate::engine::scene_file::Document {
        crate::engine::scene_file::Document {
            width: self.render_size.0,
            height: self.render_size.1,
            sampling: self.sampling,
            antialias: self.antialias,
            soft_shadows: self.soft_shadows,
            caustics: self.caustics,
            gi: self.gi,
            path_traced: self.gi_path,
            path: self.path_settings,
            denoise: self.denoise,
            denoise_strength: self.denoise_strength,
            keep_noisy: self.keep_noisy,
            progressive: self.progressive,
            adaptive: self.adaptive,
            motion_blur: self.motion_blur,
            shutter: self.shutter,
        }
    }

    /// Put a new scene in place of the current one and reset everything that showed the old one.
    fn replace_scene(&mut self, scene: Scene, path: Option<std::path::PathBuf>, name: String) {
        if let Some(j) = self.render.take() {
            j.cancel();
        }
        if let Some(j) = self.live.take() {
            j.cancel();
        }
        self.scene = scene;
        self.selected = None;
        self.render_view = None;
        self.render_stale = false;
        self.render_selection = false;
        self.pending_save = None;
        self.view = ViewKind::Camera;
        self.doc_zoom = 1.0;
        self.doc_pan = (0.0, 0.0);
        self.image_mode = ImageMode::Wireframe;
        self.lab_material = false;
        self.lab_terrain = false;
        self.lab_landscape = false;
        self.lab_water = false;
        self.lab_particles = false;
        self.lab_text = false;
        self.lab_tree = false;
        self.lab_rock = false;
        self.lab_grass = false;
        self.shape_lab = None;
        self.lab_attributes = false;
        self.lab_snapshot = None;
        self.scene_path = path;
        self.scene_name = name;
        self.sky_changed();
        self.scene_modified = false;
        self.anim_reset();
        self.history.reset(&self.scene);
    }

    /// Ask before throwing away unsaved changes. Returns true when it is fine to go on.
    fn confirm_discard(&mut self) -> bool {
        if !self.scene_modified {
            return true;
        }
        let answer = rfd::MessageDialog::new()
            .set_title("Unsaved changes")
            .set_description(format!("Save the changes to \"{}\" first?", self.scene_name))
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show();
        match answer {
            rfd::MessageDialogResult::Yes => {
                self.save_scene(false);
                !self.scene_modified
            }
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }

    fn open_scene_dialog(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open scene")
            .add_filter("All scenes", &["vfscene", "json", "br3", "brc", "obp"])
            .add_filter("Vista Forge scene (JSON)", &["vfscene", "json"])
            .add_filter("Bryce 3D scene", &["br3"])
            .add_filter("Bryce 2 scene", &["brc"])
            .add_filter("Bryce object presets", &["obp"]);
        if let Some(dir) = self.scene_path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_path(&path);
        }
    }

    /// Open our JSON scenes, or import Bryce scene and preset files.
    fn open_path(&mut self, path: &std::path::Path) {
        let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let native = |p: &std::path::Path| crate::engine::scene_file::load(p);
        match ext.as_str() {
            "br3" | "brc" | "obp" => self.import_original(path, name),
            "obj" | "gltf" | "glb" | "stl" => self.import_model(path),
            "vfscene" | "json" => match native(path) {
                Ok((scene, doc)) => self.loaded_native(scene, doc, path, name),
                Err(e) => self.notify(e, None),
            },
            _ => match native(path) {
                Ok((scene, doc)) => self.loaded_native(scene, doc, path, name),
                Err(_) => self.import_original(path, name),
            },
        }
    }

    fn loaded_native(&mut self, scene: Scene, doc: crate::engine::scene_file::Document, path: &std::path::Path, name: String) {
        self.render_size = (doc.width, doc.height);
        self.sampling = doc.sampling;
        self.antialias = doc.antialias;
        self.soft_shadows = doc.soft_shadows;
        self.caustics = doc.caustics;
        self.gi = doc.gi.min(3);
        (self.gi_path, self.path_settings) = (doc.path_traced, doc.path);
        (self.denoise, self.denoise_strength, self.keep_noisy) = (doc.denoise, doc.denoise_strength, doc.keep_noisy);
        self.progressive = doc.progressive;
        self.adaptive = doc.adaptive;
        self.motion_blur = doc.motion_blur;
        self.shutter = doc.shutter.clamp(0.0, 1.0);
        let n = scene.objects.len();
        self.replace_scene(scene, Some(path.to_path_buf()), name.clone());
        crate::library::remember_scene(path);
        self.notify(format!("Opened {name} ({n} objects)"), None);
    }

    fn import_original(&mut self, path: &std::path::Path, name: String) {
        match crate::engine::bryce_file::import_scene(path) {
            Ok((mut scene, mut notes)) => {
                scene.after_load();
                // pictures the importer decoded go to the Pictures folder, so the scene keeps them
                notes.extend(crate::library::keep_object_pictures(&mut scene.objects));
                // the picture keeps the size the original document was set up for
                if let Some(size) = crate::engine::bryce_file::document_size(path) {
                    self.render_size = size;
                }
                let n = scene.objects.len();
                // an imported file becomes a new, unsaved scene; saving writes our JSON format
                self.replace_scene(scene, None, format!("{name} (imported)"));
                self.scene_modified = true;
                self.import_notes = notes;
                self.lab_notes = !self.import_notes.is_empty();
                let extra = if self.import_notes.is_empty() { String::new() } else { format!(", {} notes", self.import_notes.len()) };
                self.notify(format!("Imported {name}: {n} objects{extra}. Save Scene stores it as a .vfscene file."), None);
            }
            Err(e) => self.notify(format!("Could not import {name}: {e}"), None),
        }
    }

    fn save_scene(&mut self, ask_path: bool) {
        let path = match (&self.scene_path, ask_path) {
            (Some(p), false) => p.clone(),
            _ => {
                let mut stem = self.scene_name.trim_end_matches(" (imported)").to_string();
                if let Some(dot) = stem.rfind('.') {
                    stem.truncate(dot);
                }
                if stem.is_empty() || stem == "Opening scene" {
                    stem = "My scene".into();
                }
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Save scene")
                    .set_file_name(format!("{stem}.{}", crate::engine::scene_file::EXTENSION))
                    .add_filter("Vista Forge scene (JSON)", &[crate::engine::scene_file::EXTENSION, "json"]);
                if let Some(dir) = self.scene_path.as_ref().and_then(|p| p.parent()) {
                    dialog = dialog.set_directory(dir);
                }
                let Some(mut p) = dialog.save_file() else {
                    self.notify("Save cancelled.".into(), None);
                    return;
                };
                if p.extension().is_none() {
                    p.set_extension(crate::engine::scene_file::EXTENSION);
                }
                p
            }
        };
        match crate::engine::scene_file::save(&path, &self.scene, &self.document_settings()) {
            Ok(()) => {
                self.scene_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.scene_path = Some(path.clone());
                self.scene_modified = false;
                crate::library::remember_scene(&path);
                self.notify(format!("Saved scene to {}", path.display()), Some(path));
            }
            Err(e) => self.notify(e, None),
        }
    }

    /// Show or hide the document toolbar, and remember it (except in screenshot mode).
    fn toggle_toolbar(&mut self) {
        self.toolbar_hidden = !self.toolbar_hidden;
        if self.screenshot.is_none() {
            save_interface(&InterfaceSettings { toolbar_hidden: self.toolbar_hidden });
        }
    }

    /// Ctrl+O / Ctrl+S / Ctrl+Shift+S, Ctrl+T (the toolbar), files dropped on the window, and the
    /// window title.
    fn file_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let save_as = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)));
        let save = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::S)));
        let open = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::O)));
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::T))) {
            self.toggle_toolbar();
        }
        if save_as {
            self.save_scene(true);
        } else if save {
            self.save_scene(false);
        }
        if open {
            self.open_scene_dialog();
        }
        // Delete / Backspace removes the selected object (not while typing in a text field)
        let typing = ctx.egui_wants_keyboard_input();
        // R shows or hides the rotation rings
        if !typing && self.selected.is_some() && ctx.input(|i| i.modifiers.is_none() && i.key_pressed(Key::R)) {
            self.toggle_rotate_rings();
        }
        if !typing && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.aiming_light || self.tools.picking.is_some() {
                // Esc first cancels aiming or an alignment pick, keeping the selection
                self.aiming_light = false;
                self.tools.picking = None;
            } else if self.rings_on {
                // then hides the rotation rings
                self.rings_on = false;
                self.ring_drag = None;
            } else if self.plop.is_some() && !self.plop_armed {
                // then removes a plop render, keeping the selection
                self.clear_plop();
            } else {
                self.selected = None;
                self.selection.clear();
            }
        }
        // Ctrl+C / Ctrl+X / Ctrl+V on objects (text fields keep their own copy and paste).
        // The window system turns these keys into copy / cut / paste events: Ctrl+V only
        // arrives as a paste of the system clipboard's text (or picture), and not at all when it
        // holds neither. Copying objects therefore puts a note there; both forms are checked.
        if !typing {
            let (copy, cut, paste) = ctx.input(|i| {
                let cmd = i.modifiers.command;
                let has = |f: &dyn Fn(&egui::Event) -> bool| i.events.iter().any(f);
                (
                    has(&|e| matches!(e, egui::Event::Copy)) || (cmd && i.key_pressed(Key::C)),
                    has(&|e| matches!(e, egui::Event::Cut)) || (cmd && i.key_pressed(Key::X)),
                    has(&|e| matches!(e, egui::Event::Paste(_) | egui::Event::PasteImage(_))) || (cmd && i.key_pressed(Key::V)),
                )
            });
            if cut {
                self.cut_selected();
            } else if copy {
                self.copy_selected();
            }
            if paste {
                self.paste();
            }
        }
        if let Some(note) = self.clipboard_note.take() {
            ctx.copy_text(note);
        }
        let delete = !typing && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
        if delete {
            if let Some(i) = self.selected.filter(|i| *i < self.scene.objects.len()) {
                let n = self.selected_all().len();
                let name = if n > 1 { format!("{n} objects") } else { self.scene.objects[i].name.clone() };
                self.delete_selected();
                self.lab_material = false;
                self.lab_terrain = false;
                self.lab_landscape = false;
                self.lab_water = false;
                self.lab_particles = false;
                self.lab_text = false;
                self.lab_tree = false;
                self.lab_rock = false;
                self.lab_grass = false;
                self.shape_lab = None;
                self.lab_attributes = false;
                self.notify(format!("Deleted \"{name}\""), None);
            }
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        let (objects, dropped): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(crate::object_file::EXTENSION)));
        for o in &objects {
            self.import_object_file(o);
        }
        let (models, scenes): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| p.extension().is_some_and(|e| crate::engine::obj::MODEL_EXTENSIONS.iter().any(|m| e.eq_ignore_ascii_case(m))));
        for m in &models {
            self.import_model(m);
        }
        if let Some(p) = scenes.first() {
            if self.confirm_discard() {
                self.open_path(p);
            }
        }
        self.group_shortcuts(ctx);
        let title = format!("Vista Forge - {}{}", self.scene_name, if self.scene_modified { " *" } else { "" });
        if title != self.window_title {
            self.window_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    fn notes_window(&mut self, ctx: &egui::Context) {
        if !self.lab_notes {
            return;
        }
        let mut open = true;
        egui::Window::new("Import notes")
            .open(&mut open)
            .default_pos(Pos2::new(900.0, 160.0))
            .default_size(Vec2::new(420.0, 260.0))
            .show(ctx, |ui| {
                ui.label("These parts of the original file could not be carried over exactly:");
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for n in &self.import_notes {
                        ui.label(format!("• {n}"));
                    }
                });
            });
        if !open {
            self.lab_notes = false;
        }
    }

}

/// After a lens change from `before`: a field of view that suits the new lens (a fisheye
/// wants 180 degrees, a normal lens can't go past 179).
pub(super) fn lens_defaults(cam: &mut Camera, before: Projection) {
    match cam.projection {
        Projection::Fisheye if cam.fov < 120.0 => cam.fov = 180.0,
        Projection::Perspective if before == Projection::Fisheye || cam.fov > 150.0 => cam.fov = 60.0,
        _ => {}
    }
}

/// "\"Sphere 1\"" for one object, "3 objects" for several.
fn count_label(n: usize, objs: &[crate::engine::scene::Object]) -> String {
    match objs {
        [one] => format!("\"{}\"", one.name),
        _ => format!("{n} objects"),
    }
}

/// Tooltip of the R button beside a selected object.
const ROTATE_TIP: &str = "Rotate: click (or press R) for the rotation rings, then drag a ring to turn the selection (Shift: 15° steps). Dragging this button left / right spins it too: Shift tilts (X), Ctrl rolls (Z). Alt+drag on the object spins it as well.";

/// Which Selection-palette type an object belongs to (its icon key).
fn object_type(o: &crate::engine::scene::Object) -> &'static str {
    if let Some(l) = &o.light {
        return match l.kind {
            LightKind::Point => "Radial Light",
            LightKind::Spot { .. } => "Spotlight",
            LightKind::Pyramid { .. } => "Pyramid Spotlight",
            LightKind::Square => "Square Spotlight",
            LightKind::Parallel => "Parallel Light",
        };
    }
    match &o.shape {
        Shape::Plane => "Ground Plane",
        Shape::Terrain(hf) if hf.symmetric && o.name.starts_with("Stone") => "Stone",
        Shape::Terrain(hf) if hf.symmetric => "Symmetrical Lattice",
        Shape::Terrain(_) => "Terrain",
        Shape::Sphere => "Sphere",
        Shape::Torus { .. } => "Torus",
        Shape::Cylinder => "Cylinder",
        Shape::Cube => "Cube",
        Shape::Pyramid => "Pyramid",
        Shape::Cone => "Cone",
        Shape::Disc => "2D Disk H",
        Shape::Square => "2D Face H",
        Shape::Mesh(_) | Shape::Blob(_) => "Model",
        Shape::Instances(_) => "Scattered copies",
    }
}

fn color_swatch(ui: &mut egui::Ui, c: &mut Vec3) -> bool {
    let mut a = [c.x as f32, c.y as f32, c.z as f32];
    let changed = ui.color_edit_button_rgb(&mut a).changed();
    if changed {
        *c = v3(a[0] as f64, a[1] as f64, a[2] as f64);
    }
    changed
}

/// Glyphs for the Edit palette tiles.
fn edit_glyph(p: &egui::Painter, r: Rect, kind: &str, axis: usize) {
    let c = r.center();
    let s = Stroke::new(1.4, TEXT);
    let axis_col = [Color32::from_rgb(220, 90, 80), Color32::from_rgb(110, 200, 100), Color32::from_rgb(100, 140, 230), TEXT][axis.min(3)];
    let dir = [Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0), Vec2::new(0.7, 0.5), Vec2::new(0.7, -0.7)][axis.min(3)];
    match kind {
        "resize" => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 0.0, s, StrokeKind::Middle);
            p.arrow(c, dir * 11.0, Stroke::new(1.4, axis_col));
            if axis == 3 {
                p.arrow(c, -dir * 11.0, Stroke::new(1.4, axis_col));
            }
        }
        "rotate" => {
            let pts: Vec<Pos2> = (0..14).map(|i| c + Vec2::angled(i as f32 * 0.4) * 9.0).collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.4, axis_col)));
            p.text(c, Align2::CENTER_CENTER, ["X", "Y", "Z"][axis.min(2)], FontId::proportional(9.0), TEXT);
        }
        "move" => {
            p.arrow(c - dir * 9.0, dir * 18.0, Stroke::new(1.6, axis_col));
        }
        "ground" => {
            p.line_segment([c + Vec2::new(-11.0, 9.0), c + Vec2::new(11.0, 9.0)], s);
            p.rect_stroke(Rect::from_center_size(c + Vec2::new(0.0, -2.0), Vec2::splat(9.0)), 0.0, s, StrokeKind::Middle);
            p.arrow(c + Vec2::new(0.0, -12.0), Vec2::new(0.0, 6.0), Stroke::new(1.2, axis_col));
        }
        _ => {
            p.circle_stroke(c, 9.0, s);
            p.circle_filled(c, 2.5, axis_col);
        }
    }
}

/// Glyphs for the Display palette.
fn display_glyph(p: &egui::Painter, r: Rect, kind: &str) {
    let c = r.center();
    let s = Stroke::new(1.2, TEXT);
    match kind {
        "min" => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::new(14.0, 11.0)), 1.0, s, StrokeKind::Middle);
            p.rect_filled(Rect::from_center_size(c, Vec2::new(6.0, 5.0)), 0.0, TEXT);
        }
        "paper" => {
            p.rect_filled(Rect::from_center_size(c, Vec2::new(14.0, 14.0)), 1.0, Color32::from_rgb(200, 196, 184));
            p.line_segment([c + Vec2::new(-5.0, -2.0), c + Vec2::new(5.0, -2.0)], Stroke::new(1.0, Color32::from_gray(120)));
            p.line_segment([c + Vec2::new(-5.0, 2.0), c + Vec2::new(5.0, 2.0)], Stroke::new(1.0, Color32::from_gray(120)));
        }
        "cue" => {
            for k in 0..4 {
                let a = 255 - k * 55;
                p.line_segment([c + Vec2::new(-7.0, -6.0 + k as f32 * 4.0), c + Vec2::new(7.0, -6.0 + k as f32 * 4.0)], Stroke::new(1.3, Color32::from_gray(a as u8)));
            }
        }
        "shadow" => {
            p.circle_stroke(c + Vec2::new(0.0, -3.0), 5.0, s);
            p.add(egui::Shape::ellipse_filled(c + Vec2::new(2.0, 7.0), Vec2::new(7.0, 2.0), Color32::from_gray(90)));
        }
        "under" => {
            p.line_segment([c + Vec2::new(-9.0, 0.0), c + Vec2::new(9.0, 0.0)], s);
            p.circle_stroke(c + Vec2::new(0.0, 3.0), 5.0, Stroke::new(1.0, Color32::from_gray(110)));
        }
        "res" => {
            for k in -1..=1 {
                p.line_segment([c + Vec2::new(k as f32 * 4.0, -7.0), c + Vec2::new(k as f32 * 4.0, 7.0)], s);
                p.line_segment([c + Vec2::new(-7.0, k as f32 * 4.0), c + Vec2::new(7.0, k as f32 * 4.0)], s);
            }
        }
        "zin" | "zout" => {
            p.circle_stroke(c + Vec2::new(-2.0, -2.0), 6.0, s);
            p.line_segment([c + Vec2::new(2.5, 2.5), c + Vec2::new(8.0, 8.0)], Stroke::new(2.0, TEXT));
            p.line_segment([c + Vec2::new(-5.0, -2.0), c + Vec2::new(1.0, -2.0)], s);
            if kind == "zin" {
                p.line_segment([c + Vec2::new(-2.0, -5.0), c + Vec2::new(-2.0, 1.0)], s);
            }
        }
        "pan" => {
            for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                p.arrow(c, d * 8.0, s);
            }
        }
        _ => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::new(14.0, 11.0)), 0.0, s, StrokeKind::Middle);
            p.line_segment([c + Vec2::new(-7.0, 5.5), c + Vec2::new(7.0, -5.5)], s);
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-7.0, -5.5), c + Vec2::new(7.0, -5.5), c + Vec2::new(-7.0, 5.5)], Color32::from_rgb(120, 140, 170), Stroke::NONE));
        }
    }
}

/// Open the file manager at `path`: a file is shown selected in its folder, a folder is opened.
fn show_in_folder(path: &std::path::Path) {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let file = path.is_file();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer");
        if file {
            // Explorer wants /select,"C:\a b\c.png": with arg() the whole "/select,..." would be
            // quoted as one piece whenever the path has a space, and Explorer then opens
            // Documents instead
            c.raw_arg(format!("/select,\"{}\"", path.display()));
        } else {
            c.arg(&path);
        }
        let _ = c.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let mut c = std::process::Command::new("open");
        if file {
            c.arg("-R");
        }
        let _ = c.arg(&path).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let dir = if file { path.parent().map(|p| p.to_path_buf()).unwrap_or(path.clone()) } else { path.clone() };
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

/// Save a window's screenshot as a picture (screenshot mode).
pub(crate) fn save_shot(img: &egui::ColorImage, path: &str) {
    let [w, h] = img.size;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for p in &img.pixels {
        rgba.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
    }
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = image::save_buffer(path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
        eprintln!("could not save screenshot: {e}");
    }
}

/// Where Save image sends the rendered picture.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PictureSave {
    /// Through a "Save as" window.
    Ask,
    /// Next to the scene file, named with the scene and the size.
    Beside,
    /// Beside the scene, then made the desktop wallpaper.
    Wallpaper,
}

/// `name-3840x2160.png`, from a scene's name ("Untitled" scenes become "vista-forge").
fn picture_name(scene_name: &str, w: u32, h: u32) -> String {
    let stem = std::path::Path::new(scene_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let stem = if stem.trim().is_empty() || stem.eq_ignore_ascii_case("untitled") { "vista-forge".to_string() } else { stem };
    format!("{stem}-{w}x{h}.png")
}

/// The picture next to a saved scene: `Valley.vfscene` gives `Valley-3840x2160.png`.
fn picture_beside(scene: Option<&std::path::Path>, w: u32, h: u32) -> Option<std::path::PathBuf> {
    let scene = scene?;
    let name = scene.file_name()?.to_string_lossy().to_string();
    Some(scene.with_file_name(picture_name(&name, w, h)))
}

#[cfg(test)]
mod picture_save_tests {
    use super::*;

    #[test]
    fn pictures_go_beside_the_scene_with_their_size() {
        let p = picture_beside(Some(std::path::Path::new("/scenes/Above the Clouds.vfscene")), 3840, 2160).unwrap();
        assert_eq!(p, std::path::Path::new("/scenes/Above the Clouds-3840x2160.png"));
        assert_eq!(picture_beside(None, 10, 10), None);
        assert_eq!(picture_name("Untitled", 1179, 2556), "vista-forge-1179x2556.png");
    }
}

/// Interface choices remembered between runs (interface.json in the data folder).
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct InterfaceSettings {
    toolbar_hidden: bool,
}

fn interface_file() -> std::path::PathBuf {
    crate::library::data_dir().join("interface.json")
}

fn load_interface() -> InterfaceSettings {
    std::fs::read_to_string(interface_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_interface(s: &InterfaceSettings) {
    let f = interface_file();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(f, text);
    }
}
