//! Procedural solid textures ( evaluate one component combine,
//! mapping). A texture has up to three noise components A, B, C; each gives a value
//! 0..1 and a colour from its ramp; components are combined by a blend mode.

use super::math::{smoothstep, v3, Vec3};
use super::noise::{self, Basis, Combiner};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Mapping {
    /// 0: object space, sized to the object's box.
    Object,
    /// 1: world space.
    World,
    /// 4: world space projected onto the horizontal plane.
    WorldTop,
    /// 5: spherical around the object centre.
    Spherical,
    /// 6: cylindrical around the object's Y axis.
    Cylindrical,
    /// 8: random, through the rotated fractal at 10x scale.
    Random,
    /// Object space that grows with the object (Bryce's object space): every object is
    /// treated as 10 units across, so a big one shows the same pattern, larger.
    Stretch,
}

impl Mapping {
    pub const ALL: [Mapping; 7] = [
        Mapping::Object,
        Mapping::World,
        Mapping::WorldTop,
        Mapping::Spherical,
        Mapping::Cylindrical,
        Mapping::Random,
        Mapping::Stretch,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Mapping::Object => "Object space",
            Mapping::World => "World space",
            Mapping::WorldTop => "World top",
            Mapping::Spherical => "Spherical",
            Mapping::Cylindrical => "Cylindrical",
            Mapping::Random => "Random",
            Mapping::Stretch => "Object space, grows with object",
        }
    }
}

/// How the components' values / colours are merged.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Blend {
    Average,
    Multiply,
    Max,
    Min,
    /// clamp(A + B - 0.5)
    Add,
    /// clamp(A - B)
    Subtract,
    Overlay,
    Difference,
    /// lerp(A, B) by A's value
    ByA,
    /// lerp(A, B) by B's value
    ByB,
    /// lerp(A, B) by the surface altitude
    Altitude,
    /// lerp(A, B) by the surface slope
    Slope,
    /// lerp(A, B) by a random fractal mask
    Random,
    /// lerp(A, B) by clamp(3 (A - B))
    Steep,
}

impl Blend {
    pub const ALL: [Blend; 14] = [
        Blend::Average,
        Blend::Multiply,
        Blend::Max,
        Blend::Min,
        Blend::Add,
        Blend::Subtract,
        Blend::Overlay,
        Blend::Difference,
        Blend::ByA,
        Blend::ByB,
        Blend::Altitude,
        Blend::Slope,
        Blend::Random,
        Blend::Steep,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Blend::Average => "Average",
            Blend::Multiply => "Multiply",
            Blend::Max => "Maximum",
            Blend::Min => "Minimum",
            Blend::Add => "Add",
            Blend::Subtract => "Subtract",
            Blend::Overlay => "Overlay",
            Blend::Difference => "Difference",
            Blend::ByA => "Blend by A",
            Blend::ByB => "Blend by B",
            Blend::Altitude => "Blend by altitude",
            Blend::Slope => "Blend by slope",
            Blend::Random => "Random blend",
            Blend::Steep => "Hard edge A>B",
        }
    }
}

/// One noise component (A, B or C).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Component {
    pub basis: Basis,
    /// 1, 2 or 3 axes.
    pub dim: u8,
    /// Extra octaves 0..9.
    pub octaves: u32,
    pub combiner: Combiner,
    /// Per-axis frequency.
    pub frequency: Vec3,
    /// Orientation angles A, B in degrees.
    pub angle: (f64, f64),
    /// Phase warp: displaces the sample point by noise before evaluation.
    pub warp: f64,
    /// Filter: values are remapped through gain/bias and a [low, high] window.
    pub low: f64,
    pub high: f64,
    pub gain: f64,
    /// Colour ramp.
    pub color_a: Vec3,
    pub color_b: Vec3,
    /// A middle colour for the ramp (at value 0.5), making three stops.
    pub color_mid: Option<Vec3>,
    /// A straight-line filter instead of the gain / window one: value × slope + offset,
    /// clamped to 0..1.
    pub linear: Option<(f64, f64)>,
}

impl Default for Component {
    fn default() -> Self {
        Component {
            basis: Basis::Smooth,
            dim: 3,
            octaves: 4,
            combiner: Combiner::Standard,
            frequency: Vec3::splat(1.0),
            angle: (0.0, 0.0),
            warp: 0.0,
            low: 0.0,
            high: 1.0,
            gain: 0.5,
            color_a: v3(0.2, 0.2, 0.2),
            color_b: v3(0.8, 0.8, 0.8),
            color_mid: None,
            linear: None,
        }
    }
}

impl Component {
    fn transform(&self, p: Vec3) -> Vec3 {
        let (a, b) = (self.angle.0.to_radians(), self.angle.1.to_radians());
        let (sa, ca) = a.sin_cos();
        let (sb, cb) = b.sin_cos();
        // orientation matrix built from two angles, then per-axis frequency
        let x = ca * p.x + sa * cb * p.y - sa * sb * p.z;
        let y = -sa * p.x + ca * cb * p.y + ca * sb * p.z;
        let z = sb * p.y + cb * p.z;
        v3(x * self.frequency.x, y * self.frequency.y, z * self.frequency.z)
    }

    /// Value 0..1 at a mapped point.
    pub fn value(&self, p: Vec3) -> f64 {
        let mut q = self.transform(p);
        if self.warp != 0.0 {
            // phase warp
            let w = v3(
                noise::smooth3(q * 0.5 + v3(3.1, 0.0, 0.0)),
                noise::smooth3(q * 0.5 + v3(0.0, 7.3, 0.0)),
                noise::smooth3(q * 0.5 + v3(0.0, 0.0, 11.7)),
            ) * 2.0
                - Vec3::ONE;
            q = q + w * (self.warp * 2.0);
        }
        let v = noise::octaves(self.basis, q, self.dim, self.octaves, self.combiner);
        self.filter(v)
    }

    /// Filter: gain curve then a soft [low, high] window.
    fn filter(&self, v: f64) -> f64 {
        if let Some((slope, offset)) = self.linear {
            return (v * slope + offset).clamp(0.0, 1.0);
        }
        let g = super::math::gain(self.gain.clamp(0.01, 0.99), v.clamp(0.0, 1.0));
        if self.high > self.low {
            smoothstep(self.low, self.high, g)
        } else {
            g
        }
    }

    pub fn color(&self, v: f64) -> Vec3 {
        match self.color_mid {
            Some(m) if v < 0.5 => self.color_a.lerp(m, v * 2.0),
            Some(m) => m.lerp(self.color_b, (v - 0.5) * 2.0),
            None => self.color_a.lerp(self.color_b, v),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Texture {
    pub name: String,
    pub components: Vec<Component>,
    pub blend: Blend,
    pub mapping: Mapping,
    /// Overall scale: mapped points are divided by this.
    pub scale: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct TexSample {
    pub color: Vec3,
    pub value: f64,
}

/// Values the global blend terms take at a hit.
#[derive(Clone, Copy, Debug)]
pub struct TexContext {
    pub altitude: f64,
    pub slope: f64,
}

impl Texture {
    pub fn new(name: &str, components: Vec<Component>, blend: Blend, mapping: Mapping, scale: f64) -> Texture {
        Texture {
            name: name.to_string(),
            components,
            blend,
            mapping,
            scale,
        }
    }

    /// Map a hit to texture space. `local` is the canonical local point, `size` the object's world size,
    /// `world` the world point.
    pub fn map(&self, world: Vec3, local: Vec3, size: Vec3) -> Vec3 {
        let s = 1.0 / self.scale.max(1e-6);
        match self.mapping {
            Mapping::Object => local.mul_elem(size) * s,
            Mapping::Stretch => local * (5.0 * s),
            Mapping::World => world * s,
            Mapping::WorldTop => v3(world.x, world.z, 0.0) * s,
            Mapping::Spherical => {
                let l = local.normalized();
                let u = (-l.x).atan2(l.z) / std::f64::consts::TAU;
                let v = (std::f64::consts::PI - l.y.clamp(-1.0, 1.0).acos()) / std::f64::consts::PI;
                v3(u * 8.0, v * 4.0, 0.0) * (s * size.max_comp() * 0.25)
            }
            Mapping::Cylindrical => {
                let u = (-local.x).atan2(local.z) / std::f64::consts::TAU;
                v3(u * 8.0, (local.y + 1.0) * 2.0, 0.0) * (s * size.max_comp() * 0.25)
            }
            Mapping::Random => {
                let p = world * s;
                v3(
                    noise::rotated_fractal(p * 10.0) * 10.0,
                    noise::rotated_fractal(v3(p.y, p.x, -p.z) * 10.0) * 10.0,
                    0.0,
                )
            }
        }
    }

    pub fn eval(&self, p: Vec3, ctx: TexContext) -> TexSample {
        let mut it = self.components.iter();
        let Some(first) = it.next() else {
            return TexSample { color: Vec3::splat(0.5), value: 0.5 };
        };
        let va = first.value(p);
        let mut acc = TexSample { color: first.color(va), value: va };
        for (k, comp) in it.enumerate() {
            // offset each component a little so identical settings do not coincide
            let vb = comp.value(p + v3(17.1, 3.3, 9.7) * (k as f64 + 1.0));
            let b = TexSample { color: comp.color(vb), value: vb };
            acc = combine(self.blend, acc, b, p, ctx);
        }
        acc
    }
}

fn combine(mode: Blend, a: TexSample, b: TexSample, p: Vec3, ctx: TexContext) -> TexSample {
    let lerp = |t: f64| {
        let t = t.clamp(0.0, 1.0);
        TexSample {
            color: a.color.lerp(b.color, t),
            value: a.value + (b.value - a.value) * t,
        }
    };
    let both = |f: &dyn Fn(f64, f64) -> f64| TexSample {
        color: v3(f(a.color.x, b.color.x), f(a.color.y, b.color.y), f(a.color.z, b.color.z)),
        value: f(a.value, b.value),
    };
    match mode {
        Blend::Average => both(&|x, y| (x + y) * 0.5),
        Blend::Multiply => both(&|x, y| x * y),
        Blend::Max => {
            if b.value > a.value {
                b
            } else {
                a
            }
        }
        Blend::Min => {
            if b.value < a.value {
                b
            } else {
                a
            }
        }
        Blend::Add => both(&|x, y| (x + y - 0.5).clamp(0.0, 1.0)),
        Blend::Subtract => both(&|x, y| (x - y).clamp(0.0, 1.0)),
        Blend::Overlay => both(&|x, y| if x >= 0.5 { 1.0 - 2.0 * (1.0 - x) * (1.0 - y) } else { 2.0 * x * y }),
        Blend::Difference => both(&|x, y| (y - x).abs()),
        Blend::ByA => lerp(a.value),
        Blend::ByB => lerp(b.value),
        Blend::Altitude => lerp(ctx.altitude),
        Blend::Slope => lerp(smoothstep(0.25, 0.6, ctx.slope)),
        Blend::Random => {
            let m = noise::rotated_fractal(v3(p.x * 0.125, p.y * 0.25, p.z * 0.125));
            lerp(smoothstep(0.0, 1.0, smoothstep(0.3, 0.7, m)))
        }
        Blend::Steep => lerp(3.0 * (a.value - b.value)),
    }
}
