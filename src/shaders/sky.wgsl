// Sky, clouds, stars, moon and northern lights. Needs `g` in scope.

fn aurora(d: vec3f) -> vec3f {
    if (d.y < 0.03 || g.glow.w <= 0.0) { return vec3f(0.0); }
    let t = g.cam.w * 0.035;
    var c = vec3f(0.0);
    // March up through a curtain whose footprint is a folded ribbon.
    for (var i = 0; i < 26; i++) {
        let h = 0.75 + f32(i) * 0.052 + 0.02 * hash3(d * 431.0);
        let p = d.xz / (d.y + 0.22) * h;
        let w1 = vnoise(vec3f(p * 0.75, t)) * 2.6; let w2 = vnoise(vec3f(p.yx * 1.6 + 9.0, t * 1.7)) * 1.1;
        let x = p.x * 1.3 + p.y * 0.55 + w1 + w2;
        let band = pow(1.0 - abs(fract(x * 0.42) * 2.0 - 1.0), 7.0);
        let rays = 0.45 + 0.85 * vnoise(vec3f(x * 26.0, p.y * 1.3, t * 9.0));
        let k = f32(i) / 25.0;
        let col = mix(vec3f(0.10, 1.0, 0.42), vec3f(0.42, 0.18, 0.95), smoothstep(0.18, 0.95, k));
        c += col * band * rays * exp(-k * 2.2);
    }
    let patch_ = smoothstep(0.25, 0.75, vnoise(vec3f(d.xz * 2.0, t * 1.5)));
    return c * 0.048 * g.glow.w * smoothstep(0.03, 0.28, d.y) * (0.35 + 0.65 * patch_);
}

fn stars(d: vec3f) -> vec3f {
    let q = d * 210.0; let i = floor(q); let h = hash3(i);
    if (h < 0.988) { return vec3f(0.0); }
    let o = vec3f(hash3(i + 3.1), hash3(i + 7.7), hash3(i + 13.3));
    let r = length(fract(q) - 0.25 - 0.5 * o);
    let tw = 0.7 + 0.3 * sin(g.cam.w * (2.0 + 4.0 * o.x) + o.y * 40.0);
    return mix(vec3f(1.0, 0.82, 0.62), vec3f(0.70, 0.82, 1.0), o.z) * exp(-r * r * 22.0) * tw * (h - 0.988) * 190.0;
}

fn sky(d: vec3f, detail: bool) -> vec3f {
    let y = max(d.y, 0.0);
    let cover = g.horizon.w;
    var c = mix(g.horizon.rgb, g.zenith.rgb, 1.0 - exp(-y * 4.2));
    let s = dot(d, g.sun.xyz);
    let moon = g.sun_col.w > 0.5;
    if (moon) { c += g.glow.rgb * (pow(sat(s), 60.0) * 0.6 + pow(sat(s), 8.0) * 0.12); }
    else { c += g.glow.rgb * (pow(sat(s), 180.0) * 1.2 + pow(sat(s), 9.0) * 0.34); }
    if (d.y > 0.0) {
        let clear = 1.0 - cover;
        c += aurora(d) * (1.0 - 0.96 * cover);
        if (detail) {
            c += stars(d) * g.zenith.w * smoothstep(0.02, 0.22, d.y) * clear;
            if (moon) {
                let r = acos(clamp(s, -1.0, 1.0)) / 0.021;
                if (r < 1.0) {
                    let b = basis(g.sun.xyz); let q = vec2f(dot(d, b[0]), dot(d, b[1])) / 0.021;
                    let mare = 0.72 + 0.28 * vfbm(vec3f(q * 2.2, 4.0), 4) * 1.4;
                    c += vec3f(1.0, 0.96, 0.88) * 3.0 * mare * sqrt(1.0 - r * r * 0.7) * clear * (1.0 - smoothstep(0.96, 1.0, r));
                }
            } else {
                c += g.sun_col.rgb * 22.0 * (1.0 - smoothstep(0.011, 0.014, acos(clamp(s, -1.0, 1.0)))) * clear;
            }
        }
        // Thin high cloud when clear, a lid when overcast.
        let p = d.xz / (d.y + 0.16);
        let t = g.cam.w * 0.006;
        let f = vfbm(vec3f(p * 1.1 + vec2f(t * 2.0, t), t), 5);
        let dens = smoothstep(mix(0.60, 0.18, cover), mix(0.88, 0.62, cover), f) * mix(0.35, 0.95, cover);
        let lit = mix(g.horizon.rgb, g.zenith.rgb, 0.45) * (0.75 + 0.5 * f) + g.glow.rgb * pow(sat(s), 5.0) * 0.30;
        c = mix(c, lit, dens * smoothstep(0.0, 0.12, d.y));
    }
    // Distant ridge, then the snowfield.
    let a = atan2(d.z, d.x);
    let q = vec3f(cos(a), sin(a), 0.0);
    let ridge = 0.075 + 0.115 * vfbm(q * 3.4 + 4.0, 5) * smoothstep(0.0, 1.0, vfbm(q * 1.4 + 20.0, 2) * 1.6);
    let e = d.y;
    if (e < ridge) {
        let snow = smoothstep(0.35, 0.65, vfbm(vec3f(q.xy * 22.0, e * 60.0), 4));
        let rock = mix(g.ground.rgb * 0.16, g.ground.rgb * 0.72, snow);
        let haze = mix(0.45, 0.93, cover) ;
        let m = mix(rock, g.horizon.rgb * 0.85, haze);
        let aa = smoothstep(ridge, ridge - 0.004, e);
        c = mix(c, m, aa);
    }
    c = mix(c, g.ground.rgb, smoothstep(0.015, -0.04, d.y));
    return c;
}
