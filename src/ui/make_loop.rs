//! Animation > Make Loop: keys that bob, sway, drift, pulse, spin or scroll the selected
//! objects (or any of their animated values) and come back exactly where they started, so the
//! animation repeats without a seam. See engine/loops.rs for how the keys are made.

use super::widgets::TEXT_DIM;
use super::StudioApp;
use crate::engine::loops::{staggered, Loop, Motion};
use crate::engine::track::{self, Prop};
use eframe::egui::{self, RichText};

/// What a loop moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Place,
    Turn,
    Size,
    Value(Prop),
}

impl Target {
    fn label(self) -> String {
        match self {
            Target::Place => "Place (move)".into(),
            Target::Turn => "Turn".into(),
            Target::Size => "Size".into(),
            Target::Value(p) => p.label().into(),
        }
    }

    /// The motions that make sense for it.
    fn motions(self) -> Vec<Motion> {
        match self {
            Target::Place => vec![Motion::Drift, Motion::Sway],
            Target::Turn => vec![Motion::Sway, Motion::Steady],
            Target::Size => vec![Motion::Pulse],
            Target::Value(p) => match p {
                Prop::MapOffset => vec![Motion::Steady, Motion::Sway],
                Prop::MapRotation => vec![Motion::Steady, Motion::Sway],
                Prop::MapTile => vec![Motion::Pulse],
                p if is_colour(p) => vec![Motion::Blend, Motion::Pulse],
                _ => vec![Motion::Pulse, Motion::Sway],
            },
        }
    }

    /// Whether the loop goes along one chosen axis (x, y, z; or across / up for pictures).
    fn axes(self, motion: Motion) -> &'static [&'static str] {
        match (self, motion) {
            (Target::Place, Motion::Drift) => &["across x", "across z"],
            (Target::Place, _) | (Target::Turn, _) => &["x", "y", "z"],
            (Target::Value(Prop::MapOffset), _) => &["across", "up"],
            _ => &[],
        }
    }
}

fn is_colour(p: Prop) -> bool {
    matches!(p, Prop::DiffuseColor | Prop::AmbientColor | Prop::SpecularColor | Prop::TransparentColor | Prop::GlowColor | Prop::LightColor | Prop::VolumeColor)
}

fn motion_label(m: Motion) -> &'static str {
    match m {
        Motion::Sway => "Sway: back and forth",
        Motion::Pulse => "Pulse: bigger and smaller",
        Motion::Drift => "Drift: a figure of eight",
        Motion::Steady => "On and on: whole steps each cycle",
        Motion::Blend => "Blend: to another colour and back",
    }
}

/// The Make Loop window and its settings (kept between uses).
pub struct LoopTool {
    pub open: bool,
    target: Target,
    motion: Motion,
    axis: usize,
    amount: f64,
    other: [f32; 3],
    cycles: u32,
    /// Degrees.
    phase: f64,
    stagger: bool,
}

impl Default for LoopTool {
    fn default() -> Self {
        LoopTool { open: false, target: Target::Place, motion: Motion::Drift, axis: 0, amount: 0.5, other: [1.0, 0.3, 0.85], cycles: 1, phase: 0.0, stagger: true }
    }
}

impl LoopTool {
    /// The amount's unit, and how a typed amount becomes the loop's.
    fn unit(&self) -> (&'static str, f64) {
        match (self.target, self.motion) {
            (_, Motion::Pulse) => (" %", 0.01),
            (Target::Turn, Motion::Steady) | (Target::Value(Prop::MapRotation), Motion::Steady) => (" turns", 360.0),
            (Target::Value(Prop::MapOffset), Motion::Steady) => (" repeats", 1.0),
            (Target::Turn, _) | (Target::Value(Prop::MapRotation), _) => ("°", 1.0),
            (Target::Place, _) => (" units", 1.0),
            _ => ("", 1.0),
        }
    }

    /// A sensible amount when the target or motion changes.
    fn default_amount(&self) -> f64 {
        match (self.target, self.motion) {
            (_, Motion::Pulse) => 20.0,
            (_, Motion::Steady) => 1.0,
            (Target::Turn, _) => 8.0,
            (Target::Place, _) => 0.5,
            (Target::Value(Prop::MapRotation), _) => 15.0,
            _ => 0.3,
        }
    }

    /// The loop for the `k`th of `n` objects.
    fn make(&self, k: usize, n: usize) -> Loop {
        let (_, scale) = self.unit();
        let phase = self.phase / 360.0;
        let phase = if self.stagger { staggered(phase, k, n) } else { phase };
        let a = self.axis;
        let channels = match self.target {
            Target::Place if self.motion == Motion::Drift => vec![if a == 1 { 2 } else { 0 }, 1],
            Target::Place => vec![a.min(2)],
            Target::Turn => vec![3 + a.min(2)],
            Target::Size => vec![6, 7, 8],
            Target::Value(Prop::MapOffset) if self.motion != Motion::Pulse => vec![a.min(1)],
            Target::Value(Prop::MapOffset) | Target::Value(Prop::MapTile) => vec![0, 1],
            Target::Value(p) if is_colour(p) => vec![0, 1, 2],
            Target::Value(_) => vec![0],
        };
        let other = self.other.iter().map(|c| *c as f64).collect();
        Loop { motion: self.motion, channels, amount: self.amount * scale, other, cycles: self.cycles, phase }
    }
}

impl StudioApp {
    pub(super) fn open_make_loop(&mut self) {
        self.anim.loops.open = true;
        self.anim.shown = true;
    }

    /// Lay the loop onto every selected object that has the target.
    fn make_loop(&mut self) {
        let sel = self.selected_all();
        let tool = &self.anim.loops;
        let length = self.scene.animation.length.max(1e-3);
        let target = tool.target;
        let fitting: Vec<usize> = sel
            .into_iter()
            .filter(|&i| {
                let o = &self.scene.objects[i];
                match target {
                    // riders' keys hold their offset from the path: leave their place alone
                    Target::Place => o.follow.is_none(),
                    Target::Value(p) => p.read(o).is_some(),
                    _ => true,
                }
            })
            .collect();
        if fitting.is_empty() {
            self.notify("None of the selected objects can take that loop (riders on a path keep their place)".into(), None);
            return;
        }
        let n = fitting.len();
        let loops: Vec<Loop> = (0..n).map(|k| self.anim.loops.make(k, n)).collect();
        for (&i, l) in fitting.iter().zip(&loops) {
            let o = &mut self.scene.objects[i];
            match target {
                Target::Value(p) => {
                    let Some(now) = p.read(o) else { continue };
                    let existing = track::keys_of(o, p).cloned().unwrap_or_default();
                    *track::keys_mut(o, p) = l.keys(length, &existing, &now);
                }
                _ => {
                    let now = o.transform.clone();
                    o.keys = l.keys(length, &o.keys, &now);
                }
            }
        }
        self.anim.looping = true;
        let t = self.anim.time;
        self.set_time(t);
        self.changed();
        let what = target.label();
        self.notify(format!("Made a {}-cycle loop of {} on {n} object{}", self.anim.loops.cycles, what.to_lowercase(), if n == 1 { "" } else { "s" }), None);
    }

    /// Take the target's keys off the selected objects.
    fn remove_loop(&mut self) {
        let target = self.anim.loops.target;
        for i in self.selected_all() {
            let o = &mut self.scene.objects[i];
            match target {
                Target::Value(p) => {
                    o.tracks.retain(|t| t.prop != p);
                }
                _ => o.keys.clear(),
            }
        }
        let t = self.anim.time;
        self.set_time(t);
        self.changed();
    }

    pub(super) fn make_loop_window(&mut self, ctx: &egui::Context) {
        if !self.anim.loops.open {
            return;
        }
        let sel = self.selected_all();
        let first = sel.first().copied();
        // the targets the selection offers: place, turn, size and every value it has
        let mut targets = vec![Target::Place, Target::Turn, Target::Size];
        if let Some(i) = first {
            targets.extend(Prop::ALL.iter().filter(|p| p.read(&self.scene.objects[i]).is_some()).map(|&p| Target::Value(p)));
        }
        let (length, fps) = (self.scene.animation.length, self.scene.animation.fps);
        let mut open = true;
        let (mut make, mut remove) = (false, false);
        let tool = &mut self.anim.loops;
        egui::Window::new("Make Loop").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(RichText::new(format!("Keys that move and come back exactly where they started, over the whole {length:.1} s: the animation repeats without a seam.")).small().color(TEXT_DIM));
            ui.add_space(4.0);
            let before = (tool.target, tool.motion);
            egui::Grid::new("make-loop").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("Loop");
                egui::ComboBox::from_id_salt("loop-target").selected_text(tool.target.label()).height(400.0).show_ui(ui, |ui| {
                    for t in &targets {
                        ui.selectable_value(&mut tool.target, *t, t.label());
                    }
                });
                ui.end_row();
                let motions = tool.target.motions();
                if !motions.contains(&tool.motion) {
                    tool.motion = motions[0];
                }
                ui.label("Motion");
                ui.vertical(|ui| {
                    for m in motions {
                        ui.radio_value(&mut tool.motion, m, motion_label(m));
                    }
                });
                ui.end_row();
                let axes = tool.target.axes(tool.motion);
                if !axes.is_empty() {
                    ui.label("Along");
                    ui.horizontal(|ui| {
                        for (k, a) in axes.iter().enumerate() {
                            ui.radio_value(&mut tool.axis, k, *a);
                        }
                    });
                    ui.end_row();
                }
                if tool.motion == Motion::Blend {
                    ui.label("Other colour");
                    ui.color_edit_button_rgb(&mut tool.other);
                } else {
                    let (unit, _) = tool.unit();
                    ui.label(if tool.motion == Motion::Steady { "Each cycle" } else { "How far" });
                    ui.add(egui::DragValue::new(&mut tool.amount).speed(0.05).suffix(unit));
                }
                ui.end_row();
                ui.label("Cycles");
                ui.add(egui::DragValue::new(&mut tool.cycles).range(1..=50)).on_hover_text("How many times it goes round in the whole animation (whole numbers, so it always ends where it began)");
                ui.end_row();
                ui.label("Start at");
                ui.add(egui::Slider::new(&mut tool.phase, 0.0..=360.0).suffix("°")).on_hover_text("Where in its cycle the loop begins");
                ui.end_row();
            });
            if (tool.target, tool.motion) != before {
                tool.amount = tool.default_amount();
            }
            ui.add_enabled(sel.len() > 1, egui::Checkbox::new(&mut tool.stagger, "Stagger: each object starts at a different point of the cycle"))
                .on_disabled_hover_text("For several selected objects");
            ui.label(RichText::new(format!("{} selected · {} frames at {fps} fps. Laid onto keys already there.", sel.len(), (length * fps).round())).small().color(TEXT_DIM));
            ui.horizontal(|ui| {
                if ui.add_enabled(!sel.is_empty(), egui::Button::new("Make Loop")).on_disabled_hover_text("Select objects first").clicked() {
                    make = true;
                }
                if ui.add_enabled(!sel.is_empty(), egui::Button::new("Remove its keys")).on_hover_text("Take this target's keys off the selected objects").clicked() {
                    remove = true;
                }
            });
        });
        if !open {
            self.anim.loops.open = false;
        }
        if make {
            self.make_loop();
        }
        if remove {
            self.remove_loop();
        }
    }
}
