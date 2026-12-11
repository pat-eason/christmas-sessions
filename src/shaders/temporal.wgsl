//#include common
// Accumulates lighting and reflections over time, reprojecting by depth.

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var t_depth: texture_depth_2d;
@group(0) @binding(2) var t_nrm: texture_2d<f32>;
@group(0) @binding(3) var p_depth: texture_depth_2d;
@group(0) @binding(4) var p_nrm: texture_2d<f32>;
@group(0) @binding(5) var t_irr: texture_2d<f32>;
@group(0) @binding(6) var t_spec: texture_2d<f32>;
@group(0) @binding(7) var p_irr: texture_2d<f32>;
@group(0) @binding(8) var p_spec: texture_2d<f32>;
@group(0) @binding(9) var p_mom: texture_2d<f32>;
@group(0) @binding(10) var o_irr: texture_storage_2d<rgba16float, write>;
@group(0) @binding(11) var o_spec: texture_storage_2d<rgba16float, write>;
@group(0) @binding(12) var o_mom: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let px = vec2i(id.xy); let sz = vec2i(g.res.xy);
    if (any(px >= sz)) { return; }
    let d = textureLoad(t_depth, px, 0);
    if (d <= 0.0) { textureStore(o_irr, px, vec4f(0.0)); textureStore(o_spec, px, vec4f(0.0)); textureStore(o_mom, px, vec4f(0.0)); return; }
    let ndc = vec2f((f32(px.x) + 0.5) * g.res.z * 2.0 - 1.0, 1.0 - (f32(px.y) + 0.5) * g.res.w * 2.0) - g.jitter.xy;
    let z = g.fwd.w / d;
    let wp = g.cam.xyz + (g.fwd.xyz + g.right.xyz * ndc.x * g.right.w + g.up.xyz * ndc.y * g.up.w) * z;
    let gb = textureLoad(t_nrm, px, 0); let n = oct_dec(gb.xy);
    let clip = g.prev_vp * vec4f(wp, 1.0);
    let pz = clip.w; let pn = clip.xy / clip.w + g.jitter.zw;
    let uv = vec2f(pn.x * 0.5 + 0.5, 0.5 - pn.y * 0.5) * g.res.xy - 0.5;
    let base = vec2i(floor(uv)); let f = fract(uv);

    var hi = vec4f(0.0); var hs = vec4f(0.0); var hm = vec4f(0.0); var wsum = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1); let q = base + o;
        if (any(q < vec2i(0)) || any(q >= sz)) { continue; }
        let qd = textureLoad(p_depth, q, 0); if (qd <= 0.0) { continue; }
        let qz = g.fwd.w / qd;
        if (abs(qz - pz) > 0.02 * pz + 0.004) { continue; }
        if (dot(oct_dec(textureLoad(p_nrm, q, 0).xy), n) < 0.82) { continue; }
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1) + 1e-3;
        hi += textureLoad(p_irr, q, 0) * w; hs += textureLoad(p_spec, q, 0) * w; hm += textureLoad(p_mom, q, 0) * w; wsum += w;
    }
    var ci = textureLoad(t_irr, px, 0); let skipped = ci.x < 0.0;
    if (skipped && wsum < 0.02) { // newly revealed and not traced: borrow from its neighbours
        var s = vec4f(0.0); var sw = 1e-4;
        for (var k = 0; k < 4; k++) {
            let q = clamp(px + vec2i(select(0, 1 - k, k % 2 == 0), select(0, 2 - k, k % 2 == 1)), vec2i(0), sz - 1);
            let c = textureLoad(t_irr, q, 0); if (c.x < 0.0) { continue; }
            let w = sat(dot(oct_dec(textureLoad(t_nrm, q, 0).xy), n)) + 1e-3; s += c * w; sw += w;
        }
        ci = s / sw;
    }
    var cs = textureLoad(t_spec, px, 0);
    let l = lum(ci.rgb) + ci.a * g.fire.w;
    if (wsum < 0.02) {
        textureStore(o_irr, px, ci); textureStore(o_spec, px, cs); textureStore(o_mom, px, vec4f(l, l * l, 1.0, 0.0)); return;
    }
    hi /= wsum; hs /= wsum; hm /= wsum;
    let cap = mix(56.0, 5.0, g.prev_cam.w);
    let len = min(hm.z + select(1.0, 0.0, skipped), cap);
    let a = select(1.0 / max(len, 1.0), 0.0, skipped);
    textureStore(o_irr, px, mix(hi, ci, a));
    textureStore(o_mom, px, vec4f(mix(hm.x, l, a), mix(hm.y, l * l, a), len, 0.0));

    // Reflections move differently from the surface, so confine their history
    // to what the neighbourhood currently shows. Sharper lobes trust it less.
    var m1 = vec3f(0.0); var m2 = vec3f(0.0); var cnt = 0.0;
    for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
        let q = clamp(px + vec2i(x, y), vec2i(0), sz - 1);
        if (dot(oct_dec(textureLoad(t_nrm, q, 0).xy), n) < 0.8) { continue; }
        let c = textureLoad(t_spec, q, 0).rgb; m1 += c; m2 += c * c; cnt += 1.0;
    } }
    m1 /= max(cnt, 1.0); let sd = sqrt(max(m2 / max(cnt, 1.0) - m1 * m1, vec3f(0.0)));
    let moving = sat(length(g.cam.xyz - g.prev_cam.xyz) * 90.0);
    let k = mix(3.0, 1.1, moving);
    let hc = clamp(hs.rgb, m1 - sd * k, m1 + sd * k);
    let slen = min(len * 2.0, mix(mix(6.0, 40.0, sat(gb.z * 4.0)), mix(1.5, 14.0, sat(gb.z * 2.5)), moving));
    textureStore(o_spec, px, vec4f(mix(hc, cs.rgb, 1.0 / slen), mix(hs.w, cs.w, 1.0 / slen)));
}
