//#include common
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> slots: array<Slot>;
@group(0) @binding(2) var t_depth: texture_depth_2d;

struct VO { @builtin(position) pos: vec4f, @location(0) q: vec2f, @location(1) @interpolate(flat) col: vec3f, @location(2) @interpolate(flat) zr: vec4f }
@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> VO {
    var o: VO; o.pos = vec4f(0.0, 0.0, -1.0, 1.0);
    let s = slots[i]; let c = g.vp_nj * vec4f(s.pos.xyz, 1.0); let z = c.w; if (z < 0.1 || lum(s.col.rgb) <= 0.0 || s.col.w < 0.9) { return o; }
    let m = 0.040 * g.res.y; let blur = min(abs(g.post.z * g.res.y * (z - g.post.y) / z), m);
    if (blur < 2.0) { return o; }
    let ndc = c.xy / z; let px = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * g.res.xy;
    let br = s.pos.w * 0.82 / (z * g.up.w) * g.res.y * 0.5; // bulb radius in pixels
    let r = length(vec2f(blur, br * 0.8));
    var vis = 0.0;
    for (var k = 0; k < 9; k++) {
        let a = f32(k) * 2.4; let q = px + vec2f(cos(a), sin(a)) * br * sqrt(f32(k) / 9.0) * 0.8;
        if (any(q < vec2f(0.0)) || any(q >= g.res.xy)) { continue; }
        let d = g.fwd.w / max(textureLoad(t_depth, vec2i(q), 0), 1e-7);
        vis += select(0.0, 1.0, d > z - 0.022) / 9.0;
    }
    if (vis <= 0.0) { return o; }
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u)) * 2.0 - 1.0;
    o.pos = vec4f((ndc + corner * r * vec2f(g.res.z, g.res.w) * 2.0) * 1.0, 0.5, 1.0);
    o.q = corner; let area = br * br * 1.5 / (r * r);
    o.col = s.col.rgb * 12.0 * vis * min(area, 1.0) * smoothstep(2.0, 5.0, blur);
    o.zr = vec4f(z, r, ndc);
    return o;
}
@fragment fn fs(v: VO) -> @location(0) vec4f {
    // Edge falloff scales with the disc, so large discs fade out instead of cutting off.
    let l = length(v.q); let aa = max(1.4 / v.zr.y, 0.22);
    var a = 1.0 - smoothstep(1.0 - aa, 1.0, l);
    // The barrel clips discs towards the frame edge into cat's eyes.
    let l2 = length(v.q + vec2f(v.zr.z, v.zr.w) * 0.42); a *= 1.0 - smoothstep(1.18 - aa, 1.18, l2);
    let d = g.fwd.w / max(textureLoad(t_depth, vec2i(v.pos.xy), 0), 1e-7);
    // Things in front that are themselves sharp cut into the disc.
    if (d < v.zr.x - 0.05) { let rr = abs(g.post.z * g.res.y * (d - g.post.y) / d); a *= sat(rr / v.zr.y); }
    let rim = 0.9 + 0.16 * smoothstep(0.45, 0.85, l);
    return vec4f(v.col * a * rim, 0.0);
}
