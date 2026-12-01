//! Procedural waves for water planes. The sea surface is a sum of wave trains spread around
//! the wind direction: long swells shape the surface itself (rays march through the band
//! the waves fill, so crests stand up against the horizon and cast shadows), and short
//! ripples only tilt the surface normal. Choppiness sharpens the crests and flattens the
//! troughs; foam whitens the highest crests.

use super::math::{v3, Ray, Vec3};

/// The waves of a water plane, as the Water Editor sets them. Lengths are in world units.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Waves {
    /// Height of the biggest waves, trough to crest.
    pub height: f64,
    /// Length of the biggest waves, crest to crest.
    pub wavelength: f64,
    /// Direction the wind blows toward, in degrees (0 = +z, 90 = +x).
    pub direction: f64,
    /// How far the wave trains spread around the wind direction, 0..1.
    pub spread: f64,
    /// 0 = round, rolling waves; 1 = sharp crests with flat troughs.
    pub choppiness: f64,
    /// Number of wave trains, from the biggest down to short wind waves.
    pub detail: u32,
    /// Strength of the fine ripples on top, 0..1 (they only change the lighting).
    pub ripples: f64,
    /// Foam on the crests, 0..1.
    pub foam: f64,
    pub foam_color: Vec3,
    /// Shifts every wave along its direction (a moment in time), in wavelengths.
    pub phase: f64,
    /// Picks another, equally likely sea.
    pub seed: u32,
    /// Seconds into an animation: each wave rolls on at the speed sea waves of its length do.
    /// Set for each frame, never saved.
    #[serde(skip)]
    pub time: f64,
}

impl Default for Waves {
    fn default() -> Self {
        Waves::preset("Breeze").unwrap_or(Waves {
            height: 0.6,
            wavelength: 12.0,
            direction: 20.0,
            spread: 0.4,
            choppiness: 0.3,
            detail: 6,
            ripples: 0.4,
            foam: 0.0,
            foam_color: v3(0.92, 0.95, 0.97),
            phase: 0.0,
            seed: 1,
            time: 0.0,
        })
    }
}

/// Names of the ready-made seas, calmest first.
pub const PRESETS: [&str; 6] = ["Calm", "Breeze", "Choppy", "Long swell", "Rough sea", "Storm"];

impl Waves {
    pub fn preset(name: &str) -> Option<Waves> {
        let w = |height: f64, wavelength: f64, spread: f64, choppiness: f64, detail: u32, ripples: f64, foam: f64| Waves {
            height,
            wavelength,
            direction: 20.0,
            spread,
            choppiness,
            detail,
            ripples,
            foam,
            foam_color: v3(0.92, 0.95, 0.97),
            phase: 0.0,
            seed: 1,
            time: 0.0,
        };
        Some(match name {
            "Calm" => w(0.08, 6.0, 0.6, 0.0, 4, 0.25, 0.0),
            "Breeze" => w(0.6, 12.0, 0.45, 0.3, 6, 0.45, 0.0),
            "Choppy" => w(1.2, 8.0, 0.7, 0.75, 8, 0.7, 0.25),
            "Long swell" => w(2.5, 60.0, 0.15, 0.1, 5, 0.3, 0.0),
            "Rough sea" => w(3.5, 30.0, 0.5, 0.7, 9, 0.7, 0.45),
            "Storm" => w(7.0, 45.0, 0.55, 0.9, 10, 1.0, 0.75),
            _ => return None,
        })
    }

    /// The wave trains these settings make, ready to evaluate.
    pub fn field(&self) -> WaveField {
        let mut rng = super::math::Rng::new(self.seed as u64 * 2654435761 + 97);
        let n = self.detail.clamp(1, 16) as usize;
        let mut swell = Vec::with_capacity(n);
        let base_dir = self.direction.to_radians();
        let spread = self.spread.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2;
        // wavelengths shrink by a factor per train, amplitudes with them (equal steepness)
        let ratio: f64 = 0.62;
        let mut total: f64 = 0.0;
        for i in 0..n {
            let len = (self.wavelength * ratio.powi(i as i32)).max(0.05);
            let amp = ratio.powi(i as i32);
            let ang = base_dir + (rng.next_f64() * 2.0 - 1.0) * spread * (0.4 + 0.6 * (i as f64 / n as f64));
            total += amp;
            swell.push(Train { k: v3(ang.sin(), 0.0, ang.cos()) * (std::f64::consts::TAU / len), amp, phase: rng.next_f64() * std::f64::consts::TAU, len });
        }
        // scale so the trains together reach the chosen height (trough to crest = 2 * amp)
        let scale = self.height.max(0.0) * 0.5 / total.max(1e-9);
        for t in &mut swell {
            t.amp *= scale;
        }
        // trains under 6% of the biggest are too low to change the outline: they only tilt
        // the surface (like the ripples), which lets the march take longer steps
        let keep = swell.iter().take_while(|t| t.amp >= swell[0].amp * 0.06).count().max(1);
        let mut ripples: Vec<Train> = swell.split_off(keep);
        let total_kept: f64 = swell.iter().map(|t| t.amp).sum();
        let regain = self.height.max(0.0) * 0.5 / total_kept.max(1e-12);
        for t in swell.iter_mut().chain(ripples.iter_mut()) {
            t.amp *= regain;
        }
        // ripples: many short trains in scattered directions and lengths, for the normals
        // only. A few regular trains would show as parallel scratches; many crossing ones
        // read as random chop.
        if self.ripples > 0.0 {
            let short = (self.wavelength * ratio.powi(n as i32)).clamp(0.08, 1.5);
            let count = 16;
            for _ in 0..count {
                // mostly with the wind, some across it
                let ang = base_dir + (rng.next_f64() * 2.0 - 1.0) * std::f64::consts::PI * (0.35 + 0.65 * rng.next_f64());
                let len = short * (0.35 + 1.3 * rng.next_f64());
                // together about the steepness six full trains of 0.12 had
                let amp = self.ripples.clamp(0.0, 1.0) * 0.12 * (6.0 / count as f64).sqrt() * len / std::f64::consts::TAU;
                ripples.push(Train { k: v3(ang.sin(), 0.0, ang.cos()) * (std::f64::consts::TAU / len), amp, phase: rng.next_f64() * std::f64::consts::TAU, len });
            }
        }
        // time: deep-water waves travel with angular frequency sqrt(g k)
        if self.time != 0.0 {
            for t in swell.iter_mut().chain(ripples.iter_mut()) {
                t.phase -= (9.81 * t.k.length()).sqrt() * self.time;
            }
        }
        let reach: f64 = swell.iter().map(|t| t.amp).sum();
        let sharp = 1.0 + 3.0 * self.choppiness.clamp(0.0, 1.0);
        // the steepest the surface can rise: each train's slope is at most amp * k * sharp
        let steep: f64 = swell.iter().map(|t| t.amp * t.k.length() * sharp).sum();
        let shortest = swell.iter().map(|t| t.len).fold(f64::INFINITY, f64::min).max(0.05);
        let mut f = WaveField {
            swell,
            ripples,
            sharp,
            shift: self.phase * std::f64::consts::TAU,
            reach,
            steep,
            steep_max: steep,
            spread: reach,
            foam: self.foam.clamp(0.0, 1.0),
            foam_color: self.foam_color,
            shortest,
        };
        // sample a patch of sea: how far heights typically stray from the mean (foam starts
        // that many spreads up), and how steep the surface really gets. The trains rarely
        // peak together, so the true steepest slope is well under the sum of theirs; the
        // march steps by the sampled one with a safety margin.
        let side = 64usize;
        let span = self.wavelength.max(0.1) * 4.0;
        let mut heights = Vec::with_capacity(side * side);
        let mut steepest: f64 = 0.0;
        for i in 0..side * side {
            let (x, z) = ((i % side) as f64 / side as f64 * span + 0.37, (i / side) as f64 / side as f64 * span + 0.71);
            let (h, dx, dz) = f.height_slope(x, z, 0.0);
            heights.push(h);
            steepest = steepest.max(dx.hypot(dz));
        }
        let mean = heights.iter().sum::<f64>() / heights.len() as f64;
        let var = heights.iter().map(|h| (h - mean).powi(2)).sum::<f64>() / heights.len() as f64;
        f.spread = var.sqrt().max(1e-9);
        f.steep = (steepest * 1.5).min(steep).max(1e-6);
        f
    }
}

#[derive(Clone, Debug)]
struct Train {
    /// Wave vector: direction times 2 pi / wavelength (y = 0).
    k: Vec3,
    amp: f64,
    phase: f64,
    len: f64,
}

/// Wave trains ready to evaluate (made once per render by `Waves::field`).
#[derive(Clone, Debug)]
pub struct WaveField {
    swell: Vec<Train>,
    ripples: Vec<Train>,
    /// Crest sharpness exponent (1 = sine).
    sharp: f64,
    shift: f64,
    /// Largest distance the surface reaches above or below its rest height.
    pub reach: f64,
    /// Steepest slope the surface can have (the march may step this conservatively).
    steep: f64,
    /// A true upper bound on the slope (each train at its steepest, all at once).
    steep_max: f64,
    /// Typical spread of the heights around their mean (standard deviation).
    spread: f64,
    foam: f64,
    foam_color: Vec3,
    shortest: f64,
}

/// One train's profile: a sine for sharpness 1, sharper crests and wider troughs above,
/// kept in -1..1. Returns the value and its slope.
fn profile(t: f64, sharp: f64) -> (f64, f64) {
    let (s, c) = t.sin_cos();
    let q = (1.0 + s) * 0.5;
    if sharp <= 1.0 {
        return (s, c);
    }
    // q^sharp, blended between the neighbouring whole powers (cheaper than powf, and the
    // same at whole sharpnesses)
    let n = sharp.floor() as i32;
    let fr = sharp - n as f64;
    let qn1 = q.powi(n - 1);
    let qn = qn1 * q;
    let p = qn * (1.0 - fr) + qn * q * fr;
    let dp = n as f64 * qn1 * (1.0 - fr) + (n + 1) as f64 * qn * fr;
    (2.0 * p - 1.0, dp * c)
}

/// The value of `profile` without its slope (the same steps, so the same number).
fn profile_height(t: f64, sharp: f64) -> f64 {
    let s = t.sin();
    let q = (1.0 + s) * 0.5;
    if sharp <= 1.0 {
        return s;
    }
    let n = sharp.floor() as i32;
    let fr = sharp - n as f64;
    let qn1 = q.powi(n - 1);
    let qn = qn1 * q;
    let p = qn * (1.0 - fr) + qn * q * fr;
    2.0 * p - 1.0
}

impl WaveField {
    /// Height above the rest level at world (x, z), with the slope (dh/dx, dh/dz).
    /// Trains much shorter than `blur` (a width the picture can't resolve there) fade out.
    fn height_slope(&self, x: f64, z: f64, blur: f64) -> (f64, f64, f64) {
        let (mut h, mut dx, mut dz) = (0.0, 0.0, 0.0);
        for t in &self.swell {
            let fade = fade(t.len, blur);
            if fade <= 0.0 {
                continue;
            }
            let arg = t.k.x * x + t.k.z * z + t.phase + self.shift;
            let (v, d) = profile(arg, self.sharp);
            h += t.amp * v * fade;
            dx += t.amp * d * t.k.x * fade;
            dz += t.amp * d * t.k.z * fade;
        }
        (h, dx, dz)
    }

    /// The height of `height_slope` alone, the very same number: what following a ray along
    /// the water asks for at every step, where the slopes would be worked out for nothing.
    fn height_blurred(&self, x: f64, z: f64, blur: f64) -> f64 {
        let mut h = 0.0;
        for t in &self.swell {
            let fade = fade(t.len, blur);
            if fade <= 0.0 {
                continue;
            }
            let arg = t.k.x * x + t.k.z * z + t.phase + self.shift;
            h += t.amp * profile_height(arg, self.sharp) * fade;
        }
        h
    }

    /// Height above the rest level at world (x, z).
    pub fn height(&self, x: f64, z: f64) -> f64 {
        self.height_slope(x, z, 0.0).0
    }

    /// Surface normal at world (x, z), ripples included; `blur` as for `height_slope`.
    pub fn normal(&self, x: f64, z: f64, blur: f64) -> Vec3 {
        let (_, mut dx, mut dz) = self.height_slope(x, z, blur);
        for t in &self.ripples {
            let fade = fade(t.len, blur);
            if fade <= 0.0 {
                continue;
            }
            let d = (t.k.x * x + t.k.z * z + t.phase + self.shift * 1.7).cos();
            dx += t.amp * d * t.k.x * fade;
            dz += t.amp * d * t.k.z * fade;
        }
        v3(-dx, 1.0, -dz).normalized()
    }

    /// How much foam covers the surface at world (x, z), 0..1: the top of the crests.
    pub fn foam_at(&self, x: f64, z: f64) -> f64 {
        if self.foam <= 0.0 || self.reach <= 0.0 {
            return 0.0;
        }
        // in spreads above the mean: a little foam starts on the highest crests (2.4 spreads
        // up), full foam reaches down to the middle of the slopes (0.2 spreads up)
        let h = self.height(x, z) / self.spread;
        let start = 2.4 - 2.2 * self.foam;
        ((h - start) / 0.9).clamp(0.0, 1.0).powf(0.6)
    }
    pub fn foam_color(&self) -> Vec3 {
        self.foam_color
    }

    /// How far the ray's point at `t` is above the waves resting at height `y0`.
    fn gap(&self, ray: &Ray, y0: f64, t: f64, pixel: f64) -> f64 {
        let p = ray.origin + ray.dir * t;
        p.y - (y0 + self.height_blurred(p.x, p.z, t * pixel))
    }

    /// The stretch of the ray, within (tmin, tmax), along which it has to be followed to find
    /// where it meets waves that have some height: its start, its end and the gap to the
    /// surface at the start. None when the ray plainly can't meet them.
    fn span(&self, ray: &Ray, y0: f64, tmin: f64, tmax: f64, pixel: f64) -> Option<(f64, f64, f64)> {
        let (o, d) = (ray.origin, ray.dir);
        let (lo, hi) = (y0 - self.reach, y0 + self.reach);
        // the stretch of the ray inside the band the waves fill
        let (mut a, mut b) = if d.y.abs() < 1e-12 {
            if o.y < lo || o.y > hi {
                return None;
            }
            (tmin, tmax)
        } else {
            let (t1, t2) = ((lo - o.y) / d.y, (hi - o.y) / d.y);
            (t1.min(t2), t1.max(t2))
        };
        a = a.max(tmin);
        b = b.min(tmax);
        if a >= b {
            return None;
        }
        let g = self.gap(ray, y0, a, pixel);
        let start_above = g >= 0.0;
        // above the surface and climbing more steeply than any wave rises (shadow rays and
        // reflections leaving the water, mostly): it can never come down to meet it again
        if start_above && d.y > 0.0 && d.y >= self.steep_max * d.x.hypot(d.z) {
            return None;
        }
        // under the surface and heading down (a refracted ray): it could only meet a trough
        // that dips below it, which is rare and too small to see, so it is skipped
        if !start_above && d.y <= 0.0 {
            return None;
        }
        Some((a, b, g))
    }

    /// Whether the ray could meet the surface at all: false only where `intersect` finds
    /// nothing without following the ray along the waves (true is no promise that it does).
    pub fn may_meet(&self, ray: &Ray, y0: f64, tmin: f64, tmax: f64, pixel: f64) -> bool {
        if self.reach <= 1e-9 {
            return self.intersect(ray, y0, tmin, tmax, pixel).is_some();
        }
        self.span(ray, y0, tmin, tmax, pixel).is_some()
    }

    /// Where `ray` meets the wavy surface resting at height `y0`, in (tmin, tmax): the ray
    /// parameter and the surface normal. `pixel` is the angle one pixel spans, which sets
    /// how fine a step the march takes and which ripples still show at that distance.
    pub fn intersect(&self, ray: &Ray, y0: f64, tmin: f64, tmax: f64, pixel: f64) -> Option<(f64, Vec3)> {
        let (o, d) = (ray.origin, ray.dir);
        // seen at a low angle a pixel covers a long strip of water; it is stretched one way
        // only, so blur the detail by the average of its two sides
        let stretch = (1.0 / d.y.abs().max(0.08)).sqrt();
        let flat = |t: f64| -> Option<(f64, Vec3)> { (t > tmin && t < tmax).then(|| (t, self.normal(o.x + d.x * t, o.z + d.z * t, t * pixel * stretch))) };
        if self.reach <= 1e-9 {
            return if d.y.abs() < 1e-12 { None } else { flat((y0 - o.y) / d.y) };
        }
        let (a, b, g) = self.span(ray, y0, tmin, tmax, pixel)?;
        // far away the waves are smaller than a pixel: treat the surface as flat there
        let far = 4000.0f64.max(self.reach * 2000.0);
        let gap = |t: f64| self.gap(ray, y0, t, pixel);
        // along the ray the gap to the surface changes at most this fast, so a step of
        // gap / rate can't jump over the surface
        let rate = d.y.abs() + self.steep * d.x.hypot(d.z);
        let mut t = a;
        let mut g = g;
        let start_above = g >= 0.0;
        let mut guard = 0;
        while t < b && guard < 20000 {
            guard += 1;
            if t > far {
                return if d.y.abs() < 1e-12 { None } else { flat((y0 - o.y) / d.y) };
            }
            // a floor on the step keeps grazing rays moving: no finer than the shortest
            // waves, or than a pixel at this distance
            let floor = (self.shortest * 0.2).max(t * pixel * 0.5).max(1e-4);
            let step = (g.abs() / rate.max(1e-9) * 0.9).max(floor);
            let tn = (t + step).min(b);
            let gn = gap(tn);
            if (gn >= 0.0) != start_above {
                // refine the crossing
                let (mut l, mut r) = (t, tn);
                let mut gl = g;
                for _ in 0..14 {
                    let m = 0.5 * (l + r);
                    let gm = gap(m);
                    if (gm >= 0.0) == (gl >= 0.0) {
                        l = m;
                        gl = gm;
                    } else {
                        r = m;
                    }
                }
                let th = 0.5 * (l + r);
                let p = o + d * th;
                return Some((th, self.normal(p.x, p.z, th * pixel * stretch)));
            }
            t = tn;
            g = gn;
        }
        None
    }
}

/// How much of a train of length `len` still shows where the picture blurs over `blur`.
fn fade(len: f64, blur: f64) -> f64 {
    if blur <= 0.0 {
        return 1.0;
    }
    (len / (blur * 4.0) - 1.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_height_alone_is_the_height_with_slopes() {
        let mut rng = crate::engine::math::Rng::new(11);
        for name in ["Calm", "Breeze", "Choppy", "Long swell", "Rough sea", "Storm"] {
            let f = Waves::preset(name).unwrap().field();
            for k in 0..20_000 {
                let (x, z) = (rng.next_f64() * 4000.0 - 2000.0, rng.next_f64() * 4000.0 - 2000.0);
                let blur = if k % 3 == 0 { 0.0 } else { rng.next_f64() * 20.0 };
                assert_eq!(f.height_blurred(x, z, blur).to_bits(), f.height_slope(x, z, blur).0.to_bits(), "{name} at {x}, {z}, blur {blur}");
            }
        }
    }

    #[test]
    fn presets_reach_their_height() {
        for name in PRESETS {
            let w = Waves::preset(name).unwrap();
            let f = w.field();
            assert!((f.reach * 2.0 - w.height).abs() < 1e-9, "{name}");
            // sampled heights stay inside the band
            for i in 0..2000 {
                let (x, z) = (i as f64 * 0.37, i as f64 * 0.91);
                assert!(f.height(x, z).abs() <= f.reach + 1e-9, "{name}");
            }
        }
    }

    #[test]
    fn rays_land_on_the_surface() {
        let f = Waves::preset("Rough sea").unwrap().field();
        for (k, dir) in [v3(0.3, -0.2, 1.0), v3(-0.5, -0.05, 0.8), v3(0.0, -1.0, 0.0), v3(0.7, -0.4, -0.2)].into_iter().enumerate() {
            let ray = Ray::new(v3(k as f64 * 3.0, 9.0, -5.0), dir.normalized());
            let (t, n) = f.intersect(&ray, 2.0, 0.0, 1e6, 0.0).expect("hit");
            let p = ray.at(t);
            assert!((p.y - (2.0 + f.height(p.x, p.z))).abs() < 1e-4, "ray {k} ends {} off the surface", p.y - 2.0 - f.height(p.x, p.z));
            assert!(n.y > 0.0 && (n.length() - 1.0).abs() < 1e-9);
        }
        // a ray going up from above the waves never meets them
        assert!(f.intersect(&Ray::new(v3(0.0, 9.0, 0.0), v3(0.0, 1.0, 0.0)), 2.0, 0.0, 1e6, 0.0).is_none());
    }

    #[test]
    fn choppy_crests_are_sharper_than_round_ones() {
        let (round, _) = profile(std::f64::consts::FRAC_PI_2 - 0.4, 1.0);
        let (sharp, _) = profile(std::f64::consts::FRAC_PI_2 - 0.4, 4.0);
        // near the crest a sharp profile has already dropped further
        assert!(sharp < round);
        assert_eq!(profile(std::f64::consts::FRAC_PI_2, 4.0).0, 1.0);
        assert!((profile(-std::f64::consts::FRAC_PI_2, 4.0).0 + 1.0).abs() < 1e-12);
    }
}
