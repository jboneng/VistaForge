//! The scene as one array of words for the GPU renderer (see layout.rs for where things sit).
//! Positions are stored relative to the camera, which keeps them small and precise in the
//! GPU's 32-bit floats.

use super::layout::*;
use crate::engine::geometry::{Aabb, World};
use crate::engine::image_map::{self, Maps, Projection};
use crate::engine::math::{Mat3, Vec3};
use crate::engine::noise::{Basis, Combiner};
use crate::engine::scene::{Boolean, LightKind, Material, Object, Scene, Shape};
use crate::engine::texture::{Blend, BryceFilter, Mapping, Texture};
use std::collections::HashMap;

struct Words(Vec<u32>);

impl Words {
    fn at(&self) -> u32 {
        self.0.len() as u32
    }
    fn u(&mut self, x: u32) {
        self.0.push(x);
    }
    fn f(&mut self, x: f64) {
        self.0.push((x as f32).to_bits());
    }
    fn v(&mut self, v: Vec3) {
        self.f(v.x);
        self.f(v.y);
        self.f(v.z);
    }
    fn m(&mut self, m: &Mat3) {
        for r in &m.m {
            for &x in r {
                self.f(x);
            }
        }
    }
    fn set_u(&mut self, i: u32, x: u32) {
        self.0[i as usize] = x;
    }
    fn set_f(&mut self, i: u32, x: f64) {
        self.0[i as usize] = (x as f32).to_bits();
    }
    fn set_v(&mut self, i: u32, v: Vec3) {
        self.set_f(i, v.x);
        self.set_f(i + 1, v.y);
        self.set_f(i + 2, v.z);
    }
    fn set_m(&mut self, i: u32, m: &Mat3) {
        for (r, row) in m.m.iter().enumerate() {
            for (c, &x) in row.iter().enumerate() {
                self.set_f(i + (r * 3 + c) as u32, x);
            }
        }
    }
    /// Reserve `n` words, returning where they start.
    fn reserve(&mut self, n: u32) -> u32 {
        let at = self.at();
        self.0.resize((at + n) as usize, 0);
        at
    }
}

pub fn basis_id(b: Basis) -> Option<u32> {
    Some(match b {
        Basis::Waves => 0,
        Basis::Tiles => 1,
        Basis::Cells => 2,
        Basis::Linear => 3,
        Basis::Smooth => 4,
        Basis::Fractal => 5,
        Basis::Veins => 6,
        Basis::Spots => 7,
        Basis::Marble => 8,
        Basis::Rings => 9,
        Basis::Checker => 10,
        Basis::Squares => 11,
        Basis::Constant => 12,
        Basis::Speckle => 13,
        Basis::Bryce(n) => 100 + n as u32,
    })
}

fn combiner_id(c: Combiner) -> u32 {
    Combiner::ALL.iter().position(|&x| x == c).unwrap_or(0) as u32
}

fn blend_id(b: Blend) -> u32 {
    Blend::ALL.iter().position(|&x| x == b).unwrap_or(0) as u32
}

fn mapping_id(m: Mapping) -> u32 {
    match m {
        Mapping::Object => 0,
        Mapping::World => 1,
        Mapping::WorldTop => 2,
        Mapping::Spherical => 3,
        Mapping::Cylindrical => 4,
        Mapping::Random => 5,
        Mapping::Stretch => 6,
    }
}

fn projection_id(p: Projection) -> u32 {
    Projection::ALL.iter().position(|&x| x == p).unwrap_or(0) as u32
}

/// The scene packed for the GPU, and the camera position everything is relative to.
pub struct Packed {
    pub words: Vec<u32>,
}

struct Packer<'a> {
    w: Words,
    scene: &'a Scene,
    pictures: HashMap<String, u32>,
    picture_list: Vec<String>,
    meshes: HashMap<usize, u32>,
}

impl<'a> Packer<'a> {
    fn picture(&mut self, path: &str) -> u32 {
        if let Some(&i) = self.pictures.get(path) {
            return i;
        }
        // a picture that does not load acts as no picture at all
        let i = if image_map::picture(path).is_some() {
            self.picture_list.push(path.to_string());
            (self.picture_list.len() - 1) as u32
        } else {
            NONE
        };
        self.pictures.insert(path.to_string(), i);
        i
    }

    fn filter(&mut self, f: Option<&BryceFilter>) {
        match f {
            Some(f) => {
                self.w.u(f.kind as u32);
                self.w.u(f.steps as u32);
                self.w.f(f.a);
                self.w.f(f.b);
            }
            None => {
                for _ in 0..4 {
                    self.w.u(0);
                }
            }
        }
    }

    fn texture(&mut self, t: &Texture) -> u32 {
        let at = self.w.at();
        self.w.u(t.components.len() as u32);
        self.w.u(blend_id(t.blend));
        self.w.u(mapping_id(t.mapping));
        self.w.f(1.0 / t.scale.max(1e-6));
        self.w.f(t.scale);
        let out = t.output.as_ref();
        self.w.u(out.is_some() as u32);
        // output filter: present, then kind, steps, a, b
        let of = out.and_then(|o| o.filter.as_ref());
        self.w.u(of.is_some() as u32);
        self.filter(of);
        for k in 0..3 {
            self.w.v(out.map_or(Vec3::ZERO, |o| o.colours[k]));
        }
        self.w.u(out.is_some_and(|o| o.flat) as u32);
        self.w.f(out.map_or(0.0, |o| o.mix));
        self.w.u(t.components.first().map_or(4, |c| c.octaves));
        self.w.u(0);
        debug_assert_eq!(self.w.at() - at, T_COMPS);
        for c in &t.components {
            let start = self.w.at();
            self.w.u(basis_id(c.basis).unwrap_or(4));
            self.w.u(c.dim as u32);
            self.w.u(c.octaves);
            self.w.u(combiner_id(c.combiner));
            self.w.v(c.frequency);
            let (a, b) = (c.angle.0.to_radians(), c.angle.1.to_radians());
            self.w.f(a.cos());
            self.w.f(a.sin());
            self.w.f(b.cos());
            self.w.f(b.sin());
            self.w.f(c.warp);
            self.w.f(c.low);
            self.w.f(c.high);
            self.w.f(c.gain);
            self.w.v(c.color_a);
            self.w.v(c.color_b);
            self.w.u(c.color_mid.is_some() as u32);
            self.w.v(c.color_mid.unwrap_or(Vec3::ZERO));
            self.w.u(c.linear.is_some() as u32);
            let (s, o) = c.linear.unwrap_or((1.0, 0.0));
            self.w.f(s);
            self.w.f(o);
            self.w.u(c.matrix.is_some() as u32);
            for k in 0..9 {
                self.w.f(c.matrix.map_or(0.0, |m| m[k]));
            }
            self.w.u(c.filter.is_some() as u32);
            self.filter(c.filter.as_ref());
            let ph = c.phase.as_ref();
            self.w.u(ph.is_some() as u32);
            for k in 0..9 {
                self.w.f(ph.map_or(0.0, |p| p.matrix[k]));
            }
            self.w.u(ph.map_or(4, |p| basis_id(p.basis).unwrap_or(4)));
            self.w.u(ph.map_or(3, |p| p.dim as u32));
            self.w.u(ph.map_or(0, |p| p.octaves));
            self.w.u(ph.map_or(0, |p| combiner_id(p.combiner)));
            self.w.f(ph.map_or(0.0, |p| p.amount));
            debug_assert_eq!(self.w.at() - start, COMP_STRIDE);
        }
        at
    }

    fn maps(&mut self, m: &Maps) -> u32 {
        let slots = [&m.color, &m.bump, &m.normal, &m.specular, &m.reflection, &m.transparency, &m.glow, &m.environment];
        let pics: Vec<(u32, f64, bool)> = slots.iter().map(|s| s.as_ref().map_or((NONE, 0.0, false), |s| (self.picture(&s.path), s.strength, s.invert))).collect();
        let at = self.w.at();
        self.w.u(projection_id(m.projection));
        self.w.f(m.tile.0);
        self.w.f(m.tile.1);
        self.w.f(m.offset.0);
        self.w.f(m.offset.1);
        for (p, s, inv) in pics {
            self.w.u(p);
            self.w.f(s);
            self.w.u(inv as u32);
        }
        debug_assert_eq!(self.w.at() - at, MAPS_STRIDE);
        at
    }

    fn material(&mut self, m: &Material) -> u32 {
        let tex = m.texture.as_ref().map(|t| self.texture(t));
        let vol = m.volume.as_ref().map(|v| {
            let at = self.w.at();
            self.w.f(v.density);
            self.w.f(v.edge);
            self.w.f(v.fuzz);
            self.w.f(v.scale);
            self.w.f(v.stretch);
            self.w.u(v.detail);
            self.w.u(v.fire as u32);
            self.w.f(v.fire_strength);
            self.w.u(v.self_shadow as u32);
            self.w.u(v.seed);
            at
        });
        let maps = (m.maps.any_surface() || m.maps.environment.is_some()).then(|| self.maps(&m.maps));
        let at = self.w.at();
        self.w.v(m.diffuse_color);
        self.w.v(m.ambient_color);
        self.w.v(m.specular_color);
        self.w.v(m.transparent_color);
        self.w.f(m.diffuse);
        self.w.f(m.ambient);
        self.w.f(m.specular);
        self.w.f(m.specular_exponent);
        self.w.f(m.metallic);
        self.w.f(m.transparency);
        self.w.f(m.reflection);
        self.w.f(m.refraction);
        self.w.f(m.bump);
        let flags = (m.tex_diffuse as u32) * MF_TEX_DIFFUSE
            | (m.tex_bump as u32) * MF_TEX_BUMP
            | (m.tex_ambient as u32) * MF_TEX_AMBIENT
            | (m.receive_shadows as u32) * MF_RECEIVE
            | (m.cast_shadows as u32) * MF_CAST
            | (m.fresnel as u32) * MF_FRESNEL;
        self.w.u(flags);
        self.w.v(m.glow_color * m.glow);
        self.w.u(tex.unwrap_or(NONE));
        self.w.u(maps.unwrap_or(NONE));
        self.w.f(m.dispersion);
        self.w.u(vol.unwrap_or(NONE));
        self.w.u(0);
        debug_assert_eq!(self.w.at() - at, MAT_STRIDE);
        at
    }

    fn terrain(&mut self, hf: &crate::engine::terrain::HeightField) -> u32 {
        let (nb, bmin, bmax) = hf.blocks();
        let h = self.w.at();
        for &v in &hf.h {
            self.w.u(v.to_bits());
        }
        let bmin_at = self.w.at();
        for &v in bmin {
            self.w.u(v.to_bits());
        }
        let bmax_at = self.w.at();
        for &v in bmax {
            self.w.u(v.to_bits());
        }
        let grad = self.w.at();
        for k in 0..256 {
            self.w.v(hf.gradient.get(k).copied().unwrap_or(Vec3::ZERO));
        }
        let at = self.w.at();
        self.w.u(hf.n as u32);
        self.w.u(hf.hmin.to_bits());
        self.w.u(hf.hmax.to_bits());
        self.w.u(nb as u32);
        self.w.u(h);
        self.w.u(bmin_at);
        self.w.u(bmax_at);
        self.w.u(grad);
        self.w.u(hf.use_gradient as u32);
        self.w.f(hf.gradient_shift);
        self.w.u(hf.smooth as u32);
        self.w.u(hf.symmetric as u32);
        at
    }

    fn mesh(&mut self, m: &std::sync::Arc<crate::engine::mesh::Mesh>) -> u32 {
        let key = std::sync::Arc::as_ptr(m) as usize;
        if let Some(&at) = self.meshes.get(&key) {
            return at;
        }
        let (nodes, order) = m.tree();
        let pos = self.w.at();
        for p in &m.positions {
            for &x in p {
                self.w.u(x.to_bits());
            }
        }
        let norm = self.w.at();
        for p in &m.normals {
            for &x in p {
                self.w.u(x.to_bits());
            }
        }
        let col = if !m.colors.is_empty() && m.colors.len() == m.positions.len() {
            let at = self.w.at();
            for p in &m.colors {
                for &x in p {
                    self.w.u(x.to_bits());
                }
            }
            at
        } else {
            NONE
        };
        let uv = self.w.at();
        for p in &m.uvs {
            for &x in p {
                self.w.u(x.to_bits());
            }
        }
        let tris = self.w.at();
        for t in &m.tris {
            let a: [u32; 10] = (*t).into();
            for x in a {
                self.w.u(x);
            }
        }
        let miss = misses(&nodes.iter().map(|n| (n.2, n.3)).collect::<Vec<_>>());
        let nodes_at = self.w.at();
        for (k, (lo, hi, start, count)) in nodes.iter().enumerate() {
            for &x in lo.iter().chain(hi.iter()) {
                self.w.u(x.to_bits());
            }
            self.w.u(miss[k]);
            self.w.u(*start);
            self.w.u(*count);
        }
        let order_at = self.w.at();
        for &k in &order {
            self.w.u(k);
        }
        let at = self.w.at();
        self.w.u(if nodes.is_empty() { 0 } else { m.tris.len() as u32 });
        self.w.u(pos);
        self.w.u(norm);
        self.w.u(m.normals.len() as u32);
        self.w.u(col);
        self.w.u(tris);
        self.w.u(nodes_at);
        self.w.u(order_at);
        self.w.u(uv);
        self.w.u(m.uvs.len() as u32);
        self.meshes.insert(key, at);
        at
    }
}

impl<'a> Packer<'a> {
    fn blob(&mut self, b: &crate::engine::blob::Blob) -> u32 {
        let (parts, thr) = b.gpu_parts();
        let at = self.w.at();
        self.w.u(parts.len() as u32);
        self.w.f(thr);
        for (m, b0, k) in &parts {
            self.w.m(m);
            self.w.v(*b0);
            self.w.f(*k);
        }
        at
    }

    fn waves(&mut self, wf: &crate::engine::waves::WaveField) -> u32 {
        let g = wf.gpu();
        let at = self.w.at();
        self.w.u(g.swell.len() as u32);
        self.w.u(g.ripples.len() as u32);
        self.w.f(g.sharp);
        self.w.f(g.shift);
        self.w.f(g.reach);
        self.w.f(g.steep);
        self.w.f(g.steep_max);
        self.w.f(g.spread);
        self.w.f(g.foam);
        self.w.v(g.foam_color);
        self.w.f(g.shortest);
        for t in g.swell.iter().chain(g.ripples.iter()) {
            for &x in t {
                self.w.f(x);
            }
        }
        at
    }

    fn particles(&mut self, pf: &crate::engine::particles::ParticleField, cam: Vec3) -> u32 {
        let (grains, nodes) = pf.gpu();
        let miss = misses(&nodes.iter().map(|n| (n.2, n.3)).collect::<Vec<_>>());
        let nodes_at = self.w.at();
        for (k, (lo, hi, first, count)) in nodes.iter().enumerate() {
            self.w.v(*lo - cam);
            self.w.v(*hi - cam);
            self.w.u(miss[k]);
            self.w.u(*first);
            self.w.u(*count);
        }
        let grains_at = self.w.at();
        for (a, b, r, tint) in &grains {
            self.w.v(*a - cam);
            self.w.v(*b - cam);
            self.w.f(*r);
            self.w.v(*tint);
        }
        let at = self.w.at();
        self.w.u(if nodes.is_empty() { NONE } else { nodes_at });
        self.w.u(grains_at);
        at
    }
}

fn shape_kind(s: &Shape) -> u32 {
    match s {
        Shape::Sphere => K_SPHERE,
        Shape::Cube => K_CUBE,
        Shape::Cylinder => K_CYLINDER,
        Shape::Cone => K_CONE,
        Shape::Pyramid => K_PYRAMID,
        Shape::Torus { .. } => K_TORUS,
        Shape::Disc => K_DISC,
        Shape::Square => K_SQUARE,
        Shape::Plane => K_PLANE,
        Shape::Terrain(_) => K_TERRAIN,
        Shape::Mesh(_) => K_MESH,
        Shape::Blob(_) => K_BLOB,
    }
}

fn bool_id(b: Boolean) -> u32 {
    match b {
        Boolean::Neutral => B_NEUTRAL,
        Boolean::Positive => B_POSITIVE,
        Boolean::Negative => B_NEGATIVE,
        Boolean::Intersect => B_INTERSECT,
    }
}

/// How an object takes part in shadows: 0 casts none, 1 any hit blocks the light, 2 the
/// light is dimmed (see-through, cut-outs), as the CPU renderer decides it.
fn shadow_class(o: &Object) -> u32 {
    let mats: Vec<&Material> = if o.parts.is_empty() { vec![&o.material] } else { o.parts.iter().collect() };
    if mats.iter().all(|m| !m.cast_shadows) {
        0
    } else if mats.iter().all(|m| m.cast_shadows && m.transparency <= 0.0 && m.volume.is_none() && m.maps.color.is_none() && m.maps.transparency.is_none()) {
        1
    } else {
        2
    }
}

/// Whether a shape has an inside for the boolean cuts.
fn convex(s: &Shape) -> bool {
    matches!(s, Shape::Sphere | Shape::Cube | Shape::Pyramid | Shape::Cylinder | Shape::Cone)
}

/// Pack the scene the CPU renderer has prepared in `world` (with its caustics photons, if
/// any), with `soft_shadows` rays per light.
pub fn pack(world: &World, soft_shadows: u32) -> Packed {
    let scene = world.scene;
    let cam = scene.camera.position;
    let mut p = Packer { w: Words(vec![0; HEADER_LEN as usize]), scene, pictures: HashMap::new(), picture_list: Vec::new(), meshes: HashMap::new() };
    // the noise lattice
    for (k, &t) in crate::engine::noise::T.iter().enumerate() {
        p.w.set_u(H_TABLE + k as u32, t as u32);
    }
    // camera
    let c = &scene.camera;
    let b = c.basis();
    p.w.set_v(H_CAM_RIGHT, b.mul_vec(Vec3::X));
    p.w.set_v(H_CAM_UP, b.mul_vec(Vec3::Y));
    p.w.set_v(H_CAM_FWD, b.mul_vec(Vec3::Z));
    use crate::engine::camera::Projection as P;
    p.w.set_u(H_CAM_PROJ, match c.projection {
        P::Perspective => 0,
        P::Fisheye => 1,
        P::Orthographic => 2,
        P::Panorama => 3,
    });
    p.w.set_f(H_CAM_FOV, c.fov);
    p.w.set_f(H_ZOOM, c.zoom.0.max(1e-6));
    p.w.set_f(H_ZOOM + 1, c.zoom.1.max(1e-6));
    p.w.set_f(H_PAN, c.pan.0);
    p.w.set_f(H_PAN + 1, c.pan.1);
    p.w.set_f(H_ORTHO_W, c.ortho_width);
    p.w.set_f(H_APERTURE, c.aperture);
    p.w.set_f(H_FOCUS, c.focus_distance);
    p.w.set_u(H_DOF, c.has_depth_of_field() as u32);
    p.w.set_v(H_CAM_POS, cam);
    // sky
    let s = &scene.sky;
    let (dome, horizon) = s.dome_horizon();
    p.w.set_u(S_ATMOS, s.atmosphere as u32);
    p.w.set_v(S_FLAT, s.flat_color);
    p.w.set_v(S_DOME, dome);
    p.w.set_v(S_HORIZON, horizon);
    p.w.set_f(S_SPREAD, s.horizon_spread);
    p.w.set_v(S_SUN_DIR, s.sun_dir());
    p.w.set_f(S_SUN_INT, s.sun_intensity);
    p.w.set_v(S_HALO_COL, s.sun_halo_color);
    p.w.set_f(S_GLOW_EXP, s.glow_exponent);
    p.w.set_f(S_DISC_R, (s.disc_size * 1.22).to_radians());
    p.w.set_u(S_SUN_VISIBLE, s.sun_visible as u32);
    p.w.set_u(S_RINGS, s.rings as u32);
    p.w.set_f(S_RING_INT, s.ring_intensity);
    p.w.set_f(S_RING_W, s.ring_width);
    p.w.set_v(S_DISC_COL, s.sun_disc_color);
    p.w.set_u(S_CUM_ON, s.cumulus.enabled as u32);
    p.w.set_f(S_CUM_H, s.cumulus.height);
    p.w.set_v(S_CUM_COL, s.cumulus.color);
    p.w.set_u(S_STR_ON, s.stratus.enabled as u32);
    p.w.set_f(S_STR_H, s.stratus.height);
    p.w.set_v(S_STR_COL, s.stratus.color);
    p.w.set_f(S_COVER, s.cover);
    p.w.set_f(S_AMP, s.amplitude);
    p.w.set_f(S_FREQ, s.frequency);
    p.w.set_f(S_COFF, s.cloud_offset.0);
    p.w.set_f(S_COFF + 1, s.cloud_offset.1);
    p.w.set_f(S_TURB, s.turbulence);
    p.w.set_u(S_CLOUD_SHADOWS, s.cloud_shadows as u32);
    p.w.set_f(S_HAZE, s.haze);
    p.w.set_v(S_HAZE_COL, s.haze_color);
    p.w.set_f(S_HAZE_START, s.haze_start);
    p.w.set_f(S_HAZE_SCALE, s.haze_scale);
    p.w.set_f(S_FOG_AMT, s.fog_amount);
    p.w.set_f(S_FOG_H, s.fog_height);
    p.w.set_v(S_FOG_COL, s.fog_color);
    p.w.set_u(S_RAINBOW, s.rainbow as u32);
    p.w.set_f(S_RB_DIST, s.rainbow_distance);
    p.w.set_f(S_RB_VIS, s.rainbow_visibility);
    p.w.set_v(S_AMBIENT, s.ambient());
    p.w.set_f(S_SHADOW_INT, s.shadow_intensity);
    p.w.set_u(S_SKY_LIGHT, s.sky_light as u32);
    p.w.set_u(S_STARS, s.stars as u32);
    p.w.set_v(S_SUN_LIGHT, s.sun_light());
    p.w.set_f(S_SUN_ELEV, s.sun_elevation);
    p.w.set_v(S_HORIZON_RAW, s.horizon_color);
    p.w.set_v(S_DOME_RAW, s.dome_color);
    p.w.set_f(S_SUN_SPREAD, (s.disc_size * 1.22).to_radians());
    p.w.set_u(H_MAX_DEPTH, scene.max_depth);
    p.w.set_u(H_SOFT, soft_shadows);

    // objects, as the CPU renderer prepared them (a melted group of metaballs is one more
    // entry that stands in for its members): shapes and materials first, then the records
    let objs = &world.objs;
    let n = objs.len();
    let mut slot = HashMap::new();
    for (k, pr) in objs.iter().enumerate() {
        if pr.melt.is_none() {
            slot.insert(pr.index, k as u32);
        }
    }
    let mut data = Vec::with_capacity(n);
    for pr in objs {
        let o = &scene.objects[pr.index];
        let shape = match (&pr.melt, &o.shape) {
            (Some(m), _) => match &m.0 {
                Shape::Blob(b) => p.blob(b),
                _ => NONE,
            },
            (None, Shape::Terrain(hf)) => p.terrain(hf),
            (None, Shape::Mesh(m)) => p.mesh(m),
            (None, Shape::Blob(b)) => p.blob(b),
            _ => NONE,
        };
        let waves = pr.waves.as_ref().map_or(NONE, |wf| p.waves(wf));
        let parts_field = pr.particles.as_ref().map_or(NONE, |pf| p.particles(pf, cam));
        let mat = p.material(&o.material);
        let parts: Vec<u32> = o.parts.iter().map(|m| p.material(m)).collect();
        let parts_at = p.w.at();
        for &m in &parts {
            p.w.u(m);
        }
        // a melted group's members: their entry and their parts in the group's shape
        let melt_at = p.w.at();
        let mut nmelt = 0;
        if let Some(m) = &pr.melt {
            for (i, range) in &m.1 {
                p.w.u(slot.get(i).copied().unwrap_or(NONE));
                p.w.u(range.start as u32);
                p.w.u(range.end as u32);
                nmelt += 1;
            }
        }
        data.push((shape, mat, parts_at, parts.len() as u32, waves, parts_field, melt_at, nmelt));
    }
    // boolean partners: for each object the negatives (and the other intersects) of its group
    let group_list = |pred: &dyn Fn(&Object) -> bool, k: usize| -> Vec<u32> {
        let me = &scene.objects[objs[k].index];
        if objs[k].melt.is_some() || me.group == 0 || !matches!(me.boolean, Boolean::Positive | Boolean::Intersect) {
            return Vec::new();
        }
        objs.iter().enumerate().filter(|&(j, pr)| j != k && pr.melt.is_none() && scene.objects[pr.index].group == me.group && pred(&scene.objects[pr.index])).map(|(j, _)| j as u32).collect()
    };
    let mut partners = Vec::new();
    for k in 0..n {
        let negs = group_list(&|o: &Object| o.boolean == Boolean::Negative, k);
        let isect = if scene.objects[objs[k].index].boolean == Boolean::Intersect { group_list(&|o: &Object| o.boolean == Boolean::Intersect, k) } else { Vec::new() };
        let neg_at = p.w.at();
        for &j in &negs {
            p.w.u(j);
        }
        let is_at = p.w.at();
        for &j in &isect {
            p.w.u(j);
        }
        partners.push((neg_at, negs.len() as u32, is_at, isect.len() as u32));
    }
    let obj_at = p.w.reserve(OBJ_STRIDE * n as u32);
    let mut boxes: Vec<Option<Aabb>> = Vec::with_capacity(n);
    for (k, pr) in objs.iter().enumerate() {
        let o = &scene.objects[pr.index];
        let r = obj_at + k as u32 * OBJ_STRIDE;
        let aabb = pr.aabb.map(|b| Aabb { min: b.min - cam, max: b.max - cam });
        // waves, particles and melted members are not in the tree (as on the CPU)
        boxes.push(aabb.filter(|_| pr.waves.is_none() && pr.particles.is_none() && !pr.melted));
        let (shape, mat, parts_at, nparts, waves, parts_field, melt_at, nmelt) = data[k];
        let (neg_at, nneg, is_at, nis) = partners[k];
        p.w.set_u(r + O_KIND, if pr.melt.is_some() { K_BLOB } else { shape_kind(&o.shape) });
        p.w.set_f(r + O_PARAM, if let Shape::Torus { minor } = o.shape { minor } else { 0.0 });
        p.w.set_u(r + O_DATA, shape);
        p.w.set_m(r + O_M, &pr.m);
        p.w.set_m(r + O_INV, &pr.inv);
        p.w.set_m(r + O_NM, &pr.nm);
        p.w.set_v(r + O_POS, pr.pos - cam);
        if let Some(b) = aabb {
            p.w.set_v(r + O_LO, b.min);
            p.w.set_v(r + O_HI, b.max);
            p.w.set_u(r + O_HAS_BOX, 1);
        }
        p.w.set_u(r + O_BOOL, bool_id(pr.boolean));
        p.w.set_u(r + O_GROUP, pr.group);
        p.w.set_u(r + O_MAT, mat);
        p.w.set_u(r + O_PARTS, parts_at);
        p.w.set_u(r + O_NPARTS, nparts);
        p.w.set_u(r + O_SHADOW, shadow_class(o));
        p.w.set_u(r + O_NEG_OFF, neg_at);
        p.w.set_u(r + O_NEG_N, nneg);
        p.w.set_u(r + O_ISECT_OFF, is_at);
        p.w.set_u(r + O_ISECT_N, nis);
        p.w.set_v(r + O_SCALE, o.transform.scale);
        p.w.set_u(r + O_SCENE_IDX, pr.index as u32);
        p.w.set_u(r + O_CSG, (pr.melt.is_none() && convex(&o.shape)) as u32);
        p.w.set_u(r + O_WAVES, waves);
        p.w.set_u(r + O_PARTICLES, parts_field);
        p.w.set_u(r + O_MELT_OFF, melt_at);
        p.w.set_u(r + O_MELT_N, nmelt);
        p.w.set_u(r + O_MELTED, pr.melted as u32);
    }
    p.w.set_u(H_N_OBJ, n as u32);
    p.w.set_u(H_OBJ_OFF, obj_at);

    // the search tree over the objects with a box, as the CPU renderer builds it
    let mut items: Vec<u32> = (0..n as u32).filter(|&k| boxes[k as usize].is_some()).collect();
    let unbounded: Vec<u32> = (0..n as u32).filter(|&k| boxes[k as usize].is_none() && !objs[k as usize].melted).collect();
    let mut nodes: Vec<(Vec3, Vec3, u32, u32)> = Vec::new();
    if !items.is_empty() {
        let n = items.len();
        tree_node(&mut nodes, &mut items, &boxes, 0, n);
    }
    let miss = misses(&nodes.iter().map(|n| (n.2, n.3)).collect::<Vec<_>>());
    let nodes_at = p.w.at();
    for (k, (lo, hi, first, count)) in nodes.iter().enumerate() {
        p.w.v(*lo);
        p.w.v(*hi);
        p.w.u(miss[k]);
        p.w.u(*first);
        p.w.u(*count);
    }
    let items_at = p.w.at();
    for &k in &items {
        p.w.u(k);
    }
    let unb_at = p.w.at();
    for &k in &unbounded {
        p.w.u(k);
    }
    p.w.set_u(H_N_NODES, nodes.len() as u32);
    p.w.set_u(H_NODES_OFF, nodes_at);
    p.w.set_u(H_ITEMS_OFF, items_at);
    p.w.set_u(H_N_UNB, unbounded.len() as u32);
    p.w.set_u(H_UNB_OFF, unb_at);

    // water and other see-through planes the camera may be under
    let water: Vec<u32> = objs.iter().enumerate().filter(|(_, pr)| pr.melt.is_none() && matches!(scene.objects[pr.index].shape, Shape::Plane) && scene.objects[pr.index].material.transparency > 0.0).map(|(k, _)| k as u32).collect();
    let water_at = p.w.at();
    for &k in &water {
        p.w.u(k);
    }
    p.w.set_u(H_N_WATER, water.len() as u32);
    p.w.set_u(H_WATER_OFF, water_at);

    // lights
    let lights: Vec<(&Object, &crate::engine::scene::Light)> = scene.lights().filter(|(_, _, l)| l.intensity.abs() >= 1e-4).map(|(_, o, l)| (o, l)).collect();
    let gels: Vec<u32> = lights.iter().map(|(_, l)| match &l.gel {
        Some(g) if l.kind != LightKind::Point => p.picture(&g.path),
        _ => NONE,
    }).collect();
    let lights_at = p.w.at();
    for (k, (o, l)) in lights.iter().enumerate() {
        let start = p.w.at();
        let rot = Mat3::euler_deg(o.transform.rotation);
        let (kind, angle) = match l.kind {
            LightKind::Point => (0, 0.0),
            LightKind::Spot { angle_deg } => (1, angle_deg.clamp(1.0, 89.0).to_radians()),
            LightKind::Square => (2, 0.0),
            LightKind::Parallel => (3, 0.0),
        };
        p.w.u(kind);
        p.w.f(angle.cos());
        p.w.f(angle.tan());
        p.w.v(l.color);
        p.w.f(l.intensity);
        p.w.u(l.falloff as u32);
        p.w.f(l.range);
        p.w.f(l.edge);
        p.w.u(l.cast_shadows as u32);
        p.w.f(l.size);
        p.w.v(o.transform.position - cam);
        p.w.m(&rot);
        p.w.v(rot.mul_vec(-Vec3::Y));
        p.w.m(&(rot * Mat3::scale(o.transform.scale)).inverse());
        p.w.v(o.transform.scale);
        let g = l.gel.as_ref();
        p.w.u(gels[k]);
        p.w.f(g.map_or(1.0, |g| g.size));
        let (gs, gc) = g.map_or(0.0, |g| g.turn).to_radians().sin_cos();
        p.w.f(gs);
        p.w.f(gc);
        p.w.f(l.beam);
        debug_assert_eq!(p.w.at() - start, LIGHT_STRIDE);
    }
    p.w.set_u(H_N_LIGHTS, lights.len() as u32);
    p.w.set_u(H_BEAMS, lights.iter().any(|(_, l)| l.beam > 0.0) as u32);
    p.w.set_f(H_PIXEL, world.pixel);

    // caustics: the photons in a k-d tree, for finding the nearest ones round a point
    p.w.set_u(H_PHOTONS, NONE);
    if let Some(pm) = &world.photons {
        let (photons, _, radius) = pm.gpu();
        if !photons.is_empty() {
            let mut order: Vec<u32> = (0..photons.len() as u32).collect();
            let mut nodes: Vec<(u32, u32, u32, [f32; 6])> = Vec::with_capacity(photons.len());
            kd_build(photons, &mut order, &mut nodes);
            let at = p.w.at();
            for &(i, flags, right, bx) in &nodes {
                let ph = &photons[i as usize];
                for x in ph.pos.iter().chain(ph.dir.iter()).chain(ph.power.iter()) {
                    p.w.u(x.to_bits());
                }
                p.w.u(flags);
                p.w.u(right);
                for x in bx {
                    p.w.u(x.to_bits());
                }
            }
            p.w.set_u(H_PHOTONS, at);
            p.w.set_f(H_PH_RADIUS, radius);
        }
    }
    p.w.set_u(H_LIGHTS_OFF, lights_at);

    // pictures last: their table, then their texels
    let table = p.w.reserve(PIC_STRIDE * p.picture_list.len() as u32);
    for (k, path) in p.picture_list.clone().iter().enumerate() {
        let pic = image_map::picture(path).expect("checked when listed");
        let (hdr, texels) = pic.gpu_texels();
        let at = p.w.at();
        p.w.0.extend_from_slice(&texels);
        let r = table + k as u32 * PIC_STRIDE;
        p.w.set_u(r, pic.width);
        p.w.set_u(r + 1, pic.height);
        p.w.set_u(r + 2, hdr as u32);
        p.w.set_u(r + 3, at);
    }
    p.w.set_u(H_PIC_OFF, table);
    let _ = p.scene;
    Packed { words: p.w.0 }
}

/// Where to go when a node of a search tree is missed or finished (NONE: the end), for a
/// tree laid out with each inner node's left child right after it and its right child at
///  (count 0); a leaf has its items' start and count. The GPU walks the tree without a
/// stack by these links.
fn misses(nodes: &[(u32, u32)]) -> Vec<u32> {
    let mut miss = vec![NONE; nodes.len()];
    for i in 0..nodes.len() {
        let (start, count) = nodes[i];
        if count == 0 {
            miss[i + 1] = start;
            miss[start as usize] = miss[i];
        }
    }
    miss
}

/// A k-d tree over the photons in `order`: each node is the median photon along the longest
/// side of its part, its left part follows it, then its right part. Appends (photon, flags,
/// where the right part starts, the box round the part) to `nodes`; flags hold the axis and
/// which parts exist.
fn kd_build(photons: &[crate::engine::caustics::Photon], order: &mut [u32], nodes: &mut Vec<(u32, u32, u32, [f32; 6])>) {
    if order.is_empty() {
        return;
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for &i in order.iter() {
        for a in 0..3 {
            lo[a] = lo[a].min(photons[i as usize].pos[a]);
            hi[a] = hi[a].max(photons[i as usize].pos[a]);
        }
    }
    let axis = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
    let mid = order.len() / 2;
    order.select_nth_unstable_by(mid, |&a, &b| photons[a as usize].pos[axis].total_cmp(&photons[b as usize].pos[axis]));
    let me = nodes.len();
    let (left, rest) = order.split_at_mut(mid);
    let (node, right) = rest.split_first_mut().expect("mid is inside");
    nodes.push((*node, axis as u32 | if left.is_empty() { 0 } else { 4 } | if right.is_empty() { 0 } else { 8 }, 0, [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]));
    kd_build(photons, left, nodes);
    nodes[me].2 = nodes.len() as u32;
    kd_build(photons, right, nodes);
}

/// A node of the object search tree, split at the median of the longest axis (as World does).
fn tree_node(nodes: &mut Vec<(Vec3, Vec3, u32, u32)>, items: &mut [u32], boxes: &[Option<Aabb>], start: usize, end: usize) -> usize {
    let bx = |k: u32| boxes[k as usize].expect("tree objects have a box");
    let (mut lo, mut hi) = (Vec3::splat(f64::INFINITY), Vec3::splat(f64::NEG_INFINITY));
    for &k in &items[start..end] {
        let b = bx(k);
        lo = lo.min(b.min);
        hi = hi.max(b.max);
    }
    let me = nodes.len();
    nodes.push((lo, hi, start as u32, (end - start) as u32));
    if end - start <= 3 {
        return me;
    }
    let ext = hi - lo;
    let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
    let centre = |k: &u32| {
        let b = bx(*k);
        let c = (b.min + b.max) * 0.5;
        [c.x, c.y, c.z][axis]
    };
    let mid = (start + end) / 2;
    items[start..end].select_nth_unstable_by(mid - start, |a, b| centre(a).total_cmp(&centre(b)));
    tree_node(nodes, items, boxes, start, mid);
    let right = tree_node(nodes, items, boxes, mid, end);
    nodes[me].2 = right as u32;
    nodes[me].3 = 0;
    me
}

/// Which of the shader's optional features (gpu::FEATURES, by bit) the scene needs.
pub fn features(world: &World) -> u32 {
    let scene = world.scene;
    let mut f = 0;
    let mats = || scene.objects.iter().filter(|o| !o.hidden && o.light.is_none()).flat_map(|o| std::iter::once(&o.material).chain(o.parts.iter()));
    let bryce = |b: Basis| matches!(b, Basis::Bryce(_));
    if mats().any(|m| m.texture.as_ref().is_some_and(|t| t.components.iter().any(|c| bryce(c.basis) || c.phase.as_ref().is_some_and(|p| bryce(p.basis))))) {
        f |= 1;
    }
    if mats().any(|m| m.volume.is_some()) {
        f |= 2;
    }
    if scene.lights().any(|(_, _, l)| l.beam > 0.0 && l.intensity.abs() >= 1e-4) {
        f |= 4;
    }
    if world.photons.is_some() {
        f |= 8;
    }
    if world.objs.iter().any(|p| matches!(scene.objects[p.index].shape, Shape::Blob(_))) {
        f |= 16;
    }
    if world.objs.iter().any(|p| p.waves.is_some()) {
        f |= 32;
    }
    if world.objs.iter().any(|p| p.particles.is_some()) {
        f |= 64;
    }
    if mats().any(|m| m.dispersion > 0.0 && m.transparency > 0.0) {
        f |= 128;
    }
    f
}
