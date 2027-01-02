//! `f4_gameplay::camera` against the game.
//!
//! The game makes its own `PlayerCamera` with all of its views, and runs `PlayerCamera::UpdateCamera` for hundreds of
//! frames. Everything around it is made up: who is followed, what they do, where their bones are, and the walls. Both
//! sides get the same.
//!
//! Rotations come from `glam`, which the game's own approximations differ from in the last digits. What is fed back
//! from frame to frame keeps that from growing, except where somebody looks straight up or down.

mod buttons;
mod dialogues;
mod path_choice;
mod shots;
mod solid;
mod staged;
mod talking;

use std::{
    ffi::c_void,
    ptr,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::{
    maths::Transform,
    random::Random,
    settings::{Settings, Value},
};
use f4_gameplay::camera::{
    Camera, CameraSettings, Effect, Followed, Frame, Surroundings, View,
    bones::{Bones, Control, Target},
    changes::Seat,
    first_person::{Arms, Doing, FirstPersonSettings, Sights},
    free::FreeInput,
    menu::Direction,
    mounted::Mount,
    shake::{Blow, Movement},
    staged::Staged,
    third_person::{Button, Drawn, Press, ThirdPersonSettings},
    walls::{Sweep, Visibility, Walls},
};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_world::ReferenceKey;
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};
use slotmap::{Key, KeyData};

/// Handles of references, as the game's stand-ins know them.
const PLAYER: u32 = 1;
const MOUNT: u32 = 2;
const STRANGER: u32 = 3;
const FURNITURE: u32 = 4;

/// Made-up walls and people, for both sides.
#[derive(Clone, Debug, Default)]
struct World {
    /// Planes that one cannot go through from their front: a direction and the distance from the origin.
    planes: Vec<(Vec3, f32)>,
    /// Somebody who stands near the camera's way.
    stranger: Vec3,
    /// Where the body of the one followed is.
    body: Vec3,
    /// How well the player, the mount and the stranger can be seen.
    visibility: [u8; 4],
}

impl World {
    fn stop(&self, from: Vec3, to: Vec3, radius: f32) -> Option<Vec3> {
        let way = to - from;
        let part = self
            .planes
            .iter()
            .filter_map(|&(normal, distance)| {
                let (start, end) = (from.dot(normal) - distance - radius, to.dot(normal) - distance - radius);
                (start >= 0.0 && end < 0.0).then(|| start / (start - end))
            })
            .reduce(f32::min)?;
        Some(from + way * part)
    }

    /// What is left if the balls do not see what has the number of somebody: here, the stranger has a wall.
    fn without_wall_of(&self, group: u32) -> Self {
        let planes =
            if group == STRANGER { self.planes.iter().skip(1).copied().collect() } else { self.planes.clone() };
        Self { planes, ..self.clone() }
    }

    fn person(&self, place: Vec3) -> Option<u32> {
        ((place - self.stranger).length() < 60.0).then_some(STRANGER)
    }

    fn touches(&self, center: Vec3, radius: f32) -> bool {
        let Vec3 { x, y, z } = center - self.body;
        x.hypot(y) < radius + 30.0 && (0.0..140.0).contains(&z)
    }
}

fn key(handle: u32) -> ReferenceKey {
    KeyData::from_ffi(u64::from(handle) | 1 << 32).into()
}

fn handle(key: ReferenceKey) -> u32 {
    key.data().as_ffi() as u32
}

/// The same walls for the Rust.
struct Same(World);

impl Walls for Same {
    fn sweep(&self, from: Vec3, to: Vec3, radius: f32) -> Sweep {
        let stop = self.0.stop(from, to, radius);
        Sweep { stop, person: self.0.person(stop.unwrap_or(to)).map(key) }
    }

    fn ray(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        self.0.stop(from, to, 0.0)
    }

    fn is_way_free(&self, from: Vec3, to: Vec3, radius: f32, ignored: Option<ReferenceKey>) -> bool {
        self.0.without_wall_of(ignored.map_or(PLAYER, handle)).stop(from, to, radius).is_none()
    }

    fn touches_followed(&self, center: Vec3, radius: f32) -> bool {
        self.0.touches(center, radius)
    }

    fn visibility(&self, person: ReferenceKey) -> Visibility {
        match self.0.visibility[handle(person) as usize] {
            0 => Visibility::Visible,
            2 => Visibility::Hidden,
            _ => Visibility::Changing,
        }
    }
}

/// What the game's stand-ins answer with, and what they were told.
#[derive(Debug, Default)]
struct Stage {
    world: World,
    people: [usize; 5],
    /// The node `CamTarget`, or 0.
    target: usize,
    /// The bone that an animation moves the camera with, or 0.
    bone: usize,
    can_change_view: bool,
    player_time: f32,
    effects: Vec<Told>,
    /// Who can be seen or not from the next frame on.
    fading: Vec<(u32, u8)>,
    riding: bool,
    steered: bool,
    sit_state: u32,
    walks_freely: bool,
    uses_arms: bool,
    may_look: bool,
    uses_gamepad: bool,
    under_control: bool,
    pitch_offset: f32,
    arms_pitch: f32,
    weapon: usize,
    middle: usize,
    seat: Option<Seat>,
}

/// An effect in the words of the test, as the two sides say them differently.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Told {
    Arms(bool),
    FadeOut(u32),
    FadeIn(u32),
    Picture(u16, f32),
    Turn(f32),
    Vanity(bool),
    Bleedout(bool),
}

static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    action(STAGE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// Places in the stand-ins of people where tests keep their own numbers, behind all that the game has there.
mod own {
    pub const HANDLE: usize = 0x3000;
    pub const HEADING: usize = 0x3004;
    pub const EYES: usize = 0x3008;
    pub const SCREEN_SPACE: usize = 0x300c;
    pub const PIVOTS: usize = 0x3010;
    pub const POWER_ARMOR: usize = 0x3014;
    pub const SPEED: usize = 0x3018;
    pub const SLOPE: usize = 0x301c;
    pub const BODY: usize = 0x3020;
}

/// Places that the game knows.
const ANGLES: usize = 0xc0;
const POSITION: usize = 0xd0;
const REFERENCES: usize = 0x28;
const STATE: usize = 0x128;

mod stand_ins {
    use super::*;

    pub unsafe extern "win64" fn resolve(handle: *const u32, out: *mut *const Memory) -> bool {
        // SAFETY: the game passes a handle and a place for a pointer.
        unsafe {
            let person = stage(|stage| stage.people[*handle as usize]) as *mut Memory;
            *out = person;
            let Some(person) = person.as_mut() else { return false };
            person.set(REFERENCES, person.get::<i32>(REFERENCES) + 1);
        }
        true
    }

    pub extern "win64" fn body(person: &Memory) -> usize {
        person.get(own::BODY)
    }
    pub extern "win64" fn heading(person: &Memory) -> f32 {
        person.get(own::HEADING)
    }
    pub extern "win64" fn pivots(person: &Memory) -> bool {
        person.get::<u32>(own::PIVOTS) != 0
    }
    pub extern "win64" fn eyes(person: &Memory) -> f32 {
        person.get(own::EYES)
    }
    pub extern "win64" fn screen_space(person: &Memory) -> bool {
        person.get::<u32>(own::SCREEN_SPACE) != 0
    }
    pub extern "win64" fn power_armor(person: &Memory) -> bool {
        person.get::<u32>(own::POWER_ARMOR) != 0
    }
    pub extern "win64" fn speed(person: &Memory) -> f32 {
        person.get(own::SPEED)
    }
    pub extern "win64" fn height(_: &Memory) -> f32 {
        128.0
    }
    pub extern "win64" fn looking(person: &Memory) -> f32 {
        person.get::<f32>(own::SLOPE) + person.get::<f32>(ANGLES)
    }
    pub extern "win64" fn look_to(person: &mut Memory, angle: f32) {
        person.set(ANGLES, if angle > LOOKING[1] { LOOKING[1] } else { angle.max(LOOKING[0]) });
    }
    pub extern "win64" fn turn_by(person: &mut Memory, angle: f32) {
        person.set(own::HEADING, person.get::<f32>(own::HEADING) + angle);
    }
    pub extern "win64" fn turn_to(person: &mut Memory, angle: f32) {
        person.set(own::HEADING, angle);
        person.set(ANGLES + 8, angle);
        stage(|stage| stage.effects.push(Told::Turn(angle)));
    }
    pub extern "win64" fn handle_of(person: &Memory, out: &mut u32) -> *const u32 {
        *out = person.get(own::HANDLE);
        out
    }
    pub extern "win64" fn is_riding(_: &Memory) -> bool {
        stage(|stage| stage.riding)
    }
    pub extern "win64" fn mount_handle(_: &Memory, out: &mut u32) -> *const u32 {
        *out = stage(|stage| if stage.riding { MOUNT } else { 0 });
        out
    }
    pub unsafe extern "win64" fn mount(_: &Memory, out: *mut *const Memory) -> bool {
        // SAFETY: the game passes a place for a pointer.
        stage(|stage| stage.riding) && unsafe { resolve(&MOUNT, out) }
    }
    pub extern "win64" fn is_steered(_: &Memory) -> bool {
        stage(|stage| stage.steered)
    }
    pub extern "win64" fn sit_state(_: usize) -> u32 {
        stage(|stage| stage.sit_state)
    }
    pub extern "win64" fn physics_world(_: usize) -> usize {
        1
    }
    pub unsafe extern "win64" fn sweep(
        _: usize,
        from: &Vec3,
        to: &mut Vec3,
        person: *mut *const Memory,
        radius: f32,
    ) -> bool {
        stage(|stage| {
            let stop = stage.world.stop(*from, *to, radius);
            let found = stage.world.person(stop.unwrap_or(*to)).map_or(0, |handle| stage.people[handle as usize]);
            // SAFETY: the game passes a place for a pointer.
            unsafe { *person = found as *const Memory };
            *to = stop.unwrap_or(*to);
            stop.is_some()
        })
    }
    pub extern "win64" fn ray(_: usize, from: &Vec3, to: &mut Vec3) -> bool {
        let stop = stage(|stage| stage.world.stop(*from, *to, 0.0));
        *to = stop.unwrap_or(*to);
        stop.is_some()
    }
    /// `CameraCaster::KeepOutOfCharacter`: the one followed is not where they are, but moved by the camera's view from
    /// behind. Its radius is in meters.
    pub extern "win64" fn touches(person: &Memory, point: &Vec3, radius: f32, _: f32) -> bool {
        let camera = CAMERA.load(Ordering::Relaxed) as *const Memory;
        let body = person.get::<*const Memory>(own::BODY);
        // SAFETY: the camera has its view from behind here, and that has the shift here. The body is a node.
        let shift = unsafe {
            let shift = (*(*camera).get::<*const Memory>(0xe0 + 8 * 8)).get::<Vec3>(0x90);
            rotation(&*body, 0x30) * shift
        };
        stage(|stage| stage.world.touches(*point - shift, radius * METER))
    }
    pub extern "win64" fn fade_in(person: &Memory) {
        fade(person, 0, Told::FadeIn);
    }
    pub extern "win64" fn fade_out(person: &Memory) {
        fade(person, 2, Told::FadeOut);
    }
    /// Lets somebody be seen or not from the next frame on, as that takes some time.
    fn fade(person: &Memory, visibility: u8, effect: fn(u32) -> Told) {
        let handle = person.get(own::HANDLE);
        stage(|stage| {
            stage.fading.push((handle, visibility));
            stage.effects.push(effect(handle));
        });
    }
    pub extern "win64" fn create_handle(out: &mut u32, person: &Memory) -> *const u32 {
        *out = person.get(own::HANDLE);
        out
    }
    pub extern "win64" fn show_arms(_: usize, shows: bool) {
        stage(|stage| stage.effects.push(Told::Arms(shows)));
    }
    pub extern "win64" fn picture(_: usize, number: u16, strength: f32) {
        stage(|stage| stage.effects.push(Told::Picture(number, strength)));
    }
    pub extern "win64" fn vanity(begins: bool) {
        stage(|stage| stage.effects.push(Told::Vanity(begins)));
    }
    pub extern "win64" fn time_slowdown(_: usize, world: f32, _: f32) {
        stage(|stage| stage.effects.push(Told::Bleedout(world != 0.0)));
    }
    pub extern "win64" fn always() -> bool {
        true
    }
    pub extern "win64" fn never() -> bool {
        false
    }
    pub extern "win64" fn is_workbench() -> bool {
        stage(|stage| stage.seat == Some(Seat::Workbench))
    }
    pub extern "win64" fn is_for_first_person() -> bool {
        stage(|stage| matches!(stage.seat, Some(Seat::FirstPerson { .. })))
    }
    pub extern "win64" fn is_for_third_person() -> bool {
        stage(|stage| stage.seat == Some(Seat::ThirdPerson))
    }
    pub extern "win64" fn can_change_view() -> bool {
        stage(|stage| stage.can_change_view)
    }
    pub extern "win64" fn player_time() -> f32 {
        stage(|stage| stage.player_time)
    }
    pub extern "win64" fn target(_: usize, _: usize, _: bool, _: bool) -> usize {
        stage(|stage| stage.target)
    }
    pub extern "win64" fn middle() -> usize {
        stage(|stage| stage.middle)
    }
    pub extern "win64" fn uses_arms() -> bool {
        stage(|stage| stage.uses_arms)
    }
    pub extern "win64" fn walks_freely() -> bool {
        stage(|stage| stage.walks_freely)
    }
    pub extern "win64" fn is_controlled() -> bool {
        stage(|stage| stage.under_control)
    }
    pub extern "win64" fn may_look() -> bool {
        stage(|stage| stage.may_look)
    }
    pub extern "win64" fn uses_gamepad() -> bool {
        stage(|stage| stage.uses_gamepad)
    }
    pub extern "win64" fn pitch_offset(_: usize, _: usize, out: &mut f32) -> bool {
        *out = stage(|stage| stage.pitch_offset);
        true
    }
    pub extern "win64" fn set_pitch_offset(_: usize, _: usize, value: f32) -> bool {
        stage(|stage| stage.arms_pitch = value);
        true
    }
    pub extern "win64" fn weapon(_: usize, out: &mut [usize; 2], _: u32) -> *const [usize; 2] {
        *out = [stage(|stage| stage.weapon), 0];
        out
    }
    pub extern "win64" fn defaults() -> *const Memory {
        EMPTY.0.as_ptr().cast()
    }
    /// Updates the node that shakes: its animation turns it by its time.
    pub unsafe extern "win64" fn update_shaking(node: &mut Memory, time: &f32, _: u32) {
        node.set_transform(0x30, &Transform { rotation: shaken(*time), ..Transform::IDENTITY });
    }

    /// An object whose references can be counted.
    #[repr(C, align(16))]
    pub struct Counted(pub [u32; 0x40]);
    // SAFETY: only the game's code on one thread at a time changes it.
    unsafe impl Sync for Counted {}
    pub static COUNTED: Counted = Counted([0x100; 0x40]);
    pub static EMPTY: Counted = Counted([0; 0x40]);
}

/// Where the game's camera is, for a stand-in.
static CAMERA: AtomicUsize = AtomicUsize::new(0);

/// How many units a meter has.
const METER: f32 = 69.991_25;

/// How far people can look up and down here.
const LOOKING: [f32; 2] = [-1.3, 1.2];

fn rotation(memory: &Memory, offset: usize) -> Mat3 {
    let [x, y, z]: [[f32; 4]; 3] = memory.get(offset);
    Mat3::from_cols_array_2d(&[x, y, z].map(|[x, y, z, _]| [x, y, z]))
}

/// How the camera is turned by the animation that shakes it, at a time.
fn shaken(time: f32) -> Mat3 {
    Mat3::from_euler(EulerRot::XYZ, (time * 9.0).sin() * 0.1, (time * 7.0).cos() * 0.05, (time * 5.0).sin() * 0.08)
}

/// Objects of the game that stay as long as the test runs.
fn kept(memory: Box<Memory>) -> &'static mut Memory {
    Box::leak(memory)
}

/// A table of virtual functions of which most must not be called.
fn functions(own: &[(usize, *const c_void)]) -> usize {
    extern "win64" fn unexpected() {
        let here = 0usize;
        // SAFETY: what is above on the stack was written by the callers.
        let stack = unsafe { std::slice::from_raw_parts(&raw const here, 64) };
        let callers: Vec<_> = stack.iter().filter(|value| (0x1_4000_1000..0x1_42c0_0000).contains(*value)).collect();
        eprintln!("the game called a virtual function that its stand-in does not have, from one of {callers:x?}");
        std::process::abort();
    }
    let mut functions = [unexpected as *const c_void; 0x140];
    for &(offset, function) in own {
        functions[offset / 8] = function;
    }
    Box::leak(Box::new(functions)).as_ptr().addr()
}

/// What the game calls that is not about cameras.
const REPLACED: [(usize, *const c_void); 67] = [
    (0x1_4002_3870, stand_ins::resolve as *const c_void),
    (0x1_4002_3740, stand_ins::resolve as *const c_void),
    (0x1_4000_ac90, stand_ins::resolve as *const c_void),
    (0x1_4002_29c0, stand_ins::create_handle as *const c_void),
    (0x1_40d8_96e0, stand_ins::eyes as *const c_void),
    (0x1_40db_0240, stand_ins::screen_space as *const c_void),
    (0x1_409c_c980, stand_ins::power_armor as *const c_void),
    (0x1_40db_8820, stand_ins::speed as *const c_void),
    (0x1_40d8_66a0, stand_ins::height as *const c_void),
    (0x1_40d9_8240, stand_ins::looking as *const c_void),
    (0x1_40d9_82c0, stand_ins::look_to as *const c_void),
    (0x1_40d7_2200, stand_ins::turn_by as *const c_void),
    (0x1_4040_bf90, stand_ins::turn_to as *const c_void),
    (0x1_4041_1410, stand_ins::handle_of as *const c_void),
    (0x1_4002_4370, stand_ins::is_riding as *const c_void),
    (0x1_40e0_f130, stand_ins::mount_handle as *const c_void),
    (0x1_40e0_f2c0, stand_ins::mount as *const c_void),
    (0x1_40db_4f00, stand_ins::is_steered as *const c_void),
    (0x1_403b_49a0, stand_ins::physics_world as *const c_void),
    (0x1_4082_3130, stand_ins::sweep as *const c_void),
    (0x1_4082_2d90, stand_ins::ray as *const c_void),
    (0x1_4082_3860, stand_ins::touches as *const c_void),
    (0x1_40d9_6fc0, stand_ins::fade_in as *const c_void),
    (0x1_40d9_6ff0, stand_ins::fade_out as *const c_void),
    (0x1_40ea_0cc0, stand_ins::show_arms as *const c_void),
    (0x1_40e9_ea70, stand_ins::picture as *const c_void),
    (0x1_40ae_2180, stand_ins::vanity as *const c_void),
    (0x1_40fe_39f0, stand_ins::time_slowdown as *const c_void),
    (0x1_40ea_3060, stand_ins::never as *const c_void),
    (0x1_40f4_2a90, stand_ins::can_change_view as *const c_void),
    (0x1_40fe_3ab0, stand_ins::player_time as *const c_void),
    (0x1_41c9_3980, stand_ins::target as *const c_void),
    (0x1_40ca_5ac0, stand_ins::middle as *const c_void),
    (0x1_40e0_0a20, stand_ins::uses_arms as *const c_void),
    (0x1_40db_86a0, stand_ins::uses_arms as *const c_void),
    (0x1_40e1_3750, stand_ins::uses_arms as *const c_void),
    (0x1_40f2_8da0, stand_ins::walks_freely as *const c_void),
    (0x1_40d7_2ae0, stand_ins::never as *const c_void),
    (0x1_40ea_d9f0, stand_ins::is_controlled as *const c_void),
    (0x1_41b2_0ce0, stand_ins::may_look as *const c_void),
    (0x1_41b2_bf40, stand_ins::uses_gamepad as *const c_void),
    (0x1_4081_d410, stand_ins::set_pitch_offset as *const c_void),
    (0x1_40df_fd00, stand_ins::weapon as *const c_void),
    (0x1_4006_b2a0, stand_ins::defaults as *const c_void),
    (0x1_4008_0710, stand_ins::is_riding as *const c_void),
    (0x1_41b1_0930, nothing as *const c_void),
    (0x1_41b1_0bf0, nothing as *const c_void),
    (0x1_4047_c9a0, has_keyword as *const c_void),
    (0x1_4031_51f0, stand_ins::is_workbench as *const c_void),
    (0x1_4031_52e0, stand_ins::is_for_first_person as *const c_void),
    (0x1_4031_5310, stand_ins::is_for_third_person as *const c_void),
    (0x1_4124_e5e0, nothing as *const c_void),
    (0x1_4124_e660, nothing as *const c_void),
    (0x1_4204_2160, stand_ins::never as *const c_void),
    (0x1_4008_a430, nothing as *const c_void),
    (0x1_40eb_0eb0, nothing as *const c_void),
    (0x1_40e3_7930, nothing as *const c_void),
    (0x1_40ae_1ff0, nothing as *const c_void),
    (0x1_40ae_2030, nothing as *const c_void),
    (0x1_41ac_9a70, nothing as *const c_void),
    (0x1_41ac_a530, nothing as *const c_void),
    (0x1_41ac_8040, nothing as *const c_void),
    (0x1_41ac_8110, nothing as *const c_void),
    (0x1_4082_db80, nothing as *const c_void),
    (0x1_40b9_7fe0, nothing as *const c_void),
    (0x1_41b2_0890, nothing as *const c_void),
    (0x1_41b2_0930, nothing as *const c_void),
];

/// Where the game has the single objects that its cameras ask.
mod place {
    pub const PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
    pub const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    pub const CONTROLS: usize = 0x1_459d_a218;
    pub const VATS: usize = 0x1_458e_2a30;
    pub const INPUT: [usize; 4] = [0x1_45a5_9238, 0x1_458d_0780, 0x1_45a5_f668, 0x1_458d_0898];
    pub const SHAKE: usize = 0x1_45a5_89e0;
    pub const SHAKE_TIME: usize = 0x1_458d_08b4;
    pub const SECONDS: usize = 0x1_45b5_b6d0;
    pub const REAL_SECONDS: usize = 0x1_45b5_b6d4;
    pub const CLOCK: usize = 0x1_45b5_b6d8;
    pub const SPECIAL_SEAT: usize = 0x1_45a0_1530;
    pub const MAIN: usize = 0x1_45aa_4278;
    pub const WORLD_ROOT: usize = 0x1_45aa_4358;
}

/// Everything about one frame, as both sides need it.
#[derive(Clone, Debug)]
struct Now {
    seconds: f32,
    real_seconds: f32,
    player_time: f32,
    clock: u64,
    /// The time of the animation that shakes the camera.
    shake_time: f32,
    look: Vec2,
    /// The player and what they ride.
    people: [Followed; 2],
    arms: Option<Arms>,
    head: Option<Transform>,
    target: Option<Transform>,
    control: Option<Control>,
    bone: Option<Transform>,
    middle: Option<Vec3>,
    drawn: Drawn,
    is_aiming: bool,
    is_toggle_held: bool,
    is_vanity_allowed: bool,
    can_change_view: bool,
    is_vats_on: bool,
    riding: Option<Mount>,
    is_knocked_down: bool,
    holds_pitch: bool,
    seat: Option<Seat>,
    free: FreeInput,
    doing: Doing,
    uses_gamepad: bool,
    shot: Option<Staged>,
    turned_aside: f32,
    talking: [Option<ReferenceKey>; 2],
    watched: Vec3,
    /// Whether the one followed sits, by the number of the game.
    sit_state: u32,
    world: World,
}

impl Now {
    fn quiet() -> Self {
        let person = Followed {
            is_player: true,
            position: Vec3::ZERO,
            root: Some(Transform::IDENTITY),
            heading: 0.0,
            body_heading: 0.0,
            pitch: 0.0,
            pitch_limits: LOOKING,
            slope: 0.0,
            eye_height: 120.0,
            head_without_body: None,
            pivots_to_face_camera: false,
            is_screen_space: false,
            desired_speed: 0.0,
            is_bleeding_out: false,
            is_in_power_armor: false,
            is_in_furniture: false,
            is_getting_into_furniture: false,
            has_special_seat: false,
        };
        Self {
            seconds: 1.0 / 60.0,
            real_seconds: 1.0 / 60.0,
            player_time: 1.0,
            clock: 1000,
            shake_time: 0.5,
            look: Vec2::ZERO,
            people: [person, Followed { is_player: false, ..person }],
            arms: None,
            head: None,
            target: None,
            control: None,
            bone: None,
            middle: None,
            drawn: Drawn::Nothing,
            is_aiming: false,
            is_toggle_held: false,
            is_vanity_allowed: true,
            can_change_view: true,
            is_vats_on: false,
            riding: None,
            is_knocked_down: false,
            holds_pitch: false,
            seat: None,
            free: FreeInput::default(),
            doing: Doing { walks_freely: true, may_look: true, ..Doing::default() },
            uses_gamepad: false,
            shot: None,
            turned_aside: 0.0,
            talking: [None; 2],
            watched: Vec3::MAX,
            sit_state: 0,
            world: World::default(),
        }
    }
}

/// The game's camera and ours, with the same around them.
struct Both<'a> {
    game: &'a Game,
    settings: CameraSettings,
    ours: Camera,
    random: Random,
    effects: Vec<Effect>,
    theirs: &'static mut Memory,
    people: [&'static mut Memory; 5],
    controls: &'static mut Memory,
    vats: &'static mut Memory,
    weapon: [&'static mut Memory; 4],
    root: &'static mut Memory,
    /// Nodes for bones: the base of the target, its parent, the target, the head, the control, the bone of an
    /// animation, the camera of the arms, the middle of the body, and the control of the arms.
    nodes: [&'static mut Memory; 9],
    now: Now,
    /// The functions that changed the view, for the message of a failure.
    changes: Vec<usize>,
}

const BASE: usize = 0;
const PARENT: usize = 1;
const TARGET: usize = 2;
const HEAD: usize = 3;
const CONTROL: usize = 4;
const BONE: usize = 5;
const ARMS: usize = 6;
const MIDDLE: usize = 7;
const ARMS_CONTROL: usize = 8;

fn prepared() -> MutexGuard<'static, Game> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let mut game = game();
    ONCE.call_once(|| {
        for (address, function) in REPLACED {
            // SAFETY: the stand-ins have the signatures of the originals, or take no arguments and give nothing.
            unsafe { game.replace(address, function) };
        }
    });
    game
}

/// Runs `action` while the game calls these stand-ins, which other tests do not want.
fn with_stand_ins(game: &mut Game, stand_ins: &[(usize, *const c_void)], action: impl FnOnce(&Game)) {
    /// How many bytes at the start of a function change.
    type Start = [u8; 12];

    /// Puts the starts of the game's functions back, also if `action` panics.
    struct Originals(Vec<(usize, Start)>);
    impl Drop for Originals {
        fn drop(&mut self) {
            for &(address, start) in &self.0 {
                // SAFETY: the image is writable, and no other thread runs its code.
                unsafe { (address as *mut Start).write(start) };
            }
        }
    }

    let mut originals = Originals(Vec::new());
    for &(address, function) in stand_ins {
        // SAFETY: the start of a function of the game. The stand-ins have the signatures of the originals, or take no
        // arguments and give nothing.
        unsafe {
            originals.0.push((address, *game.global(address)));
            game.replace(address, function);
        }
    }
    action(game);
}

/// Settings that are not the defaults, except for `seed` 0, but have the same signs or are 0. With others, there is no
/// number that the results could be. Nor are there any with which the camera is farther from its goal in each frame.
fn made_up<T: Settings>(game: &Game, seed: u32, is_stable: impl Fn(&T) -> bool) -> T {
    let signs = |group: &mut T| {
        let mut signs = Vec::new();
        group.visit(&mut |_, _, value| {
            signs.push(match value {
                Value::Float(&mut value) if value != 0.0 => Some(value > 0.0),
                Value::Integer(&mut value) if value != 0 => Some(value > 0),
                _ => None,
            });
        });
        signs
    };
    let usual = signs(&mut T::default());
    for attempt in 0.. {
        let mut group: T = game.settings(seed.wrapping_mul(1 << 20) + if seed == 0 { 0 } else { attempt });
        let signs = signs(&mut group);
        if usual.iter().zip(signs).all(|(usual, sign)| usual.is_none() || sign.is_none() || *usual == sign)
            && is_stable(&group)
        {
            return group;
        }
    }
    unreachable!("there are enough seeds")
}

fn made_up_settings(game: &Game, seed: u32) -> CameraSettings {
    CameraSettings {
        widths: made_up(game, seed, |_| true),
        first_person: made_up(game, seed, |it: &FirstPersonSettings| it.step_rest <= 1.0 && it.side_rest <= 1.0),
        third_person: made_up(game, seed, |it: &ThirdPersonSettings| it.recovery <= 1.0),
        walls: made_up(game, seed, |_| true),
        shake: made_up(game, seed, |_| true),
        seated: made_up(game, seed, |_| true),
        mounted: made_up(game, seed, |_| true),
        bleedout: made_up(game, seed, |_| true),
        vanity: made_up(game, seed, |_| true),
        menu: made_up(game, seed, |_| true),
        free: made_up(game, seed, |_| true),
        changes: made_up(game, seed, |_| true),
        shots: made_up(game, seed, |_| true),
        staged: made_up(game, seed, |_| true),
    }
}

/// Whether a reference has the keyword for where faces are made.
extern "win64" fn has_keyword() -> bool {
    true
}

impl<'a> Both<'a> {
    fn new(game: &'a Game, seed: u32) -> Self {
        *STAGE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Stage::default());
        let settings = made_up_settings(game, seed);
        // SAFETY: what the game computes from a setting when it starts, which was just changed.
        unsafe { game.function::<unsafe extern "win64" fn()>(0x1_42ac_3f70)() };
        let processes = [(); 5].map(|()| {
            let process = kept(Memory::new());
            process.set(8, [(); 2].map(|()| kept(Memory::new()).address()));
            process
        });
        let people = Self::people(&processes);
        stage(|stage| stage.people = std::array::from_fn(|index| if index == 0 { 0 } else { people[index].address() }));
        let [controls, vats, theirs, shake, shaking, timer] = [(); 6].map(|()| kept(Memory::new()));
        shaking.set(0, functions(&[(0x180, stand_ins::update_shaking as *const c_void)]));
        shaking.set(8, 0x100);
        timer.set(0x1c, 0.25f32);
        shaking.set(0x18, timer.address());
        shake.set(0x10, shaking.address());
        let [root, nodes @ ..] = [(); 10].map(|()| {
            let node = kept(Memory::new());
            // SAFETY: the signature of the constructor of `NiNode`, which is smaller than its place.
            unsafe { game.function::<unsafe extern "win64" fn(*mut Memory, u32)>(0x1_41b9_8920)(node, 4) };
            node.set(8, 0x100);
            node
        });
        let weapon = [(); 4].map(|()| kept(Memory::new()));
        // SAFETY: the signature of `NiNode::AttachChild`, and the addresses of the game's single objects.
        unsafe {
            let attach: unsafe extern "win64" fn(*const Memory, *const Memory, bool) = game.function(0x1_41b9_8a10);
            attach(&*nodes[BASE], &*nodes[PARENT], false);
            attach(&*nodes[PARENT], &*nodes[TARGET], false);
            for address in place::PLAYER {
                *game.global(address) = people[PLAYER as usize].address();
            }
            *game.global(place::PLAYER_HANDLE) = PLAYER;
            *game.global(place::CONTROLS) = controls.address();
            *game.global(place::VATS) = vats.address();
            *game.global(place::MAIN) = kept(Memory::new()).address();
            *game.global(place::SHAKE) = shake.address();
            for address in place::INPUT {
                *game.global(address) = kept(Memory::new()).address();
            }
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4124_8a50)(theirs);
            CAMERA.store(theirs.address(), Ordering::Relaxed);
            // No body for physics, and the player to follow.
            theirs.set(0x148, 0x7fff_ffffu32);
            theirs.set(0x64, PLAYER);
            let now = Now::quiet();
            *game.global(place::SECONDS) = now.seconds;
            game.function::<unsafe extern "win64" fn(*mut Memory, *const Memory)>(0x1_4124_8ee0)(theirs, root);
            theirs.set(0x30, true);
            let set_shake: unsafe extern "win64" fn(f32, f32) = game.function(0x1_4082_e050);
            set_shake(0.0, 0.0);
        }
        let mut both = Self {
            game,
            ours: Camera::new(&settings),
            settings,
            random: game.random(seed),
            effects: Vec::new(),
            theirs,
            people,
            controls,
            vats,
            weapon,
            root,
            nodes,
            now: Now::quiet(),
            changes: Vec::new(),
        };
        both.show();
        both.with_ours(|ours, settings, around| ours.revert(settings, around));
        both.forget_effects();
        both
    }

    /// People with nothing but what cameras ask.
    fn people(processes: &[&'static mut Memory; 5]) -> [&'static mut Memory; 5] {
        let state = functions(&[(0x120, stand_ins::sit_state as *const c_void)]);
        let holder = functions(&[(0x98, stand_ins::pitch_offset as *const c_void)]);
        let keywords = functions(&[(0x8, has_keyword as *const c_void)]);
        let person = functions(&[
            (0x458, stand_ins::body as *const c_void),
            (0x460, stand_ins::body as *const c_void),
            (0x638, stand_ins::heading as *const c_void),
            (0x8a8, stand_ins::pivots as *const c_void),
            (0x2e0, nothing as *const c_void),
        ]);
        let movement = kept(Memory::new());
        movement.set(8, 0x100);
        std::array::from_fn(|index| {
            let memory = kept(Memory::new());
            memory.set(0, person);
            memory.set(0x1a, 0x41u8);
            memory.set(REFERENCES, 0x100);
            memory.set(0x48, holder);
            memory.set(0x50, keywords);
            memory.set(0xb8, 1usize);
            memory.set(STATE, state);
            memory.set(0x300, processes[index].address());
            memory.set(0x318, movement.address());
            memory.set(0x100, movement.address());
            memory.set(0xe0, movement.address());
            memory.set(0x418, kept(Memory::new()).address());
            memory.set(own::HANDLE, index as u32);
            memory
        })
    }

    /// Gives the game what is around the camera now.
    fn show(&mut self) {
        for (handle, visibility) in stage(|stage| std::mem::take(&mut stage.fading)) {
            stage(|stage| stage.world.visibility[handle as usize] = visibility);
            let process = self.people[handle as usize].get::<*const Memory>(0x300);
            // SAFETY: each person has a process, and that has a part for those who are near.
            unsafe { (*(*process).get::<*mut Memory>(0x10)).set(0x220, u32::from(visibility)) };
        }
        // Rounding can decide whether the camera looks for walls at all, and then only one side takes random numbers.
        self.random = self.game.random(self.now.clock as u32);
        for person in &mut self.now.people {
            person.is_in_furniture &= self.now.sit_state != 0;
            person.is_getting_into_furniture = person.is_in_furniture && ![3, 7].contains(&self.now.sit_state);
        }
        let now = self.now.clone();
        for (index, person) in now.people.iter().enumerate() {
            let memory = &mut self.people[index + 1];
            memory.set(ANGLES, [person.pitch, 0.0, person.body_heading]);
            memory.set(POSITION, person.position);
            memory.set(own::HEADING, person.heading);
            memory.set(own::SLOPE, person.slope);
            memory.set(own::EYES, person.eye_height);
            memory.set(own::SCREEN_SPACE, u32::from(person.is_screen_space));
            memory.set(own::PIVOTS, u32::from(person.pivots_to_face_camera));
            memory.set(own::POWER_ARMOR, u32::from(person.is_in_power_armor));
            memory.set(own::SPEED, person.desired_speed);
            memory.set(own::BODY, self.nodes[BASE].address());
            let knocked_down = u32::from(now.is_knocked_down) << 21;
            memory.set(0x130, if person.is_bleeding_out { 8u32 << 17 } else { 0 } | knocked_down);
            let aims = if now.is_aiming { 6u32 << 14 } else { 0 };
            let is_drawn = now.drawn != Drawn::Nothing || now.arms.is_some_and(|arms| arms.weapon_offset.is_some());
            let drawn = if is_drawn { 3 << 1 } else { 0 };
            let sits = if now.seat == Some(Seat::FirstPerson { is_used: true }) { 2 << 18 } else { 0 };
            memory.set(0x134, aims | drawn | sits);
        }
        self.people[PLAYER as usize].set(0xe01, u8::from(now.holds_pitch) << 5);
        let followed = self.followed();
        let furniture = if followed.is_in_furniture { FURNITURE } else { 0 };
        let places: [(usize, Option<Transform>); 7] = [
            (BASE, followed.root),
            (PARENT, Some(Transform::IDENTITY)),
            (TARGET, now.target),
            (HEAD, now.head),
            (BONE, now.bone),
            (ARMS, now.arms.map(|arms| arms.camera)),
            (MIDDLE, now.middle.map(|translation| Transform { translation, ..Transform::IDENTITY })),
        ];
        for (index, transform) in places {
            for offset in [0x30, 0x70] {
                self.nodes[index].set_transform(offset, &transform.unwrap_or(Transform::IDENTITY));
            }
        }
        // What the race of the mount says about the camera. The original has no mount without a race.
        let race = self.people[MOUNT as usize].get::<*mut Memory>(0x418);
        let camera = now.riding.and_then(|mount| mount.camera).unwrap_or_default();
        // SAFETY: the race was made for this person.
        unsafe { (*race).set(0x1f4, camera) };
        let flying = self.state(3);
        let FreeInput { movement, rise, lift, runs } = now.free;
        flying.set(0x3c, [rise, 0.0]);
        flying.set(0x54, i16::from(lift));
        flying.set(0x56, runs);
        self.controls.set(0x44, movement);
        let control = |control: Option<Control>| {
            let Control { picture, strength, width } = control.unwrap_or_default();
            Vec3::new(f32::from(picture), strength, width)
        };
        self.nodes[CONTROL].set(0x60, control(now.control));
        self.nodes[ARMS_CONTROL].set(0x60, control(now.arms.and_then(|arms| arms.control)));
        let nodes = self.nodes.each_ref().map(|node| node.address());
        let address = |index: usize, is_there: bool| if is_there { nodes[index] } else { 0 };
        for view in 7..=12 {
            let state = self.state(view);
            state.set(0xd0, address(HEAD, now.head.is_some()));
            state.set(0xd8, address(CONTROL, now.control.is_some()));
        }
        let arms = self.state(0);
        arms.set(0x50, address(ARMS, now.arms.is_some()));
        arms.set(0x58, address(ARMS_CONTROL, now.arms.is_some_and(|arms| arms.control.is_some())));
        self.state(4).set(0x28, address(ARMS, now.arms.is_some()));
        self.show_weapon(now.arms);
        self.controls.set(0x4c, now.look);
        self.controls.set(0x8a, now.is_toggle_held);
        self.controls.set(0x8b, now.is_vanity_allowed);
        self.vats.set(0x40, u32::from(now.is_vats_on));
        // SAFETY: numbers of the game's clocks, and a pointer that is only compared with null.
        unsafe {
            *self.game.global(place::SECONDS) = now.seconds;
            *self.game.global(place::REAL_SECONDS) = now.real_seconds;
            *self.game.global(place::CLOCK) = now.clock;
            *self.game.global(place::SHAKE_TIME) = now.shake_time;
            *self.game.global(place::SPECIAL_SEAT) = usize::from(followed.has_special_seat);
        }
        for person in [PLAYER, MOUNT] {
            let process = self.people[person as usize].get::<*mut Memory>(0x300);
            // SAFETY: the process was made for this person.
            unsafe { (*process).get::<*mut Memory>(8).as_mut() }.into_iter().for_each(|process| {
                process.set(0x3a4, [furniture; 2]);
            });
        }
        let arms = now.arms;
        stage(|stage| {
            let visibility = stage.world.visibility;
            stage.world = World { visibility, ..now.world.clone() };
            stage.target = address(TARGET, now.target.is_some());
            stage.middle = address(MIDDLE, now.middle.is_some());
            stage.can_change_view = now.can_change_view;
            stage.player_time = now.player_time;
            stage.riding = now.riding.is_some();
            stage.steered = now.riding.is_some_and(|mount| mount.is_steered);
            stage.sit_state = now.sit_state;
            stage.seat = now.seat;
            stage.walks_freely = now.doing.walks_freely;
            stage.uses_arms = now.doing.uses_arms;
            stage.may_look = now.doing.may_look;
            stage.under_control = now.doing.is_seated && now.sit_state != 3;
            stage.uses_gamepad = now.uses_gamepad;
            stage.pitch_offset = arms.map_or(0.0, |arms| arms.pitch_offset);
        });
    }

    /// The weapon in the player's hands, with its sights and how it moves the camera.
    fn show_weapon(&mut self, arms: Option<Arms>) {
        let addresses = self.weapon.each_ref().map(|memory| memory.address());
        let [weapon, zoom, _, _] = &mut self.weapon;
        let sights = arms.and_then(|arms| arms.sights);
        let offset = arms.and_then(|arms| arms.weapon_offset).filter(|&offset| offset != Vec3::ZERO);
        let factor = sights.and_then(|sights| sights.zoom);
        weapon.set(0x228, if offset.is_some() || factor.is_some() { addresses[1] } else { 0 });
        weapon.set(0x230, if sights.is_some() { addresses[3] } else { 0 });
        zoom.set(0x20, factor.unwrap_or(1.0));
        zoom.set(0x2c, offset.unwrap_or(Vec3::ZERO));
        self.weapon[3].set(0x20, sights.map_or(0.0, |sights| sights.seconds));
        self.weapon[0].set(0x2cf, if self.now.drawn == Drawn::Gun { 9u8 } else { 1 });
        stage(|stage| stage.weapon = if sights.is_some() { addresses[0] } else { 0 });
    }

    /// The one whom the camera follows.
    fn followed(&self) -> Followed {
        self.now.people[usize::from(self.ours.follows_mount())]
    }

    /// The numbers of the views that the game comes back to.
    fn returns(&self) -> Vec<u32> {
        let count = self.theirs.get::<u32>(0xd8);
        (0..count as usize)
            .map(|index| {
                let state = if self.theirs.get::<i32>(0x68) < 0 {
                    self.theirs.get::<*const Memory>(0x70 + index * 8)
                } else {
                    // SAFETY: the list has its items there if there are too many for the camera itself.
                    unsafe { *self.theirs.get::<*const *const Memory>(0x70).add(index) }
                };
                // SAFETY: the game keeps the views in the list, and each has its number here.
                unsafe { (*state).get(0x20) }
            })
            .collect()
    }

    /// The game's state of a view, by its number.
    fn state(&self, view: usize) -> &'static mut Memory {
        // SAFETY: the game has made its views here, and only this thread uses them.
        unsafe { &mut *self.theirs.get::<*mut Memory>(0xe0 + view * 8) }
    }

    /// Calls something of our camera with all that is around it.
    fn with_ours<R>(&mut self, action: impl FnOnce(&mut Camera, &CameraSettings, &mut Surroundings<'_>) -> R) -> R {
        self.with_ours_for(usize::from(self.ours.follows_mount()), action)
    }

    /// The same for the person at an index, whom the camera is about to follow.
    fn with_ours_for<R>(
        &mut self,
        index: usize,
        action: impl FnOnce(&mut Camera, &CameraSettings, &mut Surroundings<'_>) -> R,
    ) -> R {
        let now = &self.now;
        let pair = |time| Movement { start: shaken(0.25), now: shaken(time) };
        let frame = Frame {
            seconds: now.seconds,
            real_seconds: now.real_seconds,
            player_time: now.player_time,
            clock: now.clock,
            holds_pitch: now.holds_pitch,
            look: now.look,
            free: now.free,
            uses_gamepad: now.uses_gamepad,
            is_toggle_held: now.is_toggle_held,
            is_vanity_allowed: now.is_vanity_allowed,
            can_change_view: now.can_change_view,
            is_vats_on: now.is_vats_on,
            is_aiming: now.is_aiming,
            drawn: now.drawn,
            is_player_knocked_down: now.is_knocked_down,
            player_position: now.people[0].position,
            doing: now.doing,
            arms: now.arms.as_ref(),
            bones: Bones {
                camera: now.head,
                target: now
                    .target
                    .map(|place| Target { place, base: self.followed().root.unwrap_or(Transform::IDENTITY) }),
                control: now.control,
                animated: now.bone,
            },
            middle: now.middle,
            riding: now.riding,
            player: key(PLAYER),
            mount: now.riding.map(|_| key(MOUNT)),
            talking: now.talking,
            shot: now.shot.as_ref(),
            turned_aside: now.turned_aside,
            watched: now.watched,
            shaking: Some(pair(now.shake_time)),
        };
        let mut followed = now.people[index];
        let mut world = now.world.clone();
        world.visibility = stage(|stage| stage.world.visibility);
        let result = action(
            &mut self.ours,
            &self.settings,
            &mut Surroundings {
                frame: &frame,
                followed: &mut followed,
                walls: &Same(world),
                random: &mut self.random,
                effects: &mut self.effects,
            },
        );
        self.now.people[index] = followed;
        result
    }

    /// Lets both sides do something between two frames. `address` is a function of the game's `PlayerCamera`.
    fn both(
        &mut self,
        address: usize,
        arguments: [usize; 2],
        ours: impl FnOnce(&mut Camera, &CameraSettings, &mut Surroundings<'_>),
    ) {
        self.show();
        // These change whom the camera follows, and then look at them.
        let index = match address {
            change::MOUNT | change::START_VANITY | change::TO_THIRD if self.now.riding.is_some() => 1,
            change::DISMOUNT | change::STOP_VANITY | change::TO_FIRST => 0,
            _ => usize::from(self.ours.follows_mount()),
        };
        self.changes.push(address);
        self.with_ours_for(index, ours);
        // SAFETY: the functions that the tests name take the camera and at most two numbers or pointers.
        unsafe {
            let function: unsafe extern "win64" fn(*mut Memory, usize, usize) = self.game.function(address);
            function(&raw mut *self.theirs, arguments[0], arguments[1]);
        }
    }

    fn forget_effects(&mut self) {
        self.effects.clear();
        stage(|stage| stage.effects.clear());
    }

    /// Lets a frame pass on both sides, and compares all that can be seen of it.
    fn frame(&mut self, tolerance: f32) -> Result<(), String> {
        self.show();
        let eye = self.with_ours(|ours, settings, around| ours.update(settings, around));
        // SAFETY: the signature of `PlayerCamera::UpdateCamera`.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4124_9690)(&raw mut *self.theirs) };

        let current = self.theirs.get::<*const Memory>(0x28);
        // SAFETY: the game always has a view.
        let view = unsafe { (*current).get::<u32>(0x20) };
        let mut wrong = Vec::new();
        if view != self.ours.view() as u32 {
            wrong.push(format!("the view is {:?} here, {view} in the game", self.ours.view()));
        }
        let returns = self.returns();
        if !returns.iter().copied().eq(self.ours.returns().iter().map(|&view| view as u32)) {
            wrong.push(format!("it comes back to {:?} here, {returns:?} in the game", self.ours.returns()));
        }
        let place: Vec3 = self.root.get(0x60);
        // Made-up settings can bring it very far away.
        let size = (place - self.now.people[0].position).length().max(100.0);
        let is_near = (place - eye.position).abs().cmple(Vec3::splat(tolerance * size)).all();
        if !is_near && !(place.is_nan() && eye.position.is_nan()) {
            wrong.push(format!("the eye is at {} here, {place} in the game", eye.position));
        }
        let turn = rotation(self.root, 0x30);
        if !turn.abs_diff_eq(Mat3::from_quat(eye.turn), tolerance) {
            wrong.push(format!("it is turned by {} here, {turn} in the game", Mat3::from_quat(eye.turn)));
        }
        // SAFETY: the signature of `PlayerCamera::AllowCharacterRotation`.
        let lets_turn = unsafe {
            self.game.function::<unsafe extern "win64" fn(*const Memory) -> bool>(0x1_4124_e410)(&*self.theirs)
        };
        if lets_turn != self.ours.lets_player_turn(self.now.is_toggle_held, self.followed().is_screen_space) {
            wrong.push(format!("whether the player can turn is {lets_turn} in the game"));
        }
        let mut compare = |what: &str, ours: f32, theirs: f32, tolerance: f32| {
            if (ours - theirs).abs() > tolerance || ours.is_nan() != theirs.is_nan() {
                wrong.push(format!("{what} is {ours} here, {theirs} in the game"));
            }
        };
        let width = |address| {
            // SAFETY: the signature of both functions for the width.
            unsafe { self.game.function::<unsafe extern "win64" fn(*const Memory) -> f32>(address)(&*self.theirs) }
        };
        compare("the width of the arms", self.ours.fov.of_first_person(), width(0x1_4124_d230), 1e-3);
        compare(
            "the width of the world",
            self.ours.fov.world + self.ours.fov.adjustment,
            self.theirs.get::<f32>(0x168) + self.theirs.get::<f32>(0x170),
            1e-3,
        );
        compare("the heading of the camera", self.ours.heading(), self.theirs.get(0x194), 1e-4);
        for (person, memory) in self.now.people.iter().zip(&self.people[1..]) {
            compare("how far somebody looks down", person.pitch, memory.get(ANGLES), 1e-4);
            compare("a heading", person.heading, memory.get(own::HEADING), 1e-4);
        }
        let shift = self.ours.third_person().body_shift();
        let theirs: Vec3 = self.state(8).get(0x90);
        compare("how far the body is moved", (shift - theirs).length(), 0.0, tolerance * size);

        let ours: Vec<_> = self.effects.iter().copied().map(told).collect();
        let theirs = stage(|stage| std::mem::take(&mut stage.effects));
        self.effects.clear();
        let same = |a: &Told, b: &Told| match (*a, *b) {
            (Told::Turn(a), Told::Turn(b)) => (a - b).abs() < 1e-3,
            (a, b) => a == b,
        };
        if ours.len() != theirs.len() || !ours.iter().zip(&theirs).all(|(a, b)| same(a, b)) {
            wrong.push(format!("the effects are {ours:?} here, {theirs:?} in the game"));
        }
        // The clock goes on, and the two stay together even if rounding would part them over the frames.
        self.now.clock += (self.now.seconds * 1000.0) as u64;
        self.now.shake_time += self.now.seconds;
        if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
    }
}

fn told(effect: Effect) -> Told {
    match effect {
        Effect::ShowArms(shows) => Told::Arms(shows),
        Effect::FadeOut(person) => Told::FadeOut(handle(person)),
        Effect::FadeIn(person) => Told::FadeIn(handle(person)),
        Effect::Picture { number, strength } => Told::Picture(number, strength),
        Effect::TurnPlayer(heading) => Told::Turn(heading),
        Effect::Vanity(begins) => Told::Vanity(begins),
        Effect::Bleedout(begins) => Told::Bleedout(begins),
    }
}

/// Somebody who walks, looks around and does things at random.
struct Walk {
    random: Random,
    velocity: Vec3,
}

impl Walk {
    fn new(seed: u32) -> Self {
        Self { random: Random::new(seed ^ 0x5eed), velocity: Vec3::ZERO }
    }

    fn chance(&mut self, percent: u32) -> bool {
        self.random.below(100) < percent
    }

    fn vector(&mut self, size: f32) -> Vec3 {
        Vec3::from_array([(); 3].map(|()| self.random.between(-size, size)))
    }

    /// A rotation that is no more than a quarter turn about each axis.
    fn rotation(&mut self, size: f32) -> Mat3 {
        let Vec3 { x, y, z } = self.vector(size);
        Mat3::from_euler(EulerRot::XYZ, x, y, z)
    }

    /// Changes what goes on, as from one frame to the next.
    fn step(&mut self, now: &mut Now) {
        now.seconds = self.random.between(0.005, 0.04);
        now.real_seconds = now.seconds * if self.chance(50) { 1.0 } else { 1.5 };
        if self.chance(3) {
            self.velocity = self.vector(400.0) * Vec3::new(1.0, 1.0, 0.2);
        }
        if self.chance(3) {
            self.velocity = Vec3::ZERO;
        }
        if self.chance(10) {
            now.look = if self.chance(50) { Vec2::ZERO } else { self.vector(2.0).truncate() };
        }
        let step = self.velocity * now.seconds;
        let turning = self.random.between(-0.05, 0.05);
        for person in &mut now.people {
            person.position += step;
            person.root = Some(Transform {
                rotation: Mat3::from_rotation_z(-person.heading),
                translation: person.position,
                scale: 1.0,
            });
            person.heading = (person.heading + turning).rem_euclid(std::f32::consts::TAU);
            person.body_heading = person.heading;
            person.desired_speed = self.velocity.length();
        }
        now.world.body = now.people[0].position;
    }
}

/// Runs made-up players for some frames, each with other settings, and says where the two sides differ.
fn compare(seeds: u32, frames: u32, tolerance: f32, act: impl FnMut(&mut Both<'_>, &mut Walk, u32)) {
    compare_in(&prepared(), seeds, frames, tolerance, act);
}

/// The same in a game that is already prepared.
fn compare_in(
    game: &Game,
    seeds: u32,
    frames: u32,
    tolerance: f32,
    mut act: impl FnMut(&mut Both<'_>, &mut Walk, u32),
) {
    for seed in 0..seeds {
        let mut both = Both::new(game, seed);
        let mut walk = Walk::new(seed);
        for frame in 0..frames {
            walk.step(&mut both.now);
            act(&mut both, &mut walk, frame);
            if let Err(wrong) = both.frame(tolerance) {
                let changes = &both.changes[both.changes.len().saturating_sub(4)..];
                let (view, now) = (both.ours.view(), &both.now);
                panic!("seed {seed}, frame {frame}, {view:?} after {changes:x?}:\n{wrong}\n{now:?}");
            }
        }
    }
}

/// Functions of the game's `PlayerCamera` that change the view.
mod change {
    pub const TO_THIRD: usize = 0x1_4124_a520;
    pub const TO_FIRST: usize = 0x1_4124_a230;
    pub const START_VANITY: usize = 0x1_4124_e6d0;
    pub const STOP_VANITY: usize = 0x1_4124_e740;
    pub const OPEN_MENU: usize = 0x1_4124_b5e0;
    pub const SIT: usize = 0x1_4124_b180;
    pub const GET_UP: usize = 0x1_4124_b320;
    pub const MOUNT: usize = 0x1_4124_b7a0;
    pub const START_BLEEDOUT: usize = 0x1_4124_bad0;
    pub const STOP_BLEEDOUT: usize = 0x1_4124_bb50;
    pub const OPEN_PIP_BOY: usize = 0x1_4124_a8a0;
    pub const CLOSE_PIP_BOY: usize = 0x1_4124_a980;
    pub const PUSH_THIRD_PERSON: usize = 0x1_4124_a3d0;
    pub const LEAVE_THIRD_PERSON: usize = 0x1_4124_a440;
    pub const FREE: usize = 0x1_4124_ae60;
    pub const LEAD: usize = 0x1_4124_d550;
    pub const LEAD_ARMS: usize = 0x1_4124_d5a0;
    pub const SIGHTS: usize = 0x1_4124_b030;
    pub const DISMOUNT: usize = 0x1_4124_b860;
    pub const STOP_ANIMATION: usize = 0x1_4124_beb0;
    pub const HOLD: usize = 0x1_4124_d4f0;
    pub const LEVEL: usize = 0x1_4124_d5c0;
}

impl Both<'_> {
    fn show_third_person(&mut self) {
        self.both(change::TO_THIRD, [0; 2], |ours, settings, around| ours.show_third_person(settings, around, false));
    }

    /// Shakes both, as far away from the camera as the blow says.
    fn shake(&mut self, blow: Blow) {
        self.ours.shake(&self.settings.shake, blow);
        let [root, child] = [(); 2].map(|()| kept(Memory::new()));
        root.set(0x128, ptr::from_ref(Box::leak(Box::new(child.address()))).addr());
        root.set(0x132, 1u16);
        // SAFETY: the signature of `ShakeCamera`, which looks for the camera in the first child of the world's root.
        unsafe {
            *self.game.global(place::WORLD_ROOT) = root.address();
            let shake: unsafe extern "win64" fn(f32, &Vec3, f32, f32) = self.game.function(0x1_4082_dbe0);
            shake(blow.strength, &(Vec3::X * blow.distance), blow.seconds, blow.reach);
        }
    }

    fn show_first_person(&mut self) {
        self.both(change::TO_FIRST, [0; 2], Camera::show_first_person);
    }
}

impl Walk {
    /// Puts some walls around the player, and somebody near them.
    fn build(&mut self, now: &mut Now) {
        let middle = now.people[0].position + Vec3::Z * 100.0;
        let count = self.random.below(4) as usize;
        now.world.planes = (0..count)
            .map(|_| {
                let normal = (self.vector(1.0) + Vec3::X * 0.01).normalize();
                (normal, middle.dot(normal) - self.random.between(20.0, 200.0))
            })
            .collect();
        now.world.stranger = middle + self.vector(150.0);
    }

    /// Lets the player do other things now and then.
    fn act(&mut self, now: &mut Now) {
        if self.chance(3) {
            now.is_toggle_held = !now.is_toggle_held;
        }
        if self.chance(3) {
            now.is_aiming = !now.is_aiming;
        }
        if self.chance(1) {
            now.is_vats_on = !now.is_vats_on;
            now.player_time = if now.is_vats_on { 0.3 } else { 1.0 };
        }
        if self.chance(2) {
            now.can_change_view = !now.can_change_view;
        }
        if self.chance(2) {
            now.is_vanity_allowed = !now.is_vanity_allowed;
        }
        let [player, mount] = &mut now.people;
        for person in [player, mount] {
            for flag in [&mut person.is_screen_space, &mut person.is_in_power_armor, &mut person.is_bleeding_out] {
                if self.chance(1) {
                    *flag = !*flag;
                }
            }
            if self.chance(1) {
                person.pivots_to_face_camera = !person.pivots_to_face_camera;
            }
            if self.chance(5) {
                person.slope = self.random.between(-0.3, 0.3);
            }
        }
    }

    /// Moves the bones of somebody who is followed.
    fn animate(&mut self, now: &mut Now) {
        // The bone for the camera looks along another axis.
        let forward = Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2);
        now.head = Some(Transform {
            rotation: forward * self.rotation(0.05),
            translation: Vec3::new(3.0, 5.0, 118.0) + self.vector(2.0),
            scale: 1.0,
        });
        if self.chance(2) {
            now.target = now.target.is_none().then_some(Transform::IDENTITY);
        }
        if let Some(target) = &mut now.target {
            target.translation = Vec3::new(25.0, 2.0, 112.0) + self.vector(1.0);
        }
        now.control = Some(Control { picture: 3, strength: 0.25, width: self.random.between(-5.0, 5.0) });
    }
}

impl Walk {
    /// Moves the arms of somebody who looks around with them. Their camera is about at the height of the eyes.
    fn animate_arms(&mut self, now: &mut Now) {
        if self.chance(3) {
            now.is_aiming = !now.is_aiming;
        }
        if self.chance(2) {
            now.doing.uses_arms = !now.doing.uses_arms;
        }
        if self.chance(2) {
            now.doing.walks_freely = !now.doing.walks_freely;
        }
        if self.chance(1) {
            now.uses_gamepad = !now.uses_gamepad;
        }
        if self.chance(1) {
            now.is_vats_on = !now.is_vats_on;
        }
        if self.chance(2) {
            now.doing.may_look = !now.doing.may_look;
        }
        if self.chance(1) {
            now.sit_state = if now.sit_state == 3 { 0 } else { 3 };
            now.doing.is_seated = now.sit_state == 3;
        }
        let before = now.arms;
        let sights = if self.chance(3) {
            self.chance(70).then(|| Sights {
                zoom: self.chance(60).then(|| self.random.between(1.1, 4.0)),
                seconds: if self.chance(20) { 0.0 } else { self.random.between(0.1, 0.5) },
            })
        } else {
            before.and_then(|arms| arms.sights)
        };
        // What is drawn is a weapon.
        let sights = sights.or((now.drawn != Drawn::Nothing).then_some(Sights { zoom: None, seconds: 0.25 }));
        now.arms = Some(Arms {
            camera: Transform {
                rotation: Mat3::from_euler(
                    EulerRot::ZXY,
                    self.random.between(-3.0, 3.0),
                    self.random.between(-1.2, 1.2),
                    self.random.between(-0.05, 0.05),
                ),
                translation: Vec3::Z * 115.0 + self.vector(3.0),
                scale: 1.0,
            },
            control: self.chance(50).then(|| Control {
                picture: 2,
                strength: 0.5,
                width: self.random.between(-9.0, 9.0),
            }),
            pitch_offset: self.random.between(-60.0, 60.0),
            weapon_offset: sights
                .filter(|_| now.drawn != Drawn::Nothing)
                .map(|sights| if sights.zoom.is_some() { Vec3::new(0.5, -2.0, 1.0) } else { Vec3::ZERO }),
            sights,
        });
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn out_of_ones_own_eyes() {
    compare(100, 300, 1e-4, |both, walk, _| {
        both.now.drawn = Drawn::Gun;
        walk.animate_arms(&mut both.now);
        shake(both, walk);
        both.now.holds_pitch ^= walk.chance(2);
        if walk.chance(3) {
            let is_led = walk.chance(50);
            both.both(change::LEAD, [usize::from(is_led), 0], |ours, _, _| ours.lead_first_person(is_led));
        }
        if walk.chance(3) {
            let is_led = walk.chance(50);
            both.both(change::LEAD_ARMS, [usize::from(is_led), 0], |ours, _, _| ours.lead_arms(is_led));
        }
    });
}

/// Goes from view to view at random, with all that the game does then.
#[test]
#[ignore = "needs the game's executable"]
fn from_one_view_to_another() {
    let mut seen = [0; 13];
    compare(200, 400, 1e-3, |both, walk, frame| {
        if frame % 40 == 0 {
            walk.build(&mut both.now);
        }
        walk.animate(&mut both.now);
        let draws = walk.chance(3);
        if draws {
            both.now.drawn = [Drawn::Nothing, Drawn::Gun, Drawn::Other][walk.random.below(3) as usize];
        }
        walk.animate_arms(&mut both.now);
        if draws {
            let (riding, drawn) = (both.now.riding, both.now.drawn);
            both.both(change::HOLD, [usize::from(drawn != Drawn::Nothing), 0], |ours, settings, _| {
                ours.hold(settings, riding, drawn);
            });
        }
        walk.act(&mut both.now);
        both.now.can_change_view = true;
        both.now.middle = Some(both.now.people[0].position + Vec3::Z * 40.0);
        both.now.free = FreeInput {
            movement: walk.vector(1.0).truncate(),
            rise: walk.random.between(-1.0, 1.0),
            lift: walk.random.integer_between(-1, 1) as i8,
            runs: walk.chance(50),
        };
        shake(both, walk);
        if walk.chance(12) {
            go_elsewhere(both, walk);
        }
        if walk.chance(3) {
            let looking = walk.chance(80).then(|| both.followed().looking());
            both.both(change::LEVEL, [usize::from(looking.is_some()), 0], |ours, _, _| ours.look_level(looking));
        }
        seen[both.ours.view() as usize] += 1;
    });
    // V.A.T.S., dialogues and the way of the original to have iron sights are not among them.
    for view in [0, 1, 3, 5, 6, 7, 8, 9, 11] {
        assert!(seen[view] > 500, "{:?} was seen in {} frames", View::ALL[view], seen[view]);
    }
}

/// Changes the view in one of the ways that fit to what goes on.
fn go_elsewhere(both: &mut Both<'_>, walk: &mut Walk) {
    match (both.ours.view(), walk.random.below(11)) {
        (View::Vanity, _) => both.both(change::STOP_VANITY, [0; 2], Camera::stop_vanity),
        (View::Free, _) => both.both(change::FREE, [0; 2], Camera::toggle_free),
        (View::Menu, choice @ 0..6) => {
            let (number, direction) = [
                (0, Direction::None),
                (1, Direction::Up),
                (2, Direction::Left),
                (3, Direction::Right),
                (4, Direction::Down),
                (5, Direction::Sky),
            ][choice as usize];
            let state = both.state(6);
            both.ours.choose_in_menu(&both.settings, direction);
            // SAFETY: the signature of `TweenMenuCameraState::SetCameraPosition`.
            unsafe { both.game.function::<unsafe extern "win64" fn(*mut Memory, i32)>(0x1_4125_5fc0)(state, number) };
        }
        (View::Menu, _) => {
            both.ours.close_menu();
            // SAFETY: the signature of `TweenMenuCameraState::ZoomInAndCloseCamera`.
            unsafe { both.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4125_60f0)(both.state(6)) };
        }
        (View::Bleedout, choice) => {
            let at_once = choice < 3;
            both.both(change::STOP_BLEEDOUT, [usize::from(at_once), 0], |ours, settings, around| {
                ours.stop_bleedout(settings, around, at_once);
            });
        }
        (View::Transition, _) => {}
        (View::Animated, _) => both.both(change::STOP_ANIMATION, [0; 2], Camera::stop_animation),
        (View::Mounted, 0..3) => {
            both.now.is_knocked_down = walk.chance(30);
            both.both(change::DISMOUNT, [0; 2], Camera::dismount);
            both.now.is_knocked_down = false;
            both.now.riding = None;
        }
        (View::Seated, 0..5) => get_up(both, walk.chance(20)),
        (_, 0) => both.show_third_person(),
        (_, 1) => both.show_first_person(),
        (_, 2) if both.ours.allows_vanity() => both.both(change::START_VANITY, [0; 2], Camera::start_vanity),
        (_, 3) => both.both(change::OPEN_MENU, [0; 2], Camera::open_menu),
        (_, 4) => both.both(change::FREE, [0; 2], Camera::toggle_free),
        (_, 5) => both.both(change::START_BLEEDOUT, [0; 2], Camera::start_bleedout),
        (_, 6) if both.now.riding.is_none() => {
            let seats =
                [Seat::Chair, Seat::ThirdPerson, Seat::FirstPerson { is_used: walk.chance(50) }, Seat::Workbench];
            let seat = seats[walk.random.below(4) as usize];
            both.now.seat = Some(seat);
            let furniture = both.people[FURNITURE as usize].address();
            both.both(change::SIT, [furniture, 0], |ours, settings, around| ours.sit_down(settings, around, seat));
            let is_there = walk.chance(50);
            both.now.people.iter_mut().for_each(|person| person.is_in_furniture = true);
            (both.now.sit_state, both.now.doing.is_seated) = if is_there { (3, true) } else { (1, false) };
        }
        (_, 7) => start_animation(both, walk.chance(60)),
        (_, 8) => get_up(both, false),
        (_, 9) if both.now.riding.is_none() => {
            if walk.chance(50) {
                let insists = walk.chance(50);
                both.both(change::OPEN_PIP_BOY, [usize::from(insists), 0], |ours, settings, around| {
                    ours.open_pip_boy(settings, around, insists);
                });
            } else {
                both.both(change::CLOSE_PIP_BOY, [0; 2], Camera::close_pip_boy);
            }
        }
        (view, 10) if both.now.riding.is_none() => {
            if view == View::ThirdPerson && walk.chance(50) {
                both.both(change::LEAVE_THIRD_PERSON, [0; 2], Camera::leave_third_person);
            } else {
                both.both(change::PUSH_THIRD_PERSON, [0; 2], |ours, settings, around| {
                    ours.push(settings, around, View::ThirdPerson);
                });
            }
        }
        _ => {}
    }
}

fn get_up(both: &mut Both<'_>, goes_on: bool) {
    let seat = both.now.seat.filter(|_| both.followed().is_in_furniture && both.now.sit_state != 0);
    both.both(change::GET_UP, [usize::from(goes_on), 0], |ours, settings, around| {
        ours.get_up(settings, around, seat, goes_on);
    });
    both.now.seat = None;
    both.now.people.iter_mut().for_each(|person| person.is_in_furniture = false);
    (both.now.sit_state, both.now.doing.is_seated) = (0, false);
}

/// An animation begins to move the camera, alone or not.
fn start_animation(both: &mut Both<'_>, alone: bool) {
    both.now.bone = Some(Transform { translation: Vec3::new(2.0, 30.0, 90.0), ..Transform::IDENTITY });
    both.show();
    both.with_ours(|ours, settings, around| ours.start_animation(settings, around, alone));
    let bone = both.nodes[BONE].address();
    // The game looks for the bone by its name, and the stand-in knows only one.
    let before = stage(|stage| std::mem::replace(&mut stage.target, bone));
    let name = 0usize;
    // SAFETY: the signature of `PlayerCamera::StartAnimatedMode`. Nothing looks into the name.
    unsafe {
        let start: unsafe extern "win64" fn(*mut Memory, &usize, bool) = both.game.function(0x1_4124_bc70);
        start(&raw mut *both.theirs, &name, !alone);
    }
    stage(|stage| stage.target = before);
}

/// Rides from view to view.
#[test]
#[ignore = "needs the game's executable"]
fn on_a_mount() {
    let mut is_steered = true;
    let mut seen = 0;
    compare(100, 400, 1e-3, |both, walk, frame| {
        if frame % 60 == 0 {
            walk.build(&mut both.now);
        }
        walk.animate(&mut both.now);
        walk.act(&mut both.now);
        shake(both, walk);
        is_steered ^= walk.chance(3);
        if let Some(mount) = &mut both.now.riding {
            // One that stands still does not go anywhere.
            mount.is_steered = is_steered && both.now.people[1].desired_speed != 0.0;
            mount.heading = both.now.people[1].heading;
        }
        both.now.middle = Some(both.now.people[1].position + Vec3::Z * 40.0);
        both.now.can_change_view = true;
        if both.now.riding.is_some() && walk.chance(5) {
            go_elsewhere(both, walk);
        }
        if both.ours.view() == View::Mounted {
            seen += 1;
            if walk.chance(5) {
                let button = Button { is_down: walk.chance(50), held: walk.random.between(0.0, 0.6) };
                buttons::press(both, if walk.chance(70) { Press::Toggle(button) } else { Press::ZoomOut });
            }
        }
        if frame % 100 == 20 && both.now.riding.is_none() {
            both.now.riding = Some(Mount {
                heading: both.now.people[1].heading,
                is_steered: false,
                camera: Some(Vec3::new(10.0, -200.0, 30.0)),
            });
            both.show();
            let mount = both.people[MOUNT as usize].address();
            both.both(change::MOUNT, [ptr::from_ref(&mount).addr(), 0], Camera::mount);
        } else if frame % 100 == 90 && both.ours.view() == View::Mounted {
            both.both(change::DISMOUNT, [0; 2], Camera::dismount);
            both.now.riding = None;
        }
    });
    assert!(seen > 5000, "{seen} frames on a mount");
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind() {
    compare(40, 300, 1e-4, |both, _, frame| {
        if frame == 3 {
            both.show_third_person();
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind_with_all_that_one_does() {
    compare(60, 300, 1e-4, |both, walk, frame| {
        if frame == 3 {
            both.show_third_person();
        }
        walk.act(&mut both.now);
    });
}

/// Shakes the camera now and then.
fn shake(both: &mut Both<'_>, walk: &mut Walk) {
    if walk.chance(3) {
        both.shake(Blow {
            strength: walk.random.between(-0.2, 3.0),
            distance: walk.random.between(0.0, 6000.0),
            seconds: if walk.chance(50) { 0.0 } else { walk.random.between(0.1, 2.0) },
            reach: if walk.chance(50) { 1.0 } else { walk.random.between(0.5, 2.0) },
        });
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind_between_walls() {
    compare(60, 300, 1e-4, |both, walk, frame| {
        if frame == 3 {
            both.show_third_person();
        }
        if frame % 40 == 0 {
            walk.build(&mut both.now);
        }
        if frame > 150 {
            walk.act(&mut both.now);
            shake(both, walk);
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind_by_bones() {
    // The game measures how much of the way is free only from west to east. If the camera looks almost exactly north,
    // rounding is a large part of this, and shows for one frame.
    compare(100, 300, 1e-3, |both, walk, frame| {
        if frame == 3 {
            both.show_third_person();
        }
        if frame % 40 == 0 {
            walk.build(&mut both.now);
        }
        walk.animate(&mut both.now);
        if frame > 100 {
            walk.act(&mut both.now);
            shake(both, walk);
        }
    });
}
