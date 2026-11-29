//! Motion paths: lines and Bézier curves in 3D that objects and the camera follow over time.
//!
//! A path is a run of points. A corner point joins straight lines; a smooth point has a handle
//! (the same length both ways, mirrored) that bends the path into a cubic Bézier curve through
//! it. Handles are placed automatically until one is dragged. Followers travel at an even
//! speed along the path's length between their start and end times.

use super::math::{v3, Mat3, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PathPoint {
    pub at: Vec3,
    /// A curve through the point (otherwise a sharp corner between straight lines).
    pub smooth: bool,
    /// The handle is placed from the neighbours (until it is dragged).
    pub auto: bool,
    /// The outgoing handle, from the point; the incoming one is its mirror.
    pub handle: Vec3,
}

impl Default for PathPoint {
    fn default() -> Self {
        PathPoint { at: Vec3::ZERO, smooth: true, auto: true, handle: Vec3::ZERO }
    }
}

impl PathPoint {
    pub fn new(at: Vec3) -> PathPoint {
        PathPoint { at, ..PathPoint::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionPath {
    /// What followers refer to it by.
    pub id: u32,
    pub name: String,
    pub points: Vec<PathPoint>,
    /// The last point joins the first.
    pub closed: bool,
    /// The colour it is drawn in (0..1); None = one picked from its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Vec3>,
}

impl Default for MotionPath {
    fn default() -> Self {
        MotionPath { id: 1, name: "Path".into(), points: Vec::new(), closed: false, color: None }
    }
}

/// How a follower faces as it travels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Facing {
    /// Keeps its own turn (from its keys).
    Keep,
    /// Turns left and right with the path (cars, boats, walkers).
    Turn,
    /// Turns and tilts up and down with the path (planes, fish, a flying camera).
    TurnTilt,
}

impl Facing {
    pub const ALL: [Facing; 3] = [Facing::Keep, Facing::Turn, Facing::TurnTilt];
    pub fn label(self) -> &'static str {
        match self {
            Facing::Keep => "Keep its own turn",
            Facing::Turn => "Turn with the path",
            Facing::TurnTilt => "Turn and tilt with the path",
        }
    }
}

/// An object or the camera riding a path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Follow {
    /// The path's id.
    pub path: u32,
    /// Seconds at which it leaves the path's first point and reaches the last; before and after,
    /// it waits at the ends.
    pub start: f64,
    pub end: f64,
    pub facing: Facing,
    /// Starts slowly and slows down at the end, instead of an even speed throughout.
    pub ease: bool,
    /// The camera only: keeps looking at this object (by name) as it travels.
    pub look_at: Option<String>,
    /// Travel at this speed (world units per second) instead of ending at `end`: the end then
    /// follows from the path's length, and moves when the path is reshaped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
}

impl Default for Follow {
    fn default() -> Self {
        Follow { path: 1, start: 0.0, end: 5.0, facing: Facing::Turn, ease: true, look_at: None, speed: None }
    }
}

impl Follow {
    /// When it reaches the end of a path `length` long: its end time, or from its speed.
    pub fn end_on(&self, length: f64) -> f64 {
        match self.speed {
            Some(v) if v > 1e-9 => self.start + length / v,
            _ => self.end,
        }
    }

    /// How far along a path `length` long (0..1 of it) the follower is at time `t`.
    pub fn progress(&self, t: f64, length: f64) -> f64 {
        let end = self.end_on(length);
        let span = end - self.start;
        let u = if span.abs() < 1e-9 { if t >= end { 1.0 } else { 0.0 } } else { ((t - self.start) / span).clamp(0.0, 1.0) };
        if self.ease {
            u * u * (3.0 - 2.0 * u)
        } else {
            u
        }
    }
}

/// Samples per curved stretch when measuring the path.
const STEPS: usize = 40;

/// A path measured along its length, ready to place followers.
pub struct Baked {
    pts: Vec<Vec3>,
    /// Length from the start to each sample.
    cum: Vec<f64>,
}

impl MotionPath {
    /// Each point's outgoing handle as used: automatic handles from the neighbours (a
    /// Catmull-Rom curve), none at corners.
    pub fn handles(&self) -> Vec<Vec3> {
        let n = self.points.len();
        (0..n)
            .map(|i| {
                let p = &self.points[i];
                if !p.smooth {
                    return Vec3::ZERO;
                }
                if !p.auto {
                    return p.handle;
                }
                let prev = if i > 0 { Some(self.points[i - 1].at) } else if self.closed && n > 2 { Some(self.points[n - 1].at) } else { None };
                let next = if i + 1 < n { Some(self.points[i + 1].at) } else if self.closed && n > 2 { Some(self.points[0].at) } else { None };
                match (prev, next) {
                    (Some(a), Some(b)) => (b - a) / 6.0,
                    // the ends of an open path aim at their neighbour
                    (None, Some(b)) => (b - p.at) / 3.0 * 0.5,
                    (Some(a), None) => (p.at - a) / 3.0 * 0.5,
                    _ => Vec3::ZERO,
                }
            })
            .collect()
    }

    /// The path's stretches as cubic Bézier control points.
    pub fn segments(&self) -> Vec<[Vec3; 4]> {
        let n = self.points.len();
        if n < 2 {
            return Vec::new();
        }
        let h = self.handles();
        let count = if self.closed && n > 2 { n } else { n - 1 };
        (0..count)
            .map(|i| {
                let j = (i + 1) % n;
                let (a, b) = (self.points[i].at, self.points[j].at);
                [a, a + h[i], b - h[j], b]
            })
            .collect()
    }

    /// Points along the path, close enough together to draw it.
    pub fn polyline(&self) -> Vec<Vec3> {
        self.bake().pts
    }

    pub fn bake(&self) -> Baked {
        let mut pts = Vec::new();
        match self.points.len() {
            0 => {}
            1 => pts.push(self.points[0].at),
            _ => {
                for (k, s) in self.segments().iter().enumerate() {
                    let straight = (s[1] - s[0]).length() < 1e-12 && (s[2] - s[3]).length() < 1e-12;
                    let steps = if straight { 1 } else { STEPS };
                    for i in usize::from(k > 0)..=steps {
                        pts.push(bezier(s, i as f64 / steps as f64));
                    }
                }
            }
        }
        let mut cum = Vec::with_capacity(pts.len());
        let mut total = 0.0;
        for i in 0..pts.len() {
            if i > 0 {
                total += (pts[i] - pts[i - 1]).length();
            }
            cum.push(total);
        }
        Baked { pts, cum }
    }

    /// Middle of the path's points.
    pub fn centre(&self) -> Vec3 {
        if self.points.is_empty() {
            return Vec3::ZERO;
        }
        let (mut lo, mut hi) = (self.points[0].at, self.points[0].at);
        for p in &self.points {
            lo = v3(lo.x.min(p.at.x), lo.y.min(p.at.y), lo.z.min(p.at.z));
            hi = v3(hi.x.max(p.at.x), hi.y.max(p.at.y), hi.z.max(p.at.z));
        }
        (lo + hi) * 0.5
    }

    /// Turn the whole path round the upright axis through its middle (degrees), or size it.
    pub fn transform(&mut self, turn_deg: f64, size: f64) {
        let c = self.centre();
        let m = Mat3::rot_y(turn_deg.to_radians());
        for p in &mut self.points {
            p.at = c + m.mul_vec(p.at - c) * size;
            p.handle = m.mul_vec(p.handle) * size;
        }
    }

    /// A ready-made path of the given shape around `c`, `r` across.
    pub fn preset(shape: &str, c: Vec3, r: f64) -> Option<MotionPath> {
        let pt = |x: f64, y: f64, z: f64| PathPoint::new(c + v3(x, y, z) * r);
        let ring = |n: usize, f: &dyn Fn(f64) -> Vec3| -> Vec<PathPoint> { (0..n).map(|i| PathPoint::new(c + f(i as f64 / n as f64 * std::f64::consts::TAU) * r)).collect() };
        let (points, closed) = match shape {
            "Straight line" => {
                let mut v = vec![pt(-1.0, 0.0, 0.0), pt(1.0, 0.0, 0.0)];
                v.iter_mut().for_each(|p| p.smooth = false);
                (v, false)
            }
            "Circle" => (ring(8, &|a| v3(a.sin(), 0.0, a.cos())), true),
            "Figure eight" => (ring(8, &|a| v3(a.sin(), 0.0, (2.0 * a).sin() * 0.5)), true),
            // two turns, six points a turn, rising as it goes
            "Spiral up" => ((0..13).map(|i| {
                let a = i as f64 / 6.0 * std::f64::consts::TAU;
                pt(a.sin() * 0.8, i as f64 / 12.0 * 1.2, a.cos() * 0.8)
            }).collect(), false),
            "Wave" => ((0..7).map(|i| pt(-1.5 + i as f64 * 0.5, 0.0, if i % 2 == 0 { -0.25 } else { 0.25 })).collect(), false),
            "Fly-over" => (vec![pt(-1.6, 0.15, -1.2), pt(-0.6, 0.45, -0.2), pt(0.5, 0.55, 0.4), pt(1.6, 0.25, 1.4)], false),
            _ => return None,
        };
        Some(MotionPath { id: 0, name: shape.to_string(), points, closed, color: None })
    }
}

pub const PRESETS: [&str; 6] = ["Straight line", "Circle", "Figure eight", "Spiral up", "Wave", "Fly-over"];

fn bezier(s: &[Vec3; 4], t: f64) -> Vec3 {
    let u = 1.0 - t;
    s[0] * (u * u * u) + s[1] * (3.0 * u * u * t) + s[2] * (3.0 * u * t * t) + s[3] * (t * t * t)
}

impl Baked {
    pub fn length(&self) -> f64 {
        self.cum.last().copied().unwrap_or(0.0)
    }

    /// The point `u` (0..1) of the way along the path's length, and the direction of travel there.
    pub fn at(&self, u: f64) -> Option<(Vec3, Vec3)> {
        let n = self.pts.len();
        if n == 0 {
            return None;
        }
        if n == 1 {
            return Some((self.pts[0], Vec3::Z));
        }
        let total = self.length();
        let s = u.clamp(0.0, 1.0) * total;
        // the first sample at or beyond s
        let i = self.cum.partition_point(|&c| c < s).clamp(1, n - 1);
        let (a, b) = (self.pts[i - 1], self.pts[i]);
        let span = self.cum[i] - self.cum[i - 1];
        let f = if span > 1e-12 { (s - self.cum[i - 1]) / span } else { 0.0 };
        // the direction blends between the samples' own directions, so a curve turns smoothly;
        // at a sharp corner (stretches meeting at more than about 30 degrees) it turns at once
        let unit = |j: usize| {
            let d = self.pts[j + 1] - self.pts[j];
            if d.length() < 1e-12 { Vec3::ZERO } else { d.normalized() }
        };
        let own = unit(i - 1);
        let at_sample = |k: usize| -> Vec3 {
            if k == 0 || k + 1 >= n {
                return own;
            }
            let (p, q) = (unit(k - 1), unit(k));
            if p.dot(q) > 0.85 { p + q } else { own }
        };
        let nz = |v: Vec3| if v.length() < 1e-12 { v } else { v.normalized() };
        let mut dir = nz(at_sample(i - 1)) * (1.0 - f) + nz(at_sample(i)) * f;
        if dir.length() < 1e-9 {
            dir = b - a;
        }
        let dir = if dir.length() < 1e-12 { Vec3::Z } else { dir.normalized() };
        Some((a + (b - a) * f, dir))
    }
}

/// The turn (Euler degrees, as objects take them) that points +Z along `dir`, tilted or not.
pub fn heading(dir: Vec3, tilt: bool) -> (f64, f64) {
    let yaw = dir.x.atan2(dir.z).to_degrees();
    let pitch = if tilt { -(dir.y.clamp(-1.0, 1.0)).asin().to_degrees() } else { 0.0 };
    (yaw, pitch)
}

/// The rotation matrix of a heading (yaw about up, then pitch about the side).
pub fn heading_matrix(yaw: f64, pitch: f64) -> Mat3 {
    Mat3::rot_y(yaw.to_radians()) * Mat3::rot_x(pitch.to_radians())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn followers_travel_at_an_even_speed() {
        // two straight stretches, 10 and 30 long, with a corner
        let mut p = MotionPath::default();
        p.points = vec![PathPoint::new(v3(0.0, 0.0, 0.0)), PathPoint::new(v3(10.0, 0.0, 0.0)), PathPoint::new(v3(10.0, 0.0, 30.0))];
        p.points.iter_mut().for_each(|q| q.smooth = false);
        let b = p.bake();
        assert!((b.length() - 40.0).abs() < 1e-9);
        let (q, d) = b.at(0.125).unwrap();
        assert!((q - v3(5.0, 0.0, 0.0)).length() < 1e-9 && (d - Vec3::X).length() < 1e-6);
        let (q, _) = b.at(0.625).unwrap();
        assert!((q - v3(10.0, 0.0, 15.0)).length() < 1e-9);
        assert!((b.at(1.0).unwrap().0 - v3(10.0, 0.0, 30.0)).length() < 1e-9);
        // timing: waits at the ends, eases or not
        let f = Follow { start: 1.0, end: 3.0, ease: false, ..Follow::default() };
        assert_eq!((f.progress(0.0, 40.0), f.progress(2.0, 40.0), f.progress(9.0, 40.0)), (0.0, 0.5, 1.0));
        // by speed: 40 long at 10 a second ends 4 s after the start, whatever `end` says
        let s = Follow { speed: Some(10.0), ..f.clone() };
        assert!((s.end_on(40.0) - 5.0).abs() < 1e-12 && (s.progress(3.0, 40.0) - 0.5).abs() < 1e-12);
        let e = Follow { ease: true, ..f };
        assert!(e.progress(1.2, 40.0) < 0.1 && (e.progress(2.0, 40.0) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn smooth_paths_pass_through_their_points() {
        let p = MotionPath::preset("Circle", v3(0.0, 2.0, 0.0), 10.0).unwrap();
        let b = p.bake();
        // the circle's points are all on the curve, and the curve stays near radius 10
        for q in &p.points {
            let nearest = b.pts.iter().map(|s| (*s - q.at).length()).fold(f64::INFINITY, f64::min);
            assert!(nearest < 1e-9);
        }
        for s in &b.pts {
            let r = v3(s.x, 0.0, s.z).length();
            assert!((r - 10.0).abs() < 0.3, "radius {r}");
        }
        // closed: it ends where it began, about 2 pi r long
        assert!((b.at(0.0).unwrap().0 - b.at(1.0).unwrap().0).length() < 1e-9);
        assert!((b.length() - std::f64::consts::TAU * 10.0).abs() < 0.5, "{}", b.length());
    }

    #[test]
    fn heading_points_forward_along_the_path() {
        for dir in [v3(1.0, 0.0, 0.0), v3(0.3, 0.5, -0.8).normalized(), v3(-0.2, -0.9, 0.1).normalized()] {
            let (yaw, pitch) = heading(dir, true);
            let f = heading_matrix(yaw, pitch).mul_vec(Vec3::Z);
            assert!((f - dir).length() < 1e-9, "{f:?} vs {dir:?}");
        }
    }
}
