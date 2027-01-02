//! A made-up world that answers the game's functions and ours in the same way.
//!
//! What is asked about somebody is made up from a seed, the question and who it is about, so both sides only get the same
//! answer if they ask the same. Questions with numbers in them are noted, and the notes of both sides compared.

use std::{
    f32::consts::TAU,
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        aim::{AimSettings, Aimer, GroupTraces, Obstacle, Stand, Surroundings},
        state::{Report, TargetSight, Trace, Traces},
    },
    detection::{Awareness, BodyPart, Priority},
};
use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, projectile::Projectile};
use f4_oracle::game::Game;
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::{Vec2, Vec3};
use slotmap::{Key, KeyData};

use super::{
    buffers::FIRST,
    stage::{Actor, Object, set_player},
};

/// The fighter.
pub const FIGHTER: usize = 0;
/// Their target.
pub const TARGET: usize = 1;
/// The player, who is somebody else in most cases.
pub const PLAYER: usize = 2;
/// A thing.
pub const THING: usize = 3;
const COUNT: usize = 4;

/// What the made-up world is like at the moment.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    seed: u32,
    /// Who the game's objects are.
    addresses: [usize; COUNT],
    pub places: [Vec3; COUNT],
    velocities: [Vec3; COUNT],
    /// The states of detection of the target and the player, in the game's memory. 0 if the fighter never noticed them.
    awareness: [(usize, Awareness); COUNT],
    /// What the group knows, in the same way.
    traces: [(usize, GroupTraces); COUNT],
    pub sight: Option<TargetSight>,
    pub target: Option<usize>,
    /// What a shot meets.
    obstacle: Option<(Option<usize>, Vec3, f32)>,
    /// Whether things can break.
    can_break: bool,
    /// Where the node of the weapon is, if it is ready.
    node: Option<Vec3>,
    pub may_attack: bool,
    gravity: f32,
    notes: Vec<Note>,
}

impl Scene {
    /// Where the game has somebody with this number.
    pub fn person(&self, id: u32) -> Option<usize> {
        self.addresses.get(id.checked_sub(FIRST)? as usize).copied()
    }
}

/// A question with numbers, or something that was done.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    what: &'static str,
    who: u32,
    numbers: Vec<f32>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

pub fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    action(SCENE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// What was noted since the last time. Nobody answers otherwise if the order is another one, so it does not count.
pub fn take_notes() -> Vec<Note> {
    let mut notes = scene(|scene| std::mem::take(&mut scene.notes));
    notes.sort_by(|a, b| {
        let of =
            |note: &Note| (note.what, note.who, note.numbers.iter().map(|number| number.to_bits()).collect::<Vec<_>>());
        of(a).cmp(&of(b))
    });
    notes
}

fn note(what: &'static str, who: u32, numbers: impl IntoIterator<Item = f32>) {
    scene(|scene| scene.notes.push(Note { what, who, numbers: numbers.into_iter().collect() }));
}

/// Whether two lists of notes are the same, and their numbers too except for a few of the last bits.
pub fn are_close(ours: &[Note], theirs: &[Note]) -> bool {
    let pairs = || ours.iter().zip(theirs);
    ours.len() == theirs.len()
        && pairs().all(|(ours, theirs)| (ours.what, ours.who) == (theirs.what, theirs.who))
        && pairs().flat_map(|(ours, theirs)| ours.numbers.iter().zip(&theirs.numbers)).all(|(&a, &b)| is_close(a, b))
}

/// Whether two numbers only differ in a few of the last bits, for those that went through a turned body.
pub fn is_close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(10.0)
}

/// Whether the body of the fighter leans. The game and `glam` multiply matrices for that in another order, so the last
/// bits can differ.
pub fn leans() -> bool {
    yes("leans", 0, 0, 0.2)
}

/// A number from 0 to 1 for a question.
fn answer(topic: &str, who: u32, more: u32) -> f32 {
    let seed = scene(|scene| scene.seed);
    let hash = topic
        .bytes()
        .map(u32::from)
        .chain([who, more])
        .fold(seed, |hash, part| (hash ^ part).wrapping_mul(0x0100_0193).rotate_left(13).wrapping_add(0x9e37_79b9));
    Random::new(hash | 1).unit()
}

fn between(topic: &str, who: u32, more: u32, min: f32, max: f32) -> f32 {
    answer(topic, who, more) * (max - min) + min
}

fn yes(topic: &str, who: u32, more: u32, part: f32) -> bool {
    answer(topic, who, more) < part
}

/// A place whose numbers can be added up without a loss.
fn round(vector: Vec3) -> Vec3 {
    (vector * 8.0).round() / 8.0
}

fn vector(topic: &str, who: u32, more: u32, size: Vec3) -> Vec3 {
    let part = |axis: u32| between(topic, who, more << 2 | axis, -1.0, 1.0);
    round(Vec3::new(part(0), part(1), part(2)) * size)
}

// Answers that both sides have.

fn spot(who: u32, part: u32) -> Vec3 {
    // Without a part it is the torso.
    let part = if part == 0 { 3 } else { part };
    let height = if part == 4 { 12.0 } else { 130.0 - 24.0 * part as f32 };
    vector("spot", who, part, Vec3::new(12.0, 12.0, 6.0)) + Vec3::Z * height
}

fn anticipated(who: u32, seconds: f32) -> Vec3 {
    note("anticipate", who, [seconds]);
    scene(|scene| scene.places[who as usize] + scene.velocities[who as usize] * seconds)
}

fn stand(seconds: f32) -> Stand {
    note("stand", 0, [seconds]);
    // Most stand upright.
    let leans = yes("leans", 0, 0, 0.2);
    let lean =
        if leans { Vec2::new(between("lean", 0, 0, -0.5, 0.5), between("lean", 0, 1, -0.2, 0.2)) } else { Vec2::ZERO };
    let aim = if yes("front", 0, 0, 0.1) {
        Vec2::ZERO
    } else {
        Vec2::new(between("arms", 0, 0, -0.9, 0.9), between("arms", 0, 1, -0.7, 0.7))
    };
    let place = scene(|scene| scene.places[FIGHTER] + scene.velocities[FIGHTER] * seconds);
    Stand { place, rotation: lean.extend(between("heading", 0, 9, 0.0, TAU)), aim }
}

fn direction(who: u32) -> Vec2 {
    Vec2::new(between("heading", who, 0, 0.0, TAU), between("looking", who, 0, -0.8, 0.8))
}

fn looks_at(who: u32) -> Option<Vec3> {
    yes("looks", who, 0, 0.4).then(|| vector("looked", who, 0, Vec3::splat(900.0)))
}

fn face(who: u32) -> Vec3 {
    scene(|scene| scene.places[who as usize]) + vector("face", who, 0, Vec3::splat(100.0))
}

fn distance_squared(who: u32) -> f32 {
    scene(|scene| (scene.places[FIGHTER] - scene.places[who as usize]).length_squared())
}

fn eye_level_in(stance: u32) -> f32 {
    between("eyes", 0, stance, 60.0, 130.0)
}

fn head_in(stance: u32, place: Vec3) -> Option<Vec3> {
    yes("head", 0, stance, 0.5).then(|| place + vector("head", 0, stance, Vec3::splat(100.0)))
}

fn muzzle_in(stance: u32, slot: u32, aim: Vec2) -> Option<Vec3> {
    note("muzzle", stance << 8 | slot, aim.to_array());
    let offset = vector("muzzle", stance, slot, Vec3::new(20.0, 50.0, 30.0)) + Vec3::new(0.0, 40.0, 90.0);
    yes("has muzzle", stance, slot, 0.8).then_some(offset)
}

fn depth() -> f32 {
    between("depth", 0, 0, 10.0, 60.0)
}

fn extents() -> f32 {
    between("extents", 0, 0, 10.0, 90.0)
}

fn height(who: u32) -> f32 {
    between("height", who, 0, 40.0, 200.0)
}

fn width(who: u32) -> f32 {
    between("width", who, 0, 20.0, 80.0)
}

fn eye_level(who: u32) -> f32 {
    between("eye level", who, 0, 60.0, 130.0)
}

fn stance() -> u32 {
    (answer("stance", 0, 0) * 6.0) as u32 | u32::from(yes("stance", 0, 1, 0.5)) << 8
}

fn way_ahead(distances: [f32; 2], seconds: f32) -> Option<Vec3> {
    note("ahead", 0, [distances[0], distances[1], seconds]);
    yes("ahead", 0, 0, 0.6).then(|| vector("ahead", 0, 1, Vec3::splat(400.0)))
}

fn obstacle(speed: f32, way: [Vec3; 2]) -> Option<(Option<usize>, Vec3, f32)> {
    note("shot", 0, [speed].into_iter().chain(way.into_iter().flat_map(|place| place.to_array())));
    scene(|scene| scene.obstacle)
}

fn blast_reaches(place: Vec3, who: u32) -> bool {
    note("blast", who, place.to_array());
    yes("blast", who, 0, 0.5)
}

fn breaking_damage(who: u32, distance: f32, least: f32) -> f32 {
    note("breaks", who, [distance, least]);
    between("breaks", who, 0, 0.0, 1500.0)
}

fn can_walk(way: [Vec3; 2]) -> bool {
    note("walk", 0, way.into_iter().flat_map(|place| place.to_array()));
    yes("walk", 0, 0, 0.5)
}

fn is_clear(way: [Vec3; 2]) -> bool {
    note("line", 0, way.into_iter().flat_map(|place| place.to_array()));
    yes("line", 0, 0, 0.5)
}

fn is_unobstructed(who: u32, priority: u32) -> bool {
    note("sees", who << 8 | priority, []);
    yes("sees", who, 0, 0.5)
}

fn allow_attacks(are_allowed: bool) {
    scene(|scene| scene.may_attack = are_allowed);
}

/// The priority of all looks at somebody, as the game has it.
const HIGH: u32 = Priority::High as u32;

/// Our side.
pub struct World;

pub fn actor(who: usize) -> ActorKey {
    KeyData::from_ffi(1 << 32 | (who as u64 + 1)).into()
}

pub fn reference(who: usize) -> ReferenceKey {
    actor(who).into()
}

fn number(key: impl Key) -> u32 {
    key.data().as_ffi() as u32 - 1
}

fn part_number(part: Option<BodyPart>) -> u32 {
    part.map_or(0, |part| part as u32 + 1)
}

impl Surroundings for World {
    type Stance = u32;

    fn person(&self, reference: ReferenceKey) -> Option<ActorKey> {
        (number(reference) != THING as u32).then(|| reference.data().into())
    }
    fn place(&self, reference: ReferenceKey) -> Option<Vec3> {
        scene(|scene| scene.places.get(number(reference) as usize).copied())
    }
    fn distance_squared(&self, reference: ReferenceKey) -> f32 {
        distance_squared(number(reference))
    }
    fn is_player(&self, person: ActorKey) -> bool {
        number(person) == PLAYER as u32
    }
    fn is_opponent(&self, person: ActorKey) -> bool {
        yes("fights", number(person), 0, 0.5)
    }
    fn is_unobstructed(&mut self, person: ActorKey) -> bool {
        is_unobstructed(number(person), HIGH)
    }
    fn look(&mut self, person: ActorKey) -> Option<Awareness> {
        note("look", number(person) << 8 | HIGH, []);
        self.noticed(person)
    }
    fn noticed(&self, person: ActorKey) -> Option<Awareness> {
        let (address, awareness) = scene(|scene| scene.awareness[number(person) as usize]);
        (address != 0).then_some(awareness)
    }
    fn traces(&self, person: ActorKey) -> Option<GroupTraces> {
        let (address, traces) = scene(|scene| scene.traces[number(person) as usize]);
        (address != 0).then_some(traces)
    }
    fn spot(&self, reference: ReferenceKey, part: Option<BodyPart>) -> Vec3 {
        spot(number(reference), part_number(part))
    }
    fn width(&self, person: ActorKey) -> f32 {
        width(number(person))
    }
    fn height(&self, person: ActorKey) -> f32 {
        height(number(person))
    }
    fn eye_level(&self, person: ActorKey) -> f32 {
        eye_level(number(person))
    }
    fn direction(&self, person: ActorKey) -> Vec2 {
        direction(number(person))
    }
    fn heading(&self) -> f32 {
        between("body", 0, 0, 0.0, TAU)
    }
    fn looks_at(&self, person: ActorKey) -> Option<Vec3> {
        looks_at(number(person))
    }
    fn face(&self, reference: ReferenceKey) -> Option<Vec3> {
        Some(face(number(reference)))
    }
    fn anticipate(&self, reference: ReferenceKey, seconds: f32) -> Vec3 {
        anticipated(number(reference), seconds)
    }
    fn extents(&self) -> f32 {
        extents()
    }
    fn stance(&self) -> u32 {
        stance()
    }
    fn eye_level_in(&self, stance: u32) -> f32 {
        eye_level_in(stance)
    }
    fn head_in(&self, stance: u32, place: Vec3) -> Option<Vec3> {
        head_in(stance, place)
    }
    fn anticipate_stand(&self, seconds: f32) -> Stand {
        stand(seconds)
    }
    fn is_mobile(&self) -> bool {
        yes("mobile", 0, 0, 0.3)
    }
    fn may_attack(&self) -> bool {
        scene(|scene| scene.may_attack)
    }
    fn allow_attacks(&mut self, are_allowed: bool) {
        allow_attacks(are_allowed);
    }
    fn is_attacking(&self) -> bool {
        yes("attacks", 0, 0, 0.5)
    }
    fn place_ahead(&self, distances: [f32; 2], seconds: f32) -> Option<Vec3> {
        way_ahead(distances, seconds)
    }
    fn node(&self, _: Name, _: u8) -> Option<Vec3> {
        scene(|scene| scene.node)
    }
    fn muzzle_in(&self, stance: u32, slot: u8, aim: Vec2) -> Option<Vec3> {
        muzzle_in(stance, slot.into(), aim)
    }
    fn depth(&self) -> f32 {
        depth()
    }
    fn fall(&self, projectile: Link<Projectile>) -> f32 {
        assert_eq!(projectile, Link::new(FormId(PROJECTILE)));
        scene(|scene| scene.gravity) * WORLD_GRAVITY
    }
    fn obstacle(&self, _: Option<Link<Projectile>>, speed: f32, way: [Vec3; 2]) -> Option<Obstacle> {
        let (who, place, part) = obstacle(speed, way)?;
        Some(Obstacle { reference: who.map(reference), place, part })
    }
    fn blast_reaches(&self, place: Vec3, person: ActorKey) -> bool {
        blast_reaches(place, number(person))
    }
    fn breaking_damage(&self, reference: ReferenceKey, distance: f32, least: f32) -> Option<f32> {
        scene(|scene| scene.can_break).then(|| breaking_damage(number(reference), distance, least))
    }
    fn can_walk(&self, way: [Vec3; 2]) -> bool {
        can_walk(way)
    }
    fn is_clear(&self, way: [Vec3; 2]) -> bool {
        is_clear(way)
    }
}

/// How fast things fall in the game's world.
const WORLD_GRAVITY: f32 = 686.0;

// What the game's functions call instead of each other.
mod theirs {
    use glam::{Vec2, Vec3};

    use super::{FIGHTER, Scene, note, scene};

    type Out<T> = *mut T;

    fn who(address: usize) -> u32 {
        let found = scene(|scene| scene.addresses.iter().position(|&known| known == address));
        found.unwrap_or_else(|| panic!("nobody is at {address:#x}")) as u32
    }

    /// Who somebody is by the part of them that says how they move.
    fn who_moves(address: usize) -> u32 {
        who(address - 0x128)
    }

    /// Writes a result, if there is any, and says so.
    unsafe fn give<T>(out: Out<T>, value: Option<T>) -> bool {
        value.is_some_and(|value| {
            // SAFETY: the caller gives the place for the result.
            unsafe { out.write_unaligned(value) };
            true
        })
    }

    unsafe fn read(place: *const [f32; 3]) -> Vec3 {
        // SAFETY: the caller gives a place.
        Vec3::from_array(unsafe { place.read_unaligned() })
    }

    unsafe fn read_stance(stance: *const u8) -> u32 {
        // SAFETY: three bytes: how somebody stands, whether they look through their sights, and the side.
        let [stance, modifier, side] = unsafe { stance.cast::<[u8; 3]>().read() };
        u32::from_le_bytes([stance, modifier, side, 0])
    }

    pub extern "win64" fn distance_squared(_fighter: usize, target: usize) -> f32 {
        super::distance_squared(who(target))
    }
    pub extern "win64" fn is_unobstructed(_fighter: usize, target: usize, priority: u32) -> bool {
        super::is_unobstructed(who(target), priority)
    }
    pub extern "win64" fn look(_fighter: usize, target: usize, priority: u32) -> usize {
        if target == 0 {
            return 0;
        }
        note("look", who(target) << 8 | priority, []);
        scene(|scene| scene.awareness[who_in(scene, target)].0)
    }
    pub extern "win64" fn noticed(_fighter: usize, target: usize) -> usize {
        if target == 0 { 0 } else { scene(|scene| scene.awareness[who_in(scene, target)].0) }
    }
    fn who_in(scene: &Scene, address: usize) -> usize {
        scene.addresses.iter().position(|&known| known == address).unwrap()
    }
    pub unsafe extern "win64" fn traces(_group: usize, handle: *const u32) -> usize {
        // SAFETY: the caller gives a handle, which is a place in the list, counted from 1.
        let who = unsafe { *handle } as usize;
        if who == 0 { 0 } else { scene(|scene| scene.traces[who - 1].0) }
    }
    pub extern "win64" fn is_mobile() -> bool {
        super::yes("mobile", 0, 0, 0.3)
    }
    pub extern "win64" fn heading(actor: usize) -> f32 {
        super::direction(who(actor)).x
    }
    pub extern "win64" fn looking(actor: usize) -> f32 {
        super::direction(who(actor)).y
    }
    pub extern "win64" fn body_heading(_actor: usize) -> f32 {
        super::between("body", 0, 0, 0.0, super::TAU)
    }
    pub extern "win64" fn height(actor: usize) -> f32 {
        super::height(who(actor))
    }
    pub extern "win64" fn width(actor: usize) -> f32 {
        super::width(who(actor))
    }
    pub extern "win64" fn depth() -> f32 {
        super::depth()
    }
    pub extern "win64" fn eye_level(state: usize) -> f32 {
        super::eye_level(who_moves(state))
    }
    pub extern "win64" fn is_opponent(_fighter: usize, other: usize) -> bool {
        super::yes("fights", who(other), 0, 0.5)
    }
    pub unsafe extern "win64" fn looks_at(actor: usize, out: Out<[f32; 3]>) -> bool {
        // SAFETY: as in `give`.
        unsafe { give(out, super::looks_at(who(actor)).map(<[f32; 3]>::from)) }
    }
    pub unsafe extern "win64" fn face(reference: usize, out: Out<[f32; 3]>) -> Out<[f32; 3]> {
        // SAFETY: as in `give`.
        unsafe { give(out, Some(super::face(who(reference)).to_array())) };
        out
    }
    pub extern "win64" fn is_attacking() -> bool {
        super::yes("attacks", 0, 0, 0.5)
    }
    pub unsafe extern "win64" fn stance(_actor: usize, out: Out<[u8; 3]>) -> Out<[u8; 3]> {
        let [stance, modifier, side, _] = super::stance().to_le_bytes();
        // SAFETY: as in `give`.
        unsafe { give(out, Some([stance, modifier, side])) };
        out
    }
    pub unsafe extern "win64" fn eye_level_in(_actor: usize, stance: *const u8) -> f32 {
        // SAFETY: the caller gives a stance.
        super::eye_level_in(unsafe { read_stance(stance) })
    }
    pub unsafe extern "win64" fn head_in(
        _actor: usize,
        part: u32,
        stance: *const u8,
        place: *const [f32; 3],
        _rotation: usize,
        out: Out<[f32; 3]>,
    ) -> bool {
        assert_eq!(part, 0);
        // SAFETY: the caller gives all of them.
        unsafe { give(out, super::head_in(read_stance(stance), read(place)).map(<[f32; 3]>::from)) }
    }
    pub unsafe extern "win64" fn muzzle_in(
        _actor: usize,
        slot: u32,
        stance: *const u8,
        aim: *const [f32; 2],
        out: Out<[f32; 3]>,
    ) -> bool {
        // SAFETY: the caller gives all of them.
        unsafe {
            let offset = super::muzzle_in(read_stance(stance), slot & 0xff, Vec2::from_array(aim.read()));
            give(out, offset.map(<[f32; 3]>::from))
        }
    }
    pub unsafe extern "win64" fn rotation(_actor: usize, out: Out<[f32; 3]>) -> Out<[f32; 3]> {
        // SAFETY: as in `give`.
        unsafe { give(out, Some([0.0; 3])) };
        out
    }
    pub unsafe extern "win64" fn spot(out: Out<[f32; 3]>, target: usize, part: u32) -> Out<[f32; 3]> {
        // SAFETY: as in `give`.
        unsafe { give(out, Some(super::spot(who(target), part).to_array())) };
        out
    }
    pub unsafe extern "win64" fn spot_in_world(out: Out<[f32; 3]>, target: usize, part: u32) -> Out<[f32; 3]> {
        let place = super::spot(who(target), part) + scene(|scene| scene.places[who_in(scene, target)]);
        // SAFETY: as in `give`.
        unsafe { give(out, Some(place.to_array())) };
        out
    }
    /// A virtual function with the same answer.
    pub unsafe extern "win64" fn part_in_world(target: usize, out: Out<[f32; 3]>, part: u32) -> Out<[f32; 3]> {
        // SAFETY: the same.
        unsafe { spot_in_world(out, target, part) }
    }
    pub unsafe extern "win64" fn anticipate(target: usize, seconds: f32, out: Out<[f32; 3]>) {
        // SAFETY: as in `give`.
        unsafe { give(out, Some(super::anticipated(who(target), seconds).to_array())) };
    }
    pub unsafe extern "win64" fn anticipate_stand(
        actor: usize,
        seconds: f32,
        place: Out<[f32; 3]>,
        rotation: Out<[f32; 3]>,
        aim: Out<[f32; 2]>,
    ) {
        assert_eq!(who(actor), FIGHTER as u32);
        let stand = super::stand(seconds);
        // SAFETY: as in `give`.
        unsafe {
            give(place, Some(stand.place.to_array()));
            give(rotation, Some(stand.rotation.to_array()));
            give(aim, Some(stand.aim.to_array()));
        }
    }
    pub unsafe extern "win64" fn obstacle(
        _actor: usize,
        _projectile: usize,
        speed: f32,
        from: *const [f32; 3],
        to: *const [f32; 3],
        place: Out<[f32; 3]>,
        reference: Out<usize>,
        part: Out<f32>,
    ) -> bool {
        // SAFETY: the caller gives all of them.
        unsafe {
            let Some((who, hit, hit_part)) = super::obstacle(speed, [read(from), read(to)]) else { return true };
            give(place, Some(hit.to_array()));
            give(reference, Some(who.map_or(0, |who| scene(|scene| scene.addresses[who]))));
            give(part, Some(hit_part));
        }
        false
    }
    pub unsafe extern "win64" fn blast_reaches(place: *const [f32; 3], actor: usize) -> bool {
        // SAFETY: the caller gives a place.
        super::blast_reaches(unsafe { read(place) }, who(actor))
    }
    pub extern "win64" fn breaking_damage(reference: usize, distance: f32, least: f32, _explosion: usize) -> f32 {
        super::breaking_damage(who(reference), distance, least)
    }
    pub unsafe extern "win64" fn can_walk(_actor: usize, from: *const [f32; 3], to: *const [f32; 3], _: f32) -> bool {
        // SAFETY: the caller gives both places.
        super::can_walk(unsafe { [read(from), read(to)] })
    }
    pub unsafe extern "win64" fn is_clear(
        _actor: usize,
        _target: usize,
        from: *const [f32; 3],
        to: *const [f32; 3],
        layer: i32,
    ) -> bool {
        assert_eq!(layer, -1);
        // SAFETY: the caller gives both places.
        super::is_clear(unsafe { [read(from), read(to)] })
    }
    pub unsafe extern "win64" fn way_ahead(
        _actor: usize,
        min: f32,
        max: f32,
        seconds: f32,
        out: Out<[f32; 3]>,
    ) -> bool {
        // SAFETY: as in `give`.
        unsafe { give(out, super::way_ahead([min, max], seconds).map(<[f32; 3]>::from)) }
    }
    pub extern "win64" fn nothing() {}
    pub extern "win64" fn held(held: usize) -> usize {
        held
    }
}

/// What the game calls instead of its own functions.
pub fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_410b_6a90, theirs::distance_squared as *const c_void),
        (0x1_40da_a4c0, theirs::is_unobstructed as *const c_void),
        (0x1_40da_a340, theirs::look as *const c_void),
        (0x1_40da_a310, theirs::noticed as *const c_void),
        (0x1_4102_b6d0, theirs::traces as *const c_void),
        (0x1_4102_b780, theirs::traces as *const c_void),
        (0x1_40d8_9ba0, theirs::is_mobile as *const c_void),
        (0x1_40db_6ec0, theirs::heading as *const c_void),
        (0x1_40db_7010, theirs::looking as *const c_void),
        (0x1_40d8_66a0, theirs::height as *const c_void),
        (0x1_40d8_6590, theirs::width as *const c_void),
        (0x1_40d8_6660, theirs::depth as *const c_void),
        (0x1_40df_f960, theirs::is_opponent as *const c_void),
        (0x1_40da_fc50, theirs::looks_at as *const c_void),
        (0x1_40e0_0a20, theirs::is_attacking as *const c_void),
        (0x1_40db_8e40, theirs::stance as *const c_void),
        (0x1_40d8_6e40, theirs::eye_level_in as *const c_void),
        (0x1_40e0_4c40, theirs::head_in as *const c_void),
        (0x1_40e0_45e0, theirs::muzzle_in as *const c_void),
        (0x1_40d7_0650, theirs::rotation as *const c_void),
        (0x1_410a_ed20, theirs::spot as *const c_void),
        (0x1_410a_ed90, theirs::spot_in_world as *const c_void),
        (0x1_410b_2710, theirs::anticipate as *const c_void),
        (0x1_410b_29c0, theirs::anticipate_stand as *const c_void),
        (0x1_410b_0dc0, theirs::obstacle as *const c_void),
        (0x1_40c6_6c50, theirs::blast_reaches as *const c_void),
        (0x1_4013_cb90, theirs::breaking_damage as *const c_void),
        (0x1_410b_4a90, theirs::can_walk as *const c_void),
        (0x1_410b_1af0, theirs::is_clear as *const c_void),
        (0x1_40db_05a0, theirs::way_ahead as *const c_void),
        // Adds a view to the list of its fighter.
        (0x1_408a_0a00, theirs::nothing as *const c_void),
        // Lets it hear of ways. Who hears of them is found by something that holds on to it.
        (0x1_4087_a350, theirs::nothing as *const c_void),
        (0x1_409b_3c20, theirs::held as *const c_void),
        // Takes a view out of the list of its fighter, and tells others about a shot.
        (0x1_408a_1090, theirs::nothing as *const c_void),
        (0x1_4108_cda0, theirs::nothing as *const c_void),
        (0x1_408a_5b50, theirs::nothing as *const c_void),
    ]
}

/// The same world in the game's memory.
pub struct Stage {
    pub people: [Actor; COUNT],
    /// `CombatController`.
    pub controller: Object,
    /// `CombatState`.
    state: Object,
    /// `CombatInventory`.
    inventory: Object,
    awareness: [Object; COUNT],
    traces: [Object; COUNT],
    /// What says how somebody moves.
    _moves: Box<[*const c_void; 0x40]>,
    /// The node that shots come from.
    pub node: Object,
    /// `BGSProjectile`.
    pub projectile: Object,
}

const ACTOR: u8 = 0x41;
const OTHER_REFERENCE: u8 = 0x40;
/// Flags of a form: it can break, and is broken.
const CAN_BREAK: u32 = 1 << 24;
const IS_BROKEN: u32 = 1 << 23;
/// Flag of an actor: they may not attack.
const NO_ATTACKS: u32 = 1 << 20;

/// The number of the projectile.
pub const PROJECTILE: u32 = 0x777;

impl Stage {
    pub fn new(game: &Game) -> Self {
        let mut people = [1, 2, 3, 4].map(|index| Actor::new(game, index));
        let mut moves = Box::new([std::ptr::null(); 0x40]);
        moves[0x80 / 8] = theirs::eye_level as *const c_void;
        for (who, person) in people.iter_mut().enumerate() {
            person.actor.set(0x1a, if who == THING { OTHER_REFERENCE } else { ACTOR });
            person.functions[0x3d8 / 8] = theirs::face as *const c_void;
            person.functions[0x638 / 8] = theirs::body_heading as *const c_void;
            person.functions[0x898 / 8] = theirs::part_in_world as *const c_void;
            person.actor.set(0x128, moves.as_ptr());
        }
        set_player(game, people[PLAYER].address());
        // SAFETY: the handle of the player, and how fast things fall.
        unsafe {
            *game.global::<u32>(0x1_45aa_4390) = people[PLAYER].handle();
            *game.global::<f32>(0x1_45ad_87c0) = WORLD_GRAVITY;
        }
        let mut controller = Object::new(0x190);
        let (mut state, inventory) = (Object::new(0xc0), Object::new(0x200));
        controller.set(0x40, 1_usize);
        controller.set(0x48, state.address());
        controller.set(0x50, inventory.address());
        controller.set(0x68, people[FIGHTER].handle());
        state.set(0x18, controller.address());
        people[FIGHTER].actor.set(0x328, controller.address());
        let mut projectile = Object::new(0x180);
        projectile.set(0x14, PROJECTILE);
        Self {
            people,
            controller,
            state,
            inventory,
            awareness: [(); COUNT].map(|()| Object::new(0x58)),
            traces: [(); COUNT].map(|()| Object::new(0xd0)),
            _moves: moves,
            node: Object::new(0x120),
            projectile,
        }
    }

    /// Makes up another world.
    pub fn change(&mut self, random: &mut Random, clock: Clock) {
        let any_place = |random: &mut Random, size: f32| {
            round(Vec3::new(random.between(-size, size), random.between(-size, size), random.between(-60.0, 60.0)))
        };
        let any_time = |random: &mut Random| match random.below(6) {
            0 => TimeStamp::NEVER,
            1 => TimeStamp::now(clock),
            _ => TimeStamp::from_now(-random.between(0.0, 14.0), clock),
        };
        let size = [200.0, 900.0, 3000.0][random.below(3) as usize];
        let places = std::array::from_fn(|_| any_place(random, size));
        let velocities = std::array::from_fn(|_| any_place(random, 300.0) * 0.5);
        let target = (random.below(10) > 0).then_some(TARGET);
        let yes = |random: &mut Random| random.below(2) == 0;
        let gun: u32 = random.below(9);
        let node = any_place(random, 60.0) + Vec3::Z * 80.0;
        let node: Vec3 = places[FIGHTER] + node;
        let gravity = [0.0, 0.35, 1.0][random.below(3) as usize];
        let sight = self.change_sight(random, any_place, any_time);
        let flags = match random.below(3) {
            0 => 0,
            1 => CAN_BREAK,
            _ => CAN_BREAK | IS_BROKEN,
        };
        let obstacle = (random.below(4) > 0).then(|| {
            let who = (random.below(5) > 0).then(|| 1 + random.below(3) as usize);
            // Often near to where the shot goes.
            let place = if yes(random) { places[TARGET] + any_place(random, 90.0) } else { any_place(random, size) };
            (who, place, random.unit())
        });
        for who in [TARGET, PLAYER] {
            self.change_knowledge(who, random, any_place, any_time);
        }
        for (person, place) in self.people.iter_mut().zip(places) {
            person.place(place);
            person.actor.set(0x10, flags);
        }
        self.controller.set(0x6c, target.map_or(0, |who| self.people[who].handle()));
        self.people[FIGHTER].actor.set(0x134, gun << 14);
        self.node.set(0xa0, node.to_array());
        // The flag says that it falls as fast as anything else.
        let is_usual = gravity == 1.0 && yes(random);
        self.projectile.set(0xc0, u32::from(is_usual) << 17);
        self.projectile.set(0xc4, if is_usual { 0.5 } else { gravity });
        let may_attack = yes(random);
        scene(|scene| {
            *scene = Scene {
                seed: random.number(),
                addresses: std::array::from_fn(|who| self.people[who].address()),
                places,
                velocities,
                awareness: scene.awareness,
                traces: scene.traces,
                sight: Some(sight),
                target,
                obstacle,
                can_break: flags == CAN_BREAK,
                node: (5..=8).contains(&gun).then_some(node),
                may_attack,
                gravity,
                notes: Vec::new(),
            };
        });
        self.allow_attacks(may_attack);
        self.inventory.set(0x1bc, extents());
    }

    pub fn allow_attacks(&mut self, are_allowed: bool) {
        self.people[FIGHTER].actor.set(0x43c, if are_allowed { 0 } else { NO_ATTACKS });
        allow_attacks(are_allowed);
    }

    /// Whether the game lets the fighter attack.
    pub fn may_attack(&self) -> bool {
        self.people[FIGHTER].actor.get::<u32>(0x43c) & NO_ATTACKS == 0
    }

    /// Lets the fighter know nothing of a target.
    pub fn forget_sight(&mut self) {
        self.state.set(0x22, [0_u8; 7]);
        self.state.set(0x48, f32::MIN);
    }

    fn change_sight(
        &mut self,
        random: &mut Random,
        any_place: impl Fn(&mut Random, f32) -> Vec3,
        any_time: impl Fn(&mut Random) -> TimeStamp,
    ) -> TargetSight {
        let mut yes = || random.below(2) == 0;
        let report =
            Report { is_known: yes(), is_suspected: yes(), is_investigated: yes() && yes(), ..Report::NOTHING };
        let [is_in_sight, is_unobstructed, is_obstructed] = [yes(), yes(), yes()];
        let part = random.below(5);
        let sight = TargetSight {
            report,
            is_in_sight,
            is_unobstructed,
            is_obstructed,
            visible_part: BODY_PARTS[part as usize],
            seen_place: any_place(random, 900.0),
            visible_place: any_place(random, 900.0),
            seen_at: any_time(random),
            ..TargetSight::UNKNOWN
        };
        let state = &mut self.state;
        state.set(0x22, report.is_known);
        state.set(0x23, report.is_suspected);
        state.set(0x24, report.is_investigated);
        state.set(0x26, is_in_sight);
        state.set(0x27, is_unobstructed);
        state.set(0x28, is_obstructed);
        state.set(0x2c, part);
        state.set(0x30, sight.seen_place.to_array());
        state.set(0x3c, sight.visible_place.to_array());
        state.set(0x48, seconds(sight.seen_at));
        sight
    }

    fn change_knowledge(
        &mut self,
        who: usize,
        random: &mut Random,
        any_place: impl Fn(&mut Random, f32) -> Vec3,
        any_time: impl Fn(&mut Random) -> TimeStamp,
    ) {
        let mut place = || any_place(random, 900.0);
        let places = [place(), place(), place(), place(), place(), place()];
        let times = [(); 5].map(|()| any_time(random));
        let unobstructed = random.below(3) == 0;
        let is_known = random.below(3) == 0;
        let known = Awareness {
            unobstructed,
            unobstructed_place: places[0],
            visible_place: places[1],
            noticed_place: places[2],
            unobstructed_at: times[0],
            noticed_at: times[1],
            ..Awareness::default()
        };
        let object = &mut self.awareness[who];
        object.set(0x10, places[0].to_array());
        object.set(0x1c, places[1].to_array());
        object.set(0x28, places[2].to_array());
        object.set(0x40, seconds(times[0]));
        object.set(0x44, seconds(times[1]));
        object.set(0x50, u32::from(unobstructed) << 3);
        let traces = GroupTraces {
            is_known,
            traces: Traces {
                known: Trace { place: places[3], at: times[2] },
                attacked: Trace { place: places[4], at: times[3] },
            },
            hint: Trace { place: places[5], at: times[4] },
        };
        let target = &mut self.traces[who];
        target.set(0xe, is_known);
        for (place, time, (offset, time_offset)) in [(3, 2, (0x18, 0xb0)), (4, 3, (0x78, 0xb4)), (5, 4, (0x90, 0xb8))] {
            target.set(offset, places[place].to_array());
            target.set(time_offset, seconds(times[time]));
        }
        let addresses = [self.awareness[who].address(), self.traces[who].address()];
        let addresses = addresses.map(|address| if random.below(5) == 0 { 0 } else { address });
        scene(|scene| {
            scene.awareness[who] = (addresses[0], known);
            scene.traces[who] = (addresses[1], traces);
        });
    }
}

const BODY_PARTS: [Option<BodyPart>; 5] =
    [None, Some(BodyPart::Eyes), Some(BodyPart::Head), Some(BodyPart::Torso), Some(BodyPart::Feet)];

/// A moment as the game keeps it.
fn seconds(at: TimeStamp) -> f32 {
    if at == TimeStamp::NEVER { f32::MIN } else { -at.elapsed(Clock::default()) }
}

/// The fighter, as ours see them.
pub fn aimer(sight: &TargetSight, target: Option<usize>) -> Aimer<'_> {
    Aimer { actor: actor(FIGHTER), target: target.map(actor), sight }
}

/// Settings that both sides have.
pub fn settings(game: &Game, seed: u32) -> AimSettings {
    let mut settings: AimSettings = game.settings(seed);
    // With a negative number, the game guesses for too long.
    settings.guesses = settings.guesses.abs();
    // SAFETY: the value of `iCombatAimMaxIterations`.
    unsafe { *game.global::<i32>(0x1_4372_2358) = settings.guesses };
    settings
}
