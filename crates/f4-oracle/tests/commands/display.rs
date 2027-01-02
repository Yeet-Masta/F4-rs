//! Commands that change what one sees and hears: the game's own code of each changes a made-up game, ours changes a
//! [`Display`], and after each command both have to be the same.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    ffi::{CStr, c_char, c_void},
    ptr,
    sync::Arc,
};

use f4_core::{random::Random, settings::Source};
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    image::{ImageLight, ImageSpace},
    load_order::{Plugin, Slot},
};
use f4_gameplay::{
    Engine,
    commands::{
        Files, Running,
        display::{Display, FarParts, InnerImage, Parts, Wish, carry_out},
    },
};
use f4_oracle::game::{Game, game};
use f4_platform::settings::{
    SettingsFiles,
    current::{CurrentSettings, Value},
};
use f4_script::console::{Answer, Argument, Found, Group};
use f4_world::{
    MessageKind,
    cells::{self, Clock},
};
use glam::Vec2;

use super::asking::{Asked, COMMANDS, Typed, bits, replace_reader};

/// A form with volumes, and one that is something else.
const SOUNDS: u32 = 0x801;
const OTHER: u32 = 0x802;
/// A way to show something.
const SHOT: u32 = 0x804;
/// The world that the player is in.
const WORLD_OUTSIDE: u32 = 0x803;
/// Things that one can go through.
const THINGS: [u32; 2] = [0x9001, 0x9002];

/// The settings that commands change, with the objects that the game has for them.
const SETTINGS: [(usize, Source); 13] = [
    (0x1_438c_7b20, Source::Ini),
    (0x1_438c_9c88, Source::Ini),
    (0x1_438c_9d80, Source::Ini),
    (0x1_438c_9db0, Source::Ini),
    (0x1_438c_9dc8, Source::Ini),
    (0x1_438c_9e28, Source::Ini),
    (0x1_4384_e970, Source::Ini),
    (0x1_4384_e988, Source::Ini),
    (0x1_4380_48e8, Source::Ini),
    (0x1_4380_4900, Source::Ini),
    (0x1_4374_98b0, Source::Preferences),
    (0x1_4374_98c8, Source::Preferences),
    (0x1_4374_98f8, Source::Preferences),
];

/// Commands that change something.
const COMPARED: [&str; 55] = [
    "ToggleMenus",
    "ToggleSky",
    "ToggleGrass",
    "ToggleTrees",
    "ToggleDecalRendering",
    "ToggleEOFImageSpace",
    "ToggleScripts",
    "ToggleAnimatorCam",
    "ToggleBorders",
    "ToggleWireframe",
    "ToggleLiteBrite",
    "ToggleScreenSpaceSubsurfaceScattering",
    "Sunbeams",
    "ToggleMovement",
    "ToggleAnimations",
    "ToggleOcclusion",
    "ToggleDepthBias",
    "ToggleFogOfWar",
    "ToggleMagicStats",
    "ToggleCollision",
    "ToggleWaterSystem",
    "TogglePreCulling",
    "SetImageSpaceModifiersEnable",
    "EnableRumble",
    "SetAmbientParticlesEnabled",
    "ToggleLensFlare",
    "ToggleBokehDof",
    "SetSSRIntensity",
    "SetSSRAngleThreshold",
    "SetSSREdgeFadeFactor",
    "SetSSRRayStepScale",
    "SetUFOCamSpeedMult",
    "SetCameraFOV",
    "SetLODObjectDistance",
    "ToggleLODLand",
    "SetFog",
    "SetClipDist",
    "SetCinematicParam",
    "SetTintParam",
    "SetHDRParam",
    "PrintHDRParam",
    "ViewGBuffer",
    "PlayEventCamera",
    "ToggleGamePause",
    "StepOneFrame",
    "ToggleFlyCam",
    "ToggleFXCam",
    "ShowMenu",
    "HideMenu",
    "ShowSPECIALMenu",
    "QuitGame",
    "Screenshot",
    "ClearAdaptedLight",
    "RumbleManager",
    "PushSoundCategorySnapshot",
];

thread_local! {
    /// What the game's code has printed since the last look.
    static PRINTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// What it has asked others for.
    static WISHES: RefCell<Vec<Wish>> = const { RefCell::new(Vec::new()) };
    /// Messages to menus, by their names and the numbers of their kinds.
    static MESSAGES: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
    static SHAKES: Cell<bool> = const { Cell::new(true) };
    /// Whether all menus are drawn, and how fast time goes by.
    static MENUS_ARE_DRAWN: Cell<bool> = const { Cell::new(true) };
    static SPEED: Cell<f32> = const { Cell::new(1.0) };
    /// The objects that the functions here give to the game.
    static SKY: Cell<usize> = const { Cell::new(0) };
    static WORLD: Cell<usize> = const { Cell::new(0) };
    static TERRAIN: Cell<usize> = const { Cell::new(0) };
    static FOG: Cell<usize> = const { Cell::new(0) };
    static DRAWN: Cell<usize> = const { Cell::new(0) };
    /// The number of the image that is shown.
    static IMAGE: Cell<u32> = const { Cell::new(0) };
    static OWN_VIEW: Cell<usize> = const { Cell::new(0) };
}

/// An object with room for everything that is looked at here. It is never freed.
fn object() -> usize {
    Box::leak(Box::new([0_u64; 0x180])).as_mut_ptr().expose_provenance()
}

/// # Safety
///
/// There must be a `T` at this place.
unsafe fn read<T: Copy>(address: usize, place: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + place) as *const T).read_unaligned() }
}

/// # Safety
///
/// There must be room for a `T` at this place, which nothing else uses now.
unsafe fn write<T>(address: usize, place: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + place) as *mut T).write_unaligned(value) };
}

/// Changes one bit of a number of 16 bits.
///
/// # Safety
///
/// As for [`write`].
unsafe fn write_bit(address: usize, place: usize, bit: u16, is_set: bool) {
    // SAFETY: the caller vouches for it.
    unsafe {
        let others = read::<u16>(address, place) & !(1 << bit);
        write(address, place, others | u16::from(is_set) << bit);
    }
}

// Functions that stand in for those of the game. What they change is what the real ones would change that one sees here.

unsafe extern "win64" fn nothing() -> usize {
    0
}

unsafe extern "win64" fn add_line(_: usize, line: *const c_char) {
    // SAFETY: the game passes a text that ends with a zero.
    let line = unsafe { CStr::from_ptr(line) }.to_str().unwrap();
    PRINTED.with_borrow_mut(|lines| lines.push(line.strip_suffix('\n').unwrap().to_owned()));
}

unsafe extern "win64" fn sky() -> usize {
    SKY.get()
}

const SKY_MODE: usize = 0x36c;

unsafe extern "win64" fn set_sky(sky: usize, mode: u32) {
    // SAFETY: the sky has room for it.
    unsafe { write(sky, SKY_MODE, mode) };
}

unsafe extern "win64" fn world(_: usize) -> usize {
    WORLD.get()
}

unsafe extern "win64" fn terrain(_: usize, _: bool) -> usize {
    TERRAIN.get()
}

unsafe extern "win64" fn fog(_: usize) -> usize {
    FOG.get()
}

unsafe extern "win64" fn drawn() -> usize {
    DRAWN.get()
}

/// The far end of what a camera sees.
const FAR: usize = 0x174;

unsafe extern "win64" fn set_frustum(camera: usize, frustum: *const [f32; 6]) {
    // SAFETY: the game passes six distances, of which the last one is the far end.
    unsafe { write(camera, FAR, (*frustum)[5]) };
}

const IS_HIDDEN: usize = 0x108;

unsafe extern "win64" fn hide(node: usize, is_hidden: bool) {
    // SAFETY: the node has room for it.
    unsafe { write_bit(node, IS_HIDDEN, 0, is_hidden) };
}

unsafe extern "win64" fn hide_menus(are_hidden: bool) {
    MENUS_ARE_DRAWN.set(!are_hidden);
}

const VIEW: usize = 0x28;

unsafe extern "win64" fn set_view(camera: usize, view: usize) {
    // SAFETY: the camera has room for it.
    unsafe { write(camera, VIEW, view) };
}

unsafe extern "win64" fn view_before(_: usize) -> usize {
    OWN_VIEW.get()
}

unsafe extern "win64" fn set_speed(_: usize, speed: f32, _: bool) {
    SPEED.set(speed);
}

unsafe extern "win64" fn add_message(_: usize, menu: *const usize, kind: u32) {
    /// Where the letters of a shared text begin.
    const LETTERS: usize = 0x18;
    // SAFETY: the game passes one of its shared texts, or none for an empty one.
    let name = unsafe {
        match *menu {
            0 => String::new(),
            menu => CStr::from_ptr((menu + LETTERS) as *const c_char).to_str().unwrap().to_owned(),
        }
    };
    MESSAGES.with_borrow_mut(|messages| messages.push((name, kind)));
}

fn wish(wish: Wish) {
    WISHES.with_borrow_mut(|wishes| wishes.push(wish));
}

unsafe extern "win64" fn take_picture(_: usize) {
    wish(Wish::TakePicture);
}

unsafe extern "win64" fn forget_light() {
    wish(Wish::ForgetLight);
}

/// The game shakes one motor after the other, the light one first.
unsafe extern "win64" fn shake(motor: u32, strength: f32, seconds: f32) {
    const LIGHT: u32 = 1;
    if motor == LIGHT {
        return wish(Wish::Shake { light: [strength, seconds], heavy: [f32::NAN; 2] });
    }
    WISHES.with_borrow_mut(|wishes| {
        let Some(Wish::Shake { heavy, .. }) = wishes.last_mut() else { panic!("the light motor comes first") };
        *heavy = [strength, seconds];
    });
}

unsafe extern "win64" fn switch_shaking(is_on: bool) {
    SHAKES.set(is_on);
}

const NUMBER: usize = 0x14;

unsafe extern "win64" fn push_sounds(sounds: usize, seconds: f32) {
    // SAFETY: all forms here have their number there.
    let sounds = Link::new(FormId(unsafe { read(sounds, NUMBER) }));
    wish(Wish::PushSounds { sounds, seconds });
}

unsafe extern "win64" fn remove_sounds(sounds: usize) {
    // SAFETY: as above.
    wish(Wish::RemoveSounds(Link::new(FormId(unsafe { read(sounds, NUMBER) }))));
}

unsafe extern "win64" fn play_shot(_: usize, shot: usize, at: usize, about: usize) {
    assert_eq!(at, about);
    if about != 0 {
        // SAFETY: as above.
        let [shot, about] = [shot, about].map(|form| FormId(unsafe { read(form, NUMBER) }));
        wish(Wish::PlayShot { shot: Link::new(shot), about });
    }
}

/// Whether an image is shown in place of the picture.
const SHOWS_IMAGE: usize = 0x1_45a6_6b48;

unsafe extern "win64" fn show_image(is_on: bool, is_small: bool, image: u32) {
    assert!(!is_small);
    // SAFETY: the game only looks whether there is a pointer.
    unsafe { *(SHOWS_IMAGE as *mut usize) = usize::from(is_on) };
    IMAGE.set(image);
}

/// The made-up game.
struct Theirs {
    menus: usize,
    main: usize,
    camera: usize,
    flying: usize,
    atmosphere: usize,
    scene_camera: usize,
    far_water: usize,
    grass: usize,
    trees: usize,
    water: usize,
    people: usize,
    shaders: usize,
    picture: usize,
    scripts: usize,
    things: [usize; 2],
    sounds: usize,
    other: usize,
    shot: usize,
}

/// Where the game has the objects that there is one of.
mod place {
    pub const UI: usize = 0x1_458d_0898;
    pub const TES: usize = 0x1_45aa_4288;
    pub const MAIN: usize = 0x1_45aa_4278;
    pub const CONSOLE: usize = 0x1_458e_0ae0;
    pub const CAMERA: usize = 0x1_458c_eb28;
    pub const SCENE: usize = 0x1_45aa_4358;
    pub const FAR_WATER: usize = 0x1_45a5_44c0;
    pub const GRASS: usize = 0x1_458d_0a98;
    pub const TREES: usize = 0x1_458d_0890;
    pub const WATER: usize = 0x1_458d_0ab0;
    pub const PEOPLE: usize = 0x1_458c_ee98;
    pub const SHADERS: usize = 0x1_4672_1b70;
    pub const PICTURE: usize = 0x1_4672_20e8;
    pub const SCRIPTS: usize = 0x1_458d_3308;
    pub const OUTSIDE: usize = 0x1_458d_0a90;
}

/// Parts for which the game has one byte, and whether that says that the part is off.
const BYTES: [(Parts, usize, bool); 13] = [
    (Parts::FINISH, 0x1_438c_5200, false),
    (Parts::SCRIPTS, 0x1_436f_0bc8, false),
    (Parts::COLLISION, 0x1_458d_08b0, true),
    (Parts::BORDERS, 0x1_459d_a1d0, false),
    (Parts::LITE_BRITE, 0x1_4672_1bc5, false),
    (Parts::SKIN_LIGHT, 0x1_4672_1bd2, false),
    (Parts::SUNBEAMS, 0x1_4673_2914, false),
    (Parts::OCCLUSION_QUERIES, 0x1_4672_1aca, false),
    (Parts::MARKS_IN_FRONT, 0x1_438c_50a7, false),
    (Parts::UNSEEN_ON_MAP, 0x1_436d_a580, false),
    (Parts::MAGIC_NUMBERS, 0x1_458d_04e0, false),
    (Parts::PICTURE_EFFECTS, 0x1_436e_95e8, false),
    (Parts::FLOATING_PARTICLES, 0x1_4371_8bd0, false),
];

/// The parts that the game has on by its bytes.
fn on_by_bytes(game: &Game) -> Parts {
    // SAFETY: all of these are bytes.
    let is_on =
        |&&(_, place, is_reversed): &&(Parts, usize, bool)| unsafe { (*game.global::<u8>(place) != 0) != is_reversed };
    BYTES.iter().filter(is_on).map(|(part, ..)| *part).collect()
}

const MENUS_ON: usize = 0x248;
const LEAVES: usize = 0x24;
const IS_FROZEN: usize = 0x2a;
const FREEZES: usize = 0x2b;
const FREE_VIEW: usize = 0xf8;
const ANIMATOR_BODY: usize = 0x120;
const FOR_ANIMATORS: usize = 0x12c;
const FOR_EFFECTS: usize = 0x1_459d_a130;
const IS_FOG_OWN: usize = 0x1_459d_b8a0;
const WANTS_PREPARED_SIGHT: usize = 0x1_4280_9e60;
const SET_PREPARED_SIGHT: usize = 0x1_4280_9e70;

impl Theirs {
    fn new(game: &mut Game) -> Self {
        const STANDS_IN: [(usize, *const c_void); 42] = [
            (0x1_4126_2f50, add_line as _),
            (0x1_40ae_5bb0, hide_menus as _),
            (0x1_4012_8cb0, sky as _),
            (0x1_4064_d320, set_sky as _),
            (0x1_400f_8ef0, nothing as _),
            (0x1_400f_7a80, world as _),
            (0x1_4049_3070, terrain as _),
            (0x1_407c_3a80, nothing as _),
            (0x1_407c_1800, nothing as _),
            (0x1_4064_4a20, fog as _),
            (0x1_41ba_c520, set_frustum as _),
            (0x1_4285_7720, drawn as _),
            (0x1_4019_1d20, nothing as _),
            (0x1_400f_9460, nothing as _),
            (0x1_400f_9360, nothing as _),
            (0x1_400f_9900, nothing as _),
            (0x1_427d_6f60, nothing as _),
            (0x1_4280_aab0, nothing as _),
            (0x1_4282_01f0, nothing as _),
            (0x1_427d_70e0, nothing as _),
            (0x1_41c9_1e10, nothing as _),
            (0x1_41b2_85a0, nothing as _),
            (0x1_41b2_8690, nothing as _),
            (0x1_4082_e930, set_view as _),
            (0x1_4124_e930, view_before as _),
            (0x1_4124_9d70, nothing as _),
            (0x1_4124_ee90, nothing as _),
            (0x1_4124_fd50, nothing as _),
            (0x1_4124_55c0, nothing as _),
            (0x1_41b1_39a0, set_speed as _),
            (0x1_41d6_ea00, nothing as _),
            (0x1_4204_cb90, add_message as _),
            (0x1_412a_7c30, take_picture as _),
            (0x1_4286_9a30, forget_light as _),
            (0x1_41b2_6070, shake as _),
            (0x1_41b2_6490, switch_shaking as _),
            (0x1_40c8_dbc0, push_sounds as _),
            (0x1_40c8_dcc0, remove_sounds as _),
            (0x1_4124_c0d0, play_shot as _),
            (0x1_40ae_6b70, show_image as _),
            // What asks the graphics card, or saves files, in commands that say a sentence.
            (0x1_4281_1e00, nothing as _),
            (0x1_41b5_ca80, nothing as _),
        ];
        replace_reader(game);
        for (address, function) in STANDS_IN {
            // SAFETY: the functions here have the signatures of those that they stand in for, or take nothing.
            unsafe { game.replace(address, function) };
        }
        let theirs = Self {
            menus: object(),
            main: object(),
            camera: object(),
            flying: object(),
            atmosphere: object(),
            scene_camera: object(),
            far_water: object(),
            grass: object(),
            trees: object(),
            water: object(),
            people: object(),
            shaders: object(),
            picture: object(),
            scripts: object(),
            things: [object(), object()],
            sounds: object(),
            other: object(),
            shot: object(),
        };
        // SAFETY: all objects have room for these, and the globals are pointers to them.
        unsafe { theirs.connect(game) };
        theirs
    }

    /// Lets all objects know each other, as in the game while the player is outside, and everything be as it is at the
    /// start.
    ///
    /// # Safety
    ///
    /// Nothing else may use the globals of the game.
    unsafe fn connect(&self, game: &Game) {
        /// Whether the code of commands prints anything.
        const PRINTS: usize = 0x830;
        const FORM_TYPE: usize = 0x1a;

        let (tes, scene, atmosphere_of, grasses) = (object(), object(), object(), object());
        // What these classes do themselves is not asked for here.
        let methods = object();
        // SAFETY: the caller vouches for it.
        unsafe {
            for place in (0..0x200).step_by(8) {
                write(methods, place, nothing as *const c_void);
            }
            write(methods, 0x168, hide as *const c_void);
            for with_methods in [self.camera, self.flying, self.far_water, self.grass, OWN_VIEW.get()] {
                if with_methods != 0 {
                    write(with_methods, 0, methods);
                }
            }
            for (place, object) in [
                (place::UI, self.menus),
                (place::TES, tes),
                (place::MAIN, self.main),
                (place::CONSOLE, object()),
                (place::CAMERA, self.camera),
                (place::SCENE, scene),
                (place::FAR_WATER, self.far_water),
                (place::GRASS, grasses),
                (place::TREES, self.trees),
                (place::WATER, self.water),
                (place::PEOPLE, self.people),
                (place::SHADERS, self.shaders),
                (place::PICTURE, self.picture),
                (place::SCRIPTS, self.scripts),
                (place::OUTSIDE, object()),
            ] {
                *game.global::<usize>(place) = object;
            }
            let own_view = object();
            write(own_view, 0, methods);
            OWN_VIEW.set(own_view);
            write(self.camera, VIEW, own_view);
            write(self.camera, FREE_VIEW, self.flying);
            write(self.camera, ANIMATOR_BODY, object());
            write(tes, 0x98, atmosphere_of);
            write(atmosphere_of, 0x70, self.atmosphere);
            write(scene, 0x140, self.scene_camera);
            write(self.scene_camera, FAR, USUAL_FAR);
            write(self.scene_camera, 0x170, 15.0_f32);
            write(grasses, 0x60, self.grass);
            for made in [&SKY, &WORLD, &TERRAIN, &FOG, &DRAWN] {
                made.set(object());
            }

            write(self.menus, MENUS_ON, 1_u8);
            write(SKY.get(), SKY_MODE, 3_u32);
            write(DRAWN.get(), 0xc4, 1_u8);
            write(self.trees, 1, 1_u8);
            write(self.water, 0xa8, 1_u8);
            write(self.people, 0x215, [1_u8; 2]);
            for (thing, number) in self.things.into_iter().zip(THINGS) {
                write(thing, NUMBER, number);
                write(thing, 0xf0, object());
            }
            write(self.sounds, NUMBER, SOUNDS);
            write(self.sounds, FORM_TYPE, 0x98_u8);
            write(self.shot, NUMBER, SHOT);
            write(self.shot, FORM_TYPE, 0x63_u8);
            write(self.other, NUMBER, OTHER);
            write(self.other, FORM_TYPE, 0x04_u8);
            // The start of the game does this, by a setting.
            game.function::<unsafe extern "win64" fn(bool)>(SET_PREPARED_SIGHT)(true);
            *game.thread_local::<u8>(PRINTS) = 1;
        }
    }

    /// Gives the place where the player is a look, of which nothing is chosen in the console yet.
    fn set_look(&self, numbers: &[f32; 22]) {
        let base: &'static mut [f32; 22] = Box::leak(Box::new(*numbers));
        // SAFETY: the object has room for these.
        unsafe {
            write(self.picture, 0x60, ptr::from_mut(base));
            write(self.picture, 0x68, 0_usize);
            write(self.picture, 0x78, 0_usize);
        }
    }

    /// What the game has now, in our words.
    fn display(&self, game: &Game) -> Display {
        // SAFETY: the objects have these, and the globals are bytes.
        unsafe {
            let is_set = |address, place| read::<u8>(address, place) != 0;
            let mut on = on_by_bytes(game);
            for (part, is_on) in [
                (Parts::MENUS, is_set(self.menus, MENUS_ON)),
                (Parts::SKY, read::<u32>(SKY.get(), SKY_MODE) != 0),
                (Parts::GRASS, read::<u8>(self.grass, IS_HIDDEN) & 1 == 0),
                (Parts::TREES, is_set(self.trees, 1)),
                (Parts::WATER, is_set(self.water, 0xa8)),
                (Parts::FAR_WATER, read::<u8>(self.far_water, IS_HIDDEN) & 1 == 0),
                (Parts::MARKS, is_set(DRAWN.get(), 0xc4)),
                (Parts::PREPARED_SIGHT, game.function::<unsafe extern "win64" fn() -> u8>(WANTS_PREPARED_SIGHT)() != 0),
                (Parts::SHAKING, SHAKES.get()),
                (Parts::ANIMATOR_CAMERA, is_set(read(self.camera, ANIMATOR_BODY), FOR_ANIMATORS)),
                (Parts::WIREFRAME, is_set(self.shaders, 0x226)),
                (Parts::MOVEMENT, is_set(self.people, 0x215)),
                (Parts::ANIMATIONS, is_set(self.people, 0x216)),
            ] {
                on.set(part, is_on);
            }
            let hidden = [FarParts::ALL, FarParts::LAND, FarParts::TREES, FarParts::OBJECTS, FarParts::REPEATED];
            let places = hidden.into_iter().zip(0x35..).filter(|&(_, place)| is_set(TERRAIN.get(), place));
            let hidden_far = is_set(TERRAIN.get(), 0x3a).then(|| places.map(|(part, _)| part).collect());
            let farthest = read::<f32>(self.scene_camera, FAR);
            let passable = self.things.into_iter().filter(|&thing| is_passable(thing));
            let fog_is_own = *game.global::<u8>(IS_FOG_OWN) != 0;
            let look = read::<usize>(self.picture, 0x68);
            let mut wishes = WISHES.with_borrow(Clone::clone);
            if is_set(self.main, LEAVES) {
                wishes.insert(0, Wish::Leave);
            }
            Display {
                followed: Parts::all(),
                on,
                hidden_far,
                fog: fog_is_own.then(|| read(FOG.get(), 0x48)),
                farthest: (farthest != USUAL_FAR).then_some(farthest),
                usual_look: Some(look_of(read(read(self.picture, 0x60), 0))),
                look: (look != 0).then(|| look_of(read(look, 0))),
                inner_image: (*game.global::<usize>(SHOWS_IMAGE) != 0).then(|| image(IMAGE.get())),
                passable: passable.map(|thing| FormId(read(thing, NUMBER))).collect(),
                is_sight_outdated: false,
                is_frozen: is_set(self.main, IS_FROZEN),
                freezes_after_frame: is_set(self.main, FREEZES),
                flies: read::<usize>(self.camera, VIEW) == self.flying,
                flies_for_effects: *game.global::<u8>(FOR_EFFECTS) != 0,
                wishes,
            }
        }
    }

    /// Carries out a command about nothing or about a thing.
    fn carry_out(&self, game: &Game, asked: &Asked, about: Option<FormId>, given: &[Typed]) -> Option<f32> {
        let about = about.and_then(|about| THINGS.iter().position(|&thing| FormId(thing) == about));
        asked.carry_out(game, about.map_or(0, |about| self.things[about]), given)
    }
}

/// How far one sees as a rule, which is also the most that one can choose.
const USUAL_FAR: f32 = 163_840.0;

/// # Safety
///
/// The thing must be one of those that [`Theirs::connect`] has made.
unsafe fn is_passable(thing: usize) -> bool {
    // SAFETY: the caller vouches for it.
    unsafe { read::<u16>(read(thing, 0xf0), 0x20) >> 11 & 1 != 0 }
}

/// An image by the number that the game has for it.
fn image(number: u32) -> InnerImage {
    match number {
        4 => InnerImage::ReflectionHits,
        5 => InnerImage::ReflectionColor,
        7 => InnerImage::ReflectionBlur,
        8 => InnerImage::ReflectionDistance,
        19 => InnerImage::LocalMap,
        20 => InnerImage::ColoredLocalMap,
        21 => InnerImage::LocalMapNormal,
        22 => InnerImage::Unseen,
        23 => InnerImage::ColoredUnseen,
        26 => InnerImage::Color,
        27 => InnerImage::Normal,
        29 => InnerImage::Environment,
        30 => InnerImage::Ambient,
        31 => InnerImage::Glow,
        32 => InnerImage::Motion,
        33 => InnerImage::Light,
        34 => InnerImage::Shine,
        35 => InnerImage::TiledLight,
        36 => InnerImage::TiledShine,
        37 => InnerImage::Corners,
        39 => InnerImage::HalfCorners,
        41 => InnerImage::Distance,
        58 => InnerImage::LastPictures,
        other => panic!("no command shows the image {other}"),
    }
}

/// A look by the numbers that the game has for it, in their order.
fn look_of(numbers: [f32; 22]) -> ImageSpace {
    let [adapt_speed, toe, bloom_threshold, bloom_scale, first, second, sunlight_scale, sky_scale, average, ..] =
        numbers;
    let [saturation, brightness, contrast, amount, red, green, blue] =
        [9, 10, 11, 12, 13, 14, 15].map(|at| numbers[at]);
    ImageSpace {
        light: ImageLight {
            adapt_speed,
            toe,
            bloom_threshold,
            bloom_scale,
            exposure: [first, second],
            sunlight_scale,
            sky_scale,
            average,
        },
        saturation,
        brightness,
        contrast,
        tint: [amount, red, green, blue],
        focus: Default::default(),
        colors: None,
    }
}

/// Our settings, which begin as the game has them.
struct Settings(CurrentSettings);

impl Files for Settings {
    fn ini_setting(&self, name: &str) -> Answer {
        let answer = self.0.console_get(name);
        Answer { value: answer.number.unwrap_or_default(), line: Some(answer.line) }
    }

    fn set_ini_setting(&mut self, name: &str, value: &str) -> Vec<String> {
        self.0.console_set(name, value)
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        None
    }
}

/// The name of a setting of the game, and its value.
fn setting(game: &Game, place: usize) -> (&'static str, Value) {
    // SAFETY: the places are those of settings: a table of functions, the value and the name.
    unsafe {
        let name = CStr::from_ptr(*game.global::<*const c_char>(place + 0x10)).to_str().unwrap();
        let value = match name.as_bytes()[0] {
            b'b' => Value::Bool(*game.global::<u8>(place + 8) != 0),
            _ => Value::Float(*game.global::<f32>(place + 8)),
        };
        (name, value)
    }
}

impl Settings {
    fn new(game: &Game) -> Self {
        let mut settings = CurrentSettings::new(SettingsFiles::default());
        for (place, source) in SETTINGS {
            let (name, value) = setting(game, place);
            settings.declare(source, name, value);
        }
        Self(settings)
    }
}

/// A plugin with volumes for sounds, a world and a shot, and nothing else.
fn forms() -> Forms {
    let record = |tag: &[u8; 4], id: u32| {
        let head = [0, 0, id, 0, 131].map(u32::to_le_bytes);
        [tag, head.as_flattened()].concat()
    };
    let group = |tag: &[u8; 4], id: u32| {
        let record = record(tag, id);
        let head = [record.len() as u32 + 24, u32::from_le_bytes(*tag), 0, 0, 0].map(u32::to_le_bytes);
        [b"GRUP", head.as_flattened(), &record].concat()
    };
    let data =
        [record(b"TES4", 0), group(b"SCSN", SOUNDS), group(b"WRLD", WORLD_OUTSIDE), group(b"CAMS", SHOT)].concat();
    let plugin = Plugin {
        name: "made up.esm".to_owned(),
        header: Header::default(),
        slot: Slot::Normal(0),
        masters: Vec::new(),
    };
    let mut forms = Forms::default();
    forms.load(&plugin, &data, None).unwrap();
    forms
}

/// Something that one could type for a parameter of a kind.
fn typed(theirs: &Theirs, command: &str, random: &mut Random, kind: u32) -> Typed {
    const WHOLE: [i32; 14] = [0, 0, 1, 1, 2, 3, 4, 5, 6, 41, 99, -1, 500, 70_000];
    const NUMBERS: [f32; 16] = [
        0.0, 0.0, 1.0, -2.0, 0.5, -0.25, 1.0e-3, 70.0, 159.9, 160.0, 161.0, 2048.0, 163_839.0, 163_840.0, 163_841.0,
        0.1,
    ];
    const FAR: [&str; 10] = ["all", "water", "land", "trees", "objects", "buildings", "inst", "Land", "instanced", "x"];
    const IMAGES: [&str; 25] = [
        "",
        "albedo",
        "normal",
        "envmap",
        "ambient",
        "emit",
        "mv",
        "ldepth",
        "ssrnphit",
        "ssrcolor",
        "ssrblur",
        "ssrdepth",
        "diff",
        "spec",
        "tilediff",
        "tilespec",
        "ao",
        "ao2x",
        "clocal",
        "fogofwar",
        "cfogofwar",
        "clocalnorm",
        "local",
        "taa",
        "Albedo",
    ];
    const MENUS: [&str; 4] = ["PipboyMenu", "pipboymenu", "HUDMenu", "NoSuchMenu"];

    fn one<T: Copy>(of: &[T], random: &mut Random) -> T {
        of[random.below(of.len() as u32) as usize]
    }
    match kind {
        0 => Typed::text(match command {
            "ToggleLODLand" => one(&FAR, random),
            "ViewGBuffer" => one(&IMAGES, random),
            _ => one(&MENUS, random),
        }),
        1 => Typed::whole(one(&WHOLE, random)),
        2 => Typed::number(one(&NUMBERS, random)),
        4 => match random.below(3) {
            2 => Typed::NOTHING,
            thing => form(theirs.things[thing as usize], THINGS[thing as usize], *b"REFR"),
        },
        62 if command == "PlayEventCamera" && random.below(3) > 0 => form(theirs.shot, SHOT, *b"CAMS"),
        62 => match random.below(4) {
            0 => Typed::NOTHING,
            1 => form(theirs.other, OTHER, *b"GLOB"),
            _ => form(theirs.sounds, SOUNDS, *b"SCSN"),
        },
        other => panic!("nobody knows what {command} wants for {other}"),
    }
}

fn form(address: usize, number: u32, kind: [u8; 4]) -> Typed {
    let found = Found { id: FormId(number), kind: Tag(kind) };
    Typed { ours: Argument::Form(found), ..Typed::form(address, number) }
}

/// A command of this name.
fn asked(game: &Game, name: &str) -> Asked {
    Asked::read(game, COMMANDS.iter().find(|command| &*command.name == name).unwrap())
}

fn number_of(kind: MessageKind) -> u32 {
    match kind {
        MessageKind::Show => 1,
        MessageKind::Hide => 3,
        MessageKind::ForceHide => 4,
        other => panic!("no command sends {other:?}"),
    }
}

/// Types commands by chance into both games, and compares everything after each of them: whether it worked, what was
/// printed, what is on, all numbers, settings, messages, and what others are asked for.
#[test]
#[ignore = "needs the game's executable"]
fn commands_change_the_same() {
    const COMMANDS_IN_A_GAME: u32 = 40_000;
    /// How often something is chosen that is no command: another place, where sight may be outdated.
    const MOVES: u32 = 60;
    const SET_OUTDATED: usize = 0x1_4280_9eb0;

    let mut game = game();
    let at_start = on_by_bytes(&game);
    let of_bytes: Parts = BYTES.iter().map(|(part, ..)| *part).collect();
    let theirs = Theirs::new(&mut game);
    // What the game decides only when it starts the graphics.
    let by_settings = Parts::SKIN_LIGHT | Parts::OCCLUSION_QUERIES;
    assert_eq!(at_start - by_settings, (Parts::AT_START & of_bytes) - by_settings);
    // SAFETY: these are bytes.
    unsafe {
        for (part, place, is_reversed) in BYTES {
            *game.global::<u8>(place) = u8::from(Parts::AT_START.contains(part) != is_reversed);
        }
    }

    let mut random = Random::new(7);
    let mut settings = Settings::new(&game);
    let mut engine = outside();
    engine.display.followed = Parts::all();
    let commands: Vec<Asked> =
        COMPARED.iter().chain(&["RemoveSoundCategorySnapshot"]).map(|name| asked(&game, name)).collect();
    let mut used = BTreeSet::new();
    for step in 0..COMMANDS_IN_A_GAME {
        if step % MOVES == 0 {
            let numbers = [(); 22].map(|()| random.below(4000) as f32 / 256.0);
            theirs.set_look(&numbers);
            (engine.display.usual_look, engine.display.look) = (Some(look_of(numbers)), None);
            engine.display.is_sight_outdated = random.below(2) == 0;
            // SAFETY: the function takes these two.
            unsafe {
                let set = game.function::<unsafe extern "win64" fn(bool, bool)>(SET_OUTDATED);
                set(engine.display.is_sight_outdated, false);
            }
        }
        let asked = &commands[random.below(commands.len() as u32) as usize];
        let name = &*asked.command.name;
        let about =
            (name == "ToggleCollision" && random.below(3) > 0).then(|| FormId(THINGS[random.below(2) as usize]));
        let mut given = asked.arguments(&mut random, |random, kind| typed(&theirs, name, random, kind));
        if name == "ToggleFXCam" {
            // The table says that it takes a text, but the game has no place for one, and would crash.
            given.clear();
        }
        let their_value = theirs.carry_out(&game, asked, about, &given);

        let arguments: Vec<Argument> = given.iter().map(|typed| typed.ours.clone()).collect();
        let call = asked.call(about.map_or(0, |about| about.0), &arguments);
        let mut running = Running::new(&mut engine, &mut settings);
        let our_value = carry_out(&mut running, &call);
        let what = format!("step {step}: {name} {arguments:?} about {about:?}");
        assert_eq!(running.lines, PRINTED.take(), "{what}");
        assert_eq!(bits(our_value), bits(their_value), "{what}");

        let mut display = theirs.display(&game);
        // The camera for effects stops time by its speed.
        assert_eq!(SPEED.get(), if display.flies_for_effects { 0.0 } else { 1.0 }, "{what}");
        assert_eq!(MENUS_ARE_DRAWN.get(), display.on.contains(Parts::MENUS), "{what}");
        // To choose the usual distance is the same there as to choose none.
        assert_eq!(engine.display.farthest.unwrap_or(USUAL_FAR), display.farthest.unwrap_or(USUAL_FAR), "{what}");
        display.farthest = engine.display.farthest;
        display.is_sight_outdated = engine.display.is_sight_outdated;
        assert_eq!(engine.display, display, "{what}");
        let messages = engine.messages.drain(..).map(|message| (message.menu.to_string(), number_of(message.kind)));
        let expected = MESSAGES.take().into_iter();
        assert!(
            messages
                .map(|(menu, kind)| (menu.to_lowercase(), kind))
                .eq(expected.map(|(menu, kind)| (menu.to_lowercase(), kind))),
            "{what}"
        );
        for (place, _) in SETTINGS {
            let (setting, value) = setting(&game, place);
            assert_eq!(settings.0.get(setting), Some(&value), "{what}: {setting}");
        }

        engine.display.wishes.clear();
        WISHES.take();
        // SAFETY: the object has room for these. Whoever lets frames pass takes them back.
        unsafe { write(theirs.main, LEAVES, 0_u8) };
        used.insert(name);
    }
    assert_eq!(used.len(), commands.len());
}

/// A game whose player is outside.
fn outside() -> Engine {
    let mut engine = Engine { forms: Arc::new(forms()), ..Engine::default() };
    let Engine { cells, references, forms, .. } = &mut engine;
    let clock = Clock { hours: 0, is_cleared: &|_| false, factors: None };
    let world = forms.worlds.get(FormId(WORLD_OUTSIDE)).unwrap();
    cells.enter_world(world, Vec2::ZERO, &mut cells::Game { references, forms, clock });
    engine
}

/// Commands that only say something, or nothing, say the same.
#[test]
#[ignore = "needs the game's executable"]
fn sentences_are_the_same() {
    let mut game = game();
    let theirs = Theirs::new(&mut game);
    let mut random = Random::new(3);
    let mut settings = Settings::new(&game);
    let mut engine = Engine::default();
    for name in [
        "FreezeRenderAccumulation",
        "OutputMemContexts",
        "ResetMemContexts",
        "OutputArchiveProfile",
        "SetTriLinearThreshold",
        "SetMaxAniso",
        "SetGraphicMemoryHysteresis",
        "AllocateGraphicMemory",
        "ToggleMTR",
        "ToggleMTRDeferredLights",
        "SetNumMTRJobs",
        "SetESRAMSetup",
        "ToggleESRAM",
        // The game says nothing for the second and the fourth before the one in front of it was used once.
        "PrecomputedLOSGeneration",
        "PrecomputedLOSDebug",
        "GenerateCoverEdges",
        "GenerateCoverDebug",
        "FireAssert",
        "SetForceWetness",
        "LoadFlashMovie",
        "ShowLowMaxHeights",
        "ShowHighMaxHeights",
        "ShowMods",
        "ToggleTestLight",
    ] {
        let asked = asked(&game, name);
        // With a second argument, the game ends itself for `FireAssert`.
        let given = if name == "FireAssert" {
            vec![Typed::text("a")]
        } else {
            asked.arguments(&mut random, |random, kind| typed(&theirs, name, random, kind))
        };
        let their_value = theirs.carry_out(&game, &asked, None, &given);
        let arguments: Vec<Argument> = given.iter().map(|typed| typed.ours.clone()).collect();
        let mut running = Running::new(&mut engine, &mut settings);
        let our_value = carry_out(&mut running, &asked.call(0, &arguments));
        assert_eq!((bits(our_value), &running.lines), (bits(their_value), &PRINTED.take()), "{name}");
    }
    assert_eq!(engine.display, Display::default());
}

/// Without anybody who looks at it, no command changes anything, and each of them says that it is not there yet.
#[test]
#[ignore = "needs the game's executable"]
fn nothing_is_pretended() {
    let mut engine = outside();
    let mut settings = Settings(CurrentSettings::new(SettingsFiles::default()));
    let (mut missing, mut others) = (0, Vec::new());
    for command in COMMANDS.iter().filter(|command| command.group == Group::Display) {
        let call = f4_script::console::Call { command, about: None, arguments: &[] };
        let mut running = Running::new(&mut engine, &mut settings);
        let value = carry_out(&mut running, &call);
        if running.lines == [format!("{} is not there yet.", command.name)] {
            assert_eq!(value, None, "{}", command.name);
            missing += 1;
        } else {
            others.push(&*command.name);
        }
    }
    assert_eq!(engine.display, Display::default());
    println!("{missing} are not there yet, but {others:?} are");
    for name in ["ToggleSky", "SetFog", "ToggleFlyCam", "QuitGame", "SetCameraFOV", "ToggleLensFlare", "PrintHDRParam"]
    {
        assert!(!others.contains(&name), "{name}");
    }
}

/// Commands of which the released game has only the name fail there, and we know that they do.
#[test]
#[ignore = "needs the game's executable"]
fn gone_commands_fail() {
    let mut game = game();
    replace_reader(&mut game);
    for name in ["PrintShaderMacros", "SoundCatMod", "ChangeStance", "BuildAnimationData", "SetPresentInterval"] {
        let asked = asked(&game, name);
        assert_eq!((asked.command.group, asked.carry_out(&game, 0, &[])), (Group::Gone, None), "{name}");
    }
}
