//! Camera and primary-ray generation. Four projections: perspective, fisheye,
//! orthographic and a 360-degree panorama. Pan and zoom act on the 2D image plane
//! (a scale and an offset applied after projection). A camera with an aperture has depth
//! of field: rays start across a round lens and meet on the focus plane.

use super::math::{v3, Mat3, Ray, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Projection {
    Perspective,
    Orthographic,
    Panorama,
    /// Equidistant fisheye: the angle from the centre grows evenly toward the edges, and
    /// the field of view spans the picture's width (up to 360 degrees).
    Fisheye,
}

impl Projection {
    pub fn label(self) -> &'static str {
        match self {
            Projection::Perspective => "Perspective (normal lens)",
            Projection::Fisheye => "Fisheye",
            Projection::Panorama => "360 Panorama",
            Projection::Orthographic => "Orthographic (no perspective)",
        }
    }
}

/// Width of the frame the focal length refers to: 36 mm, a full-frame / 35 mm film camera.
pub const FILM_WIDTH_MM: f64 = 36.0;

/// World units per metre, for f-numbers: one unit is taken as one metre.
pub const UNITS_PER_METRE: f64 = 1.0;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Camera {
    pub position: Vec3,
    /// Rotation in degrees: x = pitch (tilt), y = yaw (heading), z = bank.
    pub rotation: Vec3,
    /// Horizontal field of view in degrees (fisheye: the angle across the picture's width).
    pub fov: f64,
    pub projection: Projection,
    /// 2D pan of the image plane, in image units.
    pub pan: (f64, f64),
    /// 2D zoom of the image plane.
    pub zoom: (f64, f64),
    /// Width of the view for the orthographic projection, in world units.
    pub ortho_width: f64,
    /// Radius of the lens opening in world units; 0 = everything sharp (no depth of field).
    pub aperture: f64,
    /// Distance from the camera to the plane that is in focus, in world units.
    pub focus_distance: f64,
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
            aperture: 0.0,
            focus_distance: 40.0,
        }
    }
}

/// The camera's own directions in the world and the width of its view (see `Camera::aim`).
#[derive(Clone, Copy, Debug)]
pub struct Aim {
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    /// The picture's width at distance 1, for the perspective projection.
    half: f64,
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

    /// Focal length in mm of a full-frame camera with this horizontal field of view.
    pub fn focal_length_mm(&self) -> f64 {
        FILM_WIDTH_MM * 0.5 / (self.fov.clamp(0.1, 179.9).to_radians() * 0.5).tan()
    }
    /// Set the field of view from a full-frame focal length in mm.
    pub fn set_focal_length_mm(&mut self, mm: f64) {
        self.fov = (2.0 * (FILM_WIDTH_MM * 0.5 / mm.max(0.1)).atan()).to_degrees();
    }
    /// The f-number (focal length / lens opening) of the current aperture; None when off.
    pub fn f_number(&self) -> Option<f64> {
        (self.aperture > 0.0).then(|| self.focal_length_mm() / 1000.0 * UNITS_PER_METRE / (2.0 * self.aperture))
    }
    /// Set the aperture from an f-number.
    pub fn set_f_number(&mut self, n: f64) {
        self.aperture = self.focal_length_mm() / 1000.0 * UNITS_PER_METRE / (2.0 * n.max(0.01));
    }
    /// Depth of field is on: a lens opening, with a projection that has one.
    pub fn has_depth_of_field(&self) -> bool {
        self.aperture > 0.0 && matches!(self.projection, Projection::Perspective | Projection::Fisheye)
    }

    /// `u`, `v` in -0.5..0.5 across the image (v up). `aspect` = width / height. A pinhole
    /// ray: everything sharp.
    pub fn ray(&self, u: f64, v: f64, aspect: f64) -> Ray {
        self.ray_through_lens(u, v, aspect, None)
    }

    /// Like `ray`, but starting from the point `lens` (two numbers in 0..1) on the lens
    /// opening and aimed through the same point of the focus plane, which blurs what is
    /// nearer or farther than the focus distance.
    pub fn ray_through_lens(&self, u: f64, v: f64, aspect: f64, lens: Option<(f64, f64)>) -> Ray {
        self.ray_aimed(&self.aim(), u, v, aspect, lens)
    }

    /// Where the camera points, worked out once for the many rays of a picture.
    pub fn aim(&self) -> Aim {
        let b = self.basis();
        Aim { right: b.mul_vec(Vec3::X), up: b.mul_vec(Vec3::Y), fwd: b.mul_vec(Vec3::Z), half: (self.fov.clamp(1.0, 179.0).to_radians() * 0.5).tan() * 2.0 }
    }

    /// `ray_through_lens` with the camera's aim at hand (see `aim`).
    pub fn ray_aimed(&self, aim: &Aim, u: f64, v: f64, aspect: f64, lens: Option<(f64, f64)>) -> Ray {
        let (right, up, fwd) = (aim.right, aim.up, aim.fwd);
        // image-plane coordinates after 2D zoom and pan
        let su = u / self.zoom.0.max(1e-6) - self.pan.0;
        let sv = v / self.zoom.1.max(1e-6) - self.pan.1;
        let pinhole = match self.projection {
            Projection::Perspective => {
                let half = aim.half;
                let d = fwd + right * (su * half) + up * (sv * half / aspect);
                Ray::new(self.position, d.normalized())
            }
            Projection::Fisheye => {
                // distance from the centre in picture widths; the edge (0.5) is fov / 2
                let (x, y) = (su, sv / aspect);
                let r = x.hypot(y);
                let theta = (r * self.fov.clamp(1.0, 360.0).to_radians()).min(std::f64::consts::PI);
                let d = if r < 1e-12 { fwd } else { fwd * theta.cos() + (right * (x / r) + up * (y / r)) * theta.sin() };
                Ray::new(self.position, d.normalized())
            }
            Projection::Orthographic => {
                let w = self.ortho_width;
                let o = self.position + right * (su * w) + up * (sv * w / aspect);
                return Ray::new(o, fwd);
            }
            Projection::Panorama => {
                // u spans the full circle, v spans pole to pole.
                let a = std::f64::consts::TAU * su;
                let e = std::f64::consts::PI * sv;
                let local = v3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
                let d = right * local.x + up * local.y + fwd * local.z;
                return Ray::new(self.position, d.normalized());
            }
        };
        let Some((a, c)) = lens.filter(|_| self.has_depth_of_field()) else { return pinhole };
        // the pinhole ray's point on the focus plane (a sphere for the fisheye)
        let along = match self.projection {
            Projection::Fisheye => self.focus_distance,
            _ => self.focus_distance / pinhole.dir.dot(fwd).max(1e-6),
        };
        let focus = pinhole.at(along.max(1e-6));
        // an even spread over the round opening (concentric mapping of the square)
        let (sx, sy) = (2.0 * a - 1.0, 2.0 * c - 1.0);
        let (rad, ang) = if sx == 0.0 && sy == 0.0 {
            (0.0, 0.0)
        } else if sx.abs() > sy.abs() {
            (sx, std::f64::consts::FRAC_PI_4 * (sy / sx))
        } else {
            (sy, std::f64::consts::FRAC_PI_2 - std::f64::consts::FRAC_PI_4 * (sx / sy))
        };
        let origin = self.position + (right * ang.cos() + up * ang.sin()) * (rad * self.aperture);
        Ray::new(origin, (focus - origin).normalized())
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
            Projection::Fisheye => {
                let l = q.length();
                if l < 1e-12 {
                    return None;
                }
                let theta = (q.z / l).clamp(-1.0, 1.0).acos();
                let fov = self.fov.clamp(1.0, 360.0).to_radians();
                // points straight behind have no single place in the picture
                if theta > (fov * 0.5).min(std::f64::consts::PI - 0.02) {
                    return None;
                }
                let s = q.x.hypot(q.y).max(1e-12);
                let r = theta / fov;
                (r * q.x / s, r * q.y / s * aspect)
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focal_length_and_field_of_view_agree() {
        let mut c = Camera::default();
        c.set_focal_length_mm(50.0);
        assert!((c.fov - 39.5978).abs() < 1e-3, "50 mm is about 39.6 degrees wide, got {}", c.fov);
        assert!((c.focal_length_mm() - 50.0).abs() < 1e-9);
        c.fov = 90.0;
        assert!((c.focal_length_mm() - 18.0).abs() < 1e-9);
    }

    #[test]
    fn f_number_sets_the_lens_opening() {
        let mut c = Camera::default();
        assert_eq!(c.f_number(), None);
        c.set_focal_length_mm(50.0);
        c.set_f_number(2.0);
        // 50 mm at f/2: a 25 mm opening, 12.5 mm radius = 0.0125 units
        assert!((c.aperture - 0.0125).abs() < 1e-12);
        assert!((c.f_number().unwrap() - 2.0).abs() < 1e-12);
    }

    #[test]
    fn lens_rays_meet_on_the_focus_plane() {
        let mut c = Camera::default();
        c.aperture = 0.5;
        c.focus_distance = 25.0;
        let (u, v, aspect) = (0.2, -0.1, 1.6);
        let pin = c.ray(u, v, aspect);
        let fwd = c.forward();
        let on_plane = |r: Ray| r.at((c.focus_distance - (r.origin - c.position).dot(fwd)) / r.dir.dot(fwd));
        let target = on_plane(pin);
        for lens in [(0.0, 0.0), (1.0, 0.3), (0.5, 0.5), (0.9, 0.95)] {
            let r = c.ray_through_lens(u, v, aspect, Some(lens));
            assert!((on_plane(r) - target).length() < 1e-9);
            assert!((r.origin - c.position).length() <= c.aperture + 1e-9);
        }
        // the lens centre is the pinhole
        let mid = c.ray_through_lens(u, v, aspect, Some((0.5, 0.5)));
        assert!((mid.origin - c.position).length() < 1e-12);
        // without depth of field the lens is ignored
        c.aperture = 0.0;
        assert!((c.ray_through_lens(u, v, aspect, Some((1.0, 1.0))).origin - c.position).length() < 1e-12);
    }

    #[test]
    fn fisheye_angles_and_projection_round_trip() {
        let mut c = Camera::default();
        c.projection = Projection::Fisheye;
        c.fov = 180.0;
        c.rotation = Vec3::ZERO;
        // the picture's centre looks straight ahead, its side edge 90 degrees off
        assert!((c.ray(0.0, 0.0, 1.5).dir - Vec3::Z).length() < 1e-12);
        assert!((c.ray(0.5, 0.0, 1.5).dir - Vec3::X).length() < 1e-9);
        for (u, v) in [(0.1, 0.05), (-0.3, 0.2), (0.2, -0.25)] {
            let d = c.ray(u, v, 1.5).dir;
            let (pu, pv) = c.project_view(d * 7.0, 1.5).unwrap();
            assert!((pu - u).abs() < 1e-9 && (pv - v).abs() < 1e-9, "({u}, {v}) came back as ({pu}, {pv})");
        }
    }
}
