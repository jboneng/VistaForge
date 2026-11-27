//! Camera and primary-ray generation. Three projections: perspective,
//! orthographic and a 360-degree panorama. Pan and zoom act on the 2D image plane
//! (a scale and an offset applied after projection).

use super::math::{v3, Mat3, Ray, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Projection {
    Perspective,
    Orthographic,
    Panorama,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Camera {
    pub position: Vec3,
    /// Rotation in degrees: x = pitch (tilt), y = yaw (heading), z = bank.
    pub rotation: Vec3,
    /// Horizontal field of view in degrees.
    pub fov: f64,
    pub projection: Projection,
    /// 2D pan of the image plane, in image units.
    pub pan: (f64, f64),
    /// 2D zoom of the image plane.
    pub zoom: (f64, f64),
    /// Width of the view for the orthographic projection, in world units.
    pub ortho_width: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            position: v3(0.0, 6.0, -42.0),
            rotation: v3(-4.0, 0.0, 0.0),
            fov: 60.0,
            projection: Projection::Perspective,
            pan: (0.0, 0.0),
            zoom: (1.0, 1.0),
            ortho_width: 60.0,
        }
    }
}

impl Camera {
    pub fn basis(&self) -> Mat3 {
        let d = std::f64::consts::PI / 180.0;
        // yaw around world up, then pitch around the camera's right axis, then bank.
        Mat3::rot_y(self.rotation.y * d) * Mat3::rot_x(self.rotation.x * d) * Mat3::rot_z(self.rotation.z * d)
    }
    pub fn forward(&self) -> Vec3 {
        self.basis().mul_vec(Vec3::Z)
    }

    /// `u`, `v` in -0.5..0.5 across the image (v up). `aspect` = width / height.
    pub fn ray(&self, u: f64, v: f64, aspect: f64) -> Ray {
        let b = self.basis();
        let right = b.mul_vec(Vec3::X);
        let up = b.mul_vec(Vec3::Y);
        let fwd = b.mul_vec(Vec3::Z);
        // image-plane coordinates after 2D zoom and pan
        let su = u / self.zoom.0.max(1e-6) - self.pan.0;
        let sv = v / self.zoom.1.max(1e-6) - self.pan.1;
        match self.projection {
            Projection::Perspective => {
                let half = (self.fov.clamp(1.0, 179.0).to_radians() * 0.5).tan() * 2.0;
                let d = fwd + right * (su * half) + up * (sv * half / aspect);
                Ray::new(self.position, d.normalized())
            }
            Projection::Orthographic => {
                let w = self.ortho_width;
                let o = self.position + right * (su * w) + up * (sv * w / aspect);
                Ray::new(o, fwd)
            }
            Projection::Panorama => {
                // u spans the full circle, v spans pole to pole.
                let a = std::f64::consts::TAU * su;
                let e = std::f64::consts::PI * sv;
                let local = v3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
                let d = right * local.x + up * local.y + fwd * local.z;
                Ray::new(self.position, d.normalized())
            }
        }
    }

    /// World point to camera space (x right, y up, z forward).
    pub fn to_view(&self, p: Vec3) -> Vec3 {
        let b = self.basis();
        let q = p - self.position;
        v3(q.dot(b.mul_vec(Vec3::X)), q.dot(b.mul_vec(Vec3::Y)), q.dot(b.mul_vec(Vec3::Z)))
    }

    /// Near clipping distance used for wireframe drawing.
    pub const NEAR: f64 = 0.05;

    /// Camera-space point to image coordinates (u, v in -0.5..0.5, v up). None behind the camera
    /// or for the panorama projection.
    pub fn project_view(&self, q: Vec3, aspect: f64) -> Option<(f64, f64)> {
        let (su, sv) = match self.projection {
            Projection::Perspective => {
                if q.z <= Self::NEAR * 0.5 {
                    return None;
                }
                let half = (self.fov.clamp(1.0, 179.0).to_radians() * 0.5).tan() * 2.0;
                (q.x / q.z / half, q.y / q.z / (half / aspect))
            }
            Projection::Orthographic => (q.x / self.ortho_width, q.y / (self.ortho_width / aspect)),
            Projection::Panorama => return None,
        };
        Some(((su + self.pan.0) * self.zoom.0, (sv + self.pan.1) * self.zoom.1))
    }

    /// Project a world point to image coordinates.
    pub fn project(&self, p: Vec3, aspect: f64) -> Option<(f64, f64)> {
        self.project_view(self.to_view(p), aspect)
    }

    /// Point the camera at a target.
    pub fn look_at(&mut self, target: Vec3) {
        let d = (target - self.position).normalized();
        self.rotation.y = d.x.atan2(d.z).to_degrees();
        self.rotation.x = -(d.y.clamp(-1.0, 1.0)).asin().to_degrees();
    }
}
