//#include scene
//#include sky
// Resolves the filtered lighting into a frame, then adds fire, air and glass.

@group(1) @binding(0) var t_depth: texture_depth_2d;
@group(1) @binding(1) var t_alb: texture_2d<f32>;
@group(1) @binding(2) var t_nrm: texture_2d<f32>;
@group(1) @binding(3) var t_emit: texture_2d<f32>;
@group(1) @binding(4) var t_irr: texture_2d<f32>;
@group(1) @binding(5) var t_spec: texture_2d<f32>;
@group(1) @binding(6) var out_hdr: texture_storage_2d<rgba16float, write>;

fn env_brdf(f0: vec3f, rough: f32, nv: f32) -> vec3f { // Karis' analytic fit
    let r = rough * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2f(-1.04, 1.04) * a + r.zw;
    return f0 * ab.x + ab.y;
}

fn exterior(p: vec3f, n: vec3f, alb: vec3f, v: vec3f, z: f32) -> vec3f {
    let up = n.y * 0.5 + 0.5;
    var e = PI * mix(g.ground.rgb * 0.6, g.zenith.rgb * 0.55 + g.horizon.rgb * 0.45, up);
    e += g.sun_col.rgb * max(dot(n, g.sun.xyz), 0.0);
    // Lamplight spilling onto the drifts under the windows.
    for (var i = 0u; i < 3u; i++) {
        let c = win_c(i); let nn = win_n(i);
        let d = c.xyz - p; let d2 = dot(d, d) + 0.3;
        e += vec3f(1.0, 0.50, 0.18) * g.tree.w * sat(dot(d, nn.xyz) / sqrt(d2) + 0.1) * (0.35 + 0.65 * sat(dot(n, d) / sqrt(d2))) / d2;
    }
    var c = alb * e / PI;
    let glint = pow(hash3(floor(p * 190.0)), 320.0) * step(0.5, alb.x);
    c += g.sun_col.rgb * glint * 1.4 * sat(1.0 - z / 14.0);
    let fog = 1.0 - exp(-z * (0.0055 + 0.030 * g.ground.w + 0.010 * g.horizon.w));
    let haze = mix(g.horizon.rgb * 0.85, g.ground.rgb, 0.25);
    return mix(c, haze, fog);
}

fn frost(q: vec2f, half: vec2f, i: f32) -> f32 {
    // Each pane frosts from its own corners, more on cold snowy days.
    let cols = select(4.0, 3.0, i > 1.5); let cell = vec2f(half.x * 2.0 / cols, half.y * 0.5);
    let f = fract((q + half) / cell); let m = min(f, 1.0 - f) * cell;
    let edge = min(m.x, m.y); let corner = m.x + m.y * 0.8;
    let n = vfbm(vec3f(q * 34.0, i * 9.0), 5); let low = (q.y + half.y) / (half.y * 2.0);
    // Feathers grow inwards: noise stretched towards the middle of the pane.
    let fern = vfbm(vec3f(q.x * 150.0 + n * 14.0, q.y * 60.0 - n * 22.0, i * 5.0), 4);
    let reach = (0.030 + 0.085 * g.ground.w) * mix(1.7, 0.5, low);
    let a = smoothstep(reach, 0.0, min(edge * 1.6, corner * 0.55) + (n - 0.5) * 0.075);
    return sat(a * (0.35 + 0.95 * fern));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if (any(vec2f(id.xy) >= g.res.xy)) { return; }
    let px = vec2i(id.xy);
    seed_rng(id.xy, g.counts.z + 104729u);
    let dir = pixel_dir(vec2f(px) + 0.5); let v = normalize(dir);
    let dz = textureLoad(t_depth, px, 0);
    let z = min(lin_depth(dz), 900.0); let dist = z * length(dir);
    let wp = g.cam.xyz + dir * z;
    var c: vec3f;
    if (dz <= 0.0) { c = sky(v, true); }
    else {
        let ga = textureLoad(t_alb, px, 0); let alb = ga.rgb * ga.rgb; let ao = ga.a;
        let gn = textureLoad(t_nrm, px, 0); let n = oct_dec(gn.xy); let rough = gn.z; let metal = gn.w;
        let ge = textureLoad(t_emit, px, 0); let cls = i32(ge.w) - 1;
        let nv = sat(abs(dot(n, v)));
        if (cls == CL_EXTERIOR) { c = exterior(wp, n, alb, v, z); }
        else if (cls == CL_FOLIAGE) {
            let sh = sh_at(wp);
            // Light from the room only reaches so far into the boughs; deep
            // inside, needles see little but each other and the bulbs.
            let depth = canopy_depth(wp);
            let occ = mix(0.16, 1.0, exp(-depth * 8.0));
            // Real needles drift between blue-green and yellow-green.
            let hv = vnoise(wp * 11.0) * 0.7 + vnoise(wp * 37.0) * 0.3;
            let tint = mix(vec3f(0.86, 1.0, 1.12), vec3f(1.14, 1.04, 0.80), hv);
            let a2 = alb * tint;
            // Needles scatter light through as well as back.
            var e = fold_fire(sh_irradiance(sh, n) * 0.72 + sh_irradiance(sh, -n) * 0.28) * occ;
            let bg = bulb_glow(wp, n, v);
            // Light passing through a needle leaves yellow-green.
            e += bg.diff * 1.35 * mix(vec3f(1.0), vec3f(1.05, 1.1, 0.75), 0.3);
            c = a2 * e / PI * ao;
            let r = reflect(v, n);
            let f = 0.04 + 0.3 * pow(1.0 - nv, 5.0);
            c += fold_fire(sh_radiance(sh, r)) * f * 0.20 * occ;
            c += bg.spec * (0.5 + 0.5 * ao);
            c += ge.rgb;
        } else {
            let irr = textureLoad(t_irr, px, 0);
            let bulbs = bulb_light(wp, n, 0.1);
            var e = fold_fire(irr) + bulbs;
            let diff = alb * (1.0 - metal);
            c = diff * e / PI * ao;
            if (cls == CL_FABRIC) { c += (alb * 0.6 + 0.04) * e / PI * pow(1.0 - nv, 3.0) * 0.55; }
            let f0 = mix(vec3f(0.04), alb, metal);
            var s: vec3f;
            if (rough > 0.62 && metal < 0.5) { s = fold_fire(sh_radiance(sh_at(wp + n * 0.05), reflect(v, n))); }
            else { s = textureLoad(t_spec, px, 0).rgb; }
            var refl = env_brdf(f0, rough, nv);
            // Blown glass: a clear outer surface over the silvering.
            if (cls == CL_ORNAMENT) { refl = max(refl, vec3f(0.05 + 0.95 * pow(1.0 - nv, 5.0))); }
            c += s * refl * mix(1.0, ao, sat(rough * 1.4));
            // Rays rarely find something as small as a bulb, so metal takes its
            // glint from the nearest ones directly.
            c += alb * metal * bulbs / PI * 1.1 * ao;
            c += ge.rgb;
        }
    }

    // Flames and a breath of smoke-tinted air.
    let f = fire_march(g.cam.xyz, v, dist, 30, rnd());
    c = c * (1.0 - f.w * 0.55) + f.rgb;

    // Window panes between the camera and what lies beyond.
    for (var i = 0u; i < 3u; i++) {
        let nn = win_n(i); let dn = dot(v, nn.xyz); if (dn > -0.001) { continue; }
        let wc = win_c(i); let wr = win_r(i);
        let o = wc.xyz + nn.xyz * nn.w;
        let t = dot(o - g.cam.xyz, nn.xyz) / dn; if (t < 0.0 || t > dist - 0.012) { continue; }
        let hp = g.cam.xyz + v * t; let q = vec2f(dot(hp - wc.xyz, wr.xyz), hp.y - wc.y);
        if (abs(q.x) > wc.w - 0.05 || abs(q.y) > wr.w - 0.05) { continue; }
        // Old glass is never quite flat.
        let wob = (vec3f(vnoise(vec3f(q * 5.0, 1.0)), vnoise(vec3f(q * 5.0, 2.0)), vnoise(vec3f(q * 5.0, 3.0))) - 0.5) * 0.012;
        let n = normalize(nn.xyz + wob); let r = reflect(v, n);
        let fr = 0.075 + 0.925 * pow(1.0 - sat(-dn), 5.0);
        let h = trace(hp + nn.xyz * 0.002, r, 20.0, MASK_ALL);
        var mir = vec3f(0.0);
        if (h.t > 0.0) { let s = shade_hit(h, hp, r, 2.0); if (!s.back) { mir = fold_fire(s.rad) + s.e + s.albedo * bulb_light(hp + r * h.t, s.n, 0.5) / PI; } }
        mir += fire_march(hp, r, select(20.0, h.t, h.t > 0.0), 8, rnd()).rgb;
        c = c * (1.0 - fr) * vec3f(0.96, 0.985, 0.975) + mir * fr;
        let k = frost(q, vec2f(wc.w, wr.w) - 0.05, f32(i));
        if (k > 0.0) {
            let inside = fold_fire(sh_irradiance(sh_at(hp + nn.xyz * 0.2), nn.xyz)) / PI;
            let outside = (g.horizon.rgb + g.ground.rgb) * 0.42;
            c = mix(c, (inside + outside) * vec3f(0.86, 0.93, 1.0), k * 0.82);
        }
        break;
    }

    // Motes in the air: soft glow from the room, shafts where the sun gets in.
    let reach = min(dist, 7.0); let N = 6; let ds = reach / f32(N); var air = vec3f(0.0); let j = rnd();
    for (var i = 0; i < N; i++) {
        let p = g.cam.xyz + v * (f32(i) + j) * ds;
        if (abs(p.x) > 3.6 || abs(p.z) > 3.0 || p.y > 3.0) { continue; }
        air += fold_fire(sh_at(p).c0) * 0.282 * ds * 0.0055;
        if (g.sun_col.w < 0.5 && lum(g.sun_col.rgb) > 0.01 && exits_window(p, g.sun.xyz)) {
            let m = dot(v, g.sun.xyz); let ph = 0.09 + 0.16 * pow(sat(m), 4.0);
            air += g.sun_col.rgb * ph * ds * 0.0032 * (0.6 + 0.8 * vnoise(p * 3.0 + g.cam.w * 0.05));
        }
    }
    c += air;
    textureStore(out_hdr, px, vec4f(clamp(c, vec3f(0.0), vec3f(400.0)), 1.0));
}
