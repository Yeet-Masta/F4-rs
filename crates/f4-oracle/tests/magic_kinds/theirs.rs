//! What the game's own kinds of effects call, replaced by a [`Stage`].
//!
//! The effects themselves are the game's: how they are made, whom they suit, how they start, go on, end, and are saved.

use std::ffi::c_void;

use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, magic::Archetype};
use f4_gameplay::magic::effects::Arrival;
use f4_oracle::{game::Game, records::GameForm};
use f4_world::lock::Lock;
use glam::Vec3;

use crate::{
    body::{self, EYES, HEIGHT_OF_FALL, bits, bits_of, state_number},
    buffer::Loading,
    original::{self, Theirs, find_by_handle, id_of, nothing, place, read, with, write, yes, zeros},
    stage::{FIRST_HAZARD, Stage},
    world::World as Plugins,
};

/// What people have for their effects, behind what the game itself made.
#[derive(Default)]
pub struct Parts {
    /// The bodies that move, the list of weapons, and what stands for a person as the cause of something.
    controllers: Vec<usize>,
    weapons: Vec<usize>,
    causes: Vec<usize>,
    hazards: Vec<usize>,
    locks: Vec<usize>,
    /// What shows that somebody comes, as long as an effect has it.
    arrivals: Vec<usize>,
    /// Who was asked whether they see the player, if the answer comes later.
    asked: Option<usize>,
    /// How often somebody went along the way.
    steps: u32,
}

/// Places in an actor, and in the player.
mod part {
    pub const ANGLE: usize = 0xc0;
    pub const MODEL_STATE: usize = 0x10a;
    pub const STATE: usize = 0x134;
    pub const ENEMY: usize = 0x380;
    pub const COMBAT: usize = 0x328;
    pub const SPRINGS: usize = 0xb38;
    pub const SPRING_COUNT: usize = 0xb48;
    pub const GRABBED: usize = 0xb5c;
    pub const DISTANCE: usize = 0xb64;
    pub const LIGHT_TARGET: usize = 0xbb8;
    pub const REACH: usize = 0xcd4;
    pub const GRAB_KIND: usize = 0xce8;
}

/// Places in a lock.
mod lock {
    pub const LEVEL: usize = 0;
    pub const KEY: usize = 8;
    pub const FLAGS: usize = 0x10;
    pub const TRIES: usize = 0x14;
}

/// Places in what moves somebody.
mod motion {
    pub const CONTEXT: usize = 0x2a0;
    pub const FALL_HEIGHT: usize = 0x328;
    pub const FALL_TIME: usize = 0x32c;
}

const MARK_OF_REMOVED: u32 = 1 << 5;
/// What stands for a world of Havok, and for the player's springs.
const SOMETHING: usize = 0x10;

fn deed(what: &'static str, who: usize, data: &[u32]) {
    with(|it| it.stage.deed(what, who, data));
}

fn did_to(what: &'static str, actor: usize, data: &[u32]) {
    with(|it| {
        let who = it.index(actor);
        it.stage.deed(what, who, data);
    });
}

/// The number of somebody, as our side writes it down.
fn number(it: &Theirs, actor: usize) -> u32 {
    it.find(actor).map_or(u32::MAX, |who| who as u32)
}

fn ask<R>(actor: usize, question: impl FnOnce(&body::Body) -> R) -> R {
    with(|it| question(&it.stage.people[it.index(actor)].body))
}

fn of_handle(handle: u32) -> Option<usize> {
    (handle as usize).checked_sub(1)
}

/// The person whose process this is.
fn owner_of(process: usize) -> usize {
    with(|it| {
        // SAFETY: all people have a process.
        let has = |&&actor: &&usize| unsafe { read::<usize>(actor + place::PROCESS) } == process;
        *it.people.iter().find(has).expect("a process of somebody")
    })
}

fn vector(address: usize) -> Vec3 {
    // SAFETY: the game gives a vector.
    unsafe { read::<[f32; 3]>(address) }.into()
}

fn set_vector(address: usize, vector: Vec3) {
    // SAFETY: as above.
    unsafe { write(address, vector.to_array()) };
}

// How people feel.

extern "win64" fn stop_fighting(actor: usize) {
    did_to("stops fighting", actor, &[]);
}

extern "win64" fn make_peace(_: usize, actor: usize) {
    did_to("gets peace", actor, &[]);
}

extern "win64" fn is_fleeing(actor: usize) -> bool {
    ask(actor, |body| body.is_fleeing)
}

extern "win64" fn flight(_: usize) -> usize {
    static FLIGHT: [u8; 0x40] = {
        let mut package = [0; 0x40];
        package[0x24] = 0x16;
        package
    };
    FLIGHT.as_ptr().expose_provenance()
}

extern "win64" fn stop_fleeing(actor: usize, _: bool) {
    did_to("stops fleeing", actor, &[]);
}

extern "win64" fn forget_fear(other: usize, actor: usize) {
    let who = with(|it| number(it, actor));
    did_to("forgets fear", other, &[who]);
}

extern "win64" fn fights_player(actor: usize, _: usize) -> bool {
    ask(actor, |body| body.fights_player)
}

extern "win64" fn is_undead(actor: usize) -> bool {
    ask(actor, |body| body.is_undead)
}

extern "win64" fn is_human(actor: usize) -> bool {
    ask(actor, |body| body.is_human)
}

// What their body does.

extern "win64" fn set_ghost(actor: usize, is_ghost: bool) {
    did_to("ghost", actor, &[is_ghost.into()]);
}

extern "win64" fn stagger(by: usize, target: usize, strength: i32) -> i32 {
    let actor = |owner: usize| owner.wrapping_sub(place::VALUES);
    let by = with(|it| number(it, actor(by)));
    did_to("staggers", actor(target), &[by, strength as u32]);
    0
}

extern "win64" fn can_be_disarmed(actor: usize) -> bool {
    ask(actor, |body| body.can_be_disarmed)
}

extern "win64" fn disarm(_: usize, who: &u32, by: &u32) {
    let by = of_handle(*by).map_or(u32::MAX, |by| by as u32);
    deed("is disarmed", of_handle(*who).expect("somebody"), &[by]);
}

extern "win64" fn can_fall(actor: usize, _: bool) -> bool {
    ask(actor, |body| body.can_fall)
}

extern "win64" fn paralyze(_: usize, actor: usize, _: u32) {
    did_to("falls", actor, &[]);
}

extern "win64" fn stop_talking(actor: usize, _: usize) {
    did_to("stops talking", actor, &[]);
}

extern "win64" fn soul(actor: usize) -> u32 {
    ask(actor, |body| body.has_soul).into()
}

extern "win64" fn is_essential(actor: usize, for_others: bool) -> bool {
    ask(actor, |body| body.is_essential) && for_others
}

extern "win64" fn ward_limit(actor: usize) -> f32 {
    ask(actor, |body| body.ward_limit)
}

extern "win64" fn set_ward_limit(actor: usize, limit: f32) {
    did_to("ward limit", actor, &[bits(limit)]);
    with(|it| {
        let who = it.index(actor);
        it.stage.people[who].body.ward_limit = limit;
    });
}

pub extern "win64" fn modifier(owner: usize, layer: u32, info: usize) -> f32 {
    with(|it| it.stage.people[it.index(owner - place::VALUES)].modifier(id_of(info), layer as usize))
}

// How they look. The model of somebody is their address here.

extern "win64" fn model(actor: usize) -> usize {
    with(|it| it.find(actor).is_some_and(|who| it.stage.people[who].has_model)).then_some(actor).unwrap_or(0)
}

extern "win64" fn set_opacity(actor: usize, opacity: f32) {
    did_to("opacity", actor, &[bits(opacity)]);
}

extern "win64" fn set_refraction(actor: usize, _: bool, strength: f32) {
    did_to("refraction", actor, &[bits(strength)]);
}

extern "win64" fn end_refraction(actor: usize) {
    did_to("no refraction", actor, &[]);
}

extern "win64" fn set_darkness(model: usize, light: f32) {
    did_to("darkness", model, &[bits(light)]);
}

extern "win64" fn is_lit(actor: usize) -> bool {
    ask(actor, |body| body.is_lit)
}

extern "win64" fn node_for_light(_: usize, model: usize) -> usize {
    model
}

extern "win64" fn light_up(light: usize, actor: usize) -> usize {
    did_to("shines", actor, &[id_of(light).0]);
    with(|it| {
        let who = it.index(actor);
        it.stage.people[who].body.is_lit = true;
    });
    let light = zeros(0x40);
    // SAFETY: a light begins with its functions. Nobody has it yet.
    unsafe { write(light, NO_FUNCTIONS.0.as_ptr()) };
    light
}

extern "win64" fn put_out(_: usize, actor: usize, _: u32, _: bool) {
    did_to("is put out", actor, &[]);
    with(|it| {
        let who = it.index(actor);
        it.stage.people[who].body.is_lit = false;
    });
}

extern "win64" fn set_light_target(player: usize, actor: usize) {
    with(|it| {
        let who = it.find(actor);
        it.stage.deed("light target", who.unwrap_or(usize::MAX), &[]);
        it.stage.around.light_target = who;
        // SAFETY: the player has who is lit there.
        unsafe { write(player + part::LIGHT_TARGET, handle(who)) };
    });
}

// Who is near.

/// Fills a list of people, which has room for 32.
extern "win64" fn people_within(_: usize, center: usize, radius: f32, list: usize) {
    const DATA: usize = 8;
    const COUNT: usize = 0x18;
    did_to("looks around", center, &[bits(radius)]);
    let people = with(|it| it.people.clone());
    // SAFETY: a list of pointers that are counted.
    unsafe {
        let data: usize = read(list + DATA);
        for (at, &actor) in people.iter().enumerate() {
            write(actor + place::COUNT, read::<u32>(actor + place::COUNT) + 1);
            write(data + 8 * at, actor);
        }
        write(list + COUNT, people.len() as u32);
    }
}

extern "win64" fn milliseconds() -> u64 {
    with(|it| it.stage.around.clock)
}

// Who obeys whom.

extern "win64" fn can_rise(actor: usize) -> bool {
    ask(actor, |body| body.can_rise)
}

extern "win64" fn heal(actor: usize) {
    did_to("is healed", actor, &[]);
}

extern "win64" fn bring_back(process: usize, by: usize, magic: usize) {
    let by = with(|it| number(it, by));
    did_to("is brought back", owner_of(process), &[by, id_of(magic).0]);
}

extern "win64" fn die(actor: usize) {
    did_to("dies", actor, &[]);
}

extern "win64" fn collapse(actor: usize, _: usize) {
    did_to("collapses", actor, &[]);
}

extern "win64" fn commander(actor: usize, to: &mut u32) -> *const u32 {
    *to = handle(ask(actor, |body| body.commander));
    to
}

fn set_commander(actor: usize, what: &'static str, commander: Option<usize>, data: &[u32]) {
    did_to(what, actor, data);
    with(|it| {
        let who = it.index(actor);
        it.stage.people[who].body.commander = commander;
    });
}

extern "win64" fn obey(actor: usize, commander: usize, _: usize) {
    let commander = with(|it| it.find(commander));
    set_commander(actor, "obeys", commander, &[commander.map_or(u32::MAX, |who| who as u32)]);
}

extern "win64" fn still_obey(actor: usize, commander: usize, _: usize) {
    let commander = with(|it| number(it, commander));
    did_to("still obeys", actor, &[commander]);
}

extern "win64" fn be_free(actor: usize, _: usize) {
    set_commander(actor, "is free", None, &[]);
}

extern "win64" fn know_commander(_: usize, commander: &u32, actor: usize, _: usize) {
    let commander = of_handle(*commander);
    set_commander(actor, "knows commander", commander, &[commander.map_or(u32::MAX, |who| who as u32)]);
}

extern "win64" fn hand_over(actor: usize, commander: usize) {
    let commander = with(|it| number(it, commander));
    did_to("is handed over", actor, &[commander]);
}

extern "win64" fn forget_command(target: usize, _: usize) {
    did_to("forgets command", target - place::TARGET, &[]);
}

extern "win64" fn keep(_: usize, actor: usize, owner: usize) {
    let owner = with(|it| number(it, owner));
    did_to("is kept", actor, &[owner]);
}

extern "win64" fn let_go(_: usize, actor: usize, owner: usize, _: bool) {
    let owner = with(|it| number(it, owner));
    did_to("is let go", actor, &[owner]);
}

extern "win64" fn send_back(actor: usize, _: bool) -> bool {
    did_to("is sent back", actor, &[]);
    ask(actor, |body| body.commander.is_some())
}

// Who is summoned.

extern "win64" fn ground_under(_: usize, location: usize, actor: usize) -> usize {
    let ground = with(|it| body::ground_under(it.stage.people[it.index(actor)].position));
    clear_location(location);
    set_vector(location, ground);
    location
}

fn clear_location(location: usize) {
    // SAFETY: a `BSPathingLocation`, which has no cell then.
    unsafe { write(location, [0_u64; 6]) };
}

extern "win64" fn radius(actor: usize) -> f32 {
    with(|it| body::radius(it.index(actor)))
}

extern "win64" fn width(base: usize) -> f32 {
    body::width(id_of(base))
}

extern "win64" fn facing(actor: usize) -> f32 {
    ask(actor, |body| body.facing)
}

/// The first place has no number of who stands there, but each stands on another ground.
fn who_stands_at(ground: Vec3) -> usize {
    with(|it| it.stage.people.iter().position(|person| body::ground_under(person.position) == ground))
        .expect("the ground under somebody")
}

extern "win64" fn walk(_: usize, from: usize, to: usize, reached: usize, filter: usize) -> bool {
    const IS_LARGE: usize = 8;
    // SAFETY: the filter has its flag there.
    let is_large: bool = unsafe { read(filter + IS_LARGE) };
    let [x, y, z] = bits_of(vector(to));
    deed("walks", who_stands_at(vector(from)), &[x, y, z, is_large.into()]);
    set_vector(reached, body::walked(vector(to), is_large));
    true
}

extern "win64" fn find_ground(
    _: usize,
    near: usize,
    search_radius: f32,
    radius: f32,
    found: usize,
    avoid: &usize,
) -> bool {
    const AVOID_RADIUS: usize = 0x18;
    let taken = vector(*avoid);
    // SAFETY: a list of one place that is taken.
    let taken_radius: f32 = unsafe { read(*avoid + AVOID_RADIUS) };
    let [x, y, z] = bits_of(vector(near));
    let data = [x, y, z, bits(search_radius), bits(radius), bits(taken_radius)];
    deed("looks for room", who_stands_at(taken), &[&data[..], &bits_of(taken)].concat());
    set_vector(found, body::ground(vector(near)));
    with(|it| it.stage.around.has_ground)
}

/// Places in what shows that somebody comes.
mod arrival {
    pub const OWNER: usize = 0x30;
    pub const ART: usize = 0x80;
    pub const IS_OVER: usize = 0x98;
}

/// Makes what shows that somebody comes, for the effect to whose part `owner` belongs.
extern "win64" fn make_arrival(object: usize, place: usize, owner: usize) -> usize {
    static FUNCTIONS: Table = Table({
        let mut table = [nothing as *const c_void; 0x40];
        table[0] = forget_arrival as *const c_void;
        table[1] = forget_arrival as *const c_void;
        table[0x150 / 8] = end_arrival as *const c_void;
        table[0x1d0 / 8] = begin_arrival as *const c_void;
        table
    });
    // SAFETY: the memory that the game has for it, which has room for 0xa0 bytes. The first two parts of the place go
    // behind what the game looks at.
    unsafe {
        (object as *mut u8).write_bytes(0, 0xa0);
        write(object, FUNCTIONS.0.as_ptr());
        write(object + arrival::OWNER, owner);
    }
    with(|it| {
        it.parts.arrivals.push(object);
        it.arrival_place = vector(place);
        show_state(it);
    });
    object
}

extern "win64" fn forget_arrival(object: usize) {
    with(|it| it.parts.arrivals.retain(|&other| other != object));
}

extern "win64" fn begin_arrival(object: usize) {
    const PART_OF_EFFECT: usize = 0x10;
    let place = with(|it| it.arrival_place);
    // SAFETY: the effect to which the owner belongs, which has its target.
    let target: usize = unsafe { read(read::<usize>(object + arrival::OWNER) - PART_OF_EFFECT + 0x58) };
    did_to("arrives", target - place::TARGET, &bits_of(place));
}

extern "win64" fn end_arrival(_: usize) {
    deed("arrival ends", 0, &[]);
}

extern "win64" fn show_arrival(_: usize, _: usize) {
    deed("arrival shows", 0, &[]);
}

fn show_state(it: &Theirs) {
    let state = it.stage.around.arrival;
    for &object in &it.parts.arrivals {
        // SAFETY: what `make_arrival` made.
        unsafe {
            write(object + arrival::ART, if state == Arrival::Loading { 0 } else { SOMETHING });
            write(object + arrival::IS_OVER, state == Arrival::Over);
        }
    }
}

/// `NEW_REFR_DATA`, as far as the test looks at it.
#[repr(C)]
struct NewReference {
    functions: usize,
    place: [f32; 3],
    rotation: [f32; 3],
    base: usize,
}

extern "win64" fn summon<'a>(_: usize, to: &'a mut u32, new: &NewReference) -> &'a u32 {
    let data = [[id_of(new.base).0].as_slice(), &bits_of(new.place.into()), &bits_of(new.rotation.into())].concat();
    *to = handle(with(|it| it.stage.place_creature(&data)));
    to
}

extern "win64" fn come_near(_: usize, is_gone: &mut bool) -> usize {
    *is_gone = false;
    0
}

extern "win64" fn is_ridden(actor: usize) -> bool {
    ask(actor, |body| body.is_ridden)
}

extern "win64" fn appear(actor: usize) {
    did_to("appears", actor, &[]);
}

extern "win64" fn process_level(actor: usize) -> u32 {
    u32::from(!ask(actor, |body| body.has_process_near))
}

extern "win64" fn fade_away(_: usize, actor: usize) {
    did_to("fades away", actor, &[]);
}

extern "win64" fn remove(actor: usize, _: bool) {
    did_to("is removed", actor, &[]);
}

// Hazards.

/// `Hazard::SpawnData`.
#[repr(C)]
struct NewHazard {
    hazard: usize,
    cell: usize,
    place: [f32; 3],
    normal: [f32; 3],
    direction: [f32; 3],
    cause: usize,
    duration: f32,
    radius: f32,
    magnitude: f32,
    comes_always: bool,
    lasts: bool,
    ignores_others: bool,
}

extern "win64" fn spill(new: &NewHazard) -> usize {
    assert!(new.comes_always && new.lasts != new.ignores_others);
    assert_eq!(new.normal, [0.0, 0.0, if new.lasts { 1.0 } else { 0.0 }]);
    with(|it| {
        let owner = it.parts.causes.iter().position(|&cause| cause == new.cause);
        let owner = owner.map_or(u32::MAX, |owner| owner as u32);
        let numbers = [new.magnitude, new.duration, new.radius].map(bits);
        let (place, direction) = (bits_of(new.place.into()), bits_of(new.direction.into()));
        let data = [[id_of(new.hazard).0, owner, new.lasts.into()], numbers, place, direction].concat();
        // The cell of somebody is their address.
        let who = it.index(new.cell);
        it.stage.spill(who, &data).map_or(0, |number| it.parts.hazards[number])
    })
}

const FIRST_HANDLE: u32 = 0x100;

extern "win64" fn handle_of_hazard(to: &mut u32, hazard: usize) -> *const u32 {
    let number = with(|it| it.parts.hazards.iter().position(|&other| other == hazard));
    *to = number.map_or(0, |number| FIRST_HANDLE + number as u32);
    to
}

extern "win64" fn find_hazard(handle: &u32, to: &mut usize) -> bool {
    *to = with(|it| {
        let number = handle.checked_sub(FIRST_HANDLE);
        number.map_or(0, |number| it.parts.hazards[number as usize])
    });
    if *to != 0 {
        // SAFETY: what stands for a hazard, which is counted as people are.
        unsafe { write(*to + place::COUNT, read::<u32>(*to + place::COUNT) + 1) };
    }
    *to != 0
}

extern "win64" fn end_hazard(hazard: usize) {
    let number = with(|it| it.parts.hazards.iter().position(|&other| other == hazard)).expect("a hazard");
    deed("hazard ends", number, &[]);
}

/// Finds the hazard that a save names.
extern "win64" fn load_hazard(loading: &mut Loading<'_>, to: &mut u32) -> bool {
    let mut id = 0;
    original::load_number(loading, &mut id);
    let number = id.wrapping_sub(FIRST_HAZARD);
    *to = if with(|it| (number as usize) < it.parts.hazards.len()) { FIRST_HANDLE + number } else { 0 };
    true
}

/// The main thread starts some effects later. Here it does so at once.
extern "win64" fn start_at_once(_: usize, effect: usize) {
    const START_LATER: usize = 0x90;
    // SAFETY: an effect, which has this function.
    unsafe {
        let start: usize = read(read::<usize>(effect) + START_LATER);
        std::mem::transmute::<usize, unsafe extern "win64" fn(usize)>(start)(effect);
    }
}

/// Who is to blame for a hazard is not saved, so the original has nobody for an effect that only starts after loading.
/// Ours knows them from the effect. Here the original gets them back.
pub fn blame_again(list: usize) {
    const CASTER: usize = 0x38;
    const CAUSE: usize = 0x98;
    /// What an effect has that puts a hazard somewhere.
    const FUNCTIONS: usize = 0x1_42d3_e028;
    // SAFETY: a list of effects, whose class the table of functions tells.
    unsafe {
        for effect in (GameForm { address: list }).array::<usize>(0) {
            let caster: u32 = read(effect + CASTER);
            if read::<usize>(effect) == FUNCTIONS && caster != 0 {
                write(effect + CAUSE, with(|it| it.parts.causes[caster as usize - 1]));
            }
        }
    }
}

extern "win64" fn cause_of(actor: usize) -> usize {
    with(|it| it.parts.causes[it.index(actor)])
}

// Locks, and what comes out of explosions.

extern "win64" fn is_person(target: usize) -> bool {
    with(|it| !it.stage.people[it.index(target - place::TARGET)].is_thing)
}

/// Only people resist magic, as their class does it.
unsafe extern "win64" fn resistance(target: usize, magic: usize, effect: usize, object: usize) -> f32 {
    const OF_PEOPLE: usize = 0x1_40e1_1940;
    // SAFETY: the signature of the original.
    let of_people: unsafe extern "win64" fn(usize, usize, usize, usize) -> f32 =
        unsafe { std::mem::transmute(OF_PEOPLE) };
    // SAFETY: the game called this with the same.
    if is_person(target) { unsafe { of_people(target, magic, effect, object) } } else { 1.0 }
}

/// Only people absorb magic.
unsafe extern "win64" fn absorbs(target: usize, caster: usize, magic: usize, effect: usize) -> bool {
    const OF_PEOPLE: usize = 0x1_40e1_1d30;
    // SAFETY: the signature of the original.
    let of_people: unsafe extern "win64" fn(usize, usize, usize, usize) -> bool =
        unsafe { std::mem::transmute(OF_PEOPLE) };
    // SAFETY: the game called this with the same.
    is_person(target) && unsafe { of_people(target, caster, magic, effect) }
}

/// Whether doors and containers can be in the world. The original asks here whether the kind of record is one of those
/// for things that are in the world, which it never is, so its magic never finds a lock.
extern "win64" fn can_be_placed(_: u32) -> bool {
    true
}

extern "win64" fn lock_of(what: usize) -> usize {
    with(|it| {
        let what = it.index(what);
        it.stage.people[what].body.lock.as_ref().map_or(0, |_| it.parts.locks[what])
    })
}

extern "win64" fn add_lock(what: usize) -> usize {
    with(|it| {
        let what = it.index(what);
        it.stage.deed("is locked", what, &[]);
        let lock = it.parts.locks[what];
        if it.stage.people[what].body.lock.is_none() {
            // SAFETY: the memory of a lock.
            unsafe { (lock as *mut [u8; 0x20]).write([0; 0x20]) };
            it.stage.people[what].body.lock = Some(Lock { level: 0, key: None, flags: 0, failed_tries: 0 });
        }
        lock
    })
}

extern "win64" fn lock_level(what: usize) -> i32 {
    with(|it| it.stage.people[it.index(what)].body.lock.as_ref().map_or(0, body::level_here))
}

extern "win64" fn unlock(what: usize) {
    did_to("is unlocked", what, &[]);
}

/// Finds an explosion, out of which somebody or something came. Gives whether the search goes on.
extern "win64" fn find_explosion(search: usize, _: usize) -> u32 {
    const FOUND: usize = 0x10;
    const CAME_OUT: usize = 0x598;
    thread_local!(static EXPLOSION: usize = zeros(0x600));
    let Some(what) = with(|it| it.stage.around.came_out) else { return 1 };
    let explosion = EXPLOSION.with(|&explosion| explosion);
    // SAFETY: an explosion as far as it is looked at, and where the search keeps it.
    unsafe {
        write(explosion + place::COUNT, 0x1000_u32);
        write(explosion + CAME_OUT, handle(Some(what)));
        write(search + FOUND, explosion);
    }
    0
}

// The way.

extern "win64" fn marker<'a>(_: usize, to: &'a mut u32) -> &'a u32 {
    *to = handle(with(|it| it.stage.around.marker));
    to
}

/// `ClosestQuestTarget`.
#[repr(C)]
struct QuestGoal {
    quest: usize,
    target: usize,
    reference: u32,
}

extern "win64" fn nearest_goal(goal: &mut QuestGoal) -> bool {
    let found = with(|it| it.stage.around.goal);
    *goal = QuestGoal { quest: 0, target: usize::from(found.is_some()), reference: handle(found) };
    found.is_some()
}

extern "win64" fn no_request(request: usize) -> usize {
    // SAFETY: the memory of a request, which has 0x140 bytes and begins with its functions.
    unsafe {
        (request as *mut u8).write_bytes(0, 0x140);
        write(request, NO_FUNCTIONS.0.as_ptr());
    }
    request
}

extern "win64" fn no_solution(solution: usize) -> usize {
    // SAFETY: the memory of a solution, which has 0xb0 bytes.
    unsafe { (solution as *mut u8).write_bytes(0, 0xb0) };
    solution
}

extern "win64" fn ask_for_way(_: usize, _: usize, to: usize) {
    const POSITION_TO_ACTOR: usize = 0xd0;
    did_to("looks for way", to - POSITION_TO_ACTOR, &[]);
}

extern "win64" fn find_way(_: usize, _: usize, solution: &usize) {
    const COUNT: usize = 0xa0;
    with(|it| it.parts.steps = 0);
    let count = with(|it| if it.stage.around.has_way { 2_u32 } else { 1 });
    // SAFETY: the solution has the number of its places there.
    unsafe { write(*solution + COUNT, count) };
}

extern "win64" fn place_on_way(_: usize, _: f32, _: f32, _: bool, _: usize, place: usize) -> bool {
    set_vector(place, body::waypoint(with(|it| it.parts.steps)).0);
    true
}

extern "win64" fn direction_on_way(_: usize, _: f32, direction: usize) -> bool {
    set_vector(direction, body::waypoint(with(|it| it.parts.steps)).1);
    with(|it| it.parts.steps += 1);
    true
}

/// Where the game has the two messages for guides.
const MESSAGES: [usize; 2] = [0x1_4372_e108, 0x1_4372_e120];

/// Writes down that the player reads something about a guide. Gives whether the text is one of these.
pub fn show_message(text: usize) -> bool {
    // SAFETY: two settings with texts.
    let message = MESSAGES.iter().position(|&setting| unsafe { read::<usize>(setting) } == text);
    if let Some(message) = message {
        deed("reads", message, &[]);
    }
    message.is_some()
}

// Time.

extern "win64" fn slow_time(_: usize, strength: f32, for_player: f32) {
    deed("slows time", 0, &[bits(strength), bits(for_player)]);
    with(|it| it.stage.around.slowdown = strength);
}

extern "win64" fn named_sound(_: usize, sound: usize, name: *const std::ffi::c_char) -> usize {
    // SAFETY: a text of the game.
    let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_str().unwrap();
    let begins = match name {
        "MAGShoutSlowTimeActiveLP" => true,
        "MAGShoutSlowTimeOut" => false,
        other => panic!("{other}"),
    };
    deed("sound of time", 0, &[begins.into()]);
    sound
}

// Disguises.

/// What collects the answers of everybody near.
mod question {
    pub const FLAGS: usize = 0x2c;
    pub const IS_SEEN: u32 = 1 << 2;
}

extern "win64" fn look_for_player(question: usize) {
    const COUNT: usize = 8;
    deed("looks for player", 0, &[]);
    match with(|it| it.stage.around.sight) {
        Some(is_seen) => answer(question, is_seen),
        // SAFETY: it is counted there, and the test lets go of it when it has answered.
        None => unsafe {
            write(question + COUNT, read::<u32>(question + COUNT) + 1);
            with(|it| it.parts.asked = Some(question));
        },
    }
}

/// The question that waits for an answer. Whoever takes it has to [answer](answer) it.
pub fn take_question() -> Option<usize> {
    with(|it| it.parts.asked.take())
}

/// Answers a question whether somebody sees the player.
pub fn answer(question: usize, is_seen: bool) {
    const FINISH: usize = 0x1_40c5_b740;
    // SAFETY: the flags of a question, and the signature of what takes the answer.
    unsafe {
        let flags = read::<u32>(question + question::FLAGS) & !question::IS_SEEN;
        write(question + question::FLAGS, flags | if is_seen { question::IS_SEEN } else { 0 });
        std::mem::transmute::<usize, unsafe extern "win64" fn(usize)>(FINISH)(question);
    }
}

extern "win64" fn disguise(_: usize) -> usize {
    with(|it| it.stage.around.disguise.map_or(0, |who| it.people[who]))
}

extern "win64" fn put_on_disguise(_: usize, actor: usize) {
    did_to("is played", actor, &[]);
    with(|it| it.stage.around.disguise = it.find(actor));
}

extern "win64" fn take_off_disguise(_: usize, actor: usize) {
    did_to("is not played", actor, &[]);
    with(|it| {
        if it.stage.around.disguise == it.find(actor) {
            it.stage.around.disguise = None;
        }
    });
}

extern "win64" fn sound_of_failure(_: usize, kind: u32) {
    deed("sound of failure", 0, &[kind]);
}

// Jetpacks.

extern "win64" fn controller(actor: usize) -> usize {
    with(|it| {
        let who = it.index(actor);
        it.stage.people[who].body.motion.map_or(0, |_| it.parts.controllers[who])
    })
}

/// Whose controller something is.
fn controlled(controller: usize) -> usize {
    with(|it| it.parts.controllers.iter().position(|&other| other == controller)).expect("a controller")
}

extern "win64" fn motion_state(context: usize) -> i32 {
    let who = controlled(context - motion::CONTEXT);
    with(|it| state_number(it.stage.people[who].body.motion.expect("a body").state))
}

extern "win64" fn jumps(actor: usize) -> bool {
    ask(actor, |body| body.jumps)
}

extern "win64" fn is_falling(actor: usize) -> bool {
    ask(actor, |body| body.motion.is_some_and(|motion| motion.is_falling))
}

extern "win64" fn fallen(controller: usize) -> f32 {
    let who = controlled(controller);
    with(|it| it.stage.people[who].body.motion.expect("a body").fallen)
}

extern "win64" fn push_up(controller: usize, velocity: usize, seconds: f32) {
    let velocity = vector(velocity);
    assert_eq!([velocity.x, velocity.y], [0.0; 2]);
    deed("is pushed", controlled(controller), &[bits(velocity.z), bits(seconds)]);
}

/// Where somebody is, which the game only asks here if they begin to fall.
extern "win64" fn height_of_fall(controller: usize, place: usize) {
    deed("falls from here", controlled(controller), &[]);
    set_vector(place, Vec3::Z * HEIGHT_OF_FALL);
}

/// The two actions of a jetpack.
static ACTIONS: [u8; 2] = [0, 1];

extern "win64" fn start_action() -> usize {
    (&raw const ACTIONS[0]).expose_provenance()
}

extern "win64" fn stop_action() -> usize {
    (&raw const ACTIONS[1]).expose_provenance()
}

extern "win64" fn begin_action(input: usize, _: u32, actor: usize, action: usize) -> usize {
    // Others, such as getting up, are not written down.
    if action == start_action() {
        did_to("starts thrust", actor, &[]);
    } else if action == stop_action() {
        did_to("stops flying", actor, &[]);
    }
    input
}

extern "win64" fn has_power_armor(actor: usize) -> bool {
    ask(actor, |body| body.has_power_armor)
}

extern "win64" fn drain_rate() -> usize {
    with(|it| it.stage.around.drain_rate.map_or(0, |rate| it.values[&rate]))
}

// Telekinesis.

extern "win64" fn looked_at<'a>(_: usize, to: &'a mut u32) -> &'a u32 {
    *to = handle(with(|it| it.stage.around.looked_at));
    to
}

extern "win64" fn can_be_moved(reference: usize) -> bool {
    reference != 0 && ask(reference, |body| body.can_be_moved)
}

extern "win64" fn drop_all(_: usize) {
    deed("drops all", 0, &[]);
    with(|it| {
        look(it);
        it.stage.around.held = None;
        show_held(it);
    });
}

extern "win64" fn grab(_: usize, reference: usize, _: u32, distance: f32) -> bool {
    did_to("grabs", reference, &[bits(distance)]);
    with(|it| {
        look(it);
        if it.stage.around.can_grab {
            it.stage.around.held = it.find(reference);
            show_held(it);
        }
        it.stage.around.can_grab
    })
}

extern "win64" fn disturb(_: usize, reference: usize) {
    did_to("is disturbed", reference, &[]);
}

extern "win64" fn eyes(_: usize, place: usize, direction: usize) {
    set_vector(place, EYES[0]);
    set_vector(direction, EYES[1]);
}

/// Where something is held, in the units of Havok.
extern "win64" fn held_at(_: usize) -> usize {
    const TO_GAME: usize = 0x1_4378_7bb0;
    thread_local!(static PLACE: usize = zeros(0x10));
    let place = PLACE.with(|&place| place);
    // SAFETY: how many game units make one of Havok.
    set_vector(place, EYES[2] / unsafe { read::<f32>(TO_GAME) });
    place
}

extern "win64" fn havok_world(_: usize) -> usize {
    SOMETHING
}

extern "win64" fn move_held(player: usize) {
    // SAFETY: the player has how far away things are there.
    deed("moves held", 0, &[bits(unsafe { read(player + part::DISTANCE) })]);
}

/// The effect that holds something lets go of it. What it does to a body of Havok is worked out from its numbers.
extern "win64" fn let_fly(effect: &usize, _: usize) -> u32 {
    const BOTH_HANDS: u32 = 1 << 12;
    const PERK: u32 = 24;
    const DAMAGE: [usize; 2] = [0x1_4372_da30, 0x1_4372_da48];
    const THROW: usize = 0x1_4372_d8c8;
    const BOTH_HANDS_THROW: usize = 0x1_4372_da00;
    // SAFETY: the parts of an effect, and settings.
    unsafe {
        let with_both_hands = read::<u32>(*effect + 0x84) & BOTH_HANDS != 0;
        let mut damage = read::<f32>(DAMAGE[usize::from(with_both_hands)]);
        original::ask_perks(PERK, (&raw mut damage).expose_provenance());
        let throws: bool = read(*effect + 0xa8);
        let speed = (read::<f32>(THROW) + read::<f32>(*effect + 0x9c))
            * if with_both_hands { read(BOTH_HANDS_THROW) } else { 1.0 };
        deed("lets fly", 0, &[bits(damage), throws.into(), if throws { bits(speed) } else { 0 }]);
    }
    1
}

// Weapons.

extern "win64" fn weapons(process: usize) -> usize {
    let actor = owner_of(process);
    with(|it| it.parts.weapons[it.index(actor)])
}

extern "win64" fn enchantment(actor: usize, slot: u32) -> usize {
    with(|it| {
        let weapons = &it.stage.people[it.index(actor)].body.weapons;
        let found = weapons.iter().find(|weapon| weapon.0 == slot).and_then(|weapon| weapon.1);
        found.map_or(0, |id| it.magic_address(id))
    })
}

extern "win64" fn enchant(actor: usize, enchantment: usize, slot: u32) {
    with(|it| {
        let who = it.index(actor);
        let enchantment = (enchantment != 0).then(|| id_of(enchantment));
        // The original also does it where nobody holds anything.
        if it.stage.people[who].body.weapons.iter().any(|weapon| weapon.0 == slot) {
            it.stage.enchant_slot(who, slot, enchantment);
        }
    });
}

/// What stands for the slot of a hand, which the original numbers from the left one.
extern "win64" fn slot_of_hand(_: usize, hand: u32) -> usize {
    hand as usize + 1
}

/// The number of the slot of a hand. The right one comes first here.
extern "win64" fn number_of_slot(_: usize, to: &mut u32, slot: usize) -> *const u32 {
    *to = if slot == 1 { 1 } else { 0 };
    to
}

/// Somebody who obeys is known as soon as the effect is in a list. The original does this again when the effect is
/// worked out anew, and then the caster obeys themselves, as the effect works on them.
extern "win64" fn join_command(effect: usize, target: usize) {
    const COMMANDED: usize = 0x98;
    const JOIN: usize = 0x1_40c4_ea50;
    // SAFETY: an effect that has somebody who obeys, and the signature of what all effects do.
    unsafe {
        if read::<u32>(effect + COMMANDED) == 0 {
            write(effect + COMMANDED, handle(with(|it| it.find(target - place::TARGET))));
        }
        std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(JOIN)(effect, target);
    }
}

/// A table of functions that do nothing.
struct Table([*const c_void; 0x40]);
// SAFETY: these are addresses of functions.
unsafe impl Sync for Table {}
static NO_FUNCTIONS: Table = Table([nothing as *const c_void; 0x40]);

fn handle(who: Option<usize>) -> u32 {
    who.map_or(0, |who| who as u32 + 1)
}

/// The functions of an actor that kinds of effects need.
pub const OF_ACTOR: [(usize, *const c_void); 14] = [
    (0x68, nothing as *const c_void),
    (0x140, remove as *const c_void),
    (0x308, stop_talking as *const c_void),
    (0x328, nothing as *const c_void),
    (0x330, cause_of as *const c_void),
    (0x458, model as *const c_void),
    (0x460, model as *const c_void),
    (0x558, nothing as *const c_void),
    (0x638, facing as *const c_void),
    (0x738, eyes as *const c_void),
    (0x740, set_refraction as *const c_void),
    (0x7d8, end_refraction as *const c_void),
    (0x7e0, set_opacity as *const c_void),
    (0x800, stop_fighting as *const c_void),
];

/// The same for the part of them that magic hits.
pub const OF_TARGET: [(usize, *const c_void); 4] = [
    (0x18, is_person as *const c_void),
    (0x28, forget_command as *const c_void),
    (0x40, resistance as *const c_void),
    (0x60, absorbs as *const c_void),
];

/// Cuts all kinds of effects off from everything around them.
pub fn prepare(game: &mut Game) {
    const FUNCTIONS: [(usize, *const c_void); 108] = [
        (0x1_4108_4dc0, make_peace as *const c_void),
        (0x1_40d9_7220, is_fleeing as *const c_void),
        (0x1_40e7_2bb0, flight as *const c_void),
        (0x1_40d8_92e0, stop_fleeing as *const c_void),
        (0x1_40d9_a020, forget_fear as *const c_void),
        (0x1_40df_f960, fights_player as *const c_void),
        (0x1_40db_6020, is_undead as *const c_void),
        (0x1_40db_6060, is_human as *const c_void),
        (0x1_40d7_4000, set_ghost as *const c_void),
        (0x1_4066_0220, stagger as *const c_void),
        (0x1_40da_6a40, nothing as *const c_void),
        (0x1_40d8_fc20, can_be_disarmed as *const c_void),
        (0x1_40d5_dcf0, disarm as *const c_void),
        (0x1_40e0_3ea0, nothing as *const c_void),
        (0x1_40d8_9dd0, can_fall as *const c_void),
        (0x1_40d8_a160, nothing as *const c_void),
        (0x1_40d5_97d0, paralyze as *const c_void),
        (0x1_40e1_5540, soul as *const c_void),
        (0x1_40d7_1fa0, is_essential as *const c_void),
        (0x1_40e1_4c70, ward_limit as *const c_void),
        (0x1_40e1_4c90, set_ward_limit as *const c_void),
        (0x1_427d_7010, set_darkness as *const c_void),
        (0x1_403f_8d10, is_lit as *const c_void),
        (0x1_403f_8d60, nothing as *const c_void),
        (0x1_40c6_20b0, node_for_light as *const c_void),
        (0x1_4032_0a60, light_up as *const c_void),
        (0x1_40d5_f8f0, put_out as *const c_void),
        (0x1_40eb_3dd0, set_light_target as *const c_void),
        (0x1_4281_1700, yes as *const c_void),
        (0x1_4280_fd90, nothing as *const c_void),
        (0x1_40f1_07f0, people_within as *const c_void),
        (0x1_40c7_3b00, can_rise as *const c_void),
        (0x1_40d7_a370, heal as *const c_void),
        (0x1_40e4_7d30, bring_back as *const c_void),
        (0x1_40e4_7c70, nothing as *const c_void),
        (0x1_40d6_fd00, nothing as *const c_void),
        (0x1_40d5_a260, nothing as *const c_void),
        (0x1_40d5_9fc0, nothing as *const c_void),
        (0x1_40e1_5620, nothing as *const c_void),
        (0x1_401e_4420, nothing as *const c_void),
        (0x1_40d7_8330, die as *const c_void),
        (0x1_40d7_0010, collapse as *const c_void),
        (0x1_40da_2610, commander as *const c_void),
        (0x1_40e1_4eb0, obey as *const c_void),
        (0x1_40e1_4fa0, still_obey as *const c_void),
        (0x1_40e1_51d0, be_free as *const c_void),
        (0x1_40e7_7ba0, know_commander as *const c_void),
        (0x1_40e1_5250, hand_over as *const c_void),
        (0x1_4018_bf80, keep as *const c_void),
        (0x1_4018_c160, let_go as *const c_void),
        (0x1_40e1_5360, send_back as *const c_void),
        (0x1_4076_8570, ground_under as *const c_void),
        (0x1_40d8_64d0, radius as *const c_void),
        (0x1_4032_51c0, width as *const c_void),
        (0x1_4248_de30, walk as *const c_void),
        (0x1_4076_ca50, find_ground as *const c_void),
        (0x1_40d7_1b70, nothing as *const c_void),
        (0x1_40c8_68f0, make_arrival as *const c_void),
        (0x1_40f0_d920, nothing as *const c_void),
        (0x1_40c8_7320, show_arrival as *const c_void),
        (0x1_4040_f290, nothing as *const c_void),
        (0x1_4011_40b0, summon as *const c_void),
        (0x1_4040_c060, nothing as *const c_void),
        (0x1_40d8_c020, come_near as *const c_void),
        (0x1_4065_cb60, nothing as *const c_void),
        (0x1_40e3_7ec0, nothing as *const c_void),
        (0x1_404d_e3d0, is_ridden as *const c_void),
        (0x1_40e1_4d30, appear as *const c_void),
        (0x1_40db_8920, process_level as *const c_void),
        (0x1_40e4_4c50, fade_away as *const c_void),
        (0x1_40d5_b420, nothing as *const c_void),
        (0x1_4000_ab60, find_by_handle as *const c_void),
        (0x1_40fb_b520, spill as *const c_void),
        (0x1_40fb_b810, end_hazard as *const c_void),
        (0x1_40c5_ee30, handle_of_hazard as *const c_void),
        (0x1_40c5_f0e0, find_hazard as *const c_void),
        (0x1_40d5_91d0, start_at_once as *const c_void),
        (0x1_4069_9cc0, nothing as *const c_void),
        (0x1_40ea_71a0, marker as *const c_void),
        (0x1_40c5_daf0, nearest_goal as *const c_void),
        (0x1_4077_b570, no_request as *const c_void),
        (0x1_40da_f050, ask_for_way as *const c_void),
        (0x1_4249_c410, no_solution as *const c_void),
        (0x1_4249_c4f0, nothing as *const c_void),
        (0x1_4248_c870, find_way as *const c_void),
        (0x1_4249_df60, place_on_way as *const c_void),
        (0x1_4249_e0b0, direction_on_way as *const c_void),
        (0x1_40fe_39f0, slow_time as *const c_void),
        (0x1_41ac_a530, named_sound as *const c_void),
        (0x1_405d_3ad0, nothing as *const c_void),
        (0x1_40f5_f710, look_for_player as *const c_void),
        (0x1_40da_a3a0, nothing as *const c_void),
        (0x1_40eb_7bf0, disguise as *const c_void),
        (0x1_40eb_7a80, put_on_disguise as *const c_void),
        (0x1_40eb_7b40, take_off_disguise as *const c_void),
        (0x1_40eb_0ab0, sound_of_failure as *const c_void),
        (0x1_40d7_3a00, controller as *const c_void),
        (0x1_416a_60d0, motion_state as *const c_void),
        (0x1_40d7_29f0, is_falling as *const c_void),
        (0x1_41d9_9310, fallen as *const c_void),
        (0x1_41d9_a6c0, push_up as *const c_void),
        (0x1_4081_a1c0, height_of_fall as *const c_void),
        (0x1_401d_5090, start_action as *const c_void),
        (0x1_401d_50b0, stop_action as *const c_void),
        (0x1_401d_5080, nothing as *const c_void),
        (0x1_4016_a990, begin_action as *const c_void),
        (0x1_4016_a880, nothing as *const c_void),
        (0x1_40f1_e880, nothing as *const c_void),
    ];
    const MORE: [(usize, *const c_void); 24] = [
        (0x1_409c_c980, has_power_armor as *const c_void),
        (0x1_401e_2c90, drain_rate as *const c_void),
        (0x1_40aa_5400, nothing as *const c_void),
        (0x1_40aa_6be0, nothing as *const c_void),
        (0x1_41b2_d300, nothing as *const c_void),
        (0x1_41b2_d3a0, nothing as *const c_void),
        (0x1_41ac_8040, nothing as *const c_void),
        (0x1_41ac_8110, nothing as *const c_void),
        (0x1_41ac_88c0, nothing as *const c_void),
        (0x1_41ac_8150, nothing as *const c_void),
        (0x1_409d_deb0, looked_at as *const c_void),
        (0x1_40c7_3930, can_be_moved as *const c_void),
        (0x1_41d8_ce70, nothing as *const c_void),
        (0x1_40ea_ff80, drop_all as *const c_void),
        (0x1_40ea_ea50, grab as *const c_void),
        (0x1_4009_77e0, disturb as *const c_void),
        (0x1_41dc_20e0, held_at as *const c_void),
        (0x1_403b_49a0, havok_world as *const c_void),
        (0x1_40ea_f6b0, move_held as *const c_void),
        (0x1_40c8_97b0, let_fly as *const c_void),
        (0x1_40e7_ace0, nothing as *const c_void),
        (0x1_40e7_ad00, weapons as *const c_void),
        (0x1_40e1_0f10, enchantment as *const c_void),
        (0x1_40e1_0ea0, enchant as *const c_void),
    ];
    const LAST: [(usize, *const c_void); 15] = [
        (0x1_40c5_e210, load_hazard as *const c_void),
        (0x1_40e1_3c90, nothing as *const c_void),
        (0x1_40e1_1710, slot_of_hand as *const c_void),
        (0x1_403f_e540, number_of_slot as *const c_void),
        (0x1_403f_3850, can_be_placed as *const c_void),
        (0x1_4047_fee0, lock_of as *const c_void),
        (0x1_4047_fd20, add_lock as *const c_void),
        (0x1_403e_dba0, nothing as *const c_void),
        (0x1_4047_ffb0, lock_level as *const c_void),
        (0x1_4047_ffe0, unlock as *const c_void),
        (0x1_40c7_f760, find_explosion as *const c_void),
        (0x1_40c5_8140, join_command as *const c_void),
        (0x1_40d7_2930, jumps as *const c_void),
        (0x1_40e7_9ae0, nothing as *const c_void),
        (0x1_40da_9650, nothing as *const c_void),
    ];
    for (address, function) in FUNCTIONS.into_iter().chain(MORE).chain(LAST) {
        // SAFETY: the stand-ins take the arguments of the originals that they look at. Tests of this program do not
        // need the originals.
        unsafe { game.replace(address, function) };
    }
    /// The entry for `GetTickCount64` in the table of imports.
    const CLOCK: usize = 0x1_42c1_7510;
    // SAFETY: the address of a function of Windows.
    unsafe { *game.global::<usize>(CLOCK) = milliseconds as *const c_void as usize };
}

/// The singletons that the game only hands on, or looks at the fields of, which are all 0.
/// What knows all explosions.
const EXPLOSIONS: usize = 0x1_45a6_ad70;
const SINGLETONS: [usize; 9] = [
    0x1_458c_ee98,
    0x1_458e_2a30,
    0x1_458e_2b30,
    0x1_45ac_64f0,
    0x1_458d_0888,
    0x1_458c_d038,
    0x1_459d_9dc8,
    0x1_45a5_fa60,
    EXPLOSIONS,
];

/// How many lights from magic there are, which the game counts itself.
pub const LIGHT_COUNT: usize = 0x1_45a6_a490;

/// Gives people what their effects look at.
pub fn begin(game: &Game, people: &[usize], stage: &Stage) {
    const SPEED: usize = 0x1_4384_57d0;
    const PROCESSES: usize = 0x1_458c_ee98;
    let parts = Parts {
        controllers: people.iter().map(|_| zeros(0x400)).collect(),
        weapons: people.iter().map(|_| zeros(0x20)).collect(),
        causes: people.iter().map(|_| zeros(0x40)).collect(),
        locks: people.iter().map(|_| zeros(0x20)).collect(),
        hazards: (0..stage.around.hazards.len() as u32).map(make_hazard).collect(),
        ..Parts::default()
    };
    // SAFETY: pointers and numbers of the game. A process list has handles of everybody near and their number.
    unsafe {
        for &cause in &parts.causes {
            // The game must never think that nobody needs them any more.
            write(cause + 8, 0x1000_u32);
        }
        for singleton in SINGLETONS {
            *game.global::<usize>(singleton) = zeros(0x1000);
        }
        let explosions = *game.global::<usize>(EXPLOSIONS);
        write(explosions + 0x10, zeros(8));
        write(explosions + 0x20, 1_u32);
        let processes = *game.global::<usize>(PROCESSES);
        let handles = zeros(0x20);
        for who in 0..people.len() {
            write(handles + 4 * who, who as u32 + 1);
        }
        write(processes + 0x40, handles);
        write(processes + 0x50, people.len() as u32);
        *game.global::<i32>(LIGHT_COUNT) = 0;
        *game.global::<f32>(SPEED) = 1.0;
    }
    with(|it| it.parts = parts);
}

fn make_hazard(number: u32) -> usize {
    let hazard = zeros(0x40);
    // SAFETY: what the game looks at of a hazard: its number, and how many need it.
    unsafe {
        write(hazard + place::ID, FIRST_HAZARD + number);
        write(hazard + place::COUNT, 0x1_u32);
    }
    hazard
}

/// Writes what the game reads itself out of people and the player.
pub fn show(it: &Theirs) {
    const SPEED: usize = 0x1_4384_57d0;
    const SLOWDOWN: usize = 0x84;
    const TIME: usize = 0x1_458e_2a30;
    show_state(it);
    show_held(it);
    // SAFETY: places in actors, in what moves them, and in the player, and numbers of the game.
    unsafe {
        write(SPEED, it.stage.around.speed);
        write(read::<usize>(TIME) + SLOWDOWN, it.stage.around.slowdown);
        for (who, (&actor, person)) in it.people.iter().zip(&it.stage.people).enumerate() {
            let body = &person.body;
            write(actor + part::ANGLE, [0.0, 0.0, body.facing]);
            write(actor + part::MODEL_STATE, if body.is_whole { 2_u8 } else { 1 });
            let state = u32::from(body.staggers) << 9 | if body.has_weapon_out { 3 << 1 } else { 1 << 1 };
            write(actor + part::STATE, state);
            write(actor + part::ENEMY, handle(body.enemy));
            write(actor + part::COMBAT, if person.is_fighting { SOMETHING } else { 0 });
            let flags = read::<u32>(actor + place::FLAGS) & !MARK_OF_REMOVED;
            write(actor + place::FLAGS, flags | if body.is_removed { MARK_OF_REMOVED } else { 0 });
            let controller = it.parts.controllers[who];
            write(controller + motion::FALL_HEIGHT, body.fall.0);
            write(controller + motion::FALL_TIME, body.fall.1);
            if let Some(motion) = body.motion {
                write(controller + VELOCITY, motion.climb / read::<f32>(VELOCITY_TO_GAME));
            }
            show_weapons(it.parts.weapons[who], &body.weapons);
            if let Some(shown) = &body.lock {
                let at = it.parts.locks[who];
                write(at + lock::LEVEL, shown.level);
                write(at + lock::KEY, shown.key.map_or(0, |key| key.id.0 as usize));
                write(at + lock::FLAGS, shown.flags);
                write(at + lock::TRIES, shown.failed_tries);
            }
        }
    }
}

/// How fast somebody moves up, in the units of Havok, and how many game units make one.
const VELOCITY: usize = 0x168;
const VELOCITY_TO_GAME: usize = 0x1_4378_6ec4;

/// Writes a list of weapons as `EquippedItemArray` has them.
///
/// # Safety
///
/// The list must have been made for it.
unsafe fn show_weapons(list: usize, weapons: &[(u32, Option<FormId>)]) {
    const SIZE: usize = 0x28;
    const SLOT: usize = 0x18;
    static WEAPON: [u8; 0x20] = {
        let mut form = [0; 0x20];
        form[0x1a] = 0x2b;
        form
    };
    // SAFETY: the caller vouches for the list, which gets new memory if it has none.
    unsafe {
        if read::<usize>(list) == 0 {
            write(list, zeros(SIZE * 4));
        }
        let data: usize = read(list);
        for (at, (slot, _)) in weapons.iter().enumerate() {
            write(data + SIZE * at, WEAPON.as_ptr());
            write(data + SIZE * at + SLOT, *slot);
        }
        write(list + 0x10, weapons.len() as u32);
    }
}

fn show_held(it: &Theirs) {
    /// A list of one spring that holds some body.
    fn springs() -> usize {
        thread_local!(static SPRINGS: usize = {
            let (list, spring) = (zeros(8), zeros(0x20));
            // SAFETY: memory of this size.
            unsafe { write(list, spring) };
            list
        });
        SPRINGS.with(|&springs| springs)
    }
    let Some(player) = it.stage.player.map(|player| it.people[player]) else { return };
    let around = &it.stage.around;
    // SAFETY: places in the player.
    unsafe {
        write(player + part::SPRINGS, springs());
        write(player + part::SPRING_COUNT, u32::from(around.held.is_some()));
        write(player + part::GRABBED, handle(around.held));
        write(player + part::GRAB_KIND, 2_u32);
        write(player + part::DISTANCE, around.hold.distance);
        write(player + part::REACH, around.hold.reach);
        write(player + part::LIGHT_TARGET, handle(around.light_target));
    }
}

/// Takes over what the game wrote into people and the player.
pub fn look(it: &mut Theirs) {
    // SAFETY: places in what moves people, and in the player.
    unsafe {
        for (who, &controller) in it.parts.controllers.iter().enumerate() {
            let fall = (read(controller + motion::FALL_HEIGHT), read(controller + motion::FALL_TIME));
            it.stage.people[who].body.fall = fall;
            let at = it.parts.locks[who];
            if let Some(seen) = &mut it.stage.people[who].body.lock {
                let key: usize = read(at + lock::KEY);
                *seen = Lock {
                    level: read(at + lock::LEVEL),
                    key: (key != 0).then(|| Link::new(FormId(key as u32))),
                    flags: read(at + lock::FLAGS),
                    failed_tries: read(at + lock::TRIES),
                };
            }
        }
        if let Some(player) = it.stage.player {
            it.stage.around.hold.distance = read(it.people[player] + part::DISTANCE);
        }
    }
}

/// Gives effects the forms that they work with, where the game did not find them when the test let it read the effects:
/// magic comes after them, and there are no people.
pub fn give_forms(plugins: &Plugins, game: &Game) {
    const ASSOCIATED: usize = 0x78;
    let forms = &plugins.forms;
    for base in forms.magic_effects.iter() {
        let Some(form) = base.data.associated else { continue };
        let found = match base.data.archetype {
            Some(Archetype::Cloak) => forms.spells.get(form.id).map(|spell| plugins.theirs(spell)),
            Some(Archetype::EnhanceWeapon) => forms.enchantments.get(form.id).map(|other| plugins.theirs(other)),
            Some(Archetype::SummonCreature) => {
                let GameForm { address } = game.create_form(Tag(*b"NPC_")).expect("a person");
                // SAFETY: the number of a form.
                unsafe { write(address + place::ID, form.id.0) };
                Some(address)
            }
            _ => None,
        };
        if let Some(found) = found {
            // SAFETY: the place where an effect has what it works with.
            unsafe { write(plugins.theirs(base) + ASSOCIATED, found) };
        }
    }
}
