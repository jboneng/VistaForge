//! Grouping and alignment: Group / Ungroup Objects (objects that act as one), and the
//! Objects > Arrange > Alignment tools that place, turn, size, spread, copy and mirror the selection.
//!
//! Everything works on "units": a group whole, or an ungrouped object on its own. Sizes and
//! places are measured on bounding boxes lined up with the world's x, y and z.

use super::StudioApp;
use crate::engine::geometry::{Aabb, World};
use crate::engine::math::{v3, Mat3, Rng, Vec3};
use crate::engine::scene::{Scene, Transform};
use egui::RichText;

use super::widgets::TEXT_DIM;

/// What the next click in the document picks for an alignment tool.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Pick {
    Position,
    Size,
    Rotation,
    All,
    OnTop,
    Align,
    /// A point on a surface; true also tilts the selection to the slope there.
    Surface(bool),
}

impl Pick {
    /// The status line while waiting for the click.
    pub(super) fn prompt(self) -> &'static str {
        match self {
            Pick::Position => "Click the object to match the position of",
            Pick::Size => "Click the object to match the size of",
            Pick::Rotation => "Click the object to match the rotation of",
            Pick::All => "Click the object to match the position, rotation and size of",
            Pick::OnTop => "Click the object to place the selection on top of",
            Pick::Align => "Click the object to align to",
            Pick::Surface(_) => "Click the spot on a surface to place the selection on",
        }
    }
}

/// The alignment tool windows (one open at a time).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Window {
    Align,
    Distribute,
    Replicate,
    Randomize,
}

/// Objects > Arrange > Alignment > Match Size, once the target is picked: the selection as it was, so
/// the preview can be redone or cancelled.
pub(super) struct MatchSize {
    pub target: usize,
    pub start: Vec<(usize, Transform)>,
}

/// Settings of Replicate: each copy is the one before moved, turned and sized by these.
#[derive(Clone)]
pub(super) struct Replicate {
    pub count: u32,
    pub offset: Vec3,
    pub turn: Vec3,
    pub size_pct: f64,
    /// Turn around the original's centre (rings, spiral stairs) instead of each copy's own.
    pub around_original: bool,
}

/// Settings of Randomize: how far each thing may move, turn and change size, either way.
#[derive(Clone)]
pub(super) struct Randomize {
    pub shift: Vec3,
    pub turn: Vec3,
    pub size_pct: f64,
}

/// The state of the alignment tools.
pub(super) struct Tools {
    pub picking: Option<Pick>,
    pub window: Option<Window>,
    pub match_size: Option<MatchSize>,
    /// The sides Match Size matches: width (x), height (y), depth (z). Kept between uses.
    pub size_axes: [bool; 3],
    /// Align, per axis: 0 leave, 1 low side (left, bottom, front), 2 centre, 3 high side.
    pub align: [u8; 3],
    pub distribute_axis: usize,
    /// Distribute with equal gaps between the things, instead of equal steps between centres.
    pub distribute_gaps: bool,
    pub grid: f64,
    pub replicate: Replicate,
    pub randomize: Randomize,
}

impl Default for Tools {
    fn default() -> Self {
        Tools {
            picking: None,
            window: None,
            match_size: None,
            size_axes: [false, true, false],
            align: [2, 0, 2],
            distribute_axis: 0,
            distribute_gaps: false,
            grid: 1.0,
            replicate: Replicate { count: 5, offset: v3(3.0, 0.0, 0.0), turn: Vec3::ZERO, size_pct: 100.0, around_original: false },
            randomize: Randomize { shift: v3(1.0, 0.0, 1.0), turn: v3(0.0, 180.0, 0.0), size_pct: 20.0 },
        }
    }
}

// ---------- geometry helpers ----------

/// The middle of the underside of a box.
pub(super) fn bottom_centre(b: Aabb) -> Vec3 {
    v3((b.min.x + b.max.x) * 0.5, b.min.y, (b.min.z + b.max.z) * 0.5)
}

fn centre(b: Aabb) -> Vec3 {
    (b.min + b.max) * 0.5
}

fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.min(b.min), max: a.max.max(b.max) }
}

/// `v` with its `k`th axis set to `x`.
fn with_axis(v: Vec3, k: usize, x: f64) -> Vec3 {
    match k {
        0 => v3(x, v.y, v.z),
        1 => v3(v.x, x, v.z),
        _ => v3(v.x, v.y, x),
    }
}

/// Only the `k`th axis of `x`.
fn on_axis(k: usize, x: f64) -> Vec3 {
    with_axis(Vec3::ZERO, k, x)
}

/// The turn that takes direction `a` onto direction `b` (both unit length), the short way.
pub(super) fn turn_between(a: Vec3, b: Vec3) -> Mat3 {
    let c = a.dot(b).clamp(-1.0, 1.0);
    let axis = a.cross(b);
    let s = axis.length();
    if s < 1e-9 {
        if c > 0.0 {
            return Mat3::IDENTITY;
        }
        // opposite: half a turn around any axis square to `a`
        let (p, _) = a.any_orthonormal();
        return turn_about(p, std::f64::consts::PI);
    }
    turn_about(axis * (1.0 / s), s.atan2(c))
}

/// A turn by `angle` radians around the unit `axis` (Rodrigues' formula).
pub(super) fn turn_about(k: Vec3, angle: f64) -> Mat3 {
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    Mat3::from_rows(
        v3(t * k.x * k.x + c, t * k.x * k.y - s * k.z, t * k.x * k.z + s * k.y),
        v3(t * k.x * k.y + s * k.z, t * k.y * k.y + c, t * k.y * k.z - s * k.x),
        v3(t * k.x * k.z - s * k.y, t * k.y * k.z + s * k.x, t * k.z * k.z + c),
    )
}

/// Grow `members` by `f` along the world's x, y and z about `pivot`: positions spread out
/// from it and each object's own size grows to match.
fn scale_about(scene: &mut Scene, members: &[usize], pivot: Vec3, f: Vec3) {
    for &i in members {
        let t = &mut scene.objects[i].transform;
        let k = t.local_factors(f);
        t.position = pivot + (t.position - pivot).mul_elem(f);
        t.scale = t.scale.mul_elem(k);
    }
}

/// Turn `members` rigidly by `turn` around `pivot`.
pub(super) fn turn_members(scene: &mut Scene, members: &[usize], turn: Mat3, pivot: Vec3) {
    for &i in members {
        let t = &mut scene.objects[i].transform;
        t.position = pivot + turn.mul_vec(t.position - pivot);
        t.rotation = (turn * Mat3::euler_deg(t.rotation)).to_euler_deg();
    }
}

/// Move `members` by `d`.
fn shift_members(scene: &mut Scene, members: &[usize], d: Vec3) {
    for &i in members {
        let p = &mut scene.objects[i].transform.position;
        *p = *p + d;
    }
}

/// Mirror `members` across the plane through `pivot` square to world axis `k`. Each object
/// becomes its true mirror image: its own x size goes negative and its turn is mirrored.
fn mirror_members(scene: &mut Scene, members: &[usize], k: usize, pivot: Vec3) {
    let refl = Mat3::scale(with_axis(Vec3::ONE, k, -1.0));
    let flip_x = Mat3::scale(v3(-1.0, 1.0, 1.0));
    for &i in members {
        let t = &mut scene.objects[i].transform;
        t.position = pivot + refl.mul_vec(t.position - pivot);
        // refl * R * S = (refl * R * flip_x) * (flip_x * S), and the first part is a turn
        t.rotation = (refl * Mat3::euler_deg(t.rotation) * flip_x).to_euler_deg();
        t.scale = v3(-t.scale.x, t.scale.y, t.scale.z);
    }
}

/// A random number between -1 and 1.
fn spread(rng: &mut Rng) -> f64 {
    rng.next_f64() * 2.0 - 1.0
}

/// A labelled x, y, z row of number fields. Returns whether any changed.
fn vec_row(ui: &mut egui::Ui, label: &str, v: &mut Vec3, speed: f64, suffix: &str, tip: &str) -> bool {
    ui.label(label).on_hover_text(tip);
    let mut changed = false;
    ui.horizontal(|ui| {
        for (k, axis) in ["x ", "y ", "z "].into_iter().enumerate() {
            let mut x = v[k];
            if ui.add(egui::DragValue::new(&mut x).speed(speed).prefix(axis).suffix(suffix).max_decimals(2)).on_hover_text(tip).changed() {
                *v = with_axis(*v, k, x);
                changed = true;
            }
        }
    });
    ui.end_row();
    changed
}

impl StudioApp {
    // ---------- units ----------

    /// `v` with every member of any group in it added: a group always comes as a whole.
    pub(super) fn with_groups(&self, mut v: Vec<usize>) -> Vec<usize> {
        let n = self.scene.objects.len();
        let ids: Vec<u32> = v.iter().filter(|&&i| i < n).map(|&i| self.scene.objects[i].assembly).filter(|a| *a != 0).collect();
        if ids.is_empty() {
            return v;
        }
        for (j, o) in self.scene.objects.iter().enumerate() {
            if o.assembly != 0 && ids.contains(&o.assembly) && !v.contains(&j) {
                v.push(j);
            }
        }
        v
    }

    /// The object and, when it is in a group, the rest of its group.
    pub(super) fn unit_of(&self, i: usize) -> Vec<usize> {
        self.with_groups(vec![i])
    }

    /// The selection split into the things that move as one: each group whole, and each
    /// ungrouped object on its own.
    pub(super) fn selected_units(&self) -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = Vec::new();
        for i in self.selected_all() {
            if out.iter().any(|u| u.contains(&i)) {
                continue;
            }
            out.push(self.unit_of(i));
        }
        out
    }

    /// The box around all of `members` (planes, lights and hidden objects have none).
    pub(super) fn units_box(world: &World, members: &[usize]) -> Option<Aabb> {
        members.iter().filter_map(|&i| world.prepared(i).and_then(|p| p.aabb)).reduce(union)
    }

    /// The selected units with their boxes (units without a box are left out).
    fn boxed_units(&self) -> Vec<(Vec<usize>, Aabb)> {
        let world = World::new(&self.scene);
        self.selected_units().into_iter().filter_map(|u| Self::units_box(&world, &u).map(|b| (u, b))).collect()
    }

    /// "\"Name\"" for one object, else "N objects".
    fn what(&self, members: &[usize]) -> String {
        if members.len() == 1 {
            format!("\"{}\"", self.scene.objects[members[0]].name)
        } else {
            format!("{} objects", members.len())
        }
    }

    // ---------- groups ----------

    /// Objects > Arrange > Group Objects (Ctrl+G): the selected objects act as one from now on.
    pub(super) fn group_objects(&mut self) {
        let members = self.selected_all();
        if members.len() < 2 {
            self.notify("Select at least two objects to group: click one, then Shift+click the others".into(), None);
            return;
        }
        // groups in the selection merge into the new one
        let id = self.scene.objects.iter().map(|o| o.assembly).max().unwrap_or(0) + 1;
        for &i in &members {
            self.scene.objects[i].assembly = id;
        }
        self.selection = members.clone();
        self.changed();
        self.notify(format!("Grouped {} objects: they now select, move, turn and size as one", members.len()), None);
    }

    /// Objects > Arrange > Ungroup Objects (Ctrl+Shift+G): the selected groups fall apart into their
    /// objects, which stay selected.
    pub(super) fn ungroup_objects(&mut self) {
        let members = self.selected_all();
        let grouped: Vec<usize> = members.iter().copied().filter(|&i| self.scene.objects[i].assembly != 0).collect();
        if grouped.is_empty() {
            self.notify("The selection has no groups to ungroup".into(), None);
            return;
        }
        for &i in &grouped {
            self.scene.objects[i].assembly = 0;
        }
        self.selection = members;
        self.changed();
        self.notify(format!("Ungrouped {} objects", grouped.len()), None);
    }

    /// Turn a whole group rigidly by `degrees` about the world's x, y or z axis through the
    /// middle of its box.
    pub(super) fn rotate_unit(&mut self, members: &[usize], axis: usize, degrees: f64) {
        let pivot = {
            let world = World::new(&self.scene);
            Self::units_box(&world, members).map(centre)
        };
        let pivot = pivot.unwrap_or_else(|| {
            let sum = members.iter().fold(Vec3::ZERO, |a, &i| a + self.scene.objects[i].transform.position);
            sum * (1.0 / members.len().max(1) as f64)
        });
        let a = degrees.to_radians();
        let turn = match axis {
            0 => Mat3::rot_x(a),
            1 => Mat3::rot_y(a),
            _ => Mat3::rot_z(a),
        };
        turn_members(&mut self.scene, members, turn, pivot);
    }

    /// Stretch or squash each selected thing by `f` along `axis` (0 x, 1 y, 2 z, 3 all): an
    /// ungrouped object along its own axis, a group along the world's, about its middle.
    pub(super) fn stretch_selected(&mut self, axis: usize, f: f64) {
        let fv = if axis < 3 { with_axis(Vec3::ONE, axis, f) } else { Vec3::splat(f) };
        for unit in self.selected_units() {
            if unit.len() == 1 {
                let s = &mut self.scene.objects[unit[0]].transform.scale;
                *s = s.mul_elem(fv);
            } else {
                let pivot = {
                    let world = World::new(&self.scene);
                    Self::units_box(&world, &unit).map(centre)
                };
                if let Some(p) = pivot {
                    scale_about(&mut self.scene, &unit, p, fv);
                }
            }
        }
    }

    /// The red handles on a group: grow it from how it was when the drag started.
    pub(super) fn scale_group_drag(&mut self, f: Vec3) {
        let start = self.group_drag.clone();
        for (i, t) in &start {
            if *i < self.scene.objects.len() {
                self.scene.objects[*i].transform = t.clone();
            }
        }
        let members: Vec<usize> = start.iter().map(|(i, _)| *i).filter(|i| *i < self.scene.objects.len()).collect();
        scale_about(&mut self.scene, &members, self.group_pivot, f);
    }

    // ---------- the menu ----------

    /// Wait for the click that picks what an alignment tool needs.
    fn start_pick(&mut self, p: Pick) {
        self.aiming_light = false;
        self.plop_armed = false;
        self.tools.picking = Some(p);
        self.notify(format!("{} (Esc cancels)", p.prompt()), None);
    }

    /// Objects > Arrange > Alignment.
    pub(super) fn alignment_menu(&mut self, ui: &mut egui::Ui) {
        let any = self.selected.is_some();
        let units = if any { self.selected_units().len() } else { 0 };
        let none_tip = "Select the object(s) first";
        let item = |ui: &mut egui::Ui, on: bool, label: &str, tip: &str, off_tip: &str| ui.add_enabled(on, egui::Button::new(label)).on_hover_text(tip).on_disabled_hover_text(off_tip).clicked();

        ui.label(RichText::new("Then click another object").small().color(TEXT_DIM));
        let picks: [(Pick, &str, &str); 6] = [
            (Pick::Position, "Match Position", "The selection moves so the centre of its bottom sits on the centre of the other object's bottom"),
            (Pick::Size, "Match Size...", "Choose its width, height and / or depth to match: the selection is resized to them, the other sides in proportion"),
            (Pick::Rotation, "Match Rotation", "Each selected object or group turns to face the way the other object does"),
            (Pick::All, "Match All", "Match the other object's rotation, size and position at once"),
            (Pick::OnTop, "Place On Top", "The selection stands on top of the other object, centred"),
            (Pick::Align, "Align To Object...", "Line up the sides or centres of each selected thing with the other object's (opens Align)"),
        ];
        for (p, label, tip) in picks {
            let on = any && !(p == Pick::Size && self.tools.match_size.is_some());
            if item(ui, on, label, tip, none_tip) {
                if p == Pick::Align {
                    self.tools.window = Some(Window::Align);
                }
                self.start_pick(p);
                ui.close();
            }
        }
        ui.separator();
        if item(ui, any, "Align...", "Line up sides or centres along x, y and z: with another object, or with the active object (the one with handles)", none_tip) {
            self.tools.window = Some(Window::Align);
            ui.close();
        }
        if item(ui, any, "Distribute...", "Spread three or more objects evenly along x, y or z", none_tip) {
            self.tools.window = Some(Window::Distribute);
            ui.close();
        }
        if units == 1 {
            ui.label(RichText::new(format!("(Distribute needs three or more; {units} selected)")).small().color(TEXT_DIM));
        }
        ui.separator();
        if item(ui, any, "Place On Surface", "Then click any surface: the selection stands on that spot", none_tip) {
            self.start_pick(Pick::Surface(false));
            ui.close();
        }
        if item(ui, any, "Place On Surface, Tilted", "Then click any surface: the selection stands on that spot, leaning with the slope", none_tip) {
            self.start_pick(Pick::Surface(true));
            ui.close();
        }
        ui.separator();
        ui.add_enabled_ui(any, |ui| {
            ui.menu_button("Snap To Grid", |ui| {
                ui.label(RichText::new("The centre of each bottom goes to the nearest grid point").small().color(TEXT_DIM));
                for step in [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0] {
                    if ui.radio(self.tools.grid == step, format!("Every {step} units")).clicked() {
                        self.tools.grid = step;
                        self.snap_to_grid(step);
                        ui.close();
                    }
                }
            });
        });
        if item(ui, any, "Snap Rotation To 15°", "Round each object's angles to the nearest 15°; a group turns to the nearest 15° about the vertical", none_tip) {
            self.snap_rotation(15.0);
            ui.close();
        }
        ui.separator();
        if item(ui, any, "Replicate...", "Make copies, each moved, turned and sized a step from the one before: rows, rings, spiral stairs", none_tip) {
            self.tools.window = Some(Window::Replicate);
            ui.close();
        }
        if item(ui, any, "Randomize...", "Nudge each selected thing by a random amount: place, turn and size", none_tip) {
            self.tools.window = Some(Window::Randomize);
            ui.close();
        }
        ui.add_enabled_ui(any, |ui| {
            ui.menu_button("Mirror", |ui| {
                ui.label(RichText::new("Flip the selection into its mirror image, in place").small().color(TEXT_DIM));
                for (k, label) in [(0usize, "Left To Right (x)"), (1, "Upside Down (y)"), (2, "Front To Back (z)")] {
                    if ui.button(label).clicked() {
                        self.mirror_selected(k);
                        ui.close();
                    }
                }
            });
        });
    }

    // ---------- picked ----------

    /// The click for an alignment tool landed on object `target`.
    pub(super) fn picked_target(&mut self, p: Pick, target: usize) {
        match p {
            Pick::Position => self.match_position_to(target),
            Pick::Size => self.begin_match_size(target),
            Pick::Rotation => self.match_rotation_to(target),
            Pick::All => self.match_all_to(target),
            Pick::OnTop => self.place_on_top_of(target),
            Pick::Align => self.align_to_object(target),
            Pick::Surface(_) => {}
        }
    }

    /// The selection and the target's box, or a message why not. `verb` says what is done.
    fn moving_and_target(&mut self, target: usize, verb: &str) -> Option<(Vec<usize>, Aabb, Aabb)> {
        let moving = self.selected_all();
        if moving.is_empty() {
            return None;
        }
        let name = self.scene.objects[target].name.clone();
        if moving.contains(&target) {
            self.notify(format!("\"{name}\" is one of the objects being {verb}: click a different object"), None);
            return None;
        }
        let (have, want) = {
            let world = World::new(&self.scene);
            (Self::units_box(&world, &moving), Self::units_box(&world, &self.unit_of(target)))
        };
        let Some(want) = want else {
            self.notify(format!("\"{name}\" has no size or place to match (an endless plane, a light or a hidden object)"), None);
            return None;
        };
        let Some(have) = have else {
            self.notify("The selection has no size or place to change (an endless plane, a light or a hidden object)".into(), None);
            return None;
        };
        Some((moving, have, want))
    }

    /// Move the selection so the centre of its bottom (the middle of the underside of its box,
    /// all of it together) sits on the centre of `target`'s bottom (its whole group's, when it
    /// is in one). Several selected objects move as one, keeping where they are to each other.
    pub(super) fn match_position_to(&mut self, target: usize) {
        let Some((moving, have, want)) = self.moving_and_target(target, "moved") else { return };
        shift_members(&mut self.scene, &moving, bottom_centre(want) - bottom_centre(have));
        self.changed();
        let msg = format!("Moved {} onto the bottom centre of \"{}\"", self.what(&moving), self.scene.objects[target].name);
        self.notify(msg, None);
    }

    /// Place the selection, as one, centred on top of `target`.
    fn place_on_top_of(&mut self, target: usize) {
        let Some((moving, have, want)) = self.moving_and_target(target, "moved") else { return };
        let top = v3((want.min.x + want.max.x) * 0.5, want.max.y, (want.min.z + want.max.z) * 0.5);
        shift_members(&mut self.scene, &moving, top - bottom_centre(have));
        self.changed();
        let msg = format!("Placed {} on top of \"{}\"", self.what(&moving), self.scene.objects[target].name);
        self.notify(msg, None);
    }

    /// Turn each selected unit to face the way `target` does. A group turns rigidly about its
    /// middle so that its first object ends up turned like the target.
    fn match_rotation_to(&mut self, target: usize) {
        if self.selected_all().contains(&target) {
            self.notify(format!("\"{}\" is one of the objects being turned: click a different object", self.scene.objects[target].name), None);
            return;
        }
        let want = Mat3::euler_deg(self.scene.objects[target].transform.rotation);
        let units = self.selected_units();
        for unit in &units {
            self.turn_unit_to(unit, want);
        }
        self.changed();
        let n: usize = units.iter().map(|u| u.len()).sum();
        let msg = format!("Turned {} like \"{}\"", if n == 1 { self.what(&units[0]) } else { format!("{n} objects") }, self.scene.objects[target].name);
        self.notify(msg, None);
    }

    /// Turn `unit` so its first object is turned by `want`; a group turns as one about its middle.
    fn turn_unit_to(&mut self, unit: &[usize], want: Mat3) {
        let have = Mat3::euler_deg(self.scene.objects[unit[0]].transform.rotation);
        let turn = want * have.transpose();
        let pivot = {
            let world = World::new(&self.scene);
            Self::units_box(&world, unit).map(centre).unwrap_or(self.scene.objects[unit[0]].transform.position)
        };
        turn_members(&mut self.scene, unit, turn, pivot);
    }

    /// Match `target`'s rotation, then its size (all three sides), then its position.
    fn match_all_to(&mut self, target: usize) {
        if self.moving_and_target(target, "matched").is_none() {
            return;
        }
        let want = Mat3::euler_deg(self.scene.objects[target].transform.rotation);
        for unit in self.selected_units() {
            self.turn_unit_to(&unit, want);
        }
        let moving = self.selected_all();
        let t = {
            let world = World::new(&self.scene);
            Self::units_box(&world, &self.unit_of(target))
        };
        if let Some(t) = t {
            self.fit_size(&moving, t, [true; 3]);
        }
        let have = {
            let world = World::new(&self.scene);
            Self::units_box(&world, &moving)
        };
        if let (Some(h), Some(t)) = (have, t) {
            shift_members(&mut self.scene, &moving, bottom_centre(t) - bottom_centre(h));
        }
        self.changed();
        let msg = format!("{} now matches \"{}\": rotation, size and position", self.what(&moving), self.scene.objects[target].name);
        self.notify(msg, None);
    }

    // ---------- Match Size ----------

    /// The target of Match Size is picked: check it, then open the window and show the result.
    pub(super) fn begin_match_size(&mut self, target: usize) {
        let Some((moving, ..)) = self.moving_and_target(target, "resized") else { return };
        let start = moving.iter().map(|&i| (i, self.scene.objects[i].transform.clone())).collect();
        self.tools.match_size = Some(MatchSize { target, start });
        self.apply_match_size();
    }

    /// Put the selection back as it was before Match Size.
    fn restore_match_size(&mut self) {
        if let Some(m) = &self.tools.match_size {
            for (i, t) in &m.start {
                if let Some(o) = self.scene.objects.get_mut(*i) {
                    o.transform = t.clone();
                }
            }
        }
    }

    /// Size `members` so their box matches `want` along the ticked sides; the unticked sides
    /// grow in proportion (by the average of the ticked growths). The middle of the bottom
    /// stays where it was.
    fn fit_size(&mut self, members: &[usize], want_box: Aabb, axes: [bool; 3]) {
        let b0 = {
            let world = World::new(&self.scene);
            Self::units_box(&world, members)
        };
        let Some(b0) = b0 else { return };
        let (have, want) = (b0.max - b0.min, want_box.max - want_box.min);
        // growth along each ticked side that can grow (a flat side can't be stretched)
        let usable = |k: usize| axes[k] && have[k] > 1e-9 && want[k] > 1e-9;
        let ticked: Vec<f64> = (0..3).filter(|&k| usable(k)).map(|k| want[k] / have[k]).collect();
        if ticked.is_empty() {
            return;
        }
        let g = (ticked.iter().map(|f| f.ln()).sum::<f64>() / ticked.len() as f64).exp();
        let goal = v3(
            if usable(0) { want.x } else { have.x * g },
            if usable(1) { want.y } else { have.y * g },
            if usable(2) { want.z } else { have.z * g },
        );
        let anchor = bottom_centre(b0);
        // turned objects' boxes don't grow exactly with them: a few passes close the gap
        for _ in 0..4 {
            let cur = {
                let world = World::new(&self.scene);
                Self::units_box(&world, members)
            };
            let Some(cur) = cur else { break };
            let size = cur.max - cur.min;
            let f = v3(
                if size.x > 1e-9 { goal.x / size.x } else { 1.0 },
                if size.y > 1e-9 { goal.y / size.y } else { 1.0 },
                if size.z > 1e-9 { goal.z / size.z } else { 1.0 },
            );
            if (f - Vec3::ONE).abs().max_comp() < 1e-6 {
                break;
            }
            let pivot = bottom_centre(cur);
            scale_about(&mut self.scene, members, pivot, f);
            // keep the bottom centre where it started
            shift_members(&mut self.scene, members, anchor - pivot);
        }
    }

    /// Redo the Match Size preview from how the selection was, with the ticked sides.
    fn apply_match_size(&mut self) {
        self.restore_match_size();
        let Some(m) = &self.tools.match_size else { return };
        let members: Vec<usize> = m.start.iter().map(|(i, _)| *i).collect();
        let target = self.unit_of(m.target);
        let t = {
            let world = World::new(&self.scene);
            Self::units_box(&world, &target)
        };
        if let Some(t) = t {
            self.fit_size(&members, t, self.tools.size_axes);
        }
        self.changed();
    }

    /// The Match Size window: which sides to match, with the result shown as you tick.
    fn match_size_window(&mut self, ctx: &egui::Context) {
        let n = self.scene.objects.len();
        let Some(m) = &self.tools.match_size else { return };
        if m.target >= n || m.start.iter().any(|(i, _)| *i >= n) {
            self.tools.match_size = None;
            return;
        }
        let target = m.target;
        let members: Vec<usize> = m.start.iter().map(|(i, _)| *i).collect();
        let what = self.what(&members);
        let (have, want) = {
            let world = World::new(&self.scene);
            (Self::units_box(&world, &members).map(|b| b.max - b.min), Self::units_box(&world, &self.unit_of(target)).map(|b| b.max - b.min))
        };
        let mut open = true;
        let (mut ok, mut cancel, mut retick) = (false, false, false);
        let mut axes = self.tools.size_axes;
        let target_name = self.scene.objects[target].name.clone();
        egui::Window::new("Match Size").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(format!("Resize {what} to match \"{target_name}\""));
            ui.add_space(4.0);
            egui::Grid::new("match_size_axes").num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                for (k, label) in [(0usize, "Width (x)"), (1, "Height (y)"), (2, "Depth (z)")] {
                    retick |= ui.checkbox(&mut axes[k], label).changed();
                    ui.label(have.map(|h| format!("{:.2}", h[k])).unwrap_or_default());
                    ui.label(RichText::new(want.map(|w| format!("target {:.2}", w[k])).unwrap_or_default()).color(TEXT_DIM));
                    ui.end_row();
                }
            });
            ui.label(RichText::new("Unticked sides follow in proportion. The bottom centre stays put.").small().color(TEXT_DIM));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(axes.iter().any(|a| *a), egui::Button::new("OK")).on_disabled_hover_text("Tick at least one side").clicked() {
                    ok = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        self.tools.size_axes = axes;
        if retick {
            self.apply_match_size();
        }
        if cancel || !open {
            self.restore_match_size();
            self.tools.match_size = None;
            self.changed();
        } else if ok {
            self.tools.match_size = None;
            self.notify(format!("Resized {what} to match \"{target_name}\""), None);
        }
    }

    // ---------- Align ----------

    /// Line each of `units` up with box `to`, per the Align settings.
    fn align_units(&mut self, units: Vec<(Vec<usize>, Aabb)>, to: Aabb) -> usize {
        let modes = self.tools.align;
        let at = |b: Aabb, k: usize, m: u8| match m {
            1 => b.min[k],
            2 => (b.min[k] + b.max[k]) * 0.5,
            _ => b.max[k],
        };
        let mut n = 0;
        for (unit, b) in units {
            let mut d = Vec3::ZERO;
            for k in 0..3 {
                if modes[k] != 0 {
                    d = with_axis(d, k, at(to, k, modes[k]) - at(b, k, modes[k]));
                }
            }
            shift_members(&mut self.scene, &unit, d);
            n += unit.len();
        }
        n
    }

    /// Align each selected thing with `target` (its whole group, when it is in one).
    fn align_to_object(&mut self, target: usize) {
        let Some((..)) = self.moving_and_target(target, "aligned") else { return };
        if self.tools.align.iter().all(|m| *m == 0) {
            self.notify("Choose at least one side to line up in the Align window".into(), None);
            return;
        }
        let to = {
            let world = World::new(&self.scene);
            Self::units_box(&world, &self.unit_of(target))
        };
        let Some(to) = to else { return };
        let units = self.boxed_units();
        let n = self.align_units(units, to);
        self.changed();
        let msg = format!("Aligned {n} object{} with \"{}\"", if n == 1 { "" } else { "s" }, self.scene.objects[target].name);
        self.notify(msg, None);
    }

    /// Align the other selected things with the active one (the one with handles).
    fn align_to_active(&mut self) {
        let Some(active) = self.selected else { return };
        let own = self.unit_of(active);
        let units: Vec<_> = self.boxed_units().into_iter().filter(|(u, _)| !u.contains(&active)).collect();
        let to = {
            let world = World::new(&self.scene);
            Self::units_box(&world, &own)
        };
        let Some(to) = to else {
            self.notify("The active object has no size or place to line up with".into(), None);
            return;
        };
        if units.is_empty() {
            self.notify("Select more objects to line up with the active one (Shift+click adds)".into(), None);
            return;
        }
        let n = self.align_units(units, to);
        self.changed();
        let msg = format!("Aligned {n} object{} with \"{}\"", if n == 1 { "" } else { "s" }, self.scene.objects[active].name);
        self.notify(msg, None);
    }

    fn align_window(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Which sides or centres line up").small().color(TEXT_DIM));
        egui::Grid::new("align_modes").num_columns(5).spacing([8.0, 4.0]).show(ui, |ui| {
            let rows: [(&str, [&str; 3]); 3] = [("x", ["Left", "Centre", "Right"]), ("y", ["Bottom", "Centre", "Top"]), ("z", ["Front", "Centre", "Back"])];
            for (k, (axis, names)) in rows.into_iter().enumerate() {
                ui.label(RichText::new(axis).strong());
                ui.radio_value(&mut self.tools.align[k], 0, "Leave");
                for (m, name) in names.into_iter().enumerate() {
                    ui.radio_value(&mut self.tools.align[k], m as u8 + 1, name);
                }
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        let any = self.selected.is_some();
        ui.horizontal(|ui| {
            if ui.add_enabled(any, egui::Button::new("To an object...")).on_hover_text("Then click the object to line up with").clicked() {
                self.start_pick(Pick::Align);
            }
            let many = self.selected_units().len() >= 2;
            if ui
                .add_enabled(many, egui::Button::new("To the active object"))
                .on_hover_text("Line the other selected objects up with the one that has the handles")
                .on_disabled_hover_text("Select two or more objects (Shift+click adds)")
                .clicked()
            {
                self.align_to_active();
            }
        });
    }

    // ---------- Distribute ----------

    /// Spread the selected things evenly along an axis, the first and last staying put.
    fn distribute(&mut self) {
        let k = self.tools.distribute_axis;
        let mut units = self.boxed_units();
        if units.len() < 3 {
            self.notify("Select three or more objects to distribute (Shift+click adds)".into(), None);
            return;
        }
        units.sort_by(|a, b| (a.1.min[k] + a.1.max[k]).total_cmp(&(b.1.min[k] + b.1.max[k])));
        let n = units.len();
        let moves: Vec<f64> = if self.tools.distribute_gaps {
            let span = units[n - 1].1.max[k] - units[0].1.min[k];
            let total: f64 = units.iter().map(|(_, b)| b.max[k] - b.min[k]).sum();
            let gap = (span - total) / (n - 1) as f64;
            let mut at = units[0].1.min[k];
            units
                .iter()
                .map(|(_, b)| {
                    let d = at - b.min[k];
                    at += b.max[k] - b.min[k] + gap;
                    d
                })
                .collect()
        } else {
            let c = |b: &Aabb| (b.min[k] + b.max[k]) * 0.5;
            let (first, last) = (c(&units[0].1), c(&units[n - 1].1));
            units.iter().enumerate().map(|(i, (_, b))| first + (last - first) * i as f64 / (n - 1) as f64 - c(b)).collect()
        };
        for ((unit, _), d) in units.iter().zip(moves) {
            shift_members(&mut self.scene, unit, on_axis(k, d));
        }
        self.changed();
        self.notify(format!("Spread {n} objects evenly along {}", ["x", "y", "z"][k]), None);
    }

    fn distribute_window(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Along");
            for (k, axis) in ["x", "y", "z"].into_iter().enumerate() {
                ui.radio_value(&mut self.tools.distribute_axis, k, axis);
            }
        });
        ui.radio_value(&mut self.tools.distribute_gaps, false, "Equal steps between centres");
        ui.radio_value(&mut self.tools.distribute_gaps, true, "Equal gaps between objects");
        ui.label(RichText::new("The first and last stay where they are.").small().color(TEXT_DIM));
        let n = self.selected_units().len();
        if ui.add_enabled(n >= 3, egui::Button::new("Distribute")).on_disabled_hover_text("Select three or more objects (Shift+click adds)").clicked() {
            self.distribute();
        }
    }

    // ---------- surfaces and snapping ----------

    /// The selection, as one, stands on `point`; with `tilt`, leaning to the surface `normal`.
    pub(super) fn place_on_surface(&mut self, point: Vec3, normal: Vec3, tilt: bool) {
        let moving = self.selected_all();
        let have = {
            let world = World::new(&self.scene);
            Self::units_box(&world, &moving)
        };
        let Some(have) = have else {
            self.notify("The selection has no bottom to stand on anything (an endless plane, a light or a hidden object)".into(), None);
            return;
        };
        let foot = bottom_centre(have);
        if tilt && normal.length() > 1e-9 {
            turn_members(&mut self.scene, &moving, turn_between(Vec3::Y, normal.normalized()), foot);
        }
        shift_members(&mut self.scene, &moving, point - foot);
        self.changed();
        let msg = format!("Placed {} on the surface{}", self.what(&moving), if tilt { ", leaning with the slope" } else { "" });
        self.notify(msg, None);
    }

    /// Move each selected thing so the centre of its bottom sits on the nearest grid point.
    fn snap_to_grid(&mut self, step: f64) {
        let units = self.boxed_units();
        let snap = |x: f64| (x / step).round() * step;
        for (unit, b) in &units {
            let c = bottom_centre(*b);
            shift_members(&mut self.scene, unit, v3(snap(c.x), snap(c.y), snap(c.z)) - c);
        }
        self.changed();
        let n: usize = units.iter().map(|(u, _)| u.len()).sum();
        self.notify(format!("Snapped {n} object{} to a {step}-unit grid", if n == 1 { "" } else { "s" }), None);
    }

    /// Round each ungrouped object's angles to `step` degrees; turn each group about the
    /// vertical so its first object's heading is a multiple of `step`.
    fn snap_rotation(&mut self, step: f64) {
        let snap = |a: f64| {
            let r = (a / step).round() * step;
            (r + 180.0).rem_euclid(360.0) - 180.0
        };
        for unit in self.selected_units() {
            if unit.len() == 1 {
                let r = &mut self.scene.objects[unit[0]].transform.rotation;
                *r = v3(snap(r.x), snap(r.y), snap(r.z));
            } else {
                let y = self.scene.objects[unit[0]].transform.rotation.y;
                self.rotate_unit(&unit, 1, snap(y) - y);
            }
        }
        self.changed();
        self.notify(format!("Snapped the rotation to {step}° steps"), None);
    }

    // ---------- Replicate ----------

    /// Make copies of the selection, each one moved, turned and sized a step from the one
    /// before. Groups and boolean groups are copied as such, apart from the originals.
    fn replicate(&mut self) {
        let r = self.tools.replicate.clone();
        let units = self.selected_units();
        if units.is_empty() || r.count == 0 {
            return;
        }
        let centres: Vec<Vec3> = {
            let world = World::new(&self.scene);
            units.iter().map(|u| Self::units_box(&world, u).map(centre).unwrap_or(self.scene.objects[u[0]].transform.position)).collect()
        };
        let turn = Mat3::euler_deg(r.turn);
        let s = (r.size_pct / 100.0).max(0.01);
        let gmax = self.scene.objects.iter().map(|o| o.group).max().unwrap_or(0);
        let amax = self.scene.objects.iter().map(|o| o.assembly).max().unwrap_or(0);
        let mut new_sel = Vec::new();
        for (unit, c0) in units.iter().zip(centres) {
            let mut prev: Vec<crate::engine::scene::Object> = unit.iter().map(|&i| self.scene.objects[i].clone()).collect();
            let mut c = c0;
            for k in 1..=r.count {
                let pivot = if r.around_original { c0 } else { c };
                let mut next = Vec::new();
                for o in &prev {
                    let mut o = o.clone();
                    let t = &mut o.transform;
                    t.position = pivot + turn.mul_vec((t.position - pivot) * s) + r.offset;
                    t.rotation = (turn * Mat3::euler_deg(t.rotation)).to_euler_deg();
                    t.scale = t.scale * s;
                    next.push(o);
                }
                c = pivot + turn.mul_vec((c - pivot) * s) + r.offset;
                for (j, o) in next.iter().enumerate() {
                    let mut o = o.clone();
                    o.name = format!("{} {}", self.scene.objects[unit[j]].name, k + 1);
                    // each copy's groups are its own
                    if o.group != 0 {
                        o.group += gmax * k;
                    }
                    if o.assembly != 0 {
                        o.assembly += amax * k;
                    }
                    o.keys.clear();
                    o.tracks.clear();
                    o.follow = None;
                    self.scene.objects.push(o);
                    new_sel.push(self.scene.objects.len() - 1);
                }
                prev = next;
            }
        }
        let n = new_sel.len();
        self.selected = new_sel.last().copied();
        self.selection = new_sel;
        self.changed();
        self.notify(format!("Made {n} cop{}", if n == 1 { "y" } else { "ies" }), None);
    }

    fn replicate_window(&mut self, ui: &mut egui::Ui) {
        let r = &mut self.tools.replicate;
        egui::Grid::new("replicate").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label("Copies");
            ui.add(egui::DragValue::new(&mut r.count).range(1..=200));
            ui.end_row();
            vec_row(ui, "Move each by", &mut r.offset, 0.1, "", "How far each copy moves from the one before, in world units");
            vec_row(ui, "Turn each by", &mut r.turn, 1.0, "°", "How far each copy turns from the one before, in degrees");
            ui.label("Size each");
            ui.add(egui::DragValue::new(&mut r.size_pct).range(1.0..=1000.0).suffix(" %").speed(0.5)).on_hover_text("Each copy's size as a share of the one before: 100 % keeps it");
            ui.end_row();
        });
        ui.checkbox(&mut r.around_original, "Turn around the original's centre")
            .on_hover_text("Ticked: copies circle the original (rings; with an upward move, spiral stairs). Unticked: each copy turns in place");
        ui.label(RichText::new("Animation keys and motion paths are not copied.").small().color(TEXT_DIM));
        if ui.add_enabled(self.selected.is_some(), egui::Button::new("Replicate")).clicked() {
            self.replicate();
        }
    }

    // ---------- Randomize ----------

    /// Nudge each selected thing by a random amount, within the Randomize settings.
    fn randomize(&mut self) {
        let r = self.tools.randomize.clone();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        let mut rng = Rng::new(seed);
        let units = self.boxed_units();
        for (unit, b) in &units {
            let c = centre(*b);
            let turn = Mat3::euler_deg(v3(r.turn.x * spread(&mut rng), r.turn.y * spread(&mut rng), r.turn.z * spread(&mut rng)));
            turn_members(&mut self.scene, unit, turn, c);
            let f = (1.0 + r.size_pct / 100.0 * spread(&mut rng)).max(0.01);
            scale_about(&mut self.scene, unit, c, Vec3::splat(f));
            let d = v3(r.shift.x * spread(&mut rng), r.shift.y * spread(&mut rng), r.shift.z * spread(&mut rng));
            shift_members(&mut self.scene, unit, d);
        }
        self.changed();
        let n: usize = units.iter().map(|(u, _)| u.len()).sum();
        self.notify(format!("Randomized {n} object{} (Ctrl+Z undoes)", if n == 1 { "" } else { "s" }), None);
    }

    fn randomize_window(&mut self, ui: &mut egui::Ui) {
        let r = &mut self.tools.randomize;
        egui::Grid::new("randomize").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            vec_row(ui, "Move up to ±", &mut r.shift, 0.1, "", "The most each thing may move either way, in world units");
            vec_row(ui, "Turn up to ±", &mut r.turn, 1.0, "°", "The most each thing may turn either way, in degrees");
            ui.label("Size up to ±");
            ui.add(egui::DragValue::new(&mut r.size_pct).range(0.0..=95.0).suffix(" %").speed(0.5)).on_hover_text("The most each thing may grow or shrink, keeping its proportions");
            ui.end_row();
        });
        ui.label(RichText::new("Each click rolls again from where things are now.").small().color(TEXT_DIM));
        if ui.add_enabled(self.selected.is_some(), egui::Button::new("Randomize")).clicked() {
            self.randomize();
        }
    }

    // ---------- Mirror ----------

    /// Flip the selection, as one, into its mirror image across its middle, square to axis `k`.
    fn mirror_selected(&mut self, k: usize) {
        let moving = self.selected_all();
        if moving.is_empty() {
            return;
        }
        let pivot = {
            let world = World::new(&self.scene);
            Self::units_box(&world, &moving).map(centre)
        }
        .unwrap_or(self.scene.objects[moving[0]].transform.position);
        mirror_members(&mut self.scene, &moving, k, pivot);
        self.changed();
        let msg = format!("Mirrored {} {}", self.what(&moving), ["left to right", "upside down", "front to back"][k]);
        self.notify(msg, None);
    }

    // ---------- landing ----------

    /// Drop each selected object, or whole group, straight down onto the first thing below it
    /// (ground, terrain, water or another object), or lift it out of what it sinks into. Lowest
    /// first, so selected things stacked above each other land on one another. With nothing
    /// below, the bottom goes to height 0.
    pub(super) fn land_selected(&mut self) {
        let mut order: Vec<(Vec<usize>, f64)> = self.boxed_units().into_iter().map(|(u, b)| (u, b.min.y)).collect();
        if order.is_empty() {
            return;
        }
        order.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut nothing_below = Vec::new();
        for k in 0..order.len() {
            let unit = order[k].0.clone();
            // the selected things still waiting to drop are not landed on, nor the unit itself
            let mut ignore: Vec<usize> = order[k + 1..].iter().flat_map(|o| o.0.iter().copied()).collect();
            ignore.extend(unit.iter().copied());
            let dy = {
                let world = World::new(&self.scene);
                let offsets: Vec<f64> = unit.iter().filter_map(|&i| crate::engine::geometry::landing_offset(&world, i, &ignore)).collect();
                match offsets.into_iter().reduce(f64::max) {
                    Some(dy) => Some(dy),
                    None => {
                        nothing_below.push(if unit.len() == 1 { self.scene.objects[unit[0]].name.clone() } else { format!("a group of {}", unit.len()) });
                        Self::units_box(&world, &unit).map(|b| -b.min.y)
                    }
                }
            };
            if let Some(dy) = dy {
                shift_members(&mut self.scene, &unit, v3(0.0, dy, 0.0));
            }
        }
        self.changed();
        let n = order.len();
        let msg = match nothing_below.as_slice() {
            [] => format!("Landed {n} object{}", if n == 1 { "" } else { "s" }),
            [one] => format!("Nothing below \"{one}\": put its bottom at height 0"),
            many => format!("Nothing below {} objects: put their bottoms at height 0", many.len()),
        };
        self.notify(msg, None);
    }

    // ---------- windows ----------

    /// The alignment tool windows, each frame.
    pub(super) fn alignment_windows(&mut self, ctx: &egui::Context) {
        if self.tools.match_size.is_some() {
            self.match_size_window(ctx);
        }
        let Some(w) = self.tools.window else { return };
        let title = match w {
            Window::Align => "Align",
            Window::Distribute => "Distribute",
            Window::Replicate => "Replicate",
            Window::Randomize => "Randomize",
        };
        let mut open = true;
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| match w {
            Window::Align => self.align_window(ui),
            Window::Distribute => self.distribute_window(ui),
            Window::Replicate => self.replicate_window(ui),
            Window::Randomize => self.randomize_window(ui),
        });
        if !open {
            self.tools.window = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::scene::{Object, Shape};

    fn scene() -> Scene {
        Scene { camera: Default::default(), sky: Default::default(), objects: Vec::new(), max_depth: 2, animation: Default::default() }
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    #[test]
    fn turn_between_takes_one_direction_onto_another() {
        for (a, b) in [(Vec3::Y, v3(1.0, 1.0, 0.0).normalized()), (Vec3::Y, -Vec3::Y), (Vec3::Y, Vec3::Y), (Vec3::X, v3(0.3, -0.2, 0.9).normalized())] {
            let m = turn_between(a, b);
            assert!(close(m.mul_vec(a), b), "{a:?} -> {b:?}");
            assert!((m.determinant() - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn mirroring_reflects_the_whole_matrix() {
        let mut s = scene();
        s.objects.push(Object::new("box", Shape::Cube).at(v3(2.0, 1.0, 3.0)).rotated(v3(10.0, 35.0, -20.0)).scaled(v3(1.0, 2.0, 3.0)));
        let before = s.objects[0].transform.matrix();
        mirror_members(&mut s, &[0], 0, v3(0.5, 0.0, 0.0));
        let t = &s.objects[0].transform;
        assert!(close(t.position, v3(-1.0, 1.0, 3.0)));
        let want = Mat3::scale(v3(-1.0, 1.0, 1.0)) * before;
        let got = t.matrix();
        for r in 0..3 {
            for c in 0..3 {
                assert!((got.m[r][c] - want.m[r][c]).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn turning_members_keeps_them_rigid() {
        let mut s = scene();
        s.objects.push(Object::new("a", Shape::Cube).at(v3(1.0, 0.0, 0.0)));
        s.objects.push(Object::new("b", Shape::Cube).at(v3(3.0, 0.0, 0.0)));
        turn_members(&mut s, &[0, 1], Mat3::rot_y(std::f64::consts::FRAC_PI_2), v3(2.0, 0.0, 0.0));
        let (a, b) = (s.objects[0].transform.position, s.objects[1].transform.position);
        assert!(((a - b).length() - 2.0).abs() < 1e-9);
        assert!(close((a + b) * 0.5, v3(2.0, 0.0, 0.0)));
        assert!((s.objects[0].transform.rotation.y.abs() - 90.0).abs() < 1e-6);
    }

    /// A mirrored object (negative size) is still hit on its outside, with outward normals.
    #[test]
    fn mirrored_objects_render_right_side_out() {
        use crate::engine::math::Ray;
        let mut s = scene();
        s.objects.push(Object::new("box", Shape::Cube).at(v3(0.0, 0.0, 0.0)).rotated(v3(0.0, 30.0, 0.0)).scaled(v3(2.0, 2.0, 2.0)));
        s.objects.push(Object::new("cone", Shape::Cone).at(v3(10.0, 0.0, 0.0)).rotated(v3(20.0, 0.0, 10.0)));
        mirror_members(&mut s, &[0], 0, Vec3::ZERO);
        mirror_members(&mut s, &[1], 2, v3(10.0, 0.0, 0.0));
        assert!(s.objects[0].transform.scale.x < 0.0);
        let world = World::new(&s);
        for (target, from) in [(v3(0.0, 0.0, 0.0), v3(-9.0, 0.3, 0.2)), (v3(0.0, 0.0, 0.0), v3(0.2, 9.0, -0.1)), (v3(10.0, 0.0, 0.0), v3(10.2, 0.1, -9.0))] {
            let ray = Ray::new(from, (target - from).normalized());
            let h = world.nearest(&ray, 0.0, f64::INFINITY).expect("hits the mirrored object");
            assert!(h.normal.dot(ray.dir) < 0.0, "normal faces the ray at {from:?}");
            assert!(h.t > 0.0 && h.t < (target - from).length(), "hit before the middle");
        }
    }
}
