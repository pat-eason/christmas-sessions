// Height to tangent-space normal (xy), cavity occlusion (z) and tint mask (w).
@group(0) @binding(0) var height: texture_2d<f32>;
@group(0) @binding(1) var out_normal: texture_storage_2d<rgba8unorm, write>;

fn h(p: vec2i, n: i32) -> f32 { return textureLoad(height, ((p % n) + n) % n, 0).x; }

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let n = i32(textureDimensions(height).x);
    let p = vec2i(id.xy);
    let c = textureLoad(height, p, 0);
    let dx = h(p + vec2i(1, 0), n) - h(p - vec2i(1, 0), n);
    let dy = h(p + vec2i(0, 1), n) - h(p - vec2i(0, 1), n);
    let g = clamp(vec2f(-dx, -dy) * 3.2, vec2f(-1.0), vec2f(1.0));
    var avg = 0.0;
    for (var i = 0; i < 12; i++) {
        let a = f32(i) * 2.399963; let r = 2.0 + f32(i) * 0.9;
        avg += h(p + vec2i(vec2f(cos(a), sin(a)) * r), n);
    }
    let cavity = clamp(1.0 - (avg / 12.0 - c.x) * 2.6, 0.25, 1.0);
    textureStore(out_normal, p, vec4f(g * 0.5 + 0.5, cavity, clamp(c.y, 0.0, 1.0)));
}
