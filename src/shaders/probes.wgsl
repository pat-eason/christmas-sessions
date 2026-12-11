//#include scene
// Refreshes a grid of irradiance probes by tracing a few rays from each. They
// light foliage directly and provide every bounce after the first elsewhere.

struct Vol { lo: vec4f, hi: vec4f, n: vec4u }
@group(1) @binding(0) var<uniform> vol: Vol;
@group(1) @binding(1) var<storage, read_write> state: array<vec4f>; // nudge, age
@group(1) @binding(2) var prev_sh: texture_3d<f32>;
@group(1) @binding(3) var out_sh: texture_storage_3d<rgba16float, write>;

const RAYS = 20;

var<private> acc: SH;
fn add(d: vec3f, v: vec4f) {
    acc.c0 += v * 0.282095; acc.cx += v * d.x * 0.488603; acc.cy += v * d.y * 0.488603; acc.cz += v * d.z * 0.488603;
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    // Alternate halves of the grid each frame; the rest carry over.
    let odd = (gid.y + gid.z + g.counts.z) & 1u;
    let id = vec3u(gid.x * 2u + odd, gid.yz);
    if (any(id >= vol.n.xyz)) { return; }
    for (var c = 0u; c < 4u; c++) {
        let at = vec3i(vec3u(gid.x * 2u + 1u - odd + c * vol.n.x, id.yz));
        textureStore(out_sh, at, textureLoad(prev_sh, at, 0));
    }
    let k = id.x + id.y * vol.n.x + id.z * vol.n.x * vol.n.y;
    var st = state[k];
    seed_rng(vec2u(k, vol.n.w), g.counts.z);
    let home = vol.lo.xyz + vec3f(id) / vec3f(vol.n.xyz - 1u) * (vol.hi.xyz - vol.lo.xyz);
    let p = home + st.xyz;

    let z0 = rnd(); let a0 = rnd() * TAU; let b = basis(rnd_sphere());
    var back = 0; var escape = vec4f(0.0, 0.0, 0.0, 1e9); var nearest = vec4f(0.0, 0.0, 0.0, 1e9);
    for (var i = 0; i < RAYS; i++) {
        let z = 1.0 - 2.0 * (f32(i) + z0) / f32(RAYS); let a = a0 + f32(i) * 2.399963; let r = sqrt(max(0.0, 1.0 - z * z));
        let d = b * vec3f(r * cos(a), r * sin(a), z);
        let h = trace(p, d, 30.0, MASK_SHADOW);
        if (h.t < 0.0) { continue; }
        let s = shade_hit(h, p, d, 5.0);
        if (s.back) { back++; if (h.t < escape.w) { escape = vec4f(d, h.t); } continue; }
        if (h.t < nearest.w && s.cls != CL_FOLIAGE) { nearest = vec4f(d, h.t); }
        add(d, s.rad * (4.0 * PI / f32(RAYS)));
    }
    // Probes that start inside furniture or stone step out of it.
    if (back > RAYS / 4) { st = vec4f(st.xyz + escape.xyz * (escape.w + 0.04), 0.0); if (length(st.xyz) > 0.5) { st = vec4f(0.0); } }
    else if (nearest.w < 0.035) { st = vec4f(st.xyz - nearest.xyz * 0.03, st.w); }

    if (g.fire_col.w > 0.0) {
        for (var i = 0; i < 3; i++) {
            let q = fire_point(); let d = q - p; let d2 = max(dot(d, d), 0.16); let dn = sqrt(d2); let dir = d / dn;
            add(dir, vec4f(0.0, 0.0, 0.0, visible(p, dir, dn) / d2 / 3.0));
        }
    }
    for (var i = 0; i < 3; i++) {
        let l = pick_light(p, vec3f(0.0), false);
        if (l.dist > 0.0 && !occluded(p, l.dir, l.dist)) { add(l.dir, vec4f(min(l.rad / 3.0, vec3f(12.0)), 0.0)); }
    }
    if (lum(g.sun_col.rgb) > 0.0) {
        let d = sun_sample();
        if (exits_window(p, d) && !occluded(p, d, 40.0)) { add(d, vec4f(g.sun_col.rgb, 0.0)); }
    }

    let blend = max(max(0.05, g.prev_cam.w * 0.30), 1.0 / (st.w + 1.0));
    st.w = min(st.w + 1.0, 200.0);
    state[k] = st;
    let v = array<vec4f, 4>(acc.c0, acc.cx, acc.cy, acc.cz);
    for (var c = 0u; c < 4u; c++) {
        let at = vec3i(vec3u(id.x + c * vol.n.x, id.yz));
        let old = textureLoad(prev_sh, at, 0);
        textureStore(out_sh, at, select(mix(old, v[c], blend), v[c], st.w <= 1.0));
    }
}
