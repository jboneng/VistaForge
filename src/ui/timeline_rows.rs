//! What the detached timeline window shows and edits: a row for every animated object, the
//! camera and the sky, each opening into a row per animated value, and the key operations
//! the window needs on any of them (move, delete, smooth or straight, copy and paste, and
//! reading and changing the numbers a key holds, for the curves).

use super::StudioApp;
use crate::engine::animation::{self as anim, CameraPose, Channels, Key, SunPose};
use crate::engine::scene::{Scene, Transform};
use crate::engine::track::{self, Prop, SkyProp, Values};

/// What a row belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Owner {
    Object(usize),
    Camera,
    Sky,
}

/// Which keys of its owner a row shows: all of them (the owner's own row), or one track.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    All,
    /// An object's place, turn and size (or the camera's keys).
    Place,
    Prop(Prop),
    SunPlace,
    Sky(SkyProp),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Row {
    pub owner: Owner,
    pub part: Part,
}

impl Row {
    pub fn new(owner: Owner, part: Part) -> Row {
        Row { owner, part }
    }
    /// A row that holds a single track (not an owner's row of everything).
    pub fn is_leaf(self) -> bool {
        self.part != Part::All || self.owner == Owner::Camera
    }
    /// The owner's single track when the row is the camera's (the camera has only one).
    fn leaf(self) -> Row {
        if self.owner == Owner::Camera { Row::new(Owner::Camera, Part::Place) } else { self }
    }
}

/// A key taken from a track, as it was, for copy and paste.
#[derive(Clone, Debug)]
pub enum ClipKey {
    Transform(Key<Transform>),
    Camera(Key<CameraPose>),
    Sun(Key<SunPose>),
    Values(Key<Values>),
}

impl ClipKey {
    pub fn time(&self) -> f64 {
        match self {
            ClipKey::Transform(k) => k.time,
            ClipKey::Camera(k) => k.time,
            ClipKey::Sun(k) => k.time,
            ClipKey::Values(k) => k.time,
        }
    }
}

/// The kinds of value a track can hold, and how they go to and from the clipboard.
pub trait Keyed: Channels {
    fn to_clip(k: Key<Self>) -> ClipKey;
    fn from_clip(c: &ClipKey) -> Option<Key<Self>>;
}

impl Keyed for Transform {
    fn to_clip(k: Key<Self>) -> ClipKey {
        ClipKey::Transform(k)
    }
    fn from_clip(c: &ClipKey) -> Option<Key<Self>> {
        if let ClipKey::Transform(k) = c { Some(k.clone()) } else { None }
    }
}
impl Keyed for CameraPose {
    fn to_clip(k: Key<Self>) -> ClipKey {
        ClipKey::Camera(k)
    }
    fn from_clip(c: &ClipKey) -> Option<Key<Self>> {
        if let ClipKey::Camera(k) = c { Some(k.clone()) } else { None }
    }
}
impl Keyed for SunPose {
    fn to_clip(k: Key<Self>) -> ClipKey {
        ClipKey::Sun(k)
    }
    fn from_clip(c: &ClipKey) -> Option<Key<Self>> {
        if let ClipKey::Sun(k) = c { Some(k.clone()) } else { None }
    }
}
impl Keyed for Values {
    fn to_clip(k: Key<Self>) -> ClipKey {
        ClipKey::Values(k)
    }
    fn from_clip(c: &ClipKey) -> Option<Key<Self>> {
        // a value pasted onto a track of a different width would not fit it
        if let ClipKey::Values(k) = c { Some(k.clone()) } else { None }
    }
}

/// Keys closer together than this (seconds) are the same key.
const SAME: f64 = 1e-4;

/// What the window does to one track, whatever it holds.
pub trait Track {
    fn times(&self) -> Vec<(f64, bool)>;
    fn remove(&mut self, t: f64);
    fn shift(&mut self, from: f64, to: f64);
    fn set_linear(&mut self, t: f64, linear: bool);
    fn copy(&self, t: f64) -> Option<ClipKey>;
    /// Put a copied key at `t` (replacing one there). False when it is the wrong kind.
    fn paste(&mut self, c: &ClipKey, t: f64) -> bool;
    /// How many numbers each key holds.
    fn width(&self) -> usize;
    /// The numbers of the key at `t`.
    fn values(&self, t: f64) -> Option<Vec<f64>>;
    fn set_value(&mut self, t: f64, ch: usize, v: f64);
    /// The numbers between the keys, as they render.
    fn sample(&self, t: f64) -> Option<Vec<f64>>;
}

impl<T: Keyed> Track for Vec<Key<T>> {
    fn times(&self) -> Vec<(f64, bool)> {
        self.iter().map(|k| (k.time, k.linear)).collect()
    }
    fn remove(&mut self, t: f64) {
        anim::remove_key(self, t);
    }
    fn shift(&mut self, from: f64, to: f64) {
        anim::move_key(self, from, to);
    }
    fn set_linear(&mut self, t: f64, linear: bool) {
        for k in self.iter_mut().filter(|k| (k.time - t).abs() < SAME) {
            k.linear = linear;
        }
    }
    fn copy(&self, t: f64) -> Option<ClipKey> {
        self.iter().find(|k| (k.time - t).abs() < SAME).cloned().map(T::to_clip)
    }
    fn paste(&mut self, c: &ClipKey, t: f64) -> bool {
        let Some(mut k) = T::from_clip(c) else { return false };
        if let Some(first) = self.first() {
            if first.value.read().len() != k.value.read().len() {
                return false;
            }
        }
        k.time = t.max(0.0);
        self.retain(|q| (q.time - k.time).abs() >= SAME);
        let at = self.iter().position(|q| q.time > k.time).unwrap_or(self.len());
        self.insert(at, k);
        true
    }
    fn width(&self) -> usize {
        self.first().map_or(0, |k| k.value.read().len())
    }
    fn values(&self, t: f64) -> Option<Vec<f64>> {
        self.iter().find(|k| (k.time - t).abs() < SAME).map(|k| k.value.read())
    }
    fn set_value(&mut self, t: f64, ch: usize, v: f64) {
        if let Some(k) = self.iter_mut().find(|k| (k.time - t).abs() < SAME) {
            let mut n = k.value.read();
            if ch < n.len() && v.is_finite() {
                n[ch] = v;
                k.value.write(&n);
            }
        }
    }
    fn sample(&self, t: f64) -> Option<Vec<f64>> {
        anim::sample(self, t).map(|v| v.read())
    }
}

/// The names of the numbers a track holds, for the curves.
pub fn channel_names(row: Row, width: usize) -> Vec<String> {
    let xyz = |what: &str| ["x", "y", "z"].iter().map(|a| format!("{what} {a}")).collect::<Vec<_>>();
    match (row.owner, row.part) {
        (Owner::Object(_), Part::Place) => [xyz("Place"), xyz("Turn"), xyz("Size")].concat(),
        (Owner::Camera, _) => [xyz("Place"), vec!["Pitch".into(), "Heading".into(), "Bank".into(), "Field of view".into(), "Focus".into()]].concat(),
        (Owner::Sky, Part::SunPlace) => vec!["Sun azimuth".into(), "Sun elevation".into()],
        _ => match width {
            3 => ["red", "green", "blue"].iter().map(|s| s.to_string()).collect(),
            2 => ["x", "y"].iter().map(|s| s.to_string()).collect(),
            _ => vec!["value".into()],
        },
    }
}

impl Scene {
    /// The single tracks under a row: itself for a track's row, every track of its owner for
    /// an owner's row.
    pub(super) fn leaves(&self, row: Row) -> Vec<Row> {
        if row.is_leaf() {
            return vec![row.leaf()];
        }
        match row.owner {
            Owner::Object(i) => {
                let Some(o) = self.objects.get(i) else { return Vec::new() };
                let mut v = Vec::new();
                if !o.keys.is_empty() {
                    v.push(Row::new(row.owner, Part::Place));
                }
                v.extend(o.tracks.iter().filter(|t| !t.keys.is_empty()).map(|t| Row::new(row.owner, Part::Prop(t.prop))));
                v
            }
            Owner::Camera => vec![Row::new(Owner::Camera, Part::Place)],
            Owner::Sky => {
                let a = &self.animation;
                let mut v = Vec::new();
                if !a.sun.is_empty() {
                    v.push(Row::new(Owner::Sky, Part::SunPlace));
                }
                v.extend(SkyProp::ALL.into_iter().filter(|p| track::sky_keys_of(&a.sky, *p).is_some_and(|k| !k.is_empty())).map(|p| Row::new(Owner::Sky, Part::Sky(p))));
                v
            }
        }
    }

    /// Read a single track.
    pub(super) fn track(&self, leaf: Row) -> Option<&dyn Track> {
        match (leaf.owner, leaf.part) {
            (Owner::Object(i), Part::Place) => self.objects.get(i).map(|o| &o.keys as &dyn Track),
            (Owner::Object(i), Part::Prop(p)) => self.objects.get(i).and_then(|o| track::keys_of(o, p)).map(|k| k as &dyn Track),
            (Owner::Camera, _) => Some(&self.animation.camera),
            (Owner::Sky, Part::SunPlace) => Some(&self.animation.sun),
            (Owner::Sky, Part::Sky(p)) => track::sky_keys_of(&self.animation.sky, p).map(|k| k as &dyn Track),
            _ => None,
        }
    }

    /// Change a single track. Nothing else is updated: call `after_key_edit` once the edits
    /// are done.
    pub(super) fn edit_track<R>(&mut self, leaf: Row, f: impl FnOnce(&mut dyn Track) -> R) -> Option<R> {
        let r = match (leaf.owner, leaf.part) {
            (Owner::Object(i), Part::Place) => self.objects.get_mut(i).map(|o| f(&mut o.keys)),
            (Owner::Object(i), Part::Prop(p)) => self.objects.get_mut(i).map(|o| {
                let r = f(track::keys_mut(o, p));
                track::tidy(o);
                r
            }),
            (Owner::Camera, _) => Some(f(&mut self.animation.camera)),
            (Owner::Sky, Part::SunPlace) => Some(f(&mut self.animation.sun)),
            (Owner::Sky, Part::Sky(p)) => {
                let a = &mut self.animation;
                let r = f(track::sky_keys_mut(&mut a.sky, p));
                a.sky.retain(|t| !t.keys.is_empty());
                Some(r)
            }
            _ => None,
        };
        r
    }

    /// The key times of a row (for an owner's row: every time any of its tracks has a key;
    /// straight when all keys there are).
    pub(super) fn row_keys(&self, row: Row) -> Vec<(f64, bool)> {
        let mut all: Vec<(f64, bool)> = self.leaves(row).into_iter().filter_map(|l| self.track(l)).flat_map(|t| t.times()).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<(f64, bool)> = Vec::new();
        for (t, lin) in all {
            match out.last_mut() {
                Some(last) if (last.0 - t).abs() < SAME => last.1 &= lin,
                _ => out.push((t, lin)),
            }
        }
        out
    }

    /// The single tracks and times a set of selected keys stands for: a key on an owner's
    /// row is every key of its tracks at that time. Each once.
    pub(super) fn expand_keys(&self, keys: &[(Row, f64)]) -> Vec<(Row, f64)> {
        let mut out: Vec<(Row, f64)> = Vec::new();
        for &(row, t) in keys {
            for leaf in self.leaves(row) {
                let has = self.track(leaf).is_some_and(|tr| tr.times().iter().any(|k| (k.0 - t).abs() < SAME));
                if has && !out.iter().any(|(r, q)| *r == leaf && (q - t).abs() < SAME) {
                    out.push((leaf, t));
                }
            }
        }
        out
    }

    /// Move keys by `dt` seconds (each track's keys moved in the order that keeps them from
    /// running into each other).
    pub(super) fn move_keys_by(&mut self, keys: &[(Row, f64)], dt: f64) {
        if dt.abs() < 1e-9 {
            return;
        }
        let mut leaf_keys = self.expand_keys(keys);
        leaf_keys.sort_by(|a, b| if dt > 0.0 { b.1.total_cmp(&a.1) } else { a.1.total_cmp(&b.1) });
        for (leaf, t) in leaf_keys {
            self.edit_track(leaf, |tr| tr.shift(t, (t + dt).max(0.0)));
        }

    }

    pub(super) fn delete_keys_at(&mut self, keys: &[(Row, f64)]) {
        for (leaf, t) in self.expand_keys(keys) {
            self.edit_track(leaf, |tr| tr.remove(t));
        }

    }

    pub(super) fn set_keys_linear_at(&mut self, keys: &[(Row, f64)], linear: bool) {
        for (leaf, t) in self.expand_keys(keys) {
            self.edit_track(leaf, |tr| tr.set_linear(t, linear));
        }

    }

    /// The keys, ready to paste: their tracks and copies.
    pub(super) fn copy_keys(&self, keys: &[(Row, f64)]) -> Vec<(Row, ClipKey)> {
        self.expand_keys(keys).into_iter().filter_map(|(leaf, t)| self.track(leaf).and_then(|tr| tr.copy(t)).map(|c| (leaf, c))).collect()
    }

    /// Paste copied keys with the first at time `at`, keeping their spacing. With `onto`, keys
    /// that all came from one object go to that object instead (the same values on another).
    /// Returns how many keys were placed.
    pub(super) fn paste_keys_at(&mut self, clip: &[(Row, ClipKey)], at: f64, onto: Option<Owner>) -> usize {
        let Some(first) = clip.iter().map(|c| c.1.time()).min_by(|a, b| a.total_cmp(b)) else { return 0 };
        let one_owner = clip.iter().all(|c| c.0.owner == clip[0].0.owner);
        let mut placed = 0;
        for (leaf, c) in clip {
            let owner = match onto {
                Some(o @ Owner::Object(_)) if one_owner && matches!(leaf.owner, Owner::Object(_)) => o,
                _ => leaf.owner,
            };
            let target = Row::new(owner, leaf.part);
            let t = at + (c.time() - first);
            if self.edit_track(target, |tr| tr.paste(c, t)).unwrap_or(false) {
                placed += 1;
            }
        }
        placed
    }

    /// The name of a row, as the list shows it.
    pub(super) fn row_name(&self, row: Row) -> String {
        match (row.owner, row.part) {
            (Owner::Object(i), Part::All) => self.objects.get(i).map_or_else(|| "?".into(), |o| o.name.clone()),
            (Owner::Camera, _) => "Camera".into(),
            (Owner::Sky, Part::All) => "Sky".into(),
            (_, Part::Place) => "Place, turn and size".into(),
            (_, Part::Prop(p)) => p.label().into(),
            (_, Part::SunPlace) => "Sun position".into(),
            (_, Part::Sky(p)) => p.label().into(),

        }
    }

    /// The owners that have keys, in list order: every object with keys, then the camera,
    /// then the sky.
    pub(super) fn animated_owners(&self) -> Vec<Owner> {
        let mut v: Vec<Owner> = self.objects.iter().enumerate().filter(|(_, o)| !o.keys.is_empty() || o.tracks.iter().any(|t| !t.keys.is_empty())).map(|(i, _)| Owner::Object(i)).collect();
        if !self.animation.camera.is_empty() {
            v.push(Owner::Camera);
        }
        let a = &self.animation;
        if !a.sun.is_empty() || a.sky.iter().any(|t| !t.keys.is_empty()) {
            v.push(Owner::Sky);
        }
        v
    }
}


impl StudioApp {
    /// After keys were changed: the scene shows the current moment again, and the change is
    /// one step to undo.
    pub(super) fn after_key_edit(&mut self) {
        let t = self.anim.time;
        self.set_time(t);
        self.changed();
    }

    pub(super) fn move_keys(&mut self, keys: &[(Row, f64)], dt: f64) {
        if dt.abs() > 1e-9 {
            self.scene.move_keys_by(keys, dt);
            self.after_key_edit();
        }
    }

    pub(super) fn delete_keys(&mut self, keys: &[(Row, f64)]) {
        self.scene.delete_keys_at(keys);
        self.after_key_edit();
    }

    pub(super) fn set_keys_linear(&mut self, keys: &[(Row, f64)], linear: bool) {
        self.scene.set_keys_linear_at(keys, linear);
        self.after_key_edit();
    }

    /// Paste copied keys at time `at` (see `Scene::paste_keys_at`); how many were placed.
    pub(super) fn paste_keys(&mut self, clip: &[(Row, ClipKey)], at: f64, onto: Option<Owner>) -> usize {
        let n = self.scene.paste_keys_at(clip, at, onto);
        if n > 0 {
            self.after_key_edit();
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    /// A scene with two balls: the first keyed in place at 1 and 2 s and in glow at 1 s, the
    /// second not keyed.
    fn scene() -> Scene {
        use crate::engine::math::v3;
        use crate::engine::scene::{Object, Shape};
        let mut s = crate::engine::presets::default_scene();
        s.objects.clear();
        let mut a = Object::new("A", Shape::Sphere);
        for t in [1.0, 2.0] {
            anim::set_key(&mut a.keys, t, Transform { position: v3(t, 0.0, 0.0), ..Transform::default() });
        }
        anim::set_key(track::keys_mut(&mut a, Prop::Glow), 1.0, Values(vec![0.5]));
        s.objects.push(a);
        s.objects.push(Object::new("B", Shape::Sphere));
        s
    }

    fn times(s: &Scene, row: Row) -> Vec<f64> {
        s.row_keys(row).into_iter().map(|k| k.0).collect()
    }

    #[test]
    fn keys_moved_by_their_own_spacing_are_all_kept() {
        let mut s = scene();
        let place = Row::new(Owner::Object(0), Part::Place);
        s.move_keys_by(&[(place, 1.0), (place, 2.0)], 1.0);
        assert_eq!(times(&s, place), vec![2.0, 3.0]);
        s.move_keys_by(&[(place, 2.0), (place, 3.0)], -1.0);
        assert_eq!(times(&s, place), vec![1.0, 2.0]);
        // the value went with the key
        assert_eq!(s.objects[0].keys[0].value.position.x, 1.0);
    }

    #[test]
    fn a_key_on_an_objects_own_row_stands_for_every_track_there() {
        let mut s = scene();
        let all = Row::new(Owner::Object(0), Part::All);
        let glow = Row::new(Owner::Object(0), Part::Prop(Prop::Glow));
        assert_eq!(times(&s, all), vec![1.0, 2.0]);
        // picked on the object's row and on the glow row: each key moves once
        s.move_keys_by(&[(all, 1.0), (glow, 1.0)], 0.5);
        assert_eq!(times(&s, Row::new(Owner::Object(0), Part::Place)), vec![1.5, 2.0]);
        assert_eq!(times(&s, glow), vec![1.5]);
        // deleting on the object's row clears every track there; an empty track goes
        s.delete_keys_at(&[(all, 1.5)]);
        assert_eq!(times(&s, all), vec![2.0]);
        assert!(s.objects[0].tracks.is_empty());
        // the second object has no keys and no rows
        assert_eq!(s.animated_owners(), vec![Owner::Object(0)]);
    }

    #[test]
    fn pasted_keys_keep_their_spacing_and_may_go_to_another_object() {
        let mut s = scene();
        let all = Row::new(Owner::Object(0), Part::All);
        let clip = s.copy_keys(&[(all, 1.0), (all, 2.0)]);
        assert_eq!(clip.len(), 3);
        // at 4 s on the same object: 4 and 5 s, the glow at 4 s
        assert_eq!(s.paste_keys_at(&clip, 4.0, None), 3);
        assert_eq!(times(&s, all), vec![1.0, 2.0, 4.0, 5.0]);
        // onto the second object
        assert_eq!(s.paste_keys_at(&clip, 0.0, Some(Owner::Object(1))), 3);
        assert_eq!(times(&s, Row::new(Owner::Object(1), Part::All)), vec![0.0, 1.0]);
        assert_eq!(s.objects[1].keys[1].value.position.x, 2.0);
        // straight lines for picked keys
        s.set_keys_linear_at(&[(Row::new(Owner::Object(1), Part::Place), 0.0)], true);
        assert!(s.objects[1].keys[0].linear && !s.objects[1].keys[1].linear);
    }
    fn keys(times: &[f64]) -> Vec<Key<Values>> {
        times.iter().map(|&t| Key { time: t, value: Values(vec![t * 10.0]), linear: false }).collect()
    }

    #[test]
    fn a_track_pastes_only_keys_of_its_own_kind_and_width() {
        let mut a = keys(&[0.0, 1.0]);
        let b = keys(&[2.0]);
        let c = b.copy(2.0).unwrap();
        assert!(a.paste(&c, 0.5));
        assert_eq!(a.times().iter().map(|k| k.0).collect::<Vec<_>>(), vec![0.0, 0.5, 1.0]);
        // a key of another kind is refused
        let cam: Vec<Key<CameraPose>> = vec![Key { time: 0.0, value: CameraPose::default(), linear: false }];
        assert!(!a.paste(&cam.copy(0.0).unwrap(), 3.0));
        // and so is a value of another width
        let wide = vec![Key { time: 0.0, value: Values(vec![1.0, 2.0, 3.0]), linear: false }];
        assert!(!a.paste(&wide.copy(0.0).unwrap(), 3.0));
    }

    #[test]
    fn values_set_through_a_track_come_back_for_every_kind() {
        let mut tr: Vec<Key<Transform>> = vec![Key { time: 1.0, value: Transform::default(), linear: false }];
        tr.set_value(1.0, 4, 30.0);
        assert_eq!(tr[0].value.rotation.y, 30.0);
        assert_eq!(tr.values(1.0).unwrap()[4], 30.0);
        let mut cam: Vec<Key<CameraPose>> = vec![Key { time: 0.0, value: CameraPose::default(), linear: false }];
        cam.set_value(0.0, 6, 42.0);
        assert_eq!(cam[0].value.fov, 42.0);
        let mut sun: Vec<Key<SunPose>> = vec![Key { time: 0.0, value: SunPose::default(), linear: false }];
        sun.set_value(0.0, 1, 12.0);
        assert_eq!(sun[0].value.elevation, 12.0);
        // out of range or not a number: nothing changes
        sun.set_value(0.0, 9, 1.0);
        sun.set_value(0.0, 0, f64::NAN);
        assert_eq!(sun[0].value.azimuth, SunPose::default().azimuth);
        // the curve between keys is the one that renders
        let v = keys(&[0.0, 1.0]);
        assert_eq!(v.sample(0.0).unwrap()[0], 0.0);
        assert_eq!(v.sample(1.0).unwrap()[0], 10.0);
        assert!(v.sample(0.5).unwrap()[0] > 0.0);
    }
}
