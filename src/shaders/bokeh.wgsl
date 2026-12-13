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
    let l = length(v.q); let aa = max(1.6 / v.zr.y, 0.3);
    var a = 1.0 - smoothstep(1.0 - aa, 1.0, l);
    // The barrel clips discs towards the frame edge into cat's eyes.
    let l2 = length(v.q + vec2f(v.zr.z, v.zr.w) * 0.42); a *= 1.0 - smoothstep(1.18 - aa, 1.18, l2);
    let d = g.fwd.w / max(textureLoad(t_depth, vec2i(v.pos.xy), 0), 1e-7);
    // Things in front that are themselves sharp cut into the disc.
    if (d < v.zr.x - 0.05) { let rr = abs(g.post.z * g.res.y * (d - g.post.y) / d); a *= sat(rr / v.zr.y); }
    // Discs from a real lens are a little brighter towards the rim and have a
    // soft, slightly warm-fringed edge rather than a cut one.
    let rim = 0.86 + 0.2 * smoothstep(0.3, 0.92, l);
    let fringe = mix(vec3f(1.0), vec3f(1.06, 1.0, 0.9), smoothstep(0.7, 1.0, l));
    return vec4f(v.col * fringe * a * rim, 0.0);
}

// ---------------------------------------------------------------- glow
// Each lit bulb, when in focus, spreads into a halo: a tight hot core where the
// glass is blown out, and a wide, coloured skirt where light scatters through
// the air, the needles and the lens. Neighbouring halos overlap and merge.
struct GO { @builtin(position) pos: vec4f, @location(0) q: vec2f, @location(1) @interpolate(flat) col: vec3f, @location(2) @interpolate(flat) k: vec4f }
@vertex fn glow_vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> GO {
    var o: GO; o.pos = vec4f(0.0, 0.0, -1.0, 1.0);
    let s = slots[i]; let c = g.vp_nj * vec4f(s.pos.xyz, 1.0); let z = c.w;
    // Ornament glows (power below 1) are lit glass, not light sources.
    if (z < 0.1 || lum(s.col.rgb) <= 0.002 || s.col.w < 0.9) { return o; }
    let blur = abs(g.post.z * g.res.y * (z - g.post.y) / z);
    let sharp = 1.0 - smoothstep(2.0, 6.0, blur);
    if (sharp <= 0.0) { return o; }
    let ndc = c.xy / z; let px = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * g.res.xy;
    let br = max(s.pos.w * 0.82 / (z * g.up.w) * g.res.y * 0.5, 0.35); // bulb radius in pixels
    // How much of the bulb is not hidden behind needles: sample a disc a little
    // wider than the glass, since light leaks round the edges of what covers it.
    var vis = 0.0;
    for (var k = 0; k < 12; k++) {
        let a = f32(k) * 2.4; let q = px + vec2f(cos(a), sin(a)) * (br * 1.6 + 1.0) * sqrt((f32(k) + 0.5) / 12.0);
        if (any(q < vec2f(0.0)) || any(q >= g.res.xy)) { continue; }
        let d = g.fwd.w / max(textureLoad(t_depth, vec2i(q), 0), 1e-7);
        vis += select(0.0, 1.0, d > z - s.pos.w * 2.2 - 0.01) / 12.0;
    }
    let r = clamp(br * 11.0, 0.016 * g.res.y, 0.08 * g.res.y);
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u)) * 2.0 - 1.0;
    o.pos = vec4f(ndc + corner * r * g.res.zw * 2.0, 0.5, 1.0);
    o.q = corner;
    // Same energy for near and far bulbs: smaller halos are brighter.
    let fill = min(1.0, pow(br * 11.0 / r, 2.0));
    o.col = s.col.rgb * min(s.col.w, 3.0) * sharp * (0.55 + 0.45 * fill);
    // Depth of the glass, and how much of it shows.
    o.k = vec4f(r / br, fill, z - s.pos.w * 2.2 - 0.01, vis);
    return o;
}
@fragment fn glow_fs(v: GO) -> @location(0) vec4f {
    let l = length(v.q); if (l >= 1.0) { discard; }
    let x = l * v.k.x; // distance in bulb radii
    let edge = (1.0 - l) * (1.0 - l);
    // Hot core just beyond the glass, washing towards white.
    let core = exp(-x * x * 1.1) * 0.9;
    // Long, soft skirt in the bulb's own colour.
    let skirt = exp(-x * 0.7) * 0.26 * edge + exp(-l * 3.0) * 0.05 * (1.0 - l);
    // Whatever stands in front of the bulb hides its core; a buried bulb
    // still lights the needles round it, so some of the skirt leaks past.
    let d = g.fwd.w / max(textureLoad(t_depth, vec2i(v.pos.xy), 0), 1e-7);
    let front = select(1.0, 0.0, d < v.k.z);
    let c = v.col * (core * front * v.k.w + skirt * (0.15 + 0.85 * v.k.w) * mix(0.55, 1.0, front)) + vec3f(lum(v.col)) * core * 0.35 * front * v.k.w;
    return vec4f(c, 0.0);
}
