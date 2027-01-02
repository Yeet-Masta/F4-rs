//! Pixels that must have a certain color where a picture is blurred or bent.

use std::collections::HashMap;

use f4_core::maths::Transform;
use f4_formats::material::Tiling;
use f4_render::{
    Features, Frame,
    finish_pass::{
        Finish, FinishPass, SCREEN_FORMAT,
        bend::{BendPass, Directions, Look},
        focus::{BokehPass, FocusPass, Moment, WaterFog, shares},
        screens::look::{Change, Focus, RadialBlur},
    },
    frame::Fog,
    light::LIGHT_FORMAT,
    mesh::Pose,
    shader::{Program, Stage, translate},
};
use glam::{Vec2, Vec3, Vec4, Vec4Swizzles};
use wgpu::{util::DeviceExt, *};

use super::{
    card::{Card, with_shaders},
    scene::{FRUSTUM, ORIGIN, SIZE, Square, picture, view_from},
};

/// The colors of an image, once the commands are done.
fn colors(card: &Card, commands: CommandEncoder, image: &Texture) -> Vec<Vec3> {
    let small = |bits: u32, precision: u32| half::f16::from_bits((bits << (10 - precision)) as u16).to_f32();
    let color = |pixel: [u8; 4]| match image.format() {
        LIGHT_FORMAT => {
            let bits = u32::from_le_bytes(pixel);
            Vec3::new(small(bits & 0x7ff, 6), small(bits >> 11 & 0x7ff, 6), small(bits >> 22, 5))
        }
        _ => Vec4::from(pixel.map(|part| f32::from(part) / 255.0)).xyz(),
    };
    card.pixels(commands, image).into_iter().map(color).collect()
}

/// Where the middle of a pixel is in the picture, from 0 to 1 to the right and down.
fn place(index: usize) -> Vec2 {
    (Vec2::new((index as u32 % SIZE) as f32, (index as u32 / SIZE) as f32) + 0.5) / SIZE as f32
}

fn moment() -> Moment {
    Moment { view: view_from(Transform::IDENTITY), hour: 6.0, water: None }
}

/// Blurs a picture of red light, given as a formula for WGSL, in which everything is so far away.
fn blurred(
    card: &Card,
    pass: &FocusPass<'_>,
    [red, distance]: [&str; 2],
    change: &Change,
    moment: &Moment,
) -> Vec<Vec3> {
    let mut commands = card.commands();
    let light = card.paint(&mut commands, [SIZE; 2], LIGHT_FORMAT, &format!("vec4<f32>({red}, 0.25, 0.0, 1.0)"));
    let depth = card.paint_depth(&mut commands, [SIZE; 2], &depth_formula(distance));
    let done = pass.draw(&mut commands, light, &depth, (change, moment)).unwrap();
    colors(card, commands, &done)
}

fn depth_formula(distance: &str) -> String {
    let [near, far] = [FRUSTUM.near, FRUSTUM.far].map(|depth| format!("{depth:?}"));
    format!("{far} * (({distance}) - {near}) / (({distance}) * ({far} - {near}))")
}

/// What blur makes of a picture that only changes to the right, in one line.
fn blurred_line(line: &[f32], amount: f32) -> Vec<f32> {
    let at = |line: &[f32], index: i32| line[index.clamp(0, line.len() as i32 - 1) as usize];
    let small: Vec<f32> = line.chunks(4).map(|four| four.iter().sum::<f32>() / 4.0).collect();
    let shares = shares(amount);
    let middle = shares.len() as i32 / 2;
    let small: Vec<f32> = (0..small.len() as i32)
        .map(|index| (0..).zip(&shares).map(|(other, share)| at(&small, index + other - middle) * share).sum())
        .collect();
    let between = |place: f32| {
        let place = place / 4.0 - 0.5;
        let part = place - place.floor();
        at(&small, place.floor() as i32) * (1.0 - part) + at(&small, place.floor() as i32 + 1) * part
    };
    // Two places for each pixel, one to each side.
    (0..line.len())
        .map(|index| index as f32 + 0.5)
        .map(|middle| (between(middle - 1.0) + between(middle + 1.0)) / 2.0)
        .collect()
}

const EDGE: &str = "select(0.0, 1.0, place.x > 0.5)";

/// The line of [`EDGE`].
fn edge() -> Vec<f32> {
    (0..SIZE).map(|pixel| if pixel >= SIZE / 2 { 1.0 } else { 0.0 }).collect()
}

/// Checks the red of each pixel, and that the other colors stay.
#[track_caller]
fn check(shown: &[Vec3], tolerance: f32, red: impl Fn(Vec2, usize) -> f32) {
    for (index, &shown) in shown.iter().enumerate() {
        let red = red(place(index), index % SIZE as usize);
        let ours = Vec3::new(red, 0.25, 0.0);
        assert!(shown.abs_diff_eq(ours, tolerance), "{}: {ours} is not {shown}", place(index));
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn blur_mixes_what_is_near() {
    with_shaders(|card, groups, frame| {
        let pass = FocusPass::new(&card.device, groups, frame).unwrap();
        for amount in [0.0, 0.4, 1.0, 2.5, 7.0] {
            let change = Change { blur: amount, ..Change::default() };
            let shown = blurred(card, &pass, [EDGE, "100.0"], &change, &moment());
            let (sharp, soft) = (edge(), blurred_line(&edge(), amount));
            let part = amount.min(1.0);
            check(
                &shown,
                0.012,
                |_, x| if amount == 0.0 { sharp[x] } else { sharp[x] * (1.0 - part) + soft[x] * part },
            );
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn blur_goes_away_from_a_point() {
    with_shaders(|card, groups, frame| {
        let mut pass = FocusPass::new(&card.device, groups, frame).unwrap();
        let blur = RadialBlur {
            strength: 0.1,
            ramp_up: 8.0,
            start: 0.125,
            ramp_down: 4.0,
            down_start: 0.375,
            center: [0.25, 0.5],
        };
        for (level, steps) in [(0, 2), (1, 6), (2, 10)] {
            pass.settings.radial_level = level;
            let change = Change { radial_blur: blur, ..Change::default() };
            // So many stripes that each sample counts.
            let shown = blurred(card, &pass, ["0.25 + 0.2 * sin(place.x * 100.0)", "100.0"], &change, &moment());
            check(&shown, 0.015, |place, _| {
                let away = Vec2::from(blur.center) - place;
                let after = |start: f32, ramp: f32| {
                    let distance = (away.length() - start).max(0.0);
                    (1.0 - 1.0 / (ramp * distance + 1.0)) * blur.strength
                };
                let amount = (after(blur.start, blur.ramp_up) - after(blur.down_start, blur.ramp_down)).max(0.0);
                let reach = away.normalize() * amount;
                let border = 0.5 / SIZE as f32;
                let samples = (-steps..=steps).map(|step| {
                    let x = place.x + reach.x * step as f32 / steps as f32;
                    // Past the right border, a pixel takes its own color.
                    if x > 1.0 { place.x } else { x.clamp(border, 1.0 - border) }
                });
                samples.map(|x| 0.25 + 0.2 * (x * 100.0).sin()).sum::<f32>() / (2 * steps + 1) as f32
            });
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn everything_is_there_twice() {
    with_shaders(|card, groups, frame| {
        let pass = FocusPass::new(&card.device, groups, frame).unwrap();
        let change = Change { double_vision: 0.125, ..Change::default() };
        // At six, they are beside each other, and at twelve, above each other.
        for (hour, apart) in [(0.25, 0.125), (0.0, 0.0)] {
            let moment = Moment { hour, ..moment() };
            let shown = blurred(card, &pass, ["place.x * place.x", "100.0"], &change, &moment);
            check(&shown, 0.012, |place, _| {
                let sides = [place.x - apart, place.x + apart].map(|x| x.clamp(0.0, 1.0));
                sides.map(|x| x * x).iter().sum::<f32>() / 2.0
            });
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn what_is_out_of_focus_is_soft() {
    /// Near above, far below.
    const DISTANCES: &str = "select(900.0, 300.0, place.y < 0.5)";
    let focus = Focus { strength: 0.75, distance: 300.0, range: 1200.0, mode: 0.0, ..Focus::default() };
    with_shaders(|card, groups, frame| {
        let mut pass = FocusPass::new(&card.device, groups, frame).unwrap();
        let change = Change { focus, ..Change::default() };
        let (sharp, soft) = (edge(), blurred_line(&edge(), 3.0));
        // Bokeh comes later.
        let shown = blurred(card, &pass, [EDGE, DISTANCES], &change, &moment());
        check(&shown, 0.0, |_, x| sharp[x]);
        pass.settings.has_bokeh = false;
        let shown = blurred(card, &pass, [EDGE, DISTANCES], &change, &moment());
        check(&shown, 0.015, |place, x| {
            let amount = if place.y < 0.5 { 0.0 } else { 600.0 / 1200.0 * 0.75 };
            sharp[x] * (1.0 - amount) + soft[x] * amount
        });
        // Only what is near can be soft.
        let near = Change { focus: Focus { mode: 1.0, ..focus }, ..change };
        let shown = blurred(card, &pass, [EDGE, DISTANCES], &near, &moment());
        // What is just as far away as the focus can be a rounding error nearer. That is one step of the image's numbers.
        check(&shown, 1.0 / 128.0, |_, x| sharp[x]);

        let water = WaterFog { color: [0.0, 0.25, 0.0, 0.8], range: [300.0, 1500.0] };
        let moment = Moment { water: Some(water), ..moment() };
        let shown = blurred(card, &pass, [EDGE, DISTANCES], &near, &moment);
        check(&shown, 0.015, |place, x| sharp[x] * if place.y < 0.5 { 1.0 } else { 1.0 - 0.5 * 0.8 });
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn bright_points_become_spots() {
    /// A white point in the middle of each half, and a gray picture. The left half is in focus.
    const POINTS: &str =
        "select(0.1, 1.0, length((fract(place * vec2<f32>(2.0, 1.0)) - 0.5) * vec2<f32>(0.5, 1.0)) < 0.02)";
    with_shaders(|card, groups, frame| {
        let pass = BokehPass::new(&card.device, groups, frame).unwrap();
        let focus = Focus { strength: 1.0, distance: 100.0, range: 50.0, mode: 0.0, ..Focus::default() };
        let draw = |focus: &Focus, water| {
            let mut commands = card.commands();
            let picture =
                card.paint(&mut commands, [SIZE; 2], SCREEN_FORMAT, &format!("vec4<f32>(vec3<f32>({POINTS}), 1.0)"));
            let depth =
                card.paint_depth(&mut commands, [SIZE; 2], &depth_formula("select(2000.0, 100.0, place.x < 0.5)"));
            let moment = Moment { water, ..moment() };
            let shown = pass.draw(&mut commands, &picture, &depth, (focus, &moment)).unwrap();
            [colors(card, card.commands(), &picture), colors(card, commands, &shown)]
        };
        // The pictures are painted before they are read.
        let [_, before] = draw(&Focus { strength: 0.0, ..focus }, None);
        let [_, shown] = draw(&focus, None);
        let at = |x: u32, y: u32| (y * SIZE + x) as usize;
        let middle = SIZE / 2;
        for (index, (before, shown)) in before.iter().zip(&shown).enumerate() {
            let x = index as u32 % SIZE;
            // The left half stays as it is.
            assert!(x >= middle || before == shown, "{}: {before} is not {shown}", place(index));
        }
        // The point on the right spreads evenly: it is darker, and pixels around it are lighter.
        let spot = at(middle + middle / 2, middle);
        assert!(before[spot].x == 1.0 && shown[spot].x < 0.5, "{}", shown[spot]);
        let brighter = |range: std::ops::Range<u32>, side: u32| {
            range
                .filter(|&distance| {
                    let index = match side {
                        0 => spot + distance as usize,
                        1 => spot - distance as usize,
                        2 => spot + (distance * SIZE) as usize,
                        _ => spot - (distance * SIZE) as usize,
                    };
                    shown[index].x > 0.12
                })
                .count()
        };
        let reaches = [0, 1, 2, 3].map(|side| brighter(6..40, side));
        println!("the spot reaches {reaches:?} pixels to the right, left, down and up");
        assert!(reaches.iter().all(|reach| (3..20).contains(reach)), "{reaches:?}");
        // The light is still about as much.
        let sum = |picture: &[Vec3]| picture.iter().map(|color| color.x - before[at(middle + 2, 2)].x).sum::<f32>();
        assert!((sum(&shown) / sum(&before) - 1.0).abs() < 0.3, "{} of {}", sum(&shown), sum(&before));

        // Nothing far away is soft if only what is near can be.
        let [_, shown] = draw(&Focus { mode: 1.0, ..focus }, None);
        assert_eq!(shown, before);
        // Fog hides what is far away.
        let water = WaterFog { color: [0.0, 0.5, 0.0, 1.0], range: [100.0, 1000.0] };
        let [_, shown] = draw(&focus, Some(water));
        assert!(shown[at(middle + 2, 2)].abs_diff_eq(Vec3::new(0.0, 0.5, 0.0), 0.005));
        assert_eq!(shown[at(2, 2)], before[at(2, 2)]);
        // The border alone: softer the farther from the middle.
        let border = Focus { strength: 0.0, vignette_radius: 50.0, vignette_strength: 1.0, ..focus };
        let [_, shown] = draw(&border, None);
        let center = at(middle, middle);
        assert_eq!(shown[center], before[center]);
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn eyes_forget_the_light_of_another_place() {
    let finish = Finish {
        exposure: [100.0, 0.01],
        average: 1.0,
        adapt_speed: 3.0,
        toe: 0.01,
        bloom_threshold: 100.0,
        bloom_scale: 0.0,
        saturation: 1.0,
        brightness: 1.0,
        contrast: 1.0,
        tint: [0.0; 4],
    };
    with_shaders(|card, groups, frame| {
        let mut pass = FinishPass::new(&card.device, groups, frame).unwrap();
        // No time goes by between the pictures, so that the eye cannot get used to anything.
        let see = |pass: &mut FinishPass<'_>, light: f32| {
            let mut commands = card.commands();
            let image = card.paint(&mut commands, [SIZE; 2], LIGHT_FORMAT, &format!("vec4<f32>({light:?})"));
            let shown = pass.light(&mut commands, &image, (&finish, 0.0)).unwrap();
            colors(card, commands, &shown)[0].x
        };
        let in_daylight = see(&mut pass, 1.0);
        let then_in_the_dark = see(&mut pass, 0.1);
        pass.forget();
        let in_the_dark = see(&mut pass, 0.1);
        // Somebody who is used to the dark sees more there.
        assert!(then_in_the_dark < in_the_dark * 0.5, "{then_in_the_dark} and {in_the_dark}");
        assert!((in_daylight - in_the_dark).abs() < 0.1, "{in_daylight} and {in_the_dark}");
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn heat_bends_what_is_behind_it() {
    const STRENGTH: f32 = 0.5;
    /// How far away it is.
    const DISTANCE: f32 = 100.0;
    with_shaders(|card, groups, frame| {
        let pass = BendPass::new(&card.device, groups, frame).unwrap();
        let view = view_from(Transform::IDENTITY);
        frame.set(&card.queue, &Frame::still(&view, Fog::default()));
        // It covers the middle half of the picture to the sides, and is as high as the picture.
        let square = Square { middle: Vec3::X * DISTANCE, half: [25.0, 60.0], color: [0; 3], has_holes: false };
        let mesh = square.mesh(card);
        let at = Transform { translation: ORIGIN + square.middle, ..Transform::IDENTITY };
        // Red and green say where to: to the one side, and not up or down.
        let directions = picture(card, 1, vec![0, 128, 255, 255], false);
        let directions = Directions { texture: &directions, tiling: Tiling { u: false, v: false } };
        let look = Look {
            features: Features::REFRACTION,
            strength: STRENGTH,
            fade: 1.0,
            uv_offset: Vec2::ZERO,
            uv_scale: Vec2::ONE,
        };
        let draw = |look: &Look, distance: &str| {
            let mut commands = card.commands();
            let light = card.paint(&mut commands, [SIZE; 2], LIGHT_FORMAT, "vec4<f32>(place, 0.0, 1.0)");
            let depth =
                card.paint_depth(&mut commands, [SIZE; 2], &format!("0.01 + 0.99 * ({})", depth_formula(distance)));
            let thing = pass.prepare(&mesh, look, directions, (Pose::from(&at), &view)).unwrap();
            let bent = pass.draw(&mut commands, light, &depth, &view, &[thing]).unwrap();
            let shown = colors(card, commands, &bent);
            // Nothing moves up or down. Close to the border, the shader takes what is a little further inside.
            let inside = shown.iter().enumerate().filter(|&(index, _)| (0.15..0.85).contains(&place(index).y));
            let most = inside.map(|(index, color)| (color.y - place(index).y).abs()).fold(0.0, f32::max);
            assert!(most < 0.01, "{most}");
            shown.into_iter().map(|color| Vec3::new(color.x, 0.25, color.z)).collect::<Vec<_>>()
        };
        // From the game's shaders: how far a surface turns the view, and how much of that is used.
        let shift = (1.8 * 0.5) * 0.5 * STRENGTH * 0.125 * 2.0;
        let is_behind = |place: Vec2| (place.x - 0.5).abs() < 0.25;
        // A wall behind it is in the upper half only. Below, something is in front of it.
        let shown = draw(&look, "select(50.0, 1000.0, place.y < 0.5)");
        check(&shown, 0.01, |place, _| place.x - if is_behind(place) && place.y < 0.5 { shift } else { 0.0 });
        assert!(shift > 0.05);
        // Half as much is left of it far away.
        let shown = draw(&Look { fade: 0.5, ..look }, "1000.0");
        check(&shown, 0.01, |place, _| place.x - if is_behind(place) { shift / 2.0 } else { 0.0 });
        // Some things have a limit. Here, it leaves a tenth.
        let features = Features::REFRACTION | Features::REFRACTION_CLAMP;
        let shown = draw(&Look { features, strength: 1.5, ..look }, "1000.0");
        let shift = shift * 1.5 / STRENGTH / 10.0;
        check(&shown, 0.01, |place, _| place.x - if is_behind(place) { shift } else { 0.0 });

        const SIDE: u32 = 1024;
        let mut commands = card.commands();
        let light = card.paint(&mut commands, [SIDE; 2], LIGHT_FORMAT, "vec4<f32>(place, 0.0, 1.0)");
        let depth = card.paint_depth(&mut commands, [SIDE; 2], "1.0");
        card.time(commands);
        let mut commands = card.commands();
        let thing = pass.prepare(&mesh, &look, directions, (Pose::from(&at), &view)).unwrap();
        pass.draw(&mut commands, light, &depth, &view, &[thing]).unwrap();
        println!("bending: {:.1} ms for {SIDE} by {SIDE} pixels", card.time(commands) * 1000.0);
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn some_things_hide_those_that_bend_behind_them() {
    with_shaders(|card, groups, frame| {
        let pass = BendPass::new(&card.device, groups, frame).unwrap();
        let view = view_from(Transform::IDENTITY);
        frame.set(&card.queue, &Frame::still(&view, Fog::default()));
        // Two that fill the picture. The one in front is drawn first, and bends to the other side.
        let square = |ahead: f32| {
            Square { middle: Vec3::X * ahead, half: [ahead; 2], color: [0; 3], has_holes: false }.mesh(card)
        };
        let place = |ahead| Transform { translation: ORIGIN + Vec3::X * ahead, ..Transform::IDENTITY };
        let (meshes, places) = ([50.0, 100.0].map(square), [50.0, 100.0].map(place));
        let directions = [0, 255].map(|red| picture(card, 1, vec![0, 128, red, 255], false));
        let middle = |front: Features| {
            let mut commands = card.commands();
            let light = card.paint(&mut commands, [SIZE; 2], LIGHT_FORMAT, "vec4<f32>(place, 0.0, 1.0)");
            let depth = card.paint_depth(&mut commands, [SIZE; 2], "1.0");
            let things: Vec<_> = [front, Features::REFRACTION]
                .into_iter()
                .enumerate()
                .map(|(index, features)| {
                    let (uv_offset, uv_scale) = (Vec2::ZERO, Vec2::ONE);
                    let look = Look { features, strength: 0.5, fade: 1.0, uv_offset, uv_scale };
                    let tiling = Tiling { u: false, v: false };
                    let directions = Directions { texture: &directions[index], tiling };
                    pass.prepare(&meshes[index], &look, directions, (Pose::from(&places[index]), &view)).unwrap()
                })
                .collect();
            let bent = pass.draw(&mut commands, light, &depth, &view, &things).unwrap();
            colors(card, commands, &bent)[(SIZE / 2 * SIZE + SIZE / 2) as usize].x
        };
        let (hidden, seen) =
            (middle(Features::REFRACTION | Features::REFRACTION_WRITES_DEPTH), middle(Features::REFRACTION));
        assert!(hidden > 0.53 && seen < 0.47, "{hidden} and {seen}");
    });
}

/// Draws an image with a shader of the game for pixels, which reads some others.
fn run(
    card: &Card,
    commands: &mut CommandEncoder,
    code: &[u8],
    constants: &[[f32; 4]],
    images: &HashMap<u32, &Texture>,
) -> Texture {
    const CORNERS: &str = "\
struct Corner { @builtin(position) position: vec4<f32>, @location(1) place: vec4<f32> }
@vertex fn main(@builtin(vertex_index) corner: u32) -> Corner {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u));
    return Corner(vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0), vec4<f32>(place, 0.0, 1.0));
}";
    let translation = translate(&Program::read(code).unwrap(), 0).unwrap();
    let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(Stage::Pixel)).collect();
    let layout = card.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
    let pipeline_layout = card.device.create_pipeline_layout(&PipelineLayoutDescriptor {
        bind_group_layouts: &[None, Some(&layout)],
        ..PipelineLayoutDescriptor::default()
    });
    let bytes: Vec<u8> = constants.as_flattened().iter().flat_map(|number| number.to_le_bytes()).collect();
    let buffer = util::BufferInitDescriptor { label: None, contents: &bytes, usage: BufferUsages::UNIFORM };
    let buffer = card.device.create_buffer_init(&buffer);
    let sampler = card.device.create_sampler(&SamplerDescriptor::default());
    let views: HashMap<_, _> =
        images.iter().map(|(&slot, image)| (slot, image.create_view(&TextureViewDescriptor::default()))).collect();
    let entries: Vec<_> = translation
        .bindings
        .iter()
        .map(|binding| {
            let resource = match binding.layout(Stage::Pixel).ty {
                BindingType::Buffer { .. } => buffer.as_entire_binding(),
                BindingType::Sampler(_) => BindingResource::Sampler(&sampler),
                _ => BindingResource::TextureView(&views[&binding.slot]),
            };
            BindGroupEntry { binding: binding.number, resource }
        })
        .collect();
    let group = card.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &layout, entries: &entries });
    card.draw(commands, [SIZE; 2], LIGHT_FORMAT, [CORNERS, &translation.source], Some((&pipeline_layout, 1, &group)))
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn the_games_blur_of_movement_changes_nothing() {
    const MOTION_BLUR: usize = 135;
    with_shaders(|card, groups, _| {
        let [shader] = &groups[MOTION_BLUR].pixel[..] else { panic!("there are several") };
        // How strong it is, how much that counts, and from which difference on movement is another one. Then the part of
        // the image that is used, and the size of a pixel.
        for strength in [0.1, 10.0, 1000.0] {
            let constants = [[strength, strength, 70.0, 0.0], [1.0, 1.0, 1.0 / SIZE as f32, 1.0 / SIZE as f32]];
            let mut commands = card.commands();
            let formula = "vec4<f32>(fract(place.x * 16.0), fract(place.y * 16.0), 0.5, 1.0)";
            let light = card.paint(&mut commands, [SIZE; 2], LIGHT_FORMAT, formula);
            // Some of it moves by the whole picture.
            let movement = "vec4<f32>(place.x * 2.0 - 1.0, place.y * 0.5, 0.0, 1.0)";
            let movement = card.paint(&mut commands, [SIZE; 2], TextureFormat::Rg16Float, movement);
            let images = HashMap::from([(0, &light), (1, &movement)]);
            let shown = run(card, &mut commands, shader.code, &constants, &images);
            let shown = colors(card, commands, &shown);
            for (index, (shown, before)) in shown.iter().zip(colors(card, card.commands(), &light)).enumerate() {
                // It divides the color by a little more than 1.
                assert!(shown.abs_diff_eq(before, 0.02), "{}: {before} became {shown}", place(index));
            }
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe, and says how long each takes"]
fn blur_takes_some_time() {
    const SIDE: u32 = 1024;
    with_shaders(|card, groups, frame| {
        let (pass, bokeh) = (
            FocusPass::new(&card.device, groups, frame).unwrap(),
            BokehPass::new(&card.device, groups, frame).unwrap(),
        );
        let soft = Focus { strength: 1.0, distance: 100.0, range: 50.0, ..Focus::default() };
        let radial = RadialBlur { strength: 0.1, ramp_up: 8.0, center: [0.5; 2], ..RadialBlur::default() };
        let time = |change: Option<Change>| {
            let mut commands = card.commands();
            let format = if change.is_some() { LIGHT_FORMAT } else { SCREEN_FORMAT };
            let picture = card.paint(&mut commands, [SIDE; 2], format, "vec4<f32>(place, 0.5, 1.0)");
            let depth = card.paint_depth(&mut commands, [SIDE; 2], &depth_formula("2000.0"));
            card.time(commands);
            let mut commands = card.commands();
            match change {
                Some(change) => pass.draw(&mut commands, picture, &depth, (&change, &moment())),
                None => bokeh.draw(&mut commands, &picture, &depth, (&soft, &moment())),
            }
            .unwrap();
            card.time(commands) * 1000.0
        };
        let none = Change::default();
        println!("blur of everything: {:.1} ms", time(Some(Change { blur: 3.0, ..none })));
        println!("away from a point: {:.1} ms", time(Some(Change { radial_blur: radial, ..none })));
        println!("seen twice: {:.1} ms", time(Some(Change { double_vision: 0.1, ..none })));
        println!("spots of light: {:.1} ms, all for {SIDE} by {SIDE} pixels", time(None));
    });
}
