//#include common
// The world without glasses: a myopic eye with astigmatism. Each meridian of
// the eye focuses at a different distance, so blur is an ellipse whose shape
// changes with depth, and point lights smear into streaks with a faint ghost.
// Anything seen through a lens of the glasses stays sharp.

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var t_color: texture_2d<f32>;
@group(0) @binding(2) var t_depth: texture_depth_2d;
@group(0) @binding(3) var t_emit: texture_2d<f32>;
@group(0) @binding(4) var<storage, read> ev: vec4f;
@group(0) @binding(5) var s_lin: sampler;
@group(0) @binding(6) var o: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var<storage, read> slots: array<Slot>;

const PUPIL = 0.0042; // radius in metres, dilated by the dim room

// Blur radii along the eye's two principal meridians, in pixels.
fn blur(z: f32) -> vec2f {
    let mean = (g.eye.x + g.eye.y) * 0.5;
    // The eye can add power for near things but cannot take it away.
    let accommodate = clamp(ev.y - mean, 0.0, 2.5);
    let v = 1.0 / max(z, 0.05);
    let err = abs(vec2f(v - g.eye.x - accommodate, v - g.eye.y - accommodate));
    let per_pixel = 2.0 * g.up.w * g.res.w;
    return min(err * PUPIL / per_pixel, vec2f(0.035 * g.res.y)) * g.eye.w + 0.2;
}

fn meridian() -> mat2x2f {
    let a = g.eye.z; return mat2x2f(cos(a), sin(a), -sin(a), cos(a));
}

// 1 where the view passes through one of the lenses, for either eye.
fn through_lens(d: vec3f) -> f32 {
    if (g.lens_n.w <= 0.0) { return 0.0; }
    let n = g.lens_n.xyz; let r = g.lens_r.xyz; let u = normalize(cross(n, r));
    var best = 0.0;
    for (var k = 0; k < 2; k++) {
        let c = select(g.lens0, g.lens1, k == 1);
        let eye_pos = g.cam.xyz + g.right.xyz * select(-0.032, 0.032, k == 1);
        let dn = dot(d, n); if (abs(dn) < 1e-4) { continue; }
        let t = dot(c.xyz - eye_pos, n) / dn; if (t <= 0.0) { continue; }
        let q = eye_pos + d * t - c.xyz;
        let e = length(vec2f(dot(q, r) / c.w, dot(q, u) / g.lens_n.w));
        best = max(best, 1.0 - smoothstep(0.93, 1.02, e));
    }
    return best;
}

fn view_dir(px: vec2f) -> vec3f {
    let ndc = vec2f(px.x * g.res.z * 2.0 - 1.0, 1.0 - px.y * g.res.w * 2.0) - g.jitter.xy;
    return normalize(g.fwd.xyz + g.right.xyz * ndc.x * g.right.w + g.up.xyz * ndc.y * g.up.w);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if (any(vec2f(id.xy) >= g.res.xy)) { return; }
    let px = vec2f(id.xy) + 0.5;
    let sharp = textureLoad(t_color, id.xy, 0).rgb;
    let k = 1.0 - through_lens(view_dir(px));
    if (k <= 0.001) { textureStore(o, id.xy, vec4f(sharp, 1.0)); return; }
    let z = g.fwd.w / max(textureLoad(t_depth, id.xy, 0), 1e-7);
    let r = blur(z) * k;
    if (max(r.x, r.y) < 0.6) { textureStore(o, id.xy, vec4f(sharp, 1.0)); return; }
    let m = meridian();
    seed_rng(id.xy, g.counts.z); let spin = rnd() * TAU;
    var acc = vec3f(0.0); var w = 0.0;
    let n = 44;
    for (var i = 0; i < n; i++) {
        let f = (f32(i) + 0.5) / f32(n); let a = f32(i) * 2.399963 + spin;
        let u = vec2f(cos(a), sin(a)) * sqrt(f);
        let q = px + m * (u * r);
        let uv = q * g.res.zw;
        var c = textureSampleLevel(t_color, s_lin, uv, 0.0).rgb;
        // Bright points become sprites; here they keep only their haze.
        let cls = i32(textureLoad(t_emit, vec2i(clamp(q, vec2f(0.0), g.res.xy - 1.0)), 0).w) - 1;
        if (cls == CL_BULB || cls == CL_FLAME) { c *= min(1.0, 1.2 / max(lum(c), 0.01)); }
        // Nearer, sharper things are not smeared by what lies behind them.
        let qz = g.fwd.w / max(textureLoad(t_depth, vec2i(clamp(q, vec2f(0.0), g.res.xy - 1.0)), 0), 1e-7);
        let wt = select(1.0, 0.25, qz > z * 1.6);
        acc += c * wt; w += wt;
    }
    textureStore(o, id.xy, vec4f(mix(sharp, acc / w, smoothstep(0.6, 1.6, max(r.x, r.y))), 1.0));
}

struct VO { @builtin(position) pos: vec4f, @location(0) q: vec2f, @location(1) @interpolate(flat) col: vec3f, @location(2) @interpolate(flat) r: vec4f }

@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> VO {
    var out: VO; out.pos = vec4f(0.0, 0.0, -1.0, 1.0);
    let s = slots[i];
    if (g.eye.w <= 0.0 || s.col.w < 0.9 || lum(s.col.rgb) <= 0.0) { return out; }
    let c = g.vp_nj * vec4f(s.pos.xyz, 1.0); let z = c.w; if (z < 0.08) { return out; }
    let ndc = c.xy / z; let px = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * g.res.xy;
    let k = 1.0 - through_lens(normalize(s.pos.xyz - g.cam.xyz));
    let r = blur(z) * k;
    if (max(r.x, r.y) < 1.5) { return out; }
    let br = s.pos.w * 0.82 / (z * g.up.w) * g.res.y * 0.5;
    var vis = 0.0;
    for (var t = 0; t < 7; t++) {
        let a = f32(t) * 2.4; let q = px + vec2f(cos(a), sin(a)) * br * sqrt(f32(t) / 7.0) * 0.8;
        if (any(q < vec2f(0.0)) || any(q >= g.res.xy)) { continue; }
        let d = g.fwd.w / max(textureLoad(t_depth, vec2i(q), 0), 1e-7);
        vis += select(0.0, 1.0, d > z - 0.03) / 7.0;
    }
    if (vis <= 0.0) { return out; }
    let rr = r + br * 0.8;
    // Room for the streak along the blurrier meridian.
    let ext = vec2f(rr.x * 1.25, rr.y * 1.25) + vec2f(select(0.0, rr.x * 2.2, rr.x > rr.y), select(0.0, rr.y * 2.2, rr.y >= rr.x));
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u)) * 2.0 - 1.0;
    let off = meridian() * (corner * ext);
    out.pos = vec4f(ndc + off * vec2f(2.0 * g.res.z, -2.0 * g.res.w), 0.5, 1.0);
    out.q = corner * ext;
    // Same light as the bulb itself, spread over the blur ellipse.
    let energy = br * br * PI / (PI * rr.x * rr.y);
    let glow = select(5.5, 15.0, s.col.w > 2.0);
    out.col = s.col.rgb * glow * vis * min(energy, 1.0) * smoothstep(1.5, 4.0, max(r.x, r.y));
    out.r = vec4f(rr, z, 0.0);
    return out;
}

@fragment fn fs(v: VO) -> @location(0) vec4f {
    let r = v.r.xy; let p = v.q;
    let e = length(p / r);
    let core = 1.0 - smoothstep(0.85, 1.0, e);
    // Ghost image: astigmatic eyes often see a second, fainter copy.
    let ghost = (1.0 - smoothstep(0.8, 1.0, length((p - vec2f(r.x, r.y) * vec2f(0.55, -0.35)) / r))) * 0.35;
    // Streak along the long axis, fading with distance; a whisper across.
    let long = select(vec2f(p.y, p.x), p, r.x > r.y); let short_r = min(r.x, r.y); let long_r = max(r.x, r.y);
    let streak = exp(-abs(long.y) / (0.7 + short_r * 0.18)) * exp(-abs(long.x) / (long_r * 1.1)) * 0.55;
    let rays = exp(-abs(long.x) / 1.2) * exp(-abs(long.y) / (long_r * 0.9)) * 0.12;
    let rim = 0.85 + 0.3 * smoothstep(0.5, 0.95, e);
    return vec4f(v.col * (core * rim + ghost + streak + rays), 0.0);
}
