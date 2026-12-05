//! Boolean commands, OBJ model import, picture maps and saved materials.

use super::widgets::*;
use super::StudioApp;
use crate::engine::image_map::{self, MapKind, MapSlot, Maps, Projection, BUILTIN, IMAGE_EXTENSIONS};
use crate::engine::math::v3;
use crate::engine::scene::{Boolean, Material, Shape};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Vec2};
use std::collections::HashMap;

/// What a click in the picture-map editor asks for (done after the window is drawn).
pub enum MapAction {
    Browse(MapKind),
    Builtin(MapKind, &'static str),
    Remove(MapKind),
}

/// Shapes the boolean cuts work on.
pub fn boolean_ready(shape: &Shape) -> bool {
    matches!(shape, Shape::Sphere | Shape::Cube | Shape::Cylinder | Shape::Cone | Shape::Pyramid)
}

/// What a still picture could play: an animated GIF or the numbered sequence it belongs to
/// (worked out once per picture, as reading a GIF's frames takes a moment).
fn clip_offer(path: &str) -> Option<(String, image_map::Clip)> {
    static SEEN: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Option<(String, image_map::Clip)>>>> = std::sync::OnceLock::new();
    if path.is_empty() || path.starts_with("builtin:") {
        return None;
    }
    let seen = SEEN.get_or_init(Default::default);
    if let Some(o) = seen.lock().ok()?.get(path) {
        return o.clone();
    }
    let offer = if let Some((count, fps)) = image_map::gif_info(path) {
        Some((format!("Play the GIF ({count} frames)"), image_map::Clip { gif: Some(path.to_string()), count, fps, ..Default::default() }))
    } else {
        image_map::sequence_of(path).map(|frames| (format!("Play the picture sequence ({} pictures)", frames.len()), image_map::Clip { frames, ..Default::default() }))
    };
    seen.lock().ok()?.insert(path.to_string(), offer.clone());
    offer
}

/// Under a picture: the moving picture it plays (speed, start, what happens at the end), or a
/// button to play it when it can. Returns whether anything changed.
fn clip_row(ui: &mut egui::Ui, kind: MapKind, slot: Option<&mut image_map::MapSlot>) -> bool {
    let Some(s) = slot else { return false };
    let mut changed = false;
    match &mut s.clip {
        Some(c) => {
            ui.label("");
            ui.label("");
            icon_label(ui, Icon::Play, RichText::new(format!("{} frames", c.len())).color(TEXT_DIM), TEXT_DIM).on_hover_text("A moving picture: each moment of the animation shows its frame");
            ui.horizontal(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut c.fps).speed(0.1).range(0.1..=120.0).suffix(" fps")).on_hover_text("Frames a second").changed();
                changed |= ui.add(egui::DragValue::new(&mut c.start).speed(0.05).prefix("from ").suffix(" s")).on_hover_text("The moment of the animation the first frame shows").changed();
                egui::ComboBox::from_id_salt(("clip_end", kind.label())).selected_text(c.end.label()).width(110.0).show_ui(ui, |ui| {
                    for e in image_map::ClipEnd::ALL {
                        changed |= ui.selectable_value(&mut c.end, e, e.label()).changed();
                    }
                });
            });
            if ui.small_button(icon(ui, Icon::Stop)).on_hover_text("Stop: show the still picture instead").clicked() {
                s.clip = None;
                changed = true;
            }
            ui.end_row();
        }
        None => {
            if let Some((label, clip)) = clip_offer(&s.path) {
                ui.label("");
                ui.label("");
                if ui.small_button((icon(ui, Icon::Play), label)).on_hover_text("Play it as a moving picture over the animation").clicked() {
                    s.clip = Some(clip);
                    changed = true;
                }
                ui.end_row();
            }
        }
    }
    changed
}

/// The picture maps part of the Materials Composer. Returns whether anything changed.
/// `flat_shape`: the object is flat in its own top view (disc, square, terrain, plane), for the
/// warning about projections that lie edge-on to it.
pub fn maps_editor(ui: &mut egui::Ui, maps: &mut Maps, thumbs: &HashMap<String, egui::TextureId>, action: &mut Option<MapAction>, marks: &mut super::timeline::KeyMarks, flat_shape: bool) -> bool {
    let mut changed = false;
    egui::Grid::new("map_slots").num_columns(5).spacing(Vec2::new(6.0, 3.0)).show(ui, |ui| {
        for kind in MapKind::ALL {
            ui.label(kind.label()).on_hover_text(kind.tip());
            let slot = maps.slot_mut(kind);
            match slot {
                Some(s) => {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), egui::Sense::click());
                    well(ui.painter(), rect);
                    if let Some(t) = thumbs.get(&s.path) {
                        ui.painter().image(*t, rect.shrink(1.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    } else if image_map::picture(&s.path).is_none() {
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "!", egui::FontId::proportional(13.0), Color32::from_rgb(200, 40, 40));
                    }
                    if resp.on_hover_text(format!("{}\nClick to pick another picture", s.path)).clicked() {
                        *action = Some(MapAction::Browse(kind));
                    }
                    let mut name = s.file_name();
                    if name.chars().count() > 18 {
                        name = name.chars().take(17).collect::<String>() + "…";
                    }
                    ui.label(RichText::new(name).color(TEXT_DIM));
                    let max = if matches!(kind, MapKind::Bump | MapKind::Normal | MapKind::Glow | MapKind::Environment) { 4.0 } else { 1.0 };
                    changed |= ui
                        .add(egui::Slider::new(&mut s.strength, 0.0..=max).show_value(true))
                        .on_hover_text("Strength: how much the picture acts")
                        .changed();
                    ui.horizontal(|ui| {
                        if kind == MapKind::Glow {
                            marks.button(ui, crate::engine::track::Prop::MapGlow);
                        }
                        changed |= ui.checkbox(&mut s.invert, "Invert").on_hover_text("Use the picture's negative (white becomes black)").changed();
                        if ui.small_button(icon(ui, Icon::Close)).on_hover_text("Remove this picture").clicked() {
                            *action = Some(MapAction::Remove(kind));
                        }
                    });
                }
                None => {
                    ui.label("");
                    if ui.button("Load picture...").on_hover_text(format!("{}\nPNG, JPEG, WebP, TIFF, BMP, TGA, GIF, QOI, HDR or EXR; or a video (needs ffmpeg), which plays", kind.tip())).clicked() {
                        *action = Some(MapAction::Browse(kind));
                    }
                    ui.menu_button(("Built-in", icon(ui, Icon::Caret)), |ui| {
                        for (path, label) in BUILTIN {
                            if ui.button(label).clicked() {
                                *action = Some(MapAction::Builtin(kind, path));
                                ui.close();
                            }
                        }
                    });
                    ui.label("");
                }
            }
            ui.end_row();
            changed |= clip_row(ui, kind, maps.slot_mut(kind).as_mut());
        }
    });
    ui.horizontal(|ui| {
        egui::ComboBox::from_label("Projection").selected_text(maps.projection.label()).show_ui(ui, |ui| {
            for p in Projection::ALL {
                changed |= ui.selectable_value(&mut maps.projection, p, p.label()).on_hover_text(p.tip()).changed();
            }
        });
    })
    .response
    .on_hover_text(maps.projection.tip());
    if maps.any_surface() {
        if let Some(w) = maps.projection.edge_on(flat_shape) {
            ui.label(RichText::new(w).small().color(Color32::from_rgb(235, 170, 80)));
        }
    }
    use crate::engine::track::Prop;
    ui.horizontal(|ui| {
        ui.label("Repeat");
        changed |= ui.add(egui::DragValue::new(&mut maps.tile.0).speed(0.05).range(0.01..=500.0).prefix("across ")).changed();
        changed |= ui.add(egui::DragValue::new(&mut maps.tile.1).speed(0.05).range(0.01..=500.0).prefix("up ")).changed();
        marks.button(ui, Prop::MapTile);
        ui.label("Shift");
        changed |= ui.add(egui::DragValue::new(&mut maps.offset.0).speed(0.01)).on_hover_text("In repeats: a whole 1 brings the picture back to where it was").changed();
        changed |= ui.add(egui::DragValue::new(&mut maps.offset.1).speed(0.01)).on_hover_text("In repeats: a whole 1 brings the picture back to where it was").changed();
        marks.button(ui, Prop::MapOffset);
    });
    ui.horizontal(|ui| {
        ui.label("Turn");
        changed |= ui
            .add(egui::DragValue::new(&mut maps.rotation).speed(1.0).suffix("°"))
            .on_hover_text("Turns the pictures round their middle (round the world's centre for pictures laid out in world units). Keyed, it can spin on and on")
            .changed();
        marks.button(ui, Prop::MapRotation);
    });
    changed
}

impl StudioApp {
    /// Apply a picture-map action to material `m`. Returns a message for the person, if any.
    /// `fps`: the animation's frames a second (a video becomes pictures at that rate).
    pub(super) fn run_map_action(m: &mut Material, a: MapAction, fps: f64) -> Option<String> {
        match a {
            MapAction::Remove(k) => {
                *m.maps.slot_mut(k) = None;
                None
            }
            MapAction::Builtin(k, path) => {
                set_slot(m, k, path);
                if let Some(s) = m.maps.slot_mut(k) {
                    s.clip = None;
                }
                None
            }
            MapAction::Browse(k) => {
                let mut exts: Vec<&str> = IMAGE_EXTENSIONS.to_vec();
                exts.sort_unstable();
                let mut all = exts.clone();
                all.extend(crate::library::VIDEO_EXTENSIONS);
                let file = rfd::FileDialog::new()
                    .set_title(format!("Pick a picture or video for the {}", k.label().to_lowercase()))
                    .add_filter("Pictures and videos", &all)
                    .add_filter("Pictures", &exts)
                    .add_filter("Videos (needs ffmpeg)", &crate::library::VIDEO_EXTENSIONS)
                    .pick_file()?;
                let path = file.to_string_lossy().into_owned();
                let name = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                // a video plays as the pictures ffmpeg makes of it
                if crate::library::is_video(&path) {
                    let frames = match crate::library::video_frames(&path, fps) {
                        Ok(f) => f,
                        Err(e) => return Some(e),
                    };
                    let n = frames.len();
                    set_slot(m, k, &frames[0]);
                    if let Some(s) = m.maps.slot_mut(k) {
                        s.clip = Some(image_map::Clip { frames, fps, ..Default::default() });
                    }
                    return Some(format!("{} plays {name}: {n} frames at {fps} a second", k.label()));
                }
                if let Some(e) = image_map::check(&path) {
                    return Some(e);
                }
                let kept = crate::library::keep_picture(&path).unwrap_or(path);
                image_map::reload(&kept);
                set_slot(m, k, &kept);
                // an animated GIF plays at once
                let gif = image_map::gif_info(&kept);
                if let Some(s) = m.maps.slot_mut(k) {
                    s.clip = gif.map(|(count, gif_fps)| image_map::Clip { gif: Some(kept.clone()), count, fps: gif_fps, ..Default::default() });
                }
                match gif {
                    Some((count, _)) => Some(format!("{} plays {name}: an animated GIF of {count} frames", k.label())),
                    None => Some(format!("{} set to {name}", k.label())),
                }
            }
        }
    }

    // ---------- booleans ----------

    fn next_group(&self) -> u32 {
        self.scene.objects.iter().map(|o| o.group).max().unwrap_or(0) + 1
    }

    /// Solids in the selection (no planes, lights or terrains), primary first.
    fn boolean_members(&self) -> Vec<usize> {
        let mut all = self.selected_all();
        if let Some(p) = self.selected {
            all.retain(|&i| i != p);
            all.insert(0, p);
        }
        all.retain(|&i| {
            let o = &self.scene.objects[i];
            o.light.is_none() && !matches!(o.shape, Shape::Plane)
        });
        all
    }

    pub(super) fn boolean_op(&mut self, op: &str) {
        let members = self.boolean_members();
        if members.is_empty() {
            self.notify("Select the objects first (Shift+click adds to the selection).".into(), None);
            return;
        }
        let g = self.next_group();
        let names = |s: &Self, v: &[usize]| v.iter().map(|&i| s.scene.objects[i].name.clone()).collect::<Vec<_>>().join(", ");
        let msg = match op {
            "subtract" | "intersect" | "union" if members.len() < 2 => {
                self.notify("Select at least two objects: click one, then Shift+click the others.".into(), None);
                return;
            }
            "subtract" => {
                let keep = members[0];
                for (k, &i) in members.iter().enumerate() {
                    let o = &mut self.scene.objects[i];
                    o.group = g;
                    o.boolean = if k == 0 { Boolean::Positive } else { Boolean::Negative };
                }
                format!("\"{}\" is cut by {}", self.scene.objects[keep].name, names(self, &members[1..]))
            }
            "intersect" => {
                for &i in &members {
                    self.scene.objects[i].group = g;
                    self.scene.objects[i].boolean = Boolean::Intersect;
                }
                format!("Only the overlap of {} is kept", names(self, &members))
            }
            "union" => {
                for &i in &members {
                    self.scene.objects[i].group = g;
                    self.scene.objects[i].boolean = Boolean::Positive;
                }
                format!("{} joined into one solid group", names(self, &members))
            }
            "group" => {
                for &i in &members {
                    self.scene.objects[i].group = g;
                    if self.scene.objects[i].boolean == Boolean::Neutral {
                        self.scene.objects[i].boolean = Boolean::Positive;
                    }
                }
                format!("Grouped {} objects (group {g})", members.len())
            }
            "ungroup" | "clear" => {
                for &i in &members {
                    self.scene.objects[i].group = 0;
                    self.scene.objects[i].boolean = Boolean::Neutral;
                }
                format!("Boolean removed from {} object{}", members.len(), if members.len() == 1 { "" } else { "s" })
            }
            mode => {
                let b = match mode {
                    "positive" => Boolean::Positive,
                    "negative" => Boolean::Negative,
                    "intersecting" => Boolean::Intersect,
                    _ => Boolean::Neutral,
                };
                for &i in &members {
                    self.scene.objects[i].boolean = b;
                }
                format!("{} set to {mode}", names(self, &members))
            }
        };
        let odd: Vec<String> = members.iter().map(|&i| &self.scene.objects[i]).filter(|o| !boolean_ready(&o.shape)).map(|o| o.name.clone()).collect();
        let note = if odd.is_empty() { String::new() } else { format!(". Note: {} can't be cut (booleans work on spheres, cubes, cylinders, cones and pyramids)", odd.join(", ")) };
        self.changed();
        self.notify(format!("{msg}{note}. Render to see the result."), None);
    }

    pub(super) fn boolean_menu(&mut self, ui: &mut egui::Ui) {
        let n = self.boolean_members().len();
        ui.label(RichText::new("Click the object to keep, Shift+click the others").color(TEXT_DIM).small());
        let items: [(&str, &str, &str, usize); 3] = [
            ("Subtract", "subtract", "Cut the other selected objects out of the active one (the one with handles)", 2),
            ("Intersect", "intersect", "Keep only the space every selected object shares", 2),
            ("Union", "union", "Join the selected objects into one solid; negative objects later cut all of them", 2),
        ];
        for (label, op, tip, min) in items {
            if ui.add_enabled(n >= min, egui::Button::new(label)).on_hover_text(tip).on_disabled_hover_text("Select at least two solids first").clicked() {
                self.boolean_op(op);
                ui.close();
            }
        }
        ui.separator();
        for (label, op, tip) in [
            ("Make Positive", "positive", "A solid that negative objects of its group cut"),
            ("Make Negative", "negative", "Invisible; removes its volume from the positive objects of its group"),
            ("Make Intersecting", "intersecting", "Only the overlap with the other intersecting objects of its group stays"),
        ] {
            if ui.add_enabled(n >= 1, egui::Button::new(label)).on_hover_text(tip).clicked() {
                self.boolean_op(op);
                ui.close();
            }
        }
        ui.separator();
        if ui.add_enabled(n >= 1, egui::Button::new("Boolean Group")).on_hover_text("Put the selected objects in one boolean group (to make objects act as one, use Objects > Group Objects, Ctrl+G)").clicked() {
            self.boolean_op("group");
            ui.close();
        }
        if ui.add_enabled(n >= 1, egui::Button::new("Remove Boolean")).on_hover_text("Take the selected objects out of their boolean group").clicked() {
            self.boolean_op("clear");
            ui.close();
        }
        ui.label(RichText::new("Works on spheres, cubes, cylinders, cones and pyramids.").color(TEXT_DIM).small());
    }

    /// Ctrl+G / Ctrl+Shift+G: Group / Ungroup Objects (boolean groups are in the menu only).
    pub(super) fn group_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let ungroup = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::G)));
        let group = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::G)));
        if ungroup {
            self.ungroup_objects();
        } else if group {
            self.group_objects();
        }
    }

    // ---------- object files (.vfobj) ----------

    /// Save the selected objects to an object file of the person's choosing.
    pub(super) fn export_objects_dialog(&mut self) {
        let sel = self.selected_all();
        if sel.is_empty() {
            self.notify("Select the objects to save first".into(), None);
            return;
        }
        let objs: Vec<_> = sel.iter().map(|&i| crate::engine::animation::standalone(&self.scene.animation, &self.scene.objects[i])).collect();
        let name = if objs.len() == 1 { objs[0].name.clone() } else { format!("{} objects", objs.len()) };
        let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Save objects")
            .set_file_name(format!("{}.{}", safe.trim(), crate::object_file::EXTENSION))
            .add_filter("Vista Forge objects", &[crate::object_file::EXTENSION])
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(crate::object_file::EXTENSION);
        }
        let file_name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(name);
        match crate::object_file::save(&path, &file_name, &objs) {
            Ok(missing) if missing.is_empty() => self.notify(format!("Saved {} to {}", if objs.len() == 1 { format!("\"{}\"", objs[0].name) } else { format!("{} objects", objs.len()) }, path.display()), None),
            Ok(missing) => self.notify(format!("Saved to {}, but these pictures could not be read and were left out: {}", path.display(), missing.join(", ")), None),
            Err(e) => self.notify(format!("Could not save the objects: {e}"), None),
        }
    }

    pub(super) fn import_objects_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().set_title("Add objects").add_filter("Vista Forge objects", &[crate::object_file::EXTENSION]).pick_file() {
            self.import_object_file(&p);
        }
    }

    /// Add the objects of an object file in front of the camera, selected.
    pub(super) fn import_object_file(&mut self, path: &std::path::Path) {
        match crate::object_file::load(path) {
            Ok((name, objs)) => self.add_preset_objects(objs, &name),
            Err(e) => self.notify(format!("Could not add the objects: {e}"), None),
        }
    }

    // ---------- 3D models (OBJ, glTF, STL) ----------

    pub(super) fn import_model_dialog(&mut self, keep_everything: bool) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Import 3D model")
            .add_filter("3D models (OBJ, glTF, STL)", &["obj", "gltf", "glb", "stl", "OBJ", "GLTF", "GLB", "STL"])
            .add_filter("Wavefront OBJ", &["obj", "OBJ"])
            .add_filter("glTF", &["gltf", "glb", "GLTF", "GLB"])
            .add_filter("STL (3D printing)", &["stl", "STL"])
            .pick_file()
        {
            self.import_model_with(&p, keep_everything);
        }
    }

    pub(super) fn import_model(&mut self, path: &std::path::Path) {
        self.import_model_with(path, false);
    }

    pub(super) fn import_model_with(&mut self, path: &std::path::Path, keep_everything: bool) {
        match crate::engine::obj::import_any(path, 10.0, keep_everything) {
            Ok(mut imp) => {
                let mut errors = Vec::new();
                errors.extend(crate::library::keep_material_pictures(&mut imp.object.material));
                for m in &mut imp.object.parts {
                    errors.extend(crate::library::keep_material_pictures(m));
                }
                let cam = self.view_camera();
                let f = cam.forward();
                let flat = v3(f.x, 0.0, f.z).normalized();
                let at = cam.position + flat * 26.0;
                imp.object.transform.position.x = at.x;
                imp.object.transform.position.z = at.z;
                let name = imp.object.name.clone();
                let tris = match &imp.object.shape {
                    Shape::Mesh(m) => m.tris.len(),
                    _ => 0,
                };
                let parts = imp.object.parts.len().max(1);
                self.scene.objects.push(imp.object);
                self.selected = Some(self.scene.objects.len() - 1);
                self.changed();
                imp.notes.extend(errors);
                let mut extra = imp.about.as_ref().map(|a| format!("; {a}")).unwrap_or_default();
                if !imp.notes.is_empty() {
                    extra += &format!(" ({} notes)", imp.notes.len());
                }
                self.notify(format!("Imported \"{name}\": {tris} triangles, {parts} material{}, {} picture{}{extra}", if parts == 1 { "" } else { "s" }, imp.pictures.len(), if imp.pictures.len() == 1 { "" } else { "s" }), None);
                if !imp.notes.is_empty() {
                    self.import_notes = imp.notes;
                    self.lab_notes = true;
                }
            }
            Err(e) => self.notify(format!("Could not import the model: {e}"), None),
        }
    }
}

fn set_slot(m: &mut Material, k: MapKind, path: &str) {
    let slot = m.maps.slot_mut(k);
    match slot {
        Some(s) => s.path = path.to_string(),
        None => *slot = Some(MapSlot::new(path)),
    }
    // sensible starting points for a fresh picture
    match k {
        MapKind::Bump => {
            if let Some(s) = m.maps.bump.as_mut() {
                s.strength = s.strength.max(1.0);
            }
        }
        MapKind::Reflection => {
            if m.reflection == 0.0 {
                m.reflection = 0.5;
            }
        }
        MapKind::Glow => {
            if m.glow == 0.0 {
                m.glow_color = v3(1.0, 1.0, 1.0);
            }
        }
        MapKind::Environment => {
            if m.reflection == 0.0 {
                m.reflection = 0.6;
            }
        }
        _ => {}
    }
}
