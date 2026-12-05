//! Showcase scenes: a chrome and crystal chess set on a polished board, a coral reef under a
//! rippling sea with fish and sharks, and a dawn above a sea of clouds among alpine spires.

use super::blob::{Blob, BlobPart};
use super::camera::Camera;
use super::image_map::{MapSlot, Projection};
use super::lathe::{self, Lathe, PathKind, Sweep};
use super::math::{v3, Mat3, Vec3};
use super::presets::material;
use super::scene::{Gel, Light, LightKind, Material, Object, Scene, Shape};
use super::sky::Sky;

fn lamp(name: &str, at: Vec3, kind: LightKind, color: Vec3, intensity: f64, range: f64) -> Object {
    let mut o = Object::new(name, Shape::Sphere).at(at).scaled(Vec3::splat(0.6));
    o.light = Some(Light { kind, color, intensity, falloff: 1, range, edge: 0.6, cast_shadows: true, visible: false, beam: 0.0, size: 1.0, gel: None });
    o
}

fn aim(o: &mut Object, at: Vec3) {
    o.transform.rotation = Mat3::aim_deg(at - o.transform.position);
}

// ---------- the chess set ----------

/// Height of each kind of piece, and the square size.
const SQUARE: f64 = 2.0;
const BOARD_TOP: f64 = 0.9;

/// A lathe piece standing on a square: the object, and how many world units one profile unit is.
fn piece(kind: &str, height: f64, file: f64, rank: f64, m: &Material) -> (Object, f64) {
    let mut l = Lathe::preset(kind).unwrap_or_default();
    l.segments = 72;
    let profile_h = l.profile.iter().map(|p| p[1]).fold(0.0, f64::max);
    let mut o = lathe::new_lathe(l, height);
    o.name = kind.into();
    o.material = m.clone();
    o.transform.position = v3((file - 3.5) * SQUARE, BOARD_TOP + height * 0.5, (rank - 3.5) * SQUARE);
    (o, height / profile_h)
}

/// A knight: a short lathe foot with a swept head on top, facing `facing` degrees.
fn knight(file: f64, rank: f64, m: &Material, facing: f64) -> Vec<Object> {
    let foot = Lathe {
        profile: vec![[0.0, 0.0], [0.66, 0.0], [0.66, 0.0], [0.66, 0.12], [0.66, 0.12], [0.6, 0.2], [0.52, 0.24], [0.52, 0.24], [0.52, 0.32], [0.52, 0.32], [0.44, 0.38], [0.4, 0.45], [0.0, 0.45]],
        smooth: true,
        segments: 72,
        angle: 360.0,
    };
    let at = v3((file - 3.5) * SQUARE, BOARD_TOP, (rank - 3.5) * SQUARE);
    let mut base = lathe::new_lathe(foot, 0.62);
    base.name = "Knight".into();
    base.material = m.clone();
    base.transform.position = at + v3(0.0, 0.31, 0.0);
    let head_shape = Sweep { outline: lathe::outline("Knight").unwrap(), smooth: true, path: PathKind::Straight, length: 0.42, segments: 2, caps: true, ..Sweep::default() };
    let mut head = lathe::new_sweep(head_shape, 1.95);
    head.name = "Knight head".into();
    head.material = m.clone();
    head.transform.rotation = v3(0.0, facing, 0.0);
    head.transform.position = at + v3(0.0, 0.55 + head.transform.scale.y * 0.5, 0.0);
    vec![base, head]
}

/// The extra parts that finish a piece: battlements, a crown of balls, a cross.
fn trimmings(kind: &str, o: &Object, unit: f64, m: &Material) -> Vec<Object> {
    let base = o.transform.position - v3(0.0, o.transform.scale.y * 0.5, 0.0);
    let mut out = Vec::new();
    match kind {
        "Rook" => {
            for k in 0..4 {
                let a = k as f64 * 90.0 + 45.0;
                let (s, c) = a.to_radians().sin_cos();
                let r = 0.515 * unit;
                out.push(Object::new("Battlement", Shape::Cube).at(base + v3(c * r, 1.9 * unit + 0.12 * unit, s * r)).rotated(v3(0.0, -a, 0.0)).scaled(v3(0.13, 0.24, 0.36) * unit).with_material(m.clone()));
            }
        }
        "Queen" => {
            for k in 0..8 {
                let a = (k as f64 * 45.0).to_radians();
                let r = 0.43 * unit;
                out.push(Object::new("Crown ball", Shape::Sphere).at(base + v3(a.cos() * r, 2.34 * unit, a.sin() * r)).scaled(Vec3::splat(0.13 * unit)).with_material(m.clone()));
            }
        }
        "King" => {
            let top = base + v3(0.0, 2.45 * unit, 0.0);
            out.push(Object::new("Cross", Shape::Cube).at(top + v3(0.0, 0.28 * unit, 0.0)).scaled(v3(0.12, 0.56, 0.12) * unit).with_material(m.clone()));
            out.push(Object::new("Cross bar", Shape::Cube).at(top + v3(0.0, 0.36 * unit, 0.0)).scaled(v3(0.36, 0.12, 0.12) * unit).with_material(m.clone()));
        }
        _ => {}
    }
    out
}

/// Black and white marble squares, polished.
fn board_material() -> Material {
    let mut m = Material {
        diffuse_color: Vec3::ONE,
        ambient_color: Vec3::ONE,
        diffuse: 0.85,
        ambient: 0.35,
        specular: 0.6,
        specular_exponent: 90.0,
        reflection: 0.22,
        fresnel: true,
        ..Material::default()
    };
    m.maps.color = Some(MapSlot::new("builtin:checker"));
    m.maps.projection = Projection::Top;
    m
}

/// A chrome army and a crystal one, mid-game on a polished marble board under a spotlight
/// through Venetian blinds: lathes, a swept knight's head, gels, beams, dispersion, caustics.
pub fn chess_scene() -> Scene {
    let chrome = material("Chrome");
    let crystal = material("Crystal");
    let mut objects = vec![
        Object::new("Table", Shape::Plane).with_material(Material { diffuse_color: v3(0.12, 0.07, 0.05), ambient_color: v3(0.12, 0.07, 0.05), reflection: 0.08, ..material("Polished wood") }),
        Object::new("Board frame", Shape::Cube).at(v3(0.0, 0.35, 0.0)).scaled(v3(18.4, 0.7, 18.4)).with_material(material("Polished wood")),
        Object::new("Board", Shape::Cube).at(v3(0.0, 0.8, 0.0)).scaled(v3(16.0, 0.2, 16.0)).with_material(board_material()),
    ];
    // (file, rank) of each piece, mid-game: a few pawns forward, a knight out, one pawn taken
    let back = ["Rook", "Knight", "Bishop", "Queen", "King", "Bishop", "Knight", "Rook"];
    let heights = |k: &str| match k {
        "Pawn" => 2.0,
        "Rook" => 2.2,
        "Bishop" => 2.7,
        "Queen" => 3.0,
        "King" => 3.1,
        _ => 2.5,
    };
    for (side, m, home, pawns, facing) in [(0, &chrome, 0.0, 1.0, 90.0), (1, &crystal, 7.0, 6.0, -90.0)] {
        for (f, kind) in back.iter().enumerate() {
            let mut file = f as f64;
            let mut rank = home;
            // white's king-side knight has come out to f3
            if side == 0 && f == 6 {
                file = 5.0;
                rank = 2.0;
            }
            if *kind == "Knight" {
                objects.extend(knight(file, rank, m, facing));
                continue;
            }
            let (o, unit) = piece(kind, heights(kind), file, rank, m);
            objects.extend(trimmings(kind, &o, unit, m));
            objects.push(o);
        }
        for f in 0..8 {
            let rank = match (side, f) {
                (0, 4) => 3.0, // e4
                (0, 3) => 3.0, // d4
                (1, 4) => 4.0, // e5
                (1, 2) => continue, // taken: lying beside the board
                _ => pawns,
            };
            objects.push(piece("Pawn", heights("Pawn"), f as f64, rank, m).0);
        }
    }
    // the taken crystal pawn, on its side by the board
    let (mut fallen, _) = piece("Pawn", 2.0, 0.0, 0.0, &crystal);
    fallen.transform.position = v3(11.2, 0.62, -3.0);
    fallen.transform.rotation = v3(0.0, 30.0, 90.0);
    objects.push(fallen);

    // a spotlight through Venetian blinds, its beam showing in the air
    let mut key = lamp("Key light (blinds)", v3(-16.0, 20.0, -10.0), LightKind::Spot { angle_deg: 24.0 }, v3(1.0, 0.94, 0.82), 2.6, 26.0);
    aim(&mut key, v3(0.5, 0.0, 1.0));
    if let Some(l) = &mut key.light {
        l.gel = Some(Gel { path: "builtin:gel-blinds".into(), size: 0.8, turn: 12.0 });
        l.beam = 0.9;
        l.size = 1.5;
    }
    objects.push(key);
    // a cool fill from the far side and a warm rim from behind
    objects.push(lamp("Fill light", v3(18.0, 10.0, 8.0), LightKind::Point, v3(0.45, 0.55, 0.85), 0.7, 24.0));
    let mut rim = lamp("Rim light", v3(4.0, 14.0, 22.0), LightKind::Spot { angle_deg: 30.0 }, v3(1.0, 0.75, 0.5), 1.4, 26.0);
    aim(&mut rim, v3(0.0, 2.0, 0.0));
    objects.push(rim);

    let sky = Sky {
        atmosphere: false,
        flat_color: v3(0.015, 0.015, 0.025),
        sun_intensity: 0.0,
        sun_visible: false,
        ambient_color: v3(0.5, 0.52, 0.6),
        ambient_intensity: 0.18,
        shadow_intensity: 0.92,
        halo: 0.45,
        halo_size: 0.02,
        ..Sky::default()
    };
    let mut camera = Camera::default();
    camera.fov = 42.0;
    camera.position = v3(-15.5, 8.0, -19.5);
    camera.look_at(v3(0.5, 1.6, 1.5));
    camera.aperture = 0.18;
    camera.focus_distance = (v3(-1.0, 2.0, 7.0) - camera.position).length();
    Scene { camera, sky, objects, max_depth: 8, animation: Default::default() }
}

#[cfg(test)]
mod look {
    use super::*;

    /// Development aid: render a showcase scene (VF_SCENE = chess or reef) to VF_POST_OUT;
    /// with VF_SAVE, also save it to the Desktop.
    #[test]
    #[ignore]
    fn look_showcase() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let which = std::env::var("VF_SCENE").unwrap_or("chess".into());
        let scene = match which.as_str() {
            "reef" => reef_scene(),
            _ => chess_scene(),
        };
        let num = |k: &str, d: u32| std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
        let (w, h) = (num("VF_W", 640), num("VF_H", 360));
        let fb = Framebuffer::new(w, h);
        let t = std::time::Instant::now();
        let settings = RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: num("VF_SOFT", 0), caustics: num("VF_CAUSTICS", 0), gi: 0, ..Default::default() };
        let mut scene = scene;
        if std::env::var("VF_NODISP").is_ok() {
            for o in &mut scene.objects {
                o.material.dispersion = 0.0;
            }
        }
        if std::env::var("VF_NOBEAM").is_ok() {
            for o in &mut scene.objects {
                if let Some(l) = &mut o.light {
                    l.beam = 0.0;
                }
            }
        }
        if std::env::var("VF_NOGLASS").is_ok() {
            for o in &mut scene.objects {
                o.material.transparency = 0.0;
            }
        }
        if std::env::var("VF_NODOF").is_ok() {
            scene.camera.aperture = 0.0;
        }
        render(&scene, settings, &fb);
        println!("{} objects, render {:.1}s", scene.objects.len(), t.elapsed().as_secs_f64());
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join(format!("{which}.png")), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
        if std::env::var("VF_SAVE").is_ok() {
            let name = if which == "reef" { "Coral Reef" } else { "Chrome Chess" };
            let doc = crate::engine::scene_file::Document { width: 1920, height: 1080, sampling: Sampling::One, antialias: true, soft_shadows: 8, caustics: 2, ..Default::default() };
            let p = std::path::PathBuf::from(format!("C:/Users/jbone/Desktop/{name}.vfscene"));
            crate::engine::scene_file::save(&p, &scene, &doc).unwrap();
            println!("saved {} bytes", std::fs::metadata(&p).unwrap().len());
        }
    }
}

// ---------- the coral reef ----------

fn plain(c: Vec3) -> Material {
    Material { diffuse_color: c, ambient_color: c, diffuse: 0.85, ambient: 0.35, specular: 0.25, specular_exponent: 30.0, ..Material::default() }
}

/// A creature or a cluster made of several objects, laid out in its own space (nose along +x,
/// up along +y), to be placed and turned as one.
struct Body {
    parts: Vec<Object>,
}

impl Body {
    /// Every part placed at `at`, turned by `turn` (degrees, as objects take them), `k` times
    /// the size.
    fn place(&self, at: Vec3, turn: Vec3, k: f64, name: &str) -> Vec<Object> {
        let r = Mat3::euler_deg(turn);
        self.parts
            .iter()
            .map(|p| {
                let mut o = p.clone();
                o.name = format!("{name} {}", p.name);
                o.transform.position = at + r.mul_vec(p.transform.position * k);
                o.transform.rotation = (r * Mat3::euler_deg(p.transform.rotation)).to_euler_deg();
                o.transform.scale = p.transform.scale * k;
                o
            })
            .collect()
    }
}

/// A body along +x from a (radius, distance) profile running tail to nose, `length` long,
/// `height` tall and `width` wide in the middle; its skin wraps round it (u round, v along).
fn hull(profile: Vec<[f64; 2]>, segments: u32, length: f64, height: f64, width: f64, m: &Material) -> Object {
    let mut o = lathe::new_lathe(Lathe { profile, smooth: true, segments, angle: 360.0 }, length);
    o.name = "body".into();
    // the lathe's axis (y) turned to +x, its x side to the belly
    o.transform.rotation = v3(0.0, 0.0, -90.0);
    o.transform.scale = v3(height, length, width);
    o.transform.position = Vec3::ZERO;
    o.material = m.clone();
    o
}

/// A thin flat fin from an outline drawn in the creature's side view (x along the body, y up),
/// `thick` through, at its true size and place.
fn fin(name: &str, outline: Vec<[f64; 2]>, thick: f64, m: &Material) -> Object {
    let (lo, hi) = outline.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
    let s = Sweep { outline, smooth: true, path: PathKind::Straight, length: thick, segments: 1, caps: true, ..Sweep::default() };
    let ext = lathe::build_sweep(&s).1;
    let mut o = lathe::new_sweep(s, ext.max_comp());
    o.name = name.into();
    o.material = m.clone();
    o.transform.position = v3((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, 0.0);
    o
}

/// The same fin turned flat and out to one side (pectoral fins): `side` +1 right, -1 left,
/// drooping by `droop` degrees, its root at `root`.
fn side_fin(name: &str, outline: Vec<[f64; 2]>, thick: f64, m: &Material, side: f64, droop: f64, root: Vec3) -> Object {
    let mut o = fin(name, outline, thick, m);
    // the outline's y (how far out) goes sideways, tipped down
    let turn = Mat3::euler_deg(v3(side * (90.0 + droop), 0.0, 0.0));
    o.transform.position = root + turn.mul_vec(o.transform.position);
    o.transform.rotation = turn.to_euler_deg();
    o
}

/// A shark about 10 units long, nose along +x: a smooth spindle body, tall sickle dorsal fin,
/// long swept pectorals, a crescent tail with the long upper lobe, small second dorsal and
/// anal fins, eyes and gill slits; slate grey above, white below.
fn shark() -> Body {
    let mut skin = Material { specular: 0.35, specular_exponent: 35.0, ..plain(Vec3::ONE) };
    skin.maps.color = Some(MapSlot::new("builtin:shark-skin"));
    let fin_m = Material { specular: 0.3, specular_exponent: 30.0, ..plain(v3(0.36, 0.41, 0.47)) };
    let profile = vec![[0.0, 0.0], [0.3, 0.03], [0.36, 0.45], [0.55, 1.4], [0.82, 2.6], [1.0, 3.8], [1.08, 4.8], [1.05, 5.7], [0.93, 6.5], [0.73, 7.3], [0.47, 8.0], [0.2, 8.4], [0.0, 8.55]];
    // the body runs from x = -4.28 (tail stock) to +4.28 (nose)
    let mut parts = vec![hull(profile, 72, 8.55, 2.1, 1.85, &skin)];
    parts.push(fin("dorsal fin", vec![[1.4, -0.1], [1.0, 0.6], [0.45, 1.3], [-0.15, 1.95], [-0.15, 1.95], [-0.22, 1.45], [-0.32, 0.85], [-0.55, 0.3], [-0.85, 0.0], [-0.85, 0.0], [0.3, -0.25]], 0.13, &fin_m));
    parts.last_mut().unwrap().transform.position += v3(0.4, 0.8, 0.0);
    parts.push(fin("second dorsal", vec![[0.3, -0.05], [0.05, 0.35], [-0.15, 0.42], [-0.15, 0.42], [-0.2, 0.25], [-0.35, 0.0], [-0.35, 0.0], [0.0, -0.1]], 0.07, &fin_m));
    parts.last_mut().unwrap().transform.position += v3(-2.55, 0.4, 0.0);
    parts.push(fin("anal fin", vec![[0.3, 0.05], [0.05, -0.32], [-0.15, -0.4], [-0.15, -0.4], [-0.2, -0.22], [-0.35, 0.0], [-0.35, 0.0], [0.0, 0.1]], 0.07, &fin_m));
    parts.last_mut().unwrap().transform.position += v3(-2.4, -0.38, 0.0);
    // the tail: a tall crescent, upper lobe longer, set on the tail stock
    parts.push(fin(
        "tail",
        vec![[0.35, 0.22], [-0.3, 0.8], [-1.1, 1.75], [-1.5, 2.15], [-1.5, 2.15], [-1.35, 1.7], [-1.05, 1.0], [-0.8, 0.35], [-0.72, 0.0], [-0.72, 0.0], [-0.92, -0.45], [-1.2, -1.05], [-1.2, -1.05], [-0.88, -0.9], [-0.35, -0.42], [0.35, -0.18]],
        0.1,
        &fin_m,
    ));
    parts.last_mut().unwrap().transform.position += v3(-4.2, 0.1, 0.0);
    // pectoral fins, long and swept back like wings
    for side in [1.0, -1.0] {
        let wing = vec![[0.55, 0.0], [0.3, 0.45], [-0.25, 1.15], [-0.85, 1.85], [-1.05, 2.0], [-1.05, 2.0], [-0.95, 1.6], [-0.55, 0.85], [-0.35, 0.3], [-0.35, 0.0], [-0.35, 0.0]];
        parts.push(side_fin("pectoral fin", wing, 0.1, &fin_m, side, 12.0, v3(1.7, -0.55, side * 0.6)));
    }
    // eyes and gill slits
    let dark = Material { specular: 1.0, specular_exponent: 120.0, reflection: 0.2, ..plain(v3(0.02, 0.02, 0.025)) };
    for side in [1.0, -1.0] {
        parts.push(Object::new("eye", Shape::Sphere).at(v3(3.25, 0.22, side * 0.5)).scaled(Vec3::splat(0.16)).with_material(dark.clone()));
        for g in 0..5 {
            let x = 2.15 + g as f64 * 0.16;
            parts.push(Object::new("gill slit", Shape::Cube).at(v3(x, -0.05, side * 0.86)).rotated(v3(0.0, side * 12.0, -8.0)).scaled(v3(0.035, 0.55, 0.06)).with_material(Material { ..plain(v3(0.2, 0.23, 0.27)) }));
        }
    }
    Body { parts }
}

/// A reef fish about 2 units long, nose along +x: `depth` is how tall the body is for its
/// length (tangs are deep and flat), with a tail fin and long fins above and below.
fn fish(skin: &Material, fins: &Material, depth: f64, width: f64) -> Body {
    let profile = vec![[0.0, 0.0], [0.09, 0.03], [0.11, 0.16], [0.3, 0.36], [0.43, 0.56], [0.41, 0.76], [0.28, 0.9], [0.12, 0.98], [0.0, 1.0]];
    let len = 2.0;
    let mut parts = vec![hull(profile, 28, len, depth * len * 0.85, width, skin)];
    let h = depth * len * 0.42;
    let t = h.max(0.35) * 0.8;
    parts.push(fin("tail", vec![[0.18, 0.08], [-0.15, 0.32 * t / 0.4], [-0.32, 0.45 * t / 0.4], [-0.32, 0.45 * t / 0.4], [-0.24, 0.15], [-0.24, 0.0], [-0.24, -0.15], [-0.32, -0.45 * t / 0.4], [-0.32, -0.45 * t / 0.4], [-0.15, -0.32 * t / 0.4], [0.18, -0.08]], 0.035, fins));
    parts.last_mut().unwrap().transform.position += v3(-1.0, 0.0, 0.0);
    parts.push(fin("back fin", vec![[0.5, -0.12], [0.3, 0.08], [-0.2, 0.18], [-0.55, 0.16], [-0.68, 0.0], [-0.68, 0.0], [0.0, -0.2]], 0.035, fins));
    parts.last_mut().unwrap().transform.position += v3(0.0, h * 0.78, 0.0);
    parts.push(fin("belly fin", vec![[0.2, 0.1], [0.0, -0.1], [-0.35, -0.15], [-0.5, -0.02], [-0.5, -0.02], [0.0, 0.14]], 0.035, fins));
    parts.last_mut().unwrap().transform.position += v3(-0.2, -h * 0.78, 0.0);
    let eye = Material { specular: 1.0, specular_exponent: 120.0, ..plain(v3(0.02, 0.02, 0.02)) };
    for side in [1.0, -1.0] {
        parts.push(Object::new("eye", Shape::Sphere).at(v3(0.62, h * 0.2, side * width * 0.32)).scaled(Vec3::splat(0.14)).with_material(eye.clone()));
    }
    Body { parts }
}

/// The seabed's height under (x, z).
struct Ground<'a> {
    world: super::geometry::World<'a>,
}

impl Ground<'_> {
    fn at(&self, x: f64, z: f64) -> f64 {
        let r = super::math::Ray::new(v3(x, 100.0, z), v3(0.0, -1.0, 0.0));
        self.world.nearest(&r, 0.0, f64::INFINITY).map_or(0.0, |h| h.point.y)
    }
}

/// Seeded random numbers for placing things.
struct Dice(super::math::Rng);

impl Dice {
    fn f(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.0.next_f64()
    }
}

/// A coral reef under a rippling sea, seen from low down looking up: sharks glide across the
/// bright surface, god rays slant down, the sun's caustics ripple over the sand, and the reef
/// is crowded with brain corals, staghorn, sea fans, sponges, an anemone and its clownfish,
/// tangs and a swirling school of blue fish. Far things fade into the blue-green haze.
pub fn reef_scene() -> Scene {
    let mut d = Dice(super::math::Rng::new(2025));
    let mut objects = Vec::new();

    // the sea floor: soft sandy hills, and the reef's rocky mound rising from them
    let mut sand_hf = super::terrain::HeightField::generate(128, super::terrain::TerrainStyle::Hills, 9);
    sand_hf.use_gradient = false;
    let sand_m = Material { bump: 0.15, ..plain(v3(0.72, 0.66, 0.52)) };
    let sand = Object::new("Sea floor", Shape::Terrain(Box::new(sand_hf))).at(v3(0.0, -2.0, 30.0)).scaled(v3(220.0, 4.0, 220.0)).with_material(sand_m.clone());
    let mut mound_hf = super::terrain::HeightField::generate(128, super::terrain::TerrainStyle::Island, 31);
    mound_hf.use_gradient = false;
    let mound = Object::new("Reef rock", Shape::Terrain(Box::new(mound_hf))).at(v3(2.0, -2.5, 34.0)).scaled(v3(80.0, 9.0, 46.0)).with_material(Material { bump: 0.5, ..material("Granite") });
    let ground_scene = Scene { camera: Camera::default(), sky: Sky::default(), objects: vec![sand.clone(), mound.clone()], max_depth: 1, animation: Default::default() };
    let ground = Ground { world: super::geometry::World::new(&ground_scene) };
    objects.push(sand);
    objects.push(mound);
    objects.push(Object::new("Far sand", Shape::Plane).at(v3(0.0, -1.5, 0.0)).with_material(sand_m));

    // the sea's surface, seen from below: gentle waves that focus the sun into caustics
    let mut sea = Object::new("Sea surface", Shape::Plane).at(v3(0.0, 26.0, 0.0)).with_material(Material { transparent_color: v3(0.45, 0.8, 0.85), transparency: 0.85, reflection: 0.15, ..material("Water") });
    sea.waves = super::waves::Waves::preset("Breeze");
    objects.push(sea);

    // brain corals on the mound
    let brain_colours = [v3(0.92, 0.66, 0.38), v3(0.75, 0.82, 0.42), v3(0.95, 0.55, 0.5), v3(0.85, 0.75, 0.5)];
    for k in 0..12 {
        let (x, z) = (d.f(-22.0, 24.0), d.f(9.0, 34.0));
        let mut o = super::blob::new_object(Blob::preset("Brain coral").unwrap(), d.f(3.0, 5.5));
        o.name = format!("Brain coral {}", k + 1);
        o.material = Material { bump: 0.35, specular: 0.3, ..plain(brain_colours[k % 4]) };
        o.material.texture = Some(super::presets::texture("Water ripples"));
        o.material.tex_bump = true;
        o.material.tex_diffuse = false;
        o.transform.position = v3(x, ground.at(x, z) + o.transform.scale.y * 0.35, z);
        o.transform.rotation.y = d.f(0.0, 360.0);
        objects.push(o);
    }

    // staghorn coral and sea fans, grown in the Tree Lab, in bright reef colours
    let coral_colours = [v3(1.0, 0.45, 0.3), v3(1.0, 0.72, 0.3), v3(0.85, 0.4, 0.85), v3(0.35, 0.75, 0.95)];
    for k in 0..22 {
        let (x, z) = (d.f(-28.0, 30.0), d.f(10.0, 40.0));
        let mut t = super::tree::Tree::preset(super::tree::TreeKind::Dead);
        t.seed = 11 + k;
        t.bark_color = coral_colours[k as usize % 4];
        t.trunk = 0.055;
        t.twist = 0.45;
        t.spread = 50.0;
        let mut o = super::tree::new_object(t, d.f(3.5, 6.0));
        o.name = format!("Staghorn coral {}", k + 1);
        for m in o.parts.iter_mut().chain(std::iter::once(&mut o.material)) {
            m.ambient = 0.55;
            m.specular = 0.2;
        }
        o.transform.position = v3(x, ground.at(x, z) + o.transform.scale.y * 0.45, z);
        o.transform.rotation.y = d.f(0.0, 360.0);
        objects.push(o);
    }
    for k in 0..7 {
        let (x, z) = (d.f(-36.0, 36.0), d.f(26.0, 56.0));
        let mut t = super::tree::Tree::preset(super::tree::TreeKind::Bush);
        t.seed = 40 + k;
        t.leaves = 0.0;
        t.levels = 4;
        t.branches = 7;
        t.bark_color = [v3(0.75, 0.2, 0.7), v3(0.95, 0.3, 0.35), v3(0.95, 0.75, 0.25)][k as usize % 3];
        let mut o = super::tree::new_object(t, d.f(7.0, 10.0));
        o.name = format!("Sea fan {}", k + 1);
        for m in o.parts.iter_mut().chain(std::iter::once(&mut o.material)) {
            m.ambient = 0.6;
        }
        o.transform.scale.z *= 0.1;
        o.transform.position = v3(x, ground.at(x, z) + o.transform.scale.y * 0.45, z);
        o.transform.rotation.y = d.f(-35.0, 35.0);
        objects.push(o);
    }

    // tube sponges: hollow lathes in clusters
    let tube = Lathe {
        profile: vec![[0.0, 0.0], [0.42, 0.0], [0.42, 0.0], [0.38, 1.0], [0.44, 2.2], [0.5, 3.0], [0.5, 3.0], [0.4, 3.0], [0.4, 3.0], [0.35, 2.2], [0.3, 1.0], [0.0, 0.8]],
        smooth: true,
        segments: 36,
        angle: 360.0,
    };
    let sponge_colours = [v3(0.6, 0.3, 0.85), v3(1.0, 0.8, 0.2), v3(0.95, 0.45, 0.2), v3(0.4, 0.35, 0.9)];
    for k in 0..6 {
        let (x, z) = (d.f(-24.0, 26.0), d.f(10.0, 34.0));
        for j in 0..5 {
            let (ox, oz) = (d.f(-1.8, 1.8), d.f(-1.8, 1.8));
            let mut o = lathe::new_lathe(tube.clone(), d.f(2.5, 5.0));
            o.name = format!("Tube sponge {}", k * 5 + j + 1);
            o.material = Material { bump: 0.2, ambient: 0.5, ..plain(sponge_colours[k % 4]) };
            o.transform.position = v3(x + ox, ground.at(x + ox, z + oz) + o.transform.scale.y * 0.45, z + oz);
            o.transform.rotation = v3(d.f(-14.0, 14.0), 0.0, d.f(-14.0, 14.0));
            objects.push(o);
        }
    }

    // the anemone in front: a low disc of a foot and a crowd of swaying tentacles
    let (ax, az) = (-5.0, 4.0);
    let ay = ground.at(ax, az);
    let mut foot = super::blob::new_object(Blob::new(vec![BlobPart::stretched(Vec3::ZERO, v3(1.8, 0.7, 1.8)), BlobPart::stretched(v3(0.0, 0.45, 0.0), v3(1.5, 0.45, 1.5))], 0.3), 4.2);
    foot.name = "Anemone".into();
    foot.material = Material { ambient: 0.5, ..plain(v3(0.9, 0.35, 0.5)) };
    foot.transform.position = v3(ax, ay + foot.transform.scale.y * 0.35, az);
    objects.push(foot);
    let tentacle = Sweep { outline: lathe::outline("Circle").unwrap(), smooth: false, path: PathKind::Wave, length: 9.0, amount: 0.7, rise: 0.55, end_scale: 0.2, segments: 28, caps: true, ..Sweep::default() };
    let tip = Material { glow: 0.25, glow_color: v3(1.0, 0.6, 0.8), ambient: 0.6, ..plain(v3(1.0, 0.62, 0.78)) };
    for ring in 0..3 {
        let n = [12, 16, 20][ring];
        let r = [0.3, 0.8, 1.3][ring];
        for k in 0..n {
            let a = k as f64 / n as f64 * 360.0 + d.f(-6.0, 6.0) + ring as f64 * 9.0;
            let mut o = lathe::new_sweep(Sweep { amount: d.f(0.45, 0.9), ..tentacle.clone() }, d.f(2.6, 3.6));
            o.name = format!("Anemone tentacle {}", ring * 20 + k + 1);
            o.material = tip.clone();
            // the path runs along z: stand it up, then lean it out from the middle
            let lean = 10.0 + ring as f64 * 18.0 + d.f(-5.0, 5.0);
            o.transform.rotation = v3(-90.0 + lean, a, 0.0);
            let (s, c) = a.to_radians().sin_cos();
            let len = o.transform.scale.z;
            let up = (lean.to_radians()).cos();
            let out = (lean.to_radians()).sin();
            o.transform.position = v3(ax + s * (r + out * len * 0.5), ay + 1.2 + up * len * 0.5, az + c * (r + out * len * 0.5));
            objects.push(o);
        }
    }

    // kelp at the sides and back: tall twisting ribbons swept up a wave
    let ribbon = vec![[-0.5, -0.04], [-0.5, -0.04], [0.5, -0.04], [0.5, -0.04], [0.5, 0.04], [0.5, 0.04], [-0.5, 0.04], [-0.5, 0.04]];
    for k in 0..12 {
        let side = if k % 2 == 0 { -1.0 } else { 1.0 };
        let (x, z) = (side * d.f(22.0, 45.0), d.f(10.0, 70.0));
        let s = Sweep { outline: ribbon.clone(), path: PathKind::Wave, length: d.f(16.0, 22.0), amount: d.f(1.0, 2.0), rise: d.f(0.6, 1.2), twist: d.f(90.0, 360.0), end_scale: 0.7, segments: 80, caps: true, ..Sweep::default() };
        let mut o = lathe::new_sweep(s, d.f(16.0, 22.0));
        o.name = format!("Kelp {}", k + 1);
        o.material = Material { transparency: 0.3, transparent_color: v3(0.6, 0.85, 0.3), ambient: 0.5, ..plain(v3(0.4, 0.55, 0.15)) };
        o.transform.rotation = v3(-90.0, d.f(0.0, 360.0), 0.0);
        o.transform.position = v3(x, ground.at(x, z) + o.transform.scale.z * 0.5 - 0.3, z);
        objects.push(o);
    }

    // fish
    let mut clown_skin = Material { specular: 0.7, specular_exponent: 70.0, ambient: 0.5, ..plain(Vec3::ONE) };
    clown_skin.maps.color = Some(MapSlot::new("builtin:clownfish"));
    let clown_fins = Material { ambient: 0.5, ..plain(v3(1.0, 0.45, 0.08)) };
    let clown = fish(&clown_skin, &clown_fins, 0.5, 0.42);
    for k in 0..3 {
        let a = k as f64 * 2.2 + 0.5;
        let at = v3(ax + a.cos() * 3.2, ay + 3.6 + k as f64 * 0.7, az + a.sin() * 2.6);
        objects.extend(clown.place(at, v3(0.0, -a.to_degrees() - 90.0, d.f(-8.0, 8.0)), 0.75, &format!("Clownfish {}", k + 1)));
    }
    let tang_skin = Material { specular: 0.6, specular_exponent: 60.0, ambient: 0.5, ..plain(v3(1.0, 0.86, 0.12)) };
    let tang = fish(&tang_skin, &tang_skin, 0.85, 0.22);
    for k in 0..6 {
        let at = v3(d.f(2.0, 16.0), d.f(5.0, 10.0), d.f(8.0, 22.0));
        objects.extend(tang.place(at, v3(0.0, d.f(150.0, 210.0), d.f(-6.0, 6.0)), d.f(0.8, 1.1), &format!("Yellow tang {}", k + 1)));
    }
    let blue_skin = Material { specular: 0.9, specular_exponent: 90.0, reflection: 0.12, metallic: 0.3, ambient: 0.5, ..plain(v3(0.12, 0.42, 1.0)) };
    let chromis = fish(&blue_skin, &blue_skin, 0.55, 0.3);
    for k in 0..70 {
        // a ball of fish turning round a point, each one along the turn
        let a = k as f64 * 0.37;
        let r = 3.0 + (k % 6) as f64 * 0.85;
        let at = v3(-13.0 + a.cos() * r, 11.0 + ((k * 7) % 11) as f64 * 0.45 + a.sin() * 1.0, 20.0 + a.sin() * r);
        objects.extend(chromis.place(at, v3(0.0, -a.to_degrees() - 90.0, 0.0), d.f(0.4, 0.55), &format!("Blue fish {}", k + 1)));
    }

    // two sharks gliding across, seen against the bright surface
    let sh = shark();
    objects.extend(sh.place(v3(-3.0, 15.5, 16.0), v3(0.0, -14.0, 4.0), 1.15, "Shark 1"));
    objects.extend(sh.place(v3(16.0, 19.0, 36.0), v3(6.0, 168.0, -3.0), 0.95, "Shark 2"));

    // bubbles rising from the anemone
    let (p, look) = super::particles::Particles::preset("Bubbles").unwrap();
    let mut bubbles = Object::new("Bubbles", Shape::Cube).at(v3(ax + 1.0, ay + 11.0, az + 0.5)).scaled(v3(2.5, 20.0, 2.5));
    bubbles.material = super::particles::Particles::material(&look);
    bubbles.particles = Some(super::particles::Particles { count: 110, ..p });
    objects.push(bubbles);

    // god rays: wide parallel lights just under the surface, through a rippled gel
    for (k, &(x, z, tilt)) in [(-14.0, 26.0, 14.0), (6.0, 30.0, 10.0), (20.0, 44.0, 16.0), (-28.0, 46.0, 12.0)].iter().enumerate() {
        let mut o = Object::new(&format!("Sun shaft {}", k + 1), Shape::Sphere).at(v3(x, 25.5, z)).scaled(v3(6.0, 1.0, 6.0));
        o.light = Some(Light {
            kind: LightKind::Parallel,
            color: v3(0.8, 0.97, 1.0),
            intensity: 0.3,
            falloff: 0,
            range: 20.0,
            edge: 1.4,
            cast_shadows: true,
            visible: false,
            beam: 0.8,
            size: 1.0,
            gel: Some(Gel { path: "builtin:gel-ripples".into(), size: 0.5, turn: 0.0 }),
        });
        o.transform.rotation = v3(tilt, 0.0, -tilt * 0.5);
        objects.push(o);
    }

    let sky = Sky {
        sun_elevation: 74.0,
        sun_azimuth: 200.0,
        sun_intensity: 1.3,
        sun_color: v3(1.0, 0.97, 0.9),
        dome_color: v3(0.15, 0.55, 0.85),
        horizon_color: v3(0.55, 0.85, 0.95),
        ambient_color: v3(0.45, 0.72, 0.85),
        ambient_intensity: 0.7,
        shadow_intensity: 0.7,
        halo: 0.3,
        halo_size: 0.02,
        ..Sky::default()
    };
    let mut camera = Camera::default();
    camera.fov = 62.0;
    camera.position = v3(0.0, 3.5, -12.0);
    camera.look_at(v3(0.0, 11.0, 24.0));
    Scene { camera, sky, objects, max_depth: 6, animation: Default::default() }
}

#[cfg(test)]
mod creature_tests {
    use super::*;

    #[test]
    fn turned_parts_keep_their_angles() {
        let r = v3(23.0, -41.0, 67.0);
        let back = Mat3::euler_deg(r).to_euler_deg();
        let (a, b) = (Mat3::euler_deg(r), Mat3::euler_deg(back));
        for i in 0..3 {
            for j in 0..3 {
                assert!((a.m[i][j] - b.m[i][j]).abs() < 1e-9);
            }
        }
    }

    /// Development aid: a shark and the fish close up, saved to VF_POST_OUT.
    #[test]
    #[ignore]
    fn look_creatures() {
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let mut objects = vec![Object::new("Floor", Shape::Plane).with_material(plain(v3(0.8, 0.8, 0.75)))];
        objects.extend(shark().place(v3(0.0, 4.0, 0.0), v3(0.0, -25.0, 0.0), 1.0, "Shark"));
        let mut clown_skin = plain(Vec3::ONE);
        clown_skin.maps.color = Some(MapSlot::new("builtin:clownfish"));
        objects.extend(fish(&clown_skin, &plain(v3(1.0, 0.45, 0.08)), 0.5, 0.42).place(v3(-3.0, 1.2, -4.0), v3(0.0, -30.0, 0.0), 1.0, "Clown"));
        let y = plain(v3(1.0, 0.86, 0.12));
        objects.extend(fish(&y, &y, 0.85, 0.22).place(v3(0.5, 1.2, -4.5), v3(0.0, -20.0, 0.0), 1.0, "Tang"));
        let b = plain(v3(0.12, 0.42, 1.0));
        objects.extend(fish(&b, &b, 0.55, 0.3).place(v3(3.5, 1.2, -4.5), v3(0.0, 20.0, 0.0), 1.0, "Chromis"));
        let mut camera = Camera::default();
        camera.position = v3(0.0, 4.0, -13.0);
        camera.look_at(v3(0.0, 2.6, 0.0));
        let scene = Scene { camera, sky: Sky::default(), objects, max_depth: 3, animation: Default::default() };
        let (w, h) = (800, 450);
        let fb = Framebuffer::new(w, h);
        render(&scene, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        let out = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap());
        image::save_buffer(out.join("creatures.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}

/// Dawn above the Spires: an eroded alpine massif and a snowy range rising out of a sea of
/// clouds, seen from grassy highland hills with wildflowers and boulders, where the cloud
/// pools in the hollows. The grass sways in the wind when played.
pub fn spires_scene() -> Scene {
    use super::geometry::World;
    use super::grass::{self, Grass, GrassKind};
    use super::math::Ray;
    use super::rock::{self, Rock, RockKind};
    use super::scatter::{scatter_instanced, ScatterSettings};
    use super::terrain::{Falloff, HeightField, TerrainStyle};

    let mut massif = HeightField::generate(320, TerrainStyle::Alpine, 23);
    massif.erode_water(2.5, 7);
    let massif = Object::new("The Spires", Shape::Terrain(Box::new(massif))).at(v3(150.0, 0.0, 1500.0)).scaled(v3(1600.0, 480.0, 1400.0)).with_material(material("Alpine landscape"));
    let range = HeightField::generate(256, TerrainStyle::Range, 31);
    let range = Object::new("Far range", Shape::Terrain(Box::new(range))).at(v3(0.0, 0.0, 3200.0)).scaled(v3(9000.0, 650.0, 1400.0)).with_material(material("Arctic landscape"));
    let mut hills = HeightField::generate_with(256, TerrainStyle::Hills, 12, Falloff::None);
    hills.erode_water(1.0, 4);
    let hills = Object::new("Lookout hills", Shape::Terrain(Box::new(hills))).at(v3(0.0, 85.0, 40.0)).scaled(v3(700.0, 55.0, 400.0)).with_material(material("Grass & dirt"));
    // the models scattered over the hills, kept out of sight
    let away = v3(0.0, 300.0, -300.0);
    let tuft = Object { name: "Grass tuft".into(), ..grass::new_object(Grass::preset(GrassKind::Meadow), 0.6) }.at(away);
    let flowers = Object { name: "Wildflowers".into(), ..grass::new_object(Grass { flower_color: v3(0.95, 0.55, 0.75), ..Grass::preset(GrassKind::Wildflowers) }, 0.65) }.at(away + v3(3.0, 0.0, 0.0));
    let stone = Object { name: "Boulder".into(), ..rock::new_object(Rock::preset(RockKind::Boulder), 2.5) }.at(away + v3(6.0, 0.0, 0.0));
    let sky = super::presets::sky_library().into_iter().find(|(n, _)| *n == "Above the clouds").map(|(_, s)| s).unwrap_or_default();
    let mut s = Scene { camera: Camera::default(), sky, objects: vec![massif, range, hills, tuft, flowers, stone], max_depth: 6, animation: Default::default() };
    let sea = &mut s.sky.cloud_sea;
    (sea.height, sea.depth, sea.billow_size, sea.billow_height) = (112.0, 120.0, 90.0, 16.0);
    // a low dawn sun behind the left shoulder lights the faces of the spires
    (s.sky.sun_azimuth, s.sky.sun_elevation, s.sky.disc_size, s.sky.haze) = (225.0, 10.0, 3.0, 0.05);
    (s.animation.wind, s.animation.wind_direction, s.animation.length) = (0.4, 60.0, 12.0);
    let layers = [
        (3, ScatterSettings { count: 400_000, seed: 5, scale_min: 0.7, scale_max: 1.5, max_slope: 38.0, altitude: (0.05, 1.0), sway: 0.6, ..Default::default() }),
        (4, ScatterSettings { count: 40_000, seed: 6, scale_min: 0.8, scale_max: 1.2, max_slope: 30.0, altitude: (0.3, 1.0), sway: 0.6, ..Default::default() }),
        (5, ScatterSettings { count: 500, seed: 7, scale_min: 0.3, scale_max: 1.2, max_slope: 50.0, sink: 0.3, ..Default::default() }),
    ];
    for (source, settings) in layers {
        if let Ok(out) = scatter_instanced(&s, source, 2, &settings) {
            s.objects.push(out.object);
        }
        s.objects[source].hidden = true;
    }
    // stand a little behind the highest point at the back of the hills, looking out over them
    let only_hills = Scene { camera: Camera::default(), sky: Sky::default(), objects: vec![s.objects[2].clone()], max_depth: 1, animation: Default::default() };
    let world = World::new(&only_hills);
    let ground = |x: f64, z: f64| world.nearest(&Ray::new(v3(x, 5000.0, z), v3(0.0, -1.0, 0.0)), 1e-6, f64::INFINITY).map_or(0.0, |h| h.point.y);
    let mut top = (f64::MIN, 0.0, 0.0);
    for i in 0..40 {
        for j in 0..30 {
            let (x, z) = (-100.0 + i as f64 * 5.0, -150.0 + j as f64 * 3.0);
            let y = ground(x, z);
            if y > top.0 {
                top = (y, x, z);
            }
        }
    }
    s.camera.position = v3(top.1, top.0 + 4.5, top.2 - 6.0);
    s.camera.look_at(v3(120.0, top.0 - 60.0, 1500.0));
    s.camera.fov = 62.0;
    s
}

#[cfg(test)]
mod spires_tests {
    use super::*;

    #[test]
    fn the_spires_scene_has_its_scatters_and_a_camera_above_the_hills() {
        let s = spires_scene();
        let layers = s.objects.iter().filter(|o| matches!(o.shape, Shape::Instances(_))).count();
        assert_eq!(layers, 3, "grass, wildflowers and boulders");
        // the camera stands above the ground and the clouds, looking out over them
        assert!(s.camera.position.y > s.sky.cloud_sea.height + 10.0, "camera at {}", s.camera.position.y);
        assert!(s.objects.iter().filter(|o| o.hidden).count() == 3, "the scattered models stay out of sight");
    }
}
