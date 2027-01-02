//! Cameras, lights and glasses: the game's own functions set up their stages, and ours are the same.

use std::{
    ffi::{CString, c_char, c_void},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use f4_core::{maths::Sphere, name::Name, random::Random, settings};
use f4_oracle::{
    game::{Game, game, text},
    shading::nothing,
};
use f4_ui::{
    Depth,
    models::{
        stage::{Background, Cone, Effect, Front, ImageSize, Light, LightShape, Stage, Stages},
        usual,
        view::{CameraSettings, MonitorSize, View},
    },
};
use glam::{Mat3, Vec2, Vec3};

use super::{Address, call, locked, read, write, zeros};

/// The sizes of the picture, of the window, and of the image of the Pip-Boy.
const PICTURE: [usize; 2] = [0x1_4654_1f70, 0x1_4384_fd30];
const WINDOW: usize = 0x1_4654_1f68;
const MONITOR: usize = 0x1_4385_04b0;

/// Fields of `Interface3D::Renderer`.
pub mod field {
    pub const OPACITY: usize = 0x48;
    pub const IS_ON: usize = 0x4c;
    pub const SHOWS_THING: usize = 0x4d;
    pub const CLEARS: usize = 0x50;
    pub const IS_SHARP: usize = 0x53;
    pub const MULTIPLIED: usize = 0x54;
    pub const IS_ALWAYS_DRAWN: usize = 0x55;
    pub const SEES_FAR: usize = 0x58;
    pub const BACKGROUND: usize = 0x5c;
    pub const EFFECT: usize = 0x60;
    pub const SIZE: usize = 0x68;
    pub const DEPTH: usize = 0x74;
    pub const THING: usize = 0x88;
    pub const CAMERAS: usize = 0x1a8;
    pub const FRONT_LIGHTS: usize = 0x1c8;
    pub const THING_LIGHTS: usize = 0x1e0;
    pub const BRIGHTNESS: usize = 0x1f8;
    pub const NAMES: usize = 0x210;
    pub const SUN: usize = 0x230;
    pub const FRONT_SCENE: usize = 0x238;
}

/// Tells the game how large the picture is.
pub fn set_size(game: &Game, size: [u32; 2]) {
    let monitor: MonitorSize = game.settings(0);
    for (place, size) in [(PICTURE[0], size), (PICTURE[1], size), (WINDOW, size)] {
        write(place, 0, size);
    }
    write(MONITOR, 0, [monitor.width, monitor.height]);
}

/// A name of the game, which stays.
pub fn name(game: &Game, text: &str) -> Address {
    let text = CString::new(text).unwrap();
    let mut entry = 0;
    call!(game, 0x1_41b4_1d40, fn(&mut Address, *const c_char), &mut entry, text.as_ptr());
    entry
}

/// The text of a `BSFixedString`.
fn named(entry: Address) -> Option<String> {
    const TEXT: usize = 0x18;
    // SAFETY: the text comes after the head of the entry.
    (entry != 0).then(|| unsafe { text((entry + TEXT) as *const _) }).filter(|text| !text.is_empty())
}

/// Makes a stage of the game, or gives the one that has this name.
pub fn create(game: &Game, stage: &str, depth: u32, width: f32) -> Address {
    let name = name(game, stage);
    call!(game, 0x1_40ae_59b0, fn(&Address, u32, f32, bool) -> Address, &name, depth, width, false)
}

/// The stage of the game with a name.
pub fn find(game: &Game, stage: &str) -> Address {
    let name = name(game, stage);
    call!(game, 0x1_40ae_5ca0, fn(&Address) -> Address, &name)
}

/// The number that the game has for a depth.
fn number_of(depth: Depth) -> u32 {
    match depth {
        Depth::UnderHud => 1,
        Depth::Book => 2,
        Depth::Scope => 3,
        Depth::Hud => 5,
        Depth::Standard => 6,
        Depth::StandardModel => 7,
        Depth::Pipboy => 8,
        Depth::Terminal => 9,
        Depth::GameMessage => 10,
        Depth::Pause => 11,
        Depth::Fader => 12,
        Depth::LoadingModel => 13,
        Depth::Loading => 14,
        Depth::Message => 15,
        Depth::ButtonBar => 16,
        Depth::AboveButtonBar => 17,
        Depth::Debug => 18,
        Depth::Console => 19,
        Depth::Cursor => 20,
    }
}

/// What both can be asked about a light.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    kind: u32,
    place: Vec3,
    color: Vec3,
    radius: f32,
    brightness: f32,
    width: f32,
}

fn lights(stage: Address, offset: usize) -> Vec<Seen> {
    /// `Interface3D::Renderer::LightParams`: its kind, how wide it is, and at the end the light.
    const SIZE: usize = 0x28;
    let (items, count): (Address, u32) = (read(stage, offset), read(stage, offset + 0x10));
    let seen = |index: usize| {
        let item = items + index * SIZE;
        let light: Address = read(item, 0x20);
        Seen {
            kind: read(item, 0),
            place: read(light, 0x60),
            color: read(light, 0x12c),
            radius: read(light, 0x138),
            brightness: read(light, 0x144),
            width: if read::<u32>(item, 0) == 2 { 0.0 } else { read(item, 4) },
        }
    };
    (0..count as usize).map(seen).collect()
}

fn ours(light: &Light) -> Seen {
    let &Light { place, color, radius, brightness, shape } = light;
    let (kind, width) = match shape {
        LightShape::Ball => (2, 0.0),
        LightShape::Cone { width, has_shadows } => (u32::from(has_shadows), width),
    };
    Seen { kind, place, color, radius, brightness, width }
}

/// Compares the lights in one of the two lists of a stage.
#[track_caller]
pub fn compare_lights(stage: Address, offset: usize, lights_of: &[Light]) {
    assert_eq!(lights_of.iter().map(ours).collect::<Vec<_>>(), lights(stage, offset));
}

/// The files that were loaded.
pub fn locked_files() -> Vec<String> {
    locked(&LOADED).iter().map(|(file, _)| file.clone()).collect()
}

/// Compares all that a stage has. `place` is where the game has put the model in front.
#[track_caller]
pub fn compare(game: &Game, theirs: Address, ours_is: &Stage, size: [u32; 2]) {
    use field::*;
    let about = &*ours_is.name;
    assert_eq!(named(read(theirs, 0x208)).as_deref(), Some(about));
    assert_eq!(read::<u32>(theirs, DEPTH), number_of(ours_is.depth), "{about}");
    let flag = |offset| read::<u8>(theirs, offset) != 0;
    let flags = [IS_ON, SHOWS_THING, IS_SHARP, MULTIPLIED, IS_ALWAYS_DRAWN, CLEARS, CLEARS + 1, CLEARS + 2].map(flag);
    let Stage { is_on, shows_thing, is_sharp, has_multiplied_colors, is_always_drawn, .. } = *ours_is;
    let (starts_empty, in_front) = (ours_is.starts_empty, ours_is.starts_in_front);
    let expected =
        [is_on, shows_thing, is_sharp, has_multiplied_colors, is_always_drawn, starts_empty, in_front, in_front];
    assert_eq!(expected, flags, "{about}: flags");
    let background = match ours_is.background {
        Background::World => 0,
        Background::Still => 1,
        Background::Color => 2,
    };
    let effect = match ours_is.effect {
        Effect::None => 0,
        Effect::Monitor => 1,
        Effect::Glass => 2,
        Effect::GlassOverThing => 3,
        Effect::Chosen => 4,
        Effect::Whole => 5,
        Effect::WholeStill => 6,
    };
    let image = match ours_is.size {
        ImageSize::Monitor => 0,
        ImageSize::Picture => 1,
        ImageSize::Paper => 2,
    };
    let modes = [BACKGROUND, EFFECT, SIZE].map(|offset| read::<u32>(theirs, offset));
    assert_eq!([background, effect, image], modes, "{about}: background, effect and size");
    assert_eq!(ours_is.opacity, read::<f32>(theirs, OPACITY), "{about}");
    let names = [0, 8, 16, 24].map(|offset| named(read(theirs, NAMES + offset)));
    let Stage { screen, shadow, .. } = ours_is;
    let expected = [screen.shape, screen.material, shadow.shape, shadow.material];
    assert_eq!(expected, names.each_ref().map(Option::as_deref), "{about}: triangles");
    compare_lights(theirs, FRONT_LIGHTS, &ours_is.front_lights);
    compare_lights(theirs, THING_LIGHTS, &ours_is.thing_lights);
    let sun: Address = read(theirs, SUN);
    assert_eq!(ours_is.sun.is_some(), sun != 0, "{about}");
    if let Some(ours) = ours_is.sun {
        let axes = [0x30, 0x40, 0x50].map(|offset| read::<Vec3>(sun, offset));
        let theirs = Mat3::from_cols(axes[0], axes[1], axes[2]);
        assert!(ours.rotation.abs_diff_eq(theirs, 1e-6), "{about}: {:?} {theirs:?}", ours.rotation);
        assert_eq!((ours.color, ours.brightness), (read(sun, 0x12c), read(sun, 0x144)));
    }
    let camera = camera_of(theirs);
    compare_camera(game, camera, &ours_is.view, image_size(game, ours_is.size, size));
}

fn image_size(game: &Game, image: ImageSize, picture: [u32; 2]) -> [u32; 2] {
    let monitor: MonitorSize = game.settings(0);
    if image == ImageSize::Monitor { [monitor.width, monitor.height] } else { picture }
}

/// The camera that the game uses for a stage.
fn camera_of(stage: Address) -> Address {
    use field::*;
    let place = match (read::<u32>(stage, SIZE), read::<bool>(stage, SEES_FAR)) {
        (0, _) => 0,
        (_, false) => 1,
        (_, true) => 2,
    };
    read(stage, CAMERAS + place * 8)
}

fn compare_camera(_: &Game, camera: Address, view: &View, size: [u32; 2]) {
    let ours = view.frustum(size);
    let sides = [ours.left, ours.right, ours.top, ours.bottom, ours.near, ours.far];
    let theirs: [f32; 6] = read(camera, 0x160);
    for (ours, theirs) in sides.into_iter().zip(theirs) {
        // `tanf` of another library.
        assert!((ours - theirs).abs() <= theirs.abs() * 1e-6, "{sides:?} {theirs}");
    }
    let axes = [0x70, 0x80, 0x90].map(|offset| read::<Vec3>(camera, offset));
    let turn = View::CAMERA.rotation;
    assert!(turn.abs_diff_eq(Mat3::from_cols(axes[0], axes[1], axes[2]), 1e-6), "{axes:?}");
    assert_eq!(read::<Vec3>(camera, 0xa0), Vec3::ZERO);
}

/// The models that were loaded: their files, and the node that the game got.
pub static LOADED: Mutex<Vec<(String, Address)>> = Mutex::new(Vec::new());

/// Stands for `BSModelDB::Demand` with a place for an entry, which has the model at 0x20.
unsafe extern "win64" fn demand_entry(path: *const u8, entry: *mut Address, _: Address) -> u32 {
    let model = zeros(0x40);
    write(model, 0x20, node(path));
    // SAFETY: the callers have a place for it.
    unsafe { entry.write(model) };
    0
}

/// The same with a place for the model itself.
unsafe extern "win64" fn demand_model(path: *const u8, model: *mut Address, _: Address) -> u32 {
    // SAFETY: as above.
    unsafe { model.write(node(path)) };
    0
}

static NODES: Mutex<Vec<Address>> = Mutex::new(Vec::new());

/// An empty node that the test has made before, and notes for which file.
fn node(path: *const u8) -> Address {
    let node = locked(&NODES).pop().expect("there are nodes");
    // SAFETY: the callers pass the name of a file.
    locked(&LOADED).push((unsafe { text(path) }, node));
    node
}

/// Makes empty nodes of the game for the next models.
pub fn prepare_nodes(game: &Game) {
    locked(&LOADED).clear();
    let mut nodes = locked(&NODES);
    while nodes.len() < 8 {
        // A `BSFadeNode`, as the game wants the models of some menus to be one.
        let node = zeros(0x1c0);
        call!(game, 0x1_427d_04c0, fn(Address) -> Address, node);
        // One reference stays, so that it is never freed.
        write(node, 8, 100_u32);
        nodes.push(node);
    }
}

extern "win64" fn itself(node: Address) -> Address {
    node
}

/// Compares the model that the game has put in front with ours.
#[track_caller]
fn compare_front(stage: &Stage, file: usize) {
    let Front::Model { path, place, scale } = stage.front else { panic!("{} has a model", &*stage.name) };
    let loaded = locked(&LOADED);
    let (theirs, node) = &loaded[file];
    let plain = |path: &str| path.replace('\\', "/").to_ascii_lowercase();
    assert_eq!(path.map(plain), Some(plain(theirs)));
    assert_eq!(read::<Vec3>(*node, 0x60), place, "{theirs}");
    assert_eq!(read::<f32>(*node, 0x6c), scale, "{theirs}");
}

/// The game, ready to make stages.
pub fn prepared() -> MutexGuard<'static, Game> {
    let mut game = game();
    let replaced: [(usize, *const c_void); 7] = [
        // `NiTexture::SetAllowDegrade`, and the two `BSModelDB::Demand`.
        (0x1_41ba_55b0, nothing as *const c_void),
        (0x1_41c8_df60, demand_entry as *const c_void),
        (0x1_41c8_e0c0, demand_model as *const c_void),
        // `RegisterSink`, and the graphs of animations.
        (0x1_40a0_2a40, nothing as *const c_void),
        (0x1_4082_18e0, nothing as *const c_void),
        // `VatsEffectControl::ClearTargets` and `Disable`.
        (0x1_401e_8650, nothing as *const c_void),
        (0x1_401e_82a0, nothing as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures are those of the originals, or nothing is read of them.
        unsafe { game.replace(address, function) };
    }
    /// The memory for items of lists, and what makes it when the program starts.
    const ITEMS: (usize, usize) = (0x1_45c0_a1a0, 0x1_41bb_74a0);
    if read::<Address>(ITEMS.0, 0) == 0 {
        call!(game, ITEMS.1, fn());
    }
    game
}

const SIZES: [[u32; 2]; 5] = [[1920, 1080], [1280, 800], [1024, 768], [3440, 1440], [1680, 1050]];

/// Settings for cameras that see something. Others are for no one, and the game divides by zero with them.
fn camera_settings(game: &Game, seed: u32) -> CameraSettings {
    let settings: CameraSettings = game.settings(seed);
    let is_useful = |near: f32, far: f32| near > 0.0 && far > near;
    let CameraSettings { width, near, far, long_near, long_far } = settings;
    if (1.0..500.0).contains(&width) && is_useful(near, far) && is_useful(long_near, long_far) {
        settings
    } else {
        game.settings(0)
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn cameras_see_the_same() {
    let game = prepared();
    let mut random = Random::new(7);
    for round in 0..300_u32 {
        let size = SIZES[round as usize % SIZES.len()];
        set_size(&game, size);
        let settings = camera_settings(&game, round);
        let width = if round % 3 == 0 { 0.0 } else { 20.0 + random.below(100) as f32 };
        let stage = create(&game, &format!("Camera {round}"), 6, width);
        let sees_far = random.below(2) == 1;
        let monitor = random.below(3) == 0;
        write(stage, field::SEES_FAR, sees_far && !monitor);
        write(stage, field::SIZE, u32::from(!monitor));
        let size = image_size(&game, if monitor { ImageSize::Monitor } else { ImageSize::Picture }, size);
        let view = View::new(Some(width), sees_far && !monitor, &settings);
        compare_camera(&game, camera_of(stage), &view, size);
        for _ in 0..20 {
            let part = |random: &mut Random| random.below(1001) as f32 / 1000.0;
            let pixel = Vec2::new(part(&mut random) * size[0] as f32, part(&mut random) * size[1] as f32);
            let distance = random.below(2000) as f32;
            let mut theirs = Vec3::ZERO;
            call!(
                game,
                0x1_40ae_6e60,
                fn(Address, &mut Vec3, &Vec2, f32, bool),
                stage,
                &mut theirs,
                &pixel,
                distance,
                false
            );
            let ours = view.behind_pixel(pixel, size, distance);
            assert!(ours.abs_diff_eq(theirs, 1e-6 * distance.max(1.0) * 2.0), "{pixel}: {ours} {theirs}");
            // And back.
            let point = ours + Vec3::new(0.0, random.below(20) as f32 - 10.0, 0.0);
            let mut back = [f32::NAN; 2];
            let [x, y] = &mut back;
            call!(
                game,
                0x1_41ba_d940,
                fn(Address, &Vec3, &mut f32, &mut f32, f32),
                camera_of(stage),
                &point,
                x,
                y,
                1e-5
            );
            match view.in_picture(point, size) {
                Some(ours) => assert!(ours.abs_diff_eq(back.into(), 2e-6 * ours.length().max(1.0)), "{ours} {back:?}"),
                None => assert!(back[0].is_nan()),
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn glasses_are_set_up_the_same() {
    /// What tells them about each frame.
    const FRAMES: usize = 0x1_45a6_00f8;
    let game = prepared();
    write(FRAMES, 0, zeros(0x100));
    for (round, size) in SIZES.into_iter().enumerate() {
        let seed = round as u32;
        set_size(&game, size);
        let camera = camera_settings(&game, seed);
        let glass: usual::Glass = game.settings(seed);
        let screens = [
            (0x1_40a0_1d00, usual::menus(size, &glass, &camera)),
            (0x1_40a0_2df0, usual::hud(size, game.settings::<Opacity>(seed).opacity, &glass, &camera)),
        ];
        for (constructor, ours) in screens {
            prepare_nodes(&game);
            call!(game, constructor, fn(Address) -> Address, zeros(0x40));
            let theirs = find(&game, &ours.name);
            compare(&game, theirs, &Stage { is_on: true, ..ours.clone() }, size);
            compare_front(&ours, 0);
            call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
        }
    }
}

settings! {
    /// The player's own.
    struct Opacity {
        opacity: f32 = Preferences("fHUDOpacity", 1.0),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_room_behind_menus_is_the_same() {
    /// The one `BackgroundScreenModel`, and what the loading screen shows before it.
    const BACKDROP: usize = 0x1_45a5_f890;
    const HAS_MODEL: usize = 0x1_45ad_be10;
    const MODEL: usize = 0x1_45ad_be38;
    let game = prepared();
    let size = SIZES[0];
    set_size(&game, size);
    for seed in 0..4 {
        let camera = camera_settings(&game, seed);
        prepare_nodes(&game);
        let backdrop = zeros(0x40);
        call!(game, 0x1_409e_5950, fn(Address) -> Address, backdrop);
        for shows_world in [false, true] {
            let ours = usual::backdrop(shows_world, &camera);
            call!(game, 0x1_409e_5b20, fn(Address, bool, bool), backdrop, shows_world, true);
            let theirs = find(&game, &ours.name);
            compare(&game, theirs, &Stage { is_on: true, ..ours.clone() }, size);
            compare_front(&ours, usize::from(shows_world));
            // The other one is hidden.
            let is_hidden = |file: usize| read::<u32>(locked(&LOADED)[file].1, 0x108) & 1 != 0;
            assert_eq!([false, true].map(|world| is_hidden(world.into())), [shows_world, !shows_world]);
            call!(game, 0x1_409e_5ba0, fn(Address), backdrop);
            assert!(!read::<bool>(theirs, field::IS_ON));
        }

        // What is shown while the game loads has its lights there.
        let lights: usual::LoadingLights = game.settings(seed);
        let model = zeros(0x1c0);
        call!(game, 0x1_427d_04c0, fn(Address) -> Address, model);
        write(model, 8, 100_u32);
        write(HAS_MODEL, 0, true);
        write(MODEL, 0, model);
        call!(game, 0x1_4129_8030, fn());
        let ours = usual::backdrop(true, &camera);
        let ours = Stage { front_lights: usual::loading_lights(&lights), ..ours };
        let theirs = find(&game, &ours.name);
        compare(&game, theirs, &ours, size);
        write(MODEL, 0, 0_usize);
        write(HAS_MODEL, 0, false);
        call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
        write(BACKDROP, 0, 0_usize);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn cones_are_aimed_the_same() {
    /// `Interface3D::Renderer::UpdateLights`, and `ShadowSceneNode::AddLight`, to which it tells everything.
    const UPDATE_LIGHTS: usize = 0x1_40ae_9fb0;
    const ADD_LIGHT: usize = 0x1_4280_f330;
    static ADDED: Mutex<Vec<[f32; 16]>> = Mutex::new(Vec::new());
    unsafe extern "win64" fn add(_: Address, _: Address, about: *const [f32; 16]) -> Address {
        // SAFETY: the game hands over this many numbers about a light.
        locked(&ADDED).push(unsafe { *about });
        0
    }

    let mut game = prepared();
    set_size(&game, SIZES[0]);
    // SAFETY: the signature was compared with the call.
    unsafe { game.replace(ADD_LIGHT, add as *const c_void) };
    let mut random = Random::new(3);
    let mut number = |from: f32, to: f32| from + (to - from) * (random.below(4001) as f32 / 4000.0);
    for round in 0..200 {
        let stage = create(&game, &format!("Cone {round}"), 6, 0.0);
        let mut place = || Vec3::new(number(-2000.0, 2000.0), number(-2000.0, 2000.0), number(-2000.0, 2000.0));
        let (from, center) = (place(), place());
        let radius = number(1.0, 400.0);
        let model = zeros(0x1c0);
        call!(game, 0x1_427d_04c0, fn(Address) -> Address, model);
        write(model, 8, 100_u32);
        write(model, 0xb0, center);
        write(model, 0xbc, radius);
        let target = (round % 4 != 0).then_some(Sphere { center, radius });
        let model = if target.is_some() { model } else { 0 };
        let light = Light {
            place: from,
            color: Vec3::new(0.5, 0.25, 1.0),
            radius: 5000.0,
            brightness: 8.5,
            shape: LightShape::Cone { width: number(5.0, 90.0), has_shadows: round % 3 == 0 },
        };
        let LightShape::Cone { width, has_shadows } = light.shape else { unreachable!() };
        call!(
            game,
            0x1_40ae_60d0,
            fn(Address, &Vec3, &Vec3, Address, f32, &Vec3, f32, f32, bool),
            stage,
            &light.place,
            &Vec3::ZERO,
            model,
            width,
            &light.color,
            light.radius,
            light.brightness,
            has_shadows
        );
        assert_eq!(lights(stage, field::FRONT_LIGHTS), [ours(&light)]);
        let list = stage + field::FRONT_LIGHTS;
        let scene: Address = read(stage, field::FRONT_SCENE);
        call!(game, UPDATE_LIGHTS, fn(Address, Address, Address, &mut bool), stage, list, scene, &mut true);
        let about = locked(&ADDED).pop().expect("the light was added");
        let ours = light.cone(target);
        let item: Address = read(list, 0);
        let object: Address = read(item, 0x20);
        let axes = [0x30, 0x40, 0x50].map(|offset| read::<Vec3>(object, offset));
        let theirs = Mat3::from_cols(axes[0], axes[1], axes[2]);
        assert!(ours.rotation.abs_diff_eq(theirs, 2e-6), "{:?} {theirs:?}", ours.rotation);
        let close = |ours: f32, place: usize| {
            let theirs = about[place / 4];
            assert!((ours - theirs).abs() <= ours.abs() * 1e-5 + 1e-3, "{ours} {theirs}");
        };
        close(width.to_radians(), 0x8);
        close(ours.near, 0x10);
        close(Cone::SHADOW_OFFSET, 0x14);
        close(ours.radius, 0x18);
        // The second byte says whether it has shadows.
        assert_eq!(about[0].to_bits() >> 8 & 0xff, u32::from(has_shadows));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn what_can_be_built_is_shown_the_same() {
    let mut game = prepared();
    // SAFETY: the constructor of `SimpleAnimationGraphManagerHolder`, which the test does not need.
    unsafe { game.replace(0x1_4082_16e0, nothing as *const c_void) };
    for (round, size) in SIZES.into_iter().enumerate() {
        set_size(&game, size);
        let camera = camera_settings(&game, round as u32);
        let look: usual::WorkshopLook = game.settings(round as u32);
        prepare_nodes(&game);
        // In the program, this is made when it starts.
        write(0x1_45a6_9168, 0, name(&game, "WorkshopMenu3D"));
        call!(game, 0x1_40bf_7630, fn(Address) -> Address, zeros(0x80));
        let ours = usual::workshop(size, &look, &camera);
        let theirs = find(&game, &ours.name);
        compare(&game, theirs, &ours, size);
        compare_front(&ours, 0);
        call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn benches_are_set_up_the_same() {
    /// `WorkbenchMenuBase`: the workbench, how things are lit up there, and the showcase.
    const BENCH: usize = 0x2f8;
    const LOOK: usize = 0x330;
    const SHOWCASE: usize = 0x110;
    let mut game = prepared();
    let replaced: [(usize, *const c_void); 6] = [
        (0x1_4128_a440, nothing as *const c_void),
        (0x1_41b9_4b00, itself as *const c_void),
        (0x1_420b_1d20, nothing as *const c_void),
        (0x1_4210_f6c0, nothing as *const c_void),
        // Nobody sees the menu yet.
        (0x1_4210_f680, nothing as *const c_void),
        (0x1_40be_afb0, nothing as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures are those of the originals, or nothing is read of them.
        unsafe { game.replace(address, function) };
    }
    let size = SIZES[0];
    set_size(&game, size);
    for (seed, look) in [(0, usual::BenchLook::Part), (1, usual::BenchLook::Whole), (2, usual::BenchLook::Plain)] {
        let camera = camera_settings(&game, seed);
        let places: usual::Places = game.settings(seed);
        prepare_nodes(&game);
        write(0x1_45a6_90f8, 0, name(&game, usual::WORKBENCH));
        let menu = zeros(0x400);
        write(menu, BENCH, 1_usize);
        write(menu, LOOK, look as u32);
        call!(game, 0x1_40be_be90, fn(Address), menu);
        let ours = usual::workbench(look, &camera);
        let theirs = find(&game, &ours.name);
        compare(&game, theirs, &ours, size);
        compare_front(&ours, 0);
        let spot = usual::workbench_spot(false, &places);
        assert_eq!(read::<Vec3>(menu, SHOWCASE + 0x14), spot.at.extend(spot.distance));
        call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn containers_are_set_up_the_same() {
    /// `ContainerMenuBase`, and where it has its showcase.
    const CONSTRUCTOR: usize = 0x1_40b0_9860;
    const SHOWCASE: usize = 0x2a0;
    /// What it does with Scaleform, the HUD, the controls, messages, and the inventory of the player.
    const OTHERS: [usize; 24] = [
        0x1_40a4_fea0,
        0x1_40a9_c060,
        0x1_40ae_1ff0,
        0x1_40ae_d200,
        0x1_40b0_fbe0,
        0x1_40b0_fcb0,
        0x1_40b0_fd80,
        0x1_40b0_fe50,
        0x1_40b0_ff20,
        0x1_40b0_fff0,
        0x1_40b1_00c0,
        0x1_40b1_0180,
        0x1_40b1_0680,
        0x1_40b3_24e0,
        0x1_40b3_26d0,
        0x1_41b2_5df0,
        0x1_41b2_85a0,
        0x1_4204_cb90,
        0x1_420f_1c20,
        0x1_420f_1d90,
        0x1_4211_0ad0,
        0x1_4041_1410,
        0x1_405d_12a0,
        0x1_4128_a440,
    ];
    let mut game = prepared();
    for address in OTHERS {
        // SAFETY: nobody reads what they would give, or write into the menu.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
    // SAFETY: a node has to be its own copy.
    unsafe { game.replace(0x1_41b9_4b00, itself as *const c_void) };
    let size = SIZES[0];
    set_size(&game, size);
    for seed in 0..4 {
        let camera = camera_settings(&game, seed);
        let glass: usual::Glass = game.settings(seed);
        let places: usual::Places = game.settings(seed);
        prepare_nodes(&game);
        write(0x1_45a6_70e0, 0, name(&game, usual::CONTAINER));
        let menu = zeros(0x600);
        call!(game, CONSTRUCTOR, fn(Address, *const c_char) -> Address, menu, c"ContainerMenu".as_ptr());
        let ours = usual::container(&glass, &camera);
        let theirs = find(&game, &ours.name);
        compare(&game, theirs, &ours, size);
        compare_front(&ours, 0);
        let spot = usual::container_spot(&places);
        assert_eq!(read::<Vec3>(menu, SHOWCASE + 0x14), spot.at.extend(spot.distance));
        // The flag for things whose middle is in the middle.
        assert_ne!(read::<u8>(menu, SHOWCASE + 0x10) & 0x20, 0);
        call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_pip_boy_is_set_up_the_same() {
    const PLAYER: usize = 0x1_45aa_4388;
    const COCKPIT: usize = 0x1_45a6_01b0;
    static IS_IN_ARMOR: AtomicBool = AtomicBool::new(false);
    static SCREEN: AtomicUsize = AtomicUsize::new(0);
    extern "win64" fn is_in_armor() -> bool {
        IS_IN_ARMOR.load(Ordering::Relaxed)
    }
    extern "win64" fn screen() -> Address {
        SCREEN.load(Ordering::Relaxed)
    }

    let mut game = prepared();
    let replaced: [(usize, *const c_void); 6] = [
        (0x1_409c_c980, is_in_armor as *const c_void),
        (0x1_4127_aae0, nothing as *const c_void),
        (0x1_4127_abb0, nothing as *const c_void),
        (0x1_4127_ac70, screen as *const c_void),
        (0x1_40c2_0a20, nothing as *const c_void),
        // The same for both arguments.
        (0x1_40ae_5f30, nothing as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures are those of the originals, or nothing is read of them.
        unsafe { game.replace(address, function) };
    }
    let size = SIZES[0];
    set_size(&game, size);
    let player = zeros(0x1000);
    write(player, 0, vec![nothing as *const c_void; 0x200].leak().as_ptr());
    let old: Address = read(PLAYER, 0);
    write(PLAYER, 0, player);
    write(COCKPIT, 0, zeros(0x100));
    for seed in 0..4 {
        for is_in_power_armor in [false, true] {
            IS_IN_ARMOR.store(is_in_power_armor, Ordering::Relaxed);
            prepare_nodes(&game);
            let cell = zeros(8);
            write(cell, 0, node(c"PADash".as_ptr().cast()));
            SCREEN.store(cell, Ordering::Relaxed);
            let camera = camera_settings(&game, seed);
            let monitor: usual::Monitor = game.settings(seed);
            call!(game, 0x1_40c2_1240, fn(Address), zeros(0x400));
            let ours = usual::pip_boy(is_in_power_armor, &monitor, &camera);
            let theirs = find(&game, &ours.name);
            compare(&game, theirs, &ours, size);
            let place = if is_in_power_armor { field::BRIGHTNESS } else { field::BRIGHTNESS + 8 };
            assert_eq!(read::<[f32; 2]>(theirs, place), ours.brightness);
            call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
        }
    }
    write(PLAYER, 0, old);
    write(COCKPIT, 0, 0_usize);
}

#[test]
#[ignore = "needs the game's executable"]
fn books_are_set_up_the_same() {
    /// The book that is read.
    const BOOK: usize = 0x1_45ad_b198;
    let mut game = prepared();
    let replaced: [(usize, *const c_void); 4] = [
        (0x1_41b9_4b00, itself as *const c_void),
        (0x1_412b_6710, nothing as *const c_void),
        (0x1_420b_1d20, nothing as *const c_void),
        (0x1_420b_9c80, nothing as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: nothing is read of what they would give, but for the first, which gives the same node.
        unsafe { game.replace(address, function) };
    }
    let size = SIZES[0];
    set_size(&game, size);
    write(BOOK, 0, 0_usize);
    let old: Address = read(0x1_4672_20e8, 0);
    write(0x1_4672_20e8, 0, zeros(0x1000));
    for seed in 0..4 {
        let camera = camera_settings(&game, seed);
        let light: usual::BookLight = game.settings(seed);
        prepare_nodes(&game);
        let menu = zeros(0x200);
        write(menu, 0, vec![nothing as *const c_void; 0x40].leak().as_ptr());
        write(menu, 0x48, name(&game, "BookMenu"));
        call!(game, 0x1_4125_9250, fn(Address), menu);
        let ours = usual::book(&light, &camera);
        let theirs = find(&game, &ours.name);
        compare(&game, theirs, &ours, size);
        call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
    }
    write(0x1_4672_20e8, 0, old);
}

#[test]
#[ignore = "needs the game's executable"]
fn stages_are_drawn_in_the_same_order() {
    /// `Interface3D::Renderer::PresortRenderers`, and the list.
    const SORT: usize = 0x1_40ae_8b60;
    let game = prepared();
    set_size(&game, SIZES[0]);
    let depths = [
        Depth::UnderHud,
        Depth::Book,
        Depth::Scope,
        Depth::Standard,
        Depth::StandardModel,
        Depth::LoadingModel,
        Depth::ButtonBar,
    ];
    let mut random = Random::new(11);
    let view = View::new(None, false, &CameraSettings::default());
    for _ in 0..50 {
        let mut ours = Stages::default();
        let mut left = depths.to_vec();
        while !left.is_empty() {
            let depth = left.swap_remove(random.below(left.len() as u32) as usize);
            let name = format!("{depth:?}");
            ours.set(Stage { is_on: true, ..Stage::new(Name::new(&name), depth, view) });
            create(&game, &name, number_of(depth), 0.0);
        }
        call!(game, SORT, fn());
        let (list, count) = stages_of_the_game();
        let theirs: Vec<_> = (0..count)
            .filter_map(|index| named(read(read(list, index * 8), 0x208)))
            // Other tests have some too.
            .filter(|name| ours.get(Name::new(name)).is_some())
            .collect();
        assert_eq!(ours.drawn(false).map(|stage| stage.name.to_string()).collect::<Vec<_>>(), theirs);
        for name in theirs {
            call!(game, 0x1_40ae_5ad0, fn(Address), find(&game, &name));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn stages_know_whether_they_show_something() {
    /// `Interface3D::Renderer::GetHasOffscreen3D`
    const HAS_THING: usize = 0x1_40ae_5e20;
    let game = prepared();
    set_size(&game, SIZES[0]);
    // Those of other tests stay out of this.
    let (list, count) = stages_of_the_game();
    let others = Vec::from_iter((0..count).map(|index| read::<Address>(list, index * 8)));
    let were_on = Vec::from_iter(others.iter().map(|&stage| read::<bool>(stage, field::IS_ON)));
    others.iter().for_each(|&stage| write(stage, field::IS_ON, false));
    let names = ["Shows A", "Shows B"];
    let theirs = names.map(|name| create(&game, name, 7, 0.0));
    let view = View::new(None, false, &CameraSettings::default());
    for state in 0..64_u32 {
        let mut ours = Stages::default();
        let mut with_thing = Vec::new();
        for ((number, name), &stage) in names.iter().enumerate().zip(&theirs) {
            let [is_on, shows_thing, has_thing] = [0, 1, 2].map(|bit| state >> (number * 3 + bit) & 1 != 0);
            write(stage, field::IS_ON, is_on);
            write(stage, field::SHOWS_THING, shows_thing);
            write(stage, field::THING, usize::from(has_thing));
            ours.set(Stage { is_on, shows_thing, ..Stage::new(Name::new(name), Depth::Standard, view) });
            with_thing.extend(has_thing.then(|| Name::new(name)));
        }
        let shows = ours.show_something(|name| with_thing.contains(&name));
        assert_eq!(call!(game, HAS_THING, fn() -> bool), shows, "{state:b}");
    }
    for stage in theirs {
        write(stage, field::THING, 0_usize);
        call!(game, 0x1_40ae_5ad0, fn(Address), stage);
    }
    others.iter().zip(were_on).for_each(|(&stage, is_on)| write(stage, field::IS_ON, is_on));
}

/// The list of all stages, which the game does not show otherwise.
fn stages_of_the_game() -> (Address, usize) {
    const STAGES: usize = 0x1_45a6_6b58;
    (read(STAGES, 0), read::<u32>(STAGES, 0x10) as usize)
}
