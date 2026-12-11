//#include common
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var t_cur: texture_2d<f32>;
@group(0) @binding(2) var t_hist: texture_2d<f32>;
@group(0) @binding(3) var t_depth: texture_depth_2d;
@group(0) @binding(4) var s_lin: sampler;
@group(0) @binding(5) var o: texture_storage_2d<rgba16float, write>;

// Bright samples are compressed so one bulb does not outvote its neighbours.
fn enc(c: vec3f) -> vec3f { let d = c / (1.0 + lum(c) * 0.6); return vec3f(dot(d, vec3f(0.25, 0.5, 0.25)), dot(d, vec3f(0.5, 0.0, -0.5)), dot(d, vec3f(-0.25, 0.5, -0.25))); }
fn dec(y: vec3f) -> vec3f { let c = vec3f(y.x + y.y - y.z, y.x + y.z, y.x - y.y - y.z); return max(c / max(1.0 - lum(c) * 0.6, 0.002), vec3f(0.0)); }

fn history(uv: vec2f) -> vec3f { // 5-tap Catmull-Rom
    let p = uv * g.res.xy; let c = floor(p - 0.5) + 0.5; let f = p - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f)); let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2; let t0 = (c - 1.0) * g.res.zw; let t3 = (c + 2.0) * g.res.zw; let t12 = (c + w2 / w12) * g.res.zw;
    var r = vec4f(0.0);
    r += vec4f(enc(textureSampleLevel(t_hist, s_lin, vec2f(t12.x, t0.y), 0.0).rgb), 1.0) * w12.x * w0.y;
    r += vec4f(enc(textureSampleLevel(t_hist, s_lin, vec2f(t0.x, t12.y), 0.0).rgb), 1.0) * w0.x * w12.y;
    r += vec4f(enc(textureSampleLevel(t_hist, s_lin, t12, 0.0).rgb), 1.0) * w12.x * w12.y;
    r += vec4f(enc(textureSampleLevel(t_hist, s_lin, vec2f(t3.x, t12.y), 0.0).rgb), 1.0) * w3.x * w12.y;
    r += vec4f(enc(textureSampleLevel(t_hist, s_lin, vec2f(t12.x, t3.y), 0.0).rgb), 1.0) * w12.x * w3.y;
    return r.rgb / r.w;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let px = vec2i(id.xy); let sz = vec2i(g.res.xy); if (any(px >= sz)) { return; }
    var m1 = vec3f(0.0); var m2 = vec3f(0.0); var cur = vec3f(0.0); var wt = 0.0;
    var near = vec3f(0.0); // nearest depth in the neighbourhood decides the motion
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
        let q = clamp(px + vec2i(x, y), vec2i(0), sz - 1);
        let c = enc(textureLoad(t_cur, q, 0).rgb);
        m1 += c; m2 += c * c;
        let d = textureLoad(t_depth, q, 0); if (d > near.z) { near = vec3f(f32(x), f32(y), d); }
        // Resolve the jittered samples with a narrow Gaussian around the pixel.
        let o2 = vec2f(f32(x), f32(y)) - vec2f(g.jitter.x, -g.jitter.y) * 0.5 * g.res.xy;
        let w = exp(-2.1 * dot(o2, o2)); cur += c * w; wt += w;
    } }
    cur /= wt; m1 /= 9.0; let sd = sqrt(max(m2 / 9.0 - m1 * m1, vec3f(0.0)));
    let uvn = (vec2f(px) + 0.5 + near.xy) * g.res.zw; let uv = (vec2f(px) + 0.5) * g.res.zw;
    let ndc = vec2f(uvn.x * 2.0 - 1.0, 1.0 - uvn.y * 2.0) - g.jitter.xy;
    let z = g.fwd.w / max(near.z, 1e-5);
    let wp = g.cam.xyz + (g.fwd.xyz + g.right.xyz * ndc.x * g.right.w + g.up.xyz * ndc.y * g.up.w) * z;
    let cn = g.vp_nj * vec4f(wp, 1.0); let cp = g.prev_vp * vec4f(wp, 1.0);
    let mv = (cp.xy / cp.w - cn.xy / cn.w) * vec2f(0.5, -0.5);
    let huv = uv + mv;
    if (any(huv < vec2f(0.0)) || any(huv > vec2f(1.0)) || g.counts.z < 2u) { textureStore(o, px, vec4f(dec(cur), 1.0)); return; }
    let h = history(huv);
    let spd = length(mv * g.res.xy);
    let k = mix(1.6, 1.0, sat(spd * 0.5));
    let e = sd * k + 0.0006;
    let dl = h - m1; let u = abs(dl) / e; let mu = max(u.x, max(u.y, u.z));
    let hc = select(h, m1 + dl / mu, mu > 1.0);
    let a = mix(0.07, 0.14, sat(spd * 0.3));
    textureStore(o, px, vec4f(dec(mix(hc, cur, a)), 1.0));
}
