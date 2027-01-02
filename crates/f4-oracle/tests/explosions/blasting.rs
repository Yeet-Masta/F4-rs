//! The functions that answer the game when something explodes in the [room](super::room), and what the game keeps of it.

use std::{cell::Cell, ffi::c_void};

use f4_core::maths::rotation;
use f4_forms::{FormId, Link};
use f4_gameplay::explosion::{Event, Fade, Mark, Model, Push, Scorch, Sending, State, Thing};
use f4_oracle::game::Game;
use glam::{Mat3, Vec3};

use super::{
    Address, Changes, call,
    people::{body_key, key},
    read,
    room::{
        Done, FIRST_EXPLOSION, LEFT, OBJECTS, PASSING, PEOPLE, PLAYER, SHOT, address_of, form, id, number_of, object,
        room,
    },
    write, zeros,
};

/// Where an explosion has its fields.
pub mod at {
    pub const FLAGS: usize = 0x10;
    pub const ID: usize = 0x14;
    pub const COUNT: usize = 0x28;
    pub const CELL: usize = 0xb8;
    pub const ANGLES: usize = 0xc0;
    pub const PLACE: usize = 0xd0;
    pub const BASE: usize = 0xe0;
    pub const MODEL: usize = 0x520;
    pub const AGE: usize = 0x528;
    pub const SEEN_FOR: usize = 0x52c;
    pub const HEARD_UNTIL: usize = 0x530;
    pub const REACHES_AT: usize = 0x534;
    pub const INNER: usize = 0x538;
    pub const OUTER: usize = 0x53c;
    pub const IMAGE: usize = 0x540;
    pub const FACTOR: usize = 0x544;
    pub const TARGETS: usize = 0x548;
    pub const SOUNDS: usize = 0x558;
    pub const LIGHT: usize = 0x588;
    pub const CASTER: usize = 0x5a8;
    pub const WEAPON: usize = 0x5b0;
    pub const FRAMES: usize = 0x5c0;
    pub const SURFACE: usize = 0x5d0;
    pub const NORMAL: usize = 0x5e0;
    pub const DAMAGE: usize = 0x5f0;
    pub const SCALE: usize = 0x5f4;
    pub const STATE: usize = 0x5f8;
    /// Of chains only.
    pub const EVENTS: usize = 0x600;
    pub const FROM: usize = 0x608;
    pub const PAST: usize = 0x618;
    pub const CURRENT: usize = 0x630;
    pub const TIMER: usize = 0x65c;
    pub const EFFECTIVENESS: usize = 0x660;
    pub const POWER: usize = 0x664;
    pub const WAITS: usize = 0x668;
}

/// The flag of a reference that is taken away.
const TAKEN_AWAY: u32 = 1 << 5;

/// The game's objects that are in the room, for as long as the process runs.
#[derive(Clone, Copy)]
pub struct Stage {
    pub cell: Address,
    pub manager: Address,
    nodes: [Address; BODIES],
    bodies: [Address; BODIES],
    havok: [Address; 2],
    model: Address,
    blast: Address,
    controllers: [Address; 2],
    /// The lists of the nodes of each person's parts.
    parts: [Address; PERSONS],
    limb_bodies: [[Address; PARTS]; PERSONS],
    conditions: [Address; 8],
    part: Address,
    caster: Address,
    splash: Address,
    extra: Address,
    /// A projectile that a chain has sent.
    pub flying: Address,
    under_water: Address,
}

/// The handle of what a chain has sent.
const FLYING: u32 = 90;
const BODIES: usize = 48;
const PARTS: usize = 9;
const PERSONS: usize = 6;
/// The body that only the decal reaches.
const DECAL_BODY: usize = BODIES - 1;
const BODY_SIZE: usize = 0x90;

/// What only these tests write into a node, behind the game's fields: what it belongs to, which part of somebody it is,
/// and which body it has.
const WHOSE: usize = 0x160;
const WHICH_PART: usize = 0x168;
const WHICH_BODY: usize = 0x170;

thread_local! {
    static STAGE: Cell<Option<Stage>> = const { Cell::new(None) };
    /// The last line that was looked along, and the last angle of which a sine was asked for.
    static LINE: Cell<[Vec3; 2]> = const { Cell::new([Vec3::ZERO; 2]) };
    static ANGLE: Cell<f32> = const { Cell::new(0.0) };
    static MARKED: Cell<(Option<Scorch>, Option<Vec3>, u32)> = const { Cell::new((None, None, 0)) };
    static IMPULSE: Cell<(usize, Vec3, f32)> = const { Cell::new((0, Vec3::ZERO, 0.0)) };
}

pub fn stage() -> Stage {
    STAGE.get().expect("the stage is set")
}

/// The explosion whose turn it is.
fn current() -> Address {
    room(|room| room.current.map_or(0, |index| room.explosions[index].address))
}

pub fn vector(place: Address, offset: usize) -> Vec3 {
    Vec3::from_array(read(place, offset))
}

pub fn write_vector(place: Address, offset: usize, vector: Vec3) {
    write(place, offset, vector.extend(0.0).to_array());
}

fn to_game() -> f32 {
    read(TO_GAME, 0)
}

/// The factor from units of physics to those of the game.
pub const TO_GAME: Address = 0x1_45ad_6ce0;

mod answers {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn yes() -> bool {
        true
    }

    pub extern "win64" fn this(object: Address) -> Address {
        object
    }

    pub extern "win64" fn object_of(handle: &u32, place: &mut Address) -> Address {
        *place = address_of(*handle);
        if *place != 0 {
            write(*place, at::COUNT, read::<u32>(*place, at::COUNT) + 1);
        }
        *place
    }

    /// Gives a number to what has none yet, which only explosions do not.
    pub extern "win64" fn make_handle(place: Address, object: Address) -> Address {
        if id(object) == 0 && object != 0 {
            let number = room(|room| {
                let number = FIRST_EXPLOSION + room.explosions.len() as u32;
                room.addresses.insert(number, object);
                number
            });
            write(object, at::ID, number);
            write(object, at::COUNT, 0x200_u32);
        }
        write(place, 0, id(object));
        place
    }

    pub extern "win64" fn handle_of(object: Address, place: Address) -> Address {
        write(place, 0, id(object));
        place
    }

    // How an explosion begins.

    pub extern "win64" fn set_base(reference: Address, base: Address) {
        write(reference, at::BASE, base);
    }

    pub extern "win64" fn add_to_cell(cell: Address, reference: Address) {
        write(reference, at::CELL, cell);
    }

    pub extern "win64" fn set_place(reference: Address, place: Address) {
        write_vector(reference, at::PLACE, vector(place, 0));
    }

    pub extern "win64" fn perks(place: u32, who: Address, number: &mut f32) -> bool {
        assert_eq!(id(who), PLAYER);
        *number = room(|room| room.perks(place, *number));
        true
    }

    pub extern "win64" fn area(effect: Address) -> i32 {
        read(effect, 0x40)
    }

    pub extern "win64" fn is_hostile(effect: Address) -> bool {
        read(effect, 0x44)
    }

    pub extern "win64" fn launch(place: Address, data: Address) -> Address {
        let angles: [f32; 2] = read(data, 0x4c);
        let projectile = id(read(data, 0x18));
        let target = id(read(data, 0x58));
        write(place, 0, 0_u32);
        if target == 0 {
            room(|room| room.ask(Done::Threw { projectile, origin: vector(data, 0), angles }));
            return place;
        }
        // Only chains aim at somebody.
        const HITS_ONLY_TARGET: u8 = 1;
        assert_eq!(read::<u8>(data, 0x98), HITS_ONLY_TARGET);
        let spell = id(read(data, 0x68));
        let sent = Sending {
            projectile: Link::new(FormId(projectile)),
            from: vector(data, 0),
            to: key(target),
            angles,
            power: read(data, 0x84),
            spell: (spell != 0).then(|| Link::new(FormId(spell))),
            source: Some(read(data, 0x70)),
        };
        room(|room| room.event(Event::Sent(sent)));
        write(stage().flying, 0x180, projectile);
        write(place, 0, FLYING);
        place
    }

    // How a chain goes on.

    pub extern "win64" fn person_of(handle: &u32, place: &mut Address) -> Address {
        if PEOPLE.contains(handle) && !room(|room| room.is_there(*handle)) {
            *place = 0;
            return 0;
        }
        object_of(handle, place)
    }

    pub extern "win64" fn flying_of(handle: &u32, place: &mut Address) -> Address {
        *place = if *handle == FLYING { stage().flying } else { 0 };
        if *place != 0 {
            write(*place, at::COUNT, 0x200_u32);
        }
        *place
    }

    pub extern "win64" fn is_beam(flying: Address) -> bool {
        let projectile = read(flying, 0x180);
        room(|room| room.beams.contains(&projectile))
    }

    pub extern "win64" fn height(who: Address) -> f32 {
        room(|room| room.height(id(who)))
    }

    pub extern "win64" fn aim(place: Address, from: Address, target: Address, _: u32, _: f32, _: u32) -> Address {
        let from = vector(from, 0);
        let [heading, pitch] = room(|room| room.aim(from, id(target)));
        write(place, 0, [pitch, 0.0, heading]);
        place
    }

    pub extern "win64" fn is_open(from: Address, who: Address) -> bool {
        let from = vector(from, 0);
        room(|room| {
            room.lines.push((id(who), from));
            room.is_open(id(who))
        })
    }

    pub extern "win64" fn can_attack(owner: Address, who: Address) -> bool {
        room(|room| room.is_enemy(id(who), id(owner)))
    }

    /// Adds everybody near a place to a list of the game, if its filter wants them.
    pub extern "win64" fn people_near(_: Address, place: Address, distance: f32, list: Address, filter: Address) {
        const IS_WANTED: usize = 0x1_40d2_1e00;
        const ADD: usize = 0x1_41b1_0d80;
        const ALLOCATOR: usize = 0x1_42c4_9db8;
        type Add = extern "win64" fn(Address, &[Address; 2], u32, u32) -> i32;
        // SAFETY: the game is where it was built for, as it calls this.
        let is_wanted: extern "win64" fn(Address, Address) -> bool = unsafe { std::mem::transmute(IS_WANTED) };
        // SAFETY: as above.
        let add: Add = unsafe { std::mem::transmute(ADD) };
        let middle = vector(place, 0);
        for who in room(|room| room.people_near(middle, distance)) {
            let person = address_of(who);
            if is_wanted(filter, person) {
                let index = add(list + 0x18, &[ALLOCATOR, list], read(list, 0x10), 8);
                write(read(list, 8), index as usize * 8, person);
                write(person, at::COUNT, read::<u32>(person, at::COUNT) + 1);
            }
        }
    }

    /// Notes whose turn it is.
    pub extern "win64" fn go_on(chain: Address, seconds: f32) {
        const UPDATE: usize = 0x1_40d2_04c0;
        room(|room| room.current = room.explosions.iter().position(|shown| shown.address == chain));
        // SAFETY: the game is where it was built for, as it calls this.
        unsafe { std::mem::transmute::<usize, extern "win64" fn(Address, f32)>(UPDATE)(chain, seconds) };
        room(|room| room.current = None);
    }

    pub extern "win64" fn leave(_: Address, place: Address, data: Address) -> Address {
        let object = Link::new(FormId(id(read(data, 0x20))));
        let number = room(|room| {
            room.event(Event::Placed { object, fades_after: None, is_permanent: true });
            let number = LEFT.start() + room.left % (LEFT.end() - LEFT.start() + 1);
            room.left += 1;
            number
        });
        write(place, 0, number);
        place
    }

    pub extern "win64" fn let_go(_: Address, _: bool) {
        room(|room| {
            let Some((_, Event::Placed { is_permanent, .. })) = room.log.last_mut() else { panic!() };
            *is_permanent = false;
        });
    }

    /// Notes when something fades, and lets the game note it too.
    pub extern "win64" fn let_fade(manager: Address, object: Address, seconds: f32) {
        room(|room| {
            let Some((_, Event::Placed { fades_after, .. })) = room.log.last_mut() else { panic!() };
            *fades_after = Some(seconds);
        });
        let (list, count): (Address, u32) = (read(manager, 0x28), read(manager, 0x38));
        write(list, count as usize * 8, id(object));
        write(list, count as usize * 8 + 4, seconds);
        write(manager, 0x38, count + 1);
    }

    /// Notes whose turn it is.
    pub extern "win64" fn update(explosion: Address, seconds: f32) {
        const UPDATE: usize = 0x1_40fa_c490;
        room(|room| room.current = room.explosions.iter().position(|shown| shown.address == explosion));
        // SAFETY: the game is where it was built for, as it calls this.
        unsafe { std::mem::transmute::<usize, extern "win64" fn(Address, f32)>(UPDATE)(explosion, seconds) };
        room(|room| room.current = None);
    }

    pub extern "win64" fn is_loaded(_: Address, cell: Address) -> bool {
        cell == stage().cell
    }

    // What one sees and hears of it.

    pub extern "win64" fn model(explosion: Address) -> Address {
        let shown = room(|room| {
            let shown = room.explosions.iter().find(|shown| shown.address == explosion).copied();
            shown.map(|shown| room.model(&shown))
        });
        let Some(Model::Ready { blast_radius, seconds, .. }) = shown else { return 0 };
        let Stage { model, blast, controllers, .. } = stage();
        write_vector(model, 0xa0, vector(explosion, at::PLACE));
        write(blast, 0x60, [0.0, blast_radius.unwrap_or(0.0), 0.0]);
        write(blast, 0x70, blast_radius.is_some());
        write(controllers[1], 0x4c, seconds.unwrap_or(0.0));
        write(controllers[1], 0x70, seconds.is_some());
        model
    }

    pub extern "win64" fn blast_node() -> Address {
        let Stage { blast, .. } = stage();
        if read(blast, 0x70) { blast } else { 0 }
    }

    pub extern "win64" fn controllers(model: Address) -> Address {
        let Stage { controllers, .. } = stage();
        if model != 0 && read(controllers[1], 0x70) { controllers[0] } else { 0 }
    }

    pub extern "win64" fn sequence() -> Address {
        stage().controllers[1]
    }

    pub extern "win64" fn hide(model: Address, is_hidden: bool) {
        let scale = read(model, 0x6c);
        room(|room| room.event(Event::Appeared { scale, is_hidden }));
    }

    pub extern "win64" fn light(light: Address) -> Address {
        room(|room| room.event(Event::Lit(Link::new(FormId(id(light))))));
        object(0x200, &[])
    }

    pub extern "win64" fn camera(_: Address, place: Address) -> bool {
        room(|room| write(place, 0, room.vats_camera.expect("V.A.T.S. runs").to_array()));
        true
    }

    pub extern "win64" fn image_form() -> u32 {
        form::FILLED_IMAGE
    }

    pub extern "win64" fn change_image(modifier: Address, strength: f32) {
        // The number of the one that fills the picture comes instead of an address.
        let event = if modifier == form::FILLED_IMAGE as usize {
            Event::FilledImage
        } else {
            Event::ChangedImage { modifier: Link::new(FormId(id(modifier))), strength }
        };
        room(|room| room.event(event));
    }

    pub extern "win64" fn reaches_at() -> f32 {
        room(|room| room.explosions[room.current.unwrap()].reaches_at)
    }

    pub extern "win64" fn sound_level() -> u32 {
        1
    }

    pub extern "win64" fn notice(_: Address, _: Address, place: Address) {
        assert_eq!(place, current() + at::PLACE);
        room(|room| room.event(Event::Noticed));
    }

    pub extern "win64" fn stop_sounds(explosion: Address) {
        write(explosion, at::SOUNDS + 0x28, 0_u32);
    }

    /// Plays a sound, whose handle is how long it is.
    pub extern "win64" fn play(explosion: Address, sound: Address) -> bool {
        let (works, length) = room(|room| (room.play(id(sound)), room.milliseconds(id(sound))));
        if works {
            let count: u32 = read(explosion, at::SOUNDS + 0x28);
            if count == 0 {
                write(explosion, at::SOUNDS, 0_u32);
                write(explosion, at::SOUNDS + 8, zeros(0x40));
            }
            write(read(explosion, at::SOUNDS + 8), count as usize * 8, u64::from(length));
            write(explosion, at::SOUNDS + 0x28, count + 1);
        }
        works
    }

    pub extern "win64" fn look_at_sounds(_: Address, all_known: &Address) {
        let is_known = room(|room| room.knows_sounds(&room.explosions[room.current.unwrap()]));
        write(*all_known, 0, is_known);
    }

    pub extern "win64" fn length(sound: &u64) -> u64 {
        *sound
    }

    pub extern "win64" fn shake(strength: f32) {
        room(|room| room.event(Event::Shook(strength)));
    }

    pub extern "win64" fn water_level(_: Address, place: Address, level: &mut f32) -> bool {
        let found = room(|room| room.water_level(vector(place, 0)));
        *level = found.unwrap_or(*level);
        found.is_some()
    }

    pub extern "win64" fn bodies_at(_: Address, _: Address, collector: Address) {
        let middle = vector(current(), at::PLACE);
        let hits = room(|room| room.bodies_at(middle));
        collect(collector, hits.into_iter().map(|body| Met { body, ..Met::default() }));
    }

    pub extern "win64" fn is_water(reference: Address) -> bool {
        room(|room| room.is_water(id(reference)))
    }

    pub extern "win64" fn sine(sine: &mut f32, cosine: &mut f32, angle: f32) {
        ANGLE.set(angle);
        (*sine, *cosine) = angle.sin_cos();
    }

    pub extern "win64" fn splash(
        _: Address,
        _: f32,
        particles: Address,
        _: Address,
        place: Address,
        scale: f32,
    ) -> Address {
        assert_eq!(particles, stage().splash);
        let event = Event::Splashed { place: vector(place, 0), scale, angle: -ANGLE.get() };
        room(|room| room.event(event));
        0
    }

    pub extern "win64" fn debris(_: Address, _: Address, _: Address, _: Address, radius: f32, lift: f32) {
        assert_eq!(radius.to_bits(), read::<u32>(current(), at::OUTER));
        room(|room| room.event(Event::ThrewDebris { lift }));
    }

    pub extern "win64" fn reflect() -> u32 {
        room(|room| room.event(Event::Reflected));
        0
    }

    // Whom it reaches.

    pub extern "win64" fn havok(_: Address) -> Address {
        stage().havok[0]
    }

    #[derive(Clone, Copy, Default)]
    struct Met {
        body: usize,
        place: Vec3,
        normal: Vec3,
        distance: f32,
        is_inside: bool,
    }

    /// Writes hits into a list that is as the game's collectors have it.
    fn collect(collector: Address, hits: impl ExactSizeIterator<Item = Met>) {
        const SIZE: usize = 0x60;
        let count = hits.len();
        let list = zeros(count * SIZE);
        for (index, hit) in hits.enumerate() {
            write_hit(list + index * SIZE, hit);
        }
        write(collector, 0x20, list);
        write(collector, 0x28, count as u32);
    }

    fn write_hit(place: Address, hit: Met) {
        let layer = room(|room| room.bodies.get(hit.body).map_or(1, |body| body.ours.layer));
        write_vector(place, 0, hit.place);
        write_vector(place, 0x10, hit.normal);
        write(place, 0x20, hit.distance);
        write(place, 0x40, hit.body as u32);
        // Other bits are about groups.
        write(place, 0x4c, layer | 0x4680);
        write(place, 0x48, hit.body as u32);
        write(place, 0x5c, if hit.is_inside { 4 } else { 0 });
    }

    pub extern "win64" fn touch(_: Address, _: Address, _: Address, collector: Address) {
        let (middle, radius) = (vector(current(), at::PLACE), read(current(), at::OUTER));
        let hits = room(|room| {
            let touched = room.touched(middle, radius, to_game());
            let hit = |(body, distance): (usize, f32)| {
                let here = &room.bodies[body];
                Met { body, place: here.place, normal: here.ours.normal, distance, is_inside: false }
            };
            touched.into_iter().map(hit).collect::<Vec<_>>()
        });
        collect(collector, hits.into_iter());
    }

    pub extern "win64" fn node_of_body(_: Address, body: u32) -> Address {
        stage().nodes[body as usize]
    }

    pub extern "win64" fn collision_of_body(_: Address, body: &u32) -> Address {
        stage().bodies[*body as usize]
    }

    pub extern "win64" fn reference_of_body(_: Address, body: u32) -> Address {
        reference_of_node(stage().nodes[body as usize])
    }

    /// Nodes have the number of what they belong to here.
    pub extern "win64" fn reference_of_node(node: Address) -> Address {
        if node == 0 { 0 } else { address_of(read(node, WHOSE)) }
    }

    fn body_of(collision: Address) -> usize {
        read::<u32>(collision, 0x70) as usize
    }

    pub extern "win64" fn is_ghost(who: Address) -> bool {
        room(|room| room.is_ghost(id(who)))
    }

    pub extern "win64" fn can_hurt(owner: Address, who: Address) -> bool {
        room(|room| room.can_be_hurt_by(id(who), id(owner)))
    }

    pub extern "win64" fn is_trigger(collision: Address) -> bool {
        room(|room| room.bodies[body_of(collision)].ours.is_trigger)
    }

    pub extern "win64" fn is_fixed(collision: Address) -> bool {
        room(|room| !room.bodies[body_of(collision)].ours.is_movable)
    }

    /// The body of a part of somebody.
    pub extern "win64" fn limb_body(collision: Address) -> Address {
        read(collision, 0x78)
    }

    /// The limb that a node belongs to. Its node knows whose it is, and which part.
    pub extern "win64" fn limb_of_node(_: Address, node: Address) -> i32 {
        let [who, part]: [u32; 2] = read(node, WHICH_PART);
        room(|room| room.limb(who, part).limb.map_or(-1, i32::from))
    }

    pub extern "win64" fn part_of_body(_: Address, limb: i32) -> Address {
        if limb < 0 {
            return 0;
        }
        let Stage { part, conditions, .. } = stage();
        let has_condition = room(|room| !room.is(23, limb as u32, 6));
        write(part, 0x100, if has_condition { conditions[limb as usize / 2] } else { 0 });
        part
    }

    pub extern "win64" fn begin_query(query: Address) -> Address {
        write(query, 0x20, 1_u8);
        query
    }

    /// Finds the nearest place of one shape, which knows whose it is, and which part.
    pub extern "win64" fn touch_shape(
        _: Address,
        _: Address,
        _: Address,
        _: Address,
        shape: Address,
        _: Address,
        _: Address,
        _: Address,
        _: u32,
        collector: Address,
    ) {
        let [who, part]: [u32; 2] = read(shape, 0x30);
        let distance = room(|room| (!room.is(20, who * 100 + part, 5)).then(|| room.limb(who, part).distance));
        if let Some(distance) = distance {
            write(collector, 0x40, distance);
            write(collector, 0x80, true);
        }
    }

    // What it does to them.

    pub extern "win64" fn hit(reference: &Address) {
        let event = Event::Hit(key(id(*reference)));
        room(|room| room.event(event));
    }

    pub extern "win64" fn bound(reference: Address) -> Address {
        let who = id(reference);
        let model = read::<Address>(reference, 0x900);
        room(|room| room.bound(who)).map_or(0, |(middle, radius)| {
            write(model, 0xb0, [middle.x, middle.y, middle.z, radius]);
            model
        })
    }

    pub extern "win64" fn pose(process: Address) -> Address {
        room(|room| room.pose(read(process, 0x8))).map_or(0, |_| process)
    }

    pub extern "win64" fn bounds_of_pose(process: Address, place: Address) -> bool {
        let [least, most] = room(|room| room.pose(read(process, 0x8))).unwrap();
        write_vector(place, 0, least);
        write_vector(place, 0x10, most);
        true
    }

    pub extern "win64" fn line_to(pick: Address, _: u32, from: Address, to: Address) -> Address {
        write(pick, 0, [0_u128; 14]);
        let [from, to] = [vector(from, 0), vector(to, 0)];
        LINE.set([from, to]);
        pick
    }

    pub extern "win64" fn line_along(pick: Address, _: u32, from: Address, direction: Address, length: f32) -> Address {
        write(pick, 0, [0_u128; 14]);
        LINE.set([vector(from, 0), vector(direction, 0) * length]);
        pick
    }

    /// Looks along the last line. One that goes to somebody has the game's own collector, and the other a plain list.
    pub extern "win64" fn look(_: Address, pick: Address) -> bool {
        const ALL_HITS: usize = 0x1_42c4_cec8;
        let collector: Address = read(pick, 0xd0);
        let functions: Address = read(collector, 0);
        let line @ [from, to] = LINE.get();
        if functions == ALL_HITS {
            let hits = room(|room| {
                room.ask(Done::Looked(line));
                room.look(from + to * 0.5)
            });
            let hit = |(body, normal, is_inside)| Met { body, normal, is_inside, ..Met::default() };
            let count = hits.len();
            collect(collector, hits.into_iter().map(hit).collect::<Vec<_>>().into_iter());
            return count > 0;
        }
        let who = TO.get();
        let hits = room(|room| {
            room.ask(Done::Looked(line));
            room.on_way(who)
        });
        thread_local!(static HIT: Address = zeros(0x60));
        let place = HIT.with(|&hit| hit);
        // SAFETY: the function at this place of the table adds a hit.
        let add: extern "win64" fn(Address, Address) = unsafe { std::mem::transmute(read::<Address>(functions, 0x18)) };
        for (distance, body) in hits {
            write_hit(place, Met { body, distance, ..Met::default() });
            add(collector, place);
        }
        true
    }

    thread_local!(static TO: Cell<u32> = const { Cell::new(0) });

    /// Whether somebody has a shape that walks, which nobody has. This is asked just before the line to them.
    pub extern "win64" fn bound_of_target(reference: Address, _: bool) -> Address {
        TO.set(id(reference));
        bound(reference)
    }

    pub extern "win64" fn part_of_way(_: Address, hit: Address) -> f32 {
        read(hit, 0x20)
    }

    pub extern "win64" fn node_of_hit(_: Address, hit: Address) -> Address {
        stage().nodes[read::<u32>(hit, 0x40) as usize]
    }

    /// Works out the damage with the game's own function, and then what the room says.
    pub extern "win64" fn begin_hit(hit: Address, _: Address, target: Address, explosion: Address, power: f32) {
        const DAMAGE: usize = 0x1_40fa_cf90;
        // SAFETY: the game is where it was built for, as it calls this.
        let damage = unsafe { std::mem::transmute::<usize, extern "win64" fn(Address) -> f32>(DAMAGE) };
        let damage = damage(explosion);
        write(hit, 0x90, room(|room| room.hurt(id(target), damage, power)));
    }

    pub extern "win64" fn cast(_: Address, magic: Address, _: usize, who: Address) {
        let event = Event::Enchanted { who: key(id(who)), magic: Link::new(FormId(id(magic))) };
        room(|room| room.event(event));
    }

    pub extern "win64" fn is_dead(who: Address) -> bool {
        room(|room| room.is_dead(id(who)))
    }

    /// `ActorValueOwner` is a part of the actor.
    const VALUES: usize = 0x58;

    pub extern "win64" fn value(owner: Address, value: Address) -> f32 {
        room(|room| room.value(id(owner - VALUES), id(value)))
    }

    pub extern "win64" fn full_value(owner: Address, value: Address) -> f32 {
        room(|room| room.full_value(id(owner - VALUES), id(value)))
    }

    pub extern "win64" fn is_player(owner: Address) -> bool {
        id(owner - VALUES) == PLAYER
    }

    pub extern "win64" fn knock_down(_: Address, who: Address) {
        room(|room| room.event(Event::KnockedDown(key(id(who)))));
    }

    pub extern "win64" fn damage_thing(what: Address, damage: f32) {
        room(|room| room.event(Event::Damaged { what: key(id(what)), damage }));
    }

    pub extern "win64" fn pieces(what: Address) -> Address {
        let has_pieces = room(|room| room.has_pieces(id(what)));
        if has_pieces { stage().extra } else { 0 }
    }

    pub extern "win64" fn damage_piece(_: Address, damage: f32, what: Address, node: Address) {
        let body = body_key(read::<u32>(node, WHICH_BODY) + 1);
        room(|room| room.event(Event::DamagedPiece { what: key(id(what)), body, damage }));
    }

    // What it pushes.

    pub extern "win64" fn middle(collision: Address, place: Address) -> bool {
        write_vector(place, 0, room(|room| room.bodies[body_of(collision)].middle));
        true
    }

    pub extern "win64" fn layer(collision: Address, place: Address) -> Address {
        write(place, 0, room(|room| room.bodies[body_of(collision)].ours.layer) | 0x4680);
        place
    }

    pub extern "win64" fn mass(collision: Address) -> f32 {
        room(|room| room.bodies[body_of(collision)].mass)
    }

    pub extern "win64" fn push(collision: Address, impulse: Address) -> bool {
        IMPULSE.set((body_of(collision), vector(impulse, 0), f32::INFINITY));
        true
    }

    /// Bodies are faster than allowed by now.
    pub extern "win64" fn velocity(_: Address, place: Address) -> bool {
        write_vector(place, 0, Vec3::new(0.0, 1.0e6, 0.0));
        true
    }

    pub extern "win64" fn set_velocity(_: Address, place: Address) -> bool {
        let (body, impulse, _) = IMPULSE.get();
        IMPULSE.set((body, impulse, vector(place, 0).length()));
        true
    }

    pub extern "win64" fn spin(_: Address, spin: Address) -> bool {
        let (body, impulse, top_speed) = IMPULSE.get();
        let push = Push { body: body_key(body as u32 + 1), impulse, spin: vector(spin, 0), top_speed };
        room(|room| room.event(Event::Pushed(push)));
        true
    }

    // What it marks.

    pub extern "win64" fn size(reference: Address) -> f32 {
        room(|room| {
            let thing = |body: &&crate::room::Body| body.ours.thing.key().map(number_of) == Some(id(reference));
            room.bodies.iter().find(thing).unwrap().ours.size
        })
    }

    pub extern "win64" fn is_hazard(reference: Address) -> Address {
        if id(reference) == *PASSING.end() { reference } else { 0 }
    }

    pub extern "win64" fn is_inside(hit: Address) -> bool {
        read::<u32>(hit, 0x5c) == 4
    }

    pub extern "win64" fn material_of_shape(_: Address, body: u32) -> u32 {
        let body = if body as usize == DECAL_BODY { MARKED.get().2 } else { body };
        let (_, effect, _) = MARKED.get();
        MARKED.set((None, effect, body));
        room(|room| room.bodies[body as usize].material.map_or(0, |material| material.0))
    }

    /// The decal reaches one body.
    pub extern "win64" fn penetrate(_: Address, _: Address, size: f32, collector: Address) {
        let (_, effect, body) = MARKED.get();
        MARKED.set((Some(Scorch { size, angle: 0.0, quarter: 0 }), effect, body));
        SIZE.set(size);
        collect(collector, [Met { body: DECAL_BODY, ..Met::default() }].into_iter());
    }

    thread_local!(static SIZE: Cell<f32> = const { Cell::new(0.0) });

    pub extern "win64" fn empty_decal(data: Address) -> Address {
        write(data, 0, [0_u128; 14]);
        data
    }

    pub extern "win64" fn decal(_: Address, data: Address) {
        let [width, height]: [f32; 2] = read(data, 0x8c);
        assert_eq!([width, height], [SIZE.get(); 2]);
        let scorch = Scorch { size: width, angle: -ANGLE.get(), quarter: read(data, 0xcc) };
        MARKED.set((Some(scorch), None, MARKED.get().2));
    }

    pub extern "win64" fn effect(_: Address, _: f32, _: Address, direction: Address) -> Address {
        let (decal, _, body) = MARKED.get();
        MARKED.set((decal, Some(vector(direction, 0)), body));
        0
    }

    /// The last thing that happens with a mark.
    pub extern "win64" fn sound_of_impact(_: Address, data: Address) {
        let impact = id(read(data, 0));
        let (decal, effect, body) = MARKED.replace((None, None, 0));
        let [place, normal] = [at::SURFACE, at::NORMAL].map(|place| vector(current(), place));
        room(|room| {
            let material = Link::new(room.bodies[body as usize].material.unwrap());
            let body = body_key(body + 1);
            let impact = Link::new(FormId(impact));
            room.event(Event::Marked(Mark { impact, place, normal, body, material, decal, effect }));
        });
    }

    // How it ends, and what fades.

    pub extern "win64" fn take_away(explosion: Address, _: bool) {
        write(explosion, at::FLAGS, read::<u32>(explosion, at::FLAGS) | TAKEN_AWAY);
        room(|room| room.event(Event::Ended));
    }

    /// The model of something that fades. It is its own model here.
    pub extern "win64" fn fading_model(left: Address) -> Address {
        const IS_LOADING: usize = 0x10a;
        let number = id(left);
        let fade = room(|room| room.fade(number));
        write(left, IS_LOADING, u8::from(fade == Fade::Loading));
        let node: Address = read(left, 0x900);
        // One sees it as long as it is marked as seen, or has not begun to fade.
        let is_marked = fade != Fade::Invisible && number % 2 == 0;
        write(node, 0x108, 1_u32 << 14 | u32::from(is_marked) << 15);
        write(node, 0x1a0, if fade == Fade::Invisible || is_marked { 0.5_f32 } else { 1.0 });
        if matches!(fade, Fade::Loading | Fade::Gone) { 0 } else { node }
    }

    pub extern "win64" fn remove(left: Address) {
        FADES.with_borrow_mut(|fades| fades.push(id(left)));
    }
}

thread_local! {
    /// What was taken away after it had faded.
    pub static FADES: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

const ANSWERED: [(usize, *const c_void); 92] = [
    (0x1_4002_3870, answers::person_of as *const c_void),
    (0x1_4000_ac90, answers::object_of as *const c_void),
    (0x1_4000_ab60, answers::object_of as *const c_void),
    (0x1_40c7_fbc0, answers::object_of as *const c_void),
    (0x1_4000_a8a0, answers::make_handle as *const c_void),
    (0x1_40fb_5cb0, answers::make_handle as *const c_void),
    (0x1_4041_1410, answers::handle_of as *const c_void),
    (0x1_4040_bd40, answers::set_base as *const c_void),
    (0x1_403d_f920, answers::add_to_cell as *const c_void),
    (0x1_4040_c060, answers::set_place as *const c_void),
    (0x1_4056_0d00, answers::perks as *const c_void),
    (0x1_4006_d230, answers::area as *const c_void),
    (0x1_4006_d2f0, answers::is_hostile as *const c_void),
    (0x1_400c_4b50, answers::nothing as *const c_void), // what casts for things
    (0x1_40fc_a260, answers::launch as *const c_void),
    (0x1_403f_8980, answers::nothing as *const c_void), // whether what exploded can move, for its save
    (0x1_41c8_de20, answers::nothing as *const c_void), // asks for the model
    (0x1_4015_d1b0, answers::nothing as *const c_void), // the object as a list
    (0x1_4040_f290, answers::nothing as *const c_void), // the world space
    (0x1_4011_40b0, answers::leave as *const c_void),
    (0x1_4041_15c0, answers::let_go as *const c_void),
    (0x1_400f_73a0, answers::is_loaded as *const c_void),
    (0x1_41c9_3980, answers::blast_node as *const c_void),
    (0x1_41d7_0f30, answers::nothing as *const c_void), // brings the model into physics
    (0x1_41ba_3be0, answers::nothing as *const c_void),
    (0x1_41d7_0a50, answers::nothing as *const c_void),
    (0x1_403f_6880, answers::nothing as *const c_void), // particles
    (0x1_41c0_f840, answers::controllers as *const c_void),
    (0x1_4013_ec10, answers::sequence as *const c_void),
    (0x1_4042_a760, answers::nothing as *const c_void), // starts the animation
    (0x1_41c1_5670, answers::nothing as *const c_void),
    (0x1_41ba_6b50, answers::nothing as *const c_void),
    (0x1_403e_0090, answers::nothing as *const c_void), // puts the model into the cell
    (0x1_4032_0a60, answers::light as *const c_void),
    (0x1_4124_9d70, answers::camera as *const c_void),
    (0x1_40fb_5fd0, answers::image_form as *const c_void),
    (0x1_4039_6840, answers::change_image as *const c_void),
    (0x1_401c_f6d0, answers::reaches_at as *const c_void),
    (0x1_402e_db00, answers::sound_level as *const c_void),
    (0x1_40e3_7ec0, answers::notice as *const c_void),
    (0x1_40fa_fba0, answers::stop_sounds as *const c_void),
    (0x1_40fa_f950, answers::play as *const c_void),
    (0x1_40fb_4100, answers::look_at_sounds as *const c_void),
    (0x1_41ac_8600, answers::length as *const c_void),
    (0x1_4082_dbe0, answers::shake as *const c_void),
    (0x1_403b_4d90, answers::water_level as *const c_void),
    (0x1_4151_f5f0, answers::bodies_at as *const c_void),
    (0x1_4018_a1b0, answers::sine as *const c_void),
    (0x1_4073_4770, answers::splash as *const c_void),
    (0x1_4026_8950, answers::debris as *const c_void),
    (0x1_400d_8290, answers::reflect as *const c_void),
    (0x1_403b_49a0, answers::havok as *const c_void),
    (0x1_414b_2500, answers::nothing as *const c_void), // the locks of physics
    (0x1_414b_2640, answers::nothing as *const c_void),
    (0x1_41d6_d8d0, answers::nothing as *const c_void),
    (0x1_41d6_d8f0, answers::nothing as *const c_void),
    (0x1_41d6_d8b0, answers::nothing as *const c_void),
    (0x1_41d6_d890, answers::nothing as *const c_void),
    (0x1_41db_4a30, answers::nothing as *const c_void), // other lists that follow the same bodies
    (0x1_4151_ff30, answers::touch as *const c_void),
    (0x1_41d8_c5f0, answers::node_of_body as *const c_void),
    (0x1_41d7_f280, answers::collision_of_body as *const c_void),
    (0x1_4063_baf0, answers::reference_of_body as *const c_void),
    (0x1_4040_8580, answers::reference_of_node as *const c_void),
    (0x1_40d7_3f50, answers::is_ghost as *const c_void),
    (0x1_41d8_0870, answers::is_trigger as *const c_void),
    (0x1_41d8_0cd0, answers::is_fixed as *const c_void),
    (0x1_41d7_f660, answers::limb_body as *const c_void),
    (0x1_40d9_cab0, answers::limb_of_node as *const c_void),
    (0x1_40d6_fdc0, answers::this as *const c_void), // the parts of a body are found by the one who has it
    (0x1_4055_f600, answers::part_of_body as *const c_void),
    (0x1_4165_82c0, answers::begin_query as *const c_void),
    (0x1_4157_89e0, answers::touch_shape as *const c_void),
    (0x1_4043_6070, answers::hit as *const c_void),
    (0x1_40e7_8eb0, answers::pose as *const c_void),
    (0x1_41d8_10c0, answers::bounds_of_pose as *const c_void),
    (0x1_40de_2bc0, answers::line_to as *const c_void),
    (0x1_4042_6080, answers::line_along as *const c_void),
    (0x1_41d7_0640, answers::look as *const c_void),
    (0x1_41d7_3040, answers::part_of_way as *const c_void),
    (0x1_41d7_2d40, answers::node_of_hit as *const c_void),
    (0x1_40fb_ee30, answers::begin_hit as *const c_void),
    (0x1_40e7_3f40, answers::knock_down as *const c_void),
    (0x1_403e_f280, answers::damage_thing as *const c_void),
    (0x1_4004_5ee0, answers::pieces as *const c_void),
    (0x1_400c_6fd0, answers::damage_piece as *const c_void),
    (0x1_41d8_07d0, answers::middle as *const c_void),
    (0x1_41d8_0640, answers::layer as *const c_void),
    (0x1_41d8_03e0, answers::mass as *const c_void),
    (0x1_41d7_fe00, answers::push as *const c_void),
    (0x1_41d7_f8a0, answers::velocity as *const c_void),
    (0x1_41d7_f930, answers::set_velocity as *const c_void),
];

const ANSWERED_TOO: [(usize, *const c_void); 39] = [
    (0x1_4002_29c0, answers::make_handle as *const c_void),
    (0x1_40c6_9b80, answers::flying_of as *const c_void),
    (0x1_40d8_66a0, answers::height as *const c_void),
    (0x1_410a_eed0, answers::aim as *const c_void),
    (0x1_40c6_6c50, answers::is_open as *const c_void),
    (0x1_40d9_0600, answers::can_attack as *const c_void),
    (0x1_40f1_08a0, answers::people_near as *const c_void),
    (0x1_40d2_20b0, answers::nothing as *const c_void), // says when a beam arrives
    (0x1_40d2_2300, answers::nothing as *const c_void),
    (0x1_40fc_b6d0, answers::nothing as *const c_void), // lets a beam begin
    (0x1_40d8_9690, answers::handle_of as *const c_void),
    (0x1_40fa_a0b0, answers::let_fade as *const c_void),
    (0x1_41d7_fe90, answers::spin as *const c_void),
    (0x1_41d7_f860, answers::nothing as *const c_void), // the world of a body that is too fast
    (0x1_4040_8390, answers::size as *const c_void),
    (0x1_4040_ee80, answers::is_hazard as *const c_void),
    (0x1_41d8_d220, answers::is_inside as *const c_void),
    (0x1_41d8_c310, answers::material_of_shape as *const c_void),
    (0x1_404b_3580, address_of_material as *const c_void),
    (0x1_401c_f680, answers::yes as *const c_void), // whether one can see a place
    (0x1_40d3_c6b0, answers::nothing as *const c_void),
    (0x1_41da_5830, answers::nothing as *const c_void), // what decals lie on
    (0x1_41da_5b30, answers::penetrate as *const c_void),
    (0x1_4018_2510, answers::yes as *const c_void), // whether something can have a decal
    (0x1_41d8_0d70, answers::yes as *const c_void),
    (0x1_400f_8c40, answers::nothing as *const c_void), // the cell at a place
    (0x1_4018_5a20, answers::empty_decal as *const c_void),
    (0x1_403b_b610, answers::decal as *const c_void),
    (0x1_4073_4560, answers::effect as *const c_void),
    (0x1_40d1_9f20, answers::sound_of_impact as *const c_void),
    (0x1_41b1_58f0, answers::nothing as *const c_void), // the time, so that there always is enough
    (0x1_40e0_0760, answers::nothing as *const c_void), // the last hit of somebody
    (0x1_40e0_06c0, answers::nothing as *const c_void), // the hit itself
    (0x1_40d7_3a00, answers::nothing as *const c_void), // the shape that walks
    (0x1_40d5_b420, answers::nothing as *const c_void), // takes the model away
    (0x1_403f_4da0, answers::nothing as *const c_void), // whether something stays for good
    (0x1_40d2_41c0, answers::nothing as *const c_void), // deletes later
    (0x1_40eb_3400, answers::nothing as *const c_void), // what the player has done
    (0x1_4015_8810, empty_text as *const c_void),
];

extern "win64" fn empty_text() -> Address {
    thread_local!(static EMPTY: Address = zeros(0x40));
    EMPTY.with(|&empty| empty)
}

thread_local! {
    /// Where the game has each material.
    pub static MATERIALS: std::cell::RefCell<std::collections::HashMap<u32, Address>> = std::cell::RefCell::default();
}

extern "win64" fn address_of_material(material: u32) -> Address {
    MATERIALS.with_borrow(|materials| materials.get(&material).copied().unwrap_or(0))
}

/// Something with a number, and maybe with other fields.
pub fn thing(number: u32, size: usize) -> Address {
    let form = object(size, &[]);
    write(form, at::ID, number);
    form
}

/// A reference that is never freed.
fn reference(number: u32, kind: u8, functions: &[(usize, *const c_void)]) -> Address {
    const PARTS: [usize; 2] = [0x20, 0x58];
    let reference = object(0xa00, functions);
    for part in PARTS {
        write(reference, part, read::<Address>(object(8, &[]), 0));
    }
    write(reference, 0x1a, kind);
    write(reference, at::ID, number);
    write(reference, at::COUNT, 0x200_u32);
    write(reference, 0x900, object(0x200, &[(0x30, answers::this as *const c_void)]));
    reference
}

fn person(number: u32) -> Address {
    const ACTOR: u8 = 0x41;
    let functions = [
        (0x458, answers::bound_of_target as *const c_void),
        (0x460, answers::bound as *const c_void),
        (0x600, answers::is_dead as *const c_void),
        (0x7a0, answers::can_hurt as *const c_void),
        (0x188, answers::is_water as *const c_void),
    ];
    let person = reference(number, ACTOR, &functions);
    let values = [
        (0x8, answers::value as *const c_void),
        (0x10, answers::full_value as *const c_void),
        (0x18, answers::full_value as *const c_void),
        (0x50, answers::is_player as *const c_void),
    ];
    write(person, 0x58, read::<Address>(object(8, &values), 0));
    let process = zeros(0x40);
    write(process, 8, number);
    write(person, 0x300, process);
    person
}

/// Everything in the room, by its number.
pub fn things() -> Vec<(u32, Address)> {
    const OTHER: u8 = 0x40;
    let bound = [
        (0x458, answers::bound_of_target as *const c_void),
        (0x460, answers::bound as *const c_void),
        (0x188, answers::is_water as *const c_void),
    ];
    let passing = |number: u32| {
        let kind = [0x5a0, 0x5b0, 0x5b8][(number - PASSING.start()) as usize];
        reference(number, OTHER, &[&bound[..], &[(kind, answers::this as *const c_void)]].concat())
    };
    let left = [(0x460, answers::fading_model as *const c_void), (0x440, answers::remove as *const c_void)];
    let mut things: Vec<_> = PEOPLE.map(|number| (number, person(number))).collect();
    things.extend(OBJECTS.map(|number| (number, reference(number, OTHER, &bound))));
    things.extend(PASSING.map(|number| (number, passing(number))));
    things.push((SHOT, reference(SHOT, OTHER, &[(0x5b0, answers::this as *const c_void)])));
    things.extend(LEFT.map(|number| (number, reference(number, OTHER, &left))));
    things
}

/// Lets the game ask here, and puts its objects where it looks for them.
pub fn prepare(game: &mut Game) -> (Stage, Changes) {
    let mut changes = Changes::default();
    // SAFETY: each has as many arguments as it looks at, in the places of the original's.
    unsafe {
        changes.replace(game, &ANSWERED);
        changes.replace(game, &ANSWERED_TOO);
    }
    /// The index of the variable with what physics measures, and `TlsSetValue` among the imports.
    const MEASURED: Address = 0x1_45b0_2f18;
    const SET_THREAD_LOCAL: Address = 0x1_42c1_74f8;
    // There is no room to note anything.
    let set: Address = read(SET_THREAD_LOCAL, 0);
    call!(game, set, fn(u32, Address) -> i32, read(MEASURED, 0), zeros(0x40));
    // The health of somebody is asked for by its name.
    game.actor_values();
    let stage = STAGE.get().unwrap_or_else(make_stage);
    STAGE.set(Some(stage));
    let skill = thing(form::STANDS_FIRM, 0x200);
    write(skill, 0x1a, 0x62_u8);
    for (place, object) in [
        (0x1_45a7_3360_usize, zeros(0x400)),
        (0x1_458e_2a30, zeros(0x200)),
        (0x1_459d_6f88, stage.under_water),
        (0x1_45a6_ad70, stage.manager),
        (0x1_459d_c108, skill),
        (0x1_4372_bd60, stage.splash),
    ] {
        changes.set(place, object);
    }
    // The functions of explosions, for their models and their ends.
    for (place, function) in [
        (FUNCTIONS + 0x460, answers::model as *const c_void),
        (FUNCTIONS + 0x428, answers::nothing as *const c_void),
        (FUNCTIONS + 0x430, answers::nothing as *const c_void),
        (FUNCTIONS + 0x140, answers::take_away as *const c_void),
        (FUNCTIONS + 0x638, answers::update as *const c_void),
        (CHAIN_FUNCTIONS + 0x638, answers::go_on as *const c_void),
        (CHAIN_FUNCTIONS + 0x140, answers::take_away as *const c_void),
    ] {
        changes.set(place, function.expose_provenance());
    }
    (stage, changes)
}

/// The functions of an explosion.
const FUNCTIONS: Address = 0x1_42d5_4968;
const CHAIN_FUNCTIONS: Address = 0x1_42d3_a798;

fn make_stage() -> Stage {
    let node = |number: usize| {
        let node = object(0x200, &[(0x20, answers::this as *const c_void)]);
        write(node, WHICH_BODY, number as u32);
        node
    };
    let nodes: [Address; BODIES] = std::array::from_fn(node);
    let bodies: [Address; BODIES] = std::array::from_fn(|index| {
        let collision = zeros(0x80);
        write(collision, 0x10, nodes[index]);
        write(collision, 0x70, index as u32);
        collision
    });
    let (world, physics) = (zeros(0x80), zeros(0x700));
    write(world, 0x60, physics);
    let filters = zeros(0x600);
    write(physics, 0x150, filters);
    write(physics, 0x20, zeros(BODIES * BODY_SIZE));
    write(physics, 0x2c, BODIES as u32);
    let limb_bodies: [[Address; PARTS]; PERSONS] = std::array::from_fn(|_| std::array::from_fn(|_| zeros(BODY_SIZE)));
    let parts = std::array::from_fn(|who: usize| {
        let list = zeros(PARTS * 8);
        for (part, &body) in limb_bodies[who].iter().enumerate() {
            let (node, shape) = (node(0), zeros(0x40));
            let collision = object(0x80, &[(0xc8, answers::this as *const c_void)]);
            let whose = [who as u32 + 1, part as u32];
            write(node, WHICH_PART, whose);
            write(node, 0x100, collision);
            write(shape, 0x30, whose);
            write(collision, 0x10, node);
            write(collision, 0x78, body);
            write(body, 0x48, shape);
            write(list, part * 8, node);
        }
        list
    });
    let sequence = zeros(0x100);
    let manager = zeros(0x80);
    // Room for all that fades.
    write(manager, 0x28, zeros(0x10_0000));
    let splash = zeros(0x40);
    let under_water = thing(0x7000, 0x200);
    for (place, sound) in [0xe0, 0xe8].into_iter().zip(form::SOUNDS_UNDER_WATER) {
        write(under_water, place, thing(sound, 0x40));
    }
    Stage {
        cell: zeros(0x200),
        manager,
        nodes,
        bodies,
        havok: [world, physics],
        model: object(0x200, &[(0x168, answers::hide as *const c_void), (0x20, answers::this as *const c_void)]),
        blast: zeros(0x200),
        controllers: [zeros(0x100), sequence],
        parts,
        limb_bodies,
        conditions: std::array::from_fn(|index| thing(form::CONDITION + index as u32, 0x40)),
        part: zeros(0x200),
        caster: object(0x100, &[]),
        splash,
        extra: zeros(0x100),
        flying: object(0x400, &[(0x648, answers::is_beam as *const c_void)]),
        under_water,
    }
}

impl Stage {
    /// Gives the game's objects the fields that the room says.
    pub fn furnish(&self) {
        const GROUND: u16 = 7;
        const OFF: u32 = 1 << 14;
        let [_, physics] = self.havok;
        let list: Address = read(physics, 0x20);
        write(self.caster, 0x18, read::<Address>(object(8, &[(0x10, answers::cast as *const c_void)]), 0));
        write(list, DECAL_BODY * BODY_SIZE + 0x44, [1_u16, 1]);
        write(list, DECAL_BODY * BODY_SIZE + 0x40, 1_u32);
        room(|room| {
            for (index, body) in room.bodies.iter().enumerate() {
                let (place, node) = (list + index * BODY_SIZE, self.nodes[index]);
                write(place, 0x40, 1_u32);
                write(place, 0x44, [body.ours.layer as u16, if body.ours.is_ground { GROUND } else { 0 }]);
                write(node, WHOSE, body.ours.thing.key().map_or(0, number_of));
                write(node, 0xbc, body.ours.size);
                // The parts of somebody hang on each of their nodes.
                let parts = match body.ours.thing {
                    Thing::Person(who) => Some(&self.parts[number_of(who) as usize - 1]),
                    _ => None,
                };
                write(node, 0x128, parts.copied().unwrap_or(0));
                write(node, 0x132, if parts.is_some() { PARTS as u16 } else { 0 });
            }
            for (who, bodies) in self.limb_bodies.iter().enumerate() {
                for (part, &body) in bodies.iter().enumerate() {
                    let limb = room.limb(who as u32 + 1, part as u32);
                    write(body, 0x44, limb.layer | if limb.is_off { OFF } else { 0 });
                }
            }
            for (&number, &address) in room.addresses.iter().filter(|&(&number, _)| number < FIRST_EXPLOSION) {
                write(address, at::FLAGS, if *LEFT.start() <= number { 0 } else { room.flags(number) });
                write_vector(address, at::PLACE, room.places[&number]);
                write(address, at::CELL, self.cell);
                write(address, 0x378, u32::from(room.is_melting(number)));
                write(address, 0x2d0, u32::from(room.is_with_player(number)) << 26);
            }
        });
    }

    /// Gives an explosion what casts its enchantment.
    pub fn give_caster(&self, explosion: Address) {
        write(explosion, at::CASTER, self.caster);
    }
}

/// What the game keeps of an explosion, to compare it.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    /// Its times, radii, the factor, its damage and its size.
    pub numbers: [f32; 10],
    pub frames: u32,
    pub state: State,
    pub surface: [Vec3; 2],
    /// Whom it reaches.
    pub targets: Vec<Reached>,
    pub chain: Option<Links>,
}

/// Somebody or something that an explosion reaches: who, whether they move, whether their limbs are known, the square of
/// the distance, and the limbs.
pub type Reached = (u32, bool, bool, f32, Vec<Limb>);

/// A limb that an explosion reaches: its kind, its condition and its distance.
pub type Limb = (u32, u32, f32);

/// What the game keeps of a chain: where the next one begins, how strong it and the first one are, for how long it still
/// waits, whether it does, who was the last one and who the others were.
pub type Links = (Vec3, [f32; 3], bool, u32, Vec<u32>);

impl Kept {
    /// What the game has of it.
    pub fn read(explosion: Address) -> Self {
        const NUMBERS: [usize; 10] = [
            at::AGE,
            at::SEEN_FOR,
            at::HEARD_UNTIL,
            at::REACHES_AT,
            at::INNER,
            at::OUTER,
            at::IMAGE,
            at::FACTOR,
            at::DAMAGE,
            at::SCALE,
        ];
        let mut targets = Vec::new();
        let mut node = explosion + at::TARGETS;
        while node != 0 && read::<Address>(node, 0) != 0 {
            let target: Address = read(node, 0);
            let (flags, limbs): (u32, Address) = (read(target, 4), read(target, 0x10));
            let limb = |index: usize| {
                let limb = limbs + index * 0x18;
                (read(limb, 0), id(read(limb, 8)), read(limb, 0x10))
            };
            let limbs = (0..read::<u32>(target, 0x20) as usize).map(limb).collect();
            targets.push((read(target, 0), flags & 2 != 0, flags & 8 != 0, read(target, 8), limbs));
            node = read(node, 8);
        }
        Self {
            numbers: NUMBERS.map(|place| read(explosion, place)),
            frames: read(explosion, at::FRAMES),
            state: State::from_bits_retain(read(explosion, at::STATE)),
            surface: [at::SURFACE, at::NORMAL].map(|place| vector(explosion, place)),
            targets,
            chain: (read::<Address>(explosion, 0) == CHAIN_FUNCTIONS).then(|| {
                let past: Address = read(explosion, at::PAST);
                let past = (0..read::<u32>(explosion, at::PAST + 0x10) as usize).map(|index| read(past, index * 4));
                let numbers = [at::EFFECTIVENESS, at::POWER, at::TIMER].map(|place| read(explosion, place));
                let (waits, current) = (read(explosion, at::WAITS), read(explosion, at::CURRENT));
                (vector(explosion, at::FROM), numbers, waits, current, past.collect())
            }),
        }
    }

    /// What ours has of it.
    pub fn of(explosion: &f4_gameplay::explosion::Explosion) -> Self {
        let target = |target: &f4_gameplay::explosion::Target| {
            let limbs = target.limbs.iter().map(|limb| (limb.limb.into(), limb.condition.id.0, limb.distance));
            let who = number_of(target.key);
            (who, target.is_movable, target.has_limbs, target.distance_squared, limbs.collect())
        };
        Self {
            numbers: [
                explosion.age,
                explosion.seen_for,
                explosion.heard_until,
                explosion.reaches_at,
                explosion.inner_radius,
                explosion.outer_radius,
                explosion.image_radius,
                explosion.damage_factor,
                explosion.damage.unwrap_or(-1.0),
                explosion.scale,
            ],
            frames: explosion.frames,
            state: explosion.state,
            surface: explosion.surface,
            // The original has the last one first.
            targets: explosion.targets.iter().rev().map(target).collect(),
            chain: explosion.chain.as_ref().map(|chain| {
                let past = chain.past.iter().copied().map(number_of).collect();
                let numbers = [chain.effectiveness, chain.carried.power, chain.timer];
                (chain.from, numbers, chain.waits, chain.current.map_or(0, number_of), past)
            }),
        }
    }
}

/// How the game has an explosion turned, and how it shows that.
pub fn rotations_of(explosion: Address) -> [Mat3; 2] {
    use rotation::AngleOrder::{Xyz, Zxy};

    [Xyz, Zxy].map(|order| rotation::from_angles(order, vector(explosion, at::ANGLES)))
}

/// Lets the game explode something.
pub fn explode(game: &Game, data: Address) -> Address {
    call!(game, 0x1_40fa_b970, fn(Address) -> Address, data)
}
