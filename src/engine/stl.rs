//! STL models, the usual format of 3D printing and 3D scans: binary files and text (ASCII)
//! files, with the triangle colours some binary files carry (the VisCAM / SolidView and the
//! Materialise Magics kinds) and the several named solids a text file may hold.
//!
//! An STL file is a plain list of triangles: every corner is written out again for each
//! triangle and there are no smooth normals. The importer joins corners that are at the same
//! place, then makes smooth normals across gentle bends while keeping edges sharper than
//! `CREASE_DEGREES` sharp, so a printed part keeps its hard edges and a scan looks smooth.
//!
//! STL files are z-up and right-handed; the scene is y-up and left-handed, so (x, y, z) in the
//! file becomes (x, z, y): the model stands on the ground as it sits on the print bed, its
//! front (toward -y in the file) toward the camera.

use super::math::{v3, Vec3};
use super::mesh::{Mesh, Tri, NONE};
use super::obj::{guess_material, tidy_name, Imported};
use super::scene::{Material, Object, Shape};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// Files with more triangles than this are refused.
pub const MAX_TRIANGLES: usize = 10_000_000;
/// Faces meeting at a sharper angle than this keep a hard edge between them.
const CREASE_DEGREES: f64 = 40.0;
/// With more triangle colours than this they become vertex colours instead of parts.
const MAX_COLOUR_PARTS: usize = 64;

/// One triangle as read: the stored normal, three corners (file axes), the solid it belongs
/// to and its colour (15-bit, red in the high bits), if it has one.
struct Facet {
    n: [f32; 3],
    v: [[f32; 3]; 3],
    solid: u32,
    color: Option<u16>,
}

struct Raw {
    facets: Vec<Facet>,
    /// Names of the solids of a text file (one, unnamed, for a binary file).
    solids: Vec<String>,
    /// A binary file's default colour (Materialise "COLOR=" in the header).
    default_color: Option<[f32; 3]>,
    notes: Vec<String>,
}

/// Read an STL file into one object, sized so its largest side is `size` units and resting
/// on y = 0.
pub fn import(path: &Path, size: f64) -> Result<Imported, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let raw = parse(&bytes)?;
    drop(bytes);
    let name = path.file_stem().map(|s| tidy_name(&s.to_string_lossy())).unwrap_or_else(|| "Model".into());
    build(raw, &name, size)
}

/// Is this a binary file? The size of a binary file is known from its triangle count; a
/// text file starts with "solid" (but so do some binary files, in their free-text header).
fn is_binary(bytes: &[u8]) -> bool {
    if bytes.len() >= 84 {
        let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as u64;
        if 84 + 50 * n == bytes.len() as u64 {
            return true;
        }
    }
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace() && *b != 0xEF && *b != 0xBB && *b != 0xBF).unwrap_or(0);
    !bytes[start..].get(..5).is_some_and(|s| s.eq_ignore_ascii_case(b"solid"))
}

fn parse(bytes: &[u8]) -> Result<Raw, String> {
    if is_binary(bytes) {
        return parse_binary(bytes);
    }
    let raw = parse_text(bytes)?;
    if raw.facets.is_empty() && bytes.len() >= 84 {
        // a binary file whose header starts with "solid" and whose size is off (cut short)
        if let Ok(b) = parse_binary(bytes) {
            if !b.facets.is_empty() {
                return Ok(b);
            }
        }
    }
    Ok(raw)
}

fn parse_binary(bytes: &[u8]) -> Result<Raw, String> {
    if bytes.len() < 84 {
        return Err("the file is too short to be an STL file".into());
    }
    let mut notes = Vec::new();
    let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let room = (bytes.len() - 84) / 50;
    let n = if count > room {
        notes.push(format!("the file is cut short: {} of its {} triangles are there", room, count));
        room
    } else {
        if count < room {
            notes.push(format!("the file has {} bytes more than its {} triangles need; they were left out", bytes.len() - 84 - 50 * count, count));
        }
        count
    };
    if n > MAX_TRIANGLES {
        return Err(format!("the model has {n} triangles; at most {MAX_TRIANGLES} can be imported"));
    }
    // Materialise Magics: "COLOR=" then red, green, blue, alpha in the header; a face's own
    // colour is used when its top bit is clear, red in the low bits
    let header = &bytes[..80];
    let magics = header.windows(6).position(|w| w == b"COLOR=").filter(|&i| i + 10 <= 80);
    let default_color = magics.map(|i| [header[i + 6] as f32 / 255.0, header[i + 7] as f32 / 255.0, header[i + 8] as f32 / 255.0]);
    let f = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let mut facets = Vec::with_capacity(n);
    for k in 0..n {
        let o = 84 + 50 * k;
        let p = |q: usize| [f(o + q), f(o + q + 4), f(o + q + 8)];
        let attr = u16::from_le_bytes([bytes[o + 48], bytes[o + 49]]);
        let color = if magics.is_some() {
            // r in bits 0-4, g 5-9, b 10-14; stored here with red high
            (attr & 0x8000 == 0).then(|| ((attr & 0x1f) << 10) | (attr & 0x3e0) | ((attr >> 10) & 0x1f))
        } else {
            // VisCAM / SolidView: b in bits 0-4, g 5-9, r 10-14, top bit set when valid
            (attr & 0x8000 != 0).then_some(attr & 0x7fff)
        };
        facets.push(Facet { n: p(0), v: [p(12), p(24), p(36)], solid: 0, color });
    }
    Ok(Raw { facets, solids: vec![String::new()], default_color, notes })
}

fn parse_text(bytes: &[u8]) -> Result<Raw, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut facets = Vec::new();
    let mut solids: Vec<String> = Vec::new();
    let mut notes = Vec::new();
    let mut solid = 0u32;
    let mut in_solid = false;
    let mut normal = [0.0f32; 3];
    let mut corners: Vec<[f32; 3]> = Vec::with_capacity(4);
    let (mut polygons, mut bad, mut bad_lines) = (0usize, 0usize, 0usize);
    let nums = |it: std::str::SplitWhitespace| -> Option<[f32; 3]> {
        let v: Vec<f32> = it.take(3).filter_map(|s| s.parse::<f32>().ok()).collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    };
    for line in text.lines() {
        let line = line.trim();
        let mut it = line.split_whitespace();
        let Some(word) = it.next() else { continue };
        match word.to_ascii_lowercase().as_str() {
            "solid" => {
                solid = solids.len() as u32;
                solids.push(line[5..].trim().to_string());
                in_solid = true;
            }
            "endsolid" => in_solid = false,
            "facet" => {
                if !in_solid && solids.is_empty() {
                    solids.push(String::new());
                }
                corners.clear();
                let _ = it.next(); // "normal"
                normal = nums(it).unwrap_or([0.0; 3]);
            }
            "vertex" => match nums(it) {
                Some(p) => corners.push(p),
                None => bad_lines += 1,
            },
            "endfacet" => {
                if corners.len() < 3 {
                    bad += 1;
                } else {
                    if corners.len() > 3 {
                        polygons += 1;
                    }
                    // a fan for the (rare) facets with more than three corners
                    for k in 1..corners.len() - 1 {
                        facets.push(Facet { n: normal, v: [corners[0], corners[k], corners[k + 1]], solid, color: None });
                    }
                }
                corners.clear();
                if facets.len() > MAX_TRIANGLES {
                    return Err(format!("the model has more than {MAX_TRIANGLES} triangles, the most that can be imported"));
                }
            }
            "outer" | "endloop" => {}
            _ => bad_lines += 1,
        }
    }
    if solids.is_empty() {
        solids.push(String::new());
    }
    if polygons > 0 {
        notes.push(format!("{polygons} facets with more than three corners were split into triangles"));
    }
    if bad > 0 {
        notes.push(format!("{bad} facets with fewer than three corners were left out"));
    }
    if bad_lines > 0 {
        notes.push(format!("{bad_lines} lines could not be read and were left out"));
    }
    Ok(Raw { facets, solids, default_color: None, notes })
}

fn colour_of(c: u16) -> [f32; 3] {
    [((c >> 10) & 0x1f) as f32 / 31.0, ((c >> 5) & 0x1f) as f32 / 31.0, (c & 0x1f) as f32 / 31.0]
}

/// The look of a printed part: a soft plastic sheen.
fn plastic(c: Vec3) -> Material {
    Material { diffuse_color: c, ambient_color: c, specular: 0.35, specular_exponent: 45.0, ..Material::default() }
}

/// A material for a part named `name` (or the file named `file`): a guess from the name when
/// it says something (glass, chrome, wood...), otherwise grey plastic.
fn material_for(name: &str, file: &str) -> Material {
    let plain = (v3(0.8, 0.8, 0.8), 0.2);
    for n in [name, file] {
        let m = guess_material(n);
        if (m.diffuse_color - plain.0).length() > 1e-6 || (m.specular - plain.1).abs() > 1e-9 {
            return m;
        }
    }
    plastic(v3(0.72, 0.72, 0.74))
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// Model axes from file axes (see the module notes).
fn axes(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[2], p[1]]
}

fn build(raw: Raw, file: &str, size: f64) -> Result<Imported, String> {
    let Raw { facets, solids, default_color, mut notes } = raw;
    if facets.is_empty() {
        return Err("the file has no triangles".into());
    }

    // the file's size, before anything is turned (x wide, y deep, z high)
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for f in &facets {
        for p in &f.v {
            if p.iter().all(|c| c.is_finite()) {
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
        }
    }

    // parts: by colour when the triangles have colours, else by solid
    let mut colours: Vec<u16> = facets.iter().filter_map(|f| f.color).collect();
    colours.sort_unstable();
    colours.dedup();
    let by_colour = !colours.is_empty() && colours.len() <= MAX_COLOUR_PARTS;
    let vertex_colours = colours.len() > MAX_COLOUR_PARTS;
    let base = default_color.map(|c| v3(c[0] as f64, c[1] as f64, c[2] as f64));
    let (part_names, mut parts): (Vec<String>, Vec<Material>) = if by_colour {
        let mut names = vec!["model".to_string()];
        let mut mats = vec![base.map(plastic).unwrap_or_else(|| material_for("", file))];
        for &c in &colours {
            let rgb = colour_of(c);
            names.push(format!("colour {:02x}{:02x}{:02x}", (rgb[0] * 255.0) as u8, (rgb[1] * 255.0) as u8, (rgb[2] * 255.0) as u8));
            mats.push(plastic(v3(rgb[0] as f64, rgb[1] as f64, rgb[2] as f64)));
        }
        (names, mats)
    } else {
        let names: Vec<String> = solids.iter().enumerate().map(|(i, s)| if s.is_empty() { if solids.len() == 1 { "model".into() } else { format!("solid {}", i + 1) } } else { s.clone() }).collect();
        let mats = solids.iter().map(|s| match base {
            Some(c) => plastic(c),
            None => material_for(s, file),
        }).collect();
        (names, mats)
    };

    // join corners at the same place
    let mut index: HashMap<[u32; 3], u32> = HashMap::with_capacity(facets.len() / 2 + 16);
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(facets.len() / 2 + 16);
    let mut faces: Vec<([u32; 3], u32, [f64; 3], Option<u16>)> = Vec::with_capacity(facets.len());
    let (mut empty, mut broken, mut turned) = (0usize, 0usize, 0usize);
    for f in &facets {
        if f.v.iter().flatten().any(|c| !c.is_finite()) {
            broken += 1;
            continue;
        }
        let mut ix = [0u32; 3];
        for k in 0..3 {
            // the scene is left-handed: with y and z swapped, reversed corners keep outsides out
            let p = axes(f.v[[0, 2, 1][k]]);
            let key = p.map(|c| if c == 0.0 { 0 } else { c.to_bits() });
            ix[k] = *index.entry(key).or_insert_with(|| {
                positions.push(p);
                (positions.len() - 1) as u32
            });
        }
        if ix[0] == ix[1] || ix[1] == ix[2] || ix[0] == ix[2] {
            empty += 1;
            continue;
        }
        let q = ix.map(|i| positions[i as usize].map(|c| c as f64));
        let mut area = cross(sub(q[1], q[0]), sub(q[2], q[0]));
        if length(area) == 0.0 {
            empty += 1;
            continue;
        }
        // a stored normal pointing the other way: the corners were written the wrong way round
        let stored = axes(f.n).map(|c| c as f64);
        if f.n.iter().all(|c| c.is_finite()) && length(stored) > 0.5 && dot(stored, area) < 0.0 {
            ix.swap(1, 2);
            area = area.map(|c| -c);
            turned += 1;
        }
        let part = if by_colour {
            f.color.map_or(0, |c| 1 + colours.binary_search(&c).unwrap_or(0) as u32)
        } else {
            f.solid.min(part_names.len().saturating_sub(1) as u32)
        };
        faces.push((ix, part, area, f.color));
    }
    drop(facets);
    drop(index);
    if faces.is_empty() {
        return Err("the file has no triangles with any area".into());
    }
    if empty > 0 {
        notes.push(format!("{empty} empty triangles (no area) were left out"));
    }
    if broken > 0 {
        notes.push(format!("{broken} triangles with unreadable corners were left out"));
    }
    if turned > 0 {
        notes.push(format!("{turned} triangles were turned round to face the way their normals say"));
    }

    // smooth normals, across bends gentler than the crease angle
    let np = positions.len();
    let mut start = vec![0u32; np + 1];
    for (ix, ..) in &faces {
        for &i in ix {
            start[i as usize + 1] += 1;
        }
    }
    for i in 0..np {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut around = vec![0u32; faces.len() * 3];
    for (fi, (ix, ..)) in faces.iter().enumerate() {
        for &i in ix {
            around[fill[i as usize] as usize] = fi as u32;
            fill[i as usize] += 1;
        }
    }
    drop(fill);
    let unit: Vec<[f64; 3]> = faces.iter().map(|f| f.2.map(|c| c / length(f.2))).collect();
    let crease = CREASE_DEGREES.to_radians().cos();
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(np);
    let mut normal_ix: HashMap<(u32, [i16; 3]), u32> = HashMap::with_capacity(np + 16);
    let mut tris: Vec<Tri> = Vec::with_capacity(faces.len());
    for (fi, (ix, part, _, _)) in faces.iter().enumerate() {
        let mut n_ix = [NONE; 3];
        for k in 0..3 {
            let v = ix[k];
            let mut sum = [0.0f64; 3];
            for &g in &around[start[v as usize] as usize..start[v as usize + 1] as usize] {
                if dot(unit[g as usize], unit[fi]) >= crease {
                    let a = faces[g as usize].2;
                    sum = [sum[0] + a[0], sum[1] + a[1], sum[2] + a[2]];
                }
            }
            let l = length(sum);
            let n = if l > 0.0 { sum.map(|c| c / l) } else { unit[fi] };
            let key = (v, n.map(|c| (c * 4000.0).round() as i16));
            n_ix[k] = *normal_ix.entry(key).or_insert_with(|| {
                normals.push(n.map(|c| c as f32));
                (normals.len() - 1) as u32
            });
        }
        tris.push(Tri { v: *ix, n: n_ix, t: [NONE; 3], part: *part });
    }
    drop(normal_ix);

    // too many colours for parts: colours at the corners instead
    let mut colors = Vec::new();
    if vertex_colours {
        let plain = default_color.unwrap_or([0.72, 0.72, 0.74]);
        let mut sum = vec![[0.0f32; 4]; np];
        for (ix, _, _, c) in &faces {
            let rgb = c.map(colour_of).unwrap_or(plain);
            for &i in ix {
                let s = &mut sum[i as usize];
                *s = [s[0] + rgb[0], s[1] + rgb[1], s[2] + rgb[2], s[3] + 1.0];
            }
        }
        colors = sum.iter().map(|s| if s[3] > 0.0 { [s[0] / s[3], s[1] / s[3], s[2] / s[3]] } else { plain }).collect();
        // vertex colours multiply the material's colour
        for m in &mut parts {
            *m = plastic(Vec3::ONE);
        }
    }

    let mut mesh = Mesh::new(positions, normals, Vec::new(), colors, tris, part_names);
    let extent = mesh.normalise();
    let scale = extent * (size / extent.max_comp().max(1e-12));
    let fmt = |x: f32| if x >= 100.0 { format!("{x:.0}") } else if x >= 1.0 { format!("{x:.1}") } else { format!("{x:.3}") };
    let mut about = format!("{} × {} × {} in the file (wide × deep × high, usually mm)", fmt(hi[0] - lo[0]), fmt(hi[1] - lo[1]), fmt(hi[2] - lo[2]));
    if !colours.is_empty() {
        about += &format!(", {} triangle colours", colours.len());
    }
    let material = parts.first().cloned().unwrap_or_default();
    let mut object = Object::new(file, Shape::Mesh(Arc::new(mesh))).at(v3(0.0, scale.y * 0.5, 0.0)).scaled(scale).with_material(material);
    if parts.len() > 1 {
        object.parts = parts;
    }
    Ok(Imported { object, notes, pictures: Vec::new(), about: Some(about) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit cube (corners 0..1) as twelve triangles, outward normals, counter-clockwise
    /// seen from outside (right-handed, as STL files are).
    fn cube() -> Vec<([f32; 3], [[f32; 3]; 3])> {
        let c = |i: usize| -> [f32; 3] { [(i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32] };
        let quads: [([usize; 4], [f32; 3]); 6] = [
            ([0, 2, 3, 1], [0.0, 0.0, -1.0]),
            ([4, 5, 7, 6], [0.0, 0.0, 1.0]),
            ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
            ([2, 6, 7, 3], [0.0, 1.0, 0.0]),
            ([0, 4, 6, 2], [-1.0, 0.0, 0.0]),
            ([1, 3, 7, 5], [1.0, 0.0, 0.0]),
        ];
        let mut out = Vec::new();
        for (q, n) in quads {
            out.push((n, [c(q[0]), c(q[1]), c(q[2])]));
            out.push((n, [c(q[0]), c(q[2]), c(q[3])]));
        }
        out
    }

    fn binary(header: &[u8], tris: &[([f32; 3], [[f32; 3]; 3])], attrs: &[u16]) -> Vec<u8> {
        let mut b = vec![0u8; 80];
        b[..header.len()].copy_from_slice(header);
        b.extend((tris.len() as u32).to_le_bytes());
        for (k, (n, v)) in tris.iter().enumerate() {
            for x in n.iter().chain(v.iter().flatten()) {
                b.extend(x.to_le_bytes());
            }
            b.extend(attrs.get(k).copied().unwrap_or(0).to_le_bytes());
        }
        b
    }

    fn text(solids: &[(&str, &[([f32; 3], [[f32; 3]; 3])])]) -> Vec<u8> {
        let mut s = String::new();
        for (name, tris) in solids {
            s += &format!("solid {name}\n");
            for (n, v) in tris.iter() {
                s += &format!("  facet normal {:e} {:e} {:e}\n    outer loop\n", n[0], n[1], n[2]);
                for p in v {
                    s += &format!("      vertex {} {} {}\n", p[0], p[1], p[2]);
                }
                s += "    endloop\n  endfacet\n";
            }
            s += &format!("endsolid {name}\n");
        }
        s.into_bytes()
    }

    fn mesh(imp: &Imported) -> &Mesh {
        match &imp.object.shape {
            Shape::Mesh(m) => m,
            _ => panic!("not a mesh"),
        }
    }

    /// Every triangle's corners go round so its normal points out of the model's middle.
    fn outward(m: &Mesh) -> bool {
        m.tris.iter().all(|t| {
            let p = t.v.map(|i| m.positions[i as usize].map(|c| c as f64));
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let mid = [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0, (p[0][2] + p[1][2] + p[2][2]) / 3.0];
            dot(n, mid) > 0.0
        })
    }

    #[test]
    fn binary_cube_joins_corners_and_keeps_edges_sharp() {
        let imp = build(parse(&binary(b"test", &cube(), &[])).unwrap(), "Cube", 10.0).unwrap();
        let m = mesh(&imp);
        assert_eq!(m.tris.len(), 12);
        assert_eq!(m.positions.len(), 8, "the corners are shared");
        // right angles are creases: three normals at each corner
        assert_eq!(m.normals.len(), 24);
        assert!(outward(m));
        assert_eq!(imp.object.parts.len(), 0);
        assert!((imp.object.transform.scale.x - 10.0).abs() < 1e-9);
    }

    #[test]
    fn text_cube_matches_binary() {
        let a = build(parse(&text(&[("cube", &cube())])).unwrap(), "Cube", 10.0).unwrap();
        let b = build(parse(&binary(b"", &cube(), &[])).unwrap(), "Cube", 10.0).unwrap();
        assert_eq!(mesh(&a).positions, mesh(&b).positions);
        assert_eq!(mesh(&a).tris, mesh(&b).tris);
    }

    #[test]
    fn binary_starting_with_solid_is_read_as_binary() {
        let bytes = binary(b"solid made by a CAD program", &cube(), &[]);
        assert!(is_binary(&bytes));
        let imp = build(parse(&bytes).unwrap(), "Cube", 10.0).unwrap();
        assert_eq!(mesh(&imp).tris.len(), 12);
        // and one cut short (size wrong) still reads what is there
        let short = &bytes[..bytes.len() - 50];
        let raw = parse(short).unwrap();
        assert_eq!(raw.facets.len(), 11);
        assert!(raw.notes.iter().any(|n| n.contains("cut short")));
    }

    #[test]
    fn several_solids_become_parts() {
        let c = cube();
        let moved: Vec<_> = c.iter().map(|(n, v)| (*n, v.map(|p| [p[0] + 2.0, p[1], p[2]]))).collect();
        let imp = build(parse(&text(&[("Glass box", &c), ("", &moved)])).unwrap(), "Pair", 10.0).unwrap();
        let m = mesh(&imp);
        assert_eq!(m.part_names, vec!["Glass box".to_string(), "solid 2".to_string()]);
        assert_eq!(imp.object.parts.len(), 2);
        assert!(imp.object.parts[0].transparency > 0.5, "a material guessed from the name");
        assert_eq!(m.tris.iter().filter(|t| t.part == 1).count(), 12);
    }

    #[test]
    fn z_up_stands_upright() {
        // a tall thin box: 1 wide (x), 2 deep (y), 4 high (z) in the file
        let tall: Vec<_> = cube().iter().map(|(n, v)| (*n, v.map(|p| [p[0], p[1] * 2.0, p[2] * 4.0]))).collect();
        let imp = build(parse(&binary(b"", &tall, &[])).unwrap(), "Tall", 8.0).unwrap();
        let s = imp.object.transform.scale;
        assert!((s.y - 8.0).abs() < 1e-9 && (s.z - 4.0).abs() < 1e-9 && (s.x - 2.0).abs() < 1e-9, "{s:?}");
        assert!((imp.object.transform.position.y - 4.0).abs() < 1e-9, "resting on the ground");
        assert!(outward(mesh(&imp)));
    }

    #[test]
    fn smooth_across_gentle_bends() {
        // a shallow tent: two faces meeting at 10 degrees share their normals on the ridge
        let h = (5.0f32).to_radians().tan();
        let (a, b, c, d, e, f) = ([0.0, 0.0, 0.0], [1.0, 0.0, h], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, h], [2.0, 1.0, 0.0]);
        let up = [0.0, 0.0, 1.0];
        let tris = vec![(up, [a, b, e]), (up, [a, e, d]), (up, [b, c, f]), (up, [b, f, e])];
        let imp = build(parse(&binary(b"", &tris, &[])).unwrap(), "Tent", 10.0).unwrap();
        let m = mesh(&imp);
        assert_eq!(m.positions.len(), 6);
        assert_eq!(m.normals.len(), 6, "one normal per corner: no crease");
    }

    #[test]
    fn wrong_way_round_triangles_are_turned() {
        let mut c = cube();
        for t in c.iter_mut().step_by(3) {
            t.1.swap(1, 2);
        }
        let imp = build(parse(&binary(b"", &c, &[])).unwrap(), "Cube", 10.0).unwrap();
        assert!(outward(mesh(&imp)));
        assert!(imp.notes.iter().any(|n| n.contains("4 triangles were turned")));
    }

    #[test]
    fn empty_and_broken_triangles_are_left_out() {
        let mut c = cube();
        c.push(([0.0; 3], [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]));
        c.push(([0.0; 3], [[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]));
        let imp = build(parse(&binary(b"", &c, &[])).unwrap(), "Cube", 10.0).unwrap();
        assert_eq!(mesh(&imp).tris.len(), 12);
        assert!(imp.notes.iter().any(|n| n.contains("1 empty")));
        assert!(imp.notes.iter().any(|n| n.contains("1 triangles with unreadable")));
        assert!(parse(b"solid nothing\nendsolid nothing\n").and_then(|r| build(r, "x", 1.0)).is_err());
    }

    #[test]
    fn triangle_colours_become_parts() {
        // VisCAM: valid bit, red in the high bits
        let red = 0x8000 | (31 << 10);
        let blue = 0x8000 | 31;
        let attrs: Vec<u16> = (0..12).map(|k| if k < 4 { red } else if k < 8 { blue } else { 0 }).collect();
        let imp = build(parse(&binary(b"", &cube(), &attrs)).unwrap(), "Cube", 10.0).unwrap();
        let parts = &imp.object.parts;
        assert_eq!(parts.len(), 3);
        // parts in the order of the colours' values: blue's bits are the low ones
        assert_eq!(parts[1].diffuse_color, v3(0.0, 0.0, 1.0));
        assert_eq!(parts[2].diffuse_color, v3(1.0, 0.0, 0.0));
        assert_eq!(mesh(&imp).tris.iter().filter(|t| t.part == 2).count(), 4);
        // Materialise: a default colour in the header, red in the low bits, top bit clear
        let mut head = b"COLOR=".to_vec();
        head.extend([0u8, 255, 0, 255]);
        let attrs: Vec<u16> = (0..12).map(|k| if k < 2 { 31 } else { 0x8000 }).collect();
        let imp = build(parse(&binary(&head, &cube(), &attrs)).unwrap(), "Cube", 10.0).unwrap();
        let parts = &imp.object.parts;
        assert_eq!(parts[0].diffuse_color, v3(0.0, 1.0, 0.0));
        assert_eq!(parts[1].diffuse_color, v3(1.0, 0.0, 0.0));
    }
}
