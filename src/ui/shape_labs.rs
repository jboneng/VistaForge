//! Labs for the shapes built from settings: the Metaball Lab (soft parts that melt together),
//! and the Lathe and Sweep Labs (a profile spun round an axis, or a shape swept along a path).

use super::labs::{lab_frame, ok_cancel, slider};
use super::widgets::*;
use super::{art, Job, StudioApp};
use crate::engine::blob::{Blob, BlobPart};
use crate::engine::lathe::{Lathe, PathKind, Sweep};
use crate::engine::math::{v3, Mat3, Vec3};
use crate::engine::scene::Shape;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

/// Which shape lab is open.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum ShapeLab {
    Blob,
    Lathe,
    Sweep,
}

/// Size of the lab's live preview.
const PREVIEW: Vec2 = Vec2::new(220.0, 220.0);

impl StudioApp {
    pub(super) fn selected_is_blob(&self) -> bool {
        self.selected.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| matches!(o.shape, Shape::Blob(_)))
    }

    pub(super) fn open_lab_blob(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)).filter(|o| matches!(o.shape, Shape::Blob(_))) {
            self.lab_snapshot = Some(o.clone());
            self.shape_lab = Some(ShapeLab::Blob);
            self.shape_preview_dirty = true;
            self.blob_part = 0;
        }
    }

    /// Add metaballs standing on the ground in front of the camera, and open the Metaball Lab.
    pub(super) fn add_blob(&mut self) {
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = if f.x.hypot(f.z) > 1e-6 { v3(f.x, 0.0, f.z).normalized() } else { Vec3::Z };
        let mut o = crate::engine::blob::new_object(Blob::default(), 6.0);
        let ahead = cam.position + flat * 26.0;
        o.transform.position = v3(ahead.x, o.transform.scale.y * 0.5, ahead.z);
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
        self.selection = vec![self.scene.objects.len() - 1];
        self.changed();
        self.open_lab_blob();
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
            let mut scene = art::tree_scene(&self.scene.objects[i], &self.scene.sky);
            scene.max_depth = 4;
            self.shape_preview = Some(Job::new(art::render_async(scene, PREVIEW.x as u32, PREVIEW.y as u32, false)));
        }
        if let Some(j) = &mut self.shape_preview {
            j.poll(ctx, "shape_preview");
        }
        self.shape_preview.as_ref().and_then(|j| j.id())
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
        self.profile_drag = None;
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
        let mut drag = self.profile_drag;
        let mut close = None;
        let title = if lathe.is_some() { "Lathe Lab" } else { "Sweep Lab" };
        egui::Window::new(title)
            .frame(lab_frame())
            .default_pos(Pos2::new(200.0, 90.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(PREVIEW.x);
                        let (r, _) = ui.allocate_exact_size(PREVIEW, Sense::hover());
                        well(ui.painter(), r);
                        if let Some(id) = preview {
                            ui.painter().image(id, r.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.label(RichText::new("Drag points to shape it. Double-click to add a point, right-click to remove one, Shift+click for a sharp corner.").small().color(TEXT_DIM));
                    });
                    ui.vertical(|ui| {
                        ui.set_width(300.0);
                        if let Some(l) = &mut lathe {
                            point_editor(ui, &mut l.profile, false, true, &mut drag);
                            ui.label(RichText::new("The profile, spun round the axis (blue).").small().color(TEXT_DIM));
                            ui.label(RichText::new("Start from").strong());
                            ui.horizontal_wrapped(|ui| {
                                for name in crate::engine::lathe::LATHE_PRESETS {
                                    if ui.button(name).clicked() {
                                        if let Some(p) = Lathe::preset(name) {
                                            *l = p;
                                        }
                                    }
                                }
                            });
                            ui.checkbox(&mut l.smooth, "Smooth curve through the points");
                            let mut segs = l.segments as f64;
                            if slider(ui, "Steps round", &mut segs, 6.0..=256.0) {
                                l.segments = segs.round() as u32;
                            }
                            slider(ui, "Spun round (degrees)", &mut l.angle, 10.0..=360.0);
                        }
                        if let Some(s) = &mut sweep {
                            point_editor(ui, &mut s.outline, true, false, &mut drag);
                            ui.label(RichText::new("The outline, swept along the path.").small().color(TEXT_DIM));
                            ui.horizontal_wrapped(|ui| {
                                for name in crate::engine::lathe::OUTLINES {
                                    if ui.button(name).clicked() {
                                        if let Some(p) = crate::engine::lathe::outline(name) {
                                            s.outline = p;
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
        self.profile_drag = drag;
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
        let mut sel = self.blob_part.min(b.parts.len().saturating_sub(1));
        let mut close = None;
        egui::Window::new("Metaball Lab")
            .frame(lab_frame())
            .default_pos(Pos2::new(200.0, 90.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        let (r, _) = ui.allocate_exact_size(PREVIEW, Sense::hover());
                        well(ui.painter(), r);
                        if let Some(id) = preview {
                            ui.painter().image(id, r.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.horizontal(|ui| {
                            part_view(ui, &mut b.parts, &mut sel, (0, 1), "Front");
                            part_view(ui, &mut b.parts, &mut sel, (0, 2), "Top");
                        });
                        ui.label(RichText::new("Drag a part to move it; click to pick it.").small().color(TEXT_DIM));
                    });
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        ui.label(RichText::new("Start from").strong());
                        ui.horizontal_wrapped(|ui| {
                            for name in crate::engine::blob::PRESETS {
                                if ui.button(name).clicked() {
                                    if let Some(p) = Blob::preset(name) {
                                        b = p;
                                        sel = 0;
                                    }
                                }
                            }
                        });
                        ui.add_space(4.0);
                        slider(ui, "Melt", &mut b.threshold, 0.05..=0.9);
                        ui.label(RichText::new("Lower melts the parts together sooner; higher keeps them apart.").small().color(TEXT_DIM));
                        ui.add_space(4.0);
                        ui.label(RichText::new("Parts").strong());
                        ui.horizontal_wrapped(|ui| {
                            for k in 0..b.parts.len() {
                                if ui.selectable_label(k == sel, format!("{}", k + 1)).clicked() {
                                    sel = k;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Add part").on_hover_text("A copy of the chosen part, beside it").clicked() {
                                let mut p = b.parts.get(sel).cloned().unwrap_or_default();
                                p.centre = p.centre + v3(p.radii.x * 0.8, 0.0, 0.0);
                                b.parts.push(p);
                                sel = b.parts.len() - 1;
                            }
                            if ui.add_enabled(b.parts.len() > 1, egui::Button::new("Remove part")).clicked() {
                                b.parts.remove(sel);
                                sel = sel.min(b.parts.len() - 1);
                            }
                        });
                        if let Some(p) = b.parts.get_mut(sel) {
                            let mut size = p.radii.max_comp();
                            if slider(ui, "Reach", &mut size, 0.1..=4.0) && size > 0.0 {
                                let k = size / p.radii.max_comp().max(1e-9);
                                p.radii = p.radii * k;
                            }
                            slider(ui, "Stretch across", &mut p.radii.x, 0.05..=4.0);
                            slider(ui, "Stretch up", &mut p.radii.y, 0.05..=4.0);
                            slider(ui, "Stretch deep", &mut p.radii.z, 0.05..=4.0);
                            slider(ui, "Tilt", &mut p.rotation.x, -180.0..=180.0);
                            slider(ui, "Turn", &mut p.rotation.y, -180.0..=180.0);
                            slider(ui, "Roll", &mut p.rotation.z, -180.0..=180.0);
                            slider(ui, "Strength", &mut p.strength, -1.5..=2.0);
                            ui.label(RichText::new("A negative strength dents the parts around it.").small().color(TEXT_DIM));
                        }
                        ui.label(RichText::new("The Materials Composer sets the look; scale the object to size it.").small().color(TEXT_DIM));
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        self.blob_part = sel;
        if b != before {
            crate::engine::blob::rebuild(&mut self.scene.objects[i], b);
            self.shape_preview_dirty = true;
            self.changed();
        }
        self.close_shape_lab(close);
    }
}

/// A flat view of the parts along two axes (0 = x, 1 = y, 2 = z): each part's reach drawn as
/// rings; drag a part's middle to move it. Returns whether a part moved.
fn part_view(ui: &mut egui::Ui, parts: &mut [BlobPart], sel: &mut usize, axes: (usize, usize), label: &str) -> bool {
    let size = Vec2::splat(107.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    well(&p, rect);
    let get = |v: Vec3, k: usize| [v.x, v.y, v.z][k];
    // the view shows every part's reach, with a margin
    let mut range: f64 = 1.0;
    for q in parts.iter() {
        let r = q.radii.max_comp();
        range = range.max(get(q.centre, axes.0).abs() + r).max(get(q.centre, axes.1).abs() + r);
    }
    range *= 1.12;
    let scale = (rect.width() as f64 * 0.5) / range;
    let c = rect.center();
    let to_screen = |v: Vec3| Pos2::new(c.x + (get(v, axes.0) * scale) as f32, c.y - (get(v, axes.1) * scale) as f32);
    for (k, q) in parts.iter().enumerate() {
        let m = Mat3::euler_deg(q.rotation) * Mat3::scale(q.radii);
        let colour = if k == *sel {
            Color32::from_rgb(200, 30, 30)
        } else if q.strength < 0.0 {
            Color32::from_rgb(60, 90, 170)
        } else {
            Color32::from_gray(70)
        };
        for (u, w) in [(Vec3::X, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z)] {
            let pts: Vec<Pos2> = (0..=32)
                .map(|s| {
                    let a = s as f64 / 32.0 * std::f64::consts::TAU;
                    to_screen(q.centre + m.mul_vec(u * a.cos() + w * a.sin()))
                })
                .collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.0, colour)));
        }
        p.circle_filled(to_screen(q.centre), 2.5, colour);
    }
    p.text(rect.left_top() + Vec2::new(4.0, 2.0), egui::Align2::LEFT_TOP, label, egui::FontId::proportional(10.0), TEXT_DIM);
    // pick the part nearest the pointer when a click or drag starts
    if resp.clicked() || resp.drag_started() {
        if let Some(at) = resp.interact_pointer_pos() {
            let best = parts.iter().enumerate().map(|(k, q)| (k, to_screen(q.centre).distance(at))).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((k, d)) = best {
                if d < 14.0 {
                    *sel = k;
                }
            }
        }
    }
    if resp.dragged() {
        if let Some(q) = parts.get_mut(*sel) {
            let d = resp.drag_delta();
            let mut v = [q.centre.x, q.centre.y, q.centre.z];
            v[axes.0] += d.x as f64 / scale;
            v[axes.1] -= d.y as f64 / scale;
            q.centre = v3(v[0], v[1], v[2]);
            return d != Vec2::ZERO;
        }
    }
    false
}

/// A 2D point editor for a lathe profile (`axis`: x is the distance from the axis, kept
/// >= 0) or a sweep outline (`closed`). Points given twice in a row are one sharp corner,
/// drawn as a square. The view is held still while a point is dragged.
fn point_editor(ui: &mut egui::Ui, pts: &mut Vec<[f64; 2]>, closed: bool, axis: bool, drag: &mut Option<(usize, [f64; 3])>) -> bool {
    let size = Vec2::new(300.0, 230.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    well(&p, rect);
    // handles: runs of equal points are one handle
    let mut handles: Vec<(usize, usize)> = Vec::new();
    for k in 0..pts.len() {
        match handles.last_mut() {
            Some(h) if pts[h.0] == pts[k] => h.1 += 1,
            _ => handles.push((k, 1)),
        }
    }
    // the view: everything in sight with a margin, 1:1, held while dragging
    let view = match drag {
        Some((_, v)) => *v,
        None => {
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for q in pts.iter() {
                for a in 0..2 {
                    lo[a] = lo[a].min(q[a]);
                    hi[a] = hi[a].max(q[a]);
                }
            }
            if axis {
                lo[0] = lo[0].min(0.0);
            }
            if lo[0] > hi[0] {
                (lo, hi) = ([-1.0, -1.0], [1.0, 1.0]);
            }
            let span = ((hi[0] - lo[0]) / size.x as f64).max((hi[1] - lo[1]) / size.y as f64).max(1e-6) * 1.25;
            [span, (lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5]
        }
    };
    let c = rect.center();
    let to_screen = |q: [f64; 2]| Pos2::new(c.x + ((q[0] - view[1]) / view[0]) as f32, c.y - ((q[1] - view[2]) / view[0]) as f32);
    let to_world = |s: Pos2| [view[1] + (s.x - c.x) as f64 * view[0], view[2] - (s.y - c.y) as f64 * view[0]];
    let origin = to_screen([0.0, 0.0]);
    if axis {
        p.line_segment([Pos2::new(origin.x, rect.top()), Pos2::new(origin.x, rect.bottom())], Stroke::new(1.0, Color32::from_rgb(60, 90, 170)));
    } else {
        p.line_segment([Pos2::new(rect.left(), origin.y), Pos2::new(rect.right(), origin.y)], Stroke::new(0.5, Color32::from_gray(150)));
        p.line_segment([Pos2::new(origin.x, rect.top()), Pos2::new(origin.x, rect.bottom())], Stroke::new(0.5, Color32::from_gray(150)));
    }
    if axis {
        // the mirror half, faint, so the whole silhouette shows
        let mirror: Vec<Pos2> = handles.iter().map(|h| to_screen([-pts[h.0][0], pts[h.0][1]])).collect();
        p.add(egui::Shape::line(mirror, Stroke::new(1.0, Color32::from_gray(150))));
    }
    let mut line: Vec<Pos2> = handles.iter().map(|h| to_screen(pts[h.0])).collect();
    if closed && !line.is_empty() {
        line.push(line[0]);
    }
    p.add(egui::Shape::line(line, Stroke::new(1.5, Color32::from_gray(40))));
    for (k, h) in handles.iter().enumerate() {
        let s = to_screen(pts[h.0]);
        let colour = if drag.is_some_and(|d| d.0 == k) { Color32::from_rgb(200, 30, 30) } else { Color32::from_gray(30) };
        if h.1 > 1 {
            p.rect_filled(Rect::from_center_size(s, Vec2::splat(7.0)), 0.0, colour);
        } else {
            p.circle_filled(s, 3.5, colour);
        }
    }
    let spots: Vec<Pos2> = handles.iter().map(|h| to_screen(pts[h.0])).collect();
    let near = |at: Pos2| -> Option<usize> {
        spots.iter().enumerate().map(|(k, s)| (k, s.distance(at))).filter(|x| x.1 < 9.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
    };
    let mut changed = false;
    let shift = ui.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        if let Some(at) = resp.interact_pointer_pos() {
            *drag = near(at).map(|k| (k, view));
        }
    }
    if resp.dragged() {
        if let (Some((k, _)), Some(at)) = (*drag, resp.interact_pointer_pos()) {
            let mut q = to_world(at);
            if axis {
                q[0] = q[0].max(0.0);
            }
            if let Some(&(start, n)) = handles.get(k) {
                for j in start..start + n {
                    pts[j] = q;
                }
                changed = true;
            }
        }
    }
    if resp.drag_stopped() {
        *drag = None;
    }
    if resp.double_clicked() {
        if let Some(at) = resp.interact_pointer_pos() {
            // into the nearest stretch of the line
            let q = to_world(at);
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
            if let Some((k, _)) = best {
                let at_index = handles[k].0 + handles[k].1;
                pts.insert(at_index, if axis { [q[0].max(0.0), q[1]] } else { q });
                changed = true;
            }
        }
    } else if resp.clicked() && shift {
        if let Some(k) = resp.interact_pointer_pos().and_then(near) {
            let (start, n) = handles[k];
            if n > 1 {
                pts.drain(start + 1..start + n);
            } else {
                pts.insert(start, pts[start]);
            }
            changed = true;
        }
    }
    if resp.secondary_clicked() && handles.len() > 3 {
        if let Some(k) = resp.interact_pointer_pos().and_then(near) {
            let (start, n) = handles[k];
            pts.drain(start..start + n);
            changed = true;
        }
    }
    changed
}
