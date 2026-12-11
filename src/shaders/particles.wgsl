//#include common
// Copies the resolved frame, then draws snowfall and embers over it.
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var t_color: texture_2d<f32>;
@group(0) @binding(2) var t_depth: texture_depth_2d;

@vertex fn vs_copy(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs_copy(@builtin(position) p: vec4f) -> @location(0) vec4f { return textureLoad(t_color, vec2i(p.xy), 0); }

struct VO { @builtin(position) pos: vec4f, @location(0) q: vec2f, @location(1) @interpolate(flat) col: vec4f, @location(2) @interpolate(flat) z: f32 }
fn h(i: u32, s: u32) -> f32 { var v = i * 747796405u + s * 2891336453u + 1u; v = ((v >> ((v >> 28u) + 4u)) ^ v) * 277803737u; return f32(((v >> 22u) ^ v) & 0xffffffu) / 16777216.0; }

@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> VO {
    var o: VO; o.pos = vec4f(0.0, 0.0, -1.0, 1.0);
    let t = g.cam.w;
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u)) * 2.0 - 1.0;
    var p: vec3f; var size: f32; var col: vec3f; var stretch = vec3f(0.0);
    if (i < 64u) { // embers
        if (g.fire_col.w < 0.05) { return o; }
        let life = 0.9 + 1.6 * h(i, 1u); let ph = t / life + h(i, 2u) * 9.0; let f = fract(ph); let n = u32(floor(ph)) * 64u + i;
        if (h(n, 9u) > 0.45) { return o; }
        let x = (h(n, 3u) - 0.5) * 0.44; let zc = (h(n, 4u) - 0.5) * 0.12;
        p = g.fire.xyz + vec3f(x + 0.06 * sin(f * 9.0 + h(n, 5u) * 6.0) * f, -0.08 + 0.85 * f * (0.5 + 0.5 * h(n, 6u)), zc + 0.04 * sin(f * 7.0 + f32(i)));
        size = 0.0016 * (1.0 - 0.5 * f); col = vec3f(1.0, 0.36, 0.07) * 34.0 * (1.0 - f) * g.fire_col.w;
    } else { // snow
        let amt = g.ground.w; let k = i - 64u;
        if (amt <= 0.0 || f32(k) > 26000.0 * amt) { return o; }
        let box = vec3f(19.0, 7.0, 19.0);
        let fall = mix(0.55, 1.25, amt) * (0.7 + 0.6 * h(k, 4u)); let wind = vec2f(0.28, 0.12) * mix(0.5, 3.2, amt * amt);
        var q = vec3f(h(k, 1u), h(k, 2u), h(k, 3u)) * box;
        q.y -= t * fall; let gust = 1.0 + 0.4 * sin(t * 0.31) + 0.25 * sin(t * 0.83);
        q.x += t * wind.x * gust + 0.10 * sin(t * (0.8 + h(k, 5u)) + h(k, 6u) * TAU); q.z += t * wind.y * gust + 0.10 * cos(t * (0.7 + h(k, 7u)) + h(k, 8u) * TAU);
        p = q - floor(q / box) * box - vec3f(9.5, 1.2, 9.5);
        if (abs(p.x) < 3.80 && abs(p.z) < 3.20) { return o; }
        size = mix(0.0040, 0.0105, h(k, 9u) * h(k, 10u)) * mix(0.9, 1.25, amt);
        let d = max(abs(p.x) - 3.6, abs(p.z) - 3.0);
        col = (g.zenith.rgb * 0.5 + g.horizon.rgb * 0.6 + g.ground.rgb * 0.3) * 1.75 + g.sun_col.rgb * 0.06 + vec3f(1.0, 0.52, 0.2) * g.tree.w * 0.10 * exp(-max(d, 0.0) * 0.9);
        stretch = vec3f(wind.x, -fall, wind.y) * 0.011;
    }
    let c = g.vp_nj * vec4f(p, 1.0); if (c.w < 0.05) { return o; }
    // Never thinner than a pixel; fade instead.
    let want = size / (c.w * g.up.w) ; let mn = 1.3 * g.res.w; let r = max(want, mn); let fade = min(1.0, (want * want) / (mn * mn) + 0.0);
    let c2 = g.vp_nj * vec4f(p + stretch, 1.0); let sv = (c2.xy / c2.w - c.xy / c.w) * vec2f(g.res.x * g.res.w, 1.0);
    let sl = length(sv); let ax = select(vec2f(0.0, 1.0), sv / max(sl, 1e-6), sl > 1e-5); let ay = vec2f(-ax.y, ax.x);
    let off = ax * corner.y * (r + sl * 0.5) + ay * corner.x * r;
    o.pos = vec4f(c.xy + off * vec2f(g.res.y * g.res.z, 1.0) * c.w, c.z, c.w);
    o.q = corner; o.col = vec4f(col * fade, select(0.85 * fade, 0.0, i < 64u)); o.z = c.w;
    return o;
}
@fragment fn fs(v: VO) -> @location(0) vec4f {
    let d = textureLoad(t_depth, vec2i(v.pos.xy), 0);
    if (g.fwd.w / max(d, 1e-7) < v.z) { discard; }
    let a = sat(1.0 - dot(v.q, v.q)); let k = a * a * (3.0 - 2.0 * a);
    return vec4f(v.col.rgb * k, v.col.a * k); // premultiplied
}
