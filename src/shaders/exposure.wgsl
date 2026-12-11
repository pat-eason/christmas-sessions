//#include common
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> ev: vec4f;
@group(0) @binding(3) var t_depth: texture_depth_2d;
@compute @workgroup_size(1)
fn main() {
    let d = vec2i(textureDimensions(src)); var s = 0.0; var w = 0.0;
    for (var y = 0; y < d.y; y++) { for (var x = 0; x < d.x; x++) {
        let p = (vec2f(f32(x), f32(y)) + 0.5) / vec2f(d) * 2.0 - 1.0; let k = exp(-dot(p, p) * 0.9);
        // Windows may burn out; meter for the room.
        s += log2(clamp(lum(textureLoad(src, vec2i(x, y), 0).rgb), 0.004, 2.5)) * k; w += k;
    } }
    let avg = exp2(s / w);
    // Only partly compensate, so that night stays dark and day stays bright.
    let want = clamp(0.30 * pow(avg, -0.62), 0.22, 3.4);
    let rate = select(1.0 - exp(-g.misc.w * 1.6), 1.0, g.counts.z < 3u || ev.x <= 0.0);
    ev.x = mix(max(ev.x, 0.0), want, rate);
    // What the eye is looking at, as a vergence in diopters, for focusing.
    let c = vec2i(textureDimensions(t_depth)) / 2; var v = 0.0;
    for (var k = 0; k < 5; k++) {
        let o = vec2i(select(0, (k - 2) * 6, k != 2), select(0, (k - 2) * 6, k == 1 || k == 3));
        v += max(textureLoad(t_depth, c + o, 0), 0.0) / g.fwd.w / 5.0;
    }
    ev.y = mix(ev.y, v, select(1.0 - exp(-g.misc.w * 3.0), 1.0, g.counts.z < 3u));
}
