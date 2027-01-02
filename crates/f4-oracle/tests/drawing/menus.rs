//! Menus over the picture.

use std::{env, ffi::c_void, sync::Mutex, time::Instant};

use f4_core::random::Random;
use f4_flash::{Canvas, Flash, Shared, Wanted};
use f4_formats::shader::{Shader, read_shaders};
use f4_oracle::{
    game::{Game, game},
    scaleform::{FRAME, Files, MENUS},
};
use f4_render::{
    FrameBuffer,
    finish_pass::screens::{
        self, Monitor, PipBoyColors, ScreenEffects,
        glass::{GlassLook, GlassPass, Panel},
    },
    menus::{
        Backdrop, GlassView, KeptGlass, KeptMonitor, Layer, MOST_BACKDROPS, MenuPass, OnGlass, OnMonitor, Sheet,
        monitor::{Habits, OldMonitor},
        part_of,
    },
    shader::{BindingKind, Program, Stage, Translation, translate},
};
use f4_scene::wind::Noise;
use proptest::prelude::*;
use wgpu::{util::DeviceExt, *};

use super::{SIZE, pixels, processor, shaders, wait};

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const SIDE: u32 = SIZE as u32;

fn view(image: &Texture) -> TextureView {
    image.create_view(&TextureViewDescriptor::default())
}

/// A picture with these pixels that one can draw into.
fn picture(
    [width, height]: [u32; 2],
    (device, queue): (&Device, &Queue),
    color: impl Fn(u32, u32) -> [u8; 4],
) -> Texture {
    let size = Extent3d { width, height, depth_or_array_layers: 1 };
    let image = device.create_texture(&TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage: TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_DST
            | TextureUsages::COPY_SRC
            | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let data: Vec<u8> = (0..width * height).flat_map(|index| color(index % width, index / width)).collect();
    let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None };
    queue.write_texture(image.as_image_copy(), &data, layout, size);
    image
}

/// The world behind menus.
fn world(x: u32, y: u32) -> [u8; 4] {
    [(x * 4) as u8, (y * 4) as u8, 90, 255]
}

/// Something of each kind: clear, light that hides nothing, and all degrees in between.
fn on_glass(x: u32, y: u32) -> [u8; 4] {
    [(y * 3) as u8, 200, (255 - x * 3) as u8, if y < 8 { 0 } else { (x * 4) as u8 }]
}

/// A pipeline for a shader of the game for pixels, which covers the whole picture with it.
fn pipeline_for(device: &Device, translation: &Translation, layout: &BindGroupLayout) -> RenderPipeline {
    /// Places in the texture, and no fog.
    const CORNERS: &str = "\
struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(1) place: vec4<f32>,
    @location(2) direction: vec4<f32>,
    @location(3) fog: vec4<f32>,
    @location(4) light: vec4<f32>,
}
@vertex fn main(@builtin(vertex_index) corner: u32) -> Corner {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u));
    let position = vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0);
    return Corner(position, vec4<f32>(place, 1.0, place.y), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
}";
    let module = |source: &str| {
        let source = ShaderSource::Wgsl(source.to_owned().into());
        device.create_shader_module(ShaderModuleDescriptor { label: None, source })
    };
    let component = BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    };
    let blend = Some(BlendState { color: component, alpha: component });
    let compilation_options = PipelineCompilationOptions::default();
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: Some(&device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[None, Some(layout)],
            ..PipelineLayoutDescriptor::default()
        })),
        vertex: VertexState {
            module: &module(CORNERS),
            entry_point: None,
            compilation_options: compilation_options.clone(),
            buffers: &[],
        },
        fragment: Some(FragmentState {
            module: &module(&translation.source),
            entry_point: None,
            compilation_options,
            targets: &[Some(ColorTargetState { format: FORMAT, blend, write_mask: ColorWrites::ALL })],
        }),
        primitive: PrimitiveState::default(),
        depth_stencil: None,
        multisample: MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The buffer of a constant, its number, and its value.
type Constant = (u32, usize, Vec<f32>);

/// Runs a shader of the game for all pixels, as it is when a flat glass fills the picture.
fn run_games_shader(
    (device, commands): (&Device, &mut CommandEncoder),
    shader: &Shader<'_>,
    (constants, textures): (&[Constant], &[(u32, &TextureView)]),
    to: &TextureView,
) {
    const UNUSED: u8 = 0xff;
    let translation = translate(&Program::read(shader.code).unwrap(), 0).unwrap();
    let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(Stage::Pixel)).collect();
    let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
    let pipeline = pipeline_for(device, &translation, &layout);
    let buffer = |slot: u32, size: u32| {
        let mut numbers = vec![0.0_f32; size as usize * 4];
        for (_, constant, values) in constants.iter().filter(|(place, ..)| *place == slot) {
            let place = shader.constants[*constant];
            assert_ne!(place, UNUSED, "the shader has no constant {constant}");
            numbers[usize::from(place)..][..values.len()].copy_from_slice(values);
        }
        let contents: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
        device.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: &contents,
            usage: BufferUsages::UNIFORM,
        })
    };
    let buffers: Vec<_> = translation
        .bindings
        .iter()
        .map(|binding| match binding.kind {
            BindingKind::Constants(size) => Some(buffer(binding.slot, size)),
            _ => None,
        })
        .collect();
    let sampler = device.create_sampler(&SamplerDescriptor::default());
    let entries: Vec<_> = translation
        .bindings
        .iter()
        .zip(&buffers)
        .map(|(binding, buffer)| {
            let resource = match (binding.kind, buffer) {
                (_, Some(buffer)) => buffer.as_entire_binding(),
                (BindingKind::Texture { .. }, _) => {
                    let texture = textures.iter().find(|(slot, _)| *slot == binding.slot).unwrap();
                    BindingResource::TextureView(texture.1)
                }
                _ => BindingResource::Sampler(&sampler),
            };
            BindGroupEntry { binding: binding.number, resource }
        })
        .collect();
    let group = device.create_bind_group(&BindGroupDescriptor { label: None, layout: &layout, entries: &entries });
    let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: to,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
        })],
        ..RenderPassDescriptor::default()
    });
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(1, &group, &[]);
    pass.draw(0..3, 0..1);
}

/// The buffers of effects, and the constants in them.
mod place {
    pub const TECHNIQUE: u32 = 0;
    pub const MATERIAL: u32 = 1;
    pub const GEOMETRY: u32 = 2;
    pub const COLOR_OF_OBJECT: usize = 0;
    pub const ALPHA_TEST: usize = 1;
    pub const COLOR: usize = 18;
    pub const SCREEN: usize = 22;
    pub const BACKDROPS: usize = 23;
    pub const BACKDROP_PLACES: usize = 24;
    pub const BACKDROP_COLORS: usize = 25;
}

/// What the game draws for a glass: first the backdrops, and then the menus.
fn draw_as_the_game(
    (device, queue, commands): (&Device, &Queue, &mut CommandEncoder),
    shaders: &[Shader<'_>],
    menus: &Texture,
    glass: &GlassView<'_>,
    to: &TextureView,
) {
    /// The technique of a screen and that of backdrops, both for colors that are multiplied with how solid they are.
    const SCREEN: u32 = 0x4010_0004;
    const BACKDROPS: u32 = 0x4800_0004;
    /// How solid the material of backdrops is.
    const SHADOW: f32 = 0.75;
    let &GlassView { opacity, brightness, backdrops } = glass;
    let find = |number| shaders.iter().find(|shader| shader.number == number).unwrap();
    let material = |alpha| {
        [
            (place::MATERIAL, place::COLOR, vec![1.0, 1.0, 1.0, alpha]),
            (place::GEOMETRY, place::COLOR_OF_OBJECT, vec![1.0; 4]),
            (place::GEOMETRY, place::ALPHA_TEST, vec![0.0, 1.0]),
        ]
    };
    let [white, black] = [[255; 4], [0; 4]].map(|color| view(&picture([1; 2], (device, queue), |_, _| color)));
    if !backdrops.is_empty() {
        // One with a gradient has its left side turned around.
        let places = backdrops.iter().flat_map(|backdrop| {
            let ([left, right], [top, bottom]) = (backdrop.sides, backdrop.ends);
            [if backdrop.has_gradient { -left } else { left }, top, right, bottom]
        });
        // The shader takes the color of the first for all.
        let [red, green, blue] = backdrops[0].color;
        let constants = [
            (place::TECHNIQUE, place::BACKDROPS, vec![backdrops.len() as f32, 800.0, 1.0, opacity]),
            (place::TECHNIQUE, place::BACKDROP_PLACES, places.collect()),
            (place::TECHNIQUE, place::BACKDROP_COLORS, vec![red, green, blue, 0.0]),
        ];
        let constants: Vec<_> = constants.into_iter().chain(material(SHADOW)).collect();
        run_games_shader((device, commands), find(BACKDROPS), (&constants, &[(0, &white)]), to);
    }
    let screen = (place::TECHNIQUE, place::SCREEN, vec![1.0, 1.0, opacity, brightness]);
    let constants: Vec<_> = [screen].into_iter().chain(material(1.0)).collect();
    run_games_shader((device, commands), find(SCREEN), (&constants, &[(0, &black), (6, &view(menus))]), to);
}

/// Fails if a part of a pixel differs by more than this.
#[track_caller]
fn check(ours: &[[u8; 4]], theirs: &[[u8; 4]], most: u8) {
    for (index, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        let is_close = ours.iter().zip(theirs).all(|(ours, theirs)| ours.abs_diff(*theirs) <= most);
        assert!(is_close, "{}, {}: {ours:?} is not {theirs:?}", index % SIZE, index / SIZE);
    }
}

const COLOR: [f32; 3] = [0.1, 0.3, 0.05];

fn backdrop(sides: [f32; 2], ends: [f32; 2]) -> Backdrop {
    Backdrop { sides, ends, color: COLOR, has_gradient: false }
}

#[test]
#[ignore = "needs the game's files"]
fn glass_looks_as_with_the_games_shaders() {
    /// Where the 20th pixel has its middle.
    const MIDDLE: f32 = 20.5 / SIZE as f32;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let pass = MenuPass::new(&device, FORMAT);
    let size = [SIDE; 2];
    let menus = picture(size, (&device, &queue), on_glass);

    let two = [backdrop([0.125, 0.5], [0.25, 0.5]), backdrop([0.25, 0.75], [0.375, 0.875])];
    // Their edges are so close to the middle of pixels that these are only covered in part.
    let soft = [
        backdrop([MIDDLE + 0.0005, 0.9], [0.1, 0.4]),
        backdrop([0.0, MIDDLE - 0.0003], [0.5, 0.6]),
        backdrop([0.4, 0.6], [0.7, 0.75 + 0.5 / SIZE as f32 - 0.001]),
    ];
    let gradient = [
        Backdrop { has_gradient: true, ..backdrop([0.25, 1.0], [0.5, 1.0]) },
        // Not beside the other, see the next test.
        backdrop([0.0, 0.5], [0.0, 0.25]),
    ];
    let most: Vec<_> = (0..MOST_BACKDROPS)
        .map(|index| index as f32 / MOST_BACKDROPS as f32)
        .map(|start| backdrop([start, start + 0.03], [start, 1.0]))
        .collect();
    let plain = GlassView::default();
    for glass in [
        plain,
        GlassView { opacity: 0.4, brightness: 1.5, ..plain },
        GlassView { backdrops: &two[..1], ..plain },
        GlassView { opacity: 0.6, brightness: 0.5, backdrops: &two },
        GlassView { backdrops: &soft, ..plain },
        GlassView { opacity: 0.8, backdrops: &gradient, ..plain },
        GlassView { backdrops: &most, ..plain },
    ] {
        let [ours, theirs] = [(); 2].map(|()| picture(size, (&device, &queue), world));
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.lay_over(&mut commands, &view(&ours), &[Layer::Glass(&menus, glass)]);
        draw_as_the_game((&device, &queue, &mut commands), &groups[4].pixel, &menus, &glass, &view(&theirs));
        let [ours, theirs] = pixels(&device, &queue, commands, [&ours, &theirs]);
        // The game's picture is rounded to whole numbers after each of its two shaders, and ours once.
        check(&ours, &theirs, 2);
        let world: Vec<_> = (0..SIDE * SIDE).map(|index| world(index % SIDE, index / SIDE)).collect();
        assert_ne!(ours, world);
    }
}

#[test]
#[ignore = "needs a driver for Vulkan"]
fn backdrops_have_their_own_color_and_gradient() {
    let (device, queue) = processor();
    let pass = MenuPass::new(&device, FORMAT);
    let size = [SIDE; 2];
    let clear = picture(size, (&device, &queue), |_, _| [0; 4]);
    let to = picture(size, (&device, &queue), |_, _| [0, 0, 0, 255]);
    let half = |sides, color, has_gradient| Backdrop { sides, ends: [0.0, 1.0], color, has_gradient };
    let backdrops = [half([0.0, 0.5], [1.0, 0.0, 0.0], true), half([0.5, 1.0], [0.0, 1.0, 0.0], false)];
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    let glass = GlassView { backdrops: &backdrops, ..GlassView::default() };
    pass.lay_over(&mut commands, &view(&to), &[Layer::Glass(&clear, glass)]);
    let [shown] = pixels(&device, &queue, commands, [&to]);
    for (row, colors) in shown.chunks(SIZE).enumerate() {
        let solid = 0.75 * 255.0;
        let red = ((row as f32 + 0.5) / SIZE as f32 * solid).round() as u8;
        check(&colors[10..11], &[[red, 0, 0, 255]], 1);
        check(&colors[50..51], &[[0, solid as u8, 0, 255]], 1);
    }

    // There is room for so many, and the next one is left out.
    let blue = half([0.0, 1.0], [0.0, 0.0, 1.0], false);
    let nowhere = half([2.0, 3.0], [1.0; 3], false);
    for (place, expected) in [(MOST_BACKDROPS - 1, 191), (MOST_BACKDROPS, 0)] {
        let mut backdrops = [nowhere; MOST_BACKDROPS + 1];
        backdrops[place] = blue;
        let to = picture(size, (&device, &queue), |_, _| [0, 0, 0, 255]);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let glass = GlassView { backdrops: &backdrops, ..GlassView::default() };
        pass.lay_over(&mut commands, &view(&to), &[Layer::Glass(&clear, glass)]);
        let [shown] = pixels(&device, &queue, commands, [&to]);
        check(&shown[..1], &[[0, 0, expected, 255]], 1);
    }
}

#[test]
#[ignore = "needs a driver for Vulkan"]
fn menus_on_the_screen_lie_over_each_other() {
    let (device, queue) = processor();
    let pass = MenuPass::new(&device, FORMAT);
    let to = picture([SIDE; 2], (&device, &queue), |_, _| [100, 200, 40, 255]);
    // Half clear red, already multiplied, and a smaller one that hides all in its left half.
    let sheet = |image| Sheet { image, version: 1, corner: [0; 2] };
    let lower = sheet(picture([SIDE; 2], (&device, &queue), |_, _| [128, 0, 0, 128]));
    let upper = Sheet {
        corner: [30, 50],
        ..sheet(picture([20, 10], (&device, &queue), |x, _| if x < 10 { [1, 2, 3, 255] } else { [0; 4] }))
    };
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.lay_over(&mut commands, &view(&to), &[Layer::Screen(&lower), Layer::Screen(&upper)]);
    let [shown] = pixels(&device, &queue, commands, [&to]);
    // 100 * 127 / 255 + 128, and so on.
    let between = [178, 100, 20, 255];
    for (index, shown) in shown.iter().enumerate() {
        let is_hidden = (30..40).contains(&(index % SIZE)) && (50..60).contains(&(index / SIZE));
        check(&[*shown], &[if is_hidden { [1, 2, 3, 255] } else { between }], 1);
    }
}

#[test]
#[ignore = "needs the game's files"]
fn what_stays_the_same_is_drawn_once() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let pass = MenuPass::new(&device, FORMAT);
    let size = [SIDE; 2];
    let new_sheet = |version| Sheet { image: picture(size, (&device, &queue), on_glass), version, corner: [0; 2] };
    let mut sheets = vec![new_sheet(1), new_sheet(1)];
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());

    let glass = GlassPass::new(&device, &groups, &frame, FORMAT).unwrap();
    let mut kept = KeptGlass::default();
    let (panel, look) = (Panel { sides: [0.0, 0.5], ends: [0.0, 1.0], opacity: 1.0 }, GlassLook::default());
    let mut draw = |sheets: &[Sheet], panels: &[Panel], look, size| {
        pass.on_glass(&mut commands, &glass, &mut kept, OnGlass { sheets, panels, look }, size).unwrap()
    };
    let first = draw(&sheets, &[panel], look, size);
    assert_eq!(draw(&sheets, &[panel], look, size), first);
    sheets[1].version += 1;
    let second = draw(&sheets, &[panel], look, size);
    assert_ne!(second, first);
    assert_ne!(draw(&sheets, &[], look, size), second);
    let third = draw(&sheets, &[panel], look, size);
    assert_ne!(draw(&sheets, &[panel], GlassLook { border: 3.0, ..look }, size), third);
    assert_eq!(draw(&sheets, &[panel], look, [32; 2]).width(), 32);

    let effects = ScreenEffects::new(&device, &groups, &frame).unwrap();
    let textures = [(); 2].map(|()| view(&picture(size, (&device, &queue), world)));
    let mut kept = KeptMonitor::default();
    let mut draw = |sheets: &[Sheet], effect| {
        let textures = textures.each_ref();
        pass.on_monitor(&mut commands, (&effects, textures), &mut kept, OnMonitor { sheets, effect }, size).unwrap()
    };
    let quiet = Monitor::default();
    let effect = |monitor: &Monitor| Some(screens::pip_boy(size, monitor, &PipBoyColors::default(), false));
    let first = draw(&sheets, effect(&quiet));
    assert_eq!(draw(&sheets, effect(&quiet)), first);
    let bright = draw(&sheets, effect(&Monitor { brightness: 2.0, ..quiet }));
    assert_ne!(bright, first);
    sheets.pop();
    assert_ne!(draw(&sheets, effect(&Monitor { brightness: 2.0, ..quiet })), bright);

    // Without the effect, it is what the menus show. Two that are clear in the same places stay clear there.
    let plain = draw(&sheets, None);
    assert_eq!(draw(&sheets, None), plain);
    let [plain] = pixels(&device, &queue, commands, [&plain]);
    let expected: Vec<_> = (0..SIDE * SIDE).map(|index| on_glass(index % SIDE, index / SIDE)).collect();
    assert_eq!(plain, expected);
}

/// Something that disturbs an old monitor, with its two numbers.
#[derive(Clone, Copy, Debug)]
enum Disturbance {
    Burst(f32, f32),
    Shake(f32, f32),
    Roll(f32, f32),
}

fn disturbance() -> impl Strategy<Value = Option<Disturbance>> {
    let numbers = (0.0_f32..2.0, 0.5_f32..20.0);
    prop_oneof![
        20 => Just(None),
        1 => numbers.clone().prop_map(|(strength, fading)| Some(Disturbance::Burst(strength, fading))),
        1 => numbers.clone().prop_map(|(strength, duration)| Some(Disturbance::Shake(strength, duration))),
        1 => numbers.prop_map(|(count, rate)| Some(Disturbance::Roll(count * 2.0, rate))),
    ]
}

/// The numbers of the game's `OldScreenEffectControl`.
type GameMonitor = [f32; 28];

/// Lets the game's own monitor go on.
fn advance_theirs(game: &Game, monitor: &mut GameMonitor, seconds: f32) -> [f32; 4] {
    const SECONDS: usize = 0x1_45b5_b6d4;
    const UPDATE: usize = 0x1_401e_2570;
    // SAFETY: the type of the global, and the signature of `OldScreenEffectControl::Update`.
    unsafe {
        game.global::<f32>(SECONDS).write(seconds);
        game.function::<unsafe extern "win64" fn(*mut GameMonitor)>(UPDATE)(monitor);
    }
    let [_, slip, burst, brightness, bar, ..] = *monitor;
    [slip, burst, brightness, bar]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    #[ignore = "needs the game's executable"]
    fn old_monitors_flicker_the_same(
        seed: u32, frames in prop::collection::vec((disturbance(), 1.0_f32 / 128.0..0.25), 1_000),
    ) {
        const NEW: usize = 0x1_401e_24d0;
        const SEED: usize = 0x1_41b1_2b10;
        const NOISE_IS_READY: usize = 0x1_4609_8fd0;
        /// Where the numbers that settings change begin, and those of disturbances.
        const HABITS: usize = 5;
        const BURST: usize = 17;
        const SHAKEN: usize = 19;
        const ROLL: usize = 22;
        const SHAKE: usize = 23;
        const ROLL_RATE: usize = 25;

        let habits = Habits::default();
        let game = game();
        let mut theirs: GameMonitor = [f32::NAN; 28];
        // SAFETY: the signatures of the constructor and of `BSRandom::Init`, and the type of the global.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut GameMonitor)>(NEW)(&raw mut theirs);
            game.function::<unsafe extern "win64" fn(u32)>(SEED)(seed);
            game.global::<bool>(NOISE_IS_READY).write(false);
        }
        theirs[HABITS..HABITS + 11].copy_from_slice(&[
            habits.bar_rate, habits.pulse, habits.pulse_rate, habits.flicker_pause_min, habits.flicker_pause_max,
            habits.flicker_min, habits.flicker_max, habits.flicker_rate, habits.flicker_brightness,
            habits.bar_pause_min, habits.bar_pause_max,
        ]);
        // The game makes its curve when it first needs it. That is after the first frame has used its random numbers,
        // which are none: nothing happens in the first seconds.
        let mut dice = Random::new(seed);
        let noise = Noise::new(&mut dice);
        let mut ours = OldMonitor::default();
        for (disturbance, seconds) in frames {
            match disturbance {
                Some(Disturbance::Burst(strength, fading)) => {
                    ours.burst(strength, fading);
                    theirs[BURST..BURST + 2].copy_from_slice(&[strength, fading]);
                }
                Some(Disturbance::Shake(strength, duration)) => {
                    ours.shake(strength, duration);
                    theirs[SHAKE..SHAKE + 2].copy_from_slice(&[strength, duration]);
                    theirs[SHAKEN] = 0.0;
                }
                Some(Disturbance::Roll(count, rate)) => {
                    ours.roll(count, rate);
                    (theirs[ROLL], theirs[ROLL_RATE]) = (count, rate);
                }
                None => {}
            }
            let Monitor { burst, bar, slip, brightness, lines } =
                ours.advance(seconds, &habits, &mut dice, |place| noise.at(place));
            let theirs = advance_theirs(&game, &mut theirs, seconds);
            prop_assert_eq!([slip, burst, brightness, bar], theirs);
            prop_assert_eq!(lines, habits.lines);
        }
    }
}

/// How large menus are drawn here.
const SCREEN: [u32; 2] = [1280, 720];
/// Each of them is shown in another way in the game.
const DRAWN: [&str; 5] = ["HUDMenu", "PipboyMenu", "MainMenu", "TerminalMenu", "WorkshopMenu"];

/// A menu without a game behind it.
fn open(canvas: &Canvas, files: &Files, name: &str, size: [u32; 2]) -> Flash {
    let menu = MENUS.iter().find(|menu| menu.name == name).unwrap();
    Flash::open_on(canvas, size, menu.movie, &files.read(menu.movie).unwrap(), &Shared::default()).unwrap()
}

/// Lets a menu run for a frame.
fn run(movie: &mut Flash, files: &Files) {
    for request in movie.take_requests() {
        let contents = match request.wanted() {
            Wanted::File(path) => files.read(path),
            Wanted::Picture(_) => None,
        };
        request.answer(contents);
    }
    movie.advance(FRAME);
}

/// The device of `processor` with all that movies need.
fn canvas() -> (Device, Queue, Canvas) {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
    let adapter = adapters.iter().find(|adapter| adapter.get_info().device_type == DeviceType::Cpu).unwrap();
    let descriptor = DeviceDescriptor {
        required_features: f4_render::NEEDED,
        required_limits: adapter.limits(),
        ..DeviceDescriptor::default()
    };
    let (device, queue) = wait(adapter.request_device(&descriptor)).unwrap();
    let canvas = Canvas::new(&instance, adapter, &device, &queue);
    (device, queue, canvas)
}

/// The pixels of a picture of any size.
fn pixels_of((device, queue): (&Device, &Queue), image: &Texture) -> Vec<[u8; 4]> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let row = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT as usize);
    let buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size: (row * height) as u64,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: None };
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    commands.copy_texture_to_buffer(
        image.as_image_copy(),
        TexelCopyBufferInfo { buffer: &buffer, layout },
        image.size(),
    );
    queue.submit([commands.finish()]);
    buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
    device.poll(PollType::wait_indefinitely()).unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    bytes.chunks(row).flat_map(|row| row[..width * 4].as_chunks().0.iter().copied()).collect()
}

/// With `F4_ALL_MENUS`, this is done with all menus that the game opens, but for those in add-ons.
#[test]
#[ignore = "needs the game's files"]
fn movies_are_drawn_only_when_they_change() {
    const FRAMES: u32 = 40;
    /// The first always moves, and the second has parts that it keeps as pictures of their own.
    const OTHERS: [&str; 2] = ["LoadingMenu", "LockpickingMenu"];
    /// Their movies are for the older kind of scripts, which the game does not run.
    const NOT_OPENED: [&str; 2] = ["SafeZoneMenu", "TutorialMenu"];
    let names: Vec<_> = if env::var_os("F4_ALL_MENUS").is_some() {
        let is_there = |name: &&str| !NOT_OPENED.contains(name) && !name.contains("Automatron");
        MENUS.iter().map(|menu| menu.name).filter(is_there).collect()
    } else {
        [&DRAWN[..], &OTHERS].concat()
    };
    let files = Files::open(&["Fallout4 - Interface.ba2"]);
    let (device, queue, canvas) = canvas();
    for name in names {
        let [mut often, mut seldom] = [(); 2].map(|()| open(&canvas, &files, name, SCREEN));
        let mut versions = Vec::new();
        for _ in 0..FRAMES {
            run(&mut often, &files);
            run(&mut seldom, &files);
            versions.push(often.look().unwrap().version);
        }
        let (often_drawn, seldom_drawn) = (often.look().unwrap(), seldom.look().unwrap());
        assert_eq!(seldom_drawn.version, 1, "{name} was drawn although nobody looked");
        assert_eq!([often_drawn.image.width(), often_drawn.image.height()], SCREEN);
        let drawn = *versions.last().unwrap();
        println!("{name}: {drawn} pictures in {FRAMES} frames");
        assert!(drawn <= u64::from(FRAMES), "{name} was drawn more than once in a frame");
        // A picture that missed a change would differ from one that is drawn at the end.
        let [often, seldom] = [&often_drawn, &seldom_drawn].map(|drawn| pixels_of((&device, &queue), &drawn.image));
        assert!(often == seldom, "{name} has an old picture");
        assert!(!DRAWN.contains(&name) || often.contains(&[0; 4]), "{name} hides the whole world");
    }
}

/// Says what each menu costs in time and memory. It is no comparison with a graphics card.
#[test]
#[ignore = "needs the game's files, and only measures"]
fn what_menus_cost() {
    const SCREEN: [u32; 2] = [1920, 1080];
    const FRAMES: u32 = 60;
    let files = Files::open(&["Fallout4 - Interface.ba2"]);
    let (device, _, canvas) = canvas();
    let memory = || {
        device.poll(PollType::wait_indefinitely()).unwrap();
        device.generate_allocator_report().map_or(0, |report| report.total_allocated_bytes) as f64 / 1e6
    };
    let milliseconds = |start: Instant| start.elapsed().as_secs_f64() * 1e3;
    for name in DRAWN {
        let before = memory();
        let start = Instant::now();
        let mut movie = open(&canvas, &files, name, SCREEN);
        (0..FRAMES).for_each(|_| run(&mut movie, &files));
        println!("{name}: open after {:.0} ms", milliseconds(start));
        let start = Instant::now();
        (0..FRAMES).for_each(|_| run(&mut movie, &files));
        println!("  a frame without a picture: {:.2} ms", milliseconds(start) / f64::from(FRAMES));
        let start = Instant::now();
        let drawn = movie.look().unwrap();
        println!("  commands for a picture: {:.2} ms", milliseconds(start));
        device.poll(PollType::wait_indefinitely()).unwrap();
        println!("  until the processor has drawn it: {:.1} ms", milliseconds(start));
        let most = memory() - before;
        println!("  memory then: {most:.1} MB");
        let start = Instant::now();
        assert_eq!(movie.look().unwrap().version, drawn.version);
        println!("  the same picture again: {:.3} ms", milliseconds(start));
        let least = memory() - before;
        println!("  memory of a picture that stays: {least:.1} MB");
        assert!(least < most / 2.0, "{name} keeps what it does not need");
    }
}

/// What the game gives a movie to say where it is.
static VIEWPORT: Mutex<[i32; 6]> = Mutex::new([0; 6]);

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn menus_have_the_same_part_of_a_picture(
        size in [1_u32..4000, 1_u32..4000], sides in [0.0_f32..0.5, 0.5_f32..1.0], ends in [0.0_f32..0.5, 0.5_f32..1.0],
    ) {
        /// `Interface3D_Renderer_SetViewport`
        const SET_VIEWPORT: usize = 0x1_40ae_6c80;
        /// The widths and heights of all textures that one draws into, each among 32 bytes.
        const TEXTURES: usize = 0x1_4384_fd30;
        /// Where a renderer has the number of a texture of its own, and that for the way there.
        const OWN_TEXTURES: usize = 0x1c0 / 4;
        /// The number of the function of a movie that takes its place.
        const MOVIE_PLACE: usize = 12;
        const TEXTURE: usize = 7;
        unsafe extern "win64" fn take(_: *const c_void, place: *const [i32; 6]) {
            // SAFETY: the game gives a pointer to what begins with these numbers.
            *VIEWPORT.lock().unwrap() = unsafe { *place };
        }

        let game = game();
        let mut renderer = [0_u32; 0x250 / 4];
        renderer[OWN_TEXTURES..OWN_TEXTURES + 2].fill(TEXTURE as u32);
        let mut functions = [0_usize; MOVIE_PLACE + 1];
        functions[MOVIE_PLACE] = take as unsafe extern "win64" fn(_, _) as usize;
        let movie = functions.as_ptr();
        let area = [sides[0], sides[1], ends[0], ends[1]];
        // SAFETY: the type of the global, and the signature of the function, which only reads what it is given.
        unsafe {
            game.global::<[u32; 2]>(TEXTURES + TEXTURE * 32).write(size);
            type Set = unsafe extern "win64" fn(*const u32, *const *const usize, *const [f32; 4]);
            game.function::<Set>(SET_VIEWPORT)(renderer.as_ptr(), &raw const movie, &raw const area);
        }
        let [corner, part] = part_of(size, sides, ends);
        let theirs = VIEWPORT.lock().unwrap().map(i32::cast_unsigned);
        prop_assert_eq!([size[0], size[1], corner[0], corner[1], part[0], part[1]], theirs);
    }
}
