//! Shading, direct lighting, shadow rays and
//! refraction, with picture maps and glow. See MECHANICS.md "Shading".

use super::geometry::{Hit, World};
use super::math::{Ray, Rng, Vec3};
use super::image_map::{self, ShapeFamily};
use super::math::v3;
use super::scene::{LightKind, Material, Object, Shape};
use super::texture::TexContext;

mod path;
pub use path::trace_path;

/// tmin for every secondary and shadow ray.
pub const RAY_EPS: f64 = 1e-4;
/// A secondary ray is traced only when its mean weight exceeds this.
pub const MIN_WEIGHT: f64 = 0.001;
/// Shadow rays through transparent occluders stop after this many surfaces.
pub const SHADOW_DEPTH: usize = 100;
/// Distance tint inside a transparent medium: d = min(1, 0.03 t^2).
pub const MEDIUM_TINT_K: f64 = 0.03;
/// Bump strength factor: k = bump * 20.
pub const BUMP_K: f64 = 20.0;
/// Sky light weight: (diffuse + ambient) * 0.5 * N.y.
pub const SKY_LIGHT_K: f64 = 0.5;
/// Light distance is |L - P| + 1.
pub const LIGHT_DIST_BIAS: f64 = 1.0;

pub struct Sample {
    pub color: Vec3,
    pub object_id: u8,
}

/// Evaluated material at a hit point.
struct Surface {
    diffuse_rgb: Vec3,
    ambient_rgb: Vec3,
    spec_rgb: Vec3,
    transmit_rgb: Vec3,
    diffuse: f64,
    ambient: f64,
    specular: f64,
    exponent: f64,
    metallic: f64,
    transparency: f64,
    reflection: f64,
    ior: f64,
    normal: Vec3,
    receive_shadows: bool,
    /// Light given off by the surface itself.
    emission: Vec3,
    fresnel: bool,
}

fn object_size(world: &World, hit: &Hit) -> Vec3 {
    world.object(hit).transform.scale
}

fn surface(world: &World, hit: &Hit) -> Surface {
    let obj = world.object(hit);
    let m = world.material(hit);
    let mut s = Surface {
        diffuse_rgb: m.diffuse_color,
        ambient_rgb: m.ambient_color,
        spec_rgb: m.specular_color,
        transmit_rgb: m.transparent_color,
        diffuse: m.diffuse,
        ambient: m.ambient,
        specular: m.specular,
        exponent: m.specular_exponent,
        metallic: m.metallic,
        transparency: m.transparency,
        reflection: m.reflection,
        ior: m.refraction,
        normal: hit.normal,
        receive_shadows: m.receive_shadows,
        emission: m.glow_color * m.glow,
        fresnel: m.fresnel,
    };
    // melted metaballs blend their colours and finish by how much of each makes the surface
    if hit.mix[0].1 > 0.0 {
        let (mut d, mut a, mut sp) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
        let (mut refl, mut spec, mut tr) = (0.0, 0.0, 0.0);
        for &(o, w) in hit.mix.iter().filter(|x| x.1 > 0.0) {
            let w = w as f64;
            let mm = &world.scene.objects[o].material;
            d += mm.diffuse_color * w;
            a += mm.ambient_color * w;
            sp += mm.specular_color * w;
            refl += mm.reflection * w;
            spec += mm.specular * w;
            tr += mm.transparency * w;
        }
        s.diffuse_rgb = d;
        s.ambient_rgb = a;
        s.spec_rgb = sp;
        s.reflection = refl;
        s.specular = spec;
        s.transparency = tr;
    }
    if let Some(c) = hit.vertex_color {
        s.diffuse_rgb = s.diffuse_rgb.mul_elem(c);
        s.ambient_rgb = s.ambient_rgb.mul_elem(c);
        // glowing particles (sparks, embers) glow in their own colours too
        s.emission = s.emission.mul_elem(c);
    }
    // terrain altitude gradient colour (shader, hfld branch)
    if let Shape::Terrain(hf) = &obj.shape {
        if hf.use_gradient && !(m.texture.is_some() && m.tex_diffuse) && !(m.texture_b.is_some() && m.tex_b.diffuse) {
            let c = hf.gradient_color(hit.altitude);
            s.diffuse_rgb = c;
            s.ambient_rgb = c;
        }
    }
    // the first texture, then the second over it
    let first = super::scene::TexUse { diffuse: m.tex_diffuse, ambient: m.tex_ambient, bump: m.tex_bump, amounts: m.tex_amounts };
    for (tex, u) in [(m.texture.as_ref(), first), (m.texture_b.as_ref(), m.tex_b)] {
        let Some(tex) = tex else { continue };
        let size = object_size(world, hit);
        let ctx = TexContext {
            altitude: hit.altitude,
            slope: 1.0 - hit.normal.y.abs(),
            footprint: 0.0,
        };
        // how wide a pixel is here (for textures that fade detail too fine to see)
        let pixel = if tex.fade_detail { (hit.point - world.scene.camera.position).length() * world.pixel } else { 0.0 };
        let ts = tex.sample(hit.point, hit.local, size, hit.normal, ctx, pixel);
        if u.diffuse {
            s.diffuse_rgb = ts.color;
        }
        if u.ambient {
            s.ambient_rgb = ts.color;
        }
        // amounts that follow the texture: the setting times the texture's value
        let (a, v) = (u.amounts, ts.value.clamp(0.0, 1.0));
        if a.diffuse {
            s.diffuse *= v;
        }
        if a.ambient {
            s.ambient *= v;
        }
        if a.specular {
            s.specular *= v;
        }
        if a.metallic {
            s.metallic *= v;
        }
        if a.transparency {
            s.transparency *= v;
        }
        if a.reflection {
            s.reflection *= v;
        }
        if a.cut_out {
            cut_out(&mut s, v);
        }
        if u.bump && m.bump != 0.0 {
            // gradient from three nudged samples, normalised by sqrt(0.5/(oct+1) + |g|^2)
            let e = 0.01 * tex.scale.max(1e-6);
            let probe = |dp: Vec3| {
                tex.sample(hit.point + dp, hit.local + dp * (1.0 / size.max_comp().max(1e-9)), size, hit.normal, ctx, pixel).value
            };
            let g = Vec3 {
                x: probe(Vec3::X * e) - ts.value,
                y: probe(Vec3::Y * e) - ts.value,
                z: probe(Vec3::Z * e) - ts.value,
            };
            let oct = tex.components.first().map_or(4, |c| c.octaves) as f64;
            let g = g / (0.5 / (oct + 1.0) + g.length_sq()).sqrt();
            let k = m.bump * BUMP_K;
            if k.abs() > 1e-10 {
                // N' = normalize(N - k g)
                s.normal = (s.normal - g * k).normalized();
            }
        }
    }
    if let Some(ls) = m.landscape.as_ref().filter(|l| !l.layers.is_empty()) {
        let data = match &obj.shape {
            Shape::Terrain(hf) => Some(hf.maps().at(hit.local.x + 0.5, hit.local.z + 0.5)),
            _ => None,
        };
        let place = super::landscape::Place {
            world: hit.point,
            local: hit.local,
            size: object_size(world, hit),
            normal: hit.normal,
            altitude: hit.altitude,
            data,
            sun_azimuth: world.scene.sky.sun_azimuth,
            pixel: (hit.point - world.scene.camera.position).length() * world.pixel,
        };
        let p = ls.paint(&place, s.diffuse_rgb, s.specular, s.reflection);
        s.diffuse_rgb = p.color;
        s.ambient_rgb = p.color;
        s.specular = p.specular;
        s.reflection = p.reflection;
        s.emission = s.emission + p.glow;
        if p.tilt.length_sq() > 1e-20 {
            s.normal = (s.normal - p.tilt).normalized();
        }
    }
    if m.maps.any_surface() {
        apply_maps(world, hit, obj, m, &mut s);
    }
    // foam on wave crests: white, rough and opaque
    if let Some(wf) = world.prepared(hit.object).and_then(|p| p.waves.as_ref()) {
        let f = wf.foam_at(hit.point.x, hit.point.z);
        if f > 0.0 {
            let c = wf.foam_color();
            s.diffuse_rgb = s.diffuse_rgb.lerp(c, f);
            s.ambient_rgb = s.ambient_rgb.lerp(c, f);
            s.diffuse = s.diffuse + (0.9 - s.diffuse).max(0.0) * f;
            s.ambient = s.ambient + (0.5 - s.ambient).max(0.0) * f;
            s.reflection *= 1.0 - f;
            s.transparency *= 1.0 - f;
            s.specular *= 1.0 - 0.8 * f;
        }
    }
    s
}

/// Which automatic picture projection suits a shape.
fn family(shape: &Shape) -> ShapeFamily {
    match shape {
        Shape::Sphere | Shape::Blob(_) => ShapeFamily::Round,
        Shape::Cylinder | Shape::Cone | Shape::Torus { .. } => ShapeFamily::Tube,
        Shape::Cube | Shape::Pyramid | Shape::Mesh(_) | Shape::Instances(_) => ShapeFamily::Boxy,
        Shape::Disc | Shape::Square | Shape::Terrain(_) => ShapeFamily::Flat,
        Shape::Plane => ShapeFamily::Infinite,
    }
}

/// Canonical local point -> the -1..1 box the projections work in.
fn fit(shape: &Shape, l: Vec3) -> Vec3 {
    match shape {
        Shape::Cube => l * 2.0,
        Shape::Terrain(_) => v3(l.x * 2.0, l.y * 2.0 - 1.0, l.z * 2.0),
        _ => l,
    }
}

/// Make the surface partly see-through like a cut-out (alpha 1 = solid, 0 = gone).
fn cut_out(s: &mut Surface, alpha: f64) {
    let a = alpha.clamp(0.0, 1.0);
    if a >= 0.999 {
        return;
    }
    s.diffuse *= a;
    s.ambient *= a;
    s.specular *= a;
    s.reflection *= a;
    s.emission = s.emission * a;
    s.transparency = 1.0 - a * (1.0 - s.transparency);
    s.transmit_rgb = Vec3::ONE.lerp(s.transmit_rgb, a);
    if a < 0.5 {
        s.ior = 1.0;
    }
}

/// Pictures of a material: colour, shine, reflection, transparency, glow, bump and normals.
fn apply_maps(world: &World, hit: &Hit, obj: &Object, m: &Material, s: &mut Surface) {
    let maps = &m.maps;
    let Some(prep) = world.prepared(hit.object) else { return };
    let fam = family(&obj.shape);
    let uv_at = |local: Vec3, wp: Vec3| maps.uv(fam, fit(&obj.shape, local), hit.local_normal, hit.uv, wp);
    let (u, v) = uv_at(hit.local, hit.point);
    if let Some(slot) = &maps.color {
        if let Some(c) = slot.rgba(u, v) {
            let k = slot.strength.clamp(0.0, 1.0);
            let col = v3(c[0] as f64, c[1] as f64, c[2] as f64);
            let col = match hit.vertex_color {
                Some(vc) => col.mul_elem(vc),
                None => col,
            };
            s.diffuse_rgb = s.diffuse_rgb.lerp(col, k);
            s.ambient_rgb = s.ambient_rgb.lerp(col, k);
            if c[3] < 0.999 {
                cut_out(s, 1.0 - (1.0 - c[3] as f64) * k);
            }
        }
    }
    if let Some(slot) = &maps.specular {
        if let Some(x) = slot.value(u, v) {
            s.specular += (x - s.specular) * slot.strength.clamp(0.0, 1.0);
        }
    }
    if let Some(slot) = &maps.reflection {
        if let Some(x) = slot.value(u, v) {
            s.reflection += (x - s.reflection) * slot.strength.clamp(0.0, 1.0);
        }
    }
    if let Some(slot) = &maps.transparency {
        if let Some(x) = slot.value(u, v) {
            cut_out(s, 1.0 - x * slot.strength.clamp(0.0, 1.0));
        }
    }
    if let Some(slot) = &maps.glow {
        if let Some(c) = slot.color(u, v) {
            s.emission += c * slot.strength;
        }
    }
    if maps.bump.is_none() && maps.normal.is_none() {
        return;
    }
    // surface frame: n, t (u grows), b (v grows)
    let n = s.normal;
    let e = 1e-3;
    let wrap = |d: f64, tile: f64| {
        let t = tile.abs().max(1e-9);
        if d > 0.5 * t {
            d - t
        } else if d < -0.5 * t {
            d + t
        } else {
            d
        }
    };
    let mut gu = Vec3::ZERO;
    let mut gv = Vec3::ZERO;
    for (k, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
        let dl = axis * e;
        let (u2, v2) = uv_at(hit.local + dl, hit.point + prep.m.mul_vec(dl));
        let du = wrap(u2 - u, maps.tile.0) / e;
        let dv = wrap(v2 - v, maps.tile.1) / e;
        match k {
            0 => {
                gu.x = du;
                gv.x = dv;
            }
            1 => {
                gu.y = du;
                gv.y = dv;
            }
            _ => {
                gu.z = du;
                gv.z = dv;
            }
        }
    }
    let mut t = if hit.tangent.length_sq() > 1e-20 { hit.tangent } else { prep.nm.mul_vec(gu) };
    t = t - n * n.dot(t);
    if t.length_sq() < 1e-20 {
        t = n.any_orthonormal().0;
    }
    let t = t.normalized();
    let mut b = n.cross(t);
    let gvw = prep.nm.mul_vec(gv);
    if gvw.length_sq() > 1e-20 && b.dot(gvw) < 0.0 {
        b = -b;
    }
    if let Some(slot) = &maps.bump {
        if let Some((pw, ph)) = image_map::with_picture(&slot.path, |pic| (pic.width, pic.height)) {
            let du = 1.0 / pw as f64;
            let dv = 1.0 / ph as f64;
            let h = |a: f64, c: f64| slot.value(a, c).unwrap_or(0.0);
            let h0 = h(u, v);
            let dhdu = (h(u + du, v) - h0) / du;
            let dhdv = (h(u, v + dv) - h0) / dv;
            let k = slot.strength * 0.05 / maps.tile.0.abs().max(1e-3).sqrt();
            s.normal = (s.normal - (t * dhdu + b * dhdv) * k).normalized();
        }
    }
    if let Some(slot) = &maps.normal {
        if let Some(c) = slot.rgba(u, v) {
            let q = v3((c[0] as f64 * 2.0 - 1.0) * slot.strength, (c[1] as f64 * 2.0 - 1.0) * slot.strength, (c[2] as f64 * 2.0 - 1.0).max(0.05));
            let nn = (t * q.x + b * q.y + s.normal * q.z).normalized();
            if nn.dot(n) > 0.0 {
                s.normal = nn;
            }
        }
    }
}

/// Transmission (rgb) along a shadow ray from `p` toward `dir` up to `max_t`.
fn shadow_transmission(world: &World, p: Vec3, dir: Vec3, max_t: f64) -> Vec3 {
    let ray = Ray::new(p, dir);
    // usually something opaque is in the way, or nothing is: settle those quickly, and
    // only walk from surface to surface when see-through things or volumes are met
    match world.occluded(&ray, 0.0, max_t) {
        super::geometry::Occlusion::Blocked => return Vec3::ZERO,
        super::geometry::Occlusion::Clear => return Vec3::ONE,
        super::geometry::Occlusion::NeedsFullCheck => {}
    }
    let mut trans = Vec3::ONE;
    let mut t = 0.0;
    for _ in 0..SHADOW_DEPTH {
        let Some(h) = world.nearest(&ray, t, max_t) else { break };
        let m = world.material(&h);
        t = h.t + RAY_EPS;
        if !m.cast_shadows {
            continue;
        }
        // a volume dims the light by how much of the mass the ray crosses, then lets it on
        if let Some(vol) = &m.volume {
            if let Some((s, e, _)) = volume_span(world, h.object, &ray, (h.t - RAY_EPS).max(0.0), max_t) {
                let tau = volume_depth(world, h.object, vol, &ray, s, e, 8);
                trans = trans * (-tau).exp();
                if trans.max_comp() < 1e-3 {
                    return Vec3::ZERO;
                }
                // past the far side of the mass (its exit surface would be met again)
                if let Some((_, exit, _)) = volume_span(world, h.object, &ray, 0.0, f64::INFINITY) {
                    t = t.max(exit + RAY_EPS);
                }
                continue;
            }
        }
        let (tr, tc) = if m.maps.color.is_some() || m.maps.transparency.is_some() || ((m.tex_amounts.transparency || m.tex_amounts.cut_out) && m.texture.is_some()) || ((m.tex_b.amounts.transparency || m.tex_b.amounts.cut_out) && m.texture_b.is_some()) {
            let s = surface(world, &h);
            (s.transparency, s.transmit_rgb)
        } else {
            (m.transparency, m.transparent_color)
        };
        if tr <= 0.0 {
            return Vec3::ZERO;
        }
        // with caustics, light through bending glass and water arrives by the photons instead
        if world.photons.is_some() && m.refraction > 1.001 && is_closed(&world.object(&h).shape) {
            return Vec3::ZERO;
        }
        trans = trans.mul_elem(tc * tr);
        if trans.max_comp() < 1e-3 {
            return Vec3::ZERO;
        }
    }
    trans
}

struct LightSample {
    dir: Vec3,
    dist: f64,
    color: Vec3,
    /// attenuation factor (1 for the sun)
    atten: f64,
    shadows: bool,
    is_sun: bool,
    /// For soft shadows: the light's centre (None for the sun and parallel lights, which
    /// spread by angle) and its spread (a radius in world units, or a cone half-angle).
    centre: Option<Vec3>,
    spread: f64,
}

fn light_samples(world: &World, p: Vec3, out: &mut Vec<LightSample>) {
    out.clear();
    let sky = &world.scene.sky;
    let sun = sky.sun_light();
    if sun.max_comp() > 1e-4 {
        out.push(LightSample {
            dir: sky.sun_dir(),
            dist: f64::INFINITY,
            color: sun,
            atten: 1.0,
            shadows: true,
            is_sun: true,
            centre: None,
            // the sun disc's angular radius, as drawn in the sky
            spread: (sky.disc_size * 1.22).to_radians(),
        });
    }
    for lamp in &world.lamps {
        if lamp.light.intensity.abs() < 1e-4 {
            continue;
        }
        if let Some(s) = light_sample(lamp, p) {
            out.push(s);
        }
    }
}

/// A light of the scene with what every sample of it needs, worked out once for a render:
/// how it is turned, its beam's own space and the angles of its cone and gel.
pub struct Lamp<'a> {
    pub obj: &'a Object,
    pub light: &'a super::scene::Light,
    rot_back: super::math::Mat3,
    axis_down: Vec3,
    /// World -> the beam's box, for square and parallel lights.
    inv: super::math::Mat3,
    /// A spotlight's cone: the cosine and tangent of its half angle.
    cone_cos: f64,
    cone_tan: f64,
    /// Sine and cosine of the gel's turn.
    gel_turn: (f64, f64),
}

impl<'a> Lamp<'a> {
    pub fn new(obj: &'a Object, light: &'a super::scene::Light) -> Lamp<'a> {
        let rot = super::math::Mat3::euler_deg(obj.transform.rotation);
        let cone = match light.kind {
            LightKind::Spot { angle_deg } | LightKind::Pyramid { angle_deg } => angle_deg.clamp(1.0, 89.0).to_radians(),
            _ => 0.0,
        };
        Lamp {
            obj,
            light,
            rot_back: rot.transpose(),
            axis_down: rot.mul_vec(-Vec3::Y),
            inv: (rot * super::math::Mat3::scale(obj.transform.scale)).inverse(),
            cone_cos: cone.cos(),
            cone_tan: cone.tan(),
            gel_turn: light.gel.as_ref().map_or((0.0, 1.0), |g| g.turn.to_radians().sin_cos()),
        }
    }
}

/// How one light reaches the point `p`: its direction, colour and fall-off there, or None
/// when `p` is outside its beam.
fn light_sample(lamp: &Lamp, p: Vec3) -> Option<LightSample> {
    let (obj, light) = (lamp.obj, lamp.light);
    let pos = obj.transform.position;
    let axis_down = lamp.axis_down;
    let to = pos - p;
    let raw = to.length();
    let (dir, weight) = match light.kind {
        LightKind::Point => (to / raw.max(1e-12), 1.0),
        LightKind::Spot { angle_deg } => {
            // lit inside the cone; edge weight u = (cos - cos_edge) / (1 - cos_edge), then ^falloff
            let l = to / raw.max(1e-12);
            let cos = (-l).dot(axis_down);
            let _ = angle_deg;
            let ce = lamp.cone_cos;
            if cos < ce {
                return None;
            }
            let u = ((cos - ce) / (1.0 - ce)).clamp(0.0, 1.0);
            (l, if light.edge <= 0.0 { 1.0 } else { u.powf(light.edge) })
        }
        LightKind::Pyramid { .. } => {
            // lit inside the pyramid: across it, u and v run from -1 to 1 at every distance
            let q = lamp.rot_back.mul_vec(p - pos);
            if q.y >= 0.0 {
                return None;
            }
            let k = (-q.y * lamp.cone_tan).max(1e-12);
            let (u, v) = (q.x / k, q.z / k);
            if u.abs() > 1.0 || v.abs() > 1.0 {
                return None;
            }
            let w = (1.0 - u * u) * (1.0 - v * v);
            (to / raw.max(1e-12), if light.edge <= 0.0 { 1.0 } else { w.max(0.0).powf(light.edge) })
        }
        LightKind::Square | LightKind::Parallel => {
            // parallel beam down the light's -Y through its square / round footprint
            let q = lamp.inv.mul_vec(p - pos);
            if q.y > 0.0 {
                return None;
            }
            let w = if light.kind == LightKind::Square {
                if q.x.abs() > 0.5 || q.z.abs() > 0.5 {
                    return None;
                }
                (1.0 - 4.0 * q.x * q.x) * (1.0 - 4.0 * q.z * q.z)
            } else {
                let r2 = q.x * q.x + q.z * q.z;
                if r2 > 0.25 {
                    return None;
                }
                1.0 - 4.0 * r2
            };
            (-axis_down, if light.edge <= 0.0 { 1.0 } else { w.max(0.0).powf(light.edge) })
        }
    };
    // a gel: the picture's colour at the point, by where it sits across the light
    let gel = match &light.gel {
        Some(g) if light.kind != LightKind::Point => {
            let q = lamp.rot_back.mul_vec(p - pos);
            let (u, v) = match light.kind {
                LightKind::Spot { .. } | LightKind::Pyramid { .. } => {
                    let k = -q.y * lamp.cone_tan;
                    (q.x / k.max(1e-9), q.z / k.max(1e-9))
                }
                _ => (q.x / (obj.transform.scale.x * 0.5).max(1e-9), q.z / (obj.transform.scale.z * 0.5).max(1e-9)),
            };
            gel_colour_turned(g, lamp.gel_turn, u, v)
        }
        _ => Vec3::ONE,
    };
    if gel.max_comp() < 1e-4 {
        return None;
    }
    let dist = raw + LIGHT_DIST_BIAS;
    let atten = match light.falloff {
        0 => 1.0,
        1 => light.range / dist,
        _ => (light.range / dist).powi(2),
    };
    let parallel = matches!(light.kind, LightKind::Square | LightKind::Parallel);
    Some(LightSample {
        dir,
        dist: if parallel { -(p - pos).dot(dir) } else { raw },
        color: light.color.mul_elem(gel) * (light.intensity * weight),
        atten,
        shadows: light.cast_shadows,
        is_sun: false,
        centre: (!parallel).then_some(pos),
        spread: if parallel { (light.size * 0.02).atan() } else { light.size * 0.5 },
    })
}

/// The colour a gel lets through at (u, v) across the light (-1..1 spans it once at size 1):
/// clear where the picture is see-through.
#[cfg(test)]
fn gel_colour(g: &super::scene::Gel, u: f64, v: f64) -> Vec3 {
    gel_colour_turned(g, g.turn.to_radians().sin_cos(), u, v)
}

/// `gel_colour` with the sine and cosine of the gel's turn at hand.
fn gel_colour_turned(g: &super::scene::Gel, (s, c): (f64, f64), u: f64, v: f64) -> Vec3 {
    let sample = |u: f64, v: f64| super::image_map::with_picture(&g.path, |pic| pic.sample(u, v));
    let (u, v) = (u * c - v * s, u * s + v * c);
    let k = 0.5 / g.size.max(1e-3);
    let Some(px) = sample(0.5 + u * k, 0.5 + v * k) else { return Vec3::ONE };
    let a = px[3] as f64;
    v3(px[0] as f64, px[1] as f64, px[2] as f64) * a + Vec3::splat(1.0 - a)
}

/// How much of a light gets through to `origin` (shadows). With soft shadows on, the rays are
/// spread over the light (its size, or the sun's disc); the first four decide whether the
/// point is fully lit or fully shadowed, and only points in a penumbra get the rest.
fn light_through(world: &World, origin: Vec3, l: &LightSample, rng: &mut Rng) -> Vec3 {
    let n = world.soft_shadows;
    // path tracing: one shadow ray to a random point of the light; the samples average them
    let one = world.path.is_some() && l.spread > 0.0;
    if (n <= 1 || l.spread <= 0.0) && !one {
        return shadow_transmission(world, origin, l.dir, l.dist);
    }
    // two directions across the light, as seen from the point
    let a = if l.dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = l.dir.cross(a).normalized();
    let v = l.dir.cross(u);
    let n = if one { 1 } else { n };
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let turn = rng.next_f64() * std::f64::consts::TAU;
    let sample = |j: u32, jitter: f64| -> Vec3 {
        // stratified over the disc: even area per ray, spiralling round
        let r = ((j as f64 + jitter) / n as f64).sqrt();
        let th = j as f64 * golden + turn;
        let (x, y) = (r * th.cos(), r * th.sin());
        match l.centre {
            Some(c) => {
                let target = c + (u * x + v * y) * l.spread;
                let d = target - origin;
                let len = d.length().max(1e-9);
                shadow_transmission(world, origin, d / len, len)
            }
            None => {
                let k = l.spread.tan();
                shadow_transmission(world, origin, (l.dir + (u * x + v * y) * k).normalized(), l.dist)
            }
        }
    };
    let first = n.min(4);
    let mut sum = Vec3::ZERO;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for j in 0..first {
        let t = sample(j, rng.next_f64());
        lo = lo.min(t.x.min(t.y).min(t.z));
        hi = hi.max(t.max_comp());
        sum += t;
    }
    if hi - lo < 1e-6 || first == n {
        return sum / first as f64;
    }
    for j in first..n {
        sum += sample(j, rng.next_f64());
    }
    sum / n as f64
}

/// Light reaching the surface straight from the lamps and the sun, with the flat ambient and
/// sky fill unless `fill` is off (global illumination gathers that light for real instead).
fn direct_light(world: &World, hit: &Hit, s: &Surface, view: Vec3, ng: Vec3, rng: &mut Rng, fill: bool) -> Vec3 {
    let sky = &world.scene.sky;
    let n = s.normal;
    let mut sum = Vec3::ZERO;
    let mut lights = Vec::new();
    light_samples(world, hit.point, &mut lights);
    // shadow softening: k = 1 - shadow intensity
    let k = 1.0 - sky.shadow_intensity;
    for l in &lights {
        let nl = n.dot(l.dir);
        if nl <= 0.0 {
            continue;
        }
        let mut lc = l.color;
        if s.receive_shadows && l.shadows && k < 1.0 && ng.dot(l.dir) > 0.0 {
            let origin = hit.point + ng * RAY_EPS;
            let mut t = light_through(world, origin, l, rng);
            if l.is_sun && t.max_comp() > 0.0 {
                t = t * sky.cloud_shadow(origin, l.dir);
            }
            lc = if k <= 0.0 { lc.mul_elem(t) } else { lc.mul_elem(t) + (lc - lc.mul_elem(t)) * k };
        }
        if lc.max_comp() < 1e-6 {
            continue;
        }
        let dif = if s.diffuse > 0.0 { s.diffuse_rgb * (nl * s.diffuse) } else { Vec3::ZERO };
        let mut spec = Vec3::ZERO;
        if s.specular > 0.0 {
            let r = n * (2.0 * nl) - l.dir;
            let rv = r.dot(view);
            if rv > 0.0 {
                let p = rv.powf(s.exponent.max(1.0));
                let c = if s.metallic > 0.0 {
                    // metal: highlight tinted toward the diffuse colour (exponent of |N.V| estimated as 1)
                    (Vec3::ONE - (Vec3::ONE - s.diffuse_rgb) * (n.dot(view).abs() * s.metallic)) * s.specular
                } else {
                    Vec3::splat(s.specular)
                };
                spec = s.spec_rgb.mul_elem(c) * p;
            }
        }
        sum += lc.mul_elem(dif + spec) * l.atten;
    }
    if !fill {
        return sum;
    }
    // ambient
    sum += sky.ambient().mul_elem(s.ambient_rgb) * s.ambient;
    // light from the sky dome on up-facing surfaces
    if sky.sky_light && n.y > 0.0 && sky.atmosphere {
        let day = ((sky.sun_elevation + 6.0) / 16.0).clamp(0.05, 1.0);
        let skycol = sky.dome_color.lerp(sky.horizon_color, 0.5) * day;
        sum += skycol.mul_elem(s.diffuse_rgb) * ((s.diffuse + s.ambient) * SKY_LIGHT_K * n.y);
    }
    sum
}

/// Steps through a volume along a ray, per unit of the volume's wisp size (at most this many).
const VOLUME_STEPS: usize = 48;

/// The stretch of `ray` inside object `obj` (a closed convex shape), clipped to (tmin, tmax),
/// with the object's placement for sampling it. None for shapes without an inside.
fn volume_span<'a>(world: &'a World, obj: usize, ray: &Ray, tmin: f64, tmax: f64) -> Option<(f64, f64, &'a super::geometry::Prepared)> {
    let prep = world.prepared(obj)?;
    let shape = &world.scene.objects[obj].shape;
    let lo = prep.inv.mul_vec(ray.origin - prep.pos);
    let ld = prep.inv.mul_vec(ray.dir);
    let (a, _, b, _) = super::geometry::solid_interval(shape, lo, ld)?;
    let (s, e) = (a.max(tmin), b.min(tmax));
    (e > s).then_some((s, e, prep))
}

/// How much light the volume of object `obj` stops along `ray` between `s` and `e`
/// (optical depth), from a few samples.
fn volume_depth(world: &World, obj: usize, vol: &super::volume::Volume, ray: &Ray, s: f64, e: f64, steps: usize) -> f64 {
    let Some(prep) = world.prepared(obj) else { return 0.0 };
    let shape = &world.scene.objects[obj].shape;
    let dt = (e - s) / steps as f64;
    // density counts per unit of the object's own space: one world step is this long there
    let k = prep.inv.mul_vec(ray.dir).length();
    (0..steps)
        .map(|i| {
            let p = ray.at(s + (i as f64 + 0.5) * dt);
            vol.sample(shape, prep.inv.mul_vec(p - prep.pos)).0 * dt * k
        })
        .sum()
}

/// A ray meeting an object with a volume material: step through the mass, gathering the
/// light it scatters (sun, lights, sky ambient) and any fire glow, then carry on behind it,
/// seen through what the mass lets pass. None when the shape has no inside (then the
/// object is shaded as an ordinary surface).
#[allow(clippy::too_many_arguments)]
fn trace_volume(world: &World, ray: &Ray, tmin: f64, hit: &Hit, vol: &super::volume::Volume, depth: u32, weight: Vec3, medium: Option<usize>, rng: &mut Rng, band: Option<u8>) -> Option<Vec3> {
    let (mut col, trans, from, obj) = march_volume(world, ray, tmin, hit, vol, medium, rng)?;
    if trans > 0.0 {
        let mut sub = 0;
        col += trace(world, ray, from, depth, weight * trans, medium, rng, &mut sub, Some(obj), band) * trans;
    }
    Some(col)
}

/// Through a volume along `ray`: the light the mass gives back towards the ray's start (with
/// the air in front of it), how much of what lies behind still shows, where to carry on from
/// to find it, and the volume's object (to leave out there).
fn march_volume(world: &World, ray: &Ray, tmin: f64, hit: &Hit, vol: &super::volume::Volume, medium: Option<usize>, rng: &mut Rng) -> Option<(Vec3, f64, f64, usize)> {
    let obj = hit.object;
    let (start, exit, prep) = volume_span(world, obj, ray, tmin, f64::INFINITY)?;
    // anything inside the mass ends the stretch early; the rest is traced from there
    let inner = world.nearest_except(ray, start + RAY_EPS, exit, &|i| i == obj).map(|h| h.t);
    let end = inner.unwrap_or(exit);
    let shape = &world.scene.objects[obj].shape;
    let m = &world.scene.objects[obj].material;
    let sky = &world.scene.sky;
    let len = end - start;
    // density and wisp size are in the object's own space (its radius about 1)
    let k = prep.inv.mul_vec(ray.dir).length();
    let steps = ((len * k / (vol.scale.max(0.01) * 0.3)).ceil() as usize).clamp(6, VOLUME_STEPS);
    let dt = len / steps as f64;
    let jitter = rng.next_f64();
    let mut trans = 1.0;
    let mut gathered = Vec3::ZERO;
    let mut lights = Vec::new();
    let glow = m.glow_color * m.glow;
    for i in 0..steps {
        let t = start + (i as f64 + jitter) * dt;
        let p = ray.at(t);
        let (d, heat) = vol.sample(shape, prep.inv.mul_vec(p - prep.pos));
        if d <= 1e-9 {
            continue;
        }
        let alpha = 1.0 - (-d * dt * k).exp();
        // light reaching this bit of the mass (other objects' shadows are left out: too slow)
        // a soft mass takes in light from the whole sky around it
        let mut light = sky.ambient().mul_elem(m.ambient_color) * m.ambient.max(0.6);
        light_samples(world, p, &mut lights);
        for l in &lights {
            let mut c = l.color * l.atten;
            if l.is_sun && vol.self_shadow {
                // how much of the mass lies between this point and the sun
                let to_sun = Ray::new(p, l.dir);
                if let Some((s2, e2, _)) = volume_span(world, obj, &to_sun, 0.0, f64::INFINITY) {
                    // light also bounces around inside a mass and lights it from within: blend the
                    // hard shadow with a much softer one (so clouds glow instead of going grey)
                    let tau = volume_depth(world, obj, vol, &to_sun, s2, e2, 5);
                    c = c * ((-tau).exp() * 0.55 + (-tau * 0.12).exp() * 0.45);
                }
            }
            light += c * m.diffuse;
        }
        let mut here = m.diffuse_color.mul_elem(light) + glow;
        if vol.fire {
            here += super::volume::fire_color(heat) * vol.fire_strength;
        }
        gathered += here * (trans * alpha);
        trans *= 1.0 - alpha;
        if trans < 0.01 {
            trans = 0.0;
            break;
        }
    }
    let seen = 1.0 - trans;
    // haze between the camera and the mass
    let col = if seen > 1e-6 {
        let mid = start + len * 0.5;
        match medium {
            Some(md) => through_medium(world, md, gathered / seen, mid) * seen,
            None => sky.apply_atmosphere(gathered / seen, ray, mid) * seen,
        }
    } else {
        Vec3::ZERO
    };
    // carry on from just short of the end of the stretch, leaving this mass out (a convex
    // shape can't be met again along a straight ray), so whatever lies at its far side
    // (the ground under a smoke column, say) is still found
    let from = (end - RAY_EPS * 0.5).max(start);
    Some((col, trans, from, obj))
}

fn is_closed(shape: &Shape) -> bool {
    !matches!(shape, Shape::Disc | Shape::Square)
}

/// Trace a ray and return its colour. `medium` is the object the ray travels inside.
#[allow(clippy::too_many_arguments)]
fn trace(world: &World, ray: &Ray, tmin: f64, depth: u32, weight: Vec3, medium: Option<usize>, rng: &mut Rng, id: &mut u8, skip: Option<usize>, band: Option<u8>) -> Vec3 {
    let sky = &world.scene.sky;
    // `skip`: an object the ray has just passed through (a volume), not to be met again
    let found = match skip {
        Some(o) => world.nearest_except(ray, tmin, f64::INFINITY, &|i| i == o),
        None => world.nearest(ray, tmin, f64::INFINITY),
    };
    let Some(hit) = found else {
        *id = 255;
        let c = sky.color(ray);
        return match medium {
            Some(m) => through_medium(world, m, c, 1e9),
            None => c,
        };
    };
    *id = ((hit.object % 254) + 1) as u8;
    if let Some(vol) = world.material(&hit).volume.as_ref() {
        if let Some(c) = trace_volume(world, ray, tmin, &hit, vol, depth, weight, medium, rng, band) {
            return c;
        }
    }
    let s = surface(world, &hit);
    let view = -ray.dir;
    // geometric normal facing the viewer; shading normal follows it
    let outward = hit.normal;
    let ng = if outward.dot(view) < 0.0 { -outward } else { outward };
    let mut s = s;
    if s.normal.dot(ng) < 0.0 {
        s.normal = -s.normal;
    }
    let n = s.normal;
    // Fresnel: reflection grows toward 1 at grazing angles (Schlick), and the surface's own
    // shading gives way to it so reflections keep their colour instead of washing over it
    let reflect_amt = if s.fresnel && s.reflection > 0.0 {
        let c = view.dot(n).abs().clamp(0.0, 1.0);
        s.reflection + (1.0 - s.reflection) * (1.0 - c).powi(5)
    } else {
        s.reflection
    };
    // a thin film: colours shifting with the angle (soap bubbles, oil, beetle shells)
    let m_hit = world.material(&hit);
    let film = if m_hit.iridescence > 0.0 {
        let swirl = 1.0 + 0.3 * (super::noise::value3(hit.point * 0.45) * 2.0 - 1.0);
        let t = thin_film(m_hit.film * swirl, view.dot(n).abs());
        let a = m_hit.iridescence.clamp(0.0, 1.0);
        s.spec_rgb = s.spec_rgb.mul_elem(Vec3::ONE.lerp(t, a));
        s.diffuse_rgb = s.diffuse_rgb.lerp(s.diffuse_rgb.mul_elem(t) * 1.4, a * 0.6);
        Vec3::ONE.lerp(t, a)
    } else {
        Vec3::ONE
    };
    // global illumination: the light all around, gathered by rays over the hemisphere, stands
    // in for the flat ambient fill (fewer rays deeper in reflections, none deeper still)
    let gi_rays = match depth {
        0 => world.gi_rays,
        1 => (world.gi_rays / 4).max(world.gi_rays.min(4)),
        _ => 0,
    };
    let gi = gi_rays > 0 && s.diffuse > 0.0 && s.transparency < 0.99;
    let mut direct = direct_light(world, &hit, &s, view, ng, rng, !gi);
    if gi {
        let around = gather(world, hit.point + ng * RAY_EPS, n, gi_rays, world.gi_bounces, rng);
        direct += around.mul_elem(s.diffuse_rgb) * (s.diffuse * (1.0 - s.transparency));
        // a little of the flat fill stays, so nothing goes pitch black
        direct += sky.ambient().mul_elem(s.ambient_rgb) * (s.ambient * GI_FILL);
    }
    if let Some(pm) = &world.photons {
        if s.diffuse > 0.0 {
            direct += pm.irradiance(hit.point, ng).mul_elem(s.diffuse_rgb) * s.diffuse;
        }
    }
    let mut col = if s.fresnel { direct * (1.0 - reflect_amt) } else { direct } + s.emission;
    let env = world.material(&hit).maps.environment.as_ref();

    let max_depth = world.scene.max_depth;
    // reflection
    if reflect_amt > 0.0 && depth < max_depth {
        let w = weight * reflect_amt;
        if (w.x + w.y + w.z) / 3.0 > MIN_WEIGHT {
            let mut r = ray.dir.reflect(n);
            if r.dot(ng) < 0.0 {
                r = ray.dir.reflect(ng);
            }
            let tint = if s.metallic > 0.0 { Vec3::ONE.lerp(s.diffuse_rgb, s.metallic) } else { Vec3::ONE }.mul_elem(film);
            let rr = Ray::new(hit.point, r.normalized());
            let mut sub = 0;
            // an environment picture stands in for the sky in reflections
            let c = match env {
                Some(e) if world.nearest(&rr, RAY_EPS, f64::INFINITY).is_none() => image_map::environment(e, rr.dir).unwrap_or_else(|| sky.color(&rr)),
                _ => trace(world, &rr, RAY_EPS, depth + 1, w.mul_elem(tint), medium, rng, &mut sub, None, band),
            };
            col += c.mul_elem(tint) * reflect_amt;
        }
    }
    // transmission / refraction
    if s.transparency > 0.0 && depth < max_depth {
        let w = weight.mul_elem(s.transmit_rgb) * s.transparency;
        if (w.x + w.y + w.z) / 3.0 > MIN_WEIGHT {
            let obj_shape = &world.object(&hit).shape;
            let entering = ray.dir.dot(outward) < 0.0;
            let closed = is_closed(obj_shape);
            let n_cur = match medium {
                Some(m) => band_ior(&world.scene.objects[m].material, world.scene.objects[m].material.refraction, band),
                None => 1.0,
            };
            let m_here = world.material(&hit);
            let (n_next, next_medium) = if !closed {
                (n_cur, medium)
            } else if entering {
                (band_ior(m_here, s.ior, band), Some(hit.object))
            } else {
                (1.0, None)
            };
            let refracted = |n_next: f64| {
                let eta = n_cur / n_next;
                let dir = if (eta - 1.0).abs() > 1e-9 {
                    // T = eta D + (eta c - sqrt k) N; total internal reflection keeps going straight
                    ray.dir.refract(n, eta).unwrap_or(ray.dir)
                } else {
                    ray.dir
                };
                Ray::new(hit.point, dir.normalized())
            };
            let mut sub = 0;
            if band.is_none() && closed && entering && m_here.dispersion > 0.0 && s.ior > 1.0 {
                // white light splits: each band bends by its own amount and carries its colour
                let mut sum = Vec3::ZERO;
                for (k, bw) in BANDS.iter().enumerate() {
                    let tr = refracted(band_ior(m_here, s.ior, Some(k as u8)));
                    sum += trace(world, &tr, RAY_EPS, depth + 1, w.mul_elem(*bw), next_medium, rng, &mut sub, None, Some(k as u8)).mul_elem(*bw);
                }
                col += sum.mul_elem(s.transmit_rgb) * s.transparency;
            } else {
                let c = trace(world, &refracted(n_next), RAY_EPS, depth + 1, w, next_medium, rng, &mut sub, None, band);
                col += c.mul_elem(s.transmit_rgb) * s.transparency;
            }
        }
    }

    match medium {
        Some(m) => through_medium(world, m, col, hit.t),
        None if m_hit.no_haze => col,
        None => sky.apply_atmosphere(col, ray, hit.t),
    }
}

/// How much of the flat ambient fill stays with global illumination on.
const GI_FILL: f64 = 0.25;
/// How strongly the sky's colours light things under global illumination.
const GI_SKY: f64 = 0.45;

/// Light arriving at `p` from all round the hemisphere about `n` (cosine-weighted), from `count`
/// rays spread evenly over it: the sky, and other surfaces lit by the sun and lamps (and, with
/// more bounces, by each other).
fn gather(world: &World, p: Vec3, n: Vec3, count: u32, bounces: u32, rng: &mut Rng) -> Vec3 {
    let k = (count as f64).sqrt().ceil().max(1.0) as u32;
    let (t, b) = tangents(n);
    // a progressive pass gathers only its share of the rays (every parts-th one); the passes
    // together cover them all. Too few rays to share (deep in reflections) are all gathered.
    let (part, parts) = if world.gi_part.1 > 1 && k * k >= world.gi_part.1 { world.gi_part } else { (0, 1) };
    let mut sum = Vec3::ZERO;
    let mut taken = 0u32;
    for i in 0..k {
        for j in 0..k {
            if parts > 1 && (i * k + j) % parts != part {
                continue;
            }
            let (u1, u2) = ((i as f64 + rng.next_f64()) / k as f64, (j as f64 + rng.next_f64()) / k as f64);
            let d = hemisphere(n, t, b, u1, u2);
            sum += radiance(world, &Ray::new(p, d), bounces, rng);
            taken += 1;
        }
    }
    sum / taken.max(1) as f64
}

/// Two directions at right angles to `n` and to each other.
fn tangents(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let t = n.cross(a).normalized();
    (t, n.cross(t))
}

/// A cosine-weighted direction over the hemisphere about `n` from two numbers in 0..1.
fn hemisphere(n: Vec3, t: Vec3, b: Vec3, u1: f64, u2: f64) -> Vec3 {
    let r = u1.sqrt();
    let phi = std::f64::consts::TAU * u2;
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * (1.0 - u1).max(0.0).sqrt()).normalized()
}

/// Light coming back along `ray` for global illumination: the sky where it escapes, else the
/// surface it meets as the lamps and the sun light it (diffusely), plus its glow, plus (with
/// bounces left) the light it gathers in turn.
fn radiance(world: &World, ray: &Ray, bounces: u32, rng: &mut Rng) -> Vec3 {
    let sky = &world.scene.sky;
    let Some(hit) = world.nearest(ray, RAY_EPS, f64::INFINITY) else {
        // the sky; its sun disc is left out (the sun's light already comes as direct light)
        // (its colours are what the eye sees; as light falling on things they count for less)
        let c = sky.color(ray) * GI_SKY;
        return v3(c.x.min(1.0), c.y.min(1.0), c.z.min(1.0));
    };
    let m = world.material(&hit);
    if m.volume.is_some() {
        return sky.ambient().mul_elem(m.ambient_color);
    }
    let mut s = surface(world, &hit);
    let view = -ray.dir;
    let ng = if hit.normal.dot(view) < 0.0 { -hit.normal } else { hit.normal };
    if s.normal.dot(ng) < 0.0 {
        s.normal = -s.normal;
    }
    s.specular = 0.0;
    let mut c = direct_light(world, &hit, &s, view, ng, rng, false) + s.emission;
    if bounces > 1 && s.diffuse > 0.0 {
        let (t, b) = tangents(s.normal);
        let d = hemisphere(s.normal, t, b, rng.next_f64(), rng.next_f64());
        c += radiance(world, &Ray::new(hit.point + ng * RAY_EPS, d), bounces - 1, rng).mul_elem(s.diffuse_rgb) * s.diffuse;
    }
    c += sky.ambient().mul_elem(s.ambient_rgb) * (s.ambient * GI_FILL);
    if m.no_haze {
        return c;
    }
    sky.apply_atmosphere(c, ray, hit.t)
}

/// The colour a thin film `thickness` nanometres thick (refractive index 1.33, like soapy
/// water) reflects, seen at `cos_view` (1 = straight on): light reflected off its top and its
/// bottom adds up or cancels by wavelength, so the colour shifts with the angle.
fn thin_film(thickness: f64, cos_view: f64) -> Vec3 {
    const N: f64 = 1.33;
    let sin2 = (1.0 - cos_view * cos_view).max(0.0);
    let cos_t = (1.0 - sin2 / (N * N)).max(0.0).sqrt();
    let r = |lambda: f64| {
        let x = (std::f64::consts::TAU * N * thickness * cos_t / lambda).sin();
        x * x
    };
    v3(r(650.0), r(532.0), r(450.0)) * 1.7 + Vec3::splat(0.08)
}

/// The colour bands white light splits into in dispersive glass, red to violet: how much each
/// carries of red, green and blue (each channel sums to 1 over the bands).
const BANDS: [Vec3; 7] = {
    const RAW: [[f64; 3]; 7] = [[1.0, 0.0, 0.0], [0.9, 0.35, 0.0], [0.6, 0.8, 0.0], [0.0, 1.0, 0.1], [0.0, 0.6, 0.6], [0.0, 0.15, 1.0], [0.35, 0.0, 0.8]];
    const SUM: [f64; 3] = [2.85, 2.9, 2.5];
    let mut out = [Vec3::ZERO; 7];
    let mut k = 0;
    while k < 7 {
        out[k] = Vec3 { x: RAW[k][0] / SUM[0], y: RAW[k][1] / SUM[1], z: RAW[k][2] / SUM[2] };
        k += 1;
    }
    out
};

/// A material's index of refraction for one colour band (red bends least, violet most).
fn band_ior(m: &Material, ior: f64, band: Option<u8>) -> f64 {
    match band {
        Some(b) if m.dispersion > 0.0 => ior + m.dispersion * (b as f64 / 3.0 - 1.0) * 0.5,
        _ => ior,
    }
}

/// A lamp's colour toward point `p` (its spot cone and gel), without fall-off; black outside
/// its beam.
pub(super) fn light_colour_toward(obj: &Object, light: &super::scene::Light, p: Vec3) -> Vec3 {
    light_sample(&Lamp::new(obj, light), p).map_or(Vec3::ZERO, |s| s.color)
}

/// Follow light from a lamp or the sun through glass, water and mirrors, keeping a photon
/// wherever it lands on an ordinary surface after at least one bend or mirror. `travelled`:
/// how far it has come; `lamp`: the lamp it left (for its fall-off).
pub(super) fn photon_path(world: &World, ray: Ray, power: Vec3, travelled: f64, lamp: Option<usize>, rng: &mut Rng, out: &mut Vec<super::caustics::Photon>) {
    let (mut ray, mut power, mut travelled) = (ray, power, travelled);
    let mut medium = medium_at(world, ray.origin);
    let mut band: Option<u8> = None;
    let mut bent = false;
    for _ in 0..12 {
        let Some(hit) = world.nearest(&ray, RAY_EPS, f64::INFINITY) else { return };
        let m = world.material(&hit);
        if m.volume.is_some() {
            return;
        }
        travelled += hit.t;
        if let Some(md) = medium {
            power = power.mul_elem(medium_absorb(world, md, hit.t));
        }
        let s = surface(world, &hit);
        let outward = hit.normal;
        let view = -ray.dir;
        let ng = if outward.dot(view) < 0.0 { -outward } else { outward };
        let n = if s.normal.dot(ng) < 0.0 { -s.normal } else { s.normal };
        if bent && s.diffuse > 0.0 && s.transparency < 0.95 {
            // a lamp's light spreads out with distance as its fall-off says
            let fall = match lamp.and_then(|i| world.scene.objects[i].light.as_ref()) {
                Some(l) => {
                    let d = travelled.max(1e-3);
                    let atten = match l.falloff {
                        0 => 1.0,
                        1 => l.range / d,
                        _ => (l.range / d).powi(2),
                    };
                    d * d * atten
                }
                None => 1.0,
            };
            let p = power * fall;
            out.push(super::caustics::Photon {
                pos: [hit.point.x as f32, hit.point.y as f32, hit.point.z as f32],
                dir: [ray.dir.x as f32, ray.dir.y as f32, ray.dir.z as f32],
                power: [p.x as f32, p.y as f32, p.z as f32],
            });
        }
        // on by mirror or through the surface, by chance in proportion to how much each takes
        let refl = if s.fresnel && s.reflection > 0.0 {
            let c = view.dot(n).abs().clamp(0.0, 1.0);
            s.reflection + (1.0 - s.reflection) * (1.0 - c).powi(5)
        } else {
            s.reflection
        };
        let trans = (1.0 - refl) * s.transparency;
        // only lenses and mirrors carry light on: a glossy floor or wall stops it here
        if refl < 0.45 && !(s.transparency > 0.05 && (s.ior > 1.001 || medium.is_some() || !is_closed(&world.object(&hit).shape))) {
            return;
        }
        let xi = rng.next_f64();
        if xi < refl {
            let tint = if s.metallic > 0.0 { Vec3::ONE.lerp(s.diffuse_rgb, s.metallic) } else { Vec3::ONE };
            power = power.mul_elem(tint);
            let mut r = ray.dir.reflect(n);
            if r.dot(ng) < 0.0 {
                r = ray.dir.reflect(ng);
            }
            ray = Ray::new(hit.point, r.normalized());
        } else if xi < refl + trans {
            let shape = &world.object(&hit).shape;
            let entering = ray.dir.dot(outward) < 0.0;
            let closed = is_closed(shape);
            if band.is_none() && closed && entering && m.dispersion > 0.0 && s.ior > 1.0 {
                // white light splits: this photon carries one band of it
                let k = ((rng.next_f64() * 7.0) as usize).min(6);
                power = power.mul_elem(BANDS[k]) * 7.0;
                band = Some(k as u8);
            }
            let n_cur = match medium {
                Some(md) => band_ior(&world.scene.objects[md].material, world.scene.objects[md].material.refraction, band),
                None => 1.0,
            };
            let (n_next, next_medium) = if !closed {
                (n_cur, medium)
            } else if entering {
                (band_ior(m, s.ior, band), Some(hit.object))
            } else {
                (1.0, None)
            };
            let eta = n_cur / n_next;
            let dir = if (eta - 1.0).abs() > 1e-9 { ray.dir.refract(n, eta).unwrap_or(ray.dir.reflect(n)) } else { ray.dir };
            power = power.mul_elem(s.transmit_rgb);
            medium = next_medium;
            ray = Ray::new(hit.point, dir.normalized());
        } else {
            return;
        }
        bent = true;
        if power.max_comp() < 1e-9 {
            return;
        }
    }
}

/// How far one sees under water before things fade into the haze (by e).
const SEA_HAZE_REACH: f64 = 70.0;

/// A colour seen `t` away through the medium (the object the ray travels inside). Glass and
/// other objects tint it; under the sea (a water plane) light also scatters, so far things
/// fade into a lit blue-green haze rather than into darkness.
fn through_medium(world: &World, m: usize, col: Vec3, t: f64) -> Vec3 {
    let obj = &world.scene.objects[m];
    if !matches!(obj.shape, Shape::Plane) {
        return col.mul_elem(medium_tint(world, m, t));
    }
    let k = 1.0 - (-t / SEA_HAZE_REACH).exp();
    let sky = &world.scene.sky;
    let tc = obj.material.transparent_color;
    // the water lit from above: the sun's light and the sky's, coloured by the water
    let haze = tc.mul_elem(tc).mul_elem(sky.sun_light() * 0.3 + sky.ambient() * 0.55);
    col.mul_elem(medium_absorb(world, m, t)) * (1.0 - k) + haze * k
}

/// How much of each colour survives `t` through the medium (light from lamps and the sun
/// on its way through glass or water).
fn medium_absorb(world: &World, m: usize, t: f64) -> Vec3 {
    let obj = &world.scene.objects[m];
    if !matches!(obj.shape, Shape::Plane) {
        return medium_tint(world, m, t);
    }
    let k = 1.0 - (-t / SEA_HAZE_REACH).exp();
    Vec3::ONE.lerp(obj.material.transparent_color, k)
}

/// White at t = 0 fading to the medium's transmit colour: tint = Tc + (1 - Tc)(1 - min(1, 0.03 t^2)).
fn medium_tint(world: &World, m: usize, t: f64) -> Vec3 {
    let tc = world.scene.objects[m].material.transparent_color;
    let d = (MEDIUM_TINT_K * t * t).min(1.0);
    tc + (Vec3::ONE - tc) * (1.0 - d)
}

/// The objects `medium_at` looks at: see-through planes with everything under them (water).
pub fn media(scene: &super::scene::Scene, objs: &[super::geometry::Prepared]) -> Vec<u32> {
    let fits = |p: &super::geometry::Prepared| {
        let obj = &scene.objects[p.index];
        obj.material.transparency > 0.0 && is_closed(&obj.shape) && matches!(obj.shape, Shape::Plane)
    };
    objs.iter().enumerate().filter(|(_, p)| fits(p)).map(|(k, _)| k as u32).collect()
}

/// Which object (if any) contains the camera, so rays starting under water are tinted.
pub fn medium_at(world: &World, p: Vec3) -> Option<usize> {
    // probe straight up: an odd number of crossings of a closed transparent object means inside
    for &k in &world.media {
        let prep = &world.objs[k as usize];
        let obj = &world.scene.objects[prep.index];
        if let Shape::Plane = obj.shape {
            let up = prep.m.mul_vec(Vec3::Y);
            if (p - prep.pos).dot(up) < 0.0 {
                return Some(prep.index);
            }
        }
    }
    None
}

/// What the denoiser goes by at the first surface along `ray`: its colour (white where it
/// mirrors or lets light through, as what shows there comes from elsewhere), its normal facing
/// the ray, how far it is, and how much it mirrors or lets through. None where the ray meets
/// only the sky.
pub fn guide(world: &World, ray: &Ray) -> Option<(Vec3, Vec3, f64, f64)> {
    let hit = world.nearest(ray, 0.0, f64::INFINITY)?;
    if world.material(&hit).volume.is_some() {
        // what shows through a volume lies behind its bounds: leave it as it is
        return Some((Vec3::ONE, -ray.dir, hit.t, 1.0));
    }
    let s = surface(world, &hit);
    let n = if s.normal.dot(ray.dir) > 0.0 { -s.normal } else { s.normal };
    let clear = s.reflection.max(s.transparency).clamp(0.0, 1.0);
    Some((s.diffuse_rgb.clamp01().lerp(Vec3::ONE, clear), n, hit.t, clear))
}

pub fn trace_camera_ray(world: &World, ray: Ray, rng: &mut Rng) -> Sample {
    let mut id = 255;
    let medium = medium_at(world, ray.origin);
    let mut color = trace(world, &ray, 0.0, 0, Vec3::ONE, medium, rng, &mut id, None, None);
    if world.beams {
        color += beams(world, &ray, rng);
    }
    Sample { color, object_id: id }
}

/// How bright a volume light's beam is for beam strength 1 (see `beams`).
const BEAM_K: f64 = 0.3;
/// Steps along the ray through each beam.
const BEAM_STEPS: usize = 48;

/// How far from a volume light its beam is followed: far enough that what lies beyond adds
/// little, by its fall-off.
fn beam_reach(light: &super::scene::Light) -> f64 {
    let k = match light.falloff {
        0 => 12.0,
        1 => 8.0,
        _ => 4.0,
    };
    (light.range * k).max(1.0)
}

/// Volume lights: the glow of the air inside each light's beam along a camera ray, up to the
/// first surface. Points in a shadow add nothing, so objects cut dark shafts into the beam.
fn beams(world: &World, ray: &Ray, rng: &mut Rng) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut end: Option<f64> = None;
    for lamp in &world.lamps {
        let (obj, light) = (lamp.obj, lamp.light);
        if light.beam <= 0.0 || light.intensity.abs() < 1e-4 {
            continue;
        }
        // the part of the ray inside a ball around the light, as big as its reach
        let reach = beam_reach(light);
        let oc = ray.origin - obj.transform.position;
        let b = oc.dot(ray.dir);
        let disc = b * b - (oc.dot(oc) - reach * reach);
        if disc <= 0.0 {
            continue;
        }
        let (lo, hi) = ((-b - disc.sqrt()).max(0.0), -b + disc.sqrt());
        // then only the part inside the beam's shape, so every step counts
        let Some((lo, hi)) = beam_span(lamp, ray, lo, hi) else { continue };
        // up to the first solid surface: smoke and other volumes let the beam show through
        let t_end = *end.get_or_insert_with(|| {
            let soft = |i: usize| world.scene.objects.get(i).is_some_and(|o| o.material.volume.is_some());
            world.nearest_except(ray, RAY_EPS, f64::INFINITY, &soft).map_or(f64::INFINITY, |h| h.t)
        });
        let (t0, t1) = (lo, hi.min(t_end));
        if t1 <= t0 {
            continue;
        }
        let dt = (t1 - t0) / BEAM_STEPS as f64;
        let jitter = rng.next_f64();
        let mut acc = Vec3::ZERO;
        for k in 0..BEAM_STEPS {
            let p = ray.at(t0 + (k as f64 + jitter) * dt);
            let Some(ls) = light_sample(lamp, p) else { continue };
            // the air glows less far out than surfaces are lit, so a beam fades within its reach
            let fade = if light.falloff == 0 { 1.0 } else { (light.range.max(0.1) / (ls.dist.max(0.0) + light.range.max(0.1))).powi(2) };
            let c = ls.color * fade;
            if c.max_comp() < 1e-4 {
                continue;
            }
            acc += if ls.shadows { c.mul_elem(shadow_transmission(world, p, ls.dir, ls.dist)) } else { c };
        }
        sum += acc * (dt * light.beam * BEAM_K / light.range.max(0.1));
    }
    sum
}

/// The part of `ray` between `lo` and `hi` that lies inside a light's beam: the cone of a
/// spotlight, the box a square or parallel light shines down, or all of it for a radial light.
fn beam_span(lamp: &Lamp, ray: &Ray, lo: f64, hi: f64) -> Option<(f64, f64)> {
    let (obj, light) = (lamp.obj, lamp.light);
    let pos = obj.transform.position;
    let (a, b) = match light.kind {
        LightKind::Point => (lo, hi),
        LightKind::Spot { angle_deg } | LightKind::Pyramid { angle_deg } => {
            // points P with ((P - A)·d)^2 >= cos^2 |P - A|^2 and (P - A)·d > 0, along the ray
            let d = lamp.axis_down;
            let _ = angle_deg;
            // (a pyramid: the cone through its corners, which holds all of it)
            let c2 = if matches!(light.kind, LightKind::Pyramid { .. }) { 1.0 / (1.0 + 2.0 * lamp.cone_tan * lamp.cone_tan) } else { lamp.cone_cos.powi(2) };
            let co = ray.origin - pos;
            let (dd, cd) = (ray.dir.dot(d), co.dot(d));
            let qa = dd * dd - c2 * ray.dir.dot(ray.dir);
            let qb = 2.0 * (dd * cd - c2 * ray.dir.dot(co));
            let qc = cd * cd - c2 * co.dot(co);
            let inside = |t: f64| {
                let v = co + ray.dir * t;
                let along = v.dot(d);
                along > 0.0 && along * along >= c2 * v.dot(v)
            };
            let disc = qb * qb - 4.0 * qa * qc;
            let mut pieces = Vec::with_capacity(2);
            if disc < 0.0 || qa.abs() < 1e-12 {
                pieces.push((lo, hi));
            } else {
                let s = disc.sqrt();
                let (r1, r2) = ((-qb - s) / (2.0 * qa), (-qb + s) / (2.0 * qa));
                let (r1, r2) = (r1.min(r2), r1.max(r2));
                if qa < 0.0 {
                    pieces.push((r1, r2));
                } else {
                    pieces.push((f64::NEG_INFINITY, r1));
                    pieces.push((r2, f64::INFINITY));
                }
            }
            let mut out: Option<(f64, f64)> = None;
            for (p0, p1) in pieces {
                let (p0, p1) = (p0.max(lo), p1.min(hi));
                if p1 > p0 && inside(0.5 * (p0 + p1)) {
                    out = Some(out.map_or((p0, p1), |(x, y)| (x.min(p0), y.max(p1))));
                }
            }
            return out;
        }
        LightKind::Square | LightKind::Parallel => {
            // a box below the light, in its own space: x and z in -0.5..0.5, y below 0
            let inv = lamp.inv;
            let (o, dir) = (inv.mul_vec(ray.origin - pos), inv.mul_vec(ray.dir));
            let (mut a, mut b) = (lo, hi);
            for (oo, dd, min, max) in [(o.x, dir.x, -0.5, 0.5), (o.y, dir.y, f64::NEG_INFINITY, 0.0), (o.z, dir.z, -0.5, 0.5)] {
                if dd.abs() < 1e-12 {
                    if oo < min || oo > max {
                        return None;
                    }
                } else {
                    let (t0, t1) = ((min - oo) / dd, (max - oo) / dd);
                    a = a.max(t0.min(t1));
                    b = b.min(t0.max(t1));
                }
            }
            (a, b)
        }
    };
    (b > a).then_some((a, b))
}

#[cfg(test)]
mod gel_tests {
    use super::*;
    use crate::engine::scene::{Gel, Light};

    fn spot(gel: &str) -> Object {
        let mut o = Object::new("Spot", Shape::Sphere).at(v3(0.0, 10.0, 0.0));
        o.light = Some(Light { kind: LightKind::Spot { angle_deg: 20.0 }, color: Vec3::ONE, intensity: 1.0, falloff: 0, range: 10.0, edge: 0.0, cast_shadows: false, visible: false, beam: 0.0, size: 1.0, gel: Some(Gel { path: gel.into(), size: 1.0, turn: 0.0 }) });
        o
    }

    #[test]
    fn a_gel_centres_on_the_light_and_its_dark_parts_block() {
        // the stars gel has a star in its middle and is dark between the stars
        let o = spot("builtin:gel-stars");
        let l = o.light.as_ref().unwrap();
        let on_axis = light_sample(&Lamp::new(&o, l), v3(0.0, 0.0, 0.0)).unwrap();
        assert!(on_axis.color.max_comp() > 0.9, "{:?}", on_axis.color);
        let g = l.gel.as_ref().unwrap();
        assert!(gel_colour(g, -0.98, -0.98).max_comp() < 0.1);
        // between two stars, inside the cone, the light is (nearly) stopped
        let between = light_sample(&Lamp::new(&o, l), v3(10.0 * 20f64.to_radians().tan() / 3.0, 0.0, 0.0));
        assert!(between.is_none_or(|s| s.color.max_comp() < 0.1));
    }
}

#[cfg(test)]
mod look_gels {
    /// Development aid: a spotlight through blinds with a beam, and a square light through
    /// stained glass, saved to VF_POST_OUT.
    #[test]
    #[ignore]
    fn look_gels() {
        use crate::engine::math::{v3, Mat3, Vec3};
        use crate::engine::presets::material;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::scene::{Gel, Light, LightKind, Object, Scene, Shape};
        let mut objects = vec![
            Object::new("Floor", Shape::Plane).with_material(material("Plain white")),
            Object::new("Wall", Shape::Cube).at(v3(0.0, 6.0, 8.0)).scaled(v3(40.0, 12.0, 1.0)).with_material(material("Plain white")),
            Object::new("Ball", Shape::Sphere).at(v3(-3.0, 1.5, 3.0)).scaled(Vec3::splat(3.0)).with_material(material("Chrome")),
        ];
        let light = |kind, gel: &str, beam: f64| Light { kind, color: v3(1.0, 0.95, 0.85), intensity: 2.5, falloff: 1, range: 14.0, edge: 0.4, cast_shadows: true, visible: false, beam, size: 1.0, gel: Some(Gel { path: gel.into(), size: 1.0, turn: 0.0 }) };
        let mut s = Object::new("Spot", Shape::Sphere).at(v3(-9.0, 10.0, -4.0)).scaled(Vec3::splat(0.5));
        s.light = Some(light(LightKind::Spot { angle_deg: 22.0 }, "builtin:gel-blinds", 1.2));
        s.transform.rotation = Mat3::aim_deg(v3(-2.0, 5.0, 8.0) - v3(-9.0, 10.0, -4.0));
        objects.push(s);
        let mut q = Object::new("Window", Shape::Sphere).at(v3(5.0, 9.0, 0.0)).scaled(v3(6.0, 1.0, 6.0));
        q.light = Some(light(LightKind::Square, "builtin:gel-stained-glass", 0.0));
        q.transform.rotation = v3(-15.0, 0.0, 10.0);
        objects.push(q);
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 6.0, -18.0);
        camera.look_at(v3(0.0, 3.0, 4.0));
        let sky = crate::engine::sky::Sky { sun_intensity: 0.15, ambient_intensity: 0.25, ..crate::engine::sky::Sky::default() };
        let scene = Scene { camera, sky, objects, max_depth: 3, animation: Default::default() };
        let (w, h) = (640, 360);
        let fb = Framebuffer::new(w, h);
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join("gels.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}

#[cfg(test)]
mod gi_tests {
    use super::*;
    use crate::engine::render::{Framebuffer, RenderSettings};
    use crate::engine::scene::{Object, Scene};

    /// A white floor beside a red wall in sunshine, looked at from above.
    fn room() -> Scene {
        let white = Material { diffuse_color: Vec3::splat(0.5), ambient_color: Vec3::splat(0.5), diffuse: 0.6, ambient: 0.2, ..Material::default() };
        let red = Material { diffuse_color: v3(0.9, 0.05, 0.05), ambient_color: v3(0.9, 0.05, 0.05), diffuse: 0.9, ambient: 0.2, ..Material::default() };
        let objects = vec![
            Object::new("Floor", Shape::Plane).with_material(white),
            Object::new("Wall", Shape::Cube).at(v3(3.0, 4.0, 0.0)).scaled(v3(0.5, 4.0, 8.0)).with_material(red),
        ];
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 12.0, -0.01);
        camera.look_at(v3(0.0, 0.0, 0.0));
        let sky = crate::engine::sky::Sky { sun_azimuth: 270.0, sun_elevation: 50.0, haze: 0.0, cloud_shadows: false, ..crate::engine::sky::Sky::default() };
        Scene { camera, sky, objects, max_depth: 4, animation: Default::default() }
    }

    /// The floor's colour just beside the wall.
    fn floor_by_wall(gi: u32) -> Vec3 {
        let s = room();
        let fb = Framebuffer::new(64, 64);
        crate::engine::render::render(&s, RenderSettings { width: 64, height: 64, antialias: false, gi, ..RenderSettings::default() }, &fb);
        // average a patch of floor next to the wall (the wall is on the right of the picture)
        let mut sum = Vec3::ZERO;
        for y in 28..36 {
            for x in 40..44 {
                let p = fb.get(x, y);
                sum += v3(((p >> 16) & 255) as f64, ((p >> 8) & 255) as f64, (p & 255) as f64);
            }
        }
        sum / 32.0
    }

    #[test]
    fn light_bounces_colour_off_walls() {
        let off = floor_by_wall(0);
        let on = floor_by_wall(2);
        // the white floor picks up red from the wall beside it
        let redness = |c: Vec3| c.x / (c.y + c.z).max(1.0);
        assert!(redness(on) > redness(off) * 1.05, "off {off:?} on {on:?}");
    }

    #[test]
    fn thin_films_shift_colour_with_angle() {
        let a = thin_film(420.0, 1.0);
        let b = thin_film(420.0, 0.3);
        assert!((a - b).length() > 0.1, "{a:?} {b:?}");
        // a thicker film gives another colour seen straight on
        assert!((thin_film(420.0, 1.0) - thin_film(600.0, 1.0)).length() > 0.1);
    }
}

#[cfg(test)]
mod dispersion_tests {
    use super::*;

    #[test]
    fn bands_split_white_and_bend_red_least() {
        let sum = BANDS.iter().fold(Vec3::ZERO, |a, b| a + *b);
        assert!((sum - Vec3::ONE).length() < 1e-9, "{sum:?}");
        let m = Material { refraction: 1.5, dispersion: 0.06, ..Material::default() };
        let iors: Vec<f64> = (0..7).map(|b| band_ior(&m, 1.5, Some(b))).collect();
        assert!(iors.windows(2).all(|w| w[0] < w[1]), "{iors:?}");
        assert!((iors[3] - 1.5).abs() < 1e-12);
        // no dispersion: every band bends alike
        let plain = Material { refraction: 1.5, ..Material::default() };
        assert!((0..7).all(|b| band_ior(&plain, 1.5, Some(b)) == 1.5));
    }
}

#[cfg(test)]
mod look_dispersion {
    /// Development aid: plain glass, crystal and diamond in front of a checkerboard, saved to
    /// VF_POST_OUT.
    #[test]
    #[ignore]
    fn look_dispersion() {
        use crate::engine::math::{v3, Vec3};
        use crate::engine::presets::material;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        use crate::engine::scene::{Object, Scene, Shape};
        let mut board = Object::new("Board", Shape::Cube).at(v3(0.0, 4.0, 6.0)).scaled(v3(24.0, 10.0, 0.5)).with_material(material("Plain white"));
        board.material.maps.color = Some(crate::engine::image_map::MapSlot::new("builtin:checker"));
        board.material.maps.tile = (4.0, 2.0);
        let mut objects = vec![Object::new("Floor", Shape::Plane).with_material(material("Plain white")), board];
        for (k, m) in ["Clear glass", "Crystal", "Diamond"].into_iter().enumerate() {
            objects.push(Object::new(m, Shape::Sphere).at(v3(k as f64 * 4.5 - 4.5, 2.0, 0.0)).scaled(Vec3::splat(3.6)).with_material(material(m)));
        }
        let mut camera = crate::engine::camera::Camera::default();
        camera.position = v3(0.0, 2.5, -9.0);
        camera.look_at(v3(0.0, 2.2, 0.0));
        let scene = Scene { camera, sky: crate::engine::sky::Sky::default(), objects, max_depth: 8, animation: Default::default() };
        let (w, h) = (720, 300);
        let fb = Framebuffer::new(w, h);
        let t = std::time::Instant::now();
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        println!("render {:.1}s", t.elapsed().as_secs_f64());
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join("dispersion.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
