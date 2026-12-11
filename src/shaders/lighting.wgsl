//#include scene
// One noisy sample of irradiance per pixel: the fire, one other light, the sun
// and one bounce. Temporal and spatial filters clean it up afterwards.

@group(1) @binding(0) var t_depth: texture_depth_2d;
@group(1) @binding(1) var t_nrm: texture_2d<f32>;
@group(1) @binding(2) var t_emit: texture_2d<f32>;
@group(1) @binding(3) var out_irr: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    // Half the pixels each frame, in alternating checkers, packed so that no
    // invocation is wasted on a skipped one.
    let odd = (id.y + g.counts.z) & 1u;
    let px = vec2i(i32(id.x * 2u + odd), i32(id.y));
    let other = vec2i(i32(id.x * 2u + 1u - odd), i32(id.y));
    textureStore(out_irr, other, vec4f(-1.0));
    if (any(vec2f(px) >= g.res.xy)) { return; }
    let dz = textureLoad(t_depth, px, 0);
    let cls = i32(textureLoad(t_emit, px, 0).w) - 1;
    if (dz <= 0.0 || cls == CL_EXTERIOR || cls == CL_FOLIAGE) { textureStore(out_irr, px, vec4f(0.0)); return; }
    seed_rng(vec2u(px), g.counts.z);
    let dir = pixel_dir(vec2f(px) + 0.5); let z = lin_depth(dz);
    let wp = g.cam.xyz + dir * z;
    let n = oct_dec(textureLoad(t_nrm, px, 0).xy);
    let v = normalize(dir);
    let p = wp + n * (0.0015 + z * 0.0006) - v * 0.001;

    var e = vec4f(0.0);
    if (g.fire_col.w > 0.0) {
        let q = fire_point(); let d = q - p; let d2 = max(dot(d, d), 0.16); let dn = sqrt(d2); let l = d / dn;
        let c = dot(n, l);
        if (c > 0.0 && !occluded(p, l, dn)) { e.a += c / d2; }
    }
    let l = pick_light(p, n, true);
    let c = dot(n, l.dir);
    if (l.dist > 0.0 && c > 0.0 && !occluded(p, l.dir, l.dist)) { e += vec4f(l.rad * c, 0.0); }
    if (lum(g.sun_col.rgb) > 0.0) {
        let d = sun_sample(); let cs = dot(n, d);
        if (cs > 0.0 && exits_window(p, d) && !occluded(p, d, 40.0)) { e += vec4f(g.sun_col.rgb * cs, 0.0); }
    }
    // Cosine-weighted bounce; beyond the hit, the probes take over.
    let u = rnd2(); let r = sqrt(u.x); let a = u.y * TAU;
    let b = basis(n) * vec3f(r * cos(a), r * sin(a), sqrt(1.0 - u.x));
    let h = trace(p, b, 12.0, MASK_SHADOW);
    if (h.t > 0.0) {
        let s = shade_hit(h, p, b, 4.0);
        if (!s.back) { e += min(s.rad * PI, vec4f(30.0)); }
    }
    textureStore(out_irr, px, e);
}
