//! Finished pictures.

use f4_formats::shader::read_shaders;
use f4_formats::texture::{Format, Texture};
use f4_render::{
    FrameBuffer,
    finish_pass::{Finish, FinishPass},
    light::LIGHT_FORMAT,
    texture::color_table,
};
use glam::{Vec2, Vec3};
use wgpu::{
    CommandEncoderDescriptor, Device, Extent3d, Queue, TexelCopyBufferLayout, TextureDescriptor, TextureDimension,
    TextureUsages,
};

use super::{SIZE, pixels, processor, shaders};

/// How many pixels an image of a quarter of the size has in each direction.
const SMALL: usize = SIZE / 4;

/// How bright the eye sees a color.
const EYE: Vec3 = Vec3::new(0.2125, 0.7154, 0.0721);

/// Puts light into an image. Its numbers must be those that the format can have.
fn image(device: &Device, queue: &Queue, light: &[Vec3]) -> wgpu::Texture {
    let size = Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 };
    let image = device.create_texture(&TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: LIGHT_FORMAT,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let number = |value: f32, precision: u32| {
        /// Numbers with 32 bits have 23 bits behind the binary point, and larger exponents.
        const BIAS: u32 = 127 - 15;
        (value.to_bits() >> (23 - precision)) - (BIAS << precision)
    };
    let bits = |light: &Vec3| number(light.x, 6) | number(light.y, 6) << 11 | number(light.z, 5) << 22;
    let data: Vec<_> = light.iter().flat_map(|light| bits(light).to_le_bytes()).collect();
    let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE as u32 * 4), rows_per_image: None };
    queue.write_texture(image.as_image_copy(), &data, layout, size);
    image
}

/// The light that spreads to a small pixel, by its place.
fn spread(small: &[Vec3], finish: &Finish) -> Vec<Vec3> {
    let weight = |distance: i32| (-2.0 * (distance as f32 / 7.0).powi(2)).exp();
    let sum: f32 = (-7..=7).map(weight).sum();
    let bright = |x: usize, y: usize| {
        (small[y * SMALL + x] - Vec3::splat(finish.bloom_threshold)).max(Vec3::ZERO) * finish.bloom_scale
    };
    let near = |place: usize, distance: i32| (place as i32 + distance).clamp(0, SMALL as i32 - 1) as usize;
    let all = || (-7..=7).flat_map(|down| (-7..=7).map(move |right| (right, down)));
    let light = |x: usize, y: usize| -> Vec3 {
        all().map(|(right, down)| bright(near(x, right), near(y, down)) * weight(right) * weight(down)).sum()
    };
    (0..SMALL * SMALL).map(|index| light(index % SMALL, index / SMALL) / (sum * sum)).collect()
}

/// What is between the small pixels at a pixel of the picture.
fn between(small: &[Vec3], x: usize, y: usize) -> Vec3 {
    let place = (Vec2::new(x as f32, y as f32) + 0.5) / 4.0 - 0.5;
    let (whole, part) = (place.floor(), place - place.floor());
    let at = |right: f32, down: f32| {
        let place = (whole + Vec2::new(right, down)).clamp(Vec2::ZERO, Vec2::splat(SMALL as f32 - 1.0));
        small[place.y as usize * SMALL + place.x as usize]
    };
    at(0.0, 0.0).lerp(at(1.0, 0.0), part.x).lerp(at(0.0, 1.0).lerp(at(1.0, 1.0), part.x), part.y)
}

/// The color of a pixel for the light in it, where a picture has this brightness on average.
fn color(light: Vec3, average: f32, finish: &Finish) -> Vec3 {
    let [most, least] = finish.exposure;
    let factor = (finish.average / (average + 0.001)).max(least).min(most);
    // The curve that John Hable made for films, with his numbers. The last is for what becomes white.
    let curve = |light: Vec3| {
        let [shoulder, linear, angle, strength, toe, toe_end] = [0.15, 0.5, 0.1, 0.2, finish.toe, 0.3];
        let above = light * (light * shoulder + angle * linear) + strength * toe;
        let below = light * (light * shoulder + linear) + strength * toe_end;
        above / below - toe / toe_end
    };
    const WHITE: f32 = 11.2;
    let light = curve(light * factor * 2.0) / curve(Vec3::splat(WHITE));
    let gray = Vec3::splat(light.dot(EYE));
    let light = gray.lerp(light, finish.saturation);
    let [amount, tint @ ..] = finish.tint;
    let light = light.lerp(gray * Vec3::from(tint), amount) * finish.brightness;
    let light = Vec3::splat(average).lerp(light, finish.contrast);
    light.max(Vec3::ZERO).powf(1.0 / 2.2)
}

/// A table that exchanges red and blue.
fn exchange() -> Texture {
    let steps = (0..16 * 256).map(|index| [index / 16 % 16, index / 256, index % 16].map(|step| step as u8 * 17));
    // Files have blue first.
    let data = steps.flat_map(|[blue, green, red]| [red, green, blue, 0xff]).collect();
    Texture { width: 256, height: 16, levels: 1, sides: 1, format: Format::Bgra8, data }
}

#[test]
#[ignore = "needs the game's files"]
fn finished_pictures_look_as_computed() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let new_pass = || FinishPass::new(&device, &groups, &FrameBuffer::new(&device)).unwrap();
    let dim = Finish {
        exposure: [8.0, 0.5],
        average: 0.25,
        adapt_speed: 3.0,
        toe: 0.01,
        bloom_threshold: 1.0,
        bloom_scale: 4.0,
        saturation: 0.7,
        brightness: 1.2,
        contrast: 1.1,
        tint: [0.25, 0.9, 0.5, 0.3],
    };
    let too_dark = Finish { exposure: [1.5, 0.5], toe: 7.0, ..dim };
    let too_bright = Finish { exposure: [8.0, 5.0], contrast: 0.8, ..dim };
    // A wall with a lamp away from the middle, and with one side that is darker.
    let light: Vec<_> = (0..SIZE * SIZE)
        .map(|index| match (index % SIZE, index / SIZE) {
            (9..15, 41..44) => Vec3::new(16.0, 8.0, 4.0),
            (48.., _) => Vec3::new(0.0625, 0.03125, 0.125),
            _ => Vec3::new(0.125, 0.25, 0.0625),
        })
        .collect();
    let small: Vec<Vec3> = (0..SMALL * SMALL)
        .map(|index| {
            let start = (index / SMALL * SIZE + index % SMALL) * 4;
            let pixels = (0..4).flat_map(|row| &light[start + row * SIZE..][..4]);
            pixels.sum::<Vec3>() / 16.0
        })
        .collect();
    let average = small.iter().map(|light| light.dot(EYE)).sum::<f32>() / small.len() as f32;
    let image = image(&device, &queue, &light);

    let exchange = exchange();
    for (finish, table) in [(dim, None), (too_dark, None), (too_bright, None), (dim, Some(&exchange))] {
        let colors = color_table(&device, &queue, table);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let shown = new_pass().draw(&mut commands, &image, (&finish, 0.0), &colors).unwrap();
        let [shown] = pixels(&device, &queue, commands, [&shown]);

        let expected = Finish { toe: if finish.toe > 1.0 { 0.02 } else { finish.toe }, ..finish };
        let bloom = spread(&small, &expected);
        for (index, shown) in shown.iter().enumerate() {
            let light = light[index] + between(&bloom, index % SIZE, index / SIZE);
            let ours = color(light, average, &expected);
            let ours = if table.is_some() { Vec3::new(ours.z, ours.y, ours.x) } else { ours };
            let shown = Vec3::new(shown[0].into(), shown[1].into(), shown[2].into()) / 255.0;
            let difference = (ours.min(Vec3::ONE) - shown).abs().max_element();
            assert!(difference < 0.015, "{finish:?}: {}, {}: {ours} is not {shown}", index % SIZE, index / SIZE);
        }
    }
}

#[test]
#[ignore = "needs the game's files"]
fn eyes_get_used_to_light() {
    /// The part of the way that the eye gets in a tenth of a second.
    const PART: f32 = 0.271;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let finish = Finish {
        exposure: [100.0, 0.01],
        average: 0.25,
        adapt_speed: 10.0,
        toe: 0.01,
        bloom_threshold: 100.0,
        bloom_scale: 0.0,
        saturation: 1.0,
        brightness: 1.0,
        contrast: 1.0,
        tint: [0.0; 4],
    };
    let colors = color_table(&device, &queue, None);
    let mut pass = FinishPass::new(&device, &groups, &FrameBuffer::new(&device)).unwrap();
    // The middle of the pictures is as bright as the rest.
    let [dark, bright] = [0.1, 0.4].map(|light| (light, image(&device, &queue, &[Vec3::splat(light); SIZE * SIZE])));
    let mut used_to = dark.0;
    for ((light, image), seconds, part) in
        [(&dark, 0.0, 0.0), (&bright, 0.0, 0.0), (&bright, 0.1, PART), (&bright, 0.1, PART), (&dark, 100.0, 1.0)]
    {
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let shown = pass.draw(&mut commands, image, (&finish, seconds), &colors).unwrap();
        let [shown] = pixels(&device, &queue, commands, [&shown]);
        used_to += (light - used_to) * part;
        let ours = color(Vec3::splat(*light), used_to, &finish).min(Vec3::ONE).x;
        let shown = f32::from(shown[SIZE * SIZE / 2][0]) / 255.0;
        assert!((ours - shown).abs() < 0.01, "{light} after {seconds}: {ours} is not {shown}");
    }
}
