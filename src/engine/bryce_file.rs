//! Reader for Bryce 3D files: the "CCmF" composite container
//! used by scene files (.br3, .brc) and preset libraries (.obp, .mat, .bsk, .brt), and an
//! importer that turns their object records into our Scene.
//!
//! Container (big-endian): header text, directory size at 0x24C and offset at 0x250; data is
//! stored in chained chunks [u32 capacity+12][u32 used][u32 next chunk offset][bytes]. Directory
//! entries are 12 bytes [flags][size][first chunk offset]. A registry entry lists resource types
//! (16-byte name, slot-block entry, block-header entry); each type's slot block holds 0x3C-byte
//! slots [uid][data entry][aux entry][name]. Record payloads are little-endian.

use super::camera::Camera;
use super::math::{v3, Mat3, Vec3};
use super::presets;
use super::scene::{Boolean, Material, Object, Scene, Shape};
use super::terrain::HeightField;
use std::collections::HashMap;
use std::path::Path;

/// Bryce internal unit -> our world units for scene files.
const UNIT: f64 = 10.0;

struct Resource {
    uid: u32,
    name: String,
    data: u32,
    /// A second entry some types keep beside the data (a picture's size, for one).
    aux: u32,
}

struct Container {
    bytes: Vec<u8>,
    dir: Vec<u8>,
    types: Vec<(String, Vec<Resource>)>,
}

fn be32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}
thread_local! {
    /// Record byte order of the file being imported: Windows-saved files are little-endian,
    /// Mac-saved files (e.g. Rocks&Trees.obp) big-endian. The container itself is always big-endian.
    static BIG_RECORDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn big() -> bool {
    BIG_RECORDS.with(|c| c.get())
}
/// Record-order u32 (little-endian unless the file is big-endian).
fn le32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map_or(0, |s| {
        let a = [s[0], s[1], s[2], s[3]];
        if big() { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) }
    })
}
fn lef32(b: &[u8], o: usize) -> f64 {
    f32::from_bits(le32(b, o)) as f64
}
fn lef64(b: &[u8], o: usize) -> f64 {
    b.get(o..o + 8).map_or(0.0, |s| {
        let a = [s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]];
        if big() { f64::from_be_bytes(a) } else { f64::from_le_bytes(a) }
    })
}
fn be16(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map_or(0, |s| u16::from_be_bytes([s[0], s[1]]))
}
fn cstr(b: &[u8], o: usize, n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        match b.get(o + i) {
            Some(&0) | None => break,
            Some(&c) if (32..127).contains(&c) => s.push(c as char),
            Some(_) => break,
        }
    }
    s
}
/// A 4-character tag stored as a record-order u32 ("esab" on disk -> "base" in little-endian files).
fn tag(b: &[u8], o: usize) -> String {
    let raw = cstr(b, o, 4);
    if big() { raw } else { raw.chars().rev().collect() }
}

/// Detect the record byte order from the first object list's tags.
fn detect_order(c: &Container) -> bool {
    // every list entry starts with its class, "3dob" or "camr": written forwards in Mac
    // (big-endian) files, backwards in Windows files
    for r in c.of_type("C3dRootObjList").iter().chain(c.of_type("C3dObjList").iter()) {
        if let Some(b) = c.entry(r.data as usize) {
            match cstr(&b, 12, 4).as_str() {
                "3dob" | "camr" => return true,
                "bod3" | "rmac" => return false,
                _ => {}
            }
        }
    }
    for r in c.of_type("C3dRootObjList").iter().chain(c.of_type("C3dObjList").iter()) {
        if let Some(b) = c.entry(r.data as usize) {
            let raw = cstr(&b, 16, 4);
            let rev: String = raw.chars().rev().collect();
            if !types_for_tag(&rev).is_empty() || rev == "path" {
                return false;
            }
            if !types_for_tag(&raw).is_empty() || raw == "path" {
                return true;
            }
        }
    }
    false
}

impl Container {
    fn open(path: &Path) -> Result<Container, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
        if !bytes.starts_with(b"CCmF") {
            return Err("not an original-format file (no CCmF container header)".into());
        }
        let mut c = Container { bytes, dir: Vec::new(), types: Vec::new() };
        let dir_size = be32(&c.bytes, 0x24c) as usize;
        let dir_off = be32(&c.bytes, 0x250) as usize;
        c.dir = c.chain(dir_off, dir_size);
        if c.dir.len() < 12 {
            return Err("container directory is empty or damaged".into());
        }
        // registry: first entry made of 32-byte records with a printable type name
        let mut reg = None;
        for i in 0..64.min(c.entries()) {
            if let Some(e) = c.entry(i) {
                let n = cstr(&e, 0, 16);
                if n.len() >= 3 && n.chars().next().is_some_and(|ch| ch.is_ascii_alphabetic()) && e.len() % 32 == 0 {
                    reg = Some(e);
                    break;
                }
            }
        }
        let reg = reg.ok_or("no resource registry found in the container")?;
        for k in 0..reg.len() / 32 {
            let p = k * 32;
            let name = cstr(&reg, p, 16);
            if name.is_empty() {
                continue;
            }
            let block = be32(&reg, p + 16) as usize;
            let head = be32(&reg, p + 20) as usize;
            let mut res = Vec::new();
            if let (Some(h), Some(b)) = (c.entry(head), c.entry(block)) {
                let slot = be32(&h, 0) as usize;
                let count = be32(&h, 12) as usize;
                if slot >= 12 {
                    for s in 0..count.min(b.len() / slot) {
                        let q = s * slot;
                        res.push(Resource { uid: be32(&b, q), data: be32(&b, q + 4), aux: be32(&b, q + 8), name: cstr(&b, q + 12, 32) });
                    }
                }
            }
            c.types.push((name, res));
        }
        Ok(c)
    }

    fn chain(&self, mut off: usize, total: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(total.min(64 << 20));
        let mut guard = 0;
        while off != 0 && out.len() < total && guard < 1_000_000 {
            guard += 1;
            if off + 12 > self.bytes.len() {
                break;
            }
            let len = be32(&self.bytes, off + 4) as usize;
            let next = be32(&self.bytes, off + 8) as usize;
            let take = len.min(total - out.len());
            let start = off + 12;
            let end = (start + take).min(self.bytes.len());
            out.extend_from_slice(&self.bytes[start..end]);
            if end < start + take {
                break;
            }
            off = next;
        }
        out
    }

    fn entries(&self) -> usize {
        self.dir.len() / 12
    }

    fn entry(&self, i: usize) -> Option<Vec<u8>> {
        if i >= self.entries() {
            return None;
        }
        let size = be32(&self.dir, i * 12 + 4) as usize;
        let off = be32(&self.dir, i * 12 + 8) as usize;
        if size == 0 || off == 0 || size > self.bytes.len() * 2 {
            return None;
        }
        Some(self.chain(off, size))
    }

    fn of_type(&self, name: &str) -> &[Resource] {
        self.types.iter().find(|(n, _)| n == name).map_or(&[], |(_, r)| r.as_slice())
    }

    fn find(&self, type_name: &str, uid: u32) -> Option<Vec<u8>> {
        self.of_type(type_name).iter().find(|r| r.uid == uid).and_then(|r| self.entry(r.data as usize))
    }
}

/// Every object tag, for finding a record whose list entry carries a generic tag.
/// Groups come first so their uid is not taken for a shape of the same uid.
const OBJECT_TAGS: [&str; 18] = ["grou", "path", "sphr", "cube", "cylr", "cone", "pyra", "toru", "plne", "slab", "sqre", "circ", "tmsh", "hfld", "lght", "sunl", "cyln", "pyrm"];

/// Object type tag (4 characters, stored back to front in object lists) -> record type names.
fn types_for_tag(t: &str) -> &'static [&'static str] {
    match t {
        "sphr" => &["C3dSphere"],
        "cube" => &["C3dCube"],
        "cylr" => &["C3dCylinder"],
        "cone" => &["C3dCone"],
        "pyra" => &["C3dPyramid"],
        "toru" => &["C3dTorusType", "C3dTorus"],
        "plne" => &["C3dPlane"],
        "slab" => &["C3dSlab"],
        "sqre" => &["C3dSquare"],
        "circ" => &["C3dCircle"],
        "tmsh" => &["C3dTriMeshType2", "C3dTriMesh"],
        "grou" => &["C3dGroupType"],
        "hfld" | "symh" => &["C3dHeightField", "C3dTerrain"],
        "lght" => &["C3dSphereLight", "C3dConeLight", "C3dCubeLight", "C3dCylLight", "C3dPyrLightType"],
        "sunl" => &["C3dSunLight"],
        "cyln" => &["C3dCylLight"],
        "pyrm" => &["C3dPyrLightType"],
        // a motion path: its objects are listed like a group's members
        "path" => &["C3dPath"],
        _ => &[],
    }
}

/// Affine transform in Bryce's row-vector convention: world = local * m + t.
#[derive(Clone, Copy)]
struct Affine {
    rows: [Vec3; 3],
    t: Vec3,
}

impl Affine {
    const IDENTITY: Affine = Affine { rows: [Vec3::X, Vec3::Y, Vec3::Z], t: Vec3::ZERO };
    fn read(b: &[u8], o: usize) -> Affine {
        let d = |i: usize| lef64(b, o + i * 8);
        let ok = |x: f64| if x.is_finite() && x.abs() < 1e7 { x } else { 0.0 };
        Affine {
            rows: [v3(ok(d(0)), ok(d(1)), ok(d(2))), v3(ok(d(3)), ok(d(4)), ok(d(5))), v3(ok(d(6)), ok(d(7)), ok(d(8)))],
            t: v3(ok(d(9)), ok(d(10)), ok(d(11))),
        }
    }
    fn apply_vec(&self, v: Vec3) -> Vec3 {
        self.rows[0] * v.x + self.rows[1] * v.y + self.rows[2] * v.z
    }
    /// self followed by parent.
    fn then(&self, parent: &Affine) -> Affine {
        Affine {
            rows: [parent.apply_vec(self.rows[0]), parent.apply_vec(self.rows[1]), parent.apply_vec(self.rows[2])],
            t: parent.apply_vec(self.t) + parent.t,
        }
    }
}

/// Rotation (degrees, our X-then-Y-then-Z order) and per-axis lengths of the local axes.
fn decompose(a: &Affine) -> (Vec3, Vec3) {
    let mut s = v3(a.rows[0].length(), a.rows[1].length(), a.rows[2].length());
    let safe = |v: Vec3, l: f64, fallback: Vec3| if l > 1e-12 { v / l } else { fallback };
    let x = safe(a.rows[0], s.x, Vec3::X);
    let y = safe(a.rows[1], s.y, Vec3::Y);
    let mut z = safe(a.rows[2], s.z, Vec3::Z);
    if x.cross(y).dot(z) < 0.0 {
        // mirrored: flip the z axis (rare in presets)
        z = -z;
        s.z = -s.z;
    }
    // R columns = images of local axes; R = Rz * Ry * Rx
    let r = Mat3 { m: [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]] };
    let sy = (-r.m[2][0]).clamp(-1.0, 1.0);
    let ry = sy.asin();
    let (rx, rz) = if sy.abs() < 0.999_999 {
        (r.m[2][1].atan2(r.m[2][2]), r.m[1][0].atan2(r.m[0][0]))
    } else {
        ((-r.m[1][2]).atan2(r.m[1][1]), 0.0)
    };
    (v3(rx.to_degrees(), ry.to_degrees(), rz.to_degrees()), s)
}

/// The procedural textures a material can use, by uid (the C3dTexture records of the same
/// file), translated.
type TextureLookup<'a> = &'a dyn Fn(u32) -> Option<super::texture::Texture>;
/// The pictures a material can use, by picture-texture uid, as picture files: the picture
/// itself, or (asking for the mask) its mask in grey, white where solid; with how it is laid
/// on the object.
type PictureLookup<'a> = &'a dyn Fn(u32, bool) -> Option<(String, super::image_map::Projection)>;

fn read_material(b: &[u8], notes: &mut Vec<String>, textures: TextureLookup, pictures: PictureLookup) -> Material {
    let mut m = Material::default();
    if b.len() < 0x388 {
        notes.push("a material record was too short; default material used".into());
        return m;
    }
    let col = |k: usize| {
        let o = 0x110 + 0x38 * k + 0x1c;
        v3(lef32(b, o), lef32(b, o + 4), lef32(b, o + 8)).clamp01()
    };
    let val = |k: usize| {
        let x = lef32(b, 0x220 + 0x28 * k + 0x24);
        if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 }
    };
    m.diffuse_color = col(0);
    m.ambient_color = col(1);
    m.specular_color = col(2);
    // slot 3 is the specular halo (below), slot 4 the transparent colour; the volume colour
    // follows the amounts, before the refraction index
    m.transparent_color = col(4);
    let volume = v3(lef32(b, 0x368), lef32(b, 0x36c), lef32(b, 0x370));
    m.volume_color = if [volume.x, volume.y, volume.z].iter().all(|x| x.is_finite()) { volume.clamp01() } else { Vec3::ONE };
    m.diffuse = val(0);
    m.ambient = val(1);
    m.specular = val(2);
    m.transparency = val(3);
    m.reflection = val(4);
    m.bump = val(5) * 0.2;
    m.metallic = val(6);
    let ior = lef32(b, 0x374);
    m.refraction = if ior.is_finite() && (1.0..=3.0).contains(&ior) { ior } else { 1.0 };
    // the specular halo is a colour: the lighter it is, the wider the highlight spreads
    // (Bryce's usual 80% grey is a middling highlight)
    let halo_color = col(3);
    let halo = (halo_color.x + halo_color.y + halo_color.z) / 3.0;
    // and its hue tints the highlight (a grey halo leaves it as it is)
    let top = halo_color.max_comp();
    if top > 1e-3 {
        m.specular_color = m.specular_color.mul_elem(halo_color / top);
    }
    m.specular_exponent = (400.0 * (-3.69 * halo.powf(2.57)).exp()).clamp(5.0, 400.0);
    // volume materials: flag 0x40 with 0x100 (soft: clouds, smoke, nebulae) or 0x200 (solid
    // looking: rocks, planets), and the base density in value slot 7. Bryce's own shaping
    // textures are not carried over, so the noise wisps stand in for them.
    let flags = le32(b, 0x10c);
    if flags & 0x40 != 0 && flags & 0x300 != 0 {
        let base = lef32(b, 0x220 + 0x28 * 7 + 0x24);
        let base = if base.is_finite() { base.clamp(0.0, 1.0) } else { 0.5 };
        let d = super::volume::Volume::default();
        m.volume = Some(if flags & 0x100 != 0 {
            super::volume::Volume { density: (base * 4.0).max(0.4), edge: 0.75, fuzz: 0.7, scale: 0.4, ..d }
        } else {
            super::volume::Volume { density: 12.0, edge: 0.06, fuzz: 0.35, scale: 0.35, ..d }
        });
        m.transparency = 0.0;
        // Bryce lights its volumes through their own settings; ours use diffuse and ambient
        m.diffuse = m.diffuse.max(0.8);
        m.ambient = m.ambient.max(0.3);
        notes.push("Bryce volume materials come over as soft masses; their shaping textures are not carried over (noise wisps used)".into());
    }
    // A channel names up to three textures ([tag][uid] pairs): the diffuse and ambient
    // colours at 0x110 / 0x148, the bump value at 0x220 + 0x28 * 5 + 8. Ours carry one
    // procedural texture, so the first one named is used.
    // (the uids are in either byte order, depending on the file)
    let tex_ref = |o: usize| -> Option<[u8; 4]> {
        (0..3).find_map(|j| {
            let p = o + 8 * j;
            let t = tag(b, p);
            (t == "brtx" || t == "txtr").then(|| b.get(p + 4..p + 8).map(|s| [s[0], s[1], s[2], s[3]])).flatten()
        })
    };
    let (diffuse, ambient, bump) = (tex_ref(0x110), tex_ref(0x148), tex_ref(0x220 + 0x28 * 5 + 8));
    // the amounts a texture's value scales: diffusion, ambience, specularity, transparency,
    // reflection and metallicity (value slots 0 to 4 and 6)
    let amount = |k: usize| tex_ref(0x220 + 0x28 * k + 8);
    let amounts = [amount(0), amount(1), amount(2), amount(3), amount(4), amount(6)];
    // Material flag 0x8 is Bryce's "blend transparency": the texture in the transparency
    // channel cuts the surface out, whatever the transparency is set to (cages, nets). The
    // shape matters more than the colouring, so that texture is the one kept.
    let cut = if flags & 0x8 != 0 { amounts[3] } else { None };
    // Ours carry two textures. The first is the one that matters most (a cut-out, else the
    // colour), the second the next different one, the bumps' before the others'.
    let mut order: Vec<[u8; 4]> = Vec::new();
    for r in [cut, diffuse, bump, ambient].into_iter().chain(amounts).flatten() {
        if !order.contains(&r) {
            order.push(r);
        }
    }
    let read = |at: [u8; 4]| textures(u32::from_be_bytes(at)).or_else(|| textures(u32::from_le_bytes(at)));
    if let Some(&first) = order.first() {
        match read(first) {
            Some(t) => {
                let second = order.get(1).copied().and_then(|at| read(at).map(|t| (at, t)));
                // which of the two a channel's texture is: 1, 2, or 3 for another one
                let which = |r: Option<[u8; 4]>| match r {
                    None => 0,
                    Some(at) if at == first => 1,
                    Some(at) if second.as_ref().is_some_and(|s| s.0 == at) => 2,
                    Some(_) => 3,
                };
                // a colour or the bumps driven by a third texture fall back on the first
                let (d, b) = (which(diffuse), which(bump));
                let a = if ambient.is_some() { which(ambient) } else { d };
                let amount = |k: usize, n: u32| which(amounts[k]) == n;
                let mut uses = [super::scene::TexUse::default(); 2];
                for (k, u) in uses.iter_mut().enumerate() {
                    let n = k as u32 + 1;
                    let other = k == 0 && cut.is_none();
                    u.diffuse = d == n || (other && d == 3);
                    u.ambient = a == n || (other && a == 3);
                    u.bump = b == n || (k == 0 && b == 3);
                    u.amounts = super::scene::TexAmounts { diffuse: amount(0, n), ambient: amount(1, n), specular: amount(2, n), transparency: cut.is_none() && amount(3, n), reflection: amount(4, n), metallic: amount(5, n), cut_out: k == 0 && cut.is_some() };
                }
                (m.tex_diffuse, m.tex_ambient, m.tex_bump, m.tex_amounts) = (uses[0].diffuse, uses[0].ambient, uses[0].bump, uses[0].amounts);
                if bump.is_some() {
                    m.bump = (val(5) * 0.5).clamp(0.05, 0.5);
                }
                m.texture = Some(t);
                if let Some((_, t2)) = second {
                    m.texture_b = Some(t2);
                    m.tex_b = uses[1];
                }
            }
            None => notes.push("a material's procedural texture could not be read (flat colours used)".into()),
        }
        if order.len() > 2 {
            notes.push("a material that mixes more than two procedural textures keeps the first two".into());
        }
    }
    // pictures: a colour channel naming a picture texture ([tag "pctx"][uid]) gets it as its
    // colour picture, whose mask cuts the surface out (trees on flat panels); the
    // transparency channel naming one alone cuts the flat colour out by the mask (silhouettes)
    let pic_ref = |o: usize| -> Option<[u8; 4]> {
        (0..3).find_map(|j| {
            let p = o + 8 * j;
            (tag(b, p) == "pctx").then(|| b.get(p + 4..p + 8).map(|s| [s[0], s[1], s[2], s[3]])).flatten()
        })
    };
    let picture = |at: [u8; 4], mask: bool| pictures(u32::from_be_bytes(at), mask).or_else(|| pictures(u32::from_le_bytes(at), mask));
    if let Some(at) = pic_ref(0x110).or_else(|| pic_ref(0x148)) {
        match picture(at, false) {
            Some((path, projection)) => {
                m.maps.color = Some(super::image_map::MapSlot::new(&path));
                m.maps.projection = projection;
                m.texture = None;
            }
            None => notes.push("a picture on a Bryce material could not be read (flat colour used)".into()),
        }
    } else if let Some(at) = pic_ref(0x220 + 0x28 * 3 + 8) {
        match picture(at, true) {
            // white is solid in the mask, and white is see-through in our transparency maps
            Some((path, projection)) => {
                m.maps.transparency = Some(super::image_map::MapSlot { invert: true, ..super::image_map::MapSlot::new(&path) });
                m.maps.projection = projection;
            }
            None => notes.push("a picture on a Bryce material could not be read (flat colour used)".into()),
        }
    }
    m
}

/// Undo "rle2" run-length coding (a byte n below 0x80 repeats the next byte n times; 0x80 + n
/// is followed by n bytes as they are), from offset 0x40, into `need` bytes.
fn unpack_rle2(b: &[u8], need: usize) -> Option<Vec<u8>> {
    if !b.starts_with(b"rle2") {
        return None;
    }
    let mut d = Vec::with_capacity(need);
    let mut i = 0x40;
    while i < b.len() && d.len() < need {
        let c = b[i] as usize;
        if c < 0x80 {
            d.extend(std::iter::repeat_n(*b.get(i + 1)?, c));
            i += 2;
        } else {
            let n = c - 0x80;
            d.extend_from_slice(b.get(i + 1..i + 1 + n)?);
            i += 1 + n;
        }
    }
    (d.len() >= need).then(|| {
        d.truncate(need);
        d
    })
}

impl Container {
    /// A picture (C3dCImage): its size from the header beside it ("imgeiv32", channels at 8,
    /// width at 12, height at 20), then four planes: the mask, red, then green and blue each as
    /// its difference from red (bytes that wrap around).
    fn picture(&self, uid: u32) -> Option<image::RgbaImage> {
        self.picture_of("C3dCImage", uid)
    }

    /// A picture record of any type that stores one this way (sky presets keep their previews so).
    fn picture_of(&self, type_name: &str, uid: u32) -> Option<image::RgbaImage> {
        let r = self.of_type(type_name).iter().find(|r| r.uid == uid)?;
        let head = self.entry(r.aux as usize)?;
        let (w, h) = (be32(&head, 12) as usize, be32(&head, 20) as usize);
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            return None;
        }
        let plane = w * h;
        let d = unpack_rle2(&self.entry(r.data as usize)?, plane * 4)?;
        // a mask of all zeros means none
        let masked = d[..plane].iter().any(|&a| a != 0);
        Some(image::RgbaImage::from_fn(w as u32, h as u32, |x, y| {
            let i = y as usize * w + x as usize;
            let (x, y2, z) = (d[plane + i], d[2 * plane + i], d[3 * plane + i]);
            let (r, g, b) = (x, x.wrapping_add(y2), x.wrapping_add(z));
            image::Rgba([r, g, b, if masked { d[i] } else { 255 }])
        }))
    }

    /// The picture a picture texture (CPictTexture) shows, or its mask in grey, written to a
    /// PNG in the temporary folder (the importer's callers keep their own copies); its path,
    /// and how it is laid on: the mapping at 0x10c is 2 for the object's own surface
    /// coordinates, 9 and 10 for a picture seen from above (foliage on squashed spheres).
    fn picture_file(&self, pict_uid: u32, mask: bool) -> Option<(String, super::image_map::Projection)> {
        let t = self.find("CPictTexture", pict_uid)?;
        let mode = be32(&t, 0x10c);
        let mode = if mode > 0xff { mode.swap_bytes() } else { mode };
        let projection = match mode {
            9 | 10 => super::image_map::Projection::Top,
            _ => super::image_map::Projection::Auto,
        };
        let images: Vec<u32> = self.of_type("C3dCImage").iter().map(|r| r.uid).collect();
        let at = t.get(0x1f8..0x1fc)?;
        let uid = [u32::from_be_bytes([at[0], at[1], at[2], at[3]]), u32::from_le_bytes([at[0], at[1], at[2], at[3]])].into_iter().find(|u| images.contains(u))?;
        let dir = std::env::temp_dir().join("vista-forge-bryce");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("bryce2-{uid:08x}-{}{}.png", self.bytes.len(), if mask { "-mask" } else { "" }));
        if !path.exists() {
            let p = self.picture(uid)?;
            if mask {
                image::GrayImage::from_fn(p.width(), p.height(), |x, y| image::Luma([p.get_pixel(x, y)[3]])).save(&path).ok()?;
            } else {
                p.save(&path).ok()?;
            }
        }
        Some((path.to_string_lossy().into_owned(), projection))
    }
}


impl Container {
    /// A procedural texture drawn flat into a picture file in the temporary folder, for the
    /// uses that take a picture (a light's gel): one object's width of the pattern.
    fn texture_file(&self, uid: u32) -> Option<String> {
        let rec = self.find("C3dTexture", uid)?;
        let (mut t, _) = super::bryce_texture::translate(&rec, "")?;
        super::bryce_texture::place(&mut t, &rec);
        let dir = std::env::temp_dir().join("vista-forge-bryce");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("bryce2-tex-{uid:08x}-{}.png", self.bytes.len()));
        if !path.exists() {
            let n = 256u32;
            let img = image::RgbImage::from_fn(n, n, |x, y| {
                let p = v3(((x as f64 + 0.5) / n as f64 - 0.5) * 10.0, (0.5 - (y as f64 + 0.5) / n as f64) * 10.0, 0.0);
                let c = t.eval(p, super::texture::TexContext { altitude: 0.5, slope: 0.3, footprint: 0.0 }).color;
                image::Rgb([c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8))
            });
            img.save(&path).ok()?;
        }
        Some(path.to_string_lossy().into_owned())
    }
}

struct Importer<'a> {
    c: &'a Container,
    notes: Vec<String>,
    objects: Vec<Object>,
    next_group: u32,
    materials: HashMap<u32, Material>,
    /// The tracks of each material whose settings change over time.
    material_keys: HashMap<u32, MaterialMotion>,
    /// The transform of what the scene's camera rides on, when it sits in a list of its own
    /// (a motion path's).
    camera_parent: Option<Affine>,
    camera_node: Option<usize>,
    /// The records walked so far, each with the one it hangs from, and the objects made of
    /// them: what the animation is worked out from.
    nodes: Vec<Node>,
    placed: Vec<Placed>,
    parent_node: Option<usize>,
    last_node: usize,
    /// Walking the children linked to an object (not the members of a group).
    linked: bool,
}

impl<'a> Importer<'a> {
    fn note(&mut self, s: String) {
        if !self.notes.contains(&s) {
            self.notes.push(s);
        }
    }

    fn material(&mut self, uid: u32) -> Material {
        if let Some(m) = self.materials.get(&uid) {
            return m.clone();
        }
        let m = match self.c.find("C3dBaseMaterial", uid) {
            Some(b) => {
                let mut notes = Vec::new();
                let c = self.c;
                let m = read_material(&b, &mut notes, &|uid| c.find("C3dTexture", uid).and_then(|t| super::bryce_texture::translate(&t, "").map(|mut x| {
                    super::bryce_texture::place(&mut x.0, &t);
                    x.0
                })), &|uid, mask| c.picture_file(uid, mask));
                for n in notes {
                    self.note(n);
                }
                m
            }
            None => Material::default(),
        };
        self.materials.insert(uid, m.clone());
        m
    }

    /// Walk an object list (root or group) composing transforms with `parent`.
    fn list(&mut self, b: &[u8], parent: Affine, group: u32, depth: usize) {
        if depth > 32 {
            self.note("object groups nested too deeply; deeper levels skipped".into());
            return;
        }
        let n = le32(b, 8) as usize;
        for k in 0..n.min(100_000) {
            let p = 12 + k * 16;
            if p + 16 > b.len() {
                break;
            }
            // each entry starts with its class: "3dob" for objects, "camr" for the saved
            // camera views (perspective, top, front ...), which are not objects
            if tag(b, p) == "camr" {
                // the scene's camera in a list other than the root rides on that list's owner
                if depth > 0 && self.camera_parent.is_none() {
                    let uid = le32(b, p + 8);
                    if scene_camera(self.c).is_some_and(|r| r.uid == uid) {
                        self.camera_parent = Some(parent);
                        self.camera_node = self.parent_node;
                    }
                }
                continue;
            }
            let t = tag(b, p + 4);
            let uid = le32(b, p + 8);
            // the last word names the list of objects linked to this one as its children
            // (its own uid again), or is 0
            let link = le32(b, p + 12);
            let mut rec = None;
            for tn in types_for_tag(&t) {
                if let Some(r) = self.c.find(tn, uid) {
                    rec = Some((tn.to_string(), r));
                    break;
                }
            }
            // many files tag their entries generically ("base") or with a tag that doesn't
            // match the record's type: look the uid up among every object record type
            let mut t = t;
            if rec.is_none() && t != "path" {
                'search: for known in OBJECT_TAGS {
                    for tn in types_for_tag(known) {
                        if let Some(r) = self.c.find(tn, uid) {
                            rec = Some((tn.to_string(), r));
                            t = known.to_string();
                            break 'search;
                        }
                    }
                }
            }
            if std::env::var("VF_WALK").is_ok() {
                eprintln!("{}{t} {uid:08x} link {link:08x} -> {:?} '{}'", "  ".repeat(depth), rec.as_ref().map(|r| r.0.clone()), rec.as_ref().map(|r| cstr(&r.1, 8, 32)).unwrap_or_default());
            }
            let Some((tn, r)) = rec else {
                let what = if t == "path" { "motion paths".to_string() } else { format!("object type '{t}'") };
                self.note(format!("{what} not supported (skipped)"));
                continue;
            };
            // An object's children carry the child flag (4 at 0x110). A link to a record
            // without it is left over from an object that is gone (its place in memory was
            // taken by another), and would draw that other object a second time, misplaced.
            if self.linked && r.len() >= 0x114 && le32(&r, 0x110) & 4 == 0 {
                self.note("a link to an object that is no longer its parent's was left out".into());
                continue;
            }
            self.object(&t, &tn, uid, link, &r, parent, group, depth);
        }
    }

    /// One object, then the objects linked to it as its children: any object can be a
    /// parent, and keeps its children in a list of its own, as a group keeps its members.
    /// Their transforms are relative to the parent's.
    #[allow(clippy::too_many_arguments)]
    fn object(&mut self, t: &str, tn: &str, uid: u32, link: u32, r: &[u8], parent: Affine, group: u32, depth: usize) {
        self.object_own(t, tn, uid, r, parent, group, depth);
        let me = self.last_node;
        if t == "grou" || t == "path" || r.len() < 0x1dc || link == 0 {
            return;
        }
        if let Some(l) = self.c.find("C3dObjList", link) {
            let world = Affine::read(r, 0x17c).then(&parent);
            let up = self.parent_node.replace(me);
            let was = std::mem::replace(&mut self.linked, true);
            self.list(&l, world, 0, depth + 1);
            self.linked = was;
            self.parent_node = up;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn object_own(&mut self, t: &str, tn: &str, uid: u32, r: &[u8], parent: Affine, group: u32, depth: usize) {
        if r.len() < 0x1dc {
            self.note(format!("a '{t}' record was too short (skipped)"));
            return;
        }
        let name = cstr(r, 8, 256);
        let flags = le32(r, 0x110);
        let local = Affine::read(r, 0x17c);
        let world = local.then(&parent);
        // a node of the scene's tree, for the animation: what moves this record moves
        // everything under it
        let me = self.nodes.len();
        let points = if t == "path" { path_points(r) } else { Vec::new() };
        // riding a path: where along it, over time
        let rail = self.parent_node.filter(|&p| self.nodes[p].points.len() > 1).and_then(|p| read_track_f32(self.c, "Obj_ePathT", le32(r, 0x1e8)).filter(|k| moves(&Some(k.clone()))).map(|k| (self.nodes[p].points.clone(), k)));
        self.nodes.push(Node { parent: self.parent_node, stored: local, tracks: moving_tracks(self.c, r), uid, points, rail });
        self.last_node = me;
        if t == "grou" || t == "path" {
            // boolean groups get their own group id
            let g = if t == "grou" && flags & 0x0002_0000 != 0 {
                self.next_group += 1;
                self.next_group
            } else {
                group
            };
            match self.c.find("C3dObjList", uid) {
                Some(l) => {
                    let start = self.objects.len();
                    let up = self.parent_node.replace(me);
                    let was = std::mem::replace(&mut self.linked, false);
                    self.list(&l, world, g, depth + 1);
                    self.linked = was;
                    self.parent_node = up;
                    // Bryce intersects positive objects with intersecting ones
                    if g != 0 {
                        let members = &mut self.objects[start..];
                        if members.iter().any(|o| o.group == g && o.boolean == Boolean::Intersect) {
                            for o in members.iter_mut().filter(|o| o.group == g && o.boolean == Boolean::Positive) {
                                o.boolean = Boolean::Intersect;
                            }
                        }
                    }
                }
                // a path with nothing on it has no member list
                None if t == "path" => {}
                None => self.note("a group without its member list was skipped".into()),
            }
            return;
        }
        let mat_uid = le32(r, 0x118);
        // A record holds two transforms. The first (0x11c) shapes the primitive itself: it
        // doubles the unit cube, shrinks the torus to a quarter and stands it and the 2D
        // faces upright, stretches the "stretched" and squashes the "squashed" presets,
        // and scales a terrain's grid down to its box. The second (0x17c) places the
        // result, and is the one children hang from.
        let shaped = Affine::read(r, 0x11c);
        let shaped = if shaped.rows.iter().all(|v| v.length() > 1e-12) { shaped } else { Affine::IDENTITY };
        let world = shaped.then(&world);
        let (rot, len) = decompose(&world);
        let label = if name.is_empty() { tn.trim_start_matches("C3d").trim_end_matches("Type").to_string() } else { name.clone() };
        let mut pos = world.t;
        // where the shape's own origin lies in the object's space (terrains, models)
        let mut offset = Vec3::ZERO;
        // our sizes are the whole box: the primitive's own extent times the axis lengths
        let shape = match t {
            "sphr" => Some((Shape::Sphere, len * 2.0)),
            "cube" | "slab" => Some((Shape::Cube, len)),
            "cylr" => Some((Shape::Cylinder, len * 2.0)),
            "cone" => Some((Shape::Cone, len * 2.0)),
            "pyra" => Some((Shape::Pyramid, len)),
            "circ" => Some((Shape::Disc, len * 2.0)),
            "sqre" => Some((Shape::Square, len * 2.0)),
            "plne" => Some((Shape::Plane, Vec3::ONE)),
            "toru" => {
                // the radii of the tube (0x284) and of the ring (0x28c)
                let minor = lef64(r, 0x284);
                let major = lef64(r, 0x28c);
                let (ratio, outer) = if minor.is_finite() && major.is_finite() && minor > 0.0 && major > 0.0 {
                    ((minor / (major + minor)).clamp(0.02, 0.5), major + minor)
                } else {
                    self.note("a torus had unreadable radii; 0.25 used".into());
                    (0.25, 4.0)
                };
                Some((Shape::Torus { minor: ratio }, len * 2.0 * outer))
            }
            "hfld" | "symh" => match self.heightfield(r, t == "symh") {
                Some(hf) => {
                    // the grid's own box (0x288 its low corner, 0x2a0 its high one): heights
                    // run from the bottom to the top of it, or from the middle both ways in
                    // a symmetrical lattice
                    let corner = |o: usize| v3(lef64(r, o), lef64(r, o + 8), lef64(r, o + 16));
                    let (lo, hi) = (corner(0x288), corner(0x2a0));
                    let ext = hi - lo;
                    let ext = if [ext.x, ext.y, ext.z].iter().all(|e| e.is_finite() && *e > 1e-9) { ext } else { v3(128.0, 65535.0, 128.0) };
                    let size = v3(len.x * ext.x, len.y * ext.y, len.z * ext.z);
                    if hf.symmetric {
                        Some((Shape::Terrain(Box::new(hf)), v3(size.x, size.y * 0.5, size.z)))
                    } else {
                        // ours starts at y = 0
                        offset = v3(0.0, -ext.y * 0.5, 0.0);
                        pos = world.t - world.rows[1] * (ext.y * 0.5);
                        Some((Shape::Terrain(Box::new(hf)), size))
                    }
                }
                None => None,
            },
            "tmsh" => match self.trimesh(r) {
                Some((mesh, centre, size)) => {
                    // the mesh is fitted into -1..1; its own centre moves with the object
                    offset = centre;
                    pos = world.t + world.apply_vec(centre);
                    Some((Shape::Mesh(std::sync::Arc::new(mesh)), len.mul_elem(size)))
                }
                None => None,
            },
            "lght" | "sunl" | "cyln" | "pyrm" => {
                if t == "sunl" {
                    return;
                }
                let kind = match tn {
                    "C3dConeLight" => "Spotlight",
                    "C3dCubeLight" | "C3dPyrLightType" => "Square Spotlight",
                    "C3dCylLight" => "Parallel Light",
                    _ => "Radial Light",
                };
                let mut o = presets::create_object(kind, self.objects.len());
                o.name = label;
                // A spotlight is a cone (a square one a pyramid) with the lamp at its tip, one
                // unit up its axis, shining down it; how wide it opens is the cone's own
                // proportions.
                let spot = matches!(tn, "C3dConeLight" | "C3dPyrLightType");
                if spot {
                    offset = v3(0.0, 1.0, 0.0);
                    pos = world.t + world.apply_vec(offset);
                    let half = (0.25 * (len.x + len.z) / len.y.max(1e-9)).atan().to_degrees().clamp(1.0, 89.0);
                    if let Some(l) = o.light.as_mut() {
                        l.kind = if tn == "C3dPyrLightType" { super::scene::LightKind::Pyramid { angle_deg: half } } else { super::scene::LightKind::Spot { angle_deg: half } };
                        // how softly the beam fades toward its edge (0x344)
                        let soft = lef64(r, 0x344);
                        if soft.is_finite() && (0.0..=20.0).contains(&soft) {
                            l.edge = soft;
                        }
                    }
                }
                o.transform.position = pos;
                o.transform.rotation = rot;
                // colour at 0x284 (3 floats), intensity at 0x290: Bryce's intensity is how far
                // the light carries, so it sets the reach (positions are scaled by UNIT later)
                if let (Some(l), Some(col)) = (o.light.as_mut(), rgb32(r, 0x284)) {
                    l.color = col;
                    let int = lef64(r, 0x290);
                    if int.is_finite() && int > 0.0 && int < 1e4 {
                        l.range = (int * UNIT * LIGHT_REACH).clamp(1.0, 1000.0);
                        l.intensity = 1.0;
                        l.falloff = 1;
                    }
                }
                if let (Some(l), Some(b)) = (o.light.as_mut(), self.c.find("C3dBaseMaterial", mat_uid).filter(|b| b.len() >= 0x130)) {
                    // a light whose material is a volume one (flag 0x40 with 0x100 or 0x200)
                    // shows its beam in the air
                    let flags = le32(&b, 0x10c);
                    if flags & 0x40 != 0 && flags & 0x300 != 0 {
                        l.beam = 1.0;
                    }
                    // a gel: the picture or texture that colours the light's material
                    if l.kind != super::scene::LightKind::Point {
                        let at = [b[0x114], b[0x115], b[0x116], b[0x117]];
                        let path = match tag(&b, 0x110).as_str() {
                            "pctx" => self.c.picture_file(u32::from_be_bytes(at), false).or_else(|| self.c.picture_file(u32::from_le_bytes(at), false)).map(|p| p.0),
                            "brtx" | "txtr" => self.c.texture_file(u32::from_be_bytes(at)).or_else(|| self.c.texture_file(u32::from_le_bytes(at))),
                            _ => None,
                        };
                        if let Some(path) = path {
                            l.gel = Some(super::scene::Gel { path, size: 1.0, turn: 0.0 });
                        }
                    }
                }
                // a colour or an intensity that changes over time (the intensity is our reach)
                for (at, _, track) in record_tracks(self.c, r, &[("Light_C", 0x284, true, 3), ("Light_Int", 0x290, false, 1)]) {
                    let prop = if at == 0x284 { super::track::Prop::LightColor } else { super::track::Prop::LightRange };
                    let keys = track
                        .iter()
                        .filter(|k| sane_time(&k.0))
                        .map(|(t, v)| {
                            let v = if at == 0x284 { v.iter().map(|x| x.clamp(0.0, 1.0)).collect() } else { vec![(v[0] * UNIT * LIGHT_REACH).clamp(1.0, 1000.0)] };
                            super::animation::Key { time: *t, value: super::track::Values(v), linear: false }
                        })
                        .collect();
                    o.tracks.push(super::track::Track { prop, keys });
                }
                self.placed.push(Placed { object: self.objects.len(), node: me, shaped, mult: None, offset });
                self.objects.push(o);
                return;
            }
            _ => None,
        };
        let Some((shape, scale)) = shape else { return };
        let mut o = Object::new(&label, shape);
        o.transform.position = pos;
        o.transform.rotation = rot;
        o.transform.scale = v3(scale.x.abs().max(1e-6), scale.y.abs().max(1e-6), scale.z.abs().max(1e-6));
        o.material = self.material(mat_uid);
        let mut own_material = true;
        if matches!(o.shape, Shape::Terrain(_)) && o.material.texture.is_none() {
            // terrains keep the altitude gradient look unless the material is clearly coloured
            let c = o.material.diffuse_color;
            if (c.x - c.y).abs() + (c.y - c.z).abs() < 0.05 {
                o.material = Material::default();
                own_material = false;
            } else if let Shape::Terrain(hf) = &mut o.shape {
                hf.use_gradient = false;
            }
        }
        // a material that changes over time
        if own_material {
            let c = self.c;
            let motion = self.material_keys.entry(mat_uid).or_insert_with(|| material_animation(c, mat_uid));
            o.tracks.extend(motion.tracks_for(&o.material));
            if motion.turns {
                self.note("a texture that turns over time keeps still (its changes of size are carried over)".into());
            }
        }
        if group != 0 {
            o.group = group;
            o.boolean = if flags & 0x20 != 0 {
                Boolean::Intersect
            } else if flags & 0x10 != 0 {
                Boolean::Negative
            } else if flags & 0x08 != 0 {
                Boolean::Positive
            } else {
                Boolean::Neutral
            };
        }
        let mult = v3(scale.x / len.x.abs().max(1e-300), scale.y / len.y.abs().max(1e-300), scale.z / len.z.abs().max(1e-300));
        self.placed.push(Placed { object: self.objects.len(), node: me, shaped, mult: Some(mult), offset });
        self.objects.push(o);
    }

    /// A triangle mesh record: after the common object header, a version and four counts at
    /// 0x280 (vertices, normals, faces, texture coordinates) and the mesh's bounding box; from
    /// 0x35c the vertices (3 doubles), the normals (3 doubles), the texture coordinates
    /// (2 floats) and the faces (76 bytes: vertex, normal and texture-coordinate indices,
    /// 3 u32 each, then the face normal as 3 doubles, then padding and the corner count).
    /// Returns the mesh fitted into -1..1, its centre and its size in the object's space.
    fn trimesh(&mut self, r: &[u8]) -> Option<(super::mesh::Mesh, Vec3, Vec3)> {
        use super::mesh::{Mesh, Tri};
        let count = |o: usize| le32(r, o) as usize;
        let (nv, nn, nf, nt) = (count(0x284), count(0x288), count(0x28c), count(0x290));
        let data = 0x35c;
        let (vs, ns, ts) = (data, data + nv * 24, data + nv * 24 + nn * 24);
        let fs = ts + nt * 8;
        let end = fs.checked_add(nf.checked_mul(76)?)?;
        if nv == 0 || nf == 0 || nv > 10_000_000 || nf > 10_000_000 || r.len() < end {
            self.note("a triangle mesh used an unknown layout (skipped)".into());
            return None;
        }
        let v3at = |o: usize| v3(lef64(r, o), lef64(r, o + 8), lef64(r, o + 16));
        let positions: Vec<[f32; 3]> = (0..nv).map(|i| v3at(vs + i * 24)).map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
        let normals: Vec<[f32; 3]> = (0..nn).map(|i| v3at(ns + i * 24)).map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
        let uvs: Vec<[f32; 2]> = (0..nt).map(|i| [lef32(r, ts + i * 8) as f32, lef32(r, ts + i * 8 + 4) as f32]).collect();
        let mut tris = Vec::with_capacity(nf);
        let mut bad = 0usize;
        for f in 0..nf {
            let o = fs + f * 76;
            let ix = |k: usize, limit: usize| {
                let i = le32(r, o + k * 4);
                ((i as usize) < limit).then_some(i)
            };
            let (Some(a), Some(b), Some(c)) = (ix(0, nv), ix(1, nv), ix(2, nv)) else {
                bad += 1;
                continue;
            };
            let opt = |k: usize, limit: usize| ix(k, limit).unwrap_or(super::mesh::NONE);
            let mut t = Tri { v: [a, b, c], n: [opt(3, nn), opt(4, nn), opt(5, nn)], t: [opt(6, nt), opt(7, nt), opt(8, nt)], part: 0 };
            // face outward the way the stored face normal says
            let p = |i: u32| {
                let q = positions[i as usize];
                v3(q[0] as f64, q[1] as f64, q[2] as f64)
            };
            let geo = (p(b) - p(a)).cross(p(c) - p(a));
            if geo.dot(v3at(o + 36)) < 0.0 {
                t.v.swap(1, 2);
                t.n.swap(1, 2);
                t.t.swap(1, 2);
            }
            tris.push(t);
        }
        if bad > 0 {
            self.note(format!("{bad} triangles of a mesh pointed at missing corners (skipped)"));
        }
        if tris.is_empty() {
            return None;
        }
        let mut lo = Vec3::splat(f64::INFINITY);
        let mut hi = Vec3::splat(f64::NEG_INFINITY);
        for q in &positions {
            let q = v3(q[0] as f64, q[1] as f64, q[2] as f64);
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let mut mesh = Mesh::new(positions, normals, uvs, Vec::new(), tris, Vec::new());
        let size = mesh.normalise();
        Some((mesh, (lo + hi) * 0.5, size))
    }

    fn heightfield(&mut self, r: &[u8], symmetric: bool) -> Option<HeightField> {
        let n = le32(r, 0x2e0) as usize;
        if !(2..=4096).contains(&n) {
            self.note("a terrain had an unreadable grid size (skipped)".into());
            return None;
        }
        let total = n * n;
        let mut h = Vec::with_capacity(total);
        let data = 0x384;
        if &r.get(0x2e8..0x2ec).unwrap_or(&[]) == b"_elr" {
            let clen = le32(r, 0x2ec) as usize;
            let end = (data + clen).min(r.len());
            let mut p = data;
            while p + 4 <= end && h.len() < total {
                let count = be16(r, p) as usize;
                let value = be16(r, p + 2) as f32 / 65535.0;
                for _ in 0..count.min(total - h.len()) {
                    h.push(value);
                }
                p += 4;
            }
        } else if r.len() >= data + total * 2 {
            // uncompressed grid: pick the byte order that gives the smoother surface
            let read = |big: bool| -> Vec<f32> {
                (0..total)
                    .map(|i| {
                        let o = data + i * 2;
                        let v = if big { u16::from_be_bytes([r[o], r[o + 1]]) } else { u16::from_le_bytes([r[o], r[o + 1]]) };
                        v as f32 / 65535.0
                    })
                    .collect()
            };
            // some grids hold 8-bit heights, each after a flag byte, ff for a height and 00 for
            // none (ff 13 ff 1a ... 00 00): the second byte is the height
            let flag = |k: usize| (0..total).all(|i| matches!(r[data + i * 2 + k], 0x00 | 0xff));
            let varies = |k: usize| (0..total).any(|i| r[data + i * 2 + k] != r[data + k]);
            if flag(0) && varies(1) {
                h = (0..total).map(|i| if r[data + i * 2] == 0 { 0.0 } else { r[data + i * 2 + 1] as f32 / 255.0 }).collect();
            } else if flag(1) && varies(0) {
                h = (0..total).map(|i| if r[data + i * 2 + 1] == 0 { 0.0 } else { r[data + i * 2] as f32 / 255.0 }).collect();
            } else {
                let rough = |g: &[f32]| g.windows(2).map(|w| (w[0] - w[1]).abs() as f64).sum::<f64>();
                let (be, le) = (read(true), read(false));
                h = if rough(&be) <= rough(&le) { be } else { le };
            }
        } else {
            self.note("a terrain used an unknown height encoding (left flat)".into());
        }
        h.resize(total, 0.0);
        let mut hf = HeightField::flat(n);
        if hf.n != n {
            self.note(format!("terrain grid {n} x {n} resampled"));
            let m = hf.n;
            for j in 0..m {
                for i in 0..m {
                    let si = i * (n - 1) / (m - 1).max(1);
                    let sj = j * (n - 1) / (m - 1).max(1);
                    hf.h[j * m + i] = h[sj * n + si];
                }
            }
        } else {
            hf.h = h;
        }
        // 0x2e4 is 1 for a symmetrical lattice (files that tag every object "base" say it only
        // there); 0x2d0 is the level below which the surface is cut away
        hf.symmetric = symmetric || le32(r, 0x2e4) == 1;
        let clip = lef64(r, 0x2d0);
        if clip.is_finite() && clip > 1e-4 && clip < 1.0 {
            hf.clip = clip as f32;
        }
        hf.rebuild();
        Some(hf)
    }
}

/// An RGB colour stored as three floats, when it is a plausible colour.
fn rgb32(b: &[u8], o: usize) -> Option<Vec3> {
    if b.len() < o + 12 {
        return None;
    }
    let c = v3(lef32(b, o), lef32(b, o + 4), lef32(b, o + 8));
    [c.x, c.y, c.z].iter().all(|x| x.is_finite() && (-0.001..=1.5).contains(x)).then(|| c.max(Vec3::ZERO))
}

/// A number stored as a double, when it is finite and inside `range`.
fn num(b: &[u8], o: usize, range: std::ops::RangeInclusive<f64>) -> Option<f64> {
    let x = lef64(b, o);
    (b.len() >= o + 8 && x.is_finite() && range.contains(&x)).then_some(x)
}

/// How many of Bryce's wind steps the clouds move in a second of animation.
const WIND_STEPS: f64 = 15.0;

/// The wind the clouds drift with, as our animation's wind: speed (scene units a second) and
/// the direction it blows toward. Bryce keeps its speed at 0x350 and its direction at 0x348
/// (degrees); each step carries the clouds by speed x (cos, sin) of the direction along x and
/// z, adding to how far they have come (0x130, 0x138: the step is plain in files saved at their
/// first frame, speed 0.5 at 15 degrees giving 0.483, 0.129). Ours moves the clouds' pattern
/// the other way to its offset, so it blows toward the opposite of that.
fn wind(b: &[u8]) -> Option<(f64, f64)> {
    let speed = num(b, 0x350, 0.0..=100.0)?;
    let dir = num(b, 0x348, -1e4..=1e4).unwrap_or(0.0).to_radians();
    if speed <= 0.0 {
        return None;
    }
    // the offset grows along (cos, sin); ours grows along -(sin d, cos d)
    let direction = (-dir.cos()).atan2(-dir.sin()).to_degrees().rem_euclid(360.0);
    Some((speed * WIND_STEPS * UNIT, direction))
}

/// A sky record (C3dBaseSky) and its sun record (C3dSunLight) read into our sky; returns
/// notes on what could not be carried over. Each setting sits at a fixed place.
///
/// Sky record: 0x10c flags; 0x110 cloud level; 0x118 cumulus colour; 0x124 stratus colour;
/// 0x130 / 0x138 how far the wind has carried the clouds; 0x140 cover; 0x148 amplitude;
/// 0x150 frequency; 0x170 sky colour; 0x17c horizon colour; 0x188 sky dome colour (a light
/// from above, black when unused); 0x194 the flat background colour; 0x1a0 how light the
/// shadows are; 0x1a8 ambient colour; 0x1bc haze colour; 0x1c8 haze amount; 0x1d0 fog
/// colour; 0x1dc fog thickness; 0x1e4 fog amount (colours are 3 floats, the rest doubles).
///
/// Flags: the lowest four bits are the sky mode (0 atmosphere off, 3 soft, 5 darker,
/// 9 custom); 0x20 cumulus clouds, 0x40 stratus clouds; 0x8000 stars; 0x20000 a moon.
/// (Read off the 42 skies of Bryce's own preset library, whose previews show the result.)
///
/// Sun record: 0x284 colour, 0x290 intensity, 0x344 disc colour, 0x350 halo colour, 0x35c
/// direction.
fn read_sky(b: Option<&[u8]>, sun: Option<&[u8]>, sky: &mut super::sky::Sky) -> Vec<String> {
    use super::sky::SkyMode;
    let mut notes = Vec::new();
    let mut got_sun = false;
    if let Some(b) = sun {
        let d = v3(lef64(b, 0x35c), lef64(b, 0x364), lef64(b, 0x36c));
        let l = d.length();
        if (0.9..1.1).contains(&l) {
            let d = d / l;
            sky.sun_elevation = d.y.clamp(-1.0, 1.0).asin().to_degrees();
            sky.sun_azimuth = d.x.atan2(d.z).to_degrees().rem_euclid(360.0);
            got_sun = true;
        }
        if let Some(col) = rgb32(b, 0x284) {
            sky.sun_color = col;
        }
        if let Some(i) = num(b, 0x290, 0.0..=10.0) {
            sky.sun_intensity = i.min(2.0);
        }
        if let Some(col) = rgb32(b, 0x344) {
            sky.sun_disc_color = col;
        }
        if let Some(col) = rgb32(b, 0x350) {
            sky.sun_halo_color = col;
        }
    }
    let Some(b) = b.filter(|b| b.len() >= 0x1ec) else {
        if !got_sun {
            notes.push("no sky settings found; default sky used".into());
        }
        return notes;
    };
    // With the sun below the horizon Bryce lights the scene by the moon, which stands
    // opposite the sun. We have one light in the sky, so it becomes the moon.
    let night = got_sun && sky.sun_elevation < 0.0;
    if night {
        sky.sun_elevation = -sky.sun_elevation;
        sky.sun_azimuth = (sky.sun_azimuth + 180.0).rem_euclid(360.0);
        sky.sun_color = v3(0.8, 0.85, 1.0);
        sky.sun_intensity = (sky.sun_intensity * 0.6).min(0.8);
        sky.sun_disc_color = v3(0.95, 0.95, 1.0);
        sky.sun_halo_color = v3(0.5, 0.55, 0.7);
        sky.disc_size = 0.8;
    }
    let flags = le32(b, 0x10c);
    let bryce_mode = flags & 0xf;
    // Bryce's soft and darker skies make their own blue, whatever the sky colour is set to;
    // our own soft and darker rules are paler, so the look is carried over as a custom sky
    sky.mode = if bryce_mode == 0 { SkyMode::Off } else { SkyMode::Custom };
    sky.atmosphere = sky.mode != SkyMode::Off;
    let col = |o: usize, dst: &mut Vec3| {
        if let Some(c) = rgb32(b, o) {
            *dst = c;
        }
    };
    col(0x194, &mut sky.flat_color);
    match bryce_mode {
        9 => {
            col(0x170, &mut sky.dome_color);
            col(0x17c, &mut sky.horizon_color);
        }
        m => {
            // their blue turns to the sun's colour as the sun goes down
            if night {
                sky.dome_color = v3(0.3, 0.3, 0.45);
            } else {
                let blue = if m == 5 { v3(0.04, 0.06, 0.6) } else { v3(0.08, 0.08, 0.8) };
                let low = (1.0 - sky.sun_elevation.clamp(0.0, 25.0) / 25.0).powi(2);
                sky.dome_color = blue.lerp(sky.sun_color.mul_elem(v3(1.0, 0.75, 0.5)), low * 0.85);
            }
            sky.horizon_color = Vec3::ONE;
        }
    }
    // in Bryce the sky keeps its colour down to a narrow band at the horizon
    sky.horizon_spread = 0.08;
    sky.mirror_below = true;
    col(0x1bc, &mut sky.haze_color);
    col(0x1d0, &mut sky.fog_color);
    col(0x118, &mut sky.cumulus.color);
    col(0x124, &mut sky.stratus.color);
    col(0x1a8, &mut sky.ambient_color);
    // the ambient light at full strength, as stored at 0x1b4 (always 1 in the files seen)
    sky.ambient_intensity = num(b, 0x1b4, 0.0..=4.0).unwrap_or(1.0);
    // Bryce 3D clouds are painted on the sky and throw no shadows
    sky.cloud_shadows = false;
    sky.cumulus.enabled = flags & 0x20 != 0;
    sky.stratus.enabled = flags & 0x40 != 0;
    sky.stars = flags & 0x8000 != 0;
    if let Some(level) = num(b, 0x110, 0.1..=1e4) {
        sky.cumulus.height = level * UNIT;
        sky.stratus.height = level * UNIT * 2.0;
    }
    if let (Some(cover), Some(amp), Some(freq)) = (num(b, 0x140, -10.0..=10.0), num(b, 0x148, -10.0..=10.0), num(b, 0x150, 1e-4..=100.0)) {
        // our density is cover + (2 v - 1) amplitude over a noise v that mostly stays between
        // 0.2 and 0.8: Bryce's 0.5 is a sky about two fifths covered, 1.4 an overcast one
        sky.cover = (amp * CLOUD_AMPLITUDE).abs().max(1.0) * CLOUD_COVER * (cover - 0.606);
        sky.amplitude = amp * CLOUD_AMPLITUDE;
        sky.frequency = freq * CLOUD_FREQUENCY;
    }
    if let (Some(x), Some(z)) = (num(b, 0x130, -1e6..=1e6), num(b, 0x138, -1e6..=1e6)) {
        sky.cloud_offset = (x * UNIT, z * UNIT);
    }
    // stored as how light the shadows are: 0.1 for Bryce's usual dark shadows
    if let Some(s) = num(b, 0x1a0, 0.0..=1.0) {
        sky.shadow_intensity = 1.0 - s;
    }
    // Bryce's haze runs to about 4, ours to 1
    if let Some(h) = num(b, 0x1c8, 0.0..=100.0) {
        sky.haze = h / (4.0 + h);
        // Our haze thickens along a sky ray with the height of the clouds; Bryce keeps it to
        // a band at the horizon however high they are (about a third of the way to white
        // overhead at its strongest). The haze distance is set to give that.
        sky.haze_scale = sky.haze_scale.max(3.125 * sky.cumulus.height * (1.0 - sky.haze));
    }
    if let (Some(amount), Some(thick)) = (num(b, 0x1e4, 0.0..=100.0), num(b, 0x1dc, 0.0..=1e4)) {
        sky.fog_amount = if thick > 0.0 { amount.min(1.0) } else { 0.0 };
        sky.fog_height = (thick * UNIT).max(0.1);
    }
    // The moon (0x2a8 phase in degrees, 0 full; 0x2b0 how bright its dark side is; 0x2b8 the
    // tilt of its lit side; 0x2c0 how hard the line between light and dark is). It stands
    // opposite the sun, so it is only ever seen at night, where the sun has become it; with
    // the moon switched off Bryce shows no disc there. The phase is read as an astronomer's
    // phase angle: the night scenes made with a moon to be seen use 8 to 19 and 330 to 339,
    // nearly full, and 220 (a crescent) looks to be the setting new skies start with.
    if night {
        if flags & 0x20000 != 0 {
            sky.moon = true;
            if let Some(p) = num(b, 0x2a8, -1e4..=1e4) {
                sky.moon_phase = p.rem_euclid(360.0);
            }
            if let Some(t) = num(b, 0x2b8, -1e4..=1e4) {
                sky.moon_tilt = t;
            }
            if let Some(e) = num(b, 0x2b0, 0.0..=1.0) {
                sky.moon_earthshine = e;
            }
            if let Some(h) = num(b, 0x2c0, 0.0..=1.0) {
                sky.moon_softness = 1.0 - h;
            }
        } else {
            sky.sun_visible = false;
        }
    }
    // the sky dome colour is a soft light from above on everything: ours of that kind takes
    // the sky's own colours, so Bryce's goes into the ambient light instead
    sky.sky_light = false;
    if let Some(dome) = rgb32(b, 0x188) {
        sky.ambient_color = (sky.ambient_color + dome * 0.5).min(Vec3::ONE);
    }
    notes
}

/// How far a light of intensity 1 carries at full strength, in Bryce units (set so that a
/// scene lit by two lamps comes out as bright as in its Bryce render).
const LIGHT_REACH: f64 = 0.7;

/// Cloud cover, amplitude and frequency as Bryce has them, in terms of ours.
const CLOUD_COVER: f64 = 0.756;
const CLOUD_AMPLITUDE: f64 = 3.0;
const CLOUD_FREQUENCY: f64 = 0.008;

/// The scene's sky and sun.
fn sky_from(c: &Container, scene: &mut Scene, notes: &mut Vec<String>) {
    let sky = c.of_type("C3dBaseSky").first().and_then(|r| c.entry(r.data as usize));
    let sun = c.of_type("C3dSunLight").first().and_then(|r| c.entry(r.data as usize));
    notes.extend(read_sky(sky.as_deref(), sun.as_deref(), &mut scene.sky));
}

/// Bounding box of placed objects (finite ones only).
fn bounds(objs: &[Object]) -> Option<(Vec3, Vec3)> {
    let mut mn = Vec3::splat(f64::INFINITY);
    let mut mx = Vec3::splat(f64::NEG_INFINITY);
    let mut any = false;
    for o in objs {
        if o.light.is_some() || matches!(o.shape, Shape::Plane) {
            continue;
        }
        // corners of the unit box the object matrix (rotation * size) maps to the world
        let (lo, hi) = match o.shape {
            Shape::Terrain(_) => (v3(-0.5, 0.0, -0.5), v3(0.5, 1.0, 0.5)),
            _ => (Vec3::splat(-0.5), Vec3::splat(0.5)),
        };
        let m = o.transform.matrix();
        for k in 0..8 {
            let c = v3(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z });
            let w = m.mul_vec(c) + o.transform.position;
            mn = mn.min(w);
            mx = mx.max(w);
            any = true;
        }
    }
    any.then_some((mn, mx))
}

fn shift_scale(objs: &mut [Object], offset: Vec3, k: f64) {
    for o in objs {
        o.transform.position = (o.transform.position + offset) * k;
        if !matches!(o.shape, Shape::Plane) {
            o.transform.scale = o.transform.scale * k;
        }
    }
}
/// The record of the camera the scene is seen through. A file can hold two cameras named
/// "perspective"; flag 0x20000000 (at 0x10c) marks the one in use.
fn scene_camera(c: &Container) -> Option<&Resource> {
    let all = || c.of_type("C3dBaseCamera").iter().filter(|r| r.name == "perspective");
    all().find(|r| c.entry(r.data as usize).is_some_and(|b| le32(&b, 0x10c) & 0x2000_0000 != 0)).or_else(|| all().next())
}


/// The scene's camera: the camera record named "perspective" (the others are the top / front
/// / ... views and the director's view). `parent` is the transform of what it rides on (a
/// motion path), `aspect` the picture's width over its height.
fn camera_from(c: &Container, parent: &Affine, aspect: f64) -> Option<Camera> {
    let r = scene_camera(c)?;
    camera_record(&c.entry(r.data as usize)?, parent, aspect)
}

/// A camera record. Its position is the translation of the transform at 0x17c (at 0x1c4);
/// pitch, yaw and bank are at 0x284, 0x28c and 0x294 and the field of view at 0x2d4, all in
/// radians; the 2D pan is at 0x2ec / 0x2f4 and the 2D zoom at 0x2fc / 0x304. None when the
/// record is damaged.
///
/// Three things are measured Bryce's way (found by laying our picture over Bryce's own):
/// the field of view spans the picture's diagonal, the angle across the width being its
/// share of it (48 of 60 degrees at 4 : 3); the zoom is how much of the scene the picture
/// takes in, the inverse of ours; the pan is in picture widths and heights after zooming,
/// counted downward.
fn camera_record(b: &[u8], parent: &Affine, aspect: f64) -> Option<Camera> {
    if b.len() < 0x30c {
        return None;
    }
    let a = Affine::read(b, 0x17c);
    let ang = v3(lef64(b, 0x284), lef64(b, 0x28c), lef64(b, 0x294));
    let fov = lef64(b, 0x2d4).to_degrees();
    let sane = |x: f64| x.is_finite() && x.abs() < 1e6;
    if !(sane(ang.x) && sane(ang.y) && sane(ang.z)) || !(1.0..=179.0).contains(&fov) || a.rows[2].length() < 1e-6 {
        return None;
    }
    let a = a.then(parent);
    let mut cam = Camera::default();
    cam.position = a.t * UNIT;
    cam.rotation = v3(ang.x.to_degrees(), ang.y.to_degrees(), ang.z.to_degrees());
    // the stored angles should point the way the stored matrix does; if not, aim by the matrix
    let fwd = a.rows[2].normalized();
    if (cam.forward() - fwd).length() > 0.02 {
        cam.look_at(cam.position + fwd);
    }
    let aspect = if aspect.is_finite() && aspect > 0.01 { aspect } else { 4.0 / 3.0 };
    cam.fov = (fov * aspect / aspect.hypot(1.0)).clamp(1.0, 179.0);
    let zoom = (lef64(b, 0x2fc), lef64(b, 0x304));
    let zoom = if sane(zoom.0) && sane(zoom.1) && zoom.0 > 0.01 && zoom.1 > 0.01 { zoom } else { (1.0, 1.0) };
    cam.zoom = (1.0 / zoom.0, 1.0 / zoom.1);
    let pan = (lef64(b, 0x2ec), lef64(b, 0x2f4));
    if sane(pan.0) && sane(pan.1) {
        cam.pan = (pan.0 * zoom.0, -pan.1 * zoom.1);
    }
    Some(cam)
}

fn frame_camera(scene: &mut Scene) {
    if let Some((mn, mx)) = bounds(&scene.objects) {
        let centre = (mn + mx) * 0.5;
        let size = (mx - mn).length().max(1.0);
        let mut cam = Camera::default();
        cam.position = centre + v3(0.0, size * 0.35, -size * 1.1);
        cam.look_at(centre);
        scene.camera = cam;
    }
}

/// Import a Bryce scene file (.br3 / .brc) or object preset library (.obp).
/// Returns the scene and a list of notes about what could not be carried over.
pub fn import_scene(path: &Path) -> Result<(Scene, Vec<String>), String> {
    let c = Container::open(path)?;
    let roots = c.of_type("C3dRootObjList");
    if roots.is_empty() {
        return Err("this file holds no objects (it may be a material, sky or texture library)".into());
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let is_scene = ext == "br3" || ext == "brc" || roots.len() == 1;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut imp = Importer { c: &c, notes: Vec::new(), objects: Vec::new(), next_group: 0, materials: HashMap::new(), material_keys: HashMap::new(), camera_parent: None, camera_node: None, nodes: Vec::new(), placed: Vec::new(), parent_node: None, last_node: 0, linked: false };
    let mut scene = presets::default_scene();
    scene.objects.clear();
    // a plain daytime sky under whatever the file sets (not the opening scene's synthwave)
    scene.sky = super::sky::Sky::default();
    scene.animation = Default::default();

    if is_scene {
        for r in roots {
            if let Some(b) = c.entry(r.data as usize) {
                imp.list(&b, Affine::IDENTITY, 0, 0);
            }
        }
        let mut objs = std::mem::take(&mut imp.objects);
        shift_scale(&mut objs, Vec3::ZERO, UNIT);
        scene.objects = objs;
        let aspect = c.of_type("brycedocset").first().and_then(|r| c.entry(r.aux as usize)).map_or(4.0 / 3.0, |b| be32(&b, 0) as f64 / (be32(&b, 4) as f64).max(1.0));
        match camera_from(&c, &imp.camera_parent.unwrap_or(Affine::IDENTITY), aspect) {
            Some(cam) => scene.camera = cam,
            None => {
                if !c.of_type("C3dBaseCamera").is_empty() {
                    imp.note("the scene's camera could not be read; the view was framed on the objects".into());
                }
                frame_camera(&mut scene);
            }
        }
        // the motion: keys for the objects that move, or hang from something that does,
        // and for the camera
        let mut end = imp.bake_animation(&mut scene.objects);
        let keys = imp.camera_animation(&mut scene.camera, aspect);
        // the camera's flat pan over time (Cam_ePanX and Cam_ePanY, named at 0x318 and 0x31c) is
        // not carried over: our camera keys hold no pan
        if let Some(b) = scene_camera(&c).and_then(|r| c.entry(r.data as usize)).filter(|b| b.len() >= 0x320) {
            if [("Cam_ePanX", 0x318), ("Cam_ePanY", 0x31c)].iter().any(|&(n, o)| moves(&read_track(&c, n, le32(&b, o), 1))) {
                imp.note("the camera's flat pan changes over time; it keeps the pan it has when the scene opens".into());
            }
        }
        if let (true, Some(last)) = (keys.len() > 1, keys.last()) {
            end = end.max(last.time);
            scene.animation.camera = keys;
        }
        if end > 0.0 {
            scene.animation.length = end;
            scene.animation.fps = 15.0;
        }
    } else {
        // preset library: each preset scaled to about 10 units, laid out on a grid
        let desc = c.of_type("objpresetdesc");
        let mut groups: Vec<Vec<Object>> = Vec::new();
        for r in roots {
            let Some(b) = c.entry(r.data as usize) else { continue };
            let start = imp.objects.len();
            imp.list(&b, Affine::IDENTITY, 0, 0);
            let mut objs: Vec<Object> = imp.objects.drain(start..).collect();
            if objs.is_empty() {
                continue;
            }
            let label = desc.iter().find(|d| d.uid == r.uid).and_then(|d| c.entry(d.data as usize)).map(|d| cstr(&d, 0, 64)).unwrap_or_default();
            let Some((mn, mx)) = bounds(&objs) else { continue };
            let size = (mx - mn).max_comp().max(1e-6);
            let k = 10.0 / size;
            let centre = (mn + mx) * 0.5;
            shift_scale(&mut objs, v3(-centre.x, -mn.y, -centre.z), k);
            if !label.is_empty() {
                for (i, o) in objs.iter_mut().enumerate() {
                    o.name = if o.name.is_empty() || objs_len_one(o) { format!("{label} {}", i + 1) } else { format!("{label}: {}", o.name) };
                }
            }
            groups.push(objs);
        }
        let cols = (groups.len() as f64).sqrt().ceil().max(1.0) as usize;
        let rows = groups.len().div_ceil(cols).max(1);
        let pitch = 14.0;
        let mut placed = Vec::new();
        for (i, mut g) in groups.into_iter().enumerate() {
            let cx = (i % cols) as f64 * pitch - (cols - 1) as f64 * pitch * 0.5;
            let cz = (i / cols) as f64 * pitch - (rows - 1) as f64 * pitch * 0.5;
            for o in &mut g {
                o.transform.position.x += cx;
                o.transform.position.z += cz;
            }
            placed.extend(g);
        }
        placed.insert(0, Object::new("Ground", Shape::Plane).with_material(presets::material("Plain white")));
        scene.objects = placed;
        frame_camera(&mut scene);
    }
    let mut notes = std::mem::take(&mut imp.notes);
    if is_scene {
        sky_from(&c, &mut scene, &mut notes);
    }
    // keep clouds above the camera and haze proportionate to the imported scene
    let cam_y = scene.camera.position.y;
    scene.sky.cumulus.height = scene.sky.cumulus.height.max(cam_y + 80.0);
    scene.sky.stratus.height = scene.sky.stratus.height.max(scene.sky.cumulus.height * 2.0);
    if let Some((mn, mx)) = bounds(&scene.objects) {
        scene.sky.haze_scale = scene.sky.haze_scale.max((mx - mn).length() * 3.0);
    }
    // the sky over time
    if is_scene {
        let moving = !scene.animation.camera.is_empty() || scene.objects.iter().any(|o| !o.keys.is_empty());
        let lights = scene.objects.iter().flat_map(|o| o.tracks.iter()).filter_map(|t| t.keys.last()).map(|k| k.time).fold(0.0, f64::max);
        let end = sky_animation(&c, &mut scene).max(lights);
        if end > 0.0 {
            scene.animation.length = if moving { scene.animation.length.max(end) } else { end };
            scene.animation.fps = 15.0;
        }
        if let Some((speed, direction)) = c.of_type("C3dBaseSky").first().and_then(|r| c.entry(r.data as usize)).and_then(|b| wind(&b)) {
            scene.animation.wind = speed;
            scene.animation.wind_direction = direction;
        }
    }
    if std::env::var("VF_IMPORT_DEBUG").is_ok() {
        for o in &scene.objects {
            eprintln!("{:<28} {:<9} pos {:>8.2} {:>8.2} {:>8.2}  rot {:>7.1} {:>7.1} {:>7.1}  size {:>7.2} {:>7.2} {:>7.2}  {:?} g{}", o.name, o.shape.label(), o.transform.position.x, o.transform.position.y, o.transform.position.z, o.transform.rotation.x, o.transform.rotation.y, o.transform.rotation.z, o.transform.scale.x, o.transform.scale.y, o.transform.scale.z, o.boolean, o.group);
        }
        eprintln!("camera {:?} rot {:?}", scene.camera.position, scene.camera.rotation);
    }
    if scene.objects.is_empty() {
        notes.push("the scene holds no objects".into());
    }
    BIG_RECORDS.with(|b| b.set(false));
    Ok((scene, notes))
}

/// The picture size a scene file was set up for (its document settings: width and height
/// lead the record kept beside "brycedocset"), when it is a sensible one.
pub fn document_size(path: &Path) -> Option<(u32, u32)> {
    let c = Container::open(path).ok()?;
    let r = c.of_type("brycedocset").first()?;
    let b = c.entry(r.aux as usize)?;
    let (w, h) = (be32(&b, 0), be32(&b, 4));
    ((16..=8192).contains(&w) && (16..=8192).contains(&h)).then_some((w, h))
}

fn objs_len_one(o: &Object) -> bool {
    o.name.is_empty()
}

/// The record types a file holds, with how many of each (development aid: --import-survey).
pub fn record_types(path: &Path) -> Result<Vec<(String, usize)>, String> {
    Ok(Container::open(path)?.types.iter().map(|(n, r)| (n.clone(), r.len())).collect())
}


/// Every record of one type, raw, in record byte order (development aid: --import-dump).
pub fn raw_records(path: &Path, type_name: &str) -> Result<Vec<(u32, String, Vec<u8>, bool)>, String> {
    let c = Container::open(path)?;
    let big = detect_order(&c);
    Ok(c.of_type(type_name).iter().filter_map(|r| c.entry(r.data as usize).map(|b| (r.uid, if r.name.is_empty() { preset_name(&c, r.uid, "") } else { r.name.clone() }, b, big))).collect())
}


/// Every directory entry of a file: its size, whether a registered record points at it, and
/// its first bytes (development aid: --import-entries).
pub fn entries(path: &Path) -> Result<Vec<(usize, usize, String, Vec<u8>)>, String> {
    let c = Container::open(path)?;
    let mut owner: HashMap<u32, String> = HashMap::new();
    for (name, res) in &c.types {
        for r in res {
            owner.insert(r.data, format!("{name} data '{}'", r.name));
            if r.aux != 0 {
                owner.entry(r.aux).or_insert(format!("{name} aux '{}'", r.name));
            }
        }
    }
    Ok((0..c.entries())
        .map(|i| {
            let size = be32(&c.dir, i * 12 + 4) as usize;
            let head = c.entry(i).map(|b| b[..b.len().min(48)].to_vec()).unwrap_or_default();
            (i, size, format!("f{:08x} o{:08x} {}", be32(&c.dir, i * 12), be32(&c.dir, i * 12 + 8), owner.get(&(i as u32)).cloned().unwrap_or_default()), head)
        })
        .collect())
}


/// Every picture record of one type, with its name (development aid: --import-pictures).
pub fn pictures(path: &Path, type_name: &str) -> Result<Vec<(String, image::RgbaImage)>, String> {
    let c = Container::open(path)?;
    Ok(c.of_type(type_name).iter().filter_map(|r| c.picture_of(type_name, r.uid).map(|p| (preset_name(&c, r.uid, &r.name), p))).collect())
}

/// Every material of a file, channel by channel: the flat colour or amount and the texture
/// or picture that drives it (development aid: --import-materials).
pub fn describe_materials(path: &Path) -> Result<String, String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut users: HashMap<u32, Vec<String>> = HashMap::new();
    for (tn, res) in &c.types {
        if !tn.starts_with("C3d") || tn == "C3dBaseMaterial" || tn == "C3dTexture" {
            continue;
        }
        for r in res {
            if let Some(b) = c.entry(r.data as usize) {
                if b.len() >= 0x11c {
                    users.entry(le32(&b, 0x118)).or_default().push(if r.name.is_empty() { tn.clone() } else { r.name.clone() });
                }
            }
        }
    }
    let tex_name = |at: &[u8]| -> String {
        let (a, b2) = (u32::from_be_bytes([at[0], at[1], at[2], at[3]]), u32::from_le_bytes([at[0], at[1], at[2], at[3]]));
        for t in ["C3dTexture", "CPictTexture"] {
            if let Some(r) = c.of_type(t).iter().find(|r| r.uid == a || r.uid == b2) {
                let n = c.entry(r.data as usize).map(|b| cstr(&b, 8, 32)).unwrap_or_default();
                return format!("{}:{}", if t == "C3dTexture" { "tex" } else { "pic" }, if r.name.is_empty() { n } else { r.name.clone() });
            }
        }
        "?".into()
    };
    let mut s = String::new();
    for r in c.of_type("C3dBaseMaterial") {
        let Some(b) = c.entry(r.data as usize) else { continue };
        if b.len() < 0x388 {
            continue;
        }
        let used: Vec<String> = users.get(&r.uid).cloned().unwrap_or_default();
        s.push_str(&format!("material {:08x} '{}' flags {:08x} len {} used by {} [{}]\n", r.uid, r.name, le32(&b, 0x10c), b.len(), used.len(), used.iter().take(4).cloned().collect::<Vec<_>>().join(", ")));
        let refs = |o: usize| -> String {
            (0..3).filter_map(|j| {
                let p = o + 8 * j;
                let t = tag(&b, p);
                (!t.is_empty() && t != "\0\0\0\0").then(|| format!("{t}>{}", tex_name(&b[p + 4..p + 8])))
            }).collect::<Vec<_>>().join(" ")
        };
        for (k, n) in ["diffuse", "ambient", "specular", "transp", "volume"].iter().enumerate() {
            let o = 0x110 + 0x38 * k;
            let words: Vec<String> = (0..14).map(|i| format!("{:x}", le32(&b, o + 4 * i))).collect();
            s.push_str(&format!("  colour {n:9} {:.3} {:.3} {:.3}  {}   raw {}\n", lef32(&b, o + 0x1c), lef32(&b, o + 0x20), lef32(&b, o + 0x24), refs(o), words.join(" ")));
        }
        for (k, n) in ["diffuse", "ambient", "specular", "transp", "reflect", "bump", "metal", "k7", "k8"].iter().enumerate() {
            let o = 0x220 + 0x28 * k;
            let words: Vec<String> = (0..10).map(|i| format!("{:x}", le32(&b, o + 4 * i))).collect();
            s.push_str(&format!("  amount {n:9} {:.3}  {}   raw {}\n", lef32(&b, o + 0x24), refs(o + 8), words.join(" ")));
        }
        let tail: Vec<String> = (0..((b.len() - 0x388) / 4).min(24)).map(|i| format!("{:x}", le32(&b, 0x388 + 4 * i))).collect();
        s.push_str(&format!("  ior {:.3} at 0x374; 0x378.. {:x} {:x} {:x} {:x}; tail {}\n", lef32(&b, 0x374), le32(&b, 0x378), le32(&b, 0x37c), le32(&b, 0x380), le32(&b, 0x384), tail.join(" ")));
    }
    BIG_RECORDS.with(|b| b.set(false));
    Ok(s)
}
/// Human-readable dump of a file's container and records (development aid: --import-test).
pub fn describe(path: &Path) -> String {
    let c = match Container::open(path) {
        Ok(c) => c,
        Err(e) => return format!("{}: {e}", path.display()),
    };
    let mut s = format!("{}: CCmF container, {} bytes, {} directory entries\n", path.display(), c.bytes.len(), c.entries());
    for (name, res) in &c.types {
        let named: Vec<&str> = res.iter().filter(|r| !r.name.is_empty()).take(6).map(|r| r.name.as_str()).collect();
        s.push_str(&format!("  {name}: {} resources{}\n", res.len(), if named.is_empty() { String::new() } else { format!(" ({})", named.join(", ")) }));
    }
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let desc = c.of_type("objpresetdesc");
    for r in c.of_type("C3dRootObjList") {
        let label = desc.iter().find(|d| d.uid == r.uid).and_then(|d| c.entry(d.data as usize)).map(|d| cstr(&d, 0, 64)).unwrap_or_default();
        if let Some(b) = c.entry(r.data as usize) {
            let n = le32(&b, 8) as usize;
            let tags: Vec<String> = (0..n.min(16)).map(|k| tag(&b, 12 + k * 16 + 4)).collect();
            s.push_str(&format!("  root list #{:08x} {label}: {n} top-level objects [{}]\n", r.uid, tags.join(" ")));
        }
    }
    BIG_RECORDS.with(|b| b.set(false));
    s
}

// ---------- preset libraries for the asset library ----------

/// One object preset from an .obp library: its objects, scaled to about 10 units, centred on
/// x/z and resting on y = 0.
pub struct ObjectPreset {
    pub name: String,
    pub objects: Vec<Object>,
}

/// Name of a preset from its description record (CPresetDescr / objpresetdesc / txtpresetdesc,
/// linked by uid; the name is the leading text).
fn preset_name(c: &Container, uid: u32, fallback: &str) -> String {
    for t in ["CPresetDescr", "objpresetdesc", "txtpresetdesc", "matpresetdesc", "skypresetdesc"] {
        if let Some(d) = c.of_type(t).iter().find(|d| d.uid == uid).and_then(|d| c.entry(d.data as usize)) {
            let n = cstr(&d, 0, 64);
            if !n.trim().is_empty() {
                return n.trim().to_string();
            }
        }
    }
    fallback.to_string()
}

/// Every object preset in an .obp library.
pub fn read_object_library(path: &Path) -> Result<(Vec<ObjectPreset>, Vec<String>), String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut imp = Importer { c: &c, notes: Vec::new(), objects: Vec::new(), next_group: 0, materials: HashMap::new(), material_keys: HashMap::new(), camera_parent: None, camera_node: None, nodes: Vec::new(), placed: Vec::new(), parent_node: None, last_node: 0, linked: false };
    let mut out = Vec::new();
    for (k, r) in c.of_type("C3dRootObjList").iter().enumerate() {
        let Some(b) = c.entry(r.data as usize) else { continue };
        let start = imp.objects.len();
        imp.list(&b, Affine::IDENTITY, 0, 0);
        let mut objs: Vec<Object> = imp.objects.drain(start..).collect();
        objs.retain(|o| !matches!(o.shape, Shape::Plane));
        if objs.is_empty() {
            continue;
        }
        let Some((mn, mx)) = bounds(&objs) else { continue };
        let size = (mx - mn).max_comp().max(1e-6);
        let centre = (mn + mx) * 0.5;
        shift_scale(&mut objs, v3(-centre.x, -mn.y, -centre.z), 10.0 / size);
        let name = preset_name(&c, r.uid, &format!("Preset {}", k + 1));
        out.push(ObjectPreset { name, objects: objs });
    }
    BIG_RECORDS.with(|b| b.set(false));
    Ok((out, imp.notes))
}

/// Every material in a .mat library, with its preset name.
pub fn read_material_library(path: &Path) -> Result<(Vec<(String, Material)>, Vec<String>), String> {
    let c = Container::open(path)?;
    // material libraries have no object lists to detect the byte order from: try both and keep
    // the reading whose colours and values look sane
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let sane = |m: &Material| {
        let ok = |x: f64| x.is_finite() && (0.0..=1.0).contains(&x);
        ok(m.diffuse) && ok(m.ambient) && ok(m.diffuse_color.x) && ok(m.diffuse_color.y) && ok(m.diffuse_color.z)
    };
    for (k, r) in c.of_type("C3dBaseMaterial").iter().enumerate() {
        let Some(b) = c.entry(r.data as usize) else { continue };
        let mut n1 = Vec::new();
        BIG_RECORDS.with(|x| x.set(false));
        let textures = |uid: u32| c.find("C3dTexture", uid).and_then(|t| super::bryce_texture::translate(&t, "").map(|mut x| {
                    super::bryce_texture::place(&mut x.0, &t);
                    x.0
                }));
        let pictures = |uid: u32, mask: bool| c.picture_file(uid, mask);
        let little = read_material(&b, &mut n1, &textures, &pictures);
        BIG_RECORDS.with(|x| x.set(true));
        let mut n2 = Vec::new();
        let bigm = read_material(&b, &mut n2, &textures, &pictures);
        BIG_RECORDS.with(|x| x.set(false));
        let raw_ok = |b: &[u8], big: bool| {
            let f = |o: usize| {
                let s = &b[o..o + 4];
                let a = [s[0], s[1], s[2], s[3]];
                f32::from_bits(if big { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) })
            };
            b.len() >= 0x388 && (0..5).all(|k| (0..3).all(|i| {
                let v = f(0x110 + 0x38 * k + 0x1c + i * 4);
                v.is_finite() && (-0.01..=1.01).contains(&v)
            }))
        };
        let (m, nn) = if raw_ok(&b, false) || !raw_ok(&b, true) { (little, n1) } else { (bigm, n2) };
        if !sane(&m) {
            continue;
        }
        for n in nn {
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        out.push((preset_name(&c, r.uid, &format!("Material {}", k + 1)), m));
    }
    Ok((out, notes))
}

/// Every sky in a .bsk library. Only the sun direction is carried over; the rest of each sky
/// keeps our default settings for now.
pub fn read_sky_library(path: &Path) -> Result<(Vec<(String, super::sky::Sky)>, Vec<String>), String> {
    let c = Container::open(path)?;
    let mut out = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for (k, r) in c.of_type("C3dBaseSky").iter().enumerate() {
        let mut sky = super::sky::Sky::default();
        let sun = c.of_type("C3dSunLight").iter().find(|s| s.uid == r.uid).or_else(|| c.of_type("C3dSunLight").get(k)).and_then(|s| c.entry(s.data as usize));
        // the record byte order is the one in which the sun's direction is a unit vector
        let big = sun.as_deref().is_some_and(|b| {
            let len = |big: bool| {
                BIG_RECORDS.with(|x| x.set(big));
                v3(lef64(b, 0x35c), lef64(b, 0x364), lef64(b, 0x36c)).length()
            };
            !(0.9..1.1).contains(&len(false)) && (0.9..1.1).contains(&len(true))
        });
        BIG_RECORDS.with(|x| x.set(big));
        let name = preset_name(&c, r.uid, &format!("Sky {}", k + 1));
        for n in read_sky(c.entry(r.data as usize).as_deref(), sun.as_deref(), &mut sky) {
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        BIG_RECORDS.with(|x| x.set(false));
        out.push((name, sky));
    }
    Ok((out, notes))
}

/// A procedural texture from a .brt library: its name, and the recipe translated into our
/// texture with what it drives (None when the recipe can't be read).
pub struct BryceTexture {
    pub name: String,
    pub texture: Option<(super::texture::Texture, super::bryce_texture::Drives)>,
}

/// Size of the swatches stored with Bryce textures.
#[cfg(test)]
const SWATCH: usize = 96;

/// Decode a stored swatch: "rle2", a 64-byte header, then run-length data (a byte n below
/// 0x80 repeats the next byte n times; 0x80 + n is followed by n bytes as they are) making
/// four 96 x 96 planes: unused, red, then green and blue each as its difference from red
/// (wrapping around). Only used to study the recipes.
#[cfg(test)]
pub fn decode_swatch(b: &[u8]) -> Option<image::RgbImage> {
    if !b.starts_with(b"rle2") {
        return None;
    }
    let need = SWATCH * SWATCH * 4;
    let mut d = Vec::with_capacity(need);
    let mut i = 0x40;
    while i < b.len() && d.len() < need {
        let c = b[i] as usize;
        if c < 0x80 {
            d.extend(std::iter::repeat_n(*b.get(i + 1)?, c));
            i += 2;
        } else {
            let n = c - 0x80;
            d.extend_from_slice(b.get(i + 1..i + 1 + n)?);
            i += 1 + n;
        }
    }
    if d.len() < need {
        return None;
    }
    let p = SWATCH * SWATCH;
    Some(image::RgbImage::from_fn(SWATCH as u32, SWATCH as u32, |x, y| {
        let k = y as usize * SWATCH + x as usize;
        // green and blue are stored as their difference from red, wrapping around
        let r = d[p + k];
        image::Rgb([r, r.wrapping_add(d[2 * p + k]), r.wrapping_add(d[3 * p + k])])
    }))
}

/// The procedural textures in a .brt library, translated.
pub fn read_textures(path: &Path) -> Result<Vec<BryceTexture>, String> {
    let c = Container::open(path)?;
    Ok(c.of_type("C3dTexture")
        .iter()
        .enumerate()
        .map(|(k, r)| {
            let n = preset_name(&c, r.uid, "");
            let name = if !n.is_empty() {
                n
            } else if r.name.is_empty() {
                format!("Texture {}", k + 1)
            } else {
                r.name.clone()
            };
            let texture = c.entry(r.data as usize).and_then(|b| super::bryce_texture::translate(&b, &name));
            BryceTexture { name, texture }
        })
        .collect())
}

#[cfg(test)]
mod trimesh_tests {
    use super::*;

    /// A one-triangle mesh record laid out like the files: counts at 0x284, data from 0x35c.
    fn record(face_normal: Vec3) -> Vec<u8> {
        let mut r = vec![0u8; 0x35c];
        let put32 = |r: &mut Vec<u8>, o: usize, v: u32| r[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put32(&mut r, 0x280, 2);
        for (o, n) in [(0x284, 3), (0x288, 3), (0x28c, 1), (0x290, 3)] {
            put32(&mut r, o, n);
        }
        let f64s = |r: &mut Vec<u8>, v: &[f64]| v.iter().for_each(|x| r.extend_from_slice(&x.to_le_bytes()));
        f64s(&mut r, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0]); // vertices
        f64s(&mut r, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]); // normals
        for uv in [0.0f32, 0.0, 1.0, 0.0, 0.0, 1.0] {
            r.extend_from_slice(&uv.to_le_bytes());
        }
        for i in [0u32, 1, 2, 0, 1, 2, 0, 1, 2] {
            r.extend_from_slice(&i.to_le_bytes());
        }
        f64s(&mut r, &[face_normal.x, face_normal.y, face_normal.z, 0.0]);
        r.extend_from_slice(&0u32.to_le_bytes());
        r.extend_from_slice(&3u32.to_le_bytes());
        r
    }

    fn read(r: &[u8]) -> Option<(super::super::mesh::Mesh, Vec3, Vec3)> {
        let c = Container { bytes: Vec::new(), dir: Vec::new(), types: Vec::new() };
        let mut imp = Importer { c: &c, notes: Vec::new(), objects: Vec::new(), next_group: 0, materials: HashMap::new(), material_keys: HashMap::new(), camera_parent: None, camera_node: None, nodes: Vec::new(), placed: Vec::new(), parent_node: None, last_node: 0, linked: false };
        imp.trimesh(r)
    }

    #[test]
    fn reads_a_triangle() {
        let (m, centre, size) = read(&record(Vec3::Z)).unwrap();
        assert_eq!((m.positions.len(), m.normals.len(), m.uvs.len(), m.tris.len()), (3, 3, 3, 1));
        assert!((centre - v3(0.5, 1.0, 0.0)).length() < 1e-9);
        assert!((size.x - 1.0).abs() < 1e-6 && (size.y - 2.0).abs() < 1e-6);
        assert_eq!(m.tris[0].v, [0, 1, 2]);
        assert_eq!(m.uvs[2], [0.0, 1.0]);
    }

    #[test]
    fn faces_turn_toward_their_stored_normal() {
        let (m, _, _) = read(&record(-Vec3::Z)).unwrap();
        assert_eq!(m.tris[0].v, [0, 2, 1]);
        assert_eq!(m.tris[0].t, [0, 2, 1]);
    }

    #[test]
    fn short_records_are_refused() {
        let r = record(Vec3::Z);
        assert!(read(&r[..r.len() - 4]).is_none());
    }
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    /// A camera record: transform rows at 0x17c, position at 0x1c4, angles at 0x284..,
    /// field of view at 0x2d4, 2D zoom at 0x2fc / 0x304.
    fn record(pos: Vec3, pitch_deg: f64, fov_deg: f64) -> Vec<u8> {
        let mut b = vec![0u8; 0x328];
        let put = |b: &mut Vec<u8>, o: usize, v: f64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
        let p = pitch_deg.to_radians();
        let rows = [Vec3::X, v3(0.0, p.cos(), p.sin()), v3(0.0, -p.sin(), p.cos())];
        for (k, r) in rows.iter().enumerate() {
            put(&mut b, 0x17c + k * 24, r.x);
            put(&mut b, 0x17c + k * 24 + 8, r.y);
            put(&mut b, 0x17c + k * 24 + 16, r.z);
        }
        put(&mut b, 0x1c4, pos.x);
        put(&mut b, 0x1cc, pos.y);
        put(&mut b, 0x1d4, pos.z);
        put(&mut b, 0x284, p);
        put(&mut b, 0x2d4, fov_deg.to_radians());
        put(&mut b, 0x2fc, 1.0);
        put(&mut b, 0x304, 1.0);
        b
    }

    #[test]
    fn reads_position_angles_and_field_of_view() {
        let cam = camera_record(&record(v3(-5.88, 16.01, -24.51), 37.1, 60.0), &Affine::IDENTITY, 4.0 / 3.0).unwrap();
        assert!((cam.position - v3(-58.8, 160.1, -245.1)).length() < 1e-9);
        assert!((cam.rotation.x - 37.1).abs() < 1e-9);
        // 60 degrees across the diagonal of a 4 : 3 picture is 48 across its width
        assert!((cam.fov - 48.0).abs() < 1e-9);
        // looking down, as the stored matrix says
        assert!((cam.forward() - v3(0.0, -37.1f64.to_radians().sin(), 37.1f64.to_radians().cos())).length() < 1e-6);
    }

    #[test]
    fn zoom_and_pan_are_turned_into_ours() {
        let mut b = record(v3(0.0, 1.0, 0.0), 0.0, 60.0);
        for (o, v) in [(0x2ec, 0.1f64), (0x2f4, -0.2), (0x2fc, 2.0), (0x304, 2.0)] {
            b[o..o + 8].copy_from_slice(&v.to_le_bytes());
        }
        let cam = camera_record(&b, &Affine::IDENTITY, 4.0 / 3.0).unwrap();
        // Bryce's zoom of 2 takes in twice as much; its pan counts downward, after zooming
        assert_eq!(cam.zoom, (0.5, 0.5));
        assert!((cam.pan.0 - 0.2).abs() < 1e-12 && (cam.pan.1 - 0.4).abs() < 1e-12);
        // riding on something: placed through its transform
        let parent = Affine { t: v3(3.0, 0.0, 0.0), ..Affine::IDENTITY };
        let cam = camera_record(&b, &parent, 4.0 / 3.0).unwrap();
        assert!((cam.position - v3(30.0, 10.0, 0.0)).length() < 1e-9);
    }

    #[test]
    fn damaged_records_are_refused() {
        assert!(camera_record(&record(Vec3::ZERO, 0.0, 0.0), &Affine::IDENTITY, 1.0).is_none());
        assert!(camera_record(&[0u8; 0x100], &Affine::IDENTITY, 1.0).is_none());
    }
}

#[cfg(test)]
mod swatch_tests {
    use super::*;

    #[test]
    fn a_swatch_decodes_into_its_colour_planes() {
        // plane 0 unused, then red 200, green 100, blue as 96 x 96 bytes of 50, written as
        // runs of at most 127 with one literal stretch in the blue plane
        let mut b = b"rle2".to_vec();
        b.resize(0x40, 0);
        let n = 96 * 96;
        let plane = |b: &mut Vec<u8>, v: u8, literal: bool| {
            let mut left = n;
            if literal {
                b.extend([0x80 + 3, v, v, v]);
                left -= 3;
            }
            while left > 0 {
                let k = left.min(127);
                b.extend([k as u8, v]);
                left -= k;
            }
        };
        plane(&mut b, 0, false);
        plane(&mut b, 200, false);
        plane(&mut b, 156, false); // green 100, as its difference from red
        plane(&mut b, 106, true); // blue 50, likewise
        let img = decode_swatch(&b).unwrap();
        assert_eq!(img.dimensions(), (96, 96));
        assert_eq!(img.get_pixel(0, 0).0, [200, 100, 50]);
        assert_eq!(img.get_pixel(95, 95).0, [200, 100, 50]);
        // cut short: no picture rather than a broken one
        assert!(decode_swatch(&b[..b.len() - 10]).is_none());
        assert!(decode_swatch(b"not a swatch").is_none());
    }
}

#[cfg(test)]
mod recipe_study {
    use super::*;

    /// Development aid: VF_BRT_OUT gets <lib>-<n>.bin (recipe) and <lib>-<n>.png (its swatch,
    /// paired by uid), for every stored .brt and .mat library, and list.tsv.
    #[test]
    #[ignore]
    fn recipe_dump() {
        let out = std::path::PathBuf::from(std::env::var("VF_BRT_OUT").unwrap());
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let dir = crate::library::library_dir().join("originals").join("Presets");
        let mut list = String::new();
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "brt" || x == "mat")).collect();
        files.sort();
        for p in files {
            let Ok(c) = Container::open(&p) else { continue };
            let lib: String = p.file_stem().unwrap().to_string_lossy().chars().filter(|c| c.is_alphanumeric()).collect();
            let sw = c.of_type("txtprevcimage");
            for (k, r) in c.of_type("C3dTexture").iter().enumerate() {
                let Some(b) = c.entry(r.data as usize) else { continue };
                std::fs::write(out.join(format!("{lib}-{k}.bin")), &b).unwrap();
                let has = sw.iter().find(|s| s.uid == r.uid).and_then(|s| c.entry(s.data as usize)).and_then(|s| decode_swatch(&s));
                if let Some(img) = &has {
                    img.save(out.join(format!("{lib}-{k}.png"))).unwrap();
                }
                list.push_str(&format!("{lib}-{k}\t{}\t{}\n", preset_name(&c, r.uid, &cstr(&b, 8, 32)), has.is_some()));
            }
        }
        std::fs::write(out.join("list.tsv"), list).unwrap();
    }
}

#[cfg(test)]
mod terrain_import {
    /// Development aid: height statistics of the terrains read from VF_OBP.
    #[test]
    #[ignore]
    fn terrain_import() {
        let p = crate::library::library_dir().join("originals").join("Presets").join(std::env::var("VF_OBP").unwrap());
        let (presets, _) = super::read_object_library(&p).unwrap();
        for pr in presets.iter().take(30) {
            for o in &pr.objects {
                if let super::Shape::Terrain(hf) = &o.shape {
                    let (mn, mx) = hf.h.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
                    let mean = hf.h.iter().sum::<f32>() / hf.h.len() as f32;
                    let zeros = hf.h.iter().filter(|&&v| v == 0.0).count();
                    println!("{:24} n {} min {mn:.4} max {mx:.4} mean {mean:.4} zeros {zeros} scale {:?}", pr.name, hf.n, o.transform.scale);
                    if let Ok(out) = std::env::var("VF_POST_OUT") {
                        let px: Vec<u8> = hf.h.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8).collect();
                        let safe: String = pr.name.chars().filter(|c| c.is_alphanumeric()).collect();
                        let _ = image::save_buffer(std::path::Path::new(&out).join(format!("hf_{safe}.png")), &px, hf.n as u32, hf.n as u32, image::ColorType::L8);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod material_animation_tests {
    use super::*;
    use crate::engine::track::Prop;

    /// Each animated setting's place in the record is the one the material reader reads it
    /// from: a value written there shows in our setting.
    #[test]
    fn channels_land_in_the_settings_read() {
        let mut probe = Object::new("", Shape::Sphere);
        let base = vec![0u8; 0x3d0];
        let read = |b: &[u8], probe: &mut Object, p: Prop| {
            probe.material = read_material(b, &mut Vec::new(), &|_| None, &|_, _| None);
            p.read(probe).unwrap().0
        };
        for &(name, at, n) in &MATERIAL_CHANNELS {
            let prop = match name {
                "Mat_eDiffuseC" => Prop::DiffuseColor,
                "Mat_eAmbientC" => Prop::AmbientColor,
                "Mat_eSpecularC" => Prop::SpecularColor,
                "Mat_eSpecExp" => Prop::SpecularHalo,
                "Mat_eTransC" => Prop::TransparentColor,
                "Mat_eDiffuse" => Prop::Diffusion,
                "Mat_eAmbient" => Prop::Ambience,
                "Mat_eSpecular" => Prop::Specularity,
                "Mat_eTrans" => Prop::Transparency,
                "Mat_eReflect" => Prop::Reflection,
                "Mat_eBump" => Prop::Bump,
                "Mat_eMetallic" => Prop::Metallicity,
                "Mat_eVolC" => Prop::VolumeColor,
                "Mat_eRefract" => Prop::Refraction,
                _ => unreachable!(),
            };
            let before = read(&base, &mut probe, prop);
            let mut b = base.clone();
            let v = if name == "Mat_eRefract" { 1.5f32 } else { 0.6 };
            for k in 0..n {
                b[at + 4 * k..at + 4 * k + 4].copy_from_slice(&v.to_le_bytes());
            }
            assert_ne!(read(&b, &mut probe, prop), before, "{name} at {at:#x}");
        }
    }
}

#[cfg(test)]
mod wind_tests {
    use super::*;

    /// Our clouds drift the way Bryce's offset grows: along (cos, sin) of its direction.
    #[test]
    fn wind_blows_the_clouds_the_way_bryce_carries_them() {
        let mut b = vec![0u8; 0x540];
        b[0x350..0x358].copy_from_slice(&0.5f64.to_le_bytes());
        b[0x348..0x350].copy_from_slice(&15.0f64.to_le_bytes());
        let (speed, dir) = wind(&b).unwrap();
        assert!((speed - 0.5 * WIND_STEPS * UNIT).abs() < 1e-9);
        // our offset changes by -(sin d, cos d) per unit of wind
        let d = dir.to_radians();
        assert!((-d.sin() - 15f64.to_radians().cos()).abs() < 1e-9);
        assert!((-d.cos() - 15f64.to_radians().sin()).abs() < 1e-9);
        // no wind, no drift
        b[0x350..0x358].copy_from_slice(&0.0f64.to_le_bytes());
        assert!(wind(&b).is_none());
    }
}

#[cfg(test)]
mod sky_tests {
    use super::*;
    use crate::engine::sky::{Sky, SkyMode};

    /// A sky record with the given flags, a sky colour, a white flat background, cloud level
    /// 10 and Bryce's usual shadows.
    fn sky_record(flags: u32) -> Vec<u8> {
        let mut b = vec![0u8; 0x540];
        b[0x10c..0x110].copy_from_slice(&flags.to_le_bytes());
        let col = |b: &mut Vec<u8>, o: usize, c: [f32; 3]| {
            for (k, v) in c.iter().enumerate() {
                b[o + 4 * k..o + 4 * k + 4].copy_from_slice(&v.to_le_bytes());
            }
        };
        let num = |b: &mut Vec<u8>, o: usize, v: f64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
        col(&mut b, 0x170, [0.25, 0.5, 0.75]);
        col(&mut b, 0x194, [1.0, 1.0, 1.0]);
        num(&mut b, 0x110, 10.0);
        num(&mut b, 0x140, 0.5);
        num(&mut b, 0x148, 1.0);
        num(&mut b, 0x150, 0.25);
        num(&mut b, 0x1a0, 0.1);
        b
    }

    #[test]
    fn the_flags_choose_the_sky_mode_the_cloud_layers_and_the_stars() {
        // a custom sky with cumulus clouds and stars
        let mut sky = Sky::default();
        let notes = read_sky(Some(&sky_record(0x8029)), None, &mut sky);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(sky.mode, SkyMode::Custom);
        assert!(sky.atmosphere && sky.cumulus.enabled && !sky.stratus.enabled && sky.stars);
        assert!((sky.dome_color - v3(0.25, 0.5, 0.75)).length() < 1e-6);
        assert!((sky.shadow_intensity - 0.9).abs() < 1e-9);
        assert!((sky.cumulus.height - 100.0).abs() < 1e-9);
        assert!(sky.mirror_below && !sky.cloud_shadows);
        // atmosphere off: the flat background colour, here with stratus clouds set
        let mut sky = Sky::default();
        read_sky(Some(&sky_record(0x250)), None, &mut sky);
        assert_eq!(sky.mode, SkyMode::Off);
        assert!(!sky.atmosphere && sky.stratus.enabled && !sky.cumulus.enabled && !sky.stars);
        assert!((sky.flat_color - Vec3::ONE).length() < 1e-6);
    }

    #[test]
    fn a_sun_below_the_horizon_becomes_the_moon_opposite_it() {
        let mut sun = vec![0u8; 0x380];
        for (k, v) in [0.0f64, -0.6, 0.8].iter().enumerate() {
            sun[0x35c + 8 * k..0x35c + 8 * k + 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut sky = Sky::default();
        let notes = read_sky(Some(&sky_record(0x253)), Some(&sun), &mut sky);
        assert!(notes.is_empty(), "{notes:?}");
        assert!((sky.sun_elevation - 0.6f64.asin().to_degrees()).abs() < 1e-9);
        assert!((sky.sun_azimuth - 180.0).abs() < 1e-9);
        // with the moon switched off no disc is drawn
        assert!(!sky.moon && !sky.sun_visible);

        // with it on, the moon is drawn with its phase, tilt, dark side and edge
        let mut rec = sky_record(0x20253);
        for (o, v) in [(0x2a8, 330.0f64), (0x2b0, 0.88), (0x2b8, 12.0), (0x2c0, 0.6)] {
            rec[o..o + 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut sky = Sky::default();
        read_sky(Some(&rec), Some(&sun), &mut sky);
        assert!(sky.moon && sky.sun_visible);
        assert_eq!((sky.moon_phase, sky.moon_earthshine, sky.moon_tilt), (330.0, 0.88, 12.0));
        assert!((sky.moon_softness - 0.4).abs() < 1e-9);
    }
}

// ---------- animation tracks ----------

/// One animated value of an object: its keys as (time in seconds, numbers), in time order.
///
/// A track record has a 148-byte header (the key count at 8) and then keys of a fixed size:
/// the time (a double), a word, 32 bytes of curve settings, then the value (3 doubles for a
/// position, scale, shear or origin; 4 for an orientation, a quaternion x, y, z, w). Position
/// and origin keys carry 24 more bytes after the value.
type Track = Vec<(f64, Vec<f64>)>;

fn read_track(c: &Container, type_name: &str, uid: u32, n: usize) -> Option<Track> {
    if uid == 0 {
        return None;
    }
    let b = c.find(type_name, uid)?;
    let count = le32(&b, 8) as usize;
    if count == 0 || count > 100_000 || b.len() < 148 {
        return None;
    }
    let size = (b.len() - 148) / count;
    if size < 44 + 8 * n {
        return None;
    }
    let mut keys: Track = (0..count)
        .filter_map(|k| {
            let o = 148 + k * size;
            let t = lef64(&b, o);
            let v: Vec<f64> = (0..n).map(|i| lef64(&b, o + 44 + 8 * i)).collect();
            (t.is_finite() && v.iter().all(|x| x.is_finite())).then_some((t, v))
        })
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!keys.is_empty()).then_some(keys)
}

/// The five tracks an object record names at 0x1ec: position, orientation, scale, shear, origin.
fn object_tracks(c: &Container, r: &[u8]) -> [Option<Track>; 5] {
    let uid = |k: usize| le32(r, 0x1ec + 4 * k);
    [
        read_track(c, "Obj_ePosition", uid(0), 3),
        read_track(c, "Obj_eOrient", uid(1), 4),
        read_track(c, "Obj_eScale", uid(2), 3),
        read_track(c, "Obj_eShear", uid(3), 3),
        read_track(c, "Obj_eOrigin", uid(4), 3),
    ]
}

/// Development aid (--import-tracks): the stored transform and the tracks of every object
/// whose name contains `name`.
/// The sky record's own tracks (development aid): each track type the sky record names, its
/// keys (as one double), and where in the sky record a double equal to one of them sits.
pub fn describe_sky_tracks(path: &Path) -> Result<String, String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let sky = c.of_type("C3dBaseSky").first().and_then(|r| c.entry(r.data as usize)).ok_or("no sky")?;
    let named: std::collections::HashSet<u32> = (0..sky.len().saturating_sub(3)).step_by(4).map(|o| le32(&sky, o)).filter(|u| *u != 0).collect();
    let flags = le32(&sky, 0x10c);
    let sun = c.of_type("C3dSunLight").first().and_then(|r| c.entry(r.data as usize));
    let el = sun.as_deref().map_or(f64::NAN, |b| lef64(b, 0x364).clamp(-1.0, 1.0).asin().to_degrees());
    let mut s = format!(
        "flags {flags:08x} moon {} stars {} sun el {el:.0}; phase {:.1} earthshine {:.2} tilt {:.1} hard {:.2} [2c8] {:.2} scale {:.2}; carried {:.3} {:.3}; 0x340.. {:.3} {:.3} {:.3} {:.3}\n",
        flags & 0x20000 != 0,
        flags & 0x8000 != 0,
        lef64(&sky, 0x2a8),
        lef64(&sky, 0x2b0),
        lef64(&sky, 0x2b8),
        lef64(&sky, 0x2c0),
        lef64(&sky, 0x2c8),
        lef64(&sky, 0x2d0),
        lef64(&sky, 0x130),
        lef64(&sky, 0x138),
        lef64(&sky, 0x340),
        lef64(&sky, 0x348),
        lef64(&sky, 0x350),
        lef64(&sky, 0x358)
    );
    for (tn, res) in &c.types {
        if !tn.starts_with("Sky_e") {
            continue;
        }
        for r in res.iter().filter(|r| named.contains(&r.uid)) {
            let Some(keys) = read_track(&c, tn, r.uid, 1) else { continue };
            let at: Vec<String> = (0..sky.len().saturating_sub(7))
                .step_by(4)
                .filter(|&o| keys.iter().any(|k| k.1[0] != 0.0 && (lef64(&sky, o) - k.1[0]).abs() < 1e-9))
                .map(|o| format!("{o:#x}"))
                .collect();
            let v: Vec<String> = keys.iter().take(6).map(|k| format!("{:.2}:{:.4}", k.0, k.1[0])).collect();
            s.push_str(&format!("{tn:16} {} keys [{}] in record at {:?}\n", keys.len(), v.join(" "), at));
        }
    }
    Ok(s)
}

/// The tracks a material record names, from 0x384 on, one uid each (0x3b8 is not a track).
const MATERIAL_TRACKS: [(&str, usize); 18] = [
    ("Mat_eDiffuseC", 0x384),
    ("Mat_eAmbientC", 0x388),
    ("Mat_eSpecularC", 0x38c),
    ("Mat_eSpecExp", 0x390),
    ("Mat_eTransC", 0x394),
    ("Mat_eDiffuse", 0x398),
    ("Mat_eAmbient", 0x39c),
    ("Mat_eSpecular", 0x3a0),
    ("Mat_eTrans", 0x3a4),
    ("Mat_eReflect", 0x3a8),
    ("Mat_eBump", 0x3ac),
    ("Mat_eMetallic", 0x3b0),
    ("Mat_eHTDensity", 0x3b4),
    ("Mat_eVolC", 0x3bc),
    ("Mat_eRefract", 0x3c0),
    ("Mat_eHTEdge", 0x3c4),
    ("Mat_eHTSharp", 0x3c8),
    ("Mat_eHTQuality", 0x3cc),
];

/// A material track's keys, read by the size of its keys: a colour slot (100-byte keys, the
/// colour 0x1c into the 0x38-byte slot), an amount slot (84, the value 0x24 into the 0x28-byte
/// slot), a colour (56, three floats) or a number (48, one float), each after the key's
/// 44-byte head.
fn material_track(c: &Container, type_name: &str, uid: u32) -> Option<Track> {
    if uid == 0 {
        return None;
    }
    let b = c.find(type_name, uid)?;
    let count = le32(&b, 8) as usize;
    if count == 0 || count > 100_000 || b.len() < 148 {
        return None;
    }
    let size = (b.len() - 148) / count;
    let (at, n) = match size {
        100 => (44 + 0x1c, 3),
        84 => (44 + 0x24, 1),
        56 => (44, 3),
        48 => (44, 1),
        _ => return None,
    };
    let mut keys: Track = (0..count)
        .filter_map(|k| {
            let o = 148 + k * size;
            let t = lef64(&b, o);
            let v: Vec<f64> = (0..n).map(|i| lef32(&b, o + at + 4 * i)).collect();
            (t.is_finite() && v.iter().all(|x| x.is_finite())).then_some((t, v))
        })
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!keys.is_empty()).then_some(keys)
}

/// Where a material track's values go in the material record, and how many floats: the
/// colour of a colour slot (0x110 + 0x38 k + 0x1c: diffuse, ambient, specular, the specular
/// halo, transparent), the value of an amount slot (0x220 + 0x28 k + 0x24: diffusion,
/// ambience, specularity, transparency, reflection, bump, metallicity), the volume colour and
/// the refraction index. (The volume shaping settings are left out, as our volumes stand in for
/// Bryce's own.)
const MATERIAL_CHANNELS: [(&str, usize, usize); 14] = [
    ("Mat_eDiffuseC", 0x12c, 3),
    ("Mat_eAmbientC", 0x164, 3),
    ("Mat_eSpecularC", 0x19c, 3),
    ("Mat_eSpecExp", 0x1d4, 3),
    ("Mat_eTransC", 0x20c, 3),
    ("Mat_eDiffuse", 0x244, 1),
    ("Mat_eAmbient", 0x26c, 1),
    ("Mat_eSpecular", 0x294, 1),
    ("Mat_eTrans", 0x2bc, 1),
    ("Mat_eReflect", 0x2e4, 1),
    ("Mat_eBump", 0x30c, 1),
    ("Mat_eMetallic", 0x334, 1),
    ("Mat_eVolC", 0x368, 3),
    ("Mat_eRefract", 0x374, 1),
];

/// The settings of ours that a material's animation can change.
const MATERIAL_PROPS: [super::track::Prop; 13] = {
    use super::track::Prop::*;
    [DiffuseColor, AmbientColor, SpecularColor, TransparentColor, VolumeColor, Diffusion, Ambience, Specularity, SpecularHalo, Metallicity, Transparency, Reflection, Refraction]
};

/// How a material changes over time: tracks of its settings, and for its first and second
/// procedural textures how their size changes, as (time, factor on the size imported).
#[derive(Clone, Default)]
struct MaterialMotion {
    tracks: Vec<super::track::Track>,
    texture_sizes: [Vec<(f64, f64)>; 2],
    /// One of its textures turns over time (not carried over).
    turns: bool,
}

impl MaterialMotion {
    /// The tracks for a material as imported (the texture sizes made from its textures' own).
    fn tracks_for(&self, m: &Material) -> Vec<super::track::Track> {
        use super::track::Prop;
        let mut out = self.tracks.clone();
        for (k, (sizes, prop)) in self.texture_sizes.iter().zip([Prop::TextureScale, Prop::TextureBScale]).enumerate() {
            let tex = if k == 0 { &m.texture } else { &m.texture_b };
            if let (Some(t), false) = (tex, sizes.is_empty()) {
                let keys = sizes.iter().map(|&(time, f)| super::animation::Key { time, value: super::track::Values(vec![t.scale * f]), linear: false }).collect();
                out.push(super::track::Track { prop, keys });
            }
        }
        out
    }
}

/// How a texture's size changes over time (the Btx_eTrnScale track its record names at 0x168,
/// three doubles a key: how many times the pattern repeats along x, y and z), as factors on
/// the size it was imported at: the stored size over the size at each key (a pattern that
/// repeats more is finer, and ours is divided by its size). Sizes that differ between axes
/// change by their geometric mean.
fn texture_size_motion(c: &Container, uid: u32) -> Vec<(f64, f64)> {
    let Some(rec) = c.find("C3dTexture", uid).filter(|b| b.len() >= 0x16c) else { return Vec::new() };
    let Some(keys) = read_track(c, "Btx_eTrnScale", le32(&rec, 0x168), 3) else { return Vec::new() };
    let mean = |s: &[f64]| s.iter().map(|x| x.abs().max(1e-4)).product::<f64>().cbrt();
    if keys.len() < 2 || keys.iter().all(|k| (mean(&k.1) - mean(&keys[0].1)).abs() < 1e-9) {
        return Vec::new();
    }
    let stored = [lef64(&rec, 0x114), lef64(&rec, 0x11c), lef64(&rec, 0x124)];
    let base = if stored.iter().all(|x| x.is_finite() && (1e-4..1e3).contains(&x.abs())) { mean(&stored) } else { mean(&keys[0].1) };
    keys.iter().filter(|k| sane_time(&k.0)).map(|k| (k.0, (base / mean(&k.1)).clamp(0.01, 100.0))).collect()
}

/// A material's animation: the material record is rebuilt at every key time of its tracks,
/// read as the still material is, and whatever of ours differs from one time to another
/// becomes a track. (Textures are left out of these readings: only the values matter here, and
/// the bump's strength, which depends on them, is left still.) Its textures' sizes over time
/// come along.
fn material_animation(c: &Container, uid: u32) -> MaterialMotion {
    let Some(rec) = c.find("C3dBaseMaterial", uid).filter(|b| b.len() >= 0x3d0) else { return MaterialMotion::default() };
    // which textures become our first and second: the ones the reader asks for, in order
    let asked = std::cell::RefCell::new(Vec::new());
    let stand_in = || super::texture::Texture::new("", Vec::new(), super::texture::Blend::Average, super::texture::Mapping::Stretch, 1.0);
    read_material(&rec, &mut Vec::new(), &|u| c.find("C3dTexture", u).map(|_| {
        asked.borrow_mut().push(u);
        stand_in()
    }), &|_, _| None);
    let asked = asked.into_inner();
    let texture_sizes = [0, 1].map(|k| asked.get(k).map(|&u| texture_size_motion(c, u)).unwrap_or_default());
    // a texture that turns over time (Btx_eTrnRot, named at 0x170: quaternions)
    let turns = asked.iter().take(2).any(|&u| {
        c.find("C3dTexture", u).filter(|b| b.len() >= 0x174).and_then(|b| read_track(c, "Btx_eTrnRot", le32(&b, 0x170), 4)).is_some_and(|k| k.windows(2).any(|w| w[0].1.iter().zip(&w[1].1).any(|(a, b)| (a - b).abs() > 1e-6)))
    });
    MaterialMotion { tracks: material_tracks(c, &rec), texture_sizes, turns }
}

/// The tracks of a material record's settings that change over time (see `material_animation`).
fn material_tracks(c: &Container, rec: &[u8]) -> Vec<super::track::Track> {
    let rec = rec.to_vec();
    let mut tracks: Vec<(usize, usize, Track)> = Vec::new();
    for &(name, at, n) in &MATERIAL_CHANNELS {
        let Some(&(_, held)) = MATERIAL_TRACKS.iter().find(|t| t.0 == name) else { continue };
        let Some(keys) = material_track(c, name, le32(&rec, held)) else { continue };
        if keys.len() > 1 && keys.iter().any(|k| k.1.iter().zip(&keys[0].1).any(|(a, b)| (a - b).abs() > 1e-5)) {
            tracks.push((at, n, keys));
        }
    }
    if tracks.is_empty() {
        return Vec::new();
    }
    let mut times: Vec<f64> = tracks.iter().flat_map(|t| t.2.iter().map(|k| k.0)).filter(sane_time).collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    if times.len() < 2 {
        return Vec::new();
    }
    let mut probe = Object::new("", Shape::Sphere);
    let looks: Vec<Vec<Option<super::track::Values>>> = times
        .iter()
        .map(|&t| {
            let mut b = rec.clone();
            for (at, n, keys) in &tracks {
                for (k, v) in track_at(keys, t, false).iter().take(*n).enumerate() {
                    let bytes = if big() { (*v as f32).to_be_bytes() } else { (*v as f32).to_le_bytes() };
                    if let Some(dst) = b.get_mut(at + 4 * k..at + 4 * k + 4) {
                        dst.copy_from_slice(&bytes);
                    }
                }
            }
            probe.material = read_material(&b, &mut Vec::new(), &|_| None, &|_, _| None);
            MATERIAL_PROPS.iter().map(|p| p.read(&probe)).collect()
        })
        .collect();
    let mut out = Vec::new();
    for (i, &prop) in MATERIAL_PROPS.iter().enumerate() {
        let first = &looks[0][i];
        let changes = looks.iter().any(|l| match (&l[i], first) {
            (Some(a), Some(b)) => a.0.iter().zip(&b.0).any(|(x, y)| (x - y).abs() > 1e-6),
            _ => false,
        });
        if changes {
            let keys = times.iter().zip(&looks).filter_map(|(t, l)| l[i].clone().map(|v| super::animation::Key { time: *t, value: v, linear: false })).collect();
            out.push(super::track::Track { prop, keys });
        }
    }
    out
}

/// For every animated material setting, whether the value stored in the material record is one
/// of its track's key values, as it is when the record holds the material at the current
/// moment (development aid: checks where each track's values go). Returns (track, matches,
/// does not match).
pub fn material_channel_check(path: &Path) -> Result<Vec<(String, usize, usize)>, String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut out: Vec<(String, usize, usize)> = MATERIAL_CHANNELS.iter().map(|ch| (ch.0.to_string(), 0, 0)).collect();
    for r in c.of_type("C3dBaseMaterial") {
        let Some(rec) = c.entry(r.data as usize).filter(|b| b.len() >= 0x3d0) else { continue };
        for (i, &(name, at, n)) in MATERIAL_CHANNELS.iter().enumerate() {
            let Some(&(_, held)) = MATERIAL_TRACKS.iter().find(|t| t.0 == name) else { continue };
            let Some(keys) = material_track(&c, name, le32(&rec, held)) else { continue };
            if !keys.iter().any(|k| k.1.iter().zip(&keys[0].1).any(|(a, b)| (a - b).abs() > 1e-5)) {
                continue;
            }
            let stored: Vec<f64> = (0..n).map(|k| lef32(&rec, at + 4 * k)).collect();
            if keys.iter().any(|k| k.1.iter().zip(&stored).all(|(a, b)| (a - b).abs() < 1e-4)) {
                out[i].1 += 1;
            } else {
                out[i].2 += 1;
            }
        }
    }
    Ok(out)
}

/// Which material settings really change over time in a scene file (development aid): each
/// track type with the number of materials whose values vary, and the range seen.
pub fn material_tracks_moving(path: &Path) -> Result<Vec<(String, usize, f64, f64)>, String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut out: Vec<(String, usize, f64, f64)> = Vec::new();
    for r in c.of_type("C3dBaseMaterial") {
        let Some(rec) = c.entry(r.data as usize) else { continue };
        for &(tn, at) in &MATERIAL_TRACKS {
            let Some(keys) = material_track(&c, tn, le32(&rec, at)) else { continue };
            let moves = keys.iter().any(|k| k.1.iter().zip(&keys[0].1).any(|(a, b)| (a - b).abs() > 1e-5));
            if moves {
                let lo = keys.iter().flat_map(|k| k.1.iter().copied()).fold(f64::INFINITY, f64::min);
                let hi = keys.iter().flat_map(|k| k.1.iter().copied()).fold(f64::NEG_INFINITY, f64::max);
                match out.iter_mut().find(|e| e.0 == tn) {
                    Some(e) => {
                        e.1 += 1;
                        e.2 = e.2.min(lo);
                        e.3 = e.3.max(hi);
                    }
                    None => out.push((tn.to_string(), 1, lo, hi)),
                }
            }
        }
    }
    Ok(out)
}

/// The tracks of records of one type (development aid): for every record of `rec_type`, each
/// track whose type starts with `prefix` and whose uid the record holds (at which offset),
/// with its key count, the raw size of a key, the first keys read as doubles and as floats,
/// and where in the record a value equal to the first key's sits.
pub fn describe_record_tracks(path: &Path, rec_type: &str, prefix: &str) -> Result<String, String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut s = String::new();
    for r in c.of_type(rec_type) {
        let Some(rec) = c.entry(r.data as usize) else { continue };
        let mut lines = String::new();
        for (tn, res) in &c.types {
            if !tn.starts_with(prefix) {
                continue;
            }
            for t in res {
                let Some(held) = (0..rec.len().saturating_sub(3)).step_by(4).find(|&o| le32(&rec, o) == t.uid) else { continue };
                let Some(b) = c.find(tn, t.uid) else { continue };
                let count = le32(&b, 8) as usize;
                if count == 0 || count > 100_000 || b.len() < 148 {
                    continue;
                }
                let size = (b.len() - 148) / count;
                let d: Vec<String> = (0..count.min(4)).map(|k| { let o = 148 + k * size; format!("{:.2}:{:.4},{:.4},{:.4}", lef64(&b, o), lef64(&b, o + 44), lef64(&b, o + 52), lef64(&b, o + 60)) }).collect();
                let f: Vec<String> = (0..count.min(4)).map(|k| format!("{:.3},{:.3},{:.3}", lef32(&b, 148 + k * size + 44), lef32(&b, 148 + k * size + 48), lef32(&b, 148 + k * size + 52))).collect();
                let first_d = lef64(&b, 148 + 44);
                let first_f = lef32(&b, 148 + 44);
                let at_d: Vec<String> = (0..rec.len().saturating_sub(7)).step_by(4).filter(|&o| first_d != 0.0 && (lef64(&rec, o) - first_d).abs() < 1e-9).map(|o| format!("{o:#x}")).collect();
                let at_f: Vec<String> = (0..rec.len().saturating_sub(3)).step_by(4).filter(|&o| first_f != 0.0 && (lef32(&rec, o) - first_f).abs() < 1e-6).map(|o| format!("{o:#x}")).collect();
                lines.push_str(&format!("  {tn:16} uid at {held:#x}, {count} keys of {size} bytes\n    doubles [{}] at {:?}\n    floats  [{}] at {:?}\n", d.join(" "), at_d, f.join(" "), at_f));
            }
        }
        if !lines.is_empty() {
            s.push_str(&format!("{rec_type} '{}' uid {:08x}\n{lines}", r.name, r.uid));
        }
    }
    Ok(s)
}

pub fn describe_tracks(path: &Path, name: &str) -> Result<String, String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut s = String::new();
    for (tn, res) in &c.types {
        if !tn.starts_with("C3d") || matches!(tn.as_str(), "C3dBaseMaterial" | "C3dTexture" | "C3dObjList" | "C3dRootObjList" | "C3dBaseSky" | "C3dCImage" | "C3dObjTrackList") {
            continue;
        }
        for r in res.iter().filter(|r| r.name.contains(name)) {
            let Some(b) = c.entry(r.data as usize) else { continue };
            if b.len() < 0x200 {
                continue;
            }
            let a = Affine::read(&b, 0x17c);
            s.push_str(&format!("{tn} '{}' uid {:08x} flags {:08x}\n  stored rows {:.4?} {:.4?} {:.4?} t {:.4?}\n", r.name, r.uid, le32(&b, 0x110), a.rows[0], a.rows[1], a.rows[2], a.t));
            for (k, t) in object_tracks(&c, &b).iter().enumerate() {
                let label = ["position", "orient", "scale", "shear", "origin"][k];
                match t {
                    Some(keys) => {
                        s.push_str(&format!("  {label}: {} keys\n", keys.len()));
                        for (t, v) in keys.iter().take(8) {
                            s.push_str(&format!("    t {t:7.3}  {v:.4?}\n"));
                        }
                    }
                    None => s.push_str(&format!("  {label}: none\n")),
                }
            }
        }
    }
    BIG_RECORDS.with(|b| b.set(false));
    Ok(s)
}

/// An object's placing transform from its animated values: position, orientation (a
/// quaternion x, y, z, w), scale and shear. `mode` picks a shear rule (development).
fn affine_from(p: &[f64], q: &[f64], s: &[f64], sh: &[f64], mode: u32) -> Affine {
    let n = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    let (x, y, z, w) = (q[0] / n, q[1] / n, q[2] / n, q[3] / n);
    let r = [
        v3(1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)),
        v3(2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)),
        v3(2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)),
    ];
    let rows = match mode {
        0 => [r[0] * s[0], r[1] * s[1], r[2] * s[2]],
        1 => [r[0] * s[0], (r[1] + r[0] * sh[0]) * s[1], (r[2] + r[0] * sh[1] + r[1] * sh[2]) * s[2]],
        2 => [r[0] * s[0], r[1] * s[1] + r[0] * (sh[0] * s[0]), r[2] * s[2] + r[0] * (sh[1] * s[0]) + r[1] * (sh[2] * s[1])],
        _ => [r[0] * s[0], (r[1] + r[0] * sh[0]) * s[1], (r[2] + r[0] * sh[1] + (r[1] + r[0] * sh[0]) * sh[2]) * s[2]],
    };
    Affine { rows, t: v3(p[0], p[1], p[2]) }
}

/// Development aid (--import-track-check): over the objects of a file whose tracks hold one
/// key each, how far the transform rebuilt from the tracks is from the stored one, per
/// shear rule: (objects, worst error per rule, objects with shear).
pub fn check_tracks(path: &Path) -> Result<(usize, [f64; 4], usize), String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let (mut n, mut worst, mut sheared) = (0, [0.0f64; 4], 0);
    for (tn, res) in &c.types {
        if !tn.starts_with("C3d") || matches!(tn.as_str(), "C3dBaseMaterial" | "C3dTexture" | "C3dObjList" | "C3dRootObjList" | "C3dBaseSky" | "C3dCImage" | "C3dObjTrackList" | "C3dBaseCamera" | "C3dSunLight") {
            continue;
        }
        for r in res {
            let Some(b) = c.entry(r.data as usize) else { continue };
            if b.len() < 0x200 {
                continue;
            }
            let [Some(p), Some(q), Some(s), Some(sh), _] = object_tracks(&c, &b) else { continue };
            if p.len() != 1 || q.len() != 1 || s.len() != 1 || sh.len() != 1 {
                continue;
            }
            let a = Affine::read(&b, 0x17c);
            n += 1;
            if sh[0].1.iter().any(|x| x.abs() > 1e-3) {
                sheared += 1;
            }
            for (mode, w) in worst.iter_mut().enumerate() {
                let m = affine_from(&p[0].1, &q[0].1, &s[0].1, &sh[0].1, mode as u32);
                let e = (0..3).map(|i| (m.rows[i] - a.rows[i]).length()).fold((m.t - a.t).length(), f64::max);
                // count the misses (above a thousandth) instead of the worst
                if e > 1e-3 {
                    *w += 1.0;
                    if mode == 3 && std::env::var("VF_SHOW").is_ok() {
                        eprintln!("{} {tn} {} err {e:.4} sh {:?} t {:?} p {:?}", path.display(), r.name, sh[0].1, a.t, p[0].1);
                    }
                }
            }
        }
    }
    BIG_RECORDS.with(|b| b.set(false));
    Ok((n, worst, sheared))
}

/// A record of the scene's tree: its stored placing transform, the record it hangs from, and
/// its tracks when they move it.
struct Node {
    parent: Option<usize>,
    stored: Affine,
    tracks: Option<Box<[Option<Track>; 5]>>,
    uid: u32,
    /// A motion path's control points, in its own space.
    points: Vec<Vec3>,
    /// For a rider of a path: the path's points, and how far along them it is over time
    /// (0 at the first point, 1 at the second and so on).
    rail: Option<(Vec<Vec3>, Track)>,
}

/// An object made from a node: its index among the objects, its shaping transform, how its
/// size follows the lengths of its axes (None for lights, which keep their own) and where
/// its shape's own origin lies in its space.
struct Placed {
    object: usize,
    node: usize,
    shaped: Affine,
    mult: Option<Vec3>,
    offset: Vec3,
}

/// Whether a track's value changes over time.
fn moves(t: &Option<Track>) -> bool {
    t.as_ref().is_some_and(|k| k.iter().any(|(_, v)| v.iter().zip(&k[0].1).any(|(a, b)| (a - b).abs() > 1e-9)))
}

/// A record's tracks, when its position, orientation, scale or shear changes over time.
fn moving_tracks(c: &Container, r: &[u8]) -> Option<Box<[Option<Track>; 5]>> {
    if r.len() < 0x200 {
        return None;
    }
    let t = object_tracks(c, r);
    t[..4].iter().any(moves).then(|| Box::new(t))
}

/// A track's value at time `t`: a smooth curve through the keys (the slope at a key is the
/// one from its neighbour before to its neighbour after; the ends ease), held before the
/// first key and after the last. Orientations turn the short way from key to key.
fn track_at(keys: &Track, t: f64, quaternion: bool) -> Vec<f64> {
    let (first, last) = (&keys[0], &keys[keys.len() - 1]);
    if keys.len() == 1 || t <= first.0 {
        return first.1.clone();
    }
    if t >= last.0 {
        return last.1.clone();
    }
    let i = keys.windows(2).position(|w| t >= w[0].0 && t < w[1].0).unwrap_or(keys.len() - 2);
    let (a, b) = (&keys[i], &keys[i + 1]);
    let h = (b.0 - a.0).max(1e-9);
    let s = ((t - a.0) / h).clamp(0.0, 1.0);
    if quaternion {
        // spherical interpolation
        let dot: f64 = a.1.iter().zip(&b.1).map(|(x, y)| x * y).sum();
        let (sign, dot) = if dot < 0.0 { (-1.0, -dot) } else { (1.0, dot) };
        let (wa, wb) = if dot > 0.9995 {
            (1.0 - s, s)
        } else {
            let th = dot.clamp(-1.0, 1.0).acos();
            (((1.0 - s) * th).sin() / th.sin(), (s * th).sin() / th.sin())
        };
        return a.1.iter().zip(&b.1).map(|(x, y)| x * wa + y * sign * wb).collect();
    }
    let slope = |j: usize| -> Vec<f64> {
        if j == 0 || j + 1 >= keys.len() {
            return vec![0.0; a.1.len()];
        }
        let dt = (keys[j + 1].0 - keys[j - 1].0).max(1e-9);
        keys[j - 1].1.iter().zip(&keys[j + 1].1).map(|(x, y)| (y - x) / dt).collect()
    };
    let (ma, mb) = (slope(i), slope(i + 1));
    let (s2, s3) = (s * s, s * s * s);
    let (h00, h10, h01, h11) = (2.0 * s3 - 3.0 * s2 + 1.0, s3 - 2.0 * s2 + s, -2.0 * s3 + 3.0 * s2, s3 - s2);
    (0..a.1.len()).map(|k| h00 * a.1[k] + h10 * h * ma[k] + h01 * b.1[k] + h11 * h * mb[k]).collect()
}

impl Node {
    /// The placing transform at time `t`. What the tracks do not move is taken from the
    /// stored transform: a track that never changes may be out of date, the transform is not.
    fn local(&self, t: f64) -> Affine {
        let mut a = self.stored;
        if let Some((points, along)) = &self.rail {
            a.t = along_path(points, track_at(along, t, false)[0]);
        }
        let Some(tr) = &self.tracks else { return a };
        let at = |k: usize, quaternion: bool| tr[k].as_ref().map(|keys| track_at(keys, t, quaternion));
        if tr[1..4].iter().any(moves) {
            if let (Some(q), Some(s)) = (at(1, true), at(2, false)) {
                let sh = at(3, false).unwrap_or_else(|| vec![0.0; 3]);
                a.rows = affine_from(&[0.0; 3], &q, &s, &sh, 1).rows;
            }
        }
        if moves(&tr[0]) {
            if let Some(p) = at(0, false) {
                a.t = v3(p[0], p[1], p[2]);
            }
        }
        a
    }
}

/// A node's transform to the world at time `t`, through everything it hangs from.
fn node_world(nodes: &[Node], mut k: usize, t: f64) -> Affine {
    let mut a = nodes[k].local(t);
    let mut guard = 0;
    while let Some(p) = nodes[k].parent {
        a = a.then(&nodes[p].local(t));
        k = p;
        guard += 1;
        if guard > 64 {
            break;
        }
    }
    a
}

/// Every key time of the tracks that move a node or anything it hangs from.
fn chain_times(nodes: &[Node], mut k: usize, out: &mut Vec<f64>) {
    let mut guard = 0;
    loop {
        if let Some((_, along)) = &nodes[k].rail {
            out.extend(along.iter().map(|k| k.0));
        }
        if let Some(tr) = &nodes[k].tracks {
            for t in tr[..4].iter().filter(|t| moves(t)).flatten() {
                out.extend(t.iter().map(|k| k.0));
            }
        }
        match nodes[k].parent {
            Some(p) if guard < 64 => k = p,
            _ => break,
        }
        guard += 1;
    }
}

/// The same turn as `r` (degrees, X then Y then Z), written the way that lies nearest `near`:
/// whole turns added, or the other set of angles that gives the same turn.
fn nearest_turn(r: Vec3, near: Vec3) -> Vec3 {
    let wrap = |a: f64, to: f64| a + ((to - a) / 360.0).round() * 360.0;
    let fit = |c: Vec3| v3(wrap(c.x, near.x), wrap(c.y, near.y), wrap(c.z, near.z));
    let (a, b) = (fit(r), fit(v3(r.x + 180.0, 180.0 - r.y, r.z + 180.0)));
    if (a - near).length() <= (b - near).length() { a } else { b }
}

/// How often a moving object's place is written down as a key, in seconds. Between the keys
/// of the original a part swings about what it hangs from; keys this close together follow
/// that.
const BAKE_STEP: f64 = 0.1;

/// Key times worth believing: within an hour of the start (a damaged track can hold any
/// number, and the keys in between are written out one by one).
fn sane_time(t: &f64) -> bool {
    t.is_finite() && (0.0..=3600.0).contains(t)
}

impl Importer<'_> {
    /// Keys for every object that moves, or hangs from something that does. Our objects stand
    /// on their own, so the motion of a whole chain is written into each object's own keys.
    /// Returns the time of the last key.
    fn bake_animation(&self, objects: &mut [Object]) -> f64 {
        let mut end = 0.0f64;
        for p in &self.placed {
            let mut times = Vec::new();
            chain_times(&self.nodes, p.node, &mut times);
            // a light that follows an object turns as that object moves
            let target = self.target_of(self.nodes[p.node].uid).filter(|_| objects.get(p.object).is_some_and(|o| o.light.is_some()));
            if let Some(target) = target {
                chain_times(&self.nodes, target, &mut times);
            }
            let Some(o) = objects.get_mut(p.object) else { continue };
            times.retain(sane_time);
            if times.is_empty() {
                continue;
            }
            let last = times.iter().cloned().fold(0.0, f64::max);
            let first = times.iter().cloned().fold(f64::INFINITY, f64::min).max(0.0);
            let mut t = first;
            while t < last {
                times.push(t);
                t += BAKE_STEP;
            }
            times.retain(|t| t.is_finite() && *t >= 0.0);
            times.sort_by(f64::total_cmp);
            times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
            let mut keys: Vec<super::animation::Key<super::scene::Transform>> = Vec::with_capacity(times.len());
            for &t in &times {
                let world = p.shaped.then(&node_world(&self.nodes, p.node, t));
                let (rot, len) = decompose(&world);
                let mut tr = o.transform.clone();
                tr.position = (world.t + world.apply_vec(p.offset)) * UNIT;
                tr.rotation = keys.last().map_or(rot, |k| nearest_turn(rot, k.value.rotation));
                if let Some(target) = target {
                    let aim = Mat3::aim_deg(node_world(&self.nodes, target, t).t * UNIT - tr.position);
                    tr.rotation = keys.last().map_or(aim, |k| nearest_turn(aim, k.value.rotation));
                }
                if let (Some(m), false) = (p.mult, matches!(o.shape, Shape::Plane)) {
                    let s = len.mul_elem(m) * UNIT;
                    tr.scale = v3(s.x.abs().max(1e-6), s.y.abs().max(1e-6), s.z.abs().max(1e-6));
                }
                keys.push(super::animation::Key { time: t, value: tr, linear: false });
            }
            // nothing to keep when the keys all say the same
            let still = keys.iter().all(|k| (k.value.position - keys[0].value.position).length() < 1e-6 && (k.value.rotation - keys[0].value.rotation).length() < 1e-6 && (k.value.scale - keys[0].value.scale).length() < 1e-6);
            if !still {
                end = end.max(last);
                o.keys = keys;
            }
        }
        end
    }
}


/// A track of single numbers stored as floats (how far along its path a rider is).
fn read_track_f32(c: &Container, type_name: &str, uid: u32) -> Option<Track> {
    if uid == 0 {
        return None;
    }
    let b = c.find(type_name, uid)?;
    let count = le32(&b, 8) as usize;
    if count == 0 || count > 100_000 || b.len() < 148 {
        return None;
    }
    let size = (b.len() - 148) / count;
    if size < 48 {
        return None;
    }
    let mut keys: Track = (0..count)
        .filter_map(|k| {
            let o = 148 + k * size;
            let (t, v) = (lef64(&b, o), lef32(&b, o + 44));
            (t.is_finite() && v.is_finite()).then(|| (t, vec![v]))
        })
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!keys.is_empty()).then_some(keys)
}

/// A motion path's control points: 100-byte blocks from 0x2bc to the end of its record, each
/// starting with the point (3 doubles), in the path's own space.
fn path_points(r: &[u8]) -> Vec<Vec3> {
    let n = r.len().saturating_sub(0x2bc) / 100;
    (0..n.min(10_000)).map(|k| v3(lef64(r, 0x2bc + 100 * k), lef64(r, 0x2c4 + 100 * k), lef64(r, 0x2cc + 100 * k))).filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()).collect()
}

/// The point `along` a path: 0 at its first control point, 1 at its second and so on, on a
/// smooth curve through them.
fn along_path(points: &[Vec3], along: f64) -> Vec3 {
    let n = points.len();
    if n == 0 {
        return Vec3::ZERO;
    }
    let u = along.clamp(0.0, (n - 1) as f64);
    let i = (u.floor() as usize).min(n.saturating_sub(2));
    if n == 1 {
        return points[0];
    }
    let s = u - i as f64;
    let at = |k: isize| points[k.clamp(0, n as isize - 1) as usize];
    let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
    let (s2, s3) = (s * s, s * s * s);
    (p1 * 2.0 + (p2 - p0) * s + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * s2 + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * s3) * 0.5
}

impl Importer<'_> {
    /// The node an object or the camera keeps aimed at. The tracking list (C3dObjTrackList)
    /// holds pairs of list entries, the follower and then what it follows, 12 bytes each
    /// (class, kind, uid).
    fn target_of(&self, follower: u32) -> Option<usize> {
        let b = self.c.of_type("C3dObjTrackList").first().and_then(|r| self.c.entry(r.data as usize))?;
        let n = le32(&b, 8) as usize;
        (0..n.min(10_000)).filter(|k| 12 + k * 24 + 24 <= b.len()).find(|k| le32(&b, 12 + k * 24 + 8) == follower).and_then(|k| {
            let target = le32(&b, 12 + k * 24 + 20);
            self.nodes.iter().position(|n| n.uid == target)
        })
    }

    /// The camera's keys. Its record names its tracks: position at 0x1ec; at 0x30c its pitch
    /// and heading (one track of three numbers, radians), then bank and field of view (one
    /// number each); at 0x1e8 how far along its path it is. A camera that hangs from an
    /// object or rides a path travels with it, and one that follows an object stays aimed
    /// at it.
    fn camera_animation(&self, cam: &mut Camera, aspect: f64) -> Vec<super::animation::Key<super::animation::CameraPose>> {
        let mut folded = 0.0;
        type Keys = Vec<super::animation::Key<super::animation::CameraPose>>;
        let Some(r) = scene_camera(self.c) else { return Keys::new() };
        let Some(b) = self.c.entry(r.data as usize) else { return Keys::new() };
        if b.len() < 0x328 {
            return Keys::new();
        }
        let moving = |name: &str, o: usize, n: usize| read_track(self.c, name, le32(&b, o), n).filter(|t| moves(&Some(t.clone())));
        let pos = moving("Obj_ePosition", 0x1ec, 3);
        let aim = moving("Cam_eCraOrient", 0x30c, 3);
        let bank = moving("Cam_eBank", 0x310, 1);
        let fov = moving("Cam_eFOV", 0x314, 1);
        // Our keys hold no 2D zoom. A zoom that changes is folded into the field of view,
        // which shows the same picture as long as the pan stays put: the camera's own zoom
        // becomes 1, and its still field of view and pan are rewritten to match.
        let zoom = moving("Cam_eZoomX", 0x320, 1);
        let cam: &Camera = if zoom.is_some() {
            let now = 1.0 / cam.zoom.0.max(1e-6);
            let base = cam.fov;
            cam.pan = (cam.pan.0 / now, cam.pan.1 / now);
            cam.zoom = (1.0, 1.0);
            folded = base;
            cam.fov = (2.0 * ((base.to_radians() * 0.5).tan() * now).atan().to_degrees()).clamp(1.0, 179.0);
            cam
        } else {
            cam
        };
        let unzoomed = if zoom.is_some() { folded } else { cam.fov };
        let rail = self.camera_node.filter(|&p| self.nodes[p].points.len() > 1).and_then(|p| read_track_f32(self.c, "Obj_ePathT", le32(&b, 0x1e8)).filter(|k| moves(&Some(k.clone()))).map(|k| (&self.nodes[p].points, k)));
        let target = self.target_of(r.uid);
        let mut times: Vec<f64> = [&pos, &aim, &bank, &fov, &zoom].iter().filter_map(|t| t.as_ref()).flat_map(|t| t.iter().map(|k| k.0)).collect();
        if let Some((_, along)) = &rail {
            times.extend(along.iter().map(|k| k.0));
        }
        // what it hangs from and what it follows move it between its own keys
        let mut carried = Vec::new();
        for node in [self.camera_node, target].into_iter().flatten() {
            chain_times(&self.nodes, node, &mut carried);
        }
        times.retain(sane_time);
        if rail.is_some() || !carried.is_empty() {
            times.extend(carried);
            let last = times.iter().cloned().fold(0.0, f64::max);
            let mut t = times.iter().cloned().fold(f64::INFINITY, f64::min).max(0.0);
            while t < last {
                times.push(t);
                t += BAKE_STEP;
            }
        }
        times.retain(|t| t.is_finite() && *t >= 0.0);
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        let aspect = if aspect.is_finite() && aspect > 0.01 { aspect } else { 4.0 / 3.0 };
        let stored = Affine::read(&b, 0x17c);
        let mut keys = Keys::new();
        for t in times {
            let mut at = cam.clone();
            if zoom.is_some() {
                at.fov = unzoomed;
            }
            // where it is: its own track or its place on the path, through what it hangs from
            let mut local = stored;
            if let Some(p) = pos.as_ref().map(|k| track_at(k, t, false)) {
                local.t = v3(p[0], p[1], p[2]);
            }
            if let Some((points, along)) = &rail {
                local.t = along_path(points, track_at(along, t, false)[0]);
            }
            let world = match self.camera_node {
                Some(node) => local.then(&node_world(&self.nodes, node, t)),
                None => local,
            };
            at.position = world.t * UNIT;
            // where it looks: at what it follows, or by its own tracks, or as it hangs
            if let Some(target) = target {
                at.look_at(node_world(&self.nodes, target, t).t * UNIT);
            } else if aim.is_some() || bank.is_some() {
                if let Some(a) = aim.as_ref().map(|k| track_at(k, t, false)) {
                    at.rotation.x = a[0].to_degrees();
                    at.rotation.y = a[1].to_degrees();
                }
                if let Some(a) = bank.as_ref().map(|k| track_at(k, t, false)) {
                    at.rotation.z = a[0].to_degrees();
                }
            } else if self.camera_node.is_some() && world.rows[2].length() > 1e-9 {
                at.look_at(at.position + world.rows[2].normalized());
            }
            if let Some(f) = fov.as_ref().map(|k| track_at(k, t, false)) {
                at.fov = (f[0].to_degrees() * aspect / aspect.hypot(1.0)).clamp(1.0, 179.0);
            }
            // the zoom over time narrows or widens the view about the picture's middle
            if let Some(z) = zoom.as_ref().map(|k| track_at(k, t, false)) {
                at.fov = (2.0 * ((at.fov.to_radians() * 0.5).tan() * z[0].clamp(0.01, 100.0)).atan().to_degrees()).clamp(1.0, 179.0);
            }
            let mut pose = super::animation::CameraPose::of(&at);
            if let Some(prev) = keys.last() {
                let wrap = |a: f64, to: f64| a + ((to - a) / 360.0).round() * 360.0;
                pose.rotation = v3(wrap(pose.rotation.x, prev.value.rotation.x), wrap(pose.rotation.y, prev.value.rotation.y), wrap(pose.rotation.z, prev.value.rotation.z));
            }
            keys.push(super::animation::Key { time: t, value: pose, linear: false });
        }
        // a camera that never moves needs no keys
        let still = keys.iter().all(|k| (k.value.position - keys[0].value.position).length() < 1e-6 && (k.value.rotation - keys[0].value.rotation).length() < 1e-6 && (k.value.fov - keys[0].value.fov).abs() < 1e-9);
        if still { Keys::new() } else { keys }
    }
}


/// A track whose keys hold `n` floats (colours) instead of doubles.
fn read_track_floats(c: &Container, type_name: &str, uid: u32, n: usize) -> Option<Track> {
    if uid == 0 {
        return None;
    }
    let b = c.find(type_name, uid)?;
    let count = le32(&b, 8) as usize;
    if count == 0 || count > 100_000 || b.len() < 148 {
        return None;
    }
    let size = (b.len() - 148) / count;
    if size < 44 + 4 * n {
        return None;
    }
    let mut keys: Track = (0..count)
        .filter_map(|k| {
            let o = 148 + k * size;
            let t = lef64(&b, o);
            let v: Vec<f64> = (0..n).map(|i| lef32(&b, o + 44 + 4 * i)).collect();
            (t.is_finite() && v.iter().all(|x| x.is_finite())).then_some((t, v))
        })
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!keys.is_empty()).then_some(keys)
}

/// The settings of the sky record and of the sun record that have tracks: the track's record
/// type, where the setting sits in the record, and whether it is a colour (3 floats) or a
/// number or vector of doubles (how many).
const SKY_CHANNELS: [(&str, usize, bool, usize); 22] = [
    ("Sky_eMoonPhAng", 0x2a8, false, 1),
    ("Sky_eMoonPhES", 0x2b0, false, 1),
    ("Sky_eMoonPhTA", 0x2b8, false, 1),
    ("Sky_eMoonPhHard", 0x2c0, false, 1),
    ("Sky_eSkyLevel", 0x110, false, 1),
    ("Sky_eCumulusC", 0x118, true, 3),
    ("Sky_eCirrusC", 0x124, true, 3),
    ("Sky_eCover", 0x140, false, 1),
    ("Sky_eAmplitude", 0x148, false, 1),
    ("Sky_eFrequency", 0x150, false, 1),
    ("Sky_eBaseC", 0x170, true, 3),
    ("Sky_eHorizontC", 0x17c, true, 3),
    ("Sky_eDomeC", 0x188, true, 3),
    ("Sky_eDefaultC", 0x194, true, 3),
    ("Sky_eShadowInt", 0x1a0, false, 1),
    ("Sky_eAmbientC", 0x1a8, true, 3),
    ("Sky_eAmbientInt", 0x1b4, false, 1),
    ("Sky_eHazeC", 0x1bc, true, 3),
    ("Sky_eHazeAmount", 0x1c8, false, 1),
    ("Sky_eFogC", 0x1d0, true, 3),
    ("Sky_eFogThick", 0x1dc, false, 1),
    ("Sky_eFogAmount", 0x1e4, false, 1),
];
const SUN_CHANNELS: [(&str, usize, bool, usize); 5] = [("SunL_eSunVctr", 0x35c, false, 3), ("Light_C", 0x284, true, 3), ("Light_Int", 0x290, false, 1), ("SunL_eDiscClr", 0x344, true, 3), ("SunL_eHaloClr", 0x350, true, 3)];

/// The moving tracks of a record among `channels`: a record names its tracks by uid somewhere
/// after its transform, so the track of a type that belongs to it is the one whose uid it holds.
fn record_tracks(c: &Container, rec: &[u8], channels: &[(&'static str, usize, bool, usize)]) -> Vec<(usize, bool, Track)> {
    let named: std::collections::HashSet<u32> = (0x1dc..rec.len().saturating_sub(3)).step_by(4).map(|o| le32(rec, o)).filter(|u| *u != 0).collect();
    let mut out = Vec::new();
    for &(name, at, floats, n) in channels {
        let Some(r) = c.of_type(name).iter().find(|r| named.contains(&r.uid)) else { continue };
        let track = if floats { read_track_floats(c, name, r.uid, n) } else { read_track(c, name, r.uid, n) };
        if let Some(t) = track.filter(|t| moves(&Some(t.clone()))) {
            out.push((at, floats, t));
        }
    }
    out
}

/// A copy of a record with its tracked settings as they are at time `t`.
fn record_at(rec: &[u8], tracks: &[(usize, bool, Track)], t: f64) -> Vec<u8> {
    let mut b = rec.to_vec();
    for (at, floats, track) in tracks {
        for (k, v) in track_at(track, t, false).iter().enumerate() {
            if *floats {
                let bytes = if big() { (*v as f32).to_be_bytes() } else { (*v as f32).to_le_bytes() };
                if let Some(dst) = b.get_mut(at + 4 * k..at + 4 * k + 4) {
                    dst.copy_from_slice(&bytes);
                }
            } else {
                let bytes = if big() { v.to_be_bytes() } else { v.to_le_bytes() };
                if let Some(dst) = b.get_mut(at + 8 * k..at + 8 * k + 8) {
                    dst.copy_from_slice(&bytes);
                }
            }
        }
    }
    b
}

/// The sky's animation: the sky is read at every key time of its tracks exactly as the
/// still sky is, and whatever differs from one time to another becomes keys of ours (the
/// sun's place, and a track for each sky setting that changes). Returns the last key time.
fn sky_animation(c: &Container, scene: &mut Scene) -> f64 {
    let sky = c.of_type("C3dBaseSky").first().and_then(|r| c.entry(r.data as usize));
    let sun = c.of_type("C3dSunLight").first().and_then(|r| c.entry(r.data as usize));
    let sky_tracks = sky.as_deref().map(|b| record_tracks(c, b, &SKY_CHANNELS)).unwrap_or_default();
    let sun_tracks = sun.as_deref().map(|b| record_tracks(c, b, &SUN_CHANNELS)).unwrap_or_default();
    let mut times: Vec<f64> = sky_tracks.iter().chain(&sun_tracks).flat_map(|t| t.2.iter().map(|k| k.0)).filter(sane_time).collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    if times.len() < 2 {
        return 0.0;
    }
    let skies: Vec<super::sky::Sky> = times
        .iter()
        .map(|&t| {
            let mut s = scene.sky.clone();
            let b = sky.as_deref().map(|b| record_at(b, &sky_tracks, t));
            let n = sun.as_deref().map(|b| record_at(b, &sun_tracks, t));
            read_sky(b.as_deref(), n.as_deref(), &mut s);
            // what the import settles after reading the sky stays as it was settled
            s.cumulus.height = scene.sky.cumulus.height;
            s.stratus.height = scene.sky.stratus.height;
            s.haze_scale = scene.sky.haze_scale;
            s
        })
        .collect();
    let mut any = false;
    if skies.iter().any(|s| (s.sun_azimuth - skies[0].sun_azimuth).abs() > 1e-6 || (s.sun_elevation - skies[0].sun_elevation).abs() > 1e-6) {
        let mut keys: Vec<super::animation::Key<super::animation::SunPose>> = Vec::new();
        for (t, s) in times.iter().zip(&skies) {
            // the short way round from the key before
            let az = keys.last().map_or(s.sun_azimuth, |k| s.sun_azimuth + ((k.value.azimuth - s.sun_azimuth) / 360.0).round() * 360.0);
            keys.push(super::animation::Key { time: *t, value: super::animation::SunPose { azimuth: az, elevation: s.sun_elevation }, linear: false });
        }
        scene.animation.sun = keys;
        any = true;
    }
    for prop in super::track::SkyProp::ALL {
        let values: Vec<super::track::Values> = skies.iter().map(|s| prop.read(s)).collect();
        if values.iter().any(|v| v.0.iter().zip(&values[0].0).any(|(a, b)| (a - b).abs() > 1e-9)) {
            let keys = times.iter().zip(values).map(|(t, v)| super::animation::Key { time: *t, value: v, linear: false }).collect();
            scene.animation.sky.push(super::track::SkyTrack { prop, keys });
            any = true;
        }
    }
    if any { times[times.len() - 1] } else { 0.0 }
}


/// A track of any record type, its value read by the size of its keys: one float (4 bytes),
/// one double (8), a colour of three floats (12), three doubles (24) or a quaternion (32).
fn read_track_any(c: &Container, b: &[u8]) -> Option<Track> {
    let _ = c;
    let count = le32(b, 8) as usize;
    if count == 0 || count > 100_000 || b.len() < 148 {
        return None;
    }
    let size = (b.len() - 148) / count;
    let (n, floats) = match size.checked_sub(44)? {
        4 => (1, true),
        8 => (1, false),
        12 => (3, true),
        24 | 48 => (3, false),
        32 | 36 => (4, false),
        _ => return None,
    };
    let mut keys: Track = (0..count)
        .filter_map(|k| {
            let o = 148 + k * size;
            let t = lef64(b, o);
            let v: Vec<f64> = (0..n).map(|i| if floats { lef32(b, o + 44 + 4 * i) } else { lef64(b, o + 44 + 8 * i) }).collect();
            (t.is_finite() && v.iter().all(|x| x.is_finite())).then_some((t, v))
        })
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!keys.is_empty()).then_some(keys)
}

/// Development aid (--import-moving): the track record types of a file that hold a track
/// whose value changes, with how many such tracks.
pub fn moving_track_types(path: &Path) -> Result<Vec<(String, usize)>, String> {
    let c = Container::open(path)?;
    BIG_RECORDS.with(|b| b.set(detect_order(&c)));
    let mut out = Vec::new();
    for (name, res) in &c.types {
        if name.starts_with("C3d") || !name.contains("_e") && !name.starts_with("Light_") {
            continue;
        }
        let n = res.iter().filter(|r| c.entry(r.data as usize).and_then(|b| read_track_any(&c, &b)).is_some_and(|t| moves(&Some(t)))).count();
        if n > 0 {
            out.push((name.clone(), n));
        }
    }
    BIG_RECORDS.with(|b| b.set(false));
    Ok(out)
}

#[cfg(test)]
mod animation_tests {
    use super::*;

    #[test]
    fn a_track_passes_through_its_keys_and_holds_at_the_ends() {
        let keys: Track = vec![(1.0, vec![0.0, 0.0, 0.0]), (2.0, vec![10.0, 0.0, 0.0]), (4.0, vec![10.0, 6.0, 0.0])];
        assert_eq!(track_at(&keys, 0.0, false), vec![0.0, 0.0, 0.0]);
        assert_eq!(track_at(&keys, 2.0, false), vec![10.0, 0.0, 0.0]);
        assert_eq!(track_at(&keys, 9.0, false), vec![10.0, 6.0, 0.0]);
        let mid = track_at(&keys, 1.5, false);
        assert!(mid[0] > 0.0 && mid[0] < 10.0);
        // a track that never changes does not count as moving
        assert!(moves(&Some(keys)));
        assert!(!moves(&Some(vec![(0.0, vec![1.0]), (3.0, vec![1.0])])));
        assert!(!moves(&None));
    }

    #[test]
    fn orientations_turn_the_short_way() {
        // a quarter turn about y, with the second key written as its negative (the same turn)
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let keys: Track = vec![(0.0, vec![0.0, 0.0, 0.0, 1.0]), (1.0, vec![0.0, -h, 0.0, -h])];
        let q = track_at(&keys, 0.5, true);
        let len = q.iter().map(|x| x * x).sum::<f64>().sqrt();
        assert!((len - 1.0).abs() < 1e-9);
        // half way is an eighth of a turn about y
        let e = (std::f64::consts::PI / 8.0).sin();
        assert!((q[1].abs() - e).abs() < 1e-9 && q[0].abs() < 1e-12 && q[2].abs() < 1e-12);
    }

    #[test]
    fn a_transform_is_rebuilt_from_position_turn_and_size() {
        // a quarter turn about y: x goes to -z, z goes to x (rows are the images of the axes)
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let a = affine_from(&[1.0, 2.0, 3.0], &[0.0, h, 0.0, h], &[2.0, 3.0, 4.0], &[0.0; 3], 1);
        assert!((a.t - v3(1.0, 2.0, 3.0)).length() < 1e-12);
        for (row, len) in a.rows.iter().zip([2.0, 3.0, 4.0]) {
            assert!((row.length() - len).abs() < 1e-9);
        }
        assert!((a.rows[1] - v3(0.0, 3.0, 0.0)).length() < 1e-9);
        assert!(a.rows[0].dot(a.rows[2]).abs() < 1e-9);
    }

    #[test]
    fn a_path_runs_through_its_points() {
        let pts = [v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(10.0, 0.0, 10.0)];
        for (k, p) in pts.iter().enumerate() {
            assert!((along_path(&pts, k as f64) - *p).length() < 1e-9);
        }
        // held at the ends, and between two points somewhere between them
        assert!((along_path(&pts, -3.0) - pts[0]).length() < 1e-9);
        assert!((along_path(&pts, 7.0) - pts[2]).length() < 1e-9);
        let mid = along_path(&pts, 0.5);
        assert!(mid.x > 0.0 && mid.x < 10.0);
        assert_eq!(along_path(&[], 1.0), Vec3::ZERO);
    }

    #[test]
    fn a_turn_is_written_nearest_the_one_before() {
        // whole turns
        let r = nearest_turn(v3(-170.0, 0.0, 10.0), v3(175.0, 0.0, 0.0));
        assert!((r - v3(190.0, 0.0, 10.0)).length() < 1e-9);
        // the other set of angles for the same turn
        let r = nearest_turn(v3(180.0, 170.0, 180.0), v3(0.0, 5.0, 0.0));
        assert!((r - v3(0.0, 10.0, 0.0)).length() < 1e-9, "{r:?}");
    }

    #[test]
    fn what_hangs_from_a_moving_node_moves_with_it() {
        // a parent sliding along x, and a child one unit to its side that does not move itself
        let slide: Track = vec![(0.0, vec![0.0, 0.0, 0.0]), (2.0, vec![4.0, 0.0, 0.0])];
        let still = |v: Vec<f64>| Some(vec![(0.0, v)]);
        let parent = Node { parent: None, stored: Affine::IDENTITY, tracks: Some(Box::new([Some(slide), still(vec![0.0, 0.0, 0.0, 1.0]), still(vec![1.0; 3]), still(vec![0.0; 3]), None])), uid: 1, points: Vec::new(), rail: None };
        let child = Node { parent: Some(0), stored: Affine { t: v3(0.0, 1.0, 0.0), ..Affine::IDENTITY }, tracks: None, uid: 2, points: Vec::new(), rail: None };
        let nodes = [parent, child];
        assert!((node_world(&nodes, 1, 0.0).t - v3(0.0, 1.0, 0.0)).length() < 1e-9);
        assert!((node_world(&nodes, 1, 2.0).t - v3(4.0, 1.0, 0.0)).length() < 1e-9);
        let mut times = Vec::new();
        chain_times(&nodes, 1, &mut times);
        assert_eq!(times, vec![0.0, 2.0]);
        // a rider of a path is where the path is at its share of the way
        let rider = Node { parent: None, stored: Affine::IDENTITY, tracks: None, uid: 3, points: Vec::new(), rail: Some((vec![v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 8.0)], vec![(0.0, vec![0.0]), (1.0, vec![1.0])])) };
        assert!((rider.local(1.0).t - v3(0.0, 0.0, 8.0)).length() < 1e-9);
    }
}

#[cfg(test)]
mod material_previews {
    use super::*;
    use crate::engine::render::{render, Framebuffer, RenderSettings, Sampling};

    /// A scene like the one Bryce draws its material previews in: a ball (or a cube) of the
    /// material standing on a ground of it, under a blue sky with the sun to the upper left.
    fn preview_scene(m: &Material, cube: bool) -> Scene {
        let mut s = crate::engine::presets::lake_scene();
        s.objects.clear();
        let sky = &mut s.sky;
        *sky = crate::engine::sky::Sky::default();
        sky.cumulus.enabled = false;
        sky.stratus.enabled = false;
        sky.dome_color = v3(0.02, 0.1, 0.75);
        sky.horizon_color = v3(0.85, 0.9, 1.0);
        sky.horizon_spread = 0.25;
        sky.haze = 0.0;
        sky.sun_color = v3(1.0, 1.0, 1.0);
        sky.sun_azimuth = 225.0;
        sky.sun_elevation = 40.0;
        sky.sun_visible = false;
        sky.sky_light = false;
        sky.ambient_color = v3(0.8, 0.8, 0.8);
        sky.ambient_intensity = 1.0;
        s.objects.clear();
        let grey = v3(0.5, 0.5, 0.5);
        s.objects.push(Object::new("ground", Shape::Plane).with_material(Material { diffuse_color: grey, ambient_color: grey, specular: 0.0, ..Material::default() }));
        let shape = if cube { Shape::Cube } else { Shape::Sphere };
        let mut o = Object::new("ball", shape).at(v3(0.0, 1.0, 0.0)).scaled(Vec3::splat(2.0)).with_material(m.clone());
        if cube {
            o.transform.rotation = v3(0.0, 35.0, 0.0);
        }
        s.objects.push(o);
        s.camera.position = v3(0.0, 1.9, -2.94);
        s.camera.look_at(v3(0.0, 1.0, 0.0));
        s.camera.fov = 42.0;
        s
    }

    fn draw(s: &Scene) -> image::RgbImage {
        let fb = Framebuffer::new(96, 96);
        render(s, RenderSettings { width: 96, height: 96, sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() }, &fb);
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(96, 96, fb.to_rgba8()).unwrap()).to_rgb8()
    }

    /// How far apart two previews are on the ball (a disc in the middle; the ground and sky
    /// around it differ from material to material in Bryce's): the mean difference of their
    /// colours, 0..1.
    fn score(a: &image::RgbImage, b: &image::RgbImage) -> f64 {
        let (mut s, mut n) = (0.0, 0usize);
        for (x, y, p) in a.enumerate_pixels() {
            let (dx, dy) = (x as f64 - 47.5, y as f64 - 48.0);
            if dx * dx + dy * dy > 38.0 * 38.0 {
                continue;
            }
            let q = b.get_pixel(x, y);
            for c in 0..3 {
                s += (p.0[c] as f64 - q.0[c] as f64).abs();
            }
            n += 3;
        }
        s / n.max(1) as f64 / 255.0
    }

    /// Development aid: every material of Bryce's material libraries beside its preview.
    /// VF_MATPREV_OUT=dir [VF_LIB=Wild&Fun] -> dir/<lib>.png (Bryce left, ours right, in
    /// columns) and the scores, worst first.
    #[test]
    #[ignore]
    fn material_previews() {
        let Ok(dir) = std::env::var("VF_MATPREV_OUT") else { return };
        let only = std::env::var("VF_LIB").ok();
        let lib_dir = crate::library::library_dir().join("originals").join("Presets");
        let mut all = Vec::new();
        let mut libs: Vec<_> = std::fs::read_dir(&lib_dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "mat")).collect();
        libs.sort();
        for p in libs {
            let lib = p.file_stem().unwrap().to_string_lossy().to_string();
            if only.as_ref().is_some_and(|o| *o != lib) {
                continue;
            }
            let Ok((mats, _)) = read_material_library(&p) else { continue };
            let Ok(pics) = pictures(&p, "matprevcimage") else { continue };
            let flags: HashMap<String, u32> = {
                let c = Container::open(&p).unwrap();
                c.of_type("C3dBaseMaterial").iter().filter_map(|r| c.entry(r.data as usize).map(|b| (preset_name(&c, r.uid, &r.name), u32::from_le_bytes([b[0x10c], b[0x10d], b[0x10e], b[0x10f]])))).collect()
            };
            let mut pairs = Vec::new();
            for (name, pic) in &pics {
                let Some((_, m)) = mats.iter().find(|(n, _)| n == name) else { continue };
                if name.contains("Terrain") {
                    continue;
                }
                let theirs = image::DynamicImage::ImageRgba8(pic.clone()).to_rgb8();
                if theirs.dimensions() != (96, 96) {
                    continue;
                }
                // Bryce's standard preview: a ball under a band of blue sky along the top (others
                // are scenes of their own: fields seen from above, terrains, cubes)
                let band = (0..96).flat_map(|x| (0..5).map(move |y| (x, y))).map(|(x, y)| theirs.get_pixel(x, y).0).fold([0.0f64; 3], |s, p| [s[0] + p[0] as f64, s[1] + p[1] as f64, s[2] + p[2] as f64]).map(|v| v / 480.0);
                if !(band[2] > 120.0 && band[2] > band[0] + 60.0) {
                    continue;
                }
                let ours = draw(&preview_scene(m, false));
                let s = score(&theirs, &ours);
                let bright = |img: &image::RgbImage| img.enumerate_pixels().filter(|(x, y, _)| (*x as f64 - 47.5).powi(2) + (*y as f64 - 48.0).powi(2) < 38.0 * 38.0).map(|(_, _, p)| (p.0[0] as f64 + p.0[1] as f64 + p.0[2] as f64) / 3.0).sum::<f64>() / 4500.0;
                let t = |u: bool| if u { 1 } else { 0 };
                let a = &m.tex_amounts;
                all.push((s, format!("{lib:16} {name:30} f{:08x} bryce {:3.0} ours {:3.0} | dif {:.2} amb {:.2} tr {:.2} refl {:.2} glow {:.2} vol {} | tex {} b {} uses d{} a{} bump{} amt d{}a{}s{}t{}r{}cut{}", flags.get(name).copied().unwrap_or(0), bright(&theirs), bright(&ours), m.diffuse, m.ambient, m.transparency, m.reflection, m.glow, t(m.volume.is_some()), t(m.texture.is_some()), t(m.texture_b.is_some()), t(m.tex_diffuse), t(m.tex_ambient), t(m.tex_bump), t(a.diffuse), t(a.ambient), t(a.specular), t(a.transparency), t(a.reflection), t(a.cut_out))));
                pairs.push((theirs, ours));
            }
            let cols = 6u32;
            let rows = (pairs.len() as u32).div_ceil(cols);
            let mut sheet = image::RgbImage::from_pixel(cols * 196, rows.max(1) * 98, image::Rgb([40, 40, 40]));
            for (k, (a, b)) in pairs.iter().enumerate() {
                let (x, y) = ((k as u32 % cols) * 196, (k as u32 / cols) * 98);
                image::imageops::overlay(&mut sheet, a, x as i64, y as i64 + 1);
                image::imageops::overlay(&mut sheet, b, x as i64 + 97, y as i64 + 1);
            }
            let safe: String = lib.chars().filter(|c| c.is_alphanumeric()).collect();
            sheet.save(format!("{dir}/{safe}.png")).unwrap();
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mean = all.iter().map(|a| a.0).sum::<f64>() / all.len().max(1) as f64;
        println!("mean score {mean:.4} over {}", all.len());
        for (s, n) in &all {
            println!("{s:.3} {n}");
        }
    }
}
