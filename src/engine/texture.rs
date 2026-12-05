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
    /// World space seen from three sides (above, front and side), blended by which way the
    /// surface faces: flat patterns stay sharp on cliffs instead of smearing down them.
    Triplanar,
}

impl Mapping {
    pub const ALL: [Mapping; 8] = [
        Mapping::Object,
        Mapping::World,
        Mapping::WorldTop,
        Mapping::Spherical,
        Mapping::Cylindrical,
        Mapping::Random,
        Mapping::Stretch,
        Mapping::Triplanar,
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
            Mapping::Triplanar => "World, from three sides",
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
    /// Bryce textures: the component's own 3x3 transform (rows), used instead of frequency
    /// and angles; its filter; and its phase warp.
    pub matrix: Option<[f64; 9]>,
    pub filter: Option<BryceFilter>,
    pub phase: Option<Phase>,
}

/// Bryce's value filter: `kind` 0-13 with its step count and two numbers.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BryceFilter {
    pub kind: u8,
    pub steps: i32,
    pub a: f64,
    pub b: f64,
}

impl BryceFilter {
    /// The filtered value. Some kinds use the surface's altitude and slope.
    pub fn apply(&self, v: f64, ctx: TexContext) -> f64 {
        let (a, b) = (self.a, self.b);
        let s = |x: f64| x * x * (3.0 - 2.0 * x);
        let (g0, g1, g2) = (ctx.slope, ctx.altitude, ctx.altitude);
        let x = match self.kind {
            0 => return v,
            // steps
            1 => {
                let x = a * v + b;
                let n = self.steps;
                if n <= 0 {
                    return 1.0;
                }
                return (0..n).map(|k| k as f64 / n as f64).find(|&k| x <= k).unwrap_or(1.0);
            }
            // sawtooth, rounded
            2 => return s((a * v + b).rem_euclid(1.0)),
            3 => b + ((a * v).sin() + 1.0) * 0.5,
            4 => {
                let x = (a * v + b).abs().clamp(0.0, 1.0);
                return if x >= 0.5 { x } else { (x + 0.5) * x };
            }
            5 => {
                let p = if a == 2.0 {
                    v * v
                } else if a == 0.5 {
                    v.max(0.0).sqrt()
                } else {
                    v.max(0.0).powf(a)
                };
                p + b
            }
            6 => {
                let x = (b + v) * a;
                return (-x * x).exp();
            }
            7 => a * v + b,
            // snow line
            8 => {
                let x = b * v + (g1 * 1.2 - self.steps as f64 * g0 * 0.5) * a;
                let f = (g1 - 0.33) * 4.0;
                if f <= 0.0 {
                    return 0.0;
                }
                if f < 1.0 {
                    f * x
                } else {
                    x
                }
            }
            9 => (a * g0 + b) * v,
            10 => (a * g1 + b) * v,
            11 => (a * g2 + b) * v,
            12 => return s(s((a * v + b).clamp(0.0, 1.0))),
            13 => {
                let f = (0.9 - self.steps as f64 * g0).max(0.0);
                return s(s(((a * v + b + g1) * f).clamp(0.0, 1.0)));
            }
            _ => return 0.0,
        };
        x.clamp(0.0, 1.0)
    }
}

/// Bryce's phase: the point is pushed along each axis by a noise of its own (3x3 transform,
/// shape, octaves), times `amount`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Phase {
    pub matrix: [f64; 9],
    pub basis: Basis,
    pub dim: u8,
    pub octaves: u32,
    pub combiner: Combiner,
    pub amount: f64,
}

fn mat(m: &[f64; 9], p: Vec3) -> Vec3 {
    v3(m[0] * p.x + m[1] * p.y + m[2] * p.z, m[3] * p.x + m[4] * p.y + m[5] * p.z, m[6] * p.x + m[7] * p.y + m[8] * p.z)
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
            matrix: None,
            filter: None,
            phase: None,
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

    /// The finest and the largest features this component makes, in mapped units (before the
    /// texture's scale): one unit of the basis, grown by each octave's shrink of the point.
    /// None for Bryce's matrix-driven components and for a flat basis.
    pub fn feature_range(&self) -> Option<(f64, f64)> {
        if self.matrix.is_some() || self.basis == Basis::Constant {
            return None;
        }
        let f = self.frequency;
        let (fmax, fmin) = (f.x.abs().max(f.y.abs()).max(f.z.abs()), f.x.abs().min(f.y.abs()).min(f.z.abs()));
        if fmax < 1e-9 {
            return None;
        }
        let fmin = fmin.max(fmax * 1e-3);
        let n = self.octaves.min(9) as i32;
        // how much each octave shrinks the point (so the features it adds are larger)
        let (fine, coarse) = match self.combiner {
            // starts coarse and doubles back up past the base
            Combiner::Ridged => (0.5, 2f64.powi((n - 1).max(1))),
            Combiner::Max => (1.0, 1.5f64.powi(n)),
            Combiner::Rotated => (1.0, (1.0 / 0.65f64).powi(n)),
            Combiner::Min => (1.0, (1.0 / 0.75f64).powi(n)),
            Combiner::Product => (1.0, (1.0 / 0.6f64).powi(n)),
            _ => (1.0, 2f64.powi(n)),
        };
        Some((fine / fmax, coarse / fmin))
    }

    /// Value 0..1 at a mapped point.
    pub fn value(&self, p: Vec3) -> f64 {
        self.value_at(p, TexContext { altitude: 0.5, slope: 0.0, footprint: 0.0 })
    }

    /// Value 0..1 at a mapped point, for a surface with this altitude and slope.
    pub fn value_at(&self, p: Vec3, ctx: TexContext) -> f64 {
        if let Some(m) = &self.matrix {
            let mut q = mat(m, p);
            if let Some(ph) = &self.phase {
                let n = |r: Vec3| noise::octaves(ph.basis, r, ph.dim, ph.octaves, ph.combiner);
                let r = mat(&ph.matrix, q);
                q.x += n(r) * ph.amount;
                if ph.dim >= 2 {
                    q.y += n(v3(r.y, r.z, r.x)) * ph.amount;
                }
                if ph.dim >= 3 {
                    q.z += n(v3(r.z, r.x, r.y)) * ph.amount;
                }
            }
            let stretch = (0..3).map(|r| v3(m[r * 3], m[r * 3 + 1], m[r * 3 + 2]).length()).fold(0.0, f64::max);
            let v = noise::octaves_fading(self.basis, q, self.dim, self.octaves, self.combiner, ctx.footprint * stretch);
            return match &self.filter {
                Some(f) => f.apply(v, ctx),
                None => v.clamp(0.0, 1.0),
            };
        }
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
        let v = noise::octaves_fading(self.basis, q, self.dim, self.octaves, self.combiner, ctx.footprint * self.frequency.max_comp().abs());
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
        let v = v.clamp(0.0, 1.0);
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
    /// Bryce textures: the last step, a filter on the combined value and a mix toward the
    /// texture's own colour ramp.
    #[serde(default)]
    pub output: Option<Output>,
    /// Changes over time on its own: churns and flows (procedural textures only).
    #[serde(default)]
    pub evolve: super::noise::Evolve,
    /// Large-scale variation: how much a slow noise shifts the colour lighter or darker and
    /// warmer or cooler across the land (0 = none), so a big terrain does not look repeated.
    #[serde(default)]
    pub macro_amount: f64,
    /// The size of that variation's patches, in metres.
    #[serde(default = "default_macro_size")]
    pub macro_size: f64,
    /// Smooth out pattern detail too fine for a pixel to show, so distant slopes do not
    /// shimmer.
    #[serde(default)]
    pub fade_detail: bool,
}

fn default_macro_size() -> f64 {
    150.0
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Output {
    pub filter: Option<BryceFilter>,
    /// The ramp's three colours (value 0, 0.5, 1), or one flat colour when `flat`.
    pub colours: [Vec3; 3],
    pub flat: bool,
    /// How far the colour moves toward the ramp: 0.25 usually, 1 to replace it.
    pub mix: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct TexSample {
    pub color: Vec3,
    pub value: f64,
}

/// Values the global blend terms take at a hit.
#[derive(Clone, Copy, Debug, Default)]
pub struct TexContext {
    pub altitude: f64,
    pub slope: f64,
    /// How wide one pixel of the picture is at the hit, in the texture's own units (0: no
    /// fading). Pattern detail much finer than this is smoothed toward its average instead of
    /// flickering from pixel to pixel.
    pub footprint: f64,
}

impl Texture {
    pub fn new(name: &str, components: Vec<Component>, blend: Blend, mapping: Mapping, scale: f64) -> Texture {
        Texture {
            name: name.to_string(),
            components,
            blend,
            mapping,
            scale,
            output: None,
            evolve: Default::default(),
            macro_amount: 0.0,
            macro_size: default_macro_size(),
            fade_detail: false,
        }
    }


    /// The finest and the largest features of the whole texture in world units (metres), for
    /// mappings laid out in world units (World, World top, Object). None for the others, whose
    /// size depends on the object's shape.
    pub fn feature_range(&self) -> Option<(f64, f64)> {
        if !matches!(self.mapping, Mapping::World | Mapping::WorldTop | Mapping::Triplanar | Mapping::Object) {
            return None;
        }
        let s = self.scale.max(1e-6);
        let mut out: Option<(f64, f64)> = None;
        for c in &self.components {
            if let Some((a, b)) = c.feature_range() {
                out = Some(match out {
                    Some((x, y)) => (x.min(a * s), y.max(b * s)),
                    None => (a * s, b * s),
                });
            }
        }
        out
    }

    /// The scale that makes the texture's largest features about a quarter of `size` across.
    pub fn scale_to_fit(&self, size: f64) -> Option<f64> {
        let (_, big) = self.feature_range_unscaled()?;
        Some((size * 0.25 / big).clamp(0.01, 1000.0))
    }

    fn feature_range_unscaled(&self) -> Option<(f64, f64)> {
        let mut t = self.clone();
        t.scale = 1.0;
        t.feature_range()
    }

    /// The texture at a hit: mapped, evaluated, and with its large-scale variation. `normal`
    /// is the world normal (for the three-sided mapping); `pixel` how wide a pixel is there in
    /// world units (used only when the texture fades fine detail).
    pub fn sample(&self, world: Vec3, local: Vec3, size: Vec3, normal: Vec3, ctx: TexContext, pixel: f64) -> TexSample {
        let ctx = TexContext { footprint: if self.fade_detail { pixel / self.scale.max(1e-6) } else { 0.0 }, ..ctx };
        let mut ts = if self.mapping == Mapping::Triplanar {
            self.triplanar(world, normal, ctx)
        } else {
            self.eval(self.map(world, local, size), ctx)
        };
        if self.macro_amount > 0.0 {
            ts.color = self.macro_tint(ts.color, world);
        }
        ts
    }

    /// Flat views from above, the front and the side, weighted by how squarely the surface
    /// faces each (sharpened, so most points use one view and edges two). Views with little weight are
    /// skipped: flat ground costs one lookup.
    fn triplanar(&self, world: Vec3, normal: Vec3, ctx: TexContext) -> TexSample {
        let s = 1.0 / self.scale.max(1e-6);
        let p = world * s;
        let w = |c: f64| c.abs().powi(6);
        let raw = [w(normal.y), w(normal.z), w(normal.x)];
        let total: f64 = raw.iter().sum::<f64>().max(1e-12);
        let mut weights = raw.map(|x| x / total);
        for x in &mut weights {
            if *x < 0.08 {
                *x = 0.0;
            }
        }
        let total: f64 = weights.iter().sum::<f64>().max(1e-12);
        // each view's plane, with the up axis kept as the pattern's up on the walls; the views
        // are offset so their patterns do not line up where they meet
        let planes = [v3(p.x, p.z, 0.0), v3(p.x, p.y, 0.0) + v3(31.7, 0.0, 0.0), v3(p.z, p.y, 0.0) + v3(-57.3, 0.0, 0.0)];
        let mut acc = TexSample { color: Vec3::ZERO, value: 0.0 };
        for (q, wt) in planes.iter().zip(weights) {
            if wt == 0.0 {
                continue;
            }
            let t = self.eval(*q, ctx);
            acc.color = acc.color + t.color * (wt / total);
            acc.value += t.value * (wt / total);
        }
        acc
    }

    /// Shift a colour by the slow large-scale noise at a world point: lighter or darker, and
    /// a little warmer or cooler.
    fn macro_tint(&self, c: Vec3, world: Vec3) -> Vec3 {
        let p = world * (1.0 / self.macro_size.max(0.01));
        // two layers of smooth noise (patches about the chosen size, with smaller ones on
        // top), stretched to about -1..1
        let broad = |q: Vec3| ((noise::smooth3(q) * 0.65 + noise::smooth3(q * 2.3 + v3(5.1, 2.2, 8.7)) * 0.35 - 0.5) * 3.5).clamp(-1.0, 1.0);
        let light = broad(p);
        let warm = broad(p * 0.8 + v3(41.3, 7.9, 23.1));
        let a = self.macro_amount.clamp(0.0, 1.0);
        let tint = v3(1.0 + 0.15 * warm, 1.0 + 0.03 * warm, 1.0 - 0.15 * warm);
        (c * (1.0 + 0.45 * a * light)).mul_elem(Vec3::ONE.lerp(tint, a))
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
            // without the surface's facing (swatches, thumbnails): a plain solid texture
            Mapping::Triplanar => world * s,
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
        if self.evolve.active() {
            // the pattern moves along the flow: look up where it came from
            let p = p - self.evolve.shift();
            return self.evolve.with(|| self.eval_now(p, ctx));
        }
        self.eval_now(p, ctx)
    }

    /// The texture at `p` as its pattern is at this moment.
    fn eval_now(&self, p: Vec3, ctx: TexContext) -> TexSample {
        let mut it = self.components.iter();
        let Some(first) = it.next() else {
            return TexSample { color: Vec3::splat(0.5), value: 0.5 };
        };
        let va = first.value_at(p, ctx);
        let mut acc = TexSample { color: first.color(va), value: va };
        for (k, comp) in it.enumerate() {
            // offset each component a little so identical settings do not coincide (Bryce
            // textures carry their own transforms)
            let at = if comp.matrix.is_some() { p } else { p + v3(17.1, 3.3, 9.7) * (k as f64 + 1.0) };
            let vb = comp.value_at(at, ctx);
            let b = TexSample { color: comp.color(vb), value: vb };
            acc = combine(self.blend, acc, b, p, ctx);
        }
        if let Some(out) = &self.output {
            if let Some(f) = &out.filter {
                acc.value = f.apply(acc.value, ctx);
            }
            let c = if out.flat {
                out.colours[0]
            } else {
                let v = acc.value.clamp(0.0, 1.0);
                if v < 0.5 {
                    out.colours[0].lerp(out.colours[1], v * 2.0)
                } else {
                    out.colours[1].lerp(out.colours[2], (v - 0.5) * 2.0)
                }
            };
            acc.color = acc.color.lerp(c, out.mix);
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

#[cfg(test)]
mod feature_size_tests {
    use super::*;

    fn smooth(octaves: u32, scale: f64, mapping: Mapping) -> Texture {
        Texture::new("t", vec![Component { basis: Basis::Smooth, octaves, ..Default::default() }], Blend::Average, mapping, scale)
    }

    #[test]
    fn features_grow_with_scale_and_octaves() {
        // the wallpaper's cloud deck: scale 60 with 6 octaves gives blobs kilometres across
        let (small, big) = smooth(6, 60.0, Mapping::WorldTop).feature_range().unwrap();
        assert!((small - 60.0).abs() < 1e-9 && (big - 3840.0).abs() < 1e-6, "{small} {big}");
        let (s2, b2) = smooth(6, 0.4, Mapping::WorldTop).feature_range().unwrap();
        assert!((s2 - 0.4).abs() < 1e-9 && (b2 - 25.6).abs() < 1e-9);
        // shapes that follow the object give no size
        assert!(smooth(4, 1.0, Mapping::Spherical).feature_range().is_none());
    }

    #[test]
    fn fit_to_object_makes_the_largest_features_a_quarter_of_it() {
        let mut t = smooth(5, 1.0, Mapping::Object);
        t.scale = t.scale_to_fit(40.0).unwrap();
        let (_, big) = t.feature_range().unwrap();
        assert!((big - 10.0).abs() < 1e-9, "{big}");
    }

    #[test]
    fn the_size_is_real_the_pattern_repeats_its_largest_features_at_that_size() {
        // sampled along a line, the texture barely changes over a hundredth of its largest
        // feature, and changes clearly over the largest feature
        let t = smooth(5, 2.0, Mapping::World);
        let (_, big) = t.feature_range().unwrap();
        let ctx = TexContext { altitude: 0.5, slope: 0.0, ..Default::default() };
        let at = |x: f64| t.eval(t.map(v3(x, 0.3, 0.7), v3(x, 0.3, 0.7), Vec3::ONE), ctx).value;
        let (mut near, mut far) = (0.0, 0.0);
        for k in 0..200 {
            let x = k as f64 * big * 0.37;
            near += (at(x) - at(x + big * 0.01)).abs();
            far += (at(x) - at(x + big)).abs();
        }
        assert!(far > near * 5.0, "near {near} far {far}");
    }
}

#[cfg(test)]
mod landscape_mapping_tests {
    use super::*;

    fn tiles() -> Texture {
        let c = Component { basis: Basis::Squares, dim: 2, octaves: 0, frequency: Vec3::splat(3.0), ..Default::default() };
        Texture::new("t", vec![c], Blend::Average, Mapping::Triplanar, 1.0)
    }

    #[test]
    fn three_sided_mapping_uses_the_view_the_surface_faces() {
        let t = tiles();
        let ctx = TexContext::default();
        let p = v3(1.3, 2.7, -0.4);
        // flat ground: only the view from above
        let up = t.sample(p, p, Vec3::ONE, Vec3::Y, ctx, 0.0);
        assert_eq!(up.value, t.eval(v3(p.x, p.z, 0.0), ctx).value);
        // a wall facing along z: the front view, which keeps the pattern's up as the world's
        let wall = t.sample(p, p, Vec3::ONE, Vec3::Z, ctx, 0.0);
        assert_eq!(wall.value, t.eval(v3(p.x, p.y, 0.0) + v3(31.7, 0.0, 0.0), ctx).value);
        // on a wall, moving up changes the pattern the way moving across does on the ground
        // (the top view would smear: no change going up)
        let smear = |m: Mapping| {
            let mut t = tiles();
            t.mapping = m;
            (0..200).filter(|k| {
                let a = v3(0.37, *k as f64 * 0.05, 0.0);
                let wa = t.sample(a, a, Vec3::ONE, Vec3::Z, ctx, 0.0).value;
                let wb = t.sample(a + v3(0.0, 0.05, 0.0), a, Vec3::ONE, Vec3::Z, ctx, 0.0).value;
                (wa - wb).abs() > 1e-9
            }).count()
        };
        assert_eq!(smear(Mapping::WorldTop), 0);
        assert!(smear(Mapping::Triplanar) > 10);
    }

    #[test]
    fn large_scale_variation_is_off_by_default_and_varies_when_on() {
        let mut t = Texture::new("t", vec![Component::default()], Blend::Average, Mapping::World, 1.0);
        let ctx = TexContext::default();
        let at = |t: &Texture, x: f64| t.sample(v3(x, 0.0, 3.0), Vec3::ZERO, Vec3::ONE, Vec3::Y, ctx, 0.0).color;
        assert_eq!(at(&t, 40.0), t.eval(v3(40.0, 0.0, 3.0), ctx).color);
        t.macro_amount = 1.0;
        t.macro_size = 50.0;
        let ratios: Vec<f64> = (0..40).map(|k| {
            let x = k as f64 * 37.0;
            let mut plain = t.clone();
            plain.macro_amount = 0.0;
            at(&t, x).y / at(&plain, x).y.max(1e-9)
        }).collect();
        let (lo, hi) = ratios.iter().fold((f64::MAX, f64::MIN), |(a, b), &r| (a.min(r), b.max(r)));
        assert!(hi - lo > 0.3, "brightness only ranges {lo}..{hi}");
    }

    #[test]
    fn detail_too_fine_for_a_pixel_fades_to_its_average() {
        let p = v3(3.3, 1.2, 0.7);
        let sharp = noise::octaves(Basis::Smooth, p, 3, 4, Combiner::Standard);
        assert_eq!(noise::octaves_fading(Basis::Smooth, p, 3, 4, Combiner::Standard, 0.0), sharp);
        // a pixel far bigger than even the largest octave: just the average
        assert!((noise::octaves_fading(Basis::Smooth, p, 3, 4, Combiner::Standard, 1e4) - 0.5).abs() < 1e-12);
        assert!((noise::octaves_fading(Basis::Cells, p, 3, 2, Combiner::Max, 1e4) - 0.5).abs() < 1e-12);
        // a pixel spanning only the finest octave keeps the larger ones
        let some = noise::octaves_fading(Basis::Smooth, p, 3, 4, Combiner::Standard, 2.0);
        assert!(some != 0.5 && some != sharp);
    }
}
