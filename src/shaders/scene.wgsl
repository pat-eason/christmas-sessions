// Scene access shared by every pass that traces rays.

//#include common

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var tlas: acceleration_structure;
@group(0) @binding(2) var<storage, read> instances: array<Instance>;
@group(0) @binding(3) var<storage, read> verts: array<u32>;
@group(0) @binding(4) var<storage, read> indices: array<u32>;
@group(0) @binding(5) var<storage, read> materials: array<Material>;
@group(0) @binding(6) var t_albedo: texture_2d_array<f32>;
@group(0) @binding(7) var t_normal: texture_2d_array<f32>;
@group(0) @binding(8) var s_wrap: sampler;
@group(0) @binding(9) var s_clamp: sampler;
@group(0) @binding(10) var<storage, read> lights: array<Light>;
@group(0) @binding(11) var<storage, read> slots: array<Slot>;
@group(0) @binding(12) var<storage, read> bulb_grid: array<u32>;
@group(0) @binding(13) var t_room_sh: texture_3d<f32>;
@group(0) @binding(14) var t_tree_sh: texture_3d<f32>;
@group(0) @binding(15) var t_sky: texture_2d<f32>;

// ---------------------------------------------------------------- probes
const ROOM_N = vec3f(24.0, 11.0, 20.0);
const ROOM_MIN = vec3f(-3.45, 0.07, -2.85);
const ROOM_MAX = vec3f(3.45, 2.95, 2.85);
const TREE_N = vec3f(20.0, 24.0, 20.0);
const TREE_LO = vec3f(-1.12, 0.03, -1.12);
const TREE_HI = vec3f(1.12, 2.62, 1.12);

// Four SH coefficients sit side by side along x; rgb is everything but the
// fire, a is the response to a unit fire so that flicker needs no history.
struct SH { c0: vec4f, cx: vec4f, cy: vec4f, cz: vec4f }
fn sh_fetch(t: texture_3d<f32>, n: vec3f, p01: vec3f) -> SH {
    let q = clamp(p01 * (n - 1.0) + 0.5, vec3f(0.5), n - 0.5);
    let k = vec3f(1.0 / (n.x * 4.0), 1.0 / n.y, 1.0 / n.z);
    let s = vec3f(n.x, 0.0, 0.0);
    return SH(textureSampleLevel(t, s_clamp, q * k, 0.0), textureSampleLevel(t, s_clamp, (q + s) * k, 0.0),
              textureSampleLevel(t, s_clamp, (q + s * 2.0) * k, 0.0), textureSampleLevel(t, s_clamp, (q + s * 3.0) * k, 0.0));
}
fn sh_mix(a: SH, b: SH, t: f32) -> SH {
    return SH(mix(a.c0, b.c0, t), mix(a.cx, b.cx, t), mix(a.cy, b.cy, t), mix(a.cz, b.cz, t));
}
fn sh_at(p: vec3f) -> SH {
    let t = (p - g.tree.xyz - TREE_LO) / (TREE_HI - TREE_LO);
    let e = min(t, 1.0 - t); let inside = sat(min(e.x, min(e.y, e.z)) * 9.0);
    let room = sh_fetch(t_room_sh, ROOM_N, sat3((p - ROOM_MIN) / (ROOM_MAX - ROOM_MIN)));
    if (inside <= 0.0) { return room; }
    return sh_mix(room, sh_fetch(t_tree_sh, TREE_N, t), inside);
}
fn sat3(v: vec3f) -> vec3f { return clamp(v, vec3f(0.0), vec3f(1.0)); }
fn sh_irradiance(s: SH, n: vec3f) -> vec4f {
    return max(s.c0 * 0.886227 + (s.cx * n.x + s.cy * n.y + s.cz * n.z) * 1.023327, s.c0 * 0.10);
}
fn sh_radiance(s: SH, d: vec3f) -> vec4f {
    return max(s.c0 * 0.282095 + (s.cx * d.x + s.cy * d.y + s.cz * d.z) * 0.488603 * 0.8, s.c0 * 0.04);
}
fn fold_fire(e: vec4f) -> vec3f { return e.rgb + e.a * g.fire_col.rgb * g.fire.w; }

// ---------------------------------------------------------------- tracing
const MASK_SOLID = 1u; const MASK_FOLIAGE = 2u; const MASK_BULB = 4u;
const MASK_SHADOW = 3u; const MASK_ALL = 7u;

struct Hit { t: f32, inst: u32, prim: u32, bary: vec2f }
fn trace(ro: vec3f, rd: vec3f, tmax: f32, mask: u32) -> Hit {
    var q: ray_query;
    rayQueryInitialize(&q, tlas, RayDesc(1u, mask, 0.0005, tmax, ro, rd));
    while (rayQueryProceed(&q)) {}
    let h = rayQueryGetCommittedIntersection(&q);
    if (h.kind == 0u) { return Hit(-1.0, 0u, 0u, vec2f(0.0)); }
    return Hit(h.t, h.instance_custom_data, h.primitive_index, h.barycentrics);
}
fn occluded(ro: vec3f, rd: vec3f, tmax: f32) -> bool {
    var q: ray_query;
    rayQueryInitialize(&q, tlas, RayDesc(5u, MASK_SHADOW, 0.0005, tmax, ro, rd));
    while (rayQueryProceed(&q)) {}
    return rayQueryGetCommittedIntersection(&q).kind != 0u;
}
fn visible(ro: vec3f, rd: vec3f, tmax: f32) -> f32 { return select(1.0, 0.0, occluded(ro, rd, tmax)); }

struct Surf { p: vec3f, n: vec3f, uv: vec2f, col: vec4f, mat: u32, back: bool }
fn unpack_n(v: u32) -> vec3f { return oct_dec(unpack2x16snorm(v)); }
fn surf_at(h: Hit, ro: vec3f, rd: vec3f) -> Surf {
    let inst = instances[h.inst];
    var n = vec3f(0.0); var uv = vec2f(0.0); var col = vec4f(0.0); var mat = 0u;
    var pos: array<vec3f, 3>;
    let w = vec3f(1.0 - h.bary.x - h.bary.y, h.bary);
    for (var k = 0u; k < 3u; k++) {
        let v = (indices[inst.ids.x + h.prim * 3u + k] + inst.ids.y) * 8u;
        pos[k] = bitcast<vec3f>(vec3u(verts[v], verts[v + 1u], verts[v + 2u]));
        n += unpack_n(verts[v + 3u]) * w[k];
        uv += bitcast<vec2f>(vec2u(verts[v + 4u], verts[v + 5u])) * w[k];
        mat = verts[v + 6u];
        col += unpack4x8unorm(verts[v + 7u]) * w[k];
    }
    let rot = transpose(mat3x3f(inst.m0.xyz, inst.m1.xyz, inst.m2.xyz));
    let face = normalize(rot * cross(pos[1] - pos[0], pos[2] - pos[0]));
    var s: Surf;
    s.p = ro + rd * h.t;
    s.back = dot(face, rd) > 0.0;
    s.n = normalize(rot * n);
    if (dot(s.n, rd) > 0.0) { s.n = -s.n; }
    s.uv = uv; s.col = vec4f(col.rgb * 2.0, col.a); s.mat = mat;
    return s;
}

const BULB_GLOW = 5.5;  // radiance of a lit bulb
const BULB_POWER = 0.011; // radiant intensity of the same bulb
const BULB_SEEN = 2.6;  // extra brightness of a bulb seen by the camera
fn slot_power(s: Slot) -> vec3f { return s.col.rgb * s.col.w * BULB_POWER; }
// What a ray sees: rgb excludes the fire, a is the unit-fire response, e is
// light emitted by the surface itself.
struct Seen { rad: vec4f, e: vec3f, albedo: vec3f, n: vec3f, cls: i32, back: bool }
fn shade_hit(h: Hit, ro: vec3f, rd: vec3f, lod: f32) -> Seen {
    let s = surf_at(h, ro, rd);
    let inst = instances[h.inst];
    let m = materials[s.mat];
    let cls = i32(m.b.y);
    let tex = textureSampleLevel(t_albedo, s_wrap, s.uv * m.a.y, i32(m.a.x), lod);
    let msk = textureSampleLevel(t_normal, s_wrap, s.uv * m.a.y, i32(m.a.x), lod).w;
    var alb = tex.rgb * tex.rgb * s.col.rgb;
    alb *= mix(vec3f(1.0), mix(m.tint.rgb, inst.tint.rgb, m.tint.a), select(1.0, msk, m.tint.a > 0.5)) * inst.tint.a;
    var out: Seen;
    out.back = s.back && cls != CL_FOLIAGE; out.n = s.n; out.cls = cls; out.albedo = alb;
    let sh = sh_at(s.p + s.n * 0.05);
    // Metal shows its surroundings tinted; everything else scatters.
    let r = reflect(rd, s.n);
    let e = mix(sh_irradiance(sh, s.n) / PI, sh_radiance(sh, r), m.a.w);
    out.rad = vec4f(e.rgb * alb, e.a * lum(alb * g.fire_col.rgb) / max(lum(g.fire_col.rgb), 0.01)) * s.col.a;
    out.e = emission(cls, m, inst, alb, msk, s.p, abs(dot(s.n, rd)));
    return out;
}
fn emission(cls: i32, m: Material, inst: Instance, alb: vec3f, msk: f32, p: vec3f, nv: f32) -> vec3f {
    let lit = (inst.ids.w & FLAG_UNLIT) == 0u;
    switch cls {
        case 3: { if (inst.ids.z == 0u) { return vec3f(0.0); }
            let c = slots[inst.ids.z - 1u].col.rgb;
            // The bulb's material says what kind it is (in the clear-coat slot,
            // which bulbs do not otherwise use).
            switch i32(m.b.w) {
                case 1: { // LED behind faceted glass: pure colour, a sharp point
                    return c * BULB_GLOW * (0.22 + 1.15 * pow(nv, 6.0)) + c * BULB_GLOW * 0.7 * pow(nv, 40.0); }
                case 2: { // painted ceramic: even and opaque
                    return c * BULB_GLOW * 0.55 * (0.62 + 0.38 * nv); }
                case 4: { // clear globe: tinted glass round a tiny bright filament
                    return c * BULB_GLOW * (0.10 + 0.2 * nv) + mix(c, vec3f(lum(c)), 0.45) * BULB_GLOW * 3.2 * pow(nv, 60.0); }
                case 5: { // frosted globe: the glass itself glows
                    return c * BULB_GLOW * (0.48 + 0.16 * nv); }
                default: { // coloured glass over a hot filament
                    return c * BULB_GLOW * (0.40 + 0.95 * nv * nv * nv) + vec3f(lum(c)) * BULB_GLOW * 0.16 * pow(nv, 14.0); }
            } }
        case 4: { if (inst.ids.z == 0u) { return vec3f(0.0); }
            let c = slots[inst.ids.z - 1u].col.rgb; return c * msk * (0.05 + 0.62 * pow(nv, 5.0)); }
        case 6: {
            let coal = sat(1.0 - length((p - g.fire.xyz + vec3f(0.0, 0.12, 0.0)) * vec3f(2.0, 2.6, 4.0)));
            let puls = 0.55 + 0.6 * vnoise(p * 16.0 + vec3f(0.0, g.cam.w * 0.35, g.cam.w * 0.22));
            let heat = sat(coal * 1.5) * puls;
            return vec3f(1.0, 0.20, 0.028) * (pow(msk, 1.6) * 16.0 + 0.25) * heat * heat * g.fire_col.w; }
        case 7: { return select(vec3f(0.0), m.tint.rgb * m.b.z, lit); }
        case 8: { return select(vec3f(0.0), alb * vec3f(1.0, 0.64, 0.34) * 1.9, lit); }
        default: { return vec3f(0.0); }
    }
}

// ---------------------------------------------------------------- fire
fn flame(p: vec3f) -> vec4f { // emission rgb, density
    let q = p - vec3f(g.fire.x, g.fire.y - 0.16, g.fire.z);
    let y = q.y / 0.62; if (y < -0.05 || y > 1.0) { return vec4f(0.0); }
    let t = g.cam.w;
    let up = vec3f(0.0, t, 0.0);
    let n1 = vnoise(vec3f(q.x * 5.0, q.y * 3.2, q.z * 5.0) - up * 2.3) - 0.5;
    let n2 = vnoise(vec3f(q.x * 12.0, q.y * 7.0, q.z * 12.0) - up * 4.6 + 7.0) - 0.5;
    let n3 = vnoise(vec3f(q.x * 27.0, q.y * 15.0, q.z * 27.0) - up * 8.0 + 3.0) - 0.5;
    let sway = (n1 * 0.30 + n2 * 0.13) * (0.25 + y);
    let x = q.x + sway; let z = q.z + (n2 * 0.10) * y;
    // Several tongues of different heights that come and go.
    var d = 0.0;
    for (var i = 0; i < 5; i++) {
        let fi = f32(i);
        let cx = (fi - 2.0) * 0.118 + 0.022 * sin(t * 1.3 + fi * 2.1);
        let cz = 0.035 * sin(fi * 2.6);
        let life = 0.62 + 0.38 * vnoise(vec3f(fi * 7.3, t * 1.15, 0.0));
        let hh = (0.86 - 0.17 * abs(fi - 2.0)) * life;
        let yy = y / hh;
        if (yy > 1.0) { continue; }
        let w = 0.085 * pow(1.0 - yy, 0.75) * (0.55 + 1.35 * sqrt(sat(yy + 0.12)) * (1.0 - 0.45 * yy));
        let r2 = ((x - cx) * (x - cx) + (z - cz) * (z - cz) * 1.4) / (w * w + 1e-5);
        d = max(d, (1.0 - r2) * (1.0 - 0.35 * yy));
    }
    if (d <= 0.0) { return vec4f(0.0); }
    d = sat(d + (n2 * 0.60 + n3 * 0.60) * (0.35 + y) * sat(d * 4.0));
    d *= smoothstep(-0.05, 0.10, y);
    let hot = d * d;
    let c = mix(vec3f(1.0, 0.16, 0.018), vec3f(1.0, 0.50, 0.13), sat(hot * 1.5)) + vec3f(0.55, 0.50, 0.30) * pow(d, 5.0);
    return vec4f(c * d * (1.25 - 0.6 * y), d);
}
fn fire_march(ro: vec3f, rd: vec3f, tmax: f32, steps: i32, dither: f32) -> vec4f {
    if (g.fire_col.w < 0.01) { return vec4f(0.0); }
    let lo = vec3f(g.fire.x - 0.42, g.fire.y - 0.20, g.fire.z - 0.17); let hi = vec3f(g.fire.x + 0.42, g.fire.y + 0.47, g.fire.z + 0.17);
    let a = (lo - ro) / rd; let b = (hi - ro) / rd;
    let mn = min(a, b); let mx = max(a, b);
    let t0 = max(max(mn.x, max(mn.y, mn.z)), 0.0); let t1 = min(min(mx.x, min(mx.y, mx.z)), tmax);
    if (t1 <= t0) { return vec4f(0.0); }
    let dt = (t1 - t0) / f32(steps);
    var c = vec3f(0.0); var dens = 0.0;
    for (var i = 0; i < steps; i++) {
        let f = flame(ro + rd * (t0 + (f32(i) + dither) * dt));
        c += f.rgb * dt; dens += f.w * dt;
    }
    return vec4f(c * 62.0 * g.fire_col.w, sat(dens * 5.0));
}

// ---------------------------------------------------------------- lights
fn bulb_near(d: f32) -> f32 { let x = sat(1.0 - d / 0.24); return x * x * (3.0 - 2.0 * x); }

struct LightPick { dir: vec3f, dist: f32, rad: vec3f } // rad: radiance x solid angle, already weighted
fn win_c(i: u32) -> vec4f { return g.windows[i * 3u]; }
fn win_r(i: u32) -> vec4f { return g.windows[i * 3u + 1u]; }
fn win_n(i: u32) -> vec4f { return g.windows[i * 3u + 2u]; }

// Picks one light in proportion to its unshadowed contribution. Candidates are
// every lamp and candle, the sky through each window, and a few random bulbs.
fn pick_light(p: vec3f, n: vec3f, use_n: bool) -> LightPick {
    var total = 0.0; var kind = 0u; var id = 0u; var w_sel = 0.0; var scale_sel = 1.0;
    for (var i = 0u; i < g.counts.x; i++) {
        let l = lights[i]; let d = l.pos.xyz - p; let d2 = max(dot(d, d), 0.0025);
        let c = select(1.0, sat(dot(n, d) / sqrt(d2) + l.pos.w / sqrt(d2)), use_n);
        let w = lum(l.col.rgb) * c / d2;
        total += w; if (rnd() * total < w) { kind = 1u; id = i; w_sel = w; scale_sel = 1.0; }
    }
    if (g.counts.y > 0u) {
        let k = 6u; let sc = f32(g.counts.y) / f32(k);
        for (var i = 0u; i < k; i++) {
            let j = min(u32(rnd() * f32(g.counts.y)), g.counts.y - 1u);
            let l = slots[j]; let d = l.pos.xyz - p; let d2 = max(dot(d, d), 0.004); let dd = sqrt(d2);
            let c = select(1.0, sat(dot(n, d) / dd), use_n);
            let w = lum(slot_power(l)) * c / d2 * sc * (1.0 - bulb_near(dd));
            total += w; if (w > 0.0 && rnd() * total < w) { kind = 2u; id = j; w_sel = w; scale_sel = sc; }
        }
    }
    let skyl = lum(g.horizon.rgb + g.zenith.rgb) * 0.5 + lum(g.ground.rgb) * 0.5;
    for (var i = 0u; i < 3u; i++) {
        let c = win_c(i); let r = win_r(i); let nn = win_n(i);
        let d = c.xyz - p; let d2 = dot(d, d) + 0.15; let dn = sqrt(d2);
        let cw = sat(-dot(d, nn.xyz) / dn); let cp = select(1.0, sat(dot(n, d) / dn * 0.85 + 0.15), use_n);
        let w = skyl * cw * cp * c.w * r.w * 4.0 / d2;
        total += w; if (w > 0.0 && rnd() * total < w) { kind = 3u; id = i; w_sel = w; scale_sel = 1.0; }
    }
    var o: LightPick; o.rad = vec3f(0.0); o.dir = vec3f(0.0, 1.0, 0.0); o.dist = 0.0;
    if (kind == 0u) { return o; }
    let inv = total / w_sel * scale_sel;
    if (kind == 3u) {
        let c = win_c(id); let r = win_r(id); let nn = win_n(id); let u = rnd2() * 2.0 - 1.0;
        let q = c.xyz + r.xyz * u.x * c.w + vec3f(0.0, u.y * r.w, 0.0) + nn.xyz * nn.w;
        let d = q - p; let d2 = max(dot(d, d), 0.01); let dn = sqrt(d2); o.dir = d / dn; o.dist = dn + 0.5;
        let cw = sat(-dot(o.dir, nn.xyz));
        o.rad = textureSampleLevel(t_sky, s_clamp, sky_uv(o.dir), 0.0).rgb * cw * c.w * r.w * 4.0 / d2 * inv;
        return o;
    }
    var pos: vec4f; var col: vec3f;
    if (kind == 1u) { pos = lights[id].pos; col = lights[id].col.rgb; } else { pos = slots[id].pos; col = slot_power(slots[id]); }
    // Aim at a random point on the near side of the emitting sphere.
    let toward = normalize(p - pos.xyz);
    let q = pos.xyz + normalize(toward * 1.15 + rnd_sphere()) * pos.w;
    let d = q - p; let d2 = max(dot(d, d), 0.0025); let dn = sqrt(d2);
    o.dir = d / dn; o.dist = max(dn - 0.004, 0.001);
    o.rad = col / d2 * inv;
    if (kind == 2u) { o.rad *= 1.0 - bulb_near(dn); }
    return o;
}
fn fire_point() -> vec3f {
    let u = rnd2(); let h = u.x * u.x;
    return vec3f(g.fire.x + (rnd() - 0.5) * 0.46 * (1.0 - 0.5 * h), g.fire.y - 0.04 + h * 0.30, g.fire.z + (u.y - 0.5) * 0.13 + 0.03);
}
// True when a ray leaves the cabin through one of the panes.
fn exits_window(p: vec3f, d: vec3f) -> bool {
    for (var i = 0u; i < 3u; i++) {
        let nn = win_n(i); let dn = dot(d, nn.xyz); if (dn > -0.001) { continue; }
        let c = win_c(i); let r = win_r(i);
        let t = dot(c.xyz + nn.xyz * nn.w - p, nn.xyz) / dn; if (t < 0.0) { continue; }
        let q = p + d * t - c.xyz;
        if (abs(dot(q, r.xyz)) < c.w && abs(q.y) < r.w) { return true; }
    }
    return false;
}
fn sun_sample() -> vec3f {
    let b = basis(g.sun.xyz); let a = rnd() * TAU; let r = sqrt(rnd()) * g.sun.w;
    return normalize(g.sun.xyz + b[0] * cos(a) * r + b[1] * sin(a) * r);
}

// Glow of the nearest bulbs on needles and ornaments, evaluated exactly so it
// follows every blink without lag.
const GRID_N = vec3f(18.0, 20.0, 18.0); const GRID_K = 12u;
fn bulb_light(p: vec3f, n: vec3f, wrap: f32) -> vec3f {
    let q = (p - g.tree.xyz - TREE_LO) / (TREE_HI - TREE_LO);
    if (any(q < vec3f(0.0)) || any(q >= vec3f(1.0))) { return vec3f(0.0); }
    let c = vec3u(q * GRID_N);
    let base = (c.x + c.y * u32(GRID_N.x) + c.z * u32(GRID_N.x * GRID_N.y)) * GRID_K;
    var e = vec3f(0.0);
    for (var k = 0u; k < GRID_K; k++) {
        let id = bulb_grid[base + k]; if (id == 0u) { break; }
        let s = slots[id - 1u]; let d = s.pos.xyz - p; let dd = length(d);
        let w = bulb_near(dd); if (w <= 0.0) { continue; }
        e += slot_power(s) * w * sat((dot(n, d) / max(dd, 0.001) + wrap) / (1.0 + wrap)) / (dd * dd + 0.0009);
    }
    return e;
}

// The same glow on needles, with what makes a lit tree look deep: light that
// passes through needles between the bulb and the eye, and waxy glints.
struct Glow { diff: vec3f, spec: vec3f }
fn bulb_glow(p: vec3f, n: vec3f, v: vec3f) -> Glow {
    var o: Glow; o.diff = vec3f(0.0); o.spec = vec3f(0.0);
    let q = (p - g.tree.xyz - TREE_LO) / (TREE_HI - TREE_LO);
    if (any(q < vec3f(0.0)) || any(q >= vec3f(1.0))) { return o; }
    let c = vec3u(q * GRID_N);
    let base = (c.x + c.y * u32(GRID_N.x) + c.z * u32(GRID_N.x * GRID_N.y)) * GRID_K;
    for (var k = 0u; k < GRID_K; k++) {
        let id = bulb_grid[base + k]; if (id == 0u) { break; }
        let s = slots[id - 1u]; let d = s.pos.xyz - p; let dd = length(d);
        let w = bulb_near(dd); if (w <= 0.0) { continue; }
        let l = d / max(dd, 0.001);
        let e = slot_power(s) * w / (dd * dd + 0.0009);
        let wrap = sat((dot(n, l) + 0.6) / 1.6);
        // Through the needle towards the camera: the green glow round a bulb.
        let through = pow(sat(dot(l, v)), 2.0) * 0.7;
        o.diff += e * (wrap + through);
        let h = normalize(l - v);
        o.spec += e * pow(sat(dot(n, h)), 36.0) * 0.16;
    }
    return o;
}
// Depth below the outer surface of the foliage cone, in metres.
fn canopy_depth(p: vec3f) -> f32 {
    let q = p - g.tree.xyz;
    let t = sat((q.y - 0.40) / 1.90);
    let r = max(0.92 * pow(1.0 - t, 0.92) * (min(t / 0.05, 1.0) * 0.12 + 0.88), 0.03);
    return max(r - length(q.xz), 0.0);
}

// ---------------------------------------------------------------- G-buffer
fn pixel_dir(px: vec2f) -> vec3f { // unnormalised, one unit of forward depth
    let ndc = vec2f(px.x * g.res.z * 2.0 - 1.0, 1.0 - px.y * g.res.w * 2.0) - g.jitter.xy;
    return g.fwd.xyz + g.right.xyz * ndc.x * g.right.w + g.up.xyz * ndc.y * g.up.w;
}
fn lin_depth(d: f32) -> f32 { return g.fwd.w / max(d, 1e-7); }
