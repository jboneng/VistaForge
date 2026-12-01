//! Volume materials, in the manner of Bryce 3D: an object with a volume material is not a
//! hard shell but a soft mass that rays step through, gathering colour and light as they go.
//! Smoke, cloud puffs, steam, mist, dust and fire are all made this way. The mass is densest
//! inside and thins toward the object's surface; a noise pattern breaks it into wisps.

use super::math::{v3, Vec3};
use super::scene::Shape;

/// The volume settings of a material. Colour comes from the material's diffuse colour,
/// a glow from its glow colour and strength.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Volume {
    /// How thick the mass is: how much light it stops across one object radius at full
    /// density (so a preset looks the same on a small puff and a big cloud bank).
    pub density: f64,
    /// How far in from the surface the mass thins out, 0..1 (0 = a hard edge).
    pub edge: f64,
    /// How much the noise breaks the mass up into wisps and holes, 0..1.
    pub fuzz: f64,
    /// Size of the wisps, relative to the object (1 = about its radius).
    pub scale: f64,
    /// Stretches the wisps upward (plumes, flames); 1 = round.
    pub stretch: f64,
    /// Noise octaves: more gives finer wisps.
    pub detail: u32,
    /// Fire: the mass glows by itself, white-yellow at its hot core, through orange, to red.
    pub fire: bool,
    /// How brightly fire glows.
    pub fire_strength: f64,
    /// The sun shades the mass: darker on the side away from it (slower).
    pub self_shadow: bool,
    /// Moves the wisp pattern to another place.
    pub seed: u32,
    /// The wisps churn and drift over time (rolling smoke, flickering fire).
    pub evolve: super::noise::Evolve,
}

impl Default for Volume {
    fn default() -> Self {
        Volume { density: 1.5, edge: 0.6, fuzz: 0.6, scale: 0.5, stretch: 1.0, detail: 4, fire: false, fire_strength: 1.5, self_shadow: true, seed: 1, evolve: Default::default() }
    }
}

/// Ready-made volumes, with the colour each one suits.
pub const PRESETS: [&str; 6] = ["Smoke", "Cloud puff", "Steam", "Mist", "Dust", "Fire"];

impl Volume {
    /// A ready-made volume and its colour.
    pub fn preset(name: &str) -> Option<(Volume, Vec3)> {
        let d = Volume::default();
        Some(match name {
            "Smoke" => (Volume { density: 1.6, edge: 0.9, fuzz: 0.85, scale: 0.35, stretch: 1.6, detail: 5, ..d }, v3(0.32, 0.31, 0.33)),
            "Cloud puff" => (Volume { density: 3.0, edge: 0.8, fuzz: 0.7, scale: 0.45, stretch: 1.0, detail: 5, ..d }, v3(0.97, 0.97, 0.98)),
            "Steam" => (Volume { density: 1.0, edge: 0.95, fuzz: 0.9, scale: 0.3, stretch: 2.0, detail: 4, ..d }, v3(0.92, 0.94, 0.96)),
            "Mist" => (Volume { density: 0.5, edge: 0.9, fuzz: 0.5, scale: 0.8, stretch: 0.5, detail: 3, self_shadow: false, ..d }, v3(0.85, 0.88, 0.92)),
            "Dust" => (Volume { density: 0.9, edge: 0.8, fuzz: 0.7, scale: 0.4, stretch: 0.8, detail: 4, ..d }, v3(0.72, 0.6, 0.45)),
            "Fire" => (Volume { density: 3.0, edge: 0.75, fuzz: 0.85, scale: 0.3, stretch: 2.2, detail: 5, fire: true, fire_strength: 1.6, self_shadow: false, ..d }, v3(0.15, 0.08, 0.05)),
            _ => return None,
        })
    }
}

/// How far a canonical-space point is toward the object's surface: 0 at the centre, 1 on
/// the surface (for the shapes that have an inside).
fn depth_in(shape: &Shape, q: Vec3) -> f64 {
    match shape {
        Shape::Cube => 2.0 * q.x.abs().max(q.y.abs()).max(q.z.abs()),
        Shape::Cylinder => q.x.hypot(q.z).max(q.y.abs()),
        // cone and pyramid: the radius allowed shrinks toward the top (y = 1)
        Shape::Cone => {
            let allowed = ((1.0 - q.y) * 0.5).max(1e-6);
            (q.x.hypot(q.z) / allowed).max(q.y.abs())
        }
        Shape::Pyramid => {
            let allowed = ((1.0 - q.y) * 0.5).max(1e-6);
            (q.x.abs().max(q.z.abs()) / allowed).max(q.y.abs())
        }
        _ => q.length(),
    }
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Wisp noise, about 0..1.
/// `p` is in the object's own space (about -1..1), so the wisps grow with the object.
fn wisps(v: &Volume, p: Vec3) -> f64 {
    // p is in the object's own space (about -1..1), so the wisps size with the object
    let off = v.seed as f64 * 17.31;
    let s = v.scale.max(0.01);
    let q = v3(p.x / s + off, p.y / (s * v.stretch.max(0.1)) - off * 0.5, p.z / s + off * 0.37);
    // evolving wisps drift (rising smoke flows up: the pattern moves the other way under it)
    let q = q - v.evolve.shift();
    v.evolve.with(|| {
        let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0);
        for _ in 0..v.detail.clamp(1, 8) {
            sum += amp * super::noise::smooth3(q * f);
            norm += amp;
            amp *= 0.5;
            f *= 2.03;
        }
        sum / norm
    })
}

impl Volume {
    /// Density (light stopped per unit of the object's own space, where its radius is about
    /// 1) and heat (0..1, for fire) at `q`, a point in that space.
    pub fn sample(&self, shape: &Shape, q: Vec3) -> (f64, f64) {
        let r = depth_in(shape, q);
        if r >= 1.0 {
            return (0.0, 0.0);
        }
        // thins toward the surface over the edge width
        let body = 1.0 - smoothstep(1.0 - self.edge.clamp(0.0, 1.0).max(1e-3), 1.0, r);
        if body <= 0.0 {
            return (0.0, 0.0);
        }
        // the noise eats into the mass from its edges: where the mass is thin, low noise
        // leaves nothing, so the outline breaks up into wisps; the dense core holds
        let k = if self.fuzz > 0.0 {
            let n = wisps(self, q);
            smoothstep(0.0, 0.35, body - self.fuzz * (1.0 - n) * 1.1)
        } else {
            body
        };
        if k <= 0.0 {
            return (0.0, 0.0);
        }
        // fire burns hottest in the middle and low down
        let low = (1.0 - (q.y + 1.0) * 0.35).clamp(0.0, 1.0);
        (self.density * k, (k * low).clamp(0.0, 1.0))
    }
}

/// The glow of fire at a heat 0..1: dark red at the edges, orange, yellow-white at the core.
pub fn fire_color(heat: f64) -> Vec3 {
    let h = heat.clamp(0.0, 1.0);
    let stops = [(0.0, v3(0.0, 0.0, 0.0)), (0.25, v3(0.55, 0.06, 0.0)), (0.55, v3(1.0, 0.42, 0.05)), (0.8, v3(1.0, 0.78, 0.25)), (1.0, v3(1.0, 0.97, 0.8))];
    for w in stops.windows(2) {
        if h <= w[1].0 {
            return w[0].1.lerp(w[1].1, (h - w[0].0) / (w[1].0 - w[0].0));
        }
    }
    stops[4].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thins_to_nothing_at_the_surface() {
        let v = Volume { fuzz: 0.0, ..Volume::default() };
        let centre = v.sample(&Shape::Sphere, Vec3::ZERO).0;
        let near_edge = v.sample(&Shape::Sphere, v3(0.97, 0.0, 0.0)).0;
        let outside = v.sample(&Shape::Sphere, v3(1.01, 0.0, 0.0)).0;
        assert!((centre - v.density).abs() < 1e-12);
        assert!(near_edge < centre * 0.1);
        assert_eq!(outside, 0.0);
        // a cube's surface is at 0.5 in its canonical space
        assert_eq!(v.sample(&Shape::Cube, v3(0.0, 0.51, 0.0)).0, 0.0);
    }

    #[test]
    fn presets_exist_and_fire_glows_hot_in_the_core() {
        for name in PRESETS {
            assert!(Volume::preset(name).is_some(), "{name}");
        }
        // whiter (more blue in the mix) toward the core
        assert!(fire_color(1.0).z > fire_color(0.4).z);
        assert_eq!(fire_color(0.0), Vec3::ZERO);
    }
}
