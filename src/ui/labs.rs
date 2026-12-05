//! The editor "labs" (in the style of Bryce): Materials Composer, Terrain Editor, Object Attributes,
//! Sky & Fog editor, plus an object list.

use super::widgets::*;
use super::{art, to_c32, Job, StudioApp};
use crate::engine::math::{v3, Vec3};
use crate::engine::noise::{Basis, Combiner};
use crate::engine::presets;
use crate::engine::scene::{Boolean, LightKind, Object, Shape};
use crate::engine::sky::SkyMode;
use crate::engine::terrain::{bake_gradient, Falloff, HeightField, TerrainStyle};
use crate::engine::texture::{Blend, Component, Mapping};
use crate::engine::track::{Prop, SkyProp};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;

pub(super) fn lab_frame() -> egui::Frame {
    egui::Frame::window(&egui::Style::default())
        .fill(Color32::from_rgb(214, 214, 218))
        .stroke(Stroke::new(1.0, Color32::from_gray(15)))
        .inner_margin(10)
}

pub(super) fn color_edit(ui: &mut egui::Ui, label: &str, c: &mut Vec3) -> bool {
    let mut a = [c.x as f32, c.y as f32, c.z as f32];
    let changed = ui
        .horizontal(|ui| {
            let r = ui.color_edit_button_rgb(&mut a);
            ui.label(label);
            r.changed()
        })
        .inner;
    if changed {
        *c = v3(a[0] as f64, a[1] as f64, a[2] as f64);
    }
    changed
}

pub(super) fn slider(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) -> bool {
    ui.add(egui::Slider::new(v, range).text(label)).changed()
}

/// A length in metres for a label: centimetres below a metre, kilometres above a thousand.
fn length_text(m: f64) -> String {
    if m < 1.0 {
        format!("{:.0} cm", (m * 100.0).max(1.0))
    } else if m < 1000.0 {
        format!("{} m", if m < 10.0 { format!("{m:.1}") } else { format!("{m:.0}") })
    } else {
        format!("{:.1} km", m / 1000.0)
    }
}

/// Under a texture's Scale slider: how big its features come out, and a button that fits the
/// texture to the object. True when the scale changed.
fn feature_size_row(ui: &mut egui::Ui, t: &mut crate::engine::texture::Texture, obj_size: f64) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        match t.feature_range() {
            Some((small, big)) => {
                ui.label(RichText::new(format!("Features about {} to {}", length_text(small), length_text(big))).small().color(TEXT_DIM))
                    .on_hover_text("The finest detail and the largest blobs of this texture at this scale, in the scene's metres. Raise Scale for bigger features.");
            }
            None => {
                ui.label(RichText::new("Feature size follows the object's shape").small().color(TEXT_DIM));
            }
        }
        if let Some(s) = t.scale_to_fit(obj_size) {
            if ui.small_button("Fit to object").on_hover_text("Choose the scale that gives about four of the largest features across this object.").clicked() {
                t.scale = s;
                changed = true;
            }
        }
    });
    changed
}

fn vec_edit(ui: &mut egui::Ui, label: &str, v: &mut Vec3, speed: f64) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong());
        let a = ui.add(egui::DragValue::new(&mut v.x).speed(speed).prefix("x ").max_decimals(2)).changed();
        let b = ui.add(egui::DragValue::new(&mut v.y).speed(speed).prefix("y ").max_decimals(2)).changed();
        let c = ui.add(egui::DragValue::new(&mut v.z).speed(speed).prefix("z ").max_decimals(2)).changed();
        a | b | c
    })
    .inner
}

/// The Volume part of the Materials Composer: turns the material into a soft mass (smoke,
/// clouds, fire) and sets how it looks. Returns whether anything changed.
fn volume_editor(ui: &mut egui::Ui, m: &mut crate::engine::scene::Material) -> bool {
    use crate::engine::volume::{Volume, PRESETS};
    let mut changed = false;
    let mut on = m.volume.is_some();
    if ui
        .checkbox(&mut on, "A soft mass instead of a surface")
        .on_hover_text("Smoke, clouds, steam, mist, dust and fire: rays pass through the object and gather colour and light inside it. Works on spheres, cubes, cylinders, cones and pyramids")
        .changed()
    {
        m.volume = if on { Some(Volume::default()) } else { None };
        changed = true;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Presets:").color(TEXT_DIM));
        for name in PRESETS {
            if ui.small_button(name).clicked() {
                if let Some((v, c)) = Volume::preset(name) {
                    m.volume = Some(v);
                    m.diffuse_color = c;
                    m.ambient_color = c;
                    changed = true;
                }
            }
        }
    });
    let Some(v) = m.volume.as_mut() else { return changed };
    egui::Grid::new("volume_grid").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
        let mut row = |ui: &mut egui::Ui, label: &str, tip: &str, s: egui::Slider| {
            ui.label(label).on_hover_text(tip);
            changed |= ui.add(s).on_hover_text(tip).changed();
            ui.end_row();
        };
        row(ui, "Density", "How thick the mass is, whatever its size: 1 lets about a third of the light through its middle, 5 almost none", egui::Slider::new(&mut v.density, 0.01..=20.0).logarithmic(true));
        row(ui, "Edge softness", "How far in from the surface the mass thins out (0 = a hard edge)", egui::Slider::new(&mut v.edge, 0.0..=1.0));
        row(ui, "Wisps", "How much a noise pattern breaks the mass up into wisps and holes", egui::Slider::new(&mut v.fuzz, 0.0..=1.0));
        row(ui, "Wisp size", "Size of the wisps, compared with the object (1 = about its radius). They grow and stretch with the object", egui::Slider::new(&mut v.scale, 0.05..=3.0).logarithmic(true));
        row(ui, "Stretch upward", "Stretches the wisps upward, for plumes and flames (1 = round)", egui::Slider::new(&mut v.stretch, 0.2..=5.0));
        let mut d = v.detail as f64;
        ui.label("Detail").on_hover_text("More gives finer wisps (slower)");
        if ui.add(egui::Slider::new(&mut d, 1.0..=8.0).step_by(1.0)).changed() {
            v.detail = d as u32;
            changed = true;
        }
        ui.end_row();
    });
    changed |= ui.checkbox(&mut v.self_shadow, "Shaded by the sun").on_hover_text("Darker on the side away from the sun (slower)").changed();
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut v.fire, "Fire").on_hover_text("The mass glows by itself: white-yellow at its hot core, through orange, to red").changed();
        if v.fire {
            changed |= ui.add(egui::Slider::new(&mut v.fire_strength, 0.0..=5.0).text("brightness")).changed();
        }
    });
    ui.horizontal(|ui| {
        ui.label(format!("Pattern #{}", v.seed));
        if ui.small_button("New pattern").clicked() {
            v.seed = v.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
            changed = true;
        }
    });
    changed |= evolve_editor(ui, &mut v.evolve, "vol_evolve", "The wisps churn and drift by themselves as the animation plays: rolling smoke, flickering fire, drifting mist");
    ui.label(RichText::new("The mass takes its colour from Diffuse colour above. Fire doesn't light its surroundings: add a light inside it for that. Volumes render more slowly than surfaces.").small().color(TEXT_DIM));
    changed
}

/// The Evolve settings of a procedural pattern: how fast it churns, whether it loops over the
/// animation, and how it flows. Returns whether anything changed.
fn evolve_editor(ui: &mut egui::Ui, e: &mut crate::engine::noise::Evolve, id: &str, tip: &str) -> bool {
    let mut changed = false;
    let title = if e.active() { "Evolve (on)" } else { "Evolve" };
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(id).default_open(e.active()).show(ui, |ui| {
        ui.label(RichText::new(tip).small().color(TEXT_DIM));
        changed |= ui
            .add(egui::Slider::new(&mut e.churn, 0.0..=3.0).text("Churn").suffix(" /s"))
            .on_hover_text("How fast the pattern changes: about this many new patterns a second (0 = still). Smooth and slow below 0.5")
            .changed();
        changed |= ui
            .checkbox(&mut e.looped, "Loop: churn in whole cycles over the animation")
            .on_hover_text("The last frame leads seamlessly back into the first. A drift never comes back, so a looped pattern does not flow")
            .changed();
        ui.add_enabled_ui(!e.looped, |ui| {
            ui.horizontal(|ui| {
                ui.label("Flow");
                for (k, axis) in ["x ", "y ", "z "].into_iter().enumerate() {
                    let mut c = [e.flow.x, e.flow.y, e.flow.z][k];
                    if ui.add(egui::DragValue::new(&mut c).speed(0.02).prefix(axis).suffix("/s").max_decimals(2)).changed() {
                        e.flow = match k {
                            0 => v3(c, e.flow.y, e.flow.z),
                            1 => v3(e.flow.x, c, e.flow.z),
                            _ => v3(e.flow.x, e.flow.y, c),
                        };
                        changed = true;
                    }
                }
            })
            .response
            .on_hover_text("The pattern drifts this far each second (rising smoke: up in y)")
            .on_disabled_hover_text("Untick Loop to let the pattern drift (it then won't loop)");
        });
        if e.active() {
            ui.label(RichText::new("Waves, tiles and rings don't churn; they can flow.").small().color(TEXT_DIM));
        }
    });
    changed
}

/// A labelled number field with a unit. Returns whether it changed.
fn number(ui: &mut egui::Ui, label: &str, v: &mut f64, speed: f64, range: std::ops::RangeInclusive<f64>, suffix: &str, tip: &str) -> bool {
    ui.label(label).on_hover_text(tip);
    let r = ui.add(egui::DragValue::new(v).speed(speed).range(range).suffix(suffix).max_decimals(2)).on_hover_text(tip).changed();
    ui.end_row();
    r
}

fn gradient_presets() -> Vec<(&'static str, Vec<(f64, Vec3)>)> {
    vec![
        (
            "Alpine",
            vec![(0.0, v3(0.36, 0.33, 0.22)), (0.12, v3(0.27, 0.36, 0.16)), (0.4, v3(0.33, 0.4, 0.2)), (0.55, v3(0.45, 0.4, 0.33)), (0.75, v3(0.55, 0.52, 0.5)), (0.85, v3(0.93, 0.94, 0.97)), (1.0, v3(1.0, 1.0, 1.0))],
        ),
        ("Desert", vec![(0.0, v3(0.62, 0.45, 0.28)), (0.4, v3(0.78, 0.58, 0.36)), (0.7, v3(0.7, 0.42, 0.25)), (1.0, v3(0.9, 0.75, 0.55))]),
        ("Volcanic", vec![(0.0, v3(0.12, 0.1, 0.1)), (0.6, v3(0.25, 0.2, 0.18)), (0.85, v3(0.45, 0.2, 0.1)), (1.0, v3(0.9, 0.35, 0.1))]),
        ("Greens", vec![(0.0, v3(0.15, 0.3, 0.1)), (0.5, v3(0.3, 0.5, 0.18)), (1.0, v3(0.6, 0.7, 0.35))]),
        ("Grey", vec![(0.0, v3(0.15, 0.15, 0.15)), (1.0, v3(0.9, 0.9, 0.9))]),
    ]
}

/// OK / cancel row. Returns Some(true) for OK, Some(false) for cancel.
pub(super) fn ok_cancel(ui: &mut egui::Ui) -> Option<bool> {
    let mut r = None;
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(icon_in(Icon::Check, 16.0, Color32::WHITE)).fill(Color32::from_rgb(70, 96, 60)).min_size(Vec2::new(44.0, 26.0))).on_hover_text("Accept").clicked() {
            r = Some(true);
        }
        if ui.add(egui::Button::new(icon_in(Icon::Close, 16.0, Color32::WHITE)).fill(Color32::from_rgb(110, 50, 45)).min_size(Vec2::new(44.0, 26.0))).on_hover_text("Cancel").clicked() {
            r = Some(false);
        }
    });
    r
}

impl StudioApp {
    pub(super) fn open_lab_material(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            self.lab_snapshot = Some(o.clone());
            self.lab_material = true;
            self.mat_preview_dirty = true;
            self.mat_part = 0;
        }
    }

    /// The material the Composer edits: the chosen part of a model, or the object's material.
    pub(super) fn edited_material(&mut self, i: usize) -> &mut crate::engine::scene::Material {
        let o = &mut self.scene.objects[i];
        if o.parts.is_empty() {
            &mut o.material
        } else {
            let k = self.mat_part.min(o.parts.len() - 1);
            &mut o.parts[k]
        }
    }

    /// Put a picked material on the edited part of the active object and on every other selected object.
    fn apply_material(&mut self, m: &crate::engine::scene::Material) -> usize {
        let all = self.selected_all();
        let primary = self.selected;
        for &j in &all {
            if Some(j) == primary {
                *self.edited_material(j) = m.clone();
            } else {
                self.scene.objects[j].material = m.clone();
                self.scene.objects[j].parts.clear();
            }
        }
        all.len()
    }
    pub(super) fn open_lab_attributes(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            self.lab_snapshot = Some(o.clone());
            self.lab_attributes = true;
        }
    }
    pub(super) fn open_lab_terrain(&mut self) {
        if self.selected_is_terrain() {
            self.lab_snapshot = self.selected.and_then(|i| self.scene.objects.get(i)).cloned();
            self.lab_terrain = true;
            self.terrain_preview_dirty = true;
            self.hf_rev += 1;
        }
    }

    pub(super) fn restore_snapshot(&mut self) {
        if let (Some(i), Some(o)) = (self.selected, self.lab_snapshot.take()) {
            if i < self.scene.objects.len() {
                self.scene.objects[i] = o;
                self.changed();
                self.hf_rev += 1;
            }
        }
    }

    pub(super) fn labs(&mut self, ctx: &egui::Context) {
        if self.selected.is_none_or(|i| i >= self.scene.objects.len()) {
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
        }
        if self.lab_tree {
            self.tree_lab(ctx);
        }
        if self.lab_rock {
            self.rock_lab(ctx);
        }
        if self.lab_grass {
            self.grass_lab(ctx);
        }
        self.shape_labs(ctx);
        if self.lab_scatter {
            self.scatter_lab(ctx);
        }
        if self.lab_my_objects {
            self.my_objects_lab(ctx);
        }
        if self.lab_text {
            self.text_lab(ctx);
        }
        if self.lab_particles {
            self.particle_lab(ctx);
        }
        if self.lab_material {
            self.material_lab(ctx);
        }
        if self.lab_terrain {
            self.terrain_lab(ctx);
        }
        if self.lab_landscape {
            self.landscape_lab(ctx);
        }
        if self.lab_attributes {
            self.attributes_lab(ctx);
        }
        if self.lab_sky {
            self.sky_lab(ctx);
        }
        if self.lab_list {
            self.list_lab(ctx);
        }
        if self.lab_docsetup {
            self.docsetup_lab(ctx);
        }
        if self.lab_render_settings {
            let mut open = true;
            egui::Window::new("Render Settings")
                .id(egui::Id::unique("render_settings_window"))
                .frame(lab_frame())
                .open(&mut open)
                .default_pos(Pos2::new(420.0, 120.0))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| self.render_options(ui));
            self.lab_render_settings &= open;
        }
        if self.lab_camera {
            self.camera_lab(ctx);
        }
        if self.lab_water {
            self.water_lab(ctx);
        }
        self.alignment_windows(ctx);
        self.make_loop_window(ctx);
    }

    // ---------- Camera Settings ----------

    /// Centre of the selected object (its bounding box, or its position), if one is selected.
    fn selection_centre(&self) -> Option<Vec3> {
        let i = self.selected.filter(|i| *i < self.scene.objects.len())?;
        let world = crate::engine::geometry::World::new(&self.scene);
        Some(world.prepared(i).and_then(|p| p.aabb).map(|b| (b.min + b.max) * 0.5).unwrap_or(self.scene.objects[i].transform.position))
    }

    fn camera_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::camera::Projection;
        let mut changed = false;
        let mut close = None;
        let target = self.selection_centre();
        let target_name = self.selected.and_then(|i| self.scene.objects.get(i)).map(|o| o.name.clone());
        let lens_rays = crate::engine::render::lens_grid(self.sampling).pow(2) * self.sampling.count();
        let mut open = true;
        egui::Window::new("Camera Settings")
            .frame(lab_frame())
            .open(&mut open)
            .default_pos(Pos2::new(280.0, 120.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let cam = &mut self.scene.camera;
                ui.label(RichText::new("The camera that renders the picture (Camera View).").color(TEXT_DIM).small());

                ui.separator();
                ui.label(RichText::new("Position and angles").strong());
                egui::Grid::new("cam_pos").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                    ui.label("Position");
                    ui.horizontal(|ui| {
                        for (v, p) in [(&mut cam.position.x, "x "), (&mut cam.position.y, "y "), (&mut cam.position.z, "z ")] {
                            changed |= ui.add(egui::DragValue::new(v).speed(0.1).prefix(p).max_decimals(2)).changed();
                        }
                    });
                    ui.end_row();
                    changed |= number(ui, "Tilt (pitch)", &mut cam.rotation.x, 0.2, -90.0..=90.0, "°", "Positive looks down, negative looks up");
                    changed |= number(ui, "Heading (yaw)", &mut cam.rotation.y, 0.5, -360.0..=360.0, "°", "0 looks along +z, 90 along +x");
                    changed |= number(ui, "Bank (roll)", &mut cam.rotation.z, 0.2, -180.0..=180.0, "°", "Tilts the horizon");
                });
                ui.horizontal(|ui| {
                    let tip = match &target_name {
                        Some(n) => format!("Turn the camera to look at the middle of \"{n}\""),
                        None => "Select an object first".into(),
                    };
                    if ui.add_enabled(target.is_some(), egui::Button::new("Aim at selected object")).on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
                        if let Some(t) = target {
                            let bank = cam.rotation.z;
                            cam.look_at(t);
                            cam.rotation.z = bank;
                            changed = true;
                        }
                    }
                    if ui.button("Level horizon").on_hover_text("Set the bank to 0").clicked() {
                        cam.rotation.z = 0.0;
                        changed = true;
                    }
                });

                ui.separator();
                ui.label(RichText::new("Lens").strong());
                let before = cam.projection;
                egui::ComboBox::from_id_salt("cam_lens").selected_text(cam.projection.label()).width(240.0).show_ui(ui, |ui| {
                    for p in [Projection::Perspective, Projection::Fisheye, Projection::Panorama, Projection::Orthographic] {
                        ui.selectable_value(&mut cam.projection, p, p.label());
                    }
                });
                if cam.projection != before {
                    super::lens_defaults(cam, before);
                    changed = true;
                }
                egui::Grid::new("cam_lens_grid").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| match cam.projection {
                    Projection::Perspective => {
                        let mut mm = cam.focal_length_mm();
                        if number(ui, "Focal length", &mut mm, 0.5, 2.0..=2000.0, " mm", "As on a full-frame (35 mm) camera: 24 mm is wide, 50 mm normal, 200 mm telephoto") {
                            cam.set_focal_length_mm(mm);
                            changed = true;
                        }
                        changed |= number(ui, "Field of view", &mut cam.fov, 0.2, 1.0..=179.0, "°", "How wide the picture sees, across its width");
                    }
                    Projection::Fisheye => {
                        changed |= number(ui, "Field of view", &mut cam.fov, 0.5, 30.0..=360.0, "°", "The angle across the picture's width: 180 sees half the world, 360 all around");
                    }
                    Projection::Orthographic => {
                        changed |= number(ui, "View width", &mut cam.ortho_width, 0.5, 0.5..=10000.0, " units", "How much of the world the picture's width covers");
                    }
                    Projection::Panorama => {
                        ui.label(RichText::new("Sees all around the camera. Use a 2:1 picture size (Render > Document Setup).").small().color(TEXT_DIM));
                        ui.end_row();
                    }
                });
                ui.horizontal_wrapped(|ui| match cam.projection {
                    Projection::Perspective => {
                        for mm in [14.0, 24.0, 35.0, 50.0, 85.0, 135.0, 200.0, 400.0] {
                            if ui.small_button(format!("{mm:.0}")).on_hover_text(format!("{mm:.0} mm lens")).clicked() {
                                cam.set_focal_length_mm(mm);
                                changed = true;
                            }
                        }
                        ui.label(RichText::new("mm").small().color(TEXT_DIM));
                    }
                    Projection::Fisheye => {
                        for deg in [150.0, 180.0, 220.0, 360.0] {
                            if ui.small_button(format!("{deg:.0}°")).clicked() {
                                cam.fov = deg;
                                changed = true;
                            }
                        }
                    }
                    _ => {}
                });

                ui.separator();
                let dof_possible = matches!(cam.projection, Projection::Perspective | Projection::Fisheye);
                ui.add_enabled_ui(dof_possible, |ui| {
                    let mut on = cam.aperture > 0.0;
                    if ui.checkbox(&mut on, RichText::new("Depth of field").strong()).on_hover_text("Only the focus distance is sharp; nearer and farther things blur").on_disabled_hover_text("Needs the perspective or fisheye lens").changed() {
                        if on {
                            if let Some(t) = target {
                                cam.focus_distance = (t - cam.position).dot(cam.forward()).max(0.1);
                            }
                            // an opening that blurs visibly at this distance
                            cam.aperture = cam.focus_distance / 80.0;
                        } else {
                            cam.aperture = 0.0;
                        }
                        changed = true;
                    }
                    if on {
                        egui::Grid::new("cam_dof").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                            changed |= number(ui, "Focus distance", &mut cam.focus_distance, 0.1, 0.05..=100000.0, " units", "Distance from the camera to what is sharp");
                            ui.label("Blur").on_hover_text("How wide the lens opens, in scene units: wider blurs more of what is out of focus");
                            let mut opening = cam.aperture * 2.0;
                            if ui
                                .add(egui::Slider::new(&mut opening, 0.001..=20.0).logarithmic(true).suffix(" units").max_decimals(3))
                                .on_hover_text("How wide the lens opens, in scene units: wider blurs more of what is out of focus")
                                .changed()
                            {
                                cam.aperture = opening * 0.5;
                                changed = true;
                            }
                            ui.end_row();
                            let mut f = cam.f_number().unwrap_or(2.8);
                            if number(ui, "As f-number  f /", &mut f, 0.01, 0.001..=64.0, "", "The same opening as a real lens's f-number, taking one unit as one metre. Real lenses go down to about f/1.2, which blurs little at the distances of most scenes") {
                                cam.set_f_number(f);
                                changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.add_enabled(target.is_some(), egui::Button::new("Focus on selected object")).on_disabled_hover_text("Select an object first").clicked() {
                                if let Some(t) = target {
                                    cam.focus_distance = (t - cam.position).dot(cam.forward()).max(0.1);
                                    changed = true;
                                }
                            }
                            for (name, k) in [("Subtle", 200.0), ("Medium", 80.0), ("Strong", 30.0)] {
                                if ui.small_button(name).on_hover_text("A blur that suits the focus distance").clicked() {
                                    cam.aperture = cam.focus_distance / k;
                                    changed = true;
                                }
                            }
                        });
                        ui.label(RichText::new(format!("The blur takes {lens_rays} rays per pixel, so renders are slower.")).small().color(TEXT_DIM));
                    }
                });

                ui.separator();
                ui.label(RichText::new("2D projection").strong()).on_hover_text("Shifts or stretches the finished picture, without moving the camera");
                egui::Grid::new("cam_2d").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                    ui.label("Pan");
                    ui.horizontal(|ui| {
                        changed |= ui.add(egui::DragValue::new(&mut cam.pan.0).speed(0.005).prefix("x ").max_decimals(3)).changed();
                        changed |= ui.add(egui::DragValue::new(&mut cam.pan.1).speed(0.005).prefix("y ").max_decimals(3)).changed();
                    });
                    ui.end_row();
                    ui.label("Zoom");
                    ui.horizontal(|ui| {
                        changed |= ui.add(egui::DragValue::new(&mut cam.zoom.0).speed(0.01).range(0.01..=100.0).prefix("x ").max_decimals(3)).changed();
                        changed |= ui.add(egui::DragValue::new(&mut cam.zoom.1).speed(0.01).range(0.01..=100.0).prefix("y ").max_decimals(3)).changed();
                        if ui.small_button("Reset").clicked() {
                            cam.pan = (0.0, 0.0);
                            cam.zoom = (1.0, 1.0);
                            changed = true;
                        }
                    });
                    ui.end_row();
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        if changed {
            self.changed();
        }
        if !open {
            close = Some(true);
        }
        match close {
            Some(true) => {
                self.lab_camera = false;
                self.camera_snapshot = None;
            }
            Some(false) => {
                if let Some(c) = self.camera_snapshot.take() {
                    self.scene.camera = c;
                    self.changed();
                }
                self.lab_camera = false;
            }
            None => {}
        }
    }

    // ---------- Particle Editor ----------

    /// Open the Particle Editor for the selected emitter.
    pub(super) fn open_lab_particles(&mut self) {
        if !self.selected_has_particles() {
            return;
        }
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            self.lab_snapshot = Some(o.clone());
            self.lab_particles = true;
            self.particle_preview_dirty = true;
        }
    }

    fn particle_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::particles::{Emit, Particles, PRESETS};
        let Some(i) = self.selected else { return };
        if self.scene.objects.get(i).is_none_or(|o| o.particles.is_none()) {
            self.lab_particles = false;
            return;
        }
        if self.particle_preview_dirty && self.particle_preview.as_ref().is_none_or(|j| j.done) {
            self.particle_preview_dirty = false;
            let scene = art::particles_scene(&self.scene.objects[i], &self.scene.sky);
            self.particle_preview = Some(Job::new(art::render_async(scene, 300, 200, false)));
        }
        if let Some(j) = &mut self.particle_preview {
            j.poll(ctx, "particle_preview");
        }
        let preview = self.particle_preview.as_ref().and_then(|j| j.id());
        let mut changed = false;
        let mut close = None;
        egui::Window::new("Particle Editor")
            .frame(lab_frame())
            .default_pos(Pos2::new(220.0, 110.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let o = &mut self.scene.objects[i];
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(300.0, 200.0), Sense::hover());
                        well(ui.painter(), r);
                        if let Some(t) = preview {
                            ui.painter().image(t, r.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.label(RichText::new("The particles on their own, under the scene's sky.").small().color(TEXT_DIM));
                        ui.add_space(4.0);
                        ui.label(RichText::new("Presets").strong());
                        ui.horizontal_wrapped(|ui| {
                            for name in PRESETS {
                                if ui.button(name).on_hover_text("Settings and material of this kind of particle").clicked() {
                                    if let Some((p, look)) = Particles::preset(name) {
                                        // keep the pattern; take the preset's look
                                        let seed = o.particles.as_ref().map_or(1, |q| q.seed);
                                        o.particles = Some(Particles { seed, ..p });
                                        o.material = Particles::material(&look);
                                        changed = true;
                                    }
                                }
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(310.0);
                        let Some(p) = o.particles.as_mut() else { return };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Emit").strong());
                            changed |= ui.radio_value(&mut p.emit, Emit::Fill, "Fill the object").on_hover_text("Particles spread through the emitter, all moving one way: rain, snow, dust, bubbles").changed();
                            changed |= ui.radio_value(&mut p.emit, Emit::Fountain, "Fountain").on_hover_text("Particles leave the emitter's centre and arc under gravity: sparks, embers, fountains").changed();
                        });
                        egui::Grid::new("particles_grid").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                            let mut count = p.count as f64;
                            ui.label("Count").on_hover_text("How many particles (more renders a little slower)");
                            if ui.add(egui::Slider::new(&mut count, 1.0..=200_000.0).logarithmic(true).max_decimals(0)).changed() {
                                p.count = count as u32;
                                changed = true;
                            }
                            ui.end_row();
                            let mut row = |ui: &mut egui::Ui, label: &str, tip: &str, s: egui::Slider| {
                                ui.label(label).on_hover_text(tip);
                                changed |= ui.add(s).on_hover_text(tip).changed();
                                ui.end_row();
                            };
                            row(ui, "Size", "Diameter of a particle, in scene units", egui::Slider::new(&mut p.size, 0.005..=2.0).logarithmic(true).max_decimals(3));
                            row(ui, "Size variation", "How much sizes differ", egui::Slider::new(&mut p.size_var, 0.0..=1.0));
                            row(ui, "Heading", "Which way they move, around the vertical: 0 = away from the default camera (+z)", egui::Slider::new(&mut p.heading, -180.0..=180.0).suffix("°"));
                            row(ui, "Pitch", "Up or down: -90 falls straight down, 90 rises straight up", egui::Slider::new(&mut p.pitch, -90.0..=90.0).suffix("°"));
                            row(ui, "Spread", "How far directions scatter: 0 all the same, 1 every which way", egui::Slider::new(&mut p.spread, 0.0..=1.0));
                            row(ui, "Streak", "Length of the motion streaks fast particles leave, in scene units (0 = round)", egui::Slider::new(&mut p.streak, 0.0..=5.0));
                            if p.emit == Emit::Fountain {
                                row(ui, "Launch speed", "How fast particles leave the emitter", egui::Slider::new(&mut p.launch, 0.1..=50.0).logarithmic(true));
                                row(ui, "Gravity", "Pulls the arcs down (negative: they float up, like embers)", egui::Slider::new(&mut p.gravity, -10.0..=30.0));
                                row(ui, "Flight time", "How long particles fly: the spray's reach", egui::Slider::new(&mut p.lifetime, 0.05..=10.0).logarithmic(true).suffix(" s"));
                            }
                            row(ui, "Colour variation", "How much brightness differs from particle to particle", egui::Slider::new(&mut p.color_var, 0.0..=1.0));
                        });
                        changed |= ui.checkbox(&mut p.fire_colors, "Fire colours").on_hover_text("Hot white-yellow when young, cooling to orange and red as they fly (sparks, embers)").changed();
                        ui.horizontal(|ui| {
                            ui.label(format!("Pattern #{}", p.seed));
                            if ui.small_button("New pattern").clicked() {
                                p.seed = p.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
                                changed = true;
                            }
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("Colour");
                            changed |= color_edit(ui, "", &mut o.material.diffuse_color);
                            ui.label("Glow");
                            changed |= ui.add(egui::Slider::new(&mut o.material.glow, 0.0..=4.0)).on_hover_text("Particles shine by themselves (sparks, embers)").changed();
                        });
                        ui.label(RichText::new("The emitter's shape and size set where the particles are (Fill), or where they start (Fountain). More of their look is in the Materials Composer.").small().color(TEXT_DIM));
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        if changed {
            let o = &mut self.scene.objects[i];
            o.material.ambient_color = o.material.diffuse_color;
            self.particle_preview_dirty = true;
            self.changed();
        }
        match close {
            Some(true) => {
                self.lab_particles = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_particles = false;
            }
            None => {}
        }
    }

    // ---------- Scatter ----------

    /// Open the Scatter window for the selected objects, aimed at the first terrain (or the
    /// ground when there is none).
    pub(super) fn open_lab_scatter(&mut self) {
        let sources = self.selected_all();
        if sources.is_empty() {
            return;
        }
        let ok = |o: &Object| o.light.is_none() && o.particles.is_none() && !o.hidden;
        let objs = &self.scene.objects;
        let terrain = (0..objs.len()).find(|&i| !sources.contains(&i) && ok(&objs[i]) && matches!(objs[i].shape, Shape::Terrain(_)));
        let ground = (0..objs.len()).find(|&i| !sources.contains(&i) && ok(&objs[i]) && matches!(objs[i].shape, Shape::Plane));
        if self.scatter_onto.is_none_or(|i| i >= objs.len() || sources.contains(&i)) {
            self.scatter_onto = terrain.or(ground);
        }
        self.scatter_sources = sources;
        // grass bends in the wind; rocks, trees and the rest stand still
        self.scatter.sway = if self.scatter_sources.iter().all(|&i| self.scene.objects[i].grass.is_some()) { 0.6 } else { 0.0 };
        self.last_scatter = None;
        self.lab_scatter = true;
    }

    fn scatter_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::scatter::{layer_recipe, rescatter, scatter};
        let n = self.scene.objects.len();
        self.scatter_sources.retain(|&i| i < n);
        // the layer being worked on: a selected one brings its settings into the window
        let target = self.scatter_target();
        if target != self.scatter_layer {
            if self.scatter_dab.take().is_some() {
                self.scatter_apply_mask();
            }
            if let Some(r) = target.filter(|&t| Some(t) == self.selected).and_then(|t| layer_recipe(&self.scene, t)) {
                self.scatter = r.settings.clone();
                self.scatter_onto = Some(r.onto);
            }
            self.scatter_layer = target;
        }
        // its painting is what the window shows (after an undo too), except mid-stroke
        if let Some(r) = target.filter(|_| self.scatter_dab.is_none()).and_then(|t| layer_recipe(&self.scene, t)) {
            if r.settings.mask != self.scatter.mask {
                self.scatter.mask = r.settings.mask.clone();
            }
        }
        let editing = target.filter(|&t| Some(t) == self.selected).map(|t| self.scene.objects[t].name.clone());
        let mut brush = self.scatter_brush;
        let (mut brush_size, mut brush_strength) = (self.scatter_brush_size, self.scatter_brush_strength);
        let (mut clear, mut update) = (false, false);
        let names: Vec<String> = self.scatter_sources.iter().map(|&i| self.scene.objects[i].name.clone()).collect();
        let onto_name = self.scatter_onto.and_then(|i| self.scene.objects.get(i)).map_or("(choose)".to_string(), |o| o.name.clone());
        let onto_plane = self.scatter_onto.and_then(|i| self.scene.objects.get(i)).is_some_and(|o| o.shape.is_infinite());
        let last_valid = self.last_scatter.is_some_and(|(_, end)| end == n);
        let mut action: Option<bool> = None; // Some(true) = scatter again, Some(false) = scatter
        let mut take_selection = false;
        let mut open = true;
        let mut onto = self.scatter_onto;
        let one_model = matches!(self.scatter_sources.as_slice(), [k] if self.scene.objects.get(*k).is_some_and(|o| matches!(o.shape, crate::engine::scene::Shape::Mesh(_))));
        let mut as_one = self.scatter_as_one;
        let s = &mut self.scatter;
        egui::Window::new("Scatter")
            .frame(lab_frame())
            .default_pos(Pos2::new(240.0, 120.0))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(330.0);
                if let Some(name) = &editing {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Editing").color(TEXT_DIM));
                        ui.label(RichText::new(name).strong());
                    });
                    ui.label(RichText::new("Change the settings and press Update, or paint where its copies go.").small().color(TEXT_DIM));
                    ui.separator();
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Copies of").color(TEXT_DIM));
                    let shown = match names.as_slice() {
                        [] => "nothing selected".to_string(),
                        [one] => one.clone(),
                        many => format!("{} objects ({}, ...)", many.len(), many[0]),
                    };
                    ui.label(RichText::new(shown).strong());
                    if ui.small_button("Use selection").on_hover_text("Scatter what is selected now; with several objects, each copy is one of them at random").clicked() {
                        take_selection = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("onto").color(TEXT_DIM));
                    egui::ComboBox::from_id_salt("scatter_onto").selected_text(onto_name).width(220.0).show_ui(ui, |ui| {
                        for (i, o) in self.scene.objects.iter().enumerate() {
                            if self.scatter_sources.contains(&i) || o.light.is_some() || o.particles.is_some() || o.hidden {
                                continue;
                            }
                            ui.selectable_value(&mut onto, Some(i), &o.name);
                        }
                    });
                });
                ui.separator();
                ui.add_enabled_ui(one_model, |ui| {
                    ui.checkbox(&mut as_one, "As one object").on_hover_text("Keep the copies as one object that shares the model: hundreds of thousands of grass tufts or stones cost little memory. Scenes save how they were scattered, not every copy. For one model (a tree, rock, grass tuft or imported model) at a time.");
                });
                let one = (as_one && one_model) || editing.is_some();
                let most = if one { 500_000.0 } else { 2000.0 };
                let mut count = (s.count as f64).min(most);
                if ui.add(egui::Slider::new(&mut count, 1.0..=most).logarithmic(true).text("Copies")).changed() || s.count as f64 > most {
                    s.count = count.round() as usize;
                }
                ui.add(egui::Slider::new(&mut s.scale_min, 0.1..=3.0).text("Smallest size"));
                ui.add(egui::Slider::new(&mut s.scale_max, 0.1..=3.0).text("Largest size"));
                ui.checkbox(&mut s.random_turn, "Turn each copy at random");
                ui.checkbox(&mut s.varied, "Varied rocks").on_hover_text("Rocks made in the Rock Lab come out as different stones of the same kind instead of one stone copied");
                ui.add(egui::Slider::new(&mut s.altitude.0, 0.0..=1.0).text("Lowest altitude")).on_hover_text("0 = the surface's lowest point, 1 = its highest");
                ui.add(egui::Slider::new(&mut s.altitude.1, 0.0..=1.0).text("Highest altitude"));
                ui.add(egui::Slider::new(&mut s.max_slope, 0.0..=90.0).suffix("°").text("Steepest slope"));
                ui.add(egui::Slider::new(&mut s.spacing, 0.0..=50.0).text("Spacing")).on_hover_text("Keep copies at least this far apart (0 = no limit)");
                ui.add(egui::Slider::new(&mut s.sink, 0.0..=0.5).text("Sink into ground")).on_hover_text("Push each copy into the surface by this share of its height, so it doesn't float on slopes");
                ui.add_enabled_ui(one, |ui| {
                    ui.add(egui::Slider::new(&mut s.sway, 0.0..=1.0).text("Sway in the wind")).on_hover_text("How far the copies bend in the scene's wind (Animation > Settings): each leans downwind, more in the gusts that travel across. For copies kept as one object; 0 for rocks");
                });
                if onto_plane {
                    ui.add(egui::Slider::new(&mut s.area, 10.0..=2000.0).logarithmic(true).text("Area")).on_hover_text("The ground goes on forever: spread over a square this wide around the original");
                }
                ui.horizontal(|ui| {
                    ui.label(format!("Pattern {}", s.seed));
                    if ui.small_button("New pattern").clicked() {
                        s.seed = s.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
                    }
                });
                ui.separator();
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Brush").strong());
                    for (k, label, tip) in [
                        (0u8, "Off", "Put the brush down"),
                        (1, "Paint", "Drag on the surface in the document window: copies go only where it is painted, more where it is painted thicker"),
                        (2, "Erase", "Drag on the surface to take copies away"),
                    ] {
                        if ui.selectable_label(brush == k, label).on_hover_text(tip).clicked() {
                            brush = k;
                        }
                    }
                });
                if brush > 0 {
                    let mut pct = brush_size * 100.0;
                    if ui.add(egui::Slider::new(&mut pct, 1.0..=50.0).logarithmic(true).suffix("%").text("Brush size")).on_hover_text("How far the brush reaches, as a share of the area's width").changed() {
                        brush_size = pct / 100.0;
                    }
                    ui.add(egui::Slider::new(&mut brush_strength, 0.05..=1.0).text("Strength")).on_hover_text("How much one dab paints: low strengths build up thin patches");
                }
                ui.horizontal(|ui| {
                    let text = match &s.mask {
                        None => "Copies go everywhere the filters allow".to_string(),
                        Some(m) if m.is_empty() => "Nothing painted: no copies".to_string(),
                        Some(m) => format!("Painted: {:.0}% of the area", 100.0 * m.v.iter().filter(|&&c| c > 0).count() as f64 / m.v.len().max(1) as f64),
                    };
                    ui.label(RichText::new(text).small().color(TEXT_DIM));
                    if s.mask.is_some() && ui.small_button("Clear").on_hover_text("Forget the painting: copies go everywhere again").clicked() {
                        clear = true;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if editing.is_some() && ui.button("Update").on_hover_text("Place this layer's copies again with the settings above").clicked() {
                        update = true;
                    }
                    if ui.button("Scatter").on_hover_text("Add the copies").clicked() {
                        action = Some(false);
                    }
                    if ui.add_enabled(last_valid, egui::Button::new("Scatter again")).on_hover_text("Replace the copies just added with a new set, using the settings above").clicked() {
                        action = Some(true);
                    }
                });
                ui.label(RichText::new("Copies stand upright where the surface is the first thing below. Ctrl+Z takes a scatter back.").small().color(TEXT_DIM));
            });
        self.scatter_onto = onto;
        self.scatter_as_one = as_one;
        self.scatter_brush = if open { brush } else { 0 };
        (self.scatter_brush_size, self.scatter_brush_strength) = (brush_size, brush_strength);
        if clear {
            self.scatter.mask = None;
            self.scatter_apply_mask();
        }
        if update {
            if let Some(t) = self.scatter_layer {
                match rescatter(&self.scene, t, &self.scatter) {
                    Ok(o) => {
                        let got = match &o.shape {
                            crate::engine::scene::Shape::Instances(inst) => inst.items.len(),
                            _ => 0,
                        };
                        self.scene.objects[t] = o;
                        self.changed();
                        self.notify(format!("Placed {got} copies"), None);
                    }
                    Err(e) => self.notify(e, None),
                }
            }
        }
        if take_selection {
            self.scatter_sources = self.selected_all();
            // grass bends in the wind; rocks, trees and the rest stand still
            self.scatter.sway = if self.scatter_sources.iter().all(|&i| self.scene.objects[i].grass.is_some()) { 0.6 } else { 0.0 };
            self.last_scatter = None;
        }
        if let Some(again) = action {
            let Some(onto) = self.scatter_onto else {
                self.notify("Choose a surface to scatter onto".into(), None);
                return;
            };
            if again && last_valid {
                if let Some((start, _)) = self.last_scatter {
                    self.scene.objects.truncate(start);
                }
            }
            let one = self.scatter_as_one && one_model;
            let result = if one {
                crate::engine::scatter::scatter_instanced(&self.scene, self.scatter_sources[0], onto, &self.scatter).map(|o| (vec![o.object], o.got, o.wanted))
            } else {
                scatter(&self.scene, &self.scatter_sources, onto, &self.scatter).map(|o| {
                    let got = o.copies.len();
                    (o.copies, got, o.wanted)
                })
            };
            match result {
                Ok((objects, got, wanted)) => {
                    let start = self.scene.objects.len();
                    if got > 0 {
                        self.scene.objects.extend(objects);
                    }
                    self.last_scatter = Some((start, self.scene.objects.len()));
                    // the next "Scatter again" gives a new pattern
                    self.scatter.seed = self.scatter.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
                    self.changed();
                    let kept = if one { " as one object" } else { "" };
                    let msg = if got == 0 {
                        "No room found: widen the altitude band or allow steeper slopes".to_string()
                    } else if got < wanted {
                        format!("Scattered {got} of {wanted} copies{kept}: the filters left no more room")
                    } else {
                        format!("Scattered {got} copies{kept}")
                    };
                    self.notify(msg, None);
                }
                Err(e) => self.notify(e, None),
            }
        }
        if !open {
            self.lab_scatter = false;
        }
    }

    /// The scatter layer (one object of instances) the brush and Update work on: the selected
    /// one, else the one just scattered.
    fn scatter_target(&self) -> Option<usize> {
        use crate::engine::scatter::layer_recipe;
        let n = self.scene.objects.len();
        self.selected.filter(|&i| layer_recipe(&self.scene, i).is_some()).or_else(|| self.last_scatter.filter(|&(s, e)| e == n && e == s + 1 && layer_recipe(&self.scene, s).is_some()).map(|(s, _)| s))
    }

    /// Put the painted mask into the target layer, placing its copies again.
    fn scatter_apply_mask(&mut self) {
        use crate::engine::scatter::{layer_recipe, rescatter};
        let Some(t) = self.scatter_layer else { return };
        let Some(r) = layer_recipe(&self.scene, t) else { return };
        if r.settings.mask == self.scatter.mask {
            return;
        }
        let s = crate::engine::scatter::ScatterSettings { mask: self.scatter.mask.clone(), ..r.settings.clone() };
        match rescatter(&self.scene, t, &s) {
            Ok(o) => {
                self.scene.objects[t] = o;
                self.changed();
            }
            Err(e) => self.notify(e, None),
        }
    }

    /// The surface the brush paints on, and the square of ground the mask covers.
    fn scatter_paint_area(&self) -> Option<(usize, ((f64, f64), (f64, f64)))> {
        use crate::engine::scatter::{layer_recipe, region};
        let (onto, origin, area) = match self.scatter_layer.and_then(|t| layer_recipe(&self.scene, t)) {
            Some(r) => (r.onto, r.origin, r.settings.area),
            None => {
                let origin = self.scatter_sources.first().and_then(|&i| self.scene.objects.get(i)).map_or(Vec3::ZERO, |o| o.transform.position);
                (self.scatter_onto?, origin, self.scatter.area)
            }
        };
        if self.scene.objects.get(onto).is_none_or(|o| o.hidden) {
            return None;
        }
        // a mask already painted keeps its square
        let sq = match &self.scatter.mask {
            Some(m) => (m.lo, m.hi),
            None => region(&self.scene, onto, origin, area)?,
        };
        Some((onto, sq))
    }

    /// The scatter brush in the document window: the painted mask drawn on the surface, a
    /// ring under the pointer, and dragging paints (or erases). One stroke is one undo step.
    /// True when the brush is on (it takes the pointer, as plop does).
    pub(super) fn scatter_brush_view(&mut self, ui: &egui::Ui, resp: &egui::Response, cam: &crate::engine::camera::Camera, aspect: f64, rect: Rect) -> bool {
        use crate::engine::geometry::World;
        use crate::engine::math::Ray;
        use crate::engine::scatter::Mask;
        if !self.lab_scatter || self.scatter_brush == 0 {
            if self.scatter_dab.take().is_some() {
                self.scatter_apply_mask();
            }
            return false;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.scatter_brush = 0;
            return true;
        }
        let Some((onto, (lo, hi))) = self.scatter_paint_area() else {
            self.hint_next = Some("Choose a surface to paint on in the Scatter window".into());
            return true;
        };
        let to_screen = |(u, v): (f64, f64)| Pos2::new(rect.left() + ((u + 0.5) as f32) * rect.width(), rect.top() + ((0.5 - v) as f32) * rect.height());
        let world = World::new(&self.scene);
        let top = world.prepared(onto).and_then(|p| p.aabb).map_or(1e5, |b| b.max.y + 1.0);
        let painter = ui.painter_at(rect);

        // the painted cells, as a green tint on the surface (heights looked up once each)
        if let Some(m) = &self.scatter.mask {
            let n = m.n as usize;
            let key = (onto, m.lo, m.hi);
            if self.scatter_heights.as_ref().is_none_or(|(k, h)| *k != key || h.len() != n * n) {
                self.scatter_heights = Some((key, vec![f32::NAN; n * n]));
            }
            let heights = &mut self.scatter_heights.as_mut().unwrap().1;
            let (w, d) = ((m.hi.0 - m.lo.0) / n as f64, (m.hi.1 - m.lo.1) / n as f64);
            let mut mesh = egui::Mesh::default();
            for (k, &c) in m.v.iter().enumerate() {
                if c == 0 {
                    continue;
                }
                let (x, z) = (m.lo.0 + ((k % n) as f64 + 0.5) * w, m.lo.1 + ((k / n) as f64 + 0.5) * d);
                if heights[k].is_nan() {
                    let down = Ray::new(v3(x, top, z), -Vec3::Y);
                    heights[k] = world.hit_only(onto, &down, 0.0, f64::INFINITY).map_or(f32::INFINITY, |h| h.point.y as f32);
                }
                if !heights[k].is_finite() {
                    continue;
                }
                let y = heights[k] as f64 + 0.02;
                let corners = [v3(x - w * 0.5, y, z - d * 0.5), v3(x + w * 0.5, y, z - d * 0.5), v3(x + w * 0.5, y, z + d * 0.5), v3(x - w * 0.5, y, z + d * 0.5)];
                let pts: Vec<Pos2> = corners.iter().filter_map(|&p| cam.project(p, aspect).map(to_screen)).collect();
                if pts.len() < 4 {
                    continue;
                }
                let col = Color32::from_rgba_unmultiplied(70, 220, 90, (40.0 + 110.0 * c as f32 / 255.0) as u8);
                let base = mesh.vertices.len() as u32;
                for q in pts {
                    mesh.colored_vertex(q, col);
                }
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base, base + 2, base + 3);
            }
            painter.add(egui::Shape::mesh(mesh));
        }

        // the brush under the pointer
        let radius = self.scatter_brush_size * (hi.0 - lo.0).max(hi.1 - lo.1);
        let erase = self.scatter_brush == 2;
        let spot = resp.hover_pos().or(resp.interact_pointer_pos()).filter(|q| rect.contains(*q)).and_then(|q| {
            let u = ((q.x - rect.left()) / rect.width()) as f64 - 0.5;
            let v = -(((q.y - rect.top()) / rect.height()) as f64 - 0.5);
            world.hit_only(onto, &cam.ray(u, v, aspect), 0.0, f64::INFINITY).map(|h| h.point)
        });
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        self.hint_next = Some(format!("Drag on the surface to {} where copies go. Esc puts the brush down", if erase { "erase" } else { "paint" }));
        if let Some(p) = spot {
            let ring: Vec<Pos2> = (0..=48)
                .filter_map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / 48.0;
                    cam.project(p + v3(a.cos() * radius, 0.05, a.sin() * radius), aspect).map(to_screen)
                })
                .collect();
            let col = if erase { Color32::from_rgb(230, 110, 90) } else { Color32::from_rgb(90, 230, 110) };
            painter.add(egui::Shape::line(ring, Stroke::new(1.5, col)));
        }
        drop(world);

        // painting: a dab where the stroke starts, then each time it has moved a little
        let down = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
        if down {
            if let Some(p) = spot {
                let far_enough = self.scatter_dab.is_none_or(|(x, z)| ((p.x - x).powi(2) + (p.z - z).powi(2)).sqrt() >= radius * 0.25);
                if far_enough {
                    let m = self.scatter.mask.get_or_insert_with(|| Mask::new(lo, hi));
                    m.paint(p.x, p.z, radius, self.scatter_brush_strength, erase);
                    self.scatter_dab = Some((p.x, p.z));
                }
            }
        } else if self.scatter_dab.take().is_some() {
            // the stroke is over: the layer takes the new mask
            self.scatter_apply_mask();
        }
        true
    }

    // ---------- Tree Lab ----------

    pub(super) fn open_lab_tree(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)).filter(|o| o.tree.is_some()) {
            self.lab_snapshot = Some(o.clone());
            self.lab_tree = true;
            self.tree_preview_dirty = true;
        }
    }

    fn tree_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::tree::{rebuild, Tree, TreeKind};
        let Some(i) = self.selected else { return };
        let Some(mut t) = self.scene.objects.get(i).and_then(|o| o.tree.clone()) else {
            self.lab_tree = false;
            return;
        };
        if self.tree_preview_dirty && self.tree_preview.as_ref().is_none_or(|j| j.done) {
            self.tree_preview_dirty = false;
            let scene = art::tree_scene(&self.scene.objects[i], &self.scene.sky);
            self.tree_preview = Some(Job::new(art::render_async(scene, 220, 260, false)));
        }
        if let Some(j) = &mut self.tree_preview {
            j.poll(ctx, "tree_preview");
        }
        let preview = self.tree_preview.as_ref().and_then(|j| j.id());
        let before = t.clone();
        let mut close = None;
        egui::Window::new("Tree Lab")
            .frame(lab_frame())
            .default_pos(Pos2::new(220.0, 100.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(220.0, 260.0), Sense::hover());
                        well(ui.painter(), r);
                        if let Some(id) = preview {
                            ui.painter().image(id, r.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.horizontal(|ui| {
                            ui.label(format!("Shape {}", t.seed));
                            if ui.button("New shape").on_hover_text("The same kind of tree, grown differently").clicked() {
                                t.seed = t.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(290.0);
                        ui.label(RichText::new("Kind").strong());
                        ui.horizontal_wrapped(|ui| {
                            for kind in TreeKind::ALL {
                                if ui.selectable_label(t.kind == kind, kind.label()).on_hover_text("Start from this kind's settings").clicked() && t.kind != kind {
                                    t = Tree { seed: t.seed, ..Tree::preset(kind) };
                                }
                            }
                        });
                        ui.add_space(4.0);
                        let palm = t.kind == TreeKind::Palm;
                        ui.add_enabled_ui(!palm, |ui| {
                            ui.label(RichText::new("Branches").strong());
                            let mut levels = t.levels as f64;
                            if slider(ui, "Levels", &mut levels, 1.0..=4.0) {
                                t.levels = levels.round() as u32;
                            }
                            let mut branches = t.branches as f64;
                            if slider(ui, "Per branch", &mut branches, 1.0..=if t.kind == TreeKind::Pine { 60.0 } else { 10.0 }) {
                                t.branches = branches.round() as u32;
                            }
                            slider(ui, "Angle", &mut t.spread, 5.0..=120.0);
                            slider(ui, "Length", &mut t.reach, 0.2..=1.0);
                            slider(ui, "Bend up / droop", &mut t.bend, -1.0..=1.0);
                            slider(ui, "Crookedness", &mut t.twist, 0.0..=1.0);
                            slider(ui, "Trunk thickness", &mut t.trunk, 0.005..=0.12);
                        });
                        if palm {
                            ui.label(RichText::new("Palms take a new shape and colours only.").small().color(TEXT_DIM));
                        }
                        ui.label(RichText::new("Leaves").strong());
                        ui.add_enabled_ui(!palm, |ui| {
                            slider(ui, "Amount", &mut t.leaves, 0.0..=3.0);
                            slider(ui, "Size", &mut t.leaf_size, 0.005..=0.15);
                        });
                        color_edit(ui, "Bark colour", &mut t.bark_color);
                        color_edit(ui, "Leaf colour", &mut t.leaf_color);
                        ui.label(RichText::new("Bark and leaves are two material parts; the Materials Composer sets the rest of their look. Scale the object to size the tree.").small().color(TEXT_DIM));
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        if t != before {
            rebuild(&mut self.scene.objects[i], t);
            self.tree_preview_dirty = true;
            self.changed();
        }
        match close {
            Some(true) => {
                self.lab_tree = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_tree = false;
            }
            None => {}
        }
    }

    // ---------- Rock Lab ----------

    pub(super) fn open_lab_rock(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)).filter(|o| o.rock.is_some()) {
            self.lab_snapshot = Some(o.clone());
            self.lab_rock = true;
            self.rock_preview_dirty = true;
        }
    }

    fn rock_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::rock::{material, rebuild, Rock, RockKind};
        let Some(i) = self.selected else { return };
        let Some(mut r) = self.scene.objects.get(i).and_then(|o| o.rock.clone()) else {
            self.lab_rock = false;
            return;
        };
        if self.rock_preview_dirty && self.rock_preview.as_ref().is_none_or(|j| j.done) {
            self.rock_preview_dirty = false;
            let scene = art::shape_scene(&self.scene.objects[i], 0.0, 0.0);
            self.rock_preview = Some(Job::new(art::render_async(scene, 260, 200, false)));
        }
        if let Some(j) = &mut self.rock_preview {
            j.poll(ctx, "rock_preview");
        }
        let preview = self.rock_preview.as_ref().and_then(|j| j.id());
        let before = r.clone();
        let mut new_material = None;
        let mut close = None;
        egui::Window::new("Rock Lab")
            .frame(lab_frame())
            .default_pos(Pos2::new(220.0, 100.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(260.0, 200.0), Sense::hover());
                        well(ui.painter(), rect);
                        if let Some(id) = preview {
                            ui.painter().image(id, rect.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.horizontal(|ui| {
                            ui.label(format!("Stone {}", r.seed));
                            if ui.button("New stone").on_hover_text("Another stone of the same kind").clicked() {
                                r.seed = r.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(260.0);
                        ui.label(RichText::new("Kind").strong());
                        ui.horizontal_wrapped(|ui| {
                            for kind in RockKind::ALL {
                                if ui.selectable_label(r.kind == kind, kind.label()).on_hover_text("Start from this kind's settings").clicked() && r.kind != kind {
                                    r = Rock { seed: r.seed, ..Rock::preset(kind) };
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("Shape").strong());
                        slider(ui, "Roughness", &mut r.roughness, 0.0..=1.0);
                        slider(ui, "Flat base", &mut r.flatness, 0.0..=1.0);
                        slider(ui, "Sharp edges", &mut r.sharpness, 0.0..=1.0);
                        ui.add_space(4.0);
                        ui.label(RichText::new("Material").strong());
                        ui.horizontal_wrapped(|ui| {
                            for name in ["Granite rock", "Sandstone rock", "Mossy rock"] {
                                if ui.button(name.trim_end_matches(" rock")).on_hover_text(if name == "Mossy rock" { "Grey stone with moss on its upper faces" } else { "Put this material on the rock" }).clicked() {
                                    new_material = Some(material(name));
                                }
                            }
                        });
                        ui.label(RichText::new("Scale the object to size the rock. Scatter it with Varied rocks on for a field of different stones.").small().color(TEXT_DIM));
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        if r != before {
            rebuild(&mut self.scene.objects[i], r);
            self.rock_preview_dirty = true;
            self.changed();
        }
        if let Some(m) = new_material {
            self.scene.objects[i].material = m;
            self.rock_preview_dirty = true;
            self.changed();
        }
        match close {
            Some(true) => {
                self.lab_rock = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_rock = false;
            }
            None => {}
        }
    }

    // ---------- Grass Lab ----------

    pub(super) fn open_lab_grass(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)).filter(|o| o.grass.is_some()) {
            self.lab_snapshot = Some(o.clone());
            self.lab_grass = true;
            self.grass_preview_dirty = true;
        }
    }

    fn grass_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::grass::{rebuild, Grass, GrassKind};
        let Some(i) = self.selected else { return };
        let Some(mut g) = self.scene.objects.get(i).and_then(|o| o.grass.clone()) else {
            self.lab_grass = false;
            return;
        };
        if self.grass_preview_dirty && self.grass_preview.as_ref().is_none_or(|j| j.done) {
            self.grass_preview_dirty = false;
            let scene = art::shape_scene(&self.scene.objects[i], 0.0, 0.0);
            self.grass_preview = Some(Job::new(art::render_async(scene, 260, 200, true)));
        }
        if let Some(j) = &mut self.grass_preview {
            j.poll(ctx, "grass_preview");
        }
        let preview = self.grass_preview.as_ref().and_then(|j| j.id());
        let before = g.clone();
        let mut close = None;
        egui::Window::new("Grass Lab")
            .frame(lab_frame())
            .default_pos(Pos2::new(220.0, 100.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(260.0, 200.0), Sense::hover());
                        well(ui.painter(), rect);
                        if let Some(id) = preview {
                            ui.painter().image(id, rect.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.horizontal(|ui| {
                            ui.label(format!("Tuft {}", g.seed));
                            if ui.button("New tuft").on_hover_text("The same kind of grass, grown differently").clicked() {
                                g.seed = g.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        ui.label(RichText::new("Kind").strong());
                        ui.horizontal_wrapped(|ui| {
                            for kind in GrassKind::ALL {
                                if ui.selectable_label(g.kind == kind, kind.label()).on_hover_text("Start from this kind's settings").clicked() && g.kind != kind {
                                    g = Grass { seed: g.seed, ..Grass::preset(kind) };
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("Blades").strong());
                        let mut blades = g.blades as f64;
                        if slider(ui, "Count", &mut blades, 3.0..=150.0) {
                            g.blades = blades.round() as u32;
                        }
                        slider(ui, "Lean out", &mut g.spread, 0.0..=1.0);
                        slider(ui, "Bend", &mut g.bend, 0.0..=1.0);
                        slider(ui, "Width", &mut g.width, 0.01..=0.2);
                        slider(ui, "Uneven heights", &mut g.ragged, 0.0..=1.0);
                        color_edit(ui, "Colour", &mut g.color);
                        slider(ui, "Lighter tips", &mut g.tips, 0.0..=1.0);
                        ui.label(RichText::new("Flowers").strong());
                        slider(ui, "Share of blades", &mut g.flowers, 0.0..=1.0);
                        if g.flowers > 0.0 {
                            color_edit(ui, "Flower colour", &mut g.flower_color);
                        }
                        ui.label(RichText::new("Scale the object to set the tuft's height. Scatter it with \"As one object\" on for a meadow of thousands.").small().color(TEXT_DIM));
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        if g != before {
            rebuild(&mut self.scene.objects[i], g);
            self.grass_preview_dirty = true;
            self.changed();
        }
        match close {
            Some(true) => {
                self.lab_grass = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_grass = false;
            }
            None => {}
        }
    }

    // ---------- My Objects ----------

    pub(super) fn open_my_objects(&mut self) {
        self.my_obj_list = crate::library::list_my_objects();
        if self.my_obj_name.trim().is_empty() {
            if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
                self.my_obj_name = o.name.clone();
            }
        }
        self.my_obj_rename = None;
        self.lab_my_objects = true;
    }

    /// A saved object's thumbnail, reloaded when the file changes.
    fn my_obj_thumb(&mut self, ctx: &egui::Context, file: &std::path::Path) -> Option<egui::TextureId> {
        let png = file.with_extension("png");
        let modified = std::fs::metadata(&png).and_then(|m| m.modified()).ok()?;
        if let Some((t, h)) = self.my_obj_thumbs.get(&png) {
            if *t == modified {
                return Some(h.id());
            }
        }
        let img = image::open(&png).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
        let tex = ctx.load_texture(format!("myobj-{}", png.display()), ci, egui::TextureOptions::LINEAR);
        let id = tex.id();
        self.my_obj_thumbs.insert(png, (modified, tex));
        Some(id)
    }

    fn my_objects_lab(&mut self, ctx: &egui::Context) {
        enum Act {
            Save,
            Add(std::path::PathBuf, String),
            Rename(std::path::PathBuf, String),
            Delete(std::path::PathBuf),
        }
        let mut open = true;
        let mut act: Option<Act> = None;
        let sel = self.selected_all();
        let list = self.my_obj_list.clone();
        let thumbs: Vec<Option<egui::TextureId>> = list.iter().map(|(_, p)| self.my_obj_thumb(ctx, p)).collect();
        egui::Window::new("My Objects")
            .open(&mut open)
            .default_pos(Pos2::new(240.0, 110.0))
            .default_size(Vec2::new(600.0, 460.0))
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(if sel.len() > 1 { format!("Save the {} selected objects as", sel.len()) } else { "Save the selection as".to_string() });
                    ui.add(egui::TextEdit::singleline(&mut self.my_obj_name).desired_width(180.0).hint_text("name"));
                    let replace = crate::library::my_object_exists(&self.my_obj_name);
                    let ok = !sel.is_empty() && !self.my_obj_name.trim().is_empty();
                    if ui.add_enabled(ok, egui::Button::new(if replace { "Replace" } else { "Save" })).on_hover_text("Saved with its materials and pictures, ready for any scene").clicked() {
                        act = Some(Act::Save);
                    }
                });
                ui.label(RichText::new("Click an object to add it in front of the camera; right-click to rename or delete it.").small().color(TEXT_DIM));
                ui.separator();
                if list.is_empty() {
                    ui.add_space(20.0);
                    ui.label(RichText::new("Nothing saved yet. Select something you made (a tree, a building, a group of rocks) and save it here to use it again in other scenes.").color(TEXT_DIM));
                    return;
                }
                let tile = Vec2::new(128.0, 96.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let cols = ((ui.available_width() + 6.0) / (tile.x + 6.0)).floor().max(1.0) as usize;
                    for (row, row_thumbs) in list.chunks(cols).zip(thumbs.chunks(cols)) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for ((name, file), thumb) in row.iter().zip(row_thumbs) {
                                ui.vertical(|ui| {
                                    ui.set_width(tile.x);
                                    let (rect, resp) = ui.allocate_exact_size(tile, Sense::click());
                                    let p = ui.painter_at(rect.expand(1.0));
                                    well(&p, rect);
                                    if let Some(t) = thumb {
                                        p.image(*t, rect.shrink(1.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                    }
                                    if resp.hovered() {
                                        p.rect_stroke(rect, 2.0, Stroke::new(2.0, Color32::from_rgb(40, 80, 220)), StrokeKind::Inside);
                                    }
                                    if resp.clicked() {
                                        act = Some(Act::Add(file.clone(), name.clone()));
                                    }
                                    resp.context_menu(|ui| {
                                        if ui.button("Rename...").clicked() {
                                            self.my_obj_rename = Some((file.clone(), name.clone()));
                                            ui.close();
                                        }
                                        if ui.button("Delete").clicked() {
                                            act = Some(Act::Delete(file.clone()));
                                            ui.close();
                                        }
                                    });
                                    match &mut self.my_obj_rename {
                                        Some((f, new)) if f == file => {
                                            let r = ui.add(egui::TextEdit::singleline(new).desired_width(tile.x));
                                            if r.lost_focus() {
                                                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                                    act = Some(Act::Rename(f.clone(), new.clone()));
                                                } else {
                                                    self.my_obj_rename = None;
                                                }
                                            } else {
                                                r.request_focus();
                                            }
                                        }
                                        _ => {
                                            ui.add(egui::Label::new(RichText::new(name).size(11.0)).truncate());
                                        }
                                    }
                                });
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
            });
        if !open {
            self.lab_my_objects = false;
        }
        match act {
            Some(Act::Save) => {
                let objs: Vec<_> = sel.iter().map(|&i| crate::engine::animation::standalone(&self.scene.animation, &self.scene.objects[i])).collect();
                let name = self.my_obj_name.trim().to_string();
                match crate::library::save_my_objects(&name, &objs) {
                    Ok(_) => {
                        self.my_obj_list = crate::library::list_my_objects();
                        self.notify(format!("Saved \"{name}\" to My Objects"), None);
                    }
                    Err(e) => self.notify(e, None),
                }
            }
            Some(Act::Add(file, name)) => match crate::library::load_my_objects(&file) {
                Ok(objs) => self.add_preset_objects(objs, &name),
                Err(e) => self.notify(e, None),
            },
            Some(Act::Rename(file, name)) => {
                self.my_obj_rename = None;
                match crate::library::rename_my_object(&file, &name) {
                    Ok(_) => self.my_obj_list = crate::library::list_my_objects(),
                    Err(e) => self.notify(e, None),
                }
            }
            Some(Act::Delete(file)) => match crate::library::delete_my_object(&file) {
                Ok(()) => self.my_obj_list = crate::library::list_my_objects(),
                Err(e) => self.notify(e, None),
            },
            None => {}
        }
    }

    // ---------- 3D Text ----------

    pub(super) fn open_lab_text(&mut self) {
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)).filter(|o| o.text.is_some()) {
            self.lab_snapshot = Some(o.clone());
            self.lab_text = true;
            self.text_error = None;
            self.text_edit = self.selected.zip(o.text.clone());
        }
    }

    fn text_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::text3d;
        let Some(i) = self.selected else { return };
        if self.scene.objects.get(i).is_none_or(|o| o.text.is_none()) {
            self.lab_text = false;
            return;
        }
        // the window edits its own copy, which reaches the object whenever it builds; text
        // that can't (an empty box, an unreadable font) stays here to be fixed
        let mut t = self.text_edit.clone().filter(|(k, _)| *k == i).map(|(_, t)| t).or_else(|| self.scene.objects[i].text.clone()).unwrap_or_default();
        let before = t.clone();
        let mut close = None;
        egui::Window::new("3D Text")
            .frame(lab_frame())
            .default_pos(Pos2::new(220.0, 110.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.label(RichText::new("Text (Enter starts a new line)").strong());
                ui.add(egui::TextEdit::multiline(&mut t.text).desired_rows(2).desired_width(f32::INFINITY));
                ui.add_space(4.0);
                let fonts = text3d::font_choices();
                let shown = fonts.iter().find(|(_, v)| *v == t.font).map_or_else(|| std::path::Path::new(&t.font).file_name().map_or(t.font.clone(), |n| n.to_string_lossy().into_owned()), |(l, _)| l.clone());
                ui.horizontal(|ui| {
                    ui.label("Font");
                    egui::ComboBox::from_id_salt("text_font").selected_text(shown).width(180.0).show_ui(ui, |ui| {
                        for (label, value) in fonts {
                            ui.selectable_value(&mut t.font, value.clone(), label);
                        }
                    });
                    if ui.button("File...").on_hover_text("Any TrueType or OpenType font file").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Fonts", &["ttf", "otf", "TTF", "OTF"]).pick_file() {
                            t.font = p.to_string_lossy().into_owned();
                        }
                    }
                });
                slider(ui, "Depth", &mut t.depth, 0.02..=2.0);
                slider(ui, "Letter spacing", &mut t.spacing, -0.1..=0.5);
                if let Some(e) = &self.text_error {
                    ui.label(RichText::new(e).color(Color32::from_rgb(200, 60, 40)));
                }
                ui.label(RichText::new("The letter faces and the sides are two material parts: set each in the Materials Composer. Scale the object to size it.").small().color(TEXT_DIM));
                ui.separator();
                close = ok_cancel(ui);
            });
        if t != before {
            self.text_edit = Some((i, t.clone()));
            let o = &mut self.scene.objects[i];
            match text3d::rebuild(o, t) {
                Ok(()) => {
                    self.text_error = None;
                    self.changed();
                }
                Err(e) => self.text_error = Some(e),
            }
        }
        match close {
            Some(true) => {
                self.lab_text = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_text = false;
            }
            None => {}
        }
    }

    // ---------- Water Editor ----------

    /// Open the Water Editor for the selected plane.
    pub(super) fn open_lab_water(&mut self) {
        if !self.selected_is_plane() {
            return;
        }
        if let Some(o) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            self.lab_snapshot = Some(o.clone());
            self.lab_water = true;
            self.water_preview_dirty = true;
        }
    }

    fn water_lab(&mut self, ctx: &egui::Context) {
        use crate::engine::waves::{Waves, PRESETS};
        let Some(i) = self.selected else { return };
        if !matches!(self.scene.objects[i].shape, Shape::Plane) {
            self.lab_water = false;
            return;
        }
        if self.water_preview_dirty && self.water_preview.as_ref().is_none_or(|j| j.done) {
            self.water_preview_dirty = false;
            let scene = art::water_scene(&self.scene.objects[i], &self.scene.sky);
            self.water_preview = Some(Job::new(art::render_async(scene, 300, 180, false)));
        }
        if let Some(j) = &mut self.water_preview {
            j.poll(ctx, "water_preview");
        }
        let preview = self.water_preview.as_ref().and_then(|j| j.id());
        // planes under this water that the deepest troughs reach below (they would show
        // through the waves), with the height that clears them
        let water_y = self.scene.objects[i].transform.position.y;
        let trough = self.scene.objects[i].waves.as_ref().map_or(0.0, |w| w.height * 0.5);
        let clear_to = water_y - trough * 1.5 - 1.0;
        let exposed: Vec<(usize, String, f64)> = self
            .scene
            .objects
            .iter()
            .enumerate()
            .filter(|(j, o)| *j != i && !o.hidden && o.light.is_none() && matches!(o.shape, Shape::Plane))
            .map(|(j, o)| (j, o.name.clone(), o.transform.position.y))
            .filter(|&(_, _, y)| y < water_y && y > water_y - trough - 0.05)
            .collect();
        let mut lower_planes = false;
        let mut changed = false;
        let mut close = None;
        egui::Window::new("Water Editor")
            .frame(lab_frame())
            .default_pos(Pos2::new(220.0, 110.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let o = &mut self.scene.objects[i];
                ui.horizontal_top(|ui| {
                    // preview
                    ui.vertical(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(300.0, 180.0), Sense::hover());
                        well(ui.painter(), r);
                        if let Some(t) = preview {
                            ui.painter().image(t, r.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.label(RichText::new("Seen from just above the water, under the scene's sky.").small().color(TEXT_DIM));
                        ui.add_space(4.0);
                        ui.label(RichText::new("Sea state").strong());
                        ui.horizontal_wrapped(|ui| {
                            if ui.selectable_label(o.waves.is_none(), "Flat").on_hover_text("No waves: a still, mirror-flat surface").clicked() {
                                o.waves = None;
                                changed = true;
                            }
                            for name in PRESETS {
                                let on = o.waves.as_ref().is_some_and(|w| Waves::preset(name).is_some_and(|p| p.height == w.height && p.wavelength == w.wavelength && p.choppiness == w.choppiness));
                                if ui.selectable_label(on, name).clicked() {
                                    // keep the wind direction and the sea's pattern
                                    let (dir, seed) = o.waves.as_ref().map_or((20.0, 1), |w| (w.direction, w.seed));
                                    o.waves = Waves::preset(name).map(|w| Waves { direction: dir, seed, ..w });
                                    changed = true;
                                }
                            }
                        });
                    });
                    // settings
                    ui.vertical(|ui| {
                        ui.set_width(300.0);
                        let mut on = o.waves.is_some();
                        if ui.checkbox(&mut on, RichText::new("Waves").strong()).changed() {
                            o.waves = if on { Waves::preset("Breeze") } else { None };
                            changed = true;
                        }
                        let Some(w) = o.waves.as_mut() else {
                            ui.label(RichText::new("Pick a sea state, or tick Waves, to make the surface move.").color(TEXT_DIM));
                            return;
                        };
                        ui.separator();
                        ui.label(RichText::new("Swell").color(TEXT_DIM));
                        egui::Grid::new("waves_grid").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                            let row = |ui: &mut egui::Ui, label: &str, tip: &str, slider: egui::Slider| -> bool {
                                ui.label(label).on_hover_text(tip);
                                let c = ui.add(slider).on_hover_text(tip).changed();
                                ui.end_row();
                                c
                            };
                            changed |= row(ui, "Wave height", "Height of the biggest waves, trough to crest, in scene units", egui::Slider::new(&mut w.height, 0.0..=20.0).logarithmic(true).suffix(" units").max_decimals(2));
                            changed |= row(ui, "Wavelength", "Distance from crest to crest of the biggest waves", egui::Slider::new(&mut w.wavelength, 0.5..=300.0).logarithmic(true).suffix(" units").max_decimals(1));
                            changed |= row(ui, "Wind direction", "Which way the waves travel: 0 is away from the default camera (+z), 90 is to the right (+x)", egui::Slider::new(&mut w.direction, 0.0..=360.0).suffix("°").max_decimals(0));
                            changed |= row(ui, "Spread", "0: all waves march in line with the wind; 1: they cross from many directions", egui::Slider::new(&mut w.spread, 0.0..=1.0));
                            changed |= row(ui, "Choppiness", "0: round, rolling waves; 1: sharp crests with wide, flat troughs", egui::Slider::new(&mut w.choppiness, 0.0..=1.0));
                            let mut d = w.detail as f64;
                            if row(ui, "Detail", "How many wave trains, from the biggest swell down to short wind waves", egui::Slider::new(&mut d, 1.0..=16.0).step_by(1.0)) {
                                w.detail = d as u32;
                                changed = true;
                            }
                        });
                        ui.separator();
                        ui.label(RichText::new("Surface").color(TEXT_DIM));
                        egui::Grid::new("waves_surface").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                            ui.label("Ripples").on_hover_text("Fine ripples on top of the waves (they change the sparkle, not the shape)");
                            changed |= ui.add(egui::Slider::new(&mut w.ripples, 0.0..=1.0)).changed();
                            ui.end_row();
                            ui.label("Foam").on_hover_text("White foam on the crests: a little on the highest ones, up to whitecaps everywhere");
                            changed |= ui.add(egui::Slider::new(&mut w.foam, 0.0..=1.0)).changed();
                            ui.end_row();
                            ui.label("Foam colour");
                            changed |= color_edit(ui, "", &mut w.foam_color);
                            ui.end_row();
                        });
                        ui.separator();
                        ui.label(RichText::new("Pattern").color(TEXT_DIM));
                        egui::Grid::new("waves_pattern").num_columns(2).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                            ui.label("Moment").on_hover_text("Moves every wave along its way, as if a little time had passed");
                            changed |= ui.add(egui::Slider::new(&mut w.phase, 0.0..=1.0)).changed();
                            ui.end_row();
                            ui.label("Sea pattern");
                            ui.horizontal(|ui| {
                                ui.label(format!("#{}", w.seed));
                                if ui.button("New pattern").on_hover_text("Another arrangement of the same kind of sea").clicked() {
                                    w.seed = w.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000 + 1;
                                    changed = true;
                                }
                            });
                            ui.end_row();
                        });
                        ui.label(RichText::new("Rough water takes several times longer to render than a flat surface.").small().color(TEXT_DIM));
                        if !exposed.is_empty() {
                            ui.separator();
                            let names: Vec<String> = exposed.iter().map(|(_, n, y)| format!("\"{n}\" ({:.1} below)", water_y - y)).collect();
                            ui.label(
                                RichText::new(format!(
                                    "The troughs dip {:.1} below the water, deeper than {}: {} through the waves.",
                                    trough,
                                    names.join(", "),
                                    if exposed.len() == 1 { "it shows" } else { "they show" }
                                ))
                                .color(Color32::from_rgb(150, 60, 20)),
                            );
                            if ui.button(format!("Lower {} to {:.1} below the water", if exposed.len() == 1 { "it" } else { "them" }, water_y - clear_to)).on_hover_text("Move the plane down so the waves can't reach it").clicked() {
                                lower_planes = true;
                            }
                        }
                    });
                });
                ui.separator();
                close = ok_cancel(ui);
            });
        if lower_planes {
            for (j, _, _) in &exposed {
                self.scene.objects[*j].transform.position.y = clear_to;
            }
            let n = exposed.len();
            self.notify(format!("Lowered {n} plane{} to {:.1} (Ctrl+Z puts {} back)", if n == 1 { "" } else { "s" }, clear_to, if n == 1 { "it" } else { "them" }), None);
            changed = true;
        }
        if changed {
            self.water_preview_dirty = true;
            self.changed();
        }
        match close {
            Some(true) => {
                self.lab_water = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_water = false;
            }
            None => {}
        }
    }

    // ---------- Materials Composer ----------
    fn material_lab(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected else { return };
        if self.mat_preview_dirty {
            self.mat_preview_dirty = false;
            if let Some(j) = &self.mat_preview {
                j.cancel();
            }
            let m = self.edited_material(i).clone();
            let scene = if self.mat_preview_on_shape { art::material_scene_on(&m, &self.scene.objects[i].shape) } else { art::material_scene(&m) };
            self.mat_preview = Some(Job::new(art::render_async(scene, 170, 150, true)));
            // small pictures of the maps
            for k in crate::engine::image_map::MapKind::ALL {
                if let Some(s) = m.maps.slot(k) {
                    let key = format!("map:{}", s.path);
                    if !self.mat_thumbs.contains_key(&key) {
                        if let Some(p) = crate::engine::image_map::picture(&s.path) {
                            let (w, h, px) = p.thumbnail(44);
                            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
                            self.mat_thumbs.insert(key.clone(), ctx.load_texture(key, img, egui::TextureOptions::LINEAR));
                        }
                    }
                }
            }
            // component swatches
            if let Some(t) = &m.texture {
                for (k, c) in t.components.iter().enumerate() {
                    let (w, h) = (72usize, 44usize);
                    let mut px = Vec::with_capacity(w * h);
                    for y in 0..h {
                        for x in 0..w {
                            let p = v3(x as f64 / w as f64 * 4.0, y as f64 / h as f64 * 2.5, 0.3);
                            px.push(to_c32(c.color(c.value(p))));
                        }
                    }
                    let img = egui::ColorImage::new([w, h], px);
                    let key = format!("comp{k}");
                    match self.mat_thumbs.get_mut(&key) {
                        Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                        None => {
                            let tex = ctx.load_texture(key.clone(), img, egui::TextureOptions::LINEAR);
                            self.mat_thumbs.insert(key, tex);
                        }
                    }
                }
            }
        }
        if let Some(j) = &mut self.mat_preview {
            j.poll(ctx, "mat_preview");
        }
        if self.mat_mine && self.my_mats.is_none() {
            self.my_mats = Some(crate::library::list_my_materials());
        }
        // saved-material balls, one new one per frame
        let mine: Vec<(String, std::path::PathBuf)> = self.my_mats.clone().unwrap_or_default();
        if self.mat_mine {
            if let Some((n, p)) = mine.iter().find(|(n, _)| !self.mat_thumbs.contains_key(&format!("my:{n}"))) {
                if let Ok(m) = crate::library::load_my_material(p) {
                    let img = art::render_now(&art::material_scene(&m), 52, 46);
                    self.mat_thumbs.insert(format!("my:{n}"), ctx.load_texture(format!("my-{n}"), img, egui::TextureOptions::LINEAR));
                } else {
                    self.mat_thumbs.insert(format!("my:{n}"), ctx.load_texture(format!("my-{n}"), egui::ColorImage::new([1, 1], vec![Color32::GRAY]), egui::TextureOptions::LINEAR));
                }
            }
        }
        let mine_tex: Vec<Option<egui::TextureId>> = mine.iter().map(|(n, _)| self.mat_thumbs.get(&format!("my:{n}")).map(|t| t.id())).collect();
        let map_thumbs: HashMap<String, egui::TextureId> = self.mat_thumbs.iter().filter_map(|(k, t)| k.strip_prefix("map:").map(|p| (p.to_string(), t.id()))).collect();
        let mut map_action: Option<super::extras::MapAction> = None;
        let mut mine_pick: Option<std::path::PathBuf> = None;
        let mut mine_delete: Option<std::path::PathBuf> = None;
        let mut save_mine = false;
        let mut open_landscape = false;
        let part_names: Vec<String> = match &self.scene.objects[i].shape {
            Shape::Mesh(mesh) if !self.scene.objects[i].parts.is_empty() => (0..self.scene.objects[i].parts.len()).map(|k| mesh.part_names.get(k).cloned().unwrap_or_else(|| format!("Part {}", k + 1))).collect(),
            _ => Vec::new(),
        };
        let mut part = self.mat_part.min(part_names.len().saturating_sub(1));
        // material preset balls, one new one per frame
        let lib = presets::material_library();
        if let Some((name, m)) = lib.iter().find(|(n, _)| !self.mat_thumbs.contains_key(*n)) {
            let scene = if m.landscape.is_some() { art::landscape_thumb_scene(m) } else { art::material_scene(m) };
            let img = art::render_now(&scene, 52, 46);
            self.mat_thumbs.insert(name.to_string(), ctx.load_texture(format!("mat-{name}"), img, egui::TextureOptions::LINEAR));
        }

        let mut changed = false;
        // ◆ buttons to key values; a model part's material is not driven by tracks
        let mut marks = if self.scene.objects[i].parts.is_empty() { self.key_marks(i) } else { super::timeline::KeyMarks::off() };
        let mut close: Option<bool> = None;
        let mut preset_pick: Option<crate::engine::scene::Material> = None;
        let mut bryce_pick: Option<(String, String)> = None;
        let mut want_import = false;
        // imported Bryce 3D materials: (id, name, thumbnail, source library)
        let bryce: Vec<(String, String, Option<String>, String)> = self
            .lib_index
            .as_ref()
            .map(|ix| ix.assets.iter().filter(|a| a.kind == crate::library::AssetKind::Material && a.usable).map(|a| (a.id.clone(), a.name.clone(), a.thumb.clone(), a.source.clone())).collect())
            .unwrap_or_default();
        let preview = self.mat_preview.as_ref().and_then(|j| j.id());
        let thumbs: Vec<(String, Option<egui::TextureId>)> = lib.iter().map(|(n, _)| (n.to_string(), self.mat_thumbs.get(*n).map(|t| t.id()))).collect();
        let comp_tex: Vec<Option<egui::TextureId>> = (0..3).map(|k| self.mat_thumbs.get(&format!("comp{k}")).map(|t| t.id())).collect();
        let name = self.scene.objects[i].name.clone();
        egui::Window::new(format!("Materials Composer - {name}"))
            .frame(lab_frame())
            .default_pos(Pos2::new(220.0, 120.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // left: preview + presets
                    ui.vertical(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(170.0, 150.0), Sense::hover());
                        well(ui.painter(), rect.expand(2.0));
                        if let Some(t) = preview {
                            ui.painter().image(t, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        if ui
                            .checkbox(&mut self.mat_preview_on_shape, "On this object's shape")
                            .on_hover_text("Preview the material on the selected object's own shape, in its own axes, instead of a ball: handy for checking how pictures are laid on")
                            .changed()
                        {
                            self.mat_preview_dirty = true;
                        }
                        ui.horizontal(|ui| {
                            if ui.selectable_label(!self.mat_lib_tab && !self.mat_mine, "Built-in").clicked() {
                                self.mat_lib_tab = false;
                                self.mat_mine = false;
                            }
                            let label = if bryce.is_empty() { "Bryce 3D".to_string() } else { format!("Bryce 3D ({})", bryce.len()) };
                            if ui.selectable_label(self.mat_lib_tab && !self.mat_mine, label).on_hover_text("Materials imported from your Bryce 3D folder").clicked() {
                                self.mat_lib_tab = true;
                                self.mat_mine = false;
                            }
                            if ui.selectable_label(self.mat_mine, "Mine").on_hover_text("Materials you saved").clicked() {
                                self.mat_mine = true;
                                self.my_mats = None;
                            }
                        });
                        if self.mat_mine {
                            ui.set_max_width(170.0);
                            if mine.is_empty() {
                                ui.label(RichText::new("Nothing saved yet. Name the material below and press Save.").color(TEXT_DIM));
                            }
                            egui::ScrollArea::vertical().id_salt("my_mats").max_height(220.0).show(ui, |ui| {
                                egui::Grid::new("my_mat_grid").spacing(Vec2::splat(3.0)).show(ui, |ui| {
                                    for (k, (n, p)) in mine.iter().enumerate() {
                                        let resp = icon_tile(ui, Vec2::new(52.0, 46.0), mine_tex.get(k).copied().flatten(), false, |_, _| {}).on_hover_text(format!("{n}\nClick to use, right-click to delete"));
                                        if resp.clicked() {
                                            mine_pick = Some(p.clone());
                                        }
                                        resp.context_menu(|ui| {
                                            if ui.button(format!("Delete \"{n}\"")).clicked() {
                                                mine_delete = Some(p.clone());
                                                ui.close();
                                            }
                                        });
                                        if k % 3 == 2 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.my_mat_name).hint_text("Name").desired_width(110.0));
                                if ui.button("Save").on_hover_text("Save this material (with its pictures) to My Materials").clicked() {
                                    save_mine = true;
                                }
                            });
                        } else if !self.mat_lib_tab {
                            egui::Grid::new("mat_presets").spacing(Vec2::splat(3.0)).show(ui, |ui| {
                                for (k, (n, t)) in thumbs.iter().enumerate() {
                                    let resp = icon_tile(ui, Vec2::new(52.0, 46.0), *t, false, |_, _| {}).on_hover_text(n);
                                    if resp.clicked() {
                                        if let Some((_, m)) = lib.iter().find(|(ln, _)| ln == n) {
                                            preset_pick = Some(m.clone());
                                        }
                                    }
                                    if k % 3 == 2 {
                                        ui.end_row();
                                    }
                                }
                            });
                        } else if bryce.is_empty() {
                            ui.set_max_width(170.0);
                            ui.label(RichText::new("No Bryce 3D materials yet.").color(TEXT_DIM));
                            if ui.button("Import Bryce 3D folder...").clicked() {
                                want_import = true;
                            }
                        } else {
                            ui.add(egui::TextEdit::singleline(&mut self.mat_lib_filter).hint_text("Search").desired_width(170.0));
                            let f = self.mat_lib_filter.to_lowercase();
                            let shown: Vec<&(String, String, Option<String>, String)> = bryce.iter().filter(|b| f.is_empty() || b.1.to_lowercase().contains(&f) || b.3.to_lowercase().contains(&f)).collect();
                            let mut budget = 8usize;
                            egui::ScrollArea::vertical().id_salt("bryce_mats").max_height(250.0).show(ui, |ui| {
                                egui::Grid::new("bryce_mat_grid").spacing(Vec2::splat(3.0)).show(ui, |ui| {
                                    for (k, (id, n, thumb, src)) in shown.iter().map(|b| (&b.0, &b.1, &b.2, &b.3)).enumerate() {
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(52.0, 52.0), Sense::click());
                                        well(ui.painter(), rect);
                                        if ui.is_rect_visible(rect) {
                                            if let Some(rel) = thumb {
                                                if let Some(t) = self.lib_thumb(ui.ctx(), rel, &mut budget) {
                                                    ui.painter().image(t, rect.shrink(1.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                                }
                                            }
                                        }
                                        if resp.hovered() {
                                            ui.painter().rect_stroke(rect, 2.0, Stroke::new(2.0, Color32::from_rgb(40, 80, 220)), StrokeKind::Inside);
                                        }
                                        if resp.on_hover_text(format!("{n}\n{src}")).clicked() {
                                            bryce_pick = Some(((*id).clone(), (*n).clone()));
                                        }
                                        if k % 3 == 2 {
                                            ui.end_row();
                                        }
                                    }
                                });
                                if budget == 0 {
                                    ui.ctx().request_repaint();
                                }
                            });
                        }
                        ui.add_space(6.0);
                        close = ok_cancel(ui);
                    });
                    ui.separator();
                    // right: channels
                    let max_h = (ui.ctx().content_rect().height() - 140.0).max(300.0);
                    egui::ScrollArea::vertical().id_salt("mat_right").max_height(max_h).show(ui, |ui| {
                    ui.vertical(|ui| {
                        if !part_names.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Model part").strong());
                                egui::ComboBox::from_id_salt("mat_part").selected_text(part_names[part].clone()).show_ui(ui, |ui| {
                                    for (k, n) in part_names.iter().enumerate() {
                                        if ui.selectable_value(&mut part, k, n).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                            });
                        }
                        let obj = &mut self.scene.objects[i];
                        // the object's size, for fitting a texture to it
                        let obj_size = obj.transform.scale.max_comp();
                        // flat in its own top view: flat pictures from its front or side are stripes
                        let flat_shape = matches!(obj.shape, Shape::Disc | Shape::Square | Shape::Terrain(_) | Shape::Plane);
                        let m = if obj.parts.is_empty() { &mut obj.material } else { let k = part.min(obj.parts.len() - 1); &mut obj.parts[k] };
                        let has_tex = m.texture.is_some();
                        let has_tex_b = m.texture_b.is_some();
                        egui::Grid::new("channels").num_columns(5).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
                            ui.label(RichText::new("Channel").color(TEXT_DIM));
                            ui.label(RichText::new("Value").color(TEXT_DIM));
                            ui.label(RichText::new("A").color(TEXT_DIM)).on_hover_text("Driven by the texture");
                            ui.label(RichText::new("B").color(TEXT_DIM)).on_hover_text("Driven by the second texture");
                            ui.label(RichText::new("◆").color(TEXT_DIM)).on_hover_text("Key a value at the current moment of the timeline, to animate it");
                            ui.end_row();
                            let mut col_row = |ui: &mut egui::Ui, name: &str, c: &mut Vec3, tex: Option<&mut bool>, tex_b: Option<&mut bool>, prop: Prop| {
                                ui.label(name);
                                let mut a = [c.x as f32, c.y as f32, c.z as f32];
                                if ui.color_edit_button_rgb(&mut a).changed() {
                                    *c = v3(a[0] as f64, a[1] as f64, a[2] as f64);
                                    changed = true;
                                }
                                match tex {
                                    Some(t) if has_tex => {
                                        if ui.radio(*t, "").clicked() {
                                            *t = !*t;
                                            changed = true;
                                        }
                                    }
                                    _ => {
                                        ui.label("");
                                    }
                                }
                                match tex_b {
                                    Some(t) if has_tex_b => {
                                        if ui.radio(*t, "").clicked() {
                                            *t = !*t;
                                            changed = true;
                                        }
                                    }
                                    _ => {
                                        ui.label("");
                                    }
                                }
                                marks.button(ui, prop);
                                ui.end_row();
                            };
                            col_row(ui, "Diffuse Color", &mut m.diffuse_color, Some(&mut m.tex_diffuse), Some(&mut m.tex_b.diffuse), Prop::DiffuseColor);
                            col_row(ui, "Ambient Color", &mut m.ambient_color, Some(&mut m.tex_ambient), Some(&mut m.tex_b.ambient), Prop::AmbientColor);
                            col_row(ui, "Specular Color", &mut m.specular_color, None, None, Prop::SpecularColor);
                            col_row(ui, "Transparent Color", &mut m.transparent_color, None, None, Prop::TransparentColor);
                            col_row(ui, "Glow Color", &mut m.glow_color, None, None, Prop::GlowColor);
                            let mut val_row = |ui: &mut egui::Ui, name: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, tex: Option<&mut bool>, tex_b: Option<&mut bool>, prop: Prop| {
                                ui.label(name);
                                if ui.add(egui::Slider::new(v, range).show_value(true)).changed() {
                                    changed = true;
                                }
                                match tex {
                                    Some(t) if has_tex => {
                                        if ui.radio(*t, "").clicked() {
                                            *t = !*t;
                                            changed = true;
                                        }
                                    }
                                    _ => {
                                        ui.label("");
                                    }
                                }
                                match tex_b {
                                    Some(t) if has_tex_b => {
                                        if ui.radio(*t, "").clicked() {
                                            *t = !*t;
                                            changed = true;
                                        }
                                    }
                                    _ => {
                                        ui.label("");
                                    }
                                }
                                marks.button(ui, prop);
                                ui.end_row();
                            };
                            val_row(ui, "Diffusion", &mut m.diffuse, 0.0..=1.0, Some(&mut m.tex_amounts.diffuse), Some(&mut m.tex_b.amounts.diffuse), Prop::Diffusion);
                            val_row(ui, "Ambience", &mut m.ambient, 0.0..=1.0, Some(&mut m.tex_amounts.ambient), Some(&mut m.tex_b.amounts.ambient), Prop::Ambience);
                            val_row(ui, "Specularity", &mut m.specular, 0.0..=1.0, Some(&mut m.tex_amounts.specular), Some(&mut m.tex_b.amounts.specular), Prop::Specularity);
                            val_row(ui, "Specular Halo", &mut m.specular_exponent, 1.0..=300.0, None, None, Prop::SpecularHalo);
                            val_row(ui, "Metallicity", &mut m.metallic, 0.0..=1.0, Some(&mut m.tex_amounts.metallic), Some(&mut m.tex_b.amounts.metallic), Prop::Metallicity);
                            val_row(ui, "Transparency", &mut m.transparency, 0.0..=1.0, Some(&mut m.tex_amounts.transparency), Some(&mut m.tex_b.amounts.transparency), Prop::Transparency);
                            val_row(ui, "Reflection", &mut m.reflection, 0.0..=1.0, Some(&mut m.tex_amounts.reflection), Some(&mut m.tex_b.amounts.reflection), Prop::Reflection);
                            val_row(ui, "Refraction", &mut m.refraction, 1.0..=3.0, None, None, Prop::Refraction);
                            val_row(ui, "Dispersion", &mut m.dispersion, 0.0..=0.3, None, None, Prop::Dispersion);
                            val_row(ui, "Iridescence", &mut m.iridescence, 0.0..=1.0, None, None, Prop::Iridescence);
                            if m.iridescence > 0.0 {
                                val_row(ui, "Film (nm)", &mut m.film, 100.0..=1200.0, None, None, Prop::Film);
                            }
                            val_row(ui, "Bump Height", &mut m.bump, -1.0..=1.0, Some(&mut m.tex_bump), Some(&mut m.tex_b.bump), Prop::Bump);
                            val_row(ui, "Glow", &mut m.glow, 0.0..=4.0, None, None, Prop::Glow);
                        });
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut m.cast_shadows, "Casts shadows").changed();
                            changed |= ui.checkbox(&mut m.receive_shadows, "Receives shadows").changed();
                            if has_tex {
                                changed |= ui
                                    .checkbox(&mut m.tex_amounts.cut_out, "Texture cuts out")
                                    .on_hover_text("The texture cuts the surface out: solid where its value is high, gone where it is low. For cages, nets and lace.")
                                    .changed();
                            }
                            changed |= ui
                                .checkbox(&mut m.fresnel, "Fresnel")
                                .on_hover_text("Reflections grow stronger at grazing angles, like polished floors, water and glass. The Reflection slider sets the amount seen straight on.")
                                .changed();
                            changed |= ui
                                .checkbox(&mut m.no_haze, "No haze or fog")
                                .on_hover_text("The surface keeps its own colour however far away it is: haze and fog don't fade it. For backdrop suns and moons and far glowing signs.")
                                .changed();
                        });
                        ui.separator();
                        // texture slot
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Texture").strong());
                            let current = m.texture.as_ref().map(|t| t.name.clone()).unwrap_or_else(|| "None".into());
                            egui::ComboBox::from_id_salt("tex_pick").selected_text(current).show_ui(ui, |ui| {
                                if ui.selectable_label(m.texture.is_none(), "None").clicked() {
                                    m.texture = None;
                                    changed = true;
                                }
                                for t in presets::texture_library() {
                                    if ui.selectable_label(false, &t.name).clicked() {
                                        m.texture = Some(t);
                                        m.tex_diffuse = true;
                                        m.tex_ambient = true;
                                        changed = true;
                                    }
                                }
                            });
                        });
                        // landscape layers over everything
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Landscape").strong());
                            let label = if m.landscape.is_some() { "Edit layers..." } else { "Make a landscape..." };
                            if ui
                                .button(label)
                                .on_hover_text("Layers of rock, soil, grass and snow, each placed by altitude, slope, which way the slope faces and the shape of the land, painted over the textures")
                                .clicked()
                            {
                                open_landscape = true;
                            }
                        });
                        // the second texture, laid over the first
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Second texture").strong()).on_hover_text("A second pattern over the first: bumps from one on colours from another. The round buttons in the B column decide what it drives.");
                            let current = m.texture_b.as_ref().map(|t| t.name.clone()).unwrap_or_else(|| "None".into());
                            egui::ComboBox::from_id_salt("tex_pick_b").selected_text(current).show_ui(ui, |ui| {
                                if ui.selectable_label(m.texture_b.is_none(), "None").clicked() {
                                    m.texture_b = None;
                                    changed = true;
                                }
                                for t in presets::texture_library() {
                                    if ui.selectable_label(false, &t.name).clicked() {
                                        m.texture_b = Some(t);
                                        if m.tex_b == Default::default() {
                                            m.tex_b.bump = true;
                                        }
                                        changed = true;
                                    }
                                }
                            });
                            if let Some(t) = &mut m.texture_b {
                                egui::ComboBox::from_id_salt("tex_map_b").selected_text(t.mapping.label()).show_ui(ui, |ui| {
                                    for mp in Mapping::ALL {
                                        changed |= ui.selectable_value(&mut t.mapping, mp, mp.label()).changed();
                                    }
                                });
                                changed |= ui.add(egui::Slider::new(&mut t.scale, 0.001..=1000.0).logarithmic(true).text("Scale")).changed();
                                changed |= feature_size_row(ui, t, obj_size);
                            }
                        });
                        if let Some(t) = &mut m.texture {
                            ui.horizontal(|ui| {
                                for (k, _) in t.components.iter().enumerate() {
                                    ui.vertical(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(Vec2::new(72.0, 44.0), Sense::hover());
                                        well(ui.painter(), rect.expand(1.0));
                                        if let Some(Some(tid)) = comp_tex.get(k) {
                                            ui.painter().image(*tid, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                        }
                                        ui.label(RichText::new(["A", "B", "C"][k.min(2)]).color(TEXT_DIM));
                                    });
                                }
                                ui.vertical(|ui| {
                                    egui::ComboBox::from_label("Mapping").selected_text(t.mapping.label()).show_ui(ui, |ui| {
                                        for mp in Mapping::ALL {
                                            changed |= ui.selectable_value(&mut t.mapping, mp, mp.label()).changed();
                                        }
                                    });
                                    egui::ComboBox::from_label("Blend").selected_text(t.blend.label()).show_ui(ui, |ui| {
                                        for b in Blend::ALL {
                                            changed |= ui.selectable_value(&mut t.blend, b, b.label()).changed();
                                        }
                                    });
                                    changed |= ui.add(egui::Slider::new(&mut t.scale, 0.001..=1000.0).logarithmic(true).text("Scale")).changed();
                                    changed |= feature_size_row(ui, t, obj_size);
                                });
                            });
                            ui.horizontal(|ui| {
                                changed |= ui
                                    .add(egui::Slider::new(&mut t.macro_amount, 0.0..=1.0).text("Large-scale variation"))
                                    .on_hover_text("A slow pattern over the land that makes the colour lighter or darker and warmer or cooler in broad patches, so a big terrain doesn't look repeated")
                                    .changed();
                                if t.macro_amount > 0.0 {
                                    changed |= ui.add(egui::Slider::new(&mut t.macro_size, 5.0..=2000.0).logarithmic(true).suffix(" m").text("patches")).on_hover_text("How big the patches are").changed();
                                }
                            });
                            changed |= ui
                                .checkbox(&mut t.fade_detail, "Smooth out detail too fine to see")
                                .on_hover_text("Far away, pattern detail smaller than a pixel is smoothed to its average instead of flickering, so distant slopes stay calm in big pictures and animations")
                                .changed();
                            changed |= evolve_editor(ui, &mut t.evolve, "tex_evolve", "The texture churns (slowly turns into something else) and flows by itself as the animation plays: lava, plasma, rippling marble");
                            let count = t.components.len();
                            let mut remove = None;
                            for (k, c) in t.components.iter_mut().enumerate() {
                                ui.push_id(k, |ui| {
                                    egui::CollapsingHeader::new(format!("Deep edit component {}", ["A", "B", "C"][k.min(2)])).show(ui, |ui| {
                                        egui::ComboBox::from_label("Noise").selected_text(c.basis.label()).show_ui(ui, |ui| {
                                            for b in Basis::ALL {
                                                changed |= ui.selectable_value(&mut c.basis, b, b.label()).changed();
                                            }
                                        });
                                        egui::ComboBox::from_label("Octave mode").selected_text(c.combiner.label()).show_ui(ui, |ui| {
                                            for b in Combiner::ALL {
                                                changed |= ui.selectable_value(&mut c.combiner, b, b.label()).changed();
                                            }
                                        });
                                        let mut oc = c.octaves as f64;
                                        if ui.add(egui::Slider::new(&mut oc, 0.0..=9.0).step_by(1.0).text("Octaves")).changed() {
                                            c.octaves = oc as u32;
                                            changed = true;
                                        }
                                        let mut f = c.frequency.x;
                                        if slider(ui, "Frequency", &mut f, 0.05..=60.0) {
                                            c.frequency = Vec3::splat(f);
                                            changed = true;
                                        }
                                        changed |= slider(ui, "Turbulence", &mut c.warp, 0.0..=3.0);
                                        changed |= slider(ui, "Contrast", &mut c.gain, 0.05..=0.95);
                                        changed |= slider(ui, "Filter low", &mut c.low, 0.0..=1.0);
                                        changed |= slider(ui, "Filter high", &mut c.high, 0.0..=1.0);
                                        changed |= color_edit(ui, "Low colour", &mut c.color_a);
                                        changed |= color_edit(ui, "High colour", &mut c.color_b);
                                        if count > 1 && ui.button("Remove component").clicked() {
                                            remove = Some(k);
                                        }
                                    });
                                });
                            }
                            if let Some(k) = remove {
                                t.components.remove(k);
                                changed = true;
                            }
                            if t.components.len() < 3 && ui.button("Add component").clicked() {
                                t.components.push(Component::default());
                                changed = true;
                            }
                        }
                        ui.separator();
                        let count = m.maps.count();
                        egui::CollapsingHeader::new(RichText::new(if count == 0 { "Picture maps".to_string() } else { format!("Picture maps ({count})") }).strong())
                            .id_salt("maps_hdr")
                            .default_open(true)
                            .show(ui, |ui| {
                                changed |= super::extras::maps_editor(ui, &mut m.maps, &map_thumbs, &mut map_action, &mut marks, flat_shape);
                            });
                        ui.separator();
                        egui::CollapsingHeader::new(RichText::new(if m.volume.is_some() { "Volume (on)" } else { "Volume" }).strong())
                            .id_salt("volume_hdr")
                            .default_open(m.volume.is_some())
                            .show(ui, |ui| {
                                changed |= volume_editor(ui, m);
                            });
                    });
                    });
                });
            });
        if part != self.mat_part {
            self.mat_part = part;
            self.mat_preview_dirty = true;
        }
        // a preset applies to every selected object
        if let Some(m) = preset_pick {
            self.apply_material(&m);
            changed = true;
        }
        if let Some((id, name)) = bryce_pick {
            match crate::library::load_material(&id) {
                Ok(m) => {
                    let n = self.apply_material(&m);
                    changed = true;
                    self.notify(format!("Bryce material \"{name}\" put on {n} object{}", if n == 1 { "" } else { "s" }), None);
                }
                Err(e) => self.notify(e, None),
            }
        }
        if let Some(p) = mine_pick {
            match crate::library::load_my_material(&p) {
                Ok(m) => {
                    self.apply_material(&m);
                    changed = true;
                }
                Err(e) => self.notify(e, None),
            }
        }
        if let Some(p) = mine_delete {
            let _ = std::fs::remove_file(&p);
            self.my_mats = None;
        }
        if save_mine {
            let name = if self.my_mat_name.trim().is_empty() { format!("{} material", self.scene.objects[i].name) } else { self.my_mat_name.trim().to_string() };
            let m = self.edited_material(i).clone();
            match crate::library::save_my_material(&name, &m) {
                Ok(_) => {
                    self.notify(format!("Saved \"{name}\" to My Materials"), None);
                    self.my_mats = None;
                    self.mat_thumbs.remove(&format!("my:{name}"));
                }
                Err(e) => self.notify(e, None),
            }
        }
        if let Some(a) = map_action {
            let fps = self.scene.animation.fps;
            let msg = Self::run_map_action(self.edited_material(i), a, fps);
            if let Some(msg) = msg {
                self.notify(msg, None);
            }
            changed = true;
        }
        if open_landscape {
            self.open_lab_landscape();
        }
        if want_import {
            self.import_bryce_folder();
        }
        if changed {
            self.changed();
        }
        for p in std::mem::take(&mut marks.clicks) {
            self.toggle_prop_key(i, p);
        }
        match close {
            Some(true) => {
                self.lab_material = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_material = false;
            }
            None => {}
        }
    }

    // ---------- Terrain Editor ----------
    fn terrain_lab(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected else { return };
        if !matches!(self.scene.objects[i].shape, Shape::Terrain(_)) {
            self.lab_terrain = false;
            return;
        }
        if self.terrain_preview_dirty && self.terrain_preview.as_ref().is_none_or(|j| j.done) {
            self.terrain_preview_dirty = false;
            self.terrain_preview = Some(Job::new(art::render_async(art::terrain_scene(&self.scene.objects[i]), 200, 140, false)));
        }
        if let Some(j) = &mut self.terrain_preview {
            j.poll(ctx, "terrain_preview");
        }
        let tex_key = (self.hf_rev, self.terrain_show);
        if self.hf_tex.as_ref().is_none_or(|(r, _)| *r != tex_key) {
            if let Shape::Terrain(hf) = &self.scene.objects[i].shape {
                let n = 256usize;
                let px: Vec<Color32> = match self.terrain_show {
                    None => (0..n * n)
                        .map(|k| {
                            let h = hf.get((k % n) * (hf.n - 1) / (n - 1), (k / n) * (hf.n - 1) / (n - 1));
                            let g = (h * 255.0) as u8;
                            Color32::from_rgb(g, g, g)
                        })
                        .collect(),
                    Some(map) => {
                        // the map in a colour of its own, over a faint copy of the heights
                        let tint = match map {
                            crate::engine::terrain_maps::Map::Curvature => [1.0, 0.85, 0.6],
                            crate::engine::terrain_maps::Map::Flow => [0.45, 0.75, 1.0],
                            crate::engine::terrain_maps::Map::Wetness => [0.4, 0.95, 0.7],
                            crate::engine::terrain_maps::Map::Occlusion => [1.0, 1.0, 1.0],
                        };
                        hf.maps()
                            .picture(map, n)
                            .into_iter()
                            .enumerate()
                            .map(|(k, g)| {
                                let h = hf.get((k % n) * (hf.n - 1) / (n - 1), (k / n) * (hf.n - 1) / (n - 1)) as f32;
                                let v = g as f32 / 255.0 * 0.85 + h * 0.15;
                                Color32::from_rgb((v * tint[0] * 255.0) as u8, (v * tint[1] * 255.0) as u8, (v * tint[2] * 255.0) as u8)
                            })
                            .collect()
                    }
                };
                let tex = ctx.load_texture("hf", egui::ColorImage::new([n, n], px), egui::TextureOptions::LINEAR);
                self.hf_tex = Some((tex_key, tex));
            }
        }
        let hf_id = self.hf_tex.as_ref().map(|(_, t)| t.id());
        let prev_id = self.terrain_preview.as_ref().and_then(|j| j.id());
        let mut cmd: Option<&'static str> = None;
        let mut brush: Option<(f64, f64, f64)> = None;
        let mut changed = false;
        let mut close = None;
        let style_now = self.terrain_style;
        egui::Window::new("Terrain Editor")
            .frame(lab_frame())
            .default_pos(Pos2::new(200.0, 110.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // tools
                    ui.vertical(|ui| {
                        ui.set_width(130.0);
                        ui.label(RichText::new("Elevation").color(TEXT_DIM));
                        egui::ComboBox::from_id_salt("tstyle").selected_text(style_now.label()).show_ui(ui, |ui| {
                            for s in TerrainStyle::ALL {
                                ui.selectable_value(&mut self.terrain_style, s, s.label());
                            }
                        });
                        ui.label(RichText::new("Falloff").color(TEXT_DIM));
                        egui::ComboBox::from_id_salt("tfalloff").selected_text(self.terrain_falloff.label()).show_ui(ui, |ui| {
                            for f in Falloff::ALL {
                                ui.selectable_value(&mut self.terrain_falloff, f, f.label());
                            }
                        })
                        .response
                        .on_hover_text("How the next Fractal drops toward the sides. Round: one mountain, highest in the middle. Edges only: full height right across, with a soft drop near the sides (Alpine and Mountain range use it). None: the land runs to the edges. Automatic: whatever suits the style.");
                        for (label, k) in [("Fractal", "new"), ("Smooth", "smooth"), ("Erode", "erode"), ("Water erosion", "rain"), ("Sharpen", "peaks"), ("Plateau", "plateau"), ("Invert", "invert"), ("Clear", "clear")] {
                            if ui.add(egui::Button::new(label).min_size(Vec2::new(120.0, 20.0))).clicked() {
                                cmd = Some(k);
                            }
                        }
                        ui.add(egui::Slider::new(&mut self.terrain_rain, 0.25..=4.0).text("Rain"))
                            .on_hover_text("How much rain one Water erosion click lets fall: more carves deeper gullies and fills the valleys more.");
                        ui.add_space(6.0);
                        ui.label(RichText::new("Grid").color(TEXT_DIM));
                        egui::ComboBox::from_id_salt("tres").selected_text(format!("{0} x {0}", self.terrain_res)).show_ui(ui, |ui| {
                            for r in [64usize, 128, 192, 256, 384, 512] {
                                ui.selectable_value(&mut self.terrain_res, r, format!("{r} x {r}"));
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Brush").color(TEXT_DIM));
                        ui.add(egui::Slider::new(&mut self.brush_size, 2.0..=60.0).text("Size"));
                        ui.add(egui::Slider::new(&mut self.brush_strength, 0.05..=2.0).text("Flow"));
                        ui.label(RichText::new("Drag to raise, right-drag to lower").small().color(TEXT_DIM));
                    });
                    // height map
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Show").color(TEXT_DIM));
                            let now = self.terrain_show.map_or("Heights", |m| m.label());
                            egui::ComboBox::from_id_salt("tshow").selected_text(now).width(150.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.terrain_show, None, "Heights").on_hover_text("Height as brightness: white is the top");
                                for m in crate::engine::terrain_maps::Map::ALL {
                                    ui.selectable_value(&mut self.terrain_show, Some(m), m.label()).on_hover_text(m.tip());
                                }
                            })
                            .response
                            .on_hover_text("What the land's shape says about each point, worked out from the heights. Landscape materials use these to place rock, soil, grass and snow");
                        });
                        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(256.0), Sense::click_and_drag());
                        well(ui.painter(), rect.expand(2.0));
                        if let Some(t) = hf_id {
                            ui.painter().image(t, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        if let Some(pos) = resp.hover_pos() {
                            let r = self.brush_size as f32 * 256.0 / self.terrain_res.max(64) as f32;
                            ui.painter().circle_stroke(pos, r, Stroke::new(1.0, Color32::from_rgb(230, 80, 60)));
                        }
                        let down = ui.input(|i| i.pointer.primary_down() || i.pointer.secondary_down());
                        if (resp.dragged() || (resp.is_pointer_button_down_on() && down)) && resp.interact_pointer_pos().is_some() {
                            let pos = resp.interact_pointer_pos().unwrap();
                            let fx = ((pos.x - rect.left()) / rect.width()) as f64;
                            let fz = ((pos.y - rect.top()) / rect.height()) as f64;
                            let lower = ui.input(|i| i.pointer.secondary_down() || i.modifiers.shift);
                            brush = Some((fx, fz, if lower { -1.0 } else { 1.0 }));
                        }
                    });
                    // preview and colour
                    ui.vertical(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 140.0), Sense::hover());
                        well(ui.painter(), rect.expand(2.0));
                        if let Some(t) = prev_id {
                            ui.painter().image(t, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        if let Shape::Terrain(hf) = &mut self.scene.objects[i].shape {
                            // gradient bar
                            let (gr, _) = ui.allocate_exact_size(Vec2::new(200.0, 14.0), Sense::hover());
                            for k in 0..100 {
                                let c = hf.gradient_color(k as f64 / 100.0);
                                let x0 = gr.left() + gr.width() * k as f32 / 100.0;
                                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x0, gr.top()), Pos2::new(x0 + gr.width() / 100.0 + 0.5, gr.bottom())), 0.0, to_c32(c));
                            }
                            ui.painter().rect_stroke(gr, 0.0, Stroke::new(1.0, Color32::from_gray(15)), StrokeKind::Outside);
                            ui.horizontal_wrapped(|ui| {
                                ui.set_max_width(200.0);
                                for (name, stops) in gradient_presets() {
                                    if ui.small_button(name).clicked() {
                                        hf.gradient = bake_gradient(&stops);
                                        changed = true;
                                    }
                                }
                            });
                            changed |= ui.checkbox(&mut hf.use_gradient, "Colour by altitude").changed();
                            changed |= ui.add(egui::Slider::new(&mut hf.gradient_shift, -0.5..=0.5).text("Shift")).changed();
                            changed |= ui.checkbox(&mut hf.smooth, "Smooth shading").changed();
                            changed |= ui.checkbox(&mut hf.symmetric, "Symmetrical lattice").changed();
                        }
                        ui.add_space(8.0);
                        close = ok_cancel(ui);
                    });
                });
            });
        let (style, res, bs, bf) = (self.terrain_style, self.terrain_res, self.brush_size, self.brush_strength);
        let (falloff, rain) = (self.terrain_falloff, self.terrain_rain);
        if let Shape::Terrain(hf) = &mut self.scene.objects[i].shape {
            if let Some(c) = cmd {
                match c {
                    "new" => {
                        let mut nh = HeightField::generate_with(res, style, hf.seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453) >> 8, falloff);
                        nh.gradient = hf.gradient.clone();
                        nh.use_gradient = hf.use_gradient;
                        nh.gradient_shift = hf.gradient_shift;
                        nh.smooth = hf.smooth;
                        nh.symmetric = hf.symmetric;
                        **hf = nh;
                    }
                    "smooth" => hf.smooth_heights(1),
                    "erode" => {
                        hf.erode(3);
                        hf.normalize();
                    }
                    "rain" => {
                        // a different rain each click, the same for the same terrain
                        let seed = hf.h.iter().step_by(97).fold(hf.seed, |a, v| a.rotate_left(5) ^ v.to_bits());
                        hf.erode_water(rain, seed);
                    }
                    "peaks" => hf.peaks(1.4),
                    "plateau" => hf.plateau(0.8),
                    "clear" => {
                        let mut nh = HeightField::flat(res);
                        nh.gradient = hf.gradient.clone();
                        nh.symmetric = hf.symmetric;
                        **hf = nh;
                    }
                    _ => hf.invert(),
                }
                changed = true;
            }
            if let Some((fx, fz, sign)) = brush {
                let n = hf.n;
                let cx = fx * (n - 1) as f64;
                let cz = fz * (n - 1) as f64;
                let r = bs * n as f64 / res.max(64) as f64;
                let (x0, x1) = ((cx - r).floor().max(0.0) as usize, ((cx + r).ceil() as usize).min(n - 1));
                let (z0, z1) = ((cz - r).floor().max(0.0) as usize, ((cz + r).ceil() as usize).min(n - 1));
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let d = ((x as f64 - cx).powi(2) + (z as f64 - cz).powi(2)).sqrt() / r;
                        if d < 1.0 {
                            let w = (1.0 + (d * std::f64::consts::PI).cos()) * 0.5;
                            let h = &mut hf.h[z * n + x];
                            *h = (*h + (sign * bf * 0.012 * w) as f32).clamp(0.0, 1.0);
                        }
                    }
                }
                hf.rebuild();
                changed = true;
            }
        }
        if changed {
            self.hf_rev += 1;
            self.terrain_preview_dirty = true;
            self.changed();
        }
        match close {
            Some(true) => {
                self.lab_terrain = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_terrain = false;
            }
            None => {}
        }
    }

    // ---------- Object Attributes ----------
    fn attributes_lab(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected else { return };
        let mut changed = false;
        let mut marks = self.key_marks(i);
        let mut close = None;
        egui::Window::new("Object Attributes")
            .frame(lab_frame())
            .default_pos(Pos2::new(260.0, 160.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let o = &mut self.scene.objects[i];
                ui.horizontal(|ui| {
                    ui.label(RichText::new(o.shape.label()).color(RIM));
                    ui.text_edit_singleline(&mut o.name);
                    changed |= ui.checkbox(&mut o.hidden, "Hidden").changed();
                });
                ui.separator();
                changed |= vec_edit(ui, "Origin  ", &mut o.transform.position, 0.1);
                changed |= vec_edit(ui, "Rotation", &mut o.transform.rotation, 0.5);
                if !matches!(o.shape, Shape::Plane) {
                    changed |= vec_edit(ui, "Size    ", &mut o.transform.scale, 0.05);
                }
                if let Shape::Torus { minor } = &mut o.shape {
                    changed |= slider(ui, "Tube thickness", minor, 0.05..=0.5);
                }
                if o.light.is_none() {
                    ui.separator();
                    ui.horizontal(|ui| {
                        for (b, n) in [(Boolean::Neutral, "Neutral"), (Boolean::Positive, "Positive"), (Boolean::Negative, "Negative"), (Boolean::Intersect, "Intersect")] {
                            changed |= ui.radio_value(&mut o.boolean, b, n).changed();
                        }
                    });
                    let mut g = o.group as f64;
                    if ui.add(egui::Slider::new(&mut g, 0.0..=9.0).step_by(1.0).text("Boolean group")).changed() {
                        o.group = g as u32;
                        changed = true;
                    }
                }
                if let Some(l) = &mut o.light {
                    ui.separator();
                    ui.horizontal(|ui| {
                        changed |= ui.radio_value(&mut l.kind, LightKind::Point, "Radial").changed();
                        if ui.radio(matches!(l.kind, LightKind::Spot { .. }), "Spot").clicked() {
                            l.kind = LightKind::Spot { angle_deg: 26.565 };
                            changed = true;
                        }
                        if ui.radio(matches!(l.kind, LightKind::Pyramid { .. }), "Pyramid").on_hover_text("A square spotlight: a pyramid of light spreading from the lamp").clicked() {
                            l.kind = LightKind::Pyramid { angle_deg: 26.565 };
                            changed = true;
                        }
                        changed |= ui.radio_value(&mut l.kind, LightKind::Square, "Square").on_hover_text("A square beam that does not spread").changed();
                        changed |= ui.radio_value(&mut l.kind, LightKind::Parallel, "Parallel").changed();
                    });
                    if let LightKind::Spot { angle_deg } | LightKind::Pyramid { angle_deg } = &mut l.kind {
                        changed |= slider(ui, "Cone angle", angle_deg, 2.0..=80.0);
                    }
                    ui.horizontal(|ui| {
                        changed |= color_edit(ui, "Light colour", &mut l.color);
                        marks.button(ui, Prop::LightColor);
                    });
                    ui.horizontal(|ui| {
                        changed |= slider(ui, "Intensity", &mut l.intensity, 0.0..=5.0);
                        marks.button(ui, Prop::LightIntensity);
                    });
                    ui.horizontal(|ui| {
                        changed |= slider(ui, "Reach", &mut l.range, 1.0..=100.0);
                        marks.button(ui, Prop::LightRange);
                    });
                    ui.horizontal(|ui| {
                        changed |= slider(ui, "Edge softness", &mut l.edge, 0.0..=4.0);
                        marks.button(ui, Prop::LightEdge);
                    });
                    ui.horizontal(|ui| {
                        for (f, n) in [(0u8, "No falloff"), (1, "Linear"), (2, "Squared")] {
                            changed |= ui.radio_value(&mut l.falloff, f, n).changed();
                        }
                    });
                    changed |= ui.checkbox(&mut l.cast_shadows, "Casts shadows").changed();
                    ui.horizontal(|ui| {
                        changed |= slider(ui, "Light size", &mut l.size, 0.0..=20.0);
                        marks.button(ui, Prop::LightSize);
                    });
                    ui.label(RichText::new("With soft shadows on (Render options), a bigger light gives softer shadow edges.").small().color(TEXT_DIM));
                    ui.horizontal(|ui| {
                        changed |= slider(ui, "Volume beam", &mut l.beam, 0.0..=2.0);
                        marks.button(ui, Prop::LightBeam);
                    });
                    ui.label(RichText::new("A visible beam: the air in the light glows, cut by shadows. Slower to render.").small().color(TEXT_DIM));
                    if l.kind != LightKind::Point {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Gel").strong());
                        use crate::engine::image_map::{GELS, IMAGE_EXTENSIONS};
                        let current = match &l.gel {
                            None => "None".to_string(),
                            Some(g) => GELS.iter().find(|(p, _)| *p == g.path).map(|(_, n)| n.to_string()).unwrap_or_else(|| std::path::Path::new(&g.path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()),
                        };
                        ui.horizontal_wrapped(|ui| {
                            if ui.selectable_label(l.gel.is_none(), "None").clicked() && l.gel.is_some() {
                                l.gel = None;
                                changed = true;
                            }
                            for (path, name) in GELS {
                                let on = l.gel.as_ref().is_some_and(|g| g.path == path);
                                if ui.selectable_label(on, name).clicked() && !on {
                                    let keep = l.gel.clone().unwrap_or_default();
                                    l.gel = Some(crate::engine::scene::Gel { path: path.into(), ..keep });
                                    changed = true;
                                }
                            }
                            if ui.button("Picture...").on_hover_text("Shine the light through a picture of your own").clicked() {
                                if let Some(p) = rfd::FileDialog::new().set_title("Pick a picture for the light to shine through").add_filter("Pictures", &IMAGE_EXTENSIONS).pick_file() {
                                    let keep = l.gel.clone().unwrap_or_default();
                                    l.gel = Some(crate::engine::scene::Gel { path: p.to_string_lossy().into_owned(), ..keep });
                                    changed = true;
                                }
                            }
                        });
                        if let Some(g) = &mut l.gel {
                            ui.label(RichText::new(format!("Shining through: {current}")).small());
                            changed |= slider(ui, "Gel size", &mut g.size, 0.05..=4.0);
                            changed |= slider(ui, "Gel turn", &mut g.turn, -180.0..=180.0);
                        }
                        ui.label(RichText::new("Its colours tint the light and its dark parts block it, in the beam too.").small().color(TEXT_DIM));
                    }
                }
                ui.add_space(6.0);
                close = ok_cancel(ui);
            });
        if changed {
            self.changed();
        }
        for p in std::mem::take(&mut marks.clicks) {
            self.toggle_prop_key(i, p);
        }
        match close {
            Some(true) => {
                self.lab_attributes = false;
                self.lab_snapshot = None;
            }
            Some(false) => {
                self.restore_snapshot();
                self.lab_attributes = false;
            }
            None => {}
        }
    }

    // ---------- Sky & Fog editor ----------
    fn sky_lab(&mut self, ctx: &egui::Context) {
        let mut c = false;
        let mut offer_moonlight = false;
        let mut open = true;
        let nano = self.nano.as_ref().and_then(|j| j.id());
        let mut marks = self.sky_key_marks();
        egui::Window::new("Edit Sky&Fog")
            .frame(lab_frame())
            .open(&mut open)
            .default_pos(Pos2::new(240.0, 100.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let s = &mut self.scene.sky;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(190.0, 120.0), Sense::hover());
                        well(ui.painter(), rect.expand(2.0));
                        if let Some(t) = nano {
                            ui.painter().image(t, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        egui::ComboBox::from_label("Sky mode").selected_text(s.mode.label()).show_ui(ui, |ui| {
                            for m in [SkyMode::Soft, SkyMode::Darker, SkyMode::Custom, SkyMode::Off] {
                                if ui.selectable_value(&mut s.mode, m, m.label()).changed() {
                                    s.atmosphere = m != SkyMode::Off;
                                    c = true;
                                }
                            }
                        });
                        c |= slider(ui, "Sun height", &mut s.sun_elevation, -30.0..=90.0);
                        c |= slider(ui, "Sun direction", &mut s.sun_azimuth, 0.0..=360.0);
                        ui.horizontal(|ui| {
                            c |= color_edit(ui, "Sun colour", &mut s.sun_color);
                            marks.button(ui, SkyProp::SunColor);
                        });
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Sun intensity", &mut s.sun_intensity, 0.0..=2.0);
                            marks.button(ui, SkyProp::SunIntensity);
                        });
                        ui.horizontal(|ui| {
                            c |= color_edit(ui, "Solar halo colour", &mut s.sun_halo_color);
                            marks.button(ui, SkyProp::SunHaloColor);
                        });
                        ui.horizontal(|ui| {
                            c |= color_edit(ui, "Sun disc colour", &mut s.sun_disc_color);
                            marks.button(ui, SkyProp::SunDiscColor);
                        });
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Glow tightness", &mut s.glow_exponent, 1.0..=80.0);
                            marks.button(ui, SkyProp::GlowTightness);
                        });
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Disc size", &mut s.disc_size, 0.2..=15.0);
                            marks.button(ui, SkyProp::DiscSize);
                        });
                        c |= ui.checkbox(&mut s.sun_visible, "Show sun disc").changed();
                        if s.sun_visible && !s.moon {
                            ui.horizontal(|ui| {
                                ui.label("Sun style");
                                egui::ComboBox::from_id_salt("sun_style").selected_text(s.sun_style.label()).show_ui(ui, |ui| {
                                    for st in crate::engine::sky::SunStyle::ALL {
                                        c |= ui.selectable_value(&mut s.sun_style, st, st.label()).changed();
                                    }
                                })
                                .response
                                .on_hover_text("Bright: the classic sun, light added to the sky so it glows white at its heart. Solid colour and Gradient show the disc's colours as they are, untouched by haze: a big orange sunset sun, or a yellow-to-pink retro sun.");
                            });
                            if s.sun_style == crate::engine::sky::SunStyle::Gradient {
                                c |= color_edit(ui, "Sun disc bottom colour", &mut s.sun_disc_color_b);
                            }
                            if s.sun_style != crate::engine::sky::SunStyle::Bright {
                                c |= slider(ui, "Disc edge softness", &mut s.sun_edge, 0.0..=1.0);
                            }
                        }
                        let moon = ui
                            .checkbox(&mut s.moon, "Moon instead of the sun")
                            .on_hover_text("Draw the sun as the moon, with its real face (NASA's Lunar Reconnaissance Orbiter map). Moon phase: 0 full, 90 half, 180 new; past 180 the other side is lit. Switching it on offers to make the sky a moonlit night.")
                            .changed();
                        c |= moon;
                        offer_moonlight |= moon && s.moon;
                        if s.moon {
                            ui.horizontal(|ui| {
                                c |= slider(ui, "Moon phase", &mut s.moon_phase, 0.0..=360.0);
                                marks.button(ui, SkyProp::MoonPhase);
                            });
                            ui.horizontal(|ui| {
                                c |= slider(ui, "Moon tilt", &mut s.moon_tilt, -180.0..=180.0);
                                marks.button(ui, SkyProp::MoonTilt);
                            });
                            ui.horizontal(|ui| {
                                c |= slider(ui, "Moon dark side", &mut s.moon_earthshine, 0.0..=1.0);
                                marks.button(ui, SkyProp::MoonEarthshine);
                            });
                            ui.horizontal(|ui| {
                                c |= slider(ui, "Moon edge softness", &mut s.moon_softness, 0.0..=1.0);
                                marks.button(ui, SkyProp::MoonSoftness);
                            });
                        }
                        c |= ui.checkbox(&mut s.rings, "Halo rings").changed();
                        c |= ui.checkbox(&mut s.stars, "Stars at night").changed();
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Sky colours").color(TEXT_DIM));
                        ui.horizontal(|ui| {
                            c |= color_edit(ui, "Sky dome", &mut s.dome_color);
                            marks.button(ui, SkyProp::DomeColor);
                        });
                        ui.horizontal(|ui| {
                            c |= color_edit(ui, "Horizon", &mut s.horizon_color);
                            marks.button(ui, SkyProp::HorizonColor);
                        });
                        ui.horizontal(|ui| {
                            c |= color_edit(ui, "Background (atmosphere off)", &mut s.flat_color);
                            marks.button(ui, SkyProp::BackgroundColor);
                        });
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Horizon glow height", &mut s.horizon_spread, 0.5..=8.0);
                            marks.button(ui, SkyProp::HorizonGlow);
                        });
                        ui.label(RichText::new("Clouds").color(TEXT_DIM));
                        c |= ui.checkbox(&mut s.cumulus.enabled, "Cumulus clouds").changed();
                        c |= ui.checkbox(&mut s.stratus.enabled, "Stratus clouds").changed();
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Frequency", &mut s.frequency, 0.002..=0.06);
                            marks.button(ui, SkyProp::CloudFrequency);
                        });
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Amplitude", &mut s.amplitude, 0.0..=4.0);
                            marks.button(ui, SkyProp::CloudAmplitude);
                        });
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Turbulence", &mut s.turbulence, 0.0..=1.0);
                            marks.button(ui, SkyProp::Turbulence);
                        });
                        ui.horizontal(|ui| {
                            c |= color_edit(ui, "Stratus colour", &mut s.stratus.color);
                            marks.button(ui, SkyProp::StratusColor);
                        });
                        c |= slider(ui, "Wind X", &mut s.cloud_offset.0, -500.0..=500.0);
                        c |= slider(ui, "Wind Z", &mut s.cloud_offset.1, -500.0..=500.0);
                        c |= ui.checkbox(&mut s.cloud_shadows, "Cloud shadows").changed();
                        ui.label(RichText::new("Sea of clouds").color(TEXT_DIM));
                        c |= ui
                            .checkbox(&mut s.cloud_sea.enabled, "Sea of clouds")
                            .on_hover_text("A layer of thick cloud with a billowing top filling the valleys: put the camera above it and the peaks rise out of the clouds, with the land below hidden.")
                            .changed();
                        if s.cloud_sea.enabled {
                            let sea = &mut s.cloud_sea;
                            c |= slider(ui, "Top height", &mut sea.height, -50.0..=500.0);
                            c |= slider(ui, "Depth", &mut sea.depth, 1.0..=400.0);
                            c |= slider(ui, "Billow size", &mut sea.billow_size, 5.0..=400.0);
                            c |= slider(ui, "Billow height", &mut sea.billow_height, 0.0..=80.0);
                            c |= slider(ui, "Softness", &mut sea.visibility, 0.5..=60.0);
                            c |= color_edit(ui, "Sunlit tops", &mut sea.color_top);
                            c |= color_edit(ui, "Shade", &mut sea.color_shadow);
                        }
                        ui.label(RichText::new("Atmosphere").color(TEXT_DIM));
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Haze distance", &mut s.haze_scale, 30.0..=3000.0);
                            marks.button(ui, SkyProp::HazeDistance);
                        });
                        c |= ui.checkbox(&mut s.rainbow, "Rainbow").changed();
                        ui.horizontal(|ui| {
                            c |= slider(ui, "Ambient", &mut s.ambient_intensity, 0.0..=1.0);
                            marks.button(ui, SkyProp::Ambient);
                        });
                        c |= ui.checkbox(&mut s.sky_light, "Sky light on upward faces").changed();
                        c |= ui.checkbox(&mut s.mirror_below, "Mirror the sky below the horizon").on_hover_text("With no ground in the way, the sky below the horizon is the picture of the sky above it, as in Bryce. Off: everything below the horizon is haze.").changed();
                    });
                });
            });
        if !open {
            self.lab_sky = false;
        }
        if c {
            self.sky_changed();
        }
        for p in std::mem::take(&mut marks.clicks) {
            self.toggle_sky_key(p);
        }
        if offer_moonlight {
            self.moon_offer = true;
        }
        self.moonlight_dialog(ctx);
    }

    /// Asked when the moon is switched on: make the sky a moonlit night, or keep it as it is.
    fn moonlight_dialog(&mut self, ctx: &egui::Context) {
        if !self.moon_offer {
            return;
        }
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::NULL.with("moonlight offer")).frame(lab_frame()).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.heading("Make it a moonlit night?");
            ui.add_space(4.0);
            ui.label("The moon now stands where the sun was, but the sky and its light are still set for the sun.");
            ui.add_space(4.0);
            ui.label(
                RichText::new("Moonlight makes the light pale blue and dim, the sky dark blue, the haze, fog and clouds night-coloured, and switches on the stars. The moon is raised if it is low. Undo puts everything back.")
                    .color(TEXT_DIM),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Make it moonlit").clicked() {
                    choice = Some(true);
                }
                if ui.button("Keep my settings").clicked() {
                    choice = Some(false);
                }
            });
        });
        if modal.should_close() && choice.is_none() {
            choice = Some(false);
        }
        if let Some(moonlit) = choice {
            self.moon_offer = false;
            if moonlit {
                self.scene.sky.make_moonlit();
                self.sky_changed();
            }
        }
    }

    // ---------- Object list ----------
    fn list_lab(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut remove = None;
        let mut changed = false;
        egui::Window::new("Object List")
            .frame(lab_frame())
            .open(&mut open)
            .default_pos(Pos2::new(900.0, 140.0))
            .default_size(Vec2::new(240.0, 300.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (i, o) in self.scene.objects.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let mut t = RichText::new(&o.name);
                            if o.hidden {
                                t = t.weak();
                            }
                            if ui.selectable_label(self.selected == Some(i), t).clicked() {
                                self.selected = Some(i);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button(icon(ui, Icon::Close)).clicked() {
                                    remove = Some(i);
                                }
                                if ui.small_button(if o.hidden { "show" } else { "hide" }).clicked() {
                                    o.hidden = !o.hidden;
                                    changed = true;
                                }
                            });
                        });
                    }
                });
            });
        if let Some(i) = remove {
            self.scene.objects.remove(i);
            self.selected = None;
            changed = true;
        }
        if changed {
            self.changed();
        }
        if !open {
            self.lab_list = false;
        }
    }

    // ---------- Document Setup: output resolution and aspect ratio ----------
    fn docsetup_lab(&mut self, ctx: &egui::Context) {
        // (aspect name, use, sizes)
        const FORMATS: &[(&str, &str, &[(u32, u32, &str)])] = &[
            ("16:9", "Widescreen / HD video", &[(1280, 720, "HD 720p"), (1920, 1080, "Full HD 1080p"), (2560, 1440, "QHD 1440p"), (3840, 2160, "4K UHD"), (5120, 2880, "5K"), (7680, 4320, "8K UHD")]),
            ("16:10", "Laptop & desktop screens", &[(1280, 800, "WXGA"), (1920, 1200, "WUXGA"), (2560, 1600, "WQXGA"), (3840, 2400, "WQUXGA")]),
            ("21:9", "Ultrawide monitors", &[(2560, 1080, "UW-FHD"), (3440, 1440, "UW-QHD"), (5120, 2160, "5K ultrawide")]),
            ("32:9", "Super ultrawide, two screens side by side", &[(3840, 1080, "Dual 1080p"), (5120, 1440, "Super UW / dual 1440p"), (7680, 2160, "Dual 4K")]),
            ("2.39:1", "Cinema scope", &[(1920, 804, "2K scope"), (4096, 1716, "4K DCI scope")]),
            ("1.85:1", "Cinema flat", &[(1998, 1080, "2K flat"), (3996, 2160, "4K DCI flat")]),
            ("17:9", "DCI cinema container", &[(2048, 1080, "DCI 2K"), (4096, 2160, "DCI 4K")]),
            ("4:3", "Classic screens, tablets", &[(1024, 768, "XGA"), (1600, 1200, "UXGA"), (2048, 1536, "QXGA"), (4096, 3072, "4K 4:3")]),
            ("3:2", "Photography", &[(1500, 1000, "1.5 MP"), (3000, 2000, "6 MP"), (6000, 4000, "24 MP")]),
            ("1:1", "Square / social posts", &[(1080, 1080, "Instagram"), (2048, 2048, "2K square"), (4096, 4096, "4K square")]),
            ("4:5", "Portrait social posts", &[(1080, 1350, "Portrait post"), (2160, 2700, "Portrait 2x")]),
            ("9:16", "Vertical video / phone", &[(1080, 1920, "Stories / Reels / Shorts"), (2160, 3840, "Vertical 4K")]),
            ("~9:19.5", "Phone wallpapers", &[(1080, 2400, "Android 1080p"), (1179, 2556, "iPhone"), (1290, 2796, "iPhone Max"), (1440, 3200, "Android QHD+")]),
            ("2:1", "360 panorama (equirectangular)", &[(4096, 2048, "4K panorama"), (8192, 4096, "8K panorama")]),
        ];
        let mut open = true;
        let mut new_size: Option<(u32, u32)> = None;
        let (cw, ch) = self.render_size;
        egui::Window::new("Document Setup")
            .frame(lab_frame())
            .open(&mut open)
            .default_pos(Pos2::new(260.0, 120.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("Current output: {}  ({:.1} megapixels)", super::size_label(self.render_size), cw as f64 * ch as f64 / 1e6)).strong());
                ui.add_space(4.0);
                egui::Grid::new("formats").num_columns(3).spacing(Vec2::new(10.0, 6.0)).striped(true).show(ui, |ui| {
                    for (ratio, use_, sizes) in FORMATS {
                        ui.label(RichText::new(*ratio).strong());
                        ui.label(RichText::new(*use_).color(TEXT_DIM));
                        ui.vertical(|ui| {
                            for row in sizes.chunks(3) {
                                ui.horizontal(|ui| {
                                    for (w, h, name) in row.iter() {
                                        let sel = self.render_size == (*w, *h);
                                        if ui.selectable_label(sel, format!("{name}  {w}x{h}")).clicked() {
                                            new_size = Some((*w, *h));
                                        }
                                    }
                                });
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Custom size");
                    let (mut w, mut h) = self.render_size;
                    let rw = ui.add(egui::DragValue::new(&mut w).range(16..=8192).suffix(" px wide"));
                    ui.label("x");
                    let rh = ui.add(egui::DragValue::new(&mut h).range(16..=8192).suffix(" px high"));
                    ui.checkbox(&mut self.lock_aspect, "Keep aspect");
                    if rw.changed() {
                        if self.lock_aspect {
                            h = ((w as f64) * ch as f64 / cw as f64).round().clamp(16.0, 8192.0) as u32;
                        }
                        new_size = Some((w, h));
                    }
                    if rh.changed() {
                        if self.lock_aspect {
                            w = ((h as f64) * cw as f64 / ch as f64).round().clamp(16.0, 8192.0) as u32;
                        }
                        new_size = Some((w, h));
                    }
                    if ui.button("Portrait / landscape").on_hover_text("Swap width and height").clicked() {
                        new_size = Some((ch, cw));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Scale");
                    for (f, name) in [(0.25, "25%"), (0.5, "50%"), (2.0, "200%")] {
                        if ui.button(name).clicked() {
                            let w = ((cw as f64 * f).round() as u32).clamp(16, 8192);
                            let h = ((ch as f64 * f).round() as u32).clamp(16, 8192);
                            new_size = Some((w, h));
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    egui::ComboBox::from_label("Rays per pixel").selected_text(self.sampling.label()).show_ui(ui, |ui| {
                        for s in [
                            crate::engine::render::Sampling::One,
                            crate::engine::render::Sampling::Grid(2),
                            crate::engine::render::Sampling::Six,
                            crate::engine::render::Sampling::Grid(3),
                            crate::engine::render::Sampling::Jittered(3),
                            crate::engine::render::Sampling::Grid(4),
                        ] {
                            ui.selectable_value(&mut self.sampling, s, s.label());
                        }
                    });
                    ui.checkbox(&mut self.antialias, "Anti-aliasing");
                });
                ui.label(RichText::new("Big sizes (4K, 8K) render in the background; the document shows a scaled copy and Save image writes the full size.").small().color(TEXT_DIM));
                ui.label(RichText::new("The camera's field of view is measured across the picture. A very wide picture (32:9) keeps the view from side to side and shows less above and below; a tall phone picture shows much more above and below. Raise the field of view for very wide pictures, or lower it for phones, to keep the framing.").small().color(TEXT_DIM));
            });
        if let Some(s) = new_size {
            if s != self.render_size {
                self.render_size = s;
                if s.0 == 2 * s.1 {
                    // equirectangular sizes go with the panorama camera
                    self.scene.camera.projection = crate::engine::camera::Projection::Panorama;
                } else if self.scene.camera.projection == crate::engine::camera::Projection::Panorama {
                    self.scene.camera.projection = crate::engine::camera::Projection::Perspective;
                }
                self.changed();
            }
        }
        if !open {
            self.lab_docsetup = false;
        }
    }

    // ---------- Bryce 3D asset library ----------

    pub(super) fn import_bryce_folder(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title("Select your Bryce 3D folder (the one with the Presets folder)");
        if let Some(src) = self.lib_index.as_ref().map(|i| std::path::PathBuf::from(&i.source_folder)).filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(src);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.lib_progress = Some(crate::library::spawn_import(folder));
            self.lab_library = true;
        }
    }

    fn poll_library(&mut self) {
        let Some(p) = &self.lib_progress else { return };
        let state = p.lock().map(|s| s.clone()).unwrap_or_default();
        if !state.finished {
            return;
        }
        self.lib_progress = None;
        match (state.index, state.error) {
            (Some(ix), _) => {
                let n = ix.assets.iter().filter(|a| a.usable).count();
                self.lib_thumbs.clear();
                self.lib_size = Some(crate::library::library_size());
                self.lib_index = Some(ix);
                self.notify(format!("Bryce 3D assets imported: {n} ready to use. They are kept in Vista Forge's own library."), None);
            }
            (_, Some(e)) => self.notify(format!("Import failed: {e}"), None),
            _ => {}
        }
    }

    fn lib_thumb(&mut self, ctx: &egui::Context, rel: &str, budget: &mut usize) -> Option<egui::TextureId> {
        if let Some(t) = self.lib_thumbs.get(rel) {
            return Some(t.id());
        }
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        let path = crate::library::library_dir().join(rel);
        let img = image::open(&path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
        let t = ctx.load_texture(format!("lib-{rel}"), ci, egui::TextureOptions::LINEAR);
        let id = t.id();
        self.lib_thumbs.insert(rel.to_string(), t);
        Some(id)
    }

    /// Add an object preset in front of the camera, keeping its boolean groups separate.
    pub(super) fn add_preset_objects(&mut self, mut objs: Vec<Object>, name: &str) {
        let base = self.scene.objects.iter().map(|o| o.group).max().unwrap_or(0);
        let abase = self.scene.objects.iter().map(|o| o.assembly).max().unwrap_or(0);
        let cam = self.view_camera();
        let f = cam.forward();
        let flat = v3(f.x, 0.0, f.z).normalized();
        let at = cam.position + flat * 26.0;
        for o in &mut objs {
            if o.group != 0 {
                o.group += base;
            }
            if o.assembly != 0 {
                o.assembly += abase;
            }
            o.move_by(v3(at.x, 0.0, at.z));
        }
        let first = self.scene.objects.len();
        let n = objs.len();
        self.scene.objects.extend(objs);
        self.selected = Some(first);
        self.selection = (first..first + n).collect();
        self.changed();
        self.notify(format!("Added \"{name}\" ({n} objects)"), None);
    }

    pub(super) fn library_lab(&mut self, ctx: &egui::Context) {
        self.poll_library();
        let mut open = true;
        let mut action: Option<(crate::library::AssetKind, String, String)> = None;
        let mut import_new = false;
        let mut rebuild = false;
        let mut open_folder = false;
        let mut budget = 10usize;
        egui::Window::new("Preset Library (Bryce 3D assets)")
            .open(&mut open)
            .default_pos(Pos2::new(230.0, 110.0))
            .default_size(Vec2::new(760.0, 560.0))
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if let Some(p) = &self.lib_progress {
                    let s = p.lock().map(|s| s.clone()).unwrap_or_default();
                    ui.label(RichText::new("Importing your Bryce 3D folder...").strong());
                    let frac = if s.total > 0 { s.done as f32 / s.total as f32 } else { 0.0 };
                    ui.add(egui::ProgressBar::new(frac).show_percentage());
                    ui.label(s.stage);
                    ui.ctx().request_repaint();
                    return;
                }
                let Some(ix) = self.lib_index.clone() else {
                    ui.add_space(8.0);
                    ui.label(RichText::new("No Bryce 3D assets imported yet.").strong().size(15.0));
                    ui.label("Select your Bryce 3D folder (the one with the Presets folder). Vista Forge copies every asset file into its own library and converts the object, material and sky presets, so they stay available even if the Bryce folder is deleted later.");
                    ui.add_space(8.0);
                    if ui.button(RichText::new("Import Bryce 3D folder...").strong()).clicked() {
                        import_new = true;
                    }
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("From {}", ix.source_folder)).color(TEXT_DIM));
                    if let Some(sz) = self.lib_size {
                        ui.label(RichText::new(format!("· {} original files kept · {:.0} MB", ix.originals.len(), sz as f64 / 1e6)).color(TEXT_DIM));
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Import another folder...").clicked() {
                        import_new = true;
                    }
                    if ui.button("Rebuild from stored copies").on_hover_text("Convert again from the copies kept in the library (no Bryce folder needed)").clicked() {
                        rebuild = true;
                    }
                    if ui.button("Open library folder").clicked() {
                        open_folder = true;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    for k in [crate::library::AssetKind::Object, crate::library::AssetKind::Material, crate::library::AssetKind::Sky, crate::library::AssetKind::Texture, crate::library::AssetKind::Scene] {
                        let n = ix.assets.iter().filter(|a| a.kind == k).count();
                        if n == 0 && k == crate::library::AssetKind::Scene {
                            continue;
                        }
                        if ui.selectable_label(self.lib_tab == k, format!("{} ({n})", k.label())).clicked() {
                            self.lib_tab = k;
                            self.lib_source = None;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Search");
                    ui.add(egui::TextEdit::singleline(&mut self.lib_filter).desired_width(160.0));
                    let mut sources: Vec<String> = ix.assets.iter().filter(|a| a.kind == self.lib_tab).map(|a| a.source.clone()).collect();
                    sources.dedup();
                    egui::ComboBox::from_id_salt("lib_source").selected_text(self.lib_source.clone().unwrap_or_else(|| "All libraries".into())).show_ui(ui, |ui| {
                        if ui.selectable_label(self.lib_source.is_none(), "All libraries").clicked() {
                            self.lib_source = None;
                        }
                        for s in sources {
                            if ui.selectable_label(self.lib_source.as_deref() == Some(s.as_str()), &s).clicked() {
                                self.lib_source = Some(s);
                            }
                        }
                    });
                    let hint = match self.lib_tab {
                        crate::library::AssetKind::Object => "Click to add to the scene",
                        crate::library::AssetKind::Material => "Click to put it on the selected object",
                        crate::library::AssetKind::Sky => "Click to use this sky",
                        crate::library::AssetKind::Scene => "Click to open",
                        crate::library::AssetKind::Texture => "Click to paint it on the selected object",
                    };
                    ui.label(RichText::new(hint).color(TEXT_DIM));
                });
                ui.add_space(4.0);
                let filter = self.lib_filter.to_lowercase();
                let items: Vec<crate::library::Asset> = ix
                    .assets
                    .iter()
                    .filter(|a| a.kind == self.lib_tab)
                    .filter(|a| self.lib_source.as_ref().is_none_or(|s| &a.source == s))
                    .filter(|a| filter.is_empty() || a.name.to_lowercase().contains(&filter))
                    .cloned()
                    .collect();
                let tile = match self.lib_tab {
                    crate::library::AssetKind::Material => Vec2::new(84.0, 84.0),
                    crate::library::AssetKind::Texture => Vec2::new(84.0, 84.0),
                    _ => Vec2::new(128.0, 90.0),
                };
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let cols = ((ui.available_width() + 6.0) / (tile.x + 6.0)).floor().max(1.0) as usize;
                    for row in items.chunks(cols) {
                      ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for a in row {
                            ui.vertical(|ui| {
                                ui.set_width(tile.x);
                                let (rect, resp) = ui.allocate_exact_size(tile, if a.usable { Sense::click() } else { Sense::hover() });
                                let p = ui.painter_at(rect.expand(1.0));
                                well(&p, rect);
                                if ui.is_rect_visible(rect) {
                                    if let Some(rel) = &a.thumb {
                                        if let Some(t) = self.lib_thumb(ui.ctx(), rel, &mut budget) {
                                            p.image(t, rect.shrink(1.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                        }
                                    } else {
                                        p.text(rect.center(), egui::Align2::CENTER_CENTER, "texture", egui::FontId::proportional(11.0), Color32::from_gray(170));
                                    }
                                }
                                if resp.hovered() && a.usable {
                                    p.rect_stroke(rect, 2.0, Stroke::new(2.0, Color32::from_rgb(40, 80, 220)), StrokeKind::Inside);
                                }
                                let resp = resp.on_hover_text(format!("{}\n{}", a.name, a.source));
                                if resp.clicked() {
                                    action = Some((a.kind, a.id.clone(), a.name.clone()));
                                }
                                ui.add(egui::Label::new(RichText::new(&a.name).size(11.0).color(if a.usable { TEXT } else { TEXT_DIM })).truncate());
                            });
                        }
                      });
                      ui.add_space(4.0);
                    }
                    if budget == 0 {
                        ui.ctx().request_repaint();
                    }
                });
            });
        if !open {
            self.lab_library = false;
        }
        if import_new {
            self.import_bryce_folder();
        }
        if rebuild {
            self.lib_progress = Some(crate::library::spawn_import(crate::library::library_dir().join("originals")));
        }
        if open_folder {
            super::show_in_folder(&crate::library::library_dir());
        }
        if let Some((kind, id, name)) = action {
            use crate::library::AssetKind as K;
            match kind {
                K::Object => match crate::library::load_objects(&id) {
                    Ok(objs) => self.add_preset_objects(objs, &name),
                    Err(e) => self.notify(e, None),
                },
                K::Material => match (self.selected.filter(|i| *i < self.scene.objects.len()), crate::library::load_material(&id)) {
                    (Some(i), Ok(m)) => {
                        let all = self.selected_all();
                        for &j in &all {
                            self.scene.objects[j].material = m.clone();
                        }
                        self.changed();
                        let on = if all.len() > 1 { format!("{} objects", all.len()) } else { self.scene.objects[i].name.clone() };
                        self.notify(format!("Material \"{name}\" put on {on}"), None);
                    }
                    (None, _) => self.notify("Select an object first, then click a material.".into(), None),
                    (_, Err(e)) => self.notify(e, None),
                },
                K::Sky => match crate::library::load_sky(&id) {
                    Ok(s) => {
                        self.scene.sky = s;
                        self.sky_changed();
                        self.notify(format!("Sky \"{name}\" in use (sun position from the original; colours are defaults)"), None);
                    }
                    Err(e) => self.notify(e, None),
                },
                K::Scene => {
                    if self.confirm_discard() {
                        let p = crate::library::scene_path(&id);
                        self.open_path(&p);
                    }
                }
                K::Texture => {
                    let all = self.selected_all();
                    if all.is_empty() {
                        self.notify("Select an object first, then click a texture.".into(), None);
                    } else {
                        match crate::library::load_texture(&id) {
                            Ok(t) => {
                                for &j in &all {
                                    let o = &mut self.scene.objects[j];
                                    // models with several parts: every part takes it
                                    let mats: Vec<&mut crate::engine::scene::Material> = if o.parts.is_empty() { vec![&mut o.material] } else { o.parts.iter_mut().collect() };
                                    for m in mats {
                                        crate::library::apply_texture(m, &t);
                                    }
                                }
                                self.changed();
                                let on = if all.len() > 1 { format!("{} objects", all.len()) } else { self.scene.objects[all[0]].name.clone() };
                                let what = match (t.drives.color, t.drives.bump) {
                                    (true, true) => "its colour and bumps",
                                    (true, false) => "its colour",
                                    _ => "its bumps",
                                };
                                self.notify(format!("Texture \"{name}\" gives {on} {what} (edit it in the Materials Composer)"), None);
                            }
                            Err(e) => self.notify(e, None),
                        }
                    }
                }
            }
        }
    }
}
