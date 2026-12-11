//#include scene
// Reflections for polished surfaces, plus whatever the window panes mirror.

@group(1) @binding(0) var t_depth: texture_depth_2d;
@group(1) @binding(1) var t_nrm: texture_2d<f32>;
@group(1) @binding(2) var t_emit: texture_2d<f32>;
@group(1) @binding(3) var out_spec: texture_storage_2d<rgba16float, write>;

fn look(ro: vec3f, rd: vec3f, rough: f32) -> vec4f {
    let h = trace(ro, rd, 40.0, MASK_ALL);
    var c = vec3f(0.0); var t = h.t;
    if (h.t < 0.0) { c = textureSampleLevel(t_sky, s_clamp, sky_uv(rd), 0.0).rgb; t = 40.0; }
    else {
        let s = shade_hit(h, ro, rd, rough * 6.0);
        if (!s.back) { c = fold_fire(s.rad) + s.e + s.albedo * bulb_light(ro + rd * h.t, s.n, 0.5) / PI; }
    }
    let f = fire_march(ro, rd, t, 10, rnd());
    c = c * (1.0 - f.w * 0.5) + f.rgb;
    return vec4f(c, t);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if (any(vec2f(id.xy) >= g.res.xy)) { return; }
    let px = vec2i(id.xy);
    let dz = textureLoad(t_depth, px, 0);
    let cls = i32(textureLoad(t_emit, px, 0).w) - 1;
    let gb = textureLoad(t_nrm, px, 0);
    if (dz <= 0.0 || cls == CL_EXTERIOR || cls == CL_FOLIAGE || cls == CL_FLAME || (gb.z > 0.62 && gb.w < 0.5)) {
        textureStore(out_spec, px, vec4f(0.0)); return;
    }
    seed_rng(id.xy, g.counts.z + 7919u);
    let dir = pixel_dir(vec2f(px) + 0.5); let z = lin_depth(dz);
    let n = oct_dec(gb.xy); let v = normalize(dir);
    let p = g.cam.xyz + dir * z + n * (0.0015 + z * 0.0006);
    // Visible-normal GGX sampling (Dupuy & Benyoub's spherical cap form).
    let al = gb.z * gb.z; let b = basis(n);
    let vl = -v * b;
    let vs = normalize(vec3f(vl.xy * al, max(vl.z, 0.02)));
    let u = rnd2(); let ph = u.x * TAU; let cz = (1.0 - u.y * 0.92) * (1.0 + vs.z) - vs.z; let sz = sqrt(sat(1.0 - cz * cz));
    let hs = vec3f(sz * cos(ph), sz * sin(ph), cz) + vs;
    let hl = normalize(vec3f(hs.xy * al, max(hs.z, 1e-4)));
    var r = reflect(v, b * hl);
    if (dot(r, n) < 0.0) { r = reflect(v, n); }
    var c = look(p, r, gb.z);
    // Tiny bright bulbs seen through rough lobes would sparkle; cap them.
    let cap = mix(40.0, 5.0, sat(gb.z * 3.0)); c = vec4f(c.rgb * min(1.0, cap / max(lum(c.rgb), 1e-4)), c.w);
    textureStore(out_spec, px, c);
}
