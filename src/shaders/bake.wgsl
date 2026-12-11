// Generates every surface texture at startup. Each layer returns albedo,
// roughness, height and a tint mask (1 = recoloured by the instance tint).

@group(0) @binding(0) var<uniform> layer: vec4u;
@group(0) @binding(1) var out_albedo: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var out_height: texture_storage_2d<rgba16float, write>;

const TAU = 6.2831853;
const PI = 3.1415927;

struct M { c: vec3f, r: f32, h: f32, t: f32 }

fn h3(p: vec3i) -> vec3f {
    var v = vec3u(p + vec3i(32768)) * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> vec3u(16u);
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return vec3f(v & vec3u(0xffffu)) / 65535.0;
}
fn wrap(p: vec2i, per: vec2i) -> vec2i { return ((p % per) + per) % per; }

// Gradient noise that tiles every `per` cells; `s` picks an independent field.
fn gn(p: vec2f, per: vec2f, s: i32) -> f32 {
    let i = vec2i(floor(p)); let f = fract(p); let q = vec2i(per);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var v: array<f32, 4>;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let a = h3(vec3i(wrap(i + o, q), s)).x * TAU;
        v[k] = dot(vec2f(cos(a), sin(a)), f - vec2f(o));
    }
    return mix(mix(v[0], v[1], u.x), mix(v[2], v[3], u.x), u.y) * 1.5;
}
fn fb(p: vec2f, per: vec2f, s: i32, oct: i32) -> f32 {
    var a = 0.5; var v = 0.0; var k = 1.0;
    for (var i = 0; i < oct; i++) { v += a * gn(p * k, per * k, s + i * 17); a *= 0.5; k *= 2.0; }
    return v;
}
// Distances to the two nearest feature points and the id of the nearest.
fn vor(p: vec2f, per: vec2f, s: i32) -> vec4f {
    let i = vec2i(floor(p)); let f = fract(p);
    var d = vec2f(9.0); var id = vec2f(0.0);
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
        let o = vec2i(x, y);
        let h = h3(vec3i(wrap(i + o, vec2i(per)), s));
        let e = length(vec2f(o) + h.xy * 0.9 + 0.05 - f);
        if (e < d.x) { d = vec2f(e, d.x); id = h.xz; } else if (e < d.y) { d.y = e; }
    } }
    return vec4f(d, id);
}
fn sat(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn ss(a: f32, b: f32, x: f32) -> f32 { return smoothstep(a, b, x); }

// Long-grained timber running along u.
fn wood(uv: vec2f, dark: vec3f, light: vec3f, rings: f32, crack: f32, knots: i32, s: i32) -> M {
    var p = uv;
    var knot = 0.0;
    for (var i = 0; i < knots; i++) {
        let k = h3(vec3i(i, s, 77));
        var d = fract(p - k.xy + 0.5) - 0.5;
        let r = 0.010 + 0.014 * k.z;
        d *= vec2f(0.42, 1.0);
        let l = length(d);
        p.y += sign(d.y) * r * 1.1 * exp(-l * l / (r * r * 9.0));
        knot = max(knot, 1.0 - ss(r * 0.45, r, l));
    }
    let warp = fb(p * vec2f(2.0, 5.0), vec2f(2.0, 5.0), s, 3);
    let g = p.y * rings + warp * rings * 0.055;
    let ring = fract(g + 0.25 * gn(p * vec2f(3.0, 24.0), vec2f(3.0, 24.0), s + 3));
    let late = ss(0.0, 0.75, ring) * (1.0 - ss(0.86, 1.0, ring));
    let fibre = fb(p * vec2f(7.0, 210.0), vec2f(7.0, 210.0), s + 5, 3);
    let pores = ss(0.28, 0.62, gn(p * vec2f(26.0, 300.0), vec2f(26.0, 300.0), s + 9));
    let blotch = fb(uv * vec2f(3.0, 4.0), vec2f(3.0, 4.0), s + 11, 4);
    // Drying checks: thin ridges stretched along the grain.
    let rid = abs(gn(uv * vec2f(3.0, 70.0) + vec2f(0.0, warp * 0.6), vec2f(3.0, 70.0), s + 13));
    let where_ = ss(0.02, 0.34, gn(uv * vec2f(4.0, 7.0), vec2f(4.0, 7.0), s + 14));
    let breaks = ss(-0.1, 0.25, gn(uv * vec2f(9.0, 40.0), vec2f(9.0, 40.0), s + 15));
    let check = (1.0 - ss(0.0, 0.075, rid)) * where_ * breaks * crack;
    var t = sat(0.55 - late * 0.42 + fibre * 0.5 + blotch * 0.55);
    var c = mix(dark, light, t);
    c = mix(c, dark * 0.5, pores * 0.35);
    c = mix(c, dark * vec3f(0.55, 0.42, 0.35), knot * 0.85);
    c *= 1.0 - check * 0.82;
    let h = 0.5 + fibre * 0.10 - late * 0.05 - pores * 0.05 - check * 0.6 + blotch * 0.05;
    return M(c, sat(0.62 + fibre * 0.2 + pores * 0.12 + check * 0.3), h, 0.0);
}

fn log_wood(uv: vec2f) -> M {
    var m = wood(uv, vec3f(0.100, 0.062, 0.038), vec3f(0.37, 0.250, 0.160), 9.0, 1.0, 5, 10);
    // Broad-axe facets: shallow scallops across the grain.
    let w = fb(uv * vec2f(3.0, 2.0), vec2f(3.0, 2.0), 40, 3);
    let cell = uv.x * 15.0 + w * 0.9 + 0.16 * sin(uv.y * TAU * 2.0);
    let facet = abs(fract(cell) - 0.5) * 2.0;
    let score = ss(0.90, 1.0, facet) * ss(0.05, 0.40, gn(uv * vec2f(15.0, 5.0), vec2f(15.0, 5.0), 41));
    m.h += (1.0 - facet * facet) * 0.16 - score * 0.16;
    m.c *= 1.0 - score * 0.16;
    // Silvered weathering and old dirt.
    let grey = ss(-0.05, 0.4, fb(uv * vec2f(4.0, 6.0), vec2f(4.0, 6.0), 43, 4));
    m.c = mix(m.c, vec3f(dot(m.c, vec3f(0.33))) * vec3f(1.12, 1.0, 0.88), grey * 0.45);
    m.r = sat(m.r + 0.16);
    return m;
}

fn stone(uv: vec2f) -> M {
    let w = vec2f(fb(uv * 4.0, vec2f(4.0), 60, 4), fb(uv * 4.0, vec2f(4.0), 61, 4));
    let strata = fb(vec2f(uv.x * 3.0 + w.x, uv.y * 16.0 + w.y * 3.0), vec2f(3.0, 16.0), 62, 4);
    let grain = fb(uv * 90.0, vec2f(90.0), 63, 3);
    let pit = vor(uv * 42.0 + w * 2.0, vec2f(42.0), 64);
    let big = fb(uv * 3.0 + w, vec2f(3.0), 65, 5);
    var c = mix(vec3f(0.20, 0.175, 0.15), vec3f(0.46, 0.40, 0.33), sat(0.5 + big * 1.1 + strata * 0.5));
    c = mix(c, vec3f(0.38, 0.25, 0.155), ss(0.12, 0.5, fb(uv * 5.0, vec2f(5.0), 66, 4)) * 0.65);
    c *= 0.9 + grain * 0.55;
    c = mix(c, c * 0.5, (1.0 - ss(0.05, 0.22, pit.x)) * 0.5);
    let h = 0.5 + big * 0.35 + strata * 0.22 + grain * 0.09 - (1.0 - ss(0.0, 0.3, pit.x)) * 0.07;
    return M(c, sat(0.84 + grain * 0.2), h, 0.0);
}

fn brick(uv: vec2f) -> M {
    let g = fb(uv * 60.0, vec2f(60.0), 70, 4);
    let b = fb(uv * 5.0, vec2f(5.0), 71, 4);
    let pit = vor(uv * 30.0, vec2f(30.0), 72);
    let hole = (1.0 - ss(0.04, 0.2, pit.x)) * step(0.55, pit.z);
    var c = mix(vec3f(0.20, 0.052, 0.030), vec3f(0.46, 0.165, 0.090), sat(0.5 + b * 1.1 + g * 0.5));
    c = mix(c, vec3f(0.50, 0.42, 0.36), ss(0.22, 0.6, fb(uv * 9.0, vec2f(9.0), 73, 4)) * 0.4);
    c *= 1.0 - hole * 0.6;
    return M(c, 0.92, 0.5 + g * 0.18 + b * 0.16 - hole * 0.3, 0.0);
}

fn mortar(uv: vec2f) -> M {
    let g = fb(uv * 110.0, vec2f(110.0), 80, 3);
    let b = fb(uv * 7.0, vec2f(7.0), 81, 5);
    let trowel = fb(uv * vec2f(5.0, 30.0), vec2f(5.0, 30.0), 82, 4);
    let crack = 1.0 - ss(0.0, 0.03, abs(gn(uv * 6.0 + b, vec2f(6.0), 83)));
    var c = mix(vec3f(0.40, 0.365, 0.315), vec3f(0.70, 0.655, 0.58), sat(0.6 + b * 0.9 + g * 0.5));
    c *= 1.0 - crack * 0.35 * ss(0.0, 0.3, gn(uv * 3.0, vec2f(3.0), 84));
    return M(c, 0.95, 0.5 + g * 0.16 + b * 0.22 + trowel * 0.12, 0.0);
}

fn weave(uv: vec2f, n: f32) -> vec2f { // thread height, which thread is on top
    let p = uv * n; let i = floor(p); let f = fract(p) - 0.5;
    let over = fract((i.x + i.y) * 0.5) < 0.25;
    let a = cos(f.x * PI) * (0.75 + 0.25 * cos(f.y * PI));
    let b = cos(f.y * PI) * (0.75 + 0.25 * cos(f.x * PI));
    return vec2f(select(b, a, over), select(0.0, 1.0, over));
}

fn tartan_band(x: f32) -> vec2f { // x: kind (0 base, 1 dark, 2 green, 3 cream), y unused
    let f = abs(fract(x) - 0.5) * 2.0; // mirrored sett
    if (f < 0.035) { return vec2f(3.0, 0.0); }
    if (f > 0.16 && f < 0.40) { return vec2f(2.0, 0.0); }
    if (f > 0.265 && f < 0.295) { return vec2f(0.0, 0.0); }
    if (f > 0.58 && f < 0.605) { return vec2f(3.0, 0.0); }
    if (f > 0.66 && f < 0.82) { return vec2f(1.0, 0.0); }
    return vec2f(0.0, 0.0);
}
fn tartan_col(k: f32) -> vec4f {
    if (k < 0.5) { return vec4f(1.0, 1.0, 1.0, 1.0); }
    if (k < 1.5) { return vec4f(0.16, 0.16, 0.16, 1.0); }
    if (k < 2.5) { return vec4f(0.030, 0.105, 0.048, 0.0); }
    return vec4f(0.62, 0.53, 0.36, 0.0);
}
fn tartan(uv: vec2f) -> M {
    let threads = 168.0;
    let p = uv * threads; let i = floor(p); let f = fract(p) - 0.5;
    let warp_top = ((i32(i.x) + i32(i.y)) % 4 + 4) % 4 < 2; // 2/2 twill
    let k = select(tartan_band(uv.y).x, tartan_band(uv.x).x, warp_top);
    let c = tartan_col(k);
    let along = select(f.y, f.x, warp_top);
    let fuzz = fb(uv * 120.0, vec2f(120.0), 90, 2);
    let hh = cos(along * PI);
    return M(c.rgb * (0.78 + 0.24 * hh + fuzz * 0.35), 0.92, 0.4 + 0.3 * hh + fuzz * 0.15, c.a);
}

fn linen(uv: vec2f) -> M {
    let slub = fb(uv * vec2f(3.0, 90.0), vec2f(3.0, 90.0), 95, 2) + fb(uv * vec2f(90.0, 3.0), vec2f(90.0, 3.0), 96, 2);
    let w = weave(uv, 120.0);
    return M(vec3f(0.80 + 0.2 * w.x + slub * 0.16), 0.94, 0.4 + 0.35 * w.x + slub * 0.16, 1.0);
}

fn leather(uv: vec2f) -> M {
    let w = vec2f(fb(uv * 6.0, vec2f(6.0), 100, 3), fb(uv * 6.0, vec2f(6.0), 101, 3));
    let v = vor(uv * 64.0 + w * 2.5, vec2f(64.0), 102);
    let cell = ss(0.0, 0.28, v.y - v.x);
    let fold = fb(uv * vec2f(5.0, 9.0) + w, vec2f(5.0, 9.0), 103, 4);
    let wear = ss(0.0, 0.5, fb(uv * 3.0, vec2f(3.0), 104, 4));
    let c = vec3f(0.82 + 0.28 * cell) * (0.86 + fold * 0.5) + vec3f(0.34, 0.20, 0.10) * wear * 0.9;
    return M(c, sat(0.52 - wear * 0.10 + (1.0 - cell) * 0.2), 0.4 + 0.2 * cell + fold * 0.3, 1.0);
}

fn petal(p: vec2f, n: f32, r: f32) -> f32 {
    let a = atan2(p.y, p.x); let l = length(p);
    return l - r * (0.62 + 0.38 * cos(a * n));
}
fn rug_field(q: vec2f) -> vec4f { // q in metres from the centre; rgb + tint mask
    let navy = vec4f(0.028, 0.040, 0.085, 0.0); let cream = vec4f(0.58, 0.47, 0.32, 0.0);
    let gold = vec4f(0.46, 0.27, 0.085, 0.0); let base = vec4f(1.0); let deep = vec4f(0.42, 0.42, 0.42, 1.0);
    let teal = vec4f(0.065, 0.14, 0.145, 0.0);
    var c = base;
    let a = abs(q);
    // Vines with blossoms on a mirrored lattice.
    let g = a * vec2f(5.2, 5.2);
    let id = floor(g); let f = fract(g) - 0.5;
    let odd = (i32(id.x) + i32(id.y)) % 2 == 0;
    let vine = abs(f.y - 0.23 * sin(f.x * TAU)) ;
    if (vine < 0.035) { c = teal; }
    let fl = petal(f, select(5.0, 8.0, odd), 0.30);
    if (fl < 0.0) { c = select(cream, gold, odd); }
    if (petal(f, 5.0, 0.18) < 0.0) { c = select(navy, deep, odd); }
    if (length(f) < 0.055) { c = cream; }
    // Corner spandrels.
    let corner = length((a - vec2f(1.22, 0.74)) * vec2f(1.0, 1.15));
    let scal = 0.50 + 0.035 * cos(atan2(a.y - 0.74, a.x - 1.22) * 18.0);
    if (corner < scal) {
        c = navy;
        if (fl < 0.0) { c = gold; }
        if (petal(f, 5.0, 0.16) < 0.0) { c = base; }
        if (corner > scal - 0.03) { c = cream; }
    }
    // Lobed medallion with pendants.
    let an = atan2(q.y, q.x); let l = length(q * vec2f(0.72, 1.0));
    let lobe = 0.46 + 0.045 * cos(an * 16.0);
    let pend = length((a - vec2f(0.80, 0.0)) * vec2f(1.0, 1.7));
    if (pend < 0.13) { c = select(navy, cream, pend > 0.112); if (pend < 0.05) { c = gold; } }
    if (l < lobe) {
        c = navy;
        if (l > lobe - 0.022) { c = cream; }
        let ring = fract(an / TAU * 12.0) - 0.5;
        if (length(vec2f(ring * 0.20, l - 0.335)) < 0.032) { c = gold; }
        if (length(vec2f(ring * 0.20, l - 0.335)) < 0.014) { c = cream; }
        let l2 = 0.25 + 0.03 * cos(an * 12.0);
        if (l < l2) { c = base; if (l > l2 - 0.016) { c = gold; } }
        if (petal(q * vec2f(0.72, 1.0), 8.0, 0.17) < 0.0) { c = cream; }
        if (petal(q * vec2f(0.72, 1.0), 8.0, 0.12) < 0.0) { c = navy; }
        if (l < 0.04) { c = gold; }
    }
    return c;
}
fn persian(uv: vec2f) -> M {
    let size = vec2f(3.0, 2.0);
    // Snap to knots so edges step like real pile.
    let kn = vec2f(540.0, 360.0);
    let k = (floor(uv * kn) + 0.5) / kn;
    let q = (k - 0.5) * size;
    let e = min(size.x * 0.5 - abs(q.x), size.y * 0.5 - abs(q.y));
    var c = rug_field(q);
    let navy = vec4f(0.028, 0.040, 0.085, 0.0); let cream = vec4f(0.58, 0.47, 0.32, 0.0); let gold = vec4f(0.46, 0.27, 0.085, 0.0);
    if (e < 0.27) {
        let s = select(q.x, q.y, size.x * 0.5 - abs(q.x) < size.y * 0.5 - abs(q.y));
        c = vec4f(0.9, 0.9, 0.9, 1.0);
        let cell = vec2f(fract(s * 6.5) - 0.5, (e - 0.135) * 6.5);
        if (abs(cell.y - 0.16 * sin(s * 6.5 * TAU)) < 0.04) { c = gold; }
        if (petal(cell, 6.0, 0.33) < 0.0) { c = cream; }
        if (petal(cell, 6.0, 0.20) < 0.0) { c = navy; }
        if (length(cell) < 0.05) { c = gold; }
        if (e > 0.215) { c = navy; if (abs(fract(s * 18.0) - 0.5) + abs((e - 0.2425) * 18.0) < 0.36) { c = cream; } }
        if (e < 0.055) { c = navy; if (abs(fract(s * 18.0) - 0.5) + abs((e - 0.030) * 18.0) < 0.36) { c = vec4f(1.0); } }
        if (abs(e - 0.212) < 0.006 || abs(e - 0.058) < 0.006 || abs(e - 0.268) < 0.005) { c = cream; }
    }
    let pile = h3(vec3i(vec2i(uv * kn), 110)).x;
    let abrash = fb(uv * vec2f(2.0, 22.0), vec2f(2.0, 22.0), 111, 3);
    let fuzz = fb(uv * 260.0, vec2f(260.0), 112, 2);
    return M(c.rgb * (0.80 + 0.24 * pile + abrash * 0.28), 0.97, 0.5 + pile * 0.14 + fuzz * 0.4, c.a);
}

fn stripes(uv: vec2f) -> M {
    let x = uv.x * 2.4;
    let f = fract(x / 0.40) * 0.40;
    var c = vec4f(0.64, 0.54, 0.40, 0.0);
    if (f < 0.12) { c = vec4f(1.0); }
    else if (f > 0.145 && f < 0.160) { c = vec4f(0.4, 0.4, 0.4, 1.0); }
    else if (f > 0.21 && f < 0.31) { c = vec4f(0.55, 0.55, 0.55, 1.0); }
    else if (f > 0.335 && f < 0.35) { c = vec4f(1.0); }
    let rows = uv * vec2f(150.0, 220.0);
    let hh = abs(sin(rows.x * PI)) * (0.7 + 0.3 * abs(sin((rows.y + 0.5 * floor(rows.x)) * PI)));
    let n = fb(uv * 80.0, vec2f(80.0), 120, 3);
    return M(c.rgb * (0.72 + 0.32 * hh + n * 0.4), 0.96, 0.3 + 0.45 * hh + n * 0.2, c.a);
}

fn jute(uv: vec2f) -> M {
    let p = uv * vec2f(110.0, 92.0);
    let row = floor(p.y); let fy = fract(p.y) - 0.5;
    let sgn = select(-1.0, 1.0, i32(row) % 2 == 0);
    let t = p.x * 1.6 + sgn * fy * 1.5;
    let strand = abs(sin(t * PI));
    let edge = cos(fy * PI);
    let fib = fb(uv * vec2f(260.0, 210.0), vec2f(260.0, 210.0), 130, 3);
    let v = h3(vec3i(vec2i(vec2f(floor(t), row)), 131)).x;
    let hh = sat(strand * 0.75 + 0.25) * edge;
    return M(vec3f(0.42 + 0.50 * hh + 0.22 * v + fib * 0.45), 0.96, hh * 0.8 + fib * 0.16, 1.0);
}

fn knit(uv: vec2f) -> M {
    let p = uv * vec2f(22.0, 26.0);
    let fx = fract(p.x) - 0.5;
    let y = p.y + abs(fx) * 1.05;
    let fy = fract(y) - 0.5;
    let leg = cos((abs(fx) - 0.25) * 2.0 * PI) * cos(fy * PI);
    let fib = fb(uv * 190.0, vec2f(190.0), 140, 3);
    return M(vec3f(0.50 + 0.5 * sat(leg) + fib * 0.35), 0.95, sat(leg) * 0.8 + fib * 0.14, 1.0);
}

fn bark(uv: vec2f) -> M {
    let w = fb(uv * vec2f(5.0, 3.0), vec2f(5.0, 3.0), 150, 4);
    let v = vor(uv * vec2f(9.0, 26.0) + w * 1.6, vec2f(9.0, 26.0), 151);
    let plate = ss(0.02, 0.35, v.y - v.x);
    let g = fb(uv * 60.0, vec2f(60.0), 152, 4);
    let c = mix(vec3f(0.035, 0.022, 0.015), vec3f(0.21, 0.145, 0.10), sat(plate * 0.8 + g * 0.6)) * (0.8 + 0.4 * v.z);
    return M(c, 0.95, plate * 0.6 + g * 0.24, 0.0);
}

fn flake(p: vec2f, r: f32) -> f32 { // 1 inside a six-armed snowflake
    let l = length(p);
    if (l > r) { return 0.0; }
    var a = atan2(p.y, p.x);
    a = abs((a / (TAU / 6.0) - round(a / (TAU / 6.0))) * (TAU / 6.0));
    let q = vec2f(cos(a), sin(a)) * l;
    var d = abs(q.y) - r * 0.045;
    for (var i = 1; i <= 3; i++) {
        let x = r * (0.22 + 0.22 * f32(i));
        let b = q - vec2f(x, 0.0);
        let len = r * (0.30 - 0.06 * f32(i));
        let t = clamp(dot(b, vec2f(0.6, 0.8)), 0.0, len);
        d = min(d, length(b - vec2f(0.6, 0.8) * t) - r * 0.036);
    }
    d = min(d, abs(l - r * 0.17) - r * 0.03);
    return 1.0 - ss(0.0, r * 0.03, d);
}

fn paper_snow(uv: vec2f) -> M {
    var k = 0.0;
    for (var n = 0; n < 2; n++) {
        let g = uv * 4.0 + f32(n) * 0.5;
        let id = vec2i(floor(g)); let h = h3(vec3i(wrap(id, vec2i(4)), 160 + n));
        let f = fract(g) - 0.5 + (h.xy - 0.5) * 0.24;
        let a = h.z * 1.0; let rot = mat2x2f(cos(a), sin(a), -sin(a), cos(a));
        k = max(k, flake(rot * f, 0.19 + 0.15 * h.z * f32(1 - n)));
    }
    return M(mix(vec3f(1.0), vec3f(0.86, 0.84, 0.80), k), 0.42, 0.5, 1.0 - k);
}
fn paper_stripe(uv: vec2f) -> M {
    let f = fract((uv.x + uv.y) * 8.0);
    let thin = step(0.62, f) * step(f, 0.68) + step(0.94, f);
    let k = max(step(f, 0.5) * 0.0, max(thin, step(0.5, f) * step(f, 0.5)));
    let broad = step(f, 0.42);
    return M(mix(vec3f(1.0), vec3f(0.84, 0.81, 0.74), max(broad, k)), 0.40, 0.5, 1.0 - max(broad, k));
}
fn pine_icon(p: vec2f) -> f32 {
    if (p.y < -0.40 || p.y > 0.40) { return 0.0; }
    if (p.y < -0.30) { return step(abs(p.x), 0.035); }
    let t = (p.y + 0.30) / 0.70;
    let tier = fract(t * 3.0);
    return step(abs(p.x), (1.0 - t) * 0.24 * (1.0 - tier * 0.45) + 0.012);
}
fn paper_trees(uv: vec2f) -> M {
    let g = uv * vec2f(6.0, 4.0); let row = floor(g.y);
    let q = vec2f(g.x + 0.5 * f32(i32(row) % 2), g.y);
    let f = fract(q) - 0.5; let id = floor(q);
    let t = pine_icon(vec2f(f.x, -f.y) * 1.05);
    let fib = fb(uv * 70.0, vec2f(70.0), 170, 3);
    var c = vec3f(0.60, 0.50, 0.36) * (1.0 + fib * 0.2); var m = 0.0;
    if (t > 0.5) { c = vec3f(1.0); m = 1.0; if (i32(id.x + id.y * 2.0) % 3 == 0) { c = vec3f(0.035, 0.12, 0.055); m = 0.0; } }
    let dot_ = length(fract(q + 0.5) - 0.5);
    if (dot_ < 0.05) { c = vec3f(0.84, 0.80, 0.72); m = 0.0; }
    return M(c, 0.66, 0.5 + fib * 0.1, m);
}

fn brushed(uv: vec2f) -> M {
    let s = fb(uv * vec2f(6.0, 230.0), vec2f(6.0, 230.0), 180, 3);
    let b = fb(uv * 7.0, vec2f(7.0), 181, 4);
    return M(vec3f(0.93 + s * 0.12 + b * 0.12), sat(0.34 + s * 0.12 + b * 0.22), 0.5 + s * 0.12 + b * 0.05, 0.0);
}

fn wicker(uv: vec2f) -> M {
    let p = uv * vec2f(16.0, 40.0);
    let row = floor(p.y); let fy = fract(p.y) - 0.5;
    let phase = p.x + 0.5 * f32(i32(row) % 2);
    let bulge = sin(phase * TAU);
    let reed = cos(fy * PI);
    let stake = abs(fract(phase) - 0.25);
    let hh = reed * (0.55 + 0.45 * bulge);
    let fib = fb(uv * vec2f(30.0, 320.0), vec2f(30.0, 320.0), 190, 2);
    let v = h3(vec3i(i32(row), 3, 191)).x;
    var c = mix(vec3f(0.085, 0.045, 0.022), vec3f(0.44, 0.275, 0.14), sat(hh + 0.12 + fib * 0.3)) * (0.75 + 0.45 * v);
    if (stake < 0.05 && bulge < 0.2) { c *= 1.15; }
    return M(c, 0.74, hh, 0.0);
}

fn snow_tex(uv: vec2f) -> M {
    let b = fb(uv * 6.0, vec2f(6.0), 200, 5); let g = fb(uv * 130.0, vec2f(130.0), 201, 3);
    return M(vec3f(0.86, 0.885, 0.92) * (0.96 + b * 0.07), 0.75, 0.5 + b * 0.30 + g * 0.07, 0.0);
}

fn seg(p: vec2f, a: vec2f, b: vec2f, w: f32) -> f32 {
    let t = clamp(dot(p - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
    return 1.0 - ss(w * 0.8, w, length(p - a - (b - a) * t));
}
// Hour marks as Roman numerals; the hands are drawn live in the G-buffer pass.
fn clock(uv: vec2f) -> M {
    let p = uv * 2.0 - 1.0; let l = length(p);
    let age = fb(uv * 5.0, vec2f(5.0), 210, 4);
    var c = vec3f(0.80, 0.72, 0.56) * (1.0 + age * 0.2);
    var ink = 0.0;
    ink = max(ink, (1.0 - ss(0.006, 0.010, abs(l - 0.93))));
    ink = max(ink, (1.0 - ss(0.004, 0.008, abs(l - 0.86))));
    let a = atan2(p.x, p.y) / TAU;
    let mn = abs(fract(a * 60.0 + 0.5) - 0.5) / 60.0 * TAU * l;
    if (l > 0.86 && l < 0.93) { ink = max(ink, 1.0 - ss(0.005, 0.009, mn)); }
    let hi = i32(round(a * 12.0)); let h = ((hi % 12) + 12) % 12;
    let an = f32(hi) / 12.0 * TAU; let d = vec2f(sin(an), cos(an)); let s = vec2f(d.y, -d.x);
    let q = vec2f(dot(p, s), dot(p, d) - 0.71) / 0.105;
    // Strokes per numeral, XII first.
    var n = 0; var v = false; var x = false; var left = 0;
    switch h {
        case 1: { n = 1; } case 2: { n = 2; } case 3: { n = 3; }
        case 4: { n = 4; } case 5: { v = true; } case 6: { v = true; n = 1; }
        case 7: { v = true; n = 2; } case 8: { v = true; n = 3; } case 9: { x = true; left = 1; }
        case 10: { x = true; } case 11: { x = true; n = 1; } default: { x = true; n = 2; }
    }
    let w = f32(n + left) * 0.42 + select(0.0, 0.85, v || x);
    var cx = -w * 0.5;
    for (var i = 0; i < left; i++) { ink = max(ink, seg(q, vec2f(cx + 0.2, -0.9), vec2f(cx + 0.2, 0.9), 0.11)); cx += 0.42; }
    if (v) { ink = max(ink, max(seg(q, vec2f(cx, 0.9), vec2f(cx + 0.38, -0.9), 0.12), seg(q, vec2f(cx + 0.76, 0.9), vec2f(cx + 0.38, -0.9), 0.07))); cx += 0.9; }
    if (x) { ink = max(ink, max(seg(q, vec2f(cx, 0.9), vec2f(cx + 0.74, -0.9), 0.12), seg(q, vec2f(cx + 0.74, 0.9), vec2f(cx, -0.9), 0.07))); cx += 0.9; }
    for (var i = 0; i < n; i++) { ink = max(ink, seg(q, vec2f(cx + 0.2, -0.9), vec2f(cx + 0.2, 0.9), 0.11)); cx += 0.42; }
    c = mix(c, vec3f(0.02, 0.016, 0.013), ink);
    return M(c, 0.5, 0.5, 0.0);
}

fn painting(uv: vec2f) -> M {
    let p = vec2f(uv.x * 1.4, 1.0 - uv.y);
    let br = vec2f(fb(uv * 30.0, vec2f(30.0), 220, 2), fb(uv * 30.0, vec2f(30.0), 221, 2)) * 0.016;
    let q = p + br;
    var c = mix(vec3f(0.62, 0.36, 0.20), vec3f(0.10, 0.17, 0.28), ss(0.38, 1.0, q.y + 0.08 * gn(q * 4.0, vec2f(64.0), 222)));
    c = mix(c, vec3f(0.80, 0.56, 0.36), ss(0.1, 0.5, gn(q * vec2f(3.0, 9.0), vec2f(64.0), 223)) * 0.45);
    let m1 = 0.50 + 0.11 * gn(vec2f(q.x * 3.1, 1.0), vec2f(64.0), 224) + 0.03 * gn(vec2f(q.x * 11.0, 4.0), vec2f(64.0), 225);
    if (q.y < m1) { c = mix(vec3f(0.17, 0.20, 0.29), vec3f(0.46, 0.43, 0.46), ss(m1 - 0.16, m1, q.y)); }
    let h1 = 0.33 + 0.05 * sin(q.x * 4.0 + 1.0);
    if (q.y < h1) { c = mix(vec3f(0.34, 0.39, 0.50), vec3f(0.72, 0.65, 0.60), ss(h1 - 0.30, h1, q.y)); }
    for (var i = 0; i < 16; i++) {
        let h = h3(vec3i(i, 7, 226));
        let s = 0.10 + 0.16 * h.z; let x = h.x * 1.4; let y = 0.12 + 0.2 * h.y;
        if (abs(x - 0.72) < 0.22) { continue; }
        let k = pine_icon(vec2f(q.x - x, q.y - y - s * 0.4) / s);
        if (k > 0.5) { c = mix(vec3f(0.020, 0.048, 0.040), vec3f(0.32, 0.35, 0.40), ss(0.1, 0.5, gn(q * 60.0, vec2f(128.0), 227)) * 0.5); }
    }
    let b = q - vec2f(0.72, 0.20);
    if (abs(b.x) < 0.11 && b.y > 0.0 && b.y < 0.09) { c = vec3f(0.10, 0.050, 0.028); }
    if (abs(b.x) < 0.145 - (b.y - 0.085) * 1.3 && b.y >= 0.085 && b.y < 0.165) { c = vec3f(0.66, 0.63, 0.64); }
    if (abs(abs(b.x) - 0.055) < 0.018 && abs(b.y - 0.045) < 0.020) { c = vec3f(1.0, 0.58, 0.16); }
    let cr = fb(uv * 110.0, vec2f(110.0), 228, 3);
    return M(c * (0.9 + cr * 0.25), 0.42, 0.5 + cr * 0.3 + br.x * 8.0, 0.0);
}

fn char_(uv: vec2f) -> M {
    let w = fb(uv * 5.0, vec2f(5.0), 230, 4);
    let v = vor(uv * vec2f(11.0, 9.0) + w * 1.4, vec2f(11.0, 9.0), 231);
    let crack = 1.0 - ss(0.0, 0.17, v.y - v.x);
    let ash = ss(0.0, 0.42, fb(uv * 9.0, vec2f(9.0), 232, 5));
    let g = fb(uv * 70.0, vec2f(70.0), 233, 3);
    let c = mix(vec3f(0.16, 0.14, 0.13), vec3f(0.55, 0.50, 0.46), ash * 0.40) * (1.0 + g * 0.4);
    // The tint mask carries the crack pattern, which glows when the fire is lit.
    return M(c, 0.96, 0.55 - crack * 0.45 + g * 0.14, crack);
}

fn orn_snow(uv: vec2f) -> M {
    let g = vec2f(uv.x * 6.0, (uv.y - 0.5) * 6.0 * 0.62);
    let f = vec2f(fract(g.x) - 0.5, g.y);
    var k = flake(f, 0.44);
    let b = abs(uv.y - 0.5);
    k = max(k, 1.0 - ss(0.006, 0.010, abs(b - 0.160)));
    k = max(k, 1.0 - ss(0.004, 0.007, abs(b - 0.185)));
    let cap = vec2f(fract(uv.x * 12.0) - 0.5, (b - 0.225) * 12.0);
    k = max(k, 1.0 - ss(0.14, 0.20, length(cap)));
    let gl = h3(vec3i(vec2i(uv * vec2f(900.0, 450.0)), 240)).x;
    return M(mix(vec3f(1.0), vec3f(0.95, 0.80, 0.50) * (0.5 + 0.8 * gl), k), mix(0.10, 0.5, k), 0.5 + 0.3 * k + 0.2 * k * gl, 1.0 - k);
}
fn orn_bands(uv: vec2f) -> M {
    let b = abs(uv.y - 0.5);
    var k = 0.0; var white = 0.0;
    if (b < 0.085) { white = 1.0; let d = vec2f(fract(uv.x * 14.0) - 0.5, (uv.y - 0.5) * 7.0); if (length(d) < 0.33) { white = 0.0; } }
    if (abs(b - 0.100) < 0.012) { k = 1.0; }
    if (abs(b - 0.190) < 0.007) { k = 1.0; }
    let d2 = vec2f(fract(uv.x * 28.0) - 0.5, (b - 0.150) * 14.0);
    if (length(d2) < 0.24) { k = 1.0; }
    let gl = h3(vec3i(vec2i(uv * vec2f(900.0, 450.0)), 241)).x;
    var c = vec3f(1.0); c = mix(c, vec3f(0.86, 0.80, 0.68), white); c = mix(c, vec3f(0.95, 0.72, 0.36) * (0.5 + 0.8 * gl), k);
    return M(c, mix(mix(0.10, 0.38, white), 0.5, k), 0.5 + 0.3 * k + 0.15 * white, 1.0 - max(k, white));
}
fn orn_swirl(uv: vec2f) -> M {
    let f = fract(uv.x * 7.0 + uv.y * 1.6 + 0.06 * sin(uv.y * 12.0));
    let white = ss(0.50, 0.52, f) * (1.0 - ss(0.80, 0.82, f));
    let k = (1.0 - ss(0.018, 0.028, abs(f - 0.50))) + (1.0 - ss(0.018, 0.028, abs(f - 0.81)));
    let gl = h3(vec3i(vec2i(uv * vec2f(900.0, 450.0)), 242)).x;
    var c = mix(vec3f(1.0), vec3f(0.88, 0.83, 0.74), white); c = mix(c, vec3f(0.95, 0.74, 0.38) * (0.5 + 0.8 * gl), sat(k));
    return M(c, mix(mix(0.10, 0.30, white), 0.5, sat(k)), 0.5 + 0.3 * sat(k), 1.0 - max(white, sat(k)));
}

fn fur(uv: vec2f) -> M {
    let w = fb(uv * 5.0, vec2f(5.0), 250, 4);
    let s = fb(uv * vec2f(120.0, 26.0) + vec2f(w * 9.0, 0.0), vec2f(120.0, 26.0), 251, 3);
    let c = fb(uv * 12.0, vec2f(12.0), 252, 3);
    return M(vec3f(0.88 + s * 0.42 + c * 0.22), 0.97, 0.5 + s * 0.4 + c * 0.35, 1.0);
}

fn sign_(uv: vec2f) -> M {
    var m = wood(uv * vec2f(0.5, 0.45), vec3f(0.50, 0.42, 0.31), vec3f(0.74, 0.67, 0.54), 6.0, 0.8, 0, 260);
    let p = vec2f((uv.x - 0.5) * 1.2, 0.5 - uv.y);
    var k = pine_icon((p - vec2f(0.0, 0.07)) / 0.62) ;
    k = max(k, pine_icon((p - vec2f(-0.27, 0.02)) / 0.46));
    k = max(k, pine_icon((p - vec2f(0.27, 0.02)) / 0.46));
    let wear = ss(-0.45, -0.1, fb(uv * 22.0, vec2f(22.0), 261, 4));
    m.c = mix(m.c, vec3f(0.032, 0.115, 0.058), k * wear);
    let e = min(0.6 - abs(p.x), 0.5 - abs(p.y));
    if (e > 0.035 && e < 0.060) { m.c = mix(m.c, vec3f(0.42, 0.028, 0.026), wear); }
    let g = p - vec2f(0.0, -0.24);
    let ground = 1.0 - ss(0.008, 0.012, abs(g.y - 0.012 * sin(p.x * 24.0)));
    if (abs(p.x) < 0.44) { m.c = mix(m.c, vec3f(0.42, 0.028, 0.026), ground * wear); }
    let st = flake(p - vec2f(0.0, 0.385), 0.055) + flake(p - vec2f(-0.40, 0.33), 0.04) + flake(p - vec2f(0.40, 0.33), 0.04) + flake(p - vec2f(0.0, -0.345), 0.05) + flake(p - vec2f(-0.2, -0.345), 0.035) + flake(p - vec2f(0.2, -0.345), 0.035);
    m.c = mix(m.c, vec3f(0.42, 0.028, 0.026), sat(st) * wear);
    return m;
}

fn bake(l: u32, uv: vec2f) -> M {
    switch l {
        case 1u: { return log_wood(uv); }
        case 2u: {
            var m = wood(uv, vec3f(0.115, 0.053, 0.024), vec3f(0.345, 0.185, 0.090), 11.0, 0.35, 4, 20);
            let scuff = ss(0.1, 0.5, fb(uv * vec2f(14.0, 8.0), vec2f(14.0, 8.0), 21, 4));
            m.r = sat(m.r * 0.62 + scuff * 0.16); return m;
        }
        case 3u: { return wood(uv, vec3f(0.34, 0.235, 0.145), vec3f(0.66, 0.53, 0.385), 8.0, 0.5, 6, 25); }
        case 4u: { var m = wood(uv, vec3f(0.050, 0.021, 0.011), vec3f(0.235, 0.105, 0.050), 8.0, 0.0, 1, 30); m.r *= 0.62; return m; }
        case 5u: { return wood(uv, vec3f(0.225, 0.130, 0.065), vec3f(0.53, 0.365, 0.215), 10.0, 0.5, 3, 35); }
        case 6u: { return stone(uv); }
        case 7u: { return brick(uv); }
        case 8u: { return mortar(uv); }
        case 9u: { return tartan(uv); }
        case 10u: { return linen(uv); }
        case 11u: { return leather(uv); }
        case 12u: { return persian(uv); }
        case 13u: { return stripes(uv); }
        case 14u: { return jute(uv); }
        case 15u: { return knit(uv); }
        case 16u: { return bark(uv); }
        case 17u: { return paper_snow(uv); }
        case 18u: { return paper_stripe(uv); }
        case 19u: { return paper_trees(uv); }
        case 20u: { return brushed(uv); }
        case 21u: { return wicker(uv); }
        case 22u: { return snow_tex(uv); }
        case 23u: { return clock(uv); }
        case 24u: { return painting(uv); }
        case 25u: { return char_(uv); }
        case 26u: { return orn_snow(uv); }
        case 27u: { return orn_bands(uv); }
        case 28u: { return fur(uv); }
        case 29u: { return sign_(uv); }
        case 30u: { return orn_swirl(uv); }
        case 32u: { // brushed paint, rubbed through to the wood here and there
            let w = wood(uv, vec3f(0.225, 0.130, 0.065), vec3f(0.46, 0.31, 0.18), 10.0, 0.6, 2, 290);
            let strokes = fb(uv * vec2f(5.0, 120.0), vec2f(5.0, 120.0), 291, 3);
            let worn = ss(0.20, 0.34, fb(uv * vec2f(7.0, 16.0), vec2f(7.0, 16.0), 292, 5) + strokes * 0.12);
            let c = vec3f(0.92 + strokes * 0.16 + fb(uv * 4.0, vec2f(4.0), 293, 4) * 0.22);
            return M(mix(c, w.c, worn), mix(0.46, 0.75, worn), 0.5 + strokes * 0.10 - worn * 0.10, 1.0 - worn);
        }
        case 31u: { let s = gn(uv * vec2f(4.0, 260.0), vec2f(4.0, 260.0), 270); return M(vec3f(0.74, 0.66, 0.50) * (0.85 + 0.3 * s), 0.9, 0.5 + 0.3 * s, 0.0); }
        default: { let n = fb(uv * 40.0, vec2f(40.0), 280, 4); return M(vec3f(1.0 + n * 0.03), sat(0.5 + n * 0.06), 0.5 + n * 0.1, 1.0); }
    }
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(out_albedo));
    let m = bake(layer.x, (vec2f(id.xy) + 0.5) / size);
    // Square-root encoding keeps precision in the darks.
    textureStore(out_albedo, id.xy, vec4f(sqrt(clamp(m.c, vec3f(0.0), vec3f(1.0))), clamp(m.r, 0.03, 1.0)));
    textureStore(out_height, id.xy, vec4f(m.h, m.t, 0.0, 0.0));
}
