@group(0) @binding(0) var desktop: texture_2d<f32>;

@vertex
fn corner(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32(index & 1u), f32(index >> 1u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn pixel(@builtin(position) p: vec4f) -> @location(0) vec4f {
    return textureLoad(desktop, vec2i(p.xy), 0);
}
