//! What the player looks at: `f4_gameplay::player::looks_at` against `ViewCaster` of the game.
//!
//! Physics is made up. Both sides ask it the same questions, which are compared, and get the same answers: what a ball
//! meets, where a line meets a body, and what it meets on its way to something. The same goes for the things.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_gameplay::player::{
    controls::recent::PlayerAction,
    looks_at::{
        Around, Behind, Changes, Kind, Lock, LookedAt, Met, Part, Person, Rays, ReachSettings, Seat, Seen, Thing,
        Upright, Viewer, Water,
    },
};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::{Key, KeyData};

/// The number of the player among the things.
const PLAYER: usize = 1;
/// The things that can be there. 0 is nothing.
const THINGS: usize = 9;
const BODIES: usize = 8;

fn thing_key(number: usize) -> Option<ReferenceKey> {
    (number != 0).then(|| KeyData::from_ffi(number as u64 | 1 << 32).into())
}

fn number(key: impl Key) -> usize {
    (key.data().as_ffi() & 0xffff_ffff) as usize
}

fn body_key(index: usize) -> BodyKey {
    KeyData::from_ffi(index as u64 + 1 | 1 << 32).into()
}

fn body_index(key: BodyKey) -> usize {
    number(key) - 1
}

fn chance(random: &mut Random, part: f32) -> bool {
    random.between(0.0, 1.0) < part
}

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

#[derive(Clone, Copy, Debug, Default)]
struct Body {
    layer: u8,
    group: u16,
    part: Option<Part>,
    reach: Option<f32>,
}

/// A question to physics, in game units.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    Sweep(Vec3, f32),
    Reach(usize),
    Sight(Vec3),
    Water(Vec3),
}

/// A made-up place, for both sides.
#[derive(Clone, Debug, Default)]
struct Room {
    viewer: Viewer,
    things: [Thing; THINGS],
    bodies: [Body; BODIES],
    met: Vec<Met>,
    /// What is seen on the way to each of these.
    sights: Vec<Option<Vec<usize>>>,
    water: Option<Water>,
    asked: RefCell<Vec<Asked>>,
}

impl Room {
    fn ask(&self, asked: Asked) {
        self.asked.borrow_mut().push(asked);
    }

    /// Which of the places that the ball met this is.
    fn met_at(&self, place: Vec3) -> usize {
        let distance = |index: &usize| self.met[*index].place.distance(place);
        (0..self.met.len()).min_by(|a, b| distance(a).total_cmp(&distance(b))).expect("something was met")
    }
}

impl Rays for Room {
    fn sweep(&self, _: Vec3, to: Vec3, radius: f32, group: u16) -> Vec<Met> {
        assert_eq!(group, self.viewer.group);
        self.ask(Asked::Sweep(to, radius));
        self.met.clone()
    }

    fn reach(&self, body: BodyKey, _: Vec3, _: Vec3, _: u16) -> Option<f32> {
        self.ask(Asked::Reach(body_index(body)));
        self.bodies[body_index(body)].reach
    }

    fn sight(&self, _: Vec3, to: Vec3, _: u16) -> Option<Vec<BodyKey>> {
        self.ask(Asked::Sight(to));
        self.sights[self.met_at(to)].as_ref().map(|seen| seen.iter().copied().map(body_key).collect())
    }
}

impl Around for Room {
    fn part(&self, body: BodyKey) -> Option<Part> {
        self.bodies[body_index(body)].part
    }

    fn thing(&self, thing: ReferenceKey) -> Option<Thing> {
        Some(self.things[number(thing)])
    }

    fn water(&self, place: Vec3) -> Option<Water> {
        self.ask(Asked::Water(place));
        self.water
    }
}

/// The game's objects.
#[derive(Clone, Copy, Debug)]
struct Objects {
    things: [usize; THINGS],
    bases: [usize; THINGS],
    processes: [usize; THINGS],
    races: [usize; THINGS],
    /// The nodes of heads and of bodies.
    heads: [usize; THINGS],
    torsos: [usize; THINGS],
    nodes: [usize; BODIES],
    /// Furniture that forbids to use who sits in it, or does not.
    furniture: [usize; 2],
    camera: usize,
    view: usize,
    bone: usize,
    vats: usize,
    topics: usize,
    /// An object that is only looked at by its address.
    token: usize,
}

thread_local! {
    static ROOM: RefCell<Room> = RefCell::default();
    static OBJECTS: Cell<Option<Objects>> = const { Cell::new(None) };
    /// Factors from the units of the game to those of Havok, and back.
    static SCALES: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
    static FOUND: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
    static SPOT: Cell<[usize; 2]> = const { Cell::new([0; 2]) };
}

fn objects() -> Objects {
    OBJECTS.get().expect("there are objects")
}

fn put<T>(object: usize, offset: usize, value: T) {
    // SAFETY: one of our objects, or one that the game made on its stack, with a field of this type there.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn get<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// An object that somebody lets go of afterwards.
fn held(number: usize) -> usize {
    if number == 0 {
        return 0;
    }
    let object = objects().things[number];
    put(object, 0x28, 0x200u32);
    object
}

/// The number of an object, or of one of its parts.
fn thing_of(object: usize) -> usize {
    if object == 0 {
        return 0;
    }
    let objects = objects();
    let lists = [&objects.things, &objects.processes];
    lists.iter().find_map(|list| list.iter().position(|&other| other == object)).expect("a known object")
}

fn ask_about<T>(object: usize, answer: impl FnOnce(&Thing) -> T) -> T {
    ROOM.with_borrow(|room| answer(&room.things[thing_of(object)]))
}

fn person<T>(object: usize, answer: impl FnOnce(&Person) -> T) -> T {
    ask_about(object, |thing| answer(&thing.person.unwrap_or_default()))
}

/// What the game calls.
mod calls {
    use super::*;

    /// Questions about a thing or somebody, which is the first argument.
    macro_rules! answers {
        ($($name:ident($ask:ident) -> $type:ty: $answer:expr;)*) => {$(
            pub extern "win64" fn $name(object: usize) -> $type {
                let answer: fn(&_) -> $type = $answer;
                $ask(object, |about| answer(about))
            }
        )*};
    }

    answers! {
        has_name(ask_about) -> bool: |thing: &Thing| thing.has_name;
        is_water(ask_about) -> bool: |thing: &Thing| thing.is_water;
        can_be_pulled(ask_about) -> bool: |thing: &Thing| thing.can_be_pulled;
        is_for_building(ask_about) -> bool: |thing: &Thing| thing.is_for_building;
        stands(ask_about) -> bool: |thing: &Thing| {
            matches!(upright(thing), Some(Upright::Stands(true)))
        };
        is_used(ask_about) -> bool: |thing: &Thing| matches!(upright(thing), Some(Upright::IsFree(false)));
        fits(ask_about) -> bool: |thing: &Thing| thing.fits_in_container;
        is_dead(person) -> bool: |person: &Person| person.is_dead;
        needs_healing(person) -> bool: |person: &Person| person.needs_healing;
        is_robot(person) -> bool: |person: &Person| person.is_robot;
        height(person) -> f32: |person: &Person| person.height;
    }

    /// A second question, as nothing that `fits` is asked about may be nothing.
    pub extern "win64" fn fits_or_nothing(object: usize) -> bool {
        object != 0 && fits(object)
    }

    pub fn upright(thing: &Thing) -> Option<Upright> {
        match thing.kind {
            Kind::Furniture(upright) | Kind::Terminal { upright, .. } => Some(upright),
            _ => None,
        }
    }

    pub extern "win64" fn does_favors(object: usize, always: bool) -> bool {
        person(object, |person| if always { person.may_do_favors } else { person.does_favors })
    }

    pub extern "win64" fn sits(state: usize) -> u32 {
        person(state - 0x128, |person| match person.seat {
            Seat::None => 0,
            Seat::Changing { .. } => 2,
            // Sitting or sleeping.
            Seat::Taken { .. } => {
                if person.height > 100.0 {
                    3
                } else {
                    7
                }
            }
        })
    }

    pub extern "win64" fn as_person(object: usize) -> usize {
        if ask_about(object, |thing| thing.person.is_some()) { object } else { 0 }
    }

    pub extern "win64" fn seat(process: usize, handle: *mut u32) -> *mut u32 {
        let forbids = person(process, |person| {
            matches!(person.seat, Seat::Changing { forbids_use: true } | Seat::Taken { forbids_use: true })
        });
        // SAFETY: the game passes a place for a handle.
        unsafe { handle.write(FURNITURE + u32::from(forbids)) };
        handle
    }

    /// Handles from this one on are those of furniture.
    const FURNITURE: u32 = 100;

    pub extern "win64" fn resolve(handle: *const u32, place: *mut usize) -> bool {
        // SAFETY: the game passes a handle and a place for a pointer.
        unsafe {
            let handle = *handle;
            place.write(match handle {
                FURNITURE.. => {
                    let furniture = objects().furniture[(handle - FURNITURE) as usize];
                    put(furniture, 0x28, 0x200u32);
                    furniture
                }
                _ => held(handle as usize),
            });
            handle != 0
        }
    }

    pub extern "win64" fn new_handle(handle: *mut u32, object: usize) -> *mut u32 {
        // SAFETY: the game passes a place for a handle.
        unsafe { handle.write(thing_of(object) as u32) };
        handle
    }

    pub extern "win64" fn handle_of(object: usize, handle: *mut u32) -> *mut u32 {
        new_handle(handle, object)
    }

    pub extern "win64" fn instance(place: *mut [usize; 2], object: usize) {
        // SAFETY: the game passes a place for an object and its instance.
        unsafe { place.write([object, 0]) };
    }

    pub extern "win64" fn entry_point(entry: u32, _: usize, instance: *const usize, value: usize) {
        const LOOKS_THROUGH: u32 = 0x4a;
        const ACTIVATE: u32 = 0xe;
        // SAFETY: the game passes what it made with `instance`.
        let object = unsafe { *instance };
        match entry {
            LOOKS_THROUGH => {
                let is_through = object != 0 && ask_about(object, |thing| thing.is_looked_through);
                put(value, 0, if is_through { 1.0f32 } else { 0.0 });
            }
            // A list, with its length behind its entries.
            ACTIVATE => put(value, 0x28, u32::from(person(object, |person| person.has_choices))),
            other => panic!("nobody asks about {other:#x}"),
        }
    }

    pub extern "win64" fn has_keyword(keywords: usize, keyword: usize) -> bool {
        let objects = objects();
        ask_about(keywords - 0x50, |thing| {
            if keyword == objects.token {
                thing.carries_passengers
            } else if keyword == objects.bone {
                matches!(upright(thing), Some(Upright::IsFree(_)))
            } else {
                // The one for what was built, which `is_for_building` has answered already.
                false
            }
        })
    }

    pub extern "win64" fn passengers() -> usize {
        objects().token
    }

    pub extern "win64" fn power_armor() -> usize {
        objects().bone
    }

    /// The place of something in the scene, which is only asked for where hiding ends, and for where it looks to.
    pub extern "win64" fn scene(object: usize) -> usize {
        ask_about(object, |thing| match thing.kind {
            Kind::Terminal { front, .. } => {
                let node = objects().heads[0];
                put(node, 0x80, front);
                node
            }
            _ => 0,
        })
    }

    pub extern "win64" fn head(process: usize) -> usize {
        if person(process, |person| person.head.is_some()) { objects().heads[thing_of(process)] } else { 0 }
    }

    pub extern "win64" fn torso(process: usize) -> usize {
        if person(process, |person| person.torso.is_some()) { objects().torsos[thing_of(process)] } else { 0 }
    }

    pub extern "win64" fn lens(_: usize, place: *mut Vec3) {
        // SAFETY: the game passes a place for a point.
        unsafe { place.write(ROOM.with_borrow(|room| room.viewer.lens)) };
    }

    pub extern "win64" fn eyes(_: usize, place: *mut Vec3) -> *mut Vec3 {
        // SAFETY: as above.
        unsafe { place.write(ROOM.with_borrow(|room| room.viewer.eyes)) };
        place
    }

    pub extern "win64" fn pitch() -> f32 {
        ROOM.with_borrow(|room| room.viewer.camera[0])
    }

    /// Whether something belongs to a settlement. The power that it needs is asked for only then.
    pub extern "win64" fn is_in_settlement(object: usize) -> bool {
        ask_about(object, |thing| matches!(thing.kind, Kind::Terminal { lacks_power: true, .. }))
    }

    pub extern "win64" fn power() -> f32 {
        1.0
    }

    pub extern "win64" fn aimed_at(_: usize, place: *mut usize) {
        let person = ROOM.with_borrow(|room| room.viewer.aimed_at.map_or(0, number));
        // SAFETY: the game passes a place for a pointer.
        unsafe { place.write(held(person)) };
    }

    macro_rules! viewer {
        ($($name:ident -> $type:ty: $answer:expr;)*) => {$(
            pub extern "win64" fn $name() -> $type {
                let answer: fn(&Viewer) -> $type = $answer;
                ROOM.with_borrow(|room| answer(&room.viewer))
            }
        )*};
    }

    viewer! {
        commands -> bool: |viewer| viewer.commands;
        is_inside -> bool: |viewer| viewer.is_inside;
        rides -> bool: |viewer| viewer.mount.is_some();
        builds -> bool: |viewer| viewer.building.is_some();
        bone -> usize: |viewer| {
            if viewer.behind.is_some_and(|behind| behind.bone.is_some()) { objects().bone } else { 0 }
        };
    }

    pub extern "win64" fn built(handle: *mut u32) -> *mut u32 {
        let picked = ROOM.with_borrow(|room| room.viewer.building.flatten().map_or(0, number));
        // SAFETY: the game passes a place for a handle.
        unsafe { handle.write(picked as u32) };
        handle
    }

    pub extern "win64" fn interaction(_: usize, place: *mut usize) -> bool {
        put(objects().token, 8, 100u32);
        // SAFETY: the game passes a place for a pointer.
        unsafe { place.write(objects().token) };
        true
    }

    pub extern "win64" fn is_mount(_: usize, handle: *const u32) -> bool {
        let mount = ROOM.with_borrow(|room| room.viewer.mount.map_or(0, number));
        // SAFETY: the game passes a handle.
        mount != 0 && mount as u32 == unsafe { *handle }
    }

    pub extern "win64" fn some_cell() -> usize {
        objects().token
    }

    pub extern "win64" fn water(_: usize, place: *const Vec3, height: *mut f32, handle: *mut u32) -> bool {
        ROOM.with_borrow(|room| {
            // SAFETY: the game passes a point, and places for a number and a handle.
            unsafe {
                room.ask(Asked::Water(*place));
                let Some(water) = room.water else { return false };
                height.write(water.height);
                handle.write(water.thing.map_or(0, number) as u32);
            }
            true
        })
    }

    /// Fills a list of hits that the game made.
    fn fill(collector: usize, hits: impl ExactSizeIterator<Item = (usize, Vec3)>) {
        let scale = SCALES.get()[0];
        let list: usize = get(collector, 0x20);
        put(collector, 0x28, hits.len() as u32);
        for (index, (body, place)) in hits.enumerate() {
            let hit = list + index * 0x60;
            put(hit, 0, (place * scale).extend(0.0).to_array());
            put(hit, 0x20, index as f32 * 0.01);
            put(hit, 0x40, body as u32);
            let Body { layer, group, .. } = ROOM.with_borrow(|room| room.bodies[body]);
            put(hit, 0x4c, u32::from(group) << 16 | u32::from(layer));
        }
    }

    pub extern "win64" fn sweep(_: usize, query: usize, _: usize, collector: usize) {
        let back = SCALES.get()[1];
        let (from, way): (Vec3, Vec3) = (get(query, 0x30), get(query, 0x40));
        let radius: f32 = get(get(query, 0x20), 0x14);
        let met: Vec<_> = ROOM.with_borrow(|room| {
            room.ask(Asked::Sweep((from + way) * back, radius * back));
            room.met.iter().map(|met| (body_index(met.body), met.place)).collect()
        });
        fill(collector, met.into_iter());
    }

    pub extern "win64" fn reach(shape: usize, _: usize, _: usize, _: usize, _: usize, collector: usize) {
        let body = get::<u32>(shape, 0x40) as usize;
        let reach = ROOM.with_borrow(|room| {
            room.ask(Asked::Reach(body));
            room.bodies[body].reach
        });
        if let Some(part) = reach {
            put(collector, 0x40, part);
        }
        put(collector, 0x80, reach.is_some());
    }

    /// Keeps where the line goes for `sight`.
    pub extern "win64" fn new_line(line: usize, _: u32, _: usize, to: *const Vec3) {
        // SAFETY: the game passes a point.
        put(line, 0, unsafe { *to });
        put(line, 0xde, false);
    }

    pub extern "win64" fn sight(_: usize, line: usize) {
        let to = get::<Vec3>(line, 0) * SCALES.get()[1];
        let seen = ROOM.with_borrow(|room| {
            room.ask(Asked::Sight(to));
            room.sights[room.met_at(to)].clone()
        });
        match seen {
            None => put(line, 0xde, true),
            Some(seen) => fill(get(line, 0xd0), seen.into_iter().map(|body| (body, Vec3::ZERO))),
        }
    }

    pub extern "win64" fn node_of_hit(_: usize, hit: usize) -> usize {
        let body = get::<u32>(hit, 0x40) as usize;
        if ROOM.with_borrow(|room| room.bodies[body].part.is_some()) { objects().nodes[body] } else { 0 }
    }

    pub extern "win64" fn thing_of_node(node: usize) -> usize {
        let body = objects().nodes.iter().position(|&other| other == node).expect("the node of a body");
        let thing = ROOM.with_borrow(|room| room.bodies[body].part.and_then(|part| part.thing).map_or(0, number));
        // The game counts who it takes itself.
        held(thing)
    }

    /// Takes over what was found, in place of telling everybody who listens.
    pub extern "win64" fn found(place: usize, data: usize) -> usize {
        FOUND.set(get(data, 0));
        SPOT.set(get(data, 0x10));
        place
    }

    pub extern "win64" fn no_time() -> usize {
        // A list of times that is full.
        objects().token
    }
}

/// A table of virtual functions. The others do nothing.
fn functions(own: &[(usize, *const c_void)]) -> usize {
    let mut functions = [nothing as *const c_void; 0x140];
    for &(offset, function) in own {
        functions[offset / 8] = function;
    }
    Box::leak(Box::new(functions)).as_ptr().addr()
}

fn object(functions: usize) -> usize {
    let object = Box::leak(Memory::new());
    object.set(0, functions);
    object.address()
}

/// The game's `ViewCaster`, with a world whose bodies are made up.
struct Original<'a> {
    game: &'a Game,
    caster: usize,
    world: usize,
}

impl<'a> Original<'a> {
    fn new(game: &'a mut Game) -> Self {
        use calls::*;

        let replaced: Vec<(usize, *const c_void)> = vec![
            (0x1_4040_baa0, has_name as *const c_void),
            (0x1_4015_4ec0, as_person as *const c_void),
            (0x1_40da_74b0, does_favors as *const c_void),
            (0x1_40ca_55d0, needs_healing as *const c_void),
            (0x1_40ca_5450, is_robot as *const c_void),
            (0x1_40d8_66a0, height as *const c_void),
            (0x1_40e7_5370, seat as *const c_void),
            (0x1_4000_ac90, resolve as *const c_void),
            (0x1_4000_ab60, resolve as *const c_void),
            (0x1_4000_a8a0, new_handle as *const c_void),
            (0x1_4041_1410, handle_of as *const c_void),
            (0x1_402f_7b50, instance as *const c_void),
            (0x1_4056_0d00, entry_point as *const c_void),
            (0x1_4019_bee0, passengers as *const c_void),
            (0x1_401e_29d0, power_armor as *const c_void),
            (0x1_40e7_8520, head as *const c_void),
            (0x1_40e7_8540, torso as *const c_void),
            (0x1_4124_9d70, lens as *const c_void),
            (0x1_40d9_8240, pitch as *const c_void),
            (0x1_40c7_3930, can_be_pulled as *const c_void),
            (0x1_4047_bb90, stands as *const c_void),
            (0x1_4047_c800, is_used as *const c_void),
            (0x1_40d7_04e0, eyes as *const c_void),
            (0x1_401f_2e00, is_in_settlement as *const c_void),
            (0x1_401f_2f60, nothing as *const c_void),
            (0x1_4006_b1f0, some_cell as *const c_void),
            (0x1_4014_f2a0, fits_or_nothing as *const c_void),
            (0x1_40ef_e5b0, aimed_at as *const c_void),
            (0x1_40eb_5ce0, commands as *const c_void),
            (0x1_4124_a800, bone as *const c_void),
            (0x1_401e_f270, builds as *const c_void),
            (0x1_401f_3be0, built as *const c_void),
            (0x1_403f_6d40, is_for_building as *const c_void),
            (0x1_4040_f230, is_inside as *const c_void),
            (0x1_400f_7a80, some_cell as *const c_void),
            (0x1_4049_3df0, some_cell as *const c_void),
            (0x1_403b_4d90, water as *const c_void),
            (0x1_4002_4370, rides as *const c_void),
            (0x1_403f_74a0, interaction as *const c_void),
            (0x1_40f1_c7d0, is_mount as *const c_void),
            (0x1_4151_fd40, sweep as *const c_void),
            (0x1_4080_93b0, new_line as *const c_void),
            (0x1_41d7_0640, sight as *const c_void),
            (0x1_4002_03f0, nothing as *const c_void),
            (0x1_41d7_2d40, node_of_hit as *const c_void),
            (0x1_4040_8580, thing_of_node as *const c_void),
            (0x1_409d_dc10, found as *const c_void),
            (0x1_409e_4eb0, nothing as *const c_void),
            (0x1_41d7_f270, nothing as *const c_void),
            (0x1_4151_ea40, nothing as *const c_void),
            // Menus: none is open.
            (0x1_4204_2160, nothing as *const c_void),
            // Locks, which only this thread would take.
            (0x1_414b_2500, nothing as *const c_void),
            (0x1_414b_2640, nothing as *const c_void),
            (0x1_41d6_d8b0, nothing as *const c_void),
            (0x1_41d6_d8d0, nothing as *const c_void),
            (0x1_41d6_d8f0, nothing as *const c_void),
            (0x1_41b1_0930, nothing as *const c_void),
            (0x1_41b1_0bf0, nothing as *const c_void),
            (0x1_41b1_09b0, nothing as *const c_void),
            (0x1_41b1_0c00, nothing as *const c_void),
        ];
        for (address, function) in replaced {
            // SAFETY: the signatures are those of the original, or leave out arguments that are not needed.
            unsafe { game.replace(address, function) };
        }
        let things = functions(&[
            (0x188, is_water as *const c_void),
            (0x460, scene as *const c_void),
            (0x600, is_dead as *const c_void),
        ]);
        let keywords = functions(&[(8, has_keyword as *const c_void)]);
        let values = functions(&[(0x18, power as *const c_void)]);
        let states = functions(&[(0x120, sits as *const c_void)]);
        let shapes = functions(&[(0xb0, reach as *const c_void)]);
        let plain = functions(&[]);
        let made = Objects {
            things: std::array::from_fn(|_| {
                let thing = object(things);
                put(thing, 0x50, keywords);
                put(thing, 0x58, values);
                put(thing, 0x128, states);
                thing
            }),
            bases: std::array::from_fn(|_| object(plain)),
            processes: std::array::from_fn(|_| object(plain)),
            races: std::array::from_fn(|_| object(plain)),
            heads: std::array::from_fn(|_| object(plain)),
            torsos: std::array::from_fn(|_| object(plain)),
            nodes: std::array::from_fn(|_| object(plain)),
            furniture: [object(plain), object(plain)],
            camera: object(plain),
            view: object(plain),
            bone: object(plain),
            vats: object(plain),
            topics: object(plain),
            token: object(plain),
        };
        OBJECTS.set(Some(made));
        for index in 0..THINGS {
            put(made.things[index], 0xe0, made.bases[index]);
            put(made.things[index], 0x300, made.processes[index]);
            put(made.things[index], 0x418, made.races[index]);
        }
        for (index, furniture) in made.furniture.into_iter().enumerate() {
            let base = object(plain);
            put(base, 0x17c, (index as u32) << 25);
            put(furniture, 0xe0, base);
        }

        let (caster, sphere) = (object(plain), object(plain));
        put(caster, 0x70, sphere);
        // A world with its list of bodies.
        let (world, inner) = (object(plain), object(plain));
        put(world, 0x60, inner);
        let bodies = object(0);
        put(inner, 0x20, bodies);
        for (index, node) in made.nodes.into_iter().enumerate() {
            let (shape, owner) = (object(shapes), object(0));
            put(shape, 0x40, index as u32);
            put(owner, 0x10, node);
            put(bodies, index * 0x90 + 0x48, shape);
            put(bodies, index * 0x90 + 0x80, owner);
        }

        let singletons = [
            (0x1_45aa_4388, made.things[PLAYER]),
            (0x1_458c_eb28, made.camera),
            (0x1_458e_2a30, made.vats),
            (0x1_458c_eb30, made.topics),
            (0x1_45aa_4288, object(plain)),
            (0x1_458d_0898, object(plain)),
            (0x1_458e_2b30, caster),
            (0x1_42c1_75d0, no_time as *const () as usize),
        ];
        for (place, address) in singletons {
            // SAFETY: the game keeps the address of each there.
            unsafe { *game.global::<usize>(place) = address };
        }
        // SAFETY: numbers of the game: the handle of nothing, and the two scales.
        unsafe {
            *game.global::<u32>(0x1_438c_ce04) = 0;
            SCALES.set([*game.global::<f32>(0x1_45a5_f6d0), *game.global::<f32>(0x1_4375_8d14)]);
        }
        Self { game, caster, world }
    }

    /// Writes a room into the objects of the game.
    fn show(&self, room: &Room) {
        let made = objects();
        for (index, thing) in room.things.iter().enumerate() {
            let object = made.things[index];
            put(object, 0xd0, thing.position);
            put(object, 0x1a, if thing.person.is_some() { 0x41u8 } else { 0x40 });
            let (kind, is_carried) = match thing.kind {
                Kind::Other => (if thing.person.is_some() { 0x2du8 } else { 0x23 }, false),
                Kind::Light { is_carried } => (0x22, is_carried),
                Kind::Scenery => (if index % 2 == 0 { 0x24 } else { 0x25 }, false),
                Kind::Fixed => ([0x1f, 0x20, 0x28, 0x29][index % 4], false),
                Kind::Furniture(_) => (0x2a, false),
                Kind::Terminal { .. } => (0x37, false),
            };
            put(made.bases[index], 0x1a, kind);
            put(made.bases[index], 0x154, u32::from(is_carried) << 1);
            let person = thing.person.unwrap_or_default();
            put(object, 0x2d0, u32::from(person.is_teammate) << 26);
            put(object, 0x43c, u32::from(person.is_commanded) << 31);
            put(made.races[index], 0x1ac, if person.is_very_large { 3u32 } else { 1 });
            put(made.heads[index], 0xa0, person.head.unwrap_or_default());
            put(made.torsos[index], 0xa0, person.torso.unwrap_or_default());
        }
        let viewer = &room.viewer;
        let player = made.things[PLAYER];
        put(player, 0xd0, viewer.position);
        put(player, 0xcd4, viewer.pull);
        put(player, 0x43c, u32::from(viewer.is_commanded) << 31);
        let sneaks = if viewer.is_sneaking { 0x800u32 } else { 0 };
        put(player, 0x134, sneaks | if viewer.is_aiming { 6 << 14 } else { 0 });
        put(made.camera, 0x194, viewer.camera[1]);
        put(made.camera, 0x28, made.view);
        put(made.view, 0x10, 100u32);
        put(made.view, 0x20, if viewer.behind.is_some() { 8u32 } else { 0 });
        let behind = viewer.behind.unwrap_or_default();
        put(made.view, 0xec, behind.zoom);
        put(made.camera, 0x180, behind.part);
        put(made.bone, 0x60, behind.bone.unwrap_or_default());
        put(player, 0xb90, behind.eyes);
        put(made.vats, 0x40, u32::from(viewer.is_in_vats));
        put(made.topics, 0x4c, viewer.speaker.is_some());
        put(made.topics, 0x14, viewer.speaker.map_or(0, number) as u32);
        let bodies: usize = get(get(self.world, 0x60), 0x20);
        for (index, body) in room.bodies.iter().enumerate() {
            let place = bodies + index * 0x90;
            put(place, 0x44, u32::from(body.group) << 16 | u32::from(body.layer));
            // What the body belongs to is where the collision of a node is.
            let owner = if body.part.is_some() { get::<usize>(place, 0x80) } else { 0 };
            put(place, 0x88, owner);
            put(made.nodes[index], 0x108, u8::from(body.part.is_some_and(|part| part.is_hidden)));
        }
    }

    /// What the player looks at, with what the game asked physics for.
    fn look(&self, room: &Room, origin: Vec3, direction: Vec3) -> (LookedAt, Vec<Asked>) {
        self.show(room);
        ROOM.set(room.clone());
        // SAFETY: the function gets its object, the world, two points and the group of the player.
        unsafe {
            self.game.function::<extern "win64" fn(usize, usize, &Vec3, &Vec3, u32)>(0x1_409d_e450)(
                self.caster,
                self.world,
                &origin,
                &direction,
                room.viewer.group.into(),
            );
        }
        let [thing, target, pulled, speaker] = FOUND.get().map(|handle| thing_key(handle as usize));
        let [body, middle] =
            SPOT.get().map(|node| objects().nodes.iter().position(|&other| other == node).map(body_key));
        let place = Some(get::<Vec3>(self.caster, 0x50)).filter(|place| place.abs().max_element() < 1e9);
        (LookedAt { thing, target, pulled, speaker, body, middle, place }, ROOM.take().asked.take())
    }
}

fn point(random: &mut Random, size: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-size, size)))
}

fn some_person(random: &mut Random, position: Vec3) -> Person {
    let forbids_use = chance(random, 0.3);
    let is_teammate = chance(random, 0.3);
    Person {
        seat: pick(random, &[Seat::None, Seat::None, Seat::Changing { forbids_use }, Seat::Taken { forbids_use }]),
        is_dead: chance(random, 0.2),
        is_teammate,
        does_favors: chance(random, 0.3),
        may_do_favors: chance(random, 0.4),
        has_choices: chance(random, 0.5),
        is_commanded: chance(random, 0.2),
        needs_healing: chance(random, 0.2),
        is_very_large: chance(random, 0.2),
        is_robot: chance(random, 0.5),
        head: chance(random, 0.7).then(|| position + Vec3::Z * 100.0),
        torso: chance(random, 0.7).then(|| position + Vec3::Z * 50.0),
        height: random.between(60.0, 140.0),
        is_close: false,
    }
}

fn some_thing(random: &mut Random, position: Vec3) -> Thing {
    let is_usable = chance(random, 0.7);
    let upright = if chance(random, 0.5) { Upright::Stands(is_usable) } else { Upright::IsFree(is_usable) };
    let person = chance(random, 0.35).then(|| some_person(random, position));
    let kind = match random.below(10) {
        _ if person.is_some() => Kind::Other,
        0 => Kind::Light { is_carried: is_usable },
        1 => Kind::Scenery,
        2 | 3 => Kind::Fixed,
        4 => Kind::Furniture(upright),
        5 => {
            let angle = random.between(0.0, 6.3);
            let front = Vec3::new(angle.sin(), angle.cos(), 0.0);
            Kind::Terminal { upright, front, lacks_power: chance(random, 0.3) }
        }
        _ => Kind::Other,
    };
    Thing {
        position,
        kind,
        person,
        has_name: chance(random, 0.9),
        is_water: person.is_none() && chance(random, 0.1),
        is_looked_through: chance(random, 0.1),
        carries_passengers: chance(random, 0.1),
        can_be_pulled: chance(random, 0.5),
        fits_in_container: chance(random, 0.5),
        is_for_building: chance(random, 0.5),
    }
}

/// Everything that can be around, with things along a line from the camera.
fn some_room(random: &mut Random, settings: &ReachSettings, origin: Vec3, direction: Vec3) -> Room {
    let mut room = Room::default();
    let anybody = |random: &mut Random| thing_key(random.below(THINGS as u32) as usize);
    let somebody_else = |random: &mut Random| anybody(random).filter(|&thing| number(thing) != PLAYER);
    let behind = chance(random, 0.5).then(|| Behind {
        zoom: random.between(0.0, 1.0),
        part: random.between(0.2, 1.0),
        bone: chance(random, 0.7).then(|| Vec3::new(random.between(0.0, 30.0), random.between(-90.0, 0.0), 120.0)),
        eyes: random.between(90.0, 130.0),
    });
    let camera = [random.between(-1.0, 1.0), random.between(0.0, 6.3)];
    room.viewer = Viewer {
        key: thing_key(PLAYER).expect("not nothing"),
        position: origin - Vec3::Z * 110.0 + point(random, 20.0),
        eyes: origin,
        lens: origin,
        camera,
        behind,
        group: 50 + random.below(3) as u16,
        pull: if chance(random, 0.7) { 0.0 } else { random.between(0.0, 400.0) },
        commands: chance(random, 0.15),
        is_commanded: chance(random, 0.1),
        is_sneaking: chance(random, 0.3),
        is_in_vats: chance(random, 0.1),
        is_inside: chance(random, 0.3),
        is_aiming: chance(random, 0.5),
        aimed_at: if chance(random, 0.6) { None } else { somebody_else(random) },
        speaker: if chance(random, 0.6) { None } else { somebody_else(random) },
        mount: if chance(random, 0.9) { None } else { somebody_else(random) },
        building: chance(random, 0.05).then(|| somebody_else(random)),
    };
    // Whom a gamepad aims at is somebody.
    for (index, thing) in room.things.iter_mut().enumerate().skip(1) {
        let position = match index {
            PLAYER => room.viewer.position,
            _ => origin + direction * random.between(20.0, 300.0) + point(random, 60.0),
        };
        *thing = some_thing(random, position);
        let is_aimed_at = room.viewer.aimed_at == thing_key(index);
        if is_aimed_at || index == PLAYER {
            let person = some_person(random, thing.position);
            *thing = Thing { kind: Kind::Other, person: Some(person), is_water: false, ..*thing };
        }
        let is_close = room.viewer.is_close(thing.position, settings);
        if let Some(person) = &mut thing.person {
            person.is_close = is_close;
        }
    }
    let layers = [1, 4, 4, 4, 6, 8, 11, 13, 17, 18, 26, 27, 28, 30, 32];
    for body in &mut room.bodies {
        *body = Body {
            layer: pick(random, &layers),
            group: pick(random, &[0, 1, 7, 20, 21]),
            part: chance(random, 0.9).then(|| Part {
                thing: if chance(random, 0.15) { None } else { anybody(random) },
                is_hidden: chance(random, 0.05),
            }),
            reach: chance(random, 0.6).then(|| random.between(0.0, 1.0)),
        };
    }
    for _ in 0..random.below(9) {
        let body = random.below(BODIES as u32) as usize;
        let Body { layer, group, .. } = room.bodies[body];
        let place = origin + direction * random.between(5.0, 250.0) + point(random, 16.0);
        room.met.push(Met { body: body_key(body), layer, group, place });
        let sight = match random.below(10) {
            0 => None,
            1 => Some(Vec::new()),
            2..=6 => Some(vec![body]),
            _ => Some((0..random.below(4)).map(|_| random.below(BODIES as u32) as usize).collect()),
        };
        room.sights.push(sight);
    }
    room.water = chance(random, 0.4)
        .then(|| Water { height: origin.z + random.between(-200.0, 200.0), thing: somebody_else(random) });
    room
}

fn are_close(ours: &[Asked], theirs: &[Asked]) -> bool {
    // Havok's units and estimates of roots cost the last digits.
    let is_near = |ours: Vec3, theirs: Vec3| ours.distance(theirs) <= 0.02;
    ours.len() == theirs.len()
        && ours.iter().zip(theirs).all(|pair| match pair {
            (Asked::Sweep(ours, radius), Asked::Sweep(theirs, other)) => {
                is_near(*ours, *theirs) && (radius - other).abs() < 1e-3
            }
            (Asked::Sight(ours), Asked::Sight(theirs)) | (Asked::Water(ours), Asked::Water(theirs)) => {
                is_near(*ours, *theirs)
            }
            (ours, theirs) => ours == theirs,
        })
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_is_looked_at() {
    let mut game = game();
    let original = Original::new(&mut game);
    let mut counts = [0; 5];
    for seed in 0..60_000 {
        let random = &mut Random::new(seed);
        // The real settings, and made-up ones.
        let settings: ReachSettings = original.game.settings(if seed % 3 == 0 { seed / 30 } else { 0 });
        let origin = point(random, 2000.0);
        let heading = random.between(0.0, 6.3);
        let direction = Vec3::new(heading.sin(), heading.cos(), random.between(-0.5, 0.5)).normalize();
        let room = some_room(random, &settings, origin, direction);

        let (theirs, their_questions) = original.look(&room, origin, direction);
        let ours = room.viewer.look(origin, direction, &settings, &room, &room);
        let our_questions = room.asked.take();
        assert!(
            are_close(&our_questions, &their_questions),
            "seed {seed}\n{our_questions:?} here\n{their_questions:?} in the game\n{room:#?}\n{settings:?}"
        );
        let place = |looked: &LookedAt| looked.place.unwrap_or(Vec3::MAX / 2.0);
        assert!(
            LookedAt { place: None, ..ours } == LookedAt { place: None, ..theirs }
                && (place(&ours) == place(&theirs) || place(&ours).distance(place(&theirs)) < 0.05),
            "seed {seed}\n{ours:?} here\n{theirs:?} in the game\n{room:#?}\n{settings:?}"
        );
        for (count, is_there) in counts.iter_mut().zip([
            ours.thing.is_some(),
            ours.target.is_some(),
            ours.pulled.is_some(),
            ours.speaker.is_some(),
            ours.middle.is_some(),
        ]) {
            *count += u32::from(is_there);
        }
    }
    // All of it happens often enough to say something.
    assert!(counts.iter().all(|&count| count > 500), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_changes_are_told() {
    /// What stands for the types of things.
    const ACTIVATOR: u8 = 0x1b;
    const CONTAINER: u8 = 0x1f;
    const DOOR: u8 = 0x20;
    const PERSON: u8 = 0x2d;
    const OTHER: u8 = 0x23;

    thread_local! {
        static NEXT: Cell<[u32; 8]> = const { Cell::new([0; 8]) };
        static NOW: Cell<[u32; 8]> = const { Cell::new([0; 8]) };
        static IS_OWN: Cell<bool> = const { Cell::new(false) };
        static LOCK: Cell<usize> = const { Cell::new(0) };
        static NOTE: Cell<Option<u32>> = const { Cell::new(None) };
        static TOLD: Cell<[u8; 7]> = const { Cell::new([0; 7]) };
        static SOUNDS: Cell<u32> = const { Cell::new(0) };
        static IS_SNEAKING: Cell<bool> = const { Cell::new(false) };
    }
    extern "win64" fn data(_: usize, place: *mut [u32; 8]) -> *mut [u32; 8] {
        // SAFETY: the game passes a place for what is looked at.
        unsafe { place.write(NOW.get()) };
        place
    }
    extern "win64" fn look() {
        NOW.set(NEXT.get());
    }
    extern "win64" fn reset() {
        NOW.set([0; 8]);
    }
    extern "win64" fn can_use() -> bool {
        // The camera lets one use something unless the next thing is marked.
        NEXT.get()[7] == 0
    }
    extern "win64" fn lock() -> usize {
        LOCK.get()
    }
    extern "win64" fn is_own() -> bool {
        IS_OWN.get()
    }
    extern "win64" fn note(_: usize, action: u32, _: usize) {
        NOTE.set(Some(action));
    }
    extern "win64" fn tell(_: usize, event: *const [u8; 7]) {
        // SAFETY: the event has the handle and three flags.
        TOLD.set(unsafe { *event });
    }
    extern "win64" fn sound() {
        SOUNDS.set(SOUNDS.get() + 1);
    }
    extern "win64" fn sneaks() -> bool {
        IS_SNEAKING.get()
    }

    let mut game = game();
    let replaced: [(usize, *const c_void); 13] = [
        (0x1_409d_dfa0, data as *const c_void),
        (0x1_409d_e450, look as *const c_void),
        (0x1_409d_df10, reset as *const c_void),
        (0x1_4124_d340, can_use as *const c_void),
        (0x1_403b_49a0, calls::some_cell as *const c_void),
        (0x1_4000_ac90, calls::resolve as *const c_void),
        (0x1_4047_fee0, lock as *const c_void),
        (0x1_4047_f770, is_own as *const c_void),
        (0x1_4002_43e0, sneaks as *const c_void),
        (0x1_40eb_3400, note as *const c_void),
        (0x1_40eb_63a0, nothing as *const c_void),
        (0x1_4024_6cc0, tell as *const c_void),
        (0x1_412b_e320, sound as *const c_void),
    ];
    let original = Original::new(&mut game);
    let made = objects();
    let (scene, camera) = (object(0), object(0));
    put(scene, 0x140, camera);
    put(made.things[PLAYER], 0xb8, made.token);
    drop(original);
    // The caster itself is made up here, so this has to be the last test in a process that needs the real one.
    let starts: Vec<_> = replaced.iter().map(|&(address, _)| (address, get::<[u8; 16]>(address, 0))).collect();
    for (address, function) in replaced {
        // SAFETY: as in `Original::new`. The starts are put back below.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: the game keeps its scene and the handle of who commands there.
    unsafe { *game.global::<usize>(0x1_45aa_4358) = scene };

    let player = made.things[PLAYER];
    let random = &mut Random::new(5);
    let settings = ReachSettings::default();
    let mut before = LookedAt::default();
    for round in 0..50_000 {
        let mut anything = |likely: f32| if chance(random, likely) { random.below(THINGS as u32) as usize } else { 0 };
        // The player does not look at themselves.
        let [thing, pulled, speaker] = [anything(0.7), anything(0.1), anything(0.1)];
        let thing = if thing == PLAYER { 0 } else { thing };
        let is_forbidden = chance(random, 0.05);
        let looked = LookedAt {
            thing: thing_key(thing),
            pulled: thing_key(pulled),
            speaker: thing_key(speaker),
            ..LookedAt::default()
        };
        NEXT.set([thing as u32, 0, pulled as u32, speaker as u32, 0, 0, 0, u32::from(is_forbidden)]);
        let looked = if is_forbidden { LookedAt::default() } else { looked };

        let kinds: [u8; THINGS] = std::array::from_fn(|_| pick(random, &[ACTIVATOR, CONTAINER, DOOR, PERSON, OTHER]));
        let mut room = Room::default();
        room.viewer.pull = if chance(random, 0.5) { 0.0 } else { 300.0 };
        room.viewer.commands = chance(random, 0.3);
        let fetches = chance(random, 0.5);
        for (index, place) in room.things.iter_mut().enumerate() {
            let position = point(random, 200.0);
            let person = (kinds[index] == PERSON).then(Person::default);
            *place = Thing { position, person, ..Thing::default() };
        }
        room.viewer.position = room.things[PLAYER].position;
        for index in 0..THINGS {
            put(made.things[index], 0xd0, room.things[index].position);
            put(made.things[index], 0x1a, if kinds[index] == PERSON { 0x41u8 } else { 0x40 });
            put(made.bases[index], 0x1a, kinds[index]);
        }
        put(player, 0xcd4, room.viewer.pull);
        // Who has a command, and that it is to fetch something.
        put(player, COMMANDED, u32::from(room.viewer.commands) * 2);
        put(player, COMMAND, if fetches { RETRIEVE } else { 1 });
        IS_SNEAKING.set(chance(random, 0.5));
        IS_OWN.set(chance(random, 0.4));
        let lock = object(0);
        let is_locked = chance(random, 0.6);
        put(lock, 0x10, u8::from(is_locked));
        LOCK.set(if chance(random, 0.9) { lock } else { 0 });
        let has_lock = LOCK.get() != 0 && is_locked;
        NOTE.set(None);
        SOUNDS.set(0);

        // SAFETY: the function gets the player.
        unsafe { game.function::<extern "win64" fn(usize)>(0x1_40eb_3980)(player) };
        // SAFETY: made by `object` just now.
        drop(unsafe { Box::from_raw(lock as *mut Memory) });

        let is_close = |thing: Option<ReferenceKey>| {
            thing.is_some_and(|thing| {
                room.viewer.is_close_enough_to_pick_up(&room.things[number(thing)], fetches, &settings)
            })
        };
        let kind = looked.thing.map_or(OTHER, |thing| kinds[number(thing)]);
        let seen = Seen {
            is_close: is_close(looked.thing),
            lock: (has_lock && matches!(kind, ACTIVATOR | CONTAINER | DOOR))
                .then(|| if IS_OWN.get() { Lock::Own } else { Lock::Foreign }),
            has_pockets: kind == PERSON,
        };
        let ours = looked.changes(&before, is_close(before.thing), &seen, IS_SNEAKING.get());
        let told = TOLD.get();
        let theirs = Changes {
            thing: thing_key(u32::from_le_bytes([told[0], told[1], told[2], told[3]]) as usize),
            is_other: told[4] != 0,
            is_distance_other: told[5] != 0,
            sounds: SOUNDS.get() != 0,
            note: NOTE.get().map(|action| PlayerAction::ALL[action as usize - 1]),
        };
        assert_eq!(ours, theirs, "round {round}");
        before = looked;
    }
    for (address, start) in starts {
        put(address, 0, start);
    }
}

/// Where the player has whom they give a command, and which one. The number is that for fetching something.
const COMMANDED: usize = 0xb1c;
const COMMAND: usize = 0xb28;
const RETRIEVE: u32 = 6;
