//! Animation in the studio: the timeline strip under the document (hidden until asked for, or
//! until a scene has keys), auto-keying, motion paths in the wireframe and the Render
//! Animation window.
//!
//! The scene always holds the moment the timeline shows: moving the time sets every keyed
//! object, the camera and the sun to their values then. With auto-key on, a finished change
//! (an object moved, the camera turned, the sun set) becomes a key at the current time.

use super::labs::lab_frame;
use super::widgets::*;
use super::{size_label, Job, StudioApp, ViewKind};
use crate::engine::animation::{self as anim, CameraPose, Channels, Key, SunPose};
use crate::engine::track::{self, Prop, SkyProp, Values};
use crate::engine::scene::Transform;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The pose of everything keyable when the timeline last set it or a change was recorded:
/// what auto-key compares against.
pub struct Snapshot {
    objects: Vec<Transform>,
    /// Every property of every object, in `Prop::ALL` order (None where it has none).
    looks: Vec<Vec<Option<Values>>>,
    camera: CameraPose,
    sun: SunPose,
    /// Every sky value, in `SkyProp::ALL` order.
    sky: Vec<Values>,
}

/// The rows of keys on the timeline.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lane {
    /// Every key of the selected objects.
    Objects,
    /// Their place, turn and size keys (shown when Selected is opened).
    Place,
    /// One property's keys (shown when Selected is opened).
    Prop(Prop),
    Camera,
    /// Every key of the sky: the sun's place and the animated sky values.
    Sun,
    /// The sun's place (shown when opened).
    SunPlace,
    /// One sky value's keys (shown when opened).
    Sky(SkyProp),
}

impl Lane {
    fn colour(self) -> Color32 {
        match self {
            Lane::Objects => SELECT_RED,
            Lane::Place => Color32::from_rgb(200, 80, 70),
            Lane::Prop(_) => Color32::from_rgb(170, 60, 200),
            Lane::Camera => Color32::from_rgb(50, 90, 220),
            Lane::Sun => Color32::from_rgb(235, 170, 30),
            Lane::SunPlace => Color32::from_rgb(220, 140, 40),
            Lane::Sky(_) => Color32::from_rgb(40, 150, 170),
        }
    }
    fn name(self) -> String {
        match self {
            Lane::Objects => "Selected".into(),
            Lane::Place => "Place".into(),
            Lane::Prop(p) => p.label().into(),
            Lane::Camera => "Camera".into(),
            Lane::Sun => "Sky".into(),
            Lane::SunPlace => "Sun position".into(),
            Lane::Sky(p) => p.label().into(),
        }
    }
}

/// Height of one row of keys on the timeline.
pub(super) const LANE_H: f32 = 11.0;

pub struct RenderJob {
    progress: Arc<Mutex<anim::Progress>>,
    cancel: Arc<AtomicBool>,
    preview: Option<Job>,
    started: std::time::Instant,
    folder: std::path::PathBuf,
}

pub struct AnimState {
    /// The timeline strip is on screen.
    pub shown: bool,
    /// The moment shown, in seconds.
    pub time: f64,
    /// Playing since (instant, time then).
    pub(super) playing: Option<(std::time::Instant, f64)>,
    pub(super) looping: bool,
    /// Changes become keys at the current time.
    pub(super) auto_key: bool,
    snap: Option<Snapshot>,
    /// A key being dragged along the timeline: its lane, its time and where it is now.
    drag: Option<(Lane, f64, f64)>,
    /// The Render Animation window and its settings.
    pub window: bool,
    pub(super) folder: Option<std::path::PathBuf>,
    name: String,
    pub(super) first: u32,
    pub(super) last: Option<u32>,
    gif: bool,
    gif_width: u32,
    mp4: bool,
    skip_existing: bool,
    ffmpeg: Option<bool>,
    job: Option<RenderJob>,
    /// The Path Lab.
    pub lab: super::path_lab::PathLab,
    /// The Selected row is opened into a row per animated property.
    pub expanded: bool,
    /// How wide the strip's controls after the ruler were, last time it was drawn.
    pub(super) strip_tail: f32,
    /// The work range: playback runs and loops between these times. Set in the timeline
    /// window.
    pub(super) range: Option<(f64, f64)>,
    /// The timeline is in its own window (when shown), not under the document.
    pub detached: bool,
    /// That window's state.
    pub(super) win: super::timeline_window::WindowState,
    /// The Make Loop window and its settings.
    pub loops: super::make_loop::LoopTool,
}

impl Default for AnimState {
    fn default() -> Self {
        AnimState {
            shown: false,
            time: 0.0,
            playing: None,
            looping: true,
            auto_key: true,
            snap: None,
            drag: None,
            window: false,
            folder: None,
            name: String::new(),
            first: 0,
            last: None,
            gif: true,
            gif_width: 480,
            mp4: true,
            skip_existing: true,
            ffmpeg: None,
            job: None,
            lab: Default::default(),
            expanded: false,
            loops: Default::default(),
            detached: false,
            range: None,
            strip_tail: 620.0,
            win: Default::default(),
        }
    }
}

fn differs<T: Channels>(a: &T, b: &T) -> bool {
    a.read().iter().zip(b.read()).any(|(x, y)| (x - y).abs() > 1e-9)
}

/// Whether a scene has any keys (then it opens with the timeline showing).
pub fn has_keys(s: &crate::engine::scene::Scene) -> bool {
    let a = &s.animation;
    !a.camera.is_empty() || !a.sun.is_empty() || !a.sky.is_empty() || a.wind != 0.0 || !a.paths.is_empty() || a.camera_follow.is_some() || s.objects.iter().any(|o| !o.keys.is_empty() || !o.tracks.is_empty() || o.follow.is_some())
}

/// A transport button with a painted glyph: 0 start, 1 frame back, 2 play, 3 pause,
/// 4 frame on, 5 end.
pub(super) fn transport(ui: &mut egui::Ui, glyph: u8, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(26.0, 22.0), Sense::click());
    let vis = ui.style().interact(&resp);
    ui.painter().rect(r, 3.0, vis.weak_bg_fill, vis.bg_stroke, StrokeKind::Inside);
    let p = ui.painter();
    let c = r.center();
    let col = TEXT;
    let tri = |at: Pos2, right: bool, s: f32| {
        let d = if right { 1.0 } else { -1.0 };
        p.add(egui::Shape::convex_polygon(vec![at + Vec2::new(-0.8 * s * d, -s), at + Vec2::new(0.8 * s * d, 0.0), at + Vec2::new(-0.8 * s * d, s)], col, Stroke::NONE));
    };
    let bar = |x: f32, h: f32| {
        p.rect_filled(Rect::from_center_size(Pos2::new(x, c.y), Vec2::new(2.0, h * 2.0)), 0.0, col);
    };
    match glyph {
        0 => {
            bar(c.x - 5.0, 5.0);
            tri(c + Vec2::new(1.5, 0.0), false, 5.0);
        }
        1 => {
            tri(c + Vec2::new(-1.0, 0.0), false, 4.0);
            bar(c.x + 4.0, 4.0);
        }
        2 => tri(c + Vec2::new(1.0, 0.0), true, 6.0),
        3 => {
            bar(c.x - 3.0, 5.5);
            bar(c.x + 3.0, 5.5);
        }
        4 => {
            bar(c.x - 4.0, 4.0);
            tri(c + Vec2::new(1.0, 0.0), true, 4.0);
        }
        _ => {
            tri(c + Vec2::new(-1.5, 0.0), true, 5.0);
            bar(c.x + 5.0, 5.0);
        }
    }
    resp.on_hover_text(tip)
}

/// A key's mark: a diamond for a smooth key, a square for a linear one.
pub(super) fn key_mark(p: &egui::Painter, c: Pos2, col: Color32, linear: bool, hot: bool) {
    let s = if hot { 6.0 } else { 4.5 };
    let outline = Stroke::new(1.0, Color32::from_gray(20));
    if linear {
        let r = Rect::from_center_size(c, Vec2::splat(s * 1.6));
        p.rect_filled(r, 0.0, col);
        p.rect_stroke(r, 0.0, outline, StrokeKind::Outside);
    } else {
        let pts = vec![c + Vec2::new(0.0, -s), c + Vec2::new(s, 0.0), c + Vec2::new(0.0, s), c + Vec2::new(-s, 0.0)];
        p.add(egui::Shape::convex_polygon(pts, col, outline));
    }
}

impl StudioApp {
    pub(super) fn fps(&self) -> f64 {
        self.scene.animation.fps.max(1.0)
    }

    pub(super) fn snap_time(&self, t: f64) -> f64 {
        let f = self.fps();
        ((t * f).round() / f).clamp(0.0, self.scene.animation.length.max(0.0))
    }

    /// Remember the pose auto-key compares against.
    pub(super) fn anim_snapshot(&mut self) {
        self.anim.snap = Some(Snapshot {
            objects: self.scene.objects.iter().map(|o| o.transform.clone()).collect(),
            looks: self.scene.objects.iter().map(|o| Prop::ALL.iter().map(|p| p.read(o)).collect()).collect(),
            camera: CameraPose::of(&self.scene.camera),
            sun: SunPose::of(&self.scene.sky),
            sky: SkyProp::ALL.iter().map(|p| p.read(&self.scene.sky)).collect(),
        });
    }

    /// Show the scene at time `t`.
    pub(super) fn set_time(&mut self, t: f64) {
        self.anim.time = t.clamp(0.0, self.scene.animation.length.max(0.0));
        anim::apply_keys(&mut self.scene, self.anim.time);
        self.anim_snapshot();
        self.wire_visible = true;
        if self.anim.playing.is_none() {
            self.after_time_change();
        }
    }

    /// Refresh the previews after the time moved (not while playing: they would never finish).
    fn after_time_change(&mut self) {
        self.nano_dirty = true;
        if self.render.is_some() {
            self.render_stale = true;
            self.live_dirty = true;
        }
        if !self.scene.animation.sun.is_empty() {
            self.thumbs_dirty = true;
        }
    }

    /// A new scene is in place: back to the start, timeline showing if it has keys.
    pub(super) fn anim_reset(&mut self) {
        self.anim.playing = None;
        self.anim.drag = None;
        self.anim.last = None;
        self.anim.first = 0;
        self.anim.shown = has_keys(&self.scene);
        self.anim.time = 0.0;
        anim::apply_keys(&mut self.scene, 0.0);
        self.anim_snapshot();
    }

    /// Before a finished change is recorded for undo: with the timeline open and auto-key on,
    /// what changed becomes a key at the current time. Something that had no keys and changes
    /// later than the start also gets a key at the start with how it was, so it moves from
    /// there to here.
    pub(super) fn auto_key(&mut self) {
        let Some(snap) = self.anim.snap.take() else {
            self.anim_snapshot();
            return;
        };
        let t = self.anim.time;
        let later = t > 0.5 / self.fps();
        if self.anim.shown && self.anim.auto_key && snap.objects.len() == self.scene.objects.len() {
            let paths = &self.scene.animation;
            for (o, before) in self.scene.objects.iter_mut().zip(&snap.objects) {
                if differs(&o.transform, before) && (later || !o.keys.is_empty()) {
                    if o.keys.is_empty() {
                        anim::set_key(&mut o.keys, 0.0, before.clone());
                    }
                    // a rider's key holds its offset from the path and its own turn
                    let v = anim::object_key_value(paths, o, t, &o.transform);
                    anim::set_key(&mut o.keys, t, v);
                }
            }
            // each changed property of a look or a light becomes a key of its own track
            for (o, before) in self.scene.objects.iter_mut().zip(&snap.looks) {
                for (p, was) in Prop::ALL.iter().zip(before) {
                    let (Some(now), Some(was)) = (p.read(o), was) else { continue };
                    let tracked = track::keys_of(o, *p).is_some_and(|k| !k.is_empty());
                    if differs(&now, was) && (later || tracked) {
                        let keys = track::keys_mut(o, *p);
                        if keys.is_empty() {
                            anim::set_key(keys, 0.0, was.clone());
                        }
                        anim::set_key(keys, t, now);
                    }
                }
            }
            let cam = CameraPose::of(&self.scene.camera);
            let moved = differs(&cam, &snap.camera);
            let cam = anim::camera_key_value(&self.scene, t, cam);
            let a = &mut self.scene.animation;
            if moved && (later || !a.camera.is_empty()) {
                if a.camera.is_empty() {
                    anim::set_key(&mut a.camera, 0.0, snap.camera.clone());
                }
                anim::set_key(&mut a.camera, t, cam);
            }
            let sun = SunPose::of(&self.scene.sky);
            if differs(&sun, &snap.sun) && (later || !a.sun.is_empty()) {
                if a.sun.is_empty() {
                    anim::set_key(&mut a.sun, 0.0, snap.sun.clone());
                }
                anim::set_key(&mut a.sun, t, sun);
            }
            // each changed sky value becomes a key of its own track
            for (p, was) in SkyProp::ALL.iter().zip(&snap.sky) {
                let now = p.read(&self.scene.sky);
                let a = &mut self.scene.animation;
                let tracked = track::sky_keys_of(&a.sky, *p).is_some_and(|k| !k.is_empty());
                if differs(&now, was) && (later || tracked) {
                    let keys = track::sky_keys_mut(&mut a.sky, *p);
                    if keys.is_empty() {
                        anim::set_key(keys, 0.0, was.clone());
                    }
                    anim::set_key(keys, t, now);
                }
            }
        }
        self.anim_snapshot();
    }

    /// Key what a lane holds at the current time, as it is now.
    fn key_lane(&mut self, lane: Lane) {
        let t = self.anim.time;
        match lane {
            Lane::Objects => {
                let sel = self.selected_all();
                if sel.is_empty() {
                    self.notify("Select the objects to key first.".into(), None);
                    return;
                }
                for i in sel {
                    let v = anim::object_key_value(&self.scene.animation, &self.scene.objects[i], t, &self.scene.objects[i].transform);
                    anim::set_key(&mut self.scene.objects[i].keys, t, v);
                    // what already changes over time is keyed too
                    let o = &mut self.scene.objects[i];
                    for k in 0..o.tracks.len() {
                        if let Some(now) = o.tracks[k].prop.read(o) {
                            anim::set_key(&mut o.tracks[k].keys, t, now);
                        }
                    }
                }
            }
            Lane::Place => {
                for i in self.selected_all() {
                    let v = anim::object_key_value(&self.scene.animation, &self.scene.objects[i], t, &self.scene.objects[i].transform);
                    anim::set_key(&mut self.scene.objects[i].keys, t, v);
                }
            }
            Lane::Prop(p) => {
                for i in self.selected_all() {
                    let o = &mut self.scene.objects[i];
                    if let Some(now) = p.read(o) {
                        anim::set_key(track::keys_mut(o, p), t, now);
                    }
                }
            }
            Lane::Camera => {
                let v = anim::camera_key_value(&self.scene, t, CameraPose::of(&self.scene.camera));
                anim::set_key(&mut self.scene.animation.camera, t, v);
            }
            Lane::Sun | Lane::SunPlace => {
                anim::set_key(&mut self.scene.animation.sun, t, SunPose::of(&self.scene.sky));
                // the whole sky: what already changes over time is keyed too
                if lane == Lane::Sun {
                    let (a, sky) = (&mut self.scene.animation, &self.scene.sky);
                    for tr in &mut a.sky {
                        anim::set_key(&mut tr.keys, t, tr.prop.read(sky));
                    }
                }
            }
            Lane::Sky(p) => {
                let now = p.read(&self.scene.sky);
                anim::set_key(track::sky_keys_mut(&mut self.scene.animation.sky, p), t, now);
            }
        }
        self.anim_snapshot();
        self.changed();
    }

    /// The times of a lane's keys, and whether each is linear.
    fn lane_keys(&self, lane: Lane) -> Vec<(f64, bool)> {
        fn of<T>(k: &[Key<T>]) -> Vec<(f64, bool)> {
            k.iter().map(|k| (k.time, k.linear)).collect()
        }
        match lane {
            Lane::Objects | Lane::Place | Lane::Prop(_) => {
                let mut v: Vec<(f64, bool)> = Vec::new();
                for i in self.selected_all() {
                    let o = &self.scene.objects[i];
                    if matches!(lane, Lane::Objects | Lane::Place) {
                        v.extend(of(&o.keys));
                    }
                    for tr in &o.tracks {
                        if lane == Lane::Objects || lane == Lane::Prop(tr.prop) {
                            v.extend(of(&tr.keys));
                        }
                    }
                }
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                v.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);
                v
            }
            Lane::Camera => of(&self.scene.animation.camera),
            Lane::SunPlace => of(&self.scene.animation.sun),
            Lane::Sun | Lane::Sky(_) => {
                let a = &self.scene.animation;
                let mut v = if lane == Lane::Sun { of(&a.sun) } else { Vec::new() };
                for tr in &a.sky {
                    if lane == Lane::Sun || lane == Lane::Sky(tr.prop) {
                        v.extend(of(&tr.keys));
                    }
                }
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                v.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);
                v
            }
        }
    }

    /// The rows the timeline shows: Selected (opened into Place and a row per animated
    /// property of the selection, when asked), the camera and the sun.
    fn lanes(&self) -> Vec<Lane> {
        let mut v = vec![Lane::Objects];
        if self.anim.expanded {
            let sel = self.selected_all();
            if sel.iter().any(|&i| !self.scene.objects[i].keys.is_empty()) {
                v.push(Lane::Place);
            }
            for p in Prop::ALL {
                if sel.iter().any(|&i| track::keys_of(&self.scene.objects[i], p).is_some_and(|k| !k.is_empty())) {
                    v.push(Lane::Prop(p));
                }
            }
        }
        v.push(Lane::Camera);
        v.push(Lane::Sun);
        if self.anim.expanded {
            let a = &self.scene.animation;
            if !a.sun.is_empty() {
                v.push(Lane::SunPlace);
            }
            for p in SkyProp::ALL {
                if track::sky_keys_of(&a.sky, p).is_some_and(|k| !k.is_empty()) {
                    v.push(Lane::Sky(p));
                }
            }
        }
        v
    }

    /// How tall the timeline strip is for the rows it shows.
    pub(super) fn timeline_height(&self) -> f32 {
        (self.lanes().len() as f32 * LANE_H + 27.0).max(60.0)
    }

    /// Do something to the keys of a lane (for Selected: every selected object's keys).
    fn edit_lane(&mut self, lane: Lane, mut f: impl FnMut(&mut dyn KeyTrack)) {
        match lane {
            Lane::Objects | Lane::Place | Lane::Prop(_) => {
                for i in self.selected_all() {
                    let o = &mut self.scene.objects[i];
                    if matches!(lane, Lane::Objects | Lane::Place) {
                        f(&mut o.keys);
                    }
                    for tr in &mut o.tracks {
                        if lane == Lane::Objects || lane == Lane::Prop(tr.prop) {
                            f(&mut tr.keys);
                        }
                    }
                    track::tidy(o);
                }
            }
            Lane::Camera => f(&mut self.scene.animation.camera),
            Lane::SunPlace => f(&mut self.scene.animation.sun),
            Lane::Sun | Lane::Sky(_) => {
                let a = &mut self.scene.animation;
                if lane == Lane::Sun {
                    f(&mut a.sun);
                }
                for tr in &mut a.sky {
                    if lane == Lane::Sun || lane == Lane::Sky(tr.prop) {
                        f(&mut tr.keys);
                    }
                }
                a.sky.retain(|t| !t.keys.is_empty());
            }
        }
        let t = self.anim.time;
        self.set_time(t);
        self.changed();
    }

    /// Stop playing (a render is starting).
    pub(super) fn anim_stop_playing(&mut self) {
        self.stop();
    }

    /// Stop playing, leaving the scene at the moment reached.
    pub(super) fn stop(&mut self) {
        if self.anim.playing.take().is_some() {
            let t = self.snap_time(self.anim.time);
            self.set_time(t);
        }
    }

    /// The span playback runs over: the work range when one is set, else the whole animation.
    pub(super) fn play_range(&self) -> (f64, f64) {
        range_within(self.scene.animation.length, self.anim.range)
    }

    pub(super) fn toggle_play(&mut self) {
        if self.anim.playing.is_some() {
            self.stop();
        } else {
            let (lo, hi) = self.play_range();
            let from = if self.anim.time >= hi - 1e-6 || self.anim.time < lo - 1e-6 { lo } else { self.anim.time };
            self.anim.playing = Some((std::time::Instant::now(), from));
            if let Some(j) = &self.render {
                if !j.done {
                    self.cancel_render();
                }
            }
        }
    }

    /// The playback keys (Space, K, arrows, Home, End) of the window `ctx` belongs to.
    pub(super) fn anim_keys(&mut self, ctx: &egui::Context) {
        if self.anim.shown && !ctx.egui_wants_keyboard_input() {
            use egui::Key as K;
            let (space, key, left, right, home, end) = ctx.input(|i| {
                let plain = !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt;
                (
                    plain && i.key_pressed(K::Space),
                    plain && i.key_pressed(K::K),
                    plain && i.key_pressed(K::ArrowLeft),
                    plain && i.key_pressed(K::ArrowRight),
                    i.key_pressed(K::Home),
                    i.key_pressed(K::End),
                )
            });
            if space {
                self.toggle_play();
            }
            if key {
                self.key_lane(if self.selected.is_some() { Lane::Objects } else { Lane::Camera });
            }
            let step = 1.0 / self.fps();
            if left || right || home || end {
                self.stop();
                // the start and end of the work range, when there is one
                let (lo, hi) = self.play_range();
                let t = if home {
                    lo
                } else if end {
                    hi
                } else {
                    self.snap_time(self.anim.time + if right { step } else { -step })
                };
                self.set_time(t);
            }
        }
    }

    /// Once per frame: playback, keyboard and the animation render.
    pub(super) fn anim_tick(&mut self, ctx: &egui::Context) {
        if let Some((since, from)) = self.anim.playing {
            let (lo, hi) = self.play_range();
            let mut t = from + since.elapsed().as_secs_f64();
            if t > hi {
                if self.anim.looping {
                    t = lo + (t - lo).rem_euclid((hi - lo).max(1e-3));
                    self.anim.playing = Some((std::time::Instant::now(), t));
                } else {
                    t = hi;
                    self.anim.playing = None;
                }
            }
            self.set_time(t);
            if self.anim.playing.is_none() {
                self.after_time_change();
            }
        }
        self.anim_keys(ctx);
        if self.anim.shown && self.anim.detached {
            self.timeline_window(ctx);
        }
        if self.anim.window {
            self.animation_window(ctx);
        }
        if self.anim.lab.open {
            self.path_lab(ctx);
        }
        if let Some(job) = &mut self.anim.job {
            let current = job.progress.lock().unwrap().current.clone();
            match (current, &job.preview) {
                (Some(fb), Some(p)) if Arc::ptr_eq(&fb, &p.fb) => {}
                (Some(fb), _) => {
                    let mut j = Job::new(fb);
                    if let Some(old) = job.preview.take() {
                        j.tex = old.tex;
                    }
                    job.preview = Some(j);
                }
                _ => {}
            }
            if let Some(p) = &mut job.preview {
                p.poll(ctx, "anim-frame");
            }
        }
    }

    // ---------- the timeline strip ----------

    pub(super) fn timeline(&mut self, ui: &mut egui::Ui) {
        let len = self.scene.animation.length.max(1e-3);
        let fps = self.fps();
        let frames = self.scene.animation.frames();
        let frame = self.scene.animation.frame_at(self.anim.time + 1e-9);
        ui.horizontal_centered(|ui| {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.x = 3.0;
            if transport(ui, 0, "Go to the start (Home)").clicked() {
                self.stop();
                self.set_time(0.0);
            }
            if transport(ui, 1, "One frame back (Left arrow)").clicked() {
                self.stop();
                let t = self.snap_time(self.anim.time - 1.0 / fps);
                self.set_time(t);
            }
            let playing = self.anim.playing.is_some();
            if transport(ui, if playing { 3 } else { 2 }, "Play / pause in the wireframe (Space)").clicked() {
                self.toggle_play();
            }
            if transport(ui, 4, "One frame on (Right arrow)").clicked() {
                self.stop();
                let t = self.snap_time(self.anim.time + 1.0 / fps);
                self.set_time(t);
            }
            if transport(ui, 5, "Go to the end (End)").clicked() {
                self.stop();
                self.set_time(len);
            }
            ui.add_space(4.0);
            // lane names, then the ruler
            // room for what follows the ruler: as wide as it was last time (so it always fits,
            // whatever the font size or the buttons shown)
            let right_side = self.anim.strip_tail.max(200.0) + 6.0;
            // opened rows carry longer names
            let names_w = if self.anim.expanded { 104.0 } else { 58.0 };
            let ruler_h = self.lanes().len() as f32 * LANE_H + 17.0;
            let ruler_w = (ui.available_width() - right_side - names_w - 4.0).max(120.0);
            let (names, names_resp) = ui.allocate_exact_size(Vec2::new(names_w, ruler_h), Sense::click());
            let (ruler, bg) = ui.allocate_exact_size(Vec2::new(ruler_w, ruler_h), Sense::click_and_drag());
            // a click on the Selected row's name opens it into a row per animated property
            if let Some(pos) = names_resp.interact_pointer_pos().filter(|_| names_resp.clicked()) {
                let top = ruler.top() + 15.0;
                if pos.y >= top && pos.y < top + LANE_H {
                    self.anim.expanded = !self.anim.expanded;
                }
            }
            self.ruler(ui, names, ruler, &bg, len, fps);
            let tail_from = ui.cursor().left();
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(format!("Frame {frame} of {}", frames.saturating_sub(1))).strong().color(TEXT));
                ui.label(RichText::new(format!("{:.2} s of {:.1} s", self.anim.time, len)).small().color(TEXT_DIM));
            });
            ui.add_space(4.0);
            self.anim_tools(ui);
            let detached = self.anim.detached;
            let r = if detached {
                ui.small_button("Reattach").on_hover_text("Put the timeline back under the document")
            } else {
                ui.small_button((icon(ui, Icon::Detach), "Detach")).on_hover_text("Open the timeline in a window of its own, to put on another monitor")
            };
            if r.clicked() {
                self.set_timeline_detached(!detached);
            }
            if ui.small_button(icon(ui, Icon::Close)).on_hover_text("Hide the timeline (the keys stay; View it again from the Animation menu)").clicked() {
                self.stop();
                self.anim.shown = false;
            }
            self.anim.strip_tail = ui.min_rect().right() - tail_from;
        });
    }

    /// The timeline tools: the Key menu, Auto-key, Settings, Paths, Loop and Render Animation.
    pub(super) fn anim_tools(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(("Key", icon(ui, Icon::Caret)), |ui| {
            let sel = self.selected.is_some();
            if ui.add_enabled(sel, egui::Button::new("Key selected objects  (K)")).on_disabled_hover_text("Select objects first").clicked() {
                self.key_lane(Lane::Objects);
                ui.close();
            }
            if ui.button(if sel { "Key camera" } else { "Key camera  (K)" }).clicked() {
                self.key_lane(Lane::Camera);
                ui.close();
            }
            if ui.button("Key sky (sun and animated sky values)").clicked() {
                self.key_lane(Lane::Sun);
                ui.close();
            }
            ui.separator();
            let t = self.anim.time;
            for lane in self.lanes() {
                let here = self.lane_keys(lane).iter().any(|k| (k.0 - t).abs() < 1e-4);
                if ui.add_enabled(here, egui::Button::new(format!("Delete {} key here", lane.name().to_lowercase()))).clicked() {
                    self.edit_lane(lane, |k| k.remove(t));
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("Record where things are at this moment");
        ui.checkbox(&mut self.anim.auto_key, "Auto-key")
            .on_hover_text("Moving, turning or sizing an object, moving the camera or the sun records a key at the current time");
        ui.menu_button("Settings", |ui| self.anim_settings(ui));
        if ui.selectable_label(self.anim.lab.open, "Paths...").on_hover_text("Path Lab: draw paths in 3D for objects and the camera to follow").clicked() {
            self.anim.lab.open = !self.anim.lab.open;
        }
        if ui.selectable_label(self.anim.loops.open, "Loop...").on_hover_text("Make Loop: keys that move and come back exactly where they started").clicked() {
            self.anim.loops.open = !self.anim.loops.open;
        }
        let rendering = self.anim.job.as_ref().is_some_and(|j| !j.progress.lock().unwrap().finished);
        let label = if rendering {
            let g = self.anim.job.as_ref().unwrap().progress.lock().unwrap();
            format!("Rendering {}/{}", g.done, g.total)
        } else {
            "Render Animation...".to_string()
        };
        if ui.button(label).on_hover_text("Render the frames to pictures, a GIF and a video").clicked() {
            // a work range set in the timeline window is the frames offered
            if let Some((a, b)) = self.anim.range {
                let fps = self.fps();
                self.anim.first = (a * fps).round().max(0.0) as u32;
                self.anim.last = Some((b * fps).round().max(0.0) as u32);
            }
            self.anim.window = true;
        }
    }

    pub(super) fn anim_settings(&mut self, ui: &mut egui::Ui) {
        let a = &mut self.scene.animation;
        let mut c = false;
        ui.label(RichText::new("Animation").strong());
        egui::Grid::new("anim-settings").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
            ui.label("Length");
            c |= ui.add(egui::DragValue::new(&mut a.length).range(0.1..=3600.0).speed(0.1).suffix(" s")).changed();
            ui.end_row();
            ui.label("Frames per second");
            ui.horizontal(|ui| {
                for f in [12.0, 24.0, 25.0, 30.0, 60.0] {
                    if ui.selectable_label(a.fps == f, format!("{f}")).clicked() {
                        a.fps = f;
                        c = true;
                    }
                }
            });
            ui.end_row();
            ui.label("Wind");
            c |= ui.add(egui::Slider::new(&mut a.wind, 0.0..=60.0).suffix(" units/s")).on_hover_text("The clouds drift with the wind, and grass scattered with Sway bends in it; 0 = still").changed();
            ui.end_row();
            ui.label("Wind toward");
            c |= ui.add(egui::Slider::new(&mut a.wind_direction, 0.0..=360.0).suffix("°")).changed();
            ui.end_row();
            ui.label("Water");
            c |= ui.checkbox(&mut a.waves_move, "Waves roll on").on_hover_text("Waves on water planes travel, each at the speed real sea waves of its length do").changed();
            ui.end_row();
        });
        ui.checkbox(&mut self.anim.looping, "Loop playback");
        ui.separator();
        ui.label(RichText::new(format!("{} frames", self.scene.animation.frames())).color(TEXT_DIM));
        if ui.button("Delete all keys").on_hover_text("Every object's, the camera's and the sun's keys").clicked() {
            for o in &mut self.scene.objects {
                o.keys.clear();
                o.tracks.clear();
            }
            self.scene.animation.camera.clear();
            self.scene.animation.sun.clear();
            self.scene.animation.sky.clear();
            self.anim_snapshot();
            c = true;
            ui.close();
        }
        if c {
            let t = self.anim.time;
            self.set_time(t);
            self.changed();
        }
    }

    fn ruler(&mut self, ui: &mut egui::Ui, names: Rect, r: Rect, bg: &egui::Response, len: f64, fps: f64) {
        let p = ui.painter();
        let x_of = |t: f64| r.left() + 6.0 + ((t / len) as f32).clamp(0.0, 1.0) * (r.width() - 12.0);
        let t_of = |x: f32| (((x - r.left() - 6.0) / (r.width() - 12.0)) as f64 * len).clamp(0.0, len);
        well(p, r);
        p.rect_filled(r.shrink(1.0), 2.0, Color32::from_rgb(236, 236, 240));
        let top = r.top() + 15.0;
        let lanes = self.lanes();
        let lane_h = LANE_H;
        let lane_y = |k: usize| top + lane_h * (k as f32 + 0.5);
        // lane stripes and names; Selected has an arrow that opens it into a row per property
        for (k, lane) in lanes.iter().enumerate() {
            let band = Rect::from_min_max(Pos2::new(r.left() + 1.0, top + lane_h * k as f32), Pos2::new(r.right() - 1.0, top + lane_h * (k + 1) as f32));
            if k % 2 == 0 {
                p.rect_filled(band, 0.0, Color32::from_rgb(226, 226, 232));
            }
            let name = match lane {
                Lane::Objects => "Selected".to_string(),
                other => other.name(),
            };
            let small = matches!(lane, Lane::Place | Lane::Prop(_) | Lane::SunPlace | Lane::Sky(_));
            let tr = p.text(Pos2::new(names.right() - 4.0, lane_y(k)), Align2::RIGHT_CENTER, name, FontId::proportional(if small { 9.5 } else { 10.5 }), if small { lane.colour() } else { TEXT_DIM });
            // Selected opens into a row per property: an arrow before it says so
            if *lane == Lane::Objects {
                paint_icon(p, if self.anim.expanded { Icon::Caret } else { Icon::CaretRight }, Rect::from_center_size(Pos2::new(tr.left() - 5.0, lane_y(k)), Vec2::splat(9.0)), TEXT_DIM);
            }
        }
        // ticks: every frame when there is room, labels on whole seconds
        let px_per_s = (r.width() - 12.0) as f64 / len;
        let label_every = [1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 300.0].into_iter().find(|s| s * px_per_s >= 44.0).unwrap_or(600.0);
        if px_per_s / fps >= 4.0 {
            let n = (len * fps).round() as i64;
            for f in 0..=n {
                let x = x_of(f as f64 / fps);
                p.line_segment([Pos2::new(x, r.top() + 11.0), Pos2::new(x, r.top() + 14.0)], Stroke::new(1.0, Color32::from_gray(150)));
            }
        }
        let mut s = 0.0;
        while s <= len + 1e-9 {
            let x = x_of(s);
            p.line_segment([Pos2::new(x, r.top() + 8.0), Pos2::new(x, r.top() + 14.0)], Stroke::new(1.0, Color32::from_gray(80)));
            // the last label sits inside the ruler's end
            let (at, align) = if x > r.right() - 22.0 { (Pos2::new(x - 2.0, r.top() + 1.0), Align2::RIGHT_TOP) } else { (Pos2::new(x + 2.0, r.top() + 1.0), Align2::LEFT_TOP) };
            p.text(at, align, format!("{s}s"), FontId::proportional(9.5), TEXT_DIM);
            s += label_every;
        }
        // scrub on the ruler's background
        if let Some(pos) = bg.interact_pointer_pos() {
            if bg.dragged() || bg.clicked() {
                self.stop();
                let t = self.snap_time(t_of(pos.x));
                if (t - self.anim.time).abs() > 1e-9 {
                    self.set_time(t);
                }
            }
        }
        // rides on motion paths: a green bar from the start to the end of the ride
        let rides: Vec<(usize, f64, f64, Color32)> = self
            .selected_all()
            .iter()
            .filter_map(|&i| self.scene.objects[i].follow.as_ref())
            .map(|f| (0, f))
            .chain(self.scene.animation.camera_follow.as_ref().map(|f| (lanes.iter().position(|l| *l == Lane::Camera).unwrap_or(1), f)))
            .map(|(k, f)| {
                let col = self.scene.animation.paths.iter().find(|p| p.id == f.path).map_or(Color32::from_rgb(40, 160, 70), super::path_lab::path_color);
                (k, f.start, anim::ride_end(&self.scene.animation, f), col)
            })
            .collect();
        for (k, a, b, col) in rides {
            let bar = Rect::from_min_max(Pos2::new(x_of(a.min(b)), lane_y(k) - 3.0), Pos2::new(x_of(a.max(b)).max(x_of(a.min(b)) + 2.0), lane_y(k) + 3.0));
            ui.painter().rect_filled(bar, 3.0, col.gamma_multiply(0.6));
        }
        // keys
        let mut action: Option<(Lane, f64, &'static str)> = None;
        for (k, lane) in lanes.iter().enumerate() {
            for (t, linear) in self.lane_keys(*lane) {
                let dragging = self.anim.drag.filter(|d| d.0 == *lane && (d.1 - t).abs() < 1e-4);
                let shown_t = dragging.map_or(t, |d| d.2);
                let c = Pos2::new(x_of(shown_t), lane_y(k));
                let id = egui::Id::NULL.with(("timeline-key", k, (t * 1e4).round() as i64));
                let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(12.0)), id, Sense::click_and_drag());
                key_mark(ui.painter(), c, lane.colour(), linear, resp.hovered() || dragging.is_some());
                if resp.drag_started() {
                    self.anim.drag = Some((*lane, t, t));
                }
                if resp.dragged() {
                    if let (Some(d), Some(pos)) = (self.anim.drag.as_mut(), resp.interact_pointer_pos()) {
                        let f = fps;
                        d.2 = ((t_of(pos.x) * f).round() / f).clamp(0.0, len);
                    }
                }
                if resp.drag_stopped() {
                    if let Some((l, from, to)) = self.anim.drag.take() {
                        if (from - to).abs() > 1e-9 {
                            action = Some((l, from, "move"));
                            self.anim.drag = Some((l, from, to));
                        }
                    }
                }
                if resp.clicked() {
                    action = Some((*lane, t, "go"));
                }
                let resp = resp.on_hover_text(format!("{} key at {:.2} s (frame {}). Drag to move it; right-click for more", lane.name(), t, (t * fps).round()));
                resp.context_menu(|ui| {
                    if ui.button("Go to this key").clicked() {
                        action = Some((*lane, t, "go"));
                        ui.close();
                    }
                    if ui.radio(!linear, "Smooth curve to the next key").clicked() {
                        action = Some((*lane, t, "smooth"));
                        ui.close();
                    }
                    if ui.radio(linear, "Straight line, even speed, to the next key").clicked() {
                        action = Some((*lane, t, "linear"));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Delete key").clicked() {
                        action = Some((*lane, t, "delete"));
                        ui.close();
                    }
                });
            }
        }
        // the playhead
        let x = x_of(self.anim.time);
        let p = ui.painter();
        p.line_segment([Pos2::new(x, r.top() + 2.0), Pos2::new(x, r.bottom() - 2.0)], Stroke::new(1.5, Color32::from_rgb(200, 30, 30)));
        p.add(egui::Shape::convex_polygon(vec![Pos2::new(x - 5.0, r.top() + 1.0), Pos2::new(x + 5.0, r.top() + 1.0), Pos2::new(x, r.top() + 8.0)], Color32::from_rgb(200, 30, 30), Stroke::NONE));
        p.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_gray(60)), StrokeKind::Inside);
        match action {
            Some((_, t, "go")) => {
                self.stop();
                self.set_time(t);
            }
            Some((lane, from, "move")) => {
                let to = self.anim.drag.take().map_or(from, |d| d.2);
                self.edit_lane(lane, |k| k.shift(from, to));
            }
            Some((lane, t, "delete")) => self.edit_lane(lane, |k| k.remove(t)),
            Some((lane, t, how)) => {
                let linear = how == "linear";
                self.edit_lane(lane, |k| k.set_linear(t, linear));
            }
            None => {}
        }
    }

    // ---------- motion paths in the wireframe ----------

    /// The move handle of the chosen path: its middle on screen and the screen direction of
    /// each axis (None for an axis pointing at the viewer).
    fn path_gizmo(&self, cam: &crate::engine::camera::Camera, aspect: f64, rect: Rect) -> Option<(usize, Pos2, [Option<Vec2>; 3])> {
        use crate::engine::math::Vec3;
        if !(self.anim.lab.open || self.anim.lab.picked) {
            return None;
        }
        let k = self.anim.lab.path;
        let path = self.scene.animation.paths.get(k).filter(|p| !p.points.is_empty())?;
        let to_screen = |(u, v): (f64, f64)| Pos2::new(rect.left() + ((u + 0.5) as f32) * rect.width(), rect.top() + ((0.5 - v) as f32) * rect.height());
        let c = path.centre();
        let cs = to_screen(cam.project(c, aspect)?);
        // a step of a tenth of the way to the camera shows each axis's direction on screen
        let step = (c - cam.position).length().max(1.0) * 0.1;
        let dirs = [Vec3::X, Vec3::Y, Vec3::Z].map(|ax| {
            let e = to_screen(cam.project(c + ax * step, aspect)?) - cs;
            (e.length() > 3.0).then(|| e / e.length())
        });
        Some((k, cs, dirs))
    }

    /// What of a path is within reach of `pos` in the document, when paths are showing: a
    /// point, the chosen path's move handle, or a path's line.
    pub(super) fn path_grab_at(&self, cam: &crate::engine::camera::Camera, aspect: f64, rect: Rect, pos: Pos2) -> Option<super::path_lab::DocGrab> {
        use super::path_lab::DocGrab;
        if !self.anim.shown && !self.anim.lab.open {
            return None;
        }
        let to_screen = |(u, v): (f64, f64)| Pos2::new(rect.left() + ((u + 0.5) as f32) * rect.width(), rect.top() + ((0.5 - v) as f32) * rect.height());
        let paths = &self.scene.animation.paths;
        let mut best: Option<(f32, DocGrab)> = None;
        for (k, path) in paths.iter().enumerate() {
            for (i, q) in path.points.iter().enumerate() {
                if let Some(s) = cam.project(q.at, aspect).map(to_screen) {
                    let d = s.distance(pos);
                    if d < 9.0 && best.is_none_or(|b| d < b.0) {
                        best = Some((d, DocGrab::Node(k, i)));
                    }
                }
            }
        }
        if let Some((_, g)) = best {
            return Some(g);
        }
        if let Some((k, c, dirs)) = self.path_gizmo(cam, aspect, rect) {
            if c.distance(pos) < 8.0 {
                return Some(DocGrab::Whole(k));
            }
            for (axis, dir) in dirs.iter().enumerate() {
                if let Some(d) = dir {
                    if dist_to_segment(pos, c + *d * 10.0, c + *d * GIZMO) < 6.0 {
                        return Some(DocGrab::Axis(k, axis));
                    }
                }
            }
        }
        for (k, path) in paths.iter().enumerate() {
            for w in path.polyline().windows(2) {
                if let Some((pa, pb, _)) = super::wire::project_segment(cam, aspect, w[0], w[1]) {
                    if dist_to_segment(pos, to_screen(pa), to_screen(pb)) < 5.0 {
                        return Some(DocGrab::Whole(k));
                    }
                }
            }
        }
        None
    }

    /// Drag a path in the document by `d` pixels: a point or the whole path, freely (across
    /// the ground, or up and down with Shift) or along one axis.
    pub(super) fn drag_path(&mut self, g: super::path_lab::DocGrab, cam: &crate::engine::camera::Camera, aspect: f64, rect: Rect, d: Vec2, shift: bool) {
        use super::path_lab::DocGrab;
        use crate::engine::math::Vec3;
        let Some(path) = self.scene.animation.paths.get(g.path()) else { return };
        let mv = match g {
            DocGrab::Node(_, i) => {
                let Some(q) = path.points.get(i) else { return };
                self.drag_vector(cam, rect, q.at, d, shift)
            }
            DocGrab::Whole(_) => self.drag_vector(cam, rect, path.centre(), d, shift),
            DocGrab::Axis(_, axis) => {
                // how many pixels one unit along the axis takes on screen, and which way
                let to_screen = |(u, v): (f64, f64)| Pos2::new(rect.left() + ((u + 0.5) as f32) * rect.width(), rect.top() + ((0.5 - v) as f32) * rect.height());
                let c = path.centre();
                let unit = [Vec3::X, Vec3::Y, Vec3::Z][axis];
                let step = (c - cam.position).length().max(1.0) * 0.1;
                let (Some(a), Some(b)) = (cam.project(c, aspect), cam.project(c + unit * step, aspect)) else { return };
                let e = to_screen(b) - to_screen(a);
                if e.length() < 1.0 {
                    return;
                }
                let along = d.dot(e / e.length()) as f64;
                unit * (along * step / e.length() as f64)
            }
        };
        let path = &mut self.scene.animation.paths[g.path()];
        match g {
            DocGrab::Node(_, i) => path.points[i].at = path.points[i].at + mv,
            _ => path.points.iter_mut().for_each(|q| q.at = q.at + mv),
        }
        let c = match g {
            DocGrab::Node(_, i) => path.points[i].at,
            _ => path.centre(),
        };
        self.status = match g {
            DocGrab::Node(_, i) => format!("Path point {}: {:.1}, {:.1}, {:.1}", i + 1, c.x, c.y, c.z),
            _ => format!("{} moved: middle at {:.1}, {:.1}, {:.1}", path.name, c.x, c.y, c.z),
        };
        let t = self.anim.time;
        self.set_time(t);
        self.changed();
    }

    /// The paths of selected objects with keys, and the camera's path when the document
    /// looks through another camera.
    pub(super) fn motion_paths(&self, p: &egui::Painter, cam: &crate::engine::camera::Camera, aspect: f64, rect: Rect) {
        if !self.anim.shown && !self.anim.lab.open {
            return;
        }
        use crate::engine::math::Vec3;
        let to_screen = |(u, v): (f64, f64)| Pos2::new(rect.left() + ((u + 0.5) as f32) * rect.width(), rect.top() + ((0.5 - v) as f32) * rect.height());
        let line = |pts: &[Vec3], st: Stroke| {
            for w in pts.windows(2) {
                if let Some((pa, pb, _)) = super::wire::project_segment(cam, aspect, w[0], w[1]) {
                    p.line_segment([to_screen(pa), to_screen(pb)], st);
                }
            }
        };
        // motion paths: a bold line in the path's colour over a pale edge, arrows the way riders
        // travel, its name at the start, a ring at the end, and its points to drag
        let a = &self.scene.animation;
        let hover = p.ctx().pointer_hover_pos().filter(|q| rect.contains(*q));
        use super::path_lab::DocGrab;
        let hot = self.anim.lab.node_drag.or_else(|| hover.and_then(|q| self.path_grab_at(cam, aspect, rect, q)));
        for (k, path) in a.paths.iter().enumerate() {
            let col = super::path_lab::path_color(path);
            let current = k == self.anim.lab.path;
            // the path on screen, in runs (a run breaks where it passes behind the camera)
            let mut runs: Vec<Vec<Pos2>> = Vec::new();
            for w in path.polyline().windows(2) {
                if let Some((pa, pb, _)) = super::wire::project_segment(cam, aspect, w[0], w[1]) {
                    let (sa, sb) = (to_screen(pa), to_screen(pb));
                    match runs.last_mut() {
                        Some(r) if r.last().is_some_and(|l| l.distance(sa) < 0.5) => r.push(sb),
                        _ => runs.push(vec![sa, sb]),
                    }
                }
            }
            let held = matches!(hot, Some(DocGrab::Whole(h) | DocGrab::Axis(h, _)) if h == k);
            let width = if held { 3.6 } else if current && (self.anim.lab.open || self.anim.lab.picked) { 2.8 } else { 2.2 };
            for r in &runs {
                p.add(egui::Shape::line(r.clone(), Stroke::new(width + 2.5, Color32::from_white_alpha(150))));
                p.add(egui::Shape::line(r.clone(), Stroke::new(width, col)));
                // a chevron every 70 pixels, pointing the way of travel
                let mut next = 35.0f32;
                for w in r.windows(2) {
                    let seg = w[1] - w[0];
                    let len = seg.length();
                    if len < 1e-3 {
                        continue;
                    }
                    let dir = seg / len;
                    let side = Vec2::new(-dir.y, dir.x) * 4.5;
                    while next <= len {
                        let at = w[0] + dir * next;
                        let (tip, back) = (at + dir * 4.0, at - dir * 4.0);
                        p.line_segment([back + side, tip], Stroke::new(2.0, col));
                        p.line_segment([back - side, tip], Stroke::new(2.0, col));
                        next += 70.0;
                    }
                    next -= len;
                }
            }
            // the name by the start, a ring at the end
            if let Some(s) = path.points.first().and_then(|q| cam.project(q.at, aspect)).map(to_screen) {
                let galley = p.layout_no_wrap(path.name.clone(), FontId::proportional(11.0), col);
                let at = s + Vec2::new(9.0, -9.0 - galley.size().y);
                p.rect_filled(Rect::from_min_size(at - Vec2::new(3.0, 1.0), galley.size() + Vec2::new(6.0, 2.0)), 3.0, Color32::from_white_alpha(200));
                p.galley(at, galley, col);
            }
            if !path.closed && path.points.len() > 1 {
                if let Some(s) = path.points.last().and_then(|q| cam.project(q.at, aspect)).map(to_screen) {
                    p.circle_stroke(s, 8.0, Stroke::new(2.0, col));
                }
            }
            for (i, q) in path.points.iter().enumerate() {
                let Some(s) = cam.project(q.at, aspect).map(to_screen) else { continue };
                let chosen = current && self.anim.lab.point == Some(i);
                let big = hot == Some(DocGrab::Node(k, i));
                let r = if big { 6.5 } else { 4.5 };
                let fill = if chosen { SELECT_RED } else { Color32::WHITE };
                if q.smooth {
                    p.circle_filled(s, r, fill);
                    p.circle_stroke(s, r, Stroke::new(2.0, col));
                } else {
                    let b = Rect::from_center_size(s, Vec2::splat(r * 1.8));
                    p.rect_filled(b, 0.0, fill);
                    p.rect_stroke(b, 0.0, Stroke::new(2.0, col), StrokeKind::Middle);
                }
            }
        }
        // the chosen path's move handle: drag an arrow to move the path along x (red), y (green)
        // or z (blue), the middle square to move it freely
        if let Some((k, c, dirs)) = self.path_gizmo(cam, aspect, rect) {
            let colours = [Color32::from_rgb(220, 45, 45), Color32::from_rgb(30, 160, 60), Color32::from_rgb(45, 90, 230)];
            for (axis, dir) in dirs.iter().enumerate() {
                let Some(d) = dir else { continue };
                let hot_axis = hot == Some(DocGrab::Axis(k, axis));
                let w = if hot_axis { 3.5 } else { 2.2 };
                let tip = c + *d * GIZMO;
                let side = Vec2::new(-d.y, d.x);
                p.line_segment([c + *d * 8.0, tip - *d * 7.0], Stroke::new(w + 2.0, Color32::from_white_alpha(170)));
                p.line_segment([c + *d * 8.0, tip - *d * 7.0], Stroke::new(w, colours[axis]));
                p.add(egui::Shape::convex_polygon(vec![tip, tip - *d * 10.0 + side * 5.0, tip - *d * 10.0 - side * 5.0], colours[axis], Stroke::new(1.0, Color32::from_white_alpha(170))));
                p.text(tip + *d * 8.0, Align2::CENTER_CENTER, ["x", "y", "z"][axis], FontId::proportional(11.0), colours[axis]);
            }
            let hot_mid = hot == Some(DocGrab::Whole(k)) && hover.is_some_and(|q| q.distance(c) < 8.0) || self.anim.lab.node_drag == Some(DocGrab::Whole(k));
            let sq = Rect::from_center_size(c, Vec2::splat(if hot_mid { 12.0 } else { 9.0 }));
            p.rect_filled(sq, 1.0, Color32::WHITE);
            p.rect_stroke(sq, 1.0, Stroke::new(2.0, Color32::from_gray(40)), StrokeKind::Middle);
        }
        // where things travel over time: the selected objects and the camera, with their keys
        // (a rider's travel is its path, already drawn: only its keys are marked)
        let travel = |times: Vec<f64>, range: Option<(f64, f64)>, at: &dyn Fn(f64) -> Option<Vec3>, col: Color32| {
            let rider = range.is_some();
            let (lo, hi) = times.iter().fold(range.unwrap_or((f64::INFINITY, f64::NEG_INFINITY)), |(lo, hi), &t| (lo.min(t), hi.max(t)));
            if !(hi > lo) || (times.len() < 2 && range.is_none()) {
                return;
            }
            if !rider {
                let pts: Vec<Vec3> = (0..=160).filter_map(|i| at(lo + (hi - lo) * i as f64 / 160.0)).collect();
                line(&pts, Stroke::new(1.0, col.gamma_multiply(0.8)));
            }
            for t in times {
                if let Some(s) = at(t).and_then(|q| cam.project(q, aspect)) {
                    key_mark(p, to_screen(s), col, false, false);
                }
            }
        };
        for i in self.selected_all() {
            let o = &self.scene.objects[i];
            let range = o.follow.as_ref().map(|f| (f.start, anim::ride_end(a, f)));
            travel(o.keys.iter().map(|k| k.time).collect(), range, &|t| anim::object_pose(a, o, t).map(|tr| tr.position), SELECT_RED);
        }
        if self.view != ViewKind::Camera {
            let range = a.camera_follow.as_ref().map(|f| (f.start, anim::ride_end(a, f)));
            travel(a.camera.iter().map(|k| k.time).collect(), range, &|t| anim::camera_pose(&self.scene, t).map(|k| k.position), Color32::from_rgb(50, 90, 220));
        }
    }

    // ---------- Render Animation ----------

    fn default_anim_folder(&self) -> std::path::PathBuf {
        let name: String = self.scene_name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from("."));
        let pictures = Some(home.join("Pictures")).filter(|p| p.is_dir()).unwrap_or(home);
        pictures.join("Vista Forge Animations").join(name.trim())
    }

    fn animation_window(&mut self, ctx: &egui::Context) {
        if self.anim.ffmpeg.is_none() {
            self.anim.ffmpeg = Some(anim::ffmpeg_available());
            // no tick in a box that cannot be used
            self.anim.mp4 &= self.anim.ffmpeg == Some(true);
        }
        let ffmpeg = self.anim.ffmpeg == Some(true);
        let frames = self.scene.animation.frames();
        let last_frame = frames.saturating_sub(1);
        if self.anim.name.is_empty() {
            self.anim.name = "frame".into();
        }
        let folder = self.anim.folder.clone().unwrap_or_else(|| self.default_anim_folder());
        let running = self.anim.job.as_ref().is_some_and(|j| !j.progress.lock().unwrap().finished);
        let mut open = true;
        let mut start = false;
        let mut stop = false;
        let mut open_folder = None;
        egui::Window::new("Render Animation")
            .frame(lab_frame())
            .open(&mut open)
            .default_pos(Pos2::new(300.0, 140.0))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.add_enabled_ui(!running, |ui| {
                    egui::Grid::new("anim-out").num_columns(2).spacing(Vec2::new(10.0, 6.0)).show(ui, |ui| {
                        ui.label("Frames");
                        ui.horizontal(|ui| {
                            let mut last = self.anim.last.unwrap_or(last_frame).min(last_frame);
                            ui.add(egui::DragValue::new(&mut self.anim.first).range(0..=last_frame));
                            ui.label("to");
                            if ui.add(egui::DragValue::new(&mut last).range(0..=last_frame)).changed() {
                                self.anim.last = Some(last);
                            }
                            ui.label(RichText::new(format!("of {frames} ({:.1} s at {} fps)", self.scene.animation.length, self.scene.animation.fps)).color(TEXT_DIM));
                        });
                        ui.end_row();
                        ui.label("Picture");
                        ui.horizontal(|ui| {
                            ui.label(format!("{}, {}", size_label(self.render_size), self.sampling.label()));
                            if ui.small_button("Change...").on_hover_text("Document Setup: size, rays per pixel").clicked() {
                                self.lab_docsetup = true;
                            }
                        });
                        ui.end_row();
                        ui.label("Folder");
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(RichText::new(folder.display().to_string()).small()).truncate());
                        });
                        ui.end_row();
                        ui.label("");
                        if ui.button("Choose folder...").clicked() {
                            let mut d = rfd::FileDialog::new().set_title("Folder for the animation's frames");
                            if let Some(parent) = folder.parent().filter(|p| p.is_dir()) {
                                d = d.set_directory(parent);
                            }
                            if let Some(f) = d.pick_folder() {
                                self.anim.folder = Some(f);
                            }
                        }
                        ui.end_row();
                        ui.label("Frame names");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.anim.name).desired_width(120.0));
                            ui.label(RichText::new(format!("{}_0000.png ...", self.anim.name)).color(TEXT_DIM));
                        });
                        ui.end_row();
                        ui.label("Also make");
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.anim.gif, "Animated GIF, up to");
                                ui.add_enabled(self.anim.gif, egui::DragValue::new(&mut self.anim.gif_width).range(64..=1920).suffix(" px wide"));
                            });
                            ui.add_enabled(ffmpeg, egui::Checkbox::new(&mut self.anim.mp4, "MP4 video"))
                                .on_hover_text("Made by ffmpeg from the frames")
                                .on_disabled_hover_text("Needs ffmpeg: install it (ffmpeg.org) and restart Vista Forge");
                            if !ffmpeg {
                                ui.label(RichText::new("MP4 needs ffmpeg installed (ffmpeg.org); the frames can be made into a video with any editor.").small().color(TEXT_DIM));
                            }
                        });
                        ui.end_row();
                    });
                    ui.checkbox(&mut self.anim.skip_existing, "Keep frames already in the folder (carry on after a stop)");
                });
                let first = self.anim.first.min(last_frame);
                let last = self.anim.last.unwrap_or(last_frame).min(last_frame).max(first);
                let count = last - first + 1;
                // a guess at the time it takes, from the last still render at this size
                let per_frame = self.render.as_ref().filter(|j| j.done && !j.fb.cancel.load(Ordering::Relaxed)).map(|j| {
                    let px = (self.render_size.0 * self.render_size.1) as f64 / (j.fb.width * j.fb.height).max(1) as f64;
                    j.fb.millis.load(Ordering::Relaxed) as f64 / 1000.0 * px
                });
                ui.separator();
                if let Some(job) = &self.anim.job {
                    let g = job.progress.lock().unwrap();
                    let frac = g.done as f32 / g.total.max(1) as f32;
                    let left = if g.rendered > 0 && !g.finished { Some(g.seconds / g.rendered as f64 * (g.total - g.done) as f64) } else { None };
                    ui.add(egui::ProgressBar::new(frac).text(format!("{} of {} frames", g.done, g.total)));
                    let mut line = format!("{} so far", duration(job.started.elapsed().as_secs_f64()));
                    if let Some(l) = left {
                        line += &format!(", about {} to go", duration(l));
                    }
                    if !g.finished {
                        line = format!("Frame {}: ", g.frame) + &line;
                    }
                    ui.label(RichText::new(line).color(TEXT_DIM));
                    for m in &g.messages {
                        ui.label(RichText::new(m).color(Color32::from_rgb(160, 40, 30)));
                    }
                    if g.finished {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if g.done == g.total { "Finished." } else { "Stopped." }).strong());
                            if ui.button("Open folder").clicked() {
                                // the last thing written: the video when there is one, else the GIF or first frame
                                open_folder = Some(g.outputs.last().cloned().unwrap_or_else(|| job.folder.clone()));
                            }
                        });
                    }
                    if let Some(t) = job.preview.as_ref().and_then(|p| p.id()) {
                        let (w, h) = self.render_size;
                        let size = Vec2::new(420.0, 420.0 * h as f32 / w as f32);
                        ui.image(egui::load::SizedTexture::new(t, size));
                    }
                } else if let Some(s) = per_frame {
                    ui.label(RichText::new(format!("About {} a frame, {} in all (from the last render)", duration(s), duration(s * count as f64))).color(TEXT_DIM));
                } else {
                    ui.label(RichText::new("Render a still first to see how long the frames will take. Animations are best left to render overnight, or tried small first.").small().color(TEXT_DIM));
                }
                ui.horizontal(|ui| {
                    if running {
                        if ui.button("Stop").clicked() {
                            stop = true;
                        }
                    } else if ui.button(RichText::new(format!("Render {count} frames")).strong()).clicked() {
                        start = true;
                    }
                });
            });
        if stop {
            if let Some(j) = &self.anim.job {
                j.cancel.store(true, Ordering::Relaxed);
            }
        }
        if start {
            self.stop();
            let first = self.anim.first.min(last_frame);
            let last = self.anim.last.unwrap_or(last_frame).min(last_frame).max(first);
            let (w, h) = self.render_size;
            let out = anim::Output {
                folder: folder.clone(),
                name: self.anim.name.trim().to_string(),
                first,
                last,
                settings: crate::engine::render::RenderSettings { width: w, height: h, sampling: self.sampling, antialias: self.antialias, soft_shadows: self.soft_shadows, caustics: self.caustics, gi: self.gi, progressive: self.progressive, adaptive: self.adaptive, path: self.gi_path.then_some(self.path_settings), denoise: if self.denoise { self.denoise_strength } else { 0.0 }, keep_noisy: self.denoise && self.keep_noisy, pass_offset: 0 },
                skip_existing: self.anim.skip_existing,
                gif_width: if self.anim.gif { self.anim.gif_width } else { 0 },
                mp4: self.anim.mp4 && ffmpeg,
                blur: (self.motion_blur, self.shutter),
            };
            let mut scene = self.scene.clone();
            if !self.textures_on {
                for o in &mut scene.objects {
                    o.material.texture = None;
                }
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let progress = anim::render_animation(scene, out, cancel.clone());
            self.anim.job = Some(RenderJob { progress, cancel, preview: None, started: std::time::Instant::now(), folder });
        }
        if let Some(p) = open_folder {
            super::show_in_folder(&p);
        }
        if !open {
            self.anim.window = false;
        }
    }
}

/// Length of the move handle's arrows, in pixels.
const GIZMO: f32 = 48.0;

/// Distance from `p` to the segment from `a` to `b`, on screen.
fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

/// "45 s", "3 min", "2 h 10 min"
fn duration(s: f64) -> String {
    if s < 90.0 {
        format!("{s:.0} s")
    } else if s < 5400.0 {
        format!("{:.0} min", s / 60.0)
    } else {
        format!("{} h {:.0} min", (s / 3600.0).floor(), (s % 3600.0) / 60.0)
    }
}

/// A track of keys, whatever it holds: what the timeline does to keys.
pub trait KeyTrack {
    fn remove(&mut self, t: f64);
    fn shift(&mut self, from: f64, to: f64);
    fn set_linear(&mut self, t: f64, linear: bool);
}

impl<T> KeyTrack for Vec<Key<T>> {
    fn remove(&mut self, t: f64) {
        anim::remove_key(self, t);
    }
    fn shift(&mut self, from: f64, to: f64) {
        anim::move_key(self, from, to);
    }
    fn set_linear(&mut self, t: f64, linear: bool) {
        for k in self.iter_mut().filter(|k| (k.time - t).abs() < 1e-4) {
            k.linear = linear;
        }
    }
}

// ---------- key buttons in the editors ----------

/// The ◆ buttons beside animatable values in the Materials Composer and the light settings:
/// which values of the object are animated and which have a key at the current time, and
/// the buttons clicked this frame.
pub struct KeyMarks<P: Keyable = Prop> {
    /// (animated, key at the current time), per property; empty when keys can't be set here.
    states: std::collections::HashMap<P, (bool, bool)>,
    pub clicks: Vec<P>,
}

/// Something a ◆ button can key: an object's property or a sky value.
pub trait Keyable: Copy + Eq + std::hash::Hash {
    fn label(self) -> &'static str;
}

impl Keyable for Prop {
    fn label(self) -> &'static str {
        Prop::label(self)
    }
}

impl Keyable for SkyProp {
    fn label(self) -> &'static str {
        SkyProp::label(self)
    }
}

impl<P: Keyable> KeyMarks<P> {
    /// No buttons (a model's part material, which tracks don't drive).
    pub fn off() -> Self {
        Self { states: Default::default(), clicks: Vec::new() }
    }

    /// A ◆ for `prop`: filled when it has a key now, outlined in colour when it is animated,
    /// faint otherwise. Nothing (a blank of the same size) when keys can't be set here.
    pub fn button(&mut self, ui: &mut egui::Ui, prop: P) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::click());
        let Some(&(animated, here)) = self.states.get(&prop) else { return };
        let c = rect.center();
        let s = if resp.hovered() { 5.5 } else { 4.5 };
        let pts = vec![c + Vec2::new(0.0, -s), c + Vec2::new(s, 0.0), c + Vec2::new(0.0, s), c + Vec2::new(-s, 0.0)];
        let gold = Color32::from_rgb(235, 170, 30);
        let (fill, stroke) = match (animated, here) {
            (_, true) => (gold, Stroke::new(1.0, Color32::from_gray(30))),
            (true, false) => (Color32::TRANSPARENT, Stroke::new(1.5, gold)),
            _ => (Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_gray(150))),
        };
        ui.painter().add(egui::Shape::convex_polygon(pts, fill, stroke));
        let tip = match (animated, here) {
            (_, true) => format!("{}: key at this moment. Click to remove it", prop.label()),
            (true, false) => format!("{}: animated. Click to key it at this moment", prop.label()),
            _ => format!("{}: click to key it at this moment, then change it at other moments to animate it", prop.label()),
        };
        if resp.on_hover_text(tip).clicked() {
            self.clicks.push(prop);
        }
    }
}

impl StudioApp {
    /// The key buttons for object `i`'s properties.
    pub(super) fn key_marks(&self, i: usize) -> KeyMarks {
        let Some(o) = self.scene.objects.get(i) else { return KeyMarks::off() };
        let t = self.anim.time;
        let states = Prop::ALL
            .iter()
            .filter(|p| p.read(o).is_some())
            .map(|&p| {
                let keys = track::keys_of(o, p);
                let animated = keys.is_some_and(|k| !k.is_empty());
                let here = keys.is_some_and(|k| k.iter().any(|k| (k.time - t).abs() < 1e-4));
                (p, (animated, here))
            })
            .collect();
        KeyMarks { states, clicks: Vec::new() }
    }

    /// A ◆ was clicked: remove the key of `prop` at the current time, or key it there as it
    /// is now. The timeline shows, so the new key can be seen.
    pub(super) fn toggle_prop_key(&mut self, i: usize, prop: Prop) {
        let t = self.anim.time;
        let Some(o) = self.scene.objects.get_mut(i) else { return };
        let Some(now) = prop.read(o) else { return };
        let keys = track::keys_mut(o, prop);
        if keys.iter().any(|k| (k.time - t).abs() < 1e-4) {
            anim::remove_key(keys, t);
        } else {
            anim::set_key(keys, t, now);
        }
        track::tidy(o);
        self.anim.shown = true;
        self.anim_snapshot();
        self.changed();
    }
}

impl StudioApp {
    /// The key buttons for the sky's values.
    pub(super) fn sky_key_marks(&self) -> KeyMarks<SkyProp> {
        let t = self.anim.time;
        let a = &self.scene.animation;
        let states = SkyProp::ALL
            .iter()
            .map(|&p| {
                let keys = track::sky_keys_of(&a.sky, p);
                let animated = keys.is_some_and(|k| !k.is_empty());
                let here = keys.is_some_and(|k| k.iter().any(|k| (k.time - t).abs() < 1e-4));
                (p, (animated, here))
            })
            .collect();
        KeyMarks { states, clicks: Vec::new() }
    }

    /// A sky ◆ was clicked: remove its key at the current time, or key it there as it is now.
    pub(super) fn toggle_sky_key(&mut self, prop: SkyProp) {
        let t = self.anim.time;
        let now = prop.read(&self.scene.sky);
        let a = &mut self.scene.animation;
        let keys = track::sky_keys_mut(&mut a.sky, prop);
        if keys.iter().any(|k| (k.time - t).abs() < 1e-4) {
            anim::remove_key(keys, t);
        } else {
            anim::set_key(keys, t, now);
        }
        a.sky.retain(|t| !t.keys.is_empty());
        self.anim.shown = true;
        self.anim_snapshot();
        self.sky_changed();
    }
}

/// The span playback runs over for an animation `len` long: `range` when it is a sensible one,
/// kept inside the animation, else all of it.
pub(super) fn range_within(len: f64, range: Option<(f64, f64)>) -> (f64, f64) {
    let len = len.max(1e-3);
    match range {
        Some((a, b)) if b - a > 1e-3 && a < len => (a.max(0.0), b.min(len)),
        _ => (0.0, len),
    }
}

#[cfg(test)]
mod range_tests {
    use super::range_within;

    #[test]
    fn the_work_range_is_kept_inside_the_animation() {
        assert_eq!(range_within(5.0, None), (0.0, 5.0));
        assert_eq!(range_within(5.0, Some((1.0, 3.0))), (1.0, 3.0));
        // an end past the animation's end is held to it; a range starting after it is ignored
        assert_eq!(range_within(5.0, Some((2.0, 9.0))), (2.0, 5.0));
        assert_eq!(range_within(5.0, Some((6.0, 9.0))), (0.0, 5.0));
        // too short to play
        assert_eq!(range_within(5.0, Some((2.0, 2.0))), (0.0, 5.0));
    }
}
