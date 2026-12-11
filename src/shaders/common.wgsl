const PI = 3.14159265;
const TAU = 6.2831853;

struct Globals {
    vp: mat4x4f,          // jittered, infinite reversed-Z
    vp_nj: mat4x4f,       // same without jitter
    prev_vp: mat4x4f,     // last frame, without jitter
    cam: vec4f,           // position, time
    right: vec4f,         // axis, tan(half horizontal fov)
    up: vec4f,            // axis, tan(half vertical fov)
    fwd: vec4f,           // axis, near plane
    prev_cam: vec4f,
    res: vec4f,           // render size and its inverse
    jitter: vec4f,        // this frame and last, in NDC
    sun: vec4f,           // direction to sun or moon, tan(angular radius)
    sun_col: vec4f,       // irradiance, 1 when it is the moon
    zenith: vec4f,        // sky radiance, star visibility
    horizon: vec4f,       // sky radiance, cloud cover
    glow: vec4f,          // radiance around the sun, aurora strength
    ground: vec4f,        // radiance of the snowfield, snowfall
    fire: vec4f,          // centre of the flames, intensity
    fire_col: vec4f,      // colour, 1 when lit
    tree: vec4f,          // foot of the tree, exterior window glow
    post: vec4f,          // exposure bias, focus distance, aperture, grain
    misc: vec4f,          // clock hours, highlighted session slots pulse, vignette, dt
    counts: vec4u,        // lights, slots that cast light, frame
    eye: vec4f,           // diopters of the two meridians, axis, strength (0 with glasses)
    lens0: vec4f,         // centre of each lens, half width
    lens1: vec4f,
    lens_n: vec4f,        // lens normal, half height (0 when the glasses are away)
    lens_r: vec4f,        // lens right axis
    windows: array<vec4f, 9>, // per window: centre+half width, right+half height, inward+glass offset
}

struct Instance {
    m0: vec4f, m1: vec4f, m2: vec4f, // rows of the object-to-world matrix
    tint: vec4f,          // colour, brightness multiplier
    ids: vec4u,           // first index, base vertex, slot+1, flags
}
const FLAG_UNLIT = 1u;

struct Material { tint: vec4f, a: vec4f, b: vec4f }
struct Light { pos: vec4f, col: vec4f }   // position+radius, intensity
struct Slot { pos: vec4f, col: vec4f }    // position+radius, colour x level

const CL_SOLID = 0; const CL_FOLIAGE = 1; const CL_EXTERIOR = 2; const CL_BULB = 3;
const CL_ORNAMENT = 4; const CL_FABRIC = 5; const CL_EMBER = 6; const CL_FLAME = 7; const CL_SHADE = 8;

fn sat(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn lum(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn oct_enc(v: vec3f) -> vec2f {
    let n = v / (abs(v.x) + abs(v.y) + abs(v.z));
    let s = select(vec2f(-1.0), vec2f(1.0), n.xy >= vec2f(0.0));
    return select((1.0 - abs(n.yx)) * s, n.xy, n.z >= 0.0);
}
fn oct_dec(e: vec2f) -> vec3f {
    var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0); n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}
fn basis(n: vec3f) -> mat3x3f {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z); let b = n.x * n.y * a;
    return mat3x3f(vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3f(b, s + n.y * n.y * a, -n.y), n);
}
var<private> seed: u32;
fn seed_rng(p: vec2u, frame: u32) {
    var v = vec3u(p, frame) * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y; v ^= v >> vec3u(16u);
    v.x += v.y * v.z; seed = v.x;
}
fn rnd() -> f32 {
    seed = seed * 747796405u + 2891336453u;
    let w = ((seed >> ((seed >> 28u) + 4u)) ^ seed) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) / 16777216.0;
}
fn rnd2() -> vec2f { let a = rnd(); return vec2f(a, rnd()); }
fn rnd_sphere() -> vec3f {
    let z = rnd() * 2.0 - 1.0; let a = rnd() * TAU; let r = sqrt(max(0.0, 1.0 - z * z));
    return vec3f(r * cos(a), r * sin(a), z);
}
fn hash3(p: vec3f) -> f32 {
    var q = fract(p * 0.1031); q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}
fn vnoise(p: vec3f) -> f32 {
    let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3f(1., 0., 0.)), u.x), mix(hash3(i + vec3f(0., 1., 0.)), hash3(i + vec3f(1., 1., 0.)), u.x), u.y);
    let b = mix(mix(hash3(i + vec3f(0., 0., 1.)), hash3(i + vec3f(1., 0., 1.)), u.x), mix(hash3(i + vec3f(0., 1., 1.)), hash3(i + vec3f(1., 1., 1.)), u.x), u.y);
    return mix(a, b, u.z);
}
fn vfbm(p: vec3f, o: i32) -> f32 {
    var v = 0.0; var a = 0.5; var q = p;
    for (var i = 0; i < o; i++) { v += a * vnoise(q); q = q * 2.03 + 11.7; a *= 0.5; }
    return v;
}
// Equirectangular sky lookup with a square-root latitude that favours the horizon.
fn sky_uv(d: vec3f) -> vec2f {
    let e = asin(clamp(d.y, -1.0, 1.0)) / (PI * 0.5);
    return vec2f(atan2(d.z, d.x) / TAU + 0.5, 0.5 - 0.5 * sign(e) * sqrt(abs(e)));
}
fn sky_dir(uv: vec2f) -> vec3f {
    let s = (0.5 - uv.y) * 2.0; let e = sign(s) * s * s * PI * 0.5; let a = (uv.x - 0.5) * TAU;
    return vec3f(cos(a) * cos(e), sin(e), sin(a) * cos(e));
}
