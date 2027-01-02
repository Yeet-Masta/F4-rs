// Draws the end of a limb that was cut, instead of the game's shaders that divide triangles further on the graphics card.
// The output depends on what the shader for pixels wants, so that part is added by the program.

struct End {
    /// Where the texture of the surface starts, and its size.
    texture: vec4<f32>,
    /// The direction out of the end, and how high the flesh is.
    outward: vec4<f32>,
    /// The other two axes of the bone, and how wide the picture of the flesh is.
    binormal: vec4<f32>,
    tangent: vec4<f32>,
    /// The middle of the flesh in the world.
    center: vec4<f32>,
    /// Where the parts of a corner are, in numbers of four bytes, and last how many it has.
    normal_at: u32, tangent_at: u32, texture_at: u32, color_at: u32, bones_at: u32, size: u32,
}

@group(0) @binding(2) var<uniform> end: End;
@group(0) @binding(9) var<uniform> bones_before: array<vec4<f32>, 768>;
@group(0) @binding(10) var<uniform> bones_now: array<vec4<f32>, 768>;
@group(0) @binding(12) var<uniform> frame: array<vec4<f32>, 47>;
@group(0) @binding(14) var<uniform> from_place: vec4<f32>;
override lead: f32 = 0.0;
@group(0) @binding(23) var height: texture_2d<f32>;
@group(0) @binding(151) var height_sampler: sampler;
@group(2) @binding(0) var<storage, read> corners: array<u32>;

/// What a corner of a small triangle has of those of the large one around it.
struct Corner {
    position: vec3<f32>,
    before: vec3<f32>,
    bitangent: vec3<f32>,
    tangent: vec3<f32>,
    normal: vec3<f32>,
    texture: vec2<f32>,
    color: vec4<f32>,
}

/// One row of the place of a bone for the camera, now or in the last frame.
///
/// The parts of a corner can add up to a little more than 1. Far from the middle of the world that would move it, if the
/// place of the camera was only taken off at the end.
fn bone_row(bone: u32, row: u32, is_before: bool) -> vec4<f32> {
    if is_before {
        return bones_before[bone + row] - vec4<f32>(0.0, 0.0, 0.0, frame[36][row]);
    }
    return bones_now[bone + row] - vec4<f32>(0.0, 0.0, 0.0, frame[35][row]);
}

/// From the shape to what the camera sees, for a corner that several bones move.
fn bone_place(bones: vec4<u32>, parts: vec4<f32>, is_before: bool) -> mat3x4<f32> {
    var rows: mat3x4<f32>;
    for (var row = 0u; row < 3u; row++) {
        rows[row] = bone_row(bones.x, row, is_before) * parts.x + bone_row(bones.y, row, is_before) * parts.y
            + bone_row(bones.z, row, is_before) * parts.z + bone_row(bones.w, row, is_before) * parts.w;
    }
    return rows;
}

fn direction(stored: vec3<f32>, place: mat3x4<f32>) -> vec3<f32> {
    return normalize(vec4<f32>(normalize(stored), 0.0) * place);
}

fn read_corner(number: u32) -> Corner {
    let start = number * end.size;
    let first = vec4<f32>(unpack2x16float(corners[start]), unpack2x16float(corners[start + 1u]));
    let normal = unpack4x8unorm(corners[start + end.normal_at]) * 2.0 - 1.0;
    let tangent = unpack4x8unorm(corners[start + end.tangent_at]) * 2.0 - 1.0;
    let skin = start + end.bones_at;
    let most = vec3<f32>(unpack2x16float(corners[skin]), unpack2x16float(corners[skin + 1u]).x);
    // The last bone has what the others leave.
    let parts = vec4<f32>(most, 1.0 - saturate(most.x + most.y + most.z));
    let numbers = vec4<u32>(unpack4x8unorm(corners[skin + 2u]) * 765.01);
    let now = bone_place(numbers, parts, false);
    var corner: Corner;
    corner.position = vec4<f32>(first.xyz, 1.0) * now;
    corner.before = vec4<f32>(first.xyz, 1.0) * bone_place(numbers, parts, true);
    corner.bitangent = direction(vec3<f32>(first.w, normal.w, tangent.w), now);
    corner.tangent = direction(tangent.xyz, now);
    corner.normal = direction(normal.xyz, now);
    corner.texture = unpack2x16float(corners[start + end.texture_at]) * end.texture.zw + end.texture.xy;
    // Corners without a color have 0 here, where their place is.
    let color = unpack4x8unorm(corners[start + end.color_at]);
    corner.color = select(vec4<f32>(pow(color.xyz, vec3<f32>(2.2)), color.w), vec4<f32>(1.0), end.color_at == 0u);
    return corner;
}

@vertex fn main(
    @location(0) numbers: vec3<u32>,
    @location(1) parts: vec3<f32>,
    @location(2) in_middle: vec3<f32>,
) -> Output {
    let a = read_corner(numbers.x);
    let b = read_corner(numbers.y);
    let c = read_corner(numbers.z);
    let center = end.center.xyz - frame[35].xyz;
    var position = mat3x3<f32>(
        select(a.position, center, in_middle.x != 0.0),
        select(b.position, center, in_middle.y != 0.0),
        select(c.position, center, in_middle.z != 0.0),
    ) * parts;
    // How much of a pixel is flesh, from the edge of the end to its middle.
    let flesh = dot(in_middle, parts);
    var picture = vec2<f32>(0.0);
    if any(in_middle != vec3<f32>(0.0)) {
        let offset = position - center;
        picture = vec2<f32>(dot(end.tangent.xyz, offset), dot(end.binormal.xyz, offset)) / end.center.w * 0.5 + 0.5;
        let bump = textureSampleLevel(height, height_sampler, picture, 0.0).x * 2.0 - 1.0;
        let level = position - dot(offset, end.outward.xyz) * end.outward.xyz;
        position = level + end.outward.xyz * bump * smoothstep(0.0, 0.25, flesh) * end.outward.w;
    }
    let bitangent = mat3x3<f32>(a.bitangent, b.bitangent, c.bitangent) * parts;
    let tangent = mat3x3<f32>(a.tangent, b.tangent, c.tangent) * parts;
    let normal = mat3x3<f32>(a.normal, b.normal, c.normal) * parts;
    let surface = mat3x3<f32>(bitangent, tangent, normal);
    let texture = mat3x2<f32>(a.texture, b.texture, c.texture) * parts;
    let color = mat3x4<f32>(a.color, b.color, c.color) * parts;
    let now = vec4<f32>(mat3x3<f32>(a.position, b.position, c.position) * parts, 1.0);
    let before = vec4<f32>(mat3x3<f32>(a.before, b.before, c.before) * parts, 1.0);
    let place = vec4<f32>(position, 1.0);
    var output: Output;
    output.position =
        vec4<f32>(dot(frame[8], place), dot(frame[9], place), dot(frame[10], place), dot(frame[11], place));
