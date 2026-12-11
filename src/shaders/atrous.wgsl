//#include common
// Edge-stopping wavelet filter. Runs several times with a growing step.

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var t_depth: texture_depth_2d;
@group(0) @binding(2) var t_nrm: texture_2d<f32>;
@group(0) @binding(3) var t_mom: texture_2d<f32>;
@group(0) @binding(4) var t_irr: texture_2d<f32>;
@group(0) @binding(5) var t_spec: texture_2d<f32>;
@group(0) @binding(6) var o_irr: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var o_spec: texture_storage_2d<rgba16float, write>;
@group(0) @binding(8) var<uniform> pass_: vec4u;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let px = vec2i(id.xy); let sz = vec2i(g.res.xy);
    if (any(px >= sz)) { return; }
    let d = textureLoad(t_depth, px, 0);
    let ci = textureLoad(t_irr, px, 0); let cs = textureLoad(t_spec, px, 0);
    if (d <= 0.0) { textureStore(o_irr, px, ci); textureStore(o_spec, px, cs); return; }
    let z = g.fwd.w / d; let gb = textureLoad(t_nrm, px, 0); let n = oct_dec(gb.xy);
    let mo = textureLoad(t_mom, px, 0);
    let step_ = i32(1u << pass_.x);
    // Young pixels have no reliable variance yet: filter them hard.
    let young = sat(1.0 - mo.z / 10.0);
    let sigma = sqrt(max(mo.y - mo.x * mo.x, 0.0)) / sqrt(max(mo.z * 0.35, 1.0));
    let lc = lum(ci.rgb) + ci.a * g.fire.w;
    let tol = (2.6 * sigma + 0.035 * lc + 0.0015) * exp2(-f32(pass_.x) * 0.5) + young * (lc * 2.0 + 0.1);
    let slope = z * g.up.w * 2.0 * g.res.w; // metres per pixel
    let sr = gb.z; let spec_on = sr > 0.07 && pass_.x < 3u;
    let sl = lum(cs.rgb); let stol = 0.22 * sl + 0.02 + sr * 0.8 * (sl + 0.05);

    // Nine taps; the growing step makes up for the small kernel.
    let K = array<f32, 2>(0.5, 0.25);
    var ai = ci * 0.25; var wi = 0.25; var as_ = cs * 0.25; var ws = 0.25;
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
        if (x == 0 && y == 0) { continue; }
        let q = px + vec2i(x, y) * step_;
        if (any(q < vec2i(0)) || any(q >= sz)) { continue; }
        let qd = textureLoad(t_depth, q, 0); if (qd <= 0.0) { continue; }
        let qz = g.fwd.w / qd; let qg = textureLoad(t_nrm, q, 0); let qn = oct_dec(qg.xy);
        let k = K[abs(x)] * K[abs(y)];
        let dist = f32(step_) * length(vec2f(f32(x), f32(y)));
        let wz = exp(-abs(qz - z) / (slope * dist * 2.5 + 0.004));
        let nd = sat(dot(n, qn));
        let wn = pow(nd, mix(40.0, 14.0, young));
        let qi = textureLoad(t_irr, q, 0);
        let w = k * wz * wn * exp(-abs(lum(qi.rgb) + qi.a * g.fire.w - lc) / tol);
        ai += qi * w; wi += w;
        if (spec_on) {
            let qs = textureLoad(t_spec, q, 0);
            let w2 = k * wz * pow(nd, 90.0 * (1.0 - sr) + 8.0) * exp(-abs(lum(qs.rgb) - sl) / stol) * exp(-dist * 0.10 / sr) * step(abs(qg.z - sr), 0.15);
            as_ += qs * w2; ws += w2;
        }
    } }
    textureStore(o_irr, px, ai / wi); textureStore(o_spec, px, as_ / ws);
}
