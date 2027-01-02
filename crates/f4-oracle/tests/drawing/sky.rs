//! What is in the sky, next to a wall.

use f4_core::maths::Transform;
use f4_formats::{
    material::Surface,
    shader::{ShaderGroup, read_shaders},
};
use f4_render::{
    Features, FrameBuffer, View, draw_layers,
    geometry_pass::{GeometryPass, Targets},
    light::{LightPass, LightTargets, Sun},
    mesh::Mesh,
    sky_pass::{self, Kind, Look, SkyPass},
    surface,
};
use f4_scene::facing::Facing;
use glam::{Vec2, Vec3, Vec4, Vec4Swizzles};
use wgpu::{CommandEncoder, CommandEncoderDescriptor, Device, Queue};

use super::{
    COLORS, NIGHT, SIZE, frame_of, from_small, from_srgb, lights_of, pixels, prepare, processor, shaders, square,
    texture_with_holes, view_from,
};

/// How far everything in the sky is from the camera. The edges of the picture are half as far from its center.
const DISTANCE: f32 = 400.0;
const CAMERA: Vec3 = Vec3::new(700.0, 800.0, 900.0);
const EMISSIVE: Vec3 = Vec3::new(0.8, 0.5, 0.6);

/// Draws a wall that glows and hides the lower half of the sky.
fn draw_wall(
    (device, queue): (&Device, &Queue),
    groups: &[ShaderGroup<'_>],
    frame: &FrameBuffer,
    view: &View,
    commands: &mut CommandEncoder,
) -> (Targets, LightTargets) {
    let mut pass = GeometryPass::new(device, queue, groups, frame).unwrap();
    let mut light_pass = LightPass::new(device, groups, frame).unwrap();
    let look =
        surface::Look { emissive: EMISSIVE, ..surface::Look::new(Features::SPECULAR, &Surface::read(b"{}").unwrap()) };
    let wall = Mesh::new(device, &square(-Vec3::Y * 30.0, Vec3::Z * 60.0, Vec3::Y * 30.0, -Vec3::X));
    let place = Transform { translation: CAMERA + Vec3::X * 100.0, ..Transform::IDENTITY };
    let wall = prepare(device, queue, &mut pass, &wall, &look, &place);
    let targets = Targets::new(device, SIZE as u32, SIZE as u32);
    let images = LightTargets::new(device, SIZE as u32, SIZE as u32);
    let lights = lights_of(Sun { image_strength: 1.0, ..NIGHT }, Vec::new());
    pass.draw(commands, &targets, view, std::slice::from_ref(&wall));
    light_pass.draw(commands, &targets, &images, view, &lights, &[]).unwrap();
    (targets, images)
}

/// The place of a square that faces the camera, relative to it.
fn facing(view: &View, right: f32, up: f32) -> Transform {
    let place = Transform { translation: Vec3::new(DISTANCE, up, right), ..Transform::IDENTITY };
    Transform { rotation: Facing::Direction.turn(&place, view), ..place }
}

/// The color that the game's shaders give to something with a texture, and how much it hides.
fn seen(look: &Look, [red, green, blue, alpha]: [u8; 4]) -> (Vec3, f32) {
    let texel = Vec3::from([red, green, blue].map(from_srgb));
    let color = look.colors[0].xyz().powf(2.2) * texel;
    let (texel_alpha, alpha) = (f32::from(alpha) / 255.0, look.colors[0].w);
    match look.kind {
        Kind::Stars => (color * look.image_strength * 1.5, texel_alpha * alpha),
        Kind::Sun => (color * look.image_strength, texel_alpha.powf(2.2) * alpha),
        Kind::Glare => (color, 1.0),
        Kind::Dome | Kind::Clouds => (color * look.image_strength, texel_alpha * alpha),
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn walls_hide_the_sky_but_not_the_glare() {
    /// From the middle of a square to its sides, and to the middle of each of its quarters.
    const HALF: f32 = 30.0;
    const QUARTER: f32 = HALF / 2.0;
    const ALPHA: u8 = 200;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let view = view_from(&Transform { translation: CAMERA, ..Transform::IDENTITY });
    frame.set(&queue, &frame_of(view));
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    let (targets, images) = draw_wall((&device, &queue), &groups, &frame, &view, &mut commands);

    let look = |kind, color: [f32; 4]| {
        let colors = [color.into(), Vec4::ZERO, Vec4::ZERO];
        Look { kind, colors, offset: Vec2::ZERO, image_strength: 0.7 }
    };
    let dome = look(Kind::Dome, [0.5, 0.6, 0.8, 1.0]);
    let things = [
        (-120.0, look(Kind::Glare, [0.7, 0.5, 0.4, 0.3])),
        // Half a texture to the right.
        (-40.0, Look { offset: Vec2::new(0.5, 0.0), ..look(Kind::Clouds, [0.9, 0.7, 0.8, 0.6]) }),
        (40.0, look(Kind::Sun, [0.9, 0.8, 0.6, 0.7])),
        (120.0, look(Kind::Stars, [0.6, 0.7, 0.9, 0.8])),
    ];
    let texels = COLORS.map(|[red, green, blue]| [red, green, blue, ALPHA]);
    let texture = texture_with_holes(&device, &queue, texels, true);
    let mut pass = SkyPass::new(&device, &queue, &groups, &frame).unwrap();
    let [whole, part] = [DISTANCE, HALF].map(|half| sky_pass::square(&device, half));
    let mut layers = vec![pass.prepare(&whole, &dome, None, &facing(&view, 0.0, 0.0), &view).unwrap()];
    for (right, look) in &things {
        for up in [100.0, -100.0] {
            layers.push(pass.prepare(&part, look, Some(&texture), &facing(&view, *right, up), &view).unwrap());
        }
    }
    draw_layers(&mut commands, &images.image, &targets.depth, &layers);
    let [image] = pixels(&device, &queue, commands, [&images.image]);

    let sky = dome.colors[0].xyz().powf(2.2) * dome.image_strength;
    let wall = EMISSIVE.powf(2.2);
    let check = |right: f32, up: f32, expected: Vec3| {
        let [x, y] = [right, -up].map(|at| ((at / DISTANCE + 0.5) * SIZE as f32) as usize);
        let ours = from_small(image[y * SIZE + x]);
        // The image has 5 bits for blue, and loses what is below them each time that something is drawn.
        let is_close = (ours - expected).abs().cmple(expected / 16.0 + 0.005).all();
        assert!(is_close, "{ours} and {expected} at {right} {up}");
    };
    for right in [-80.0, 0.0, 80.0] {
        check(right, 100.0, sky);
        check(right, -100.0, wall);
    }
    for (right, look) in things {
        for (quarter, [to_right, to_top]) in
            [[-1.0, 1.0], [1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]].into_iter().enumerate()
        {
            let quarter = if look.kind == Kind::Clouds { quarter ^ 1 } else { quarter };
            let (color, alpha) = seen(&look, texels[quarter]);
            let over = |behind: Vec3| match look.kind {
                Kind::Clouds => behind.lerp(color, alpha),
                _ => behind + color * alpha,
            };
            let right = right + to_right * QUARTER;
            check(right, 100.0 + to_top * QUARTER, over(sky));
            let expected = if look.kind == Kind::Glare { over(wall) } else { wall };
            check(right, -100.0 + to_top * QUARTER, expected);
        }
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn suns_are_counted_where_nothing_hides_them() {
    /// A part of 0.04 of it counts in both directions, which has 14 pixels here.
    const HALF: f32 = 1100.0;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let view = view_from(&Transform { translation: CAMERA, ..Transform::IDENTITY });
    frame.set(&queue, &frame_of(view));
    // The second one is closer than the wall, which hides it all the same.
    let suns = [1.0, 0.125].map(|closer| (closer, sky_pass::square(&device, HALF * closer)));
    let mut pass = SkyPass::new(&device, &queue, &groups, &frame).unwrap();
    let places = [(80.0, 14 * 14), (0.0, 14 * 7), (-80.0, 0)];
    for ((up, expected), (closer, sun)) in places.into_iter().flat_map(|place| suns.iter().map(move |sun| (place, sun)))
    {
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let (targets, _) = draw_wall((&device, &queue), &groups, &frame, &view, &mut commands);
        let place = facing(&view, 0.0, up);
        let place = Transform { translation: place.translation * *closer, ..place };
        let image = pass.draw_visible_sun(&mut commands, sun, &place, &view, &targets.depth).unwrap();
        let [image] = pixels(&device, &queue, commands, [&image]);
        let count = |color: u8| image.iter().filter(|[red, green, blue, _]| [red, green, blue] == [&color; 3]).count();
        assert_eq!([count(0), count(255)], [expected, SIZE * SIZE - expected], "at {up}, {closer}");
    }
}
