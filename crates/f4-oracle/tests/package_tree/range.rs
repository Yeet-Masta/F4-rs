//! `f4_ai`'s ranging against the game's.
//!
//! The game's functions get actors that only have the few fields that they read. What these functions ask others is
//! answered from [`SCENE`].

use std::{cell::RefCell, collections::BTreeMap, ffi::c_void};

use f4_ai::packages::{
    range::{
        Habits, Inputs, Patience,
        course::{self, Action, Course, Pastime},
        formations::{Formations, Place},
        speed::{Chase, Gaits, Pace, Sight},
        waypoints::{self, Choice, Known},
    },
    rules::flags::Speed,
};
use f4_core::random::Random;
use f4_forms::{FormId, navmesh::Waypoint};
use f4_oracle::{game::Game, records::GameForm};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer};
use f4_world::{ActorKey, Reference, References};
use glam::{Vec2, Vec3};

use super::{function, made_up_world, room, write};

/// What the game is told, and what it did.
#[derive(Default)]
struct Scene {
    /// Actors by their handles.
    actors: BTreeMap<u32, usize>,
    /// Entry of a formation.
    place: usize,
    is_idle: bool,
    is_player_talking: bool,
    is_arrived: bool,
    is_on_mesh: bool,
    has_path_failed: bool,
    /// The request for a path that the actor is on.
    request: usize,
    forward: Vec3,
    direction: Vec3,
    velocity: Vec3,
    right: Vec2,
    eyes: [f32; 2],
    meshes: Vec<usize>,
    /// What the last answers about the surroundings follow from.
    seed: u32,
    did: Vec<Did>,
}

/// Something that the game did, or that somebody is to do here.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Did {
    /// Looked for a way to this place.
    Go(Vec3),
    /// Went to the chosen waypoint, until it was so near.
    GoToWaypoint(f32),
    Turn,
    Stop,
    LookAtLeader,
    PlayIdles(bool),
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::default();
}

fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(action)
}

fn did(what: Did) {
    scene(|scene| scene.did.push(what));
}

/// How often somebody was told to stop since the last time.
pub(crate) fn take_stops() -> u32 {
    scene(|scene| scene.did.drain(..).filter(|&did| did == Did::Stop).count()) as u32
}

/// Where the clock of the AI is, the time that the game runs in milliseconds, and how long a frame takes.
const AI_CLOCK: usize = 0x1_45ac_7a08;
const GAME_CLOCK: usize = 0x1_45b5_b6d8;
const FRAME: usize = 0x1_45b5_b6d0;
/// The pointers to the player, which several functions compare with.
const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];

/// Where an actor has its place, its cell, its type, its number, whether it is on the screen, and what moves it.
const POSITION: usize = 0xd0;
const CELL: usize = 0xb8;
const TYPE: usize = 0x1a;
const NUMBER: usize = 0x14;
const IS_ON_SCREEN: usize = 0x484;
const MOVEMENT: usize = 0x128;
/// Where the game counts who holds on to it.
const HOLDERS: usize = 0x28;

/// Makes an `Actor` with a handle.
fn new_actor(handle: u32) -> usize {
    const ACTOR: u8 = 0x41;
    let (actor, class, movement, process) = (room(0x92), room(0x100), room(0x20), room(0x20));
    // SAFETY: all of this is in the new objects, and these are the signatures of the functions in the tables.
    unsafe {
        for (place, method) in [
            (0x488, race_of as *const c_void),
            (0x560, velocity_of as *const c_void),
            (0x6e8, eyes_of as *const c_void),
        ] {
            write(class, place, function(method));
        }
        for (place, method) in [(0x10, place_of as *const c_void), (0x28, speed_of as *const c_void)] {
            write(movement, place, function(method));
        }
        write(actor, 0, class);
        write(actor, MOVEMENT, movement);
        write(actor, super::PROCESS, process);
        write(actor, TYPE, ACTOR);
        write(actor, NUMBER, handle);
        write(actor, HOLDERS, 0x100_u32);
    }
    actor
}

/// Where the tests keep the speed of an actor, in what the game does not read.
const SPEED: usize = 0x470;

fn set_actor(actor: usize, position: Vec3, speed: f32) {
    // SAFETY: the actor is one of `new_actor`.
    unsafe {
        write(actor, POSITION, position.to_array());
        write(actor, SPEED, speed);
    }
}

fn position_of(address: usize) -> Vec3 {
    // SAFETY: the callers have such a position there.
    Vec3::from_array(unsafe { GameForm { address }.get(0) })
}

/// Stands for `GetSmartPointer`, which finds what a handle means.
pub(crate) unsafe extern "win64" fn find_actor(handle: *const u32, found: *mut usize) {
    // SAFETY: the game passes a handle and room for a pointer, and the actor is one of `new_actor`.
    unsafe {
        let actor = scene(|scene| scene.actors.get(&*handle).copied().unwrap_or(0));
        if actor != 0 {
            write(actor, HOLDERS, 0x100_u32);
        }
        *found = actor;
    }
}

unsafe extern "win64" fn place_of(movement: usize, place: usize) {
    // SAFETY: the game passes that part of an actor, and room for a place, which begins with the position.
    unsafe { write(place, 0, position_of(movement - MOVEMENT + POSITION).to_array()) };
}

unsafe extern "win64" fn speed_of(movement: usize) -> f32 {
    // SAFETY: the game passes that part of an actor.
    unsafe { GameForm { address: movement - MOVEMENT }.get(SPEED) }
}

/// Stands for `BGSSaveGameBuffer::SaveFormID`. The numbers of actors are small, so they belong to the first plugin.
unsafe extern "win64" fn save_form(buffer: usize, form: usize, _: u32) {
    // SAFETY: the game passes an actor, and a buffer with enough room, which has its data and the position there.
    unsafe {
        let code = if form == 0 { [0; 3] } else { [0x40, 0, GameForm { address: form }.get::<u32>(NUMBER) as u8] };
        let buffer = GameForm { address: buffer };
        let position: u32 = buffer.get(0x14);
        write(buffer.get(8), position as usize, code);
        write(buffer.address, 0x14, position + 3);
    }
}

/// Stands for `IMovementState::NormalizeSpeed`.
unsafe extern "win64" fn same_speed(_: usize, speed: f32) -> f32 {
    speed
}

unsafe extern "win64" fn velocity_of(_: usize, velocity: *mut [f32; 3]) {
    // SAFETY: the game passes room for it.
    unsafe { velocity.write(scene(|scene| scene.velocity.to_array())) };
}

unsafe extern "win64" fn eyes_of(actor: usize) -> f32 {
    // SAFETY: the game passes an actor of `new_actor`.
    let handle: u32 = unsafe { GameForm { address: actor }.get(NUMBER) };
    scene(|scene| scene.eyes[handle as usize - 1])
}

unsafe extern "win64" fn race_of(_: usize) -> usize {
    thread_local!(static RACE: usize = room(0x200));
    RACE.with(|&race| race)
}

unsafe extern "win64" fn position_on_actor(actor: usize) -> usize {
    actor + POSITION
}

unsafe extern "win64" fn is_idle(_: usize) -> bool {
    scene(|scene| scene.is_idle)
}

unsafe extern "win64" fn is_player_talking() -> bool {
    scene(|scene| scene.is_player_talking)
}

unsafe extern "win64" fn is_arrived(_: usize) -> bool {
    scene(|scene| scene.is_arrived)
}

unsafe extern "win64" fn has_path_failed(_: usize) -> bool {
    scene(|scene| scene.has_path_failed)
}

unsafe extern "win64" fn no(_: usize) -> bool {
    false
}

unsafe extern "win64" fn yes(_: usize) -> bool {
    true
}

unsafe extern "win64" fn zero(_: usize) -> f32 {
    0.0
}

unsafe extern "win64" fn nothing(_: usize) {}

unsafe extern "win64" fn current_request(_: usize, found: *mut usize) {
    // SAFETY: the game passes room for a pointer.
    unsafe { *found = scene(|scene| scene.request) };
}

/// Stands for `IMovementState::GetCCRotation`. The second row is the direction forward.
unsafe extern "win64" fn rotation(_: usize, rotation: usize) {
    // SAFETY: the game passes room for three rows of four numbers.
    unsafe { write(rotation, 0x10, scene(|scene| scene.forward.to_array())) };
}

/// Stands for `IMovementState::GetTransform`. The first row is the direction to the right.
unsafe extern "win64" fn transform(_: usize, transform: usize) {
    // SAFETY: the game passes room for it.
    unsafe { write(transform, 0, scene(|scene| [scene.right.x, scene.right.y, 0.0])) };
}

unsafe extern "win64" fn direction(_: usize, direction: *mut [f32; 3], _: bool) {
    // SAFETY: the game passes room for it.
    unsafe { direction.write(scene(|scene| scene.direction.to_array())) };
}

/// Stands for the constructor of `BSPathingLocation` from a position and another place.
unsafe extern "win64" fn new_place(place: usize, position: usize, _: usize) -> usize {
    // SAFETY: the game passes room for a place, and a position.
    unsafe { write(place, 0, position_of(position).to_array()) };
    place
}

/// Stands for `BSPathingLocation::ResolveNavMeshInfo`.
unsafe extern "win64" fn find_triangle(place: usize) {
    let triangle = if scene(|scene| scene.is_on_mesh) { 0 } else { u16::MAX };
    // SAFETY: a place has its triangle there.
    unsafe { write(place, 0x28, triangle) };
}

unsafe extern "win64" fn copy_place(to: usize, from: usize) -> usize {
    // SAFETY: the game passes two places.
    unsafe { write(to, 0, GameForm { address: from }.get::<[u64; 6]>(0)) };
    to
}

unsafe extern "win64" fn new_request(request: usize) -> usize {
    // SAFETY: the game passes room of this size.
    unsafe { write(request, 0, [0_u64; 0x28]) };
    request
}

unsafe extern "win64" fn set_pointer(to: *mut usize, pointer: usize) -> *mut usize {
    // SAFETY: the game passes the place of a pointer.
    unsafe { *to = pointer };
    to
}

/// Stands for `Actor::BuildRequestForAnalysisOnly`.
unsafe extern "win64" fn look_for_way(_: usize, _: usize, place: usize) {
    did(Did::Go(position_of(place)));
}

/// Stands for `Actor::BuildRequest`.
unsafe extern "win64" fn go_to_waypoint(_: usize, _: usize, _: usize, near_enough: f32) {
    did(Did::GoToWaypoint(near_enough));
}

unsafe extern "win64" fn turn(_: usize) {
    did(Did::Turn);
}

unsafe extern "win64" fn stop(_: usize, _: f32) {
    did(Did::Stop);
}

unsafe extern "win64" fn look_at(_: usize) {
    did(Did::LookAtLeader);
}

unsafe extern "win64" fn play_idles(_: usize, plays: bool) {
    did(Did::PlayIdles(plays));
}

/// A number below `count` that follows from a position.
fn chance(seed: u32, position: Vec3, count: u32) -> u32 {
    let bits = position.to_array().map(f32::to_bits);
    let mixed = bits.iter().fold(seed, |mixed, bits| (mixed ^ bits).wrapping_mul(0x9e37_79b1).rotate_left(13));
    (mixed >> 7) % count
}

fn is_way_clear(seed: u32, to: Vec3) -> bool {
    chance(seed, to, 4) != 0
}

/// Whether nothing is between two positions. Both count, so the heights of eyes have to be right.
fn is_view_clear(seed: u32, from: Vec3, to: Vec3) -> bool {
    chance(seed ^ chance(seed, from, 1 << 20), to, 2) != 0
}

fn is_on_screen(seed: u32, position: Vec3) -> bool {
    chance(!seed, position, 2) != 0
}

unsafe extern "win64" fn can_go_straight(_: usize, to: usize) -> bool {
    is_way_clear(scene(|scene| scene.seed), position_of(to))
}

unsafe extern "win64" fn can_see(from: usize, to: usize, _: usize) -> bool {
    is_view_clear(scene(|scene| scene.seed), position_of(from), position_of(to))
}

unsafe extern "win64" fn is_in_frustum(ball: usize, _: usize) -> bool {
    is_on_screen(scene(|scene| scene.seed), position_of(ball))
}

unsafe extern "win64" fn same_pointer(_: usize, pointer: usize) -> usize {
    pointer
}

/// Stands for `GetLoadedNavmeshes`, which adds them to a `BSTObjectArena` of pointers, in pages of 32.
unsafe extern "win64" fn loaded_meshes(_: usize, arena: usize) {
    let meshes = scene(|scene| scene.meshes.clone());
    assert!(meshes.len() < 32);
    let page = room(33);
    // SAFETY: the page has room for all, and the arena has its pages and the ends of its list at these places.
    unsafe {
        for (place, mesh) in meshes.iter().enumerate() {
            write(page, place * 8, *mesh);
        }
        for (place, pointer) in [(0x8, page), (0x18, page), (0x28, page + meshes.len() * 8), (0x30, page)] {
            write(arena, place, pointer);
        }
    }
}

/// Makes the game answer from [`SCENE`]. None of the other tests here calls these functions.
pub(crate) fn prepare(game: &mut Game) {
    /// The pointer to what knows all meshes, and the one to the camera's owner.
    const MESHES: usize = 0x1_458c_d038;
    const ROOT: usize = 0x1_45aa_4358;
    let replaced: [(usize, *const c_void); 38] = [
        (0x1_40d0_9aa0, save_form as _),
        (0x1_40d7_04e0, position_on_actor as _),
        (0x1_424c_bbc0, same_speed as _),
        (0x1_4001_8b60, is_idle as _),
        (0x1_4001_b8e0, is_player_talking as _),
        (0x1_40da_f7c0, is_arrived as _),
        (0x1_40da_f860, has_path_failed as _),
        (0x1_403e_b220, yes as _),
        (0x1_40da_f800, no as _),
        (0x1_40da_f820, no as _),
        (0x1_4002_4370, no as _),
        (0x1_409c_c980, no as _),
        (0x1_4248_9a60, no as _),
        (0x1_40e2_3070, no as _),
        (0x1_4249_ca00, yes as _),
        (0x1_424a_4ab0, yes as _),
        (0x1_40da_e8e0, current_request as _),
        (0x1_424c_b650, rotation as _),
        (0x1_424c_b5f0, transform as _),
        (0x1_424c_b200, direction as _),
        (0x1_4248_9110, new_place as _),
        (0x1_4248_9a90, find_triangle as _),
        (0x1_4248_91f0, copy_place as _),
        (0x1_4248_91c0, nothing as _),
        (0x1_4077_b570, new_request as _),
        (0x1_4000_d790, set_pointer as _),
        (0x1_4002_0560, set_pointer as _),
        (0x1_40da_f390, look_for_way as _),
        (0x1_40da_ef70, go_to_waypoint as _),
        (0x1_40da_e940, turn as _),
        (0x1_40da_eda0, stop as _),
        (0x1_40e4_53e0, look_at as _),
        (0x1_40e3_5d50, play_idles as _),
        (0x1_4001_b620, can_go_straight as _),
        (0x1_4001_b430, can_see as _),
        (0x1_401c_f540, is_in_frustum as _),
        (0x1_40d9_61b0, same_pointer as _),
        (0x1_4001_fe60, nothing as _),
    ];
    for (address, function) in replaced {
        // SAFETY: the functions here have the signatures of those that they replace, or ignore the rest of them.
        unsafe { game.replace(address, function) };
    }
    for address in [0x1_40e3_b410, 0x1_4001_78d0, 0x1_40da_e310] {
        // SAFETY: as above. What they do does not matter here: the timer of idle animations, the speed and the request.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
    for address in [0x1_40d8_7570, 0x1_40d8_75a0, 0x1_40d8_75d0] {
        // SAFETY: as above.
        unsafe { game.replace(address, zero as *const c_void) };
    }
    let (meshes, class) = (room(1), room(6));
    // SAFETY: the game has these pointers there, and the class has room for the function.
    unsafe {
        write(class, 5 * 8, function(loaded_meshes as *const c_void));
        write(meshes, 0, class);
        *game.global::<usize>(MESHES) = meshes;
        *game.global::<usize>(ROOT) = room(0x40);
    }
}

fn set_player(game: &Game, actor: usize) {
    for address in PLAYERS {
        // SAFETY: the game has pointers to the player there.
        unsafe { *game.global::<usize>(address) = actor };
    }
}

fn set_clock(game: &Game, now: f32) {
    // SAFETY: the game has the clock there.
    unsafe { *game.global::<f32>(AI_CLOCK) = now };
}

/// Any place up to so far away.
fn somewhere(random: &mut Random, distance: f32) -> Vec3 {
    Vec3::from_array([1.0, 1.0, 0.1].map(|share| random.between(-distance, distance) * share))
}

fn keys(count: usize) -> Vec<ActorKey> {
    let mut references = References::default();
    (0..count)
        .map(|number| {
            let reference = references.add(Reference::actor(FormId(number as u32 + 1))).unwrap();
            references.actor(reference).unwrap()
        })
        .collect()
}

/// The entries of followers and of leaders in a save, sorted by their bytes.
fn entries(data: &[u8]) -> [Vec<Vec<u8>>; 2] {
    /// A form, when it ends, a group and three numbers.
    const FOLLOWER: usize = 3 + 4 + 4 + 3 * 4;
    /// A form and when it ends. Then come the followers, which are forms.
    const LEADER: usize = 3 + 4;
    // There are few of everything here, so numbers of them have one byte, and the lowest bits are 0.
    let mut rest = data;
    let mut take = |count: usize| rest.split_off(..count).unwrap().to_vec();
    let mut followers: Vec<_> = (0..take(1)[0] >> 2).map(|_| take(FOLLOWER)).collect();
    let mut leaders: Vec<_> = (0..take(1)[0] >> 2)
        .map(|_| {
            let mut leader = take(LEADER + 1);
            let count = usize::from(leader[LEADER] >> 2);
            leader.extend(take(count * 3));
            leader
        })
        .collect();
    assert!(rest.is_empty());
    followers.sort_unstable();
    leaders.sort_unstable();
    [followers, leaders]
}

/// Compares what both write into a save, and what ours makes of the game's. All actors have to be there.
fn same_formations_in_saves(game: &Game, theirs: usize, ours: &Formations, now: f32, keys: &[ActorKey]) {
    const SAVE: usize = 0x1_4001_a710;
    let handle_of = |key: ActorKey| keys.iter().position(|&other| other == key).unwrap() as u32 + 1;
    let key = |handle: u32| keys[handle as usize - 1];
    // The game's table has another order, so single entries are compared.
    let bytes = vec![0_u8; 0x1000];
    let buffer = GameForm { address: room(0x20) };
    // SAFETY: the signature is that of the original. The buffer has its data, how much there may be, and the position
    // at these places.
    let theirs = unsafe {
        write(buffer.address, 8, bytes.as_ptr().expose_provenance());
        write(buffer.address, 0x10, bytes.len() as u32);
        game.function::<unsafe extern "win64" fn(usize, usize)>(SAVE)(theirs, buffer.address);
        std::slice::from_raw_parts(buffer.get::<*const u8>(8), buffer.get::<u32>(0x14) as usize).to_vec()
    };
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    let write = |formations: &Formations, writer: &mut Writer<'_>| {
        PartContents::Formations(formations.saved(now, |key| FormId(handle_of(key)))).write(writer);
    };
    write(ours, &mut writer);
    let our_bytes = writer.finish();
    assert_eq!(our_bytes.len(), theirs.len());
    assert_eq!(entries(&our_bytes), entries(&theirs));
    // What the game wrote means the same here.
    let saved = PartContents::read(Part::Formations, Reader::new(&theirs, &numbers, 68)).unwrap();
    let PartContents::Formations(saved) = saved else { panic!("another part") };
    let read = Formations::load(now, |form| Some(key(form.0)), &saved);
    for &key in keys {
        assert_eq!(read.place(key), ours.place(key));
    }
    let mut writer = Writer::new(&mut numbers);
    write(&read, &mut writer);
    assert_eq!(entries(&writer.finish()), entries(&theirs));
}

/// Groups of followers come and go, and everybody has the same place in both.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn followers_have_the_same_places() {
    const NEW: usize = 0x1_40d4_5360;
    const INSTANCE: usize = 0x1_458c_eb20;
    const FOLLOW: usize = 0x1_4001_a3b0;
    const LEAVE: usize = 0x1_4001_a5d0;
    const UPDATE: usize = 0x1_4001_9f20;
    const FIND: usize = 0x1_4001_a300;
    const FOLLOWERS: u32 = 8;
    type Follow = unsafe extern "win64" fn(usize, *const u32, *const u32, i32, f32);

    let game = made_up_world();
    let keys = keys(FOLLOWERS as usize + 3);
    let key = |handle: u32| keys[handle as usize - 1];
    let handle_of = |key: ActorKey| keys.iter().position(|&other| other == key).unwrap() as u32 + 1;
    let actors: BTreeMap<u32, usize> = (1..=keys.len() as u32).map(|handle| (handle, new_actor(handle))).collect();
    let (mut shared_rows, mut most, mut left) = (0, 0, 0);
    for seed in 1..300 {
        let mut random = Random::new(seed);
        let theirs = room(0x20);
        // SAFETY: the signature is that of the original, and there is enough room. The game has a pointer to it there.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize) -> usize>(NEW)(theirs);
            *game.global::<usize>(INSTANCE) = theirs;
        }
        let mut ours = Formations::default();
        let mut now = random.between(0.0, 1000.0);
        scene(|scene| scene.actors.clone_from(&actors));
        let leaders = 1 + random.below(3);
        for _ in 0..60 {
            now += random.between(0.0, 0.8);
            set_clock(&game, now);
            for &actor in actors.values() {
                set_actor(actor, somewhere(&mut random, 500.0), 0.0);
            }
            let follower = 1 + random.below(FOLLOWERS);
            match random.below(12) {
                0 => {
                    // SAFETY: the signature is that of the original.
                    unsafe { game.function::<unsafe extern "win64" fn(usize, *const u32)>(LEAVE)(theirs, &follower) };
                    ours.leave(key(follower));
                }
                1 => {
                    // Somebody is not in the world for a while.
                    scene(|scene| match scene.actors.remove(&follower) {
                        Some(_) => {}
                        None => drop(scene.actors.insert(follower, actors[&follower])),
                    });
                }
                2..5 => {
                    // SAFETY: the signature is that of the original.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(UPDATE)(theirs) };
                    ours.update(now, |key| scene(|scene| scene.actors.contains_key(&handle_of(key))));
                }
                _ => {
                    // Everybody has the same leader all the time. Otherwise it would matter in which order the game's
                    // table has them.
                    let leader = FOLLOWERS + 1 + follower % leaders;
                    let group = random.below(4) as i32 - 1;
                    let spacing = [50.0, 100.0][random.below(2) as usize];
                    // SAFETY: the signature is that of the original.
                    unsafe { game.function::<Follow>(FOLLOW)(theirs, &follower, &leader, group, spacing) };
                    let is_there = |key| scene(|scene| scene.actors.contains_key(&handle_of(key)));
                    ours.follow(key(follower), key(leader), group, spacing, now, is_there);
                }
            }
            let mut rows = BTreeMap::<u32, usize>::new();
            for follower in 1..=FOLLOWERS {
                // SAFETY: the signature is that of the original. What it finds has the place there.
                let their_place = unsafe {
                    let find = game.function::<unsafe extern "win64" fn(usize, *const u32) -> usize>(FIND);
                    let found = GameForm { address: find(theirs, &follower) };
                    (found.address != 0).then(|| Place { behind: found.get(0xc), side: found.get(0x10) })
                };
                let their_place = their_place.filter(|&place| place != Place::ALONE);
                assert_eq!(ours.place(key(follower)), their_place, "seed {seed}, follower {follower}");
                if let Some(place) = their_place {
                    shared_rows += usize::from(place.side == -1.0);
                    *rows.entry(follower % leaders).or_default() += 1;
                }
            }
            left += usize::from(rows.is_empty());
            most = most.max(rows.values().copied().max().unwrap_or(0));
        }

        scene(|scene| scene.actors.clone_from(&actors));
        same_formations_in_saves(&game, theirs, &ours, now, &keys);
    }
    println!("{shared_rows} shared rows, up to {most} in a formation, {left} times nobody");
    assert!(shared_rows > 1000 && most > 4 && left > 10);
}

/// How fast somebody has to be, for all kinds of leaders and distances.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_keep_up_at_the_same_speed() {
    const SPEED_OF: usize = 0x1_4001_b110;
    const FIND_PLACE: usize = 0x1_4001_a300;
    const SNEAKS: u32 = 0x800;
    type SpeedOf = unsafe extern "win64" fn(usize, usize, f32, f32, bool) -> f32;
    unsafe extern "win64" fn place(_: usize, _: usize) -> usize {
        scene(|scene| scene.place)
    }

    let mut game = made_up_world();
    let (follower, leader, place_entry) = (new_actor(1), new_actor(2), room(3));
    let compare = |game: &Game| {
        let mut random = Random::new(7);
        for case in 0..200_000 {
            let places = [Place::ALONE, Place { behind: 0.0, side: -1.0 }, Place { behind: 50.0, side: 1.0 }];
            let place = [None, Some(places[0]), Some(places[1]), Some(places[2])][random.below(4) as usize];
            let chase = Chase {
                speed: [0.0, random.between(0.0, 3.0)][random.below(2) as usize],
                leader_speed: [0.0, random.between(0.0, 3.0)][random.below(2) as usize],
                distance: [128.0, 256.0, 448.0, 512.0, random.between(0.0, 1500.0)][random.below(5) as usize],
                is_in_formation: place.is_some_and(|place| place != Place::ALONE),
                sight: [Sight::Irrelevant, Sight::OnScreen, Sight::Appears, Sight::OffScreen][random.below(4) as usize],
            };
            let (sneaks, seconds) = (random.below(2) == 0, random.between(0.0, 0.2));
            set_actor(follower, Vec3::ZERO, chase.speed);
            set_actor(leader, Vec3::ZERO, chase.leader_speed);
            set_player(game, if chase.sight == Sight::Irrelevant { 0 } else { leader });
            scene(|scene| scene.place = if place.is_some() { place_entry } else { 0 });
            // SAFETY: the actors and the entry have these places, and the signature is that of the original.
            let theirs = unsafe {
                let Place { behind, side } = place.unwrap_or(Place::ALONE);
                write(place_entry, 0xc, [behind, side]);
                write(leader, 0x134, if sneaks { SNEAKS } else { 0 });
                write(follower, IS_ON_SCREEN, u8::from(matches!(chase.sight, Sight::OnScreen | Sight::Appears)));
                let was_on_screen = chase.sight != Sight::Appears;
                game.function::<SpeedOf>(SPEED_OF)(follower, leader, seconds, chase.distance, was_on_screen)
            };
            let pace = if sneaks { Pace::SNEAKING } else { Pace::NORMAL };
            let ours = pace.speed(&chase, seconds);
            assert_eq!(ours.to_bits(), theirs.to_bits(), "case {case}: {ours} and {theirs} for {chase:?}");
        }
    };
    // SAFETY: both find the place of somebody.
    unsafe { game.with_replaced(FIND_PLACE, place as *const c_void, compare) };
}

/// The game's procedure and what it remembers of a person.
struct Range {
    /// A `BGSProcedureRange`.
    procedure: usize,
    /// A `BGSProcedureRangeExecState`.
    state: usize,
    /// A `BGSProcessContext`.
    context: usize,
    follower: usize,
    leader: usize,
}

/// Where the state has its parts.
const WAYPOINT: usize = 0x78;
const REQUEST: usize = 0xa0;
const SPEEDS: usize = 0xa8;
const MODE: usize = 0xc0;
const PASTIME: usize = 0xc4;
const SOLUTION: usize = 0xc8;
const TIMES: usize = 0xd8;
const SPOT: usize = 0xe4;
const IS_RIGHT: usize = 0xf1;
const NEEDS_STRAIGHT_WAY: usize = 0xf2;
const LEADER: usize = 0xf8;
/// The mode in which the game goes to a waypoint.
const TO_WAYPOINT: u32 = 4;

impl Range {
    fn new(game: &Game) -> Self {
        const NEW: usize = 0x1_4001_7bb0;
        let (procedure, state, context, shared) = (room(7), room(0x20), room(3), room(7));
        let (follower, leader) = (new_actor(1), new_actor(2));
        // SAFETY: there is so much room, these are the places of the original's classes, and its signature.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize) -> usize>(NEW)(state);
            write(state, LEADER, leader);
            write(shared, 0, follower);
            write(context, 0, [shared, state]);
            write(procedure, 8, room(15));
            // The inputs are there and not their numbers.
            write(procedure, 0x20, true);
        }
        Self { procedure, state, context, follower, leader }
    }

    fn get<T: Copy>(&self, place: usize) -> T {
        // SAFETY: only for the places above, with their types.
        unsafe { GameForm { address: self.state }.get(place) }
    }

    fn set<T>(&self, place: usize, value: T) {
        // SAFETY: as above.
        unsafe { write(self.state, place, value) };
    }

    fn call<R>(&self, game: &Game, address: usize) -> R {
        // SAFETY: only for the methods of the procedure that take a context and give this.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> R>(address)(self.procedure, self.context) }
    }
}

struct Sights(u32);

impl waypoints::Surroundings for Sights {
    fn is_way_clear(&mut self, to: Vec3) -> bool {
        is_way_clear(self.0, to)
    }

    fn is_view_clear(&mut self, from: Vec3, to: Vec3) -> bool {
        is_view_clear(self.0, from, to)
    }

    fn is_on_screen(&mut self, position: Vec3) -> bool {
        is_on_screen(self.0, position)
    }
}

/// A `BSNavmesh` with these waypoints.
fn new_mesh(waypoints: &[Waypoint]) -> usize {
    const ITEM: usize = 0x14;
    let (mesh, items) = (room(0x48), room(waypoints.len() * ITEM / 8 + 1));
    // SAFETY: there is so much room, and the mesh has its list there.
    unsafe {
        for (place, waypoint) in waypoints.iter().enumerate() {
            write(items, place * ITEM, waypoint.position);
            write(items, place * ITEM + 0xc, waypoint.triangle);
            write(items, place * ITEM + 0x10, waypoint.flags);
        }
        write(mesh, 0x1f0, items);
        write(mesh, 0x200, waypoints.len() as u32);
    }
    mesh
}

/// People go to the same waypoints at the same time, also if there is no way to some.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_choose_the_same_waypoints() {
    const GUIDE: usize = 0x1_4001_5280;

    let game = made_up_world();
    let mut seen = BTreeMap::<&str, u32>::new();
    for seed in 0..400 {
        let scoring = game.settings::<waypoints::Scoring>(if seed < 300 { 0 } else { seed });
        let mut random = Random::new(seed + 1);
        let waypoints: Vec<Vec<Waypoint>> = (0..random.below(4))
            .map(|_| {
                (0..random.below(12))
                    .map(|number| Waypoint {
                        position: somewhere(&mut random, 800.0).to_array(),
                        triangle: number as u16,
                        flags: number,
                    })
                    .collect()
            })
            .collect();
        let theirs = Range::new(&game);
        let mut ours = Known::default();
        scene(|scene| {
            *scene = Scene { meshes: waypoints.iter().map(|mesh| new_mesh(mesh)).collect(), ..Scene::default() };
        });
        let mut milliseconds = u64::from(random.below(100_000));
        let (mut leader, mut follower) = (somewhere(&mut random, 300.0), somewhere(&mut random, 900.0));
        for _ in 0..60 {
            milliseconds += u64::from(random.below(900));
            let now = milliseconds as f32 * 0.001;
            let frame = random.between(0.0, 0.1);
            leader += somewhere(&mut random, 40.0);
            follower += somewhere(&mut random, 40.0);
            let velocity = [Vec3::ZERO, somewhere(&mut random, 1.0), somewhere(&mut random, 300.0)];
            let velocity = velocity[random.below(3) as usize];
            let right = [Vec2::X, somewhere(&mut random, 1.0).truncate()][random.below(2) as usize];
            let eyes = [random.between(50.0, 130.0), random.between(50.0, 130.0)];
            let (has_failed, is_idle) = (random.below(6) == 0, random.below(12) == 0);
            if random.below(20) == 0 {
                theirs.set(REQUEST, 0_usize);
            }
            let request = theirs.get::<usize>(REQUEST);
            let is_on_way = random.below(4) != 0;
            set_actor(theirs.follower, follower, 1.0);
            set_actor(theirs.leader, leader, 1.0);
            scene(|scene| {
                (scene.velocity, scene.right, scene.eyes, scene.seed) = (velocity, right, eyes, seed);
                (scene.is_idle, scene.has_path_failed) = (is_idle, has_failed);
                // The game lets go of it, so it has to count that somebody holds it.
                scene.request = if is_on_way { request } else { room(0x28) };
                if scene.request != 0 {
                    // SAFETY: it has room for that.
                    unsafe { write(scene.request, 8, 100_u32) };
                }
                scene.did.clear();
            });
            // SAFETY: the game has the clock and the length of a frame there.
            unsafe {
                *game.global::<u64>(GAME_CLOCK) = milliseconds;
                *game.global::<f32>(FRAME) = frame;
            }

            let is_at_waypoint = request != 0 && theirs.get::<u32>(MODE) == TO_WAYPOINT;
            let has_failed = request != 0 && is_on_way && has_failed;
            let choice = if is_idle {
                ours.stop();
                Choice::Nowhere
            } else {
                let [leader_eyes, follower_eyes] = [eyes[1], eyes[0]];
                let scene = waypoints::Scene {
                    scoring,
                    leader: waypoints::Leader { position: leader, velocity, eyes: leader_eyes, right },
                    follower: waypoints::Follower {
                        position: follower,
                        eyes: follower_eyes,
                        is_on_way: is_at_waypoint,
                        has_failed,
                    },
                    now,
                    frame,
                };
                ours.choose(&scene, waypoints.iter().flatten(), &mut Sights(seed))
            };
            let is_guided: bool = theirs.call(&game, GUIDE);
            let goes = scene(|scene| scene.did == [Did::GoToWaypoint(scoring.near_enough)]);
            let what = format!("seed {seed} at {now}: {choice:?} {is_at_waypoint} {has_failed}, {scoring:?}");
            assert_eq!(is_guided, choice != Choice::Nowhere, "{what}");
            assert_eq!(goes, matches!(choice, Choice::New(_)), "{what}");
            if let Choice::New(waypoint) = choice {
                assert_eq!(theirs.get::<[f32; 3]>(WAYPOINT), waypoint.position, "{what}");
                assert_eq!(theirs.get::<u32>(WAYPOINT + 0x10), waypoint.flags, "{what}");
                // SAFETY: what is remembered has the speeds there.
                let speed: f32 = unsafe { GameForm { address: theirs.get(SPEEDS) }.get(0x1c) };
                assert_eq!(speed, waypoints::MOST_SPEED);
            }
            let kind = match choice {
                Choice::Nowhere => "nowhere",
                Choice::Same => "the same",
                Choice::New(_) if has_failed => "another one, as there is no way",
                Choice::New(_) => "a new one",
            };
            *seen.entry(kind).or_default() += 1;
        }
    }
    println!("{seen:?}");
    assert!(seen.len() == 4 && seen.values().all(|&count| count > 100), "{seen:?}");
}

/// The inputs of a package, and the same for the game, which gets nothing for those that are missing.
fn made_up_inputs(random: &mut Random, procedure: usize) -> Inputs {
    let mut inputs = Inputs::default();
    // SAFETY: the procedure has the list there.
    let list: usize = unsafe { GameForm { address: procedure }.get(8) };
    // SAFETY: the list has room for 15 pointers, and an input has its value at these places.
    let set = |place: usize, number: Option<u32>, flag: Option<bool>| unsafe {
        let input = room(3);
        write(input, 0x10, number.unwrap_or(0));
        write(input, 8, u8::from(flag == Some(true)) << 1);
        write(list, place * 8, if number.or(flag.map(u32::from)).is_some() { input } else { 0 });
    };
    let mut number = |place: usize, value: &mut f32, most: f32| {
        let is_there = random.below(3) != 0;
        if is_there {
            *value = random.between(0.0, most);
        }
        set(place, is_there.then(|| value.to_bits()), None);
    };
    number(0, &mut inputs.least_ahead, 500.0);
    number(1, &mut inputs.near_enough, 600.0);
    number(2, &mut inputs.most_ahead, 2000.0);
    number(3, &mut inputs.aside, 400.0);
    number(9, &mut inputs.stroll[0], 200.0);
    number(10, &mut inputs.stroll[1], 900.0);
    let returns = [None, Some(true), Some(false)][random.below(3) as usize];
    inputs.returns = returns.unwrap_or(inputs.returns);
    set(12, None, returns);
    // So nobody joins a formation here.
    set(13, Some(u32::MAX), None);
    inputs
}

/// A leader and a follower who walk around by chance.
struct Stroll {
    leader: Vec3,
    follower: Vec3,
    is_player: bool,
    is_idle: bool,
    /// An entry of a formation of the game, and a `TESObjectCELL`.
    place: usize,
    cell: usize,
}

impl Stroll {
    /// Goes on for a frame, tells the game all of it, and gives the same for ours. `spot` is where the follower strolls.
    fn go_on(
        &mut self,
        theirs: &Range,
        spot: Vec3,
        inputs: Inputs,
        habits: Habits,
        now: f32,
        cases: &mut Random,
    ) -> course::Scene {
        self.leader += somewhere(cases, 30.0);
        self.follower += somewhere(cases, 200.0);
        self.is_idle ^= cases.below(12) == 0;
        let angle = cases.angle();
        let forward = Vec3::new(angle.cos(), angle.sin(), cases.between(-0.1, 0.1));
        let direction = [forward, somewhere(cases, 1.0), -forward][cases.below(3) as usize];
        let is_talking = cases.below(8) == 0;
        // A slow player who talks makes them wait, which is another mode of the game.
        let speed = if is_talking { 5.0 } else { cases.between(0.0, 2.5) };
        let place = match cases.below(4) {
            0 => Place { behind: cases.between(0.0, 200.0), side: cases.below(3) as f32 - 1.0 },
            _ => Place::ALONE,
        };
        let is_outdoors = cases.below(3) != 0;
        let (has_arrived, is_on_mesh) = (cases.below(2) == 0, cases.below(5) != 0);
        set_actor(theirs.follower, self.follower, 1.0);
        set_actor(theirs.leader, self.leader, speed);

        // The way from before: none, one that is still looked for, or a real one.
        let way_to = [somewhere(cases, 1000.0), spot, self.leader][cases.below(3) as usize];
        let (has_request, has_solution) = [(false, false), (true, false), (true, true)][cases.below(3) as usize];
        let (request, solution) = (room(0x28), room(0x28));
        let is_on_way = has_request && cases.below(3) != 0;
        // SAFETY: all of these places are in the new objects, and have these types in the original.
        unsafe {
            write(request, 8, 100_u32);
            write(request, 0x58, way_to.to_array());
            write(solution, 0, 100_u32);
            write(solution, 0xa0, 2_u32);
            write(self.cell, 0x40, u8::from(!is_outdoors));
            write(theirs.follower, CELL, self.cell);
            write(self.place, 0xc, [place.behind, place.side]);
        }
        theirs.set(MODE, 0_u32);
        theirs.set(REQUEST, if has_request { request } else { 0 });
        theirs.set(SOLUTION, if has_solution { solution } else { 0 });
        scene(|scene| {
            scene.did.clear();
            (scene.is_idle, scene.is_player_talking) = (self.is_idle, is_talking);
            (scene.is_arrived, scene.is_on_mesh) = (has_arrived, is_on_mesh);
            (scene.forward, scene.direction, scene.place) = (forward, direction, self.place);
            scene.request = if is_on_way { request } else { 0 };
        });
        course::Scene {
            inputs,
            habits,
            leader: course::Leader {
                position: self.leader,
                forward,
                direction,
                speed,
                is_talking_player: self.is_player && is_talking,
            },
            follower: course::Follower {
                position: self.follower,
                is_outdoors,
                place: (place != Place::ALONE).then_some(place),
                is_idle: self.is_idle,
                way_to: has_solution.then_some(way_to),
                has_arrived,
                is_on_way,
            },
            now,
        }
    }
}

/// People without a waypoint go to the same places, and do the same around a leader who stands.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_keep_the_same_course() {
    const RANGE: usize = 0x1_4001_5830;
    const FIND_PLACE: usize = 0x1_4001_a300;
    unsafe extern "win64" fn place(_: usize, _: usize) -> usize {
        scene(|scene| scene.place)
    }

    let compare = |game: &Game| {
        let mut seen = BTreeMap::<String, u32>::new();
        for seed in 0..600 {
            let habits = game.settings::<Habits>(if seed < 400 { 0 } else { seed });
            // One for the cases, and one that both sides use.
            let mut cases = Random::new(seed + 10_000);
            let mut random = game.random(seed);
            let mut now = cases.between(0.0, 500.0);
            set_clock(game, now);
            let theirs = Range::new(game);
            let mut ours = Course::new(now, &mut random);
            let inputs = made_up_inputs(&mut cases, theirs.procedure);
            let is_player = cases.below(2) == 0;
            set_player(game, if is_player { theirs.leader } else { 0 });
            scene(|scene| *scene = Scene::default());
            let mut stroll = Stroll {
                leader: somewhere(&mut cases, 300.0),
                follower: somewhere(&mut cases, 900.0),
                is_player,
                is_idle: false,
                place: room(3),
                cell: room(0x10),
            };
            for _ in 0..80 {
                now += cases.between(0.0, 1.5);
                set_clock(game, now);
                let scene_here = stroll.go_on(&theirs, ours.spot, inputs, habits, now, &mut cases);
                let has_request = theirs.get::<usize>(REQUEST) != 0;
                let is_on_mesh = scene(|scene| scene.is_on_mesh);
                let before = ours.pastime;
                let plan = ours.plan(&scene_here, &mut random);
                let mut did = Vec::new();
                did.extend(plan.plays_idles.map(Did::PlayIdles));
                did.extend(plan.looks_at_leader.then_some(Did::LookAtLeader));
                let mut drops_way = plan.drops_way;
                match plan.action {
                    Action::Nothing => {}
                    Action::Go { .. } if ours.pastime == Pastime::Strolling && !is_on_mesh => {
                        ours.go_ahead();
                        drops_way = true;
                    }
                    Action::Go { .. } => did.push(Did::Go(plan.goal)),
                    Action::Turn => did.push(Did::Turn),
                    Action::Stop => did.push(Did::Stop),
                }

                theirs.call::<()>(game, RANGE);
                let what = format!("seed {seed} at {now}: {before:?}, then {ours:?} and {plan:?} for {scene_here:#?}");
                scene(|scene| assert_eq!(did, scene.did, "{what}"));
                assert_eq!(ours.pastime as u32, theirs.get::<u32>(PASTIME), "{what}");
                let times = [ours.until, ours.away_until, ours.side_until].map(|time| time.seconds_left(0.0));
                assert_eq!(times, theirs.get::<[f32; 3]>(TIMES), "{what}");
                assert_eq!(ours.spot.to_array(), theirs.get::<[f32; 3]>(SPOT), "{what}");
                assert_eq!(ours.is_right, theirs.get::<bool>(IS_RIGHT), "{what}");
                assert_eq!(ours.needs_straight_way, theirs.get::<bool>(NEEDS_STRAIGHT_WAY), "{what}");
                assert_eq!(has_request && !drops_way, theirs.get::<usize>(REQUEST) != 0, "{what}");
                let action = if let Action::Go { straight } = plan.action {
                    format!("Go {straight}")
                } else {
                    format!("{:?}", plan.action)
                };
                *seen.entry(format!("{:?}: {action}", ours.pastime)).or_default() += 1;
            }
        }
        println!("{seen:?}");
        assert!(seen.len() >= 9, "{seen:?}");
    };
    let mut game = made_up_world();
    // SAFETY: both find the place of somebody.
    unsafe {
        game.with_replaced(FIND_PLACE, place as *const c_void, compare);
    }
}

/// How fast people walk to a waypoint, by how far it is.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_hurry_at_the_same_distance() {
    const HURRY: usize = 0x1_4001_b790;
    thread_local!(static MODE_SET: RefCell<i32> = const { RefCell::new(0) });
    unsafe extern "win64" fn set_mode(_: usize, _: usize, mode: i32, _: bool) {
        MODE_SET.set(mode);
    }

    let mut game = made_up_world();
    let actor = new_actor(1);
    let compare = |game: &Game| {
        for seed in 0..20 {
            let gaits = game.settings::<Gaits>(seed);
            for distance in (0..2000).flat_map(|distance| [distance as f32, distance as f32 + 0.01]) {
                // SAFETY: the signature is that of the original.
                unsafe { game.function::<unsafe extern "win64" fn(usize, f32)>(HURRY)(actor, distance) };
                let theirs = match MODE_SET.take() {
                    0x41 => Speed::Walk,
                    0x2001 => Speed::FastWalk,
                    0x1001 => Speed::Jog,
                    0x81 => Speed::Run,
                    mode => panic!("unknown mode {mode:#x}"),
                };
                assert_eq!(gaits.at(distance), theirs, "{distance} with {gaits:?}");
            }
        }
    };
    // SAFETY: both take the process, the actor, the mode and a flag.
    unsafe { game.with_replaced(0x1_40e3_bc40, set_mode as *const c_void, compare) };
}

/// When somebody begins to do other things while the leader stands.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_have_the_same_patience() {
    const LOOK: usize = 0x1_4001_51e0;
    const IS_OVER: usize = 0x1_40e7_9ea0;
    const COMMANDED: usize = 0x1_40eb_5ce0;
    /// Where the function that tells whether somebody is in a fight is in the table of actors.
    const FIGHTS: usize = 0x7f0;
    /// The part of a process that has the time.
    const NEAR: usize = 0x8;
    thread_local!(static COMMANDED_ACTOR: RefCell<usize> = const { RefCell::new(0) });
    unsafe extern "win64" fn commanded(_: usize) -> usize {
        COMMANDED_ACTOR.with_borrow(|&actor| actor)
    }

    let mut game = made_up_world();
    // SAFETY: the function only takes the player, and nothing else here calls it.
    unsafe { game.replace(COMMANDED, commanded as *const c_void) };
    let mut over = 0;
    for seed in 0..50 {
        let habits = game.settings::<Habits>(seed);
        let mut random = Random::new(seed + 1);
        let theirs = Range::new(&game);
        // SAFETY: the actors are those of `new_actor`, and the process has so much room.
        let process: usize = unsafe { GameForm { address: theirs.follower }.get(super::PROCESS) };
        let near = room(0x98);
        // SAFETY: as above. This is long ago.
        unsafe {
            write(process, NEAR, near);
            write(near, 0x464, f32::MIN);
        }
        let mut ours = Patience::default();
        let mut now = 0.0;
        for _ in 0..200 {
            now += random.between(0.0, 3.0);
            set_clock(&game, now);
            let speed = [5.0, random.between(0.0, 20.0), 0.0, 0.0][random.below(4) as usize];
            let busy = [(); 3].map(|()| random.below(12) == 0);
            set_actor(theirs.leader, Vec3::ZERO, speed);
            for (actor, fights) in [theirs.follower, theirs.leader].into_iter().zip(busy) {
                // SAFETY: both have a table of their own with this place, and both functions have this signature.
                unsafe {
                    let class: usize = GameForm { address: actor }.get(0);
                    write(class, FIGHTS, function(if fights { yes as *const c_void } else { no as *const c_void }));
                }
            }
            COMMANDED_ACTOR.set(if busy[2] { theirs.follower } else { 0 });
            theirs.call::<()>(&game, LOOK);
            ours.look(speed, busy.contains(&true), &habits, now);
            // SAFETY: the signature is that of the original.
            let is_over = unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(IS_OVER)(process) };
            assert_eq!(ours.is_over(now), is_over, "seed {seed} at {now}");
            over += u32::from(is_over);
        }
    }
    assert!((1000..9000).contains(&over), "{over}");
}

/// Who joins a formation, in which group, and how far behind the others.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_join_the_same_formations() {
    const RANGE: usize = 0x1_4001_5830;
    const FOLLOW: usize = 0x1_4001_a3b0;
    const NEW: usize = 0x1_40d4_5360;
    const INSTANCE: usize = 0x1_458c_eb20;
    thread_local!(static JOINED: RefCell<Option<(i32, f32)>> = const { RefCell::new(None) });
    unsafe extern "win64" fn join(_: usize, _: usize, _: usize, group: i32, spacing: f32) {
        JOINED.set(Some((group, spacing)));
    }

    let mut game = made_up_world();
    let compare = |game: &Game| {
        // SAFETY: the signature is that of the original, and there is enough room. The game has a pointer to it there.
        unsafe {
            let formations = room(0x20);
            game.function::<unsafe extern "win64" fn(usize) -> usize>(NEW)(formations);
            *game.global::<usize>(INSTANCE) = formations;
        }
        set_player(game, 0);
        for (seed, group, spacing) in [
            (0, None, None),
            (1, None, None),
            (2, Some(0), Some(70.0)),
            (3, Some(3), None),
            (4, Some(-1), Some(70.0)),
            (5, Some(i32::MIN), None),
        ] {
            let theirs = Range::new(game);
            let habits = game.settings::<Habits>(seed);
            let mut inputs = Inputs { spacing, ..Inputs::default() };
            inputs.group = group.unwrap_or(inputs.group);
            // SAFETY: the list has room for 15 pointers, and an input has its value there.
            unsafe {
                let list: usize = GameForm { address: theirs.procedure }.get(8);
                for (place, bits) in [(13, group.map(|group| group as u32)), (14, spacing.map(f32::to_bits))] {
                    if let Some(bits) = bits {
                        let input = room(3);
                        write(input, 0x10, bits);
                        write(list, place * 8, input);
                    }
                }
            }
            scene(|scene| *scene = Scene { forward: Vec3::Y, ..Scene::default() });
            theirs.call::<()>(game, RANGE);
            assert_eq!(JOINED.take(), inputs.formation(&habits), "{group:?} and {spacing:?}");
        }
    };
    // SAFETY: both take the formations, two handles, a group and a number.
    unsafe { game.with_replaced(FOLLOW, join as *const c_void, compare) };
}
