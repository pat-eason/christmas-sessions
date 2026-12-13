//#include common
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var s_lin: sampler;
@group(0) @binding(2) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var below: texture_2d<f32>;

@compute @workgroup_size(8, 8)
fn down(@builtin(global_invocation_id) id: vec3u) {
    let ds = textureDimensions(dst); if (any(id.xy >= ds)) { return; }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(ds); let t = 1.0 / vec2f(textureDimensions(src));
    var c = vec3f(0.0); var w = 0.0;
    let K = array<vec3f, 13>(vec3f(0., 0., .125), vec3f(-1., -1., .125), vec3f(1., -1., .125), vec3f(-1., 1., .125), vec3f(1., 1., .125),
        vec3f(-2., -2., .03125), vec3f(2., -2., .03125), vec3f(-2., 2., .03125), vec3f(2., 2., .03125), vec3f(0., -2., .0625), vec3f(-2., 0., .0625), vec3f(2., 0., .0625), vec3f(0., 2., .0625));
    for (var i = 0; i < 13; i++) {
        // Bulbs are only a few pixels wide: keep enough of their energy for the
        // halo to carry, while still taming single-pixel sparkles.
        let s = min(textureSampleLevel(src, s_lin, uv + K[i].xy * t, 0.0).rgb, vec3f(300.0));
        let k = K[i].z / (1.0 + lum(s) * 0.012); c += s * k; w += k;
    }
    textureStore(dst, id.xy, vec4f(c / w, 1.0));
}
@compute @workgroup_size(8, 8)
fn up(@builtin(global_invocation_id) id: vec3u) { // `src` is this level, `below` the smaller one
    let ds = textureDimensions(dst); if (any(id.xy >= ds)) { return; }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(ds); let t = 1.2 / vec2f(textureDimensions(below));
    var c = textureSampleLevel(below, s_lin, uv, 0.0).rgb * 4.0;
    for (var i = 0; i < 4; i++) {
        let a = f32(i) * PI * 0.5;
        c += textureSampleLevel(below, s_lin, uv + vec2f(cos(a), sin(a)) * t, 0.0).rgb * 2.0;
        c += textureSampleLevel(below, s_lin, uv + vec2f(cos(a + PI * 0.25), sin(a + PI * 0.25)) * 1.414 * t, 0.0).rgb;
    }
    let mine = textureSampleLevel(src, s_lin, uv, 0.0).rgb;
    textureStore(dst, id.xy, vec4f(mix(mine, c / 16.0, 0.74), 1.0));
}
