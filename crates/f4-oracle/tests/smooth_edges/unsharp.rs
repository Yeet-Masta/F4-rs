//! What blurs pictures, compared with the game.

use std::{ffi::c_void, ptr, sync::Mutex};

use f4_core::maths::{Sphere, Transform};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, is_close},
};
use f4_render::{
    View,
    finish_pass::{
        focus::{self, Parts, Sharp, WaterFog},
        screens::look::{Focus, RadialBlur},
    },
};
use glam::{Mat4, Vec3};
use proptest::prelude::*;

use super::{IMAGES, PARTS, STATE, UNSET, camera, nothing, same, size};

/// Constants for a shader, with four numbers each.
type Constants = [[f32; 4]; 32];

/// `ImageSpaceManager::pInstance`, which has what effects do at the moment.
const MANAGER: usize = 0x1467_220e8;
/// The camera that shaders use.
const CAMERA: usize = 0x1467_21ae0;
/// Whether the camera is in water: 3 if it is completely.
const IN_WATER: usize = 0x1467_21ccc;
/// The color of the fog in water, what it is multiplied with, and where it ends and begins.
const FOG_COLOR: usize = 0x1467_32d40;
const FOG_FACTOR: usize = 0x1467_23070;
const FOG_RANGE: usize = 0x1467_32d50;

/// An effect for whole pictures, with the constants for each of its steps.
struct Effect {
    this: Box<Memory>,
    parameters: Vec<Box<Memory>>,
    /// Those for corners and for pixels.
    values: Vec<[Constants; 2]>,
    lists: Vec<Box<[usize]>>,
}

impl Effect {
    /// Every image has the size that the game was told last.
    fn new(steps: usize) -> Self {
        let mut image = Memory::new();
        image.set(0x10, 1_i32);
        let mut values: Vec<_> = (0..steps).map(|_| [[[UNSET; 4]; 32]; 2]).collect();
        let parameters: Vec<_> = values
            .iter_mut()
            .map(|values| {
                let mut parameter = Memory::new();
                parameter.set(0x30, values[0].as_mut_ptr());
                parameter.set(0x40, values[1].as_mut_ptr());
                parameter
            })
            .collect();
        let addresses = parameters.iter().map(|parameter| parameter.address()).collect();
        let images = [image.address(); 8].into();
        let mut effect = Self { this: Memory::new(), parameters, values, lists: vec![addresses, images] };
        effect.parameters.push(image);
        effect.this.set(0x30, effect.lists[0].as_ptr());
        effect.this.set(0x48, effect.lists[1].as_ptr());
        effect
    }

    /// Gives it a list of objects at an offset.
    fn set_list(&mut self, offset: usize, list: Vec<usize>) {
        self.lists.push(list.into());
        self.this.set(offset, self.lists[self.lists.len() - 1].as_ptr());
        self.this.set(offset + 8, [32_u16; 4]);
    }

    /// Runs its function at an address.
    fn run(&mut self, game: &Game, address: usize) {
        steps();
        // SAFETY: the signature of `UpdateParams`, and of `Render` without its last argument, which is not used. The
        // object has the lists that they read.
        unsafe {
            let function: unsafe extern "win64" fn(*mut Memory, *const c_void, *const c_void) = game.function(address);
            function(&raw mut *self.this, ptr::null(), ptr::null());
        }
    }

    /// What it set for a step, for corners and for pixels.
    fn constants(&self, step: usize) -> [Constants; 2] {
        // SAFETY: the numbers are there. The game has written them behind the back of the compiler.
        unsafe { (&raw const self.values[step]).read_volatile() }
    }
}

/// Whether the first constants are ours, and the others are not set.
fn are_same(ours: &[[f32; 4]], original: &Constants) -> bool {
    let (set, rest) = original.split_at(ours.len());
    ours.iter().zip(set).all(|(ours, original)| same(*ours, original)) && rest.iter().all(|rest| *rest == [UNSET; 4])
}

fn number() -> impl Strategy<Value = f32> {
    0.0_f32..5.0
}

fn any_focus() -> impl Strategy<Value = Focus> {
    let strength = || prop_oneof![Just(0.0), number()];
    (strength(), 1.0_f32..2000.0, 0.25_f32..500.0, 0_u32..64, 0.0_f32..100.0, strength()).prop_map(
        |(strength, distance, range, mode, vignette_radius, vignette_strength)| Focus {
            strength,
            distance,
            range,
            mode: mode as f32,
            vignette_radius,
            vignette_strength,
        },
    )
}

fn fog() -> impl Strategy<Value = Option<([f32; 4], [f32; 4], [f32; 2])>> {
    let color = || [number(), number(), number(), number()];
    proptest::option::of((color(), color(), [number(), number()]))
}

/// Has the game know a focus, the fog in water, and a camera, while it does something.
fn with_focus<R>(
    game: &mut Game,
    focus: &Focus,
    fog: Option<([f32; 4], [f32; 4], [f32; 2])>,
    view: &View,
    size: [u32; 2],
    (manager, action): (&mut Memory, impl FnOnce(&mut Game) -> R),
) -> R {
    let &Focus { strength, distance, range, mode, vignette_radius, vignette_strength } = focus;
    let mut camera = Memory::new();
    camera.set(0x170, view.depths);
    let mut in_water = Memory::new();
    if fog.is_some() {
        in_water.set(0x40, [strength, distance, range, mode]);
        // What holds outside of water must not count.
        manager.set(0x10c, [77.0_f32, 77.0, 77.0, vignette_radius, vignette_strength, 77.0]);
        manager.set(0x70, in_water.address());
    } else {
        manager.set(0x10c, [strength, distance, range, vignette_radius, vignette_strength, mode]);
    }
    let (color, factor, [start, end]) = fog.unwrap_or_default();
    // SAFETY: the globals have these types, and the objects live until they are taken out again.
    unsafe {
        game.global::<usize>(MANAGER).write(manager.address());
        game.global::<usize>(CAMERA).write(camera.address());
        game.global::<u32>(IN_WATER).write(if fog.is_some() { 3 } else { 0 });
        game.global::<[f32; 4]>(FOG_COLOR).write(color);
        game.global::<[f32; 4]>(FOG_FACTOR).write(factor);
        game.global::<[f32; 3]>(FOG_RANGE).write([end, start, 0.0]);
        game.global::<[f32; 2]>(PARTS).write([1.0; 2]);
        game.global::<[u32; 2]>(IMAGES + 0x20).write(size);
        game.global::<[u32; 2]>(STATE + 0x78).write(size);
    }
    let result = action(game);
    // SAFETY: as above.
    unsafe {
        game.global::<usize>(MANAGER).write(0);
        game.global::<usize>(CAMERA).write(0);
        game.global::<u32>(IN_WATER).write(0);
        game.global::<[u32; 2]>(STATE + 0x78).write([0; 2]);
    }
    result
}

/// What our shaders get for the fog.
fn our_fog(fog: Option<([f32; 4], [f32; 4], [f32; 2])>) -> Option<WaterFog> {
    fog.map(|(color, factor, range)| WaterFog { color: std::array::from_fn(|part| color[part] * factor[part]), range })
}

/// What the game did with the steps of effects: their numbers, with others that say what.
static STEPS: Mutex<Vec<[usize; 3]>> = Mutex::new(Vec::new());

fn steps() -> Vec<[usize; 3]> {
    std::mem::take(&mut *STEPS.lock().unwrap())
}

/// Stands for `ImageSpaceEffect::SetEffect`.
extern "win64" fn set_effect(_: usize, step: u32, effect: usize, _: usize, _: u32) {
    STEPS.lock().unwrap().push([step as usize, effect, 0]);
}

/// Stands for `ImageSpaceEffect::SetTexture`. An image is known by its number, and that of the depth is behind it.
pub extern "win64" fn set_texture(effect: usize, slot: u32, image: *const c_void, _: u32) {
    if !image.is_null() {
        // SAFETY: the game's own images have these numbers.
        let [color, depth] = unsafe { image.byte_add(0x10).cast::<[i32; 2]>().read_unaligned() };
        STEPS.lock().unwrap().push([effect, slot as usize, color.max(depth) as usize]);
    }
}

/// Stands for `ImageSpaceEffect::Render`.
extern "win64" fn render(effect: usize, _: usize, _: usize) {
    STEPS.lock().unwrap().push([effect, usize::MAX, 0]);
}

/// Stands for `ImageSpaceEffect::ApplyEffectTextures`.
extern "win64" fn next_step(_: usize, step: u32) {
    STEPS.lock().unwrap().push([step as usize, 0, 0]);
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn focus_is_the_same(focus in any_focus(), fog in fog(), (transform, frustum) in camera(), size in size()) {
        const UPDATE: usize = 0x1428_d0eb0;
        const SET_EFFECT: usize = 0x1428_ce830;
        /// Where blur with one pixel to each side is in the list of effects.
        const BLUR: usize = 23;
        let view = View::new(&transform, &frustum);
        let mut effect = Effect::new(5);
        let other = Memory::new();
        effect.set_list(0x18, vec![other.address(); 8]);
        let mut has_fog = Memory::new();
        has_fog.set(4, fog.is_some());
        effect.this.set(0xb8, has_fog.address());
        // Each effect is known by its number.
        let numbers: Vec<_> = (0..256_usize).collect();
        let mut manager = Memory::new();
        manager.set(0x18, numbers.as_ptr());
        let mut game = game();
        // SAFETY: the stand-in has the signature of the original.
        unsafe { game.replace(SET_EFFECT, set_effect as *const c_void) };
        with_focus(&mut game, &focus, fog, &view, size, (&mut manager, |game| effect.run(game, UPDATE)));

        // Two numbers of the first constant are differences of sums here. The last one is a setting that no shader reads.
        let [_, original] = effect.constants(if fog.is_some() { 4 } else { 2 });
        let ours = focus::focus(&focus, &view);
        prop_assert!(ours[0][..3].iter().zip(&original[0]).all(|(ours, original)| (ours - original).abs() < 1e-3));
        prop_assert!(ours[1..].iter().zip(&original[1..]).all(|(&ours, original)| same(ours, original)));
        let parts = [0, 1].map(|index| original[4 + index]);
        match our_fog(fog) {
            Some(WaterFog { color, range: [start, end] }) => {
                prop_assert!(same(color, &parts[0]) && same([end, start, 0.0, 0.0], &parts[1]), "{parts:?}");
            }
            None => prop_assert_eq!(parts, [[UNSET; 4]; 2]),
        }
        let Parts { radius, near, far, .. } = Parts::of(&focus);
        prop_assert_eq!(steps(), [[1, BLUR - 1 + radius as usize, 0]]);
        // The game has a quicker shader if only what is far away is blurred, which does the same.
        let list = effect.lists.last().unwrap();
        let mixed = if fog.is_some() { [87, 95] } else { [86, 94] };
        prop_assert_eq!(list[2], mixed[usize::from(far && !near)]);
        let [_, shrink] = effect.constants(0);
        prop_assert!(focus::smaller(size).take(2).zip(shrink).all(|(ours, original)| same(ours, &original)));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn spots_of_light_are_the_same(
        focus in any_focus(), fog in fog(), (transform, frustum) in camera(), size in size(),
    ) {
        const RENDER: usize = 0x1428_75340;
        const ACQUIRE: usize = 0x141d_329d0;
        const SET_TEXTURE: usize = 0x1428_cf2d0;
        /// The two images that take turns, the depth, and the picture.
        const ONE: usize = 84;
        const OTHER: usize = 85;
        const DEPTH_OR_PICTURE: usize = 1;
        let view = View::new(&transform, &frustum);
        let functions = [render as *const c_void; 16];
        let mut steps_of_effect: [Box<Memory>; 5] = [(); 5].map(|()| Memory::new());
        steps_of_effect.iter_mut().for_each(|step| step.set(0, functions.as_ptr()));
        let addresses = steps_of_effect.each_ref().map(|step| step.address());
        let mut effect = Effect::new(5);
        effect.set_list(0x18, addresses.to_vec());
        let mut game = game();
        // SAFETY: the stand-ins have the signatures of the originals, as far as they use them.
        unsafe {
            game.replace(ACQUIRE, nothing as *const c_void);
            game.replace(SET_TEXTURE, set_texture as *const c_void);
        }
        let manager = &mut Memory::new();
        with_focus(&mut game, &focus, fog, &view, size, (manager, |game| effect.run(game, RENDER)));
        let steps: Vec<_> = steps()
            .into_iter()
            .map(|[step, slot, image]| (addresses.iter().position(|&address| address == step).unwrap(), slot, image))
            .collect();
        let Some(ours) = focus::bokeh(&focus, &view, size) else {
            prop_assert_eq!(steps, []);
            return Ok(());
        };

        // The image in place 0 is drawn into, and the others are one further than shaders count them.
        let join = if fog.is_some() { 4 } else { 3 };
        let expected = [
            (0, 0, ONE), (0, 1, DEPTH_OR_PICTURE), (0, 3, DEPTH_OR_PICTURE), (0, usize::MAX, 0),
            (1, 0, OTHER), (1, 1, ONE), (1, usize::MAX, 0),
            (2, 0, ONE), (2, 1, OTHER), (2, usize::MAX, 0),
            (join, 0, 1), (join, 1, DEPTH_OR_PICTURE), (join, 2, ONE), (join, 3, DEPTH_OR_PICTURE), (join, usize::MAX, 0),
        ];
        prop_assert_eq!(steps, expected);
        let [width, height] = size.map(|pixels| pixels as f32);
        for step in [0, join] {
            let [for_corners, for_pixels] = effect.constants(step);
            prop_assert!(same([width, height, width / 2.0, height / 2.0], &for_corners[0]));
            for (index, (ours, original)) in ours.into_iter().zip(for_pixels).enumerate() {
                // Distances have up to a billion here.
                let is_same = ours.iter().zip(original).all(|(ours, original)| (ours - original).abs() <= original.abs() * 1e-5 + 1e-4);
                prop_assert!(is_same, "{index}: {ours:?} is not {original:?}");
            }
        }
        for step in [1, 2] {
            prop_assert!(same(ours[1], &effect.constants(step)[1][1]));
        }
        if let Some(WaterFog { color, range: [start, end] }) = our_fog(fog) {
            let [_, original] = effect.constants(join);
            prop_assert!(same(color, &original[4]) && same([end, start, 0.0, 0.0], &original[5]));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn blur_away_from_a_point_is_the_same(numbers in prop::array::uniform7(number())) {
        const UPDATE: usize = 0x1428_99ff0;
        let [strength, ramp_up, start, ramp_down, down_start, x, y] = numbers;
        let blur = RadialBlur { strength, ramp_up, start, ramp_down, down_start, center: [x, y] };
        let mut manager = Memory::new();
        manager.set(0xf0, numbers);
        let mut effect = Effect::new(1);
        let game = game();
        // SAFETY: the globals have these types, and the object lives until it is taken out again.
        unsafe {
            game.global::<usize>(MANAGER).write(manager.address());
            game.global::<[f32; 2]>(PARTS).write([1.0; 2]);
            effect.run(&game, UPDATE);
            game.global::<usize>(MANAGER).write(0);
        }
        let [_, original] = effect.constants(0);
        prop_assert!(are_same(&focus::radial(&blur), &original), "{original:?}");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn blur_goes_away_from_the_same_point(
        (transform, frustum) in camera(), offset in prop::array::uniform3(-500.0_f32..500.0), radius in 1.0_f32..100.0,
    ) {
        const GET_BOUND_PARAMS: usize = 0x1428_9a0b0;
        const WORLD_CAMERA: usize = 0x1467_33070;
        // Near the origin, where a place in the world is precise enough to go through one matrix.
        let transform = Transform { translation: transform.translation / 64.0, ..transform };
        let view = View::new(&transform, &frustum);
        let thing = Sphere { center: view.position + Vec3::from(offset), radius };
        let mut camera = Memory::new();
        // The game keeps the rows of its matrix.
        let to_picture = view.combined() * Mat4::from_translation(-view.position);
        camera.set(0x120, to_picture.transpose().to_cols_array());
        camera.set(0x184, [0.0_f32, 1.0, 1.0, 0.0]);
        let sphere = thing.center.extend(thing.radius);
        let (mut point, mut start) = ([0.0_f32; 2], 0.0_f32);
        let game = game();
        // SAFETY: the signature of the function, whose first argument is the sphere. The global is a pointer.
        unsafe {
            game.global::<usize>(WORLD_CAMERA).write(camera.address());
            type Function = unsafe extern "win64" fn(*const glam::Vec4, *mut [f32; 2], *mut f32);
            game.function::<Function>(GET_BOUND_PARAMS)(&raw const sphere, &raw mut point, &raw mut start);
            game.global::<usize>(WORLD_CAMERA).write(0);
        }
        // Close to the plane of the camera, all numbers get huge.
        let depth = view.combined() * (thing.center - view.position).extend(1.0);
        let top = view.combined() * (thing.center + Vec3::Z * radius - view.position).extend(1.0);
        prop_assume!(depth.w.abs() > 5.0 && top.w.abs() > 5.0);
        let (our_point, our_start) = focus::around(&view, thing);
        let is_same = |ours: f32, original: f32| (ours - original).abs() < 2e-3;
        prop_assert!(our_point.into_iter().zip(point).all(|(ours, original)| is_same(ours, original)), "{our_point:?} is not {point:?}");
        prop_assert!(is_same(our_start, start), "{our_start} is not {start}");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn everything_is_seen_twice_the_same(apart in number(), hour in 0.0_f32..24.0) {
        const UPDATE: usize = 0x1428_99c70;
        /// The time of day in seconds.
        const TIME: usize = 0x1467_21b98;
        let mut manager = Memory::new();
        manager.set(0xec, apart);
        let mut effect = Effect::new(4);
        let game = game();
        // SAFETY: the globals have these types, and the object lives until it is taken out again.
        unsafe {
            game.global::<usize>(MANAGER).write(manager.address());
            game.global::<f32>(TIME).write(hour * 3600.0);
            effect.run(&game, UPDATE);
            game.global::<usize>(MANAGER).write(0);
        }
        let [_, original] = effect.constants(3);
        let ours = focus::twice(apart, hour);
        prop_assert!(same(ours[0], &original[0]), "{original:?}");
        // The game multiplies with a rounded part of a turn, and a day has 24 turns.
        let is_same = ours[1].iter().zip(original[1]).all(|(ours, original)| (ours - original).abs() < 1e-3);
        prop_assert!(is_same, "{:?} is not {:?}", ours[1], original[1]);
        prop_assert_eq!(original[2], [UNSET; 4]);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn everything_is_blurred_the_same(amount in 0.01_f32..7.0, size in size()) {
        const UPDATE: usize = 0x1428_98f80;
        const RENDER: usize = 0x1428_98d30;
        const UPDATE_BLUR: usize = 0x1428_97b10;
        const MAKE_SHARES: usize = 0x142b_4eee0;
        const RADIUS: usize = 0x1467_32e50;
        const DRAWING: usize = 0xb20;
        let mut manager = Memory::new();
        manager.set(0xe8, amount);
        let functions = [render as *const c_void; 16];
        let mut step = Memory::new();
        step.set(0, functions.as_ptr());
        let mut effect = Effect::new(18);
        effect.this.set(0, functions.as_ptr());
        effect.set_list(0x18, vec![step.address(); 18]);
        let mut game = game();
        // SAFETY: the stand-ins have the signatures of the originals, as far as they use them. The globals have these
        // types, and the object lives until it is taken out again. The function for the shares has no arguments.
        unsafe {
            game.replace(0x1428_ce670, next_step as *const c_void);
            game.replace(0x1428_ce4e0, nothing as *const c_void);
            game.replace(0x1428_ce5d0, nothing as *const c_void);
            game.global::<usize>(MANAGER).write(manager.address());
            game.global::<[f32; 2]>(PARTS).write([1.0; 2]);
            game.global::<[u32; 2]>(IMAGES + 0x20).write(size);
            effect.run(&game, UPDATE);
            game.function::<unsafe extern "win64" fn()>(MAKE_SHARES)();
        }
        let [[_, shrink], [_, enlarge]] = [0, 8].map(|step| effect.constants(step));
        prop_assert!(focus::smaller(size).take(2).zip(shrink).all(|(ours, original)| same(ours, &original)));
        prop_assert!(focus::larger(size, amount).take(2).zip(enlarge).all(|(ours, original)| same(ours, &original)));

        // It blurs with the shader for the next whole number of pixels. Below 1, it copies the sharp picture first.
        let radius = amount.ceil() as usize;
        let state = Memory::new();
        // SAFETY: the game keeps the state of drawing there, which is large enough.
        unsafe { game.thread_local::<usize>(DRAWING).write(state.address()) };
        effect.run(&game, RENDER);
        // SAFETY: as above.
        unsafe { game.thread_local::<usize>(DRAWING).write(0) };
        let order: Vec<_> = steps().into_iter().filter(|[_, slot, _]| *slot != usize::MAX).map(|[step, ..]| step).collect();
        let expected = if amount < 1.0 { vec![0, radius, 9, 8] } else { vec![0, radius, 8] };
        prop_assert_eq!(order, expected);

        let mut blur = Effect::new(2);
        blur.this.set(0xb0, radius as u32);
        // SAFETY: the globals have these types.
        unsafe {
            game.global::<f32>(RADIUS).write(amount);
            blur.run(&game, UPDATE_BLUR);
            game.global::<usize>(MANAGER).write(0);
        }
        for (step, ours) in focus::blur(size, amount).into_iter().enumerate() {
            let [_, original] = blur.constants(step);
            prop_assert_eq!(ours.len(), 2 * radius + 2);
            for (index, ours) in ours {
                let used = if index == 0 { 4 } else { 3 };
                let is_same = ours[..used].iter().zip(original[index]).all(|(&ours, original)| is_close(ours, original));
                prop_assert!(is_same, "{step}, {index}: {ours:?} is not {:?}", original[index]);
            }
            prop_assert_eq!(original[2 * radius + 2], [UNSET; 4]);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn settings_are_those_of_the_game() {
    let _: Sharp = game().settings(0);
}
