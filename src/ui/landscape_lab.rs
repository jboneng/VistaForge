//! The Landscape Lab: a material's landscape layers, each with its surface and the rules that
//! place it, and a live preview on the object itself.

use super::labs::{color_edit, lab_frame, ok_cancel};
use super::widgets::*;
use super::{art, Job, StudioApp};
use crate::engine::landscape::{Band, Landscape, Layer, Toward};
use crate::engine::presets;
use crate::engine::texture::Mapping;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Vec2};

/// The most layers a landscape can have.
pub const MAX_LAYERS: usize = 16;
const PREVIEW: (u32, u32) = (320, 210);

/// A rule's band: a tick to use it, then its range and edge softness.
fn band_row(ui: &mut egui::Ui, label: &str, tip: &str, b: &mut Band, range: std::ops::RangeInclusive<f64>, soft_max: f64, unit: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut b.on, label).on_hover_text(tip).changed();
    });
    if b.on {
        ui.indent(label, |ui| {
            ui.horizontal(|ui| {
                ui.label("from");
                changed |= ui.add(egui::DragValue::new(&mut b.low).range(range.clone()).speed(0.005 * (range.end() - range.start())).suffix(unit).max_decimals(2)).changed();
                ui.label("to");
                changed |= ui.add(egui::DragValue::new(&mut b.high).range(range.clone()).speed(0.005 * (range.end() - range.start())).suffix(unit).max_decimals(2)).changed();
                ui.label("soft");
                changed |= ui.add(egui::DragValue::new(&mut b.soft).range(0.0..=soft_max).speed(soft_max * 0.005).suffix(unit).max_decimals(2)).on_hover_text("How wide the fade at each edge is").changed();
            });
        });
    }
    changed
}

/// Put library texture `name` on a layer, set up for landscapes, keeping its size and
/// large-scale variation.
fn set_texture(layer: &mut Layer, name: &str) {
    let old = &layer.texture;
    let mut t = presets::texture(name);
    t.mapping = Mapping::Triplanar;
    t.fade_detail = true;
    t.scale = old.scale;
    t.macro_amount = old.macro_amount;
    t.macro_size = old.macro_size;
    layer.texture = t;
}

impl StudioApp {
    /// Open the Landscape Lab on the edited material of the selected object, giving it a
    /// starting landscape if it has none.
    pub(super) fn open_lab_landscape(&mut self) {
        let Some(i) = self.selected.filter(|i| *i < self.scene.objects.len()) else { return };
        let before = self.edited_material(i).landscape.clone();
        if before.is_none() {
            self.edited_material(i).landscape = Some(Landscape::starter());
            self.changed();
        }
        self.landscape_snapshot = Some(before);
        self.landscape_layer = 0;
        self.lab_landscape = true;
        self.landscape_preview_dirty = true;
    }

    pub(super) fn landscape_lab(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected.filter(|i| *i < self.scene.objects.len()) else {
            self.lab_landscape = false;
            return;
        };
        if self.edited_material(i).landscape.is_none() {
            self.lab_landscape = false;
            return;
        }
        if self.landscape_preview_dirty && self.landscape_preview.as_ref().is_none_or(|j| j.done) {
            self.landscape_preview_dirty = false;
            let mut o = self.scene.objects[i].clone();
            o.material = self.edited_material(i).clone();
            o.parts.clear();
            let scene = art::landscape_scene(&o, &self.scene.sky);
            self.landscape_preview = Some(Job::new(art::render_async(scene, PREVIEW.0, PREVIEW.1, false)));
        }
        if let Some(j) = &mut self.landscape_preview {
            j.poll(ctx, "landscape_preview");
        }
        let prev_id = self.landscape_preview.as_ref().and_then(|j| j.id());
        let names: Vec<String> = presets::texture_library().into_iter().map(|t| t.name).collect();
        let is_terrain = matches!(self.scene.objects[i].shape, crate::engine::scene::Shape::Terrain(_));
        let mut changed = false;
        let mut close = None;
        let mut remove_all = false;
        let mut sel = self.landscape_layer;
        {
            let ls = self.edited_material(i).landscape.as_mut().unwrap();
            sel = sel.min(ls.layers.len().saturating_sub(1));
            egui::Window::new("Landscape Lab")
                .frame(lab_frame())
                .default_pos(Pos2::new(240.0, 90.0))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal_top(|ui| {
                        // the stack, top layer first
                        ui.vertical(|ui| {
                            ui.set_width(170.0);
                            ui.label(RichText::new("Layers (top first)").color(TEXT_DIM));
                            let mut action: Option<(usize, i32)> = None;
                            for k in (0..ls.layers.len()).rev() {
                                ui.horizontal(|ui| {
                                    changed |= ui.checkbox(&mut ls.layers[k].enabled, "").on_hover_text("Show this layer").changed();
                                    if ui.selectable_label(sel == k, &ls.layers[k].name).clicked() {
                                        sel = k;
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("▼").on_hover_text("Lower: under the layer below").clicked() && k > 0 {
                                            action = Some((k, -1));
                                        }
                                        if ui.small_button("▲").on_hover_text("Raise: over the layer above").clicked() && k + 1 < ls.layers.len() {
                                            action = Some((k, 1));
                                        }
                                    });
                                });
                            }
                            if let Some((k, d)) = action {
                                let j = (k as i32 + d) as usize;
                                ls.layers.swap(k, j);
                                if sel == k {
                                    sel = j;
                                } else if sel == j {
                                    sel = k;
                                }
                                changed = true;
                            }
                            ui.horizontal(|ui| {
                                if ui.add_enabled(ls.layers.len() < MAX_LAYERS, egui::Button::new("Add")).on_hover_text("A new layer on top of the selected one").clicked() {
                                    let at = (sel + 1).min(ls.layers.len());
                                    let mut l = Layer::default();
                                    l.name = format!("Layer {}", ls.layers.len() + 1);
                                    ls.layers.insert(at, l);
                                    sel = at;
                                    changed = true;
                                }
                                if ui.add_enabled(!ls.layers.is_empty(), egui::Button::new("Copy")).clicked() {
                                    let mut l = ls.layers[sel].clone();
                                    l.name = format!("{} copy", l.name);
                                    ls.layers.insert(sel + 1, l);
                                    sel += 1;
                                    changed = true;
                                }
                                if ui.add_enabled(ls.layers.len() > 1, egui::Button::new("Delete")).clicked() {
                                    ls.layers.remove(sel);
                                    sel = sel.saturating_sub(1);
                                    changed = true;
                                }
                            });
                            ui.add_space(6.0);
                            egui::ComboBox::from_id_salt("ls_presets")
                                .selected_text("Presets...")
                                .width(150.0)
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(false, "Starting stack").on_hover_text("Rock, scree in the gullies, grass and snow").clicked() {
                                        *ls = Landscape::starter();
                                        sel = 0;
                                        changed = true;
                                    }
                                    for (name, preset) in Landscape::presets() {
                                        if ui.selectable_label(false, name).clicked() {
                                            *ls = preset;
                                            sel = 0;
                                            changed = true;
                                        }
                                    }
                                })
                                .response
                                .on_hover_text("Replace the layers with a ready-made landscape");
                            if ui.button("No landscape").on_hover_text("Go back to the plain material and its textures").clicked() {
                                remove_all = true;
                            }
                            ui.add_space(8.0);
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(PREVIEW.0 as f32 * 0.52, PREVIEW.1 as f32 * 0.52), Sense::hover());
                            well(ui.painter(), rect.expand(2.0));
                            if let Some(t) = prev_id {
                                ui.painter().image(t, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                            }
                            ui.add_space(6.0);
                            close = ok_cancel(ui);
                        });
                        ui.separator();
                        // the selected layer
                        let Some(layer) = ls.layers.get_mut(sel) else { return };
                        ui.vertical(|ui| {
                            ui.set_width(330.0);
                            egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Name");
                                    changed |= ui.text_edit_singleline(&mut layer.name).changed();
                                });
                                ui.label(RichText::new("Surface").strong());
                                egui::ComboBox::from_label("Texture").selected_text(&layer.texture.name).height(320.0).show_ui(ui, |ui| {
                                    for n in &names {
                                        if ui.selectable_label(&layer.texture.name == n, n).clicked() {
                                            set_texture(layer, n);
                                            changed = true;
                                        }
                                    }
                                });
                                changed |= ui.add(egui::Slider::new(&mut layer.texture.scale, 0.05..=100.0).logarithmic(true).text("Size")).on_hover_text("The pattern's size: larger is coarser").changed();
                                changed |= color_edit(ui, "Tint (multiplies the texture's colours)", &mut layer.tint);
                                changed |= ui.add(egui::Slider::new(&mut layer.bump, -2.0..=2.0).text("Bump")).changed();
                                changed |= ui.add(egui::Slider::new(&mut layer.specular, 0.0..=1.0).text("Shine")).on_hover_text("Highlights, for wet rock and ice").changed();
                                changed |= ui.add(egui::Slider::new(&mut layer.reflection, 0.0..=1.0).text("Reflection")).changed();
                                changed |= ui.add(egui::Slider::new(&mut layer.glow, 0.0..=3.0).text("Glow")).on_hover_text("Light the layer gives off by itself: lava, neon").changed();
                                changed |= ui
                                    .add(egui::Slider::new(&mut layer.texture.macro_amount, 0.0..=1.0).text("Large-scale variation"))
                                    .on_hover_text("Broad patches of lighter or darker, warmer or cooler colour, so a big terrain doesn't look repeated")
                                    .changed();
                                ui.add_space(4.0);
                                ui.label(RichText::new("Where it lies").strong());
                                changed |= ui.add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).text("Opacity")).on_hover_text("How much it covers where all its rules agree").changed();
                                let r = &mut layer.rules;
                                changed |= band_row(ui, "Altitude", "Height within the object: 0 its lowest point, 1 its highest", &mut r.altitude, 0.0..=1.0, 0.3, "");
                                changed |= band_row(ui, "Slope", "Steepness: 0° flat, 90° a sheer wall", &mut r.slope, 0.0..=90.0, 30.0, "°");
                                ui.horizontal(|ui| {
                                    changed |= ui.checkbox(&mut r.facing.on, "Facing").on_hover_text("Which way the slopes face: snow on shaded slopes, dry grass on sunny ones").changed();
                                });
                                if r.facing.on {
                                    ui.indent("facing", |ui| {
                                        let mut kind = match r.facing.toward {
                                            Toward::Sun => 0,
                                            Toward::AwayFromSun => 1,
                                            Toward::Direction(_) => 2,
                                        };
                                        let before = kind;
                                        ui.horizontal(|ui| {
                                            ui.selectable_value(&mut kind, 0, "the sun");
                                            ui.selectable_value(&mut kind, 1, "away from the sun");
                                            ui.selectable_value(&mut kind, 2, "a direction");
                                        });
                                        if kind != before {
                                            r.facing.toward = match kind {
                                                0 => Toward::Sun,
                                                1 => Toward::AwayFromSun,
                                                _ => Toward::Direction(0.0),
                                            };
                                            changed = true;
                                        }
                                        if let Toward::Direction(d) = &mut r.facing.toward {
                                            changed |= ui.add(egui::Slider::new(d, 0.0..=360.0).suffix("°").text("compass")).on_hover_text("0° faces +Z, 90° faces +X (as the sun's direction)").changed();
                                        }
                                        changed |= ui.add(egui::Slider::new(&mut r.facing.spread, 5.0..=90.0).suffix("°").text("spread")).changed();
                                    });
                                }
                                let note = if is_terrain { "" } else { " (terrains only: other objects count as plain, dry, open ground)" };
                                ui.label(RichText::new(format!("The land's shape{note}")).color(TEXT_DIM));
                                changed |= band_row(ui, "Ridges and hollows", "-1 a deep hollow or gully, 0 plain ground, 1 a sharp ridge", &mut r.curvature, -1.0..=1.0, 0.5, "");
                                changed |= band_row(ui, "Water flow", "0 where no water runs, 1 the main river", &mut r.flow, 0.0..=1.0, 0.3, "");
                                changed |= band_row(ui, "Wetness", "0 dry, 1 where water collects", &mut r.wetness, 0.0..=1.0, 0.3, "");
                                changed |= band_row(ui, "Open sky", "0 enclosed (narrow valleys, feet of cliffs), 1 open", &mut r.open_sky, 0.0..=1.0, 0.3, "");
                                ui.label(RichText::new("Edges").color(TEXT_DIM));
                                changed |= ui.add(egui::Slider::new(&mut r.breakup, 0.0..=1.0).text("Breakup")).on_hover_text("How much a noise moves the edges, so they're ragged instead of smooth bands").changed();
                                changed |= ui.add(egui::Slider::new(&mut r.breakup_size, 0.5..=200.0).logarithmic(true).suffix(" m").text("wiggle size")).changed();
                                changed |= ui
                                    .add(egui::Slider::new(&mut layer.height_blend, 0.0..=1.0).text("Pattern decides edge"))
                                    .on_hover_text("At its edges the layer shows first on the high spots of its own pattern: snow fills the cracks, grass pokes through sand")
                                    .changed();
                            });
                        });
                    });
                });
        }
        self.landscape_layer = sel;
        if remove_all {
            self.edited_material(i).landscape = None;
            self.lab_landscape = false;
            self.landscape_snapshot = None;
            self.changed();
            return;
        }
        if changed {
            self.landscape_preview_dirty = true;
            self.changed();
        }
        match close {
            Some(true) => {
                self.lab_landscape = false;
                self.landscape_snapshot = None;
            }
            Some(false) => {
                if let Some(old) = self.landscape_snapshot.take() {
                    self.edited_material(i).landscape = old;
                    self.changed();
                }
                self.lab_landscape = false;
            }
            None => {}
        }
    }
}
