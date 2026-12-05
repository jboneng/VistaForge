//! Wireframe line sets for the working window, built from each object's canonical shape
//! and placed with the same matrix the renderer uses.

use crate::engine::camera::{Camera, Projection};
use crate::engine::geometry::canonical_extent;
use crate::engine::math::{v3, Mat3, Vec3};
use crate::engine::scene::{Object, Shape};
use std::f64::consts::TAU;

pub type Seg = (Vec3, Vec3);

fn ring(out: &mut Vec<Seg>, c: Vec3, u: Vec3, w: Vec3, r: f64, n: usize) {
    let mut prev = c + u * r;
    for i in 1..=n {
        let a = TAU * i as f64 / n as f64;
        let p = c + (u * a.cos() + w * a.sin()) * r;
        out.push((prev, p));
        prev = p;
    }
}

/// Lines in canonical local space.
fn local_lines(shape: &Shape, res: u8, local_cam: Vec3) -> Vec<Seg> {
    let (k, n) = match res {
        0 => (6usize, 14usize),
        1 => (8, 22),
        _ => (12, 32),
    };
    let mut out = Vec::new();
    match shape {
        Shape::Sphere => {
            for i in 0..k {
                let a = TAU * i as f64 / k as f64 / 2.0;
                ring(&mut out, Vec3::ZERO, v3(a.cos(), 0.0, a.sin()), Vec3::Y, 1.0, n);
            }
            let rings = k / 2;
            for j in 1..rings {
                let lat = std::f64::consts::PI * (j as f64 / rings as f64 - 0.5);
                ring(&mut out, v3(0.0, lat.sin(), 0.0), Vec3::X, Vec3::Z, lat.cos(), n);
            }
        }
        Shape::Cube => {
            for i in 0..8 {
                let c = |b: usize| if i & b == 0 { -0.5 } else { 0.5 };
                let p = v3(c(1), c(2), c(4));
                for b in [1usize, 2, 4] {
                    if i & b == 0 {
                        let j = i | b;
                        let d = |bb: usize| if j & bb == 0 { -0.5 } else { 0.5 };
                        out.push((p, v3(d(1), d(2), d(4))));
                    }
                }
            }
        }
        Shape::Cylinder => {
            ring(&mut out, v3(0.0, -1.0, 0.0), Vec3::X, Vec3::Z, 1.0, n);
            ring(&mut out, v3(0.0, 1.0, 0.0), Vec3::X, Vec3::Z, 1.0, n);
            if res > 0 {
                ring(&mut out, Vec3::ZERO, Vec3::X, Vec3::Z, 1.0, n);
            }
            for i in 0..k {
                let a = TAU * i as f64 / k as f64;
                out.push((v3(a.cos(), -1.0, a.sin()), v3(a.cos(), 1.0, a.sin())));
            }
        }
        Shape::Cone => {
            ring(&mut out, v3(0.0, -1.0, 0.0), Vec3::X, Vec3::Z, 1.0, n);
            ring(&mut out, Vec3::ZERO, Vec3::X, Vec3::Z, 0.5, n);
            for i in 0..k {
                let a = TAU * i as f64 / k as f64;
                out.push((v3(a.cos(), -1.0, a.sin()), Vec3::Y));
            }
        }
        Shape::Pyramid => {
            let b = [v3(-1.0, -1.0, -1.0), v3(1.0, -1.0, -1.0), v3(1.0, -1.0, 1.0), v3(-1.0, -1.0, 1.0)];
            for i in 0..4 {
                out.push((b[i], b[(i + 1) % 4]));
                out.push((b[i], Vec3::Y));
            }
        }
        Shape::Torus { minor } => {
            let r = minor.clamp(0.01, 0.5);
            let big = 1.0 - r;
            ring(&mut out, Vec3::ZERO, Vec3::X, Vec3::Z, big + r, n * 2);
            ring(&mut out, Vec3::ZERO, Vec3::X, Vec3::Z, big - r, n * 2);
            ring(&mut out, v3(0.0, r, 0.0), Vec3::X, Vec3::Z, big, n * 2);
            ring(&mut out, v3(0.0, -r, 0.0), Vec3::X, Vec3::Z, big, n * 2);
            for i in 0..k * 2 {
                let a = TAU * i as f64 / (k * 2) as f64;
                let d = v3(a.cos(), 0.0, a.sin());
                ring(&mut out, d * big, d, Vec3::Y, r, n / 2 + 4);
            }
        }
        Shape::Disc => {
            ring(&mut out, Vec3::ZERO, Vec3::X, Vec3::Z, 1.0, n);
            out.push((v3(-1.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)));
            out.push((v3(0.0, 0.0, -1.0), v3(0.0, 0.0, 1.0)));
        }
        Shape::Square => {
            let c = [v3(-1.0, 0.0, -1.0), v3(1.0, 0.0, -1.0), v3(1.0, 0.0, 1.0), v3(-1.0, 0.0, 1.0)];
            for i in 0..4 {
                out.push((c[i], c[(i + 1) % 4]));
            }
            out.push((c[0], c[2]));
            out.push((c[1], c[3]));
        }
        Shape::Plane => {
            // a patch of grid around the camera, like Bryce's infinite planes
            let step = 20.0;
            let span = 14i64;
            let cx = (local_cam.x / step).round() * step;
            let cz = (local_cam.z / step).round() * step;
            let ext = span as f64 * step;
            for i in -span..=span {
                let o = i as f64 * step;
                out.push((v3(cx + o, 0.0, cz - ext), v3(cx + o, 0.0, cz + ext)));
                out.push((v3(cx - ext, 0.0, cz + o), v3(cx + ext, 0.0, cz + o)));
            }
        }
        Shape::Terrain(hf) => {
            let lines = match res {
                0 => 10usize,
                1 => 18,
                _ => 30,
            };
            let pts = (lines * 3).min(hf.n);
            let hn = hf.n - 1;
            let at = |fx: f64, fz: f64| {
                let i = (fx * hn as f64).round() as usize;
                let j = (fz * hn as f64).round() as usize;
                v3(fx - 0.5, hf.get(i, j), fz - 0.5)
            };
            let add = |out: &mut Vec<Seg>, mirror: bool| {
                let m = |p: Vec3| if mirror { v3(p.x, -p.y, p.z) } else { p };
                for l in 0..=lines {
                    let f = l as f64 / lines as f64;
                    let mut pa = at(f, 0.0);
                    let mut pb = at(0.0, f);
                    for s in 1..=pts {
                        let g = s as f64 / pts as f64;
                        let qa = at(f, g);
                        let qb = at(g, f);
                        out.push((m(pa), m(qa)));
                        out.push((m(pb), m(qb)));
                        pa = qa;
                        pb = qb;
                    }
                }
            };
            add(&mut out, false);
            if hf.symmetric {
                add(&mut out, true);
            }
        }
        Shape::Mesh(m) => {
            let budget = match res {
                0 => 1500,
                1 => 5000,
                _ => 14000,
            };
            out = m.wire_edges(budget);
        }
        Shape::Instances(s) => {
            // the box round them all, and a small cross where each copy stands (every k-th
            // one past the budget)
            for i in 0..8 {
                let c = |b: usize| if i & b == 0 { -1.0 } else { 1.0 };
                for b in [1usize, 2, 4] {
                    if i & b == 0 {
                        let j = i | b;
                        let d = |bb: usize| if j & bb == 0 { -1.0 } else { 1.0 };
                        out.push((v3(c(1), c(2), c(4)), v3(d(1), d(2), d(4))));
                    }
                }
            }
            let budget = match res {
                0 => 800,
                1 => 2500,
                _ => 6000,
            };
            let step = s.items.len().div_ceil(budget).max(1);
            let r = 0.012;
            for p in s.centres().step_by(step) {
                out.push((p - v3(r, 0.0, 0.0), p + v3(r, 0.0, 0.0)));
                out.push((p - v3(0.0, 0.0, r), p + v3(0.0, 0.0, r)));
                out.push((p, p + v3(0.0, 2.0 * r, 0.0)));
            }
        }
        Shape::Blob(b) => {
            // each part as three rings round its reach, the way Bryce draws metaballs
            for (c, m) in b.canonical_parts() {
                let ax = |v: Vec3| m.mul_vec(v);
                ring(&mut out, c, ax(Vec3::X), ax(Vec3::Z), 1.0, n);
                ring(&mut out, c, ax(Vec3::X), ax(Vec3::Y), 1.0, n);
                if res > 0 {
                    ring(&mut out, c, ax(Vec3::Z), ax(Vec3::Y), 1.0, n);
                }
            }
        }
    }
    out
}

/// World-space wireframe of an object (lights get none; they are drawn as markers).
pub fn object_lines(o: &Object, res: u8, cam_pos: Vec3) -> Vec<Seg> {
    if o.light.is_some() {
        return Vec::new();
    }
    let ext = canonical_extent(&o.shape);
    let m = o.transform.matrix() * Mat3::scale(v3(1.0 / ext.x, 1.0 / ext.y, 1.0 / ext.z));
    let pos = o.transform.position;
    let local_cam = m.inverse().mul_vec(cam_pos - pos);
    local_lines(&o.shape, res, local_cam)
        .into_iter()
        .map(|(a, b)| (m.mul_vec(a) + pos, m.mul_vec(b) + pos))
        .collect()
}

/// Clip a segment to the camera's near plane and project it. Returns image coordinates
/// (u, v in -0.5..0.5) and the mean view depth.
pub fn project_segment(cam: &Camera, aspect: f64, a: Vec3, b: Vec3) -> Option<((f64, f64), (f64, f64), f64)> {
    let mut va = cam.to_view(a);
    let mut vb = cam.to_view(b);
    if cam.projection == Projection::Perspective {
        let near = Camera::NEAR;
        if va.z < near && vb.z < near {
            return None;
        }
        if va.z < near {
            let t = (near - va.z) / (vb.z - va.z);
            va = va + (vb - va) * t;
        } else if vb.z < near {
            let t = (near - vb.z) / (va.z - vb.z);
            vb = vb + (va - vb) * t;
        }
    }
    let pa = cam.project_view(va, aspect)?;
    let pb = cam.project_view(vb, aspect)?;
    // cull segments far outside the picture
    if (pa.0.abs() > 4.0 && pb.0.abs() > 4.0 && pa.0.signum() == pb.0.signum()) || (pa.1.abs() > 4.0 && pb.1.abs() > 4.0 && pa.1.signum() == pb.1.signum()) {
        return None;
    }
    Some((pa, pb, (va.z + vb.z) * 0.5))
}
