//! Small vector / matrix toolkit used by the render engine.

use std::ops::{Add, AddAssign, Div, Index, Mul, MulAssign, Neg, Sub};

/// Saved in scene files as [x, y, z].
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "[f64; 3]", into = "[f64; 3]")]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl From<[f64; 3]> for Vec3 {
    fn from(a: [f64; 3]) -> Vec3 {
        v3(a[0], a[1], a[2])
    }
}
impl From<Vec3> for [f64; 3] {
    fn from(v: Vec3) -> [f64; 3] {
        [v.x, v.y, v.z]
    }
}

pub const fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub const ZERO: Vec3 = v3(0.0, 0.0, 0.0);
    pub const ONE: Vec3 = v3(1.0, 1.0, 1.0);
    pub const X: Vec3 = v3(1.0, 0.0, 0.0);
    pub const Y: Vec3 = v3(0.0, 1.0, 0.0);
    pub const Z: Vec3 = v3(0.0, 0.0, 1.0);

    pub fn splat(v: f64) -> Vec3 {
        v3(v, v, v)
    }
    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn length_sq(self) -> f64 {
        self.dot(self)
    }
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l > 1e-300 {
            self * (1.0 / l)
        } else {
            Vec3::Y
        }
    }
    pub fn mul_elem(self, o: Vec3) -> Vec3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    pub fn div_elem(self, o: Vec3) -> Vec3 {
        v3(self.x / o.x, self.y / o.y, self.z / o.z)
    }
    pub fn min(self, o: Vec3) -> Vec3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: Vec3) -> Vec3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn abs(self) -> Vec3 {
        v3(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn max_comp(self) -> f64 {
        self.x.max(self.y).max(self.z)
    }
    pub fn lerp(self, o: Vec3, t: f64) -> Vec3 {
        self + (o - self) * t
    }
    pub fn clamp01(self) -> Vec3 {
        v3(
            self.x.clamp(0.0, 1.0),
            self.y.clamp(0.0, 1.0),
            self.z.clamp(0.0, 1.0),
        )
    }
    pub fn luminance(self) -> f64 {
        0.299 * self.x + 0.587 * self.y + 0.114 * self.z
    }
    /// Mirror direction `self` about normal `n` (both pointing away from the surface for n).
    pub fn reflect(self, n: Vec3) -> Vec3 {
        self - n * (2.0 * self.dot(n))
    }
    /// Snell refraction of unit direction `self` through unit normal `n` with ratio eta = n1/n2.
    /// Returns None on total internal reflection.
    pub fn refract(self, n: Vec3, eta: f64) -> Option<Vec3> {
        let cosi = -self.dot(n);
        let k = 1.0 - eta * eta * (1.0 - cosi * cosi);
        if k < 0.0 {
            None
        } else {
            Some(self * eta + n * (eta * cosi - k.sqrt()))
        }
    }
    pub fn any_orthonormal(self) -> (Vec3, Vec3) {
        let a = if self.x.abs() > 0.9 { Vec3::Y } else { Vec3::X };
        let u = self.cross(a).normalized();
        let v = self.cross(u);
        (u, v)
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Vec3) {
        self.x += o.x;
        self.y += o.y;
        self.z += o.z;
    }
}
impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f64) -> Vec3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl Mul<Vec3> for f64 {
    type Output = Vec3;
    fn mul(self, v: Vec3) -> Vec3 {
        v * self
    }
}
impl MulAssign<f64> for Vec3 {
    fn mul_assign(&mut self, s: f64) {
        self.x *= s;
        self.y *= s;
        self.z *= s;
    }
}
impl Div<f64> for Vec3 {
    type Output = Vec3;
    fn div(self, s: f64) -> Vec3 {
        self * (1.0 / s)
    }
}
impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        v3(-self.x, -self.y, -self.z)
    }
}
impl Index<usize> for Vec3 {
    type Output = f64;
    fn index(&self, i: usize) -> &f64 {
        match i {
            0 => &self.x,
            1 => &self.y,
            _ => &self.z,
        }
    }
}

/// Row-major 3x3 matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    pub m: [[f64; 3]; 3],
}

impl Mat3 {
    pub const IDENTITY: Mat3 = Mat3 {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };
    pub fn from_rows(a: Vec3, b: Vec3, c: Vec3) -> Mat3 {
        Mat3 {
            m: [[a.x, a.y, a.z], [b.x, b.y, b.z], [c.x, c.y, c.z]],
        }
    }
    pub fn scale(s: Vec3) -> Mat3 {
        Mat3 {
            m: [[s.x, 0.0, 0.0], [0.0, s.y, 0.0], [0.0, 0.0, s.z]],
        }
    }
    pub fn rot_x(a: f64) -> Mat3 {
        let (s, c) = a.sin_cos();
        Mat3 {
            m: [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
        }
    }
    pub fn rot_y(a: f64) -> Mat3 {
        let (s, c) = a.sin_cos();
        Mat3 {
            m: [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        }
    }
    pub fn rot_z(a: f64) -> Mat3 {
        let (s, c) = a.sin_cos();
        Mat3 {
            m: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
        }
    }
    /// Rotation from Euler angles in degrees, applied X then Y then Z.
    pub fn euler_deg(r: Vec3) -> Mat3 {
        let d = std::f64::consts::PI / 180.0;
        Mat3::rot_z(r.z * d) * Mat3::rot_y(r.y * d) * Mat3::rot_x(r.x * d)
    }

    /// The Euler angles (degrees, as `euler_deg` takes them) of a rotation matrix.
    pub fn to_euler_deg(&self) -> Vec3 {
        let m = &self.m;
        let y = (-m[2][0]).clamp(-1.0, 1.0).asin();
        let (x, z) = if y.cos().abs() > 1e-9 { (m[2][1].atan2(m[2][2]), m[1][0].atan2(m[0][0])) } else { ((-m[1][2]).atan2(m[1][1]), 0.0) };
        v3(x.to_degrees(), y.to_degrees(), z.to_degrees())
    }

    /// Euler angles (degrees, no roll) that turn -y, the way lights shine, toward `dir`:
    /// `euler_deg(aim_deg(d)) * -Y` points along `d`.
    pub fn aim_deg(dir: Vec3) -> Vec3 {
        let d = dir.normalized();
        // R(-Y) = (-sin b sin a, -cos a, -cos b sin a) for R = rot_y(b) * rot_x(a)
        let a = (-d.y).clamp(-1.0, 1.0).acos();
        let b = if a.sin() < 1e-9 { 0.0 } else { (-d.x).atan2(-d.z) };
        v3(a.to_degrees(), b.to_degrees(), 0.0)
    }
    pub fn mul_vec(&self, v: Vec3) -> Vec3 {
        let m = &self.m;
        v3(
            m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
            m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
            m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
        )
    }
    pub fn transpose(&self) -> Mat3 {
        let m = &self.m;
        Mat3 {
            m: [
                [m[0][0], m[1][0], m[2][0]],
                [m[0][1], m[1][1], m[2][1]],
                [m[0][2], m[1][2], m[2][2]],
            ],
        }
    }
    pub fn determinant(&self) -> f64 {
        let m = &self.m;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }
    pub fn inverse(&self) -> Mat3 {
        let m = &self.m;
        let det = self.determinant();
        let id = if det.abs() < 1e-300 { 0.0 } else { 1.0 / det };
        Mat3 {
            m: [
                [
                    (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * id,
                    (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * id,
                    (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * id,
                ],
                [
                    (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * id,
                    (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * id,
                    (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * id,
                ],
                [
                    (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * id,
                    (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * id,
                    (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * id,
                ],
            ],
        }
    }
}

impl Mul for Mat3 {
    type Output = Mat3;
    fn mul(self, o: Mat3) -> Mat3 {
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| self.m[i][k] * o.m[k][j]).sum();
            }
        }
        Mat3 { m: r }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    pub fn new(origin: Vec3, dir: Vec3) -> Ray {
        Ray { origin, dir }
    }
    pub fn at(&self, t: f64) -> Vec3 {
        self.origin + self.dir * t
    }
}

/// Smooth Hermite step, 0 below `a`, 1 above `b`.
pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    if b <= a {
        return if x < a { 0.0 } else { 1.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Perlin-style bias curve: bias(b, 0.5) = b.
pub fn bias(b: f64, x: f64) -> f64 {
    if b <= 0.0 {
        return 0.0;
    }
    x.max(0.0).powf(b.ln() / 0.5f64.ln())
}

/// Perlin-style gain curve.
pub fn gain(g: f64, x: f64) -> f64 {
    if x < 0.5 {
        bias(1.0 - g, 2.0 * x) * 0.5
    } else {
        1.0 - bias(1.0 - g, 2.0 - 2.0 * x) * 0.5
    }
}

/// Small deterministic random generator (xorshift), used for sampling jitter.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }
    pub fn next_f64(&mut self) -> f64 {
        self.next_u32() as f64 / 4_294_967_296.0
    }
}

#[cfg(test)]
mod aim_tests {
    use super::*;

    #[test]
    fn aim_points_minus_y_along_the_direction() {
        let dirs = [v3(0.0, -1.0, 0.0), v3(0.0, 1.0, 0.0), v3(1.0, -1.0, 0.0), v3(-0.3, -0.5, 0.8), v3(0.2, 0.4, -0.9), v3(0.0, 0.0, 1.0), v3(-1.0, 0.0, 0.0)];
        for d in dirs {
            let got = Mat3::euler_deg(Mat3::aim_deg(d)).mul_vec(-Vec3::Y);
            assert!((got - d.normalized()).length() < 1e-9, "{d:?} -> {got:?}");
        }
    }
}
