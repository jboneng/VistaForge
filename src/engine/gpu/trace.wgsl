// Vista Forge's ray tracer as a compute shader: the CPU renderer's shapes, booleans, materials,
// procedural textures, picture maps, lights, shadows, sky and atmosphere, ported to WGSL.
// Reflection and refraction, recursive on the CPU, are a loop over a small stack of rays here:
// every step between a ray and its parent's colour is linear, so each ray simply adds its
// share to the pixel. The layout constants are put in front of this file (layout.rs).

struct Params {
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    rw: u32,
    step: u32,
    start: u32,
    count: u32,
    mode: u32,
    kind: u32,
    grid: u32,
    samples: u32,
    lens_k: u32,
    seed: u32,
    // items per pixel: each item traces one camera ray (a sample, a lens point)
    per: u32,
    // 0: start the rays, 1: carry on with saved ones
    phase: u32,
}

@group(0) @binding(0) var<storage, read> D: array<u32>;
@group(0) @binding(1) var<storage, read_write> OUT: array<vec4f>;
@group(0) @binding(2) var<uniform> P: Params;
@group(0) @binding(3) var<storage, read> ITEMS: array<u32>;
// rays not finished in one dispatch keep their work here for the next (STATE_STRIDE words each)
@group(0) @binding(4) var<storage, read_write> STATE: array<u32>;
@group(0) @binding(5) var<storage, read_write> REMAIN: atomic<u32>;

// Features a scene may not use: the pipeline for a scene is built with only the ones it needs,
// and the GPU compiler leaves the rest out (they make the program heavier for every pixel).
override HAS_BRYCE: bool = true;
override HAS_VOLUMES: bool = true;
override HAS_BEAMS: bool = true;
override HAS_PHOTONS: bool = true;
override HAS_BLOBS: bool = true;
override HAS_WAVES: bool = true;
override HAS_PARTICLES: bool = true;
override HAS_DISPERSION: bool = true;

const INF: f32 = 1e30;
const PI: f32 = 3.14159265358979;
const TAU: f32 = 6.28318530717959;
const MIN_WEIGHT: f32 = 0.001;
const RAY_EPS: f32 = 1e-4;
const STACK: u32 = 14u;
const SKIP_VOLUMES: u32 = 0xFFFFFFFEu;
const BEAM_STEPS: u32 = 48u;
// beam steps per task, and tasks (hits) per ray per dispatch
const BEAM_CHUNK: u32 = 12u;
const BUDGET: u32 = 6u;
const STATE_STRIDE: u32 = 8u + STACK * 17u;
const BAND_NONE: u32 = 255u;
// task kinds
const T_RAY: u32 = 0u;
const T_BEAMS: u32 = 1u;
const T_BANDS: u32 = 2u;

// ---------------------------------------------------------------- data access

fn du(i: u32) -> u32 { return D[i]; }
fn df(i: u32) -> f32 { return bitcast<f32>(D[i]); }
fn dv(i: u32) -> vec3f { return vec3f(df(i), df(i + 1u), df(i + 2u)); }
fn dm(i: u32, v: vec3f) -> vec3f {
    return vec3f(
        df(i) * v.x + df(i + 1u) * v.y + df(i + 2u) * v.z,
        df(i + 3u) * v.x + df(i + 4u) * v.y + df(i + 5u) * v.z,
        df(i + 6u) * v.x + df(i + 7u) * v.y + df(i + 8u) * v.z);
}
// the transpose times v
fn dmt(i: u32, v: vec3f) -> vec3f {
    return vec3f(
        df(i) * v.x + df(i + 3u) * v.y + df(i + 6u) * v.z,
        df(i + 1u) * v.x + df(i + 4u) * v.y + df(i + 7u) * v.z,
        df(i + 2u) * v.x + df(i + 5u) * v.y + df(i + 8u) * v.z);
}
fn ob(k: u32) -> u32 { return du(H_OBJ_OFF) + k * OBJ_STRIDE; }
fn cam_pos() -> vec3f { return dv(H_CAM_POS); }
fn max3(v: vec3f) -> f32 { return max(v.x, max(v.y, v.z)); }
fn min3(v: vec3f) -> f32 { return min(v.x, min(v.y, v.z)); }
fn lum(c: vec3f) -> f32 { return 0.299 * c.x + 0.587 * c.y + 0.114 * c.z; }
fn ifloor(x: f32) -> i32 { return i32(clamp(floor(x), -2.0e9, 2.0e9)); }
fn rem2(k: i32) -> i32 { return ((k % 2) + 2) % 2; }
fn fract_e(x: f32) -> f32 { return x - floor(x); }
fn spow(x: f32, y: f32) -> f32 {
    if (x <= 0.0) { return select(0.0, 1.0, y == 0.0); }
    return pow(x, y);
}
fn powi5(x: f32) -> f32 { let x2 = x * x; return x2 * x2 * x; }
fn smoothstep_e(a: f32, b: f32, x: f32) -> f32 {
    if (b <= a) { return select(1.0, 0.0, x < a); }
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
// how far from a point a ray must start not to meet its own surface again in 32-bit floats
// 1 / d without infinities (a zero component becomes a tiny one of the same sign)
fn safe_inv(d: vec3f) -> vec3f {
    let t = select(d, select(vec3f(-1e-20), vec3f(1e-20), d >= vec3f(0.0)), abs(d) < vec3f(1e-20));
    return 1.0 / t;
}
fn eps_at(p: vec3f) -> f32 { return max(RAY_EPS, 2e-5 * max3(abs(p))); }

// ---------------------------------------------------------------- random numbers

var<private> rng: u32;
fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}
fn rnd() -> f32 {
    rng = pcg(rng);
    return f32(rng >> 8u) / 16777216.0;
}

// ---------------------------------------------------------------- noise (noise.rs)

fn lattice(x: i32, y: i32, z: i32) -> f32 {
    let h1 = i32(du(H_TABLE + u32(x & 255))) + (x >> 8u);
    let h2 = i32(du(H_TABLE + u32((h1 + y) & 255))) + (y >> 8u);
    let h3 = h2 + z;
    return f32(du(H_TABLE + u32(h3 & 255))) * (1.0 / 255.0);
}

fn s_curve(t: f32) -> f32 { return t * t * (3.0 - 2.0 * t); }

fn value_noise(p: vec3f, dim: u32, smooth_: bool) -> f32 {
    let f = floor(p);
    let xi = ifloor(p.x);
    let yi = ifloor(p.y);
    let zi = ifloor(p.z);
    var fr = p - f;
    if (smooth_) { fr = vec3f(s_curve(fr.x), s_curve(fr.y), s_curve(fr.z)); }
    if (dim == 1u) {
        return mix(lattice(xi, 0, 0), lattice(xi + 1, 0, 0), fr.x);
    }
    if (dim == 2u) {
        let a = mix(lattice(xi, yi, 0), lattice(xi + 1, yi, 0), fr.x);
        let b = mix(lattice(xi, yi + 1, 0), lattice(xi + 1, yi + 1, 0), fr.x);
        return mix(a, b, fr.y);
    }
    let x00 = mix(lattice(xi, yi, zi), lattice(xi + 1, yi, zi), fr.x);
    let x10 = mix(lattice(xi, yi + 1, zi), lattice(xi + 1, yi + 1, zi), fr.x);
    let x01 = mix(lattice(xi, yi, zi + 1), lattice(xi + 1, yi, zi + 1), fr.x);
    let x11 = mix(lattice(xi, yi + 1, zi + 1), lattice(xi + 1, yi + 1, zi + 1), fr.x);
    return mix(mix(x00, x10, fr.y), mix(x01, x11, fr.y), fr.z);
}
fn value3(p: vec3f) -> f32 { return value_noise(p, 3u, false); }
fn smooth3(p: vec3f) -> f32 { return value_noise(p, 3u, true); }

fn rotated_fractal(p: vec3f) -> f32 {
    let x = p.x; let y = p.y; let z = p.z;
    let o1 = smooth3(vec3f(2.0 * x, 2.0 * y, 2.0 * z));
    let o2 = smooth3(vec3f(0.5 * x + 0.866 * y, 0.5 * y - 0.866 * x, z));
    let o3 = smooth3(vec3f(-0.25 * x + 0.433 * y, -0.25 * y - 0.433 * x, 0.5 * z));
    let o4 = smooth3(vec3f(-0.177 * x - 0.177 * y, 0.177 * x - 0.177 * y, 0.25 * z));
    return (o1 + 2.0 * o2 + 4.0 * o3 + 8.0 * o4) / 15.0;
}

fn basis_eval(b: u32, p: vec3f, dim: u32) -> f32 {
    switch b {
        case 0u: {
            let f = (vec3f(1.0) - sin(p)) * 0.5;
            if (dim == 1u) { return f.x; }
            if (dim == 2u) { return f.x * f.y; }
            return f.x * f.y * f.z;
        }
        case 1u: {
            let a = rem2(ifloor(p.x / TAU));
            let bb = rem2(ifloor((0.5 * p.x + 0.866 * p.y) / TAU));
            let c = rem2(ifloor((0.5 * p.x - 0.866 * p.y) / TAU));
            return select(0.0, 1.0, (a + bb + c) % 2 == 1);
        }
        case 2u: {
            let k = 1.0 / PI;
            let z = select(0, ifloor(p.z * k), dim >= 3u);
            return lattice(ifloor(p.x * k), ifloor(p.y * k), z);
        }
        case 3u: { return value_noise(p, dim, false); }
        case 4u: { return value_noise(p, dim, true); }
        case 5u: { return rotated_fractal(p); }
        case 6u: {
            let m = value_noise(p * 0.5, dim, true);
            let r = (2.0 * m - 1.0) * 9.0;
            let ridge = exp(-(r * r));
            return clamp(1.0 - ridge - 0.15 * value_noise(p * 4.0, dim, true), 0.0, 1.0);
        }
        case 7u: {
            let pp = p * (1.0 / PI);
            var q = pp;
            if (dim < 3u) { q = vec3f(pp.x, pp.y, 0.0); }
            let cx = ifloor(q.x); let cy = ifloor(q.y); let cz = ifloor(q.z);
            var best = INF;
            let zr = select(0, 1, dim >= 3u);
            for (var dz = -zr; dz <= zr; dz++) {
                for (var dy = -1; dy <= 1; dy++) {
                    for (var dx = -1; dx <= 1; dx++) {
                        let x = cx + dx; let y = cy + dy; let z = cz + dz;
                        let jz = select(0.0, lattice(x + 5, y + 71, z + 23), dim >= 3u);
                        let j = vec3f(lattice(x, y, z), lattice(x + 37, y + 11, z + 5), jz);
                        var c = vec3f(f32(x), f32(y), f32(z)) + j * 0.8 + vec3f(0.1);
                        if (dim < 3u) { c = vec3f(c.x, c.y, 0.0); }
                        best = min(best, length(q - c));
                    }
                }
            }
            return clamp(1.0 - best / 0.45, 0.0, 1.0);
        }
        case 8u: {
            let turb = rotated_fractal(p * 0.5) * 2.0 - 1.0;
            return 0.5 + 0.5 * sin(p.x + 4.0 * turb);
        }
        case 9u: {
            var r = length(vec2f(p.x, p.y));
            if (dim >= 3u) { r = length(p); }
            return 0.5 + 0.5 * sin(r);
        }
        case 10u: {
            let k = 1.0 / PI;
            let s = ifloor(p.x * k) + ifloor(p.y * k) + select(0, ifloor(p.z * k), dim >= 3u);
            return f32(rem2(s));
        }
        case 11u: {
            let k = 1.0 / PI;
            let fx = fract_e(p.x * k);
            let fy = fract_e(p.y * k);
            let ex = clamp(min(fx, 1.0 - fx) * 2.0, 0.0, 1.0);
            let ey = clamp(min(fy, 1.0 - fy) * 2.0, 0.0, 1.0);
            return clamp(min(ex, ey) / 0.15, 0.0, 1.0);
        }
        case 12u: { return 0.5; }
        case 13u: {
            let px = (((ifloor(p.x * 512.0) % 3217) + 3217) % 3217) & 1;
            let py = (((ifloor(p.y * 512.0) % 3217) + 3217) % 3217) & 1;
            let pz = (((ifloor(p.z * 512.0) % 3217) + 3217) % 3217) & 1;
            if (dim == 1u) { return f32(px); }
            if (dim == 2u) { return f32(px ^ py); }
            return f32(px ^ py ^ pz);
        }
        default: {
            if (HAS_BRYCE && b >= 100u) { return bryce_basis(b - 100u, p, dim); }
            return value_noise(p, dim, true);
        }
    }
}

// ---- Bryce's own noise shapes (bryce_noise.rs)

fn bt(i: i32) -> i32 { return i32(du(H_TABLE + u32(i & 255))); }
fn cell1(u: i32) -> f32 { return f32(bt(bt(u) + (u >> 8u))); }
fn bn1(c: f32) -> f32 {
    let u = ifloor(c);
    let f = c - floor(c);
    return mix(cell1(u), cell1(u + 1), f * f * (3.0 - 2.0 * f));
}
fn bcells(p: vec3f, d: u32) -> f32 {
    let k = 1.0 / PI;
    let x = ifloor(p.x * k);
    let y = ifloor(p.y * k);
    let z = ifloor(p.z * k);
    var v = 0;
    if (d == 1u) { v = bt(bt(x) + (x >> 8u)); }
    else if (d == 2u) { v = bt(bt(x) - y + (x >> 8u)); }
    else { v = bt(bt(bt(x) + (x >> 8u) + y) - z + (y >> 8u)); }
    return f32(v) / 255.0;
}
fn remf(x: f32, m: f32) -> f32 { return x - floor(x / m) * m; }
fn btri(c: f32) -> f32 {
    let m = remf(c, TAU);
    let v = m / PI;
    return select(v, 2.0 - v, m > PI);
}
fn bridges(a: f32, b: f32, c: f32, n: u32) -> f32 {
    var m = bn1(a);
    if (n >= 2u) { m = min(m, bn1(b)); }
    if (n >= 3u) { m = min(m, bn1(c)); }
    let v = m * (3.0 / 255.0);
    return 1.0 - exp(-v * v);
}
fn bfold(f0: f32) -> f32 {
    let f = fract_e(f0);
    return select(f, 1.0 - f, f > 0.5);
}
fn bmod(a: i32, m: i32) -> i32 { return ((a % m) + m) % m; }
fn spot_grid(p: vec3f, d: u32, size: i32) -> f32 {
    let half = size / 2;
    let quarter = size / 4;
    let sf = f32(size);
    let ix = ifloor(p.x / sf); let iy = ifloor(p.y / sf); let iz = ifloor(p.z / sf);
    let lx = remf(p.x, sf); let ly = remf(p.y, sf); let lz = remf(p.z, sf);
    var dist = 0.0;
    if (d == 1u) {
        dist = abs(lx - f32(bmod(bt(bt(ix) + (ix >> 8u)), half) + quarter));
    } else if (d == 2u) {
        let h = bt(bt(ix) + (ix >> 8u) + iy);
        dist = length(vec2f(lx - f32(bmod(h, half) + quarter), ly - f32(bmod(bt(h + 1), half) + quarter)));
    } else {
        let h = bt(bt(bt(ix) + (ix >> 8u) + iy) + (iy >> 8u) + iz);
        let k = bt(iz + 1 + h);
        dist = length(vec3f(lx - f32(bmod(h, half) + quarter), ly - f32(bmod(k, half) + quarter), lz - f32(bmod(bt(k + 1), half) + quarter)));
    }
    return exp(-(9.5 / f32(half)) * dist);
}
fn split_grid(p0: vec3f, d: u32) -> f32 {
    var p = p0;
    for (var depth = 1u; depth < 3u; depth++) {
        let ix = ifloor(p.x); let iy = ifloor(p.y); let iz = ifloor(p.z);
        var h = 0;
        if (d == 1u) { h = bt(bt(ix) + (ix >> 8u)); }
        else if (d == 2u) { h = bt(bt(ix) + (ix >> 8u) + iy); }
        else { h = bt(bt(bt(ix) + (ix >> 8u) + iy) + (iy >> 8u) + iz); }
        if (h > 128) { p = p * 2.0; } else { break; }
    }
    if (d == 1u) { return bfold(p.x); }
    if (d == 2u) { return min(bfold(p.x), bfold(p.y)); }
    return min(bfold(p.x), min(bfold(p.y), bfold(p.z)));
}
fn pebble_warp(p: vec3f) -> vec3f {
    let a = value_noise(p * 0.125, 3u, true) * TAU;
    let q = vec3f(p.x + cos(a), p.y - sin(a), p.z);
    let b = value_noise(q * 0.06, 3u, true) * TAU;
    return vec3f(q.x + cos(b), q.y - sin(b), p.z);
}
fn domes(p: vec3f, d: u32) -> f32 {
    let s = f32(bt(bt(ifloor(p.x * 0.5)) + ifloor(p.y * 0.5))) / 256.0;
    let q = p - vec3f(s);
    let ix = ifloor(q.x); let iy = ifloor(q.y); let iz = ifloor(q.z);
    var r2 = 0.0;
    var h = 0;
    let fx = bfold(q.x + 0.5); let fy = bfold(q.y + 0.5); let fz = bfold(q.z + 0.5);
    if (d == 1u) {
        if ((ix & 1) != 0) { return 0.0; }
        r2 = fx * fx;
        h = bt(bt(ix) + (ix >> 8u));
    } else if (d == 2u) {
        if ((ix & 1) != 0 || (iy & 1) != 0) { return 0.0; }
        r2 = fx * fx + fy * fy;
        h = bt(bt(ix) + (ix >> 8u) + iy);
    } else {
        if ((ix & 1) != 0 || (iy & 1) != 0 || (iz & 1) != 0) { return 0.0; }
        r2 = fx * fx + fy * fy + fz * fz;
        h = bt(bt(bt(ix) + (ix >> 8u) + iy) + (iy >> 8u) + iz);
    }
    r2 *= 4.0;
    if (r2 >= 1.0) { return 0.0; }
    var v = sqrt(1.0 - r2);
    if (v < 0.5) { v *= v + 0.5; }
    return v * (0.5 + f32(h) / 512.0);
}
fn vortex_shift(x: f32, y: f32) -> vec2f {
    var dd = vec2f(0.0);
    for (var k = 0; k < 5; k++) {
        var size = 80; var strength = 8.0;
        if (k == 1) { size = 170; strength = 6.0; }
        if (k == 2) { size = 280; strength = 7.0; }
        if (k == 3) { size = 120; strength = -9.0; }
        if (k == 4) { size = 320; strength = 12.0; }
        let half = size / 2;
        let quarter = size / 4;
        let sf = f32(size);
        let ix = ifloor(x / sf); let iy = ifloor(y / sf);
        let fx = remf(x, sf); let fy = remf(y, sf);
        let h = bt(bt(ix) + (ix >> 8u) + iy);
        let cx = bmod(h, half) + quarter;
        let cy = bmod(bt(h + 1), half) + quarter;
        let reach = floor(sqrt(f32((half - cx) * (half - cx) + (half - cy) * (half - cy))));
        let ox = fx - f32(cx); let oy = fy - f32(cy);
        let dist = length(vec2f(ox, oy));
        if (reach > 0.0 && dist <= reach) {
            let r = (reach - dist) / reach;
            let a = r * r * r * r * strength;
            let sa = sin(a); let ca = cos(a);
            dd += vec2f(ca * ox - sa * oy - ox, oy * ca + sa * ox - oy);
        }
    }
    return dd;
}
fn sparse(c: f32, k: i32) -> f32 {
    let u = ifloor(c);
    let f = c - floor(c);
    let a = select(0.0, cell1(u), bmod(u, k) == 0);
    let b = select(0.0, cell1(u + 1), bmod(u + 1, k) == 0);
    return mix(a, b, s_curve(f));
}
fn bsm(p: vec3f, d: u32) -> f32 { return value_noise(p, d, true); }

fn bryce_basis(n: u32, p: vec3f, dim: u32) -> f32 {
    let d = clamp(dim, 1u, 3u);
    switch n {
        case 7u: {
            let k = 8.0 / 255.0;
            if (d == 1u) { return btri(p.x + bn1(p.x) * k); }
            if (d == 2u) { return btri(p.x + p.y + (bn1(p.x) + bn1(p.y)) * k); }
            return btri(p.x + p.y + p.z + (bn1(p.x) + bn1(p.y) + bn1(p.z)) * k);
        }
        case 8u: {
            let dd = vortex_shift(p.x, p.y);
            var q = vec3f(p.x + dd.x, p.y + dd.y, p.z);
            if (d == 3u) {
                let a = length(vec2f(p.x, p.z)) * 0.2 + 2.0;
                let sa = sin(a); let ca = cos(a);
                q.x += (ca * p.x - sa * p.z) * 0.2;
                q.z += (p.z * ca + sa * p.x) * 0.2;
            }
            return rotated_fractal(q);
        }
        case 10u: {
            let t1 = twist2(0.5 * p.x + 0.866025 * p.y, 0.5 * p.y - 0.866025 * p.x, 1.2, 2.0);
            let n1v = bsm(vec3f(t1.x, t1.y, p.z), d) * (1.0 / 3.0);
            let t2 = twist2(0.17675 * p.x - 0.17675 * p.y, -0.17675 * p.x - 0.17675 * p.y, 1.2, 3.0);
            return n1v + bsm(vec3f(t2.y, t2.x, p.z * 0.25), d) * (2.0 / 3.0);
        }
        case 11u: {
            let q = p * 2.5;
            return min(spot_grid(q, d, 20) + spot_grid(q + vec3f(210.31, -210.35, 210.37), d, 20), 1.0);
        }
        case 4u, 13u: { return bcells(p, d); }
        case 21u: {
            let h = p * 0.5;
            let s0 = bsm(vec3f(h.x, h.z, h.y), 2u);
            let q = h * 0.2;
            let w10 = s0 + bsm(vec3f(q.z, q.x, q.y), 3u) * 8.0;
            let w18 = s0 + bsm(vec3f(q.x, q.z, q.y + 12.7), 3u) * 7.0;
            var m = sparse(w10 + h.y + 2.5, 8);
            if (d >= 2u) { m = max(m, sparse(h.x + w18, 4)); }
            if (d == 3u) { m = max(m, sparse(h.z + w10, 4)); }
            let r = (255.0 - m) * 0.01568627451;
            let v = 1.0 - exp(-r * r) - bsm(p, 3u) * 0.2;
            return max(v - sparse(h.y + w18, 4) / 255.0 * bsm(vec3f(p.x, p.z, p.y) * 0.75, 3u), 0.0);
        }
        case 23u: {
            var v = 0.0;
            let count = select(2, 4, d == 3u);
            for (var k = 0; k < count; k++) {
                var o = vec3f(0.0);
                if (k == 1) { o = vec3f(9.0, 120.0, 332.0); }
                if (k == 2) { o = vec3f(822.5, 821.5, 441.0); }
                if (k == 3) { o = vec3f(321.5, 555.5, 842.5); }
                v = max(v, domes(pebble_warp(p + o), d));
            }
            return v;
        }
        case 24u: { return 2.0 * split_grid(vec3f(0.5 + 0.25 * p.x, 0.5 + 0.25 * p.y, 0.875 + 0.25 * p.z), d); }
        case 12u: {
            var q = (p + vec3f(1.0)) * 0.5;
            if (bcells(q, d) > 0.1) {
                q = q * 2.0;
                if (bcells(q, d) > 0.6) {
                    q = q * 2.0;
                    if (bcells(q, d) > 0.9) { q = q * 2.0; }
                }
            }
            if (d == 1u) { return abs(sin(q.x)); }
            if (d == 2u) { return abs(sin(q.x) * sin(q.y)); }
            return abs(sin(q.x) * sin(q.y) * sin(q.z));
        }
        case 14u: { return bridges(p.x, p.y, p.z, d); }
        case 15u: {
            let sv = bsm(p * 0.25, d);
            var v = clamp(bsm(p, d) * 0.4 + sv * 1.5 - 0.5, 0.0, 1.0);
            v = s_curve(s_curve(v));
            v = clamp(abs((s_curve(v) - 0.5) * 2.3), 0.0, 1.0);
            return s_curve(s_curve(v));
        }
        case 16u: { return bridges(p.x, 0.5 * p.x - 0.866025 * p.y, 0.5 * p.z + 0.866025 * p.y, d); }
        case 17u: {
            var sum = 0.0; var w = 0.2; var f = 0.7;
            for (var k = 0; k < 6; k++) {
                var c = vec3f(-210.0, -207.0, 234.0);
                if (k == 1) { c = vec3f(150.0, 310.0, -107.0); }
                if (k == 2) { c = vec3f(-320.0, 197.0, 326.0); }
                if (k == 3) { c = vec3f(-70.0, -128.0, 38.0); }
                if (k == 4) { c = vec3f(-270.0, 453.0, -154.0); }
                if (k == 5) { c = vec3f(104.0, -300.0, -433.0); }
                var r = abs(p.x - c.x);
                if (d == 2u) { r = length(vec2f(p.x - c.x, p.y - c.y)); }
                if (d == 3u) { r = length(p - c); }
                sum += (sin(r * f) + 1.0) * w;
                f *= 1.0 / 0.7;
                w *= 0.7;
            }
            return min(sum, 1.0);
        }
        case 18u: {
            let a = bsm(p, d);
            let b = bsm(vec3f(-0.25 * p.x + 0.433018 * p.y, -0.25 * p.y - 0.433018 * p.x, p.z), d);
            return clamp(bn1((a + b) * 16.0) / 255.0, 0.0, 1.0);
        }
        case 19u: {
            if (d == 1u) { return btri(p.x); }
            if (d == 2u) { return btri(p.x) * btri(p.y); }
            return btri(p.x) * btri(p.y) * btri(p.z);
        }
        case 20u: {
            let v = clamp(bsm(p * 0.25, d) * 1.5 + bsm(p, d) * 0.5 - 0.5, 0.0, 1.0);
            return s_curve(s_curve(s_curve(v)));
        }
        case 22u: {
            if (d == 1u) {
                let a = bsm(p, 1u);
                let b = bsm(vec3f(77.33 + p.x * 1.2, p.y, p.z), 1u);
                let m = bsm(vec3f(177.66 + p.x * 0.075, p.y, p.z), 1u);
                return (b - a) * m + a;
            }
            let q = vec3f(0.5 * p.x + 0.866025 * p.y, -0.866025 * p.x + 0.5 * p.y, p.z) * 0.0333;
            let k = (bsm(q, d) + 1.0) * 0.5;
            let sv = (bsm(q + vec3f(123.15), d) + 2.0) * 0.5;
            let a = bsm(p * sv, d);
            let b = bsm(vec3f(0.5 * p.x - 0.866025 * p.y, 0.866025 * p.x + 0.5 * p.y, p.z) * k, d);
            let m = bsm(vec3f(0.866025 * p.y + 0.5 * p.x, 0.5 * p.x - 0.866025 * p.y, p.z) * 0.33, d);
            return (b - a) * m + a;
        }
        case 25u: {
            if (d == 1u) { return min(abs(p.x), 1.0); }
            if (d == 2u) { return min(length(vec2f(p.x, p.y)), 1.0); }
            return min(length(p), 1.0);
        }
        case 9u: { return rotated_fractal(p); }
        default: { return value_noise(p, dim, true); }
    }
}

fn turn_pt(p: vec3f, shrink: f32) -> vec3f {
    return vec3f((425.0 + 0.984 * p.x - 0.173 * p.y) * shrink, (0.173 * p.x + 0.984 * p.y + 733.0) * shrink, (p.z + 523.0) * shrink);
}



fn twist2(a: f32, b: f32, f: f32, amp: f32) -> vec2f {
    let a2 = a + amp * value_noise(vec3f(a * f, b * f, 0.0), 2u, true);
    let b2 = b + amp * value_noise(vec3f((a2 + 205.55) * f, (b + 125.37) * f, 0.0), 2u, true);
    return vec2f(a2, b2);
}

// the point Swirl mode starts its average from
fn swirl_point(p: vec3f) -> vec3f {
    let a = p * 0.25;
    let t1 = twist2(0.5 * a.x + 0.866025 * a.y, -0.866025 * a.x + 0.5 * a.y, 1.2, 2.0);
    let n1 = smooth3(vec3f(t1.x, t1.y, a.z));
    // twist(&mut b2, &mut a2): b2 moves first
    let t2 = twist2(0.17675 * a.x - 0.17675 * a.y, -0.17675 * a.x - 0.17675 * a.y, 1.2, 3.0);
    let n2 = smooth3(vec3f(t2.y, t2.x, a.z * 0.25));
    let ang = (n1 / 3.0 + n2 * 2.0 / 3.0) * TAU;
    return vec3f((p.x + 12.0 * cos(ang)) * 0.5, (p.y + 12.0 * sin(ang)) * 0.5, p.z * 0.5);
}

fn axes_point(p: vec3f, j: u32, dim: u32) -> vec3f {
    var q = p;
    if (j >= 3u) { q = p * 0.5; }
    let jj = j % 3u;
    if (jj == 1u) { return vec3f(-q.z, q.y, q.x); }
    if (jj == 2u) {
        if (dim == 1u) { return vec3f(-q.y, q.x, q.z); }
        return vec3f(q.x, q.z, q.y);
    }
    return q;
}

// a basis with extra octaves combined by a mode (noise.rs octaves), written as one loop with
// one evaluation of the basis so the GPU compiler keeps it small
fn octaves(b: u32, p: vec3f, dim: u32, octs: u32, mode: u32) -> f32 {
    let n = min(octs, 9u);
    var cnt = n + 1u;
    if (mode == 8u) { cnt = 2u * (n + 1u); }
    if (mode == 9u || mode == 10u) { cnt = 1u + min(n, 5u); }
    if (mode > 12u) { cnt = 1u; }
    var q = p;
    if (mode == 11u) { q = swirl_point(p); }
    if (mode == 4u && n > 0u) { q = p * pow(0.5, f32(max(i32(n) - 1, 1))); }
    var sum = 0.0;
    var w = 1.0;
    var wsum = 0.0;
    var v = 0.0;
    var v2 = 0.0;
    var prev = 0.0;
    var ea = 0.0;
    let grow = select(select(select(1.8, 1.5, mode == 2u), 2.0, mode == 0u), 1.8, mode == 5u);
    for (var j = 0u; j < cnt; j++) {
        var x = q;
        if (mode == 8u && (j & 1u) == 1u) { x = q + vec3f(0.15); }
        if (mode == 9u || mode == 10u) { x = axes_point(p, j, dim); }
        let fv = basis_eval(b, x, dim);
        switch mode {
            case 0u, 1u, 2u, 5u, 11u: {
                if (j > 0u) { w *= grow; }
                sum += fv * w;
                wsum += w;
                if (mode == 5u) { q = turn_pt(q, 0.65); } else { q = q * 0.5; }
            }
            case 3u: {
                if (j == 0u) { v = fv; } else { w *= 1.5; v = max(v, fv * w); }
                q = vec3f(425.0 + 0.656 * q.x - 0.11533333333 * q.y, 0.656 * q.y + 0.11533333333 * q.x + 733.0, 523.0 + 0.6666 * q.z);
            }
            case 4u: {
                if (j == 0u) { prev = fv; sum = fv; wsum = 1.0; }
                else { w *= 0.65; prev = (prev + 0.1) * fv * w; sum += prev; wsum += w; }
                let rx = q.x * 0.9396 - q.y * 0.342;
                let ry = q.y * 0.9396 + q.x * 0.342;
                q = vec3f(2.0 * rx, 2.0 * ry, 2.0 * q.z);
            }
            case 6u: {
                if (j == 0u) { v = fv; } else { v = min(v, fv); }
                q = turn_pt(q, 0.75);
            }
            case 7u: {
                if (j == 0u) { v = fv; } else { v *= fv; }
                q = turn_pt(q, 0.6);
            }
            case 8u: {
                if ((j & 1u) == 0u) {
                    ea = fv;
                } else {
                    let e = min(abs((ea - fv) * f32(n + 8u)), 1.0);
                    if (j > 1u) { w *= 1.8; }
                    sum += e * w;
                    wsum += w;
                    q = q * 0.5;
                }
            }
            case 9u, 10u: {
                let mx = mode == 9u;
                if (j < 3u) {
                    if (j == 0u) { v = fv; } else { v = select(min(v, fv), max(v, fv), mx); }
                } else {
                    if (j == 3u) { v2 = fv; } else { v2 = select(min(v2, fv), max(v2, fv), mx); }
                }
            }
            case 12u: {
                if (j == 0u) { v = fv; } else { v = max(v, fv); }
                q = q * 0.95 + vec3f(331.33);
            }
            default: { v = fv; }
        }
    }
    switch mode {
        case 0u, 1u, 2u, 4u, 5u, 8u, 11u: { return sum / wsum; }
        case 3u: { return v / w; }
        case 9u, 10u: { if (n <= 2u) { return v; } return (v + v2) * 0.5; }
        default: { return v; }
    }
}

// ---------------------------------------------------------------- textures (texture.rs)

fn bias_e(b: f32, x: f32) -> f32 {
    if (b <= 0.0) { return 0.0; }
    return spow(max(x, 0.0), log(b) / log(0.5));
}
fn gain_e(g: f32, x: f32) -> f32 {
    if (x < 0.5) { return bias_e(1.0 - g, 2.0 * x) * 0.5; }
    return 1.0 - bias_e(1.0 - g, 2.0 - 2.0 * x) * 0.5;
}

// a Bryce filter at word f: kind, steps, a, b; ctx = (altitude, slope)
fn bryce_filter(f: u32, v: f32, alt: f32, slope: f32) -> f32 {
    let kind = du(f);
    let steps = i32(du(f + 1u));
    let a = df(f + 2u);
    let b = df(f + 3u);
    let g0 = slope;
    let g1 = alt;
    var x = 0.0;
    switch kind {
        case 0u: { return v; }
        case 1u: {
            let xx = a * v + b;
            if (steps <= 0) { return 1.0; }
            for (var k = 0; k < steps; k++) {
                let kk = f32(k) / f32(steps);
                if (xx <= kk) { return kk; }
            }
            return 1.0;
        }
        case 2u: { return s_curve(fract_e(a * v + b)); }
        case 3u: { x = b + (sin(a * v) + 1.0) * 0.5; }
        case 4u: {
            let xx = clamp(abs(a * v + b), 0.0, 1.0);
            return select((xx + 0.5) * xx, xx, xx >= 0.5);
        }
        case 5u: {
            var pp = 0.0;
            if (a == 2.0) { pp = v * v; } else if (a == 0.5) { pp = sqrt(max(v, 0.0)); } else { pp = spow(max(v, 0.0), a); }
            x = pp + b;
        }
        case 6u: {
            let xx = (b + v) * a;
            return exp(-xx * xx);
        }
        case 7u: { x = a * v + b; }
        case 8u: {
            let xx = b * v + (g1 * 1.2 - f32(steps) * g0 * 0.5) * a;
            let ff = (g1 - 0.33) * 4.0;
            if (ff <= 0.0) { return 0.0; }
            x = select(xx, ff * xx, ff < 1.0);
        }
        case 9u: { x = (a * g0 + b) * v; }
        case 10u, 11u: { x = (a * g1 + b) * v; }
        case 12u: { return s_curve(s_curve(clamp(a * v + b, 0.0, 1.0))); }
        case 13u: {
            let ff = max(0.9 - f32(steps) * g0, 0.0);
            return s_curve(s_curve(clamp((a * v + b + g1) * ff, 0.0, 1.0)));
        }
        default: { return 0.0; }
    }
    return clamp(x, 0.0, 1.0);
}

fn mat9(m: u32, p: vec3f) -> vec3f { return dm(m, p); }

fn comp_value(c: u32, p: vec3f, alt: f32, slope: f32) -> f32 {
    let has_mat = du(c + C_HASMAT) != 0u;
    var q = vec3f(0.0);
    var r = vec3f(0.0);
    var npre = 0u;
    if (has_mat) {
        q = mat9(c + C_MAT, p);
        if (du(c + C_HASPH) != 0u) {
            r = mat9(c + C_PHMAT, q);
            npre = clamp(du(c + C_PHDIM), 1u, 3u);
        }
    } else {
        let ca = df(c + C_ROT); let sa = df(c + C_ROT + 1u);
        let cb = df(c + C_ROT + 2u); let sb = df(c + C_ROT + 3u);
        let fr = dv(c + C_FREQ);
        let x = ca * p.x + sa * cb * p.y - sa * sb * p.z;
        let y = -sa * p.x + ca * cb * p.y + ca * sb * p.z;
        let z = sb * p.y + cb * p.z;
        q = vec3f(x * fr.x, y * fr.y, z * fr.z);
        let warp = df(c + C_WARP);
        if (warp != 0.0) {
            var wv = vec3f(0.0);
            for (var k = 0; k < 3; k++) {
                var o = vec3f(3.1, 0.0, 0.0);
                if (k == 1) { o = vec3f(0.0, 7.3, 0.0); }
                if (k == 2) { o = vec3f(0.0, 0.0, 11.7); }
                wv[k] = smooth3(q * 0.5 + o);
            }
            q = q + (wv * 2.0 - vec3f(1.0)) * (warp * 2.0);
        }
    }
    // the phase pushes (one octave sum per axis), then the component's own value
    var v = 0.0;
    for (var k = 0u; k <= npre; k++) {
        var b = du(c + C_BASIS);
        var dm_ = du(c + C_DIM);
        var oc = du(c + C_OCT);
        var cm = du(c + C_COMB);
        var x = q;
        if (k < npre) {
            b = du(c + C_PHBASIS);
            dm_ = du(c + C_PHDIM);
            oc = du(c + C_PHOCT);
            cm = du(c + C_PHCOMB);
            x = r;
            if (k == 1u) { x = vec3f(r.y, r.z, r.x); }
            if (k == 2u) { x = vec3f(r.z, r.x, r.y); }
        }
        let o = octaves(b, x, dm_, oc, cm);
        if (k < npre) { q[k] += o * df(c + C_PHAMT); } else { v = o; }
    }
    if (has_mat) {
        if (du(c + C_HASFILT) != 0u) { return bryce_filter(c + C_FILT, v, alt, slope); }
        return clamp(v, 0.0, 1.0);
    }
    if (du(c + C_HASLIN) != 0u) {
        return clamp(v * df(c + C_LIN) + df(c + C_LIN + 1u), 0.0, 1.0);
    }
    let g = gain_e(clamp(df(c + C_GAIN), 0.01, 0.99), clamp(v, 0.0, 1.0));
    let lo = df(c + C_LOW);
    let hi = df(c + C_HIGH);
    if (hi > lo) { return smoothstep_e(lo, hi, g); }
    return g;
}

fn comp_color(c: u32, v0: f32) -> vec3f {
    let v = clamp(v0, 0.0, 1.0);
    let a = dv(c + C_COLA);
    let b = dv(c + C_COLB);
    if (du(c + C_HASMID) != 0u) {
        let m = dv(c + C_COLMID);
        if (v < 0.5) { return mix(a, m, v * 2.0); }
        return mix(m, b, (v - 0.5) * 2.0);
    }
    return mix(a, b, v);
}

struct TexS { color: vec3f, value: f32 }

fn tex_lerp(a: TexS, b: TexS, t0: f32) -> TexS {
    let t = clamp(t0, 0.0, 1.0);
    return TexS(mix(a.color, b.color, t), a.value + (b.value - a.value) * t);
}

fn overlay1(x: f32, y: f32) -> f32 {
    if (x >= 0.5) { return 1.0 - 2.0 * (1.0 - x) * (1.0 - y); }
    return 2.0 * x * y;
}

fn combine(mode: u32, a: TexS, b: TexS, p: vec3f, alt: f32, slope: f32) -> TexS {
    switch mode {
        case 0u: { return TexS((a.color + b.color) * 0.5, (a.value + b.value) * 0.5); }
        case 1u: { return TexS(a.color * b.color, a.value * b.value); }
        case 2u: { if (b.value > a.value) { return b; } return a; }
        case 3u: { if (b.value < a.value) { return b; } return a; }
        case 4u: { return TexS(clamp(a.color + b.color - vec3f(0.5), vec3f(0.0), vec3f(1.0)), clamp(a.value + b.value - 0.5, 0.0, 1.0)); }
        case 5u: { return TexS(clamp(a.color - b.color, vec3f(0.0), vec3f(1.0)), clamp(a.value - b.value, 0.0, 1.0)); }
        case 6u: {
            return TexS(vec3f(overlay1(a.color.x, b.color.x), overlay1(a.color.y, b.color.y), overlay1(a.color.z, b.color.z)), overlay1(a.value, b.value));
        }
        case 7u: { return TexS(abs(b.color - a.color), abs(b.value - a.value)); }
        case 8u: { return tex_lerp(a, b, a.value); }
        case 9u: { return tex_lerp(a, b, b.value); }
        case 10u: { return tex_lerp(a, b, alt); }
        case 11u: { return tex_lerp(a, b, smoothstep_e(0.25, 0.6, slope)); }
        case 12u: {
            let m = rotated_fractal(vec3f(p.x * 0.125, p.y * 0.25, p.z * 0.125));
            return tex_lerp(a, b, smoothstep_e(0.0, 1.0, smoothstep_e(0.3, 0.7, m)));
        }
        case 13u: { return tex_lerp(a, b, 3.0 * (a.value - b.value)); }
        default: { return a; }
    }
}

fn tex_map(t: u32, world: vec3f, local: vec3f, size: vec3f) -> vec3f {
    let s = df(t + T_INVSCALE);
    switch du(t + T_MAPPING) {
        case 0u: { return local * size * s; }
        case 1u: { return world * s; }
        case 2u: { return vec3f(world.x, world.z, 0.0) * s; }
        case 3u: {
            let l = normalize(local);
            let u = atan2(-l.x, l.z) / TAU;
            let v = (PI - acos(clamp(l.y, -1.0, 1.0))) / PI;
            return vec3f(u * 8.0, v * 4.0, 0.0) * (s * max3(size) * 0.25);
        }
        case 4u: {
            let u = atan2(-local.x, local.z) / TAU;
            return vec3f(u * 8.0, (local.y + 1.0) * 2.0, 0.0) * (s * max3(size) * 0.25);
        }
        case 5u: {
            let p = world * s;
            return vec3f(rotated_fractal(p * 10.0) * 10.0, rotated_fractal(vec3f(p.y, p.x, -p.z) * 10.0) * 10.0, 0.0);
        }
        default: { return local * (5.0 * s); }
    }
}

fn tex_eval(t: u32, p: vec3f, alt: f32, slope: f32) -> TexS {
    let n = du(t + T_NCOMP);
    if (n == 0u) { return TexS(vec3f(0.5), 0.5); }
    var acc = TexS(vec3f(0.5), 0.5);
    for (var k = 0u; k < n; k++) {
        let c = t + T_COMPS + k * COMP_STRIDE;
        var at = p;
        if (k > 0u && du(c + C_HASMAT) == 0u) { at = p + vec3f(17.1, 3.3, 9.7) * f32(k); }
        let vb = comp_value(c, at, alt, slope);
        let sb = TexS(comp_color(c, vb), vb);
        if (k == 0u) { acc = sb; } else { acc = combine(du(t + T_BLEND), acc, sb, p, alt, slope); }
    }
    if (du(t + T_HAS_OUT) != 0u) {
        if (du(t + T_OUT_FILTER) != 0u) {
            acc.value = bryce_filter(t + T_OUT_FILTER + 1u, acc.value, alt, slope);
        }
        var c = dv(t + T_OUT_COLS);
        if (du(t + T_OUT_FLAT) == 0u) {
            let v = clamp(acc.value, 0.0, 1.0);
            if (v < 0.5) { c = mix(dv(t + T_OUT_COLS), dv(t + T_OUT_COLS + 3u), v * 2.0); }
            else { c = mix(dv(t + T_OUT_COLS + 3u), dv(t + T_OUT_COLS + 6u), (v - 0.5) * 2.0); }
        }
        acc.color = mix(acc.color, c, df(t + T_OUT_MIX));
    }
    return acc;
}

// ---------------------------------------------------------------- pictures (image_map.rs)

fn texel(pic: u32, x0: i32, y0: i32) -> vec4f {
    let r = du(H_PIC_OFF) + pic * PIC_STRIDE;
    let w = i32(du(r));
    let h = i32(du(r + 1u));
    let x = ((x0 % w) + w) % w;
    let y = ((y0 % h) + h) % h;
    let i = u32(y * w + x);
    if (du(r + 2u) != 0u) {
        let o = du(r + 3u) + i * 4u;
        return vec4f(df(o), df(o + 1u), df(o + 2u), df(o + 3u));
    }
    return unpack4x8unorm(du(du(r + 3u) + i));
}

fn pic_sample(pic: u32, u: f32, v: f32) -> vec4f {
    let r = du(H_PIC_OFF) + pic * PIC_STRIDE;
    let x = u * f32(du(r)) - 0.5;
    let y = (1.0 - v) * f32(du(r + 1u)) - 0.5;
    let fx = x - floor(x);
    let fy = y - floor(y);
    let xi = ifloor(x);
    let yi = ifloor(y);
    var c: array<vec4f, 4>;
    for (var k = 0; k < 4; k++) {
        c[k] = texel(pic, xi + (k & 1), yi + (k >> 1u));
    }
    return mix(mix(c[0], c[1], fx), mix(c[2], c[3], fx), fy);
}

// a slot of a material's maps: (picture, strength, invert)
fn slot_at(maps: u32, k: u32) -> u32 { return maps + P_SLOTS + k * 3u; }
fn slot_on(maps: u32, k: u32) -> bool { return maps != NONE && du(slot_at(maps, k)) != NONE; }
fn slot_rgba(s: u32, u: f32, v: f32) -> vec4f {
    var c = pic_sample(du(s), u, v);
    if (du(s + 2u) != 0u) {
        c = vec4f(vec3f(1.0) - clamp(c.xyz, vec3f(0.0), vec3f(1.0)), c.w);
    }
    return c;
}
fn slot_value(s: u32, u: f32, v: f32) -> f32 { return lum(slot_rgba(s, u, v).xyz); }

fn env_color(s: u32, d: vec3f) -> vec3f {
    let u = atan2(d.x, d.z) / TAU + 0.5;
    let v = asin(clamp(d.y, -1.0, 1.0)) / PI + 0.5;
    return slot_rgba(s, u, v).xyz * df(s + 1u);
}

// family: 0 round, 1 tube, 2 boxy, 3 flat, 4 infinite
fn family(kind: u32) -> u32 {
    switch kind {
        case 0u: { return 0u; }
        case 2u, 3u, 5u: { return 1u; }
        case 1u, 4u, 10u: { return 2u; }
        case 6u, 7u, 9u: { return 3u; }
        default: { return 4u; }
    }
}

fn fit(kind: u32, l: vec3f) -> vec3f {
    if (kind == K_CUBE) { return l * 2.0; }
    if (kind == K_TERRAIN) { return vec3f(l.x * 2.0, l.y * 2.0 - 1.0, l.z * 2.0); }
    return l;
}

fn half1(x: f32) -> f32 { return (x + 1.0) * 0.5; }

fn maps_uv(maps: u32, fam: u32, p: vec3f, n: vec3f, has_uv: bool, muv: vec2f, world: vec3f) -> vec2f {
    let tile = vec2f(df(maps + P_TILE), df(maps + P_TILE + 1u));
    let off = vec2f(df(maps + P_OFFSET), df(maps + P_OFFSET + 1u));
    var proj = du(maps + P_PROJ);
    if (proj == 0u) {
        if (has_uv) { return muv * tile + off; }
        switch fam {
            case 0u: { proj = 5u; }
            case 1u: { proj = 6u; }
            case 2u: { proj = 4u; }
            case 3u: { proj = 1u; }
            default: { proj = 7u; }
        }
    }
    var uv = vec2f(0.0);
    switch proj {
        case 2u: { uv = vec2f(half1(p.x), half1(p.y)); }
        case 3u: { uv = vec2f(half1(-p.z), half1(p.y)); }
        case 4u: {
            let a = abs(n);
            if (a.y >= a.x && a.y >= a.z) {
                uv = vec2f(half1(p.x), half1(select(-p.z, p.z, n.y > 0.0)));
            } else if (a.x >= a.z) {
                uv = vec2f(half1(select(-p.z, p.z, n.x > 0.0)), half1(p.y));
            } else {
                uv = vec2f(half1(select(p.x, -p.x, n.z > 0.0)), half1(p.y));
            }
        }
        case 5u: {
            let l = max(length(p), 1e-12);
            uv = vec2f(atan2(p.x, -p.z) / TAU + 0.5, asin(clamp(p.y / l, -1.0, 1.0)) / PI + 0.5);
        }
        case 6u: { uv = vec2f(atan2(p.x, -p.z) / TAU + 0.5, half1(p.y)); }
        case 7u: { uv = vec2f(world.x / 20.0, world.z / 20.0); }
        default: { uv = vec2f(half1(p.x), half1(p.z)); }
    }
    return uv * tile + off;
}

// ---------------------------------------------------------------- rays and hits

struct Ray { o: vec3f, d: vec3f }

struct Hit {
    found: bool,
    t: f32,
    p: vec3f,
    n: vec3f,
    local: vec3f,
    obj: u32,
    alt: f32,
    ln: vec3f,
    has_uv: bool,
    uv: vec2f,
    tangent: vec3f,
    part: u32,
    has_vcol: bool,
    vcol: vec3f,
    // melted metaballs: up to four members and their shares (all 0 otherwise)
    mix_obj: vec4<u32>,
    mix_w: vec4f,
}

fn no_hit() -> Hit {
    return Hit(false, INF, vec3f(0.0), vec3f(0.0, 1.0, 0.0), vec3f(0.0), 0u, 0.0, vec3f(0.0, 1.0, 0.0), false, vec2f(0.0), vec3f(0.0), 0u, false, vec3f(1.0), vec4<u32>(0u), vec4f(0.0));
}

// a hit in an object's own space: distance, normal, and the triangle of a model
struct LH { ok: bool, t: f32, n: vec3f, tri: u32, b1: f32, b2: f32 }
fn lh_none() -> LH { return LH(false, 0.0, vec3f(0.0), NONE, 0.0, 0.0); }
fn lh(t: f32, n: vec3f) -> LH { return LH(true, t, n, NONE, 0.0, 0.0); }

// a solid's entry and exit along a ray, with their normals
struct Iv { ok: bool, a: f32, na: vec3f, b: f32, nb: vec3f }
fn iv_none() -> Iv { return Iv(false, 0.0, vec3f(0.0), 0.0, vec3f(0.0)); }

fn sphere_iv(o: vec3f, d: vec3f) -> Iv {
    let dl = length(d);
    if (dl < 1e-30) { return iv_none(); }
    let dn = d / dl;
    let l = -o;
    let b = dot(l, dn);
    let disc = 1.0 - (dot(l, l) - b * b);
    if (disc < 0.0) { return iv_none(); }
    let s = sqrt(disc);
    let a = (b - s) / dl;
    let e = (b + s) / dl;
    return Iv(true, a, o + d * a, e, o + d * e);
}

// convex solids from planes n.p <= dist: the cube's six and the pyramid's five
fn plane_of(kind: u32, i: u32) -> vec4f {
    if (kind == K_CUBE) {
        switch i {
            case 0u: { return vec4f(1.0, 0.0, 0.0, 0.5); }
            case 1u: { return vec4f(-1.0, 0.0, 0.0, 0.5); }
            case 2u: { return vec4f(0.0, 1.0, 0.0, 0.5); }
            case 3u: { return vec4f(0.0, -1.0, 0.0, 0.5); }
            case 4u: { return vec4f(0.0, 0.0, 1.0, 0.5); }
            default: { return vec4f(0.0, 0.0, -1.0, 0.5); }
        }
    }
    let k = 0.4472135955;
    switch i {
        case 0u: { return vec4f(2.0 * k, k, 0.0, k); }
        case 1u: { return vec4f(-2.0 * k, k, 0.0, k); }
        case 2u: { return vec4f(0.0, k, 2.0 * k, k); }
        case 3u: { return vec4f(0.0, k, -2.0 * k, k); }
        default: { return vec4f(0.0, -1.0, 0.0, 1.0); }
    }
}

fn convex_iv(kind: u32, o: vec3f, d: vec3f) -> Iv {
    var t0 = -INF;
    var t1 = INF;
    var n0 = vec3f(0.0, 1.0, 0.0);
    var n1 = vec3f(0.0, 1.0, 0.0);
    let count = select(5u, 6u, kind == K_CUBE);
    for (var i = 0u; i < count; i++) {
        let pl = plane_of(kind, i);
        let n = pl.xyz;
        let nd = dot(n, d);
        let no = dot(n, o) - pl.w;
        if (abs(nd) < 1e-6) {
            if (no > 0.0) { return iv_none(); }
            continue;
        }
        let t = -no / nd;
        if (nd < 0.0) {
            if (t > t0) { t0 = t; n0 = n; }
        } else if (t < t1) {
            t1 = t; n1 = n;
        }
        if (t0 > t1) { return iv_none(); }
    }
    return Iv(true, t0, n0, t1, n1);
}

fn quad_roots(a: f32, b: f32, c: f32) -> vec3f {
    // (found, r0, r1), sorted
    if (abs(a) < 1e-10) { return vec3f(0.0); }
    let disc = b * b - 4.0 * a * c;
    if (disc <= 0.0) { return vec3f(0.0); }
    let s = sqrt(disc);
    var q = -0.5 * (b + s);
    if (b < 0.0) { q = -0.5 * (b - s); }
    let r0 = q / a;
    let r1 = c / q;
    return vec3f(1.0, min(r0, r1), max(r0, r1));
}

fn cylinder_iv(o: vec3f, d: vec3f) -> Iv {
    var t0 = -INF;
    var t1 = INF;
    var n0 = vec3f(0.0, 1.0, 0.0);
    var n1 = vec3f(0.0, 1.0, 0.0);
    if (abs(d.y) < 1e-5) {
        if (abs(o.y) > 1.0) { return iv_none(); }
    } else {
        let ta = (-1.0 - o.y) / d.y;
        let tb = (1.0 - o.y) / d.y;
        if (ta < tb) { t0 = ta; n0 = vec3f(0.0, -1.0, 0.0); t1 = tb; n1 = vec3f(0.0, 1.0, 0.0); }
        else { t0 = tb; n0 = vec3f(0.0, 1.0, 0.0); t1 = ta; n1 = vec3f(0.0, -1.0, 0.0); }
    }
    let a = d.x * d.x + d.z * d.z;
    let b = 2.0 * (o.x * d.x + o.z * d.z);
    let c = o.x * o.x + o.z * o.z - 1.0;
    if (abs(a) < 1e-10) {
        if (c > 0.0) { return iv_none(); }
    } else {
        let r = quad_roots(a, b, c);
        if (r.x == 0.0) { return iv_none(); }
        if (r.y > t0) { t0 = r.y; let p = o + d * r.y; n0 = vec3f(p.x, 0.0, p.z); }
        if (r.z < t1) { t1 = r.z; let p = o + d * r.z; n1 = vec3f(p.x, 0.0, p.z); }
    }
    if (t0 > t1) { return iv_none(); }
    return Iv(true, t0, n0, t1, n1);
}

fn cone_normal(o: vec3f, d: vec3f, t: f32) -> vec3f {
    let p = o + d * t;
    return vec3f(p.x, 0.25 * (1.0 - p.y), p.z);
}

fn cone_iv(o: vec3f, d: vec3f) -> Iv {
    var t0 = -INF;
    var t1 = INF;
    var n0 = vec3f(0.0, 1.0, 0.0);
    var n1 = vec3f(0.0, 1.0, 0.0);
    if (abs(d.y) < 1e-5) {
        if (abs(o.y) > 1.0) { return iv_none(); }
    } else {
        let ta = (-1.0 - o.y) / d.y;
        let tb = (1.0 - o.y) / d.y;
        if (ta < tb) { t0 = ta; n0 = vec3f(0.0, -1.0, 0.0); t1 = tb; n1 = vec3f(0.0, 1.0, 0.0); }
        else { t0 = tb; n0 = vec3f(0.0, 1.0, 0.0); t1 = ta; n1 = vec3f(0.0, -1.0, 0.0); }
    }
    let ky = 0.25;
    let a = d.x * d.x + d.z * d.z - ky * d.y * d.y;
    let b = 2.0 * (o.x * d.x + o.z * d.z) + 2.0 * ky * (1.0 - o.y) * d.y;
    let c = o.x * o.x + o.z * o.z - ky * (1.0 - o.y) * (1.0 - o.y);
    if (abs(a) < 1e-10) {
        if (abs(b) < 1e-12) {
            if (c > 0.0) { return iv_none(); }
        } else {
            let t = -c / b;
            if (b > 0.0) {
                if (t < t1) { t1 = t; n1 = cone_normal(o, d, t); }
            } else if (t > t0) {
                t0 = t; n0 = cone_normal(o, d, t);
            }
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if (disc <= 0.0) {
            if (c > 0.0) { return iv_none(); }
        } else {
            let s = sqrt(disc);
            let q0 = (-b - s) / (2.0 * a);
            let q1 = (-b + s) / (2.0 * a);
            let ra = min(q0, q1);
            let rb = max(q0, q1);
            if (a > 0.0) {
                if (ra > t0) { t0 = ra; n0 = cone_normal(o, d, ra); }
                if (rb < t1) { t1 = rb; n1 = cone_normal(o, d, rb); }
            } else {
                let ia = (o.y + d.y * (ra - 1e-9)) <= 1.0;
                if (ia && ra > t0 && ra < t1) {
                    t1 = ra; n1 = cone_normal(o, d, ra);
                } else if (rb > t0 && rb < t1) {
                    t0 = rb; n0 = cone_normal(o, d, rb);
                }
            }
        }
    }
    if (t0 > t1) { return iv_none(); }
    return Iv(true, t0, n0, t1, n1);
}

fn solid_iv(kind: u32, o: vec3f, d: vec3f) -> Iv {
    switch kind {
        case 0u: { return sphere_iv(o, d); }
        case 1u, 4u: { return convex_iv(kind, o, d); }
        case 2u: { return cylinder_iv(o, d); }
        case 3u: { return cone_iv(o, d); }
        default: { return iv_none(); }
    }
}

fn first_of(iv: Iv, tmin: f32, tmax: f32) -> LH {
    if (!iv.ok) { return lh_none(); }
    if (iv.a > tmin && iv.a < tmax) { return lh(iv.a, iv.na); }
    if (iv.b > tmin && iv.b < tmax) { return lh(iv.b, iv.nb); }
    return lh_none();
}

fn torus_sdf(p: vec3f, big_r: f32, r: f32) -> f32 {
    let q = sqrt(p.x * p.x + p.z * p.z) - big_r;
    return sqrt(q * q + p.y * p.y) - r;
}

fn torus_normal(p: vec3f, big_r: f32) -> vec3f {
    let rho = max(sqrt(p.x * p.x + p.z * p.z), 1e-12);
    let k = (rho - big_r) / rho;
    return vec3f(p.x * k, p.y, p.z * k);
}

fn torus_hit(o: vec3f, d: vec3f, minor: f32, tmin: f32, tmax: f32) -> LH {
    let r = clamp(minor, 0.01, 0.5);
    let big_r = 1.0 - r;
    // the box round it
    var b0 = -INF;
    var b1 = INF;
    let lo = vec3f(-1.0, -r, -1.0);
    let hi = vec3f(1.0, r, 1.0);
    for (var a = 0; a < 3; a++) {
        if (abs(d[a]) < 1e-6) {
            if (o[a] < lo[a] || o[a] > hi[a]) { return lh_none(); }
            continue;
        }
        let ta = (lo[a] - o[a]) / d[a];
        let tb = (hi[a] - o[a]) / d[a];
        b0 = max(b0, min(ta, tb));
        b1 = min(b1, max(ta, tb));
        if (b0 > b1) { return lh_none(); }
    }
    let dl = length(d);
    let dn = d / dl;
    var s = max(b0, tmin) * dl;
    let s_end = min(b1, tmax) * dl;
    if (s > s_end) { return lh_none(); }
    var inside = torus_sdf(o + dn * s, big_r, r) < 0.0;
    for (var i = 0; i < 256; i++) {
        let p = o + dn * s;
        let dist = torus_sdf(p, big_r, r);
        let dd = select(dist, -dist, inside);
        if (dd < 2e-5 * (1.0 + s)) {
            let t = s / dl;
            if (t > tmin && t < tmax) { return lh(t, torus_normal(p, big_r)); }
            inside = !inside;
            s += 1e-3;
            continue;
        }
        s += max(dd, 1e-5);
        if (s > s_end) { return lh_none(); }
    }
    return lh_none();
}

fn flat_hit(kind: u32, o: vec3f, d: vec3f, tmin: f32, tmax: f32) -> LH {
    if (abs(d.y) < 1e-4 * max(length(d), 1e-30)) { return lh_none(); }
    let t = -o.y / d.y;
    if (t <= tmin || t >= tmax) { return lh_none(); }
    let p = o + d * t;
    if (kind == K_DISC && p.x * p.x + p.z * p.z > 1.0) { return lh_none(); }
    if (kind == K_SQUARE && (abs(p.x) > 1.0 || abs(p.z) > 1.0)) { return lh_none(); }
    return lh(t, vec3f(0.0, 1.0, 0.0));
}

// ---- terrain (terrain.rs)

fn tget(tr: u32, i: u32, j: u32) -> f32 {
    let n = du(tr + TR_N);
    return df(du(tr + TR_H) + min(j, n - 1u) * n + min(i, n - 1u));
}

// the two triangles of cell (i, j) in grid space: (t, normal) or t < 0
fn cell_hit(tr: u32, i: u32, j: u32, o: vec3f, d: vec3f, tmin: f32, tmax: f32) -> vec4f {
    let h00 = tget(tr, i, j);
    let h10 = tget(tr, i + 1u, j);
    let h01 = tget(tr, i, j + 1u);
    let h11 = tget(tr, i + 1u, j + 1u);
    let x0 = f32(i);
    let z0 = f32(j);
    var best = vec4f(-1.0, 0.0, 1.0, 0.0);
    var bt = tmax;
    for (var k = 0; k < 2; k++) {
        var p0 = vec3f(x0, h00, z0);
        var p1 = vec3f(x0 + 1.0, h10, z0);
        var p2 = vec3f(x0, h01, z0 + 1.0);
        if (k == 1) {
            p0 = vec3f(x0 + 1.0, h10, z0);
            p1 = vec3f(x0, h01, z0 + 1.0);
            p2 = vec3f(x0 + 1.0, h11, z0 + 1.0);
        }
        var n = cross(p2 - p0, p1 - p0);
        if (n.y < 0.0) { n = -n; }
        let nd = dot(n, d);
        if (abs(nd) < 1e-6 * length(n) * length(d)) { continue; }
        let t = (dot(n, p0) - dot(n, o)) / nd;
        if (t <= tmin || t >= bt) { continue; }
        let p = o + d * t;
        let fx = p.x - x0;
        let fz = p.z - z0;
        let e = 2e-4;
        var inside = false;
        if (k == 0) { inside = fx >= -e && fz >= -e && fx + fz <= 1.0 + e; }
        else { inside = fx <= 1.0 + e && fz <= 1.0 + e && fx + fz >= 1.0 - e; }
        if (inside) { best = vec4f(t, n); bt = t; }
    }
    return best;
}

fn smooth_normal(tr: u32, gx: f32, gz: f32) -> vec3f {
    let n = du(tr + TR_N);
    let s = f32(n - 1u);
    let i = min(u32(max(floor(gx), 0.0)), n - 2u);
    let j = min(u32(max(floor(gz), 0.0)), n - 2u);
    let fx = clamp(gx - f32(i), 0.0, 1.0);
    let fz = clamp(gz - f32(j), 0.0, 1.0);
    var acc = vec3f(0.0);
    for (var c = 0u; c < 4u; c++) {
        let ii = i + (c & 1u);
        let jj = j + (c >> 1u);
        let e = tget(tr, min(ii + 1u, n - 1u), jj);
        let w = tget(tr, select(ii - 1u, 0u, ii == 0u), jj);
        let so = tget(tr, ii, min(jj + 1u, n - 1u));
        let no = tget(tr, ii, select(jj - 1u, 0u, jj == 0u));
        let wx = select(2.0, 1.0, ii == 0u || ii == n - 1u);
        let wz = select(2.0, 1.0, jj == 0u || jj == n - 1u);
        let v = vec3f(-(e - w) / wx * s, 1.0, -(so - no) / wz * s);
        var wt = (1.0 - fx) * (1.0 - fz);
        if (c == 1u) { wt = fx * (1.0 - fz); }
        if (c == 2u) { wt = (1.0 - fx) * fz; }
        if (c == 3u) { wt = fx * fz; }
        acc += v * wt;
    }
    return normalize(acc);
}

// the fine walk over the cells of one block
fn terrain_block(tr: u32, bi: u32, bj: u32, o: vec3f, d: vec3f, ta: f32, tb: f32, tmin: f32, tmax: f32) -> vec4f {
    let n = du(tr + TR_N);
    let cells = n - 1u;
    let i_lo = bi * TERRAIN_BLOCK;
    let j_lo = bj * TERRAIN_BLOCK;
    let bc = max(min(TERRAIN_BLOCK, cells - i_lo), 1u);
    let bc2 = max(min(TERRAIN_BLOCK, cells - j_lo), 1u);
    let span = max(bc, bc2);
    let oo = o - vec3f(f32(i_lo), 0.0, f32(j_lo));
    let p = oo + d * ta;
    let cmax = i32(span) - 1;
    var i = clamp(ifloor(p.x), 0, cmax);
    var j = clamp(ifloor(p.z), 0, cmax);
    let si = select(-1, 1, d.x > 0.0);
    let sj = select(-1, 1, d.z > 0.0);
    var tnx = INF;
    var dtx = INF;
    if (abs(d.x) > 1e-30) {
        let nb = select(f32(i), f32(i + 1), d.x > 0.0);
        tnx = (nb - oo.x) / d.x;
        dtx = 1.0 / abs(d.x);
    }
    var tnz = INF;
    var dtz = INF;
    if (abs(d.z) > 1e-30) {
        let nb = select(f32(j), f32(j + 1), d.z > 0.0);
        tnz = (nb - oo.z) / d.z;
        dtz = 1.0 / abs(d.z);
    }
    var t = ta;
    for (var it = 0u; it < 64u; it++) {
        let tn = min(min(tnx, tnz), tb);
        let gi = i_lo + u32(i);
        let gj = j_lo + u32(j);
        if (gi < cells && gj < cells) {
            let ya = o.y + d.y * t;
            let yb = o.y + d.y * tn;
            let rmin = min(ya, yb);
            let rmax = max(ya, yb);
            let a = tget(tr, gi, gj); let b = tget(tr, gi + 1u, gj); let c = tget(tr, gi, gj + 1u); let e = tget(tr, gi + 1u, gj + 1u);
            let cmin = min(min(a, b), min(c, e));
            let cmx = max(max(a, b), max(c, e));
            if (!(cmin > rmax + 1e-6 || cmx < rmin - 1e-6)) {
                let h = cell_hit(tr, gi, gj, o, d, max(tmin, t - 1e-5), min(tmax, tn + 1e-5));
                if (h.x >= 0.0) { return h; }
            }
        }
        if (tn >= tb) { break; }
        if (tnx < tnz) { i += si; t = tnx; tnx += dtx; }
        else { j += sj; t = tnz; tnz += dtz; }
        if (i < 0 || j < 0 || i > cmax || j > cmax || t > tb) { break; }
    }
    return vec4f(-1.0, 0.0, 0.0, 0.0);
}

fn terrain_half(tr: u32, lo: vec3f, ld: vec3f, tmin: f32, tmax: f32) -> LH {
    let n = du(tr + TR_N);
    let s = f32(n - 1u);
    let o = vec3f((lo.x + 0.5) * s, lo.y, (lo.z + 0.5) * s);
    let d = vec3f(ld.x * s, ld.y, ld.z * s);
    var t0 = tmin;
    var t1 = tmax;
    let lob = vec3f(0.0, df(tr + TR_HMIN) - 1e-5, 0.0);
    let hib = vec3f(s, df(tr + TR_HMAX) + 1e-5, s);
    for (var a = 0; a < 3; a++) {
        if (abs(d[a]) < 1e-30) {
            if (o[a] < lob[a] || o[a] > hib[a]) { return lh_none(); }
            continue;
        }
        let ta = (lob[a] - o[a]) / d[a];
        let tb = (hib[a] - o[a]) / d[a];
        t0 = max(t0, min(ta, tb));
        t1 = min(t1, max(ta, tb));
        if (t0 > t1) { return lh_none(); }
    }
    let nb = du(tr + TR_NB);
    let bcell = f32(TERRAIN_BLOCK);
    let p = o + d * t0;
    let cmax = i32(nb) - 1;
    var i = clamp(ifloor(p.x / bcell), 0, cmax);
    var j = clamp(ifloor(p.z / bcell), 0, cmax);
    let si = select(-1, 1, d.x > 0.0);
    let sj = select(-1, 1, d.z > 0.0);
    var tnx = INF;
    var dtx = INF;
    if (abs(d.x) > 1e-30) {
        let nbd = select(f32(i) * bcell, f32(i + 1) * bcell, d.x > 0.0);
        tnx = (nbd - o.x) / d.x;
        dtx = bcell / abs(d.x);
    }
    var tnz = INF;
    var dtz = INF;
    if (abs(d.z) > 1e-30) {
        let nbd = select(f32(j) * bcell, f32(j + 1) * bcell, d.z > 0.0);
        tnz = (nbd - o.z) / d.z;
        dtz = bcell / abs(d.z);
    }
    var t = t0;
    var hit = vec4f(-1.0, 0.0, 0.0, 0.0);
    for (var it = 0u; it < 4096u; it++) {
        let tn = min(min(tnx, tnz), t1);
        let ya = o.y + d.y * t;
        let yb = o.y + d.y * tn;
        let k = u32(j) * nb + u32(i);
        let bmn = df(du(tr + TR_BMIN) + k);
        let bmx = df(du(tr + TR_BMAX) + k);
        if (!(bmn > max(ya, yb) + 1e-6 || bmx < min(ya, yb) - 1e-6)) {
            let h = terrain_block(tr, u32(i), u32(j), o, d, t, tn, tmin, tmax);
            if (h.x >= 0.0) { hit = h; break; }
        }
        if (tn >= t1) { break; }
        if (tnx < tnz) { i += si; t = tnx; tnx += dtx; }
        else { j += sj; t = tnz; tnz += dtz; }
        if (i < 0 || j < 0 || i > cmax || j > cmax || t > t1) { break; }
    }
    if (hit.x < 0.0) { return lh_none(); }
    var normal = vec3f(hit.y * s, hit.z, hit.w * s);
    if (du(tr + TR_SMOOTH) != 0u) {
        let pp = o + d * hit.x;
        normal = smooth_normal(tr, pp.x, pp.z);
    }
    return lh(hit.x, normal);
}

fn terrain_hit(tr: u32, lo: vec3f, ld: vec3f, tmin: f32, tmax: f32) -> LH {
    // a symmetrical terrain is mirrored below its base: the lower half is searched second,
    // up to the upper half's hit
    let halves = select(1, 2, du(tr + TR_SYM) != 0u);
    var best = lh_none();
    var tm = tmax;
    for (var k = 0; k < halves; k++) {
        let s = select(1.0, -1.0, k == 1);
        let h = terrain_half(tr, vec3f(lo.x, lo.y * s, lo.z), vec3f(ld.x, ld.y * s, ld.z), tmin, tm);
        if (h.ok) {
            best = lh(h.t, vec3f(h.n.x, h.n.y * s, h.n.z));
            tm = h.t;
        }
    }
    return best;
}

// ---- triangle models (mesh.rs)

fn mpos(me: u32, i: u32) -> vec3f { return dv(du(me + ME_POS) + i * 3u); }

fn mesh_hit(me: u32, o: vec3f, d: vec3f, tmin: f32, tmax: f32) -> LH {
    if (du(me + ME_NTRI) == 0u) { return lh_none(); }
    let nodes = du(me + ME_NODES);
    let order = du(me + ME_ORDER);
    let tris = du(me + ME_TRIS);
    let inv = safe_inv(d);
    var best = lh_none();
    var tm = tmax;
    // walk the tree by its links: down on a hit, on to the next part on a miss
    var idx = 0u;
    for (var guard = 0u; guard < 4000000u && idx != NONE; guard++) {
        let nd = nodes + idx * NODE_STRIDE;
        let ta = (dv(nd) - o) * inv;
        let tb = (dv(nd + 3u) - o) * inv;
        let tlo = min(ta, tb);
        let thi = max(ta, tb);
        let t0 = max(tmin, max(tlo.x, max(tlo.y, tlo.z)));
        let t1 = min(tm, min(thi.x, min(thi.y, thi.z)) * 1.000001 + 1e-7);
        if (t1 < t0) {
            idx = du(nd + N_MISS);
            continue;
        }
        let count = du(nd + N_COUNT);
        if (count == 0u) {
            idx = idx + 1u;
            continue;
        }
        let start = du(nd + N_FIRST);
        for (var q = 0u; q < count; q++) {
            let k = du(order + start + q);
            let tw = tris + k * 10u;
            let a = mpos(me, du(tw));
            let e1 = mpos(me, du(tw + 1u)) - a;
            let e2 = mpos(me, du(tw + 2u)) - a;
            let pv = cross(d, e2);
            let det = dot(e1, pv);
            if (abs(det) < 1e-20) { continue; }
            let id = 1.0 / det;
            let sv = o - a;
            let u = dot(sv, pv) * id;
            if (u < 0.0 || u > 1.0) { continue; }
            let qv = cross(sv, e1);
            let v = dot(d, qv) * id;
            if (v < 0.0 || u + v > 1.0) { continue; }
            let t = dot(e2, qv) * id;
            if (t > tmin && t < tm) {
                tm = t;
                best = LH(true, t, cross(e1, e2), k, u, v);
            }
        }
        idx = du(nd + N_MISS);
    }
    return best;
}

// ---- metaballs (blob.rs): the field is a quartic in t between the parts' boundaries

fn blob_span(pr: u32, o: vec3f, d: vec3f) -> vec2f {
    let u = dm(pr, o) + dv(pr + 9u);
    let w = dm(pr, d);
    let a = dot(w, w);
    if (a < 1e-30) { return vec2f(INF, -INF); }
    let b = 2.0 * dot(u, w);
    let c = dot(u, u);
    let disc = b * b - 4.0 * a * (c - 1.0);
    if (disc <= 0.0) { return vec2f(INF, -INF); }
    let sq = sqrt(disc);
    return vec2f((-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a));
}

fn poly4(c: array<f32, 5>, x: f32) -> f32 {
    return (((c[4] * x + c[3]) * x + c[2]) * x + c[1]) * x + c[0];
}

fn blob_normal(bl: u32, q: vec3f) -> vec3f {
    var g = vec3f(0.0);
    let n = du(bl + BL_N);
    for (var i = 0u; i < n; i++) {
        let pr = bl + BL_PARTS + i * BL_STRIDE;
        let u = dm(pr, q) + dv(pr + 9u);
        let d = 1.0 - dot(u, u);
        if (d > 0.0) { g += dmt(pr, u) * (-4.0 * df(pr + 12u) * d); }
    }
    if (dot(g, g) < 1e-30) { return vec3f(0.0, 1.0, 0.0); }
    return normalize(-g);
}

fn blob_hit(bl: u32, o: vec3f, d: vec3f, tmin: f32, tmax: f32) -> LH {
    let n = du(bl + BL_N);
    let thr = df(bl + BL_THR);
    var far = -INF;
    for (var i = 0u; i < n; i++) {
        let sp = blob_span(bl + BL_PARTS + i * BL_STRIDE, o, d);
        if (sp.y > tmin && sp.x < tmax) { far = max(far, sp.y); }
    }
    if (far == -INF) { return lh_none(); }
    let end = min(tmax, far);
    var lo = tmin;
    for (var guard = 0u; guard < 2u * n + 2u; guard++) {
        // the next boundary after lo
        var hi = end;
        for (var i = 0u; i < n; i++) {
            let sp = blob_span(bl + BL_PARTS + i * BL_STRIDE, o, d);
            if (sp.y <= tmin || sp.x >= tmax) { continue; }
            if (sp.x > lo && sp.x < hi) { hi = sp.x; }
            if (sp.y > lo && sp.y < hi) { hi = sp.y; }
        }
        if (hi > lo) {
            let mid = 0.5 * (lo + hi);
            var c = array<f32, 5>(-thr, 0.0, 0.0, 0.0, 0.0);
            var any = false;
            for (var i = 0u; i < n; i++) {
                let pr = bl + BL_PARTS + i * BL_STRIDE;
                let sp = blob_span(pr, o, d);
                if (!(sp.x <= mid && mid <= sp.y)) { continue; }
                any = true;
                // 1 - q(lo + s) = -(a s^2 + bb s + cc), from the part's point at lo
                let ul = dm(pr, o + d * lo) + dv(pr + 9u);
                let w = dm(pr, d);
                let a = dot(w, w);
                let bb = 2.0 * dot(ul, w);
                let cc = dot(ul, ul) - 1.0;
                let k = df(pr + 12u);
                c[4] += k * a * a;
                c[3] += k * 2.0 * a * bb;
                c[2] += k * (bb * bb + 2.0 * a * cc);
                c[1] += k * 2.0 * bb * cc;
                c[0] += k * cc * cc;
            }
            if (any) {
                // the first sign change, by sampling then halving
                let len = hi - lo;
                var start_s = 0.0;
                if (lo == tmin) { start_s = 1e-5 * (1.0 + len); }
                let steps = 16u;
                var x0 = start_s;
                var f0 = poly4(c, x0);
                for (var j = 1u; j <= steps; j++) {
                    let x1 = start_s + (len - start_s) * f32(j) / f32(steps);
                    let f1 = poly4(c, x1);
                    if ((f0 > 0.0) != (f1 > 0.0)) {
                        var a = x0;
                        var b = x1;
                        var fa = f0;
                        for (var it = 0; it < 24; it++) {
                            let m = 0.5 * (a + b);
                            let fm = poly4(c, m);
                            if ((fm > 0.0) == (fa > 0.0)) { a = m; fa = fm; } else { b = m; }
                        }
                        let t = lo + 0.5 * (a + b);
                        return lh(t, blob_normal(bl, o + d * t));
                    }
                    x0 = x1;
                    f0 = f1;
                }
            }
        }
        if (hi >= end) { break; }
        lo = hi;
    }
    return lh_none();
}

// ---- water waves (waves.rs), in world space

fn wave_fade(len: f32, blur: f32) -> f32 {
    if (blur <= 0.0) { return 1.0; }
    return clamp(len / (blur * 4.0) - 1.0, 0.0, 1.0);
}

fn wave_profile(t: f32, sharp: f32) -> vec2f {
    let s = sin(t);
    let c = cos(t);
    let q = (1.0 + s) * 0.5;
    if (sharp <= 1.0) { return vec2f(s, c); }
    let n = i32(floor(sharp));
    let fr = sharp - f32(n);
    var qn1 = 1.0;
    for (var k = 0; k < n - 1; k++) { qn1 *= q; }
    let qn = qn1 * q;
    let p = qn * (1.0 - fr) + qn * q * fr;
    let dp = f32(n) * qn1 * (1.0 - fr) + f32(n + 1) * qn * fr;
    return vec2f(2.0 * p - 1.0, dp * c);
}

// height and slope (x, z) of the swell at world (x, z); with `ripples` the ripples' slopes too
fn wave_hs(wv: u32, x: f32, z: f32, blur: f32, ripples: bool) -> vec3f {
    var h = 0.0;
    var dx = 0.0;
    var dz = 0.0;
    let ns = du(wv + W_NSWELL);
    var nt = ns;
    if (ripples) { nt = ns + du(wv + W_NRIP); }
    let sharp = df(wv + W_SHARP);
    let shift = df(wv + W_SHIFT);
    for (var i = 0u; i < nt; i++) {
        let t = wv + W_TRAINS + i * 5u;
        let fade = wave_fade(df(t + 4u), blur);
        if (fade <= 0.0) { continue; }
        let kx = df(t); let kz = df(t + 1u); let amp = df(t + 2u);
        if (i < ns) {
            let pr = wave_profile(kx * x + kz * z + df(t + 3u) + shift, sharp);
            h += amp * pr.x * fade;
            dx += amp * pr.y * kx * fade;
            dz += amp * pr.y * kz * fade;
        } else {
            let dd = cos(kx * x + kz * z + df(t + 3u) + shift * 1.7);
            dx += amp * dd * kx * fade;
            dz += amp * dd * kz * fade;
        }
    }
    return vec3f(h, dx, dz);
}

fn wave_normal(wv: u32, x: f32, z: f32, blur: f32) -> vec3f {
    let s = wave_hs(wv, x, z, blur, true);
    return normalize(vec3f(-s.y, 1.0, -s.z));
}

// the first crossing of the waves (t, world normal), or t < 0
fn wave_hit(wv: u32, ray: Ray, y0: f32, tmin: f32, tmax: f32) -> vec4f {
    let o = ray.o;
    let d = ray.d;
    let cp = cam_pos();
    let pixel = df(H_PIXEL);
    let stretch = sqrt(1.0 / max(abs(d.y), 0.08));
    let reach = df(wv + W_REACH);
    var flat_t = -1.0;
    if (abs(d.y) > 1e-12) { flat_t = (y0 - o.y) / d.y; }
    let flat_ok = flat_t > tmin && flat_t < tmax;
    if (reach <= 1e-9) {
        if (!flat_ok) { return vec4f(-1.0); }
        let p = o + d * flat_t + cp;
        return vec4f(flat_t, wave_normal(wv, p.x, p.z, flat_t * pixel * stretch));
    }
    let lo = y0 - reach;
    let hi = y0 + reach;
    var a = tmin;
    var b = tmax;
    if (abs(d.y) < 1e-12) {
        if (o.y < lo || o.y > hi) { return vec4f(-1.0); }
    } else {
        let t1 = (lo - o.y) / d.y;
        let t2 = (hi - o.y) / d.y;
        a = max(a, min(t1, t2));
        b = min(b, max(t1, t2));
    }
    if (a >= b) { return vec4f(-1.0); }
    let far = max(4000.0, reach * 2000.0);
    let steep = df(wv + W_STEEP);
    let rate = abs(d.y) + steep * length(vec2f(d.x, d.z));
    let shortest = df(wv + W_SHORTEST);
    var t = a;
    var p = o + d * t;
    var g = p.y - (y0 + wave_hs(wv, p.x + cp.x, p.z + cp.z, t * pixel, false).x);
    let above = g >= 0.0;
    if (above && d.y > 0.0 && d.y >= df(wv + W_STEEPMAX) * length(vec2f(d.x, d.z))) { return vec4f(-1.0); }
    if (!above && d.y <= 0.0) { return vec4f(-1.0); }
    for (var guard = 0; guard < 4000 && t < b; guard++) {
        if (t > far) {
            if (!flat_ok) { return vec4f(-1.0); }
            let q = o + d * flat_t + cp;
            return vec4f(flat_t, wave_normal(wv, q.x, q.z, flat_t * pixel * stretch));
        }
        let floor_ = max(max(shortest * 0.2, t * pixel * 0.5), 1e-4);
        let st = max(abs(g) / max(rate, 1e-9) * 0.9, floor_);
        let tn = min(t + st, b);
        let pn = o + d * tn;
        let gn = pn.y - (y0 + wave_hs(wv, pn.x + cp.x, pn.z + cp.z, tn * pixel, false).x);
        if ((gn >= 0.0) != above) {
            var l = t;
            var r = tn;
            var gl = g;
            for (var it = 0; it < 14; it++) {
                let m = 0.5 * (l + r);
                let pm = o + d * m;
                let gm = pm.y - (y0 + wave_hs(wv, pm.x + cp.x, pm.z + cp.z, m * pixel, false).x);
                if ((gm >= 0.0) == (gl >= 0.0)) { l = m; gl = gm; } else { r = m; }
            }
            let th = 0.5 * (l + r);
            let q = o + d * th + cp;
            return vec4f(th, wave_normal(wv, q.x, q.z, th * pixel * stretch));
        }
        t = tn;
        g = gn;
    }
    return vec4f(-1.0);
}

fn foam_at(wv: u32, x: f32, z: f32) -> f32 {
    let foam = df(wv + W_FOAM);
    if (foam <= 0.0 || df(wv + W_REACH) <= 0.0) { return 0.0; }
    let h = wave_hs(wv, x, z, 0.0, false).x / df(wv + W_SPREAD);
    let start = 2.4 - 2.2 * foam;
    return spow(clamp((h - start) / 0.9, 0.0, 1.0), 0.6);
}

// ---- particles (particles.rs): capsules in a tree

fn capsule_hit(g: u32, ro: vec3f, rd: vec3f, tmin: f32, tmax: f32) -> f32 {
    let ga = dv(g);
    let gb = dv(g + 3u);
    let r = df(g + 6u);
    var best = -1.0;
    let ba = gb - ga;
    let baba = dot(ba, ba);
    if (baba >= 1e-18) {
        let oa = ro - ga;
        let bard = dot(ba, rd);
        let baoa = dot(ba, oa);
        let rdoa = dot(rd, oa);
        let oaoa = dot(oa, oa);
        let a = baba - bard * bard;
        let b = baba * rdoa - baoa * bard;
        let c = baba * oaoa - baoa * baoa - r * r * baba;
        let h = b * b - a * c;
        if (h < 0.0) { return -1.0; }
        if (abs(a) > 1e-18) {
            let t = (-b - sqrt(h)) / a;
            let y = baoa + t * bard;
            if (y > 0.0 && y < baba) {
                if (t > tmin && t < tmax) { return t; }
                return -1.0;
            }
        }
    }
    // the round ends (one ball when the ends meet)
    let ends = select(2, 1, baba < 1e-18);
    for (var k = 0; k < ends; k++) {
        let c = select(gb, ga, k == 0);
        let oc = ro - c;
        let b = dot(oc, rd);
        let h = b * b - (dot(oc, oc) - r * r);
        if (h < 0.0) { continue; }
        let t = -b - sqrt(h);
        if (t > tmin && t < tmax && (best < 0.0 || t < best)) { best = t; }
    }
    return best;
}

struct PH { t: f32, g: u32 }

// the nearest particle: its distance (< 0 for none) and record
fn particles_hit(pa: u32, ray: Ray, tmin: f32, tmax: f32) -> PH {
    let nodes = du(pa + PA_NODES);
    if (nodes == NONE) { return PH(-1.0, 0u); }
    let grains = du(pa + PA_GRAINS);
    let inv = safe_inv(ray.d);
    var tm = tmax;
    var best = PH(-1.0, 0u);
    var idx = 0u;
    for (var guard = 0u; guard < 4000000u && idx != NONE; guard++) {
        let nd = nodes + idx * NODE_STRIDE;
        if (!node_hit(nd, ray.o, inv, tmin, tm)) { idx = du(nd + N_MISS); continue; }
        let count = du(nd + N_COUNT);
        if (count == 0u) { idx = idx + 1u; continue; }
        let first = du(nd + N_FIRST);
        for (var q = 0u; q < count; q++) {
            let g = grains + (first + q) * GRAIN_STRIDE;
            let t = capsule_hit(g, ray.o, ray.d, tmin, tm);
            if (t > 0.0) { tm = t; best = PH(t, g); }
        }
        idx = du(nd + N_MISS);
    }
    return best;
}

fn local_hit(kind: u32, r: u32, lo: vec3f, ld: vec3f, tmin: f32, tmax: f32) -> LH {
    switch kind {
        case 0u: {
            let iv = sphere_iv(lo, ld);
            if (!iv.ok) { return lh_none(); }
            if (iv.a > tmin && iv.a < tmax) { return lh(iv.a, iv.na); }
            if (iv.b > tmin && iv.b < tmax) { return lh(iv.b, iv.nb); }
            return lh_none();
        }
        case 1u, 4u: { return first_of(convex_iv(kind, lo, ld), tmin, tmax); }
        case 2u: { return first_of(cylinder_iv(lo, ld), tmin, tmax); }
        case 3u: { return first_of(cone_iv(lo, ld), tmin, tmax); }
        case 5u: { return torus_hit(lo, ld, df(r + O_PARAM), tmin, tmax); }
        case 6u, 7u, 8u: { return flat_hit(kind, lo, ld, tmin, tmax); }
        case 9u: { return terrain_hit(du(r + O_DATA), lo, ld, tmin, tmax); }
        case 10u: { return mesh_hit(du(r + O_DATA), lo, ld, tmin, tmax); }
        case 11u: {
            if (HAS_BLOBS) { return blob_hit(du(r + O_DATA), lo, ld, tmin, tmax); }
            return lh_none();
        }
        default: { return lh_none(); }
    }
}

// ---- one object, with its boolean cuts (geometry.rs hit_pending)

struct Pend { ok: bool, t: f32, cut: bool, n: vec3f, tri: u32, b1: f32, b2: f32, grain: bool }
fn pend_none() -> Pend { return Pend(false, 0.0, false, vec3f(0.0), NONE, 0.0, 0.0, false); }


fn box_hit(r: u32, ray: Ray, tmin: f32, tmax: f32) -> bool {
    var t0 = tmin;
    var t1 = tmax;
    let lo = dv(r + O_LO);
    let hi = dv(r + O_HI);
    for (var a = 0; a < 3; a++) {
        let inv = safe_inv(ray.d)[a];
        var ta = (lo[a] - ray.o[a]) * inv;
        var tb = (hi[a] - ray.o[a]) * inv;
        if (inv < 0.0) { let x = ta; ta = tb; tb = x; }
        t0 = max(t0, ta);
        t1 = min(t1, tb);
        if (t1 < t0) { return false; }
    }
    return true;
}

fn wn(q: u32, n: vec3f) -> vec3f { return normalize(dm(q + O_NM, n)); }

// a cutting object's solid stretch along the ray (geometry.rs solid_interval), in world normals
fn cut_iv(q: u32, ray: Ray) -> Iv {
    let qr = ob(q);
    if (du(qr + O_CSG) == 0u) { return iv_none(); }
    let qp = dv(qr + O_POS);
    let v = solid_iv(du(qr + O_KIND), dm(qr + O_INV, ray.o - qp), dm(qr + O_INV, ray.d));
    if (!v.ok) { return v; }
    return Iv(true, v.a, wn(qr, v.na), v.b, wn(qr, v.nb));
}

fn hit_pending(k: u32, ray: Ray, tmin: f32, tmax: f32) -> Pend {
    let r = ob(k);
    let bo = du(r + O_BOOL);
    if (bo == B_NEGATIVE) { return pend_none(); }
    // a particle emitter is drawn as its particles
    let pa = du(r + O_PARTICLES);
    if (HAS_PARTICLES && pa != NONE) {
        let ph = particles_hit(pa, ray, tmin, tmax);
        if (ph.t < 0.0) { return pend_none(); }
        return Pend(true, ph.t, false, vec3f(0.0, 1.0, 0.0), ph.g, 0.0, 0.0, true);
    }
    // a water plane with waves: traced in world space at the plane's height
    let wv = du(r + O_WAVES);
    if (HAS_WAVES && wv != NONE && du(r + O_KIND) == K_PLANE) {
        let wh = wave_hit(wv, ray, df(r + O_POS + 1u), tmin, tmax);
        if (wh.x < 0.0) { return pend_none(); }
        return Pend(true, wh.x, false, dmt(r + O_M, wh.yzw), NONE, 0.0, 0.0, false);
    }
    if (du(r + O_HAS_BOX) != 0u && !box_hit(r, ray, tmin, tmax)) { return pend_none(); }
    let kind = du(r + O_KIND);
    let nneg = du(r + O_NEG_N);
    let nis = select(0u, du(r + O_ISECT_N), bo == B_INTERSECT);
    let wants_csg = nneg > 0u || bo == B_INTERSECT;
    var iv = iv_none();
    if (wants_csg) { iv = cut_iv(k, ray); }
    if (!wants_csg || !iv.ok) {
        let pos = dv(r + O_POS);
        let h = local_hit(kind, r, dm(r + O_INV, ray.o - pos), dm(r + O_INV, ray.d), tmin, tmax);
        if (!h.ok) { return pend_none(); }
        return Pend(true, h.t, false, h.n, h.tri, h.b1, h.b2, false);
    }
    // the solid: this object's stretch, narrowed by the other intersects of its group
    var a = iv.a;
    var b = iv.b;
    var na = iv.na;
    var nb = iv.nb;
    let ioff = du(r + O_ISECT_OFF);
    for (var q = 0u; q < nis; q++) {
        let v = cut_iv(du(ioff + q), ray);
        if (!v.ok) { return pend_none(); }
        if (v.a > a) { a = v.a; na = v.na; }
        if (v.b < b) { b = v.b; nb = v.nb; }
        if (a > b) { return pend_none(); }
    }
    // minus the negatives: the first edge of what is left past tmin. Inside the solid at
    // tmin, that is where it next ends (its exit, or a negative's entry); otherwise where
    // it next begins (its entry, pushed out of any negative it falls in)
    let noff = du(r + O_NEG_OFF);
    var t = a;
    var n = na;
    var start_in_hole = false;
    if (tmin >= a) {
        for (var q = 0u; q < nneg; q++) {
            let v = cut_iv(du(noff + q), ray);
            if (v.ok && v.a <= tmin && v.b > tmin) { start_in_hole = true; }
        }
        if (!start_in_hole) {
            t = b;
            n = nb;
            for (var q = 0u; q < nneg; q++) {
                let v = cut_iv(du(noff + q), ray);
                if (v.ok && v.a > tmin && v.a < t) { t = v.a; n = -v.na; }
            }
            if (t >= tmax || t <= tmin) { return pend_none(); }
            return Pend(true, t, true, n, NONE, 0.0, 0.0, false);
        }
        t = tmin;
    }
    // push the entry out of the negatives it falls in (a few rounds, for overlapping ones)
    for (var round = 0u; round <= nneg; round++) {
        var moved = false;
        for (var q = 0u; q < nneg; q++) {
            let v = cut_iv(du(noff + q), ray);
            if (v.ok && v.a <= t && v.b > t) { t = v.b; n = -v.nb; moved = true; }
        }
        if (!moved) { break; }
    }
    if (t > b || t <= tmin || t >= tmax) { return pend_none(); }
    return Pend(true, t, true, n, NONE, 0.0, 0.0, false);
}

// the surface details of the nearest hit (geometry.rs finish)
fn complete(k: u32, ray: Ray, pd: Pend) -> Hit {
    let r = ob(k);
    let kind = du(r + O_KIND);
    let pos = dv(r + O_POS);
    let lo = dm(r + O_INV, ray.o - pos);
    let ld = dm(r + O_INV, ray.d);
    var h = no_hit();
    h.found = true;
    h.t = pd.t;
    h.p = ray.o + ray.d * pd.t;
    h.local = lo + ld * pd.t;
    h.obj = k;
    var ln = pd.n;
    if (pd.cut) { ln = vec3f(0.0, 1.0, 0.0); }
    if (kind == K_MESH && pd.tri != NONE && !pd.cut && !pd.grain) {
        let me = du(r + O_DATA);
        let tw = du(me + ME_TRIS) + pd.tri * 10u;
        let w = vec3f(1.0 - pd.b1 - pd.b2, pd.b1, pd.b2);
        let nn = du(me + ME_NNORM);
        let n0 = du(tw + 3u); let n1 = du(tw + 4u); let n2 = du(tw + 5u);
        if (n0 != NONE && n1 != NONE && n2 != NONE && n0 < nn && n1 < nn && n2 < nn) {
            let nb = du(me + ME_NORM);
            let n = dv(nb + n0 * 3u) * w.x + dv(nb + n1 * 3u) * w.y + dv(nb + n2 * 3u) * w.z;
            if (dot(n, n) > 1e-20) { ln = select(n, -n, dot(n, pd.n) < 0.0); }
        }
        let nuv = du(me + ME_NUV);
        let t0 = du(tw + 6u); let t1 = du(tw + 7u); let t2 = du(tw + 8u);
        if (t0 != NONE && t1 != NONE && t2 != NONE && t0 < nuv && t1 < nuv && t2 < nuv) {
            let ub = du(me + ME_UV);
            let q0 = vec2f(df(ub + t0 * 2u), df(ub + t0 * 2u + 1u));
            let q1 = vec2f(df(ub + t1 * 2u), df(ub + t1 * 2u + 1u));
            let q2 = vec2f(df(ub + t2 * 2u), df(ub + t2 * 2u + 1u));
            h.has_uv = true;
            h.uv = q0 * w.x + q1 * w.y + q2 * w.z;
            let a = mpos(me, du(tw)); let b = mpos(me, du(tw + 1u)); let c = mpos(me, du(tw + 2u));
            let e1 = b - a; let e2 = c - a;
            let du1 = q1.x - q0.x; let dv1 = q1.y - q0.y;
            let du2 = q2.x - q0.x; let dv2 = q2.y - q0.y;
            let det = du1 * dv2 - du2 * dv1;
            if (abs(det) > 1e-20) { h.tangent = dm(r + O_M, (e1 * dv2 - e2 * dv1) / det); }
        }
        let cb = du(me + ME_COL);
        if (cb != NONE) {
            h.has_vcol = true;
            h.vcol = dv(cb + du(tw) * 3u) * w.x + dv(cb + du(tw + 1u) * 3u) * w.y + dv(cb + du(tw + 2u) * 3u) * w.z;
        }
        h.part = du(tw + 9u);
    }
    h.ln = ln;
    h.n = normalize(dm(r + O_NM, ln));
    if (pd.cut) { h.n = pd.n; }
    if (HAS_PARTICLES && pd.grain) {
        let g = pd.tri;
        let ga = dv(g);
        let ba = dv(g + 3u) - ga;
        var k = 0.0;
        if (dot(ba, ba) > 1e-18) { k = clamp(dot(h.p - ga, ba) / dot(ba, ba), 0.0, 1.0); }
        h.n = normalize(h.p - (ga + ba * k));
        h.ln = h.n;
        h.alt = 0.5;
        h.has_vcol = true;
        h.vcol = dv(g + 7u);
        return h;
    }
    let nmelt = du(r + O_MELT_N);
    if (HAS_BLOBS && nmelt > 0u) {
        // melted metaballs: credited to the one that gives most of the field here
        let bl = du(r + O_DATA);
        let moff = du(r + O_MELT_OFF);
        var total = 0.0;
        var top_o = vec4<u32>(0u);
        var top_w = vec4f(0.0);
        var count = 0u;
        for (var mi = 0u; mi < nmelt; mi++) {
            let mr = moff + mi * 3u;
            var w = 0.0;
            for (var pi = du(mr + 1u); pi < du(mr + 2u); pi++) {
                let pr = bl + BL_PARTS + pi * BL_STRIDE;
                let u = dm(pr, h.local) + dv(pr + 9u);
                let dd = 1.0 - dot(u, u);
                if (dd > 0.0) { w += df(pr + 12u) * dd * dd; }
            }
            if (w <= 0.0) { continue; }
            total += w;
            count++;
            // keep the four largest, largest first
            var o = du(mr);
            for (var j = 0; j < 4; j++) {
                if (w > top_w[j]) {
                    let ow = top_w[j];
                    let oo = top_o[j];
                    top_w[j] = w;
                    top_o[j] = o;
                    w = ow;
                    o = oo;
                }
            }
        }
        if (total > 0.0) {
            let best = top_o[0];
            let q = ob(best);
            h.obj = best;
            h.local = dm(q + O_INV, h.p - dv(q + O_POS));
            h.ln = normalize(dmt(q + O_M, h.n));
            if (count > 1u) {
                h.mix_obj = top_o;
                h.mix_w = top_w / (top_w.x + top_w.y + top_w.z + top_w.w);
            }
        }
    }
    if (kind == K_TERRAIN) { h.alt = clamp(abs(h.local.y), 0.0, 1.0); }
    else if (kind == K_PLANE || kind == K_DISC || kind == K_SQUARE) { h.alt = 0.0; }
    else if (kind == K_CUBE) { h.alt = clamp(h.local.y + 0.5, 0.0, 1.0); }
    else { h.alt = clamp((h.local.y + 1.0) * 0.5, 0.0, 1.0); }
    return h;
}

fn node_hit(nd: u32, o: vec3f, inv: vec3f, tmin: f32, tmax: f32) -> bool {
    let ta = (dv(nd) - o) * inv;
    let tb = (dv(nd + 3u) - o) * inv;
    let lo = min(ta, tb);
    let hi = max(ta, tb);
    return max(tmin, max3(lo)) <= min(tmax, min3(hi));
}

// the nearest hit; `skip` leaves out one object (NONE for none)
struct Found { t: f32, k: u32, pd: Pend, occ: u32 }

// every object a ray in (tmin, tmax) meets: the unbounded ones, then the tree's leaves.
// shadow = false: the nearest hit, leaving out `skip`; shadow = true: stop at the first
// object that blocks light (occ 1), or note see-through ones (occ 2)
fn search(ray: Ray, tmin: f32, tmax: f32, skip: u32, shadow: bool) -> Found {
    var best_t = tmax;
    var best_k = NONE;
    var best = pend_none();
    var occ = 0u;
    let nu = du(H_N_UNB);
    let ub = du(H_UNB_OFF);
    let nodes = du(H_NODES_OFF);
    let items = du(H_ITEMS_OFF);
    let inv = safe_inv(ray.d);
    var node = NONE;
    if (du(H_N_NODES) > 0u) { node = 0u; }
    var q = 0u;
    var leaf = 0u;
    var leaf_end = 0u;
    for (var guard = 0u; guard < 1000000u; guard++) {
        var k = NONE;
        if (q < nu) {
            k = du(ub + q);
            q++;
        } else if (leaf < leaf_end) {
            k = du(items + leaf);
            leaf++;
        } else if (node != NONE) {
            let nd = nodes + node * NODE_STRIDE;
            if (!node_hit(nd, ray.o, inv, tmin, best_t)) {
                node = du(nd + N_MISS);
            } else if (du(nd + N_COUNT) > 0u) {
                leaf = du(nd + N_FIRST);
                leaf_end = leaf + du(nd + N_COUNT);
                node = du(nd + N_MISS);
            } else {
                node = node + 1u;
            }
            continue;
        } else {
            break;
        }
        if (k == skip) { continue; }
        if (skip == SKIP_VOLUMES && du(du(ob(k) + O_MAT) + M_VOL) != NONE) { continue; }
        var cls = 1u;
        if (shadow) {
            cls = du(ob(k) + O_SHADOW);
            if (cls == 0u || (cls == 2u && occ != 0u)) { continue; }
        }
        let pd = hit_pending(k, ray, tmin, best_t);
        if (!pd.ok) { continue; }
        if (shadow) {
            if (cls == 1u) { occ = 1u; break; }
            occ = 2u;
        } else if (pd.t < best_t) {
            best_t = pd.t;
            best_k = k;
            best = pd;
        }
    }
    return Found(best_t, best_k, best, occ);
}

fn nearest(ray: Ray, tmin: f32, tmax: f32, skip: u32) -> Hit {
    let f = search(ray, tmin, tmax, skip, false);
    if (f.k == NONE) { return no_hit(); }
    return complete(f.k, ray, f.pd);
}

// any hit for a shadow ray: 0 clear, 1 blocked, 2 only see-through things in the way

// ---------------------------------------------------------------- sky (sky.rs)

fn day_k(lo: f32) -> f32 { return clamp((df(S_SUN_ELEV) + 6.0) / 16.0, lo, 1.0); }

fn hsl(h0: f32, s: f32, l: f32) -> vec3f {
    let h = fract_e(h0);
    var q = l + s - l * s;
    if (l < 0.5) { q = l * (1.0 + s); }
    let p = 2.0 * l - q;
    var out = vec3f(0.0);
    for (var k = 0; k < 3; k++) {
        var t = h + 1.0 / 3.0;
        if (k == 1) { t = h; }
        if (k == 2) { t = h - 1.0 / 3.0; }
        t = fract_e(t);
        var v = p;
        if (t < 1.0 / 6.0) { v = p + (q - p) * 6.0 * t; }
        else if (t < 0.5) { v = q; }
        else if (t < 2.0 / 3.0) { v = p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
        out[k] = v;
    }
    return out;
}

fn cloud_density(x: f32, z: f32, high: bool) -> f32 {
    let f = df(S_FREQ) * select(1.0, 0.5, high);
    let u = (x + df(S_COFF)) * f;
    let w = (z + df(S_COFF + 1u)) * f;
    var v = 0.0;
    var amp = 0.5;
    var fr = 1.0;
    let zz = select(3.1, 17.3, high);
    for (var i = 0; i < 5; i++) {
        v += value3(vec3f(u * fr, w * fr, zz)) * amp;
        amp *= 0.5;
        fr *= 2.03;
    }
    v /= 0.96875;
    let cover = df(S_COVER);
    let ampl = df(S_AMP);
    var d = cover - (2.0 * v - 1.0) * ampl * 0.5 * -1.0;
    if (high) { d = cover + (2.0 * v - 1.0) * ampl; }
    let turb = df(S_TURB);
    if (turb > 0.0) {
        let tf = select(40.0, 20.0, high);
        var s = 1.0;
        var sum = 0.0;
        while (s > 0.001) {
            sum += value3(vec3f(u * tf / s * 0.05, w * tf / s * 0.05, 7.7)) * s;
            s *= 0.5;
        }
        let t = clamp(sum * 0.8 / 1.6 * 2.0 * 0.8, 0.0, 1.0);
        d *= 1.0 - (1.0 - t) * turb;
    }
    return clamp(d, 0.0, 1.0);
}

fn apply_haze(col: vec3f, dist: f32) -> vec3f {
    let haze = df(S_HAZE);
    if (haze <= 0.0) { return col; }
    let x = min(dist - df(S_HAZE_START), 1e9) / df(S_HAZE_SCALE);
    if (x <= 0.0) { return col; }
    let k = vec3f(0.85, 0.95, 1.1) * (haze * 3.0);
    let h = vec3f(1.0) - exp(-k * x);
    let hc = dv(S_HAZE_COL) * day_k(0.05);
    return col + (hc - col) * h;
}

// the sky along a ray (origin in world units)
fn sky_color(o: vec3f, d: vec3f) -> vec3f {
    if (du(S_ATMOS) == 0u) { return dv(S_FLAT); }
    let s = dv(S_SUN_DIR);
    let c = dot(s, d);
    let half = (1.0 + c) * 0.5;
    let t = min(df(S_SPREAD) * (1.0 - abs(d.y)) * (1.0 - abs(d.y)), 1.0);
    var col = mix(dv(S_DOME), dv(S_HORIZON), t);
    let day = clamp((df(S_SUN_ELEV) + 6.0) / 16.0, 0.0, 1.0);
    col = col * (0.08 + 0.92 * day);
    let sun_int = df(S_SUN_INT);
    let g = min(spow(half, df(S_GLOW_EXP)) * sun_int * day, 1.0);
    col = mix(col, dv(S_HALO_COL), g);
    if (du(S_RINGS) != 0u) {
        let ang = degrees(acos(clamp(c, -1.0, 1.0)));
        let rw = df(S_RING_W);
        for (var i = 0; i < 2; i++) {
            let centre = select(46.0, 22.0, i == 0);
            let width = select(rw * 1.6, rw, i == 0);
            let strength = select(0.06, 0.9, i == 0);
            let dist = abs(ang - centre);
            if (dist < width) {
                let k = 1.0 - dist / width;
                let hue = (ang - (centre - width)) / (2.0 * width);
                let rc = hsl(hue * 0.8, 0.5, 0.5) * 0.95;
                col = mix(col, rc, min(k * df(S_RING_INT) * strength * sun_int, 1.0));
            }
        }
    }
    if (du(S_SUN_VISIBLE) != 0u && s.y > -0.05) {
        let r = df(S_DISC_R);
        let ang = acos(clamp(c, -1.0, 1.0));
        if (ang < r) {
            col = col + dv(S_DISC_COL) * sun_int + vec3f(0.305);
        } else {
            let edge = max(r, radians(2.0));
            if (ang < edge + r) {
                let f = clamp(1.0 - (ang - r) / edge, 0.0, 1.0);
                col = col + dv(S_DISC_COL) * (sun_int * f * f * f);
            }
        }
    }
    col = col * (0.7 + 0.5 * half);
    var cloud_amount = 0.0;
    if (d.y > 1e-4) {
        for (var i = 0; i < 2; i++) {
            let high = i == 0;
            let on = select(du(S_CUM_ON), du(S_STR_ON), high);
            let hgt = select(df(S_CUM_H), df(S_STR_H), high);
            let lcol = select(dv(S_CUM_COL), dv(S_STR_COL), high);
            if (on == 0u || hgt <= o.y) { continue; }
            let tt = (hgt - o.y) / d.y;
            let p = o + d * tt;
            let dens = cloud_density(p.x, p.z, high);
            if (dens <= 0.0) { continue; }
            var cc = vec3f(0.0);
            if (high) {
                let l = clamp(half * half + 0.35, 0.0, 1.0);
                let lit = mix(lcol, dv(S_HALO_COL), (1.0 - dens) * half * half);
                cc = (lit * (0.75 + 0.25 * l)) * (1.0 - 0.15 * dens);
            } else {
                let shade = 0.82 + 0.18 * half;
                let ay = 1.0 - abs(d.y);
                cc = mix(lcol * shade, dv(S_HORIZON_RAW), ay * ay * ay * ay);
            }
            cc = cc * (0.1 + 0.9 * day);
            col = mix(col, cc, min(dens, 1.0));
            cloud_amount += dens;
        }
    }
    if (du(S_STARS) != 0u && day < 1.0 && d.y > 0.0) {
        let n = (1.0 - day) * exp(-10.0 * cloud_amount);
        let q = d * 300.0;
        let cell = floor(q);
        let h = value3(cell * 1.37 + vec3f(0.5));
        if (h > 0.985) {
            col = col + vec3f((h - 0.985) / 0.015 * n);
        }
    }
    var dist = 1e9;
    if (d.y > 1e-4) { dist = min(df(S_CUM_H) / (2.0 * d.y), 1e9); }
    return apply_haze(col, dist);
}

fn apply_rainbow(col: vec3f, o: vec3f, d: vec3f, dist: f32) -> vec3f {
    let s = dv(S_SUN_DIR);
    if (s.y <= 0.0) { return col; }
    let dd = df(S_RB_DIST);
    let centre = o - s * dd;
    let denom = dot(d, -s);
    if (abs(denom) < 1e-9) { return col; }
    let t = dot(centre - o, -s) / denom;
    if (t <= 0.0 || t > dist) { return col; }
    let p = o + d * t;
    if (p.y < 0.0) { return col; }
    let r = length(p - centre);
    var out = col;
    for (var i = 0; i < 2; i++) {
        let tanr = select(1.2349, 0.9004, i == 0);
        let width = select(0.07, 0.05, i == 0);
        let vis = select(1.0 / 3.0, 1.0, i == 0);
        let big_r = dd * tanr;
        let w = dd * width;
        let x = r - (big_r - w * 0.5);
        if (x >= 0.0 && x <= w) {
            let h = (1.0 - x / w) * 0.7;
            let bow = hsl(h, 0.7, 0.8);
            let strength = clamp(1.0 - abs(h - 0.35) * 2.857, 0.0, 1.0) * df(S_RB_VIS) * vis;
            out = mix(out, bow, strength * 0.5);
        }
    }
    return out;
}

fn apply_atmosphere(col0: vec3f, o: vec3f, d: vec3f, dist: f32) -> vec3f {
    if (du(S_ATMOS) == 0u) { return col0; }
    var col = col0;
    let fa = df(S_FOG_AMT);
    let fh = df(S_FOG_H);
    if (fa > 0.0 && fh > 0.0) {
        let a = clamp(1.0 - o.y / fh, 0.0, 1.0);
        let b = clamp(1.0 - (o.y + d.y * dist) / fh, 0.0, 1.0);
        let mid = clamp(1.0 - (o.y + d.y * dist * 0.5) / fh, 0.0, 1.0);
        let avg = (a + 4.0 * mid + b) / 6.0;
        var f = avg * min(dist, 1e6) / 60.0;
        if (fa < 0.1) { f *= fa * 10.0; } else { f *= fa; }
        let ff = min(1.0 - exp(-f), 1.0);
        col = mix(col, dv(S_FOG_COL) * day_k(0.05), ff);
    }
    if (du(S_RAINBOW) != 0u) { col = apply_rainbow(col, o, d, dist); }
    return apply_haze(col, dist);
}

fn cloud_shadow(p: vec3f, dir: vec3f) -> f32 {
    if (du(S_CLOUD_SHADOWS) == 0u || dir.y <= 1e-4) { return 1.0; }
    var k = 1.0;
    for (var i = 0; i < 2; i++) {
        let high = i == 1;
        let on = select(du(S_CUM_ON), du(S_STR_ON), high);
        let hgt = select(df(S_CUM_H), df(S_STR_H), high);
        if (on == 0u || hgt <= p.y) { continue; }
        let t = (hgt - p.y) / dir.y;
        let q = p + dir * t;
        k *= 1.0 - cloud_density(q.x, q.z, high) * 0.85;
    }
    return k;
}

// ---------------------------------------------------------------- media (shade.rs)

fn obj_is_plane(k: u32) -> bool { return du(ob(k) + O_KIND) == K_PLANE; }
fn obj_tc(k: u32) -> vec3f { return dv(du(ob(k) + O_MAT) + M_TRANS); }

fn medium_absorb(m: u32, t: f32) -> vec3f {
    let tc = obj_tc(m);
    if (!obj_is_plane(m)) {
        let d = min(0.03 * t * t, 1.0);
        return tc + (vec3f(1.0) - tc) * (1.0 - d);
    }
    let k = 1.0 - exp(-t / 70.0);
    return mix(vec3f(1.0), tc, k);
}

// a colour seen t away through the medium m, as (multiply, add)
fn medium_affine(m: u32, t: f32) -> array<vec3f, 2> {
    let tc = obj_tc(m);
    if (!obj_is_plane(m)) {
        let d = min(0.03 * t * t, 1.0);
        return array<vec3f, 2>(tc + (vec3f(1.0) - tc) * (1.0 - d), vec3f(0.0));
    }
    let k = 1.0 - exp(-t / 70.0);
    let haze = tc * tc * (dv(S_SUN_LIGHT) * 0.3 + dv(S_AMBIENT) * 0.55);
    return array<vec3f, 2>(medium_absorb(m, t) * (1.0 - k), haze * k);
}

fn medium_at(p: vec3f) -> u32 {
    let n = du(H_N_WATER);
    let off = du(H_WATER_OFF);
    for (var q = 0u; q < n; q++) {
        let k = du(off + q);
        let r = ob(k);
        let up = vec3f(df(r + O_M + 1u), df(r + O_M + 4u), df(r + O_M + 7u));
        if (dot(p - dv(r + O_POS), up) < 0.0) { return k; }
    }
    return NONE;
}

// ---------------------------------------------------------------- surfaces

struct Surf {
    diff_rgb: vec3f,
    amb_rgb: vec3f,
    spec_rgb: vec3f,
    trans_rgb: vec3f,
    diffuse: f32,
    ambient: f32,
    specular: f32,
    exponent: f32,
    metallic: f32,
    transparency: f32,
    reflection: f32,
    ior: f32,
    normal: vec3f,
    receive: bool,
    emission: vec3f,
    fresnel: bool,
}

fn material_of(h: Hit) -> u32 {
    let r = ob(h.obj);
    if (du(r + O_KIND) == K_MESH && h.part < du(r + O_NPARTS)) { return du(du(r + O_PARTS) + h.part); }
    return du(r + O_MAT);
}

fn cut_out(s: ptr<function, Surf>, alpha: f32) {
    let a = clamp(alpha, 0.0, 1.0);
    if (a >= 0.999) { return; }
    (*s).diffuse *= a;
    (*s).ambient *= a;
    (*s).specular *= a;
    (*s).reflection *= a;
    (*s).emission = (*s).emission * a;
    (*s).transparency = 1.0 - a * (1.0 - (*s).transparency);
    (*s).trans_rgb = mix(vec3f(1.0), (*s).trans_rgb, a);
    if (a < 0.5) { (*s).ior = 1.0; }
}

fn apply_maps(h: Hit, maps: u32, s: ptr<function, Surf>) {
    let r = ob(h.obj);
    let kind = du(r + O_KIND);
    let fam = family(kind);
    let world = h.p + cam_pos();
    let uv = maps_uv(maps, fam, fit(kind, h.local), h.ln, h.has_uv, h.uv, world);
    let u = uv.x;
    let v = uv.y;
    if (slot_on(maps, SLOT_COLOR)) {
        let sl = slot_at(maps, SLOT_COLOR);
        let c = slot_rgba(sl, u, v);
        let k = clamp(df(sl + 1u), 0.0, 1.0);
        var col = c.xyz;
        if (h.has_vcol) { col = col * h.vcol; }
        (*s).diff_rgb = mix((*s).diff_rgb, col, k);
        (*s).amb_rgb = mix((*s).amb_rgb, col, k);
        if (c.w < 0.999) { cut_out(s, 1.0 - (1.0 - c.w) * k); }
    }
    if (slot_on(maps, SLOT_SPECULAR)) {
        let sl = slot_at(maps, SLOT_SPECULAR);
        (*s).specular += (slot_value(sl, u, v) - (*s).specular) * clamp(df(sl + 1u), 0.0, 1.0);
    }
    if (slot_on(maps, SLOT_REFLECTION)) {
        let sl = slot_at(maps, SLOT_REFLECTION);
        (*s).reflection += (slot_value(sl, u, v) - (*s).reflection) * clamp(df(sl + 1u), 0.0, 1.0);
    }
    if (slot_on(maps, SLOT_TRANSPARENCY)) {
        let sl = slot_at(maps, SLOT_TRANSPARENCY);
        cut_out(s, 1.0 - slot_value(sl, u, v) * clamp(df(sl + 1u), 0.0, 1.0));
    }
    if (slot_on(maps, SLOT_GLOW)) {
        let sl = slot_at(maps, SLOT_GLOW);
        (*s).emission += slot_rgba(sl, u, v).xyz * df(sl + 1u);
    }
    let has_bump = slot_on(maps, SLOT_BUMP);
    let has_normal = slot_on(maps, SLOT_NORMAL);
    // a bump or normal slot whose picture failed to load still sets up the frame on the CPU,
    // which changes nothing without a picture
    if (!has_bump && !has_normal) { return; }
    let n = (*s).normal;
    let e = 1e-3;
    let tile = vec2f(df(maps + P_TILE), df(maps + P_TILE + 1u));
    var gu = vec3f(0.0);
    var gv = vec3f(0.0);
    for (var k = 0; k < 3; k++) {
        var dl = vec3f(0.0);
        dl[k] = e;
        let uv2 = maps_uv(maps, fam, fit(kind, h.local + dl), h.ln, h.has_uv, h.uv, world + dm(r + O_M, dl));
        var ddu = uv2.x - u;
        var ddv = uv2.y - v;
        let tu = max(abs(tile.x), 1e-9);
        let tv = max(abs(tile.y), 1e-9);
        if (ddu > 0.5 * tu) { ddu -= tu; } else if (ddu < -0.5 * tu) { ddu += tu; }
        if (ddv > 0.5 * tv) { ddv -= tv; } else if (ddv < -0.5 * tv) { ddv += tv; }
        gu[k] = ddu / e;
        gv[k] = ddv / e;
    }
    var t = h.tangent;
    if (dot(t, t) <= 1e-20) { t = dm(r + O_NM, gu); }
    t = t - n * dot(n, t);
    if (dot(t, t) < 1e-20) {
        var a = vec3f(1.0, 0.0, 0.0);
        if (abs(n.x) > 0.9) { a = vec3f(0.0, 1.0, 0.0); }
        t = cross(n, a);
    }
    t = normalize(t);
    var b = cross(n, t);
    let gvw = dm(r + O_NM, gv);
    if (dot(gvw, gvw) > 1e-20 && dot(b, gvw) < 0.0) { b = -b; }
    if (has_bump) {
        let sl = slot_at(maps, SLOT_BUMP);
        let pr = du(H_PIC_OFF) + du(sl) * PIC_STRIDE;
        let ddu = 1.0 / f32(du(pr));
        let ddv = 1.0 / f32(du(pr + 1u));
        let h0 = slot_value(sl, u, v);
        let dhdu = (slot_value(sl, u + ddu, v) - h0) / ddu;
        let dhdv = (slot_value(sl, u, v + ddv) - h0) / ddv;
        let k = df(sl + 1u) * 0.05 / sqrt(max(abs(tile.x), 1e-3));
        (*s).normal = normalize((*s).normal - (t * dhdu + b * dhdv) * k);
    }
    if (has_normal) {
        let sl = slot_at(maps, SLOT_NORMAL);
        let c = slot_rgba(sl, u, v);
        let st = df(sl + 1u);
        let q = vec3f((c.x * 2.0 - 1.0) * st, (c.y * 2.0 - 1.0) * st, max(c.z * 2.0 - 1.0, 0.05));
        let nn = normalize(t * q.x + b * q.y + (*s).normal * q.z);
        if (dot(nn, n) > 0.0) { (*s).normal = nn; }
    }
}

fn surface(h: Hit) -> Surf {
    let r = ob(h.obj);
    let m = material_of(h);
    let flags = du(m + M_FLAGS);
    var s = Surf(dv(m + M_DIFF), dv(m + M_AMB), dv(m + M_SPEC), dv(m + M_TRANS), df(m + M_DIFFUSE), df(m + M_AMBIENT), df(m + M_SPECULAR), df(m + M_EXP), df(m + M_METAL), df(m + M_TRANSP), df(m + M_REFL), df(m + M_IOR), h.n, (flags & MF_RECEIVE) != 0u, dv(m + M_GLOW), (flags & MF_FRESNEL) != 0u);
    if (HAS_BLOBS && h.mix_w.x > 0.0) {
        var d = vec3f(0.0); var a = vec3f(0.0); var sp = vec3f(0.0);
        var refl = 0.0; var spec = 0.0; var tr = 0.0;
        for (var j = 0; j < 4; j++) {
            let w = h.mix_w[j];
            if (w <= 0.0) { continue; }
            let mm = du(ob(h.mix_obj[j]) + O_MAT);
            d += dv(mm + M_DIFF) * w;
            a += dv(mm + M_AMB) * w;
            sp += dv(mm + M_SPEC) * w;
            refl += df(mm + M_REFL) * w;
            spec += df(mm + M_SPECULAR) * w;
            tr += df(mm + M_TRANSP) * w;
        }
        s.diff_rgb = d;
        s.amb_rgb = a;
        s.spec_rgb = sp;
        s.reflection = refl;
        s.specular = spec;
        s.transparency = tr;
    }
    if (h.has_vcol) {
        s.diff_rgb = s.diff_rgb * h.vcol;
        s.amb_rgb = s.amb_rgb * h.vcol;
        s.emission = s.emission * h.vcol;
    }
    let tex = du(m + M_TEX);
    if (du(r + O_KIND) == K_TERRAIN) {
        let tr = du(r + O_DATA);
        if (du(tr + TR_USEGRAD) != 0u && !(tex != NONE && (flags & MF_TEX_DIFFUSE) != 0u)) {
            let f = (h.alt + df(tr + TR_SHIFT)) * 255.0;
            let i = floor(f);
            let fr = f - i;
            let ia = u32(((i32(i) % 256) + 256) % 256);
            let ib = u32(((i32(i) + 1) % 256 + 256) % 256);
            let g = du(tr + TR_GRAD);
            let c = mix(dv(g + ia * 3u), dv(g + ib * 3u), fr);
            s.diff_rgb = c;
            s.amb_rgb = c;
        }
    }
    if (tex != NONE) {
        let size = dv(r + O_SCALE);
        let alt = h.alt;
        let slope = 1.0 - abs(h.n.y);
        let world = h.p + cam_pos();
            let bump = df(m + M_BUMP);
        let probes = select(1, 4, (flags & MF_TEX_BUMP) != 0u && bump != 0.0);
        let e = 0.01 * max(df(tex + T_SCALE), 1e-6);
        let ls = 1.0 / max(max3(size), 1e-9);
        var ts = TexS(vec3f(0.0), 0.0);
        var g = vec3f(0.0);
        for (var k = 0; k < probes; k++) {
            var dp = vec3f(0.0);
            if (k > 0) { dp[k - 1] = e; }
            let r_ = tex_eval(tex, tex_map(tex, world + dp, h.local + dp * ls, size), alt, slope);
            if (k == 0) { ts = r_; } else { g[k - 1] = r_.value - ts.value; }
        }
        if ((flags & MF_TEX_DIFFUSE) != 0u) { s.diff_rgb = ts.color; }
        if ((flags & MF_TEX_AMBIENT) != 0u) { s.amb_rgb = ts.color; }
        if (probes > 1) {
            let oct = f32(du(tex + T_OCT0));
            g = g / sqrt(0.5 / (oct + 1.0) + dot(g, g));
            let k = bump * 20.0;
            if (abs(k) > 1e-10) { s.normal = normalize(s.normal - g * k); }
        }
    }
    let maps = du(m + M_MAPS);
    if (maps != NONE) {
        var any = false;
        for (var k = 0u; k < 7u; k++) { if (du(maps + P_SLOTS + k * 3u) != NONE) { any = true; } }
        if (any) { apply_maps(h, maps, &s); }
    }
    // foam on wave crests: white, rough and opaque
    let wv = du(r + O_WAVES);
    if (HAS_WAVES && wv != NONE) {
        let wp = h.p + cam_pos();
        let f = foam_at(wv, wp.x, wp.z);
        if (f > 0.0) {
            let c = dv(wv + W_FOAMCOL);
            s.diff_rgb = mix(s.diff_rgb, c, f);
            s.amb_rgb = mix(s.amb_rgb, c, f);
            s.diffuse = s.diffuse + max(0.9 - s.diffuse, 0.0) * f;
            s.ambient = s.ambient + max(0.5 - s.ambient, 0.0) * f;
            s.reflection *= 1.0 - f;
            s.transparency *= 1.0 - f;
            s.specular *= 1.0 - 0.8 * f;
        }
    }
    return s;
}

// ---------------------------------------------------------------- volumes (volume.rs)

fn obj_vol(k: u32) -> u32 { return du(du(ob(k) + O_MAT) + M_VOL); }

fn depth_in(kind: u32, q: vec3f) -> f32 {
    switch kind {
        case 1u: { return 2.0 * max(abs(q.x), max(abs(q.y), abs(q.z))); }
        case 2u: { return max(length(vec2f(q.x, q.z)), abs(q.y)); }
        case 3u: {
            let allowed = max((1.0 - q.y) * 0.5, 1e-6);
            return max(length(vec2f(q.x, q.z)) / allowed, abs(q.y));
        }
        case 4u: {
            let allowed = max((1.0 - q.y) * 0.5, 1e-6);
            return max(max(abs(q.x), abs(q.z)) / allowed, abs(q.y));
        }
        default: { return length(q); }
    }
}

fn smooth01(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// density and heat at a point q of the object's own space
fn vol_sample(v: u32, kind: u32, q: vec3f) -> vec2f {
    let r = depth_in(kind, q);
    if (r >= 1.0) { return vec2f(0.0); }
    let body = 1.0 - smooth01(1.0 - max(clamp(df(v + V_EDGE), 0.0, 1.0), 1e-3), 1.0, r);
    if (body <= 0.0) { return vec2f(0.0); }
    var k = body;
    let fuzz = df(v + V_FUZZ);
    if (fuzz > 0.0) {
        let off = f32(du(v + V_SEED)) * 17.31;
        let sc = max(df(v + V_SCALE), 0.01);
        let w = vec3f(q.x / sc + off, q.y / (sc * max(df(v + V_STRETCH), 0.1)) - off * 0.5, q.z / sc + off * 0.37);
        var sum = 0.0; var amp = 1.0; var norm = 0.0; var f = 1.0;
        let det = clamp(du(v + V_DETAIL), 1u, 8u);
        for (var i = 0u; i < det; i++) {
            sum += amp * smooth3(w * f);
            norm += amp;
            amp *= 0.5;
            f *= 2.03;
        }
        k = smooth01(0.0, 0.35, body - fuzz * (1.0 - sum / norm) * 1.1);
    }
    if (k <= 0.0) { return vec2f(0.0); }
    let low = clamp(1.0 - (q.y + 1.0) * 0.35, 0.0, 1.0);
    return vec2f(df(v + V_DENSITY) * k, clamp(k * low, 0.0, 1.0));
}

fn fire_color(heat: f32) -> vec3f {
    let h = clamp(heat, 0.0, 1.0);
    if (h <= 0.25) { return mix(vec3f(0.0), vec3f(0.55, 0.06, 0.0), h / 0.25); }
    if (h <= 0.55) { return mix(vec3f(0.55, 0.06, 0.0), vec3f(1.0, 0.42, 0.05), (h - 0.25) / 0.3); }
    if (h <= 0.8) { return mix(vec3f(1.0, 0.42, 0.05), vec3f(1.0, 0.78, 0.25), (h - 0.55) / 0.25); }
    return mix(vec3f(1.0, 0.78, 0.25), vec3f(1.0, 0.97, 0.8), (h - 0.8) / 0.2);
}

// the stretch of a ray inside object k's solid, clipped to (tmin, tmax); x > y when none
fn volume_span(k: u32, ray: Ray, tmin: f32, tmax: f32) -> vec2f {
    let v = cut_iv(k, ray);
    if (!v.ok) { return vec2f(1.0, 0.0); }
    let a = max(v.a, tmin);
    let b = min(v.b, tmax);
    if (b <= a) { return vec2f(1.0, 0.0); }
    return vec2f(a, b);
}

// light the volume of object k stops along a ray between s and e (optical depth)
fn volume_depth(k: u32, ray: Ray, s: f32, e: f32, steps: u32) -> f32 {
    let r = ob(k);
    let v = obj_vol(k);
    let kind = du(r + O_KIND);
    let pos = dv(r + O_POS);
    let dt = (e - s) / f32(steps);
    let kk = length(dm(r + O_INV, ray.d));
    var tau = 0.0;
    for (var i = 0u; i < steps; i++) {
        let p = ray.o + ray.d * (s + (f32(i) + 0.5) * dt);
        tau += vol_sample(v, kind, dm(r + O_INV, p - pos)).x * dt * kk;
    }
    return tau;
}

// ---------------------------------------------------------------- caustics (caustics.rs)

// light per unit area the photons bring to world point p facing n: the nearest 48 that
// arrived on this side of the surface, close to its plane and within the reach (all of them
// when there are no more), weighted by a cone filter. Two walks of the k-d tree: the first
// keeps the 48 nearest distances in a heap to find the circle, the second sums inside it.
fn irradiance(p: vec3f, n: vec3f) -> vec3f {
    let reach = df(H_PH_RADIUS);
    let photons = du(H_PHOTONS);
    var hd: array<f32, 48>;
    var count = 0u;
    var over = false;
    var stack_n: array<u32, 40>;
    let reach2 = reach * reach;
    let slab = reach * 0.1;
    var r2 = reach2;
    var sum = vec3f(0.0);
    for (var walk = 0u; walk < 2u; walk++) {
        var sp = 1u;
        stack_n[0] = 0u;
        let r = sqrt(r2);
        for (var guard = 0u; guard < 200000u && sp > 0u; guard++) {
            sp -= 1u;
            var node = stack_n[sp];
            loop {
                let ph = photons + node * PHOTON_STRIDE;
                // skip a part whose box is beyond the circle, or away from the surface's
                // plane (only photons close to it count)
                var bound = r2;
                if (walk == 0u && over) { bound = hd[0]; }
                let blo = dv(ph + PH_LO);
                let bhi = dv(ph + PH_HI);
                let gap = max(max(blo - p, p - bhi), vec3f(0.0));
                if (dot(gap, gap) >= bound) { break; }
                let c = (blo + bhi) * 0.5 - p;
                let e = dot((bhi - blo) * 0.5, abs(n));
                if (abs(dot(c, n)) - e > slab) { break; }
                let d = dv(ph) - p;
                let d2 = dot(d, d);
                if (d2 < bound && dot(dv(ph + 3u), n) < 0.0 && abs(dot(d, n)) <= slab) {
                    if (walk == 1u) {
                        let w = 1.0 - sqrt(d2) / r;
                        if (w > 0.0) { sum += dv(ph + 6u) * w; }
                    } else if (count < 48u) {
                        var k = count;
                        hd[k] = d2;
                        count++;
                        while (k > 0u) {
                            let up = (k - 1u) / 2u;
                            if (hd[up] >= hd[k]) { break; }
                            let t = hd[up]; hd[up] = hd[k]; hd[k] = t;
                            k = up;
                        }
                    } else {
                        // more than 48: only nearer ones than the 48th matter now
                        over = true;
                        if (d2 < hd[0]) {
                            hd[0] = d2;
                            var k = 0u;
                            loop {
                                let l = 2u * k + 1u;
                                if (l >= 48u) { break; }
                                var m = l;
                                if (l + 1u < 48u && hd[l + 1u] > hd[l]) { m = l + 1u; }
                                if (hd[k] >= hd[m]) { break; }
                                let t = hd[m]; hd[m] = hd[k]; hd[k] = t;
                                k = m;
                            }
                        }
                    }
                }
                // down the side p is on; the other side waits on the stack
                let flags = du(ph + PH_FLAGS);
                let axis = flags & 3u;
                let diff = p[axis] - df(ph + axis);
                let has_l = (flags & 4u) != 0u;
                let has_r = (flags & 8u) != 0u;
                var near = NONE;
                var far = NONE;
                if (diff < 0.0) {
                    if (has_l) { near = node + 1u; }
                    if (has_r) { far = du(ph + PH_RIGHT); }
                } else {
                    if (has_r) { near = du(ph + PH_RIGHT); }
                    if (has_l) { far = node + 1u; }
                }
                if (far != NONE && sp < 40u) {
                    stack_n[sp] = far;
                    sp++;
                }
                if (near == NONE) { break; }
                node = near;
            }
        }
        if (walk == 0u) {
            if (count == 0u) { return vec3f(0.0); }
            if (over) { r2 = max(hd[0], (reach * 0.02) * (reach * 0.02)); }
        }
    }
    return sum / (PI * r2 / 3.0);
}

// ---------------------------------------------------------------- lights

struct LS { ok: bool, dir: vec3f, dist: f32, color: vec3f, atten: f32, shadows: bool, is_sun: bool, has_centre: bool, centre: vec3f, spread: f32 }

fn ls_none() -> LS { return LS(false, vec3f(0.0), 0.0, vec3f(0.0), 0.0, false, false, false, vec3f(0.0), 0.0); }

fn gel_colour(lr: u32, u0: f32, v0: f32) -> vec3f {
    let pic = du(lr + L_GEL);
    let s = df(lr + L_GEL_SIN);
    let c = df(lr + L_GEL_COS);
    let u = u0 * c - v0 * s;
    let v = u0 * s + v0 * c;
    let k = 0.5 / max(df(lr + L_GEL_SIZE), 1e-3);
    let px = pic_sample(pic, 0.5 + u * k, 0.5 + v * k);
    return px.xyz * px.w + vec3f(1.0 - px.w);
}

fn light_sample(lr: u32, p: vec3f) -> LS {
    let pos = dv(lr + L_POS);
    let axis_down = dv(lr + L_AXIS);
    let to = pos - p;
    let raw = length(to);
    let kind = du(lr + L_KIND);
    let edge = df(lr + L_EDGE);
    var dir = vec3f(0.0);
    var weight = 1.0;
    if (kind == 0u) {
        dir = to / max(raw, 1e-12);
    } else if (kind == 1u) {
        let l = to / max(raw, 1e-12);
        let cs = dot(-l, axis_down);
        let ce = df(lr + L_CE);
        if (cs < ce) { return ls_none(); }
        let u = clamp((cs - ce) / (1.0 - ce), 0.0, 1.0);
        dir = l;
        if (edge > 0.0) { weight = spow(u, edge); }
    } else {
        let q = dm(lr + L_INV, p - pos);
        if (q.y > 0.0) { return ls_none(); }
        var w = 0.0;
        if (kind == 2u) {
            if (abs(q.x) > 0.5 || abs(q.z) > 0.5) { return ls_none(); }
            w = (1.0 - 4.0 * q.x * q.x) * (1.0 - 4.0 * q.z * q.z);
        } else {
            let r2 = q.x * q.x + q.z * q.z;
            if (r2 > 0.25) { return ls_none(); }
            w = 1.0 - 4.0 * r2;
        }
        dir = -axis_down;
        if (edge > 0.0) { weight = spow(max(w, 0.0), edge); }
    }
    var gel = vec3f(1.0);
    if (kind != 0u && du(lr + L_GEL) != NONE) {
        let q = dmt(lr + L_ROT, p - pos);
        var uv = vec2f(0.0);
        if (kind == 1u) {
            let k = -q.y * df(lr + L_TAN);
            uv = vec2f(q.x / max(k, 1e-9), q.z / max(k, 1e-9));
        } else {
            let sc = dv(lr + L_SCALE);
            uv = vec2f(q.x / max(sc.x * 0.5, 1e-9), q.z / max(sc.z * 0.5, 1e-9));
        }
        gel = gel_colour(lr, uv.x, uv.y);
    }
    if (max3(gel) < 1e-4) { return ls_none(); }
    let dist = raw + 1.0;
    let range = df(lr + L_RANGE);
    var atten = 1.0;
    let fo = du(lr + L_FALLOFF);
    if (fo == 1u) { atten = range / dist; }
    if (fo >= 2u) { atten = (range / dist) * (range / dist); }
    let parallel = kind >= 2u;
    var out = LS(true, dir, raw, dv(lr + L_COLOR) * gel * (df(lr + L_INT) * weight), atten, du(lr + L_SHADOWS) != 0u, false, !parallel, pos, df(lr + L_SIZE) * 0.5);
    if (parallel) {
        out.dist = -dot(p - pos, dir);
        out.spread = atan(df(lr + L_SIZE) * 0.02);
    }
    return out;
}

// the part of the ray between lo and hi inside a light's beam (x > y when none)
fn beam_span(lr: u32, ray: Ray, lo: f32, hi: f32) -> vec2f {
    let kind = du(lr + L_KIND);
    let pos = dv(lr + L_POS);
    if (kind == 0u) { return vec2f(lo, hi); }
    if (kind == 1u) {
        let d = dv(lr + L_AXIS);
        let ce = df(lr + L_CE);
        let c2 = ce * ce;
        let co = ray.o - pos;
        let dd = dot(ray.d, d);
        let cd = dot(co, d);
        let qa = dd * dd - c2 * dot(ray.d, ray.d);
        let qb = 2.0 * (dd * cd - c2 * dot(ray.d, co));
        let qc = cd * cd - c2 * dot(co, co);
        let disc = qb * qb - 4.0 * qa * qc;
        var out = vec2f(1.0, 0.0);
        var n = 1;
        var p0 = vec2f(lo, hi);
        var p1 = vec2f(1.0, 0.0);
        if (!(disc < 0.0 || abs(qa) < 1e-12)) {
            let sq = sqrt(disc);
            let a = (-qb - sq) / (2.0 * qa);
            let b = (-qb + sq) / (2.0 * qa);
            let r1 = min(a, b);
            let r2 = max(a, b);
            if (qa < 0.0) { p0 = vec2f(r1, r2); } else { p0 = vec2f(-INF, r1); p1 = vec2f(r2, INF); n = 2; }
        }
        for (var k = 0; k < n; k++) {
            var pc = p0;
            if (k == 1) { pc = p1; }
            let a = max(pc.x, lo);
            let b = min(pc.y, hi);
            if (b > a) {
                let v = co + ray.d * (0.5 * (a + b));
                let along = dot(v, d);
                if (along > 0.0 && along * along >= c2 * dot(v, v)) {
                    if (out.x > out.y) { out = vec2f(a, b); } else { out = vec2f(min(out.x, a), max(out.y, b)); }
                }
            }
        }
        return out;
    }
    let o = dm(lr + L_INV, ray.o - pos);
    let dir = dm(lr + L_INV, ray.d);
    var a = lo;
    var b = hi;
    for (var ax = 0; ax < 3; ax++) {
        var mn = -0.5;
        var mx = 0.5;
        if (ax == 1) { mn = -INF; mx = 0.0; }
        if (abs(dir[ax]) < 1e-12) {
            if (o[ax] < mn || o[ax] > mx) { return vec2f(1.0, 0.0); }
        } else {
            let t0 = (mn - o[ax]) / dir[ax];
            let t1 = (mx - o[ax]) / dir[ax];
            a = max(a, min(t0, t1));
            b = min(b, max(t0, t1));
        }
    }
    return vec2f(a, b);
}

fn sun_sample() -> LS {
    return LS(true, dv(S_SUN_DIR), INF, dv(S_SUN_LIGHT), 1.0, true, true, false, vec3f(0.0), df(S_SUN_SPREAD));
}

// light let through along a shadow ray from p toward dir, up to max_t
// light let through along a shadow ray from p toward dir, up to max_t: a quick look for
// anything opaque first, then (only past see-through things) surface by surface
fn shadow_transmission(p: vec3f, dir: vec3f, max_t: f32) -> vec3f {
    let ray = Ray(p, dir);
    var trans = vec3f(1.0);
    var t = 0.0;
    for (var i = 0; i < 101; i++) {
        let f = search(ray, t, max_t, NONE, i == 0);
        if (i == 0) {
            if (f.occ == 1u) { return vec3f(0.0); }
            if (f.occ == 0u) { return vec3f(1.0); }
            continue;
        }
        if (f.k == NONE) { break; }
        let h = complete(f.k, ray, f.pd);
        let m = material_of(h);
        t = h.t + eps_at(h.p);
        if ((du(m + M_FLAGS) & MF_CAST) == 0u) { continue; }
        // a volume dims the light by how much of the mass the ray crosses, then lets it on
        if (HAS_VOLUMES && du(m + M_VOL) != NONE) {
            let vs = volume_span(h.obj, ray, max(h.t - RAY_EPS, 0.0), max_t);
            if (vs.x < vs.y) {
                trans = trans * exp(-volume_depth(h.obj, ray, vs.x, vs.y, 8u));
                if (max3(trans) < 1e-3) { return vec3f(0.0); }
                let whole = volume_span(h.obj, ray, 0.0, INF);
                if (whole.x < whole.y) { t = max(t, whole.y + eps_at(h.p)); }
                continue;
            }
        }
        var tr = df(m + M_TRANSP);
        var tc = dv(m + M_TRANS);
        let maps = du(m + M_MAPS);
        if (slot_on(maps, SLOT_COLOR) || slot_on(maps, SLOT_TRANSPARENCY)) {
            let s = surface(h);
            tr = s.transparency;
            tc = s.trans_rgb;
        }
        if (tr <= 0.0) { return vec3f(0.0); }
        let hk = du(ob(h.obj) + O_KIND);
        if (HAS_PHOTONS && du(H_PHOTONS) != NONE && df(m + M_IOR) > 1.001 && hk != K_DISC && hk != K_SQUARE) { return vec3f(0.0); }
        trans = trans * tc * tr;
        if (max3(trans) < 1e-3) { return vec3f(0.0); }
    }
    return trans;
}

fn light_through(origin: vec3f, l: LS, hard: bool) -> vec3f {
    var n = du(H_SOFT);
    let soft = n > 1u && l.spread > 0.0 && !hard;
    if (!soft) { n = 1u; }
    var a = vec3f(0.0, 1.0, 0.0);
    if (abs(l.dir.y) >= 0.9) { a = vec3f(1.0, 0.0, 0.0); }
    let u = normalize(cross(l.dir, a));
    let v = cross(l.dir, u);
    let golden = PI * (3.0 - sqrt(5.0));
    var turn = 0.0;
    if (soft) { turn = rnd() * TAU; }
    let first = min(n, 4u);
    var sum = vec3f(0.0);
    var lo = INF;
    var hi = -INF;
    for (var j = 0u; j < n; j++) {
        // the first four rays decide whether the point is fully lit or fully shadowed
        if (j == first && hi - lo < 1e-6) { return sum / f32(first); }
        var dir = l.dir;
        var len = l.dist;
        if (soft) {
            let rr = sqrt((f32(j) + rnd()) / f32(n));
            let th = f32(j) * golden + turn;
            let x = rr * cos(th);
            let y = rr * sin(th);
            if (l.has_centre) {
                let dd = l.centre + (u * x + v * y) * l.spread - origin;
                len = max(length(dd), 1e-9);
                dir = dd / len;
            } else {
                dir = normalize(l.dir + (u * x + v * y) * tan(l.spread));
            }
        }
        let tt = shadow_transmission(origin, dir, len);
        if (j < first) {
            lo = min(lo, min3(tt));
            hi = max(hi, max3(tt));
        }
        sum += tt;
    }
    return sum / f32(n);
}


// Light at a surface (beams = false): the sun and the lamps, with shadows, plus ambient and
// sky light. Or (beams = true) the glow of the air in the volume lights' beams along `ray`
// up to t_end. One loop, so the shadow code is built into the program only once.
fn lighting(beams: bool, h: Hit, s: Surf, view: vec3f, ng: vec3f, ray: Ray, t_end: f32, beam_from: u32) -> vec3f {
    var sum = vec3f(0.0);
    let nl = du(H_N_LIGHTS);
    let lo = du(H_LIGHTS_OFF);
    let sun = max3(dv(S_SUN_LIGHT)) > 1e-4;
    let k_soft = 1.0 - df(S_SHADOW_INT);
    var jobs = nl + 1u;
    if (HAS_BEAMS && beams) { jobs = nl * BEAM_CHUNK; }
    var b0 = 0.0;
    var bdt = 0.0;
    var bjit = 0.0;
    var bon = false;
    for (var j = 0u; j < jobs; j++) {
        var lr = NONE;
        var p = h.p;
        if (HAS_BEAMS && beams) {
            lr = lo + (j / BEAM_CHUNK) * LIGHT_STRIDE;
            let step = beam_from + j % BEAM_CHUNK;
            if (j % BEAM_CHUNK == 0u) {
                // the part of the ray inside this light's beam and the ball of its reach
                bon = false;
                let beam = df(lr + L_BEAM);
                if (beam > 0.0) {
                    let fo = du(lr + L_FALLOFF);
                    var kr = 4.0;
                    if (fo == 0u) { kr = 12.0; } else if (fo == 1u) { kr = 8.0; }
                    let reach = max(df(lr + L_RANGE) * kr, 1.0);
                    let oc = ray.o - dv(lr + L_POS);
                    let bb = dot(oc, ray.d);
                    let disc = bb * bb - (dot(oc, oc) - reach * reach);
                    if (disc > 0.0) {
                        let sp = beam_span(lr, ray, max(-bb - sqrt(disc), 0.0), -bb + sqrt(disc));
                        let t1 = min(sp.y, t_end);
                        if (sp.x < sp.y && t1 > sp.x) {
                            bon = true;
                            b0 = sp.x;
                            bdt = (t1 - sp.x) / f32(BEAM_STEPS);
                            bjit = rnd();
                        }
                    }
                }
            }
            if (!bon) { continue; }
            p = ray.o + ray.d * (b0 + (f32(step) + bjit) * bdt);
        } else if (j > 0u) {
            lr = lo + (j - 1u) * LIGHT_STRIDE;
        }
        var l = ls_none();
        if (lr == NONE) {
            if (sun) { l = sun_sample(); }
        } else {
            l = light_sample(lr, p);
        }
        if (!l.ok) { continue; }
        var lc = l.color;
        var nl_ = 1.0;
        var need = false;
        var origin = p;
        if (beams) {
            let range = max(df(lr + L_RANGE), 0.1);
            if (du(lr + L_FALLOFF) != 0u) { lc = lc * ((range / (max(l.dist, 0.0) + range)) * (range / (max(l.dist, 0.0) + range))); }
            if (max3(lc) < 1e-4) { continue; }
            need = l.shadows;
        } else {
            nl_ = dot(s.normal, l.dir);
            if (nl_ <= 0.0) { continue; }
            need = s.receive && l.shadows && k_soft < 1.0 && dot(ng, l.dir) > 0.0;
            origin = h.p + ng * eps_at(h.p);
        }
        if (need) {
            var t = light_through(origin, l, beams);
            if (beams) {
                lc = lc * t;
            } else {
                if (l.is_sun && max3(t) > 0.0) { t = t * cloud_shadow(origin + cam_pos(), l.dir); }
                if (k_soft <= 0.0) { lc = lc * t; } else { lc = lc * t + (lc - lc * t) * k_soft; }
            }
        }
        if (beams) {
            sum += lc * (bdt * df(lr + L_BEAM) * 0.3 / max(df(lr + L_RANGE), 0.1));
            continue;
        }
        if (max3(lc) < 1e-6) { continue; }
        var dif = vec3f(0.0);
        if (s.diffuse > 0.0) { dif = s.diff_rgb * (nl_ * s.diffuse); }
        var spec = vec3f(0.0);
        if (s.specular > 0.0) {
            let rv = dot(s.normal * (2.0 * nl_) - l.dir, view);
            if (rv > 0.0) {
                let pw = spow(rv, max(s.exponent, 1.0));
                var c = vec3f(s.specular);
                if (s.metallic > 0.0) {
                    c = (vec3f(1.0) - (vec3f(1.0) - s.diff_rgb) * (abs(dot(s.normal, view)) * s.metallic)) * s.specular;
                }
                spec = s.spec_rgb * c * pw;
            }
        }
        sum += lc * (dif + spec) * l.atten;
    }
    if (beams) { return sum; }
    sum += dv(S_AMBIENT) * s.amb_rgb * s.ambient;
    let n = s.normal;
    if (du(S_SKY_LIGHT) != 0u && n.y > 0.0 && du(S_ATMOS) != 0u) {
        let skycol = mix(dv(S_DOME_RAW), dv(S_HORIZON_RAW), 0.5) * day_k(0.05);
        sum += skycol * s.diff_rgb * ((s.diffuse + s.ambient) * 0.5 * n.y);
    }
    return sum;
}

// light reaching a point inside a soft mass from the sun and the lamps (without other
// objects' shadows, as on the CPU), with the mass's own shadow from the sun
fn volume_light(k: u32, p: vec3f, self_shadow: bool) -> vec3f {
    var sum = vec3f(0.0);
    let nl = du(H_N_LIGHTS);
    let lo = du(H_LIGHTS_OFF);
    let sun = max3(dv(S_SUN_LIGHT)) > 1e-4;
    for (var j = 0u; j <= nl; j++) {
        var l = ls_none();
        if (j == 0u) {
            if (sun) { l = sun_sample(); }
        } else {
            l = light_sample(lo + (j - 1u) * LIGHT_STRIDE, p);
        }
        if (!l.ok) { continue; }
        var c = l.color * l.atten;
        if (l.is_sun && self_shadow) {
            let to_sun = Ray(p, l.dir);
            let vs = volume_span(k, to_sun, 0.0, INF);
            if (vs.x < vs.y) {
                let tau = volume_depth(k, to_sun, vs.x, vs.y, 5u);
                c = c * (exp(-tau) * 0.55 + exp(-tau * 0.12) * 0.45);
            }
        }
        sum += c;
    }
    return sum;
}

// ---------------------------------------------------------------- the tracer


struct Sample { color: vec3f, id: u32 }

struct Task {
    o: vec3f,
    tmin: f32,
    d: vec3f,
    // depth << 16 | kind << 8 | colour band (BAND_NONE: white light)
    dkb: u32,
    w: vec3f,
    medium: u32,
    m: vec3f,
    env: u32,
    skip: u32,
}

fn task(o: vec3f, d: vec3f, tmin: f32, depth: u32, w: vec3f, m: vec3f, medium: u32, env: u32, skip: u32, kind: u32, band: u32) -> Task {
    return Task(o, tmin, d, (depth << 16u) | (kind << 8u) | band, w, medium, m, env, skip);
}

// a unit normal in one word (octahedral), and back
fn oct_pack(n: vec3f) -> u32 {
    var p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    if (n.z < 0.0) { p = (vec2f(1.0) - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0)); }
    return pack2x16snorm(p);
}
fn oct_unpack(w: u32) -> vec3f {
    let p = unpack2x16snorm(w);
    var n = vec3f(p, 1.0 - abs(p.x) - abs(p.y));
    if (n.z < 0.0) { n = vec3f((vec2f(1.0) - abs(n.yx)) * select(vec2f(-1.0), vec2f(1.0), n.xy >= vec2f(0.0)), n.z); }
    return normalize(n);
}

// the share of red, green and blue each colour band carries (shade.rs BANDS)
fn band_rgb(k: u32) -> vec3f {
    var c = vec3f(1.0, 0.0, 0.0);
    switch k {
        case 1u: { c = vec3f(0.9, 0.35, 0.0); }
        case 2u: { c = vec3f(0.6, 0.8, 0.0); }
        case 3u: { c = vec3f(0.0, 1.0, 0.1); }
        case 4u: { c = vec3f(0.0, 0.6, 0.6); }
        case 5u: { c = vec3f(0.0, 0.15, 1.0); }
        case 6u: { c = vec3f(0.35, 0.0, 0.8); }
        default: {}
    }
    return c / vec3f(2.85, 2.9, 2.5);
}

fn band_ior(ior: f32, disp: f32, band: u32) -> f32 {
    if (band == BAND_NONE || disp <= 0.0) { return ior; }
    return ior + disp * (f32(band) / 3.0 - 1.0) * 0.5;
}

fn refract_dir(d: vec3f, n: vec3f, eta: f32) -> vec3f {
    if (abs(eta - 1.0) <= 1e-6) { return d; }
    let cosi = -dot(d, n);
    let k = 1.0 - eta * eta * (1.0 - cosi * cosi);
    if (k < 0.0) { return d; }
    return d * eta + n * (eta * cosi - sqrt(k));
}

// whether every channel is an ordinary number (bit test: compilers may drop x != x)
fn finite3(c: vec3f) -> bool {
    return all((bitcast<vec3<u32>>(c) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u));
}

var<private> stack: array<Task, STACK>;
var<private> sp: u32;
var<private> acc: vec3f;
var<private> id: u32;
var<private> first: bool;
// tasks this ray has done so far (it stops at 4096, as a ray did before work was split)
var<private> done: u32;

fn save_state(i: u32) {
    let b = i * STATE_STRIDE;
    STATE[b] = sp;
    STATE[b + 1u] = bitcast<u32>(acc.x);
    STATE[b + 2u] = bitcast<u32>(acc.y);
    STATE[b + 3u] = bitcast<u32>(acc.z);
    STATE[b + 4u] = id;
    STATE[b + 5u] = select(0u, 1u, first);
    STATE[b + 6u] = rng;
    STATE[b + 7u] = done;
    for (var k = 0u; k < sp; k++) {
        let t = stack[k];
        let o = b + 8u + k * 16u;
        STATE[o] = bitcast<u32>(t.o.x); STATE[o + 1u] = bitcast<u32>(t.o.y); STATE[o + 2u] = bitcast<u32>(t.o.z);
        STATE[o + 3u] = bitcast<u32>(t.tmin);
        STATE[o + 4u] = bitcast<u32>(t.d.x); STATE[o + 5u] = bitcast<u32>(t.d.y); STATE[o + 6u] = bitcast<u32>(t.d.z);
        STATE[o + 7u] = t.dkb;
        STATE[o + 8u] = bitcast<u32>(t.w.x); STATE[o + 9u] = bitcast<u32>(t.w.y); STATE[o + 10u] = bitcast<u32>(t.w.z);
        STATE[o + 11u] = t.medium;
        STATE[o + 12u] = bitcast<u32>(t.m.x); STATE[o + 13u] = bitcast<u32>(t.m.y); STATE[o + 14u] = bitcast<u32>(t.m.z);
        STATE[o + 15u] = t.env;
    }
    for (var k = 0u; k < sp; k++) {
        STATE[b + 8u + STACK * 16u + k] = stack[k].skip;
    }
}

fn load_state(i: u32) {
    let b = i * STATE_STRIDE;
    sp = STATE[b];
    acc = vec3f(bitcast<f32>(STATE[b + 1u]), bitcast<f32>(STATE[b + 2u]), bitcast<f32>(STATE[b + 3u]));
    id = STATE[b + 4u];
    first = STATE[b + 5u] != 0u;
    rng = STATE[b + 6u];
    done = STATE[b + 7u];
    for (var k = 0u; k < sp; k++) {
        let o = b + 8u + k * 16u;
        stack[k] = Task(
            vec3f(bitcast<f32>(STATE[o]), bitcast<f32>(STATE[o + 1u]), bitcast<f32>(STATE[o + 2u])),
            bitcast<f32>(STATE[o + 3u]),
            vec3f(bitcast<f32>(STATE[o + 4u]), bitcast<f32>(STATE[o + 5u]), bitcast<f32>(STATE[o + 6u])),
            STATE[o + 7u],
            vec3f(bitcast<f32>(STATE[o + 8u]), bitcast<f32>(STATE[o + 9u]), bitcast<f32>(STATE[o + 10u])),
            STATE[o + 11u],
            vec3f(bitcast<f32>(STATE[o + 12u]), bitcast<f32>(STATE[o + 13u]), bitcast<f32>(STATE[o + 14u])),
            STATE[o + 15u],
            STATE[b + 8u + STACK * 16u + k]);
    }
}

// a camera ray's first tasks: the ray itself, and the volume lights' beams along it
fn begin_ray(ray0: Ray) {
    sp = 0u;
    done = 0u;
    acc = vec3f(0.0);
    id = 255u;
    first = true;
    let medium0 = medium_at(ray0.o);
    stack[sp] = task(ray0.o, ray0.d, 0.0, 0u, vec3f(1.0), vec3f(1.0), medium0, NONE, NONE, T_RAY, BAND_NONE);
    sp++;
    // volume lights: the glow of their beams along the camera ray (popped last)
    if (HAS_BEAMS && du(H_BEAMS) != 0u) {
        stack[sp] = task(ray0.o, ray0.d, RAY_EPS, 0u, vec3f(1.0), vec3f(1.0), NONE, 0u, SKIP_VOLUMES, T_BEAMS, BAND_NONE);
        sp++;
    }
}

// work through up to `budget` tasks of the current ray (a task is one hit, with its lighting)
fn run_tasks(budget: u32) {
    let max_depth = du(H_MAX_DEPTH);
    let cp = cam_pos();
    for (var guard = 0u; guard < budget && sp > 0u; guard++) {
        done++;
        if (done > 4096u) { sp = 0u; break; }
        sp -= 1u;
        let tk = stack[sp];
        let kind = (tk.dkb >> 8u) & 255u;
        let band = tk.dkb & 255u;
        let depth = tk.dkb >> 16u;
        if (HAS_DISPERSION && kind == T_BANDS) {
            // white light splitting in dispersive glass: hand out one band, and come back for
            // the next
            let w = band_rgb(band);
            let x = unpack2x16float(tk.skip);
            let n_next = band_ior(x.x, x.y, band);
            let dir = refract_dir(tk.d, oct_unpack(tk.env), tk.tmin / n_next);
            if (band < 6u && sp < STACK) {
                var nx = tk;
                nx.dkb = (depth << 16u) | (T_BANDS << 8u) | (band + 1u);
                stack[sp] = nx;
                sp++;
            }
            if (sp < STACK) {
                stack[sp] = task(tk.o, normalize(dir), eps_at(tk.o), depth, tk.w * w, tk.m * w, tk.medium, NONE, NONE, T_RAY, band);
                sp++;
            }
            continue;
        }
        let ray = Ray(tk.o, tk.d);
        // the nearest hit; for a soft mass, a second look for anything inside it
        var h = no_hit();
        var vs = vec2f(1.0, 0.0);
        var inner_t = 0.0;
        for (var look = 0; look < 2; look++) {
            var t0 = tk.tmin;
            var t1 = INF;
            var skip = tk.skip;
            if (look == 1) {
                if (!HAS_VOLUMES || kind != T_RAY || !h.found || obj_vol(h.obj) == NONE) { break; }
                vs = volume_span(h.obj, ray, tk.tmin, INF);
                if (vs.x >= vs.y) { break; }
                t0 = vs.x + RAY_EPS;
                t1 = vs.y;
                skip = h.obj;
            }
            let hh = nearest(ray, t0, t1, skip);
            if (look == 0) { h = hh; } else { inner_t = select(vs.y, hh.t, hh.found); }
        }
        // the volume lights' beams go through the same lighting below (one place in the program)
        let beams = kind == T_BEAMS;
        if (!beams && !h.found) {
            if (tk.env != NONE) {
                acc += tk.m * env_color(tk.env, ray.d);
            } else {
                let c = sky_color(ray.o + cp, ray.d);
                if (tk.medium != NONE) {
                    let af = medium_affine(tk.medium, 1e9);
                    acc += tk.m * (c * af[0] + af[1]);
                } else {
                    acc += tk.m * c;
                }
            }
            first = false;
            continue;
        }
        if (first && !beams) {
            id = (du(ob(h.obj) + O_SCENE_IDX) % 254u) + 1u;
            first = false;
        }
        // what lies between the ray's start and distance t: (multiply, add)
        var at_t = h.t;
        if (vs.x < vs.y) { at_t = vs.x + (inner_t - vs.x) * 0.5; }
        var am = vec3f(1.0);
        var aa = vec3f(0.0);
        if (tk.medium != NONE) {
            let af = medium_affine(tk.medium, at_t);
            am = af[0];
            aa = af[1];
        } else {
            let o_abs = ray.o + cp;
            for (var k = 0; k < 2; k++) {
                let r_ = apply_atmosphere(vec3f(f32(k)), o_abs, ray.d, at_t);
                if (k == 0) { aa = r_; } else { am = r_ - aa; }
            }
        }
        if (HAS_VOLUMES && vs.x < vs.y) {
            // a soft mass: step through it gathering light, then carry on behind it
            let k = h.obj;
            let r = ob(k);
            let v = obj_vol(k);
            let okind = du(r + O_KIND);
            let pos = dv(r + O_POS);
            let mat = du(r + O_MAT);
            let start = vs.x;
            let len = inner_t - start;
            let kk = length(dm(r + O_INV, ray.d));
            let steps = u32(clamp(ceil(len * kk / (max(df(v + V_SCALE), 0.01) * 0.3)), 6.0, 48.0));
            let dt = len / f32(steps);
            let jit = rnd();
            var trans = 1.0;
            var gathered = vec3f(0.0);
            let glow = dv(mat + M_GLOW);
            let amb = dv(S_AMBIENT) * dv(mat + M_AMB) * max(df(mat + M_AMBIENT), 0.6);
            for (var i = 0u; i < steps; i++) {
                let p = ray.o + ray.d * (start + (f32(i) + jit) * dt);
                let dh = vol_sample(v, okind, dm(r + O_INV, p - pos));
                if (dh.x <= 1e-9) { continue; }
                let alpha = 1.0 - exp(-dh.x * dt * kk);
                let light = amb + volume_light(k, p, du(v + V_SELF) != 0u) * df(mat + M_DIFFUSE);
                var here = dv(mat + M_DIFF) * light + glow;
                if (du(v + V_FIRE) != 0u) { here += fire_color(dh.y) * df(v + V_FIRE_STR); }
                gathered += here * (trans * alpha);
                trans *= 1.0 - alpha;
                if (trans < 0.01) { trans = 0.0; break; }
            }
            // seen: the haze between camera and mass applies to the gathered light
            let vc = tk.m * (am * gathered + aa * (1.0 - trans));
            if (finite3(vc)) { acc += vc; }
            if (trans > 0.0 && sp < STACK) {
                let resume = max(inner_t - RAY_EPS * 0.5, start);
                stack[sp] = task(ray.o, ray.d, resume, depth, tk.w * trans, tk.m * trans, tk.medium, tk.env, k, T_RAY, band);
                sp++;
            }
            continue;
        }
        var s = surface_none();
        let view = -ray.d;
        let outward = h.n;
        var ng = outward;
        if (!beams) {
            s = surface(h);
            if (dot(outward, view) < 0.0) { ng = -outward; }
            if (dot(s.normal, ng) < 0.0) { s.normal = -s.normal; }
        }
        let n = s.normal;
        var reflect_amt = s.reflection;
        if (s.fresnel && s.reflection > 0.0) {
            let c = clamp(abs(dot(view, n)), 0.0, 1.0);
            reflect_amt = s.reflection + (1.0 - s.reflection) * powi5(1.0 - c);
        }
        var tend = INF;
        if (beams && h.found) { tend = h.t; }
        var direct = lighting(beams, h, s, view, ng, ray, tend, tk.env);
        if (beams) {
            if (tk.env + BEAM_CHUNK < BEAM_STEPS && sp < STACK) {
                stack[sp] = task(tk.o, tk.d, tk.tmin, 0u, vec3f(1.0), vec3f(1.0), NONE, tk.env + BEAM_CHUNK, SKIP_VOLUMES, T_BEAMS, BAND_NONE);
                sp++;
            }
            if (finite3(direct)) { acc += direct; }
            continue;
        }
        if (HAS_PHOTONS && du(H_PHOTONS) != NONE && s.diffuse > 0.0) {
            direct += irradiance(h.p + cp, ng) * s.diff_rgb * s.diffuse;
        }
        var local = direct + s.emission;
        if (s.fresnel) { local = direct * (1.0 - reflect_amt) + s.emission; }
        let lc = tk.m * (am * local + aa);
        if (finite3(lc)) { acc += lc; }
        let e = eps_at(h.p);
        let m = material_of(h);
        // reflection
        if (reflect_amt > 0.0 && depth < max_depth) {
            let w = tk.w * reflect_amt;
            if ((w.x + w.y + w.z) / 3.0 > MIN_WEIGHT && sp < STACK) {
                var rd = reflect(ray.d, n);
                if (dot(rd, ng) < 0.0) { rd = reflect(ray.d, ng); }
                var tint = vec3f(1.0);
                if (s.metallic > 0.0) { tint = mix(vec3f(1.0), s.diff_rgb, s.metallic); }
                let maps = du(m + M_MAPS);
                var env = NONE;
                if (slot_on(maps, SLOT_ENV)) { env = slot_at(maps, SLOT_ENV); }
                stack[sp] = task(h.p, normalize(rd), e, depth + 1u, w * tint, tk.m * am * tint * reflect_amt, tk.medium, env, NONE, T_RAY, band);
                sp++;
            }
        }
        // transmission and refraction
        if (s.transparency > 0.0 && depth < max_depth) {
            let w = tk.w * s.trans_rgb * s.transparency;
            if ((w.x + w.y + w.z) / 3.0 > MIN_WEIGHT && sp < STACK) {
                let okind = du(ob(h.obj) + O_KIND);
                let entering = dot(ray.d, outward) < 0.0;
                let closed = okind != K_DISC && okind != K_SQUARE;
                var n_cur = 1.0;
                if (tk.medium != NONE) {
                    let mm = du(ob(tk.medium) + O_MAT);
                    n_cur = band_ior(df(mm + M_IOR), df(mm + M_DISP), band);
                }
                let disp = df(m + M_DISP);
                let mult = tk.m * am * s.trans_rgb * s.transparency;
                if (HAS_DISPERSION && band == BAND_NONE && closed && entering && disp > 0.0 && s.ior > 1.0) {
                    // white light splits: each band bends by its own amount
                    let g = task(h.p, ray.d, n_cur, depth + 1u, w, mult, h.obj, oct_pack(n), pack2x16float(vec2f(s.ior, disp)), T_BANDS, 0u);
                    stack[sp] = g;
                    sp++;
                } else {
                    var n_next = n_cur;
                    var next_medium = tk.medium;
                    if (closed) {
                        if (entering) { n_next = band_ior(s.ior, disp, band); next_medium = h.obj; }
                        else { n_next = 1.0; next_medium = NONE; }
                    }
                    let dir = refract_dir(ray.d, n, n_cur / n_next);
                    stack[sp] = task(h.p, normalize(dir), e, depth + 1u, w, mult, next_medium, NONE, NONE, T_RAY, band);
                    sp++;
                }
            }
        }
    }
}

fn surface_none() -> Surf {
    return Surf(vec3f(0.0), vec3f(0.0), vec3f(0.0), vec3f(0.0), 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, vec3f(0.0, 1.0, 0.0), false, vec3f(0.0), false);
}

// ---------------------------------------------------------------- camera (camera.rs)

fn camera_ray(u: f32, v: f32, aspect: f32, lens: vec2f, use_lens: bool) -> Ray {
    let right = dv(H_CAM_RIGHT);
    let up = dv(H_CAM_UP);
    let fwd = dv(H_CAM_FWD);
    let su = u / df(H_ZOOM) - df(H_PAN);
    let sv = v / df(H_ZOOM + 1u) - df(H_PAN + 1u);
    let proj = du(H_CAM_PROJ);
    let fov = df(H_CAM_FOV);
    var pin = Ray(vec3f(0.0), fwd);
    if (proj == 0u) {
        let half = tan(radians(clamp(fov, 1.0, 179.0)) * 0.5) * 2.0;
        pin = Ray(vec3f(0.0), normalize(fwd + right * (su * half) + up * (sv * half / aspect)));
    } else if (proj == 1u) {
        let x = su;
        let y = sv / aspect;
        let r = length(vec2f(x, y));
        let theta = min(r * radians(clamp(fov, 1.0, 360.0)), PI);
        var d = fwd;
        if (r >= 1e-12) { d = fwd * cos(theta) + (right * (x / r) + up * (y / r)) * sin(theta); }
        pin = Ray(vec3f(0.0), normalize(d));
    } else if (proj == 2u) {
        let w = df(H_ORTHO_W);
        return Ray(right * (su * w) + up * (sv * w / aspect), fwd);
    } else {
        let a = TAU * su;
        let e = PI * sv;
        let l = vec3f(sin(a) * cos(e), sin(e), cos(a) * cos(e));
        return Ray(vec3f(0.0), normalize(right * l.x + up * l.y + fwd * l.z));
    }
    if (!use_lens || du(H_DOF) == 0u) { return pin; }
    var along = df(H_FOCUS);
    if (proj == 0u) { along = df(H_FOCUS) / max(dot(pin.d, fwd), 1e-6); }
    let focus = pin.o + pin.d * max(along, 1e-6);
    let sx = 2.0 * lens.x - 1.0;
    let sy = 2.0 * lens.y - 1.0;
    var rad = 0.0;
    var ang = 0.0;
    if (sx == 0.0 && sy == 0.0) {
    } else if (abs(sx) > abs(sy)) {
        rad = sx;
        ang = PI * 0.25 * (sy / sx);
    } else {
        rad = sy;
        ang = PI * 0.5 - PI * 0.25 * (sx / sy);
    }
    let origin = (right * cos(ang) + up * sin(ang)) * (rad * df(H_APERTURE));
    return Ray(origin, normalize(focus - origin));
}

// one sample of a pixel at (px, py), averaging lens_k x lens_k rays with depth of field
// one camera ray through (px, py), from point `lens` of the lens with depth of field
// the camera ray through (px, py), from point `lens` of the lens with depth of field
fn pixel_ray(px: f32, py: f32, lens: vec2f) -> Ray {
    let w = f32(P.width);
    let h = f32(P.height);
    return camera_ray(px / w - 0.5, -(py / h - 0.5), w / h, lens, du(H_DOF) != 0u);
}

fn sample_offset(i: u32) -> vec2f {
    switch P.kind {
        case 1u: {
            switch i % 6u {
                case 0u: { return vec2f(1.0 / 3.0, 0.25); }
                case 1u: { return vec2f(2.0 / 3.0, 0.25); }
                case 2u: { return vec2f(0.25, 0.5); }
                case 3u: { return vec2f(0.75, 0.5); }
                case 4u: { return vec2f(1.0 / 3.0, 0.75); }
                default: { return vec2f(2.0 / 3.0, 0.75); }
            }
        }
        case 2u: {
            let c = 1.0 / f32(P.grid);
            return vec2f((f32(i % P.grid) + 0.5) * c, (f32(i / P.grid) + 0.5) * c);
        }
        case 3u: {
            let c = 1.0 / f32(P.grid);
            return vec2f((f32(i % P.grid) + rnd()) * c, (f32(i / P.grid) + rnd()) * c);
        }
        default: { return vec2f(0.0); }
    }
}

fn aa_offset(i: u32) -> vec2f {
    switch i {
        case 0u: { return vec2f(0.5, 0.0); }
        case 1u: { return vec2f(0.25, 0.25); }
        case 2u: { return vec2f(0.75, 0.25); }
        case 3u: { return vec2f(0.0, 0.5); }
        case 4u: { return vec2f(0.5, 0.5); }
        case 5u: { return vec2f(0.25, 0.75); }
        default: { return vec2f(0.75, 0.75); }
    }
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= P.count) { return; }
    if (P.phase == 1u) {
        // carry on with a ray from the last dispatch (finished ones have nothing left)
        if (STATE[i * STATE_STRIDE] == 0u) { return; }
        load_state(i);
    } else {
        let item = P.start + i;
        // each item is one camera ray: the pixel is item / per, and which of its rays item % per.
        // Main pass: a pixel of the region (every `step`th), a sample and a point of the lens;
        // anti-aliasing: one of seven more rays through an edge pixel
        let pix = item / P.per;
        let sub = item % P.per;
        var x = 0u;
        var y = 0u;
        var off = vec2f(0.0);
        var lens = vec2f(0.5);
        rng = pcg(item * 2654435761u + P.seed * 26699u + P.mode * 7919u) | 1u;
        if (P.mode == 0u) {
            x = P.x0 + (pix % P.rw) * P.step;
            y = P.y0 + (pix / P.rw) * P.step;
            var k = max(P.lens_k, 1u);
            if (du(H_DOF) == 0u) { k = 1u; }
            let s = sub / (k * k);
            let j = sub % (k * k);
            if (!(P.samples == 1u && P.kind == 0u)) { off = sample_offset(s); }
            lens = vec2f((f32(j % k) + rnd()) / f32(k), (f32(j / k) + rnd()) / f32(k));
        } else {
            let xy = ITEMS[pix];
            x = xy & 0xFFFFu;
            y = xy >> 16u;
            off = aa_offset(sub);
            lens = vec2f(rnd(), rnd());
        }
        begin_ray(pixel_ray(f32(x) + off.x, f32(y) + off.y, lens));
    }
    run_tasks(BUDGET);
    if (sp > 0u) {
        save_state(i);
        atomicAdd(&REMAIN, 1u);
    } else {
        STATE[i * STATE_STRIDE] = 0u;
        OUT[i] = vec4f(clamp(acc, vec3f(0.0), vec3f(1.0)), f32(id));
    }
}
