//! Lathe and sweep objects: a profile spun round an axis (vases, goblets, chess pieces), or a
//! flat outline swept along a path (extrusions, rings, springs, horns). Both become smooth
//! triangle models, rebuilt from their settings whenever those change, like trees and 3D text.
//! A point given twice in a row in a profile or outline makes a sharp corner there.
//! See MECHANICS.md "Lathe and sweep".

use super::math::{v3, Vec3};
use super::mesh::{Mesh, Tri};
use super::scene::{Object, Shape};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

type Pt = [f64; 2];

/// A profile (radius, height), spun round the vertical axis.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Lathe {
    /// Points from the bottom up: (distance from the axis, height).
    pub profile: Vec<Pt>,
    /// Round the profile off through its points (a curve) instead of straight lines.
    pub smooth: bool,
    /// Steps around the axis.
    pub segments: u32,
    /// How far round it is spun (degrees; 360 = all the way).
    pub angle: f64,
}

impl Default for Lathe {
    fn default() -> Self {
        Lathe::preset("Vase").unwrap()
    }
}

/// The path a sweep follows.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PathKind {
    /// Straight ahead: an extrusion.
    Straight,
    /// Round part or all of a circle: a ring, a bent tube.
    Arc,
    /// A spring.
    Helix,
    /// Side to side, like a snake.
    Wave,
}

impl PathKind {
    pub const ALL: [PathKind; 4] = [PathKind::Straight, PathKind::Arc, PathKind::Helix, PathKind::Wave];
    pub fn label(self) -> &'static str {
        match self {
            PathKind::Straight => "Straight",
            PathKind::Arc => "Arc / ring",
            PathKind::Helix => "Spring",
            PathKind::Wave => "Wave",
        }
    }
}

/// A flat outline swept along a path.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sweep {
    /// The outline (a closed shape, any winding).
    pub outline: Vec<Pt>,
    /// Round the outline off through its points.
    pub smooth: bool,
    pub path: PathKind,
    /// Straight: length. Arc and spring: the radius of the circle. Wave: length.
    pub length: f64,
    pub radius: f64,
    /// Arc: how far round (degrees). Spring: turns. Wave: waves.
    pub amount: f64,
    /// Spring: rise per turn. Wave: how far side to side.
    pub rise: f64,
    /// Turn of the outline from start to end (degrees).
    pub twist: f64,
    /// Size of the outline at the end, as a share of its size at the start (a taper).
    pub end_scale: f64,
    /// Steps along the path.
    pub segments: u32,
    /// Close the ends.
    pub caps: bool,
}

impl Default for Sweep {
    fn default() -> Self {
        Sweep {
            outline: outline("Star").unwrap(),
            smooth: false,
            path: PathKind::Straight,
            length: 1.0,
            radius: 2.0,
            amount: 360.0,
            rise: 0.6,
            twist: 0.0,
            end_scale: 1.0,
            segments: 48,
            caps: true,
        }
    }
}

pub const LATHE_PRESETS: [&str; 10] = ["Vase", "Goblet", "Bowl", "Column", "Bottle", "Pawn", "Rook", "Bishop", "Queen", "King"];
pub const OUTLINES: [&str; 7] = ["Circle", "Square", "Star", "Gear", "Heart", "Cross", "Knight"];

/// Points round an arc of a circle centred on the axis at height `cy` (angles in degrees,
/// 0 = straight out, 90 = straight up).
fn arc(out: &mut Vec<Pt>, cy: f64, r: f64, from: f64, to: f64, n: usize) {
    for k in 0..=n {
        let a = (from + (to - from) * k as f64 / n as f64).to_radians();
        out.push([(r * a.cos()).max(0.0), cy + r * a.sin()]);
    }
}

/// A chess piece's foot: a broad base with a rim and a waist, up to height `top`.
fn chess_base(w: f64) -> Vec<Pt> {
    vec![
        [0.0, 0.0],
        [w, 0.0],
        [w, 0.0],
        [w, 0.12],
        [w, 0.12],
        [w * 0.93, 0.2],
        [w * 0.8, 0.24],
        [w * 0.8, 0.24],
        [w * 0.8, 0.3],
        [w * 0.8, 0.3],
        [w * 0.62, 0.38],
    ]
}

impl Lathe {
    pub fn preset(name: &str) -> Option<Lathe> {
        let mut p: Vec<Pt> = Vec::new();
        match name {
            "Vase" => p.extend([[0.0, 0.0], [0.45, 0.0], [0.45, 0.0], [0.7, 0.4], [0.85, 1.0], [0.7, 1.6], [0.38, 2.0], [0.34, 2.3], [0.48, 2.6], [0.48, 2.6], [0.44, 2.62], [0.44, 2.62], [0.3, 2.3], [0.3, 2.0], [0.62, 1.6], [0.76, 1.0], [0.62, 0.4], [0.0, 0.3]]),
            "Goblet" => p.extend([[0.0, 0.0], [0.7, 0.0], [0.7, 0.0], [0.68, 0.05], [0.3, 0.12], [0.1, 0.3], [0.08, 1.0], [0.12, 1.15], [0.12, 1.15], [0.55, 1.4], [0.75, 1.9], [0.78, 2.4], [0.78, 2.4], [0.74, 2.4], [0.74, 2.4], [0.71, 1.9], [0.5, 1.45], [0.0, 1.3]]),
            "Bowl" => {
                p.extend([[0.0, 0.0], [0.5, 0.0], [0.5, 0.0], [0.55, 0.08], [0.55, 0.08]]);
                arc(&mut p, 1.0, 1.0, -55.0, 0.0, 10);
                p.extend([[1.0, 1.0], [0.94, 1.0], [0.94, 1.0]]);
                let mut inner = Vec::new();
                arc(&mut inner, 1.0, 0.94, -80.0, 0.0, 10);
                inner.reverse();
                p.extend(inner);
                p.push([0.0, 0.06]);
            }
            "Column" => p.extend([[0.0, 0.0], [0.75, 0.0], [0.75, 0.0], [0.75, 0.2], [0.75, 0.2], [0.62, 0.3], [0.55, 0.45], [0.5, 0.6], [0.45, 4.0], [0.5, 4.15], [0.62, 4.3], [0.75, 4.4], [0.75, 4.4], [0.75, 4.6], [0.75, 4.6], [0.0, 4.6]]),
            "Bottle" => p.extend([[0.0, 0.0], [0.6, 0.0], [0.6, 0.0], [0.62, 0.05], [0.62, 1.6], [0.55, 1.9], [0.25, 2.3], [0.2, 2.8], [0.2, 2.8], [0.23, 2.85], [0.23, 2.95], [0.23, 2.95], [0.0, 2.95]]),
            "Pawn" => {
                p.extend(chess_base(0.62));
                p.extend([[0.36, 0.55], [0.28, 0.85], [0.25, 1.0], [0.25, 1.0], [0.42, 1.05], [0.42, 1.05], [0.42, 1.1], [0.42, 1.1], [0.2, 1.17]]);
                arc(&mut p, 1.45, 0.33, -65.0, 90.0, 14);
            }
            "Rook" => {
                p.extend(chess_base(0.72));
                p.extend([[0.5, 0.55], [0.44, 0.9], [0.44, 1.4], [0.5, 1.5], [0.5, 1.5], [0.58, 1.55], [0.58, 1.55], [0.58, 1.9], [0.58, 1.9], [0.45, 1.9], [0.45, 1.9], [0.45, 1.78], [0.45, 1.78], [0.0, 1.78]]);
            }
            "Bishop" => {
                p.extend(chess_base(0.66));
                p.extend([[0.42, 0.55], [0.32, 1.0], [0.28, 1.3], [0.28, 1.3], [0.45, 1.36], [0.45, 1.36], [0.45, 1.41], [0.45, 1.41], [0.25, 1.46], [0.32, 1.6], [0.36, 1.8], [0.3, 2.05], [0.16, 2.25], [0.1, 2.28], [0.1, 2.28]]);
                arc(&mut p, 2.38, 0.11, -70.0, 90.0, 8);
            }
            "Queen" => {
                p.extend(chess_base(0.72));
                p.extend([[0.46, 0.55], [0.34, 1.1], [0.27, 1.6], [0.27, 1.6], [0.48, 1.66], [0.48, 1.66], [0.48, 1.72], [0.48, 1.72], [0.3, 1.78], [0.36, 2.0], [0.48, 2.3], [0.48, 2.3], [0.4, 2.32], [0.3, 2.3], [0.3, 2.3]]);
                arc(&mut p, 2.38, 0.14, -40.0, 90.0, 8);
            }
            "King" => {
                p.extend(chess_base(0.74));
                p.extend([[0.47, 0.55], [0.35, 1.15], [0.28, 1.7], [0.28, 1.7], [0.5, 1.76], [0.5, 1.76], [0.5, 1.82], [0.5, 1.82], [0.3, 1.88], [0.36, 2.1], [0.44, 2.35], [0.44, 2.35], [0.3, 2.42], [0.3, 2.42], [0.0, 2.45]]);
            }
            _ => return None,
        }
        Some(Lathe { profile: p, smooth: true, segments: 96, angle: 360.0 })
    }
}

/// A built-in outline for sweeps (counter-clockwise, about 1 across).
pub fn outline(name: &str) -> Option<Vec<Pt>> {
    let round = |n: usize, r: &dyn Fn(f64) -> f64| -> Vec<Pt> {
        (0..n)
            .map(|k| {
                let a = k as f64 / n as f64 * TAU;
                let rr = r(a);
                [rr * a.cos(), rr * a.sin()]
            })
            .collect()
    };
    Some(match name {
        "Circle" => round(32, &|_| 0.5),
        "Square" => vec![[-0.5, -0.5], [-0.5, -0.5], [0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [0.5, 0.5], [-0.5, 0.5], [-0.5, 0.5]],
        "Star" => (0..10)
            .flat_map(|k| {
                let a = k as f64 / 10.0 * TAU + PI / 2.0;
                let r = if k % 2 == 0 { 0.5 } else { 0.21 };
                let p = [r * a.cos(), r * a.sin()];
                [p, p]
            })
            .collect(),
        "Gear" => (0..64)
            .map(|k| {
                let a = k as f64 / 64.0 * TAU;
                let r = if (k / 4) % 2 == 0 { 0.5 } else { 0.4 };
                [r * a.cos(), r * a.sin()]
            })
            .collect(),
        "Heart" => (0..48)
            .map(|k| {
                let t = k as f64 / 48.0 * TAU;
                let x = 16.0 * t.sin().powi(3);
                let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                [x / 34.0, y / 34.0]
            })
            .collect(),
        "Cross" => {
            let (a, b) = (0.17, 0.5);
            [[-a, -b], [a, -b], [a, -a], [b, -a], [b, a], [a, a], [a, b], [-a, b], [-a, a], [-b, a], [-b, -a], [-a, -a]].into_iter().flat_map(|p| [p, p]).collect()
        }
        // a chess knight's head and mane, facing left
        "Knight" => vec![
            [0.2, -0.5],
            [0.2, -0.5],
            [0.28, -0.2],
            [0.3, 0.05],
            [0.24, 0.3],
            [0.12, 0.45],
            [0.02, 0.52],
            [0.02, 0.52],
            [-0.04, 0.44],
            [-0.04, 0.44],
            [-0.14, 0.42],
            [-0.3, 0.32],
            [-0.42, 0.2],
            [-0.47, 0.12],
            [-0.47, 0.12],
            [-0.44, 0.06],
            [-0.36, 0.04],
            [-0.24, 0.07],
            [-0.14, 0.04],
            [-0.12, -0.08],
            [-0.22, -0.28],
            [-0.26, -0.5],
            [-0.26, -0.5],
        ],
        _ => return None,
    })
}

/// Catmull-Rom curve through the points (open, or closed round), `per` steps between points.
/// A point given twice in a row stays a sharp corner.
fn curve(p: &[Pt], closed: bool, per: usize) -> Vec<Pt> {
    let n = p.len();
    if n < 3 {
        return p.to_vec();
    }
    let at = |i: isize| -> Pt {
        if closed {
            p[i.rem_euclid(n as isize) as usize]
        } else {
            p[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let mut out = Vec::new();
    let last = if closed { n } else { n - 1 };
    for i in 0..last as isize {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        if p1 == p2 {
            out.push(p1);
            continue;
        }
        let at_t = |t: f64| -> Pt {
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f64, b: f64, c: f64, d: f64| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            [f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1])]
        };
        // a stretch that comes out straight needs no steps in between
        let (m, chord) = (at_t(0.5), [(p1[0] + p2[0]) * 0.5, (p1[1] + p2[1]) * 0.5]);
        let len = (p2[0] - p1[0]).hypot(p2[1] - p1[1]);
        let steps = if (m[0] - chord[0]).hypot(m[1] - chord[1]) < len * 2e-3 { 1 } else { per };
        for s in 0..steps {
            out.push(at_t(s as f64 / steps as f64));
        }
    }
    if !closed {
        out.push(p[n - 1]);
    }
    out
}

/// Triangles over a grid of points (`rows` along the profile or path, each a ring of points),
/// with normals averaged from the faces around each point. Two equal neighbouring points make a
/// zero-width strip that adds nothing, so the normals on either side stay apart: a sharp edge.
struct Builder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<Tri>,
}

impl Builder {
    fn new() -> Builder {
        Builder { positions: Vec::new(), normals: Vec::new(), uvs: Vec::new(), tris: Vec::new() }
    }

    fn vertex(&mut self, p: Vec3, n: Vec3, uv: [f64; 2]) -> u32 {
        self.positions.push([p.x as f32, p.y as f32, p.z as f32]);
        self.normals.push([n.x as f32, n.y as f32, n.z as f32]);
        self.uvs.push([uv[0] as f32, uv[1] as f32]);
        self.positions.len() as u32 - 1
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        let p = |i: u32| {
            let q = self.positions[i as usize];
            v3(q[0] as f64, q[1] as f64, q[2] as f64)
        };
        if (p(b) - p(a)).cross(p(c) - p(a)).length_sq() < 1e-24 {
            return;
        }
        self.tris.push(Tri { v: [a, b, c], n: [a, b, c], t: [a, b, c], part: 0 });
    }

    /// `wrap_cols`: each ring is closed; `wrap_rows`: the last row joins the first.
    fn grid(&mut self, rows: &[Vec<Vec3>], wrap_cols: bool, wrap_rows: bool) {
        let nr = rows.len();
        let nc = rows.first().map_or(0, |r| r.len());
        if nr < 2 || nc < 2 {
            return;
        }
        let cols = if wrap_cols { nc } else { nc - 1 };
        let rws = if wrap_rows { nr } else { nr - 1 };
        let mut acc = vec![Vec3::ZERO; nr * nc];
        let idx = |r: usize, c: usize| (r % nr) * nc + (c % nc);
        for r in 0..rws {
            for c in 0..cols {
                let (a, b, cc, d) = (rows[r][c], rows[r][(c + 1) % nc], rows[(r + 1) % nr][(c + 1) % nc], rows[(r + 1) % nr][c]);
                let n = (cc - a).cross(d - b);
                for k in [idx(r, c), idx(r, c + 1), idx(r + 1, c + 1), idx(r + 1, c)] {
                    acc[k] = acc[k] + n;
                }
            }
        }
        let base = self.positions.len() as u32;
        for (r, row) in rows.iter().enumerate() {
            for (c, &p) in row.iter().enumerate() {
                let n = acc[r * nc + c];
                let n = if n.length_sq() > 1e-30 { n.normalized() } else { Vec3::Y };
                let u = c as f64 / if wrap_cols { nc } else { nc - 1 } as f64;
                let v = r as f64 / (nr - 1) as f64;
                self.vertex(p, n, [u, v]);
            }
        }
        let vi = |r: usize, c: usize| base + ((r % nr) * nc + (c % nc)) as u32;
        for r in 0..rws {
            for c in 0..cols {
                let (a, b, cc, d) = (vi(r, c), vi(r, c + 1), vi(r + 1, c + 1), vi(r + 1, c));
                self.tri(a, b, cc);
                self.tri(a, cc, d);
            }
        }
    }

    /// A flat cap over a closed ring of points that lie in one plane, facing `normal`.
    fn cap(&mut self, ring: &[Vec3], flat: &[Pt], normal: Vec3) {
        // doubled corner points are one point here
        let keep: Vec<usize> = (0..flat.len()).filter(|&k| flat[k] != flat[(k + flat.len() - 1) % flat.len()]).collect();
        let flat: Vec<Pt> = keep.iter().map(|&k| flat[k]).collect();
        let ring: Vec<Vec3> = keep.iter().map(|&k| ring[k]).collect();
        let tris = super::text3d::ear_clip(&flat);
        let base = self.positions.len() as u32;
        for (k, &p) in ring.iter().enumerate() {
            self.vertex(p, normal, [flat[k][0] + 0.5, flat[k][1] + 0.5]);
        }
        for [a, b, c] in tris {
            self.tri(base + a as u32, base + b as u32, base + c as u32);
        }
    }

    /// The model, turned so its faces point outward, fitted into -1..1.
    fn finish(mut self) -> (Mesh, Vec3) {
        // the enclosed volume comes out negative when the faces point inward
        let p = |i: u32| {
            let q = self.positions[i as usize];
            v3(q[0] as f64, q[1] as f64, q[2] as f64)
        };
        let vol: f64 = self.tris.iter().map(|t| p(t.v[0]).dot(p(t.v[1]).cross(p(t.v[2])))).sum();
        if vol < 0.0 {
            for t in &mut self.tris {
                t.v.swap(1, 2);
                t.n.swap(1, 2);
                t.t.swap(1, 2);
            }
            for n in &mut self.normals {
                *n = [-n[0], -n[1], -n[2]];
            }
        }
        let mut mesh = Mesh::new(self.positions, self.normals, self.uvs, Vec::new(), self.tris, Vec::new());
        let size = mesh.normalise();
        (mesh, size)
    }
}

/// Points in order with neighbours that are too close merged (but a doubled point, a sharp
/// corner, kept as two).
fn tidy(p: Vec<Pt>) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(p.len());
    for q in p {
        if let Some(l) = out.last() {
            let d = (l[0] - q[0]).hypot(l[1] - q[1]);
            if d > 0.0 && d < 1e-7 {
                continue;
            }
        }
        out.push(q);
    }
    out
}

/// The lathe's model, and its size.
pub fn build_lathe(l: &Lathe) -> (Mesh, Vec3) {
    let mut prof: Vec<Pt> = l.profile.iter().map(|p| [p[0].max(0.0), p[1]]).collect();
    if prof.len() < 2 {
        prof = Lathe::preset("Vase").unwrap().profile;
    }
    let prof = tidy(if l.smooth { curve(&prof, false, 8) } else { prof });
    let segs = l.segments.clamp(3, 512) as usize;
    let angle = l.angle.clamp(1.0, 360.0);
    let full = angle >= 359.999;
    let cols = if full { segs } else { segs + 1 };
    let ring = |r: f64, y: f64| -> Vec<Vec3> {
        (0..cols)
            .map(|k| {
                let a = (k as f64 / segs as f64) * angle.to_radians();
                v3(r * a.cos(), y, r * a.sin())
            })
            .collect()
    };
    let rows: Vec<Vec<Vec3>> = prof.iter().map(|p| ring(p[0], p[1])).collect();
    let mut b = Builder::new();
    b.grid(&rows, full, false);
    // close the ends that don't reach the axis
    for (p, down) in [(prof[0], true), (prof[prof.len() - 1], false)] {
        if p[0] > 1e-6 && full {
            let r = ring(p[0], p[1]);
            let flat: Vec<Pt> = (0..segs)
                .map(|k| {
                    let a = k as f64 / segs as f64 * TAU;
                    [0.5 * a.cos(), 0.5 * a.sin()]
                })
                .collect();
            b.cap(&r, &flat, if down { -Vec3::Y } else { Vec3::Y });
        }
    }
    b.finish()
}

/// Point, direction of travel, at `f` (0..1) along the sweep's path.
fn path_at(s: &Sweep, f: f64) -> (Vec3, Vec3) {
    let e = 1e-4;
    let p = |f: f64| -> Vec3 {
        match s.path {
            PathKind::Straight => v3(0.0, 0.0, f * s.length.max(1e-3)),
            PathKind::Arc => {
                let a = f * s.amount.clamp(1.0, 360.0).to_radians();
                v3(s.radius * a.cos(), 0.0, s.radius * a.sin())
            }
            PathKind::Helix => {
                let a = f * s.amount.max(0.05) * TAU;
                v3(s.radius * a.cos(), f * s.amount.max(0.05) * s.rise, s.radius * a.sin())
            }
            PathKind::Wave => v3(s.rise * (f * s.amount.max(0.05) * TAU).sin(), 0.0, f * s.length.max(1e-3)),
        }
    };
    let here = p(f);
    let t = (p((f + e).min(1.0)) - p((f - e).max(0.0))).normalized();
    (here, t)
}

/// The sweep's model, and its size.
pub fn build_sweep(s: &Sweep) -> (Mesh, Vec3) {
    let mut out: Vec<Pt> = if s.outline.len() >= 3 { s.outline.clone() } else { outline("Circle").unwrap() };
    if s.smooth {
        out = curve(&out, true, 6);
    }
    let mut out = tidy(out);
    // counter-clockwise, without a closing copy of the first point
    if out.len() > 3 && out.first() == out.last() {
        out.pop();
    }
    if super::text3d::area(&out) < 0.0 {
        out.reverse();
    }
    let n = s.segments.clamp(2, 1024) as usize;
    let closed = s.path == PathKind::Arc && s.amount >= 359.999 && s.end_scale == 1.0;
    // frames carried along the path without spinning (parallel transport)
    let (_, t0) = path_at(s, 0.0);
    let up = if t0.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let mut nrm = up.cross(t0).normalized();
    let mut rows: Vec<Vec<Vec3>> = Vec::with_capacity(n + 1);
    let steps = if closed { n } else { n + 1 };
    for i in 0..steps {
        let f = i as f64 / n as f64;
        let (p, t) = path_at(s, f);
        nrm = (nrm - t * nrm.dot(t)).normalized();
        let bin = t.cross(nrm);
        let k = 1.0 + (s.end_scale.max(0.0) - 1.0) * f;
        let tw = (s.twist * f).to_radians();
        let (c, sn) = (tw.cos(), tw.sin());
        rows.push(
            out.iter()
                .map(|q| {
                    let (x, y) = (q[0] * c - q[1] * sn, q[0] * sn + q[1] * c);
                    p + (nrm * x + bin * y) * k
                })
                .collect(),
        );
    }
    let mut b = Builder::new();
    b.grid(&rows, true, closed);
    if s.caps && !closed {
        let (_, t_start) = path_at(s, 0.0);
        let (_, t_end) = path_at(s, 1.0);
        let k_end = s.end_scale.max(0.0);
        b.cap(&rows[0], &out, -t_start);
        if k_end > 1e-6 {
            b.cap(&rows[rows.len() - 1], &out, t_end);
        }
    }
    b.finish()
}

/// A new lathe object, `height` tall, in chrome.
pub fn new_lathe(l: Lathe, height: f64) -> Object {
    let (mesh, size) = build_lathe(&l);
    let mut o = Object::new("Lathe", Shape::Mesh(Arc::new(mesh)));
    o.transform.scale = size * (height / size.y.max(1e-9));
    o.material = super::presets::material("Chrome");
    o.lathe = Some(l);
    o
}

/// A new sweep object, its largest side `size` across, in chrome.
pub fn new_sweep(s: Sweep, size: f64) -> Object {
    let (mesh, ext) = build_sweep(&s);
    let mut o = Object::new("Sweep", Shape::Mesh(Arc::new(mesh)));
    o.transform.scale = ext * (size / ext.max_comp().max(1e-9));
    o.material = super::presets::material("Chrome");
    o.sweep = Some(s);
    o
}

/// Put new lathe settings on an object, keeping its size per unit (and its base where it was).
pub fn set_lathe(o: &mut Object, l: Lathe) {
    let unit = o.lathe.as_ref().map(|old| o.transform.scale.y / build_lathe(old).1.y.max(1e-9)).unwrap_or(1.0);
    let (mesh, size) = build_lathe(&l);
    let bottom = o.transform.position.y - o.transform.scale.y * 0.5;
    o.shape = Shape::Mesh(Arc::new(mesh));
    o.transform.scale = size * unit;
    o.transform.position.y = bottom + o.transform.scale.y * 0.5;
    o.lathe = Some(l);
}

/// Put new sweep settings on an object, keeping its size per unit.
pub fn set_sweep(o: &mut Object, s: Sweep) {
    let unit = o.sweep.as_ref().map(|old| o.transform.scale.max_comp() / build_sweep(old).1.max_comp().max(1e-9)).unwrap_or(1.0);
    let (mesh, size) = build_sweep(&s);
    o.shape = Shape::Mesh(Arc::new(mesh));
    o.transform.scale = size * unit;
    o.sweep = Some(s);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed_edges(m: &Mesh) -> bool {
        // every edge (by position) is shared by exactly two triangles
        let key = |i: u32| {
            let p = m.positions[i as usize];
            ((p[0] * 1e4).round() as i64, (p[1] * 1e4).round() as i64, (p[2] * 1e4).round() as i64)
        };
        let mut count = std::collections::HashMap::new();
        for t in &m.tris {
            for k in 0..3 {
                let (a, b) = (key(t.v[k]), key(t.v[(k + 1) % 3]));
                let e = if a < b { (a, b) } else { (b, a) };
                *count.entry(e).or_insert(0) += 1;
            }
        }
        count.values().all(|&c| c == 2)
    }

    #[test]
    fn a_spun_rectangle_is_a_closed_cylinder() {
        let l = Lathe { profile: vec![[1.0, 0.0], [1.0, 0.0], [1.0, 2.0], [1.0, 2.0]], smooth: false, segments: 64, angle: 360.0 };
        let (m, size) = build_lathe(&l);
        assert!((size.x - 2.0).abs() < 1e-3 && (size.y - 2.0).abs() < 1e-6 && (size.z - 2.0).abs() < 1e-2, "{size:?}");
        assert!(closed_edges(&m));
        // side normals point straight out
        for (p, n) in m.positions.iter().zip(&m.normals) {
            if p[1].abs() < 0.99 {
                let out = v3(p[0] as f64, 0.0, p[2] as f64).normalized();
                assert!(v3(n[0] as f64, n[1] as f64, n[2] as f64).dot(out) > 0.99);
            }
        }
    }

    #[test]
    fn presets_build_closed_outward_models() {
        for name in LATHE_PRESETS {
            let (m, _) = build_lathe(&Lathe::preset(name).unwrap());
            assert!(m.tris.len() > 100, "{name}");
            assert!(closed_edges(&m), "{name} is not closed");
        }
        for name in OUTLINES {
            let s = Sweep { outline: outline(name).unwrap(), ..Sweep::default() };
            let (m, _) = build_sweep(&s);
            assert!(closed_edges(&m), "{name} sweep is not closed");
        }
    }

    #[test]
    fn a_straight_square_sweep_is_a_box() {
        let s = Sweep { outline: outline("Square").unwrap(), length: 2.0, segments: 4, ..Sweep::default() };
        let (m, size) = build_sweep(&s);
        assert!((size - v3(1.0, 1.0, 2.0)).length() < 1e-6, "{size:?}");
        assert!(closed_edges(&m));
        // a box's faces are flat: every normal is along an axis
        for n in &m.normals {
            let big = n.iter().map(|x| x.abs()).fold(0.0f32, f32::max);
            assert!(big > 0.999, "{n:?}");
        }
    }
}

#[cfg(test)]
mod look {
    /// Development aid: every lathe preset, then sweeps of each outline, saved to VF_POST_OUT.
    #[test]
    #[ignore]
    fn look_lathes() {
        use crate::engine::math::v3;
        use crate::engine::presets::material;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::scene::{Object, Scene, Shape};
        let mut objects = vec![Object::new("Floor", Shape::Plane).with_material(material("Marble"))];
        for (k, name) in super::LATHE_PRESETS.into_iter().enumerate() {
            let mut o = super::new_lathe(super::Lathe::preset(name).unwrap(), 3.0);
            o.transform.position = v3(k as f64 * 2.4 - 10.8, o.transform.scale.y * 0.5, 0.0);
            if k % 2 == 1 {
                o.material = material("Gold");
            }
            objects.push(o);
        }
        let sweeps = [
            ("Knight", super::PathKind::Straight, 0.35, 0.0, 1.0),
            ("Star", super::PathKind::Straight, 1.0, 120.0, 0.3),
            ("Circle", super::PathKind::Helix, 0.0, 0.0, 1.0),
            ("Gear", super::PathKind::Arc, 0.0, 0.0, 1.0),
            ("Heart", super::PathKind::Straight, 0.3, 0.0, 1.0),
            ("Cross", super::PathKind::Wave, 3.0, 0.0, 1.0),
        ];
        for (k, (name, path, length, twist, end)) in sweeps.into_iter().enumerate() {
            let s = super::Sweep {
                outline: super::outline(name).unwrap(),
                path,
                length: if length > 0.0 { length } else { 1.0 },
                radius: if path == super::PathKind::Helix { 0.8 } else { 1.5 },
                amount: if path == super::PathKind::Helix { 4.0 } else if path == super::PathKind::Wave { 1.5 } else { 360.0 },
                rise: if path == super::PathKind::Helix { 0.5 } else { 0.5 },
                twist,
                end_scale: end,
                segments: 96,
                ..super::Sweep::default()
            };
            let mut o = super::new_sweep(s, 2.6);
            o.transform.position = v3(k as f64 * 3.6 - 9.0, o.transform.scale.y * 0.5, 6.0);
            o.material = material(if k % 2 == 0 { "Shiny plastic" } else { "Chrome" });
            objects.push(o);
        }
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 7.0, -16.0);
        camera.look_at(v3(0.0, 1.5, 2.5));
        if std::env::var("VF_SWEEPS").is_ok() {
            camera.position = v3(0.0, 4.5, -4.0);
            camera.look_at(v3(0.0, 1.0, 6.0));
        }
        let scene = Scene { camera, sky: crate::engine::sky::Sky::default(), objects, max_depth: 5, animation: Default::default() };
        let (w, h) = (1000, 450);
        let fb = Framebuffer::new(w, h);
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join("lathes.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}

#[cfg(test)]
mod look_one {
    #[test]
    #[ignore]
    fn look_pawn() {
        use crate::engine::math::v3;
        use crate::engine::presets::material;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::scene::{Object, Scene, Shape};
        let name = std::env::var("VF_PRESET").unwrap_or("Pawn".into());
        let mut o = super::new_lathe(super::Lathe::preset(&name).unwrap(), 3.0);
        o.transform.position = v3(0.0, 1.5, 0.0);
        o.material = material("Plain white");
        let (m, size) = super::build_lathe(&super::Lathe::preset(&name).unwrap());
        println!("size {size:?} tris {} verts {}", m.tris.len(), m.positions.len());
        let objects = vec![Object::new("Floor", Shape::Plane).with_material(material("Plain white")), o];
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 2.5, -7.0);
        camera.look_at(v3(0.0, 1.5, 0.0));
        let scene = Scene { camera, sky: crate::engine::sky::Sky::default(), objects, max_depth: 3, animation: Default::default() };
        let (w, h) = (400, 400);
        let fb = Framebuffer::new(w, h);
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join("pawn.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
