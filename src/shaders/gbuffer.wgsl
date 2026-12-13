//#include scene

struct VO {
    @builtin(position) pos: vec4f,
    @location(0) wp: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) col: vec4f,
    @location(4) @interpolate(flat) ids: vec2u,
}
struct GOut { @location(0) albedo: vec4f, @location(1) normal: vec4f, @location(2) emit: vec4f }

@vertex fn vs(@location(0) pos: vec3f, @location(1) nrm: u32, @location(2) uv: vec2f, @location(3) mat: u32, @location(4) col: u32,
              @builtin(instance_index) ii: u32) -> VO {
    let inst = instances[ii];
    let p = vec4f(pos, 1.0);
    var o: VO;
    o.wp = vec3f(dot(inst.m0, p), dot(inst.m1, p), dot(inst.m2, p));
    let n = unpack_n(nrm);
    o.n = normalize(vec3f(dot(inst.m0.xyz, n), dot(inst.m1.xyz, n), dot(inst.m2.xyz, n)));
    o.pos = g.vp * vec4f(o.wp, 1.0);
    o.uv = uv; let c = unpack4x8unorm(col); o.col = vec4f(c.rgb * 2.0, c.a); o.ids = vec2u(ii, mat);
    return o;
}

fn hand(p: vec2f, turn: f32, len: f32, w: f32) -> f32 {
    let a = turn * TAU; let d = vec2f(sin(a), cos(a));
    let t = clamp(dot(p, d), -0.12, len);
    return 1.0 - smoothstep(w * 0.8, w, length(p - d * t) + 0.35 * w * t / len);
}

@fragment fn fs(v: VO, @builtin(front_facing) front: bool) -> GOut {
    let inst = instances[v.ids.x]; let m = materials[v.ids.y]; let cls = i32(m.b.y);
    let uv = v.uv * m.a.y; let layer = i32(m.a.x);
    let tex = textureSampleBias(t_albedo, s_wrap, uv, layer, -0.6);
    let nt = textureSampleBias(t_normal, s_wrap, uv, layer, -0.6);
    let view = normalize(v.wp - g.cam.xyz);
    var gn = normalize(v.n);
    if (dot(gn, view) > 0.0 && cls != CL_FOLIAGE) { gn = -gn; }
    // Tangent frame from screen-space derivatives.
    let dpx = dpdx(v.wp); let dpy = dpdy(v.wp); let dux = dpdx(uv); let duy = dpdy(uv);
    let px = cross(dpy, gn); let py = cross(gn, dpx);
    var tn = px * dux.x + py * duy.x; var bn = px * dux.y + py * duy.y;
    let im = inverseSqrt(max(max(dot(tn, tn), dot(bn, bn)), 1e-20));
    let nm = (nt.xy * 2.0 - 1.0) * m.b.x;
    var n = normalize(gn + (tn * nm.x + bn * nm.y) * im);

    var alb = tex.rgb * tex.rgb * v.col.rgb;
    let tintable = m.tint.a > 0.5;
    alb *= mix(vec3f(1.0), mix(m.tint.rgb, inst.tint.rgb, m.tint.a), select(1.0, nt.w, tintable)) * inst.tint.a;
    var rough = clamp(tex.a * m.a.z, 0.04, 1.0);
    var metal = m.a.w;
    if (layer == 23) { // clock hands follow the time in the scene
        let p = v.uv * 2.0 - 1.0; let h = g.misc.x;
        let q = vec2f(p.x, -p.y);
        let k = max(hand(q, h / 12.0, 0.46, 0.045), max(hand(q, fract(h), 0.72, 0.032), 1.0 - smoothstep(0.05, 0.06, length(q))));
        alb = mix(alb, vec3f(0.012), k);
    }
    if (cls == CL_ORNAMENT && m.a.w > 0.9) { metal = mix(0.35, 1.0, nt.w); }
    // Varnish and clear-coat narrow the highlight without touching the diffuse.
    rough = mix(rough, 0.12 + 0.25 * rough, min(m.b.w, 1.0) * select(1.0, 0.0, metal > 0.9 || cls == CL_BULB));
    if (cls == CL_ORNAMENT) { rough = clamp(tex.a * m.a.z, 0.045, 1.0); }
    var e = emission(cls, m, inst, alb, nt.w, v.wp, abs(dot(n, view)));
    // Seen directly, a lit bulb is far brighter than anything it lights: the
    // camera blows it out and the excess spills into bloom, as in a photo.
    if (cls == CL_BULB) { e *= BULB_SEEN; }
    var o: GOut;
    o.albedo = vec4f(sqrt(sat3(alb)), v.col.a * mix(1.0, nt.z, min(m.b.x, 1.0)));
    o.normal = vec4f(oct_enc(n), rough, metal);
    o.emit = vec4f(e, f32(cls) + 1.0);
    return o;
}
