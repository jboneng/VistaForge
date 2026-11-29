//! Metaballs: soft parts whose fields add up, and a surface where the sum reaches a threshold,
//! so nearby parts melt into one another. Each part's field is `s (1 - q)^2` inside its
//! reach, where `q` is the squared distance from its centre measured in its own (possibly
//! stretched and turned) radii. Along a ray `q` is quadratic in t, so in each stretch of the
//! ray between parts' boundaries the total field is one polynomial of degree 4, whose first
//! crossing of the threshold is found exactly. See MECHANICS.md "Metaballs".

use super::math::{v3, Mat3, Vec3};
use std::sync::OnceLock;

/// One soft part of a metaball object.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BlobPart {
    pub centre: Vec3,
    /// How far the part reaches along its own axes (its field is zero beyond).
    pub radii: Vec3,
    /// Turn of the part's axes, degrees about X, Y, Z.
    pub rotation: Vec3,
    /// Field strength; negative parts dent the others.
    pub strength: f64,
}

impl Default for BlobPart {
    fn default() -> Self {
        BlobPart { centre: Vec3::ZERO, radii: Vec3::ONE, rotation: Vec3::ZERO, strength: 1.0 }
    }
}

impl BlobPart {
    pub fn ball(centre: Vec3, r: f64) -> BlobPart {
        BlobPart { centre, radii: Vec3::splat(r), ..BlobPart::default() }
    }
    pub fn stretched(centre: Vec3, radii: Vec3) -> BlobPart {
        BlobPart { centre, radii, ..BlobPart::default() }
    }
    /// The part's matrix (rotation times radii): unit sphere -> the part's reach.
    fn matrix(&self) -> Mat3 {
        Mat3::euler_deg(self.rotation) * Mat3::scale(v3(self.radii.x.abs().max(1e-6), self.radii.y.abs().max(1e-6), self.radii.z.abs().max(1e-6)))
    }
    /// Half-size of the box around the part's reach.
    fn half_box(&self) -> Vec3 {
        let m = self.matrix();
        let row = |i: usize| v3(m.m[i][0], m.m[i][1], m.m[i][2]).length();
        v3(row(0), row(1), row(2))
    }
}

/// A metaball object: its parts in their own units, and the threshold the surface sits at.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Blob {
    pub parts: Vec<BlobPart>,
    /// Where the surface lies: lower melts parts together sooner, higher keeps them apart.
    pub threshold: f64,
    /// Melts into other melting metaball objects that come near it in the scene.
    pub melt: bool,
    /// Parts given directly as matrices (metaball objects melted together in the world);
    /// used instead of `parts` when there are any.
    #[serde(skip)]
    raw: Vec<RawPart>,
    #[serde(skip)]
    prep: OnceLock<Prepared>,
}

/// A part as a centre and a matrix (unit ball -> the part's reach), with its strength.
#[derive(Clone, Copy, Debug)]
pub struct RawPart {
    pub centre: Vec3,
    pub matrix: Mat3,
    pub strength: f64,
}

impl RawPart {
    fn half_box(&self) -> Vec3 {
        let m = &self.matrix;
        let row = |i: usize| v3(m.m[i][0], m.m[i][1], m.m[i][2]).length();
        v3(row(0), row(1), row(2))
    }
}

impl Default for Blob {
    fn default() -> Self {
        Blob::preset("Classic blob").unwrap_or_else(|| Blob::new(vec![BlobPart::default()], 0.3))
    }
}

// A copy is made to be changed (the labs edit a copy), so it starts without the old copy's
// prepared shape, which would no longer match its parts.
impl Clone for Blob {
    fn clone(&self) -> Blob {
        Blob { parts: self.parts.clone(), threshold: self.threshold, melt: self.melt, raw: self.raw.clone(), prep: OnceLock::new() }
    }
}

impl PartialEq for Blob {
    fn eq(&self, o: &Blob) -> bool {
        self.parts == o.parts && self.threshold == o.threshold && self.melt == o.melt
    }
}

/// A part ready for tracing, in the object's canonical space (-1..1 on every axis).
#[derive(Clone, Debug)]
struct Part {
    /// canonical point -> the part's unit space: `b * q + b0`
    b: Mat3,
    b0: Vec3,
    bt: Mat3,
    strength: f64,
}

#[derive(Clone, Debug)]
struct Prepared {
    parts: Vec<Part>,
    /// The parts' box in blob units (middle and half-size), canonical = (p - mid) / half.
    mid: Vec3,
    half: Vec3,
}

impl Prepared {
    fn new(parts: &[RawPart], lo: Vec3, hi: Vec3) -> Prepared {
        let mid = (lo + hi) * 0.5;
        let half = ((hi - lo) * 0.5).max(Vec3::splat(1e-6));
        let parts = parts
            .iter()
            .map(|p| {
                // blob point p_b = mid + q * half; the part's unit space u = A (p_b - c)
                let a = p.matrix.inverse();
                let b = a * Mat3::scale(half);
                Part { b, b0: a.mul_vec(mid - p.centre), bt: b.transpose(), strength: p.strength }
            })
            .collect();
        Prepared { parts, mid, half }
    }

    /// The box around the surface (blob units), found by rays from all six sides, a little
    /// larger so nothing is cut off between the rays.
    fn surface_box(&self, thr: f64) -> Option<(Vec3, Vec3)> {
        const N: usize = 24;
        let mut lo = Vec3::splat(f64::INFINITY);
        let mut hi = Vec3::splat(f64::NEG_INFINITY);
        let axis = |k: usize, a: f64, b: f64, c: f64| match k {
            0 => v3(a, b, c),
            1 => v3(c, a, b),
            _ => v3(b, c, a),
        };
        for k in 0..3 {
            for i in 0..N {
                for j in 0..N {
                    let (b, c) = (-1.0 + 2.0 * (i as f64 + 0.5) / N as f64, -1.0 + 2.0 * (j as f64 + 0.5) / N as f64);
                    for side in [-1.0, 1.0] {
                        let o = axis(k, 1.01 * side, b, c);
                        let d = axis(k, -side, 0.0, 0.0);
                        if let Some(t) = self.first_hit(o, d, 0.0, 2.02, thr) {
                            let p = self.mid + (o + d * t).mul_elem(self.half);
                            lo = lo.min(p);
                            hi = hi.max(p);
                        }
                    }
                }
            }
        }
        if lo.x > hi.x {
            return None;
        }
        let pad = (hi - lo) * 0.03 + Vec3::splat(1e-6);
        // never wider than the reach
        Some(((lo - pad).max(self.mid - self.half), (hi + pad).min(self.mid + self.half)))
    }

    /// First crossing of the surface along `o + t d` (canonical space) in (tmin, tmax).
    fn first_hit(&self, o: Vec3, d: Vec3, tmin: f64, tmax: f64, thr: f64) -> Option<f64> {
        let prep = self;
        let mut spans: Vec<Span> = Vec::with_capacity(prep.parts.len());
        for p in &prep.parts {
            let u = p.b.mul_vec(o) + p.b0;
            let w = p.b.mul_vec(d);
            let a = w.length_sq();
            if a < 1e-300 {
                continue;
            }
            let b = 2.0 * u.dot(w);
            let c = u.length_sq();
            // inside the reach where q < 1
            let disc = b * b - 4.0 * a * (c - 1.0);
            if disc <= 0.0 {
                continue;
            }
            let sq = disc.sqrt();
            let (t0, t1) = ((-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a));
            if t1 <= tmin || t0 >= tmax {
                continue;
            }
            spans.push(Span { t0, t1, a, b, c, strength: p.strength });
        }
        if spans.is_empty() {
            return None;
        }
        // the stretches between parts' boundaries, in order along the ray
        let mut cuts: Vec<f64> = spans.iter().flat_map(|s| [s.t0, s.t1]).filter(|&t| t > tmin && t < tmax).collect();
        cuts.push(tmin);
        cuts.push(tmax.min(spans.iter().map(|s| s.t1).fold(f64::NEG_INFINITY, f64::max)));
        cuts.sort_by(|a, b| a.total_cmp(b));
        cuts.dedup();
        for w in cuts.windows(2) {
            let (lo, hi) = (w[0].max(tmin), w[1]);
            if hi <= lo {
                continue;
            }
            let mid = 0.5 * (lo + hi);
            // the field as a polynomial in s = t - lo, from the parts active here
            let mut poly = [-thr, 0.0, 0.0, 0.0, 0.0];
            let mut any = false;
            for s in spans.iter().filter(|s| s.t0 <= mid && mid <= s.t1) {
                any = true;
                // 1 - q(lo + s) = -(a s^2 + b' s + c'), with b' = 2 a lo + b, c' = q(lo) - 1
                let bb = 2.0 * s.a * lo + s.b;
                let cc = s.a * lo * lo + s.b * lo + s.c - 1.0;
                let (a, k) = (s.a, s.strength);
                poly[4] += k * a * a;
                poly[3] += k * 2.0 * a * bb;
                poly[2] += k * (bb * bb + 2.0 * a * cc);
                poly[1] += k * 2.0 * bb * cc;
                poly[0] += k * cc * cc;
            }
            if !any {
                continue;
            }
            // skip a crossing exactly at the start (the surface the ray leaves from)
            let from = if lo == tmin { 1e-9 * (1.0 + hi - lo) } else { 0.0 };
            if let Some(s) = first_root(&poly, from, hi - lo) {
                return Some(lo + s);
            }
        }
        None
    }

}

/// One part's piece of the field along a ray: where it starts and ends, and its quadratic
/// `q(t) = a t^2 + b t + c`.
#[derive(Clone, Copy)]
struct Span {
    t0: f64,
    t1: f64,
    a: f64,
    b: f64,
    c: f64,
    strength: f64,
}

pub const PRESETS: [&str; 6] = ["Classic blob", "Molecule", "Peanut", "Drip", "Snowman", "Brain coral"];

impl Blob {
    pub fn new(parts: Vec<BlobPart>, threshold: f64) -> Blob {
        Blob { parts, threshold, melt: false, raw: Vec::new(), prep: OnceLock::new() }
    }

    /// A blob of parts given in world space (metaball objects melted together).
    pub fn from_raw(raw: Vec<RawPart>, threshold: f64) -> Blob {
        Blob { parts: Vec::new(), threshold, melt: false, raw, prep: OnceLock::new() }
    }

    /// A single soft ball that melts into nearby melting metaballs: the placeable metaball.
    pub fn ball() -> Blob {
        Blob { melt: true, ..Blob::new(vec![BlobPart::ball(Vec3::ZERO, 1.0)], 0.3) }
    }

    /// The parts as matrices, in blob units, without the ones of no strength.
    fn raw_parts(&self) -> Vec<RawPart> {
        if !self.raw.is_empty() {
            return self.raw.clone();
        }
        self.parts.iter().filter(|p| p.strength != 0.0).map(|p| RawPart { centre: p.centre, matrix: p.matrix(), strength: p.strength }).collect()
    }

    /// The parts placed in the world by an object's matrix `m` (canonical -> world, as the
    /// renderer prepares it) and position.
    pub fn world_parts(&self, m: &Mat3, pos: Vec3) -> Vec<RawPart> {
        let prep = self.prepared();
        let k = *m * Mat3::scale(v3(1.0 / prep.half.x, 1.0 / prep.half.y, 1.0 / prep.half.z));
        self.raw_parts().into_iter().map(|p| RawPart { centre: pos + k.mul_vec(p.centre - prep.mid), matrix: k * p.matrix, strength: p.strength }).collect()
    }

    /// Each part's own share of the field at a canonical point, in order.
    pub fn part_fields(&self, q: Vec3) -> Vec<f64> {
        self.prepared()
            .parts
            .iter()
            .map(|p| {
                let u = p.b.mul_vec(q) + p.b0;
                let d = 1.0 - u.length_sq();
                if d > 0.0 {
                    p.strength * d * d
                } else {
                    0.0
                }
            })
            .collect()
    }

    /// The box round every part's reach, in blob units (for finding which metaballs touch).
    pub fn reach_box(&self) -> (Vec3, Vec3) {
        self.reach_bounds()
    }

    pub fn preset(name: &str) -> Option<Blob> {
        let b = BlobPart::ball;
        let parts = match name {
            "Classic blob" => vec![b(v3(-0.55, 0.0, 0.0), 1.0), b(v3(0.6, 0.15, 0.1), 0.9), b(v3(0.05, 0.75, -0.1), 0.8), b(v3(0.1, -0.2, 0.7), 0.75)],
            "Molecule" => {
                let mut p = vec![b(Vec3::ZERO, 1.0)];
                for d in [v3(1.0, 0.0, 0.0), v3(-0.5, 0.0, 0.87), v3(-0.5, 0.0, -0.87), v3(0.0, 1.0, 0.0)] {
                    p.push(b(d * 1.15, 0.62));
                }
                p
            }
            "Peanut" => vec![b(v3(-0.55, 0.0, 0.0), 1.0), b(v3(0.55, 0.0, 0.0), 1.0)],
            "Drip" => vec![b(v3(0.0, 1.0, 0.0), 1.1), BlobPart::stretched(v3(0.0, 0.0, 0.0), v3(0.45, 0.9, 0.45)), b(v3(0.0, -0.9, 0.0), 0.6)],
            "Snowman" => vec![b(v3(0.0, -0.9, 0.0), 1.2), b(v3(0.0, 0.35, 0.0), 0.95), b(v3(0.0, 1.35, 0.0), 0.72)],
            "Brain coral" => {
                // a dome of lumps, packed so the grooves between them stay
                let mut p = vec![BlobPart::stretched(v3(0.0, -0.2, 0.0), v3(1.6, 0.9, 1.6))];
                for ring in 0..3 {
                    let n = [1, 7, 12][ring];
                    let r = [0.0, 0.62, 1.15][ring];
                    for k in 0..n {
                        let a = k as f64 / n as f64 * std::f64::consts::TAU + ring as f64 * 0.4;
                        let y = 0.55 - r * r * 0.32;
                        p.push(b(v3(a.cos() * r, y, a.sin() * r), 0.55));
                    }
                }
                p
            }
            _ => return None,
        };
        Some(Blob::new(parts, 0.3))
    }

    fn prepared(&self) -> &Prepared {
        self.prep.get_or_init(|| {
            // first in the parts' reach, then fitted to the surface itself, so the object's
            // box (and where it stands on the ground) is the shape you see
            let parts = self.raw_parts();
            let (lo, hi) = self.reach_bounds();
            let reach = Prepared::new(&parts, lo, hi);
            match reach.surface_box(self.threshold) {
                Some((slo, shi)) => Prepared::new(&parts, slo, shi),
                None => reach,
            }
        })
    }

    /// The box around the surface, in blob units.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let p = self.prepared();
        (p.mid - p.half, p.mid + p.half)
    }

    /// The box around every part's reach, in blob units.
    fn reach_bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f64::INFINITY);
        let mut hi = Vec3::splat(f64::NEG_INFINITY);
        for p in self.raw_parts().iter().filter(|p| p.strength > 0.0) {
            let h = p.half_box();
            lo = lo.min(p.centre - h);
            hi = hi.max(p.centre + h);
        }
        if lo.x > hi.x {
            return (Vec3::splat(-1.0), Vec3::ONE);
        }
        (lo, hi)
    }

    /// The field at a point of canonical space.
    pub fn field(&self, q: Vec3) -> f64 {
        self.prepared()
            .parts
            .iter()
            .map(|p| {
                let u = p.b.mul_vec(q) + p.b0;
                let d = 1.0 - u.length_sq();
                if d > 0.0 {
                    p.strength * d * d
                } else {
                    0.0
                }
            })
            .sum()
    }

    /// Outward surface normal at a canonical point (the field falls going out).
    pub fn normal(&self, q: Vec3) -> Vec3 {
        let mut g = Vec3::ZERO;
        for p in &self.prepared().parts {
            let u = p.b.mul_vec(q) + p.b0;
            let d = 1.0 - u.length_sq();
            if d > 0.0 {
                // d/dq of s (1 - |u|^2)^2 = -4 s (1 - |u|^2) B^T u
                g = g + p.bt.mul_vec(u) * (-4.0 * p.strength * d);
            }
        }
        let n = -g;
        if n.length_sq() < 1e-30 {
            Vec3::Y
        } else {
            n.normalized()
        }
    }

    /// First crossing of the surface along `o + t d` (canonical space) in (tmin, tmax).
    /// The parts as the GPU renderer traces them, in canonical space: for each, the matrix B
    /// and offset b0 taking a canonical point q to the part's unit space (B q + b0), and its
    /// strength; then the threshold.
    pub fn gpu_parts(&self) -> (Vec<(Mat3, Vec3, f64)>, f64) {
        (self.prepared().parts.iter().map(|p| (p.b, p.b0, p.strength)).collect(), self.threshold)
    }

    pub fn intersect(&self, o: Vec3, d: Vec3, tmin: f64, tmax: f64) -> Option<(f64, Vec3)> {
        let t = self.prepared().first_hit(o, d, tmin, tmax, self.threshold)?;
        Some((t, self.normal(o + d * t)))
    }

    /// Where the parts are, in canonical space (for drawing): centre and the part's matrix.
    pub fn canonical_parts(&self) -> Vec<(Vec3, Mat3)> {
        let prep = self.prepared();
        let inv_half = Mat3::scale(v3(1.0 / prep.half.x, 1.0 / prep.half.y, 1.0 / prep.half.z));
        self.parts.iter().map(|p| ((p.centre - prep.mid).div_elem(prep.half), inv_half * p.matrix())).collect()
    }

    /// Size of the parts' box in blob units.
    pub fn size(&self) -> Vec3 {
        let (lo, hi) = self.bounds();
        hi - lo
    }

    /// Middle of the parts' box in blob units.
    pub fn middle(&self) -> Vec3 {
        let (lo, hi) = self.bounds();
        (lo + hi) * 0.5
    }
}

/// A new metaball object, its largest side `size` across, in chrome (the classic look).
pub fn new_object(b: Blob, size: f64) -> super::scene::Object {
    let ext = b.size();
    let unit = size / ext.max_comp().max(1e-9);
    let mut o = super::scene::Object::new("Metaballs", super::scene::Shape::Blob(Box::new(b)));
    o.transform.scale = ext * unit;
    o.material = super::presets::material("Chrome");
    o
}

/// Put new parts into a metaball object, keeping its size per unit and where its parts stand
/// in the world (the object's box grows or moves with them).
pub fn rebuild(o: &mut super::scene::Object, b: Blob) {
    let super::scene::Shape::Blob(old) = &o.shape else { return };
    let old_ext = old.size();
    let k = if old_ext.x.abs() > 1e-9 { o.transform.scale.x / old_ext.x } else { 1.0 };
    let shift = (b.middle() - old.middle()) * k;
    let turned = Mat3::euler_deg(o.transform.rotation).mul_vec(shift);
    o.transform.position = o.transform.position + turned;
    o.transform.scale = b.size() * k;
    o.shape = super::scene::Shape::Blob(Box::new(b));
}

/// Value of the polynomial `c[0] + c[1] x + ...` at x.
fn eval(c: &[f64], x: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, &k| acc * x + k)
}

fn derivative(c: &[f64]) -> Vec<f64> {
    c.iter().enumerate().skip(1).map(|(i, &k)| k * i as f64).collect()
}

/// The polynomial without leading terms too small to matter.
fn trimmed(c: &[f64], lo: f64, hi: f64) -> &[f64] {
    let reach = lo.abs().max(hi.abs()).max(1.0);
    let scale = c.iter().enumerate().map(|(i, k)| k.abs() * reach.powi(i as i32)).fold(0.0, f64::max);
    let mut n = c.len();
    while n > 1 && c[n - 1].abs() * reach.powi(n as i32 - 1) <= scale * 1e-13 {
        n -= 1;
    }
    &c[..n]
}

/// Every root of the polynomial in [lo, hi], in order (polynomials of low degree: the turning
/// points split the interval into pieces where it only rises or falls).
fn roots(c: &[f64], lo: f64, hi: f64, out: &mut Vec<f64>) {
    let c = trimmed(c, lo, hi);
    match c.len() {
        0 | 1 => {}
        2 => {
            let x = -c[0] / c[1];
            if x >= lo && x <= hi {
                out.push(x);
            }
        }
        _ => {
            let mut turns = Vec::new();
            roots(&derivative(c), lo, hi, &mut turns);
            let mut pts = vec![lo];
            pts.extend(turns.iter().copied().filter(|&x| x > lo && x < hi));
            pts.push(hi);
            let scale = c.iter().map(|k| k.abs()).fold(0.0, f64::max).max(1e-300);
            for w in pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let (fa, fb) = (eval(c, a), eval(c, b));
                if fa == 0.0 {
                    if out.last().is_none_or(|&l| a - l > 1e-12) {
                        out.push(a);
                    }
                    continue;
                }
                if (fa < 0.0) != (fb < 0.0) && fb != 0.0 {
                    out.push(refine(c, a, b, fa));
                } else if fb.abs() <= scale * 1e-12 && b < hi {
                    // touching zero at a turning point (a double root)
                    out.push(b);
                }
            }
            if eval(c, hi) == 0.0 && out.last().is_none_or(|&l| hi - l > 1e-12) {
                out.push(hi);
            }
        }
    }
}

/// A root between a and b, where the polynomial changes sign: bisection, sped up by Newton steps.
fn refine(c: &[f64], mut a: f64, mut b: f64, fa: f64) -> f64 {
    let dc = derivative(c);
    let neg_at_a = fa < 0.0;
    let mut x = 0.5 * (a + b);
    for _ in 0..100 {
        let f = eval(c, x);
        if f == 0.0 {
            return x;
        }
        if (f < 0.0) == neg_at_a {
            a = x;
        } else {
            b = x;
        }
        let df = eval(&dc, x);
        let nx = if df != 0.0 { x - f / df } else { f64::NAN };
        x = if nx > a && nx < b { nx } else { 0.5 * (a + b) };
        if b - a <= 1e-14 * (1.0 + a.abs()) {
            break;
        }
    }
    x
}

/// First root of the polynomial in (lo, hi].
fn first_root(c: &[f64], lo: f64, hi: f64) -> Option<f64> {
    let mut out = Vec::new();
    roots(c, lo, hi, &mut out);
    out.into_iter().find(|&x| x > lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brute-force march along the ray for the first sign change of field - threshold.
    fn march(b: &Blob, o: Vec3, d: Vec3) -> Option<f64> {
        let n = 20000;
        let (t0, t1) = (0.0, 10.0);
        let f = |t: f64| b.field(o + d * t) - b.threshold;
        let mut prev = f(t0);
        for i in 1..=n {
            let t = t0 + (t1 - t0) * i as f64 / n as f64;
            let v = f(t);
            if (v > 0.0) != (prev > 0.0) {
                return Some(t);
            }
            prev = v;
        }
        None
    }

    #[test]
    fn polynomial_roots_are_found_in_order() {
        // (x - 1)(x - 2)(x - 3)(x - 4)
        let c = [24.0, -50.0, 35.0, -10.0, 1.0];
        let mut out = Vec::new();
        roots(&c, 0.0, 5.0, &mut out);
        assert_eq!(out.len(), 4);
        for (r, want) in out.iter().zip([1.0, 2.0, 3.0, 4.0]) {
            assert!((r - want).abs() < 1e-9, "{out:?}");
        }
        assert!((first_root(&c, 1.5, 5.0).unwrap() - 2.0).abs() < 1e-9);
        // a double root: (x - 2)^2
        assert!((first_root(&[4.0, -4.0, 1.0], 0.0, 5.0).unwrap() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn an_edited_copy_traces_its_new_parts() {
        let a = Blob::new(vec![BlobPart::ball(v3(-1.0, 0.0, 0.0), 1.0), BlobPart::ball(v3(1.0, 0.0, 0.0), 1.0)], 0.3);
        let before = a.size();
        // trace once, so the original has its prepared shape
        let _ = a.intersect(v3(0.0, 0.0, -5.0), v3(0.0, 0.0, 1.0), 0.0, 10.0);
        let mut b = a.clone();
        b.parts[1].centre = v3(3.0, 0.0, 0.0);
        assert!(b.size().x > before.x + 1.5, "{:?} {:?}", before, b.size());
    }

    #[test]
    fn one_part_is_a_ball() {
        let b = Blob::new(vec![BlobPart::ball(Vec3::ZERO, 1.0)], 0.25);
        // (1 - q)^2 = 0.25 -> q = 0.5 -> radius sqrt(0.5) in blob units
        let r = 0.5f64.sqrt();
        let (lo, hi) = b.bounds();
        let half = (hi - lo) * 0.5;
        // the box hugs the ball: a little bigger, never smaller
        assert!(half.x > r && half.x < r * 1.08, "{half:?}");
        let to_blob = |q: Vec3| q.mul_elem(half) + (lo + hi) * 0.5;
        let o = v3(0.0, 0.0, -5.0);
        let (t, n) = b.intersect(o, v3(0.0, 0.0, 1.0), 0.0, 100.0).unwrap();
        assert!((to_blob(o + v3(0.0, 0.0, t)).length() - r).abs() < 1e-9, "{t}");
        assert!((n - v3(0.0, 0.0, -1.0)).length() < 1e-9);
        // from inside, the way out
        let (t, _) = b.intersect(Vec3::ZERO, v3(1.0, 0.0, 0.0), 0.0, 100.0).unwrap();
        assert!((to_blob(v3(t, 0.0, 0.0)).length() - r).abs() < 1e-9);
    }

    #[test]
    fn hits_match_a_brute_force_march() {
        let b = Blob::preset("Classic blob").unwrap();
        let mut rng = crate::engine::math::Rng::new(7);
        let mut checked = 0;
        for _ in 0..400 {
            let o = v3(rng.next_f64() * 6.0 - 3.0, rng.next_f64() * 6.0 - 3.0, -4.0);
            let target = v3(rng.next_f64() * 1.6 - 0.8, rng.next_f64() * 1.6 - 0.8, rng.next_f64() * 1.6 - 0.8);
            let d = (target - o).normalized();
            let exact = b.intersect(o, d, 0.0, 10.0).map(|h| h.0);
            let brute = march(&b, o, d);
            match (exact, brute) {
                (Some(a), Some(m)) => {
                    assert!((a - m).abs() < 2e-3, "exact {a} march {m}");
                    checked += 1;
                }
                (None, None) => {}
                // grazing rays can differ by the march's step
                (a, m) => {
                    let t = a.or(m).unwrap();
                    assert!((b.field(o + d * t) - b.threshold).abs() < 1e-3, "{a:?} {m:?}");
                }
            }
        }
        assert!(checked > 100);
    }

    #[test]
    fn normals_follow_the_field() {
        let b = Blob::preset("Molecule").unwrap();
        // through the middle ball, a little off its centre
        let c = b.canonical_parts()[0].0 + v3(0.08, 0.05, 0.0);
        let o = v3(c.x, c.y, -4.0);
        let (t, n) = b.intersect(o, v3(0.0, 0.0, 1.0), 0.0, 10.0).unwrap();
        let p = o + v3(0.0, 0.0, 1.0) * t;
        let e = 1e-6;
        let g = v3(
            b.field(p + v3(e, 0.0, 0.0)) - b.field(p - v3(e, 0.0, 0.0)),
            b.field(p + v3(0.0, e, 0.0)) - b.field(p - v3(0.0, e, 0.0)),
            b.field(p + v3(0.0, 0.0, e)) - b.field(p - v3(0.0, 0.0, e)),
        );
        assert!((n - (-g).normalized()).length() < 1e-5);
        assert!(n.z < 0.0);
    }
}

#[cfg(test)]
mod look {
    /// Development aid: the presets rendered side by side, saved to VF_POST_OUT.
    #[test]
    #[ignore]
    fn look_blobs() {
        use crate::engine::math::v3;
        use crate::engine::presets::material;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::scene::{Object, Scene, Shape};
        let mut objects = vec![Object::new("Floor", Shape::Plane).with_material(material("Marble"))];
        for (k, (name, mat)) in [("Classic blob", "Chrome"), ("Molecule", "Gold"), ("Snowman", "Clear glass"), ("Brain coral", "Shiny plastic"), ("Drip", "Chrome")].into_iter().enumerate() {
            let mut o = super::new_object(super::Blob::preset(name).unwrap(), 3.0);
            o.material = material(mat);
            o.transform.position = v3(k as f64 * 3.6 - 7.2, o.transform.scale.y * 0.5, 0.0);
            objects.push(o);
        }
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 5.0, -14.0);
        camera.look_at(v3(0.0, 1.4, 0.0));
        let scene = Scene { camera, sky: crate::engine::sky::Sky::default(), objects, max_depth: 5 };
        let (w, h) = (800, 360);
        let fb = Framebuffer::new(w, h);
        let t = std::time::Instant::now();
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gpu: false }, &fb);
        println!("render {:.1}s", t.elapsed().as_secs_f64());
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join("blobs.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}

#[cfg(test)]
mod melt_tests {
    use super::*;
    use crate::engine::geometry::World;
    use crate::engine::math::Ray;
    use crate::engine::scene::{Object, Scene};

    fn two_balls(melt: bool) -> Scene {
        let mut objects = Vec::new();
        for (k, x) in [-1.1, 1.1].into_iter().enumerate() {
            let mut b = Blob::ball();
            b.melt = melt;
            let mut o = new_object(b, 2.0);
            o.name = format!("Ball {k}");
            o.transform.position = v3(x, 0.0, 0.0);
            objects.push(o);
        }
        Scene { camera: crate::engine::camera::Camera::default(), sky: crate::engine::sky::Sky::default(), objects, max_depth: 2 }
    }

    #[test]
    fn nearby_metaballs_melt_together() {
        // a ray straight down through the gap between the two balls
        let ray = Ray::new(v3(0.0, 5.0, 0.0), v3(0.0, -1.0, 0.0));
        let apart = two_balls(false);
        assert!(World::new(&apart).nearest(&ray, 0.0, 100.0).is_none());
        let melted = two_balls(true);
        let w = World::new(&melted);
        let h = w.nearest(&ray, 0.0, 100.0).expect("a bridge between the balls");
        assert!(h.point.y > 0.0 && h.point.y < 1.0, "{:?}", h.point);
        // both balls make the bridge, about equally
        assert!(h.mix[0].1 > 0.3 && h.mix[1].1 > 0.3, "{:?}", h.mix);
        // straight down onto one ball, it's that ball's
        let on_right = w.nearest(&Ray::new(v3(1.4, 5.0, 0.0), v3(0.0, -1.0, 0.0)), 0.0, 100.0).unwrap();
        assert_eq!(on_right.object, 1);
    }
}

#[cfg(test)]
mod look_melt {
    /// Development aid: coloured metaballs melting into each other, saved to VF_POST_OUT.
    #[test]
    #[ignore]
    fn look_melt() {
        use crate::engine::math::v3;
        use crate::engine::presets::material;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::scene::{Material, Object, Scene, Shape};
        let mut objects = vec![Object::new("Floor", Shape::Plane).with_material(material("Marble"))];
        let colours = [v3(0.9, 0.15, 0.1), v3(0.95, 0.75, 0.1), v3(0.15, 0.6, 0.95), v3(0.3, 0.85, 0.3), v3(0.85, 0.3, 0.85)];
        let spots = [(-2.0, 1.4, 0.0, 2.6), (-0.4, 1.6, 0.4, 2.2), (1.3, 1.3, -0.2, 2.4), (0.4, 2.9, 0.1, 1.8), (3.2, 1.2, 0.6, 1.9)];
        for (k, &(x, y, z, s)) in spots.iter().enumerate() {
            let mut o = super::new_object(super::Blob::ball(), s);
            let c = colours[k];
            o.material = Material { diffuse_color: c, ambient_color: c, specular: 0.9, specular_exponent: 90.0, reflection: 0.25, ..Material::default() };
            o.transform.position = v3(x, y, z);
            objects.push(o);
        }
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 4.0, -10.0);
        camera.look_at(v3(0.5, 1.6, 0.0));
        let scene = Scene { camera, sky: crate::engine::sky::Sky::default(), objects, max_depth: 4 };
        let (w, h) = (640, 360);
        let fb = Framebuffer::new(w, h);
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gpu: false }, &fb);
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join("melt.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
