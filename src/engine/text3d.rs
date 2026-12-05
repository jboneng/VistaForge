//! 3D text: the letters of a font, extruded into a solid mesh. The letter faces and the
//! sides are separate material parts, so they can be coloured differently.

use super::math::{v3, Vec3};
use super::mesh::{Mesh, Tri, NONE};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Text3d {
    pub text: String,
    /// A built-in font name or the path of a font file (.ttf / .otf).
    pub font: String,
    /// Thickness, as a share of the letter height.
    pub depth: f64,
    /// Extra space between letters, as a share of the letter height.
    pub spacing: f64,
}

impl Default for Text3d {
    fn default() -> Self {
        Text3d { text: "Vista".into(), font: BUILTIN_SANS.into(), depth: 0.3, spacing: 0.0 }
    }
}

pub const BUILTIN_SANS: &str = "Built-in sans";
pub const BUILTIN_MONO: &str = "Built-in mono";

/// A new 3D text object: chrome letter faces with gold sides, the 90s way.
pub fn new_object(t: Text3d, height: f64) -> Result<super::scene::Object, String> {
    let (mesh, size) = build(&t)?;
    let mut o = super::scene::Object::new(&format!("Text {}", t.text.lines().next().unwrap_or("").chars().take(16).collect::<String>()), super::scene::Shape::Mesh(std::sync::Arc::new(mesh)));
    o.transform.scale = size * height;
    o.material = super::presets::material("Chrome");
    o.parts = vec![super::presets::material("Chrome"), super::presets::material("Gold")];
    o.text = Some(t);
    Ok(o)
}

/// Rebuild a text object after its text settings changed, keeping its letter height.
pub fn rebuild(o: &mut super::scene::Object, t: Text3d) -> Result<(), String> {
    let (mesh, size) = build(&t)?;
    // the old letter height: the object's height over the old text's height
    let unit = o.text.as_ref().and_then(|old| build(old).ok()).map_or(1.0, |(_, old)| o.transform.scale.y / old.y.max(1e-9));
    o.shape = super::scene::Shape::Mesh(std::sync::Arc::new(mesh));
    o.transform.scale = size * unit;
    o.text = Some(t);
    Ok(())
}

/// Fonts to offer: the two built in, then bold display fonts this computer has (looked up
/// once).
pub fn font_choices() -> &'static [(String, String)] {
    static FONTS: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    FONTS.get_or_init(find_fonts)
}

fn find_fonts() -> Vec<(String, String)> {
    let mut out = vec![(BUILTIN_SANS.to_string(), BUILTIN_SANS.to_string()), (BUILTIN_MONO.to_string(), BUILTIN_MONO.to_string())];
    let dirs: &[&str] = if cfg!(windows) {
        &["C:\\Windows\\Fonts"]
    } else if cfg!(target_os = "macos") {
        &["/System/Library/Fonts/Supplemental", "/Library/Fonts"]
    } else {
        &["/usr/share/fonts/truetype/msttcorefonts", "/usr/share/fonts/truetype/dejavu", "/usr/share/fonts/truetype/liberation"]
    };
    let wanted = [
        ("Arial Black", &["ariblk.ttf", "Arial Black.ttf"][..]),
        ("Impact", &["impact.ttf", "Impact.ttf"]),
        ("Arial Bold", &["arialbd.ttf", "Arial Bold.ttf"]),
        ("Times Bold", &["timesbd.ttf", "Times New Roman Bold.ttf"]),
        ("Georgia Bold", &["georgiab.ttf", "Georgia Bold.ttf"]),
        ("Verdana Bold", &["verdanab.ttf", "Verdana Bold.ttf"]),
        ("Courier Bold", &["courbd.ttf", "Courier New Bold.ttf"]),
        ("Comic Sans Bold", &["comicbd.ttf", "Comic Sans MS Bold.ttf"]),
        ("DejaVu Sans Bold", &["DejaVuSans-Bold.ttf"]),
        ("Liberation Sans Bold", &["LiberationSans-Bold.ttf"]),
    ];
    for (label, files) in wanted {
        if let Some(p) = dirs.iter().flat_map(|d| files.iter().map(move |f| std::path::Path::new(d).join(f))).find(|p| p.is_file()) {
            out.push((label.to_string(), p.to_string_lossy().into_owned()));
        }
    }
    out
}

fn font_bytes(font: &str) -> Result<Cow<'static, [u8]>, String> {
    match font {
        BUILTIN_SANS => Ok(Cow::Borrowed(epaint_default_fonts::UBUNTU_LIGHT)),
        BUILTIN_MONO => Ok(Cow::Borrowed(epaint_default_fonts::HACK_REGULAR)),
        path => std::fs::read(path).map(Cow::Owned).map_err(|e| format!("Can't read the font {path}: {e}")),
    }
}

type Pt = [f64; 2];

/// Collects a glyph's outline as closed polygons, flattening the curves.
struct Outline {
    contours: Vec<Vec<Pt>>,
    at: Pt,
    dx: f64,
    dy: f64,
    k: f64,
}

impl Outline {
    fn p(&self, x: f32, y: f32) -> Pt {
        [self.dx + x as f64 * self.k, self.dy + y as f64 * self.k]
    }
    fn push(&mut self, p: Pt) {
        if let Some(c) = self.contours.last_mut() {
            if c.last().is_none_or(|q| (q[0] - p[0]).abs() + (q[1] - p[1]).abs() > 1e-9) {
                c.push(p);
            }
        }
        self.at = p;
    }
}

/// Curve steps: enough that letters look round, few enough to keep the mesh small.
const CURVE_STEPS: usize = 8;

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push(Vec::new());
        let p = self.p(x, y);
        self.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, self.p(x1, y1), self.p(x, y));
        for i in 1..=CURVE_STEPS {
            let t = i as f64 / CURVE_STEPS as f64;
            let u = 1.0 - t;
            self.push([u * u * a[0] + 2.0 * u * t * b[0] + t * t * c[0], u * u * a[1] + 2.0 * u * t * b[1] + t * t * c[1]]);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        for i in 1..=CURVE_STEPS {
            let t = i as f64 / CURVE_STEPS as f64;
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.push([w0 * a[0] + w1 * b[0] + w2 * c[0] + w3 * d[0], w0 * a[1] + w1 * b[1] + w2 * c[1] + w3 * d[1]]);
        }
    }
    fn close(&mut self) {}
}

/// A contour without the closing point that repeats its first.
fn closed(mut c: Vec<Pt>) -> Vec<Pt> {
    while c.len() > 1 && c.first() == c.last() {
        c.pop();
    }
    c
}

pub(crate) fn area(c: &[Pt]) -> f64 {
    let mut a = 0.0;
    for i in 0..c.len() {
        let (p, q) = (c[i], c[(i + 1) % c.len()]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a * 0.5
}

fn inside(c: &[Pt], p: Pt) -> bool {
    let mut odd = false;
    let mut j = c.len() - 1;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
        j = i;
    }
    odd
}

fn cross(o: Pt, a: Pt, b: Pt) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Join each hole to the outline around it with a pair of edges, so the shape is one
/// polygon that ear clipping can cut up (the way earcut handles holes).
fn bridge_holes(mut outer: Vec<Pt>, mut holes: Vec<Vec<Pt>>) -> Vec<Pt> {
    // rightmost holes first, so later bridges never cross earlier ones
    holes.sort_by(|a, b| {
        let mx = |h: &Vec<Pt>| h.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        mx(b).total_cmp(&mx(a))
    });
    for hole in holes {
        let (hi, m) = hole.iter().copied().enumerate().max_by(|a, b| a.1[0].total_cmp(&b.1[0])).unwrap();
        // the nearest outline edge straight to the right of the hole's rightmost point
        let mut best: Option<(f64, usize)> = None;
        for i in 0..outer.len() {
            let (a, b) = (outer[i], outer[(i + 1) % outer.len()]);
            if (a[1] > m[1]) != (b[1] > m[1]) || a[1] == m[1] && b[1] != m[1] {
                let t = if (b[1] - a[1]).abs() < 1e-15 { 0.0 } else { (m[1] - a[1]) / (b[1] - a[1]) };
                let x = a[0] + t * (b[0] - a[0]);
                if x >= m[0] && best.is_none_or(|(bx, _)| x < bx) {
                    // join to the edge end further right
                    best = Some((x, if a[0] > b[0] { i } else { (i + 1) % outer.len() }));
                }
            }
        }
        let Some((ix, mut pi)) = best else { continue };
        // a vertex of the outline inside the triangle (hole point, hit point, chosen end) would
        // block the bridge: join to the one closest in angle instead
        let p = outer[pi];
        let hit = [ix, m[1]];
        let mut best_ang = f64::INFINITY;
        for (j, &q) in outer.iter().enumerate() {
            if j == pi || q == p {
                continue;
            }
            let in_tri = {
                let (d1, d2, d3) = (cross(m, hit, q), cross(hit, p, q), cross(p, m, q));
                let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
                let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
                !(neg && pos)
            };
            if in_tri && q[0] >= m[0] {
                let ang = ((q[1] - m[1]).abs()) / (q[0] - m[0]).max(1e-12);
                if ang < best_ang {
                    best_ang = ang;
                    pi = j;
                }
            }
        }
        let p = outer[pi];
        let mut splice = Vec::with_capacity(hole.len() + 3);
        splice.push(p);
        for k in 0..=hole.len() {
            splice.push(hole[(hi + k) % hole.len()]);
        }
        outer.splice(pi..=pi, splice.into_iter().chain(std::iter::once(p)));
    }
    outer
}

/// Cut a simple counter-clockwise polygon into triangles (ear clipping).
pub(crate) fn ear_clip(poly: &[Pt]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    let mut tris = Vec::with_capacity(poly.len());
    let mut guard = 0;
    while idx.len() > 3 && guard < poly.len() * poly.len() + 10 {
        guard += 1;
        let n = idx.len();
        let mut cut = None;
        for k in 0..n {
            let (a, b, c) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (pa, pb, pc) = (poly[a], poly[b], poly[c]);
            if cross(pa, pb, pc) <= 1e-14 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                let q = poly[j];
                if j == a || j == b || j == c || q == pa || q == pb || q == pc {
                    return false;
                }
                cross(pa, pb, q) >= 0.0 && cross(pb, pc, q) >= 0.0 && cross(pc, pa, q) >= 0.0
            });
            if !blocked {
                cut = Some(k);
                break;
            }
        }
        // a polygon with no clean ear left (rounding at a bridge): drop the flattest corner
        let k = cut.unwrap_or_else(|| {
            (0..n)
                .min_by(|&x, &y| {
                    let f = |k: usize| cross(poly[idx[(k + n - 1) % n]], poly[idx[k]], poly[idx[(k + 1) % n]]).abs();
                    f(x).total_cmp(&f(y))
                })
                .unwrap()
        });
        let (a, b, c) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
        if cut.is_some() {
            tris.push([a, b, c]);
        }
        idx.remove(k);
    }
    if idx.len() == 3 && cross(poly[idx[0]], poly[idx[1]], poly[idx[2]]) > 0.0 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

/// Triangles covering the letters. A font winds its outlines one way and its holes the
/// other (which way differs between font kinds); the biggest contour is always an outline,
/// so it tells which is which. Each hole belongs to the smallest outline around it. Also
/// turns outlines counter-clockwise and holes clockwise, which the sides rely on.
fn letter_faces(contours: &mut [Vec<Pt>]) -> Vec<[Pt; 3]> {
    let Some(biggest) = contours.iter().map(|c| area(c)).max_by(|a, b| a.abs().total_cmp(&b.abs())) else { return Vec::new() };
    let hole: Vec<bool> = contours.iter().map(|c| (area(c) > 0.0) != (biggest > 0.0)).collect();
    for (c, &h) in contours.iter_mut().zip(&hole) {
        if (area(c) > 0.0) == h {
            c.reverse();
        }
    }
    let parent: Vec<Option<usize>> = (0..contours.len())
        .map(|j| {
            (0..contours.len())
                .filter(|&i| hole[j] && !hole[i] && inside(&contours[i], contours[j][0]))
                .min_by(|&a, &b| area(&contours[a]).total_cmp(&area(&contours[b])))
        })
        .collect();
    let mut out = Vec::new();
    for (i, outer) in contours.iter().enumerate() {
        if hole[i] {
            continue;
        }
        let holes: Vec<Vec<Pt>> = (0..contours.len()).filter(|&j| parent[j] == Some(i)).map(|j| contours[j].clone()).collect();
        let poly = bridge_holes(outer.clone(), holes);
        out.extend(ear_clip(&poly).into_iter().map(|[a, b, c]| [poly[a], poly[b], poly[c]]));
    }
    out
}

/// Build the extruded text mesh, fitted into the canonical -1..1 box, and its size (letter
/// height 1) for the object's scale.
pub fn build(t: &Text3d) -> Result<(Mesh, Vec3), String> {
    let data = font_bytes(&t.font)?;
    let face = ttf_parser::Face::parse(&data, 0).map_err(|_| "That file isn't a font Vista Forge can read".to_string())?;
    let k = 1.0 / face.units_per_em() as f64;
    let line = (face.height() as f64 + face.line_gap() as f64) * k;
    let mut contours: Vec<Vec<Pt>> = Vec::new();
    let mut y = 0.0;
    for row in t.text.lines() {
        let mut x = 0.0;
        for ch in row.chars() {
            let Some(g) = face.glyph_index(ch).or_else(|| face.glyph_index('?')) else { continue };
            let mut o = Outline { contours: Vec::new(), at: [0.0, 0.0], dx: x, dy: y, k };
            face.outline_glyph(g, &mut o);
            contours.extend(o.contours.into_iter().map(closed));
            x += face.glyph_hor_advance(g).unwrap_or(0) as f64 * k + t.spacing;
        }
        y -= line;
    }
    contours.retain(|c| c.len() >= 3 && area(c).abs() > 1e-9);
    if contours.is_empty() {
        return Err("No letters to make: type some text".into());
    }
    let faces = letter_faces(&mut contours);
    let h = t.depth.max(0.01) * 0.5;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut tris: Vec<Tri> = Vec::new();
    let mut add = |positions: &mut Vec<[f32; 3]>, p: [Vec3; 3], part: u32| {
        let i = positions.len() as u32;
        for q in p {
            positions.push([q.x as f32, q.y as f32, q.z as f32]);
        }
        tris.push(Tri { v: [i, i + 1, i + 2], n: [NONE; 3], t: [NONE; 3], part });
    };
    for [pa, pb, pc] in faces {
        // the front faces the camera's default view (towards -Z), the back +Z
        add(&mut positions, [v3(pa[0], pa[1], -h), v3(pc[0], pc[1], -h), v3(pb[0], pb[1], -h)], 0);
        add(&mut positions, [v3(pa[0], pa[1], h), v3(pb[0], pb[1], h), v3(pc[0], pc[1], h)], 0);
    }
    for c in &contours {
        for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            let (a0, b0, a1, b1) = (v3(a[0], a[1], -h), v3(b[0], b[1], -h), v3(a[0], a[1], h), v3(b[0], b[1], h));
            add(&mut positions, [a1, b1, b0], 1);
            add(&mut positions, [a1, b0, a0], 1);
        }
    }
    let mut mesh = Mesh::new(positions, Vec::new(), Vec::new(), Vec::new(), tris, vec!["Letter faces".into(), "Sides".into()]);
    let size = mesh.normalise();
    Ok((mesh, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_faces_cover_exactly_the_letters() {
        // for every printable character, the triangles must add up to the outlines minus the
        // holes: no gaps, no overlaps, no filled-in holes
        for (_, font) in font_choices().iter() {
            let font = font.as_str();
            let data = font_bytes(font).unwrap();
            let face = ttf_parser::Face::parse(&data, 0).unwrap();
            for ch in (33u8..127).map(char::from).chain("ÅÄÖåäöéß€".chars()) {
                let Some(g) = face.glyph_index(ch) else { continue };
                let mut o = Outline { contours: Vec::new(), at: [0.0, 0.0], dx: 0.0, dy: 0.0, k: 1.0 };
                face.outline_glyph(g, &mut o);
                let mut cs: Vec<Vec<Pt>> = o.contours.into_iter().map(closed).filter(|c| c.len() >= 3 && area(c).abs() > 1e-9).collect();
                let tris = letter_faces(&mut cs);
                let want: f64 = cs.iter().map(|c| area(c)).sum();
                let got: f64 = tris.iter().map(|t| cross(t[0], t[1], t[2]) * 0.5).sum();
                assert!((got - want).abs() <= want.abs() * 1e-4 + 1e-6, "{font} {ch:?}: faces {got}, letter {want}");
                assert!(tris.iter().all(|t| cross(t[0], t[1], t[2]) >= 0.0), "{font} {ch:?}: a face turned over");
            }
        }
    }

    #[test]
    fn every_letter_of_a_sentence_makes_faces() {
        for font in [BUILTIN_SANS, BUILTIN_MONO] {
            let t = Text3d { text: "Hello, Bryce! 90s @ 8B&gR%".into(), font: font.into(), ..Text3d::default() };
            let (mesh, size) = build(&t).unwrap();
            assert!(size.x > size.y && mesh.tris.iter().any(|t| t.part == 0) && mesh.tris.iter().any(|t| t.part == 1));
        }
    }
}

#[cfg(test)]
mod look {
    /// Development aid: `VF_POST_OUT=dir cargo test text3d::look -- --ignored` renders text
    /// placed the way Objects > Add > 3D Text places it.
    #[test]
    #[ignore]
    fn look_text() {
        use super::*;
        use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};
        let dir = std::path::PathBuf::from(std::env::var("VF_POST_OUT").unwrap_or_else(|_| ".".into()));
        let mut s = crate::engine::presets::lake_scene();
        let font = font_choices().iter().find(|(l, _)| l == "Arial Black").map_or(BUILTIN_SANS.to_string(), |(_, v)| v.clone());
        let mut o = new_object(Text3d { text: "VISTA\nForge 90s".into(), font, ..Text3d::default() }, 6.0).unwrap();
        let cam = s.camera.clone();
        let f = cam.forward();
        let flat = v3(f.x, 0.0, f.z).normalized();
        let ahead = cam.position + flat * 30.0;
        o.transform.position = v3(ahead.x, o.transform.scale.y * 0.5, ahead.z);
        o.transform.rotation = v3(0.0, flat.x.atan2(flat.z).to_degrees(), 0.0);
        s.objects.push(o);
        let (w, h) = (640, 400);
        let fb = Framebuffer::new(w, h);
        render(&s, RenderSettings { width: w, height: h, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        image::save_buffer(dir.join("text.png"), &fb.to_rgba8(), w, h, image::ColorType::Rgba8).unwrap();
    }
}
