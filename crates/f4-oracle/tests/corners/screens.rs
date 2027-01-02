//! What lies over pictures, compared with the game.

use std::ffi::c_void;

use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_render::finish_pass::{
    Finish,
    screens::{
        self, Glow, Monitor, PartColors, PipBoyColors, TargetLines,
        glass::{self, GlassLook, Panel},
        look::{Change, Focus, Look, Mix, RadialBlur},
    },
};
use glam::Vec3;
use half::f16;
use proptest::{array::uniform32, prelude::*};

use super::{IMAGES, PARTS, nothing, same, size};

/// Constants for a shader, with four numbers each.
type Constants = [[f32; 4]; 16];

/// What a constant has that nobody sets.
const UNSET: f32 = 12_345.0;

/// Has the game set the constants of some shaders with the function at an address, which takes an effect for whole
/// pictures. All its images have the same size.
fn constants<const N: usize>(game: &Game, address: usize, size: [u32; 2]) -> [Constants; N] {
    let mut values = [[[UNSET; 4]; 16]; N];
    let parameters = values.each_mut().map(|values| {
        let mut parameter = Memory::new();
        parameter.set(0x40, values.as_mut_ptr());
        parameter
    });
    let addresses = parameters.each_ref().map(|parameter| parameter.address());
    let mut image = Memory::new();
    image.set(0x10, 1_i32);
    let images = [image.address(); 4];
    let mut this = Memory::new();
    this.set(0x30, addresses.as_ptr());
    this.set(0x48, images.as_ptr());
    // SAFETY: the signature of `ImageSpaceEffect::UpdateParams`, and the object has the lists that it uses. The globals
    // have these types.
    unsafe {
        game.global::<[u32; 2]>(IMAGES + 0x20).write(size);
        game.global::<[f32; 2]>(PARTS).write([1.0; 2]);
        let update: unsafe extern "win64" fn(*const Memory, *const c_void) -> bool = game.function(address);
        update(&raw const *this, std::ptr::null());
        (&raw const values).read_volatile()
    }
}

fn number() -> impl Strategy<Value = f32> {
    0.0_f32..5.0
}

fn monitor() -> impl Strategy<Value = Monitor> {
    [number(), number(), number(), number(), number()].prop_map(|[burst, bar, slip, brightness, lines]| Monitor {
        burst,
        bar,
        slip,
        brightness,
        lines,
    })
}

/// Whether the first constants are ours, and the others are not set.
fn are_same(ours: &[[f32; 4]], original: &Constants) -> bool {
    let (set, rest) = original.split_at(ours.len());
    ours.iter().zip(set).all(|(ours, original)| same(*ours, original)) && rest.iter().all(|rest| *rest == [UNSET; 4])
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn pip_boys_have_the_same_screen(monitor in monitor(), size in size(), in_armor: bool, seed: u32) {
        const IN_ARMOR: usize = 0x1467_32e44;
        const BURST: usize = 0x1467_32e38;
        const SLIP: usize = 0x1467_32e3c;
        const BAR: usize = 0x1438_ca428;
        const LINES: usize = 0x1438_ca430;
        let game = game();
        let colors: PipBoyColors = game.settings(seed);
        let Monitor { burst, bar, slip, brightness, lines } = monitor;
        // SAFETY: the globals have these types.
        unsafe {
            game.global::<bool>(IN_ARMOR).write(in_armor);
            game.global::<f32>(BURST).write(burst);
            game.global::<f32>(SLIP).write(slip);
            game.global::<[f32; 2]>(BAR).write([bar, brightness]);
            game.global::<f32>(LINES).write(lines);
        }
        let [original] = constants(&game, 0x1428_96320, size);
        let ours = screens::pip_boy(size, &monitor, &colors, in_armor);
        prop_assert!(are_same(&ours, &original), "{ours:?} is not {original:?}");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn targets_have_the_same_look(monitor in monitor(), size in size(), color in [number(), number(), number()], own: bool) {
        /// `SetVatsEffectColor`, `SetOverrideColor` and `ClearOverrideColor` of `ImageSpaceEffectVatsTarget`.
        const SET_COLOR: usize = 0x1428_34070;
        const SET_OWN_COLOR: usize = 0x1428_340f0;
        const CLEAR_OWN_COLOR: usize = 0x1428_34180;
        const BAR: usize = 0x1438_c8330;
        const BURST: usize = 0x1467_230d0;
        let game = game();
        let TargetLines { lines } = game.settings(0);
        let monitor = Monitor { lines, ..monitor };
        // SAFETY: the signatures of the functions, and the globals have these types.
        unsafe {
            game.global::<[f32; 2]>(BAR).write([monitor.bar, monitor.brightness]);
            game.global::<f32>(BURST).write(monitor.burst);
            let set: unsafe extern "win64" fn(*const [f32; 3]) = game.function(SET_COLOR);
            let set_own: unsafe extern "win64" fn(f32, f32, f32) = game.function(SET_OWN_COLOR);
            let clear_own: unsafe extern "win64" fn() = game.function(CLEAR_OWN_COLOR);
            let [red, green, blue] = color;
            if own {
                set(&[0.0; 3]);
                set_own(red, green, blue);
            } else {
                set_own(0.0, 0.0, 0.0);
                clear_own();
                set(&raw const color);
            }
        }
        let [original] = constants(&game, 0x1428_33f00, size);
        let ours = screens::targets(size, &monitor, Vec3::from(color));
        prop_assert!(are_same(&ours, &original), "{ours:?} is not {original:?}");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn chosen_parts_glow_the_same(
        seconds in number(), size in size(), in_armor: bool,
        [is_all, is_still, is_plain, is_loading] in any::<[bool; 4]>(),
    ) {
        const SECONDS: usize = 0x1467_32e00;
        const SWITCHES: usize = 0x1467_32e04;
        const PULSE_AND_LINES: usize = 0x1438_ca2a0;
        let game = game();
        let colors: PartColors = game.settings(0);
        // SAFETY: the globals have these types.
        unsafe {
            game.global::<f32>(SECONDS).write(seconds);
            game.global::<[bool; 3]>(SWITCHES).write([is_all, in_armor, is_loading]);
            game.global::<[bool; 2]>(PULSE_AND_LINES).write([!is_still, !is_plain]);
        }
        let original: [_; 2] = constants(&game, 0x1428_906b0, size);
        let glow = Glow { seconds, is_all, is_still, is_plain, is_loading };
        for (ours, original) in screens::parts(size, &glow, &colors, in_armor).iter().zip(&original) {
            prop_assert!(are_same(ours, original), "{ours:?} is not {original:?}");
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn colors_cover_the_same(size in size(), color in [number(), number(), number(), number()]) {
        const COLOR: usize = 0x1467_33108;
        let game = game();
        // SAFETY: the global has this type.
        unsafe { game.global::<[f32; 4]>(COLOR).write(color) };
        let [original] = constants(&game, 0x1428_a0ff0, size);
        prop_assert!(are_same(&[color], &original), "{original:?}");
    }

    /// The numbers for glass. All images have the same size here, so this uses that of the small ones for all.
    #[test]
    #[ignore = "needs the game's executable"]
    fn glass_is_blurred_the_same(size in size()) {
        let game = game();
        let original: [_; 4] = constants(&game, 0x1428_d6e60, size);
        prop_assert!(are_same(&glass::shrink(size), &original[1]), "{:?}", original[1]);
        for original in &original[2..] {
            prop_assert!(are_same(&[glass::blur(size)], original), "{original:?}");
        }
    }

    /// Where the glass is.
    #[test]
    #[ignore = "needs the game's executable"]
    fn glass_is_in_the_same_places(
        size in size(), is_wide: bool,
        panels in proptest::collection::vec((uniform32(0.0_f32..1.0), any::<bool>()), 1..300),
    ) {
        const UPDATE: usize = 0x1428_d6ff0;
        const PIXEL: usize = 0x1467_334a0;
        /// `LockDynamicData` and `UnlockDynamicData` of `BSDynamicTriShape`.
        const LOCK: usize = 0x141b_c3430;
        const UNLOCK: usize = 0x141b_c3490;
        /// The corners are in the shape itself here.
        unsafe extern "win64" fn lock(shape: *const Memory) -> *const u16 {
            // SAFETY: the test gives the game an address here.
            unsafe { (*shape).get(0x180) }
        }
        const HAS_OPACITY: i32 = 8;
        // 20 numbers for each: a place, eight without a use here, and a color by which others are multiplied.
        let data = panels.iter().flat_map(|(numbers, has_opacity)| {
            let mut numbers: [f32; 20] = std::array::from_fn(|index| numbers[index]);
            numbers[17] = f32::from_bits(if *has_opacity { HAS_OPACITY as u32 } else { 0 });
            numbers
        });
        let data: Vec<_> = data.collect();
        let mut list = Memory::new();
        list.set(0, data.as_ptr());
        list.set(0x10, panels.len() as u32);
        let mut corners = vec![[0_u16; 6]; 4 * 256];
        let mut shape = Memory::new();
        shape.set(0x180, corners.as_mut_ptr());
        let mut this = Memory::new();
        this.set(0xb0, is_wide);
        this.set(0x108, list.address());
        let mut game = game();
        let look: GlassLook = game.settings(0);
        // SAFETY: the signature of the function. The stand-ins have those of the originals as far as they use them.
        unsafe {
            game.global::<[f32; 2]>(PIXEL).write(size.map(|pixels| 1.0 / pixels as f32));
            game.replace(LOCK, lock as *const c_void);
            game.replace(UNLOCK, nothing as *const c_void);
            let update: unsafe extern "win64" fn(*const Memory, *const Memory) -> bool = game.function(UPDATE);
            prop_assert!(update(&raw const *this, &raw const *shape));
        }
        let panels: Vec<_> = data.chunks(20).map(|numbers| {
            let has_opacity = numbers[17].to_bits() != 0;
            Panel {
                sides: [numbers[0], numbers[1]],
                ends: [numbers[2], numbers[3]],
                opacity: if has_opacity { numbers[OPACITY] } else { 1.0 },
            }
        }).collect();
        let border = if is_wide { look.border * 2.0 } else { look.border };
        let ours = glass::shapes(&panels, border, size);
        prop_assert_eq!(ours.len(), panels.len().min(256) * 6);
        prop_assert_eq!(shape.get::<u32>(0x160) as usize, ours.len() / 3);
        for (ours, original) in ours.chunks(6).zip(corners.chunks(4)) {
            // The game's second triangle has the first and the third corner again.
            for (ours, original) in [ours[0], ours[1], ours[2], ours[5]].iter().zip(original) {
                let [x, y, .., low, high] = *original;
                let [place, color] = ours;
                let near = |ours: f32, original: u16| (ours - f16::from_bits(original).to_f32()).abs() < 2e-3;
                prop_assert!(near(place[0], x) && near(place[1], y), "{place:?} is not {original:?}");
                let opacity = f32::from((u32::from(low) | u32::from(high) << 16).to_le_bytes()[3]) / 255.0;
                prop_assert!((color[3] - opacity).abs() < 1.0 / 254.0, "{color:?} is not {opacity}");
            }
        }
    }
}

/// Where the opacity of a panel is among its numbers.
const OPACITY: usize = 15;

/// The game's `ImageSpaceBaseData`.
type Numbers = [f32; 22];

fn look() -> impl Strategy<Value = Numbers> {
    let mode = prop_oneof![9 => (0_u32..0x100).prop_map(|mode| mode as f32), 1 => Just(-9.5), 1 => Just(1e10), 1 => Just(1e20)];
    (uniform32(number()), mode).prop_map(|(numbers, mode)| {
        let mut numbers: Numbers = std::array::from_fn(|index| numbers[index]);
        numbers[19] = mode;
        numbers
    })
}

/// Our look with the numbers of the game, which has them in this order.
fn ours(numbers: &Numbers) -> Look {
    let [adapt_speed, toe, bloom_threshold, bloom_scale, most, least, sunlight_scale, sky_scale, average, rest @ ..] =
        *numbers;
    let [saturation, brightness, contrast, amount, red, green, blue, focus @ ..] = rest;
    Look {
        finish: Finish {
            exposure: [most, least],
            average,
            adapt_speed,
            toe,
            bloom_threshold,
            bloom_scale,
            saturation,
            brightness,
            contrast,
            tint: [amount, red, green, blue],
        },
        sunlight_scale,
        sky_scale,
        focus: self::focus(focus),
    }
}

fn focus([strength, distance, range, mode, vignette_radius, vignette_strength]: [f32; 6]) -> Focus {
    Focus { strength, distance, range, mode, vignette_radius, vignette_strength }
}

/// Our change with the numbers of the game's `ImageSpaceModData`.
fn change(numbers: &[f32; 20]) -> Change {
    let [fade @ .., _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _] = *numbers;
    let [.., blur, double_vision, strength, ramp_up, start, ramp_down, down_start, x, y, _, _, _, _, _, _, _] =
        *numbers;
    let [.., focused, distance, range, radius, border, mode, motion_blur] = *numbers;
    Change {
        fade,
        blur,
        double_vision,
        radial_blur: RadialBlur { strength, ramp_up, start, ramp_down, down_start, center: [x, y] },
        focus: focus([focused, distance, range, mode, radius, border]),
        motion_blur,
    }
}

/// An effect: factors, what is added, how much of both counts, and what it does besides.
type Effect = (Numbers, Numbers, f32, [f32; 20]);

fn effect() -> impl Strategy<Value = Effect> {
    let change = (uniform32(number()), any::<u32>()).prop_map(|(numbers, without)| {
        // Most effects do only a few things.
        std::array::from_fn(|index| if without >> index & 1 == 1 && index < 19 { 0.0 } else { numbers[index] })
    });
    (look(), look(), 0.0_f32..1.0, change)
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn looks_mix_the_same(one in look(), other in look(), part in 0.0_f32..1.0) {
        const BLEND: usize = 0x1428_4c8d0;
        const ADD: usize = 0x1428_4c700;
        let game = game();
        let mut blended = [0.0_f32; 22];
        let mut sum = one;
        // SAFETY: the signatures of the functions.
        unsafe {
            type Add = unsafe extern "win64" fn(*mut Numbers, *const Numbers, f32);
            type Blend = unsafe extern "win64" fn(*mut Numbers, *const Numbers, *const Numbers, f32);
            game.function::<Blend>(BLEND)(&raw mut blended, &raw const one, &raw const other, part);
            game.function::<Add>(ADD)(&raw mut sum, &raw const other, part);
        }
        prop_assert_eq!(ours(&one).toward(&ours(&other), part), ours(&blended));
        prop_assert_eq!(ours(&one).plus(&ours(&other), part), ours(&sum));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn effects_change_looks_the_same(
        place in look(), effects in proptest::collection::vec(effect(), 0..5), motion_blur in number(),
        vignette in [-1.0_f32..5.0, -1.0_f32..5.0],
    ) {
        const START: usize = 0x1428_4cb60;
        const CLEAR: usize = 0x1428_4cb20;
        const SCALE: usize = 0x1428_4cd30;
        const ADD: usize = 0x1428_4cf90;
        const ADD_VIGNETTE: usize = 0x1428_4d0d0;
        const FINISH: usize = 0x1428_4cc30;
        /// Where the numbers for changes are, and among them that for blur by movement.
        const CHANGE: usize = 0x58;
        const MOTION_BLUR: usize = CHANGE + 19 * 4;
        let mut vignettes = [0.0_f32; 20];
        vignettes[16..18].copy_from_slice(&vignette);
        let mut theirs = Memory::new();
        let mut mix = Mix::new(&ours(&place), motion_blur);
        let game = game();
        // SAFETY: the signatures of the functions.
        unsafe {
            type One = unsafe extern "win64" fn(*mut Memory);
            type Two = unsafe extern "win64" fn(*mut Memory, *const c_void);
            type Scale = unsafe extern "win64" fn(*mut Memory, *const Numbers, *const Numbers, f32);
            let data = &raw mut *theirs;
            game.function::<Two>(START)(data, (&raw const place).cast());
            game.function::<One>(CLEAR)(data);
            (*data).set(MOTION_BLUR, motion_blur);
            for (factors, added, part, change) in &effects {
                game.function::<Scale>(SCALE)(data, factors, added, *part);
                game.function::<Two>(ADD)(data, ptr(change));
            }
            game.function::<Two>(ADD_VIGNETTE)(data, ptr(&vignettes));
            game.function::<One>(FINISH)(data);
        }
        for (factors, added, part, change) in &effects {
            mix.scale(&ours(factors), &ours(added), *part);
            mix.add(&self::change(change));
        }
        mix.add_vignette(&self::change(&vignettes).focus);
        let (look, change) = mix.finish();
        let close = |ours: &str, original: &str| {
            let numbers = |text: &str| -> Vec<f32> {
                text.split(|letter: char| !letter.is_ascii_digit() && !".-e".contains(letter))
                    .filter_map(|word| word.parse().ok()).collect()
            };
            numbers(ours).iter().zip(numbers(original)).all(|(ours, original)| (ours - original).abs() <= original.abs() * 1e-5)
        };
        // The last digits differ, as the game multiplies by one divided by the sum.
        let original = (ours(&theirs.get(0)), self::change(&theirs.get(CHANGE)));
        prop_assert!(close(&format!("{look:?}"), &format!("{:?}", original.0)), "{look:?} is not {:?}", original.0);
        prop_assert!(close(&format!("{change:?}"), &format!("{:?}", original.1)), "{change:?} is not {:?}", original.1);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn looks_begin_the_same() {
    const NEW: usize = 0x1428_4c680;
    let mut numbers = [UNSET; 22];
    // SAFETY: the signature of the constructor.
    unsafe {
        let new: unsafe extern "win64" fn(*mut Numbers) -> *mut Numbers = game().function(NEW);
        new(&raw mut numbers);
    }
    // It leaves open what does not matter, as there is no tint and no blur at the border.
    let numbers = numbers.map(|number| if number == UNSET { 0.0 } else { number });
    assert_eq!(Look::default(), ours(&numbers));
}

fn ptr<T>(value: &T) -> *const c_void {
    std::ptr::from_ref(value).cast()
}
