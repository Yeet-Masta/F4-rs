//! Pixels that must have a certain color under what lies over pictures. Each picture is so simple that one can compute them.

use f4_formats::shader::{ShaderGroup, read_shaders};
use f4_render::{
    FrameBuffer,
    finish_pass::{
        Covers, Finish, FinishPass,
        screens::{
            self, Glow, Marked, Monitor, Part, PartColors, PipBoyColors, ScreenEffects,
            glass::{GlassLook, GlassPass, Panel},
        },
    },
    texture::color_table,
};
use glam::{Vec3, Vec4};
use wgpu::{Texture, TextureFormat, TextureView, TextureViewDescriptor};

use super::pictures::{Card, lit, package, time};

/// How many pixels a picture has in each direction.
const SIZE: u32 = 128;

fn view(image: &Texture) -> TextureView {
    image.create_view(&TextureViewDescriptor::default())
}

/// A picture whose pixels depend on their place, from 0 to 1 to the right and down.
fn picture(card: &Card, color: impl Fn(f32, f32) -> Vec4) -> Texture {
    let place = |pixel: u32| (pixel as f32 + 0.5) / SIZE as f32;
    let colors = (0..SIZE * SIZE).map(|index| color(place(index % SIZE), place(index / SIZE)));
    let pixels: Vec<_> = colors.flat_map(|color| (color * 255.0).round().to_array().map(|part| part as u8)).collect();
    card.image([SIZE; 2], TextureFormat::Rgba8Unorm, &pixels)
}

fn gray(card: &Card, light: f32) -> Texture {
    picture(card, |_, _| Vec4::splat(light))
}

/// Checks the color of a pixel.
#[track_caller]
fn check(shown: &[[u8; 4]], [x, y]: [u32; 2], ours: Vec4) {
    let shown = Vec4::from(shown[(y * SIZE + x) as usize].map(|part| f32::from(part) / 255.0));
    let ours = ours.clamp(Vec4::ZERO, Vec4::ONE);
    assert!((ours - shown).abs().max_element() < 0.012, "{x}, {y}: {ours} is not {shown}");
}

/// Runs a test with the game's shaders.
fn with_shaders(test: impl FnOnce(&Card, &[ShaderGroup<'_>], &FrameBuffer)) {
    let (card, package) = (Card::get(), package());
    test(card, &read_shaders(&package).unwrap(), &FrameBuffer::new(&card.device));
}

#[test]
#[ignore = "needs the game's files"]
fn pictures_fade_to_a_color() {
    const GAMMA: f32 = 2.2;
    let finish = Finish {
        exposure: [1.0; 2],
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
        let colors = color_table(&card.device, &card.queue, None);
        let mut pass = FinishPass::new(&card.device, groups, frame).unwrap();
        let mut draw = |covers: Covers| {
            pass.covers = covers;
            let mut commands = card.commands();
            let image = lit(card, &mut commands, SIZE, 0.5);
            let shown = pass.draw(&mut commands, &image, (&finish, 0.0), &colors).unwrap();
            card.pixels(commands, &shown)
        };
        let before = draw(Covers::default());
        let light = (f32::from(before[0][0]) / 255.0).powf(GAMMA);
        assert!(light > 0.1, "{light}");
        let red = [1.0, 0.25, 0.0, 0.5];
        let black = [0.0, 0.0, 0.0, 0.75];
        let over = |light: Vec3, [red, green, blue, amount]: [f32; 4]| light.lerp(Vec3::new(red, green, blue), amount);
        for covers in [
            Covers { fade: red, ..Covers::default() },
            Covers { color: black, ..Covers::default() },
            Covers { fade: red, color: black },
            Covers { fade: [0.0, 0.0, 0.0, 1.0], ..Covers::default() },
        ] {
            let shown = draw(covers);
            let ours = over(over(Vec3::splat(light), covers.fade), covers.color).powf(1.0 / GAMMA);
            check(&shown, [20, 90], ours.extend(f32::from(shown[0][3]) / 255.0));
            assert!(shown.iter().all(|pixel| *pixel == shown[0]));
        }
        // A color of which there is nothing changes nothing.
        assert_eq!(draw(Covers { fade: [1.0, 1.0, 1.0, 0.0], ..Covers::default() }), before);
        assert_eq!(draw(Covers { color: [1.0, 1.0, 1.0, 0.0], ..Covers::default() }), before);
        assert_eq!(draw(Covers::default()), before);
    });
}

#[test]
#[ignore = "needs the game's files"]
fn menus_lie_on_glass() {
    const COLOR: Vec3 = Vec3::new(0.5, 0.25, 0.125);
    with_shaders(|card, groups, frame| {
        let pass = GlassPass::new(&card.device, groups, frame, TextureFormat::Rgba8Unorm).unwrap();
        // Two blocks, of which the second has no panel in some pictures.
        let menus = picture(card, |x, y| match (x, y) {
            (0.25..0.5, 0.125..0.875) | (0.75..1.0, 0.125..0.875) => COLOR.extend(1.0),
            _ => Vec4::ZERO,
        });
        let draw = |panels: &[Panel], look: &GlassLook| {
            let mut commands = card.commands();
            let done = pass.draw(&mut commands, &menus, panels, look).unwrap();
            (card.pixels(commands, &done), done)
        };
        let look = GlassLook { border: 8.0, ..GlassLook::default() };
        let panel = Panel { sides: [0.25, 0.5], ends: [0.125, 0.875], opacity: 1.0 };
        let (solid, done) = draw(&[panel], &look);
        // Five pixels beside each add 2 percent of their light.
        let shown = COLOR * 1.1;
        check(&solid, [48, 64], shown.extend(1.0));
        // It glows beside the block, but one sees that only where the glass is, and the glow itself hides nothing.
        let beside = solid[(64 * SIZE + 30) as usize];
        assert!(beside[0] > 20 && beside[0] > beside[1] && beside[3] == 0, "{beside:?}");
        // Light spreads over five pixels of an image of a quarter of the size, also from beyond the glass.
        let (narrow, _) = draw(&[panel], &GlassLook { border: 4.0, ..look });
        check(&narrow, [28, 64], (shown * 2.0 * (0.2 * 0.375 + 0.4 * 0.625)).extend(0.0));
        assert_eq!(narrow[(64 * SIZE + 27) as usize], [0; 4]);
        for far in [[10, 64], [70, 5], [100, 64]] {
            check(&solid, far, Vec4::ZERO);
        }

        // Half of the light is then from what is blurred, which is twice as bright.
        let (half_solid, _) = draw(&[Panel { opacity: 0.5, ..panel }], &look);
        check(&half_solid, [48, 64], (shown * 0.5 + shown * 2.0 * 0.5).extend(0.25));

        // Without panels the glass is everywhere, as with one that covers all.
        let everywhere = Panel { sides: [0.0, 1.0], ends: [0.0, 1.0], opacity: 1.0 };
        let (whole, _) = draw(&[everywhere], &look);
        check(&whole, [112, 64], shown.extend(1.0));
        assert_eq!(draw(&[], &look).0, whole);
        assert_eq!(draw(&[panel], &GlassLook { is_in_panels: false, ..look }).0, whole);

        // Something that one can draw into.
        let mut commands = card.commands();
        let over = pass.draw(&mut commands, &gray(card, 0.5), &[], &look).unwrap();
        let under = card.pixels(commands, &over);
        assert!(under[0][0] > 100, "{:?}", under[0]);
        let mut commands = card.commands();
        pass.lay_over(&mut commands, &view(&over), &view(&done), [0.0; 4]).unwrap();
        assert_eq!(card.pixels(commands, &over), under);
        let mut commands = card.commands();
        pass.lay_over(&mut commands, &view(&over), &view(&done), [1.0, 0.5, 1.0, 0.5]).unwrap();
        let laid = card.pixels(commands, &over);
        let below = Vec4::from(under[0].map(|part| f32::from(part) / 255.0));
        let ours = (shown * Vec3::new(1.0, 0.5, 1.0)).lerp(below.truncate(), 0.5);
        check(&laid, [48, 64], ours.extend(0.5 * 0.5 + below.w * 0.5));
        assert_eq!(laid[(5 * SIZE + 70) as usize], under[0], "what is clear hides something");
    });
}

#[test]
#[ignore = "needs the game's files"]
fn pip_boys_have_lines() {
    const RED: Vec3 = Vec3::new(0.299, 0.587, 0.114);
    with_shaders(|card, groups, frame| {
        let pass = ScreenEffects::new(&card.device, groups, frame).unwrap();
        // Only the upper half has something.
        let color = Vec3::new(0.5, 0.25, 0.125);
        let menu = picture(card, |_, y| if y < 0.5 { color.extend(1.0) } else { Vec4::ZERO });
        // Each line is dark and then bright.
        let lines = picture(card, |_, y| Vec4::splat(if y < 0.5 { 0.25 } else { 0.75 }));
        let bar = gray(card, 0.25);
        let colors = PipBoyColors::default();
        let [color_of_arm, color_of_armor] = [
            Vec3::new(colors.red, colors.green, colors.blue),
            Vec3::new(colors.armor_red, colors.armor_green, colors.armor_blue),
        ];
        let draw = |monitor: &Monitor, in_armor| {
            let mut commands = card.commands();
            let constants = screens::pip_boy([SIZE; 2], monitor, &colors, in_armor);
            let done = pass.draw_pip_boy(&mut commands, &menu, [&view(&lines), &view(&bar)], &constants).unwrap();
            card.pixels(commands, &done)
        };
        // The weights of red, green and blue that the shader has: 0.3, 0.59 and 0.11.
        let light = color.dot((RED * 100.0).round() / 100.0);
        // 60 percent are the picture with its lines and the bar, and 40 that of 25 pixels around.
        let expected = |lines: f32, burst: f32| light * (0.6 * lines * 1.25 + 0.4 * (1.0 + burst));
        let quiet = Monitor { lines: 4.0, ..Monitor::default() };
        let shown = draw(&quiet, false);
        for (y, line) in [(10, 0.25), (20, 0.75), (42, 0.25), (52, 0.75)] {
            let alpha = f32::from(shown[(y * SIZE + 64) as usize][3]) / 255.0;
            check(&shown, [64, y], (color_of_arm * expected(line, 0.0)).extend(alpha));
        }
        assert_eq!(shown[(100 * SIZE + 64) as usize][..3], [0; 3]);
        let without = draw(&Monitor { lines: 0.0, brightness: 1.5, burst: 0.5, ..quiet }, true);
        let ours = color_of_armor * expected(1.0, 0.5) * 1.5;
        check(&without, [64, 20], ours.extend(f32::from(without[(20 * SIZE + 64) as usize][3]) / 255.0));
        // What slips down by a quarter comes back at the other end.
        let slipped = draw(&Monitor { slip: 0.25, ..quiet }, false);
        assert_eq!(slipped[(106 * SIZE + 64) as usize], shown[(10 * SIZE + 64) as usize]);
        assert_eq!(slipped[(50 * SIZE + 64) as usize][..3], [0; 3]);
    });
}

#[test]
#[ignore = "needs the game's files"]
fn targets_glow() {
    with_shaders(|card, groups, frame| {
        let pass = ScreenEffects::new(&card.device, groups, frame).unwrap();
        let before = picture(card, |x, y| Vec4::new(x * 0.5, y * 0.5, 0.25, 1.0));
        let (lines, bar) = (gray(card, 0.25), gray(card, 0.5));
        let monitor = Monitor { burst: 0.5, bar: 0.0, slip: 0.0, brightness: 0.5, lines: 180.0 };
        let color = Vec3::new(1.0, 0.5, 0.0);
        let constants = screens::targets([SIZE; 2], &monitor, color);
        let draw = |mask: &Texture| {
            let marked = Marked { mask: &view(mask), lines: &view(&lines), bar: &view(&bar) };
            let mut commands = card.commands();
            let done = pass.draw_targets(&mut commands, &before, &marked, &constants).unwrap();
            card.pixels(commands, &done)
        };
        let old = card.pixels(card.commands(), &before);
        assert_eq!(draw(&gray(card, 0.0)), old, "nothing is chosen");

        // Something on the right faces to the left.
        let facing = Vec3::new(0.0, 0.5, 0.5);
        let shown = draw(&picture(card, |x, _| if x > 0.5 { facing.extend(1.0) } else { Vec4::ZERO }));
        for [x, y] in [[90, 30], [100, 100]] {
            let place = |pixel: u32| (pixel as f32 + 0.5) / SIZE as f32;
            let toward = Vec3::new(0.5 - place(x), place(y) - 0.5, -1.0).normalize();
            let aside = 1.0 - Vec3::NEG_X.dot(toward);
            let glow = color.powf(2.2) * (aside + 0.25) * 0.5 * 1.25 * 1.5;
            let ours = Vec3::new(place(x) * 0.5, place(y) * 0.5, 0.25) + glow * (aside + 0.2).clamp(0.0, 1.0);
            check(&shown, [x, y], ours.extend(1.0));
        }
        assert_eq!(shown[(64 * SIZE + 30) as usize], old[(64 * SIZE + 30) as usize]);
    });
}

#[test]
#[ignore = "needs the game's files"]
fn chosen_parts_glow() {
    with_shaders(|card, groups, frame| {
        let pass = ScreenEffects::new(&card.device, groups, frame).unwrap();
        let before = picture(card, |x, y| Vec4::new(x, y * 0.5, 0.25, 1.0));
        // All surfaces face the camera.
        let normals = gray(card, 0.5);
        let colors = PartColors::default();
        let draw = |mask: f32, glow: &Glow| {
            let (picture, mask, normals) = (view(&before), view(&gray(card, mask)), view(&normals));
            let part = Part { picture: &picture, mask: &mask, normals: &normals, colors: &picture };
            let constants = screens::parts([SIZE; 2], glow, &colors, false);
            let mut commands = card.commands();
            let done = pass.draw_parts(&mut commands, [SIZE; 2], &part, &constants).unwrap();
            card.pixels(commands, &done)
        };
        let old = card.pixels(card.commands(), &before);
        let quiet = Glow { is_still: true, is_plain: true, ..Glow::default() };
        assert_eq!(draw(0.0, &quiet), old, "nothing is chosen");
        let surface = Vec3::new(colors.surface_red, colors.surface_green, colors.surface_blue).powf(2.2);
        // By its marks, or as all is chosen.
        for shown in [draw(1.0, &quiet), draw(0.0, &Glow { is_all: true, ..quiet })] {
            for [x, y] in [[20, 30], [90, 100]] {
                let green = (y as f32 + 0.5) / SIZE as f32 * 0.5;
                check(&shown, [x, y], (surface * (0.11 + green)).extend(0.7));
            }
        }
    });
}

/// Says how long all of them take. It is no comparison with a graphics card.
#[test]
#[ignore = "needs the game's files, and only measures"]
fn time_of_overlays() {
    with_shaders(|card, groups, frame| {
        let size = [1024; 2];
        let pixels = vec![128; 1024 * 1024 * 4];
        let menus = card.image(size, TextureFormat::Rgba8Unorm, &pixels);
        let image = &view(&menus);
        let glass = GlassPass::new(&card.device, groups, frame, TextureFormat::Rgba8Unorm).unwrap();
        let effects = ScreenEffects::new(&card.device, groups, frame).unwrap();
        for _ in 0..2 {
            let mut commands = card.commands();
            glass.draw(&mut commands, &menus, &[], &GlassLook::default()).unwrap();
            println!("glass everywhere: {} ms", time(card, commands) * 1000.0);
            let mut commands = card.commands();
            let constants = screens::pip_boy(size, &Monitor::default(), &PipBoyColors::default(), false);
            effects.draw_pip_boy(&mut commands, &menus, [image; 2], &constants).unwrap();
            println!("screen of a Pip-Boy: {} ms", time(card, commands) * 1000.0);
            let mut commands = card.commands();
            let marked = Marked { mask: image, lines: image, bar: image };
            let constants = screens::targets(size, &Monitor::default(), Vec3::ONE);
            effects.draw_targets(&mut commands, &menus, &marked, &constants).unwrap();
            println!("targets: {} ms", time(card, commands) * 1000.0);
            let mut commands = card.commands();
            let part = Part { picture: image, mask: image, normals: image, colors: image };
            let constants = screens::parts(size, &Glow::default(), &PartColors::default(), false);
            effects.draw_parts(&mut commands, size, &part, &constants).unwrap();
            println!("chosen parts: {} ms", time(card, commands) * 1000.0);
        }
    });
}
