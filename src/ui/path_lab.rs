//! The Path Lab: draw motion paths in 3D (from the top, the front and the side) and put
//! objects and the camera on them, with the frames their ride starts and ends.
//!
//! Double-click in a view to add a point, drag points and handles to shape the path, drag the
//! background to look elsewhere and scroll to zoom. Right-click a point for more.

use super::labs::lab_frame;
use super::widgets::*;
use super::StudioApp;
use crate::engine::animation as anim;
use crate::engine::math::{v3, Vec3};
use crate::engine::path::{Facing, Follow, MotionPath, PathPoint, PRESETS};
use crate::engine::scene::Shape;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Point(usize),
    /// A handle of a point: the incoming one (true) or the outgoing one.
    Handle(usize, bool),
    Pan,
}

pub struct PathLab {
    pub open: bool,
    /// The path being edited (index in the scene's paths) and its chosen point.
    pub path: usize,
    pub point: Option<usize>,
    grab: Option<Grab>,
    /// The point a right-click menu is for.
    menu: Option<usize>,
    /// What the views look at, and how many pixels a world unit takes.
    centre: Vec3,
    scale: f64,
    /// Frame the views on the path (or the scene) before drawing.
    fit: bool,
    /// What of a path is being dragged in the document.
    pub node_drag: Option<DocGrab>,
    /// A path was chosen in the document: its move handle shows there.
    pub picked: bool,
}

/// What of a path the document's pointer takes hold of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DocGrab {
    /// A point (path, point).
    Node(usize, usize),
    /// The whole path along one axis (path, 0 = x, 1 = y, 2 = z), by its move handle.
    Axis(usize, usize),
    /// The whole path, freely: by its line or the middle of its move handle.
    Whole(usize),
}

impl DocGrab {
    pub fn path(self) -> usize {
        match self {
            DocGrab::Node(k, _) | DocGrab::Axis(k, _) | DocGrab::Whole(k) => k,
        }
    }
}

impl Default for PathLab {
    fn default() -> Self {
        PathLab { open: false, path: 0, point: None, grab: None, menu: None, centre: Vec3::ZERO, scale: 4.0, fit: true, node_drag: None, picked: false }
    }
}

/// The views: name and the world axes across and up (0 = x, 1 = y, 2 = z).
const VIEWS: [(&str, (usize, usize)); 3] = [("Top", (0, 2)), ("Front", (0, 1)), ("Right side", (2, 1))];
const AXIS: [&str; 3] = ["x", "y", "z"];
const VIEW_SIZE: Vec2 = Vec2::new(330.0, 250.0);
/// Colours paths get by themselves, one after another: clearly different from each other and
/// from the wireframe's greys, the selection red and the camera blue.
const PALETTE: [(u8, u8, u8); 8] = [(20, 160, 70), (205, 40, 170), (235, 125, 0), (0, 160, 200), (130, 70, 220), (170, 150, 0), (0, 140, 130), (225, 60, 90)];

/// The colour a path is drawn in: its own, or one picked from its id.
pub(super) fn path_color(p: &MotionPath) -> Color32 {
    match p.color {
        Some(c) => super::to_c32(c),
        None => {
            let (r, g, b) = PALETTE[(p.id.max(1) as usize - 1) % PALETTE.len()];
            Color32::from_rgb(r, g, b)
        }
    }
}
const RIDER: Color32 = Color32::from_rgb(235, 130, 20);

fn get(v: Vec3, i: usize) -> f64 {
    [v.x, v.y, v.z][i]
}

fn add(v: &mut Vec3, i: usize, d: f64) {
    set(v, i, get(*v, i) + d);
}

fn set(v: &mut Vec3, i: usize, x: f64) {
    match i {
        0 => v.x = x,
        1 => v.y = x,
        _ => v.z = x,
    }
}

/// A grid step about 40 pixels apart, in round numbers.
fn grid_step(units_per_px: f64) -> f64 {
    let want = units_per_px * 40.0;
    let p = 10f64.powf(want.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|k| k * p).find(|&s| s >= want).unwrap_or(10.0 * p)
}

impl StudioApp {
    pub(super) fn open_path_lab(&mut self) {
        self.anim.lab.open = true;
        self.anim.lab.fit = true;
        self.anim.shown = true;
    }

    /// After a path or a ride changed: riders move to where they now are, and it can be undone.
    fn path_changed(&mut self) {
        let t = self.anim.time;
        self.set_time(t);
        self.changed();
    }

    fn current_path(&self) -> Option<&MotionPath> {
        self.scene.animation.paths.get(self.anim.lab.path)
    }

    fn current_path_mut(&mut self) -> Option<&mut MotionPath> {
        self.scene.animation.paths.get_mut(self.anim.lab.path)
    }

    /// Add a path (a new id and a name not taken yet) and edit it.
    fn add_path(&mut self, mut p: MotionPath) {
        let paths = &mut self.scene.animation.paths;
        p.id = paths.iter().map(|q| q.id).max().unwrap_or(0) + 1;
        let base = p.name.clone();
        let mut n = 1;
        while paths.iter().any(|q| q.name == p.name) {
            n += 1;
            p.name = format!("{base} {n}");
        }
        paths.push(p);
        self.anim.lab.path = paths.len() - 1;
        self.anim.lab.point = None;
        self.anim.lab.fit = true;
        self.path_changed();
    }

    /// Where a new ready-made path goes: round the selected object, or on the ground ahead
    /// of the camera.
    fn new_path_place(&self) -> (Vec3, f64) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            let s = o.transform.scale;
            return (o.transform.position, (s.x.abs().max(s.z.abs()) * 3.0).max(12.0));
        }
        let cam = &self.scene.camera;
        let f = cam.forward();
        let flat = v3(f.x, 0.0, f.z);
        let flat = if flat.length() < 1e-6 { Vec3::Z } else { flat.normalized() };
        let at = cam.position + flat * 30.0;
        (v3(at.x, 1.0, at.z), 16.0)
    }

    /// Take everything riding path `id` off it.
    fn unride(&mut self, id: u32) {
        let a = &self.scene.animation;
        for o in &mut self.scene.objects {
            if o.follow.as_ref().is_some_and(|f| f.path == id) {
                anim::detach_object(a, o);
            }
        }
        if self.scene.animation.camera_follow.as_ref().is_some_and(|f| f.path == id) {
            anim::detach_camera(&mut self.scene);
        }
    }

    /// Frame the views on the path, or on the scene when the path has no points yet.
    fn fit_path_views(&mut self) {
        let mut pts: Vec<Vec3> = self.current_path().map(|p| p.points.iter().map(|q| q.at).collect()).unwrap_or_default();
        if pts.len() < 2 {
            pts.extend(self.scene.objects.iter().filter(|o| !o.hidden && !matches!(o.shape, Shape::Plane)).map(|o| o.transform.position));
            pts.push(self.scene.camera.position);
        }
        let (mut lo, mut hi) = (Vec3::splat(f64::INFINITY), Vec3::splat(f64::NEG_INFINITY));
        for q in &pts {
            lo = v3(lo.x.min(q.x), lo.y.min(q.y), lo.z.min(q.z));
            hi = v3(hi.x.max(q.x), hi.y.max(q.y), hi.z.max(q.z));
        }
        if !lo.x.is_finite() {
            (lo, hi) = (Vec3::splat(-20.0), Vec3::splat(20.0));
        }
        let size = hi - lo;
        let mut scale = f64::INFINITY;
        for (_, (a, b)) in VIEWS {
            let (ea, eb) = (get(size, a).max(10.0), get(size, b).max(10.0));
            scale = scale.min((VIEW_SIZE.x as f64 * 0.8 / ea).min(VIEW_SIZE.y as f64 * 0.75 / eb));
        }
        let lab = &mut self.anim.lab;
        lab.centre = (lo + hi) * 0.5;
        lab.scale = scale.clamp(0.02, 400.0);
        lab.fit = false;
    }

    pub(super) fn path_lab(&mut self, ctx: &egui::Context) {
        let n = self.scene.animation.paths.len();
        if self.anim.lab.path >= n {
            self.anim.lab.path = n.saturating_sub(1);
            self.anim.lab.point = None;
        }
        if self.current_path().is_some_and(|p| self.anim.lab.point.is_some_and(|i| i >= p.points.len())) {
            self.anim.lab.point = None;
        }
        if self.anim.lab.fit {
            self.fit_path_views();
        }
        let mut open = true;
        egui::Window::new("Path Lab")
            .frame(lab_frame())
            .open(&mut open)
            .default_pos(Pos2::new(200.0, 80.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(260.0);
                        self.path_panel(ui);
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            self.path_view(ui, 0);
                            self.path_view(ui, 1);
                        });
                        ui.horizontal(|ui| {
                            self.path_view(ui, 2);
                            self.path_camera_view(ui);
                        });
                        ui.label(
                            RichText::new("Double-click to add a point after the chosen one. Drag points and the handles of smooth points; drag empty space to look around, scroll to zoom. Double-click a point to switch corner / curve; right-click it for more.")
                                .small()
                                .color(TEXT_DIM),
                        );
                    });
                });
            });
        if !open {
            self.anim.lab.open = false;
        }
    }

    /// The list of paths, the chosen path's settings and what rides it.
    fn path_panel(&mut self, ui: &mut egui::Ui) {
        let fps = self.scene.animation.fps.max(1.0);
        let mut changed = false;
        ui.label(RichText::new("Paths").strong());
        let mut pick = None;
        egui::ScrollArea::vertical().id_salt("path-list").max_height(100.0).show(ui, |ui| {
            for (k, p) in self.scene.animation.paths.iter().enumerate() {
                let riders = self.scene.objects.iter().filter(|o| o.follow.as_ref().is_some_and(|f| f.path == p.id)).count()
                    + usize::from(self.scene.animation.camera_follow.as_ref().is_some_and(|f| f.path == p.id));
                let label = if riders > 0 { format!("{}  ({riders} riding)", p.name) } else { p.name.clone() };
                if ui.selectable_label(k == self.anim.lab.path, label).clicked() {
                    pick = Some(k);
                }
            }
            if self.scene.animation.paths.is_empty() {
                ui.label(RichText::new("No paths yet: make one from a shape, or double-click in a view to start drawing one.").small().color(TEXT_DIM));
            }
        });
        if let Some(k) = pick {
            self.anim.lab.path = k;
            self.anim.lab.point = None;
            self.anim.lab.fit = true;
        }
        let has = self.current_path().is_some();
        ui.horizontal(|ui| {
            if ui.button("New").on_hover_text("An empty path: double-click in the views to draw it").clicked() {
                self.add_path(MotionPath { name: "Path".into(), ..MotionPath::default() });
            }
            ui.menu_button(("Shape", icon(ui, Icon::Caret)), |ui| {
                ui.label(RichText::new("Round the selected object, or ahead of the camera").small().color(TEXT_DIM));
                for name in PRESETS {
                    if ui.button(name).clicked() {
                        let (c, r) = self.new_path_place();
                        if let Some(p) = MotionPath::preset(name, c, r) {
                            self.add_path(p);
                        }
                        ui.close();
                    }
                }
            });
            if ui.add_enabled(has, egui::Button::new("Copy")).clicked() {
                if let Some(mut p) = self.current_path().cloned() {
                    p.color = None;
                    for q in &mut p.points {
                        q.at.x += 4.0;
                    }
                    self.add_path(p);
                }
            }
            if ui.add_enabled(has, egui::Button::new("Delete")).on_hover_text("Delete the path; what rides it stays where it is now").clicked() {
                if let Some(id) = self.current_path().map(|p| p.id) {
                    self.unride(id);
                    self.scene.animation.paths.retain(|p| p.id != id);
                    self.anim.lab.point = None;
                    self.anim.lab.fit = true;
                    changed = true;
                }
            }
        });
        let Some(path) = self.scene.animation.paths.get_mut(self.anim.lab.path) else {
            if changed {
                self.path_changed();
            }
            return;
        };
        let id = path.id;
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Name");
            changed |= ui.add(egui::TextEdit::singleline(&mut path.name).desired_width(120.0)).changed();
            // its colour: picked by itself, or chosen
            let c = path_color(path);
            let mut rgb = [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0];
            if ui.color_edit_button_rgb(&mut rgb).on_hover_text("The colour the path is drawn in").changed() {
                path.color = Some(v3(rgb[0] as f64, rgb[1] as f64, rgb[2] as f64));
                changed = true;
            }
            if ui.add_enabled(path.color.is_some(), egui::Button::new("Auto").small()).on_hover_text("A colour picked by itself, different from the other paths").clicked() {
                path.color = None;
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut path.closed, "Closed loop").on_hover_text("The last point joins the first").changed();
            ui.label(RichText::new(format!("{} points, {:.1} long", path.points.len(), path.bake().length())).color(TEXT_DIM));
        });
        ui.horizontal(|ui| {
            if ui.button("All curves").on_hover_text("Every point smooth, with automatic handles").clicked() {
                path.points.iter_mut().for_each(|q| {
                    q.smooth = true;
                    q.auto = true;
                });
                changed = true;
            }
            if ui.button("All corners").on_hover_text("Straight lines from point to point").clicked() {
                path.points.iter_mut().for_each(|q| q.smooth = false);
                changed = true;
            }
            if ui.button("Reverse").on_hover_text("Ride the path the other way").clicked() {
                path.points.reverse();
                for q in &mut path.points {
                    q.handle = -q.handle;
                }
                changed = true;
            }
        });
        // the whole path: move, turn, size
        ui.label(RichText::new("Whole path").strong());
        let c = path.centre();
        let mut moved = c;
        ui.horizontal(|ui| {
            ui.label("Middle");
            for (k, name) in AXIS.iter().enumerate() {
                let mut x = get(moved, k);
                if ui.add(egui::DragValue::new(&mut x).speed(0.2).prefix(format!("{name} ")).max_decimals(1)).changed() {
                    set(&mut moved, k, x);
                }
            }
        });
        if (moved - c).length() > 0.0 {
            let d = moved - c;
            path.points.iter_mut().for_each(|q| q.at = q.at + d);
            changed = true;
        }
        ui.horizontal(|ui| {
            for (turn_icon, label, turn, size) in [(Some(Icon::TurnLeft), "15°", 15.0, 1.0), (Some(Icon::TurnRight), "15°", -15.0, 1.0), (None, "Smaller", 0.0, 1.0 / 1.15), (None, "Bigger", 0.0, 1.15)] {
                let clicked = match turn_icon {
                    Some(i) => ui.button((icon(ui, i), label)).clicked(),
                    None => ui.button(label).clicked(),
                };
                if clicked {
                    path.transform(turn, size);
                    changed = true;
                }
            }
            if ui.button("Fit views").clicked() {
                self.anim.lab.fit = true;
            }
        });
        // the chosen point
        if let Some(i) = self.anim.lab.point.filter(|&i| i < path.points.len()) {
            ui.separator();
            let count = path.points.len();
            let mut delete = false;
            let q = &mut path.points[i];
            ui.label(RichText::new(format!("Point {} of {count}", i + 1)).strong());
            ui.horizontal(|ui| {
                for (k, name) in AXIS.iter().enumerate() {
                    let mut x = get(q.at, k);
                    if ui.add(egui::DragValue::new(&mut x).speed(0.1).prefix(format!("{name} ")).max_decimals(2)).changed() {
                        set(&mut q.at, k, x);
                        changed = true;
                    }
                }
            });
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut q.smooth, "Curve").on_hover_text("A smooth curve through the point; off: a sharp corner").changed();
                if ui.add_enabled(q.smooth && !q.auto, egui::Button::new("Auto handle")).on_hover_text("Let the handle follow the neighbouring points again").clicked() {
                    q.auto = true;
                    changed = true;
                }
                if ui.button("Delete point").clicked() {
                    delete = true;
                }
            });
            if delete {
                path.points.remove(i);
                self.anim.lab.point = None;
                changed = true;
            }
        }
        // what rides it
        ui.separator();
        ui.label(RichText::new("Riding this path").strong());
        let frames = self.scene.animation.frames() as i64;
        let names: Vec<String> = self.scene.objects.iter().map(|o| o.name.clone()).collect();
        let length = self.current_path().map_or(0.0, |p| p.bake().length());
        let ride_ui = |ui: &mut egui::Ui, f: &mut Follow, camera: bool| -> (bool, bool) {
            let mut c = false;
            let mut off = false;
            ui.horizontal(|ui| {
                ui.label("Starts at frame");
                let mut a = (f.start * fps).round() as i64;
                if ui.add(egui::DragValue::new(&mut a).range(0..=frames * 20)).on_hover_text("The frame it leaves the first point").changed() {
                    let end = f.end_on(length);
                    f.start = a as f64 / fps;
                    if f.speed.is_none() && end <= f.start {
                        f.end = f.start + 1.0;
                    }
                    c = true;
                }
                c |= ui.checkbox(&mut f.ease, "Ease").on_hover_text("Start slowly and slow down at the end (the speed is then the average)").changed();
            });
            // how long the ride takes: until a frame, or at a speed
            ui.horizontal(|ui| {
                if ui.radio(f.speed.is_none(), "Ends at frame").on_hover_text("It reaches the end of the path at this frame, however long the path is").clicked() && f.speed.is_some() {
                    f.end = f.end_on(length);
                    f.speed = None;
                    c = true;
                }
                let mut b = (f.end_on(length) * fps).round() as i64;
                if ui.add_enabled(f.speed.is_none(), egui::DragValue::new(&mut b).range(0..=frames * 20)).changed() {
                    f.end = b as f64 / fps;
                    c = true;
                }
            });
            ui.horizontal(|ui| {
                if ui.radio(f.speed.is_some(), "Speed").on_hover_text("It travels at this speed: reshaping the path changes when it arrives, not how fast it goes").clicked() && f.speed.is_none() {
                    let span = (f.end - f.start).max(1.0 / fps);
                    f.speed = Some((length / span).max(0.01));
                    c = true;
                }
                let mut v = f.speed.unwrap_or(length / (f.end - f.start).max(1.0 / fps));
                if ui.add_enabled(f.speed.is_some(), egui::DragValue::new(&mut v).range(0.01..=10000.0).speed(0.1).max_decimals(2).suffix(" units/s")).changed() {
                    f.speed = Some(v.max(0.01));
                    c = true;
                }
            });
            let end = f.end_on(length);
            let info = if f.speed.is_some() {
                format!("Reaches the end at frame {} ({:.1} s)", (end * fps).round(), end)
            } else {
                format!("{:.1} units/s{}", length / (end - f.start).max(1e-6), if f.ease { " on average" } else { "" })
            };
            ui.label(RichText::new(info).small().color(TEXT_DIM));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("facing", camera, f.path)).selected_text(f.facing.label()).show_ui(ui, |ui| {
                    for fc in Facing::ALL {
                        c |= ui.selectable_value(&mut f.facing, fc, fc.label()).changed();
                    }
                });
                if ui.small_button("Off path").on_hover_text("Leave the path, staying where it is at its keys").clicked() {
                    off = true;
                }
            });
            if camera {
                ui.horizontal(|ui| {
                    ui.label("Look at");
                    let shown = f.look_at.clone().unwrap_or_else(|| "(where it is going)".into());
                    egui::ComboBox::from_id_salt("cam-look").selected_text(shown).width(160.0).show_ui(ui, |ui| {
                        c |= ui.selectable_value(&mut f.look_at, None, "(where it is going)").changed();
                        for n in &names {
                            c |= ui.selectable_value(&mut f.look_at, Some(n.clone()), n).changed();
                        }
                    });
                });
            }
            (c, off)
        };
        let mut off_objects = Vec::new();
        let mut any = false;
        for (i, o) in self.scene.objects.iter_mut().enumerate() {
            let Some(f) = o.follow.as_mut().filter(|f| f.path == id) else { continue };
            any = true;
            ui.group(|ui| {
                ui.label(RichText::new(&o.name).color(RIDER).strong());
                let (c, off) = ride_ui(ui, f, false);
                changed |= c;
                if off {
                    off_objects.push(i);
                }
            });
        }
        let mut camera_off = false;
        if let Some(f) = self.scene.animation.camera_follow.as_mut().filter(|f| f.path == id) {
            any = true;
            ui.group(|ui| {
                ui.label(RichText::new("Camera").color(Color32::from_rgb(50, 90, 220)).strong());
                let (c, off) = ride_ui(ui, f, true);
                changed |= c;
                camera_off = off;
            });
        }
        if !any {
            ui.label(RichText::new("Nothing yet. Select objects in the scene and put them on the path.").small().color(TEXT_DIM));
        }
        for i in off_objects {
            anim::detach_object(&self.scene.animation, &mut self.scene.objects[i]);
            changed = true;
        }
        if camera_off {
            anim::detach_camera(&mut self.scene);
            changed = true;
        }
        let usable = self.current_path().is_some_and(|p| p.points.len() >= 2);
        let sel = self.selected_all();
        let ride = Follow { path: id, start: 0.0, end: self.scene.animation.length, ..Follow::default() };
        ui.horizontal(|ui| {
            let r = ui
                .add_enabled(usable && !sel.is_empty(), egui::Button::new("Put selected on path"))
                .on_hover_text("The selected objects ride the path from the first frame to the last; their keys still turn and size them")
                .on_disabled_hover_text(if usable { "Select objects in the scene first" } else { "The path needs two points or more" });
            if r.clicked() {
                for &i in &sel {
                    let a = &self.scene.animation;
                    let o = &mut self.scene.objects[i];
                    anim::detach_object(a, o);
                    anim::attach_object(a, o, ride.clone());
                }
                changed = true;
            }
            if ui.add_enabled(usable, egui::Button::new("Put camera on path")).on_hover_text("The camera flies along the path, looking where it is going").clicked() {
                anim::detach_camera(&mut self.scene);
                anim::attach_camera(&mut self.scene, Follow { facing: Facing::TurnTilt, ..ride.clone() });
                changed = true;
            }
        });
        if changed {
            self.path_changed();
        }
    }

    /// One flat view of the paths, the objects and the camera.
    fn path_view(&mut self, ui: &mut egui::Ui, k: usize) {
        let (name, (ax, ay)) = VIEWS[k];
        let (rect, resp) = ui.allocate_exact_size(VIEW_SIZE, Sense::click_and_drag());
        let (centre, scale) = (self.anim.lab.centre, self.anim.lab.scale);
        let c = rect.center();
        let to_s = |v: Vec3| Pos2::new(c.x + ((get(v, ax) - get(centre, ax)) * scale) as f32, c.y - ((get(v, ay) - get(centre, ay)) * scale) as f32);
        let from_s = |q: Pos2| (get(centre, ax) + (q.x - c.x) as f64 / scale, get(centre, ay) - (q.y - c.y) as f64 / scale);
        {
            let p = ui.painter_at(rect);
            well(&p, rect);
            p.rect_filled(rect.shrink(2.0), 0.0, Color32::from_rgb(238, 238, 241));
            // grid, with the axes (and the ground, in the side views) darker
            let step = grid_step(1.0 / scale);
            let (x0, y1) = from_s(rect.left_top());
            let (x1, y0) = from_s(rect.right_bottom());
            let mut g = (x0 / step).floor() * step;
            while g <= x1 {
                let x = c.x + ((g - get(centre, ax)) * scale) as f32;
                let col = if g.abs() < step * 1e-6 { Color32::from_gray(150) } else { Color32::from_gray(218) };
                p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, col));
                g += step;
            }
            let mut g = (y0 / step).floor() * step;
            while g <= y1 {
                let y = c.y - ((g - get(centre, ay)) * scale) as f32;
                let col = if g.abs() < step * 1e-6 { Color32::from_gray(150) } else { Color32::from_gray(218) };
                p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, col));
                g += step;
            }
            p.text(rect.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, name, FontId::proportional(12.0), TEXT);
            p.text(rect.right_bottom() - Vec2::new(6.0, 4.0), Align2::RIGHT_BOTTOM, format!("{} →  {} ↑   grid {step}", AXIS[ax], AXIS[ay]), FontId::proportional(10.0), TEXT_DIM);
            // the scene's objects as dots, riders in orange, the selection in red
            let sel = self.selected_all();
            for (i, o) in self.scene.objects.iter().enumerate() {
                if o.hidden || matches!(o.shape, Shape::Plane) {
                    continue;
                }
                let q = to_s(o.transform.position);
                if !rect.contains(q) {
                    continue;
                }
                let rider = o.follow.is_some();
                let col = if sel.contains(&i) { SELECT_RED } else if rider { RIDER } else { Color32::from_gray(120) };
                p.circle_filled(q, if rider || sel.contains(&i) { 3.5 } else { 2.5 }, col);
                if rider || sel.contains(&i) {
                    p.text(q + Vec2::new(5.0, -2.0), Align2::LEFT_BOTTOM, &o.name, FontId::proportional(9.5), col);
                }
            }
            // the camera: a blue dot looking along its line of sight
            let cam = &self.scene.camera;
            let cp = to_s(cam.position);
            let f = cam.forward();
            let (fa, fb) = (get(f, ax) as f32, -get(f, ay) as f32);
            let len = (fa * fa + fb * fb).sqrt();
            let blue = Color32::from_rgb(50, 90, 220);
            if len > 1e-3 {
                p.line_segment([cp, cp + Vec2::new(fa, fb) / len * 16.0], Stroke::new(2.0, blue));
            }
            p.circle_filled(cp, 4.0, blue);
            // the paths
            let lab = &self.anim.lab;
            for (pk, path) in self.scene.animation.paths.iter().enumerate() {
                let pts: Vec<Pos2> = path.polyline().into_iter().map(to_s).collect();
                let current = pk == lab.path;
                let colour = path_color(path);
                let st = Stroke::new(if current { 2.0 } else { 1.2 }, if current { colour } else { colour.gamma_multiply(0.55) });
                p.add(egui::Shape::line(pts, st));
                if !current {
                    continue;
                }
                let hs = path.handles();
                for (i, q) in path.points.iter().enumerate() {
                    let s = to_s(q.at);
                    let chosen = lab.point == Some(i);
                    let col = if chosen { SELECT_RED } else { colour };
                    if chosen && q.smooth {
                        let (a, b) = (to_s(q.at - hs[i]), to_s(q.at + hs[i]));
                        p.line_segment([a, b], Stroke::new(1.0, Color32::from_gray(90)));
                        for h in [a, b] {
                            p.circle_filled(h, 3.5, Color32::WHITE);
                            p.circle_stroke(h, 3.5, Stroke::new(1.2, SELECT_RED));
                        }
                    }
                    if q.smooth {
                        p.circle_filled(s, if chosen { 5.0 } else { 4.0 }, col);
                    } else {
                        p.rect_filled(Rect::from_center_size(s, Vec2::splat(if chosen { 9.0 } else { 7.0 })), 0.0, col);
                    }
                    if i == 0 {
                        p.text(s + Vec2::new(6.0, 2.0), Align2::LEFT_TOP, "start", FontId::proportional(9.0), colour);
                    }
                }
            }
        }
        // ---- interaction ----
        let lab_path = self.anim.lab.path;
        let points: Vec<Vec3> = self.current_path().map(|p| p.points.iter().map(|q| q.at).collect()).unwrap_or_default();
        let handles: Vec<Vec3> = self.current_path().map(|p| p.handles()).unwrap_or_default();
        let smooth: Vec<bool> = self.current_path().map(|p| p.points.iter().map(|q| q.smooth).collect()).unwrap_or_default();
        let hit_point = |q: Pos2| {
            points.iter().enumerate().map(|(i, a)| (i, to_s(*a).distance(q))).filter(|(_, d)| *d < 8.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
        };
        let chosen = self.anim.lab.point.filter(|&i| i < points.len());
        let hit_handle = |q: Pos2| -> Option<Grab> {
            let i = chosen.filter(|&i| smooth[i])?;
            if to_s(points[i] + handles[i]).distance(q) < 7.0 {
                Some(Grab::Handle(i, false))
            } else if to_s(points[i] - handles[i]).distance(q) < 7.0 {
                Some(Grab::Handle(i, true))
            } else {
                None
            }
        };
        let mut changed = false;
        if resp.drag_started() {
            if let Some(q) = resp.interact_pointer_pos() {
                self.anim.lab.grab = Some(if let Some(h) = hit_handle(q) {
                    h
                } else if let Some(i) = hit_point(q) {
                    self.anim.lab.point = Some(i);
                    Grab::Point(i)
                } else {
                    Grab::Pan
                });
            }
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            let (du, dv) = (d.x as f64 / scale, -d.y as f64 / scale);
            match self.anim.lab.grab {
                Some(Grab::Pan) => {
                    let lab = &mut self.anim.lab;
                    add(&mut lab.centre, ax, -du);
                    add(&mut lab.centre, ay, -dv);
                }
                Some(Grab::Point(i)) => {
                    if let Some(q) = self.current_path_mut().and_then(|p| p.points.get_mut(i)) {
                        add(&mut q.at, ax, du);
                        add(&mut q.at, ay, dv);
                        changed = true;
                    }
                }
                Some(Grab::Handle(i, incoming)) => {
                    if let (Some(m), Some(&h)) = (resp.interact_pointer_pos(), handles.get(i)) {
                        let (u, v) = from_s(m);
                        let at = points[i];
                        let mut nh = h;
                        let sign = if incoming { -1.0 } else { 1.0 };
                        set(&mut nh, ax, (u - get(at, ax)) * sign);
                        set(&mut nh, ay, (v - get(at, ay)) * sign);
                        if let Some(q) = self.current_path_mut().and_then(|p| p.points.get_mut(i)) {
                            q.handle = nh;
                            q.auto = false;
                            q.smooth = true;
                            changed = true;
                        }
                    }
                }
                None => {}
            }
        }
        if resp.drag_stopped() {
            self.anim.lab.grab = None;
        }
        if resp.clicked() {
            self.anim.lab.point = resp.interact_pointer_pos().and_then(hit_point);
        }
        if resp.double_clicked() {
            if let Some(q) = resp.interact_pointer_pos() {
                if let Some(i) = hit_point(q) {
                    if let Some(pt) = self.current_path_mut().and_then(|p| p.points.get_mut(i)) {
                        pt.smooth = !pt.smooth;
                        pt.auto = true;
                        changed = true;
                    }
                } else {
                    // a new point after the chosen one (or at the end), at the depth of its neighbour
                    if self.current_path().is_none() {
                        self.add_path(MotionPath { name: "Path".into(), ..MotionPath::default() });
                    }
                    let (u, v) = from_s(q);
                    let after = self.anim.lab.point;
                    let path = self.current_path_mut().expect("a path");
                    let near = after.and_then(|i| path.points.get(i)).or(path.points.last()).map_or(centre, |p| p.at);
                    let mut at = near;
                    set(&mut at, ax, u);
                    set(&mut at, ay, v);
                    let index = after.map_or(path.points.len(), |i| (i + 1).min(path.points.len()));
                    path.points.insert(index, PathPoint::new(at));
                    self.anim.lab.point = Some(index);
                    changed = true;
                }
            }
        }
        if resp.secondary_clicked() {
            self.anim.lab.menu = resp.interact_pointer_pos().and_then(hit_point);
            if self.anim.lab.menu.is_some() {
                self.anim.lab.point = self.anim.lab.menu;
            }
        }
        let menu = self.anim.lab.menu;
        resp.context_menu(|ui| {
            let Some(i) = menu else {
                ui.label(RichText::new("Right-click a point of the path").color(TEXT_DIM));
                return;
            };
            let Some(path) = self.scene.animation.paths.get_mut(lab_path) else { return };
            if i >= path.points.len() {
                return;
            }
            if ui.radio(path.points[i].smooth, "Curve through this point").clicked() {
                path.points[i].smooth = true;
                changed = true;
                ui.close();
            }
            if ui.radio(!path.points[i].smooth, "Sharp corner").clicked() {
                path.points[i].smooth = false;
                changed = true;
                ui.close();
            }
            if ui.add_enabled(!path.points[i].auto, egui::Button::new("Automatic handle")).clicked() {
                path.points[i].auto = true;
                changed = true;
                ui.close();
            }
            if ui.button("Add a point after this one").clicked() {
                let next = if i + 1 < path.points.len() { path.points[i + 1].at } else { path.points[i].at + (path.points[i].at - path.points[i.saturating_sub(1)].at) * 0.5 + v3(2.0, 0.0, 0.0) };
                path.points.insert(i + 1, PathPoint::new((path.points[i].at + next) * 0.5));
                self.anim.lab.point = Some(i + 1);
                changed = true;
                ui.close();
            }
            ui.separator();
            if ui.button("Delete point").clicked() {
                path.points.remove(i);
                self.anim.lab.point = None;
                changed = true;
                ui.close();
            }
        });
        if resp.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta.y);
            if s != 0.0 {
                // zoom about the pointer
                let lab = &mut self.anim.lab;
                let f = (s as f64 * 0.003).exp();
                if let Some(m) = resp.hover_pos() {
                    let (u, v) = from_s(m);
                    let (ca, cb) = (get(lab.centre, ax), get(lab.centre, ay));
                    set(&mut lab.centre, ax, u + (ca - u) / f);
                    set(&mut lab.centre, ay, v + (cb - v) / f);
                }
                lab.scale = (lab.scale * f).clamp(0.02, 400.0);
            }
        }
        let _ = lab_path;
        if changed {
            self.path_changed();
        }
    }

    /// The fourth view: the paths seen through the scene's camera (looking only).
    fn path_camera_view(&mut self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(VIEW_SIZE, Sense::hover());
        let p = ui.painter_at(rect);
        well(&p, rect);
        p.rect_filled(rect.shrink(2.0), 0.0, Color32::from_rgb(226, 230, 238));
        // the picture's shape inside the view
        let (w, h) = self.render_size;
        let aspect = w as f64 / h as f64;
        let inner = rect.shrink(8.0);
        let size = if (inner.width() / inner.height()) as f64 > aspect { Vec2::new(inner.height() * aspect as f32, inner.height()) } else { Vec2::new(inner.width(), inner.width() / aspect as f32) };
        let pic = Rect::from_center_size(inner.center(), size);
        p.rect_filled(pic, 0.0, Color32::from_rgb(244, 245, 248));
        let cam = &self.scene.camera;
        let to_s = |(u, v): (f64, f64)| Pos2::new(pic.left() + ((u + 0.5) as f32) * pic.width(), pic.top() + ((0.5 - v) as f32) * pic.height());
        let pp = ui.painter_at(pic);
        for o in &self.scene.objects {
            if o.hidden || matches!(o.shape, Shape::Plane) {
                continue;
            }
            if let Some(s) = cam.project(o.transform.position, aspect) {
                pp.circle_filled(to_s(s), 2.5, if o.follow.is_some() { RIDER } else { Color32::from_gray(130) });
            }
        }
        for (pk, path) in self.scene.animation.paths.iter().enumerate() {
            let pts = path.polyline();
            let st = Stroke::new(if pk == self.anim.lab.path { 2.0 } else { 1.2 }, path_color(path));
            for wdw in pts.windows(2) {
                if let Some((a, b, _)) = super::wire::project_segment(cam, aspect, wdw[0], wdw[1]) {
                    pp.line_segment([to_s(a), to_s(b)], st);
                }
            }
        }
        p.text(rect.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, "Through the camera", FontId::proportional(12.0), TEXT);
    }
}
