//#include common
//#include sky
// Low-resolution panorama used by rays and by light sampling.
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var o: texture_storage_2d<rgba16float, write>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(o));
    textureStore(o, id.xy, vec4f(sky(sky_dir(uv), false), 1.0));
}
