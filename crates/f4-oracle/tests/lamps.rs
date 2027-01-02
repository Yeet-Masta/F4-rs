//! Which lamps light what, how bright they are, how they flicker, and which of them have shadows, compared with the game.

use std::{
    ffi::c_void,
    ptr,
    sync::{MutexGuard, Once, OnceLock},
};

use f4_core::{
    maths::{Frustum, Sphere, Transform},
    random::Random,
};
use f4_formats::plugin;
use f4_forms::{
    Form, Forms,
    cell::{Cell, CellKind},
    light::Light,
    load_order::{Found, LoadOrder, Plugin},
    placed::PlacedObject,
};
use f4_oracle::{
    data,
    game::{self, Game},
    shading::{Memory, nothing},
};
use f4_render::{
    View,
    light::{
        Ambient, Lamp, LampShape, Sun,
        brightness::{brightness_at, middle_of_light},
        focus::{self, Focus, Focused},
        reach::{MOST_ON_CLEAR, SHADOW_DISTANCE, lamps_on},
    },
    shadow_pass::Shadow,
};
use f4_scene::{
    cell,
    light::{
        self,
        flicker::{Change, Flicker},
        rooms::{RoomLamps, Space},
    },
};
use glam::{Mat3, Quat, Vec3};
use proptest::prelude::*;

/// The game's `BSShaderManager::St`, which begins with the scene that is drawn.
const SCENE: usize = 0x1_4672_1b70;
/// How many pixels the images for shadows have without settings files.
const IMAGE_SIZE: u32 = 2048;
/// What counts the users of an object, so that the game never destroys ours.
const USERS: usize = 8;
const MANY: u32 = 1000;

/// The game, with what lamps need of its start.
fn game() -> MutexGuard<'static, Game> {
    /// Where the game keeps what hands out the items of lists, and what makes that.
    const ITEMS: (usize, usize) = (0x1_45c0_a1a0, 0x1_41bb_74a0);
    /// The same for the first thing in the list of each lamp.
    const FIRST_THING: (usize, usize) = (0x1_4672_3a10, 0x1_4285_bb70);
    const MAKE_SINES: usize = 0x1_41ba_88a0;
    /// Where the game finds `qsort` of the C runtime.
    const SORT: usize = 0x1_42c1_7a90;
    static READY: Once = Once::new();
    let game = game::game();
    // SAFETY: the signatures of these functions, which the game calls when it starts, and the types of the globals.
    READY.call_once(|| unsafe {
        for (place, start) in [ITEMS, FIRST_THING] {
            if (*game.global::<*const c_void>(place)).is_null() {
                game.function::<unsafe extern "win64" fn()>(start)();
            }
        }
        game.function::<unsafe extern "win64" fn()>(MAKE_SINES)();
        game.global::<*const c_void>(SORT).write(sort as *const c_void);
    });
    game
}

/// A light and its distance, as `UpdateQueuedObjectLightingStart` sorts them.
type Item = [usize; 2];

/// Stands for `qsort`, which these tests only need for such items. Equal ones keep their order, which Microsoft's does not
/// promise.
unsafe extern "win64" fn sort(
    items: *mut Item,
    count: usize,
    size: usize,
    compare: unsafe extern "win64" fn(*const Item, *const Item) -> i32,
) {
    if size != size_of::<Item>() {
        eprintln!("qsort got items of {size} bytes");
        std::process::abort();
    }
    // SAFETY: the game gives its own list with its own function.
    unsafe { std::slice::from_raw_parts_mut(items, count).sort_by(|a, b| compare(a, b).cmp(&0)) };
}

/// An object that one of the game's constructors without arguments has made.
fn construct(game: &Game, constructor: usize) -> Box<Memory> {
    let mut object = Memory::new();
    // SAFETY: the signature of all constructors that this is called with. Their objects are smaller than this.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(constructor)(&raw mut *object) };
    object.set(USERS, MANY);
    object
}

/// Gives an object a list of addresses, as a `BSTArray` has them. The list must live as long as the object is used.
fn set_list(object: &mut Memory, offset: usize, list: &[usize]) {
    object.set(offset, list.as_ptr());
    object.set(offset + 0x8, list.len() as u32);
    object.set(offset + 0x10, list.len() as u32);
}

/// The addresses in such a list.
fn list(object: &Memory, offset: usize) -> Vec<usize> {
    let (start, count) = (object.get::<*const usize>(offset), object.get::<u32>(offset + 0x10));
    // SAFETY: the game has made the list, or `set_list`.
    (0..count as usize).map(|index| unsafe { *start.add(index) }).collect()
}

/// A lamp as the game has it: the `NiPointLight` in the world, and the `BSLight` of the renderer.
struct GameLamp {
    light: Box<Memory>,
    drawn: Box<Memory>,
}

const POINT_LIGHT: usize = 0x1_41ba_87c0;

impl GameLamp {
    fn new(game: &Game, lamp: &Lamp) -> Self {
        let mut light = construct(game, POINT_LIGHT);
        let mut drawn = construct(game, 0x1_4285_a930);
        let Lamp { position: translation, rotation, scale, .. } = *lamp;
        light.set_transform(0x70, &Transform { rotation, translation, scale });
        light.set(0x12c, lamp.color);
        light.set(0x138, [lamp.radius; 3]);
        light.set(0x144, lamp.strength);
        light.set(0x170, lamp.falloff);
        drawn.set(0xb8, light.address());
        drawn.set(0x170, true);
        let shape = match lamp.shape {
            LampShape::Ball => 2_u32,
            LampShape::HalfBall => 3,
            LampShape::Box { middle, half_size, rotation } => {
                drawn.set_transform(0x60, &Transform { rotation, ..Transform::IDENTITY });
                drawn.set(0xa0, [middle, half_size]);
                5
            }
            LampShape::Cone { angle, power } => {
                drawn.set(0xa0, [power, (angle * 0.5).cos()]);
                6
            }
        };
        drawn.set(0x180, shape);
        if lamp.shadow.is_some() {
            drawn.set(0, shadow_methods(&drawn).as_ptr());
        }
        Self { light, drawn }
    }

    fn address(&self) -> usize {
        self.drawn.address()
    }
}

/// The methods of a `BSLight`, but it says that it has shadows.
fn shadow_methods(light: &Memory) -> &'static [usize; 16] {
    static METHODS: OnceLock<[usize; 16]> = OnceLock::new();
    extern "win64" fn has_shadows(_: usize) -> bool {
        true
    }
    METHODS.get_or_init(|| {
        // SAFETY: the constructor has set the address of more methods than this.
        let mut methods = unsafe { *light.get::<*const [usize; 16]>(0) };
        methods[3] = has_shadows as *const c_void as usize;
        methods
    })
}

/// The scene of the game with these lamps, in their order, as `ShadowSceneNode` keeps them.
struct GameScene {
    scene: Box<Memory>,
    lamps: Vec<GameLamp>,
    /// Without shadows, and with them.
    _lists: [Vec<usize>; 2],
}

const LAMPS: usize = 0x158;
const LAMPS_WITH_SHADOWS: usize = 0x170;
const SUN: usize = 0x1f8;

impl GameScene {
    fn new(game: &Game, lamps: &[Lamp]) -> Self {
        let objects: Vec<_> = lamps.iter().map(|lamp| GameLamp::new(game, lamp)).collect();
        let lists = [false, true].map(|has_shadow| {
            let chosen = lamps.iter().zip(&objects).filter(|(lamp, _)| lamp.shadow.is_some() == has_shadow);
            chosen.map(|(_, object)| object.address()).collect::<Vec<_>>()
        });
        let mut scene = Memory::new();
        set_list(&mut scene, LAMPS, &lists[0]);
        set_list(&mut scene, LAMPS_WITH_SHADOWS, &lists[1]);
        // SAFETY: the type of the global. Nothing in these tests uses it after the scene is gone.
        unsafe { game.global::<usize>(SCENE).write(scene.address()) };
        Self { scene, lamps: objects, _lists: lists }
    }

    /// The numbers of the lamps with these addresses.
    fn numbers(&self, addresses: &[usize]) -> Vec<usize> {
        let number = |address| self.lamps.iter().position(|lamp| lamp.address() == address).unwrap();
        addresses.iter().map(|&address| number(address)).collect()
    }
}

/// The light of lamps, from all sides and of the sun at a place, by `ShadowSceneNode::GetLuminanceAtPoint`.
fn original_brightness(game: &Game, scene: &GameScene, point: Vec3) -> [f32; 3] {
    type Brightness =
        unsafe extern "win64" fn(*const Memory, *const Vec3, *mut i32, *mut f32, *mut f32, usize, usize) -> f32;
    let (mut count, mut ambient, mut sun) = (0, 0.0, 0.0);
    // SAFETY: the signature, and the scene has all that it reads.
    let lamps = unsafe {
        game.function::<Brightness>(0x1_4281_1840)(
            &raw const *scene.scene,
            &raw const point,
            &raw mut count,
            &raw mut ambient,
            &raw mut sun,
            0,
            0,
        )
    };
    [lamps, ambient, sun]
}

/// In the order in which the game adds them up: first those without shadows.
fn our_brightness(lamps: &[Lamp], point: Vec3) -> f32 {
    let (with_shadow, without): (Vec<&Lamp>, _) = lamps.iter().partition(|lamp| lamp.shadow.is_some());
    brightness_at(without.into_iter().chain(with_shadow), point)
}

/// The numbers of the lamps that the game would draw a clear thing with.
fn original_lamps_on(game: &Game, scene: &GameScene, thing: Sphere, most: usize) -> Vec<usize> {
    const REACHED: usize = 0x140;
    type Update = unsafe extern "win64" fn(*mut Memory, *const Memory, bool, bool, bool, bool) -> bool;
    type Choose = unsafe extern "win64" fn(*const u8, *mut usize, u32, *const Memory, bool) -> u32;
    let mut node = Memory::new();
    node.set(USERS, MANY);
    node.set(0xb0, thing.center.extend(thing.radius).to_array());
    // No lamps are being replaced.
    node.set(REACHED, u32::MAX);
    let mut chosen = vec![0; most + 1];
    // `BSFadeNode::OnVisible` asks for a sorted list if the thing is smaller than this.
    let is_small = thing.radius < 150.0;
    // SAFETY: the signatures of `UpdateQueuedObjectLightingStart` and `CreateActiveLightList`. The node has no parent, and
    // the second gets room for as many lamps as it says.
    let count = unsafe {
        game.function::<Update>(0x1_4281_0dd0)(&raw mut *node, &raw const *scene.scene, true, false, is_small, true);
        let lights = ptr::from_ref(&*node).cast::<u8>().add(REACHED);
        let count = game.function::<Choose>(0x1_428b_9cf0)(
            lights,
            chosen.as_mut_ptr(),
            chosen.len() as u32,
            &raw const *scene.scene,
            false,
        );
        // Takes the node out of the lists of the lamps again, which are used for the next one.
        game.function::<unsafe extern "win64" fn(*const u8, *mut Memory)>(0x1_428b_9840)(lights, &raw mut *node);
        count
    };
    // The first is the sun.
    scene.numbers(&chosen[1..count as usize])
}

fn our_lamps_on(lamps: &[Lamp], thing: Sphere, most: usize) -> Vec<usize> {
    let number = |found: &Lamp| lamps.iter().position(|lamp| ptr::eq(lamp, found)).unwrap();
    lamps_on(lamps, thing, most).into_iter().map(number).collect()
}

/// A camera of the game. `frustum` has its sides as ours has them.
fn game_camera(game: &Game, place: &Transform, frustum: &Frustum) -> Box<Memory> {
    let mut camera = construct(game, 0x1_41ba_c3f0);
    // Otherwise it sees nothing nearer than a part of 10,000 of how far it sees.
    camera.set(0x180, 1e9_f32);
    camera.set_transform(0x30, place);
    camera.set_transform(0x70, place);
    let Frustum { left, right, top, bottom, near, far, orthographic } = *frustum;
    let mut sides = Memory::new();
    sides.set(0, [left, right, top, bottom, near, far]);
    sides.set(0x18, orthographic);
    // SAFETY: the signature of `NiCamera::SetViewFrustum`.
    unsafe {
        let set: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_41ba_c520);
        set(&raw mut *camera, &raw const *sides);
    }
    camera
}

/// Whether the camera sees anything of a lamp, and how many pixels the images for its shadows have if it has any.
fn original_view(game: &Game, lamp: &Lamp, place: &Transform, frustum: &Frustum) -> (bool, Option<u32>) {
    const HIDDEN: u32 = 0xff;
    const IMAGES: usize = 0x198;
    const NEXT: usize = 0xf0;
    let mut scene = GameScene::new(game, &[*lamp]);
    let camera = game_camera(game, place, frustum);
    let GameLamp { light, drawn } = &mut scene.lamps[0];
    // What `BSLight::SetShape` gives it.
    let mut shape = Memory::new();
    shape.set(USERS, MANY);
    let at_rest = Lamp { position: Vec3::ZERO, rotation: Mat3::IDENTITY, scale: 1.0, ..*lamp }.bound();
    shape.set(0x120, at_rest.center.extend(at_rest.radius).to_array());
    drawn.set(0x148, shape.address());
    let Some(shadow) = lamp.shadow else {
        let mut culling = Memory::new();
        // SAFETY: the signatures of the constructor of `NiCullingProcess`, its `SetFrustum`, and of
        // `BSLight::TestFrustumCull`. A camera has its frustum at the offset.
        let hidden = unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory, usize)>(0x1_41bc_4a60)(&raw mut *culling, 0);
            culling.set(0x18, camera.address());
            let set: unsafe extern "win64" fn(*mut Memory, usize) = game.function(0x1_41bc_4b70);
            set(&raw mut *culling, camera.address() + 0x160);
            let test: unsafe extern "win64" fn(*mut Memory, *const Memory) -> u32 = game.function(0x1_4285_acb0);
            test(&raw mut **drawn, &raw const *culling)
        };
        return (hidden != HIDDEN, None);
    };
    light.set(0xb0, lamp.position.extend(lamp.radius).to_array());
    let of_lamp = [(); 2].map(|()| construct(game, 0x1_41ba_c3f0));
    let of_lamp = of_lamp.map(Box::leak);
    let list = Memory::new();
    let mut images = Memory::new();
    for (number, camera) in of_lamp.iter().enumerate() {
        images.set(number * NEXT + 0x40, [camera.address(), list.address()]);
    }
    drawn.set(0x172, true);
    drawn.set(0x177, !shadow.never_fades);
    drawn.set(IMAGES, images.address());
    drawn.set(0x200, [shadow.near, lamp.radius]);
    let (count, update) = match lamp.shape {
        LampShape::Cone { angle, .. } => {
            // SAFETY: the signature of `BSLight::SetFrustumFOV`.
            unsafe {
                let see: unsafe extern "win64" fn(*mut Memory, f32, f32, *const Memory, f32, f32) =
                    game.function(0x1_4285_c570);
                see(&raw mut **drawn, angle, angle, &raw const *of_lamp[0], shadow.near, lamp.radius);
            }
            (1, 0x1_428d_9e40)
        }
        LampShape::HalfBall => (1, 0x1_428d_add0),
        LampShape::Ball | LampShape::Box { .. } => (2, 0x1_428d_add0),
    };
    drawn.set(0x190, count);
    // SAFETY: the signature of both functions named `UpdateCamerasI`. The lamp hangs on nothing, and has all images.
    let is_seen = unsafe {
        let update: unsafe extern "win64" fn(*mut Memory, *const Memory) -> bool = game.function(update);
        update(&raw mut **drawn, &raw const *camera)
    };
    let sizes = [0, 1].map(|number| images.get::<[u32; 4]>(number * NEXT + 0xd0));
    let [_, size, same, _] = sizes[0];
    assert_eq!(size, same);
    if count == 2 {
        assert_eq!(sizes[0], sizes[1]);
    }
    (is_seen, Some(size))
}

/// The sphere around the shape that the game makes for a cone, where no lamp has moved it.
fn original_cone(game: &mut Game, angle: f32, radius: f32) -> Sphere {
    /// What gives triangles to the graphics card, and makes the object for them.
    const SEND_TRIANGLES: usize = 0x1_41d2_6960;
    /// What makes the look of the shape, and what sets its flags. No test needs them.
    const LOOK: [usize; 2] = [0x1_427c_aac0, 0x1_427b_c3e0];
    static METHODS: [extern "win64" fn() -> usize; 128] = [nothing; 128];
    extern "win64" fn new_shape() -> usize {
        // The game keeps it.
        let shape = Box::leak(Memory::new());
        shape.set(0, METHODS.as_ptr());
        shape.address()
    }
    unsafe extern "win64" fn new_look(look: *mut usize) -> *mut usize {
        // SAFETY: the game gives the memory for it.
        unsafe { look.write(METHODS.as_ptr() as usize) };
        look
    }
    type Generate = unsafe extern "win64" fn(f32, f32, f32, u32, *const [f32; 4], bool) -> *const Memory;
    // As `ShadowSceneNode::AddLight` computes them.
    let side = (angle * 0.5).max(1_f32.to_radians()).min(160_f32.to_radians()).tan();
    let width = (side * side * 2.0).sqrt() * 1.22077;
    // SAFETY: the signature of `BSShaderUtil::GenerateCone`, and nobody draws the result.
    let sphere = unsafe {
        game.replace(LOOK[0], new_look as *const c_void);
        game.replace(LOOK[1], nothing as *const c_void);
        game.with_replaced(SEND_TRIANGLES, new_shape as *const c_void, |game| {
            let cone = game.function::<Generate>(0x1_4281_ef00)(width, width * radius, radius, 18, &[1.0; 4], false);
            ptr::from_ref(&*cone).cast::<u8>().add(0x120).cast::<[f32; 4]>().read()
        })
    };
    let [x, y, z, radius] = sphere;
    Sphere { center: Vec3::new(x, y, z), radius }
}

/// Gives the game the values that a renderer without settings files has, in a cell.
fn prepare_shadows(game: &Game) {
    const MOST_PIXELS: usize = 0x1_4673_33d0;
    const DISTANCE_SQUARED: usize = 0x1_4673_33d8;
    // SAFETY: the types of the globals, and the signature of `BSShaderManager::SetInterior`.
    unsafe {
        game.global::<u32>(MOST_PIXELS).write(IMAGE_SIZE);
        for is_room in [true, false] {
            game.global::<f32>(DISTANCE_SQUARED).write(0.0);
            game.function::<unsafe extern "win64" fn(bool)>(0x1_427d_6100)(is_room);
            assert_eq!(game.global::<f32>(DISTANCE_SQUARED).read(), SHADOW_DISTANCE * SHADOW_DISTANCE);
        }
    }
}

fn vector(range: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-range..range).prop_map(Vec3::from)
}

fn turn() -> impl Strategy<Value = Mat3> {
    (vector(1.0), 0.125_f32..1.0).prop_map(|(axis, w)| Mat3::from_quat(Quat::from_vec4(axis.extend(w)).normalize()))
}

fn shape() -> impl Strategy<Value = LampShape> {
    let sizes = prop::array::uniform3(1.0_f32..400.0).prop_map(Vec3::from);
    prop_oneof![
        Just(LampShape::Ball),
        Just(LampShape::HalfBall),
        (vector(300.0), sizes, turn()).prop_map(|(middle, half_size, rotation)| LampShape::Box {
            middle,
            half_size,
            rotation
        }),
        (0.0_f32..170.0, 1.0_f32..5.0).prop_map(|(angle, power)| LampShape::Cone { angle: angle.to_radians(), power }),
    ]
}

prop_compose! {
    fn lamp()(
        position in vector(500.0),
        rotation in turn(),
        color in prop::array::uniform3(0.0_f32..1.0),
        [radius, strength] in [8.0_f32..800.0, 0.0_f32..5.0],
        falloff in prop::array::uniform3(0.0_f32..3.0),
        shape in shape(),
        near in prop::option::of(1.0_f32..8.0),
    ) -> Lamp {
        let shadow = near.map(|near| Shadow { near, bias: 1.0, never_fades: false });
        Lamp { position, rotation, color: color.into(), radius, strength, falloff, shape, shadow, ..Lamp::default() }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_are_as_bright(
        lamps in prop::collection::vec(lamp(), 0..5),
        point in vector(600.0),
        sides in prop::array::uniform3(prop::array::uniform2(prop::array::uniform3(0.0_f32..1.0))),
        color in prop::array::uniform3(0.0_f32..1.0),
        strength in 0.0_f32..4.0,
    ) {
        let game = game();
        let ambient = Ambient { sides: sides.map(|sides| sides.map(Vec3::from)) };
        let sun = Sun {
            direction: Vec3::X, color: color.into(), effect_color: Vec3::ZERO, strength, image_strength: 7.0, glare: 0.0, fog_power: 0.0,
            has_shadows: false,
        };
        let mut scene = GameScene::new(&game, &lamps);
        let GameLamp { light: _light, drawn } =
            GameLamp::new(&game, &Lamp { color: sun.color, strength: sun.strength, ..Lamp::default() });
        scene.scene.set(SUN, drawn.address());
        // SAFETY: the signature of `BSShaderManager::SetDirectionalAmbientColors`.
        unsafe {
            let set: unsafe extern "win64" fn(*const [[Vec3; 2]; 3], *const Vec3, f32) = game.function(0x1_427d_64e0);
            set(&raw const ambient.sides, &Vec3::ZERO, 1.0);
        }
        let [original, of_sides, of_sun] = original_brightness(&game, &scene, point);
        let ours = our_brightness(&lamps, point);
        // The game takes an approximate root in some of it, and adds in another order.
        prop_assert!((ours - original).abs() <= original.abs().max(1.0) * 1e-5, "{ours} and {original}");
        prop_assert!((ambient.brightness() - of_sides).abs() < 1e-6, "{} and {of_sides}", ambient.brightness());
        prop_assert!((sun.brightness() - of_sun).abs() < 1e-6, "{} and {of_sun}", sun.brightness());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn light_seems_to_come_from_the_same_place(
        lamps in prop::collection::vec(lamp(), 0..6),
        place in vector(600.0),
        [forward, direction] in [turn(), turn()],
        color in prop::array::uniform3(0.0_f32..1.0),
        strength in 0.0_f32..1.5,
    ) {
        let game = game();
        let sun = Sun {
            direction: direction.x_axis, color: color.into(), effect_color: Vec3::ZERO, strength, image_strength: 7.0, glare: 0.0, fog_power: 0.0,
            has_shadows: false,
        };
        let forward = forward.x_axis;
        let mut scene = GameScene::new(&game, &lamps);
        let GameLamp { mut light, drawn } = GameLamp::new(&game, &Lamp { color: sun.color, strength, ..Lamp::default() });
        light.set(0x170, sun.direction);
        scene.scene.set(SUN, drawn.address());
        // SAFETY: the signature of `ShadowSceneNode::ComputeAverageLightPos`.
        unsafe {
            let compute: unsafe extern "win64" fn(*mut Memory, *const Vec3, *const Vec3) = game.function(0x1_4281_2cc0);
            compute(&raw mut *scene.scene, &raw const place, &raw const forward);
        }
        let original = scene.scene.get::<Vec3>(0x218);
        let ours = middle_of_light(lamps.iter().filter(|lamp| lamp.shadow.is_none()), &sun, place, forward);
        prop_assert!(ours.abs_diff_eq(original, 1e-2), "{ours} and {original}");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn clear_things_get_the_same_lamps(
        lamps in prop::collection::vec(lamp(), 0..12),
        center in vector(600.0),
        radius in prop_oneof![1.0_f32..150.0, Just(150.0), 150.0_f32..400.0],
        most in 1_usize..8,
    ) {
        let game = game();
        let scene = GameScene::new(&game, &lamps);
        let thing = Sphere { center, radius };
        prop_assert_eq!(our_lamps_on(&lamps, thing, most), original_lamps_on(&game, &scene, thing, most));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn cameras_see_the_same_lamps(
        lamp in lamp(),
        is_black in prop::bool::weighted(0.1),
        position in vector(3000.0),
        rotation in turn(),
        [width, height] in [0.25_f32..2.0, 0.25_f32..2.0],
        far in prop_oneof![100.0_f32..5000.0, Just(300_000.0)],
        away in prop_oneof![9 => Just(0.0), 1 => 190_000.0_f32..210_000.0],
        never_fades: bool,
        scale in 0.5_f32..2.0,
    ) {
        let game = game();
        prepare_shadows(&game);
        let color = if is_black { Vec3::ZERO } else { lamp.color };
        let is_cone = matches!(lamp.shape, LampShape::Cone { .. });
        // The original never shows cones that never fade. `DECISIONS.md` says why ours are there.
        let never_fades = never_fades && !is_cone;
        let shadow = lamp.shadow.map(|shadow| Shadow { never_fades, ..shadow });
        let lamp = Lamp { color, scale, shadow, position: lamp.position + Vec3::X * away, ..lamp };
        let place = Transform { rotation, translation: position, scale: 1.0 };
        let frustum =
            Frustum { left: -width, right: width, top: height, bottom: -height, near: 5.0, far, orthographic: false };
        let (is_seen, size) = original_view(&game, &lamp, &place, &frustum);
        prop_assert_eq!(lamp.is_in_view(&View::new(&place, &frustum)), is_seen);
        if let Some(size) = size {
            let ours = lamp.shadow_image_size(position, IMAGE_SIZE);
            // It is cut off after a power, whose last bit differs.
            prop_assert!(ours.abs_diff(size) <= 1, "{ours} and {size}");
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn lamps_flicker_alike(
        seed in 1_u32..,
        is_pulse: bool,
        [rate, strength, fade] in prop::array::uniform3(0.0_f32..1.0),
        movement in -5.0_f32..20.0,
        steps in prop::collection::vec(0.0_f32..0.25, 20),
    ) {
        type Update = unsafe extern "win64" fn(*const Memory, *const usize, usize, f32);
        let game = game();
        let light = Light {
            flags: if is_pulse { 0x80 << (seed & 1) } else { 8 },
            flicker_rate: rate,
            flicker_strength: strength,
            flicker_movement: movement,
            ..Light::default()
        };
        let mut form = Memory::new();
        form.set(0x154, light.flags);
        form.set(0x164, [rate, strength, movement]);
        form.set(0x180, fade);
        let theirs = construct(&game, POINT_LIGHT);
        let mut ours = Flicker::default();
        prop_assert_eq!(ours.angles, theirs.get::<[f32; 3]>(0x17c));
        let change = Change::of(&light).unwrap();
        prop_assert_eq!(change, if is_pulse { Change::Pulse } else { Change::Flicker });
        let random = &mut Random::new(seed);
        // SAFETY: the signature of `BSRandom::Init`.
        unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed) };
        for (number, seconds) in steps.into_iter().enumerate() {
            let glow = ours.update(change, &light, seconds, random);
            // SAFETY: the signature of `TESObjectLIGH::Update`. Nobody has placed the lamp.
            unsafe { game.function::<Update>(0x1_4032_16b0)(&raw const *form, &theirs.address(), 0, seconds) };
            prop_assert_eq!(ours.angles, theirs.get::<[f32; 3]>(0x17c), "after {} steps", number);
            let (original, offset) = (theirs.get::<f32>(0x144), theirs.get::<Vec3>(0x60));
            // The game multiplies in another order.
            prop_assert!((glow.strength * fade - original).abs() < 1e-6, "{} and {original}", glow.strength * fade);
            prop_assert!(glow.offset.abs_diff_eq(offset, 1e-5), "{} and {offset}", glow.offset);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_sun_has_the_same_sharper_shadows(
        sun in turn(),
        center in vector(1000.0),
        offset in vector(50.0),
        radius in 20.0_f32..300.0,
        from in vector(2000.0),
        most in prop_oneof![Just(1024_u32), Just(2048)],
    ) {
        const DEPTH_IMAGES: usize = 0x1_4385_09b0;
        const IMAGE: usize = 6;
        let game = game();
        let scene = GameScene::new(&game, &[Lamp { shape: LampShape::Ball, ..Lamp::default() }]);
        let mut drawn = Memory::new();
        let camera = game_camera(&game, &Transform::IDENTITY, &Frustum {
            left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 2.0, orthographic: false,
        });
        let list = Memory::new();
        let [mut thing, mut eye, mut images] = [(); 3].map(|()| Memory::new());
        thing.set(0xa0, center + offset);
        thing.set(0xb0, center.extend(radius).to_array());
        eye.set(0xa0, from);
        images.set(0x40, [camera.address(), list.address()]);
        drawn.set(0x180, 5_u32);
        drawn.set(0x198, images.address());
        drawn.set(0x208, thing.address());
        // SAFETY: the type of the global, and the signature of `BSShadowFrustumLight::UpdateCameraFocused`.
        unsafe {
            game.global::<[u32; 2]>(DEPTH_IMAGES + IMAGE * 0x18).write([most; 2]);
            let update: unsafe extern "win64" fn(*mut Memory, *const Vec3, *const Vec3, *const Memory) =
                game.function(0x1_428d_9820);
            update(&raw mut *drawn, &sun.x_axis, &sun.y_axis, &raw const *eye);
        }
        drop(scene);
        let [x, y, z, place] = camera.get::<[[f32; 4]; 4]>(0x70);
        let axis = |[x, y, z, _]: [f32; 4]| Vec3::new(x, y, z);
        let place = Transform {
            rotation: Mat3::from_cols(axis(x), axis(y), axis(z)),
            translation: axis(place),
            scale: place[3],
        };
        let [left, right, top, bottom, near, far] = camera.get(0x160);
        let orthographic = camera.get::<u8>(0x178) != 0;
        let frustum = Frustum { left, right, top, bottom, near, far, orthographic };
        let original = View::new(&place, &frustum);

        let ours = Focus::new(sun, Sphere { center, radius }, center + offset, from, most);
        let camera = ours.image.camera();
        prop_assert!(camera.view.abs_diff_eq(original.view, 1e-5));
        prop_assert!(camera.projection.abs_diff_eq(original.projection, 1e-5));
        prop_assert!(camera.position.abs_diff_eq(original.position, 1e-3));
        let [_, size, same, _] = images.get::<[u32; 4]>(0xd0);
        prop_assert_eq!(size, same);
        prop_assert!(ours.image.size.iter().all(|ours| ours.abs_diff(size) <= 1), "{:?} and {size}", ours.image.size);
        let LampShape::Box { middle, half_size, rotation } = ours.area else { panic!("a box") };
        prop_assert!(middle.abs_diff_eq(drawn.get(0xa0), 1e-2));
        prop_assert!(half_size.abs_diff_eq(drawn.get(0xac), 1e-2));
        prop_assert!(rotation.abs_diff_eq(place.rotation, 1e-6));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn rooms_have_the_same_lamps(
        // Rooms in a row with a passage to the next one, or to the first.
        count in 1_usize..6,
        is_ring: bool,
        steps in prop::collection::vec((0_usize..4, any::<u8>()), 1..12),
    ) {
        compare_rooms(&game(), count, is_ring, &steps)?;
    }
}

/// Each step moves the lamp with a number, so that it reaches the rooms whose bits are set.
fn compare_rooms(game: &Game, count: usize, is_ring: bool, steps: &[(usize, u8)]) -> Result<(), TestCaseError> {
    /// Where our rooms say whether the lamp reaches them, after all that the game uses.
    const IS_REACHED: usize = 0x1000;
    const PASSAGES: usize = 0x150;
    const ROOM_LAMPS: usize = 0x198;
    const PASSAGE_LAMPS: usize = 0x140;
    /// Stands for `BSMultiBoundRoom::QIntersects`, as the shapes of rooms are not part of this.
    unsafe extern "win64" fn is_reached(room: *const Memory, _: usize) -> u32 {
        // SAFETY: the game only has rooms from below.
        unsafe { (*room).get(IS_REACHED) }
    }
    let mut methods = [0; 80];
    methods[70] = is_reached as *const c_void as usize;

    let passages_of: Vec<Vec<usize>> = (0..count)
        .map(|room| {
            let before = if room > 0 { Some(room - 1) } else { is_ring.then(|| count - 1) };
            let after = (room + 1 < count || is_ring).then_some(room);
            before.into_iter().chain(after.filter(|&after| Some(after) != before)).collect()
        })
        .collect();
    let shared: Vec<_> = (0..count).map(|_| Memory::new()).collect();
    let portals: Vec<_> = shared
        .iter()
        .map(|shared| {
            let mut portal = Memory::new();
            portal.set(0x140, shared.address());
            portal
        })
        .collect();
    // The next item, the one before, and the passage.
    let mut items: Vec<Vec<[usize; 3]>> = passages_of
        .iter()
        .map(|passages| passages.iter().map(|&one| [0, 0, portals[one].address()]).collect())
        .collect();
    for items in &mut items {
        for index in 1..items.len() {
            items[index - 1][0] = items[index].as_ptr() as usize;
        }
    }
    let mut rooms: Vec<_> = items
        .iter()
        .map(|items| {
            let mut room = Memory::new();
            room.set(0, methods.as_ptr());
            room.set(PASSAGES, if items.is_empty() { ptr::null() } else { items.as_ptr() });
            room
        })
        .collect();
    let addresses: Vec<_> = rooms.iter().map(|room| room.address()).collect();
    let mut graph = Memory::new();
    set_list(&mut graph, 0x40, &addresses);
    let mut scene = GameScene::new(game, &[Lamp { strength: 1.0, radius: 9.0, ..Lamp::default() }; 4]);
    scene.scene.set(0x238, graph.address());

    let mut ours = RoomLamps::new(passages_of);
    for &(lamp, reached) in steps {
        let reaches = |room: usize| reached >> room & 1 != 0;
        for (number, room) in rooms.iter_mut().enumerate() {
            room.set(IS_REACHED, u32::from(reaches(number)));
        }
        // SAFETY: the signature of `ShadowSceneNode::UpdateQueuedLight`, and rooms and passages have all that it reads.
        unsafe {
            let update: unsafe extern "win64" fn(*const Memory, usize) = game.function(0x1_4281_0960);
            update(&raw const *scene.scene, scene.lamps[lamp].address());
        }
        ours.place(lamp, reaches);
        for (number, room) in rooms.iter().enumerate() {
            let original = scene.numbers(&list(room, ROOM_LAMPS));
            prop_assert_eq!(ours.lamps(Space::Room(number)).unwrap(), original, "room {}", number);
        }
        for (number, passage) in shared.iter().enumerate() {
            let original = scene.numbers(&list(passage, PASSAGE_LAMPS));
            prop_assert_eq!(ours.lamps(Space::Passage(number)).unwrap(), original, "passage {}", number);
        }
    }
    Ok(())
}

/// How far away a lamp with shadows is there. Its radius counts a little.
#[test]
#[ignore = "needs the game's executable"]
fn lamps_with_shadows_end_at_the_same_distance() {
    let game = game();
    prepare_shadows(&game);
    let frustum =
        Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 300_000.0, orthographic: false };
    let shadow = Some(Shadow { near: 1.0, bias: 1.0, never_fades: false });
    for shape in [LampShape::Ball, LampShape::HalfBall, LampShape::Cone { angle: 0.5, power: 1.0 }] {
        let lamp = Lamp { shape, shadow, radius: 800.0, ..Lamp::default() };
        let Sphere { center, radius } = lamp.bound();
        // With more than this distance, the square of it without that of the radius is too much.
        let end = SHADOW_DISTANCE.hypot(radius) - center.x;
        for (distance, expected) in [(end - 0.5, true), (end + 0.5, false)] {
            let lamp = Lamp { position: Vec3::X * distance, ..lamp };
            assert_eq!(original_view(&game, &lamp, &Transform::IDENTITY, &frustum).0, expected, "{lamp:?}");
            assert_eq!(lamp.is_in_view(&View::new(&Transform::IDENTITY, &frustum)), expected, "{lamp:?}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn spheres_around_cones_are_the_same() {
    let mut game = game();
    for (angle, radius) in [(0.5_f32, 100.0), (1.0, 512.0), (90.0, 300.0), (150.0, 800.0), (200.0, 64.0), (350.0, 10.0)]
    {
        let angle = angle.to_radians();
        let original = original_cone(&mut game, angle, radius);
        let ours = Lamp { shape: LampShape::Cone { angle, power: 1.0 }, radius, ..Lamp::default() }.bound();
        assert!(ours.center.abs_diff_eq(original.center, original.radius * 1e-5), "{ours:?} and {original:?}");
        assert!((ours.radius - original.radius).abs() < original.radius * 1e-5, "{ours:?} and {original:?}");
    }
}

/// Things are added to the game's list and to ours, in and out of talks.
#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_have_sharper_shadows() {
    const LIST: usize = 0x1_4672_31c0;
    const MOST: [usize; 2] = [0x1_4672_31c8, 0x1_4672_31cc];
    const COUNT: usize = 0x1_4672_31d0;
    /// The values of the two settings, from which the game takes the limits when it starts.
    const SETTINGS: [usize; 2] = [0x1_438c_93e0, 0x1_438c_93f8];
    const THING: usize = 0x208;
    let game = game();
    // SAFETY: the types of the globals.
    let limits = SETTINGS.map(|setting| unsafe { game.global::<u32>(setting).read() });
    assert_eq!(limits.map(|limit| limit as usize), [focus::MOST, focus::MOST_IN_TALKS]);
    let mut random = Random::new(3);
    for in_talk in [false, true].into_iter().cycle().take(200) {
        let shadows: Vec<_> = (0..focus::MOST_IN_TALKS).map(|_| Memory::new()).collect();
        let list: Vec<_> = shadows.iter().map(|shadow| shadow.address()).collect();
        let things: Vec<_> = (0..6).map(|_| Memory::new()).collect();
        // SAFETY: the types of the globals.
        unsafe {
            game.global::<*const usize>(LIST).write(list.as_ptr());
            for (place, limit) in MOST.into_iter().zip(limits) {
                game.global::<u32>(place).write(limit);
            }
            game.global::<u32>(COUNT).write(0);
        }
        let mut ours = Focused::new(if in_talk { focus::MOST_IN_TALKS } else { focus::MOST });
        for _ in 0..8 {
            let thing = random.below(6) as usize;
            ours.add(thing);
            // SAFETY: the signature of `DrawWorld::SetSunShadowFocusTarget`.
            let has_room = unsafe {
                let add: unsafe extern "win64" fn(*const Memory, bool) -> bool = game.function(0x1_4285_7ae0);
                add(&raw const *things[thing], in_talk)
            };
            assert_eq!(ours.has_room(), has_room);
            // SAFETY: the type of the global.
            let count = unsafe { game.global::<u32>(COUNT).read() } as usize;
            let theirs = shadows[..count].iter().map(|shadow| {
                let address = shadow.get::<usize>(THING);
                things.iter().position(|thing| thing.address() == address).unwrap()
            });
            assert_eq!(ours.things(), theirs.collect::<Vec<_>>());
        }
    }
}

/// The lamps in a room of the owner, where they stand without their meshes.
fn lamps_of(forms: &Forms, plugin: &Plugin, data: &[u8], cell: &Form<Cell>) -> Vec<Lamp> {
    let things: Vec<Form<PlacedObject>> = cell::things([(plugin, data)], cell.id).unwrap();
    let others = things.iter().map(|thing| (thing.id, thing)).collect();
    let lamp = |thing: &Form<PlacedObject>| {
        let kind = forms.lights.get(thing.data.base?.id)?;
        let area = light::lamp_box(&thing.data, forms, &others);
        light::lamp(&kind.data, &thing.data, thing.flags, &cell::place(&thing.data), area)
    };
    things.iter().filter_map(lamp).collect()
}

/// In rooms of the owner, random places are as bright, random things get the same lamps, and random cameras see the same
/// ones, with images for shadows that are as large.
#[test]
#[ignore = "needs the game's executable and files"]
fn rooms_of_the_owner_are_lit_alike() {
    const PLACES: usize = 20;
    /// Takes one of so many rooms, or all if the variable `F4_ALL_LAMPS` is set.
    const SAMPLE: usize = 20;
    let path = data::folder().join("Fallout4.esm");
    let contents = std::fs::read(&path).unwrap();
    let header = plugin::read(&contents).unwrap().0;
    let written = path.metadata().unwrap().modified().unwrap();
    let order = LoadOrder::new(vec![Found { name: "Fallout4.esm".into(), written, header }], &[], "").unwrap();
    let plugin = &order.plugins()[0];
    let mut forms = Forms::default();
    forms.load(plugin, &contents, None).unwrap();
    let step = if std::env::var_os("F4_ALL_LAMPS").is_some() { 1 } else { SAMPLE };
    let rooms = forms.cells.iter().filter(|cell| matches!(cell.data.kind, Some(CellKind::Room(_)))).step_by(step);

    let game = game();
    prepare_shadows(&game);
    let random = &mut Random::new(5);
    let [mut lit, mut crowded, mut seen, mut with_shadow, mut total] = [0; 5];
    for room in rooms {
        let lamps = lamps_of(&forms, plugin, &contents, room);
        if lamps.is_empty() {
            continue;
        }
        total += lamps.len();
        let scene = GameScene::new(&game, &lamps);
        for _ in 0..PLACES {
            let near = &lamps[random.below(lamps.len() as u32) as usize];
            let mut any = |range: f32| Vec3::from([(); 3].map(|()| random.between(-range, range)));
            let point = near.position + any(near.radius);
            let [original, ..] = original_brightness(&game, &scene, point);
            let ours = our_brightness(&lamps, point);
            assert!((ours - original).abs() <= original.max(1.0) * 1e-5, "{}: {ours} and {original}", room.id);
            lit += usize::from(original > 0.0);

            let thing = Sphere { center: point, radius: any(100.0).x.abs() * 2.0 };
            let chosen = our_lamps_on(&lamps, thing, MOST_ON_CLEAR);
            assert_eq!(chosen, original_lamps_on(&game, &scene, thing, MOST_ON_CLEAR), "{}", room.id);
            crowded += usize::from(chosen.len() == MOST_ON_CLEAR);
        }
        let mut any = |range: f32| random.between(-range, range);
        let place = Transform {
            rotation: Mat3::from_euler(glam::EulerRot::XYZ, any(3.0), any(3.0), any(3.0)),
            translation: lamps[0].position + Vec3::new(any(500.0), any(500.0), any(50.0)),
            scale: 1.0,
        };
        let frustum = Frustum {
            left: -0.8,
            right: 0.8,
            top: 0.45,
            bottom: -0.45,
            near: 15.0,
            far: 10_000.0,
            orthographic: false,
        };
        let view = View::new(&place, &frustum);
        for lamp in &lamps {
            let is_endless_cone =
                matches!(lamp.shape, LampShape::Cone { .. }) && lamp.shadow.is_some_and(|shadow| shadow.never_fades);
            if is_endless_cone {
                continue;
            }
            let (is_seen, size) = original_view(&game, lamp, &place, &frustum);
            assert_eq!(lamp.is_in_view(&view), is_seen, "{}: {lamp:?}", room.id);
            assert!(
                size.is_none_or(|size| lamp.shadow_image_size(place.translation, IMAGE_SIZE).abs_diff(size) <= 1),
                "{lamp:?}"
            );
            seen += usize::from(is_seen);
            with_shadow += usize::from(size.is_some());
        }
    }
    println!(
        "{total} lamps, {seen} seen, {with_shadow} with shadows; {lit} places with light, {crowded} crowded things"
    );
    assert!(total > 500 && seen > 50 && with_shadow > 10 && lit > 200);
}
