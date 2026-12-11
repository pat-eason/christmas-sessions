//#include common
// Depth of field: half-resolution gather, full-resolution merge, and discs
// drawn for every known light so highlights keep crisp bokeh edges.
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var t_color: texture_2d<f32>;
@group(0) @binding(2) var t_depth: texture_depth_2d;
@group(0) @binding(3) var t_half: texture_2d<f32>;
@group(0) @binding(4) var s_lin: sampler;
@group(0) @binding(5) var o: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var t_emit: texture_2d<f32>;

// Signed blur radius in full-resolution pixels; positive behind the focus.
fn coc(z: f32) -> f32 {
    let m = 0.040 * g.res.y;
    return clamp(g.post.z * g.res.y * (z - g.post.y) / max(z, 0.05), -m, m);
}

@compute @workgroup_size(8, 8)
fn prefilter(@builtin(global_invocation_id) id: vec3u) {
    if (any(vec2f(id.xy) >= ceil(g.res.xy * 0.5))) { return; }
    var c = vec3f(0.0); var w = 0.0; var cc = 0.0; var best = 1e9;
    for (var k = 0; k < 4; k++) {
        let q = min(vec2i(id.xy) * 2 + vec2i(k & 1, k >> 1), vec2i(g.res.xy) - 1);
        let z = g.fwd.w / max(textureLoad(t_depth, q, 0), 1e-7); let r = coc(z);
        var s = textureLoad(t_color, q, 0).rgb;
        let cls = i32(textureLoad(t_emit, q, 0).w) - 1;
        // Bulbs out of focus are drawn as discs instead; keep only their glow.
        if (cls == CL_BULB || cls == CL_FLAME) { s *= mix(1.0, min(1.0, 0.8 / max(lum(s), 0.01)), smoothstep(2.0, 5.0, abs(r))); }
        let wt = 1.0 / (1.0 + lum(s)); c += s * wt; w += wt;
        if (z < best) { best = z; cc = r; }
    }
    textureStore(o, id.xy, vec4f(c / w, cc));
}

@compute @workgroup_size(8, 8)
fn gather(@builtin(global_invocation_id) id: vec3u) {
    let hr = ceil(g.res.xy * 0.5); if (any(vec2f(id.xy) >= hr)) { return; }
    let uv = (vec2f(id.xy) + 0.5) / hr;
    let c0 = textureLoad(t_half, id.xy, 0); let cr = c0.a * 0.5;
    var col = c0.rgb; var tot = 1.0; var fg = max(-cr, 0.0);
    let maxr = 0.020 * g.res.y; // half-res pixels
    seed_rng(id.xy, 0u); var ang = rnd() * TAU; var rad = 0.9; let sc = max(0.75, maxr * maxr / 110.0);
    for (var i = 0; i < 64; i++) {
        if (rad > maxr) { break; }
        ang += 2.399963;
        let s = textureSampleLevel(t_half, s_lin, uv + vec2f(cos(ang), sin(ang)) * rad / hr, 0.0);
        var r = s.a * 0.5;
        // Background never bleeds over something sharper in front of it.
        if (r > cr) { r = min(r, abs(cr) * 2.0); }
        let m = smoothstep(rad - 0.75, rad + 0.75, abs(r));
        col += mix(col / tot, s.rgb, m); tot += 1.0;
        fg = max(fg, -s.a * 0.5 * m);
        rad += sc / rad;
    }
    textureStore(o, id.xy, vec4f(col / tot, max(abs(cr), fg)));
}

@compute @workgroup_size(8, 8)
fn merge(@builtin(global_invocation_id) id: vec3u) {
    if (any(vec2f(id.xy) >= g.res.xy)) { return; }
    let sharp = textureLoad(t_color, id.xy, 0).rgb;
    // A small tent hides the dither of the gather.
    let uv = (vec2f(id.xy) + 0.5) * g.res.zw; let ts = g.res.zw * 2.0;
    var b = textureSampleLevel(t_half, s_lin, uv, 0.0) * 4.0; let spread = sat(b.a * 0.125 - 0.4) * 1.3;
    for (var k = 0; k < 4; k++) {
        let o2 = vec2f(f32(k & 1), f32(k >> 1)) * 2.0 - 1.0;
        b += textureSampleLevel(t_half, s_lin, uv + o2 * ts * spread, 0.0) * 2.0;
        b += textureSampleLevel(t_half, s_lin, uv + vec2f(select(o2.x, 0.0, k > 1), select(0.0, o2.x, k > 1)) * ts * spread * 1.4, 0.0);
    }
    b /= 16.0;
    let z = g.fwd.w / max(textureLoad(t_depth, id.xy, 0), 1e-7);
    let k = smoothstep(0.6, 2.2, max(abs(coc(z)), b.a * 1.6));
    textureStore(o, id.xy, vec4f(mix(sharp, b.rgb, k), 1.0));
}
