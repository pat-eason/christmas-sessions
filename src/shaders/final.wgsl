//#include common
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var t_color: texture_2d<f32>;
@group(0) @binding(2) var t_bloom: texture_2d<f32>;
@group(0) @binding(3) var s_lin: sampler;
@group(0) @binding(4) var<storage, read> ev: vec4f;

struct VO { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> VO {
    let p = vec2f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return VO(vec4f(p, 0.0, 1.0), vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5));
}
fn agx(v0: vec3f) -> vec3f { // Troy Sobotka's AgX, polynomial fit by Benjamin Wrensch
    let m = mat3x3f(0.842479062253094, 0.0423282422610123, 0.0423756549057051, 0.0784335999999992, 0.878468636469772, 0.0784336, 0.0792237451477643, 0.0791661274605434, 0.879142973793104);
    var v = clamp((log2(max(m * v0, vec3f(1e-10))) + 12.47393) / 16.5, vec3f(0.0), vec3f(1.0));
    let x2 = v * v; let x4 = x2 * x2;
    v = 15.5 * x4 * x2 - 40.14 * x4 * v + 31.96 * x4 - 6.868 * x2 * v + 0.4298 * x2 + 0.1191 * v - 0.00232;
    // Grade: a little richer and more contrasty than neutral.
    v = pow(max(v, vec3f(0.0)), vec3f(1.38)); let l = lum(v); v = l + (v - l) * 1.36;
    let im = mat3x3f(1.19687900512017, -0.0528968517574562, -0.0529716355144438, -0.0980208811401368, 1.15190312990417, -0.0980434501171241, -0.0990297440797205, -0.0989611768448433, 1.15107367264116);
    return clamp(im * v, vec3f(0.0), vec3f(1.0));
}
@fragment fn fs(v: VO) -> @location(0) vec4f {
    let t = g.res.zw; let q = v.uv - 0.5; let r2 = dot(q, q);
    // A trace of lateral colour in the corners, as real lenses have.
    let ca = q * r2 * 0.0035 * g.misc.z;
    var c = textureSampleLevel(t_color, s_lin, v.uv, 0.0).rgb;
    c.r = textureSampleLevel(t_color, s_lin, v.uv + ca, 0.0).r; c.b = textureSampleLevel(t_color, s_lin, v.uv - ca, 0.0).b;
    // Contrast-limited sharpening to undo the softness of temporal filtering.
    let a = textureSampleLevel(t_color, s_lin, v.uv + vec2f(t.x, 0.0), 0.0).rgb; let b = textureSampleLevel(t_color, s_lin, v.uv - vec2f(t.x, 0.0), 0.0).rgb;
    let d = textureSampleLevel(t_color, s_lin, v.uv + vec2f(0.0, t.y), 0.0).rgb; let e = textureSampleLevel(t_color, s_lin, v.uv - vec2f(0.0, t.y), 0.0).rgb;
    let lo = min(c, min(min(a, b), min(d, e))); let hi = max(c, max(max(a, b), max(d, e)));
    let amt = sat(1.0 - lum(hi - lo) / (lum(hi) + 0.02)) * 0.55 + 0.12;
    c = clamp(c + (c - (a + b + d + e) * 0.25) * amt, lo * 0.9, hi * 1.1);

    // Behind a menu, the lower screen melts into the blurred bloom chain.
    let veil = g.misc.y * smoothstep(0.25, 1.0, v.uv.y + r2 * 0.6);
    let bl = textureSampleLevel(t_bloom, s_lin, v.uv, 0.0).rgb;
    // Glare: where light from something brighter spills over darker
    // surroundings, it adds; elsewhere the lens only softens a touch.
    c += max(bl - c, vec3f(0.0)) * 0.28 * (1.0 - veil);
    c = mix(c, bl, mix(0.08, 0.92, veil));
    c *= ev.x * exp2(g.post.x);
    c *= 1.0 - smoothstep(0.10, 0.75, r2 * 1.35) * g.misc.z * 0.9;
    // Meet firelight halfway, as a camera's white balance would.
    c = agx(c * vec3f(0.94, 1.0, 1.17));
    c *= 1.0 - g.misc.y * (0.12 + 0.55 * smoothstep(0.2, 1.0, v.uv.y + r2 * 0.8));
    seed_rng(vec2u(v.pos.xy), g.counts.z); let n = rnd() + rnd() - 1.0;
    c += n * (g.post.w * (0.4 + 0.6 * (1.0 - lum(c))) + 0.5 / 255.0);
    // The AgX curve is already display-encoded.
    return vec4f(c, 1.0);
}
