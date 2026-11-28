//! Labs for the shapes built from settings: the Metaball Lab (soft parts that melt together),
//! and the Lathe and Sweep Labs (a profile spun round an axis, or a shape swept along a path).

use super::labs::{lab_frame, ok_cancel, slider};
use super::widgets::*;
use super::{art, Job, StudioApp};
use crate::engine::blob::{Blob, BlobPart};
use crate::engine::lathe::{Lathe, PathKind, Sweep};
use crate::engine::math::{v3, Mat3, Vec3};
use crate::engine::scene::Shape;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

/// Which shape lab is open.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum ShapeLab {
    Blob,
    Lathe,
    Sweep,
}

/// What the shape labs are in the middle of: the chosen part or point, and the views held
/// still while something is dragged.
#[derive(Default)]
pub(super) struct ShapeEdit {
    /// The chosen metaball part.
    part: usize,
    /// The chosen point of a profile or outline (a handle: doubled points count once).
    point: Option<usize>,
    /// Something is being dragged.
    dragging: bool,
    /// How far the metaball views reach, held while dragging.
    blob_range: Option<f64>,
    /// The profile view (units per pixel, centre x, centre y), held until refitted.
    view: Option<[f64; 3]>,
    /// Snap profile points to the grid.
    snap: bool,
    /// How the preview is turned: round the object and up or down (degrees).
    turn: f64,
    tilt: f64,
}

/// Size of the lab's live preview.
const PREVIEW: Vec2 = Vec2::new(240.0, 240.0);
/// Size of each metaball view.
const PART_VIEW: f32 = 232.0;
/// Size of the profile editor.
const PROFILE_VIEW: Vec2 = Vec2::new(440.0, 400.0);

impl StudioApp {
    pub(super) fn selected_is_blob(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| matches!(o.shape, Shape::Blob(_)))
    }

    pub(super) fn open_lab_blob(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)).filter(|o| matches!(o.shape, Shape::Blob(_))) {
            self.lab_snapshot = Some(o.clone());
            self.shape_lab = Some(ShapeLab::Blob);
            self.shape_preview_dirty = true;
            self.shape_edit = ShapeEdit::default();
        }
    }

    /// Add metaballs standing on the ground in front of the camera, and open the Metaball Lab.
    pub(super) fn add_blob(&mut self) {
        let o = crate::engine::blob::new_object(Blob::default(), 6.0);
        self.place_new(o);
        self.open_lab_blob();
    }

    /// Add one soft ball that melts into other metaballs it comes near.
    pub(super) fn add_metaball(&mut self) {
        let mut o = crate::engine::blob::new_object(Blob::ball(), 4.0);
        o.name = "Metaball".into();
        self.place_new(o);
    }

    /// The shape lab that is open, if any (called every frame).
    pub(super) fn shape_labs(&mut self, ctx: &egui::Context) {
        match self.shape_lab {
            Some(ShapeLab::Blob) => self.blob_lab(ctx),
            Some(ShapeLab::Lathe) | Some(ShapeLab::Sweep) => self.profile_lab(ctx),
            None => {}
        }
    }

    /// Start a new preview render when the shape changed, and show the latest one.
    fn shape_preview(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureId> {
        if self.shape_preview_dirty && self.shape_preview.as_ref().is_none_or(|j| j.done) {
            self.shape_preview_dirty = false;
            let scene = art::shape_scene(&self.scene.objects[i], self.shape_edit.turn, self.shape_edit.tilt);
            self.shape_preview = Some(Job::new(art::render_async(scene, PREVIEW.x as u32, PREVIEW.y as u32, false)));
        }
        if let Some(j) = &mut self.shape_preview {
            j.poll(ctx, "shape_preview");
        }
        self.shape_preview.as_ref().and_then(|j| j.id())
    }

    /// The preview: drag it to turn the object round and look from higher or lower;
    /// double-click to put the view back. Returns whether the view changed.
    fn preview_box(ui: &mut egui::Ui, preview: Option<egui::TextureId>, edit: &mut ShapeEdit) -> bool {
        let (r, resp) = ui.allocate_exact_size(PREVIEW, Sense::click_and_drag());
        well(ui.painter(), r);
        if let Some(id) = preview {
            ui.painter().image(id, r.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        ui.painter().text(r.left_bottom() + Vec2::new(6.0, -5.0), Align2::LEFT_BOTTOM, "Drag to turn, double-click to reset", FontId::proportional(10.0), Color32::from_gray(60));
        let resp = resp.on_hover_cursor(egui::CursorIcon::Grab);
        if resp.double_clicked() {
            edit.turn = 0.0;
            edit.tilt = 0.0;
            return true;
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            if d != Vec2::ZERO {
                edit.turn = (edit.turn + d.x as f64 * 0.8) % 360.0;
                edit.tilt = (edit.tilt + d.y as f64 * 0.5).clamp(-13.0, 70.0);
                return true;
            }
        }
        false
    }

    fn close_shape_lab(&mut self, close: Option<bool>) {
        match close {
            Some(true) => {
                self.shape_lab = None;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.shape_lab = None;
            }
            None => {}
        }
    }

    pub(super) fn selected_has_lathe(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.lathe.is_some() && matches!(o.shape, Shape::Mesh(_)))
    }

    pub(super) fn selected_has_sweep(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.sweep.is_some() && matches!(o.shape, Shape::Mesh(_)))
    }

    pub(super) fn open_lab_profile(&mut self) {
        let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) else { return };
        let lab = if o.lathe.is_some() {
            ShapeLab::Lathe
        } else if o.sweep.is_some() {
            ShapeLab::Sweep
        } else {
            return;
        };
        self.lab_snapshot = Some(o.clone());
        self.shape_lab = Some(lab);
        self.shape_preview_dirty = true;
        self.shape_edit = ShapeEdit::default();
    }

    /// Add a lathe (a vase to start) standing on the ground in front of the camera.
    pub(super) fn add_lathe(&mut self) {
        let o = crate::engine::lathe::new_lathe(Lathe::default(), 5.0);
        self.place_new(o);
        self.open_lab_profile();
    }

    /// Add a sweep (a star extruded, to start) on the ground in front of the camera.
    pub(super) fn add_sweep(&mut self) {
        let o = crate::engine::lathe::new_sweep(Sweep::default(), 4.0);
        self.place_new(o);
        self.open_lab_profile();
    }

    /// Put a new object on the ground in front of the camera and select it.
    fn place_new(&mut self, mut o: crate::engine::scene::Object) {
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
        let ahead = cam.position + flat * 26.0;
        o.transform.position = v3(ahead.x, o.transform.scale.y * 0.5, ahead.z);
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.selection = vec![self.scene.objects.len() - 1];
        self.changed();
    }

    fn profile_lab(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected else { return };
        let Some(o) = self.scene.objects.get(i) else { return };
        let (mut lathe, mut sweep) = (o.lathe.clone(), o.sweep.clone());
        if lathe.is_none() && sweep.is_none() {
            self.shape_lab = None;
            return;
        }
        let (before_l, before_s) = (lathe.clone(), sweep.clone());
        let preview = self.shape_preview(ctx, i);
        let mut edit = std::mem::take(&mut self.shape_edit);
        let mut turned = false;
        let mut close = None;
        let title = if lathe.is_some() { "Lathe Lab" } else { "Sweep Lab" };
        egui::Window::new(title)
            .frame(lab_frame())
            .default_pos(Pos2::new(160.0, 70.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        let (pts, closed, axis) = match (&mut lathe, &mut sweep) {
                            (Some(l), _) => (&mut l.profile, false, true),
                            (_, Some(s)) => (&mut s.outline, true, false),
                            _ => unreachable!(),
                        };
                        point_editor(ui, pts, closed, axis, &mut edit);
                        let help = if axis {
                            "The profile is spun round the blue axis. Click to add a point, drag a point to move it, right-click a point to remove it."
                        } else {
                            "The outline is swept along the path. Click to add a point, drag a point to move it, right-click a point to remove it."
                        };
                        ui.label(RichText::new(help).small().color(TEXT_DIM));
                    });
                    ui.vertical(|ui| {
                        ui.set_width(300.0);
                        if Self::preview_box(ui, preview, &mut edit) {
                            turned = true;
                        }
                        if let Some(l) = &mut lathe {
                            ui.label(RichText::new("Start from").strong());
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Empty").on_hover_text("Just the axis: click in the editor to draw your own profile").clicked() {
                                    *l = Lathe { profile: vec![[0.0, 0.0], [0.0, 2.0]], ..l.clone() };
                                    edit.view = None;
                                    edit.point = None;
                                }
                                for name in crate::engine::lathe::LATHE_PRESETS {
                                    if ui.button(name).clicked() {
                                        if let Some(p) = Lathe::preset(name) {
                                            *l = p;
                                            edit.view = None;
                                            edit.point = None;
                                        }
                                    }
                                }
                            });
                            ui.checkbox(&mut l.smooth, "Smooth curve through the points");
                            let mut segs = l.segments as f64;
                            if slider(ui, "Smoothness round", &mut segs, 6.0..=256.0) {
                                l.segments = segs.round() as u32;
                            }
                            slider(ui, "Spun round (degrees)", &mut l.angle, 10.0..=360.0);
                        }
                        if let Some(s) = &mut sweep {
                            ui.label(RichText::new("Outline").strong());
                            ui.horizontal_wrapped(|ui| {
                                for name in crate::engine::lathe::OUTLINES {
                                    if ui.button(name).clicked() {
                                        if let Some(p) = crate::engine::lathe::outline(name) {
                                            s.outline = p;
                                            edit.view = None;
                                            edit.point = None;
                                        }
                                    }
                                }
                            });
                            ui.checkbox(&mut s.smooth, "Smooth outline");
                            ui.label(RichText::new("Path").strong());
                            ui.horizontal(|ui| {
                                for k in PathKind::ALL {
                                    ui.radio_value(&mut s.path, k, k.label());
                                }
                            });
                            match s.path {
                                PathKind::Straight => {
                                    slider(ui, "Length", &mut s.length, 0.05..=10.0);
                                }
                                PathKind::Arc => {
                                    slider(ui, "Radius", &mut s.radius, 0.3..=10.0);
                                    slider(ui, "How far round", &mut s.amount, 10.0..=360.0);
                                }
                                PathKind::Helix => {
                                    slider(ui, "Radius", &mut s.radius, 0.3..=10.0);
                                    slider(ui, "Turns", &mut s.amount, 0.25..=12.0);
                                    slider(ui, "Rise per turn", &mut s.rise, 0.0..=5.0);
                                }
                                PathKind::Wave => {
                                    slider(ui, "Length", &mut s.length, 0.5..=20.0);
                                    slider(ui, "Waves", &mut s.amount, 0.25..=8.0);
                                    slider(ui, "Sway", &mut s.rise, 0.0..=5.0);
                                }
                            }
                            slider(ui, "Twist (degrees)", &mut s.twist, -720.0..=720.0);
                            slider(ui, "Size at the end", &mut s.end_scale, 0.0..=3.0);
                            let mut segs = s.segments as f64;
                            if slider(ui, "Steps along", &mut segs, 2.0..=400.0) {
                                s.segments = segs.round() as u32;
                            }
                            ui.checkbox(&mut s.caps, "Close the ends");
                        }
                        ui.label(RichText::new("The Materials Composer sets the look; scale the object to size it.").small().color(TEXT_DIM));
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        self.shape_edit = edit;
        if turned {
            self.shape_preview_dirty = true;
        }
        let o = &mut self.scene.objects[i];
        let mut changed = false;
        if let Some(l) = lathe.filter(|l| Some(l) != before_l.as_ref()) {
            crate::engine::lathe::set_lathe(o, l);
            changed = true;
        }
        if let Some(s) = sweep.filter(|s| Some(s) != before_s.as_ref()) {
            crate::engine::lathe::set_sweep(o, s);
            changed = true;
        }
        if changed {
            self.shape_preview_dirty = true;
            self.changed();
        }
        self.close_shape_lab(close);
    }

    fn blob_lab(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected else { return };
        let Some(Shape::Blob(b)) = self.scene.objects.get(i).map(|o| &o.shape) else {
            self.shape_lab = None;
            return;
        };
        let mut b: Blob = (**b).clone();
        let before = b.clone();
        let preview = self.shape_preview(ctx, i);
        let mut edit = std::mem::take(&mut self.shape_edit);
        let mut turned = false;
        edit.part = edit.part.min(b.parts.len().saturating_sub(1));
        let mut close = None;
        egui::Window::new("Metaball Lab")
            .frame(lab_frame())
            .default_pos(Pos2::new(120.0, 60.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                // the views hold still while a part is dragged
                if !edit.dragging || edit.blob_range.is_none() {
                    edit.blob_range = Some(view_range(&b.parts));
                }
                let range = edit.blob_range.unwrap_or(2.0);
                ui.horizontal(|ui| {
                    for (axes, label) in [((0, 1), "Front"), ((2, 1), "Side"), ((0, 2), "Top")] {
                        part_view(ui, &mut b.parts, &mut edit, axes, label, range);
                    }
                });
                ui.label(RichText::new("Click inside a part to choose it, drag to move it. The chosen part is red; dents are blue.").small().color(TEXT_DIM));
                ui.separator();
                ui.horizontal_top(|ui| {
                    if Self::preview_box(ui, preview, &mut edit) {
                        turned = true;
                    }
                    ui.vertical(|ui| {
                        ui.set_width(450.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Start from").strong());
                            for name in crate::engine::blob::PRESETS {
                                if ui.button(name).clicked() {
                                    if let Some(p) = Blob::preset(name) {
                                        let melt = b.melt;
                                        b = p;
                                        b.melt = melt;
                                        edit.part = 0;
                                    }
                                }
                            }
                        });
                        slider(ui, "Blend", &mut b.threshold, 0.05..=0.9);
                        ui.label(RichText::new("How readily the parts melt together: lower blends them into one smooth shape, higher keeps them as separate balls.").small().color(TEXT_DIM));
                        ui.checkbox(&mut b.melt, "Melts into nearby metaballs in the scene")
                            .on_hover_text("Other metaball objects with this on melt into this one where they come close");
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Parts").strong());
                            for k in 0..b.parts.len() {
                                if ui.selectable_label(k == edit.part, format!("{}", k + 1)).clicked() {
                                    edit.part = k;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Add part").on_hover_text("A new part beside the chosen one").clicked() {
                                let mut p = b.parts.get(edit.part).cloned().unwrap_or_default();
                                p.centre = p.centre + v3(p.radii.max_comp() * 0.9, 0.0, 0.0);
                                p.strength = p.strength.abs().max(0.5);
                                b.parts.push(p);
                                edit.part = b.parts.len() - 1;
                            }
                            if ui.add_enabled(b.parts.len() > 1, egui::Button::new("Remove part")).clicked() {
                                b.parts.remove(edit.part);
                                edit.part = edit.part.min(b.parts.len() - 1);
                            }
                        });
                        if let Some(p) = b.parts.get_mut(edit.part) {
                            ui.horizontal(|ui| {
                                ui.label("Position");
                                ui.add(egui::DragValue::new(&mut p.centre.x).speed(0.02).prefix("x ").max_decimals(2));
                                ui.add(egui::DragValue::new(&mut p.centre.y).speed(0.02).prefix("y ").max_decimals(2));
                                ui.add(egui::DragValue::new(&mut p.centre.z).speed(0.02).prefix("z ").max_decimals(2));
                            });
                            let mut size = p.radii.max_comp();
                            if slider(ui, "Size", &mut size, 0.1..=4.0) && size > 0.0 {
                                let k = size / p.radii.max_comp().max(1e-9);
                                p.radii = p.radii * k;
                            }
                            ui.horizontal(|ui| {
                                ui.label("Width");
                                ui.add(egui::DragValue::new(&mut p.radii.x).speed(0.01).range(0.05..=6.0).max_decimals(2));
                                ui.label("Height");
                                ui.add(egui::DragValue::new(&mut p.radii.y).speed(0.01).range(0.05..=6.0).max_decimals(2));
                                ui.label("Depth");
                                ui.add(egui::DragValue::new(&mut p.radii.z).speed(0.01).range(0.05..=6.0).max_decimals(2));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Turn").on_hover_text("Degrees round the X (tip forward), Y (spin) and Z (lean sideways) axes");
                                ui.add(egui::DragValue::new(&mut p.rotation.x).speed(1.0).range(-180.0..=180.0).suffix("° tip"));
                                ui.add(egui::DragValue::new(&mut p.rotation.y).speed(1.0).range(-180.0..=180.0).suffix("° spin"));
                                ui.add(egui::DragValue::new(&mut p.rotation.z).speed(1.0).range(-180.0..=180.0).suffix("° lean"));
                            });
                            let mut dent = p.strength < 0.0;
                            let mut amount = p.strength.abs();
                            slider(ui, "Strength", &mut amount, 0.05..=2.0);
                            ui.checkbox(&mut dent, "Dent: this part pushes the others in instead of adding to them");
                            p.strength = if dent { -amount } else { amount };
                        }
                        ui.label(RichText::new("The Materials Composer sets the look; scale the object to size it.").small().color(TEXT_DIM));
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        self.shape_edit = edit;
        if turned {
            self.shape_preview_dirty = true;
        }
        if b != before {
            crate::engine::blob::rebuild(&mut self.scene.objects[i], b);
            self.shape_preview_dirty = true;
            self.changed();
        }
        self.close_shape_lab(close);
    }
}

/// How far from the middle the metaball views must reach to show every part, with a margin.
fn view_range(parts: &[BlobPart]) -> f64 {
    let mut range: f64 = 1.0;
    for q in parts {
        let h = q.radii.max_comp();
        range = range.max(q.centre.x.abs() + h).max(q.centre.y.abs() + h).max(q.centre.z.abs() + h);
    }
    range * 1.15
}

/// The outline a part's reach makes in a flat view (axes a, b): the 2x2 matrix that turns
/// a unit circle into it.
fn part_ellipse(q: &BlobPart, axes: (usize, usize)) -> [[f64; 2]; 2] {
    let m = Mat3::euler_deg(q.rotation) * Mat3::scale(q.radii);
    // S = P Pt for the two rows of the view; its square root draws the outline
    let row = |i: usize| [m.m[i][0], m.m[i][1], m.m[i][2]];
    let (ra, rb) = (row(axes.0), row(axes.1));
    let dot = |x: [f64; 3], y: [f64; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let (a, b, c) = (dot(ra, ra), dot(ra, rb), dot(rb, rb));
    // eigen decomposition of [[a, b], [b, c]]
    let tr = a + c;
    let det = a * c - b * b;
    let disc = (tr * tr / 4.0 - det).max(0.0).sqrt();
    let (l1, l2) = ((tr / 2.0 + disc).max(0.0), (tr / 2.0 - disc).max(0.0));
    let (vx, vy) = if b.abs() > 1e-12 { (l1 - c, b) } else if a >= c { (1.0, 0.0) } else { (0.0, 1.0) };
    let n = vx.hypot(vy).max(1e-12);
    let (ux, uy) = (vx / n, vy / n);
    let (s1, s2) = (l1.sqrt(), l2.sqrt());
    [[ux * s1, -uy * s2], [uy * s1, ux * s2]]
}

/// A flat view of the parts along two axes (0 = x, 1 = y, 2 = z): each part's reach shown as
/// a shaded outline; click inside a part to choose it, drag to move it.
fn part_view(ui: &mut egui::Ui, parts: &mut [BlobPart], edit: &mut ShapeEdit, axes: (usize, usize), label: &str, range: f64) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(PART_VIEW), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    well(&p, rect);
    // a light sheet to draw on
    p.rect_filled(rect.shrink(2.0), 0.0, Color32::from_rgb(238, 238, 241));
    let get = |v: Vec3, k: usize| [v.x, v.y, v.z][k];
    let scale = (rect.width() as f64 * 0.5) / range;
    let c = rect.center();
    let to_screen = |x: f64, y: f64| Pos2::new(c.x + (x * scale) as f32, c.y - (y * scale) as f32);
    // a faint grid every unit, and the axes
    let mut g = -range.floor();
    while g <= range {
        let col = if g == 0.0 { Color32::from_gray(150) } else { Color32::from_gray(215) };
        p.line_segment([to_screen(g, -range), to_screen(g, range)], Stroke::new(1.0, col));
        p.line_segment([to_screen(-range, g), to_screen(range, g)], Stroke::new(1.0, col));
        g += 1.0;
    }
    let outline = |q: &BlobPart| -> Vec<Pos2> {
        let e = part_ellipse(q, axes);
        let (cx, cy) = (get(q.centre, axes.0), get(q.centre, axes.1));
        (0..48)
            .map(|s| {
                let a = s as f64 / 48.0 * std::f64::consts::TAU;
                let (u, v) = (a.cos(), a.sin());
                to_screen(cx + e[0][0] * u + e[0][1] * v, cy + e[1][0] * u + e[1][1] * v)
            })
            .collect()
    };
    // the chosen part drawn last, on top
    let mut order: Vec<usize> = (0..parts.len()).filter(|&k| k != edit.part).collect();
    if edit.part < parts.len() {
        order.push(edit.part);
    }
    for k in order {
        let q = &parts[k];
        let (fill, line) = if k == edit.part {
            (Color32::from_rgba_unmultiplied(220, 60, 50, 70), Color32::from_rgb(200, 30, 30))
        } else if q.strength < 0.0 {
            (Color32::from_rgba_unmultiplied(60, 90, 200, 40), Color32::from_rgb(50, 80, 170))
        } else {
            (Color32::from_rgba_unmultiplied(90, 90, 100, 35), Color32::from_gray(70))
        };
        let pts = outline(q);
        p.add(egui::Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
        let mut closed = pts;
        closed.push(closed[0]);
        p.add(egui::Shape::line(closed, Stroke::new(if k == edit.part { 2.0 } else { 1.0 }, line)));
        let at = to_screen(get(q.centre, axes.0), get(q.centre, axes.1));
        p.text(at, Align2::CENTER_CENTER, format!("{}", k + 1), FontId::proportional(11.0), line);
    }
    p.text(rect.left_top() + Vec2::new(5.0, 3.0), Align2::LEFT_TOP, label, FontId::proportional(11.0), TEXT_DIM);
    // choose the part under the pointer: the one whose outline it is most inside of
    if resp.clicked() || resp.drag_started() {
        if let Some(at) = resp.interact_pointer_pos() {
            let (x, y) = ((at.x - c.x) as f64 / scale, -(at.y - c.y) as f64 / scale);
            let inside = |q: &BlobPart| {
                let e = part_ellipse(q, axes);
                let det = e[0][0] * e[1][1] - e[0][1] * e[1][0];
                if det.abs() < 1e-12 {
                    return f64::INFINITY;
                }
                let (dx, dy) = (x - get(q.centre, axes.0), y - get(q.centre, axes.1));
                let (u, v) = ((e[1][1] * dx - e[0][1] * dy) / det, (-e[1][0] * dx + e[0][0] * dy) / det);
                u.hypot(v)
            };
            let best = parts.iter().enumerate().map(|(k, q)| (k, inside(q))).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((k, d)) = best {
                if d <= 1.0 {
                    edit.part = k;
                }
            }
        }
    }
    if resp.drag_started() {
        edit.dragging = true;
    }
    if resp.dragged() {
        if let Some(q) = parts.get_mut(edit.part) {
            let d = resp.drag_delta();
            let mut v = [q.centre.x, q.centre.y, q.centre.z];
            v[axes.0] += d.x as f64 / scale;
            v[axes.1] -= d.y as f64 / scale;
            q.centre = v3(v[0], v[1], v[2]);
        }
    }
    if resp.drag_stopped() {
        edit.dragging = false;
    }
}

/// A grid step that suits the view: about 40 pixels apart, in round numbers.
fn grid_step(units_per_px: f64) -> f64 {
    let want = units_per_px * 40.0;
    let p = 10f64.powf(want.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|k| k * p).find(|&s| s >= want).unwrap_or(10.0 * p)
}

/// The profile or outline editor: a lathe profile (`axis`: x is the distance from the blue
/// axis, kept >= 0) or a sweep outline (`closed`). Click to add a point, drag to move,
/// right-click to remove; the chosen point can be made a sharp corner and typed in exactly.
/// Points given twice in a row are one sharp corner, drawn as a square.
fn point_editor(ui: &mut egui::Ui, pts: &mut Vec<[f64; 2]>, closed: bool, axis: bool, edit: &mut ShapeEdit) {
    // handles: runs of equal points are one handle
    let handles_of = |pts: &[[f64; 2]]| {
        let mut h: Vec<(usize, usize)> = Vec::new();
        for k in 0..pts.len() {
            match h.last_mut() {
                Some(last) if pts[last.0] == pts[k] => last.1 += 1,
                _ => h.push((k, 1)),
            }
        }
        h
    };
    let size = PROFILE_VIEW;
    let view = *edit.view.get_or_insert_with(|| {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in pts.iter() {
            for a in 0..2 {
                lo[a] = lo[a].min(q[a]);
                hi[a] = hi[a].max(q[a]);
            }
        }
        if lo[0] > hi[0] {
            (lo, hi) = ([-1.0, -1.0], [1.0, 1.0]);
        }
        if axis {
            // the axis at the left, the profile to its right
            lo[0] = lo[0].min(0.0) - 0.15 * (hi[1] - lo[1]).max(1.0);
            hi[0] = hi[0].max(lo[1] + (hi[1] - lo[1]) * 0.8);
        }
        let span = ((hi[0] - lo[0]) / size.x as f64).max((hi[1] - lo[1]) / size.y as f64).max(2.0 / size.y as f64) * 1.25;
        [span, (lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5]
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut edit.snap, "Snap to grid");
        if ui.button("Fit view").on_hover_text("Zoom to show the whole shape").clicked() {
            edit.view = None;
        }
    });
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    well(&p, rect);
    // a light sheet to draw on
    p.rect_filled(rect.shrink(2.0), 0.0, Color32::from_rgb(238, 238, 241));
    let c = rect.center();
    let to_screen = |q: [f64; 2]| Pos2::new(c.x + ((q[0] - view[1]) / view[0]) as f32, c.y - ((q[1] - view[2]) / view[0]) as f32);
    let step = grid_step(view[0]);
    let snap = |q: [f64; 2]| if edit.snap { [(q[0] / (step * 0.5)).round() * step * 0.5, (q[1] / (step * 0.5)).round() * step * 0.5] } else { q };
    let to_world = |s: Pos2| [view[1] + (s.x - c.x) as f64 * view[0], view[2] - (s.y - c.y) as f64 * view[0]];
    // grid
    let (wlo, whi) = (to_world(rect.left_bottom()), to_world(rect.right_top()));
    let mut gx = (wlo[0] / step).floor() * step;
    while gx <= whi[0] {
        let x = to_screen([gx, 0.0]).x;
        p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, Color32::from_gray(218)));
        gx += step;
    }
    let mut gy = (wlo[1] / step).floor() * step;
    while gy <= whi[1] {
        let y = to_screen([0.0, gy]).y;
        p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, Color32::from_gray(218)));
        gy += step;
    }
    let origin = to_screen([0.0, 0.0]);
    if axis {
        p.line_segment([Pos2::new(origin.x, rect.top()), Pos2::new(origin.x, rect.bottom())], Stroke::new(2.0, Color32::from_rgb(60, 90, 190)));
    } else {
        p.line_segment([Pos2::new(rect.left(), origin.y), Pos2::new(rect.right(), origin.y)], Stroke::new(1.0, Color32::from_gray(150)));
        p.line_segment([Pos2::new(origin.x, rect.top()), Pos2::new(origin.x, rect.bottom())], Stroke::new(1.0, Color32::from_gray(150)));
    }
    let handles = handles_of(pts);
    if axis {
        // the mirror half, faint, so the whole silhouette shows
        let mirror: Vec<Pos2> = handles.iter().map(|h| to_screen([-pts[h.0][0], pts[h.0][1]])).collect();
        p.add(egui::Shape::line(mirror, Stroke::new(1.0, Color32::from_gray(160))));
    }
    let mut line: Vec<Pos2> = handles.iter().map(|h| to_screen(pts[h.0])).collect();
    if closed && !line.is_empty() {
        line.push(line[0]);
    }
    p.add(egui::Shape::line(line, Stroke::new(2.0, Color32::from_gray(35))));
    for (k, h) in handles.iter().enumerate() {
        let s = to_screen(pts[h.0]);
        let chosen = edit.point == Some(k);
        let colour = if chosen { Color32::from_rgb(210, 30, 30) } else { Color32::from_gray(30) };
        let r = if chosen { 6.0 } else { 4.5 };
        if h.1 > 1 {
            p.rect_filled(Rect::from_center_size(s, Vec2::splat(r * 2.0)), 0.0, colour);
        } else {
            p.circle_filled(s, r, colour);
        }
    }
    let spots: Vec<Pos2> = handles.iter().map(|h| to_screen(pts[h.0])).collect();
    let near = |at: Pos2| -> Option<usize> { spots.iter().enumerate().map(|(k, s)| (k, s.distance(at))).filter(|x| x.1 < 10.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0) };
    let keep_axis = |q: [f64; 2]| if axis { [q[0].max(0.0), q[1]] } else { q };
    let min_points = if closed { 3 } else { 2 };
    if resp.drag_started() {
        if let Some(at) = resp.interact_pointer_pos() {
            edit.point = near(at);
            edit.dragging = edit.point.is_some();
        }
    }
    if resp.dragged() && edit.dragging {
        if let (Some(k), Some(at)) = (edit.point, resp.interact_pointer_pos()) {
            if let Some(&(start, n)) = handles.get(k) {
                let q = keep_axis(snap(to_world(at)));
                for j in start..start + n {
                    pts[j] = q;
                }
            }
        }
    }
    if resp.drag_stopped() {
        edit.dragging = false;
    }
    if resp.clicked() {
        if let Some(at) = resp.interact_pointer_pos() {
            match near(at) {
                Some(k) => edit.point = Some(k),
                None => {
                    // a new point, into the nearest stretch of the line
                    let q = keep_axis(snap(to_world(at)));
                    let n = handles.len();
                    let stretches = if closed { n } else { n.saturating_sub(1) };
                    let best = (0..stretches)
                        .map(|k| {
                            let (a, b) = (pts[handles[k].0], pts[handles[(k + 1) % n].0]);
                            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                            let t = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
                            (k, (a[0] + dx * t - q[0]).hypot(a[1] + dy * t - q[1]))
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    match best {
                        Some((k, _)) => {
                            pts.insert(handles[k].0 + handles[k].1, q);
                            edit.point = Some(k + 1);
                        }
                        None => {
                            pts.push(q);
                            edit.point = Some(handles.len());
                        }
                    }
                }
            }
        }
    }
    if resp.secondary_clicked() && handles.len() > min_points {
        if let Some(k) = resp.interact_pointer_pos().and_then(near) {
            let (start, n) = handles[k];
            pts.drain(start..start + n);
            edit.point = None;
        }
    }
    // the chosen point: exact numbers, sharp corner, remove
    let handles = handles_of(pts);
    match edit.point.and_then(|k| handles.get(k).copied().map(|h| (k, h))) {
        Some((_, (start, n))) => {
            ui.horizontal(|ui| {
                let mut q = pts[start];
                let (lx, ly) = if axis { ("out ", "up ") } else { ("x ", "y ") };
                let a = ui.add(egui::DragValue::new(&mut q[0]).speed(view[0]).prefix(lx).max_decimals(3)).changed();
                let b = ui.add(egui::DragValue::new(&mut q[1]).speed(view[0]).prefix(ly).max_decimals(3)).changed();
                if a || b {
                    let q = keep_axis(q);
                    for j in start..start + n {
                        pts[j] = q;
                    }
                }
                let mut sharp = n > 1;
                if ui.checkbox(&mut sharp, "Sharp corner").changed() {
                    if sharp {
                        pts.insert(start, pts[start]);
                    } else {
                        pts.drain(start + 1..start + n);
                    }
                }
                if ui.add_enabled(handles.len() > min_points, egui::Button::new("Remove point")).clicked() {
                    pts.drain(start..start + n);
                    edit.point = None;
                }
            });
        }
        None => {
            ui.label(RichText::new("Click a point to choose it, or click empty space to add one.").small().color(TEXT_DIM));
        }
    }
}
