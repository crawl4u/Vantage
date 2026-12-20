@group(0) @binding(0) var source: texture_2d<f32>;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

// The trail layer holds summed premultiplied copies, which can total more than full coverage; fold that back so a
// pixel several copies cover is solid, not over-bright.
@fragment
fn layer(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let summed = textureLoad(source, vec2<i32>(position.xy), 0);
    let coverage = min(summed.a, 1.0);
    return vec4<f32>(summed.rgb * (coverage / max(summed.a, 1.0e-4)), coverage);
}

// A plain copy: the filter itself is the blend state of the pass that draws it.
@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(source, vec2<i32>(position.xy), 0);
}
