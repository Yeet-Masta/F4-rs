// Light becomes colors as screens show them. Where nothing solid is, only what shines by itself covers what is behind.

@group(0) @binding(0) var light: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;

@vertex
fn corner(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // One triangle that is larger than the picture.
    let place = vec2<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    return vec4<f32>(place, 0.0, 1.0);
}

@fragment
fn pixel(@builtin(position) place: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(place.xy);
    let color = pow(clamp(textureLoad(light, pixel, 0).rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    let is_solid = textureLoad(depth, pixel, 0) > 0.0;
    let cover = select(max(color.r, max(color.g, color.b)), 1.0, is_solid);
    return vec4<f32>(color, cover);
}
