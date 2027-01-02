//! The game's own groups in the made-up world: memory for people, doors and rooms, and functions that answer for them.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{controller::GroupId, shapes::OrientedBox, state::Place},
    detection::{Awareness, Cause},
};
use f4_core::random::Random;
use f4_oracle::game::Game;
use glam::Vec3;

use super::{
    buffers::{Loading, Saving},
    stage::{Actor, Object, replaced, set_player},
    world::{DOORS, Deed, FIRST_DOOR, PEOPLE, PLAYER, Question, ROOM, SPACES, World, space_of},
};

/// What the game's side knows, and where things are.
struct Script {
    world: World,
    people: Vec<usize>,
    processes: Vec<usize>,
    controllers: Vec<usize>,
    states: Vec<usize>,
    doors: Vec<usize>,
    teleports: Vec<usize>,
    spaces: Vec<usize>,
    looks: Vec<usize>,
    /// What was seen of areas: the memory that the game has for it, in the order of the numbers.
    areas: Vec<usize>,
    area_functions: usize,
    /// Who walked far away, and for how long.
    walks: Vec<(usize, f32)>,
    /// The groups and the people that the game went through for somebody.
    visits: (Vec<u32>, Vec<usize>),
    /// How often the game asked what time it is.
    ticks: i64,
}

// SAFETY: the addresses are only used while a test holds the game, and one does at a time.
unsafe impl Send for Script {}

static SCRIPT: Mutex<Option<Script>> = Mutex::new(None);

fn script<R>(action: impl FnOnce(&mut Script) -> R) -> R {
    action(SCRIPT.lock().unwrap_or_else(PoisonError::into_inner).as_mut().unwrap())
}

impl Script {
    fn who(&self, person: usize) -> usize {
        self.people.iter().position(|&address| address == person).unwrap()
    }
}

fn who(person: usize) -> usize {
    script(|script| script.who(person))
}

fn ask<R>(question: impl FnOnce(&World, usize) -> R, person: usize) -> R {
    script(|script| {
        let who = script.who(person);
        question(&script.world, who)
    })
}

fn ask_two<R>(question: impl FnOnce(&World, usize, usize) -> R, one: usize, other: usize) -> R {
    script(|script| {
        let (one, other) = (script.who(one), script.who(other));
        question(&script.world, one, other)
    })
}

fn note(deed: Deed) {
    script(|script| script.world.deeds.push(deed));
}

/// Something in the memory of the game.
pub fn at<T>(address: usize) -> *mut T {
    ptr::with_exposed_provenance_mut(address)
}

/// Offsets in a group of the game.
pub mod squad {
    pub const ID: usize = 0;
    /// Lists, as where they begin, where their length is, and the size of an entry.
    pub const TARGETS: (usize, usize, usize) = (0x8, 0x18, 0xd0);
    pub const MEMBERS: (usize, usize, usize) = (0x20, 0x30, 0x18);
    pub const CLUSTERS: (usize, usize, usize) = (0x40, 0x50, 8);
}

/// The first values of all entries in a list of a group.
///
/// # Safety
///
/// `group` has such a list at these offsets, and its entries begin with a `T`.
pub unsafe fn listed<T: Copy>(group: usize, (list, count, size): (usize, usize, usize)) -> Vec<T> {
    // SAFETY: the caller has a group of the game.
    unsafe {
        let (list, count) = (*at::<usize>(group + list), *at::<u32>(group + count));
        (0..count as usize).map(|index| *at::<T>(list + index * size)).collect()
    }
}

fn handle_of(number: u32) -> Option<usize> {
    (number != 0).then(|| number as usize - 1).filter(|&who| who < PEOPLE)
}

mod stand_ins {
    use super::{
        Cause, Deed, Loading, OrientedBox, PLAYER, Question, Saving, Vec3, ask, ask_two, at, c_void, handle_of, note,
        script, who,
    };

    pub extern "win64" fn nothing() {}

    pub unsafe extern "win64" fn place(thing: usize, place: *mut u32) -> *mut u32 {
        let (position, space) = script(|script| {
            if let Some(door) = script.doors.iter().position(|&door| door == thing) {
                return (script.world.doors[door].0.position, script.spaces[0]);
            }
            let person = &script.world.people[script.who(thing)];
            (person.position, person.space.map_or(0, |space| script.spaces[space]))
        });
        // SAFETY: the game gives room for a place.
        unsafe {
            place.cast::<[f32; 3]>().write(position.to_array());
            place.byte_add(0x10).cast::<usize>().write(space);
        }
        place
    }
    pub extern "win64" fn space(person: usize) -> usize {
        script(|script| script.world.people[script.who(person)].space.map_or(0, |space| script.spaces[space]))
    }

    pub extern "win64" fn is_loaded(person: usize) -> bool {
        ask(|world, who| world.people[who].is_loaded, person)
    }
    pub extern "win64" fn is_active(person: usize) -> bool {
        ask(|world, who| world.people[who].is_active, person)
    }
    pub extern "win64" fn is_fleeing(person: usize) -> bool {
        ask(|world, who| world.people[who].is_fleeing, person)
    }
    pub extern "win64" fn is_sneaking(person: usize) -> bool {
        ask(|world, who| world.people[who].is_sneaking, person)
    }
    pub extern "win64" fn is_invisible(person: usize) -> bool {
        ask(|world, who| world.people[who].is_invisible, person)
    }
    pub extern "win64" fn is_dead(person: usize, _: bool) -> bool {
        ask(|world, who| world.people[who].is_dead, person)
    }
    pub extern "win64" fn is_invulnerable(part: usize) -> bool {
        ask(|world, who| world.people[who].is_invulnerable, part - 0x110)
    }
    pub extern "win64" fn heading(person: usize) -> f32 {
        ask(|world, who| world.people[who].heading, person)
    }
    pub extern "win64" fn has_gaze(person: usize) -> bool {
        ask(|world, who| world.people[who].aim.1, person)
    }
    pub extern "win64" fn aim_heading(person: usize) -> f32 {
        ask(|world, who| world.people[who].aim.0, person)
    }
    pub extern "win64" fn can_move(person: usize) -> bool {
        ask(|world, who| world.people[who].can_move, person)
    }
    pub extern "win64" fn has_path_failed(person: usize) -> bool {
        ask(|world, who| world.people[who].way[0], person)
    }
    pub extern "win64" fn is_waiting(person: usize) -> bool {
        ask(|world, who| world.people[who].way[1], person)
    }
    pub extern "win64" fn health(person: usize) -> f32 {
        ask(|world, who| world.people[who].health, person)
    }
    pub extern "win64" fn speed(person: usize, kind: u32) -> f32 {
        const RUN: u32 = 5;
        assert_eq!(kind, RUN);
        ask(|world, who| world.people[who].speed, person)
    }
    pub extern "win64" fn radius(_: usize) -> f32 {
        1.0
    }
    pub extern "win64" fn is_aggressor(process: usize) -> bool {
        script(|script| {
            let who = script.processes.iter().position(|&it| it == process).unwrap();
            script.world.people[who].is_aggressor
        })
    }
    pub extern "win64" fn should_flee(state: usize) -> bool {
        script(|script| {
            let who = script.states.iter().position(|&it| it == state).unwrap();
            script.world.people[who].flees[1]
        })
    }
    pub unsafe extern "win64" fn gun(person: usize, _: u32, place: *mut [f32; 3]) -> bool {
        let gun = ask(|world, who| world.people[who].gun, person);
        if let Some(gun) = gun {
            // SAFETY: the game gives room for a position.
            unsafe { *place = gun.to_array() };
        }
        gun.is_some()
    }
    pub unsafe extern "win64" fn weapon(_: usize, index: *mut u32) -> *mut u32 {
        // SAFETY: as above, for a number.
        unsafe { *index = 0 };
        index
    }

    pub extern "win64" fn can_attack(one: usize, other: usize) -> bool {
        ask_two(|world, one, other| world.can_attack_each(one, other), one, other)
    }
    pub extern "win64" fn are_fighting(one: usize, other: usize) -> bool {
        ask_two(|world, one, other| world.is_so(Question::AreFighting, one, other as u32, 2), one, other)
    }
    pub extern "win64" fn damage(one: usize, other: usize) -> f32 {
        ask_two(|world, one, other| world.damage(one, other), one, other)
    }
    pub extern "win64" fn strength(one: usize, other: usize) -> f32 {
        ask_two(|world, one, other| world.strength(one, other), one, other)
    }
    pub extern "win64" fn is_engaging(one: usize, other: usize) -> bool {
        ask_two(|world, one, other| world.is_so(Question::IsEngaging, one, other as u32, 4), one, other)
    }
    pub extern "win64" fn nearness(one: usize, other: usize) -> f32 {
        ask_two(|world, one, other| world.nearness_of(one, other), one, other)
    }
    /// How much the player notices of somebody.
    pub extern "win64" fn noticed(player: usize, person: usize, _: u32) -> i32 {
        assert_eq!(who(player), PLAYER);
        i32::from(ask(|world, who| world.people[who].is_noticed, person))
    }
    pub extern "win64" fn is_before(person: usize, position: &[f32; 3], _: f32) -> bool {
        ask(|world, who| world.is_so_at(Question::IsBefore, who, (*position).into(), 2), person)
    }
    pub extern "win64" fn is_aiming(person: usize, position: &[f32; 3], _: f32) -> bool {
        ask(|world, who| world.is_so_at(Question::IsAimingAt, who, (*position).into(), 4), person)
    }

    /// Makes a place for the search of ways out of a place in the world. The position comes first in both.
    ///
    /// # Safety
    ///
    /// There is room for it at `location`.
    unsafe fn write_location(location: *mut [f32; 12], [x, y, z]: [f32; 3]) -> *mut [f32; 12] {
        // SAFETY: the game gives room for it.
        unsafe { location.write([x, y, z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]) };
        location
    }
    pub unsafe extern "win64" fn location_of_person(_: usize, to: *mut [f32; 12], person: usize) -> *mut [f32; 12] {
        let position = ask(|world, who| world.people[who].position, person);
        // SAFETY: as above.
        unsafe { write_location(to, position.to_array()) }
    }
    pub unsafe extern "win64" fn location_of_place(_: usize, to: *mut [f32; 12], place: &[f32; 3]) -> *mut [f32; 12] {
        // SAFETY: as above.
        unsafe { write_location(to, *place) }
    }
    pub unsafe extern "win64" fn location_at(to: *mut [f32; 12], position: &[f32; 3], _: usize) -> *mut [f32; 12] {
        // SAFETY: as above.
        unsafe { write_location(to, *position) }
    }
    pub extern "win64" fn find_ground(location: &mut [f32; 12]) -> bool {
        let ground = script(|script| script.world.ground_at(Vec3::new(location[0], location[1], location[2])));
        if let Some(ground) = ground {
            location[2] = ground;
        }
        ground.is_some()
    }
    pub extern "win64" fn is_walkable(location: &[f32; 12]) -> bool {
        let position = Vec3::new(location[0], location[1], location[2]);
        script(|script| !script.world.is_so_at(Question::IsWalkable, 0, position, 4))
    }
    pub extern "win64" fn is_open_ground(from: &[f32; 12], to: &[f32; 3]) -> bool {
        let from = from[0].to_bits() as usize >> 4;
        script(|script| script.world.is_so(Question::IsOpenGround, from, to[0].to_bits(), 2))
    }
    pub extern "win64" fn is_place_loaded(place: &[f32; 3]) -> bool {
        script(|script| !script.world.is_so_at(Question::IsPlaceLoaded, 0, (*place).into(), 4))
    }
    fn owner(things: impl FnOnce(&super::Script) -> &[usize], thing: usize) -> usize {
        script(|script| things(script).iter().position(|&it| it == thing).unwrap())
    }
    pub extern "win64" fn may_go(controller: usize, place: &[f32; 3], radius: f32) -> bool {
        let who = owner(|script| &script.controllers, controller);
        script(|script| script.world.may_go_near(who, (*place).into(), radius))
    }
    pub extern "win64" fn can_reach(state: usize, place: &[f32; 3]) -> bool {
        let who = owner(|script| &script.states, state);
        script(|script| !script.world.is_so_at(Question::CanReach, who, (*place).into(), 4))
    }
    pub extern "win64" fn is_threatened(_: usize, person: &u32, position: &[f32; 3], _: f32, seconds: f32) -> bool {
        let who = handle_of(*person).unwrap();
        script(|script| script.world.is_so(Question::IsThreatened, who, (position[0] + seconds).to_bits(), 4))
    }

    /// A list of things as the game grows it, out of pages with 32 each.
    #[repr(C)]
    pub struct Arena {
        allocator: usize,
        head: usize,
        tail: usize,
        page: usize,
        available: usize,
        end: usize,
        begin: usize,
        count: u32,
    }
    pub unsafe extern "win64" fn find_doors(_: usize, space: usize, center: &[f32; 3], radius: f32, arena: *mut Arena) {
        use f4_ai::combat::{group::Scene, state::Place};
        script(|script| {
            let index = script.spaces.iter().position(|&it| it == space);
            let space = index.and_then(super::super::world::space_of);
            let found = script.world.doors(&Place { position: (*center).into(), space }, radius);
            if found.is_empty() {
                return;
            }
            let mut page = vec![0_usize; 33];
            for (index, &door) in found.iter().enumerate() {
                page[index] = script.doors[super::super::world::door_index(door)];
            }
            let page = page.leak().as_ptr().expose_provenance();
            // SAFETY: the game gives a list with nothing in it.
            unsafe {
                (*arena).head = page;
                (*arena).tail = page + 32 * 8;
                (*arena).page = page;
                (*arena).end = page + found.len() * 8;
                (*arena).begin = page;
                (*arena).count = found.len() as u32;
            }
        });
    }
    pub extern "win64" fn teleport(door: usize) -> usize {
        script(|script| script.teleports[script.doors.iter().position(|&it| it == door).unwrap()])
    }
    /// Instead of where a door leads, the number of the door.
    pub unsafe extern "win64" fn far_end(teleport: usize, place: *mut f32) {
        let door = owner(|script| &script.teleports, teleport);
        // SAFETY: as for other places.
        unsafe { *place = door as f32 };
    }
    pub extern "win64" fn can_exist(person: usize, place: &[f32; 3]) -> bool {
        ask(|world, who| world.is_so(Question::CanFollow, who, place[0] as u32, 2), person)
    }

    pub unsafe extern "win64" fn make_area(area: usize) -> usize {
        script(|script| {
            let number = script.world.next_area();
            script.areas.push(area);
            // SAFETY: the game gives memory for it.
            unsafe {
                at::<u8>(area).write_bytes(0, 0x88);
                *at::<usize>(area) = script.area_functions;
                *at::<u32>(area + 0x10) = number;
                *at::<f32>(area + 0x38) = script.world.seen_part;
            }
        });
        area
    }
    /// The number that `make_area` gave to some memory.
    ///
    /// # Safety
    ///
    /// `area` was made by `make_area`.
    unsafe fn number(area: usize) -> u32 {
        // SAFETY: memory that `make_area` filled.
        unsafe { *at::<u32>(area + 0x10) }
    }
    pub unsafe extern "win64" fn watch_area(area: usize, center: &[f32; 3], radius: f32) {
        // SAFETY: as above.
        note(Deed::WatchArea(unsafe { number(area) }, *center, radius));
    }
    pub unsafe extern "win64" fn forget_seen(area: usize) {
        // SAFETY: as above.
        note(Deed::ForgetSeen(unsafe { number(area) }));
    }
    pub unsafe extern "win64" fn copy_area(from: usize, to: usize) {
        // SAFETY: as above.
        unsafe {
            *at::<f32>(to + 0x74) = *at::<f32>(from + 0x74);
            note(Deed::CopySeen(number(from), number(to)));
        }
    }
    pub unsafe extern "win64" fn see(_: usize, area: &usize, places: usize, headings: usize) {
        // SAFETY: two lists of the game with as many entries.
        unsafe {
            let (places, count) = (*at::<usize>(places + 8), *at::<u32>(places + 0x18));
            let headings = *at::<usize>(headings + 8);
            let all = (0..count as usize)
                .map(|index| (*at::<[f32; 3]>(places + index * 0x30), *at::<f32>(headings + index * 4)))
                .collect();
            note(Deed::See(number(*area), *at::<f32>(*area + 0x74), all));
        }
    }
    pub unsafe extern "win64" fn save_area(area: usize, stream: &usize) {
        // SAFETY: `open_stream` put the buffer there.
        unsafe { (*at::<Saving>(*stream)).push(&number(area).to_le_bytes()) };
    }
    pub unsafe extern "win64" fn load_area(area: usize, stream: &usize) {
        // SAFETY: as above.
        unsafe { *at::<u32>(area + 0x10) = u32::from_le_bytes((*at::<Loading<'_>>(*stream)).take()) };
    }
    pub extern "win64" fn open_stream(stream: &mut usize, buffer: usize) {
        *stream = buffer;
    }

    pub extern "win64" fn watch(member: usize, target: usize, _: usize, priority: u32) {
        const NORMAL: u32 = 3;
        assert_eq!(priority, NORMAL);
        note(Deed::Watch(who(member), who(target)));
    }
    pub extern "win64" fn look(member: usize, target: usize, priority: u32) -> usize {
        const NORMAL: u32 = 3;
        assert_eq!(priority, NORMAL);
        let pair = (who(member), who(target));
        note(Deed::Look(pair.0, pair.1));
        let is_known = script(|script| script.world.looks[&pair].is_some());
        if is_known { script(|script| script.looks[pair.0 * super::PEOPLE + pair.1]) } else { 0 }
    }
    /// A member is told what the group knows. They ask for it as they do in the game.
    pub unsafe extern "win64" fn learn(state: usize, target: usize, _: usize) {
        type Ask = unsafe extern "win64" fn(
            usize,
            usize,
            &mut i32,
            &mut f32,
            &mut bool,
            &mut bool,
            &mut bool,
            &mut bool,
            &mut bool,
        ) -> bool;

        let who_learns = owner(|script| &script.states, state);
        let controller = script(|script| script.controllers[who_learns]);
        let (mut level, mut at_time) = (0, 0.0);
        let [mut known, mut lost, mut suspected, mut investigated, mut confirmed] = [false; 5];
        // SAFETY: `CombatGroup::GetTargetDetectionData`, for the group of the controller.
        unsafe {
            let group = *at::<usize>(controller + 0x40);
            std::mem::transmute::<usize, Ask>(0x1_4102_8280)(
                group,
                target,
                &mut level,
                &mut at_time,
                &mut known,
                &mut lost,
                &mut suspected,
                &mut investigated,
                &mut confirmed,
            );
        }
        let facts = [known, lost, suspected, investigated, confirmed];
        note(Deed::Learn(who_learns, who(target), level > 0, at_time, facts));
    }
    pub extern "win64" fn say(_: usize, speaker: usize, about: usize, _: u32, line: u32, _: bool, _: f32) -> bool {
        let about = (about != 0).then(|| who(about));
        note(Deed::Say(line, who(speaker), about));
        false
    }
    fn has_words(speaker: usize, about: usize, bit: u32) -> bool {
        ask_two(
            |world, speaker, about| {
                let is_said = world.is_so(Question::HasWords, speaker, about as u32, 2);
                // One of the three reasons not to say it.
                is_said || world.seed.wrapping_add((speaker + about) as u32) % 3 != bit
            },
            speaker,
            about,
        )
    }
    pub extern "win64" fn find_words(
        _: usize,
        speaker: usize,
        about: usize,
        _: u32,
        line: u32,
        _: bool,
        _: f32,
    ) -> usize {
        let is_said =
            ask_two(|world, one, other| world.is_so(Question::HasWords, one, other as u32, 2), speaker, about);
        note(Deed::SayIfSeen(line, who(speaker), who(about), is_said));
        usize::from(has_words(speaker, about, 0))
    }
    pub extern "win64" fn sees(speaker: usize, about: usize) -> bool {
        has_words(speaker, about, 1)
    }
    pub extern "win64" fn speaks(_: usize, speaker: usize, about: usize) -> bool {
        has_words(speaker, about, 2)
    }
    pub extern "win64" fn change_state(person: usize, state: u32) {
        const FIGHTS: u32 = 1;
        const SEARCHES: u32 = 2;
        note(match state {
            FIGHTS => Deed::EndSearch(who(person)),
            SEARCHES => Deed::BeginSearch(who(person)),
            _ => unreachable!("groups know no other state"),
        });
    }
    pub extern "win64" fn glance(
        memory: usize,
        controller: usize,
        _: u32,
        at: &u32,
        delay: f32,
        seconds: f32,
    ) -> usize {
        let member = owner(|script| &script.controllers, controller);
        note(Deed::Glance(member, handle_of(*at).unwrap(), delay, seconds));
        memory
    }
    /// The event has who died and who did it.
    pub extern "win64" fn tell_killed(source: usize, event: &[u32; 8]) {
        // The same function is used for all events whose data is as large.
        script(|script| {
            let member = script.controllers.iter().position(|&it| it == source).unwrap();
            let word = |index: usize| event[index * 2] as usize | (event[index * 2 + 1] as usize) << 32;
            let person = |address: usize| script.people.iter().position(|&it| it == address);
            let deed = if let Some(dead) = person(word(0)) {
                Deed::Killed(member, dead, person(word(1)))
            } else {
                // SAFETY: two groups of the game.
                unsafe { Deed::Merged(member, *at::<u32>(word(0)), *at::<u32>(word(1))) }
            };
            script.world.deeds.push(deed);
        });
    }

    pub extern "win64" fn group_of(person: usize) -> usize {
        script(|script| {
            let who = script.who(person);
            // SAFETY: a controller of the test. The player has one here as well, which nobody else looks at.
            unsafe { *at::<usize>(script.controllers[who] + 0x40) }
        })
    }
    pub unsafe extern "win64" fn change_group(person: usize, group: usize) {
        script(|script| {
            let who = script.who(person);
            // SAFETY: as above, and a group of the game.
            unsafe {
                *at::<usize>(script.controllers[who] + 0x40) = group;
                let id = *at::<u32>(group);
                script.world.people[who].group = Some(id);
                script.world.deeds.push(Deed::Join(who, id));
            }
        });
    }
    /// Makes a fighter, which is the one that the test has for them.
    pub unsafe extern "win64" fn make_fighter(_: usize, person: usize, group: usize) -> usize {
        script(|script| {
            let who = script.who(person);
            // SAFETY: as above.
            unsafe {
                *at::<usize>(script.controllers[who] + 0x40) = group;
                script.world.people[who].group = Some(*at::<u32>(group));
            }
            script.controllers[who]
        })
    }
    /// Makes the box around people with our function, which has a test of its own: the game works out sine and cosine in
    /// two ways, one of which is an approximation, so that nothing else here would be the same to the last bit.
    pub unsafe extern "win64" fn make_box(places: usize, heading: f32, margin: &[f32; 3], to: usize) {
        /// Where the game has the number of this kind of shape.
        const KIND: usize = 0x1_45a5_cfcc;
        // SAFETY: a list of positions, room for a box, and a number of the game.
        unsafe {
            let (first, count) = (*at::<usize>(places + 8), *at::<u32>(places + 0x18));
            let places: Vec<Vec3> =
                (0..count as usize).map(|index| (*at::<[f32; 3]>(first + index * 12)).into()).collect();
            let OrientedBox { axes, center, half_size } = OrientedBox::around(&places, heading, (*margin).into());
            *at::<[u8; 4]>(to) = [0, 0, *at::<u8>(KIND), 0];
            for (index, axis) in axes.into_iter().enumerate() {
                *at::<[f32; 4]>(to + 0x10 + index * 0x10) = axis.extend(0.0).to_array();
            }
            *at::<[f32; 3]>(to + 0x40) = center.to_array();
            *at::<[f32; 3]>(to + 0x4c) = half_size.to_array();
        }
    }
    /// The time in hundredths of a millisecond, one more for each time that somebody asks.
    pub extern "win64" fn ticks() -> i64 {
        script(|script| {
            script.ticks += 1;
            script.ticks
        })
    }
    pub unsafe extern "win64" fn visit_group(_: usize, group: usize) -> u32 {
        const GO_ON: u32 = 1;
        // SAFETY: a group of the game begins with its number.
        script(|script| script.visits.0.push(unsafe { *at::<u32>(group) }));
        GO_ON
    }
    pub extern "win64" fn visit_person(_: usize, person: usize) {
        script(|script| {
            let who = script.who(person);
            script.visits.1.push(who);
        });
    }
    pub extern "win64" fn is_on_way(_: usize) -> bool {
        true
    }
    pub extern "win64" fn walk(person: usize, seconds: f32) {
        script(|script| {
            let who = script.who(person);
            script.walks.push((who, seconds));
        });
    }
    pub extern "win64" fn form_by_id(id: u32) -> usize {
        script(|script| {
            let handle = id.wrapping_sub(0x100);
            let person = handle_of(handle).filter(|_| handle < 0x100);
            let space = super::SPACES.iter().position(|&space| space == id);
            let door = handle.checked_sub(super::FIRST_DOOR).filter(|&door| door < super::DOORS as u32);
            person
                .map(|who| script.people[who])
                .or_else(|| space.map(|space| script.spaces[space]))
                .or_else(|| door.map(|door| script.doors[door as usize]))
                .unwrap_or(0)
        })
    }
    pub extern "win64" fn cast(object: usize) -> usize {
        object
    }

    pub fn cause(cause: Cause) -> u32 {
        match cause {
            Cause::Target => 0,
            Cause::Projectile => 1,
            Cause::Noise => 2,
        }
    }

    pub fn all() -> Vec<(usize, *const c_void)> {
        vec![
            (0x1_408c_9750, make_box as *const c_void),
            (0x1_4040_bcb0, place as _),
            (0x1_4040_f1d0, space as _),
            (0x1_403f_4d70, is_loaded as _),
            (0x1_40df_f2b0, is_active as _),
            (0x1_40d9_7220, is_fleeing as _),
            (0x1_4002_43e0, is_sneaking as _),
            (0x1_40db_4e50, is_invisible as _),
            (0x1_40da_fbc0, has_gaze as _),
            (0x1_40db_6ec0, aim_heading as _),
            (0x1_40d8_9c60, can_move as _),
            (0x1_40da_f860, has_path_failed as _),
            (0x1_40da_f7e0, is_waiting as _),
            (0x1_4047_e560, health as _),
            (0x1_411d_ac00, speed as _),
            (0x1_40d8_64d0, radius as _),
            (0x1_40e2_a4d0, is_aggressor as _),
            (0x1_4108_e3a0, should_flee as _),
            (0x1_40e0_44d0, gun as _),
            (0x1_40df_ff60, weapon as _),
            (0x1_40d9_0600, can_attack as _),
            (0x1_40df_f960, are_fighting as _),
            (0x1_40df_e680, damage as _),
            (0x1_40df_ea20, strength as _),
            (0x1_410b_21b0, is_engaging as _),
            (0x1_4065_c160, nearness as _),
            (0x1_40da_a580, noticed as _),
            (0x1_40da_b4a0, is_before as _),
            (0x1_40da_b700, is_aiming as _),
            (0x1_4076_8570, location_of_person as _),
            (0x1_4076_88e0, location_of_place as _),
            (0x1_4248_9110, location_at as _),
            (0x1_4248_91c0, nothing as _),
            (0x1_4248_9f90, find_ground as _),
            (0x1_4248_9a90, is_walkable as _),
            (0x1_410b_4720, is_open_ground as _),
            (0x1_4039_0d40, is_place_loaded as _),
            (0x1_408a_1120, may_go as _),
            (0x1_4108_e050, can_reach as _),
            (0x1_410a_90d0, is_threatened as _),
            (0x1_4076_b7b0, find_doors as _),
            (0x1_4023_94e0, nothing as _),
            (0x1_4047_fc20, teleport as _),
            (0x1_400e_0160, far_end as _),
            (0x1_410b_23b0, can_exist as _),
            (0x1_4251_b2f0, make_area as _),
            (0x1_4251_b3a0, watch_area as _),
            (0x1_4251_b590, forget_seen as _),
            (0x1_4251_b5d0, copy_area as _),
            (0x1_4248_e6b0, see as _),
            (0x1_40f3_fe10, open_stream as _),
            (0x1_40f3_fe30, nothing as _),
            (0x1_40f3_fa20, open_stream as _),
            (0x1_40f3_fa40, nothing as _),
            (0x1_40da_a3a0, watch as _),
            (0x1_40da_a340, look as _),
            (0x1_4108_e730, learn as _),
            (0x1_4102_2e80, say as _),
            (0x1_4102_31b0, find_words as _),
            (0x1_410b_1cf0, sees as _),
            (0x1_4102_2f20, speaks as _),
            (0x1_40df_e540, change_state as _),
            (0x1_409b_c4a0, glance as _),
            (0x1_408a_1020, nothing as _),
            (0x1_4103_7390, tell_killed as _),
            (0x1_4103_7580, tell_killed as _),
            (0x1_4108_5560, nothing as _),
            (0x1_4108_5580, nothing as _),
            (0x1_4108_55a0, nothing as _),
            (0x1_4108_55c0, nothing as _),
            (0x1_4108_5d30, nothing as _),
            (0x1_4108_56b0, nothing as _),
            (0x1_40fe_3ab0, nothing as _),
            (0x1_406e_01a0, visit_group as _),
            (0x1_40f0_12f0, visit_person as _),
            (0x1_40da_f800, is_on_way as _),
            (0x1_40d7_c920, walk as _),
            (0x1_40ef_bcc0, nothing as _),
            (0x1_410a_7ae0, nothing as _),
            (0x1_41b1_58f0, ticks as _),
            (0x1_4089_c630, make_fighter as _),
            (0x1_4015_2c90, form_by_id as _),
            (0x1_4293_6c62, cast as _),
        ]
    }
}

/// The game's side of the made-up world.
pub struct Original {
    people: Vec<Actor>,
    controllers: Vec<Object>,
    states: Vec<Object>,
    doors: Vec<Actor>,
    teleports: Vec<Object>,
    looks: Vec<Object>,
    manager: Object,
    _others: Vec<Object>,
    _tables: [Box<[*const c_void; 8]>; 2],
}

/// Where a controller has how long its fighter has to walk at once.
const WALK: usize = 0x90;
const MANAGER: usize = 0x1_459d_9dc8;

impl Original {
    pub fn new(game: &Game, world: &World) -> Self {
        type Make = unsafe extern "win64" fn(usize);
        /// Where the end of each list in a hash table points to.
        const END: usize = 0x1_4378_9d2c;
        /// How many ticks of the clock a millisecond has.
        const TICKS: usize = 0x1_4384_5850;

        let part: Box<[*const c_void; 8]> = Box::new([stand_ins::is_invulnerable as *const c_void; 8]);
        let area: Box<[*const c_void; 8]> = {
            let mut functions = [stand_ins::nothing as *const c_void; 8];
            functions[1] = stand_ins::load_area as *const c_void;
            functions[2] = stand_ins::save_area as *const c_void;
            Box::new(functions)
        };
        let mut race = Object::new(0x400);
        race.set(0x1a0, 0_u32);
        let controllers: Vec<_> = (0..PEOPLE).map(|_| Object::new(0x190)).collect();
        let mut people: Vec<_> = (1..=PEOPLE as u32).map(|index| Actor::new(game, index)).collect();
        for person in &mut people {
            person.functions[0x600 / 8] = stand_ins::is_dead as *const c_void;
            person.functions[0x728 / 8] = stand_ins::heading as *const c_void;
            person.functions[0x790 / 8] = stand_ins::group_of as *const c_void;
            person.functions[0x798 / 8] = stand_ins::change_group as *const c_void;
            person.actor.set(0x110, part.as_ptr());
            person.actor.set(0x418, race.address());
        }
        let states: Vec<_> = (0..PEOPLE).map(|_| Object::new(0xc0)).collect();
        let doors: Vec<_> = (0..DOORS as u32).map(|index| Actor::new(game, FIRST_DOOR + index)).collect();
        let spaces: Vec<_> = (SPACES.iter().enumerate())
            .map(|(index, &id)| {
                let mut space = Object::new(0x80);
                // A cell says with that flag that it is a room.
                space.set(0x40, 1_u8);
                space.set(0x14, id);
                space.set(0x1a, if index == ROOM { 0x3f_u8 } else { 0x4a });
                space
            })
            .collect();
        let teleports: Vec<_> = (0..DOORS).map(|_| Object::new(0x40)).collect();
        let looks: Vec<_> = (0..PEOPLE * PEOPLE).map(|_| Object::new(0x60)).collect();
        let (mut manager, mut near, board) = (Object::new(0x60), Object::new(0x40), Object::new(0x50));
        near.set(0x18, END);
        manager.set(0x1e, 1_u16);
        manager.set(0x20, near.address());
        manager.set(0x28, board.address());
        manager.set(0x40, [f32::MIN; 5]);
        manager.set(0x58, 1_u32);
        set_player(game, people[PLAYER].address());
        // SAFETY: the constructor of a board, and globals of the game.
        unsafe {
            game.function::<Make>(0x1_4100_1430)(board.address());
            *game.global::<usize>(MANAGER) = manager.address();
            *game.global::<f32>(TICKS) = 100.0;
        }
        *SCRIPT.lock().unwrap_or_else(PoisonError::into_inner) = Some(Script {
            world: world.clone(),
            people: people.iter().map(Actor::address).collect(),
            processes: people.iter().map(|person| person.process.address()).collect(),
            controllers: controllers.iter().map(Object::address).collect(),
            states: states.iter().map(Object::address).collect(),
            doors: doors.iter().map(Actor::address).collect(),
            teleports: teleports.iter().map(Object::address).collect(),
            spaces: spaces.iter().map(Object::address).collect(),
            looks: looks.iter().map(Object::address).collect(),
            areas: Vec::new(),
            area_functions: area.as_ptr().expose_provenance(),
            walks: Vec::new(),
            visits: (Vec::new(), Vec::new()),
            ticks: 0,
        });
        let others = spaces.into_iter().chain([race, near, board]).collect();
        let mut this = Self {
            people,
            controllers,
            states,
            doors,
            teleports,
            looks,
            manager,
            _others: others,
            _tables: [part, area],
        };
        for who in 0..PEOPLE {
            let (handle, state) = (this.people[who].handle(), this.states[who].address());
            this.controllers[who].set(0x48, state);
            this.controllers[who].set(0x68, handle);
        }
        this.arrange(game, world);
        this
    }

    pub fn manager(&self) -> usize {
        self.manager.address()
    }

    pub fn person(&self, who: usize) -> usize {
        self.people[who].address()
    }

    pub fn controller(&self, who: usize) -> usize {
        self.controllers[who].address()
    }

    pub fn door(&self, door: usize) -> usize {
        self.doors[door].address()
    }

    pub fn look(&self, observer: usize, target: usize) -> usize {
        self.looks[observer * PEOPLE + target].address()
    }

    /// Whether a group searches around a place that is no number.
    pub fn searches_nowhere(&self) -> bool {
        // SAFETY: groups of the game have the middle of their area there.
        self.groups().into_iter().any(|group| unsafe { (*at::<f32>(group + 0xc0)).is_nan() })
    }

    /// A place as the game has it.
    pub fn place(&self, place: &Place) -> ([f32; 4], usize) {
        let [x, y, z] = place.position.to_array();
        let index = (0..SPACES.len()).find(|&index| place.space == space_of(index));
        ([x, y, z, 0.0], index.map_or(0, |index| script(|script| script.spaces[index])))
    }

    /// Notes in which group somebody is now.
    pub fn join(&self, who: usize, group: usize) {
        // SAFETY: a controller of the test and a group of the game.
        unsafe {
            *at::<usize>(self.controller(who) + 0x40) = group;
            let id = *at::<u32>(group);
            script(|script| script.world.people[who].group = Some(id));
        }
    }

    /// Says in which group the controller of somebody believes to be.
    pub fn enter(&self, who: usize, group: usize) {
        // SAFETY: as above.
        unsafe { *at::<usize>(self.controller(who) + 0x40) = group };
    }

    /// Notes in which group somebody is now, as their controller says.
    pub fn note_group(&self, who: usize) {
        // SAFETY: as above.
        let group = unsafe { *at::<usize>(self.controller(who) + 0x40) };
        self.join(who, group);
    }

    /// Notes that somebody is in no group now.
    pub fn leave(&self, who: usize) {
        // SAFETY: a controller of the test.
        unsafe { *at::<usize>(self.controller(who) + 0x40) = 0 };
        script(|script| script.world.people[who].group = None);
    }

    /// The addresses of all groups in their order.
    pub fn groups(&self) -> Vec<usize> {
        let (list, count) = (self.manager.get::<usize>(0x10), self.manager.get::<u16>(0x1a));
        // SAFETY: the list of the game.
        (0..count as usize).map(|index| unsafe { *at::<usize>(list + index * 8) }).filter(|&group| group != 0).collect()
    }

    /// Takes over everything that is so in the world, and forgets what was done.
    pub fn arrange(&mut self, game: &Game, world: &World) {
        let (areas, groups) = script(|script| {
            let areas = script.world.areas;
            let groups: Vec<_> = script.world.people.iter().map(|person| person.group).collect();
            script.world = World { areas, deeds: Vec::new(), ..world.clone() };
            (script.areas.clone(), groups)
        });
        script(|script| script.world.people.iter_mut().zip(groups).for_each(|(person, group)| person.group = group));
        for area in areas {
            // SAFETY: the game forgets this memory, but the test keeps it: nobody frees it.
            unsafe { *at::<f32>(area + 0x38) = world.seen_part };
        }
        let bit = |is_set: bool, bit: u32| u32::from(is_set) << bit;
        for (who, person) in world.people.iter().enumerate() {
            let it = &mut self.people[who];
            it.place(person.position);
            it.process.set(0xdf, person.level);
            it.actor.set(0x10, bit(person.is_deleted, 5) | bit(person.is_disabled, 11));
            it.actor.set(0x130, if person.is_unconscious { 3_u32 << 17 } else { 0 });
            it.actor.set(0x134, person.stance << 11 | person.gun_state << 14);
            it.actor.set(0x2d0, bit(person.is_companion, 26) | bit(person.is_guard, 30));
            it.actor.set(0x380, person.target.map_or(0, |target| target as u32 + 1));
            it.actor.set(0x328, if person.has_fighter { self.controllers[who].address() } else { 0 });
            self.controllers[who].set(0x6c, person.target.map_or(0, |target| target as u32 + 1));
            self.states[who].set(0x6c, [person.is_initializing, person.flees[0]]);
            if !person.is_there {
                it.vanish(game);
            }
        }
        for (index, &(_, is_there)) in world.doors.iter().enumerate() {
            self.doors[index] = Actor::new(game, FIRST_DOOR + index as u32);
            if !is_there {
                self.doors[index].vanish(game);
            }
            self.teleports[index].set(8, FIRST_DOOR + ((index + 1) % DOORS) as u32);
        }
        script(|script| script.doors = self.doors.iter().map(Actor::address).collect());
        for (&(observer, target), look) in &world.looks {
            self.set_look(observer, target, &look.unwrap_or_default());
        }
    }

    /// Says what somebody notices of somebody.
    pub fn set_look(&mut self, observer: usize, target: usize, look: &Awareness) {
        let it = &mut self.looks[observer * PEOPLE + target];
        it.set(8, 1_000_000_u32);
        it.set(0x10, look.unobstructed_place.to_array());
        it.set(0x1c, look.visible_place.to_array());
        it.set(0x28, look.noticed_place.to_array());
        it.set(0x34, look.suspicious_place.to_array());
        it.set(0x4c, [look.levels.sight, look.levels.sound]);
        let facts = u32::from(look.in_sight) << 2 | u32::from(look.unobstructed) << 3;
        it.set(0x50, stand_ins::cause(look.cause) | facts);
    }

    /// What the game wanted to have done since the last time.
    pub fn take_deeds(&self) -> Vec<Deed> {
        script(|script| std::mem::take(&mut script.world.deeds))
    }

    /// In which group the game thinks that somebody is.
    pub fn group_of(&self, who: usize) -> Option<u32> {
        script(|script| script.world.people[who].group)
    }

    /// Says when the music began to play.
    pub fn set_music(&mut self, seconds: f32) {
        self.manager.set(0x40, seconds);
    }

    /// For how long somebody still has to walk.
    pub fn set_walk(&mut self, who: usize, seconds: f32) {
        self.controllers[who].set(WALK, seconds);
    }

    pub fn walk(&self, who: usize) -> f32 {
        self.controllers[who].get(WALK)
    }

    /// Who walked, and for how long.
    pub fn take_walks(&self) -> Vec<(usize, f32)> {
        script(|script| std::mem::take(&mut script.walks))
    }

    /// The groups and the people that the game went through.
    pub fn take_visits(&self) -> (Vec<u32>, Vec<usize>) {
        script(|script| std::mem::take(&mut script.visits))
    }

    /// Puts people into a group, or into one that is not there, as the world says.
    pub fn regroup(&self, world: &World, group: usize, id: GroupId) {
        for (who, person) in world.people.iter().enumerate() {
            let group = if person.group == Some(id.0) { group } else { 8 };
            // SAFETY: a controller of the test.
            unsafe { *at::<usize>(self.controller(who) + 0x40) = group };
        }
    }

    /// How many notes there are of what was seen.
    pub fn areas(&self) -> u32 {
        script(|script| script.world.areas)
    }
}

/// Lets the game do something in the made-up world.
///
/// # Safety
///
/// As for [`Game::with_replaced`], with an [`Original`] that lives meanwhile.
pub unsafe fn play<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    let pointer = ptr::from_ref(&*game);
    // SAFETY: the signatures are those of what each replaces. Nobody changes the game while it runs.
    unsafe { replaced(game, &stand_ins::all(), || action(&*pointer)) }
}

/// The next random number of the game, so that one sees whether both have used as many.
pub fn next_number(game: &Game) -> u32 {
    // SAFETY: `BSRandom::UnsignedInt`.
    unsafe { game.function::<unsafe extern "win64" fn() -> u32>(0x1_41b1_2cf0)() }
}

pub fn same_number(ours: &mut Random, game: &Game) -> bool {
    ours.number() == next_number(game)
}
