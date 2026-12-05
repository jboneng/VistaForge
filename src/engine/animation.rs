//! Keyframe animation. Objects keep their own keys (a position, rotation and size at a moment
//! in time), the scene keeps the camera's and the sun's. Between keys the values follow a
//! smooth curve through them (or a straight line, for a key marked linear). Clouds drifting in
//! the wind and waves rolling over the water come from the time itself and need no keys.
//!
//! `scene_at` gives the scene at a moment; `render_animation` renders a run of frames to
//! numbered PNG pictures, an animated GIF and, when ffmpeg is installed, an MP4 video.

use super::math::{Mat3, Vec3};
use super::path::{heading, heading_matrix, Facing, Follow, MotionPath};
use super::scene::Object;
use super::render::{Framebuffer, RenderSettings};
use super::scene::{Scene, Transform};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A value at a moment in time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Key<T> {
    /// Seconds from the start.
    pub time: f64,
    pub value: T,
    /// From this key to the next the value moves in a straight line, at an even speed
    /// (otherwise it follows a smooth curve through the keys, easing in and out at the ends).
    pub linear: bool,
}

/// What the camera's keys hold.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraPose {
    pub position: Vec3,
    pub rotation: Vec3,
    pub fov: f64,
    pub focus_distance: f64,
}

/// What the sun's keys hold: where it stands in the sky (degrees).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SunPose {
    pub azimuth: f64,
    pub elevation: f64,
}

/// Values that can be keyed: a list of numbers, some of them angles in degrees.
pub trait Channels: Clone {
    fn read(&self) -> Vec<f64>;
    fn write(&mut self, v: &[f64]);
    /// Which of the numbers are angles (a new key turns them the short way round).
    fn angles() -> &'static [usize];
}

impl Channels for Transform {
    fn read(&self) -> Vec<f64> {
        let (p, r, s) = (self.position, self.rotation, self.scale);
        vec![p.x, p.y, p.z, r.x, r.y, r.z, s.x, s.y, s.z]
    }
    fn write(&mut self, v: &[f64]) {
        self.position = Vec3 { x: v[0], y: v[1], z: v[2] };
        self.rotation = Vec3 { x: v[3], y: v[4], z: v[5] };
        self.scale = Vec3 { x: v[6], y: v[7], z: v[8] };
    }
    fn angles() -> &'static [usize] {
        &[3, 4, 5]
    }
}

impl Channels for CameraPose {
    fn read(&self) -> Vec<f64> {
        let (p, r) = (self.position, self.rotation);
        vec![p.x, p.y, p.z, r.x, r.y, r.z, self.fov, self.focus_distance]
    }
    fn write(&mut self, v: &[f64]) {
        self.position = Vec3 { x: v[0], y: v[1], z: v[2] };
        self.rotation = Vec3 { x: v[3], y: v[4], z: v[5] };
        self.fov = v[6];
        self.focus_distance = v[7];
    }
    fn angles() -> &'static [usize] {
        &[3, 4, 5]
    }
}

impl Channels for SunPose {
    fn read(&self) -> Vec<f64> {
        vec![self.azimuth, self.elevation]
    }
    fn write(&mut self, v: &[f64]) {
        self.azimuth = v[0];
        self.elevation = v[1];
    }
    fn angles() -> &'static [usize] {
        &[0]
    }
}

/// What material keys held before tracks: glow, glow picture strength and picture offset,
/// keyed together. Only read from older scene files, which turn them into tracks
/// (`track::upgrade`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialPose {
    pub glow: f64,
    pub map_glow: f64,
    pub offset: (f64, f64),
}

impl Channels for MaterialPose {
    fn read(&self) -> Vec<f64> {
        vec![self.glow, self.map_glow, self.offset.0, self.offset.1]
    }
    fn write(&mut self, v: &[f64]) {
        self.glow = v[0];
        self.map_glow = v[1];
        self.offset = (v[2], v[3]);
    }
    fn angles() -> &'static [usize] {
        &[]
    }
}

impl CameraPose {
    pub fn of(c: &super::camera::Camera) -> CameraPose {
        CameraPose { position: c.position, rotation: c.rotation, fov: c.fov, focus_distance: c.focus_distance }
    }
    pub fn put(&self, c: &mut super::camera::Camera) {
        c.position = self.position;
        c.rotation = self.rotation;
        c.fov = self.fov;
        c.focus_distance = self.focus_distance;
    }
}

impl SunPose {
    pub fn of(s: &super::sky::Sky) -> SunPose {
        SunPose { azimuth: s.sun_azimuth, elevation: s.sun_elevation }
    }
    pub fn put(&self, s: &mut super::sky::Sky) {
        s.sun_azimuth = self.azimuth;
        s.sun_elevation = self.elevation;
    }
}

/// The scene's animation settings and the keys that belong to no object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animation {
    /// Frames per second.
    pub fps: f64,
    /// Length of the animation in seconds.
    pub length: f64,
    pub camera: Vec<Key<CameraPose>>,
    pub sun: Vec<Key<SunPose>>,
    /// The sky's animated colours, haze, fog, clouds and light, one track per property.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sky: Vec<super::track::SkyTrack>,
    /// Wind speed (world units per second) the clouds drift with, and the direction it blows
    /// toward (degrees, 0 = +z, 90 = +x).
    pub wind: f64,
    pub wind_direction: f64,
    /// Waves on water planes roll on over time (each wave at the speed real sea waves of its
    /// length travel).
    pub waves_move: bool,
    /// Motion paths objects and the camera can ride.
    pub paths: Vec<MotionPath>,
    /// The path the camera rides (its keys then hold its offset from the path).
    pub camera_follow: Option<Follow>,
}

impl Default for Animation {
    fn default() -> Self {
        Animation { fps: 24.0, length: 5.0, camera: Vec::new(), sun: Vec::new(), sky: Vec::new(), wind: 0.0, wind_direction: 70.0, waves_move: true, paths: Vec::new(), camera_follow: None }
    }
}

impl Animation {
    pub fn frames(&self) -> u32 {
        (self.length * self.fps).round().max(1.0) as u32
    }
    /// The frame at or just before time `t`.
    pub fn frame_at(&self, t: f64) -> u32 {
        (t * self.fps.max(1.0) + 1e-6).floor().max(0.0) as u32
    }
}

/// The value of a track of keys (sorted by time) at time `t`; None without keys.
pub fn sample<T: Channels>(keys: &[Key<T>], t: f64) -> Option<T> {
    let first = keys.first()?;
    let last = keys.last()?;
    if keys.len() == 1 || t <= first.time {
        return Some(first.value.clone());
    }
    if t >= last.time {
        return Some(last.value.clone());
    }
    let i = keys.windows(2).position(|w| t >= w[0].time && t < w[1].time).unwrap_or(keys.len() - 2);
    let (a, b) = (&keys[i], &keys[i + 1]);
    let h = (b.time - a.time).max(1e-9);
    let s = ((t - a.time) / h).clamp(0.0, 1.0);
    let (pa, pb) = (a.value.read(), b.value.read());
    let out: Vec<f64> = if a.linear {
        pa.iter().zip(&pb).map(|(x, y)| x + (y - x) * s).collect()
    } else {
        // a cubic Hermite curve; each key's slope is the one from its neighbour before to its
        // neighbour after (Catmull-Rom for uneven spacing), and the first and last keys ease
        let slope = |j: usize| -> Vec<f64> {
            if j == 0 || j + 1 >= keys.len() {
                return vec![0.0; pa.len()];
            }
            let (p0, p1) = (keys[j - 1].value.read(), keys[j + 1].value.read());
            let dt = (keys[j + 1].time - keys[j - 1].time).max(1e-9);
            p0.iter().zip(&p1).map(|(x, y)| (y - x) / dt).collect()
        };
        let (ma, mb) = (slope(i), slope(i + 1));
        let (s2, s3) = (s * s, s * s * s);
        let (h00, h10, h01, h11) = (2.0 * s3 - 3.0 * s2 + 1.0, s3 - 2.0 * s2 + s, -2.0 * s3 + 3.0 * s2, s3 - s2);
        (0..pa.len()).map(|k| h00 * pa[k] + h10 * h * ma[k] + h01 * pb[k] + h11 * h * mb[k]).collect()
    };
    let mut v = a.value.clone();
    v.write(&out);
    Some(v)
}

/// Keys closer together than this (seconds) are the same key.
const SAME: f64 = 1e-4;

/// Put a key at time `t`, replacing one already there. Angles are turned by whole turns to lie
/// nearest the value the track had at `t`, so a turn from 350 to 10 degrees goes the short way.
pub fn set_key<T: Channels>(keys: &mut Vec<Key<T>>, t: f64, mut value: T) {
    if let Some(before) = sample(keys, t) {
        let (old, mut new) = (before.read(), value.read());
        for &k in T::angles() {
            new[k] = old[k] + (new[k] - old[k] + 180.0).rem_euclid(360.0) - 180.0;
        }
        value.write(&new);
    }
    if let Some(k) = keys.iter_mut().find(|k| (k.time - t).abs() < SAME) {
        k.value = value;
        return;
    }
    let at = keys.iter().position(|k| k.time > t).unwrap_or(keys.len());
    keys.insert(at, Key { time: t, value, linear: false });
}

/// Remove the key at time `t`; true if there was one.
pub fn remove_key<T>(keys: &mut Vec<Key<T>>, t: f64) -> bool {
    let n = keys.len();
    keys.retain(|k| (k.time - t).abs() >= SAME);
    keys.len() != n
}

/// Move the key at `from` to `to` (replacing one already there); keys stay sorted.
pub fn move_key<T>(keys: &mut Vec<Key<T>>, from: f64, to: f64) {
    let Some(i) = keys.iter().position(|k| (k.time - from).abs() < SAME) else { return };
    let mut k = keys.remove(i);
    keys.retain(|q| (q.time - to).abs() >= SAME);
    k.time = to.max(0.0);
    let at = keys.iter().position(|q| q.time > k.time).unwrap_or(keys.len());
    keys.insert(at, k);
}

/// Set everything that has keys to its value at time `t` (objects, the camera, the sun).
/// Things without keys stay as they are.
pub fn apply_keys(scene: &mut Scene, t: f64) {
    let a = &scene.animation;
    for o in &mut scene.objects {
        if let Some(tr) = object_pose(a, o, t) {
            o.transform = tr;
        }
        super::track::apply(o, t);
    }
    if let Some(c) = camera_pose(scene, t) {
        c.put(&mut scene.camera);
    }
    if let Some(s) = sample(&scene.animation.sun, t) {
        s.put(&mut scene.sky);
    }
    super::track::apply_sky(&scene.animation.sky, &mut scene.sky, t);
}

// ---------- following motion paths ----------

/// Where a follower is on its path at time `t`, and which way it travels.
pub fn on_path(a: &Animation, f: &Follow, t: f64) -> Option<(Vec3, Vec3)> {
    let p = a.paths.iter().find(|p| p.id == f.path)?;
    let b = p.bake();
    b.at(f.progress(t, b.length()))
}

/// When a ride ends: its end time, or from its speed and its path's length.
pub fn ride_end(a: &Animation, f: &Follow) -> f64 {
    match a.paths.iter().find(|p| p.id == f.path) {
        Some(p) if f.speed.is_some() => f.end_on(p.bake().length()),
        _ => f.end,
    }
}

/// Turn a rotation in a follower's own terms (what its keys hold) into the world's, or back.
fn turn(f: &Follow, dir: Vec3, rotation: Vec3, to_world: bool) -> Vec3 {
    if f.facing == Facing::Keep {
        return rotation;
    }
    let (yaw, pitch) = heading(dir, f.facing == Facing::TurnTilt);
    let h = heading_matrix(yaw, pitch);
    let h = if to_world { h } else { h.transpose() };
    (h * Mat3::euler_deg(rotation)).to_euler_deg()
}

/// An object's place, turn and size at time `t`: from its keys, and on its path when it rides
/// one (the keys then hold its offset from the path and its own turn). None when nothing moves it.
pub fn object_pose(a: &Animation, o: &Object, t: f64) -> Option<Transform> {
    let keyed = sample(&o.keys, t);
    let Some((f, (at, dir))) = o.follow.as_ref().and_then(|f| on_path(a, f, t).map(|w| (f, w))) else { return keyed };
    let Some(mut tr) = keyed else {
        // no keys to hold its own turn: it just rides, as it is
        let mut tr = o.transform.clone();
        tr.position = at;
        return Some(tr);
    };
    tr.position = at + tr.position;
    tr.rotation = turn(f, dir, tr.rotation, true);
    Some(tr)
}

/// What a key at time `t` holds for an object now placed at `now` (for a rider: its offset
/// from the path and its own turn).
pub fn object_key_value(a: &Animation, o: &Object, t: f64, now: &Transform) -> Transform {
    let Some((f, (at, dir))) = o.follow.as_ref().and_then(|f| on_path(a, f, t).map(|w| (f, w))) else { return now.clone() };
    Transform { position: now.position - at, rotation: turn(f, dir, now.rotation, false), scale: now.scale }
}

/// Aim at an object: the camera's pitch and heading (degrees).
fn aim(from: Vec3, to: Vec3) -> Option<(f64, f64)> {
    let d = to - from;
    (d.length() > 1e-9).then(|| {
        let d = d.normalized();
        (-(d.y.clamp(-1.0, 1.0)).asin().to_degrees(), d.x.atan2(d.z).to_degrees())
    })
}

/// The camera's pose at time `t`, from its keys and its path. None when nothing moves it.
pub fn camera_pose(scene: &Scene, t: f64) -> Option<CameraPose> {
    let a = &scene.animation;
    let keyed = sample(&a.camera, t);
    let Some((f, (at, dir))) = a.camera_follow.as_ref().and_then(|f| on_path(a, f, t).map(|w| (f, w))) else { return keyed };
    let mut pose = keyed.unwrap_or_else(|| {
        let mut p = CameraPose::of(&scene.camera);
        p.position = Vec3::ZERO;
        if f.facing != Facing::Keep {
            p.rotation = Vec3::ZERO;
        }
        p
    });
    pose.position = at + pose.position;
    let target = f.look_at.as_ref().and_then(|n| scene.objects.iter().find(|o| &o.name == n));
    if let Some(o) = target {
        let tp = object_pose(a, o, t).map_or(o.transform.position, |tr| tr.position);
        if let Some((pitch, yaw)) = aim(pose.position, tp) {
            pose.rotation.x = pitch;
            pose.rotation.y = yaw;
        }
    } else if f.facing != Facing::Keep {
        let (yaw, pitch) = heading(dir, f.facing == Facing::TurnTilt);
        pose.rotation.x += pitch;
        pose.rotation.y += yaw;
    }
    Some(pose)
}

/// What a camera key at time `t` holds for the camera now at `now`.
pub fn camera_key_value(scene: &Scene, t: f64, now: CameraPose) -> CameraPose {
    let a = &scene.animation;
    let Some((f, (at, dir))) = a.camera_follow.as_ref().and_then(|f| on_path(a, f, t).map(|w| (f, w))) else { return now };
    let mut k = now;
    k.position = k.position - at;
    if f.look_at.is_none() && f.facing != Facing::Keep {
        let (yaw, pitch) = heading(dir, f.facing == Facing::TurnTilt);
        k.rotation.x -= pitch;
        k.rotation.y -= yaw;
    }
    k
}

/// Put an object on a path: its keys (one is made if it has none) move onto the path and keep
/// the turn they had, relative to the way the path runs there.
pub fn attach_object(a: &Animation, o: &mut Object, f: Follow) {
    if o.keys.is_empty() {
        o.keys.push(Key { time: 0.0, value: o.transform.clone(), linear: false });
    }
    for k in &mut o.keys {
        let dir = on_path(a, &f, k.time).map_or(Vec3::Z, |w| w.1);
        k.value.position = Vec3::ZERO;
        k.value.rotation = turn(&f, dir, k.value.rotation, false);
    }
    o.follow = Some(f);
}

/// Take an object off its path: its keys hold where it was on the path at their times.
pub fn detach_object(a: &Animation, o: &mut Object) {
    let Some(f) = o.follow.take() else { return };
    for k in &mut o.keys {
        if let Some((at, dir)) = on_path(a, &f, k.time) {
            k.value.position = at + k.value.position;
            k.value.rotation = turn(&f, dir, k.value.rotation, true);
        }
    }
}

/// Put the camera on a path, its keys made into offsets from it.
pub fn attach_camera(scene: &mut Scene, f: Follow) {
    let a = &mut scene.animation;
    if a.camera.is_empty() {
        a.camera.push(Key { time: 0.0, value: CameraPose::of(&scene.camera), linear: false });
    }
    let dirs: Vec<Vec3> = a.camera.iter().map(|k| on_path(a, &f, k.time).map_or(Vec3::Z, |w| w.1)).collect();
    for (k, dir) in a.camera.iter_mut().zip(dirs) {
        k.value.position = Vec3::ZERO;
        if f.facing != Facing::Keep && f.look_at.is_none() {
            let (yaw, pitch) = heading(dir, f.facing == Facing::TurnTilt);
            k.value.rotation.x -= pitch;
            k.value.rotation.y -= yaw;
        }
    }
    a.camera_follow = Some(f);
}

/// Take the camera off its path, its keys back where it was at their times.
pub fn detach_camera(scene: &mut Scene) {
    let times: Vec<f64> = scene.animation.camera.iter().map(|k| k.time).collect();
    let poses: Vec<Option<CameraPose>> = times.iter().map(|&t| camera_pose(scene, t)).collect();
    for (k, p) in scene.animation.camera.iter_mut().zip(poses) {
        if let Some(p) = p {
            k.value = p;
        }
    }
    scene.animation.camera_follow = None;
}

/// A copy of an object that stands on its own, off any path (for saving or another scene).
pub fn standalone(a: &Animation, o: &Object) -> Object {
    let mut c = o.clone();
    detach_object(a, &mut c);
    c
}

/// What time itself changes, for a picture at time `t`: the clouds drift with the wind and
/// the waves roll on. These are never stored in the scene.
pub fn apply_time(scene: &mut Scene, t: f64) {
    let a = &scene.animation;
    if a.wind != 0.0 {
        let d = a.wind_direction.to_radians();
        // a cloud at x shows the pattern at x + offset: a falling offset moves the clouds on
        scene.sky.cloud_offset.0 -= d.sin() * a.wind * t;
        scene.sky.cloud_offset.1 -= d.cos() * a.wind * t;
        // and scattered grass bends in it
        let (wind, toward) = (a.wind, a.wind_direction);
        for o in &mut scene.objects {
            super::scatter::sway(o, wind, toward, t);
        }
    }
    if a.waves_move {
        for o in &mut scene.objects {
            if let Some(w) = &mut o.waves {
                w.time += t;
            }
        }
    }
    // evolving textures and volumes need the moment, and the length to loop over
    let length = a.length;
    for o in &mut scene.objects {
        for m in std::iter::once(&mut o.material).chain(o.parts.iter_mut()) {
            if let Some(tex) = &mut m.texture {
                tex.evolve.time = t;
                tex.evolve.length = length;
            }
            if let Some(v) = &mut m.volume {
                v.evolve.time = t;
                v.evolve.length = length;
            }
            // moving pictures show the frame of the moment
            for k in super::image_map::MapKind::ALL {
                if let Some(c) = m.maps.slot_mut(k).as_mut().and_then(|s| s.clip.as_mut()) {
                    c.time = t;
                }
            }
        }
    }
}

/// The scene as it is at time `t`.
pub fn scene_at(scene: &Scene, t: f64) -> Scene {
    let mut s = scene.clone();
    apply_keys(&mut s, t);
    apply_time(&mut s, t);
    s
}

// ---------- rendering an animation ----------

/// What to render and where to put it.
#[derive(Clone, Debug)]
pub struct Output {
    pub folder: std::path::PathBuf,
    /// Frames are saved as `<name>_0000.png` and so on.
    pub name: String,
    pub first: u32,
    pub last: u32,
    pub settings: RenderSettings,
    /// Frames already in the folder are kept, not rendered again (to carry on after a stop).
    pub skip_existing: bool,
    /// An animated GIF, at most this wide (0 = no GIF).
    pub gif_width: u32,
    /// An MP4 video made by ffmpeg from the frames.
    pub mp4: bool,
    /// Motion blur: moments averaged per frame (0 = off) and the shutter's share of a frame.
    pub blur: (u32, f64),
}

/// How a running animation render is getting on.
#[derive(Default)]
pub struct Progress {
    /// Frames finished, out of `total`.
    pub done: u32,
    pub total: u32,
    /// The frame being rendered now and its picture as it comes.
    pub frame: u32,
    pub current: Option<Arc<Framebuffer>>,
    /// Seconds the frames rendered so far took (frames kept from before not counted).
    pub seconds: f64,
    pub rendered: u32,
    pub finished: bool,
    /// What went wrong, or notes (no ffmpeg).
    pub messages: Vec<String>,
    /// The files written: the first frame, the GIF and the video.
    pub outputs: Vec<std::path::PathBuf>,
}

pub fn frame_path(out: &Output, f: u32) -> std::path::PathBuf {
    out.folder.join(format!("{}_{f:04}.png", out.name))
}

/// Render a picture with motion blur: `moments` pictures of the scene `make` gives for times
/// spread over the open shutter (from `t` for `shutter` seconds), averaged, so what moves
/// smears along its way. The picture fills in as each moment is added; `fb.cancel` stops it.
pub fn render_blurred(make: &(dyn Fn(f64) -> Scene + Sync), t: f64, shutter: f64, moments: u32, s: RenderSettings, fb: &Framebuffer) {
    let start = std::time::Instant::now();
    let n = moments.max(1);
    // each moment of a path-traced frame takes its share of the samples (with random numbers
    // of its own), so the blur costs no more than a still; the denoiser runs once, at the end
    let share = s.path.map(|p| p.samples.max(1).div_ceil(n));
    let moment = |k: u32| RenderSettings {
        path: s.path.map(|p| super::render::PathSettings { samples: share.unwrap_or(1), time_limit: 0, ..p }),
        pass_offset: s.pass_offset + share.map_or(0, |m| k * m),
        denoise: 0.0,
        keep_noisy: false,
        ..s
    };
    let mut acc = vec![[0f32; 3]; fb.pixels.len()];
    let mut ids = vec![255u8; fb.pixels.len()];
    let mut done = 0u32;
    for k in 0..n {
        if fb.cancel.load(Ordering::Relaxed) {
            break;
        }
        // moments evenly over the shutter, each nudged within its slot so steps don't show
        let tk = t + shutter * (k as f64 + 0.5) / n as f64;
        let sub = Framebuffer::new(fb.width, fb.height);
        let scene = make(tk);
        let stop = AtomicBool::new(false);
        std::thread::scope(|sc| {
            sc.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    if fb.cancel.load(Ordering::Relaxed) {
                        sub.cancel.store(true, Ordering::Relaxed);
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
            });
            super::render::render(&scene, moment(k), &sub);
            stop.store(true, Ordering::Relaxed);
        });
        if fb.cancel.load(Ordering::Relaxed) {
            break;
        }
        done += 1;
        for (i, p) in sub.pixels.iter().enumerate() {
            let v = p.load(Ordering::Relaxed);
            acc[i][0] += ((v >> 16) & 255) as f32;
            acc[i][1] += ((v >> 8) & 255) as f32;
            acc[i][2] += (v & 255) as f32;
            if k == 0 {
                ids[i] = (v >> 24) as u8;
            }
        }
        // the average so far
        for (i, p) in fb.pixels.iter().enumerate() {
            let c = acc[i].map(|x| (x / done as f32).round().clamp(0.0, 255.0) as u32);
            p.store(((ids[i] as u32) << 24) | (c[0] << 16) | (c[1] << 8) | c[2], Ordering::Relaxed);
        }
        fb.stage.store(0, Ordering::Relaxed);
        fb.progress.store((fb.pixels.len() as u64) * done as u64 / n as u64, Ordering::Relaxed);
        fb.rays.fetch_add(sub.rays.load(Ordering::Relaxed), Ordering::Relaxed);
    }
    if done == n {
        // guided by the scene at the middle of the open shutter
        super::render::denoise_frame(&make(t + shutter * 0.5), &s, fb);
    }
    fb.millis.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
    fb.finished.store(true, Ordering::Relaxed);
}

/// Whether ffmpeg can be run (for MP4 videos).
pub fn ffmpeg_available() -> bool {
    let mut c = std::process::Command::new("ffmpeg");
    c.arg("-version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    no_window(&mut c);
    c.status().is_ok_and(|s| s.success())
}

pub fn no_window(c: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let _ = c;
}

/// Render the frames `out` asks for on a background thread. Stop it with `cancel`.
pub fn render_animation(scene: Scene, out: Output, cancel: Arc<AtomicBool>) -> Arc<Mutex<Progress>> {
    let first = out.first.min(out.last);
    let last = out.last.max(out.first);
    let progress = Arc::new(Mutex::new(Progress { total: last - first + 1, frame: first, ..Progress::default() }));
    let p = progress.clone();
    std::thread::spawn(move || {
        let note = |m: String| p.lock().unwrap().messages.push(m);
        if let Err(e) = std::fs::create_dir_all(&out.folder) {
            note(format!("Could not make the folder {}: {e}", out.folder.display()));
            p.lock().unwrap().finished = true;
            return;
        }
        let fps = scene.animation.fps.max(1.0);
        let mut gif = None;
        if out.gif_width > 0 {
            let path = out.folder.join(format!("{}.gif", out.name));
            match std::fs::File::create(&path) {
                Ok(f) => {
                    let mut enc = image::codecs::gif::GifEncoder::new_with_speed(std::io::BufWriter::new(f), 10);
                    let _ = enc.set_repeat(image::codecs::gif::Repeat::Infinite);
                    gif = Some((enc, path));
                }
                Err(e) => note(format!("Could not write the GIF {}: {e}", path.display())),
            }
        }
        let mut wrote_all = true;
        // every frame takes all its samples, with the same random numbers per pixel, so what
        // stands still doesn't flicker from frame to frame (no time limit, which would cut
        // frames short by different amounts)
        let settings = RenderSettings { path: out.settings.path.map(|p| super::render::PathSettings { time_limit: 0, ..p }), keep_noisy: false, ..out.settings };
        for f in first..=last {
            if cancel.load(Ordering::Relaxed) {
                wrote_all = false;
                break;
            }
            let path = frame_path(&out, f);
            let kept = if out.skip_existing { image::open(&path).ok().map(|i| i.to_rgba8()) } else { None };
            let rgba = match kept {
                Some(img) if img.width() == out.settings.width && img.height() == out.settings.height => img,
                _ => {
                    let fb = Arc::new(Framebuffer::new(out.settings.width, out.settings.height));
                    {
                        let mut g = p.lock().unwrap();
                        g.frame = f;
                        g.current = Some(fb.clone());
                    }
                    // a stop also stops the frame being rendered
                    let (watch, done) = (cancel.clone(), Arc::new(AtomicBool::new(false)));
                    let (fbw, donew) = (fb.clone(), done.clone());
                    let watcher = std::thread::spawn(move || {
                        while !donew.load(Ordering::Relaxed) {
                            if watch.load(Ordering::Relaxed) {
                                fbw.cancel.store(true, Ordering::Relaxed);
                                return;
                            }
                            // woken at once when the frame is done (see below)
                            std::thread::park_timeout(std::time::Duration::from_millis(50));
                        }
                    });
                    let t0 = std::time::Instant::now();
                    if out.blur.0 > 0 {
                        let t = f as f64 / fps;
                        render_blurred(&|tt| scene_at(&scene, tt), t, out.blur.1 / fps, out.blur.0, settings, &fb);
                    } else {
                        super::render::render(&scene_at(&scene, f as f64 / fps), settings, &fb);
                    }
                    done.store(true, Ordering::Relaxed);
                    watcher.thread().unpark();
                    let _ = watcher.join();
                    if cancel.load(Ordering::Relaxed) {
                        wrote_all = false;
                        break;
                    }
                    let img = image::RgbaImage::from_raw(fb.width, fb.height, fb.to_rgba8()).unwrap_or_default();
                    if let Err(e) = img.save(&path) {
                        note(format!("Could not save {}: {e}", path.display()));
                        wrote_all = false;
                        break;
                    }
                    let mut g = p.lock().unwrap();
                    g.seconds += t0.elapsed().as_secs_f64();
                    g.rendered += 1;
                    img
                }
            };
            if let Some((enc, _)) = gif.as_mut() {
                let small = if rgba.width() > out.gif_width {
                    let h = (rgba.height() as f64 * out.gif_width as f64 / rgba.width() as f64).round().max(1.0) as u32;
                    image::imageops::resize(&rgba, out.gif_width, h, image::imageops::FilterType::Triangle)
                } else {
                    rgba.clone()
                };
                let delay = image::Delay::from_numer_denom_ms(1000, fps.round().max(1.0) as u32);
                if let Err(e) = enc.encode_frame(image::Frame::from_parts(small, 0, 0, delay)) {
                    note(format!("Could not add frame {f} to the GIF: {e}"));
                    gif = None;
                }
            }
            let mut g = p.lock().unwrap();
            g.done += 1;
            if f == first {
                g.outputs.push(path);
            }
        }
        if let Some((enc, path)) = gif {
            drop(enc);
            p.lock().unwrap().outputs.push(path);
        }
        if out.mp4 && wrote_all {
            let video = out.folder.join(format!("{}.mp4", out.name));
            let mut c = std::process::Command::new("ffmpeg");
            c.args(["-y", "-loglevel", "error", "-framerate", &format!("{fps}"), "-start_number", &first.to_string(), "-i"])
                .arg(out.folder.join(format!("{}_%04d.png", out.name)))
                .args(["-frames:v", &(last - first + 1).to_string(), "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"])
                .arg(&video)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped());
            no_window(&mut c);
            match c.output() {
                Ok(o) if o.status.success() => p.lock().unwrap().outputs.push(video),
                Ok(o) => note(format!("ffmpeg could not make the video: {}", String::from_utf8_lossy(&o.stderr).trim())),
                Err(_) => note("No video: ffmpeg was not found. Install ffmpeg to make MP4 videos; the frames and the GIF are saved.".into()),
            }
        }
        let mut g = p.lock().unwrap();
        g.current = None;
        g.finished = true;
    });
    progress
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::math::v3;

    fn tr(x: f64) -> Transform {
        Transform { position: v3(x, 0.0, 0.0), ..Transform::default() }
    }

    /// A scene's tracks play at every moment: a picture offset keyed a whole tile over two
    /// seconds scrolls evenly and lands where the pattern started (a seamless loop).
    #[test]
    fn tracks_play_in_the_scene() {
        use crate::engine::scene::{Material, Shape};
        use crate::engine::track::{keys_mut, Prop, Values};
        let mut o = Object::new("grid", Shape::Plane).with_material(Material::default());
        set_key(keys_mut(&mut o, Prop::MapOffset), 0.0, Values(vec![0.0, 0.0]));
        set_key(keys_mut(&mut o, Prop::MapOffset), 2.0, Values(vec![0.0, -1.0]));
        o.tracks[0].keys[0].linear = true;
        let s = Scene { camera: Default::default(), sky: Default::default(), objects: vec![o], max_depth: 2, animation: Animation::default() };
        let off = |t: f64| scene_at(&s, t).objects[0].material.maps.offset.1;
        assert!((off(0.5) + 0.25).abs() < 1e-9);
        assert!((off(2.0).rem_euclid(1.0) - off(0.0).rem_euclid(1.0)).abs() < 1e-9);
    }

    #[test]
    fn keys_are_hit_exactly_and_held_outside() {
        let mut k = Vec::new();
        set_key(&mut k, 1.0, tr(0.0));
        set_key(&mut k, 3.0, tr(10.0));
        set_key(&mut k, 2.0, tr(4.0));
        assert_eq!(k.iter().map(|k| k.time).collect::<Vec<_>>(), vec![1.0, 2.0, 3.0]);
        for (t, x) in [(0.0, 0.0), (1.0, 0.0), (2.0, 4.0), (3.0, 10.0), (9.0, 10.0)] {
            assert!((sample(&k, t).unwrap().position.x - x).abs() < 1e-9, "at {t}");
        }
        // smooth: eases out of the first key, passes between the keys
        let early = sample(&k, 1.1).unwrap().position.x;
        assert!(early > 0.0 && early < 0.4, "{early}");
        let mid = sample(&k, 2.5).unwrap().position.x;
        assert!(mid > 4.0 && mid < 10.0);
        // linear: halfway is half
        k[0].linear = true;
        assert!((sample(&k, 1.5).unwrap().position.x - 2.0).abs() < 1e-9);
        // a key at the same time replaces the old one
        set_key(&mut k, 2.0, tr(5.0));
        assert_eq!(k.len(), 3);
        assert!((sample(&k, 2.0).unwrap().position.x - 5.0).abs() < 1e-9);
        assert!(remove_key(&mut k, 2.0));
        assert_eq!(k.len(), 2);
        move_key(&mut k, 3.0, 0.5);
        assert_eq!(k[0].time, 0.5);
    }

    #[test]
    fn angles_turn_the_short_way() {
        let mut k = Vec::new();
        set_key(&mut k, 0.0, SunPose { azimuth: 350.0, elevation: 10.0 });
        set_key(&mut k, 1.0, SunPose { azimuth: 10.0, elevation: 20.0 });
        assert!((k[1].value.azimuth - 370.0).abs() < 1e-9);
        let mid = sample(&k, 0.5).unwrap();
        assert!((mid.azimuth - 360.0).abs() < 1e-9 && (mid.elevation - 15.0).abs() < 1e-9);
    }

    #[test]
    fn the_scene_moves_with_its_keys_and_time() {
        let mut s = crate::engine::presets::default_scene();
        let before = s.clone();
        set_key(&mut s.objects[0].keys, 0.0, tr(0.0));
        set_key(&mut s.objects[0].keys, 2.0, tr(8.0));
        set_key(&mut s.animation.camera, 0.0, CameraPose::of(&s.camera));
        let mut moved = s.camera.clone();
        moved.position.y += 6.0;
        set_key(&mut s.animation.camera, 2.0, CameraPose::of(&moved));
        s.animation.wind = 5.0;
        let at = scene_at(&s, 2.0);
        assert!((at.objects[0].transform.position.x - 8.0).abs() < 1e-9);
        assert!((at.camera.position.y - moved.position.y).abs() < 1e-9);
        assert!(at.sky.cloud_offset != before.sky.cloud_offset);
        // time 0 with no wind and no keys is the scene itself
        let still = scene_at(&before, 0.0);
        assert_eq!(still.camera.position, before.camera.position);
        assert_eq!(still.sky.cloud_offset, before.sky.cloud_offset);
    }

    #[test]
    fn waves_roll_on_over_time() {
        let mut w = crate::engine::waves::Waves::default();
        let h0 = w.field().height(3.0, 4.0);
        w.time = 0.0;
        assert_eq!(w.field().height(3.0, 4.0), h0);
        w.time = 1.3;
        assert!((w.field().height(3.0, 4.0) - h0).abs() > 1e-6);
    }

    #[test]
    fn an_animation_renders_to_frames_and_a_gif() {
        let mut s = crate::engine::presets::default_scene();
        s.animation.fps = 10.0;
        s.animation.length = 0.2;
        let first = s.objects[0].transform.clone();
        set_key(&mut s.objects[0].keys, 0.0, first);
        let dir = std::env::temp_dir().join(format!("vf-anim-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = Output {
            folder: dir.clone(),
            name: "shot".into(),
            first: 0,
            last: 2,
            settings: RenderSettings { width: 48, height: 30, antialias: false, ..RenderSettings::default() },
            skip_existing: true,
            gif_width: 32,
            mp4: false,
            blur: (0, 0.5),
        };
        let p = render_animation(s.clone(), out.clone(), Arc::new(AtomicBool::new(false)));
        let start = std::time::Instant::now();
        while !p.lock().unwrap().finished {
            assert!(start.elapsed().as_secs() < 120, "the render did not finish");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let g = p.lock().unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        assert_eq!((g.done, g.total, g.rendered), (3, 3, 3));
        for f in 0..3 {
            let img = image::open(frame_path(&out, f)).unwrap();
            assert_eq!((img.width(), img.height()), (48, 30));
        }
        let gif = dir.join("shot.gif");
        assert!(g.outputs.contains(&gif));
        let frames = image::AnimationDecoder::into_frames(image::codecs::gif::GifDecoder::new(std::io::BufReader::new(std::fs::File::open(&gif).unwrap())).unwrap());
        assert_eq!(frames.count(), 3);
        drop(g);
        // carrying on keeps the frames already there
        let p = render_animation(s, out, Arc::new(AtomicBool::new(false)));
        while !p.lock().unwrap().finished {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(p.lock().unwrap().rendered, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn riders_follow_their_path_and_keep_their_own_keys() {
        use crate::engine::path::PathPoint;
        let mut s = crate::engine::presets::default_scene();
        s.animation.length = 4.0;
        let mut p = MotionPath { id: 7, ..MotionPath::default() };
        p.points = vec![PathPoint::new(v3(0.0, 1.0, 0.0)), PathPoint::new(v3(40.0, 1.0, 0.0))];
        s.animation.paths.push(p);
        let f = Follow { path: 7, start: 0.0, end: 4.0, ease: false, facing: Facing::Turn, look_at: None, speed: None };
        let a = s.animation.clone();
        s.objects[0].keys.clear();
        s.objects[0].transform.rotation = v3(0.0, 0.0, 0.0);
        attach_object(&a, &mut s.objects[0], f.clone());
        // halfway along the 40 long line at 2 s
        let at = object_pose(&s.animation, &s.objects[0], 2.0).unwrap();
        assert!((at.position - v3(20.0, 1.0, 0.0)).length() < 1e-6, "{:?}", at.position);
        // it kept the turn it had (facing +z), whatever way the path runs
        assert!((Mat3::euler_deg(at.rotation).mul_vec(Vec3::Z) - Vec3::Z).length() < 1e-9);
        // a key made from a nudge and a spin at 2 s: the path still carries it
        let mut now = at.clone();
        now.position.y += 3.0;
        now.rotation.y += 30.0;
        let k = object_key_value(&s.animation, &s.objects[0], 2.0, &now);
        set_key(&mut s.objects[0].keys, 2.0, k);
        let back = object_pose(&s.animation, &s.objects[0], 2.0).unwrap();
        assert!((back.position - now.position).length() < 1e-6);
        assert!((Mat3::euler_deg(back.rotation).mul_vec(Vec3::Z) - Mat3::euler_deg(now.rotation).mul_vec(Vec3::Z)).length() < 1e-9);
        // taken off the path, it is where it was at its keys
        let mut o = s.objects[0].clone();
        detach_object(&s.animation, &mut o);
        assert!(o.follow.is_none());
        assert!((sample(&o.keys, 2.0).unwrap().position - now.position).length() < 1e-6);
        // the camera rides too, and can look at an object
        let name = s.objects[0].name.clone();
        attach_camera(&mut s, Follow { look_at: Some(name), ..f });
        let c = camera_pose(&s, 1.0).unwrap();
        assert!((c.position.x - 10.0).abs() < 1e-6);
        let mut cam = s.camera.clone();
        c.put(&mut cam);
        let target = object_pose(&s.animation, &s.objects[0], 1.0).unwrap().position;
        assert!((cam.forward() - (target - cam.position).normalized()).length() < 1e-9);
        let before = camera_pose(&s, 3.0).unwrap();
        detach_camera(&mut s);
        assert!(s.animation.camera_follow.is_none());
        assert!((sample(&s.animation.camera, 0.0).unwrap().position - camera_pose(&s, 0.0).unwrap().position).length() < 1e-9);
        let _ = before;
    }

    #[test]
    fn motion_blur_smears_what_moves() {
        use crate::engine::scene::{Object, Shape};
        // a white ball crossing a dark sky from left to right in a second
        let mut s = Scene { camera: Default::default(), sky: crate::engine::sky::Sky { atmosphere: false, flat_color: Vec3::ZERO, ..Default::default() }, objects: Vec::new(), max_depth: 1, animation: Default::default() };
        s.camera.position = v3(0.0, 0.0, -20.0);
        s.camera.rotation = Vec3::ZERO;
        let mut ball = Object::new("Ball", Shape::Sphere).scaled(Vec3::splat(1.5));
        ball.material.glow = 1.0;
        ball.material.glow_color = Vec3::ONE;
        set_key(&mut ball.keys, 0.0, Transform { position: v3(-6.0, 0.0, 0.0), ..ball.transform.clone() });
        set_key(&mut ball.keys, 1.0, Transform { position: v3(6.0, 0.0, 0.0), ..ball.transform.clone() });
        ball.keys[0].linear = true;
        s.objects.push(ball);
        let settings = RenderSettings { width: 80, height: 40, antialias: false, ..RenderSettings::default() };
        let row = |fb: &Framebuffer| -> Vec<u32> { (0..80).map(|x| fb.get(x, 20) & 255).collect() };
        let sharp = Framebuffer::new(80, 40);
        super::super::render::render(&scene_at(&s, 0.5), settings, &sharp);
        let blurred = Framebuffer::new(80, 40);
        render_blurred(&|t| scene_at(&s, t), 0.25, 0.5, 8, settings, &blurred);
        assert!(blurred.finished.load(Ordering::Relaxed));
        let lit = |r: &[u32]| r.iter().filter(|&&v| v > 20).count();
        // the smear covers more of the row than the sharp ball, and is dimmer at its brightest
        let (a, b) = (row(&sharp), row(&blurred));
        assert!(lit(&b) > lit(&a) + 8, "sharp {} blurred {}", lit(&a), lit(&b));
        assert!(b.iter().max() <= a.iter().max());
        // one moment is just the picture at the middle of the shutter
        let one = Framebuffer::new(80, 40);
        render_blurred(&|t| scene_at(&s, t), 0.25, 0.5, 1, settings, &one);
        assert_eq!(row(&one), a);
    }

    #[test]
    fn path_traced_frames_keep_still_parts_still_and_blur_shares_the_samples() {
        use crate::engine::render::PathSettings;
        use crate::engine::scene::{Object, Shape};
        // a ball crossing above a sunlit floor
        let mut s = Scene { camera: Default::default(), sky: Default::default(), objects: Vec::new(), max_depth: 4, animation: Default::default() };
        s.camera.position = v3(0.0, 4.0, -20.0);
        s.camera.look_at(v3(0.0, 0.0, 0.0));
        s.objects.push(Object::new("Floor", Shape::Plane).at(v3(0.0, -2.0, 0.0)));
        let mut ball = Object::new("Ball", Shape::Sphere).scaled(Vec3::splat(2.0));
        set_key(&mut ball.keys, 0.0, Transform { position: v3(-6.0, 0.0, 0.0), ..ball.transform.clone() });
        set_key(&mut ball.keys, 1.0, Transform { position: v3(6.0, 0.0, 0.0), ..ball.transform.clone() });
        s.objects.push(ball);
        let (w, h) = (64u32, 40u32);
        let settings = RenderSettings { width: w, height: h, path: Some(PathSettings { samples: 8, ..PathSettings::default() }), ..RenderSettings::default() };
        let frame = |t: f64| {
            let fb = Framebuffer::new(w, h);
            super::super::render::render(&scene_at(&s, t), settings, &fb);
            fb
        };
        let (a, b) = (frame(0.1), frame(0.9));
        // the floor in the bottom corners, far from the ball and its shadow: the same noise in
        // both frames (only the few paths that bounce off the ball differ)
        let corners: Vec<(u32, u32)> = (h - 8..h).flat_map(|y| (0..10).chain(w - 10..w).map(move |x| (x, y))).collect();
        let same = corners.iter().filter(|&&(x, y)| a.get(x, y) == b.get(x, y)).count();
        assert!(same * 10 >= corners.len() * 9, "{same} of {} corner pixels unchanged", corners.len());
        // motion blur over 4 moments takes the 8 samples in 4 shares of 2, not 4 x 8
        let blurred = Framebuffer::new(w, h);
        render_blurred(&|t| scene_at(&s, t), 0.4, 0.2, 4, settings, &blurred);
        let rays = |fb: &Framebuffer| fb.rays.load(Ordering::Relaxed);
        assert!(rays(&blurred) <= rays(&a) * 11 / 10, "blurred {} still {}", rays(&blurred), rays(&a));
        // each moment draws its own random numbers: the blurred floor isn't just one moment's
        let one = Framebuffer::new(w, h);
        render_blurred(&|t| scene_at(&s, t), 0.4, 0.2, 1, RenderSettings { path: Some(PathSettings { samples: 2, ..PathSettings::default() }), ..settings }, &one);
        assert!(corners.iter().any(|&(x, y)| blurred.get(x, y) != one.get(x, y)));
    }

    #[test]
    fn old_scenes_open_without_animation() {
        let s = crate::engine::presets::default_scene();
        let mut v = serde_json::to_value(&s).unwrap();
        v.as_object_mut().unwrap().remove("animation");
        for o in v["objects"].as_array_mut().unwrap() {
            o.as_object_mut().unwrap().remove("keys");
        }
        let back: Scene = serde_json::from_value(v).unwrap();
        assert_eq!(back.animation, Animation::default());
        assert!(back.objects.iter().all(|o| o.keys.is_empty()));
    }
}
