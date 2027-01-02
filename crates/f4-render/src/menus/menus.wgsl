struct Backdrop {
    // Left, top, right and bottom, as shares of the menu.
    place: vec4<f32>,
    color: vec3<f32>,
    has_gradient: f32,
}

struct Layer {
    // Where the menu begins in the picture, in pixels.
    corner: vec2<f32>,
    // 1 for a glass, and 0 for a menu on the screen.
    is_glass: f32,
    backdrop_count: f32,
    opacity: f32,
    brightness: f32,
    // How much of what is behind it a backdrop hides.
    backdrop_opacity: f32,
    unused: f32,
    backdrops: array<Backdrop, 16>,
}

@group(0) @binding(0) var<uniform> layer: Layer;
@group(0) @binding(1) var menus: texture_2d<f32>;

// One triangle that covers the whole picture.
@vertex fn corner(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let place = vec2<f32>(f32(index << 1u & 2u), f32(index & 2u));
    return vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0);
}

// Colors are multiplied with how much they hide from here on.
fn backdrop(place: vec2<f32>) -> vec4<f32> {
    // The game's setting `fUIMaskRectEdgeSharpness`: an edge is as wide as the 800th part of the menu.
    const SHARPNESS: f32 = 800.0;
    var color = vec3<f32>(0.0);
    var solid = 0.0;
    for (var index = 0u; index < u32(layer.backdrop_count); index += 1u) {
        let one = layer.backdrops[index];
        let outside = max(one.place.xy - place, place - one.place.zw);
        var covered = saturate(1.0 - SHARPNESS * max(outside.x, outside.y));
        if one.has_gradient != 0.0 {
            covered *= saturate((place.y - one.place.y) / (one.place.w - one.place.y));
        }
        if covered > solid {
            color = one.color;
            solid = covered;
        }
    }
    return vec4<f32>(color, 1.0) * solid * layer.backdrop_opacity * layer.opacity;
}

@fragment fn pixel(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(menus));
    let inside = position.xy - layer.corner;
    if any(inside < vec2<f32>(0.0)) || any(inside >= size) { discard; }
    let menu = textureLoad(menus, vec2<u32>(inside), 0);
    if layer.is_glass == 0.0 { return menu; }

    // The glow around what is on a glass hides nothing, and so one does not see it there.
    let solid = menu.a * layer.opacity;
    let glass = vec4<f32>(menu.rgb * layer.brightness * solid, solid);
    return glass + backdrop(inside / size) * (1.0 - solid);
}
